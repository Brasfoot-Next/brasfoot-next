//! The tabs and buttons every screen uses, one look for the whole app. The awards ceremony is the
//! reference: the active tab in gold, the main action in the accent, the others as cards. Text is
//! always the same weight, so nothing changes width when a tab is picked or hovered.

use eframe::egui::{self, Color32, Stroke, vec2};

use crate::screens::modkit::GOLD;
use crate::theme;

/// What a button is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The main action of a window or page (Fechar, Continuar, Iniciar Jogo).
    Primary,
    /// Any other action.
    Secondary,
    /// Something already done that can still be changed (the team set for an online round).
    Done,
}

/// A button: `Primary` in the accent, `Secondary` as a card with a border.
pub fn button(ui: &mut egui::Ui, text: &str, kind: Kind, enabled: bool) -> egui::Response {
    button_sized(ui, text, kind, enabled, 120.0)
}

/// A compact button sized to its label (used for top-left back links).
pub fn compact_button(ui: &mut egui::Ui, text: &str, kind: Kind, enabled: bool) -> egui::Response {
    button_sized(ui, text, kind, enabled, 0.0)
}

/// A secondary button with an icon (`glyphs`) before its text, as wide as both.
pub fn icon_button(ui: &mut egui::Ui, glyph: &str, text: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::bold(12.5), theme::TEXT);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 53.0, 30.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    let hover = crate::motion::toward(ui.ctx(), response.id, response.hovered(), crate::motion::HOVER);
    ui.painter().rect(rect, 8.0, crate::motion::mix(theme::CARD, theme::HOVER, hover), Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    let icon = egui::Rect::from_center_size(egui::pos2(rect.left() + 22.0, rect.center().y), vec2(18.0, 18.0));
    crate::screens::widgets::paint_icon(ui.painter(), icon, glyph, theme::ACCENT);
    ui.painter().galley(egui::pos2(rect.left() + 39.0, rect.center().y - galley.size().y / 2.0), galley, theme::TEXT);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A button as wide as the space it is in (the options of a choice).
pub fn wide_button(ui: &mut egui::Ui, text: &str, kind: Kind, enabled: bool) -> egui::Response {
    let width = ui.available_width();
    button_sized(ui, text, kind, enabled, width)
}

/// The − and + of a number field, as small secondary buttons.
pub fn stepper(ui: &mut egui::Ui, glyph: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(egui::RichText::new(glyph).font(theme::bold(15.0)).color(if enabled { theme::TEXT } else { theme::MUTED }))
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(8)
        .min_size(vec2(32.0, 32.0));
    let response = ui.add_enabled(enabled, button);
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

fn button_sized(ui: &mut egui::Ui, text: &str, kind: Kind, enabled: bool, width: f32) -> egui::Response {
    let primary = kind == Kind::Primary;
    let done = kind == Kind::Done && enabled;
    let color = match (enabled, primary) {
        (false, _) => theme::MUTED,
        (true, true) => Color32::WHITE,
        (true, false) if done => theme::GOOD,
        (true, false) => theme::TEXT,
    };
    let border = if done { theme::GOOD } else { theme::BORDER };
    let button = egui::Button::new(egui::RichText::new(text).font(theme::bold(13.0)).color(color))
        .fill(if primary && enabled { theme::ACCENT } else { theme::CARD })
        .stroke(if primary && enabled { Stroke::NONE } else { Stroke::new(1.0, border) })
        .corner_radius(8)
        .min_size(vec2(width, 32.0))
        .wrap_mode(egui::TextWrapMode::Extend);
    let response = ui.add_enabled(enabled, button);
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

/// A tab: gold when active. A disabled one explains why on hover (`not_ported`).
pub fn tab(ui: &mut egui::Ui, text: &str, active: bool, enabled: bool, not_ported: &str) -> egui::Response {
    tab_sized(ui, text, active, enabled, not_ported, 0.0)
}

fn tab_sized(ui: &mut egui::Ui, text: &str, active: bool, enabled: bool, not_ported: &str, width: f32) -> egui::Response {
    let (fill, color) = if active { (GOLD, theme::HEADER) } else { (theme::CARD, if enabled { theme::TEXT } else { theme::MUTED }) };
    let button = egui::Button::new(egui::RichText::new(text).font(theme::bold(12.0)).color(color))
        .fill(fill)
        .corner_radius(6)
        .min_size(vec2(width, 28.0))
        .wrap_mode(egui::TextWrapMode::Extend);
    let response = ui.add_enabled(enabled, button);
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else if not_ported.is_empty() {
        response
    } else {
        response.on_disabled_hover_text(not_ported)
    }
}

/// A row of tabs; the index clicked, if any.
pub fn tabs(ui: &mut egui::Ui, names: &[String], active: usize) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, name) in names.iter().enumerate() {
            if tab(ui, name, i == active, true, "").clicked() && i != active {
                clicked = Some(i);
            }
        }
    });
    clicked
}

/// Every choice of `segmented` is as wide as the widest, so the row keeps its size.
fn segment_width(ui: &egui::Ui, choices: &[String]) -> f32 {
    let widest = choices.iter().map(|c| ui.painter().layout_no_wrap(c.clone(), theme::bold(12.0), Color32::WHITE).size().x).fold(0.0, f32::max);
    (widest + 20.0).max(96.0)
}

/// The width `segmented` takes with these choices.
pub fn segmented_width(ui: &egui::Ui, choices: &[String]) -> f32 {
    segment_width(ui, choices) * choices.len() as f32 + 4.0 * (choices.len() as f32 - 1.0)
}

/// Choices side by side, one on (an option of a form): tabs of equal width. The index clicked.
pub fn segmented(ui: &mut egui::Ui, choices: &[String], selected: usize) -> Option<usize> {
    let mut clicked = None;
    let width = segment_width(ui, choices);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, text) in choices.iter().enumerate() {
            if tab_sized(ui, text, i == selected, true, "", width).clicked() && i != selected {
                clicked = Some(i);
            }
        }
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a widget is at rest, under the mouse and pressed.
    fn rects(add: fn(&mut egui::Ui) -> egui::Response) -> [egui::Rect; 3] {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
        let mut time = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.5;
            let mut rect = egui::Rect::NOTHING;
            let input = egui::RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| rect = add(ui).rect);
            out.textures_delta.clear();
            rect
        };
        frame(vec![]);
        let rest = frame(vec![]);
        let pos = rest.center();
        frame(vec![egui::Event::PointerMoved(pos)]);
        let hovered = frame(vec![]);
        frame(vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }]);
        [rest, hovered, frame(vec![])]
    }

    #[test]
    fn a_button_keeps_its_size_under_the_mouse_and_pressed() {
        let widgets: [(&str, fn(&mut egui::Ui) -> egui::Response); 6] = [
            ("primary", |ui| compact_button(ui, "Um texto comprido de exemplo", Kind::Primary, true)),
            ("secondary", |ui| compact_button(ui, "Um texto comprido de exemplo", Kind::Secondary, true)),
            ("stepper", |ui| stepper(ui, "+", true)),
            ("tab", |ui| tab(ui, "Um texto comprido de exemplo", false, true, "")),
            ("plain", |ui| ui.button("Exemplo")),
            ("outlined", |ui| ui.add(egui::Button::new("Exemplo").stroke(Stroke::new(1.0, theme::BORDER)))),
        ];
        for (name, add) in widgets {
            let [rest, hovered, pressed] = rects(add);
            assert_eq!(rest, hovered, "{name} under the mouse");
            assert_eq!(rest, pressed, "{name} pressed");
        }
    }
}
