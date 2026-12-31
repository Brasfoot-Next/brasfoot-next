//! The round screen (`a.dV`): the day's matches minute by minute. On top the match picked (the
//! human's first, `dV.Hr`), under it every match of the group (`dV.Hs`). A click picks a match
//! for the top; a double click, the button, Space or Enter opens the line-up and substitutions
//! window (`a.cD`), as the game does at half time (its option) and after a red card or an
//! injury of the human's club. The round can't be left before it ends.

#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};
#[cfg(target_arch = "wasm32")]
use web_time::{Duration, Instant};

use neofoot_engine::simulate::event_kind;
use neofoot_i18n::{Translator, args};
use neofoot_model::ids::{ClubId, CompetitionId, MatchId, PlayerId};
use neofoot_model::saved::{Match, MatchEvent};
use neofoot_model::world::World;
use neofoot_simulation::human::round::{LiveRound, LiveRow};
use neofoot_simulation::human::substitutions::{FIRST_MATCH_BENCH, MATCH_PLACES, MatchGrid, formation, match_grid};
use eframe::egui::{self, Color32, Rect, Stroke, pos2, vec2};

use crate::game_files::GameFiles;
use crate::glyphs;
use crate::layout::{self, MatchScore};
use crate::live_table::{LiveTables, Score};
use crate::screens::career::CareerScreen;
use crate::screens::menu::{self, Glyph};
use crate::screens::match_view::{self, Live, PitchPlay, SIDE_COLORS};
use crate::screens::pitch::{Kits, Worn, kit_area, kit_center, kit_side, paint_pitch};
use crate::screens::widgets::{self, crest};
use crate::{motion, theme, view};
use crate::screens::controls;

/// `aq.rz`: milliseconds between ticks with a human club playing, by speed (`getVelocidade()`).
const HUMAN_SPEEDS: [u64; 6] = [2000, 1200, 700, 450, 220, 100];
/// `aq.rA`: the same without one (`getVelocidadeNH()`).
const OTHER_SPEEDS: [u64; 6] = [1200, 700, 300, 100, 70, 30];

/// `MatchEvent::detail` of a penalty.
const PENALTY: i32 = 3;

/// The last minute the screen shows of each half, the added time included (`dV.qa()`).
const LAST_MINUTES: [i32; 2] = [48, 50];
/// The score on the pitch's corner, and its distance to the pitch's edges.
const BOARD: egui::Vec2 = vec2(204.0, 54.0);
const BOARD_MARGIN: f32 = 6.0;
/// Under the pitch with the score on its corner: the numbers and the narration.
const UNDER_PITCH: f32 = 160.0;
/// The controls under that panel, with the space over them.
const CONTROLS: f32 = 53.0;
/// The inner margin of the featured match's panel.
const PANEL_MARGIN: f32 = 14.0;

pub struct RoundState {
    pub round: LiveRound,
    /// The windows of the penalties (`a.gh`, `a.gb`, `a.C`, `a.bg`).
    penalties: crate::screens::penalties::Penalties,
    pub paused: bool,
    pub last_tick: Instant,
    /// The match on top.
    featured: Option<MatchId>,
    /// Every row the day has shown, group after group: the list once the round is over, so the
    /// human's match and its ratings can be seen after the other groups played.
    history: Vec<LiveRow>,
    /// The play drawn for the match on top.
    pitch: Option<PitchPlay>,
    /// The window `a.cD` when open.
    substitutions: Option<SubstitutionsWindow>,
    /// `dV.GV`: the window of the human's match is asked for.
    pub window_asked: bool,
    /// Online, on a player's screen: the player the host's round waits for, if another.
    pub remote_wait: Option<String>,
    /// The day's tables before its matches, for the places each club is winning or losing.
    tables: Option<LiveTables>,
}

/// `a.cD`: the two sides of a match, the one shown and the human's moves.
struct SubstitutionsWindow {
    game_match: MatchId,
    grids: [MatchGrid; 2],
    /// `cD.Di` - 1
    tab: usize,
    /// The side the human may change, if one is his.
    editable: Option<usize>,
    /// `cD.Dg`
    half_time: bool,
    dragging: Option<usize>,
    selected: Option<usize>,
    /// Opened this frame: the key that opened it does not close it.
    fresh: bool,
}

impl RoundState {
    pub fn new(round: LiveRound) -> Self {
        let mut state = RoundState { round, paused: false, last_tick: Instant::now(), featured: None, history: Vec::new(), pitch: None, substitutions: None, window_asked: false, remote_wait: None, tables: None, penalties: Default::default() };
        state.after_step(false);
        state
    }

    /// Online, on a player's screen: the round as the host's screen has it after a minute.
    pub fn show_remote(&mut self, round: LiveRound) {
        let was_on = self.round.on;
        self.round = round;
        self.after_step(was_on);
    }

    /// Online: the host no longer waits for this player's window.
    pub fn close_substitutions(&mut self) {
        self.substitutions = None;
    }

    /// Keeps the rows on screen in the day's history, with their goals.
    fn remember_rows(&mut self) {
        remember_rows(&mut self.history, self.round.rows());
    }

    /// After the round moved: a new group puts its human match on top (else its first); the
    /// end of the day puts back the human's match, whose ratings are then ready.
    fn after_step(&mut self, was_on: bool) {
        self.remember_rows();
        let rows = self.shown_rows();
        if self.round.on {
            if self.featured.is_none_or(|f| !rows.iter().any(|r| r.game_match == Some(f))) {
                self.featured = rows.iter().find(|r| r.human).or_else(|| rows.iter().find(|r| r.game_match.is_some())).and_then(|r| r.game_match);
            }
        } else if was_on || self.featured.is_none() {
            self.featured = rows.iter().find(|r| r.human).or_else(|| rows.iter().find(|r| r.game_match.is_some())).and_then(|r| r.game_match).or(self.featured);
        }
    }

    /// The penalties of a match whose result the windows did not tell yet: the event, and the side
    /// of a goal the score already counts.
    fn held_penalties(&self, world: &World, m: MatchId, now: f64) -> Vec<(usize, Option<usize>)> {
        if !self.round.on {
            return Vec::new();
        }
        let (asked, untold) = self.penalties.untold(&self.round, m, now);
        held_penalties(world.game_match(m), asked, untold)
    }

    /// The goals of a match's row the player has seen: not the ones the pitch has not scored yet,
    /// nor the penalties not told yet.
    fn shown_goals(&self, world: &World, m: MatchId, goals: [i32; 2], now: f64) -> [i32; 2] {
        if !self.round.on {
            return goals;
        }
        let to_come = self.pitch.as_ref().filter(|p| p.game_match() == m).map(|p| p.goals_to_come()).unwrap_or_default();
        let held = self.held_penalties(world, m, now);
        [0, 1].map(|side| goals[side] - to_come[side] - held.iter().filter(|(_, s)| *s == Some(side)).count() as i32)
    }

    /// Whether an event is on screen already: a goal once the ball is in, a penalty once told.
    fn waits(&self, m: MatchId, event: usize, held: &[(usize, Option<usize>)]) -> bool {
        self.round.on && (held.iter().any(|(e, _)| *e == event) || self.pitch.as_ref().is_some_and(|p| p.game_match() == m && p.waits(event)))
    }

    /// Whether a goal is on its way on the pitch: the clock waits for it, or the ball would go in
    /// minutes after the goal's own.
    fn goal_on_its_way(&self) -> bool {
        self.pitch.as_ref().is_some_and(|p| self.featured == Some(p.game_match()) && p.goals_to_come() != [0, 0])
    }

    /// The rows the list shows: the group on screen, or the whole day once it is over.
    fn shown_rows(&self) -> Vec<LiveRow> {
        if self.round.on { self.round.rows().to_vec() } else { self.history.clone() }
    }
}

fn remember_rows(history: &mut Vec<LiveRow>, rows: &[LiveRow]) {
    for row in rows {
        let known = history.iter_mut().find(|r| match row.game_match {
            Some(m) => r.game_match == Some(m),
            None => r.game_match.is_none() && r.competition == row.competition,
        });
        match known {
            Some(r) => r.goals = row.goals,
            None => history.push(row.clone()),
        }
    }
}

/// The last penalties the match has shown, as many as were not told: `asked` is one that still
/// waits for its taker, which the score does not count.
fn held_penalties(g: &Match, asked: bool, untold: usize) -> Vec<(usize, Option<usize>)> {
    let penalty = |e: &MatchEvent| e.done && (e.kind == event_kind::MISSED_PENALTY || e.kind == event_kind::GOAL && e.detail == PENALTY);
    let last = g.events.iter().enumerate().rev().filter(|(_, e)| penalty(e)).take(untold + usize::from(asked));
    last.enumerate()
        .map(|(i, (event, e))| {
            let counted = e.kind == event_kind::GOAL && !(asked && i == 0);
            (event, if counted { [g.home, g.away].iter().position(|&c| c.is_some() && c == e.club) } else { None })
        })
        .collect()
}

pub fn window(s: &mut CareerScreen, opt_state: &mut Option<RoundState>, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let Some(state) = opt_state.as_mut() else {
        *open = false;
        return;
    };
    // the round can't be left halfway: Esc and the backdrop do nothing until it ends
    let mut still_open = true;
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
    motion::dialog(ctx, "live-round", &mut still_open, motion::DialogSize::Large, frame, |ui, _| {
        body(s, state, ui, t, files, open);
    });
    if let Some(mut window) = state.substitutions.take() {
        let mut keep = true;
        substitutions_window(s, state, &mut window, ctx, t, files, &mut keep);
        if keep {
            state.substitutions = Some(window);
        } else {
            state.last_tick = Instant::now();
            crate::online::send_round_move(s, neofoot_online::protocol::RoundMove::Done);
        }
    } else {
        penalties(s, state, ctx, t, files);
    }
}

/// The penalties' windows over the round's; an answer moves the round on.
fn penalties(s: &mut CareerScreen, state: &mut RoundState, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    use crate::screens::penalties::{Board, Done};
    let asks = !crate::online::round_is_remote(s);
    if !state.penalties.holds(&state.round) {
        return;
    }
    let world = &s.career.world;
    let now = ctx.input(|i| i.time);
    let goals = state.round.rows().iter().filter(|r| r.human).filter_map(|r| r.game_match.map(|m| (m, state.shown_goals(world, m, r.goals, now)))).collect();
    let board = Board { time: time_text(t, state), goals };
    let Some(done) = state.penalties.show(ctx, t, files, world, &state.round, &board, asks) else { return };
    let asked = match done {
        Done::Taker(taker) => s.career.answer_penalty_taker(&mut state.round, taker),
        Done::Order(order) => s.career.answer_shootout_order(&mut state.round, order),
    };
    state.last_tick = Instant::now();
    state.after_step(true);
    let asked = if s.online.is_some() { crate::online::after_tick(s, &state.round, asked, crate::online::clock()) } else { asked };
    if let Some((m, half_time)) = asked {
        open_substitutions(s, state, m, half_time);
    }
}

fn open_substitutions(s: &CareerScreen, state: &mut RoundState, m: MatchId, half_time: bool) {
    open_substitutions_for(&s.career, state, m, half_time);
}

/// The window `a.cD` of a match on the round's screen; the side the player may change is his
/// club's.
pub fn open_substitutions_for(career: &crate::career::Career, state: &mut RoundState, m: MatchId, half_time: bool) {
    let world = &career.world;
    let mine = career.human_club();
    let g = world.game_match(m);
    let editable = [g.home, g.away].iter().position(|c| *c == mine && mine.is_some()).or_else(|| if career.me.is_some() { None } else { [g.home, g.away].iter().position(|c| c.is_some_and(|c| world.club(c).human)) });
    state.substitutions = Some(SubstitutionsWindow {
        game_match: m,
        grids: [match_grid(world, m, 0), match_grid(world, m, 1)],
        tab: editable.unwrap_or(0),
        editable,
        half_time,
        dragging: None,
        selected: None,
        fresh: true,
    });
}

fn speed_index(world: &World, state: &RoundState) -> usize {
    let human = state.round.rows().iter().any(|r| r.human);
    let speed = if human { world.game.speed } else { world.game.speed_non_human };
    speed.clamp(0, 5) as usize
}

fn body(s: &mut CareerScreen, state: &mut RoundState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, open: &mut bool) {
    // the day's results get to the tables when the round ends, so they are kept from its start
    if state.tables.is_none() && state.round.on {
        state.tables = Some(LiveTables::of_today(&s.career.world));
    }
    // the timer (`dV.GO`): one tick per interval while nothing else is on screen
    let human = state.round.rows().iter().any(|r| r.human);
    let interval = Duration::from_millis(if human { HUMAN_SPEEDS } else { OTHER_SPEEDS }[speed_index(&s.career.world, state)]);
    // online, a player's screen only shows the host's round, and the host's waits while a
    // player's window holds it
    let remote = crate::online::round_is_remote(s);
    let held = crate::online::round_held(s);
    let penalties = state.penalties.holds(&state.round);
    if penalties {
        state.last_tick = Instant::now();
    }
    if !remote && !held && !penalties && !state.paused && state.round.on && state.substitutions.is_none() {
        if state.last_tick.elapsed() >= interval && !state.goal_on_its_way() {
            let asked = s.career.step_live_round(&mut state.round);
            state.last_tick = Instant::now();
            state.after_step(true);
            let asked = if s.online.is_some() { crate::online::after_tick(s, &state.round, asked, crate::online::clock()) } else { asked };
            if let Some((m, half_time)) = asked {
                open_substitutions(s, state, m, half_time);
            }
        }
        ui.ctx().request_repaint_after(interval.saturating_sub(state.last_tick.elapsed()).max(Duration::from_millis(16)));
    }
    if held {
        state.last_tick = Instant::now();
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }

    header(state, ui, t);
    ui.add_space(12.0);
    let mut open_window = None;
    let mut table = None;
    // the two panels take the height the controls leave
    let corner = layout::match_score() == MatchScore::Corner && state.round.on;
    let list_height = (ui.available_height() - if corner { 0.0 } else { 50.0 }).max(240.0);
    // with the score on the corner the controls are under the pitch, and the list goes down to the
    // window's edge
    let panel_height = if corner { (list_height - CONTROLS).max(240.0) } else { list_height };
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() * 0.56);
            if let Some(m) = state.featured {
                let rows = state.shown_rows();
                let row = rows.iter().find(|r| r.game_match == Some(m));
                let goals = row.map(|r| r.goals).unwrap_or_default();
                let live_numbers = row.is_some_and(|r| r.human);
                let speed = speed_index(&s.career.world, state);
                if featured_match(ui, t, files, &s.career.world, state, m, goals, panel_height, live_numbers, speed) {
                    open_window = Some(m);
                }
            } else if corner {
                ui.add_space(panel_height);
            }
            if corner {
                ui.add_space(12.0);
                // the pitch's width: a button on each of its sides
                let row = egui::Frame::new().inner_margin(egui::Margin::symmetric(PANEL_MARGIN as i8, 0)).show(ui, |ui| controls(s, state, ui, t, open)).response.rect;
                // and between them the one of the line-ups
                if let Some(m) = state.featured.filter(|_| state.round.on) {
                    let mut middle = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::top_down(egui::Align::Center)));
                    if controls::button(&mut middle, &lineups_button(t, &s.career.world, m), controls::Kind::Secondary, true).clicked() {
                        open_window = Some(m);
                    }
                }
            }
        });
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            match match_list(state, ui, t, files, &s.career.world, &s.career.runtime.clock, list_height) {
                Some(FromList::Match(m)) => open_window = Some(m),
                Some(FromList::Table(c)) => table = Some(c),
                None => {}
            }
        });
    });
    if !corner {
        ui.add_space(12.0);
        controls(s, state, ui, t, open);
    }
    if let Some(c) = table {
        s.open_table(Some(c));
    }
    // dW: Space and Enter ask for the window of the human's match
    if state.substitutions.is_none() && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)) && state.round.on {
        state.window_asked = true;
    }
    if std::mem::take(&mut state.window_asked) {
        open_window = state.round.human_row().and_then(|r| r.game_match);
    }
    if let Some(m) = open_window
        && state.substitutions.is_none()
    {
        if remote {
            // the window of a player opens when the host holds the round for him
            if state.round.on && s.career.human_club().is_some_and(|c| {
                let g = s.career.world.game_match(m);
                g.home == Some(c) || g.away == Some(c)
            }) {
                crate::online::send_round_move(s, neofoot_online::protocol::RoundMove::Pause);
            }
        } else {
            open_substitutions(s, state, m, false);
        }
    }
}

/// `dV.uh` and `dV.Hf`: the time and its bar.
fn time_text(t: &Translator, state: &RoundState) -> String {
    let (minute, half) = (state.round.minute(), state.round.half());
    if !state.round.on {
        t.text("live-round-finished", None)
    } else if state.round.is_over() {
        t.text("live-round-full-time", None)
    } else if half == 2 && minute == 0 {
        t.text("live-round-half-time", None)
    } else if minute >= 45 {
        t.text("live-round-added-time", Some(&args([("half", half)])))
    } else {
        t.text("live-round-clock", Some(&args([("minute", minute), ("half", half)])))
    }
}

/// The match on top shows its score on the pitch: the player's choice, while there is a pitch.
fn score_on_corner(state: &RoundState) -> bool {
    layout::match_score() == MatchScore::Corner && state.round.on && state.featured.is_some()
}

/// Where a score and, in a tie's second leg, the first leg's under it are written.
struct ScorePlace {
    center: egui::Pos2,
    size: f32,
    /// With the first leg: how far each goes from the center, and the first leg's size.
    up: f32,
    down: f32,
    first_size: f32,
}

/// The score of a match in its box. Not in the original: the first leg's score under it, with the
/// "x" of both on one axis.
fn paint_score(ui: &egui::Ui, t: &Translator, world: &World, m: MatchId, goals: [i32; 2], area: Rect, place: ScorePlace) {
    let line = |goals: [i32; 2], y: f32, size: f32, color: Color32| {
        let layout = |text: String| ui.painter().layout_no_wrap(text, theme::bold(size), color);
        let [home, away] = goals.map(|g| layout(g.to_string()).size().x);
        let score = layout(t.text("live-round-score", Some(&args([("home", goals[0]), ("away", goals[1])]))));
        // what is between the goals stays in the center, whatever the numbers' widths
        let left = place.center.x - (score.size().x + home - away) / 2.0;
        ui.painter().galley(pos2(left, y - score.size().y / 2.0), score, color);
    };
    let Some(first) = view::first_leg_goals(world, m) else {
        line(goals, place.center.y, place.size, Color32::WHITE);
        return;
    };
    line(goals, place.center.y - place.up, place.size, Color32::WHITE);
    line(first, place.center.y + place.down, place.first_size, theme::STAR);
    if let Some(tip) = widgets::first_leg_text(t, world, m) {
        ui.interact(area, ui.scope_id().with(("first-leg", m)), egui::Sense::hover()).on_hover_text(t.text("first-leg", Some(&args([("score", tip)]))));
    }
}

/// Not in the original: the score on the pitch's top left corner. The crests, each over its
/// side's color, and the clock.
#[allow(clippy::too_many_arguments)]
fn score_board(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, state: &RoundState, m: MatchId, clubs: [ClubId; 2], goals: [i32; 2], pitch: Rect) {
    let board = Rect::from_min_size(pitch.min + egui::Vec2::splat(BOARD_MARGIN), BOARD);
    ui.painter().rect_filled(board, 10.0, theme::HEADER.gamma_multiply(0.88));
    let y = board.center().y;
    for (side, (club, x)) in clubs.into_iter().zip([25.0, 125.0]).enumerate() {
        let center = pos2(board.left() + x, y - 3.0);
        paint_crest(ui, files, world, club, Rect::from_center_size(center, vec2(32.0, 32.0)));
        ui.painter().rect_filled(Rect::from_center_size(pos2(center.x, board.bottom() - 7.0), vec2(24.0, 3.0)), 1.5, SIDE_COLORS[side]);
        ui.interact(Rect::from_center_size(center, vec2(34.0, 40.0)), ui.scope_id().with(("board-crest", side)), egui::Sense::hover()).on_hover_text(&world.club(club).name);
    }
    let center = pos2(board.left() + 75.0, y);
    paint_score(ui, t, world, m, goals, Rect::from_center_size(center, vec2(62.0, BOARD.y)), ScorePlace { center, size: 22.0, up: 7.0, down: 14.0, first_size: 12.0 });
    clock_dial(ui, t, state, pos2(board.right() - 29.0, y));
}

/// The clock: a circle of 60 minutes, as a real one. The added time goes on after the 45 minutes,
/// in another color and at the same pace, and the circle stays where each half ended.
fn clock_dial(ui: &mut egui::Ui, t: &Translator, state: &RoundState, center: egui::Pos2) {
    const RADIUS: f32 = 21.0;
    /// The part of the circle of the 45 minutes.
    const REGULAR: f32 = 45.0 / 60.0;
    let (minute, half) = (state.round.minute(), state.round.half());
    let over = state.round.is_over();
    let half_time = !over && half == 2 && minute == 0;
    let last = LAST_MINUTES[usize::from(half == 2 && !half_time)];
    let shown = if over || half_time { last } else { minute.min(last) };
    let added = (shown - 45).max(0);
    let played = shown.clamp(0, 45) as f32 / 45.0;

    let arc = |from: f32, to: f32, color: Color32| {
        let steps = ((to - from) * 48.0).ceil().max(1.0);
        let points = (0..=steps as i32)
            .map(|i| {
                let angle = std::f32::consts::TAU * (from + (to - from) * i as f32 / steps - 0.25);
                center + RADIUS * vec2(angle.cos(), angle.sin())
            })
            .collect();
        ui.painter().add(egui::Shape::line(points, Stroke::new(4.0, color)));
    };
    arc(0.0, REGULAR, theme::GOOD.gamma_multiply(0.22));
    arc(REGULAR, 1.0, theme::STAR.gamma_multiply(0.22));
    if played > 0.0 {
        arc(0.0, REGULAR * played, theme::GOOD);
    }
    if added > 0 {
        arc(REGULAR, (REGULAR + added as f32 / 60.0).min(1.0), theme::STAR);
    }

    let text = |y: f32, text: String, font: egui::FontId, color: Color32| ui.painter().text(center + vec2(0.0, y), egui::Align2::CENTER_CENTER, text, font, color);
    if over || half_time {
        text(0.0, t.text(if over { "live-round-dial-over" } else { "live-round-dial-half-time" }, None), theme::bold(12.0), Color32::WHITE);
    } else {
        let (key, minute, size, color) = if added > 0 { ("live-round-dial-added", added, 12.0, theme::STAR) } else { ("live-round-dial-minute", minute, 14.0, Color32::WHITE) };
        text(-4.0, t.text(key, Some(&args([("minute", minute)]))), theme::bold(size), color);
        text(9.0, t.text("live-round-dial-half", Some(&args([("half", half)]))), theme::regular(9.0), theme::TEXT);
    }
    ui.interact(Rect::from_center_size(center, vec2(48.0, 48.0)), ui.scope_id().with("board-clock"), egui::Sense::hover()).on_hover_text(time_text(t, state));
}

fn header(state: &RoundState, ui: &mut egui::Ui, t: &Translator) {
    ui.horizontal(|ui| {
        widgets::icon_glyph(ui, glyphs::SOCCER_BALL, 24.0, theme::ACCENT);
        ui.add_space(6.0);
        let title = if state.round.on { "live-round-title" } else { "live-round-full-time" };
        ui.label(egui::RichText::new(t.text(title, None)).font(theme::bold(18.0)));
        // the competitions and their rounds (`dV.Hg`) are the titles of the list
        // with the score on the pitch's corner the clock is there, around the minute
        if score_on_corner(state) || !state.round.on {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let progress = state.round.minute().clamp(0, 45) as f32 / 45.0;
            let (bar, _) = ui.allocate_exact_size(vec2(160.0, 8.0), egui::Sense::hover());
            ui.painter().rect_filled(bar, 4.0, theme::HEADER);
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * progress, bar.height())), 4.0, theme::GOOD);
            ui.add_space(10.0);
            egui::Frame::new().fill(theme::ACCENT.gamma_multiply(0.2)).corner_radius(12).inner_margin(egui::Margin::symmetric(12, 4)).show(ui, |ui| {
                ui.label(egui::RichText::new(time_text(t, state)).font(theme::bold(14.0)).color(theme::TEXT));
            });
        });
    });
}

/// The match on top (`dV.Hr`): the clubs and the score; while it is played the pitch with the
/// play, the numbers and the events of each side; once the round is over the players' ratings.
/// True when its button asks for the window.
#[allow(clippy::too_many_arguments)]
fn featured_match(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, state: &mut RoundState, m: MatchId, goals: [i32; 2], height: f32, live_numbers: bool, speed: usize) -> bool {
    let g = world.game_match(m);
    let (Some(h), Some(a)) = (g.home, g.away) else { return false };
    if !state.round.on {
        final_match(ui, t, files, world, m, [h, a], goals, height);
        return false;
    }
    let corner = score_on_corner(state);
    let now = ui.input(|i| i.time);
    let held = state.held_penalties(world, m, now);
    let (minute, half) = (state.round.minute(), state.round.half());
    let live = Live {
        running: !state.paused && state.substitutions.is_none(),
        minute: (half, minute),
        playing: !(state.round.is_over() || half == 1 && minute > 48),
        live_numbers,
        // the slowest speed plays as is, the faster ones up to three times faster
        speed: [1.0, 1.3, 1.8, 2.2, 2.6, 3.0][speed.min(5)],
        held: held.iter().map(|(event, _)| *event).collect(),
        board: if corner { BOARD.x + BOARD_MARGIN } else { 0.0 },
    };
    if state.pitch.as_ref().is_none_or(|p| p.game_match() != m) {
        state.pitch = Some(PitchPlay::new(m));
    }
    // before the score: the minute's goals wait for the pitch from this frame on
    if let Some(play) = state.pitch.as_mut() {
        play.step(ui.ctx(), t, world, &live);
    }
    // goals the pitch has not scored yet wait, in the score and in the events
    let goals = state.shown_goals(world, m, goals, now);
    let mut clicked = false;
    menu::panel().inner_margin(PANEL_MARGIN).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(height - 28.0);
        let top = ui.cursor().top();
        let width = ui.available_width();
        if !corner {
            score_line(ui, t, files, world, m, [h, a], goals);
        }
        shootout(ui, t, g);
        if !corner {
            ui.add_space(8.0);
        }
        // what is left under the score, the button and the numbers apart
        let used = ui.cursor().top() - top;
        let room = (height - 28.0 - used).max(200.0);
        // clamp() panics with its max under its min: a narrow window keeps the 150
        let under = if corner { 10.0 + UNDER_PITCH } else { 22.0 + 40.0 + 96.0 + 44.0 };
        let pitch_height = (room - under).clamp(150.0, (width * 0.5).max(150.0));
        let size = vec2(width.min(pitch_height * 2.1), pitch_height);
        if let Some(play) = state.pitch.as_mut() {
            let pitch = ui.vertical_centered(|ui| match_view::pitch(ui, t, world, play, &live, size)).inner;
            if corner {
                score_board(ui, t, files, world, state, m, [h, a], goals, pitch);
            }
            if let Some(play) = state.pitch.as_ref() {
                change_of_ends(ui, t, files, world, play, [h, a], pitch);
            }
        }
        ui.add_space(if corner { 10.0 } else { 4.0 });
        // the numbers, side by side
        let stats = numbers(g);
        if corner {
            // the numbers one under the other, the narration and the events beside them
            let events_height = (height - 28.0 - (ui.cursor().top() - top)).max(UNDER_PITCH);
            let (area, _) = ui.allocate_exact_size(vec2(width, events_height), egui::Sense::hover());
            let (left, right) = area.split_left_right_at_fraction(0.42);
            let mut numbers = ui.new_child(egui::UiBuilder::new().max_rect(left.with_max_x(left.right() - 12.0)));
            numbers.spacing_mut().item_spacing.y = 0.0;
            // all of them closer together, or the first ones where they do not fit
            let shown = ((events_height + 4.0) / (STAT_HEIGHT + 4.0)).floor().clamp(3.0, stats.len() as f32);
            let gap = ((events_height - shown * STAT_HEIGHT) / (shown - 1.0)).clamp(4.0, 14.0);
            for (i, (key, home, away, percent)) in stats.into_iter().take(shown as usize).enumerate() {
                if i > 0 {
                    numbers.add_space(gap);
                }
                stat_bar(&mut numbers, &t.text(key, None), home, away, percent);
            }
            let mut told = ui.new_child(egui::UiBuilder::new().max_rect(right.with_min_x(right.left() + 12.0)));
            let (strip, _) = told.allocate_exact_size(vec2(told.available_width(), 28.0), egui::Sense::hover());
            told.painter().rect_filled(strip, 8.0, theme::CARD);
            let play = state.pitch.as_ref().filter(|p| p.game_match() == m);
            if let Some(play) = play {
                match_view::narration(&told, t, world, play, &live, strip);
            }
            told.add_space(2.0);
            let told_height = told.available_height();
            egui::ScrollArea::vertical().id_salt(("round-story", m.0)).max_height(told_height).auto_shrink([false, false]).show(&mut told, |ui| {
                story(ui, t, world, m, play, &live);
            });
            // the crowd is in the list and the button is with the controls
            return;
        } else {
            ui.columns(3, |cols| {
                for (i, (key, home, away, percent)) in stats.into_iter().take(3).enumerate() {
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 0)).show(&mut cols[i], |ui| {
                        stat_bar(ui, &t.text(key, None), home, away, percent);
                    });
                }
            });
        }
        if !corner {
            ui.add_space(6.0);
            // the events of each side, as far as the screen has shown them, the last ones in view
            let events_height = (height - 28.0 - (ui.cursor().top() - top) - 44.0).max(40.0);
            egui::ScrollArea::vertical().id_salt(("round-events", m.0)).max_height(events_height).auto_shrink([false, true]).stick_to_bottom(true).show(ui, |ui| {
                ui.columns(2, |cols| {
                    for (side, club) in [(0, h), (1, a)] {
                        let ui = &mut cols[side];
                        let align = if side == 0 { egui::Align::Max } else { egui::Align::Min };
                        ui.with_layout(egui::Layout::top_down(align), |ui| {
                            let waits = |i: usize| state.waits(m, i, &held);
                            for (_, e) in g.events.iter().enumerate().filter(|(i, e)| e.done && e.club == Some(club) && e.kind != event_kind::ASSIST && !waits(*i)) {
                                event_line(ui, t, world, e, side == 0);
                            }
                        });
                    }
                });
            });
        }
        let crowd: i32 = g.attendance.iter().sum();
        let crowd = (crowd > 0).then(|| {
            t.text(
                "live-round-attendance",
                Some(&args([("crowd", crate::format::thousands(t, crowd as i64)), ("income", crate::format::money(t, g.income as i64))])),
            )
        });
        if let Some(text) = crowd {
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(text).font(theme::regular(11.0)).color(theme::MUTED));
            });
        }
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            clicked = controls::button(ui, &lineups_button(t, world, m), controls::Kind::Secondary, state.round.on).clicked();
        });
    });
    clicked
}

/// The numbers of a match: the catalog key, each side's, and whether they are percentages.
fn numbers(g: &Match) -> [(&'static str, i32, i32, bool); 5] {
    let at = |list: &[i32], side: usize, none: i32| list.get(side).copied().unwrap_or(none);
    [
        ("live-round-stat-possession", at(&g.possession, 0, 50), at(&g.possession, 1, 50), true),
        ("live-round-stat-shots", at(&g.shots, 0, 0), at(&g.shots, 1, 0), false),
        ("live-round-stat-on-target", at(&g.shots_on_target, 0, 0), at(&g.shots_on_target, 1, 0), false),
        ("live-round-stat-tackles", at(&g.tackles, 0, 0), at(&g.tackles, 1, 0), false),
        ("live-round-stat-misplaced", at(&g.values_gc, 0, 0), at(&g.values_gc, 1, 0), false),
    ]
}

/// The shoot-out, once it is played (`gi` is {-1, -1} before).
fn shootout(ui: &mut egui::Ui, t: &Translator, g: &Match) {
    if let [p0, p1] = g.penalty_shootout[..]
        && p0 >= 0
        && p1 >= 0
    {
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(t.text("live-round-penalties", Some(&args([("home", p0), ("away", p1)])))).font(theme::bold(12.0)).color(theme::ACCENT));
        });
    }
}

/// The match on top once the round is over: the score with who scored, the best on the pitch and
/// the players' ratings; in a panel of their own, the numbers.
#[allow(clippy::too_many_arguments)] // the match, its clubs and its shown score, as score_line
fn final_match(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, m: MatchId, clubs: [ClubId; 2], goals: [i32; 2], height: f32) {
    const GAP: f32 = 10.0;
    const MARGIN: f32 = 12.0;
    let g = world.game_match(m);
    let stats = numbers(g);
    let under = 2.0 * MARGIN + 28.0 + DUEL_HEIGHT * stats.len() as f32;
    let above = height - under - GAP;
    ui.spacing_mut().item_spacing.y = 0.0;
    menu::panel().inner_margin(egui::Margin::symmetric(16, MARGIN as i8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let top = ui.cursor().top();
        score_line(ui, t, files, world, m, clubs, goals);
        shootout(ui, t, g);
        scorers(ui, t, world, g, clubs);
        ui.add_space(6.0);
        let room = above - 2.0 * MARGIN - (ui.cursor().top() - top);
        match_view::final_ratings(ui, t, files, world, m, room);
    });
    ui.add_space(GAP);
    menu::panel().inner_margin(egui::Margin::symmetric(16, MARGIN as i8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        menu::panel_title(ui, &t.text("match-details-stats-heading", None), |_| {});
        for (key, home, away, percent) in stats {
            duel_bar(ui, &t.text(key, None), [home, away], percent);
        }
    });
}

/// Who scored, under his side of the score: each name once, with all his minutes.
fn scorers(ui: &mut egui::Ui, t: &Translator, world: &World, g: &Match, clubs: [ClubId; 2]) {
    let sides = clubs.map(|club| goals_by_player(g, club));
    if sides.iter().all(|s| s.is_empty()) {
        return;
    }
    // one player a line, his minutes next to the ball; from the fifth on, in a second column, so
    // that a rout leaves the ratings their room
    const LINE: f32 = 19.0;
    const LINES: usize = 4;
    ui.add_space(2.0);
    let lines = sides.iter().map(Vec::len).max().unwrap_or(0).min(LINES);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), LINE * lines as f32), egui::Sense::hover());
    for (side, list) in sides.into_iter().enumerate() {
        let out = if side == 0 { -1.0 } else { 1.0 };
        let all = rect.width() / 2.0 - 8.0;
        let width = if list.len() > LINES { all / 2.0 } else { all };
        let texts: Vec<String> = list
            .into_iter()
            .map(|(p, own, minutes)| {
                let player = p.map(|p| world.player(p).name.clone()).unwrap_or_default();
                t.text(if own { "live-round-scorer-own" } else { "live-round-scorer" }, Some(&args([("player", player), ("minutes", minutes.join(", "))])))
            })
            .collect();
        let mut cut = texts.len() > 2 * LINES;
        for (i, text) in texts.iter().take(2 * LINES).enumerate() {
            let y = rect.top() + LINE * ((i % LINES) as f32 + 0.5);
            let x = rect.center().x + out * (8.0 + width * (i / LINES) as f32);
            paint_event_kind(ui.painter(), Rect::from_center_size(pos2(x + out * 8.0, y), vec2(13.0, 13.0)), event_kind::GOAL);
            let shown = widgets::fit_text(ui.painter(), text, theme::regular(12.5), width - 26.0);
            cut |= shown != *text;
            let align = if side == 0 { egui::Align2::RIGHT_CENTER } else { egui::Align2::LEFT_CENTER };
            ui.painter().text(pos2(x + out * 20.0, y), align, shown, theme::regular(12.5), theme::TEXT);
        }
        if cut {
            let half = Rect::from_two_pos(pos2(rect.center().x, rect.top()), pos2(rect.center().x + out * rect.width() / 2.0, rect.bottom()));
            ui.interact(half, ui.scope_id().with(("scorers", side)), egui::Sense::hover()).on_hover_text(texts.join("\n"));
        }
    }
}

/// The minute of an event in the whole match, the added time apart. Not in the original, which
/// counts each half from zero.
fn match_minute(e: &MatchEvent) -> String {
    let before = if e.half == 2 { 45 } else { 0 };
    if e.minute > 45 { format!("{}+{}'", before + 45, e.minute - 45) } else { format!("{}'", before + e.minute) }
}

/// The goals of a side by who scored them, in the order of each one's first; his own goals apart.
fn goals_by_player(g: &Match, club: ClubId) -> Vec<(Option<PlayerId>, bool, Vec<String>)> {
    let mut list: Vec<(Option<PlayerId>, bool, Vec<String>)> = Vec::new();
    for e in g.events.iter().filter(|e| e.done && e.kind == event_kind::GOAL && e.club == Some(club)) {
        let own = e.detail == match_view::OWN_GOAL;
        match list.iter_mut().find(|(p, o, _)| *p == e.player && *o == own) {
            Some((_, _, minutes)) => minutes.push(match_minute(e)),
            None => list.push((e.player, own, vec![match_minute(e)])),
        }
    }
    list
}

const DUEL_HEIGHT: f32 = 22.0;

/// A number of both sides, each with its bar in its color from the middle out.
fn duel_bar(ui: &mut egui::Ui, label: &str, values: [i32; 2], percent: bool) {
    const NUMBER: f32 = 44.0;
    const NAME: f32 = 116.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), DUEL_HEIGHT), egui::Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    p.text(c, egui::Align2::CENTER_CENTER, label, theme::regular(12.0), theme::MUTED);
    let total = values[0] + values[1];
    let width = rect.width() / 2.0 - NAME / 2.0 - NUMBER;
    for (side, value) in values.into_iter().enumerate() {
        let out = if side == 0 { -1.0 } else { 1.0 };
        let inner = c.x + out * NAME / 2.0;
        let bar = |width: f32| Rect::from_two_pos(pos2(inner, c.y - 3.5), pos2(inner + out * width, c.y + 3.5));
        p.rect_filled(bar(width), 3.0, theme::HEADER);
        if value > 0 {
            p.rect_filled(bar(width * value as f32 / total as f32), 3.0, SIDE_COLORS[side]);
        }
        let text = if percent { format!("{value}%") } else { value.to_string() };
        p.text(pos2(inner + out * (width + NUMBER / 2.0), c.y), egui::Align2::CENTER_CENTER, text, theme::bold(12.5), theme::TEXT);
    }
}

/// The clubs with the score on one line, over the pitch.
fn score_line(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, m: MatchId, clubs: [ClubId; 2], goals: [i32; 2]) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 56.0), egui::Sense::hover());
    let score = Rect::from_center_size(rect.center(), vec2(120.0, 48.0));
    ui.painter().rect_filled(score, 10.0, theme::HEADER);
    paint_score(ui, t, world, m, goals, score, ScorePlace { center: score.center(), size: 28.0, up: 7.0, down: 14.0, first_size: 12.0 });
    for (side, club) in clubs.into_iter().enumerate() {
        let crest_center = if side == 0 { pos2(score.left() - 30.0, rect.center().y) } else { pos2(score.right() + 30.0, rect.center().y) };
        paint_crest(ui, files, world, club, Rect::from_center_size(crest_center, vec2(40.0, 40.0)));
        let room = if side == 0 { Rect::from_x_y_ranges(rect.left()..=crest_center.x - 28.0, rect.y_range()) } else { Rect::from_x_y_ranges(crest_center.x + 28.0..=rect.right(), rect.y_range()) };
        let mut job = egui::text::LayoutJob::simple_singleline(world.club(club).name.clone(), theme::bold(15.0), theme::TEXT);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room.width() - 14.0);
        let galley = ui.painter().layout_job(job);
        let x = if side == 0 { room.right() - galley.size().x } else { room.left() + 14.0 };
        let y = rect.center().y - galley.size().y / 2.0;
        // the side's color on the pitch, by the name
        let dot = if side == 0 { pos2(x - 10.0, rect.center().y) } else { pos2(room.left() + 4.0, rect.center().y) };
        ui.painter().circle_filled(dot, 4.5, SIDE_COLORS[side]);
        ui.painter().galley(pos2(x, y), galley, theme::TEXT);
    }
}

fn paint_crest(ui: &mut egui::Ui, files: &GameFiles, world: &World, club: ClubId, rect: Rect) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    crest(&mut child, files, world, club, rect.width());
}

/// The text of the button that opens the line-ups of a match.
fn lineups_button(t: &Translator, world: &World, m: MatchId) -> String {
    let g = world.game_match(m);
    let human = [g.home, g.away].into_iter().flatten().any(|c| world.club(c).human);
    t.text(if human { "live-round-open-substitutions" } else { "live-round-open-lineups" }, None)
}

const STAT_HEIGHT: f32 = 34.0;

/// Not in the original: the notice that the sides changed ends, for a moment at the start of the
/// second half, each crest on the side its club has now.
fn change_of_ends(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, play: &PitchPlay, clubs: [ClubId; 2], pitch: Rect) {
    let shown = play.change_of_ends();
    if shown <= 0.0 {
        return;
    }
    let notice = Rect::from_center_size(pitch.center(), vec2(330.0_f32.min(pitch.width() - 20.0), 64.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(notice));
    ui.set_opacity(shown);
    ui.painter().rect_filled(notice, 12.0, theme::HEADER.gamma_multiply(0.94));
    let text = |y: f32, key: &str, font: egui::FontId, color: Color32| ui.painter().text(notice.center() + vec2(0.0, y), egui::Align2::CENTER_CENTER, t.text(key, None), font, color);
    text(-11.0, "live-round-second-half", theme::bold(17.0), Color32::WHITE);
    text(12.0, "live-round-sides-changed", theme::regular(13.0), theme::TEXT);
    for (club, x) in clubs.into_iter().zip([notice.right() - 30.0, notice.left() + 30.0]) {
        paint_crest(&mut ui, files, world, club, Rect::from_center_size(pos2(x, notice.center().y), vec2(32.0, 32.0)));
    }
}

/// A comparison bar: the home share from the left in the accent, the away share in grey.
pub(super) fn stat_bar(ui: &mut egui::Ui, label: &str, home: i32, away: i32, percent: bool) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, STAT_HEIGHT), egui::Sense::hover());
    let p = ui.painter();
    let text = |v: i32| if percent { format!("{v}%") } else { v.to_string() };
    p.text(pos2(rect.left(), rect.top() + 8.0), egui::Align2::LEFT_CENTER, text(home), theme::bold(13.0), theme::TEXT);
    p.text(pos2(rect.right(), rect.top() + 8.0), egui::Align2::RIGHT_CENTER, text(away), theme::bold(13.0), theme::TEXT);
    p.text(pos2(rect.center().x, rect.top() + 8.0), egui::Align2::CENTER_CENTER, label, theme::regular(12.0), theme::MUTED);
    let bar = Rect::from_min_size(pos2(rect.left(), rect.bottom() - 8.0), vec2(width, 6.0));
    p.rect_filled(bar, 3.0, theme::GRID);
    let total = (home + away).max(1) as f32;
    let share = if home + away == 0 { 0.5 } else { home as f32 / total };
    p.rect_filled(Rect::from_min_size(bar.min, vec2(width * share, 6.0)), 3.0, theme::ACCENT);
}

/// `A.er()`: an event's line, with its icon (`A.es()`) drawn by the app.
pub(crate) fn event_text(t: &Translator, world: &World, e: &MatchEvent) -> String {
    let name = |p: Option<neofoot_model::ids::PlayerId>| p.map(|p| world.player(p).name.clone()).unwrap_or_default();
    match e.kind {
        event_kind::GOAL => {
            let key = match e.detail {
                2 => "event-goal-own",
                3 => "event-goal-penalty",
                4 => "event-goal-free-kick",
                5 => "event-goal-olympic",
                _ => "event-goal",
            };
            t.text(key, Some(&args([("player", name(e.player)), ("minute", e.minute.to_string())])))
        }
        event_kind::SUBSTITUTION => {
            if e.minute == 0 && e.half == 2 {
                t.text("event-substitution-half-time", Some(&args([("out", name(e.player)), ("in", name(e.other_player))])))
            } else {
                t.text("event-substitution", Some(&args([("out", name(e.player)), ("in", name(e.other_player)), ("minute", e.minute.to_string())])))
            }
        }
        event_kind::MISSED_PENALTY => t.text("event-missed-penalty", Some(&args([("player", name(e.player)), ("minute", e.minute.to_string())]))),
        _ => t.text("event-plain", Some(&args([("player", name(e.player)), ("minute", e.minute.to_string())]))),
    }
}

/// An event in the narration, which shows its minute apart.
fn event_story(t: &Translator, world: &World, e: &MatchEvent) -> String {
    let name = |p: Option<neofoot_model::ids::PlayerId>| p.map(|p| world.player(p).name.clone()).unwrap_or_default();
    let key = match (e.kind, e.detail) {
        (event_kind::SUBSTITUTION, _) => return t.text("story-substitution", Some(&args([("out", name(e.player)), ("in", name(e.other_player))]))),
        (event_kind::GOAL, 2) => "story-goal-own",
        (event_kind::GOAL, 3) => "story-goal-penalty",
        (event_kind::GOAL, 4) => "story-goal-free-kick",
        (event_kind::GOAL, 5) => "story-goal-olympic",
        (event_kind::MISSED_PENALTY, _) => "story-missed-penalty",
        _ => "story-plain",
    };
    t.text(key, Some(&args([("player", name(e.player))])))
}

/// Not in the original: the match told, the last on top. The lines on the play the pitch has had
/// and the events in evidence, each with its minute and its side's color.
fn story(ui: &mut egui::Ui, t: &Translator, world: &World, m: MatchId, play: Option<&PitchPlay>, live: &Live) {
    let minute = live.minute;
    enum Line<'a> {
        Play(&'static str),
        Event(&'a MatchEvent),
    }
    let g = world.game_match(m);
    let side_of = |club| [g.home, g.away].iter().position(|&c| c.is_some() && c == club);
    let mut lines: Vec<((i32, i32), usize, Line)> = Vec::new();
    if let Some(play) = play {
        // the minute being played is on the strip over them
        lines.extend(play.told().filter(|(at, ..)| *at != minute).map(|(at, side, key)| (at, side, Line::Play(key))));
    }
    let waits = |i: usize| live.held.contains(&i) || play.is_some_and(|p| p.waits(i));
    for (_, e) in g.events.iter().enumerate().filter(|(i, e)| e.done && e.kind != event_kind::ASSIST && !waits(*i)) {
        if let Some(side) = side_of(e.club) {
            lines.push(((e.half, e.minute), side, Line::Event(e)));
        }
    }
    // stable: an event stays after the play of its minute
    lines.sort_by_key(|(at, ..)| *at);
    ui.spacing_mut().item_spacing.y = 2.0;
    let mut half = minute.0;
    for (at, side, line) in lines.into_iter().rev() {
        if at.0 != half {
            half = at.0;
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), egui::Sense::hover());
            ui.painter().text(row.center(), egui::Align2::CENTER_CENTER, t.text("live-round-half-time", None), theme::bold(11.0), theme::MUTED);
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), egui::Sense::hover());
        let event = matches!(line, Line::Event(_));
        if event {
            ui.painter().rect_filled(row, 4.0, theme::HOVER);
        }
        ui.painter().rect_filled(Rect::from_min_size(row.min + vec2(0.0, 2.0), vec2(3.0, row.height() - 4.0)), 1.5, SIDE_COLORS[side]);
        let y = row.center().y;
        let (font, color) = if event { (theme::bold(11.0), theme::TEXT) } else { (theme::regular(11.0), theme::MUTED) };
        let time = if at == (2, 0) { t.text("live-round-dial-half-time", None) } else { t.text("live-round-dial-minute", Some(&args([("minute", at.1)]))) };
        ui.painter().text(pos2(row.left() + 34.0, y), egui::Align2::RIGHT_CENTER, time, font, color);
        let (x, text, font) = match line {
            Line::Play(key) => {
                let club = [g.home, g.away][side].map(|c| world.club(c).name.clone()).unwrap_or_default();
                (row.left() + 44.0, t.text(key, Some(&args([("club", club)]))), theme::regular(12.0))
            }
            Line::Event(e) => {
                paint_event_icon(ui.painter(), Rect::from_center_size(pos2(row.left() + 51.0, y), vec2(15.0, 15.0)), e);
                (row.left() + 64.0, event_story(t, world, e), theme::bold(12.0))
            }
        };
        let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width((row.right() - 8.0 - x).max(10.0));
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(pos2(x, y - galley.size().y / 2.0), galley, color);
    }
}

/// The icon of an event, drawn: a ball for a goal, the cards, a cross for an injury, two
/// triangles for a substitution, a crossed ball for a missed penalty; their pictures in the
/// modern layout.
pub(crate) fn paint_event_icon(p: &egui::Painter, rect: Rect, e: &MatchEvent) {
    paint_event_kind(p, rect, e.kind);
}

/// `paint_event_icon` without an event: the icon of its kind.
pub(crate) fn paint_event_kind(p: &egui::Painter, rect: Rect, kind: i32) {
    if menu::modern_picture(p, rect, event_picture(kind), true) {
        return;
    }
    let c = rect.center();
    match kind {
        event_kind::GOAL => menu::glyph(p, rect.shrink(1.0), Glyph::Ball, Color32::WHITE),
        event_kind::YELLOW => {
            p.rect_filled(Rect::from_center_size(c, vec2(9.0, 13.0)), 2.0, Color32::from_rgb(0xf2, 0xc9, 0x1d));
        }
        event_kind::SECOND_YELLOW | event_kind::RED => {
            if kind == event_kind::SECOND_YELLOW {
                p.rect_filled(Rect::from_center_size(c + vec2(-3.0, -1.0), vec2(9.0, 13.0)), 2.0, Color32::from_rgb(0xf2, 0xc9, 0x1d));
            }
            p.rect_filled(Rect::from_center_size(c + vec2(2.0, 1.0), vec2(9.0, 13.0)), 2.0, Color32::from_rgb(0xe0, 0x3b, 0x3b));
        }
        event_kind::INJURY => {
            let red = Color32::from_rgb(0xe0, 0x3b, 0x3b);
            p.rect_filled(Rect::from_center_size(c, vec2(12.0, 4.0)), 1.0, red);
            p.rect_filled(Rect::from_center_size(c, vec2(4.0, 12.0)), 1.0, red);
        }
        event_kind::SUBSTITUTION => {
            let green = Color32::from_rgb(0x3f, 0xc0, 0x7a);
            let red = Color32::from_rgb(0xe0, 0x5b, 0x5b);
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-6.0, 0.0), c + vec2(-2.0, -6.0), c + vec2(2.0, 0.0)], green, Stroke::NONE));
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-2.0, 1.0), c + vec2(6.0, 1.0), c + vec2(2.0, 7.0)], red, Stroke::NONE));
        }
        event_kind::MISSED_PENALTY => {
            menu::glyph(p, rect.shrink(1.0), Glyph::Ball, Color32::from_white_alpha(140));
            let s = Stroke::new(2.0, Color32::from_rgb(0xe0, 0x3b, 0x3b));
            p.line_segment([rect.left_top() + vec2(2.0, 2.0), rect.right_bottom() - vec2(2.0, 2.0)], s);
        }
        _ => {}
    }
}

/// The picture of an event in the modern layout (`assets/events`; a goal is the ball of the opening).
pub(crate) fn event_picture(kind: i32) -> Option<menu::Picture> {
    macro_rules! picture {
        ($name:literal) => {
            Some((concat!("bytes://events/", $name, ".png"), &include_bytes!(concat!("../../assets/events/", $name, ".png"))[..]))
        };
    }
    match kind {
        event_kind::GOAL => menu::picture(Glyph::Ball),
        event_kind::YELLOW => picture!("yellow"),
        event_kind::SECOND_YELLOW => picture!("second-yellow"),
        event_kind::RED => picture!("red"),
        event_kind::INJURY => picture!("injury"),
        event_kind::SUBSTITUTION => picture!("substitution"),
        event_kind::MISSED_PENALTY => picture!("missed-penalty"),
        _ => None,
    }
}

pub(super) fn event_line(ui: &mut egui::Ui, t: &Translator, world: &World, e: &MatchEvent, icon_last: bool) {
    let text = event_text(t, world, e);
    let draw_icon = |ui: &mut egui::Ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
        paint_event_icon(ui.painter(), rect, e);
    };
    let layout = if icon_last { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) };
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 20.0), layout, |ui| {
        draw_icon(ui);
        ui.add_space(4.0);
        ui.label(egui::RichText::new(text).font(theme::regular(12.0)));
    });
}

/// The height of a match in the list, and once the round is over.
const LIST_ROW: f32 = 50.0;
const FINAL_ROW: f32 = 46.0;

/// What a click in the list asks for.
enum FromList {
    /// The window of a match.
    Match(MatchId),
    /// The table of a competition.
    Table(CompetitionId),
}

/// A club's name in the list of matches, next to its crest. Not in the original: the places it is
/// winning or losing in the table with the scores of now, on the name's outer side, the arrow
/// next to the name.
#[allow(clippy::too_many_arguments)] // a name with its place in the row and its marks
fn club_name(ui: &mut egui::Ui, t: &Translator, room: Rect, side: usize, name: &str, winner: bool, places: i32, id: egui::Id) {
    const ARROW: egui::Vec2 = vec2(8.0, 7.0);
    const GAP: f32 = 7.0;
    // from the crest outwards: to the left for the home club
    let span = |from: f32, width: f32| {
        let x = if side == 0 { room.right() - from - width } else { room.left() + from };
        Rect::from_min_size(pos2(x, room.top()), vec2(width, room.height()))
    };
    let y = room.center().y;
    let color = if places > 0 { theme::GOOD } else { theme::RATING_LOW };
    let number = (places != 0).then(|| ui.painter().layout_no_wrap(places.abs().to_string(), theme::bold(11.0), color));
    let mark = number.as_ref().map_or(0.0, |n| ARROW.x + 3.0 + n.size().x);
    let most = room.width() - if places != 0 { mark + GAP } else { 0.0 };
    let font = if winner { theme::bold(13.0) } else { theme::regular(13.0) };
    let name = widgets::fit_text(ui.painter(), name, font.clone(), most);
    let name = ui.painter().layout_no_wrap(name, font, theme::TEXT);
    let width = name.size().x;
    ui.painter().galley(pos2(span(0.0, width).left(), y - name.size().y / 2.0), name, theme::TEXT);
    let Some(number) = number else { return };
    let arrow = Rect::from_center_size(span(width + GAP, ARROW.x).center(), ARROW);
    let points = if places > 0 { vec![arrow.left_bottom(), arrow.center_top(), arrow.right_bottom()] } else { vec![arrow.left_top(), arrow.right_top(), arrow.center_bottom()] };
    ui.painter().add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    let number_x = span(width + GAP + ARROW.x + 3.0, number.size().x).left();
    ui.painter().galley(pos2(number_x, y - number.size().y / 2.0), number, color);
    let key = if places > 0 { "live-round-places-up" } else { "live-round-places-down" };
    ui.interact(span(width + GAP, mark), id, egui::Sense::hover()).on_hover_text(t.text(key, Some(&args([("places", places.abs())]))));
}

/// Not in the original: the match's crowd over its income, in the row's bottom-right corner.
/// Returns where they start.
fn crowd_and_income(ui: &egui::Ui, t: &Translator, row: Rect, crowd: i32, income: i32) -> f32 {
    const WIDTH: f32 = 78.0;
    if crowd <= 0 {
        return row.right();
    }
    // clear of the list's scroll bar
    let right = row.right() - 16.0;
    let income = crate::format::cut_for_short(income as i64);
    let lines = [(20.0, "live-round-list-crowd", crate::format::thousands(t, crowd as i64)), (8.5, "live-round-list-income", crate::format::money_short(t, income))];
    for (up, key, value) in lines {
        let y = row.bottom() - up;
        ui.painter().text(pos2(right - WIDTH, y), egui::Align2::LEFT_CENTER, t.text(key, None), theme::regular(10.0), theme::MUTED);
        ui.painter().text(pos2(right, y), egui::Align2::RIGHT_CENTER, value, theme::regular(10.0), theme::TEXT);
    }
    right - WIDTH
}

/// Once the round is over: the day and the time, the crowd and the income on one line, in the
/// middle under the score.
fn day_and_crowd(ui: &egui::Ui, t: &Translator, row: Rect, kickoff: Option<String>, crowd: i32, income: i32, color: Color32) {
    const GAP: f32 = 14.0;
    let mut parts: Vec<String> = kickoff.into_iter().collect();
    if crowd > 0 {
        let income = crate::format::money_short(t, crate::format::cut_for_short(income as i64));
        parts.push(format!("{} {}", t.text("live-round-list-crowd", None), crate::format::thousands(t, crowd as i64)));
        parts.push(format!("{} {income}", t.text("live-round-list-income", None)));
    }
    let parts: Vec<_> = parts.into_iter().map(|text| ui.painter().layout_no_wrap(text, theme::regular(10.5), color)).collect();
    let width = parts.iter().map(|g| g.size().x + GAP).sum::<f32>() - GAP;
    let mut x = row.center().x - width / 2.0;
    for part in parts {
        let size = part.size();
        ui.painter().galley(pos2(x, row.bottom() - 10.0 - size.y / 2.0), part, color);
        x += size.x + GAP;
    }
}

/// A competition's title in the list: its name and the round its matches are of.
fn competition_title(t: &Translator, world: &World, rows: &[LiveRow], c: CompetitionId) -> String {
    let first = rows.iter().filter_map(|r| r.game_match).find(|&m| world.game_match(m).competition == Some(c));
    first.map_or_else(|| widgets::competition_name(t, world, c), |m| widgets::match_round_text(t, world, m))
}

/// `dV.Hs`: the matches of the group by competition. A click puts a match on top, a double
/// click opens its window (`dV.ef`). Once the round is over, the competition of the match on top
/// has the button of its table.
fn match_list(state: &mut RoundState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, clock: &neofoot_model::clock::Clock, height: f32) -> Option<FromList> {
    let mut open = None;
    let kickoffs = crate::kickoff::Kickoffs::new(world);
    let rows = state.shown_rows();
    // the match on the pitch shows its goals once they are in there
    let now = ui.input(|i| i.time);
    let shown_goals = |state: &RoundState, row: &LiveRow, m: MatchId| state.shown_goals(world, m, row.goals, now);
    let score = |row: &LiveRow| {
        let m = row.game_match?;
        let g = world.game_match(m);
        Some(Score { stage: g.stage?, clubs: [g.home?, g.away?], goals: shown_goals(state, row, m) })
    };
    let scores: Vec<Score> = rows.iter().filter_map(score).collect();
    let over = !state.round.on;
    let featured = state.featured.and_then(|m| world.game_match(m).competition);
    let moves = state.tables.as_ref().map(|tables| tables.moves(&scores)).unwrap_or_default();
    menu::panel().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(height - 32.0);
        egui::ScrollArea::vertical().id_salt("round-matches").auto_shrink([false, false]).max_height(height - 32.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for row in &rows {
                let Some(m) = row.game_match else {
                    if let Some(c) = row.competition {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(competition_title(t, world, &rows, c)).font(theme::bold(12.0)).color(theme::MUTED));
                            if over && featured == Some(c) {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    // clear of the list's scroll bar
                                    ui.add_space(8.0);
                                    if controls::icon_button(ui, glyphs::TABLES, &t.text("live-round-open-table", None)).clicked() {
                                        open = Some(FromList::Table(c));
                                    }
                                });
                            }
                        });
                        ui.add_space(2.0);
                    }
                    continue;
                };
                let g = world.game_match(m);
                let (Some(h), Some(a)) = (g.home, g.away) else { continue };
                let held = state.held_penalties(world, m, now);
                let goals = shown_goals(state, row, m);
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), if over { FINAL_ROW } else { LIST_ROW }), egui::Sense::click());
                if response.clicked() {
                    state.featured = Some(m);
                }
                if response.double_clicked() && state.round.on {
                    open = Some(FromList::Match(m));
                }
                let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
                // a goal lights the row for a moment
                let flash = 1.0 - motion::since_change(ui.ctx(), response.id.with("goals"), (goals[0] * 100 + goals[1]) as u64, 1.2);
                let base = if state.featured == Some(m) { theme::SELECTION } else { motion::mix(theme::CARD, theme::HOVER, hover) };
                let fill = if goals != [0, 0] && flash > 0.0 { motion::mix(base, theme::GOOD.gamma_multiply(0.6), flash) } else { base };
                let p = ui.painter();
                p.rect_filled(rect, 8.0, fill);
                if row.human {
                    p.rect_filled(Rect::from_min_size(rect.min + vec2(0.0, 8.0), vec2(3.0, rect.height() - 16.0)), 2.0, theme::ACCENT);
                }
                let score = Rect::from_center_size(pos2(rect.center().x, rect.top() + 16.0), vec2(56.0, 24.0));
                // the first leg makes the box taller, and the event under it goes down
                let second_leg = view::first_leg_goals(world, m).is_some();
                let box_rect = if second_leg { score.expand2(vec2(0.0, 4.0)) } else { score };
                p.rect_filled(box_rect, 6.0, theme::HEADER);
                paint_score(ui, t, world, m, goals, box_rect, ScorePlace { center: score.center(), size: 14.0, up: 5.5, down: 8.5, first_size: 10.5 });
                for (side, club) in [(0, h), (1, a)] {
                    let crest_center = if side == 0 { pos2(score.left() - 16.0, score.center().y) } else { pos2(score.right() + 16.0, score.center().y) };
                    paint_crest(ui, files, world, club, Rect::from_center_size(crest_center, vec2(20.0, 20.0)));
                    let room = if side == 0 { Rect::from_x_y_ranges(rect.left() + 8.0..=crest_center.x - 16.0, score.y_range()) } else { Rect::from_x_y_ranges(crest_center.x + 16.0..=rect.right() - 8.0, score.y_range()) };
                    let places = g.stage.and_then(|stage| moves.get(&(stage, club))).copied().unwrap_or(0);
                    let winner = over && goals[side] > goals[1 - side];
                    club_name(ui, t, room, side, &world.club(club).name, winner, places, response.id.with(side));
                }
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let kickoff = kickoffs.of(world, clock, m).zip(world.game.days.get(g.day.max(0) as usize)).map(|(k, day)| crate::format::kickoff(t, clock, day.date, k));
                if over {
                    let color = if state.featured == Some(m) { theme::TEXT } else { theme::MUTED };
                    day_and_crowd(ui, t, rect, kickoff, g.attendance.iter().sum(), g.income, color);
                    continue;
                }
                let crowd_left = crowd_and_income(ui, t, rect, g.attendance.iter().sum(), g.income);
                // not in the game: the kick-off slot, in the bottom-left corner
                if let Some(kickoff) = kickoff {
                    ui.painter().text(pos2(rect.left() + 10.0, rect.bottom() - 11.0), egui::Align2::LEFT_CENTER, kickoff, theme::regular(10.0), theme::MUTED.gamma_multiply(0.8));
                }
                // `v.tV()`: the last event shown, under the score
                let last = g.events.iter().enumerate().rev().find(|(i, e)| e.done && e.kind != event_kind::ASSIST && (e.club == Some(h) || e.club == Some(a)) && !state.waits(m, *i, &held));
                if let Some((_, e)) = last {
                    let text = event_text(t, world, e);
                    let galley = ui.painter().layout_no_wrap(text, theme::regular(11.0), theme::MUTED);
                    let width = galley.size().x + 20.0;
                    let y = rect.bottom() - if second_leg { 16.0 } else { 18.0 };
                    // in the middle, or as far to the left as the crowd needs
                    let x = (rect.center().x - width / 2.0).min(crowd_left - 8.0 - width);
                    paint_event_icon(ui.painter(), Rect::from_min_size(pos2(x, y), vec2(14.0, 14.0)), e);
                    ui.painter().galley(pos2(x + 20.0, y), galley, theme::MUTED);
                }
            }
        });
    });
    open
}

fn controls(s: &mut CareerScreen, state: &mut RoundState, ui: &mut egui::Ui, t: &Translator, open: &mut bool) {
    let remote = crate::online::round_is_remote(s);
    ui.horizontal(|ui| {
        // the speed is a preference (`a.fB`); F1 to F6 still change it, as in the original.
        // Online the host's screen sets the pace for everyone.
        let human = state.round.rows().iter().any(|r| r.human);
        for (i, key) in [egui::Key::F1, egui::Key::F2, egui::Key::F3, egui::Key::F4, egui::Key::F5, egui::Key::F6].into_iter().enumerate() {
            if !remote && ui.input(|input| input.key_pressed(key)) {
                if human {
                    s.career.world.game.speed = i as i32;
                } else {
                    s.career.world.game.speed_non_human = i as i32;
                }
            }
        }
        if state.round.on && !remote {
            let key = if state.paused { "live-round-resume" } else { "live-round-pause" };
            if controls::button(ui, &t.text(key, None), controls::Kind::Secondary, true).clicked() {
                state.paused = !state.paused;
                state.last_tick = Instant::now();
            }
        }
        let waiting = if remote { state.remote_wait.clone() } else { crate::online::held_by(s) };
        if let Some(name) = waiting.filter(|_| state.round.on) {
            ui.label(egui::RichText::new(t.text("online-round-waiting", Some(&args([("name", name)])))).font(theme::regular(13.0)).color(theme::WARN));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !state.round.on {
                let shootout = state.penalties.shootout_to_come(&state.round);
                if controls::button(ui, &t.text("live-round-continue", None), controls::Kind::Primary, !shootout).clicked() {
                    *open = false;
                }
            } else if !remote && controls::button(ui, &t.text("live-round-speed-instant", None), controls::Kind::Secondary, true).clicked() {
                // every group skipped is remembered, with its last goals
                let history = &mut state.history;
                s.career.finish_live_round(&mut state.round, |round| remember_rows(history, round.rows()));
                state.penalties.skip_kicks(&state.round);
                state.after_step(true);
                if s.online.is_some() {
                    crate::online::after_tick(s, &state.round, None, crate::online::clock());
                }
            }
        });
    });
}

/// A player on the substitutions pitch: in his club's kit, or as a disc when it has none.
#[allow(clippy::too_many_arguments)] // matches lineup::player's kit/disc painting context
fn paint_match_player(
    painter: &egui::Painter,
    t: &Translator,
    world: &World,
    kits: &Kits,
    chosen_kit: i32,
    m: MatchId,
    p: PlayerId,
    center: egui::Pos2,
    room: Rect,
    side: f32,
    slot: Option<usize>,
    selected: bool,
    captain: bool,
) {
    let (team, keeper) = super::pitch::worn(kits, chosen_kit);
    let in_goal = slot.map_or(world.player(p).position == 0, |s| s == 1);
    let (injured, events) = done_in_match(world.game_match(m), p);
    match if in_goal { keeper } else { team }.and_then(|i| kits[i]) {
        Some(kit) => super::pitch::kit_token(painter, t, world, p, center, room, &Worn { kit, side, slot, selected, captain, marks: &[], events: &events, injured }),
        None => {
            super::pitch::player_token(painter, t, world, p, center, true, selected, captain);
            super::pitch::disc_events(painter, center, &events, injured);
        }
    }
}

/// What a player did in the match so far: whether he is hurt, and the kinds of what goes by his
/// name, that he came on, his goals and his yellow card.
fn done_in_match(g: &Match, p: PlayerId) -> (bool, Vec<i32>) {
    let mine = |kind: i32| g.events.iter().filter(move |e| e.done && e.kind == kind);
    let mut events = Vec::new();
    if mine(event_kind::SUBSTITUTION).any(|e| e.other_player == Some(p)) {
        events.push(event_kind::SUBSTITUTION);
    }
    events.extend(mine(event_kind::GOAL).filter(|e| e.player == Some(p) && e.detail != match_view::OWN_GOAL).map(|e| e.kind));
    events.extend(mine(event_kind::YELLOW).filter(|e| e.player == Some(p)).map(|e| e.kind).take(1));
    (mine(event_kind::INJURY).any(|e| e.player == Some(p)), events)
}

/// The tooltip of a player on the pitch, with what he did in the match.
fn match_tooltip(ui: &mut egui::Ui, t: &Translator, world: &World, m: MatchId, p: PlayerId) {
    super::pitch::player_tooltip(ui, t, world, p);
    for e in world.game_match(m).events.iter().filter(|e| e.done && e.kind != event_kind::ASSIST) {
        if e.player == Some(p) || e.kind == event_kind::SUBSTITUTION && e.other_player == Some(p) {
            event_line(ui, t, world, e, false);
        }
    }
}

/// The score with the clubs in the middle of the window's first line, their names where the tabs
/// leave the room.
fn score_between(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, m: MatchId, clubs: [ClubId; 2], room: Rect) {
    let g = world.game_match(m);
    let center = pos2(ui.max_rect().center().x, room.center().y);
    let score = Rect::from_center_size(center, vec2(90.0, 38.0));
    ui.painter().rect_filled(score, 8.0, theme::HEADER);
    paint_score(ui, t, world, m, [g.home_goals, g.away_goals], score, ScorePlace { center, size: 22.0, up: 6.0, down: 11.0, first_size: 11.0 });
    let half = (center.x - room.left()).min(room.right() - center.x) - 130.0;
    for (side, club) in clubs.into_iter().enumerate() {
        let out = if side == 0 { -1.0 } else { 1.0 };
        paint_crest(ui, files, world, club, Rect::from_center_size(center + vec2(out * 66.0, 0.0), vec2(34.0, 34.0)));
        let name = widgets::fit_text(ui.painter(), &world.club(club).name, theme::bold(15.0), half.max(0.0));
        let align = if side == 0 { egui::Align2::RIGHT_CENTER } else { egui::Align2::LEFT_CENTER };
        ui.painter().text(center + vec2(out * 92.0, 0.0), align, name, theme::bold(15.0), theme::TEXT);
    }
}

/// The substitutions still to make, a dot each, and an empty one for each already made.
fn substitutions_left(ui: &mut egui::Ui, t: &Translator, left: i32, made: usize) {
    const DOT: f32 = 16.0;
    let left = left.max(0) as usize;
    let (rect, response) = ui.allocate_exact_size(vec2(DOT * (left + made) as f32, 16.0), egui::Sense::hover());
    for i in 0..left + made {
        let c = pos2(rect.left() + DOT * (i as f32 + 0.5), rect.center().y);
        if i < left {
            ui.painter().circle_filled(c, 5.5, theme::STAR);
        } else {
            ui.painter().circle_stroke(c, 4.8, Stroke::new(1.4, theme::MUTED));
        }
    }
    response.on_hover_text(t.text("match-substitutions-subs-left", Some(&args([("count", left as i32)]))));
    ui.label(egui::RichText::new(t.text("match-substitutions-subs-title", None)).font(theme::regular(12.0)).color(theme::MUTED));
}

/// The average of what the players on the pitch are worth in their places, big and faint on the grass.
fn paint_match_average(painter: &egui::Painter, rect: Rect, grid: &MatchGrid, world: &World) {
    let values: Vec<i32> = (1..=25).filter_map(|slot| grid.places[slot].map(|p| super::pitch::value_at(world, p, Some(slot)))).collect();
    if values.is_empty() {
        return;
    }
    let average = (values.iter().sum::<i32>() as f32 / values.len() as f32).round() as i32;
    let size = (rect.height() * 0.6 / 20.0).floor() * 20.0;
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, average.to_string(), theme::bold(size), Color32::from_white_alpha(28));
}

/// `a.cD`: the two sides on the pitch with their benches, the human's moves on his side, the
/// tactics and "Voltar ao jogo". What happened in the match (`cD.DG`) is on each player.
fn substitutions_window(s: &mut CareerScreen, state: &RoundState, w: &mut SubstitutionsWindow, ctx: &egui::Context, t: &Translator, files: &GameFiles, keep: &mut bool) {
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
    let mut open = true;
    motion::dialog(ctx, "match-substitutions", &mut open, motion::DialogSize::Large, frame, |ui, _| {
        let m = w.game_match;
        let (h, a) = {
            let g = s.career.world.game_match(m);
            (g.home, g.away)
        };
        // the sides as tabs (`cD.zO`, `zP`), the score between them and the time
        let line = ui.horizontal(|ui| {
            for (side, club) in [(0, h), (1, a)] {
                let Some(club) = club else { continue };
                if controls::tab(ui, &s.career.world.club(club).name, w.tab == side, true, "").clicked() {
                    w.tab = side;
                    w.selected = None;
                }
            }
            let tabs = ui.cursor().left();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let minute = if w.half_time { t.text("match-substitutions-halftime", None) } else { t.text("live-round-clock", Some(&args([("minute", state.round.minute()), ("half", state.round.half())]))) };
                egui::Frame::new().fill(theme::ACCENT.gamma_multiply(0.2)).corner_radius(12).inner_margin(egui::Margin::symmetric(12, 4)).show(ui, |ui| {
                    ui.label(egui::RichText::new(minute).font(theme::bold(14.0)));
                });
            });
            tabs
        });
        if let (Some(h), Some(a)) = (h, a) {
            score_between(ui, t, files, &s.career.world, m, [h, a], line.response.rect.with_min_x(line.inner));
        }
        ui.add_space(12.0);
        let editable = w.editable == Some(w.tab);
        let side_club = if w.tab == 0 { h } else { a };
        let kits = side_club.map_or([None; 3], |c| super::pitch::kits(ui.ctx(), files, &s.career.world, c));
        let has_kits = kits.iter().any(Option::is_some);
        let chosen_kit = side_club.map_or(0, |c| s.career.world.club(c).kit);
        let captain = side_club.and_then(|c| s.career.world.club(c).captain);
        let empty = super::pitch::worn(&kits, chosen_kit).0.and_then(|i| kits[i]);
        let mut targets: Vec<(usize, Rect)> = Vec::new();
        let all = ui.available_width();
        let pitch_w = (all * 0.46).round().clamp(360.0, 560.0);
        ui.horizontal_top(|ui| {
            // the pitch, using the same kit layout as the pre-match line-up screen
            ui.vertical(|ui| {
                ui.set_width(pitch_w);
                // the legend under it, on two lines where it needs them
                let height = (ui.available_height() - 50.0).clamp(360.0, 640.0);
                let size = vec2(pitch_w, height);
                let (rect, grass) = ui.allocate_exact_size(size, egui::Sense::hover());
                paint_pitch(ui.painter(), rect);
                paint_match_average(ui.painter(), rect, &w.grids[w.tab], &s.career.world);
                let lines = formation(&w.grids[w.tab]);
                let lines = t.text("match-substitutions-formation", Some(&args([("d", lines[0]), ("m", lines[1]), ("a", lines[2])])));
                let lines = ui.painter().layout_no_wrap(lines, theme::bold(15.0), Color32::WHITE);
                let corner = Rect::from_min_size(rect.min + vec2(14.0, 14.0), lines.size() + vec2(20.0, 8.0));
                ui.painter().rect_filled(corner, 7.0, theme::HEADER.gamma_multiply(0.8));
                ui.painter().galley(corner.min + vec2(10.0, 4.0), lines, Color32::WHITE);
                if w.dragging.is_none() {
                    grass.on_hover_text(t.text("lineup-average-tip", None));
                }
                let side = kit_side(rect);
                let pointer = ui.input(|i| i.pointer.latest_pos());
                let dragging_on_pitch = w.dragging.is_some_and(|d| (2..=25).contains(&d));
                for slot in 1..=25 {
                    let center = kit_center(rect, slot);
                    let area = kit_area(center, side);
                    targets.push((slot, area));
                    let player = w.grids[w.tab].places[slot];
                    let active = player.is_some() || (editable && (w.dragging.is_some() || w.selected.is_some()));
                    let response = active.then(|| {
                        let r = ui.interact(area, ui.make_persistent_id(("match-place", w.tab, slot)), if editable { egui::Sense::click_and_drag() } else { egui::Sense::hover() });
                        if editable {
                            handle(s, state, w, slot, &r);
                        }
                        r
                    });
                    let target = w.dragging.is_some() && pointer.is_some_and(|p| area.contains(p));
                    if let Some(p) = player
                        && w.dragging != Some(slot)
                    {
                        paint_match_player(ui.painter(), t, &s.career.world, &kits, chosen_kit, m, p, center, rect.shrink(3.0), side, Some(slot), w.selected == Some(slot) || target, captain == Some(p));
                        if let Some(response) = response {
                            if editable && w.dragging.is_none() && response.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                            if w.dragging.is_none() && response.hovered() {
                                egui::Tooltip::for_widget(&response).show(|ui| match_tooltip(ui, t, &s.career.world, m, p));
                            }
                        }
                    } else if dragging_on_pitch {
                        match empty {
                            Some(kit) => super::pitch::empty_kit(ui.painter(), kit, side, center, target),
                            None => {
                                ui.painter().circle_filled(center, if target { 9.0 } else { 4.0 }, Color32::from_white_alpha(if target { 200 } else { 70 }));
                            }
                        }
                    }
                }
                ui.add_space(8.0);
                ui.set_max_width(size.x);
                if has_kits {
                    super::pitch::kit_legend(ui, t);
                } else {
                    super::pitch::legend(ui, t, true);
                }
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                let club = if w.tab == 0 { h } else { a };
                // the bench, one under the other, as tall as the tactics and the button leave
                const TACTICS: f32 = 122.0;
                const BUTTON: f32 = 32.0;
                let bench = ui.available_height() - TACTICS - BUTTON - 24.0;
                menu::panel().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let g = s.career.world.game_match(m);
                    let left = g.substitutions_left.get(w.tab).copied().unwrap_or(0);
                    let made = if w.tab == 0 { g.home_list_fl.len() } else { g.away_list_fm.len() };
                    menu::panel_title(ui, &t.text("lineup-bench-title", None), |ui| substitutions_left(ui, t, left, made));
                    let row = ((bench - 24.0 - 28.0 - BENCH_HEADER) / (MATCH_PLACES - FIRST_MATCH_BENCH) as f32 - BENCH_GAP).clamp(20.0, 33.0);
                    // the place on the pitch being changed: what each one is worth there
                    let place = w.dragging.or(w.selected).filter(|&slot| slot < FIRST_MATCH_BENCH);
                    bench_header(ui, t, place);
                    let pointer = ui.input(|i| i.pointer.latest_pos());
                    for slot in FIRST_MATCH_BENCH..MATCH_PLACES {
                        let Some(p) = w.grids[w.tab].places[slot] else { continue };
                        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), row), if editable { egui::Sense::click_and_drag() } else { egui::Sense::hover() });
                        ui.add_space(BENCH_GAP);
                        targets.push((slot, rect));
                        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Row, editable, w.selected == Some(slot), &s.career.world.player(p).name));
                        let target = w.dragging.is_some() && pointer.is_some_and(|p| rect.contains(p));
                        bench_row(ui, t, &s.career.world, w, slot, place, rect, target);
                        if w.dragging.is_none() && response.hovered() {
                            egui::Tooltip::for_widget(&response).show(|ui| super::pitch::player_tooltip(ui, t, &s.career.world, p));
                        }
                        if editable {
                            handle(s, state, w, slot, &response);
                        }
                    }
                });
                ui.add_space(10.0);
                // the tactics (`Do`, `Dp`, `Dn`), the human's only, and under them the rival's
                if let Some(club) = club {
                    menu::panel().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if editable {
                            widgets::tactics_combos(ui, t, "match-tactics", &mut s.career.world.club_mut(club).tactics);
                        } else {
                            // not in a.cD, which hides them: the other side's tactic, as the
                            // mod's line tells it (Taticas.mostrarRival)
                            let mut shown = s.career.world.club(club).tactics.clone();
                            ui.add_enabled_ui(false, |ui| widgets::tactics_combos(ui, t, "match-tactics-rival", &mut shown));
                        }
                        rival_tactic(s, state, w, ui, t);
                    });
                }
                // at the window's bottom
                ui.add_space((ui.available_height() - BUTTON).max(12.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if controls::button(ui, &t.text("match-substitutions-button-back", None), controls::Kind::Primary, true).clicked() {
                        *keep = false;
                    }
                });
            });
        });
        drop_in_match(s, state, w, ui, t, &kits, chosen_kit, &targets);
    });
    // Esc, Space and Enter go back to the match (`pb()`)
    if !open || (!w.fresh && ctx.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter))) {
        *keep = false;
    }
    w.fresh = false;
}

/// A press, drag or click on a place of the human's side.
fn handle(s: &mut CareerScreen, state: &RoundState, w: &mut SubstitutionsWindow, slot: usize, response: &egui::Response) {
    let has_player = w.grids[w.tab].places[slot].is_some();
    if response.drag_started() && has_player {
        w.dragging = Some(slot);
        w.selected = None;
    } else if response.clicked() {
        match w.selected {
            Some(from) if from != slot => {
                move_player(s, state, w, from, slot);
                w.selected = None;
            }
            Some(_) => w.selected = None,
            None if has_player => w.selected = Some(slot),
            None => {}
        }
    }
}

fn move_player(s: &mut CareerScreen, state: &RoundState, w: &mut SubstitutionsWindow, from: usize, to: usize) {
    let tab = w.tab;
    s.career.move_in_match(&mut w.grids[tab], from, to, state.round.half(), state.round.minute(), w.half_time);
    // online, the host plays the move too: his world is the round's
    crate::online::send_round_move(s, neofoot_online::protocol::RoundMove::Swap { game_match: w.game_match, side: tab, from, to });
}

#[allow(clippy::too_many_arguments)] // drag overlay needs match state, kits and drop targets
fn drop_in_match(s: &mut CareerScreen, state: &RoundState, w: &mut SubstitutionsWindow, ui: &egui::Ui, t: &Translator, kits: &Kits, chosen_kit: i32, targets: &[(usize, Rect)]) {
    let Some(from) = w.dragging else { return };
    let (pointer, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
    if let Some(pos) = pointer
        && down
        && let Some(p) = w.grids[w.tab].places[from]
    {
        let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("match-drag")));
        let over = targets.iter().find(|(slot, r)| *slot <= 25 && r.contains(pos)).map(|&(slot, _)| slot);
        paint_match_player(&painter, t, &s.career.world, kits, chosen_kit, w.game_match, p, pos, ui.ctx().content_rect(), 50.0, over, true, false);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if !down {
        if let Some(pos) = pointer
            && let Some(&(to, _)) = targets.iter().find(|(_, r)| r.contains(pos))
            && to != from
        {
            move_player(s, state, w, from, to);
        }
        w.dragging = None;
    }
}

const BENCH_HEADER: f32 = 24.0;
const BENCH_GAP: f32 = 3.0;

/// Where the bench's columns are, in a row: the traits' cell, the energy bar, and the middles of
/// the Overall and of the value in the place being changed.
fn bench_columns(row: Rect) -> (Rect, Rect, f32, f32) {
    let numbers = 92.0;
    let value = row.right() - numbers / 2.0;
    let overall = value - numbers;
    let energy = Rect::from_center_size(pos2(overall - numbers / 2.0 - 46.0, row.center().y), vec2(70.0, 6.0));
    let traits = widgets::traits_column() + 6.0;
    let traits = Rect::from_min_max(pos2(energy.left() - 14.0 - traits, row.top()), pos2(energy.left() - 14.0, row.bottom()));
    (traits, energy, overall, value)
}

fn bench_header(ui: &mut egui::Ui, t: &Translator, place: Option<usize>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), BENCH_HEADER), egui::Sense::hover());
    let (traits, energy, overall, value) = bench_columns(rect);
    let text = |x: f32, align: egui::Align2, text: String| ui.painter().text(pos2(x, rect.center().y - 2.0), align, text, theme::bold(11.0), theme::MUTED);
    text(rect.left() + 10.0, egui::Align2::LEFT_CENTER, t.text("match-substitutions-column-player", None));
    text(traits.center().x, egui::Align2::CENTER_CENTER, t.text("squad-column-traits", None));
    text(energy.center().x, egui::Align2::CENTER_CENTER, t.text("squad-column-energy", None));
    text(overall, egui::Align2::CENTER_CENTER, t.text("squad-column-rating", None));
    if let Some(slot) = place {
        let role = neofoot_engine::value::slot_kind(slot as i32) as i32;
        text(value, egui::Align2::CENTER_CENTER, t.text("match-substitutions-column-as", Some(&args([("role", role)]))));
    }
}

/// A player of the bench: position, name, traits, energy and Overall, and with `place`, the one
/// being changed on the pitch, what he is worth there.
#[allow(clippy::too_many_arguments)] // a row with what is selected and dragged over it
fn bench_row(ui: &egui::Ui, t: &Translator, world: &World, w: &SubstitutionsWindow, slot: usize, place: Option<usize>, rect: Rect, target: bool) {
    let Some(p) = w.grids[w.tab].places[slot] else { return };
    let painter = ui.painter_at(rect);
    if w.dragging == Some(slot) {
        painter.rect_stroke(rect.shrink(0.5), 6.0, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
        return;
    }
    let selected = w.selected == Some(slot) || target;
    painter.rect_filled(rect, 6.0, if selected { theme::SELECTION } else { theme::CARD });
    let x = world.player(p);
    let (traits, energy, overall, value) = bench_columns(rect);
    let y = rect.center().y;
    widgets::paint_position_badge(&painter, t, pos2(rect.left() + 20.0, y), x.position);
    let name = widgets::fit_text(&painter, &x.name, theme::regular(12.5), traits.left() - rect.left() - 44.0);
    painter.text(pos2(rect.left() + 38.0, y), egui::Align2::LEFT_CENTER, name, theme::regular(12.5), theme::TEXT);
    widgets::paint_traits_cell(&painter, t, traits, [x.trait1, x.trait2], theme::regular(11.5), if selected { theme::TEXT } else { theme::MUTED });
    painter.rect_filled(energy, 3.0, theme::HEADER);
    painter.rect_filled(Rect::from_min_size(energy.min, vec2(energy.width() * x.fitness.clamp(0, 100) as f32 / 100.0, energy.height())), 3.0, theme::energy_color(x.fitness));
    let number = |x: f32, v: i32| painter.text(pos2(x, y), egui::Align2::CENTER_CENTER, v.to_string(), theme::bold(12.5), theme::TEXT);
    widgets::paint_overall(&painter, pos2(overall, y), neofoot_engine::tactics::best_value(world, p), theme::bold(12.5));
    if place.is_some() {
        number(value, super::pitch::value_at(world, p, place));
    }
}

/// `Taticas.mostrarRival`: the rival's real tactic ("<rival> joga: ...") and, when the staff
/// picked it, that the player's own is automatic. With the mod's tactics on.
fn rival_tactic(s: &CareerScreen, state: &RoundState, w: &SubstitutionsWindow, ui: &mut egui::Ui, t: &Translator) {
    if !s.career.systems.config.on(neofoot_systems::config::Switch::Tactics) {
        return;
    }
    let world = &s.career.world;
    let Some(human) = w.editable else { return };
    let g = world.game_match(w.game_match);
    let sides = [g.home, g.away];
    let Some(rival) = sides[1 - human] else { return };
    let mine = if state.round.automatic_tactic(w.game_match) { sides[human] } else { None };
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let club = world.club(rival);
        ui.label(egui::RichText::new(t.text("match-substitutions-rival-tactic", Some(&args([("club", club.name.clone())])))).font(theme::bold(12.0)).color(theme::MUTED));
        widgets::tactics_line(ui, t, &club.tactics);
        if mine.is_some() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(t.text("match-substitutions-own-automatic", None)).font(theme::regular(12.0)).color(theme::MUTED));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: i32, detail: i32, club: u32) -> MatchEvent {
        MatchEvent { kind, detail, club: Some(ClubId(club)), done: true, ..Default::default() }
    }

    #[test]
    fn a_players_marks_are_what_the_match_has_shown_of_him() {
        let of = |kind: i32, p: u32, other: Option<u32>| MatchEvent { player: Some(PlayerId(p)), other_player: other.map(PlayerId), ..event(kind, 0, 1) };
        let to_come = MatchEvent { done: false, ..of(event_kind::GOAL, 7, None) };
        let own_goal = MatchEvent { detail: match_view::OWN_GOAL, ..of(event_kind::GOAL, 7, None) };
        let events = vec![of(event_kind::YELLOW, 7, None), of(event_kind::SUBSTITUTION, 3, Some(7)), of(event_kind::GOAL, 7, Some(5)), own_goal, to_come, of(event_kind::INJURY, 5, None)];
        let g = Match { events, ..Default::default() };
        assert_eq!(done_in_match(&g, PlayerId(7)), (false, vec![event_kind::SUBSTITUTION, event_kind::GOAL, event_kind::YELLOW]));
        assert_eq!(done_in_match(&g, PlayerId(5)), (true, vec![]));
    }

    #[test]
    fn who_scored_twice_is_told_once_and_his_own_goal_apart() {
        let goal = |half, minute, player, detail, club| MatchEvent { half, minute, player: Some(PlayerId(player)), ..event(event_kind::GOAL, detail, club) };
        let events = vec![goal(1, 5, 7, 0, 1), goal(1, 16, 9, 0, 2), goal(1, 47, 7, match_view::OWN_GOAL, 2), goal(2, 3, 9, PENALTY, 2), goal(2, 48, 9, 0, 2), event(event_kind::YELLOW, 0, 2)];
        let g = Match { events, ..Default::default() };
        assert_eq!(goals_by_player(&g, ClubId(1)), [(Some(PlayerId(7)), false, vec!["5'".to_owned()])]);
        assert_eq!(goals_by_player(&g, ClubId(2)), [(Some(PlayerId(9)), false, ["16'", "48'", "90+3'"].map(str::to_owned).to_vec()), (Some(PlayerId(7)), true, vec!["45+2'".to_owned()])]);
    }

    #[test]
    fn a_match_keeps_its_last_goals_when_another_group_takes_its_place() {
        let row = |m: u32, goals| LiveRow { game_match: Some(MatchId(m)), competition: None, human: m == 0, goals };
        let mut history = Vec::new();
        for rows in [[row(0, [1, 0])], [row(0, [4, 3])], [row(1, [0, 0])], [row(1, [0, 2])]] {
            remember_rows(&mut history, &rows);
        }
        assert_eq!(history.iter().map(|r| (r.game_match, r.goals)).collect::<Vec<_>>(), [(Some(MatchId(0)), [4, 3]), (Some(MatchId(1)), [0, 2])]);
    }

    #[test]
    fn a_penalty_is_held_until_told_and_the_score_with_it() {
        let events = vec![event(event_kind::GOAL, 0, 1), event(event_kind::GOAL, PENALTY, 1), event(event_kind::MISSED_PENALTY, -1, 2), event(event_kind::GOAL, PENALTY, 2)];
        let g = Match { home: Some(ClubId(1)), away: Some(ClubId(2)), events, ..Default::default() };
        assert_eq!(held_penalties(&g, false, 0), []);
        // the one asking for its taker is not in the score yet, one played is
        assert_eq!(held_penalties(&g, true, 0), [(3, None)]);
        assert_eq!(held_penalties(&g, false, 1), [(3, Some(1))]);
        assert_eq!(held_penalties(&g, false, 2), [(3, Some(1)), (2, None)]);
        assert_eq!(held_penalties(&g, true, 2), [(3, None), (2, None), (1, Some(0))]);
    }
}
