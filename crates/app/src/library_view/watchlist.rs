//! The watchlist in the app: the Home shelf, the Watchlist page and the "Add to Watchlist"
//! entry in the ⋯ menus.

use super::*;

impl LibraryView {
    /// Reads the watchlist again, keeping the titles still in the library.
    pub(super) fn reload_watchlist(&mut self) {
        match self.db.watchlist() {
            Ok(keys) => {
                self.watchlist = keys.iter().filter_map(|k| self.item_for_key(k)).collect();
            }
            Err(e) => tracing::error!("reading watchlist: {e}"),
        }
    }

    pub(super) fn on_watchlist(&self, key: &TitleKey) -> bool {
        self.watchlist.iter().any(|item| &item.key == key)
    }

    pub(super) fn set_on_watchlist(&mut self, key: &TitleKey, on: bool, cx: &mut Context<Self>) {
        if let Err(e) = self.db.set_on_watchlist(key, on) {
            self.show_error(format!("Could not update the watchlist: {e}"), cx);
        }
        self.reload_watchlist();
        cx.notify();
    }

    /// "Add to Watchlist" or "Remove from Watchlist", for a title's menus.
    pub(super) fn watchlist_entry(&self, key: &TitleKey) -> MenuEntry {
        let key = key.clone();
        if self.on_watchlist(&key) {
            MenuEntry::new(
                "Remove from Watchlist",
                "icons/bookmark-filled.svg",
                move |this, _, cx| this.set_on_watchlist(&key, false, cx),
            )
        } else {
            MenuEntry::new(
                "Add to Watchlist",
                "icons/bookmark.svg",
                move |this, _, cx| this.set_on_watchlist(&key, true, cx),
            )
        }
    }

    /// The Watchlist page (from the sidebar): every saved title, most recently saved first.
    pub(super) fn render_watchlist(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        self.render_saved_page(
            SavedPage {
                place: SelectPlace::Watchlist,
                title: "Watchlist",
                empty_icon: "icons/bookmark.svg",
                empty_title: "Nothing saved yet",
                empty_hint: "Use the bookmark on a title's page, or ⋯ on a poster.",
            },
            &self.watchlist,
            window,
            cx,
        )
    }

    /// A page of saved titles (Watchlist or Favourites): a header with the count and Select,
    /// then a grid of posters, or a hint while it's empty.
    pub(super) fn render_saved_page(
        &self,
        page: SavedPage,
        items: &[LibraryItem],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let place = page.place;
        let count = items.len();
        let header = div()
            .flex_shrink_0()
            .pt(px(NAV_HEIGHT + 24.))
            .pb_2()
            .px(px(PAGE_PADDING))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .font_family(theme::FONT_DISPLAY)
                            .text_size(px(36.))
                            .font_weight(FontWeight::BOLD)
                            .child(page.title),
                    )
                    .child(
                        div()
                            .text_color(theme::text_tertiary())
                            .child(if count == 1 {
                                "1 title".to_string()
                            } else {
                                format!("{count} titles")
                            }),
                    )
                    .child(div().flex_1())
                    .child(self.select_button(place, count, cx)),
            );
        let body: AnyElement = if items.is_empty() {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(icon(page.empty_icon, 32., theme::text_tertiary()))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(page.empty_title),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme::text_secondary())
                        .child(page.empty_hint),
                )
                .into_any_element()
        } else {
            let width =
                f32::from(window.viewport_size().width) - self.sidebar_width() - PAGE_PADDING * 2.;
            let cols =
                (((width + SHELF_GAP) / (MIN_GRID_TILE + SHELF_GAP)).floor() as usize).max(2);
            let tile = (width - SHELF_GAP * (cols as f32 - 1.)) / cols as f32;
            let scope = place.scope();
            div()
                .id((scope, 0usize))
                .flex_1()
                .overflow_y_scroll()
                .track_scroll(&self.collection_scroll)
                .px(px(PAGE_PADDING))
                .pt_3()
                // Room for the selection bar under the last row while selecting.
                .pb(px(if self.selecting(place) { 132. } else { 48. }))
                .flex()
                .flex_wrap()
                .gap_x(px(SHELF_GAP))
                .gap_y_8()
                .content_start()
                .children(
                    items
                        .iter()
                        .map(|item| self.poster_card(scope, item, tile, cx)),
                )
                .into_any_element()
        };
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(body)
            .child(self.render_selection_bar(place, cx))
            .into_any_element()
    }

    /// The Home shelf: saved titles not yet watched, most recently saved first. Hidden when
    /// there are none.
    pub(super) fn render_watchlist_shelf(&self, cx: &mut Context<Self>) -> AnyElement {
        let cards = self
            .watchlist
            .iter()
            .filter(|item| !self.is_watched(item))
            .take(SHELF_LIMIT)
            .map(|item| self.poster_card("shelf-watchlist", item, POSTER_W, cx))
            .collect();
        self.shelf("Watchlist", "shelf-watchlist", cards, None, cx)
    }
}

/// What differs between the saved-title pages.
pub(super) struct SavedPage {
    pub place: SelectPlace,
    pub title: &'static str,
    pub empty_icon: &'static str,
    pub empty_title: &'static str,
    pub empty_hint: &'static str,
}
