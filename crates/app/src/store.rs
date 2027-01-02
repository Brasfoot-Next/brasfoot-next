//! Not in the original: the store of old crests and kits, what was bought there and what is in
//! use. Only in the builds made with the `store` feature, off by default: neither the button nor
//! the window exist in the released game. No payment is taken yet (`screens::store`).
//!
//! The goods are not part of the game: they come from `store/catalog.json` in the data folder,
//! with their pictures beside it. What was bought is kept in `store/purchases.json`, for every
//! career, and only changes pictures: nothing in a save depends on it.
//!
//! Only on the desktop for now ([`AVAILABLE`]): the browser has no data folder.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::notices::{self, Notice, Text};

/// Whether this build can keep a store: the web build has the feature's code, not its files.
pub const AVAILABLE: bool = cfg!(not(target_arch = "wasm32"));

/// The files of the store's folder; `None` for one that is not there.
#[cfg(not(target_arch = "wasm32"))]
mod disk {
    use std::io::{ErrorKind, Result};
    use std::path::Path;

    pub fn read(path: &Path) -> Result<Option<Vec<u8>>> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Written aside first, so that a crash never leaves half a file.
    pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let aside = path.with_extension("json.new");
        std::fs::write(&aside, bytes)?;
        std::fs::rename(&aside, path)
    }

    /// Keeps a file that cannot be understood under another name, never over an older one.
    pub fn set_aside(path: &Path) -> Result<()> {
        let free = (1..).map(|n| path.with_extension(format!("broken-{n}.json"))).find(|p| !p.exists()).expect("a free name");
        std::fs::rename(path, free)
    }
}

#[cfg(target_arch = "wasm32")]
mod disk {
    use std::io::{ErrorKind, Result};
    use std::path::Path;

    pub fn read(_: &Path) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }

    pub fn write(_: &Path, _: &[u8]) -> Result<()> {
        Err(ErrorKind::Unsupported.into())
    }

    pub fn set_aside(_: &Path) -> Result<()> {
        Err(ErrorKind::Unsupported.into())
    }
}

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
    /// without one he plays in another of the season's.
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
    /// The place of each good, by its id.
    #[serde(skip)]
    places: HashMap<String, usize>,
}

impl Catalog {
    fn indexed(mut self) -> Self {
        self.places = self.goods.iter().enumerate().map(|(i, g)| (g.id.clone(), i)).collect();
        self
    }

    pub fn good(&self, id: &str) -> Option<&Good> {
        self.goods.get(*self.places.get(id)?)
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

/// What goes in the cart at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Good(String),
    /// By its place in the catalog.
    Bundle(usize),
}

impl Item {
    pub fn cents(&self, catalog: &Catalog) -> u32 {
        match self {
            Item::Good(id) => catalog.good(id).map_or(0, |g| g.cents),
            Item::Bundle(i) => catalog.bundles.get(*i).map_or(0, |b| b.cents),
        }
    }

    pub fn goods<'a>(&self, catalog: &'a Catalog) -> Vec<&'a Good> {
        match self {
            Item::Good(id) => catalog.good(id).into_iter().collect(),
            Item::Bundle(i) => catalog.bundles.get(*i).into_iter().flat_map(|b| &b.goods).filter_map(|id| catalog.good(id)).collect(),
        }
    }
}

/// What is to be paid together, of any club, in the order it was put in. Kept until it is paid
/// or the game is closed.
#[derive(Clone, Debug, Default)]
pub struct Cart {
    pub items: Vec<Item>,
}

impl Cart {
    /// Whether a bundle of the cart brings the good: it is not to be charged again.
    pub fn bundled(&self, catalog: &Catalog, id: &str) -> bool {
        self.items.iter().any(|item| matches!(item, Item::Bundle(i) if catalog.bundles.get(*i).is_some_and(|b| b.goods.iter().any(|g| g == id))))
    }

    /// Puts an item in, or takes it out.
    fn toggle(&mut self, catalog: &Catalog, item: Item) {
        if let Some(at) = self.items.iter().position(|i| *i == item) {
            self.items.remove(at);
            return;
        }
        if matches!(&item, Item::Good(id) if self.bundled(catalog, id)) {
            return;
        }
        self.items.push(item);
        // the goods a bundle brings leave, now that it does
        let bundles = Cart { items: self.items.iter().filter(|i| matches!(i, Item::Bundle(_))).cloned().collect() };
        self.items.retain(|i| !matches!(i, Item::Good(id) if bundles.bundled(catalog, id)));
    }

    pub fn cents(&self, catalog: &Catalog) -> u32 {
        self.items.iter().map(|i| i.cents(catalog)).sum()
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
    cart: Cart,
    /// The purchases could not be read nor set aside: writing would lose them.
    locked: bool,
    /// The pictures already handed to egui, and whether they could be read.
    pictures: HashSet<String>,
    missing: HashSet<String>,
}

impl Store {
    pub fn open(dir: PathBuf) -> Self {
        let catalog = match disk::read(&dir.join("catalog.json")).map_err(|e| e.to_string()).and_then(|b| b.map_or(Ok(Catalog::default()), |b| serde_json::from_slice(&b).map_err(|e| e.to_string()))) {
            Ok(catalog) => catalog,
            Err(e) => {
                warn("store-catalog-unreadable", &e);
                Catalog::default()
            }
        };
        let path = dir.join("purchases.json");
        let (purchases, locked) = match disk::read(&path) {
            Ok(None) => (Purchases::default(), false),
            Ok(Some(bytes)) => match serde_json::from_slice(&bytes) {
                Ok(purchases) => (purchases, false),
                // kept under another name: what is bought from here on does not write over it
                Err(e) => {
                    warn("store-purchases-unreadable", &e.to_string());
                    (Purchases::default(), disk::set_aside(&path).is_err())
                }
            },
            Err(e) => {
                warn("store-purchases-unreadable", &e.to_string());
                (Purchases::default(), true)
            }
        };
        Store { dir, catalog: Arc::new(catalog.indexed()), purchases, cart: Cart::default(), locked, pictures: HashSet::new(), missing: HashSet::new() }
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

    fn buy(&mut self, ids: &[String], now: i64) {
        for id in ids {
            if self.catalog.good(id).is_some() {
                self.purchases.bought.entry(id.clone()).or_insert(now);
            }
        }
        self.save();
    }

    pub fn cart(&self) -> Cart {
        self.cart.clone()
    }

    /// Puts an item in the cart, or takes it out.
    pub fn toggle(&mut self, item: Item) {
        self.cart.toggle(&self.catalog, item);
    }

    /// Buys all that is in the cart, which is left empty.
    pub fn buy_cart(&mut self, now: i64) {
        let cart = std::mem::take(&mut self.cart);
        let ids: Vec<String> = cart.items.iter().flat_map(|i| i.goods(&self.catalog)).map(|g| g.id.clone()).collect();
        self.buy(&ids, now);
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
        let written = if self.locked {
            Err("purchases.json".to_owned())
        } else {
            serde_json::to_vec_pretty(&self.purchases).map_err(|e| e.to_string()).and_then(|bytes| disk::write(&self.dir.join("purchases.json"), &bytes).map_err(|e| e.to_string()))
        };
        if let Err(e) = written {
            warn("store-purchases-not-saved", &e);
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
        match disk::read(&self.dir.join(file)).and_then(|b| b.ok_or(std::io::ErrorKind::NotFound.into())) {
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

/// Tells on the screen that a file of the store failed, and why.
fn warn(key: &'static str, why: &str) {
    log::error!("{key}: {why}");
    notices::push(Notice::new(notices::Kind::Error, Text::key(key)).body(Text::Plain(why.to_owned())));
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| {
    let store = Store::open(crate::game_files::data_dir().join("store"));
    CRESTS.store(!store.purchases.crests.is_empty(), Ordering::Relaxed);
    Mutex::new(store)
});
/// Whether any club uses a bought crest: every crest of every frame asks.
static CRESTS: AtomicBool = AtomicBool::new(false);

/// The store of this computer.
pub fn with<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let answer = f(&mut store);
    CRESTS.store(!store.purchases.crests.is_empty(), Ordering::Relaxed);
    answer
}

/// The bought crest a club uses, as an egui URI.
pub fn crest(ctx: &egui::Context, club: &str) -> Option<String> {
    LazyLock::force(&STORE);
    CRESTS.load(Ordering::Relaxed).then(|| used(ctx, Kind::Crest, club, Look::Shelf)).flatten()
}

/// The bought kit that takes the place of a club's third, as an egui URI.
pub fn third_kit(ctx: &egui::Context, club: &str) -> Option<String> {
    used(ctx, Kind::Kit, club, Look::Worn)
}

/// The goalkeeper's kit sold with the bought one in use, if it has one.
pub fn keeper_kit(ctx: &egui::Context, club: &str) -> Option<String> {
    used(ctx, Kind::Kit, club, Look::KeeperWorn)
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
    fn the_cart_charges_once_what_a_bundle_brings() {
        let (_dir, mut store) = store();
        let good = |id: &str| Item::Good(id.to_owned());
        store.toggle(good("old-kit"));
        store.toggle(good("older-kit"));
        assert_eq!(store.cart().cents(&store.catalog), 200);
        store.toggle(Item::Bundle(0));
        store.toggle(good("old-crest"));
        assert_eq!(store.cart().items, [good("older-kit"), Item::Bundle(0)]);
        assert_eq!(store.cart().cents(&store.catalog), 250);
        store.toggle(good("older-kit"));
        assert_eq!(store.cart().items, [Item::Bundle(0)]);
        store.buy_cart(7);
        assert!(store.cart().items.is_empty());
        assert_eq!(["old-crest", "old-kit", "older-kit"].map(|id| store.bought(id)), [Some(7), Some(7), None]);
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
    fn purchases_that_cannot_be_read_are_not_written_over() {
        let (dir, _) = store();
        for (n, broken) in ["{ \"bought\": ", "{ \"bought\": 3 }"].into_iter().enumerate() {
            std::fs::write(dir.path().join("purchases.json"), broken).unwrap();
            let mut store = Store::open(dir.path().to_owned());
            store.buy(&["old-kit".to_owned()], 5);
            assert_eq!(std::fs::read_to_string(dir.path().join(format!("purchases.broken-{}.json", n + 1))).unwrap(), broken);
            assert_eq!(Store::open(dir.path().to_owned()).bought("old-kit"), Some(5));
        }
    }

    #[test]
    fn without_a_catalog_the_store_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned());
        assert!(store.catalog().groups().is_empty());
    }
}
