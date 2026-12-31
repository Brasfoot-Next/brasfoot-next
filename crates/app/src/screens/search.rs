//! The player search (`a.gx` with the filter panel `components.O`): filters on the left, the
//! players found on the right (`b.D`). Double click opens the player's club in Teams
//! (`best.S.a`), with the player picked. Not in the original: the boxes over the table, which
//! search at once, the value as a slider, and the buttons under the table.

use neofoot_i18n::{Translator, args};
use neofoot_model::countries;
use neofoot_model::ids::{ClubId, PlayerId};
use neofoot_model::player::{Role, attribute};
use neofoot_model::world::World;
use neofoot_simulation::player_search::PlayerFilter;
use eframe::egui::{self, Stroke};
use serde::{Deserialize, Serialize};

use crate::game_files::GameFiles;
use crate::glyphs;
use crate::screens::career::CareerScreen;
use crate::screens::menu;
use crate::screens::new_game::{collate, country_name};
use crate::screens::widgets;
use crate::{format, motion, theme};
use crate::screens::controls;

const STRENGTH: (i32, i32) = (1, 100);
/// `QC`: the age slider; its top shows "45+" and means up to 100 (`gx.nD`).
const AGE: (i32, i32) = (16, 45);
/// The attributes' sliders in the order of `components.O` mode 2, with their labels.
const ATTRIBUTES: [(usize, &str); 7] = [
    (attribute::GOALKEEPING, "player-search-label-goalkeeping"),
    (attribute::DEFENDING, "player-search-label-tackling"),
    (attribute::SPEED, "player-search-label-speed"),
    (attribute::FINISHING, "player-search-label-finishing"),
    (attribute::PLAYMAKING, "player-search-label-playmaking"),
    (attribute::TECHNIQUE, "player-search-label-technique"),
    (attribute::PASSING, "player-search-label-passing"),
];
/// The table's attribute columns (`b.D`, mode 2): Gol, Des, Arm, Fin, Vel, Tec, Pas.
const ATTRIBUTE_COLUMNS: [(usize, &str); 7] = [
    (attribute::GOALKEEPING, "squad-column-goalkeeping"),
    (attribute::DEFENDING, "squad-column-defending"),
    (attribute::PLAYMAKING, "squad-column-playmaking"),
    (attribute::FINISHING, "squad-column-finishing"),
    (attribute::SPEED, "squad-column-speed"),
    (attribute::TECHNIQUE, "squad-column-technique"),
    (attribute::PASSING, "squad-column-passing"),
];
const TRAITS: i32 = 14;
/// The places of the value's slider, from 0 to the dearest player's value.
const VALUE_STEPS: i32 = 200;
/// The row of buttons under the filters and under the table, with the space over it.
const BUTTONS: f32 = 44.0;

/// The controls of `components.O` and what the last search found. Not in the original: the
/// controls of the last search are kept on this computer (or browser) for the next career.
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct SearchState {
    name: String,
    position: Option<i32>,
    side: Option<i32>,
    strength: (i32, i32),
    age: (i32, i32),
    attributes: [(i32, i32); attribute::COUNT],
    overall: (i32, i32),
    /// Places of the value's slider ([`value_at`]).
    value: (i32, i32),
    /// The dearest player's value and the day it was looked up.
    #[serde(skip)]
    top_value: Option<(i64, i32)>,
    trait1: Option<i32>,
    trait2: Option<i32>,
    /// Not in the original: the role and a trait in either place.
    role: Option<Role>,
    any_trait: Option<i32>,
    nationality: Option<i32>,
    /// The country's id, as its place in the list changes from one career to another.
    playing_in: Option<i32>,
    star: bool,
    world_class: bool,
    for_sale: bool,
    for_loan: bool,
    /// The filters used less are shown.
    #[serde(skip)]
    more: bool,
    /// `uK`; `None` before the first search.
    #[serde(skip)]
    results: Option<Vec<PlayerId>>,
    #[serde(skip)]
    selected: Option<PlayerId>,
    /// The column the table is sorted by and whether it goes down.
    #[serde(skip, default = "by_overall")]
    sort: Option<(Column, bool)>,
}

impl Default for SearchState {
    fn default() -> Self {
        SearchState {
            name: String::new(),
            position: None,
            side: None,
            strength: STRENGTH,
            age: AGE,
            attributes: [STRENGTH; attribute::COUNT],
            overall: STRENGTH,
            value: (0, VALUE_STEPS),
            top_value: None,
            trait1: None,
            trait2: None,
            role: None,
            any_trait: None,
            nationality: None,
            playing_in: None,
            star: false,
            world_class: false,
            for_sale: false,
            for_loan: false,
            more: false,
            results: None,
            selected: None,
            sort: by_overall(),
        }
    }
}

fn by_overall() -> Option<(Column, bool)> {
    Some((Column::Overall, true))
}

#[cfg(not(target_arch = "wasm32"))]
fn kept_path() -> std::path::PathBuf {
    crate::game_files::data_dir().join("search.json")
}

#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "brasfoot-next-search";

/// Tests and screenshots: nothing remembered, nothing written.
fn keeps_nothing() -> bool {
    cfg!(test) || std::env::var_os("BF_SCREENSHOT").is_some()
}

impl SearchState {
    /// The screen with the last search made again in this career; empty before the first one.
    fn load(world: &World) -> Self {
        if keeps_nothing() {
            return SearchState::default();
        }
        #[cfg(not(target_arch = "wasm32"))]
        let text = std::fs::read_to_string(kept_path()).ok();
        #[cfg(target_arch = "wasm32")]
        let text = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(STORAGE_KEY).ok().flatten());
        let Some(mut state) = text.and_then(|t| SearchState::parse(&t)) else { return SearchState::default() };
        state.search(world);
        state
    }

    /// The file is the player's to edit: a value no control can show goes back to "any".
    fn parse(text: &str) -> Option<Self> {
        let mut s: SearchState = serde_json::from_str(text).ok()?;
        s.position = s.position.filter(|p| (0..5).contains(p));
        s.side = s.side.filter(|x| (0..2).contains(x));
        for x in [&mut s.trait1, &mut s.trait2, &mut s.any_trait] {
            *x = x.filter(|i| (0..TRAITS).contains(i));
        }
        s.nationality = s.nationality.filter(|n| countries::COUNTRIES.iter().any(|c| c.id == *n));
        let fix = |range: &mut (i32, i32), bounds: (i32, i32)| {
            if !(bounds.0 <= range.0 && range.0 <= range.1 && range.1 <= bounds.1) {
                *range = bounds;
            }
        };
        fix(&mut s.strength, STRENGTH);
        fix(&mut s.overall, STRENGTH);
        fix(&mut s.age, AGE);
        fix(&mut s.value, (0, VALUE_STEPS));
        for range in &mut s.attributes {
            fix(range, STRENGTH);
        }
        s.more = s.uses_more();
        Some(s)
    }

    fn keep(&self) {
        if keeps_nothing() {
            return;
        }
        let Ok(text) = serde_json::to_string(self) else { return };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = kept_path();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = std::fs::write(path, text) {
                log::warn!("the last search could not be kept: {e}");
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.set_item(STORAGE_KEY, &text);
        }
    }

    /// The screen with a search already made with no filter (the development shortcut
    /// `BF_TAB=search`).
    pub fn searched(world: &World) -> Self {
        let mut state = SearchState::default();
        state.search(world);
        state
    }

    /// `gx.rR()`: every control back to "any". Not in the original: the table follows, as it does
    /// the boxes over it.
    fn reset(&mut self, world: &World) {
        let searched = self.results.is_some();
        *self = SearchState { more: self.more, sort: self.sort, top_value: self.top_value, ..SearchState::default() };
        if searched {
            self.search(world);
            self.keep();
        }
    }

    /// The dearest player's value, looked up once a day.
    fn top_value(&mut self, world: &World) -> i32 {
        let today = world.today_millis();
        match self.top_value {
            Some((day, top)) if day == today => top,
            _ => {
                let top = world.game.players.iter().map(|&p| world.player(p).market_value).max().unwrap_or(0).max(1);
                self.top_value = Some((today, top));
                top
            }
        }
    }

    /// One of the filters under "Mais filtros" is on.
    fn uses_more(&self) -> bool {
        self.attributes.iter().any(|&a| a != STRENGTH) || self.trait1.is_some() || self.trait2.is_some() || self.any_trait.is_some()
    }

    /// `gx.nD()`: the filter the controls make.
    fn filter(&self, world: &World, top: i32) -> PlayerFilter {
        let mut f = PlayerFilter {
            name: self.name.clone(),
            position: self.position,
            side: self.side,
            trait1: self.trait1,
            trait2: self.trait2,
            role: self.role,
            any_trait: self.any_trait,
            nationality: self.nationality,
            playing_in: self.playing_in.and_then(|id| world.game.league_countries.iter().position(|&c| world.country(c).country == id)),
            star: self.star,
            world_class: self.world_class,
            for_loan: self.for_loan,
            for_sale: self.for_sale,
            ..PlayerFilter::default()
        };
        if world.game.individual_skills {
            for (i, &(lo, hi)) in self.attributes.iter().enumerate() {
                if lo > STRENGTH.0 || hi < STRENGTH.1 {
                    f.attributes[i] = Some((lo, hi));
                }
            }
            if self.overall != STRENGTH {
                f.overall = Some(self.overall);
            }
        } else if self.strength != STRENGTH {
            f.strength = Some(self.strength);
        }
        if self.age != AGE {
            f.age = Some((self.age.0, if self.age.1 == AGE.1 { 100 } else { self.age.1 }));
        }
        if self.value != (0, VALUE_STEPS) {
            f.value = Some((value_at(self.value.0, top), value_at(self.value.1, top)));
        }
        f
    }

    fn search(&mut self, world: &World) {
        let top = self.top_value(world);
        let mut found = self.filter(world, top).search(world);
        if let Some((column, down)) = self.sort {
            sort(world, &mut found, column, down);
        }
        self.selected = found.first().copied();
        self.results = Some(found);
    }
}

/// The value at a place of its slider: slow at first, as most players are worth little next to
/// the dearest one, and in round amounts.
fn value_at(step: i32, top: i32) -> i32 {
    if step >= VALUE_STEPS {
        return top;
    }
    let value = (top as f64 * (step as f64 / VALUE_STEPS as f64).powi(2)) as i32;
    let unit = match value {
        ..100_000 => 1_000,
        100_000..1_000_000 => 10_000,
        1_000_000..10_000_000 => 100_000,
        _ => 1_000_000,
    };
    value - value % unit
}

#[derive(Clone, Copy, PartialEq)]
enum Column {
    Position,
    Name,
    Club,
    Side,
    Strength,
    Attribute(usize),
    /// Not in `b.D`: the mod's Overall (`Motor.melhorValor`), as the squad shows it.
    Overall,
    Salary,
    Value,
    CareerGoals,
    Age,
}

pub fn window(s: &mut CareerScreen, state: &mut Option<SearchState>, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let state = state.get_or_insert_with(|| SearchState::load(&s.career.world));
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
    motion::dialog(ctx, "player-search", open, motion::DialogSize::Large, frame, |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::SEARCH), &t.text("player-search-title", None)) {
            *open = false;
        }
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(300.0);
                filters(s, state, ui, t, files);
            });
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                results(s, state, ui, t, files, open);
            });
        });
    });
}

fn combo<T: Copy + PartialEq>(ui: &mut egui::Ui, id: &str, t: &Translator, value: &mut Option<T>, items: &[(T, String)]) {
    let any = t.text("player-search-combo-any", None);
    let shown = value.and_then(|v| items.iter().find(|(x, _)| *x == v)).map(|(_, s)| s.clone()).unwrap_or(any.clone());
    egui::ComboBox::from_id_salt(id).width(ui.available_width() - 8.0).height(360.0).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(value, None, any);
        for (v, text) in items {
            ui.selectable_value(value, Some(*v), text);
        }
    });
}

fn range_label(t: &Translator, range: (i32, i32), top_plus: Option<i32>) -> String {
    let max = match top_plus {
        Some(top) if range.1 == top => t.text("player-search-age-max", Some(&args([("age", top)]))),
        _ => range.1.to_string(),
    };
    t.text("player-search-slider-range", Some(&args([("min", range.0.to_string()), ("max", max)])))
}

fn slider_row(ui: &mut egui::Ui, t: &Translator, label: &str, range: &mut (i32, i32), bounds: (i32, i32), top_plus: Option<i32>) {
    let shown = range_label(t, *range, top_plus);
    slider(ui, label, shown, range, bounds);
}

fn slider(ui: &mut egui::Ui, label: &str, shown: String, range: &mut (i32, i32), bounds: (i32, i32)) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).font(theme::bold(12.0)).color(theme::MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(shown).font(theme::regular(12.0)));
        });
    });
    widgets::range_slider(ui, range, bounds.0, bounds.1, ui.available_width() - 8.0);
}

fn filters(s: &mut CareerScreen, state: &mut SearchState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    let world = &s.career.world;
    let skills = world.game.individual_skills;
    let top = state.top_value(world);
    let mut run = false;
    let height = ui.available_height() - BUTTONS;
    egui::ScrollArea::vertical().id_salt("search-filters").max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        menu::field_label(ui, &t.text("player-search-label-name", None));
        let hint = t.text("player-search-name-hint", None);
        let edit = ui.add(egui::TextEdit::singleline(&mut state.name).hint_text(hint).desired_width(ui.available_width() - 8.0).margin(egui::vec2(8.0, 6.0)));
        run |= edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.add_space(6.0);
        ui.columns(2, |cols| {
            menu::field_label(&mut cols[0], &t.text("player-search-label-position", None));
            let positions: Vec<(i32, String)> = (0..5).map(|p| (p, widgets::position_name(t, p))).collect();
            combo(&mut cols[0], "search-position", t, &mut state.position, &positions);
            // the roles of the position picked, or all of them
            menu::field_label(&mut cols[1], &t.text("player-search-label-role", None));
            let roles: Vec<(Role, String)> = Role::ALL.iter().filter(|r| state.position.is_none_or(|p| r.position() == p)).map(|&r| (r, widgets::role_name(t, r))).collect();
            if state.role.is_some_and(|r| !roles.iter().any(|(x, _)| *x == r)) {
                state.role = None;
            }
            combo(&mut cols[1], "search-role", t, &mut state.role, &roles);
        });
        ui.add_space(6.0);
        ui.columns(2, |cols| {
            menu::field_label(&mut cols[0], &t.text("player-search-label-side", None));
            let sides: Vec<(i32, String)> = (0..2).map(|x| (x, t.text(&format!("side-{x}"), None))).collect();
            combo(&mut cols[0], "search-side", t, &mut state.side, &sides);
            menu::field_label(&mut cols[1], &t.text("player-search-label-nationality", None));
            let mut nations: Vec<(i32, String)> = countries::COUNTRIES.iter().map(|c| (c.id, country_name(t, c.id))).collect();
            nations.sort_by(|a, b| collate(&a.1).cmp(&collate(&b.1)));
            flag_combo(&mut cols[1], files, "search-nationality", t, &mut state.nationality, &nations);
        });
        ui.add_space(8.0);
        if skills {
            slider_row(ui, t, &t.text("player-search-label-overall", None), &mut state.overall, STRENGTH, None);
        } else {
            slider_row(ui, t, &t.text("player-search-label-strength", None), &mut state.strength, STRENGTH, None);
        }
        slider_row(ui, t, &t.text("player-search-label-age", None), &mut state.age, AGE, Some(AGE.1));
        let [min, max] = [state.value.0, state.value.1].map(|v| format::money_round(t, value_at(v, top) as i64));
        let shown = t.text("player-search-slider-range", Some(&args([("min", min), ("max", max)])));
        slider(ui, &t.text("player-search-label-value", None), shown, &mut state.value, (0, VALUE_STEPS));
        ui.add_space(6.0);
        menu::field_label(ui, &t.text("player-search-label-playing-in", None));
        let leagues: Vec<(i32, String)> = world.game.league_countries.iter().map(|&c| world.country(c).country).map(|id| (id, country_name(t, id))).collect();
        combo(ui, "search-playing-in", t, &mut state.playing_in, &leagues);
        ui.add_space(10.0);
        let more = t.text(if skills { "player-search-more" } else { "player-search-more-classic" }, None);
        if more_row(ui, &more, state.more, state.uses_more()).clicked() {
            state.more = !state.more;
        }
        if !state.more {
            return;
        }
        ui.add_space(6.0);
        if skills {
            for (index, key) in ATTRIBUTES {
                slider_row(ui, t, &t.text(key, None), &mut state.attributes[index], STRENGTH, None);
            }
            ui.add_space(6.0);
        }
        let traits: Vec<(i32, String)> = (0..TRAITS).map(|i| (i, t.text(&format!("trait-{i}"), None))).collect();
        ui.columns(2, |cols| {
            menu::field_label(&mut cols[0], &t.text("player-search-label-trait1", None));
            widgets::trait_combo(&mut cols[0], "search-trait1", t, "player-search-combo-any", &mut state.trait1, &traits);
            menu::field_label(&mut cols[1], &t.text("player-search-label-trait2", None));
            widgets::trait_combo(&mut cols[1], "search-trait2", t, "player-search-combo-any", &mut state.trait2, &traits);
        });
        ui.add_space(6.0);
        menu::field_label(ui, &t.text("player-search-label-any-trait", None));
        widgets::trait_combo(ui, "search-any-trait", t, "player-search-combo-any", &mut state.any_trait, &traits);
        ui.add_space(6.0);
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if controls::button(ui, &t.text("player-search-button-search", None), controls::Kind::Primary, true).clicked() {
            run = true;
        }
        ui.add_space(6.0);
        if controls::button(ui, &t.text("player-search-button-reset-filters", None), controls::Kind::Secondary, true).clicked() {
            state.reset(world);
        }
    });
    if run {
        state.search(world);
        state.keep();
    }
}

/// The row that shows or hides the filters used less; its text lights up while one is on.
fn more_row(ui: &mut egui::Ui, text: &str, open: bool, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width() - 8.0, 30.0), egui::Sense::click());
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, motion::mix(theme::CARD, theme::PANEL_HIGH, hover));
    painter.text(rect.left_center() + egui::vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, text, theme::bold(12.0), if on { theme::ACCENT } else { theme::TEXT });
    triangle(painter, rect.right_center() - egui::vec2(16.0, 0.0), 5.0, !open, theme::TEXT);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn triangle(painter: &egui::Painter, center: egui::Pos2, half: f32, down: bool, color: egui::Color32) {
    let y = if down { half * 0.7 } else { -half * 0.7 };
    // egui fills the points of a triangle clockwise
    let mut points = vec![center + egui::vec2(-half, -y), center + egui::vec2(half, -y), center + egui::vec2(0.0, y)];
    if !down {
        points.swap(0, 1);
    }
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

/// A combo of countries with their flags (`a.aJ`).
fn flag_combo(ui: &mut egui::Ui, files: &GameFiles, id: &str, t: &Translator, value: &mut Option<i32>, items: &[(i32, String)]) {
    let any = t.text("player-search-combo-any", None);
    let shown = value.and_then(|v| items.iter().find(|(x, _)| *x == v)).map(|(_, s)| s.clone()).unwrap_or(any.clone());
    egui::ComboBox::from_id_salt(id).width(ui.available_width() - 8.0).height(360.0).selected_text(shown).show_ui(ui, |ui| {
        widgets::fill_combo(ui);
        ui.selectable_value(value, None, any);
        for (v, text) in items {
            ui.horizontal(|ui| {
                widgets::flag(ui, files, *v, 16.0);
                ui.selectable_value(value, Some(*v), text);
            });
        }
    });
}

/// What the boxes over the table look for, with the icon the lists show it by.
#[derive(Clone, Copy)]
enum Mark {
    Star,
    WorldTop,
    ForSale,
    Loan,
}

fn paint_mark(ui: &egui::Ui, files: &GameFiles, rect: egui::Rect, mark: Mark) {
    match mark {
        Mark::Star => widgets::paint_star(ui, files, rect, true, false),
        Mark::WorldTop => widgets::paint_star(ui, files, rect, false, true),
        Mark::ForSale => widgets::paint_icon(ui.painter(), rect, glyphs::FOR_SALE, theme::GOOD),
        Mark::Loan => widgets::paint_icon(ui.painter(), rect, glyphs::LOANS, theme::ACCENT),
    }
}

/// The boxes over the table, from the right to the left. True when one changed.
fn boxes(ui: &mut egui::Ui, files: &GameFiles, t: &Translator, state: &mut SearchState) -> bool {
    let mut changed = false;
    let list = [
        (Mark::Loan, "player-search-check-loan", &mut state.for_loan),
        (Mark::ForSale, "player-search-check-for-sale", &mut state.for_sale),
        (Mark::WorldTop, "player-search-check-world-top", &mut state.world_class),
        (Mark::Star, "player-search-check-star", &mut state.star),
    ];
    ui.spacing_mut().item_spacing.x = 5.0;
    for (mark, key, value) in list {
        let label = ui.add(egui::Label::new(egui::RichText::new(t.text(key, None)).size(13.0)).selectable(false).sense(egui::Sense::click()));
        let (rect, icon) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
        paint_mark(ui, files, rect, mark);
        let check = menu::check(ui, *value, true);
        let all = label | icon | check;
        if all.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *value = !*value;
            changed = true;
        }
        ui.add_space(12.0);
    }
    changed
}

fn results(s: &mut CareerScreen, state: &mut SearchState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, open: &mut bool) {
    let world = &s.career.world;
    let skills = world.game.individual_skills;
    let count = state.results.as_ref().map_or(0, |r| r.len());
    let label = match (&state.results, count) {
        (None, _) => t.text("player-search-hint", None),
        (Some(_), 0) => t.text("player-search-result-none", None),
        (Some(_), n) => t.text("player-search-result-many", Some(&args([("count", n)]))),
    };
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).font(theme::regular(13.0)).color(theme::MUTED));
        let changed = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| boxes(ui, files, t, state)).inner;
        if changed {
            state.search(world);
            state.keep();
        }
    });
    ui.add_space(6.0);

    let mut columns: Vec<(Option<Column>, String, f32)> = vec![
        (Some(Column::Position), t.text("player-search-column-position", None), 26.0),
        (None, String::new(), 26.0),
        (Some(Column::Name), t.text("player-search-column-name", None), 0.0),
        (Some(Column::Club), t.text("player-search-column-club", None), 150.0),
        (Some(Column::Side), t.text("player-search-column-side", None), 24.0),
        (Some(Column::Age), t.text("player-search-column-age", None), 44.0),
        (Some(Column::Overall), t.text("squad-column-rating", None), 62.0),
    ];
    if skills {
        for (index, key) in ATTRIBUTE_COLUMNS {
            columns.push((Some(Column::Attribute(index)), t.text(key, None), 34.0));
        }
    } else {
        columns.push((Some(Column::Strength), t.text("player-search-column-strength", None), 30.0));
    }
    columns.extend([
        (Some(Column::Value), t.text("player-search-column-value", None), 58.0),
        (Some(Column::Salary), t.text("player-search-column-salary", None), 62.0),
        (None, t.text("player-search-column-traits", None), widgets::traits_column() + 4.0),
        (Some(Column::CareerGoals), t.text("player-search-column-cards-goals", None), 34.0),
        // for sale and for loan
        (None, String::new(), 40.0),
    ]);
    // the name takes what is left; on a narrow window the numbers, then the club, give up room first
    let room = ui.available_width() - 12.0;
    if room < 930.0 {
        for c in &mut columns {
            match c.0 {
                Some(Column::Attribute(_)) => c.2 = 30.0,
                Some(Column::Value | Column::Salary) => c.2 = 52.0,
                _ => {}
            }
        }
    }
    let fixed: f32 = columns.iter().map(|c| c.2).sum();
    let club_width = (150.0 - (fixed + 150.0 - room).max(0.0)).max(70.0);
    let name_width = (room - (fixed - 150.0 + club_width)).max(110.0);
    for c in &mut columns {
        match c.0 {
            Some(Column::Name) => c.2 = name_width,
            Some(Column::Club) => c.2 = club_width,
            _ => {}
        }
    }
    let total: f32 = columns.iter().map(|c| c.2).sum();

    // the header: a click sorts by that column, a second click turns the order around
    let (header, _) = ui.allocate_exact_size(egui::vec2(total, 26.0), egui::Sense::hover());
    ui.painter().rect_filled(header, 6.0, theme::HEADER);
    let mut x = header.left();
    for (column, title, w) in &columns {
        let cell = egui::Rect::from_min_size(egui::pos2(x, header.top()), egui::vec2(*w, header.height()));
        x += w;
        let left = matches!(column, Some(Column::Name | Column::Club));
        let Some(column) = *column else {
            ui.painter().text(cell.center(), egui::Align2::CENTER_CENTER, title, theme::bold(11.0), theme::MUTED);
            continue;
        };
        let response = ui.interact(cell, ui.make_persistent_id(("search-header", title.as_str())), egui::Sense::click());
        let active = state.sort.is_some_and(|(c, _)| c == column);
        let color = if active || response.hovered() { theme::TEXT } else { theme::MUTED };
        let (at, align) = if left { (cell.left_center() + egui::vec2(4.0, 0.0), egui::Align2::LEFT_CENTER) } else { (cell.center() - egui::vec2(if active { 5.0 } else { 0.0 }, 0.0), egui::Align2::CENTER_CENTER) };
        let text = ui.painter().text(at, align, title, theme::bold(11.0), color);
        if let Some((_, down)) = state.sort.filter(|_| active) {
            triangle(ui.painter(), text.right_center() + egui::vec2(7.0, 0.0), 4.0, down, color);
        }
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            let down = match state.sort {
                Some((c, down)) if c == column => !down,
                _ => !matches!(column, Column::Name | Column::Club | Column::Position | Column::Side),
            };
            state.sort = Some((column, down));
            if let Some(list) = &mut state.results {
                sort(world, list, column, down);
            }
        }
    }
    ui.add_space(2.0);

    let Some(list) = &state.results else { return };
    let mut opened = None;
    let mut buy_target = None;
    let mut loan_target = None;
    let mut offer_target = None;
    let mut history_target = None;
    let human_club = s.career.human_club();
    let ctx = ui.ctx().clone();
    ui.spacing_mut().item_spacing.y = 0.0;
    let moved = widgets::arrow_row(ui, list.len(), state.selected.and_then(|p| list.iter().position(|&x| x == p)));
    if let Some(i) = moved {
        state.selected = Some(list[i]);
    }
    let height = ui.available_height() - BUTTONS;
    egui::ScrollArea::vertical().id_salt("search-results").max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show_rows(ui, 24.0, list.len(), |ui, rows| {
        if let Some(i) = moved {
            widgets::scroll_to_row(ui, rows.start, i, 24.0);
        }
        for i in rows {
            let p = list[i];
            let pl = world.player(p);
            let (rect, response) = ui.allocate_exact_size(egui::vec2(total, 24.0), egui::Sense::click());
            if response.clicked() || response.secondary_clicked() {
                state.selected = Some(p);
            }
            if response.double_clicked() {
                opened = Some(p);
            }
            let can_offer = takes_offers(pl.club, human_club);
            response.context_menu(|ui| {
                if pl.listed_for_sale && ui.add_enabled(can_offer, egui::Button::new(t.text("teams-button-buy", None))).clicked() {
                    buy_target = Some(p);
                    ui.close();
                }
                if pl.listed_for_loan && ui.add_enabled(can_offer, egui::Button::new(t.text("teams-button-loan", None))).clicked() {
                    loan_target = Some(p);
                    ui.close();
                }
                if ui.add_enabled(can_offer, egui::Button::new(t.text("teams-button-offer", None))).clicked() {
                    offer_target = Some(p);
                    ui.close();
                }
                if ui.button(t.text("player-menu-history", None)).clicked() {
                    history_target = Some(p);
                    ui.close();
                }
            });
            let hover = motion::toward(&ctx, response.id, response.hovered(), motion::HOVER);
            let selected = state.selected == Some(p);
            let base = if i % 2 == 1 { theme::ROW_ALT } else { theme::PANEL };
            let fill = if selected { theme::SELECTION } else { motion::mix(base, theme::HOVER, hover) };
            let painter = ui.painter();
            painter.rect_filled(rect, 4.0, fill);
            let mut x = rect.left();
            let mut cells = columns.iter().map(|c| c.2);
            let mut next = || {
                let w = cells.next().unwrap_or(0.0);
                let cell = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, rect.height()));
                x += w;
                cell
            };
            let center = |cell: egui::Rect, text: String| {
                painter.text(cell.center(), egui::Align2::CENTER_CENTER, text, theme::regular(11.0), theme::TEXT);
            };
            let position_cell = next();
            center(position_cell, widgets::position_short(t, pl.position));
            let cell = next();
            if let Some(uri) = files.jar_image(&ctx, &format!("aflags/{}.png", pl.country)) {
                egui::Image::new(uri).paint_at(ui, egui::Rect::from_center_size(cell.center(), egui::vec2(16.0, 16.0)));
            }
            let cell = next();
            let mut name_x = cell.left() + 4.0;
            if pl.star || pl.world_class {
                widgets::paint_star(ui, files, egui::Rect::from_center_size(egui::pos2(name_x + 6.0, cell.center().y), egui::vec2(12.0, 12.0)), pl.star, pl.world_class);
                name_x += 16.0;
            }
            painter.with_clip_rect(cell.shrink2(egui::vec2(2.0, 0.0))).text(egui::pos2(name_x, cell.center().y), egui::Align2::LEFT_CENTER, &pl.name, theme::regular(12.0), theme::TEXT);
            let cell = next();
            let club = pl.club.map(|c| world.club(c).name.clone()).unwrap_or_default();
            painter.with_clip_rect(cell.shrink2(egui::vec2(2.0, 0.0))).text(egui::pos2(cell.left() + 4.0, cell.center().y), egui::Align2::LEFT_CENTER, club, theme::regular(11.0), theme::MUTED);
            center(next(), widgets::side_short(t, pl.side));
            center(next(), pl.age.to_string());
            let overall = neofoot_engine::tactics::best_value(world, p);
            let cell = next();
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, overall.to_string(), theme::bold(11.0), theme::rating_color(overall));
            if skills {
                for (index, _) in ATTRIBUTE_COLUMNS {
                    center(next(), pl.attributes[index].to_string());
                }
            } else {
                center(next(), pl.strength.to_string());
            }
            center(next(), format::compact_money(t, pl.market_value as i64));
            center(next(), format::compact_money(t, pl.salary as i64));
            widgets::paint_traits_cell(painter, t, next(), [pl.trait1, pl.trait2], theme::regular(11.0), theme::TEXT);
            center(next(), pl.career_goals.to_string());
            let cell = next();
            let marks: Vec<(Mark, &str)> = [(pl.listed_for_sale, Mark::ForSale, "player-status-for-sale"), (pl.listed_for_loan, Mark::Loan, "player-status-for-loan")]
                .into_iter()
                .filter_map(|(on, mark, key)| on.then_some((mark, key)))
                .collect();
            for (n, (mark, _)) in marks.iter().enumerate() {
                let x = cell.center().x + (n as f32 - (marks.len() as f32 - 1.0) / 2.0) * 18.0;
                paint_mark(ui, files, egui::Rect::from_center_size(egui::pos2(x, cell.center().y), egui::vec2(15.0, 15.0)), *mark);
            }
            // the role has no column of its own, and the marks have no title
            if let Some(pos) = response.hover_pos() {
                if position_cell.contains(pos) {
                    response.clone().on_hover_text(widgets::role_name(t, neofoot_engine::tactics::role_of(world, pl)));
                } else if cell.contains(pos) && !marks.is_empty() {
                    response.clone().on_hover_text(marks.iter().map(|(_, key)| t.text(key, None)).collect::<Vec<_>>().join("\n"));
                }
            }
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    });
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let picked = state.selected.filter(|p| list.contains(p));
        if controls::button(ui, &t.text("player-search-button-offer", None), controls::Kind::Primary, picked.is_some_and(|p| takes_offers(world.player(p).club, human_club))).clicked() {
            offer_target = picked;
        }
        if controls::button(ui, &t.text("player-search-button-club", None), controls::Kind::Secondary, picked.is_some_and(|p| world.player(p).club.is_some())).clicked() {
            opened = picked;
        }
        if controls::button(ui, &t.text("player-search-button-history", None), controls::Kind::Secondary, picked.is_some()).clicked() {
            history_target = picked;
        }
    });
    if let Some(p) = buy_target {
        s.offer_state = Some(super::offer::OfferState::new_buy_listed(&s.career.world, p));
        s.offer_open = true;
    }
    if let Some(p) = loan_target {
        s.offer_state = Some(super::offer::OfferState::new_loan(&s.career.world, p));
        s.offer_open = true;
    }
    if let Some(p) = offer_target {
        s.offer_state = Some(super::offer::OfferState::new(&s.career.world, p));
        s.offer_open = true;
    }
    if let Some(p) = history_target {
        s.open_player = Some(p);
    }
    // gx.rQ(): the player's club in Teams
    if let Some(p) = opened
        && let Some(club) = world.player(p).club
    {
        s.viewed_club = Some(club);
        s.teams_selected_player = Some(p);
        s.teams_open = true;
        *open = false;
    }
}

/// An offer goes from the player's club to another one: not to a player without a club, nor from
/// a coach without one.
fn takes_offers(club: Option<ClubId>, mine: Option<ClubId>) -> bool {
    club.zip(mine).is_some_and(|(club, mine)| club != mine)
}

/// The header's sorts (`b.D` is sortable by column; ties keep the list's order).
fn sort(world: &World, list: &mut [PlayerId], column: Column, down: bool) {
    if column == Column::Overall {
        // worked out once for each player
        list.sort_by_cached_key(|&p| neofoot_engine::tactics::best_value(world, p) * if down { -1 } else { 1 });
        return;
    }
    list.sort_by(|&a, &b| {
        let (x, y) = (world.player(a), world.player(b));
        let order = match column {
            Column::Position => x.position.cmp(&y.position),
            Column::Name => collate(&x.name).cmp(&collate(&y.name)),
            Column::Club => {
                let name = |c: Option<neofoot_model::ids::ClubId>| c.map(|c| collate(&world.club(c).name)).unwrap_or_default();
                name(x.club).cmp(&name(y.club))
            }
            Column::Side => x.side.cmp(&y.side),
            Column::Strength => x.strength.cmp(&y.strength),
            Column::Attribute(i) => x.attributes[i].cmp(&y.attributes[i]),
            Column::Overall => unreachable!("sorted above"),
            Column::Salary => x.salary.cmp(&y.salary),
            Column::Value => x.market_value.cmp(&y.market_value),
            Column::CareerGoals => x.career_goals.cmp(&y.career_goals),
            Column::Age => x.age.cmp(&y.age),
        };
        if down { order.reverse() } else { order }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_slider_goes_up_from_nothing_to_the_dearest_player() {
        let top = 120_345_678;
        let values: Vec<i32> = (0..=VALUE_STEPS).map(|v| value_at(v, top)).collect();
        assert_eq!((values[0], values[VALUE_STEPS as usize]), (0, top));
        assert!(values.is_sorted());
        // half of the way is a quarter of the value, in a round amount
        assert_eq!(values[VALUE_STEPS as usize / 2], 30_000_000);
        // a world where nobody is worth anything
        assert_eq!(value_at(VALUE_STEPS / 2, 1), 0);
    }

    #[test]
    fn an_offer_needs_a_club_on_each_side() {
        let (mine, other) = (Some(ClubId(1)), Some(ClubId(2)));
        assert!(takes_offers(other, mine));
        assert!(!takes_offers(mine, mine));
        // a player without a club, and a coach without one
        assert!(!takes_offers(None, mine));
        assert!(!takes_offers(other, None));
        assert!(!takes_offers(None, None));
    }

    #[test]
    fn the_last_search_comes_back_as_it_was_made() {
        let made = SearchState { name: "Jo".into(), position: Some(3), role: Some(Role::Midfielder), age: (18, 23), value: (10, 90), playing_in: Some(29), for_sale: true, trait1: Some(4), ..SearchState::default() };
        let text = serde_json::to_string(&made).expect("plain data");
        let back = SearchState::parse(&text).expect("what was written");
        assert_eq!(serde_json::to_string(&back).expect("plain data"), text);
        // sorted as a new screen is, with the filters used less in sight as one is on
        assert!(back.sort == by_overall() && back.more && back.results.is_none());
    }

    #[test]
    fn a_value_no_control_can_show_goes_back_to_any() {
        assert!(SearchState::parse("not json").is_none());
        let text = r#"{"position":9,"side":-1,"trait1":50,"nationality":-7,"age":[40,20],"overall":[0,500],"value":[5,900],"star":true}"#;
        let expected = SearchState { star: true, ..SearchState::default() };
        let back = SearchState::parse(text).expect("an older file");
        assert_eq!(serde_json::to_string(&back).expect("plain data"), serde_json::to_string(&expected).expect("plain data"));
    }
}
