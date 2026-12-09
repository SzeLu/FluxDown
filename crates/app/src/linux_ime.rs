//! Linux/X11 输入法引导。
//!
//! GPUI 的 X11 输入法只走 XIM（`zed-xim`）：它先从 `XMODIFIERS=@im=<name>` 取输入法名，再到
//! 根窗口的 `XIM_SERVERS` 里找同名服务器。很多桌面只把 IBus 配给 GTK / Qt（`im-config` 以
//! `ibus-daemon --daemonize` 启动，不带 `-x`），既不导出 `XMODIFIERS`，也没有 XIM 服务器，
//! 于是 GPUI 输入框完全收不到组词事件——拼音根本打不进搜索框。这里在创建窗口前补齐：
//!
//! - 认用户已经配置的 IBus / Fcitx；未知输入法不猜；
//! - IBus 没有 XIM 服务器时启动发行版自带的 `ibus-x11`（它注册 `XIM_SERVERS` 并随 ibus-daemon 退出）；
//! - 用带 `XMODIFIERS` 的新镜像原地替换自己。Edition 2024 下 `std::env::set_var` 是 `unsafe`，
//!   而 `crates/*` 禁用 `unsafe`，故用 `CommandExt::exec`：PID 不变，AppImage / 启动器跟踪和
//!   单实例锁都不受影响。

use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// IBus 的 XIM 服务器候选路径（Debian / Ubuntu 在 libexec，部分发行版仍在 lib）。
const IBUS_XIM_PATHS: &[&str] = &[
    "/usr/libexec/ibus-x11",
    "/usr/lib/ibus/ibus-x11",
    "/usr/lib64/ibus/ibus-x11",
];
/// XIM 服务器注册到根窗口通常 < 20ms；等一小段再换镜像，避免窗口先建立、XIM 客户端初始化时服务器还没就绪。
const XIM_SERVER_STARTUP_WAIT: Duration = Duration::from_millis(150);

/// 用户配置的输入法。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputMethod {
    Ibus,
    Fcitx,
}

impl InputMethod {
    /// `XMODIFIERS` 里的 `@im=` 值。
    fn xim_name(self) -> &'static str {
        match self {
            Self::Ibus => "@im=ibus",
            Self::Fcitx => "@im=fcitx",
        }
    }

    /// 解析 `XMODIFIERS`（形如 `@im=ibus`，允许用 `;` 追加其他项）。未知名称返回 `None`，调用方应尊重用户配置、不再猜。
    fn parse_xmodifiers(value: &str) -> Option<Self> {
        value.split(';').find_map(|entry| {
            let name = entry.trim().strip_prefix("@im=")?;
            match name.trim().to_ascii_lowercase().as_str() {
                "ibus" => Some(Self::Ibus),
                "fcitx" | "fcitx5" => Some(Self::Fcitx),
                _ => None,
            }
        })
    }

    /// 单个 IM module 名 → 输入法；`none` / `no` 与其他未知名称都返回 `None`（不猜）。
    fn from_module(module: &str) -> Option<Self> {
        match module.trim().to_ascii_lowercase().as_str() {
            "ibus" => Some(Self::Ibus),
            "fcitx" | "fcitx5" => Some(Self::Fcitx),
            _ => None,
        }
    }
}

/// 在 `main` 最开头、`logging::init` 与任何线程启动之前调用。
///
/// 需要换镜像时本函数不返回（`exec` 成功后当前进程已被替换）。其余情况静默返回，不改变任何行为。
pub(crate) fn ensure_x11_input_method() {
    if !is_x11_session() {
        return;
    }
    let configured = non_empty_env("XMODIFIERS");
    let Some(method) = configured
        .as_deref()
        .map_or_else(detect_input_method, InputMethod::parse_xmodifiers)
    else {
        return;
    };
    // 用户没有配置 `XMODIFIERS` 时，只有确认输入法真的可用才换镜像。
    match method {
        InputMethod::Ibus => {
            if !process_running("ibus-x11") && !start_ibus_xim_server() {
                return;
            }
        }
        InputMethod::Fcitx => {
            if !process_running("fcitx5") && !process_running("fcitx") {
                return;
            }
        }
    }
    if configured.is_none() {
        reexec_with_xmodifiers(method.xim_name());
    }
}

/// 仅 X11：Wayland 下 GPUI 走 text-input 协议，不需要也不应该碰 XIM。
fn is_x11_session() -> bool {
    non_empty_env("WAYLAND_DISPLAY").is_none() && non_empty_env("DISPLAY").is_some()
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// 没有 `XMODIFIERS` 时按 GTK / Qt IM module 配置或正在运行的守护进程判断。
fn detect_input_method() -> Option<InputMethod> {
    for key in ["GTK_IM_MODULE", "QT_IM_MODULE", "CLUTTER_IM_MODULE"] {
        if let Some(method) = non_empty_env(key)
            .as_deref()
            .and_then(InputMethod::from_module)
        {
            return Some(method);
        }
    }
    if process_running("ibus-daemon") {
        Some(InputMethod::Ibus)
    } else if process_running("fcitx5") || process_running("fcitx") {
        Some(InputMethod::Fcitx)
    } else {
        None
    }
}

/// 启动 IBus 的 XIM 服务器；返回是否已有一个存活的服务器。
fn start_ibus_xim_server() -> bool {
    if !process_running("ibus-daemon") {
        return false;
    }
    let Some(path) = find_ibus_xim() else {
        return false;
    };
    match spawn_detached(&path) {
        Ok(mut child) => {
            std::thread::sleep(XIM_SERVER_STARTUP_WAIT);
            // 起来就退出（例如连不上 ibus-daemon）时不要再换镜像。
            child.try_wait().ok().flatten().is_none()
        }
        Err(error) => {
            eprintln!(
                "fluxdown: failed to start IBus XIM server {}: {error}",
                path.display()
            );
            false
        }
    }
}

fn find_ibus_xim() -> Option<PathBuf> {
    IBUS_XIM_PATHS
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .or_else(|| which("ibus-x11"))
}

/// 在 `PATH` 中查找可执行文件（不引入依赖；只做 `is_file` 检查，权限问题交给 `spawn` 报错）。
fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// 独立进程组、丢弃 stdio：关闭终端不会把它带走，它随 ibus-daemon 退出。
fn spawn_detached(path: &Path) -> std::io::Result<Child> {
    Command::new(path)
        .env("XMODIFIERS", InputMethod::Ibus.xim_name())
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// 扫描 `/proc/<pid>/comm` 判断进程是否在运行（不依赖 `ps` / `pgrep`）。
fn process_running(name: &str) -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    entries.flatten().any(|entry| {
        let file_name = entry.file_name();
        if !file_name
            .to_string_lossy()
            .bytes()
            .all(|b| b.is_ascii_digit())
        {
            return false;
        }
        // `comm` 是进程名，可能带换行，最长 15 字节。
        std::fs::read(entry.path().join("comm"))
            .is_ok_and(|comm| comm.strip_suffix(b"\n").unwrap_or(&comm) == name.as_bytes())
    })
}

/// 用带 `XMODIFIERS` 的同一程序替换当前进程；成功时不返回。
fn reexec_with_xmodifiers(xmodifiers: &str) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let error = Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env("XMODIFIERS", xmodifiers)
        .exec();
    eprintln!("fluxdown: failed to restart with XMODIFIERS={xmodifiers}: {error}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xmodifiers_parsing_recognizes_ibus_and_fcitx() {
        assert_eq!(
            InputMethod::parse_xmodifiers("@im=ibus"),
            Some(InputMethod::Ibus)
        );
        assert_eq!(
            InputMethod::parse_xmodifiers("@im=FCITX"),
            Some(InputMethod::Fcitx)
        );
        assert_eq!(
            InputMethod::parse_xmodifiers("@im=ibus;@foo=bar"),
            Some(InputMethod::Ibus)
        );
        assert_eq!(InputMethod::parse_xmodifiers("@im=uim"), None);
        assert_eq!(InputMethod::parse_xmodifiers(""), None);
    }

    #[test]
    fn module_names_only_map_known_input_methods() {
        assert_eq!(InputMethod::from_module("ibus"), Some(InputMethod::Ibus));
        assert_eq!(InputMethod::from_module("fcitx5"), Some(InputMethod::Fcitx));
        assert_eq!(InputMethod::from_module("none"), None);
        assert_eq!(InputMethod::from_module("uim"), None);
    }
}
