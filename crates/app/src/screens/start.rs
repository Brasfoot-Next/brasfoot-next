//! The saved games screen: careers of this app, the original game's saves to import (`a.dN`,
//! load game), or any file. Same look as the opening screen.

use std::path::PathBuf;

use neofoot_i18n::{Translator, args};
use neofoot_persistence::native::SaveMeta;
use eframe::egui;

use crate::Navigation;
use crate::career::{Career, CareerError, is_own_career, own_saves};
use crate::format;
use crate::game_files::GameFiles;
#[cfg(not(target_arch = "wasm32"))]
use crate::game_files::file_stem;
use crate::screens::menu::{self, Glyph};
use crate::theme;
use crate::screens::controls;

pub struct StartScreen {
    /// This app's careers and the game's saves, read once when the screen opens.
    careers: Vec<(PathBuf, SaveMeta)>,
    #[cfg(not(target_arch = "wasm32"))]
    game_saves: Vec<PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    path: String,
    /// The `.bfn` the browser's file picker read.
    #[cfg(target_arch = "wasm32")]
    upload: crate::screens::editor::io::UploadedFile,
    #[cfg(target_arch = "wasm32")]
    notice: Option<String>,
    error: Option<String>,
}

impl StartScreen {
    pub fn new(_files: &GameFiles) -> Self {
        StartScreen {
            careers: own_saves(),
            #[cfg(not(target_arch = "wasm32"))]
            game_saves: _files.saves(),
            #[cfg(not(target_arch = "wasm32"))]
            path: String::new(),
            #[cfg(target_arch = "wasm32")]
            upload: Default::default(),
            #[cfg(target_arch = "wasm32")]
            notice: None,
            error: None,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) -> Navigation {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            return Navigation::Opening;
        }
        let mut navigation = Navigation::Stay;
        let mut result: Option<Result<Career, CareerError>> = None;
        menu::page(ui, 640.0, |ui| {
            ui.add_space(20.0);
            if menu::back(ui, t) {
                navigation = Navigation::Opening;
            }
            ui.add_space(4.0);
            ui.label(egui::RichText::new(t.text("opening-saved-game", None)).font(theme::bold(28.0)));
            ui.label(egui::RichText::new(t.text("start-subtitle", None)).font(theme::regular(13.0)).color(theme::MUTED));
            ui.add_space(6.0);
            if let Some(e) = &self.error {
                ui.add_space(8.0);
                menu::error(ui, e);
            }

            menu::section(ui, &t.text("start-own-careers", None));
            // the copies of rooms stay in `careers` for the browser's backup
            let own: Vec<_> = self.careers.iter().filter(|(_, meta)| is_own_career(meta)).collect();
            if own.is_empty() {
                ui.label(egui::RichText::new(t.text("start-no-careers", None)).color(theme::MUTED));
            }
            for (i, (path, meta)) in own.into_iter().enumerate() {
                let detail = t.text(
                    "start-career-detail",
                    Some(&args([("coach", meta.coach.clone()), ("season", meta.season.to_string()), ("date", format::iso_date_medium(t, &meta.date))])),
                );
                if menu::row(ui, Glyph::Play, &meta.club, &detail, i == 0, true).clicked() {
                    result = Some(Career::open(path, files));
                }
            }

            #[cfg(target_arch = "wasm32")]
            self.backup(ui, t);

            #[cfg(not(target_arch = "wasm32"))]
            {
                menu::section(ui, &t.text("start-import", None));
                ui.label(egui::RichText::new(t.text("start-import-hint", Some(&args([("folder", files.dir.display().to_string())])))).color(theme::MUTED));
                ui.add_space(8.0);
                for path in &self.game_saves {
                    if menu::row(ui, Glyph::Import, &file_stem(path), &t.text("start-import-detail", None), false, true).clicked() {
                        result = Some(Career::import(path, files));
                    }
                }

                menu::section(ui, &t.text("start-open-file", None));
                ui.horizontal(|ui| {
                    let edit = egui::TextEdit::singleline(&mut self.path)
                        .hint_text(t.text("start-open-file-hint", None))
                        .font(theme::regular(13.0))
                        .margin(egui::vec2(10.0, 9.0))
                        .desired_width(ui.available_width() - 96.0);
                    let response = ui.add(edit);
                    let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let ready = !self.path.trim().is_empty();
                    if (controls::button(ui, &t.text("start-open", None), controls::Kind::Primary, ready).clicked() || enter) && ready {
                        let path = PathBuf::from(self.path.trim());
                        result = Some(if path.extension().is_some_and(|x| x == "bfn") { Career::open(&path, files) } else { Career::import(&path, files) });
                    }
                });
            }
            ui.add_space(32.0);
        });
        match result {
            Some(Ok(c)) => navigation = Navigation::OpenCareer(c),
            Some(Err(CareerError::Read(why))) => self.error = Some(t.text("start-error-read", Some(&args([("reason", why)])))),
            Some(Err(CareerError::NotPortedYet(what))) => self.error = Some(what),
            None => {}
        }
        navigation
    }
}

#[cfg(target_arch = "wasm32")]
impl StartScreen {
    /// The web build only: each career's `.bfn` to download, and a downloaded one to load back.
    fn backup(&mut self, ui: &mut egui::Ui, t: &Translator) {
        use crate::screens::editor::io;
        let uploaded = self.upload.lock().ok().and_then(|mut slot| slot.take());
        if let Some((name, bytes)) = uploaded {
            match neofoot_persistence::native::decode_meta(&mut &bytes[..]) {
                Ok(meta) => {
                    let base = std::path::Path::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or("carreira").to_owned();
                    let mut stem = base.clone();
                    let mut n = 2;
                    while crate::web_saves::exists(&stem) {
                        stem = format!("{base} {n}");
                        n += 1;
                    }
                    crate::web_saves::write(&stem, bytes, Default::default());
                    self.notice = Some(t.text("start-backup-loaded", Some(&args([("club", meta.club.clone())]))));
                    self.error = None;
                    self.careers = own_saves();
                }
                Err(_) => self.error = Some(t.text("start-backup-not-a-save", Some(&args([("name", name)])))),
            }
        }
        menu::section(ui, &t.text("start-backup", None));
        ui.label(egui::RichText::new(t.text("start-backup-hint", None)).color(theme::MUTED));
        ui.add_space(8.0);
        if let Some(notice) = &self.notice {
            ui.label(egui::RichText::new(notice).font(theme::bold(13.0)).color(theme::GOOD));
            ui.add_space(6.0);
        }
        ui.horizontal_wrapped(|ui| {
            for (path, meta) in &self.careers {
                let label = t.text("start-backup-download", Some(&args([("club", meta.club.clone()), ("season", meta.season.to_string())])));
                if controls::button(ui, &label, controls::Kind::Secondary, true).clicked() {
                    let stem = crate::career::save_stem(path);
                    if let Some(bytes) = crate::web_saves::read(&stem)
                        && let Err(e) = io::web_download(&format!("{stem}.bfn"), "application/octet-stream", &bytes)
                    {
                        self.error = Some(e);
                    }
                }
            }
            if controls::button(ui, &t.text("start-backup-upload", None), controls::Kind::Primary, true).clicked() {
                io::open_web_file_picker(".bfn", self.upload.clone());
            }
        });
        // the picker answers later: look again until it does
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
    }
}
