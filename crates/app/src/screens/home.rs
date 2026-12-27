//! The main screen (`a.eg`): on the left the club card, next match, `Escalar Time` and the
//! selected player's card `components.m`; on the right the squad table (`b.Q`, with the mod's
//! Rating column). The original paints the left side in the club's colors (`ah.kB()`,
//! `ah.kC()`) and lets the player change them (`J-a-bb`); here the whole app keeps one theme.

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::PlayerId;
use eframe::egui::{self, Color32, Stroke};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::{contract, player_actions, player_table};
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

fn club_panel(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, text: Color32, back: Color32) {
    // a short window takes its height from the gaps, or the player's card would be cut
    let tight = ui.available_height() < COMFORTABLE;
    let gap = if tight { 0.5 } else { 1.0 };
    if tight {
        ui.spacing_mut().item_spacing.y = 2.0;
    }
    let mut open_messages = false;
    let (mut open_record, mut open_loans, mut open_finances) = (false, false, false);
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
            let icon = widgets::icon_button(ui, glyphs::MESSAGES, 18.0, if unread > 0 { theme::ACCENT } else { theme::MUTED }, true);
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
            Some(place) => t.text("home-league-place", Some(&args([("competition", name), ("place", place.to_string())]))),
            None => name,
        };
        ui.label(egui::RichText::new(line).font(theme::regular(12.0)).color(text));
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
    if open_messages {
        s.messages_state = Default::default();
        s.messages_open = true;
    }
    ui.add_space(10.0 * gap);
    if next_match(s, ui, t, files, text, back) {
        s.open_head_to_head();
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
/// True when the head-to-head icon (`zb`) was clicked.
fn next_match(s: &CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, text: Color32, back: Color32) -> bool {
    let mut open_head_to_head = false;
    let world = &s.career.world;
    let Some(m) = view::next_match(world, s.club) else {
        ui.label(egui::RichText::new(t.text("home-no-next-match", None)).color(text));
        return false;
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
            });
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            // zb: the head-to-head with this opponent
            if widgets::icon_button(ui, glyphs::HEAD_TO_HEAD, 18.0, theme::ACCENT, true).on_hover_text(t.text("history-menu-head-to-head", None)).clicked() {
                open_head_to_head = true;
            }
        });
    });
    open_head_to_head
}

/// The height of the buttons at the column's bottom (`widgets::icon_button` of 24).
const BOTTOM_BUTTON: f32 = 34.0;
/// The height of their row, with its gap.
const BOTTOM_BAR: f32 = 46.0;
/// The height the left panel's content takes with its gaps whole.
const COMFORTABLE: f32 = 690.0;

/// `components.m`: the selected player.
fn player_card(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, p: PlayerId, text: Color32, back: Color32) {
    let (name, country, position, side, age, contract_until, injured_until, is_injured, market_value, salary, assists, goals, games, career, average, career_average) = {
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
            widgets::position_with_role(t, world, p),
            x.side,
            x.age,
            x.contract_until,
            x.injured_until,
            x.is_injured(today),
            x.market_value,
            x.salary,
            assists,
            goals,
            games,
            career,
            average,
            career_average,
        )
    };
    egui::Frame::new().fill(theme::CARD).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(6).inner_margin(8).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // another player's card fades in
        let shown = motion::since_change(ui.ctx(), egui::Id::unique("player-card"), egui::Id::unique(p).value(), motion::CONTENT);
        ui.multiply_opacity(0.25 + 0.75 * shown);
        let gap = ui.spacing().item_spacing.y;
        // the name strip with the flag
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width() * 0.78, 20.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4.0, back);
        let mut x0 = rect.left() + 4.0;
        if let Some(uri) = files.jar_image(ui.ctx(), &format!("aflags/{}.png", country)) {
            // the flags are square: drawn square, not squeezed
            egui::Image::new(uri).paint_at(ui, egui::Rect::from_min_size(egui::pos2(x0, rect.top() + 3.0), egui::vec2(14.0, 14.0)));
            x0 += 19.0;
        }
        let fitted = widgets::fit_text(ui.painter(), &name, theme::bold(12.0), rect.right() - x0 - 4.0);
        ui.painter().text(egui::pos2(x0, rect.center().y), egui::Align2::LEFT_CENTER, fitted, theme::bold(12.0), text);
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
        });
        ui.add_space(gap);
        let small = |ui: &mut egui::Ui, s: String| {
            ui.label(egui::RichText::new(s).font(theme::regular(11.0)).color(text));
        };
        small(ui, t.text("player-line-long", Some(&args([("position", position), ("side", t.text(&format!("side-{}", side), None)), ("age", age.to_string())]))));
        if is_injured {
            small(ui, t.text("player-injured-until", Some(&args([("date", format::date_medium(t, &s.career.runtime.clock, injured_until))]))));
        } else {
            let line = t.text("player-contract-until", Some(&args([("date", format::date_medium(t, &s.career.runtime.clock, contract_until))])));
            // not in the game: a contract ending within a month (eg.qr()'s warning) stands out
            if s.career.world.player(p).contract_days_left(s.career.world.today_millis()) < 31 {
                ui.horizontal(|ui| {
                    widgets::icon_glyph(ui, glyphs::HOURGLASS, 12.0, theme::WARN);
                    ui.label(egui::RichText::new(line).font(theme::bold(11.0)).color(theme::WARN));
                });
            } else {
                small(ui, line);
            }
        }
        ui.add_space(gap * 1.5);
        // value and salary wrap on a narrow card
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(t.text("player-value", None)).font(theme::bold(11.0)).color(text));
            ui.label(egui::RichText::new(format::money(t, market_value as i64)).font(theme::regular(11.0)).color(text));
            ui.label(egui::RichText::new(t.text("player-salary", None)).font(theme::bold(11.0)).color(text));
            ui.label(egui::RichText::new(format::money(t, salary as i64)).font(theme::regular(11.0)).color(text));
        });
        ui.add_space(gap);
        // the stats grid: right-aligned titles, then season, career and current competition
        // the columns follow the card's width: the titles take 30%, the three columns share the
        // rest, and a long column title goes on two lines
        let width = ui.available_width();
        let column = width * 0.70 / 3.0;
        let centers = [width * 0.30 + column * 0.5, width * 0.30 + column * 1.5, width * 0.30 + column * 2.5];
        let header = [t.text("player-card-season", None), t.text("player-card-career", None), t.text("player-card-competition", None)];
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::hover());
        for (i, h) in header.iter().enumerate() {
            let job = egui::text::LayoutJob::simple(h.clone(), theme::regular(9.0), theme::MUTED, column);
            let mut job = job;
            job.halign = egui::Align::Center;
            let galley = ui.painter().layout_job(job);
            let pos = egui::pos2(rect.left() + centers[i], rect.bottom() - galley.size().y);
            ui.painter().galley(pos, galley, theme::MUTED);
        }
        for (key, a, b) in [
            ("player-card-games", games.to_string(), career[0].to_string()),
            ("player-card-goals", goals.to_string(), career[1].to_string()),
            ("player-card-assists", assists.to_string(), career[5].to_string()),
            ("player-card-average", average.clone(), career_average.clone()),
        ] {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 16.0), egui::Sense::hover());
            let p = ui.painter();
            p.text(egui::pos2(rect.left() + width * 0.29, rect.center().y), egui::Align2::RIGHT_CENTER, t.text(key, None), theme::bold(10.0), text);
            for (i, v) in [&a, &b, &a].into_iter().enumerate() {
                p.text(egui::pos2(rect.left() + centers[i], rect.center().y), egui::Align2::CENTER_CENTER, v, theme::regular(10.0), text);
            }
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
        next_competition: view::next_match(world, s.club).and_then(|m| world.game_match(m).competition).filter(|&c| world.competition(c).kind != 0),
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
