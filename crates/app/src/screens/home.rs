//! The main screen (`a.eg`): on the left the club card, next match, `Escalar Time` and the
//! selected player's card `components.m`; on the right the squad table (`b.Q`, with the mod's
//! Rating column). The original paints the left side in the club's colors (`ah.kB()`,
//! `ah.kC()`) and lets the player change them (`J-a-bb`); here the whole app keeps one theme.

use brasfoot_engine::simulate::event_kind;
use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::{ClubId, CompetitionId, PlayerId};
use brasfoot_model::world::World;
use eframe::egui::{self, Color32, Stroke};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::{contract, player_actions, player_table, round};
use crate::screens::widgets::{self, crest};
use crate::{format, glyphs, motion, theme, view};

const LEFT: f32 = 300.0;
/// The room the squad table leaves for the names before the other columns grow.
const NAME_WIDTH: f32 = 180.0;
/// The gap between the toolbar and the two panels.
const PANELS_TOP: f32 = 6.0;

pub fn show(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    let height = ui.available_height();
    // both panels, borders included: they start and end together
    let panel = height - PANELS_TOP;
    egui::Frame::new().fill(theme::BACKGROUND).inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 0 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_height(height);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.vertical(|ui| {
                ui.add_space(PANELS_TOP);
                egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(8).inner_margin(10).show(ui, |ui| {
                    ui.set_width(LEFT - 36.0);
                    ui.set_max_width(LEFT - 36.0);
                    ui.set_height(panel - 22.0);
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    club_panel(s, ui, t, files, theme::TEXT, theme::HEADER);
                });
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(PANELS_TOP);
                egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(8).show(ui, |ui| {
                    ui.set_width((ui.available_width() - 2.0).max(0.0));
                    ui.set_height(panel - 2.0);
                    ui.vertical(|ui| {
                        egui::ScrollArea::horizontal().id_salt("squad-scroll").show(ui, |ui| squad_table(s, ui, t, files));
                    });
                });
            });
        });
    });
}

/// The squad as the main screen lists it (`h.y`, `h.a.abe`): position, style, strength, stars
/// first. The original sorts the player's squad in place each time it builds this screen
/// (`eg.qJ`); that comes with the human club's day.
fn listed_squad(world: &brasfoot_model::world::World, club: brasfoot_model::ids::ClubId) -> Vec<PlayerId> {
    let mut squad = world.club(club).squad.clone();
    squad.sort_by(|&a, &b| {
        let (x, y) = (world.player(a), world.player(b));
        x.position.cmp(&y.position).then(x.style.cmp(&y.style)).then(y.strength.cmp(&x.strength)).then(y.star.cmp(&x.star))
    });
    squad
}

/// The club's cash with its icon; with a `tip` it is a button that says what it opens. True when
/// clicked.
fn cash(ui: &mut egui::Ui, amount: &str, text: Color32, tip: Option<String>) -> bool {
    const ICON: f32 = 18.0;
    let galley = ui.painter().layout_no_wrap(amount.to_owned(), theme::regular(11.0), text);
    let size = egui::vec2(ICON + 6.0 + galley.size().x, ICON);
    let (rect, response) = ui.allocate_exact_size(size, if tip.is_some() { egui::Sense::click() } else { egui::Sense::hover() });
    let hover = crate::motion::toward(ui.ctx(), response.id, tip.is_some() && response.hovered(), crate::motion::HOVER);
    ui.painter().rect_filled(rect.expand2(egui::vec2(5.0, 3.0)), 6.0, theme::PANEL_HIGH.gamma_multiply(hover));
    widgets::paint_icon(ui.painter(), egui::Rect::from_min_size(rect.min, egui::vec2(ICON, ICON)), glyphs::CASH, theme::GOOD);
    ui.painter().galley(egui::pos2(rect.left() + ICON + 6.0, rect.center().y - galley.size().y / 2.0), galley, text);
    let Some(tip) = tip else { return false };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &tip));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
}

/// What a click on the next match opens.
#[derive(Clone, Copy)]
enum Opens {
    HeadToHead,
    Rival(ClubId),
}

/// Makes `response` a button that says what it opens; `under` is the shape kept before its content
/// for the light under the mouse. True when clicked. Not in the original, where only the toolbar
/// opens the teams and the tables.
fn link(ui: &egui::Ui, under: egui::layers::ShapeIdx, response: egui::Response, tip: String) -> bool {
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    ui.painter().set(under, egui::Shape::rect_filled(response.rect.expand2(egui::vec2(4.0, 1.0)), 4.0, theme::PANEL_HIGH.gamma_multiply(hover)));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &tip));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
}

fn club_panel(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, text: Color32, back: Color32) {
    // a short window takes its height from the gaps, or the player's card would be cut
    let tight = ui.available_height() < COMFORTABLE;
    let gap = if tight { 0.5 } else { 1.0 };
    if tight {
        ui.spacing_mut().item_spacing.y = 2.0;
    }
    let mut open_messages = false;
    let (mut open_record, mut open_loans, mut open_finances) = (false, false, false);
    let mut open_table = None;
    let world = &s.career.world;
    let club = world.club(s.club);
    // `Fq`, `ug`, `a_`: the crest, the club's name and the coach's
    ui.horizontal(|ui| {
        crest(ui, files, world, s.club, 60.0);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(10.0);
            ui.label(egui::RichText::new(&club.name).font(theme::bold(16.0)).color(text));
            if let Some(coach) = club.coach {
                ui.label(egui::RichText::new(&world.coach(coach).name).font(theme::regular(12.0)).color(theme::MUTED));
            }
            if let Some(mine) = s.career.human_club().filter(|&mine| s.club != mine)
                && super::controls::compact_button(ui, &format!("← {}", t.text("home-back-to-my-club", None)), super::controls::Kind::Secondary, true).clicked()
            {
                s.club = mine;
                s.selected_player = None;
            }
        });
    });
    ui.add_space(10.0 * gap);
    ui.horizontal(|ui| {
        // not in the game: the player's own cash opens the finances, as the toolbar does
        let own = s.career.human_club() == Some(s.club);
        if cash(ui, &format::money(t, club.cash), text, own.then(|| t.text("toolbar-finances", None))) {
            open_finances = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // ze: the unread messages; a click opens the message center (eg.rm())
            let unread = club.coach.map(|c| world.coach(c).messages.iter().filter(|m| !m.read).count()).unwrap_or(0);
            let label = ui.add(egui::Label::new(egui::RichText::new(unread.to_string()).font(theme::bold(12.0)).color(if unread > 0 { theme::TEXT } else { theme::MUTED })).sense(egui::Sense::click()));
            let icon = widgets::icon_button(ui, glyphs::MESSAGES, 18.0, if unread > 0 { theme::ACCENT } else { theme::MUTED }, true).on_hover_text(t.text("home-messages", None));
            if (label.clicked() || icon.clicked()) && s.career.human_club().is_some() {
                open_messages = true;
            }
        });
    });
    // `uh`: the next match's competition, with the club's place from the second round on
    if let Some(m) = view::next_match(world, s.club)
        && let Some(c) = world.game_match(m).competition
    {
        let name = widgets::competition_name(t, world, c);
        let line = match view::shown_place(world, world.game_match(m).stage, s.club) {
            Some(place) => t.text("home-league-place", Some(&args([("competition", name.clone()), ("place", place.to_string())]))),
            None => name.clone(),
        };
        let under = ui.painter().add(egui::Shape::Noop);
        let label = ui.label(egui::RichText::new(line).font(theme::regular(12.0)).color(text));
        if view::competitions(world).contains(&c) {
            let response = ui.interact(label.rect, ui.scope_id().with("competition"), egui::Sense::click());
            if link(ui, under, response, t.text("home-open-table", Some(&args([("competition", name)])))) {
                open_table = Some(c);
            }
        }
    }
    ui.add_space(8.0 * gap);
    if let Some(coach) = club.coach {
        let c = world.coach(coach);
        let fan_tip = fan_tooltip(t, world, &s.career.systems.config);
        ui.columns(2, |cols| {
            cols[0].label(egui::RichText::new(t.text("home-board-confidence", None)).font(theme::bold(11.0)).color(text));
            widgets::club_bar(&mut cols[0], c.board_confidence, theme::ACCENT);
            cols[1].label(egui::RichText::new(t.text("home-fan-confidence", None)).font(theme::bold(11.0)).color(text));
            widgets::club_bar(&mut cols[1], c.fan_support, theme::ACCENT).on_hover_text(fan_tip);
        });
    }
    if open_finances {
        s.finances = Some(super::finances::FinancesState::new(0));
    }
    if open_table.is_some() {
        s.open_table(open_table);
    }
    if open_messages {
        s.messages_state = Default::default();
        s.messages_open = true;
    }
    ui.add_space(10.0 * gap);
    match next_match(s, ui, t, files, text, back) {
        Some(Opens::HeadToHead) => s.open_head_to_head(),
        Some(Opens::Rival(c)) => s.open_club(c),
        None => {}
    }
    ui.add_space(8.0 * gap);
    s.play_button(ui, t, files);
    ui.add_space(6.0 * gap);
    if s.selected_player.is_some_and(|p| s.career.world.player(p).club != Some(s.club)) {
        s.selected_player = None;
    }
    let opt_p = s.selected_player.or_else(|| listed_squad(&s.career.world, s.club).first().copied());
    if let Some(p) = opt_p {
        // the card never runs into the buttons at the bottom: on a short window it scrolls
        let room = (ui.available_height() - BOTTOM_BAR).max(60.0);
        egui::ScrollArea::vertical().id_salt("player-card").max_height(room).auto_shrink([false, true]).show(ui, |ui| {
            if tight {
                ui.spacing_mut().item_spacing.y = 1.0;
            }
            player_card(s, ui, t, files, p, text, back);
        });
    }
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        // `Iv`: trophy gallery, the club's record, loaned players; and the squad count. The
        // first button of the original, the screen's colors, has no place with one theme. The row
        // asks for its buttons' height: a plain one would run out of the panel by the difference.
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), BOTTOM_BUTTON), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            if widgets::icon_button(ui, glyphs::TROPHY, 24.0, theme::STAR, true).on_hover_text(t.text("trophies-title", None)).clicked() {
                s.trophies_club = Some(s.club);
                s.trophies_open = true;
            }
            ui.add_space(10.0);
            if widgets::icon_button(ui, glyphs::CLUB_RECORD, 24.0, theme::ACCENT, true).on_hover_text(t.text("home-club-record", None)).clicked() {
                open_record = true;
            }
            ui.add_space(10.0);
            if widgets::icon_button(ui, glyphs::LOANS, 24.0, theme::GOOD, true).on_hover_text(t.text("home-loaned-players", None)).clicked() {
                open_loans = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| {
                ui.label(egui::RichText::new(t.text("squad-count", Some(&args([("count", s.career.world.club(s.club).squad.len())])))).font(theme::regular(11.0)).color(text));
                widgets::icon_glyph(ui, glyphs::USERS, 14.0, theme::MUTED);
            });
        });
    });
    // HY: qP, the club's history (J-a-hw); Ic: qO, the loans (J-a-bs)
    if open_record {
        s.club_history = Some(s.club);
    }
    if open_loans {
        s.loans = Some(s.club);
    }
}

/// The `Próximo Jogo` strip, the rival and the round (`vz`, `yt`, `vw`, `Bj`, `zb`).
/// What was clicked: the head-to-head icon (`zb`) or the rest of the rival's block.
fn next_match(s: &CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, text: Color32, back: Color32) -> Option<Opens> {
    let mut opens = None;
    let world = &s.career.world;
    let Some(m) = view::next_match(world, s.club) else {
        ui.label(egui::RichText::new(t.text("home-no-next-match", None)).color(text));
        return None;
    };
    let g = world.game_match(m);
    let home = g.home == Some(s.club);
    let derby = brasfoot_simulation::matchday_rivalry(world, m);
    let key = match (home, derby) {
        (true, false) => "home-next-home",
        (false, false) => "home-next-away",
        (true, true) => "home-next-home-derby",
        (false, true) => "home-next-away-derby",
    };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 27.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 4.0, back);
    ui.painter().text(rect.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, t.text(key, None), theme::bold(11.0), text);
    ui.add_space(ui.spacing().item_spacing.y * 2.0);
    let rival = if home { g.away } else { g.home };
    let under = ui.painter().add(egui::Shape::Noop);
    let sense = if rival.is_some() { egui::Sense::click() } else { egui::Sense::hover() };
    let block = ui.scope_builder(egui::UiBuilder::new().id_salt("rival-block").sense(sense), |ui| {
        ui.horizontal(|ui| {
            if let Some(r) = rival {
                if files.crest(ui.ctx(), &world.club(r).file_ref).is_some() || widgets::designed_crest(world, r).is_some() {
                    crest(ui, files, world, r, 50.0);
                }
                ui.vertical(|ui| {
                    let name = match view::shown_place(world, g.stage, r) {
                        Some(p) => t.text("home-rival-place", Some(&args([("club", world.club(r).name.clone()), ("place", p.to_string())]))),
                        None => world.club(r).name.clone(),
                    };
                    ui.label(egui::RichText::new(name).font(theme::regular(13.0)).color(text));
                    ui.label(egui::RichText::new(widgets::match_round_text(t, world, m)).font(theme::regular(12.0)).color(text));
                    // not in the game: the match's kick-off slot
                    let clock = &s.career.runtime.clock;
                    if let (Some(k), Some(day)) = (crate::kickoff::Kickoffs::new(world).of(world, clock, m), world.game.days.get(g.day.max(0) as usize)) {
                        ui.label(egui::RichText::new(format::kickoff_with_date(t, clock, day.date, k)).font(theme::regular(11.0)).color(theme::MUTED));
                    }
                    // not in the game: the first leg, before the second; room for the icon on the right
                    if let Some(first) = widgets::first_leg_fitted(ui.painter(), t, world, m, theme::bold(11.0), ui.available_width() - 36.0) {
                        ui.label(egui::RichText::new(first).font(theme::bold(11.0)).color(theme::STAR));
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                // zb: the head-to-head with this opponent
                if widgets::icon_button(ui, glyphs::HEAD_TO_HEAD, 18.0, theme::ACCENT, true).on_hover_text(t.text("history-menu-head-to-head", None)).clicked() {
                    opens = Some(Opens::HeadToHead);
                }
            });
        });
    }).response;
    let tip = |r: ClubId| {
        let open = t.text("home-open-club", Some(&args([("club", world.club(r).name.clone())])));
        match widgets::first_leg_text(t, world, m) {
            Some(first) => format!("{open}\n{}", t.text("first-leg", Some(&args([("score", first)])))),
            None => open,
        }
    };
    if let Some(r) = rival
        && link(ui, under, block, tip(r))
    {
        opens = Some(Opens::Rival(r));
    }
    opens
}

/// The height of the buttons at the column's bottom (`widgets::icon_button` of 24).
const BOTTOM_BUTTON: f32 = 34.0;
/// The height of their row, with its gap.
const BOTTOM_BAR: f32 = 46.0;
/// The height the left panel's content takes with its gaps whole.
const COMFORTABLE: f32 = 690.0;

/// A mark of `player_status`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum StatusMark {
    /// The icon of a match event (`event_kind`).
    Event(i32),
    /// The yellow cards that do not suspend yet.
    Yellows(i32),
    Icon(&'static str, Color32),
}

/// What there is to know of a player's situation, the most pressing first, each with its
/// explanation: injured, suspended or with yellow cards in the next match's competition, a
/// contract about to end, on loan, listed. Not in the original: it only shows the end of the
/// injury.
fn player_status(s: &CareerScreen, t: &Translator, p: PlayerId) -> Vec<(StatusMark, String)> {
    let world = &s.career.world;
    let x = world.player(p);
    let today = world.today_millis();
    let date = |millis: i64| format::date_medium(t, &s.career.runtime.clock, millis);
    let mut marks = Vec::new();
    if x.is_injured(today) {
        marks.push((StatusMark::Event(event_kind::INJURY), t.text("player-injured-until", Some(&args([("date", date(x.injured_until))])))));
    }
    if let Some(cards) = next_competition(world, s.club).and_then(|c| x.competition_stats.iter().find(|h| h.competition_id == Some(c))) {
        if cards.is_suspended() {
            let kind = if cards.red_cards >= 1 { event_kind::RED } else { event_kind::SECOND_YELLOW };
            // the three yellow cards are one match, each red card pending another
            let matches = cards.red_cards.max(0) + i32::from(cards.yellow_cards >= 3);
            marks.push((StatusMark::Event(kind), t.text("player-status-suspended", Some(&args([("count", matches)])))));
        } else if cards.yellow_cards > 0 {
            marks.push((StatusMark::Yellows(cards.yellow_cards), t.text("player-status-yellows", Some(&args([("count", cards.yellow_cards)])))));
        }
    }
    if x.contract_days_left(today) < 31 {
        marks.push((StatusMark::Icon(glyphs::HOURGLASS, theme::WARN), t.text("player-contract-until", Some(&args([("date", date(x.contract_until))])))));
    }
    if x.on_loan {
        marks.push((StatusMark::Icon(glyphs::LOANS, theme::ACCENT), t.text("player-status-on-loan", None)));
    } else if x.listed_for_loan {
        marks.push((StatusMark::Icon(glyphs::LOANS, theme::GOOD), t.text("player-status-for-loan", None)));
    }
    if x.listed_for_sale {
        marks.push((StatusMark::Icon(glyphs::FOR_SALE, theme::GOOD), t.text("player-status-for-sale", None)));
    }
    marks
}

/// The competition of the club's next match, when its cards count.
fn next_competition(world: &World, club: ClubId) -> Option<CompetitionId> {
    view::next_match(world, club).and_then(|m| world.game_match(m).competition).filter(|&c| world.competition(c).kind != 0)
}

/// The overall's gauge and the energy, at the right end of two rows of the player's card.
const OVERALL_GAUGE: egui::Vec2 = egui::vec2(30.0, 28.0);
const ENERGY_LINE: egui::Vec2 = egui::vec2(70.0, 22.0);

/// How much of its color the empty part of the gauge and of the energy's line keeps.
const EMPTY_PART: f32 = 0.22;

/// The overall inside an arc open at the bottom, filled up to it (out of 100) in its color.
fn paint_overall(painter: &egui::Painter, rect: egui::Rect, overall: i32, text: Color32) {
    let color = theme::rating_color(overall);
    let center = rect.center() + egui::vec2(0.0, 1.5);
    let arc = |part: f32| -> Vec<egui::Pos2> {
        // three quarters of a turn, from the bottom left
        (0..=40).map(|k| center + egui::Vec2::angled(std::f32::consts::TAU * (0.375 + 0.75 * part * k as f32 / 40.0)) * 13.0).collect()
    };
    painter.add(egui::Shape::line(arc(1.0), Stroke::new(3.0, color.gamma_multiply(EMPTY_PART))));
    painter.add(egui::Shape::line(arc(overall.clamp(1, 100) as f32 / 100.0), Stroke::new(3.0, color)));
    painter.text(center, egui::Align2::CENTER_CENTER, overall.to_string(), theme::bold(13.0), text);
}

/// The energy's percentage over a thin line filled up to it, both in its color.
fn paint_energy(painter: &egui::Painter, rect: egui::Rect, energy: i32) {
    let color = theme::energy_color(energy);
    let line = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.center().y + 5.0), egui::pos2(rect.right(), rect.center().y + 10.0));
    painter.text(rect.right_center() - egui::vec2(0.0, 4.0), egui::Align2::RIGHT_CENTER, format!("{energy}%"), theme::bold(12.0), color);
    painter.rect_filled(line, 2.5, color.gamma_multiply(EMPTY_PART));
    painter.rect_filled(egui::Rect::from_min_size(line.min, egui::vec2(line.width() * energy.clamp(0, 100) as f32 / 100.0, line.height())), 2.5, color);
}

/// `components.m`: the selected player.
fn player_card(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, p: PlayerId, text: Color32, back: Color32) {
    let (name, country, position, position_name, side, age, contract_until, injured_until, is_injured, market_value, salary, fitness, overall, assists, goals, games, career, average, career_average) = {
        let world = &s.career.world;
        let x = world.player(p);
        let today = world.today_millis();
        let (assists, goals, games) = x.season_totals(world.season());
        let career = x.career_totals();
        let average = x.season_average_rating().map(|r| format::rating(t, r)).unwrap_or_else(|| "--".into());
        let career_average = x.career_average_rating().map(|r| format::rating(t, r)).unwrap_or_else(|| "--".into());
        (
            x.name.clone(),
            x.country,
            x.position,
            widgets::position_with_role(t, world, p),
            x.side,
            x.age,
            x.contract_until,
            x.injured_until,
            x.is_injured(today),
            x.market_value,
            x.salary,
            x.fitness,
            brasfoot_engine::tactics::best_value(world, p),
            assists,
            goals,
            games,
            career,
            average,
            career_average,
        )
    };
    // the next match's competition: its name and the player's games, goals, assists and average
    // in it
    let world = &s.career.world;
    let competition = next_competition(world, s.club);
    let competition_name = competition.map(|c| widgets::competition_name(t, world, c));
    let in_competition = competition.map_or_else(
        || std::array::from_fn(|_| "--".to_owned()),
        |c| {
            let h = world.player(p).competition_stats.iter().find(|h| h.competition_id == Some(c)).cloned().unwrap_or_default();
            let average = if h.rated_games > 0 { format::rating(t, h.rating_sum / h.rated_games as f64) } else { "--".into() };
            [h.games.to_string(), h.goals.to_string(), h.assists.to_string(), average]
        },
    );
    egui::Frame::new().fill(theme::CARD).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(6).inner_margin(8).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // another player's card fades in
        let shown = motion::since_change(ui.ctx(), egui::Id::unique("player-card"), egui::Id::unique(p).value(), motion::CONTENT);
        ui.multiply_opacity(0.25 + 0.75 * shown);
        let gap = ui.spacing().item_spacing.y;
        // the name strip with the flag, and the player's status at its right end
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4.0, back);
        let mut x0 = rect.left() + 4.0;
        if let Some(uri) = files.jar_image(ui.ctx(), &format!("aflags/{}.png", country)) {
            // the flags are square: drawn square, not squeezed
            let flag = egui::Rect::from_min_size(egui::pos2(x0, rect.top() + 3.0), egui::vec2(14.0, 14.0));
            egui::Image::new(uri).paint_at(ui, flag);
            ui.interact(flag, ui.scope_id().with("player-flag"), egui::Sense::hover()).on_hover_text(crate::screens::new_game::country_name(t, country));
            x0 += 19.0;
        }
        let mut x1 = rect.right() - 4.0;
        for (i, (mark, tip)) in player_status(s, t, p).into_iter().enumerate() {
            let icon = egui::Rect::from_center_size(egui::pos2(x1 - 7.0, rect.center().y), egui::vec2(14.0, 14.0));
            let mut hover = icon;
            match mark {
                StatusMark::Event(kind) => round::paint_event_kind(ui.painter(), icon, kind),
                StatusMark::Yellows(count) => {
                    round::paint_event_kind(ui.painter(), icon, event_kind::YELLOW);
                    let number = ui.painter().text(icon.left_center() - egui::vec2(1.0, 0.0), egui::Align2::RIGHT_CENTER, count.to_string(), theme::bold(11.0), text);
                    hover = hover.union(number);
                }
                StatusMark::Icon(glyph, color) => widgets::paint_icon(ui.painter(), icon, glyph, color),
            }
            ui.interact(hover, ui.scope_id().with(("player-status", i)), egui::Sense::hover()).on_hover_text(tip);
            x1 = hover.left() - 4.0;
        }
        let fitted = widgets::fit_text(ui.painter(), &name, theme::bold(12.0), x1 - x0);
        ui.painter().text(egui::pos2(x0, rect.center().y), egui::Align2::LEFT_CENTER, fitted, theme::bold(12.0), text);
        ui.add_space(gap);
        // the position in its color, the side and the age, and the overall at the right end
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), OVERALL_GAUGE.y), egui::Sense::hover());
        let gauge = egui::Rect::from_min_size(rect.right_top() - egui::vec2(OVERALL_GAUGE.x, 0.0), OVERALL_GAUGE);
        paint_overall(ui.painter(), gauge, overall, text);
        ui.interact(gauge, ui.scope_id().with("player-overall"), egui::Sense::hover()).on_hover_text(t.text("player-card-overall-tip", Some(&args([("value", overall.to_string())]))));
        let painter = ui.painter();
        let title = painter.layout_no_wrap(position_name, theme::bold(10.0), Color32::WHITE);
        let chip = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - 8.0), egui::vec2(title.size().x + 10.0, 16.0));
        painter.rect_filled(chip, 4.0, theme::position_color(position));
        painter.galley(chip.center() - title.size() * 0.5, title, Color32::WHITE);
        let room = gauge.left() - chip.right() - 10.0;
        let side_and_age = |side: String| painter.layout_no_wrap(t.text("player-card-side-age", Some(&args([("side", side), ("age", age.to_string())]))), theme::regular(11.0), text);
        // beside a long position only the side's letter fits
        let mut line = side_and_age(t.text(&format!("side-{side}"), None));
        if line.size().x > room {
            line = side_and_age(widgets::side_short(t, side));
        }
        painter.galley(egui::pos2(chip.right() + 6.0, rect.center().y - line.size().y * 0.5), line, text);
        ui.add_space(gap);
        ui.horizontal(|ui| {
            // Vender (qX, a.jc) or, for a player already for sale, Retirar da Venda (qR)
            let listed = s.career.world.player(p).listed_for_sale;
            let key = if listed { "player-action-not-for-sale" } else { "player-action-for-sale" };
            if widgets::icon_button(ui, glyphs::FOR_SALE, 18.0, if listed { theme::GOOD } else { theme::STAR }, true).on_hover_text(t.text(key, None)).clicked() {
                if listed {
                    s.career.world.player_mut(p).listed_for_sale = false;
                } else {
                    player_actions::apply(s, p, player_actions::PlayerAction::Sell);
                }
            }
            ui.add_space(4.0);
            if widgets::icon_button(ui, glyphs::CONTRACT, 18.0, theme::ACCENT, true).on_hover_text(t.text("contract-title", None)).clicked() {
                s.contract_state = Some(contract::ContractState::new(&s.career.world, p));
                s.contract_open = true;
            }
            ui.add_space(4.0);
            // qW: only a player over 32 may retire
            let can = player_actions::can_retire(&s.career.world, p);
            let tip = if can { t.text("player-action-retire", None) } else { t.text("player-action-retire-age", None) };
            if widgets::icon_button(ui, glyphs::RETIRE, 18.0, theme::TEXT_RED, can).on_hover_text(tip).clicked() {
                player_actions::apply(s, p, player_actions::PlayerAction::Retire);
            }
            ui.add_space(4.0);
            if widgets::icon_button(ui, glyphs::CAREER, 18.0, theme::GOOD, true).on_hover_text(t.text("teams-tab-career", None)).clicked() {
                s.open_player = Some(p);
            }
            // the energy at the row's right end
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ENERGY_LINE.y), egui::Sense::hover());
            let energy = egui::Rect::from_min_size(rect.right_top() - egui::vec2(ENERGY_LINE.x, 0.0), ENERGY_LINE);
            paint_energy(ui.painter(), energy, fitness);
            ui.interact(energy, ui.scope_id().with("player-energy"), egui::Sense::hover()).on_hover_text(t.text("player-card-energy-tip", Some(&args([("value", fitness.to_string())]))));
        });
        ui.add_space(gap);
        // the lines of a short window are closer, or an injured player's would not fit
        let line_height = 11.0 + gap.min(3.0);
        // one fact a line, its title at the left and its value at the right
        let fact = |ui: &mut egui::Ui, key: &str, value: String, color: Color32| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), line_height), egui::Sense::hover());
            ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, t.text(key, None), theme::regular(11.0), theme::MUTED);
            ui.painter().text(rect.right_center(), egui::Align2::RIGHT_CENTER, value, theme::bold(11.0), color);
        };
        let date = |millis: i64| format::date_medium(t, &s.career.runtime.clock, millis);
        // not in the game: the end of the injury does not hide the contract's, and a contract
        // ending within a month (eg.qr()'s warning) stands out
        let ending = s.career.world.player(p).contract_days_left(s.career.world.today_millis()) < 31;
        fact(ui, "player-contract", date(contract_until), if ending { theme::WARN } else { text });
        fact(ui, "player-value", format::money(t, market_value as i64), text);
        fact(ui, "player-salary", format::money(t, salary as i64), text);
        if is_injured {
            fact(ui, "player-injured", date(injured_until), theme::TEXT_RED);
        }
        ui.add_space(gap);
        // the stats grid: the titles take 30% of the card's width, then the season, the career
        // and the current competition share the rest
        let width = ui.available_width();
        let column = width * 0.70 / 3.0;
        let centers = [width * 0.30 + column * 0.5, width * 0.30 + column * 1.5, width * 0.30 + column * 2.5];
        let header = [t.text("player-card-season", None), t.text("player-card-career", None), t.text("player-card-competition", None)];
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 16.0), egui::Sense::hover());
        ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, theme::BORDER));
        for (i, h) in header.iter().enumerate() {
            let h = widgets::fit_text(ui.painter(), h, theme::regular(9.0), column);
            ui.painter().text(egui::pos2(rect.left() + centers[i], rect.bottom()), egui::Align2::CENTER_BOTTOM, h, theme::regular(9.0), theme::MUTED);
        }
        for (key, values) in [
            ("player-card-games", [games.to_string(), career[0].to_string(), in_competition[0].clone()]),
            ("player-card-goals", [goals.to_string(), career[1].to_string(), in_competition[1].clone()]),
            ("player-card-assists", [assists.to_string(), career[5].to_string(), in_competition[2].clone()]),
            ("player-card-average", [average.clone(), career_average.clone(), in_competition[3].clone()]),
        ] {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), line_height), egui::Sense::hover());
            let p = ui.painter();
            p.text(rect.left_center(), egui::Align2::LEFT_CENTER, t.text(key, None), theme::regular(11.0), theme::MUTED);
            for (i, v) in values.into_iter().enumerate() {
                p.text(egui::pos2(rect.left() + centers[i], rect.center().y), egui::Align2::CENTER_CENTER, v, theme::bold(11.0), text);
            }
        }
        // the column says which competition it is, over its title and its numbers
        if let Some(name) = competition_name {
            let left = rect.left() + centers[2] - column * 0.5;
            let whole = egui::Rect::from_min_max(egui::pos2(left, rect.top()), egui::pos2(left + column, ui.min_rect().bottom()));
            ui.interact(whole, ui.scope_id().with("player-competition"), egui::Sense::hover()).on_hover_text(name);
        }
    });
}

fn squad_table(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    use player_table::{Cell, Column, Row, RowContext, Sort, Standard};
    const LIST: [Standard; 15] = [
        Standard::Position,
        Standard::Marker,
        Standard::Name,
        Standard::Side,
        Standard::Skills,
        Standard::Energy,
        Standard::Salary,
        Standard::Value,
        Standard::Goals,
        Standard::Traits,
        Standard::Age,
        Standard::CareerGoals,
        Standard::Assists,
        Standard::Average,
        Standard::Rating,
    ];
    let list = &LIST;
    let world = &s.career.world;
    // the first column is blank, as in the game
    let mut columns = vec![Column::new("", 20.0)];
    columns.extend(player_table::standard_columns(world, list));
    // a wide table gives the room to every column, not only to the names; the smallest window
    // takes a little from each, or the last one would be cut
    let fixed: f32 = columns.iter().map(|c| c.width).sum();
    let spread = (ui.available_width() / (fixed + NAME_WIDTH)).max(0.9);
    for column in &mut columns {
        column.width *= spread;
    }
    let context = RowContext {
        today: world.today_millis(),
        next_competition: next_competition(world, s.club),
    };
    let rows: Vec<Row> = listed_squad(world, s.club)
        .into_iter()
        .map(|p| {
            let mut cells = vec![(Cell::Empty, Sort::Number(0.0))];
            cells.extend(player_table::standard_cells(world, t, p, &context, list));
            Row { player: p, cells }
        })
        .collect();
    let human_squad = s.career.human_club() == Some(s.club);
    let mut action = None;
    let mut menu = |ui: &mut egui::Ui, p: PlayerId| {
        if let Some(a) = player_actions::context_menu(ui, t, world, p) {
            action = Some((p, a));
        }
    };
    let mut sort = s.squad_sort;
    let out = player_table::Table {
        id: "squad",
        columns: &columns,
        sort: &mut sort,
        current: s.selected_player,
        selection: None,
        context_menu: if human_squad { Some(&mut menu) } else { None },
    }
    .show(ui, t, files, rows);
    s.squad_sort = sort;
    if let Some(p) = out.clicked {
        s.selected_player = Some(p);
        ui.ctx().request_repaint();
    }
    if let Some(p) = out.opened {
        s.open_player = Some(p);
    }
    if let Some((p, a)) = action {
        player_actions::apply(s, p, a);
    }
}

/// `Torcida.dica()`: tooltip for the fan confidence bar on the main screen.
fn fan_tooltip(t: &Translator, world: &brasfoot_model::world::World, config: &brasfoot_systems::config::ModConfig) -> String {
    let conf = brasfoot_systems::fans::confidence(world);
    let members = format::mi(t, brasfoot_systems::fans::monthly_members(world, config));
    let mut lines = vec![
        t.text("fans-tooltip-header", Some(&args([("value", conf.to_string())]))),
        t.text("fans-tooltip-members", Some(&args([("amount", members)]))),
    ];
    let reasons = &world.mods.fans.reasons;
    if !reasons.is_empty() {
        lines.push(String::new());
        lines.push(t.text("fans-tooltip-recent", None));
        for r in reasons.iter().rev().take(6) {
            let effect = if r.change > 0 { format!("+{}", r.change) } else { r.change.to_string() };
            let why = brasfoot_i18n::labels::fan_event(t, &r.why);
            lines.push(t.text("fans-tooltip-reason-line", Some(&args([("effect", effect), ("why", why)]))));
        }
    }
    lines.join("\n")
}
