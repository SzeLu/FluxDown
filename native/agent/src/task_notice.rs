//! daemon `TaskNotice` 的本地分流：托盘结果、提示音与失败系统通知。
//!
//! `TaskNotice` 只由 agent 消费、不转发给 UI；这是本机通知 / 提示音的唯一入口。

use crate::event_hub::AgentEventHub;

/// 把一条 daemon 事件交给本地消费方；不是 `TaskNotice` 的事件照常进快照。
pub(crate) fn route_daemon_event(
    events: &AgentEventHub,
    sounds: Option<&crate::sound::SoundSender>,
    failures: Option<&crate::failure_notice::FailureSender>,
    event: fluxdown_protocol::DaemonEvent,
) {
    match event {
        fluxdown_protocol::DaemonEvent::TaskNotice(notice) => {
            #[cfg(all(windows, feature = "desktop"))]
            events.record_tray_result(&notice);
            if let Some(sounds) = sounds {
                crate::sound::offer(sounds, &notice);
            }
            if let Some(failures) = failures {
                crate::failure_notice::offer(failures, &notice);
            }
        }
        event => {
            events.apply_daemon_event(event);
        }
    }
}
