//! Not in the original: the store of old crests and kits, what was bought there and what is in
//! use. Only in the builds made with the `store` feature, off by default: neither the button nor
//! the window exist in the released game. No payment is taken yet (`screens::store`).
//!
//! The goods are not part of the game: they come from `store/catalog.json` in the data folder,
//! with their pictures beside it. What was bought is kept in `store/purchases.json`, for every
//! career, and only changes pictures: nothing in a save depends on it.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use eframe::egui;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Crest,
    Kit,
}

/// A crest or a kit on sale.
#[derive(Clone, Debug, Deserialize)]
pub struct Good {
    pub id: String,
    pub kind: Kind,
    /// The club's folder in the data packs (`bra/vila-exemplo`).
    pub club: String,
    pub name: String,
    /// What tells it from the others, under the name ("Terceira 2022").
    #[serde(default)]
    pub detail: Option<String>,
    pub cents: u32,
    /// The year it is from, to put the newest first.
    #[serde(default)]
    pub year: Option<i32>,
    /// The picture, from the store's folder.
    pub picture: String,
    /// A kit at the size of the data packs' ones, for the pitch; the picture without it.
    #[serde(default)]
    pub worn: Option<String>,
    /// The goalkeeper's kit of the same collection, sold with it, as the two pictures above;
    /// without one he plays in the team's.
    #[serde(default)]
    pub keeper: Option<String>,
    #[serde(default)]
    pub keeper_worn: Option<String>,
}

/// One of the pictures of a good.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Shelf,
    Worn,
    Keeper,
    KeeperWorn,
}

impl Good {
    fn file(&self, look: Look) -> Option<&String> {
        match look {
            Look::Shelf => Some(&self.picture),
            Look::Worn => self.worn.as_ref().or(Some(&self.picture)),
            Look::Keeper => self.keeper.as_ref(),
            Look::KeeperWorn => self.keeper_worn.as_ref().or(self.keeper.as_ref()),
        }
    }
}

/// Goods sold together for less.
#[derive(Clone, Debug, Deserialize)]
pub struct Bundle {
    pub name: String,
    pub goods: Vec<String>,
    pub cents: u32,
}

#[derive(Debug, Default, Deserialize)]
pub struct Catalog {
    /// The names of the clubs, by folder.
    #[serde(default)]
    pub clubs: BTreeMap<String, String>,
    #[serde(default)]
    pub goods: Vec<Good>,
    #[serde(default)]
    pub bundles: Vec<Bundle>,
}

impl Catalog {
    pub fn good(&self, id: &str) -> Option<&Good> {
        self.goods.iter().find(|g| g.id == id)
    }

    /// The crests or the kits of a club, in the catalog's order.
    pub fn of<'a>(&'a self, kind: Kind, club: &'a str) -> impl Iterator<Item = &'a Good> {
        self.goods.iter().filter(move |g| g.kind == kind && g.club == club)
    }

    /// What is sold together in a page: the crests or the kits of each club.
    pub fn groups(&self) -> Vec<(Kind, String)> {
        let mut groups: Vec<(Kind, String)> = Vec::new();
        for g in &self.goods {
            if !groups.iter().any(|(kind, club)| *kind == g.kind && *club == g.club) {
                groups.push((g.kind, g.club.clone()));
            }
        }
        groups
    }

    pub fn club_name<'a>(&'a self, club: &'a str) -> &'a str {
        self.clubs.get(club).map_or(club, String::as_str)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Purchases {
    /// The goods bought and when (epoch milliseconds).
    bought: BTreeMap<String, i64>,
    /// The bought crest and the bought third kit each club uses.
    crests: BTreeMap<String, String>,
    kits: BTreeMap<String, String>,
}

pub struct Store {
    dir: PathBuf,
    catalog: Arc<Catalog>,
    purchases: Purchases,
    /// The pictures already handed to egui, and whether they could be read.
    pictures: HashSet<String>,
    missing: HashSet<String>,
}

impl Store {
    pub fn open(dir: PathBuf) -> Self {
        fn read<T: Default + serde::de::DeserializeOwned>(path: PathBuf) -> T {
            let Ok(text) = std::fs::read_to_string(&path) else { return T::default() };
            serde_json::from_str(&text).unwrap_or_else(|e| {
                log::error!("{}: {e}", path.display());
                T::default()
            })
        }
        let catalog = Arc::new(read(dir.join("catalog.json")));
        let purchases = read(dir.join("purchases.json"));
        Store { dir, catalog, purchases, pictures: HashSet::new(), missing: HashSet::new() }
    }

    pub fn catalog(&self) -> Arc<Catalog> {
        self.catalog.clone()
    }

    /// When a good was bought (epoch milliseconds).
    pub fn bought(&self, id: &str) -> Option<i64> {
        self.purchases.bought.get(id).copied()
    }

    pub fn owns_any(&self, kind: Kind, club: &str) -> bool {
        self.catalog.of(kind, club).any(|g| self.bought(&g.id).is_some())
    }

    pub fn buy(&mut self, ids: &[String], now: i64) {
        for id in ids {
            if self.catalog.good(id).is_some() {
                self.purchases.bought.entry(id.clone()).or_insert(now);
            }
        }
        self.save();
    }

    /// The bought good a club uses; `None` with the season's own.
    pub fn in_use(&self, kind: Kind, club: &str) -> Option<&str> {
        let used = match kind {
            Kind::Crest => &self.purchases.crests,
            Kind::Kit => &self.purchases.kits,
        };
        let id = used.get(club)?;
        // the catalog may no longer have it
        (self.bought(id).is_some() && self.catalog.good(id).is_some()).then_some(id.as_str())
    }

    /// Uses a bought good, or, with `None`, the season's own again.
    pub fn put_in_use(&mut self, kind: Kind, club: &str, id: Option<&str>) {
        let known = id.is_none_or(|id| self.bought(id).is_some() && self.catalog.of(kind, club).any(|g| g.id == id));
        if !known {
            return;
        }
        let used = match kind {
            Kind::Crest => &mut self.purchases.crests,
            Kind::Kit => &mut self.purchases.kits,
        };
        match id {
            Some(id) => used.insert(club.to_owned(), id.to_owned()),
            None => used.remove(club),
        };
        self.save();
    }

    fn save(&self) {
        let written = serde_json::to_vec_pretty(&self.purchases).map_err(|e| e.to_string()).and_then(|bytes| {
            std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
            // written aside first, so that a crash never leaves half a file
            let (path, aside) = (self.dir.join("purchases.json"), self.dir.join("purchases.json.new"));
            std::fs::write(&aside, bytes).and_then(|()| std::fs::rename(&aside, &path)).map_err(|e| e.to_string())
        });
        if let Err(e) = written {
            log::error!("the purchases were not saved: {e}");
        }
    }

    /// A good's picture as an egui URI, registered on first use; `None` when it has none.
    pub fn picture(&mut self, ctx: &egui::Context, id: &str, look: Look) -> Option<String> {
        let file = self.catalog.good(id)?.file(look)?;
        let uri = format!("bytes://store/{file}");
        if self.pictures.contains(&uri) {
            return Some(uri);
        }
        if self.missing.contains(&uri) {
            return None;
        }
        match std::fs::read(self.dir.join(file)) {
            Ok(bytes) => {
                ctx.include_bytes(uri.clone(), bytes);
                self.pictures.insert(uri.clone());
                Some(uri)
            }
            Err(e) => {
                log::error!("store picture {file}: {e}");
                self.missing.insert(uri);
                None
            }
        }
    }
}

/// The store of this computer.
pub fn with<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| Mutex::new(Store::open(crate::game_files::data_dir().join("store"))));
    f(&mut STORE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The bought crest a club uses, as an egui URI.
pub fn crest(ctx: &egui::Context, club: &str) -> Option<String> {
    used(ctx, Kind::Crest, club, Look::Shelf)
}

/// The bought kit that takes the place of a club's third, as an egui URI.
pub fn third_kit(ctx: &egui::Context, club: &str) -> Option<String> {
    used(ctx, Kind::Kit, club, Look::Worn)
}

/// The goalkeeper's kit when the club plays in the bought one: the team's when it has none.
pub fn keeper_kit(ctx: &egui::Context, club: &str) -> Option<String> {
    used(ctx, Kind::Kit, club, Look::KeeperWorn).or_else(|| third_kit(ctx, club))
}

fn used(ctx: &egui::Context, kind: Kind, club: &str, look: Look) -> Option<String> {
    with(|store| {
        let id = store.in_use(kind, club)?.to_owned();
        store.picture(ctx, &id, look)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = r#"{
        "clubs": { "bra/vila-exemplo": "Vila Exemplo" },
        "goods": [
            { "id": "old-crest", "kind": "crest", "club": "bra/vila-exemplo", "name": "1910", "cents": 100, "picture": "a.png" },
            { "id": "old-kit", "kind": "kit", "club": "bra/vila-exemplo", "name": "1950", "cents": 100, "picture": "b.png", "worn": "b-small.png" },
            { "id": "older-kit", "kind": "kit", "club": "bra/vila-exemplo", "name": "1930", "cents": 100, "picture": "c.png", "keeper": "c-keeper.png" }
        ],
        "bundles": [{ "name": "Tudo", "goods": ["old-crest", "old-kit"], "cents": 150 }]
    }"#;
    const CLUB: &str = "bra/vila-exemplo";

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("catalog.json"), CATALOG).unwrap();
        let store = Store::open(dir.path().to_owned());
        (dir, store)
    }

    #[test]
    fn what_was_bought_and_what_is_in_use_are_kept() {
        let (dir, mut store) = store();
        assert!(!store.owns_any(Kind::Kit, CLUB));
        store.buy(&["old-kit".to_owned(), "not-there".to_owned()], 5);
        store.put_in_use(Kind::Kit, CLUB, Some("old-kit"));
        let again = Store::open(dir.path().to_owned());
        assert_eq!(again.bought("old-kit"), Some(5));
        assert_eq!(again.bought("not-there"), None);
        assert_eq!(again.in_use(Kind::Kit, CLUB), Some("old-kit"));
        assert!(!again.owns_any(Kind::Crest, CLUB));
    }

    #[test]
    fn only_what_was_bought_and_of_the_club_is_used() {
        let (_dir, mut store) = store();
        store.put_in_use(Kind::Crest, CLUB, Some("old-crest"));
        assert_eq!(store.in_use(Kind::Crest, CLUB), None);
        store.buy(&["old-crest".to_owned()], 1);
        store.put_in_use(Kind::Kit, CLUB, Some("old-crest"));
        store.put_in_use(Kind::Crest, "bra/outro", Some("old-crest"));
        assert_eq!(store.in_use(Kind::Kit, CLUB), None);
        assert_eq!(store.in_use(Kind::Crest, "bra/outro"), None);
        store.put_in_use(Kind::Crest, CLUB, Some("old-crest"));
        assert_eq!(store.in_use(Kind::Crest, CLUB), Some("old-crest"));
        store.put_in_use(Kind::Crest, CLUB, None);
        assert_eq!(store.in_use(Kind::Crest, CLUB), None);
    }

    #[test]
    fn a_kit_comes_with_the_goalkeepers_when_there_is_one() {
        let (_dir, store) = store();
        let file = |id: &str, look| store.catalog.good(id).unwrap().file(look).map(String::as_str);
        assert_eq!(file("old-kit", Look::Worn), Some("b-small.png"));
        assert_eq!(file("old-kit", Look::KeeperWorn), None);
        assert_eq!(file("older-kit", Look::Worn), Some("c.png"));
        assert_eq!(file("older-kit", Look::KeeperWorn), Some("c-keeper.png"));
    }

    #[test]
    fn without_a_catalog_the_store_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned());
        assert!(store.catalog().groups().is_empty());
    }
}
