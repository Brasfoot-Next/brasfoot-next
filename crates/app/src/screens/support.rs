//! Not in the original: the support and community screen. The project's Discord on top, the
//! GitHub issues of the game and of the database, what to report and how, and this build's
//! details to paste in a report.

use brasfoot_i18n::{Translator, args};
use eframe::egui::{self, Color32, RichText, Stroke, vec2};

use crate::Navigation;
use crate::notices::{self, DISCORD_BLURPLE, DISCORD_URL};
use crate::screens::{menu, widgets};
use crate::{glyphs, motion, theme};

const ISSUES_URL: &str = "https://github.com/Brasfoot-Next/brasfoot-next/issues";
const DATABASE_ISSUES_URL: &str = "https://github.com/Brasfoot-Next/database/issues";
const GITHUB_GRAY: Color32 = Color32::from_rgb(0xc9, 0xd1, 0xd9);
const DATA_GREEN: Color32 = Color32::from_rgb(0x10, 0xb9, 0x81);

#[derive(Default)]
pub struct SupportScreen;

impl SupportScreen {
    pub fn new() -> Self {
        SupportScreen
    }

    pub fn show(&mut self, ui: &mut egui::Ui, t: &Translator) -> Navigation {
        let mut navigation = Navigation::Stay;
        menu::page(ui, 760.0, |ui| {
            if menu::header(ui, t, &t.text("support-title", None), &t.text("support-subtitle", None), true) {
                navigation = Navigation::Opening;
            }
            discord_hero(ui, t);

            menu::section(ui, &t.text("support-section-channels", None));
            columns(ui, 2, |ui, i| match i {
                0 => channel_card(ui, t, glyphs::GITHUB, GITHUB_GRAY, "support-github-title", "support-github-desc", "support-open-issues", ISSUES_URL),
                _ => channel_card(ui, t, glyphs::DATABASE, DATA_GREEN, "support-database-title", "support-database-desc", "support-open-database-issues", DATABASE_ISSUES_URL),
            });

            menu::section(ui, &t.text("support-section-types", None));
            columns(ui, 3, |ui, i| {
                let (glyph, color, title, desc) = match i {
                    0 => (glyphs::BUG, theme::BAD, "support-type-bug-title", "support-type-bug-desc"),
                    1 => (glyphs::LIGHTBULB, theme::STAR, "support-type-feature-title", "support-type-feature-desc"),
                    _ => (glyphs::DATABASE, DATA_GREEN, "support-type-data-title", "support-type-data-desc"),
                };
                topic_card(ui, glyph, color, &t.text(title, None), &t.text(desc, None));
            });

            menu::section(ui, &t.text("support-section-guidelines", None));
            menu::panel().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 12.0;
                for step in 1..=4 {
                    guide_item(ui, step, &t.text(&format!("support-guide-{step}"), None));
                }
            });

            menu::section(ui, &t.text("support-section-build", None));
            build_panel(ui, t);

            ui.add_space(22.0);
            ui.vertical_centered(|ui| {
                ui.horizontal(|ui| {
                    let text = t.text("support-thanks", None);
                    let width = ui.painter().layout_no_wrap(text.clone(), theme::regular(13.0), theme::MUTED).size().x + 22.0;
                    ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                    widgets::icon_glyph(ui, glyphs::HEART, 16.0, theme::BAD);
                    ui.label(RichText::new(text).font(theme::regular(13.0)).color(theme::MUTED));
                });
            });
            ui.add_space(28.0);
        });
        navigation
    }
}

/// The Discord invitation, the biggest thing on the page.
fn discord_hero(ui: &mut egui::Ui, t: &Translator) {
    let frame = egui::Frame::new()
        .fill(DISCORD_BLURPLE.gamma_multiply(0.16))
        .stroke(Stroke::new(1.0, DISCORD_BLURPLE.gamma_multiply(0.6)))
        .corner_radius(16)
        .inner_margin(egui::Margin::symmetric(24, 22));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (badge, _) = ui.allocate_exact_size(vec2(72.0, 72.0), egui::Sense::hover());
            ui.painter().rect_filled(badge, 18.0, DISCORD_BLURPLE);
            widgets::paint_icon(ui.painter(), badge.shrink(14.0), glyphs::DISCORD, Color32::WHITE);
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(RichText::new(t.text("support-discord-kicker", None).to_uppercase()).font(theme::bold(11.0)).color(Color32::from_rgb(0xa5, 0xad, 0xff)));
                ui.label(RichText::new(t.text("support-discord-title", None)).font(theme::bold(22.0)).color(theme::TEXT));
                ui.label(RichText::new(t.text("support-discord-desc", None)).font(theme::regular(13.5)).color(theme::TEXT));
            });
        });
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            for key in ["support-discord-chip-chat", "support-discord-chip-bugs", "support-discord-chip-ideas", "support-discord-chip-news"] {
                chip(ui, &t.text(key, None));
            }
        });
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if filled_button(ui, glyphs::DISCORD, &t.text("support-discord-join", None), DISCORD_BLURPLE).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(DISCORD_URL));
            }
            if outline_button(ui, glyphs::COPY, &t.text("support-discord-copy", None)).clicked() {
                ui.ctx().copy_text(DISCORD_URL.to_owned());
                notices::push(notices::Notice::new(notices::Kind::Success, notices::Text::key("support-copied")).body(notices::Text::Plain(DISCORD_URL.to_owned())));
            }
            ui.label(RichText::new(DISCORD_URL.trim_start_matches("https://")).font(theme::regular(12.0)).color(theme::MUTED));
        });
    });
}

/// `count` columns of the same width, each filled by `add(ui, index)`.
fn columns(ui: &mut egui::Ui, count: usize, mut add: impl FnMut(&mut egui::Ui, usize)) {
    let gap = 12.0;
    let width = (ui.available_width() - gap * (count as f32 - 1.0)) / count as f32;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for i in 0..count {
            ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(width);
                add(ui, i);
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn channel_card(ui: &mut egui::Ui, t: &Translator, glyph: &str, color: Color32, title: &str, desc: &str, button: &str, url: &str) {
    menu::panel().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(150.0);
        ui.horizontal(|ui| {
            icon_badge(ui, glyph, color, 36.0);
            ui.add_space(4.0);
            ui.label(RichText::new(t.text(title, None)).font(theme::bold(15.0)).color(theme::TEXT));
        });
        ui.add_space(8.0);
        ui.label(RichText::new(t.text(desc, None)).font(theme::regular(12.5)).color(theme::MUTED));
        ui.add_space(12.0);
        if outline_button(ui, glyphs::EXTERNAL, &t.text(button, None)).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    });
}

fn topic_card(ui: &mut egui::Ui, glyph: &str, color: Color32, title: &str, desc: &str) {
    menu::panel().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(176.0);
        icon_badge(ui, glyph, color, 36.0);
        ui.add_space(10.0);
        ui.label(RichText::new(title).font(theme::bold(14.0)).color(theme::TEXT));
        ui.add_space(4.0);
        ui.label(RichText::new(desc).font(theme::regular(12.0)).color(theme::MUTED));
    });
}

fn guide_item(ui: &mut egui::Ui, step: usize, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 12.0, theme::ACCENT.gamma_multiply(0.25));
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, step.to_string(), theme::bold(12.0), theme::TEXT);
        ui.add_space(8.0);
        ui.label(RichText::new(text).font(theme::regular(13.0)).color(theme::TEXT));
    });
}

/// This build's version and platform, to paste in a report.
fn build_panel(ui: &mut egui::Ui, t: &Translator) {
    let version = env!("CARGO_PKG_VERSION");
    let platform = if cfg!(target_arch = "wasm32") { t.text("support-platform-web", None) } else { std::env::consts::OS.to_owned() };
    let details = t.text("support-build-details", Some(&args([("version", version.to_owned()), ("platform", platform)])));
    menu::panel().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            icon_badge(ui, glyphs::INFO, theme::ACCENT, 36.0);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(&details).font(theme::bold(14.0)).color(theme::TEXT));
                ui.label(RichText::new(t.text("support-build-hint", None)).font(theme::regular(12.0)).color(theme::MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if outline_button(ui, glyphs::COPY, &t.text("support-build-copy", None)).clicked() {
                    ui.ctx().copy_text(details.clone());
                    notices::push(notices::Notice::new(notices::Kind::Success, notices::Text::key("support-copied")).body(notices::Text::Plain(details.clone())));
                }
            });
        });
    });
}

fn icon_badge(ui: &mut egui::Ui, glyph: &str, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    if !widgets::paint_icon_picture(ui.painter(), rect.shrink(size * 0.08), glyph, color) {
        ui.painter().rect_filled(rect, size * 0.25, color.gamma_multiply(0.18));
        widgets::paint_glyph(ui.painter(), rect.shrink(size * 0.22), glyph, color);
    }
}

fn chip(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(Color32::from_white_alpha(10))
        .stroke(Stroke::new(1.0, DISCORD_BLURPLE.gamma_multiply(0.45)))
        .corner_radius(20)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(theme::regular(12.0)).color(theme::TEXT));
        });
}

/// A button with an icon, filled with `color`.
fn filled_button(ui: &mut egui::Ui, glyph: &str, text: &str, color: Color32) -> egui::Response {
    icon_button(ui, glyph, text, Some(color))
}

/// A button with an icon, as a card with a border.
fn outline_button(ui: &mut egui::Ui, glyph: &str, text: &str) -> egui::Response {
    icon_button(ui, glyph, text, None)
}

fn icon_button(ui: &mut egui::Ui, glyph: &str, text: &str, fill: Option<Color32>) -> egui::Response {
    let ink = if fill.is_some() { Color32::WHITE } else { theme::TEXT };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::bold(13.0), ink);
    let icon = 16.0;
    let size = vec2(galley.size().x + icon + 8.0 + 32.0, 38.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    let p = ui.painter();
    match fill {
        Some(color) => {
            p.rect_filled(rect, 9.0, motion::mix(color, color.gamma_multiply(1.2), hover));
        }
        None => {
            p.rect_filled(rect, 9.0, motion::mix(theme::CARD, theme::CARD_HOVER, hover));
            p.rect_stroke(rect, 9.0, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
        }
    }
    let icon_rect = egui::Rect::from_min_size(egui::pos2(rect.left() + 16.0, rect.center().y - icon / 2.0), vec2(icon, icon));
    widgets::paint_icon(p, icon_rect, glyph, ink);
    p.galley(egui::pos2(icon_rect.right() + 8.0, rect.center().y - galley.size().y / 2.0), galley, ink);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
