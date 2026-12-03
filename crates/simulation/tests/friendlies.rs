//! The friendlies (`f.a`), the pre-season friendly tournament (`f.L.a`) and the pre-season pause
//! of a new season (`f.aa()` waiting on `cR.pl()` and `cR.AC()`), on the fictional career of the
//! fixtures played by the AI alone.

use std::path::Path;

use brasfoot_model::clock::Clock;
use brasfoot_model::ids::ClubId;
use brasfoot_model::rng::RandomSource;
use brasfoot_model::runtime::Runtime;
use brasfoot_model::world::World;
use brasfoot_simulation::friendlies::{CLUB_FRIENDLY_DAY, FriendlyAnswer, TOURNAMENT_DAY, TournamentFormula};
use brasfoot_engine::hooks::NoSystems;
use brasfoot_simulation::Sim;

fn load(name: &str) -> Option<World> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    // the fixtures are made by the Java harness and not kept in the repository
    let bytes = std::fs::read(path).ok()?;
    Some(brasfoot_persistence::import::import_s22(bytes).unwrap())
}

/// The fixture's career with every club the AI's, the human coach keeping his club.
fn ai_world() -> Option<(World, Runtime)> {
    let mut world = load("human-start.s22")?;
    for c in world.game.clubs.clone() {
        world.club_mut(c).human = false;
    }
    let mut runtime = Runtime::new(RandomSource::deterministic(1000));
    runtime.clock = Clock::fixed(1_792_506_615_250, "America/Sao_Paulo");
    Some((world, runtime))
}

/// Two league clubs of the same country, the first with the lower reputation.
fn two_clubs(world: &World) -> (ClubId, ClubId) {
    let league = world.game.league_countries[0];
    let first = world.country(league).divisions[0];
    let stage = world.competition(first).league.unwrap();
    let mut clubs = world.stage(stage).clubs.clone();
    clubs.sort_by_key(|&c| world.club(c).reputation);
    (clubs[0], clubs[clubs.len() - 1])
}

#[test]
fn a_friendly_is_scheduled_on_a_friendly_day_and_played() {
    let Some((mut world, mut runtime)) = ai_world() else { return };
    let (club, rival) = two_clubs(&world);
    let mut hooks = NoSystems::default();
    let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };
    let dates = sim.friendly_dates(club);
    assert!(!dates.is_empty(), "the calendar has friendly days left");
    let day = dates[0];
    assert_eq!(sim.world.game.days[day].kind, CLUB_FRIENDLY_DAY);
    // the rival plays a smaller club at its own ground for its fee, or says no
    let answer = sim.friendly_answer(club, rival, false, day);
    assert!(matches!(answer, FriendlyAnswer::Fee(_) | FriendlyAnswer::Accepted | FriendlyAnswer::Refused), "{answer:?}");
    let cash = sim.world.club(club).cash;
    sim.pay_friendly_fee(club, 50_000);
    assert_eq!(sim.world.club(club).cash, cash - 50_000);
    let m = sim.schedule_friendly(club, rival, false, day).expect("the career has its friendly competition");
    let g = sim.world.game_match(m);
    assert_eq!((g.home, g.away, g.stage), (Some(rival), Some(club), None));
    assert!(!sim.friendly_dates(club).contains(&day), "the day is taken");
    assert_eq!(sim.friendly_answer(rival, club, true, day), FriendlyAnswer::Busy);
    for _ in 0..400 {
        if sim.world.game_match(m).played || sim.world.game.season_over {
            break;
        }
        sim.advance();
    }
    assert!(sim.world.game_match(m).played, "the friendly was played on its day");
}

#[test]
fn the_friendly_tournament_is_played_on_its_days() {
    let Some((mut world, mut runtime)) = ai_world() else { return };
    // as in a new game asked for the tournament (bV.pl()): the first day not looked for yet
    world.game.day = 0;
    for d in &mut world.game.days {
        d.done = false;
    }
    let league = world.game.league_countries[0];
    let first = world.country(league).divisions[0];
    let stage = world.competition(first).league.unwrap();
    let clubs: Vec<ClubId> = world.stage(stage).clubs.iter().copied().take(8).collect();
    let mut hooks = NoSystems::default();
    let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };
    sim.create_friendly_tournament(clubs, TournamentFormula::TwoGroupsOfFour, "Copa Teste", "Vila Nova", true);
    let cup = sim.world.game.friendly_tournament.unwrap();
    assert_eq!(sim.world.competition(cup).name, "Copa Teste");
    assert_eq!(sim.world.competition(cup).text_agn, "Vila Nova");
    let group_matches: Vec<_> = sim.world.game.days.iter().filter(|d| d.kind == TOURNAMENT_DAY).flat_map(|d| d.matches.clone()).filter(|&m| sim.world.game_match(m).competition == Some(cup)).collect();
    // two groups of four, one round: twelve matches
    assert_eq!(group_matches.len(), 12);
    sim.find_next_day();
    for _ in 0..30 {
        if !sim.world.competition(cup).titles.is_empty() {
            break;
        }
        sim.advance();
    }
    assert!(group_matches.iter().all(|&m| sim.world.game_match(m).played));
    assert!(!sim.world.competition(cup).titles.is_empty(), "the tournament has its champion");
}

#[test]
fn with_the_screens_on_a_new_season_waits_for_the_pre_season() {
    let Some((mut world, mut runtime)) = ai_world() else { return };
    runtime.screens = true;
    let mut hooks = NoSystems::default();
    let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };
    let season = sim.world.season();
    sim.world.game.season_over = true;
    sim.advance();
    assert_eq!(sim.world.season(), season + 1);
    let pre = sim.world.mods.pre_season.clone().expect("the pre-season screens are asked for");
    assert!(pre.friendlies && pre.new_season);
    assert!(!sim.world.game.season_over);
    // the friendly days of the new year are all ahead
    let human = sim.world.game.human_coaches.iter().find_map(|&c| sim.world.coach(c).club_id).unwrap();
    assert!(!sim.friendly_dates(human).is_empty());
    let day = sim.world.game.day;
    sim.start_season();
    assert!(sim.world.mods.pre_season.is_none());
    assert!(sim.world.game.day > day, "the first day was looked for and played");
}
