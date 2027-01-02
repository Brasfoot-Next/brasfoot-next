//! The installed game, read-only: crests, icons and the lists inside its jar, plus the data
//! packs (`patches`) the clubs of a new career come from. Nothing here writes to the game folder.

use std::collections::HashMap;
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use neofoot_model::names::NameLists;

use crate::patches::Library;

pub struct GameFiles {
    pub dir: PathBuf,
    jar: Option<PathBuf>,
    zip: Mutex<Option<zip::ZipArchive<std::fs::File>>>,
    /// Pictures of the jar already handed to egui, by path inside the jar.
    loaded: Mutex<HashMap<String, bool>>,
    crests: Mutex<HashMap<String, Option<PathBuf>>>,
    /// The data sources; detached until the app attaches the real ones (`with_patches`).
    pub patches: Library,
}

impl GameFiles {
    /// In-memory or empty files, for testing or WASM.
    pub fn empty() -> Self {
        GameFiles {
            dir: PathBuf::new(),
            jar: None,
            zip: Mutex::new(None),
            loaded: Mutex::new(HashMap::new()),
            crests: Mutex::new(HashMap::new()),
            patches: Library::detached(),
        }
    }

    pub fn with_patches(mut self, patches: Library) -> Self {
        self.patches = patches;
        self
    }

    /// `NEOFOOT_GAME_DIR` / `BRASFOOT_GAME_DIR`, or the default install folder.
    pub fn locate() -> Self {
        let dir = std::env::var_os("NEOFOOT_GAME_DIR")
            .or_else(|| std::env::var_os("BRASFOOT_GAME_DIR"))
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".local/share/brasfoot"));
        Self::locate_at(&dir)
    }

    pub fn locate_at(dir: &Path) -> Self {
        let dir = dir.to_path_buf();
        let jar = std::fs::read_dir(&dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "jar"))
            .max_by_key(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains("mod")));
        let zip = jar.as_ref().and_then(|j| std::fs::File::open(j).ok()).and_then(|f| zip::ZipArchive::new(f).ok());
        GameFiles { dir, jar, zip: Mutex::new(zip), loaded: Mutex::new(HashMap::new()), crests: Mutex::new(HashMap::new()), patches: Library::detached() }
    }

    /// The original saves (`sav/*.s22`), newest first.
    pub fn saves(&self) -> Vec<PathBuf> {
        let mut saves: Vec<PathBuf> = std::fs::read_dir(self.dir.join("sav"))
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "s22"))
            .collect();
        saves.sort_by_key(|p| std::cmp::Reverse(std::fs::metadata(p).and_then(|m| m.modified()).ok()));
        saves
    }

    /// A club's crest as an image URI: a club of a data pack (`bra/vila-exemplo`) from the packs,
    /// a team file's from `escudos/<team file>.png`.
    pub fn crest(&self, ctx: &eframe::egui::Context, file_ref: &str) -> Option<String> {
        #[cfg(feature = "store")]
        if let Some(bought) = crate::store::crest(ctx, file_ref) {
            return Some(bought);
        }
        self.season_crest(ctx, file_ref)
    }

    /// `crest` without the ones bought in the store.
    pub fn season_crest(&self, ctx: &eframe::egui::Context, file_ref: &str) -> Option<String> {
        if file_ref.contains('/') {
            let crest = self.patches.picture(ctx, &format!("clubs/{file_ref}/crest.png"));
            if crest.is_none() {
                self.patches.crest_missing();
            }
            return crest;
        }
        // asked every frame for every club on screen: the disk is checked once per crest
        let mut known = self.crests.lock().ok()?;
        known
            .entry(file_ref.to_owned())
            .or_insert_with(|| {
                let path = self.dir.join("escudos").join(format!("{file_ref}.png"));
                path.exists().then_some(path)
            })
            .clone()
            .map(|p| format!("file://{}", p.display()))
    }

    /// A club's kit (0 to 2) as an image URI: only the clubs of the data packs have them, and not
    /// all have the three.
    pub fn kit(&self, ctx: &eframe::egui::Context, file_ref: &str, kit: usize) -> Option<String> {
        let name = neofoot_datapack::format::KITS.get(kit)?;
        file_ref.contains('/').then(|| self.patches.picture(ctx, &format!("clubs/{file_ref}/{name}"))).flatten()
    }

    /// Whether a trophy's picture exists (`aq.w`): in the data packs (see
    /// `neofoot_datapack::trophies`) or in the game folder.
    pub fn has_trophy(&self, name: &str) -> bool {
        neofoot_datapack::trophies::pack_path(name).is_some_and(|p| self.patches.has(&p)) || self.trophy_on_disk(name).is_some()
    }

    /// A trophy's picture (`aq.x`) as an image URI, from the data packs or the game folder.
    pub fn trophy(&self, ctx: &eframe::egui::Context, name: &str) -> Option<String> {
        if let Some(uri) = neofoot_datapack::trophies::pack_path(name).and_then(|p| self.patches.picture(ctx, &p)) {
            return Some(uri);
        }
        self.trophy_on_disk(name).map(|p| format!("file://{}", p.display()))
    }

    /// `trofeus/<name>.png`, checked on disk once per name.
    fn trophy_on_disk(&self, name: &str) -> Option<PathBuf> {
        if name.is_empty() {
            return None;
        }
        let mut known = self.crests.lock().ok()?;
        known
            .entry(format!("trofeus/{name}"))
            .or_insert_with(|| {
                let path = self.dir.join("trofeus").join(format!("{name}.png"));
                path.exists().then_some(path)
            })
            .clone()
    }

    /// The data packs' drawing of a club's stadium as an image URI, for the clubs that have one.
    pub fn own_stadium(&self, ctx: &eframe::egui::Context, file_ref: &str) -> Option<String> {
        file_ref.contains('/').then(|| self.patches.picture(ctx, &format!("clubs/{file_ref}/{}", neofoot_datapack::format::STADIUM))).flatten()
    }

    /// The drawing of a club's stadium as an image URI: the data packs' one, or the same for every
    /// club without it.
    pub fn stadium(&self, ctx: &eframe::egui::Context, file_ref: &str) -> String {
        self.own_stadium(ctx, file_ref).unwrap_or_else(|| {
            const URI: &str = "bytes://stadium.png";
            // registered on first use, as the jar's
            if let Ok(mut loaded) = self.loaded.lock() {
                loaded.entry(URI.to_owned()).or_insert_with(|| {
                    ctx.include_bytes(URI, &include_bytes!("../assets/stadium.png")[..]);
                    true
                });
            }
            URI.to_owned()
        })
    }

    /// A file inside the game's jar, or, without the game (the web build, a desktop without
    /// it installed), inside the copy of its pictures and lists the app carries (`bundled`).
    pub fn jar_bytes(&self, path: &str) -> Option<Vec<u8>> {
        let from_jar = self.zip.lock().ok().and_then(|mut zip| read_entry(zip.as_mut()?, path));
        from_jar.or_else(|| read_entry(&mut *bundled().lock().ok()?, path))
    }

    /// An image of the jar (`aicons/icon02.png`) as an egui URI, registered on first use.
    pub fn jar_image(&self, ctx: &eframe::egui::Context, path: &str) -> Option<String> {
        let uri = format!("bytes://jar/{path}");
        let mut loaded = self.loaded.lock().ok()?;
        let ok = *loaded.entry(path.to_owned()).or_insert_with(|| match self.jar_bytes(path) {
            Some(bytes) => {
                ctx.include_bytes(uri.clone(), bytes);
                true
            }
            None => false,
        });
        ok.then_some(uri)
    }

    /// The name lists of every country, from the jar, or from the bundled copy without it.
    pub fn name_lists(&self) -> NameLists {
        let from_jar = self
            .jar
            .as_ref()
            .and_then(|jar| std::fs::File::open(jar).ok())
            .and_then(|file| zip::ZipArchive::new(file).ok())
            .map(|mut zip| name_files(&mut zip))
            .filter(|files| !files.is_empty());
        let files = from_jar.or_else(|| bundled().lock().ok().map(|mut zip| name_files(&mut zip))).unwrap_or_default();
        NameLists::from_files(files)
    }
}

/// `assets/game.zip`: the flags, the icons the screens use and the name lists of the game's jar,
/// built by `tools/bundle/build.py`.
fn bundled() -> &'static Mutex<zip::ZipArchive<Cursor<&'static [u8]>>> {
    static BUNDLED: OnceLock<Mutex<zip::ZipArchive<Cursor<&'static [u8]>>>> = OnceLock::new();
    BUNDLED.get_or_init(|| {
        let zip = zip::ZipArchive::new(Cursor::new(&include_bytes!("../assets/game.zip")[..])).expect("assets/game.zip is a zip");
        Mutex::new(zip)
    })
}

fn read_entry<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, path: &str) -> Option<Vec<u8>> {
    let mut entry = zip.by_name(path).ok()?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The `arquivos/names` and `arquivos/surnames` lists of an archive.
fn name_files<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> HashMap<String, String> {
    let mut files = HashMap::new();
    for i in 0..zip.len() {
        let Ok(mut entry) = zip.by_index(i) else { continue };
        let name = entry.name().to_owned();
        if (name.starts_with("arquivos/names/") || name.starts_with("arquivos/surnames/")) && name.ends_with(".txt") {
            // UTF-8 with bad bytes replaced, as the game reads them (CRN.txt is ISO-8859-1)
            let mut bytes = Vec::new();
            if entry.read_to_end(&mut bytes).is_ok() {
                files.insert(name, String::from_utf8_lossy(&bytes).into_owned());
            }
        }
    }
    files
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// Where this app keeps its own saves (`.bfn`).
/// Falls back to the legacy `brasfoot-next` folder when it already exists and `neofoot` does not,
/// so existing players keep their careers and patches untouched.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"));
    let neofoot = base.join("neofoot");
    let legacy = base.join("brasfoot-next");
    if !neofoot.exists() && legacy.exists() {
        legacy
    } else {
        neofoot
    }
}

pub fn file_stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_game_the_bundled_copy_answers() {
        let files = GameFiles::empty();
        assert!(files.jar_bytes("aflags/29.png").is_some_and(|b| b.starts_with(b"\x89PNG")));
        assert!(files.jar_bytes("aicons/bolaouro.png").is_some());
        assert!(files.jar_bytes("aicons/not-there.png").is_none());
        let mut names = files.name_lists();
        assert!(names.list(29, "BRA", false).len() > 100);
        assert!(names.list(29, "BRA", true).len() > 100);
    }
}
