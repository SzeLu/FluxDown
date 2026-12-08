//! 活动栏「推送通知」页：自托管 Webhook 端点与投递日志。

use std::rc::Rc;

use fluxdown_ui_i18n::Translator;
use fluxdown_ui_theme::{Pane, active_theme};
use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, div, px,
};
use gpui_component::{h_flex, scroll::ScrollableElement as _, v_flex};

use crate::sections::{SectionContext, webhook};
use crate::store::{SettingsErrorKind, SettingsStore};
use crate::ui::{
    CONTENT_PADDING_LEFT, CONTENT_PADDING_RIGHT, field_layout_of, meta_text, page_heading,
};

/// 宿主 / 页面内的窗口动作回调。
pub type WindowAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// 主窗口中的独立「推送通知」页面。
pub struct PushView {
    store: Entity<SettingsStore>,
    translator: Entity<Translator>,
}

impl PushView {
    /// 复用 app 持有的配置存储；关闭设置窗口不影响事件订阅和待保存的修改。
    pub fn new(
        translator: Entity<Translator>,
        store: Entity<SettingsStore>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&translator, |_, _, cx| cx.notify()).detach();
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        Self { store, translator }
    }

    fn feedback(&self, cx: &Context<Self>) -> Option<SharedString> {
        let store = self.store.read(cx);
        let translator = self.translator.read(cx);
        if !store.daemon_connected() {
            return Some(
                translator
                    .text(SettingsErrorKind::Disconnected.i18n_key())
                    .to_owned()
                    .into(),
            );
        }
        store.last_error().map(|error| {
            let mut text = translator.text(error.kind.i18n_key()).to_owned();
            if error.kind == SettingsErrorKind::InvalidArgument && !error.detail.is_empty() {
                text.push_str(": ");
                text.push_str(&error.detail);
            }
            text.into()
        })
    }
}

impl Render for PushView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = active_theme(cx).tokens().clone();
        let hairline = active_theme(cx).extended().colors.hairline;
        let surface = active_theme(cx).pane(Pane::Surface);
        let translator = self.translator.read(cx).clone();
        let feedback = self.feedback(cx);
        let ctx = SectionContext {
            store: &self.store,
            translator: &translator,
            open_update_prompt: None,
        };
        let sections = [
            webhook::endpoints_group(&ctx, None, cx),
            webhook::delivery_log_group(&ctx, cx),
        ];
        let layout = field_layout_of(&sections, window, cx);
        let body =
            v_flex()
                .w_full()
                .gap(tokens.spacing.lg)
                .children(sections.iter().enumerate().map(|(index, section)| {
                    section
                        .render("webhooks", index, layout, window, cx)
                        .into_any_element()
                }));
        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(surface)
            .text_color(tokens.colors.foreground)
            .child(
                h_flex()
                    .flex_none()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(tokens.spacing.lg)
                    .px(px(CONTENT_PADDING_LEFT))
                    .pt(tokens.spacing.lg)
                    .pb(tokens.spacing.md)
                    .border_b_1()
                    .border_color(hairline)
                    .child(div().flex_1().min_w_0().child(page_heading(
                        translator.text("pushNavTitle").to_owned(),
                        translator.text("pushPageSelfHostedDesc").to_owned(),
                        cx,
                    ))),
            )
            .children(feedback.map(|text| {
                meta_text(cx)
                    .px(px(CONTENT_PADDING_LEFT))
                    .py(tokens.spacing.sm)
                    .text_color(tokens.colors.destructive)
                    .child(text)
            }))
            .child(
                v_flex()
                    .id(SharedString::from("push-body-self-hosted"))
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .pl(px(CONTENT_PADDING_LEFT))
                    .pr(px(CONTENT_PADDING_RIGHT))
                    .pt(tokens.spacing.lg + tokens.spacing.xs)
                    .pb(tokens.spacing.xl)
                    .overflow_y_scrollbar()
                    .child(body),
            )
    }
}
