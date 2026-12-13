// Port of the state leagues' part of the Brazilian season: best.a.m() (the Série D and the cup
// made from the state leagues on the first league day), best.w.Q(int) and best.w.eh() (the
// clubs they pick from the state rankings, f.bx), and the rankings' entries of f.s.za().

use brasfoot_model::ids::{ClubId, StageId};
use brasfoot_model::stage::StateRanking;

use crate::Sim;

/// `aq.sb` .. `aq.sf`: the states in the order the Série D and the cup take their best clubs.
const STATES_1: [i32; 4] = [25, 18, 10, 22];
const STATES_2: [i32; 5] = [17, 23, 4, 15, 5];
const STATES_3: [i32; 7] = [8, 1, 13, 11, 9, 19, 14];
const STATES_4: [i32; 6] = [24, 0, 16, 12, 2, 6];
const STATES_5: [i32; 5] = [7, 26, 20, 3, 21];

/// `ah.jW()`: the club's group of states (`aq.sb` .. `aq.sf`), or -1.
fn state_group(state: i32) -> i32 {
    let groups: [&[i32]; 5] = [&STATES_1, &STATES_2, &STATES_3, &STATES_4, &STATES_5];
    groups.iter().position(|g| g.contains(&state)).map_or(-1, |i| i as i32)
}

/// `ah.jX()`: the club's region for the Série D of 64.
fn region(state: i32) -> i32 {
    let regions: [&[i32]; 5] = [&[18, 25, 17, 22, 23], &[10], &[1, 4, 5, 9, 14, 15, 16, 19, 24], &[6, 7, 8, 11, 12, 26], &[0, 2, 3, 13, 20, 21]];
    regions.iter().position(|g| g.contains(&state)).map_or(-1, |i| i as i32)
}

impl Sim<'_> {
    /// `f.s.za()` of a state league's stage: each club outside the national divisions joins
    /// the state rankings with its place.
    pub(crate) fn rank_in_state_league(&mut self, stage: StageId, club: ClubId, place: i32) {
        let s = self.world.stage(stage);
        let Some(league) = s.state_league else { return };
        if self.world.club(club).division != 0 {
            return;
        }
        let ranking = StateRanking { state: self.world.state_league(league).state, division: s.division, club, place };
        self.world.game.state_rankings.push(ranking);
    }

    /// `a.m()`: on the first league day, the Série D from the state leagues (`w.Q(int)`) and
    /// the Brazilian cup from the three divisions above it and the state leagues (`w.eh()`).
    pub(crate) fn serie_d_and_cup_from_state_leagues(&mut self) {
        let brazil = self.world.game.countries.iter().copied().find(|&c| self.world.country(c).country == 29);
        if let Some(brazil) = brazil
            && self.world.game.flag_bc
            && self.world.country(brazil).divisions.len() == 4
        {
            let divisions = self.world.country(brazil).divisions.clone();
            if let Some(stage) = self.world.competition(divisions[3]).league {
                self.reset_league_stage(stage);
                let teams = self.world.stage(stage).team_count.max(0) as usize;
                let picked = self.serie_d_clubs(teams);
                if picked.len() == teams {
                    self.world.stage_mut(stage).clubs.extend(picked.iter().copied());
                    self.world.country_mut(brazil).clubs.retain(|c| !picked.contains(c));
                    self.reset_league_stage(stage);
                    // f.s.setDivisao(4), yI(), yH()
                    self.world.stage_mut(stage).division = 4;
                    for c in self.world.stage(stage).clubs.clone() {
                        self.world.club_mut(c).division = 4;
                    }
                    let days = self.world.stage(stage).numbers.len() as i32;
                    self.world.stage_mut(stage).value_ze = days;
                }
            }
            let mut clubs: Vec<ClubId> = Vec::new();
            for &division in &divisions[..3] {
                if let Some(stage) = self.world.competition(division).league {
                    clubs.extend(self.world.stage(stage).clubs.iter().copied());
                }
            }
            for c in self.cup_clubs_from_state_leagues() {
                if !clubs.contains(&c) {
                    clubs.push(c);
                }
            }
            self.national_cup_draw(brazil, clubs);
        }
        self.world.game.state_rankings.clear();
    }

    /// `f.bx` sorted by `best.x`: state, division, place.
    fn sort_state_rankings(&mut self) {
        self.world.game.state_rankings.sort_by_key(|r| (r.state, r.division, r.place));
    }

    /// `w.a(int[], ArrayList)`: the best ranked club of each state not picked yet.
    fn pick_best_of_states(&self, states: &[i32], picked: &mut Vec<ClubId>) {
        for &state in states {
            if let Some(r) = self.world.game.state_rankings.iter().find(|r| r.state == state && !picked.contains(&r.club)) {
                picked.push(r.club);
            }
        }
    }

    /// `ah.ko()`: the club plays in one of its country's divisions.
    fn in_national_division(&self, club: ClubId) -> bool {
        let country = self.world.club(club).country;
        let Some(c) = self.world.game.countries.iter().copied().find(|&c| self.world.country(c).country == country) else { return false };
        self.world.country(c).divisions.iter().any(|&d| self.world.competition(d).league.is_some_and(|s| self.world.stage(s).clubs.contains(&club)))
    }

    /// `w.Q(int)`: the Série D: the clubs the Série C relegated, then the best of the state
    /// leagues state by state in a fixed order, then the best clubs outside the divisions.
    fn serie_d_clubs(&mut self, teams: usize) -> Vec<ClubId> {
        self.sort_state_rankings();
        let mut picked: Vec<ClubId> = Vec::new();
        let mut relegated: Vec<ClubId> = Vec::new();
        for c in self.world.game.list_bu.clone() {
            if self.world.club(c).division == 0 && !self.in_national_division(c) {
                picked.push(c);
                relegated.push(c);
            }
        }
        let order: [&[i32]; 19] = [
            &STATES_1, &STATES_2, &STATES_3, &STATES_4, &STATES_5, &STATES_1, &STATES_1, &STATES_1, &STATES_2, &STATES_2, &STATES_3, &STATES_4, &STATES_1, &STATES_1,
            &STATES_1, &STATES_2, &STATES_2, &STATES_3, &STATES_4,
        ];
        for states in order {
            self.pick_best_of_states(states, &mut picked);
        }
        if picked.len() < teams
            && let Some(brazil) = self.world.game.countries.iter().copied().find(|&c| self.world.country(c).country == 29)
        {
            // Z.jg(): every Brazilian club, in the order they were made
            for c in self.world.country(brazil).clubs_hv.clone() {
                if picked.len() < teams && self.world.club(c).division == 0 && !picked.contains(&c) {
                    picked.push(c);
                }
            }
        }
        picked.truncate(teams);
        if teams == 68 {
            picked.retain(|c| !relegated.contains(c));
            picked.sort_by_key(|&c| state_group(self.world.club(c).state));
            for (i, &c) in relegated.iter().enumerate() {
                picked.insert(i.min(picked.len()), c);
            }
        } else if teams == 64 {
            picked.sort_by_key(|&c| region(self.world.club(c).state));
        }
        picked
    }

    /// `w.eh()`: the state leagues' clubs of the Brazilian cup, the best of each state in a
    /// fixed order, more rounds of it while fewer than 128.
    fn cup_clubs_from_state_leagues(&mut self) -> Vec<ClubId> {
        self.sort_state_rankings();
        let mut picked: Vec<ClubId> = Vec::new();
        let first: [&[i32]; 14] = [&STATES_1, &STATES_2, &STATES_3, &STATES_4, &STATES_5, &STATES_1, &STATES_2, &STATES_3, &STATES_1, &STATES_2, &STATES_3, &STATES_1, &STATES_2, &STATES_3];
        for states in first {
            self.pick_best_of_states(states, &mut picked);
        }
        // the count is taken once: both later rounds run when the first fell short
        if picked.len() < 128 {
            for states in [&STATES_4[..], &STATES_5, &STATES_1, &STATES_2, &STATES_3] {
                self.pick_best_of_states(states, &mut picked);
            }
            for _ in 0..3 {
                for states in [&STATES_4[..], &STATES_5, &STATES_1, &STATES_2, &STATES_3] {
                    self.pick_best_of_states(states, &mut picked);
                }
            }
        }
        picked
    }
}
