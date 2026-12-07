// 推送通知页：活动栏路由页（非设置分类）。对应 GPUI `crates/settings/src/webhook_view.rs`：
// 页头（pushNavTitle + 说明）+ 下方滚动区：自托管 Webhook（端点 `webhook.endpoints` + 投递记录）。

import { useCallback, useState } from 'react'
import { useT } from '../../i18n'
import { useAgent, useConnection } from '../../lib/rpc'
import { DeliveryLogGroup } from './DeliveryLogGroup'
import { EndpointsGroup } from './EndpointsGroup'
import { writeErrorText } from './write'
import type { RunWrite } from './write'

const selectDaemonConnected = (snapshot: { daemonConnected: boolean }) => snapshot.daemonConnected

export function WebhooksPage() {
  const t = useT()
  const phase = useConnection().phase
  const daemonConnected = useAgent(selectDaemonConnected, false)
  const [writeError, setWriteError] = useState<unknown>(null)

  // 未连上 agent / daemon：数据只读（GPUI `daemon_connected()`）。
  const disconnected = phase !== 'ready' || !daemonConnected

  const runWrite: RunWrite = useCallback(async (operation) => {
    setWriteError(null)
    try {
      await operation()
      return true
    } catch (error) {
      setWriteError(error)
      return false
    }
  }, [])

  const feedback = disconnected ? t('localServiceDisconnected') : writeError !== null ? writeErrorText(writeError, t) : null

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col bg-surface text-foreground">
      <header className="flex flex-none flex-wrap items-center justify-between gap-x-4 gap-y-2 border-b border-hairline px-6 pt-4 pb-3 mobile:px-4">
        <div className="min-w-0">
          <h1 className="text-title font-semibold text-foreground">{t('pushNavTitle')}</h1>
          <p className="mt-0.5 text-xs text-muted-foreground">{t('pushNavDesc')}</p>
        </div>
      </header>
      {feedback ? (
        <div role="status" className="flex-none px-6 pt-3 text-xs text-destructive mobile:px-4">
          {feedback}
        </div>
      ) : null}
      <div className="min-h-0 flex-1 overflow-y-auto overflow-x-hidden px-6 pt-5 pb-6 mobile:px-4 mobile:pt-4">
        <div className="mx-auto flex w-full min-w-0 max-w-4xl flex-col gap-4">
          <EndpointsGroup disabled={disconnected} runWrite={runWrite} />
          <DeliveryLogGroup disabled={disconnected} runWrite={runWrite} />
        </div>
      </div>
    </div>
  )
}
