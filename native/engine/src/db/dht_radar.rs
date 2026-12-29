//! DHT 种子雷达的持久化存档。

use super::{AssertSqlSafe, Db, numbered_placeholders};
use crate::error::DbError;
use sqlx::Row;
use sqlx::any::AnyRow;

/// 把 `dht_radar_torrents` 的一行映射成 [`SavedTorrent`]；infohash 损坏时返回 `None`。
fn saved_torrent_from_row(
    row: &AnyRow,
) -> Result<Option<crate::dht_radar::store::SavedTorrent>, sqlx::Error> {
    let hash: String = row.try_get("info_hash")?;
    let Some(infohash) = crate::dht_radar::store::parse_hex(&hash) else {
        return Ok(None);
    };
    let total_size: Option<i64> = row.try_get("total_size")?;
    let file_count: Option<i64> = row.try_get("file_count")?;
    let peers: i64 = row.try_get("peers")?;
    Ok(Some(crate::dht_radar::store::SavedTorrent {
        infohash,
        name: row.try_get("name")?,
        total_size: total_size.and_then(|value| u64::try_from(value).ok()),
        file_count: file_count.and_then(|value| u32::try_from(value).ok()),
        peers: u32::try_from(peers).unwrap_or(u32::MAX),
        first_seen: row.try_get("first_seen")?,
        last_seen: row.try_get("last_seen")?,
    }))
}

impl Db {
    // ---- DHT 种子雷达：已解析出名字的种子存档 ----

    /// 批量写入雷达已解析的种子（幂等 upsert；`first_seen` 保留最早一次观测）。
    pub async fn upsert_dht_radar_torrents(
        &self,
        rows: &[crate::dht_radar::store::SavedTorrent],
    ) -> Result<(), DbError> {
        if rows.is_empty() {
            return Ok(());
        }
        let mut transaction = self.pool.begin().await?;
        for row in rows {
            sqlx::query(
                "INSERT INTO dht_radar_torrents \
                 (info_hash, name, total_size, file_count, peers, first_seen, last_seen, archived) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, 0) \
                 ON CONFLICT (info_hash) DO UPDATE SET \
                 name = excluded.name, total_size = excluded.total_size, \
                 file_count = excluded.file_count, peers = excluded.peers, \
                 last_seen = excluded.last_seen",
            )
            .bind(crate::dht_radar::store::hex(&row.infohash))
            .bind(&row.name)
            .bind(row.total_size.and_then(|value| i64::try_from(value).ok()))
            .bind(row.file_count.map(i64::from))
            .bind(i64::from(row.peers))
            .bind(row.first_seen)
            .bind(row.last_seen)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// 读取最近的已保存种子（按最近观测倒序），供启动时回填内存。
    pub async fn load_dht_radar_torrents(
        &self,
        limit: usize,
    ) -> Result<Vec<crate::dht_radar::store::SavedTorrent>, DbError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = sqlx::query(
            "SELECT info_hash, name, total_size, file_count, peers, first_seen, last_seen \
             FROM dht_radar_torrents ORDER BY last_seen DESC LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            if let Some(saved) = saved_torrent_from_row(row)? {
                out.push(saved);
            }
        }
        Ok(out)
    }

    /// 存档条数。
    pub async fn count_dht_radar_torrents(&self) -> Result<u64, DbError> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dht_radar_torrents")
            .fetch_one(&self.pool)
            .await?;
        Ok(u64::try_from(count).unwrap_or(0))
    }

    /// 清空存档，返回删除条数。
    pub async fn clear_dht_radar_torrents(&self) -> Result<u64, DbError> {
        let result = sqlx::query("DELETE FROM dht_radar_torrents")
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected())
    }

    /// 导出用：读取全部已保存种子（按最近观测倒序）。
    pub async fn all_dht_radar_torrents(
        &self,
    ) -> Result<Vec<crate::dht_radar::store::SavedTorrent>, DbError> {
        self.load_dht_radar_torrents(usize::MAX).await
    }

    /// 自动归档用：读取最多 `limit` 条尚未写入归档副本的种子。
    ///
    /// 顺序固定为 infohash，保证多次调用能稳定切成互不重叠的批次。
    pub async fn pending_dht_radar_archive(
        &self,
        limit: usize,
    ) -> Result<Vec<crate::dht_radar::store::SavedTorrent>, DbError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = sqlx::query(
            "SELECT info_hash, name, total_size, file_count, peers, first_seen, last_seen \
             FROM dht_radar_torrents WHERE archived = 0 \
             ORDER BY info_hash ASC LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            if let Some(saved) = saved_torrent_from_row(row)? {
                out.push(saved);
            }
        }
        Ok(out)
    }

    /// 把这些 infohash 标记为已写入归档副本，返回实际更新条数。
    pub async fn mark_dht_radar_archived(
        &self,
        hashes: &[crate::dht_radar::store::InfoHash],
    ) -> Result<u64, DbError> {
        if hashes.is_empty() {
            return Ok(0);
        }
        let mut transaction = self.pool.begin().await?;
        let mut updated = 0u64;
        // SQLite 绑定变量上限 999；每个归档块默认 1000 条，分块兜底。
        const CHUNK: usize = 500;
        for chunk in hashes.chunks(CHUNK) {
            let placeholders = numbered_placeholders(chunk.len());
            let sql = format!(
                "UPDATE dht_radar_torrents SET archived = 1 \
                 WHERE archived = 0 AND info_hash IN ({placeholders})"
            );
            let mut query = sqlx::query(AssertSqlSafe(sql));
            for infohash in chunk {
                query = query.bind(crate::dht_radar::store::hex(infohash));
            }
            let result = query.execute(&mut *transaction).await?;
            updated = updated.saturating_add(result.rows_affected());
        }
        transaction.commit().await?;
        Ok(updated)
    }

    /// 导入：只插入库里不存在的 infohash（去重），返回新增条数。
    pub async fn import_dht_radar_torrents(
        &self,
        rows: &[crate::dht_radar::store::SavedTorrent],
    ) -> Result<u64, DbError> {
        if rows.is_empty() {
            return Ok(0);
        }
        let mut transaction = self.pool.begin().await?;
        let mut inserted = 0u64;
        for row in rows {
            let result = sqlx::query(
                "INSERT INTO dht_radar_torrents \
                 (info_hash, name, total_size, file_count, peers, first_seen, last_seen, archived) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, 1) \
                 ON CONFLICT (info_hash) DO NOTHING",
            )
            .bind(crate::dht_radar::store::hex(&row.infohash))
            .bind(&row.name)
            .bind(row.total_size.and_then(|value| i64::try_from(value).ok()))
            .bind(row.file_count.map(i64::from))
            .bind(i64::from(row.peers))
            .bind(row.first_seen)
            .bind(row.last_seen)
            .execute(&mut *transaction)
            .await?;
            inserted = inserted.saturating_add(result.rows_affected());
        }
        transaction.commit().await?;
        Ok(inserted)
    }

    /// 删除指定存档行（归档写盘成功后调用），返回删除条数。
    pub async fn delete_dht_radar_torrents(
        &self,
        hashes: &[crate::dht_radar::store::InfoHash],
    ) -> Result<u64, DbError> {
        if hashes.is_empty() {
            return Ok(0);
        }
        let mut transaction = self.pool.begin().await?;
        let mut removed = 0u64;
        for infohash in hashes {
            let result = sqlx::query("DELETE FROM dht_radar_torrents WHERE info_hash = $1")
                .bind(crate::dht_radar::store::hex(infohash))
                .execute(&mut *transaction)
                .await?;
            removed = removed.saturating_add(result.rows_affected());
        }
        transaction.commit().await?;
        Ok(removed)
    }
}
