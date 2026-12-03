// Port of the friendlies: the friendly competition f.a (its free dates f.a.L(ah), the rival's
// answer f.a.a(ah, ah, int, int) with the fee f.a.xY(), the match f.a.b(ah, ah, int, int)) as the
// screen a.h uses them, and the pre-season friendly tournament f.L.a(ArrayList, int, String,
// String, boolean) as the screen a.jH builds it.

use brasfoot_model::ids::{ClubId, MatchId};
use brasfoot_model::saved::{Competition, CompetitionKind};

use crate::Sim;
use crate::stages::StageOptions;

/// `best.a.R`: the calendar days the clubs' friendlies go on.
pub const CLUB_FRIENDLY_DAY: i32 = 100;
/// `best.a.ow`: the friendly tournament's days.
pub const TOURNAMENT_DAY: i32 = 15;

/// `f.a.a(ah, ah, int, int)`: what the rival says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FriendlyAnswer {
    /// 0, "Amistoso recusado"
    Refused,
    /// 1, "Amistoso marcado"
    Accepted,
    /// 2: the rival already plays that day.
    Busy,
    /// 3: it plays for a fee (`f.a.ci`), which the club pays if it agrees.
    Fee(i32),
}

/// The fee by the rival's reputation (`f.a.a`'s three tables): a rival of the same country when
/// the club plays away, then abroad or at home, then abroad at home.
const FEE_SAME_COUNTRY: [i32; 6] = [0, 0, 10000, 50000, 150000, 250000];
const FEE_ABROAD: [i32; 6] = [0, 0, 20000, 80000, 200000, 450000];
const FEE_ABROAD_AT_HOME: [i32; 6] = [0, 0, 30000, 100000, 250000, 500000];

/// The formulas of `a.jH` (`afG`), with their sizes (`afD`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TournamentFormula {
    /// 0, "2 grupos de 4, semi e final"
    TwoGroupsOfFour,
    /// 1, "1 grupo de 4, final"
    OneGroupOfFour,
    /// 2, "1 grupo de 6"
    OneGroupOfSix,
}

impl TournamentFormula {
    pub const ALL: [TournamentFormula; 3] = [TournamentFormula::TwoGroupsOfFour, TournamentFormula::OneGroupOfFour, TournamentFormula::OneGroupOfSix];

    /// `jH.afD`
    pub fn teams(self) -> usize {
        match self {
            TournamentFormula::TwoGroupsOfFour => 8,
            TournamentFormula::OneGroupOfFour => 4,
            TournamentFormula::OneGroupOfSix => 6,
        }
    }

    fn index(self) -> i32 {
        match self {
            TournamentFormula::TwoGroupsOfFour => 0,
            TournamentFormula::OneGroupOfFour => 1,
            TournamentFormula::OneGroupOfSix => 2,
        }
    }
}

impl Sim<'_> {
    /// `f.a.d(ah, int)`: whether the club plays on the day.
    pub fn plays_on(&self, club: ClubId, day: usize) -> bool {
        self.world.game.days[day].matches.iter().any(|&m| {
            let g = self.world.game_match(m);
            g.home == Some(club) || g.away == Some(club)
        })
    }

    /// `f.a.L(ah)`: the friendly days after today the club is free on.
    pub fn friendly_dates(&self, club: ClubId) -> Vec<usize> {
        let today = self.world.today_millis();
        (0..self.world.game.days.len())
            .filter(|&d| self.world.game.days[d].kind == CLUB_FRIENDLY_DAY)
            .filter(|&d| self.world.game.days[d].date > today && !self.plays_on(club, d))
            .collect()
    }

    /// `f.a.a(ah, ah, int, int)`: the rival's answer to the club, playing at home or away, on
    /// the day. A reputation 5 rival plays only bigger clubs, unless paid.
    pub fn friendly_answer(&self, club: ClubId, rival: ClubId, at_home: bool, day: usize) -> FriendlyAnswer {
        if self.plays_on(rival, day) {
            return FriendlyAnswer::Busy;
        }
        let r = self.world.club(rival);
        if r.human {
            return FriendlyAnswer::Accepted;
        }
        let mine = self.world.club(club).reputation;
        let theirs = r.reputation;
        let same_country = self.world.club(club).country == r.country;
        let fee_of = |table: &[i32; 6]| table.get(theirs.max(0) as usize).copied().unwrap_or(0);
        let fee = if !at_home {
            if theirs == 5 && mine < 4 {
                return FriendlyAnswer::Fee(300000);
            }
            if theirs == 5 && mine < 3 {
                return FriendlyAnswer::Refused;
            }
            if theirs == 4 && mine < 2 {
                return FriendlyAnswer::Fee(200000);
            }
            if theirs == 4 && mine <= 1 {
                return FriendlyAnswer::Refused;
            }
            if same_country { fee_of(&FEE_SAME_COUNTRY) } else { fee_of(&FEE_ABROAD) }
        } else {
            if theirs == 5 && mine != 5 {
                return FriendlyAnswer::Refused;
            }
            if theirs == 4 && mine < 2 {
                return FriendlyAnswer::Refused;
            }
            if same_country { fee_of(&FEE_ABROAD) } else { fee_of(&FEE_ABROAD_AT_HOME) }
        };
        if fee > 0 { FriendlyAnswer::Fee(fee) } else { FriendlyAnswer::Accepted }
    }

    /// `a.h.mL()` after a yes to the fee: `ah.w(fee, -1)`.
    pub fn pay_friendly_fee(&mut self, club: ClubId, fee: i32) {
        self.world.club_payment(club, fee, -1);
    }

    /// `f.a.b(ah, ah, int, int)`: the friendly on the day, at the home club's ground. None when
    /// the career has no friendly competition.
    pub fn schedule_friendly(&mut self, club: ClubId, rival: ClubId, at_home: bool, day: usize) -> Option<MatchId> {
        let competition = self.world.game.friendly?;
        let (home, away) = if at_home { (club, rival) } else { (rival, club) };
        Some(self.new_match_in(None, 0, home, away, day, competition, None))
    }

    /// `f.L.a(ArrayList, int, String, String, boolean)`: the friendly tournament with these
    /// clubs, its name and host city, the clubs drawn into the groups when `draw` (else in the
    /// order given, the first four in group A). Its matches go on the tournament's days
    /// (`f.s` with day kind 15).
    pub fn create_friendly_tournament(&mut self, mut clubs: Vec<ClubId>, formula: TournamentFormula, name: &str, city: &str, draw: bool) {
        if clubs.len() != formula.teams() {
            return;
        }
        let cup = match self.world.game.friendly_tournament {
            Some(c) => c,
            None => {
                // new f.L(): F(15, 0), "Torneio Amistoso"
                let id = brasfoot_model::ids::CompetitionId(self.world.competitions.len() as u32);
                self.world.competitions.push(Competition { class: CompetitionKind::FriendlyTournament, kind: TOURNAMENT_DAY, subkind: 0, ..Default::default() });
                self.world.game.friendly_tournament = Some(id);
                id
            }
        };
        let c = self.world.competition_mut(cup);
        c.name = name.to_owned();
        c.text_agn = city.to_owned();
        let groups = if formula.index() == 0 { 2 } else { 1 };
        let knockout_teams = if formula.index() == 2 { 0 } else { 2 };
        let options = StageOptions {
            teams: clubs.len(),
            groups,
            knockout_teams,
            two_rounds: false,
            two_legged_knockout: vec![false; 7],
            ..Default::default()
        };
        if draw {
            // Collections.shuffle(ArrayList): its own Random
            self.runtime.rng.shuffle(&mut clubs);
        }
        let stage = self.new_league_stage(&options, &clubs, 0, TOURNAMENT_DAY, cup, true);
        self.world.stage_mut(stage).name = name.to_owned();
        self.world.competition_mut(cup).main_stage = Some(stage);
    }
}
