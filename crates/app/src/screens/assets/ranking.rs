//! Tab 4 of the stadium's window: the ranking of stadiums and structures. The classic layout has
//! the original's table. Not in the original: in the modern one each club has its crest and its
//! stadium's picture, the capacity is a bar, the levels are steps, a click on a column's title
//! sorts by it and the player's own club stays in sight under the list.

use std::cmp::Ordering;

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::ClubId;
use neofoot_model::mods::ClubAssets;
use neofoot_model::world::World;
use neofoot_systems::economy::is_national_team;
use eframe::egui::{self, Align2, Rect, pos2, vec2};

use super::stadium_tab::{bar, line, place};
use crate::game_files::GameFiles;
use crate::layout::{self, Layout};
use crate::screens::career::CareerScreen;
use crate::screens::modkit::{self, Cell, GOLD};
use crate::screens::new_game::collate;
use crate::screens::{controls, crest_volume, search, widgets};
use crate::{format, theme};

const ROW: f32 = 24.0;
const HEADER: f32 = 26.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Column {
    Rank,
    Club,
    Reputation,
    Cash,
    Stadium,
    Capacity,
    Arena,
    TrainingCentre,
    Academy,
    Marketing,
    Total,
}

impl Column {
    fn title(self) -> &'static str {
        match self {
            Column::Rank => "assets-ranking-column-rank",
            Column::Club => "assets-ranking-column-club",
            Column::Reputation => "assets-ranking-column-reputation",
            Column::Cash => "assets-ranking-column-cash",
            Column::Stadium => "assets-ranking-column-stadium",
            Column::Capacity => "assets-ranking-column-capacity",
            Column::Arena => "assets-ranking-column-arena",
            Column::TrainingCentre => "assets-ranking-column-training-centre",
            Column::Academy => "assets-ranking-column-academy",
            Column::Marketing => "assets-ranking-column-marketing",
            Column::Total => "assets-ranking-column-total",
        }
    }
}

const CLASSIC: [(Column, f32); 11] = [
    (Column::Rank, 36.0),
    (Column::Club, 165.0),
    (Column::Reputation, 42.0),
    (Column::Cash, 95.0),
    (Column::Stadium, 195.0),
    (Column::Capacity, 95.0),
    (Column::Arena, 62.0),
    (Column::TrainingCentre, 62.0),
    (Column::Academy, 70.0),
    (Column::Marketing, 74.0),
    (Column::Total, 62.0),
];

const MODERN: [(Column, f32); 10] = [
    (Column::Rank, 40.0),
    (Column::Club, 186.0),
    (Column::Stadium, 226.0),
    (Column::Capacity, 146.0),
    (Column::Arena, 72.0),
    (Column::TrainingCentre, 72.0),
    (Column::Academy, 78.0),
    (Column::Marketing, 80.0),
    (Column::Total, 58.0),
    (Column::Cash, 78.0),
];

/// The original's three orders.
const SORTS: [(Column, &str); 3] = [
    (Column::Capacity, "assets-ranking-sort-capacity"),
    (Column::Total, "assets-ranking-sort-infra"),
    (Column::Cash, "assets-ranking-sort-cash"),
];

struct Row {
    club: ClubId,
    name: String,
    stadium: String,
    reputation: i32,
    data: ClubAssets,
    estimate: i64,
    capacity: i32,
}

impl Row {
    fn total(&self) -> i32 {
        self.data.arena + self.data.training_centre + self.data.academy + self.data.marketing
    }

    fn value(&self, column: Column) -> i64 {
        match column {
            Column::Cash => self.estimate,
            Column::Capacity => self.capacity as i64,
            Column::Reputation => self.reputation as i64,
            Column::Arena => self.data.arena as i64,
            Column::TrainingCentre => self.data.training_centre as i64,
            Column::Academy => self.data.academy as i64,
            Column::Marketing => self.data.marketing as i64,
            Column::Total => self.total() as i64,
            Column::Rank | Column::Club | Column::Stadium => 0,
        }
    }
}

pub(super) struct State {
    scope: usize,
    /// The column it is sorted by and whether it goes down.
    sort: (Column, bool),
    /// The list of the scope, already sorted, while the tab is open.
    rows: Option<Vec<Row>>,
}

impl Default for State {
    fn default() -> Self {
        State { scope: 0, sort: (Column::Capacity, true), rows: None }
    }
}

impl State {
    /// The list is made again the next time it is shown.
    pub(super) fn forget(&mut self) {
        self.rows = None;
    }

    fn set_scope(&mut self, scope: usize) {
        self.scope = scope;
        self.rows = None;
    }

    fn set_sort(&mut self, column: Column, down: bool) {
        self.sort = (column, down);
        if let Some(rows) = &mut self.rows {
            sort(rows, column, down);
        }
    }
}

/// Equal clubs come by capacity, then by the sum of the levels, whatever the order's direction.
fn sort(rows: &mut [Row], column: Column, down: bool) {
    let ties = |a: &Row, b: &Row| b.capacity.cmp(&a.capacity).then(b.total().cmp(&a.total()));
    let turned = |o: Ordering| if down { o.reverse() } else { o };
    match column {
        Column::Club => rows.sort_by_cached_key(|r| collate(&r.name)),
        Column::Stadium => rows.sort_by_cached_key(|r| collate(&r.stadium)),
        _ => rows.sort_by(|a, b| turned(a.value(column).cmp(&b.value(column))).then_with(|| ties(a, b))),
    }
    if down && matches!(column, Column::Club | Column::Stadium) {
        rows.reverse();
    }
}

fn collect(s: &mut CareerScreen, scope: usize, club: ClubId) -> Vec<Row> {
    let career = &mut s.career;
    let me = career.world.club(club).country;
    let clubs: Vec<ClubId> = career
        .world
        .game
        .clubs
        .iter()
        .copied()
        .filter(|&c| !is_national_team(&career.world, c) && career.world.club(c).stadium.is_some())
        .filter(|&c| match scope {
            0 => career.world.club(c).country == me,
            1 => career.world.club(c).reputation >= 3 || c == club,
            _ => true,
        })
        .collect();
    // Patrimonio.dados and Economia.estimativa for each, through the systems
    clubs
        .into_iter()
        .map(|c| {
            let (data, estimate) = career.systems.with(&mut career.world, &mut career.runtime, |m| (m.assets_data(c), m.estimate(c)));
            let x = career.world.club(c);
            let stadium = x.stadium.map(|st| career.world.stadium(st));
            Row {
                club: c,
                name: x.name.clone(),
                stadium: stadium.map(|st| st.name.clone()).unwrap_or_default(),
                reputation: x.reputation,
                data,
                estimate,
                capacity: stadium.map_or(0, |st| st.capacity.iter().sum()),
            }
        })
        .collect()
}

pub(super) fn show(ui: &mut egui::Ui, s: &mut CareerScreen, state: &mut State, club: ClubId, t: &Translator, files: &GameFiles) {
    let modern = layout::current() == Layout::Modern;
    if modern {
        modern_filters(ui, state, t);
    } else {
        classic_filters(ui, state, t);
    }
    ui.add_space(8.0);
    if state.rows.is_none() {
        let mut rows = collect(s, state.scope, club);
        sort(&mut rows, state.sort.0, state.sort.1);
        state.rows = Some(rows);
    }
    if modern {
        modern_table(ui, &s.career.world, state, club, t, files);
    } else {
        classic_table(ui, state.rows.as_deref().unwrap_or_default(), club, t, files);
    }
}

fn sort_combo(ui: &mut egui::Ui, state: &mut State, t: &Translator) {
    let current = SORTS.iter().find(|(c, _)| *c == state.sort.0).map_or(state.sort.0.title(), |(_, key)| key);
    let mut picked = None;
    egui::ComboBox::from_id_salt("assets-sort").width(240.0).selected_text(t.text(current, None)).show_ui(ui, |ui| {
        for (column, key) in SORTS {
            if ui.selectable_label(state.sort.0 == column, t.text(key, None)).clicked() {
                picked = Some(column);
            }
        }
    });
    if let Some(column) = picked {
        state.set_sort(column, true);
    }
}

fn classic_filters(ui: &mut egui::Ui, state: &mut State, t: &Translator) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t.text("assets-ranking-filter", None)).font(theme::bold(12.0)));
        let scopes = ["assets-ranking-scope-country", "assets-ranking-scope-world", "assets-ranking-scope-all"];
        let mut scope = state.scope;
        egui::ComboBox::from_id_salt("assets-scope").width(220.0).selected_text(t.text(scopes[scope], None)).show_ui(ui, |ui| {
            for (i, k) in scopes.iter().enumerate() {
                ui.selectable_value(&mut scope, i, t.text(k, None));
            }
        });
        if scope != state.scope {
            state.set_scope(scope);
        }
        ui.add_space(12.0);
        ui.label(egui::RichText::new(t.text("assets-ranking-sort", None)).font(theme::bold(12.0)));
        sort_combo(ui, state, t);
    });
}

fn modern_filters(ui: &mut egui::Ui, state: &mut State, t: &Translator) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), egui::Sense::hover());
    ui.scope_builder(egui::UiBuilder::new().max_rect(row), |ui| {
        let scopes = ["assets-ranking-scope-country", "assets-ranking-scope-world-short", "assets-ranking-scope-all"].map(|k| t.text(k, None));
        if let Some(scope) = controls::tabs(ui, &scopes, state.scope) {
            state.set_scope(scope);
        }
    });
    // as high as the combo, which would stay at the top of a higher row
    let row = Rect::from_center_size(row.center(), vec2(row.width(), ui.spacing().interact_size.y));
    place(ui, row, true, |ui| {
        sort_combo(ui, state, t);
        ui.label(egui::RichText::new(t.text("assets-ranking-sort", None)).font(theme::bold(12.0)));
    });
}

fn classic_table(ui: &mut egui::Ui, rows: &[Row], club: ClubId, t: &Translator, files: &GameFiles) {
    let level = |n: i32| Cell::from(t.text("assets-ranking-level", Some(&args([("level", n)]))));
    let cells: Vec<Vec<Cell>> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let name = if r.club == club { Cell::colored(t.text("assets-ranking-mine", Some(&args([("club", r.name.clone())]))), GOLD) } else { Cell::from(&r.name) };
            vec![
                Cell::from(i + 1),
                name,
                Cell::from(r.reputation),
                Cell::from(format::approximate(t, r.estimate)),
                Cell::from(r.stadium.clone()),
                Cell::from(format::thousands(t, r.capacity as i64)),
                level(r.data.arena),
                level(r.data.training_centre),
                level(r.data.academy),
                level(r.data.marketing),
                Cell::from(t.text("assets-ranking-total", Some(&args([("sum", r.total())])))),
            ]
        })
        .collect();
    modkit::table(ui, files, "assets-ranking", &modkit::columns(t, &CLASSIC.map(|(c, w)| (c.title(), w))), &cells, false);
}

/// What every row of the modern table needs.
struct Table<'a> {
    world: &'a World,
    files: &'a GameFiles,
    t: &'a Translator,
    club: ClubId,
    /// The bars' full length.
    largest: i32,
    widths: [f32; MODERN.len()],
}

fn modern_table(ui: &mut egui::Ui, world: &World, state: &mut State, club: ClubId, t: &Translator, files: &GameFiles) {
    let width = ui.available_width();
    let scale = width / MODERN.iter().map(|c| c.1).sum::<f32>();
    let widths = MODERN.map(|c| c.1 * scale);
    if let Some((column, down)) = header(ui, width, &widths, state.sort, t) {
        state.set_sort(column, down);
    }
    let rows = state.rows.as_deref().unwrap_or_default();
    let table = Table { world, files, t, club, largest: rows.iter().map(|r| r.capacity).max().unwrap_or(0).max(1), widths };
    let mine = rows.iter().position(|r| r.club == club);
    ui.add_space(2.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    let below = if mine.is_some() { ROW + 6.0 } else { 0.0 };
    let height = (ui.available_height() - below).max(ROW);
    // another list or another order starts from its top
    let id = ("assets-ranking-modern", state.scope, state.sort.0.title(), state.sort.1);
    egui::ScrollArea::vertical().id_salt(id).max_height(height).auto_shrink([false, false]).show_rows(ui, ROW, rows.len(), |ui, range| {
        for i in range {
            let (rect, response) = ui.allocate_exact_size(vec2(width, ROW), egui::Sense::hover());
            table.row(ui, rect, i, &rows[i], response.hovered());
        }
    });
    if let Some(i) = mine {
        ui.add_space(6.0);
        let (rect, _) = ui.allocate_exact_size(vec2(width, ROW), egui::Sense::hover());
        table.row(ui, rect, i, &rows[i], false);
    }
}

/// The titles: a click sorts by the column, a second click turns the order around. The order
/// asked for, if any.
fn header(ui: &mut egui::Ui, width: f32, widths: &[f32], sort: (Column, bool), t: &Translator) -> Option<(Column, bool)> {
    let (header, _) = ui.allocate_exact_size(vec2(width, HEADER), egui::Sense::hover());
    ui.painter().rect_filled(header, 6.0, theme::HEADER);
    let mut asked = None;
    let mut x = header.left();
    for ((column, _), w) in MODERN.iter().zip(widths) {
        let cell = Rect::from_min_size(pos2(x, header.top()), vec2(*w, header.height()));
        x += w;
        let title = t.text(column.title(), None);
        if *column == Column::Rank {
            line(ui, cell.center(), Align2::CENTER_CENTER, *w, &title, theme::bold(12.0), GOLD);
            continue;
        }
        let response = ui.interact(cell, ui.make_persistent_id(("assets-ranking-header", column.title())), egui::Sense::click());
        let active = sort.0 == *column;
        let color = if active || response.hovered() { theme::TEXT } else { GOLD };
        let middle = cell.center().y;
        // the arrow stands on the side of the text away from the column's edge
        let arrow = if *column == Column::Cash {
            let wide = line(ui, pos2(cell.right() - 8.0, middle), Align2::RIGHT_CENTER, *w, &title, theme::bold(12.0), color);
            cell.right() - 8.0 - wide - 7.0
        } else {
            cell.left() + line(ui, pos2(cell.left(), middle), Align2::LEFT_CENTER, *w, &title, theme::bold(12.0), color) + 7.0
        };
        if active {
            search::triangle(ui.painter(), pos2(arrow, middle), 3.5, sort.1, color);
        }
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            let down = if active { !sort.1 } else { !matches!(column, Column::Club | Column::Stadium) };
            asked = Some((*column, down));
        }
    }
    asked
}

impl Table<'_> {
    fn row(&self, ui: &egui::Ui, rect: Rect, i: usize, r: &Row, hovered: bool) {
        let mine = r.club == self.club;
        let fill = if mine {
            theme::SELECTION
        } else if hovered {
            theme::HOVER
        } else if i % 2 == 1 {
            theme::ROW_ALT
        } else {
            theme::PANEL
        };
        ui.painter().rect_filled(rect, 4.0, fill);
        let middle = rect.center().y;
        let text = |x: f32, align: Align2, width: f32, text: &str, bold: bool, color| {
            let font = if bold { theme::bold(13.0) } else { theme::regular(13.0) };
            line(ui, pos2(x, middle), align, width, text, font, color)
        };
        let mut x = rect.left();
        for ((column, _), &w) in MODERN.iter().zip(&self.widths) {
            let left = x;
            x += w;
            match column {
                Column::Rank => {
                    text(left + w / 2.0, Align2::CENTER_CENTER, w, &(i + 1).to_string(), false, theme::TEXT);
                }
                Column::Club => {
                    let crest = Rect::from_min_size(pos2(left, middle - 11.0), vec2(22.0, 22.0));
                    widgets::paint_club_badge(ui, self.files, self.world, r.club, crest);
                    text(left + 29.0, Align2::LEFT_CENTER, w - 37.0, &r.name, mine, theme::TEXT);
                }
                Column::Stadium => {
                    // the drawing of the club's stadium, or the game's own
                    let uri = self.files.stadium(ui.ctx(), &self.world.club(r.club).file_ref);
                    crest_volume::paint_fitted(ui, &uri, Rect::from_min_size(pos2(left, middle - 11.0), vec2(32.0, 22.0)));
                    text(left + 40.0, Align2::LEFT_CENTER, w - 48.0, &r.stadium, false, theme::TEXT);
                }
                Column::Capacity => {
                    text(left + 48.0, Align2::RIGHT_CENTER, 56.0, &format::thousands(self.t, r.capacity as i64), false, theme::TEXT);
                    let track = Rect::from_min_size(pos2(left + 58.0, middle - 3.0), vec2(72.0, 6.0));
                    bar(ui, track, r.capacity as f32 / self.largest as f32);
                }
                Column::Total => {
                    // the sum stands out from the most it can be
                    let whole = self.t.text("assets-ranking-total", Some(&args([("sum", r.total())])));
                    let sum = r.total().to_string();
                    let rest = whole.strip_prefix(&sum).unwrap_or_default();
                    let wide = text(left, Align2::LEFT_CENTER, w, &sum, true, theme::TEXT);
                    text(left + wide, Align2::LEFT_CENTER, w - wide, rest, false, theme::MUTED);
                }
                Column::Cash => {
                    // the title already says it is an estimate
                    let value = format::approximate(self.t, r.estimate);
                    text(left + w - 8.0, Align2::RIGHT_CENTER, w - 8.0, value.trim_start_matches(['~', ' ']), false, theme::TEXT);
                }
                _ => {
                    for step in 0..neofoot_systems::assets::MAX_LEVEL {
                        let at = Rect::from_min_size(pos2(left + step as f32 * 12.0, middle - 2.5), vec2(10.0, 5.0));
                        let lit = (step as i64) < r.value(*column);
                        ui.painter().rect_filled(at, 2.0, if lit { GOLD } else { theme::GRID });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, capacity: i32, arena: i32, estimate: i64) -> Row {
        let data = ClubAssets { arena, ..ClubAssets::default() };
        Row { club: ClubId(0), name: name.into(), stadium: name.into(), reputation: 1, data, estimate, capacity }
    }

    fn sorted(column: Column, down: bool) -> Vec<String> {
        let mut rows = vec![row("Clube B", 100, 2, 5), row("Ábaco", 300, 0, 9), row("Clube C", 300, 1, 1), row("Dado", 200, 2, 7)];
        sort(&mut rows, column, down);
        rows.into_iter().map(|r| r.name).collect()
    }

    #[test]
    fn the_original_orders_keep_their_ties() {
        assert_eq!(sorted(Column::Capacity, true), ["Clube C", "Ábaco", "Dado", "Clube B"]);
        assert_eq!(sorted(Column::Total, true), ["Dado", "Clube B", "Clube C", "Ábaco"]);
        assert_eq!(sorted(Column::Cash, true), ["Ábaco", "Dado", "Clube B", "Clube C"]);
    }

    #[test]
    fn a_title_sorts_both_ways() {
        assert_eq!(sorted(Column::Club, false), ["Ábaco", "Clube B", "Clube C", "Dado"]);
        assert_eq!(sorted(Column::Club, true), ["Dado", "Clube C", "Clube B", "Ábaco"]);
        assert_eq!(sorted(Column::Arena, false), ["Ábaco", "Clube C", "Dado", "Clube B"]);
    }

    #[test]
    fn another_scope_makes_the_list_again_and_another_order_does_not() {
        let mut state = State { rows: Some(vec![row("A", 1, 0, 0), row("B", 2, 0, 0)]), ..State::default() };
        state.set_sort(Column::Capacity, true);
        assert_eq!(state.rows.as_ref().map(|r| r[0].name.clone()).as_deref(), Some("B"));
        state.set_scope(2);
        assert!(state.rows.is_none());
    }
}
