//! Window chrome: the sidebar, the top strip and the empty-library screen.

use miru_core::settings::NavItem;

use gpui::Stateful;

use super::*;

/// How long an icon is hovered before its label appears.
const SIDE_TIP_DELAY: Duration = TIP_DELAY;
/// Moving to another icon within this long of leaving one shows its label at once.
const SIDE_TIP_SWAP: Duration = Duration::from_millis(300);
/// Height of the title bar's tint: the window controls, plus the fade below them.
const TITLE_TINT_H: f32 = 72.;

impl LibraryView {
    /// While a collapsed-sidebar icon (or another `enabled` element) is hovered, its label pops
    /// out to its right. (GPUI tooltips sit right under the pointer, where the cursor covers
    /// them.)
    pub(super) fn side_tip(
        &self,
        collapsed: bool,
        el: Stateful<Div>,
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if !collapsed {
            return el;
        }
        let key: SharedString = key.into();
        let label_el = self.side_label(&key, label);
        el.relative()
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.set_side_tip(key.clone(), *hovered, cx)
            }))
            .children(label_el)
    }

    /// A label centred under `el` after a moment's hover, in place of a tooltip, which would
    /// sit under the pointer on top of the button. `key` is unique to the element.
    pub(super) fn below_tip(
        &self,
        el: Stateful<Div>,
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let key: SharedString = key.into();
        let shown = self.side_tip_key.as_ref() == Some(&key);
        el.relative()
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.set_side_tip(key.clone(), *hovered, cx)
            }))
            .when(shown, |d| d.child(theme::label_below(label)))
    }

    /// Hovering an icon shows its label after a short pause, like a tooltip. While one label is
    /// showing (or just after), moving to the next icon swaps it straight away.
    pub(super) fn set_side_tip(
        &mut self,
        key: SharedString,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        self.side_tip_epoch += 1;
        if !hovered {
            if self.side_tip_key.as_ref() == Some(&key) {
                self.side_tip_key = None;
                self.side_tip_left = Some(Instant::now());
                cx.notify();
            }
            return;
        }
        let swapping = self.side_tip_key.is_some()
            || self
                .side_tip_left
                .is_some_and(|t| t.elapsed() < SIDE_TIP_SWAP);
        if swapping {
            if self.side_tip_key.as_ref() != Some(&key) {
                self.side_tip_key = Some(key);
                cx.notify();
            }
            return;
        }
        let epoch = self.side_tip_epoch;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SIDE_TIP_DELAY).await;
            this.update(cx, |view, cx| {
                if view.side_tip_epoch == epoch {
                    view.side_tip_key = Some(key);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The popped-out label for `key`, if it is the one hovered. Place it inside the hovered
    /// element (made `relative`): it sits just past that element's right edge.
    pub(super) fn side_label(
        &self,
        key: &str,
        label: impl Into<SharedString>,
    ) -> Option<AnyElement> {
        if self.side_tip_key.as_deref() != Some(key) {
            return None;
        }
        let label: SharedString = label.into();
        Some(
            div()
                .absolute()
                .left_full()
                // A zero-size point at the element's vertical middle: the anchored label is absolutely
                // positioned, so flex centring wouldn't apply to it.
                .top(gpui::relative(0.5))
                .size_0()
                .child(
                    gpui::deferred(
                        gpui::anchored().child(
                            div()
                                .ml(px(12.))
                                .mt(px(-13.))
                                .h(px(26.))
                                .px_2p5()
                                .flex()
                                .items_center()
                                .rounded(px(8.))
                                .bg(rgba(0x000000eb))
                                .border_1()
                                .border_color(rgba(0xffffff33))
                                .shadow(theme::card_shadow(0.))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::text())
                                .whitespace_nowrap()
                                .child(label)
                                .with_animation(
                                    "side-tip-in",
                                    Animation::new(theme::motion(120))
                                        .with_easing(ease_out_quint()),
                                    |el, t| el.opacity(t).ml(px(6. + 6. * t)),
                                ),
                        ),
                    )
                    .with_priority(3),
                )
                .into_any_element(),
        )
    }

    // ---- chrome ----------------------------------------------------------------------------

    /// Left navigation, kept quiet: the name, four plain rows and Settings at the bottom, on a
    /// flat surface divided from the page by a hairline. Only the selected row gets a faint
    /// fill. Collapses to an icon rail with hover labels (Ctrl+B or the toggle at the top).
    pub(super) fn render_sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let collapsed = self.settings.sidebar_collapsed;
        let item = |id: &'static str,
                    label: &'static str,
                    icon_path: &'static str,
                    selected: bool,
                    on_click: ClickHandler| {
            let ink = if selected {
                theme::text()
            } else {
                theme::text_secondary()
            };
            div()
                .id(id)
                .tab_index(0)
                .focus_visible(theme::focus_ring)
                .h(px(NAV_ITEM_H))
                .mx_3()
                .px_3()
                .flex()
                .items_center()
                .when(collapsed, |d| d.justify_center())
                .gap_3()
                .rounded(px(8.))
                .cursor_pointer()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .when(selected, |d| d.bg(rgba(0xffffff0f)))
                .when(!selected, |d| d.hover(|s| s.text_color(theme::text())))
                .child(icon(icon_path, 18., ink))
                .when(!collapsed, |d| d.child(label))
                .on_click(on_click)
        };
        let tab_item = |id, label, icon_path, tab: Tab, cx: &mut Context<Self>| {
            let row = item(
                id,
                label,
                icon_path,
                matches!(self.page, Page::Browse(t) if t == tab),
                Box::new(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx))),
            );
            self.side_tip(collapsed, row, id, label, cx)
        };

        let toggle = div()
            .id("sidebar-toggle")
            .tab_index(0)
            .focus_visible(theme::focus_ring)
            .size(px(30.))
            .flex_shrink_0()
            .rounded(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgba(0xffffff0f)))
            .relative()
            .group("sidebar-toggle")
            .when(!collapsed, |d| {
                // Same size as the navigation icons below it.
                d.child(icon("icons/sidebar.svg", 18., theme::text_tertiary()))
            })
            // Collapsed, the button shows the Miru ensō and turns into the expand control on
            // hover (both are stacked; hovering swaps which one is visible).
            .when(collapsed, |d| {
                let layer = || {
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                };
                d.child(
                    layer()
                        .group_hover("sidebar-toggle", |s| s.opacity(0.))
                        .child(icon("icons/enso.svg", 20., theme::text())),
                )
                .child(
                    layer()
                        .opacity(0.)
                        .group_hover("sidebar-toggle", |s| s.opacity(1.))
                        .child(icon("icons/sidebar.svg", 18., theme::text_secondary())),
                )
            })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)));
        // The pop-out label in both states: a GPUI tooltip would linger after the click, as
        // the button moves out from under the pointer.
        let toggle = self.side_tip(
            true,
            toggle,
            "sidebar-toggle",
            if collapsed {
                "Expand sidebar  Ctrl+B"
            } else {
                "Collapse sidebar  Ctrl+B"
            },
            cx,
        );

        let target = self.sidebar_width();
        let from = if collapsed {
            SIDEBAR_W
        } else {
            SIDEBAR_COLLAPSED_W
        };
        // Header: name and collapse toggle. Only the empty space is a window drag handle;
        // marking the whole header as one swallowed clicks on the toggle.
        let drag = || {
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
        };
        let header = div()
            .h(px(NAV_HEIGHT))
            .flex_shrink_0()
            .flex()
            .items_center();
        let header = if collapsed {
            header.child(drag()).child(toggle).child(drag())
        } else {
            header
                .pl_6()
                .pr_3()
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .flex()
                        .items_center()
                        .window_control_area(WindowControlArea::Drag)
                        .font_family(theme::FONT_DISPLAY)
                        .text_size(px(19.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .gap(px(10.))
                        .child(icon("icons/enso.svg", 20., theme::text()))
                        .child("miru"),
                )
                .child(toggle)
        };

        let settings = item(
            "nav-settings",
            "Settings",
            "icons/settings.svg",
            matches!(self.page, Page::Settings),
            Box::new(cx.listener(|this, _, _, cx| this.navigate(Page::Settings, cx))),
        );
        let settings = self.side_tip(collapsed, settings, "nav-settings", "Settings", cx);
        let collections = self.render_sidebar_collections(window, cx);
        let sidebar = div()
            .w(px(target))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(rgba(0x000000ff))
            .border_r_1()
            .border_color(rgba(0xffffff0a))
            .child(header)
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb_4()
                    .child(
                        div()
                            .pt_2()
                            .flex()
                            .flex_col()
                            .gap(px(NAV_ITEM_GAP))
                            // In the order chosen in Settings.
                            .children(self.settings.sidebar_order.iter().map(|nav| match nav {
                                NavItem::Search => {
                                    let row = item(
                                        "nav-search",
                                        nav.label(),
                                        "icons/search.svg",
                                        matches!(self.page, Page::Browse(Tab::Search)),
                                        Box::new(
                                            cx.listener(|this, _, _, cx| this.open_search(cx)),
                                        ),
                                    );
                                    self.side_tip(collapsed, row, "nav-search", nav.label(), cx)
                                }
                                NavItem::Home => tab_item(
                                    "nav-home",
                                    nav.label(),
                                    "icons/home.svg",
                                    Tab::Home,
                                    cx,
                                ),
                                NavItem::Movies => tab_item(
                                    "nav-movies",
                                    nav.label(),
                                    "icons/film.svg",
                                    Tab::Movies,
                                    cx,
                                ),
                                NavItem::Shows => tab_item(
                                    "nav-shows",
                                    nav.label(),
                                    "icons/tv.svg",
                                    Tab::Shows,
                                    cx,
                                ),
                                NavItem::Watchlist => {
                                    let row = item(
                                        "nav-watchlist",
                                        nav.label(),
                                        "icons/bookmark.svg",
                                        matches!(self.page, Page::Watchlist),
                                        Box::new(cx.listener(|this, _, _, cx| {
                                            if !matches!(this.page, Page::Watchlist) {
                                                this.navigate(Page::Watchlist, cx);
                                            }
                                        })),
                                    );
                                    self.side_tip(collapsed, row, "nav-watchlist", nav.label(), cx)
                                }
                                NavItem::Favourites => {
                                    let row = item(
                                        "nav-favourites",
                                        nav.label(),
                                        "icons/heart.svg",
                                        matches!(self.page, Page::Favourites),
                                        Box::new(cx.listener(|this, _, _, cx| {
                                            if !matches!(this.page, Page::Favourites) {
                                                this.navigate(Page::Favourites, cx);
                                            }
                                        })),
                                    );
                                    self.side_tip(collapsed, row, "nav-favourites", nav.label(), cx)
                                }
                            })),
                    )
                    .child(collections),
            )
            // A waiting update: the button downloads and installs it in place (see about.rs).
            .children(self.update_button(collapsed, window, cx))
            .child(div().pb_4().child(settings));

        // Slide between widths right after a toggle; otherwise render at rest.
        if self.sidebar_changed_at.elapsed() < Duration::from_millis(260) {
            sidebar
                .with_animation(
                    ("sidebar", self.sidebar_epoch),
                    Animation::new(theme::motion(220)).with_easing(ease_out_quint()),
                    move |el, t| el.w(px(from + (target - from) * t)),
                )
                .into_any_element()
        } else {
            sidebar.into_any_element()
        }
    }

    /// Window strip over the content: drag area, background-task status and window controls.
    /// It has no background of its own, so the page shows through as it scrolls.
    pub(super) fn render_top_bar(&self) -> impl IntoElement {
        let status: Option<(SharedString, bool)> = match &self.sync {
            SyncStatus::Idle => None,
            SyncStatus::Scanning => Some(("Scanning…".into(), false)),
            SyncStatus::FetchingMetadata => Some(("Updating artwork…".into(), false)),
            SyncStatus::Failed(msg) => Some((msg.clone(), true)),
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(NAV_HEIGHT))
            .flex()
            .items_start()
            // A soft tint across the title bar keeps the window controls legible over bright art. It
            // holds its strength behind the controls, then fades out below them.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(TITLE_TINT_H))
                    .bg(linear_gradient(
                        0.,
                        linear_color_stop(rgba(0x00000000), 0.),
                        linear_color_stop(
                            rgba(0x00000080),
                            1. - theme::WINDOW_CONTROLS_H / TITLE_TINT_H,
                        ),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .h(px(NAV_HEIGHT))
                    .window_control_area(WindowControlArea::Drag)
                    // Same for the drag strip: a press here moves the window, not the hero.
                    .block_mouse_except_scroll(),
            )
            .children(status.map(|(text, failed)| {
                div()
                    .mt_2()
                    .h(px(28.))
                    .px_3()
                    .mr_3()
                    .flex()
                    .items_center()
                    .max_w(px(360.))
                    .rounded_full()
                    .bg(rgba(0x000000b3))
                    .text_xs()
                    .text_color(if failed {
                        rgba(0xff9b9bff)
                    } else {
                        theme::text_secondary()
                    })
                    .child(div().truncate().child(text))
            }))
            .child(theme::window_controls())
    }

    pub(super) fn render_empty(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                div()
                    .font_family(theme::FONT_DISPLAY)
                    .text_size(px(40.))
                    .font_weight(FontWeight::BOLD)
                    .child("Your library awaits"),
            )
            .child(
                div()
                    .text_color(theme::text_secondary())
                    .child("Add a folder of movies or TV shows to get started."),
            )
            .child(div().mt_4().child(primary_button(
                "empty-add",
                Some("icons/plus.svg"),
                "Add folder",
                cx.listener(Self::add_folders),
            )))
    }
}
