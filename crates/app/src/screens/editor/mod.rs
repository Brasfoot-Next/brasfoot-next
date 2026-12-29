//! The in-app Database & Patch Editor (`EditorScreen`): create and edit clubs, squads, youth
//! players, national leagues and state leagues in the data pack format (`docs/patches.md`), both
//! on the desktop and in the browser (WebAssembly / GitHub Pages).
//!
//! Edits are written into an active local patch layer in the platform store (`DiskStore` on the
//! desktop, `IdbStore` on the web) or directly into a chosen folder on disk, so every change is
//! immediately active for a New Game and can be exported as a `.zip` pack at any time.

mod clubs;
pub mod generator;
pub mod graphics;
pub mod io;
mod leagues;
mod search;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use brasfoot_datapack::codes;
use brasfoot_datapack::database::{self, Database, Layer};
use brasfoot_datapack::format::{
    CLUB, CREST, FORMAT_VERSION, KITS, LeagueFile, Manifest, PlayerRow, Removals, SQUAD,
    SourceKind, StateLeagueFile, YOUTH,
};
#[cfg(not(target_arch = "wasm32"))]
use brasfoot_datapack::format::MANIFEST;
use brasfoot_datapack::issues::{Issue, Severity};
use brasfoot_datapack::legacy::slug;
#[cfg(not(target_arch = "wasm32"))]
use brasfoot_datapack::tree::DirTree;
use brasfoot_datapack::tree::{FileTree, MemTree};
use brasfoot_i18n::{Translator, args};
use brasfoot_model::names::NameLists;
use eframe::egui::{self, Color32, RichText, Stroke, vec2};

use crate::Navigation;
use crate::format;
use crate::game_files::GameFiles;
use crate::patches::{Location, OFFICIAL};
use crate::screens::controls;
use crate::screens::menu;
use crate::screens::patches::issue_text;
use crate::theme;

use self::io::UploadedFile;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Clubs,
    Leagues,
    Search,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClubFilter {
    All,
    Modified,
    MissingCrest,
    MissingKit,
    SmallSquad,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SquadTab {
    Main,
    Youth,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LeagueKindTab {
    National,
    State,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LeagueFilter {
    All,
    Playable,
    Configured,
    NeedsTeams,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ImageSlot {
    Crest,
    Kit1,
    Kit2,
    Kit3,
}

impl ImageSlot {
    pub fn file_name(self) -> &'static str {
        match self {
            ImageSlot::Crest => CREST,
            ImageSlot::Kit1 => KITS[0],
            ImageSlot::Kit2 => KITS[1],
            ImageSlot::Kit3 => KITS[2],
        }
    }
}

#[derive(Default)]
pub struct ClubForm {
    pub id: String,
    pub is_new: bool,
    pub slug_input: String,
    pub name: String,
    pub country: String,
    pub state: String,
    pub level: i32,
    pub reputation: i32,
    pub color1: String,
    pub color2: String,
    pub stadium_name: String,
    pub stadium_capacity: i32,
    pub coach_name: String,
    pub coach_country: String,
    pub rivals: Vec<String>,
    pub rival_search: String,
    pub crest_pattern: usize,
}

pub struct PlayerModal {
    pub club_id: String,
    pub youth: bool,
    pub index: Option<usize>,
    pub keep_adding: bool,
    pub row: PlayerRow,
    pub error: Option<String>,
}

pub struct TransferModal {
    pub from_club: String,
    pub youth: bool,
    pub player_index: usize,
    pub player_name: String,
    pub search: String,
    pub target_club: Option<String>,
}

struct PatchModal {
    is_new: bool,
    name: String,
    id: String,
    version: String,
    description: String,
    is_base: bool,
}

struct ImageUploadModal {
    club_id: String,
    slot: ImageSlot,
    path_input: String,
}

pub struct EditorScreen {
    pub tab: Tab,
    initialized: bool,
    /// Where edits are written: a `Location::Local` in the store, or a `Location::Folder` on disk.
    active_location: Location,
    pub manifest: Manifest,
    pub patch_tree: MemTree,
    /// Optional folder on disk when editing a local directory directly on desktop.
    folder_target: Option<PathBuf>,
    /// The composed database (base layers + active patch layer on top).
    pub composed: Database,
    pub issues: Vec<Issue>,
    show_issues: bool,
    /// Generation counter to invalidate cached egui image URIs on edit.
    art_generation: u64,

    // Clubs tab state
    pub club_search: String,
    pub club_country_filter: String,
    pub club_state_filter: String,
    pub club_filter: ClubFilter,
    pub selected_club: Option<String>,
    pub club_form: ClubForm,
    pub squad_tab: SquadTab,
    pub selected_player: Option<usize>,

    // Leagues tab state
    pub league_kind_tab: LeagueKindTab,
    pub league_search: String,
    pub league_filter: LeagueFilter,
    pub selected_league_country: String,
    pub league_form: LeagueFile,
    pub selected_state_league: String,
    pub state_league_form: StateLeagueFile,

    // Global player search tab state
    pub player_search_query: String,
    pub player_search_pos: String,
    pub player_search_country: String,
    pub player_search_min_pot: i32,
    pub player_search_stars_only: bool,
    pub player_search_wc_only: bool,
    pub player_search_duplicates_only: bool,

    // Modals & async uploads
    pub player_modal: Option<PlayerModal>,
    pub transfer_modal: Option<TransferModal>,
    patch_modal: Option<PatchModal>,
    image_modal: Option<ImageUploadModal>,
    pending_image: UploadedFile,
    pending_zip: UploadedFile,
    pending_image_target: Option<(String, ImageSlot)>,
    #[cfg(not(target_arch = "wasm32"))]
    zip_or_folder_input: String,
    #[cfg(not(target_arch = "wasm32"))]
    show_io_bar: bool,

    pub status_message: Option<(String, bool)>,
    pub name_lists: NameLists,
    pub rng_seed: u64,
}

impl EditorScreen {
    pub fn new(files: &GameFiles) -> Self {
        let default_id = "local/meu-patch".to_owned();
        let manifest = Manifest {
            format: FORMAT_VERSION,
            id: default_id.clone(),
            kind: SourceKind::Patch,
            name: "Meu Patch".to_owned(),
            description: None,
            version: Some("1.0".to_owned()),
            extends: Some(format!("{}/{}", OFFICIAL.0, OFFICIAL.1)),
            remove: Removals::default(),
        };
        let (composed, issues) = database::compose(&[]);
        EditorScreen {
            tab: Tab::Clubs,
            initialized: false,
            active_location: Location::Local { id: default_id },
            manifest,
            patch_tree: MemTree::default(),
            folder_target: None,
            composed,
            issues,
            show_issues: false,
            art_generation: 1,
            club_search: String::new(),
            club_country_filter: String::new(),
            club_state_filter: String::new(),
            club_filter: ClubFilter::All,
            selected_club: None,
            club_form: ClubForm {
                country: "BRA".to_owned(),
                state: "SP".to_owned(),
                level: 12,
                reputation: 2,
                color1: "#ffffff".to_owned(),
                color2: "#1e3a8a".to_owned(),
                stadium_capacity: 20000,
                coach_country: "BRA".to_owned(),
                ..Default::default()
            },
            squad_tab: SquadTab::Main,
            selected_player: None,
            league_kind_tab: LeagueKindTab::National,
            league_search: String::new(),
            league_filter: LeagueFilter::All,
            selected_league_country: "BRA".to_owned(),
            league_form: LeagueFile { country: "BRA".to_owned(), divisions: Vec::new() },
            selected_state_league: "SP".to_owned(),
            state_league_form: StateLeagueFile { state: "SP".to_owned(), divisions: Vec::new() },
            player_search_query: String::new(),
            player_search_pos: String::new(),
            player_search_country: String::new(),
            player_search_min_pot: 0,
            player_search_stars_only: false,
            player_search_wc_only: false,
            player_search_duplicates_only: false,
            player_modal: None,
            transfer_modal: None,
            patch_modal: None,
            image_modal: None,
            pending_image: Arc::new(Mutex::new(None)),
            pending_zip: Arc::new(Mutex::new(None)),
            pending_image_target: None,
            #[cfg(not(target_arch = "wasm32"))]
            zip_or_folder_input: String::new(),
            #[cfg(not(target_arch = "wasm32"))]
            show_io_bar: false,
            status_message: None,
            name_lists: files.name_lists(),
            rng_seed: 20261026,
        }
    }

    /// Opens the Editor directly on a national league's configuration.
    pub fn with_national_league(files: &GameFiles, country_code: &str) -> Self {
        let mut s = Self::new(files);
        s.tab = Tab::Leagues;
        s.league_kind_tab = LeagueKindTab::National;
        s.selected_league_country = country_code.to_owned();
        s
    }

    /// Opens the Editor directly on a Brazilian state league's configuration.
    pub fn with_state_league(files: &GameFiles, state_code: &str) -> Self {
        let mut s = Self::new(files);
        s.tab = Tab::Leagues;
        s.league_kind_tab = LeagueKindTab::State;
        s.selected_state_league = state_code.to_owned();
        s
    }

    fn sync_from_library(&mut self, t: &Translator, files: &GameFiles) {
        if let Some(list) = files.patches.list()
            && let Some(local_src) = list.sources.iter().rev().find(|s| s.location.is_local())
        {
            self.active_location = local_src.location.clone();
            if let Some((manifest, tree)) = files.patches.layer_tree(&self.active_location) {
                self.manifest = manifest;
                self.patch_tree = tree;
            } else if let Some(inst) = &local_src.installed {
                self.manifest = inst.manifest.clone();
            }
        }
        self.recompose_in_memory(files);
        let initial_country = self.selected_league_country.clone();
        let initial_state = self.selected_state_league.clone();
        self.select_league_country(&initial_country, t);
        self.select_state_league(&initial_state);
        if self.selected_club.is_none()
            && let Some(first) = self.composed.content.clubs.keys().next().cloned()
        {
            self.select_club(&first);
        }
    }

    /// Re-composes the database in memory by stacking all other loaded layers below our active
    /// `self.manifest` + `self.patch_tree` layer.
    pub(super) fn recompose_in_memory(&mut self, files: &GameFiles) {
        self.art_generation = self.art_generation.wrapping_add(1);
        let loaded = files.patches.loaded();
        let mut layers: Vec<Layer> = Vec::new();
        if let Some(loaded) = &loaded {
            for l in &loaded.layers {
                if l.location != self.active_location {
                    layers.push(Layer { manifest: &l.manifest, tree: l.tree.as_ref() });
                }
            }
        }
        // If there is no base layer loaded yet, validate as a standalone Base so the user can still
        // create clubs and leagues without `PatchWithoutBase` blocking composition.
        let mut effective_manifest = self.manifest.clone();
        if layers.is_empty() {
            effective_manifest.kind = SourceKind::Base;
            effective_manifest.remove = Removals::default();
        }
        layers.push(Layer { manifest: &effective_manifest, tree: &self.patch_tree });
        let (db, issues) = database::compose(&layers);
        self.composed = db;
        self.issues = issues;
    }

    /// Saves `self.patch_tree` and `self.manifest` to the active store or disk folder and updates
    /// the in-memory composed database immediately.
    pub(super) fn persist_and_recompose(&mut self, files: &GameFiles) {
        if let Some(dir) = &self.folder_target {
            let _ = brasfoot_datapack::write::write_dir(&self.patch_tree, &self.manifest, dir);
            files.patches.recompose();
        } else {
            let id = self.manifest.id.clone();
            if let Ok(loc) = files.patches.save_local(&id, self.manifest.clone(), &self.patch_tree) {
                self.active_location = loc;
            }
        }
        self.recompose_in_memory(files);
    }

    pub(super) fn write_patch_file(&mut self, path: &str, bytes: Vec<u8>) {
        self.patch_tree.insert(path.to_owned(), bytes.clone());
        if let Some(dir) = &self.folder_target {
            let full = dir.join(path);
            if let Some(parent) = full.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(full, bytes);
        }
    }

    pub(super) fn remove_patch_file(&mut self, path: &str) {
        self.patch_tree.remove(path);
        if let Some(dir) = &self.folder_target {
            let _ = std::fs::remove_file(dir.join(path));
        }
    }

    pub(super) fn write_players(&mut self, club_id: &str, youth: bool, players: &[PlayerRow], files: &GameFiles) {
        let file = if youth { YOUTH } else { SQUAD };
        let path = format!("clubs/{club_id}/{file}");
        if youth && players.is_empty() {
            self.remove_patch_file(&path);
        } else if let Ok(bytes) = brasfoot_datapack::write::players_bytes(players) {
            // If the club's `club.toml` or `crest.png` only exists in a lower layer, keep it
            self.write_patch_file(&path, bytes);
        }
        self.persist_and_recompose(files);
    }

    pub(super) fn set_club_level(&mut self, club_id: &str, new_level: i32, files: &GameFiles) {
        let Some(club) = self.composed.content.clubs.get(club_id) else { return };
        let Some(mut data) = club.data.clone() else { return };
        data.level = new_level.clamp(1, 25);
        if let Ok(bytes) = brasfoot_datapack::write::club_bytes(&data) {
            self.write_patch_file(&format!("clubs/{club_id}/{CLUB}"), bytes);
            self.persist_and_recompose(files);
            if self.selected_club.as_deref() == Some(club_id) {
                self.club_form.level = data.level;
            }
        }
    }

    pub(super) fn transfer_player(
        &mut self,
        from_club: &str,
        youth: bool,
        player_index: usize,
        target_club: &str,
        t: &Translator,
        files: &GameFiles,
    ) {
        let mut src_list = self
            .composed
            .content
            .clubs
            .get(from_club)
            .and_then(|c| if youth { c.youth.clone() } else { c.squad.clone() })
            .unwrap_or_default();
        if player_index >= src_list.len() {
            return;
        }
        let mut moved = src_list.remove(player_index);
        moved.starter = false;

        let mut dst_list = self
            .composed
            .content
            .clubs
            .get(target_club)
            .and_then(|c| c.squad.clone())
            .unwrap_or_default();
        dst_list.push(moved);

        let src_file = if youth { YOUTH } else { SQUAD };
        if let Ok(b) = brasfoot_datapack::write::players_bytes(&src_list) {
            self.write_patch_file(&format!("clubs/{from_club}/{src_file}"), b);
        }
        if let Ok(b) = brasfoot_datapack::write::players_bytes(&dst_list) {
            self.write_patch_file(&format!("clubs/{target_club}/{SQUAD}"), b);
        }
        self.persist_and_recompose(files);
        self.status_message = Some((t.text("editor-status-player-transferred", None), false));
    }

    pub(super) fn remove_club_internal(&mut self, club_id: &str, files: &GameFiles) {
        let prefix = format!("clubs/{club_id}/");
        self.patch_tree.remove_prefix(&prefix);
        if let Some(dir) = &self.folder_target {
            let _ = std::fs::remove_dir_all(dir.join(format!("clubs/{club_id}")));
        }
        // Check if a lower layer has this club; if so, add to `manifest.remove.clubs`
        let in_lower = files.patches.loaded().is_some_and(|loaded| {
            loaded
                .layers
                .iter()
                .filter(|l| l.location != self.active_location)
                .any(|l| l.tree.files().iter().any(|p| p.starts_with(&prefix)))
        });
        if in_lower && !self.manifest.remove.clubs.contains(&club_id.to_owned()) {
            self.manifest.remove.clubs.push(club_id.to_owned());
        }
    }

    pub(super) fn delete_club(&mut self, club_id: &str, t: &Translator, files: &GameFiles) {
        self.remove_club_internal(club_id, files);
        self.persist_and_recompose(files);
        self.selected_club = self.composed.content.clubs.keys().next().cloned();
        if let Some(first) = self.selected_club.clone() {
            self.select_club(&first);
        }
        self.status_message = Some((t.text("editor-status-club-deleted", None), false));
    }

    pub(super) fn restore_club(&mut self, club_id: &str, t: &Translator, files: &GameFiles) {
        let prefix = format!("clubs/{club_id}/");
        self.patch_tree.remove_prefix(&prefix);
        self.manifest.remove.clubs.retain(|c| c != club_id);
        self.persist_and_recompose(files);
        if self.composed.content.clubs.contains_key(club_id) {
            self.select_club(club_id);
        } else {
            self.selected_club = self.composed.content.clubs.keys().next().cloned();
            if let Some(first) = self.selected_club.clone() {
                self.select_club(&first);
            }
        }
        self.status_message = Some((t.text("editor-status-club-restored", None), false));
    }

    pub(super) fn is_club_modified(&self, club_id: &str) -> bool {
        let prefix = format!("clubs/{club_id}/");
        self.patch_tree.files().iter().any(|p| p.starts_with(&prefix))
    }

    pub(super) fn is_league_modified(&self, country_code: &str) -> bool {
        let path = format!("leagues/{}.toml", country_code.to_lowercase());
        self.patch_tree.contains(&path) || self.manifest.remove.leagues.iter().any(|c| c == country_code)
    }

    pub(super) fn is_state_league_modified(&self, state_code: &str) -> bool {
        let path = format!("state-leagues/{}.toml", state_code.to_lowercase());
        self.patch_tree.contains(&path) || self.manifest.remove.state_leagues.iter().any(|s| s == state_code)
    }

    pub(super) fn country_club_count(&self, country_code: &str) -> usize {
        self.composed
            .content
            .clubs
            .values()
            .filter(|c| c.data.as_ref().is_some_and(|d| d.country == country_code))
            .count()
    }

    pub(super) fn state_club_count(&self, state_code: &str) -> usize {
        self.composed
            .content
            .clubs
            .values()
            .filter(|c| {
                c.data
                    .as_ref()
                    .is_some_and(|d| d.country == "BRA" && d.state.as_deref() == Some(state_code))
            })
            .count()
    }

    pub(super) fn read_any_file(&self, files: &GameFiles, path: &str) -> Option<Vec<u8>> {
        if let Ok(b) = self.patch_tree.read(path) {
            return Some(b);
        }
        let loaded = files.patches.loaded()?;
        let layer = loaded.database.layer_of(path)?;
        loaded.layers[layer].tree.read(path).ok()
    }

    pub(super) fn picture_uri(&self, ctx: &egui::Context, files: &GameFiles, path: &str) -> Option<String> {
        if let Ok(bytes) = self.patch_tree.read(path) {
            let uri = format!("bytes://editor-patch/{}/{path}", self.art_generation);
            ctx.include_bytes(uri.clone(), bytes);
            return Some(uri);
        }
        files.patches.picture(ctx, path)
    }

    pub(super) fn draw_club_crest(&self, ui: &mut egui::Ui, files: &GameFiles, club_id: &str, size: f32) {
        let path = format!("clubs/{club_id}/{CREST}");
        if let Some(uri) = self.picture_uri(ui.ctx(), files, &path) {
            ui.add(crate::screens::crest_volume::image(ui.ctx(), uri, size).fit_to_exact_size(vec2(size, size)));
        } else {
            ui.add_space(size);
        }
    }

    pub(super) fn open_image_upload(&mut self, club_id: String, slot: ImageSlot) {
        #[cfg(target_arch = "wasm32")]
        {
            self.pending_image_target = Some((club_id, slot));
            io::open_web_file_picker("image/png,image/*", self.pending_image.clone());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.image_modal = Some(ImageUploadModal {
                club_id,
                slot,
                path_input: String::new(),
            });
        }
    }

    fn poll_uploads_and_drops(&mut self, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
        // 1. Check web file picker for image upload
        let picked_img = self.pending_image.lock().ok().and_then(|mut g| g.take());
        if let Some((_name, bytes)) = picked_img
            && let Some((club_id, slot)) = self.pending_image_target.take()
        {
            self.apply_uploaded_image(&club_id, slot, &bytes, t, files);
        }

        // 2. Check web file picker for .zip import
        let picked_zip = self.pending_zip.lock().ok().and_then(|mut g| g.take());
        if let Some((name, bytes)) = picked_zip {
            self.apply_imported_zip(&name, bytes, t, files);
        }

        // 3. Check drag-and-drop on window (both desktop and web)
        if let Some((name, bytes)) = io::take_dropped_file(ctx) {
            let lower = name.to_lowercase();
            if lower.ends_with(".zip") {
                self.apply_imported_zip(&name, bytes, t, files);
            } else if lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                if let Some(modal) = self.image_modal.take() {
                    self.apply_uploaded_image(&modal.club_id, modal.slot, &bytes, t, files);
                } else if let Some(cid) = self.selected_club.clone() {
                    let slot = if lower.contains("kit3") || lower.contains("camisa3") {
                        ImageSlot::Kit3
                    } else if lower.contains("kit2") || lower.contains("camisa2") {
                        ImageSlot::Kit2
                    } else if lower.contains("kit") || lower.contains("camisa") {
                        ImageSlot::Kit1
                    } else {
                        ImageSlot::Crest
                    };
                    self.apply_uploaded_image(&cid, slot, &bytes, t, files);
                }
            }
        }
    }

    fn apply_uploaded_image(
        &mut self,
        club_id: &str,
        slot: ImageSlot,
        raw_bytes: &[u8],
        t: &Translator,
        files: &GameFiles,
    ) {
        let png_bytes = match image::load_from_memory(raw_bytes) {
            Ok(img) => {
                let mut out = Vec::new();
                if img
                    .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
                    .is_ok()
                {
                    out
                } else {
                    self.status_message = Some((t.text("editor-error-bad-image", None), true));
                    return;
                }
            }
            Err(_) => {
                self.status_message = Some((t.text("editor-error-bad-image", None), true));
                return;
            }
        };
        let path = format!("clubs/{club_id}/{}", slot.file_name());
        self.write_patch_file(&path, png_bytes);
        self.persist_and_recompose(files);
        self.status_message = Some((t.text("editor-status-image-saved", None), false));
    }

    fn apply_imported_zip(&mut self, name: &str, bytes: Vec<u8>, t: &Translator, files: &GameFiles) {
        let fallback_id = format!("local/{}", slug(name.trim_end_matches(".zip")));
        match MemTree::from_zip(&bytes) {
            Ok(tree) => {
                let manifest = brasfoot_datapack::read::read_manifest(&tree).unwrap_or(Manifest {
                    format: FORMAT_VERSION,
                    id: fallback_id.clone(),
                    kind: SourceKind::Patch,
                    name: name.trim_end_matches(".zip").to_owned(),
                    description: None,
                    version: Some("1.0".to_owned()),
                    extends: Some(format!("{}/{}", OFFICIAL.0, OFFICIAL.1)),
                    remove: Removals::default(),
                });
                let id = if manifest.id.trim().is_empty() {
                    fallback_id
                } else {
                    manifest.id.clone()
                };
                self.folder_target = None;
                self.manifest = manifest;
                self.patch_tree = tree;
                self.active_location = Location::Local { id };
                self.persist_and_recompose(files);
                if let Some(first) = self.composed.content.clubs.keys().next().cloned() {
                    self.select_club(&first);
                }
                self.status_message = Some((t.text("editor-status-zip-imported", None), false));
            }
            Err(e) => {
                self.status_message = Some((
                    t.text("editor-error-zip-import", Some(&args([("reason", e.to_string())]))),
                    true,
                ));
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn open_folder_on_disk(&mut self, path_str: &str, t: &Translator, files: &GameFiles) {
        let dir = PathBuf::from(path_str.trim());
        let dir_tree = DirTree::new(&dir);
        let manifest = brasfoot_datapack::read::read_manifest(&dir_tree).unwrap_or(Manifest {
            format: FORMAT_VERSION,
            id: format!("local/{}", slug(&dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "pack".into()))),
            kind: SourceKind::Patch,
            name: dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Pack".into()),
            description: None,
            version: Some("1.0".to_owned()),
            extends: Some(format!("{}/{}", OFFICIAL.0, OFFICIAL.1)),
            remove: Removals::default(),
        });
        let mut mem = MemTree::default();
        for p in dir_tree.files() {
            if p != MANIFEST
                && let Ok(b) = dir_tree.read(&p)
            {
                mem.insert(p, b);
            }
        }
        let loc = Location::Folder { path: dir.display().to_string() };
        let _ = files.patches.add(loc.clone());
        self.folder_target = Some(dir);
        self.active_location = loc;
        self.manifest = manifest;
        self.patch_tree = mem;
        self.recompose_in_memory(files);
        if let Some(first) = self.composed.content.clubs.keys().next().cloned() {
            self.select_club(&first);
        }
        self.status_message = Some((t.text("editor-status-folder-opened", None), false));
    }

    pub fn show(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) -> Navigation {
        if files.patches.busy() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        if !self.initialized && files.patches.ready() {
            self.initialized = true;
            self.sync_from_library(t, files);
        }
        self.poll_uploads_and_drops(ui.ctx(), t, files);

        let mut navigation = Navigation::Stay;
        menu::page(ui, 1200.0, |ui| {
            // Top bar: Back, Title, Patch Controls, Go to New Game
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if menu::back(ui, t) {
                    navigation = Navigation::Opening;
                }
                ui.add_space(8.0);
                ui.label(RichText::new(t.text("editor-title", None)).font(theme::bold(24.0)));
                ui.label(RichText::new(t.text("editor-subtitle", None)).font(theme::regular(13.0)).color(theme::MUTED));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if controls::button(
                        ui,
                        &t.text("editor-play-new-game", None),
                        controls::Kind::Primary,
                        true,
                    )
                    .clicked()
                    {
                        navigation = Navigation::NewGame;
                    }
                    if controls::button(
                        ui,
                        &t.text("opening-patches", None),
                        controls::Kind::Secondary,
                        true,
                    )
                    .clicked()
                    {
                        navigation = Navigation::Patches;
                    }
                });
            });

            ui.add_space(10.0);

            // Active Patch & Export/Import/Validation Bar
            self.patch_toolbar(ui, t, files);

            // Banner if official database is not downloaded yet
            if files.patches.ready() && files.patches.loaded().is_none() {
                ui.add_space(8.0);
                self.missing_base_banner(ui, t, files);
            }

            // Status / Toast notification
            if let Some((msg, is_err)) = self.status_message.clone() {
                ui.add_space(6.0);
                let col = if is_err { theme::BAD } else { theme::GOOD };
                egui::Frame::new()
                    .fill(col.gamma_multiply(0.16))
                    .stroke(Stroke::new(1.0, col.gamma_multiply(0.5)))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&msg).font(theme::bold(12.5)).color(col));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("×").clicked() {
                                    self.status_message = None;
                                }
                            });
                        });
                    });
            }

            ui.add_space(10.0);

            // Main 3 Navigation Tabs
            let tab_names = [
                t.text("editor-tab-clubs", None),
                t.text("editor-tab-leagues", None),
                t.text("editor-tab-search", None),
            ];
            let current_tab = match self.tab {
                Tab::Clubs => 0,
                Tab::Leagues => 1,
                Tab::Search => 2,
            };
            if let Some(picked) = controls::tabs(ui, &tab_names, current_tab) {
                self.tab = match picked {
                    0 => Tab::Clubs,
                    1 => Tab::Leagues,
                    _ => Tab::Search,
                };
            }

            ui.add_space(10.0);

            match self.tab {
                Tab::Clubs => self.show_clubs_tab(ui, t, files),
                Tab::Leagues => self.show_leagues_tab(ui, t, files),
                Tab::Search => self.show_search_tab(ui, t, files),
            }

            ui.add_space(28.0);
        });

        self.show_player_modal(ui.ctx(), t, files);
        self.show_transfer_modal(ui.ctx(), t, files);
        self.show_patch_modal(ui.ctx(), t, files);
        self.show_image_upload_modal(ui.ctx(), t, files);

        navigation
    }

    fn patch_toolbar(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Row 1: Active Patch Selector on the left, Database Summary & Validation Status on the right
            ui.horizontal(|ui| {
                ui.label(RichText::new(t.text("editor-active-patch-label", None)).font(theme::bold(12.0)).color(theme::MUTED));

                // Selector of local patches / folders
                let current_label = format!("{} ({})", self.manifest.name, self.manifest.id);
                let mut switch_to: Option<Location> = None;
                egui::ComboBox::from_id_salt("editor-active-patch-combo")
                    .width(240.0)
                    .selected_text(current_label)
                    .show_ui(ui, |ui| {
                        if let Some(list) = files.patches.list() {
                            for src in list.sources.iter().filter(|s| s.location.is_local() || matches!(s.location, Location::Folder { .. })) {
                                let name = src
                                    .installed
                                    .as_ref()
                                    .map(|i| format!("{} ({})", i.manifest.name, i.manifest.id))
                                    .unwrap_or_else(|| src.location.label());
                                if ui.selectable_label(src.location == self.active_location, name).clicked() {
                                    switch_to = Some(src.location.clone());
                                }
                            }
                        }
                    });
                if let Some(loc) = switch_to {
                    if let Location::Folder { path } = &loc {
                        #[cfg(not(target_arch = "wasm32"))]
                        self.open_folder_on_disk(path, t, files);
                        #[cfg(target_arch = "wasm32")]
                        let _ = path;
                    } else if let Some((manifest, tree)) = files.patches.layer_tree(&loc) {
                        self.folder_target = None;
                        self.active_location = loc;
                        self.manifest = manifest;
                        self.patch_tree = tree;
                        self.recompose_in_memory(files);
                    }
                }

                let touched = self.patch_tree.files().len();
                badge(
                    ui,
                    &t.text("editor-patch-files-count", Some(&args([("count", touched)]))),
                    theme::ACCENT,
                );

                // Right side: database counts & validation status
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let errors = self.issues.iter().filter(|i| i.kind.severity() == Severity::Error).count();
                    let warnings = self.issues.len() - errors;
                    if self.issues.is_empty() {
                        badge(ui, &t.text("editor-valid-badge", None), theme::GOOD);
                    } else {
                        let col = if errors > 0 { theme::BAD } else { theme::ACCENT };
                        let label = t.text("patches-issues", Some(&args([("errors", errors), ("warnings", warnings)])));
                        if ui
                            .add(egui::Button::new(RichText::new(label).font(theme::bold(11.0)).color(col)).fill(col.gamma_multiply(0.18)))
                            .clicked()
                        {
                            self.show_issues = !self.show_issues;
                        }
                    }

                    let clubs_n = self.composed.content.clubs.len();
                    let players_n: usize = self
                        .composed
                        .content
                        .clubs
                        .values()
                        .map(|c| c.squad.as_ref().map_or(0, Vec::len) + c.youth.as_ref().map_or(0, Vec::len))
                        .sum();
                    let leagues_n = self.composed.content.leagues.len();
                    let states_n = self.composed.content.state_leagues.len();
                    ui.label(
                        RichText::new(t.text(
                            "patches-database-summary",
                            Some(&args([
                                ("clubs", format::thousands(t, clubs_n as i64)),
                                ("players", format::thousands(t, players_n as i64)),
                                ("leagues", leagues_n.to_string()),
                                ("states", states_n.to_string()),
                            ])),
                        ))
                        .font(theme::regular(12.0))
                        .color(theme::MUTED),
                    );
                });
            });

            ui.add_space(8.0);

            // Row 2: Patch Management & Export/Import Actions
            ui.horizontal_wrapped(|ui| {
                if controls::button(ui, &t.text("editor-patch-new", None), controls::Kind::Secondary, true).clicked() {
                    self.patch_modal = Some(PatchModal {
                        is_new: true,
                        name: t.text("editor-default-patch-name", None),
                        id: "local/novo-patch".to_owned(),
                        version: "1.0".to_owned(),
                        description: String::new(),
                        is_base: false,
                    });
                }

                if controls::button(ui, &t.text("editor-patch-settings", None), controls::Kind::Secondary, true).clicked() {
                    self.patch_modal = Some(PatchModal {
                        is_new: false,
                        name: self.manifest.name.clone(),
                        id: self.manifest.id.clone(),
                        version: self.manifest.version.clone().unwrap_or_else(|| "1.0".to_owned()),
                        description: self.manifest.description.clone().unwrap_or_default(),
                        is_base: self.manifest.kind == SourceKind::Base,
                    });
                }

                if controls::button(ui, &t.text("editor-patch-export-zip", None), controls::Kind::Secondary, true).clicked() {
                    self.export_active_patch_zip(t);
                }

                if controls::button(ui, &t.text("editor-patch-import-zip", None), controls::Kind::Secondary, true).clicked() {
                    #[cfg(target_arch = "wasm32")]
                    io::open_web_file_picker(".zip,application/zip", self.pending_zip.clone());
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        self.show_io_bar = !self.show_io_bar;
                    }
                }

                #[cfg(not(target_arch = "wasm32"))]
                if std::path::Path::new("dados/database/manifest.toml").exists()
                    && controls::button(ui, &t.text("editor-open-local-database", None), controls::Kind::Secondary, true).clicked()
                {
                    self.open_folder_on_disk("dados/database", t, files);
                }
            });

            #[cfg(not(target_arch = "wasm32"))]
            if self.show_io_bar {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t.text("patches-add-path", None)).font(theme::bold(12.0)).color(theme::MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.zip_or_folder_input)
                            .hint_text(t.text("patches-add-path-hint", None))
                            .desired_width(ui.available_width() - 260.0),
                    );
                    let path_trimmed = self.zip_or_folder_input.trim().to_owned();
                    let is_dir = std::path::Path::new(&path_trimmed).is_dir();
                    let is_zip = std::path::Path::new(&path_trimmed).is_file();
                    if controls::button(ui, &t.text("editor-open-folder-btn", None), controls::Kind::Secondary, is_dir).clicked() {
                        self.open_folder_on_disk(&path_trimmed, t, files);
                        self.show_io_bar = false;
                    }
                    if controls::button(ui, &t.text("patches-add-zip-button", None), controls::Kind::Secondary, is_zip).clicked()
                        && let Ok(bytes) = std::fs::read(&path_trimmed)
                    {
                        let name = std::path::Path::new(&path_trimmed)
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "patch.zip".into());
                        self.apply_imported_zip(&name, bytes, t, files);
                        self.show_io_bar = false;
                    }
                });
            }

            if self.show_issues && !self.issues.is_empty() {
                ui.add_space(8.0);
                egui::Frame::new()
                    .fill(theme::OUTER)
                    .corner_radius(6)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                            for issue in self.issues.iter().take(100) {
                                let col = if issue.kind.severity() == Severity::Error { theme::BAD } else { theme::MUTED };
                                ui.label(RichText::new(issue_text(t, issue)).font(theme::regular(11.0)).color(col));
                            }
                        });
                    });
            }
        });
    }

    fn missing_base_banner(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        let official_loc = Location::GitHub {
            owner: OFFICIAL.0.to_owned(),
            repo: OFFICIAL.1.to_owned(),
        };
        let downloading = files
            .patches
            .job(&official_loc)
            .is_some_and(|j| j.result.lock().map(|r| r.is_none()).unwrap_or(false));

        egui::Frame::new()
            .fill(theme::ACCENT.gamma_multiply(0.14))
            .stroke(Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.5)))
            .corner_radius(8)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t.text("editor-missing-base-hint", None)).font(theme::regular(13.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if downloading {
                            ui.spinner();
                            ui.label(RichText::new(t.text("patches-phase-starting", None)).color(theme::MUTED));
                        } else if controls::button(
                            ui,
                            &t.text("editor-download-official-base", None),
                            controls::Kind::Primary,
                            true,
                        )
                        .clicked()
                        {
                            let _ = files.patches.add(official_loc.clone());
                            files.patches.install(&official_loc);
                            self.initialized = false;
                        }
                    });
                });
            });
    }

    fn export_active_patch_zip(&mut self, t: &Translator) {
        let filename = format!("{}.zip", slug(&self.manifest.name));
        match brasfoot_datapack::write::to_zip(&self.patch_tree, &self.manifest) {
            Ok(bytes) => match io::export_zip(&filename, &bytes, None) {
                Ok(where_saved) => {
                    self.status_message = Some((
                        t.text("editor-status-zip-exported", Some(&args([("path", where_saved)]))),
                        false,
                    ));
                }
                Err(e) => {
                    self.status_message = Some((e, true));
                }
            },
            Err(e) => {
                self.status_message = Some((e.to_string(), true));
            }
        }
    }

    fn show_patch_modal(&mut self, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
        let Some(mut modal) = self.patch_modal.take() else { return };
        let mut open = true;
        let mut done = false;

        let title = if modal.is_new {
            t.text("editor-patch-new-title", None)
        } else {
            t.text("editor-patch-settings-title", None)
        };

        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(420.0, 310.0))
            .frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(crate::motion::DIALOG_MARGIN))
            .show(ctx, |ui| {
                menu::field_label(ui, &t.text("editor-patch-field-name", None));
                if ui.add(egui::TextEdit::singleline(&mut modal.name).desired_width(ui.available_width())).changed() && modal.is_new {
                    modal.id = format!("local/{}", slug(&modal.name));
                }
                ui.add_space(6.0);
                menu::field_label(ui, &t.text("editor-patch-field-id", None));
                ui.add(egui::TextEdit::singleline(&mut modal.id).desired_width(ui.available_width()));
                ui.add_space(6.0);
                menu::field_label(ui, &t.text("editor-patch-field-version", None));
                ui.add(egui::TextEdit::singleline(&mut modal.version).desired_width(ui.available_width()));
                ui.add_space(6.0);
                menu::field_label(ui, &t.text("editor-patch-field-description", None));
                ui.add(egui::TextEdit::singleline(&mut modal.description).desired_width(ui.available_width()));
                ui.add_space(8.0);
                menu::check_row(ui, &mut modal.is_base, &t.text("editor-patch-field-is-base", None), true);

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if controls::button(ui, &t.text("editor-cancel", None), controls::Kind::Secondary, true).clicked() {
                        done = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if controls::button(ui, &t.text("editor-save", None), controls::Kind::Primary, !modal.name.trim().is_empty()).clicked() {
                            let id = if modal.id.trim().is_empty() {
                                format!("local/{}", slug(&modal.name))
                            } else {
                                modal.id.trim().to_owned()
                            };
                            if modal.is_new {
                                self.folder_target = None;
                                self.patch_tree = MemTree::default();
                                self.active_location = Location::Local { id: id.clone() };
                            }
                            self.manifest = Manifest {
                                format: FORMAT_VERSION,
                                id,
                                kind: if modal.is_base { SourceKind::Base } else { SourceKind::Patch },
                                name: modal.name.trim().to_owned(),
                                description: (!modal.description.trim().is_empty()).then(|| modal.description.trim().to_owned()),
                                version: (!modal.version.trim().is_empty()).then(|| modal.version.trim().to_owned()),
                                extends: (!modal.is_base).then(|| format!("{}/{}", OFFICIAL.0, OFFICIAL.1)),
                                remove: if modal.is_new { Removals::default() } else { self.manifest.remove.clone() },
                            };
                            self.persist_and_recompose(files);
                            done = true;
                        }
                    });
                });
            });

        if open && !done {
            self.patch_modal = Some(modal);
        }
    }

    fn show_image_upload_modal(&mut self, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
        let Some(mut modal) = self.image_modal.take() else { return };
        let mut open = true;
        let mut done = false;

        egui::Window::new(t.text("editor-pic-upload-title", None))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(420.0, 180.0))
            .frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(crate::motion::DIALOG_MARGIN))
            .show(ctx, |ui| {
                ui.label(RichText::new(t.text("editor-pic-drop-hint", None)).font(theme::regular(12.0)).color(theme::MUTED));
                ui.add_space(8.0);
                menu::field_label(ui, &t.text("editor-pic-path-label", None));
                ui.add(egui::TextEdit::singleline(&mut modal.path_input).desired_width(ui.available_width()));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if controls::button(ui, &t.text("editor-cancel", None), controls::Kind::Secondary, true).clicked() {
                        done = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let exists = std::path::Path::new(modal.path_input.trim()).is_file();
                        if controls::button(ui, &t.text("editor-save", None), controls::Kind::Primary, exists).clicked()
                            && let Ok(bytes) = std::fs::read(modal.path_input.trim())
                        {
                            self.apply_uploaded_image(&modal.club_id, modal.slot, &bytes, t, files);
                            done = true;
                        }
                    });
                });
            });

        if open && !done {
            self.image_modal = Some(modal);
        }
    }
}

pub(super) fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.18))
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(theme::bold(10.5)).color(color));
        });
}

pub(super) fn draw_flag(ui: &mut egui::Ui, files: &GameFiles, country_id: i32, size: f32) {
    if let Some(uri) = files.jar_image(ui.ctx(), &format!("aflags/{country_id}.png")) {
        ui.add(egui::Image::new(uri).fit_to_exact_size(vec2(size, size)));
    }
}

pub(super) fn country_label(t: &Translator, fifa_code: &str) -> String {
    let Some(id) = codes::country_id(fifa_code) else {
        return fifa_code.to_owned();
    };
    crate::screens::new_game::country_name(t, id)
}

pub(super) fn state_label(t: &Translator, state_code: &str) -> String {
    let Some(id) = codes::state_id(state_code) else {
        return state_code.to_owned();
    };
    t.text(&format!("state-{id}"), None)
}

pub(super) fn position_label(t: &Translator, pos: &str) -> String {
    match pos {
        "GK" => t.text("editor-pos-gk", None),
        "FB" => t.text("editor-pos-fb", None),
        "CB" => t.text("editor-pos-cb", None),
        "MF" => t.text("editor-pos-mf", None),
        "FW" => t.text("editor-pos-fw", None),
        _ => pos.to_owned(),
    }
}

pub(super) fn position_color(pos: &str) -> Color32 {
    match pos {
        "GK" => Color32::from_rgb(0xf5, 0x9e, 0x0b),
        "FB" | "CB" => Color32::from_rgb(0x3b, 0x82, 0xf6),
        "MF" => Color32::from_rgb(0x10, 0xb9, 0x81),
        _ => Color32::from_rgb(0xef, 0x44, 0x44),
    }
}

pub(super) fn side_label(t: &Translator, side: &str) -> String {
    match side {
        "L" => t.text("editor-side-l", None),
        _ => t.text("editor-side-r", None),
    }
}

pub(super) fn trait_label(t: &Translator, code: &str) -> String {
    if code.is_empty() {
        return String::new();
    }
    let key = format!("editor-trait-{code}");
    t.text(&key, None)
}

pub(super) fn state_format_label(t: &Translator, code: &str) -> String {
    let idx = codes::state_format_id(code).unwrap_or(0) + 1;
    t.text(&format!("editor-state-format-{idx}"), None)
}

pub(super) fn min_teams_for_country(fifa_code: &str) -> usize {
    match fifa_code {
        "GER" | "ARG" | "ENG" | "ITA" | "FRA" => 16,
        _ => 10,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brasfoot_datapack::format::{DivisionFile, StateDivisionFile};
    use brasfoot_datapack::issues::has_errors;

    fn translator() -> Translator {
        Translator::new("pt-BR")
    }

    #[test]
    fn procedural_graphics_produce_valid_64x64_pngs() {
        let primary = graphics::parse_hex_color("#1a4d8f").unwrap();
        assert_eq!(graphics::format_hex_color(primary), "#1a4d8f");
        assert_eq!(graphics::club_initials("Atlético Vila Exemplo"), "AVE");

        let crest = graphics::crest_png("Atlético Vila Exemplo", "#ffffff", "#1a4d8f", 2);
        let decoded = image::load_from_memory(&crest).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (64, 64));

        for variant in 0..3 {
            let kit = graphics::kit_png("#ffffff", "#1a4d8f", variant);
            let img = image::load_from_memory(&kit).unwrap();
            assert_eq!((img.width(), img.height()), (64, 64));
        }
    }

    #[test]
    fn clubs_players_transfers_and_leagues_round_trip_in_the_editor() {
        let t = translator();
        let files = GameFiles::empty();
        let mut editor = EditorScreen::new(&files);
        editor.initialized = true;
        editor.recompose_in_memory(&files);

        // Create two fictional clubs
        editor.start_new_club("BRA", Some("SP"), &t);
        editor.club_form.name = "Vila Exemplo".to_owned();
        editor.club_form.slug_input = "vila-exemplo".to_owned();
        editor.club_form.level = 15;
        editor.save_club_form(&t, &files);
        assert_eq!(editor.selected_club.as_deref(), Some("bra/vila-exemplo"));
        assert!(editor.composed.content.clubs.contains_key("bra/vila-exemplo"));
        assert_eq!(
            editor.composed.content.clubs["bra/vila-exemplo"]
                .squad
                .as_ref()
                .unwrap()
                .len(),
            22
        );

        editor.start_new_club("BRA", Some("RJ"), &t);
        editor.club_form.name = "União Fictícia".to_owned();
        editor.club_form.slug_input = "uniao-ficticia".to_owned();
        editor.club_form.level = 14;
        editor.save_club_form(&t, &files);
        assert_eq!(editor.selected_club.as_deref(), Some("bra/uniao-ficticia"));

        // Edit club properties and add rivalry
        editor.club_form.stadium_name = "Estádio Inventado".to_owned();
        editor.club_form.stadium_capacity = 42_000;
        editor.club_form.rivals.push("bra/vila-exemplo".to_owned());
        editor.save_club_form(&t, &files);
        let uniao = editor.composed.content.clubs["bra/uniao-ficticia"]
            .data
            .as_ref()
            .unwrap();
        assert_eq!(uniao.stadium.name, "Estádio Inventado");
        assert_eq!(uniao.stadium.capacity, 42_000);
        assert_eq!(uniao.rivals, ["bra/vila-exemplo"]);

        // Add a custom player and transfer him to Vila Exemplo
        let mut squad = editor.composed.content.clubs["bra/uniao-ficticia"]
            .squad
            .clone()
            .unwrap();
        squad.push(PlayerRow {
            name: "Craque Fictício".to_owned(),
            position: "FW".to_owned(),
            side: "R".to_owned(),
            age: 21,
            country: "BRA".to_owned(),
            potential: 9,
            starter: true,
            star: true,
            world_class: true,
            trait1: "finishing".to_owned(),
            trait2: "dribbling".to_owned(),
        });
        editor.write_players("bra/uniao-ficticia", false, &squad, &files);
        let idx = editor.composed.content.clubs["bra/uniao-ficticia"]
            .squad
            .as_ref()
            .unwrap()
            .len()
            - 1;
        editor.transfer_player(
            "bra/uniao-ficticia",
            false,
            idx,
            "bra/vila-exemplo",
            &t,
            &files,
        );
        assert!(
            editor.composed.content.clubs["bra/vila-exemplo"]
                .squad
                .as_ref()
                .unwrap()
                .iter()
                .any(|p| p.name == "Craque Fictício" && p.world_class)
        );

        // Generate missing clubs for a country and configure its league
        editor.generate_clubs_into_country("URU", None, 10, &t, &files);
        assert_eq!(editor.country_club_count("URU"), 10);
        editor.selected_league_country = "URU".to_owned();
        editor.league_form = LeagueFile {
            country: "URU".to_owned(),
            divisions: vec![DivisionFile {
                division: 1,
                teams: 10,
                relegated: 2,
                ..DivisionFile::default()
            }],
        };
        editor.save_national_league(&t, &files);
        assert_eq!(editor.composed.content.leagues["URU"].divisions[0].teams, 10);

        // Configure a state league
        editor.selected_state_league = "SP".to_owned();
        editor.state_league_form = StateLeagueFile {
            state: "SP".to_owned(),
            divisions: vec![StateDivisionFile {
                division: 1,
                format: "16-teams-4-groups-sp-2021".to_owned(),
                relegated: 2,
                tiebreak: 0,
                two_legged_finals: [false, true, true],
            }],
        };
        editor.save_state_league(&t, &files);
        assert_eq!(editor.composed.content.state_leagues["SP"].divisions.len(), 1);

        // Raise a club's level in URU
        let uru_club_id = editor
            .composed
            .content
            .clubs
            .keys()
            .find(|k| k.starts_with("uru/"))
            .unwrap()
            .clone();
        editor.set_club_level(&uru_club_id, 22, &files);
        assert_eq!(
            editor.composed.content.clubs[&uru_club_id]
                .data
                .as_ref()
                .unwrap()
                .level,
            22
        );

        // Ensure the composed database has zero validation errors
        assert!(editor.issues.is_empty(), "{:?}", editor.issues);
        assert!(!has_errors(&editor.issues));
    }
}

