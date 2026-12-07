// agent.* 方法：每个包装器接收与 wire 完全一致的 params 对象，返回 wire 结果。
// 仅限 Web 可用的方法（不含读写宿主机路径的 platform.* / installFile / exportLogs 等）。

import { call } from '../client';
import { METHOD } from '../protocol';
import type {
  CaptureCreateGroupParams,
  CapturePreviewParams,
  CaptureResolveParams,
  CaptureResolveResult,
  CaptureSubmitParams,
  CaptureSubmitResult,
  CreateGroupResponse,
  DiagnosticRepairParams,
  DiagnosticsReportDto,
  GatewayPatchParams,
  GatewayRevealTokenResult,
  GatewayStatusDto,
  JsonValue,
  LinkAddressParams,
  LinkApproveParams,
  LinkControlCredentialDto,
  LinkDeviceInfo,
  LinkDeviceParams,
  LinkDiscoveredPeer,
  LinkDiscoveryParams,
  LinkDispatchParams,
  LinkDispatchResult,
  LinkPairBeginParams,
  LinkPairBeginResponse,
  LinkPairFinishParams,
  LinkPairFinishResponse,
  LinkPairingCodeDto,
  LinkRenameParams,
  LinkStopPairingParams,
  LogPathsDto,
  OkResult,
  PendingCaptureDto,
  PowerArmParams,
  PowerArmResult,
  PreferencesPatchParams,
  PreferencesPatchResult,
  ResolvePreviewResponse,
  UpdateCheckParams,
  UpdateStatusDto,
} from '../protocol';

/** 对端用户有 60s 决策窗口，服务端最长等待 70s。 */
const PAIR_FINISH_TIMEOUT_MS = 75_000;
/**
 * Doctor 会真实写入保存目录并运行组件：agent 等 daemon 动态探测最长 30s、修复组件后再探测
 * 同样 30s，再叠加其余检查。留出余量，确保报告（含 `permission_probe` 超时那一行）先于客户端
 * 超时到达。
 */
const DIAGNOSTICS_TIMEOUT_MS = 60_000;

const gateway = {
  get: () => call<GatewayStatusDto>(METHOD.AGENT_GATEWAY_GET),
  patch: (params: GatewayPatchParams) =>
    call<GatewayStatusDto>(METHOD.AGENT_GATEWAY_PATCH, params),
  /** 展示/复制用户 token；未配置为空串。 */
  revealToken: () => call<GatewayRevealTokenResult>(METHOD.AGENT_GATEWAY_REVEAL_TOKEN),
};

const preferences = {
  patch: (params: PreferencesPatchParams) =>
    call<PreferencesPatchResult>(METHOD.AGENT_PREFERENCES_PATCH, params),
};

const link = {
  /** 展示本机配对码并开始广播。 */
  pairingCode: () => call<LinkPairingCodeDto>(METHOD.AGENT_LINK_PAIRING_CODE),
  stopPairing: (params?: LinkStopPairingParams) => call<OkResult>(METHOD.AGENT_LINK_STOP_PAIRING, params),
  discoverySet: (params: LinkDiscoveryParams) =>
    call<OkResult>(METHOD.AGENT_LINK_DISCOVERY_SET, params),
  probe: (params: LinkAddressParams) => call<LinkDiscoveredPeer>(METHOD.AGENT_LINK_PROBE, params),
  pairBegin: (params: LinkPairBeginParams) =>
    call<LinkPairBeginResponse>(METHOD.AGENT_LINK_PAIR_BEGIN, params),
  pairFinish: (params: LinkPairFinishParams) =>
    call<LinkPairFinishResponse>(METHOD.AGENT_LINK_PAIR_FINISH, params, { timeoutMs: PAIR_FINISH_TIMEOUT_MS }),
  approve: (params: LinkApproveParams) => call<OkResult>(METHOD.AGENT_LINK_APPROVE, params),
  remove: (params: LinkDeviceParams) => call<OkResult>(METHOD.AGENT_LINK_REMOVE, params),
  rename: (params: LinkRenameParams) => call<LinkDeviceInfo>(METHOD.AGENT_LINK_RENAME, params),
  refresh: () => call<LinkDeviceInfo[]>(METHOD.AGENT_LINK_REFRESH),
  controlCredential: (params: LinkDeviceParams) =>
    call<LinkControlCredentialDto>(METHOD.AGENT_LINK_CONTROL_CREDENTIAL, params),
  dispatch: (params: LinkDispatchParams) =>
    call<LinkDispatchResult>(METHOD.AGENT_LINK_DISPATCH, params),
};

const capture = {
  submit: (params: CaptureSubmitParams) =>
    call<CaptureSubmitResult>(METHOD.AGENT_CAPTURE_SUBMIT, params),
  /** 等待确认的外部捕获队列。 */
  list: () => call<PendingCaptureDto[]>(METHOD.AGENT_CAPTURE_LIST),
  resolve: (params: CaptureResolveParams) =>
    call<CaptureResolveResult>(METHOD.AGENT_CAPTURE_RESOLVE, params),
  /** 保留浏览器上下文的只读预解析，不消费捕获事务。 */
  preview: (params: CapturePreviewParams) =>
    call<ResolvePreviewResponse>(METHOD.AGENT_CAPTURE_PREVIEW, params, { timeoutMs: 90_000 }),
  createGroup: (params: CaptureCreateGroupParams) =>
    call<CreateGroupResponse>(METHOD.AGENT_CAPTURE_CREATE_GROUP, params),
};

const diagnostics = {
  run: () =>
    call<DiagnosticsReportDto>(METHOD.AGENT_DIAGNOSTICS_RUN, undefined, {
      timeoutMs: DIAGNOSTICS_TIMEOUT_MS,
    }),
  /** 成功返回 `{ ok: true }` 或所转发 daemon RPC 的结果（`refreshTrackers` 等）。 */
  repair: (params: DiagnosticRepairParams) =>
    call<JsonValue>(METHOD.AGENT_DIAGNOSTICS_REPAIR, params, {
      timeoutMs: DIAGNOSTICS_TIMEOUT_MS,
    }),
  logPaths: () => call<LogPathsDto>(METHOD.AGENT_DIAGNOSTICS_LOG_PATHS),
};

const update = {
  check: (params?: UpdateCheckParams) => call<UpdateStatusDto>(METHOD.AGENT_UPDATE_CHECK, params),
  download: () => call<UpdateStatusDto>(METHOD.AGENT_UPDATE_DOWNLOAD),
  install: () => call<UpdateStatusDto>(METHOD.AGENT_UPDATE_INSTALL),
  cancel: () => call<UpdateStatusDto>(METHOD.AGENT_UPDATE_CANCEL),
};

const power = {
  /** One-shot completion or low-speed power action; lowSpeed requires download work and allows 30 seconds to cancel. */
  arm: (params: PowerArmParams) => call<PowerArmResult>(METHOD.AGENT_POWER_ARM, params),
  disarm: () => call<OkResult>(METHOD.AGENT_POWER_DISARM),
};

// 桌面集成：在 agent 所在主机上打开 / 定位任务产物。仅当本连接的 hello 带
// `agent.openTaskFiles` 能力时可用（见 downloads/model/actions.ts）；否则 agent 返回 Unsupported。
// `copyTaskFiles` 另需 `agent.copyTaskFiles` 能力。
const platform = {
  openTask: (params: { taskId: string }) => call<OkResult>(METHOD.AGENT_PLATFORM_OPEN_TASK, params),
  revealTask: (params: { taskId: string }) =>
    call<OkResult>(METHOD.AGENT_PLATFORM_REVEAL_TASK, params),
  /** 产物整体写入主机剪贴板；任一产物不在磁盘上 → `notFound`，不写半份。 */
  copyTaskFiles: (params: { taskIds: string[] }) =>
    call<OkResult>(METHOD.AGENT_PLATFORM_COPY_TASK_FILES, params),
};

export const agent = {
  gateway,
  preferences,
  link,
  capture,
  diagnostics,
  update,
  power,
  platform,
};
