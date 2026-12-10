//! DHT 雷达归档副本：在数据库里跟踪 `archived` 标记，每累计够一个步长写一个副本。
//!
//! 归档**不删除**数据库或内存列表里的任何条目；它只是列表的副本，便于导出与恢复。
//! 归档文件会一直保留，由用户手动清理；旧版 `dht-radar-*` 溢出归档同样原样保留。
//! `archived = 1` 在副本写盘成功后才写入，进程重启后会从库里继续处理剩余批次。
//! 触发点只有落库批次与启动补扫（有活动才检查）：空闲时不做周期性读取，符合 daemon
//! 的空闲静默约束。

use std::path::{Path, PathBuf};

use fluxdown_engine::db::Db;
use fluxdown_engine::dht_radar::archive::{ARCHIVE_DIR_NAME, write_chunk_archive};

/// daemon 数据目录下的雷达归档目录。
pub(crate) fn archive_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(ARCHIVE_DIR_NAME)
}

/// 把库里 `archived = 0` 的种子按步长写成归档副本；文件不自动删除。
///
/// 顺序固定为「先写文件、后标记」：写盘失败时这一批仍是待归档，下轮重试；
/// 标记失败最多让下一轮重复写一份副本，不会丢归档。
pub(crate) async fn flush_archive(
    db: &Db,
    archive_dir: &Path,
    step: usize,
) -> Result<Vec<PathBuf>, String> {
    if step == 0 {
        return Ok(Vec::new());
    }
    let mut written = Vec::new();
    loop {
        let rows = db
            .pending_dht_radar_archive(step)
            .await
            .map_err(|error| format!("load pending dht radar rows failed: {error}"))?;
        if rows.len() < step {
            break;
        }
        let now = fluxdown_engine::dht_radar::now_unix();
        let path = write_chunk_archive(archive_dir, &rows, now).map_err(|error| {
            format!(
                "write dht radar archive `{}` failed: {error}",
                archive_dir.display()
            )
        })?;
        let hashes: Vec<_> = rows.iter().map(|row| row.infohash).collect();
        db.mark_dht_radar_archived(&hashes)
            .await
            .map_err(|error| format!("mark dht radar rows archived failed: {error}"))?;
        written.push(path);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use fluxdown_engine::db::Db;
    use fluxdown_engine::dht_radar::archive::{CHUNK_ARCHIVE_PREFIX, write_archive};
    use fluxdown_engine::dht_radar::store::SavedTorrent;

    use super::{archive_dir, flush_archive};

    fn saved(seed: u8, last_seen: i64) -> SavedTorrent {
        SavedTorrent {
            infohash: [seed; 20],
            name: format!("sample-{seed}.iso"),
            total_size: Some(10),
            file_count: Some(1),
            peers: 1,
            first_seen: 1,
            last_seen,
            title_zh: None,
            media_json: None,
        }
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "fluxdown_daemon_radar_archive_{name}_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("test dir");
        dir
    }

    fn chunk_files(dir: &std::path::Path) -> Vec<std::ffi::OsString> {
        std::fs::read_dir(dir)
            .expect("read dir")
            .map(|entry| entry.expect("entry").file_name())
            .filter(|name| {
                name.to_string_lossy()
                    .starts_with(&format!("{CHUNK_ARCHIVE_PREFIX}-"))
            })
            .collect()
    }

    #[tokio::test]
    async fn flush_writes_one_copy_per_step_and_keeps_rows() {
        let dir = temp_dir("step");
        let db = Db::connect("sqlite::memory:").await.expect("memory db");
        let rows: Vec<SavedTorrent> = (0..5).map(|seed| saved(seed, i64::from(seed))).collect();
        db.upsert_dht_radar_torrents(&rows)
            .await
            .expect("insert rows");

        let written = flush_archive(&db, &archive_dir(&dir), 2)
            .await
            .expect("flush");
        assert_eq!(written.len(), 2, "五条按两步长写成两个副本");
        assert!(written.iter().all(|path| path.exists()));
        assert_eq!(chunk_files(&archive_dir(&dir)).len(), 2);
        // 归档不删除任何条目；第五行不足一个步长，继续等待。
        assert_eq!(db.count_dht_radar_torrents().await.expect("count"), 5);
        assert_eq!(
            db.pending_dht_radar_archive(10)
                .await
                .expect("pending")
                .len(),
            1
        );

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[tokio::test]
    async fn flush_keeps_all_chunks_and_preserves_legacy_files() {
        let dir = temp_dir("persist");
        let db = Db::connect("sqlite::memory:").await.expect("memory db");
        let legacy_dir = archive_dir(&dir);
        let legacy = write_archive(&legacy_dir, &[saved(9, 1)], 1).expect("legacy archive");
        let rows: Vec<SavedTorrent> = (0..6).map(|seed| saved(seed, i64::from(seed))).collect();
        db.upsert_dht_radar_torrents(&rows)
            .await
            .expect("insert rows");

        let written = flush_archive(&db, &legacy_dir, 1).await.expect("flush");
        assert_eq!(written.len(), 6);
        assert!(written.iter().all(|path| path.exists()));
        assert!(legacy.exists(), "旧版归档不被删除");
        assert_eq!(chunk_files(&legacy_dir).len(), 6, "归档不自动轮转");

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[tokio::test]
    async fn zero_step_disables_archiving() {
        let dir = temp_dir("disabled");
        let db = Db::connect("sqlite::memory:").await.expect("memory db");
        db.upsert_dht_radar_torrents(&[saved(1, 1)])
            .await
            .expect("insert");
        assert!(
            flush_archive(&db, &archive_dir(&dir), 0)
                .await
                .expect("flush")
                .is_empty()
        );
        assert!(!archive_dir(&dir).exists());
        assert_eq!(
            db.pending_dht_radar_archive(10)
                .await
                .expect("pending")
                .len(),
            1
        );

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
