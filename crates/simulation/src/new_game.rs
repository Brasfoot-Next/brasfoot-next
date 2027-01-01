// Port of the new game: best.p.dd() (the leagues to choose from the team files), best.p.de()
// (the countries), best.p.dg() (the clubs, the calendar, the leagues and cups, the youth) with
// what it calls: ah(e.t), F(e.g, boolean, ah), al(String), v(String, int, ah), Z.iT(), Z.Ar(),
// f.B(Z, int), f.s(LoadLigaOptions, ...), f.r(int), f.aS(), a.g(), f.aU(), f.c(false), ay.zj(),
// and the state leagues: best.w.dZ(), new w(int), w.dY(), f.o(w, int).

use std::cmp::Ordering;

use neofoot_model::countries;
use neofoot_model::ids::{ClubId, CoachId, CompetitionId, CountryId, PlayerId, StadiumId, StateLeagueId};
use neofoot_model::options::GameOptions;
use neofoot_model::saved::{Club, Coach, Competition, CompetitionKind, Country, Game, Player, Stadium, StateLeague};
use neofoot_model::templates::{LeagueConfig, PlayerTemplate, StateLeagueConfig, TeamTemplate};
use neofoot_model::world::World;

use crate::Sim;

/// `best.O`: a national league the new game offers, with its number of teams.
#[derive(Clone, Debug, PartialEq)]
pub struct LeagueChoice {
    pub country: i32,
    pub teams: i32,
    pub selected: bool,
}

/// What `best.p.dd()` gathers before the "Configurações iniciais" screen.
#[derive(Clone, Debug, Default)]
pub struct NewGame {
    /// `f.bC`: the team files, by level (`p.cN`, the files' order among equals).
    pub templates: Vec<TeamTemplate>,
    /// `f.bD`: teams per country.
    pub team_counts: Vec<i32>,
    /// `f.bE`: Brazilian teams per state.
    pub state_counts: Vec<i32>,
    /// `f.bF`: the leagues to choose (countries with 10 teams, 16 for some).
    pub leagues: Vec<LeagueChoice>,
    /// `f.bG`: the league configurations (`conf_ligas_nacionais`).
    pub configs: Vec<LeagueConfig>,
    /// `w.dv`: the state league configurations (`conf_estadual`, read by `w.ef()`).
    pub state_configs: Vec<StateLeagueConfig>,
}

/// Countries whose league needs 16 teams (Germany, Argentina, Mexico?, England?, France).
const SIXTEEN: [i32; 5] = [3, 11, 97, 104, 72];
/// `aq.rX`: the Brazilian states.
pub const STATES: usize = 27;
/// `aq.sL`: the state league formulas: teams, groups, knockout teams, two rounds (1),
/// relegated.
const STATE_FORMULAS: [[usize; 5]; 11] = [
    [6, 0, 2, 1, 2],
    [8, 0, 4, 1, 2],
    [10, 0, 4, 0, 2],
    [11, 0, 4, 0, 2],
    [12, 0, 4, 0, 2],
    [12, 0, 8, 0, 2],
    [14, 0, 8, 0, 2],
    [16, 4, 2, 0, 2],
    [16, 0, 4, 0, 2],
    [16, 0, 8, 0, 2],
    [20, 4, 2, 0, 4],
];
/// `aq.sO`: the team files of São Paulo's 2021 groups, by rows.
const SAO_PAULO_GROUPS: [&str; 16] = [
    "corinthians_bra", "santoandre_sp", "interlimeirasp_bra", "botafogosp_bra", "saopaulo_bra", "ferroviaria_sp", "pontepreta_bra", "saobento_bra",
    "bragantino_bra", "palmeiras", "ituano_sp", "novorinzontino_sp", "miirassol_sp", "santos", "guaranisp_bra", "saocaetano_bra",
];

impl NewGame {
    /// `p.dd()` with the team files `U.w(false)` read.
    pub fn new(mut templates: Vec<TeamTemplate>, configs: Vec<LeagueConfig>) -> NewGame {
        let mut team_counts = vec![0; countries::COUNTRIES.len()];
        let mut state_counts = vec![0; STATES];
        for t in &templates {
            if t.country >= 0 && (t.country as usize) < team_counts.len() {
                team_counts[t.country as usize] += 1;
                if t.country == 29 && t.state >= 0 && (t.state as usize) < STATES {
                    state_counts[t.state as usize] += 1;
                }
            }
        }
        templates.sort_by(|a, b| b.level.cmp(&a.level));
        let mut leagues = Vec::new();
        for (country, &n) in team_counts.iter().enumerate() {
            let needed = if SIXTEEN.contains(&(country as i32)) { 16 } else { 10 };
            if n >= needed {
                leagues.push(LeagueChoice { country: country as i32, teams: n, selected: false });
            }
        }
        NewGame { templates, team_counts, state_counts, leagues, configs, state_configs: Vec::new() }
    }

    /// `f.t(int)`: the country's league is chosen.
    pub(crate) fn selected(&self, country: i32) -> bool {
        self.leagues.iter().any(|l| l.country == country && l.selected)
    }

    /// `Z.t(int, int)`: the configuration of a division.
    fn config(&self, country: i32, division: i32) -> Option<&LeagueConfig> {
        self.configs.iter().find(|c| c.country == country && c.division == division)
    }

    /// `w.g(int, int)`: the configuration of a state's division.
    fn state_config(&self, state: i32, division: i32) -> Option<&StateLeagueConfig> {
        self.state_configs.iter().find(|c| c.state == state && c.division == division)
    }

    /// All league formats in `new_game` are supported.
    pub fn unported_format(&self, _country: i32) -> bool {
        false
    }
}

/// `f.rU()`: the seasons of the national teams' tournaments for a career starting in `year`.
/// The original offers 2022 and 2023 (the field initialisers being 2022's). Every tournament
/// recurs every 2 or 4 years on its real-world calendar (World Cup in 2022/2026/2030, Euro and
/// Copa América in 2024/2028, Africa and Asian Cups in 2023/2027, Oceania Cup and Finalissima
/// in 2025/2029, Gold Cup and Nations League M in odd years). Only years with the shape of
/// 2022 or 2023 (`year % 4` of 2 or 3) are offered: in the others the Euro or the Copa
/// América falls in the first season, before its qualifiers ever run.
pub fn tournament_cycles(game: &mut Game, year: i32) {
    let offset = |target: i32, period: i32| 1 + (target - year).rem_euclid(period);
    game.world_cup_season = offset(2022, 4);
    game.euro_season = offset(2024, 4);
    game.copa_america_season = offset(2024, 4);
    game.finalissima_season = offset(2025, 4);
    game.africa_cup_season = offset(2023, 4);
    game.asian_cup_season = offset(2023, 4);
    game.oceania_cup_season = offset(2025, 4);
    game.gold_cup_season = offset(2023, 2);
    game.nations_league_m_season = offset(2023, 2);
    game.nations_league_n_season = 1;
}

/// `est.LoadLigaOptions` as `Z.Ar()` fills it.
struct LeagueOptions {
    teams: usize,
    two_rounds: bool,
    groups: i32,
    games_within_group: bool,
    knockout_teams: i32,
    two_legged_knockout: Vec<bool>,
    tiebreak: i32,
    qualify_by_overall_table: bool,
    best_third_places: bool,
    round_count: i32,
    division_name: String,
    /// `nomeLiga` when the configuration names the league; empty for `ad.br(country)`.
    league_name: String,
}

impl Default for LeagueOptions {
    fn default() -> Self {
        LeagueOptions {
            teams: 0,
            two_rounds: true,
            groups: 0,
            games_within_group: true,
            knockout_teams: 0,
            two_legged_knockout: vec![true; 7],
            tiebreak: 0,
            qualify_by_overall_table: false,
            best_third_places: false,
            round_count: 0,
            division_name: String::new(),
            league_name: String::new(),
        }
    }
}

/// `h.a.cN`: by level, then the tie-break number, both descending.
fn by_level(world: &World, a: ClubId, b: ClubId) -> Ordering {
    let (x, y) = (world.club(a), world.club(b));
    y.level.cmp(&x.level).then(y.tiebreak_number.cmp(&x.tiebreak_number))
}

/// `h.a.abm`: by level, reputation, then the tie-break number, all descending.
fn by_level_and_reputation(world: &World, a: ClubId, b: ClubId) -> Ordering {
    let (x, y) = (world.club(a), world.club(b));
    y.level.cmp(&x.level).then(y.reputation.cmp(&x.reputation)).then(y.tiebreak_number.cmp(&x.tiebreak_number))
}

/// `best.n.f(String)` as `h.a.VS` compares club names: without accents.
pub(crate) fn plain(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
            'ç' => 'c',
            'Ç' => 'C',
            'ñ' => 'n',
            'Ñ' => 'N',
            other => other,
        })
        .collect()
}

/// Java's `String.compareTo`: UTF-16 code units.
fn java_compare(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

impl Sim<'_> {
    /// `new best.f()` with the options, and `p.de()`: one country per `best.ac`, each with its
    /// own number drawn (`Z.hr`).
    pub fn start_new_world(&mut self, options: &GameOptions) {
        *self.world = World::default();
        // the field initialisers: the friendlies (f.a) and the friendly tournament (f.L)
        let friendly = CompetitionId(self.world.competitions.len() as u32);
        self.world.competitions.push(Competition { class: CompetitionKind::Friendly, kind: 0, subkind: 0, ..Default::default() });
        self.world.game.friendly = Some(friendly);
        let tournament = CompetitionId(self.world.competitions.len() as u32);
        self.world.competitions.push(Competition { class: CompetitionKind::FriendlyTournament, kind: 15, subkind: 0, ..Default::default() });
        self.world.game.friendly_tournament = Some(tournament);
        // f.aZ = new f.F[4], f.ad = new InfoArquivoSalvoType()
        self.world.game.regional_cups = vec![None; 4];
        self.world.game.summary = Some(Default::default());
        options.apply(&mut self.world.game);
        for info in countries::COUNTRIES.iter() {
            let id = CountryId(self.world.countries.len() as u32);
            let value_hr = self.runtime.rng.fresh_int(50000);
            self.world.countries.push(Country { country: info.id, value_hr, ..Default::default() });
            self.world.game.countries.push(id);
        }
    }

    fn country_of(&self, id: i32) -> CountryId {
        CountryId(self.world.game.countries.iter().position(|&c| self.world.country(c).country == id).expect("p.de() made every country") as u32)
    }

    /// `best.p.dg()` for the leagues chosen in `new_game`, the season starting in `year`
    /// (`f.I(int)`).
    pub fn create_world(&mut self, new_game: &NewGame, options: &GameOptions, year: i32) {
        self.world.game.start_year = year;
        self.world.game.season = 1;
        // p.x(ArrayList): fifteen clubs of each country, every club of a chosen league
        let mut made = vec![0; countries::COUNTRIES.len()];
        for t in &new_game.templates {
            let c = t.country as usize;
            if c >= made.len() {
                continue;
            }
            if made[c] < 15 || new_game.selected(t.country) {
                self.club_from_template(t);
                made[c] += 1;
            }
        }
        // Z.iT()
        for country in self.world.game.countries.clone() {
            let id = self.world.country(country).country;
            let clubs: Vec<ClubId> = self.world.game.clubs.iter().copied().filter(|&c| self.world.club(c).country == id).collect();
            self.world.country_mut(country).clubs_hv.extend(clubs);
        }
        // f.cb(): the grounds by size, a transient list (f.bw)
        // f.r(int), f.aS(), a.g()
        self.year_calendar(year);
        self.assign_day_kinds();
        self.adjust_calendar(year);
        // p.w(ArrayList): the chosen leagues
        for choice in new_game.leagues.iter().filter(|l| l.selected) {
            let country = self.country_of(choice.country);
            self.create_leagues(country, new_game, options);
            self.world.game.league_countries.push(country);
        }
        // p.dg(): with the Série D made from the state leagues or the regional cups, the
        // Brazilian cup is drawn on the first league day ("cD", a.m() or a.l())
        if self.world.game.flag_bc || self.world.game.plays_regionals {
            if let Some(day) = self.world.game.days.iter().position(|d| d.kind == 1) {
                self.add_task(day, 4, true);
            }
        }
        self.schedule_promotion_offers();
        // p.dj(): the clubs' game ids
        let clubs = self.world.game.clubs.clone();
        for (i, &c) in clubs.iter().enumerate() {
            self.world.club_mut(c).id = i as i32;
        }
        self.world.game.next_club_id = clubs.len() as i32;
        // f.aU(): the players' strength, the clubs' surplus players and books
        for p in self.world.game.players.clone() {
            self.initial_strength(p);
        }
        for p in self.world.game.youth_players.clone() {
            self.initial_strength(p);
        }
        for c in clubs.clone() {
            self.list_surplus_players(c);
            self.base_books(c);
        }
        // f.c(false): the youth teams
        for c in clubs {
            self.first_youth_team(c);
        }
        tournament_cycles(&mut self.world.game, year);
        self.coach_market_clubs();
        if self.world.game.plays_all_national_teams {
            self.national_tournaments_new_season();
        }
        if self.world.game.plays_international_clubs {
            self.ensure_continental_competitions();
            self.continental_cups_new_season(false);
        }
        if self.world.game.plays_regionals {
            self.ensure_regional_cups();
            self.regional_cups_new_season();
        }
        if !self.world.game.flag_bc && !self.world.game.plays_regionals {
            // p.df() (no state leagues nor regionals): the Brazilian cup of the first year
            for country in self.world.game.league_countries.clone() {
                if self.world.country(country).country == 29 {
                    let clubs = self.world.country(country).clubs_hv.clone();
                    self.new_cup(country, clubs, options);
                }
            }
        }
        self.sort_clubs_by_name();
    }

    /// The clubs by name (`h.a.VS`).
    pub(crate) fn sort_clubs_by_name(&mut self) {
        let mut clubs = self.world.game.clubs.clone();
        clubs.sort_by(|&a, &b| java_compare(&plain(&self.world.club(a).name), &plain(&self.world.club(b).name)));
        self.world.game.clubs = clubs;
    }

    /// `f.c(false)` for one club: the juniors its team file lacks.
    pub(crate) fn first_youth_team(&mut self, c: ClubId) {
        let club = self.world.club(c);
        if club.league_club && club.reputation >= 3 {
            if club.youth_squad.len() < 12 {
                for position in [0, 1, 2, 3, 3, 4] {
                    self.new_youth_player(c, position, None, false);
                }
            }
        } else if club.youth_squad.len() < 5 {
            for position in [0, 1, 2, 3, 4] {
                self.new_youth_player(c, position, None, false);
            }
        }
    }

    /// `new ah(e.t)`: a club from its team file, with its ground, its coach, its players and
    /// youth players.
    pub(crate) fn club_from_template(&mut self, t: &TeamTemplate) -> ClubId {
        let id = ClubId(self.world.clubs.len() as u32);
        // ah.hr, a field initialiser
        let tiebreak_number = self.runtime.rng.fresh_int(1000) + 1;
        let level = if (1..=25).contains(&t.level) { t.level } else { 10 };
        self.world.clubs.push(Club {
            name: t.name.clone(),
            file_ref: t.file_ref.clone(),
            team_file_id: t.id,
            country: t.country,
            state: t.state,
            reputation: t.reputation,
            color1: t.color1.clone(),
            color2: t.color2.clone(),
            level,
            tiebreak_number,
            base_color: t.base_color,
            classic_rivals: t.classic_rivals.clone(),
            ..Default::default()
        });
        // ah.a(String, int): v(String, int, ah)
        let stadium = self.new_stadium(&t.stadium, t.capacity, id);
        self.world.club_mut(id).stadium = Some(stadium);
        // al(String) with its game id (f.bU())
        self.world.game.last_coach_id += 1;
        let coach = CoachId(self.world.coaches.len() as u32);
        self.world.coaches.push(Coach {
            name: t.coach.clone(),
            id: self.world.game.last_coach_id,
            country: t.coach_country,
            club_id: Some(id),
            reputation: t.reputation,
            ..Default::default()
        });
        self.world.club_mut(id).coach = Some(coach);
        self.world.game.coaches.push(coach);
        for p in &t.players {
            let player = self.player_from_template(p, false, id);
            self.world.game.players.push(player);
            self.world.club_mut(id).squad.push(player);
        }
        for p in &t.youth {
            let player = self.player_from_template(p, true, id);
            self.world.game.youth_players.push(player);
            self.world.club_mut(id).youth_squad.push(player);
        }
        self.choose_penalty_taker(id);
        self.choose_captain(id);
        self.world.game.clubs.push(id);
        id
    }

    /// `new F(e.g, boolean, ah)`
    fn player_from_template(&mut self, t: &PlayerTemplate, youth: bool, club: ClubId) -> PlayerId {
        let name = if t.name.is_empty() || t.name == "TESTE" { self.draw_name(t.country).unwrap_or_default() } else { t.name.clone() };
        let mut p = Player { country: t.country, name, club: Some(club), position: t.position, ..Default::default() };
        p.set_side(t.side);
        p.world_class = t.world_class;
        p.set_star(t.star);
        p.set_potential(t.hash);
        p.status = t.status;
        p.trait1 = t.trait1;
        p.trait2 = t.trait2;
        p.youth = youth;
        p.set_age(t.age);
        p.compute_style();
        let id = PlayerId(self.world.players.len() as u32);
        self.world.players.push(p);
        id
    }

    /// `new v(String, int, ah)`: the capacity split by sector (`N(int)`), the prices of the
    /// club's division (`v.a(1, ah)` at creation, division 0) and the pitch drawn (`h(ah)`).
    fn new_stadium(&mut self, name: &str, capacity: i32, club: ClubId) -> StadiumId {
        let total = if (1000..=120000).contains(&capacity) { capacity } else { 10000 };
        let round = |x: f64| neofoot_model::rng::java_round(x) as i32;
        let mut sectors = vec![0; 4];
        sectors[0] = round(total as f64 * 0.15);
        sectors[2] = round(total as f64 * 0.09);
        sectors[3] = round(total as f64 * 0.009);
        sectors[1] = total - (sectors[0] + sectors[2] + sectors[3]);
        let c = self.world.club(club);
        let prices = neofoot_engine::stadium::default_prices(self.world, 1, club).to_vec();
        let reputation = c.reputation;
        let country = c.country;
        let draw = self.runtime.rng.fresh_int(100);
        let condition = match reputation {
            4.. => i32::from(draw >= 95),
            3 => {
                if draw >= 50 {
                    1
                } else if draw <= 5 {
                    2
                } else {
                    0
                }
            }
            2 => {
                // the original tests 0 after the 15 and never gets there
                if draw >= 50 {
                    1
                } else if draw <= 15 {
                    2
                } else {
                    0
                }
            }
            _ => match draw {
                90.. => 0,
                50.. => 1,
                25.. => 2,
                _ => 3,
            },
        };
        let id = StadiumId(self.world.stadiums.len() as u32);
        self.world.stadiums.push(Stadium { name: name.to_owned(), capacity: sectors, ticket_prices: prices, condition, country, ..Default::default() });
        id
    }

    /// `ah.kH()`: the division's base cash and yearly income.
    pub(crate) fn base_books(&mut self, club: ClubId) {
        let division = self.world.club(club).division as usize;
        let cash = self.starting_cash(club);
        let c = self.world.club_mut(club);
        c.cash = cash;
        c.finances.income_type6 += crate::tables::BASE_INCOME[division][0];
    }

    /// The cash `ah.kH()` gives a club at a new game: its division's base, with the wages on
    /// top outside Brazil when the states play.
    pub fn starting_cash(&self, club: ClubId) -> i64 {
        let c = self.world.club(club);
        let mut cash = crate::tables::BASE_CASH[c.division as usize][0];
        if c.country != 29 && self.world.game.plays_state {
            let wages = self.world.club_wages(club);
            cash = (cash as f64 + 3.2 * wages as f64) as i64;
        }
        cash
    }

    /// `Z.Ar()`: the country's divisions from its best clubs down, each with its table and
    /// fixtures, the clubs outside them, and the cup.
    pub(crate) fn create_leagues(&mut self, country: CountryId, new_game: &NewGame, options: &GameOptions) {
        let id = self.world.country(country).country;
        let mut remaining = self.world.country(country).clubs_hv.clone();
        for &c in &remaining {
            self.world.club_mut(c).league_club = true;
        }
        remaining.sort_by(|&a, &b| by_level(self.world, a, b));
        let all = remaining.clone();
        for division in 1..=4 {
            let config = new_game.config(id, division);
            let defaults = config.is_none_or(|c| c.teams as usize > remaining.len());
            // LoadLigaOptions, with its initialisers where the configuration says nothing
            let mut options = LeagueOptions::default();
            let mut relegated;
            if defaults {
                (options.teams, relegated) = match remaining.len() {
                    20.. => (20, 4),
                    18.. => (18, 2),
                    16.. => (16, 2),
                    14.. => (14, 2),
                    12.. => (12, 2),
                    10.. => (10, 2),
                    _ => (20, 2),
                };
            } else {
                let c = config.expect("checked above");
                options.teams = c.teams as usize;
                options.two_rounds = c.two_rounds;
                options.groups = c.groups;
                options.games_within_group = c.games_within_group;
                options.knockout_teams = c.knockout_teams;
                relegated = c.relegated;
                options.two_legged_knockout = c.two_legged_knockout.clone();
                options.tiebreak = c.tiebreak;
                options.qualify_by_overall_table = c.qualify_by_overall_table;
                options.best_third_places = c.best_third_places;
                options.round_count = c.formula;
                if options.teams <= 10 && relegated > 2 {
                    relegated = 2;
                }
                options.division_name = c.division_name.clone().unwrap_or_default();
                // Z.Ar(): the configuration's name; without one ad.br(country), composed by the screens
                options.league_name = c.name.clone().unwrap_or_default();
            }
            if remaining.len() < options.teams {
                continue;
            }
            // With the state leagues, Brazil's fourth division is made from them every season
            // (a.m(), w.Q(int)): it starts with no club
            let mut clubs: Vec<ClubId> = if division == 4 && id == 29 && self.world.game.plays_state {
                self.world.game.flag_bc = true;
                Vec::new()
            } else {
                remaining[..options.teams].to_vec()
            };
            // Not in the original: Brazil's 96-club Série D (2026+) is split into 16 regional
            // groups of 6 even when state leagues are off.
            let regional_96 = division == 4 && id == 29 && options.teams == 96 && options.groups == 16;
            if regional_96 && !clubs.is_empty() {
                clubs.sort_by_key(|&c| crate::state_leagues::region(self.world.club(c).state));
            }
            // f.B(Z, int)
            let number = self.world.country(country).divisions.len() as i32 + 1;
            let competition = CompetitionId(self.world.competitions.len() as u32);
            let mut league = Competition {
                class: CompetitionKind::NationalLeague,
                kind: 1,
                subkind: number,
                division: number,
                country_ref: Some(country),
                relegated,
                relegated_directly: relegated,
                ..Default::default()
            };
            if let Some(c) = config.filter(|_| !defaults) {
                league.flag_agz = c.relegated_by_group;
                league.relegated_directly = c.relegated_directly;
                // f.B.setVagasSobemPeloMataMata(int): more than two is none
                league.promotion_knockout_places = if c.promotion_places > 2 { 0 } else { c.promotion_places };
                league.two_legged_relegation_playoff = c.two_legged_relegation_playoff.clone();
                league.two_legged_promotion_knockout = c.two_legged_promotion_knockout.clone();
                if c.file_version != 22 || c.relegated_directly == 0 || c.relegated_directly > relegated {
                    league.relegated_directly = relegated;
                }
            }
            self.world.competitions.push(league);
            // f.s(LoadLigaOptions, clubs, 0, null, null, Z, 1, null, false, null, false, f.B)
            self.world.country_mut(country).value_dw += 1;
            let stage_division = self.world.country(country).value_dw;
            let stage_opts = crate::stages::StageOptions {
                teams: options.teams,
                groups: options.groups,
                knockout_teams: options.knockout_teams,
                two_rounds: options.two_rounds,
                two_legged_knockout: options.two_legged_knockout.clone(),
                qualify_by_overall_table: options.qualify_by_overall_table,
                games_within_group: options.games_within_group,
                tiebreak: options.tiebreak,
                best_third_places: options.best_third_places,
                round_count: options.round_count,
                ..Default::default()
            };
            let stage = self.new_league_stage(&stage_opts, &clubs, 0, 1, competition, regional_96);
            {
                let st = self.world.stage_mut(stage);
                st.country_ref = Some(country);
                st.division = stage_division;
                st.division_name = options.division_name.clone();
                st.league_name = options.league_name.clone();
            }
            self.world.competition_mut(competition).league = Some(stage);
            for &c in &clubs {
                self.world.club_mut(c).division = stage_division;
            }
            self.world.country_mut(country).divisions.push(competition);
            remaining.retain(|c| !clubs.contains(c));
        }
        // Z.iV(): the clubs outside the leagues
        let mut outside: Vec<ClubId> =
            self.world.game.clubs.iter().copied().filter(|&c| self.world.club(c).country == id && self.world.club(c).division == 0).collect();
        outside.sort_by(|&a, &b| by_level_and_reputation(self.world, a, b));
        self.world.country_mut(country).clubs.extend(outside);
        // Brazil's cup is drawn here only with the state leagues and neither the Série D made
        // from them, the regional cups nor the new format; otherwise later (p.df(), a.m(), a.l())
        let g = &self.world.game;
        if id != 29 || (g.plays_state && !g.flag_bc && !g.plays_regionals && !options.new_cup_format) {
            self.new_cup(country, all, options);
        }
        if id == 29 && self.world.game.plays_state {
            self.create_state_leagues(new_game);
        }
    }

    /// `w.dZ()`: a state league for every state with at least 6 Brazilian clubs.
    fn create_state_leagues(&mut self, new_game: &NewGame) {
        let mut counts = [0; STATES];
        for &c in &self.world.game.clubs {
            let club = self.world.club(c);
            if club.country == 29 && (0..STATES as i32).contains(&club.state) {
                counts[club.state as usize] += 1;
            }
        }
        for (state, &n) in counts.iter().enumerate() {
            if n >= 6 {
                self.create_state_league(state as i32, new_game);
            }
        }
    }

    /// `new w(int)` and `w.dY()`: the state's clubs from the best down, up to four divisions
    /// while six are left, each with its configuration or the default; the rest outside them.
    fn create_state_league(&mut self, state: i32, new_game: &NewGame) {
        let league = StateLeagueId(self.world.state_leagues.len() as u32);
        self.world.state_leagues.push(StateLeague { state, ..Default::default() });
        self.world.game.state_leagues.push(league);
        let mut remaining: Vec<ClubId> =
            self.world.game.clubs.iter().copied().filter(|&c| self.world.club(c).country == 29 && self.world.club(c).state == state).collect();
        remaining.sort_by(|&a, &b| by_level(self.world, a, b));
        let total = remaining.len();
        for division in 1..=4 {
            if remaining.len() < 6 {
                continue;
            }
            // Not in the original: a formula with more teams than the clubs left for its
            // division (though not more than the state's) throws there; it takes the default.
            let config = new_game.state_config(state, division).filter(|c| {
                let teams = STATE_FORMULAS[c.formula.clamp(0, 10) as usize][0];
                teams <= total && teams <= remaining.len()
            });
            let mut options = crate::stages::StageOptions::default();
            let relegated;
            if let Some(c) = config {
                let formula = STATE_FORMULAS[c.formula.clamp(0, 10) as usize];
                options.teams = formula[0];
                options.groups = formula[1] as i32;
                options.knockout_teams = formula[2] as i32;
                options.two_rounds = formula[3] == 1;
                // ConfigEstadualType.getFinaisIdaVoltaFormatado(): the three finals, then the
                // earlier rounds always two-legged
                options.two_legged_knockout = vec![c.two_legged_finals[0] == 2, c.two_legged_finals[1] == 2, c.two_legged_finals[2] == 2, true, true, true, true];
                relegated = formula[4] as i32;
                options.tiebreak = c.tiebreak;
                if c.formula == 7 || c.formula == 10 {
                    options.games_within_group = false;
                }
                options.format_code = c.formula;
            } else {
                options.teams = 6;
                options.knockout_teams = 2;
                relegated = 2;
                options.format_code = 0;
            }
            // São Paulo's first division with the 2021 groups (usaGrupoPadraoEstadual): the
            // clubs of aq.sO, in that order, drawn by rows, when all sixteen are there
            let mut default_groups = false;
            let mut clubs: Vec<ClubId> = Vec::new();
            if options.format_code == 7 && division == 1 && state == 25 && self.world.game.default_state_groups {
                for file in SAO_PAULO_GROUPS {
                    clubs.extend(remaining.iter().copied().filter(|&c| self.world.club(c).file_ref == file));
                }
                default_groups = clubs.len() == 16;
            }
            if !default_groups {
                clubs = remaining.iter().copied().take(options.teams).collect();
            }
            // f.o(w, int)
            let competition = CompetitionId(self.world.competitions.len() as u32);
            self.world.competitions.push(Competition {
                class: CompetitionKind::StateChampionship,
                kind: 3,
                subkind: state,
                division,
                state_league: Some(league),
                relegated,
                ..Default::default()
            });
            // f.s(options, clubs, 0, null, null, null, 3, w, false, null, default_groups, f.o)
            let stage = self.new_league_stage(&options, &clubs, 0, 3, competition, default_groups);
            self.world.state_league_mut(league).value_dw += 1;
            let stage_division = self.world.state_league(league).value_dw;
            let st = self.world.stage_mut(stage);
            st.state_league = Some(league);
            st.division = stage_division;
            self.world.competition_mut(competition).league = Some(stage);
            self.world.state_league_mut(league).divisions.push(competition);
            remaining.retain(|c| !clubs.contains(c));
        }
        self.world.state_league_mut(league).clubs = remaining;
    }

    /// `Z.a(ArrayList, false, String)` with no cup yet: `new f.f(Z)` and its draw.
    pub(crate) fn new_cup(&mut self, country: CountryId, clubs: Vec<ClubId>, options: &GameOptions) {
        let id = self.world.country(country).country;
        let _ = options;
        if clubs.len() >= 8 && self.world.country(country).cup.is_none() {
            let cup = CompetitionId(self.world.competitions.len() as u32);
            self.world.competitions.push(Competition {
                class: CompetitionKind::NationalCup,
                kind: 2,
                subkind: countries::confederation(id),
                country_ref: Some(country),
                ..Default::default()
            });
            self.world.country_mut(country).cup = Some(cup);
        }
        self.national_cup_draw(country, clubs);
    }

    fn ensure_regional_cups(&mut self) {
        if !self.world.game.regional_cups.is_empty() {
            return;
        }
        for subkind in 0..4 {
            let id = CompetitionId(self.world.competitions.len() as u32);
            self.world.competitions.push(Competition {
                class: CompetitionKind::RegionalCup,
                kind: 10,
                subkind,
                ..Default::default()
            });
            self.world.game.regional_cups.push(Some(id));
        }
    }

    pub(crate) fn ensure_continental_competitions(&mut self) {
        let mut add = |slot: fn(&mut neofoot_model::saved::Game) -> &mut Option<CompetitionId>, class: CompetitionKind, kind: i32, subkind: i32| {
            if slot(&mut self.world.game).is_none() {
                let id = CompetitionId(self.world.competitions.len() as u32);
                self.world.competitions.push(Competition {
                    class,
                    kind,
                    subkind,
                    ..Default::default()
                });
                *slot(&mut self.world.game) = Some(id);
            }
        };
        add(|g| &mut g.champions_league, CompetitionKind::ChampionsLeague, 4, 0);
        add(|g| &mut g.europa_league, CompetitionKind::EuropaLeague, 6, 0);
        add(|g| &mut g.conference_league, CompetitionKind::ConferenceLeague, 12, 0);
        add(|g| &mut g.libertadores, CompetitionKind::Libertadores, 4, 1);
        add(|g| &mut g.copa_sudamericana, CompetitionKind::CopaSudamericana, 6, 1);
        add(|g| &mut g.caf_champions_league, CompetitionKind::CafChampionsLeague, 4, 2);
        add(|g| &mut g.afc_champions_league, CompetitionKind::AfcChampionsLeague, 4, 3);
        add(|g| &mut g.concacaf_champions_cup, CompetitionKind::ConcacafChampionsCup, 4, 4);
        add(|g| &mut g.ofc_champions_league, CompetitionKind::OfcChampionsLeague, 4, 5);
        self.super_cup(CompetitionKind::SuperCupE);
        self.super_cup(CompetitionKind::SuperCupD);
        self.intercontinental_cup();
    }
}

impl Sim<'_> {
    /// `ah.b(String, int)` (`bV.or()`): a human coach takes over a club of the new game. The
    /// club's coach is left without a club, remembering it (`al.lN()`).
    pub fn hire_new_human_coach(&mut self, club: ClubId, name: &str, nationality: i32) -> CoachId {
        if let Some(previous) = self.world.club(club).coach {
            self.remember_last_club(previous);
            self.world.coach_mut(previous).club_id = None;
        }
        self.world.game.last_coach_id += 1;
        let coach = CoachId(self.world.coaches.len() as u32);
        let reputation = self.world.club(club).reputation;
        self.world.coaches.push(Coach {
            name: name.to_owned(),
            id: self.world.game.last_coach_id,
            country: nationality,
            human: true,
            club_id: Some(club),
            reputation,
            ..Default::default()
        });
        let c = self.world.club_mut(club);
        c.coach = Some(coach);
        c.human = true;
        // ah.ks(): nobody listed
        for p in self.world.club(club).squad.clone() {
            let player = self.world.player_mut(p);
            player.listed_for_sale = false;
            player.listed_for_loan = false;
        }
        let club_name = self.world.club(club).name.clone();
        neofoot_engine::messages::send(self.world, coach, 0, 73, club_name, String::new());
        self.world.game.coaches.push(coach);
        self.world.game.human_coaches.push(coach);
        self.world.game.human_clubs.push(club);
        coach
    }
}

/// `bV.cX(int)` for each division of a country: the coach screen sorts the division's table by
/// name (`h.a.VS`, which changes the table's order for good) and lists its clubs without a
/// human coach. One list per division, empty ones included.
pub fn coach_screen_divisions(world: &mut World, country: CountryId) -> Vec<Vec<ClubId>> {
    let mut out = Vec::new();
    for league in world.country(country).divisions.clone() {
        let Some(stage) = world.competition(league).league else {
            out.push(Vec::new());
            continue;
        };
        let mut clubs = world.stage(stage).clubs.clone();
        clubs.sort_by(|&a, &b| java_compare(&plain(&world.club(a).name), &plain(&world.club(b).name)));
        world.stage_mut(stage).clubs = clubs.clone();
        out.push(clubs.into_iter().filter(|&c| !world.club(c).human).collect());
    }
    out
}

#[cfg(test)]
mod format_tests {
    use super::*;

    #[test]
    fn every_league_format_is_made() {
        let config = |country, division, groups, knockout_teams, promotion_places| LeagueConfig { country, division, teams: 20, groups, knockout_teams, promotion_places, ..Default::default() };
        let new_game = NewGame {
            configs: vec![config(1, 1, 0, 0, 0), config(2, 1, 2, 8, 0), config(3, 1, 0, 4, 0), config(4, 2, 0, 0, 2), config(5, 2, 0, 0, 3), config(6, 5, 2, 8, 0)],
            ..Default::default()
        };
        // groups, knockouts and promotion knockouts are ported: no league is locked any more
        for country in 1..=7 {
            assert!(!new_game.unported_format(country), "country {country}");
        }
    }

    #[test]
    fn a_start_four_years_later_has_the_same_tournament_cycles() {
        let cycles = |year| {
            let mut game = Game::default();
            tournament_cycles(&mut game, year);
            (
                game.world_cup_season,
                game.euro_season,
                game.copa_america_season,
                game.africa_cup_season,
                game.asian_cup_season,
                game.oceania_cup_season,
                game.finalissima_season,
                game.gold_cup_season,
                game.nations_league_m_season,
                game.nations_league_n_season,
            )
        };
        // 2022 is the field initialisers of best.f
        let d = Game::default();
        let initial = (
            d.world_cup_season,
            d.euro_season,
            d.copa_america_season,
            d.africa_cup_season,
            d.asian_cup_season,
            d.oceania_cup_season,
            d.finalissima_season,
            d.gold_cup_season,
            d.nations_league_m_season,
            d.nations_league_n_season,
        );
        assert_eq!(cycles(2022), initial);
        // 2023: the branch of f.rU()
        assert_eq!(cycles(2023), (4, 2, 2, 1, 1, 3, 3, 1, 1, 1));
        assert_eq!(cycles(2026), cycles(2022));
        assert_eq!(cycles(2027), cycles(2023));
    }
}
