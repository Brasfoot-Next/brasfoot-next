//! Multiplayer v2 room rules, club filtering, create-your-own-club application, market
//! anti-cheat validation, AFK policy and final podium / expectation-weighted ranking.
//! Pure Rust (no egui, no networking) so both the desktop/web client and the Cloudflare WASM
//! official server run the exact same rules.

use neofoot_model::ids::{ClubId, PlayerId};
use neofoot_model::mods::CrestDesign;
use neofoot_model::saved::StageKind;
use neofoot_model::world::World;
use serde::{Deserialize, Serialize};

use crate::protocol::{MAX_COACHES, Member};

/// The cadence and format of a multiplayer room.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoomFormat {
    /// Official or private daily league: fixed UTC hours every day, 5-6 rounds/day finishes a
    /// 38-round league in 7 days.
    DailyLeague {
        rounds_per_day: u8,
        schedule_hours_utc: Vec<u8>,
    },
    /// Fast session room: short turn timer per round (or instant when all are ready), finishes
    /// a season in one session.
    Lightning {
        turn_seconds: u32,
        half_time_seconds: u32,
    },
    /// Private room controlled by host (manual Ready or optional timer in seconds).
    Private {
        turn_seconds: Option<u32>,
    },
}

impl Default for RoomFormat {
    fn default() -> Self {
        RoomFormat::Private { turn_seconds: None }
    }
}

/// Which competitions run in the room's career.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompetitionScope {
    /// Only the national league (fast 38-round seasons for Weekly Daily & Lightning rooms).
    LeagueOnly,
    /// Full NeoFoot calendar (state, national cup, continental, regional).
    #[default]
    FullCalendar,
}

/// How players get their club when joining the room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClubSelectionMode {
    /// First come, first served among eligible clubs.
    #[default]
    FreePick,
    /// Server/host randomly draws an eligible club for each player.
    RandomDraw,
    /// Player picks or draws a league slot and creates their own club identity (name, colors,
    /// procedural crest, stadium), optionally with balanced squads for all participants.
    CreateOwnClub { balanced_squad: bool },
}

/// Restricts which clubs human coaches may select, completely independent of which countries
/// are simulated in the world (e.g. simulate all patch countries while only Brazilian clubs are
/// playable).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClubFilter {
    /// Allowed country codes (`Club::country`); empty means any simulated country.
    #[serde(default)]
    pub countries: Vec<i32>,
    /// Allowed national league divisions (`1..=4`); empty means any division (`> 0`).
    #[serde(default)]
    pub divisions: Vec<i32>,
    /// Minimum club reputation (`1..=6`), inclusive.
    #[serde(default)]
    pub min_reputation: Option<i32>,
    /// Maximum club reputation (`1..=6`), inclusive.
    #[serde(default)]
    pub max_reputation: Option<i32>,
    /// Optional explicit whitelist of `Club::id` values; if non-empty, only these clubs qualify.
    #[serde(default)]
    pub allowed_clubs: Vec<i32>,
    /// Optional explicit blacklist of `Club::id` values.
    #[serde(default)]
    pub blocked_clubs: Vec<i32>,
}

/// Pre-round automatic substitution plan used in Daily League (and when a coach is offline).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoSubPlan {
    /// No proactive subs (only mandatory injury/red-card stand-in).
    Off,
    /// Assistant manager handles substitutions automatically by fitness, cards and score.
    #[default]
    AssistantAuto,
    /// Conservative: only replaces injured, booked or tired (< 55% fitness) players.
    Conservative,
    /// Aggressive: brings fresh attackers after 65' when trailing or drawing.
    Aggressive,
}

/// All rules governing a multiplayer room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomRules {
    pub format: RoomFormat,
    /// Maximum human coaches allowed in this room (`2..=MAX_COACHES`).
    pub max_coaches: usize,
    /// Season limit (`Some(1)` = 1 season then Podium; `None` = unlimited).
    pub max_seasons: Option<i32>,
    pub scope: CompetitionScope,
    pub selection: ClubSelectionMode,
    pub club_filter: ClubFilter,
    /// Whether new human players may join after kickoff to take free/abandoned clubs.
    pub allow_mid_season_join: bool,
    /// Maximum season completion percentage (`0..=100`) for mid-season joins (default 70%).
    pub mid_season_cutoff_pct: u8,
    /// Consecutive non-ready rounds before an AFK coach is evicted and their club freed (`0` = off).
    pub afk_evict_rounds: u8,
    /// Official server room: enforces official database, market anti-cheat band and weighted ranking.
    pub official: bool,
    /// Offer expiration in seconds for Lightning/Private (`0` = expires at next round in Daily).
    pub offer_ttl_seconds: u32,
    /// Official market anti-cheat fee range as `(min_ratio, max_ratio)` of player market value.
    pub market_fee_band: (f32, f32),
    /// Whether the room starts in a pre-game `Phase::Lobby` before kickoff.
    pub use_lobby: bool,
    /// Weekly official league tag (e.g. `"2027-W01-BRA"`), when official.
    #[serde(default)]
    pub official_league_id: Option<String>,
}

impl Default for RoomRules {
    fn default() -> Self {
        Self::private_default()
    }
}

impl RoomRules {
    /// Standard private room preset.
    pub fn private_default() -> Self {
        RoomRules {
            format: RoomFormat::Private { turn_seconds: None },
            max_coaches: MAX_COACHES,
            max_seasons: None,
            scope: CompetitionScope::FullCalendar,
            selection: ClubSelectionMode::FreePick,
            club_filter: ClubFilter::default(),
            allow_mid_season_join: true,
            mid_season_cutoff_pct: 100,
            afk_evict_rounds: 0,
            official: false,
            offer_ttl_seconds: 0,
            market_fee_band: (0.0, 100.0),
            use_lobby: true,
            official_league_id: None,
        }
    }

    /// Official Weekly Daily League preset: 6 rounds/day at fixed BRT hours (10h, 13h, 16h,
    /// 19h, 21h, 23h BRT = 13, 16, 19, 22, 0, 2 UTC), 38 rounds finish in 7 days.
    pub fn official_daily(country: i32, division: i32, league_id: String) -> Self {
        RoomRules {
            format: RoomFormat::DailyLeague {
                rounds_per_day: 6,
                schedule_hours_utc: vec![0, 2, 13, 16, 19, 22],
            },
            max_coaches: MAX_COACHES,
            max_seasons: Some(1),
            scope: CompetitionScope::LeagueOnly,
            selection: ClubSelectionMode::FreePick,
            club_filter: ClubFilter {
                countries: vec![country],
                divisions: vec![division],
                ..Default::default()
            },
            allow_mid_season_join: true,
            mid_season_cutoff_pct: 70,
            afk_evict_rounds: 5,
            official: true,
            offer_ttl_seconds: 0,
            market_fee_band: (0.65, 1.65),
            use_lobby: true,
            official_league_id: Some(league_id),
        }
    }

    /// Official Lightning Room preset: 180s turn timer, 30s half-time, 1 season LeagueOnly,
    /// finishes in a single evening session, no mid-season joins, AFK eviction after 3 rounds.
    pub fn official_lightning(country: i32, division: i32, league_id: String) -> Self {
        RoomRules {
            format: RoomFormat::Lightning {
                turn_seconds: 180,
                half_time_seconds: 30,
            },
            max_coaches: MAX_COACHES,
            max_seasons: Some(1),
            scope: CompetitionScope::LeagueOnly,
            selection: ClubSelectionMode::FreePick,
            club_filter: ClubFilter {
                countries: vec![country],
                divisions: vec![division],
                ..Default::default()
            },
            allow_mid_season_join: false,
            mid_season_cutoff_pct: 0,
            afk_evict_rounds: 3,
            official: true,
            offer_ttl_seconds: 60,
            market_fee_band: (0.65, 1.65),
            use_lobby: true,
            official_league_id: Some(league_id),
        }
    }

    /// Effective coach cap clamped to protocol bounds.
    pub fn coach_cap(&self) -> usize {
        self.max_coaches.clamp(2, MAX_COACHES)
    }

    /// Whether live matches run automatically on fixed schedule (Daily League) vs interactive
    /// live rounds (Lightning / Private).
    pub fn is_scheduled_daily(&self) -> bool {
        matches!(self.format, RoomFormat::DailyLeague { .. })
    }
}

/// Reason a human-to-human transfer offer was rejected by room rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OfferRejectReason {
    FeeTooLow,
    FeeTooHigh,
    InsufficientCash,
    NotOwnedByTarget,
    Expired,
    SameClub,
}

/// Custom club identity chosen when joining a room with `ClubSelectionMode::CreateOwnClub`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomClubSpec {
    pub name: String,
    pub short_name: String,
    pub stadium_name: String,
    pub colour1: String,
    pub colour2: String,
    pub crest: CrestDesign,
}

impl CustomClubSpec {
    /// Sanitizes user-supplied strings and ensures safe lengths.
    pub fn sanitized(&self) -> Self {
        let clean = |s: &str, max: usize| -> String {
            s.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_owned()
        };
        let mut crest = self.crest.clone();
        crest.text = clean(&crest.text, 4).to_uppercase();
        crest.stars = crest.stars.min(5);
        CustomClubSpec {
            name: clean(&self.name, 28),
            short_name: clean(&self.short_name, 4).to_uppercase(),
            stadium_name: clean(&self.stadium_name, 32),
            colour1: clean(&self.colour1, 7),
            colour2: clean(&self.colour2, 7),
            crest,
        }
    }
}

/// Final summary and expectation-weighted ranking computed when a room finishes its target
/// season(s).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoomPodium {
    pub season: i32,
    pub year: i32,
    pub league_name: String,
    pub champion_club: String,
    pub champion_coach: Option<String>,
    pub runner_up_club: String,
    pub top_scorer: Option<(String, String, i32)>,
    pub best_attack: Option<(String, i32)>,
    pub best_defense: Option<(String, i32)>,
    pub rankings: Vec<PodiumCoachRow>,
}

/// One human coach's final standing and official weighted points in a finished room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PodiumCoachRow {
    pub key: String,
    pub member_name: String,
    pub club_name: String,
    pub club_id: i32,
    pub division: i32,
    pub position: i32,
    pub expected_position: i32,
    pub points: i32,
    pub wins: i32,
    pub draws: i32,
    pub losses: i32,
    pub goals_for: i32,
    pub goals_against: i32,
    pub is_champion: bool,
    /// Official weighted score: rewards final position, titles and beating club expectation.
    pub official_score: i32,
}

/// Returns all free AI clubs in `world` that match `rules.club_filter`.
pub fn eligible_clubs(world: &World, rules: &RoomRules) -> Vec<ClubId> {
    let f = &rules.club_filter;
    world
        .game
        .clubs
        .iter()
        .copied()
        .filter(|&cid| {
            let Some(c) = world.clubs.get(cid.index()) else { return false };
            if c.human || c.division <= 0 {
                return false;
            }
            if !f.countries.is_empty() && !f.countries.contains(&c.country) {
                return false;
            }
            if !f.divisions.is_empty() && !f.divisions.contains(&c.division) {
                return false;
            }
            if let Some(min) = f.min_reputation
                && c.reputation < min
            {
                return false;
            }
            if let Some(max) = f.max_reputation
                && c.reputation > max
            {
                return false;
            }
            if !f.allowed_clubs.is_empty() && !f.allowed_clubs.contains(&c.id) {
                return false;
            }
            if f.blocked_clubs.contains(&c.id) {
                return false;
            }
            true
        })
        .collect()
}

/// Picks a deterministic pseudo-random eligible club for `ClubSelectionMode::RandomDraw`.
pub fn draw_eligible_club(world: &World, rules: &RoomRules, seed: u64) -> Option<ClubId> {
    let pool = eligible_clubs(world, rules);
    if pool.is_empty() {
        return None;
    }
    // SplitMix64 step for even distribution across club pool
    let mut z = seed.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^= z >> 31;
    Some(pool[(z as usize) % pool.len()])
}

/// Computes current season completion percentage (`0..=100`) from played vs total league matches.
pub fn season_progress_pct(world: &World) -> u8 {
    let (mut played, mut total) = (0usize, 0usize);
    for day in &world.game.days {
        for &mid in &day.matches {
            if let Some(m) = world.matches.get(mid.index()) {
                total += 1;
                if m.played {
                    played += 1;
                }
            }
        }
    }
    if total == 0 {
        return 0;
    }
    ((played * 100) / total).min(100) as u8
}

/// Whether a new player is allowed to take a club under `rules`.
/// Before round 1 (`season_progress_pct == 0`), any non-full room still accepts coaches.
pub fn can_join_mid_season(world: &World, rules: &RoomRules) -> bool {
    let pct = season_progress_pct(world);
    if pct == 0 {
        return true;
    }
    if !rules.allow_mid_season_join {
        return false;
    }
    pct <= rules.mid_season_cutoff_pct
}

/// Whether the room has reached its configured season limit and should transition to `Finished`.
pub fn season_limit_reached(world: &World, rules: &RoomRules) -> bool {
    world.game.season_over && rules.max_seasons.is_some_and(|max| world.season() >= max)
}

/// Validates a human-to-human transfer fee against room rules (including official anti-cheat
/// market value band) and club cash.
pub fn validate_offer_fee(world: &World, rules: &RoomRules, buyer: ClubId, player: PlayerId, fee: i32) -> Result<(), OfferRejectReason> {
    let Some(p) = world.players.get(player.index()) else {
        return Err(OfferRejectReason::NotOwnedByTarget);
    };
    if p.club == Some(buyer) {
        return Err(OfferRejectReason::SameClub);
    }
    let Some(buyer_club) = world.clubs.get(buyer.index()) else {
        return Err(OfferRejectReason::InsufficientCash);
    };
    if fee <= 0 || buyer_club.cash < fee as i64 {
        return Err(OfferRejectReason::InsufficientCash);
    }
    if rules.official {
        let mv = p.market_value.max(100_000) as f32;
        let min_fee = (mv * rules.market_fee_band.0).max(1.0) as i32;
        let max_fee = (mv * rules.market_fee_band.1).max(min_fee as f32) as i32;
        if fee < min_fee {
            return Err(OfferRejectReason::FeeTooLow);
        }
        if fee > max_fee {
            return Err(OfferRejectReason::FeeTooHigh);
        }
    }
    Ok(())
}

/// Applies a player's custom club identity to an existing league slot club.
/// When `balanced_squad` is true, normalizes the club's cash and squad strength to the division
/// average so all custom clubs start on equal footing.
pub fn apply_custom_club(world: &mut World, club: ClubId, spec: &CustomClubSpec, balanced_squad: bool) {
    let clean = spec.sanitized();
    let Some(c) = world.clubs.get(club.index()) else { return };
    let club_id = c.id;
    let division = c.division;
    let country = c.country;
    let stadium_id = c.stadium;

    // Compute division baseline before mutating if balanced_squad is requested
    let (avg_cash, avg_strength, avg_rep) = if balanced_squad {
        let peers: Vec<_> = world
            .clubs
            .iter()
            .filter(|other| other.country == country && other.division == division && !other.squad.is_empty())
            .collect();
        if peers.is_empty() {
            (25_000_000i64, 68i32, 3i32)
        } else {
            let cash = peers.iter().map(|p| p.cash.max(5_000_000)).sum::<i64>() / peers.len() as i64;
            let rep = (peers.iter().map(|p| p.reputation).sum::<i32>() / peers.len() as i32).clamp(1, 5);
            let mut sum_str = 0i64;
            let mut cnt = 0i64;
            for p in &peers {
                for &pid in &p.squad {
                    if let Some(pl) = world.players.get(pid.index()) {
                        sum_str += pl.strength as i64;
                        cnt += 1;
                    }
                }
            }
            let str_avg = if cnt > 0 { (sum_str / cnt) as i32 } else { 68 };
            (cash, str_avg.clamp(45, 85), rep)
        }
    } else {
        (0, 0, 0)
    };

    if let Some(c) = world.clubs.get_mut(club.index()) {
        if !clean.name.is_empty() {
            c.name = clean.name.clone();
        }
        if !clean.colour1.is_empty() {
            c.color1 = clean.colour1.clone();
        }
        if !clean.colour2.is_empty() {
            c.color2 = clean.colour2.clone();
        }
        if balanced_squad {
            c.cash = avg_cash;
            c.reputation = avg_rep;
        }
    }
    if let Some(sid) = stadium_id
        && let Some(st) = world.stadiums.get_mut(sid.index())
        && !clean.stadium_name.is_empty()
    {
        st.name = clean.stadium_name;
    }
    world.mods.custom_crests.insert(club_id, clean.crest);

    if balanced_squad {
        let squad = world.club(club).squad.clone();
        if !squad.is_empty() {
            let current_avg: i32 = squad.iter().filter_map(|&pid| world.players.get(pid.index()).map(|p| p.strength)).sum::<i32>() / squad.len().max(1) as i32;
            let delta = avg_strength - current_avg;
            if delta != 0 {
                for pid in squad {
                    if let Some(pl) = world.players.get_mut(pid.index()) {
                        pl.strength = (pl.strength + delta).clamp(35, 92);
                        for attr in &mut pl.attributes {
                            *attr = (*attr + delta).clamp(25, 95);
                        }
                    }
                }
            }
        }
    }
}

/// Computes the final podium and expectation-weighted ranking for a finished room.
pub fn compute_podium(world: &World, members: &[Member], official: bool) -> RoomPodium {
    let season = world.season();
    let year = world.game.start_year + season - 1;

    // Pick the primary league stage containing the most human clubs (or first league stage)
    let human_club_ids: Vec<ClubId> = members
        .iter()
        .filter_map(|m| m.coach)
        .filter_map(|cid| world.coaches.get(cid.index()).and_then(|c| c.club_id))
        .collect();

    let best_league = world
        .stages
        .iter()
        .enumerate()
        .filter(|(_, s)| s.class == StageKind::League && !s.clubs.is_empty())
        .max_by_key(|(_, s)| {
            let hits = s.clubs.iter().filter(|c| human_club_ids.contains(c)).count();
            (hits, s.clubs.len())
        });

    let mut podium = RoomPodium { season, year, ..Default::default() };

    if let Some((stage_idx, stage)) = best_league {
        let stage_id = neofoot_model::ids::StageId(stage_idx as u32);
        podium.league_name = stage
            .competition
            .and_then(|cid| world.competitions.get(cid.index()))
            .map(|c| c.name.clone())
            .unwrap_or_default();

        // Collect (club, points, wins, draws, losses, gf, ga) from each club's StageRecord
        let mut rows: Vec<(ClubId, i32, i32, i32, i32, i32, i32)> = stage
            .clubs
            .iter()
            .copied()
            .map(|cid| {
                let rec = world.club(cid).stage_records.iter().find(|r| r.stage == Some(stage_id));
                match rec {
                    Some(r) => (cid, r.points, r.wins, (r.games - r.wins - r.losses).max(0), r.losses, r.goals_for, r.goals_against),
                    None => (cid, 0, 0, 0, 0, 0, 0),
                }
            })
            .collect();
        rows.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| b.2.cmp(&a.2))
                .then_with(|| (b.5 - b.6).cmp(&(a.5 - a.6)))
                .then_with(|| b.5.cmp(&a.5))
        });

        if let Some(&(first, ..)) = rows.first() {
            podium.champion_club = world.club(first).name.clone();
            podium.champion_coach = members
                .iter()
                .find(|m| m.coach.and_then(|cid| world.coaches.get(cid.index()).and_then(|c| c.club_id)) == Some(first))
                .map(|m| m.name.clone());
        }
        if let Some(&(second, ..)) = rows.get(1) {
            podium.runner_up_club = world.club(second).name.clone();
        }
        if let Some(&(c, _, _, _, _, gf, _)) = rows.iter().max_by_key(|r| r.5) {
            podium.best_attack = Some((world.club(c).name.clone(), gf));
        }
        if let Some(&(c, _, _, _, _, _, ga)) = rows.iter().min_by_key(|r| r.6) {
            podium.best_defense = Some((world.club(c).name.clone(), ga));
        }

        // Expected finish order by club reputation (desc) within the league
        let mut by_rep: Vec<ClubId> = rows.iter().map(|r| r.0).collect();
        by_rep.sort_by(|a, b| world.club(*b).reputation.cmp(&world.club(*a).reputation).then_with(|| world.club(*a).id.cmp(&world.club(*b).id)));

        let total_clubs = rows.len().max(1) as i32;
        for m in members {
            let Some(coach_id) = m.coach else { continue };
            let Some(club_id) = world.coaches.get(coach_id.index()).and_then(|c| c.club_id) else { continue };
            let club = world.club(club_id);
            let (pos, pts, w, d, l, gf, ga) = rows
                .iter()
                .enumerate()
                .find(|(_, r)| r.0 == club_id)
                .map(|(i, r)| ((i + 1) as i32, r.1, r.2, r.3, r.4, r.5, r.6))
                .unwrap_or((total_clubs, 0, 0, 0, 0, 0, 0));
            let expected = by_rep.iter().position(|&c| c == club_id).map_or((total_clubs + 1) / 2, |i| (i + 1) as i32);
            let is_champion = pos == 1;
            let official_score = weighted_official_score(pos, expected, total_clubs, is_champion, official);
            podium.rankings.push(PodiumCoachRow {
                key: m.key.clone(),
                member_name: m.name.clone(),
                club_name: club.name.clone(),
                club_id: club.id,
                division: club.division,
                position: pos,
                expected_position: expected,
                points: pts,
                wins: w,
                draws: d,
                losses: l,
                goals_for: gf,
                goals_against: ga,
                is_champion,
                official_score,
            });
        }
        podium.rankings.sort_by(|a, b| a.position.cmp(&b.position).then_with(|| b.official_score.cmp(&a.official_score)));

        // Top scorer among players in this league
        let league_clubs: Vec<ClubId> = rows.iter().map(|r| r.0).collect();
        let mut best_scorer: Option<(String, String, i32)> = None;
        for &cid in &league_clubs {
            let cname = &world.club(cid).name;
            for &pid in &world.club(cid).squad {
                let pl = world.player(pid);
                let (_, goals, _) = pl.season_totals(season);
                if goals > best_scorer.as_ref().map_or(0, |s| s.2) {
                    best_scorer = Some((pl.name.clone(), cname.clone(), goals));
                }
            }
        }
        podium.top_scorer = best_scorer;
    }

    podium
}

/// Expectation-weighted official score: rewards final standing, title bonus, and beating
/// pre-season expectation (winning or finishing high with a weaker club earns significantly more).
pub fn weighted_official_score(position: i32, expected: i32, total_clubs: i32, is_champion: bool, official: bool) -> i32 {
    if !official {
        return 0;
    }
    let base = ((total_clubs - position + 1).max(1)) * 10;
    let title_bonus = if is_champion { 100 } else if position <= 4 { 35 } else { 0 };
    let overperf = (expected - position) * 12;
    let underdog_title = if is_champion && expected > 4 { (expected - 4) * 15 } else { 0 };
    (base + title_bonus + overperf + underdog_title).max(10)
}

#[cfg(test)]
mod tests {
    use super::*;
    use neofoot_model::ids::{CoachId, StageId};
    use neofoot_model::saved::{Club, Coach, Day, Match, Player, Stadium, Stage, StageRecord};

    fn sample_world() -> World {
        let mut w = World::default();
        w.game.start_year = 2027;
        w.game.season = 1;
        for i in 0..4u32 {
            w.stadiums.push(Stadium { name: format!("Estádio {i}"), ..Default::default() });
            w.clubs.push(Club {
                id: (i + 1) as i32,
                name: format!("Clube {i}"),
                country: if i < 3 { 29 } else { 10 },
                division: if i < 2 { 1 } else { 2 },
                reputation: if i == 0 { 5 } else if i == 1 { 2 } else { 3 },
                cash: 20_000_000,
                stadium: Some(neofoot_model::ids::StadiumId(i)),
                ..Default::default()
            });
            w.game.clubs.push(ClubId(i));
        }
        w.players.push(Player { name: "Craque".into(), club: Some(ClubId(0)), market_value: 10_000_000, strength: 80, ..Default::default() });
        w.clubs[0].squad.push(PlayerId(0));
        w
    }

    #[test]
    fn club_filter_separates_world_from_playable_clubs() {
        let w = sample_world();
        let mut rules = RoomRules::official_daily(29, 1, "2027-W01-BRA".into());
        assert_eq!(eligible_clubs(&w, &rules), vec![ClubId(0), ClubId(1)]);

        rules.club_filter.max_reputation = Some(3);
        assert_eq!(eligible_clubs(&w, &rules), vec![ClubId(1)]);

        rules.club_filter.max_reputation = None;
        rules.club_filter.blocked_clubs = vec![1];
        assert_eq!(eligible_clubs(&w, &rules), vec![ClubId(1)]);

        rules.club_filter.blocked_clubs.clear();
        rules.club_filter.allowed_clubs = vec![1];
        assert_eq!(eligible_clubs(&w, &rules), vec![ClubId(0)]);
    }

    #[test]
    fn mid_season_join_respects_format_and_cutoff() {
        let mut w = sample_world();
        for i in 0..10u32 {
            w.matches.push(Match { played: i < 7, ..Default::default() });
        }
        w.game.days.push(Day { matches: (0..10).map(neofoot_model::ids::MatchId).collect(), ..Default::default() });

        let daily = RoomRules::official_daily(29, 1, "2027-W01-BRA".into());
        let lightning = RoomRules::official_lightning(29, 1, "2027-W01-BRA".into());
        assert_eq!(season_progress_pct(&w), 70);
        assert!(can_join_mid_season(&w, &daily));
        assert!(!can_join_mid_season(&w, &lightning));

        w.matches[7].played = true;
        assert_eq!(season_progress_pct(&w), 80);
        assert!(!can_join_mid_season(&w, &daily));
    }

    #[test]
    fn official_market_anti_cheat_rejects_absurd_fees() {
        let w = sample_world();
        let official = RoomRules::official_daily(29, 1, "2027-W01-BRA".into());
        let private = RoomRules::private_default();

        assert_eq!(validate_offer_fee(&w, &official, ClubId(1), PlayerId(0), 1_000_000), Err(OfferRejectReason::FeeTooLow));
        assert_eq!(validate_offer_fee(&w, &official, ClubId(1), PlayerId(0), 19_000_000), Err(OfferRejectReason::FeeTooHigh));
        assert_eq!(validate_offer_fee(&w, &official, ClubId(1), PlayerId(0), 10_000_000), Ok(()));
        assert_eq!(validate_offer_fee(&w, &private, ClubId(1), PlayerId(0), 1_000_000), Ok(()));
    }

    #[test]
    fn custom_club_rebrands_slot_and_stores_crest() {
        let mut w = sample_world();
        let spec = CustomClubSpec {
            name: "Atlético NeoFoot".into(),
            short_name: "ANF".into(),
            stadium_name: "Arena Neo".into(),
            colour1: "#112233".into(),
            colour2: "#eeeeee".into(),
            crest: CrestDesign { shape: 2, pattern: 3, colours: ["#112233".into(), "#eeeeee".into(), "#ffd700".into()], emblem: 1, stars: 2, text: "ANF".into(), text_style: 1 },
        };
        apply_custom_club(&mut w, ClubId(0), &spec, false);
        assert_eq!(w.club(ClubId(0)).name, "Atlético NeoFoot");
        assert_eq!(w.stadium(neofoot_model::ids::StadiumId(0)).name, "Arena Neo");
        assert!(w.mods.custom_crests.contains_key(&1));
    }

    #[test]
    fn official_ranking_rewards_overperforming_underdog_more_than_favorite() {
        let underdog_champ = weighted_official_score(1, 14, 20, true, true);
        let favorite_champ = weighted_official_score(1, 1, 20, true, true);
        assert!(underdog_champ > favorite_champ);

        let mut w = sample_world();
        w.coaches.push(Coach { club_id: Some(ClubId(0)), human: true, ..Default::default() });
        w.coaches.push(Coach { club_id: Some(ClubId(1)), human: true, ..Default::default() });
        w.clubs[1].stage_records.push(StageRecord { stage: Some(StageId(0)), games: 38, points: 78, wins: 24, losses: 8, goals_for: 62, goals_against: 30 });
        w.clubs[0].stage_records.push(StageRecord { stage: Some(StageId(0)), games: 38, points: 74, wins: 22, losses: 8, goals_for: 60, goals_against: 34 });
        w.stages.push(Stage {
            class: StageKind::League,
            clubs: vec![ClubId(1), ClubId(0)],
            ..Default::default()
        });
        let members = vec![
            Member { key: "a".into(), name: "Fav".into(), role: crate::protocol::Role::Host, coach: Some(CoachId(0)), online: true, ready: false, afk_streak: 0, auto_sub: AutoSubPlan::AssistantAuto, account_id: None },
            Member { key: "b".into(), name: "Underdog".into(), role: crate::protocol::Role::Player, coach: Some(CoachId(1)), online: true, ready: false, afk_streak: 0, auto_sub: AutoSubPlan::AssistantAuto, account_id: None },
        ];
        let podium = compute_podium(&w, &members, true);
        assert_eq!(podium.champion_club, "Clube 1");
        assert_eq!(podium.champion_coach.as_deref(), Some("Underdog"));
        assert_eq!(podium.rankings.len(), 2);
        assert!(podium.rankings[0].official_score > podium.rankings[1].official_score);
    }
}
