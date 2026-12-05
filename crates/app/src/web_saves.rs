//! The careers of the web build, kept in the browser's IndexedDB (`saves/<name>.bfn` in the
//! app's database). A save of a few seasons is several megabytes, past the 5 MB the browsers
//! give `localStorage`, where the first web build kept them and where a big save failed
//! without a word. The saves are read once when the page opens, so that the screens can list
//! and open them at once; a save writes the copy in memory now and IndexedDB in the background.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::patches::store::{PlatformStore, Store};

const PREFIX: &str = "saves/";
/// Where the first web build kept its saves (base64 in `localStorage`).
const LEGACY_PREFIX: &str = "bfn_save:";

thread_local! {
    /// Name (without `.bfn`) to the save's bytes.
    static SAVES: RefCell<BTreeMap<String, Vec<u8>>> = const { RefCell::new(BTreeMap::new()) };
}

/// The outcome of a write in the background, once IndexedDB answers.
pub type Outcome = Rc<RefCell<Option<Result<(), String>>>>;

fn key(stem: &str) -> String {
    format!("{PREFIX}{stem}.bfn")
}

/// Before the app starts: asks the browser to keep the site's data (no eviction when the disk is
/// short), moves the saves of `localStorage` to IndexedDB and reads every save.
pub async fn preload() {
    persist().await;
    let store = PlatformStore::open();
    migrate_local_storage(&store).await;
    for k in store.keys(PREFIX).await {
        let Some(stem) = k.strip_prefix(PREFIX).and_then(|s| s.strip_suffix(".bfn")) else { continue };
        if let Some(bytes) = store.read(&k).await {
            SAVES.with(|s| s.borrow_mut().insert(stem.to_owned(), bytes));
        }
    }
}

/// `navigator.storage.persist()`: without it the browser may clear the site's data on its own.
async fn persist() {
    let Some(window) = web_sys::window() else { return };
    let Ok(storage) = window.navigator().storage().persist() else { return };
    let _ = wasm_bindgen_futures::JsFuture::from(storage).await;
}

async fn migrate_local_storage(store: &PlatformStore) {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok()).flatten() else { return };
    let Ok(len) = storage.length() else { return };
    let keys: Vec<String> = (0..len).filter_map(|i| storage.key(i).ok().flatten()).filter(|k| k.starts_with(LEGACY_PREFIX)).collect();
    for k in keys {
        let stem = &k[LEGACY_PREFIX.len()..];
        let Some(bytes) = storage.get_item(&k).ok().flatten().and_then(|b64| b64_decode(&b64)) else { continue };
        if store.write(&key(stem), bytes).await.is_ok() {
            let _ = storage.remove_item(&k);
        }
    }
}

/// The names of the saves and their bytes, to read the headers.
pub fn with_all<R>(f: impl FnOnce(&BTreeMap<String, Vec<u8>>) -> R) -> R {
    SAVES.with(|s| f(&s.borrow()))
}

pub fn exists(stem: &str) -> bool {
    SAVES.with(|s| s.borrow().contains_key(stem))
}

pub fn read(stem: &str) -> Option<Vec<u8>> {
    SAVES.with(|s| s.borrow().get(stem).cloned())
}

/// Keeps the save in memory now and writes it to IndexedDB in the background; `outcome` gets
/// the answer.
pub fn write(stem: &str, bytes: Vec<u8>, outcome: Outcome) {
    SAVES.with(|s| s.borrow_mut().insert(stem.to_owned(), bytes.clone()));
    let key = key(stem);
    wasm_bindgen_futures::spawn_local(async move {
        let result = PlatformStore::open().write(&key, bytes).await;
        if let Err(e) = &result {
            log::warn!("save to IndexedDB failed: {e}");
        }
        *outcome.borrow_mut() = Some(result);
    });
}

fn b64_decode(input: &str) -> Option<Vec<u8>> {
    let mut table = [255u8; 256];
    for (i, &c) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().enumerate() {
        table[c as usize] = i as u8;
    }
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let (mut buf, mut bits) = (0u32, 0);
    for &b in input.trim_end_matches('=').as_bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        let val = table[b as usize];
        if val == 255 {
            return None;
        }
        buf = (buf << 6) | val as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}
