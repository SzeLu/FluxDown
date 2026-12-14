// agent 自有 DTO（native/protocol/src/agent.rs）：网关、外壳、电源、局域网直连、偏好、捕获、诊断等。
// 全部为服务端输出，字段均必带（`Option<T>` → `T | null`）。

import type { JsonValue } from './common';
import type { CreateGroupRequest } from './queue';
import type { CaptureNameHints, CreateTaskRequest } from './task';

// ── 局域网直连路径风格 ──

/** 设备本地文件路径的书写风格。 */
export type PathStyle = 'windows' | 'posix' | 'unknown';

/** 按平台名推断路径风格（对应 Rust `PathStyle::from_platform`）。 */
export function pathStyleFromPlatform(platform: string | null | undefined): PathStyle | null {
  switch ((platform ?? '').trim().toLowerCase()) {
    case 'windows':
    case 'win32':
      return 'windows';
    case 'macos':
    case 'darwin':
    case 'linux':
    case 'android':
    case 'ios':
    case 'freebsd':
    case 'openbsd':
    case 'netbsd':
      return 'posix';
    default:
      return null;
  }
}

/** 设备自报风格，未上报（或 unknown）时按平台推断（对应 Rust `effective_path_style`）。 */
export function effectivePathStyle(device: {
  pathStyle?: PathStyle | null;
  platform?: string | null;
}): PathStyle | null {
  if (device.pathStyle && device.pathStyle !== 'unknown') return device.pathStyle;
  return pathStyleFromPlatform(device.platform);
}

/** `path` 是否为该风格下的绝对路径（对应 Rust `PathStyle::is_absolute`）。 */
export function isAbsolutePath(style: PathStyle, path: string): boolean {
  const p = path.trim();
  switch (style) {
    case 'windows':
      return /^[A-Za-z]:[\\/]/.test(p) || p.startsWith('\\\\');
    case 'posix':
      return p.startsWith('/');
    default:
      return false;
  }
}

/** 无 token 的本地会话视图。 */
/** 已配对设备（P2P 互联）对外视图。`platform` 缺失时字段省略。 */
export interface LinkDeviceInfo {
  fingerprint: string;
  name: string;
  platform?: string;
  online: boolean;
  pairedAt: number;
  lastSeenAt: number;
  /** 对端自报的默认下载目录；旧版对端省略。 */
  defaultSaveDir?: string;
  pathStyle?: PathStyle;
  /** 本机备注名；`name` 已是生效名（备注名优先）。 */
  customName?: string;
  appVersion?: string;
  /** 对端登录云账号时自报的云设备 id（用于与云设备合并）。 */
  cloudDeviceId?: string;
  /** 该对端可控制本机（本机批准过其「请求控制」配对）。 */
  grantsControl?: boolean;
  /** 本机可控制该对端。 */
  controllable?: boolean;
  /** 对端已解除配对。 */
  revoked: boolean;
}

/** 局域网发现的对端（`agent.link.probe` 结果 / `linkDiscoveredChanged`）。 */
export interface LinkDiscoveredPeer {
  fingerprint?: string;
  name: string;
  platform?: string;
  host: string;
  port: number;
  appVersion?: string;
  /** `mdns` | `manual`。 */
  source: string;
}

/** 等待本机确认的入站局域网配对请求。 */
export interface LinkPairingRequestDto {
  sessionId: string;
  peerName: string;
  peerFingerprint: string;
  peerPlatform?: string | null;
  /** 双方肉眼核对的短认证串。 */
  sas: string;
  /** 对端请求「完全控制」本机（批准后其可远程控制本机）；旧版省略。 */
  requestsControl?: boolean;
  expiresAtUnixMs: number;
  /** 生成 DTO 时刻的剩余毫秒；旧主机省略。 */
  ttlMs?: number;
}

/** 本机当前展示的局域网配对码。 */
export interface LinkPairingCodeDto {
  code: string;
  expiresAtUnixMs: number;
  /** 生成 DTO 时刻的剩余毫秒；客户端以收到时刻 + ttlMs 倒计时（免疫时钟偏差），旧主机省略。 */
  ttlMs?: number;
  /** 空数组 = 网关仅监听 127.0.0.1，需开启局域网访问。 */
  addresses: string[];
  fingerprint: string;
  deviceName: string;
}

export interface LinkPairBeginResponse {
  token: string;
  sas: string;
  peerName: string;
  peerFingerprint: string;
}

export interface LinkPairFinishResponse {
  paired: boolean;
  device?: LinkDeviceInfo;
}

export interface LinkControlCredentialDto {
  token: string;
}

// ── 网关 / 外壳 / 电源 / 偏好 ──

/** UI Gateway 运行状态；永远不携带 token 文本（用 revealToken 获取）。 */
export interface GatewayStatusDto {
  takeoverEnabled: boolean;
  jsonrpcEnabled: boolean;
  apiEnabled: boolean;
  mcpEnabled: boolean;
  corsEnabled: boolean;
  userTokenConfigured: boolean;
  /** 当前已验证可用的实际监听端口；修改失败时保持原值。 */
  port: number;
  /** server 模式或环境固定监听地址时为 false。 */
  portEditable: boolean;
  /** 是否对局域网开放兼容 API；修改后下次 agent 启动生效。 */
  lanEnabled: boolean;
  /** 本次运行网关是否实际监听非回环地址。 */
  lanActive: boolean;
}

export type TrayUnavailableReason = 'notBuilt' | 'noDisplay' | 'noHost' | 'initFailed';

/** agent 全局快捷键后端（Rust `GlobalShortcutBackend`）。 */
export type GlobalShortcutBackend = 'unavailable' | 'windows' | 'macOs' | 'x11' | 'waylandPortal';

/** 单个全局快捷键的注册结果（Rust `GlobalShortcutState`）。 */
export type GlobalShortcutState = 'active' | 'inUse' | 'unsupported' | 'permissionRequired' | 'failed';

export interface GlobalShortcutStatusDto {
  action: string;
  /** 规范触发器文本，如 `ctrl-shift-d` / `double:ctrl`。 */
  trigger: string;
  state: GlobalShortcutState;
  detail?: string | null;
}

export interface GlobalShortcutsStatusDto {
  backend: GlobalShortcutBackend;
  entries: GlobalShortcutStatusDto[];
}

/** agent 系统外壳状态。 */
export interface ShellStatusDto {
  trayAvailable: boolean;
  trayUnavailableReason: TrayUnavailableReason | null;
  /** true：关闭全部 UI 后 agent + daemon 继续驻留。 */
  resident: boolean;
  /** 桌面 agent 的全局快捷键状态（Web 不展示；旧 agent 缺省）。 */
  globalShortcuts?: GlobalShortcutsStatusDto;
}

/** 定时完成动作：关机、睡眠或退出桌面应用。 */
export type PowerAction = 'shutdown' | 'sleep' | 'quit';

/** One-shot low-speed condition: 1..=1 GiB/s, continuously for 60..=86400 seconds. */
export interface PowerLowSpeedCondition {
  thresholdBps: number;
  durationSecs: number;
}

/** 定时电源动作状态。 */
export interface PowerStatusDto {
  /** 已排定的延迟（秒）；null = 未启用。 */
  armedDelaySecs: number | null;
  /** 倒计时剩余秒数；等待触发条件（含 daemon 断连）或未启用时为 null。 */
  countdownRemainingSecs: number | null;
  /** 已排定的操作；未启用时为默认值（旧 agent 缺省 = shutdown）。 */
  action?: PowerAction;
  lowSpeed?: PowerLowSpeedCondition | null;
  /** null = not currently qualifying (paused / local work / disconnected / speed recovered). */
  lowSpeedElapsedSecs?: number | null;
}

/** 游戏模式当前触发原因。 */
export type GameModeReason = 'inactive' | 'manual' | 'autoCpu' | 'autoMemory';

/** 游戏模式运行状态（仅桌面独立宿主支持）。 */
export interface GameModeStatusDto {
  available?: boolean;
  active?: boolean;
  reason?: GameModeReason;
  manualOverride?: boolean | null;
  effectiveDownloadLimitBytes?: number;
  effectiveUploadLimitBytes?: number;
  currentCpuPercent?: number | null;
  currentMemoryPercent?: number | null;
}
/**
 * agent 自有偏好及其原子版本。`values` 的值类型随键而异（布尔/整数/浮点/字符串，
 * `custom_categories` 可为 JSON 字符串或数组）。
 */
export interface AgentPreferencesDto {
  revision: number;
  values: Record<string, JsonValue>;
}

/** 偏好键：自定义分类列表。 */
export const CUSTOM_CATEGORIES_PREF_KEY = 'custom_categories';

/** 自定义分类（沿用 `custom_categories` 持久化 JSON 形状）。 */
export interface CustomCategoryDto {
  id: string;
  name: string;
  icon: string;
  /** `extension` | `regex` | `url`。 */
  matchMode: string;
  extensions: string[];
  regexPattern: string;
  /** `url` 模式的通配符模式（`*` 任意串、`?` 单字符、不分大小写、完整匹配整个网址）。 */
  urlPattern: string;
  position: number;
  visible: boolean;
  isBuiltin: boolean;
  builtinType: string | null;
  saveDir: string;
}

/** 分类目录路由（`CategoryRouteDto`）：外部捕获未指定保存目录时随 `daemon.task.create` 交给 daemon。 */
export interface CategoryRouteDto {
  /** 可见普通分类（按 `position`），只保留影响落点的条目。 */
  rules: CategoryRuleDto[];
  /** 「其他」分类的目录；缺省 = 不兜底。 */
  otherDir?: string;
  /** Configured visible builtin category directories, keyed by stable builtinType. */
  archiveCategories?: Record<string, string>;
}

/** `CategoryRouteDto.rules` 的单条普通分类。 */
export interface CategoryRuleDto {
  /** `extension` | `regex` | `url`。 */
  matchMode: string;
  extensions?: string[];
  regexPattern?: string;
  /** `url` 模式的通配符模式。 */
  urlPattern?: string;
  /** 缺省 = 不改变落点，只阻止「其他」兜底。 */
  saveDir?: string;
}

// ── 外部捕获 ──

/** 等待官方 UI 确认的外部捕获（不含 cookie/header 原文，仅摘要）。 */
export interface PendingCaptureDto {
  transactionId: string;
  url: string;
  fileName: string;
  nameHints?: CaptureNameHints | null;
  /** 缺省时无法断定原请求等同于普通 GET。 */
  plainGet?: boolean;
  createdAtUnixMs: number;
  /** 捕获方声明的文件大小（字节，0 = 未知）。 */
  fileSize: number;
  referrer: string;
  /** 确认表单的目录预填，可能来自捕获方或自动分类。 */
  saveDir: string;
  saveDirExplicit?: boolean;
  hasCookies: boolean;
  /** 携带的请求头名（不含值）。 */
  headerNames: string[];
  suggestedTarget?: string;
  routingError?: 'captureRoutingContextRequired' | 'captureRoutingTargetUnavailable' | 'captureRoutingDispatchFailed';
}

/** 只读捕获预解析；不消费事务，原 URL/method/body/audioUrl 不可被表单覆盖。 */
export interface CapturePreviewParams {
  transactionId: string;
  request: CreateTaskRequest;
}

/** 最终清单选择建组；成功后消费事务，sourceUrl 恒取捕获原 URL。 */
export interface CaptureCreateGroupParams {
  transactionId: string;
  request: CreateGroupRequest;
  /** 原表单 HTTP Basic 凭据，非空用户名覆盖浏览器 Authorization。 */
  context: CreateTaskRequest;
}

/**
 * `agent.capture.submitTorrentFile` 参数。`silent=true` 且「免打扰下载」与「跳过二次选择」
 * 偏好均开启时全选文件直接建任务；否则由 daemon 发 BT 文件选择请求。其余字段缺省时维持 daemon 默认目录 / 队列 / 立即开始。
 */
export interface CaptureSubmitTorrentFileParams {
  path: string;
  silent?: boolean;
  saveDir?: string;
  queueId?: string;
  startPaused?: boolean;
}

// ── 诊断 / 更新 ──

export type DiagnosticLevel = 'info' | 'ok' | 'warn' | 'error';

export interface DiagnosticRepairParams {
  /** `reregister` / `use_this_install` / `enable_service` / `register` / `open_log_dir` / `refreshTrackers` / `refreshEd2kServers`。 */
  action: string;
  target?: string;
}

export interface DiagnosticCheckDto {
  /** 稳定 ID，UI 据此选择标题文案与修复动作。 */
  id: string;
  target: string;
  level: DiagnosticLevel;
  detail: string;
  /** 既有 hint code（如 `HINT_CHECK_DISK`），无则为空。 */
  hint: string;
  /** 可用的就地修复动作；无则为 null。 */
  repair: DiagnosticRepairParams | null;
}

export interface DiagnosticsReportDto {
  generatedAtUnixMs: number;
  appVersion: string;
  platform: string;
  agentDataDir: string;
  daemonConnected: boolean;
  checks: DiagnosticCheckDto[];
}

export interface LogPathsDto {
  agentLogDir: string;
  /** daemon 不可达时为空串。 */
  daemonLogDir: string;
}

export interface ReleaseNoteDto {
  version: string;
  publishedAt: string;
  body: string;
}

export type UpdatePhase =
  | 'idle'
  | 'checking'
  | 'upToDate'
  | 'available'
  | 'downloading'
  | 'ready'
  | 'installing'
  | 'failed';

export type UpdateInstallKind =
  | 'windowsSetup'
  | 'windowsPortable'
  | 'macosApp'
  | 'linuxAppImage'
  | 'linuxDeb'
  | 'linuxArch'
  | 'linuxPortable'
  | 'serverBinary'
  | 'docker'
  | 'synology'
  | 'qnap'
  | 'openwrt'
  | 'fnos'
  | 'unknown';

export type UpdateManualReason =
  | 'managedPackage'
  | 'notWritable'
  | 'noAsset'
  | 'elevationUnavailable'
  | 'readOnlyLocation'
  | 'unofficialBuild'
  | 'unsupported'
  | 'unknown';

export type UpdateFailure =
  | 'network'
  | 'verify'
  | 'storage'
  | 'install'
  | 'elevationCancelled'
  | 'installIncomplete'
  | 'unknown';

/** 自更新状态（native/protocol `UpdateStatusDto`）；`agent.update.*` 返回它，也是 `AgentSnapshot.update`。 */
export interface UpdateStatusDto {
  phase: UpdatePhase;
  currentVersion: string;
  /** 最近一次检查使用的渠道（`stable` | `frontier`）。 */
  channel: string;
  latestVersion: string;
  hasUpdate: boolean;
  installKind: UpdateInstallKind;
  /** 为空表示可一键「更新并重启」。 */
  manualReason?: UpdateManualReason | null;
  assetName: string;
  assetSize: number;
  downloadedBytes: number;
  /** 下载完成后立即安装（用户已点「更新并重启」，包仍在下载）。 */
  installPending: boolean;
  /** 手动升级用的资产直链；无可用资产时为空串。 */
  downloadUrl: string;
  releasePageUrl: string;
  notes: ReleaseNoteDto[];
  failure?: UpdateFailure | null;
  /** 失败的技术细节（英文）。 */
  errorDetail: string;
  /** 最近一次成功检查的 Unix 毫秒时间戳；0 = 尚未检查成功。 */
  checkedAtMs: number;
}
