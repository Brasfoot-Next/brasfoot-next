//! The Transfer History screen (`a.hC`, "Histórico de transferências"): every club's last 200
//! transfers, or all of one club's when opened from `Times` (`a.hC(ah, 0)`, `hC.si()`).

use brasfoot_i18n::Translator;
use eframe::egui::{self, Color32, Stroke};

use crate::format;
use crate::game_files::GameFiles;
use crate::glyphs;
use crate::screens::career::CareerScreen;
use crate::screens::widgets;
use crate::{motion, theme};
use crate::screens::controls;

pub fn window(
    s: &mut CareerScreen,
    ctx: &egui::Context,
    t: &Translator,
    files: &GameFiles,
    open: &mut bool,
) {
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, Color32::BLACK)).inner_margin(12);
    motion::dialog(ctx, "history_dialog", open, egui::vec2(780.0, 520.0), frame, |ui, open| {
        body(s, ui, t, files, open);
    });
}

fn body(
    s: &mut CareerScreen,
    ui: &mut egui::Ui,
    t: &Translator,
    files: &GameFiles,
    open: &mut bool,
) {
    if widgets::dialog_title(ui, files, Some(glyphs::HISTORY), &t.text("history-title", None)) {
        *open = false;
    }

    ui.add_space(8.0);
    // hC.mQ(): "Todos os times" and the club it was opened from
    if let Some(from) = s.history_from {
        let all = t.text("history-all-clubs", None);
        let name = s.career.world.club(from).name.clone();
        let shown = if s.history_club.is_some() { name.clone() } else { all.clone() };
        egui::ComboBox::from_id_salt("history-club").width(260.0).selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut s.history_club, None, all);
            ui.selectable_value(&mut s.history_club, Some(from), name);
        });
        ui.add_space(6.0);
    }
    let world = &s.career.world;
    // hC.si(): newest first, the club's whole list or the last 200 of everybody's; a transfer
    // whose player is gone (ap.x() null) is left out
    let club_id = s.history_club.map(|c| world.club(c).id);
    let shown: Vec<&brasfoot_model::saved::Transfer> = world
        .game
        .transfers
        .iter()
        .rev()
        .filter(|tr| tr.player.is_some())
        .filter(|tr| club_id.is_none_or(|id| tr.from_club == id || tr.to_club == id))
        .take(if club_id.is_some() { usize::MAX } else { 200 })
        .collect();
    let transfers = &shown;

    // Transfers Table
    egui::Frame::new()
        .fill(theme::PANEL_HIGH)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .inner_margin(6)
        .corner_radius(4)
        .show(ui, |ui| {
            if transfers.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(t.text("history-empty", None)).font(theme::regular(13.0)).color(theme::MUTED));
                });
                ui.add_space(20.0);
            } else {
                table_header(ui, t);
                ui.separator();

                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                    for tr in transfers.iter() {
                        let date_str = format!("{:02}/{:02}/{}", tr.day, tr.month, tr.year);
                        let player_name = tr
                            .player
                            .map(|p| world.player(p).name.clone())
                            .unwrap_or_else(|| tr.player_number.to_string());

                        let from_name = world
                            .game
                            .clubs
                            .iter()
                            .find(|&&c| world.club(c).id == tr.from_club)
                            .map(|&c| world.club(c).name.clone())
                            .unwrap_or_else(|| "--".to_string());

                        let to_name = world
                            .game
                            .clubs
                            .iter()
                            .find(|&&c| world.club(c).id == tr.to_club)
                            .map(|&c| world.club(c).name.clone())
                            .unwrap_or_else(|| "--".to_string());

                        let fee_str = format::money(t, tr.fee as i64);

                        let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
                        if response.hovered() {
                            ui.painter().rect_filled(rect, 2.0, theme::HOVER);
                        }

                        let p = ui.painter();
                        p.text(egui::pos2(rect.left() + 10.0, rect.center().y), egui::Align2::LEFT_CENTER, date_str, theme::regular(11.0), theme::MUTED);
                        let fit = |text: &str, font: egui::FontId, width: f32| widgets::fit_text(p, text, font, width);
                        p.text(egui::pos2(rect.left() + 100.0, rect.center().y), egui::Align2::LEFT_CENTER, fit(&player_name, theme::bold(11.0), 192.0), theme::bold(11.0), Color32::WHITE);
                        p.text(egui::pos2(rect.left() + 300.0, rect.center().y), egui::Align2::LEFT_CENTER, fit(&from_name, theme::regular(11.0), 172.0), theme::regular(11.0), theme::TEXT);
                        p.text(egui::pos2(rect.left() + 480.0, rect.center().y), egui::Align2::LEFT_CENTER, fit(&to_name, theme::regular(11.0), rect.width() - 480.0 - 110.0), theme::regular(11.0), theme::TEXT);
                        p.text(egui::pos2(rect.right() - 15.0, rect.center().y), egui::Align2::RIGHT_CENTER, fee_str, theme::bold(11.0), Color32::from_rgb(255, 235, 120));
                    }
                });
            }
        });

    ui.add_space(8.0);

    // Bottom action
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if controls::button(ui, &t.text("history-button-close", None), controls::Kind::Primary, true).clicked() {
                *open = false;
            }
        });
    });
}

fn table_header(ui: &mut egui::Ui, t: &Translator) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
    let p = ui.painter();
    p.text(egui::pos2(rect.left() + 10.0, rect.center().y), egui::Align2::LEFT_CENTER, t.text("history-col-date", None), theme::bold(11.0), theme::MUTED);
    p.text(egui::pos2(rect.left() + 100.0, rect.center().y), egui::Align2::LEFT_CENTER, t.text("history-col-player", None), theme::bold(11.0), theme::MUTED);
    p.text(egui::pos2(rect.left() + 300.0, rect.center().y), egui::Align2::LEFT_CENTER, t.text("history-col-from", None), theme::bold(11.0), theme::MUTED);
    p.text(egui::pos2(rect.left() + 480.0, rect.center().y), egui::Align2::LEFT_CENTER, t.text("history-col-to", None), theme::bold(11.0), theme::MUTED);
    p.text(egui::pos2(rect.right() - 15.0, rect.center().y), egui::Align2::RIGHT_CENTER, t.text("history-col-fee", None), theme::bold(11.0), theme::MUTED);
}
