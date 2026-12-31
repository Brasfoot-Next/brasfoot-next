//! The button of what the club pays for in "Estádio e Patrimônio": the action and, in a part of
//! its own, the price. Not in the original, whose button is on even when the cash is short and
//! only complains after the click.

use std::sync::Arc;

use neofoot_i18n::{Translator, args};
use eframe::egui::{self, Color32, CornerRadius, Rect, Stroke, pos2, vec2};

use crate::layout::{self, Layout};
use crate::screens::modkit::{GOLD, GREEN};
use crate::screens::widgets;
use crate::{format, glyphs, motion, theme};

/// The part of the price, a shade under the accent.
const PRICE: Color32 = Color32::from_rgb(0x2c, 0x67, 0xcf);

/// The texts of the button laid out, and its measures.
struct Fitted {
    label: Arc<egui::Galley>,
    price: Option<Arc<egui::Galley>>,
    padding: f32,
    /// The side of the money's picture, 0 without it.
    icon: f32,
    /// The widths of the two parts.
    action: f32,
    part: f32,
}

impl Fitted {
    /// Tighter when the button would not fit in `room`, so the money's picture stays.
    fn new(painter: &egui::Painter, text: &str, color: Color32, price: Option<(String, Color32)>, lock: bool, pictured: bool, room: f32) -> Fitted {
        let lay = |size: f32, padding: f32, icon: f32| {
            let label = painter.layout_no_wrap(text.to_owned(), theme::bold(size), color);
            let price = price.clone().map(|(text, color)| painter.layout_no_wrap(text, theme::bold(size), color));
            let icon = if pictured { icon } else { 0.0 };
            let action = label.size().x + 2.0 * padding + if lock { LOCK } else { 0.0 };
            let part = price.as_ref().map_or(0.0, |p| p.size().x + 2.0 * padding.min(10.0) + if pictured { icon + 5.0 } else { 0.0 });
            Fitted { label, price, padding, icon, action, part }
        };
        let wide = lay(13.0, if color == Color32::WHITE { 16.0 } else { 10.0 }, 22.0);
        if wide.action + wide.part <= room { wide } else { lay(12.0, 7.0, 18.0) }
    }
}

/// The padlock and the space after it.
const LOCK: f32 = 20.0;

/// What the button says beside the price.
pub(super) enum Offer {
    /// The club can pay: the action.
    Open(String),
    /// Something else comes first.
    Locked(String),
    /// Bought already.
    Done(String),
    /// Not now, whatever the cash.
    Off(String),
}

/// What the cash lacks for `cost`, up to the next tenth of a million, as the prices are shown.
fn missing(cash: i64, cost: i64) -> Option<i64> {
    const STEP: i64 = 100_000;
    let short = cost - cash;
    (short > 0).then(|| (short + STEP - 1) / STEP * STEP)
}

/// The button from its middle right point, `height` tall, and whether it was clicked. The `bill`
/// is the cost and the cash the club has; without it there is no part of the price. It is
/// tighter when it would not fit in `room`.
pub(super) fn show(ui: &egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, right: egui::Pos2, (room, height): (f32, f32), offer: Offer, bill: Option<(i64, i64)>, t: &Translator) -> (Rect, bool) {
    let mut lock = false;
    let mut open = false;
    let (text, color) = match offer {
        Offer::Open(action) => match bill.and_then(|(cost, cash)| missing(cash, cost)) {
            Some(short) => (t.text("assets-price-missing", Some(&args([("amount", format::mi(t, short))]))), theme::TEXT_RED),
            None => {
                open = true;
                (action, Color32::WHITE)
            }
        },
        Offer::Locked(why) => {
            lock = true;
            (why, GOLD)
        }
        Offer::Done(text) => (text, GREEN),
        Offer::Off(text) => (text, theme::MUTED),
    };
    let painter = ui.painter();
    let pictured = bill.is_some() && layout::current() == Layout::Modern;
    let Fitted { label, price, padding, icon, action, part } = Fitted::new(painter, &text, color, bill.map(|(cost, _)| (format::mi(t, cost), if open { Color32::WHITE } else { theme::MUTED })), lock, pictured, room);
    let width = action + part;
    let rect = Rect::from_min_size(pos2(right.x - width, right.y - height / 2.0), vec2(width, height));

    let sense = if open { egui::Sense::click() } else { egui::Sense::hover() };
    let response = ui.interact(rect, ui.scope_id().with(("price-button", id)), sense);
    let spoken = price.as_ref().map_or_else(|| text.clone(), |price| format!("{text} {}", price.text()));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, open, &spoken));
    let hovered = if open { motion::toward(ui.ctx(), response.id, response.hovered() || response.has_focus(), motion::HOVER) } else { 0.0 };
    let lit = |color| motion::mix(color, Color32::WHITE, 0.12 * hovered);

    painter.rect_filled(rect, 8.0, if open { lit(theme::ACCENT) } else { theme::PANEL });
    if let Some(price) = price {
        let area = rect.with_min_x(rect.right() - part);
        painter.rect_filled(area, CornerRadius { nw: 0, sw: 0, ne: 8, se: 8 }, if open { lit(PRICE) } else { theme::HEADER });
        let margin = padding.min(10.0);
        if icon > 0.0 {
            let at = Rect::from_center_size(pos2(area.left() + margin + icon / 2.0, area.center().y), vec2(icon, icon));
            widgets::paint_icon_picture(painter, at, glyphs::CASH, theme::GOOD);
        }
        painter.galley(pos2(area.right() - margin - price.size().x, area.center().y - price.size().y / 2.0), price, theme::MUTED);
    }
    if !open {
        painter.rect_stroke(rect, 8.0, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    }
    let mut left = rect.left() + padding;
    if lock {
        widgets::paint_icon(painter, Rect::from_center_size(pos2(left + 7.0, rect.center().y), vec2(16.0, 16.0)), glyphs::LOCK, GOLD);
        left += LOCK;
    }
    painter.galley(pos2(left, rect.center().y - label.size().y / 2.0), label, color);
    let clicked = open && response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    (rect, clicked)
}

#[cfg(test)]
mod tests {
    use super::missing;

    #[test]
    fn what_the_cash_lacks_is_never_shown_as_nothing() {
        assert_eq!(missing(35_000_000, 35_000_000), None);
        assert_eq!(missing(40_000_000, 35_000_000), None);
        assert_eq!(missing(15_000_000, 35_000_000), Some(20_000_000));
        assert_eq!(missing(34_999_999, 35_000_000), Some(100_000));
        assert_eq!(missing(-2_000_000, 15_000_000), Some(17_000_000));
    }
}
