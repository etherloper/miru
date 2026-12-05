//! Saved titles: the watchlist (to watch later, shown on Home) and favourites. Keyed like
//! collections (kind, title, year with 0 for none), so entries survive rescans.

use rusqlite::params;

use crate::db::{Db, Result};
use crate::library::{ItemKind, TitleKey};

/// The tables of saved titles, which share a shape.
#[derive(Clone, Copy)]
enum List {
    Watchlist,
    Favourites,
}

impl List {
    fn table(self) -> &'static str {
        match self {
            Self::Watchlist => "watchlist",
            Self::Favourites => "favourites",
        }
    }
}

impl Db {
    /// Watchlist titles, most recently added first.
    pub fn watchlist(&self) -> Result<Vec<TitleKey>> {
        self.saved_titles(List::Watchlist)
    }

    /// Adds a title to the watchlist or takes it off.
    pub fn set_on_watchlist(&self, key: &TitleKey, on: bool) -> Result<()> {
        self.set_saved(List::Watchlist, key, on)
    }

    /// Favourite titles, most recently added first.
    pub fn favourites(&self) -> Result<Vec<TitleKey>> {
        self.saved_titles(List::Favourites)
    }

    /// Makes a title a favourite or not.
    pub fn set_favourite(&self, key: &TitleKey, on: bool) -> Result<()> {
        self.set_saved(List::Favourites, key, on)
    }

    fn saved_titles(&self, list: List) -> Result<Vec<TitleKey>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT kind, title, year FROM {} ORDER BY added_at DESC, rowid DESC",
            list.table()
        ))?;
        let rows = stmt.query_map([], |r| {
            let kind: String = r.get(0)?;
            let year: i64 = r.get(2)?;
            Ok(TitleKey {
                kind: if kind == "show" {
                    ItemKind::Show
                } else {
                    ItemKind::Movie
                },
                title: r.get(1)?,
                year: u16::try_from(year).ok().filter(|y| *y > 0),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn set_saved(&self, list: List, key: &TitleKey, on: bool) -> Result<()> {
        let args = params![key.kind.as_str(), key.title, key.year.unwrap_or(0)];
        let table = list.table();
        if on {
            self.conn.execute(
                &format!(
                    "INSERT OR IGNORE INTO {table} (kind, title, year, added_at)
                     VALUES (?1, ?2, ?3, strftime('%s', 'now'))"
                ),
                args,
            )?;
        } else {
            self.conn.execute(
                &format!("DELETE FROM {table} WHERE kind = ?1 AND title = ?2 AND year = ?3"),
                args,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(kind: ItemKind, title: &str, year: Option<u16>) -> TitleKey {
        TitleKey {
            kind,
            title: title.into(),
            year,
        }
    }

    #[test]
    fn adds_lists_and_removes() {
        let db = Db::open_in_memory().unwrap();
        let heat = key(ItemKind::Movie, "Heat", Some(1995));
        let dark = key(ItemKind::Show, "Dark", None);
        db.set_on_watchlist(&heat, true).unwrap();
        db.set_on_watchlist(&dark, true).unwrap();
        // Adding twice keeps one entry.
        db.set_on_watchlist(&dark, true).unwrap();
        let list = db.watchlist().unwrap();
        assert_eq!(list.len(), 2);
        assert!(list.contains(&heat) && list.contains(&dark));

        // Titles match without regard to case, like the rest of the library.
        db.set_on_watchlist(&key(ItemKind::Movie, "heat", Some(1995)), false)
            .unwrap();
        assert_eq!(db.watchlist().unwrap(), vec![dark]);
    }

    #[test]
    fn favourites_are_kept_apart_from_the_watchlist() {
        let db = Db::open_in_memory().unwrap();
        let heat = key(ItemKind::Movie, "Heat", Some(1995));
        let dark = key(ItemKind::Show, "Dark", None);
        db.set_favourite(&heat, true).unwrap();
        db.set_favourite(&dark, true).unwrap();
        db.set_favourite(&dark, true).unwrap();
        db.set_on_watchlist(&heat, true).unwrap();
        assert_eq!(db.favourites().unwrap().len(), 2);

        db.set_favourite(&key(ItemKind::Show, "dark", None), false)
            .unwrap();
        assert_eq!(db.favourites().unwrap(), vec![heat.clone()]);
        // Unfavouriting leaves the watchlist alone.
        db.set_favourite(&heat, false).unwrap();
        assert_eq!(db.watchlist().unwrap(), vec![heat]);
    }
}
