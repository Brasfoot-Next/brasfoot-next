//! "Multijogador" (`docs/online.md`): Modern Multiplayer v2 Hub with 4 tabs (Salas Oficiais
//! Liga da Semana, Salas Privadas, Minhas Salas, Ranking Oficial), lightweight Official Account
//! login (Discord / email), and a 4-step configurable room creator (supports up to 20 coaches,
//! season limits, world vs playable club filters, random draw and create-your-own-club).

use std::path::PathBuf;

use neofoot_i18n::{Translator, args};
use neofoot_online::protocol::{MAX_COACHES, RoomState};
use neofoot_online::rules::{ClubSelectionMode, CompetitionScope, RoomFormat, RoomRules};
use neofoot_online::session::Player;
use neofoot_persistence::native::SaveMeta;
use eframe::egui::{self, Color32, RichText, Stroke, vec2};

use crate::Navigation;
use crate::career::{Career, own_saves};
use crate::format;
use crate::game_files::GameFiles;
use crate::glyphs;
use crate::layout::{self, Layout};
use crate::online::identity::{Identity, OfficialAccount};
use crate::online::net::{self, AuthReply, Connection, LeaderboardRow, Listing, OfficialCatalog, OfficialProfile, Pending};
use crate::online::{Happening, Online, unix_now};
use crate::screens::controls::{self, Kind};
use crate::screens::menu;
use crate::screens::modkit::{GOLD, GREEN};
use crate::screens::widgets::{self, ClubPicture};
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
enum HubTab {
    Official,
    Private,
    Mine,
    Ranking,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CreatorStep {
    Format,
    Clubs,
    Limits,
    Review,
}

enum Step {
    Menu,
    /// 4-step room creator for `career`.
    Settings(Box<Career>),
    /// Waiting for the relay/official server's room code.
    Creating(Box<Career>, Pending<String>),
    /// Waiting for official room slot allocation (`POST /official/join`).
    JoiningOfficial(Pending<String>),
    /// Connected as the host, waiting for the relay's welcome.
    Hosting(Box<Career>, Box<Online>),
    /// Connected as a player, waiting for the career.
    Joining(Option<Box<Career>>, Box<Online>),
}

pub struct MultiplayerScreen {
    tab: HubTab,
    step: Step,
    creator_step: CreatorStep,
    identity: Identity,
    code: String,
    password: String,
    focus_password: bool,
    password_prompt: Option<String>,
    title: String,
    listed: bool,
    room_password: String,
    rules: RoomRules,
    /// Private room creator helpers
    format_kind: u8, // 0 = Private manual, 1 = Private timer, 2 = Daily League, 3 = Lightning
    turn_minutes: u32,
    daily_rounds: u8,
    max_seasons_choice: u8, // 0 = Unlimited, 1 = 1, 2 = 2, 3 = 3, 4 = 5
    filter_country_idx: usize,
    filter_division_idx: usize,
    min_rep: i32,
    max_rep: i32,
    /// Official Hub state
    official_create_club: bool,
    catalog_pending: Option<Pending<OfficialCatalog>>,
    catalog: Option<OfficialCatalog>,
    catalog_loaded: bool,
    ranking_pending: Option<Pending<Vec<LeaderboardRow>>>,
    ranking: Vec<LeaderboardRow>,
    ranking_loaded: bool,
    profile_pending: Option<Pending<OfficialProfile>>,
    profile: Option<OfficialProfile>,
    profile_loaded: bool,
    /// Lightweight account auth modal state
    auth_open: bool,
    auth_register: bool,
    auth_email: String,
    auth_password: String,
    auth_handle: String,
    auth_pending: Option<Pending<AuthReply>>,
    auth_error: Option<String>,
    /// Public private rooms
    rooms: Option<Pending<Vec<Listing>>>,
    listings: Vec<Listing>,
    public_loaded: bool,
    public_error: Option<String>,
    error: Option<String>,
    saves: Vec<(PathBuf, SaveMeta)>,
    auto: bool,
    since: f64,
}

const SLOW: f64 = 10.0;
const GIVE_UP: f64 = 20.0;

const FEATURED_COUNTRIES: [(i32, &str); 9] = [
    (0, "Todos os países simulados"),
    (29, "Brasil"),
    (66, "Inglaterra"),
    (52, "Espanha"),
    (77, "Itália"),
    (5, "Alemanha"),
    (57, "França"),
    (11, "Argentina"),
    (112, "Portugal"),
];

const DIVISION_FILTERS: [(i32, &str); 5] = [
    (0, "Todas as divisões"),
    (1, "1ª Divisão (Série A)"),
    (2, "2ª Divisão (Série B)"),
    (3, "3ª Divisão (Série C)"),
    (4, "4ª Divisão (Série D)"),
];

impl Default for MultiplayerScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl MultiplayerScreen {
    pub fn new() -> Self {
        let identity = Identity::load();
        MultiplayerScreen {
            tab: HubTab::Official,
            step: Step::Menu,
            creator_step: CreatorStep::Format,
            code: String::new(),
            password: String::new(),
            focus_password: false,
            password_prompt: None,
            title: String::new(),
            listed: true,
            room_password: String::new(),
            rules: RoomRules::private_default(),
            format_kind: 0,
            turn_minutes: 3,
            daily_rounds: 6,
            max_seasons_choice: 1,
            filter_country_idx: 0,
            filter_division_idx: 0,
            min_rep: 1,
            max_rep: 6,
            official_create_club: false,
            catalog_pending: None,
            catalog: None,
            catalog_loaded: false,
            ranking_pending: None,
            ranking: Vec::new(),
            ranking_loaded: false,
            profile_pending: None,
            profile: None,
            profile_loaded: false,
            auth_open: false,
            auth_register: false,
            auth_email: String::new(),
            auth_password: String::new(),
            auth_handle: identity.name.clone(),
            auth_pending: None,
            auth_error: None,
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

    #[cfg(not(target_arch = "wasm32"))]
    pub fn automatic(career: Option<Career>) -> Option<Self> {
        let name = std::env::var("BF_NAME").ok();
        let mut screen = match (career, std::env::var("BF_HOST_ROOM").ok(), std::env::var("BF_ROOM").ok()) {
            (Some(career), Some(title), _) => {
                let mut screen = MultiplayerScreen::host(career);
                screen.title = title;
                screen.rules.use_lobby = false;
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
        screen.tab = HubTab::Private;
        screen.code = code.to_uppercase();
        screen
    }

    /// The 4-step room creator for a career just made ("Novo jogo online").
    pub fn host(career: Career) -> Self {
        let mut screen = MultiplayerScreen::new();
        screen.tab = HubTab::Private;
        screen.title = default_title(&career);
        screen.creator_step = CreatorStep::Format;
        screen.step = Step::Settings(Box::new(career));
        screen
    }

    fn open_as_host(&self, ctx: &egui::Context, code: &str) -> Result<Connection, String> {
        if self.auto {
            println!("BF_ROOM={code}");
        }
        Connection::open(ctx, code, &self.identity.key, &self.identity.name, "", true)
    }

    fn poll_async(&mut self, t: &Translator) {
        if let Some(pending) = &self.rooms
            && let Some(result) = net::take(pending)
        {
            self.rooms = None;
            match result {
                Ok(list) => {
                    self.listings = list;
                    self.public_error = None;
                }
                Err(e) => self.public_error = Some(t.text("online-error-relay", Some(&args([("reason", e)])))),
            }
        }
        if let Some(pending) = &self.catalog_pending
            && let Some(result) = net::take(pending)
        {
            self.catalog_pending = None;
            if let Ok(cat) = result {
                self.catalog = Some(cat);
            }
        }
        if let Some(pending) = &self.ranking_pending
            && let Some(result) = net::take(pending)
        {
            self.ranking_pending = None;
            if let Ok(rows) = result {
                self.ranking = rows;
            }
        }
        if let Some(pending) = &self.profile_pending
            && let Some(result) = net::take(pending)
        {
            self.profile_pending = None;
            if let Ok(prof) = result {
                self.profile = Some(prof);
            }
        }
        if let Some(pending) = &self.auth_pending
            && let Some(result) = net::take(pending)
        {
            self.auth_pending = None;
            match result {
                Ok(reply) => {
                    self.identity.account = Some(OfficialAccount {
                        id: reply.account_id,
                        handle: reply.handle.clone(),
                        provider: reply.provider,
                        token: reply.token,
                    });
                    if self.identity.name.trim().is_empty() {
                        self.identity.name = reply.handle;
                    }
                    self.identity.save();
                    self.auth_open = false;
                    self.auth_error = None;
                    self.profile_loaded = false;
                }
                Err(e) => self.auth_error = Some(e),
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) -> Navigation {
        let mut navigation = Navigation::Stay;
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.auth_open {
                self.auth_open = false;
            } else {
                match self.step {
                    Step::Menu => return Navigation::Opening,
                    Step::Settings(_) => self.step = Step::Menu,
                    Step::Creating(..) | Step::JoiningOfficial(..) | Step::Hosting(..) | Step::Joining(..) => {
                        self.cancel_wait();
                    }
                }
            }
        }

        self.poll_async(t);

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
                        let rules = self.build_rules();
                        let host = crate::online::host_session_with_rules(&career, &self.identity.key, &self.identity.name, self.title.trim(), rules);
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
            Step::JoiningOfficial(pending) => match net::take(&pending) {
                None if self.waited() > GIVE_UP => {
                    self.error = Some(t.text("online-error-no-answer", None));
                    Step::Menu
                }
                None => Step::JoiningOfficial(pending),
                Some(Ok(code)) => {
                    self.enter(&ctx, &code, "", None, t);
                    std::mem::replace(&mut self.step, Step::Menu)
                }
                Some(Err(e)) => {
                    self.error = Some(t.text("online-error-relay", Some(&args([("reason", e)]))));
                    Step::Menu
                }
            },
            Step::Hosting(mut career, mut online) => {
                let now = crate::online::clock();
                let (happenings, _) = online.poll(Some(&mut career), files, t, now);
                if let Some(Happening::Closed(why)) = happenings.into_iter().next() {
                    self.error = Some(why);
                    Step::Settings(career)
                } else if online.conn.is_host() {
                    let id = match &online.side {
                        crate::online::Side::Host(h) => Some(h.career_id.clone()),
                        _ => None,
                    };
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
                let started = matches!(&online.side, crate::online::Side::Player(p) if p.started());
                if let Some(career) = next.or_else(|| if started { copy.take() } else { None }) {
                    let title = online.room().map(|r: &RoomState| r.name.clone()).unwrap_or_default();
                    self.identity.remember(&online.code, &title);
                    navigation = Navigation::OpenOnline(career, online);
                    Step::Menu
                } else if self.error.is_some() {
                    Step::Menu
                } else if online.conn.peer == 0 && self.waited() > GIVE_UP {
                    self.error = Some(t.text("online-error-no-answer", None));
                    Step::Menu
                } else {
                    Step::Joining(copy, online)
                }
            }
            other => other,
        };

        let modern = layout::current() == Layout::Modern;
        let max_width = if modern { 940.0 } else { 680.0 };

        menu::page(ui, max_width, |ui| {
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
                    self.settings_wizard(ui, t, &ctx);
                    return;
                }
                Step::Creating(..) | Step::JoiningOfficial(..) | Step::Hosting(..) | Step::Joining(..) => {
                    self.waiting(ui, t, &ctx);
                    return;
                }
            }

            self.identity_and_account_bar(ui, t, &ctx);
            ui.add_space(12.0);

            let tab_labels = [
                t.text("online-hub-official", None),
                t.text("online-hub-private", None),
                t.text("online-hub-mine", None),
                t.text("online-hub-ranking", None),
            ];
            let active = match self.tab {
                HubTab::Official => 0,
                HubTab::Private => 1,
                HubTab::Mine => 2,
                HubTab::Ranking => 3,
            };
            if let Some(picked) = controls::segmented(ui, &tab_labels, active) {
                self.tab = match picked {
                    0 => HubTab::Official,
                    1 => HubTab::Private,
                    2 => HubTab::Mine,
                    _ => HubTab::Ranking,
                };
                self.error = None;
            }
            ui.add_space(14.0);

            match self.tab {
                HubTab::Official => self.official_tab(ui, t, &ctx, modern),
                HubTab::Private => self.private_tab(ui, t, &ctx, files, &mut navigation),
                HubTab::Mine => self.mine_tab(ui, t, &ctx, files),
                HubTab::Ranking => self.ranking_tab(ui, t, &ctx),
            }
            ui.add_space(28.0);
        });

        if self.auth_open {
            self.auth_modal(&ctx, t);
        }

        navigation
    }

    fn cancel_wait(&mut self) {
        self.step = match std::mem::replace(&mut self.step, Step::Menu) {
            Step::Creating(career, _) | Step::Hosting(career, _) => Step::Settings(career),
            _ => Step::Menu,
        };
    }

    fn identity_and_account_bar(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context) {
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
                    let (badge, _) = ui.allocate_exact_size(vec2(36.0, 36.0), egui::Sense::hover());
                    let badge_color = if self.identity.account.is_some() {
                        GOLD
                    } else if named {
                        theme::ACCENT
                    } else {
                        theme::WARN
                    };
                    ui.painter().rect_filled(badge, 8.0, badge_color.gamma_multiply(0.18));
                    widgets::paint_glyph(ui.painter(), badge.shrink(8.0), glyphs::COACHES, badge_color);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        if let Some(acc) = &self.identity.account {
                            let active_count = self.profile.as_ref().map_or(0, |p| p.active_rooms.len());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(t.text("online-hub-account-connected", Some(&args([("handle", acc.handle.clone())])))).font(theme::bold(13.0)).color(GOLD));
                                pill(ui, &t.text("online-hub-active-limit", Some(&args([("count", active_count.to_string())]))), theme::ACCENT);
                            });
                            ui.label(RichText::new(t.text("online-your-name-saved", None)).font(theme::regular(11.5)).color(theme::MUTED));
                        } else {
                            ui.label(RichText::new(t.text("online-your-name", None)).font(theme::bold(13.0)).color(theme::TEXT));
                            if named {
                                ui.label(RichText::new(t.text("online-hub-login-required", None)).font(theme::regular(11.5)).color(theme::MUTED));
                            } else {
                                ui.label(RichText::new(t.text("online-your-name-required", None)).font(theme::regular(11.5)).color(theme::WARN));
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.identity.account.is_some() {
                            if controls::compact_button(ui, &t.text("online-hub-logout", None), Kind::Secondary, true).clicked() {
                                self.identity.account = None;
                                self.identity.save();
                                self.profile = None;
                            }
                        } else {
                            if controls::compact_button(ui, &t.text("online-hub-login-email", None), Kind::Secondary, true).clicked() {
                                self.auth_open = true;
                                self.auth_handle = self.identity.name.clone();
                                self.auth_error = None;
                            }
                            if let Some(url) = net::discord_auth_url(&self.identity.key)
                                && controls::compact_button(ui, &t.text("online-hub-login-discord", None), Kind::Primary, true).clicked()
                            {
                                ctx.open_url(egui::OpenUrl::new_tab(url));
                            }
                        }
                        let edit = egui::TextEdit::singleline(&mut self.identity.name)
                            .desired_width(170.0)
                            .char_limit(24)
                            .font(theme::regular(13.0))
                            .margin(vec2(10.0, 6.0))
                            .hint_text(t.text("online-your-name-hint", None));
                        let response = ui.add(edit);
                        if response.lost_focus() || response.changed() {
                            self.identity.save();
                        }
                    });
                });
            });
    }

    /// Tab 1: Salas Oficiais (Liga da Semana + Liga Diária + Relâmpago).
    fn official_tab(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context, modern: bool) {
        if !self.catalog_loaded && !self.auto {
            self.catalog_loaded = true;
            self.catalog_pending = net::official_catalog(ctx);
        }
        if !self.profile_loaded
            && let Some(acc) = &self.identity.account
        {
            self.profile_loaded = true;
            self.profile_pending = net::official_profile(ctx, &acc.token);
        }

        let catalog = self.catalog.clone().unwrap_or_else(|| OfficialCatalog {
            week_id: "2027-W01-BRA".into(),
            league_name: "Brasileirão Série A".into(),
            country: 29,
            division: 1,
            ends_at_unix: unix_now() + 6 * 86_400,
            max_concurrent_rooms: 4,
            daily_rooms: Vec::new(),
            lightning_rooms: Vec::new(),
        });

        // Weekly Featured League Hero Banner
        egui::Frame::new()
            .fill(theme::CARD)
            .stroke(Stroke::new(1.2, GOLD.gamma_multiply(0.55)))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(18, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if modern {
                        let (pic, _) = ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::hover());
                        widgets::paint_club_picture(ui, pic, ClubPicture::Competition, true);
                        ui.add_space(10.0);
                    }
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            pill(ui, &t.text("online-hub-weekly-badge", None), GOLD);
                            pill(ui, &catalog.week_id, theme::ACCENT);
                        });
                        ui.add_space(2.0);
                        ui.label(RichText::new(&catalog.league_name).font(theme::bold(20.0)).color(Color32::WHITE));
                        let rem = (catalog.ends_at_unix - unix_now()).max(0);
                        let days = rem / 86_400;
                        let hours = (rem % 86_400) / 3600;
                        ui.label(
                            RichText::new(format!("Termina em {days}d {hours}h · Até 20 técnicos por sala · Database oficial"))
                                .font(theme::regular(12.0))
                                .color(theme::MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_compact_button(ui, glyphs::REFRESH, &t.text("online-refresh", None), self.catalog_pending.is_none()).clicked() {
                            self.catalog_pending = net::official_catalog(ctx);
                        }
                    });
                });
            });

        ui.add_space(10.0);
        menu::check_row(ui, &mut self.official_create_club, &format!("{} (personalize nome, escudo e estádio ao entrar)", t.text("online-hub-create-club-badge", None)), true);
        ui.add_space(10.0);

        let authed = self.identity.account.is_some();
        let mut join_format: Option<&'static str> = None;
        let mut join_code: Option<String> = None;

        ui.columns(2, |cols| {
            // Left card: Liga Diária (7 dias)
            menu::panel().show(&mut cols[0], |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if modern {
                        let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::hover());
                        widgets::paint_club_picture(ui, r, ClubPicture::Forecast, true);
                    }
                    ui.label(RichText::new(t.text("online-hub-daily-title", None)).font(theme::bold(15.0)).color(GOLD));
                });
                ui.add_space(4.0);
                ui.label(RichText::new(t.text("online-hub-daily-desc", None)).font(theme::regular(12.0)).color(theme::MUTED));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    pill(ui, "6 rodadas/dia", theme::ACCENT);
                    pill(ui, "38 rodadas = 7 dias", GREEN);
                    pill(ui, "AFK: 5 rodadas", theme::WARN);
                });
                ui.add_space(10.0);
                for room in &catalog.daily_rooms {
                    if let Some(code) = official_room_row(ui, room, authed && self.named(), t) {
                        join_code = Some(code);
                    }
                    ui.add_space(6.0);
                }
                if controls::wide_button(ui, &t.text("online-hub-join-official", None), Kind::Primary, authed && self.named()).clicked() {
                    join_format = Some("daily");
                }
                if !authed {
                    ui.add_space(4.0);
                    ui.label(RichText::new(t.text("online-hub-login-required", None)).font(theme::regular(11.0)).color(theme::WARN));
                }
            });

            // Right card: Sala Relâmpago (1 noite)
            menu::panel().show(&mut cols[1], |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if modern {
                        let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::hover());
                        widgets::paint_club_picture(ui, r, ClubPicture::Points, true);
                    }
                    ui.label(RichText::new(t.text("online-hub-lightning-title", None)).font(theme::bold(15.0)).color(theme::ACCENT));
                });
                ui.add_space(4.0);
                ui.label(RichText::new(t.text("online-hub-lightning-desc", None)).font(theme::regular(12.0)).color(theme::MUTED));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    pill(ui, "Timer 3 min", theme::ACCENT);
                    pill(ui, "Substituições 30s", GREEN);
                    pill(ui, "AFK: 3 rodadas", theme::WARN);
                });
                ui.add_space(10.0);
                for room in &catalog.lightning_rooms {
                    if let Some(code) = official_room_row(ui, room, authed && self.named(), t) {
                        join_code = Some(code);
                    }
                    ui.add_space(6.0);
                }
                if controls::wide_button(ui, &t.text("online-hub-join-official", None), Kind::Primary, authed && self.named()).clicked() {
                    join_format = Some("lightning");
                }
                if !authed {
                    ui.add_space(4.0);
                    ui.label(RichText::new(t.text("online-hub-login-required", None)).font(theme::regular(11.0)).color(theme::WARN));
                }
            });
        });

        if let Some(code) = join_code {
            self.enter(ctx, &code, "", None, t);
        } else if let Some(fmt) = join_format
            && let Some(acc) = self.identity.account.clone()
        {
            match net::join_official(ctx, &acc.token, fmt, self.official_create_club) {
                Ok(pending) => {
                    self.error = None;
                    self.since = crate::online::clock();
                    self.step = Step::JoiningOfficial(pending);
                }
                Err(e) => self.error = Some(t.text("online-error-relay", Some(&args([("reason", e)])))),
            }
        }
    }

    /// Tab 2: Salas Privadas (código + salas públicas + criar nova ou abrir carreira salva).
    fn private_tab(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context, files: &GameFiles, navigation: &mut Navigation) {
        if !self.public_loaded && !self.auto {
            self.public_loaded = true;
            self.rooms = net::list_rooms(ctx);
        }
        self.join_by_code(ui, t, ctx);
        ui.add_space(12.0);
        if menu::row(ui, menu::Glyph::Ball, &t.text("online-new-game", None), &t.text("online-new-game-detail", None), true, self.named()).clicked() {
            *navigation = Navigation::NewOnlineGame;
        }
        ui.add_space(12.0);
        self.public_rooms(ui, t, ctx);
        ui.add_space(12.0);
        self.host_saved_panel(ui, t, files);
    }

    /// Tab 3: Minhas Salas (salas oficiais ativas + cópias salvas locais).
    fn mine_tab(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context, files: &GameFiles) {
        if !self.profile_loaded
            && let Some(acc) = &self.identity.account
        {
            self.profile_loaded = true;
            self.profile_pending = net::official_profile(ctx, &acc.token);
        }
        if let Some(prof) = self.profile.clone() {
            menu::panel().show(ui, |ui| {
                ui.set_width(ui.available_width());
                menu::panel_title(ui, &t.text("online-hub-official", None), |ui| {
                    pill(ui, &t.text("online-hub-active-limit", Some(&args([("count", prof.active_rooms.len().to_string())]))), GOLD);
                });
                if prof.active_rooms.is_empty() {
                    ui.label(RichText::new("Você ainda não está em nenhuma Sala Oficial ativa.").font(theme::regular(12.5)).color(theme::MUTED));
                } else {
                    let mut enter_code = None;
                    for room in &prof.active_rooms {
                        if let Some(code) = official_room_row(ui, room, self.named(), t) {
                            enter_code = Some(code);
                        }
                        ui.add_space(6.0);
                    }
                    if let Some(code) = enter_code {
                        self.enter(ctx, &code, "", None, t);
                    }
                }
            });
            ui.add_space(12.0);
        }
        self.room_copies(ui, t, ctx, files);
    }

    /// Tab 4: Ranking Oficial + Sala de Troféus.
    fn ranking_tab(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context) {
        if !self.ranking_loaded && !self.auto {
            self.ranking_loaded = true;
            self.ranking_pending = net::official_ranking(ctx);
        }
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            menu::panel_title(ui, &t.text("online-hub-ranking", None), |ui| {
                if icon_compact_button(ui, glyphs::REFRESH, &t.text("online-refresh", None), self.ranking_pending.is_none()).clicked() {
                    self.ranking_pending = net::official_ranking(ctx);
                }
            });
            ui.label(RichText::new("Pontuação ponderada pela expectativa do clube: vencer com time menor vale mais pontos.").font(theme::regular(12.0)).color(theme::MUTED));
            ui.add_space(8.0);
            if self.ranking.is_empty() {
                ui.label(RichText::new("O ranking oficial será preenchido assim que as primeiras Salas Oficiais concluírem suas temporadas.").font(theme::regular(12.5)).color(theme::MUTED));
            } else {
                egui::ScrollArea::vertical().id_salt("official-ranking-list").max_height(320.0).show(ui, |ui| {
                    for row in &self.ranking {
                        card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let rank_color = match row.rank {
                                    1 => GOLD,
                                    2 => Color32::from_rgb(200, 208, 220),
                                    3 => Color32::from_rgb(205, 138, 82),
                                    _ => theme::MUTED,
                                };
                                ui.label(RichText::new(format!("#{}", row.rank)).font(theme::bold(14.0)).color(rank_color));
                                ui.add_space(8.0);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&row.handle).font(theme::bold(13.5)).color(theme::TEXT));
                                    ui.label(
                                        RichText::new(format!("{} · {} títulos · {} salas", row.best_club, row.titles, row.rooms_played))
                                            .font(theme::regular(11.5))
                                            .color(theme::MUTED),
                                    );
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    pill(ui, &format!("{} pts", row.score), GOLD);
                                });
                            });
                        });
                        ui.add_space(5.0);
                    }
                });
            }
        });

        if let Some(prof) = &self.profile
            && !prof.trophies.is_empty()
        {
            ui.add_space(12.0);
            menu::panel().show(ui, |ui| {
                ui.set_width(ui.available_width());
                menu::panel_title(ui, "Sua sala de troféus", |ui| {
                    pill(ui, &format!("{} títulos", prof.titles), GOLD);
                });
                for tr in &prof.trophies {
                    card_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            pill(ui, &format!("#{}", tr.position), if tr.position == 1 { GOLD } else { theme::ACCENT });
                            ui.label(RichText::new(format!("{} · {}", tr.league_name, tr.club_name)).font(theme::bold(13.0)));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(format!("+{} pts", tr.score)).font(theme::bold(12.5)).color(GREEN));
                            });
                        });
                    });
                    ui.add_space(4.0);
                }
            });
        }
    }

    fn auth_modal(&mut self, ctx: &egui::Context, t: &Translator) {
        let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
        let mut open = self.auth_open;
        let mut submit = false;
        crate::motion::dialog(ctx, "official-auth-modal", &mut open, vec2(420.0, 310.0), frame, |ui, _| {
            ui.label(RichText::new(if self.auth_register { "Criar conta oficial" } else { "Entrar na conta oficial" }).font(theme::bold(17.0)).color(GOLD));
            ui.label(RichText::new("Usada para reconectar de qualquer dispositivo nas Salas Oficiais e salvar seu ranking.").font(theme::regular(12.0)).color(theme::MUTED));
            ui.add_space(10.0);
            if let Some(err) = &self.auth_error {
                ui.label(RichText::new(err).font(theme::regular(12.0)).color(theme::TEXT_RED));
                ui.add_space(4.0);
            }
            if self.auth_register {
                menu::field_label(ui, "Apelido de técnico");
                ui.add(egui::TextEdit::singleline(&mut self.auth_handle).desired_width(360.0).char_limit(24));
                ui.add_space(6.0);
            }
            menu::field_label(ui, "E-mail");
            ui.add(egui::TextEdit::singleline(&mut self.auth_email).desired_width(360.0).char_limit(80));
            ui.add_space(6.0);
            menu::field_label(ui, "Senha");
            ui.add(egui::TextEdit::singleline(&mut self.auth_password).desired_width(360.0).password(true).char_limit(64));
            ui.add_space(12.0);
            let ready = !self.auth_email.trim().is_empty() && self.auth_password.len() >= 6 && self.auth_pending.is_none();
            ui.horizontal(|ui| {
                if controls::button(ui, if self.auth_register { "Criar conta" } else { "Entrar" }, Kind::Primary, ready).clicked() {
                    submit = true;
                }
                if controls::button(ui, if self.auth_register { "Já tenho conta" } else { "Criar nova conta" }, Kind::Secondary, true).clicked() {
                    self.auth_register = !self.auth_register;
                    self.auth_error = None;
                }
            });
            let _ = t;
        });
        self.auth_open = open;
        if submit {
            match net::auth_email(ctx, self.auth_email.trim(), &self.auth_password, self.auth_handle.trim(), self.auth_register) {
                Ok(p) => self.auth_pending = Some(p),
                Err(e) => self.auth_error = Some(e),
            }
        }
    }

    fn build_rules(&self) -> RoomRules {
        let mut r = self.rules.clone();
        r.format = match self.format_kind {
            1 => RoomFormat::Private { turn_seconds: Some(self.turn_minutes.max(1) * 60) },
            2 => RoomFormat::DailyLeague {
                rounds_per_day: self.daily_rounds.clamp(1, 8),
                schedule_hours_utc: vec![0, 2, 13, 16, 19, 22].into_iter().take(self.daily_rounds.clamp(1, 6) as usize).collect(),
            },
            3 => RoomFormat::Lightning { turn_seconds: self.turn_minutes.max(1) * 60, half_time_seconds: 30 },
            _ => RoomFormat::Private { turn_seconds: None },
        };
        r.max_seasons = match self.max_seasons_choice {
            1 => Some(1),
            2 => Some(2),
            3 => Some(3),
            4 => Some(5),
            _ => None,
        };
        let country = FEATURED_COUNTRIES.get(self.filter_country_idx).map_or(0, |c| c.0);
        let division = DIVISION_FILTERS.get(self.filter_division_idx).map_or(0, |d| d.0);
        r.club_filter.countries = if country > 0 { vec![country] } else { Vec::new() };
        r.club_filter.divisions = if division > 0 { vec![division] } else { Vec::new() };
        r.club_filter.min_reputation = (self.min_rep > 1).then_some(self.min_rep);
        r.club_filter.max_reputation = (self.max_rep < 6).then_some(self.max_rep);
        r
    }

    /// 4-step Modern room creator (`Formato -> Mundo e Clubes -> Limites -> Revisão`).
    fn settings_wizard(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context) {
        let career_summary = if let Step::Settings(career) = &self.step {
            let club = career.human_club().map(|c| career.world.club(c).name.clone()).unwrap_or_default();
            let coach = career.my_coach().map(|c| career.world.coach(c).name.clone()).unwrap_or_default();
            let season = career.world.game.season;
            Some(t.text("online-settings-career", Some(&args([("club", club), ("coach", coach), ("season", season.to_string())]))))
        } else {
            None
        };
        if !self.named() {
            self.identity_and_account_bar(ui, t, ctx);
            ui.add_space(12.0);
        }

        let step_labels = [
            t.text("online-rules-step-format", None),
            t.text("online-rules-step-clubs", None),
            t.text("online-rules-step-limits", None),
            t.text("online-rules-step-review", None),
        ];
        let step_idx = match self.creator_step {
            CreatorStep::Format => 0,
            CreatorStep::Clubs => 1,
            CreatorStep::Limits => 2,
            CreatorStep::Review => 3,
        };
        if let Some(picked) = controls::segmented(ui, &step_labels, step_idx) {
            self.creator_step = match picked {
                0 => CreatorStep::Format,
                1 => CreatorStep::Clubs,
                2 => CreatorStep::Limits,
                _ => CreatorStep::Review,
            };
        }
        ui.add_space(12.0);

        let mut open_room = false;
        let mut go_back = false;

        menu::panel().show(ui, |ui| {
            let inner = ui.available_width();
            ui.set_width(inner);
            menu::panel_title(ui, &t.text("online-room-settings", None), |ui| {
                if let Some(summary) = &career_summary {
                    pill(ui, summary, theme::ACCENT);
                }
            });

            match self.creator_step {
                CreatorStep::Format => {
                    let field_w = inner.min(400.0);
                    menu::field_label(ui, &t.text("online-room-name", None));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.title)
                            .desired_width(field_w)
                            .char_limit(40)
                            .font(theme::regular(13.5))
                            .margin(vec2(10.0, 8.0))
                            .hint_text(t.text("online-room-name-hint", None)),
                    );
                    ui.add_space(10.0);
                    menu::field_label(ui, "Ritmo da sala");
                    let formats = ["Privada (Pronto manual)", "Privada (Timer)", "Liga Diária", "Relâmpago"].map(str::to_owned);
                    if let Some(k) = controls::segmented(ui, &formats, self.format_kind as usize) {
                        self.format_kind = k as u8;
                    }
                    ui.add_space(8.0);
                    match self.format_kind {
                        1 | 3 => {
                            ui.horizontal(|ui| {
                                ui.label("Tempo máximo por rodada (min):");
                                ui.add(egui::Slider::new(&mut self.turn_minutes, 1..=15));
                            });
                        }
                        2 => {
                            ui.horizontal(|ui| {
                                ui.label("Rodadas fixas por dia:");
                                ui.add(egui::Slider::new(&mut self.daily_rounds, 1..=6));
                            });
                        }
                        _ => {}
                    }
                    ui.add_space(10.0);
                    menu::check_row(ui, &mut self.listed, &t.text("online-room-listed", None), true);
                    ui.add_space(8.0);
                    menu::field_label(ui, &t.text("online-room-password", None));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.room_password)
                            .desired_width(field_w.min(260.0))
                            .char_limit(40)
                            .font(theme::regular(13.5))
                            .margin(vec2(10.0, 8.0))
                            .password(true)
                            .hint_text(t.text("online-room-password-hint", None)),
                    );
                }
                CreatorStep::Clubs => {
                    menu::field_label(ui, "Seleção de clubes");
                    let sel_labels = [
                        t.text("online-rules-selection-free", None),
                        t.text("online-rules-selection-random", None),
                        t.text("online-rules-selection-custom", None),
                    ];
                    let sel_idx = match self.rules.selection {
                        ClubSelectionMode::FreePick => 0,
                        ClubSelectionMode::RandomDraw => 1,
                        ClubSelectionMode::CreateOwnClub { .. } => 2,
                    };
                    if let Some(p) = controls::segmented(ui, &sel_labels, sel_idx) {
                        self.rules.selection = match p {
                            0 => ClubSelectionMode::FreePick,
                            1 => ClubSelectionMode::RandomDraw,
                            _ => ClubSelectionMode::CreateOwnClub { balanced_squad: true },
                        };
                    }
                    if let ClubSelectionMode::CreateOwnClub { balanced_squad } = &mut self.rules.selection {
                        ui.add_space(6.0);
                        menu::check_row(ui, balanced_squad, &t.text("online-rules-balanced-squad", None), true);
                    }
                    ui.add_space(12.0);
                    menu::field_label(ui, &t.text("online-rules-filter-country", None));
                    egui::ComboBox::from_id_salt("rules-country-filter")
                        .selected_text(FEATURED_COUNTRIES[self.filter_country_idx].1)
                        .show_ui(ui, |ui| {
                            for (i, (_, label)) in FEATURED_COUNTRIES.iter().enumerate() {
                                ui.selectable_value(&mut self.filter_country_idx, i, *label);
                            }
                        });
                    ui.add_space(8.0);
                    menu::field_label(ui, &t.text("online-rules-filter-division", None));
                    egui::ComboBox::from_id_salt("rules-division-filter")
                        .selected_text(DIVISION_FILTERS[self.filter_division_idx].1)
                        .show_ui(ui, |ui| {
                            for (i, (_, label)) in DIVISION_FILTERS.iter().enumerate() {
                                ui.selectable_value(&mut self.filter_division_idx, i, *label);
                            }
                        });
                    ui.add_space(8.0);
                    menu::field_label(ui, &t.text("online-rules-filter-rep", None));
                    ui.horizontal(|ui| {
                        ui.label("Mín:");
                        ui.add(egui::Slider::new(&mut self.min_rep, 1..=6));
                        ui.add_space(12.0);
                        ui.label("Máx:");
                        ui.add(egui::Slider::new(&mut self.max_rep, 1..=6));
                        if self.max_rep < self.min_rep {
                            self.max_rep = self.min_rep;
                        }
                    });
                }
                CreatorStep::Limits => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t.text("online-rules-max-coaches", None)).font(theme::bold(13.0)));
                        let mut max = self.rules.max_coaches as u32;
                        ui.add(egui::Slider::new(&mut max, 2..=MAX_COACHES as u32));
                        self.rules.max_coaches = max as usize;
                    });
                    ui.add_space(10.0);
                    menu::field_label(ui, &t.text("online-rules-seasons", None));
                    let season_labels = [t.text("online-rules-seasons-unlimited", None), "1".into(), "2".into(), "3".into(), "5".into()];
                    if let Some(p) = controls::segmented(ui, &season_labels, self.max_seasons_choice as usize) {
                        self.max_seasons_choice = p as u8;
                    }
                    ui.add_space(10.0);
                    menu::field_label(ui, "Escopo das competições");
                    let scope_labels = [t.text("online-rules-scope-league", None), t.text("online-rules-scope-full", None)];
                    let scope_idx = if self.rules.scope == CompetitionScope::LeagueOnly { 0 } else { 1 };
                    if let Some(p) = controls::segmented(ui, &scope_labels, scope_idx) {
                        self.rules.scope = if p == 0 { CompetitionScope::LeagueOnly } else { CompetitionScope::FullCalendar };
                    }
                    ui.add_space(10.0);
                    menu::check_row(ui, &mut self.rules.allow_mid_season_join, &t.text("online-rules-mid-season", None), true);
                    menu::check_row(ui, &mut self.rules.use_lobby, "Abrir no Lobby pré-jogo antes de iniciar a temporada", true);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(t.text("online-rules-afk", None));
                        let afk_labels = ["Desligado", "3 rodadas", "5 rodadas"].map(str::to_owned);
                        let afk_idx = match self.rules.afk_evict_rounds {
                            3 => 1,
                            5 => 2,
                            _ => 0,
                        };
                        if let Some(p) = controls::segmented(ui, &afk_labels, afk_idx) {
                            self.rules.afk_evict_rounds = match p {
                                1 => 3,
                                2 => 5,
                                _ => 0,
                            };
                        }
                    });
                }
                CreatorStep::Review => {
                    let built = self.build_rules();
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(format!("Sala: {}", self.title.trim())).font(theme::bold(15.0)).color(GOLD));
                        ui.add_space(4.0);
                        ui.label(format!("Capacidade: até {} técnicos humanos", built.coach_cap()));
                        let seasons_txt = built.max_seasons.map_or_else(|| "Ilimitadas".into(), |n| format!("{n} temporada(s)"));
                        ui.label(format!("Duração: {seasons_txt} · Escopo: {:?}", built.scope));
                        ui.label(format!("País jogável: {} · Divisão: {}", FEATURED_COUNTRIES[self.filter_country_idx].1, DIVISION_FILTERS[self.filter_division_idx].1));
                        ui.label(format!("Modo de seleção: {:?} · AFK: {} rodadas", built.selection, built.afk_evict_rounds));
                    });
                }
            }

            ui.add_space(16.0);
            let ready = !self.title.trim().is_empty() && self.named();
            ui.horizontal(|ui| {
                if self.creator_step == CreatorStep::Review || self.auto {
                    if controls::button(ui, &t.text("online-open-room", None), Kind::Primary, ready).clicked() || (self.auto && ready) {
                        open_room = true;
                    }
                } else if controls::button(ui, "Próximo passo", Kind::Primary, true).clicked() {
                    self.creator_step = match self.creator_step {
                        CreatorStep::Format => CreatorStep::Clubs,
                        CreatorStep::Clubs => CreatorStep::Limits,
                        CreatorStep::Limits => CreatorStep::Review,
                        CreatorStep::Review => CreatorStep::Review,
                    };
                }
                ui.add_space(6.0);
                if controls::button(ui, &t.text("menu-back", None), Kind::Secondary, true).clicked() {
                    match self.creator_step {
                        CreatorStep::Format => go_back = true,
                        CreatorStep::Clubs => self.creator_step = CreatorStep::Format,
                        CreatorStep::Limits => self.creator_step = CreatorStep::Clubs,
                        CreatorStep::Review => self.creator_step = CreatorStep::Limits,
                    }
                }
            });
        });

        if go_back {
            self.step = Step::Menu;
        } else if open_room
            && let Step::Settings(career) = std::mem::replace(&mut self.step, Step::Menu)
        {
            let rules = self.build_rules();
            let fmt_tag = match rules.format {
                RoomFormat::DailyLeague { .. } => "daily",
                RoomFormat::Lightning { .. } => "lightning",
                RoomFormat::Private { .. } => "private",
            };
            let request = net::RoomRequest {
                key: self.identity.key.clone(),
                code: career.online.as_ref().map(|o| o.code.clone()).unwrap_or_default(),
                title: self.title.trim().to_owned(),
                listed: self.listed,
                password: self.room_password.clone(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
                max_coaches: rules.coach_cap() as u32,
                format: fmt_tag.to_owned(),
                rules_json: serde_json::to_string(&rules).unwrap_or_default(),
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

    fn room_copies(&mut self, ui: &mut egui::Ui, t: &Translator, ctx: &egui::Context, files: &GameFiles) {
        let copies: Vec<(PathBuf, SaveMeta)> = self.saves.iter().filter(|(_, m)| m.online.as_ref().is_some_and(|o| o.copy)).cloned().collect();
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            menu::panel_title(ui, &t.text("online-your-rooms", None), |ui| {
                pill(ui, &copies.len().to_string(), theme::ACCENT);
            });
            if copies.is_empty() {
                ui.label(RichText::new("As salas que você entrar aparecerão salvas aqui para retorno rápido.").font(theme::regular(12.5)).color(theme::MUTED));
                return;
            }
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
                let max = if room.max_coaches > 0 { room.max_coaches as usize } else { MAX_COACHES };
                let coaches_text = t.text("online-public-coaches", Some(&args([("coaches", room.coaches.to_string()), ("max", max.to_string())])));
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
                                if !room.format.is_empty() {
                                    let label = match room.format.as_str() {
                                        "daily" => "Diária",
                                        "lightning" => "Relâmpago",
                                        _ => "Privada",
                                    };
                                    pill(ui, label, theme::ACCENT);
                                }
                                if room.create_own_club {
                                    pill(ui, &t.text("online-hub-create-club-badge", None), GOLD);
                                }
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

    fn host_saved_panel(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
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
            egui::ScrollArea::vertical().id_salt("online-host-saves").max_height(260.0).show(ui, |ui| {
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
                        self.creator_step = CreatorStep::Format;
                        self.error = None;
                        self.step = Step::Settings(Box::new(career));
                    }
                    Err(e) => self.error = Some(format!("{e:?}")),
                }
            }
        });
    }

    fn enter(&mut self, ctx: &egui::Context, code: &str, password: &str, copy: Option<Box<Career>>, t: &Translator) {
        match Connection::open(ctx, code, &self.identity.key, &self.identity.name, password, false) {
            Ok(conn) => {
                let account_id = self.identity.account.as_ref().map(|a| a.id.clone());
                let player = Player::new(self.identity.key.clone(), self.identity.name.trim().to_owned()).with_account(account_id);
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

fn official_room_row(ui: &mut egui::Ui, room: &Listing, enabled: bool, t: &Translator) -> Option<String> {
    let mut clicked = None;
    let max = if room.max_coaches > 0 { room.max_coaches } else { MAX_COACHES as u32 };
    let next_str = room.next_round_unix.map(|ts| {
        let rem = (ts - unix_now()).max(0);
        format!("Próx. rodada: {:02}:{:02}", rem / 3600, (rem % 3600) / 60)
    });
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&room.title).font(theme::bold(13.0)).color(theme::TEXT));
                    pill(ui, &format!("{}/{max}", room.coaches), if room.coaches >= max { theme::WARN } else { GREEN });
                });
                let sub = next_str.unwrap_or_else(|| format!("Código {} · Temporada {}", room.code, room.season.max(1)));
                ui.label(RichText::new(sub).font(theme::regular(11.5)).color(theme::MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if controls::compact_button(ui, &t.text("online-enter", None), Kind::Primary, enabled && room.coaches < max).clicked() {
                    clicked = Some(room.code.clone());
                }
            });
        });
    });
    clicked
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
    widgets::paint_icon(p, icon_rect, glyph, color);
    p.galley(egui::pos2(icon_rect.right() + 6.0, rect.center().y - galley.size().y / 2.0), galley, color);
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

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
    let action_text = format!("{action} ->");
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

fn default_title(career: &Career) -> String {
    let club = career.human_club().map(|c| career.world.club(c).name.clone()).unwrap_or_default();
    let coach = career.my_coach().map(|c| career.world.coach(c).name.clone()).unwrap_or_default();
    if club.is_empty() { coach } else { format!("{club} · {coach}") }
}

fn duplicate_as_solo(path: &std::path::Path, files: &GameFiles) -> Result<(), String> {
    let mut career = Career::open(path, files).map_err(|e| format!("{e:?}"))?;
    let key = Identity::load().key;
    let mine = career.online.as_ref().and_then(|o| o.members.iter().find(|m| m.key == key)).and_then(|m| m.coach).map(neofoot_model::ids::CoachId);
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
