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

/// Where the match on the round's screen shows its score.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MatchScore {
    /// Over the pitch, with the clubs' names.
    #[default]
    Above,
    /// On the pitch's top left corner, with the crests and a round clock: the pitch is larger.
    Corner,
}

/// UI scale preference chosen in Options, persisted locally (not in the save).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UiScale {
    /// Fits the window automatically (`zoom_for`).
    #[default]
    Auto,
    P80,
    P90,
    P100,
    P110,
    P125,
    P140,
}

impl UiScale {
    pub const ALL: [UiScale; 7] = [UiScale::Auto, UiScale::P80, UiScale::P90, UiScale::P100, UiScale::P110, UiScale::P125, UiScale::P140];

    pub fn factor(self) -> Option<f32> {
        match self {
            UiScale::Auto => None,
            UiScale::P80 => Some(0.80),
            UiScale::P90 => Some(0.90),
            UiScale::P100 => Some(1.00),
            UiScale::P110 => Some(1.10),
            UiScale::P125 => Some(1.25),
            UiScale::P140 => Some(1.40),
        }
    }

    pub fn percent(self) -> Option<i32> {
        match self {
            UiScale::Auto => None,
            UiScale::P80 => Some(80),
            UiScale::P90 => Some(90),
            UiScale::P100 => Some(100),
            UiScale::P110 => Some(110),
            UiScale::P125 => Some(125),
            UiScale::P140 => Some(140),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    layout: Layout,
    #[serde(default)]
    match_score: MatchScore,
    #[serde(default)]
    ui_scale: UiScale,
}

/// The choices in use, read from the disk once.
static CURRENT: Mutex<Option<Stored>> = Mutex::new(None);

#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "brasfoot-next-layout";

#[cfg(not(target_arch = "wasm32"))]
fn path() -> std::path::PathBuf {
    crate::game_files::data_dir().join("layout.json")
}

fn choices() -> Stored {
    let Ok(mut current) = CURRENT.lock() else { return Stored::default() };
    *current.get_or_insert_with(load)
}

/// Changes a choice at once and keeps it for the next time.
fn change(edit: impl FnOnce(&mut Stored)) {
    let mut stored = choices();
    edit(&mut stored);
    if let Ok(mut current) = CURRENT.lock() {
        *current = Some(stored);
    }
    save(stored);
}

/// The layout the player chose.
pub fn current() -> Layout {
    choices().layout
}

pub fn set(layout: Layout) {
    change(|s| s.layout = layout);
}

/// Where the player wants the match's score.
pub fn match_score() -> MatchScore {
    choices().match_score
}

pub fn set_match_score(match_score: MatchScore) {
    change(|s| s.match_score = match_score);
}

/// The UI scale the player chose (`Auto` follows the window size).
pub fn ui_scale() -> UiScale {
    choices().ui_scale
}

pub fn set_ui_scale(ui_scale: UiScale) {
    change(|s| s.ui_scale = ui_scale);
}

/// The stored choice; a file that cannot be read, or a layout this version does not know, is the modern.
fn parse(text: &str) -> Stored {
    serde_json::from_str(text).unwrap_or_default()
}

fn load() -> Stored {
    // development: BF_LAYOUT=classic|modern fixes the layout the game starts with, and with it
    // BF_MATCH_SCORE=corner the place of the match's score
    let match_score = if std::env::var("BF_MATCH_SCORE").as_deref() == Ok("corner") { MatchScore::Corner } else { MatchScore::Above };
    match std::env::var("BF_LAYOUT").as_deref() {
        Ok("classic") => return Stored { layout: Layout::Classic, match_score, ui_scale: UiScale::Auto },
        Ok("modern") => return Stored { layout: Layout::Modern, match_score, ui_scale: UiScale::Auto },
        _ => {}
    }
    // tests and screenshots: nothing remembered, nothing written
    if cfg!(test) || std::env::var_os("BF_SCREENSHOT").is_some() {
        return Stored::default();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let text = std::fs::read_to_string(path()).ok();
    #[cfg(target_arch = "wasm32")]
    let text = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(STORAGE_KEY).ok().flatten());
    text.map(|t| parse(&t)).unwrap_or_default()
}

fn save(stored: Stored) {
    if cfg!(test) || std::env::var_os("BF_SCREENSHOT").is_some() {
        return;
    }
    let Ok(text) = serde_json::to_string(&stored) else { return };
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
            for match_score in [MatchScore::Above, MatchScore::Corner] {
                for ui_scale in UiScale::ALL {
                    let stored = Stored { layout, match_score, ui_scale };
                    assert_eq!(parse(&serde_json::to_string(&stored).unwrap()), stored);
                }
            }
        }
    }

    #[test]
    fn anything_unreadable_is_the_modern_layout() {
        for text in ["", "{}", "not json", r#"{"layout":"from-the-future"}"#] {
            assert_eq!(parse(text), Stored::default());
        }
    }

    #[test]
    fn a_file_without_the_match_score_keeps_its_layout() {
        assert_eq!(parse(r#"{"layout":"modern"}"#), Stored { layout: Layout::Modern, match_score: MatchScore::Above, ui_scale: UiScale::Auto });
    }

    #[test]
    fn choosing_a_layout_changes_it_at_once() {
        set(Layout::Modern);
        assert_eq!(current(), Layout::Modern);
        set(Layout::Classic);
        assert_eq!(current(), Layout::Classic);
    }
}
