//! Not in the mod (`BASE_REALISTA`): the realistic academy on top of `Base`.
//!
//! - Every club's juniors leave the academy the year they turn 20: promoted, or released.
//! - Each pre-season brings a class of 15- and 16-year-olds (the trials), more at better
//!   academies; a full academy lets its worst kids go to make room.
//! - Every club has an academy staff (coordinator, head scout, youth coach, loan manager, levels
//!   1 to 5) paid monthly; the human hires his own, the AI's follow the club's money, size and
//!   youth profile.
//! - The human's plan: rules that promote, release, lend and recruit on their own, as far as the
//!   coordinator's level allows; the cuts are ranks at the kid's position in the squad, compared
//!   by rating at the kid's ceiling.
//! - The AI clubs buy the best kids of smaller clubs and make offers for the human's.
//! - AI clubs are Developers, Buyers or Balanced, drawn by country and size and drifting with
//!   what they do.

use std::collections::{HashMap, HashSet};

use brasfoot_engine::hooks::NoSystems;
use brasfoot_engine::tactics::best_value;
use brasfoot_model::countries;
use brasfoot_model::ids::{ClubId, PlayerId};
use brasfoot_model::mods::{ClubYouth, YouthOffer, YouthPlanAction, YouthPlanEntry, YouthProfile, YouthRole, YouthStaffMember, YouthWatch};
use brasfoot_model::rng::java_round;
use brasfoot_model::world::World;
use brasfoot_simulation::Sim;

use crate::awards::season::player_key;
use crate::config::{ModConfig, Switch};
use crate::economy::{is_human, is_national_team};
use crate::market::NORMAL_RATIO;
use crate::staff::{FIRST_NAMES, MAX_LEVEL, SURNAMES, minimum_reputation, my_club};
use crate::{Mod, sorte};

/// The age a junior must leave the academy.
pub const AGE_LIMIT: i32 = 20;
/// The most juniors an academy holds.
pub const MAX_YOUTH: usize = 20;
/// The least development speed of a promoted kid who does not play: training with the squad.
pub const TRAINING_FLOOR: f64 = 0.5;
/// The academy staff's monthly salary by level, before the club's size.
const SALARY: [i64; 6] = [0, 6_000, 14_000, 28_000, 50_000, 85_000];
/// What firing a professional costs, in monthly salaries.
pub const FIRING_SALARIES: i64 = 3;
/// Days a head scout watches a kid before the report confirms his ceiling.
const WATCH_DAYS: i64 = 14;
/// The days an AI offer for a human's junior waits for an answer.
const OFFER_DAYS: i64 = 14;
const DAY: i64 = 86_400_000;
/// The head scout's error on a kid's ceiling (one standard deviation), by level.
const SCOUT_ERROR: [f64; 6] = [9.0, 7.0, 5.5, 4.0, 2.5, 1.5];
/// The countries whose clubs lean to developing their own players, and the rich ones that buy.
const DEVELOPER_COUNTRIES: [&str; 12] = ["POR", "HOL", "BRA", "ARG", "URU", "BEL", "CRO", "SER", "COL", "DIN", "NIG", "SEN"];
const BUYER_COUNTRIES: [&str; 5] = ["ARS", "EMI", "CAT", "CHN", "ING"];

/// The club's academy entry.
pub fn club_youth(world: &World, club: ClubId) -> Option<&ClubYouth> {
    world.mods.youth_plan.club(world.club(club).id)
}

/// The level of a role of the club's academy staff; 0 with nobody hired.
pub fn level(world: &World, club: ClubId, role: YouthRole) -> i32 {
    club_youth(world, club).map_or(0, |c| c.level(role))
}

/// The club's youth profile.
pub fn profile(world: &World, club: ClubId) -> YouthProfile {
    club_youth(world, club).map(|c| c.profile).unwrap_or_default()
}

/// The mean ceiling of a club's new kids: it grows with the club's size and its academy's level
/// (from about 52 at a small club to 66 at a giant with the best academy).
pub fn mean_ceiling(world: &World, club: ClubId, academy: i32) -> f64 {
    let reputation = world.club(club).reputation.clamp(0, 5) as f64;
    let bonus = match profile(world, club) {
        YouthProfile::Developer => 2.0,
        YouthProfile::Buyer => -2.0,
        YouthProfile::Balanced => 0.0,
    };
    50.0 + 1.6 * reputation + 1.2 * academy as f64 + bonus
}

/// The youth coach's speed-up of the juniors' development.
pub fn youth_coach_factor(world: &World, config: &ModConfig, club: ClubId) -> f64 {
    if !config.on(Switch::RealisticYouth) {
        return 1.0;
    }
    1.0 + 0.06 * level(world, club, YouthRole::YouthCoach) as f64
}

/// What the club's squad rates per point of strength (the median, the world's ratio at least):
/// a kid who grows up there trains up to the same.
pub fn club_ratio(world: &World, club: ClubId) -> f64 {
    let mut ratios: Vec<f64> = Vec::new();
    for &p in &world.club(club).squad {
        let x = world.player(p);
        if x.strength >= 40 {
            ratios.push(best_value(world, p) as f64 / x.strength as f64);
        }
    }
    if ratios.is_empty() {
        return NORMAL_RATIO;
    }
    ratios.sort_by(|a, b| a.total_cmp(b));
    ratios[ratios.len() / 2].max(NORMAL_RATIO)
}

/// The rating of the n-th best player (1 the best) of a position in the club's squad; 0 when
/// it has fewer.
pub fn rank_cut(world: &World, club: ClubId, position: i32, n: i32) -> i32 {
    let mut ratings: Vec<i32> = world.club(club).squad.iter().filter(|&&p| world.player(p).position == position).map(|&p| best_value(world, p)).collect();
    ratings.sort_by(|a, b| b.cmp(a));
    ratings.get((n.max(1) - 1) as usize).copied().unwrap_or(0)
}

/// What the academy knows of a kid: his hidden ceiling, the scouts' fixed error, whether he
/// turned professional and his development age.
#[derive(Clone, Copy, Debug)]
pub struct KidInfo {
    pub ceiling: i32,
    pub scout_error: f64,
    pub professional: bool,
    pub development_age: f64,
}

/// The academy's kids of some players, found in one pass over the academy.
#[derive(Default)]
pub struct Kids(HashMap<PlayerId, KidInfo>);

impl Kids {
    pub fn of(world: &World, players: impl IntoIterator<Item = PlayerId>) -> Kids {
        let wanted: HashMap<String, PlayerId> = players.into_iter().map(|p| (player_key(world, p), p)).collect();
        let mut out = HashMap::with_capacity(wanted.len());
        if let Some(kids) = &world.mods.academy {
            for k in kids {
                if let Some(&p) = wanted.get(&k.key) {
                    out.insert(p, KidInfo { ceiling: k.ceiling, scout_error: k.scout_error, professional: k.professional, development_age: k.development_age });
                }
            }
        }
        Kids(out)
    }

    pub fn get(&self, p: PlayerId) -> Option<KidInfo> {
        self.0.get(&p).copied()
    }
}

/// A head scout's report on this kid finished.
fn watched(world: &World, p: PlayerId) -> bool {
    let today = world.today_millis();
    world.mods.youth_plan.watching.iter().any(|w| w.player == p && today - w.since >= WATCH_DAYS * DAY)
}

/// A club as it judges kids: its squad's rating per strength, its head scout and the ratings of
/// the ranks of each position.
pub struct Viewer {
    pub club: ClubId,
    pub ratio: f64,
    pub scout: i32,
    human: bool,
    /// The rating of ranks 1 to 6 of each position (0 to 4).
    cuts: [[i32; 6]; 5],
}

impl Viewer {
    pub fn new(world: &World, club: ClubId) -> Viewer {
        let mut cuts = [[0; 6]; 5];
        for (position, row) in cuts.iter_mut().enumerate() {
            let mut ratings: Vec<i32> = world.club(club).squad.iter().filter(|&&p| world.player(p).position == position as i32).map(|&p| best_value(world, p)).collect();
            ratings.sort_by(|a, b| b.cmp(a));
            for (i, v) in row.iter_mut().enumerate() {
                *v = ratings.get(i).copied().unwrap_or(0);
            }
        }
        Viewer { club, ratio: club_ratio(world, club), scout: level(world, club, YouthRole::HeadScout), human: is_human(world, club), cuts }
    }

    /// The rating of the n-th best (1 to 6) of the position; 0 when the squad has fewer.
    pub fn cut(&self, position: i32, rank: i32) -> i32 {
        self.cuts[position.clamp(0, 4) as usize][(rank.clamp(1, 6) - 1) as usize]
    }

    /// The kid's ceiling (strength) as the head scout reads it: the club's own kids at half the
    /// error, a kid a scout watched exactly.
    pub fn ceiling(&self, world: &World, p: PlayerId, kid: Option<KidInfo>) -> Option<i32> {
        let k = kid?;
        if crate::scouts::watched(world, p) || (self.human && watched(world, p)) {
            return Some(k.ceiling);
        }
        let mut error = SCOUT_ERROR[self.scout.clamp(0, 5) as usize];
        if world.player(p).club == Some(self.club) {
            error *= 0.5;
        }
        Some(java_round(k.ceiling as f64 + k.scout_error * error).clamp(30, 99) as i32)
    }

    /// The kid's rating at his ceiling at this club.
    pub fn projected(&self, world: &World, p: PlayerId, kid: Option<KidInfo>) -> Option<i32> {
        Some(java_round(self.ceiling(world, p, kid)? as f64 * self.ratio) as i32)
    }

    /// How far below the cut the head scout's reading may be wrong, in rating.
    pub fn margin(&self) -> i32 {
        java_round(SCOUT_ERROR[self.scout.clamp(0, 5) as usize] * 0.5 * self.ratio) as i32
    }
}

/// The kid's rating at his ceiling at the viewer's club (one kid: the screens).
pub fn projected_rating(world: &World, viewer: ClubId, p: PlayerId) -> Option<i32> {
    let kids = Kids::of(world, [p]);
    Viewer::new(world, viewer).projected(world, p, kids.get(p))
}

/// The rating at their ceiling at the viewer's club of several kids at once (the screens).
pub fn projections(world: &World, viewer: ClubId, players: &[PlayerId]) -> HashMap<PlayerId, i32> {
    let kids = Kids::of(world, players.iter().copied());
    let v = Viewer::new(world, viewer);
    players.iter().filter_map(|&p| v.projected(world, p, kids.get(p)).map(|r| (p, r))).collect()
}

/// Whether a head scout of this level at this club reaches the other club: its state (1), its
/// country (2), its confederation (3), plus the strong leagues (4), the world (5).
pub fn in_reach(world: &World, scout: ClubId, level: i32, other: ClubId) -> bool {
    let (a, b) = (world.club(scout), world.club(other));
    match level {
        ..=0 => false,
        1 => a.country == b.country && a.state == b.state,
        2 => a.country == b.country,
        3 => countries::confederation(a.country) == countries::confederation(b.country),
        4 => countries::confederation(a.country) == countries::confederation(b.country) || countries::country(b.country).is_some_and(|c| c.level >= 18),
        _ => true,
    }
}

/// What the plan suggests for a player of the human club.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suggestion {
    Promote(PlayerId),
    Release(PlayerId),
    Loan(PlayerId),
}

impl Suggestion {
    pub fn player(self) -> PlayerId {
        match self {
            Suggestion::Promote(p) | Suggestion::Release(p) | Suggestion::Loan(p) => p,
        }
    }
}

/// The plan's suggestions for the club's juniors and young professionals: promote who rates
/// like the n-th best of his position already (or at 19 with the ceiling for it), release who
/// at 17 or more cannot get there, lend the academy's young professionals out of the rotation.
/// Only the rules switched on are applied.
pub fn suggestions(world: &World, club: ClubId) -> Vec<Suggestion> {
    let rules = &world.mods.youth_plan.rules;
    let c = world.club(club);
    let kids = Kids::of(world, c.youth_squad.iter().chain(c.squad.iter()).copied());
    let viewer = Viewer::new(world, club);
    let margin = viewer.margin();
    let mut out = Vec::new();
    for &p in &c.youth_squad {
        let x = world.player(p);
        let Some(projected) = viewer.projected(world, p, kids.get(p)) else { continue };
        let now = best_value(world, p);
        if rules.promote {
            let cut = viewer.cut(x.position, rules.promote_rank);
            if now >= cut || (x.age >= 19 && projected >= cut) {
                out.push(Suggestion::Promote(p));
                continue;
            }
        }
        if rules.release && x.age >= 17 && projected + margin < viewer.cut(x.position, rules.release_rank) {
            out.push(Suggestion::Release(p));
        }
    }
    if rules.loan {
        for &p in &c.squad {
            let x = world.player(p);
            if x.age > 21 || x.on_loan || crate::loans::loan_of(world, p).is_some() {
                continue;
            }
            let Some(k) = kids.get(p) else { continue };
            if !k.professional || k.development_age >= crate::academy::END_AGE {
                continue;
            }
            if best_value(world, p) < viewer.cut(x.position, rules.promote_rank) {
                out.push(Suggestion::Loan(p));
            }
        }
    }
    out
}

/// The coordinator's level the automatic rules need: promotions and releases at 3, recruiting
/// and loans at 4.
pub const AUTO_PROMOTE_LEVEL: i32 = 3;
pub const AUTO_RECRUIT_LEVEL: i32 = 4;

/// The season's budget for kids and scouts, and what is left of it.
pub fn budget(world: &World, club: ClubId) -> (i64, i64) {
    let rules = &world.mods.youth_plan.rules;
    let total = (world.club(club).cash.max(0) as f64 * rules.budget_percent as f64 / 100.0) as i64;
    let spent = club_youth(world, club).filter(|c| c.season == world.season()).map_or(0, |c| c.spent);
    (total, (total - spent).max(0))
}

/// What sending the head scout to watch a kid costs.
pub fn watch_cost(world: &World, club: ClubId) -> i64 {
    20_000 * world.club(club).reputation.max(1) as i64
}

/// The monthly salaries of the club's academy staff.
pub fn wages(world: &World, club: ClubId) -> i64 {
    club_youth(world, club).map_or(0, |c| c.staff.iter().map(|m| m.salary).sum())
}

/// Why hiring a professional for the academy was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum YouthHireError {
    Unavailable,
    Reputation { minimum: i32 },
}

impl Mod<'_> {
    pub(crate) fn youth_coach_factor(&self, club: ClubId) -> f64 {
        youth_coach_factor(self.world, &self.sys.config, club)
    }

    fn realistic_youth(&self) -> bool {
        self.sys.config.on(Switch::RealisticYouth) && self.sys.config.on(Switch::Youth)
    }

    /// The daily work, on the mod's clock after the academy: the age limit every day, the
    /// trials once a season, the plans and the youth market once a week.
    pub(crate) fn youth_plan_tick(&mut self) {
        if !self.realistic_youth() || self.world.mods.academy.is_none() {
            return;
        }
        let today = self.world.today_millis();
        let day = today / DAY;
        let first = !self.world.mods.youth_plan.started;
        if !first && self.world.mods.youth_plan.last_day == day {
            return;
        }
        self.world.mods.youth_plan.started = true;
        self.world.mods.youth_plan.last_day = day;
        self.ensure_youth_clubs();
        let fraction = crate::academy::season_fraction(self);
        let season = self.world.season();
        if self.world.mods.youth_plan.trials_season != season && (fraction < 0.2 || first) {
            self.world.mods.youth_plan.trials_season = season;
            if !first {
                self.review_profiles();
            }
            self.trials();
        }
        let report = self.age_limit();
        if first && let Some(club) = my_club(self.world) {
            let name = self.world.club(club).name.clone();
            self.emit_news(crate::news::NewsEvent::YouthPlanReport { club: name, promoted: report.0, loaned: report.1, released: report.2 });
        }
        let week = day / 7;
        if first || self.world.mods.youth_plan.last_week != week {
            self.world.mods.youth_plan.last_week = week;
            self.human_plan_week();
            self.youth_market_week();
        }
        let today = self.world.today_millis();
        self.world.mods.youth_plan.offers.retain(|o| today - o.day < OFFER_DAYS * DAY);
    }

    /// Every club gets its academy entry the first time: a profile and a staff.
    fn ensure_youth_clubs(&mut self) {
        let known: HashSet<i32> = self.world.mods.youth_plan.clubs.iter().map(|c| c.club).collect();
        for club in self.world.game.clubs.clone() {
            if is_national_team(self.world, club) {
                continue;
            }
            let id = self.world.club(club).id;
            if known.contains(&id) {
                continue;
            }
            let profile = self.draw_profile(club);
            let season = self.world.season();
            self.world.mods.youth_plan.clubs.push(ClubYouth { club: id, profile, season, ..Default::default() });
            let year = crate::economy::year(self.world);
            for role in YouthRole::ALL {
                let level = self.ai_staff_level(club, role);
                if level > 0 {
                    let member = self.new_youth_professional(club, role, level, year);
                    self.youth_entry(club).staff.push(member);
                }
            }
        }
    }

    fn youth_entry(&mut self, club: ClubId) -> &mut ClubYouth {
        let id = self.world.club(club).id;
        let found = self.world.mods.youth_plan.position(id);
        let clubs = &mut self.world.mods.youth_plan.clubs;
        let i = match found {
            Some(i) => i,
            None => {
                clubs.push(ClubYouth { club: id, ..Default::default() });
                clubs.len() - 1
            }
        };
        &mut clubs[i]
    }

    /// A new club's profile: developing countries and smaller clubs lean to the academy, rich
    /// countries and giants to buying.
    fn draw_profile(&mut self, club: ClubId) -> YouthProfile {
        let c = self.world.club(club);
        let code = countries::country(c.country).map_or("", |x| x.code);
        let mut developer = 0.25;
        let mut buyer = 0.12;
        if DEVELOPER_COUNTRIES.contains(&code) {
            developer += 0.25;
        }
        if BUYER_COUNTRIES.contains(&code) {
            buyer += 0.2;
        }
        if c.reputation <= 3 {
            developer += 0.1;
        }
        if c.reputation >= 5 {
            buyer += 0.1;
        }
        let r = sorte!(self, "BaseRealista").next_double();
        if r < developer {
            YouthProfile::Developer
        } else if r < developer + buyer {
            YouthProfile::Buyer
        } else {
            YouthProfile::Balanced
        }
    }

    /// The level an AI club hires for a role: its size, its profile and its money.
    fn ai_staff_level(&mut self, club: ClubId, role: YouthRole) -> i32 {
        let reputation = self.world.club(club).reputation;
        let mut level = reputation - 1;
        match profile(self.world, club) {
            YouthProfile::Developer => {
                level += 1;
                if matches!(role, YouthRole::HeadScout | YouthRole::YouthCoach) {
                    level += 1;
                }
            }
            YouthProfile::Buyer => level -= 1,
            YouthProfile::Balanced => {}
        }
        if !is_human(self.world, club) && self.fortune(club) < 0 {
            level -= 1;
        }
        level += sorte!(self, "BaseRealista").next_int_bounded(3) - 1;
        level.clamp(1, MAX_LEVEL)
    }

    fn new_youth_professional(&mut self, club: ClubId, role: YouthRole, level: i32, since: i32) -> YouthStaffMember {
        let reputation = self.world.club(club).reputation;
        let scale = 0.6 + 0.2 * reputation.clamp(0, 6) as f64;
        let r = sorte!(self, "BaseRealista");
        let name = (r.next_int_bounded(FIRST_NAMES) as u16, r.next_int_bounded(SURNAMES) as u16);
        let salary = java_round(SALARY[level as usize] as f64 * scale * (0.85 + r.next_double() * 0.3) / 1000.0) * 1000;
        YouthStaffMember { role, name, level, salary, since }
    }

    /// Once a season, after the first: the AI clubs' profiles drift with what they did (a club
    /// that sells kids becomes a Developer, a rich one buys, one in debt goes back to its
    /// academy), and their staff follows.
    fn review_profiles(&mut self) {
        let year = crate::economy::year(self.world);
        for club in crate::economy::ai_clubs(self.world) {
            if is_national_team(self.world, club) {
                continue;
            }
            let fortune = self.fortune(club);
            let reputation = self.world.club(club).reputation;
            let entry = self.youth_entry(club).clone();
            let r = sorte!(self, "BaseRealista").next_double();
            let profile = match entry.profile {
                YouthProfile::Developer if entry.sales < 1_000_000 && fortune > 30_000_000 && reputation >= 4 && r < 0.25 => YouthProfile::Balanced,
                YouthProfile::Balanced if (entry.sales >= 2_000_000 || fortune < 0) && r < 0.3 => YouthProfile::Developer,
                YouthProfile::Balanced if fortune > 50_000_000 && reputation >= 4 && entry.purchases > entry.sales && r < 0.2 => YouthProfile::Buyer,
                YouthProfile::Buyer if fortune < 5_000_000 && r < 0.35 => YouthProfile::Balanced,
                p => p,
            };
            let e = self.youth_entry(club);
            e.profile = profile;
            e.sales /= 2;
            e.purchases /= 2;
            e.promoted /= 2;
            for role in YouthRole::ALL {
                let target = self.ai_staff_level(club, role);
                let now = self.youth_entry(club).level(role);
                if (now - target).abs() >= 2 || sorte!(self, "BaseRealista").next_int_bounded(100) < 20 {
                    let member = self.new_youth_professional(club, role, target, year);
                    let e = self.youth_entry(club);
                    e.staff.retain(|m| m.role != role);
                    e.staff.push(member);
                    e.staff.sort_by_key(|m| m.role);
                }
            }
        }
    }

    /// The year's trials: every academy takes in a class of 15- and 16-year-olds; a full one
    /// lets its worst kids go first (the human's only with the release rule on).
    fn trials(&mut self) {
        let human = my_club(self.world);
        let kids = Kids::of(self.world, self.world.game.youth_players.clone());
        let mut dropped: HashSet<PlayerId> = HashSet::new();
        for club in self.world.game.clubs.clone() {
            if is_national_team(self.world, club) {
                continue;
            }
            let academy = self.pillar_level(club, brasfoot_model::mods::Pillar::Academy);
            let mut count = 4 + java_round(academy as f64 * 0.8) as i32;
            count += match profile(self.world, club) {
                YouthProfile::Developer => 1,
                YouthProfile::Buyer => -1,
                YouthProfile::Balanced => 0,
            };
            let count = count.clamp(3, 9) as usize;
            let mine = Some(club) == human;
            let youth = self.world.club(club).youth_squad.len();
            if youth + count > MAX_YOUTH && (!mine || self.world.mods.youth_plan.rules.release) {
                let viewer = Viewer::new(self.world, club);
                let mut ranked: Vec<(i32, PlayerId)> = self.world.club(club).youth_squad.iter().map(|&p| (viewer.ceiling(self.world, p, kids.get(p)).unwrap_or(0), p)).collect();
                ranked.sort();
                let extra = youth + count - MAX_YOUTH;
                for &(_, p) in ranked.iter().take(extra) {
                    if mine {
                        self.log_plan(YouthPlanAction::ReleasedForTrials, p, String::new(), 0);
                        self.release_junior(club, p);
                    } else {
                        self.drop_junior(club, p);
                        dropped.insert(p);
                    }
                }
            }
            let room = MAX_YOUTH.saturating_sub(self.world.club(club).youth_squad.len());
            let count = count.min(room);
            for _ in 0..count {
                let p = Sim { world: self.world, runtime: self.runtime, hooks: &mut NoSystems::default(), human: None }.make_youth_player(club, -1, None, None, false);
                let age = 15 + sorte!(self, "BaseRealista").next_int_bounded(2);
                self.world.player_mut(p).age = age;
            }
            if mine && count > 0 {
                let name = self.world.club(club).name.clone();
                self.emit_news(crate::news::NewsEvent::AcademyTrials { club: name, count });
                self.log_plan_text(YouthPlanAction::Trials, String::new(), String::new(), count as i64);
            }
        }
        if !dropped.is_empty() {
            self.world.game.youth_players.retain(|p| !dropped.contains(p));
        }
    }

    /// An AI club's junior leaves (`release_junior` without the human's graduates list); the
    /// caller takes him off the game's youth list.
    fn drop_junior(&mut self, club: ClubId, p: PlayerId) {
        self.world.player_mut(p).club = None;
        self.world.club_mut(club).youth_squad.retain(|&x| x != p);
    }

    /// An AI club's junior joins its squad (`promote_junior` without the human's graduates
    /// list). False when the squad is full.
    fn ai_promote(&mut self, club: ClubId, p: PlayerId) -> bool {
        if self.world.club(club).squad.len() >= 35 {
            return false;
        }
        Sim { world: self.world, runtime: self.runtime, hooks: &mut NoSystems::default(), human: None }.promote_from_youth_list(p, club);
        self.on_promoted(p);
        true
    }

    /// The juniors who turned 20 leave the academy: the human's are promoted when the plan's
    /// cut says so (and lent when they would not play), else released; the AI's are promoted
    /// while there is room in the squad for a useful player. Returns the human's promoted,
    /// lent and released.
    fn age_limit(&mut self) -> (usize, usize, usize) {
        let human = my_club(self.world);
        let mut report = (0, 0, 0);
        let mut old: Vec<(ClubId, PlayerId)> = Vec::new();
        for &club in &self.world.game.clubs {
            for &p in &self.world.club(club).youth_squad {
                if self.world.player(p).age >= AGE_LIMIT {
                    old.push((club, p));
                }
            }
        }
        if old.is_empty() {
            return report;
        }
        let kids = Kids::of(self.world, old.iter().map(|&(_, p)| p));
        let mut dropped: HashSet<PlayerId> = HashSet::new();
        for (club, p) in old {
            if is_national_team(self.world, club) {
                continue;
            }
            if Some(club) == human {
                let rules = self.world.mods.youth_plan.rules.clone();
                let viewer = Viewer::new(self.world, club);
                let cut = viewer.cut(self.world.player(p).position, rules.promote_rank);
                let projected = viewer.projected(self.world, p, kids.get(p)).unwrap_or(0);
                let now = best_value(self.world, p);
                if (projected >= cut || now >= cut) && self.promote_junior(club, p).is_ok() {
                    self.log_plan(YouthPlanAction::AgeLimitPromoted, p, String::new(), 0);
                    report.0 += 1;
                    if rules.loan && now < cut && self.world.club(club).squad.contains(&p) && self.lend_kid(club, p).is_some() {
                        report.1 += 1;
                    }
                } else {
                    self.log_plan(YouthPlanAction::AgeLimitReleased, p, String::new(), 0);
                    self.release_junior(club, p);
                    report.2 += 1;
                }
                continue;
            }
            let squad = self.world.club(club).squad.len();
            let ceiling = kids.get(p).map_or(0, |k| k.ceiling);
            let mut strengths: Vec<i32> = self.world.club(club).squad.iter().map(|&x| self.world.player(x).strength).collect();
            strengths.sort_by(|a, b| b.cmp(a));
            let useful = ceiling >= strengths.get(21).copied().unwrap_or(0);
            if (squad < crate::market::SQUAD_TARGET || (useful && squad < 32)) && self.ai_promote(club, p) {
                self.youth_entry(club).promoted += 1;
            } else {
                self.drop_junior(club, p);
                dropped.insert(p);
            }
        }
        if !dropped.is_empty() {
            self.world.game.youth_players.retain(|p| !dropped.contains(p));
        }
        report
    }

    /// The human's plan for the week, as far as his coordinator allows: promotions and
    /// releases from level 3, loans and recruiting from level 4 (in a transfer window).
    fn human_plan_week(&mut self) {
        let Some(club) = my_club(self.world) else { return };
        let coordinator = level(self.world, club, YouthRole::Coordinator);
        if coordinator >= AUTO_PROMOTE_LEVEL {
            for s in suggestions(self.world, club) {
                match s {
                    Suggestion::Promote(p) => {
                        if self.promote_junior(club, p).is_ok() {
                            self.log_plan(YouthPlanAction::Promoted, p, String::new(), 0);
                        }
                    }
                    Suggestion::Release(p) => {
                        self.log_plan(YouthPlanAction::Released, p, String::new(), 0);
                        self.release_junior(club, p);
                    }
                    Suggestion::Loan(_) => {}
                }
            }
        }
        let open = crate::windows::is_open(self.world, &self.runtime.clock);
        if coordinator < AUTO_RECRUIT_LEVEL || !open {
            return;
        }
        let rules = self.world.mods.youth_plan.rules.clone();
        if rules.loan && level(self.world, club, YouthRole::LoanManager) > 0 {
            for s in suggestions(self.world, club) {
                if let Suggestion::Loan(p) = s {
                    self.lend_kid(club, p);
                }
            }
        }
        if rules.recruit && level(self.world, club, YouthRole::HeadScout) > 0 {
            self.recruit(club);
        }
    }

    /// The head scout's week: the kids watched for two weeks are bought when the report
    /// confirms them, and new ones are watched (one per level, twice that at once at most).
    fn recruit(&mut self, club: ClubId) {
        let rules = self.world.mods.youth_plan.rules.clone();
        let today = self.world.today_millis();
        let done: Vec<PlayerId> = self.world.mods.youth_plan.watching.iter().filter(|w| today - w.since >= WATCH_DAYS * DAY).map(|w| w.player).collect();
        if !done.is_empty() {
            let kids = Kids::of(self.world, done.iter().copied());
            for p in done {
                let viewer = Viewer::new(self.world, club);
                let x = self.world.player(p);
                let confirmed = viewer.projected(self.world, p, kids.get(p)).unwrap_or(0) >= viewer.cut(x.position, rules.recruit_rank);
                self.world.mods.youth_plan.watching.retain(|w| w.player != p);
                let Some(seller) = self.world.player(p).club else { continue };
                if seller != club && self.world.club(seller).youth_squad.contains(&p) && confirmed {
                    self.buy_kid(club, p);
                }
            }
        }
        let viewer = Viewer::new(self.world, club);
        let busy = self.world.mods.youth_plan.watching.len() as i32;
        let free = (viewer.scout * 2 - busy).clamp(0, viewer.scout);
        if free == 0 {
            return;
        }
        let cost = watch_cost(self.world, club);
        let candidates: Vec<PlayerId> = self
            .world
            .game
            .youth_players
            .iter()
            .copied()
            .filter(|&p| {
                let x = self.world.player(p);
                x.age <= 17
                    && rules.recruit_positions.get(x.position as usize).copied().unwrap_or(false)
                    && x.club.is_some_and(|c| c != club && !is_national_team(self.world, c) && in_reach(self.world, club, viewer.scout, c))
                    && !self.world.mods.youth_plan.watching.iter().any(|w| w.player == p)
            })
            .collect();
        let kids = Kids::of(self.world, candidates.iter().copied());
        let mut found: Vec<(i32, PlayerId)> = Vec::new();
        for p in candidates {
            let Some(projected) = viewer.projected(self.world, p, kids.get(p)) else { continue };
            if projected >= viewer.cut(self.world.player(p).position, rules.recruit_rank) {
                found.push((projected, p));
            }
        }
        found.sort_by(|a, b| b.cmp(a));
        for (_, p) in found.into_iter().take(free as usize) {
            if budget(self.world, club).1 < cost {
                break;
            }
            self.youth_spend(club, cost);
            self.world.club_payment(club, cost.min(i32::MAX as i64) as i32, 0);
            self.world.mods.youth_plan.watching.push(YouthWatch { player: p, since: today });
            let seller = self.world.player(p).club.map(|c| self.world.club(c).name.clone()).unwrap_or_default();
            self.log_plan(YouthPlanAction::Scouted, p, seller, cost);
        }
    }

    /// Buys a kid for the academy at the seller's price, within the season's budget and the
    /// most for one kid; a full academy lets its worst kid go first when he is worse.
    fn buy_kid(&mut self, club: ClubId, p: PlayerId) -> bool {
        let rules = self.world.mods.youth_plan.rules.clone();
        let (total, left) = budget(self.world, club);
        let most = (total as f64 * rules.max_per_kid_percent as f64 / 100.0) as i64;
        let (price, salary) = match brasfoot_simulation::human::purchase::offer(self.world, p, club, 0) {
            brasfoot_simulation::human::purchase::OfferAnswer::Counter { price, salary } => (price as i64, salary),
            _ => return false,
        };
        if price > left || price > most {
            return false;
        }
        if self.world.club(club).youth_squad.len() >= MAX_YOUTH {
            if !rules.release {
                return false;
            }
            let viewer = Viewer::new(self.world, club);
            let own = self.world.club(club).youth_squad.clone();
            let kids = Kids::of(self.world, own.iter().copied().chain([p]));
            let mine = viewer.projected(self.world, p, kids.get(p)).unwrap_or(0);
            let worst = own.iter().map(|&x| (viewer.projected(self.world, x, kids.get(x)).unwrap_or(0), x)).min();
            match worst {
                Some((value, x)) if value < mine => {
                    self.log_plan(YouthPlanAction::Released, x, String::new(), 0);
                    self.release_junior(club, x);
                }
                _ => return false,
            }
        }
        let seller = self.world.player(p).club.expect("a kid for sale has a club");
        let seller_name = self.world.club(seller).name.clone();
        if let Some(salary) = salary {
            self.world.player_mut(p).salary = salary;
        }
        Sim { world: self.world, runtime: self.runtime, hooks: &mut NoSystems::default(), human: None }.transfer_youth(p, club, price as i32);
        self.spend(seller, -price);
        self.youth_entry(seller).sales += price;
        self.youth_spend(club, price);
        self.youth_entry(club).purchases += price;
        self.log_plan(YouthPlanAction::Bought, p, seller_name, price);
        true
    }

    fn youth_spend(&mut self, club: ClubId, amount: i64) {
        let season = self.world.season();
        let e = self.youth_entry(club);
        if e.season != season {
            e.season = season;
            e.spent = 0;
        }
        e.spent += amount;
    }

    /// Lends a young professional of the club to a club where he would start, in a league of
    /// the plan's level at least. The loan manager weighs more clubs the better he is, and a
    /// weak one misjudges where the kid would play. Returns the club.
    pub fn lend_kid(&mut self, club: ClubId, p: PlayerId) -> Option<ClubId> {
        let manager = level(self.world, club, YouthRole::LoanManager).max(1);
        let min_level = self.world.mods.youth_plan.rules.loan_min_level;
        let rating = best_value(self.world, p);
        let position = self.world.player(p).position;
        let error = (6 - manager) as f64 * 2.0;
        let mut clubs = crate::economy::ai_clubs(self.world);
        sorte!(self, "BaseRealista").shuffle(&mut clubs);
        let mut best: Option<(i32, ClubId)> = None;
        let mut weighed = 0;
        for to in clubs {
            if weighed >= manager * 10 {
                break;
            }
            let c = self.world.club(to);
            if to == club || c.squad.len() >= 30 || is_national_team(self.world, to) || countries::country(c.country).is_none_or(|x| x.level < min_level) {
                continue;
            }
            weighed += 1;
            let seen = rating as f64 + sorte!(self, "BaseRealista").next_gaussian() * error;
            let starters = rank_cut(self.world, to, position, if position == 0 { 1 } else { 2 });
            if seen < starters as f64 {
                continue;
            }
            let c = self.world.club(to);
            let score = countries::country(c.country).map_or(0, |x| x.level) * 10 + c.reputation * 3 + c.level;
            if best.is_none_or(|(s, _)| score > s) {
                best = Some((score, to));
            }
        }
        let (_, to) = best?;
        let fee = self.loan_fee(p, club, to);
        self.lend(p, to);
        if fee > 0 {
            self.pay_loan_fee(to, club, fee);
        }
        let name = self.world.club(to).name.clone();
        if Some(club) == my_club(self.world) {
            self.log_plan(YouthPlanAction::Loaned, p, name, fee);
        }
        Some(to)
    }

    /// The AI's youth market for the week, in a transfer window: the AI clubs (the Developers
    /// most often) buy the best kids of smaller clubs their head scout reaches, and make offers
    /// for the human's.
    fn youth_market_week(&mut self) {
        if !crate::windows::is_open(self.world, &self.runtime.clock) {
            return;
        }
        let human = my_club(self.world);
        let young: Vec<PlayerId> = self.world.game.youth_players.iter().copied().filter(|&p| self.world.player(p).age <= 17).collect();
        let kids = Kids::of(self.world, young.iter().copied());
        let mut pool: Vec<(PlayerId, ClubId)> = Vec::new();
        for p in young {
            let Some(club) = self.world.player(p).club else { continue };
            if !is_national_team(self.world, club) && kids.get(p).is_some_and(|k| k.ceiling >= 72) {
                pool.push((p, club));
            }
        }
        if pool.is_empty() {
            return;
        }
        let mut moved: HashSet<PlayerId> = HashSet::new();
        for buyer in crate::economy::ai_clubs(self.world) {
            let c = self.world.club(buyer);
            if c.reputation < 3 || is_national_team(self.world, buyer) || c.youth_squad.len() >= MAX_YOUTH {
                continue;
            }
            let chance = match profile(self.world, buyer) {
                YouthProfile::Developer => 25,
                YouthProfile::Balanced => 12,
                YouthProfile::Buyer => 6,
            };
            let scout = level(self.world, buyer, YouthRole::HeadScout);
            if scout < 2 || sorte!(self, "BaseRealista").next_int_bounded(100) >= chance {
                continue;
            }
            let viewer = Viewer::new(self.world, buyer);
            let reputation = self.world.club(buyer).reputation;
            let demand = 70 + 3 * reputation;
            let mut pick: Option<(i32, PlayerId, ClubId)> = None;
            for &(p, seller) in &pool {
                if moved.contains(&p) || seller == buyer || self.world.player(p).club != Some(seller) {
                    continue;
                }
                let smaller = self.world.club(seller).reputation < reputation || Some(seller) == human;
                if !smaller || !in_reach(self.world, buyer, scout, seller) {
                    continue;
                }
                let Some(seen) = viewer.ceiling(self.world, p, kids.get(p)) else { continue };
                if seen >= demand && pick.is_none_or(|(s, _, _)| seen > s) {
                    pick = Some((seen, p, seller));
                }
            }
            let Some((seen, p, seller)) = pick else { continue };
            let value = self.world.player(p).market_value.max(20_000) as f64;
            let fee = java_round(value * (1.0 + (seen - 65).max(0) as f64 / 8.0));
            if self.fortune(buyer) < 2 * fee {
                continue;
            }
            moved.insert(p);
            if Some(seller) == human {
                self.offer_to_human(seller, buyer, p, fee);
                continue;
            }
            let accepts = match profile(self.world, seller) {
                YouthProfile::Developer => 80,
                YouthProfile::Balanced => 50,
                YouthProfile::Buyer => 70,
            };
            if sorte!(self, "BaseRealista").next_int_bounded(100) >= accepts {
                continue;
            }
            Sim { world: self.world, runtime: self.runtime, hooks: &mut NoSystems::default(), human: None }.transfer_youth(p, buyer, fee.min(i32::MAX as i64) as i32);
            self.spend(buyer, fee);
            self.spend(seller, -fee);
            self.youth_entry(seller).sales += fee;
            self.youth_entry(buyer).purchases += fee;
        }
    }

    /// An AI offer for one of the human's juniors: turned down at once when the plan protects
    /// him, otherwise it waits for the human's answer.
    fn offer_to_human(&mut self, club: ClubId, buyer: ClubId, p: PlayerId, fee: i64) {
        let rules = self.world.mods.youth_plan.rules.clone();
        let buyer_name = self.world.club(buyer).name.clone();
        if rules.protect {
            let viewer = Viewer::new(self.world, club);
            let kids = Kids::of(self.world, [p]);
            let cut = viewer.cut(self.world.player(p).position, rules.protect_rank);
            if viewer.projected(self.world, p, kids.get(p)).unwrap_or(0) >= cut {
                self.log_plan(YouthPlanAction::OfferRefused, p, buyer_name, fee);
                return;
            }
        }
        let offers = &self.world.mods.youth_plan.offers;
        if offers.len() >= 5 || offers.iter().any(|o| o.player == p) {
            return;
        }
        let buyer_id = self.world.club(buyer).id;
        let day = self.world.today_millis();
        self.world.mods.youth_plan.offers.push(YouthOffer { player: p, buyer: buyer_id, fee, day });
        self.log_plan(YouthPlanAction::OfferReceived, p, buyer_name.clone(), fee);
        let player = self.world.player(p).name.clone();
        self.emit_news(crate::news::NewsEvent::YouthOffer { player, buyer: buyer_name, fee });
    }

    /// The human's answer to an AI offer for one of his juniors. True when the kid was sold.
    pub fn answer_youth_offer(&mut self, index: usize, accept: bool) -> bool {
        if index >= self.world.mods.youth_plan.offers.len() {
            return false;
        }
        let offer = self.world.mods.youth_plan.offers.remove(index);
        if !accept {
            return false;
        }
        let Some(club) = my_club(self.world) else { return false };
        let Some(buyer) = self.world.club_by_game_id(offer.buyer) else { return false };
        if self.world.player(offer.player).club != Some(club) || !self.world.club(club).youth_squad.contains(&offer.player) {
            return false;
        }
        let buyer_name = self.world.club(buyer).name.clone();
        Sim { world: self.world, runtime: self.runtime, hooks: &mut NoSystems::default(), human: None }.transfer_youth(offer.player, buyer, offer.fee.min(i32::MAX as i64) as i32);
        self.spend(buyer, offer.fee);
        self.youth_entry(club).sales += offer.fee;
        self.youth_entry(buyer).purchases += offer.fee;
        self.log_plan(YouthPlanAction::Sold, offer.player, buyer_name, offer.fee);
        self.track_academy();
        true
    }

    /// Applies one of the plan's suggestions by hand. False when it could not be done.
    pub fn apply_suggestion(&mut self, s: Suggestion) -> bool {
        let Some(club) = my_club(self.world) else { return false };
        match s {
            Suggestion::Promote(p) => {
                let done = self.promote_junior(club, p).is_ok();
                if done {
                    self.log_plan(YouthPlanAction::Promoted, p, String::new(), 0);
                }
                done
            }
            Suggestion::Release(p) => {
                self.log_plan(YouthPlanAction::Released, p, String::new(), 0);
                self.release_junior(club, p);
                true
            }
            Suggestion::Loan(p) => self.lend_kid(club, p).is_some(),
        }
    }

    fn log_plan(&mut self, action: YouthPlanAction, p: PlayerId, other: String, value: i64) {
        let name = self.world.player(p).name.clone();
        self.log_plan_text(action, name, other, value);
    }

    fn log_plan_text(&mut self, action: YouthPlanAction, player: String, other: String, value: i64) {
        let day = self.world.today_millis();
        let log = &mut self.world.mods.youth_plan.log;
        log.push(YouthPlanEntry { day, action, player, other, value });
        if log.len() > 300 {
            log.remove(0);
        }
    }

    /// The month's salaries of the academy staff: the human's club pays under "Diversos"; the
    /// AI clubs pay when they earn like a human club (the smart AI).
    pub(crate) fn pay_youth_staff_month(&mut self) {
        if !self.realistic_youth() {
            return;
        }
        if let Some(club) = my_club(self.world) {
            let w = wages(self.world, club);
            if w > 0 {
                self.world.club_payment(club, w.min(i32::MAX as i64) as i32, 0);
            }
        }
        if !self.world.mods.smart_ai {
            return;
        }
        for club in crate::economy::ai_clubs(self.world) {
            let w = wages(self.world, club);
            if w > 0 {
                self.spend(club, w);
            }
        }
    }

    /// The academy staff candidates of the month for the human's club: three per role, the
    /// better ones more often at bigger clubs.
    pub fn youth_staff_candidates(&mut self) -> Vec<YouthStaffMember> {
        let Some(club) = my_club(self.world) else { return Vec::new() };
        let month = self.today_date() / 100;
        if self.world.mods.youth_plan.candidates.is_empty() || self.world.mods.youth_plan.candidates_month != month {
            let reputation = self.world.club(club).reputation;
            let mut candidates = Vec::new();
            for role in YouthRole::ALL {
                for i in 0..3 {
                    let r = sorte!(self, "BaseRealista");
                    let base = match i {
                        0 => 1,
                        1 => 2 + r.next_int_bounded(2),
                        _ => 3 + r.next_int_bounded(3),
                    };
                    let better = r.next_int_bounded(100) < 15 * (reputation - 2).max(0);
                    let level = (base + better as i32).clamp(1, MAX_LEVEL);
                    candidates.push(self.new_youth_professional(club, role, level, 0));
                }
            }
            self.world.mods.youth_plan.candidates = candidates;
            self.world.mods.youth_plan.candidates_month = month;
        }
        self.world.mods.youth_plan.candidates.clone()
    }

    /// Hires a candidate for the human's academy; the one in the role leaves with his fine.
    pub fn hire_youth_staff(&mut self, candidate: usize) -> Result<(), YouthHireError> {
        let Some(club) = my_club(self.world) else { return Err(YouthHireError::Unavailable) };
        let Some(p) = self.world.mods.youth_plan.candidates.get(candidate).cloned() else { return Err(YouthHireError::Unavailable) };
        let minimum = minimum_reputation(p.level);
        if self.world.club(club).reputation < minimum {
            return Err(YouthHireError::Reputation { minimum });
        }
        self.fire_youth_staff(p.role);
        self.world.mods.youth_plan.candidates.remove(candidate);
        let year = crate::economy::year(self.world);
        let e = self.youth_entry(club);
        e.staff.push(YouthStaffMember { since: year, ..p });
        e.staff.sort_by_key(|m| m.role);
        Ok(())
    }

    /// Fires the human academy's professional in a role, paying his fine.
    pub fn fire_youth_staff(&mut self, role: YouthRole) {
        let Some(club) = my_club(self.world) else { return };
        let Some(m) = self.youth_entry(club).hired(role).cloned() else { return };
        self.youth_entry(club).staff.retain(|x| x.role != role);
        let fine = (m.salary * FIRING_SALARIES).min(i32::MAX as i64) as i32;
        self.world.club_payment(club, fine, 0);
    }
}
