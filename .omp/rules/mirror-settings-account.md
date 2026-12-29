---
description: 访问密钥策略、开机自启、应用更新/更新说明须与 Web / LuCI 镜像一致
condition: '[\s\S]'
scope: "tool:edit, tool:write"
globs:
  - '**/native/agent/src/server_mode.rs'
  - '**/web/src/lib/token-policy.ts'
  - '**/packaging/openwrt/luci/**/fluxdown.js'
  - '**/native/agent/src/platform/autostart.rs'
  - '**/crates/settings/src/{update_view,version_button}.rs'
  - '**/web/src/lib/{update,releaseNotes,diagnosticInfo}.ts'
  - '**/crates/settings/src/sections/about.rs'
interruptMode: never
---

你正在改动设置相关判定的一侧。下列条目里，标题是事实源一侧、「→」后是必须同回合同步的镜像端：改任一侧都要把另一侧过一遍；有共享夹具的先改夹具用例，再改两侧实现，两侧测试都要跑（`/verify` 第 3 步）。只改了一侧就交付 = 不完整。

## `agent/src/server_mode.rs::validate_access_key`

→ `web/src/lib/token-policy.ts` + OpenWrt LuCI `packaging/openwrt/luci/www/luci-static/resources/view/fluxdown.js::validateToken`（UCI `token` → `FLUXDOWN_TOKEN` + `FLUXDOWN_TOKEN_FORCE=1`）

## 开机自启与旧版迁移

→ `native/agent/src/platform/autostart.rs`：「已启用」尊重系统级禁用（Windows `StartupApproved`、XDG `Hidden` / `X-GNOME-Autostart-enabled`），启动时自动迁移只改启动目标、**绝不**改系统启用状态；见 `.omp/knowledge/clients.md`「开机自启与旧版迁移」

## 应用内更新界面判定（`crates/settings/src/update_view.rs`：阶段 → 文案键、计费网络暂停说明 `paused_line`、手动原因 / 失败键、`can_install` / `can_cancel` / 手动下载地址）

→ `web/src/lib/update.ts`：逐条对齐（`update.test.ts` 覆盖同一组）；状态与流程只归 agent `native/agent/src/update/`，发布资产 / 校验和哨兵 / 双域名依赖见 `.omp/knowledge/hosts-and-api.md`「应用内更新」

## 状态栏版本条目（`crates/settings/src/version_button.rs`：`update_badge` 更新形态、`diagnostic_text` 诊断信息格式）

→ `web/src/lib/update.ts::versionBadge` + `web/src/lib/diagnosticInfo.ts`：逐条对齐（`update.test.ts` / `diagnosticInfo.test.ts` 与 Rust 测试为同一组用例）；诊断信息只含版本 / 渠道 / 协议 / 平台或安装形态 / 客户端 / 语言，不含路径、账户、设备名、地址。

## 更新说明展示规则（`crates/settings/src/sections/about.rs`：`localized_release_body` 按界面语言切段、`strip_version_heading` 去掉正文开头与标题重复的版本标题、`release_date` 取发布日期；标题统一为「v版本 + 发布日期」，由更新窗口展示，关于页只放「更新日志」入口按钮；Web 为关于页对话框）

→ `web/src/lib/releaseNotes.ts` 逐条对齐，`releaseNotes.test.ts` 与 Rust 测试为同一组用例；Web 不引入 Markdown 渲染器，`releaseNoteBlocks` 只拆标题 / 列表 / 段落

## 已移除：云端推送与套餐购买

云账号体系（含云端推送 catalog、套餐购买、推介）已整体移除；这两个分区不再有 GPUI / Web 镜像要求，恢复时必须重新补规则。
