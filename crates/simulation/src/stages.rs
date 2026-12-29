// Port of the league stages of the game outside the national leagues: the f.s constructor with
// est.LoadLigaOptions (a table, or groups with a knockout after), f.s.j(int, boolean) and
// f.s.aN(boolean), as the continental cups and the national teams' tournaments build them.

use brasfoot_model::ids::{ClubId, CompetitionId, StageId};
use brasfoot_model::saved::{Group, Stage, StageKind};

use crate::Sim;
use crate::sorting::standings;

/// `f.s.Zm` .. `Zz`: the knockout's pairings of the qualified, by their number and legs.
const ZM: [usize; 2] = [0, 1];
const ZN: [usize; 2] = [1, 0];
const ZO: [usize; 4] = [0, 3, 1, 2];
const ZP: [usize; 4] = [3, 0, 2, 1];
const ZQ: [usize; 4] = [0, 3, 2, 1];
const ZR: [usize; 4] = [3, 0, 1, 2];
const ZS: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
const ZT: [usize; 8] = [1, 0, 3, 2, 5, 4, 7, 6];
const ZU: [usize; 8] = [1, 6, 3, 4, 0, 7, 2, 5];
const ZV: [usize; 8] = [6, 1, 4, 3, 7, 0, 5, 2];
const ZW: [usize; 16] = [0, 3, 4, 7, 8, 11, 12, 15, 2, 1, 6, 5, 10, 9, 14, 13];
const ZX: [usize; 16] = [3, 0, 7, 4, 11, 8, 15, 12, 1, 2, 5, 6, 9, 10, 13, 14];
const ZZ: [usize; 32] = [31, 0, 25, 6, 24, 7, 27, 4, 23, 8, 22, 9, 29, 2, 21, 10, 26, 5, 20, 11, 19, 12, 28, 3, 18, 13, 17, 14, 16, 15, 30, 1];
const ZY: [usize; 32] = [7, 0, 2, 5, 3, 4, 6, 1, 15, 8, 10, 13, 11, 12, 14, 9, 23, 16, 18, 21, 19, 20, 22, 17, 31, 24, 26, 29, 27, 28, 30, 25];
// Not in the original: 64-club cross-group knockout bracket for Brazil's 96-club Série D (2026+,
// 16 groups of 6, top 4 qualify). Repeats ZY's adjacent-group pairing (4th B vs 1st A, 3rd A vs
// 2nd B, 4th A vs 1st B, 3rd B vs 2nd A) across all 8 pairs of neighboring regional groups.
const Z64: [usize; 64] = [
    7, 0, 2, 5, 3, 4, 6, 1, 15, 8, 10, 13, 11, 12, 14, 9, 23, 16, 18, 21, 19, 20, 22, 17, 31, 24, 26, 29, 27, 28, 30, 25,
    39, 32, 34, 37, 35, 36, 38, 33, 47, 40, 42, 45, 43, 44, 46, 41, 55, 48, 50, 53, 51, 52, 54, 49, 63, 56, 58, 61, 59, 60, 62, 57,
];

/// `est.LoadLigaOptions`, with its initialisers.
#[derive(Clone, Debug)]
pub struct StageOptions {
    /// `nTimes`
    pub teams: usize,
    /// `doisTurnos`
    pub two_rounds: bool,
    /// `nGrupos`
    pub groups: i32,
    /// `gruposNumeroDiferenteTimes`, `numeroDefinidoTimesPorGrupo`
    pub group_sizes: Option<Vec<i32>>,
    /// `jogosDentroGrupo`
    pub games_within_group: bool,
    /// `numeroTimesMataMata`: the clubs of each group (or of the table) that go on.
    pub knockout_teams: i32,
    /// `duasVoltasMataMata`
    pub two_legged_knockout: Vec<bool>,
    /// `desempateEstadual`
    pub tiebreak: i32,
    /// `var0`
    pub format_code: i32,
    /// `classificaPeloGeral`
    pub qualify_by_overall_table: bool,
    /// `pulaDuasDatas`
    pub skip_two_dates: bool,
    /// `melhoresTerceiros`
    pub best_third_places: bool,
    /// `numeroTurnos`
    pub round_count: i32,
}

impl Default for StageOptions {
    fn default() -> Self {
        StageOptions {
            teams: 0,
            two_rounds: true,
            groups: 0,
            group_sizes: None,
            games_within_group: true,
            knockout_teams: 0,
            two_legged_knockout: vec![true; 7],
            tiebreak: 0,
            format_code: -1,
            qualify_by_overall_table: false,
            skip_two_dates: false,
            best_third_places: false,
            round_count: 0,
        }
    }
}

impl Sim<'_> {
    /// `new f.s(LoadLigaOptions, clubs, from, null, null, null, kind, null, false, null,
    /// by_rows, competition)`: the stage of `teams` clubs from `from` on, its table or groups
    /// drawn (`by_rows`: each group takes the next clubs; else they are dealt one to each group).
    pub fn new_league_stage(&mut self, options: &StageOptions, clubs: &[ClubId], from: usize, kind: i32, competition: CompetitionId, by_rows: bool) -> StageId {
        let mut format_code = options.format_code;
        let mut knockout_teams = options.knockout_teams;
        if knockout_teams == 1020 {
            knockout_teams = if options.groups > 1 { 4 } else { 8 };
            format_code = 1020;
        }
        if options.teams == 68 {
            format_code = 1068;
        }
        let members: Vec<ClubId> = if clubs.is_empty() { Vec::new() } else { clubs[from..from + options.teams].to_vec() };
        let stage = StageId(self.world.stages.len() as u32);
        self.world.stages.push(Stage {
            class: StageKind::League,
            competition: Some(competition),
            kind,
            format_code,
            qualify_by_overall_table: options.qualify_by_overall_table,
            skip_two_dates: options.skip_two_dates,
            knockout_teams,
            two_legged_rounds: options.two_legged_knockout.clone(),
            group_count: options.groups,
            games_within_group: options.games_within_group,
            double_round: options.two_rounds,
            team_count: options.teams as i32,
            state_tiebreak: options.tiebreak,
            best_third_places: options.best_third_places,
            round_count: options.round_count,
            clubs: members.clone(),
            ..Default::default()
        });
        if format_code == 1068 && members.len() == 68 {
            self.format_1068_preliminary(competition, &members);
        } else if !clubs.is_empty() {
            self.stage_fixtures(stage, options.group_sizes.as_deref(), by_rows);
        }
        // f.s.yH()
        let days = self.world.stage(stage).numbers.len() as i32;
        self.world.stage_mut(stage).value_ze = days;
        stage
    }

    /// `f.s.a(at, ArrayList)` for format 1068: clubs 60..68 play a 2-legged preliminary knockout.
    pub(crate) fn format_1068_preliminary(&mut self, competition: CompetitionId, members: &[ClubId]) {
        let mut prelim: Vec<ClubId> = members[60..68].iter().copied().rev().collect();
        self.runtime.rng.shuffle(&mut prelim);
        let two_legged = vec![true; 7];
        let ko = self.new_knockout_stage(competition, None, 8, 1, 0, two_legged, 1068);
        self.world.competition_mut(competition).knockout = Some(ko);
        self.new_knockout_round(ko, &prelim, 0, true, 0, 1, false);
        if let Some(r) = self.world.stage_mut(ko).rounds.last_mut() {
            r.format_code = 1068;
        }
    }

    /// The fixtures of a stage's table or groups (the end of the constructor and of `aN`).
    fn stage_fixtures(&mut self, stage: StageId, group_sizes: Option<&[i32]>, by_rows: bool) {
        let s = self.world.stage(stage);
        if s.group_count <= 1 {
            let clubs = s.clubs.clone();
            let both = s.double_round;
            self.league_fixtures(stage, &clubs, both);
        } else if let Some(sizes) = group_sizes {
            // f.s.a(int, int[]): each group the next clubs, its own table
            let (clubs, groups, both) = (s.clubs.clone(), s.group_count as usize, s.double_round);
            let mut next = 0;
            for &size in &sizes[..groups] {
                let row = clubs[next..next + size as usize].to_vec();
                next += size as usize;
                self.world.stage_mut(stage).groups.push(Group { clubs: row.clone() });
                self.league_fixtures(stage, &row, both);
            }
        } else {
            self.group_fixtures(stage, by_rows);
        }
    }

    /// `f.s.j(int, boolean)`: the clubs in groups, each group's table drawn.
    pub(crate) fn group_fixtures(&mut self, stage: StageId, by_rows: bool) {
        let s = self.world.stage(stage);
        let groups = s.group_count as usize;
        let clubs = s.clubs.clone();
        let per = clubs.len() / groups;
        let mut table = vec![Vec::with_capacity(per); groups];
        if by_rows {
            for (g, row) in table.iter_mut().enumerate() {
                row.extend_from_slice(&clubs[g * per..(g + 1) * per]);
            }
        } else {
            for p in 0..per {
                for (g, row) in table.iter_mut().enumerate() {
                    row.push(clubs[p * groups + g]);
                }
            }
        }
        let (within, both, kind, format_code) = (s.games_within_group, s.double_round, s.kind, s.format_code);
        for row in &table {
            self.world.stage_mut(stage).groups.push(Group { clubs: row.clone() });
            if within {
                self.league_fixtures(stage, row, both);
            }
        }
        if !within && (kind != 7 || self.world.game.season != 1) {
            self.cross_group_fixtures(stage, &table, format_code, both);
        }
    }

    /// `f.s.a(ArrayList, boolean, true, ArrayList)`: the games across groups, from the fixed
    /// tables of formulas 7 (`t.a(ArrayList, ArrayList)`) and 10 (`t.b(ArrayList, ArrayList)`).
    fn cross_group_fixtures(&mut self, stage: StageId, table: &[Vec<ClubId>], format_code: i32, both: bool) {
        use crate::fixture_tables::{CROSS_GROUPS_16, CROSS_GROUPS_20};
        let rounds: Vec<Vec<(usize, usize, usize, usize)>> = match format_code {
            7 => CROSS_GROUPS_16.iter().map(|r| r.to_vec()).collect(),
            10 => CROSS_GROUPS_20.iter().map(|r| r.to_vec()).collect(),
            _ => Vec::new(),
        };
        let fits = rounds.iter().flatten().all(|&(g, p, h, q)| table.get(g).is_some_and(|r| p < r.len()) && table.get(h).is_some_and(|r| q < r.len()));
        if rounds.is_empty() || !fits {
            // Not in the original: any other format throws there (no table); each half of the
            // groups plays the other half instead.
            if table.len() >= 2 {
                let half = table.len() / 2;
                for i in 0..half {
                    let mut combined = table[i].clone();
                    combined.extend_from_slice(&table[i + half]);
                    self.league_fixtures(stage, &combined, both);
                }
            }
            return;
        }
        let s = self.world.stage(stage);
        let competition = s.competition.expect("a stage belongs to a competition");
        let days = self.free_days(s.kind_code(), s.skip_two_dates);
        for (r, pairs) in rounds.iter().enumerate() {
            let Some(&day) = days.get(r) else { break };
            for &(g, p, h, q) in pairs {
                self.new_match(stage, r as i32, table[g][p], table[h][q], day, competition, None);
            }
            let d = day as i32;
            if !self.world.stage(stage).numbers.contains(&d) {
                self.world.stage_mut(stage).numbers.push(d);
            }
        }
    }

    /// `f.s.aN(boolean)` of a stage outside the national leagues: everything of the last
    /// season goes, and with `clear` the clubs too; the clubs left get new fixtures.
    pub(crate) fn restart_stage(&mut self, stage: StageId, clear: bool) {
        let s = self.world.stage(stage);
        let format_code = s.format_code;
        if s.country_ref.is_some() {
            self.reset_league_stage(stage);
            return;
        }
        let competition = s.competition.expect("a stage belongs to a competition");
        if format_code == 1020 {
            self.world.competition_mut(competition).second_league = None;
        }
        let s = self.world.stage_mut(stage);
        s.club_ns = None;
        s.groups.clear();
        s.knockout = None;
        s.numbers.clear();
        s.round = 1;
        if clear {
            s.clubs.clear();
        }
        // at.mw(): the competition's scorers
        self.world.competition_mut(competition).scorers.clear();
        let clubs = self.world.stage(stage).clubs.clone();
        if !clubs.is_empty() {
            if format_code == 1068 && clubs.len() == 68 {
                self.format_1068_preliminary(competition, &clubs);
            } else {
                self.stage_fixtures(stage, None, false);
            }
        }
    }
}

impl Sim<'_> {
    /// `f.s.yP()`: the stage's qualified to the knockout after it: the continental cups pair
    /// group winners with runners-up (by the table in South America and the rest, shuffled in
    /// Europe); else the first of each group (or of the table) in the pairing order of their
    /// number.
    pub(crate) fn knockout_after_stage(&mut self, stage: StageId) {
        let s = self.world.stage(stage);
        let competition = s.competition.expect("a stage belongs to a competition");
        let (kind, subkind) = (s.kind, self.world.competition(competition).subkind);
        let two_legged = s.two_legged_rounds[0];
        let mut away_goals = false;
        let mut drawn: Vec<ClubId> = Vec::new();
        if !s.groups.is_empty() && !s.qualify_by_overall_table {
            let by_table = kind == 4 && (1..=3).contains(&subkind);
            let shuffled = (kind == 4 || kind == 6) && subkind == 0;
            if (kind == 4 || kind == 6) && subkind == 1 {
                away_goals = true;
            }
            if shuffled || by_table {
                let mut firsts: Vec<ClubId> = s.groups.iter().map(|g| g.clubs[0]).collect();
                let mut seconds: Vec<ClubId> = s.groups.iter().map(|g| g.clubs[1]).collect();
                if by_table {
                    firsts.sort_by(|&a, &b| standings(self.world, stage, a, b));
                    seconds.sort_by(|&a, &b| standings(self.world, stage, a, b));
                } else {
                    self.runtime.rng.shuffle(&mut firsts);
                    self.runtime.rng.shuffle(&mut seconds);
                }
                const FIRSTS: [usize; 8] = [0, 7, 3, 4, 1, 6, 2, 5];
                const SECONDS: [usize; 8] = [7, 0, 4, 3, 6, 1, 5, 2];
                for i in 0..firsts.len() {
                    drawn.push(seconds[SECONDS[i]]);
                    drawn.push(firsts[FIRSTS[i]]);
                }
            } else {
                let per = s.knockout_teams.max(0) as usize;
                let min_group = s.groups.iter().map(|g| g.clubs.len()).min().unwrap_or(0);
                // Not in the original: custom patches may set `knockout_teams` to total qualifiers
                // rather than per-group qualifiers (e.g. 16 with 12 groups of 2). Clamp safely so
                // slicing never panics.
                let qualified: Vec<ClubId> = if per <= min_group {
                    s.groups.iter().flat_map(|g| g.clubs[..per].to_vec()).collect()
                } else if !s.groups.is_empty() && per.is_multiple_of(s.groups.len()) && per / s.groups.len() <= min_group {
                    let each = per / s.groups.len();
                    s.groups.iter().flat_map(|g| g.clubs[..each].to_vec()).collect()
                } else {
                    let max_pow2 = |n: usize| if n < 2 { 0 } else { 1usize << (usize::BITS - 1 - n.leading_zeros()) };
                    let take = max_pow2(per.min(s.clubs.len()));
                    s.clubs[..take].to_vec()
                };
                let order: Option<&[usize]> = if s.format_code != 7 && s.format_code != 10 {
                    match qualified.len() {
                        64 => Some(&Z64),
                        32 => Some(&ZY),
                        16 => Some(if two_legged { &ZX[..] } else { &ZW[..] }),
                        8 => Some(if two_legged { &ZV[..] } else { &ZU[..] }),
                        4 => Some(if two_legged { &ZR[..] } else { &ZQ[..] }),
                        2 => Some(if two_legged { &ZN[..] } else { &ZM[..] }),
                        _ => None,
                    }
                } else if qualified.len() == 8 {
                    Some(if two_legged { &ZT[..] } else { &ZS[..] })
                } else {
                    None
                };
                drawn = match order {
                    Some(o) => (0..qualified.len()).map(|i| qualified[o[i]]).collect(),
                    None => qualified,
                };
            }
        } else {
            let take = (s.knockout_teams.max(0) as usize).min(s.clubs.len());
            let qualified: Vec<ClubId> = s.clubs[..take].to_vec();
            let order: Option<&[usize]> = match qualified.len() {
                16 => Some(&ZW),
                8 => Some(if two_legged { &ZV[..] } else { &ZU[..] }),
                4 => Some(if two_legged { &ZP[..] } else { &ZO[..] }),
                2 => Some(if two_legged { &ZN[..] } else { &ZM[..] }),
                _ => None,
            };
            drawn = match order {
                Some(o) => (0..qualified.len()).map(|i| qualified[o[i]]).collect(),
                None => qualified,
            };
        }
        // Not in the original: if a malformed custom config yields fewer than 2 clubs (or a
        // non-power-of-two total), trim to the largest power of two or settle the title directly.
        if drawn.len() < 2 {
            let s = self.world.stage(stage);
            let (champion, runner_up) = (s.clubs.first().copied(), s.clubs.get(1).copied());
            self.record_title(competition, Some(stage), champion, runner_up);
            return;
        }
        if !drawn.len().is_power_of_two() {
            let pow2 = 1usize << (usize::BITS - 1 - drawn.len().leading_zeros());
            drawn.truncate(pow2);
        }
        let (legs, format) = (s.two_legged_rounds.clone(), s.format_code);
        if format == 1020 && drawn.len() == 8 {
            // f.B.a(ArrayList, f.s, int): 8-team 2-group second stage of format 1020
            let second_opts = StageOptions {
                teams: 8,
                groups: 2,
                knockout_teams: 1,
                two_rounds: true,
                format_code: 1022,
                ..Default::default()
            };
            let second = self.new_league_stage(&second_opts, &drawn, 0, 1, competition, true);
            self.world.competition_mut(competition).second_league = Some(second);
            return;
        }
        let knockout = self.new_knockout_stage(competition, Some(stage), drawn.len() as i32, kind, 0, legs, -1);
        self.world.stage_mut(stage).knockout = Some(knockout);
        self.new_knockout_round(knockout, &drawn, 0, two_legged, 0, kind, away_goals);
        if format == 1802 || format == 1803 {
            self.world.stage_mut(knockout).phase_code = format;
        }
    }

    /// `f.s.yO()`: the first of each group and the best of the thirds (or of the seconds, in
    /// the formats that keep fewer per group), paired by their number.
    pub(crate) fn knockout_with_best_thirds(&mut self, stage: StageId) {
        let s = self.world.stage(stage);
        let competition = s.competition.expect("a stage belongs to a competition");
        let per = s.knockout_teams.max(0) as usize;
        let (groups, format, division) = (s.group_count, s.format_code, s.division);
        let mut qualified: Vec<ClubId> = s.groups.iter().flat_map(|g| g.clubs[..per.min(g.clubs.len())].to_vec()).collect();
        let place = if groups == 10 && format == 1403 || groups == 17 { 1 } else { 2 };
        let need = if groups == 10 && format == 1403 { 2 } else { 3 };
        let mut others: Vec<ClubId> = s.groups.iter().filter(|g| g.clubs.len() >= need).map(|g| g.clubs[place]).collect();
        if division == 4 {
            qualified.sort_by(|&a, &b| standings(self.world, stage, a, b));
        }
        others.sort_by(|&a, &b| standings(self.world, stage, a, b));
        let best = match groups {
            10 if format == 1403 => 6,
            3 => 2,
            6 => 4,
            12 => 8,
            17 => 15,
            _ => 0,
        };
        if others.len() >= best {
            qualified.extend_from_slice(&others[..best]);
        }
        let two_legged = self.world.stage(stage).two_legged_rounds[0];
        let order: Option<&[usize]> = match qualified.len() {
            32 => Some(&ZZ),
            16 => Some(&ZW),
            8 => Some(if two_legged { &ZV[..] } else { &ZU[..] }),
            _ => None,
        };
        let Some(order) = order else { return };
        let drawn: Vec<ClubId> = (0..qualified.len()).map(|i| qualified[order[i]]).collect();
        let s = self.world.stage(stage);
        let (legs, kind) = (s.two_legged_rounds.clone(), s.kind);
        let knockout = self.new_knockout_stage(competition, Some(stage), drawn.len() as i32, kind, 0, legs, -1);
        self.world.stage_mut(stage).knockout = Some(knockout);
        self.new_knockout_round(knockout, &drawn, 0, two_legged, 0, kind, false);
    }
}

#[cfg(test)]
mod tests {
    use brasfoot_engine::hooks::NoSystems;
    use brasfoot_model::ids::{ClubId, CompetitionId};
    use brasfoot_model::rng::RandomSource;
    use brasfoot_model::runtime::Runtime;
    use brasfoot_model::saved::{Club, Competition, Day};
    use brasfoot_model::world::World;

    use crate::Sim;
    use crate::stages::StageOptions;

    fn test_world(club_count: usize) -> (World, Runtime, Vec<ClubId>, CompetitionId) {
        let mut world = World::default();
        world.game.days = (0..365).map(|i| Day { kind: if i % 3 == 0 { 1 } else { 0 }, ..Default::default() }).collect();
        let clubs: Vec<ClubId> = (0..club_count)
            .map(|i| {
                let id = ClubId(world.clubs.len() as u32);
                world.clubs.push(Club { name: format!("Club {i}"), ..Default::default() });
                id
            })
            .collect();
        let comp = CompetitionId(world.competitions.len() as u32);
        world.competitions.push(Competition { kind: 1, ..Default::default() });
        (world, Runtime::new(RandomSource::deterministic(42)), clubs, comp)
    }

    #[test]
    fn knockout_after_stage_handles_total_knockout_teams_larger_than_group_size() {
        for (teams, groups, knockout_teams, expected) in [(28, 12, 16, 16), (48, 8, 32, 32), (20, 4, 2, 8)] {
            let (mut world, mut runtime, clubs, comp) = test_world(teams);
            let mut hooks = NoSystems::default();
            let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };
            let opts = StageOptions { teams, groups, knockout_teams, two_rounds: false, ..Default::default() };
            let stage = sim.new_league_stage(&opts, &clubs, 0, 1, comp, false);
            sim.knockout_after_stage(stage);
            let ko = sim.world.stage(stage).knockout.expect("knockout stage created");
            let r0 = &sim.world.stage(ko).rounds[0];
            assert_eq!(r0.club_count, expected, "teams={teams} groups={groups} ko={knockout_teams}");
            assert_eq!(r0.first_leg.len() * 2, expected as usize);
        }
    }
}
