//! "Preços por competição": the ticket prices of the player's ground in each competition the club
//! can play at home. Not in the original nor in the mod, which have one price for every match.

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::ClubId;
use neofoot_model::mods::TicketPrices;
use neofoot_model::saved::CompetitionKind;
use neofoot_model::world::World;
use neofoot_engine::stadium::{default_prices, price_effect, ticket_prices};
use eframe::egui::{self, Align2, Color32, Rect, Stroke, pos2, vec2};

use super::stadium_tab::{line, number, place};
use super::{AssetsState, MAX_PRICE, SECTORS};
use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::modkit::{GOLD, GREEN};
use crate::screens::widgets::{self, ClubPicture};
use crate::screens::{controls, menu};
use crate::theme;

/// The national league, whose price is the stadium's own.
const LEAGUE: i32 = 1;
const BRAZIL: i32 = 29;
const ROW: f32 = 48.0;

/// A competition in the window, not saved until "Salvar".
pub(super) struct Row {
    kind: i32,
    name: String,
    suggested: [i32; 4],
    prices: [i64; 4],
    auto: bool,
}

/// The competitions a club plays at its ground, the league first.
fn competitions(world: &World, club: ClubId, t: &Translator) -> Vec<(i32, String)> {
    let c = world.club(club);
    let name = |id| widgets::competition_name(t, world, id);
    let country = world.countries.iter().find(|k| k.country == c.country);
    let league = args([("country", neofoot_i18n::labels::country(t, c.country)), ("division", c.division.to_string())]);
    let mut list = vec![(LEAGUE, t.text("competition-league", Some(&league)))];
    if let Some(cup) = country.and_then(|k| k.cup) {
        list.push((2, name(cup)));
    }
    if c.country == BRAZIL {
        let state = world.competitions.iter().any(|x| x.class == CompetitionKind::StateChampionship && x.subkind == c.state);
        if state && world.game.plays_state {
            list.push((3, t.text(&format!("state-adjective-{}", c.state), None)));
        }
        if world.game.plays_regionals {
            list.push((10, t.text("assets-prices-regional", None)));
        }
    }
    let g = &world.game;
    let continental = match neofoot_model::countries::confederation(c.country) {
        0 => vec![g.champions_league, g.europa_league, g.conference_league],
        1 => vec![g.libertadores, g.copa_sudamericana],
        2 => vec![g.caf_champions_league],
        3 => vec![g.afc_champions_league],
        4 => vec![g.concacaf_champions_cup],
        _ => vec![g.ofc_champions_league],
    };
    list.extend(continental.into_iter().flatten().map(|id| (world.competition(id).kind, name(id))));
    list.push((0, t.text("assets-prices-friendly", None)));
    list
}

pub(super) fn rows(world: &World, club: ClubId, t: &Translator) -> Vec<Row> {
    let Some(stadium) = world.club(club).stadium else { return Vec::new() };
    let ground = world.stadium(stadium);
    let id = world.club(club).id;
    competitions(world, club, t)
        .into_iter()
        .map(|(kind, name)| {
            let auto = match world.mods.ticket_prices.iter().find(|p| p.club == id && p.kind == kind) {
                Some(p) => p.prices.is_none(),
                None => ground.automatic_prices,
            };
            let prices = ticket_prices(world, ground, true, kind, club);
            Row { kind, name, suggested: default_prices(world, kind, club), prices: std::array::from_fn(|i| (prices[i] as i64).clamp(1, MAX_PRICE[i])), auto }
        })
        .collect()
}

/// Whether some competition has a price of its own.
pub(super) fn any_custom(world: &World, club: ClubId) -> bool {
    let id = world.club(club).id;
    world.mods.ticket_prices.iter().any(|p| p.club == id && p.prices.is_some())
}

pub(super) fn clear(world: &mut World, club: ClubId) {
    let id = world.club(club).id;
    world.mods.ticket_prices.retain(|p| p.club != id);
}

/// The league's row is the stadium's own price; the others are kept by competition, even the
/// suggested ones, so the league's price does not reach them.
fn save(world: &mut World, club: ClubId, rows: &[Row]) {
    clear(world, club);
    let Some(stadium) = world.club(club).stadium else { return };
    let id = world.club(club).id;
    let every_one = rows.iter().all(|r| r.auto);
    for r in rows {
        let prices = r.prices.map(|p| p as i32);
        if r.kind == LEAGUE {
            let st = world.stadium_mut(stadium);
            st.automatic_prices = r.auto;
            if !r.auto {
                st.ticket_prices = prices.to_vec();
            }
        } else if !every_one {
            world.mods.ticket_prices.push(TicketPrices { club: id, kind: r.kind, prices: (!r.auto).then_some(prices) });
        }
    }
}

/// Esc closes this window before the one under it sees the key.
pub(super) fn take_escape(ctx: &egui::Context, state: &mut AssetsState) {
    if state.competition_prices.is_some() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        state.competition_prices = None;
    }
}

/// "−6%" in red, "+12%" in green.
fn change(t: &Translator, share: f64) -> (String, Color32) {
    let value = (share * 100.0).round() as i64;
    let (sign, color) = match value {
        0 => ("", theme::MUTED),
        1.. => ("+", GREEN),
        _ => ("−", theme::RATING_LOW),
    };
    (t.text("assets-change", Some(&args([("sign", sign.to_owned()), ("value", value.abs().to_string())]))), color)
}

pub(super) fn window(s: &mut CareerScreen, state: &mut AssetsState, club: ClubId, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    let Some(mut rows) = state.competition_prices.take() else { return };
    let world = &s.career.world;
    let Some(stadium) = world.club(club).stadium else { return };
    let capacity: [i32; 4] = std::array::from_fn(|i| world.stadium(stadium).capacity.get(i).copied().unwrap_or(0));
    let (mut close, mut saved) = (false, false);
    // over the stadium's window, as `modkit::question_overlay`
    let id = egui::Id::unique("assets-competition-prices");
    let area = egui::Modal::default_area(id).order(egui::Order::Tooltip).movable(false);
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(crate::motion::DIALOG_MARGIN);
    let modal = egui::Modal::new(id).area(area).backdrop_color(Color32::from_black_alpha(110)).frame(frame).show(ctx, |ui| {
        ui.set_width(980.0);
        close |= widgets::stadium_title(ui, files, world, club, &t.text("assets-prices-by-competition", None));
        let (table, _) = ui.allocate_exact_size(vec2(980.0, 32.0 + ROW * rows.len() as f32), egui::Sense::hover());
        {
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(table));
            // the columns: the name, four prices, the crowd, the income and the check box
            let price_column = |i: usize| table.left() + 266.0 + i as f32 * 122.0;
            let [crowd_at, income_at, check_at] = [764.0, 842.0, 926.0].map(|x| table.left() + x);
            let head = Rect::from_min_size(table.min, vec2(table.width(), 28.0));
            ui.painter().rect_filled(head, 6.0, theme::HEADER);
            let paint = |ui: &egui::Ui, x: f32, picture: ClubPicture| widgets::paint_club_picture(ui, Rect::from_center_size(pos2(x, head.center().y), vec2(22.0, 22.0)), picture, true);
            // the text stays over its column, the picture before it
            let title = |ui: &egui::Ui, x: f32, picture: ClubPicture, key: &str| {
                let width = line(ui, pos2(x, head.center().y), Align2::CENTER_CENTER, 110.0, &t.text(key, None), theme::bold(12.0), GOLD);
                paint(ui, x - width / 2.0 - 14.0, picture);
            };
            let name = head.left() + if paint(ui, head.left() + 22.0, ClubPicture::Competition) { 38.0 } else { 12.0 };
            line(ui, pos2(name, head.center().y), Align2::LEFT_CENTER, 180.0, &t.text("assets-prices-competition", None), theme::bold(12.0), GOLD);
            for (i, key) in SECTORS.iter().enumerate() {
                title(ui, price_column(i), ClubPicture::Sector(i), key);
            }
            title(ui, crowd_at, ClubPicture::Crowd, "assets-prices-crowd");
            title(ui, income_at, ClubPicture::Income, "assets-prices-income");
            title(ui, check_at, ClubPicture::Suggested, "assets-prices-column-suggested");
            for (n, r) in rows.iter_mut().enumerate() {
                let row = Rect::from_min_size(table.min + vec2(0.0, 32.0 + n as f32 * ROW), vec2(table.width(), ROW));
                if n % 2 == 1 {
                    ui.painter().rect_filled(row, 4.0, theme::ROW_ALT);
                }
                let y = row.center().y;
                line(ui, pos2(row.left() + 12.0, y), Align2::LEFT_CENTER, 184.0, &r.name, theme::bold(13.0), theme::TEXT);
                for i in 0..4 {
                    let at = pos2(price_column(i), y);
                    if r.auto {
                        line(ui, at, Align2::CENTER_CENTER, 100.0, &t.text("assets-price", Some(&args([("price", r.suggested[i].to_string())]))), theme::regular(14.0), theme::MUTED);
                    } else {
                        let field = Rect::from_center_size(at, vec2(112.0, 28.0));
                        ui.push_id((n, i), |ui| {
                            // a price of the player's own stands out
                            if r.prices[i] != r.suggested[i] as i64 {
                                ui.visuals_mut().override_text_color = Some(GOLD);
                            }
                            number(ui, field, &mut r.prices[i], 1..=MAX_PRICE[i], 1, "$", true);
                        });
                    }
                }
                let prices = if r.auto { r.suggested } else { r.prices.map(|p| p as i32) };
                let (crowd, income) = price_effect(capacity, r.suggested, prices);
                for (x, share) in [(crowd_at, crowd), (income_at, income)] {
                    let (text, color) = change(t, share);
                    line(ui, pos2(x, y), Align2::CENTER_CENTER, 70.0, &text, theme::bold(13.0), color);
                }
                let estimate = Rect::from_min_max(pos2(crowd_at - 36.0, row.top()), pos2(income_at + 36.0, row.bottom()));
                ui.interact(estimate, ui.scope_id().with(("estimate", n)), egui::Sense::hover()).on_hover_text(t.text("assets-prices-estimate", None));
                let clicked = place(ui, Rect::from_center_size(pos2(check_at, y), vec2(18.0, 18.0)), false, |ui| menu::check(ui, r.auto, true).clicked());
                if clicked {
                    r.auto = !r.auto;
                    r.prices = r.suggested.map(i64::from);
                }
            }
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if controls::button(ui, &t.text("assets-prices-all-suggested", None), controls::Kind::Secondary, true).clicked() {
                for r in &mut rows {
                    r.auto = true;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                saved = controls::button(ui, &t.text("assets-prices-save", None), controls::Kind::Primary, true).clicked();
                close |= controls::button(ui, &t.text("assets-prices-cancel", None), controls::Kind::Secondary, true).clicked();
            });
        });
    });
    close |= modal.backdrop_response.clicked();
    if saved {
        save(&mut s.career.world, club, &rows);
        state.reset_prices(&s.career.world, club);
    } else if !close {
        crate::motion::mark_overlay(ctx);
        state.competition_prices = Some(rows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use neofoot_model::ids::StadiumId;
    use neofoot_model::saved::{Club, Stadium};

    fn row(kind: i32, auto: bool) -> Row {
        Row { kind, name: String::new(), suggested: [10, 15, 25, 80], prices: [12, 15, 25, 75], auto }
    }

    #[test]
    fn the_prices_are_kept_by_competition_and_the_league_is_the_stadiums() {
        let mut world = World::default();
        world.stadiums.push(Stadium::default());
        world.clubs.push(Club { id: 7, stadium: Some(StadiumId(0)), ..Default::default() });
        let club = ClubId(0);
        save(&mut world, club, &[row(1, false), row(2, true), row(4, false)]);
        assert!(!world.stadiums[0].automatic_prices);
        assert_eq!(world.stadiums[0].ticket_prices, [12, 15, 25, 75]);
        let kept: Vec<_> = world.mods.ticket_prices.iter().map(|p| (p.kind, p.prices)).collect();
        assert_eq!(kept, [(2, None), (4, Some([12, 15, 25, 75]))]);
        assert!(any_custom(&world, club));
        save(&mut world, club, &[row(1, true), row(2, true), row(4, true)]);
        assert!(world.stadiums[0].automatic_prices && world.mods.ticket_prices.is_empty());
    }
}
