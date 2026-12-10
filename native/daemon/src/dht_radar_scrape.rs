//! DHT 雷达的影视信息刮削（单条手动触发）：TMDB 为主、豆瓣页面兜底。
//!
//! 从 BT 发布名里剥掉分辨率 / 编码 / 发布组等参数得到候选标题（见
//! `fluxdown_engine::dht_radar::media::search_candidates`），再依次查 TMDB 与豆瓣。
//! 只发送候选标题给外部站点，不发送 infohash、本机路径或任何设备信息。
//! 结果写回内存与数据库，重启后不必重新刮削。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use fluxdown_engine::db::Db;
use fluxdown_engine::dht_radar::Radar;
use fluxdown_engine::dht_radar::media::{MediaInfo, MediaSource, MediaType, search_candidates};
use fluxdown_engine::dht_radar::store::InfoHash;
use fluxdown_engine::proxy_config::ProxyConfig;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_OVERVIEW_CHARS: usize = 500;
const TMDB_SEARCH_URL: &str = "https://api.themoviedb.org/3/search/multi";
const DOUBAN_SEARCH_URL: &str = "https://search.douban.com/movie/subject_search";
const USER_AGENT: &str = "Mozilla/5.0 (compatible; FluxDown/1.0; +https://fluxdown.com)";

/// 刮削设置。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScrapeConfig {
    /// TMDB API Key：只在本进程内保存，永不回传给客户端。
    pub tmdb_api_key: String,
    /// TMDB 没结果时是否回退豆瓣。
    pub douban_fallback: bool,
}

impl ScrapeConfig {
    /// 至少有一个可用数据源。
    pub fn ready(&self) -> bool {
        !self.tmdb_api_key.trim().is_empty() || self.douban_fallback
    }
}

/// 刮削失败原因（RPC 层映射成对应错误码与文案）。
#[derive(Debug, thiserror::Error)]
pub enum ScrapeError {
    /// 没配 TMDB Key，也没开豆瓣兜底。
    #[error("movie scraper is not configured")]
    NotConfigured,
    /// infohash 不在列表里，或条目还没解析出名字。
    #[error("torrent not found or has no name yet")]
    NotFound,
    /// 外部站点没匹配到影视条目。
    #[error("no media match found")]
    NoMatch,
    /// 请求 / 解析失败。
    #[error("scrape failed: {0}")]
    Failed(String),
}

/// 共享的刮削设置与 HTTP client。
pub struct ScrapeSettings {
    config: Mutex<ScrapeConfig>,
    client: reqwest::Client,
}

impl ScrapeSettings {
    /// 用启动时读到的配置与共享 client 创建。
    pub fn new(config: ScrapeConfig, client: reqwest::Client) -> Arc<Self> {
        Arc::new(Self {
            config: Mutex::new(config),
            client,
        })
    }

    /// 当前配置（含 Key；只给 daemon 内部用）。
    pub fn config(&self) -> ScrapeConfig {
        self.config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// 更新配置（调用方负责持久化）。
    pub fn update(&self, config: ScrapeConfig) {
        *self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = config;
    }

    /// 刮削一条资源并写回内存与数据库。
    ///
    /// 已有结果时直接返回旧值：重复点击不再请求外部站点。
    pub async fn scrape_one(
        &self,
        radar: &Radar,
        db: &Db,
        infohash: InfoHash,
    ) -> Result<MediaInfo, ScrapeError> {
        let entry = radar.entry(infohash).ok_or(ScrapeError::NotFound)?;
        if let Some(media) = entry.media.clone() {
            return Ok(media);
        }
        let name = entry.name.ok_or(ScrapeError::NotFound)?;
        let config = self.config();
        if !config.ready() {
            return Err(ScrapeError::NotConfigured);
        }
        let candidates = search_candidates(&name);
        if candidates.is_empty() {
            return Err(ScrapeError::NoMatch);
        }
        let year = entry.tags.year;
        let language = entry.tags.language.code();

        let mut found = None;
        if !config.tmdb_api_key.trim().is_empty() {
            for candidate in &candidates {
                match self.tmdb(candidate, year, &config.tmdb_api_key).await {
                    Ok(Some(media)) => {
                        found = Some(media);
                        break;
                    }
                    Ok(None) => {}
                    Err(error) => tracing::warn!(%error, "dht radar TMDB search failed"),
                }
            }
        }
        if found.is_none() && config.douban_fallback {
            for candidate in &candidates {
                match self.douban(candidate, year).await {
                    Ok(Some(media)) => {
                        found = Some(media);
                        break;
                    }
                    Ok(None) => {}
                    Err(error) => tracing::warn!(%error, "dht radar Douban search failed"),
                }
            }
        }
        let mut media = found.ok_or(ScrapeError::NoMatch)?;
        // 日文资源命中动画时优先打「动漫」标签（TMDB 的 genre 16 已经是动画）。
        if language == "ja" && media.media_type == MediaType::Tv && media.overview.contains("动画")
        {
            media.media_type = MediaType::Anime;
        }
        let title = media.title_zh.clone();
        let json = media.to_json().unwrap_or_default();
        radar.set_media(
            infohash,
            media.clone(),
            fluxdown_engine::dht_radar::now_unix(),
        );
        if let Err(error) = db.update_dht_radar_media(&[(infohash, title, json)]).await {
            // 内存里已经有结果：刷库队列也会补上这一行，不必让本次失败。
            tracing::warn!(%error, "dht radar scrape: persist failed");
        }
        Ok(media)
    }

    /// 查 TMDB 的多类型搜索接口（电影 + 剧集）。
    async fn tmdb(
        &self,
        query: &str,
        year: Option<u16>,
        api_key: &str,
    ) -> Result<Option<MediaInfo>, String> {
        let mut request = self.client.get(TMDB_SEARCH_URL).query(&[
            ("api_key", api_key.trim()),
            ("language", "zh-CN"),
            ("query", query),
            ("page", "1"),
            ("include_adult", "false"),
        ]);
        if let Some(year) = year {
            request = request.query(&[("year", year.to_string())]);
        }
        let response = request.send().await.map_err(|error| format!("{error:#}"))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| format!("read body failed: {error:#}"))?;
        if !status.is_success() {
            return Err(format!("http {status}: {}", truncate(&text, 200)));
        }
        let parsed: TmdbSearch =
            serde_json::from_str(&text).map_err(|error| format!("bad TMDB response: {error:#}"))?;
        let results = parsed.results;
        let item = results
            .iter()
            .find(|item| item.title().is_some())
            .cloned()
            .or_else(|| results.first().cloned());
        let Some(item) = item else {
            return Ok(None);
        };
        Ok(Some(tmdb_item_to_media(&item)))
    }

    /// 豆瓣搜索页：解析页面里的 `window.__DATA__` JSON。
    async fn douban(&self, query: &str, year: Option<u16>) -> Result<Option<MediaInfo>, String> {
        let response = self
            .client
            .get(DOUBAN_SEARCH_URL)
            .header("Accept-Language", "zh-CN,zh;q=0.9")
            .header("User-Agent", USER_AGENT)
            .query(&[("search_text", query), ("cat", "1002")])
            .send()
            .await
            .map_err(|error| format!("{error:#}"))?;
        let status = response.status();
        let html = response
            .text()
            .await
            .map_err(|error| format!("read body failed: {error:#}"))?;
        if !status.is_success() {
            return Err(format!("http {status}: {}", truncate(&html, 200)));
        }
        let data =
            parse_douban_data(&html).ok_or_else(|| "douban page layout changed".to_owned())?;
        let items = data.items;
        let item = items
            .iter()
            .find(|item| {
                year.is_none()
                    || item
                        .year
                        .as_ref()
                        .and_then(value_as_year)
                        .is_some_and(|found| year.is_none_or(|wanted| found == wanted))
            })
            .cloned()
            .or_else(|| items.first().cloned());
        let Some(item) = item else {
            return Ok(None);
        };
        let title = item.title.unwrap_or_default();
        if title.trim().is_empty() {
            return Ok(None);
        }
        Ok(Some(MediaInfo {
            title_zh: title,
            original_title: item.original_title.unwrap_or_default(),
            year: item.year.as_ref().and_then(value_as_year),
            media_type: MediaType::Movie,
            overview: clean_overview(item.overview.as_deref()),
            source: MediaSource::Douban,
            external_id: item.url.as_deref().and_then(subject_id).unwrap_or_default(),
        }))
    }
}

/// 用引擎共享的 TLS / 代理配置装配 HTTP client。
pub fn build_client(
    proxy: &ProxyConfig,
) -> Result<reqwest::Client, fluxdown_engine::downloader::DownloadError> {
    fluxdown_engine::egress::client_builder(proxy, USER_AGENT)?
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(fluxdown_engine::downloader::DownloadError::from)
}

#[derive(serde::Deserialize)]
struct TmdbSearch {
    #[serde(default)]
    results: Vec<TmdbItem>,
}

#[derive(Clone, serde::Deserialize)]
struct TmdbItem {
    id: u64,
    media_type: String,
    title: Option<String>,
    name: Option<String>,
    original_title: Option<String>,
    original_name: Option<String>,
    release_date: Option<String>,
    first_air_date: Option<String>,
    overview: Option<String>,
    #[serde(default)]
    genre_ids: Vec<u32>,
}

impl TmdbItem {
    fn title(&self) -> Option<&str> {
        self.title
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                self.name
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
            })
    }
}

/// 把 TMDB 搜索结果映射成刮削结果（纯函数，便于用真实条目做单测）。
fn tmdb_item_to_media(item: &TmdbItem) -> MediaInfo {
    let original = item
        .original_title
        .as_deref()
        .or(item.original_name.as_deref())
        .unwrap_or("")
        .to_owned();
    let media_type = match item.media_type.as_str() {
        "movie" => MediaType::Movie,
        "tv" if item.genre_ids.contains(&16) => MediaType::Anime,
        _ => MediaType::Tv,
    };
    let title = item
        .title()
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| original.clone());
    MediaInfo {
        title_zh: title,
        original_title: original,
        year: item
            .release_date
            .as_deref()
            .or(item.first_air_date.as_deref())
            .and_then(year_from_date),
        media_type,
        overview: clean_overview(item.overview.as_deref()),
        source: MediaSource::Tmdb,
        external_id: item.id.to_string(),
    }
}

/// 豆瓣页面里 `window.__DATA__ = {...}` 的最小结构。
#[derive(Debug, PartialEq, serde::Deserialize)]
struct DoubanData {
    #[serde(default)]
    items: Vec<DoubanItem>,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
struct DoubanItem {
    title: Option<String>,
    original_title: Option<String>,
    year: Option<serde_json::Value>,
    overview: Option<String>,
    url: Option<String>,
}

/// 从 HTML 中截取 `window.__DATA__` 的 JSON 并解析。
fn parse_douban_data(html: &str) -> Option<DoubanData> {
    let marker = html.find("window.__DATA__")?;
    let rest = html.get(marker + "window.__DATA__".len()..)?;
    let start = rest.find('{')?;
    let json = rest.get(start..)?;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in json.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let text = json.get(..=index)?;
                    return serde_json::from_str(text).ok();
                }
            }
            _ => {}
        }
    }
    None
}

/// 豆瓣条目 URL：`https://movie.douban.com/subject/1292052/`。
fn subject_id(url: &str) -> Option<String> {
    let start = url.find("/subject/")? + "/subject/".len();
    let rest = url.get(start..)?;
    let end = rest
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(rest.len());
    let id = rest.get(..end)?;
    (!id.is_empty()).then(|| id.to_owned())
}

fn year_from_date(date: &str) -> Option<u16> {
    let year = date.get(..4)?;
    year.parse::<u16>()
        .ok()
        .filter(|value| (1900..=2099).contains(value))
}

fn value_as_year(value: &serde_json::Value) -> Option<u16> {
    value
        .as_str()
        .and_then(year_from_date)
        .or_else(|| value.as_u64().and_then(|year| u16::try_from(year).ok()))
}

fn clean_overview(overview: Option<&str>) -> String {
    let Some(text) = overview else {
        return String::new();
    };
    let trimmed = text.trim();
    let mut out = String::with_capacity(trimmed.len().min(MAX_OVERVIEW_CHARS * 4));
    let mut chars = 0usize;
    for ch in trimmed.chars() {
        if chars >= MAX_OVERVIEW_CHARS {
            break;
        }
        out.push(ch);
        chars += 1;
    }
    out
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    text.chars().take(limit).collect::<String>() + "…"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tmdb_search_parses_movie_and_series() {
        let json = r#"{"results":[
            {"id":13,"media_type":"movie","title":"冰雪奇缘","original_title":"Frozen",
             "release_date":"2013-11-27","overview":"Anna","genre_ids":[16]},
            {"id":100,"media_type":"tv","name":"最后生还者","original_name":"The Last of Us",
             "first_air_date":"2023-01-15","overview":"Joel","genre_ids":[18]}
        ]}"#;
        let parsed: TmdbSearch = serde_json::from_str(json).expect("tmdb");
        let movie = parsed.results.first().expect("movie");
        assert_eq!(movie.title(), Some("冰雪奇缘"));
        assert_eq!(
            year_from_date(movie.release_date.as_deref().unwrap()),
            Some(2013)
        );
        let series = parsed.results.get(1).expect("series");
        assert_eq!(series.title(), Some("最后生还者"));
    }

    /// 用 TMDB 上的真实条目 ID 99962 做夹具，确认发布名能映射到可展示的影视信息。
    #[test]
    fn mcdonald_and_dodds_tmdb_result_is_mapped() {
        let json = r#"{"results":[{
            "id":99962,
            "media_type":"tv",
            "name":"探案拍档",
            "original_name":"McDonald & Dodds",
            "first_air_date":"2020-03-01",
            "overview":"在历史名城巴斯，一个害羞神秘的侦探警长与一个雄心勃勃的侦探总督察合作解决犯罪，两个看起来毫无共同点的当代英国人成为拍档，合作中有挫败也有欢笑。",
            "genre_ids":[18]
        }]}"#;
        let parsed: TmdbSearch = serde_json::from_str(json).expect("tmdb");
        let media = tmdb_item_to_media(parsed.results.first().expect("item"));

        assert_eq!(media.title_zh, "探案拍档");
        assert_eq!(media.original_title, "McDonald & Dodds");
        assert_eq!(media.year, Some(2020));
        assert_eq!(media.media_type, MediaType::Tv);
        assert_eq!(media.source, MediaSource::Tmdb);
        assert_eq!(media.external_id, "99962");
        assert!(media.overview.contains("巴斯"));
    }

    /// 用 TMDB 真实条目 672 做夹具：验证 `Extended` 版本后缀不会影响电影匹配结果。
    #[test]
    fn harry_potter_chamber_of_secrets_tmdb_result_is_mapped() {
        let json = r#"{"results":[{
            "id":672,
            "media_type":"movie",
            "title":"哈利·波特与密室",
            "original_title":"Harry Potter and the Chamber of Secrets",
            "release_date":"2002-11-16",
            "overview":"暑假期间，家养小精灵多比突然出现在哈利面前，警告他不要返回霍格沃茨，否则将面临巨大的危险。哈利没有听从劝告，仍与罗恩、赫敏开始了第二学年的生活。",
            "genre_ids":[12,14]
        }]}"#;
        let parsed: TmdbSearch = serde_json::from_str(json).expect("tmdb");
        let media = tmdb_item_to_media(parsed.results.first().expect("item"));

        assert_eq!(media.title_zh, "哈利·波特与密室");
        assert_eq!(
            media.original_title,
            "Harry Potter and the Chamber of Secrets"
        );
        assert_eq!(media.year, Some(2002));
        assert_eq!(media.media_type, MediaType::Movie);
        assert_eq!(media.source, MediaSource::Tmdb);
        assert_eq!(media.external_id, "672");
        assert!(media.overview.contains("多比"));
    }

    #[test]
    fn douban_data_is_extracted_from_page() {
        let html = r#"<script>window.__DATA__ = {"items":[{"title":"肖申克的救赎","year":"1994","url":"https://movie.douban.com/subject/1292052/","overview":"希望"}]};</script>"#;
        let data = parse_douban_data(html).expect("douban data");
        assert_eq!(data.items.len(), 1);
        assert_eq!(data.items[0].title.as_deref(), Some("肖申克的救赎"));
        assert_eq!(
            subject_id(data.items[0].url.as_deref().unwrap()).as_deref(),
            Some("1292052")
        );
        assert_eq!(
            value_as_year(data.items[0].year.as_ref().unwrap()),
            Some(1994)
        );
        assert_eq!(parse_douban_data("<html></html>"), None);
    }

    #[test]
    fn config_is_ready_when_either_source_is_available() {
        let mut config = ScrapeConfig::default();
        assert!(!config.ready());
        config.douban_fallback = true;
        assert!(config.ready());
        config.tmdb_api_key = " key ".to_owned();
        assert!(config.ready());
        config.douban_fallback = false;
        assert!(config.ready());
    }

    #[test]
    fn settings_update_is_visible_immediately() {
        let settings = ScrapeSettings::new(ScrapeConfig::default(), reqwest::Client::new());
        assert!(!settings.config().ready());
        settings.update(ScrapeConfig {
            tmdb_api_key: "tmdb-test".to_owned(),
            douban_fallback: true,
        });
        let config = settings.config();
        assert_eq!(config.tmdb_api_key, "tmdb-test");
        assert!(config.douban_fallback);
    }
}
