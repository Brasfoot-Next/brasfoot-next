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
pub(crate) fn region(state: i32) -> i32 {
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
        } else if teams == 64 || teams == 96 {
            // Not in the original: Brazil's 96-club Série D (2026+) also groups clubs by region.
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

#[cfg(test)]
mod tests {
    use brasfoot_engine::hooks::NoSystems;
    use brasfoot_model::options::GameOptions;
    use brasfoot_model::rng::RandomSource;
    use brasfoot_model::runtime::Runtime;
    use brasfoot_model::templates::{LeagueConfig, PlayerTemplate, TeamTemplate};
    use brasfoot_model::world::World;

    use crate::new_game::NewGame;
    use crate::Sim;

    fn fake_bra_club(i: usize) -> TeamTemplate {
        let mut players = Vec::with_capacity(20);
        for p in 0..20 {
            let position = match p {
                0..=1 => 0,   // GK
                2..=5 => 1,   // FB
                6..=9 => 2,   // CB
                10..=15 => 3, // MF
                _ => 4,       // FW
            };
            players.push(PlayerTemplate {
                name: format!("Player {i}_{p}"),
                country: 29,
                age: 24,
                position,
                status: i32::from(matches!(p, 0 | 2 | 3 | 6 | 7 | 10..=13 | 16 | 17)),
                trait1: 0,
                trait2: 2,
                side: i32::from(p % 2 == 1),
                hash: 5,
                ..Default::default()
            });
        }
        TeamTemplate {
            file_ref: format!("bra/club-{i:03}"),
            valid: true,
            country: 29,
            state: (i % 27) as i32,
            level: if i < 20 { 16 } else if i < 40 { 12 } else if i < 64 { 9 } else { 6 },
            name: format!("Clube {i:03}"),
            stadium: format!("Estadio {i:03}"),
            capacity: 15000,
            coach: format!("Tecnico {i:03}"),
            coach_country: 29,
            players,
            reputation: if i < 20 { 4 } else if i < 40 { 3 } else { 2 },
            vid: 185,
            color1: "#112233".to_owned(),
            color2: "#ffffff".to_owned(),
            ..Default::default()
        }
    }

    fn bra_2027_configs() -> Vec<LeagueConfig> {
        let base = |division, teams, two_rounds, relegated| LeagueConfig {
            country: 29,
            division,
            teams,
            two_rounds,
            tiebreak: 1,
            relegated,
            relegated_directly: relegated,
            valid: true,
            file_version: 22,
            two_legged_knockout: vec![false; 7],
            two_legged_relegation_playoff: vec![false; 3],
            two_legged_promotion_knockout: vec![false; 3],
            ..Default::default()
        };
        let mut serie_d = base(4, 96, true, 0);
        serie_d.groups = 16;
        serie_d.games_within_group = true;
        serie_d.knockout_teams = 4;
        serie_d.two_legged_knockout = vec![true; 7];
        serie_d.promotion_places = 2;
        serie_d.two_legged_promotion_knockout = vec![true, false, false];
        vec![base(1, 20, true, 4), base(2, 20, true, 4), base(3, 24, false, 6), serie_d]
    }

    #[test]
    fn serie_d_96_clubs_runs_groups_knockout_promotion_playoff_and_promotes_six() {
        let teams: Vec<TeamTemplate> = (0..160).map(fake_bra_club).collect();
        let mut data = NewGame::new(teams, bra_2027_configs());
        for l in &mut data.leagues {
            l.selected = l.country == 29;
        }
        let options = GameOptions {
            plays_state: false,
            plays_regionals: false,
            plays_international_clubs: false,
            plays_all_national_teams: false,
            ..Default::default()
        };
        let mut world = World::default();
        let mut runtime = Runtime::new(RandomSource::deterministic(42));
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };
        sim.start_new_world(&options);
        sim.create_world(&data, &options, 2027);

        let brazil = sim.world.game.countries.iter().copied().find(|&c| sim.world.country(c).country == 29).expect("Brazil");
        assert_eq!(sim.world.country(brazil).divisions.len(), 4);
        let serie_c = sim.world.country(brazil).divisions[2];
        let serie_d = sim.world.country(brazil).divisions[3];
        let d_stage = sim.world.competition(serie_d).league.expect("Série D league stage");
        assert_eq!(sim.world.stage(d_stage).clubs.len(), 96);
        assert_eq!(sim.world.stage(d_stage).groups.len(), 16);
        assert!(sim.world.stage(d_stage).groups.iter().all(|g| g.clubs.len() == 6));

        // Simulate the entire 2027 season until the end of the calendar
        let total_days = sim.world.game.days.len();
        for _ in 0..total_days {
            sim.advance();
            if sim.world.game.season_over {
                break;
            }
        }
        assert!(sim.world.game.season_over, "season must finish within the calendar");

        let ko = sim.world.stage(d_stage).knockout.expect("64-team knockout was created");
        assert_eq!(sim.world.stage(ko).rounds.len(), 6, "64 -> 32 -> 16 -> 8 -> 4 -> 2 -> 1");
        assert_eq!(sim.world.stage(ko).rounds[0].first_leg.len(), 32);
        assert_eq!(sim.world.stage(ko).rounds[3].first_leg.len(), 4, "quarter-finals");

        // Verify promotion playoff between the 4 quarter-final losers
        let promo_ko = sim.world.competition(serie_d).promotion_knockout.expect("quarter-final losers promotion playoff");
        assert_eq!(sim.world.stage(promo_ko).rounds.len(), 1);
        assert_eq!(sim.world.stage(promo_ko).rounds[0].first_leg.len(), 2);
        assert!(sim.world.stage(promo_ko).rounds[0].two_legged);
        let qf = &sim.world.stage(ko).rounds[3];
        let semis = qf.winners.clone();
        assert_eq!(semis.len(), 4);
        let promo_winners = sim.world.stage(promo_ko).rounds[0].winners.clone();
        assert_eq!(promo_winners.len(), 2);
        for &w in &promo_winners {
            assert!(!semis.contains(&w), "playoff winner must come from quarter-final losers");
        }

        // Verify promoted_from picks the exact 6 clubs (4 semifinalists + 2 playoff winners)
        let promoted = sim.promoted_from(d_stage, 6, true);
        assert_eq!(promoted.len(), 6);
        for &c in semis.iter().chain(promo_winners.iter()) {
            assert!(promoted.contains(&c), "expected {c:?} among the 6 promoted clubs");
        }

        // Roll over to season 2028 and verify all 6 promoted clubs are now in Série C
        sim.advance();
        let c_stage = sim.world.competition(serie_c).league.expect("Série C stage");
        let c_clubs = &sim.world.stage(c_stage).clubs;
        assert_eq!(c_clubs.len(), 24);
        for &c in &promoted {
            assert!(c_clubs.contains(&c), "promoted club {c:?} must be in Série C next season");
        }
        assert_eq!(sim.world.stage(d_stage).clubs.len(), 96);
        assert_eq!(sim.world.stage(d_stage).groups.len(), 16);
    }

    #[test]
    fn serie_d_96_clubs_works_with_state_leagues_enabled() {
        let teams: Vec<TeamTemplate> = (0..160).map(fake_bra_club).collect();
        let mut data = NewGame::new(teams, bra_2027_configs());
        for l in &mut data.leagues {
            l.selected = l.country == 29;
        }
        let options = GameOptions {
            plays_state: true,
            plays_regionals: false,
            plays_international_clubs: false,
            plays_all_national_teams: false,
            ..Default::default()
        };
        let mut world = World::default();
        let mut runtime = Runtime::new(RandomSource::deterministic(99));
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };
        sim.start_new_world(&options);
        sim.create_world(&data, &options, 2027);

        assert!(sim.world.game.flag_bc, "Série D is built from state leagues");
        let brazil = sim.world.game.countries.iter().copied().find(|&c| sim.world.country(c).country == 29).expect("Brazil");
        let serie_d = sim.world.country(brazil).divisions[3];
        let d_stage = sim.world.competition(serie_d).league.expect("Série D stage");

        let total_days = sim.world.game.days.len();
        for _ in 0..total_days {
            sim.advance();
            if sim.world.game.season_over {
                break;
            }
        }
        assert!(sim.world.game.season_over);
        assert_eq!(sim.world.stage(d_stage).clubs.len(), 96);
        assert_eq!(sim.world.stage(d_stage).groups.len(), 16);
        assert!(sim.world.stage(d_stage).knockout.is_some());
        assert!(sim.world.competition(serie_d).promotion_knockout.is_some());
    }
}
