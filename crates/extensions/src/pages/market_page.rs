//! 插件市场子页：搜索 / 排序工具栏 + 双列卡片（窄宽度单列）。

use std::collections::HashMap;

use fluxdown_protocol::{MarketEntryDto, PluginDto};
use fluxdown_ui_components::{
    Button, ButtonVariant, ControlExt as _, FluxIcon, StateLayer, button, dropdown_trigger,
    loading_button, loading_icon_button, tooltip_view, truncated_text,
};
use fluxdown_ui_theme::active_theme;
use gpui::{
    Anchor, AnyElement, App, Context, Div, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement as _, Styled, Window, div,
    prelude::FluentBuilder as _, relative,
};
use gpui_component::{
    Icon, Sizable as _,
    button::Button as GpuiButton,
    h_flex,
    input::{Input, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    v_flex,
};

use super::{Frame, plugins::MARKET_PAGE_SIZE};
use crate::{
    ExtensionsView,
    components::{
        panel::{PanelRequest, PanelTab, PanelTarget},
        plugin_detail::yanked_label,
    },
    market::{
        MarketAction, MarketSort, arrange_market, filter_market, market_action, page_of, risk_of,
    },
    ui,
};

/// 市场卡片的最小宽度：容器放不下两张时降为单列。
const CARD_MIN_WIDTH: f32 = 260.;
/// 「安装 / 更新 / 已安装」按钮的最小宽度：不同文案保持同宽对齐。
const ACTION_MIN_WIDTH: f32 = 76.;
/// 卡片简介的最多行数。
const DESCRIPTION_LINES: usize = 3;

/// 市场安装按钮（未绑定点击）：按状态取文案与外观。
pub(crate) fn market_action_button(
    id: impl Into<ElementId>,
    entry: &MarketEntryDto,
    action: MarketAction,
    pending: bool,
    frame: Frame<'_>,
    cx: &App,
) -> Button {
    let key = match (action, pending) {
        (MarketAction::Install, false) => "marketInstallButton",
        (MarketAction::Install, true) => "marketInstallingButton",
        (MarketAction::Update, false) => "marketUpdateButton",
        (MarketAction::Update, true) => "marketUpdatingButton",
        (MarketAction::Installed, _) => "marketInstalledButton",
        (MarketAction::Unavailable, _) => "marketUnavailableButton",
        (MarketAction::NeedsAppUpdate, _) => "marketNeedsAppUpdate",
    };
    let label = frame
        .translator
        .text_with(key, &[("version", &entry.min_app_version)]);
    let actionable = matches!(action, MarketAction::Install | MarketAction::Update);
    let variant = if action == MarketAction::Install {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Secondary
    };
    loading_button(id, label, variant, pending, cx)
        .flex_none()
        .min_w(active_theme(cx).text_extent(ACTION_MIN_WIDTH))
        .disabled(!actionable || pending || frame.stale)
}

/// 条目展示名：索引缺名时回退插件 id。
fn entry_name(entry: &MarketEntryDto) -> &str {
    if entry.name.is_empty() {
        &entry.plugin_id
    } else {
        &entry.name
    }
}

impl ExtensionsView {
    pub(crate) fn render_market_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.ensure_market_loaded(window, cx);
        let search = self.ensure_market_search(window, cx);
        let query = search.read(cx).value().to_string();
        let theme = active_theme(cx);
        let frame = Frame {
            translator: self.translator.read(cx),
            tokens: theme.tokens(),
            extended: theme.extended(),
            components: theme.components(),
            stale: self.controller.is_stale(),
        };
        let Frame {
            translator, tokens, ..
        } = frame;
        let market = &self.plugins.market;
        let mut root = v_flex()
            .w_full()
            .gap(tokens.spacing.md)
            .child(self.render_market_toolbar(&search, frame, cx))
            .children(
                self.install_error()
                    .map(|error| self.render_failure(error, None, frame, cx)),
            );
        if market.loading && market.entries.is_empty() {
            return root.child(ui::meta_text(
                translator.text("pluginCommonLoading").to_owned(),
                frame,
            ));
        }
        if let Some(error) = &market.error {
            return root.child(ui::status_line(
                FluxIcon::CircleAlert,
                tokens.colors.destructive,
                translator.text_with("marketLoadFailed", &[("message", error)]),
                frame,
            ));
        }
        if market.catalog.is_empty() {
            return root.child(ui::empty_state(
                FluxIcon::Package,
                translator.text("marketEmpty").to_owned(),
                None,
                frame,
            ));
        }
        let filtered = arrange_market(filter_market(&market.catalog, &query), market.sort);
        if filtered.is_empty() {
            return root.child(ui::empty_state(
                FluxIcon::Search,
                translator.text("marketSearchNoResult").to_owned(),
                None,
                frame,
            ));
        }
        let installed_by_id = self
            .controller
            .plugins()
            .iter()
            .map(|plugin| (plugin.identity.as_str(), plugin))
            .collect::<HashMap<_, _>>();
        let (visible, remaining) = page_of(&filtered, market.limit);
        let cards = visible
            .iter()
            .map(|entry| self.render_market_card(entry, &installed_by_id, frame, cx))
            .collect::<Vec<_>>();
        // 奇数张时补一个零高占位，末行卡片不会独占整行。
        let filler = (cards.len() % 2 == 1).then(|| {
            div()
                .flex_grow(1.)
                .flex_basis(relative(0.45))
                .min_w(active_theme(cx).text_extent(CARD_MIN_WIDTH))
        });
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .w_full()
                .gap(tokens.spacing.md)
                .children(cards)
                .children(filler),
        );
        root.when(remaining > 0, |this| {
            this.child(
                h_flex().justify_center().child(
                    button(
                        "market-show-more",
                        translator
                            .text_with("marketShowMore", &[("count", &remaining.to_string())]),
                        ButtonVariant::Secondary,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.plugins.market.limit += MARKET_PAGE_SIZE;
                        cx.notify();
                    })),
                ),
            )
        })
    }

    pub(crate) fn render_market_toolbar(
        &self,
        search: &Entity<InputState>,
        frame: Frame<'_>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let Frame {
            translator, tokens, ..
        } = frame;
        let market = &self.plugins.market;
        let sort = market.sort;
        let view = cx.entity();
        let labels = MarketSort::ALL.map(|option| {
            (
                option,
                SharedString::from(translator.text(option.label_key()).to_owned()),
            )
        });
        let picker = dropdown_trigger(
            GpuiButton::new("market-sort").outline().control(cx),
            format!(
                "{}: {}",
                translator.text("marketSortLabel"),
                translator.text(sort.label_key())
            ),
            cx,
        )
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            labels.iter().fold(menu, |menu, (option, label)| {
                let view = view.clone();
                let option = *option;
                menu.item(
                    PopupMenuItem::new(label.clone())
                        .checked(option == sort)
                        .on_click(move |_, _, cx| {
                            view.update(cx, |this, cx| {
                                this.plugins.market.sort = option;
                                this.plugins.market.limit = MARKET_PAGE_SIZE;
                                cx.notify();
                            });
                        }),
                )
            })
        });
        let refreshing = market.loading || self.plugins.market_hold.is_held();
        let refresh_label = SharedString::from(translator.text("marketRefreshTooltip").to_owned());
        let tooltip = refresh_label.clone();
        h_flex()
            .w_full()
            .gap(tokens.spacing.sm)
            .items_center()
            .child(
                Input::new(search)
                    .control(cx)
                    .flex_1()
                    .prefix(
                        Icon::new(FluxIcon::Search)
                            .size(frame.extended.icon.md)
                            .text_color(tokens.colors.muted_foreground),
                    )
                    .cleanable(true),
            )
            .child(picker)
            .child(
                loading_icon_button(
                    "market-refresh",
                    refresh_label,
                    Icon::new(FluxIcon::RotateCw)
                        .with_size(gpui_component::Size::Size(frame.extended.icon.md))
                        .text_color(tokens.colors.muted_foreground),
                    ButtonVariant::Ghost,
                    refreshing,
                    cx,
                )
                .tooltip(move |window, cx| tooltip_view(tooltip.clone(), window, cx))
                .disabled(refreshing || frame.stale)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.plugins.market_hold.start(cx);
                    this.load_market(window, cx);
                })),
            )
    }

    fn render_market_card(
        &self,
        entry: &MarketEntryDto,
        installed_by_id: &HashMap<&str, &PluginDto>,
        frame: Frame<'_>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Frame {
            translator, tokens, ..
        } = frame;
        let theme = active_theme(cx);
        let installed = installed_by_id.get(entry.plugin_id.as_str()).copied();
        let action = market_action(entry, installed, self.controller.host_version());
        let pending = self.plugins.market.pending.contains(&entry.plugin_id);
        let display = entry.localized(translator.locale());
        let name = entry_name(&display);
        let byline = if entry.author.is_empty() {
            format!("v{}", entry.version)
        } else {
            format!("v{} · {}", entry.version, entry.author)
        };
        let target = entry.clone();
        v_flex()
            .id(SharedString::from(format!(
                "market-card-{}",
                entry.plugin_id
            )))
            .relative()
            .flex_grow(1.)
            .flex_basis(relative(0.45))
            .min_w(theme.text_extent(CARD_MIN_WIDTH))
            .p(tokens.spacing.md)
            .gap(tokens.spacing.sm)
            .rounded(tokens.radius.lg)
            .border(frame.extended.stroke.thin)
            .border_color(frame.extended.colors.hairline)
            .bg(theme.raised(tokens.colors.surface))
            .child(StateLayer::new(tokens.radius.lg).hover(frame.extended.colors.row_hover))
            .child(
                h_flex()
                    .w_full()
                    .gap(tokens.spacing.sm)
                    .items_center()
                    .child(ui::tile(
                        ui::plugin_glyph(
                            name,
                            &display.description,
                            &entry.tags,
                            &entry.permissions,
                            false,
                        ),
                        theme.density().control + tokens.spacing.sm,
                        false,
                        frame,
                    ))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                self.name_link(entry, frame, cx).child(
                                    ui::title_box(frame)
                                        .truncate()
                                        .child(truncated_text("title", name.to_owned())),
                                ),
                            )
                            .child(ui::meta_text(byline, frame).truncate()),
                    )
                    .child(self.detail_icon(entry, frame, cx)),
            )
            // 长简介收成三行，全文在详情面板。
            .child(
                div().w_full().flex_1().child(
                    ui::meta_text(display.description.clone(), frame)
                        .text_ellipsis()
                        .line_clamp(DESCRIPTION_LINES),
                ),
            )
            .children(ui::homepage_link("homepage", &entry.homepage, frame))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(tokens.spacing.xs)
                    .child(ui::risk_chip("risk", risk_of(&entry.permissions), frame))
                    .children(
                        yanked_label(translator, &entry.yanked)
                            .map(|label| ui::tone_pill(label, tokens.colors.destructive, frame)),
                    )
                    .child(div().flex_1())
                    .child(
                        market_action_button("install", entry, action, pending, frame, cx)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.request_market_install(target.clone(), window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    /// 可点击的名称容器：点击打开条目详情面板。
    fn name_link(
        &self,
        entry: &MarketEntryDto,
        frame: Frame<'_>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let target = entry.clone();
        div()
            .id("name")
            .min_w_0()
            .cursor_pointer()
            .hover(|style| style.text_color(frame.extended.colors.accent_text))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_market_entry(target.clone(), window, cx);
            }))
    }

    fn open_market_entry(
        &mut self,
        entry: MarketEntryDto,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_panel(
            PanelRequest {
                target: PanelTarget::Market(Box::new(entry)),
                tab: PanelTab::Overview,
                consent: None,
                arm_uninstall: false,
            },
            window,
            cx,
        );
    }

    /// 打开条目详情面板的图标按钮。
    fn detail_icon(&self, entry: &MarketEntryDto, frame: Frame<'_>, cx: &Context<Self>) -> Button {
        let target = entry.clone();
        ui::action_icon(
            "detail",
            FluxIcon::Info,
            frame.translator.text("pluginViewDetail").to_owned(),
            frame,
            cx,
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.open_market_entry(target.clone(), window, cx);
        }))
    }
}
