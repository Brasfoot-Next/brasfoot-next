//! What the screens read from the world: plain data for drawing, no text.

use neofoot_model::ids::{ClubId, CompetitionId, MatchId, PlayerId, StageId};
use neofoot_model::saved::StageKind;
use neofoot_model::world::World;

/// A row of a table: the club and `ah.d(f.s)` {points, games, wins, draws, losses, for,
/// against, difference}.
pub struct StandingRow {
    pub club: ClubId,
    pub numbers: [i32; 8],
}

/// The clubs of a league stage in table order (`f.s.yK()`), or per group.
pub fn standings(world: &World, stage: StageId) -> Vec<Vec<StandingRow>> {
    let s = world.stage(stage);
    let row = |c: ClubId| StandingRow { club: c, numbers: neofoot_simulation::clubs::stage_record_numbers(world, c, stage) };
    if s.groups.is_empty() {
        vec![s.clubs.iter().map(|&c| row(c)).collect()]
    } else {
        s.groups.iter().map(|g| g.clubs.iter().map(|&c| row(c)).collect()).collect()
    }
}

/// The stages of a competition worth showing, main first.
pub fn stages_of(world: &World, c: CompetitionId) -> Vec<StageId> {
    let comp = world.competition(c);
    let final_is_prelim = comp.class == neofoot_model::saved::CompetitionKind::ChampionsLeague
        || comp.final_round.is_some_and(|st| {
            let s = world.stage(st);
            s.format_code == 4000 || s.phase_code == 4000
        });
    let mut out = Vec::new();
    for s in [
        if final_is_prelim { comp.final_round } else { None },
        comp.qualifying_round_1,
        comp.qualifying_round_2,
        comp.qualifying_round_3,
        comp.qualifying_round_4,
        // the Champions League's play-off of 2024 on comes after its table, below
        comp.playoff_round.filter(|&p| world.stage(p).phase_code != neofoot_simulation::champions_2024::PLAYOFF),
        comp.league,
        comp.second_league,
        comp.league_a,
        comp.league_b,
        comp.league_c,
        comp.league_d,
        comp.stage_afx,
        comp.stage_afz,
        comp.stage_agb,
        comp.main_stage,
        comp.knockout,
        comp.knockout_afv,
        comp.knockout_afy,
        comp.knockout_agd,
        comp.knockout_agx,
        comp.quarter_finals,
        comp.semi_finals,
        if final_is_prelim { None } else { comp.final_round },
        comp.final_stage,
        comp.playoff,
        comp.promotion_knockout,
        comp.relegation_playoff,
    ]
    .into_iter()
    .flatten()
    {
        if !out.contains(&s) {
            out.push(s);
            if Some(s) == comp.main_stage
                && let Some(p) = comp.playoff_round.filter(|&p| world.stage(p).phase_code == neofoot_simulation::champions_2024::PLAYOFF)
            {
                out.push(p);
            }
            if let Some(ko) = world.stage(s).knockout
                && !out.contains(&ko)
            {
                out.push(ko);
            }
        }
    }
    out
}

/// Competitions with something to show (`best.at.a(cat, false, 0)`), leagues first.
pub fn competitions(world: &World) -> Vec<CompetitionId> {
    let mut out: Vec<CompetitionId> = Vec::new();
    for &country in &world.game.league_countries {
        let k = world.country(country);
        out.extend(k.divisions.iter().copied());
        out.extend(k.cup);
    }
    out.extend(world.game.national_super_cups.iter().copied());
    if world.game.plays_international_clubs {
        let g = &world.game;
        let super_mundial = g.friendly_tournament.filter(|&c| neofoot_systems::super_mundial::is_super_mundial(world, c));
        for c in [
            g.champions_league,
            g.europa_league,
            g.conference_league,
            g.libertadores,
            g.copa_sudamericana,
            g.caf_champions_league,
            g.afc_champions_league,
            g.concacaf_champions_cup,
            g.ofc_champions_league,
            g.super_cup_e,
            g.super_cup_d,
            g.intercontinental_cup,
            super_mundial,
        ]
        .into_iter()
        .flatten()
        {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    for (i, c) in world.competitions.iter().enumerate() {
        let id = CompetitionId(i as u32);
        if !out.contains(&id) && !stages_of(world, id).is_empty() && world.game.days.iter().any(|d| d.competitions.contains(&id)) {
            out.push(id);
        }
        let _ = c;
    }
    out
}

/// The club's matches this season, in calendar order.
pub fn club_matches(world: &World, club: ClubId) -> Vec<MatchId> {
    world
        .game
        .days
        .iter()
        .flat_map(|d| d.matches.iter().copied())
        .filter(|&m| {
            let g = world.game_match(m);
            g.home == Some(club) || g.away == Some(club)
        })
        .collect()
}

/// The average crowd of the club's matches played this season in its own stadium; `None` before
/// the first. Not in the original.
pub fn average_home_crowd(world: &World, club: ClubId) -> Option<i32> {
    let ground = world.club(club).stadium?;
    let crowds: Vec<i64> = club_matches(world, club)
        .into_iter()
        .map(|m| world.game_match(m))
        .filter(|g| g.played && g.home == Some(club) && g.stadium == Some(ground))
        .map(|g| g.attendance.iter().map(|&n| n as i64).sum())
        .filter(|&crowd| crowd > 0)
        .collect();
    (!crowds.is_empty()).then(|| (crowds.iter().sum::<i64>() / crowds.len() as i64) as i32)
}

/// `best.f.bl()`: the club's next match not played yet.
pub fn next_match(world: &World, club: ClubId) -> Option<MatchId> {
    club_matches(world, club).into_iter().find(|&m| !world.game_match(m).played)
}

/// The club's main league and place in it.
pub fn league_place(world: &World, club: ClubId) -> Option<(CompetitionId, i32)> {
    for &country in &world.game.league_countries {
        for &league in &world.country(country).divisions {
            if let Some(stage) = world.competition(league).league
                && let Some(i) = world.stage(stage).clubs.iter().position(|&c| c == club)
            {
                return Some((league, i as i32 + 1));
            }
        }
    }
    None
}

/// The top scorers of a competition: player, goals, games (`at.ms()`).
pub fn top_scorers(world: &World, c: CompetitionId, count: usize) -> Vec<(PlayerId, i32, i32)> {
    let mut rows: Vec<(PlayerId, i32, i32)> = world
        .competition(c)
        .scorers
        .iter()
        .filter_map(|s| s.player.map(|p| {
            let games = world.player(p).competition_stats.iter().find(|h| h.competition_id == Some(c)).map(|h| h.games).unwrap_or(s.games);
            (p, s.goals, games)
        }))
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
    rows.truncate(count);
    rows
}

/// The rounds of a knockout stage: each tie's first and second legs.
pub fn knockout_rounds(world: &World, stage: StageId) -> Vec<Vec<(MatchId, Option<MatchId>)>> {
    let s = world.stage(stage);
    if s.class != StageKind::Knockout {
        return Vec::new();
    }
    s.rounds
        .iter()
        .map(|r| r.first_leg.iter().enumerate().map(|(i, &m)| (m, r.second_leg.get(i).copied())).collect())
        .collect()
}

/// The first leg of a tie's second leg, once played.
pub fn first_leg(world: &World, m: MatchId) -> Option<MatchId> {
    let rounds = &world.stage(world.game_match(m).stage?).rounds;
    let first = rounds.iter().find_map(|r| r.second_leg.iter().position(|&s| s == m).and_then(|i| r.first_leg.get(i).copied()))?;
    world.game_match(first).played.then_some(first)
}

/// The goals of the first leg in the order of the clubs of its second leg.
pub fn first_leg_goals(world: &World, m: MatchId) -> Option<[i32; 2]> {
    let first = world.game_match(first_leg(world, m)?);
    let goals = [first.home_goals, first.away_goals];
    Some(if first.home == world.game_match(m).home { goals } else { [goals[1], goals[0]] })
}

/// The league stage's matches by round, from the calendar.
pub fn league_rounds(world: &World, stage: StageId) -> Vec<Vec<MatchId>> {
    let s = world.stage(stage);
    s.numbers
        .iter()
        .map(|&day| {
            world.game.days.get(day as usize).map(|d| d.matches.iter().copied().filter(|&m| world.game_match(m).stage == Some(stage)).collect()).unwrap_or_default()
        })
        .collect()
}

/// `at.mz()`: the five best average ratings above 5 (player, average, rated games). The original
/// takes five once it has four and fails with exactly four; here four or fewer show nothing.
pub fn best_ratings(world: &World, c: CompetitionId) -> Vec<(PlayerId, f64, i32)> {
    let mut rows: Vec<(PlayerId, f64, i32)> = world
        .game
        .players
        .iter()
        .filter_map(|&p| {
            let h = world.player(p).competition_stats.iter().find(|h| h.competition_id == Some(c))?;
            let average = if h.rated_games > 0 { h.rating_sum / h.rated_games as f64 } else { 0.0 };
            (average > 5.0).then_some((p, average, h.rated_games))
        })
        .collect();
    rows.sort_by(|a, b| if a.1 != b.1 { b.1.total_cmp(&a.1) } else { a.2.cmp(&b.2) });
    if rows.len() < 5 {
        return Vec::new();
    }
    rows.truncate(5);
    rows
}

/// `at.my()`: goals per game, the biggest win, the last champion and the most titles.
pub struct CompetitionHistory {
    pub goals: i32,
    pub games: i32,
    pub biggest_win: Option<MatchId>,
    pub last_champion: Option<ClubId>,
    pub most_titles: Vec<(ClubId, usize)>,
}

pub fn competition_history(world: &World, c: CompetitionId) -> CompetitionHistory {
    let (mut goals, mut games, mut biggest, mut margin) = (0, 0, None, 3);
    for day in world.game.days.iter().filter(|d| d.done) {
        for &m in &day.matches {
            let g = world.game_match(m);
            if g.competition != Some(c) {
                continue;
            }
            games += 1;
            goals += g.home_goals + g.away_goals;
            if g.home_goals - g.away_goals >= margin {
                biggest = Some(m);
                margin = g.home_goals - g.away_goals;
            }
            if g.away_goals - g.home_goals >= margin {
                biggest = Some(m);
                margin = g.away_goals - g.home_goals;
            }
        }
    }
    let titles = &world.competition(c).titles;
    let season = world.season();
    let last = titles.iter().find(|t| t.season == season).or_else(|| titles.iter().find(|t| t.season == season - 1));
    let last_champion = last.and_then(|t| world.club_by_game_id(t.champion));
    let mut most: Vec<(ClubId, usize)> = Vec::new();
    for t in titles {
        if let Some(club) = world.club_by_game_id(t.champion) {
            match most.iter_mut().find(|(c, _)| *c == club) {
                Some((_, n)) => *n += 1,
                None => most.push((club, 1)),
            }
        }
    }
    most.sort_by(|a, b| b.1.cmp(&a.1));
    most.truncate(3);
    CompetitionHistory { goals, games, biggest_win: biggest, last_champion, most_titles: most }
}

/// `f.s.Q(ah)`: the club's place in a table stage, in its group when there are groups; none
/// once the stage has gone on to its knockout.
pub fn stage_place(world: &World, stage: StageId, club: ClubId) -> Option<usize> {
    let s = world.stage(stage);
    if s.class != StageKind::League || s.knockout.is_some() {
        return None;
    }
    if s.group_count == 0 {
        s.clubs.iter().position(|&c| c == club).map(|i| i + 1)
    } else {
        s.groups.iter().find_map(|g| g.clubs.iter().position(|&c| c == club)).map(|i| i + 1)
    }
}

/// The place `a.eg` shows next to a club: only from the second round of a table on (`zb() > 1`).
pub fn shown_place(world: &World, stage: Option<StageId>, club: ClubId) -> Option<usize> {
    let stage = stage?;
    let s = world.stage(stage);
    if s.class != StageKind::League || s.round <= 1 {
        return None;
    }
    stage_place(world, stage, club)
}

thread_local! {
    /// The coach of whoever plays on this screen (online, each one has his own), set by the
    /// career screen every frame; screens that only get the world read it through
    /// [`my_coach`]. Not in the world: it is not the room's state.
    static ME: std::cell::Cell<Option<neofoot_model::ids::CoachId>> = const { std::cell::Cell::new(None) };
}

pub fn set_me(me: Option<neofoot_model::ids::CoachId>) {
    ME.with(|m| m.set(me));
}

/// The coach of whoever plays: his own online, else the first human coach.
pub fn my_coach(world: &World) -> Option<neofoot_model::ids::CoachId> {
    ME.with(|m| m.get()).filter(|c| c.index() < world.coaches.len()).or_else(|| world.game.human_coaches.first().copied())
}

/// The club of [`my_coach`].
pub fn my_club(world: &World) -> Option<ClubId> {
    my_coach(world).and_then(|c| world.coach(c).club_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use neofoot_model::ids::StadiumId;
    use neofoot_model::saved::{Club, Day, KnockoutRound, Match, Stage};

    #[test]
    fn the_average_crowd_counts_only_matches_played_in_the_clubs_stadium() {
        let game = |home: u32, away: u32, ground: Option<u32>, crowd: i32, played: bool| Match {
            home: Some(ClubId(home)),
            away: Some(ClubId(away)),
            stadium: ground.map(StadiumId),
            attendance: vec![crowd, 0, 0, 500],
            played,
            ..Default::default()
        };
        let mut world = World::default();
        world.clubs = vec![Club { stadium: Some(StadiumId(0)), ..Default::default() }, Club { stadium: Some(StadiumId(1)), ..Default::default() }];
        world.matches = vec![
            game(0, 1, Some(0), 1_500, true),
            game(0, 1, Some(0), 3_500, true),
            game(1, 0, Some(1), 90_000, true),
            game(0, 1, None, 90_000, true),
            game(0, 1, Some(0), 90_000, false),
        ];
        world.game.days = vec![Day { matches: (0..5).map(MatchId).collect(), ..Default::default() }];
        assert_eq!(average_home_crowd(&world, ClubId(0)), Some(3_000));
        world.matches[2].played = false;
        assert_eq!(average_home_crowd(&world, ClubId(1)), None, "no match at home yet");
    }

    #[test]
    fn the_first_leg_is_of_the_same_tie_in_the_order_of_the_second() {
        let game = |home: u32, away: u32, goals: [i32; 2], played: bool| Match {
            stage: Some(StageId(0)),
            home: Some(ClubId(home)),
            away: Some(ClubId(away)),
            home_goals: goals[0],
            away_goals: goals[1],
            played,
            ..Default::default()
        };
        let mut world = World::default();
        world.matches = vec![game(1, 2, [0, 0], true), game(3, 4, [2, 1], true), game(2, 1, [0, 0], false), game(4, 3, [0, 0], false)];
        let round = KnockoutRound { first_leg: vec![MatchId(0), MatchId(1)], second_leg: vec![MatchId(2), MatchId(3)], two_legged: true, ..Default::default() };
        world.stages = vec![Stage { rounds: vec![round], ..Default::default() }];

        assert_eq!(first_leg(&world, MatchId(3)), Some(MatchId(1)));
        assert_eq!(first_leg_goals(&world, MatchId(3)), Some([1, 2]));
        assert_eq!(first_leg(&world, MatchId(1)), None, "a first leg has none before it");
        world.matches[1].played = false;
        assert_eq!(first_leg_goals(&world, MatchId(3)), None);
    }
}
