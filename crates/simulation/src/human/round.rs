// Port of the round screen: best.s.dx() and the groups it shows (dI, dF, dy, dJ), and a.dV, which
// plays the human clubs' matches minute by minute and shows the others (Y, qa, qg, aa, a(v, I, A,
// int), qc, qd, qe, g(I)), with the game logic of its dialogs: the penalty of a.gb, the shoot-out
// of a.bg, and what opening a.cD does.

use std::cmp::Ordering;
use std::collections::HashMap;

use brasfoot_engine::clubs;
use brasfoot_engine::engine::MatchEngine;
use brasfoot_engine::simulate::{Play, event_kind};
use brasfoot_model::ids::{ClubId, CompetitionId, MatchId, PlayerId};
use brasfoot_model::saved::CompetitionKind;
use brasfoot_model::world::World;

use crate::Sim;

/// `MatchEvent::detail` of a penalty.
const PENALTY: i32 = 3;

/// A row of the round screen (`components.v`): a competition's title or a match, with the
/// goals the screen has shown.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LiveRow {
    pub game_match: Option<MatchId>,
    pub competition: Option<CompetitionId>,
    /// `v.Pt`: a human club plays it.
    pub human: bool,
    /// `v.Pq`, `v.Pr`
    pub goals: [i32; 2],
}

/// The state of `best.s` and `a.dV` while a day's round is on screen. An online room's host
/// sends it to the players after each minute, without the engines.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct LiveRound {
    /// `s.cS`: the groups of competitions shown one after the other, with whether each is still
    /// to be shown (`components.A.uc()`).
    groups: Vec<(Vec<CompetitionId>, bool)>,
    /// `dV.vK`
    rows: Vec<LiveRow>,
    /// `dV.GT`: the minute.
    minute: i32,
    /// `dV.dB`: the half.
    half: i32,
    /// `dV.GU`: the group's matches are over.
    over: bool,
    /// The engines `I.V()` left for the human clubs' matches (`I.go`).
    #[serde(skip)]
    engines: HashMap<MatchId, MatchEngine>,
    /// `best.s.cR` is set: the screen is on.
    pub on: bool,
    /// The penalties of the human clubs' matches the day played (`a.gb`), for the screen to
    /// tell, in order.
    #[serde(default)]
    kicks: Vec<PenaltyKick>,
    /// The shoot-outs the day played (`a.bg`), in order.
    #[serde(default)]
    shootouts: Vec<Shootout>,
    /// What the round waits for from a screen (`HumanDecisions::asks_on_screen`).
    #[serde(default)]
    question: Option<RoundQuestion>,
    /// The group's matches still to go to their shoot-outs (`dV.qd()`), and the orders the
    /// screen gave for the first.
    #[serde(default)]
    shootouts_left: Vec<MatchId>,
    #[serde(default)]
    orders: Vec<(ClubId, Vec<PlayerId>)>,
}

/// A penalty of a human club's match as `a.gb` tells it: the draws of its commentary and how
/// it ended.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PenaltyKick {
    pub game_match: MatchId,
    /// The club that takes it.
    pub club: ClubId,
    pub taker: PlayerId,
    pub keeper: Option<PlayerId>,
    pub scored: bool,
    /// `gb.py()`: which of the six lines of the preparation.
    pub preparation: i32,
    /// `gb.rJ()`: which of the five lines of the kick.
    pub strike: i32,
    /// `gb.nO()`: which of the seven lines of the goal or the miss.
    pub outcome: i32,
}

/// One kick of a shoot-out (`components.X`).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ShootoutKick {
    /// 0 home, 1 away.
    pub side: usize,
    pub player: Option<PlayerId>,
    pub scored: bool,
}

/// A shoot-out as `a.bg` shows it, kick by kick.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Shootout {
    pub game_match: MatchId,
    pub kicks: Vec<ShootoutKick>,
    pub score: [i32; 2],
    /// 0 home, 1 away.
    pub winner: usize,
}

/// A question of the round to the human, which stops it until answered.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum RoundQuestion {
    /// `a.gh`: who takes the penalty the club just got. `event` is the penalty's in the
    /// match's events; `side` 1 home, 2 away; `taker` the engine's.
    PenaltyTaker { game_match: MatchId, club: ClubId, row: usize, event: usize, side: usize, taker: Option<PlayerId> },
    /// `a.C`: the club's shoot-out order, `listed` as the dialog lists it (`b.f.KZ`).
    ShootoutOrder { game_match: MatchId, club: ClubId, listed: Vec<PlayerId> },
}

impl LiveRound {
    pub fn minute(&self) -> i32 {
        self.minute
    }

    pub fn half(&self) -> i32 {
        self.half
    }

    pub fn is_over(&self) -> bool {
        self.over
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn rows(&self) -> &[LiveRow] {
        &self.rows
    }

    pub fn human_row(&self) -> Option<&LiveRow> {
        self.rows.iter().find(|r| r.human)
    }

    /// The day's penalties of the human clubs' matches so far, in order.
    pub fn kicks(&self) -> &[PenaltyKick] {
        &self.kicks
    }

    /// The day's shoot-outs so far, in order.
    pub fn shootouts(&self) -> &[Shootout] {
        &self.shootouts
    }

    /// What the round waits for, if anything: it does not go on until it is answered.
    pub fn question(&self) -> Option<&RoundQuestion> {
        self.question.as_ref()
    }

    /// `Taticas.Partida.automatica` of a human club's match: the staff picked the human's
    /// tactic for it.
    pub fn automatic_tactic(&self, m: MatchId) -> bool {
        self.engines.get(&m).and_then(|e| e.tactics.as_ref()).is_some_and(|t| t.automatic)
    }
}

/// `h.a.abg`, the shoot-out order of an AI club: higher position first, else strength, else
/// fitness. It never says "after" for a lower position, so it is not consistent and the order
/// is the one Java's sort gives.
fn shootout_rule(world: &World, a: PlayerId, b: PlayerId) -> Ordering {
    let (pa, pb) = (world.player(a), world.player(b));
    if pa.position > pb.position {
        Ordering::Less
    } else if pa.strength > pb.strength {
        Ordering::Less
    } else if pa.strength < pb.strength {
        Ordering::Greater
    } else if pa.fitness > pb.fitness {
        Ordering::Less
    } else if pa.fitness < pb.fitness {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

impl Sim<'_> {
    /// The AI's change for a human side whose coach is away (see `Play::stand_in_change`).
    pub fn stand_in_change(&mut self, m: MatchId, side: usize, half: i32, minute: i32) {
        self.new_play(m).stand_in_change(side, half, minute);
    }

    fn new_play(&mut self, m: MatchId) -> Play<'_> {
        Play { world: self.world, runtime: self.runtime, hooks: self.hooks, game_match: m }
    }

    /// `at.iq()`: the country of a national league (other competitions have none here).
    fn competition_country(&self, c: CompetitionId) -> Option<brasfoot_model::ids::CountryId> {
        let competition = self.world.competition(c);
        if competition.class == CompetitionKind::NationalLeague { competition.country_ref } else { None }
    }

    fn human_plays(&self, m: MatchId) -> bool {
        let (h, a) = self.sides(m);
        self.world.club(h).human || self.world.club(a).human
    }

    /// `Z.ei()`: a human club is in one of the country's leagues.
    fn country_has_human_club(&self, country: brasfoot_model::ids::CountryId) -> bool {
        self.world.country(country).divisions.iter().any(|&d| {
            self.world.competition(d).league.is_some_and(|s| self.world.stage(s).clubs.iter().any(|&c| self.world.club(c).human))
        })
    }

    /// `Z.ej()`: one of the country's leagues plays today.
    fn country_plays_today(&self, country: brasfoot_model::ids::CountryId) -> bool {
        let divisions = &self.world.country(country).divisions;
        self.today_matches().iter().any(|&m| self.world.game_match(m).competition.is_some_and(|c| divisions.contains(&c)))
    }

    /// `s.b(at)`: whether the round screen shows a competition.
    fn round_shows(&self, c: CompetitionId) -> bool {
        if self.today_matches().iter().any(|&m| self.world.game_match(m).competition == Some(c) && self.human_plays(m)) {
            return true;
        }
        let comp = self.world.competition(c);
        if comp.kind == 0 {
            return false;
        }
        let idx = match comp.class {
            CompetitionKind::WorldCup => Some(0),
            CompetitionKind::EuropeanChampionship
            | CompetitionKind::CopaAmerica
            | CompetitionKind::AfricaCupOfNations
            | CompetitionKind::AsianCup
            | CompetitionKind::GoldCup
            | CompetitionKind::OceaniaNationsCup => Some(1),
            CompetitionKind::EuroQualifiers
            | CompetitionKind::SouthAmericanQualifiers
            | CompetitionKind::AfricanQualifiers
            | CompetitionKind::AsianQualifiers
            | CompetitionKind::ConcacafQualifiers
            | CompetitionKind::OceaniaQualifiers => Some(2),
            CompetitionKind::NationsLeagueM | CompetitionKind::NationsLeagueN => Some(3),
            CompetitionKind::Finalissima => Some(4),
            CompetitionKind::ChampionsLeague => Some(5),
            CompetitionKind::Libertadores => Some(6),
            CompetitionKind::CafChampionsLeague => Some(7),
            CompetitionKind::AfcChampionsLeague => Some(8),
            CompetitionKind::ConcacafChampionsCup => Some(9),
            CompetitionKind::OfcChampionsLeague => Some(10),
            CompetitionKind::EuropaLeague => Some(11),
            CompetitionKind::CopaSudamericana => Some(12),
            CompetitionKind::ConferenceLeague => Some(13),
            CompetitionKind::IntercontinentalCup => Some(14),
            CompetitionKind::SuperCupE | CompetitionKind::SuperCupD => Some(15),
            CompetitionKind::NationalCup => Some(16),
            CompetitionKind::StateChampionship => Some(17),
            CompetitionKind::RegionalCup => Some(18),
            CompetitionKind::NationalSuperCup => Some(19),
            CompetitionKind::FriendlyTournament => Some(20),
            _ => None,
        };
        idx.and_then(|i| self.world.game.show_international.get(i).copied()).unwrap_or(false)
    }

    /// The day of a human club's match with the screens on: `f.ap()` once every human line-up
    /// is confirmed. The AI picks its line-ups (`ah.kh()`), the AI-only matches are played
    /// (`I.he()`), the round screen plays the rest (`s.dx()`) and the day ends (`f.at()`).
    pub fn play_human_day(&mut self) {
        let mut round = self.start_human_day();
        while round.on {
            self.round_tick_step(&mut round);
        }
    }

    /// Starts today's round screen: AI lineups and matches are played, and the round screen
    /// is primed for display and stepping.
    pub fn start_human_day(&mut self) -> LiveRound {
        self.runtime.checkpoint("day");
        self.pick_ai_lineups();
        let matches = self.today_matches();
        for m in matches {
            let g = self.world.game_match(m);
            for (club, side, empty) in [
                (g.home, 1, g.home_played.is_empty()),
                (g.away, 2, g.away_played.is_empty()),
            ] {
                if let Some(club) = club
                    && empty
                    && self.world.club(club).human
                {
                    brasfoot_engine::lineup::pick_ai_lineup(&mut self.world, &mut self.runtime, club, Some(m), side, -1, true);
                }
            }
        }
        self.runtime.checkpoint("ai line-ups");
        let engines = self.play_today_with_engines();
        self.runtime.checkpoint("ai matches");
        let mut round = LiveRound {
            groups: Vec::new(),
            rows: Vec::new(),
            minute: 0,
            half: 1,
            over: false,
            engines,
            on: true,
            kicks: Vec::new(),
            shootouts: Vec::new(),
            question: None,
            shootouts_left: Vec::new(),
            orders: Vec::new(),
        };
        self.start_round(&mut round);
        round
    }

    /// Steps the round screen forward by one minute tick.
    /// A question still open gets the answer of the human who changes nothing first, so a
    /// caller that only ticks always gets to the end.
    pub fn round_tick_step(&mut self, round: &mut LiveRound) {
        match round.question.clone() {
            Some(RoundQuestion::PenaltyTaker { .. }) => self.answer_penalty_taker(round, None),
            Some(RoundQuestion::ShootoutOrder { listed, .. }) => self.answer_shootout_order(round, listed),
            None if round.on => self.round_tick(round),
            None => {}
        }
    }

    /// The answer to `RoundQuestion::PenaltyTaker`: the taker (`None` keeps the engine's) takes
    /// it, and the minute's events go on from there.
    pub fn answer_penalty_taker(&mut self, round: &mut LiveRound, taker: Option<PlayerId>) {
        let Some(RoundQuestion::PenaltyTaker { game_match: m, row, event, side, .. }) = round.question.take() else { return };
        if let Some(taker) = taker {
            self.world.game_match_mut(m).events[event].player = Some(taker);
        }
        self.penalty(round, row, event, side);
        self.world.game_match_mut(m).events[event].flag_dg = true;
        self.show_minute_events(round);
    }

    /// The answer to `RoundQuestion::ShootoutOrder`: the club kicks in this order, and the
    /// group's shoot-outs go on.
    pub fn answer_shootout_order(&mut self, round: &mut LiveRound, order: Vec<PlayerId>) {
        let Some(RoundQuestion::ShootoutOrder { club, .. }) = round.question.take() else { return };
        round.orders.push((club, order));
        self.play_shootouts(round);
    }

    /// `s.dx()`: the groups of today's competitions, by the kind of the first.
    fn start_round(&mut self, round: &mut LiveRound) {
        let day = &self.world.game.days[self.world.game.day as usize];
        let competitions = day.competitions.clone();
        if let Some(&first) = competitions.first() {
            match self.world.competition(first).kind {
                1 => self.league_groups(round, &competitions),
                2 => self.cup_groups(round, &competitions),
                // s.dz(), s.dA(), s.dB(), s.dC(): every competition of the day on the screen at
                // once (dV.Y), no groups; at its end s.dJ() finds none left
                7 | 8 | 9 | 11 => round.groups.push((competitions.clone(), true)),
                10 => {
                    // s.dD()
                    let mut group = Vec::new();
                    for sc in self.world.game.regional_cups.iter().flatten().copied() {
                        if competitions.contains(&sc) && !group.contains(&sc) {
                            group.push(sc);
                        }
                    }
                    if !group.is_empty() {
                        round.groups.push((group, true));
                    }
                }
                3 => self.state_groups(round, &competitions),
                _ => {
                    // s.dy()
                    for &c in &competitions {
                        if self.round_shows(c) {
                            round.groups.push((vec![c], true));
                        }
                    }
                }
            }
        }
        self.next_group(round);
    }

    /// `s.dI()`: one group per country with a human club in its leagues (or followed, `Z.jr()`)
    /// that plays today; else the country of `f.bz()`.
    fn league_groups(&mut self, round: &mut LiveRound, competitions: &[CompetitionId]) {
        let mut last = Vec::new();
        for country in self.world.game.league_countries.clone() {
            let followed = self.country_has_human_club(country) || self.world.country(country).flag_hc;
            if followed && self.country_plays_today(country) {
                last = competitions.iter().copied().filter(|&c| self.competition_country(c) == Some(country)).collect();
                if !last.is_empty() {
                    round.groups.push((last.clone(), true));
                }
            }
        }
        if last.is_empty() {
            let favourite = self.world.game.value_bf;
            for country in self.world.game.league_countries.clone().into_iter().rev() {
                if self.world.country(country).country == favourite && self.country_plays_today(country) {
                    let group: Vec<CompetitionId> = competitions.iter().copied().filter(|&c| self.competition_country(c) == Some(country)).collect();
                    if !group.is_empty() {
                        round.groups.push((group, true));
                    }
                }
            }
        }
    }

    /// `s.dF()`: one group per country whose cup has a human club's match today; else the cup
    /// of the first coach's country (`f.bA()`).
    fn cup_groups(&mut self, round: &mut LiveRound, competitions: &[CompetitionId]) {
        let mut last: Vec<CompetitionId> = Vec::new();
        for country in self.world.game.league_countries.clone() {
            let Some(cup) = self.world.country(country).cup else { continue };
            let today: Vec<MatchId> = self.today_matches().into_iter().filter(|&m| self.world.game_match(m).competition == Some(cup)).collect();
            let human = today.iter().any(|&m| self.human_plays(m));
            if human && !today.is_empty() {
                last = competitions.iter().copied().filter(|&c| c == cup).collect();
                if !last.is_empty() {
                    round.groups.push((last.clone(), true));
                }
            }
        }
        if last.is_empty() {
            let fallback_country = self
                .world
                .game
                .human_coaches
                .first()
                .and_then(|&c| self.world.coach(c).club_id)
                .and_then(|club| {
                    let cid = self.world.club(club).country;
                    self.world.game.league_countries.iter().copied().find(|&c| self.world.country(c).country == cid)
                })
                .or_else(|| self.world.game.league_countries.first().copied());
            if let Some(country) = fallback_country
                && let Some(cup) = self.world.country(country).cup
                && competitions.contains(&cup)
            {
                round.groups.push((vec![cup], true));
            }
        }
    }

    /// `s.dE()`: state championship groups for the round screen.
    fn state_groups(&mut self, round: &mut LiveRound, competitions: &[CompetitionId]) {
        if self.world.game.show_states_grouped {
            let mut group = Vec::new();
            for &sl in &self.world.game.state_leagues {
                for &div in &self.world.state_league(sl).divisions {
                    if competitions.contains(&div) {
                        group.push(div);
                    }
                }
            }
            if !group.is_empty() {
                round.groups.push((group, true));
            }
            return;
        }
        let mut added = false;
        for sl in self.world.game.state_leagues.clone() {
            let divs = self.world.state_league(sl).divisions.clone();
            let has_human = divs.iter().any(|&d| {
                self.world
                    .competition(d)
                    .league
                    .is_some_and(|st| self.world.stage(st).clubs.iter().any(|&c| self.world.club(c).human))
            });
            if has_human {
                let group: Vec<CompetitionId> = divs.into_iter().filter(|d| competitions.contains(d)).collect();
                if !group.is_empty() {
                    round.groups.push((group, true));
                    added = true;
                }
            }
        }
        if !added {
            let user_state = self
                .world
                .game
                .human_coaches
                .first()
                .and_then(|&c| self.world.coach(c).club_id)
                .map(|c| self.world.club(c).state)
                .unwrap_or(-1);
            for target_state in [user_state, 25, 18, 22, 17, 10] {
                if target_state < 0 {
                    continue;
                }
                for sl in self.world.game.state_leagues.iter().rev().copied() {
                    let s = self.world.state_league(sl);
                    if s.state == target_state {
                        let group: Vec<CompetitionId> = s.divisions.iter().copied().filter(|d| competitions.contains(d)).collect();
                        if !group.is_empty() {
                            round.groups.push((group, true));
                            return;
                        }
                    }
                }
            }
        }
    }

    /// `s.dJ()`: the next group on screen (`dV.Y`), or the end of the day (`f.at()`).
    fn next_group(&mut self, round: &mut LiveRound) {
        if let Some(i) = round.groups.iter().position(|g| g.1) {
            round.groups[i].1 = false;
            let group = round.groups[i].0.clone();
            self.show_group(round, &group);
        } else {
            round.on = false;
            round.engines.clear();
            self.after_day();
        }
    }

    /// `dV.Y(ArrayList)`: the rows of a group: a title and the matches of each competition, in
    /// the day's order. Each match fixes its clubs' penalty taker and captain among the players
    /// on the pitch (`ah.Q`, `ah.O`).
    fn show_group(&mut self, round: &mut LiveRound, group: &[CompetitionId]) {
        round.minute = 0;
        round.rows.clear();
        round.half = 1;
        round.over = false;
        for &c in group {
            let mut first = true;
            for m in self.today_matches() {
                if self.world.game_match(m).competition != Some(c) {
                    continue;
                }
                if first {
                    round.rows.push(LiveRow { game_match: None, competition: Some(c), human: false, goals: [0, 0] });
                    first = false;
                }
                let (h, a) = self.sides(m);
                let human = self.world.club(h).human || self.world.club(a).human;
                let home_played = self.world.game_match(m).home_played.clone();
                let away_played = self.world.game_match(m).away_played.clone();
                self.fix_penalty_taker(h, &home_played);
                self.fix_captain(h, &home_played);
                self.fix_penalty_taker(a, &away_played);
                self.fix_captain(a, &away_played);
                let kind = self.world.competition(c).kind;
                if kind == 7 || (self.world.game_match(m).stadium.is_none() && (kind == 4 || kind == 6)) {
                    // I.p(String): the venue text of the row, transient
                }
                round.rows.push(LiveRow { game_match: Some(m), competition: Some(c), human, goals: [0, 0] });
            }
        }
    }

    /// `ah.Q(ArrayList)` and `ah.R(ArrayList)`: a penalty taker who is not on the pitch gives way
    /// to the strongest there with the penalty trait (9), else the strongest out of goal.
    fn fix_penalty_taker(&mut self, club: ClubId, on_pitch: &[PlayerId]) {
        if clubs::penalty_taker(self.world, club).is_some_and(|t| on_pitch.contains(&t)) {
            return;
        }
        let mut list = on_pitch.to_vec();
        if list.is_empty() {
            return;
        }
        brasfoot_engine::lineup::sort_by_strength(self.world, &mut list);
        let taker = list
            .iter()
            .copied()
            .find(|&p| self.world.player(p).trait1 == 9)
            .or_else(|| list.iter().copied().find(|&p| self.world.player(p).position != 0));
        // the third loop of R() reads the squad by the list's index, but has the second loop's
        // test, so it never finds anyone the second did not
        if let Some(t) = taker {
            self.world.club_mut(club).penalty_taker = Some(t);
        }
    }

    /// `ah.O(ArrayList)` and `ah.P(ArrayList)`: a captain who is not on the pitch gives way to
    /// the strongest there, the oldest among equals (`ah.nJ`), if he belongs to the club.
    fn fix_captain(&mut self, club: ClubId, on_pitch: &[PlayerId]) {
        if clubs::captain(self.world, club).is_some_and(|c| on_pitch.contains(&c)) {
            return;
        }
        let mut list = on_pitch.to_vec();
        if list.is_empty() {
            return;
        }
        list.sort_by(|&a, &b| {
            let (pa, pb) = (self.world.player(a), self.world.player(b));
            pb.strength.cmp(&pa.strength).then(pb.age.cmp(&pa.age))
        });
        if self.world.player(list[0]).club == Some(club) {
            self.world.club_mut(club).captain = Some(list[0]);
        }
    }

    /// `dV.qa()`: one tick of the screen's timer.
    fn round_tick(&mut self, round: &mut LiveRound) {
        self.runtime.checkpoint(&format!("tick {} {}", round.half, round.minute));
        round.minute += 1;
        let mut finished = false;
        if round.half == 1 {
            if round.minute > 48 {
                self.half_time(round);
            }
        } else if round.half == 2 && round.minute >= 51 {
            finished = true;
        }
        if finished {
            self.round_over(round);
        } else {
            self.round_minute(round);
        }
    }

    /// `dV.qg()`: half time. The human may get the substitutions window, the AI side of a human
    /// club's match makes its changes (`I.m(2, 0)`).
    fn half_time(&mut self, round: &mut LiveRound) {
        round.minute = 0;
        round.half = 2;
        if self.world.game.show_substitutions_window == 1 {
            for i in 0..round.rows.len() {
                if round.rows[i].human {
                    self.substitutions_window(round, i, true);
                }
            }
        }
        for i in 0..round.rows.len() {
            if round.rows[i].human {
                let m = round.rows[i].game_match.expect("a human row is a match");
                self.new_play(m).half_time_changes();
            }
        }
    }

    /// `dV.aa(false)`: the human clubs' matches play the minute, and every row shows the events
    /// it has reached.
    fn round_minute(&mut self, round: &mut LiveRound) {
        for i in 0..round.rows.len() {
            if !round.rows[i].human {
                continue;
            }
            let m = round.rows[i].game_match.expect("a human row is a match");
            let added = self.world.game_match(m).values_fq.get(round.half as usize).copied().unwrap_or(0);
            if added <= round.minute {
                let mut engine = round.engines.remove(&m).expect("I.V() left the engine of a human club's match");
                self.new_play(m).play_minute(&mut engine, round.minute, round.half);
                round.engines.insert(m, engine);
            }
        }
        self.show_minute_events(round);
    }

    /// Every row shows the events it has reached. A question stops it; answered, the events
    /// left go on in the same order, the ones shown being done.
    fn show_minute_events(&mut self, round: &mut LiveRound) {
        for i in 0..round.rows.len() {
            let Some(m) = round.rows[i].game_match else { continue };
            let mut e = 0;
            while e < self.world.game_match(m).events.len() {
                let event = &self.world.game_match(m).events[e];
                if !event.done && event.half == round.half && event.minute <= round.minute {
                    self.show_event(round, i, e);
                    if round.question.is_some() {
                        return;
                    }
                }
                e += 1;
            }
        }
    }

    /// `dV.a(v, I, A, int)`: an event on screen. A penalty of a human club's match is played
    /// here (`a.gh`, `a.gb`); a red card or an injury of the human's club opens the
    /// substitutions window.
    fn show_event(&mut self, round: &mut LiveRound, row: usize, index: usize) {
        let m = round.rows[row].game_match.expect("an event row is a match");
        let (h, a) = self.sides(m);
        let event = &mut self.world.game_match_mut(m).events[index];
        if event.kind == event_kind::ASSIST {
            event.done = true;
        }
        if event.done {
            return;
        }
        event.done = true;
        let (kind, detail, club) = (event.kind, event.detail, event.club);
        let side = if club == Some(h) {
            1
        } else if club == Some(a) {
            2
        } else {
            0
        };
        if side == 0 {
            return;
        }
        let club = club.expect("an event of a side has its club");
        let human_club = self.world.club(club).human;
        if kind == event_kind::GOAL {
            if detail == PENALTY && round.rows[row].human {
                if human_club && self.ask(|d, w| d.asks_on_screen(w, club)) {
                    let taker = self.world.game_match(m).events[index].player;
                    round.question = Some(RoundQuestion::PenaltyTaker { game_match: m, club, row, event: index, side, taker });
                    return;
                }
                if human_club && let Some(taker) = self.ask(|d, w| d.penalty_taker(w, m, club)) {
                    self.world.game_match_mut(m).events[index].player = Some(taker);
                }
                self.penalty(round, row, index, side);
                self.world.game_match_mut(m).events[index].flag_dg = true;
            } else {
                round.rows[row].goals[side - 1] += 1;
            }
        } else if kind != event_kind::SECOND_YELLOW && kind != event_kind::RED {
            if kind == event_kind::INJURY && human_club {
                self.substitutions_window(round, row, false);
            }
        } else if human_club {
            self.substitutions_window(round, row, false);
        }
    }

    /// `a.gb`: the penalty of a human club's match, played on the screen. The taker's and the
    /// keeper's traits move the odds from 70 in 100; the draws of the commentary come first.
    fn penalty(&mut self, round: &mut LiveRound, row: usize, index: usize, side: usize) {
        let m = round.rows[row].game_match.expect("a penalty row is a match");
        let other = if side == 1 { 2 } else { 1 };
        // I.aT(int): the keeper on the pitch (place 1) of the other side
        let played = if other == 1 { &self.world.game_match(m).home_played } else { &self.world.game_match(m).away_played };
        let keeper = played.iter().copied().find(|&p| self.world.player(p).slot == 1);
        let taker = self.world.game_match(m).events[index].player.expect("a penalty has its taker");
        // gb.py(), gb.rJ(): what the commentator says
        let preparation = self.runtime.rng.fresh_int(6);
        let strike = self.runtime.rng.fresh_int(5);
        // gb.nO()
        let t = self.world.player(taker);
        let mut odds = 70;
        if t.trait1 == 9 || t.trait2 == 9 || t.world_class {
            odds += 10;
        }
        if t.star {
            odds += 5;
        }
        if let Some(k) = keeper {
            let k = self.world.player(k);
            if k.trait1 == 1 || k.trait2 == 1 {
                odds -= 10;
            }
            if k.world_class {
                odds -= 10;
            }
            if k.star {
                odds -= 5;
            }
        }
        let scored = self.runtime.rng.fresh_int(100) + 1 <= odds;
        let i = side - 1;
        let club = self.world.game_match(m).events[index].club.expect("a penalty has its club");
        let mut kick = PenaltyKick { game_match: m, club, taker, keeper, scored, preparation, strike, outcome: 0 };
        if scored {
            kick.outcome = self.runtime.rng.fresh_int(7);
            round.rows[row].goals[i] += 1;
            if let Some(engine) = round.engines.get_mut(&m) {
                engine.add_goal(i);
            }
            let g = self.world.game_match_mut(m);
            if side == 1 {
                g.home_goals += 1;
            } else {
                g.away_goals += 1;
            }
            g.shots[i] += 1;
            g.shots_on_target[i] += 1;
            self.runtime.stats(taker).add_goal();
        } else {
            self.world.game_match_mut(m).shots[i] += 1;
            self.runtime.stats(taker).count_pi += 1;
            let how = self.runtime.rng.fresh_int(7);
            kick.outcome = how;
            let g = self.world.game_match_mut(m);
            if how != 2 && how != 6 {
                g.shots_on_target[i] += 1;
            } else {
                g.values_ga[i] += 1;
            }
            g.events[index].kind = event_kind::MISSED_PENALTY;
            if how == 0 || how == 3 || how == 5 {
                g.events[index].other_player = keeper;
                // Not in the original: it saves only with a keeper on the pitch and stops on a
                // side without one (a human who left his keeper off after a red card, or an
                // online player away when the window opened). Here the save counts for nobody.
                if let Some(k) = keeper {
                    self.runtime.stats(k).count_pl += 1;
                }
            }
        }
        round.kicks.push(kick);
    }

    /// `a.cD` opened and closed: the AI side gets its first or second kit (`cD.oS()`), the human
    /// makes his changes, and closing keeps the tactics of its combos (`cD.pc()`), which show
    /// the club's own.
    fn substitutions_window(&mut self, round: &mut LiveRound, row: usize, half_time: bool) {
        let m = round.rows[row].game_match.expect("a substitutions row is a match");
        let (h, a) = self.sides(m);
        if !self.world.club(h).human {
            self.world.club_mut(h).kit = 0;
        }
        if !self.world.club(a).human {
            self.world.club_mut(a).kit = 1;
        }
        self.ask(|d, w| d.substitutions(w, m, half_time));
    }

    /// `dV.qc()`: the end of the group's matches: the scores the screen did not show are
    /// counted again (`qe()`), then the shoot-outs (`qd()`, `g(I)`), then the next group.
    fn round_over(&mut self, round: &mut LiveRound) {
        if round.over {
            return;
        }
        round.over = true;
        // qe(): only the home goals are compared
        for row in &round.rows {
            let Some(m) = row.game_match else { continue };
            if self.world.game_match(m).home_goals != row.goals[0] {
                let (h, a) = self.sides(m);
                let g = self.world.game_match_mut(m);
                let count = |club| g.events.iter().filter(|e| e.kind == event_kind::GOAL && e.club == Some(club)).count() as i32;
                let (home, away) = (count(h), count(a));
                g.home_goals = home;
                g.away_goals = away;
            }
        }
        // qd()
        let mut shootouts = Vec::new();
        for row in &round.rows {
            let Some(m) = row.game_match else { continue };
            if self.world.game_match(m).knockout && self.new_play(m).goes_to_penalties() {
                if !self.human_plays(m) {
                    if self.world.game.show_ai_penalties == 1 {
                        shootouts.push(m);
                    }
                } else {
                    shootouts.push(m);
                }
            }
        }
        round.shootouts_left = shootouts;
        self.play_shootouts(round);
    }

    /// `qd()` going through the group's shoot-outs: a human side whose screen asks for the
    /// order (`a.C`) stops it until answered. Then the next group.
    fn play_shootouts(&mut self, round: &mut LiveRound) {
        while let Some(&m) = round.shootouts_left.first() {
            let (h, a) = self.sides(m);
            for (side, club) in [(0, h), (1, a)] {
                if self.world.club(club).human && !round.orders.iter().any(|(c, _)| *c == club) && self.ask(|d, w| d.asks_on_screen(w, club)) {
                    let g = self.world.game_match(m);
                    let mut listed = if side == 0 { g.home_played.clone() } else { g.away_played.clone() };
                    // b.f sorts the dialog's list with b.g: higher position first, then the
                    // weaker first
                    let world = &*self.world;
                    listed.sort_by(|&x, &y| {
                        let (px, py) = (world.player(x), world.player(y));
                        py.position.cmp(&px.position).then(px.strength.cmp(&py.strength))
                    });
                    round.question = Some(RoundQuestion::ShootoutOrder { game_match: m, club, listed });
                    return;
                }
            }
            round.shootouts_left.remove(0);
            let orders = std::mem::take(&mut round.orders);
            let shootout = self.shootout(m, orders);
            round.shootouts.push(shootout);
        }
        self.next_group(round);
    }

    /// `dV.g(I)` and `a.bg`: a shoot-out on the screen. Each kick goes in 70 times in 100; five
    /// each, then sudden death.
    fn shootout(&mut self, m: MatchId, mut orders: Vec<(ClubId, Vec<PlayerId>)>) -> Shootout {
        let (h, a) = self.sides(m);
        let mut lists = [self.world.game_match(m).home_played.clone(), self.world.game_match(m).away_played.clone()];
        for (i, club) in [h, a].into_iter().enumerate() {
            if let Some(at) = orders.iter().position(|(c, _)| *c == club) {
                lists[i] = orders.swap_remove(at).1;
            } else if self.world.club(club).human {
                let listed = lists[i].clone();
                lists[i] = self.ask(|d, w| d.shootout_order(w, m, club, listed));
            } else {
                let world = &*self.world;
                brasfoot_model::java_sort::sort_by(&mut lists[i], |&x, &y| shootout_rule(world, x, y));
            }
        }
        let mut next = [0usize; 2];
        let mut score = [0i32; 2];
        let mut kicks = [0i32; 3];
        let mut side = 1;
        let mut kicks_shown = Vec::new();
        let winner = loop {
            // bg.nL(): the next kicker, from the top again after the last
            let i = side - 1;
            if next[i] >= lists[i].len() {
                next[i] = 0;
            }
            // bg.nM()
            let scored = self.runtime.rng.fresh_int(100) < 70;
            kicks_shown.push(ShootoutKick { side: i, player: lists[i].get(next[i]).copied(), scored });
            next[i] += 1;
            if scored {
                score[i] += 1;
            }
            kicks[side] += 1;
            if let Some(w) = shootout_winner(side, scored, score, kicks) {
                break w;
            }
            side = if side == 1 { 2 } else { 1 };
        };
        let g = self.world.game_match_mut(m);
        g.winner = Some(if winner == 1 { h } else { a });
        g.penalty_shootout = score.to_vec();
        Shootout { game_match: m, kicks: kicks_shown, score, winner: winner - 1 }
    }

    /// `I.he()` keeping the engines `I.V()` leaves for the human clubs' matches.
    fn play_today_with_engines(&mut self) -> HashMap<MatchId, MatchEngine> {
        let mut engines = HashMap::new();
        self.play_today_each(|sim, m, engine| {
            if sim.human_plays(m) {
                engines.insert(m, engine);
            }
        });
        engines
    }
}

/// `bg.cP(int)`: after a kick, the side that can no longer be caught (1 home, 2 away).
fn shootout_winner(side: usize, scored: bool, score: [i32; 2], kicks: [i32; 3]) -> Option<usize> {
    if side == 1 && kicks[1] <= 5 {
        if scored && score[0] > 5 - kicks[2] + score[1] {
            return Some(1);
        }
        if 5 - kicks[1] + score[0] < score[1] {
            return Some(2);
        }
    } else if side == 2 && kicks[2] <= 5 {
        if scored && 5 - kicks[1] + score[0] < score[1] {
            return Some(2);
        }
        if score[0] > 5 - kicks[2] + score[1] {
            return Some(1);
        }
    } else if side == 2 && kicks[2] > 5 {
        if score[0] > score[1] {
            return Some(1);
        }
        if score[0] < score[1] {
            return Some(2);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use brasfoot_engine::hooks::NoSystems;
    use brasfoot_model::rng::RandomSource;
    use brasfoot_model::runtime::Runtime;
    use brasfoot_model::saved::{Club, Match, MatchEvent, Player};

    use super::*;
    use crate::human::HumanDecisions;

    /// A screen that asks for every human club.
    struct Screen;

    impl HumanDecisions for Screen {
        fn asks_on_screen(&mut self, world: &World, club: ClubId) -> bool {
            world.club(club).human
        }
    }

    /// A human home side and an AI away side, eleven each (the first a keeper), in a match.
    fn test_world() -> (World, Runtime, MatchId) {
        let mut world = World::default();
        let runtime = Runtime::new(RandomSource::deterministic(7));
        world.clubs.push(Club { id: 0, name: "Casa FC".into(), human: true, ..Default::default() });
        world.clubs.push(Club { id: 1, name: "Fora EC".into(), ..Default::default() });
        let mut played = [Vec::new(), Vec::new()];
        for side in 0..2 {
            for i in 0..11 {
                let p = PlayerId(world.players.len() as u32);
                let position = if i == 0 { 0 } else { 1 + i as i32 % 4 };
                world.players.push(Player { name: format!("Jogador {side}-{i}"), club: Some(ClubId(side)), position, strength: 20 + i as i32, slot: if i == 0 { 1 } else { 2 + i as i32 }, ..Default::default() });
                played[side as usize].push(p);
            }
        }
        let [home_played, away_played] = played;
        world.matches.push(Match {
            home: Some(ClubId(0)),
            away: Some(ClubId(1)),
            knockout: true,
            home_played,
            away_played,
            shots: vec![0, 0],
            shots_on_target: vec![0, 0],
            values_ga: vec![0, 0],
            ..Default::default()
        });
        (world, runtime, MatchId(0))
    }

    fn round_of(m: MatchId) -> LiveRound {
        LiveRound {
            groups: Vec::new(),
            rows: vec![LiveRow { game_match: Some(m), competition: None, human: true, goals: [0, 0] }],
            minute: 30,
            half: 1,
            over: false,
            engines: HashMap::new(),
            on: true,
            kicks: Vec::new(),
            shootouts: Vec::new(),
            question: None,
            shootouts_left: Vec::new(),
            orders: Vec::new(),
        }
    }

    #[test]
    fn a_human_penalty_waits_for_the_taker_the_screen_picks() {
        let (mut world, mut runtime, m) = test_world();
        let engine_taker = world.game_match(m).home_played[10];
        let chosen = world.game_match(m).home_played[5];
        world.game_match_mut(m).events.push(MatchEvent { minute: 20, half: 1, player: Some(engine_taker), club: Some(ClubId(0)), detail: PENALTY, kind: event_kind::GOAL, ..Default::default() });
        let mut round = round_of(m);
        let mut hooks = NoSystems::default();
        let mut screen = Screen;
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: Some(&mut screen) };

        sim.show_minute_events(&mut round);
        assert!(matches!(round.question(), Some(RoundQuestion::PenaltyTaker { taker, .. }) if *taker == Some(engine_taker)));
        assert!(round.kicks().is_empty(), "the kick waits for the answer");

        sim.answer_penalty_taker(&mut round, Some(chosen));
        assert!(round.question().is_none());
        assert_eq!(round.kicks().len(), 1);
        let kick = &round.kicks()[0];
        assert_eq!(kick.taker, chosen);
        assert_eq!(kick.club, ClubId(0));
        let g = world.game_match(m);
        assert_eq!(g.events[0].player, Some(chosen));
        assert!(g.events[0].flag_dg);
        assert_eq!(g.home_goals, i32::from(kick.scored));
        assert_eq!(g.events[0].kind == event_kind::MISSED_PENALTY, !kick.scored);
    }

    #[test]
    fn without_a_screen_the_penalty_is_taken_at_once() {
        let (mut world, mut runtime, m) = test_world();
        let taker = world.game_match(m).home_played[10];
        world.game_match_mut(m).events.push(MatchEvent { minute: 20, half: 1, player: Some(taker), club: Some(ClubId(0)), detail: PENALTY, kind: event_kind::GOAL, ..Default::default() });
        let mut round = round_of(m);
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };

        sim.show_minute_events(&mut round);
        assert!(round.question().is_none());
        assert_eq!(round.kicks().len(), 1);
        assert_eq!(round.kicks()[0].taker, taker);
    }

    #[test]
    fn a_shootout_kicks_in_the_order_the_screen_gave_and_is_kept_kick_by_kick() {
        let (mut world, mut runtime, m) = test_world();
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };
        let listed = sim.world.game_match(m).home_played.clone();
        let mut order = listed.clone();
        order.reverse();
        let first = order[0];
        let shootout = sim.shootout(m, vec![(ClubId(0), order)]);
        assert_eq!(shootout.kicks[0].side, 0);
        assert_eq!(shootout.kicks[0].player, Some(first));
        let mut score = [0, 0];
        for k in &shootout.kicks {
            score[k.side] += i32::from(k.scored);
        }
        assert_eq!(score, shootout.score);
        assert_ne!(score[0], score[1]);
        let g = world.game_match(m);
        assert_eq!(g.penalty_shootout, shootout.score.to_vec());
        assert_eq!(g.winner, Some(ClubId(shootout.winner as u32)));
    }

    #[test]
    fn the_shootouts_wait_for_the_human_order() {
        let (mut world, mut runtime, m) = test_world();
        let mut round = round_of(m);
        round.shootouts_left = vec![m];
        let mut hooks = NoSystems::default();
        let mut screen = Screen;
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: Some(&mut screen) };

        sim.play_shootouts(&mut round);
        let Some(RoundQuestion::ShootoutOrder { club, listed, .. }) = round.question().cloned() else { panic!("no question") };
        assert_eq!(club, ClubId(0));
        // b.g: the higher position first, then the weaker
        let positions: Vec<i32> = listed.iter().map(|&p| world.player(p).position).collect();
        assert!(positions.windows(2).all(|w| w[0] >= w[1]));
        assert!(round.shootouts().is_empty());
        assert_eq!(round.shootouts_left, vec![m]);
    }
}
