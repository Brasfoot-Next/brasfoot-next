//! A career open in the app: the world, the state kept outside the save and the mod systems,
//! loaded from this app's `.bfn` or migrated once from an original `.s22`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use neofoot_model::ids::{ClubId, MatchId, PlayerId};
use neofoot_model::rng::RandomSource;
use neofoot_model::runtime::Runtime;
use neofoot_model::world::World;
use neofoot_persistence::native::SaveMeta;
#[cfg(not(target_arch = "wasm32"))]
use neofoot_persistence::native::{read_save, write_save};
use neofoot_systems::ModSystems;
use neofoot_model::options::GameOptions;
use neofoot_simulation::Sim;
use neofoot_simulation::friendlies::{FriendlyAnswer, TournamentFormula};
use neofoot_simulation::human::HumanDecisions;
use neofoot_simulation::human::substitutions::MatchGrid;
use neofoot_simulation::new_game::NewGame;
use neofoot_systems::config::ModConfig;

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
    /// The coach the player plays as: in an online career each player of the room has his
    /// own; `None` is the first human coach, as in the original.
    pub me: Option<neofoot_model::ids::CoachId>,
    /// The online room this career belongs to (`docs/online.md`).
    pub online: Option<neofoot_persistence::native::OnlineMeta>,
    /// Clubs that want a human coach, waiting for his answer (`a.gO`). Not saved: the clubs
    /// ask an unemployed coach again after the next league day.
    pub job_offers: Vec<JobOffer>,
}

/// The clubs one human coach may choose from in `a.gO`.
#[derive(Clone, Debug)]
pub struct JobOffer {
    pub coach: neofoot_model::ids::CoachId,
    pub clubs: Vec<ClubId>,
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
            me: None,
            online: None,
            job_offers: Vec::new(),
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
        let config = room_config(&config);
        Career {
            world,
            runtime,
            systems: ModSystems::new(config),
            path,
            pending_save: None,
            autosave: Autosave::default(),
            me: None,
            online: None,
            job_offers: Vec::new(),
        }
    }

    /// The career of an online room, from the save file the host sent. The world is taken
    /// as it is: the transfers are not linked again (`g.b.Aj`), which would make it differ
    /// from the host's.
    pub fn from_room(bytes: &[u8], path: PathBuf, files: &GameFiles, config: &str) -> Result<Self, CareerError> {
        let (_, world) = neofoot_persistence::native::decode_save::<World>(bytes).map_err(|e| CareerError::Read(format!("{e:?}")))?;
        let mut career = Career::new(world, path, files);
        career.systems = ModSystems::new(room_config(config));
        Ok(career)
    }

    /// The save file of the world as it is, for a player who enters the room.
    pub fn room_bytes(&self) -> Result<Vec<u8>, String> {
        let meta = SaveMeta { format_version: neofoot_persistence::native::FORMAT_VERSION, app_version: env!("CARGO_PKG_VERSION").to_owned(), ..Default::default() };
        neofoot_persistence::native::encode_save(&meta, &self.world).map_err(|e| format!("{e:?}"))
    }

    /// The text of the mod systems' switches, as the host's `bfmod.config` and the app's
    /// defaults leave them.
    pub fn config_text(&self) -> String {
        self.systems.config.to_text()
    }

    /// Whether this is a player's copy of a room's career, which only the room plays.
    pub fn is_copy(&self) -> bool {
        self.online.as_ref().is_some_and(|o| o.copy)
    }

    /// The coach the player plays as.
    pub fn my_coach(&self) -> Option<neofoot_model::ids::CoachId> {
        if self.room_player_without_coach() {
            return None;
        }
        self.me.or_else(|| self.world.game.human_coaches.first().copied())
    }

    /// A room's copy whose player has no coach yet: he watches, the other humans' clubs are not
    /// his.
    fn room_player_without_coach(&self) -> bool {
        self.me.is_none() && self.online.as_ref().is_some_and(|o| o.copy)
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
            let mut world = catch_unwind(AssertUnwindSafe(|| neofoot_persistence::import::import_s22(bytes)))
                .map_err(|panic| CareerError::Read(panic.downcast_ref::<String>().cloned().unwrap_or_default()))?
                .map_err(|e| CareerError::Read(format!("{e:?}")))?;
            neofoot_persistence::import::import_mods(s22, &mut world);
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
            neofoot_persistence::native::decode_save::<World>(&bytes[..]).map_err(|e| CareerError::Read(format!("{e:?}")))?
        };
        // the original's load relinks the transfer history by the numbers of the save (g.b.Aj)
        world.relink_transfers();
        #[cfg(not(target_arch = "wasm32"))]
        let migrated_mods = if world.mods == neofoot_model::mods::ModState::default()
            && let Some(ref s22) = meta.imported_from
        {
            let s22_path = Path::new(s22);
            if s22_path.exists() {
                neofoot_persistence::import::import_mods(s22_path, &mut world);
                world.mods != neofoot_model::mods::ModState::default()
            } else {
                false
            }
        } else {
            false
        };
        let mut career = Career::new(world, bfn.to_owned(), files);
        #[cfg(not(target_arch = "wasm32"))]
        let online = meta.online.clone();
        #[cfg(target_arch = "wasm32")]
        let online = _meta.online.clone();
        career.online = online;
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
            write_save(&self.path, &meta, &*self.saved_world()).map_err(|e| format!("{e:?}"))
        }

        #[cfg(target_arch = "wasm32")]
        {
            self.web_save(meta)
        }
    }

    /// Encodes the save and hands it to IndexedDB; the outcome comes in [`Self::finished_save`].
    #[cfg(target_arch = "wasm32")]
    fn web_save(&mut self, meta: SaveMeta) -> Result<(), String> {
        let bytes = neofoot_persistence::native::encode_save(&meta, &*self.saved_world()).map_err(|e| format!("{e:?}"))?;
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
            let (path, world) = (self.path.clone(), self.saved_world().into_owned());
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
        let coach = self.my_coach().map(|c| self.world.coach(c).name.clone()).unwrap_or_default();
        let f = self.runtime.clock.fields(self.world.today_millis());
        let meta = SaveMeta {
            format_version: neofoot_persistence::native::FORMAT_VERSION,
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
            online: self.online.clone(),
        };
        // the original's save numbers the players for the transfer history (g.b.Ai) and the
        // competitions for the players' records (g.b.Ag); online, on the copy that is written
        // (`saved_world`), so that the room's worlds do not change with each save
        if self.online.is_none() {
            self.world.number_players_for_save();
            self.world.number_competitions_for_save();
        }
        meta
    }

    /// The world as the save writes it.
    fn saved_world(&self) -> std::borrow::Cow<'_, World> {
        if self.online.is_none() {
            return std::borrow::Cow::Borrowed(&self.world);
        }
        let mut world = self.world.clone();
        world.number_players_for_save();
        world.number_competitions_for_save();
        std::borrow::Cow::Owned(world)
    }

    /// The player's club (`best.f.B()`); online, the club of the player's own coach.
    pub fn human_club(&self) -> Option<ClubId> {
        if let Some(me) = self.me {
            return self.world.coaches.get(me.index()).and_then(|c| c.club_id);
        }
        if self.room_player_without_coach() {
            return None;
        }
        self.world.game.human_coaches.iter().find_map(|&c| self.world.coach(c).club_id)
    }

    /// The player's club when it plays today and its line-up is not confirmed yet: online, a
    /// player only picks his own; otherwise `best.f.ay()` ([`Self::any_human_waiting`]).
    pub fn human_waiting(&self) -> Option<(ClubId, MatchId)> {
        match self.me {
            Some(_) => {
                let mine = self.human_club()?;
                self.waiting_clubs().into_iter().find(|&(c, _)| c == mine)
            }
            None => self.any_human_waiting(),
        }
    }

    /// Every human club playing today whose line-up is not confirmed yet, with its match.
    pub fn waiting_clubs(&self) -> Vec<(ClubId, MatchId)> {
        let mut out = Vec::new();
        if self.world.game.season_over {
            return out;
        }
        let Some(day) = self.world.game.days.get(self.world.game.day.max(0) as usize) else { return out };
        for &m in &day.matches {
            let g = self.world.game_match(m);
            for club in [g.home, g.away].into_iter().flatten() {
                let c = self.world.club(club);
                let played = if g.home == Some(club) { &g.home_played } else { &g.away_played };
                if c.human && (!c.lineup_set || played.is_empty()) {
                    out.push((club, m));
                }
            }
        }
        out
    }

    /// `best.f.ay()`: the first human club playing today whose line-up is not confirmed yet,
    /// with its match.
    pub fn any_human_waiting(&self) -> Option<(ClubId, MatchId)> {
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

    /// A club a player takes in an online room. Not in the original: in the room's first
    /// season the club starts with the cash a new game gives a human's club (`ah.kH()`), as
    /// the host's did; taken from the AI it would keep the fortune the smart AI's economy
    /// writes into its cash every day, hundreds of millions for a big club.
    pub fn add_room_coach(&mut self, club: ClubId, name: &str, nationality: i32) {
        if self.world.game.season <= 1 {
            let cash = self.sim().starting_cash(club);
            self.world.club_mut(club).cash = cash;
        }
        self.add_human_coach(club, name, nationality);
    }

    /// Development (`BF_TAB=sacked|job-offers`): the board sacks the human coach now, and with
    /// `offers` the clubs that want him ask at once.
    pub(crate) fn pretend_sacked(&mut self, offers: bool) {
        let Some(club) = self.human_club() else { return };
        let Some(coach) = self.world.club(club).coach else { return };
        let successor = self.sim().replace_coach(club);
        if offers {
            let clubs = self.sim().job_offers(coach, false);
            self.job_offers.push(JobOffer { coach, clubs });
        } else {
            self.runtime.sackings.push(neofoot_model::runtime::Sacking { coach, successor, club, reason: 2 });
        }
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
        let coach = self.my_coach().map(|c| self.world.coach(c).name.clone()).unwrap_or_default();
        self.path = free_save_path(&coach);
        self.save(None)
    }

    /// One day of the world. A part not ported yet stops the day where it is, as an exception
    /// does in the original: there is no snapshot to go back to, since copying the world cost
    /// about a third of a second every day.
    pub fn advance(&mut self) -> Result<(), CareerError> {
        let mut screen = ScreenDecisions::unattended();
        let result = catch_unwind(AssertUnwindSafe(|| neofoot_simulation::advance_with(&mut self.world, &mut self.runtime, &mut self.systems, &mut screen)));
        self.job_offers.append(&mut screen.job_offers);
        self.deliver_sponsor_news();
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
        use neofoot_systems::windows;
        let before = windows::seen(&self.world);
        let result = catch_unwind(AssertUnwindSafe(|| self.systems.main_screen_tick(&mut self.world, &mut self.runtime)));
        self.deliver_sponsor_news();
        let result = result.map_err(|panic| {
            windows::calendar_tick(&mut self.world, &self.runtime.clock);
            CareerError::NotPortedYet(panic_text(panic))
        });
        // not in the game: every human coach is told that the transfer window opened or is about to
        // close
        if windows::limits_the_player(&self.systems.config)
            && let Some(news) = windows::news_since(&before, &self.world, &self.runtime.clock)
        {
            tell_transfer_window(&mut self.world, news);
        }
        result
    }

    /// Not in the game: the commercial department writes to the coach. Called after everything
    /// that can end or sign a deal, so that a save or a new club never loses a message.
    pub fn deliver_sponsor_news(&mut self) {
        for (coach, news) in std::mem::take(&mut self.systems.sponsor_news) {
            neofoot_engine::messages::send_sponsor(&mut self.world, coach, news);
        }
    }

    /// `eg.qr()` when the main screen opens on the human's club: the automatic renewal and the
    /// warnings about contracts ending (messages 66 and 67).
    pub fn contract_checks(&mut self, club: ClubId) -> neofoot_simulation::human::contract::ContractNotes {
        neofoot_simulation::human::contract::main_screen_checks(&mut self.world, &mut self.runtime.contract_warned, club)
    }

    /// The human's answer on the offer screen (`a.jm`) to an offer of the mod's windows; a sale
    /// or a loan brings the main screen back, and with it the mod's clock (`best.S.aY(2)`).
    pub fn answer_squad_offer(&mut self, offer: neofoot_systems::windows::SquadOffer, accept: bool) {
        let done = self.systems.with(&mut self.world, &mut self.runtime, |m| m.answer_squad_offer(offer, accept));
        if done {
            let _ = self.mod_tick();
        }
    }

    pub fn start_live_round(&mut self) -> Result<neofoot_simulation::human::round::LiveRound, CareerError> {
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
    /// A question the round asks (`LiveRound::question`) stops it until the screen answers
    /// with `answer_penalty_taker` or `answer_shootout_order`; a tick with it still open takes
    /// the default answer.
    pub fn step_live_round(&mut self, round: &mut neofoot_simulation::human::round::LiveRound) -> Option<(MatchId, bool)> {
        let mut screen = self.screen_decisions();
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: Some(&mut screen) }.round_tick_step(round);
        self.job_offers.append(&mut screen.job_offers);
        self.deliver_sponsor_news();
        screen.substitutions
    }

    /// `a.gh` answered: the penalty is taken and the minute goes on, which may ask again.
    pub fn answer_penalty_taker(&mut self, round: &mut neofoot_simulation::human::round::LiveRound, taker: Option<PlayerId>) -> Option<(MatchId, bool)> {
        let mut screen = self.screen_decisions();
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: Some(&mut screen) }.answer_penalty_taker(round, taker);
        self.job_offers.append(&mut screen.job_offers);
        self.deliver_sponsor_news();
        screen.substitutions
    }

    /// `a.C` answered: the shoot-outs go on, which may ask again.
    pub fn answer_shootout_order(&mut self, round: &mut neofoot_simulation::human::round::LiveRound, order: Vec<PlayerId>) -> Option<(MatchId, bool)> {
        let mut screen = self.screen_decisions();
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: Some(&mut screen) }.answer_shootout_order(round, order);
        self.job_offers.append(&mut screen.job_offers);
        self.deliver_sponsor_news();
        screen.substitutions
    }

    /// Online the screen asks only for the player's own club (the other players' sides take
    /// the engine's taker and the listed order); offline for every human club.
    fn screen_decisions(&self) -> ScreenDecisions {
        let asks = if self.me.is_some() { Asks::Only(self.human_club()) } else { Asks::AnyHuman };
        ScreenDecisions { asks, ..ScreenDecisions::unattended() }
    }

    /// `a.ji.qW()`: a player of the human's club retires now; true when he did.
    pub fn retire_player(&mut self, player: neofoot_model::ids::PlayerId, name: Option<String>, position: i32) -> bool {
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.retire_by_request(player, name, position)
    }

    /// `bn.a(as)`: a message shown is read.
    pub fn read_message(&mut self, coach: neofoot_model::ids::CoachId, index: usize) {
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.read_message(coach, index);
    }

    /// `bn.cQ(int)`: the answer to the board about fining a player; true when fined.
    pub fn answer_fine(&mut self, club: ClubId, coach: neofoot_model::ids::CoachId, index: usize, fine: bool) -> bool {
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.answer_fine(club, coach, index, fine)
    }

    /// Online: the AI makes the change of an away player's club after a red card or injury.
    pub fn stand_in_change(&mut self, m: MatchId, side: usize, half: i32, minute: i32) {
        Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: None }.stand_in_change(m, side, half, minute);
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
            while let Some((club, m)) = self.any_human_waiting() {
                self.auto_lineup(club, m);
                guard += 1;
                if guard > 32 {
                    break;
                }
            }
        }));
        if let Err(panic) = result {
            return Err(CareerError::NotPortedYet(panic_text(panic)));
        }
        let mut round = self.start_live_round()?;
        self.finish_live_round(&mut round, |_| {});
        Ok(())
    }

    /// The club plays with the line-up it left; when that is not eleven any more (an injury,
    /// a ban), the smart AI picks it.
    pub fn auto_lineup(&mut self, club: ClubId, m: MatchId) {
        let screen = neofoot_simulation::human::lineup::LineupScreen::open(&mut self.world, club, m);
        if screen.confirm(&mut self.world).is_err() {
            let side = if self.world.game_match(m).home == Some(club) { 1 } else { 2 };
            let smart = self.world.mods.smart_ai;
            self.world.mods.smart_ai = true;
            neofoot_engine::lineup::pick_ai_lineup(&mut self.world, &mut self.runtime, club, Some(m), side, -1, false);
            self.world.mods.smart_ai = smart;
            self.world.club_mut(club).lineup_set = true;
        }
    }

    /// The rest of the round at once, without its questions. `seen` gets the round after each
    /// tick: it drops the rows of a group of matches as it goes on to the next.
    pub fn finish_live_round(&mut self, round: &mut neofoot_simulation::human::round::LiveRound, mut seen: impl FnMut(&neofoot_simulation::human::round::LiveRound)) {
        let mut screen = ScreenDecisions::unattended();
        while round.on {
            Sim { world: &mut self.world, runtime: &mut self.runtime, hooks: &mut self.systems, human: Some(&mut screen) }.round_tick_step(round);
            seen(round);
        }
        self.job_offers.append(&mut screen.job_offers);
        self.deliver_sponsor_news();
    }

    /// `a.gO.rT()`: the coach takes one of the clubs that asked for him, and the main screen
    /// comes back with the mod's clock. False when the club is no longer the AI's to give.
    pub fn take_job(&mut self, coach: neofoot_model::ids::CoachId, club: ClubId) -> bool {
        if self.world.club(club).human {
            return false;
        }
        self.sim().take_job(coach, club);
        let _ = self.mod_tick();
        true
    }
}

/// The window is the same for all: online or with more than one human coach, each with a club
/// gets the message.
fn tell_transfer_window(world: &mut World, news: neofoot_model::mods::WindowNews) {
    for coach in world.game.human_coaches.clone() {
        if world.coach(coach).club_id.is_some() {
            neofoot_engine::messages::send_transfer_window(world, coach, news);
        }
    }
}

/// The human of the screens: the game's questions the screens answer later. The window `a.cD`
/// opens after the tick that asked for it; its changes count from the next minute on, where
/// the original made them inside the tick.
struct ScreenDecisions {
    substitutions: Option<(MatchId, bool)>,
    asks: Asks,
    job_offers: Vec<JobOffer>,
}

impl ScreenDecisions {
    /// Nobody answers during the day: no question stops it.
    fn unattended() -> Self {
        ScreenDecisions { substitutions: None, asks: Asks::Only(None), job_offers: Vec::new() }
    }
}

/// The clubs whose penalty taker and shoot-out order the screen asks for.
enum Asks {
    AnyHuman,
    Only(Option<ClubId>),
}

impl HumanDecisions for ScreenDecisions {
    fn substitutions(&mut self, _world: &mut World, game_match: MatchId, half_time: bool) {
        self.substitutions.get_or_insert((game_match, half_time));
    }

    fn asks_on_screen(&mut self, world: &World, club: ClubId) -> bool {
        match self.asks {
            Asks::AnyHuman => world.club(club).human,
            Asks::Only(mine) => mine == Some(club),
        }
    }

    /// Not the original's moment: `a.gO` stops the day in the middle, before the boards sack
    /// anyone. The screen asks when the day is over, so the answer here is always no and the
    /// offers wait in `Career::job_offers`. The clubs drawn are the same.
    fn job_offer(&mut self, _world: &World, coach: neofoot_model::ids::CoachId, clubs: &[ClubId]) -> Option<ClubId> {
        self.job_offers.push(JobOffer { coach, clubs: clubs.to_vec() });
        None
    }
}

/// The mod systems' switches from the text of `bfmod.config`, with the app's defaults.
fn room_config(text: &str) -> ModConfig {
    let mut config = ModConfig::parse(text);
    // the app plays with the smart AI unless bfmod.config turns it off
    config.default_on(neofoot_systems::config::Switch::SmartAi);
    config.default_on(neofoot_systems::config::Switch::SuperMundialBreak);
    config.default_on(neofoot_systems::config::Switch::RealChampions);
    config.default_on(neofoot_systems::config::Switch::RealisticYouth);
    config
}

fn panic_text(panic: Box<dyn std::any::Any + Send>) -> String {
    panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
}

/// A save file of this app for a new career, named after its coach.
pub fn free_save_path(name: &str) -> PathBuf {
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
            .filter_map(|p| neofoot_persistence::native::read_meta(&p).ok().map(|m| (p, m)))
            .collect();
        saves.sort_by_key(|(_, m)| std::cmp::Reverse(m.saved_at));
        saves
    }

    #[cfg(target_arch = "wasm32")]
    {
        let mut saves: Vec<(PathBuf, SaveMeta)> = crate::web_saves::with_all(|all| {
            all.iter()
                .filter_map(|(stem, bytes)| neofoot_persistence::native::decode_meta(&mut &bytes[..]).ok().map(|m| (PathBuf::from(format!("{stem}.bfn")), m)))
                .collect()
        });
        saves.sort_by_key(|(_, m)| std::cmp::Reverse(m.saved_at));
        saves
    }
}

/// Whether a save is a career of the player's own. His copy of a room's career is not: only the
/// room plays it, and the multiplayer screen opens it.
pub fn is_own_career(meta: &SaveMeta) -> bool {
    !meta.online.as_ref().is_some_and(|o| o.copy)
}

/// The name a save is kept under in the browser.
#[cfg(target_arch = "wasm32")]
pub fn save_stem(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("carreira").to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use neofoot_model::ids::CoachId;

    #[test]
    fn a_rooms_copy_is_not_an_own_career() {
        let meta = |online: Option<bool>| SaveMeta {
            online: online.map(|copy| neofoot_persistence::native::OnlineMeta { copy, ..Default::default() }),
            ..Default::default()
        };
        assert!(is_own_career(&meta(None)));
        assert!(is_own_career(&meta(Some(false))), "the host's own career");
        assert!(!is_own_career(&meta(Some(true))));
    }

    #[test]
    fn a_job_offered_during_the_day_waits_for_the_screen() {
        let mut screen = ScreenDecisions::unattended();
        let clubs = [ClubId(3), ClubId(7)];
        assert_eq!(screen.job_offer(&World::default(), CoachId(1), &clubs), None);
        assert_eq!(screen.job_offers.len(), 1);
        assert_eq!(screen.job_offers[0].coach, CoachId(1));
        assert_eq!(screen.job_offers[0].clubs, clubs);
    }

    #[test]
    fn every_human_coach_with_a_club_hears_of_the_transfer_window() {
        let mut world = World::default();
        for (i, club_id) in [Some(ClubId(0)), Some(ClubId(1)), None].into_iter().enumerate() {
            world.coaches.push(neofoot_model::saved::Coach { club_id, ..Default::default() });
            world.game.human_coaches.push(CoachId(i as u32));
        }
        let news = neofoot_model::mods::WindowNews { closes: 0, last_week: true };
        tell_transfer_window(&mut world, news);
        let told: Vec<usize> = world.coaches.iter().map(|c| c.messages.len()).collect();
        assert_eq!(told, [1, 1, 0]);
    }
}
