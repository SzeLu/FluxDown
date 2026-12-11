// 下载页命令的分派规划（纯函数）：本地任务 ≥2 个时合并为一次批量 RPC，
// 避免逐任务并发请求撑满 agent 的 daemon 通道并造成 N 次快照重发。

import { canResumeSeeding, isBrowserOnlyUrl } from './task'
import type { DownloadTaskView } from './task'

export type LocalTaskAction = 'pause' | 'resume' | 'delete'

export interface TaskCommandPlan {
  /** 本地任务 id（去重、保持选择顺序）；单个走单任务方法，多个走批量方法。 */
  localIds: string[]
  batch: boolean
}

/**
 * 已完成的本地任务只有处于可恢复做种态（`canResumeSeeding`）才参与「继续」：引擎对其余完成态的
 * resume 会从头重新下载（#935，镜像 crates/downloads `task_command`）。
 */
export function planTaskCommand(views: readonly DownloadTaskView[], action: LocalTaskAction): TaskCommandPlan {
  const localIds: string[] = []
  const seen = new Set<string>()
  for (const view of views) {
    if (action === 'resume' && view.state === 'completed' && !canResumeSeeding(view)) continue
    if (action === 'resume' && view.state === 'failed' && isBrowserOnlyUrl(view.url)) continue
    if (!seen.has(view.taskId)) {
      seen.add(view.taskId)
      localIds.push(view.taskId)
    }
  }
  return { localIds, batch: localIds.length > 1 }
}
