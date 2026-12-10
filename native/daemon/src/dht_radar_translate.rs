//! DHT 雷达的在线翻译（可选）：把非中文种子名换成中文标题。
//!
//! 默认关闭。开启后按 OpenAI 兼容的 `/chat/completions` 接口逐条翻译：**只发送种子名**
//! （它本来就是 DHT 上的公开数据），不发送 infohash、本地路径或任何设备信息。译文写回
//! 内存与数据库，重启后不必重新翻一遍。
//!
//! 调度放在 daemon 而不是引擎：引擎的雷达线程是阻塞 IO、不跑异步运行时，而这里要发
//! HTTPS 请求并写数据库。失败退避由引擎侧的状态机控制（`store::fail_translation`）。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use fluxdown_engine::db::Db;
use fluxdown_engine::dht_radar::Radar;
use fluxdown_engine::proxy_config::ProxyConfig;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

/// 每轮最多翻译多少条：控成本，也让新采到的条目尽快轮到。
const BATCH: usize = 10;
/// 两条之间的最小间隔，避免把接口打爆。
const PACING: Duration = Duration::from_millis(400);
/// 空闲轮询间隔：没有候选时多久看一次。
const IDLE: Duration = Duration::from_secs(10);
/// 单条请求超时。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// 译文长度上限（字符）。
const MAX_TITLE_CHARS: usize = 120;
/// 交给模型的系统提示：只输出标题，去掉画质 / 编码 / 发布组等参数。
const SYSTEM_PROMPT: &str = "你是一个资源名翻译器。把用户给出的 BT 资源名翻译成简洁的简体中文标题：\
保留作品名、季集与关键描述，去掉分辨率、编码、音轨、发布组等发布参数；\
只输出标题本身，不要解释、不要引号、不要换行。";

/// 在线翻译设置。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TranslateConfig {
    /// 是否开启。
    pub enabled: bool,
    /// OpenAI 兼容的接口地址（含版本段）。
    pub base_url: String,
    /// 模型名。
    pub model: String,
    /// API Key：只在本进程内保存，永不回传给客户端。
    pub api_key: String,
}

impl TranslateConfig {
    /// 是否具备真正发请求的条件（地址与模型都填了才动手）。
    pub fn ready(&self) -> bool {
        self.enabled && !self.base_url.trim().is_empty() && !self.model.trim().is_empty()
    }

    /// 请求地址：允许用户填到 `/v1`，也允许直接填完整的 `/chat/completions`。
    fn endpoint(&self) -> String {
        let base = self.base_url.trim().trim_end_matches('/');
        if base.ends_with("/chat/completions") {
            base.to_owned()
        } else {
            format!("{base}/chat/completions")
        }
    }
}

/// 共享的翻译设置：RPC 改、后台任务读。
pub struct TranslateSettings {
    config: Mutex<TranslateConfig>,
    wake: Notify,
}

impl TranslateSettings {
    /// 用启动时读到的配置创建。
    pub fn new(config: TranslateConfig) -> Arc<Self> {
        Arc::new(Self {
            config: Mutex::new(config),
            wake: Notify::new(),
        })
    }

    /// 当前配置（含 Key；只给 daemon 内部用）。
    pub fn config(&self) -> TranslateConfig {
        self.config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// 更新配置并立刻唤醒后台任务（开启 / 改了地址后不必等下一轮）。
    pub fn update(&self, config: TranslateConfig) {
        *self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = config;
        self.wake.notify_waiters();
    }

    /// 唤醒后台任务。
    pub fn wake(&self) {
        self.wake.notify_waiters();
    }
}

/// 启动翻译任务；`cancel` 触发后任务退出。
pub fn spawn(
    settings: Arc<TranslateSettings>,
    radar: Arc<Radar>,
    db: Db,
    proxy: ProxyConfig,
    cancel: CancellationToken,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        // 与下载 / egress 共用进程级 TLS 配置与代理；Windows 上单独 builder 会因
        // feature 合并后的 TLS 后端差异被部分站点 403（见 .omp/knowledge/pitfalls.md）。
        let client = match fluxdown_engine::egress::client_builder(&proxy, "")
            .map(|builder| builder.timeout(REQUEST_TIMEOUT))
            .and_then(|builder| {
                builder
                    .build()
                    .map_err(fluxdown_engine::downloader::DownloadError::from)
            }) {
            Ok(client) => client,
            Err(error) => {
                tracing::warn!(error = %error, "dht radar translate: build http client failed");
                return;
            }
        };
        loop {
            let config = settings.config();
            if !config.ready() {
                wait(&settings, &cancel, IDLE).await;
                if cancel.is_cancelled() {
                    return;
                }
                continue;
            }
            let candidates =
                radar.translation_candidates(BATCH, fluxdown_engine::dht_radar::now_unix());
            if candidates.is_empty() {
                wait(&settings, &cancel, IDLE).await;
                if cancel.is_cancelled() {
                    return;
                }
                continue;
            }
            let mut written = Vec::new();
            for (infohash, name) in candidates {
                if cancel.is_cancelled() {
                    // 已写成功的先落库，别让它们随取消丢掉。
                    flush(&db, &written).await;
                    return;
                }
                if !radar.begin_translation(infohash, fluxdown_engine::dht_radar::now_unix()) {
                    continue;
                }
                match translate(&client, &config, &name).await {
                    Ok(title) => {
                        radar.set_translation(
                            infohash,
                            title.clone(),
                            fluxdown_engine::dht_radar::now_unix(),
                        );
                        written.push((infohash, title));
                    }
                    Err(error) => {
                        tracing::warn!(
                            error = %error,
                            "dht radar translate failed; backing off"
                        );
                        radar.fail_translation(infohash, fluxdown_engine::dht_radar::now_unix());
                    }
                }
                tokio::time::sleep(PACING).await;
            }
            flush(&db, &written).await;
        }
    })
}

/// 等一次唤醒或超时（两者都是「再看一眼」）。
async fn wait(settings: &TranslateSettings, cancel: &CancellationToken, duration: Duration) {
    tokio::select! {
        _ = cancel.cancelled() => {}
        _ = settings.wake.notified() => {}
        _ = tokio::time::sleep(duration) => {}
    }
}

/// 把这一轮的译文写进数据库；写失败只记日志（内存里已经有译文，下次落库会补上）。
async fn flush(db: &Db, written: &[(fluxdown_engine::dht_radar::store::InfoHash, String)]) {
    if written.is_empty() {
        return;
    }
    if let Err(error) = db.update_dht_radar_titles(written).await {
        tracing::warn!(error = %error, count = written.len(), "dht radar translate: persist failed");
    }
}

/// 调一次接口，返回清洗后的中文标题。
async fn translate(
    client: &reqwest::Client,
    config: &TranslateConfig,
    name: &str,
) -> Result<String, String> {
    let body = serde_json::json!({
        "model": config.model.trim(),
        "temperature": 0,
        "max_tokens": 200,
        "messages": [
            { "role": "system", "content": SYSTEM_PROMPT },
            { "role": "user", "content": name },
        ],
    });
    let mut request = client.post(config.endpoint()).json(&body);
    if !config.api_key.trim().is_empty() {
        request = request.bearer_auth(config.api_key.trim());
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
    let parsed: ChatResponse =
        serde_json::from_str(&text).map_err(|error| format!("bad response: {error:#}"))?;
    let content = parsed
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .unwrap_or_default();
    clean_title(&content).ok_or_else(|| "empty translation".to_owned())
}

/// OpenAI 兼容的应答（只取第一个 choice 的文本）。
#[derive(serde::Deserialize)]
struct ChatResponse {
    #[serde(default)]
    choices: Vec<Choice>,
}

#[derive(serde::Deserialize)]
struct Choice {
    message: Message,
}

#[derive(serde::Deserialize)]
struct Message {
    #[serde(default)]
    content: Option<String>,
}

/// 清洗模型输出：取第一行、去掉包裹的引号、压空白、截断超长标题。
fn clean_title(raw: &str) -> Option<String> {
    let first_line = raw.lines().find(|line| !line.trim().is_empty())?;
    let trimmed = first_line
        .trim()
        .trim_matches(|ch: char| {
            matches!(
                ch,
                '"' | '\'' | '`' | '「' | '」' | '『' | '』' | '“' | '”' | '‘' | '’' | '«' | '»'
            )
        })
        .trim();
    let mut out = String::with_capacity(trimmed.len().min(MAX_TITLE_CHARS * 4));
    let mut pending_space = false;
    let mut chars = 0usize;
    for ch in trimmed.chars() {
        if ch.is_whitespace() || ch.is_control() {
            pending_space = !out.is_empty();
            continue;
        }
        if chars >= MAX_TITLE_CHARS {
            break;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
            chars += 1;
        }
        out.push(ch);
        chars += 1;
    }
    let title = out.trim();
    (!title.is_empty()).then(|| title.to_owned())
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
    fn endpoint_accepts_both_shapes() {
        let mut config = TranslateConfig {
            base_url: "https://api.openai.com/v1".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            config.endpoint(),
            "https://api.openai.com/v1/chat/completions"
        );
        config.base_url = "http://127.0.0.1:11434/v1/".to_owned();
        assert_eq!(
            config.endpoint(),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
        config.base_url = "https://example.com/v1/chat/completions".to_owned();
        assert_eq!(config.endpoint(), "https://example.com/v1/chat/completions");
    }

    #[test]
    fn ready_requires_enabled_url_and_model() {
        let mut config = TranslateConfig::default();
        assert!(!config.ready());
        config.enabled = true;
        assert!(!config.ready(), "缺地址与模型时不该发请求");
        config.base_url = " https://api.openai.com/v1 ".to_owned();
        config.model = "gpt-4o-mini".to_owned();
        assert!(config.ready());
        config.enabled = false;
        assert!(!config.ready());
    }

    #[test]
    fn title_is_cleaned_and_capped() {
        assert_eq!(
            clean_title("\"冰雪奇缘\"\n（2013）").as_deref(),
            Some("冰雪奇缘")
        );
        assert_eq!(clean_title("\"'\"").as_deref(), None, "只有引号时视为空");
        assert_eq!(clean_title("«冰雪奇缘»").as_deref(), Some("冰雪奇缘"));
        assert_eq!(clean_title("第一行\n第二行").as_deref(), Some("第一行"));
        let long = "长".repeat(MAX_TITLE_CHARS + 20);
        assert_eq!(
            clean_title(&long).map(|title| title.chars().count()),
            Some(MAX_TITLE_CHARS)
        );
    }

    #[test]
    fn settings_update_is_visible_immediately() {
        let settings = TranslateSettings::new(TranslateConfig::default());
        assert!(!settings.config().enabled);
        settings.update(TranslateConfig {
            enabled: true,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4o-mini".to_owned(),
            api_key: "sk-test".to_owned(),
        });
        let config = settings.config();
        assert!(config.enabled);
        assert_eq!(config.api_key, "sk-test");
    }
}
