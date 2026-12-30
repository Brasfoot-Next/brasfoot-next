//! A player's history (`a.dk`, "Histórico do jogador"): who he is, and the two tables of the
//! original, his career by season and club (`F.gr()`, `b.k`, `b.ae`) with the career total,
//! and this season's matches with his rating (`F.gv()`, `b.T`, `b.aN`).

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::{MatchId, PlayerId};
use brasfoot_model::player::attribute;
use brasfoot_model::world::World;
use eframe::egui::{self, Color32, Stroke};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::widgets;
use crate::{format, motion, theme};

/// `b.aN`: "sn" under 2 (no rating), "10" at 10, else one decimal.
fn rating_text(t: &Translator, r: f64) -> String {
    if r < 2.0 {
        t.text("player-history-no-rating", None)
    } else if r >= 10.0 {
        "10".to_owned()
    } else {
        format::rating(t, r)
    }
}

pub fn window(s: &CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles, p: PlayerId, open: &mut bool) -> Option<MatchId> {
    let world = &s.career.world;
    let x = world.player(p);
    let mut inspected = None;
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
    motion::dialog(ctx, "player-history", open, egui::vec2(980.0, 640.0), frame, |ui, open| {
        let title = t.text("player-history-title", Some(&args([("name", x.name.clone()), ("position", widgets::position_short(t, x.position))])));
        ui.horizontal(|ui| {
            widgets::flag(ui, files, x.country, 22.0);
            ui.add_space(4.0);
            if widgets::dialog_title(ui, files, None, &title) {
                *open = false;
            }
        });
        who_he_is(ui, s, t, files, p);
        ui.add_space(12.0);
        let height = ui.available_height();
        ui.columns(2, |cols| {
            career(&mut cols[0], t, files, world, p, height);
            if let Some(m) = season_matches(&mut cols[1], t, files, s, p, height) {
                inspected = Some(m);
            }
        });
    });
    inspected
}

/// The height of the card at the top, and of each of its four rows.
const CARD_HEIGHT: f32 = 146.0;
const CARD_ROW: f32 = 30.0;

/// The card at the top: his club, position, strength and traits; his value, salary, contract and
/// energy; and, with individual skills, his attributes from the defense to the attack, with the
/// overall as the last one.
fn who_he_is(ui: &mut egui::Ui, s: &CareerScreen, t: &Translator, files: &GameFiles, p: PlayerId) {
    let world = &s.career.world;
    let x = world.player(p);
    let overall = brasfoot_engine::tactics::best_value(world, p);
    let (card, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), CARD_HEIGHT), egui::Sense::hover());
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(card));
    ui.painter().rect(card, 10.0, theme::CARD, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    let at = |x: f32, row: usize| card.min + egui::vec2(x, 28.0 + row as f32 * CARD_ROW);
    let label = |ui: &egui::Ui, x: f32, row: usize, text: String| ui.painter().text(at(x, row), egui::Align2::LEFT_CENTER, text, theme::regular(12.0), theme::MUTED);
    let fact = |ui: &egui::Ui, x: f32, right: f32, row: usize, key: &str, value: String| {
        let name = label(ui, x, row, t.text(key, None));
        let value = widgets::fit_text(ui.painter(), value.trim_end(), theme::bold(12.5), at(right, row).x - name.right() - 8.0);
        ui.painter().text(at(right, row), egui::Align2::RIGHT_CENTER, value, theme::bold(12.5), theme::TEXT);
    };
    let divider = |ui: &egui::Ui, x: f32| ui.painter().vline(card.left() + x, card.y_range().shrink(16.0), Stroke::new(1.0, theme::GRID));

    // his club, with the position in its color
    let (left, right) = if x.club.is_some() { (110.0, 307.0) } else { (24.0, 307.0) };
    let club = match x.club {
        Some(c) => {
            let crest = egui::Rect::from_center_size(egui::pos2(card.left() + 56.0, card.center().y), egui::Vec2::splat(72.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(crest), |ui| widgets::crest(ui, files, world, c, 72.0));
            world.club(c).name.clone()
        }
        None => t.text("player-no-club", None),
    };
    let club = widgets::fit_text(ui.painter(), &club, theme::bold(16.0), right - left);
    ui.painter().text(at(left, 0), egui::Align2::LEFT_CENTER, club, theme::bold(16.0), theme::TEXT);
    let side_and_age = t.text("player-history-side-age", Some(&args([("side", widgets::side_short(t, x.side)), ("age", x.age.to_string())])));
    let side_and_age = ui.painter().layout_no_wrap(side_and_age, theme::regular(12.0), theme::TEXT);
    let position = widgets::position_with_role(t, world, p);
    let mut title = ui.painter().layout_no_wrap(position.clone(), theme::bold(12.0), Color32::WHITE);
    // the window's title has the position already, so a long one leaves only the role
    if title.size().x + 24.0 + side_and_age.size().x > right - left {
        title = ui.painter().layout_no_wrap(widgets::role_name(t, brasfoot_engine::tactics::role(world, p)), theme::bold(12.0), Color32::WHITE);
    }
    let chip = egui::Rect::from_min_size(at(left, 1) - egui::vec2(0.0, 10.0), egui::vec2(title.size().x + 16.0, 20.0));
    ui.painter().rect_filled(chip, 5.0, theme::position_color(x.position));
    ui.painter().galley(chip.center() - title.size() * 0.5, title, Color32::WHITE);
    ui.painter().galley(egui::pos2(chip.right() + 8.0, chip.center().y - side_and_age.size().y * 0.5), side_and_age, theme::TEXT);
    ui.interact(chip, ui.scope_id().with("player-position"), egui::Sense::hover()).on_hover_text(position);
    fact(ui, left, right, 2, "player-strength", x.strength.to_string());
    label(ui, left, 3, t.text("player-traits", None));
    widgets::paint_traits(ui.painter(), t, at(right, 3), [x.trait1, x.trait2], theme::bold(12.5));
    let names = [x.trait1, x.trait2].map(|id| t.text(&format!("trait-{id}"), None)).join(" / ");
    let row = egui::Rect::from_min_max(at(left, 3) - egui::vec2(0.0, 10.0), at(right, 3) + egui::vec2(0.0, 10.0));
    ui.interact(row, ui.scope_id().with("player-traits"), egui::Sense::hover()).on_hover_text(names);

    divider(ui, 328.0);
    fact(ui, 348.0, 542.0, 0, "squad-column-value", format::money(t, x.market_value as i64));
    fact(ui, 348.0, 542.0, 1, "squad-column-salary", format::money(t, x.salary as i64));
    fact(ui, 348.0, 542.0, 2, "player-history-contract", format::date(t, &s.career.runtime.clock, x.contract_until));
    let bar = |x: f32, row: usize, width: f32| egui::Rect::from_min_size(at(x, row) - egui::vec2(0.0, 9.0), egui::vec2(width, 18.0));
    label(ui, 348.0, 3, t.text("squad-column-energy", None));
    widgets::bar_at(ui, bar(428.0, 3, 114.0), x.fitness, &format!("{}%", x.fitness), theme::energy_color(x.fitness));

    divider(ui, 563.0);
    if !world.game.individual_skills {
        fact(ui, 584.0, 788.0, 0, "squad-column-rating", overall.to_string());
        return;
    }
    let width = ((card.width() - 708.0) / 2.0).max(60.0);
    let columns = [
        (
            584.0,
            34.0,
            [
                ("squad-column-goalkeeping", x.attributes[attribute::GOALKEEPING]),
                ("squad-column-defending", x.attributes[attribute::DEFENDING]),
                ("squad-column-passing", x.attributes[attribute::PASSING]),
                ("squad-column-playmaking", x.attributes[attribute::PLAYMAKING]),
            ],
        ),
        (
            632.0 + width,
            52.0,
            [
                ("squad-column-technique", x.attributes[attribute::TECHNIQUE]),
                ("squad-column-speed", x.attributes[attribute::SPEED]),
                ("squad-column-finishing", x.attributes[attribute::FINISHING]),
                ("squad-column-rating", overall),
            ],
        ),
    ];
    for (left, label_width, values) in columns {
        for (row, (key, value)) in values.into_iter().enumerate() {
            label(ui, left, row, t.text(key, None));
            widgets::bar_at(ui, bar(left + label_width, row, width), value, &value.to_string(), theme::ACCENT);
        }
    }
}

fn heading(ui: &mut egui::Ui, key: &str, t: &Translator) {
    ui.label(egui::RichText::new(t.text(key, None)).font(theme::bold(14.0)));
    ui.add_space(4.0);
}

fn header_row(ui: &mut egui::Ui, cells: &[(String, f32)]) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 6.0, theme::HEADER);
    let mut x = rect.left();
    for (i, (text, w)) in cells.iter().enumerate() {
        let cell = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(width * w, rect.height()));
        x += width * w;
        let (pos, align) = if i == 1 { (egui::pos2(cell.left() + 6.0, cell.center().y), egui::Align2::LEFT_CENTER) } else { (cell.center(), egui::Align2::CENTER_CENTER) };
        ui.painter().text(pos, align, text, theme::bold(11.0), theme::MUTED);
    }
}

/// `dk.Fl` (`b.k`, `b.ae`): year, club with its crest, J, G, CA, CV, Ct., A, NM; newest first
/// and the career total last.
fn career(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, p: PlayerId, height: f32) {
    heading(ui, "player-history-career-heading", t);
    let shares = [0.10, 0.36, 0.07, 0.07, 0.07, 0.07, 0.07, 0.07, 0.12];
    let keys = [
        "player-history-column-year",
        "player-history-column-team",
        "player-history-column-games",
        "player-history-column-goals",
        "player-history-column-yellow",
        "player-history-column-red",
        "player-history-column-injuries",
        "player-history-column-assists",
        "player-history-column-average-rating",
    ];
    header_row(ui, &keys.iter().map(|k| t.text(k, None)).zip(shares).collect::<Vec<_>>());
    let x = world.player(p);
    let base_year = world.game.start_year - 1;
    let width = ui.available_width();
    let average = |sum: f64, rated: i32| if rated > 0 { format::rating_two(t, sum / rated as f64) } else { "--".to_owned() };
    let mut totals = (0, 0, 0, 0, 0, 0, 0.0, 0);
    egui::ScrollArea::vertical().id_salt(("player-career", p)).max_height(height - 40.0).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, k) in x.season_stats.iter().rev().enumerate() {
            totals = (totals.0 + k.games, totals.1 + k.goals, totals.2 + k.yellow_cards, totals.3 + k.red_cards, totals.4 + k.injuries, totals.5 + k.assists, totals.6 + k.rating_sum, totals.7 + k.rated_games);
            let club = world.club_by_game_id(k.club_id);
            let cells = [
                (k.season + base_year).to_string(),
                club.map(|c| club_or_country_name(t, world, c)).unwrap_or_default(),
                k.games.to_string(),
                k.goals.to_string(),
                k.yellow_cards.to_string(),
                k.red_cards.to_string(),
                k.injuries.to_string(),
                k.assists.to_string(),
                average(k.rating_sum, k.rated_games),
            ];
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::hover());
            if i % 2 == 1 {
                ui.painter().rect_filled(rect, 4.0, theme::ROW_ALT);
            }
            table_row(ui, rect, &cells, &shares, club, files, world, false);
        }
        // H() == -1: "Total carreira:"
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4.0, theme::CARD);
        let cells = [
            String::new(),
            t.text("player-history-career-total", None),
            totals.0.to_string(),
            totals.1.to_string(),
            totals.2.to_string(),
            totals.3.to_string(),
            totals.4.to_string(),
            totals.5.to_string(),
            average(totals.6, totals.7),
        ];
        table_row(ui, rect, &cells, &shares, None, files, world, true);
    });
}

/// A club's name; a national team carries none in the data, so its country's.
fn club_or_country_name(t: &Translator, world: &World, club: brasfoot_model::ids::ClubId) -> String {
    let name = &world.club(club).name;
    if !name.is_empty() {
        return name.clone();
    }
    match world.game.countries.iter().find(|&&k| world.country(k).national_team == Some(club)) {
        Some(&k) => crate::screens::new_game::country_name(t, world.country(k).country),
        None => String::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn table_row(ui: &mut egui::Ui, rect: egui::Rect, cells: &[String], shares: &[f32], club: Option<brasfoot_model::ids::ClubId>, files: &GameFiles, world: &World, bold: bool) {
    let mut x = rect.left();
    for (i, (text, share)) in cells.iter().zip(shares).enumerate() {
        let w = rect.width() * share;
        let cell = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, rect.height()));
        x += w;
        let font = if bold || i == 0 { theme::bold(12.0) } else { theme::regular(12.0) };
        if i == 1 {
            let mut left = cell.left() + 6.0;
            if let Some(c) = club {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_center_size(egui::pos2(left + 8.0, cell.center().y), egui::vec2(16.0, 16.0))));
                widgets::crest(&mut child, files, world, c, 16.0);
                left += 22.0;
            }
            ui.painter().with_clip_rect(cell).text(egui::pos2(left, cell.center().y), egui::Align2::LEFT_CENTER, text, font, theme::TEXT);
        } else {
            ui.painter().text(cell.center(), egui::Align2::CENTER_CENTER, text, font, theme::TEXT);
        }
    }
}

/// `dk.vN` (`b.T`, `b.aN`): this season's matches, the date, the clubs, the score and his
/// rating (red under 5, green over 7). Clicking a played match opens its details.
fn season_matches(ui: &mut egui::Ui, t: &Translator, _files: &GameFiles, s: &CareerScreen, p: PlayerId, height: f32) -> Option<MatchId> {
    let world = &s.career.world;
    heading(ui, "player-history-season-heading", t);
    let shares = [0.20, 0.30, 0.12, 0.26, 0.12];
    let header = [String::new(), String::new(), String::new(), String::new(), t.text("player-history-column-rating", None)];
    header_row(ui, &header.into_iter().zip(shares).collect::<Vec<_>>());
    let width = ui.available_width();
    let x = world.player(p);
    let mut inspected = None;
    egui::ScrollArea::vertical().id_salt(("player-matches", p)).max_height(height - 40.0).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if x.ratings.is_empty() {
            ui.label(egui::RichText::new(t.text("player-history-no-matches", None)).color(theme::MUTED));
        }
        for (i, r) in x.ratings.iter().enumerate() {
            // best.J: the day of the calendar and the match of that day
            let day = usize::try_from(r.day).ok().and_then(|d| world.game.days.get(d));
            let m = day.and_then(|d| usize::try_from(r.match_index).ok().and_then(|i| d.matches.get(i))).copied();
            let clickable = m.is_some_and(|id| world.game_match(id).played);
            let sense = if clickable { egui::Sense::click() } else { egui::Sense::hover() };
            let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 26.0), sense);
            let base = if i % 2 == 1 { theme::ROW_ALT } else { theme::PANEL };
            let hover = if clickable { motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER) } else { 0.0 };
            if i % 2 == 1 || hover > 0.0 {
                ui.painter().rect_filled(rect, 4.0, motion::mix(base, theme::HOVER, hover));
            }
            if clickable {
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t.text("match-details-row-tip", None));
                if response.clicked() {
                    inspected = m;
                }
            }
            let mut x0 = rect.left();
            let mut next = |share: f32| {
                let cell = egui::Rect::from_min_size(egui::pos2(x0, rect.top()), egui::vec2(rect.width() * share, rect.height()));
                x0 += rect.width() * share;
                cell
            };
            let date = next(shares[0]);
            if let Some(d) = day {
                ui.painter().text(egui::pos2(date.left() + 6.0, date.center().y), egui::Align2::LEFT_CENTER, format::date(t, &s.career.runtime.clock, d.date), theme::regular(12.0), theme::MUTED);
            }
            let (home, score, away) = (next(shares[1]), next(shares[2]), next(shares[3]));
            if let Some(m) = m {
                let g = world.game_match(m);
                if let Some(h) = g.home {
                    ui.painter().with_clip_rect(home).text(egui::pos2(home.right() - 4.0, home.center().y), egui::Align2::RIGHT_CENTER, &world.club(h).name, theme::regular(12.0), theme::TEXT);
                }
                ui.painter().text(score.center(), egui::Align2::CENTER_CENTER, widgets::score(world, m), theme::bold(12.0), theme::TEXT);
                if let Some(a) = g.away {
                    ui.painter().with_clip_rect(away).text(egui::pos2(away.left() + 4.0, away.center().y), egui::Align2::LEFT_CENTER, &world.club(a).name, theme::regular(12.0), theme::TEXT);
                }
            }
            let cell = next(shares[4]);
            ui.painter().text(cell.center(), egui::Align2::CENTER_CENTER, rating_text(t, r.rating), theme::bold(12.0), widgets::rating_color(r.rating));
        }
    });
    inspected
}
