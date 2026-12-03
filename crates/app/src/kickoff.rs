//! Not in the game: a weekday and kick-off time for each match, for the screens only. The
//! simulation still plays every match of a date together, as the original does; this spreads
//! the matches the way real rounds are spread (Friday night to Monday night for a weekend
//! round, evening slots in midweek), without touching energy, rules or the random draws.
//!
//! - The human's matches are always on their real date.
//! - The last round of a league stage is all on its real date, at one time, as real leagues
//!   play their last round together.
//! - The rest get a slot from a fixed table by a hash of the match, so the same match always
//!   shows the same slot.

use std::collections::HashMap;

use brasfoot_model::clock::Clock;
use brasfoot_model::ids::{MatchId, StageId};
use brasfoot_model::saved::StageKind;
use brasfoot_model::world::World;

/// A match's slot: days from its real date (-1, 0 or 1) and minutes after midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kickoff {
    pub day_offset: i32,
    pub minutes: i32,
}

impl Kickoff {
    /// The slot's date: the match's real date moved by the offset.
    pub fn date(&self, real_date: i64) -> i64 {
        real_date + self.day_offset as i64 * 86_400_000
    }
}

/// Weekdays as the clock gives them (`Calendar.DAY_OF_WEEK`): Sunday 1 to Saturday 7.
const SUNDAY: i32 = 1;
const SATURDAY: i32 = 7;

const fn at(day_offset: i32, hour: i32, minute: i32) -> Kickoff {
    Kickoff { day_offset, minutes: hour * 60 + minute }
}

/// A Sunday round: Saturday afternoon and night, most on Sunday, one on Monday night.
const SUNDAY_ROUND: [Kickoff; 10] = [at(-1, 16, 30), at(-1, 18, 30), at(-1, 21, 0), at(0, 11, 0), at(0, 16, 0), at(0, 16, 0), at(0, 18, 30), at(0, 18, 30), at(0, 20, 30), at(1, 20, 0)];
/// A Saturday round: Friday night, most on Saturday, some on Sunday.
const SATURDAY_ROUND: [Kickoff; 9] = [at(-1, 21, 0), at(0, 13, 30), at(0, 15, 0), at(0, 16, 0), at(0, 17, 30), at(0, 20, 0), at(0, 21, 0), at(1, 16, 0), at(1, 18, 30)];
/// Midweek: the evening slots of the day.
const MIDWEEK: [Kickoff; 5] = [at(0, 19, 0), at(0, 19, 30), at(0, 20, 0), at(0, 21, 30), at(0, 21, 30)];
/// The human's own match on a weekend: on its date.
const HUMAN_WEEKEND: [Kickoff; 4] = [at(0, 16, 0), at(0, 16, 0), at(0, 18, 30), at(0, 20, 30)];
/// The last round of a league: everyone together.
const LAST_ROUND_WEEKEND: Kickoff = at(0, 16, 0);
const LAST_ROUND_MIDWEEK: Kickoff = at(0, 21, 30);

/// The slots of the matches of a screen, with the last day of each league stage worked out
/// once.
pub struct Kickoffs {
    last_day: HashMap<StageId, i32>,
    humans: Vec<brasfoot_model::ids::ClubId>,
}

impl Kickoffs {
    pub fn new(world: &World) -> Self {
        let mut last_day = HashMap::new();
        for (i, day) in world.game.days.iter().enumerate() {
            for &stage in &day.stages {
                last_day.insert(stage, i as i32);
            }
        }
        let humans = world.game.human_coaches.iter().filter_map(|&c| world.coach(c).club_id).collect();
        Kickoffs { last_day, humans }
    }

    /// The match's slot; `None` for a match without a day.
    pub fn of(&self, world: &World, clock: &Clock, m: MatchId) -> Option<Kickoff> {
        let g = world.game_match(m);
        let day = world.game.days.get(usize::try_from(g.day).ok()?)?;
        let weekday = clock.fields(day.date).weekday;
        let weekend = weekday == SUNDAY || weekday == SATURDAY;
        let last_round = g.stage.is_some_and(|st| world.stage(st).class == StageKind::League && self.last_day.get(&st) == Some(&g.day));
        if last_round {
            return Some(if weekend { LAST_ROUND_WEEKEND } else { LAST_ROUND_MIDWEEK });
        }
        let hash = mix(g.day as u64, g.home.map_or(0, |c| c.0 as u64), g.away.map_or(0, |c| c.0 as u64));
        let human = [g.home, g.away].iter().flatten().any(|c| self.humans.contains(c));
        let table: &[Kickoff] = match (weekday, human) {
            (SUNDAY | SATURDAY, true) => &HUMAN_WEEKEND,
            (SUNDAY, false) => &SUNDAY_ROUND,
            (SATURDAY, false) => &SATURDAY_ROUND,
            _ => &MIDWEEK,
        };
        Some(table[(hash % table.len() as u64) as usize])
    }
}

/// A small integer hash (splitmix64 steps) so neighbouring matches land on different slots.
fn mix(a: u64, b: u64, c: u64) -> u64 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.rotate_left(21) ^ c.rotate_left(42);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_stay_within_a_day_of_the_real_date() {
        for table in [&SUNDAY_ROUND[..], &SATURDAY_ROUND[..], &MIDWEEK[..], &HUMAN_WEEKEND[..]] {
            assert!(table.iter().all(|k| (-1..=1).contains(&k.day_offset) && (0..24 * 60).contains(&k.minutes)));
        }
        assert!(MIDWEEK.iter().chain(HUMAN_WEEKEND.iter()).all(|k| k.day_offset == 0));
    }

    #[test]
    fn the_hash_spreads_neighbouring_matches() {
        let slots: std::collections::HashSet<u64> = (0..20).map(|home| mix(40, home, home + 100) % SUNDAY_ROUND.len() as u64).collect();
        assert!(slots.len() >= 5);
    }
}
