//! The game's offer screen (`a.jm`, "Oferta de compra" / "Proposta de empréstimo") for the
//! offers and loan requests the mod's windows make for the human squad
//! (`Mercado.mostrarPropostas`), one after another. Selling or lending rebuilds the main screen,
//! which runs the mod's clock again (`best.S.aY(2)`).

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::PlayerId;
use brasfoot_model::player::attribute;
use brasfoot_model::world::World;
use brasfoot_systems::windows::SquadOffer;
use eframe::egui::{self, Align2, Color32, Rect, Stroke, pos2, vec2};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::{form, widgets};
use crate::{format, glyphs, motion, theme};

/// The first offer still waiting, if any, as a dialog.
pub fn window(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    // Mercado.mostrar: an offer for a player no longer at a human club is not shown
    while let Some(&offer) = s.career.systems.squad_offers.first() {
        let shown = s.career.world.player(offer.player).club.is_some_and(|c| brasfoot_systems::economy::is_human(&s.career.world, c));
        if shown {
            break;
        }
        s.career.systems.squad_offers.remove(0);
    }
    let Some(&offer) = s.career.systems.squad_offers.first() else { return };
    let mut open = true;
    let mut answer = None;
    let height = if s.career.world.game.individual_skills { 566.0 } else { 456.0 };
    motion::dialog(ctx, "squad-offer", &mut open, vec2(form::WIDTH, height), form::frame(), |ui, open| {
        let title = if offer.loan { "squad-offer-title-loan" } else { "squad-offer-title-sale" };
        if widgets::dialog_title(ui, files, Some(glyphs::MARKET), &t.text(title, None)) {
            *open = false;
        }
        let world = &s.career.world;
        headline(ui, t, files, world, &offer);
        ui.add_space(10.0);
        player(ui, s, t, files, offer.player);
        ui.add_space(8.0);
        consequences(ui, t, world, &offer);
        let main = if offer.loan { "squad-offer-button-accept" } else { "squad-offer-button-sell" };
        let (refuse, accept) = form::footer(ui, &t.text("squad-offer-button-refuse", None), &t.text(main, None));
        if refuse {
            answer = Some(false);
        }
        if accept {
            answer = Some(true);
        }
    });
    if !open && answer.is_none() {
        answer = Some(false);
    }
    if let Some(accept) = answer {
        s.career.systems.squad_offers.remove(0);
        s.career.answer_squad_offer(offer, accept);
    }
}

/// Who offers and how much; for a sale, next to it, how far that is from the player's value.
fn headline(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, offer: &SquadOffer) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), egui::Sense::hover());
    ui.painter().rect(rect, 8.0, theme::STAR.gamma_multiply(0.14), Stroke::new(1.0, theme::STAR.gamma_multiply(0.45)), egui::StrokeKind::Inside);
    let crest = Rect::from_center_size(pos2(rect.left() + 30.0, rect.center().y), vec2(34.0, 34.0));
    widgets::crest(&mut ui.new_child(egui::UiBuilder::new().max_rect(crest)), files, world, offer.buyer, 34.0);

    let mut right = rect.right() - 14.0;
    let value = world.player(offer.player).market_value as i64;
    if !offer.loan
        && let Some(percent) = over_value(offer.value, value)
    {
        let color = match percent {
            1.. => theme::GOOD,
            0 => theme::TEXT,
            _ => theme::TEXT_RED,
        };
        let sign = if percent > 0 { "+" } else { "" };
        ui.painter().text(pos2(right, rect.top() + 20.0), Align2::RIGHT_CENTER, format!("{sign}{percent}%"), theme::bold(13.0), color);
        let below = ui.painter().text(pos2(right, rect.top() + 37.0), Align2::RIGHT_CENTER, t.text("squad-offer-over-value", None), theme::regular(11.0), theme::MUTED);
        right = below.left() - 10.0;
    }
    let left = crest.right() + 12.0;
    let club = Some(args([("club", world.club(offer.buyer).name.clone())]));
    let (who, what) = match (offer.loan, offer.value > 0) {
        (false, _) => ("squad-offer-sale", format::money(t, offer.value)),
        (true, true) => ("squad-offer-loan", t.text("squad-offer-loan-fee", Some(&args([("amount", format::money(t, offer.value))])))),
        (true, false) => ("squad-offer-loan", t.text("squad-offer-loan-free", None)),
    };
    let who = widgets::fit_text(ui.painter(), &t.text(who, club.as_ref()), theme::regular(12.5), right - left);
    ui.painter().text(pos2(left, rect.top() + 18.0), Align2::LEFT_CENTER, who, theme::regular(12.5), theme::MUTED);
    let what = widgets::fit_text(ui.painter(), &what, theme::bold(17.0), right - left);
    ui.painter().text(pos2(left, rect.top() + 37.0), Align2::LEFT_CENTER, what, theme::bold(17.0), Color32::WHITE);
}

/// How far an offer is from the player's value, in percent of it.
fn over_value(offer: i64, value: i64) -> Option<i64> {
    (value > 0).then(|| ((offer - value) as f64 * 100.0 / value as f64).round() as i64)
}

const ROW: f32 = 24.0;

/// The player on offer: who he is and his contract, his attributes and his season.
fn player(ui: &mut egui::Ui, s: &CareerScreen, t: &Translator, files: &GameFiles, p: PlayerId) {
    let world = &s.career.world;
    let x = world.player(p);
    let skills = world.game.individual_skills;
    let height = 210.0 + if skills { 4.0 * ROW + 14.0 } else { 0.0 };
    let (card, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
    ui.painter().rect_filled(card, 8.0, theme::CARD);
    let inner = card.shrink2(vec2(14.0, 12.0));

    // the crest, the flag and the name, the position in its color
    let mut left = inner.left();
    if let Some(club) = x.club {
        let crest = Rect::from_min_size(inner.min, vec2(42.0, 46.0));
        widgets::crest(&mut ui.new_child(egui::UiBuilder::new().max_rect(crest).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown))), files, world, club, 42.0);
        left = crest.right() + 14.0;
    }
    widgets::flag(&mut ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(left, inner.top() + 1.0), vec2(18.0, 18.0)))), files, x.country, 18.0);
    let name = widgets::fit_text(ui.painter(), &x.name, theme::bold(16.0), inner.right() - left - 25.0);
    ui.painter().text(pos2(left + 25.0, inner.top() + 10.0), Align2::LEFT_CENTER, name, theme::bold(16.0), Color32::WHITE);
    let position = ui.painter().layout_no_wrap(widgets::position_name(t, x.position), theme::bold(11.5), Color32::WHITE);
    let chip = Rect::from_min_size(pos2(left, inner.top() + 25.0), vec2(position.size().x + 16.0, 19.0));
    ui.painter().rect_filled(chip, 5.0, theme::position_color(x.position));
    ui.painter().galley(chip.center() - position.size() * 0.5, position, Color32::WHITE);
    let who = t.text("player-history-side-age", Some(&args([("side", widgets::side_short(t, x.side)), ("age", x.age.to_string())])));
    ui.painter().text(pos2(chip.right() + 8.0, chip.center().y), Align2::LEFT_CENTER, who, theme::regular(12.5), theme::TEXT);

    // two columns of facts
    let gap = 26.0;
    let half = (inner.width() - gap) / 2.0;
    let column = |i: usize| inner.left() + (half + gap) * i as f32;
    let mut y = inner.top() + 66.0;
    let label = |ui: &egui::Ui, i: usize, y: f32, key: &str| ui.painter().text(pos2(column(i), y), Align2::LEFT_CENTER, t.text(key, None), theme::regular(12.5), theme::MUTED);
    let value = |ui: &egui::Ui, i: usize, y: f32, text: String| ui.painter().text(pos2(column(i) + half, y), Align2::RIGHT_CENTER, text, theme::bold(12.5), theme::TEXT);
    let overall = brasfoot_engine::tactics::best_value(world, p);
    let contract = format::date(t, &s.career.runtime.clock, x.contract_until);
    for (left, right) in [
        (("player-strength", x.strength.to_string()), ("squad-column-salary", format::money(t, x.salary as i64))),
        (("squad-column-rating", overall.to_string()), ("player-history-contract", contract)),
    ] {
        for (i, (key, text)) in [left, right].into_iter().enumerate() {
            label(ui, i, y, key);
            value(ui, i, y, text);
        }
        y += ROW;
    }
    label(ui, 0, y, "squad-column-energy");
    let energy = value(ui, 0, y, format!("{}%", x.fitness));
    thin_bar(ui.painter(), Rect::from_center_size(pos2(energy.left() - 38.0, y), vec2(64.0, 6.0)), x.fitness, theme::energy_color(x.fitness));
    label(ui, 1, y, "squad-column-traits");
    widgets::paint_traits(ui.painter(), t, pos2(column(1) + half, y), [x.trait1, x.trait2], theme::bold(12.5));
    let names = [x.trait1, x.trait2].map(|id| t.text(&format!("trait-{id}"), None)).join(" / ");
    let row = Rect::from_min_max(pos2(column(1), y - ROW / 2.0), pos2(column(1) + half, y + ROW / 2.0));
    ui.interact(row, ui.scope_id().with("offer-traits"), egui::Sense::hover()).on_hover_text(names);
    y += ROW / 2.0;

    let divider = |ui: &egui::Ui, y: f32| ui.painter().hline(inner.x_range(), y + 7.0, Stroke::new(1.0, theme::GRID));
    if skills {
        divider(ui, y);
        y += 14.0;
        for (i, (index, key)) in ATTRIBUTES.into_iter().enumerate() {
            let (column_index, at) = (i % 2, y + ROW * ((i / 2) as f32 + 0.5));
            label(ui, column_index, at, key);
            value(ui, column_index, at, x.attributes[index].to_string());
            let bar = Rect::from_min_max(pos2(column(column_index) + 76.0, at - 3.0), pos2(column(column_index) + half - 26.0, at + 3.0));
            thin_bar(ui.painter(), bar, x.attributes[index], theme::ACCENT);
        }
        y += ROW * ATTRIBUTES.len().div_ceil(2) as f32;
    }

    // his season
    divider(ui, y);
    y += 14.0;
    let (assists, goals, games) = x.season_totals(world.season());
    let cards: i32 = x.season_stats.iter().filter(|k| k.season == world.season()).map(|k| k.yellow_cards + k.red_cards).sum();
    let average = x.season_average_rating().map_or_else(|| "--".to_owned(), |r| format::rating_two(t, r));
    let season = [
        ("squad-offer-games", games.to_string()),
        ("squad-offer-goals", goals.to_string()),
        ("squad-offer-assists", assists.to_string()),
        ("squad-offer-cards", cards.to_string()),
        ("squad-offer-average", average),
    ];
    let width = inner.width() / season.len() as f32;
    for (i, (key, text)) in season.into_iter().enumerate() {
        let x = inner.left() + width * (i as f32 + 0.5);
        ui.painter().text(pos2(x, y + 10.0), Align2::CENTER_CENTER, t.text(key, None), theme::regular(11.0), theme::MUTED);
        ui.painter().text(pos2(x, y + 29.0), Align2::CENTER_CENTER, text, theme::bold(14.0), theme::TEXT);
    }
}

const ATTRIBUTES: [(usize, &str); 7] = [
    (attribute::GOALKEEPING, "player-search-label-goalkeeping"),
    (attribute::DEFENDING, "player-search-label-tackling"),
    (attribute::PLAYMAKING, "player-search-label-playmaking"),
    (attribute::FINISHING, "player-search-label-finishing"),
    (attribute::SPEED, "player-search-label-speed"),
    (attribute::TECHNIQUE, "player-search-label-technique"),
    (attribute::PASSING, "player-search-label-passing"),
];

fn thin_bar(painter: &egui::Painter, rect: Rect, value: i32, color: Color32) {
    painter.rect_filled(rect, 3.0, theme::HEADER);
    let width = rect.width() * value.clamp(0, 100) as f32 / 100.0;
    painter.rect_filled(Rect::from_min_size(rect.min, vec2(width, rect.height())), 3.0, color);
}

/// What the answer changes for the club: the player's value, the cash with the money of the
/// offer, and how many he has for the position, this one included.
fn consequences(ui: &mut egui::Ui, t: &Translator, world: &World, offer: &SquadOffer) {
    let x = world.player(offer.player);
    let Some(club) = x.club.map(|c| world.club(c)) else { return };
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut line = |label: String, value: String| {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), egui::Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, label, theme::regular(12.5), theme::MUTED);
        ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, value, theme::bold(12.5), theme::TEXT);
    };
    line(t.text("player-search-label-value", None), format::money(t, x.market_value as i64));
    if offer.value > 0 {
        let label = t.text("squad-offer-cash-after", Some(&args([("loan", offer.loan.to_string())])));
        line(label, format::money(t, club.cash + offer.value));
    }
    let same = club.squad.iter().filter(|&&p| world.player(p).position == x.position).count();
    line(t.text("squad-offer-same-position", Some(&args([("position", x.position)]))), same.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offer_is_compared_with_the_players_value() {
        assert_eq!(over_value(9_500_000, 8_302_000), Some(14));
        assert_eq!(over_value(8_302_000, 8_302_000), Some(0));
        assert_eq!(over_value(4_000_000, 8_000_000), Some(-50));
        assert_eq!(over_value(100, 0), None);
    }
}
