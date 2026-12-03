//! The note of the "Salvar" entry, floating at the bottom of the screen while the save is
//! written on its own thread and for a moment after (not in the game, which says it in its
//! status bar).

use brasfoot_i18n::{Translator, args};
use eframe::egui;

use crate::screens::widgets;
use crate::{glyphs, theme};

/// How long "Jogo salvo" stays, and how long it takes to come in and to fade out.
const SHOWN: f64 = 2.4;
const FADE_IN: f64 = 0.18;
const FADE_OUT: f64 = 0.45;

pub enum SaveToast {
    /// Since this time (`ctx.input(|i| i.time)`).
    Saving(f64),
    Saved(f64),
    /// Stays until closed.
    Failed(String),
}

impl SaveToast {
    /// The note for a save just asked for.
    pub fn started(ctx: &egui::Context, outcome: Result<(), String>) -> Self {
        match outcome {
            Ok(()) => SaveToast::Saving(ctx.input(|i| i.time)),
            Err(e) => SaveToast::Failed(e),
        }
    }

    /// The save on its thread has finished.
    pub fn finished(&mut self, ctx: &egui::Context, outcome: Result<(), String>) {
        *self = match outcome {
            Ok(()) => SaveToast::Saved(ctx.input(|i| i.time)),
            Err(e) => SaveToast::Failed(e),
        };
    }

    pub fn saving(&self) -> bool {
        matches!(self, SaveToast::Saving(_))
    }
}

/// Draws the note; false once it is gone.
pub fn show(toast: &SaveToast, ctx: &egui::Context, t: &Translator) -> bool {
    let now = ctx.input(|i| i.time);
    let (glyph, color, text, since, closable) = match toast {
        SaveToast::Saving(since) => (glyphs::SAVE, theme::ACCENT, t.text("status-saving", None), *since, false),
        SaveToast::Saved(since) => (glyphs::DONE, theme::GOOD, t.text("status-saved", None), *since, false),
        SaveToast::Failed(reason) => (glyphs::ALERT, theme::BAD, t.text("status-save-failed", Some(&args([("reason", reason.clone())]))), now, true),
    };
    let age = now - since;
    let opacity = match toast {
        SaveToast::Saved(_) if age >= SHOWN => return false,
        SaveToast::Saved(_) if age > SHOWN - FADE_OUT => ((SHOWN - age) / FADE_OUT) as f32,
        SaveToast::Saving(_) => ((age / FADE_IN).min(1.0)) as f32,
        _ => 1.0,
    };
    let rise = 10.0 * (1.0 - crate::motion::ease_out(((age / FADE_IN).min(1.0)) as f32));
    let rise = if matches!(toast, SaveToast::Saving(_)) { rise } else { 0.0 };
    let mut keep = true;
    egui::Area::new(egui::Id::unique("save-toast"))
        .order(egui::Order::Tooltip)
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -28.0 + rise))
        .interactable(closable)
        .show(ctx, |ui| {
            ui.set_opacity(opacity);
            egui::Frame::new()
                .fill(theme::PANEL_HIGH)
                .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.7)))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(16, 10))
                .shadow(egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: egui::Color32::from_black_alpha(120) })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if toast.saving() {
                            ui.add(egui::Spinner::new().size(18.0).color(color));
                        } else {
                            widgets::icon_glyph(ui, glyph, 20.0, color);
                        }
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(text).font(theme::bold(13.0)).color(theme::TEXT));
                        if closable {
                            ui.add_space(6.0);
                            if widgets::close_button(ui) {
                                keep = false;
                            }
                        }
                    });
                });
        });
    match toast {
        // the thread is asked about every frame: a few frames a second are enough
        SaveToast::Saving(_) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
        SaveToast::Saved(_) => ctx.request_repaint(),
        SaveToast::Failed(_) => {}
    }
    keep
}
