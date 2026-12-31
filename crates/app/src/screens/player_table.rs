//! The player table of the main screen (`b.Q`, with the mod's Rating column), shared by every
//! screen that lists players the same way: sortable headers, zebra rows, the selected row's
//! accent mark, double click to open the player and, when asked, a check box column for picking
//! several players at once (not in the game: the original tables select one row).

use neofoot_i18n::Translator;
use neofoot_model::ids::PlayerId;
use neofoot_model::player::attribute;
use neofoot_model::world::World;
use eframe::egui::{self, Color32, Stroke};

use crate::game_files::GameFiles;
use crate::screens::player_status::{StatusMark, paint_mark};
use crate::screens::widgets;
use crate::{format, motion, theme};

/// The row height of the main screen's table.
pub const ROW_HEIGHT: f32 = 20.0;
/// The marks of the player's situation after his name: how many, and the room of each.
const MARKS: usize = 3;
const MARK_STEP: f32 = 17.0;
/// The key of the column of the traits.
const TRAITS: &str = "squad-column-traits";
/// The check box column's width.
const CHECK_WIDTH: f32 = 24.0;

/// A column: its header key (empty for an unnamed one), its width (0 fills what is left) and
/// whether its first click sorts the biggest first.
#[derive(Clone, Copy, Debug)]
pub struct Column {
    pub key: &'static str,
    pub width: f32,
    pub descending_first: bool,
}

impl Column {
    pub const fn new(key: &'static str, width: f32) -> Self {
        Column { key, width, descending_first: true }
    }

    /// The first click sorts the smallest first (names, positions, ages).
    pub const fn ascending(mut self) -> Self {
        self.descending_first = false;
        self
    }
}

/// What a cell shows.
pub enum Cell {
    /// Text, its color, bold.
    Text(String, Color32, bool),
    /// Text from the left of the cell, cut to it.
    Left(String, Color32),
    /// The flag of a country.
    Flag(i32),
    /// The name, left aligned after the star icons, and after it the marks of the player's
    /// situation, the first ones that fit; the mouse over them tells all.
    Name { text: String, color: Color32, bold: bool, star: bool, world_class: bool, marks: Vec<(StatusMark, String)> },
    /// The energy bar.
    Energy(i32),
    /// The Overall on its badge.
    Overall(i32),
    /// The two traits.
    Traits([i32; 2]),
}

impl Cell {
    pub fn text(text: impl Into<String>) -> Cell {
        Cell::Text(text.into(), theme::TEXT, false)
    }
}

/// The value a column sorts by: the number behind the cell, not its text.
#[derive(Clone, Debug)]
pub enum Sort {
    Number(f64),
    Text(String),
}

impl Sort {
    fn compare(&self, other: &Sort) -> std::cmp::Ordering {
        match (self, other) {
            (Sort::Number(a), Sort::Number(b)) => a.total_cmp(b),
            (Sort::Text(a), Sort::Text(b)) => a.to_lowercase().cmp(&b.to_lowercase()),
            (Sort::Number(_), Sort::Text(_)) => std::cmp::Ordering::Less,
            (Sort::Text(_), Sort::Number(_)) => std::cmp::Ordering::Greater,
        }
    }
}

/// One player's row: a cell and a sort value per column.
pub struct Row {
    pub player: PlayerId,
    pub cells: Vec<(Cell, Sort)>,
}

/// What the player did in the table this frame.
#[derive(Default)]
pub struct Output {
    /// The row clicked (left or right button): the player shown in the card.
    pub clicked: Option<PlayerId>,
    /// The row double clicked: the player's screen.
    pub opened: Option<PlayerId>,
}

/// The table's options.
pub struct Table<'a> {
    pub id: &'static str,
    pub columns: &'a [Column],
    /// The column key and whether the order is descending.
    pub sort: &'a mut Option<(&'static str, bool)>,
    /// The player shown in the card, marked with the accent.
    pub current: Option<PlayerId>,
    /// The players picked with the check boxes; None hides the check box column.
    pub selection: Option<&'a mut Vec<PlayerId>>,
    /// The right button's menu of a row.
    pub context_menu: Option<&'a mut dyn FnMut(&mut egui::Ui, PlayerId)>,
}

/// Sorts the rows by the chosen column (stable: equal rows keep their order).
fn sort_rows(columns: &[Column], rows: &mut [Row], sort: Option<(&'static str, bool)>) {
    let Some((key, descending)) = sort else { return };
    let Some(i) = columns.iter().position(|c| c.key == key) else { return };
    rows.sort_by(|a, b| {
        let order = a.cells[i].1.compare(&b.cells[i].1);
        if descending { order.reverse() } else { order }
    });
}

fn paint_check(ui: &egui::Ui, rect: egui::Rect, checked: bool, partly: bool) {
    let r = egui::Rect::from_center_size(rect.center(), egui::vec2(12.0, 12.0));
    let painter = ui.painter();
    if checked || partly {
        painter.rect_filled(r, 2.0, theme::ACCENT);
        if checked {
            let points = vec![r.left_center() + egui::vec2(2.5, 0.0), r.center_bottom() + egui::vec2(-1.0, -3.0), r.right_top() + egui::vec2(-2.5, 3.0)];
            painter.add(egui::Shape::line(points, Stroke::new(1.6, Color32::WHITE)));
        } else {
            painter.line_segment([r.left_center() + egui::vec2(3.0, 0.0), r.right_center() - egui::vec2(3.0, 0.0)], Stroke::new(1.6, Color32::WHITE));
        }
    } else {
        painter.rect_stroke(r, 2.0, Stroke::new(1.0, theme::MUTED), egui::StrokeKind::Inside);
    }
}

impl Table<'_> {
    /// What the traits' pictures take of the table.
    fn traits_room(&self) -> f32 {
        if self.columns.iter().any(|c| c.key == TRAITS) { widgets::traits_pictures_room() } else { 0.0 }
    }

    /// Paints the header and the rows, sorted by the chosen column.
    pub fn show(mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, mut rows: Vec<Row>) -> Output {
        let ctx = ui.ctx().clone();
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        let check = if self.selection.is_some() { CHECK_WIDTH } else { 0.0 };
        let fixed: f32 = self.columns.iter().map(|c| c.width).sum::<f32>() + check;
        let flex = self.columns.iter().filter(|c| c.width == 0.0).count().max(1) as f32;
        let flex_width = ((ui.available_width() - fixed - 2.0) / flex).max(140.0);
        // the name goes before the traits' pictures
        let no_room = ui.available_width() - fixed - 2.0 < 140.0 * flex;
        let traits = |c: &Column| if no_room { c.width - widgets::traits_pictures_room() } else { c.width };
        let flex_width = if no_room { ((ui.available_width() - fixed - 2.0 + self.traits_room()) / flex).max(140.0) } else { flex_width };
        let widths: Vec<f32> = self.columns.iter().map(|c| if c.width == 0.0 { flex_width } else if c.key == TRAITS { traits(c) } else { c.width }).collect();
        let total: f32 = widths.iter().sum::<f32>() + check;

        // the header: a click sorts by the column, another one turns the order round
        let (header, _) = ui.allocate_exact_size(egui::vec2(total, 24.0), egui::Sense::hover());
        ui.painter().rect_filled(header, 0.0, theme::PANEL);
        ui.painter().line_segment([header.left_bottom(), header.right_bottom()], Stroke::new(1.0, theme::GRID));
        let mut x = header.left();
        if let Some(selection) = self.selection.as_deref_mut() {
            let cell = egui::Rect::from_min_size(header.min, egui::vec2(check, header.height()));
            x += check;
            let all = !rows.is_empty() && rows.iter().all(|r| selection.contains(&r.player));
            let partly = !all && rows.iter().any(|r| selection.contains(&r.player));
            let response = ui.interact(cell, egui::Id::unique((self.id, "check-all")), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() {
                selection.clear();
                if !all {
                    selection.extend(rows.iter().map(|r| r.player));
                }
            }
            paint_check(ui, cell, all, partly);
        }
        let mut sort = *self.sort;
        for (column, w) in self.columns.iter().zip(&widths) {
            let cell = egui::Rect::from_min_size(egui::pos2(x, header.top()), egui::vec2(*w, header.height()));
            x += w;
            ui.painter().line_segment([cell.right_top(), cell.right_bottom()], Stroke::new(1.0, theme::GRID));
            if column.key.is_empty() {
                continue;
            }
            let sorted = sort.filter(|(k, _)| *k == column.key).map(|(_, descending)| descending);
            if header_cell(ui, egui::Id::unique((self.id, "sort", column.key)), cell, &t.text(column.key, None), sorted) {
                sort = Some((column.key, sorted.map_or(column.descending_first, |descending| !descending)));
            }
        }
        *self.sort = sort;
        sort_rows(self.columns, &mut rows, sort);

        let mut out = Output::default();
        let current = self.current.or_else(|| rows.first().map(|r| r.player));
        // the anchor of a Shift click: the last row clicked
        let anchor_id = egui::Id::unique((self.id, "anchor"));
        let anchor: Option<PlayerId> = ctx.data(|d| d.get_temp(anchor_id));
        let modifiers = ctx.input(|i| i.modifiers);
        let order: Vec<PlayerId> = rows.iter().map(|r| r.player).collect();
        // the arrows pick a row as a plain click does
        let moved = widgets::arrow_row(ui, order.len(), current.and_then(|p| order.iter().position(|&x| x == p))).map(|i| order[i]);
        if let Some(p) = moved {
            out.clicked = Some(p);
            if let Some(selection) = self.selection.as_deref_mut() {
                selection.clear();
                selection.push(p);
            }
            ctx.data_mut(|d| d.insert_temp(anchor_id, p));
        }
        egui::ScrollArea::vertical().id_salt((self.id, "rows")).auto_shrink([false, false]).show(ui, |ui| {
            for (i, row) in rows.into_iter().enumerate() {
                let p = row.player;
                let (rect, response) = ui.allocate_exact_size(egui::vec2(total, ROW_HEIGHT), egui::Sense::click());
                if moved == Some(p) {
                    ui.scroll_to_rect(rect, None);
                }
                let check_rect = egui::Rect::from_min_size(rect.min, egui::vec2(check, rect.height()));
                let on_check = check > 0.0 && response.interact_pointer_pos().is_some_and(|pos| check_rect.contains(pos));
                if response.clicked() {
                    out.clicked = Some(p);
                    if let Some(selection) = self.selection.as_deref_mut() {
                        if modifiers.shift && let Some(a) = anchor.and_then(|a| order.iter().position(|&x| x == a)) {
                            let (from, to) = if a <= i { (a, i) } else { (i, a) };
                            if !modifiers.command {
                                selection.clear();
                            }
                            for &x in &order[from..=to] {
                                if !selection.contains(&x) {
                                    selection.push(x);
                                }
                            }
                        } else if modifiers.command || on_check {
                            if let Some(k) = selection.iter().position(|&x| x == p) {
                                selection.remove(k);
                            } else {
                                selection.push(p);
                            }
                            ctx.data_mut(|d| d.insert_temp(anchor_id, p));
                        } else {
                            selection.clear();
                            selection.push(p);
                            ctx.data_mut(|d| d.insert_temp(anchor_id, p));
                        }
                    }
                }
                if response.double_clicked() && !on_check {
                    out.opened = Some(p);
                }
                // eg.HB: the right button picks the row and shows the player's menu
                if response.secondary_clicked() {
                    out.clicked = Some(p);
                }
                if let Some(menu) = self.context_menu.as_deref_mut() {
                    response.context_menu(|ui| menu(ui, p));
                }
                if response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let shown = out.clicked.or(current) == Some(p);
                let checked = self.selection.as_deref().is_some_and(|s| s.contains(&p));
                // the row as a selectable item for screen readers (and the tests)
                response.widget_info(|| {
                    let name = row.cells.iter().find_map(|(c, _)| if let Cell::Name { text, .. } = c { Some(text.clone()) } else { None }).unwrap_or_default();
                    egui::WidgetInfo::selected(egui::Role::Row, true, shown, name)
                });
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                paint_row_back(ui, rect, &response, i, shown, checked);
                if check > 0.0 {
                    paint_check(ui, check_rect, checked, false);
                }
                paint_cells(ui, t, files, rect.with_min_x(rect.left() + check), &response, &widths, row.cells);
            }
        });
        out
    }
}

/// A column's title in the header, with the arrow of the order when it sorts the table
/// (`sorted` is whether from the biggest); whether it was clicked.
pub fn header_cell(ui: &egui::Ui, id: egui::Id, cell: egui::Rect, label: &str, sorted: Option<bool>) -> bool {
    let font = theme::regular(11.0);
    let response = ui.interact(cell, id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_filled(cell.shrink(1.0), 0.0, theme::HOVER);
    }
    let text = ui.painter().text(cell.center(), egui::Align2::CENTER_CENTER, label, font, theme::TEXT);
    if let Some(descending) = sorted {
        let c = egui::pos2((text.right() + 6.0).min(cell.right() - 4.0), cell.center().y);
        let (tip, base) = if descending { (3.0, -3.0) } else { (-3.0, 3.0) };
        let arrow = vec![c + egui::vec2(-3.0, base), c + egui::vec2(3.0, base), c + egui::vec2(0.0, tip)];
        ui.painter().add(egui::Shape::convex_polygon(arrow, theme::ACCENT, Stroke::NONE));
    }
    response.clicked()
}

/// The back of the row number `i`: the zebra, the hover and the selection.
pub fn paint_row_back(ui: &egui::Ui, rect: egui::Rect, response: &egui::Response, i: usize, shown: bool, checked: bool) {
    let ctx = ui.ctx();
    let base = if i.is_multiple_of(2) { theme::PANEL } else { theme::ROW_ALT };
    let base = if checked { motion::mix(base, theme::SELECTION, 0.55) } else { base };
    let hover = motion::toward(ctx, response.id, response.hovered(), motion::HOVER);
    let select = motion::toward(ctx, response.id.with("selected"), shown, motion::SELECT);
    ui.painter().rect_filled(rect, 0.0, motion::mix(motion::mix(base, theme::HOVER, hover), theme::SELECTION, select));
    // the shown row's accent mark grows from the middle of the left edge
    if select > 0.0 {
        let mark = egui::Rect::from_center_size(egui::pos2(rect.left() + 1.5, rect.center().y), egui::vec2(3.0, rect.height() * select));
        ui.painter().rect_filled(mark, 0.0, theme::ACCENT);
    }
}

/// The cells of a row side by side from the left of `rect`, each in its width.
pub fn paint_cells(ui: &egui::Ui, t: &Translator, files: &GameFiles, rect: egui::Rect, response: &egui::Response, widths: &[f32], cells: Vec<(Cell, Sort)>) {
    let mut left = rect.left();
    for (w, (kind, _)) in widths.iter().zip(cells) {
        paint_cell(ui, t, files, egui::Rect::from_min_size(egui::pos2(left, rect.top()), egui::vec2(*w, rect.height())), response, kind);
        left += w;
    }
}

fn paint_cell(ui: &egui::Ui, t: &Translator, files: &GameFiles, cell: egui::Rect, response: &egui::Response, kind: Cell) {
    let small = &theme::regular(11.0);
    match kind {
        Cell::Text(text, color, bold) => {
            let font = if bold { theme::bold(11.0) } else { small.clone() };
            let painter = ui.painter().with_clip_rect(cell.intersect(ui.clip_rect()));
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, text, font, color);
        }
        Cell::Left(text, color) => {
            let text = widgets::fit_text(ui.painter(), &text, small.clone(), cell.width() - 8.0);
            ui.painter().text(cell.left_center() + egui::vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, text, small.clone(), color);
        }
        Cell::Flag(country) => {
            if let Some(uri) = files.jar_image(ui.ctx(), &format!("aflags/{country}.png")) {
                egui::Image::new(uri).paint_at(ui, egui::Rect::from_center_size(cell.center(), egui::vec2(14.0, 14.0)));
            }
        }
        Cell::Name { text, color, bold, star, world_class, marks } => {
            let mut tx = cell.left() + 4.0;
            if star || world_class {
                widgets::paint_star(ui, files, egui::Rect::from_min_size(egui::pos2(tx, cell.center().y - 8.0), egui::vec2(16.0, 16.0)), star, world_class);
                tx += 17.0;
            }
            let font = if bold { theme::bold(11.0) } else { small.clone() };
            let room = MARK_STEP * marks.len().min(MARKS) as f32;
            let name = widgets::fit_text(ui.painter(), &text, font.clone(), cell.right() - tx - 6.0 - room);
            let name = ui.painter().text(egui::pos2(tx, cell.center().y), egui::Align2::LEFT_CENTER, name, font, color);
            let area = egui::Rect::from_min_size(egui::pos2(name.right().max(tx) + 4.0, cell.top()), egui::vec2(room, cell.height()));
            for (i, (mark, _)) in marks.iter().take(MARKS).enumerate() {
                let center = egui::pos2(area.left() + MARK_STEP * (i as f32 + 0.5), cell.center().y);
                paint_mark(ui.painter(), egui::Rect::from_center_size(center, egui::vec2(14.0, 14.0)), *mark);
            }
            if !marks.is_empty() && response.hover_pos().is_some_and(|pos| area.contains(pos)) {
                let tips: Vec<&str> = marks.iter().map(|(_, tip)| tip.as_str()).collect();
                response.clone().on_hover_text_at_pointer(tips.join("\n"));
            }
        }
        Cell::Traits(traits) => widgets::paint_traits_cell(&ui.painter().with_clip_rect(cell.intersect(ui.clip_rect())), t, cell, traits, small.clone(), theme::TEXT),
        Cell::Energy(fitness) => widgets::paint_energy_bar(ui.painter(), cell, fitness),
        Cell::Overall(value) => widgets::paint_overall(&ui.painter().with_clip_rect(cell.intersect(ui.clip_rect())), cell.center(), value, theme::bold(11.0)),
    }
}

/// The individual skills in the order of the squad table, with their column keys.
pub const ATTRIBUTES: [(usize, &str); 7] = [
    (attribute::GOALKEEPING, "squad-column-goalkeeping"),
    (attribute::DEFENDING, "squad-column-defending"),
    (attribute::PLAYMAKING, "squad-column-playmaking"),
    (attribute::FINISHING, "squad-column-finishing"),
    (attribute::SPEED, "squad-column-speed"),
    (attribute::TECHNIQUE, "squad-column-technique"),
    (attribute::PASSING, "squad-column-passing"),
];

/// The columns of the squad table the other tables share, each with its header and its cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standard {
    Position,
    Flag,
    Name,
    Side,
    /// The seven skills with individual skills on, the strength without.
    Skills,
    Strength,
    Energy,
    Salary,
    Value,
    Goals,
    Traits,
    /// The age, red past 32.
    Age,
    /// The age of a junior, red from 20.
    YouthAge,
    CareerGoals,
    Assists,
    Average,
    Rating,
}

impl Standard {
    /// The column (or the seven, for [`Standard::Skills`]).
    pub fn columns(self, world: &World) -> Vec<Column> {
        let skills = world.game.individual_skills;
        match self {
            Standard::Position => vec![Column::new("squad-column-position", 22.0).ascending()],
            Standard::Flag => vec![Column::new("", 24.0)],
            Standard::Name => vec![Column::new("squad-column-name", 0.0).ascending()],
            Standard::Side => vec![Column::new("squad-column-side", 22.0).ascending()],
            Standard::Skills if skills => ATTRIBUTES.iter().map(|&(_, key)| Column::new(key, 32.0)).collect(),
            Standard::Skills | Standard::Strength => vec![Column::new("squad-column-strength", 26.0)],
            Standard::Energy => vec![Column::new("squad-column-energy", 70.0)],
            Standard::Salary => vec![Column::new("squad-column-salary", 60.0)],
            Standard::Value => vec![Column::new(if skills { "squad-column-value" } else { "squad-column-transfer" }, 60.0)],
            Standard::Goals => vec![Column::new("squad-column-goals", 30.0)],
            Standard::Traits => vec![Column::new(TRAITS, widgets::traits_column()).ascending()],
            Standard::Age | Standard::YouthAge => vec![Column::new("squad-column-age", 38.0).ascending()],
            Standard::CareerGoals => vec![Column::new("squad-column-career-goals", 30.0)],
            Standard::Assists => vec![Column::new("squad-column-assists", 30.0)],
            Standard::Average => vec![Column::new("squad-column-average", 34.0)],
            Standard::Rating => vec![Column::new("squad-column-rating", 52.0)],
        }
    }

    /// The column's cells for a player (seven for [`Standard::Skills`]).
    pub fn cells(self, world: &World, t: &Translator, p: PlayerId) -> Vec<(Cell, Sort)> {
        let x = world.player(p);
        let n = |v: f64| Sort::Number(v);
        let (assists, goals, _) = x.season_totals(world.season());
        match self {
            Standard::Position => vec![(Cell::text(widgets::position_short(t, x.position)), n(x.position as f64))],
            Standard::Flag => vec![(Cell::Flag(x.country), n(0.0))],
            Standard::Name => {
                let color = if x.listed_for_sale { theme::TEXT_BLUE } else { theme::TEXT };
                let cell = Cell::Name { text: x.name.clone(), color, bold: x.listed_for_sale || x.on_loan, star: x.star, world_class: x.world_class, marks: Vec::new() };
                vec![(cell, Sort::Text(x.name.clone()))]
            }
            Standard::Side => vec![(Cell::text(widgets::side_short(t, x.side)), n(x.side as f64))],
            Standard::Skills if world.game.individual_skills => ATTRIBUTES.iter().map(|&(a, _)| (Cell::text(x.attributes[a].to_string()), n(x.attributes[a] as f64))).collect(),
            Standard::Skills | Standard::Strength => vec![(Cell::text(x.strength.to_string()), n(x.strength as f64))],
            Standard::Energy => vec![(Cell::Energy(x.fitness), n(x.fitness as f64))],
            Standard::Salary => vec![(Cell::text(format::compact_money(t, x.salary as i64)), n(x.salary as f64))],
            Standard::Value => {
                let color = if x.listed_for_sale { theme::TEXT_GREEN } else { theme::TEXT };
                vec![(Cell::Text(format::compact_money(t, x.market_value as i64), color, false), n(x.market_value as f64))]
            }
            Standard::Goals => vec![(Cell::text(goals.to_string()), n(goals as f64))],
            Standard::Traits => vec![(Cell::Traits([x.trait1, x.trait2]), n((x.trait1 * 100 + x.trait2) as f64))],
            Standard::Age => vec![(Cell::Text(x.age.to_string(), if x.age > 32 { theme::TEXT_RED } else { theme::TEXT_BLUE }, false), n(x.age as f64))],
            Standard::YouthAge => vec![(Cell::Text(x.age.to_string(), if x.age >= 20 { theme::TEXT_RED } else { theme::TEXT_BLUE }, x.age >= 20), n(x.age as f64))],
            Standard::CareerGoals => vec![(Cell::text(x.career_goals.to_string()), n(x.career_goals as f64))],
            Standard::Assists => vec![(Cell::text(assists.to_string()), n(assists as f64))],
            Standard::Average => {
                // players without a rating last
                let cell = match x.season_average_rating() {
                    Some(r) => Cell::Text(format::rating(t, r), widgets::rating_color(r), false),
                    None => Cell::text("--"),
                };
                vec![(cell, n(x.season_average_rating().unwrap_or(-1.0)))]
            }
            Standard::Rating => {
                let v = neofoot_engine::tactics::best_value(world, p);
                vec![(Cell::Overall(v), n(v as f64))]
            }
        }
    }
}

/// The order of the columns in every table of players, in groups; a table leaves out what it
/// does not show and puts its own columns between them. Not in the original, where each table has
/// its own order.
pub const WHO: [Standard; 3] = [Standard::Position, Standard::Flag, Standard::Name];
pub const ABILITY: [Standard; 5] = [Standard::Age, Standard::Side, Standard::Skills, Standard::Rating, Standard::Traits];
pub const MONEY: [Standard; 2] = [Standard::Value, Standard::Salary];
pub const NUMBERS: [Standard; 4] = [Standard::Goals, Standard::CareerGoals, Standard::Assists, Standard::Average];

/// Puts the marks of the player's situation after the name among his `cells`.
pub fn mark_name(cells: &mut [(Cell, Sort)], status: Vec<(StatusMark, String)>) {
    if let Some(Cell::Name { marks, .. }) = cells.iter_mut().map(|(cell, _)| cell).find(|cell| matches!(cell, Cell::Name { .. })) {
        *marks = status;
    }
}

/// The columns of a list of standard columns, in order.
pub fn standard_columns(world: &World, list: &[Standard]) -> Vec<Column> {
    list.iter().flat_map(|c| c.columns(world)).collect()
}

/// A player's cells for a list of standard columns, in order.
pub fn standard_cells(world: &World, t: &Translator, p: PlayerId, list: &[Standard]) -> Vec<(Cell, Sort)> {
    list.iter().flat_map(|c| c.cells(world, t, p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marks_go_into_the_name_and_only_there() {
        let name = Cell::Name { text: "Fulano".into(), color: Color32::WHITE, bold: false, star: false, world_class: false, marks: Vec::new() };
        let mut cells = vec![(Cell::text("M"), Sort::Number(3.0)), (name, Sort::Text("Fulano".into()))];
        mark_name(&mut cells, vec![(StatusMark::Injured, "20 dias".into())]);
        assert!(matches!(&cells[1].0, Cell::Name { marks, .. } if marks.len() == 1));
        assert!(matches!(&cells[0].0, Cell::Text(..)));
    }
}
