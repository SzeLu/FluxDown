//! Optional browser-provided names for the captured download.

use gpui::App;

use super::NewDownloadView;

impl NewDownloadView {
    fn ordinary_probe_matches_request(&self, url: &str, cx: &App) -> bool {
        // The link probe sends only the URL. A different request can return a different file.
        self.proxy_choice == super::ProxyChoice::FollowGlobal
            && self.cookie.read(cx).value().trim().is_empty()
            && self.http_user.read(cx).value().trim().is_empty()
            && self.auth_autofill.target.as_deref() == Some(url)
            && self.auth_autofill.has_saved_credential == Some(false)
            && self.user_agent.read(cx).value().trim().is_empty()
            && self.referrer.read(cx).value().trim().is_empty()
            && self
                .headers
                .iter()
                .all(|row| row.key.read(cx).value().trim().is_empty())
    }

    fn inherits_probe_user_agent(&self, user_agent: &str) -> bool {
        user_agent.is_empty() || user_agent == self.context.global_user_agent
    }

    fn queue_uses_probe_user_agent(&self, queue_id: &str) -> bool {
        self.context
            .queues
            .iter()
            .find(|queue| queue.id == queue_id)
            .is_some_and(|queue| self.inherits_probe_user_agent(&queue.default_user_agent))
    }

    pub(super) fn ordinary_name_hint(
        &self,
        url: &str,
        file_name: &str,
        queue_id: &str,
        cx: &App,
    ) -> Option<&str> {
        if file_name.is_empty()
            || self.is_remote()
            || self.ignore_tls_errors
            || self.capture_for(url).is_some()
            || !self.ordinary_probe_matches_request(url, cx)
            || !self.queue_uses_probe_user_agent(queue_id)
        {
            return None;
        }
        self.probe.name_hint_for(url, file_name)
    }
}
