//! 侧栏设备区与「下载到」目标共用的设备投影：过滤已解除的配对、去重、同名消歧。
//!
//! 只包含局域网已配对设备（云账号设备在本 fork 已整体移除）。选择 id 与
//! `agent.link.dispatch` 的 `fingerprint` 同一空间。

use std::collections::HashMap;

use fluxdown_protocol::{LinkDeviceInfo, PathStyle};

/// 其他设备的来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    /// 局域网直连配对设备。
    Paired,
}

/// 「下载到」目标：本机或已配对设备。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DispatchTarget {
    #[default]
    Local,
    /// 已配对设备指纹。
    Paired(String),
}

impl DispatchTarget {
    /// 设备本地偏好里的持久化编码：`local` / `link:<fingerprint>`。
    #[must_use]
    pub fn to_pref(&self) -> String {
        match self {
            Self::Local => "local".to_owned(),
            Self::Paired(fingerprint) => format!("link:{fingerprint}"),
        }
    }

    /// [`Self::to_pref`] 的逆运算；空 id 或未知前缀视为无记录。
    #[must_use]
    pub fn from_pref(value: &str) -> Option<Self> {
        match value.split_once(':') {
            None if value == "local" => Some(Self::Local),
            Some(("link", id)) if !id.is_empty() => Some(Self::Paired(id.to_owned())),
            _ => None,
        }
    }
}

/// 一台其他设备（已去重、名称已消歧）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceEntry {
    /// 已配对设备指纹；同时是选择 id 与 `agent.link.dispatch` 的目标。
    pub id: String,
    pub kind: DeviceKind,
    /// 显示名；与其他设备同名时追加短码。
    pub label: String,
    pub online: Option<bool>,
    /// 目标自报的默认下载目录（远程下发不填目录时使用）。
    pub default_save_dir: Option<String>,
    /// 目标的路径风格；未上报时已按平台推断，仍未知则为 `None`。
    pub path_style: Option<PathStyle>,
}

impl DeviceEntry {
    /// 选择 / 持久化用的目标。
    #[must_use]
    pub fn target(&self) -> DispatchTarget {
        DispatchTarget::Paired(self.id.clone())
    }

    /// 实际下发路由：已配对设备直接按指纹下发。
    #[must_use]
    pub fn route(&self) -> DispatchTarget {
        self.target()
    }

    /// 「下载到」下拉里要带「直连」标签。
    #[must_use]
    pub fn is_standalone_link(&self) -> bool {
        self.kind == DeviceKind::Paired
    }
}

fn clean_dir(dir: Option<&str>) -> Option<String> {
    dir.map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(str::to_owned)
}

/// 设备 id 的短码（末 4 位字母数字），用于同名设备消歧。
fn short_code(id: &str) -> String {
    let mut tail: Vec<char> = id
        .chars()
        .rev()
        .filter(char::is_ascii_alphanumeric)
        .take(4)
        .collect();
    tail.reverse();
    tail.into_iter().collect()
}

fn paired_style(device: &LinkDeviceInfo) -> Option<PathStyle> {
    device
        .path_style
        .filter(|style| *style != PathStyle::Unknown)
        .or_else(|| {
            device
                .platform
                .as_deref()
                .and_then(PathStyle::from_platform)
        })
}

/// 已配对设备 → 「其他设备」列表。
///
/// - 直连记录：指纹非空、未被对方解除（`revoked`）、按指纹去重；
/// - 名称为空用短码代替；多台同名（忽略大小写与首尾空白）时在合并后的整表上全部追加 ` · 短码`。
#[must_use]
pub(crate) fn other_devices(linked: &[LinkDeviceInfo], service_current: bool) -> Vec<DeviceEntry> {
    let mut seen_link = std::collections::HashSet::new();
    let mut entries: Vec<DeviceEntry> = Vec::with_capacity(linked.len());
    for device in linked
        .iter()
        .filter(|device| !device.fingerprint.is_empty() && !device.revoked)
    {
        if !seen_link.insert(device.fingerprint.as_str()) {
            continue;
        }
        let online = service_current.then_some(device.online);
        entries.push(DeviceEntry {
            id: device.fingerprint.clone(),
            kind: DeviceKind::Paired,
            label: device.name.trim().to_owned(),
            online,
            default_save_dir: clean_dir(device.default_save_dir.as_deref()),
            path_style: paired_style(device),
        });
    }
    disambiguate(&mut entries);
    entries
}

/// 把持久化 / 旧选择解析到当前存在的目标；目标已不存在返回 `None`（调用方回退本机）。
#[must_use]
pub(crate) fn resolve_target(
    target: DispatchTarget,
    entries: &[DeviceEntry],
) -> Option<DispatchTarget> {
    match &target {
        DispatchTarget::Local => Some(target),
        DispatchTarget::Paired(fingerprint) => entries
            .iter()
            .any(|entry| entry.kind == DeviceKind::Paired && entry.id == *fingerprint)
            .then_some(target),
    }
}

fn disambiguate(entries: &mut [DeviceEntry]) {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for entry in entries.iter() {
        *counts.entry(entry.label.to_lowercase()).or_default() += 1;
    }
    for entry in entries.iter_mut() {
        let duplicated = counts
            .get(&entry.label.to_lowercase())
            .is_some_and(|n| *n > 1);
        if entry.label.is_empty() {
            entry.label = short_code(&entry.id);
        } else if duplicated {
            entry.label = format!("{} · {}", entry.label, short_code(&entry.id));
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn linked(value: serde_json::Value) -> LinkDeviceInfo {
        serde_json::from_value(value).expect("link device")
    }

    #[test]
    fn other_devices_drop_revoked_and_duplicate_ids() {
        let devices = [
            linked(
                json!({"fingerprint":"lan-a","name":"Mac","online":true,"pairedAt":0,"lastSeenAt":0,"platform":"macos"}),
            ),
            linked(
                json!({"fingerprint":"lan-a","name":"Mac dup","online":false,"pairedAt":0,"lastSeenAt":0}),
            ),
            linked(
                json!({"fingerprint":"","name":"No id","online":false,"pairedAt":0,"lastSeenAt":0}),
            ),
            linked(
                json!({"fingerprint":"lan-b","name":"NAS","online":false,"revoked":true,"pairedAt":0,"lastSeenAt":0}),
            ),
        ];
        let entries = other_devices(&devices, true);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "lan-a");
        assert_eq!(entries[0].online, Some(true));
        assert_eq!(entries[0].path_style, Some(PathStyle::Posix));
        assert!(
            other_devices(&devices, false)
                .iter()
                .all(|entry| entry.online.is_none())
        );
    }

    #[test]
    fn resolve_target_falls_back_for_removed_devices() {
        let entries = [DeviceEntry {
            id: "lan-a".to_owned(),
            kind: DeviceKind::Paired,
            label: "Mac".to_owned(),
            online: Some(true),
            default_save_dir: None,
            path_style: None,
        }];
        assert_eq!(
            resolve_target(DispatchTarget::Paired("lan-a".to_owned()), &entries),
            Some(DispatchTarget::Paired("lan-a".to_owned()))
        );
        assert_eq!(
            resolve_target(DispatchTarget::Paired("gone".to_owned()), &entries),
            None
        );
        assert_eq!(
            resolve_target(DispatchTarget::Local, &entries),
            Some(DispatchTarget::Local)
        );
        assert_eq!(
            DispatchTarget::from_pref(&DispatchTarget::Paired("lan-a".to_owned()).to_pref()),
            Some(DispatchTarget::Paired("lan-a".to_owned()))
        );
        assert_eq!(DispatchTarget::from_pref("cloud:x"), None);
    }
}
