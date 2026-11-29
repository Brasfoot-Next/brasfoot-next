//! Not in the game: the Champions League of 2024 on, behind the mod's `CHAMPIONS_REAL` switch.
//! The game's qualifiers stay; 30 clubs go straight in (26 before) and the six play-off winners
//! join them in one table of 36. Each club plays eight matches, two against clubs of each of the
//! four pots, one at home and one away, never against a club of its own country and against two
//! of one country at most. The first eight go to the round of 16, the 9th to 24th play a
//! two-legged play-off (9th/10th against 23rd/24th and so on), the rest are out. The round of 16
//! keeps the play-off's bracket: its winners meet the clubs placed 1st to 8th, the seeded at home
//! in the second leg; from there the knockout runs as before (two legs, a one-match final).

use brasfoot_model::ids::{ClubId, CompetitionId};
use brasfoot_model::rng::JavaRandom;
use brasfoot_model::saved::Group;

use crate::Sim;
use crate::stages::StageOptions;

/// The format code of the table of 36 (the groups were 4005).
pub const LEAGUE_PHASE: i32 = 4006;
/// The phase code of the play-off after it.
pub const PLAYOFF: i32 = 4007;
/// Clubs that go straight into the table.
pub const DIRECT: usize = 30;
const CLUBS: usize = 36;
const POT: usize = 9;
const MATCHDAYS: usize = 8;

impl Sim<'_> {
    /// This season's Champions League was drawn in the format of 2024 on.
    pub fn real_champions_now(&self) -> bool {
        self.world.mods.real_champions_season.is_some()
    }

    /// The end of the qualifiers (4004): the 30 by level and reputation and the six winners, in
    /// four pots of nine, and the table's eight matchdays.
    pub(crate) fn champions_league_phase(&mut self, cup: CompetitionId, direct: &[ClubId], winners: &[ClubId]) {
        let mut clubs: Vec<ClubId> = direct.to_vec();
        clubs.extend_from_slice(winners);
        if clubs.len() != CLUBS {
            return;
        }
        let mut r = self.runtime.rng.new_random();
        let mut pots: Vec<Vec<ClubId>> = clubs.chunks(POT).map(|c| c.to_vec()).collect();
        for pot in pots.iter_mut() {
            r.shuffle(pot);
        }
        let order: Vec<ClubId> = pots.concat();
        let countries: Vec<i32> = order.iter().map(|&c| self.world.club(c).country).collect();
        let rounds = draw_league_phase(&mut r, &countries);
        let kind = self.world.competition(cup).kind;
        let options = StageOptions { teams: CLUBS, groups: 0, two_rounds: false, two_legged_knockout: vec![true, true, true, false, false, false, false], ..Default::default() };
        let stage = self.new_league_stage(&options, &[], 0, kind, cup, true);
        {
            let s = self.world.stage_mut(stage);
            s.format_code = LEAGUE_PHASE;
            s.clubs = order.clone();
            s.groups = vec![Group { clubs: order.clone() }];
        }
        self.world.stage_mut(stage).name = self.world.competition(cup).name.clone();
        let days = self.free_days(kind, false);
        for (round, pairs) in rounds.iter().enumerate() {
            let Some(&day) = days.get(round) else { break };
            for &(home, away) in pairs {
                self.new_match(stage, round as i32, order[home], order[away], day, cup, None);
            }
            self.world.stage_mut(stage).numbers.push(day as i32);
        }
        let played = self.world.stage(stage).numbers.len() as i32;
        self.world.stage_mut(stage).value_ze = played;
        self.world.competition_mut(cup).main_stage = Some(stage);
    }

    /// The end of the table (4006): the 9th to 24th in the play-off, each pair of seeded places
    /// against its pair of unseeded ones, the unseeded at home in the first leg.
    pub(crate) fn champions_league_playoff(&mut self, cup: CompetitionId) {
        let main = self.world.competition(cup).main_stage.expect("the Champions League's table");
        let table = self.world.stage(main).clubs.clone();
        if table.len() < 24 {
            return;
        }
        let mut r = self.runtime.rng.new_random();
        let mut drawn = Vec::new();
        for seeded in [8, 10, 12, 14] {
            let unseeded = 31 - seeded;
            let (mut a, mut b) = ([table[seeded], table[seeded + 1]], [table[unseeded - 1], table[unseeded]]);
            if r.next_boolean() {
                a.swap(0, 1);
            }
            if r.next_boolean() {
                b.swap(0, 1);
            }
            drawn.extend([b[0], a[0], b[1], a[1]]);
        }
        let stage = self.cup_knockout(cup, &drawn, 1, vec![true; 7], PLAYOFF);
        self.world.competition_mut(cup).playoff_round = Some(stage);
    }

    /// The end of the play-off (4007): its winners against the first eight in the round of 16,
    /// the 1st and the 2nd on either side of the bracket, the seeded at home in the second leg.
    pub(crate) fn champions_league_round_of_16(&mut self, cup: CompetitionId, winners: &[ClubId]) {
        let main = self.world.competition(cup).main_stage.expect("the Champions League's table");
        let table = self.world.stage(main).clubs.clone();
        if winners.len() != 8 || table.len() < 8 {
            return;
        }
        let mut r = self.runtime.rng.new_random();
        // the play-off's brackets in its order (9/10, 11/12, 13/14, 15/16) and the places whose
        // clubs meet their winners (7/8, 5/6, 3/4, 1/2)
        let mut halves = [Vec::new(), Vec::new()];
        for (bracket, first) in [(3usize, 0usize), (0, 6), (2, 2), (1, 4)] {
            let mut seeds = [table[first], table[first + 1]];
            if r.next_boolean() {
                seeds.swap(0, 1);
            }
            let mut from = [winners[2 * bracket], winners[2 * bracket + 1]];
            if r.next_boolean() {
                from.swap(0, 1);
            }
            for side in 0..2 {
                halves[side].extend([from[side], seeds[side]]);
            }
        }
        let drawn: Vec<ClubId> = halves.concat();
        let kind = self.world.competition(cup).kind;
        let legs = vec![true, true, true, false, false, false, false];
        let stage = self.new_knockout_stage(cup, Some(main), drawn.len() as i32, kind, 0, legs, -1);
        self.world.stage_mut(main).knockout = Some(stage);
        self.new_knockout_round(stage, &drawn, 0, true, 0, kind, false);
    }
}

/// The table's eight matchdays: pairs of indexes into the clubs (pot after pot, nine each), the
/// home club first. Tries draws that keep the countries apart first, then any.
fn draw_league_phase(r: &mut JavaRandom, countries: &[i32]) -> Vec<Vec<(usize, usize)>> {
    for attempt in 0..400 {
        let strict = attempt < 300;
        let Some(matches) = draw_opponents(r, countries, strict) else { continue };
        for _ in 0..20 {
            if let Some(rounds) = schedule(r, &matches) {
                return rounds;
            }
        }
    }
    // never seen: the cyclic draw, scheduled as it comes
    let matches = draw_opponents(r, &vec![0; CLUBS], false).unwrap_or_default();
    schedule(r, &matches).unwrap_or_default()
}

/// Two opponents from each pot for every club, one at home and one away: a cycle inside each
/// pot and two matchings between each pair of pots. `strict` keeps clubs of one country apart
/// and gives no club more than two opponents of one country.
fn draw_opponents(r: &mut JavaRandom, countries: &[i32], strict: bool) -> Option<Vec<(usize, usize)>> {
    let mut matches = Vec::with_capacity(CLUBS * MATCHDAYS / 2);
    // how many opponents of each country every club has so far
    let mut faced: Vec<std::collections::HashMap<i32, i32>> = vec![Default::default(); CLUBS];
    let fits = |faced: &[std::collections::HashMap<i32, i32>], edges: &[(usize, usize)]| {
        if !strict {
            return true;
        }
        let mut more: std::collections::HashMap<(usize, i32), i32> = Default::default();
        for &(a, b) in edges {
            if countries[a] == countries[b] {
                return false;
            }
            for (club, other) in [(a, b), (b, a)] {
                let n = more.entry((club, countries[other])).or_default();
                *n += 1;
                if faced[club].get(&countries[other]).copied().unwrap_or(0) + *n > 2 {
                    return false;
                }
            }
        }
        true
    };
    let mut take = |edges: Vec<(usize, usize)>, faced: &mut [std::collections::HashMap<i32, i32>]| {
        for &(a, b) in &edges {
            *faced[a].entry(countries[b]).or_default() += 1;
            *faced[b].entry(countries[a]).or_default() += 1;
        }
        matches.extend(edges);
    };
    for pot in 0..4 {
        let base = pot * POT;
        let cycle = (0..200).find_map(|_| {
            let mut order: Vec<usize> = (0..POT).map(|i| base + i).collect();
            r.shuffle(&mut order);
            let edges: Vec<(usize, usize)> = (0..POT).map(|k| (order[k], order[(k + 1) % POT])).collect();
            fits(&faced, &edges).then_some(edges)
        })?;
        take(cycle, &mut faced);
    }
    for p in 0..4 {
        for q in p + 1..4 {
            let pair = (0..400).find_map(|_| {
                let mut home: Vec<usize> = (0..POT).collect();
                let mut away: Vec<usize> = (0..POT).collect();
                r.shuffle(&mut home);
                r.shuffle(&mut away);
                // p's i at home against q's home[i]; q's j at home against p's away[j], never
                // the same two twice
                if (0..POT).any(|i| away[home[i]] == i) {
                    return None;
                }
                let mut edges: Vec<(usize, usize)> = (0..POT).map(|i| (p * POT + i, q * POT + home[i])).collect();
                edges.extend((0..POT).map(|j| (q * POT + j, p * POT + away[j])));
                fits(&faced, &edges).then_some(edges)
            })?;
            take(pair, &mut faced);
        }
    }
    Some(matches)
}

/// The matches in eight rounds where every club plays once, each round a perfect matching found
/// by a search in random order; None when a round finds none.
fn schedule(r: &mut JavaRandom, matches: &[(usize, usize)]) -> Option<Vec<Vec<(usize, usize)>>> {
    let mut left: Vec<usize> = (0..matches.len()).collect();
    let mut rounds = Vec::with_capacity(MATCHDAYS);
    for _ in 0..MATCHDAYS {
        r.shuffle(&mut left);
        let mut used = vec![false; CLUBS];
        let mut chosen = Vec::with_capacity(CLUBS / 2);
        let mut budget = 20_000;
        if !perfect_matching(matches, &left, &mut used, &mut chosen, &mut budget) {
            return None;
        }
        rounds.push(chosen.iter().map(|&m| matches[m]).collect());
        left.retain(|m| !chosen.contains(m));
    }
    Some(rounds)
}

fn perfect_matching(matches: &[(usize, usize)], left: &[usize], used: &mut [bool], chosen: &mut Vec<usize>, budget: &mut i32) -> bool {
    let Some(club) = used.iter().position(|&u| !u) else { return true };
    for &m in left {
        *budget -= 1;
        if *budget < 0 {
            return false;
        }
        let (a, b) = matches[m];
        let other = if a == club { b } else if b == club { a } else { continue };
        if used[other] {
            continue;
        }
        used[club] = true;
        used[other] = true;
        chosen.push(m);
        if perfect_matching(matches, left, used, chosen, budget) {
            return true;
        }
        chosen.pop();
        used[club] = false;
        used[other] = false;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_club_plays_eight_four_at_home_two_from_each_pot() {
        for seed in 0..40 {
            let mut r = JavaRandom::new(seed);
            // a made-up spread: six clubs of country 1, five of 2, four of 3, the rest alone
            let countries: Vec<i32> = (0..CLUBS as i32).map(|i| match i % 9 { 0 | 1 if i < 27 => 1, 2 if i < 27 => 2, 3 => 3, _ => 100 + i }).collect();
            let rounds = draw_league_phase(&mut r, &countries);
            assert_eq!(rounds.len(), MATCHDAYS, "seed {seed}");
            let mut home = [0; CLUBS];
            let mut by_pot = [[0; 4]; CLUBS];
            let mut pairs = std::collections::HashSet::new();
            for round in &rounds {
                let mut seen = [false; CLUBS];
                assert_eq!(round.len(), CLUBS / 2);
                for &(a, b) in round {
                    assert!(!seen[a] && !seen[b]);
                    seen[a] = true;
                    seen[b] = true;
                    home[a] += 1;
                    by_pot[a][b / POT] += 1;
                    by_pot[b][a / POT] += 1;
                    assert!(pairs.insert((a.min(b), a.max(b))), "a pair twice");
                    assert_ne!(countries[a], countries[b], "seed {seed}");
                }
            }
            assert!(home.iter().all(|&h| h == 4));
            assert!(by_pot.iter().all(|p| p.iter().all(|&n| n == 2)));
        }
    }
}
