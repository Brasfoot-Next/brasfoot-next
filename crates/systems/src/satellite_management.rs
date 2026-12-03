// Not in the mod: the management of a human club's satellites, on top of `bfmod.Satelites`
// (see `satellites.rs`). An owned satellite gets a board (its coach, a wage cap and a transfer
// budget), a brand (name, colours, a generated crest), season goals with a morale that rewards
// or punishes them, and automatic moves of players with the parent; a partner gets only the
// automatic moves that need no ownership.

use brasfoot_model::ids::{ClubId, CoachId, PlayerId, StageId};
use brasfoot_model::mods::{CrestDesign, LoanRole, SatelliteEvent, SatelliteGoal, SatelliteManagement, SatellitePolicy, SatelliteReview, SatelliteRules, SatelliteTracking};
use brasfoot_model::world::World;

use crate::Mod;
use crate::awards::season::player_key;
use crate::config::Switch;
use crate::economy::{clubs_by_id, is_human, year};
use crate::loans::loan_of;
use crate::market::{value, worst_starter};

const MI: i64 = 1_000_000;
/// Morale moved by each goal met or missed.
const MORALE_STEP: i32 = 10;
/// A morale of 100 or 0 moves the satellite's matches by this much.
const MORALE_MATCH_EFFECT: f64 = 0.02;
/// Seasons in a row with most goals missed before the coach goes.
const FAILURES_BEFORE_SACKING: i32 = 2;
/// Reviews kept per satellite.
const MAX_REVIEWS: usize = 20;
/// The parent's squad above this sends its spare players down.
const PARENT_SQUAD_LIMIT: usize = 30;
/// Months without a game before a loanee comes back.
const IDLE_MONTHS: i32 = 2;
/// The age up to which a player counts as young for the goals and the rules.
const YOUNG_AGE: i32 = 21;
/// Games that reveal a young player.
const REVEAL_GAMES: i32 = 10;
const NAME_MAX: usize = 30;

/// Why a management action was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum ManagementError {
    /// Only an owned satellite of the human's club.
    NotOwned,
    /// A third of the league is played: this season's goals stay.
    GoalsLocked,
    InvalidGoals,
    CoachUnavailable,
    NoSuccessor,
    NameEmpty,
    NameTooLong,
    NameTaken,
    InvalidColour,
}

/// A goal as the season goes: a goal of places reads `value` as the place now, of money as
/// the profit so far, of young players as their number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoalProgress {
    pub goal: SatelliteGoal,
    pub value: i64,
    pub on_track: bool,
}

/// The club's league this season: its stage, place, size, games played and games in all.
#[derive(Clone, Copy, Debug)]
pub struct Standing {
    pub stage: StageId,
    pub division: i32,
    pub position: i32,
    pub clubs: i32,
    pub games: i32,
    pub total: i32,
}

/// The national league table the club plays in.
pub fn standing(world: &World, club: ClubId) -> Option<Standing> {
    let id = world.club(club).country;
    let country = world.game.league_countries.iter().copied().find(|&c| world.country(c).country == id)?;
    for (d, &league) in world.country(country).divisions.iter().enumerate() {
        let Some(stage) = world.competition(league).league else { continue };
        let s = world.stage(stage);
        let Some(i) = s.clubs.iter().position(|&c| c == club) else { continue };
        let clubs = s.clubs.len() as i32;
        let games = world.club(club).stage_records.iter().find(|r| r.stage == Some(stage)).map_or(0, |r| r.games);
        let total = (clubs - 1).max(0) * if s.double_round { 2 } else { 1 };
        return Some(Standing { stage, division: d as i32 + 1, position: i as i32 + 1, clubs, games, total });
    }
    None
}

/// The average strength of the 16 best players (`Tecnicos.forcaDoElenco`).
fn squad_strength(world: &World, club: ClubId) -> f64 {
    let mut strengths: Vec<i32> = world.club(club).squad.iter().map(|&p| world.player(p).strength).collect();
    strengths.sort_by(|a, b| b.cmp(a));
    let n = strengths.len().min(16);
    if n == 0 { 0.0 } else { strengths[..n].iter().map(|&x| x as f64).sum::<f64>() / n as f64 }
}

/// The place the squad's strength gives in its table.
fn expected_place(world: &World, club: ClubId, stage: StageId) -> i32 {
    let mine = squad_strength(world, club);
    1 + world.stage(stage).clubs.iter().filter(|&&c| c != club && squad_strength(world, c) > mine).count() as i32
}

/// A player's games in a season, for every club.
fn games_in(world: &World, p: PlayerId, season: i32) -> i32 {
    world.player(p).season_stats.iter().filter(|s| s.season == season).map(|s| s.games).sum()
}

/// Players of 21 or less with ten games or more this season, on the club's books now.
fn revealed_young(world: &World, club: ClubId) -> i32 {
    let season = world.season();
    world.club(club).squad.iter().filter(|&&p| world.player(p).age <= YOUNG_AGE && games_in(world, p, season) >= REVEAL_GAMES).count() as i32
}

/// The satellite's morale as a factor of its matches: 0.98 to 1.02.
pub fn morale_factor(world: &World, club: ClubId) -> f64 {
    let id = world.club(club).id;
    match world.mods.satellites.as_ref().and_then(|s| s.management(id)) {
        Some(m) => 1.0 + (m.morale - 50).clamp(-50, 50) as f64 / 50.0 * MORALE_MATCH_EFFECT,
        None => 1.0,
    }
}

/// The highest wage an owned satellite's board lets it pay a signing.
pub fn wage_cap(world: &World, club: ClubId) -> Option<i64> {
    let id = world.club(club).id;
    world.mods.satellites.as_ref().and_then(|s| s.management(id)).and_then(|m| m.board.wage_cap)
}

/// What is left of an owned satellite's transfer budget this season.
pub fn budget_left(world: &World, club: ClubId) -> Option<i64> {
    let id = world.club(club).id;
    let m = world.mods.satellites.as_ref().and_then(|s| s.management(id))?;
    m.board.transfer_budget.map(|b| (b - m.board.spent).max(0))
}

fn valid_colour(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

impl Mod<'_> {
    /// The human club's link to this satellite, owned or not.
    fn human_link(&mut self, satellite: ClubId) -> Option<brasfoot_model::mods::SatelliteLink> {
        let link = self.satellite_link(satellite)?;
        let parent = clubs_by_id(self.world).get(&link.parent).copied()?;
        is_human(self.world, parent).then_some(link)
    }

    fn owned_by_human(&mut self, satellite: ClubId) -> Result<ClubId, ManagementError> {
        match self.human_link(satellite) {
            Some(l) if l.owned => self.parent_of(satellite).ok_or(ManagementError::NotOwned),
            _ => Err(ManagementError::NotOwned),
        }
    }

    /// The management of a satellite of the human's club, made on first use.
    fn management_mut(&mut self, satellite: ClubId) -> &mut SatelliteManagement {
        let id = self.world.club(satellite).id;
        let state = self.satellites();
        let i = match state.managed.iter().position(|m| m.satellite == id) {
            Some(i) => i,
            None => {
                state.managed.push(SatelliteManagement { satellite: id, ..Default::default() });
                state.managed.len() - 1
            }
        };
        &mut state.managed[i]
    }

    /// The management as the screens show it.
    pub fn satellite_management(&mut self, satellite: ClubId) -> SatelliteManagement {
        self.management_mut(satellite).clone()
    }

    /// The goals a satellite starts a season with: promotion when its squad is among the three
    /// best of a lower division, else a place one below the one its squad gives; young players
    /// by policy; a profit for a club run for it.
    pub fn suggested_goals(&mut self, satellite: ClubId) -> Vec<SatelliteGoal> {
        let policy = self.satellite_link(satellite).map_or(SatellitePolicy::YoungPlayers, |l| l.policy);
        let mut goals = Vec::new();
        if let Some(st) = standing(self.world, satellite) {
            let expected = expected_place(self.world, satellite, st.stage);
            if st.division > 1 && expected <= 3 {
                goals.push(SatelliteGoal::Promotion);
            } else {
                goals.push(SatelliteGoal::TopFinish { place: (expected + 1).min(st.clubs).max(1) });
            }
        }
        goals.push(SatelliteGoal::RevealYoung { count: if policy == SatellitePolicy::YoungPlayers { 3 } else { 1 } });
        if policy == SatellitePolicy::Profit {
            goals.push(SatelliteGoal::Profit);
        }
        goals
    }

    /// The goals can change until a third of the league is played.
    pub fn goals_editable(&mut self, satellite: ClubId) -> bool {
        let t = self.management_mut(satellite).tracking;
        t.league_total == 0 || t.league_games * 3 < t.league_total
    }

    pub fn set_satellite_goals(&mut self, satellite: ClubId, goals: Vec<SatelliteGoal>) -> Result<(), ManagementError> {
        self.owned_by_human(satellite)?;
        if !self.goals_editable(satellite) {
            return Err(ManagementError::GoalsLocked);
        }
        let st = standing(self.world, satellite);
        let clubs = st.map_or(20, |s| s.clubs);
        let division = st.map_or(1, |s| s.division);
        let kind = |g: &SatelliteGoal| std::mem::discriminant(g);
        for (i, g) in goals.iter().enumerate() {
            let fits = match *g {
                SatelliteGoal::Promotion => division > 1,
                SatelliteGoal::TopFinish { place } => (1..=clubs).contains(&place),
                SatelliteGoal::RevealYoung { count } => (1..=10).contains(&count),
                SatelliteGoal::Profit => true,
            };
            if !fits || goals[..i].iter().any(|o| kind(o) == kind(g)) {
                return Err(ManagementError::InvalidGoals);
            }
        }
        self.management_mut(satellite).goals = goals;
        Ok(())
    }

    /// Each goal of the season as it goes.
    pub fn goal_progress(&mut self, satellite: ClubId) -> Vec<GoalProgress> {
        let m = self.management_mut(satellite).clone();
        let t = m.tracking;
        m.goals
            .iter()
            .map(|&goal| {
                let (value, on_track) = match goal {
                    // the places that go up are not known before the turn: the podium stands in
                    SatelliteGoal::Promotion => (t.position as i64, t.position >= 1 && t.position <= 3),
                    SatelliteGoal::TopFinish { place } => (t.position as i64, t.position >= 1 && t.position <= place),
                    SatelliteGoal::RevealYoung { count } => (t.young as i64, t.young >= count),
                    SatelliteGoal::Profit => {
                        let profit = t.cash - t.start_cash - t.injected;
                        (profit, profit > 0)
                    }
                };
                GoalProgress { goal, value, on_track }
            })
            .collect()
    }

    pub fn set_satellite_rules(&mut self, satellite: ClubId, mut rules: SatelliteRules) {
        let Some(link) = self.human_link(satellite) else { return };
        if !link.owned {
            rules.standout_up = false;
        }
        self.management_mut(satellite).rules = rules;
    }

    pub fn set_satellite_board(&mut self, satellite: ClubId, wage_cap: Option<i64>, transfer_budget: Option<i64>) -> Result<(), ManagementError> {
        self.owned_by_human(satellite)?;
        let board = &mut self.management_mut(satellite).board;
        board.wage_cap = wage_cap.map(|w| w.max(0));
        board.transfer_budget = transfer_budget.map(|b| b.max(0));
        Ok(())
    }

    /// The coaches without a club or a national team, best reputation first.
    pub fn free_coaches(&self) -> Vec<CoachId> {
        let w = &*self.world;
        let mut out: Vec<CoachId> = w
            .game
            .coaches
            .iter()
            .copied()
            .filter(|&c| {
                let coach = w.coach(c);
                coach.club_id.is_none() && coach.national_team.is_none() && !coach.human
            })
            .collect();
        out.sort_by(|&a, &b| w.coach(b).reputation.cmp(&w.coach(a).reputation).then(w.coach(b).titles.cmp(&w.coach(a).titles)).then(w.coach(a).name.cmp(&w.coach(b).name)));
        out
    }

    /// The coach's moves restart a club's books in the game (`al.E`): a satellite keeps them.
    fn keeping_books<R>(&mut self, club: ClubId, f: impl FnOnce(&mut brasfoot_simulation::Sim) -> R) -> R {
        let (cash, finances) = (self.world.club(club).cash, self.world.club(club).finances.clone());
        let out = f(&mut brasfoot_simulation::Sim { world: self.world, runtime: self.runtime, hooks: &mut brasfoot_engine::hooks::NoSystems::default(), human: None });
        let c = self.world.club_mut(club);
        c.cash = cash;
        c.finances = finances;
        out
    }

    pub fn hire_satellite_coach(&mut self, satellite: ClubId, coach: CoachId) -> Result<(), ManagementError> {
        let parent = self.owned_by_human(satellite)?;
        let c = self.world.coach(coach);
        if c.club_id.is_some() || c.national_team.is_some() || c.human {
            return Err(ManagementError::CoachUnavailable);
        }
        self.keeping_books(satellite, |sim| sim.appoint_coach(satellite, coach));
        let name = self.world.coach(coach).name.clone();
        self.management_mut(satellite).failed_seasons = 0;
        self.note(Some(parent), Some(satellite), SatelliteEvent::CoachHired { coach: name });
        Ok(())
    }

    /// The coach goes; the game picks his successor as it does after a sacking.
    pub fn sack_satellite_coach(&mut self, satellite: ClubId) -> Result<(), ManagementError> {
        let parent = self.owned_by_human(satellite)?;
        self.sack(parent, satellite)
    }

    fn sack(&mut self, parent: ClubId, satellite: ClubId) -> Result<(), ManagementError> {
        let Some(old) = self.world.club(satellite).coach else { return Err(ManagementError::NoSuccessor) };
        let name = self.world.coach(old).name.clone();
        let new = self.keeping_books(satellite, |sim| sim.replace_coach(satellite));
        if new.is_none_or(|n| n == old) {
            return Err(ManagementError::NoSuccessor);
        }
        self.management_mut(satellite).failed_seasons = 0;
        self.note(Some(parent), Some(satellite), SatelliteEvent::CoachSacked { coach: name });
        Ok(())
    }

    /// A new name, colours and crest. The networks' history follows the new name.
    pub fn rebrand_satellite(&mut self, satellite: ClubId, name: &str, colour1: &str, colour2: &str, crest: Option<CrestDesign>) -> Result<(), ManagementError> {
        let parent = self.owned_by_human(satellite)?;
        let name = name.trim();
        if name.is_empty() {
            return Err(ManagementError::NameEmpty);
        }
        if name.chars().count() > NAME_MAX {
            return Err(ManagementError::NameTooLong);
        }
        let old = self.world.club(satellite).name.clone();
        if name != old && self.world.clubs.iter().any(|c| c.name.eq_ignore_ascii_case(name)) {
            return Err(ManagementError::NameTaken);
        }
        if !valid_colour(colour1) || !valid_colour(colour2) {
            return Err(ManagementError::InvalidColour);
        }
        if let Some(d) = &crest
            && (d.colours.iter().any(|c| !valid_colour(c)) || d.text.chars().count() > 4)
        {
            return Err(ManagementError::InvalidColour);
        }
        let c = self.world.club_mut(satellite);
        c.name = name.to_owned();
        c.color1 = colour1.to_lowercase();
        c.color2 = colour2.to_lowercase();
        let m = self.management_mut(satellite);
        m.crest = None;
        m.crest_design = crest;
        if name != old {
            for note in &mut self.satellites().history {
                if note.satellite.as_deref() == Some(old.as_str()) {
                    note.satellite = Some(name.to_owned());
                }
            }
            self.note(Some(parent), Some(satellite), SatelliteEvent::Rebrand { from: old });
        }
        Ok(())
    }

    /// The parent's signing at its satellite, against the board's budget.
    pub(crate) fn satellite_signed(&mut self, satellite: ClubId, fee: i64) {
        if self.human_link(satellite).is_some_and(|l| l.owned) {
            self.management_mut(satellite).board.spent += fee.max(0);
        }
    }

    pub(crate) fn track_injection(&mut self, satellite: ClubId, amount: i64) {
        if self.human_link(satellite).is_some() {
            self.management_mut(satellite).tracking.injected += amount;
        }
    }

    /// Every tick: the human networks' satellites read their season, start a new one when the
    /// goals are of an old season, and run the monthly rule.
    pub(crate) fn satellite_management_tick(&mut self) {
        let season = self.world.season();
        let clubs = clubs_by_id(self.world);
        let links = self.satellites().links.clone();
        let mut alive = Vec::new();
        for link in links {
            let (Some(&satellite), Some(&parent)) = (clubs.get(&link.satellite), clubs.get(&link.parent)) else { continue };
            if !is_human(self.world, parent) {
                continue;
            }
            alive.push(link.satellite);
            if self.management_mut(satellite).goals_season != season {
                self.start_satellite_season(satellite, link.owned);
            }
            self.read_season(satellite);
            let month = self.runtime.clock.fields(self.world.today_millis()).month + 1;
            if month > 0 && self.management_mut(satellite).month != month {
                self.management_mut(satellite).month = month;
                self.idle_loanees(parent, satellite);
            }
        }
        self.satellites().managed.retain(|m| alive.contains(&m.satellite));
    }

    fn start_satellite_season(&mut self, satellite: ClubId, owned: bool) {
        let goals = if owned { self.suggested_goals(satellite) } else { Vec::new() };
        let season = self.world.season();
        let cash = self.fortune(satellite);
        let division = standing(self.world, satellite).map_or(self.world.club(satellite).division, |s| s.division);
        let m = self.management_mut(satellite);
        m.goals = goals;
        m.goals_season = season;
        m.tracking = SatelliteTracking { division, start_cash: cash, cash, ..Default::default() };
        m.board.spent = 0;
    }

    fn read_season(&mut self, satellite: ClubId) {
        let st = standing(self.world, satellite);
        let young = revealed_young(self.world, satellite);
        let cash = self.fortune(satellite);
        let t = &mut self.management_mut(satellite).tracking;
        if let Some(st) = st {
            t.position = st.position;
            t.clubs = st.clubs;
            t.league_games = st.games;
            t.league_total = st.total;
        }
        t.young = young;
        t.cash = cash;
    }

    /// Monthly: a loanee of the parent with no game in two months of the satellite's matches
    /// comes back, with no fine.
    fn idle_loanees(&mut self, parent: ClubId, satellite: ClubId) {
        let season = self.world.season();
        let club_games = crate::performance::played_matches(self.world, satellite).len() as i32;
        let loanees: Vec<PlayerId> =
            self.world.game.loans.iter().filter(|l| l.owner == Some(parent)).filter_map(|l| l.player).filter(|&p| self.world.player(p).club == Some(satellite)).collect();
        let rule = self.management_mut(satellite).rules.unused_loan_back;
        let mut idle = Vec::new();
        let mut back = Vec::new();
        let before = self.management_mut(satellite).idle.clone();
        for p in loanees {
            let key = player_key(self.world, p);
            let games = games_in(self.world, p, season);
            let mut months = 0;
            if let Some((_, m, g, c)) = before.iter().find(|x| x.0 == key) {
                months = *m;
                if games == *g && club_games > *c {
                    months += 1;
                } else if games != *g {
                    months = 0;
                }
            }
            if rule && months >= IDLE_MONTHS {
                back.push(p);
            } else {
                idle.push((key, months, games, club_games));
            }
        }
        self.management_mut(satellite).idle = idle;
        for p in back {
            let _ = self.recall(p);
        }
    }

    /// At the season's turn, before the satellites' own turn: each owned satellite's goals
    /// against the last readings of the season, its bonus, morale and coach; the standout rule.
    pub(crate) fn review_satellite_seasons(&mut self) {
        if self.world.mods.satellites.is_none() {
            return;
        }
        let clubs = clubs_by_id(self.world);
        let year = year(self.world) - 1;
        let finished = self.world.season() - 1;
        for link in self.satellites().links.clone() {
            let (Some(&satellite), Some(&parent)) = (clubs.get(&link.satellite), clubs.get(&link.parent)) else { continue };
            if !is_human(self.world, parent) || self.world.mods.satellites.as_ref().and_then(|s| s.management(link.satellite)).is_none() {
                continue;
            }
            let m = self.management_mut(satellite).clone();
            if m.rules.standout_up && link.owned {
                self.standout_up(parent, satellite, finished);
            }
            if !link.owned || m.goals.is_empty() || m.goals_season != finished {
                continue;
            }
            let t = m.tracking;
            let division_now = standing(self.world, satellite).map_or(self.world.club(satellite).division, |s| s.division);
            let goals: Vec<(SatelliteGoal, bool)> = m
                .goals
                .iter()
                .map(|&g| {
                    let met = match g {
                        SatelliteGoal::Promotion => t.division > 0 && division_now < t.division,
                        SatelliteGoal::TopFinish { place } => t.position >= 1 && t.position <= place,
                        SatelliteGoal::RevealYoung { count } => t.young >= count,
                        SatelliteGoal::Profit => t.cash - t.start_cash - t.injected > 0,
                    };
                    (g, met)
                })
                .collect();
            let met = goals.iter().filter(|g| g.1).count() as i32;
            let total = goals.len() as i32;
            let bonus = met as i64 * MI.max(2 * self.world.club_wages(satellite));
            self.credit(satellite, bonus, 9);
            let failed = met * 2 < total;
            let streak = {
                let mm = self.management_mut(satellite);
                mm.morale = (mm.morale + MORALE_STEP * met - MORALE_STEP * (total - met)).clamp(0, 100);
                mm.failed_seasons = if failed { mm.failed_seasons + 1 } else { 0 };
                mm.failed_seasons
            };
            let coach_sacked = streak >= FAILURES_BEFORE_SACKING && self.sack(parent, satellite).is_ok();
            self.note(Some(parent), Some(satellite), SatelliteEvent::GoalsReview { met, total, bonus });
            let reviews = &mut self.management_mut(satellite).reviews;
            reviews.push(SatelliteReview { year, goals, bonus, coach_sacked });
            while reviews.len() > MAX_REVIEWS {
                reviews.remove(0);
            }
        }
    }

    /// The satellite's own best young player of the season (23 or less, 15 games) joins the
    /// parent when he would start there.
    fn standout_up(&mut self, parent: ClubId, satellite: ClubId, season: i32) {
        let world = &*self.world;
        let mut best: Option<(PlayerId, i32)> = None;
        for &p in &world.club(satellite).squad {
            let x = world.player(p);
            if x.age > 23 || loan_of(world, p).is_some() || games_in(world, p, season) < 15 || !(0..5).contains(&x.position) {
                continue;
            }
            let v = value(world, p);
            if v < worst_starter(world, parent, x.position as usize) {
                continue;
            }
            if best.is_none_or(|b| v > b.1) {
                best = Some((p, v));
            }
        }
        if let Some((p, _)) = best {
            let _ = self.sign_from_satellite(p, satellite);
        }
    }

    /// When a window opens: the rules that send the parent's players down on loan.
    pub(crate) fn satellite_rules_window(&mut self) {
        if !self.sys.config.on(Switch::Satellites) || self.world.mods.satellites.is_none() {
            return;
        }
        let clubs = clubs_by_id(self.world);
        for m in self.satellites().managed.clone() {
            let Some(&satellite) = clubs.get(&m.satellite) else { continue };
            let Some(parent) = self.parent_of(satellite) else { continue };
            if !is_human(self.world, parent) || self.suspended(satellite) {
                continue;
            }
            if m.rules.idle_young_down {
                let picks = self.spare_players(parent, |world, p| world.player(p).age <= YOUNG_AGE);
                for p in picks.into_iter().take(2) {
                    let _ = self.lend_to_satellite(p, satellite, LoanRole::Starter);
                }
            }
            if m.rules.squad_excess_down {
                let over = self.world.club(parent).squad.len().saturating_sub(PARENT_SQUAD_LIMIT);
                let picks = self.spare_players(parent, |_, _| true);
                for p in picks.into_iter().take(over.min(3)) {
                    let _ = self.lend_to_satellite(p, satellite, LoanRole::Regular);
                }
            }
        }
    }

    /// The parent's players out of its last line-up and bench, its own (not on loan), keeping
    /// three goalkeepers, weakest first.
    fn spare_players(&mut self, parent: ClubId, pick: impl Fn(&World, PlayerId) -> bool) -> Vec<PlayerId> {
        let world = &*self.world;
        let c = world.club(parent);
        let keepers = c.squad.iter().filter(|&&p| world.player(p).position == 0).count();
        let mut out: Vec<PlayerId> = c
            .squad
            .iter()
            .copied()
            .filter(|p| !c.last_starters.contains(p) && !c.last_bench.contains(p))
            .filter(|&p| loan_of(world, p).is_none() && !world.player(p).on_loan)
            .filter(|&p| world.player(p).position != 0 || keepers > 3)
            .filter(|&p| pick(world, p))
            .collect();
        out.sort_by_key(|&p| value(world, p));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brasfoot_model::mods::SatelliteBoard;

    #[test]
    fn colours_are_hex_with_a_hash() {
        assert!(valid_colour("#a1B2c3"));
        assert!(!valid_colour("a1b2c3"));
        assert!(!valid_colour("#a1b2c"));
        assert!(!valid_colour("#a1b2cg"));
    }

    #[test]
    fn a_neutral_morale_leaves_the_matches_alone() {
        let m = SatelliteManagement::default();
        assert_eq!(m.morale, 50);
        assert_eq!(SatelliteBoard::default().transfer_budget, None);
    }
}
