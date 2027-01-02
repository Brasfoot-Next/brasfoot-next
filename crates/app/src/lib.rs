//! The desktop app: the start screen, then a career with its screens.

pub mod career;
pub mod format;
pub mod game_files;
pub mod glyphs;
pub mod kickoff;
pub mod layout;
pub mod live_table;
pub mod motion;
pub mod notices;
pub mod online;
pub mod patches;
pub mod screens;
#[cfg(feature = "store")]
pub mod store;
pub mod theme;
#[cfg(not(target_arch = "wasm32"))]
pub mod updater;
pub mod view;
#[cfg(target_arch = "wasm32")]
pub mod web_saves;

use neofoot_i18n::Translator;
use eframe::egui;

use crate::career::Career;
use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::editor::EditorScreen;
use crate::screens::new_game::NewGameScreen;
use crate::screens::opening::OpeningScreen;
use crate::screens::patches::PatchesScreen;
use crate::screens::start::StartScreen;
use crate::screens::support::SupportScreen;

pub struct App {
    pub t: Translator,
    pub files: GameFiles,
    state: State,
    frames: u32,
    /// `BF_FPS`: since when, frames, CPU seconds.
    fps: (f64, u32, f32),
}

impl App {
    /// The app already in a career.
    pub fn with_career(t: Translator, files: GameFiles, career: Career) -> Self {
        App { t, files, state: State::Career(Box::new(CareerScreen::new(career))), frames: 0, fps: (0.0, 0, 0.0) }
    }

    /// The career on screen, if any.
    pub fn career_screen(&mut self) -> Option<&mut CareerScreen> {
        match &mut self.state {
            State::Career(screen) => Some(screen),
            _ => None,
        }
    }

    /// The start screen, or with `BF_OPEN` a career at once (`BF_TAB` opens a dialog).
    pub fn new(t: Translator, files: GameFiles) -> Self {
        let mut state = State::Opening(OpeningScreen::new());
        if let Some(code) = crate::screens::multiplayer::url_room() {
            state = State::Multiplayer(Box::new(crate::screens::multiplayer::MultiplayerScreen::with_code(&code)));
        }
        if crate::screens::editor::io::url_requests_editor() {
            state = State::Editor(Box::new(EditorScreen::new(&files)));
        }
        // development: BF_SCREEN=saved|new|patches|editor starts on the requested screen
        match std::env::var("BF_SCREEN").as_deref() {
            Ok("saved") => state = State::SavedGame(StartScreen::new(&files)),
            Ok("new") => state = State::NewGame(NewGameScreen::new(&files)),
            Ok("patches") => state = State::Patches(PatchesScreen::new()),
            Ok("editor") => state = State::Editor(Box::new(EditorScreen::new(&files))),
            Ok("support") => state = State::Support(SupportScreen::new()),
            Ok("multiplayer") => state = State::Multiplayer(Box::default()),
            #[cfg(not(target_arch = "wasm32"))]
            Ok("updates") => state = State::Opening(OpeningScreen::with_updates_open()),
            _ => {}
        }
        if let Some(path) = std::env::var_os("BF_OPEN").map(std::path::PathBuf::from) {
            let career = if path.extension().is_some_and(|x| x == "bfn") { Career::open(&path, &files) } else { Career::import(&path, &files) };
            #[cfg(not(target_arch = "wasm32"))]
            let career = match career {
                Ok(career) if std::env::var_os("BF_HOST_ROOM").is_some() => {
                    if let Some(screen) = crate::screens::multiplayer::MultiplayerScreen::automatic(Some(career)) {
                        state = State::Multiplayer(Box::new(screen));
                    }
                    None
                }
                other => other.ok(),
            };
            #[cfg(target_arch = "wasm32")]
            let career = career.ok();
            if let Some(career) = career {
                let mut screen = CareerScreen::new(career);
                match std::env::var("BF_TAB").as_deref() {
                    Ok("tables") => screen.tables_open = true,
                    Ok("tables-champions") => {
                        screen.standings_competition = screen.career.world.game.champions_league;
                        screen.standings_stage = screen.standings_competition.map(|c| screens::standings::default_stage_index(&screen.career.world, c)).unwrap_or(0);
                        screen.tables_open = true;
                    }
                    Ok("tables-state") => {
                        let world = &screen.career.world;
                        let club = screen.club;
                        screen.standings_competition = (0..world.competitions.len() as u32).map(neofoot_model::ids::CompetitionId).find(|&c| {
                            let comp = world.competition(c);
                            comp.class == neofoot_model::saved::CompetitionKind::StateChampionship && comp.league.is_some_and(|s| world.stage(s).clubs.contains(&club))
                        });
                        screen.standings_stage = screen.standings_competition.map(|c| screens::standings::default_stage_index(&screen.career.world, c)).unwrap_or(0);
                        screen.tables_open = true;
                    }
                    Ok("calendar") => screen.calendar_open = true,
                    Ok("season-summary") => screen.summary = Some(screens::season_summary::SummaryState::new(&screen.career.world, &t)),
                    Ok("pre-season") => screen.career.world.mods.pre_season = Some(neofoot_model::mods::PreSeason { friendlies: true, new_season: false }),
                    Ok("pre-season-tournament") => screen.career.world.mods.pre_season = Some(neofoot_model::mods::PreSeason { friendlies: false, new_season: false }),
                    Ok("friendlies") => screen.open_friendlies(),
                    Ok("transfers") => {
                        screen.history_club = Some(screen.club);
                        screen.history_from = Some(screen.club);
                        screen.history_open = true;
                    }
                    Ok("simulate") => screen.simulate_open = true,
                    Ok("coaches") => screen.coaches_open = true,
                    Ok("lineup") => screen.lineup_open = true,
                    Ok("club-history") => screen.club_history = Some(screen.club),
                    Ok("loans") => screen.loans = Some(screen.club),
                    Ok("squad-offer") => {
                        let world = &screen.career.world;
                        let buyer = (0..world.clubs.len() as u32).map(neofoot_model::ids::ClubId).find(|&c| c != screen.club);
                        if let (Some(&player), Some(buyer)) = (world.club(screen.club).squad.get(5), buyer) {
                            let value = world.player(player).market_value as i64 * 114 / 100;
                            screen.career.systems.squad_offers.push(neofoot_systems::windows::SquadOffer { player, buyer, value, loan: false });
                        }
                    }
                    Ok("player") => screen.open_player = screen.career.world.club(screen.club).squad.get(5).copied(),
                    Ok("retire") => {
                        if let Some(&p) = screen.career.world.club(screen.club).squad.first() {
                            screen.retire = Some(screens::retire::RetireState::new(&screen.career.world, p));
                        }
                    }
                    Ok("sell") => {
                        if let Some(&p) = screen.career.world.club(screen.club).squad.first() {
                            screen.sell = Some(screens::player_actions::SellState::new(&screen.career.world, p));
                        }
                    }
                    Ok("team-of-round") => screen.team_of_round = Some(screens::team_of_round::TeamOfRoundState::new(&screen.career.world, screen.club, false)),
                    Ok("team-of-year") => screen.team_of_round = Some(screens::team_of_round::TeamOfRoundState::new(&screen.career.world, screen.club, true)),
                    Ok("head-to-head") => screen.open_head_to_head(),
                    Ok("club-ranking") => screen.club_ranking = Some(Default::default()),
                    Ok("champions") => screen.champions = Some(screens::champions::ChampionsState::new(&screen.career.world)),
                    Ok("scorers") => screen.leaders = Some(screens::leaders::LeadersState::new(&screen.career.world, screens::leaders::Board::Scorers, screen.club)),
                    Ok("assists") => screen.leaders = Some(screens::leaders::LeadersState::new(&screen.career.world, screens::leaders::Board::Assists, screen.club)),
                    Ok("messages") => screen.messages_open = true,
                    Ok("teams") => screen.teams_open = true,
                    Ok(tab) if tab.starts_with("youth") => {
                        let mut state = screens::youth::YouthState::new(screen.club);
                        state.tab = tab.strip_prefix("youth-").and_then(|n| n.parse().ok()).unwrap_or(0);
                        screen.youth_state = Some(state);
                        screen.youth_open = true;
                    }
                    Ok("newspaper") => {
                        screen.newspaper_state = Some(screens::newspaper::NewspaperState::default());
                        screen.newspaper_open = true;
                    }
                    Ok("preferences") => screen.preferences_open = true,
                    #[cfg(feature = "store")]
                    Ok("store") => screen.store = Some(Default::default()),
                    Ok("credits") => screen.credits_open = true,
                    Ok("patches") => screen.patches = Some(Default::default()),
                    Ok("training") => screen.training_open = true,
                    Ok("stadium") => screen.open_stadium(),
                    Ok(tab) if tab.starts_with("market-") => screen.market = Some(screens::market::MarketState::new(tab["market-".len()..].parse().unwrap_or(0))),
                    Ok(tab) if tab.starts_with("finances-") => screen.finances = Some(screens::finances::FinancesState::new(tab["finances-".len()..].parse().unwrap_or(0))),
                    Ok(tab) if tab.starts_with("management-") => {
                        let mut state = screens::management::ManagementState::new();
                        state.select(tab["management-".len()..].parse().unwrap_or(0));
                        screen.management = Some(state);
                    }
                    Ok(tab) if tab.starts_with("satellites-") => {
                        let mut state = screens::satellites::SatellitesState::new(&mut screen);
                        // satellites-<tab>[-<panel>]
                        let mut parts = tab["satellites-".len()..].split('-').map(|x| x.parse().unwrap_or(0));
                        state.select(parts.next().unwrap_or(0));
                        state.select_panel(parts.next().unwrap_or(0));
                        screen.satellites = Some(state);
                    }
                    Ok("classic-stadium") => {
                        if let Some(club) = screen.career.human_club() {
                            screen.stadium = Some(screens::stadium::StadiumState::new(&screen.career.world, club));
                        }
                    }
                    Ok(tab) if tab.starts_with("assets-") => {
                        if let Some(club) = screen.career.human_club() {
                            let mut state = screens::assets::AssetsState::new(&mut screen, club);
                            state.select(tab["assets-".len()..].parse().unwrap_or(0));
                            screen.assets = Some(state);
                        }
                    }
                    Ok("round") => {
                        // a 4-4-2 confirmed, then the day's round
                        if let Some(club) = screen.career.human_club()
                            && let Some(m) = view::next_match(&screen.career.world, club)
                        {
                            let mut lineup = neofoot_simulation::human::lineup::LineupScreen::open(&mut screen.career.world, club, m);
                            lineup.pick_formation(&screen.career.world, 4);
                            if lineup.confirm(&mut screen.career.world).is_ok()
                                && let Ok(round) = screen.career.start_live_round()
                            {
                                let mut state = screens::round::RoundState::new(round);
                                state.window_asked = std::env::var_os("BF_SUBS").is_some();
                                screen.round_state = Some(state);
                                screen.round_open = true;
                            }
                        }
                    }
                    Ok("trophies") => screen.trophies_open = true,
                    Ok("awards") => screen.open_awards_history(),
                    // a.cz for the best player of another club; offer-<thousands>[-send] types (and sends) it
                    Ok(tab) if tab == "offer" || tab.starts_with("offer-") => {
                        let world = &screen.career.world;
                        let other = world.game.clubs.iter().copied().find(|&c| Some(c) != screen.career.human_club());
                        if let Some(p) = other.and_then(|c| world.club(c).squad.iter().copied().max_by_key(|&p| world.player(p).strength)) {
                            let mut state = screens::offer::OfferState::new(world, p);
                            if let Some(rest) = tab.strip_prefix("offer-") {
                                let (amount, send) = rest.strip_suffix("-send").map_or((rest, false), |a| (a, true));
                                state.type_amount(amount, send);
                            }
                            screen.offer_state = Some(state);
                            screen.offer_open = true;
                        }
                    }
                    Ok("contract") => {
                        if let Some(&p) = screen.career.world.club(screen.club).squad.first() {
                            screen.contract_state = Some(screens::contract::ContractState::new(&screen.career.world, p));
                            screen.contract_open = true;
                        }
                    }
                    // awards-<tab>[-<Hall of Fame tab>]
                    Ok(tab) if tab.starts_with("awards-") => {
                        screen.open_awards_history();
                        let mut parts = tab["awards-".len()..].split('-').filter_map(|n| n.parse::<usize>().ok());
                        if let Some(state) = screen.awards.as_mut() {
                            state.select(parts.next().unwrap_or(0), parts.next().unwrap_or(0));
                        }
                    }
                    Ok("coach-trophies") => screen.coach_trophies = screen.career.world.club(screen.club).coach,
                    Ok("sacked") => screen.career.pretend_sacked(false),
                    Ok("job-offers") => screen.career.pretend_sacked(true),
                    Ok("search") => {
                        screen.search_state = Some(screens::search::SearchState::searched(&screen.career.world));
                        screen.search_open = true;
                    }
                    _ => {}
                }
                state = State::Career(Box::new(screen));
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var_os("BF_HOST_ROOM").is_none()
            && let Some(screen) = crate::screens::multiplayer::MultiplayerScreen::automatic(None)
        {
            state = State::Multiplayer(Box::new(screen));
        }
        App { t, files, state, frames: 0, fps: (0.0, 0, 0.0) }
    }
}

/// The smallest size the screens are laid out for, with nothing cut or shrunk; the window does
/// not get smaller. It fits a maximized window on a 1366x768 screen.
pub const DESIGN: egui::Vec2 = egui::vec2(1240.0, 700.0);
/// The size the app opens with; a bigger window shows everything bigger.
const ROOMY: egui::Vec2 = egui::vec2(1360.0, 860.0);
/// How small and how big the zoom gets.
const ZOOM: (f32, f32) = (0.6, 2.5);

/// The zoom of a window with this size at zoom 1: smaller than `DESIGN` it shrinks, bigger than
/// `ROOMY` it grows, both in proportion; between them it stays at 1.
fn zoom_for(native: egui::Vec2) -> f32 {
    let fit = |size: egui::Vec2| (native.x / size.x).min(native.y / size.y);
    if fit(DESIGN) < 1.0 { fit(DESIGN).max(ZOOM.0) } else { fit(ROOMY).clamp(1.0, ZOOM.1) }
}

/// The smallest window on a screen of this size: `DESIGN`, or what the screen has room for
/// besides the title and the task bar.
#[cfg(not(target_arch = "wasm32"))]
fn smallest_window(screen: egui::Vec2) -> egui::Vec2 {
    DESIGN.min(screen - egui::vec2(16.0, 80.0)).max(egui::vec2(640.0, 400.0))
}

/// Tells the window its smallest size when it changes screens.
#[cfg(not(target_arch = "wasm32"))]
fn limit_window(ctx: &egui::Context) {
    // egui gives and takes sizes in points of the current zoom
    let zoom = ctx.zoom_factor();
    let Some(screen) = ctx.input(|i| i.viewport().monitor_size) else { return };
    let smallest = smallest_window(screen * zoom);
    let id = egui::Id::unique("smallest-window");
    let told: Option<(egui::Vec2, f32)> = ctx.data(|d| d.get_temp(id));
    if told.is_none_or(|(t, z)| (t - smallest).length() > 1.0 || (z - zoom).abs() > 0.01) {
        ctx.data_mut(|d| d.insert_temp(id, (smallest, zoom)));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(smallest / zoom));
    }
}

/// The screens follow the window's size ([`zoom_for`]) or the player's UI scale choice, instead
/// of being cut or leaving empty space; the text is drawn again at the new size, so it stays
/// sharp. `BF_ZOOM` overrides both.
fn fit_to_window(ctx: &egui::Context) {
    if std::env::var_os("BF_ZOOM").is_some() {
        return;
    }
    // the window's size at zoom 1, whatever the zoom now
    let native = ctx.content_rect().size() * ctx.zoom_factor();
    if native.x <= 0.0 || native.y <= 0.0 {
        return;
    }
    let zoom = match crate::layout::ui_scale().factor() {
        Some(fixed) => fixed.clamp(ZOOM.0, ZOOM.1),
        None => zoom_for(native),
    };
    if (zoom - ctx.zoom_factor()).abs() > 0.01 {
        ctx.set_zoom_factor(zoom);
    }
}

pub enum State {
    Opening(OpeningScreen),
    NewGame(NewGameScreen),
    SavedGame(StartScreen),
    Patches(PatchesScreen),
    Editor(Box<EditorScreen>),
    Support(SupportScreen),
    Multiplayer(Box<crate::screens::multiplayer::MultiplayerScreen>),
    Career(Box<CareerScreen>),
}

/// What a screen asks the app to do.
pub enum Navigation {
    Stay,
    Opening,
    NewGame,
    SavedGame,
    Patches,
    Editor,
    EditorNationalLeague(String),
    EditorStateLeague(String),
    Support,
    Multiplayer,
    /// The new game flow for a career played online.
    NewOnlineGame,
    /// A career just made, to open as a room.
    HostCareer(Career),
    OpenOnline(Box<Career>, Box<crate::online::Online>),
    OpenCareer(Career),
    CloseCareer,
    Exit,
}

impl eframe::App for App {
    /// A hidden window (a browser tab in the background) gets no `ui` pass, only this one: the
    /// room is still read, or a host in another tab would leave the players waiting forever.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let hidden = ctx.input(|i| i.viewport().visible() == Some(false));
        if hidden && let State::Career(screen) = &mut self.state {
            crate::online::frame(screen, ctx, &self.t, &self.files);
            // the room's timers (a round held for a player) go on while nothing arrives
            if screen.online.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.show(ui);
        // development: BF_FPS=1 draws without pause and prints frames per second and CPU time
        if std::env::var_os("BF_FPS").is_some() {
            let now = ui.input(|i| i.time);
            let (start, frames, cpu) = &mut self.fps;
            *frames += 1;
            *cpu += frame.info().cpu_usage.unwrap_or(0.0);
            if now - *start >= 1.0 {
                eprintln!("fps {:.0}  cpu {:.1} ms/frame", *frames as f64 / (now - *start), *cpu * 1000.0 / *frames as f32);
                self.fps = (now, 0, 0.0);
            }
            ui.ctx().request_repaint();
        }
    }
}

impl App {
    /// One frame of the app.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        #[cfg(not(target_arch = "wasm32"))]
        limit_window(ui.ctx());
        fit_to_window(ui.ctx());
        // the database is read in the background: without another frame the crests would only show
        // up at the next move of the mouse
        if self.files.patches.busy() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let navigation = match &mut self.state {
            State::Opening(screen) => screen.show(ui, &self.t, &self.files),
            State::NewGame(screen) => screen.show(ui, &self.t, &self.files),
            State::SavedGame(screen) => screen.show(ui, &self.t, &self.files),
            State::Patches(screen) => screen.show(ui, &self.t, &self.files),
            State::Editor(screen) => screen.show(ui, &self.t, &self.files),
            State::Support(screen) => screen.show(ui, &self.t),
            State::Multiplayer(screen) => screen.show(ui, &self.t, &self.files),
            State::Career(screen) => screen.show(ui, &self.t, &self.files),
        };
        notices::show(ui.ctx(), &self.t);
        for request in notices::take_requests() {
            match (request, &mut self.state) {
                (notices::Request::OpenMessages, State::Career(screen)) => screen.messages_open = true,
                (notices::Request::UpdateDatabase, _) => self.files.patches.update_official(),
                _ => {}
            }
        }
        self.frames += 1;
        // a click changes state after its frame is drawn: draw once more so it shows at once
        if ui.input(|i| i.pointer.any_pressed() || i.pointer.any_released() || !i.keys_down.is_empty()) {
            ui.ctx().request_repaint();
        }
        // development: BF_SCREENSHOT=<png> saves this window after a few frames and quits
        if let Some(path) = std::env::var_os("BF_SCREENSHOT")
            && self.frames == std::env::var("BF_SCREENSHOT_FRAME").ok().and_then(|f| f.parse().ok()).unwrap_or(30)
        {
            let ctx = ui.ctx().clone();
            ui.ctx().request_screenshot(move |image| {
                let [w, h] = image.size;
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(buffer) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                    let _ = buffer.save(&path);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        }
        if self.frames < 40 {
            ui.ctx().request_repaint();
        }
        match navigation {
            Navigation::Stay => {}
            Navigation::Opening => self.state = State::Opening(OpeningScreen::new()),
            Navigation::NewGame => self.state = State::NewGame(NewGameScreen::new(&self.files)),
            Navigation::SavedGame => self.state = State::SavedGame(StartScreen::new(&self.files)),
            Navigation::Patches => self.state = State::Patches(PatchesScreen::new()),
            Navigation::Editor => self.state = State::Editor(Box::new(EditorScreen::new(&self.files))),
            Navigation::EditorNationalLeague(code) => {
                self.state = State::Editor(Box::new(EditorScreen::with_national_league(&self.files, &code)));
            }
            Navigation::EditorStateLeague(code) => {
                self.state = State::Editor(Box::new(EditorScreen::with_state_league(&self.files, &code)));
            }
            Navigation::Support => self.state = State::Support(SupportScreen::new()),
            Navigation::Multiplayer => self.state = State::Multiplayer(Box::default()),
            Navigation::NewOnlineGame => {
                let mut screen = NewGameScreen::new(&self.files);
                screen.online = true;
                self.state = State::NewGame(screen);
            }
            Navigation::HostCareer(career) => self.state = State::Multiplayer(Box::new(crate::screens::multiplayer::MultiplayerScreen::host(career))),
            Navigation::OpenOnline(career, online) => self.state = State::Career(Box::new(CareerScreen::online(*career, *online))),
            Navigation::OpenCareer(career) => self.state = State::Career(Box::new(CareerScreen::new(career))),
            Navigation::CloseCareer => self.state = State::Opening(OpeningScreen::new()),
            Navigation::Exit => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zoom_follows_the_window_between_its_limits() {
        let zoom = |w, h| zoom_for(egui::vec2(w, h));
        assert_eq!(zoom(1360.0, 860.0), 1.0);
        assert_eq!(zoom(1280.0, 800.0), 1.0);
        assert!((zoom(1920.0, 1017.0) - 1017.0 / 860.0).abs() < 0.001);
        assert_eq!(zoom(DESIGN.x, DESIGN.y), 1.0);
        assert!((zoom(1100.0, 700.0) - 1100.0 / 1240.0).abs() < 0.001);
        assert_eq!(zoom(300.0, 200.0), 0.6);
        assert_eq!(zoom(9000.0, 9000.0), 2.5);
    }

    #[test]
    fn the_smallest_window_fits_the_screen() {
        assert_eq!(smallest_window(egui::vec2(1920.0, 1080.0)), DESIGN);
        // 1366x768 at 125%
        let small = smallest_window(egui::vec2(1092.8, 614.4));
        assert!(small.x < 1092.8 && small.y < 614.4);
    }
}
