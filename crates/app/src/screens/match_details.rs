//! Match details and statistics modal, opened from played matches in Agenda (`calendar.rs`)
//! and a player's season matches (`player.rs`). Not in the original.

use brasfoot_engine::simulate::event_kind;
use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::MatchId;
use brasfoot_model::saved::Match;
use brasfoot_model::world::World;
use eframe::egui::{self, Align2, Color32, Stroke, pos2, vec2};

use crate::game_files::GameFiles;
use crate::glyphs;
use crate::screens::career::CareerScreen;
use crate::screens::{match_view, menu, round, widgets};
use crate::{format, motion, theme};

/// Consumes Escape before underlying dialogs see it while the match details modal is open.
pub fn take_escape(ctx: &egui::Context, open: &mut Option<MatchId>) {
    if open.is_some() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        *open = None;
    }
}

/// Counts yellow and red cards (including second yellows) per side from a match's events.
fn card_counts(g: &Match) -> ([i32; 2], [i32; 2]) {
    let (mut yellow, mut red) = ([0; 2], [0; 2]);
    for e in &g.events {
        if !e.done {
            continue;
        }
        let side = if e.club.is_some() && e.club == g.home {
            0
        } else if e.club.is_some() && e.club == g.away {
            1
        } else {
            continue;
        };
        match e.kind {
            event_kind::YELLOW => yellow[side] += 1,
            event_kind::SECOND_YELLOW => {
                yellow[side] += 1;
                red[side] += 1;
            }
            event_kind::RED => red[side] += 1,
            _ => {}
        }
    }
    (yellow, red)
}

/// Renders the match details overlay above the current dialog when `open` holds a match id.
pub fn window(s: &CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut Option<MatchId>) {
    let Some(m) = *open else { return };
    let world = &s.career.world;
    let g = world.game_match(m);
    if !g.played {
        *open = None;
        return;
    }
    let screen = ctx.content_rect().size();
    let size = vec2(940.0, 640.0).min(screen - vec2(64.0, 64.0));
    let id = egui::Id::unique("match-details");
    let area = egui::Modal::default_area(id).order(egui::Order::Tooltip).movable(false);
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(12)
        .inner_margin(motion::DIALOG_MARGIN);
    let mut close = false;
    let modal = egui::Modal::new(id).area(area).backdrop_color(Color32::from_black_alpha(120)).frame(frame).show(ctx, |ui| {
        ui.set_width(size.x);
        ui.set_height(size.y);
        close |= widgets::dialog_title(ui, files, Some(glyphs::SOCCER_BALL), &t.text("match-details-title", None));
        ui.add_space(6.0);
        header_card(ui, s, t, files, m);
        ui.add_space(10.0);
        let body_height = ui.available_height().max(200.0);
        let total_w = ui.available_width();
        let left_w = (total_w * 0.44).round();
        let right_w = (total_w - left_w - 12.0).max(200.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            // Left column: statistics and match events
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.set_height(body_height);
                stats_panel(ui, t, g);
                ui.add_space(10.0);
                events_panel(ui, t, world, g);
            });
            // Right column: lineups and player ratings
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.set_height(body_height);
                menu::panel().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(body_height - 20.0);
                    if g.home_starters.is_empty() && g.away_starters.is_empty() {
                        menu::panel_title(ui, &t.text("match-ratings-title", None), |_| {});
                        ui.label(egui::RichText::new(t.text("match-details-no-lineups", None)).color(theme::MUTED));
                    } else {
                        match_view::ratings(ui, t, world, m, (body_height - 54.0).max(120.0));
                    }
                });
            });
        });
    });
    close |= modal.backdrop_response.clicked();
    if close {
        *open = None;
    } else {
        motion::mark_overlay(ctx);
    }
}

/// Top scoreboard card: competition, date, stadium, attendance/income, clubs, crests and score.
fn header_card(ui: &mut egui::Ui, s: &CareerScreen, t: &Translator, files: &GameFiles, m: MatchId) {
    let world = &s.career.world;
    let clock = &s.career.runtime.clock;
    let g = world.game_match(m);
    let mut meta: Vec<String> = Vec::new();
    if let Some(c) = g.competition {
        meta.push(widgets::competition_name(t, world, c));
    }
    if let Some(date) = world.game.days.get(g.day as usize).map(|d| d.date) {
        meta.push(format::date(t, clock, date));
    }
    if let Some(st) = g.stadium {
        let name = world.stadium(st).name.trim();
        if !name.is_empty() {
            meta.push(name.to_owned());
        }
    }
    let crowd: i32 = g.attendance.iter().sum();
    if crowd > 0 {
        meta.push(t.text("match-details-crowd", Some(&args([("crowd", format::thousands(t, crowd as i64))]))));
    }
    if g.income > 0 {
        let income = format::money_short(t, format::cut_for_short(g.income as i64));
        meta.push(t.text("match-details-income", Some(&args([("income", income)]))));
    }

    egui::Frame::new()
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !meta.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(meta.join("  ·  ")).font(theme::regular(12.0)).color(theme::MUTED));
                });
                ui.add_space(6.0);
            }
            let row_h = if g.went_to_penalties { 56.0 } else { 46.0 };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), egui::Sense::hover());
            let cy = rect.center().y;
            let cx = rect.center().x;
            let score_y = if g.went_to_penalties { cy - 7.0 } else { cy };
            let score_text = format!("{}  x  {}", g.home_goals, g.away_goals);
            ui.painter().text(pos2(cx, score_y), Align2::CENTER_CENTER, score_text, theme::bold(26.0), Color32::WHITE);
            if g.went_to_penalties {
                let pen_h = g.penalty_shootout.first().copied().unwrap_or(0);
                let pen_a = g.penalty_shootout.get(1).copied().unwrap_or(0);
                let pen = t.text("match-details-penalties", Some(&args([("home", pen_h.to_string()), ("away", pen_a.to_string())])));
                ui.painter().text(pos2(cx, cy + 16.0), Align2::CENTER_CENTER, pen, theme::bold(11.5), theme::STAR);
            }
            let name_max = (rect.width() / 2.0 - 122.0).max(80.0);
            if let Some(h) = g.home {
                let badge = egui::Rect::from_center_size(pos2(cx - 86.0, cy), vec2(40.0, 40.0));
                widgets::paint_club_badge(ui, files, world, h, badge);
                let name = widgets::fit_text(ui.painter(), &widgets::club_name(t, world, h), theme::bold(16.0), name_max);
                ui.painter().text(pos2(badge.left() - 12.0, cy), Align2::RIGHT_CENTER, name, theme::bold(16.0), theme::TEXT);
            }
            if let Some(a) = g.away {
                let badge = egui::Rect::from_center_size(pos2(cx + 86.0, cy), vec2(40.0, 40.0));
                widgets::paint_club_badge(ui, files, world, a, badge);
                let name = widgets::fit_text(ui.painter(), &widgets::club_name(t, world, a), theme::bold(16.0), name_max);
                ui.painter().text(pos2(badge.right() + 12.0, cy), Align2::LEFT_CENTER, name, theme::bold(16.0), theme::TEXT);
            }
        });
}

/// Team comparison statistics panel.
fn stats_panel(ui: &mut egui::Ui, t: &Translator, g: &Match) {
    let (yellow, red) = card_counts(g);
    let stats = [
        ("live-round-stat-possession", g.possession.first().copied().unwrap_or(50), g.possession.get(1).copied().unwrap_or(50), true),
        ("live-round-stat-shots", g.shots.first().copied().unwrap_or(0), g.shots.get(1).copied().unwrap_or(0), false),
        ("live-round-stat-on-target", g.shots_on_target.first().copied().unwrap_or(0), g.shots_on_target.get(1).copied().unwrap_or(0), false),
        ("live-round-stat-tackles", g.tackles.first().copied().unwrap_or(0), g.tackles.get(1).copied().unwrap_or(0), false),
        ("live-round-stat-misplaced", g.values_gc.first().copied().unwrap_or(0), g.values_gc.get(1).copied().unwrap_or(0), false),
        ("match-details-stat-yellow", yellow[0], yellow[1], false),
        ("match-details-stat-red", red[0], red[1], false),
    ];
    menu::panel().show(ui, |ui| {
        ui.set_width(ui.available_width());
        menu::panel_title(ui, &t.text("match-details-stats-heading", None), |_| {});
        ui.spacing_mut().item_spacing.y = 4.0;
        for (key, home, away, percent) in stats {
            round::stat_bar(ui, &t.text(key, None), home, away, percent);
        }
    });
}

/// Scrollable timeline of goals, cards, injuries and substitutions.
fn events_panel(ui: &mut egui::Ui, t: &Translator, world: &World, g: &Match) {
    menu::panel().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let panel_h = ui.available_height().max(90.0);
        ui.set_min_height(panel_h);
        menu::panel_title(ui, &t.text("match-substitutions-events", None), |_| {});
        let events: Vec<_> = g.events.iter().filter(|e| e.done && e.kind != event_kind::ASSIST).collect();
        if events.is_empty() {
            ui.label(egui::RichText::new(t.text("match-details-no-events", None)).color(theme::MUTED));
            return;
        }
        let scroll_h = (ui.available_height() - 4.0).max(60.0);
        egui::ScrollArea::vertical().id_salt("match-details-events").max_height(scroll_h).auto_shrink([false, false]).show(ui, |ui| {
            for e in events {
                round::event_line(ui, t, world, e, e.club.is_some() && e.club == g.away);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use brasfoot_model::ids::ClubId;
    use brasfoot_model::saved::MatchEvent;

    #[test]
    fn card_counts_split_yellows_second_yellows_and_reds_by_side() {
        let home = Some(ClubId(0));
        let away = Some(ClubId(1));
        let g = Match {
            home,
            away,
            events: vec![
                MatchEvent { kind: event_kind::YELLOW, club: home, done: true, ..Default::default() },
                MatchEvent { kind: event_kind::SECOND_YELLOW, club: home, done: true, ..Default::default() },
                MatchEvent { kind: event_kind::RED, club: away, done: true, ..Default::default() },
                MatchEvent { kind: event_kind::YELLOW, club: away, done: false, ..Default::default() },
            ],
            ..Default::default()
        };
        assert_eq!(card_counts(&g), ([2, 0], [1, 1]));
    }
}
