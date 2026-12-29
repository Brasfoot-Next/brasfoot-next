//! "Multijogador" (`docs/online.md`): the player's name, joining a room (by code, from his own
//! room copies or from the public list), and opening a room (a new career or an existing one).

use std::path::PathBuf;

use brasfoot_i18n::{Translator, args};
use brasfoot_online::protocol::RoomState;
use brasfoot_online::session::Player;
use brasfoot_persistence::native::SaveMeta;
use eframe::egui::{self, Color32, RichText, Stroke, vec2};

use crate::Navigation;
use crate::career::{Career, own_saves};
use crate::format;
use crate::game_files::GameFiles;
use crate::glyphs;
use crate::online::identity::Identity;
use crate::online::net::{self, Connection, Listing, Pending};
use crate::online::{Happening, Online};
use crate::screens::controls::{self, Kind};
use crate::screens::menu;
use crate::screens::widgets;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Join,
    Host,
}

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
    tab: Tab,
    step: Step,
    identity: Identity,
    code: String,
    password: String,
    /// Set when the player clicks a password-protected room without a password typed yet.
    focus_password: bool,
    password_prompt: Option<String>,
    title: String,
    listed: bool,
    room_password: String,
    rooms: Option<Pending<Vec<Listing>>>,
    listings: Vec<Listing>,
    public_loaded: bool,
    public_error: Option<String>,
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
            tab: Tab::Join,
            step: Step::Menu,
            code: String::new(),
            password: String::new(),
            focus_password: false,
            password_prompt: None,
            title: String::new(),
            listed: false,
            room_password: String::new(),
            rooms: None,
            listings: Vec::new(),
            public_loaded: false,
            public_error: None,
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
        screen.tab = Tab::Join;
        screen.code = code.to_uppercase();
        screen
    }

    /// The settings of a room for a career just made ("Novo jogo online").
    pub fn host(career: Career) -> Self {
        let mut screen = MultiplayerScreen::new();
        screen.tab = Tab::Host;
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
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            match self.step {
                Step::Menu => return Navigation::Opening,
                Step::Settings(_) => self.step = Step::Menu,
                Step::Creating(..) | Step::Hosting(..) | Step::Joining(..) => {
                    self.cancel_wait();
                }
            }
        }
        if let Some(pending) = &self.rooms
            && let Some(result) = net::take(pending)
        {
            self.rooms = None;
            match result {
                Ok(list) => {
                    self.listings = list;
                    self.public_error = None;
                }
                Err(e) => {
                    self.public_error = Some(t.text("online-error-relay", Some(&args([("reason", e)]))));
                }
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
        menu::page(ui, 660.0, |ui| {
            let step_menu = matches!(self.step, Step::Menu);
            if menu::header(ui, t, &t.text("online-title", None), &t.text("online-subtitle", None), true) {
                if step_menu {
                    navigation = Navigation::Opening;
                } else {
                    self.cancel_wait();
                }
            }
            if net::relay_url().is_none() {
                menu::error(ui, &t.text("online-error-no-relay", None));
                return;
            }
            if let Some(e) = self.error.as_ref().filter(|e| !e.is_empty()) {
                menu::error(ui, e);
            }
            match &self.step {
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
                    self.waiting(ui, t, &ctx);
                    return;
                }
            }

            self.identity_bar(ui, t);
            ui.add_space(14.0);
            let tabs = [t.text("online-tab-join", None), t.text("online-tab-host", None)];
            let active = match self.tab {
                Tab::Join => 0,
                Tab::Host => 1,
            };
            if let Some(picked) = controls::segmented(ui, &tabs, active) {
                self.tab = if picked == 0 { Tab::Join } else { Tab::Host };
                self.error = None;
            }
            ui.add_space(14.0);

            match self.tab {
                Tab::Join => {
                    if !self.public_loaded && !self.auto {
                        self.public_loaded = true;
                        self.rooms = net::list_rooms(&ctx);
                    }
                    self.join_by_code(ui, t, &ctx);
                    self.room_copies(ui, t, &ctx, files);
                    ui.add_space(12.0);
                    self.public_rooms(ui, t, &ctx);
                }
                Tab::Host => {
                    self.host_tab(ui, t, files, &mut navigation);
                }
            }
            ui.add_space(28.0);
        });
        navigation
    }

    fn cancel_wait(&mut self) {
        self.step = match std::mem::replace(&mut self.step, Step::Menu) {
            Step::Creating(career, _) | Step::Hosting(career, _) => Step::Settings(career),
            _ => Step::Menu,
        };
    }

    /// Compact single-row profile bar: nickname input + clear status hint.
    fn identity_bar(&mut self, ui: &mut egui::Ui, t: &Translator) {
        let named = self.named();
        let border = if named { theme::BORDER } else { theme::WARN.gamma_multiply(0.6) };
        egui::Frame::new()
            .fill(theme::PANEL)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (badge, _) = ui.allocate_exact_size(vec2(34.0, 34.0), egui::Sense::hover());
                    let badge_color = if named { theme::ACCENT } else { theme::WARN };
                    ui.painter().rect_filled(badge, 8.0, badge_color.gamma_multiply(0.18));
                    widgets::paint_glyph(ui.painter(), badge.shrink(8.0), glyphs::COACHES, badge_color);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(t.text("online-your-name", None)).font(theme::bold(13.0)).color(theme::TEXT));
                        if named {
                            let hint = ui.label(RichText::new(t.text("online-your-name-saved", None)).font(theme::regular(11.5)).color(theme::MUTED));
                            hint.on_hover_text(t.text("online-your-name-detail", None));
                        } else {
                            ui.label(RichText::new(t.text("online-your-name-required", None)).font(theme::regular(11.5)).color(theme::WARN));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let edit = egui::TextEdit::singleline(&mut self.identity.name)
                            .desired_width(200.0)
                            .char_limit(24)
                            .font(theme::regular(13.0))
                            .margin(vec2(10.0, 7.0))
                            .hint_text(t.text("online-your-name-hint", None));
                        let response = ui.add(edit);
                        if response.lost_focus() || response.changed() {
                            self.identity.save();
                        }
                    });
                });
            });
    }

    fn waiting(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context) {
        let progress = if let Step::Joining(_, online) = &self.step { online.assembler.progress() } else { None };
        let text = match progress {
            Some((have, total)) => t.text("online-receiving", Some(&args([("have", have.div_ceil(2).to_string()), ("total", total.div_ceil(2).to_string())]))),
            None => t.text("online-connecting", None),
        };
        let hint = match &self.step {
            Step::Joining(_, online) if online.host_away => Some("online-wait-host-away"),
            Step::Joining(_, online) if online.conn.peer != 0 && progress.is_none() && self.waited() > SLOW => Some("online-wait-host-silent"),
            _ => None,
        };
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add_space(6.0);
                ui.label(RichText::new(text).font(theme::bold(14.0)));
            });
            if let Some((have, total)) = progress {
                ui.add_space(10.0);
                ui.add(egui::ProgressBar::new(have as f32 / total.max(1) as f32).desired_width(ui.available_width()));
            }
            if let Some(key) = hint {
                ui.add_space(8.0);
                ui.label(RichText::new(t.text(key, None)).font(theme::regular(12.0)).color(theme::MUTED));
            }
            ui.add_space(14.0);
            if controls::button(ui, &t.text("dialog-cancel", None), Kind::Secondary, true).clicked() {
                self.cancel_wait();
            }
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    /// Seconds since the wait for the relay or the host started.
    fn waited(&self) -> f64 {
        crate::online::clock() - self.since
    }

    fn named(&self) -> bool {
        !self.identity.name.trim().is_empty()
    }

    fn join_by_code(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context) {
        menu::panel().show(ui, |ui| {
            let inner = ui.available_width();
            ui.set_width(inner);
            menu::panel_title(ui, &t.text("online-join-code", None), |ui| {
                ui.label(RichText::new(t.text("online-code-length", None)).font(theme::regular(11.5)).color(theme::MUTED));
            });
            let code_w = 136.0;
            let btn_w = 112.0;
            let gap = 8.0;
            let pw_w = (inner - code_w - btn_w - gap * 2.0).max(120.0);
            let mut submit = false;
            let ready = self.code.trim().len() == 6 && self.named();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let code_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.code)
                        .desired_width(code_w)
                        .char_limit(6)
                        .font(theme::bold(14.0))
                        .margin(vec2(10.0, 8.0))
                        .hint_text(t.text("online-code-hint", None)),
                );
                if code_resp.changed() {
                    let upper = self.code.to_uppercase();
                    if upper != self.code {
                        self.code = upper;
                    }
                    self.password_prompt = None;
                }
                let pw_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.password)
                        .desired_width(pw_w)
                        .char_limit(40)
                        .font(theme::regular(14.0))
                        .margin(vec2(10.0, 8.0))
                        .password(true)
                        .hint_text(t.text("online-password-hint", None)),
                );
                if self.focus_password {
                    pw_resp.request_focus();
                    self.focus_password = false;
                }
                let enter_pressed = (code_resp.lost_focus() || pw_resp.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let btn = ui.allocate_ui(vec2(btn_w, 34.0), |ui| controls::wide_button(ui, &t.text("online-enter", None), Kind::Primary, ready)).inner;
                if (btn.clicked() || enter_pressed) && ready {
                    submit = true;
                }
            });
            if let Some(code) = &self.password_prompt {
                ui.add_space(6.0);
                ui.label(RichText::new(t.text("online-password-prompt", Some(&args([("code", code.clone())])))).font(theme::regular(12.0)).color(theme::WARN));
            }
            if submit {
                let code = self.code.trim().to_uppercase();
                let password = self.password.clone();
                self.password_prompt = None;
                self.enter(ctx, &code, &password, None, t);
            }
        });
    }

    /// Copies of rooms the player already joined; omitted completely when there are none.
    fn room_copies(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context, files: &GameFiles) {
        let copies: Vec<(PathBuf, SaveMeta)> = self.saves.iter().filter(|(_, m)| m.online.as_ref().is_some_and(|o| o.copy)).cloned().collect();
        if copies.is_empty() {
            return;
        }
        ui.add_space(12.0);
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            menu::panel_title(ui, &t.text("online-your-rooms", None), |ui| {
                pill(ui, &copies.len().to_string(), theme::ACCENT);
            });
            let mut enter_copy: Option<(String, Option<Box<Career>>)> = None;
            let mut duplicate_path: Option<PathBuf> = None;
            for (i, (path, meta)) in copies.iter().enumerate() {
                let Some(o) = meta.online.as_ref() else { continue };
                if i > 0 {
                    ui.add_space(6.0);
                }
                let club = if meta.club.is_empty() { t.text("online-no-club", None) } else { meta.club.clone() };
                let detail = t.text("online-back-detail", Some(&args([("club", club), ("code", o.code.clone())])));
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&o.title).font(theme::bold(14.0)).color(theme::TEXT));
                            ui.label(RichText::new(&detail).font(theme::regular(12.0)).color(theme::MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if controls::compact_button(ui, &t.text("online-rejoin", None), Kind::Primary, self.named()).clicked() {
                                let career = Career::open(path, files).ok().map(Box::new);
                                enter_copy = Some((o.code.clone(), career));
                            }
                            if controls::compact_button(ui, &t.text("online-duplicate", None), Kind::Secondary, true)
                                .on_hover_text(t.text("online-duplicate-tip", None))
                                .clicked()
                            {
                                duplicate_path = Some(path.clone());
                            }
                        });
                    });
                });
            }
            if let Some((code, career)) = enter_copy {
                let password = self.password.clone();
                self.enter(ctx, &code, &password, career, t);
            }
            if let Some(path) = duplicate_path {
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

    fn public_rooms(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context) {
        let loading = self.rooms.is_some();
        let count = self.listings.len();
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            menu::panel_title(ui, &t.text("online-public", None), |ui| {
                if icon_compact_button(ui, glyphs::REFRESH, &t.text("online-refresh", None), !loading).clicked() {
                    self.public_error = None;
                    self.rooms = net::list_rooms(ctx);
                }
                if loading {
                    ui.add_space(4.0);
                    ui.spinner();
                } else if count > 0 {
                    ui.add_space(6.0);
                    pill(ui, &t.text("online-public-count", Some(&args([("count", count)]))), theme::GOOD);
                }
            });

            if loading && self.listings.is_empty() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.add_space(4.0);
                    ui.label(RichText::new(t.text("online-public-loading", None)).font(theme::regular(12.5)).color(theme::MUTED));
                });
                return;
            }
            if let Some(err) = &self.public_error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).font(theme::regular(12.5)).color(theme::TEXT_RED));
                return;
            }
            if self.listings.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(t.text("online-public-none", None)).font(theme::regular(12.5)).color(theme::MUTED));
                return;
            }

            let version = env!("CARGO_PKG_VERSION");
            let mut chosen: Option<(String, bool)> = None;
            for (i, room) in self.listings.iter().enumerate() {
                if i > 0 {
                    ui.add_space(6.0);
                }
                let same = room.version == version;
                let coaches_text = t.text("online-public-coaches", Some(&args([("coaches", room.coaches.to_string()), ("max", brasfoot_online::protocol::MAX_COACHES.to_string())])));
                let players_text = t.text("online-public-players", Some(&args([("players", room.players as i64)])));
                let meta_line = if same {
                    format!("{} · {coaches_text} · {players_text}", room.host)
                } else {
                    t.text("online-public-other-version", Some(&args([("version", room.version.clone())])))
                };
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&room.title).font(theme::bold(14.0)).color(if same { theme::TEXT } else { theme::MUTED }));
                                if room.password {
                                    icon_pill(ui, glyphs::LOCK, &t.text("online-public-password-badge", None), theme::WARN);
                                }
                            });
                            ui.label(RichText::new(&meta_line).font(theme::regular(12.0)).color(if same { theme::MUTED } else { theme::TEXT_RED }));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if controls::compact_button(ui, &t.text("online-enter", None), Kind::Primary, same && self.named()).clicked() {
                                chosen = Some((room.code.clone(), room.password));
                            }
                        });
                    });
                });
            }
            if let Some((code, locked)) = chosen {
                self.code = code.clone();
                if locked && self.password.is_empty() {
                    self.focus_password = true;
                    self.password_prompt = Some(code);
                } else {
                    let password = self.password.clone();
                    self.password_prompt = None;
                    self.enter(ctx, &code, &password, None, t);
                }
            }
        });
    }

    fn host_tab(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, navigation: &mut Navigation) {
        if menu::row(ui, menu::Glyph::Ball, &t.text("online-new-game", None), &t.text("online-new-game-detail", None), true, self.named()).clicked() {
            *navigation = Navigation::NewOnlineGame;
        }
        ui.add_space(6.0);

        let saves: Vec<(PathBuf, SaveMeta)> = self.saves.iter().filter(|(_, m)| !m.online.as_ref().is_some_and(|o| o.copy)).cloned().collect();
        let count = saves.len();
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            menu::panel_title(ui, &t.text("online-host-saved", None), |ui| {
                if count > 0 {
                    pill(ui, &t.text("online-host-saved-count", Some(&args([("count", count)]))), theme::MUTED);
                }
            });
            if saves.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(t.text("online-host-saved-empty", None)).font(theme::regular(12.5)).color(theme::MUTED));
                return;
            }
            let named = self.named();
            let mut opened: Option<PathBuf> = None;
            let open_action = t.text("online-host-open-action", None);
            let online_badge = t.text("online-host-online-badge", None);
            egui::ScrollArea::vertical().id_salt("online-host-saves").max_height(340.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (i, (path, meta)) in saves.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(6.0);
                    }
                    let is_online = meta.online.is_some();
                    let primary_title = meta
                        .online
                        .as_ref()
                        .map(|o| o.title.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| if meta.club.is_empty() { meta.coach.clone() } else { meta.club.clone() });
                    let date = format::iso_date_medium(t, &meta.date);
                    let detail = t.text(
                        "online-host-career-detail",
                        Some(&args([("coach", meta.coach.clone()), ("season", meta.season.to_string()), ("date", date)])),
                    );
                    if save_row(ui, &primary_title, &detail, is_online.then_some(online_badge.as_str()), &open_action, named).clicked() {
                        opened = Some(path.clone());
                    }
                }
            });
            if let Some(path) = opened {
                match Career::open(&path, files) {
                    Ok(career) => {
                        self.title = career.online.as_ref().map(|o| o.title.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| default_title(&career));
                        self.listed = career.online.as_ref().is_some_and(|o| o.listed);
                        self.error = None;
                        self.step = Step::Settings(Box::new(career));
                    }
                    Err(e) => self.error = Some(format!("{e:?}")),
                }
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context) {
        let career_summary = if let Step::Settings(career) = &self.step {
            let club = career.human_club().map(|c| career.world.club(c).name.clone()).unwrap_or_default();
            let coach = career.my_coach().map(|c| career.world.coach(c).name.clone()).unwrap_or_default();
            let season = career.world.game.season;
            Some(t.text("online-settings-career", Some(&args([("club", club), ("coach", coach), ("season", season.to_string())]))))
        } else {
            None
        };
        if !self.named() {
            self.identity_bar(ui, t);
            ui.add_space(12.0);
        }
        menu::panel().show(ui, |ui| {
            let inner = ui.available_width();
            ui.set_width(inner);
            menu::panel_title(ui, &t.text("online-room-settings", None), |_| {});
            if let Some(summary) = career_summary {
                pill(ui, &summary, theme::ACCENT);
                ui.add_space(12.0);
            }
            let field_w = inner.min(360.0);
            menu::field_label(ui, &t.text("online-room-name", None));
            let title_resp = ui.add(
                egui::TextEdit::singleline(&mut self.title)
                    .desired_width(field_w)
                    .char_limit(40)
                    .font(theme::regular(13.5))
                    .margin(vec2(10.0, 8.0))
                    .hint_text(t.text("online-room-name-hint", None)),
            );
            ui.add_space(12.0);
            menu::check_row(ui, &mut self.listed, &t.text("online-room-listed", None), true);
            ui.add_space(12.0);
            menu::field_label(ui, &t.text("online-room-password", None));
            let pw_resp = ui.add(
                egui::TextEdit::singleline(&mut self.room_password)
                    .desired_width(field_w.min(260.0))
                    .char_limit(40)
                    .font(theme::regular(13.5))
                    .margin(vec2(10.0, 8.0))
                    .password(true)
                    .hint_text(t.text("online-room-password-hint", None)),
            );
            ui.add_space(4.0);
            ui.label(RichText::new(t.text("online-room-password-detail", None)).font(theme::regular(11.5)).color(theme::MUTED));
            ui.add_space(16.0);
            let ready = !self.title.trim().is_empty() && self.named();
            let enter_pressed = (title_resp.lost_focus() || pw_resp.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let mut open_room = false;
            let mut go_back = false;
            ui.horizontal(|ui| {
                if controls::button(ui, &t.text("online-open-room", None), Kind::Primary, ready).clicked() || ((self.auto || enter_pressed) && ready) {
                    open_room = true;
                }
                ui.add_space(6.0);
                if controls::button(ui, &t.text("menu-back", None), Kind::Secondary, true).clicked() {
                    go_back = true;
                }
            });
            if go_back {
                self.step = Step::Menu;
            } else if open_room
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
}

fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(12, 10))
}

fn pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.16))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(theme::bold(11.0)).color(color));
        });
}

fn icon_pill(ui: &mut egui::Ui, glyph: &str, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.16))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                widgets::icon_glyph(ui, glyph, 11.0, color);
                ui.label(RichText::new(text).font(theme::bold(11.0)).color(color));
            });
        });
}

/// Compact secondary button with a Phosphor glyph drawn in the icon font.
fn icon_compact_button(ui: &mut egui::Ui, glyph: &str, text: &str, enabled: bool) -> egui::Response {
    let color = if enabled { theme::TEXT } else { theme::MUTED };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::bold(12.5), color);
    let icon = 13.0;
    let size = vec2(galley.size().x + icon + 6.0 + 20.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let hovered = enabled && response.hovered();
    let p = ui.painter();
    p.rect_filled(rect, 7.0, if hovered { theme::CARD_HOVER } else { theme::CARD });
    p.rect_stroke(rect, 7.0, Stroke::new(1.0, if hovered { theme::GRID } else { theme::BORDER }), egui::StrokeKind::Inside);
    let icon_rect = egui::Rect::from_min_size(egui::pos2(rect.left() + 10.0, rect.center().y - icon / 2.0), vec2(icon, icon));
    widgets::paint_glyph(p, icon_rect, glyph, color);
    p.galley(egui::pos2(icon_rect.right() + 6.0, rect.center().y - galley.size().y / 2.0), galley, color);
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

/// A compact clickable row for a saved career inside the "Abrir uma sala" panel.
fn save_row(ui: &mut egui::Ui, title: &str, detail: &str, badge: Option<&str>, action: &str, enabled: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let hovered = enabled && response.hovered();
    let p = ui.painter();
    let fill = if !enabled {
        theme::PANEL
    } else if hovered {
        theme::CARD_HOVER
    } else {
        theme::CARD
    };
    let border = if hovered { theme::GRID } else { theme::BORDER };
    p.rect_filled(rect, 8.0, fill);
    p.rect_stroke(rect, 8.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);

    let icon_rect = egui::Rect::from_center_size(egui::pos2(rect.left() + 26.0, rect.center().y), vec2(30.0, 30.0));
    let accent = if badge.is_some() { theme::ACCENT } else { theme::MUTED };
    p.rect_filled(icon_rect, 7.0, accent.gamma_multiply(if enabled { 0.18 } else { 0.08 }));
    let glyph = if badge.is_some() { glyphs::USERS } else { glyphs::SAVE };
    widgets::paint_glyph(p, icon_rect.shrink(7.0), glyph, if enabled { accent } else { theme::MUTED });

    let action_color = if !enabled {
        theme::MUTED.gamma_multiply(0.5)
    } else if hovered {
        theme::ACCENT
    } else {
        theme::MUTED
    };
    let action_text = format!("{action} →");
    let action_galley = p.layout_no_wrap(action_text, theme::bold(12.0), action_color);
    let action_x = rect.right() - 14.0 - action_galley.size().x;
    p.galley(egui::pos2(action_x, rect.center().y - action_galley.size().y / 2.0), action_galley, action_color);

    let x = icon_rect.right() + 12.0;
    let max_w = (action_x - 12.0 - x).max(0.0);
    let ink = if enabled { theme::TEXT } else { theme::MUTED };

    let mut title_job = egui::text::LayoutJob::simple_singleline(title.to_owned(), theme::bold(13.5), ink);
    title_job.wrap = egui::text::TextWrapping::truncate_at_width(if badge.is_some() { (max_w - 64.0).max(0.0) } else { max_w });
    let title_galley = p.layout_job(title_job);
    let title_w = title_galley.size().x;
    let title_y = rect.center().y - 9.0 - title_galley.size().y / 2.0;
    p.galley(egui::pos2(x, title_y), title_galley, ink);

    if let Some(badge) = badge {
        let b_galley = p.layout_no_wrap(badge.to_owned(), theme::bold(10.0), theme::ACCENT);
        let b_rect = egui::Rect::from_min_size(egui::pos2(x + title_w + 8.0, rect.center().y - 9.0 - (b_galley.size().y + 4.0) / 2.0), b_galley.size() + vec2(10.0, 4.0));
        if b_rect.right() < action_x - 8.0 {
            p.rect_filled(b_rect, 4.0, theme::ACCENT.gamma_multiply(0.18));
            p.galley(b_rect.min + vec2(5.0, 2.0), b_galley, theme::ACCENT);
        }
    }

    let mut detail_job = egui::text::LayoutJob::simple_singleline(detail.to_owned(), theme::regular(11.5), theme::MUTED);
    detail_job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let detail_galley = p.layout_job(detail_job);
    p.galley(egui::pos2(x, rect.center().y + 10.0 - detail_galley.size().y / 2.0), detail_galley, theme::MUTED);

    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

/// "<club> · <coach>": the room's name the host starts with.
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
