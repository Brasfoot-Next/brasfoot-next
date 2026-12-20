//! The friendlies: marking one (`a.h`, "<clube> - marcar amistoso", the Agenda's "Jogos
//! Amistosos", F9), the pre-season friendly tournament (`a.jH`) and the pre-season window that
//! offers both before the season's first day (`cR.pl()` and `cR.AC()` at a new season, `bV.pl()`
//! in a new game). The original asks two yes/no questions and opens the screens one after the
//! other; here they are the two tabs of one window, and "Começar temporada" is the "Não" and the
//! end of both.

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::ClubId;
use brasfoot_model::world::World;
use brasfoot_simulation::friendlies::{FriendlyAnswer, TournamentFormula};
use eframe::egui::{self, Color32, RichText};

use crate::career::{Career, CareerError};
use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::form::{Question, Reply};
use crate::screens::modkit;
use crate::screens::widgets::{self, crest};
use crate::screens::{controls, teams};
use crate::{format, glyphs, motion, theme, view};

/// `a.h`'s fields: the club, its free dates (`un`), the rival picked (`uk`), home or away (`uq`).
pub struct FriendlyState {
    pub club: ClubId,
    dates: Vec<usize>,
    date: usize,
    rival: Option<ClubId>,
    at_home: bool,
    search: String,
    /// "Quer um valor de ... Deseja aceitar?", with the friendly it is for.
    fee: Option<(Question, PendingFriendly)>,
    note: Option<(String, Color32)>,
}

#[derive(Clone, Copy)]
struct PendingFriendly {
    rival: ClubId,
    at_home: bool,
    day: usize,
    fee: i32,
}

impl FriendlyState {
    pub fn new(career: &mut Career, club: ClubId) -> Self {
        let dates = career.friendly_dates(club);
        // a.h: "Fora" selected
        FriendlyState { club, dates, date: 0, rival: None, at_home: false, search: String::new(), fee: None, note: None }
    }

    /// `a.h.mK()`: the dates again, after a friendly took one.
    fn refresh(&mut self, career: &mut Career) {
        self.dates = career.friendly_dates(self.club);
        self.date = 0;
    }
}

/// The friendly window over the main screen.
pub fn window(s: &mut CareerScreen, state: &mut FriendlyState, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let frame = egui::Frame::new().fill(theme::PANEL).inner_margin(14);
    motion::dialog(ctx, "friendlies", open, egui::vec2(860.0, 560.0), frame, |ui, open| {
        let title = t.text("friendly-title", Some(&args([("club", s.career.world.club(state.club).name.clone())])));
        if widgets::dialog_title(ui, files, Some(glyphs::CALENDAR), &title) {
            *open = false;
        }
        ui.add_space(8.0);
        friendly_panel(&mut s.career, state, ui, t, files);
    });
    fee_question(&mut s.career, state, ctx, t);
}

/// The question of the fee, over whatever window shows the panel.
fn fee_question(career: &mut Career, state: &mut FriendlyState, ctx: &egui::Context, t: &Translator) {
    let Some((question, pending)) = state.fee.as_mut() else { return };
    let pending = *pending;
    let mut slot = Some(question.clone());
    let reply = modkit::question_overlay(ctx, t, "friendly-fee", &mut slot);
    if let Some(reply) = reply {
        state.fee = None;
        if reply == Reply::Yes {
            career.schedule_friendly(state.club, pending.rival, pending.at_home, pending.day, pending.fee);
            state.note = Some((t.text("friendly-answer-accepted", None), theme::GOOD));
            state.refresh(career);
        }
    }
}

/// `a.h`'s panel: the dates, the rival, home or away and "Propor amistoso"; then the club's
/// friendlies (not in the game, which shows them in "Jogos do seu time").
pub fn friendly_panel(career: &mut Career, state: &mut FriendlyState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        // the rivals: a.h.mM()
        ui.vertical(|ui| {
            ui.set_width(320.0);
            modkit::strong(ui, &t.text("friendly-pick-rival", None), 12.0, theme::MUTED);
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut state.search).hint_text(t.text("teams-search-placeholder", None)).desired_width(320.0));
            ui.add_space(4.0);
            egui::Frame::new().fill(theme::OUTER).inner_margin(6).corner_radius(6).show(ui, |ui| {
                ui.set_width(308.0);
                egui::ScrollArea::vertical().id_salt("friendly-tree").max_height((height - 70.0).max(160.0)).show(ui, |ui| {
                    let selected = state.rival.unwrap_or(state.club);
                    if let Some(c) = teams::club_tree(ui, t, files, &career.world, &state.search, selected, true)
                        && c != state.club
                    {
                        state.rival = Some(c);
                        state.note = None;
                    }
                });
            });
        });
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            proposal(career, state, ui, t, files);
            ui.add_space(14.0);
            scheduled(career, state.club, ui, t, files);
        });
    });
}

fn proposal(career: &mut Career, state: &mut FriendlyState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    modkit::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        // the rival picked: "Selecionado: ..."
        ui.horizontal(|ui| {
            match state.rival {
                Some(r) => {
                    crest(ui, files, &career.world, r, 40.0);
                    ui.vertical(|ui| {
                        let club = career.world.club(r);
                        ui.label(RichText::new(&club.name).font(theme::bold(16.0)).color(theme::TEXT));
                        ui.horizontal(|ui| {
                            widgets::flag(ui, files, club.country, 14.0);
                            let reputation = teams::REPUTATIONS.get(club.reputation.clamp(0, 5) as usize).copied().unwrap_or(teams::REPUTATIONS[0]);
                            ui.label(RichText::new(t.text(reputation, None)).font(theme::regular(12.0)).color(theme::MUTED));
                        });
                    });
                }
                None => {
                    ui.add_space(4.0);
                    ui.label(RichText::new(t.text("friendly-no-rival", None)).font(theme::regular(13.0)).color(theme::MUTED));
                }
            }
        });
        ui.add_space(10.0);
        let clock = &career.runtime.clock;
        let world = &career.world;
        // "Escolha uma data disponível:"
        ui.horizontal(|ui| {
            ui.label(RichText::new(t.text("friendly-pick-date", None)).font(theme::regular(12.0)).color(theme::MUTED));
            let shown = state.dates.get(state.date).map(|&d| day_text(t, world, clock, d)).unwrap_or_else(|| t.text("friendly-no-dates", None));
            egui::ComboBox::from_id_salt("friendly-date").width(200.0).height(320.0).selected_text(shown).show_ui(ui, |ui| {
                for (i, &d) in state.dates.iter().enumerate() {
                    ui.selectable_value(&mut state.date, i, day_text(t, world, clock, d));
                }
            });
        });
        ui.add_space(6.0);
        // "Local do jogo:" Fora, Casa
        ui.horizontal(|ui| {
            ui.label(RichText::new(t.text("friendly-venue", None)).font(theme::regular(12.0)).color(theme::MUTED));
            let choices = [t.text("friendly-away", None), t.text("friendly-home", None)];
            if let Some(i) = controls::segmented(ui, &choices, state.at_home as usize) {
                state.at_home = i == 1;
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if controls::button(ui, &t.text("friendly-propose", None), controls::Kind::Primary, state.fee.is_none()).clicked() {
                propose(career, state, t);
            }
            if let Some((note, color)) = &state.note {
                ui.add_space(8.0);
                ui.label(RichText::new(note).font(theme::bold(12.0)).color(*color));
            }
        });
    });
}

/// `a.h.mL()`
fn propose(career: &mut Career, state: &mut FriendlyState, t: &Translator) {
    let Some(&day) = state.dates.get(state.date) else {
        state.note = Some((t.text("friendly-no-dates", None), theme::WARN));
        return;
    };
    let Some(rival) = state.rival else {
        state.note = Some((t.text("friendly-pick-rival-first", None), theme::WARN));
        return;
    };
    if rival == state.club {
        return;
    }
    let rival_name = career.world.club(rival).name.clone();
    match career.friendly_answer(state.club, rival, state.at_home, day) {
        FriendlyAnswer::Refused => state.note = Some((t.text("friendly-answer-refused", None), theme::BAD)),
        FriendlyAnswer::Busy => state.note = Some((t.text("friendly-answer-busy", Some(&args([("club", rival_name)]))), theme::WARN)),
        FriendlyAnswer::Accepted => {
            career.schedule_friendly(state.club, rival, state.at_home, day, 0);
            state.note = Some((t.text("friendly-answer-accepted", None), theme::GOOD));
            state.refresh(career);
        }
        FriendlyAnswer::Fee(fee) => {
            let text = t.text("friendly-answer-fee", Some(&args([("amount", format::money(t, fee as i64))])));
            let question = modkit::confirm(t.text("friendly-question-title", None), text);
            state.fee = Some((question, PendingFriendly { rival, at_home: state.at_home, day, fee }));
        }
    }
}

/// The date of a calendar day with its weekday, "Sáb 15/01/2028".
fn day_text(t: &Translator, world: &World, clock: &brasfoot_model::clock::Clock, day: usize) -> String {
    let date = world.game.days[day].date;
    let weekday = t.text(&format!("weekday-short-{}", clock.fields(date).weekday), None);
    t.text("friendly-date", Some(&args([("weekday", weekday), ("date", format::date(t, clock, date))])))
}

/// The club's friendlies this season, played or not.
fn scheduled(career: &Career, club: ClubId, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    let world = &career.world;
    modkit::strong(ui, &t.text("friendly-scheduled", None), 12.0, modkit::GOLD);
    ui.add_space(4.0);
    let friendly = world.game.friendly;
    let matches: Vec<_> = view::club_matches(world, club).into_iter().filter(|&m| friendly.is_some() && world.game_match(m).competition == friendly).collect();
    if matches.is_empty() {
        ui.label(RichText::new(t.text("friendly-scheduled-none", None)).font(theme::regular(12.0)).color(theme::MUTED));
        return;
    }
    egui::ScrollArea::vertical().id_salt("friendly-scheduled").max_height(ui.available_height().max(80.0)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, m) in matches.into_iter().enumerate() {
            let g = world.game_match(m);
            let home = g.home == Some(club);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, if i % 2 == 0 { theme::PANEL } else { theme::ROW_ALT });
            let y = rect.center().y;
            let p = ui.painter();
            p.text(egui::pos2(rect.left() + 6.0, y), egui::Align2::LEFT_CENTER, day_text(t, world, &career.runtime.clock, g.day.max(0) as usize), theme::regular(12.0), theme::TEXT);
            p.text(egui::pos2(rect.left() + 130.0, y), egui::Align2::LEFT_CENTER, t.text(if home { "calendar-home" } else { "calendar-away" }, None), theme::regular(12.0), theme::MUTED);
            if let Some(r) = if home { g.away } else { g.home } {
                widgets::paint_club_badge(ui, files, world, r, egui::Rect::from_min_size(egui::pos2(rect.left() + 180.0, rect.top() + 3.0), egui::vec2(20.0, 20.0)));
                let name = widgets::fit_text(ui.painter(), &world.club(r).name, theme::bold(12.0), rect.width() - 270.0);
                ui.painter().text(egui::pos2(rect.left() + 206.0, y), egui::Align2::LEFT_CENTER, name, theme::bold(12.0), theme::TEXT);
            }
            if g.played {
                ui.painter().text(egui::pos2(rect.right() - 8.0, y), egui::Align2::RIGHT_CENTER, widgets::score(world, m), theme::bold(12.0), theme::TEXT);
            }
        }
    });
}

/// `a.jH`'s fields: the participants (`afC`, the human club first and kept), the formula
/// (`afG`), the name (`Nr`), the city (`afH`) and "Sortear grupos" (`CS`).
pub struct TournamentState {
    club: ClubId,
    participants: Vec<ClubId>,
    selected: Option<usize>,
    picked: Option<ClubId>,
    formula: TournamentFormula,
    name: String,
    city: String,
    draw: bool,
    search: String,
    note: Option<String>,
    pub created: bool,
}

impl TournamentState {
    pub fn new(t: &Translator, club: ClubId) -> Self {
        TournamentState {
            club,
            participants: vec![club],
            selected: None,
            picked: None,
            formula: TournamentFormula::TwoGroupsOfFour,
            name: t.text("friendly-tournament-default-name", None),
            city: t.text("friendly-tournament-default-city", None),
            draw: false,
            search: String::new(),
            note: None,
            created: false,
        }
    }
}

const FORMULA_KEYS: [&str; 3] = ["friendly-tournament-formula-two-groups", "friendly-tournament-formula-one-group-final", "friendly-tournament-formula-six"];

/// `a.jH`'s panel.
pub fn tournament_panel(career: &mut Career, state: &mut TournamentState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    if state.created {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            widgets::icon_glyph(ui, glyphs::TROPHY, 40.0, modkit::GOLD);
            ui.add_space(8.0);
            ui.label(RichText::new(t.text("friendly-tournament-created", Some(&args([("name", state.name.clone())])))).font(theme::bold(16.0)).color(theme::TEXT));
            ui.add_space(4.0);
            ui.label(RichText::new(t.text("friendly-tournament-no-income", None)).font(theme::regular(12.0)).color(theme::MUTED));
            ui.add_space(12.0);
            if controls::button(ui, &t.text("friendly-tournament-edit", None), controls::Kind::Secondary, true).clicked() {
                state.created = false;
            }
        });
        return;
    }
    let size = state.formula.teams();
    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        // "Escolha os participantes:"
        ui.vertical(|ui| {
            ui.set_width(300.0);
            modkit::strong(ui, &t.text("friendly-tournament-pick", None), 12.0, theme::MUTED);
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut state.search).hint_text(t.text("teams-search-placeholder", None)).desired_width(300.0));
            ui.add_space(4.0);
            egui::Frame::new().fill(theme::OUTER).inner_margin(6).corner_radius(6).show(ui, |ui| {
                ui.set_width(288.0);
                egui::ScrollArea::vertical().id_salt("tournament-tree").max_height((height - 70.0).max(160.0)).show(ui, |ui| {
                    let selected = state.picked.unwrap_or(state.club);
                    if let Some(c) = teams::club_tree(ui, t, files, &career.world, &state.search, selected, true) {
                        state.picked = Some(c);
                    }
                });
            });
        });
        ui.add_space(6.0);
        // ">>" and "<<": jH.nA(), jH.nB()
        ui.vertical(|ui| {
            ui.add_space(height * 0.3);
            if controls::stepper(ui, "→", state.picked.is_some_and(|c| !state.participants.contains(&c)) && state.participants.len() < size).clicked()
                && let Some(c) = state.picked
            {
                state.participants.push(c);
                state.note = None;
            }
            ui.add_space(6.0);
            let removable = state.selected.is_some_and(|i| i < state.participants.len() && state.participants[i] != state.club);
            if controls::stepper(ui, "←", removable).clicked()
                && let Some(i) = state.selected
            {
                state.participants.remove(i);
                state.selected = None;
            }
        });
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            settings(state, ui, t);
            ui.add_space(8.0);
            participants(career, state, ui, t, files);
        });
    });
}

fn settings(state: &mut TournamentState, ui: &mut egui::Ui, t: &Translator) {
    egui::Grid::new("tournament-settings").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(RichText::new(t.text("friendly-tournament-name", None)).font(theme::regular(12.0)).color(theme::MUTED));
        ui.add(egui::TextEdit::singleline(&mut state.name).char_limit(49).desired_width(240.0));
        ui.end_row();
        ui.label(RichText::new(t.text("friendly-tournament-city", None)).font(theme::regular(12.0)).color(theme::MUTED));
        ui.add(egui::TextEdit::singleline(&mut state.city).char_limit(49).desired_width(240.0));
        ui.end_row();
        ui.label(RichText::new(t.text("friendly-tournament-formula", None)).font(theme::regular(12.0)).color(theme::MUTED));
        let mut index = TournamentFormula::ALL.iter().position(|&f| f == state.formula).unwrap_or(0);
        egui::ComboBox::from_id_salt("tournament-formula").width(240.0).selected_text(t.text(FORMULA_KEYS[index], None)).show_ui(ui, |ui| {
            for (i, key) in FORMULA_KEYS.iter().enumerate() {
                ui.selectable_value(&mut index, i, t.text(key, None));
            }
        });
        if TournamentFormula::ALL[index] != state.formula {
            // jH.AT(): the size changes, the clubs past it stay listed but out
            state.formula = TournamentFormula::ALL[index];
            state.note = None;
        }
        ui.end_row();
        ui.label("");
        ui.checkbox(&mut state.draw, RichText::new(t.text("friendly-tournament-draw", None)).font(theme::regular(12.0)));
        ui.end_row();
    });
}

/// `jH.pO()`: the participants, each with its group (A for the first four of two groups) or out
/// past the formula's size; moved up and down with the arrows (`jH.fz(int)`).
fn participants(career: &Career, state: &mut TournamentState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    let size = state.formula.teams();
    ui.horizontal(|ui| {
        modkit::strong(ui, &t.text("friendly-tournament-participants", Some(&args([("count", state.participants.len()), ("size", size)]))), 12.0, modkit::GOLD);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let selected = state.selected.filter(|&i| i < state.participants.len());
            if controls::stepper(ui, "↓", selected.is_some_and(|i| i + 1 < state.participants.len())).clicked()
                && let Some(i) = selected
            {
                state.participants.swap(i, i + 1);
                state.selected = Some(i + 1);
            }
            if controls::stepper(ui, "↑", selected.is_some_and(|i| i > 0)).clicked()
                && let Some(i) = selected
            {
                state.participants.swap(i, i - 1);
                state.selected = Some(i - 1);
            }
        });
    });
    ui.add_space(4.0);
    let world = &career.world;
    egui::ScrollArea::vertical().id_salt("tournament-participants").max_height(220.0).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, &c) in state.participants.iter().enumerate() {
            let group = if i >= size {
                None
            } else if state.draw {
                Some(t.text("friendly-tournament-group-draw", None))
            } else if size == 8 && i >= 4 {
                Some(t.text("friendly-tournament-group", Some(&args([("group", "B")]))))
            } else {
                Some(t.text("friendly-tournament-group", Some(&args([("group", "A")]))))
            };
            let selected = state.selected == Some(i);
            let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
            let fill = if selected { theme::SELECTION } else if response.hovered() { theme::HOVER } else { theme::CARD };
            ui.painter().rect_filled(rect, 4.0, fill);
            let y = rect.center().y;
            ui.painter().text(egui::pos2(rect.left() + 8.0, y), egui::Align2::LEFT_CENTER, format!("{}", i + 1), theme::bold(12.0), theme::MUTED);
            widgets::paint_club_badge(ui, files, world, c, egui::Rect::from_min_size(egui::pos2(rect.left() + 30.0, rect.top() + 3.0), egui::vec2(20.0, 20.0)));
            let color = if group.is_some() { theme::TEXT } else { theme::MUTED };
            ui.painter().text(egui::pos2(rect.left() + 56.0, y), egui::Align2::LEFT_CENTER, &world.club(c).name, theme::bold(12.0), color);
            let tag = group.unwrap_or_else(|| t.text("friendly-tournament-out", None));
            ui.painter().text(egui::pos2(rect.right() - 8.0, y), egui::Align2::RIGHT_CENTER, tag, theme::regular(11.0), theme::MUTED);
            if response.clicked() {
                state.selected = Some(i);
            }
        }
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let ready = state.participants.len() == size;
        if controls::button(ui, &t.text("friendly-tournament-create", None), controls::Kind::Primary, true).clicked() {
            // jH.pn(): exactly the formula's size
            if ready {
                state.note = None;
                state.created = true;
            } else {
                state.note = Some(t.text("friendly-tournament-need", Some(&args([("count", size)]))));
            }
        }
        if let Some(note) = &state.note {
            ui.add_space(8.0);
            ui.label(RichText::new(note).font(theme::bold(12.0)).color(theme::WARN));
        }
    });
    ui.add_space(4.0);
    ui.label(RichText::new(t.text("friendly-tournament-no-income", None)).font(theme::regular(11.0)).color(theme::MUTED));
}

/// The pre-season window's state.
pub struct PreSeasonState {
    tab: usize,
    friendlies: Option<FriendlyState>,
    tournament: TournamentState,
    error: Option<String>,
}

impl PreSeasonState {
    pub fn new(career: &mut Career, t: &Translator) -> Self {
        let club = career.human_club().unwrap_or(ClubId(0));
        let offer_friendlies = career.world.mods.pre_season.as_ref().is_some_and(|p| p.friendlies);
        let friendlies = offer_friendlies.then(|| FriendlyState::new(career, club));
        PreSeasonState { tab: 0, friendlies, tournament: TournamentState::new(t, club), error: None }
    }
}

/// The pre-season window: it stays until "Começar temporada", which makes the tournament when
/// one was set up (`jH.AU()`) and starts the season (`f.az()`, `f.V()`).
pub fn pre_season_window(s: &mut CareerScreen, state: &mut PreSeasonState, ctx: &egui::Context, t: &Translator, files: &GameFiles) -> bool {
    let mut started = false;
    let mut start = false;
    // the backdrop and Esc do not close it: a stray click would start the season
    let mut open = true;
    let frame = egui::Frame::new().fill(theme::PANEL).inner_margin(16);
    let year = s.career.world.game.start_year + s.career.world.season() - 1;
    motion::dialog(ctx, "pre-season", &mut open, egui::vec2(900.0, 620.0), frame, |ui, _| {
        ui.horizontal(|ui| {
            widgets::icon_glyph(ui, glyphs::SOCCER_BALL, 26.0, modkit::GOLD);
            ui.vertical(|ui| {
                ui.label(RichText::new(t.text("pre-season-title", Some(&args([("year", year)])))).font(theme::bold(20.0)).color(theme::TEXT));
                ui.label(RichText::new(t.text("pre-season-subtitle", None)).font(theme::regular(12.0)).color(theme::MUTED));
            });
            // Not in the original: a.jH has no way out but its button; the X leaves as the
            // button does, the season starting with whatever friendlies were set
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if widgets::close_button(ui) {
                    start = true;
                }
            });
        });
        ui.add_space(10.0);
        let mut names = Vec::new();
        if state.friendlies.is_some() {
            names.push(t.text("pre-season-tab-friendlies", None));
        }
        names.push(t.text("pre-season-tab-tournament", None));
        let tab = state.tab.min(names.len() - 1);
        if let Some(i) = controls::tabs(ui, &names, tab) {
            state.tab = i;
        }
        ui.add_space(10.0);
        let body = egui::vec2(ui.available_width(), ui.available_height() - 52.0);
        ui.allocate_ui(body, |ui| {
            ui.set_min_size(body);
            let friendlies_tab = state.friendlies.is_some() && tab == 0;
            if friendlies_tab {
                if let Some(f) = state.friendlies.as_mut() {
                    friendly_panel(&mut s.career, f, ui, t, files);
                }
            } else {
                tournament_panel(&mut s.career, &mut state.tournament, ui, t, files);
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if let Some(e) = &state.error {
                ui.label(RichText::new(e).font(theme::regular(12.0)).color(theme::BAD));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if controls::button(ui, &t.text("pre-season-start", None), controls::Kind::Primary, true).clicked() {
                    start = true;
                }
                ui.label(RichText::new(t.text("pre-season-start-hint", None)).font(theme::regular(11.0)).color(theme::MUTED));
            });
        });
        if start {
            let tour = &state.tournament;
            if tour.created {
                let name = if tour.name.trim().is_empty() { t.text("friendly-tournament-default-name", None) } else { tour.name.trim().to_owned() };
                let city = if tour.city.trim().is_empty() { t.text("friendly-tournament-default-city", None) } else { tour.city.trim().to_owned() };
                s.career.create_friendly_tournament(tour.participants.clone(), tour.formula, &name, &city, tour.draw);
            }
            // online, the room's host starts the season once everyone is ready
            if let Some(online) = s.online.as_mut() {
                online.set_ready(true);
                started = true;
            } else { match s.career.start_season() {
                Ok(()) => started = true,
                Err(CareerError::NotPortedYet(what)) => state.error = Some(t.text("status-not-ported", Some(&args([("what", what)])))),
                Err(CareerError::Read(e)) => state.error = Some(e),
            } }
        }
    });
    if let Some(f) = state.friendlies.as_mut() {
        fee_question(&mut s.career, f, ctx, t);
    }
    started
}
