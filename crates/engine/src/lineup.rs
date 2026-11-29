//! The AI's line-up (`ah.a(ah, I, int, int, boolean)`) and who may play (`F.a(I, boolean)`).

use brasfoot_model::ids::{ClubId, MatchId, PlayerId};
use brasfoot_model::runtime::Runtime;
use brasfoot_model::world::World;

use crate::events::competition_stats;
use crate::tables::{BENCH_SLOTS, FORMATIONS, POSITION_FALLBACK, SLOT_ROLE};

/// `F.a(I, boolean)`: fit, not suspended in the match's competition (friendlies ignore
/// suspensions) and, for a human club, under contract unless `ignore_contract`.
/// Looking the suspension up creates the competition's numbers, as `F.h(at)` does.
pub fn available(world: &mut World, player: PlayerId, game_match: Option<MatchId>, _ignore_contract: bool) -> bool {
    let competition = game_match.and_then(|m| world.game_match(m).competition);
    let counts_suspensions = competition.is_some_and(|c| world.competition(c).kind != 0);
    let today = world.today_millis();
    if world.player(player).is_injured(today) {
        return false;
    }
    if counts_suspensions && competition_stats(world, player, competition).is_suspended() {
        return false;
    }
    true
}

/// `h.a.abh`: strength, then fitness, both descending. `Collections.sort` is stable.
pub fn sort_by_strength(world: &World, players: &mut [PlayerId]) {
    players.sort_by(|&a, &b| {
        let (pa, pb) = (world.player(a), world.player(b));
        pb.strength.cmp(&pa.strength).then(pb.fitness.cmp(&pa.fitness))
    });
}

/// `ah.a(ArrayList, int, boolean, boolean)`: the first player who fits a slot, trying the
/// positions of `aq.sH` in order and loosening side and style. The original keeps the side and
/// style it last read across the loops; so does this port.
pub fn pick_for_slot(world: &World, candidates: &[PlayerId], slot: i32, _bench: bool, _keep_keeper: bool) -> Option<PlayerId> {
    let role = SLOT_ROLE[slot as usize];
    let position = role[0];
    let mut side = role[1];
    let mut style = role[2];
    let any_style = style == -1;
    let any_side = side == -1;
    if slot >= 18 {
        style = -1;
    }
    for fallback in 0..=4 {
        let wanted = POSITION_FALLBACK[position as usize][fallback];
        for pass in 1..=3 {
            for &p in candidates {
                let player = world.player(p);
                if any_side {
                    side = player.side;
                }
                if any_style {
                    style = player.style;
                }
                if pass == 2 {
                    side = player.side;
                }
                if pass == 3 {
                    side = player.side;
                    style = player.style;
                }
                if wanted == player.position && side == player.side && style == player.style {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// The formation odds of `ah.a(ah, I, int, int, boolean)`, by a draw from 1 to 100.
fn formation_for(draw: i32) -> usize {
    match draw {
        0..=2 => 1,
        3..=4 => 2,
        5..=7 => 3,
        8..=38 => 4,
        39..=49 => 5,
        50..=60 => 6,
        61..=65 => 7,
        66..=72 => 8,
        73..=90 => 9,
        91..=92 => 10,
        93..=101 => 11,
        _ => 4,
    }
}

/// Port of `ah.a(ah, I, int, int, boolean)`: the AI picks its XI and bench. `side` 1 fills the
/// match's home lists, 2 the away ones; `formation` > 0 forces one; `pick_tactics` also draws
/// style, marking and wings.
pub fn pick_ai_lineup(
    world: &mut World,
    runtime: &mut Runtime,
    club: ClubId,
    game_match: Option<MatchId>,
    side: i32,
    formation: i32,
    pick_tactics: bool,
) {
    let squad = world.club(club).squad.clone();
    let mut candidates = Vec::new();
    for p in squad {
        world.player_mut(p).slot = -1;
        if available(world, p, game_match, false) {
            candidates.push(p);
        }
    }
    sort_by_strength(world, &mut candidates);
    world.club_mut(club).last_starters.clear();
    world.club_mut(club).last_bench.clear();
    let smart = world.mods.smart_ai && formation <= 0;
    let (chosen, eleven) = if smart {
        smart_eleven(world, runtime, club, &candidates, game_match)
    } else {
        let mut chosen = formation_for(runtime.rng.fresh_int(100) + 1);
        if formation > 0 {
            chosen = formation as usize;
        }
        (chosen, Vec::new())
    };
    for (i, &slot) in FORMATIONS[chosen].iter().enumerate() {
        let pick = if smart { eleven.get(i).copied().flatten() } else { pick_for_slot(world, &candidates, slot, false, false) };
        if let Some(p) = pick {
            world.player_mut(p).slot = slot;
            world.player_mut(p).started_recently = true;
            world.club_mut(club).last_starters.push(p);
            if let Some(m) = game_match {
                let m = world.game_match_mut(m);
                match side {
                    1 => {
                        m.home_starters.push(p);
                        m.home_played.push(p);
                    }
                    2 => {
                        m.away_starters.push(p);
                        m.away_played.push(p);
                    }
                    _ => {}
                }
            }
            candidates.retain(|&c| c != p);
        }
    }
    for &slot in &BENCH_SLOTS {
        if let Some(p) = pick_for_slot(world, &candidates, slot, true, false) {
            world.club_mut(club).last_bench.push(p);
            if let Some(m) = game_match {
                let m = world.game_match_mut(m);
                match side {
                    1 => m.home_bench.push(p),
                    2 => m.away_bench.push(p),
                    _ => {}
                }
            }
            candidates.retain(|&c| c != p);
        }
    }
    world.club_mut(club).lineup_set = true;
    if pick_tactics && smart {
        // the style, marking and wings are chosen at kick-off against the rival (tactics::kickoff)
        world.club_mut(club).tactics = vec![chosen as i32, 0, 0, 0];
    } else if pick_tactics {
        let style = match runtime.rng.fresh_int(100) + 1 {
            0..=70 => 0,
            71..=80 => 1,
            _ => 2,
        };
        let marking = match runtime.rng.fresh_int(100) + 1 {
            1..=5 => 2,
            6..=70 => 0,
            _ => 1,
        };
        let wings = if runtime.rng.fresh_int(100) + 1 <= 70 { 0 } else { 1 };
        world.club_mut(club).tactics = vec![chosen as i32, style, marking, wings];
    }
}

/// Smart AI: every (value, slot, player) of the whole squad in the slots any formation uses,
/// best first. Kept in the runtime for a month while the squad is the same: the players'
/// attributes evolve once in a while, and who is available today is filtered out when the XI is made.
fn squad_values(world: &World, runtime: &mut Runtime, club: ClubId) -> std::sync::Arc<(Vec<PlayerId>, Vec<(i32, i32, usize)>)> {
    use std::hash::{Hash, Hasher};
    const REFRESH: i64 = 30 * 86_400_000;
    let squad = &world.club(club).squad;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // the game reorders the squad list; who is in it is what counts
    let mut ids = squad.clone();
    ids.sort_unstable();
    ids.hash(&mut h);
    world.game.individual_skills.hash(&mut h);
    let key = h.finish();
    let today = world.today_millis();
    if let Some((k, day, pairs)) = runtime.smart_lineups.get(&club)
        && *k == key
        && (0..REFRESH).contains(&(today - *day))
    {
        return pairs.clone();
    }
    let individual = world.game.individual_skills;
    let mut slots_used: Vec<i32> = FORMATIONS.iter().skip(1).flatten().copied().collect();
    slots_used.sort_unstable();
    slots_used.dedup();
    // in the strength order of the squad, so ties keep the stronger player first
    let mut players = squad.clone();
    sort_by_strength(world, &mut players);
    let mut pairs: Vec<(i32, i32, usize)> = Vec::with_capacity(slots_used.len() * players.len());
    for &slot in &slots_used {
        for (k, &p) in players.iter().enumerate() {
            pairs.push((crate::value::mod_value(individual, world.player(p), slot), slot, k));
        }
    }
    pairs.sort_by(|a, b| b.0.cmp(&a.0));
    let pairs = std::sync::Arc::new((players, pairs));
    runtime.smart_lineups.insert(club, (key, today, pairs.clone()));
    pairs
}

/// Smart AI: each formation's XI from the squad's values (see [`squad_values`]), the best
/// available player taken first; the formation kept is the one whose XI the tactics forecast
/// (`tactics::points`) rates highest against the rival's likely XI in a match the human clubs
/// care about (four best formations by value tried), or the highest total value otherwise.
/// Returns the formation and, slot by slot, its player.
fn smart_eleven(world: &World, runtime: &mut Runtime, club: ClubId, candidates: &[PlayerId], game_match: Option<MatchId>) -> (usize, Vec<Option<PlayerId>>) {
    let values = squad_values(world, runtime, club);
    let (players, pairs) = (&values.0, &values.1);
    let rival = game_match.and_then(|m| {
        let g = world.game_match(m);
        if g.home == Some(club) { g.away.map(|r| (r, 0)) } else { g.home.map(|r| (r, 1)) }
    });
    let rival = rival.filter(|_| game_match.is_some_and(|m| crate::tactics::matters_to_human(world, m)));
    let rival_eleven = rival.map(|(r, _)| crate::tactics::likely_eleven(world, r));
    let mut available = vec![false; players.len()];
    for (k, p) in players.iter().enumerate() {
        available[k] = candidates.contains(p);
    }
    let mut options: Vec<(i32, usize, Vec<Option<PlayerId>>)> = Vec::with_capacity(FORMATIONS.len() - 1);
    for (f, slots) in FORMATIONS.iter().enumerate().skip(1) {
        let mut eleven: Vec<Option<PlayerId>> = vec![None; slots.len()];
        let mut used = vec![false; players.len()];
        let mut total = 0;
        let mut filled = 0;
        // the place of each slot number in this formation (a formation has each slot once)
        let mut free = [usize::MAX; 26];
        for (i, &s) in slots.iter().enumerate() {
            free[s.clamp(0, 25) as usize] = i;
        }
        for &(v, slot, k) in pairs.iter() {
            if filled == slots.len() {
                break;
            }
            if used[k] || !available[k] {
                continue;
            }
            let place = &mut free[slot.clamp(0, 25) as usize];
            if *place != usize::MAX {
                let i = std::mem::replace(place, usize::MAX);
                eleven[i] = Some(players[k]);
                used[k] = true;
                total += v;
                filled += 1;
            }
        }
        options.push((total, f, eleven));
    }
    options.sort_by(|a, b| b.0.cmp(&a.0));
    let mut best: Option<(f64, usize, Vec<Option<PlayerId>>)> = None;
    for (total, f, eleven) in options.into_iter().take(if rival_eleven.is_some() { 4 } else { 1 }) {
        let slots = &FORMATIONS[f];
        let score = match (&rival, &rival_eleven) {
            (Some((r, my_side)), Some(theirs)) => {
                let mine = crate::tactics::Lineup {
                    players: eleven.iter().flatten().copied().collect(),
                    slots: Some(slots.iter().zip(&eleven).filter_map(|(&s, p)| p.map(|p| (p, s))).collect()),
                };
                let (home, away, hl, al) = if *my_side == 0 {
                    (Some(club), Some(*r), mine, theirs.clone())
                } else {
                    (Some(*r), Some(club), theirs.clone(), mine)
                };
                let mut p = crate::tactics::measure(world, home, away, hl, al);
                p.fixed = Some([Some([crate::tactics::BALANCED, 0, 0]); 2]);
                crate::tactics::points(world, &p, *my_side)
            }
            _ => total as f64,
        };
        if best.as_ref().is_none_or(|b| score > b.0) {
            best = Some((score, f, eleven));
        }
    }
    let (_, f, eleven) = best.expect("there are formations");
    (f, eleven)
}
