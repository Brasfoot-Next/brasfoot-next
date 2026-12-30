//! The club's matches (`a.L`, "Jogos do seu time"): date, competition, venue, opponent, score.
//! Not in the original: the income of the matches already played.

use brasfoot_i18n::Translator;
use eframe::egui::{self, Color32, Stroke};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::widgets::{self, crest};
use crate::{format, motion, theme, view};

/// The table's width: the columns below and the margin before them.
const WIDTH: f32 = 826.0;

pub fn window(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, Color32::BLACK));
    motion::dialog(ctx, "calendar", open, egui::vec2(WIDTH, 576.0), frame, |ui, open| {
            // a.eg's Agenda menu: "Jogos Amistosos" (eg.re()), for the human's own club
            let club = s.calendar_club.unwrap_or(s.club);
            let human = s.career.human_club();
            let can_mark = human == Some(club) && !s.career.world.game.season_over && s.career.world.mods.pre_season.is_none();
            let mut friendlies = false;
            if widgets::dialog_title_with(ui, files, None, &t.text("calendar-title", None), |ui| {
                if can_mark && crate::screens::controls::compact_button(ui, &t.text("calendar-friendlies", None), crate::screens::controls::Kind::Secondary, true).clicked() {
                    friendlies = true;
                }
            }) {
                *open = false;
            }
            if friendlies {
                *open = false;
                s.open_friendlies();
                return;
            }
            ui.add_space(8.0);
            let world = &s.career.world;
            ui.spacing_mut().item_spacing.y = 0.0;
            let header = [
                (t.text("calendar-column-date", None), 150.0),
                (t.text("calendar-column-competition", None), 230.0),
                (t.text("calendar-column-venue", None), 60.0),
                (t.text("calendar-column-opponent", None), 230.0),
                (t.text("calendar-column-score", None), 60.0),
            ];
            // clear of the list's scroll bar
            let income_right = WIDTH - 16.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(WIDTH, 26.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
            let mut x = rect.left() + 6.0;
            for (text, w) in &header {
                ui.painter().text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, text, theme::bold(12.0), theme::TEXT);
                x += w;
            }
            ui.painter().text(egui::pos2(rect.left() + income_right, rect.center().y), egui::Align2::RIGHT_CENTER, t.text("calendar-column-income", None), theme::bold(12.0), theme::TEXT);
            let kickoffs = crate::kickoff::Kickoffs::new(world);
            let mut inspected = None;
            egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                for (i, m) in view::club_matches(world, club).into_iter().enumerate() {
                    let g = world.game_match(m);
                    let home = g.home == Some(club);
                    let sense = if g.played { egui::Sense::click() } else { egui::Sense::hover() };
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(WIDTH, 26.0), sense);
                    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
                    let base = if i % 2 == 0 { theme::PANEL } else { theme::ROW_ALT };
                    ui.painter().rect_filled(rect, 0.0, motion::mix(base, theme::HOVER, hover));
                    if g.played {
                        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t.text("match-details-row-tip", None));
                        if response.clicked() {
                            inspected = Some(m);
                        }
                    }
                    let mut x = rect.left() + 6.0;
                    let y = rect.center().y;
                    let date = world.game.days.get(g.day as usize).map(|d| d.date).unwrap_or(0);
                    // not in the game: the date with its weekday and kick-off time
                    let clock = &s.career.runtime.clock;
                    let when = match kickoffs.of(world, clock, m) {
                        Some(k) => format::kickoff_with_date(t, clock, date, k),
                        None => format::date(t, clock, date),
                    };
                    ui.painter().text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, when, theme::regular(12.0), theme::TEXT);
                    x += header[0].1;
                    if let Some(c) = g.competition {
                        ui.painter().text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, widgets::competition_name(t, world, c), theme::regular(12.0), theme::TEXT);
                    }
                    x += header[1].1;
                    ui.painter().text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, t.text(if home { "calendar-home" } else { "calendar-away" }, None), theme::regular(12.0), theme::MUTED);
                    x += header[2].1;
                    if let Some(r) = if home { g.away } else { g.home } {
                        widgets::paint_club_badge(ui, files, world, r, egui::Rect::from_min_size(egui::pos2(x, rect.top() + 3.0), egui::vec2(20.0, 20.0)));
                        let name = widgets::fit_text(ui.painter(), &world.club(r).name, theme::bold(12.0), header[3].1 - 28.0);
                        ui.painter().text(egui::pos2(x + 24.0, y), egui::Align2::LEFT_CENTER, name, theme::bold(12.0), theme::TEXT);
                    }
                    x += header[3].1;
                    if g.played {
                        let (mine, theirs) = if home { (g.home_goals, g.away_goals) } else { (g.away_goals, g.home_goals) };
                        let color = if mine > theirs {
                            theme::TEXT_GREEN
                        } else if mine < theirs {
                            theme::TEXT_RED
                        } else {
                            theme::TEXT
                        };
                        ui.painter().text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, widgets::score(world, m), theme::bold(12.0), color);
                        if g.income > 0 {
                            let income = format::money_short(t, format::cut_for_short(g.income as i64));
                            ui.painter().text(egui::pos2(rect.left() + income_right, y), egui::Align2::RIGHT_CENTER, income, theme::regular(12.0), theme::TEXT);
                        }
                    }
                }
            });
            if let Some(m) = inspected {
                s.open_match = Some(m);
            }
            let _ = crest;
        });
}
