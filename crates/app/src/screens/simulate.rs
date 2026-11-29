//! "Simular até" (not in the game): the player picks a day of the season, or one of his club's
//! matches, and the days pass up to it. His matches on the way are played without the screens
//! (`Career::auto_play_human_day`); the chosen day itself is left for him.

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::MatchId;
use eframe::egui::{self, Stroke};

use crate::game_files::GameFiles;
use crate::glyphs;
use crate::screens::career::CareerScreen;
use crate::screens::{controls, widgets};
use crate::{format, motion, theme};

#[derive(Default)]
pub struct SimulateState {
    /// Only the days with a match of the player's club.
    matches_only: bool,
}

/// A day the player can pick: its index in the season's calendar and his match on it.
struct Row {
    day: usize,
    date: i64,
    game_match: Option<MatchId>,
}

fn rows(s: &CareerScreen) -> Vec<Row> {
    let world = &s.career.world;
    let Some(club) = s.career.human_club() else { return Vec::new() };
    let today = world.game.day.max(0) as usize;
    world
        .game
        .days
        .iter()
        .enumerate()
        .skip(today + 1)
        .map(|(day, d)| Row {
            day,
            date: d.date,
            game_match: d.matches.iter().copied().find(|&m| {
                let g = world.game_match(m);
                g.home == Some(club) || g.away == Some(club)
            }),
        })
        .collect()
}

pub fn window(s: &mut CareerScreen, state: &mut SimulateState, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(16);
    let mut chosen = None;
    motion::dialog(ctx, "simulate", open, egui::vec2(620.0, 560.0), frame, |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::CALENDAR), &t.text("simulate-title", None)) {
            *open = false;
        }
        ui.label(egui::RichText::new(t.text("simulate-explanation", None)).font(theme::regular(12.0)).color(theme::MUTED));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if controls::tab(ui, &t.text("simulate-tab-date", None), !state.matches_only, true, "").clicked() {
                state.matches_only = false;
            }
            if controls::tab(ui, &t.text("simulate-tab-match", None), state.matches_only, true, "").clicked() {
                state.matches_only = true;
            }
        });
        ui.add_space(6.0);
        let world = &s.career.world;
        let club = s.career.human_club();
        let rows: Vec<Row> = rows(s).into_iter().filter(|r| !state.matches_only || r.game_match.is_some()).collect();
        if rows.is_empty() {
            ui.add_space(20.0);
            ui.label(egui::RichText::new(t.text("simulate-empty", None)).font(theme::regular(13.0)).color(theme::MUTED));
            return;
        }
        let width = ui.available_width();
        let columns = [110.0, 210.0, 60.0];
        let (header, _) = ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::hover());
        ui.painter().rect_filled(header, 4.0, theme::HEADER);
        let mut x = header.left() + 8.0;
        for (key, w) in [("simulate-column-date", columns[0]), ("simulate-column-competition", columns[1]), ("simulate-column-venue", columns[2]), ("simulate-column-opponent", 0.0)] {
            ui.painter().text(egui::pos2(x, header.center().y), egui::Align2::LEFT_CENTER, t.text(key, None), theme::bold(12.0), theme::TEXT);
            x += w;
        }
        egui::ScrollArea::vertical().max_height(ui.available_height() - 4.0).show(ui, |ui| {
            for (i, row) in rows.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::click());
                let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
                let base = if i % 2 == 0 { theme::PANEL } else { theme::ROW_ALT };
                ui.painter().rect_filled(rect, 0.0, motion::mix(base, theme::HOVER, hover));
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let y = rect.center().y;
                let mut x = rect.left() + 8.0;
                ui.painter().text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, format::date(t, &s.career.runtime.clock, row.date), theme::regular(12.0), theme::TEXT);
                x += columns[0];
                match (row.game_match, club) {
                    (Some(m), Some(club)) => {
                        let g = world.game_match(m);
                        let home = g.home == Some(club);
                        if let Some(c) = g.competition {
                            let name = widgets::fit_text(ui.painter(), &widgets::competition_name(t, world, c), theme::regular(12.0), columns[1] - 8.0);
                            ui.painter().text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, name, theme::regular(12.0), theme::TEXT);
                        }
                        x += columns[1];
                        ui.painter().text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, t.text(if home { "calendar-home" } else { "calendar-away" }, None), theme::regular(12.0), theme::MUTED);
                        x += columns[2];
                        if let Some(r) = if home { g.away } else { g.home } {
                            if let Some(uri) = files.crest(ui.ctx(), &world.club(r).file_ref) {
                                egui::Image::new(uri).paint_at(ui, egui::Rect::from_min_size(egui::pos2(x, rect.top() + 3.0), egui::vec2(20.0, 20.0)));
                            }
                            let name = widgets::fit_text(ui.painter(), &world.club(r).name, theme::bold(12.0), rect.right() - x - 32.0);
                            ui.painter().text(egui::pos2(x + 24.0, y), egui::Align2::LEFT_CENTER, name, theme::bold(12.0), theme::TEXT);
                        }
                    }
                    _ => {
                        ui.painter().text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, t.text("simulate-no-match", None), theme::regular(12.0), theme::MUTED);
                    }
                }
                if response.clicked() {
                    chosen = Some(row.day);
                    *open = false;
                }
            }
        });
    });
    if let Some(day) = chosen {
        s.simulate_to = Some(day);
        s.status = None;
    }
}

/// The hint of the play row's "Parar" while the days pass: the day they stop at.
pub fn running_tip(s: &CareerScreen, t: &Translator) -> String {
    let date = s.simulate_to.and_then(|d| s.career.world.game.days.get(d)).map(|d| format::date(t, &s.career.runtime.clock, d.date)).unwrap_or_default();
    t.text("toolbar-simulate-running", Some(&args([("date", date)])))
}
