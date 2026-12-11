//! 主窗口活动栏注册表：活动栏条目的唯一登记处。
//!
//! 主窗口按 [`ActivityEntry::ALL`] 注册按钮，偏好回流按它切换可见性，设置页「通用 → 活动栏」
//! 按它生成开关——新增可选入口只需在这里加变体并给出 [`ActivityEntry::toggle`]，
//! 开关自动出现在设置页，无需另行维护。

use std::collections::BTreeMap;

use fluxdown_ui_settings::ActivityBarToggle;
use fluxdown_ui_shell::{RouteId, ShellView};
use fluxdown_ui_theme::{THEME_MODE_KEY, ThemePreference, active_theme};
use gpui::{App, Context, WeakEntity, Window};

use crate::app::Desktop;

/// 主窗口路由标识：主窗口装配与命令面板导航共用。
const DOWNLOADS_ID: &str = "downloads";
const WEBHOOKS_ID: &str = "webhooks";
const DHT_RADAR_ID: &str = "dhtRadar";
pub(crate) const DOWNLOADS_ROUTE: RouteId = RouteId::new(DOWNLOADS_ID);
pub(crate) const WEBHOOKS_ROUTE: RouteId = RouteId::new(WEBHOOKS_ID);
pub(crate) const DHT_RADAR_ROUTE: RouteId = RouteId::new(DHT_RADAR_ID);

/// chrome 条目，按自上而下顺序（路由在上，动作在下）。
///
/// [`Self::ALL`] 是唯一构造点：新增变体未登记进 `ALL` 会触发 `dead_code`（`clippy -D warnings` 拦截），
/// 而 [`Self::button_id`] / [`Self::toggle`] 与主窗口装配的穷尽 `match` 迫使补齐元数据与内容。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActivityEntry {
    Downloads,
    Webhooks,
    DhtRadar,
    Settings,
}

impl ActivityEntry {
    pub(crate) const ALL: [Self; 4] = [
        Self::Downloads,
        Self::Webhooks,
        Self::DhtRadar,
        Self::Settings,
    ];

    /// 活动栏按钮 id：shell 以它定位路由 / 动作。
    pub(crate) const fn button_id(self) -> &'static str {
        match self {
            Self::Downloads => "activity-downloads",
            Self::Webhooks => "activity-webhooks",
            Self::DhtRadar => "activity-dht-radar",
            Self::Settings => "activity-settings",
        }
    }

    /// chrome 布局里的条目 id：路由沿用路由标识，动作取稳定短名（与 Web 同名）。
    pub(crate) const fn layout_id(self) -> &'static str {
        match self {
            Self::Downloads => DOWNLOADS_ID,
            Self::Webhooks => WEBHOOKS_ID,
            Self::DhtRadar => DHT_RADAR_ID,
            Self::Settings => "settings",
        }
    }

    /// 活动栏按钮与命令面板共用的标题文案键。
    pub(crate) const fn label_key(self) -> &'static str {
        match self {
            Self::Downloads => fluxdown_ui_i18n::keys::MOBILE_NAV_DOWNLOADS,
            Self::Webhooks => "pushNavTitle",
            Self::DhtRadar => "dhtRadarTitle",
            Self::Settings => fluxdown_ui_i18n::keys::SETTINGS,
        }
    }

    /// 路由条目的 shell 路由标识；动作条目为 `None`。
    pub(crate) const fn route(self) -> Option<RouteId> {
        match self {
            Self::Downloads => Some(DOWNLOADS_ROUTE),
            Self::Webhooks => Some(WEBHOOKS_ROUTE),
            Self::DhtRadar => Some(DHT_RADAR_ROUTE),
            Self::Settings => None,
        }
    }

    /// 可选入口的可见性开关（偏好缺省视为显示）；`None` = 无对应可见性偏好。
    pub(crate) const fn toggle(self) -> Option<ActivityBarToggle> {
        match self {
            Self::Downloads | Self::Settings => None,
            Self::Webhooks => Some(ActivityBarToggle::Pref {
                pref_key: "ui.show_activity_webhooks",
                title_key: "showActivityWebhooks",
                desc_key: "showActivityWebhooksDesc",
            }),
            Self::DhtRadar => Some(ActivityBarToggle::Pref {
                pref_key: "ui.show_activity_dht_radar",
                title_key: "showActivityDhtRadar",
                desc_key: "showActivityDhtRadarDesc",
            }),
        }
    }

    /// 能力门控：本 fork 的活动入口均为本地能力，恒可用（云端门控入口已随云账号移除）。
    fn available(self, _desktop: &Desktop) -> bool {
        true
    }

    /// 对应的可见性偏好键；`None` = 无对应偏好。
    pub(crate) fn pref_key(self) -> Option<&'static str> {
        match self.toggle() {
            Some(ActivityBarToggle::Pref { pref_key, .. }) => Some(pref_key),
            Some(ActivityBarToggle::Plugin { .. }) | None => None,
        }
    }
}

/// 布局条目 id → 对应的可见性偏好键（用于自定义布局与设置「界面入口」双向绑定）。
pub(crate) fn pref_key_for_layout_id(layout_id: &str) -> Option<&'static str> {
    ActivityEntry::ALL
        .into_iter()
        .find(|entry| entry.layout_id() == layout_id)
        .and_then(ActivityEntry::pref_key)
}

/// 刷新已打开设置窗口中的「界面入口」开关列表（内置可用性或插件动态贡献变化时调用）。
pub(crate) fn sync_settings_activity_bar(cx: &mut App) {
    if let Some(settings) = Desktop::global(cx)
        .settings_view
        .as_ref()
        .and_then(WeakEntity::upgrade)
    {
        let toggles = toggles(cx);
        settings.update(cx, |settings, cx| settings.set_activity_bar(toggles, cx));
    }
}

/// 设置页「界面入口」分区的开关行：内置可用入口在前，插件动态活动页在后。
pub(crate) fn toggles(cx: &App) -> Vec<ActivityBarToggle> {
    let desktop = Desktop::global(cx);
    ActivityEntry::ALL
        .into_iter()
        .filter(|entry| entry.available(desktop))
        .filter_map(ActivityEntry::toggle)
        .chain(crate::plugin_contributions::activity_toggles(cx))
        .collect()
}

/// 偏好 → 活动栏可选入口可见性；幂等，窗口创建与每次偏好快照/事件都走这里。
pub(crate) fn apply_visibility(
    shell: &mut ShellView,
    preferences: &BTreeMap<String, serde_json::Value>,
    cx: &mut Context<ShellView>,
) {
    for entry in ActivityEntry::ALL {
        let Some(pref_key) = entry.pref_key() else {
            continue;
        };
        let visibility = if !entry.available(Desktop::global(cx)) {
            fluxdown_ui_shell::EntryVisibility::Unavailable
        } else if preferences
            .get(pref_key)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true)
        {
            fluxdown_ui_shell::EntryVisibility::Visible
        } else {
            fluxdown_ui_shell::EntryVisibility::Hidden
        };
        shell.set_entry_visibility(entry.button_id(), visibility, cx);
    }
}

/// 命令面板的明暗切换：只写 [`THEME_MODE_KEY`]，换肤由偏好投影统一完成——
/// 直接改内存主题会在下一次偏好快照 / 事件回流时被旧偏好覆盖。
pub(crate) fn toggle_theme(_window: &mut Window, cx: &mut App) {
    let target = if active_theme(cx).mode().is_dark() {
        ThemePreference::Light
    } else {
        ThemePreference::Dark
    };
    Desktop::set_pref(cx, THEME_MODE_KEY, target.wire_name().into());
}
