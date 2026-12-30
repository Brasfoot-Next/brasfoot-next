//! Not in the original: the window "Créditos" (menu Opções), with who works on the project and
//! what it is built on.

use brasfoot_i18n::Translator;
use eframe::egui::{self, Align2, Stroke, pos2, vec2};

use crate::game_files::GameFiles;
use crate::screens::{modkit, widgets};
use crate::{glyphs, motion, theme};

/// Who has commits in the project, by the name they sign with, most commits first.
const TEAM: [&str; 4] = ["Pedro Henrique", "rodrigoluiz1990", "joaovjohn", "PauloViniciusAF"];

/// What the project is built on: the catalog's keys of the name and of what comes from it.
const REFERENCES: [(&str, &str); 6] = [
    ("credits-original", "credits-original-detail"),
    ("credits-mods", "credits-mods-detail"),
    ("credits-database", "credits-database-detail"),
    ("credits-egui", "credits-egui-detail"),
    ("credits-fluent", "credits-fluent-detail"),
    ("credits-fonts", "credits-fonts-detail"),
];

pub fn window(ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    motion::dialog(ctx, "credits", open, vec2(540.0, 456.0), egui::Frame::new().fill(theme::PANEL), |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::USERS), &t.text("credits-title", None)) {
            *open = false;
        }
        let section = |ui: &mut egui::Ui, key: &str| {
            ui.label(egui::RichText::new(t.text(key, None)).font(theme::bold(13.0)).color(modkit::GOLD));
            ui.add_space(4.0);
        };
        section(ui, "credits-team");
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let width = (ui.available_width() - 8.0) / 2.0;
        for pair in TEAM.chunks(2) {
            ui.horizontal(|ui| {
                for name in pair {
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 44.0), egui::Sense::hover());
                    ui.painter().rect(rect, 8.0, theme::CARD, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
                    ui.painter().text(pos2(rect.left() + 14.0, rect.center().y), Align2::LEFT_CENTER, name, theme::bold(14.0), theme::TEXT);
                }
            });
        }
        ui.add_space(12.0);
        section(ui, "credits-references");
        ui.spacing_mut().item_spacing.y = 0.0;
        for (name, detail) in REFERENCES {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), egui::Sense::hover());
            let painter = ui.painter();
            painter.text(pos2(rect.left() + 2.0, rect.center().y), Align2::LEFT_CENTER, t.text(name, None), theme::bold(13.0), theme::TEXT);
            painter.text(pos2(rect.left() + 192.0, rect.center().y), Align2::LEFT_CENTER, t.text(detail, None), theme::regular(13.0), theme::MUTED);
            painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::BORDER));
        }
        ui.add_space(14.0);
        ui.vertical_centered(|ui| ui.label(egui::RichText::new(t.text("credits-disclaimer", None)).font(theme::regular(12.0)).color(theme::MUTED)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reference_has_its_texts() {
        let keys = brasfoot_i18n::keys(brasfoot_i18n::DEFAULT_LOCALE);
        for (name, detail) in REFERENCES {
            assert!(keys.contains_key(name) && keys.contains_key(detail), "{name}");
        }
    }
}
