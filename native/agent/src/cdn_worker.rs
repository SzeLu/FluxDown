//! CDN 云端节点提示下发工作器（公开端点，免登录）。
//!
//! 只拉取 `/api/v1/cdn/config` 并交给 daemon；本机不再向云端上报任何样本。

use std::collections::BTreeMap;
use std::time::Duration;

use fluxdown_protocol::{CdnConfigApplyParams, method};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::daemon_client::DaemonClient;

const CONFIG_INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);
/// 拉取 `/cdn/config` 失败（限频 / 网络）后的重试间隔，成功后回到 12h 周期。
const CONFIG_RETRY: Duration = Duration::from_secs(5 * 60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

pub struct CdnWorker {
    base_url: String,
    http: crate::http_client::LazyHttpClient,
    daemon: DaemonClient,
}

impl CdnWorker {
    #[must_use]
    pub fn new(base_url: String, daemon: DaemonClient) -> Self {
        Self {
            base_url,
            http: crate::http_client::LazyHttpClient::new(|| {
                crate::tls::client_builder(crate::tls::HttpVersion::Any).timeout(REQUEST_TIMEOUT)
            }),
            daemon,
        }
    }

    pub async fn run(self, cancel: CancellationToken) {
        let mut interval = tokio::time::interval(CONFIG_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = cancel.cancelled() => return,
                _ = interval.tick() => {
                    if let Err(error) = self.refresh_config().await {
                        tracing::warn!(error = %error, "CDN config refresh failed");
                        tokio::select! {
                            _ = cancel.cancelled() => return,
                            _ = tokio::time::sleep(CONFIG_RETRY) => {}
                        }
                    }
                }
            }
        }
    }

    async fn refresh_config(&self) -> Result<(), WorkerError> {
        let url = format!("{}/api/v1/cdn/config", self.base_url.trim_end_matches('/'));
        let config: Value = self
            .http
            .get()
            .await
            .map_err(WorkerError::Http)?
            .get(&url)
            .send()
            .await
            .map_err(WorkerError::Request)?
            .error_for_status()
            .map_err(WorkerError::Request)?
            .json()
            .await
            .map_err(WorkerError::Request)?;
        let mut values = BTreeMap::new();
        if let Some(resolvers) = config.get("resolvers") {
            values.insert(
                "cdn_resolver_endpoints".to_owned(),
                serde_json::to_string(resolvers)?,
            );
        }
        if let Some(subnets) = config
            .get("ecs_subnets")
            .or_else(|| config.get("ecsSubnets"))
        {
            values.insert(
                "cdn_ecs_subnets".to_owned(),
                serde_json::to_string(subnets)?,
            );
        }
        if let Some(hints) = config.get("hints_base").or_else(|| config.get("hintsBase")) {
            values.insert(
                "cdn_hints_base".to_owned(),
                hints
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| hints.to_string()),
            );
        }
        if values.is_empty() {
            return Ok(());
        }
        let _: Value = self
            .daemon
            .call(
                method::DAEMON_CDN_CONFIG_APPLY,
                Some(CdnConfigApplyParams { values }),
            )
            .await
            .map_err(WorkerError::Daemon)?;
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    #[error(transparent)]
    Http(#[from] crate::http_client::HttpClientError),
    #[error("CDN config request failed: {0}")]
    Request(reqwest::Error),
    #[error("daemon CDN RPC failed: {0:?}")]
    Daemon(fluxdown_protocol::RpcErrorData),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}
