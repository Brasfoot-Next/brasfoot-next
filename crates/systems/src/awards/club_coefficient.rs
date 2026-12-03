//! Not in the game or the mod: two all-time club rankings for the Hall of Fame, built only from
//! the history the save keeps (the league finishes of `club_seasons`, every competition's
//! champion and runner-up, the Super Mundial's editions).
//!
//! The game's own club ranking (`ah.lb()`) adds flat placing points per kind of competition:
//! a league title is worth the same in any country and a Recopa the same as the Club World Cup.
//! The coefficient here weighs each result by the competition's prestige and, for the national
//! competitions, by the prestige of the club's league (its tradition and history, see [`league_factors`]).
//!
//! Only finished seasons count, so a season in progress never ranks half done.

use std::collections::HashMap;

use brasfoot_model::ids::CompetitionId;
use brasfoot_model::labels::CompetitionLabel;
use brasfoot_model::saved::CompetitionKind;
use brasfoot_model::world::World;

/// Recent form: the last seasons summed in [`ClubCoefficient::recent`].
pub const RECENT_SEASONS: i32 = 5;

/// One club's finished season.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeasonScore {
    /// The club's game id.
    pub club: i32,
    pub year: i32,
    pub points: f64,
    /// The finish in the national league, 0 without one.
    pub league_position: i32,
    pub division: i32,
    /// Titles won, every competition that scores.
    pub titles: i32,
    /// The titles won, the most valuable first.
    pub won: Vec<WonTitle>,
}

/// A title of a season, for its name.
#[derive(Clone, Debug, PartialEq)]
pub enum WonTitle {
    /// The national league, as the season's row names it.
    League(Option<CompetitionLabel>),
    Competition(CompetitionId),
    SuperMundial,
}

/// One club over the whole history.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClubCoefficient {
    /// The club's game id.
    pub club: i32,
    pub name: String,
    pub country: i32,
    pub total: f64,
    /// The last [`RECENT_SEASONS`] finished seasons.
    pub recent: f64,
    pub titles: i32,
    /// First division league titles.
    pub leagues: i32,
    /// The confederations' main club cups (Champions League, Libertadores...).
    pub continental: i32,
    /// The Club World Cup and the Super Mundial.
    pub world: i32,
    /// The best season's points and year.
    pub best_season: f64,
    pub best_year: i32,
}

/// Title and runner-up points of the Super Mundial.
const SUPER_MUNDIAL: (f64, f64) = (150.0, 70.0);
/// Points by first division finish, before the league's prestige (index 0 is the champion).
const FIRST_DIVISION: [f64; 10] = [70.0, 40.0, 28.0, 20.0, 14.0, 10.0, 7.0, 5.0, 3.0, 3.0];
/// Points by second division finish: promotion matters, little else.
const SECOND_DIVISION: [f64; 2] = [8.0, 4.0];
/// The weakest leagues' factor, and that of a country with no league in the save.
const MIN_LEAGUE_FACTOR: f64 = 0.1;
/// Each confederation's leagues at most, in `ac.gg()`'s order: Europe, South America, Africa,
/// Asia, North and Central America, Oceania.
const CONFEDERATION_WEIGHT: [f64; 6] = [1.0, 0.7, 0.4, 0.4, 0.4, 0.2];
/// A league's tradition for each level its country is below the top (20).
const TRADITION_STEP: f64 = 0.7;
/// How much a league's history in the save weighs at most, against its tradition.
const HISTORY_WEIGHT: f64 = 0.5;
/// The finished seasons after which history weighs [`HISTORY_WEIGHT`].
const HISTORY_SEASONS: f64 = 15.0;

/// How a competition scores: (title, runner-up) points, and whether the league's prestige
/// scales them (the national competitions).
fn prestige(class: CompetitionKind) -> Option<(f64, f64, bool)> {
    use CompetitionKind::*;
    Some(match class {
        ChampionsLeague => (100.0, 45.0, false),
        Libertadores => (80.0, 35.0, false),
        IntercontinentalCup => (60.0, 25.0, false),
        EuropaLeague => (45.0, 20.0, false),
        CafChampionsLeague | AfcChampionsLeague | ConcacafChampionsCup => (30.0, 12.0, false),
        CopaSudamericana => (35.0, 15.0, false),
        ConferenceLeague => (25.0, 10.0, false),
        OfcChampionsLeague => (20.0, 8.0, false),
        SuperCupD => (15.0, 5.0, false),
        SuperCupE => (12.0, 4.0, false),
        NationalCup => (25.0, 10.0, true),
        NationalSuperCup => (6.0, 2.0, true),
        StateChampionship | RegionalCup => (5.0, 0.0, true),
        // the national league scores by its finish (club_seasons); the friendly tournament is
        // the Super Mundial, scored by its editions; national teams are not clubs
        _ => return None,
    })
}

fn is_continental(class: CompetitionKind) -> bool {
    use CompetitionKind::*;
    matches!(class, ChampionsLeague | Libertadores | CafChampionsLeague | AfcChampionsLeague | ConcacafChampionsCup | OfcChampionsLeague)
}

/// The current season's year.
pub fn current_year(world: &World) -> i32 {
    world.game.start_year + world.season() - 1
}

/// Each league country's prestige, [`MIN_LEAGUE_FACTOR`] to 1, from its history and never from
/// the squads of the day: its confederation's weight ([`CONFEDERATION_WEIGHT`], Europe on top)
/// times its standing inside the confederation, which has two parts:
/// - tradition: the game's own level of the country (`ac.getNivel()`, 20 for the great football
///   countries), each level below 20 multiplying by [`TRADITION_STEP`];
/// - history: the continental and world titles and finals the league's clubs have won and played
///   in the save's finished seasons, against the league of the same confederation with the most
///   (a Libertadores every year makes Brazil the top of South America, not of the world).
///
/// History weighs more as the seasons pile up, up to [`HISTORY_WEIGHT`] after
/// [`HISTORY_SEASONS`] seasons; before, tradition decides.
pub fn league_factors(world: &World) -> HashMap<i32, f64> {
    let now = current_year(world);
    let seasons = (now - world.game.start_year).max(0) as f64;
    let mut honours: HashMap<i32, f64> = HashMap::new();
    let country_of = |club: i32| world.club_by_game_id(club).map(|c| world.club(c).country);
    for c in &world.competitions {
        let Some((title, runner_up, national)) = prestige(c.class) else { continue };
        if national {
            continue;
        }
        for record in &c.titles {
            if world.game.start_year + record.season - 1 >= now {
                continue;
            }
            for (club, points) in [(record.champion, title), (record.runner_up, runner_up)] {
                if let Some(country) = (club >= 0).then(|| country_of(club)).flatten() {
                    *honours.entry(country).or_default() += points;
                }
            }
        }
    }
    for e in world.mods.super_mundial.editions.values() {
        if e.year >= now {
            continue;
        }
        for (club, points) in [(e.champion_id, SUPER_MUNDIAL.0), (e.runner_up_id, SUPER_MUNDIAL.1)] {
            if let Some(country) = (club >= 0).then(|| country_of(club)).flatten() {
                *honours.entry(country).or_default() += points;
            }
        }
    }
    let confederation_of = |country: i32| brasfoot_model::countries::country(country).map_or(-1, |c| c.confederation);
    let mut top: HashMap<i32, f64> = HashMap::new();
    for (&country, &points) in &honours {
        let best = top.entry(confederation_of(country)).or_default();
        *best = best.max(points);
    }
    let history_weight = HISTORY_WEIGHT * (seasons / HISTORY_SEASONS).min(1.0);
    let mut out = HashMap::new();
    for &country in &world.game.league_countries {
        let k = world.country(country).country;
        let info = brasfoot_model::countries::country(k);
        let level = info.map_or(0, |c| c.level);
        let confederation = info.map_or(-1, |c| c.confederation);
        let weight = usize::try_from(confederation).ok().and_then(|i| CONFEDERATION_WEIGHT.get(i)).copied().unwrap_or(MIN_LEAGUE_FACTOR);
        let tradition = TRADITION_STEP.powi((20 - level).max(0));
        let best = top.get(&confederation).copied().unwrap_or(0.0);
        let history = if best > 0.0 { honours.get(&k).copied().unwrap_or(0.0) / best } else { 0.0 };
        let factor = weight * ((1.0 - history_weight) * tradition + history_weight * history);
        out.insert(k, factor.clamp(MIN_LEAGUE_FACTOR, 1.0));
    }
    out
}

#[derive(Default)]
struct Tally {
    season: SeasonScore,
    /// The titles and their points, sorted into `season.won` at the end.
    won: Vec<(f64, WonTitle)>,
    leagues: i32,
    continental: i32,
    world: i32,
}

/// Every club's finished seasons that scored, by (club, year).
fn tallies(world: &World) -> HashMap<(i32, i32), Tally> {
    let now = current_year(world);
    let factors = league_factors(world);
    let factor_of = |club: i32| {
        let country = world.club_by_game_id(club).map(|c| world.club(c).country).unwrap_or(-1);
        factors.get(&country).copied().unwrap_or(MIN_LEAGUE_FACTOR)
    };
    let mut out: HashMap<(i32, i32), Tally> = HashMap::new();
    fn entry(out: &mut HashMap<(i32, i32), Tally>, club: i32, year: i32) -> &mut Tally {
        let t = out.entry((club, year)).or_default();
        t.season.club = club;
        t.season.year = year;
        t
    }
    for row in &world.mods.awards.club_seasons {
        if row.year >= now || row.position < 1 {
            continue;
        }
        let i = (row.position - 1) as usize;
        let base = match row.division {
            1 => FIRST_DIVISION.get(i).copied().unwrap_or(0.0),
            2 => SECOND_DIVISION.get(i).copied().unwrap_or(0.0),
            _ => 0.0,
        };
        let factor = factors.get(&row.country).copied().unwrap_or(MIN_LEAGUE_FACTOR);
        let t = entry(&mut out, row.club, row.year);
        t.season.points += base * factor;
        t.season.league_position = row.position;
        t.season.division = row.division;
        if row.position == 1 {
            t.season.titles += 1;
            t.won.push((base * factor, WonTitle::League(row.league.clone())));
            if row.division == 1 {
                t.leagues += 1;
            }
        }
    }
    for (index, c) in world.competitions.iter().enumerate() {
        let Some((title, runner_up, national)) = prestige(c.class) else { continue };
        if matches!(c.class, CompetitionKind::StateChampionship) && c.division > 1 {
            continue;
        }
        for record in &c.titles {
            let year = world.game.start_year + record.season - 1;
            if year >= now {
                continue;
            }
            for (club, points, won) in [(record.champion, title, true), (record.runner_up, runner_up, false)] {
                if club < 0 || points <= 0.0 {
                    continue;
                }
                let factor = if national { factor_of(club) } else { 1.0 };
                let t = entry(&mut out, club, year);
                t.season.points += points * factor;
                if won {
                    t.season.titles += 1;
                    t.won.push((points * factor, WonTitle::Competition(CompetitionId(index as u32))));
                    if is_continental(c.class) {
                        t.continental += 1;
                    }
                    if c.class == CompetitionKind::IntercontinentalCup {
                        t.world += 1;
                    }
                }
            }
        }
    }
    for e in world.mods.super_mundial.editions.values() {
        if e.year >= now {
            continue;
        }
        if e.champion_id >= 0 {
            let t = entry(&mut out, e.champion_id, e.year);
            t.season.points += SUPER_MUNDIAL.0;
            t.season.titles += 1;
            t.won.push((SUPER_MUNDIAL.0, WonTitle::SuperMundial));
            t.world += 1;
        }
        if e.runner_up_id >= 0 {
            entry(&mut out, e.runner_up_id, e.year).season.points += SUPER_MUNDIAL.1;
        }
    }
    for t in out.values_mut() {
        t.won.sort_by(|a, b| b.0.total_cmp(&a.0));
        t.season.won = std::mem::take(&mut t.won).into_iter().map(|(_, w)| w).collect();
    }
    out
}

/// The club's name and country, from the save or, for a club gone from it, its last season row.
fn identity(world: &World, club: i32) -> (String, i32) {
    if let Some(c) = world.club_by_game_id(club) {
        let c = world.club(c);
        return (c.name.clone(), c.country);
    }
    world.mods.awards.club_seasons.iter().rev().find(|r| r.club == club).map(|r| (r.name.clone(), r.country)).unwrap_or_default()
}

/// The greatest clubs: every club with points, the highest total first.
pub fn greatest_clubs(world: &World) -> Vec<ClubCoefficient> {
    let recent_from = current_year(world) - RECENT_SEASONS;
    let mut by_club: HashMap<i32, ClubCoefficient> = HashMap::new();
    for t in tallies(world).into_values() {
        let s = &t.season;
        let c = by_club.entry(s.club).or_insert_with(|| ClubCoefficient { club: s.club, ..Default::default() });
        c.total += s.points;
        if s.year >= recent_from {
            c.recent += s.points;
        }
        c.titles += s.titles;
        c.leagues += t.leagues;
        c.continental += t.continental;
        c.world += t.world;
        if s.points > c.best_season || (s.points == c.best_season && s.year > c.best_year) {
            c.best_season = s.points;
            c.best_year = s.year;
        }
    }
    let mut list: Vec<ClubCoefficient> = by_club.into_values().filter(|c| c.total > 0.0).collect();
    for c in &mut list {
        (c.name, c.country) = identity(world, c.club);
    }
    list.sort_by(|a, b| b.total.total_cmp(&a.total).then(b.titles.cmp(&a.titles)).then(a.name.cmp(&b.name)));
    list
}

/// The best seasons ever: one row per club and season, the highest points first.
pub fn best_seasons(world: &World) -> Vec<SeasonScore> {
    let mut list: Vec<SeasonScore> = tallies(world).into_values().map(|t| t.season).filter(|s| s.points > 0.0).collect();
    list.sort_by(|a, b| b.points.total_cmp(&a.points).then(b.titles.cmp(&a.titles)).then(a.year.cmp(&b.year)).then(a.club.cmp(&b.club)));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continental_cups_outweigh_a_domestic_cup() {
        let champions = prestige(CompetitionKind::ChampionsLeague).unwrap();
        let cup = prestige(CompetitionKind::NationalCup).unwrap();
        assert!(champions.0 > cup.0 * 3.0);
        assert!(!champions.2 && cup.2);
    }

    #[test]
    fn the_super_cups_score_below_the_club_world_cup() {
        let world_cup = prestige(CompetitionKind::IntercontinentalCup).unwrap().0;
        assert!(prestige(CompetitionKind::SuperCupD).unwrap().0 < world_cup / 3.0);
        assert!(prestige(CompetitionKind::SuperCupE).unwrap().0 < world_cup / 3.0);
        assert!(SUPER_MUNDIAL.0 > world_cup);
    }

    #[test]
    fn league_titles_and_finishes_go_down_the_table() {
        assert!(FIRST_DIVISION.windows(2).all(|w| w[0] >= w[1]));
        assert!(SECOND_DIVISION[0] < FIRST_DIVISION[FIRST_DIVISION.len() - 1] * 3.0);
    }
}
