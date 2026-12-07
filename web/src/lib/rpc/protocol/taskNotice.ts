// 任务语义事件（native/protocol/src/task_notice.rs，`DaemonEvent::TaskNotice`）。

/** 一条任务生命周期语义事件（与引擎 webhook 事件同源同语义）。 */
export interface TaskNoticeDto {
  /** 事件唯一 ID（UUID v4）。 */
  deliveryId: string;
  /** webhook wire 名：`task.created` / `task.started` / `task.completed` / `task.failed` / `task.paused` / `queue.started` / `queue.drained`。 */
  event: string;
  timestampMs: number;
  queueId: string;
  queueName: string;
  /** `queue.started` / `queue.drained` 为 null，其余事件必有。 */
  task?: TaskNoticeTaskDto | null;
}

/** `TaskNoticeDto` 里的任务快照（字段语义同引擎 `WebhookTask`）。 */
export interface TaskNoticeTaskDto {
  id: string;
  fileName: string;
  url: string;
  saveDir: string;
  totalBytes: number;
  status: number;
  errorMessage: string;
}
