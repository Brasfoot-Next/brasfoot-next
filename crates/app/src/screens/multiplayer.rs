//! "Multijogador" (`docs/online.md`): the player's name, a room for a career (a new one or one
//! of his), a room entered by its code or from the public list, and the rooms he has a copy of.

use std::path::PathBuf;

use brasfoot_i18n::{Translator, args};
use brasfoot_online::protocol::RoomState;
use brasfoot_online::session::Player;
use brasfoot_persistence::native::SaveMeta;
use eframe::egui::{self, RichText};

use crate::Navigation;
use crate::career::{Career, own_saves};
use crate::game_files::GameFiles;
use crate::online::identity::Identity;
use crate::online::net::{self, Connection, Listing, Pending};
use crate::online::{Happening, Online};
use crate::screens::controls::{self, Kind};
use crate::screens::menu;
use crate::theme;

enum Step {
    Menu,
    /// The host's settings for the room of `career`.
    Settings(Box<Career>),
    /// Waiting for the relay's room code.
    Creating(Box<Career>, Pending<String>),
    /// Connected as the host, waiting for the relay's welcome.
    Hosting(Box<Career>, Box<Online>),
    /// Connected as a player, waiting for the career.
    Joining(Option<Box<Career>>, Box<Online>),
}

pub struct MultiplayerScreen {
    step: Step,
    identity: Identity,
    code: String,
    password: String,
    title: String,
    listed: bool,
    room_password: String,
    rooms: Option<Pending<Vec<Listing>>>,
    listings: Vec<Listing>,
    error: Option<String>,
    /// The careers of his own and the copies of rooms, read once.
    saves: Vec<(PathBuf, SaveMeta)>,
    /// Development (`BF_HOST_ROOM`, `BF_ROOM` with `BF_NAME`): the room opens or is entered
    /// without a click, for screenshots of two games in one room.
    auto: bool,
    /// When the wait for the relay or the host started (`online::clock`).
    since: f64,
}

/// Seconds without an answer before the wait shows what it waits for, and before it gives up
/// on a relay that never answers.
const SLOW: f64 = 10.0;
const GIVE_UP: f64 = 20.0;

impl Default for MultiplayerScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl MultiplayerScreen {
    pub fn new() -> Self {
        let identity = Identity::load();
        MultiplayerScreen {
            step: Step::Menu,
            code: String::new(),
            password: String::new(),
            title: String::new(),
            listed: false,
            room_password: String::new(),
            rooms: None,
            listings: Vec::new(),
            error: if net::relay_url().is_none() { Some(String::new()) } else { None },
            saves: own_saves(),
            identity,
            auto: false,
            since: 0.0,
        }
    }

    /// Development: `BF_HOST_ROOM=<room name>` with `BF_OPEN` opens the career as a room; with
    /// `BF_ROOM` and `BF_NAME` the room is entered. The code goes to the standard output.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn automatic(career: Option<Career>) -> Option<Self> {
        let name = std::env::var("BF_NAME").ok();
        let mut screen = match (career, std::env::var("BF_HOST_ROOM").ok(), std::env::var("BF_ROOM").ok()) {
            (Some(career), Some(title), _) => {
                let mut screen = MultiplayerScreen::host(career);
                screen.title = title;
                screen
            }
            (_, None, Some(code)) if name.is_some() => MultiplayerScreen::with_code(&code),
            _ => return None,
        };
        if let Some(name) = name {
            screen.identity.name = name;
        }
        screen.auto = true;
        Some(screen)
    }

    /// Straight to a room's door (the invite link's `?sala=CODE`).
    pub fn with_code(code: &str) -> Self {
        let mut screen = MultiplayerScreen::new();
        screen.code = code.to_uppercase();
        screen
    }

    /// The settings of a room for a career just made ("Novo jogo online").
    pub fn host(career: Career) -> Self {
        let mut screen = MultiplayerScreen::new();
        screen.title = default_title(&career);
        screen.step = Step::Settings(Box::new(career));
        screen
    }

    fn open_as_host(&self, ctx: &egui::Context, code: &str) -> Result<Connection, String> {
        if self.auto {
            println!("BF_ROOM={code}");
        }
        Connection::open(ctx, code, &self.identity.key, &self.identity.name, "", true)
    }

    pub fn show(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) -> Navigation {
        let mut navigation = Navigation::Stay;
        if let Some(pending) = &self.rooms
            && let Some(result) = net::take(pending)
        {
            self.rooms = None;
            match result {
                Ok(list) => self.listings = list,
                Err(e) => self.error = Some(t.text("online-error-relay", Some(&args([("reason", e)])))),
            }
        }
        let ctx = ui.ctx().clone();
        let step = std::mem::replace(&mut self.step, Step::Menu);
        self.step = match step {
            Step::Creating(career, pending) => match net::take(&pending) {
                None if self.waited() > GIVE_UP => {
                    self.error = Some(t.text("online-error-no-answer", None));
                    Step::Settings(career)
                }
                None => Step::Creating(career, pending),
                Some(Ok(code)) => match self.open_as_host(&ctx, &code) {
                    Ok(conn) => {
                        let host = crate::online::host_session(&career, &self.identity.key, &self.identity.name, self.title.trim());
                        let mut online = Online::hosting(conn, host, code, self.title.trim().to_owned(), self.listed);
                        online.identity = self.identity.clone();
                        self.since = crate::online::clock();
                        Step::Hosting(career, Box::new(online))
                    }
                    Err(e) => {
                        self.error = Some(t.text("online-error-relay", Some(&args([("reason", e)]))));
                        Step::Settings(career)
                    }
                },
                Some(Err(e)) => {
                    self.error = Some(t.text("online-error-relay", Some(&args([("reason", e)]))));
                    Step::Settings(career)
                }
            },
            Step::Hosting(mut career, mut online) => {
                let now = crate::online::clock();
                let (happenings, _) = online.poll(Some(&mut career), files, t, now);
                if let Some(Happening::Closed(why)) = happenings.into_iter().next() {
                    self.error = Some(why);
                    Step::Settings(career)
                } else if online.conn.is_host() {
                    let id = online.room().map(|_| ()).and(match &online.side {
                        crate::online::Side::Host(h) => Some(h.career_id.clone()),
                        _ => None,
                    });
                    career.online = id.map(|id| online.meta(&id));
                    career.me = career.my_coach();
                    self.identity.remember(&online.code, &online.title);
                    let _ = career.save_in_background();
                    navigation = Navigation::OpenOnline(career, online);
                    Step::Menu
                } else if self.waited() > GIVE_UP {
                    self.error = Some(t.text("online-error-no-answer", None));
                    Step::Settings(career)
                } else {
                    Step::Hosting(career, online)
                }
            }
            Step::Joining(mut copy, mut online) => {
                let now = crate::online::clock();
                let (happenings, _) = online.poll(copy.as_deref_mut(), files, t, now);
                let mut next = None;
                for happening in happenings {
                    match happening {
                        Happening::Career(career) => next = Some(career),
                        Happening::Closed(why) => self.error = Some(why),
                    }
                }
                // the copy he had is the room's
                let started = matches!(&online.side, crate::online::Side::Player(p) if p.started());
                if let Some(career) = next.or_else(|| if started { copy.take() } else { None }) {
                    let title = online.room().map(|r: &RoomState| r.name.clone()).unwrap_or_default();
                    self.identity.remember(&online.code, &title);
                    navigation = Navigation::OpenOnline(career, online);
                    Step::Menu
                } else if self.error.is_some() {
                    Step::Menu
                } else if online.conn.peer == 0 && self.waited() > GIVE_UP {
                    // the relay never welcomed him
                    self.error = Some(t.text("online-error-no-answer", None));
                    Step::Menu
                } else {
                    Step::Joining(copy, online)
                }
            }
            other => other,
        };
        menu::page(ui, 560.0, |ui| {
            let step_menu = matches!(self.step, Step::Menu);
            if menu::header(ui, t, &t.text("online-title", None), &t.text("online-subtitle", None), true) {
                if step_menu {
                    navigation = Navigation::Opening;
                } else {
                    self.step = Step::Menu;
                }
            }
            if net::relay_url().is_none() {
                menu::error(ui, &t.text("online-error-no-relay", None));
                return;
            }
            if let Some(e) = self.error.as_ref().filter(|e| !e.is_empty()) {
                menu::error(ui, e);
            }
            match &mut self.step {
                Step::Menu => {
                    if self.auto && self.code.len() == 6 && self.named() && self.error.is_none() {
                        self.auto = false;
                        let code = self.code.clone();
                        self.enter(&ctx, &code, "", None, t);
                        return;
                    }
                }
                Step::Settings(_) => {
                    self.settings(ui, t, &ctx);
                    return;
                }
                Step::Creating(..) | Step::Hosting(..) | Step::Joining(..) => {
                    // the career comes in pieces of half a megabyte
                    let progress = if let Step::Joining(_, online) = &self.step { online.assembler.progress() } else { None };
                    let text = match progress {
                        Some((have, total)) => t.text("online-receiving", Some(&args([("have", have.div_ceil(2).to_string()), ("total", total.div_ceil(2).to_string())]))),
                        None => t.text("online-connecting", None),
                    };
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(text);
                    });
                    if let Some((have, total)) = progress {
                        ui.add_space(6.0);
                        ui.add(egui::ProgressBar::new(have as f32 / total.max(1) as f32).desired_width(320.0));
                    }
                    // what a player waits for: a host who is away, or one who does not answer
                    let hint = match &self.step {
                        Step::Joining(_, online) if online.host_away => Some("online-wait-host-away"),
                        Step::Joining(_, online) if online.conn.peer != 0 && progress.is_none() && self.waited() > SLOW => Some("online-wait-host-silent"),
                        _ => None,
                    };
                    if let Some(key) = hint {
                        ui.add_space(8.0);
                        ui.label(RichText::new(t.text(key, None)).font(theme::regular(12.0)).color(theme::MUTED));
                    }
                    ui.add_space(12.0);
                    if controls::button(ui, &t.text("dialog-cancel", None), Kind::Secondary, true).clicked() {
                        self.step = match std::mem::replace(&mut self.step, Step::Menu) {
                            Step::Creating(career, _) | Step::Hosting(career, _) => Step::Settings(career),
                            _ => Step::Menu,
                        };
                    }
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    return;
                }
            }
            self.name(ui, t);
            ui.add_space(12.0);
            self.create(ui, t, files, &mut navigation);
            ui.add_space(12.0);
            self.join(ui, t, &ctx, files);
            ui.add_space(12.0);
            self.public(ui, t, &ctx, files);
        });
        navigation
    }

    fn name(&mut self, ui: &mut egui::Ui, t: &Translator) {
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            menu::field_label(ui, &t.text("online-your-name", None));
            let response = ui.add(egui::TextEdit::singleline(&mut self.identity.name).desired_width(240.0).char_limit(24));
            if response.lost_focus() || response.changed() {
                self.identity.save();
            }
            ui.label(RichText::new(t.text("online-your-name-detail", None)).font(theme::regular(11.0)).color(theme::MUTED));
        });
    }

    /// Seconds since the wait for the relay or the host started.
    fn waited(&self) -> f64 {
        crate::online::clock() - self.since
    }

    fn named(&self) -> bool {
        !self.identity.name.trim().is_empty()
    }

    fn create(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, navigation: &mut Navigation) {
        menu::section(ui, &t.text("online-create", None));
        if menu::row(ui, menu::Glyph::Ball, &t.text("online-new-game", None), &t.text("online-new-game-detail", None), true, self.named()).clicked() {
            *navigation = Navigation::NewOnlineGame;
        }
        let saves: Vec<(PathBuf, SaveMeta)> = self.saves.iter().filter(|(_, m)| !m.online.as_ref().is_some_and(|o| o.copy)).take(6).cloned().collect();
        for (path, meta) in saves {
            let detail = t.text("online-open-career-detail", Some(&args([("club", meta.club.clone()), ("season", meta.season.to_string())])));
            let title = meta.online.as_ref().map(|o| o.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| meta.coach.clone());
            if menu::row(ui, menu::Glyph::Folder, &t.text("online-open-career", Some(&args([("name", title)]))), &detail, false, self.named()).clicked() {
                match Career::open(&path, files) {
                    Ok(career) => {
                        self.title = career.online.as_ref().map(|o| o.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| default_title(&career));
                        self.listed = career.online.as_ref().is_some_and(|o| o.listed);
                        self.step = Step::Settings(Box::new(career));
                    }
                    Err(e) => self.error = Some(format!("{e:?}")),
                }
            }
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context) {
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            menu::panel_title(ui, &t.text("online-room-settings", None), |_| {});
            menu::field_label(ui, &t.text("online-room-name", None));
            ui.add(egui::TextEdit::singleline(&mut self.title).desired_width(300.0).char_limit(40));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if menu::check(ui, self.listed, true).clicked() {
                    self.listed = !self.listed;
                }
                ui.label(t.text("online-room-listed", None));
            });
            ui.add_space(8.0);
            menu::field_label(ui, &t.text("online-room-password", None));
            ui.add(egui::TextEdit::singleline(&mut self.room_password).desired_width(200.0).char_limit(40).password(true));
            ui.label(RichText::new(t.text("online-room-password-detail", None)).font(theme::regular(11.0)).color(theme::MUTED));
            ui.add_space(12.0);
            let ready = !self.title.trim().is_empty() && self.named();
            if (controls::button(ui, &t.text("online-open-room", None), Kind::Primary, ready).clicked() || (self.auto && ready))
                && let Step::Settings(career) = std::mem::replace(&mut self.step, Step::Menu)
            {
                let request = net::RoomRequest {
                    key: self.identity.key.clone(),
                    code: career.online.as_ref().map(|o| o.code.clone()).unwrap_or_default(),
                    title: self.title.trim().to_owned(),
                    listed: self.listed,
                    password: self.room_password.clone(),
                    version: env!("CARGO_PKG_VERSION").to_owned(),
                };
                match net::create_room(ctx, &request) {
                    Ok(pending) => {
                        self.error = None;
                        self.since = crate::online::clock();
                        self.step = Step::Creating(career, pending);
                    }
                    Err(e) => {
                        self.error = Some(t.text("online-error-relay", Some(&args([("reason", e)]))));
                        self.step = Step::Settings(career);
                    }
                }
            }
        });
    }

    fn join(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context, files: &GameFiles) {
        menu::section(ui, &t.text("online-join", None));
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    menu::field_label(ui, &t.text("online-code", None));
                    let edit = egui::TextEdit::singleline(&mut self.code).desired_width(120.0).char_limit(6).font(theme::bold(16.0));
                    ui.add(edit);
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    menu::field_label(ui, &t.text("online-password", None));
                    ui.add(egui::TextEdit::singleline(&mut self.password).desired_width(140.0).password(true));
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.add_space(18.0);
                    let ready = self.code.trim().len() == 6 && self.named();
                    if controls::button(ui, &t.text("online-enter", None), Kind::Primary, ready).clicked() {
                        let code = self.code.trim().to_uppercase();
                        let password = self.password.clone();
                        self.enter(ctx, &code, &password, None, t);
                    }
                });
            });
        });
        // the rooms he has a copy of: their copy opens the room again
        let copies: Vec<(PathBuf, SaveMeta)> = self.saves.iter().filter(|(_, m)| m.online.as_ref().is_some_and(|o| o.copy)).take(4).cloned().collect();
        // the width comes from the page's column, once: rows sized by what is left would grow
        let row_width = ui.available_width() - 140.0;
        for (path, meta) in copies {
            let Some(o) = meta.online.clone() else { continue };
            let club = if meta.club.is_empty() { t.text("online-no-club", None) } else { meta.club.clone() };
            let detail = t.text("online-back-detail", Some(&args([("club", club), ("code", o.code.clone())])));
            ui.horizontal(|ui| {
                ui.allocate_ui(egui::vec2(row_width, 60.0), |ui| {
                    ui.set_width(row_width);
                    if menu::row(ui, menu::Glyph::Play, &t.text("online-back", Some(&args([("name", o.title.clone())]))), &detail, false, self.named()).clicked() {
                        let career = Career::open(&path, files).ok().map(Box::new);
                        let password = self.password.clone();
                        self.enter(ctx, &o.code, &password, career, t);
                    }
                });
                if controls::button(ui, &t.text("online-duplicate", None), Kind::Secondary, true).on_hover_text(t.text("online-duplicate-tip", None)).clicked() {
                    match duplicate_as_solo(&path, files) {
                        Ok(()) => {
                            self.saves = own_saves();
                            crate::notices::push(crate::notices::Notice::new(crate::notices::Kind::Info, crate::notices::Text::key("online-duplicated")));
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
            });
        }
    }

    fn enter(&mut self, ctx: &egui::Context, code: &str, password: &str, copy: Option<Box<Career>>, t: &Translator) {
        match Connection::open(ctx, code, &self.identity.key, &self.identity.name, password, false) {
            Ok(conn) => {
                let player = Player::new(self.identity.key.clone(), self.identity.name.trim().to_owned());
                let mut online = Online::joining(conn, player, code.to_owned());
                online.identity = self.identity.clone();
                online.password = password.to_owned();
                self.error = None;
                self.since = crate::online::clock();
                self.step = Step::Joining(copy, Box::new(online));
            }
            Err(e) => self.error = Some(t.text("online-error-relay", Some(&args([("reason", e)])))),
        }
    }

    fn public(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context, _files: &GameFiles) {
        menu::section(ui, &t.text("online-public", None));
        let empty = self.rooms.is_none() && self.listings.is_empty();
        ui.horizontal(|ui| {
            if controls::compact_button(ui, &t.text("online-refresh", None), Kind::Secondary, self.rooms.is_none()).clicked() {
                self.rooms = net::list_rooms(ctx);
            }
            if empty {
                ui.label(RichText::new(t.text("online-public-empty", None)).font(theme::regular(12.0)).color(theme::MUTED));
            }
        });
        ui.add_space(6.0);
        if empty {
            return;
        }
        let version = env!("CARGO_PKG_VERSION");
        let mut chosen = None;
        for room in &self.listings {
            let detail = t.text(
                "online-public-detail",
                Some(&args([("host", room.host.clone()), ("players", room.players.to_string()), ("coaches", room.coaches.to_string()), ("max", brasfoot_online::protocol::MAX_COACHES.to_string())])),
            );
            let title = if room.password { t.text("online-public-locked", Some(&args([("name", room.title.clone())]))) } else { room.title.clone() };
            let same = room.version == version;
            let detail = if same { detail } else { t.text("online-public-other-version", Some(&args([("version", room.version.clone())]))) };
            if menu::row(ui, menu::Glyph::Play, &title, &detail, false, same && self.named()).clicked() {
                chosen = Some(room.code.clone());
            }
        }
        if let Some(code) = chosen {
            self.code = code.clone();
            let password = self.password.clone();
            self.enter(ctx, &code, &password, None, t);
        }
    }
}

/// "<club> de <coach>": the room's name the host starts with.
fn default_title(career: &Career) -> String {
    let club = career.human_club().map(|c| career.world.club(c).name.clone()).unwrap_or_default();
    let coach = career.my_coach().map(|c| career.world.coach(c).name.clone()).unwrap_or_default();
    if club.is_empty() { coach } else { format!("{club} · {coach}") }
}

/// A copy of a room's career as a career of his own, to play alone; the room's copy stays.
fn duplicate_as_solo(path: &std::path::Path, files: &GameFiles) -> Result<(), String> {
    let mut career = Career::open(path, files).map_err(|e| format!("{e:?}"))?;
    // his coach first: the solo career plays as him
    let key = Identity::load().key;
    let mine = career.online.as_ref().and_then(|o| o.members.iter().find(|m| m.key == key)).and_then(|m| m.coach).map(brasfoot_model::ids::CoachId);
    if let Some(mine) = mine {
        let humans = &mut career.world.game.human_coaches;
        humans.retain(|&c| c != mine);
        humans.insert(0, mine);
    }
    let name = career.my_coach().map(|c| career.world.coach(c).name.clone()).unwrap_or_default();
    career.online = None;
    career.me = None;
    career.path = crate::career::free_save_path(&name);
    career.save(None)
}

/// The room code of the invite link that opened the site (`?sala=CODE`).
pub fn url_room() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let search = web_sys::window()?.location().search().ok()?;
        let code = search.trim_start_matches('?').split('&').find_map(|kv| kv.strip_prefix("sala="))?;
        let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase();
        (code.len() == 6).then_some(code)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("BF_ROOM").ok().filter(|c| c.len() == 6)
    }
}
