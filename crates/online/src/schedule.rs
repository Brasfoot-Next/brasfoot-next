//! The hours of the weekly league: every round left has to fit before the week ends, whatever
//! the league's size. The hours are counted again after each one, so a skipped hour (nobody
//! set a team) or a room opened mid-week only brings the next rounds closer together.

use neofoot_model::ids::{ClubId, MatchId};
use neofoot_model::world::World;

use crate::rules::{RoomRules, eligible_clubs};

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;
/// Brasília is UTC-3 all year.
const BRT: i64 = -3 * HOUR;
/// Rounds are played from 10h to 23h (Brasília); the last one of a day is always at 23h.
const FIRST_HOUR: i64 = 10;
const LAST_HOUR: i64 = 23;
/// The time between two rounds, in minutes, the widest first.
const STEPS: [i64; 11] = [180, 150, 120, 90, 75, 60, 45, 30, 20, 15, 10];
/// An hour closer than this is too soon to be announced.
const NOTICE: i64 = 60;

/// When the next round is played, and how many a full day has at this pace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextRound {
    pub at: i64,
    pub per_day: u8,
}

fn per_day(step: i64) -> i64 {
    (LAST_HOUR - FIRST_HOUR) * 60 / step + 1
}

/// The hours after `now` and before `end` with a round each `step` minutes.
fn hours(now: i64, end: i64, step: i64) -> impl Iterator<Item = i64> {
    let today = (now + BRT).div_euclid(DAY);
    let last_day = (end + BRT).div_euclid(DAY);
    (today..=last_day).flat_map(move |day| {
        let last = day * DAY - BRT + LAST_HOUR * HOUR;
        (0..per_day(step)).rev().map(move |back| last - back * step * 60)
    })
    .filter(move |&t| t > now + NOTICE && t < end)
}

/// The next hour with the widest pace that still fits `rounds_left` before `end`. When not even
/// the closest pace fits, that one; with no hour left, the week's end, which closes the season.
pub fn next_round(now: i64, end: i64, rounds_left: usize) -> NextRound {
    let closest = STEPS[STEPS.len() - 1];
    // some hours to spare, for the ones nobody sets a team for
    let wanted = rounds_left + 1 + rounds_left / 16;
    let step = STEPS.into_iter().find(|&s| hours(now, end, s).count() >= wanted).unwrap_or(closest);
    NextRound { at: hours(now, end, step).next().unwrap_or(end), per_day: per_day(step) as u8 }
}

/// The rounds the room still has to play: the days with a match of a human's club (of any club
/// to pick, before the first one) and the knockout rounds that are only drawn later.
pub fn rounds_left(world: &World, rules: &RoomRules) -> usize {
    let mut clubs = world.game.human_clubs.clone();
    if clubs.is_empty() {
        clubs = eligible_clubs(world, rules);
    }
    let plays = |m: &MatchId| {
        let g = world.game_match(*m);
        !g.played && [g.home, g.away].into_iter().flatten().any(|c| clubs.contains(&c))
    };
    let drawn = world.game.days.iter().skip(world.game.day.max(0) as usize).filter(|d| d.matches.iter().any(plays)).count();
    drawn + rounds_to_draw(world, rules, &clubs)
}

/// The most rounds the cup and the league's own knockout can still add for `clubs`, two legs
/// each. A club out of the cup adds none.
fn rounds_to_draw(world: &World, rules: &RoomRules, clubs: &[ClubId]) -> usize {
    let further = |teams: i32| (teams.max(1) as u32).next_power_of_two().ilog2() as usize;
    let mut rounds = 0;
    for country in world.countries.iter().filter(|c| rules.club_filter.countries.contains(&c.country)) {
        if let Some(cup) = country.cup.map(|c| world.competition(c))
            && let Some(last) = cup.knockout.and_then(|k| world.stage(k).rounds.last())
        {
            let playing = last.first_leg.iter().flat_map(|&m| [world.game_match(m).home, world.game_match(m).away]).flatten();
            // the clubs of the first rounds and the ones that come in later (Brazil)
            let waiting = matches!(last.format_code, 2129 | 2229);
            let alive = playing.chain(cup.cup_clubs.iter().copied().filter(|_| waiting)).any(|c| clubs.contains(&c));
            if alive {
                // Brazil: 80 clubs, 40, then 32 with the ones that waited
                rounds += match last.format_code {
                    2129 => 6,
                    2229 => 5,
                    _ => further(last.first_leg.len() as i32 * 2).saturating_sub(1),
                };
            }
        }
        for stage in country.divisions.iter().filter_map(|&d| world.competition(d).league).map(|s| world.stage(s)) {
            if rules.club_filter.divisions.contains(&stage.division) && stage.knockout_teams > 1 {
                let done = stage.knockout.map_or(0, |k| world.stage(k).rounds.len());
                rounds += further(stage.knockout_teams).saturating_sub(done);
            }
        }
    }
    rounds * 2
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Monday 2026-12-28, 00:00 in Brasília.
    const MONDAY: i64 = 1_798_426_800;
    const END: i64 = MONDAY + 7 * DAY;

    /// Plays a week from `now`, skipping the hours `skip` says; the hours of the rounds.
    fn week(mut now: i64, mut left: usize, skip: impl Fn(usize) -> bool) -> (Vec<i64>, usize) {
        let mut played = Vec::new();
        for n in 0.. {
            let next = next_round(now, END, left).at;
            if next >= END || left == 0 {
                break;
            }
            now = next;
            if !skip(n) {
                played.push(now);
                left -= 1;
            }
        }
        (played, left)
    }

    #[test]
    fn every_size_of_league_fits_the_week() {
        for rounds in 14..=60 {
            let (played, left) = week(MONDAY, rounds, |_| false);
            assert_eq!(left, 0, "{rounds} rounds");
            for t in played {
                let minute = (t + BRT).rem_euclid(DAY) / 60;
                assert!((FIRST_HOUR * 60..=LAST_HOUR * 60).contains(&minute));
            }
        }
        assert_eq!(next_round(MONDAY, END, 38).per_day, 6);
        assert_eq!(next_round(MONDAY, END, 44).per_day, 7);
    }

    #[test]
    fn a_thursday_start_and_skipped_hours_still_fit() {
        let thursday = MONDAY + 3 * DAY + 4 * HOUR;
        assert_eq!(week(thursday, 47, |_| false).1, 0);
        assert_eq!(week(thursday, 47, |n| n % 3 == 0).1, 0);
        assert_eq!(week(MONDAY, 47, |n| n < 14).1, 0);
    }

    #[test]
    fn with_no_hour_left_the_week_s_end_closes_it() {
        assert_eq!(next_round(END - 30 * 60, END, 5).at, END);
    }
}
