//! A career on screen: the main toolbar (`a.eg` as rearranged by `bfmod.BarraPrincipal`) over
//! the main screen, and the game's dialogs as windows above it.

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::{ClubId, CompetitionId, MatchId, PlayerId};
use neofoot_systems::config::Switch;
use eframe::egui;

use crate::Navigation;
use crate::career::{Career, CareerError};
use crate::game_files::GameFiles;
use crate::layout::{self, Layout};
use crate::screens::{
    assets, awards, calendar, champions, friendlies, season_summary, finances, club_history, club_ranking, coaches, contract, head_to_head, history, home, job_offers, leaders, lineup, loans, management, market, match_details, messages, newspaper, offer, player, player_actions, preferences, proposals, retire, round, satellites, search, simulate, squad_offer, stadium, standings, team_of_round, teams, training, trophies, widgets, youth,
};
use crate::{format, glyphs, motion, theme, view};

pub struct CareerScreen {
    pub career: Career,
    /// The club on the main screen: the player's, or one picked in `Times`.
    pub club: ClubId,
    pub selected_player: Option<PlayerId>,
    /// The squad table's sort (`eg.zj`'s sorter): the column's key and whether descending.
    pub squad_sort: Option<(&'static str, bool)>,
    /// The same for the squad of the teams screen.
    pub teams_sort: Option<(&'static str, bool)>,
    pub open_player: Option<PlayerId>,
    pub open_match: Option<MatchId>,
    pub tables_open: bool,
    pub calendar_open: bool,
    /// The club whose matches the calendar shows; `None` is the main screen's.
    pub calendar_club: Option<ClubId>,
    pub teams_open: bool,
    pub lineup_open: bool,
    pub lineup_state: Option<lineup::LineupState>,
    pub round_open: bool,
    pub round_state: Option<round::RoundState>,
    pub contract_open: bool,
    pub contract_state: Option<contract::ContractState>,
    pub offer_open: bool,
    pub offer_state: Option<offer::OfferState>,
    pub youth_open: bool,
    pub youth_state: Option<youth::YouthState>,
    pub history_open: bool,
    /// `a.hC(ah, 0)`'s list: one club's transfers, or every club's (`None`, "Todos os times").
    pub history_club: Option<ClubId>,
    /// The club `a.hC` was opened from (the combo's second entry), when opened from `Times`.
    pub history_from: Option<ClubId>,
    pub search_open: bool,
    pub preferences_open: bool,
    /// The window "Créditos" (not in the original).
    pub credits_open: bool,
    /// The window "Patches" (not in the original).
    pub patches: Option<super::career_patches::CareerPatches>,
    /// The season and what was to enter the next, to tell the player when it does.
    expansion: Option<super::career_patches::Seen>,
    pub training_open: bool,
    pub newspaper_open: bool,
    pub newspaper_state: Option<newspaper::NewspaperState>,
    pub assets: Option<assets::AssetsState>,
    pub stadium: Option<stadium::StadiumState>,
    pub satellites: Option<satellites::SatellitesState>,
    pub management: Option<management::ManagementState>,
    pub finances: Option<finances::FinancesState>,
    pub market: Option<market::MarketState>,
    #[cfg(feature = "store")]
    pub store: Option<super::store::StoreState>,
    pub messages_open: bool,
    pub leaders: Option<leaders::LeadersState>,
    pub champions: Option<champions::ChampionsState>,
    pub club_ranking: Option<club_ranking::ClubRankingState>,
    pub head_to_head: Option<head_to_head::HeadToHeadState>,
    pub team_of_round: Option<team_of_round::TeamOfRoundState>,
    pub retire: Option<retire::RetireState>,
    pub club_history: Option<ClubId>,
    pub loans: Option<ClubId>,
    pub sell: Option<player_actions::SellState>,
    pub numbers: Option<player_actions::NumberState>,
    pub messages_state: messages::MessagesState,
    pub coaches_open: bool,
    pub coach_changes_open: bool,
    pub add_coach_open: bool,
    pub add_coach_state: coaches::AddRemoveCoachState,
    pub coaches_state: Option<coaches::CoachesState>,
    pub search_state: Option<search::SearchState>,
    pub trophies_open: bool,
    pub trophies_club: Option<ClubId>,
    pub coach_trophies: Option<neofoot_model::ids::CoachId>,
    pub viewed_club: Option<ClubId>,
    /// The competition whose cards the teams window shows, worked out once per club while it is open.
    pub teams_next_competition: Option<(ClubId, Option<CompetitionId>)>,
    /// The average crowd of the club in the teams window, worked out once per club while it is open.
    pub teams_crowd: Option<(ClubId, Option<i32>)>,
    pub teams_selected_player: Option<PlayerId>,
    pub teams_player_tab: usize,
    pub teams_search: String,
    pub standings_competition: Option<CompetitionId>,
    pub standings_stage: usize,
    pub standings_rounds: bool,
    pub status: Option<(String, egui::Color32)>,
    /// The note of the "Salvar" entry while the save is written and a moment after.
    pub save_toast: Option<super::save_toast::SaveToast>,
    /// The window "Atualizações e versões".
    #[cfg(not(target_arch = "wasm32"))]
    pub updates: super::updates::Updates,
    pub awards: Option<awards::AwardsState>,
    /// The season's summary at its end (not in the game).
    pub summary: Option<season_summary::SummaryState>,
    /// `a.h`, "Jogos Amistosos" (F9).
    pub friendly: Option<friendlies::FriendlyState>,
    /// The pre-season window while `mods.pre_season` asks for it.
    pre_season: Option<friendlies::PreSeasonState>,
    /// Whether the season was over at the last frame: the awards open when it ends.
    season_over_seen: bool,
    /// The season and day the mod's tick last ran for.
    ticked_at: Option<(i32, i32)>,
    tick_warned: bool,
    /// The day `eg.qr()` last ran (season, day).
    contracts_checked_at: Option<(i32, i32)>,
    /// "Próximo jogo": the days pass one per frame until the player's next match, a season's
    /// end or a window that asks for the player.
    fast_forward: bool,
    /// "Simular até": the day of the season the days pass up to, the player's matches on the
    /// way played without the screens.
    pub simulate_to: Option<usize>,
    pub simulate_open: bool,
    simulate_state: simulate::SimulateState,
    /// The online room this career is played in (`docs/online.md`).
    pub online: Option<crate::online::Online>,
    pub room_state: super::room::RoomPanelState,
}

impl CareerScreen {
    pub fn new(career: Career) -> Self {
        let club = career
            .human_club()
            .or_else(|| {
                let league = view::competitions(&career.world).into_iter().next()?;
                let stage = career.world.competition(league).league?;
                career.world.stage(stage).clubs.first().copied()
            })
            .unwrap_or(ClubId(0));
        CareerScreen {
            club,
            selected_player: None,
            squad_sort: None,
            teams_sort: None,
            open_player: None,
            open_match: None,
            tables_open: false,
            calendar_open: false,
            calendar_club: None,
            teams_open: false,
            lineup_open: false,
            lineup_state: None,
            round_open: false,
            round_state: None,
            contract_open: false,
            contract_state: None,
            offer_open: false,
            offer_state: None,
            youth_open: false,
            youth_state: None,
            history_open: false,
            history_club: None,
            history_from: None,
            search_open: false,
            preferences_open: false,
            credits_open: false,
            patches: None,
            expansion: None,
            training_open: false,
            newspaper_open: false,
            newspaper_state: None,
            assets: None,
            stadium: None,
            satellites: None,
            management: None,
            finances: None,
            market: None,
            #[cfg(feature = "store")]
            store: None,
            messages_open: false,
            leaders: None,
            champions: None,
            club_ranking: None,
            head_to_head: None,
            team_of_round: None,
            retire: None,
            club_history: None,
            loans: None,
            sell: None,
            numbers: None,
            messages_state: Default::default(),
            coaches_open: false,
            coach_changes_open: false,
            add_coach_open: false,
            add_coach_state: Default::default(),
            coaches_state: None,
            search_state: None,
            trophies_open: false,
            trophies_club: None,
            coach_trophies: None,
            viewed_club: None,
            teams_next_competition: None,
            teams_crowd: None,
            teams_selected_player: None,
            teams_player_tab: 0,
            teams_search: String::new(),
            standings_competition: None,
            standings_stage: 0,
            standings_rounds: false,
            status: None,
            save_toast: None,
            #[cfg(not(target_arch = "wasm32"))]
            updates: super::updates::Updates::default(),
            awards: None,
            summary: None,
            friendly: None,
            pre_season: None,
            season_over_seen: career.world.game.season_over,
            ticked_at: None,
            tick_warned: false,
            contracts_checked_at: None,
            fast_forward: false,
            simulate_to: None,
            simulate_open: false,
            simulate_state: Default::default(),
            online: None,
            room_state: Default::default(),
            career,
        }
    }

    /// A career played in an online room.
    pub fn online(career: Career, online: crate::online::Online) -> Self {
        let mut screen = CareerScreen::new(career);
        screen.online = Some(online);
        screen
    }

    /// Whether this screen follows a room's host: the days are his to play.
    pub fn is_room_player(&self) -> bool {
        self.online.as_ref().is_some_and(|o| !o.is_host())
    }

    /// Closes the windows that hold a state of the old world (the room sent the career again).
    pub fn close_windows(&mut self) {
        let club = self.club;
        let online = self.online.take();
        let room_state = std::mem::take(&mut self.room_state);
        let career = std::mem::replace(&mut self.career, Career::empty());
        *self = CareerScreen::new(career);
        self.club = self.career.human_club().unwrap_or(club);
        self.online = online;
        self.room_state = room_state;
    }

    /// The pre-season window goes away (the room's host started the season).
    pub fn close_pre_season(&mut self) {
        self.pre_season = None;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) -> Navigation {
        let mut navigation = Navigation::Stay;
        crate::online::frame(self, &ui.ctx().clone(), t, files);
        crate::view::set_me(self.career.me);
        neofoot_systems::staff::set_active_club(self.career.human_club());
        self.open_awards_at_season_end(t);
        if self.online.is_none() {
            // f.ap(): the autosave when the days stop for the player's match; online the room
            // saves when the days stop for everyone
            if self.career.autosave_due() {
                self.save_toast = Some(super::save_toast::SaveToast::started(ui.ctx(), self.career.save_in_background()));
            }
            self.fast_forward_step(&ui.ctx().clone(), t);
            self.simulate_step(&ui.ctx().clone(), t);
        }
        // a player of a room does not play the days: the host's game does it for everyone
        if !self.is_room_player() {
            self.mod_tick();
            self.contract_checks();
        }
        super::career_patches::tell_what_entered(&self.career.world, &mut self.expansion, t);
        // Not in the original: the game is 1280 wide; here it takes the whole window
        let toolbar = egui::Frame::new().fill(theme::HEADER).inner_margin(egui::Margin::symmetric(6, 2)).outer_margin(egui::Margin { left: 0, right: 0, top: 4, bottom: 0 });
        egui::Panel::top("toolbar").frame(egui::Frame::new().fill(theme::OUTER)).show(ui, |ui| {
            toolbar.show(ui, |ui| navigation = self.toolbar(ui, t, files));
        });
        if let Some(outcome) = self.career.finished_save() {
            match &mut self.save_toast {
                Some(toast) => toast.finished(ui.ctx(), outcome),
                // a save nobody watched that failed still says so
                None if outcome.is_err() => self.save_toast = Some(super::save_toast::SaveToast::started(ui.ctx(), outcome)),
                None => {}
            }
        }
        if let Some(toast) = &self.save_toast
            && !super::save_toast::show(toast, ui.ctx(), t)
        {
            self.save_toast = None;
        }
        if let Some((text, color)) = self.status.clone() {
            egui::Panel::bottom("status").frame(egui::Frame::new().fill(theme::HEADER).inner_margin(6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(color, text);
                    if widgets::close_button(ui) {
                        self.status = None;
                    }
                });
            });
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::OUTER).inner_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 8 })).show(ui, |ui| {
            home::show(self, ui, t, files);
        });
        newspaper::drain_news(self, t);
        let ctx = ui.ctx().clone();
        // the restart of an update: the career is saved first
        #[cfg(not(target_arch = "wasm32"))]
        if self.updates.window(&ctx, t, files) {
            match self.career.save(None) {
                Ok(()) => crate::updater::restart(&ctx),
                Err(e) => self.save_toast = Some(super::save_toast::SaveToast::started(&ctx, Err(e))),
            }
        }
        // the dialogs are drawn while they fade out too
        match_details::take_escape(&ctx, &mut self.open_match);
        let mut open = self.tables_open;
        standings::window(self, &ctx, t, files, &mut open);
        self.tables_open = open;
        let mut open = self.calendar_open;
        calendar::window(self, &ctx, t, files, &mut open);
        self.calendar_open = open;
        let mut open = self.teams_open;
        teams::window(self, &ctx, t, files, &mut open);
        self.teams_open = open;
        let mut open = self.lineup_open;
        if open {
            let mut state = self.lineup_state.take();
            lineup::window(self, &mut state, &ctx, t, files, &mut open);
            self.lineup_state = if open { state } else { None };
            self.lineup_open = open;
        }
        let mut open = self.simulate_open;
        if open {
            let mut state = std::mem::take(&mut self.simulate_state);
            simulate::window(self, &mut state, &ctx, t, files, &mut open);
            self.simulate_state = state;
            self.simulate_open = open;
        }
        let mut open = self.round_open;
        if open {
            let mut state = self.round_state.take();
            round::window(self, &mut state, &ctx, t, files, &mut open);
            self.round_state = state;
            self.round_open = open;
        }
        let mut open = self.contract_open;
        if open {
            let mut state = self.contract_state.take();
            contract::window(self, &mut state, &ctx, t, files, &mut open);
            self.contract_state = state;
            self.contract_open = open;
        }
        if !self.round_open {
            squad_offer::window(self, &ctx, t, files);
            job_offers::window(self, &ctx, t, files);
        }
        let mut open = self.youth_open;
        if open {
            let mut state = self.youth_state.take();
            youth::window(self, &mut state, &ctx, t, files, &mut open);
            self.youth_state = state;
            self.youth_open = open;
        }
        let mut open = self.history_open;
        if open {
            history::window(self, &ctx, t, files, &mut open);
            self.history_open = open;
        }
        let mut open = self.search_open;
        if open {
            let mut state = self.search_state.take();
            search::window(self, &mut state, &ctx, t, files, &mut open);
            self.search_state = state;
            self.search_open = open;
        }
        let mut open = self.offer_open;
        if open {
            let mut state = self.offer_state.take();
            offer::window(self, &mut state, &ctx, t, files, &mut open);
            self.offer_state = state;
            self.offer_open = open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F3)) && !self.round_open {
            self.preferences_open = true;
        }
        if let Some(club) = self.club_history {
            let mut open = true;
            club_history::window(self, club, &ctx, t, files, &mut open);
            if !open {
                self.club_history = None;
            }
        }
        if let Some(club) = self.loans {
            let mut open = true;
            loans::window(self, club, &ctx, t, files, &mut open);
            if !open {
                self.loans = None;
            }
        }
        if let Some(mut state) = self.retire.take() {
            let mut open = true;
            retire::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.retire = Some(state);
            }
        }
        if let Some(mut state) = self.sell.take() {
            let mut open = true;
            player_actions::sell_window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.sell = Some(state);
            }
        }
        if let Some(mut state) = self.numbers.take() {
            let mut open = true;
            player_actions::number_window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.numbers = Some(state);
            }
        }
        if let Some(mut state) = self.team_of_round.take() {
            let mut open = true;
            team_of_round::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.team_of_round = Some(state);
            }
        }
        if let Some(mut state) = self.head_to_head.take() {
            let mut open = true;
            head_to_head::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.head_to_head = Some(state);
            }
        }
        if let Some(mut state) = self.club_ranking.take() {
            let mut open = true;
            club_ranking::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.club_ranking = Some(state);
            }
        }
        if let Some(mut state) = self.champions.take() {
            let mut open = true;
            champions::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.champions = Some(state);
            }
        }
        if let Some(mut state) = self.leaders.take() {
            let mut open = true;
            leaders::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.leaders = Some(state);
            }
        }
        let mut open = self.messages_open;
        if open {
            let mut state = std::mem::take(&mut self.messages_state);
            messages::window(self, &mut state, &ctx, t, files, &mut open);
            self.messages_state = state;
            self.messages_open = open;
        }
        let mut open = self.training_open;
        if open && let Some(club) = self.career.human_club() {
            training::window(self, club, &ctx, t, files, &mut open);
            self.training_open = open;
        }
        if let Some(club) = self.career.human_club() {
            if let Some(mut state) = self.assets.take() {
                let mut open = true;
                assets::window(self, &mut state, club, &ctx, t, files, &mut open);
                if state.open_classic {
                    self.stadium = Some(stadium::StadiumState::new(&self.career.world, club));
                } else if state.open_youth {
                    self.youth_state = Some(youth::YouthState::new(club));
                    self.youth_open = true;
                } else if open {
                    self.assets = Some(state);
                }
            }
            if let Some(mut state) = self.stadium.take() {
                let mut open = true;
                stadium::window(self, &mut state, club, &ctx, t, files, &mut open);
                if open {
                    self.stadium = Some(state);
                }
            }
        }
        if let Some(mut state) = self.satellites.take() {
            let mut open = true;
            satellites::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.satellites = Some(state);
            }
        }
        if let Some(mut state) = self.management.take() {
            let mut open = true;
            management::window(self, &mut state, &ctx, t, files, &mut open);
            if state.open_sponsors {
                // CaixaDialog.mostrarPatrocinios
                state.open_sponsors = false;
                self.finances = Some(finances::FinancesState::new(finances::SPONSORS_TAB));
            }
            if open {
                self.management = Some(state);
            }
        }
        if let Some(mut state) = self.finances.take() {
            let mut open = true;
            finances::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.finances = Some(state);
            }
        }
        #[cfg(feature = "store")]
        if let Some(mut state) = self.store.take() {
            let mut open = true;
            super::store::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.store = Some(state);
            }
        }
        if let Some(mut state) = self.market.take() {
            let mut open = true;
            market::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.market = Some(state);
            }
        }
        proposals::master_window(self, &ctx, t, files);
        proposals::investor_window(self, &ctx, t, files);
        let mut open = self.newspaper_open;
        if open {
            let mut state = self.newspaper_state.take().unwrap_or_default();
            newspaper::window(self, &mut state, &ctx, t, files, &mut open);
            self.newspaper_state = Some(state);
            self.newspaper_open = open;
        }
        let mut open = self.preferences_open;
        if open {
            preferences::window(self, &ctx, t, files, &mut open);
            self.preferences_open = open;
        }
        super::credits::window(&ctx, t, files, &mut self.credits_open);
        if let Some(mut state) = self.patches.take() {
            let mut open = true;
            super::career_patches::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.patches = Some(state);
            }
        }
        let mut open = self.coaches_open;
        if open {
            let mut state = self.coaches_state.take();
            coaches::window(self, &mut state, &ctx, t, files, &mut open);
            self.coaches_state = state;
            self.coaches_open = open;
        }
        let mut open = self.coach_changes_open;
        if open {
            coaches::changes_window(self, &ctx, t, files, &mut open);
            self.coach_changes_open = open;
        }
        let mut open = self.add_coach_open;
        if open {
            let mut state = std::mem::take(&mut self.add_coach_state);
            coaches::add_remove_window(self, &mut state, &ctx, t, files, &mut open);
            self.add_coach_state = state;
            self.add_coach_open = open;
        }
        let mut open = self.trophies_open;
        if open {
            let club = self.trophies_club.unwrap_or(self.club);
            trophies::window(self, &ctx, t, files, club, &mut open);
            self.trophies_open = open;
        }
        if let Some(coach) = self.coach_trophies {
            let mut open = true;
            trophies::coach_window(self, &ctx, t, files, coach, &mut open);
            if !open {
                self.coach_trophies = None;
            }
        }
        if let Some(p) = self.open_player {
            let mut open = true;
            if let Some(m) = player::window(self, &ctx, t, files, p, &mut open) {
                self.open_match = Some(m);
            }
            if !open {
                self.open_player = None;
            }
        }
        let mut open_match = self.open_match;
        match_details::window(self, &ctx, t, files, &mut open_match);
        self.open_match = open_match;
        if let Some(mut state) = self.awards.take() {
            let mut open = true;
            awards::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.awards = Some(state);
            }
        } else if let Some(state) = self.summary.take() {
            // the ceremony opens over the summary, which comes back when it closes
            match season_summary::window(self, &state, &ctx, t, files) {
                season_summary::SummaryAction::Stay => self.summary = Some(state),
                season_summary::SummaryAction::Close => {}
                season_summary::SummaryAction::Ceremony => {
                    let season = neofoot_systems::awards::season::Season::current(&self.career.world);
                    self.awards = Some(awards::AwardsState::new(&self.career.world, season, true, awards::Tab::BallonDor));
                    self.summary = Some(state);
                }
                season_summary::SummaryAction::NewSeason => {
                    // online the room's host starts the new season, once everyone is ready
                    if let Some(online) = self.online.as_mut() {
                        online.set_ready(true);
                    } else {
                        self.advance_one_day(t);
                    }
                }
            }
        }
        if let Some(mut state) = self.friendly.take() {
            let mut open = true;
            friendlies::window(self, &mut state, &ctx, t, files, &mut open);
            if open {
                self.friendly = Some(state);
            }
        }
        // f.aa(): the pre-season screens before the season's first day
        if !self.round_open && self.career.world.mods.pre_season.is_some() && !job_offers::waiting(self) && !self.online.as_ref().is_some_and(|o| o.shown_ready()) {
            let mut state = self.pre_season.take().unwrap_or_else(|| friendlies::PreSeasonState::new(&mut self.career, t));
            if !friendlies::pre_season_window(self, &mut state, &ctx, t, files) {
                self.pre_season = Some(state);
            }
        } else {
            self.pre_season = None;
        }
        // a.eg: F9, "Jogos Amistosos"
        if ctx.input(|i| i.key_pressed(egui::Key::F9)) && !self.round_open {
            self.open_friendlies();
        }
        super::room::panel(self, &ctx, t, files);
        if self.online.as_ref().is_some_and(|o| o.leave) {
            // the host's save is the room's: written before the room closes
            if self.online.as_ref().is_some_and(|o| o.is_host())
                && let Err(e) = self.career.save_in_background()
            {
                crate::notices::push(crate::notices::Notice::new(crate::notices::Kind::Error, crate::notices::Text::Plain(e)));
            }
            navigation = Navigation::CloseCareer;
        }
        navigation
    }

    /// The patched season-end screen `a.cR` hands the season to the mod, which shows its awards
    /// (`BolaDeOuro.fimDeTemporada`). Here the season's summary comes first, with the awards'
    /// winners in it and the whole ceremony a click away.
    fn open_awards_at_season_end(&mut self, t: &Translator) {
        let over = self.career.world.game.season_over;
        if !over {
            self.season_over_seen = false;
        } else if !self.season_over_seen && !self.round_open {
            self.summary = Some(season_summary::SummaryState::new(&self.career.world, t));
            self.season_over_seen = true;
        }
    }

    /// `eg.re()`: "Jogos Amistosos" for the human coach's club, while the season runs.
    pub fn open_friendlies(&mut self) {
        let Some(club) = self.career.human_club() else { return };
        if self.career.world.game.season_over || self.career.world.mods.pre_season.is_some() {
            return;
        }
        self.friendly = Some(friendlies::FriendlyState::new(&mut self.career, club));
    }

    /// `components.m` calls `BolaDeOuro.tick` each time the main screen is built: here once per
    /// day shown. At a season's end the game shows its season-end screen instead.
    fn mod_tick(&mut self) {
        let world = &self.career.world;
        let today = (world.season(), world.game.day);
        if world.game.season_over || world.mods.pre_season.is_some() || self.ticked_at == Some(today) {
            return;
        }
        self.ticked_at = Some(today);
        // what is not ported yet is said once, not every day
        if let Err(CareerError::NotPortedYet(what)) = self.career.mod_tick()
            && !self.tick_warned
        {
            self.tick_warned = true;
            eprintln!("mod tick not ported yet: {what}");
        }
    }

    /// `eg.qr()` once per day shown on the human's own club, the warnings also as a toast.
    fn contract_checks(&mut self) {
        let world = &self.career.world;
        let today = (world.season(), world.game.day);
        let Some(club) = self.career.human_club() else { return };
        if self.club != club || self.contracts_checked_at == Some(today) || self.fast_forward {
            return;
        }
        self.contracts_checked_at = Some(today);
        let notes = self.career.contract_checks(club);
        for (players, title, body) in [
            (&notes.ending, "notice-contracts-ending-title", "notice-contracts-ending-body"),
            (&notes.ended, "notice-contracts-ended-title", "notice-contracts-ended-body"),
        ] {
            if players.is_empty() {
                continue;
            }
            let world = &self.career.world;
            let mut names: Vec<String> = players.iter().take(3).map(|&p| world.player(p).name.clone()).collect();
            if players.len() > 3 {
                names.push("…".to_owned());
            }
            let count = players.len().to_string();
            let args = [("count", count), ("names", names.join(", "))];
            crate::notices::push(
                crate::notices::Notice::new(crate::notices::Kind::Warning, crate::notices::Text::key_with(title, &args[..1]))
                    .body(crate::notices::Text::key_with(body, &args))
                    .action(crate::notices::Text::key("notice-contracts-action"), crate::notices::Action::App(crate::notices::Request::OpenMessages))
                    .sticky(),
            );
        }
    }

    /// The toolbar's "Estádio": the mod's window with `PATRIMONIO` on, else the game's.
    pub fn open_stadium(&mut self) {
        let Some(club) = self.career.human_club() else { return };
        if !assets::available(&self.career.world, Some(club)) {
            return;
        }
        if self.career.systems.config.on(Switch::Assets) {
            self.assets = Some(assets::AssetsState::new(self, club));
        } else {
            self.stadium = Some(stadium::StadiumState::new(&self.career.world, club));
        }
    }

    /// `BolaDeOuro.mostrarHistorico`: the awards window from the toolbar, on the winners.
    pub fn open_awards_history(&mut self) {
        let season = self.career.systems.open_awards(&mut self.career.world);
        self.awards = Some(awards::AwardsState::new(&self.career.world, season, false, awards::Tab::Winners));
    }

    /// Opens the tables at a competition, on the stage being played.
    pub(crate) fn open_table(&mut self, competition: Option<CompetitionId>) {
        self.standings_competition = competition;
        self.standings_stage = competition.map(|c| standings::default_stage_index(&self.career.world, c)).unwrap_or(0);
        self.tables_open = true;
    }

    /// Opens the teams window at a club.
    pub(crate) fn open_club(&mut self, club: ClubId) {
        self.viewed_club = Some(club);
        self.teams_selected_player = None;
        self.teams_open = true;
    }

    /// `eg.rh()`: the head-to-head of the club and its next opponent.
    pub fn open_head_to_head(&mut self) {
        let world = &self.career.world;
        let rival = view::next_match(world, self.club).and_then(|m| {
            let g = world.game_match(m);
            if g.home == Some(self.club) { g.away } else { g.home }
        });
        self.head_to_head = Some(head_to_head::HeadToHeadState::new(self.club, rival));
    }

    /// The toolbar in the mod's order: the club, the football world, the newspaper, the game.
    fn toolbar(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) -> Navigation {
        let mut navigation = Navigation::Stay;
        let config = self.career.systems.config.clone();
        let has_club = self.career.human_club().is_some();
        ui.horizontal(|ui| {
            // the buttons sit side by side, 64 apart, closer on a narrow window so all fit
            ui.spacing_mut().item_spacing.x = 0.0;
            // the day and the pills by it took this much in the last frame
            let day_room = ui.data(|d| d.get_temp::<f32>(egui::Id::unique(DAY_ROOM))).unwrap_or(130.0);
            let width = ((ui.available_width() - day_room - 10.0 - 4.0 * 17.0) / if TOOLBAR_STORE { 19.0 } else { 18.0 }).clamp(44.0, 64.0);
            ui.data_mut(|d| d.insert_temp(egui::Id::unique(TOOL_WIDTH), width));
            ui.add_space(6.0);
            let not_yet = t.text("toolbar-not-ported", None);
            // group 1: the club
            if tool_button(ui, t, files, "toolbar-agenda", glyphs::CALENDAR, true, "").clicked() {
                self.calendar_club = None;
                self.calendar_open = true;
            }
            // eg: the training button only with individual skills and a club
            if training::available(&self.career.world, self.career.human_club()) && tool_button(ui, t, files, "toolbar-training", glyphs::TRAINING, true, "").clicked() {
                self.training_open = true;
            }
            let youth = if config.on(Switch::Youth) { "toolbar-academy" } else { "toolbar-youth" };
            if tool_button(ui, t, files, youth, glyphs::YOUTH, true, "").clicked() {
                self.youth_state = Some(youth::YouthState::new(self.club));
                self.youth_open = true;
            }
            // eg.ra(), or PatrimonioDialog.mostrar with PATRIMONIO on; only with a stadium
            let stadium_club = self.career.human_club().filter(|_| assets::available(&self.career.world, self.career.human_club()));
            // the club's own stadium, when the data packs have its drawing
            let own = stadium_club.and_then(|club| files.own_stadium(ui.ctx(), &self.career.world.club(club).file_ref));
            if tool_button_with(ui, t, "toolbar-stadium", glyphs::STADIUM, own, stadium_club.is_some(), &not_yet).clicked() {
                self.open_stadium();
            }
            if config.on(Switch::Satellites) {
                if tool_button(ui, t, files, "toolbar-satellites", glyphs::SATELLITES, true, "").clicked() {
                    self.satellites = Some(satellites::SatellitesState::new(self));
                }
            }
            if tool_button(ui, t, files, "toolbar-management", glyphs::MANAGEMENT, true, "").clicked() {
                self.management = Some(management::ManagementState::new());
            }
            if has_club {
                if tool_button(ui, t, files, "toolbar-finances", glyphs::FINANCES, true, "").clicked() {
                    self.finances = Some(finances::FinancesState::new(0));
                }
            }
            divider(ui);
            // group 2: the football world
            if tool_button(ui, t, files, "toolbar-tables", glyphs::TABLES, true, "").clicked() {
                let competition = view::next_match(&self.career.world, self.club)
                    .and_then(|m| self.career.world.game_match(m).competition)
                    .or_else(|| view::league_place(&self.career.world, self.club).map(|(c, _)| c));
                self.open_table(competition);
            }
            if tool_button(ui, t, files, "toolbar-teams", glyphs::TEAMS, true, "").clicked() {
                self.teams_open = true;
            }
            if tool_button(ui, t, files, "toolbar-search", glyphs::SEARCH, true, "").clicked() {
                self.search_open = true;
            }
            // eg.Hz: the coaches' menu
            let coaches_button = tool_button(ui, t, files, "toolbar-coaches", glyphs::COACHES, true, "");
            egui::Popup::menu(&coaches_button).show(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if widgets::menu_entry(ui, &t.text("coaches-menu-ranking", None), true, "") {
                    self.coaches_state = None;
                    self.coaches_open = true;
                    ui.close();
                }
                widgets::menu_separator(ui);
                if widgets::menu_entry(ui, &t.text("coaches-menu-add-remove", None), true, "") {
                    self.add_coach_open = true;
                    ui.close();
                }
                widgets::menu_separator(ui);
                if widgets::menu_entry(ui, &t.text("coaches-menu-latest-changes", None), true, "") {
                    self.coach_changes_open = true;
                    ui.close();
                }
                widgets::menu_separator(ui);
                // eg.rx(): the trophies of the club's coach
                let coach = self.career.world.club(self.club).coach;
                if widgets::menu_entry(ui, &t.text("coaches-menu-trophies", None), coach.is_some(), &not_yet) {
                    self.coach_trophies = coach;
                    ui.close();
                }
            });
            if tool_button(ui, t, files, "toolbar-market", glyphs::MARKET, true, "").clicked() {
                self.market = Some(market::MarketState::new(0));
            }
            // Prêmios is the mod's awards and Hall of Fame (BolaDeOuro.mostrarHistorico), not the
            // club's trophies, which open from the main screen
            if tool_button(ui, t, files, "toolbar-awards", glyphs::AWARDS, true, "").clicked() {
                self.open_awards_history();
            }
            divider(ui);
            if tool_button(ui, t, files, "toolbar-newspaper", glyphs::NEWSPAPER, true, "").clicked() {
                self.newspaper_open = true;
            }
            divider(ui);
            // eg.HA: the history menu, a separator between every entry
            let history_button = tool_button(ui, t, files, "toolbar-history", glyphs::HISTORY, true, "");
            egui::Popup::menu(&history_button).show(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let world = &self.career.world;
                let mut entries: Vec<(&str, Option<HistoryEntry>)> = vec![
                    ("history-menu-champions", Some(HistoryEntry::Champions)),
                    ("history-menu-club-ranking", Some(HistoryEntry::ClubRanking)),
                ];
                if world.game.plays_all_national_teams {
                    entries.push(("history-menu-national-ranking", Some(HistoryEntry::NationalRanking)));
                }
                entries.push(("history-menu-top-scorers", Some(HistoryEntry::Scorers)));
                entries.push(("history-menu-assists", Some(HistoryEntry::Assists)));
                if has_club {
                    entries.push(("history-menu-trophies", Some(HistoryEntry::Trophies)));
                }
                entries.push(("history-menu-team-of-round", Some(HistoryEntry::TeamOfRound)));
                entries.push(("history-menu-team-of-year", Some(HistoryEntry::TeamOfYear)));
                entries.push(("history-menu-golden-ball", Some(HistoryEntry::GoldenBall)));
                entries.push(("history-menu-transfers", Some(HistoryEntry::Transfers)));
                entries.push(("history-menu-head-to-head", Some(HistoryEntry::HeadToHead)));
                for (i, (key, entry)) in entries.into_iter().enumerate() {
                    if i > 0 {
                        widgets::menu_separator(ui);
                    }
                    if widgets::menu_entry(ui, &t.text(key, None), entry.is_some(), &not_yet) {
                        match entry {
                            Some(HistoryEntry::Trophies) => {
                                self.trophies_club = self.career.human_club();
                                self.trophies_open = true;
                            }
                            Some(HistoryEntry::Transfers) => {
                                self.history_club = None;
                                self.history_from = None;
                                self.history_open = true;
                            }
                            Some(HistoryEntry::HeadToHead) => self.open_head_to_head(),
                            Some(HistoryEntry::TeamOfRound) => self.team_of_round = Some(team_of_round::TeamOfRoundState::new(&self.career.world, self.club, false)),
                            Some(HistoryEntry::TeamOfYear) => self.team_of_round = Some(team_of_round::TeamOfRoundState::new(&self.career.world, self.club, true)),
                            Some(HistoryEntry::ClubRanking) => self.club_ranking = Some(Default::default()),
                            Some(HistoryEntry::NationalRanking) => self.club_ranking = Some(club_ranking::ClubRankingState { national: true, ..Default::default() }),
                            Some(HistoryEntry::Champions) => self.champions = Some(champions::ChampionsState::new(&self.career.world)),
                            Some(HistoryEntry::GoldenBall) => self.open_awards_history(),
                            Some(HistoryEntry::Scorers) => self.leaders = Some(leaders::LeadersState::new(&self.career.world, leaders::Board::Scorers, self.club)),
                            Some(HistoryEntry::Assists) => self.leaders = Some(leaders::LeadersState::new(&self.career.world, leaders::Board::Assists, self.club)),
                            None => {}
                        }
                        ui.close();
                    }
                }
            });
            let options = tool_button(ui, t, files, "toolbar-options", glyphs::OPTIONS, true, "");
            egui::Popup::menu(&options).show(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                // eg.Hy: Preferências (F3)
                if widgets::menu_entry(ui, &t.text("options-preferences", None), true, "") {
                    self.preferences_open = true;
                    ui.close();
                }
                if widgets::menu_entry(ui, &t.text("options-patches", None), true, "") {
                    self.patches = Some(Default::default());
                    ui.close();
                }
                widgets::menu_separator(ui);
                if widgets::menu_entry(ui, &t.text("options-save", None), true, "") {
                    if !self.career.saving() {
                        self.save_toast = Some(super::save_toast::SaveToast::started(ui.ctx(), self.career.save_in_background()));
                    }
                    ui.close();
                }
                #[cfg(not(target_arch = "wasm32"))]
                if widgets::menu_entry(ui, &t.text("options-updates", None), true, "") {
                    self.updates.open = true;
                    ui.close();
                }
                if widgets::menu_entry(ui, &t.text("options-credits", None), true, "") {
                    self.credits_open = true;
                    ui.close();
                }
                widgets::menu_separator(ui);
                if widgets::menu_entry(ui, &t.text("options-close-career", None), true, "") {
                    navigation = Navigation::CloseCareer;
                }
            });
            #[cfg(feature = "store")]
            if TOOLBAR_STORE && tool_button(ui, t, files, "toolbar-store", glyphs::STORE, true, "").clicked() {
                self.store = Some(Default::default());
            }
            let day = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(14.0);
                self.today(ui, t);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    ui.add_space(12.0);
                    if super::updates::toolbar_pill(ui, t) {
                        self.updates.open = true;
                    }
                }
                ui.max_rect().right() - ui.cursor().right()
            });
            if (day.inner - day_room).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(egui::Id::unique(DAY_ROOM), day.inner));
                ui.ctx().request_repaint();
            }
        });
        navigation
    }



    /// The day shown, and under it, not in the original, the open transfer window's last day.
    fn today(&self, ui: &mut egui::Ui, t: &Translator) {
        let (world, clock) = (&self.career.world, &self.career.runtime.clock);
        let today = format::date(t, clock, world.today_millis());
        let open = neofoot_systems::windows::limits_the_player(&self.career.systems.config).then(|| neofoot_systems::windows::closing(world, clock));
        let Some((closes, days)) = open.flatten() else {
            ui.label(egui::RichText::new(today).font(theme::bold(13.0)).color(egui::Color32::WHITE));
            return;
        };
        let date = format::day_month(clock, closes);
        let pill = ui.painter().layout_no_wrap(t.text("window-pill", Some(&args([("date", date.clone())]))), theme::bold(10.0), theme::GOOD);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(pill.size().x + 28.0, 42.0), egui::Sense::hover());
        ui.painter().text(egui::pos2(rect.right(), rect.top() + 9.0), egui::Align2::RIGHT_CENTER, today, theme::bold(13.0), egui::Color32::WHITE);
        let label = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + 21.0), rect.max);
        ui.painter().rect_filled(label, label.height() / 2.0, theme::GOOD.gamma_multiply(0.18));
        ui.painter().circle_filled(egui::pos2(label.left() + 11.0, label.center().y), 3.0, theme::GOOD);
        ui.painter().galley(egui::pos2(label.left() + 19.0, label.center().y - pill.size().y / 2.0), pill, theme::GOOD);
        response.on_hover_ui(|ui| {
            let mut values = args([("date", date)]);
            values.set("days", days);
            values.set("when", offer::next_window(t, neofoot_systems::windows::next_opening(world, clock)));
            ui.label(egui::RichText::new(t.text("window-pill-tip-title", None)).font(theme::bold(12.0)));
            ui.label(t.text("window-pill-tip-days", Some(&values)));
        });
    }

    /// The day's button: `Escalar Time` for the player's club, or a day of the AI's world. With
    /// a club of the player's, "Próximo jogo" passes the days up to his next match and "Simular
    /// até" up to a day he picks (neither in the original).
    pub fn play_button(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        if self.online.is_some() {
            super::room::play_button(self, ui, t, files);
            return;
        }
        let human = self.career.human_club().is_some();
        let waiting = self.career.human_waiting().is_some();
        let key = if waiting { "home-pick-team" } else { "toolbar-advance" };
        let enabled = self.career.can_advance() || human;
        let running = self.fast_forward || self.simulate_to.is_some();
        let season_on = human && !self.career.world.game.season_over;
        let skip = season_on && !waiting;
        // the day's button on its own row; the two that pass several days share the one below
        let width = ui.available_width();
        let (day_rect, _) = ui.allocate_exact_size(egui::vec2(width, 36.0), egui::Sense::hover());
        let (skip_rect, simulate_rect) = if season_on {
            ui.add_space(2.0);
            let (row, _) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::hover());
            let count = 1 + skip as usize;
            let cell = (width - 6.0 * (count - 1) as f32) / count as f32;
            let at = |i: usize| egui::Rect::from_min_size(row.min + egui::vec2(i as f32 * (cell + 6.0), 0.0), egui::vec2(cell, 32.0));
            if skip { (Some(at(0)), Some(at(1))) } else { (None, Some(at(0))) }
        } else {
            (None, None)
        };
        let day = day_button(ui, day_rect, "play-day", &t.text(key, None), glyphs::LINEUP, enabled && !running);
        let day = if enabled { day } else { day.on_hover_text(t.text("advance-human-not-ported", None)) };
        if enabled && !running && day.clicked() {
            if waiting {
                self.lineup_state = None;
                self.lineup_open = true;
            } else {
                self.advance_one_day(t);
            }
        }
        if let Some(skip_rect) = skip_rect {
            let label = if self.fast_forward { "toolbar-fast-forward-stop" } else { "toolbar-fast-forward" };
            let response = day_button(ui, skip_rect, "play-skip", &t.text(label, None), glyphs::SOCCER_BALL, self.simulate_to.is_none())
                .on_hover_text(t.text("toolbar-fast-forward-tip", None));
            if response.clicked() && self.simulate_to.is_none() {
                self.fast_forward = !self.fast_forward;
            }
        }
        if let Some(simulate_rect) = simulate_rect {
            let (label, tip) = if self.simulate_to.is_some() {
                (t.text("toolbar-fast-forward-stop", None), simulate::running_tip(self, t))
            } else {
                (t.text("toolbar-simulate", None), t.text("toolbar-simulate-tip", None))
            };
            let response = day_button(ui, simulate_rect, "play-simulate", &label, glyphs::CALENDAR, !self.fast_forward).on_hover_text(tip);
            if response.clicked() && !self.fast_forward {
                if self.simulate_to.is_some() {
                    self.simulate_to = None;
                } else {
                    self.simulate_open = true;
                }
            }
        }
    }

    /// One day of the world; what is not ported yet goes to the status bar. False when the day
    /// did not pass.
    pub(crate) fn advance_one_day(&mut self, t: &Translator) -> bool {
        // the pre-season window starts the season itself
        if self.career.world.mods.pre_season.is_some() {
            return false;
        }
        match self.career.advance() {
            Ok(()) => {
                self.status = None;
                true
            }
            Err(CareerError::NotPortedYet(what)) => {
                self.status = Some((t.text("status-not-ported", Some(&args([("what", what)]))), theme::WARN));
                false
            }
            Err(CareerError::Read(e)) => {
                self.status = Some((e, theme::BAD));
                false
            }
        }
    }

    /// Whether something asks for the player: his match, a season's end, or a window open.
    fn needs_player(&self) -> bool {
        let world = &self.career.world;
        self.career.human_club().is_none() || world.game.season_over || self.career.human_waiting().is_some() || self.window_open()
    }

    /// A window over the main screen, the game's (a proposal, the awards) or one the player
    /// opened: the days wait for it to close.
    fn window_open(&self) -> bool {
        let world = &self.career.world;
        #[cfg(feature = "store")]
        if self.store.is_some() {
            return true;
        }
        self.awards.is_some()
            || self.summary.is_some()
            || self.friendly.is_some()
            || world.mods.pre_season.is_some()
            || !self.career.systems.squad_offers.is_empty()
            || job_offers::waiting(self)
            || !neofoot_systems::staff::master_sponsor(world).offers.is_empty()
            || neofoot_systems::staff::investor_state(world).shown.is_some()
            || self.lineup_open
            || self.round_open
            || self.contract_open
            || self.offer_open
            || self.youth_open
            || self.newspaper_open
            || self.messages_open
            || self.preferences_open
            || self.credits_open
            || self.patches.is_some()
            || self.retire.is_some()
            || self.sell.is_some()
            || self.market.is_some()
            || self.finances.is_some()
            || self.management.is_some()
            || self.simulate_open
    }

    /// One day of the fast forward per frame, so that each day's mod tick, news and windows
    /// come as they do with the day button.
    fn fast_forward_step(&mut self, ctx: &egui::Context, t: &Translator) {
        if !self.fast_forward {
            return;
        }
        if self.needs_player() || !self.advance_one_day(t) {
            self.fast_forward = false;
            return;
        }
        ctx.request_repaint();
    }

    /// One day of "Simular até" per frame. The player's match day plays without the screens;
    /// a window waits for him and the days go on when it closes. Stops on the chosen day, at
    /// the season's end, or when something not ported is reached.
    fn simulate_step(&mut self, ctx: &egui::Context, t: &Translator) {
        let Some(target) = self.simulate_to else { return };
        let world = &self.career.world;
        if self.career.human_club().is_none() || world.game.season_over || world.game.day.max(0) as usize >= target {
            self.simulate_to = None;
            return;
        }
        if self.window_open() {
            return;
        }
        if self.career.human_waiting().is_some() {
            if let Err(e) = self.career.auto_play_human_day() {
                let text = match e {
                    CareerError::NotPortedYet(what) => t.text("status-not-ported", Some(&args([("what", what)]))),
                    CareerError::Read(e) => e,
                };
                self.status = Some((text, theme::WARN));
                self.simulate_to = None;
                return;
            }
        } else if !self.advance_one_day(t) {
            self.simulate_to = None;
            return;
        }
        ctx.request_repaint();
    }
}

/// A 36-pixel button of the day's row: icon and text centered.
fn day_button(ui: &mut egui::Ui, rect: egui::Rect, id: &str, text: &str, glyph: &str, enabled: bool) -> egui::Response {
    let response = ui.interact(rect, ui.make_persistent_id(id), egui::Sense::click());
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    let fill = motion::mix(theme::BUTTON, theme::PANEL_HIGH, hover);
    let stroke = motion::mix(theme::BORDER, theme::ACCENT, hover);
    ui.painter().rect(rect, 4.0, fill, egui::Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
    if response.hovered() {
        ui.ctx().set_cursor_icon(if enabled { egui::CursorIcon::PointingHand } else { egui::CursorIcon::NotAllowed });
    }
    let color = if enabled { theme::TEXT } else { theme::MUTED };
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::regular(12.0), color);
    let icon = 26.0;
    let total = icon + 6.0 + galley.size().x;
    let start = rect.center().x - total / 2.0;
    widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(egui::pos2(start + icon / 2.0, rect.center().y), egui::vec2(icon, icon) * 0.8), glyph, if enabled { theme::ACCENT } else { theme::MUTED });
    ui.painter().galley(egui::pos2(start + icon + 6.0, rect.center().y - galley.size().y / 2.0), galley, color);
    response
}

/// A 64x60 toolbar button: the 35-pixel icon above its text (`BarraPrincipal.padronizar`).
/// Where the toolbar keeps its buttons' width for the frame.
const TOOL_WIDTH: &str = "tool-button-width";
/// Whether the toolbar has the store's button.
#[cfg(feature = "store")]
const TOOLBAR_STORE: bool = crate::store::AVAILABLE;
#[cfg(not(feature = "store"))]
const TOOLBAR_STORE: bool = false;
/// How much of the toolbar the day and the pills by it take.
const DAY_ROOM: &str = "tool-day-room";

fn tool_button(ui: &mut egui::Ui, t: &Translator, _files: &GameFiles, key: &str, glyph: &str, enabled: bool, not_ported: &str) -> egui::Response {
    tool_button_with(ui, t, key, glyph, None, enabled, not_ported)
}

/// `tool_button` with a drawing (its URI) in the place of the icon's picture of the modern layout.
fn tool_button_with(ui: &mut egui::Ui, t: &Translator, key: &str, glyph: &str, own: Option<String>, enabled: bool, not_ported: &str) -> egui::Response {
    let width = ui.data(|d| d.get_temp::<f32>(egui::Id::unique(TOOL_WIDTH))).unwrap_or(64.0);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 60.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    // the modern touch: the button lights up under the mouse; its icon stays still
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    if hover > 0.0 {
        ui.painter().rect_filled(rect, 6.0, theme::PANEL_HIGH.gamma_multiply(hover));
    }
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    // on a narrow window the buttons come closer, the icons keep their size
    let icon_size = (width * 0.7).min(35.0);
    let icon_rect = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 22.0), egui::vec2(icon_size, icon_size));
    // the icon (Phosphor) in the text color, the accent under the mouse, or its picture in the
    // modern layout; the screens not ported yet are dimmed and their tooltip says so
    if layout::current() == Layout::Modern && let Some(uri) = own {
        // a drawing is wider than an icon: a little more room, or it would look smaller
        let size = icon_size * 1.2;
        if let Some(image) = super::crest_volume::scaled_down(ui.ctx(), &uri, size) {
            image.paint_at(ui, egui::Rect::from_center_size(icon_rect.center(), egui::vec2(size, size)));
        }
    } else if layout::current() == Layout::Modern && let Some((uri, bytes)) = menu_picture(glyph) {
        let tint = if enabled { egui::Color32::WHITE } else { egui::Color32::WHITE.gamma_multiply(0.35) };
        egui::Image::from_bytes(uri, bytes).tint(tint).paint_at(ui, icon_rect);
    } else {
        let tint = if enabled { motion::mix(theme::TEXT, theme::ACCENT, hover) } else { theme::MUTED.gamma_multiply(0.7) };
        widgets::paint_icon(ui.painter(), icon_rect.shrink(icon_size * 0.08), glyph, tint);
    }
    let color = if enabled { theme::TEXT } else { theme::MUTED };
    let size = if width < 58.0 { 10.0 } else { 11.0 };
    ui.painter().with_clip_rect(rect).text(egui::pos2(rect.center().x, rect.bottom() - 9.0), egui::Align2::CENTER_CENTER, t.text(key, None), theme::regular(size), color);
    if enabled { response } else { response.on_hover_text(not_ported) }
}

/// The picture of a toolbar icon in the modern layout (`assets/menu`), its egui URI and its bytes.
pub(crate) fn menu_picture(glyph: &str) -> Option<super::menu::Picture> {
    macro_rules! picture {
        ($name:literal) => {
            Some((concat!("bytes://menu/", $name, ".png"), &include_bytes!(concat!("../../assets/menu/", $name, ".png"))[..]))
        };
    }
    match glyph {
        glyphs::CALENDAR => picture!("calendar"),
        glyphs::TRAINING => picture!("training"),
        glyphs::YOUTH => picture!("youth"),
        glyphs::STADIUM => picture!("stadium"),
        glyphs::SATELLITES => picture!("satellites"),
        glyphs::MANAGEMENT => picture!("management"),
        glyphs::FINANCES => picture!("finances"),
        glyphs::TABLES => picture!("tables"),
        glyphs::TEAMS => picture!("teams"),
        glyphs::SEARCH => picture!("search"),
        glyphs::COACHES => picture!("coaches"),
        glyphs::MARKET => picture!("market"),
        glyphs::AWARDS => picture!("awards"),
        glyphs::NEWSPAPER => picture!("newspaper"),
        glyphs::HISTORY => picture!("history"),
        glyphs::OPTIONS => picture!("options"),
        #[cfg(feature = "store")]
        glyphs::STORE => picture!("store"),
        _ => None,
    }
}

/// The entries of the history menu that open a screen already ported.
enum HistoryEntry {
    Trophies,
    Transfers,
    Scorers,
    Assists,
    Champions,
    ClubRanking,
    HeadToHead,
    TeamOfRound,
    TeamOfYear,
    NationalRanking,
    GoldenBall,
}

/// The 17x44 divider between the groups.
fn divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(17.0, 44.0), egui::Sense::hover());
    ui.painter().line_segment([rect.center_top(), rect.center_bottom()], egui::Stroke::new(1.0, theme::BORDER));
}
