//! The first tab of "Estádio e Patrimônio" (`painelEstadio`): the stadium with its drawing, the
//! sectors and their expansion, the arena's next level, the ticket prices and the naming rights.
//! Not the mod's layout: the drawing, the bars and the boxes are the app's; the actions and the
//! numbers are `Patrimonio`'s.

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::ClubId;
use neofoot_model::mods::{ClubAssets, Pillar};
use neofoot_systems::assets::{self as sys, LEVEL_COST, MAX_LEVEL, NamingOffer};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke, pos2, vec2};

use super::{Action, AssetsState, MAX_PRICE, Pending, SECTORS, act, pillar_key, upkeep};
use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::controls;
use crate::screens::modkit::{self, GOLD, GREEN};
use crate::screens::widgets;
use crate::layout::{self, Layout};
use crate::{format, glyphs, theme};

const GAP: f32 = 10.0;
/// The picture of a sector, and the space after it.
const SECTOR_PICTURE: f32 = 30.0;
const SECTOR_GAP: f32 = 6.0;
/// The cards' heights: the two of a column add up to the other column's.
const EXPANSION: f32 = 222.0;
const NAMING: f32 = 106.0;
const ARENA: f32 = 170.0;
const PRICES: f32 = EXPANSION + NAMING - ARENA;
/// The levels the naming rights ask for (`Patrimonio.propostasNaming`).
const NAMING_ARENA: i32 = 3;
const NAMING_MARKETING: i32 = 2;
/// The picture of the arena beside the stadium's name, and the room of its level's name.
const ARENA_PICTURE: f32 = 92.0;
const ARENA_NAME: f32 = 182.0;

#[allow(clippy::too_many_arguments)] // the window's state, drawn by this tab
pub(super) fn show(ui: &mut egui::Ui, s: &mut CareerScreen, state: &mut AssetsState, club: ClubId, data: &ClubAssets, upkeep_total: i64, t: &Translator, files: &GameFiles) {
    let below = GAP + EXPANSION + GAP + NAMING;
    let hero = (ui.available_height() - below).clamp(180.0, 232.0);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), hero + below), egui::Sense::hover());
    // placed by rect, so the scroll area only counts the space taken above
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(area));
    let card = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(area.min + vec2(x, y), vec2(w, h));
    let half = ((area.width() - GAP) / 2.0).floor();
    let (right, second) = (half + GAP, hero + GAP);
    hero_card(ui, card(0.0, 0.0, area.width(), hero), s, club, data, upkeep_total, t, files);
    expansion_card(ui, card(0.0, second, half, EXPANSION), s, state, club, t);
    naming_card(ui, card(0.0, second + EXPANSION + GAP, half, NAMING), s, state, club, data, t);
    arena_card(ui, card(right, second, half, ARENA), s, state, club, data, t);
    prices_card(ui, card(right, second + ARENA + GAP, half, PRICES), s, state, club, t);
}

/// A card's background; what goes in it is placed by its inner rect.
fn card(ui: &egui::Ui, rect: Rect) -> Rect {
    ui.painter().rect(rect, 8.0, theme::CARD, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    rect.shrink2(vec2(14.0, 11.0))
}

/// A darker box inside a card, `lit` when picked; its inner rect.
fn tile(ui: &egui::Ui, rect: Rect, lit: bool) -> Rect {
    ui.painter().rect(rect, 6.0, theme::PANEL, Stroke::new(1.0, if lit { theme::ACCENT } else { theme::BORDER }), egui::StrokeKind::Inside);
    rect.shrink2(vec2(10.0, 7.0))
}

/// The `i`-th of `n` boxes side by side.
fn split(rect: Rect, i: usize, n: usize) -> Rect {
    let width = (rect.width() - 8.0 * (n as f32 - 1.0)) / n as f32;
    Rect::from_min_size(rect.min + vec2(i as f32 * (width + 8.0), 0.0), vec2(width, rect.height()))
}

/// A line of text at a point, cut with an ellipsis at `width`; the width it took.
pub(super) fn line(ui: &egui::Ui, at: egui::Pos2, anchor: Align2, width: f32, text: &str, font: FontId, color: Color32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(8.0));
    let galley = ui.painter().layout_job(job);
    let rect = anchor.anchor_size(at, galley.size());
    ui.painter().galley(rect.min, galley, color);
    rect.width()
}

fn title(ui: &egui::Ui, inner: Rect, text: &str) -> f32 {
    line(ui, pos2(inner.left(), inner.top() + 10.0), Align2::LEFT_CENTER, inner.width(), text, theme::bold(15.0), GOLD)
}

/// A caption over its value in a tile; the width of the value.
fn fact(ui: &egui::Ui, inner: Rect, caption: &str, value: &str, color: Color32) -> f32 {
    line(ui, inner.left_top(), Align2::LEFT_TOP, inner.width(), caption, theme::regular(11.0), theme::MUTED);
    line(ui, inner.left_bottom(), Align2::LEFT_BOTTOM, inner.width(), value, theme::bold(14.0), color)
}

fn bar(ui: &egui::Ui, rect: Rect, share: f32) {
    let round = rect.height() / 2.0;
    ui.painter().rect_filled(rect, round, theme::HEADER);
    if share > 0.0 {
        let width = (rect.width() * share.min(1.0)).max(rect.height());
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(width, rect.height())), round, theme::ACCENT);
    }
}

/// `n` steps of a level, the first `level` lit.
fn steps(ui: &egui::Ui, rect: Rect, level: i32, n: i32) {
    let width = (rect.width() - 4.0 * (n as f32 - 1.0)) / n as f32;
    for i in 0..n {
        let step = Rect::from_min_size(rect.min + vec2(i as f32 * (width + 4.0), 0.0), vec2(width, rect.height()));
        ui.painter().rect_filled(step, 3.0, if i < level { GOLD } else { theme::GRID });
    }
}

/// Widgets placed in a rect of the card, from the right or from the left.
pub(super) fn place<R>(ui: &mut egui::Ui, rect: Rect, from_right: bool, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let layout = if from_right { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) };
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(layout), add).inner
}

/// A number with − and + at the ends of `rect`. True when changed.
pub(super) fn number(ui: &mut egui::Ui, rect: Rect, value: &mut i64, range: std::ops::RangeInclusive<i64>, step: i64, prefix: &str, enabled: bool) -> bool {
    let (min, max) = (*range.start(), *range.end());
    let before = *value;
    // narrower in a small box, so that the value keeps its room
    let side = rect.height().min(rect.width() / 5.0);
    let sign = |ui: &mut egui::Ui, at: Rect, glyph: &str| {
        let text = egui::RichText::new(glyph).font(theme::bold(14.0)).color(if enabled { theme::TEXT } else { theme::MUTED });
        let button = egui::Button::new(text).fill(theme::CARD).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(6);
        ui.add_enabled_ui(enabled, |ui| {
            ui.spacing_mut().button_padding.x = 0.0;
            ui.put(at, button)
        })
        .inner
        .on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    };
    if sign(ui, Rect::from_min_size(rect.min, vec2(side, rect.height())), "−") {
        *value -= step;
    }
    if sign(ui, Rect::from_min_size(pos2(rect.right() - side, rect.top()), vec2(side, rect.height())), "+") {
        *value += step;
    }
    let field = Rect::from_min_max(pos2(rect.left() + side + 3.0, rect.top()), pos2(rect.right() - side - 3.0, rect.bottom()));
    ui.add_enabled_ui(enabled, |ui| {
        ui.spacing_mut().button_padding.x = 1.0;
        ui.put(field, egui::DragValue::new(value).range(min..=max).speed(step as f64 / 10.0).prefix(prefix))
    });
    *value = (*value).clamp(min, max);
    *value != before
}

/// A soft light behind the drawing.
fn glow(ui: &egui::Ui, center: egui::Pos2, radius: egui::Vec2) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, theme::ACCENT.gamma_multiply(0.30));
    const N: u32 = 48;
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + vec2(a.cos() * radius.x, a.sin() * radius.y), Color32::TRANSPARENT);
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    ui.painter().add(mesh);
}

/// A name in one line or two, and the size of its letters.
struct Name<'a> {
    lines: Vec<&'a str>,
    size: f32,
}

/// The two halves of a text with the longer one as short as it can be; the whole text when it is
/// one word.
fn halves(text: &str, measure: impl Fn(&str) -> f32) -> Vec<&str> {
    let cuts = text.match_indices(' ').map(|(i, _)| (&text[..i], &text[i + 1..]));
    let longer = |(a, b): &(&str, &str)| measure(a).max(measure(b));
    cuts.min_by(|a, b| longer(a).total_cmp(&longer(b))).map_or_else(|| vec![text], |(a, b)| vec![a, b])
}

/// A bold name in `width`: one line in the size `alone` when it fits; else two lines, in the
/// largest of the `sizes` that fits.
fn in_two_lines<'a>(ui: &egui::Ui, text: &'a str, width: f32, alone: f32, sizes: std::ops::RangeInclusive<f32>) -> Name<'a> {
    let measure = |text: &str, size: f32| ui.painter().layout_no_wrap(text.to_owned(), theme::bold(size), theme::TEXT).size().x;
    let (smallest, largest) = sizes.into_inner();
    if measure(text, alone) <= width {
        return Name { lines: vec![text], size: alone };
    }
    let mut size = largest;
    loop {
        let lines = halves(text, |part| measure(part, size));
        if size <= smallest || lines.iter().all(|part| measure(part, size) <= width) {
            return Name { lines, size };
        }
        size -= 1.0;
    }
}

/// The stadium: its drawing, its size and what it costs and brings.
#[allow(clippy::too_many_arguments)] // one card, drawn from the window's state
fn hero_card(ui: &mut egui::Ui, rect: Rect, s: &CareerScreen, club: ClubId, data: &ClubAssets, upkeep_total: i64, t: &Translator, files: &GameFiles) {
    let world = &s.career.world;
    let c = world.club(club);
    let Some(stadium) = c.stadium else { return };
    let st = world.stadium(stadium);
    card(ui, rect);
    let frame = Rect::from_min_size(rect.min + vec2(14.0, 9.0), vec2(372.0, rect.height() - 18.0));
    glow(ui, frame.center() + vec2(0.0, 10.0), vec2(200.0, rect.height() * 0.48));
    let image = egui::Image::new(files.stadium(ui.ctx(), &c.file_ref)).show_loading_spinner(false);
    if let Some(size) = image.load_and_calc_size(ui, frame.size()) {
        image.paint_at(ui, Rect::from_center_size(frame.center(), size));
    }
    let (left, right) = (frame.right() + 20.0, rect.right() - 18.0);
    let width = right - left;
    let top = rect.center().y - 88.0;
    // the arena as its level made it, above the limit, smaller in a low card; the pictures have
    // their top seventh empty, and the ground without works has none
    let floor = top + 64.0;
    let side = ARENA_PICTURE.min((floor - rect.top() - 2.0) / 0.86);
    let picture = Rect::from_min_max(pos2(right - side, floor - side), pos2(right, floor));
    let pictured = data.arena > 0 && widgets::paint_arena_level(ui.painter(), picture, data.arena);
    let arena_right = if pictured { picture.left() - 12.0 } else { right };
    let middle = top + 28.0;
    let level = t.text(&format!("assets-pillar-arena-level-{}", data.arena), None);
    let rows = in_two_lines(ui, &level, ARENA_NAME, 13.0, 13.0..=13.0);
    let caption = middle - (rows.lines.len() as f32 * 17.0 + 17.0) / 2.0 + 8.0;
    line(ui, pos2(arena_right, caption), Align2::RIGHT_CENTER, ARENA_NAME, &t.text("assets-arena-level", Some(&args([("level", data.arena.to_string())]))), theme::regular(12.0), theme::MUTED);
    for (i, text) in rows.lines.iter().enumerate() {
        line(ui, pos2(arena_right, caption + 18.0 + 17.0 * i as f32), Align2::RIGHT_CENTER, ARENA_NAME, text, theme::bold(13.0), theme::TEXT);
    }
    let hover = Rect::from_min_max(pos2(arena_right - ARENA_NAME, top), pos2(right, top + 58.0));
    ui.interact(hover, ui.scope_id().with("arena-level"), egui::Sense::hover()).on_hover_text(t.text(&format!("assets-pillar-arena-effect-{}", data.arena), None));
    let name_width = arena_right - ARENA_NAME - 18.0 - left;
    let name = in_two_lines(ui, &st.name, name_width, 26.0, 15.0..=21.0);
    for (i, text) in name.lines.iter().enumerate() {
        let y = middle + (i as f32 - (name.lines.len() as f32 - 1.0) / 2.0) * (name.size + 5.0);
        line(ui, pos2(left, y), Align2::LEFT_CENTER, name_width, text, theme::bold(name.size), Color32::WHITE);
    }
    let (seats, limit) = (st.capacity.iter().sum::<i32>(), sys::total_limit(world));
    line(ui, pos2(left, top + 72.0), Align2::LEFT_CENTER, width / 2.0, &t.text("assets-seats", Some(&args([("seats", format::thousands(t, seats as i64))]))), theme::bold(14.0), theme::TEXT);
    line(ui, pos2(right, top + 72.0), Align2::RIGHT_CENTER, width / 2.0, &t.text("assets-limit", Some(&args([("limit", format::thousands(t, limit as i64))]))), theme::regular(12.0), theme::MUTED);
    bar(ui, Rect::from_min_size(pos2(left, top + 86.0), vec2(width, 9.0)), seats as f32 / limit.max(1) as f32);
    let hover = Rect::from_min_max(pos2(left, top + 62.0), pos2(right, top + 97.0));
    ui.interact(hover, ui.scope_id().with("seats-limit"), egui::Sense::hover()).on_hover_text(t.text("assets-tip", None));
    let pitch = widgets::pitch_condition(t, st.condition);
    let pitch_color = match st.condition {
        ..=1 => GREEN,
        2 => theme::WARN,
        _ => theme::BAD,
    };
    let gate = sys::arena_gains(data.arena)[0];
    let modern = layout::current() == Layout::Modern;
    // the picture takes the room of the words
    let monthly = if modern { format::mi(t, upkeep_total) } else { t.text("assets-per-month", Some(&args([("amount", format::mi(t, upkeep_total))]))) };
    let facts = [
        ("assets-fact-pitch", pitch, pitch_color),
        ("assets-fact-upkeep", monthly, theme::TEXT),
        ("assets-fact-gate", format::percent(t, gate), if gate > 0.0 { GREEN } else { theme::TEXT }),
        ("assets-fact-cash", format::money_short(t, c.cash), if c.cash < 0 { theme::BAD } else { theme::TEXT }),
    ];
    let row = Rect::from_min_size(pos2(left, top + 116.0), vec2(width, 60.0));
    for (i, (caption, value, color)) in facts.iter().enumerate() {
        let inner = tile(ui, split(row, i, facts.len()), false).shrink2(vec2(0.0, 2.0));
        let width = fact(ui, inner, &t.text(caption, None), value, *color);
        let picture = |right: f32, size: f32| Rect::from_center_size(pos2(inner.right() - right, inner.center().y), vec2(size, size));
        match i {
            0 => {
                widgets::paint_pitch_condition(ui.painter(), picture(24.0, 52.0), st.condition);
            }
            1 if modern => {
                line(ui, inner.left_bottom() + vec2(width + 2.0, -1.5), Align2::LEFT_BOTTOM, 40.0, &t.text("assets-per-month-short", None), theme::regular(11.0), theme::MUTED);
                widgets::paint_upkeep(ui.painter(), picture(22.0, 54.0));
            }
            2 => {
                widgets::paint_gate(ui.painter(), picture(22.0, 54.0));
            }
            // the club's cash has the same icon in every screen
            3 if modern => widgets::paint_icon(ui.painter(), picture(20.0, 46.0), glyphs::CASH, theme::GOOD),
            _ => {}
        }
    }
    let cash = split(row, facts.len() - 1, facts.len());
    ui.interact(cash, ui.scope_id().with("cash"), egui::Sense::hover()).on_hover_text(format::money(t, c.cash));
}

/// The sectors: the seats of each, the ones to add and the works.
fn expansion_card(ui: &mut egui::Ui, rect: Rect, s: &mut CareerScreen, state: &mut AssetsState, club: ClubId, t: &Translator) {
    let world = &s.career.world;
    let Some(stadium) = world.club(club).stadium else { return };
    let current: [i32; 4] = std::array::from_fn(|i| world.stadium(stadium).capacity.get(i).copied().unwrap_or(0));
    let limits = sys::sector_limits(world);
    let room: [i64; 4] = std::array::from_fn(|i| (limits[i] - current[i]).max(0) as i64);
    let works = world.game.stadium_works.iter().find(|w| w.stadium == Some(stadium)).map(|w| w.until);
    let free = works.is_none() && room.iter().any(|&r| r > 0);
    let inner = card(ui, rect);
    let used = title(ui, inner, &t.text("assets-expansion-title", None));
    for i in 0..4 {
        let row = Rect::from_min_size(inner.min + vec2(0.0, 30.0 + i as f32 * 33.0), vec2(inner.width(), 28.0));
        let count = t.text("assets-sector-seats", Some(&args([("current", format::thousands(t, current[i] as i64)), ("limit", format::thousands(t, limits[i] as i64))])));
        let bar_right = row.right() - 164.0;
        let picture = Rect::from_min_size(pos2(row.left(), row.top() - 2.0), vec2(SECTOR_PICTURE, SECTOR_PICTURE));
        let left = if widgets::paint_sector(ui.painter(), picture, i) { picture.right() + SECTOR_GAP } else { row.left() };
        line(ui, pos2(left, row.top() + 8.0), Align2::LEFT_CENTER, 120.0, &t.text(SECTORS[i], None), theme::bold(13.0), theme::TEXT);
        line(ui, pos2(bar_right, row.top() + 8.0), Align2::RIGHT_CENTER, 160.0, &count, theme::regular(12.0), theme::MUTED);
        bar(ui, Rect::from_min_max(pos2(left, row.top() + 19.0), pos2(bar_right, row.top() + 24.0)), current[i] as f32 / limits[i].max(1) as f32);
        state.add[i] = state.add[i].min(room[i]);
        let step = if i == 3 { 50 } else { 500 };
        let field = Rect::from_min_max(pos2(row.right() - 144.0, row.top()), row.max);
        number(ui, field, &mut state.add[i], 0..=room[i], step.min(room[i].max(1)), "", works.is_none() && room[i] > 0);
    }
    // the works under way, or the cost of the seats picked
    let seats: i64 = state.add.iter().sum();
    let note = if let Some(until) = works {
        Some((t.text("assets-works-ongoing", Some(&args([("date", format::date_medium(t, &s.career.runtime.clock, until))]))), GREEN))
    } else if seats > 0 {
        let cost: i64 = 100_000 + (0..4).map(|i| sys::sector_cost(i, current[i], state.add[i] as i32)).sum::<i64>();
        let text = t.text("assets-budget", Some(&args([("seats", format::thousands(t, seats)), ("cost", format::money(t, cost)), ("days", sys::work_days(seats as i32).to_string())])));
        Some((text, if cost > world.club(club).cash { theme::BAD } else { theme::TEXT }))
    } else {
        None
    };
    if let Some((text, color)) = note {
        line(ui, pos2(inner.right(), inner.top() + 10.0), Align2::RIGHT_CENTER, inner.width() - used - 12.0, &text, theme::bold(12.0), color);
    }
    let buttons = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 32.0), inner.max);
    let start = place(ui, buttons, false, |ui| {
        if controls::button(ui, &t.text("assets-button-fill-max", None), controls::Kind::Secondary, free).clicked() {
            state.add = room;
        }
        controls::button(ui, &t.text("assets-button-start-works", None), controls::Kind::Primary, free && seats > 0).clicked()
    });
    if start {
        let add = state.add.map(|v| v as i32);
        act(s, state, club, t, t.text("assets-works-error-title", None), Action::Works, |m| m.start_stadium_expansion(club, add));
        if state.question.is_none() {
            state.add = [0; 4];
        }
    }
}

/// The arena's level and what the next one brings.
fn arena_card(ui: &mut egui::Ui, rect: Rect, s: &mut CareerScreen, state: &mut AssetsState, club: ClubId, data: &ClubAssets, t: &Translator) {
    let inner = card(ui, rect);
    title(ui, inner, &t.text("assets-arena-title", None));
    steps(ui, Rect::from_min_size(pos2(inner.right() - 116.0, inner.top() + 6.0), vec2(116.0, 8.0)), data.arena, MAX_LEVEL);
    let next = (data.arena + 1).min(MAX_LEVEL);
    let picture = Rect::from_min_size(inner.min + vec2(-3.0, 34.0), vec2(102.0, 102.0));
    let pictured = widgets::paint_arena_level(ui.painter(), picture, next);
    let left = if pictured { picture.right() + 6.0 } else { inner.left() };
    if data.arena >= MAX_LEVEL {
        line(ui, pos2(left, inner.top() + 44.0), Align2::LEFT_CENTER, inner.right() - left, &t.text("assets-pillar-max", None), theme::bold(13.0), GREEN);
        return;
    }
    let name = t.text(&format!("assets-pillar-arena-level-{next}"), None);
    line(ui, pos2(left, inner.top() + 42.0), Align2::LEFT_CENTER, inner.right() - left, &t.text("assets-arena-next", Some(&args([("level", next.to_string()), ("name", name)]))), theme::bold(13.0), theme::TEXT);
    // smaller beside the picture, or the gains of the last levels would not fit
    let (size, padding, gap) = if pictured { (11.0, 6.0, 5.0) } else { (12.0, 10.0, 8.0) };
    let mut x = left;
    for (key, gain) in ["assets-gain-gate", "assets-gain-crowd", "assets-gain-home"].iter().zip(sys::arena_gains(next)) {
        if gain <= 0.0 {
            continue;
        }
        let galley = ui.painter().layout_no_wrap(t.text(key, Some(&args([("gain", format::percent(t, gain))]))), theme::bold(size), GREEN);
        let chip = Rect::from_min_size(pos2(x, inner.top() + 62.0), galley.size() + vec2(2.0 * padding, 9.0));
        ui.painter().rect_filled(chip, chip.height() / 2.0, GREEN.gamma_multiply(0.16));
        ui.painter().galley(chip.min + vec2(padding, 4.5), galley, GREEN);
        x = chip.right() + gap;
    }
    let hover = Rect::from_min_max(pos2(inner.left(), inner.top() + 32.0), pos2(inner.right(), inner.top() + 88.0));
    ui.interact(hover, ui.scope_id().with("arena-next"), egui::Sense::hover()).on_hover_text(t.text(&format!("assets-pillar-arena-effect-{next}"), None));
    let row = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 32.0), inner.max);
    let cost = t.text("assets-arena-upkeep", Some(&args([("upkeep", format::mi(t, upkeep(Pillar::Arena, next)))])));
    line(ui, pos2(left, row.center().y), Align2::LEFT_CENTER, 260.0_f32.min(row.right() - left - 150.0), &cost, theme::regular(12.0), theme::MUTED);
    let label = t.text("assets-arena-button", Some(&args([("cost", format::mi(t, LEVEL_COST[next as usize]))])));
    if place(ui, row, true, |ui| controls::button(ui, &label, controls::Kind::Primary, true).clicked()) {
        act(s, state, club, t, t.text(pillar_key(Pillar::Arena), None), Action::Upgrade(Pillar::Arena), |m| m.upgrade_pillar(club, Pillar::Arena));
    }
}

/// The ticket prices: the suggested ones, or the player's. Not the mod's: a price counts as soon
/// as it is changed, without a button to save it.
fn prices_card(ui: &mut egui::Ui, rect: Rect, s: &mut CareerScreen, state: &mut AssetsState, club: ClubId, t: &Translator) {
    let Some(stadium) = s.career.world.club(club).stadium else { return };
    let inner = card(ui, rect);
    title(ui, inner, &t.text("assets-prices-title", None));
    let mut changed = place(ui, Rect::from_min_size(inner.min, vec2(inner.width(), 20.0)), true, |ui| {
        let label = ui.add(egui::Label::new(egui::RichText::new(t.text("assets-check-auto-prices", None)).size(13.0)).sense(egui::Sense::click()));
        let clicked = label.clicked() | crate::screens::menu::check(ui, state.auto, true).clicked();
        state.auto ^= clicked;
        clicked
    });
    if changed && state.auto {
        state.prices = neofoot_engine::stadium::default_prices(&s.career.world, 1, club).map(i64::from);
    }
    let row = Rect::from_min_max(inner.min + vec2(0.0, 32.0), inner.max - vec2(0.0, 42.0));
    for (i, key) in SECTORS.iter().enumerate() {
        let cell = tile(ui, split(row, i, 4), false);
        line(ui, cell.center_top() + vec2(0.0, 7.0), Align2::CENTER_CENTER, cell.width(), &t.text(key, None), theme::regular(12.0), theme::MUTED);
        let middle = cell.center() + vec2(0.0, 11.0);
        if state.auto {
            // the sector's picture before the price, the two centered; the field below takes the
            // whole tile and leaves no room for it
            let price = t.text("assets-price", Some(&args([("price", state.prices[i].to_string())])));
            let width = ui.painter().layout_no_wrap(price.clone(), theme::bold(19.0), theme::TEXT).size().x;
            let left = middle.x - (SECTOR_PICTURE + SECTOR_GAP + width) / 2.0;
            let picture = Rect::from_min_size(pos2(left, middle.y - SECTOR_PICTURE / 2.0), vec2(SECTOR_PICTURE, SECTOR_PICTURE));
            if widgets::paint_sector(ui.painter(), picture, i) {
                line(ui, pos2(picture.right() + SECTOR_GAP, middle.y), Align2::LEFT_CENTER, cell.width(), &price, theme::bold(19.0), theme::TEXT);
            } else {
                line(ui, middle, Align2::CENTER_CENTER, cell.width(), &price, theme::bold(19.0), theme::TEXT);
            }
        } else {
            let field = Rect::from_center_size(middle, vec2(cell.width() + 12.0, 26.0));
            changed |= number(ui, field, &mut state.prices[i], 1..=MAX_PRICE[i], 1, "$", true);
        }
    }
    if changed {
        let st = s.career.world.stadium_mut(stadium);
        st.automatic_prices = state.auto;
        if !state.auto {
            st.ticket_prices = state.prices.iter().map(|&p| p as i32).collect();
        } else {
            // the suggested prices everywhere
            super::prices::clear(&mut s.career.world, club);
        }
    }
    let row = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 32.0), inner.max);
    if place(ui, row, false, |ui| controls::wide_button(ui, &t.text("assets-prices-by-competition", None), controls::Kind::Secondary, true).clicked()) {
        state.competition_prices = Some(super::prices::rows(&s.career.world, club, t));
    }
}

/// The naming rights: what they ask for, the offers or the contract.
fn naming_card(ui: &mut egui::Ui, rect: Rect, s: &mut CareerScreen, state: &mut AssetsState, club: ClubId, data: &ClubAssets, t: &Translator) {
    let career = &mut s.career;
    let year = neofoot_systems::economy::year(&career.world);
    let inner = card(ui, rect);
    title(ui, inner, &t.text("assets-naming-title", None));
    let head = Rect::from_min_size(inner.min - vec2(0.0, 5.0), vec2(inner.width(), 32.0));
    let row = Rect::from_min_max(inner.min + vec2(0.0, 33.0), inner.max);
    if !data.naming_brand.is_empty() && year <= data.naming_until {
        let fine = career.systems.with(&mut career.world, &mut career.runtime, |m| m.naming_fine(club));
        let name = career.world.club(club).stadium.map(|st| career.world.stadium(st).name.clone()).unwrap_or_default();
        let income = t.text("assets-per-year", Some(&args([("amount", format::mi(t, data.naming_yearly))])));
        let facts = [("assets-naming-brand", data.naming_brand.clone(), theme::TEXT), ("assets-naming-until", data.naming_until.to_string(), theme::TEXT), ("assets-naming-income", income, GREEN)];
        for (i, (caption, value, color)) in facts.iter().enumerate() {
            fact(ui, tile(ui, split(row, i, facts.len()), false), &t.text(caption, None), value, *color);
        }
        let about = args([("name", name), ("original", data.stadium_base_name.clone())]);
        ui.interact(row, ui.scope_id().with("naming-contract"), egui::Sense::hover()).on_hover_text(t.text("assets-naming-active-2", Some(&about)));
        let fine_text = args([("fine", format::mi(t, fine))]);
        let cancel = place(ui, head, true, |ui| controls::button(ui, &t.text("assets-naming-cancel-button", Some(&fine_text)), controls::Kind::Secondary, true).clicked());
        if cancel {
            let text = t.text("assets-naming-cancel-confirm", Some(&args([("fine", format::mi(t, fine)), ("brand", data.naming_brand.clone()), ("original", data.stadium_base_name.clone())])));
            state.question = Some(modkit::confirm(t.text("assets-naming-cancel-title", None), text));
            state.pending = Some(Pending::EndNaming);
        }
        return;
    }
    if data.arena < NAMING_ARENA || data.marketing < NAMING_MARKETING {
        line(ui, head.right_center(), Align2::RIGHT_CENTER, 200.0, &t.text("assets-naming-locked", None), theme::bold(12.0), theme::MUTED);
        let needs = [("assets-naming-needs-arena", data.arena, NAMING_ARENA), ("assets-naming-needs-marketing", data.marketing, NAMING_MARKETING)];
        for (i, (key, level, goal)) in needs.into_iter().enumerate() {
            let cell = tile(ui, split(row, i, 2), false);
            let done = level >= goal;
            let picture = Rect::from_center_size(pos2(cell.left() + 18.0, cell.center().y), vec2(48.0, 48.0));
            let pictured = if i == 0 { widgets::paint_arena_level(ui.painter(), picture, goal) } else { widgets::paint_naming_marketing(ui.painter(), picture) };
            let left = if pictured { picture.right() + 8.0 } else { cell.left() };
            line(ui, pos2(left, cell.top()), Align2::LEFT_TOP, cell.right() - left - 50.0, &t.text(key, Some(&args([("level", goal)]))), theme::bold(13.0), if done { GREEN } else { theme::TEXT });
            line(ui, cell.right_top(), Align2::RIGHT_TOP, 50.0, &t.text("assets-naming-progress", Some(&args([("level", level.min(goal)), ("goal", goal)]))), theme::regular(12.0), theme::MUTED);
            steps(ui, Rect::from_min_max(pos2(left, cell.bottom() - 9.0), pos2(cell.right(), cell.bottom() - 3.0)), level.min(goal), goal);
        }
        return;
    }
    let offers: Vec<NamingOffer> = career.systems.with(&mut career.world, &mut career.runtime, |m| m.naming_offers(club));
    for (i, offer) in offers.iter().enumerate() {
        let brand = neofoot_model::brands::NAMING_BRANDS[offer.brand];
        let at = split(row, i, offers.len());
        let years = t.text("assets-naming-years", Some(&args([("years", offer.years)])));
        let fee = t.text("assets-naming-fee", Some(&args([("amount", format::mi(t, offer.signing_fee))])));
        let yearly = t.text("assets-per-year", Some(&args([("amount", format::mi(t, offer.yearly))])));
        let cell = tile(ui, at, state.offer == Some(i));
        let taken = line(ui, cell.right_top(), Align2::RIGHT_TOP, 50.0, &years, theme::regular(11.0), theme::MUTED);
        line(ui, cell.left_top(), Align2::LEFT_TOP, cell.width() - taken - 4.0, brand, theme::bold(12.0), theme::TEXT);
        let taken = line(ui, cell.right_bottom(), Align2::RIGHT_BOTTOM, cell.width() / 2.0, &yearly, theme::bold(11.0), GREEN);
        line(ui, cell.left_bottom(), Align2::LEFT_BOTTOM, cell.width() - taken - 4.0, &fee, theme::regular(11.0), theme::MUTED);
        let about = t.text("assets-naming-offer-name", Some(&args([("stadium", offer.stadium_name.clone()), ("brand", brand.to_owned())])));
        let profile = t.text(&format!("assets-naming-profile-{}", offer.years), None);
        let pick = ui.interact(at, ui.scope_id().with(("naming-offer", i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if pick.on_hover_text(format!("{about}\n{fee} · {yearly}\n{profile}")).clicked() {
            state.offer = Some(i);
        }
    }
    let picked = state.offer.and_then(|i| offers.get(i));
    if place(ui, head, true, |ui| controls::button(ui, &t.text("assets-button-sign", None), controls::Kind::Primary, picked.is_some()).clicked())
        && let Some(offer) = picked.cloned()
    {
        state.offer = None;
        act(s, state, club, t, t.text("assets-naming-error-title", None), Action::Naming, |m| m.sign_naming(club, &offer));
    }
}

#[cfg(test)]
mod tests {
    use super::halves;

    #[test]
    fn a_long_name_breaks_where_its_two_lines_are_the_most_even() {
        let split = |text| halves(text, |part| part.chars().count() as f32);
        assert_eq!(split("Stadium of the Northern Example"), ["Stadium of the", "Northern Example"]);
        assert_eq!(split("Example Ground"), ["Example", "Ground"]);
        assert_eq!(split("Exemplão"), ["Exemplão"]);
        assert_eq!(split(""), [""]);
    }
}
