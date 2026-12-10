//! 活动栏「DHT 种子雷达」页：展示引擎被动采集到的种子，支持搜索、排序、刷新、加入下载与复制磁力。
//!
//! 数据面是 `daemon.dht.radar.*`（见 `native/daemon/src/dht_radar_rpc.rs`）；采集本身跑在引擎线程里，
//! 本页只做轮询与呈现——列表是纯内存查询，3 秒一次刷新对 daemon 无压力。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use fluxdown_protocol::{
    ApplicationErrorCode, CreateTaskRequest, DaemonCreateTaskParams, DhtRadarClearDto,
    DhtRadarConfigDto, DhtRadarExportDto, DhtRadarImportDto, DhtRadarImportParams, DhtRadarItemDto,
    DhtRadarListDto, DhtRadarListParams, DhtRadarScrapeDto, DhtRadarScrapeParams,
    DhtRadarSetConfigParams, DhtRadarStatsDto, method,
};
use fluxdown_ui_components::{ButtonVariant, ControlExt as _, FluxIcon, card, loading_button};
use fluxdown_ui_i18n::Translator;
use fluxdown_ui_theme::active_theme;
use gpui::{
    Anchor, AnyElement, App, AppContext as _, ClickEvent, ClipboardItem, Context, Div, Entity,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions,
    Render, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::{
    Icon, Sizable as _, Size,
    button::Button as ComponentButton,
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    scroll::ScrollableElement as _,
    v_flex,
};
use serde_json::Value;

use crate::agent_client::AgentClient;
use crate::app::Desktop;

/// 列表一次拉取的条数（雷达侧上限 500）。
const PAGE_LIMIT: u32 = 200;
/// 轮询间隔。
const REFRESH_INTERVAL: Duration = Duration::from_secs(3);
/// 搜索框输入防抖：连续敲键只在停顿后提交一次查询。
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(200);
/// 搜索框宽度。
const SEARCH_WIDTH: f32 = 200.;
/// 操作列宽度（下载 / 复制 / 翻译三个按钮）。
const ACTIONS_WIDTH: f32 = 200.;
/// 语言筛选项（短码，与引擎 `classify::Language` 一一对应）；`None` 表示全部。
const LANGUAGE_FILTERS: [&str; 19] = [
    "zh", "ja", "ko", "ru", "uk", "en", "es", "fr", "de", "pt", "pl", "tr", "vi", "th", "ar", "he",
    "el", "hi", "unknown",
];
/// 内容类型筛选项（短码，与引擎 `classify::Kind` 一一对应）。
const KIND_FILTERS: [&str; 10] = [
    "movie", "series", "anime", "music", "software", "game", "ebook", "course", "pictures",
    "unknown",
];
/// 导出文件的建议名。
const EXPORT_FILE_NAME: &str = "fluxdown-dht-radar.json";
/// 导入文件的大小上限（与 daemon 侧一致）。
const MAX_IMPORT_BYTES: u64 = 16 * 1024 * 1024;

/// 排序方式，与 daemon 的 `sort` 参数一一对应。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    Recent,
    Peers,
    Size,
}

impl Sort {
    fn as_str(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Peers => "peers",
            Self::Size => "size",
        }
    }

    fn label_key(self) -> &'static str {
        match self {
            Self::Recent => "dhtRadarSortRecent",
            Self::Peers => "dhtRadarSortPeers",
            Self::Size => "dhtRadarSortSize",
        }
    }

    const ALL: [Self; 3] = [Self::Recent, Self::Peers, Self::Size];
}

/// 下拉筛选作用在哪个字段上。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FilterSlot {
    Language,
    Kind,
}

/// 短码 → i18n 键里的驼峰段（`zh` → `Zh`、`unknown` → `Unknown`）。
fn capitalize(code: &str) -> String {
    let mut chars = code.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// 雷达页视图。
pub(crate) struct DhtRadarView {
    translator: Translator,
    client: Arc<AgentClient>,
    items: Vec<DhtRadarItemDto>,
    total: u64,
    stats: Option<DhtRadarStatsDto>,
    config: Option<DhtRadarConfigDto>,
    sort: Sort,
    loading: bool,
    failed: bool,
    /// 配置切换 / 下载等写操作进行中，避免重复点击。
    busy: bool,
    /// 操作结果提示（成功或失败都放在这一行）。
    notice: Option<SharedString>,
    /// 最近一次请求的令牌：旧响应直接丢弃。
    request: u64,
    /// 清空存档的二次确认：第一次点击只切到「确认清空」。
    confirm_clear: bool,
    /// 只显示已解析出名字的条目。
    only_named: bool,
    /// 搜索框实体：输入只改它，防抖后才写进 [`Self::query`]。
    search: Entity<InputState>,
    /// 已提交的搜索关键字（空串表示不过滤）。
    query: String,
    /// 防抖世代号：连续输入只让最后一次提交查询。
    search_generation: Rc<Cell<u64>>,
    /// 当前正在手动刮削的 infohash（一次只跑一条）。
    scraping: Option<String>,
    /// 语言筛选（`None` = 全部）。
    language: Option<&'static str>,
    /// 内容类型筛选（`None` = 全部）。
    kind: Option<&'static str>,
    /// 「影视刮削」设置面板是否展开。
    show_scrape: bool,
    /// 豆瓣兜底开关的本地草稿。
    douban_fallback: bool,
    /// TMDB API Key：写-only，打开面板时不回填已保存的值。
    tmdb_key: Entity<InputState>,
}

impl DhtRadarView {
    /// 创建页面并立即拉一次数据。
    pub(crate) fn new(
        translator: Translator,
        client: Arc<AgentClient>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = translator.text("dhtRadarSearchPlaceholder").to_owned();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        cx.subscribe_in(&search, window, Self::handle_search_changed)
            .detach();
        let key_placeholder = translator.text("dhtRadarTmdbKeyPlaceholder").to_owned();
        let tmdb_key = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(key_placeholder)
                .masked(true)
        });
        let mut view = Self {
            translator,
            client,
            items: Vec::new(),
            total: 0,
            stats: None,
            config: None,
            sort: Sort::Recent,
            loading: false,
            failed: false,
            busy: false,
            notice: None,
            request: 0,
            confirm_clear: false,
            only_named: false,
            search,
            query: String::new(),
            search_generation: Rc::new(Cell::new(0)),
            scraping: None,
            language: None,
            kind: None,
            show_scrape: false,
            douban_fallback: false,
            tmdb_key,
        };
        view.refresh(cx);
        view.start_polling(cx);
        view
    }

    fn t(&self, key: &str) -> SharedString {
        SharedString::from(self.translator.text(key).to_owned())
    }

    /// 3 秒一次自动刷新；视图释放后循环自行退出。
    fn start_polling(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH_INTERVAL).await;
                let alive = this.update(cx, |this, cx| this.refresh(cx));
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.request = self.request.wrapping_add(1);
        let token = self.request;
        let client = Arc::clone(&self.client);
        let params = DhtRadarListParams {
            query: (!self.query.is_empty()).then(|| self.query.clone()),
            sort: Some(self.sort.as_str().to_owned()),
            offset: 0,
            limit: PAGE_LIMIT,
            named_only: self.only_named,
            language: self.language.map(str::to_owned),
            kind: self.kind.map(str::to_owned),
        };
        self.loading = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let list = client
                .call::<DhtRadarListParams, DhtRadarListDto>(
                    method::DAEMON_DHT_RADAR_LIST,
                    Some(params),
                )
                .await;
            let stats = client
                .call::<Value, DhtRadarStatsDto>(method::DAEMON_DHT_RADAR_STATS, None)
                .await;
            let config = client
                .call::<Value, DhtRadarConfigDto>(method::DAEMON_DHT_RADAR_CONFIG, None)
                .await;
            // 视图已释放时丢弃结果。
            drop(this.update(cx, |this, cx| {
                this.finish_refresh(token, list, stats, config, cx);
            }));
        })
        .detach();
    }

    fn finish_refresh(
        &mut self,
        token: u64,
        list: Result<DhtRadarListDto, fluxdown_protocol::RpcErrorData>,
        stats: Result<DhtRadarStatsDto, fluxdown_protocol::RpcErrorData>,
        config: Result<DhtRadarConfigDto, fluxdown_protocol::RpcErrorData>,
        cx: &mut Context<Self>,
    ) {
        if token != self.request {
            return;
        }
        self.loading = false;
        match list {
            Ok(page) => {
                self.failed = false;
                self.total = page.total;
                self.items = page.items;
            }
            Err(_) => self.failed = true,
        }
        if let Ok(stats) = stats {
            self.stats = Some(stats);
        }
        if let Ok(config) = config {
            self.config = Some(config);
        }
        cx.notify();
    }

    fn toggle_only_named(&mut self, cx: &mut Context<Self>) {
        self.only_named = !self.only_named;
        self.refresh(cx);
    }

    /// 搜索框内容变化：防抖后提交关键字并重拉列表（3 秒轮询会沿用同一个关键字）。
    fn handle_search_changed(
        &mut self,
        _input: &Entity<InputState>,
        event: &InputEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        let generation = self.search_generation.get().wrapping_add(1);
        self.search_generation.set(generation);
        let marker = Rc::clone(&self.search_generation);
        let input = self.search.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            // 输入法组词期间输入框里是预编辑文本（Linux 上常见），等候选确认再查询。
            loop {
                if marker.get() != generation {
                    return;
                }
                // 视图 / 输入框已释放时丢弃结果。
                let Ok(composing) = this.update(cx, |_, cx| input.read(cx).is_composing()) else {
                    return;
                };
                if !composing {
                    break;
                }
                cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            }
            drop(this.update(cx, |this, cx| {
                let query = input.read(cx).value().trim().to_owned();
                if query == this.query {
                    return;
                }
                this.query = query;
                this.refresh(cx);
            }));
        })
        .detach();
    }

    fn set_sort(&mut self, sort: Sort, cx: &mut Context<Self>) {
        if self.sort == sort {
            return;
        }
        self.sort = sort;
        self.refresh(cx);
    }

    fn set_language(&mut self, language: Option<&'static str>, cx: &mut Context<Self>) {
        if self.language == language {
            return;
        }
        self.language = language;
        self.refresh(cx);
    }

    fn set_kind(&mut self, kind: Option<&'static str>, cx: &mut Context<Self>) {
        if self.kind == kind {
            return;
        }
        self.kind = kind;
        self.refresh(cx);
    }

    /// 展开 / 收起「影视刮削」面板；展开时同步豆瓣兜底草稿（Key 不回填）。
    fn toggle_scrape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_scrape = !self.show_scrape;
        if self.show_scrape {
            let (key_set, fallback) = self
                .config
                .as_ref()
                .map(|config| (config.tmdb_key_set, config.douban_fallback))
                .unwrap_or_default();
            self.douban_fallback = fallback;
            let key_placeholder = if key_set {
                self.t("dhtRadarTmdbKeySet")
            } else {
                self.t("dhtRadarTmdbKeyPlaceholder")
            };
            self.tmdb_key.update(cx, |input, cx| {
                input.set_placeholder(key_placeholder, window, cx);
                input.set_value("", window, cx);
            });
        }
        cx.notify();
    }

    /// 保存刮削设置：Key 留空表示不改动已保存的值。
    fn save_scrape(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let api_key = self.tmdb_key.read(cx).value().trim().to_owned();
        let fallback = self.douban_fallback;
        self.busy = true;
        self.notice = None;
        cx.notify();
        let client = Arc::clone(&self.client);
        let params = DhtRadarSetConfigParams {
            enabled: None,
            port: None,
            capacity: None,
            metadata: None,
            nodes: None,
            archive_threshold: None,
            tmdb_api_key: (!api_key.is_empty()).then_some(api_key),
            douban_fallback: Some(fallback),
        };
        cx.spawn(async move |this, cx| {
            let result = client
                .call::<DhtRadarSetConfigParams, DhtRadarConfigDto>(
                    method::DAEMON_DHT_RADAR_CONFIG_SET,
                    Some(params),
                )
                .await;
            drop(this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(config) => {
                        this.config = Some(config);
                        this.notice = Some(this.t("dhtRadarScrapeSaved"));
                    }
                    Err(_) => this.notice = Some(this.t("dhtRadarActionFailed")),
                }
                cx.notify();
            }));
        })
        .detach();
    }

    /// 手动刮削一条资源：只在该行的按钮上触发。
    fn scrape_one(&mut self, item: &DhtRadarItemDto, cx: &mut Context<Self>) {
        if self.busy || item.name.is_none() || item.media.is_some() {
            return;
        }
        self.busy = true;
        self.scraping = Some(item.info_hash.clone());
        self.notice = None;
        cx.notify();
        let client = Arc::clone(&self.client);
        let params = DhtRadarScrapeParams {
            info_hash: item.info_hash.clone(),
        };
        cx.spawn(async move |this, cx| {
            let result = client
                .call::<DhtRadarScrapeParams, DhtRadarScrapeDto>(
                    method::DAEMON_DHT_RADAR_SCRAPE,
                    Some(params),
                )
                .await;
            drop(this.update(cx, |this, cx| {
                this.busy = false;
                this.scraping = None;
                match result {
                    Ok(_) => {
                        this.notice = Some(this.t("dhtRadarScraped"));
                        this.refresh(cx);
                    }
                    Err(_) => {
                        this.notice = Some(this.t("dhtRadarScrapeFailed"));
                        cx.notify();
                    }
                }
            }));
        })
        .detach();
    }

    /// 开 / 关采集：写配置后立即重拉，配置项里包含新状态。
    fn toggle_enabled(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(config) = self.config.clone() else {
            return;
        };
        self.busy = true;
        self.notice = None;
        cx.notify();
        let client = Arc::clone(&self.client);
        let params = DhtRadarSetConfigParams {
            enabled: Some(!config.enabled),
            port: None,
            capacity: None,
            metadata: None,
            nodes: None,
            archive_threshold: None,
            tmdb_api_key: None,
            douban_fallback: None,
        };
        cx.spawn(async move |this, cx| {
            let result = client
                .call::<DhtRadarSetConfigParams, DhtRadarConfigDto>(
                    method::DAEMON_DHT_RADAR_CONFIG_SET,
                    Some(params),
                )
                .await;
            drop(this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(config) => {
                        let enabled = config.enabled;
                        this.config = Some(config);
                        this.notice = Some(this.t(if enabled {
                            "dhtRadarStarted"
                        } else {
                            "dhtRadarStoppedNotice"
                        }));
                        this.refresh(cx);
                    }
                    Err(_) => {
                        this.notice = Some(this.t("dhtRadarActionFailed"));
                        cx.notify();
                    }
                }
            }));
        })
        .detach();
    }

    /// 把磁力链接交给下载引擎。
    fn download(&mut self, item: &DhtRadarItemDto, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.notice = None;
        cx.notify();
        let client = Arc::clone(&self.client);
        let params = DaemonCreateTaskParams {
            request: CreateTaskRequest {
                url: item.magnet.clone(),
                file_name: String::new(),
                save_dir: String::new(),
                segments: 0,
                cookies: String::new(),
                referrer: String::new(),
                proxy_url: String::new(),
                user_agent: String::new(),
                queue_id: String::new(),
                checksum: String::new(),
                ignore_tls_errors: false,
                headers: None,
                torrent_b64: None,
                method: None,
                body: None,
                audio_url: None,
                start_paused: false,
                http_user: String::new(),
                http_password: String::new(),
                save_site_auth: false,
            },
            torrent_blob_id: None,
            unattended: false,
            hint_file_size: None,
            name_hint: item.name.clone(),
            category_route: None,
        };
        cx.spawn(async move |this, cx| {
            let result = client
                .call::<DaemonCreateTaskParams, Value>(method::DAEMON_TASK_CREATE, Some(params))
                .await;
            drop(this.update(cx, |this, cx| {
                this.busy = false;
                this.notice = Some(this.t(if result.is_ok() {
                    "dhtRadarDownloadStarted"
                } else {
                    "dhtRadarActionFailed"
                }));
                cx.notify();
            }));
        })
        .detach();
    }

    fn copy_magnet(&mut self, item: &DhtRadarItemDto, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(item.magnet.clone()));
        self.notice = Some(self.t("dhtRadarCopied"));
        cx.notify();
    }

    /// 清空已保存的存档与当前列表：第一次点击进入确认态，再点一次才真正删除。
    fn clear_saved(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if !self.confirm_clear {
            self.confirm_clear = true;
            self.notice = Some(self.t("dhtRadarClearHint"));
            cx.notify();
            return;
        }
        self.confirm_clear = false;
        self.busy = true;
        self.notice = None;
        cx.notify();
        let client = Arc::clone(&self.client);
        cx.spawn(async move |this, cx| {
            let result = client
                .call::<Value, DhtRadarClearDto>(method::DAEMON_DHT_RADAR_CLEAR, None)
                .await;
            drop(this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(cleared) => {
                        this.items.clear();
                        this.total = 0;
                        this.notice = Some(SharedString::from(format!(
                            "{} ({})",
                            this.t("dhtRadarCleared"),
                            cleared.removed
                        )));
                        this.refresh(cx);
                    }
                    Err(_) => {
                        this.notice = Some(this.t("dhtRadarActionFailed"));
                        cx.notify();
                    }
                }
            }));
        })
        .detach();
    }

    /// 导出全部已保存的种子：先选保存位置，再取 JSON 文本写盘。
    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let directory = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
        let receiver = cx.prompt_for_new_path(&directory, Some(EXPORT_FILE_NAME));
        let client = Arc::clone(&self.client);
        self.busy = true;
        self.notice = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            // 区分「用户主动取消」与「系统文件对话框打不开」：后者必须给出提示，
            // 否则点击导出后既不弹窗也不报错，看起来就像按钮没响应。
            let (path, prompt_error) = match receiver.await {
                Ok(Ok(Some(path))) => (Some(path), None),
                Ok(Ok(None)) => (None, None),
                Ok(Err(error)) => (None, Some(format!("{error:#}"))),
                Err(error) => (None, Some(error.to_string())),
            };
            let Some(path) = path else {
                let failed = prompt_error.is_some();
                drop(this.update_in(cx, |this, _, cx| {
                    this.busy = false;
                    if failed {
                        this.notice = Some(this.t("dhtRadarExportFailed"));
                    }
                    cx.notify();
                }));
                if let Some(error) = prompt_error {
                    log::warn!("dht radar export aborted: save dialog failed: {error:#}");
                }
                return;
            };
            log::info!("dht radar export: save path selected, requesting daemon export");
            // 旧的后台服务不认识新方法（应用更新后没完全退出重开）时，给出可操作的提示。
            let mut stale_service = false;
            let written = match client
                .call::<Value, DhtRadarExportDto>(method::DAEMON_DHT_RADAR_EXPORT, None)
                .await
            {
                Ok(dto) if dto.count > 0 => {
                    let count = dto.count;
                    let text = dto.text;
                    let path_display = path.display().to_string();
                    // 写盘失败不能吞掉：调用方要靠 `None` 区分失败并给出提示。
                    match cx
                        .background_executor()
                        .spawn(async move { std::fs::write(&path, text) })
                        .await
                    {
                        Ok(()) => {
                            log::info!("dht radar export: wrote {count} rows");
                            Some(count)
                        }
                        Err(error) => {
                            log::warn!(
                                "dht radar export write failed: {error}; path: {path_display}"
                            );
                            None
                        }
                    }
                }
                Ok(dto) => {
                    log::info!("dht radar export: daemon returned {} rows", dto.count);
                    Some(0)
                }
                Err(error) => {
                    stale_service = error.code == ApplicationErrorCode::Unsupported;
                    log::warn!("dht radar export: daemon RPC failed: {error:?}");
                    None
                }
            };
            drop(this.update_in(cx, |this, _, cx| {
                this.busy = false;
                this.notice = Some(match written {
                    None if stale_service => this.t("dhtRadarRestartRequired"),
                    None => this.t("dhtRadarExportFailed"),
                    Some(0) => this.t("dhtRadarExportEmpty"),
                    Some(count) => SharedString::from(
                        this.translator
                            .text_with("dhtRadarExported", &[("n", &count.to_string())]),
                    ),
                });
                cx.notify();
            }));
        })
        .detach();
    }

    /// 导入导出文件：读盘后交给 daemon 去重合并，再刷新列表。
    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.t("dhtRadarImport")),
        });
        let client = Arc::clone(&self.client);
        self.busy = true;
        self.notice = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            // 与导出同理：对话框失败不能当成用户取消，否则按钮看起来毫无反应。
            let (mut paths, prompt_error) = match receiver.await {
                Ok(Ok(paths)) => (paths.unwrap_or_default(), None),
                Ok(Err(error)) => (Vec::new(), Some(format!("{error:#}"))),
                Err(error) => (Vec::new(), Some(error.to_string())),
            };
            let Some(path) = paths.pop() else {
                let failed = prompt_error.is_some();
                drop(this.update_in(cx, |this, _, cx| {
                    this.busy = false;
                    if failed {
                        this.notice = Some(this.t("dhtRadarImportFailed"));
                    }
                    cx.notify();
                }));
                if let Some(error) = prompt_error {
                    log::warn!("dht radar import path prompt failed: {error}");
                }
                return;
            };
            let text = cx
                .background_executor()
                .spawn(async move {
                    let size = std::fs::metadata(&path).ok()?.len();
                    if size > MAX_IMPORT_BYTES {
                        return None;
                    }
                    std::fs::read_to_string(&path).ok()
                })
                .await;
            let mut stale_service = false;
            let result = match text {
                None => None,
                Some(text) => match client
                    .call::<DhtRadarImportParams, DhtRadarImportDto>(
                        method::DAEMON_DHT_RADAR_IMPORT,
                        Some(DhtRadarImportParams { text }),
                    )
                    .await
                {
                    Ok(dto) => Some(dto),
                    Err(error) => {
                        stale_service = error.code == ApplicationErrorCode::Unsupported;
                        None
                    }
                },
            };
            drop(this.update_in(cx, |this, _, cx| {
                this.busy = false;
                match result {
                    Some(dto) => {
                        this.notice = Some(SharedString::from(this.translator.text_with(
                            "dhtRadarImported",
                            &[
                                ("n", &dto.imported.to_string()),
                                ("skipped", &dto.skipped.to_string()),
                                ("invalid", &dto.invalid.to_string()),
                            ],
                        )));
                        this.refresh(cx);
                    }
                    None => {
                        this.notice = Some(this.t(if stale_service {
                            "dhtRadarRestartRequired"
                        } else {
                            "dhtRadarImportFailed"
                        }));
                        cx.notify();
                    }
                }
            }));
        })
        .detach();
    }

    /// 顶部统计条：运行状态 + 节点 / 种子 / 报文。
    fn stats_line(&self, cx: &App) -> Div {
        let tokens = active_theme(cx).tokens().clone();
        let extended = active_theme(cx).extended().clone();
        let mut parts: Vec<SharedString> = Vec::new();
        if let Some(stats) = self.stats.clone() {
            parts.push(SharedString::from(format!(
                "{}: {}",
                self.translator.text("dhtRadarNodes"),
                stats.nodes
            )));
            parts.push(SharedString::from(format!(
                "{}: {}",
                self.translator.text("dhtRadarTorrents"),
                stats.torrents
            )));
            parts.push(SharedString::from(format!(
                "{}: {}",
                self.translator.text("dhtRadarPackets"),
                stats.packets_received
            )));
            parts.push(SharedString::from(format!(
                "{}: {}",
                self.translator.text("dhtRadarWithMetadata"),
                stats.with_metadata
            )));
            parts.push(SharedString::from(format!(
                "{}: {}",
                self.translator.text("dhtRadarSaved"),
                stats.saved
            )));
            if stats.port > 0 {
                parts.push(SharedString::from(format!("UDP: {}", stats.port)));
            }
        }
        if let Some(config) = self.config.as_ref()
            && config.archive_threshold > 0
        {
            parts.push(SharedString::from(self.translator.text_with(
                "dhtRadarArchiveLimit",
                &[("n", &config.archive_threshold.to_string())],
            )));
        }
        let running = self.stats.as_ref().is_some_and(|stats| stats.running);
        let state = self.t(if running {
            "dhtRadarRunning"
        } else {
            "dhtRadarIdle"
        });
        h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap(tokens.spacing.sm)
            .text_size(extended.caption.size)
            .line_height(extended.caption.line_height)
            .text_color(extended.colors.text_tertiary)
            .child(
                div()
                    .px(tokens.spacing.xs)
                    .rounded(tokens.radius.sm)
                    .bg(if running {
                        tokens.colors.primary.opacity(0.14)
                    } else {
                        extended.colors.hairline
                    })
                    .text_color(if running {
                        tokens.colors.primary
                    } else {
                        extended.colors.text_tertiary
                    })
                    .child(state),
            )
            .children(parts.into_iter().map(|part| div().child(part)))
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let tokens = active_theme(cx).tokens().clone();
        let enabled = self.config.as_ref().is_some_and(|config| config.enabled);
        let toggle_label = self.t(if enabled {
            "dhtRadarDisable"
        } else {
            "dhtRadarEnable"
        });
        let mut bar = h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap(tokens.spacing.sm)
            .child(
                loading_button(
                    "dht-radar-toggle",
                    toggle_label,
                    if enabled {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Primary
                    },
                    self.busy,
                    cx,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_enabled(cx))),
            )
            .child(
                loading_button(
                    "dht-radar-refresh",
                    self.t("dhtRadarRefresh"),
                    ButtonVariant::Secondary,
                    self.loading,
                    cx,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh(cx))),
            )
            .child(
                loading_button(
                    "dht-radar-export",
                    self.t("dhtRadarExport"),
                    ButtonVariant::Secondary,
                    self.busy,
                    cx,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.export(window, cx))),
            )
            .child(
                loading_button(
                    "dht-radar-import",
                    self.t("dhtRadarImport"),
                    ButtonVariant::Secondary,
                    self.busy,
                    cx,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.import(window, cx))),
            );
        // 有存档时才显示：清空是不可撤销的写操作，放在次要按钮位并要二次确认。
        if self.stats.as_ref().is_some_and(|stats| stats.saved > 0) {
            bar = bar.child(
                loading_button(
                    "dht-radar-clear",
                    self.t(if self.confirm_clear {
                        "dhtRadarClearConfirm"
                    } else {
                        "dhtRadarClear"
                    }),
                    ButtonVariant::Secondary,
                    self.busy,
                    cx,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.clear_saved(cx))),
            );
        }
        if let Some(notice) = self.notice.clone() {
            bar = bar.child(
                div()
                    .text_size(tokens.typography.sm.size)
                    .text_color(active_theme(cx).extended().colors.text_tertiary)
                    .child(notice),
            );
        }
        bar.into_any_element()
    }

    /// 过滤条：关键字搜索 + 语言 / 类型 + 排序 + 「仅有名字」。
    ///
    /// 搜索与筛选都交给 daemon 侧（名称 / 中文标题子串、infohash 子串、离线识别出的语言与类型），
    /// 这里只负责输入防抖与重拉；3 秒轮询沿用同一组条件，不会把用户刚设的筛选刷掉。
    fn filter_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let tokens = active_theme(cx).tokens().clone();
        let language_label = match self.language {
            None => self.t("dhtRadarFilterAllLanguages"),
            Some(code) => self.t(&format!("dhtRadarLang{}", capitalize(code))),
        };
        let kind_label = match self.kind {
            None => self.t("dhtRadarFilterAllKinds"),
            Some(code) => self.t(&format!("dhtRadarKind{}", capitalize(code))),
        };
        let mut language_options: Vec<(Option<&'static str>, SharedString)> =
            vec![(None, self.t("dhtRadarFilterAllLanguages"))];
        for code in LANGUAGE_FILTERS {
            language_options.push((
                Some(code),
                self.t(&format!("dhtRadarLang{}", capitalize(code))),
            ));
        }
        let mut kind_options: Vec<(Option<&'static str>, SharedString)> =
            vec![(None, self.t("dhtRadarFilterAllKinds"))];
        for code in KIND_FILTERS {
            kind_options.push((
                Some(code),
                self.t(&format!("dhtRadarKind{}", capitalize(code))),
            ));
        }
        let mut bar = h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap(tokens.spacing.sm)
            .child(self.search_box(cx))
            .child(self.filter_menu(
                "dht-radar-language",
                language_label,
                FilterSlot::Language,
                language_options,
                cx,
            ))
            .child(self.filter_menu(
                "dht-radar-kind",
                kind_label,
                FilterSlot::Kind,
                kind_options,
                cx,
            ));
        for sort in Sort::ALL {
            bar = bar.child(
                filter_chip(
                    ("dht-radar-sort", sort as usize),
                    self.t(sort.label_key()),
                    self.sort == sort,
                    cx,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_sort(sort, cx))),
            );
        }
        bar = bar.child(
            filter_chip(
                "dht-radar-only-named",
                self.t("dhtRadarOnlyNamed"),
                self.only_named,
                cx,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_only_named(cx))),
        );
        bar.child(
            filter_chip(
                "dht-radar-translate-panel",
                self.t("dhtRadarScrape"),
                self.show_scrape,
                cx,
            )
            .on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_scrape(window, cx)),
            ),
        )
        .into_any_element()
    }

    fn search_box(&self, cx: &App) -> AnyElement {
        let theme = active_theme(cx);
        let extended = theme.extended();
        div()
            .flex_none()
            .w(theme.text_extent(SEARCH_WIDTH))
            .child(
                Input::new(&self.search)
                    .control(cx)
                    .w_full()
                    .cleanable(true)
                    .prefix(
                        Icon::new(FluxIcon::Search)
                            .size(extended.icon.md)
                            .text_color(extended.colors.text_tertiary),
                    ),
            )
            .into_any_element()
    }

    /// 筛选下拉：按钮 + 弹出菜单（菜单项是「全部」加各个短码对应的本地化名称）。
    fn filter_menu(
        &self,
        id: &'static str,
        label: SharedString,
        slot: FilterSlot,
        options: Vec<(Option<&'static str>, SharedString)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = active_theme(cx);
        let tokens = theme.tokens();
        let weak = cx.weak_entity();
        ComponentButton::new(id)
            .outline()
            .with_size(Size::Medium)
            .h(theme.density().control)
            .text_size(tokens.typography.sm.size)
            .label(label)
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                let mut menu = menu;
                for (value, label) in options.clone() {
                    let weak = weak.clone();
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                        drop(weak.update(cx, |this, cx| match slot {
                            FilterSlot::Language => this.set_language(value, cx),
                            FilterSlot::Kind => this.set_kind(value, cx),
                        }));
                    }));
                }
                menu
            })
            .into_any_element()
    }

    /// 识别标签（语言 / 类型 / 季集 / 年份 / 分辨率）的展示文字。
    fn tag_labels(&self, item: &DhtRadarItemDto) -> Vec<(SharedString, bool)> {
        let mut labels = Vec::new();
        let tags = &item.tags;
        if !tags.language.is_empty() && tags.language != "unknown" {
            labels.push((
                self.t(&format!("dhtRadarLang{}", capitalize(&tags.language))),
                false,
            ));
        }
        if !tags.kind.is_empty() && tags.kind != "unknown" {
            labels.push((
                self.t(&format!("dhtRadarKind{}", capitalize(&tags.kind))),
                true,
            ));
        }
        let mut season_episode = String::new();
        if let Some(season) = tags.season {
            season_episode.push_str(&format!("S{season:02}"));
        }
        if let Some(episode) = tags.episode {
            season_episode.push_str(&format!("E{episode:02}"));
        }
        if !season_episode.is_empty() {
            labels.push((SharedString::from(season_episode), false));
        }
        if let Some(year) = tags.year {
            labels.push((SharedString::from(year.to_string()), false));
        }
        if let Some(resolution) = tags.resolution.as_deref() {
            labels.push((
                SharedString::from(if resolution == "low" {
                    "<480p".to_owned()
                } else {
                    resolution.to_owned()
                }),
                false,
            ));
        }
        labels
    }

    fn tag_chip(&self, label: SharedString, accent: bool, cx: &App) -> Div {
        let theme = active_theme(cx);
        let tokens = theme.tokens();
        let extended = theme.extended();
        div()
            .flex_none()
            .px(tokens.spacing.xs)
            .rounded(tokens.radius.sm)
            .bg(if accent {
                tokens.colors.primary.opacity(0.14)
            } else {
                extended.colors.hairline
            })
            .text_color(if accent {
                tokens.colors.primary
            } else {
                extended.colors.text_tertiary
            })
            .text_size(extended.caption.size)
            .line_height(extended.caption.line_height)
            .child(label)
    }

    /// 「影视刮削」面板：TMDB API Key + 豆瓣兜底开关。
    fn scrape_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let tokens = active_theme(cx).tokens().clone();
        let extended = active_theme(cx).extended().clone();
        let key_set = self
            .config
            .as_ref()
            .is_some_and(|config| config.tmdb_key_set);
        card(cx)
            .flex()
            .flex_col()
            .w_full()
            .gap(tokens.spacing.xs)
            .p(tokens.spacing.sm)
            .text_size(tokens.typography.sm.size)
            .child(
                h_flex()
                    .items_center()
                    .gap(tokens.spacing.sm)
                    .child(
                        div()
                            .flex_none()
                            .w(px(96.))
                            .text_color(extended.colors.text_tertiary)
                            .child(self.t("dhtRadarScrape")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(extended.caption.size)
                            .text_color(extended.colors.text_tertiary)
                            .child(self.t("dhtRadarScrapeHint")),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(tokens.spacing.sm)
                    .child(
                        div()
                            .flex_none()
                            .w(px(96.))
                            .truncate()
                            .text_color(extended.colors.text_tertiary)
                            .child(self.t("dhtRadarTmdbApiKey")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.tmdb_key).control(cx).w_full()),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(tokens.spacing.sm)
                    .child(
                        div()
                            .flex_none()
                            .w(px(96.))
                            .truncate()
                            .text_color(extended.colors.text_tertiary)
                            .child(self.t("dhtRadarDoubanFallback")),
                    )
                    .child(
                        filter_chip(
                            "dht-radar-douban-fallback",
                            self.t(if self.douban_fallback {
                                "dhtRadarEnabled"
                            } else {
                                "dhtRadarDisabled"
                            }),
                            self.douban_fallback,
                            cx,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.douban_fallback = !this.douban_fallback;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(tokens.spacing.sm)
                    .child(
                        div()
                            .text_size(extended.caption.size)
                            .text_color(extended.colors.text_tertiary)
                            .child(if key_set {
                                self.t("dhtRadarTmdbKeySet")
                            } else {
                                self.t("dhtRadarTmdbKeyPlaceholder")
                            }),
                    )
                    .child(
                        loading_button(
                            "dht-radar-scrape-save",
                            self.t("queueSaveAction"),
                            ButtonVariant::Primary,
                            self.busy,
                            cx,
                        )
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_scrape(cx))),
                    ),
            )
            .into_any_element()
    }

    fn header_row(&self, cx: &App) -> Div {
        let theme = active_theme(cx);
        let tokens = theme.tokens();
        let extended = theme.extended();
        let cell = |label: SharedString, width: f32| {
            div()
                .flex_none()
                .w(theme.text_extent(width))
                .truncate()
                .child(label)
        };
        h_flex()
            .w_full()
            .items_center()
            .gap(tokens.spacing.sm)
            .px(tokens.spacing.sm)
            .py(tokens.spacing.xs)
            .border_b_1()
            .border_color(extended.colors.hairline)
            .text_size(extended.caption.size)
            .line_height(extended.caption.line_height)
            .font_weight(FontWeight::MEDIUM)
            .text_color(extended.colors.text_tertiary)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.t("dhtRadarColName")),
            )
            .child(cell(self.t("dhtRadarColSize"), 96.))
            .child(cell(self.t("dhtRadarColFiles"), 56.))
            .child(cell(self.t("dhtRadarColPeers"), 56.))
            .child(cell(self.t("dhtRadarColSeen"), 88.))
            .child(cell(self.t("dhtRadarColActions"), ACTIONS_WIDTH))
    }

    fn item_row(&self, index: usize, item: &DhtRadarItemDto, cx: &mut Context<Self>) -> AnyElement {
        let theme = active_theme(cx);
        let tokens = theme.tokens();
        let extended = theme.extended();
        // 主标题：中文译文优先，其次原名，最后退回 infohash 前缀。
        let name = item
            .title_zh
            .clone()
            .or_else(|| item.name.clone())
            .map_or_else(
                || SharedString::from(format!("{}…", short_hash(&item.info_hash))),
                SharedString::from,
            );
        let has_name = item.name.is_some() || item.title_zh.is_some();
        // 有译文时第二行保留原名；没有译文就只留 infohash。
        let subtitle = if item.title_zh.is_some() {
            item.name.clone().map(SharedString::from)
        } else {
            None
        };
        let tags = self.tag_labels(item);
        // 影视刮削结果：年份 / 类型 / 来源 / 原名，简介放在同一行末尾（过长的会被截断）。
        let media_line = item.media.as_ref().map(|media| {
            let mut parts = Vec::new();
            if let Some(year) = media.year {
                parts.push(year.to_string());
            }
            parts.push(
                self.t(&format!("dhtRadarMedia{}", capitalize(&media.media_type)))
                    .to_string(),
            );
            parts.push(
                self.t(&format!("dhtRadarSource{}", capitalize(&media.source)))
                    .to_string(),
            );
            if !media.original_title.is_empty() && media.original_title != media.title_zh {
                parts.push(media.original_title.clone());
            }
            if !media.overview.is_empty() {
                parts.push(media.overview.clone());
            }
            SharedString::from(parts.join(" · "))
        });
        let size = item
            .total_size
            .map(format_bytes)
            .unwrap_or_else(|| "—".to_owned());
        let files = item
            .file_count
            .map(|count| count.to_string())
            .unwrap_or_else(|| "—".to_owned());
        let peers = item.peers.to_string();
        let seen = format_age(item.last_seen);
        let cell = |text: String, width: f32| {
            div()
                .flex_none()
                .w(theme.text_extent(width))
                .truncate()
                .text_color(tokens.colors.muted_foreground)
                .child(SharedString::from(text))
        };
        h_flex()
            .id(("dht-radar-row", index))
            .w_full()
            .items_center()
            .gap(tokens.spacing.sm)
            .px(tokens.spacing.sm)
            .py(tokens.spacing.xs)
            .border_b_1()
            .border_color(extended.colors.hairline)
            .hover(|style| style.bg(extended.colors.row_hover))
            .text_size(tokens.typography.sm.size)
            .line_height(tokens.typography.sm.line_height)
            .text_color(tokens.colors.foreground)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        h_flex()
                            .min_w_0()
                            .items_center()
                            .gap(tokens.spacing.xs)
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .when(!has_name, |cell| {
                                        cell.font_family(tokens.typography.mono.clone())
                                            .text_color(tokens.colors.muted_foreground)
                                    })
                                    .child(name),
                            )
                            .children(
                                tags.into_iter()
                                    .map(|(label, accent)| self.tag_chip(label, accent, cx)),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(extended.caption.size)
                            .line_height(extended.caption.line_height)
                            .text_color(extended.colors.text_tertiary)
                            .when(subtitle.is_some(), |cell| {
                                cell.font_family(tokens.typography.mono.clone())
                            })
                            .child(subtitle.unwrap_or_else(|| {
                                SharedString::from(format!("{}…", short_hash(&item.info_hash)))
                            })),
                    )
                    .when_some(media_line, |cell, line| {
                        cell.child(
                            div()
                                .truncate()
                                .text_size(extended.caption.size)
                                .line_height(extended.caption.line_height)
                                .text_color(extended.colors.text_tertiary)
                                .child(line),
                        )
                    }),
            )
            .child(cell(size, 96.))
            .child(cell(files, 56.))
            .child(cell(peers, 56.))
            .child(cell(seen, 88.))
            .child(
                h_flex()
                    .flex_none()
                    .w(theme.text_extent(ACTIONS_WIDTH))
                    .gap(tokens.spacing.xs)
                    .child(
                        loading_button(
                            ("dht-radar-download", index),
                            self.t("dhtRadarDownload"),
                            ButtonVariant::Primary,
                            self.busy,
                            cx,
                        )
                        .on_click(cx.listener({
                            let item = item.clone();
                            move |this, _: &ClickEvent, _, cx| this.download(&item, cx)
                        })),
                    )
                    .child(
                        loading_button(
                            ("dht-radar-copy", index),
                            self.t("dhtRadarCopy"),
                            ButtonVariant::Secondary,
                            false,
                            cx,
                        )
                        .on_click(cx.listener({
                            let item = item.clone();
                            move |this, _: &ClickEvent, _, cx| this.copy_magnet(&item, cx)
                        })),
                    )
                    .when(item.name.is_some() && item.media.is_none(), |actions| {
                        actions.child(
                            loading_button(
                                ("dht-radar-scrape", index),
                                self.t("dhtRadarScrapeAction"),
                                ButtonVariant::Secondary,
                                self.scraping.as_deref() == Some(item.info_hash.as_str()),
                                cx,
                            )
                            .on_click(cx.listener({
                                let item = item.clone();
                                move |this, _: &ClickEvent, _, cx| this.scrape_one(&item, cx)
                            })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let tokens = active_theme(cx).tokens().clone();
        if self.items.is_empty() {
            let message = if self.failed {
                self.t("dhtRadarLoadFailed")
            } else if self.loading {
                self.t("dhtRadarLoading")
            } else if self.query.is_empty() && !self.only_named {
                self.t("dhtRadarEmpty")
            } else {
                // 过滤条件把列表筛空了：提示「没有匹配」，而不是「还没采集到种子」。
                self.t("dhtRadarNoMatch")
            };
            return v_flex()
                .flex_1()
                .w_full()
                .items_center()
                .justify_center()
                .gap(tokens.spacing.sm)
                .text_size(tokens.typography.sm.size)
                .text_color(tokens.colors.muted_foreground)
                .child(message)
                .into_any_element();
        }
        let mut table = card(cx)
            .flex()
            .flex_col()
            .w_full()
            .overflow_hidden()
            .child(self.header_row(cx));
        for (index, item) in self.items.iter().enumerate() {
            table = table.child(self.item_row(index, item, cx));
        }
        v_flex()
            .flex_1()
            .w_full()
            .min_h_0()
            .gap(tokens.spacing.xs)
            .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(table))
            .child(
                div()
                    .text_size(active_theme(cx).extended().caption.size)
                    .text_color(active_theme(cx).extended().colors.text_tertiary)
                    .child(SharedString::from(format!(
                        "{}: {} / {}",
                        self.translator.text("dhtRadarShown"),
                        self.items.len(),
                        self.total
                    ))),
            )
            .into_any_element()
    }
}

impl Render for DhtRadarView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = active_theme(cx).tokens().clone();
        v_flex()
            .size_full()
            .gap(tokens.spacing.sm)
            .p(tokens.spacing.lg)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(tokens.spacing.sm)
                    .child(
                        div()
                            .text_size(tokens.typography.lg.size)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.t("dhtRadarTitle")),
                    )
                    .child(self.toolbar(cx)),
            )
            .child(self.filter_bar(cx))
            .children(self.show_scrape.then(|| self.scrape_panel(cx)))
            .child(self.stats_line(cx))
            .child(self.body(cx))
    }
}

/// 可选中的过滤小胶囊（排序、仅有名字）。
fn filter_chip(
    id: impl Into<gpui::ElementId>,
    label: SharedString,
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let tokens = active_theme(cx).tokens();
    let extended = active_theme(cx).extended().clone();
    div()
        .id(id)
        .px(tokens.spacing.sm)
        .py(px(4.))
        .rounded(tokens.radius.sm)
        .cursor_pointer()
        .text_size(tokens.typography.sm.size)
        .when(selected, |chip| {
            chip.bg(tokens.colors.primary.opacity(0.14))
                .text_color(tokens.colors.primary)
        })
        .when(!selected, |chip| {
            chip.text_color(extended.colors.text_tertiary)
        })
        .child(label)
}

/// 由 `crate::app::Desktop` 取客户端，供主窗口装配活动栏路由。
pub(crate) fn client(cx: &App) -> Arc<AgentClient> {
    Arc::clone(&Desktop::global(cx).client)
}

/// 字节数 → 人类可读（1024 进制，保留一位小数）。
fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// infohash 的短展示形式：只截 ASCII 前缀，绝不切坏 UTF-8。
fn short_hash(hash: &str) -> &str {
    hash.get(..16).unwrap_or(hash)
}

/// Unix 秒 → 相对时间（采集页只关心「多久之前」）。
fn format_age(timestamp: i64) -> String {
    if timestamp <= 0 {
        return "—".to_owned();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    let seconds = (now - timestamp).max(0);
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        format!("{}m", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h", seconds / 3600)
    } else {
        format!("{}d", seconds / 86_400)
    }
}
