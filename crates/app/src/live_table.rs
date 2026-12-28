//! Not in the game: the league tables while a round is being played, with the scores of now, for
//! the round screen to show the places each club is winning or losing. Only for the screen: the
//! simulation updates the tables when the day ends, as the original does.

use std::collections::HashMap;

use brasfoot_model::ids::{ClubId, StageId};
use brasfoot_model::saved::StageKind;
use brasfoot_model::world::World;

use crate::view;

/// A match of the round with the goals on screen.
pub struct Score {
    pub stage: StageId,
    pub clubs: [ClubId; 2],
    pub goals: [i32; 2],
}

/// A club's line, with what the table is sorted by (`h.K`).
#[derive(Clone, Copy)]
struct Line {
    club: ClubId,
    points: i32,
    wins: i32,
    goal_difference: i32,
    goals_for: i32,
}

impl Line {
    fn add(&mut self, scored: i32, conceded: i32) {
        self.points += match scored.cmp(&conceded) {
            std::cmp::Ordering::Greater => 3,
            std::cmp::Ordering::Equal => 1,
            std::cmp::Ordering::Less => 0,
        };
        self.wins += i32::from(scored > conceded);
        self.goal_difference += scored - conceded;
        self.goals_for += scored;
    }
}

/// The tables of the day's league matches as they were before it, one per group.
pub struct LiveTables(Vec<(StageId, Vec<Line>)>);

impl LiveTables {
    /// The tables of today's matches. As in `view::shown_place`, a table counts from its second
    /// round on, and a stage that went on to its knockout has none.
    pub fn of_today(world: &World) -> Self {
        let mut stages: Vec<StageId> = Vec::new();
        let today = usize::try_from(world.game.day).ok().and_then(|day| world.game.days.get(day));
        for stage in today.into_iter().flat_map(|day| &day.matches).filter_map(|&m| world.game_match(m).stage) {
            let s = world.stage(stage);
            if s.class == StageKind::League && s.knockout.is_none() && s.round > 1 && !stages.contains(&stage) {
                stages.push(stage);
            }
        }
        let line = |row: &view::StandingRow| {
            let [points, _, wins, _, _, goals_for, _, goal_difference] = row.numbers;
            Line { club: row.club, points, wins, goal_difference, goals_for }
        };
        let mut tables = Vec::new();
        for stage in stages {
            for table in view::standings(world, stage) {
                tables.push((stage, table.iter().map(line).collect()));
            }
        }
        LiveTables(tables)
    }

    /// The places each club wins (positive) or loses (negative) with these scores.
    pub fn moves(&self, scores: &[Score]) -> HashMap<(StageId, ClubId), i32> {
        let mut moves = HashMap::new();
        for (stage, before) in &self.0 {
            let mut now: Vec<(usize, Line)> = before.iter().copied().enumerate().collect();
            for score in scores.iter().filter(|s| s.stage == *stage) {
                for side in 0..2 {
                    if let Some((_, line)) = now.iter_mut().find(|(_, l)| l.club == score.clubs[side]) {
                        line.add(score.goals[side], score.goals[1 - side]);
                    }
                }
            }
            // stable, like the simulation's: clubs level on everything keep their order
            now.sort_by_key(|(_, l)| std::cmp::Reverse((l.points, l.wins, l.goal_difference, l.goals_for)));
            for (place, (old_place, line)) in now.iter().enumerate() {
                moves.insert((*stage, line.club), *old_place as i32 - place as i32);
            }
        }
        moves
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: StageId = StageId(0);

    fn line(club: u32, points: i32, wins: i32, goal_difference: i32) -> Line {
        Line { club: ClubId(club), points, wins, goal_difference, goals_for: 10 }
    }

    fn score(home: u32, away: u32, goals: [i32; 2]) -> Score {
        Score { stage: STAGE, clubs: [ClubId(home), ClubId(away)], goals }
    }

    fn table() -> LiveTables {
        LiveTables(vec![(STAGE, vec![line(1, 10, 3, 5), line(2, 9, 3, 2), line(3, 8, 2, 1), line(4, 7, 2, 0)])])
    }

    fn places(scores: &[Score]) -> Vec<i32> {
        let moves = table().moves(scores);
        (1..=4).map(|c| moves[&(STAGE, ClubId(c))]).collect()
    }

    #[test]
    fn a_club_that_is_winning_goes_past_the_ones_that_are_not() {
        // 4 gets level with 1 and 2 on points and wins, and stays behind them on goals
        assert_eq!(places(&[score(4, 1, [1, 0]), score(2, 3, [0, 0])]), [0, 0, -1, 1]);
    }

    #[test]
    fn the_places_follow_the_score_of_now() {
        assert_eq!(places(&[score(1, 2, [0, 1])]), [-1, 1, 0, 0]);
        assert_eq!(places(&[score(1, 2, [1, 1])]), [0, 0, 0, 0]);
    }

    #[test]
    fn a_match_of_another_stage_moves_no_one() {
        let other = Score { stage: StageId(1), clubs: [ClubId(4), ClubId(1)], goals: [5, 0] };
        assert_eq!(places(&[other]), [0, 0, 0, 0]);
    }
}
