//! The button of what the club pays for in "Estádio e Patrimônio": the action and, in a part of
//! its own, the price. Not in the original, whose button is on even when the cash is short and
//! only complains after the click.

use neofoot_i18n::{Translator, args};
use eframe::egui::{self, Color32, CornerRadius, Rect, Stroke, pos2, vec2};

use crate::layout::{self, Layout};
use crate::screens::modkit::{GOLD, GREEN};
use crate::screens::widgets;
use crate::{format, glyphs, motion, theme};

/// The part of the price, a shade under the accent.
const PRICE: Color32 = Color32::from_rgb(0x2c, 0x67, 0xcf);
const ICON: f32 = 22.0;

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
/// is the cost and the cash the club has; without it there is no part of the price. The money's
/// picture goes when the button would not fit in
/// `room`.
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
    let label = painter.layout_no_wrap(text.clone(), theme::bold(13.0), color);
    let price = bill.map(|(cost, _)| painter.layout_no_wrap(format::mi(t, cost), theme::bold(13.0), if open { Color32::WHITE } else { theme::MUTED }));
    let padding = if open { 16.0 } else { 10.0 };
    let action_width = label.size().x + 2.0 * padding + if lock { 20.0 } else { 0.0 };
    let price_width = |icon: bool| price.as_ref().map_or(0.0, |p| p.size().x + 20.0 + if icon { ICON + 5.0 } else { 0.0 });
    let icon = price.is_some() && layout::current() == Layout::Modern && action_width + price_width(true) <= room;
    let price_width = price_width(icon);
    let width = action_width + price_width;
    let rect = Rect::from_min_size(pos2(right.x - width, right.y - height / 2.0), vec2(width, height));

    let sense = if open { egui::Sense::click() } else { egui::Sense::hover() };
    let response = ui.interact(rect, ui.scope_id().with(("price-button", id)), sense);
    let spoken = price.as_ref().map_or_else(|| text.clone(), |price| format!("{text} {}", price.text()));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, open, &spoken));
    let hovered = if open { motion::toward(ui.ctx(), response.id, response.hovered() || response.has_focus(), motion::HOVER) } else { 0.0 };
    let lit = |color| motion::mix(color, Color32::WHITE, 0.12 * hovered);

    painter.rect_filled(rect, 8.0, if open { lit(theme::ACCENT) } else { theme::PANEL });
    if let Some(price) = price {
        let part = rect.with_min_x(rect.right() - price_width);
        painter.rect_filled(part, CornerRadius { nw: 0, sw: 0, ne: 8, se: 8 }, if open { lit(PRICE) } else { theme::HEADER });
        if icon {
            let at = Rect::from_center_size(pos2(part.left() + 10.0 + ICON / 2.0, part.center().y), vec2(ICON, ICON));
            widgets::paint_icon_picture(painter, at, glyphs::CASH, theme::GOOD);
        }
        painter.galley(pos2(part.right() - 10.0 - price.size().x, part.center().y - price.size().y / 2.0), price, theme::MUTED);
    }
    if !open {
        painter.rect_stroke(rect, 8.0, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    }
    let mut left = rect.left() + padding;
    if lock {
        widgets::paint_icon(painter, Rect::from_center_size(pos2(left + 7.0, rect.center().y), vec2(16.0, 16.0)), glyphs::LOCK, GOLD);
        left += 20.0;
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
