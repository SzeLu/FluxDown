//! 设备本地偏好存储：`AgentState::preferences` 的唯一写入方。
//!
//! 偏好键分两类，两类都只落本机状态文件、都不外发：
//! - agent 自有偏好（窗口位置、语言、应用图标等），由官方 UI 经 `agent.preferences.patch` 写入；
//! - 由别处托管持久化的投影键（例如日志级别写在自己的配置文件里），写入方先在别处落盘，再调用
//!   [`LocalPreferences::project`] 把值投影进偏好快照，供 UI 读取。
//!
//! 每次写入都会推进 `revision` 并广播 [`AgentEvent::PreferencesChanged`]；客户端凭 `revision`
//! 判断在途写入何时落定（见 `AgentPreferencesPatchResult`）。

use std::sync::Arc;

use fluxdown_protocol::{AgentEvent, AgentPreferencesDto};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::event_hub::AgentEventHub;
use crate::state::{AgentState, StateError, StateStore};

#[derive(Clone)]
pub struct LocalPreferences {
    events: AgentEventHub,
    state: Arc<Mutex<AgentState>>,
    store: Arc<StateStore>,
}

impl LocalPreferences {
    #[must_use]
    pub fn new(
        events: AgentEventHub,
        state: Arc<Mutex<AgentState>>,
        store: Arc<StateStore>,
    ) -> Self {
        Self {
            events,
            state,
            store,
        }
    }

    /// 当前偏好快照。
    pub async fn snapshot(&self) -> AgentPreferencesDto {
        self.state.lock().await.preferences.clone()
    }

    /// 写入 / 删除（`deleted = true`）一个偏好键并持久化；返回写入后的偏好 revision。
    pub async fn set(&self, key: String, value: Value, deleted: bool) -> Result<u64, StateError> {
        let preferences = {
            let mut state = self.state.lock().await;
            if deleted {
                state.preferences.values.remove(&key);
            } else {
                state.preferences.values.insert(key, value);
            }
            state.preferences.revision = state.preferences.revision.saturating_add(1);
            state.preferences.clone()
        };
        let revision = preferences.revision;
        self.store.persist(&self.state).await?;
        self.events
            .publish(AgentEvent::PreferencesChanged(preferences));
        Ok(revision)
    }

    /// 投影一个「持久化真源在别处」的偏好值：推进 `revision` 并广播，不写状态文件
    /// （调用方负责自己的落盘）。返回投影后的偏好 revision。
    pub async fn project(&self, key: String, value: Value) -> u64 {
        let mut state = self.state.lock().await;
        state.preferences.values.insert(key, value);
        state.preferences.revision = state.preferences.revision.saturating_add(1);
        let revision = state.preferences.revision;
        self.events
            .publish(AgentEvent::PreferencesChanged(state.preferences.clone()));
        revision
    }
}
