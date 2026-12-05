//! Favourites in the app: the heart on detail pages, the poster menu entry and the Favourites
//! page in the sidebar.

use super::*;
use watchlist::SavedPage;

impl LibraryView {
    /// Reads the favourites again, keeping the titles still in the library.
    pub(super) fn reload_favourites(&mut self) {
        match self.db.favourites() {
            Ok(keys) => {
                self.favourites = keys.iter().filter_map(|k| self.item_for_key(k)).collect();
            }
            Err(e) => tracing::error!("reading favourites: {e}"),
        }
    }

    pub(super) fn is_favourite(&self, key: &TitleKey) -> bool {
        self.favourites.iter().any(|item| &item.key == key)
    }

    pub(super) fn set_favourite(&mut self, key: &TitleKey, on: bool, cx: &mut Context<Self>) {
        if let Err(e) = self.db.set_favourite(key, on) {
            self.show_error(format!("Could not update favourites: {e}"), cx);
        }
        self.reload_favourites();
        cx.notify();
    }

    /// "Add to Favourites" or "Remove from Favourites", for a poster's menu.
    pub(super) fn favourite_entry(&self, key: &TitleKey) -> MenuEntry {
        let key = key.clone();
        if self.is_favourite(&key) {
            MenuEntry::new(
                "Remove from Favourites",
                "icons/heart-filled.svg",
                move |this, _, cx| this.set_favourite(&key, false, cx),
            )
        } else {
            MenuEntry::new(
                "Add to Favourites",
                "icons/heart.svg",
                move |this, _, cx| this.set_favourite(&key, true, cx),
            )
        }
    }

    /// The heart beside a detail page's Play button: filled while it's a favourite.
    pub(super) fn favourite_button(&self, key: &TitleKey, cx: &mut Context<Self>) -> AnyElement {
        let on = self.is_favourite(key);
        let key = key.clone();
        let button = theme::round_button_styled(
            "detail-favourite",
            if on {
                "icons/heart-filled.svg"
            } else {
                "icons/heart.svg"
            },
            theme::BUTTON_H,
            false,
            cx.listener(move |this, _, _, cx| this.set_favourite(&key, !on, cx)),
        );
        let label = if on {
            "Remove from Favourites"
        } else {
            "Add to Favourites"
        };
        self.below_tip(button, "detail-favourite", label, cx)
            .into_any_element()
    }

    /// The Favourites page (from the sidebar), most recently added first.
    pub(super) fn render_favourites(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        self.render_saved_page(
            SavedPage {
                place: SelectPlace::Favourites,
                title: "Favourites",
                empty_icon: "icons/heart.svg",
                empty_title: "No favourites yet",
                empty_hint: "Use the heart on a title's page, or ⋯ on a poster.",
            },
            &self.favourites,
            window,
            cx,
        )
    }
}
