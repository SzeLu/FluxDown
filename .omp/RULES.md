# FluxDown 粘性红线

每次请求都携带，只收不可逆操作门槛、分支模型与用户拍板的产品决定；其余规范见项目根 AGENTS.md（会话开头加载）与 `.omp/rules/` 路径规则（编辑命中时注入）：

- UI 维护边界：PC 默认指 GPUI（`crates/*` 包 `fluxdown_ui_*` + `native/{agent,daemon,protocol}`）；headless Web SPA `web/` 同走 agent `/rpc`。旧 Flutter 工程、hub 与原生移动端客户端已退役，不要求维护或恢复；共享 assets、当前客户端的旧数据/主题/升级兼容与官网旧主题编辑器保留。
- git 写操作门槛 = 用户授权：用户在本会话要求过（含 `/commit`、「提交」「推一下」「发版」）即视为已授权，核对前置条件后直接做完；未要求而想顺手做 → 先问。授权按动作粒度计（提交 ≠ 推送，打 tag ≠ 发布）。推送 v* tag 在上游会触发全平台发布流水线，不可逆（本 fork 已移除工作流，仍按不可逆对待）。
- 分支模型：`main` = 开发分支（超集 / 最新），`stable` = 稳定分支（子集）。日常开发一律在 `main`；禁止直接向 `stable` 提交功能。
- `stable` 只能通过合并 `main`（或从 `main` cherry-pick）前进；hotfix 若直接进 `stable`，必须同回合同步回 `main`。
- 一致性判定：`git log stable --not main --oneline` 必须为空。任何操作后不为空即违规，先修复再继续。
- 稳定 tag `vX.Y.Z` 只从 `stable` 打；预览 tag `vX.Y.Z-rc.N` 只从 `main` 打（CI 有分支守卫，打错分支整条流水线失败）。
- 上游同步（用户 2026-12-07 决定，2026-12-08 追加 RSS）：从 `upstream`（`zerx-lab/FluxDown`）拉取改动时，本 fork 已移除的账户相关部分一律不合入——云账号 / 登录注册 / 配置同步 / 云设备与远程任务 / AI 助手 / 云端推送 / 套餐与推介 / 私有插件商店与收藏 / 客户端主题市场 / 会员下载令牌 / CDN 样本上报 / 防吸血证据上报。**RSS 订阅功能同样一律不合入**（用户 2026-12-08 决定）：引擎 `rss/` 与通用 `subscription` provider 抽象、插件 manifest 的 `subscriptions` 与 `subscribe(ctx)`、daemon 的 RSS 轮询与 RPC、API 的 `/api/v1/rss*` / MCP `rss_*` / OpenAPI schema、agent 的 RSS 图片代理与通知 / Doctor 探测、GPUI `crates/rss`、Web `pages/rss`、CLI `rss` 子命令、i18n RSS 键、DB `rss_sources` / `rss_items` 与 `tasks.rss_source_id`、以及官网 / README 的 RSS 功能条目。冲突以本 fork 的删除为准，不恢复对应代码、DTO、RPC 方法、i18n 键、OpenAPI schema、DB DDL 与文档条目；其余引擎、daemon、API、下载、插件与公共 UI 改动正常合并。
- GPUI 下载页侧栏：「状态」文件夹（全部/下载中/已完成/做种中/失败/已暂停；「做种中」对齐 qBittorrent Seeding 过滤器，用户 2026-10-22 决定新增，做种任务同时计入「已完成」）仅「全部」内嵌分类子项，其余状态不显示分类或展开箭头（用户 2026-11-11 决定）；**不做独立的「分类」分区**（用户 2026-09-09 明确决定）；分类的新建/编辑走「全部」内分类子项的右键菜单。
- 123 云盘直链只给 ≥ 0.6.0 的应用内更新（UA `fluxdown-agent|android/<版本>`，空 UA 不给）；官网浏览器下载（含大陆访客）不走 123，大陆走 dl-cn（用户 2026-10-25 决定）。
- 会员下载豁免（用户 2026-11-29 决定；客户端已随云账号移除，不再发送会员令牌）：仅官网服务端保留历史准入逻辑。细则见 `ops.md` 会员下载豁免条。
- BT 防吸血（用户 2026-10-31 决定）：客户端已随云账号移除证据上报与云名单拉取，只保留本机检测与规则执行；检测规则上线默认「仅观察」，用户逐条开启执行；私有种子默认不检测。落点见 `.omp/knowledge/ops.md` 防吸血条。
- BT 防吸血名字规则（用户 2026-11-12 决定）：按客户端名 / Peer ID 的规则是「默认仅观察」的唯一例外，默认直接执行，可封禁；迅雷做种时一律封、下载时只放行 0.0.1.9；本机规则为设备本地。伪造名字的交给云端 IP 名单，不做设备指纹。细则见 `ops.md` 防吸血条。
- 站点代理规则（用户 2026-10-28 决定）：四种代理模式下都生效、首条命中；只有代理「跟随全局」的任务 / 订阅看规则；规则只存设备本地（用户 2026-11-30 决定）。插件请求（含开发模式插件、插件订阅、登录）同样遵循规则与 Auto 换路，解析与下载同出口（用户 2026-10-29 决定）。细则见 engine.md `proxy_rules.rs` 与 `plugin/call_egress.rs` 条。
- 插件国际化（用户 2026-11-15 决定）：客户端安装／加载不强制要求国际化；插件市场首次发布与版本更新必须满足国际化准入，已有版本不追溯。历史豁免按可信发布基线的 identity/version/contentHash 判定，不接受作者自报旧版本。
- 静默自动更新（用户 2026-11-15 决定，#326）：默认关、设备本地显式开启；仅全部桌面窗口关闭、无下载 / 做种活动且无需提权时自动安装并重启后台服务，不主动开窗。Android 仍须系统确认，系统包授权不绕过。
- AI 助手（用户 2026-11-28 决定，已随云账号整体移除）：客户端与 agent 均无入口，不恢复。
- CDN 加速网络（用户 2026-11-30 决定，已随云账号移除上报）：agent 只从公开端点拉取 `/api/v1/cdn/config` 节点提示（免登录），不再向云端上报任何样本；引擎侧历史采样管道待后续清理。
- 主题市场（用户 2026-11-30 决定）：客户端市场 UI 与分享入口已随云账号移除；官网 `/themes` 主题市场保留。
- 嗅探规则云端管控（用户 2026-12-01 决定）：官方 / 社区规则与吊销列表统一由 FluxCloud 管理并经 HTTPS 下发（桌面端按 sequence 防回滚），GitHub 仓 `fluxdown-sniff-rules` 直接归档（不做镜像、不保留登记仓库 / Issue 通道）；客户端规则分享已随云账号移除，管理员可下架 / 吊销并留审计；不设分类，按站点自动归组；云端检查器由扩展规则源码打包、FluxCloud 内嵌 QuickJS 执行。细则见 `ops.md` 嗅探规则条。
- Rust 默认安全：`unsafe`（块 / fn / impl / extern / 属性）仅限经审查、std 与现有直接依赖无**语义等价**安全替代的平台边界；必须 cfg + SAFETY + 最小范围 + 健全的安全接口 + RAII/线程归属，禁止 unsafe Send/Sync。不得为去 unsafe 破坏预分配、并发写、大卷空间或错误语义；`native/{api,protocol,daemon,server,nmh}` 与 `crates/*`、`scripts/desktop-dev` 的项目源码保持零 unsafe（宏展开/依赖另审；唯一例外 `crates/app/src/app_icon.rs` 的 macOS `setApplicationIconImage(Some)` 单个调用，用户 2026-10-30 决定）。细则见 `rule://no-unsafe-in-rust`。
