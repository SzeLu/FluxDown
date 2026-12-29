//! DHT 种子雷达设置：采集参数。
//!
//! 配置走专用 RPC `daemon.dht.radar.config{,.set}`（不是通用 `daemon.config.patch`），
//! 结果缓存在 `SettingsStore` 的 `transient("dht_radar_config")`。

use fluxdown_protocol::DhtRadarSetConfigParams;
use fluxdown_ui_components::FluxIcon;
use gpui::{App, Entity};
use serde_json::Value;

use super::SectionContext;
use crate::store::{self, SettingsStore};
use crate::ui::{Control, NavGroup, SettingsPage, SettingsRow, SettingsSection};

/// 从缓存的 DTO 读一个布尔字段（缺失 / 类型不符 = false）。
fn bool_field(store: &SettingsStore, key: &str) -> bool {
    store
        .transient(store::DHT_RADAR_CONFIG)
        .and_then(|value| value.get(key))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// 从缓存的 DTO 读一个数字字段（缺失 / 类型不符 = 回退值）。
fn number_field(store: &SettingsStore, key: &str, default: f64) -> f64 {
    store
        .transient(store::DHT_RADAR_CONFIG)
        .and_then(|value| value.get(key))
        .and_then(Value::as_u64)
        .map(|number| number as f64)
        .unwrap_or(default)
}

/// 提交单个布尔字段。
fn set_bool(store: &Entity<SettingsStore>, key: &'static str, value: bool, cx: &mut App) {
    let params = match key {
        "enabled" => DhtRadarSetConfigParams {
            enabled: Some(value),
            ..Default::default()
        },
        "metadata" => DhtRadarSetConfigParams {
            metadata: Some(value),
            ..Default::default()
        },
        _ => return,
    };
    store.update(cx, |store, cx| store.set_dht_radar_config(params, cx));
}

/// 提交单个整数字段（按 DTO 字段名映射到对应可选位）。
fn set_number(store: &Entity<SettingsStore>, key: &'static str, value: f64, cx: &mut App) {
    // 控件已按 min/max 钳制；这里再兜一层，越界值直接丢弃而不是截断成另一个数。
    let rounded = value.round();
    if !(0.0..=u32::MAX as f64).contains(&rounded) {
        return;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let number = rounded as u32;
    let params = match key {
        "port" => {
            let Ok(port) = u16::try_from(number) else {
                return;
            };
            DhtRadarSetConfigParams {
                port: Some(port),
                ..Default::default()
            }
        }
        "capacity" => DhtRadarSetConfigParams {
            capacity: Some(number),
            ..Default::default()
        },
        "nodes" => DhtRadarSetConfigParams {
            nodes: Some(number),
            ..Default::default()
        },
        "archiveThreshold" => DhtRadarSetConfigParams {
            archive_threshold: Some(number),
            ..Default::default()
        },
        _ => return,
    };
    store.update(cx, |store, cx| store.set_dht_radar_config(params, cx));
}

pub(crate) fn page(ctx: &SectionContext, cx: &mut App) -> SettingsPage {
    // 首次进入设置窗口时拉一次配置（load_attempts 保证失败不重绘循环；窗口重开由 SettingsView 重置）。
    {
        let store = ctx.store();
        let first = store.update(cx, |store, _| store.begin_load(store::DHT_RADAR_LOAD));
        if first {
            store.update(cx, |store, cx| store.load_dht_radar_config(cx));
        }
    }

    let collection = {
        let enabled = ctx.store();
        let metadata = ctx.store();
        let capacity = ctx.store();
        let nodes = ctx.store();
        let archive = ctx.store();
        let port = ctx.store();
        SettingsSection::new()
            .title(ctx.t("dhtRadarSettingsGroupCollection"))
            .row(
                SettingsRow::new(
                    ctx.t("dhtRadarEnable"),
                    Control::switch(
                        {
                            let store = enabled.clone();
                            move |cx| bool_field(store.read(cx), "enabled")
                        },
                        move |value, cx| set_bool(&enabled, "enabled", value, cx),
                    ),
                )
                .description(ctx.t("dhtRadarEnableDesc"))
                .keywords([ctx.t("dhtRadarEnable")]),
            )
            .row(
                SettingsRow::new(
                    ctx.t("dhtRadarPort"),
                    Control::number(
                        0.0,
                        65535.0,
                        1.0,
                        {
                            let store = port.clone();
                            move |cx| number_field(store.read(cx), "port", 0.0)
                        },
                        move |value, cx| set_number(&port, "port", value, cx),
                    ),
                )
                .description(ctx.t("dhtRadarPortDesc"))
                .keywords([ctx.t("dhtRadarPort")]),
            )
            .row(
                SettingsRow::new(
                    ctx.t("dhtRadarNodes"),
                    Control::number(
                        1.0,
                        u32::MAX as f64,
                        1.0,
                        {
                            let store = nodes.clone();
                            move |cx| number_field(store.read(cx), "nodes", 1.0)
                        },
                        move |value, cx| set_number(&nodes, "nodes", value, cx),
                    ),
                )
                .description(ctx.t("dhtRadarNodesDesc"))
                .keywords([ctx.t("dhtRadarNodes")]),
            )
            .row(
                SettingsRow::new(
                    ctx.t("dhtRadarCapacity"),
                    Control::number(
                        16.0,
                        u32::MAX as f64,
                        1.0,
                        {
                            let store = capacity.clone();
                            move |cx| number_field(store.read(cx), "capacity", 16.0)
                        },
                        move |value, cx| set_number(&capacity, "capacity", value, cx),
                    ),
                )
                .description(ctx.t("dhtRadarCapacityDesc"))
                .keywords([ctx.t("dhtRadarCapacity")]),
            )
            .row(
                SettingsRow::new(
                    ctx.t("dhtRadarArchiveLimitLabel"),
                    Control::number(
                        0.0,
                        u32::MAX as f64,
                        1.0,
                        {
                            let store = archive.clone();
                            move |cx| number_field(store.read(cx), "archiveThreshold", 0.0)
                        },
                        move |value, cx| set_number(&archive, "archiveThreshold", value, cx),
                    ),
                )
                .description(ctx.t("dhtRadarArchiveLimitDesc"))
                .keywords([ctx.t("dhtRadarArchiveLimitLabel")]),
            )
            .row(
                SettingsRow::new(
                    ctx.t("dhtRadarWithMetadata"),
                    Control::switch(
                        {
                            let store = metadata.clone();
                            move |cx| bool_field(store.read(cx), "metadata")
                        },
                        move |value, cx| set_bool(&metadata, "metadata", value, cx),
                    ),
                )
                .description(ctx.t("dhtRadarMetadataDesc"))
                .keywords([ctx.t("dhtRadarWithMetadata")]),
            )
    };

    SettingsPage::new(
        "dht_radar",
        NavGroup::Network,
        ctx.t("dhtRadarTitle"),
        FluxIcon::Network,
    )
    .sections([collection])
}
