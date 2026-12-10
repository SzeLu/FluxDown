---
description: 根 Cargo.toml 的 GPUI / gpui-kit / quickjs-jit 版本对齐、[patch.crates-io]（librqbit 系）与 release profile 的编译期陷阱
condition: '[\s\S]'
scope: "tool:edit, tool:write"
globs:
  - '**/Cargo.toml'
  - '**/Cargo.lock'
  - '**/third_party/**'
interruptMode: never
---

你正在改 Cargo 清单 / 锁文件 / 第三方补丁。以下补丁与配置牵一发动全身，升级或删改前逐条核对：

- **QuickJS = Longbridge `quickjs-jit`**：gpui-shell 依赖 crates.io `quickjs-jit`（rquickjs API，`=` 精确版本）；engine 以 `rquickjs = { package = "quickjs-jit", … }` 引用同一版本，全工作区一份 VM。升级 gpui-kit 时 engine 的 `quickjs-jit` 跟到 gpui-shell 的同一版本，并重跑 `cargo nextest run -p fluxdown_engine --features plugins,components plugin`。engine 侧禁止叠加 `rust-alloc`/`allocator`（会让 `set_memory_limit` 静默失效）；必带 `parallel`（`AsyncRuntime`/`AsyncContext` 的 Send/Sync 依赖它）。gpui-shell 的 LLRT crypto 对 `rsa` 预发布版敏感，`Cargo.lock` 中 `rsa` / `pkcs1` 须与 gpui-kit 该发布版锁文件同版本（`cargo update -p rsa --precise …`）。
- **GPUI 核心 = gpui-fast（crates.io 发布版）**：`gpui` / `gpui_platform` 以 `package = "gpui-fast{,-platform}"` 引用；gpui-kit 组件（`gpui-base` / `gpui-component` / `gpui-kit-assets`）与 `gpui-shell` 取 crates.io **同一发布版**并全部开 `gpui-fast` feature（漏开任一包会让依赖图里出现两套不兼容的 GPUI 类型）。升级时 gpui-fast 照抄该 gpui-kit 发布 tag 的 `Cargo.toml` 中 `gpui-fast` 版本；gpui-kit 包一律 `default-features = false`，只开 `gpui-fast`，避免把 `gpui-pre` 编进依赖图。Windows 使用 `third_party/gpui-fast-windows` 的 vendored 副本（crates.io 原样 + `third_party/patches/gpui-fast-windows/*.patch`：浮动窗口单次抬升、Shell 原生文件拖拽）；副本不手改，先改副本再 `python3 scripts/vendor-patches.py refresh`，升级走 `sync gpui-fast-windows <版本>`，补丁被上游合入后删除对应文件。只认已发布的 release，不钉 main commit。gpui-shell 版本变化（含补丁版）会改变插件桌面类型目录：同回合重跑 `cargo run -p fluxdown_ui_plugin_ui --example gen_plugin_typings -- packages/plugin-sdk/types/desktop.d.ts`，否则 CI「plugin desktop typings drift」失败。渲染语义见 `.omp/knowledge/clients.md`「GPUI 核心 = gpui-fast」。
- **`xim-ctext` 补丁（X11 中文 / 韩文输入法）**：上游 0.3.0 的 COMPOUND_TEXT 解码只认 UTF-8 / ISO-2022-JP；IBus XIM 在 `XMODIFIERS=@im=ibus` 下提交中文 / 韩文使用 `ESC $ ( A`（GB2312）/ `ESC $ ( C`（KSC5601），上游返回 `UnsupportedEncoding`，而 `zed-xim` 用 `.expect("Encoding Error")` 让 GPUI 主线程 panic——表现为「拼音能唤醒候选，选词后窗口直接消失」。`third_party/xim-ctext` 补上 GB2312（GBK 解码）/ KSC5601（EUC-KR）的 G0 / G1 形式、ASCII / UTF-8 复位、混合段，并把未知转义改为宽松跳过；`[patch.crates-io] xim-ctext` 固定到该副本。上游修复发版后删除补丁条目与副本。
- **Apple 平台保留补丁 `third_party/librqbit-dualstack-sockets`**：上游 0.7.0 在 Apple 平台只放行 macOS 的按索引绑定。补丁随 vendored 依赖保留（不在本项目 cfg 清理范围）；删除前先确认上游已修并重跑 `cargo check`。
- **`libc` 钉 `=0.2.189`（`native/engine/Cargo.toml`，全工作区经此统一）**：引擎 `disk_space.rs` 直接用 `libc::statfs`；0.2.190 起 Apple 路由 / in6 符号收窄到仅 macOS。移动客户端已移除，这条钉版本主要为历史兼容保留；放开前跑一次 `cargo check`。
- **`profile.release` 不设 `panic="abort"`**：`download_manager` 靠 `catch_unwind` 恢复 task panic。
