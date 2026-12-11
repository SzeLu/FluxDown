// JSON-RPC 2.0 信封与握手（native/protocol/src/rpc.rs）。

import type { JsonValue, ServiceRole } from './common';
import type { RpcErrorObject } from './error';

export const JSONRPC_VERSION = '2.0';
/** 当前协议版本；v30 起曾在 v30–v36 增加的云账号 / 配置同步 / AI 助手 / 云端主题市场 / 云端离线下载接口已整体移除（本 fork 不递增对应版本号）；v33 = 游戏模式（`agent.gameMode.setManual` / `gameModeChanged` / `AgentSnapshot.gameMode`）与浏览器代管 POST 下载（`TaskDto.requestMethod` / `daemon.task.browser*`）（纯增量）。 */
export const PROTOCOL_VERSION = 33;
/** 服务端拒绝低于此版本的客户端，握手时不兼容即断开。 */
export const MIN_PROTOCOL_VERSION = 19;
/** 服务因 `system.shutdown` 退出时的 WebSocket 关闭原因：客户端据此停止重连与重拉。 */
export const CLOSE_REASON_SERVICE_QUIT = 'service-quit';
/** server 模式更新重启时的关闭原因：客户端保持重连，serviceVersion 变化后刷新页面。 */
export const CLOSE_REASON_SERVICE_RESTART = 'service-restart';
/** 订阅者落后于事件广播（lagged）时服务端发送的关闭码：客户端必须重新 snapshot。 */
export const EVENT_GAP_CLOSE_CODE = 4009;
/** 与 {@link EVENT_GAP_CLOSE_CODE} 一同发送的关闭原因。 */
export const EVENT_GAP_CLOSE_REASON = 'event-gap';

/** 请求 ID：字符串或有符号 64 位整数。 */
export type RequestId = string | number;

/** 首帧 `system.hello` 的参数。 */
export interface ClientHello {
  clientName: string;
  clientVersion: string;
  minProtocolVersion: number;
  maxProtocolVersion: number;
  requestedRole: ServiceRole;
  /** 客户端能力（如 `client.selections`）；缺省视为空。 */
  capabilities?: string[];
}

/** `system.hello` 的结果。 */
export interface ServiceHello {
  role: ServiceRole;
  serviceName: string;
  serviceVersion: string;
  protocolVersion: number;
  instanceId: string;
  capabilities: string[];
}

/** 带 ID 的调用请求（服务端 deny_unknown_fields）。 */
export interface RpcRequest {
  jsonrpc: typeof JSONRPC_VERSION;
  id: RequestId;
  method: string;
  params?: JsonValue | object;
}

/** 不带 ID 的通知（如 `service.event`）。 */
export interface RpcNotification {
  jsonrpc: typeof JSONRPC_VERSION;
  method: string;
  params?: JsonValue | object;
}

/** 成功响应：永远没有 `error` 字段。 */
export interface RpcSuccessResponse {
  jsonrpc: typeof JSONRPC_VERSION;
  id: RequestId;
  result: unknown;
}

/** 失败响应：永远没有 `result` 字段；无法恢复请求 ID 的解析/无效请求错误时 `id` 为 null。 */
export interface RpcFailureResponse {
  jsonrpc: typeof JSONRPC_VERSION;
  id: RequestId | null;
  error: RpcErrorObject;
}

export type RpcResponse = RpcSuccessResponse | RpcFailureResponse;
export type RpcIncoming = RpcRequest | RpcNotification;
