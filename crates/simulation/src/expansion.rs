//! Not in the original, whose leagues are fixed when a career is made: national leagues and clubs
//! of the database that enter a running career when a season starts. What the career already has
//! stays as it is: its clubs keep their squads, money and history, and only missing clubs come.

use std::collections::HashSet;

use neofoot_model::ids::{ClubId, CountryId};
use neofoot_model::mods::Expansion;
use neofoot_model::options::GameOptions;
use neofoot_model::templates::TeamTemplate;
use neofoot_model::world::World;

use crate::Sim;
use crate::new_game::{NewGame, plain};

/// Whether the career's clubs can be told apart from the database's: a career imported from the
/// original names them by team file, not by the database's ids.
pub fn can_expand(world: &World) -> bool {
    world.game.clubs.iter().all(|&c| {
        let file_ref = &world.club(c).file_ref;
        file_ref.is_empty() || file_ref.contains('/')
    })
}

/// The countries whose national league the career plays.
pub fn played_countries(world: &World) -> Vec<i32> {
    world.game.league_countries.iter().map(|&c| world.country(c).country).collect()
}

/// The database's clubs of some countries the career does not have. A club the database moved to
/// another country (its old id is gone) is one the career has.
pub fn missing_clubs<'a>(world: &World, database: &'a NewGame, countries: &[i32]) -> Vec<&'a TeamTemplate> {
    let refs: HashSet<&str> = database.templates.iter().map(|t| t.file_ref.as_str()).collect();
    let moved: HashSet<String> = world
        .game
        .clubs
        .iter()
        .map(|&c| world.club(c))
        .filter(|c| !refs.contains(c.file_ref.as_str()))
        .map(|c| plain(&c.name).to_lowercase())
        .collect();
    absent_clubs(world, database, countries).into_iter().filter(|t| !moved.contains(&plain(&t.name).to_lowercase())).collect()
}

/// The clubs of some countries the career has neither by id nor by name in the same country.
fn absent_clubs<'a>(world: &World, database: &'a NewGame, countries: &[i32]) -> Vec<&'a TeamTemplate> {
    let key = |country: i32, name: &str| (country, plain(name).to_lowercase());
    let clubs = || world.game.clubs.iter().map(|&c| world.club(c));
    let refs: HashSet<&str> = clubs().map(|c| c.file_ref.as_str()).collect();
    let names: HashSet<(i32, String)> = clubs().map(|c| key(c.country, &c.name)).collect();
    database
        .templates
        .iter()
        .filter(|t| countries.contains(&t.country) && !refs.contains(t.file_ref.as_str()) && !names.contains(&key(t.country, &t.name)))
        .collect()
}

/// The expansion that adds the leagues of `countries` and, with `new_clubs`, the new clubs of the
/// leagues already played. `None` when it would add nothing.
pub fn plan(world: &World, database: &NewGame, countries: &[i32], new_clubs: bool) -> Option<Expansion> {
    let played = played_countries(world);
    let countries: Vec<i32> =
        database.leagues.iter().map(|l| l.country).filter(|c| countries.contains(c) && !played.contains(c)).collect();
    let mut from = countries.clone();
    if new_clubs {
        from.extend(&played);
    }
    let teams: Vec<TeamTemplate> = missing_clubs(world, database, &from).into_iter().cloned().collect();
    if countries.is_empty() && teams.is_empty() {
        return None;
    }
    let configs = database.configs.iter().filter(|c| countries.contains(&c.country)).cloned().collect();
    let state_configs = if countries.contains(&29) { database.state_configs.clone() } else { Vec::new() };
    Some(Expansion { countries, new_clubs, teams, configs, state_configs })
}

impl Sim<'_> {
    /// The expansion waiting for the season, after the leagues it already had were made and the
    /// players' year went by: the new clubs come as the database has them.
    pub(crate) fn expand_world(&mut self) {
        let Some(expansion) = self.world.mods.expansion.take() else { return };
        let played = played_countries(self.world);
        let mut database = NewGame::new(expansion.teams, expansion.configs);
        database.state_configs = expansion.state_configs;
        let countries: Vec<i32> = expansion.countries.into_iter().filter(|c| !played.contains(c)).collect();
        let mut wanted = countries.clone();
        if expansion.new_clubs {
            wanted.extend(&played);
        }
        // looked at again: a club may have been created since the choice
        let teams: Vec<TeamTemplate> = absent_clubs(self.world, &database, &wanted).into_iter().cloned().collect();
        let mut added = Vec::with_capacity(teams.len());
        for t in &teams {
            let Some(country) = self.world.game.countries.iter().copied().find(|&c| self.world.country(c).country == t.country) else { continue };
            let club = self.club_from_template(t);
            self.world.club_mut(club).id = self.world.game.next_club_id;
            self.world.game.next_club_id += 1;
            self.world.country_mut(country).clubs_hv.push(club);
            if played.contains(&t.country) {
                self.enter_played_league(country, club);
            }
            added.push(club);
        }
        for &id in &countries {
            self.start_league(id, &database);
        }
        for &club in &added {
            let players = self.world.club(club).squad.clone();
            let juniors = self.world.club(club).youth_squad.clone();
            for p in players.into_iter().chain(juniors) {
                self.initial_strength(p);
            }
            self.list_surplus_players(club);
            self.base_books(club);
            self.first_youth_team(club);
            // chosen with every strength still at zero when the club was made
            self.choose_penalty_taker(club);
            self.choose_captain(club);
        }
        self.sort_clubs_by_name();
    }

    /// A new club of a league already played waits outside its divisions, before the clubs of a
    /// lower level, and goes up as they do.
    fn enter_played_league(&mut self, country: CountryId, club: ClubId) {
        self.world.club_mut(club).league_club = true;
        let mut outside = std::mem::take(&mut self.world.country_mut(country).clubs);
        self.insert_by_level(&mut outside, club);
        self.world.country_mut(country).clubs = outside;
        let (id, state) = (self.world.club(club).country, self.world.club(club).state);
        if id == 29
            && let Some(league) = self.world.game.state_leagues.iter().copied().find(|&l| self.world.state_league(l).state == state)
        {
            let mut outside = std::mem::take(&mut self.world.state_league_mut(league).clubs);
            self.insert_by_level(&mut outside, club);
            self.world.state_league_mut(league).clubs = outside;
        }
    }

    fn insert_by_level(&self, clubs: &mut Vec<ClubId>, club: ClubId) {
        let level = self.world.club(club).level;
        let at = clubs.iter().position(|&c| self.world.club(c).level < level).unwrap_or(clubs.len());
        clubs.insert(at, club);
    }

    /// A country's league, cup and, for Brazil, state leagues, as a new game makes them.
    fn start_league(&mut self, id: i32, database: &NewGame) {
        let Some(country) = self.world.game.countries.iter().copied().find(|&c| self.world.country(c).country == id) else { return };
        // the options `create_leagues` reads are the career's own, in the world
        let options = GameOptions::default();
        let had_task = self.world.game.flag_bc || self.world.game.plays_regionals;
        self.create_leagues(country, database, &options);
        self.world.game.league_countries.push(country);
        for club in self.world.country(country).clubs_hv.clone() {
            // the clubs it had lived on a small club's cash until now
            let cash = self.starting_cash(club);
            let c = self.world.club_mut(club);
            c.cash = c.cash.max(cash);
        }
        if id != 29 {
            return;
        }
        if self.world.game.flag_bc || self.world.game.plays_regionals {
            // the Brazilian cup is drawn on the first league day ("cD")
            if !had_task && let Some(day) = self.world.game.days.iter().position(|d| d.kind == 1) {
                self.add_task(day, 4, true);
            }
        } else if self.world.country(country).cup.is_none() {
            let clubs = self.world.country(country).clubs_hv.clone();
            self.new_cup(country, clubs, &options);
        }
    }
}

#[cfg(test)]
mod tests {
    use neofoot_engine::hooks::NoSystems;
    use neofoot_model::rng::RandomSource;
    use neofoot_model::runtime::Runtime;
    use neofoot_model::templates::PlayerTemplate;

    use super::*;

    const BRAZIL: i32 = 29;
    const ENGLAND: i32 = 97;

    fn team(country: i32, i: usize) -> TeamTemplate {
        let players = (0..20)
            .map(|p| PlayerTemplate {
                name: format!("Jogador {country} {i} {p}"),
                country,
                age: 24,
                position: [0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4][p],
                status: i32::from(matches!(p, 0 | 2 | 3 | 6 | 7 | 10..=13 | 16 | 17)),
                trait2: 2,
                side: (p % 2) as i32,
                hash: 5,
                ..Default::default()
            })
            .collect();
        TeamTemplate {
            file_ref: format!("{country}/clube-{i}"),
            valid: true,
            country,
            state: if country == BRAZIL { (i % 3) as i32 } else { 0 },
            level: (20 - i as i32 / 4).max(1),
            name: format!("Clube {country} {i:03}"),
            stadium: "Campo".to_owned(),
            capacity: 15000,
            coach: format!("Tecnico {country} {i}"),
            coach_country: country,
            players,
            reputation: if i < 10 { 4 } else { 2 },
            vid: 185,
            color1: "#112233".to_owned(),
            color2: "#ffffff".to_owned(),
            ..Default::default()
        }
    }

    fn database(brazil: usize, england: usize) -> NewGame {
        let teams = (0..brazil).map(|i| team(BRAZIL, i)).chain((0..england).map(|i| team(ENGLAND, i))).collect();
        NewGame::new(teams, Vec::new())
    }

    fn career(mut database: NewGame, country: i32, states: bool) -> (World, Runtime) {
        for l in &mut database.leagues {
            l.selected = l.country == country;
        }
        let mut world = World::default();
        let mut runtime = Runtime::new(RandomSource::deterministic(7));
        let options = GameOptions { plays_state: states, plays_regionals: false, plays_all_national_teams: false, ..Default::default() };
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };
        sim.start_new_world(&options);
        sim.create_world(&database, &options, 2027);
        sim.find_next_day();
        world.game.interactive = false;
        (world, runtime)
    }

    /// Plays until the season given starts.
    fn play_to(world: &mut World, runtime: &mut Runtime, season: i32) {
        let mut hooks = NoSystems::default();
        for _ in 0..2000 {
            if world.season() >= season {
                return;
            }
            crate::advance(world, runtime, &mut hooks);
        }
        panic!("season {season} never came");
    }

    fn country(world: &World, id: i32) -> CountryId {
        world.game.countries.iter().copied().find(|&c| world.country(c).country == id).unwrap()
    }

    fn no_club_twice(world: &World) {
        let (mut refs, mut ids) = (HashSet::new(), HashSet::new());
        for &c in &world.game.clubs {
            assert!(refs.insert(world.club(c).file_ref.clone()), "{} twice", world.club(c).name);
            assert!(ids.insert(world.club(c).id), "game id {} twice", world.club(c).id);
        }
    }

    #[test]
    fn a_league_enters_the_next_season_and_plays_the_ones_after() {
        let (mut world, mut runtime) = career(database(24, 40), BRAZIL, false);
        let before = world.game.clubs.len();
        assert_eq!(before, 24 + 15, "fifteen clubs of a country without a league");
        world.mods.expansion = plan(&world, &database(24, 40), &[ENGLAND], false);
        assert_eq!(world.mods.expansion.as_ref().unwrap().teams.len(), 25);
        let kept: Vec<_> = world.game.clubs.iter().map(|&c| (c, world.club(c).id)).collect();
        assert!(world.country(country(&world, ENGLAND)).divisions.is_empty(), "nothing changes this season");

        play_to(&mut world, &mut runtime, 2);
        assert!(world.mods.expansion.is_none());
        assert_eq!(world.game.clubs.len(), 24 + 40);
        no_club_twice(&world);
        for (c, id) in kept {
            assert_eq!(world.club(c).id, id, "a club keeps its game id");
        }
        let england = country(&world, ENGLAND);
        let first = world.country(england).divisions[0];
        assert_eq!(world.stage(world.competition(first).league.unwrap()).clubs.len(), 20);
        assert!(world.country(england).cup.is_some());
        let newcomer = world.game.clubs.iter().copied().find(|&c| world.club(c).file_ref == "97/clube-19").unwrap();
        assert!(world.club(newcomer).squad.iter().all(|&p| world.player(p).strength > 0));
        assert!(world.club(newcomer).cash > 0 && world.club(newcomer).youth_squad.len() >= 5);
        assert_eq!(world.player(world.club(newcomer).squad[0]).age, 24, "a year older only when his first season ends");

        play_to(&mut world, &mut runtime, 4);
        let titles: Vec<i32> = world.competition(first).titles.iter().map(|t| t.season).collect();
        assert_eq!(titles, [2, 3], "it has champions from its first season on");
        let cups = world.game.national_super_cups.iter().filter(|&&c| world.competition(c).country == ENGLAND).count();
        assert_eq!(cups, 1);
    }

    #[test]
    fn brazil_enters_with_its_state_leagues_and_cup() {
        let (mut world, mut runtime) = career(database(100, 20), ENGLAND, true);
        assert!(world.game.state_leagues.is_empty());
        world.mods.expansion = plan(&world, &database(100, 20), &[BRAZIL], false);
        play_to(&mut world, &mut runtime, 4);
        no_club_twice(&world);
        assert_eq!(world.game.state_leagues.len(), 3);
        let brazil = world.country(country(&world, BRAZIL));
        assert_eq!(brazil.divisions.len(), 4);
        for league in [brazil.divisions[0], brazil.divisions[3], brazil.cup.unwrap()] {
            let titles: Vec<i32> = world.competition(league).titles.iter().map(|t| t.season).collect();
            assert_eq!(titles, [2, 3], "{:?} division {}", world.competition(league).class, world.competition(league).division);
        }
    }

    #[test]
    fn new_clubs_of_a_played_league_wait_outside_its_divisions() {
        let (mut world, mut runtime) = career(database(24, 0), BRAZIL, false);
        assert!(plan(&world, &database(24, 0), &[BRAZIL], true).is_none(), "nothing to add");
        world.mods.expansion = plan(&world, &database(26, 0), &[], true);
        play_to(&mut world, &mut runtime, 2);
        assert_eq!(world.game.clubs.len(), 26);
        let outside = &world.country(country(&world, BRAZIL)).clubs;
        for name in ["29/clube-24", "29/clube-25"] {
            assert!(outside.iter().any(|&c| world.club(c).file_ref == name && world.club(c).division == 0), "{name}");
        }
        play_to(&mut world, &mut runtime, 4);
        no_club_twice(&world);
    }

    #[test]
    fn a_club_known_by_its_name_is_not_added_again() {
        let (world, _) = career(database(20, 0), BRAZIL, false);
        let mut other = database(20, 0);
        for t in &mut other.templates {
            t.file_ref = format!("outro/{}", t.file_ref);
            t.name = t.name.to_uppercase();
        }
        assert!(plan(&world, &other, &[], true).is_none());
    }

    #[test]
    fn a_club_the_database_moved_to_another_country_is_not_added_again() {
        let (world, _) = career(database(20, 20), BRAZIL, false);
        // the same name in two countries is two clubs, unless the career's one left the database
        let mut moved = team(BRAZIL, 90);
        moved.name = "Clube 97 003".to_owned();
        let mut teams = database(20, 20).templates;
        teams.push(moved);
        assert_eq!(plan(&world, &NewGame::new(teams.clone(), Vec::new()), &[], true).unwrap().teams.len(), 1);
        teams.retain(|t| t.file_ref != "97/clube-3");
        assert!(plan(&world, &NewGame::new(teams, Vec::new()), &[], true).is_none());
    }
}
