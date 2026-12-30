//! The Youth Academy & U-20 League screen (`bfmod.BaseDialog`, "Base e Campeonato Sub-20"):
//! manage junior prospects, follow the national youth league standings, and scout gems.

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::{ClubId, PlayerId};
use brasfoot_systems::awards::season::player_key;
use brasfoot_systems::youth_league::{self, TableRow};
use eframe::egui::{self, Color32, Stroke, vec2};

use crate::game_files::GameFiles;
use crate::glyphs;
use crate::screens::career::CareerScreen;
use crate::screens::controls;
use crate::screens::form::{Question, Reply};
use crate::screens::modkit::{self, GOLD, GOLD_DARK};
use crate::screens::{findings, player_table};
use brasfoot_systems::academy;
use brasfoot_systems::scouts::{self, ScoutError};
use crate::format;
use crate::screens::widgets;
use crate::{motion, theme};

pub struct YouthState {
    pub club: ClubId,
    pub tab: usize,
    /// The junior shown, marked with the accent.
    pub selected_player: Option<PlayerId>,
    /// The juniors picked with the check boxes.
    pub selection: Vec<PlayerId>,
    pub sort: Option<(&'static str, bool)>,
    pub status: Option<(String, Color32)>,
    /// The juniors the XI would field now (`escalacaoAtual`), refreshed after a change.
    xi: Vec<PlayerId>,
    xi_stale: bool,
    /// `Base.tick()` and `CampeonatoBase.tick()` ran for this opening.
    ticked: bool,
    pub(crate) question: Option<Question>,
    pub(crate) pending: Option<Pending>,
    /// The plan and staff tabs (`BASE_REALISTA`).
    pub(crate) plan: crate::screens::youth_plan::PlanState,
    /// The junior being renamed and the name typed.
    renaming: Option<(PlayerId, String)>,
    /// The youth league round shown and its match picked.
    round: Option<i32>,
    match_index: Option<usize>,
    /// The scouting tab's view, position filter, order, column sort and player.
    scout_view: usize,
    scout_position: usize,
    scout_order: usize,
    scout_sort: Option<(&'static str, bool)>,
    scout_selected: Option<PlayerId>,
    /// The graduates tab's column sort and player.
    graduates_sort: Option<(&'static str, bool)>,
    graduate_selected: Option<PlayerId>,
}

impl YouthState {
    pub fn new(club: ClubId) -> Self {
        YouthState {
            club,
            tab: 0,
            selected_player: None,
            selection: Vec::new(),
            sort: None,
            status: None,
            xi: Vec::new(),
            xi_stale: true,
            ticked: false,
            question: None,
            pending: None,
            renaming: None,
            round: None,
            match_index: None,
            scout_view: 0,
            scout_position: 0,
            scout_order: 0,
            scout_sort: None,
            scout_selected: None,
            graduates_sort: None,
            graduate_selected: None,
            plan: Default::default(),
        }
    }

    /// The academy changed under the screen: the XI and the picks are worked out again.
    pub(crate) fn mark_changed(&mut self) {
        self.xi_stale = true;
        self.selection.clear();
    }
}

const TABS: [&str; 5] = ["youth-tab-academy", "youth-tab-championship", "youth-tab-scouting", "youth-tab-graduates", "youth-tab-titles"];
/// The realistic academy's tabs, on the player's own club (`BASE_REALISTA`).
const PLAN_TABS: [&str; 2] = ["youth-tab-plan", "youth-tab-staff"];

pub fn window(
    s: &mut CareerScreen,
    opt_state: &mut Option<YouthState>,
    ctx: &egui::Context,
    t: &Translator,
    files: &GameFiles,
    open: &mut bool,
) {
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, GOLD_DARK));

    motion::dialog(ctx, "youth_dialog", open, motion::DialogSize::Large, frame, |ui, open| {
        body(s, opt_state, ui, t, files, open);
    });
    if let Some(state) = opt_state.as_mut()
        && let Some(reply) = modkit::question_overlay(ctx, t, "youth", &mut state.question)
        && reply == Reply::Yes
        && let Some(pending) = state.pending.take()
    {
        run_pending(s, state, t, pending);
    }
}

fn body(
    s: &mut CareerScreen,
    opt_state: &mut Option<YouthState>,
    ui: &mut egui::Ui,
    t: &Translator,
    files: &GameFiles,
    open: &mut bool,
) {
    let state = match opt_state.as_mut() {
        Some(st) => st,
        None => {
            *open = false;
            return;
        }
    };

    if !state.ticked && s.career.human_club() == Some(state.club) {
        let career = &mut s.career;
        career.systems.with(&mut career.world, &mut career.runtime, |m| m.open_youth_academy());
        state.ticked = true;
    }
    let club = s.career.world.club(state.club);
    let youth_count = club.youth_squad.len();
    let is_own_club = s.career.human_club() == Some(state.club);

    if widgets::dialog_title_with(ui, files, Some(glyphs::YOUTH), &t.text("youth-title", None), |ui| {
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(t.text("youth-count", Some(&args([("count", youth_count.to_string())]))))
                .font(theme::regular(12.0))
                .color(theme::MUTED),
        );
    }) {
        *open = false;
    }

    ui.add_space(8.0);

    let realistic = is_own_club && s.career.systems.config.on(brasfoot_systems::config::Switch::RealisticYouth);
    let mut names: Vec<String> = TABS.iter().map(|key| t.text(key, None)).collect();
    if realistic {
        names.extend(PLAN_TABS.iter().map(|key| t.text(key, None)));
    } else if state.tab >= TABS.len() {
        state.tab = 0;
    }
    if let Some(i) = controls::tabs(ui, &names, state.tab) {
        state.tab = i;
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);

    // every tab goes down to the dialog's end, over the status message when there is one
    let room = ui.available_height() - if state.status.is_some() { STATUS_HEIGHT } else { 0.0 };
    ui.allocate_ui(vec2(ui.available_width(), room), |ui| match state.tab {
        0 => tab_academy(s, state, ui, t, files, is_own_club),
        1 => tab_championship(s, state, ui, t, files),
        2 => tab_scouting(s, state, ui, t, files),
        3 => tab_graduates(s, state, ui, t, files),
        5 => crate::screens::youth_plan::tab_plan(s, state, ui, t, files),
        6 => crate::screens::youth_plan::tab_staff(s, state, ui, t, files),
        _ => tab_titles(s, ui, t, files),
    });

    // Status message if any
    if let Some((msg, color)) = &state.status {
        ui.label(egui::RichText::new(msg).font(theme::bold(12.0)).color(*color));
    }
}

/// The status message's line, under the tab.
const STATUS_HEIGHT: f32 = 24.0;

/// A bulk action of the juniors tab waiting for its confirmation.
#[derive(Clone, Debug, PartialEq)]
pub enum Pending {
    Release(Vec<PlayerId>),
    Promote(Vec<PlayerId>),
    /// The realistic academy's staff: a candidate hired, a professional fired.
    HireStaff(usize),
    FireStaff(brasfoot_model::mods::YouthRole),
}

/// The academy table's columns after the standard ones: status, best slot and scout report go
/// in the middle, the youth league numbers at the end.
const STATUS: player_table::Column = player_table::Column::new("youth-column-status", 64.0).ascending();
const ON_PITCH: player_table::Column = player_table::Column::new("youth-column-on-pitch", 92.0);
const POTENTIAL: player_table::Column = player_table::Column::new("youth-column-potential", 118.0);
const GAMES: player_table::Column = player_table::Column::new("youth-column-games", 30.0);
const GOALS: player_table::Column = player_table::Column::new("youth-column-goals", 30.0);
const ASSISTS: player_table::Column = player_table::Column::new("youth-column-assists", 30.0);
const AVERAGE: player_table::Column = player_table::Column::new("youth-column-average", 44.0);

/// Port of `BaseDialog.abaAcademia`'s table (Status, Pos, Jogador, Idade, Pé, Caract., Força,
/// Em campo, Potencial (olheiro), J, G, A, Média, Passe, Salário), laid out as the main screen's
/// table, with its skills, energy and Rating.
fn academy_columns(world: &brasfoot_model::world::World) -> Vec<player_table::Column> {
    use player_table::Standard as S;
    let mut c = vec![STATUS];
    c.extend(player_table::standard_columns(world, &[S::Position, S::Marker, S::Name, S::Side, S::Skills]));
    c.extend([ON_PITCH, POTENTIAL]);
    c.extend(player_table::standard_columns(world, &[S::YouthAge, S::Traits]));
    c.extend([GAMES, GOALS, ASSISTS, AVERAGE]);
    c.extend(player_table::standard_columns(world, &[S::Value, S::Salary, S::Energy, S::Rating]));
    c
}

fn academy_row(s: &CareerScreen, t: &Translator, p: PlayerId, xi: &[PlayerId], context: &player_table::RowContext) -> player_table::Row {
    use player_table::{Cell, Sort, Standard as S};
    let world = &s.career.world;
    let key = player_key(world, p);
    let n = |v: f64| Sort::Number(v);
    // "★ Fixo", "Titular", "Reserva"
    let (status, rank) = if world.mods.youth_league.priority_starters.contains(&key) {
        (Cell::Text(t.text("youth-status-fixed", None), GOLD, true), 0.0)
    } else if xi.contains(&p) {
        (Cell::Text(t.text("youth-status-starter", None), theme::GOOD, false), 1.0)
    } else {
        (Cell::Text(t.text("youth-status-reserve", None), theme::MUTED, false), 2.0)
    };
    let mut cells = vec![(status, n(rank))];
    cells.extend(player_table::standard_cells(world, t, p, context, &[S::Position, S::Marker, S::Name, S::Side, S::Skills]));
    // Motor.melhorValor (Motor.NOMES[melhorTipo])
    let value = brasfoot_engine::tactics::best_value(world, p);
    let kind = brasfoot_engine::tactics::best_kind(world, p);
    cells.push((Cell::text(t.text("youth-on-pitch", Some(&args([("value", value.to_string()), ("slot", findings::slot_name(t, kind))])))), n(value as f64)));
    // Base.relatorio: the scout's range and label
    match academy::youth_report(world, &s.career.systems.config, p) {
        Some(r) => {
            let label = t.text(report_short_key(r.label), None);
            let text = t.text("youth-potential", Some(&args([("low", r.low.to_string()), ("high", r.high.to_string()), ("label", label)])));
            cells.push((Cell::Text(text, report_color(r.label), false), n((r.low + r.high) as f64)));
        }
        None => cells.push((Cell::text("-"), n(-1.0))),
    }
    cells.extend(player_table::standard_cells(world, t, p, context, &[S::YouthAge, S::Traits]));
    let stats = world.mods.youth_league.stats.iter().find(|e| e.key == key);
    let games = stats.map_or(0, |e| e.games);
    cells.push((Cell::text(games.to_string()), n(games as f64)));
    let goals = stats.map_or(0, |e| e.goals);
    cells.push((Cell::text(goals.to_string()), n(goals as f64)));
    let assists = stats.map_or(0, |e| e.assists);
    cells.push((Cell::text(assists.to_string()), n(assists as f64)));
    match stats.filter(|e| e.games > 0) {
        Some(e) => cells.push((Cell::Text(format::rating_two(t, e.average()), widgets::rating_color(e.average()), false), n(e.average()))),
        None => cells.push((Cell::text("-"), n(-1.0))),
    }
    cells.extend(player_table::standard_cells(world, t, p, context, &[S::Value, S::Salary, S::Energy, S::Rating]));
    player_table::Row { player: p, cells }
}

/// `BaseDialog.rotuloCurto`
fn report_short_key(label: academy::YouthLabel) -> &'static str {
    match label {
        academy::YouthLabel::Star => "youth-report-short-star",
        academy::YouthLabel::Promise => "youth-report-short-promise",
        academy::YouthLabel::Squad => "youth-report-short-squad",
        academy::YouthLabel::Expendable => "youth-report-short-expendable",
    }
}

fn report_color(label: academy::YouthLabel) -> Color32 {
    match label {
        academy::YouthLabel::Star => GOLD,
        academy::YouthLabel::Promise => theme::GOOD,
        academy::YouthLabel::Squad => theme::TEXT,
        academy::YouthLabel::Expendable => theme::MUTED,
    }
}

/// The names of the players, one per line, for a confirmation.
fn name_list(world: &brasfoot_model::world::World, players: &[PlayerId]) -> String {
    players.iter().map(|&p| format!("• {}", world.player(p).name)).collect::<Vec<_>>().join("\n")
}

/// Tab 0: the juniors (`BaseDialog.abaAcademia`), with several picked at once (not in the mod).
fn tab_academy(s: &mut CareerScreen, state: &mut YouthState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, is_own_club: bool) {
    let club = state.club;
    let squad: Vec<PlayerId> = s.career.world.club(club).youth_squad.clone();
    state.selection.retain(|p| squad.contains(p));
    if state.xi_stale {
        let career = &mut s.career;
        state.xi = career.systems.with(&mut career.world, &mut career.runtime, |m| m.current_youth_xi(club));
        state.xi_stale = false;
    }

    if is_own_club {
        tactic_bar(s, ui, t);
        ui.add_space(2.0);
        notice(s, state, ui, t, &squad);
        ui.add_space(6.0);
        actions_bar(s, state, ui, t, &squad);
        ui.add_space(6.0);
    }

    let world = &s.career.world;
    let columns = academy_columns(world);
    let context = player_table::RowContext { today: world.today_millis(), next_competition: None };
    let rows: Vec<player_table::Row> = squad.iter().map(|&p| academy_row(s, t, p, &state.xi, &context)).collect();
    let shown = state.selected_player.filter(|p| squad.contains(p)).or_else(|| squad.first().copied());
    let chart = 120.0;
    let height = ui.available_height() - 22.0 - if shown.is_some() { chart + 8.0 } else { 0.0 };
    egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(6).show(ui, |ui| {
        ui.set_height(height);
        ui.set_width(ui.available_width());
        if squad.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(t.text("youth-empty", None)).font(theme::regular(13.0)).color(theme::MUTED));
            });
            return;
        }
        egui::ScrollArea::horizontal().id_salt("youth-academy-scroll").show(ui, |ui| {
            let out = player_table::Table {
                id: "youth-academy",
                columns: &columns,
                sort: &mut state.sort,
                current: state.selected_player,
                selection: if is_own_club { Some(&mut state.selection) } else { None },
                context_menu: None,
            }
            .show(ui, t, files, rows);
            if let Some(p) = out.clicked {
                state.selected_player = Some(p);
            }
            if let Some(p) = out.opened {
                s.open_player = Some(p);
            }
        });
    });
    if let Some(p) = state.selected_player.filter(|p| squad.contains(p)).or(shown) {
        ui.add_space(8.0);
        evolution(s, ui, t, p, chart);
    }
}

/// `BaseDialog`'s "Tática Sub-20", "Marcação" and "Ataque": the manual ones only without the
/// automatic style.
fn tactic_bar(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator) {
    let league = &s.career.world.mods.youth_league;
    let (mut style, mut marking, mut side) = (league.style, league.marking, league.side);
    let styles = ["youth-tactic-auto", "youth-tactic-balanced", "youth-tactic-all-out", "youth-tactic-counter"];
    let markings = ["lineup-marking-light", "lineup-marking-heavy", "lineup-marking-very-heavy"];
    let sides = ["lineup-attack-center", "lineup-attack-flanks"];
    ui.horizontal(|ui| {
        let label = |ui: &mut egui::Ui, key: &str| {
            ui.label(egui::RichText::new(t.text(key, None)).font(theme::bold(12.0)).color(GOLD));
        };
        label(ui, "youth-tactic-label");
        let mut index = (style + 1).clamp(0, 3) as usize;
        egui::ComboBox::from_id_salt("youth-style").width(210.0).selected_text(t.text(styles[index], None)).show_ui(ui, |ui| {
            for (i, key) in styles.iter().enumerate() {
                ui.selectable_value(&mut index, i, t.text(key, None));
            }
        });
        style = index as i32 - 1;
        let manual = style >= 0;
        ui.add_space(10.0);
        label(ui, "youth-tactic-marking");
        ui.add_enabled_ui(manual, |ui| {
            let mut m = marking.clamp(0, 2) as usize;
            egui::ComboBox::from_id_salt("youth-marking").width(120.0).selected_text(t.text(markings[m], None)).show_ui(ui, |ui| {
                for (i, key) in markings.iter().enumerate() {
                    ui.selectable_value(&mut m, i, t.text(key, None));
                }
            });
            marking = m as i32;
        });
        ui.add_space(10.0);
        label(ui, "youth-tactic-side");
        ui.add_enabled_ui(manual, |ui| {
            let mut d = side.clamp(0, 1) as usize;
            egui::ComboBox::from_id_salt("youth-side").width(130.0).selected_text(t.text(sides[d], None)).show_ui(ui, |ui| {
                for (i, key) in sides.iter().enumerate() {
                    ui.selectable_value(&mut d, i, t.text(key, None));
                }
            });
            side = d as i32;
        });
    });
    let league = &s.career.world.mods.youth_league;
    if (style, marking, side) != (league.style, league.marking, league.side) {
        let career = &mut s.career;
        career.systems.with(&mut career.world, &mut career.runtime, |m| m.set_youth_tactic(style, marking, side));
    }
}

/// The line under the tactic (`avisoElenco`): how the XI is picked, and what is missing.
fn notice(s: &CareerScreen, state: &YouthState, ui: &mut egui::Ui, t: &Translator, squad: &[PlayerId]) {
    let world = &s.career.world;
    let mut text = t.text("youth-notice", None);
    let keeper = squad.iter().any(|&p| world.player(p).position == 0);
    let fixed = squad.iter().filter(|&&p| world.mods.youth_league.priority_starters.contains(&player_key(world, p))).count();
    if squad.len() < 11 || !keeper {
        let missing = 11usize.saturating_sub(squad.len());
        let filled = if missing > 0 { t.text("youth-notice-filled-slots", Some(&args([("count", missing.to_string())]))) } else { t.text("youth-notice-filled-keeper", None) };
        let no_keeper = if keeper { String::new() } else { t.text("youth-notice-no-keeper", None) };
        text.push_str(&t.text("youth-notice-missing", Some(&args([("count", squad.len().to_string()), ("keeper", no_keeper), ("filled", filled)]))));
    } else if fixed > 0 {
        text.push_str(&t.text("youth-notice-fixed", Some(&args([("count", fixed.to_string())]))));
    }
    let _ = state;
    ui.label(egui::RichText::new(text).font(theme::regular(11.5)).color(theme::MUTED));
}

/// The selection's actions: pick the over-age ones, mark the fixed starters, promote, release
/// and rename (one at a time).
fn actions_bar(s: &mut CareerScreen, state: &mut YouthState, ui: &mut egui::Ui, t: &Translator, squad: &[PlayerId]) {
    let count = state.selection.len();
    ui.horizontal(|ui| {
        let text = if count == 0 { t.text("youth-selection-none", None) } else { t.text("youth-selection-count", Some(&args([("count", count.to_string())]))) };
        ui.label(egui::RichText::new(text).font(theme::bold(13.0)).color(Color32::WHITE));
        ui.add_space(8.0);
        let over: Vec<PlayerId> = squad.iter().copied().filter(|&p| s.career.world.player(p).age >= 20).collect();
        if controls::compact_button(ui, &t.text("youth-select-over-age", Some(&args([("count", over.len().to_string())]))), controls::Kind::Secondary, !over.is_empty()).clicked() {
            state.selection = over;
        }
        if count > 0 && controls::compact_button(ui, &t.text("youth-select-clear", None), controls::Kind::Secondary, true).clicked() {
            state.selection.clear();
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if controls::button(ui, &t.text("youth-button-promote", None), controls::Kind::Primary, count > 0).clicked() {
                let free = 35usize.saturating_sub(s.career.world.club(state.club).squad.len());
                let mut text = t.text("youth-confirm-promote", Some(&args([("count", count.to_string()), ("names", name_list(&s.career.world, &state.selection))])));
                if count > free {
                    text.push_str("\n\n");
                    text.push_str(&t.text("youth-confirm-promote-full", Some(&args([("free", free.to_string())]))));
                }
                state.question = Some(modkit::confirm(t.text("youth-confirm-promote-title", None), text));
                state.pending = Some(Pending::Promote(state.selection.clone()));
            }
            ui.add_space(6.0);
            if controls::button(ui, &t.text("youth-button-release", None), controls::Kind::Secondary, count > 0).clicked() {
                let text = t.text("youth-confirm-release", Some(&args([("count", count.to_string()), ("names", name_list(&s.career.world, &state.selection))])));
                state.question = Some(modkit::confirm(t.text("youth-confirm-release-title", None), text));
                state.pending = Some(Pending::Release(state.selection.clone()));
            }
            ui.add_space(6.0);
            if controls::button(ui, &t.text("youth-button-rename", None), controls::Kind::Secondary, count == 1).clicked() {
                let p = state.selection[0];
                state.renaming = Some((p, s.career.world.player(p).name.clone()));
            }
            ui.add_space(6.0);
            if controls::button(ui, &t.text("youth-button-priority", None), controls::Kind::Secondary, count > 0).clicked() {
                let picked = state.selection.clone();
                let career = &mut s.career;
                let full = career.systems.with(&mut career.world, &mut career.runtime, |m| picked.iter().filter(|&&p| !m.toggle_priority_starter(p)).count());
                if full > 0 {
                    state.question = Some(modkit::message(t.text("youth-title", None), t.text("youth-priority-full", None)));
                }
                state.xi_stale = true;
            }
        });
    });
    if let Some((p, name)) = state.renaming.as_mut() {
        let p = *p;
        let mut save = false;
        let mut cancel = false;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(t.text("youth-rename-label", Some(&args([("name", s.career.world.player(p).name.clone())])))).font(theme::regular(12.0)));
            let edit = ui.add(egui::TextEdit::singleline(name).desired_width(220.0));
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                save = true;
            }
            save |= controls::compact_button(ui, &t.text("youth-rename-save", None), controls::Kind::Primary, !name.trim().is_empty()).clicked();
            cancel = controls::compact_button(ui, &t.text("youth-rename-cancel", None), controls::Kind::Secondary, true).clicked();
        });
        if save {
            let new = name.trim().to_owned();
            if !new.is_empty() && new != s.career.world.player(p).name {
                let career = &mut s.career;
                career.systems.with(&mut career.world, &mut career.runtime, |m| m.rename_junior(p, new));
            }
            state.renaming = None;
        } else if cancel {
            state.renaming = None;
        }
    }
}

/// Runs a confirmed bulk action.
fn run_pending(s: &mut CareerScreen, state: &mut YouthState, t: &Translator, pending: Pending) {
    if matches!(pending, Pending::HireStaff(_) | Pending::FireStaff(_)) {
        crate::screens::youth_plan::run_pending(s, state, t, pending);
        return;
    }
    let club = state.club;
    let career = &mut s.career;
    match pending {
        Pending::Release(players) => {
            let count = players.len();
            career.systems.with(&mut career.world, &mut career.runtime, |m| {
                for &p in &players {
                    m.release_junior(club, p);
                }
            });
            state.status = Some((t.text("youth-released-count", Some(&args([("count", count.to_string())]))), theme::WARN));
        }
        Pending::Promote(players) => {
            let mut done = 0;
            let mut full = false;
            for &p in &players {
                match career.systems.promote_junior(&mut career.world, &mut career.runtime, club, p) {
                    Ok(()) => done += 1,
                    Err(_) => {
                        full = true;
                        break;
                    }
                }
            }
            let mut text = t.text("youth-promoted-count", Some(&args([("count", done.to_string())])));
            if full {
                text.push(' ');
                text.push_str(&t.text("youth-squad-full", None));
            }
            state.status = Some((text, if full { theme::WARN } else { theme::GOOD }));
        }
        Pending::HireStaff(_) | Pending::FireStaff(_) => {}
    }
    state.selection.clear();
    state.xi_stale = true;
}

/// The leaders shown in each of the three lists, and the lists' height: the header with the
/// space under it, and the rows.
const LEADERS: usize = 5;
const LEADERS_HEIGHT: f32 = 26.0 + 4.0 + 2.0 + 24.0 * LEADERS as f32;
/// The least the match's report shows, two lines, and the frame and the spaces around it.
const REPORT: f32 = 48.0;
const REPORT_AROUND: f32 = 30.0;

/// Tab 1: the youth league (`BaseDialog.abaCampeonato`): the standings on the left, the rounds,
/// their matches, the selected match's report and the leaders on the right. Not in the mod: the
/// clubs' crests in place of the flags and the leaders under the report, which leaves the
/// standings the whole height.
fn tab_championship(s: &mut CareerScreen, state: &mut YouthState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    let world = &s.career.world;
    let league = &world.mods.youth_league;
    let rows: Vec<TableRow> = youth_league::table(world);
    if rows.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(t.text("youth-league-not-started", None)).font(theme::regular(13.0)).color(theme::MUTED));
        });
        return;
    }
    let mine = s.career.human_club().map(|c| world.club(c).id);
    // the clubs of the league by the id the youth league keeps
    let clubs: std::collections::HashMap<i32, ClubId> = world.game.clubs.iter().map(|&c| (world.club(c).id, c)).collect();
    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        // the standings
        ui.vertical(|ui| {
            ui.set_width(600.0);
            ui.set_height(height);
            section_title(ui, &t.text("youth-league-standings", None));
            let columns: Vec<(String, f32)> = [("#", 32.0), ("tables-column-club", 185.0), ("tables-column-points", 38.0), ("tables-column-games", 34.0), ("tables-column-wins", 34.0), ("tables-column-draws", 34.0), ("tables-column-losses", 34.0), ("tables-column-for", 38.0), ("tables-column-against", 38.0), ("tables-column-difference", 38.0), ("%", 45.0)]
                .iter()
                .map(|&(k, w)| (if k.len() <= 1 { k.to_owned() } else { t.text(k, None) }, w))
                .collect();
            let cells: Vec<Vec<modkit::Cell>> = rows
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let own = mine == Some(r.club);
                    let name = modkit::Cell { bold: own, crest: clubs.get(&r.club).copied(), ..modkit::Cell::flagged(r.name.clone(), r.country) };
                    let percent = if r.games > 0 { r.points * 100 / (r.games * 3) } else { 0 };
                    vec![(i + 1).into(), name, r.points.into(), r.games.into(), r.wins.into(), r.draws.into(), r.losses.into(), r.goals_for.into(), r.goals_against.into(), r.goal_difference().into(), format!("{percent}%").into()]
                })
                .collect();
            let own = rows.iter().position(|r| mine == Some(r.club));
            modkit::table_with(ui, files, "youth-standings", &columns, &cells, modkit::TableLook { highlight_first: true, crests: Some(world), lit: own });
        });
        ui.add_space(14.0);
        // the rounds
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.set_height(height);
            let total = youth_league::total_rounds(league).max(1);
            let played = youth_league::rounds_played(league);
            let mut round = state.round.unwrap_or(played.max(1)).clamp(1, total);
            ui.horizontal(|ui| {
                if controls::stepper(ui, "◀", round > 1).clicked() {
                    round -= 1;
                    state.match_index = None;
                }
                let name = |r: i32| t.text(if r <= played { "youth-league-round-played" } else { "youth-league-round-to-play" }, Some(&args([("round", r.to_string())])));
                let before = round;
                egui::ComboBox::from_id_salt("youth-round").width(220.0).selected_text(name(round)).show_ui(ui, |ui| {
                    for r in 1..=total {
                        ui.selectable_value(&mut round, r, name(r));
                    }
                });
                if round != before {
                    state.match_index = None;
                }
                if controls::stepper(ui, "▶", round < total).clicked() {
                    round += 1;
                    state.match_index = None;
                }
            });
            state.round = Some(round);
            ui.add_space(6.0);
            let matches: Vec<&brasfoot_model::mods::YouthLeagueMatch> = league.matches.iter().filter(|m| m.round == round).collect();
            // the player's match is picked first
            let own = matches.iter().position(|m| mine.is_some_and(|c| m.home == c || m.away == c)).unwrap_or(0);
            let mut picked = Some(state.match_index.unwrap_or(own));
            let columns = vec![(t.text("youth-league-column-home", None), 160.0), (t.text("youth-league-column-score", None), 60.0), (t.text("youth-league-column-away", None), 160.0), (t.text("youth-league-column-date", None), 80.0)];
            let cells: Vec<Vec<modkit::Cell>> = matches
                .iter()
                .map(|m| {
                    let score = if m.played { format!("{} x {}", m.home_goals, m.away_goals) } else { "vs".into() };
                    let bold = mine.is_some_and(|c| m.home == c || m.away == c);
                    let (d, mo, y) = m.date;
                    vec![modkit::Cell { text: m.home_name.clone(), bold, ..Default::default() }, modkit::Cell::strong(score), modkit::Cell { text: m.away_name.clone(), bold, ..Default::default() }, format!("{d:02}/{mo:02}/{y}").into()]
                })
                .collect();
            // ten matches, or what a low window leaves over the report and the leaders
            let title = 35.0;
            let list = (ui.available_height() - title - REPORT - REPORT_AROUND - LEADERS_HEIGHT).clamp(120.0, 246.0);
            modkit::select_table(ui, files, "youth-round-matches", &columns, &cells, &mut picked, list);
            state.match_index = picked;
            ui.add_space(4.0);
            section_title(ui, &t.text("youth-league-report", None));
            // what the leaders and the margins leave
            let report = (ui.available_height() - LEADERS_HEIGHT - REPORT_AROUND).max(REPORT);
            egui::Frame::new().fill(theme::CARD).corner_radius(6).inner_margin(10).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(report);
                egui::ScrollArea::vertical().id_salt("youth-report").max_height(report).show(ui, |ui| match picked.and_then(|i| matches.get(i)) {
                    None => {
                        ui.label(egui::RichText::new(t.text("youth-league-report-pick", None)).color(theme::MUTED));
                    }
                    Some(m) if !m.played => {
                        ui.label(egui::RichText::new(format!("{} vs {}", m.home_name, m.away_name)).font(theme::bold(13.0)));
                        ui.label(egui::RichText::new(t.text("youth-league-report-not-played", Some(&args([("round", m.round.to_string())])))).color(theme::MUTED));
                    }
                    Some(m) => {
                        ui.label(egui::RichText::new(format!("{} {} x {} {}", m.home_name, m.home_goals, m.away_goals, m.away_name)).font(theme::bold(14.0)).color(Color32::WHITE));
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(t.text(
                                "youth-league-report-stats",
                                Some(&args([("home", m.home_possession.to_string()), ("away", (100 - m.home_possession).to_string()), ("home_shots", m.home_shots.to_string()), ("away_shots", m.away_shots.to_string())])),
                            ))
                            .color(theme::MUTED),
                        );
                        ui.add_space(6.0);
                        if m.goals.is_empty() {
                            ui.label(t.text("youth-league-report-no-goals", None));
                        }
                        for g in &m.goals {
                            ui.label(format!("• {}", goal_line(t, g)));
                        }
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                let stats = &league.stats;
                ui.spacing_mut().item_spacing.x = 8.0;
                let width = (ui.available_width() - 16.0) / 3.0;
                let mut by = |title: &str, value: &dyn Fn(&brasfoot_model::mods::YouthLeagueStats) -> Option<(f64, String)>| {
                    let mut list: Vec<(f64, &brasfoot_model::mods::YouthLeagueStats, String)> = stats.iter().filter_map(|e| value(e).map(|(v, text)| (v, e, text))).collect();
                    list.sort_by(|a, b| b.0.total_cmp(&a.0));
                    let columns = vec![(title.to_owned(), 150.0), (String::new(), 46.0)];
                    let cells: Vec<Vec<modkit::Cell>> = list
                        .iter()
                        .take(LEADERS)
                        .map(|(_, e, text)| {
                            let own = mine == Some(e.club);
                            let mut name = modkit::Cell { bold: own, crest: clubs.get(&e.club).copied(), ..modkit::Cell::flagged(e.name.clone(), e.country) };
                            if own {
                                name.color = Some(GOLD);
                            }
                            vec![name, text.clone().into()]
                        })
                        .collect();
                    ui.allocate_ui_with_layout(vec2(width, LEADERS_HEIGHT), egui::Layout::top_down(egui::Align::Min), |ui| modkit::table_with(ui, files, title, &columns, &cells, modkit::TableLook { crests: Some(world), ..Default::default() }));
                };
                by(&t.text("youth-league-leaders-goals", None), &|e| (e.goals > 0).then(|| (e.goals as f64 + e.average() / 100.0, e.goals.to_string())));
                by(&t.text("youth-league-leaders-assists", None), &|e| (e.assists > 0).then(|| (e.assists as f64 + e.average() / 100.0, e.assists.to_string())));
                // CampeonatoBase's best player needs a third of the rounds played
                let min_games = (youth_league::rounds_played(league) / 3).max(1);
                by(&t.text("youth-league-leaders-ratings", None), &|e| (e.games >= min_games).then(|| (e.average(), format::rating_two(t, e.average()))));
            });
        });
    });
}

/// A goal of the report: "14' Dardo Salas (Ass: Patricio Marini) [Paris FC]".
fn goal_line(t: &Translator, g: &brasfoot_model::mods::YouthLeagueGoal) -> String {
    let scorer = g.scorer.clone().unwrap_or_else(|| t.text("youth-league-stand-in", None));
    let detail = match g.kind {
        2 => t.text("youth-league-goal-own", None),
        3 => t.text("youth-league-goal-penalty", None),
        4 => t.text("youth-league-goal-free-kick", None),
        _ => String::new(),
    };
    let assist = g.assist.as_ref().map(|a| t.text("youth-league-goal-assist", Some(&args([("name", a.clone())])))).unwrap_or_default();
    t.text("youth-league-goal", Some(&args([("minute", g.minute.to_string()), ("scorer", scorer), ("detail", detail), ("assist", assist), ("club", g.club.clone())])))
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(theme::bold(12.0)).color(GOLD));
    ui.add_space(4.0);
}

/// `POSICOES_FILTRO` without "Qualquer": goleiro, lateral, zagueiro, meia, atacante.
const POSITION_FILTERS: [&str; 6] = ["youth-scout-position-any", "youth-scout-position-goalkeeper", "youth-scout-position-fullback", "youth-scout-position-defender", "youth-scout-position-midfielder", "youth-scout-position-forward"];
/// `VISOES_DESTAQUES` without the history, which has its own tab.
const SCOUT_VIEWS: [&str; 2] = ["youth-scout-view-league", "youth-scout-view-country"];
/// `ORDEM_DESTAQUES`
const SCOUT_ORDERS: [&str; 4] = ["youth-scout-order-goals", "youth-scout-order-rating", "youth-scout-order-pitch", "youth-scout-order-age"];

/// Tab 2: scouting the country's youth (`BaseDialog.abaDestaques`): the youth league's stand-outs or
/// every academy of the country, at most 200, to buy for the academy or to send a scout to.
fn tab_scouting(s: &mut CareerScreen, state: &mut YouthState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    let world = &s.career.world;
    let mine = s.career.human_club();
    ui.horizontal(|ui| {
        let label = |ui: &mut egui::Ui, key: &str| {
            ui.label(egui::RichText::new(t.text(key, None)).font(theme::bold(12.0)).color(GOLD));
        };
        let combo = |ui: &mut egui::Ui, id: &str, keys: &[&str], value: &mut usize, width: f32| {
            egui::ComboBox::from_id_salt(id).width(width).selected_text(t.text(keys[*value], None)).show_ui(ui, |ui| {
                for (i, key) in keys.iter().enumerate() {
                    ui.selectable_value(value, i, t.text(key, None));
                }
            });
        };
        label(ui, "youth-scout-view");
        combo(ui, "youth-scout-view", &SCOUT_VIEWS, &mut state.scout_view, 260.0);
        ui.add_space(10.0);
        label(ui, "youth-scout-position");
        combo(ui, "youth-scout-position", &POSITION_FILTERS, &mut state.scout_position, 120.0);
        ui.add_space(10.0);
        label(ui, "youth-scout-order");
        combo(ui, "youth-scout-order", &SCOUT_ORDERS, &mut state.scout_order, 200.0);
    });
    ui.add_space(6.0);

    // the candidates: the youth players of the player's country
    let country = mine.map(|c| world.club(c).country);
    let position = state.scout_position as i32 - 1;
    let league = &world.mods.youth_league;
    let stats = |p: PlayerId| {
        let key = player_key(world, p);
        league.stats.iter().find(|e| e.key == key)
    };
    let pick = |with_games: bool| -> Vec<PlayerId> {
        world
            .game
            .youth_players
            .iter()
            .copied()
            .filter(|&p| {
                let x = world.player(p);
                x.club.is_some_and(|c| country.is_none_or(|k| world.club(c).country == k)) && (position < 0 || x.position == position) && (!with_games || stats(p).is_some_and(|e| e.games > 0))
            })
            .collect()
    };
    let mut candidates = pick(state.scout_view == 0);
    // before the first round the stand-outs are every junior of the country
    if state.scout_view == 0 && candidates.is_empty() {
        candidates = pick(false);
    }
    let goals = |p: PlayerId| stats(p).map_or(0, |e| e.goals);
    let average = |p: PlayerId| stats(p).map_or(0.0, |e| e.average());
    match state.scout_order {
        0 => candidates.sort_by(|&a, &b| goals(b).cmp(&goals(a)).then(average(b).total_cmp(&average(a)))),
        1 => candidates.sort_by(|&a, &b| average(b).total_cmp(&average(a)).then(goals(b).cmp(&goals(a)))),
        2 => candidates.sort_by_key(|&p| std::cmp::Reverse(scouts::estimate(world, p))),
        _ => candidates.sort_by(|&a, &b| world.player(a).age.cmp(&world.player(b).age).then(scouts::estimate(world, b).cmp(&scouts::estimate(world, a)))),
    }
    candidates.truncate(200);

    use player_table::{Cell, Column, Sort, Standard as S};
    let mut columns = player_table::standard_columns(world, &[S::Name, S::YouthAge, S::Position]);
    columns.extend([Column::new("youth-column-club", 150.0).ascending(), GAMES, GOALS, ASSISTS, AVERAGE]);
    columns.extend(player_table::standard_columns(world, &[S::Strength]));
    columns.extend([Column::new("youth-column-on-pitch-estimate", 110.0), POTENTIAL]);
    columns.extend(player_table::standard_columns(world, &[S::Value]));
    let context = player_table::RowContext::default();
    let rows: Vec<player_table::Row> = candidates
        .iter()
        .map(|&p| {
            let n = |v: f64| Sort::Number(v);
            let x = world.player(p);
            let mut cells = player_table::standard_cells(world, t, p, &context, &[S::Name, S::YouthAge, S::Position]);
            let club = x.club.map(|c| world.club(c).name.clone()).unwrap_or_default();
            let own = x.club.is_some() && x.club == mine;
            cells.push((Cell::Text(club.clone(), if own { GOLD } else { theme::TEXT }, own), Sort::Text(club)));
            let e = stats(p);
            for v in [e.map_or(0, |e| e.games), e.map_or(0, |e| e.goals), e.map_or(0, |e| e.assists)] {
                cells.push((Cell::text(v.to_string()), n(v as f64)));
            }
            match e.filter(|e| e.games > 0) {
                Some(e) => cells.push((Cell::Text(format::rating_two(t, e.average()), widgets::rating_color(e.average()), false), n(e.average()))),
                None => cells.push((Cell::text("-"), n(-1.0))),
            }
            cells.extend(player_table::standard_cells(world, t, p, &context, &[S::Strength]));
            // Olheiros.campo(p, vaga) (Motor.NOMES[Motor.tipo(vaga)])
            let estimate = scouts::estimate_in(world, p, scouts::report_slot(world, p));
            let kind = brasfoot_engine::tactics::best_kind(world, p);
            cells.push((Cell::text(t.text("youth-on-pitch", Some(&args([("value", estimate.to_string()), ("slot", findings::slot_name(t, kind))])))), n(estimate as f64)));
            match academy::youth_report(world, &s.career.systems.config, p) {
                Some(r) => {
                    let label = t.text(report_short_key(r.label), None);
                    cells.push((Cell::Text(t.text("youth-potential", Some(&args([("low", r.low.to_string()), ("high", r.high.to_string()), ("label", label)]))), report_color(r.label), false), n((r.low + r.high) as f64)));
                }
                None => cells.push((Cell::text("-"), n(-1.0))),
            }
            cells.extend(player_table::standard_cells(world, t, p, &context, &[S::Value]));
            player_table::Row { player: p, cells }
        })
        .collect();
    if state.scout_selected.is_some_and(|p| !candidates.contains(&p)) {
        state.scout_selected = None;
    }
    let current = state.scout_selected.or_else(|| candidates.first().copied());
    let height = ui.available_height() - 44.0;
    egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(6).show(ui, |ui| {
        ui.set_height(height);
        ui.set_width(ui.available_width());
        if candidates.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.label(egui::RichText::new(t.text("youth-scout-empty", None)).color(theme::MUTED)));
            return;
        }
        let out = player_table::Table { id: "youth-scouting", columns: &columns, sort: &mut state.scout_sort, current, selection: None, context_menu: None }.show(ui, t, files, rows);
        if let Some(p) = out.clicked {
            state.scout_selected = Some(p);
        }
        if let Some(p) = out.opened {
            s.open_player = Some(p);
        }
    });
    ui.add_space(6.0);
    let Some(target) = current else { return };
    ui.horizontal(|ui| {
        if controls::button(ui, &t.text("youth-scout-buy", None), controls::Kind::Primary, mine.is_some()).clicked()
            && let Some(club) = mine
        {
            let world = &s.career.world;
            if world.player(target).club == Some(club) {
                state.question = Some(modkit::message(t.text("youth-title", None), t.text("youth-scout-own", None)));
            } else if world.club(club).youth_squad.len() >= 20 {
                state.question = Some(modkit::message(t.text("youth-title", None), t.text("youth-scout-full", None)));
            } else {
                s.offer_state = Some(crate::screens::offer::OfferState::new_youth(world, target));
                s.offer_open = true;
                state.xi_stale = true;
            }
        }
        ui.add_space(6.0);
        let cost = format::compact_money(t, scouts::cost(&s.career.world));
        if controls::button(ui, &t.text("youth-scout-send", Some(&args([("cost", cost)]))), controls::Kind::Secondary, mine.is_some()).clicked() {
            let career = &mut s.career;
            let name = career.world.player(target).name.clone();
            let text = match career.systems.with(&mut career.world, &mut career.runtime, |m| m.send_scout(target)) {
                Ok(()) => t.text("youth-scout-sent", Some(&args([("name", name)]))),
                Err(e) => t.text(
                    match e {
                        ScoutError::NoClub => "management-scouts-error-no-club",
                        ScoutError::AlreadyKnown => "management-scouts-error-known",
                        ScoutError::AlreadyWatching => "management-scouts-error-watching",
                        ScoutError::AllBusy => "management-scouts-error-busy",
                        ScoutError::NoCash => "management-scouts-error-cash",
                    },
                    None,
                ),
            };
            state.question = Some(modkit::message(t.text("youth-title", None), text));
        }
        ui.add_space(10.0);
        ui.label(egui::RichText::new(t.text("youth-scout-count", Some(&args([("count", candidates.len().to_string())])))).color(theme::MUTED));
    });
}

/// Tab 4: the youth league's titles: the player's club's record, the champions year by year
/// (`BaseDialog`'s "Histórico de Campeões da Base") and the clubs by titles (not in the mod).
fn tab_titles(s: &CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    let world = &s.career.world;
    let history = &world.mods.youth_league.history;
    let mine = s.career.human_club().map(|c| world.club(c).name.clone());
    let own = |name: &str| mine.as_deref() == Some(name);
    let titles = history.iter().filter(|h| own(&h.champion)).count();
    let runner_up = history.iter().filter(|h| own(&h.runner_up)).count();
    let best = history.iter().filter(|h| h.player_position > 0).min_by_key(|h| (h.player_position, -h.year));
    let seasons = history.iter().filter(|h| h.player_position > 0).count();
    let last = history.iter().filter(|h| own(&h.champion)).map(|h| h.year).max();
    ui.horizontal(|ui| {
        let mut card = |label: &str, value: String| {
            egui::Frame::new().fill(theme::CARD).corner_radius(8).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(190.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(label).font(theme::regular(11.5)).color(theme::MUTED));
                    ui.label(egui::RichText::new(value).font(theme::bold(20.0)).color(Color32::WHITE));
                });
            });
            ui.add_space(8.0);
        };
        card(&t.text("youth-titles-titles", None), titles.to_string());
        card(&t.text("youth-titles-runner-up", None), runner_up.to_string());
        card(&t.text("youth-titles-best", None), best.map(|h| t.text("youth-titles-best-value", Some(&args([("position", h.player_position.to_string()), ("year", h.year.to_string())])))).unwrap_or_else(|| "-".into()));
        card(&t.text("youth-titles-seasons", None), seasons.to_string());
        card(&t.text("youth-titles-last", None), last.map(|y| y.to_string()).unwrap_or_else(|| "-".into()));
    });
    ui.add_space(10.0);
    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(770.0);
            ui.set_height(height);
            section_title(ui, &t.text("youth-titles-history", None));
            let columns: Vec<(String, f32)> = [("youth-titles-column-year", 50.0), ("youth-titles-column-champion", 160.0), ("youth-titles-column-runner-up", 160.0), ("youth-titles-column-top-scorer", 220.0), ("youth-titles-column-best-player", 220.0), ("youth-titles-column-position", 90.0)]
                .iter()
                .map(|&(k, w)| (t.text(k, None), w))
                .collect();
            // newest first (the season just finished is added at the end)
            let mut years: Vec<&brasfoot_model::mods::YouthLeagueChampion> = history.iter().collect();
            years.sort_by_key(|h| std::cmp::Reverse(h.year));
            let cells: Vec<Vec<modkit::Cell>> = years
                .iter()
                .map(|h| {
                    let club = |name: &str| if own(name) { modkit::Cell::colored(name, GOLD) } else { name.into() };
                    let scorer = h.top_scorer.as_ref().map(|(n, c, g)| t.text("youth-league-top-scorer", Some(&args([("name", n.clone()), ("club", c.clone()), ("goals", g.to_string())])))).unwrap_or_else(|| "-".into());
                    let craque = h.best_player.as_ref().map(|(n, c, a)| t.text("youth-league-best-player", Some(&args([("name", n.clone()), ("club", c.clone()), ("average", format::rating_two(t, *a))])))).unwrap_or_else(|| "-".into());
                    let place = if h.player_position > 0 { t.text("youth-titles-place", Some(&args([("position", h.player_position.to_string())]))) } else { "-".into() };
                    vec![h.year.into(), club(&h.champion), club(&h.runner_up), scorer.into(), craque.into(), place.into()]
                })
                .collect();
            if cells.is_empty() {
                ui.label(egui::RichText::new(t.text("youth-titles-empty", None)).color(theme::MUTED));
            } else {
                modkit::table(ui, files, "youth-history", &columns, &cells, false);
            }
        });
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.set_width(400.0);
            ui.set_height(height);
            section_title(ui, &t.text("youth-titles-ranking", None));
            let mut by_club: Vec<(String, usize, usize)> = Vec::new();
            for h in history {
                for (name, won) in [(&h.champion, true), (&h.runner_up, false)] {
                    if name.is_empty() || name == "-" {
                        continue;
                    }
                    let i = by_club.iter().position(|c| &c.0 == name).unwrap_or_else(|| {
                        by_club.push((name.clone(), 0, 0));
                        by_club.len() - 1
                    });
                    if won {
                        by_club[i].1 += 1;
                    } else {
                        by_club[i].2 += 1;
                    }
                }
            }
            by_club.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
            let columns = vec![("#".to_owned(), 30.0), (t.text("tables-column-club", None), 170.0), (t.text("youth-titles-column-titles", None), 60.0), (t.text("youth-titles-column-runner-ups", None), 60.0)];
            let cells: Vec<Vec<modkit::Cell>> = by_club
                .iter()
                .enumerate()
                .map(|(i, (name, won, second))| {
                    let club = if own(name) { modkit::Cell { text: name.clone(), bold: true, color: Some(GOLD), ..Default::default() } } else { name.into() };
                    vec![(i + 1).into(), club, (*won).into(), (*second).into()]
                })
                .collect();
            modkit::table(ui, files, "youth-ranking", &columns, &cells, true);
        });
    });
}

/// Tab 3: the juniors who left the player's academy (not in the mod): promoted, sold or
/// released, with where they are now.
fn tab_graduates(s: &mut CareerScreen, state: &mut YouthState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    use brasfoot_model::mods::GraduateExit;
    use player_table::{Cell, Column, Sort, Standard as S};
    let world = &s.career.world;
    let club_id = world.club(state.club).id;
    let graduates: Vec<&brasfoot_model::mods::Graduate> = world.mods.academy_graduates.iter().rev().filter(|g| g.club == club_id).collect();
    let count = |exit: GraduateExit| graduates.iter().filter(|g| g.exit == exit).count();
    let stars = graduates.iter().filter(|g| world.player(g.player).star || world.player(g.player).world_class).count();
    ui.horizontal(|ui| {
        for (key, value) in [("youth-graduates-total", graduates.len()), ("youth-graduates-promoted", count(GraduateExit::Promoted)), ("youth-graduates-sold", count(GraduateExit::Sold)), ("youth-graduates-released", count(GraduateExit::Released)), ("youth-graduates-stars", stars)] {
            egui::Frame::new().fill(theme::CARD).corner_radius(8).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
                ui.set_width(190.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(t.text(key, None)).font(theme::regular(11.5)).color(theme::MUTED));
                    ui.label(egui::RichText::new(value.to_string()).font(theme::bold(18.0)).color(Color32::WHITE));
                });
            });
            ui.add_space(8.0);
        }
    });
    ui.add_space(8.0);
    let mut columns = player_table::standard_columns(world, &[S::Position, S::Name, S::Age]);
    columns.extend([Column::new("youth-graduates-column-exit", 90.0).ascending(), Column::new("youth-graduates-column-year", 44.0), Column::new("youth-graduates-column-exit-strength", 70.0), Column::new("youth-column-club", 160.0).ascending()]);
    columns.extend(player_table::standard_columns(world, &[S::Strength, S::CareerGoals, S::Value, S::Rating]));
    let context = player_table::RowContext::default();
    let rows: Vec<player_table::Row> = graduates
        .iter()
        .map(|g| {
            let p = g.player;
            let n = |v: f64| Sort::Number(v);
            let mut cells = player_table::standard_cells(world, t, p, &context, &[S::Position, S::Name, S::Age]);
            let (key, color) = match g.exit {
                GraduateExit::Promoted => ("youth-graduates-exit-promoted", theme::GOOD),
                GraduateExit::Sold => ("youth-graduates-exit-sold", GOLD),
                GraduateExit::Released => ("youth-graduates-exit-released", theme::MUTED),
            };
            cells.push((Cell::Text(t.text(key, None), color, false), n(g.exit as i32 as f64)));
            cells.push((Cell::text(g.year.to_string()), n(g.year as f64)));
            cells.push((Cell::text(g.strength.to_string()), n(g.strength as f64)));
            let x = world.player(p);
            let club = match x.club {
                Some(c) => world.club(c).name.clone(),
                None => t.text("youth-graduates-no-club", None),
            };
            let own = x.club == Some(state.club);
            cells.push((Cell::Text(club.clone(), if own { GOLD } else { theme::TEXT }, own), Sort::Text(club)));
            cells.extend(player_table::standard_cells(world, t, p, &context, &[S::Strength, S::CareerGoals, S::Value, S::Rating]));
            player_table::Row { player: p, cells }
        })
        .collect();
    let height = ui.available_height() - 2.0;
    egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(6).show(ui, |ui| {
        ui.set_height(height);
        ui.set_width(ui.available_width());
        if rows.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.label(egui::RichText::new(t.text("youth-graduates-empty", None)).color(theme::MUTED)));
            return;
        }
        let out = player_table::Table { id: "youth-graduates", columns: &columns, sort: &mut state.graduates_sort, current: state.graduate_selected, selection: None, context_menu: None }.show(ui, t, files, rows);
        if let Some(p) = out.clicked {
            state.graduate_selected = Some(p);
        }
        if let Some(p) = out.opened {
            s.open_player = Some(p);
        }
    });
}

/// The selected junior's chart (not in the mod): his strength and his Rating day by day, with
/// the scout's range.
fn evolution(s: &CareerScreen, ui: &mut egui::Ui, t: &Translator, p: PlayerId, height: f32) {
    let world = &s.career.world;
    let key = player_key(world, p);
    let points: Vec<brasfoot_model::mods::ProgressPoint> = world.mods.academy.as_ref().and_then(|kids| kids.iter().find(|k| k.key == key)).map(|k| k.progress.clone()).unwrap_or_default();
    let report = academy::youth_report(world, &s.career.systems.config, p);
    let x = world.player(p);
    egui::Frame::new().fill(theme::CARD).corner_radius(6).inner_margin(8).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_height(height);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(220.0);
                ui.label(egui::RichText::new(&x.name).font(theme::bold(13.0)).color(Color32::WHITE));
                ui.label(egui::RichText::new(t.text("youth-evolution-now", Some(&args([("strength", x.strength.to_string()), ("rating", brasfoot_engine::tactics::best_value(world, p).to_string())])))).font(theme::regular(11.5)));
                if let Some(r) = report {
                    let label = t.text(report_short_key(r.label), None);
                    ui.label(egui::RichText::new(t.text("youth-evolution-potential", Some(&args([("low", r.low.to_string()), ("high", r.high.to_string()), ("label", label)])))).font(theme::regular(11.5)).color(report_color(r.label)));
                }
                if let (Some(first), Some(last)) = (points.first(), points.last()) {
                    let gain = last.strength - first.strength;
                    ui.label(egui::RichText::new(t.text("youth-evolution-gain", Some(&args([("gain", format!("{gain:+}")), ("count", points.len().to_string())])))).font(theme::regular(11.5)).color(theme::MUTED));
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for (color, key) in [(theme::ACCENT, "youth-evolution-strength"), (theme::GOOD, "youth-evolution-rating")] {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 3.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 1.0, color);
                        ui.label(egui::RichText::new(t.text(key, None)).font(theme::regular(11.0)).color(theme::MUTED));
                        ui.add_space(6.0);
                    }
                });
            });
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), (height - 4.0).max(0.0)), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 4.0, theme::PANEL);
            if points.len() < 2 {
                painter.text(rect.center(), egui::Align2::CENTER_CENTER, t.text("youth-evolution-empty", None), theme::regular(11.5), theme::MUTED);
                return;
            }
            let mut low = points.iter().map(|q| q.strength.min(q.rating)).min().unwrap_or(0);
            let mut high = points.iter().map(|q| q.strength.max(q.rating)).max().unwrap_or(100);
            if let Some(r) = report {
                low = low.min(r.low);
                high = high.max(r.high);
            }
            let (low, high) = ((low - 3).max(0) as f32, (high + 3).min(100) as f32);
            let inner = rect.shrink2(vec2(28.0, 8.0));
            let first_day = points[0].day as f32;
            let span = (points[points.len() - 1].day as f32 - first_day).max(1.0);
            let at = |day: i64, v: i32| egui::pos2(inner.left() + (day as f32 - first_day) / span * inner.width(), inner.bottom() - (v as f32 - low) / (high - low).max(1.0) * inner.height());
            // the scout's range
            if let Some(r) = report {
                let band = egui::Rect::from_x_y_ranges(inner.x_range(), at(0, r.high).y..=at(0, r.low).y);
                painter.rect_filled(band, 0.0, report_color(r.label).gamma_multiply(0.12));
            }
            for v in [low as i32 + 3, ((low + high) / 2.0) as i32, high as i32 - 3] {
                let y = at(points[0].day, v).y;
                painter.line_segment([egui::pos2(inner.left(), y), egui::pos2(inner.right(), y)], Stroke::new(0.5, theme::GRID));
                painter.text(egui::pos2(rect.left() + 4.0, y), egui::Align2::LEFT_CENTER, v.to_string(), theme::regular(10.0), theme::MUTED);
            }
            for (color, value) in [(theme::GOOD, (|q: &brasfoot_model::mods::ProgressPoint| q.rating) as fn(&brasfoot_model::mods::ProgressPoint) -> i32), (theme::ACCENT, |q: &brasfoot_model::mods::ProgressPoint| q.strength)] {
                let line: Vec<egui::Pos2> = points.iter().map(|q| at(q.day, value(q))).collect();
                painter.add(egui::Shape::line(line, Stroke::new(2.0, color)));
            }
        });
    });
}
