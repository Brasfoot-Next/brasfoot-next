//! The card of a pillar of "Estádio e Patrimônio" in the modern layout: its level with the drawing,
//! what it gives and what the next one brings, and the five levels in a row. Not in the original,
//! which lists the levels as texts (the classic layout keeps that).

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::ClubId;
use neofoot_model::mods::Pillar;
use neofoot_systems::assets::{LEVEL_COST, MAX_LEVEL};
use eframe::egui::{self, Align2, Rect, pos2, vec2};

use super::stadium_tab::{card, line, place, split, steps, title};
use super::{Action, AssetsState, act, pillar_key, upkeep};
use crate::screens::career::CareerScreen;
use crate::screens::modkit::{GOLD, GREEN};
use crate::screens::{controls, widgets};
use crate::{format, glyphs, theme};

/// The heights inside the card, but for the drawing's, which takes what is left.
const ROW: f32 = 26.0;
const NEXT: f32 = 40.0;
const LEVELS: f32 = 86.0;

/// A line of the table: what it is, with the level of today and with the next one, and whether
/// the next one is a gain.
pub(super) struct Gain {
    pub caption: String,
    pub now: String,
    pub next: String,
    pub better: bool,
}

/// In the place of the button, why the level can't be built yet: brighter than a button off, as
/// it is there to be read.
fn locked(ui: &egui::Ui, rect: Rect, text: &str) {
    ui.painter().rect(rect, 8.0, theme::PANEL, egui::Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::bold(13.0), GOLD);
    let left = rect.center().x - (galley.size().x + 22.0) / 2.0;
    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(left + 8.0, rect.center().y), vec2(16.0, 16.0)), glyphs::LOCK, GOLD);
    ui.painter().galley(pos2(left + 22.0, rect.center().y - galley.size().y / 2.0), galley, GOLD);
}

/// The level beside the club's in the table: the one looked at, or the next one to build.
fn compared(level: i32, viewed: Option<i32>) -> Option<i32> {
    viewed.or_else(|| (level < MAX_LEVEL).then_some(level + 1))
}

/// `gains` tells what changes between two levels; the upkeep is added here.
#[allow(clippy::too_many_arguments)] // the window's state, drawn by its tabs
pub(super) fn show(ui: &mut egui::Ui, rect: Rect, s: &mut CareerScreen, state: &mut AssetsState, club: ClubId, (pillar, level): (Pillar, i32), gains: impl FnOnce(&Translator, i32, i32) -> Vec<Gain>, t: &Translator) {
    let key = pillar_key(pillar);
    let name = |level: i32| t.text(&format!("{key}-level-{level}"), None);
    let about = |level: i32| {
        let upkeep = format::mi(t, upkeep(pillar, level));
        t.text("assets-level-description", Some(&args([("description", t.text(&format!("{key}-effect-{level}"), None)), ("upkeep", upkeep)])))
    };
    let inner = card(ui, rect);
    title(ui, inner, &t.text(&format!("{key}-title"), None));
    let viewed = state.viewed[pillar as usize].filter(|&v| v != level);
    let shown = viewed.unwrap_or(level);
    let other = compared(level, viewed);
    let next = other.unwrap_or(level);
    let mut rows = gains(t, level, next);
    let monthly = |level: i32| format::mi(t, upkeep(pillar, level));
    rows.push(Gain { caption: t.text("assets-pillar-upkeep", None), now: monthly(level), next: monthly(next), better: false });

    // from the bottom up, and the drawing takes the rest
    let strip = Rect::from_min_max(pos2(inner.left(), inner.bottom() - LEVELS), inner.max);
    let next_row = Rect::from_min_size(pos2(inner.left(), strip.top() - 18.0 - NEXT), vec2(inner.width(), NEXT));
    let table = Rect::from_min_max(pos2(inner.left(), next_row.top() - 8.0 - ROW * (rows.len() + 1) as f32), pos2(inner.right(), next_row.top() - 8.0));
    let hero = Rect::from_min_max(inner.min + vec2(0.0, 22.0), pos2(inner.right(), table.top()));
    let side = hero.height().min(150.0);
    let picture = Rect::from_center_size(pos2(inner.left() + 75.0, hero.center().y), vec2(side, side));
    widgets::paint_pillar_level(ui, picture, pillar, shown, true);
    // the drawing stands on the lower part of its square
    let (left, middle) = (inner.left() + 166.0, hero.center().y + 14.0);
    let of = t.text("assets-pillar-level", Some(&args([("level", shown)])));
    // a long name takes a second line, and what is around it makes room
    let words = ui.painter().layout(name(shown), theme::bold(16.0), theme::TEXT, inner.right() - left);
    let half = words.size().y / 2.0;
    line(ui, pos2(left, middle - 16.0 - half), Align2::LEFT_CENTER, inner.right() - left, &of, theme::regular(12.0), theme::MUTED);
    ui.painter().galley(pos2(left, middle - 4.0 - half), words, theme::TEXT);
    steps(ui, Rect::from_min_size(pos2(left, middle + 8.0 + half), vec2(150.0, 6.0)), level, MAX_LEVEL);
    ui.interact(hero, ui.scope_id().with(("pillar", key)), egui::Sense::hover()).on_hover_text(about(shown));

    // the last level has nothing to compare with
    let columns = [table.right() - if other.is_none() { 10.0 } else { 150.0 }, table.right() - 10.0];
    line(ui, pos2(columns[0], table.top() + ROW / 2.0), Align2::RIGHT_CENTER, 120.0, &t.text("assets-pillar-today", None), theme::regular(11.0), theme::MUTED);
    if let Some(other) = other {
        let title = t.text("assets-pillar-next", Some(&args([("level", other)])));
        line(ui, pos2(columns[1], table.top() + ROW / 2.0), Align2::RIGHT_CENTER, 120.0, &title, theme::regular(11.0), theme::MUTED);
    }
    for (i, gain) in rows.iter().enumerate() {
        let row = Rect::from_min_size(table.min + vec2(0.0, ROW * (i + 1) as f32), vec2(table.width(), ROW));
        if i % 2 == 0 {
            ui.painter().rect_filled(row, 4.0, theme::PANEL);
        }
        let middle = row.center().y;
        line(ui, pos2(row.left() + 10.0, middle), Align2::LEFT_CENTER, 180.0, &gain.caption, theme::regular(13.0), theme::MUTED);
        line(ui, pos2(columns[0], middle), Align2::RIGHT_CENTER, 140.0, &gain.now, theme::bold(13.0), theme::TEXT);
        if other.is_some() {
            line(ui, pos2(columns[1], middle), Align2::RIGHT_CENTER, 130.0, &gain.next, theme::bold(13.0), if gain.better && next > level { GREEN } else { theme::TEXT });
        }
    }

    let mut upgrade = false;
    if let Some(other) = other {
        // one level at a time
        let ready = other == level + 1;
        let cost = args([("cost", format::mi(t, LEVEL_COST[other as usize]))]);
        let (caption, color) = if other < level {
            (t.text("assets-pillar-done", None), GREEN)
        } else if ready {
            (t.text("assets-pillar-next-title", None), theme::MUTED)
        } else {
            (t.text("assets-pillar-cost", Some(&cost)), theme::MUTED)
        };
        let mut width = next_row.width();
        if other > level {
            let side = if ready { 150.0 } else { 205.0 };
            let button = Rect::from_min_size(pos2(next_row.right() - side, next_row.center().y - 16.0), vec2(side, 32.0));
            if ready {
                let label = t.text("assets-arena-button", Some(&cost));
                upgrade = place(ui, button, true, |ui| controls::wide_button(ui, &label, controls::Kind::Primary, true).clicked());
            } else {
                locked(ui, button, &t.text("assets-pillar-needs", Some(&args([("level", other - 1)]))));
            }
            width -= side + 10.0;
        }
        line(ui, next_row.left_center() - vec2(0.0, 10.0), Align2::LEFT_CENTER, width, &caption, theme::regular(11.0), color);
        line(ui, next_row.left_center() + vec2(0.0, 8.0), Align2::LEFT_CENTER, width, &name(other), theme::bold(13.0), theme::TEXT);
    } else {
        line(ui, next_row.left_center(), Align2::LEFT_CENTER, next_row.width(), &t.text("assets-pillar-max", None), theme::bold(13.0), GREEN);
    }

    let edge = strip.top() - 9.0;
    ui.painter().hline(strip.x_range(), edge, egui::Stroke::new(1.0, theme::BORDER));
    for i in 1..=MAX_LEVEL {
        let cell = split(strip, i as usize - 1, MAX_LEVEL as usize);
        if i == level {
            ui.painter().rect_filled(cell, 8.0, theme::SELECTION);
        }
        let at = ui.interact(cell, ui.scope_id().with(("pillar", key, i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if viewed == Some(i) {
            ui.painter().rect_stroke(cell, 8.0, egui::Stroke::new(2.0, theme::ACCENT), egui::StrokeKind::Inside);
        } else if at.hovered() && i != level {
            ui.painter().rect_filled(cell, 8.0, theme::HOVER);
        }
        let picture = Rect::from_center_size(cell.center_top() + vec2(0.0, 35.0), vec2(64.0, 64.0));
        widgets::paint_pillar_level(ui, picture, pillar, i, i <= level || viewed == Some(i));
        let (text, color) = if i < level {
            (t.text("assets-pillar-done", None), GREEN)
        } else if i == level {
            (t.text("assets-pillar-current", None), theme::TEXT)
        } else {
            (format::mi(t, LEVEL_COST[i as usize]), if i == level + 1 { GOLD } else { theme::MUTED })
        };
        line(ui, cell.center_bottom() - vec2(0.0, 11.0), Align2::CENTER_CENTER, cell.width(), &text, theme::bold(11.0), color);
        let title = t.text("assets-level-item", Some(&args([("level", i.to_string()), ("name", name(i))])));
        // a second click goes back to the club's level
        if at.on_hover_text(format!("{title}\n{}", about(i))).clicked() {
            state.viewed[pillar as usize] = (viewed != Some(i) && i != level).then_some(i);
        }
    }
    if upgrade {
        state.viewed[pillar as usize] = None;
        act(s, state, club, t, t.text(key, None), Action::Upgrade(pillar), |m| m.upgrade_pillar(club, pillar));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_looked_at_takes_the_place_of_the_next_one() {
        assert_eq!(compared(1, None), Some(2));
        assert_eq!(compared(1, Some(4)), Some(4));
        assert_eq!(compared(MAX_LEVEL, None), None);
        assert_eq!(compared(MAX_LEVEL, Some(2)), Some(2));
    }
}
