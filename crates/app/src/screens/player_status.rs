//! Not in the original: what there is to know of a player's situation, as marks with their
//! explanations, for the player's card and the squad table. The original only shows the injury
//! and the suspension, one at a time.

use brasfoot_engine::simulate::event_kind;
use brasfoot_i18n::{Translator, args};
use brasfoot_model::clock::Clock;
use brasfoot_model::ids::{ClubId, CompetitionId, PlayerId};
use brasfoot_model::saved::{CompetitionStats, Player};
use brasfoot_model::world::World;
use eframe::egui::{self, Color32, Stroke, pos2, vec2};

use crate::screens::{round, widgets};
use crate::{format, glyphs, theme, view};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StatusMark {
    Injured,
    /// The icon of the match event that suspended him (`event_kind`).
    Suspended(i32),
    /// The yellow cards that do not suspend yet.
    Yellows(i32),
    ContractEnded,
    /// The contract ends within 30 days, as the game's own warning.
    ContractEnding,
    OnLoan,
    ForLoan,
    ForSale,
}

impl StatusMark {
    /// Its part of the value the squad table sorts by: one mark weighs more than all the ones
    /// less pressing together.
    fn weight(self) -> u32 {
        match self {
            StatusMark::Injured => 128,
            StatusMark::Suspended(_) => 64,
            StatusMark::ContractEnded => 32,
            StatusMark::ContractEnding => 16,
            StatusMark::Yellows(2..) => 8,
            StatusMark::Yellows(_) => 4,
            StatusMark::ForSale => 2,
            StatusMark::OnLoan | StatusMark::ForLoan => 1,
        }
    }
}

/// The value the squad table sorts a player by: the most pressing situation is the biggest.
pub fn urgency(marks: &[(StatusMark, String)]) -> u32 {
    marks.iter().map(|(m, _)| m.weight()).sum()
}

/// The marks of `x`, in the order they are shown; `cards` are his in the next match's competition.
fn marks(x: &Player, cards: Option<&CompetitionStats>, today: i64) -> Vec<StatusMark> {
    let mut marks = Vec::new();
    if x.is_injured(today) {
        marks.push(StatusMark::Injured);
    }
    if let Some(cards) = cards {
        if cards.is_suspended() {
            marks.push(StatusMark::Suspended(if cards.red_cards >= 1 { event_kind::RED } else { event_kind::SECOND_YELLOW }));
        } else if cards.yellow_cards > 0 {
            marks.push(StatusMark::Yellows(cards.yellow_cards));
        }
    }
    match x.contract_days_left(today) {
        ..=0 => marks.push(StatusMark::ContractEnded),
        1..=30 => marks.push(StatusMark::ContractEnding),
        _ => {}
    }
    if x.on_loan {
        marks.push(StatusMark::OnLoan);
    } else if x.listed_for_loan {
        marks.push(StatusMark::ForLoan);
    }
    if x.listed_for_sale {
        marks.push(StatusMark::ForSale);
    }
    marks
}

/// The marks of a player, each with its explanation. `competition` is [`next_competition`].
pub fn player_status(world: &World, clock: &Clock, t: &Translator, competition: Option<CompetitionId>, p: PlayerId) -> Vec<(StatusMark, String)> {
    let x = world.player(p);
    let cards = competition.and_then(|c| x.competition_stats.iter().find(|h| h.competition_id == Some(c)));
    let until = |key: &str, millis: i64| t.text(key, Some(&args([("date", format::date_medium(t, clock, millis))])));
    marks(x, cards, world.today_millis())
        .into_iter()
        .map(|mark| {
            let tip = match mark {
                StatusMark::Injured => until("player-injured-until", x.injured_until),
                StatusMark::Suspended(_) => {
                    // the three yellow cards are one match, each red card pending another
                    let matches = cards.map_or(0, |h| h.red_cards.max(0) + i32::from(h.yellow_cards >= 3));
                    t.text("player-status-suspended", Some(&args([("count", matches)])))
                }
                StatusMark::Yellows(count) => t.text("player-status-yellows", Some(&args([("count", count)]))),
                StatusMark::ContractEnded => until("player-status-contract-ended", x.contract_until),
                StatusMark::ContractEnding => until("player-contract-until", x.contract_until),
                StatusMark::OnLoan => t.text("player-status-on-loan", None),
                StatusMark::ForLoan => t.text("player-status-for-loan", None),
                StatusMark::ForSale => t.text("player-status-for-sale", None),
            };
            (mark, tip)
        })
        .collect()
}

/// The competition of the club's next match, when its cards count.
pub fn next_competition(world: &World, club: ClubId) -> Option<CompetitionId> {
    view::next_match(world, club).and_then(|m| world.game_match(m).competition).filter(|&c| world.competition(c).kind != 0)
}

/// Paints a mark in `rect`, a square of some 14 points; two yellow cards are one over the other.
pub fn paint_mark(painter: &egui::Painter, rect: egui::Rect, mark: StatusMark) {
    match mark {
        StatusMark::Injured => round::paint_event_kind(painter, rect, event_kind::INJURY),
        StatusMark::Suspended(kind) => round::paint_event_kind(painter, rect, kind),
        StatusMark::Yellows(count) => {
            if count >= 2 {
                round::paint_event_kind(painter, rect.translate(vec2(-3.0, -1.0)), event_kind::YELLOW);
                // the edge between the two
                painter.rect_filled(egui::Rect::from_center_size(rect.center() + vec2(1.5, 0.5), vec2(10.0, 13.0)), 2.0, theme::PANEL);
                round::paint_event_kind(painter, rect.translate(vec2(2.5, 0.5)), event_kind::YELLOW);
            } else {
                round::paint_event_kind(painter, rect, event_kind::YELLOW);
            }
        }
        StatusMark::ContractEnded => {
            widgets::paint_icon(painter, rect, glyphs::CONTRACT, theme::TEXT);
            let c = badge(painter, rect, theme::BAD);
            let line = Stroke::new(1.2, Color32::WHITE);
            painter.line_segment([c - vec2(1.6, 1.6), c + vec2(1.6, 1.6)], line);
            painter.line_segment([c + vec2(-1.6, 1.6), c + vec2(1.6, -1.6)], line);
        }
        StatusMark::ContractEnding => widgets::paint_icon(painter, rect, glyphs::HOURGLASS, theme::WARN),
        StatusMark::OnLoan => widgets::paint_icon(painter, rect, glyphs::LOANS, theme::ACCENT),
        StatusMark::ForLoan => {
            widgets::paint_icon(painter, rect, glyphs::LOANS, theme::GOOD);
            let c = badge(painter, rect, theme::GOOD);
            let line = Stroke::new(1.2, Color32::WHITE);
            painter.line_segment([c - vec2(2.0, 0.0), c + vec2(2.0, 0.0)], line);
            painter.line_segment([c - vec2(0.0, 2.0), c + vec2(0.0, 2.0)], line);
        }
        StatusMark::ForSale => widgets::paint_icon(painter, rect, glyphs::FOR_SALE, theme::GOOD),
    }
}

/// A small disc on the icon's bottom right corner; its center, for the sign over it.
fn badge(painter: &egui::Painter, rect: egui::Rect, color: Color32) -> egui::Pos2 {
    let c = pos2(rect.right() - 2.5, rect.bottom() - 2.5);
    painter.circle(c, 4.0, color, Stroke::new(1.0, theme::PANEL));
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;

    fn player(contract_days: i64) -> Player {
        Player { name: "Fulano de Tal".into(), contract_until: contract_days * DAY, ..Default::default() }
    }

    #[test]
    fn the_contract_ends_ended_or_is_not_shown() {
        let of = |days| marks(&player(days), None, 0);
        assert_eq!(of(0), [StatusMark::ContractEnded]);
        assert_eq!(of(1), [StatusMark::ContractEnding]);
        assert_eq!(of(30), [StatusMark::ContractEnding]);
        assert_eq!(of(31), []);
    }

    #[test]
    fn one_and_two_yellow_cards_are_told_apart_and_the_third_suspends() {
        let with = |yellow_cards, red_cards| marks(&player(300), Some(&CompetitionStats { yellow_cards, red_cards, ..Default::default() }), 0);
        assert_eq!(with(0, 0), []);
        assert_eq!(with(1, 0), [StatusMark::Yellows(1)]);
        assert_eq!(with(2, 0), [StatusMark::Yellows(2)]);
        assert_eq!(with(3, 0), [StatusMark::Suspended(event_kind::SECOND_YELLOW)]);
        assert_eq!(with(0, 1), [StatusMark::Suspended(event_kind::RED)]);
    }

    #[test]
    fn a_more_pressing_situation_sorts_over_all_the_others_together() {
        let value = |marks: &[StatusMark]| urgency(&marks.iter().map(|&m| (m, String::new())).collect::<Vec<_>>());
        let rest = [StatusMark::Yellows(2), StatusMark::ContractEnding, StatusMark::ForLoan, StatusMark::ForSale];
        assert!(value(&[StatusMark::ContractEnded]) > value(&rest));
        assert!(value(&[StatusMark::Injured]) > value(&[StatusMark::Suspended(event_kind::RED)]));
        assert!(value(&[StatusMark::Yellows(2)]) > value(&[StatusMark::Yellows(1), StatusMark::ForSale]));
        assert_eq!(value(&[]), 0);
    }
}
