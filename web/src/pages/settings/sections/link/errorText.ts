// 局域网配对 RPC 错误 → 可展示的 i18n 键。只覆盖配对链路；其余按应用错误码回退。

import { RpcError } from '../../../../lib/rpc'
import type { ErrorReason } from '../../../../lib/rpc'

/** reason → 文案键；未列出的 reason 回退按码。 */
const REASON_KEYS: Partial<Record<ErrorReason, string>> = {
  pairingCodeInvalid: 'errReasonPairingCodeInvalid',
  pairingSessionExpired: 'errReasonPairingSessionExpired',
  pairingTimeout: 'errReasonPairingTimeout',
  peerClockSkew: 'errReasonPeerClockSkew',
  pairingPeerUnreachable: 'errReasonPairingPeerUnreachable',
  pairingNotFluxDown: 'errReasonPairingNotFluxDown',
  pairingThrottled: 'errReasonPairingThrottled',
  pairingRejected: 'errReasonPairingRejected',
  pairingSignatureInvalid: 'errReasonPairingSignatureInvalid',
  pairingSelf: 'errReasonPairingSelf',
  pairingVersionMismatch: 'errReasonPairingVersionMismatch',
  peerNotPaired: 'errReasonPeerNotPaired',
  peerOffline: 'errReasonPeerOffline',
  peerOutdated: 'errReasonPeerOutdated',
  linkUnavailable: 'errReasonLinkUnavailable',
}

function codeKey(error: RpcError): string {
  switch (error.appCode) {
    case 'unavailable':
    case 'timeout':
      return 'localServiceDisconnected'
    case 'invalidArgument':
    case 'notFound':
      return 'localServiceInvalidArgument'
    case 'conflict':
      return 'localServiceConflict'
    case 'unsupported':
      return 'settingsUnsupportedOnPlatform'
    default:
      return 'localServiceActionFailed'
  }
}

/** 配对场景的错误文案：`invalidArgument` 优先按地址 / 配对码语义提示。 */
export function linkErrorKey(error: unknown, context: 'generic' | 'pairing' = 'generic'): string {
  if (!(error instanceof RpcError)) return 'accountErrorUnknown'
  const byReason = error.reason ? REASON_KEYS[error.reason] : undefined
  if (byReason) return byReason
  if (context === 'pairing' && error.appCode === 'invalidArgument') return 'localPairingAddressInvalid'
  return codeKey(error)
}
