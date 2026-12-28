//! Not in the original: how the game's screens are arranged, chosen in the preferences. The
//! modern layout is the default and the classic one stays as a choice. It is the player's taste and not
//! part of the career, so it is kept on this computer (`<data dir>/layout.json` on the desktop,
//! `localStorage` in the browser) and not in the save.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    Classic,
    #[default]
    Modern,
}

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    layout: Layout,
}

/// The layout in use, read from the disk once.
static CURRENT: Mutex<Option<Layout>> = Mutex::new(None);

#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "brasfoot-next-layout";

#[cfg(not(target_arch = "wasm32"))]
fn path() -> std::path::PathBuf {
    crate::game_files::data_dir().join("layout.json")
}

/// The layout the player chose.
pub fn current() -> Layout {
    let Ok(mut current) = CURRENT.lock() else { return Layout::default() };
    *current.get_or_insert_with(load)
}

/// Changes the layout at once and keeps the choice for the next time.
pub fn set(layout: Layout) {
    if let Ok(mut current) = CURRENT.lock() {
        *current = Some(layout);
    }
    save(layout);
}

/// The stored choice; a file that cannot be read, or a layout this version does not know, is the modern.
fn parse(text: &str) -> Layout {
    serde_json::from_str::<Stored>(text).unwrap_or_default().layout
}

fn load() -> Layout {
    // development: BF_LAYOUT=classic|modern fixes the layout the game starts with
    match std::env::var("BF_LAYOUT").as_deref() {
        Ok("classic") => return Layout::Classic,
        Ok("modern") => return Layout::Modern,
        _ => {}
    }
    // tests and screenshots: nothing remembered, nothing written
    if cfg!(test) || std::env::var_os("BF_SCREENSHOT").is_some() {
        return Layout::default();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let text = std::fs::read_to_string(path()).ok();
    #[cfg(target_arch = "wasm32")]
    let text = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(STORAGE_KEY).ok().flatten());
    text.map(|t| parse(&t)).unwrap_or_default()
}

fn save(layout: Layout) {
    if cfg!(test) || std::env::var_os("BF_SCREENSHOT").is_some() {
        return;
    }
    let Ok(text) = serde_json::to_string(&Stored { layout }) else { return };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, text);
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(STORAGE_KEY, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stored_choice_comes_back() {
        for layout in [Layout::Classic, Layout::Modern] {
            let text = serde_json::to_string(&Stored { layout }).unwrap();
            assert_eq!(parse(&text), layout);
        }
    }

    #[test]
    fn anything_unreadable_is_the_modern_layout() {
        for text in ["", "{}", "not json", r#"{"layout":"from-the-future"}"#] {
            assert_eq!(parse(text), Layout::Modern);
        }
    }

    #[test]
    fn choosing_a_layout_changes_it_at_once() {
        set(Layout::Modern);
        assert_eq!(current(), Layout::Modern);
        set(Layout::Classic);
        assert_eq!(current(), Layout::Classic);
    }
}
