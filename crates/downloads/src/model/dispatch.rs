//! 跨设备下发 / 远程任务控制的纯规则：目标保存目录校验、批量结果汇总、命令适用状态。

use fluxdown_protocol::PathStyle;

/// 远端保存目录输入的校验结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RemoteDirCheck {
    /// 输入为空：提交时不带 `saveDir`，目标设备用它自己的默认目录。
    UseDefault,
    /// 合法目录（已去首尾空白）。
    Explicit(String),
    /// 不是目标路径风格下的绝对路径。
    Invalid,
}

/// 按目标设备的路径风格校验保存目录。风格未知（如 Web 端 / 新平台）时无法判断，
/// 交给目标设备接单时回退到默认目录，这里只要求非空即放行。
#[must_use]
pub(crate) fn check_remote_save_dir(input: &str, style: Option<PathStyle>) -> RemoteDirCheck {
    let dir = input.trim();
    if dir.is_empty() {
        return RemoteDirCheck::UseDefault;
    }
    match style.filter(|style| *style != PathStyle::Unknown) {
        Some(style) if !style.is_absolute(dir) => RemoteDirCheck::Invalid,
        _ => RemoteDirCheck::Explicit(dir.to_owned()),
    }
}
