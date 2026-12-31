//! The mod systems (`bfmod`): what they keep, how they step into the game's simulation and
//! matches, and their own yearly and daily work. Each module ports one `bfmod` class.

pub mod academy;
pub mod assets;
pub mod awards;
pub mod boards;
pub mod cash;
pub mod clock;
pub mod config;
pub mod credit;
pub mod director;
pub mod economy;
pub mod fans;
pub mod investor;
pub mod loans;
pub mod market;
pub mod news;
pub mod performance;
pub mod satellite_management;
pub mod satellites;
pub mod scouts;
pub mod sponsors;
pub mod staff;
pub mod stadiums;
pub mod super_mundial;
pub mod tactics;
pub mod windows;
pub mod youth_league;
pub mod youth_plan;

use std::collections::{HashMap, HashSet};

use neofoot_engine::hooks::MatchHooks;
use neofoot_model::ids::{ClubId, PlayerId};
use neofoot_model::rng::{JavaRandom, RandomSource};
use neofoot_model::runtime::Runtime;
use neofoot_model::world::World;
use neofoot_simulation::SimulationHooks;

use config::{ModConfig, Switch};

/// The mod classes with a `static final Random SORTE`, in the order the Java harness gives them
/// their fixed seeds (`900000 + index`). `Taticas.SORTE` draws from the counter instead.
pub const STATIC_RANDOMS: [&str; 17] = [
    "Comissao", "Base", "Estadios", "Emprestimos", "Cotas", "Credito", "Janelas", "CampeonatoBase", "Economia", "Investidor", "Patrocinio",
    "Mercado", "Patrimonio", "SuperMundial", "Satelites", "Motor",
    // not in the mod: the realistic academy (youth_plan)
    "BaseRealista",
];
pub const STATIC_RANDOM_SEED: i64 = 900_000;

/// The systems' `SORTE`, created when first used.
#[derive(Debug, Default)]
pub struct StaticRandoms {
    randoms: HashMap<&'static str, JavaRandom>,
}

impl StaticRandoms {
    pub fn get(&mut self, rng: &mut RandomSource, class: &'static str) -> &mut JavaRandom {
        let index = STATIC_RANDOMS.iter().position(|&c| c == class).expect("a mod class with a static Random") as i64;
        self.randoms.entry(class).or_insert_with(|| rng.static_random(STATIC_RANDOM_SEED + index))
    }
}

/// The mod as installed: its switches and the state its classes keep in static fields.
#[derive(Debug, Default)]
pub struct ModSystems {
    pub config: ModConfig,
    pub randoms: StaticRandoms,
    market: market::MarketDay,
    /// `BolaDeOuro.ultimaTemporadaAnunciada`
    last_awards_season: i32,
    /// `BolaDeOuro.historicoEm`: the save and day the history was last brought up to date.
    awards_refreshed_at: Option<(Option<String>, i32)>,
    /// `Economia.humanosAntes`: the human clubs at the last tick (by game id).
    humans_before: Option<HashSet<i32>>,
    /// `Janelas.negociados`: the players the window has moved already.
    traded: HashSet<PlayerId>,
    /// Not in the mod: where `Economia.contabilizarTransferencias` stopped last time (the
    /// transfer list's length, its last entry's signature and the first year kept), so the
    /// next pass only reads what came after.
    accounted: Option<(usize, String, i32)>,
    /// Not in the mod: each club's place in the economy's list, by arena index (checked by id
    /// before use).
    economy_slots: Vec<Option<usize>>,
    /// Smart AI: today's market, the players any AI buyer could want with their value
    /// (`market::value`), worked out once a day instead of on every signing.
    smart_market: Option<(i64, std::sync::Arc<Vec<(PlayerId, i32)>>)>,
    /// `Taticas.preparado` and what was written with it, per human club game id.
    prepared_tactics: HashMap<i32, tactics::PreparedTactic>,
    /// `Base.garotos != null`: the academy's state was loaded in this run.
    academy_loaded: bool,
    /// `Base.ultimaVez`
    academy_last_run: Option<(i64, usize, usize)>,
    /// Counts the academy's runs, to notice one inside another.
    academy_generation: u64,
    /// `Torcida.motivos != null`: the clubs whose fans' state was loaded in this run.
    fans_loaded: HashSet<i32>,
    /// `Investidor.save`: the clubs whose investor's state was loaded in this run.
    investor_loaded: HashSet<i32>,
    /// `Investidor.pedidoDeTeste`
    investor_test_request: bool,
    /// `Patrimonio.estruturas != null`: the assets' state was loaded in this run.
    assets_loaded: bool,
    /// Structured newspaper events queued for the app to localize and append to `world.mods.articles`.
    pub pending_news: Vec<news::NewsEvent>,
    /// Not in the mod: what the commercial department has to tell and the coach it works for at
    /// the time, for the app to send to him (the world the systems leave stays as the mod's).
    pub sponsor_news: Vec<(neofoot_model::ids::CoachId, neofoot_model::mods::SponsorNews)>,
    /// `Patrimonio.ultimoMesIA`
    assets_last_month: i32,
    /// `Patrimonio.lesoesTratadas`: the injury end each player's treatment set, by key.
    treated_injuries: HashMap<String, i64>,
    /// The economy as `Economia.tick` last wrote it to its file (the systems after it in the
    /// tick, the loans' fines say, change it in memory only until the next tick).
    pub economy_saved: Option<neofoot_model::mods::EconomyState>,
    /// `Satelites.vinculos != null`: the networks were loaded in this run.
    satellites_loaded: bool,
    /// `Credito.emprestimosPorClube != null`: the bank was loaded in this run.
    credit_loaded: bool,
    /// `Patrimonio.partidasProcessadas`: the matches whose gate was raised.
    gates_applied: HashSet<neofoot_model::ids::MatchId>,
    /// `Mercado.mostrarPropostas`: the offers and loan requests for the human squads the
    /// window made, waiting for the game's offer screen (`a.jm`), in order.
    pub squad_offers: Vec<windows::SquadOffer>,
}

/// The world, the runtime and the mod, for the systems' work: they call one another and each
/// draws from its own `SORTE` ([`sorte!`]).
pub struct Mod<'a> {
    pub world: &'a mut World,
    pub runtime: &'a mut Runtime,
    pub sys: &'a mut ModSystems,
}

impl Mod<'_> {
    pub(crate) fn emit_news(&mut self, event: news::NewsEvent) {
        if !self.world.game.human_coaches.is_empty() {
            self.sys.pending_news.push(event);
        }
    }
}

/// The `static final Random SORTE` of a mod class.
#[macro_export]
macro_rules! sorte {
    ($m:expr, $class:literal) => {
        $m.sys.randoms.get(&mut $m.runtime.rng, $class)
    };
}

impl ModSystems {
    pub fn new(config: ModConfig) -> Self {
        ModSystems { config, last_awards_season: -1, assets_last_month: -1, ..Default::default() }
    }
}

impl ModSystems {
    /// `BolaDeOuro.tick`: what the mod does each time the main screen is built, as far as it is
    /// ported (the windows' calendar).
    pub fn main_screen_tick(&mut self, world: &mut World, runtime: &mut Runtime) {
        world.mods.smart_ai = self.config.on(Switch::SmartAi);
        Mod { world, runtime, sys: self }.main_screen_tick();
    }

    /// A player's action on a mod screen (signing a sponsor, answering an investor, ...), with
    /// the mod's context.
    pub fn with<R>(&mut self, world: &mut World, runtime: &mut Runtime, action: impl FnOnce(&mut Mod) -> R) -> R {
        action(&mut Mod { world, runtime, sys: self })
    }

    /// The staff screen's candidates of the month (`Comissao.candidatos()`).
    pub fn staff_candidates(&mut self, world: &mut World, runtime: &mut Runtime) -> Vec<neofoot_model::mods::StaffMember> {
        Mod { world, runtime, sys: self }.staff_candidates()
    }

    /// `Comissao.contratar`: the candidate at that index of [`Self::staff_candidates`].
    pub fn hire_staff(&mut self, world: &mut World, runtime: &mut Runtime, candidate: usize) -> Result<(), staff::HireError> {
        Mod { world, runtime, sys: self }.hire_staff(candidate)
    }

    /// The juniors screen's promotion of a youth player of the club (`BaseDialog`).
    pub fn promote_junior(&mut self, world: &mut World, runtime: &mut Runtime, club: ClubId, p: PlayerId) -> Result<(), academy::PromoteError> {
        Mod { world, runtime, sys: self }.promote_junior(club, p)
    }

    /// The awards window opened from the toolbar (`BolaDeOuro.mostrarHistorico`): the season it
    /// shows first.
    pub fn open_awards(&mut self, world: &mut World) -> awards::season::Season {
        awards::open_history(world, &mut self.awards_refreshed_at)
    }
}

impl MatchHooks for ModSystems {
    fn tactics_enabled(&self) -> bool {
        self.config.on(Switch::Tactics)
    }

    fn auto_tactics(&self, world: &World, club: ClubId) -> bool {
        let is_human = staff::human_clubs(world).contains(&club);
        is_human && tactics::automatic_for(world, &self.config, club)
    }

    fn analyst_level(&self, world: &World) -> i32 {
        staff::staff_level(world, &self.config, neofoot_model::mods::StaffRole::Analyst)
    }

    fn match_bonus(&self, world: &World, game_match: neofoot_model::ids::MatchId, side: usize) -> f64 {
        let mut bonus = assets::match_bonus(world, &self.config, game_match, side);
        if self.config.on(Switch::Satellites) {
            let g = world.game_match(game_match);
            if let Some(club) = if side == 0 { g.home } else { g.away } {
                bonus *= satellite_management::morale_factor(world, club);
            }
        }
        bonus
    }

    fn on_kickoff(&mut self, world: &mut World, runtime: &mut Runtime, game_match: neofoot_model::ids::MatchId) {
        Mod { world, runtime, sys: self }.satellites_kickoff(game_match);
    }

    fn tactic_directive(&self, world: &World, club: ClubId) -> Option<[i32; 3]> {
        satellites::satellite_directive_in(world, &self.config, club)
    }

    fn on_tick(&mut self, world: &mut World, runtime: &mut Runtime, game_match: neofoot_model::ids::MatchId) {
        Mod { world, runtime, sys: self }.apply_gate(game_match);
    }

    fn prepared_tactic(&self, world: &World, rival: ClubId) -> Option<([i32; 3], i32)> {
        let rival_id = world.club(rival).id;
        let today = world.today_millis() / 86_400_000;
        self.prepared_tactics
            .values()
            .find(|p| p.rival == rival_id && p.day == today)
            .map(|p| (p.applied, p.predicted))
    }
}

impl SimulationHooks for ModSystems {
    fn smart_ai(&self) -> bool {
        self.config.on(Switch::SmartAi)
    }

    fn calendar_break(&self, year: i32) -> Option<[(i32, i32); 2]> {
        (self.config.on(Switch::SuperMundialBreak) && super_mundial::edition_year(year)).then_some(super_mundial::BREAK)
    }

    fn real_champions(&self) -> bool {
        self.config.on(Switch::RealChampions)
    }

    fn game_buyer(&mut self, world: &mut World, runtime: &mut Runtime, player: PlayerId, drawn: Option<ClubId>) -> Option<ClubId> {
        ModSystems::game_buyer(self, world, runtime, player, drawn)
    }

    fn approve_game_sale(&mut self, world: &mut World, runtime: &mut Runtime, player: PlayerId, buyer: ClubId, fee: i32) -> bool {
        ModSystems::approve_game_sale(self, world, runtime, player, buyer, fee)
    }

    fn season_end_screen(&mut self, world: &mut World, runtime: &mut Runtime) {
        awards::season_end(&mut Mod { world, runtime, sys: self });
    }
}
