//! The line-up screen (`a.bz`, "Escalação"): the pitch with its 25 places, the bench (26 to 36)
//! and the players left out (37 on). A player is dragged from one place to another (`bz.H`,
//! rules in `LineupScreen::move_player`) or clicked and then clicked on the place it goes to.
//! The right button on the pitch sets the captain and the set-piece takers (`bz.AW`). The pitch
//! is drawn by the app in the theme instead of `aicons/campo.png`, the players in the kit chosen here.

use std::collections::HashMap;

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::{ClubId, MatchId, PlayerId};
use neofoot_model::world::World;
use neofoot_simulation::human::lineup::{FIRST_BENCH_PLACE, FIRST_SPARE_PLACE, LAST_BENCH_PLACE, LineupScreen};
use eframe::egui::{self, Color32, Rect, Stroke, pos2, vec2};

use crate::career::{Career, CareerError};
use crate::game_files::GameFiles;
use crate::glyphs;
use crate::layout::{self, Layout};
use crate::screens::career::CareerScreen;
use crate::screens::menu;
use crate::screens::pitch::{Kits, TOKEN, Worn, kit_area, kit_center, kit_side, paint_pitch};
use crate::screens::player_status::{self, StatusMark};
use crate::screens::widgets::{self, crest};
use crate::{motion, theme, view};
use crate::screens::controls;

/// `aq.rB`: the automatic selection combo.
pub const FORMATION_KEYS: [&str; 14] = [
    "lineup-formation-select",
    "lineup-formation-reset",
    "lineup-formation-541",
    "lineup-formation-532",
    "lineup-formation-451",
    "lineup-formation-442",
    "lineup-formation-442-def",
    "lineup-formation-442-att",
    "lineup-formation-433",
    "lineup-formation-433-def",
    "lineup-formation-352",
    "lineup-formation-343",
    "lineup-formation-4231",
    "lineup-formation-4231-wings",
];
/// The legend under the pitch.
const LEGEND: f32 = 28.0;

pub struct LineupState {
    pub lineup: LineupScreen,
    /// A place clicked, waiting for the place it goes to.
    pub selected_slot: Option<usize>,
    pub error: Option<String>,
    /// The place a player is being dragged from (`bz.AP`).
    dragging: Option<usize>,
    /// Selected saved-tactic slot (0..3).
    preset_slot: usize,
    /// Editable name for saving a tactical preset.
    preset_name: String,
    /// The situation of each player who can be picked, worked out when the window first shows:
    /// nothing done here changes it.
    marks: Option<HashMap<PlayerId, Marks>>,
    /// The kit to take the place of the third, being picked.
    #[cfg(feature = "store")]
    wardrobe: Option<super::store::Wardrobe>,
}

type Marks = Vec<(StatusMark, String)>;

impl LineupState {
    pub fn new(world: &mut World, club: ClubId, next_match: MatchId) -> Self {
        let lineup = LineupScreen::open(world, club, next_match);
        let preset_name = world
            .club(club)
            .saved_lineups
            .first()
            .and_then(|s| s.as_ref())
            .map(|s| s.name.clone())
            .unwrap_or_default();
        LineupState {
            lineup,
            selected_slot: None,
            error: None,
            dragging: None,
            preset_slot: 0,
            preset_name,
            marks: None,
            #[cfg(feature = "store")]
            wardrobe: None,
        }
    }

    fn marks_of(&self, p: PlayerId) -> &[(StatusMark, String)] {
        self.marks.as_ref().and_then(|m| m.get(&p)).map_or(&[], Vec::as_slice)
    }

    /// A press, a drag or a click on a place.
    fn handle(&mut self, slot: usize, response: &egui::Response) {
        let has_player = self.lineup.grid.get(slot).is_some_and(|p| p.player.is_some());
        if response.drag_started() && has_player {
            self.dragging = Some(slot);
            self.selected_slot = None;
        } else if response.clicked() {
            match self.selected_slot {
                Some(from) if from != slot => {
                    self.lineup.move_player(from, slot);
                    self.selected_slot = None;
                }
                Some(_) => self.selected_slot = None,
                None if has_player => self.selected_slot = Some(slot),
                None => {}
            }
        }
    }
}

/// The places drawn this frame and where, for the drop.
type Targets = Vec<(usize, Rect)>;

pub fn window(s: &mut CareerScreen, state: &mut Option<LineupState>, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
    // the dialog shrinks to the window (motion::dialog); everything inside follows its height
    // Esc closes the wardrobe alone
    #[cfg(feature = "store")]
    if let Some(st) = state.as_mut().filter(|st| st.wardrobe.is_some())
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        st.wardrobe = None;
    }
    motion::dialog(ctx, "lineup", open, motion::DialogSize::Large, frame, |ui, open| {
        body(s, state, ui, t, files, open);
        #[cfg(feature = "store")]
        if let Some(st) = state.as_mut().filter(|st| st.wardrobe.is_some())
            && super::store::behind(ui)
        {
            st.wardrobe = None;
        }
    });
    #[cfg(feature = "store")]
    if let Some(st) = state.as_mut()
        && let Some(wardrobe) = &mut st.wardrobe
    {
        let mut picking = *open;
        let club = s.career.world.club_mut(st.lineup.club);
        if super::store::wardrobe(ctx, wardrobe, t, files, &club.file_ref, &mut picking) {
            club.kit = 2;
        }
        if !picking {
            st.wardrobe = None;
        }
    }
}

/// The footer's height: the warning line and the two buttons.
const FOOTER: f32 = 44.0;
/// The tactics panel's height (two rows of fields).
const TACTICS: f32 = 112.0;
/// The kits' panel under the bench.
const KITS_PANEL: f32 = 108.0;
const GAP: f32 = 12.0;

fn body(s: &mut CareerScreen, opt_state: &mut Option<LineupState>, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, open: &mut bool) {
    let today_waiting = s.career.human_waiting().is_some();
    let Some((human_club, next_match)) = s.career.human_waiting().or_else(|| {
        let club = s.career.human_club()?;
        Some((club, view::next_match(&s.career.world, club)?))
    }) else {
        *open = false;
        return;
    };
    if opt_state.as_ref().is_none_or(|st| st.lineup.club != human_club || st.lineup.game_match != next_match) {
        *opt_state = Some(LineupState::new(&mut s.career.world, human_club, next_match));
    }
    let Some(state) = opt_state.as_mut() else { return };

    if state.marks.is_none() {
        let world = &s.career.world;
        let competition = player_status::next_competition(world, human_club);
        state.marks = Some(state.lineup.available.iter().map(|&p| (p, player_status::player_status(world, &s.career.runtime.clock, t, competition, p))).collect());
    }

    let starters = state.lineup.starters();
    let close = widgets::dialog_title_with(ui, files, Some(glyphs::LINEUP), &t.text("lineup-title", None), |ui| {
        ui.add_space(8.0);
        let color = if starters == 11 { theme::GOOD } else { theme::WARN };
        egui::Frame::new().fill(color.gamma_multiply(0.18)).corner_radius(10).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
            ui.label(egui::RichText::new(t.text("lineup-starters-count", Some(&args([("count", starters)])))).font(theme::bold(12.0)).color(color));
        });
        ui.add_space(18.0);
        match_info(ui, t, files, &s.career.world, human_club, next_match);
    });
    if close {
        state.lineup.save_draft(&mut s.career.world);
        *open = false;
    }

    let mut targets: Targets = Vec::new();
    let mut play = false;
    let kits = super::pitch::kits(ui.ctx(), files, &s.career.world, human_club);
    // the clubs of the original's files have no kits
    let has_kits = kits.iter().any(Option::is_some);
    let height = (ui.available_height() - FOOTER - TACTICS - 2.0 * GAP).max(200.0);
    let all = ui.available_width();
    // the pitch, the bench and the players left out
    let pitch_size = vec2((all * 0.46).round(), height - LEGEND);
    let list = (all - pitch_size.x - 2.0 * GAP) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.vertical(|ui| {
            ui.set_width(pitch_size.x);
            ui.spacing_mut().item_spacing.y = 6.0;
            // bz.u, x, v: ah.k(), ah.j(), ah.n() at once, as the original
            if let Some((which, p)) = pitch(state, ui, t, &s.career.world, &kits, &mut targets, pitch_size) {
                let club = s.career.world.club_mut(human_club);
                match which {
                    0 => club.free_kick_taker = Some(p),
                    1 => club.captain = Some(p),
                    _ => club.corner_taker = Some(p),
                }
            }
            if has_kits {
                super::pitch::kit_legend(ui, t);
            } else {
                super::pitch::legend(ui, t, true);
            }
        });
        ui.vertical(|ui| {
            ui.set_width(list);
            ui.spacing_mut().item_spacing.y = GAP;
            bench(state, ui, t, &s.career.world, &mut targets, height - if has_kits { KITS_PANEL + GAP } else { 0.0 });
            if has_kits {
                let club = s.career.world.club_mut(human_club);
                // the bought kit shows in the third's place even while another is worn
                #[cfg(feature = "store")]
                let kits = super::store::kits_to_choose(ui.ctx(), files, &club.file_ref);
                #[cfg(feature = "store")]
                let offered = super::store::kit_to_offer(ui.ctx(), &club.file_ref);
                #[cfg(not(feature = "store"))]
                let offered = None;
                if let Some(kit) = kit_choice(ui, t, &kits, offered, club.kit) {
                    // with bought kits, the third is picked among them
                    #[cfg(feature = "store")]
                    {
                        state.wardrobe = (kit == 2).then(|| super::store::Wardrobe::of(ui.ctx(), files, &club.file_ref)).flatten();
                    }
                    #[cfg(feature = "store")]
                    let waits = state.wardrobe.is_some();
                    #[cfg(not(feature = "store"))]
                    let waits = false;
                    if !waits {
                        club.kit = kit as i32;
                    }
                }
            }
        });
        ui.vertical(|ui| {
            ui.set_width(list);
            left_out(state, ui, t, &s.career.world, &mut targets, height);
        });
    });
    ui.add_space(GAP);
    tactics(state, ui, t, &mut s.career);
    ui.add_space(GAP);
    ui.horizontal(|ui| {
        ui.set_height(FOOTER - 8.0);
        // one line of warning instead of a box: the error first, else a squad short of eleven
        let warning = state.error.clone().or_else(|| (state.lineup.available.len() < 11).then(|| short_squad(state, t, &s.career.world, human_club)));
        if let Some(text) = warning {
            ui.label(egui::RichText::new(text).font(theme::bold(12.0)).color(theme::TEXT_RED));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            play = controls::button(ui, &t.text("lineup-button-play", None), controls::Kind::Primary, true).clicked();
            ui.add_space(8.0);
            if controls::button(ui, &t.text("lineup-button-back", None), controls::Kind::Secondary, true).clicked() {
                state.lineup.save_draft(&mut s.career.world);
                *open = false;
            }
        });
    });
    drop_dragged(state, ui, t, &s.career.world, &kits, &targets);
    // bz: the space bar plays, like the button, but not in the middle of a saved tactic's name
    #[cfg(feature = "store")]
    let covered = state.wardrobe.is_some();
    #[cfg(not(feature = "store"))]
    let covered = false;
    if !covered && !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Space)) {
        play = true;
    }

    if play {
        match state.lineup.confirm(&mut s.career.world) {
            Ok(()) => {
                state.error = None;
                let scheduled = s.online.as_ref().is_some_and(|o| o.rules().is_scheduled_daily());
                if s.online.is_some() && (today_waiting || scheduled) {
                    // online the round starts when everyone is ready, or at the league's hour
                    // (the match may be some days ahead, or the team set already)
                    *open = false;
                    *opt_state = None;
                    crate::online::lineup_confirmed(s);
                } else if !today_waiting {
                    *open = false;
                    *opt_state = None;
                } else if s.career.human_waiting().is_some() {
                    *opt_state = None;
                } else {
                    *open = false;
                    *opt_state = None;
                    match s.career.start_live_round() {
                        Ok(lr) => {
                            s.round_state = Some(crate::screens::round::RoundState::new(lr));
                            s.round_open = true;
                        }
                        Err(CareerError::NotPortedYet(what)) => s.status = Some((what, theme::WARN)),
                        Err(CareerError::Read(e)) => s.status = Some((e, theme::BAD)),
                    }
                }
            }
            Err(_) => state.error = Some(t.text("lineup-error-eleven", None)),
        }
    }
}

/// Fewer than eleven can play: how many and why the rest cannot.
fn short_squad(state: &LineupState, t: &Translator, world: &World, club: ClubId) -> String {
    let today = world.today_millis();
    let (mut expired, mut injured, mut suspended) = (0usize, 0usize, 0usize);
    for &p in &world.club(club).squad {
        if state.lineup.available.contains(&p) {
            continue;
        }
        let pl = world.player(p);
        if pl.is_injured(today) {
            injured += 1;
        } else if pl.contract_until < today {
            expired += 1;
        } else {
            suspended += 1;
        }
    }
    t.text(
        "lineup-warn-short-squad",
        Some(&args([
            ("available", state.lineup.available.len().to_string()),
            ("expired", expired.to_string()),
            ("injured", injured.to_string()),
            ("suspended", suspended.to_string()),
        ])),
    )
}

/// The dragged player follows the pointer; on release it goes to the place under it.
fn drop_dragged(state: &mut LineupState, ui: &egui::Ui, t: &Translator, world: &World, kits: &Kits, targets: &Targets) {
    let Some(from) = state.dragging else { return };
    let (pointer, down, released) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.pointer.any_released()));
    if let Some(pos) = pointer
        && down
        && let Some(p) = state.lineup.grid.get(from).and_then(|place| place.player)
    {
        let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("lineup-drag")));
        // over a place of the pitch he already shows what he is worth there
        let over = targets.iter().find(|(slot, r)| *slot < FIRST_BENCH_PLACE && r.contains(pos)).map(|&(slot, _)| slot);
        let look = Look { side: 50.0, slot: over, selected: true, captain: false };
        player(&painter, t, world, state, kits, p, pos, ui.ctx().content_rect(), look);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if released || !down {
        if let Some(pos) = pointer
            && let Some(&(to, _)) = targets.iter().find(|(_, r)| r.contains(pos))
            && to != from
        {
            state.lineup.move_player(from, to);
        }
        state.dragging = None;
    }
}

/// How a player on the pitch is shown.
struct Look {
    /// The side of his kit.
    side: f32,
    slot: Option<usize>,
    selected: bool,
    captain: bool,
}

/// A player in the club's kit, or as a disc when it has none.
#[allow(clippy::too_many_arguments)] // what the two ways to paint him need
fn player(painter: &egui::Painter, t: &Translator, world: &World, state: &LineupState, kits: &Kits, p: PlayerId, center: egui::Pos2, room: Rect, look: Look) {
    let Look { side, slot, selected, captain } = look;
    let (team, keeper) = super::pitch::worn(kits, world.club(state.lineup.club).kit);
    // away from the pitch, by his own position
    let in_goal = slot.map_or(world.player(p).position == 0, |s| s == 1);
    match if in_goal { keeper } else { team }.and_then(|i| kits[i]) {
        Some(kit) => super::pitch::kit_token(painter, t, world, p, center, room, &Worn { kit, side, slot, selected, captain, marks: state.marks_of(p), events: &[], injured: false }),
        None => super::pitch::player_token(painter, t, world, p, center, true, selected, captain),
    }
}

/// The average of what the players on the pitch are worth in their places, big and faint on the grass.
fn paint_average(painter: &egui::Painter, rect: Rect, state: &LineupState, world: &World) {
    let values: Vec<i32> = (1..FIRST_BENCH_PLACE).filter_map(|slot| state.lineup.grid[slot].player.map(|p| super::pitch::value_at(world, p, Some(slot)))).collect();
    if values.is_empty() {
        return;
    }
    let average = (values.iter().sum::<i32>() as f32 / values.len() as f32).round() as i32;
    // in steps, so that resizing the window does not make a font for every size
    let size = (rect.height() * 0.6 / 20.0).floor() * 20.0;
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, average.to_string(), theme::bold(size), Color32::from_white_alpha(28));
}

/// The pitch, its lines and the 25 places. Returns a role picked in the right button's menu:
/// 0 free kicks, 1 captain, 2 corners, and the player.
fn pitch(state: &mut LineupState, ui: &mut egui::Ui, t: &Translator, world: &World, kits: &Kits, targets: &mut Targets, size: egui::Vec2) -> Option<(usize, PlayerId)> {
    let (rect, grass) = ui.allocate_exact_size(size, egui::Sense::hover());
    paint_pitch(ui.painter(), rect);
    paint_average(ui.painter(), rect, state, world);
    if state.dragging.is_none() && state.lineup.starters() > 0 {
        grass.on_hover_text(t.text("lineup-average-tip", None));
    }
    let side = kit_side(rect);
    let empty = super::pitch::worn(kits, world.club(state.lineup.club).kit).0.and_then(|i| kits[i]);
    let pointer = ui.input(|i| i.pointer.latest_pos());
    let club = world.club(state.lineup.club);
    let (captain, free_kicks, corners) = (club.captain, club.free_kick_taker, club.corner_taker);
    let dragging_on_pitch = state.dragging.is_some_and(|d| (2..=25).contains(&d));
    let mut set = None;
    for slot in 1..=25 {
        let center = kit_center(rect, slot);
        let area = kit_area(center, side);
        targets.push((slot, area));
        // an empty place answers only to a player picked before, so that the average's tooltip shows
        let answers = state.lineup.grid[slot].player.is_some() || state.selected_slot.is_some();
        let response = answers.then(|| ui.interact(area, ui.make_persistent_id(("lineup-place", slot)), egui::Sense::click_and_drag()));
        if let Some(response) = &response {
            state.handle(slot, response);
        }
        let place = state.lineup.grid[slot];
        let hovered_target = state.dragging.is_some() && pointer.is_some_and(|p| area.contains(p));
        let painter = ui.painter();
        match (place.player, response) {
            (Some(p), Some(response)) if state.dragging != Some(slot) => {
                let selected = state.selected_slot == Some(slot) || hovered_target;
                player(painter, t, world, state, kits, p, center, rect.shrink(3.0), Look { side, slot: Some(slot), selected, captain: captain == Some(p) });
                if response.hovered() && state.dragging.is_none() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                let response = if state.dragging.is_none() {
                    let is_cap = captain == Some(p);
                    let is_fk = free_kicks == Some(p);
                    let is_ck = corners == Some(p);
                    response.on_hover_ui(|ui| {
                        tooltip(ui, t, world, state, p);
                        let mut roles = Vec::new();
                        if is_cap {
                            roles.push(t.text("lineup-context-captain", None));
                        }
                        if is_fk {
                            roles.push(t.text("lineup-context-free-kick", None));
                        }
                        if is_ck {
                            roles.push(t.text("lineup-context-corner", None));
                        }
                        if !roles.is_empty() {
                            ui.label(egui::RichText::new(roles.join(" · ")).font(theme::bold(11.0)).color(theme::STAR));
                        }
                    })
                } else {
                    response
                };
                // bz.AW: the right button's menu
                response.context_menu(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (key, which, current) in [
                        ("lineup-context-free-kick", 0, free_kicks),
                        ("lineup-context-captain", 1, captain),
                        ("lineup-context-corner", 2, corners),
                    ] {
                        let text = t.text(key, None);
                        let text = if current == Some(p) { t.text("lineup-context-current", Some(&args([("what", text)]))) } else { text };
                        if widgets::menu_entry(ui, &text, true, "") {
                            set = Some((which, p));
                            ui.close();
                        }
                    }
                });
            }
            (Some(_), _) => {}
            (None, _) => {
                if place.shirt && let Some(kit) = empty {
                    super::pitch::empty_kit(painter, kit, side, center, hovered_target);
                } else if place.shirt {
                    painter.circle_filled(center, TOKEN - 2.0, Color32::from_white_alpha(18));
                    painter.circle_stroke(center, TOKEN - 2.0, Stroke::new(1.5, Color32::from_white_alpha(if hovered_target { 220 } else { 90 })));
                } else if dragging_on_pitch {
                    painter.circle_filled(center, if hovered_target { 9.0 } else { 4.0 }, Color32::from_white_alpha(if hovered_target { 200 } else { 70 }));
                }
            }
        }
    }
    set
}

/// The player's tooltip, with what the marks of his situation mean.
fn tooltip(ui: &mut egui::Ui, t: &Translator, world: &World, state: &LineupState, p: PlayerId) {
    super::pitch::player_tooltip(ui, t, world, p);
    for (_, text) in state.marks_of(p) {
        ui.label(egui::RichText::new(text).font(theme::regular(11.0)).color(theme::TEXT));
    }
}

/// A row of the bench or of the list: position, name, situation, energy and strength.
#[allow(clippy::too_many_arguments)]
fn player_row(ui: &egui::Ui, t: &Translator, world: &World, state: &LineupState, slot: usize, rect: Rect, response: &egui::Response, hovered_target: bool) {
    let place = state.lineup.grid[slot];
    let hover = motion::toward(ui.ctx(), response.id, response.hovered() && state.dragging.is_none(), motion::HOVER);
    let selected = state.selected_slot == Some(slot) || hovered_target;
    let fill = if selected { theme::SELECTION } else { motion::mix(theme::CARD, theme::HOVER, hover) };
    let painter = ui.painter_at(rect);
    match place.player {
        Some(p) if state.dragging != Some(slot) => {
            painter.rect_filled(rect, 6.0, fill);
            let x = world.player(p);
            widgets::paint_position_badge(&painter, t, pos2(rect.left() + 16.0, rect.center().y), x.position);
            let right = rect.right() - 10.0;
            let overall = neofoot_engine::tactics::best_value(world, p);
            widgets::paint_overall(&painter, pos2(right - 10.0, rect.center().y), overall, theme::bold(12.0));
            let energy = Rect::from_min_size(pos2(right - 74.0, rect.center().y - 3.0), vec2(42.0, 6.0));
            painter.rect_filled(energy, 3.0, theme::HEADER);
            painter.rect_filled(Rect::from_min_size(energy.min, vec2(energy.width() * x.fitness.clamp(0, 100) as f32 / 100.0, energy.height())), 3.0, theme::energy_color(x.fitness));
            const MARK: f32 = 14.0;
            let marks = state.marks_of(p);
            let marks = &marks[..marks.len().min(3)];
            let marks_left = energy.left() - 8.0 - (MARK + 2.0) * marks.len() as f32;
            for (i, (mark, _)) in marks.iter().enumerate() {
                let min = pos2(marks_left + (MARK + 2.0) * i as f32, rect.center().y - MARK / 2.0);
                player_status::paint_mark(&painter, Rect::from_min_size(min, vec2(MARK, MARK)), *mark);
            }
            let name_left = rect.left() + 32.0;
            let name = widgets::fit_text(&painter, &x.name, theme::regular(12.0), marks_left - 4.0 - name_left);
            painter.text(pos2(name_left, rect.center().y), egui::Align2::LEFT_CENTER, name, theme::regular(12.0), theme::TEXT);
            if response.hovered() && state.dragging.is_none() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                egui::Tooltip::for_widget(response).show(|ui| tooltip(ui, t, world, state, p));
            }
        }
        _ => {
            let stroke = Stroke::new(1.0, if hovered_target { theme::ACCENT } else { theme::BORDER });
            painter.rect_stroke(rect.shrink(0.5), 6.0, stroke, egui::StrokeKind::Inside);
            if place.shirt {
                painter.text(rect.center(), egui::Align2::CENTER_CENTER, t.text("lineup-bench-empty", None), theme::regular(11.0), theme::MUTED);
            }
        }
    }
}

/// A list of places in a panel of its own, which scrolls, with something under them.
#[allow(clippy::too_many_arguments)] // the panel and its rows
fn places(state: &mut LineupState, ui: &mut egui::Ui, t: &Translator, world: &World, targets: &mut Targets, height: f32, title: (&str, String), slots: Vec<usize>, under: impl FnOnce(&mut egui::Ui)) {
    const MARGIN: f32 = 10.0;
    let (key, count) = title;
    menu::panel().inner_margin(MARGIN).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_height(height - 2.0 * MARGIN - 2.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        section(ui, &t.text(key, None), &count);
        let pointer = ui.input(|i| i.pointer.latest_pos());
        egui::ScrollArea::vertical().id_salt(key).auto_shrink([false, false]).show(ui, |ui| {
            let clip = ui.clip_rect();
            for slot in slots {
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), egui::Sense::click_and_drag());
                let visible = rect.intersect(clip);
                targets.push((slot, visible));
                state.handle(slot, &response);
                let hovered_target = state.dragging.is_some() && pointer.is_some_and(|p| visible.contains(p));
                player_row(ui, t, world, state, slot, rect, &response, hovered_target);
            }
            under(ui);
        });
    });
}

/// The places as they are listed, whatever their order in the grid: goalkeepers, full backs,
/// centre backs, midfielders and forwards, the best first, then the empty ones.
fn by_position(state: &LineupState, world: &World, slots: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut slots: Vec<usize> = slots.collect();
    slots.sort_by_key(|&slot| match state.lineup.grid[slot].player {
        Some(p) => (world.player(p).position, -neofoot_engine::tactics::best_value(world, p)),
        None => (i32::MAX, 0),
    });
    slots
}

/// The bench (places 26 to 36, `bz`).
fn bench(state: &mut LineupState, ui: &mut egui::Ui, t: &Translator, world: &World, targets: &mut Targets, height: f32) {
    let slots = by_position(state, world, FIRST_BENCH_PLACE..=LAST_BENCH_PLACE);
    let taken = slots.iter().filter(|&&slot| state.lineup.grid[slot].player.is_some()).count();
    let count = format!("{taken}/{}", slots.len());
    places(state, ui, t, world, targets, height, ("lineup-bench-title", count), slots, |_| {});
}

/// The players left out (`bz.AB`, places from 37 on), with the ones who cannot play under them.
fn left_out(state: &mut LineupState, ui: &mut egui::Ui, t: &Translator, world: &World, targets: &mut Targets, height: f32) {
    let slots = by_position(state, world, (FIRST_SPARE_PLACE..state.lineup.grid.len()).filter(|&slot| state.lineup.grid[slot].player.is_some()));
    let today = world.today_millis();
    let unavailable: Vec<String> = world
        .club(state.lineup.club)
        .squad
        .iter()
        .filter(|p| !state.lineup.available.contains(p))
        .map(|&p| {
            let pl = world.player(p);
            let reason = if pl.is_injured(today) { t.text("lineup-reason-injured", None) } else { t.text("lineup-reason-suspended", None) };
            format!("{} ({})", pl.name, reason)
        })
        .collect();
    places(state, ui, t, world, targets, height, ("lineup-available-title", slots.len().to_string()), slots, |ui| {
        if !unavailable.is_empty() {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(t.text("lineup-unavailable-list", Some(&args([("names", unavailable.join(", "))])))).font(theme::regular(11.0)).color(theme::MUTED));
        }
    });
}

/// Not in the original: the kit the club plays in, of the ones it has; the one clicked, if any.
/// `offered` shows faded in the third's place when the club has none.
fn kit_choice(ui: &mut egui::Ui, t: &Translator, kits: &Kits, offered: Option<egui::TextureId>, chosen: i32) -> Option<usize> {
    const MARGIN: f32 = 10.0;
    let current = super::pitch::worn(kits, chosen).0;
    let mut clicked = None;
    menu::panel().inner_margin(MARGIN).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_height(KITS_PANEL - 2.0 * MARGIN - 2.0);
        ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
        ui.label(egui::RichText::new(t.text("lineup-kit-title", None)).font(theme::bold(13.0)).color(theme::TEXT));
        let size = vec2((ui.available_width() - 16.0) / 3.0, ui.available_height());
        ui.horizontal(|ui| {
            for (i, kit) in kits.iter().enumerate() {
                let faded = kit.is_none();
                let Some(kit) = kit.or(offered.filter(|_| i == 2)) else { continue };
                let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
                let on = current == Some(i);
                let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
                ui.painter().rect_filled(rect, 8.0, if on { theme::SELECTION } else { motion::mix(theme::CARD, theme::HOVER, hover) });
                ui.painter().rect_stroke(rect, 8.0, Stroke::new(if on { 1.5 } else { 1.0 }, if on { theme::ACCENT } else { theme::BORDER }), egui::StrokeKind::Inside);
                let side = (size.y - 4.0).min(62.0);
                ui.painter().image(kit, Rect::from_center_size(rect.center(), vec2(side, side)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(if faded { 0.35 } else { 1.0 }));
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
            }
        });
    });
    clicked
}

/// A section's title in the squad panel, its count on the right.
fn section(ui: &mut egui::Ui, title: &str, count: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).font(theme::bold(13.0)).color(theme::TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(count).font(theme::bold(12.0)).color(theme::MUTED));
        });
    });
    ui.add_space(2.0);
}

/// The formation, the style, the marking and where to attack (`bz.vd`), then the saved tactics,
/// the default line-up and the assistant coach's tactics.
fn tactics(state: &mut LineupState, ui: &mut egui::Ui, t: &Translator, career: &mut Career) {
    const FIELD: f32 = 186.0;
    let club = state.lineup.club;
    menu::panel().inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_height(TACTICS - 26.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(FIELD - 16.0);
                ui.label(egui::RichText::new(t.text("lineup-formation", None)).font(theme::bold(12.0)).color(theme::MUTED));
                let mut picked = None;
                // the combo's 0 is "Selecione opção", 1 "Resetar tudo"
                let current = state.lineup.formation().map_or(0, |f| f + 1);
                egui::ComboBox::from_id_salt("lineup-formation").width(FIELD - 24.0).height(420.0).selected_text(t.text(FORMATION_KEYS[current], None)).show_ui(ui, |ui| {
                    for (i, key) in FORMATION_KEYS.iter().enumerate().skip(1) {
                        if ui.selectable_label(current == i, t.text(key, None)).clicked() {
                            picked = Some(i);
                        }
                    }
                });
                // bz.bR: cU(index - 1), 0 being "Resetar tudo"
                if let Some(i) = picked {
                    state.lineup.pick_formation(&career.world, i - 1);
                    state.selected_slot = None;
                }
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_width(3.0 * FIELD);
                // bz.bS, bT, bU
                let tactics = &mut career.world.club_mut(club).tactics;
                let before = tactics.clone();
                widgets::tactics_combos(ui, t, "lineup-tactics", tactics);
                if *tactics != before {
                    state.lineup.keep_tactics(&mut career.world);
                }
            });
            ui.vertical(|ui| {
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    // bz.bE: c.a.SR.f(selected)
                    let default = &mut career.world.game.flag_bd;
                    if checkbox(ui, &t.text("lineup-default-checkbox", None), *default, true).clicked() {
                        *default = !*default;
                    }
                    ui.add_space(18.0);
                    assistant_choice(ui, t, career, club);
                });
            });
        });
        ui.add_space(8.0);
        saved_presets_row(state, ui, t, &mut career.world);
    });
}

/// A check box and its text, which also answers to the click.
fn checkbox(ui: &mut egui::Ui, text: &str, on: bool, enabled: bool) -> egui::Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let check = menu::check(ui, on, enabled);
        let text = egui::RichText::new(text).size(12.0).color(if enabled { theme::TEXT } else { theme::MUTED });
        check | ui.add(egui::Label::new(text).selectable(false).sense(if enabled { egui::Sense::click() } else { egui::Sense::hover() }))
    })
    .inner
}

/// Not in the original: whether the assistant coach writes the tactics of every match.
fn assistant_choice(ui: &mut egui::Ui, t: &Translator, career: &mut Career, club: ClubId) {
    let ready = career.world.club(club).human && neofoot_systems::tactics::assistant_ready_for(&career.world, &career.systems.config, club);
    let on = ready && !neofoot_systems::staff::own_tactics_for(&career.world, club);
    let response = checkbox(ui, &t.text("lineup-assistant-tactics", None), on, ready);
    if response.clicked() {
        neofoot_systems::staff::with_club(Some(club), || {
            career.systems.with(&mut career.world, &mut career.runtime, |m| m.set_assistant_tactics(!on));
        });
    }
    let tip = if ready { t.text("lineup-assistant-tactics-tip", None) } else { t.text("lineup-assistant-tactics-level", Some(&args([("level", neofoot_systems::tactics::ASSISTANT_LEVEL)]))) };
    response.on_hover_text(tip);
}

fn saved_presets_row(state: &mut LineupState, ui: &mut egui::Ui, t: &Translator, world: &mut World) {
    const PRESET_SLOTS: usize = 3;
    let club = state.lineup.club;
    let slot_label = |world: &World, i: usize| -> String {
        match world.club(club).saved_lineups.get(i).and_then(|s| s.as_ref()) {
            Some(saved) if !saved.name.trim().is_empty() => format!("{} - {}", i + 1, saved.name),
            Some(_) => t.text("lineup-saved-default-name", Some(&args([("number", (i + 1).to_string())]))),
            None => t.text("lineup-saved-slot-empty", Some(&args([("number", (i + 1).to_string())]))),
        }
    };
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t.text("lineup-saved-tactics", None)).font(theme::bold(12.0)).color(theme::MUTED));
        let mut picked_slot = None;
        egui::ComboBox::from_id_salt("lineup-preset")
            .width(150.0)
            .selected_text(slot_label(world, state.preset_slot))
            .show_ui(ui, |ui| {
                for i in 0..PRESET_SLOTS {
                    if ui.selectable_label(state.preset_slot == i, slot_label(world, i)).clicked() {
                        picked_slot = Some(i);
                    }
                }
            });
        if let Some(i) = picked_slot {
            state.preset_slot = i;
            state.preset_name = world
                .club(club)
                .saved_lineups
                .get(i)
                .and_then(|s| s.as_ref())
                .map(|s| s.name.clone())
                .unwrap_or_default();
        }
        ui.add(
            egui::TextEdit::singleline(&mut state.preset_name)
                .desired_width(110.0)
                .hint_text(t.text("lineup-saved-default-name", Some(&args([("number", (state.preset_slot + 1).to_string())]))))
                .font(theme::regular(12.0)),
        );
        let has_saved = world.club(club).saved_lineups.get(state.preset_slot).is_some_and(|s| s.is_some());
        if controls::compact_button(ui, &t.text("lineup-saved-load", None), controls::Kind::Secondary, has_saved).clicked()
            && state.lineup.load_preset(world, state.preset_slot)
        {
            state.selected_slot = None;
            state.error = None;
        }
        if controls::compact_button(ui, &t.text("lineup-saved-save", None), controls::Kind::Primary, true).clicked() {
            let trimmed = state.preset_name.trim().to_owned();
            let name = if trimmed.is_empty() {
                t.text("lineup-saved-default-name", Some(&args([("number", (state.preset_slot + 1).to_string())])))
            } else {
                trimmed
            };
            state.lineup.save_preset(world, state.preset_slot, name.clone());
            state.preset_name = name;
        }
    });
}

/// `bz.we`: the opponent and the pitch's condition, in the title's row.
fn match_info(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, club: ClubId, m: MatchId) {
    let g = world.game_match(m);
    let opponent = if g.home == Some(club) { g.away } else { g.home };
    if let Some(o) = opponent {
        ui.label(egui::RichText::new(t.text("lineup-opponent-label", None)).font(theme::regular(12.0)).color(theme::MUTED));
        crest(ui, files, world, o, 28.0);
        ui.label(egui::RichText::new(&world.club(o).name).font(theme::bold(13.0)).color(theme::TEXT));
        ui.add_space(14.0);
    }
    let condition = g.stadium_condition;
    let color = [theme::GOOD, theme::GOOD, theme::WARN, theme::BAD][condition.clamp(0, 3) as usize];
    ui.label(egui::RichText::new(t.text("lineup-pitch-condition", None)).font(theme::regular(12.0)).color(theme::MUTED));
    if layout::current() == Layout::Modern {
        // as tall as the crest next to it, not to make the row taller
        let (rect, _) = ui.allocate_exact_size(vec2(32.0, 28.0), egui::Sense::hover());
        widgets::paint_pitch_condition(ui.painter(), Rect::from_center_size(rect.center(), vec2(32.0, 32.0)), condition);
    }
    ui.label(egui::RichText::new(widgets::pitch_condition(t, condition)).font(theme::bold(13.0)).color(color));
}
