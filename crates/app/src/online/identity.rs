//! Who the player is online: a secret key made once on this computer (or browser) and the name
//! he shows in the rooms. No account: the key is what gives a player his club back when he
//! comes back to a room.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialAccount {
    pub id: String,
    pub handle: String,
    /// `"discord"`
    pub provider: String,
    pub token: String,
    #[serde(default)]
    pub avatar_url: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Identity {
    pub key: String,
    pub name: String,
    /// The last rooms entered, newest first: code and name.
    #[serde(default)]
    pub recent: Vec<(String, String)>,
    /// Optional official account (Discord or email/password) for Official Rooms & leaderboard.
    #[serde(default)]
    pub account: Option<OfficialAccount>,
}

#[cfg(not(target_arch = "wasm32"))]
fn path() -> std::path::PathBuf {
    crate::game_files::data_dir().join("online.json")
}

#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "brasfoot-next-online";

impl Identity {
    /// The identity kept here, made the first time.
    pub fn load() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let text = std::fs::read_to_string(path()).ok();
        #[cfg(target_arch = "wasm32")]
        let text = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(STORAGE_KEY).ok().flatten());
        let mut identity: Identity = text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        if identity.key.len() < 32 {
            identity.key = random_hex(16);
            identity.save();
        }
        identity
    }

    pub fn save(&self) {
        let Ok(text) = serde_json::to_string(self) else { return };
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

    /// Remembers a room entered, for the next time.
    pub fn remember(&mut self, code: &str, title: &str) {
        self.recent.retain(|(c, _)| c != code);
        self.recent.insert(0, (code.to_owned(), title.to_owned()));
        self.recent.truncate(6);
        self.save();
    }
}

/// `bytes` random bytes in hex: the operating system's randomness on the desktop (behind the
/// standard library's hasher keys), the browser's `crypto` on the web.
pub fn random_hex(bytes: usize) -> String {
    let mut out = String::with_capacity(bytes * 2);
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::hash::{BuildHasher, Hasher};
        while out.len() < bytes * 2 {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
            out.push_str(&format!("{:016x}", h.finish()));
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let mut buffer = vec![0u8; bytes];
        let filled = web_sys::window().and_then(|w| w.crypto().ok()).is_some_and(|c| c.get_random_values_with_u8_array(&mut buffer).is_ok());
        if !filled {
            for b in &mut buffer {
                *b = (js_sys::Math::random() * 256.0) as u8;
            }
        }
        for b in buffer {
            out.push_str(&format!("{b:02x}"));
        }
    }
    out.truncate(bytes * 2);
    out
}
