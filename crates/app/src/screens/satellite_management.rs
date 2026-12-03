//! The management panels of a satellite of the human's club (not in the mod): its season goals,
//! its board (coach, wage cap, transfer budget), its brand (name, colours, crest) and the
//! automatic moves of players with the parent. Every action is `systems::satellite_management`'s.

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::{ClubId, CoachId};
use brasfoot_model::mods::{CrestDesign, SatelliteBoard, SatelliteGoal, SatelliteManagement, SatelliteRules};
use brasfoot_model::world::World;
use brasfoot_systems::satellite_management::{GoalProgress, ManagementError, Standing};
use eframe::egui::{self, Color32, vec2};

use crate::format;
use crate::game_files::GameFiles;
use crate::screens::controls;
use crate::screens::crest_art;
use crate::screens::editor::graphics::{format_hex_color, parse_hex_color};
use crate::screens::menu::check_row;
use crate::screens::modkit::{self, Cell, GOLD};
use crate::screens::new_game::country_name;
use crate::screens::widgets;
use crate::theme;

const GREEN: Color32 = Color32::from_rgb(90, 210, 130);
const RED: Color32 = Color32::from_rgb(235, 95, 95);

/// What the panels read, through the system, before drawing.
pub struct ManageView {
    pub management: SatelliteManagement,
    pub progress: Vec<GoalProgress>,
    pub suggested: Vec<SatelliteGoal>,
    pub editable: bool,
    pub standing: Option<Standing>,
    pub coaches: Vec<CoachId>,
    pub goal_bonus: i64,
}

/// A panel's action, run after drawing.
pub enum Manage {
    Rules(SatelliteRules),
    Goals(Vec<SatelliteGoal>),
    Board(Option<i64>, Option<i64>),
    Hire(CoachId),
    Sack,
    Rebrand { name: String, colour1: String, colour2: String, crest: Option<CrestDesign> },
}

/// The forms being edited, for one satellite.
#[derive(Default)]
pub struct Drafts {
    club: Option<ClubId>,
    goals: Option<Vec<SatelliteGoal>>,
    board: Option<SatelliteBoard>,
    brand: Option<(String, CrestDesign, bool)>,
    coach: Option<usize>,
}

impl Drafts {
    /// The forms start again from the saved values.
    pub fn reset(&mut self) {
        *self = Drafts::default();
    }
}

pub fn error_text(t: &Translator, e: &ManagementError) -> String {
    let key = match e {
        ManagementError::NotOwned => "satellites-manage-error-not-owned",
        ManagementError::GoalsLocked => "satellites-manage-error-goals-locked",
        ManagementError::InvalidGoals => "satellites-manage-error-invalid-goals",
        ManagementError::CoachUnavailable => "satellites-manage-error-coach",
        ManagementError::NoSuccessor => "satellites-manage-error-no-successor",
        ManagementError::NameEmpty => "satellites-manage-error-name-empty",
        ManagementError::NameTooLong => "satellites-manage-error-name-long",
        ManagementError::NameTaken => "satellites-manage-error-name-taken",
        ManagementError::InvalidColour => "satellites-manage-error-colour",
    };
    t.text(key, None)
}

/// The panel at `key` of the satellite.
pub fn panel(ui: &mut egui::Ui, key: &str, world: &World, files: &GameFiles, t: &Translator, sat: ClubId, owned: bool, view: &ManageView, drafts: &mut Drafts) -> Option<Manage> {
    if drafts.club != Some(sat) {
        drafts.reset();
        drafts.club = Some(sat);
    }
    match key {
        "satellites-sub-goals" => goals_panel(ui, world, t, view, drafts),
        "satellites-sub-board" => board_panel(ui, world, files, t, sat, view, drafts),
        "satellites-sub-brand" => brand_panel(ui, world, files, t, sat, view, drafts),
        "satellites-sub-rules" => rules_panel(ui, t, owned, view),
        _ => None,
    }
}

fn heading(ui: &mut egui::Ui, text: &str) {
    modkit::strong(ui, text, 13.0, GOLD);
    ui.add_space(4.0);
}

pub fn goal_text(t: &Translator, g: &SatelliteGoal) -> String {
    match *g {
        SatelliteGoal::Promotion => t.text("satellites-goal-promotion", None),
        SatelliteGoal::TopFinish { place } => t.text("satellites-goal-top", Some(&args([("place", place)]))),
        SatelliteGoal::RevealYoung { count } => t.text("satellites-goal-young", Some(&args([("count", count)]))),
        SatelliteGoal::Profit => t.text("satellites-goal-profit", None),
    }
}

pub fn progress_text(t: &Translator, p: &GoalProgress, standing: Option<Standing>) -> String {
    let clubs = standing.map_or(0, |s| s.clubs);
    match p.goal {
        SatelliteGoal::Promotion | SatelliteGoal::TopFinish { .. } if p.value < 1 => t.text("satellites-goal-now-no-table", None),
        SatelliteGoal::Promotion | SatelliteGoal::TopFinish { .. } => t.text("satellites-goal-now-place", Some(&args([("place", p.value), ("clubs", clubs as i64)]))),
        SatelliteGoal::RevealYoung { .. } => t.text("satellites-goal-now-young", Some(&args([("count", p.value)]))),
        SatelliteGoal::Profit => t.text("satellites-goal-now-profit", Some(&args([("amount", format::money(t, p.value))]))),
    }
}

fn goals_panel(ui: &mut egui::Ui, world: &World, t: &Translator, view: &ManageView, drafts: &mut Drafts) -> Option<Manage> {
    let m = &view.management;
    let mut action = None;
    let year = world.game.start_year + m.goals_season - 1;
    let clubs = view.standing.map_or(20, |s| s.clubs);
    let division = view.standing.map_or(1, |s| s.division);
    let draft = drafts.goals.get_or_insert_with(|| m.goals.clone());
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        heading(ui, &t.text("satellites-goals-title", Some(&args([("year", year)]))));
        let status = if view.editable { t.text("satellites-goals-open", None) } else { t.text("satellites-goals-locked", None) };
        modkit::text(ui, &status, 12.0, theme::MUTED);
        ui.add_space(6.0);
        // one row per kind of goal: on or off, its figure, how it goes
        let kinds = [SatelliteGoal::Promotion, SatelliteGoal::TopFinish { place: 0 }, SatelliteGoal::RevealYoung { count: 0 }, SatelliteGoal::Profit];
        for kind in kinds {
            let same = |g: &SatelliteGoal| std::mem::discriminant(g) == std::mem::discriminant(&kind);
            let at = draft.iter().position(|g| same(g));
            let allowed = view.editable && !(matches!(kind, SatelliteGoal::Promotion) && division <= 1);
            ui.horizontal(|ui| {
                let mut on = at.is_some();
                let label = match kind {
                    SatelliteGoal::Promotion => t.text("satellites-goal-kind-promotion", None),
                    SatelliteGoal::TopFinish { .. } => t.text("satellites-goal-kind-top", None),
                    SatelliteGoal::RevealYoung { .. } => t.text("satellites-goal-kind-young", None),
                    SatelliteGoal::Profit => t.text("satellites-goal-kind-profit", None),
                };
                ui.allocate_ui(vec2(190.0, 22.0), |ui| {
                    if check_row(ui, &mut on, &label, allowed) {
                        if on {
                            draft.push(match kind {
                                SatelliteGoal::TopFinish { .. } => SatelliteGoal::TopFinish { place: (clubs / 2).max(1) },
                                SatelliteGoal::RevealYoung { .. } => SatelliteGoal::RevealYoung { count: 2 },
                                k => k,
                            });
                        } else if let Some(i) = at {
                            draft.remove(i);
                        }
                    }
                });
                if let Some(i) = draft.iter().position(|g| same(g)) {
                    match &mut draft[i] {
                        SatelliteGoal::TopFinish { place } => {
                            let mut v = *place as i64;
                            if modkit::spinner(ui, &mut v, 1, clubs as i64, 1, view.editable) {
                                *place = v as i32;
                            }
                        }
                        SatelliteGoal::RevealYoung { count } => {
                            let mut v = *count as i64;
                            if modkit::spinner(ui, &mut v, 1, 10, 1, view.editable) {
                                *count = v as i32;
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(p) = view.progress.iter().find(|p| same(&p.goal)) {
                    let color = if p.on_track { GREEN } else { RED };
                    ui.label(egui::RichText::new(progress_text(t, p, view.standing)).font(theme::regular(12.0)).color(color));
                }
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let changed = *draft != m.goals;
            if controls::button(ui, &t.text("satellites-goals-save", None), controls::Kind::Primary, view.editable && changed).clicked() {
                action = Some(Manage::Goals(draft.clone()));
            }
            if controls::button(ui, &t.text("satellites-goals-suggest", None), controls::Kind::Secondary, view.editable).clicked() {
                *draft = view.suggested.clone();
            }
        });
        ui.add_space(10.0);
        modkit::text(ui, &t.text("satellites-goals-bonus", Some(&args([("amount", format::money(t, view.goal_bonus))]))), 12.0, theme::MUTED);
        modkit::text(ui, &t.text("satellites-goals-explain", None), 12.0, theme::MUTED);

        let ui = &mut cols[1];
        heading(ui, &t.text("satellites-morale-title", None));
        let morale = m.morale;
        let effect = (morale - 50) as f64 / 50.0 * 2.0;
        let color = if morale > 50 { GREEN } else if morale < 50 { RED } else { theme::TEXT };
        modkit::strong(ui, &t.text("satellites-morale-value", Some(&args([("morale", morale as i64)]))), 14.0, color);
        let effect = format::decimal(t, effect, 1);
        modkit::text(ui, &t.text("satellites-morale-effect", Some(&args([("effect", effect)]))), 12.0, theme::MUTED);
        let (rect, _) = ui.allocate_exact_size(vec2(260.0, 8.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4.0, theme::PANEL_HIGH);
        let mut fill = rect;
        fill.set_width(rect.width() * morale as f32 / 100.0);
        ui.painter().rect_filled(fill, 4.0, color);
        ui.add_space(6.0);
        let streak_color = if m.failed_seasons > 0 { RED } else { theme::MUTED };
        modkit::text(ui, &t.text("satellites-goals-streak", Some(&args([("count", m.failed_seasons as i64)]))), 12.0, streak_color);
        ui.add_space(10.0);
        heading(ui, &t.text("satellites-reviews-title", None));
        if m.reviews.is_empty() {
            modkit::text(ui, &t.text("satellites-reviews-empty", None), 12.0, theme::MUTED);
        }
        egui::ScrollArea::vertical().id_salt("satellites-reviews").max_height(ui.available_height() - 10.0).show(ui, |ui| {
            for r in m.reviews.iter().rev() {
                let met = r.goals.iter().filter(|g| g.1).count();
                let line = t.text("satellites-review-line", Some(&args([("year", r.year.to_string()), ("met", met.to_string()), ("total", r.goals.len().to_string()), ("bonus", format::money(t, r.bonus))])));
                modkit::strong(ui, &line, 12.0, theme::TEXT);
                for (g, ok) in &r.goals {
                    let mark = if *ok { "✔" } else { "✘" };
                    ui.label(egui::RichText::new(format!("   {mark} {}", goal_text(t, g))).font(theme::regular(12.0)).color(if *ok { GREEN } else { RED }));
                }
                if r.coach_sacked {
                    modkit::text(ui, &t.text("satellites-review-sacked", None), 12.0, RED);
                }
                ui.add_space(4.0);
            }
        });
    });
    action
}

fn board_panel(ui: &mut egui::Ui, world: &World, files: &GameFiles, t: &Translator, sat: ClubId, view: &ManageView, drafts: &mut Drafts) -> Option<Manage> {
    let m = &view.management;
    let mut action = None;
    let height = ui.available_height();
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        heading(ui, &t.text("satellites-board-coach", None));
        match world.club(sat).coach {
            Some(c) => {
                let coach = world.coach(c);
                let line = t.text(
                    "satellites-board-coach-line",
                    Some(&args([("coach", coach.name.clone()), ("country", country_name(t, coach.country)), ("reputation", coach.reputation.to_string()), ("titles", coach.titles.to_string())])),
                );
                modkit::strong(ui, &line, 13.0, theme::TEXT);
            }
            None => modkit::text(ui, &t.text("satellites-board-no-coach", None), 12.0, theme::MUTED),
        }
        ui.add_space(4.0);
        if controls::button(ui, &t.text("satellites-board-sack", None), controls::Kind::Secondary, world.club(sat).coach.is_some()).clicked() {
            action = Some(Manage::Sack);
        }
        ui.add_space(10.0);
        heading(ui, &t.text("satellites-board-free-coaches", Some(&args([("count", view.coaches.len() as i64)]))));
        let columns = modkit::columns(t, &[("satellites-column-coach", 190.0), ("satellites-column-country", 120.0), ("satellites-column-reputation", 80.0), ("satellites-column-titles", 60.0)]);
        let rows: Vec<Vec<Cell>> = view
            .coaches
            .iter()
            .map(|&c| {
                let x = world.coach(c);
                vec![Cell::flagged(&x.name, x.country), Cell::from(country_name(t, x.country)), Cell::from(x.reputation), Cell::from(x.titles)]
            })
            .collect();
        modkit::select_table(ui, files, "satellites-free-coaches", &columns, &rows, &mut drafts.coach, (height - 150.0).max(120.0));
        let pick = drafts.coach.and_then(|i| view.coaches.get(i).copied());
        if controls::button(ui, &t.text("satellites-board-hire", None), controls::Kind::Primary, pick.is_some()).clicked()
            && let Some(c) = pick
        {
            action = Some(Manage::Hire(c));
            drafts.coach = None;
        }

        let ui = &mut cols[1];
        heading(ui, &t.text("satellites-board-money", None));
        let board = drafts.board.get_or_insert(m.board);
        let mut capped = board.wage_cap.is_some();
        let mut cap = board.wage_cap.unwrap_or(100_000);
        if check_row(ui, &mut capped, &t.text("satellites-board-wage-cap", None), true) {
            board.wage_cap = capped.then_some(cap);
        }
        if capped && modkit::spinner(ui, &mut cap, 0, 10_000_000, 5_000, true) {
            board.wage_cap = Some(cap);
        }
        if let Some(cap) = board.wage_cap {
            modkit::text(ui, &t.text("satellites-board-wage-cap-value", Some(&args([("amount", format::money(t, cap))]))), 12.0, theme::MUTED);
        }
        ui.add_space(8.0);
        let mut limited = board.transfer_budget.is_some();
        let mut budget = board.transfer_budget.unwrap_or(10_000_000);
        if check_row(ui, &mut limited, &t.text("satellites-board-budget", None), true) {
            board.transfer_budget = limited.then_some(budget);
        }
        if limited && modkit::spinner(ui, &mut budget, 0, 2_000_000_000, 1_000_000, true) {
            board.transfer_budget = Some(budget);
        }
        if let Some(b) = board.transfer_budget {
            modkit::text(ui, &t.text("satellites-board-budget-value", Some(&args([("amount", format::money(t, b))]))), 12.0, theme::MUTED);
        }
        modkit::text(ui, &t.text("satellites-board-spent", Some(&args([("amount", format::money(t, m.board.spent))]))), 12.0, theme::MUTED);
        ui.add_space(8.0);
        let changed = board.wage_cap != m.board.wage_cap || board.transfer_budget != m.board.transfer_budget;
        if controls::button(ui, &t.text("satellites-board-save", None), controls::Kind::Primary, changed).clicked() {
            action = Some(Manage::Board(board.wage_cap, board.transfer_budget));
        }
        ui.add_space(8.0);
        modkit::text(ui, &t.text("satellites-board-explain", None), 12.0, theme::MUTED);
    });
    action
}

fn colour_field(ui: &mut egui::Ui, hex: &mut String) {
    ui.horizontal(|ui| {
        let mut rgba = parse_hex_color(hex).unwrap_or(Color32::WHITE).to_array();
        if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
            *hex = format_hex_color(Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], 255));
        }
        ui.add(egui::TextEdit::singleline(hex).desired_width(76.0));
    });
}

/// A row of crest thumbnails, one per value of a part; returns the one clicked.
fn part_row(ui: &mut egui::Ui, design: &CrestDesign, name: &str, count: u8, current: u8, size: f32, set: impl Fn(&mut CrestDesign, u8)) -> Option<u8> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for v in 0..count {
            let mut d = design.clone();
            set(&mut d, v);
            let (rect, response) = ui.allocate_exact_size(vec2(size + 10.0, size + 10.0), egui::Sense::click());
            let selected = v == current;
            let fill = if selected { theme::PANEL_HIGH } else if response.hovered() { theme::PANEL } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(rect, 6.0, fill);
            if selected {
                ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.5, GOLD), egui::StrokeKind::Inside);
            }
            crest_art::paint(ui, rect.shrink(5.0), &d, name);
            if response.clicked() {
                picked = Some(v);
            }
        }
    });
    picked
}

fn brand_panel(ui: &mut egui::Ui, world: &World, files: &GameFiles, t: &Translator, sat: ClubId, view: &ManageView, drafts: &mut Drafts) -> Option<Manage> {
    let club = world.club(sat);
    let mut action = None;
    let saved = view.management.crest_design.clone();
    let (name, design, custom) = drafts.brand.get_or_insert_with(|| {
        let d = saved.clone().unwrap_or_else(|| crest_art::starting_design(&club.name, &club.color1, &club.color2));
        (club.name.clone(), d, saved.is_some())
    });
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        egui::ScrollArea::vertical().id_salt("satellite-brand-editor").show(ui, |ui| {
            heading(ui, &t.text("satellites-brand-title", None));
            menu_label(ui, &t.text("satellites-brand-name", None));
            ui.add(egui::TextEdit::singleline(name).desired_width(300.0).char_limit(30));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for (i, key) in ["satellites-brand-colour1", "satellites-brand-colour2", "satellites-brand-colour3"].into_iter().enumerate() {
                    ui.vertical(|ui| {
                        menu_label(ui, &t.text(key, None));
                        colour_field(ui, &mut design.colours[i]);
                    });
                    ui.add_space(6.0);
                }
            });
            menu_label(ui, &t.text("satellites-brand-palettes", None));
            ui.horizontal_wrapped(|ui| {
                for palette in crest_art::PALETTES {
                    let (rect, response) = ui.allocate_exact_size(vec2(42.0, 18.0), egui::Sense::click());
                    let w = rect.width() / 3.0;
                    for (i, c) in palette.iter().enumerate() {
                        let part = egui::Rect::from_min_size(rect.min + vec2(w * i as f32, 0.0), vec2(w, rect.height()));
                        ui.painter().rect_filled(part, 0.0, parse_hex_color(c).unwrap_or(Color32::GRAY));
                    }
                    let edge = if response.hovered() { GOLD } else { theme::MUTED };
                    ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0, edge), egui::StrokeKind::Outside);
                    if response.clicked() {
                        design.colours = palette.map(str::to_owned);
                        *custom = true;
                    }
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.radio(*custom, t.text("satellites-brand-custom", None)).clicked() {
                    *custom = true;
                }
                if ui.radio(!*custom, t.text("satellites-brand-crest-original", None)).clicked() {
                    *custom = false;
                }
            });
            if *custom {
                ui.add_space(6.0);
                menu_label(ui, &t.text("satellites-brand-shape", None));
                if let Some(v) = part_row(ui, design, name, crest_art::SHAPES, design.shape, 36.0, |d, v| d.shape = v) {
                    design.shape = v;
                }
                menu_label(ui, &t.text("satellites-brand-pattern", None));
                if let Some(v) = part_row(ui, design, name, crest_art::PATTERNS, design.pattern, 36.0, |d, v| d.pattern = v) {
                    design.pattern = v;
                }
                menu_label(ui, &t.text("satellites-brand-emblem", None));
                if let Some(v) = part_row(ui, design, name, crest_art::EMBLEMS, design.emblem, 36.0, |d, v| d.emblem = v) {
                    design.emblem = v;
                }
                menu_label(ui, &t.text("satellites-brand-letters", None));
                ui.horizontal(|ui| {
                    let mut text = design.text.clone();
                    if ui.add(egui::TextEdit::singleline(&mut text).desired_width(70.0).char_limit(4)).changed() {
                        design.text = text.to_uppercase();
                    }
                    for (style, key) in ["satellites-brand-letters-none", "satellites-brand-letters-centre", "satellites-brand-letters-band", "satellites-brand-letters-ring"].into_iter().enumerate() {
                        if ui.selectable_label(design.text_style == style as u8, t.text(key, None)).clicked() {
                            design.text_style = style as u8;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    menu_label(ui, &t.text("satellites-brand-stars", None));
                    for n in 0..=5u8 {
                        if ui.selectable_label(design.stars == n, n.to_string()).clicked() {
                            design.stars = n;
                        }
                    }
                    ui.add_space(16.0);
                    if controls::button(ui, &t.text("satellites-brand-shuffle", None), controls::Kind::Secondary, true).clicked() {
                        let seed = ui.ctx().input(|i| (i.time * 1000.0) as u64);
                        *design = crest_art::shuffled(design, seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
                    }
                });
            }
        });

        let ui = &mut cols[1];
        heading(ui, &t.text("satellites-brand-preview", None));
        let card = egui::Frame::new().fill(theme::PANEL).corner_radius(10.0).inner_margin(18.0);
        card.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(230.0, 230.0), egui::Sense::hover());
                if *custom {
                    crest_art::paint(ui, rect, design, name);
                } else {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    widgets::crest_original(&mut child, files, world, sat, 230.0);
                }
                ui.add_space(8.0);
                modkit::strong(ui, name, 20.0, theme::TEXT);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let swatches = if *custom { 3 } else { 2 };
                    ui.add_space((ui.available_width() - swatches as f32 * 34.0) / 2.0);
                    for c in &design.colours[..swatches] {
                        let (rect, _) = ui.allocate_exact_size(vec2(28.0, 14.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 3.0, parse_hex_color(c).unwrap_or(Color32::GRAY));
                    }
                });
                if *custom {
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - (96.0 + 52.0 + 34.0 + 20.0 + 3.0 * 14.0)) / 2.0);
                        ui.spacing_mut().item_spacing.x = 14.0;
                        for s in [96.0, 52.0, 34.0, 20.0] {
                            let (rect, _) = ui.allocate_exact_size(vec2(s, 96.0), egui::Sense::hover());
                            crest_art::paint(ui, egui::Rect::from_center_size(rect.center(), vec2(s, s)), design, name);
                        }
                    });
                }
            });
        });
        ui.add_space(8.0);
        modkit::text(ui, &t.text("satellites-brand-explain", None), 12.0, theme::MUTED);
        ui.add_space(10.0);
        let crest = custom.then(|| design.clone());
        let changed = name.trim() != club.name || design.colours[0] != club.color1 || design.colours[1] != club.color2 || crest != view.management.crest_design;
        if controls::button(ui, &t.text("satellites-brand-apply", None), controls::Kind::Primary, changed).clicked() {
            action = Some(Manage::Rebrand { name: name.trim().to_owned(), colour1: design.colours[0].clone(), colour2: design.colours[1].clone(), crest });
        }
    });
    action
}

fn menu_label(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(theme::regular(12.0)).color(theme::MUTED));
}

fn rules_panel(ui: &mut egui::Ui, t: &Translator, owned: bool, view: &ManageView) -> Option<Manage> {
    let mut rules = view.management.rules;
    let mut changed = false;
    heading(ui, &t.text("satellites-rules-title", None));
    modkit::text(ui, &t.text("satellites-rules-explain", None), 12.0, theme::MUTED);
    ui.add_space(8.0);
    let entries: [(&mut bool, &str, bool); 4] = [
        (&mut rules.idle_young_down, "satellites-rule-idle-young", true),
        (&mut rules.unused_loan_back, "satellites-rule-unused-loan", true),
        (&mut rules.standout_up, "satellites-rule-standout", owned),
        (&mut rules.squad_excess_down, "satellites-rule-excess", true),
    ];
    for (value, key, enabled) in entries {
        if check_row(ui, value, &t.text(key, None), enabled) {
            changed = true;
        }
        let description = if enabled { t.text(&format!("{key}-description"), None) } else { t.text("satellites-rule-owned-only", None) };
        ui.horizontal(|ui| {
            ui.add_space(26.0);
            modkit::text(ui, &description, 12.0, theme::MUTED);
        });
        ui.add_space(6.0);
    }
    changed.then_some(Manage::Rules(rules))
}
