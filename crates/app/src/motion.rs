//! The modern touch over the game's screens: short eased transitions for hover, selection,
//! dialogs and content that changes. Animations ask for the frames they need and nothing more.

use eframe::egui::{self, Color32, Id};

/// How long the transitions take, in seconds.
pub const HOVER: f32 = 0.0;
pub const SELECT: f32 = 0.0;
pub const DIALOG: f32 = 0.16;
pub const CONTENT: f32 = 0.22;

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// 0 to 1 towards `on`, eased.
pub fn toward(ctx: &egui::Context, id: Id, on: bool, seconds: f32) -> f32 {
    if seconds <= 0.0 {
        return if on { 1.0 } else { 0.0 };
    }
    ctx.animate_bool_with_time_and_easing(id, on, seconds, ease_out)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

/// 0 to 1 since `key` last changed under `id`: content that was swapped fades in.
pub fn since_change(ctx: &egui::Context, id: Id, key: u64, seconds: f32) -> f32 {
    let now = ctx.input(|i| i.time);
    let started = ctx.data_mut(|d| {
        let entry = d.get_temp_mut_or_insert_with(id, || (key, f64::NEG_INFINITY));
        if entry.0 != key {
            *entry = (key, now);
        }
        entry.1
    });
    let t = ((now - started) as f32 / seconds).clamp(0.0, 1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease_out(t)
}

/// The room between a dialog's edge and its content, the same on every side of every dialog.
pub const DIALOG_MARGIN: i8 = 16;

// Not in the original: modkit overlays (confirmations / choices) sit above a parent `dialog`.
// Recording the frame they stay open stops the parent dialog from closing on Esc or a stray click.
const OVERLAY_FRAME_KEY: &str = "motion-overlay-frame";

pub fn mark_overlay(ctx: &egui::Context) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(Id::unique(OVERLAY_FRAME_KEY), frame));
}

fn overlay_active(ctx: &egui::Context) -> bool {
    let now = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<u64>(Id::unique(OVERLAY_FRAME_KEY))).is_some_and(|f| now.saturating_sub(f) <= 1)
}

/// The size of a dialog's content. Not in the original, where every dialog has its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DialogSize {
    /// Confirmations, critical warnings, errors when saving: as tall as its content, never scrolled.
    Alert,
    /// A decision, a quick form or a short list of one column: as tall as its content, scrolled
    /// only when that is more than it holds.
    Small,
    /// Reports, screens with tabs, two columns or tables of a few columns: the middle scrolls
    /// between a title and buttons that stay.
    Medium,
    /// The screens to work in: the pitch, three columns, filters and a wide table. Each panel
    /// scrolls on its own.
    Large,
    /// The dialogs not yet on one of the sizes above.
    Own(egui::Vec2),
}

impl DialogSize {
    /// The width and the height, the most it can have when it follows the content.
    pub fn size(self) -> egui::Vec2 {
        match self {
            DialogSize::Alert => egui::vec2(420.0, 420.0),
            DialogSize::Small => egui::vec2(540.0, 640.0),
            DialogSize::Medium => egui::vec2(980.0, 680.0),
            DialogSize::Large => egui::vec2(1260.0, 780.0),
            DialogSize::Own(size) => size,
        }
    }

    fn follows_content(self) -> bool {
        matches!(self, DialogSize::Alert | DialogSize::Small)
    }
}

impl From<egui::Vec2> for DialogSize {
    fn from(size: egui::Vec2) -> Self {
        DialogSize::Own(size)
    }
}

/// A modal dialog of the game (the original's are modal `JDialog`s): it fades and grows in
/// over a dimmed screen, and fades out after `open` turns false. Esc closes it.
pub fn dialog(ctx: &egui::Context, name: &str, open: &mut bool, size: impl Into<DialogSize>, frame: egui::Frame, content: impl FnOnce(&mut egui::Ui, &mut bool)) {
    let id = Id::unique(("dialog", name));
    let t = toward(ctx, id, *open, DIALOG);
    if t <= 0.0 {
        return;
    }
    let overlay = overlay_active(ctx);
    let screen = ctx.content_rect();
    // every dialog the same shape: rounded, with the theme's border and the same margin
    let frame = frame.corner_radius(12).stroke(egui::Stroke::new(1.0, crate::theme::BORDER)).inner_margin(DIALOG_MARGIN);
    // a window smaller than the dialog gets a dialog that fits, its margins and border included
    let around = frame.inner_margin.sum() + egui::vec2(10.0, 10.0);
    let kind = size.into();
    let size = kind.size().min(screen.size() - around.max(egui::vec2(24.0, 24.0)));
    // the backdrop takes the clicks the main screen would get; a click on it closes the dialog
    let backdrop = egui::Area::new(id.with("backdrop")).order(egui::Order::Middle).fixed_pos(screen.min).movable(false).interactable(true).show(ctx, |ui| {
        let (rect, response) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
        ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha((110.0 * t) as u8));
        response.clicked()
    });
    if backdrop.inner && !overlay {
        *open = false;
    }
    let area = egui::Area::new(id).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).interactable(*open);
    let mut still_open = *open;
    let response = area.show(ctx, |ui| {
        ui.multiply_opacity(t);
        frame.shadow(egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(140) }).show(ui, |ui| {
            ui.set_max_size(size);
            if matches!(kind, DialogSize::Medium | DialogSize::Large) {
                // its own area: what does not fit never makes the dialog grow, from a tab to another
                let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                content(&mut ui.new_child(egui::UiBuilder::new().max_rect(area)), &mut still_open);
                return;
            }
            if !kind.follows_content() {
                ui.set_min_size(size);
                content(ui, &mut still_open);
                return;
            }
            ui.set_min_width(size.x);
            if kind == DialogSize::Small {
                egui::ScrollArea::vertical().max_height(size.y).auto_shrink([false, true]).show(ui, |ui| content(ui, &mut still_open));
            } else {
                content(ui, &mut still_open);
            }
        });
    });
    *open = still_open;
    // grow from 96% around the dialog's center
    let rect = response.response.rect;
    let scale = 0.96 + 0.04 * t;
    let center = rect.center().to_vec2();
    let transform = egui::emath::TSTransform::from_translation(center) * egui::emath::TSTransform::from_scaling(scale) * egui::emath::TSTransform::from_translation(-center);
    ctx.set_transform_layer(response.response.layer_id, transform);
    if *open && !overlay && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size on the screen of a dialog whose content is this tall, margins and border included.
    fn shown(kind: DialogSize, screen: egui::Vec2, content: f32) -> egui::Vec2 {
        let ctx = egui::Context::default();
        let mut open = true;
        for frame in 0..4 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), time: Some(frame as f64), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                dialog(ui.ctx(), "test", &mut open, kind, egui::Frame::new(), |ui, _| {
                    ui.allocate_space(egui::vec2(100.0, content));
                });
            });
            out.textures_delta.clear();
        }
        ctx.memory(|m| m.area_rect(Id::unique(("dialog", "test")))).expect("the dialog is shown").size()
    }

    #[test]
    fn the_large_sizes_are_the_same_whatever_is_inside_and_shrink_with_the_window() {
        let roomy = egui::vec2(1360.0, 860.0);
        let around = egui::Vec2::splat(2.0 * (DIALOG_MARGIN as f32 + 1.0));
        for kind in [DialogSize::Medium, DialogSize::Large] {
            assert_eq!(shown(kind, roomy, 10.0), kind.size() + around);
            assert_eq!(shown(kind, roomy, 500.0), kind.size() + around);
            assert_eq!(shown(kind, roomy, 2000.0), kind.size() + around);
        }
        let small = egui::vec2(1240.0, 700.0);
        let size = shown(DialogSize::Large, small, 10.0);
        assert!(size.x < small.x && size.y < small.y);
    }

    #[test]
    fn the_small_sizes_are_as_tall_as_their_content_up_to_their_most() {
        let roomy = egui::vec2(1360.0, 860.0);
        let around = 2.0 * (DIALOG_MARGIN as f32 + 1.0);
        for kind in [DialogSize::Alert, DialogSize::Small] {
            assert_eq!(shown(kind, roomy, 200.0), egui::vec2(kind.size().x + around, 200.0 + around));
        }
        assert_eq!(shown(DialogSize::Small, roomy, 2000.0).y, DialogSize::Small.size().y + around);
    }
}
