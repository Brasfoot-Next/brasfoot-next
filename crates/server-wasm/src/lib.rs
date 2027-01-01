//! Headless Rust simulation & multiplayer host kernel for Cloudflare Durable Objects
//! (`server/relay`): creates Official Weekly League careers, speaks the full `neofoot-online`
//! `Host` binary protocol (`PROTOCOL = 2`), handles club picks / Create-Your-Own-Club / transfers /
//! chat / ready / auto-sub, advances rounds on fixed Daily schedules or Lightning timers, runs
//! per-club systems for up to 20 human coaches, and computes final expectation-weighted podiums.

use std::cell::RefCell;
use std::collections::BTreeMap;

use neofoot_model::ids::{ClubId, MatchId, StageId};
use neofoot_model::options::GameOptions;
use neofoot_model::rng::RandomSource;
use neofoot_model::runtime::Runtime;
use neofoot_model::saved::StageKind;
use neofoot_model::world::World;
use neofoot_online::protocol::{Member, PeerId, Phase, PlayerKey, RoomState, ToHost};
use neofoot_online::rules::{
    ClubSelectionMode, CompetitionScope, RoomFormat, RoomPodium, RoomRules, apply_custom_club, compute_podium, season_limit_reached,
};
use neofoot_online::schedule::{next_round, rounds_left};
use neofoot_online::session::{Host, HostEvent, Out, Target};
use neofoot_online::sync::{decode as wire_decode, encode as wire_encode};
use neofoot_online::wire::{Assembler, frames as wire_frames};
use neofoot_persistence::native::{FORMAT_VERSION, SaveMeta, decode_save, encode_save};
use neofoot_simulation::Sim;
use neofoot_simulation::clubs::stage_record_numbers;
use neofoot_simulation::human::lineup::LineupScreen;
use neofoot_simulation::new_game::NewGame;
use neofoot_systems::ModSystems;
use neofoot_systems::config::{ModConfig, Switch};
use serde::{Deserialize, Serialize};

/// Summary emitted after a headless official round advances, used by the Cloudflare Worker for
/// persistence and Discord announcements.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoundOutcome {
    pub day: i32,
    pub season: i32,
    pub matches_played: usize,
    pub round_number: u32,
    pub finished: bool,
    pub podium: Option<RoomPodium>,
    pub evicted_keys: Vec<String>,
}

/// Serialized state persisted in Cloudflare Durable Object SQLite storage between wakeups.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedOfficialRoom {
    pub save_bytes: Vec<u8>,
    pub room: RoomState,
    pub career_id: String,
    pub version: u64,
    pub peers: BTreeMap<PeerId, PlayerKey>,
    pub banned: Vec<PlayerKey>,
    pub app_version: String,
    pub draw_counter: u64,
    pub next_frame_num: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateRoomRequest {
    pub code: String,
    pub title: String,
    pub week_id: String,
    pub country: i32,
    pub division: i32,
    pub format: String,
    #[serde(default)]
    pub create_own_club: bool,
    #[serde(default = "default_year")]
    pub year: i32,
    #[serde(default = "default_seed")]
    pub seed: i64,
    pub next_round_unix: Option<i64>,
}

fn default_year() -> i32 {
    2027
}

fn default_seed() -> i64 {
    42
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum KernelEvent {
    PeerMessage {
        peer: PeerId,
        frame: Vec<u8>,
        seed: i64,
        next_deadline_unix: Option<i64>,
    },
    PeerLeave {
        peer: PeerId,
    },
    RoundAlarm {
        seed: i64,
        next_deadline_unix: Option<i64>,
        /// The week of a league with fixed hours, which sets its own next hour.
        week: Option<Week>,
    },
    /// A league just created: its first hour, without playing.
    Schedule { week: Week },
}

/// Now and the end of the league's week (unix seconds).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Week {
    pub now: i64,
    pub end: i64,
}

/// Between two rounds of a season closed after its week ended.
const CLOSING_PAUSE: i64 = 5;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutFrame {
    /// `0` = broadcast to all connected peers; `> 0` = specific peer id.
    pub target: PeerId,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemberSummary {
    pub key: String,
    pub name: String,
    pub account_id: Option<String>,
    pub has_club: bool,
    pub club_name: Option<String>,
    pub position: Option<i32>,
    pub points: Option<i32>,
    pub online: bool,
    pub ready: bool,
}

/// A club's line in the table of the room's league.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StandingRow {
    pub club: String,
    /// The name of the human who coaches it.
    pub coach: Option<String>,
    pub points: i32,
    pub games: i32,
    pub wins: i32,
    pub draws: i32,
    pub losses: i32,
    pub goals_for: i32,
    pub goals_against: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KernelSummary {
    pub coaches: usize,
    pub phase: String,
    pub season: i32,
    pub round_number: u32,
    pub finished: bool,
    /// When the room's next round is played.
    pub next_round_unix: Option<i64>,
    pub podium: Option<RoomPodium>,
    pub evicted_keys: Vec<String>,
    pub members: Vec<MemberSummary>,
    /// The league's table, in order: one per group, or a single one.
    pub standings: Vec<Vec<StandingRow>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KernelResponse {
    pub state: Vec<u8>,
    pub out_frames: Vec<OutFrame>,
    pub summary: KernelSummary,
}

/// Builds a fresh official career from a datapack `.zip` buffer (e.g. `game.zip` or official
/// `neofoot-app/database` pack) and returns its compressed `.bfn` save bytes.
pub fn create_official_career(
    datapack_zip: &[u8],
    country: i32,
    scope: CompetitionScope,
    year: i32,
    seed: i64,
) -> Result<Vec<u8>, String> {
    let tree = neofoot_datapack::tree::MemTree::from_zip(datapack_zip).map_err(|e| format!("datapack zip: {e}"))?;
    let mut issues = Vec::new();
    let mut content = neofoot_datapack::read::read_content(&tree, &mut issues);
    if scope == CompetitionScope::LeagueOnly
        && let Some(country_slug) = neofoot_datapack::codes::country_code(country)
    {
        content.clubs.retain(|_, c| {
            c.data.as_ref().is_some_and(|d| d.country.eq_ignore_ascii_case(country_slug))
        });
        content.leagues.retain(|code, _| code.eq_ignore_ascii_case(country_slug));
        content.state_leagues.clear();
    }
    let (teams, configs, _states) = neofoot_datapack::database::to_templates(&content);
    let mut new_game = NewGame::new(teams, configs);
    for league in &mut new_game.leagues {
        league.selected = league.country == country;
    }
    if !new_game.leagues.iter().any(|l| l.selected)
        && let Some(first) = new_game.leagues.first_mut()
    {
        first.selected = true;
    }

    let mut options = GameOptions::default();
    if scope == CompetitionScope::LeagueOnly {
        options.plays_state = false;
        options.plays_regionals = false;
        options.plays_international_clubs = false;
        options.plays_all_national_teams = false;
    }

    let mut world = World::default();
    let mut runtime = Runtime::new(RandomSource::deterministic(seed));
    runtime.screens = false;
    let mut systems = ModSystems::new(official_config());
    {
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut systems, human: None };
        sim.start_new_world(&options);
        sim.create_world(&new_game, &options, year);
        sim.find_next_day();
    }
    systems.main_screen_tick(&mut world, &mut runtime);

    let meta = SaveMeta {
        format_version: FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        ..Default::default()
    };
    encode_save(&meta, &world).map_err(|e| format!("encode_save: {e:?}"))
}

/// Initializes a complete persisted Official Room ready for Cloudflare Durable Object storage.
pub fn create_official_room_state(datapack_zip: &[u8], req: &CreateRoomRequest) -> Result<Vec<u8>, String> {
    let save_bytes = create_official_career(
        datapack_zip,
        req.country,
        CompetitionScope::LeagueOnly,
        req.year,
        req.seed,
    )?;
    let (_meta, world): (SaveMeta, World) = decode_save(save_bytes.as_slice()).map_err(|e| format!("decode_save: {e:?}"))?;

    let mut rules = if req.format == "lightning" {
        RoomRules::official_lightning(req.country, req.division, req.week_id.clone())
    } else {
        RoomRules::official_daily(req.country, req.division, req.week_id.clone())
    };
    if req.create_own_club {
        rules.selection = ClubSelectionMode::CreateOwnClub { balanced_squad: true };
    }
    rules.use_lobby = false;

    let phase = Phase::Planning { deadline_unix: req.next_round_unix };
    let career_id = format!("official:{}:{}", req.week_id, req.code);
    let app_version = env!("CARGO_PKG_VERSION").to_owned();
    let host = Host::new_dedicated(&world, career_id.clone(), req.title.clone(), app_version.clone(), rules, phase);

    let peers = host.peers().clone();
    let draw_counter = host.draw_counter();
    let persisted = PersistedOfficialRoom {
        save_bytes,
        room: host.room,
        career_id,
        version: host.version,
        peers,
        banned: host.banned,
        app_version,
        draw_counter,
        next_frame_num: 1,
    };
    Ok(wire_encode(&persisted))
}

/// Processes a single WebSocket or Alarm event against a persisted Official Room state,
/// returning the updated compressed state, all binary protocol frames to send back to peers,
/// and a lightweight summary for Cloudflare Lobby / OfficialHub / Discord.
///
/// `account` is the one the relay checked for the message's sender. What his hello says he is
/// counts for nothing: anyone can write another player's id there.
pub fn handle_event(state_bytes: &[u8], event: KernelEvent, account: Option<String>) -> Result<KernelResponse, String> {
    let persisted: PersistedOfficialRoom = wire_decode(state_bytes)?;
    let (meta, mut world): (SaveMeta, World) =
        decode_save(persisted.save_bytes.as_slice()).map_err(|e| format!("decode_save: {e:?}"))?;
    let mut host = Host::restore_dedicated(
        &world,
        persisted.room,
        persisted.career_id.clone(),
        persisted.version,
        persisted.peers,
        persisted.banned,
        persisted.app_version.clone(),
        persisted.draw_counter,
    );
    if host.room.rules.is_scheduled_daily() {
        // rooms opened before the league was renamed
        host.room.name = host.room.name.replace(" Diária", " Semanal");
    }
    let mut next_frame_num = persisted.next_frame_num.max(1);
    let mut out_msgs: Vec<Out> = Vec::new();
    let mut evicted_keys: Vec<String> = Vec::new();
    let mut finished = host.room.phase.is_finished();
    let mut podium: Option<RoomPodium> = match &host.room.phase {
        Phase::Finished { podium } => Some(podium.clone()),
        _ => None,
    };

    match event {
        KernelEvent::PeerLeave { peer } => {
            ASSEMBLER.with(|a| a.borrow_mut().forget(peer));
            out_msgs.extend(host.left(peer));
        }
        KernelEvent::PeerMessage { peer, frame, seed, next_deadline_unix } => {
            let decoded: Option<Result<ToHost, String>> =
                ASSEMBLER.with(|a| a.borrow_mut().push::<ToHost>(peer, &frame));
            if let Some(Ok(mut msg)) = decoded {
                if let ToHost::Hello { account_id, .. } = &mut msg {
                    *account_id = account;
                }
                let (outs, host_event) = host.receive(&mut world, peer, msg, |w| {
                    let bytes = encode_save(&meta, w).unwrap_or_default();
                    let cfg = official_config().to_text();
                    (bytes, cfg)
                });
                out_msgs.extend(outs);

                if let Some(ev) = host_event {
                    handle_host_event(&mut world, &mut host, ev, seed, &mut out_msgs);
                }

                // Lightning plays as soon as everyone online is ready; the weekly league only on
                // its hours (`RoundAlarm`), no matter who is ready.
                if host.room.phase.is_planning()
                    && host.room.coaches_online().count() >= 1
                    && host.room.advances_when_ready()
                {
                    let (evicted, fin, pod) =
                        run_round_on_host(&mut world, &mut host, seed, next_deadline_unix, &mut out_msgs);
                    evicted_keys.extend(evicted);
                    finished = fin;
                    if pod.is_some() {
                        podium = pod;
                    }
                }
            }
        }
        KernelEvent::Schedule { week } => out_msgs.extend(schedule(&world, &mut host, week)),
        KernelEvent::RoundAlarm { seed, next_deadline_unix, week } => {
            if !host.room.phase.is_finished() {
                let closing = week.is_some_and(|w| w.now >= w.end);
                if closing {
                    // the week is over: the rounds left are played one after the other, and the
                    // assistant picks for who is away without counting it as AFK
                    for m in &mut host.room.members {
                        m.ready = m.coach.is_some();
                    }
                }
                if closing && (host.room.coach_count() == 0 || host.room.round_number == 0) {
                    // nobody played this league: it closes with no podium
                    out_msgs.extend(host.finish_room(&world).1);
                    finished = true;
                } else if host.room.coach_count() >= 1 && host.room.plays_on_time() {
                    let (evicted, fin, pod) =
                        run_round_on_host(&mut world, &mut host, seed, next_deadline_unix, &mut out_msgs);
                    evicted_keys.extend(evicted);
                    finished = fin;
                    if pod.is_some() {
                        podium = pod;
                    }
                } else {
                    // No coaches joined yet, or nobody set a team for this hour: the round waits
                    // for the next one, and nobody counts as AFK for it.
                    out_msgs.extend(host.set_phase(Phase::Planning { deadline_unix: next_deadline_unix }));
                }
                if let Some(week) = week
                    && !host.room.phase.is_finished()
                {
                    out_msgs.extend(schedule(&world, &mut host, week));
                }
            }
        }
    }

    let mut out_frames = Vec::new();
    for (target, msg) in out_msgs {
        let tgt = match target {
            Target::All => 0,
            Target::Peer(p) => p,
        };
        let pieces = wire_frames(&msg, next_frame_num);
        next_frame_num = next_frame_num.wrapping_add(1).max(1);
        for bytes in pieces {
            out_frames.push(OutFrame { target: tgt, bytes });
        }
    }

    let save_bytes = encode_save(&meta, &world).map_err(|e| format!("encode_save: {e:?}"))?;
    let live_table = compute_podium(&world, &host.room.members, host.room.rules.official);
    let standings = league_standings(&world, &host.room.members, &host.room.rules);
    let summary = KernelSummary {
        coaches: host.room.coach_count(),
        phase: match host.room.phase {
            Phase::Lobby => "lobby".into(),
            Phase::Planning { .. } | Phase::Simulating { .. } | Phase::Round => "planning".into(),
            Phase::Finished { .. } => "finished".into(),
        },
        season: world.season(),
        round_number: host.room.round_number,
        finished,
        next_round_unix: host.room.phase.deadline_unix(),
        podium,
        evicted_keys,
        members: host
            .room
            .members
            .iter()
            .map(|m| {
                let club_name = m
                    .coach
                    .and_then(|cid| world.coaches.get(cid.index()))
                    .and_then(|c| c.club_id)
                    .and_then(|cid| world.clubs.get(cid.index()))
                    .map(|c| c.name.clone());
                let row = live_table.rankings.iter().find(|r| r.key == m.key);
                MemberSummary {
                    key: m.key.clone(),
                    name: m.name.clone(),
                    account_id: m.account_id.clone(),
                    has_club: m.coach.is_some(),
                    club_name: club_name.or_else(|| row.map(|r| r.club_name.clone())),
                    position: row.map(|r| r.position),
                    points: row.map(|r| r.points),
                    online: m.online,
                    ready: m.ready,
                }
            })
            .collect(),
        standings,
    };

    let peers = host.peers().clone();
    let draw_counter = host.draw_counter();
    let updated = PersistedOfficialRoom {
        save_bytes,
        room: host.room,
        career_id: persisted.career_id,
        version: host.version,
        peers,
        banned: host.banned,
        app_version: persisted.app_version,
        draw_counter,
        next_frame_num,
    };

    Ok(KernelResponse {
        state: wire_encode(&updated),
        out_frames,
        summary,
    })
}

/// The tables of the league the room is about: the division its clubs are picked from.
fn league_standings(world: &World, members: &[Member], rules: &RoomRules) -> Vec<Vec<StandingRow>> {
    let filter = &rules.club_filter;
    let of_the_room = |c: ClubId| {
        let club = world.club(c);
        filter.countries.first().is_none_or(|&x| club.country == x) && filter.divisions.first().is_none_or(|&x| club.division == x)
    };
    let Some((i, stage)) = world.stages.iter().enumerate().find(|(_, s)| s.class == StageKind::League && s.clubs.first().is_some_and(|&c| of_the_room(c))) else {
        return Vec::new();
    };
    let id = StageId(i as u32);
    let table = |clubs: &[ClubId]| {
        let mut clubs = clubs.to_vec();
        clubs.sort_by(|&a, &b| neofoot_simulation::sorting::standings(world, id, a, b));
        clubs
            .into_iter()
            .map(|c| {
                let [points, games, wins, draws, losses, goals_for, goals_against, _] = stage_record_numbers(world, c, id);
                let coach = members.iter().find(|m| m.coach.and_then(|x| world.coaches.get(x.index())).is_some_and(|x| x.club_id == Some(c)));
                StandingRow { club: world.club(c).name.clone(), coach: coach.map(|m| m.name.clone()), points, games, wins, draws, losses, goals_for, goals_against }
            })
            .collect()
    };
    if stage.groups.is_empty() { vec![table(&stage.clubs)] } else { stage.groups.iter().map(|g| table(&g.clubs)).collect() }
}

/// The next hour of a league with fixed hours, so that every round left fits its week.
fn schedule(world: &World, host: &mut Host, week: Week) -> Vec<Out> {
    let at = if week.now >= week.end {
        week.now + CLOSING_PAUSE
    } else {
        let next = next_round(week.now, week.end, rounds_left(world, &host.room.rules));
        if let RoomFormat::DailyLeague { rounds_per_day, .. } = &mut host.room.rules.format {
            *rounds_per_day = next.per_day;
        }
        // AFK is a whole day of rounds, however many the day has
        host.room.rules.afk_evict_rounds = next.per_day.max(5);
        next.at
    };
    host.set_phase(Phase::Planning { deadline_unix: Some(at) })
}

fn handle_host_event(
    world: &mut World,
    host: &mut Host,
    event: HostEvent,
    seed: i64,
    out_msgs: &mut Vec<Out>,
) {
    if let HostEvent::TakeClub { key, club, coach_name, nationality, custom_club } = event {
        if let Some(spec) = custom_club {
            let balanced = matches!(
                host.room.rules.selection,
                ClubSelectionMode::CreateOwnClub { balanced_squad: true }
            );
            apply_custom_club(world, club, &spec, balanced);
        }
        let mut runtime = Runtime::new(RandomSource::deterministic(seed));
        runtime.screens = false;
        let mut systems = ModSystems::new(official_config());
        {
            let mut sim = Sim { world, runtime: &mut runtime, hooks: &mut systems, human: None };
            if sim.world.game.season <= 1 {
                let cash = sim.starting_cash(club);
                sim.world.club_mut(club).cash = cash;
            }
            sim.hire_new_human_coach(club, &coach_name, nationality);
        }
        if let Some(&coach) = world.game.human_coaches.last() {
            out_msgs.extend(host.assign(world, &key, coach));
        }
    }
}

fn run_round_on_host(
    world: &mut World,
    host: &mut Host,
    seed: i64,
    next_deadline_unix: Option<i64>,
    out_msgs: &mut Vec<Out>,
) -> (Vec<String>, bool, Option<RoomPodium>) {
    let (evicted, ev_outs) = host.record_round_readiness(world);
    out_msgs.extend(ev_outs);
    let evicted_keys: Vec<String> = evicted.into_iter().map(|(k, _, _)| k).collect();

    let mut runtime = Runtime::new(RandomSource::deterministic(seed));
    runtime.screens = false;
    let mut systems = ModSystems::new(official_config());
    simulate_one_matchday(world, &mut runtime, &mut systems);

    if let Some(diff) = host.flush(world) {
        out_msgs.push(diff);
    }

    if season_limit_reached(world, &host.room.rules) {
        let (podium, fin_outs) = host.finish_room(world);
        out_msgs.extend(fin_outs);
        (evicted_keys, true, Some(podium))
    } else {
        out_msgs.extend(host.set_phase(Phase::Planning { deadline_unix: next_deadline_unix }));
        (evicted_keys, false, None)
    }
}

/// Not in the original, where the board sacks a human coach too: in an official room he would
/// have no club, and no podium, until the week ends. Only being AFK takes his club.
fn keep_human_coaches(world: &mut World) {
    /// Far enough from the 10 that costs the job for one bad day not to reach it.
    const SAFE: i32 = 40;
    for id in world.game.human_coaches.clone() {
        let coach = world.coach_mut(id);
        coach.board_confidence = coach.board_confidence.max(SAFE as _);
    }
}

fn simulate_one_matchday(world: &mut World, runtime: &mut Runtime, systems: &mut ModSystems) -> usize {
    let mut matches_played = 0usize;
    for _ in 0..45 {
        if world.game.season_over {
            break;
        }
        keep_human_coaches(world);
        if today_has_human_match(world) {
            for (club, m) in unconfirmed_human_matches(world) {
                auto_lineup(world, runtime, club, m);
            }
            let day_idx = world.game.day.max(0) as usize;
            matches_played = world.game.days.get(day_idx).map_or(0, |d| d.matches.len());
            {
                let mut sim = Sim { world, runtime, hooks: systems, human: None };
                sim.play_human_day();
            }
            systems.main_screen_tick(world, runtime);
            finish_season(world, runtime, systems);
            break;
        }

        let day_idx = world.game.day.max(0) as usize;
        matches_played += world.game.days.get(day_idx).map_or(0, |d| d.matches.len());
        {
            let mut sim = Sim { world, runtime, hooks: systems, human: None };
            sim.advance();
        }
        systems.main_screen_tick(world, runtime);
    }
    matches_played
}

/// After the humans' last match the season runs to its end, so that no round is left with
/// nothing to play. A match drawn on the way (the cup) stops it.
fn finish_season(world: &mut World, runtime: &mut Runtime, systems: &mut ModSystems) {
    let human_match_ahead = |w: &World| {
        w.game.days.iter().skip(w.game.day.max(0) as usize).flat_map(|d| &d.matches).any(|&m| {
            let g = w.game_match(m);
            !g.played && [g.home, g.away].into_iter().flatten().any(|c| w.club(c).human)
        })
    };
    for _ in 0..400 {
        if world.game.season_over || human_match_ahead(world) {
            return;
        }
        keep_human_coaches(world);
        Sim { world, runtime, hooks: systems, human: None }.advance();
        systems.main_screen_tick(world, runtime);
    }
}

/// Advances one full official matchday round headlessly (standalone helper & benchmark).
pub fn advance_official_round(
    save_bytes: &[u8],
    room: &mut RoomState,
    rules: &RoomRules,
    seed: i64,
) -> Result<(Vec<u8>, RoundOutcome), String> {
    let (meta, mut world): (SaveMeta, World) = decode_save(save_bytes).map_err(|e| format!("decode_save: {e:?}"))?;
    let mut runtime = Runtime::new(RandomSource::deterministic(seed));
    runtime.screens = false;
    let mut systems = ModSystems::new(official_config());

    let mut evicted_keys = Vec::new();
    let limit = rules.afk_evict_rounds;
    for m in &mut room.members {
        let Some(coach_id) = m.coach else { continue };
        if m.ready {
            m.afk_streak = 0;
            continue;
        }
        if limit > 0 {
            m.afk_streak = m.afk_streak.saturating_add(1);
            if m.afk_streak >= limit {
                if let Some(club_id) = world.coaches.get(coach_id.index()).and_then(|c| c.club_id) {
                    if let Some(c) = world.clubs.get_mut(club_id.index()) {
                        c.human = false;
                    }
                    if let Some(co) = world.coaches.get_mut(coach_id.index()) {
                        co.human = false;
                        co.club_id = None;
                    }
                    world.game.human_coaches.retain(|&c| c != coach_id);
                    world.game.human_clubs.retain(|&c| c != club_id);
                }
                m.coach = None;
                m.afk_streak = 0;
                m.ready = false;
                evicted_keys.push(m.key.clone());
            }
        }
    }

    let matches_played = simulate_one_matchday(&mut world, &mut runtime, &mut systems);

    room.round_number += 1;
    for m in &mut room.members {
        m.ready = false;
    }

    let finished = season_limit_reached(&world, rules);
    let podium = if finished {
        let p = compute_podium(&world, &room.members, rules.official);
        room.phase = Phase::Finished { podium: p.clone() };
        Some(p)
    } else {
        None
    };

    let out_bytes = encode_save(&meta, &world).map_err(|e| format!("encode_save: {e:?}"))?;
    let outcome = RoundOutcome {
        day: world.game.day,
        season: world.season(),
        matches_played,
        round_number: room.round_number,
        finished,
        podium,
        evicted_keys,
    };
    Ok((out_bytes, outcome))
}

fn official_config() -> ModConfig {
    let mut cfg = ModConfig::default();
    cfg.set(Switch::SmartAi, true);
    cfg
}

fn unconfirmed_human_matches(world: &World) -> Vec<(ClubId, MatchId)> {
    let mut out = Vec::new();
    let Some(day) = world.game.days.get(world.game.day.max(0) as usize) else { return out };
    for &m in &day.matches {
        let g = world.game_match(m);
        if g.played {
            continue;
        }
        for (cid, played) in [(g.home, &g.home_played), (g.away, &g.away_played)] {
            if let Some(cid) = cid
                && world.club(cid).human
                && (!world.club(cid).lineup_set || played.is_empty())
            {
                out.push((cid, m));
            }
        }
    }
    out
}

fn today_has_human_match(world: &World) -> bool {
    let Some(day) = world.game.days.get(world.game.day.max(0) as usize) else { return false };
    day.matches.iter().any(|&m| {
        let g = world.game_match(m);
        !g.played && [g.home, g.away].into_iter().flatten().any(|cid| world.club(cid).human)
    })
}

fn auto_lineup(world: &mut World, runtime: &mut Runtime, club: ClubId, m: MatchId) {
    let screen = LineupScreen::open(world, club, m);
    if screen.confirm(world).is_ok() {
        return;
    }
    let side = if world.game_match(m).home == Some(club) { 0 } else { 1 };
    let prev = world.mods.smart_ai;
    world.mods.smart_ai = true;
    neofoot_engine::lineup::pick_ai_lineup(world, runtime, club, Some(m), side, -1, false);
    world.mods.smart_ai = prev;
    world.club_mut(club).lineup_set = true;
}

// ---------------------------------------------------------------------------
// Zero-dependency C-ABI WASM exports for Cloudflare Durable Objects
// ---------------------------------------------------------------------------

thread_local! {
    static LAST_RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ASSEMBLER: RefCell<Assembler> = RefCell::new(Assembler::default());
}

fn store_result(bytes: Vec<u8>) {
    LAST_RESULT.with(|r| *r.borrow_mut() = bytes);
}

#[unsafe(no_mangle)]
pub extern "C" fn neofoot_server_protocol() -> u32 {
    neofoot_online::protocol::PROTOCOL
}

#[unsafe(no_mangle)]
pub extern "C" fn wasm_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wasm_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        unsafe {
            let _ = Vec::from_raw_parts(ptr, 0, len);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn wasm_result_ptr() -> *const u8 {
    LAST_RESULT.with(|r| r.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn wasm_result_len() -> usize {
    LAST_RESULT.with(|r| r.borrow().len())
}

/// Creates a new persisted Official Room state from `datapack_zip` + JSON `CreateRoomRequest`.
/// Returns `0` on success (raw persisted state bytes in `LAST_RESULT`), `1` on error (UTF-8 message).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wasm_create_room(
    datapack_ptr: *const u8,
    datapack_len: usize,
    req_ptr: *const u8,
    req_len: usize,
) -> i32 {
    let datapack = unsafe { std::slice::from_raw_parts(datapack_ptr, datapack_len) };
    let req_bytes = unsafe { std::slice::from_raw_parts(req_ptr, req_len) };
    let req: CreateRoomRequest = match serde_json::from_slice(req_bytes) {
        Ok(r) => r,
        Err(e) => {
            store_result(format!("invalid CreateRoomRequest json: {e}").into_bytes());
            return 1;
        }
    };
    match create_official_room_state(datapack, &req) {
        Ok(state) => {
            store_result(state);
            0
        }
        Err(e) => {
            store_result(e.into_bytes());
            1
        }
    }
}

/// Encodes `KernelResponse` in a compact binary envelope for Cloudflare Workers:
/// `[state_len: u32 LE][state_bytes][frame_count: u32 LE]([target: u32 LE][len: u32 LE][bytes])* [summary_len: u32 LE][summary_json]`
fn encode_kernel_response_bin(resp: &KernelResponse) -> Result<Vec<u8>, String> {
    let summary_json = serde_json::to_vec(&resp.summary).map_err(|e| format!("encode summary: {e}"))?;
    let frames_bytes: usize = resp.out_frames.iter().map(|f| 8 + f.bytes.len()).sum();
    let mut out = Vec::with_capacity(12 + resp.state.len() + frames_bytes + summary_json.len());
    out.extend_from_slice(&(resp.state.len() as u32).to_le_bytes());
    out.extend_from_slice(&resp.state);
    out.extend_from_slice(&(resp.out_frames.len() as u32).to_le_bytes());
    for f in &resp.out_frames {
        out.extend_from_slice(&f.target.to_le_bytes());
        out.extend_from_slice(&(f.bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&f.bytes);
    }
    out.extend_from_slice(&(summary_json.len() as u32).to_le_bytes());
    out.extend_from_slice(&summary_json);
    Ok(out)
}

#[derive(Deserialize)]
struct WasmEventHeader {
    kind: String,
    #[serde(default)]
    peer: PeerId,
    #[serde(default = "default_seed")]
    seed: i64,
    #[serde(default)]
    next_deadline_unix: Option<i64>,
    #[serde(default)]
    week: Option<Week>,
    #[serde(default)]
    account: Option<String>,
}

/// Processes a `WasmEventHeader` (JSON) + optional raw binary `frame` against a persisted room state.
/// Returns `0` on success (compact binary envelope in `LAST_RESULT`), `1` on error (UTF-8 string).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wasm_handle_event(
    state_ptr: *const u8,
    state_len: usize,
    ev_ptr: *const u8,
    ev_len: usize,
    frame_ptr: *const u8,
    frame_len: usize,
) -> i32 {
    let state = unsafe { std::slice::from_raw_parts(state_ptr, state_len) };
    let ev_bytes = unsafe { std::slice::from_raw_parts(ev_ptr, ev_len) };
    let frame = if frame_ptr.is_null() || frame_len == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(frame_ptr, frame_len) }.to_vec()
    };
    let hdr: WasmEventHeader = match serde_json::from_slice(ev_bytes) {
        Ok(h) => h,
        Err(e) => {
            store_result(format!("invalid WasmEventHeader json: {e}").into_bytes());
            return 1;
        }
    };
    let event = match hdr.kind.as_str() {
        "PeerMessage" => KernelEvent::PeerMessage {
            peer: hdr.peer,
            frame,
            seed: hdr.seed,
            next_deadline_unix: hdr.next_deadline_unix,
        },
        "PeerLeave" => KernelEvent::PeerLeave { peer: hdr.peer },
        "RoundAlarm" => KernelEvent::RoundAlarm {
            seed: hdr.seed,
            next_deadline_unix: hdr.next_deadline_unix,
            week: hdr.week,
        },
        "Schedule" if let Some(week) = hdr.week => KernelEvent::Schedule { week },
        other => {
            store_result(format!("unknown event kind: {other}").into_bytes());
            return 1;
        }
    };
    match handle_event(state, event, hdr.account).and_then(|resp| encode_kernel_response_bin(&resp)) {
        Ok(bin) => {
            store_result(bin);
            0
        }
        Err(e) => {
            store_result(e.into_bytes());
            1
        }
    }
}

/// The tests' relay: every account it hears is a checked one.
#[cfg(test)]
fn handle_official_event(state: &[u8], event: KernelEvent) -> Result<KernelResponse, String> {
    let account = match &event {
        KernelEvent::PeerMessage { frame, .. } => match Assembler::default().push::<ToHost>(0, frame) {
            Some(Ok(ToHost::Hello { account_id, .. })) => account_id,
            _ => None,
        },
        _ => None,
    };
    handle_event(state, event, account)
}

#[cfg(test)]
mod tests {
    use super::*;
    use neofoot_online::protocol::ToPeer;
    use neofoot_online::rules::eligible_clubs;
    use std::time::Instant;

    fn load_test_official_db() -> Option<Vec<u8>> {
        let zip_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../server/relay/src/assets/official-db.zip");
        std::fs::read(&zip_path).ok()
    }

    #[test]
    fn official_room_fits_cloudflare_do_budget() {
        let Some(zip_bytes) = load_test_official_db() else { return };

        let t0 = Instant::now();
        let save = create_official_career(&zip_bytes, 29, CompetitionScope::LeagueOnly, 2027, 42).expect("create career");
        let create_ms = t0.elapsed().as_millis();
        assert!(save.len() < 4 * 1024 * 1024, "save too large for DO: {} bytes", save.len());

        let rules = RoomRules::official_daily(29, 1, "2027-W01-BRA".into());
        let mut room = RoomState {
            name: "Brasileirão Série A #1".into(),
            members: Vec::new(),
            phase: Phase::Planning { deadline_unix: None },
            rules: rules.clone(),
            round_number: 0,
        };

        let t1 = Instant::now();
        let (save2, outcome) = advance_official_round(&save, &mut room, &rules, 43).expect("advance round");
        let step_ms = t1.elapsed().as_millis();

        assert_eq!(outcome.round_number, 1);
        assert!(save2.len() < 4 * 1024 * 1024);
        println!(
            "Cloudflare DO benchmark: save={} KB, create={} ms, round_step={} ms, matches={}",
            save.len() / 1024,
            create_ms,
            step_ms,
            outcome.matches_played
        );
    }

    #[test]
    fn full_dedicated_host_protocol_flow() {
        let Some(zip_bytes) = load_test_official_db() else { return };

        let req = CreateRoomRequest {
            code: "KZ33RP".into(),
            title: "Liga Profesional Argentina Diária #1".into(),
            week_id: "2026-W53-ARG".into(),
            country: 11,
            division: 1,
            format: "daily".into(),
            create_own_club: false,
            year: 2027,
            seed: 99,
            next_round_unix: Some(1_800_000_000),
        };
        let state0 = create_official_room_state(&zip_bytes, &req).expect("create room state");
        assert!(state0.len() < 4 * 1024 * 1024, "persisted room too big: {} bytes", state0.len());

        // 1. Player sends Hello with official account
        let hello = ToHost::Hello {
            key: "player-key-00000001".into(),
            name: "Pedro".into(),
            protocol: neofoot_online::protocol::PROTOCOL,
            app_version: "0.3.1".into(),
            copy: None,
            account_id: Some("email:abc12345".into()),
        };
        let hello_frames = wire_frames(&hello, 1);
        assert_eq!(hello_frames.len(), 1);

        let res1 = handle_official_event(
            &state0,
            KernelEvent::PeerMessage {
                peer: 2,
                frame: hello_frames[0].clone(),
                seed: 100,
                next_deadline_unix: Some(1_800_010_800),
            },
        )
        .expect("handle hello");

        // Verify server replied with ToPeer::World + ToPeer::Room
        let mut client_asm = Assembler::default();
        let mut got_world = false;
        let mut world_from_wire: Option<World> = None;
        let mut room_from_wire: Option<RoomState> = None;
        for f in &res1.out_frames {
            if let Some(Ok(msg)) = client_asm.push::<ToPeer>(1, &f.bytes) {
                match msg {
                    ToPeer::World { save, room, .. } => {
                        got_world = true;
                        let (_, w) = decode_save(save.as_slice()).expect("decode wire save");
                        world_from_wire = Some(w);
                        room_from_wire = Some(room);
                    }
                    ToPeer::Room(r) => room_from_wire = Some(r),
                    _ => {}
                }
            }
        }
        assert!(got_world, "expected ToPeer::World after Hello");
        let w = world_from_wire.expect("world");
        let r = room_from_wire.expect("room");
        let pool = eligible_clubs(&w, &r.rules);
        assert!(!pool.is_empty(), "expected eligible Argentine clubs");
        let squad_len = w.players.iter().filter(|p| p.club == Some(pool[0])).count();
        assert!(squad_len >= 15, "expected full squad from squad.csv, got only {squad_len} players");
        println!("Official room verified: club={} squad={} players", w.club(pool[0]).name, squad_len);

        // 2. Player picks a club
        let take = ToHost::TakeClub {
            club: Some(pool[0]),
            coach_name: "Pedro".into(),
            nationality: 29,
            custom_club: None,
        };
        let take_frame = wire_frames(&take, 2).pop().unwrap();
        let res2 = handle_official_event(
            &res1.state,
            KernelEvent::PeerMessage {
                peer: 2,
                frame: take_frame,
                seed: 101,
                next_deadline_unix: Some(1_800_010_800),
            },
        )
        .expect("handle take club");
        assert_eq!(res2.summary.coaches, 1);

        // 3. The hour comes with no team set: the round is not played and nobody is AFK
        let skipped = handle_official_event(&res2.state, KernelEvent::RoundAlarm { week: None, seed: 7, next_deadline_unix: Some(1_800_021_600) }).expect("empty hour");
        assert_eq!(skipped.summary.round_number, 0);
        assert_eq!(skipped.summary.coaches, 1);

        // 4. The only coach sets his team: queued, but nothing is played before the hour
        let ready = ToHost::Ready(true);
        let ready_frame = wire_frames(&ready, 3).pop().unwrap();
        let res3 = handle_official_event(
            &res2.state,
            KernelEvent::PeerMessage {
                peer: 2,
                frame: ready_frame,
                seed: 102,
                next_deadline_unix: Some(1_800_021_600),
            },
        )
        .expect("handle ready");
        assert_eq!(res3.summary.round_number, 0, "a ready coach must not play before the hour");
        assert!(res3.summary.members[0].ready);

        // 5. He closes the game and stays queued; the hour plays the round and empties the queue
        let away = handle_official_event(&res3.state, KernelEvent::PeerLeave { peer: 2 }).expect("leave");
        assert!(away.summary.members[0].ready && !away.summary.members[0].online);
        let played = handle_official_event(&away.state, KernelEvent::RoundAlarm { week: None, seed: 103, next_deadline_unix: Some(1_800_032_400) }).expect("the hour");
        assert_eq!(played.summary.round_number, 1);
        assert!(!played.summary.members[0].ready);

        // 6. Another device, another key, the same account: the club and the whole career
        let hello = ToHost::Hello {
            key: "another-device-key-0001".into(),
            name: "Pedro".into(),
            protocol: neofoot_online::protocol::PROTOCOL,
            app_version: "0.3.1".into(),
            copy: None,
            account_id: Some("email:abc12345".into()),
        };
        let back = handle_official_event(
            &played.state,
            KernelEvent::PeerMessage { peer: 3, frame: wire_frames(&hello, 1).pop().unwrap(), seed: 104, next_deadline_unix: None },
        )
        .expect("hello again");
        assert_eq!(back.summary.coaches, 1);
        let mut asm = Assembler::default();
        let world = back
            .out_frames
            .iter()
            .filter_map(|f| asm.push::<ToPeer>(1, &f.bytes))
            .find_map(|m| if let Ok(ToPeer::World { save, .. }) = m { Some(decode_save::<World>(save.as_slice()).unwrap().1) } else { None })
            .expect("the whole career");
        let member = back.summary.members.iter().find(|m| m.key == "another-device-key-0001").expect("the same member");
        assert!(member.has_club);
        let results = |w: &World| w.matches.iter().filter(|g| g.played).count();
        assert!(results(&world) > 0, "the results of every club come with the career");
        println!("after the round: day={} human match today={} pre_season={}", world.game.day, today_has_human_match(&world), world.mods.pre_season.is_some());
    }

    #[test]
    fn nobody_enters_as_someone_else() {
        let Some(zip) = load_test_official_db() else { return };
        let req: CreateRoomRequest = serde_json::from_str(r#"{"code":"ABCDEF","title":"Liga","week_id":"w","country":3,"division":1,"format":"daily","next_round_unix":null}"#).unwrap();
        let hello = |key: &str, claims: &str| ToHost::Hello { key: key.into(), name: "X".into(), protocol: neofoot_online::protocol::PROTOCOL, app_version: "0.3.0".into(), copy: None, account_id: Some(claims.into()) };
        let send = |state: &[u8], peer: PeerId, msg: &ToHost, account: Option<&str>| {
            let frame = wire_frames(msg, 1).pop().unwrap();
            handle_event(state, KernelEvent::PeerMessage { peer, frame, seed: 1, next_deadline_unix: None }, account.map(str::to_owned)).unwrap()
        };
        let state = create_official_room_state(&zip, &req).unwrap();
        let ana = send(&state, 2, &hello("ana-key-0123456789", "discord:1"), Some("discord:1"));
        let ana = send(&ana.state, 2, &ToHost::TakeClub { club: None, coach_name: "Ana".into(), nationality: 29, custom_club: None }, Some("discord:1"));
        assert_eq!(ana.summary.coaches, 1);
        let owner = |r: &KernelResponse| r.summary.members.iter().find(|m| m.has_club).map(|m| (m.key.clone(), m.account_id.clone())).unwrap();
        let hers = ("ana-key-0123456789".to_owned(), Some("discord:1".to_owned()));

        // her id with no token, her id with another account's token, and her key (every player
        // of the room sees it) with another account's token
        for (key, account) in [("thief-key-012345678", None), ("thief-key-012345678", Some("discord:2")), ("ana-key-0123456789", None), ("ana-key-0123456789", Some("discord:2"))] {
            let r = send(&ana.state, 3, &hello(key, "discord:1"), account);
            assert_eq!(owner(&r), hers, "{key} {account:?}");
            let r = send(&r.state, 3, &ToHost::Ready(true), account);
            assert!(!r.summary.members.iter().any(|m| m.has_club && m.ready), "{key} {account:?} plays for her");
        }

        // someone else on her computer, with her away: his own place, and hers waits for her
        let away = handle_event(&ana.state, KernelEvent::PeerLeave { peer: 2 }, None).unwrap();
        let other = send(&away.state, 3, &hello("ana-key-0123456789", "discord:2"), Some("discord:2"));
        assert_eq!(other.summary.members.len(), 2);
        assert_eq!(owner(&other).1, hers.1);
        let back = send(&other.state, 4, &hello("new-key-0123456789", "discord:1"), Some("discord:1"));
        assert_eq!(owner(&back), ("new-key-0123456789".to_owned(), hers.1.clone()));
    }

    #[test]
    fn stress_test_20_coaches_full_season_growth() {
        let Some(zip_bytes) = load_test_official_db() else { return };
        let req = CreateRoomRequest {
            code: "STRESS".into(),
            title: "Liga Profesional Argentina Stress 20".into(),
            week_id: "2026-W53-ARG".into(),
            country: 11,
            division: 1,
            format: "daily".into(),
            create_own_club: false,
            year: 2027,
            seed: 777,
            next_round_unix: Some(1_800_000_000),
        };
        let mut state = create_official_room_state(&zip_bytes, &req).expect("create");
        let start_kb = state.len() / 1024;

        // First peer fetches World to list 20 eligible clubs
        let hello0 = ToHost::Hello {
            key: "stress-coach-key-00000".into(),
            name: "Coach0".into(),
            protocol: neofoot_online::protocol::PROTOCOL,
            app_version: "0.3.0".into(),
            copy: None,
            account_id: Some("discord:1000".into()),
        };
        let res0 = handle_official_event(
            &state,
            KernelEvent::PeerMessage { peer: 2, frame: wire_frames(&hello0, 1).pop().unwrap(), seed: 1, next_deadline_unix: Some(1_800_010_800) },
        )
        .expect("hello0");
        state = res0.state;
        let mut asm = Assembler::default();
        let mut clubs = Vec::new();
        for f in &res0.out_frames {
            if let Some(Ok(ToPeer::World { save, room, .. })) = asm.push::<ToPeer>(1, &f.bytes) {
                let (_, w) = decode_save(save.as_slice()).unwrap();
                clubs = eligible_clubs(&w, &room.rules);
            }
        }
        let n_coaches = clubs.len().min(20);
        assert!(n_coaches >= 20, "expected >= 20 eligible clubs, got {n_coaches}");

        // Join and assign all 20 human coaches
        for i in 0..n_coaches {
            let peer = (i as u32) + 2;
            if i > 0 {
                let hello = ToHost::Hello {
                    key: format!("stress-coach-key-{i:05}"),
                    name: format!("Coach{i}"),
                    protocol: neofoot_online::protocol::PROTOCOL,
                    app_version: "0.3.0".into(),
                    copy: None,
                    account_id: Some(format!("discord:{}", 1000 + i)),
                };
                state = handle_official_event(
                    &state,
                    KernelEvent::PeerMessage { peer, frame: wire_frames(&hello, 1).pop().unwrap(), seed: 10 + i as i64, next_deadline_unix: Some(1_800_010_800) },
                )
                .expect("hello")
                .state;
            }
            let take = ToHost::TakeClub { club: Some(clubs[i]), coach_name: format!("Coach{i}"), nationality: 29, custom_club: None };
            state = handle_official_event(
                &state,
                KernelEvent::PeerMessage { peer, frame: wire_frames(&take, 2).pop().unwrap(), seed: 50 + i as i64, next_deadline_unix: Some(1_800_010_800) },
            )
            .expect("take")
            .state;
        }

        // Simulate full season keeping ALL 20 coaches active through the entire season!
        let mut max_kb = start_kb;
        let mut rounds = 0;
        let mut finished = false;
        for step in 1..=80 {
            // Someone sets his team every round, or it is not played; every 4th round all 20
            // do, so nobody gets AFK-evicted
            {
                for i in 0..(if step % 4 == 1 { n_coaches } else { 1 }) {
                    let peer = (i as u32) + 2;
                    let ready = ToHost::Ready(true);
                    let r = handle_official_event(
                        &state,
                        KernelEvent::PeerMessage {
                            peer,
                            frame: wire_frames(&ready, (step * 100 + i as i64) as u32).pop().unwrap(),
                            seed: 1000 + step * 30 + i as i64,
                            next_deadline_unix: Some(1_800_010_800 + step * 10_800),
                        },
                    )
                    .expect("ready");
                    state = r.state;
                    assert_eq!(r.summary.round_number, rounds, "ready played a round before the hour");
                }
            }
            let t0 = Instant::now();
            let res = handle_official_event(
                &state,
                KernelEvent::RoundAlarm {
                    week: None,
                    seed: 2000 + step,
                    next_deadline_unix: Some(1_800_010_800 + step * 10_800),
                },
            )
            .expect("round alarm");
            let ms = t0.elapsed().as_millis();
            state = res.state;
            let kb = state.len() / 1024;
            max_kb = max_kb.max(kb);
            rounds = res.summary.round_number;
            if step == 2 || step == 20 || step == 40 || res.summary.finished {
                println!(
                    "20-coach ACTIVE round={rounds}: state={kb} KB, step={ms} ms, coaches={}, finished={}",
                    res.summary.coaches, res.summary.finished
                );
            }
            if res.summary.finished {
                finished = true;
                let pod = res.summary.podium.as_ref().expect("podium");
                println!(
                    "PODIUM: champion={} ({:?}), rows={}",
                    pod.champion_club,
                    pod.champion_coach,
                    pod.rankings.len()
                );
                break;
            }
        }
        println!("20-COACH FULL SEASON RESULT: start={start_kb} KB, peak={max_kb} KB, rounds={rounds}, finished={finished}");
        assert!(finished, "expected 1-season room to finish within 80 rounds");
        assert!(max_kb < 1536, "persisted state grew too large for Cloudflare DO: {max_kb} KB");
    }
}

#[cfg(test)]
mod week_tests {
    use super::*;

    /// Monday 2026-12-28, 00:00 in Brasília.
    const MONDAY: i64 = 1_798_426_800;
    const WEEK: i64 = 7 * 86_400;

    fn say(state: &[u8], n: u32, message: &ToHost) -> KernelResponse {
        let frame = wire_frames(message, n).pop().unwrap();
        handle_official_event(state, KernelEvent::PeerMessage { peer: 2, frame, seed: 5, next_deadline_unix: None }).expect("message")
    }

    fn alarm(state: &[u8], now: i64) -> KernelResponse {
        let week = Some(Week { now, end: MONDAY + WEEK });
        handle_official_event(state, KernelEvent::RoundAlarm { seed: now, next_deadline_unix: None, week }).expect("alarm")
    }

    #[test]
    fn the_week_s_end_closes_the_league() {
        let Ok(zip) = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../server/relay/src/assets/official-db.zip")) else { return };
        let end = MONDAY + WEEK;
        let req: CreateRoomRequest = serde_json::from_str(r#"{"code":"ABCDEF","title":"Liga","week_id":"w","country":3,"division":1,"format":"daily","next_round_unix":null}"#).unwrap();
        let state = create_official_room_state(&zip, &req).expect("room");
        let opened = handle_official_event(&state, KernelEvent::Schedule { week: Week { now: MONDAY, end } }).expect("schedule");
        assert!(opened.summary.next_round_unix.is_some_and(|t| t > MONDAY && t < MONDAY + 86_400));

        // nobody played it: no podium
        let empty = alarm(&opened.state, end);
        assert!(empty.summary.finished && empty.summary.podium.is_none());

        let hello = ToHost::Hello { key: "k-0123456789abcdef".into(), name: "Ana".into(), protocol: neofoot_online::protocol::PROTOCOL, app_version: "0.3.0".into(), copy: None, account_id: Some("discord:1".into()) };
        let state = say(&opened.state, 1, &hello).state;
        let state = say(&state, 2, &ToHost::TakeClub { club: None, coach_name: "Ana".into(), nationality: 29, custom_club: None }).state;
        let queued = say(&state, 3, &ToHost::Ready(true));
        assert_eq!((queued.summary.coaches, queued.summary.round_number), (1, 0));
        let mut room = alarm(&queued.state, MONDAY + 10 * 3600);
        assert_eq!(room.summary.round_number, 1);
        let table = &room.summary.standings[0];
        assert_eq!((room.summary.standings.len(), table.len()), (1, 18));
        assert!(table.is_sorted_by_key(|r| -r.points) && table.iter().all(|r| r.games == 1 && r.games == r.wins + r.draws + r.losses));
        assert_eq!(table.iter().filter(|r| r.coach.as_deref() == Some("Ana")).count(), 1);

        // she played one round and went away: Sunday night plays the rest and gives the podium
        let mut now = end;
        while !room.summary.finished {
            room = alarm(&room.state, now);
            assert_eq!(room.summary.coaches, 1, "closing is no AFK");
            assert!(room.summary.round_number < 80);
            now = room.summary.next_round_unix.unwrap_or(now);
        }
        assert!(room.summary.standings[0].iter().all(|r| r.games == 34), "the final table stays");
        assert_eq!(room.summary.standings[0][0].club, room.summary.podium.as_ref().expect("podium").champion_club);
        assert_eq!(room.summary.podium.expect("podium").rankings.iter().filter(|r| r.member_name == "Ana").count(), 1);
    }

    #[test]
    fn a_league_in_groups_has_a_table_for_each() {
        let Ok(zip) = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../server/relay/src/assets/official-db.zip")) else { return };
        let save = create_official_career(&zip, 11, CompetitionScope::LeagueOnly, 2027, 42).expect("career");
        let (_, world): (SaveMeta, World) = decode_save(save.as_slice()).expect("save");
        let tables = league_standings(&world, &[], &RoomRules::official_daily(11, 1, "w".into()));
        assert_eq!(tables.iter().map(Vec::len).collect::<Vec<_>>(), [15, 15]);
    }

    /// Plays a weekly league's whole season on its hours, with `coaches` humans.
    fn plays_in_its_week(country: i32, coaches: usize, start: i64) {
        let Ok(zip) = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../server/relay/src/assets/official-db.zip")) else { return };
        let save = create_official_career(&zip, country, CompetitionScope::LeagueOnly, 2027, 42).expect("career");
        let (_, mut world): (SaveMeta, World) = decode_save(save.as_slice()).expect("save");
        let rules = RoomRules::official_daily(country, 1, "test".into());
        let clubs = neofoot_online::rules::eligible_clubs(&world, &rules);
        assert!(clubs.len() >= 18, "country {country} has only {} clubs to pick", clubs.len());
        let mut runtime = Runtime::new(RandomSource::deterministic(1));
        runtime.screens = false;
        let mut systems = ModSystems::new(official_config());
        for &club in clubs.iter().take(coaches) {
            let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut systems, human: None };
            sim.hire_new_human_coach(club, "Coach", 29);
        }
        let (mut now, end, mut rounds, mut paces) = (start, MONDAY + WEEK, 0, Vec::new());
        while !world.game.season_over {
            let next = next_round(now, end, rounds_left(&world, &rules));
            assert!(next.at < end, "country {country}, {coaches} coaches: round {} does not fit", rounds + 1);
            now = next.at;
            if paces.last() != Some(&next.per_day) {
                paces.push(next.per_day);
            }
            simulate_one_matchday(&mut world, &mut runtime, &mut systems);
            rounds += 1;
        }
        assert_eq!(world.game.human_coaches.iter().filter(|&&c| world.coach(c).club_id.is_some()).count(), coaches.min(clubs.len()), "a coach lost his club");
        println!("WEEK country={country} coaches={coaches} rounds={rounds} rounds/day={paces:?} spare={}h", (end - now) / 3600);
    }

    #[test]
    fn brazil() { plays_in_its_week(29, 20, MONDAY); }
    #[test]
    fn england() { plays_in_its_week(97, 20, MONDAY); }
    #[test]
    fn spain() { plays_in_its_week(65, 20, MONDAY); }
    #[test]
    fn italy() { plays_in_its_week(104, 20, MONDAY); }
    #[test]
    fn germany() { plays_in_its_week(3, 18, MONDAY); }
    #[test]
    fn argentina() { plays_in_its_week(11, 20, MONDAY); }
    #[test]
    fn portugal() { plays_in_its_week(154, 18, MONDAY); }
    #[test]
    fn france() { plays_in_its_week(72, 18, MONDAY); }
    #[test]
    fn argentina_opened_on_thursday_with_one_coach() { plays_in_its_week(11, 1, MONDAY + 3 * 86_400 + 5 * 3600); }
}
