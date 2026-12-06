//! A career open in the app: the world, the state kept outside the save and the mod systems,
//! loaded from this app's `.bfn` or migrated once from an original `.s22`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use brasfoot_model::ids::{ClubId, MatchId};
use brasfoot_model::rng::RandomSource;
use brasfoot_model::runtime::Runtime;
use brasfoot_model::world::World;
use brasfoot_persistence::native::SaveMeta;
#[cfg(not(target_arch = "wasm32"))]
use brasfoot_persistence::native::{read_save, write_save};
use brasfoot_systems::ModSystems;
use brasfoot_model::options::GameOptions;
use brasfoot_simulation::Sim;
use brasfoot_simulation::friendlies::{FriendlyAnswer, TournamentFormula};
use brasfoot_simulation::human::HumanDecisions;
use brasfoot_simulation::human::substitutions::MatchGrid;
use brasfoot_simulation::new_game::NewGame;
use brasfoot_systems::config::ModConfig;

use crate::game_files::GameFiles;
#[cfg(not(target_arch = "wasm32"))]
use crate::game_files::{data_dir, file_stem};

pub struct Career {
    pub world: World,
    pub runtime: Runtime,
    pub systems: ModSystems,
    /// The `.bfn` this career is saved to.
    pub path: PathBuf,
    /// A save still being written on its own thread (`Career::save_in_background`).
    #[cfg(not(target_arch = "wasm32"))]
    pending_save: Option<std::thread::JoinHandle<Result<(), String>>>,
    /// A save still being written to IndexedDB.
    #[cfg(target_arch = "wasm32")]
    pending_save: Option<crate::web_saves::Outcome>,
    autosave: Autosave,
}

/// The fields of `best.f` the autosave of `f.ap()` keeps, all transient.
#[derive(Default)]
struct Autosave {
    /// `bJ`: the stops counted towards the next save of "A cada 3 jogos".
    games: i32,
    /// `bM`: the season started (`cR.pn()`) with "Início do ano": the next stop saves.
    year_start: bool,
    /// The match the player was last stopped for, `None` before the first look. The first
    /// stop after opening a career does not save (`bL`, set by `bV.oq()` and the load in `c.a`
    /// and cleared by the next `ap()`).
    seen: Option<Option<MatchId>>,
}

/// A save still on its thread is finished before the career goes away (closing the career or
/// the app).
#[cfg(not(target_arch = "wasm32"))]
impl Drop for Career {
    fn drop(&mut self) {
        if let Some(Err(e)) = self.wait_for_save() {
            eprintln!("save failed: {e}");
        }
    }
}

/// Why something could not be done, for the screens to explain.
#[derive(Debug)]
pub enum CareerError {
    Read(String),
    /// A part of the game not ported yet was reached; the day stopped there.
    NotPortedYet(String),
}

impl Career {
    pub fn empty() -> Self {
        Career {
            world: World::default(),
            runtime: Runtime::new(RandomSource::from_clock()),
            systems: ModSystems::new(ModConfig::default()),
            path: PathBuf::new(),
            pending_save: None,
            autosave: Autosave::default(),
        }
    }

    fn new(world: World, path: PathBuf, files: &GameFiles) -> Self {
        let mut runtime = Runtime::new(RandomSource::from_clock());
        runtime.names = files.name_lists();
        runtime.screens = true;
        #[cfg(not(target_arch = "wasm32"))]
        let config = std::fs::read_to_string(files.dir.join("bfmod.config")).unwrap_or_default();
        #[cfg(target_arch = "wasm32")]
        let config = String::new();
        let mut config = ModConfig::parse(&config);
        // the app plays with the smart AI unless bfmod.config turns it off
        config.default_on(brasfoot_systems::config::Switch::SmartAi);
        config.default_on(brasfoot_systems::config::Switch::SuperMundialBreak);
        config.default_on(brasfoot_systems::config::Switch::RealChampions);
        config.default_on(brasfoot_systems::config::Switch::RealisticYouth);
        Career {
            world,
            runtime,
            systems: ModSystems::new(config),
            path,
            pending_save: None,
            autosave: Autosave::default(),
        }
    }

    /// Migrates an original save (read only) into a new `.bfn` of this app.
    pub fn import(s22: &Path, files: &GameFiles) -> Result<Self, CareerError> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (s22, files);
            return Err(CareerError::Read("Importação não suportada na web".to_string()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let bytes = std::fs::read(s22).map_err(|e| CareerError::Read(e.to_string()))?;
            // a save the importer does not understand yet must not take the app down
            let mut world = catch_unwind(AssertUnwindSafe(|| brasfoot_persistence::import::import_s22(bytes)))
                .map_err(|panic| CareerError::Read(panic.downcast_ref::<String>().cloned().unwrap_or_default()))?
                .map_err(|e| CareerError::Read(format!("{e:?}")))?;
            brasfoot_persistence::import::import_mods(s22, &mut world);
            let path = data_dir().join("saves").join(format!("{}.bfn", file_stem(s22)));
            let mut career = Career::new(world, path, files);
            career.save(Some(s22)).map_err(CareerError::Read)?;
            Ok(career)
        }
    }

    pub fn open(bfn: &Path, files: &GameFiles) -> Result<Self, CareerError> {
        #[cfg(not(target_arch = "wasm32"))]
        let (meta, mut world) = read_save::<World>(bfn).map_err(|e| CareerError::Read(format!("{e:?}")))?;
        #[cfg(target_arch = "wasm32")]
        let (_meta, mut world) = {
            let bytes = crate::web_saves::read(&save_stem(bfn)).ok_or_else(|| CareerError::Read("save not found".to_owned()))?;
            brasfoot_persistence::native::decode_save::<World>(&bytes[..]).map_err(|e| CareerError::Read(format!("{e:?}")))?
        };
        // the original's load relinks the transfer history by the numbers of the save (g.b.Aj)
        world.relink_transfers();
        #[cfg(not(target_arch = "wasm32"))]
        let migrated_mods = if world.mods == brasfoot_model::mods::ModState::default()
            && let Some(ref s22) = meta.imported_from
        {
            let s22_path = Path::new(s22);
            if s22_path.exists() {
                brasfoot_persistence::import::import_mods(s22_path, &mut world);
                world.mods != brasfoot_model::mods::ModState::default()
            } else {
                false
            }
        } else {
            false
        };
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut career = Career::new(world, bfn.to_owned(), files);
        #[cfg(not(target_arch = "wasm32"))]
        if migrated_mods {
            let imported = meta.imported_from.as_deref().map(Path::new);
            let _ = career.save(imported);
        }
        Ok(career)
    }

    /// Writes the save now, waiting for it.
    pub fn save(&mut self, imported_from: Option<&Path>) -> Result<(), String> {
        let meta = self.save_meta(imported_from);
        #[cfg(not(target_arch = "wasm32"))]
        {
            // one writer at a time: the save of the button may still be on its thread
            if let Some(Err(e)) = self.wait_for_save() {
                return Err(e);
            }
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            write_save(&self.path, &meta, &self.world).map_err(|e| format!("{e:?}"))
        }

        #[cfg(target_arch = "wasm32")]
        {
            self.web_save(meta)
        }
    }

    /// Encodes the save and hands it to IndexedDB; the outcome comes in [`Self::finished_save`].
    #[cfg(target_arch = "wasm32")]
    fn web_save(&mut self, meta: SaveMeta) -> Result<(), String> {
        let bytes = brasfoot_persistence::native::encode_save(&meta, &self.world).map_err(|e| format!("{e:?}"))?;
        let outcome = crate::web_saves::Outcome::default();
        crate::web_saves::write(&save_stem(&self.path), bytes, outcome.clone());
        self.pending_save = Some(outcome);
        Ok(())
    }

    /// The save of the "Salvar" entry: the world is copied now (a fraction of a second) and
    /// encoded and written on its own thread, so the screen goes on. [`Self::finished_save`]
    /// tells when it is done.
    pub fn save_in_background(&mut self) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(Err(e)) = self.wait_for_save() {
                return Err(e);
            }
            let meta = self.save_meta(None);
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let (path, world) = (self.path.clone(), self.world.clone());
            let handle = std::thread::Builder::new()
                .name("save".into())
                .spawn(move || write_save(&path, &meta, &world).map_err(|e| format!("{e:?}")))
                .map_err(|e| e.to_string())?;
            self.pending_save = Some(handle);
            Ok(())
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.save(None)
        }
    }

    /// Whether a save is still being written.
    pub fn saving(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.pending_save.as_ref().is_some_and(|h| !h.is_finished());
        #[cfg(target_arch = "wasm32")]
        self.pending_save.as_ref().is_some_and(|o| o.borrow().is_none())
    }

    /// The outcome of the save on its thread, once, when it has finished.
    pub fn finished_save(&mut self) -> Option<Result<(), String>> {
        #[cfg(not(target_arch = "wasm32"))]
        if self.pending_save.as_ref().is_some_and(|h| h.is_finished()) {
            return self.wait_for_save();
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(outcome) = self.pending_save.as_ref().and_then(|o| o.borrow_mut().take()) {
            self.pending_save = None;
            return Some(outcome);
        }
        None
    }

    /// `f.ap()`'s autosave, looked at on every frame: true when the player has just been
    /// stopped for a match (`ay()`) and `autoSalvar` asks for a save there. "A cada 3 jogos"
    /// counts like the original, saving on every fourth stop.
    pub fn autosave_due(&mut self) -> bool {
        let waiting = self.human_waiting().map(|(_, m)| m);
        let Some(seen) = self.autosave.seen.replace(waiting) else { return false };
        if waiting.is_none() || waiting == seen {
            return false;
        }
        match self.world.game.autosave {
            1 if self.autosave.games >= 3 => {
                self.autosave.games = 0;
                true
            }
            1 => {
                self.autosave.games += 1;
                false
            }
            2 => true,
            3 if self.autosave.year_start => {
                self.autosave.year_start = false;
                true
            }
            _ => false,
        }
    }

    /// Waits for the save on its thread, if any, and gives its outcome.
    #[cfg(not(target_arch = "wasm32"))]
    fn wait_for_save(&mut self) -> Option<Result<(), String>> {
        let handle = self.pending_save.take()?;
        Some(handle.join().unwrap_or_else(|_| Err("the save thread panicked".into())))
    }

    /// The save's header, and the numbers the original gives before saving.
    fn save_meta(&mut self, imported_from: Option<&Path>) -> SaveMeta {
        let club = self.human_club().map(|c| self.world.club(c).name.clone()).unwrap_or_default();
        let coach = self.world.game.human_coaches.first().map(|&c| self.world.coach(c).name.clone()).unwrap_or_default();
        let f = self.runtime.clock.fields(self.world.today_millis());
        let meta = SaveMeta {
            format_version: brasfoot_persistence::native::FORMAT_VERSION,
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            club,
            coach,
            date: format!("{:04}-{:02}-{:02}", f.year, f.month + 1, f.day),
            season: self.world.season(),
            #[cfg(not(target_arch = "wasm32"))]
            saved_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            #[cfg(target_arch = "wasm32")]
            saved_at: web_time::SystemTime::now().duration_since(web_time::SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            imported_from: imported_from.map(|p| p.display().to_string()),
        };
        // the original's save numbers the players for the transfer history (g.b.Ai) and the
        // competitions for the players' records (g.b.Ag)
        self.world.number_players_for_save();
        self.world.number_competitions_for_save();
        meta
    }

    /// The player's club (`best.f.B()`).
    pub fn human_club(&self) -> Option<ClubId> {
        self.world.game.human_coaches.iter().find_map(|&c| self.world.coach(c).club_id)
    }

    /// `best.f.ay()`: the first human club playing today whose line-up is not confirmed yet,
    /// with its match.
    pub fn human_waiting(&self) -> Option<(ClubId, MatchId)> {
        if self.world.game.season_over {
            return None;
        }
        let day = self.world.game.days.get(self.world.game.day.max(0) as usize)?;
        for &m in &day.matches {
            let g = self.world.game_match(m);
            for club in [g.home, g.away].into_iter().flatten() {
                let c = self.world.club(club);
                let played = if g.home == Some(club) { &g.home_played } else { &g.away_played };
                if c.human && (!c.lineup_set || played.is_empty()) {
                    return Some((club, m));
                }
            }
        }
        None
    }

    /// Days can be played while every club is the AI's: the player's side of a match day is
    /// not ported yet.
    pub fn can_advance(&self) -> bool {
        self.world.game.human_clubs.is_empty() && self.human_club().is_none()
    }

    /// One match day (`c.a.SR.V()`). A part not ported yet undoes the day.
    /// `best.p.dg()` from the game folder's teams: the new career's world, before its coaches.
    pub fn create(new_game: &NewGame, options: &GameOptions, year: i32, files: &GameFiles) -> Result<Career, CareerError> {
        let mut career = Career::new(World::default(), PathBuf::new(), files);
        let result = catch_unwind(AssertUnwindSafe(|| {
            let mut sim = Sim { world: &mut career.world, runtime: &mut career.runtime, hooks: &mut career.systems, human: None };
            sim.start_new_world(options);
            sim.create_world(new_game, options, year);
        }));
        result.map_err(|panic| CareerError::NotPortedYet(panic_text(panic)))?;
        Ok(career)
    }

    /// `ah.b(String, int)`: a human coach takes the club.
    pub fn add_human_coach(&mut self, club: ClubId, name: &str, nationality: i32) {
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.hire_new_human_coach(club, name, nationality);
    }

    fn sim(&mut self) -> Sim<'_> {
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }
    }

    /// `jH.AU()`: the pre-season friendly tournament (`f.L.a`).
    pub fn create_friendly_tournament(&mut self, clubs: Vec<ClubId>, formula: TournamentFormula, name: &str, city: &str, draw: bool) {
        self.sim().create_friendly_tournament(clubs, formula, name, city, draw);
    }

    /// `f.a.L(ah)`: the friendly days the club is free on.
    pub fn friendly_dates(&mut self, club: ClubId) -> Vec<usize> {
        self.sim().friendly_dates(club)
    }

    /// `f.a.a(ah, ah, int, int)`
    pub fn friendly_answer(&mut self, club: ClubId, rival: ClubId, at_home: bool, day: usize) -> FriendlyAnswer {
        self.sim().friendly_answer(club, rival, at_home, day)
    }

    /// `a.h.mL()`: the friendly, its fee paid first when the rival asked for one.
    pub fn schedule_friendly(&mut self, club: ClubId, rival: ClubId, at_home: bool, day: usize, fee: i32) {
        let mut sim = self.sim();
        if fee > 0 {
            sim.pay_friendly_fee(club, fee);
        }
        sim.schedule_friendly(club, rival, at_home, day);
    }

    /// The pre-season screens close: a new season looks for its first day and plays it
    /// (`f.az()`, `f.V()`), a new game only looks for it (`bV.AB()`).
    pub fn start_season(&mut self) -> Result<(), CareerError> {
        let new_season = self.world.mods.pre_season.as_ref().is_some_and(|p| p.new_season);
        // cR.pn(): the next stop saves with "Início do ano"
        if new_season && self.world.game.autosave == 3 {
            self.autosave.year_start = true;
        }
        let result = catch_unwind(AssertUnwindSafe(|| {
            let mut sim = self.sim();
            if new_season {
                sim.start_season();
            } else {
                sim.world.mods.pre_season = None;
                sim.find_next_day();
            }
        }));
        result.map_err(|panic| CareerError::NotPortedYet(panic_text(panic)))
    }

    /// `bV.AB()`: the first match day (`f.az()`), and the career's first save, named after its
    /// first human coach.
    pub fn begin(&mut self) -> Result<(), String> {
        // with the friendly tournament asked for (bV.pl()), the day is looked for once it is made
        if self.world.mods.pre_season.is_none() {
            self.sim().find_next_day();
        }
        let coach = self.world.game.human_coaches.first().map(|&c| self.world.coach(c).name.clone()).unwrap_or_default();
        self.path = free_save_path(&coach);
        self.save(None)
    }

    /// One day of the world. A part not ported yet stops the day where it is, as an exception
    /// does in the original: there is no snapshot to go back to, since copying the world cost
    /// about a third of a second every day.
    pub fn advance(&mut self) -> Result<(), CareerError> {
        let result = catch_unwind(AssertUnwindSafe(|| brasfoot_simulation::advance(&mut self.world, &mut self.runtime, &mut self.systems)));
        result.map_err(|panic| {
            let what = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            CareerError::NotPortedYet(what)
        })
    }

    /// `BolaDeOuro.tick` when the main screen comes back. A part not ported yet stops the tick
    /// there (no snapshot, as in [`Self::advance`]) and the transfer windows' calendar, which
    /// the purchases depend on, is still brought up to date.
    pub fn mod_tick(&mut self) -> Result<(), CareerError> {
        let result = catch_unwind(AssertUnwindSafe(|| self.systems.main_screen_tick(&mut self.world, &mut self.runtime)));
        result.map_err(|panic| {
            brasfoot_systems::windows::calendar_tick(&mut self.world, &self.runtime.clock);
            CareerError::NotPortedYet(panic_text(panic))
        })
    }

    /// `eg.qr()` when the main screen opens on the human's club: the automatic renewal and the
    /// warnings about contracts ending (messages 66 and 67).
    pub fn contract_checks(&mut self, club: ClubId) -> brasfoot_simulation::human::contract::ContractNotes {
        brasfoot_simulation::human::contract::main_screen_checks(&mut self.world, &mut self.runtime.contract_warned, club)
    }

    /// The human's answer on the offer screen (`a.jm`) to an offer of the mod's windows; a sale
    /// or a loan brings the main screen back, and with it the mod's clock (`best.S.aY(2)`).
    pub fn answer_squad_offer(&mut self, offer: brasfoot_systems::windows::SquadOffer, accept: bool) {
        let done = self.systems.with(&mut self.world, &mut self.runtime, |m| m.answer_squad_offer(offer, accept));
        if done {
            let _ = self.mod_tick();
        }
    }

    pub fn start_live_round(&mut self) -> Result<brasfoot_simulation::human::round::LiveRound, CareerError> {
        let result = catch_unwind(AssertUnwindSafe(|| {
            Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.start_human_day()
        }));
        result.map_err(|panic| {
            CareerError::NotPortedYet(panic_text(panic))
        })
    }

    /// One tick of the round. When the game opened the substitutions window (`a.cD`, at half
    /// time or after a red card or an injury of the human's club) the match and whether it is
    /// half time come back: the screen shows the window before the next tick.
    pub fn step_live_round(&mut self, round: &mut brasfoot_simulation::human::round::LiveRound) -> Option<(MatchId, bool)> {
        let mut screen = ScreenDecisions::default();
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: Some(&mut screen) }.round_tick_step(round);
        screen.substitutions
    }

    /// `a.ji.qW()`: a player of the human's club retires now; true when he did.
    pub fn retire_player(&mut self, player: brasfoot_model::ids::PlayerId, name: Option<String>, position: i32) -> bool {
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.retire_by_request(player, name, position)
    }

    /// `bn.a(as)`: a message shown is read.
    pub fn read_message(&mut self, coach: brasfoot_model::ids::CoachId, index: usize) {
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.read_message(coach, index);
    }

    /// `bn.cQ(int)`: the answer to the board about fining a player; true when fined.
    pub fn answer_fine(&mut self, club: ClubId, coach: brasfoot_model::ids::CoachId, index: usize, fine: bool) -> bool {
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.answer_fine(club, coach, index, fine)
    }

    /// `cD.H(int, int)`: a move of the human in the substitutions window.
    pub fn move_in_match(&mut self, grid: &mut MatchGrid, from: usize, to: usize, half: i32, minute: i32, half_time: bool) -> bool {
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.move_in_match(grid, from, to, half, minute, half_time)
    }

    /// Not in the game: plays the player's match day without the screens, for "Simular até".
    /// Each of his clubs plays with the line-up he left; when that is not eleven any more (an
    /// injury, a ban), the smart AI picks it. The round then runs to its end at once.
    pub fn auto_play_human_day(&mut self) -> Result<(), CareerError> {
        let result = catch_unwind(AssertUnwindSafe(|| {
            let mut guard = 0;
            while let Some((club, m)) = self.human_waiting() {
                let screen = brasfoot_simulation::human::lineup::LineupScreen::open(&mut self.world, club, m);
                if screen.confirm(&mut self.world).is_err() {
                    let side = if self.world.game_match(m).home == Some(club) { 1 } else { 2 };
                    let smart = self.world.mods.smart_ai;
                    self.world.mods.smart_ai = true;
                    brasfoot_engine::lineup::pick_ai_lineup(&mut self.world, &mut self.runtime, club, Some(m), side, -1, false);
                    self.world.mods.smart_ai = smart;
                    self.world.club_mut(club).lineup_set = true;
                }
                guard += 1;
                if guard > 8 {
                    break;
                }
            }
        }));
        if let Err(panic) = result {
            return Err(CareerError::NotPortedYet(panic_text(panic)));
        }
        let mut round = self.start_live_round()?;
        self.finish_live_round(&mut round);
        Ok(())
    }

    pub fn finish_live_round(&mut self, round: &mut brasfoot_simulation::human::round::LiveRound) {
        while round.on {
            Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.round_tick_step(round);
        }
    }
}

/// The human of the screens: the game's questions the screens answer later. The window `a.cD`
/// opens after the tick that asked for it; its changes count from the next minute on, where
/// the original made them inside the tick.
#[derive(Default)]
struct ScreenDecisions {
    substitutions: Option<(MatchId, bool)>,
}

impl HumanDecisions for ScreenDecisions {
    fn substitutions(&mut self, _world: &mut World, game_match: MatchId, half_time: bool) {
        self.substitutions.get_or_insert((game_match, half_time));
    }
}

fn panic_text(panic: Box<dyn std::any::Any + Send>) -> String {
    panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
}

/// A save file of this app for a new career, named after its coach.
fn free_save_path(name: &str) -> PathBuf {
    let base: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect::<String>().trim().to_owned();
    let base = if base.is_empty() { "carreira".to_owned() } else { base };

    #[cfg(not(target_arch = "wasm32"))]
    {
        let dir = data_dir().join("saves");
        let mut path = dir.join(format!("{base}.bfn"));
        let mut n = 2;
        while path.exists() {
            path = dir.join(format!("{base} {n}.bfn"));
            n += 1;
        }
        path
    }

    #[cfg(target_arch = "wasm32")]
    {
        let mut stem = base.clone();
        let mut n = 2;
        while crate::web_saves::exists(&stem) {
            stem = format!("{base} {n}");
            n += 1;
        }
        PathBuf::from(format!("{stem}.bfn"))
    }
}

/// This app's saves, newest first.
pub fn own_saves() -> Vec<(PathBuf, SaveMeta)> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut saves: Vec<(PathBuf, SaveMeta)> = std::fs::read_dir(data_dir().join("saves"))
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "bfn"))
            .filter_map(|p| brasfoot_persistence::native::read_meta(&p).ok().map(|m| (p, m)))
            .collect();
        saves.sort_by_key(|(_, m)| std::cmp::Reverse(m.saved_at));
        saves
    }

    #[cfg(target_arch = "wasm32")]
    {
        let mut saves: Vec<(PathBuf, SaveMeta)> = crate::web_saves::with_all(|all| {
            all.iter()
                .filter_map(|(stem, bytes)| brasfoot_persistence::native::decode_meta(&mut &bytes[..]).ok().map(|m| (PathBuf::from(format!("{stem}.bfn")), m)))
                .collect()
        });
        saves.sort_by_key(|(_, m)| std::cmp::Reverse(m.saved_at));
        saves
    }
}

/// The name a save is kept under in the browser.
#[cfg(target_arch = "wasm32")]
pub fn save_stem(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("carreira").to_owned()
}
