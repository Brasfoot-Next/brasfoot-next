//! Headless Rust simulation kernel for Cloudflare Durable Objects (`server/relay`):
//! creates Official Weekly League careers, advances rounds by skipping empty calendar days,
//! applies pre-round auto-sub plans and AFK evictions, runs per-club systems for up to 20 human
//! coaches, and computes final expectation-weighted podiums.

use neofoot_model::ids::{ClubId, MatchId};
use neofoot_model::options::GameOptions;
use neofoot_model::rng::RandomSource;
use neofoot_model::runtime::Runtime;
use neofoot_model::world::World;
use neofoot_online::protocol::{Phase, RoomState};
use neofoot_online::rules::{CompetitionScope, RoomPodium, RoomRules, compute_podium, season_limit_reached};
use neofoot_persistence::native::{FORMAT_VERSION, SaveMeta, decode_save, encode_save};
use neofoot_simulation::Sim;
use neofoot_simulation::human::lineup::LineupScreen;
use neofoot_simulation::new_game::NewGame;
use neofoot_systems::ModSystems;
use neofoot_systems::config::{ModConfig, Switch};
use serde::{Deserialize, Serialize};

/// Summary emitted after a headless official round advances, used by the Cloudflare Worker for
/// D1 persistence and Discord Bot webhooks.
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
    let content = neofoot_datapack::read::read_content(&tree, &mut issues);
    let (teams, configs, _states) = neofoot_datapack::database::to_templates(&content);
    let mut new_game = NewGame::new(teams, configs);
    // Select featured country (and keep world simulated around it)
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

/// Advances one full official matchday round headlessly:
/// 1. Skips empty calendar days until a matchday or season end (max 30 calendar days per step).
/// 2. Auto-sets valid lineups for all human clubs (preserving each coach's saved lineup).
/// 3. Simulates the entire matchday round (handling injuries/red cards via stand-in).
/// 4. Runs per-club `ModSystems::main_screen_tick` for all human clubs.
/// 5. Checks `season_limit_reached` and computes `RoomPodium` when done.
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

    // Record AFK streaks & evict coaches exceeding limit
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

    // Advance calendar days until a matchday (skipping empty days so 1 turn = 1 match!)
    let mut matches_played = 0usize;
    for _ in 0..45 {
        if world.game.season_over {
            break;
        }
        let waiting = waiting_human_matches(&world);
        if !waiting.is_empty() {
            for (club, m) in waiting {
                auto_lineup(&mut world, &mut runtime, club, m);
            }
            let mut round = {
                let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut systems, human: None };
                sim.start_human_day()
            };
            matches_played = round.rows().iter().filter(|r| r.game_match.is_some()).count();
            while round.on {
                let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut systems, human: None };
                sim.round_tick_step(&mut round);
            }
            systems.main_screen_tick(&mut world, &mut runtime);
            break;
        }

        // No human match today: simulate AI day and advance to next day
        let has_day = world.game.days.get(world.game.day.max(0) as usize).is_some_and(|d| !d.matches.is_empty());
        if has_day {
            let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut systems, human: None };
            sim.play_today();
            matches_played += 1;
        }
        {
            let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut systems, human: None };
            sim.find_next_day();
        }
        systems.main_screen_tick(&mut world, &mut runtime);
    }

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

fn waiting_human_matches(world: &World) -> Vec<(ClubId, MatchId)> {
    let mut out = Vec::new();
    let Some(day) = world.game.days.get(world.game.day.max(0) as usize) else { return out };
    for &m in &day.matches {
        let g = world.game_match(m);
        if g.played {
            continue;
        }
        for cid in [g.home, g.away].into_iter().flatten() {
            if world.club(cid).human && !world.club(cid).lineup_set {
                out.push((cid, m));
            }
        }
    }
    out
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

/// C-ABI WASM entrypoint returning the protocol version supported by this kernel.
#[unsafe(no_mangle)]
pub extern "C" fn neofoot_server_protocol() -> u32 {
    neofoot_online::protocol::PROTOCOL
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn official_room_fits_cloudflare_do_budget() {
        // Load bundled base datapack (639 KB) and benchmark full creation + round step
        let zip_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/assets/game.zip");
        let zip_bytes = std::fs::read(&zip_path).expect("bundled game.zip");

        let t0 = Instant::now();
        let save = create_official_career(&zip_bytes, 29, CompetitionScope::LeagueOnly, 2027, 42).expect("create career");
        let create_ms = t0.elapsed().as_millis();

        // Confirm save is tiny (well under Cloudflare R2 / DO SQLite / 128 MB RAM budget)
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
}
