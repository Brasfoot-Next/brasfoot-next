//! The finances window's "Análise" tab (not in the mod): a season or a month of the player's
//! club against another, where the money came from and went, the seasons side by side, the
//! sponsors, the bank, the squad's market and the satellites' returns.

use std::collections::BTreeMap;

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::ClubId;
use neofoot_model::world::World;
use neofoot_systems::cash::{self, EXPENSE_LINES, Flow, INCOME_LINES};
use eframe::egui::{self, Color32, Rect, pos2, vec2};

use super::{BLUE, BOTTOM, GRID, LEFT, NEGATIVE, ORANGE, POSITIVE, RIGHT, TOP};
use super::{cash_chart, chart_frame, chart_title, empty_chart, grid, line_name, money, month_name, months_chart, panel, scale, signed, tip, y_of};
use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::controls;
use crate::screens::modkit::{self, Cell};
use crate::screens::widgets;
use crate::{format, theme};

/// "Multas e outros": the line the bank loans are booked under.
const OTHER: usize = 4;
/// The lines of the table: the game's, with the bank loans apart.
const ROWS: usize = INCOME_LINES + EXPENSE_LINES + 1;

/// A period of the club's books: a season (its number) or a month (`yyyymm`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Period {
    Season(i32),
    Month(i32),
}

pub struct AnalysisState {
    by_month: bool,
    period: Option<Period>,
    compare: Option<Period>,
    satellite: Option<usize>,
}

impl Default for AnalysisState {
    fn default() -> Self {
        AnalysisState { by_month: false, period: None, compare: None, satellite: None }
    }
}

/// One period's numbers.
struct Books {
    /// The game's lines with "Multas e outros" net of the loans, then the loans.
    lines: [i64; ROWS],
    cash_end: Option<i64>,
    bought: (usize, i64),
    sold: (usize, i64),
}

impl Books {
    /// The income without the bank loans.
    fn income(&self) -> i64 {
        self.lines[..INCOME_LINES].iter().sum()
    }

    fn expenses(&self) -> i64 {
        self.lines[INCOME_LINES..INCOME_LINES + EXPENSE_LINES].iter().sum()
    }

    fn borrowed(&self) -> i64 {
        self.lines[ROWS - 1]
    }

    fn operating(&self) -> i64 {
        self.income() - self.expenses()
    }
}

/// The bank loans taken by month: the record kept since this screen existed and, before it,
/// the loans still open.
fn borrowed_by_month(world: &World, me: ClubId) -> BTreeMap<i32, i64> {
    let mut out = neofoot_systems::staff::cash_book(world).borrowed.clone();
    let id = world.club(me).id;
    let mut open: BTreeMap<i32, i64> = BTreeMap::new();
    if let Some(credit) = &world.mods.credit {
        for (club, loans) in &credit.loans {
            if *club != id {
                continue;
            }
            for l in loans {
                *open.entry(l.year * 100 + l.month).or_insert(0) += l.original;
            }
        }
    }
    for (k, v) in open {
        let e = out.entry(k).or_insert(0);
        *e = (*e).max(v);
    }
    out
}

/// The months on record of each season, oldest first.
fn season_months(flows: &[Flow]) -> BTreeMap<i32, Vec<i32>> {
    let mut out: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
    for f in flows {
        out.entry(f.season).or_default().push(f.month);
    }
    out
}

fn books(world: &World, me: ClubId, flows: &[Flow], borrowed: &BTreeMap<i32, i64>, period: Period) -> Books {
    let (values, months): (Vec<i64>, Vec<i32>) = match period {
        Period::Season(s) => (cash::season_totals(world, s), flows.iter().filter(|f| f.season == s).map(|f| f.month).collect()),
        Period::Month(m) => (flows.iter().find(|f| f.month == m).map(|f| f.values.clone()).unwrap_or_else(|| vec![0; INCOME_LINES + EXPENSE_LINES]), vec![m]),
    };
    let loans: i64 = months.iter().filter_map(|m| borrowed.get(m)).sum();
    let mut lines = [0i64; ROWS];
    lines[..INCOME_LINES + EXPENSE_LINES].copy_from_slice(&values[..INCOME_LINES + EXPENSE_LINES]);
    let booked = loans.min(lines[OTHER].max(0));
    lines[OTHER] -= booked;
    lines[ROWS - 1] = booked;
    let last = months.iter().max().copied();
    let current = match period {
        Period::Season(s) => s == world.season(),
        Period::Month(m) => Some(m) == neofoot_systems::staff::cash_book(world).months.keys().next_back().copied(),
    };
    let cash_end = if current { Some(world.club(me).cash) } else { last.and_then(|m| neofoot_systems::staff::cash_book(world).months.get(&m)).map(|m| m.cash) };
    let id = world.club(me).id;
    let (mut bought, mut sold) = ((0, 0), (0, 0));
    for x in &world.game.transfers {
        if x.fee <= 0 || !months.contains(&(x.year * 100 + x.month)) {
            continue;
        }
        if x.to_club == id {
            bought.0 += 1;
            bought.1 += x.fee as i64;
        } else if x.from_club == id {
            sold.0 += 1;
            sold.1 += x.fee as i64;
        }
    }
    Books { lines, cash_end, bought, sold }
}

fn season_year(world: &World, season: i32) -> i32 {
    season + world.game.start_year - 1
}

fn label(t: &Translator, world: &World, p: Period) -> String {
    match p {
        Period::Season(s) => t.text("finances-analysis-season", Some(&args([("year", season_year(world, s).to_string())]))),
        Period::Month(m) => format!("{}/{}", month_name(t, m), m / 100),
    }
}

fn row_name(t: &Translator, i: usize) -> String {
    match i {
        OTHER => t.text("finances-analysis-other-net", None),
        _ if i == ROWS - 1 => t.text("finances-analysis-loans", None),
        _ => line_name(t, i),
    }
}

/// "+12,5%" of b against a, "-" without a base.
fn change(t: &Translator, now: i64, before: i64) -> (String, Color32) {
    if before == 0 {
        return ("-".into(), theme::MUTED);
    }
    let pct = (now - before) as f64 / before.abs() as f64 * 100.0;
    let text = format!("{}{}%", if pct > 0.0 { "+" } else { "" }, format::decimal(t, pct, 1));
    (text, if pct >= 0.0 { POSITIVE } else { NEGATIVE })
}

pub fn tab(ui: &mut egui::Ui, s: &mut CareerScreen, state: &mut AnalysisState, me: ClubId, t: &Translator, files: &GameFiles) {
    let world = &s.career.world;
    let flows = cash::flows(world);
    if flows.is_empty() {
        modkit::text(ui, &t.text("finances-analysis-empty", None), 13.0, theme::MUTED);
        return;
    }
    let borrowed = borrowed_by_month(world, me);
    let seasons = season_months(&flows);
    let options: Vec<Period> = if state.by_month {
        flows.iter().rev().map(|f| Period::Month(f.month)).collect()
    } else {
        seasons.keys().rev().map(|&s| Period::Season(s)).collect()
    };
    // a period of the other kind, or none yet: the latest, against the one before
    if !state.period.is_some_and(|p| options.contains(&p)) {
        state.period = options.first().copied();
        state.compare = options.get(1).copied();
    }
    if state.compare.is_some_and(|p| !options.contains(&p)) {
        state.compare = None;
    }
    // the controls
    ui.horizontal(|ui| {
        let names = [t.text("finances-analysis-by-season", None), t.text("finances-analysis-by-month", None)];
        if let Some(i) = controls::tabs(ui, &names, state.by_month as usize) {
            state.by_month = i == 1;
            state.period = None;
        }
        ui.add_space(16.0);
        ui.label(egui::RichText::new(t.text("finances-analysis-period", None)).font(theme::bold(12.0)).color(theme::MUTED));
        let mut period = state.period;
        egui::ComboBox::from_id_salt("analysis-period").width(150.0).selected_text(period.map(|p| label(t, world, p)).unwrap_or_default()).show_ui(ui, |ui| {
            for &p in &options {
                ui.selectable_value(&mut period, Some(p), label(t, world, p));
            }
        });
        state.period = period;
        ui.add_space(12.0);
        ui.label(egui::RichText::new(t.text("finances-analysis-compare", None)).font(theme::bold(12.0)).color(theme::MUTED));
        let mut compare = state.compare;
        let none = t.text("finances-analysis-compare-none", None);
        egui::ComboBox::from_id_salt("analysis-compare").width(150.0).selected_text(compare.map(|p| label(t, world, p)).unwrap_or_else(|| none.clone())).show_ui(ui, |ui| {
            ui.selectable_value(&mut compare, None, none.clone());
            for &p in &options {
                ui.selectable_value(&mut compare, Some(p), label(t, world, p));
            }
        });
        state.compare = compare;
    });
    ui.add_space(8.0);
    let Some(period) = state.period else { return };
    let a = books(world, me, &flows, &borrowed, period);
    let b = state.compare.map(|p| books(world, me, &flows, &borrowed, p));
    let a_label = label(t, world, period);
    let b_label = state.compare.map(|p| label(t, world, p));
    // the seasons side by side, and the months of the period's season
    let all: Vec<(i32, Books)> = seasons.keys().map(|&s| (season_year(world, s), books(world, me, &flows, &borrowed, Period::Season(s)))).collect();
    let season = match period {
        Period::Season(s) => s,
        Period::Month(m) => flows.iter().find(|f| f.month == m).map_or(world.season(), |f| f.season),
    };
    let months: Vec<Flow> = flows.iter().filter(|f| f.season == season).cloned().collect();
    // the season set against the period's: the compared one's, else the one before
    let other_season = match state.compare {
        Some(Period::Season(s)) => Some(s),
        Some(Period::Month(m)) => flows.iter().find(|f| f.month == m).map(|f| f.season),
        None => seasons.keys().rev().find(|&&s| s < season).copied(),
    }
    .filter(|&s| s != season);
    let cumulative = |s: i32| -> (i32, Vec<(i32, i64)>) {
        let mut total = 0;
        let points = seasons.get(&s).into_iter().flatten().map(|&m| {
            total += books(world, me, &flows, &borrowed, Period::Month(m)).operating();
            (m, total)
        });
        (season_year(world, s), points.collect())
    };
    let runs: Vec<(i32, Vec<(i32, i64)>)> = std::iter::once(cumulative(season)).chain(other_season.map(cumulative)).collect();
    let season_days: Vec<(i32, i64)> = {
        let in_season = seasons.get(&season).cloned().unwrap_or_default();
        neofoot_systems::staff::cash_book(world).days.iter().filter(|(d, _)| in_season.contains(&(*d / 100))).map(|(&d, &v)| (d, v)).collect()
    };
    let mut income_names: Vec<String> = (0..INCOME_LINES).map(|i| line_name(t, i)).collect();
    income_names.push(t.text("finances-analysis-loans", None));
    let income_of = |b: &Books| -> Vec<i64> { b.lines[..INCOME_LINES].iter().copied().chain([b.borrowed()]).collect() };
    let expense_names: Vec<String> = (0..EXPENSE_LINES).map(|i| line_name(t, INCOME_LINES + i)).collect();
    let expenses_of = |b: &Books| -> Vec<i64> { b.lines[INCOME_LINES..INCOME_LINES + EXPENSE_LINES].to_vec() };
    let legend = (a_label.as_str(), b_label.as_deref());
    egui::ScrollArea::vertical().id_salt("analysis").auto_shrink([false, false]).show(ui, |ui| {
        kpis(ui, t, &a, b.as_ref());
        ui.add_space(8.0);
        ui.columns(3, |cols| {
            let title = t.text("finances-analysis-chart-income", None);
            chart_frame(&mut cols[0], 250.0, |ui, rect| compare_bars(ui, rect, t, &title, &income_names, &income_of(&a), b.as_ref().map(income_of).as_deref(), BLUE, legend));
            let title = t.text("finances-analysis-chart-expenses", None);
            chart_frame(&mut cols[1], 250.0, |ui, rect| compare_bars(ui, rect, t, &title, &expense_names, &expenses_of(&a), b.as_ref().map(expenses_of).as_deref(), ORANGE, legend));
            chart_frame(&mut cols[2], 250.0, |ui, rect| seasons_chart(ui, rect, t, &all));
        });
        ui.add_space(8.0);
        ui.columns(3, |cols| {
            chart_frame(&mut cols[0], 230.0, |ui, rect| months_chart(ui, rect, t, &months));
            chart_frame(&mut cols[1], 230.0, |ui, rect| cumulative_chart(ui, rect, t, &runs));
            chart_frame(&mut cols[2], 230.0, |ui, rect| cash_chart(ui, rect, t, &season_days));
        });
        ui.add_space(8.0);
        lines_table(ui, t, &a_label, &a, b_label.as_deref(), b.as_ref());
        ui.add_space(8.0);
        panels(ui, s, me, t, &a, b.as_ref());
        ui.add_space(8.0);
        satellites(ui, s, state, me, t, files);
    });
}

fn kpis(ui: &mut egui::Ui, t: &Translator, a: &Books, b: Option<&Books>) {
    let cards = [
        ("finances-analysis-kpi-income", a.income(), b.map(Books::income), false),
        ("finances-analysis-kpi-expenses", a.expenses(), b.map(Books::expenses), true),
        ("finances-analysis-kpi-operating", a.operating(), b.map(Books::operating), false),
        ("finances-analysis-kpi-loans", a.borrowed(), b.map(Books::borrowed), true),
        ("finances-analysis-kpi-cash-end", a.cash_end.unwrap_or(0), b.map(|b| b.cash_end.unwrap_or(0)), false),
    ];
    ui.columns(cards.len(), |cols| {
        for (col, (key, now, before, cost)) in cols.iter_mut().zip(cards) {
            modkit::item(None, None).show(col, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(t.text(key, None).to_uppercase()).font(theme::bold(10.0)).color(theme::MUTED));
                ui.add_space(3.0);
                let color = if key == "finances-analysis-kpi-operating" { if now < 0 { NEGATIVE } else { POSITIVE } } else { Color32::WHITE };
                ui.label(egui::RichText::new(money(t, now)).font(theme::bold(16.0)).color(color));
                ui.add_space(2.0);
                let detail = match before {
                    Some(before) => {
                        let (pct, mut c) = change(t, now, before);
                        // more spent or borrowed is not good news
                        if cost && c != theme::MUTED {
                            c = if c == POSITIVE { NEGATIVE } else { POSITIVE };
                        }
                        (t.text("finances-analysis-kpi-before", Some(&args([("amount", money(t, before))]))) + "  " + &pct, c)
                    }
                    None => (String::new(), theme::MUTED),
                };
                ui.label(egui::RichText::new(detail.0).font(theme::regular(11.0)).color(detail.1));
            });
        }
    });
}

fn lines_table(ui: &mut egui::Ui, t: &Translator, a_label: &str, a: &Books, b_label: Option<&str>, b: Option<&Books>) {
    panel(ui, &t.text("finances-analysis-lines", None), |ui| {
        let widths = [210.0, 120.0, 60.0, 120.0, 110.0, 80.0];
        let headers = [
            t.text("finances-analysis-column-line", None),
            a_label.to_owned(),
            t.text("finances-analysis-column-share", None),
            b_label.map(str::to_owned).unwrap_or_default(),
            t.text("finances-analysis-column-difference", None),
            t.text("finances-analysis-column-change", None),
        ];
        let row = |ui: &mut egui::Ui, cells: [(String, Color32, bool); 6]| {
            ui.horizontal(|ui| {
                for (i, (text, color, bold)) in cells.into_iter().enumerate() {
                    let font = if bold { theme::bold(12.0) } else { theme::regular(12.0) };
                    let align = if i == 0 { egui::Align::Min } else { egui::Align::Max };
                    ui.allocate_ui_with_layout(vec2(widths[i], 18.0), egui::Layout::left_to_right(egui::Align::Center).with_main_align(align).with_main_justify(true), |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(text).font(font).color(color)).truncate());
                    });
                }
            });
        };
        row(ui, headers.map(|h| (h, theme::MUTED, true)));
        ui.separator();
        let income_total = a.income().max(1);
        let expense_total = a.expenses().max(1);
        let mut order: Vec<usize> = (0..INCOME_LINES).collect();
        order.push(ROWS - 1);
        order.extend(INCOME_LINES..INCOME_LINES + EXPENSE_LINES);
        let line = |ui: &mut egui::Ui, name: String, now: i64, before: Option<i64>, share: Option<i64>, color: Color32, bold: bool, cost: bool| {
            let share = share.map(|total| format!("{}%", neofoot_model::rng::java_round(100.0 * now as f64 / total as f64))).unwrap_or_default();
            let (diff, pct) = match before {
                Some(before) => {
                    let (pct, mut c) = change(t, now, before);
                    if cost && c != theme::MUTED {
                        c = if c == POSITIVE { NEGATIVE } else { POSITIVE };
                    }
                    ((signed(t, now - before), c), (pct, c))
                }
                None => ((String::new(), theme::MUTED), (String::new(), theme::MUTED)),
            };
            row(
                ui,
                [
                    (name, color, bold),
                    (money(t, now), theme::TEXT, bold),
                    (share, theme::MUTED, false),
                    (before.map(|v| money(t, v)).unwrap_or_default(), modkit::SOFT, bold),
                    (diff.0, diff.1, false),
                    (pct.0, pct.1, false),
                ],
            );
        };
        for &i in &order {
            let income = i < INCOME_LINES || i == ROWS - 1;
            if i == INCOME_LINES {
                line(ui, t.text("finances-analysis-total-income", None), a.income(), b.map(Books::income), None, BLUE, true, false);
                line(ui, t.text("finances-analysis-kpi-loans", None), a.borrowed(), b.map(Books::borrowed), None, modkit::SOFT, true, true);
                ui.separator();
            }
            if i == ROWS - 1 {
                continue;
            }
            let total = if income { income_total } else { expense_total };
            line(ui, row_name(t, i), a.lines[i], b.map(|b| b.lines[i]), Some(total), if income { BLUE } else { ORANGE }, false, !income);
        }
        line(ui, t.text("finances-analysis-total-expenses", None), a.expenses(), b.map(Books::expenses), None, ORANGE, true, true);
        ui.separator();
        line(ui, t.text("finances-analysis-kpi-operating", None), a.operating(), b.map(Books::operating), None, Color32::WHITE, true, false);
    });
}

/// The seasons side by side: income without loans, expenses, and the result.
fn seasons_chart(ui: &mut egui::Ui, rect: Rect, t: &Translator, seasons: &[(i32, Books)]) {
    chart_title(ui, rect, &t.text("finances-analysis-chart-seasons", None));
    if seasons.is_empty() {
        empty_chart(ui, rect, &t.text("finances-chart-months-empty", None));
        return;
    }
    let p = ui.painter();
    let names = [
        (t.text("finances-chart-income-legend", None), BLUE),
        (t.text("finances-chart-expenses-legend", None), ORANGE),
        (t.text("finances-analysis-legend-result", None), POSITIVE),
    ];
    // the legend under the title
    let mut x = rect.left() + 12.0;
    for (name, color) in &names {
        p.rect_filled(Rect::from_min_size(pos2(x, rect.top() + 27.0), vec2(10.0, 6.0)), 2.0, *color);
        let w = p.layout_no_wrap(name.clone(), theme::regular(10.0), theme::MUTED).size().x;
        p.text(pos2(x + 14.0, rect.top() + 30.0), egui::Align2::LEFT_CENTER, name, theme::regular(10.0), theme::MUTED);
        x += 14.0 + w + 14.0;
    }
    // the plot starts under the legend
    let rect = Rect::from_min_max(pos2(rect.left(), rect.top() + 10.0), rect.max);
    let max = seasons.iter().map(|(_, b)| b.income().max(b.expenses()) as f64).fold(0.0, f64::max);
    let min = seasons.iter().map(|(_, b)| b.operating() as f64).fold(0.0, f64::min);
    let s = scale(min, max);
    grid(ui, rect, t, s);
    let p = ui.painter();
    let width = rect.width() - LEFT - RIGHT;
    let group = width / seasons.len() as f32;
    let bar = ((group - 14.0) / 3.0).clamp(3.0, 22.0);
    let zero = y_of(rect, 0.0, s);
    let hover = ui.input(|i| i.pointer.hover_pos()).filter(|h| rect.contains(*h) && h.x >= rect.left() + LEFT).map(|h| ((h.x - rect.left() - LEFT) / group) as usize);
    for (i, (season, books)) in seasons.iter().enumerate() {
        let centre = rect.left() + LEFT + group * i as f32 + group / 2.0;
        if hover == Some(i) {
            p.rect_filled(Rect::from_min_max(pos2(rect.left() + LEFT + group * i as f32, rect.top() + TOP), pos2(rect.left() + LEFT + group * (i + 1) as f32, rect.bottom() - BOTTOM)), 0.0, Color32::from_white_alpha(14));
        }
        let result_color = if books.operating() >= 0 { POSITIVE } else { NEGATIVE };
        for (k, (value, color)) in [(books.income(), BLUE), (books.expenses(), ORANGE), (books.operating(), result_color)].into_iter().enumerate() {
            let left = centre - 1.5 * bar - 2.0 + k as f32 * (bar + 2.0);
            let y = y_of(rect, value as f64, s);
            let (top, bottom) = if y < zero { (y, zero) } else { (zero, y) };
            if bottom - top > 0.5 {
                p.rect_filled(Rect::from_min_max(pos2(left, top), pos2(left + bar, bottom)), 3.0, color);
            }
        }
        p.text(pos2(centre, rect.bottom() - 8.0), egui::Align2::CENTER_BOTTOM, season.to_string(), theme::regular(10.0), theme::MUTED);
    }
    if let Some(i) = hover.filter(|&i| i < seasons.len()) {
        let (season, b) = &seasons[i];
        let centre = rect.left() + LEFT + group * i as f32 + group / 2.0;
        let lines = [
            season.to_string(),
            t.text("finances-chart-tip-income", Some(&args([("amount", money(t, b.income()))]))),
            t.text("finances-chart-tip-expenses", Some(&args([("amount", money(t, b.expenses()))]))),
            t.text("finances-chart-tip-balance", Some(&args([("amount", signed(t, b.operating()))]))),
            t.text("finances-analysis-tip-loans", Some(&args([("amount", money(t, b.borrowed()))]))),
        ];
        tip(ui, rect, pos2(centre, rect.top() + TOP + 40.0), &lines);
    }
}

/// Each line of the period beside the compared one's: a full bar for the period, a thin pale
/// one under it for the other.
#[allow(clippy::too_many_arguments)]
fn compare_bars(ui: &mut egui::Ui, rect: Rect, t: &Translator, title: &str, names: &[String], a: &[i64], b: Option<&[i64]>, color: Color32, legend: (&str, Option<&str>)) {
    chart_title(ui, rect, title);
    let p = ui.painter();
    // the legend under the title
    let mut x = rect.left() + 12.0;
    for (name, c) in [(Some(legend.0), color), (legend.1.filter(|_| b.is_some()), color.gamma_multiply(0.65))] {
        let Some(name) = name else { continue };
        p.rect_filled(Rect::from_min_size(pos2(x, rect.top() + 27.0), vec2(10.0, 6.0)), 2.0, c);
        let w = p.layout_no_wrap(name.to_owned(), theme::regular(10.0), theme::MUTED).size().x;
        p.text(pos2(x + 14.0, rect.top() + 30.0), egui::Align2::LEFT_CENTER, name, theme::regular(10.0), theme::MUTED);
        x += 14.0 + w + 14.0;
    }
    let max = a.iter().chain(b.unwrap_or(&[])).map(|&v| v.max(0)).max().unwrap_or(0);
    if max <= 0 {
        empty_chart(ui, rect, &t.text("finances-chart-composition-empty", None));
        return;
    }
    let total: i64 = a.iter().map(|&v| v.max(0)).sum();
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by(|&i, &j| a[j].max(b.map_or(0, |b| b[j])).cmp(&a[i].max(b.map_or(0, |b| b[i]))));
    let name_w = 112.0;
    let value_w = 86.0;
    let x0 = rect.left() + 12.0 + name_w;
    let width = (rect.width() - name_w - value_w - 24.0).max(20.0);
    let top = rect.top() + TOP + 8.0;
    let row = ((rect.bottom() - 8.0 - top) / names.len() as f32).clamp(16.0, 30.0);
    let hover = ui.input(|i| i.pointer.hover_pos()).filter(|h| rect.contains(*h) && h.y >= top).map(|h| ((h.y - top) / row) as usize);
    for (k, &i) in order.iter().enumerate() {
        let y = top + k as f32 * row + row / 2.0;
        if hover == Some(k) {
            p.rect_filled(Rect::from_min_max(pos2(rect.left() + 4.0, y - row / 2.0), pos2(rect.right() - 4.0, y + row / 2.0)), 3.0, Color32::from_white_alpha(10));
        }
        let name = widgets::fit_text(p, &names[i], theme::regular(11.0), name_w - 8.0);
        p.text(pos2(rect.left() + 12.0, y), egui::Align2::LEFT_CENTER, name, theme::regular(11.0), theme::TEXT);
        let bar_h = if b.is_some() { 7.0 } else { 10.0 };
        let shift = if b.is_some() { -4.5 } else { -5.0 };
        p.rect_filled(Rect::from_min_size(pos2(x0, y + shift), vec2(width, bar_h)), 3.0, GRID);
        let v = a[i].max(0);
        if v > 0 {
            p.rect_filled(Rect::from_min_size(pos2(x0, y + shift), vec2((width * v as f32 / max as f32).max(3.0), bar_h)), 3.0, color);
        }
        if let Some(b) = b {
            let w = b[i].max(0);
            if w > 0 {
                p.rect_filled(Rect::from_min_size(pos2(x0, y + 4.0), vec2((width * w as f32 / max as f32).max(3.0), 4.0)), 2.0, color.gamma_multiply(0.65));
            }
        }
        p.text(pos2(rect.right() - 12.0, y), egui::Align2::RIGHT_CENTER, money(t, v), theme::regular(11.0), if v > 0 { theme::TEXT } else { theme::MUTED });
    }
    if let Some(k) = hover.filter(|&k| k < order.len()) {
        let i = order[k];
        let mut lines = vec![names[i].clone(), format!("{}: {}", legend.0, money(t, a[i]))];
        if total > 0 && i < names.len() {
            lines.push(t.text("finances-analysis-tip-share", Some(&args([("percent", neofoot_model::rng::java_round(100.0 * a[i].max(0) as f64 / total as f64).to_string())]))));
        }
        if let (Some(b), Some(name)) = (b, legend.1) {
            lines.push(format!("{}: {}", name, money(t, b[i])));
            let (pct, _) = change(t, a[i], b[i]);
            lines.push(t.text("finances-analysis-tip-change", Some(&args([("amount", signed(t, a[i] - b[i])), ("percent", pct)]))));
        }
        tip(ui, rect, pos2(x0 + width / 2.0, top + k as f32 * row + row / 2.0), &lines);
    }
}

/// The result piling up month by month: the period's season against the other one.
fn cumulative_chart(ui: &mut egui::Ui, rect: Rect, t: &Translator, runs: &[(i32, Vec<(i32, i64)>)]) {
    chart_title(ui, rect, &t.text("finances-analysis-chart-cumulative", None));
    let colors = [BLUE, Color32::from_gray(150)];
    let p = ui.painter();
    let mut x = rect.right() - RIGHT;
    for (k, (year, _)) in runs.iter().enumerate().rev() {
        let text = year.to_string();
        let w = p.layout_no_wrap(text.clone(), theme::regular(11.0), theme::TEXT).size().x;
        x -= w;
        p.text(pos2(x, rect.top() + 20.0), egui::Align2::LEFT_BOTTOM, &text, theme::regular(11.0), theme::TEXT);
        x -= 18.0;
        p.line_segment([pos2(x, rect.top() + 15.0), pos2(x + 12.0, rect.top() + 15.0)], egui::Stroke::new(2.5, colors[k]));
        x -= 12.0;
    }
    let count = runs.iter().map(|(_, r)| r.len()).max().unwrap_or(0);
    if count == 0 {
        empty_chart(ui, rect, &t.text("finances-chart-months-empty", None));
        return;
    }
    let values = runs.iter().flat_map(|(_, r)| r.iter().map(|&(_, v)| v as f64));
    let (min, max) = values.fold((0.0f64, 0.0f64), |(a, b), v| (a.min(v), b.max(v)));
    let s = scale(min, max);
    grid(ui, rect, t, s);
    let p = ui.painter();
    let width = rect.width() - LEFT - RIGHT;
    let step = width / count.max(2).saturating_sub(1) as f32;
    let x_of = |i: usize| rect.left() + LEFT + step * i as f32;
    // the months of the longer run along the bottom
    let longest = runs.iter().max_by_key(|(_, r)| r.len()).map(|(_, r)| r.clone()).unwrap_or_default();
    let every = if step < 22.0 { 2 } else { 1 };
    for (i, &(m, _)) in longest.iter().enumerate() {
        if i % every == 0 {
            p.text(pos2(x_of(i), rect.bottom() - 8.0), egui::Align2::CENTER_BOTTOM, month_name(t, m), theme::regular(10.0), theme::MUTED);
        }
    }
    for (k, (_, run)) in runs.iter().enumerate().rev() {
        let points: Vec<egui::Pos2> = run.iter().enumerate().map(|(i, &(_, v))| pos2(x_of(i), y_of(rect, v as f64, s))).collect();
        if points.len() > 1 {
            p.add(egui::Shape::line(points.clone(), egui::Stroke::new(if k == 0 { 2.5 } else { 1.5 }, colors[k])));
        }
        for &pt in &points {
            p.circle_filled(pt, if k == 0 { 3.0 } else { 2.0 }, colors[k]);
        }
    }
    let hover = ui.input(|i| i.pointer.hover_pos()).filter(|h| rect.contains(*h) && h.x >= rect.left() + LEFT - step / 2.0);
    if let Some(h) = hover {
        let i = (((h.x - rect.left() - LEFT) / step).round().max(0.0) as usize).min(count - 1);
        p.line_segment([pos2(x_of(i), rect.top() + TOP), pos2(x_of(i), rect.bottom() - BOTTOM)], egui::Stroke::new(1.0, Color32::from_white_alpha(60)));
        let mut lines = vec![t.text("finances-analysis-tip-month-n", Some(&args([("n", (i + 1).to_string())])))];
        for (year, run) in runs {
            if let Some(&(m, v)) = run.get(i) {
                lines.push(format!("{} ({}/{}): {}", year, month_name(t, m), m / 100, signed(t, v)));
            }
        }
        let y = runs.first().and_then(|(_, r)| r.get(i)).map_or(rect.center().y, |&(_, v)| y_of(rect, v as f64, s));
        tip(ui, rect, pos2(x_of(i), y), &lines);
    }
}

/// Each satellite's result for the parent, around zero, the best first.
fn satellites_chart(ui: &mut egui::Ui, rect: Rect, t: &Translator, world: &World, reports: &[neofoot_systems::satellites::SatelliteReport]) {
    chart_title(ui, rect, &t.text("finances-analysis-chart-satellites", None));
    let mut order: Vec<usize> = (0..reports.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(reports[i].result()));
    let extent = reports.iter().map(|r| r.result().abs()).max().unwrap_or(0).max(1) as f32;
    let p = ui.painter();
    let name_w = 170.0;
    let value_w = 100.0;
    let left = rect.left() + 12.0 + name_w;
    let width = rect.width() - name_w - value_w - 24.0;
    let any_negative = reports.iter().any(|r| r.result() < 0);
    let any_positive = reports.iter().any(|r| r.result() > 0);
    // zero in the middle when both signs show, else at the side the bars grow from
    let zero = match (any_negative, any_positive) {
        (true, true) => left + width / 2.0,
        (true, false) => left + width,
        _ => left,
    };
    let half = if any_negative && any_positive { width / 2.0 } else { width };
    let top = rect.top() + TOP;
    let row = 22.0;
    p.line_segment([pos2(zero, top - 2.0), pos2(zero, rect.bottom() - 6.0)], egui::Stroke::new(1.0, Color32::from_white_alpha(70)));
    for (k, &i) in order.iter().enumerate() {
        let r = &reports[i];
        let y = top + k as f32 * row + row / 2.0;
        let name = widgets::fit_text(p, &world.club(r.club).name, theme::regular(11.0), name_w - 8.0);
        p.text(pos2(rect.left() + 12.0, y), egui::Align2::LEFT_CENTER, name, theme::regular(11.0), theme::TEXT);
        let v = r.result();
        let len = (half * v.abs() as f32 / extent).max(2.0);
        let (x0, x1, color) = if v >= 0 { (zero, zero + len, POSITIVE) } else { (zero - len, zero, NEGATIVE) };
        p.rect_filled(Rect::from_min_max(pos2(x0, y - 6.0), pos2(x1, y + 6.0)), 3.0, color);
        p.text(pos2(rect.right() - 12.0, y), egui::Align2::RIGHT_CENTER, signed(t, v), theme::bold(11.0), color);
    }
}

/// Sponsors, bank and squad market, for the period.
fn panels(ui: &mut egui::Ui, s: &mut CareerScreen, me: ClubId, t: &Translator, a: &Books, b: Option<&Books>) {
    let career = &mut s.career;
    let config = career.systems.config.clone();
    let (debt, rating, limit) = career.systems.with(&mut career.world, &mut career.runtime, |m| (m.active_debt(me), m.credit_rating(me), m.credit_limit(me)));
    let world = &career.world;
    let master = neofoot_systems::staff::master_sponsor(world).active().cloned();
    let slots = neofoot_systems::staff::sponsor_slots(world);
    let slots_yearly = neofoot_systems::sponsors::slots_yearly(world);
    let members = neofoot_systems::fans::monthly_members(world, &config);
    let wages = cash::monthly_wages(world, me);
    let squad_value: i64 = world.club(me).squad.iter().map(|&p| world.player(p).market_value as i64).sum();
    let pair = |ui: &mut egui::Ui, name: String, value: String, color: Color32| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(name).font(theme::regular(12.0)).color(theme::MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(value).font(theme::bold(12.0)).color(color));
            });
        });
    };
    let before = |v: i64| t.text("finances-analysis-kpi-before", Some(&args([("amount", money(t, v))])));
    ui.columns(3, |cols| {
        panel(&mut cols[0], &t.text("finances-analysis-sponsors", None), |ui| {
            let master_text = master.as_ref().map(|k| format!("{} · {}", neofoot_model::brands::MASTER_BRANDS[k.brand as usize], money(t, k.yearly))).unwrap_or_else(|| t.text("finances-analysis-vacant", None));
            pair(ui, t.text("finances-analysis-master", None), master_text, Color32::WHITE);
            pair(ui, t.text("finances-analysis-slots", None), t.text("finances-analysis-slots-value", Some(&args([("filled", slots.deals.len().to_string()), ("total", neofoot_model::mods::SponsorSlot::ALL.len().to_string()), ("amount", money(t, slots_yearly))]))), Color32::WHITE);
            pair(ui, t.text("finances-analysis-members", None), money(t, members), Color32::WHITE);
            pair(ui, t.text("finances-analysis-sponsor-income", None), money(t, a.lines[3]), BLUE);
            if let Some(b) = b {
                pair(ui, String::new(), before(b.lines[3]), theme::MUTED);
            }
        });
        panel(&mut cols[1], &t.text("finances-analysis-bank", None), |ui| {
            pair(ui, t.text("finances-analysis-debt", None), money(t, debt), if debt > 0 { NEGATIVE } else { Color32::WHITE });
            pair(ui, t.text("finances-analysis-rating", None), format!("{rating:?}").to_uppercase(), Color32::WHITE);
            pair(ui, t.text("finances-analysis-limit", None), money(t, limit), Color32::WHITE);
            pair(ui, t.text("finances-analysis-kpi-loans", None), money(t, a.borrowed()), Color32::WHITE);
            pair(ui, t.text("finances-analysis-interest", None), money(t, a.lines[INCOME_LINES + 3]), ORANGE);
            if let Some(b) = b {
                pair(ui, String::new(), before(b.lines[INCOME_LINES + 3]), theme::MUTED);
            }
        });
        panel(&mut cols[2], &t.text("finances-analysis-squad", None), |ui| {
            pair(ui, t.text("finances-analysis-squad-value", None), money(t, squad_value), Color32::WHITE);
            pair(ui, t.text("finances-analysis-wages", None), money(t, wages), Color32::WHITE);
            pair(ui, t.text("finances-analysis-bought", None), t.text("finances-analysis-deals", Some(&args([("count", a.bought.0.to_string()), ("amount", money(t, a.bought.1))]))), ORANGE);
            pair(ui, t.text("finances-analysis-sold", None), t.text("finances-analysis-deals", Some(&args([("count", a.sold.0.to_string()), ("amount", money(t, a.sold.1))]))), BLUE);
            let net = a.sold.1 - a.bought.1;
            pair(ui, t.text("finances-analysis-transfer-balance", None), signed(t, net), if net >= 0 { POSITIVE } else { NEGATIVE });
            if let Some(b) = b {
                pair(ui, String::new(), before(b.sold.1 - b.bought.1), theme::MUTED);
            }
        });
    });
}

fn satellites(ui: &mut egui::Ui, s: &mut CareerScreen, state: &mut AnalysisState, me: ClubId, t: &Translator, files: &GameFiles) {
    let career = &mut s.career;
    let reports = career.systems.with(&mut career.world, &mut career.runtime, |m| m.network_report(me));
    let world = &career.world;
    let profitable = reports.iter().filter(|r| r.result() > 0).count();
    let total: i64 = reports.iter().map(|r| r.result()).sum();
    let title = t.text("finances-analysis-satellites", Some(&args([("profitable", profitable.to_string()), ("count", reports.len().to_string()), ("amount", signed(t, total))])));
    panel(ui, &title, |ui| {
        if reports.is_empty() {
            modkit::text(ui, &t.text("finances-analysis-satellites-none", None), 12.0, theme::MUTED);
            return;
        }
        let height = reports.len() as f32 * 22.0 + TOP + 10.0;
        chart_frame(ui, height, |ui, rect| satellites_chart(ui, rect, t, world, &reports));
        ui.add_space(8.0);
        let columns = modkit::columns(
            t,
            &[
                ("finances-analysis-sat-club", 190.0),
                ("finances-analysis-sat-kind", 90.0),
                ("finances-analysis-sat-policy", 120.0),
                ("finances-analysis-sat-cash", 100.0),
                ("finances-analysis-sat-spent", 100.0),
                ("finances-analysis-sat-received", 100.0),
                ("finances-analysis-sat-value", 100.0),
                ("finances-analysis-sat-result", 100.0),
            ],
        );
        let rows: Vec<Vec<Cell>> = reports
            .iter()
            .map(|r| {
                let result = r.result();
                vec![
                    Cell::from(world.club(r.club).name.clone()),
                    Cell::from(t.text(if r.owned { "finances-analysis-sat-owned" } else { "finances-analysis-sat-partner" }, None)),
                    Cell::from(t.text(crate::screens::satellites::policy_key(r.policy), None)),
                    Cell::colored(money(t, r.cash), if r.cash < 0 { NEGATIVE } else { theme::TEXT }),
                    Cell::from(money(t, r.spent)),
                    Cell::from(money(t, r.received)),
                    Cell::from(if r.owned { money(t, r.value) } else { "-".into() }),
                    Cell::colored(signed(t, result), if result >= 0 { POSITIVE } else { NEGATIVE }),
                ]
            })
            .collect();
        let height = (rows.len() as f32 * 24.0 + 30.0).min(260.0);
        modkit::select_table(ui, files, "analysis-satellites", &columns, &rows, &mut state.satellite, height);
        ui.add_space(4.0);
        modkit::text(ui, &t.text("finances-analysis-satellites-note", None), 11.0, theme::MUTED);
    });
}
