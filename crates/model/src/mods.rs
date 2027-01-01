//! State the mod systems keep next to a save. The original writes it to files beside the save
//! (`sav/<save>.economia` and so on); here it travels with the world.

use serde::{Deserialize, Serialize};

use crate::labels::CompetitionLabel;
use crate::templates::{LeagueConfig, StateLeagueConfig, TeamTemplate};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModState {
    /// The `IA_INTELIGENTE` switch, written by the mod systems before every day: the AI plays,
    /// spends and earns like a human club, and no club's reputation weighs on its matches.
    /// Off, the game is the original's. Not saved: the switch lives in `bfmod.config`.
    #[serde(skip)]
    pub smart_ai: bool,
    /// `bfmod.Economia`: None until the economy starts on this save (`clubes == null`).
    pub economy: Option<EconomyState>,
    /// The game's pre-season screens are open (`f.aa()` waiting on `cR.pl()` and `cR.AC()`, or
    /// `bV.pl()` in a new game): the season's first day is not looked for until they close. Not
    /// the mod's; kept with the save so a save made then still starts its season.
    #[serde(default)]
    pub pre_season: Option<PreSeason>,
    /// Not in the mod: the player chose his own tactics, so the assistant coach writes none.
    #[serde(default)]
    pub own_tactics: bool,
    /// `bfmod.Premios`, `HallDaFama` and `Clubes`: what the season-end awards keep.
    #[serde(default)]
    pub awards: AwardsState,
    /// `bfmod.Janelas`: the transfer windows.
    #[serde(default)]
    pub windows: WindowsState,
    /// `bfmod.Jornal`'s clock (`sav/<save>.jornal`): None until it first runs on the save.
    #[serde(default)]
    pub news: Option<NewsState>,
    /// `bfmod.Mensal.ultimoMes` (`sav/<save>.mensal`): the last month paid, as year * 100 + month.
    #[serde(default)]
    pub last_month_paid: Option<i32>,
    /// `bfmod.Joias` (`sav/<save>.joias`).
    #[serde(default)]
    pub gems: Vec<Gem>,
    /// `bfmod.Comissao` (`sav/<save>.comissao`): the coaching staff.
    #[serde(default)]
    pub staff: StaffState,
    /// `bfmod.Base.garotos` (`sav/<save>.base`): the kids the youth academy follows, in the order
    /// they were first seen (`LinkedHashMap` by key). None before the academy first runs.
    #[serde(default)]
    pub academy: Option<Vec<AcademyKid>>,
    /// Not in the mod: the juniors who left the human clubs' academies, oldest first.
    #[serde(default)]
    pub academy_graduates: Vec<Graduate>,
    /// Not in the mod: each human club's youth squad at the last check (club game id and
    /// players), to tell who left and how.
    #[serde(default)]
    pub academy_watch: Vec<(i32, Vec<crate::ids::PlayerId>)>,
    /// `bfmod.Torcida` (`sav/<save>.torcida`): the fans' mood beyond the game's own bar.
    #[serde(default)]
    pub fans: FansState,
    /// `bfmod.Patrocinio` (`sav/<save>.patrocinio`): the human club's master sponsor.
    #[serde(default)]
    pub master_sponsor: MasterSponsorState,
    /// `bfmod.Cotas` (`sav/<save>.cotas`): the other sponsorship slots.
    #[serde(default)]
    pub sponsor_slots: SponsorSlotsState,
    /// `bfmod.Investidor` (`sav/<save>.investidor`): investors who want the human club.
    #[serde(default)]
    pub investor: InvestorState,
    /// `bfmod.Patrimonio` (`sav/<save>.patrimonio`): the clubs' infrastructure. None before it
    /// first starts (`estruturas == null`).
    #[serde(default)]
    pub assets: Option<AssetsState>,
    /// `bfmod.Estadios` (`sav/<save>.estadios`): stadiums named after club legends.
    #[serde(default)]
    pub stadiums: StadiumsState,
    /// `bfmod.Emprestimos` (`sav/<save>.emprestimos`): the last match day checked for fines.
    /// None before it first runs on the save.
    #[serde(default)]
    pub loans: Option<LoansState>,
    /// `bfmod.Satelites` (`sav/<save>.satelites`): the multi-club networks. None before the
    /// system first loads on the save.
    #[serde(default)]
    pub satellites: Option<SatellitesState>,
    /// `bfmod.Credito` (`sav/<save>.credito`): the bank's loans. None before it first loads.
    #[serde(default)]
    pub credit: Option<CreditState>,
    /// `bfmod.SuperMundial` (`sav/<save>.supermundial`): the 32-club world cup every four years.
    #[serde(default)]
    pub super_mundial: SuperMundialState,
    /// Not in the mod: the season whose Champions League was drawn with the format of 2024 on.
    #[serde(default)]
    pub real_champions_season: Option<i32>,
    /// `bfmod.CampeonatoBase` (`sav/<save>.base_camp`, `.base_hist`): the national U-20 league.
    #[serde(default)]
    pub youth_league: YouthLeagueState,
    /// `bfmod.Olheiros.observacoes` (`sav/<save>.olheiros`): the players the human sent a scout
    /// to watch, in the order sent (`LinkedHashMap` by key).
    #[serde(default)]
    pub scouting: Vec<ScoutObservation>,
    /// `bfmod.Caixa` (`sav/<save>.caixa`): the human club's finances month by month and its
    /// cash day by day, for the finances window.
    #[serde(default)]
    pub cash_book: CashBook,
    /// `bfmod.Jornal.noticias` (`sav/<save>.noticias`): the newspaper's articles.
    #[serde(default)]
    pub articles: Vec<Article>,
    /// Not in the mod (`BASE_REALISTA`): the realistic academy, its staff, the human's plan and
    /// the AI clubs' youth profiles.
    #[serde(default)]
    pub youth_plan: YouthPlanState,
    /// Not in the original, which keeps one manual price per sector for every match: the prices
    /// of a club's ground in a competition.
    #[serde(default)]
    pub ticket_prices: Vec<TicketPrices>,
    /// Per-club state for additional human coaches in multiplayer (keyed by `Club::id`), so up
    /// to 20 human clubs keep isolated staff, fans, sponsors, investors, scouting, tactics and
    /// cash history with zero sync conflicts. The primary human club keeps using the top-level
    /// fields above for full save backwards compatibility.
    #[serde(default)]
    pub human_clubs: std::collections::BTreeMap<i32, HumanClubState>,
    /// Procedural custom crests created for clubs (e.g. "Criar seu próprio time" in multiplayer),
    /// keyed by `Club::id`. Checked ahead of bundled crests and synced cleanly via CBOR.
    #[serde(default)]
    pub custom_crests: std::collections::BTreeMap<i32, CrestDesign>,
    /// Not in the mod: the leagues and clubs that enter the career in the next season.
    #[serde(default)]
    pub expansion: Option<Expansion>,
}

/// What enters a running career when its next season starts. It carries the clubs themselves, as
/// the database can change, or not be there, by then.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Expansion {
    /// The countries whose national leagues start to be played.
    pub countries: Vec<i32>,
    /// Whether the database's new clubs of the leagues already played enter too.
    pub new_clubs: bool,
    /// The clubs the career does not have.
    pub teams: Vec<TeamTemplate>,
    pub configs: Vec<LeagueConfig>,
    pub state_configs: Vec<StateLeagueConfig>,
}

/// Isolated per-club mod state for human coaches beyond the primary one in multiplayer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HumanClubState {
    #[serde(default)]
    pub own_tactics: bool,
    #[serde(default)]
    pub staff: StaffState,
    #[serde(default)]
    pub fans: FansState,
    #[serde(default)]
    pub master_sponsor: MasterSponsorState,
    #[serde(default)]
    pub sponsor_slots: SponsorSlotsState,
    #[serde(default)]
    pub investor: InvestorState,
    #[serde(default)]
    pub scouting: Vec<ScoutObservation>,
    #[serde(default)]
    pub cash_book: CashBook,
}

/// What a club charges at home in the competitions of a kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TicketPrices {
    /// The club's game id.
    pub club: i32,
    /// `Competition::kind`
    pub kind: i32,
    /// The price of each sector; None for the suggested ones.
    pub prices: Option<[i32; 4]>,
}

/// An article in `bfmod.Jornal` ("Gazeta do Brasfoot").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Article {
    pub id: i32,
    pub date: String,
    pub section: String,
    pub title: String,
    pub body: String,
    pub read: bool,
}

/// An entry of `Olheiros.observacoes`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScoutObservation {
    /// `Temporada.chave` of the player.
    pub key: String,
    /// The report came (status 1); else the scout is still watching (0).
    pub done: bool,
    /// When the scout set off (`c.a.SR.bc()`).
    pub since: i64,
}

/// `bfmod.CampeonatoBase`'s state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YouthLeagueState {
    /// `temporada`: the season of the league; -1 before the first.
    pub season: i32,
    /// `pais`: its country.
    pub country: i32,
    /// `encerrado`
    pub finished: bool,
    /// `clubesIds`, `clubesNomes`: the clubs (game id, name), in the order they were picked.
    pub clubs: Vec<(i32, String)>,
    /// `jogos`
    pub matches: Vec<YouthLeagueMatch>,
    /// `estatisticas`: each player's season, in the order they first played (`LinkedHashMap`).
    pub stats: Vec<YouthLeagueStats>,
    /// `titularesPrioritarios`: the juniors the player always wants in his XI (a `HashSet`).
    pub priority_starters: Vec<String>,
    /// `estiloBase`: -1 automatic, 0 balanced, 1 all-out attack, 2 counter-attack.
    pub style: i32,
    /// `marcacaoBase`
    pub marking: i32,
    /// `ladoBase`
    pub side: i32,
    /// `.base_hist`: the champions, newest first.
    pub history: Vec<YouthLeagueChampion>,
}

impl Default for YouthLeagueState {
    fn default() -> Self {
        YouthLeagueState {
            season: -1,
            country: -1,
            finished: false,
            clubs: Vec::new(),
            matches: Vec::new(),
            stats: Vec::new(),
            priority_starters: Vec::new(),
            style: -1,
            marking: 0,
            side: 0,
            history: Vec::new(),
        }
    }
}

/// `CampeonatoBase.JogoBase`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YouthLeagueMatch {
    pub round: i32,
    /// The calendar day it goes with.
    pub day: i32,
    /// The date shown: day, month (from 1), year.
    pub date: (i32, i32, i32),
    /// The clubs' game ids and names.
    pub home: i32,
    pub away: i32,
    pub home_name: String,
    pub away_name: String,
    pub played: bool,
    pub home_goals: i32,
    pub away_goals: i32,
    pub home_shots: i32,
    pub away_shots: i32,
    pub home_possession: i32,
    pub goals: Vec<YouthLeagueGoal>,
}

/// A goal of `JogoBase.gols`: "14' Dardo Salas (Ass: Patricio Marini) [Paris FC]".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YouthLeagueGoal {
    pub minute: i32,
    /// None for a stand-in (`Aspirante`).
    pub scorer: Option<String>,
    /// The engine's goal kind (`A.dz`): 2 own goal, 3 penalty, 4 free kick.
    pub kind: i32,
    pub assist: Option<String>,
    pub club: String,
}

/// `CampeonatoBase.Estatistica`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YouthLeagueStats {
    pub key: String,
    pub name: String,
    pub country: i32,
    pub position: i32,
    pub age: i32,
    /// The club's game id and name.
    pub club: i32,
    pub club_name: String,
    pub games: i32,
    pub goals: i32,
    pub assists: i32,
    pub rating_sum: f64,
}

impl YouthLeagueStats {
    /// `media()`
    pub fn average(&self) -> f64 {
        if self.games > 0 { self.rating_sum / self.games as f64 } else { 0.0 }
    }
}

/// `CampeonatoBase.HistoricoCampeao`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YouthLeagueChampion {
    pub year: i32,
    pub country: i32,
    pub champion: String,
    pub runner_up: String,
    /// Name, club and goals; None for "-".
    pub top_scorer: Option<(String, String, i32)>,
    /// Name, club and average rating; None for "-".
    pub best_player: Option<(String, String, f64)>,
    /// The player's club's place; -1 for none.
    pub player_position: i32,
}

/// `bfmod.SuperMundial`'s state. The maps are by year.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SuperMundialState {
    /// `coeficientes`: each recorded season's points, by club game id.
    pub coefficients: std::collections::BTreeMap<i32, std::collections::BTreeMap<i32, f64>>,
    /// `sedes`, `cidades`: each edition's host country and the final's city.
    pub hosts: std::collections::BTreeMap<i32, (i32, String)>,
    /// `classificados`: each edition's clubs, in the draw's order once drawn.
    pub qualified: std::collections::BTreeMap<i32, Vec<SuperMundialSlot>>,
    /// `dias`: the calendar days of an edition's seven match days.
    pub days: std::collections::BTreeMap<i32, Vec<i32>>,
    /// `pagos`: the match days already paid.
    pub paid: std::collections::BTreeMap<i32, std::collections::BTreeSet<i32>>,
    /// `edicoes`
    pub editions: std::collections::BTreeMap<i32, SuperMundialEdition>,
    /// `renomeado`: the game's yearly world club cup is the Copa Intercontinental now.
    pub renamed: bool,
    /// The game's friendly tournament has the Super Mundial's name (`f.L.getNome()` equal to
    /// `SuperMundial.NOME`, which the original keeps in the save).
    pub tournament_named: bool,
}

/// `SuperMundial.Vaga`: a club's place in an edition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuperMundialSlot {
    /// The club's game id.
    pub club: i32,
    pub name: String,
    pub country: i32,
    /// The confederation, in `SuperMundial.CONFEDERACOES`' order.
    pub confederation: i32,
    pub route: SuperMundialRoute,
    pub coefficient: f64,
    /// The group, 0 for A; -1 before the draw.
    pub group: i32,
}

/// `Vaga.via`: how a club got its place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SuperMundialRoute {
    /// "Campeão <competition> <year>"
    Champion { competition: CompetitionLabel, year: i32 },
    /// "Ranking"
    Ranking,
    /// "País-sede (<country>)": the host's national champion.
    Host { country: i32 },
    /// "Vaga remanejada": a slot a confederation could not fill.
    Reallocated,
}

/// `SuperMundial.Edicao`: an edition played.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SuperMundialEdition {
    pub year: i32,
    /// The host country; -1 for none.
    pub host: i32,
    pub city: String,
    pub champion: String,
    /// The champion's game id.
    pub champion_id: i32,
    pub runner_up: String,
    /// -1 for none.
    pub runner_up_id: i32,
    /// The best player, top scorer and goalkeeper.
    pub best_player: Option<SuperMundialAward>,
    pub top_scorer: Option<SuperMundialAward>,
    pub goalkeeper: Option<SuperMundialAward>,
}

/// A player the edition names (`Edicao.bola`, `chuteira`, `luva`), with his club then.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SuperMundialAward {
    pub name: String,
    pub club: Option<String>,
    pub goals: i32,
    pub assists: i32,
}

/// `Credito.EstagioPenalidade`, in its order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CreditStage {
    #[default]
    Normal,
    /// `ADVERTENCIA`: late, rating down.
    Warning,
    /// `TRANSFER_BAN`: no signings, 30% of the income seized.
    TransferBan,
    /// `INTERVENCAO`: points lost and forced sales.
    Intervention,
}

/// `Credito.Emprestimo`: a bank loan of a club.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BankLoan {
    pub id: i32,
    pub club: i32,
    /// `valorOriginal`
    pub original: i64,
    /// `saldoDevedor`
    pub balance: i64,
    /// `parcelasTotais`
    pub instalments: i32,
    /// `parcelasPagas`
    pub paid: i32,
    /// `valorParcela`
    pub instalment: i64,
    /// `taxaJurosMensal`
    pub monthly_rate: f64,
    /// `mesesAtraso`: months late.
    pub months_late: i32,
    /// `anoContratacao`
    pub year: i32,
    /// `mesContratacao`
    pub month: i32,
}

/// `Credito.StatusClube`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CreditStatus {
    pub club: i32,
    pub stage: CreditStage,
    /// `pontosDeduzidosAno`
    pub points_deducted: i32,
    /// `anoUltimaDeducao`
    pub last_deduction_year: i32,
    /// `totalRetido`: what the bank took from the club's income.
    pub withheld: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreditState {
    /// `emprestimosPorClube`, by club in insertion order (`LinkedHashMap`).
    pub loans: Vec<(i32, Vec<BankLoan>)>,
    /// `statusPorClube`
    pub statuses: Vec<CreditStatus>,
    /// `proximoId`
    pub next_id: i32,
}

impl Default for CreditState {
    fn default() -> Self {
        CreditState { loans: Vec::new(), statuses: Vec::new(), next_id: 1 }
    }
}

/// `Satelites.Politica`, in its order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SatellitePolicy {
    #[default]
    YoungPlayers,
    Promotion,
    Profit,
}

/// `Satelites.PapelEmprestimo`, in its order; `metaPct` is [`LoanRole::target`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoanRole {
    Starter,
    #[default]
    Regular,
    Reserve,
}

impl LoanRole {
    /// `metaPct`: the share of the games the loanee expects.
    pub fn target(self) -> f64 {
        match self {
            LoanRole::Starter => 0.80,
            LoanRole::Regular => 0.60,
            LoanRole::Reserve => 0.0,
        }
    }
}

/// `Satelites.Vinculo`: a satellite and its parent club, by partnership or ownership.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SatelliteLink {
    pub satellite: i32,
    pub parent: i32,
    /// `comprado`: owned, not a partnership.
    pub owned: bool,
    pub policy: SatellitePolicy,
    /// `taxaAnual`
    pub yearly_fee: i64,
    /// `fimContrato`: the year the partnership ends.
    pub until: i32,
    /// `desdeAno`
    pub since: i32,
    /// `precoPago`
    pub price_paid: i64,
}

/// `Satelites.TaticaSatelite` of an owned satellite.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SatelliteTactic {
    /// `espelhar`: plays the parent's tactic.
    pub mirror: bool,
    /// 0 balanced, 1 all-out attack, 2 counter-attack
    pub style: i32,
    /// 0 light, 1 heavy, 2 very heavy
    pub marking: i32,
    /// 0 through the middle, 1 down the flanks
    pub side: i32,
}

impl Default for SatelliteTactic {
    fn default() -> Self {
        SatelliteTactic { mirror: true, style: 0, marking: 1, side: 0 }
    }
}

/// What a line of a network's history records (`registrarHistorico`); the screens word it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SatelliteEvent {
    Partnership { fee: i64 },
    Renewal { until: i32, fee: i64 },
    Termination { fine: i64 },
    Acquisition { price: i64 },
    ClubSale { price: i64 },
    CashInjection { amount: i64 },
    ProfitWithdrawal { amount: i64, net: i64 },
    Assets { pillar: crate::mods::Pillar, level: i32 },
    Loan { player: String, age: i32, strength: i32, role: LoanRole },
    Return { player: String },
    ToParent { player: String, strength: i32, cost: i64 },
    Definitive { player: String, strength: i32 },
    YouthPull { player: String, age: i32, professional: bool, cost: i64 },
    SellOn { amount: i64, player: Option<String>, buyer: Option<String> },
    AiAcquisition { price: i64, policy: SatellitePolicy },
    AiPartnership { fee: i64 },
    AiLoan { player: String, age: Option<i32> },
    AiPromotion { player: String, strength: i32, cost: i64 },
    AiCession { player: String },
    PlayerSale { player: String, strength: i32, buyer: String, price: i64 },
    /// Not in the mod: the parent renamed its satellite.
    Rebrand { from: String },
    /// Not in the mod: the parent hired or sacked the satellite's coach.
    CoachHired { coach: String },
    CoachSacked { coach: String },
    /// Not in the mod: the season's goals reviewed at the turn.
    GoalsReview { met: i32, total: i32, bonus: i64 },
}

/// One line of the networks' history: year, the clubs' names (data) and the event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SatelliteNote {
    pub year: i32,
    pub parent: Option<String>,
    pub satellite: Option<String>,
    pub event: SatelliteEvent,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SatellitesState {
    /// `vinculos`, by satellite, in insertion order (`LinkedHashMap`).
    pub links: Vec<SatelliteLink>,
    /// `taticas`, by satellite id.
    pub tactics: Vec<(i32, SatelliteTactic)>,
    /// `papeis`, by player key (`Temporada.chave`).
    pub roles: Vec<(String, LoanRole)>,
    /// `historico`, at most 120 lines.
    pub history: Vec<SatelliteNote>,
    /// `ultimaTemporada`
    pub last_season: i32,
    /// `iniciadoRedesIA`
    pub ai_started: bool,
    /// Not in the mod: what a human parent decides for each of its satellites, by satellite id.
    #[serde(default)]
    pub managed: Vec<SatelliteManagement>,
}

/// Not in the mod: the parent's management of one satellite. Board, brand and goals are for an
/// owned satellite; the automatic rules also run for a partner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SatelliteManagement {
    pub satellite: i32,
    /// 0 to 100; 50 is neutral. Moves the satellite's matches by up to 2% either way.
    pub morale: i32,
    pub board: SatelliteBoard,
    pub rules: SatelliteRules,
    /// The goals of `goals_season`.
    pub goals: Vec<SatelliteGoal>,
    pub goals_season: i32,
    /// The season as it goes, read at every tick; the review at the turn uses the last reading.
    pub tracking: SatelliteTracking,
    /// Seasons in a row with most goals missed; the coach goes at two.
    pub failed_seasons: i32,
    pub reviews: Vec<SatelliteReview>,
    /// The parent's loanees at the satellite: (player key, months without a game, his games
    /// and the satellite's games at the last monthly check).
    pub idle: Vec<(String, i32, i32, i32)>,
    /// The month of the last monthly check, 1 to 12.
    pub month: i32,
    /// The first generated crests' pattern; replaced by `crest_design`, kept for older saves.
    pub crest: Option<i32>,
    /// The crest the owner designed, drawn instead of the game's picture.
    pub crest_design: Option<CrestDesign>,
}

/// A crest drawn from its parts (not in the game): the app paints it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct CrestDesign {
    /// The outline: classic shield, round-bottomed shield, crowned shield, circle, oval, octagon.
    pub shape: u8,
    /// The field: plain, stripes, hoops, halves, sash, quarters, chevron, pale, chequers, fess, bend.
    pub pattern: u8,
    /// Field, pattern and trim colours, `#rrggbb`.
    pub colours: [String; 3],
    /// The charge in the middle: none, star, ball, crown, bolt, cross, tower.
    pub emblem: u8,
    /// Stars over the crest, 0 to 5.
    pub stars: u8,
    /// The letters it carries.
    pub text: String,
    /// Where they go: none, centre, band, around (a circle's ring).
    pub text_style: u8,
}

impl Default for CrestDesign {
    fn default() -> Self {
        CrestDesign {
            shape: 0,
            pattern: 1,
            colours: ["#1e3a8a".to_owned(), "#ffffff".to_owned(), "#e8be50".to_owned()],
            emblem: 0,
            stars: 0,
            text: String::new(),
            text_style: 2,
        }
    }
}

impl Default for SatelliteManagement {
    fn default() -> Self {
        SatelliteManagement {
            satellite: -1,
            morale: 50,
            board: SatelliteBoard::default(),
            rules: SatelliteRules::default(),
            goals: Vec::new(),
            goals_season: -1,
            tracking: SatelliteTracking::default(),
            failed_seasons: 0,
            reviews: Vec::new(),
            idle: Vec::new(),
            month: -1,
            crest: None,
            crest_design: None,
        }
    }
}

/// The satellite's board as the parent sets it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SatelliteBoard {
    /// The highest monthly wage the satellite pays a signing.
    pub wage_cap: Option<i64>,
    /// What the satellite may spend on signings in a season.
    pub transfer_budget: Option<i64>,
    /// What it spent on signings this season.
    pub spent: i64,
}

/// The automatic moves between parent and satellite, each on or off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SatelliteRules {
    /// A young player the parent leaves out goes on loan to the satellite when a window opens.
    pub idle_young_down: bool,
    /// A loanee without a game for two months comes back, with no fine.
    pub unused_loan_back: bool,
    /// The satellite's standout joins the parent at the season's turn (owned only).
    pub standout_up: bool,
    /// The parent's squad above 30 sends its spare players on loan when a window opens.
    pub squad_excess_down: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SatelliteGoal {
    Promotion,
    TopFinish { place: i32 },
    RevealYoung { count: i32 },
    Profit,
}

/// The season of a satellite so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SatelliteTracking {
    /// The division at the season's start (1 the first).
    pub division: i32,
    /// The league place now, and the league's size.
    pub position: i32,
    pub clubs: i32,
    pub league_games: i32,
    pub league_total: i32,
    /// Players of 21 or less with 10 games or more for the satellite this season.
    pub young: i32,
    pub start_cash: i64,
    pub cash: i64,
    /// The parent's injections less its withdrawals this season.
    pub injected: i64,
}

/// A season's goals, reviewed at the turn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SatelliteReview {
    pub year: i32,
    pub goals: Vec<(SatelliteGoal, bool)>,
    pub bonus: i64,
    pub coach_sacked: bool,
}

impl SatellitesState {
    pub fn link(&self, satellite: i32) -> Option<&SatelliteLink> {
        self.links.iter().find(|l| l.satellite == satellite)
    }

    pub fn link_mut(&mut self, satellite: i32) -> Option<&mut SatelliteLink> {
        self.links.iter_mut().find(|l| l.satellite == satellite)
    }

    /// `vinculos.put`: replaces in place or adds at the end.
    pub fn put(&mut self, link: SatelliteLink) {
        match self.links.iter_mut().find(|l| l.satellite == link.satellite) {
            Some(l) => *l = link,
            None => self.links.push(link),
        }
    }

    pub fn remove(&mut self, satellite: i32) {
        self.links.retain(|l| l.satellite != satellite);
        self.managed.retain(|m| m.satellite != satellite);
    }

    pub fn management(&self, satellite: i32) -> Option<&SatelliteManagement> {
        self.managed.iter().find(|m| m.satellite == satellite)
    }
}

/// `Emprestimos.temporadaVista`, `diaVisto`
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LoansState {
    pub season_seen: i32,
    pub day_seen: i32,
}

/// `Estadios.Renomeado`: a club's stadium renamed after a legend, once in its history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StadiumRename {
    /// The club's game id.
    pub club: i32,
    pub year: i32,
    pub old: String,
    pub new: String,
    /// The legend's player key.
    pub legend: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StadiumsState {
    /// `renomeados`, by club, in the order they were renamed (`LinkedHashMap`).
    pub renamed: Vec<StadiumRename>,
    /// `nunca`: the player said "never".
    pub never: bool,
    /// `pendente`: the board's proposal waits for the next main screen.
    pub pending: bool,
    /// The proposal on the screen (the original's modal dialog), waiting for an answer.
    #[serde(default)]
    pub shown: bool,
}

/// `Patrimonio.Pilar`, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Pillar {
    /// `ARENA`: the arena's modernization.
    Arena,
    /// `CT`: the training centre and medical department.
    TrainingCentre,
    /// `ACADEMIA`: the youth academy.
    Academy,
    /// `MARKETING`: global marketing.
    Marketing,
}

impl Pillar {
    pub const ALL: [Pillar; 4] = [Pillar::Arena, Pillar::TrainingCentre, Pillar::Academy, Pillar::Marketing];
}

/// `Patrimonio.Estrutura`: a club's infrastructure.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClubAssets {
    /// The club's game id.
    pub id: i32,
    pub arena: i32,
    pub training_centre: i32,
    pub academy: i32,
    pub marketing: i32,
    /// `nomeBaseEstadio`: the stadium's name without its naming-rights brand.
    pub stadium_base_name: String,
    /// `marcaNaming`: the naming-rights brand, empty for none.
    pub naming_brand: String,
    pub naming_yearly: i64,
    /// `fimNaming`: the last year of the naming rights.
    pub naming_until: i32,
    /// `campanhaTemporada`: the season of the last marketing campaign.
    pub campaign_season: i32,
    /// `tipoCampanha`: 1 to 3.
    pub campaign_kind: i32,
    /// `ultimaPeneira`: the season of the last youth trials.
    pub last_trials: i32,
}

impl ClubAssets {
    pub fn level(&self, pillar: Pillar) -> i32 {
        match pillar {
            Pillar::Arena => self.arena,
            Pillar::TrainingCentre => self.training_centre,
            Pillar::Academy => self.academy,
            Pillar::Marketing => self.marketing,
        }
    }

    pub fn set_level(&mut self, pillar: Pillar, level: i32) {
        match pillar {
            Pillar::Arena => self.arena = level,
            Pillar::TrainingCentre => self.training_centre = level,
            Pillar::Academy => self.academy = level,
            Pillar::Marketing => self.marketing = level,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AssetsState {
    /// `estruturas`, in the order the clubs joined (`LinkedHashMap`).
    pub clubs: Vec<ClubAssets>,
    /// `ultimaTemporada`
    pub last_season: i32,
    /// Not saved: `clubs` by id.
    #[serde(skip)]
    pub index: crate::id_index::IdIndex,
}

impl AssetsState {
    pub fn club(&self, id: i32) -> Option<&ClubAssets> {
        let i = self.index.find(self.clubs.len(), id, |i| self.clubs[i].id)?;
        Some(&self.clubs[i])
    }
}

/// `Patrocinio.Contrato.tipo`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MasterKind {
    /// `Fixo`
    Fixed,
    /// `Misto`
    Mixed,
    /// `Arriscado`
    Risky,
}

/// `Patrocinio.Contrato`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MasterContract {
    /// Index into `Patrocinio.MARCAS` (the names are in the catalog).
    pub brand: u16,
    pub kind: MasterKind,
    pub yearly: i64,
    pub bonus_top4: i64,
    pub bonus_league: i64,
    pub bonus_continental: i64,
    /// Seasons left.
    pub years: i32,
}

/// What a master sponsor's season-end bonus paid for (`Patrocinio.fimDeTemporada`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MasterBonusReason {
    /// "{n}º lugar"
    Place(i32),
    /// "título da liga"
    LeagueTitle,
    /// "título continental"
    ContinentalTitle,
}

/// `Patrocinio.historico`: the original keeps the Portuguese sentences.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MasterNote {
    /// "{year}: assinou com {brand} ({kind}) - {description}"
    Signed { year: i32, contract: MasterContract },
    /// "{year}: bônus de {amount} ({reasons})"
    Bonus { year: i32, amount: i64, reasons: Vec<MasterBonusReason> },
    /// "{year}: rescindiu com {brand} (multa de {fine})"
    Ended { year: i32, brand: u16, fine: i64 },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MasterSponsorState {
    /// `atual`: kept after its last season (`anos` 0) until the next one is signed.
    pub contract: Option<MasterContract>,
    pub history: Vec<MasterNote>,
    /// The three offers the player has to choose from (the original's modal dialog, opened by
    /// the tick that drew them); empty when none is waiting.
    #[serde(default)]
    pub offers: Vec<MasterContract>,
}

impl MasterSponsorState {
    /// `Patrocinio.contrato()`: the contract while it has seasons left.
    pub fn active(&self) -> Option<&MasterContract> {
        self.contract.as_ref().filter(|k| k.years > 0)
    }
}

/// `Cotas.Cota`, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SponsorSlot {
    /// `MANGA`
    Sleeve,
    /// `COSTAS`
    Back,
    /// `CALCAO`
    Shorts,
    /// `MATERIAL`: the kit supplier.
    Kit,
    /// `ESTADIO`: the stadium's naming rights.
    Stadium,
    /// `PARCEIRO`: the official partner.
    Partner,
}

impl SponsorSlot {
    pub const ALL: [SponsorSlot; 6] = [SponsorSlot::Sleeve, SponsorSlot::Back, SponsorSlot::Shorts, SponsorSlot::Kit, SponsorSlot::Stadium, SponsorSlot::Partner];

    /// `Cota.peso`: the share of what a master sponsor of the club is worth.
    pub fn weight(self) -> f64 {
        match self {
            SponsorSlot::Sleeve => 0.22,
            SponsorSlot::Back => 0.18,
            SponsorSlot::Shorts => 0.10,
            SponsorSlot::Kit => 0.30,
            SponsorSlot::Stadium => 0.35,
            SponsorSlot::Partner => 0.08,
        }
    }
}

/// `Cotas.Contrato.tipo`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotKind {
    /// `Fixo`
    Fixed,
    /// `Curto`
    Short,
    /// `Com bônus`
    WithBonus,
}

/// Not in the mod: what a message tells the coach about the transfer window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowNews {
    /// The window's last day.
    pub closes: crate::saved::EpochMillis,
    /// Told a week before the end, not at the opening.
    pub last_week: bool,
}

/// `Cotas.Contrato`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlotContract {
    pub slot: SponsorSlot,
    /// Indices into `Economia.MARCA_A` and `Cotas.RAMOS` (the words are in the catalog).
    pub brand: (u16, u16),
    pub kind: SlotKind,
    pub yearly: i64,
    pub bonus: i64,
    pub years: i32,
    /// Offers only: the last day to sign (yyyymmdd); 0 once signed.
    pub valid_until: i32,
}

/// Not in the mod: what the commercial department tells the coach in a message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SponsorNews {
    /// A search ended with offers waiting for an answer.
    Offers { slot: SponsorSlot, count: i32 },
    /// A search ended and nobody came.
    Nobody { slot: SponsorSlot },
    /// The offers waiting went past their date.
    Expired { slot: SponsorSlot },
    /// The deal ran its seasons.
    Ended { slot: SponsorSlot, brand: (u16, u16) },
    /// The automatic sponsors signed an offer.
    Signed { contract: SlotContract },
    /// The automatic sponsors signed a master deal.
    MasterSigned { contract: MasterContract },
    /// The master deal ran its seasons.
    MasterEnded { brand: u16 },
}

impl SponsorNews {
    /// `None` for the master sponsor.
    pub fn slot(&self) -> Option<SponsorSlot> {
        match self {
            SponsorNews::Offers { slot, .. } | SponsorNews::Nobody { slot } | SponsorNews::Expired { slot } | SponsorNews::Ended { slot, .. } => Some(*slot),
            SponsorNews::Signed { contract } => Some(contract.slot),
            SponsorNews::MasterSigned { .. } | SponsorNews::MasterEnded { .. } => None,
        }
    }
}

/// `Cotas.historico`: the original keeps the Portuguese sentences.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SlotNote {
    /// "{year}: {slot} com {brand} ({kind}) - {description}"
    Signed { year: i32, contract: SlotContract },
    /// "{year}: bônus de título das cotas, {amount}"
    TitleBonus { year: i32, amount: i64 },
    /// "{year}: rescindiu {slot} com {brand} (multa de {fine})"
    Ended { year: i32, slot: SponsorSlot, brand: (u16, u16), fine: i64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SponsorSlotsState {
    /// `clube`: the game id of the club the deals are for, -1 for none.
    pub club: i32,
    pub deals: Vec<SlotContract>,
    pub offers: Vec<SlotContract>,
    /// `buscas`: the slots the commercial department is looking for, with the day the answer
    /// arrives (yyyymmdd), in the order of the slots (`EnumMap`).
    pub searches: Vec<(SponsorSlot, i32)>,
    pub history: Vec<SlotNote>,
    /// Not in the mod: the commercial department looks for sponsors and signs the best offer
    /// on its own (the master's and the slots').
    #[serde(default)]
    pub auto: bool,
}

impl Default for SponsorSlotsState {
    fn default() -> Self {
        SponsorSlotsState { club: -1, deals: Vec::new(), offers: Vec::new(), searches: Vec::new(), history: Vec::new(), auto: false }
    }
}

/// `Investidor`'s pending offer: day (yyyymmdd), investor, money now, yearly injection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvestorOffer {
    pub day: i32,
    /// Indices into `Economia.DONO_A` and `DONO_B`.
    pub investor: (u16, u16),
    pub now: i64,
    pub yearly: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvestorState {
    /// `anoSorteado`: the last year the yearly roll was made.
    pub year_drawn: i32,
    /// `anoPago`: the last year the owner's injection was paid.
    pub year_paid: i32,
    /// `anoAvaliado`: the last season the owner judged.
    pub year_judged: i32,
    /// `clube`: the club the patience refers to (game id, -1 for none).
    pub club: i32,
    /// `cobrancas`: seasons in a row below expectations.
    pub complaints: i32,
    /// `dia`, `investidor`, `injecao`, `aporte` (the file writes the offer while `dia` > 0).
    pub offer: Option<InvestorOffer>,
    /// The offer shown to the player (the original's modal dialog), waiting for an answer.
    #[serde(default)]
    pub shown: Option<InvestorOffer>,
}

impl Default for InvestorState {
    fn default() -> Self {
        InvestorState { year_drawn: 0, year_paid: 0, year_judged: 0, club: -1, complaints: 0, offer: None, shown: None }
    }
}

/// `Torcida`'s state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FansState {
    /// `elenco`: the squad last seen, player key and strength, in the order of the Java
    /// `HashMap` it is kept in.
    pub squad: Vec<(String, i32)>,
    /// `base`: the keys of the club's youth players last seen, in the order of the `HashSet`.
    pub academy: Vec<String>,
    /// `motivos`: the last ten reasons the mood moved, oldest first.
    pub reasons: Vec<FanReason>,
}

impl FansState {
    /// The side file had no line (`Clubes.linhas(...).isEmpty()`).
    pub fn is_empty(&self) -> bool {
        self.squad.is_empty() && self.academy.is_empty() && self.reasons.is_empty()
    }
}

/// `Torcida.motivos`: {day, change, why}.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FanReason {
    /// The calendar day's date (`c.a.SR.T()`).
    pub day: i64,
    pub change: i32,
    pub why: FanEvent,
}

/// Why the fans' mood moved; the original keeps the Portuguese sentence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FanEvent {
    /// "Garoto da base {name} sobe ao profissional"
    AcademyPromotion { player: String },
    /// "Chega um craque mundial: {name}"
    WorldStarSigned { player: String },
    /// "Contratação de impacto: {name}"
    ImpactSigning { player: String },
    /// "Venda do ídolo {name} para o {club}"
    IdolSold { player: String, club: String },
    /// "Saída de {name}, um dos melhores do elenco"
    TopPlayerLeft { player: String },
    /// "Novo dono: {investor}" (`Investidor.aceitar`); indices into `Economia.DONO_A`, `DONO_B`.
    NewOwner { investor: (u16, u16) },
    /// "O dono desistiu do clube" (`Investidor.fimDeTemporada`)
    OwnerGaveUp,
    /// "Conforto e hospitalidade da Arena" (`Patrimonio.pagarMes`)
    ArenaComfort,
    /// "Inauguração: {level's name}" (`Patrimonio.evoluir`)
    Inauguration { pillar: Pillar, level: i32 },
    /// "Venda de Naming Rights do estádio ({stadium})" (`Patrimonio.assinarNaming`)
    NamingRightsSold { stadium: String },
    /// The campaign of `Patrimonio.realizarCampanha` (1 to 3).
    Campaign { kind: i32 },
    /// "Estádio rebatizado: {stadium}" (`Estadios.proposta`)
    StadiumRenamed { stadium: String },
    /// "Título do Campeonato de Base Sub-20" (`CampeonatoBase.finalizarTemporada`)
    YouthLeagueTitle,
    /// "Vice-campeão do Campeonato de Base Sub-20"
    YouthLeagueRunnerUp,
}

/// `Base.Garoto`: a kid with his hidden ceiling, followed until 25.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AcademyKid {
    /// `Temporada.chave` of the player.
    pub key: String,
    /// `teto`: the hidden ceiling, 30 to 95.
    pub ceiling: i32,
    /// `idadeDev`: the development age, run by the calendar in the academy and by minutes once
    /// professional.
    pub development_age: f64,
    /// `erro`: the scouts' error in standard deviations, fixed per kid.
    pub scout_error: f64,
    /// `profissional`
    pub professional: bool,
    /// `avisado`: the player was told he is ready.
    pub notified: bool,
    /// `anoEntrada`
    pub year_joined: i32,
    /// `ultimoT`: the season time (season index plus the year's fraction) of the last run.
    pub last_time: f64,
    /// Not in the mod: his strength day by day while in a human club, for his chart.
    #[serde(default)]
    pub progress: Vec<ProgressPoint>,
}

/// Not in the mod: how a junior left a human club's academy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GraduateExit {
    /// Promoted to the club's squad.
    Promoted,
    /// Sold to another club.
    Sold,
    /// Released, left without a club.
    Released,
}

/// Not in the mod: a junior who left a human club's academy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Graduate {
    pub player: crate::ids::PlayerId,
    /// The academy's club game id.
    pub club: i32,
    pub exit: GraduateExit,
    /// The year he left, his age and strength then.
    pub year: i32,
    pub age: i32,
    pub strength: i32,
}

/// Not in the mod: a junior's strength on a day of the human club's academy, for his chart.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgressPoint {
    /// The game day (`World::today_millis`).
    pub day: i64,
    pub strength: i32,
    /// His value at his best slot (the squad's Rating).
    pub rating: i32,
}

/// `Comissao.Cargo`, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StaffRole {
    /// `ANALISTA`: the performance analyst.
    Analyst,
    /// `AUXILIAR`: the assistant coach.
    Assistant,
    /// `PREPARADOR`: the fitness coach.
    FitnessCoach,
}

impl StaffRole {
    pub const ALL: [StaffRole; 3] = [StaffRole::Analyst, StaffRole::Assistant, StaffRole::FitnessCoach];
}

/// `Comissao.Profissional`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StaffMember {
    pub role: StaffRole,
    /// Indices into the mod's first names and surnames (`NOMES`, `SOBRENOMES`; the words are in
    /// the catalog).
    pub name: (u16, u16),
    /// 1 to 5.
    pub level: i32,
    /// Monthly.
    pub salary: i64,
    /// Index into `PERFIS`.
    pub profile: u16,
    /// The year hired; 0 for a candidate.
    pub since: i32,
}

/// `Comissao`'s state: the staff follows the coach, not the club.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StaffState {
    /// `contratados`, one per role, in the order of the roles (`EnumMap`).
    pub hired: Vec<StaffMember>,
    pub candidates: Vec<StaffMember>,
    /// `mesCandidatos`: the month the candidates were drawn for (year * 100 + month), 0 for none.
    pub candidates_month: i32,
}

impl StaffState {
    pub fn hired(&self, role: StaffRole) -> Option<&StaffMember> {
        self.hired.iter().find(|m| m.role == role)
    }
}

/// `Jornal`'s clock: the day and the season it last ran for (`ultimaData`, `ultimaTemporada`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NewsState {
    pub last_day: i64,
    pub last_season: i32,
}

/// `Joias.Joia`: a revealed gem of the youth academies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gem {
    pub key: String,
    pub name: String,
    pub country: i32,
    pub position: i32,
    pub club: Option<String>,
    pub year_revealed: i32,
    pub age_revealed: i32,
    /// `forcaInicial`: -1 (`DA_BASE`) for the academy's gems, developed by `Base`.
    pub initial_strength: i32,
    pub target: i32,
    pub debut: i32,
}

/// `bfmod.Janelas`'s state (`sav/<save>.janelas`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowsState {
    /// `atual`: "year|n" of the window being worked on.
    pub current: Option<String>,
    /// `avisos`: "year|n|abriu", "year|n|fechou", "year|n|semana" (a `HashSet`).
    pub notices: Vec<String>,
    /// `plano`: buyer club id, signings left, budget left (a `LinkedHashMap`).
    #[serde(default)]
    pub plan: Vec<(i32, i64, i64)>,
    /// `planejados`, `executados`, `propostas`, `pedidos`
    #[serde(default)]
    pub planned: i32,
    #[serde(default)]
    pub executed: i32,
    #[serde(default)]
    pub offers: i32,
    #[serde(default)]
    pub requests: i32,
    /// `negocios`: the window's signings by the AI (fee, player, from, to: names).
    #[serde(default)]
    pub deals: Vec<(i64, String, String, String)>,
    /// `PRE`: a pre-season window opened late, its year and first and last day of the year
    /// (`preAno`, `preInicio`, `preFim`; 0 when none).
    pub late_preseason: Option<(i32, i32, i32)>,
}

/// How a club's master sponsorship is paid (`Economia.Clube.tipoPatrocinio`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SponsorshipKind {
    /// `""`: no sponsor yet.
    #[default]
    None,
    /// `Fixo`
    Fixed,
    /// `Misto`
    Mixed,
    /// `Arriscado`
    Risky,
    /// `Ligado ao dono`
    OwnerLinked,
}

/// `Economia.Clube`: an AI club's money as the mod sees it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EconomyClub {
    /// The club's game id.
    pub id: i32,
    pub fortune: i64,
    pub has_owner: bool,
    /// The owner's yearly money.
    pub owner_funding: i64,
    pub owner_since: i32,
    /// The sponsor's brand: indices into the two word lists (`MARCA_A`, `MARCA_B`).
    pub brand: Option<(u16, u16)>,
    pub sponsorship_kind: SponsorshipKind,
    pub sponsorship: i64,
    pub sponsorship_until: i32,
    /// Last year of a new owner's spending spree (0 when none).
    pub project_until: i32,
    /// The owner's name: indices into `DONO_A` and `DONO_B`.
    pub owner_name: Option<(u16, u16)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EconomyState {
    /// In the order the clubs joined (`LinkedHashMap`).
    pub clubs: Vec<EconomyClub>,
    /// Transfers already charged, by signature (a `HashSet`; a sequence in the save as before).
    pub processed: std::collections::BTreeSet<String>,
    pub last_season: i32,
    pub cleaned: bool,
    /// `eventos`: owners arriving and leaving.
    #[serde(default)]
    pub events: Vec<OwnerEvent>,
    /// Not saved: `clubs` by id.
    #[serde(skip)]
    pub index: crate::id_index::IdIndex,
}

/// `Economia.eventos`: {year, club name, "Novo dono" or "Dono saiu"}.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnerEvent {
    pub year: i32,
    pub club: String,
    /// True for a new owner, false for one who left.
    pub arrived: bool,
}

impl EconomyState {
    pub fn club(&self, id: i32) -> Option<&EconomyClub> {
        let i = self.index.find(self.clubs.len(), id, |i| self.clubs[i].id)?;
        Some(&self.clubs[i])
    }

    pub fn club_mut(&mut self, id: i32) -> Option<&mut EconomyClub> {
        let i = self.index.find(self.clubs.len(), id, |i| self.clubs[i].id)?;
        Some(&mut self.clubs[i])
    }
}

/// The season-end awards' history: the side files `.premios` ([`Award`]), `.carreiras`
/// ([`Career`]), `.recordes` ([`RecordMark`]), `.clubes` ([`ClubSeason`]) and `.idolos`
/// ([`Idol`]), each list in the order of its file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AwardsState {
    /// By year, then kind.
    pub awards: Vec<Award>,
    /// Notable careers, also after the player retires (`LinkedHashMap` by key).
    pub careers: Vec<Career>,
    /// The top ten of each record, grouped by [`RecordKind`] in its order.
    pub records: Vec<RecordMark>,
    /// One row per league club and season, by year then club id.
    pub club_seasons: Vec<ClubSeason>,
    /// Each club's ten top scorers and ten most capped players, grouped by club.
    pub idols: Vec<Idol>,
}

/// `Premios.Tipo`, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AwardKind {
    /// `BOLA`
    BallonDor,
    /// `CHUTEIRA`
    GoldenShoe,
    /// `LUVA`
    GoldenGlove,
    /// `GOLDEN_BOY`
    GoldenBoy,
    /// `SELECAO`
    TeamOfTheYear,
    /// `TECNICO`
    CoachOfTheYear,
}

impl AwardKind {
    pub const ALL: [AwardKind; 6] =
        [AwardKind::BallonDor, AwardKind::GoldenShoe, AwardKind::GoldenGlove, AwardKind::GoldenBoy, AwardKind::TeamOfTheYear, AwardKind::CoachOfTheYear];
}

/// `Premios.Premio`: one award of one year. A coach's award has only the name, the club and
/// its country (the other figures stay at zero).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Award {
    pub year: i32,
    pub kind: AwardKind,
    /// The player key (`Temporada.chave`), or `tec|` and the coach's name.
    pub key: String,
    pub name: String,
    /// The club's name then; None for a player without one (`-`).
    pub club: Option<String>,
    pub country: i32,
    pub position: i32,
    pub age: i32,
    pub rating: f64,
    pub goals: i32,
    pub assists: i32,
    pub extra: AwardExtra,
}

/// `Premio.extra`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum AwardExtra {
    #[default]
    None,
    /// The Golden Shoe's goals times the league weight.
    WeightedGoals(f64),
    /// The place in the team of the year.
    Slot(TeamSlot),
    /// The coach of the year's season.
    Coach(CoachSummary),
}

/// The places of the team of the year (`Temporada.selecao`), a 4-3-3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TeamSlot {
    Goalkeeper,
    RightBack,
    CentreBack,
    LeftBack,
    Midfielder,
    Forward,
}

/// `Tecnicos.Candidato.resumo()`: the league campaign and the titles.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CoachSummary {
    pub campaign: Option<LeagueCampaign>,
    pub titles: Vec<SeasonTitle>,
}

/// The coach's club in its national league (`Tecnicos.Campanha` as `resumo()` shows it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LeagueCampaign {
    pub league: CompetitionLabel,
    pub position: i32,
    /// The club's rank in the league by squad strength.
    pub expected: i32,
}

/// A title of a season (`Temporada.titulos`): won, or the runner-up place of a big one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeasonTitle {
    pub runner_up: bool,
    /// The competition's name then. The mod keeps the label it shows, its runs of spaces made
    /// one (`replaceAll("\\s+", " ")`), so that is done on the text.
    pub competition: CompetitionLabel,
}

/// `HallDaFama.Carreira`: a player's whole career, kept after he retires.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Career {
    pub key: String,
    pub name: String,
    pub country: i32,
    pub position: i32,
    pub games: i32,
    pub goals: i32,
    pub assists: i32,
    pub rating_sum: f64,
    pub ratings: i32,
    /// The club's name; None without one (`-`).
    pub club: Option<String>,
    pub age: i32,
    pub last_year: i32,
    /// The last year played before retiring; 0 while active.
    pub retired: i32,
}

impl Career {
    /// `Carreira.nota()`
    pub fn rating(&self) -> f64 {
        if self.ratings > 0 { self.rating_sum / self.ratings as f64 } else { 0.0 }
    }
}

/// `HallDaFama.Recorde`, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RecordKind {
    /// `GOLS`: goals in a season.
    Goals,
    /// `ASSISTENCIAS`
    Assists,
    /// `PARTICIPACOES`: goals and assists.
    Contributions,
    /// `NOTA`: the average rating, with 20 games and 10 ratings at least.
    Rating,
}

impl RecordKind {
    pub const ALL: [RecordKind; 4] = [RecordKind::Goals, RecordKind::Assists, RecordKind::Contributions, RecordKind::Rating];
}

/// `HallDaFama.Marca`: a season's figure in a record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordMark {
    pub kind: RecordKind,
    pub value: f64,
    pub key: String,
    pub name: String,
    /// The club he played most for that season; None for none (`-`).
    pub club: Option<String>,
    pub country: i32,
    pub year: i32,
}

/// `Clubes.Linha`: a league club's season.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClubSeason {
    pub year: i32,
    /// The club's game id.
    pub club: i32,
    pub name: String,
    pub country: i32,
    /// The national league; None for a past season.
    pub league: Option<CompetitionLabel>,
    /// 1 for the first division; 0 without a league.
    pub division: i32,
    pub position: i32,
    /// The league's size.
    pub clubs: i32,
    pub titles: Vec<SeasonTitle>,
    /// The club's top scorer of the season and his goals.
    pub top_scorer: Option<(String, i32)>,
    pub coach: Option<String>,
}

/// `Clubes.Idolo`: a player's games and goals for one club.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Idol {
    /// The club's game id.
    pub club: i32,
    pub key: String,
    pub name: String,
    pub country: i32,
    pub position: i32,
    pub games: i32,
    pub goals: i32,
}

/// `Caixa.Mes`: the season's running totals at the last tick of a month (`yyyymm`), in the order
/// of the income lines then the expense lines.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CashMonth {
    pub month: i32,
    pub season: i32,
    /// The club's game id.
    pub club: i32,
    pub cash: i64,
    pub values: Vec<i64>,
}

/// `Caixa`'s state: the months (`meses`) and the cash of each day shown (`dias`, `yyyymmdd`, at
/// most 400).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CashBook {
    pub months: std::collections::BTreeMap<i32, CashMonth>,
    pub days: std::collections::BTreeMap<i32, i64>,
    /// Not in the mod: the bank loans the player's club took, by month (`yyyymm`); the game
    /// books them under "Multas e outros", the analysis tells them apart.
    #[serde(default)]
    pub borrowed: std::collections::BTreeMap<i32, i64>,
}

/// Not in the mod: a role of a club's youth academy staff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum YouthRole {
    /// Runs the plan: the higher the level, the more rules run on their own.
    Coordinator,
    /// How far the academy looks for kids and how well it reads their ceiling.
    HeadScout,
    /// How fast the juniors develop.
    YouthCoach,
    /// Where the academy's kids go on loan.
    LoanManager,
}

impl YouthRole {
    pub const ALL: [YouthRole; 4] = [YouthRole::Coordinator, YouthRole::HeadScout, YouthRole::YouthCoach, YouthRole::LoanManager];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Not in the mod: what an AI club makes of its academy. It is drawn by country and size and
/// drifts with what the club does over the seasons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum YouthProfile {
    /// Invests in the academy and sells its kids.
    Developer,
    /// A small academy; the squad is bought ready.
    Buyer,
    #[default]
    Balanced,
}

/// Not in the mod: a professional of a club's youth academy staff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YouthStaffMember {
    pub role: YouthRole,
    /// Indices into the staff first names and surnames (`brands::staff`).
    pub name: (u16, u16),
    /// 1 to 5.
    pub level: i32,
    /// Monthly.
    pub salary: i64,
    /// The year hired; 0 for a candidate.
    pub since: i32,
}

/// Not in the mod: one club's academy beyond its kids.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClubYouth {
    /// The club's game id.
    pub club: i32,
    pub profile: YouthProfile,
    pub staff: Vec<YouthStaffMember>,
    /// The season of `spent`, and what the academy spent on kids and scouts in it.
    pub season: i32,
    pub spent: i64,
    /// What the academy did since the profile was last reviewed: kids sold (income), kids
    /// bought (spent) and kids promoted.
    pub sales: i64,
    pub purchases: i64,
    pub promoted: i32,
}

impl ClubYouth {
    pub fn level(&self, role: YouthRole) -> i32 {
        self.staff.iter().find(|m| m.role == role).map_or(0, |m| m.level)
    }

    pub fn hired(&self, role: YouthRole) -> Option<&YouthStaffMember> {
        self.staff.iter().find(|m| m.role == role)
    }
}

/// Not in the mod: the human's academy plan. The cuts are ranks at the kid's position in the
/// squad (1 the best of the position), compared by rating.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YouthPlanRules {
    /// Promote a junior who already rates like the n-th best of his position, or one of 19 whose
    /// ceiling gets there.
    pub promote: bool,
    pub promote_rank: i32,
    /// Release a junior of 17 or more whose ceiling does not reach the n-th best.
    pub release: bool,
    pub release_rank: i32,
    /// Scout and buy kids whose ceiling reaches the n-th best.
    pub recruit: bool,
    pub recruit_rank: i32,
    /// The season's budget for kids and scouts, as a share of the cash, and the most for one
    /// kid, as a share of that budget.
    pub budget_percent: i32,
    pub max_per_kid_percent: i32,
    /// The positions to recruit (goalkeeper, full-back, centre-back, midfielder, forward).
    pub recruit_positions: [bool; 5],
    /// Lend the promoted kids without a place to a club where they start, in a league of this
    /// level at least (11 to 20).
    pub loan: bool,
    pub loan_min_level: i32,
    /// Turn down offers for kids whose ceiling reaches the n-th best.
    pub protect: bool,
    pub protect_rank: i32,
}

impl Default for YouthPlanRules {
    fn default() -> Self {
        YouthPlanRules {
            promote: true,
            promote_rank: 3,
            release: true,
            release_rank: 3,
            recruit: true,
            recruit_rank: 2,
            budget_percent: 5,
            max_per_kid_percent: 50,
            recruit_positions: [true; 5],
            loan: true,
            loan_min_level: 15,
            protect: true,
            protect_rank: 2,
        }
    }
}

/// Not in the mod: what the academy's plan did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum YouthPlanAction {
    Promoted,
    Released,
    Loaned,
    Scouted,
    Bought,
    OfferReceived,
    OfferRefused,
    Sold,
    /// Turned 20: promoted, or released.
    AgeLimitPromoted,
    AgeLimitReleased,
    /// Room made for the year's trials.
    ReleasedForTrials,
    Trials,
}

/// Not in the mod: an entry of the plan's log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YouthPlanEntry {
    /// The game day (`World::today_millis`).
    pub day: i64,
    pub action: YouthPlanAction,
    pub player: String,
    /// The other club, if any.
    pub other: String,
    /// The money involved, or a count.
    pub value: i64,
}

/// Not in the mod: an AI club's offer for one of the human's juniors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YouthOffer {
    pub player: crate::ids::PlayerId,
    /// The buyer's game id.
    pub buyer: i32,
    pub fee: i64,
    pub day: i64,
}

/// Not in the mod: a kid the human's head scout is watching for the plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YouthWatch {
    pub player: crate::ids::PlayerId,
    pub since: i64,
}

/// Not in the mod: the realistic academy's state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct YouthPlanState {
    /// The system ran on this save.
    pub started: bool,
    pub clubs: Vec<ClubYouth>,
    /// The season of the last trials.
    pub trials_season: i32,
    /// The last day the daily work ran, and the last week of the weekly work.
    pub last_day: i64,
    pub last_week: i64,
    pub rules: YouthPlanRules,
    /// The month of the staff candidates, and the candidates.
    pub candidates_month: i32,
    pub candidates: Vec<YouthStaffMember>,
    /// The human club's plan log, newest last.
    pub log: Vec<YouthPlanEntry>,
    pub offers: Vec<YouthOffer>,
    pub watching: Vec<YouthWatch>,
    /// Not saved: `clubs` by club id.
    #[serde(skip)]
    pub index: crate::id_index::IdIndex,
}

impl YouthPlanState {
    pub fn club(&self, id: i32) -> Option<&ClubYouth> {
        Some(&self.clubs[self.position(id)?])
    }

    /// The entry's place in `clubs`.
    pub fn position(&self, id: i32) -> Option<usize> {
        self.index.find(self.clubs.len(), id, |i| self.clubs[i].club)
    }
}

/// What the pre-season screens offer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PreSeason {
    /// `cR.pl()`, "Deseja marcar amistosos?": only at a new season, not in a new game.
    pub friendlies: bool,
    /// A new season (`f.aa()`), whose first day is played when the screens close (`f.V()`);
    /// a new game only looks for it (`bV.AB()`).
    pub new_season: bool,
}
