//! BT 防吸血：设置页签（总开关 / 规则 / 阈值 / 处置 / 豁免 / 过滤文件 / 今日统计），
//! 以及封禁名单与事件日志两个页签的入口行（列表面板见 `bt_guard_bans` / `bt_guard_events`）。
//!
//! 总览（`daemon.bt.guard.state`）存放在 [`SettingsStore`]：行在渲染期按需加载，`BtGuardChanged`
//! 事件后重新放行。所有键名、范围与枚举以 `fluxdown_protocol` 目录为准。

use fluxdown_protocol::BtGuardFilterSourceDto;
use fluxdown_ui_components::ButtonVariant;
use fluxdown_ui_theme::active_theme;
use gpui::{
    App, Div, Entity, IntoElement as _, ParentElement as _, SharedString, Styled as _, div,
    prelude::FluentBuilder as _,
};
use gpui_component::{h_flex, v_flex};

use super::{
    SectionContext, bt_guard_bans, bt_guard_client_rules, bt_guard_events,
    subscription::{self, ListFormat, format_unix},
};
use crate::model::bt_guard::format_bytes;
use crate::store::{BT_GUARD_STATE_LOAD, SettingsStore};
use crate::ui::{
    SettingsRow, SettingsSection, SettingsTab, body_text, meta_text, row_loading_button, tone_chip,
};

/// 防吸血的三个页签：设置、封禁名单、事件日志。
pub(crate) fn tabs(ctx: &SectionContext, cx: &mut App) -> Vec<SettingsTab> {
    let enabled = ctx.store.read(cx).daemon_bool("bt_guard_enabled");
    let fingerprint_on = ctx
        .store
        .read(cx)
        .daemon_str("bt_guard_rule_fingerprint")
        .trim()
        != "off";
    vec![
        SettingsTab::new("guard", ctx.t("btGuardTab")).sections([
            general_section(ctx),
            stats_section(ctx),
            rules_section(ctx, enabled),
            bt_guard_client_rules::section(ctx, enabled && fingerprint_on),
            thresholds_section(ctx, enabled),
            actions_section(ctx, enabled),
            exemptions_section(ctx, enabled),
            filter_section(ctx, enabled),
        ]),
        SettingsTab::new("guardBans", ctx.t("btGuardTabBans"))
            .section(bt_guard_bans::section(ctx))
            .wide(),
        SettingsTab::new("guardEvents", ctx.t("btGuardTabEvents"))
            .section(bt_guard_events::section(ctx))
            .wide(),
    ]
}

/// 渲染期按需加载总览：闸门由 [`SettingsStore::load_bt_guard_state`] 置位，只读判定后才写 store。
pub(crate) fn ensure_state(store: &Entity<SettingsStore>, cx: &mut App) {
    if !store.read(cx).load_attempted(BT_GUARD_STATE_LOAD) {
        store.update(cx, |store, cx| store.load_bt_guard_state(cx));
    }
}

fn general_section(ctx: &SectionContext) -> SettingsSection {
    SettingsSection::new()
        .title(ctx.t("btGuardSectionGeneral"))
        .row(ctx.item(
            "btGuardEnabled",
            Some("btGuardEnabledDesc"),
            ctx.daemon_switch("bt_guard_enabled"),
        ))
        .row(status_row(ctx))
}

fn status_row(ctx: &SectionContext) -> SettingsRow {
    let store = ctx.store();
    let translator = ctx.translator.clone();
    let on = ctx.t("btGuardSessionOn");
    let off = ctx.t("btGuardSessionOff");
    let disabled_text = ctx.t("btGuardStatusDisabled");
    let loading = ctx.t("btGuardLoading");
    let failed = ctx.t("btGuardLoadFailed");
    let reload = ctx.t("btGuardReload");
    SettingsRow::custom(move |_, _, _, cx: &mut App| {
        ensure_state(&store, cx);
        let theme = active_theme(cx);
        let tokens = theme.tokens();
        let extended = theme.extended();
        let snapshot = store.read(cx);
        let busy = snapshot.is_busy("btGuardState");
        let (dot, headline, detail) = match snapshot.bt_guard_state() {
            None => (
                extended.colors.text_tertiary,
                if busy {
                    loading.clone()
                } else {
                    failed.clone()
                },
                None,
            ),
            Some(state) => {
                let (dot, headline) = if !state.enabled {
                    (extended.colors.text_tertiary, disabled_text.clone())
                } else if state.session_active {
                    (extended.colors.success, on.clone())
                } else {
                    (extended.colors.warning, off.clone())
                };
                let counts = &state.counts;
                let summary = translator.text_with(
                    "btGuardCountsSummary",
                    &[
                        ("allow", &counts.allow.to_string()),
                        ("manual", &counts.manual.to_string()),
                        ("auto", &counts.auto.to_string()),
                        ("cloud", &counts.cloud.to_string()),
                        ("file", &counts.file.to_string()),
                    ],
                );
                (dot, headline, Some(SharedString::from(summary)))
            }
        };
        let click_store = store.clone();
        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(tokens.spacing.md)
            .child(
                v_flex()
                    .min_w_0()
                    .gap(tokens.spacing.xxs)
                    .child(
                        h_flex()
                            .items_center()
                            .gap(tokens.spacing.xs)
                            .child(
                                div()
                                    .flex_none()
                                    .size(tokens.spacing.sm)
                                    .rounded_full()
                                    .bg(dot),
                            )
                            .child(body_text(cx).child(headline)),
                    )
                    .children(detail.map(|text| meta_text(cx).child(text))),
            )
            .child(
                row_loading_button(
                    "bt-guard-reload",
                    reload.clone(),
                    ButtonVariant::Secondary,
                    busy,
                    cx,
                )
                .on_click(move |_, _, cx| {
                    click_store.update(cx, |store, cx| store.reload_bt_guard(cx));
                }),
            )
            .into_any_element()
    })
    .keywords([ctx.t("btGuardTab"), ctx.t("btGuardKeywords")])
}

fn stats_section(ctx: &SectionContext) -> SettingsSection {
    let store = ctx.store();
    let labels = [
        ctx.t("btGuardStatObserved"),
        ctx.t("btGuardStatEnforced"),
        ctx.t("btGuardStatBlocked"),
        ctx.t("btGuardStatRefusedBytes"),
    ];
    SettingsSection::new()
        .title(ctx.t("btGuardSectionStats"))
        .row(SettingsRow::custom(move |_, _, _, cx: &mut App| {
            ensure_state(&store, cx);
            let tokens = active_theme(cx).tokens();
            let stats = store
                .read(cx)
                .bt_guard_state()
                .map(|state| state.stats)
                .unwrap_or_default();
            let values = [
                stats.today_observed.to_string(),
                stats.today_enforced.to_string(),
                stats.today_blocked_connections.to_string(),
                format_bytes(stats.today_refused_bytes),
            ];
            h_flex()
                .w_full()
                .gap(tokens.spacing.md)
                .children(labels.iter().zip(values).map(|(label, value)| {
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(tokens.spacing.xxs)
                        .child(
                            body_text(cx)
                                .truncate()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .font_features(fluxdown_ui_components::tabular_numbers())
                                .child(SharedString::from(value)),
                        )
                        .child(meta_text(cx).truncate().child(label.clone()))
                }))
                .into_any_element()
        }))
}

fn rules_section(ctx: &SectionContext, enabled: bool) -> SettingsSection {
    let rule = |title: &str, desc: &str, key: &'static str| {
        ctx.item(
            title,
            Some(desc),
            ctx.daemon_enum_dropdown(key, "btGuardMode"),
        )
        .disabled(!enabled)
    };
    SettingsSection::new()
        .title(ctx.t("btGuardSectionRules"))
        .subtitle(ctx.t("btGuardSectionRulesDesc"))
        .row(rule(
            "btGuardRuleExcessive",
            "btGuardRuleExcessiveDesc",
            "bt_guard_rule_excessive",
        ))
        .row(rule(
            "btGuardRuleRerequest",
            "btGuardRuleRerequestDesc",
            "bt_guard_rule_rerequest",
        ))
        .row(rule(
            "btGuardRuleRewind",
            "btGuardRuleRewindDesc",
            "bt_guard_rule_rewind",
        ))
        .row(rule(
            "btGuardRuleLag",
            "btGuardRuleLagDesc",
            "bt_guard_rule_lag",
        ))
        .row(rule(
            "btGuardRuleFingerprint",
            "btGuardRuleFingerprintDesc",
            "bt_guard_rule_fingerprint",
        ))
}

fn thresholds_section(ctx: &SectionContext, enabled: bool) -> SettingsSection {
    SettingsSection::new()
        .title(ctx.t("btGuardSectionThresholds"))
        .row(
            ctx.item(
                "btGuardExcessRatio",
                Some("btGuardExcessRatioDesc"),
                ctx.daemon_number("bt_guard_excess_ratio_pct")
                    .unit(ctx.t("btGuardUnitPercent")),
            )
            .disabled(!enabled),
        )
        .row(
            ctx.item(
                "btGuardMinTorrent",
                Some("btGuardMinTorrentDesc"),
                ctx.daemon_number("bt_guard_min_torrent_mib")
                    .unit(fluxdown_ui_components::size_units::labels()[2]),
            )
            .disabled(!enabled),
        )
        .row(
            ctx.item(
                "btGuardRewindTolerance",
                Some("btGuardRewindToleranceDesc"),
                ctx.daemon_number("bt_guard_rewind_tolerance_pct")
                    .unit(ctx.t("btGuardUnitPercent")),
            )
            .disabled(!enabled),
        )
        .row(
            ctx.item(
                "btGuardIpv6Prefix",
                Some("btGuardIpv6PrefixDesc"),
                ctx.daemon_number("bt_guard_ipv6_prefix"),
            )
            .disabled(!enabled),
        )
}

fn actions_section(ctx: &SectionContext, enabled: bool) -> SettingsSection {
    SettingsSection::new()
        .title(ctx.t("btGuardSectionActions"))
        .row(
            ctx.item(
                "btGuardThrottleKib",
                Some("btGuardThrottleKibDesc"),
                ctx.daemon_number("bt_guard_throttle_kib")
                    .unit(fluxdown_ui_components::size_units::rate_labels()[1]),
            )
            .disabled(!enabled),
        )
        .row(
            ctx.item(
                "btGuardBanBaseHours",
                Some("btGuardBanBaseHoursDesc"),
                ctx.daemon_number("bt_guard_ban_base_hours")
                    .unit(ctx.t("timeUnitHours")),
            )
            .disabled(!enabled),
        )
        .row(
            ctx.item(
                "btGuardBanMaxDays",
                None,
                ctx.daemon_number("bt_guard_ban_max_days")
                    .unit(ctx.t("timeUnitDays")),
            )
            .disabled(!enabled),
        )
        .row(
            ctx.item(
                "btGuardDownloadingMaxAction",
                Some("btGuardDownloadingMaxActionDesc"),
                ctx.daemon_enum_dropdown(
                    "bt_guard_downloading_max_action",
                    "btGuardDownloadingAction",
                ),
            )
            .disabled(!enabled),
        )
}

fn exemptions_section(ctx: &SectionContext, enabled: bool) -> SettingsSection {
    SettingsSection::new()
        .title(ctx.t("btGuardSectionExemptions"))
        .row(
            ctx.item(
                "btGuardSkipPrivate",
                Some("btGuardSkipPrivateDesc"),
                ctx.daemon_switch("bt_guard_skip_private"),
            )
            .disabled(!enabled),
        )
        .row(
            ctx.item(
                "btGuardSkipLan",
                Some("btGuardSkipLanDesc"),
                ctx.daemon_switch("bt_guard_skip_lan"),
            )
            .disabled(!enabled),
        )
}

// ───────────────────────── 过滤文件订阅 ─────────────────────────

fn filter_section(ctx: &SectionContext, enabled: bool) -> SettingsSection {
    SettingsSection::new()
        .title(ctx.t("btGuardSectionFilter"))
        .row(
            subscription::list_item(
                ctx,
                "btGuardFilterUrls",
                "btGuardFilterUrlsDesc",
                "btGuardFilterUrlsPlaceholder",
                "bt_guard_filter_urls",
                ListFormat::Lines,
            )
            .disabled(!enabled),
        )
        .row(filter_status_row(ctx))
}

/// 订阅状态一行的文案：`条目数 · 更新时间 / 尚未更新`，失败时追加错误。
pub(crate) fn filter_source_status(
    source: &BtGuardFilterSourceDto,
    translator: &fluxdown_ui_i18n::Translator,
    time: impl Fn(i64) -> String,
) -> (String, bool) {
    let entries = translator.text_with(
        "btGuardFilterEntries",
        &[("n", &source.entries.to_string())],
    );
    let updated = if source.updated_at > 0 {
        translator.text_with(
            "btGuardFilterUpdatedAt",
            &[("time", &time(source.updated_at))],
        )
    } else {
        translator.text("btGuardFilterNeverUpdated").to_owned()
    };
    let error = source
        .error
        .as_deref()
        .map(str::trim)
        .filter(|e| !e.is_empty());
    match error {
        Some(error) => (
            format!(
                "{entries} · {updated} · {}",
                translator.text_with("btGuardFilterFailed", &[("error", error)])
            ),
            true,
        ),
        None if !source.ok && source.updated_at <= 0 => (updated, false),
        None => (format!("{entries} · {updated}"), false),
    }
}

fn filter_status_row(ctx: &SectionContext) -> SettingsRow {
    let store = ctx.store();
    let translator = ctx.translator.clone();
    let empty = ctx.t("btGuardFilterEmpty");
    let refresh = ctx.t("btGuardFilterRefresh");
    let refreshing = ctx.t("btGuardFilterRefreshing");
    SettingsRow::custom(move |disabled, _, _, cx: &mut App| {
        ensure_state(&store, cx);
        let theme = active_theme(cx);
        let tokens = theme.tokens();
        let sources = store
            .read(cx)
            .bt_guard_state()
            .map(|state| state.filter_sources.clone())
            .unwrap_or_default();
        let busy = store.read(cx).is_busy("btGuardFilterRefresh");
        let click_store = store.clone();
        let mut list = v_flex().flex_1().min_w_0().gap(tokens.spacing.xs);
        if sources.is_empty() {
            list = list.child(meta_text(cx).child(empty.clone()));
        }
        for source in &sources {
            let (status, failed) = filter_source_status(source, &translator, format_unix);
            list = list.child(
                v_flex()
                    .min_w_0()
                    .gap(tokens.spacing.xxs)
                    .child(
                        body_text(cx)
                            .truncate()
                            .text_ellipsis_middle()
                            .font_family(tokens.typography.mono.clone())
                            .child(SharedString::from(source.url.clone())),
                    )
                    .child(
                        meta_text(cx)
                            .when(failed, |text| text.text_color(tokens.colors.destructive))
                            .child(SharedString::from(status)),
                    ),
            );
        }
        h_flex()
            .w_full()
            .items_start()
            .justify_between()
            .gap(tokens.spacing.md)
            .child(list)
            .child(
                row_loading_button(
                    "bt-guard-filter-refresh",
                    if busy {
                        refreshing.clone()
                    } else {
                        refresh.clone()
                    },
                    ButtonVariant::Secondary,
                    busy,
                    cx,
                )
                .disabled(disabled || busy || sources.is_empty())
                .on_click(move |_, _, cx| {
                    click_store.update(cx, |store, cx| store.refresh_bt_guard_filter_sources(cx));
                }),
            )
            .into_any_element()
    })
    .keywords([ctx.t("btGuardFilterUrls")])
}

pub(crate) fn label_or_raw(
    translator: &fluxdown_ui_i18n::Translator,
    prefix: &str,
    value: &str,
) -> SharedString {
    let key = format!("{prefix}{}", super::camel(value));
    let text = translator.text(&key);
    SharedString::from(if text == key {
        value.to_owned()
    } else {
        text.to_owned()
    })
}

/// 动作小标签：封禁用危险色，限速 / 停止上传用警示色，放行用成功色，其余中性。
pub(crate) fn action_chip(action: &str, label: SharedString, cx: &App) -> Div {
    let theme = active_theme(cx);
    let tokens = theme.tokens();
    let extended = theme.extended();
    let color = match action {
        "ban" | "banned" => tokens.colors.destructive,
        "choke" | "throttle" | "enforce" => extended.colors.warning,
        "allow" => extended.colors.success,
        _ => tokens.colors.muted_foreground,
    };
    tone_chip(color, label, cx)
}

#[cfg(test)]
mod tests {
    use fluxdown_protocol::BtGuardFilterSourceDto;
    use fluxdown_ui_i18n::I18nCatalog;

    use super::filter_source_status;

    fn translator() -> fluxdown_ui_i18n::Translator {
        let catalog = I18nCatalog::load_embedded().unwrap_or_else(|e| panic!("{e}"));
        catalog.translator("en")
    }

    fn time(secs: i64) -> String {
        format!("T{secs}")
    }

    #[test]
    fn filter_status_covers_never_ok_and_failed() {
        let t = translator();
        let never = BtGuardFilterSourceDto {
            url: "https://a".into(),
            ..BtGuardFilterSourceDto::default()
        };
        assert_eq!(
            filter_source_status(&never, &t, time),
            ("not updated yet".to_owned(), false)
        );
        let ok = BtGuardFilterSourceDto {
            ok: true,
            entries: 12,
            updated_at: 9,
            ..never.clone()
        };
        assert_eq!(
            filter_source_status(&ok, &t, time),
            ("12 entries · updated T9".to_owned(), false)
        );
        let failed = BtGuardFilterSourceDto {
            error: Some("HTTP 500".into()),
            ..ok
        };
        assert_eq!(
            filter_source_status(&failed, &t, time),
            (
                "12 entries · updated T9 · failed: HTTP 500".to_owned(),
                true
            )
        );
    }
}
