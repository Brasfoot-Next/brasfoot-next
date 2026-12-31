// Port of bfmod.Comissao: the coaching staff the player hires (performance analyst, assistant
// coach, fitness coach, levels 1 to 5). They don't touch the match engine; their levels decide
// how deep the performance analysis goes (Desempenho) and whether the automatic tactics run.
// Salaries are paid monthly under "Diversos". New candidates every month. The staff follows the
// coach, not the club.

use std::sync::OnceLock;

use neofoot_model::ids::{ClubId, CoachId};
use neofoot_model::mods::{CashBook, FansState, HumanClubState, InvestorState, MasterSponsorState, ScoutObservation, SponsorSlotsState, StaffMember, StaffRole, StaffState};
use neofoot_model::rng::java_round;
use neofoot_model::world::World;

use crate::config::Switch;
use crate::{Mod, sorte};

/// `NIVEL_MAX`
pub const MAX_LEVEL: i32 = 5;
/// `SALARIO_BASE`, by level.
const BASE_SALARY: [i64; 6] = [0, 15_000, 35_000, 70_000, 130_000, 220_000];
/// The sizes of `NOMES`, `SOBRENOMES` and `PERFIS` (the words are in the catalog).
pub const FIRST_NAMES: i32 = 30;
pub const SURNAMES: i32 = 30;
pub const PROFILES: i32 = 6;

thread_local! {
    /// The human club currently focused by UI screens or per-club system ticks.
    /// `None` defaults to the first human coach's club (solo backwards compatibility).
    static ACTIVE_CLUB: std::cell::Cell<Option<ClubId>> = const { std::cell::Cell::new(None) };
}

/// Sets the active human club for subsequent `my_club()` / per-club state lookups on this thread.
pub fn set_active_club(club: Option<ClubId>) {
    ACTIVE_CLUB.with(|c| c.set(club));
}

/// Runs `f` with `club` as the focused human club, restoring the previous club afterward.
pub fn with_club<R>(club: Option<ClubId>, f: impl FnOnce() -> R) -> R {
    let prev = ACTIVE_CLUB.with(|c| c.replace(club));
    struct Guard(Option<ClubId>);
    impl Drop for Guard {
        fn drop(&mut self) {
            ACTIVE_CLUB.with(|c| c.set(self.0));
        }
    }
    let _guard = Guard(prev);
    f()
}

/// The first human coach's club (primary club whose state stays in top-level `ModState` fields).
pub fn primary_club(world: &World) -> Option<ClubId> {
    world.game.human_coaches.first().and_then(|&c| world.coaches.get(c.index())).and_then(|c| c.club_id)
}

/// All distinct clubs currently controlled by human coaches, in coach order.
pub fn human_clubs(world: &World) -> Vec<ClubId> {
    let mut out = Vec::new();
    for &coach in &world.game.human_coaches {
        if let Some(club) = world.coaches.get(coach.index()).and_then(|c| c.club_id)
            && !out.contains(&club)
        {
            out.push(club);
        }
    }
    out
}

/// `Diretor.meuClube()`: the active human club (focused online club, or the first human coach's).
pub fn my_club(world: &World) -> Option<ClubId> {
    if let Some(club) = ACTIVE_CLUB.with(|c| c.get())
        && world.clubs.get(club.index()).is_some_and(|c| c.human)
    {
        return Some(club);
    }
    primary_club(world)
}

/// The human coach of [`my_club`], falling back to the first human coach.
pub fn my_coach(world: &World) -> Option<CoachId> {
    if let Some(club) = my_club(world)
        && let Some(&coach) = world.game.human_coaches.iter().find(|&&c| world.coaches.get(c.index()).and_then(|c| c.club_id) == Some(club))
    {
        return Some(coach);
    }
    world.game.human_coaches.first().copied()
}

fn club_game_id(world: &World, club: ClubId) -> Option<i32> {
    if primary_club(world) == Some(club) {
        return None;
    }
    world.clubs.get(club.index()).map(|c| c.id)
}

fn extra_club_id(world: &World) -> Option<i32> {
    let club = my_club(world)?;
    club_game_id(world, club)
}

fn default_human_club_state() -> &'static HumanClubState {
    static EMPTY: OnceLock<HumanClubState> = OnceLock::new();
    EMPTY.get_or_init(HumanClubState::default)
}

pub fn own_tactics_for(world: &World, club: ClubId) -> bool {
    match club_game_id(world, club) {
        None => world.mods.own_tactics,
        Some(id) => world.mods.human_clubs.get(&id).is_some_and(|s| s.own_tactics),
    }
}

pub fn own_tactics(world: &World) -> bool {
    match extra_club_id(world) {
        None => world.mods.own_tactics,
        Some(id) => world.mods.human_clubs.get(&id).is_some_and(|s| s.own_tactics),
    }
}

pub fn set_own_tactics(world: &mut World, value: bool) {
    match extra_club_id(world) {
        None => world.mods.own_tactics = value,
        Some(id) => world.mods.human_clubs.entry(id).or_default().own_tactics = value,
    }
}

pub fn staff_state_for(world: &World, club: ClubId) -> &StaffState {
    match club_game_id(world, club) {
        None => &world.mods.staff,
        Some(id) => world.mods.human_clubs.get(&id).map_or(&default_human_club_state().staff, |s| &s.staff),
    }
}

pub fn staff_state(world: &World) -> &StaffState {
    match extra_club_id(world) {
        None => &world.mods.staff,
        Some(id) => world.mods.human_clubs.get(&id).map_or(&default_human_club_state().staff, |s| &s.staff),
    }
}

pub fn staff_state_mut(world: &mut World) -> &mut StaffState {
    match extra_club_id(world) {
        None => &mut world.mods.staff,
        Some(id) => &mut world.mods.human_clubs.entry(id).or_default().staff,
    }
}

pub fn fans_state(world: &World) -> &FansState {
    match extra_club_id(world) {
        None => &world.mods.fans,
        Some(id) => world.mods.human_clubs.get(&id).map_or(&default_human_club_state().fans, |s| &s.fans),
    }
}

pub fn fans_state_mut(world: &mut World) -> &mut FansState {
    match extra_club_id(world) {
        None => &mut world.mods.fans,
        Some(id) => &mut world.mods.human_clubs.entry(id).or_default().fans,
    }
}

pub fn master_sponsor_for(world: &World, club: ClubId) -> &MasterSponsorState {
    match club_game_id(world, club) {
        None => &world.mods.master_sponsor,
        Some(id) => world.mods.human_clubs.get(&id).map_or(&default_human_club_state().master_sponsor, |s| &s.master_sponsor),
    }
}

pub fn master_sponsor(world: &World) -> &MasterSponsorState {
    match extra_club_id(world) {
        None => &world.mods.master_sponsor,
        Some(id) => world.mods.human_clubs.get(&id).map_or(&default_human_club_state().master_sponsor, |s| &s.master_sponsor),
    }
}

pub fn master_sponsor_mut(world: &mut World) -> &mut MasterSponsorState {
    match extra_club_id(world) {
        None => &mut world.mods.master_sponsor,
        Some(id) => &mut world.mods.human_clubs.entry(id).or_default().master_sponsor,
    }
}

pub fn sponsor_slots(world: &World) -> &SponsorSlotsState {
    match extra_club_id(world) {
        None => &world.mods.sponsor_slots,
        Some(id) => world.mods.human_clubs.get(&id).map_or(&default_human_club_state().sponsor_slots, |s| &s.sponsor_slots),
    }
}

pub fn sponsor_slots_mut(world: &mut World) -> &mut SponsorSlotsState {
    match extra_club_id(world) {
        None => &mut world.mods.sponsor_slots,
        Some(id) => &mut world.mods.human_clubs.entry(id).or_default().sponsor_slots,
    }
}

pub fn investor_state(world: &World) -> &InvestorState {
    match extra_club_id(world) {
        None => &world.mods.investor,
        Some(id) => world.mods.human_clubs.get(&id).map_or(&default_human_club_state().investor, |s| &s.investor),
    }
}

pub fn investor_state_mut(world: &mut World) -> &mut InvestorState {
    match extra_club_id(world) {
        None => &mut world.mods.investor,
        Some(id) => &mut world.mods.human_clubs.entry(id).or_default().investor,
    }
}

pub fn scouting(world: &World) -> &Vec<ScoutObservation> {
    match extra_club_id(world) {
        None => &world.mods.scouting,
        Some(id) => world.mods.human_clubs.get(&id).map_or(&default_human_club_state().scouting, |s| &s.scouting),
    }
}

pub fn scouting_mut(world: &mut World) -> &mut Vec<ScoutObservation> {
    match extra_club_id(world) {
        None => &mut world.mods.scouting,
        Some(id) => &mut world.mods.human_clubs.entry(id).or_default().scouting,
    }
}

pub fn cash_book(world: &World) -> &CashBook {
    match extra_club_id(world) {
        None => &world.mods.cash_book,
        Some(id) => world.mods.human_clubs.get(&id).map_or(&default_human_club_state().cash_book, |s| &s.cash_book),
    }
}

pub fn cash_book_mut(world: &mut World) -> &mut CashBook {
    match extra_club_id(world) {
        None => &mut world.mods.cash_book,
        Some(id) => &mut world.mods.human_clubs.entry(id).or_default().cash_book,
    }
}

pub fn cash_book_for_mut(world: &mut World, club: ClubId) -> &mut CashBook {
    match club_game_id(world, club) {
        None => &mut world.mods.cash_book,
        Some(id) => &mut world.mods.human_clubs.entry(id).or_default().cash_book,
    }
}

/// Whether any human club currently has pending master sponsor offers or an investor offer shown.
pub fn any_human_pending_proposals(world: &World) -> bool {
    if !world.mods.master_sponsor.offers.is_empty() || world.mods.investor.shown.is_some() {
        return true;
    }
    world.mods.human_clubs.values().any(|c| !c.master_sponsor.offers.is_empty() || c.investor.shown.is_some())
}

/// `Comissao.reputacaoMinima(int)`: the lowest club reputation a professional of this level
/// accepts.
pub fn minimum_reputation(level: i32) -> i32 {
    (level - 2).max(0)
}

/// Why `Comissao.contratar` refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HireError {
    /// "Candidato indisponível."
    Unavailable,
    /// The club's reputation is below the professional's minimum.
    Reputation { minimum: i32 },
}

impl Mod<'_> {
    /// `Comissao.nivel(Cargo)`: 0 when nobody is hired; without the staff system the analysis is
    /// shown whole, as if nothing limited it.
    pub fn staff_level(&self, role: StaffRole) -> i32 {
        staff_level(self.world, &self.sys.config, role)
    }

    /// `Comissao.candidatos()`: three per role, drawn again each month.
    pub fn staff_candidates(&mut self) -> Vec<StaffMember> {
        let month = self.today_date() / 100;
        let s = staff_state(self.world);
        if s.candidates.is_empty() || month != s.candidates_month {
            self.draw_candidates(month);
        }
        staff_state(self.world).candidates.clone()
    }

    /// `Comissao.contratar(Profissional)`: a previous one in the same role is let go.
    pub fn hire_staff(&mut self, candidate: usize) -> Result<(), HireError> {
        let Some(club) = my_club(self.world) else { return Err(HireError::Unavailable) };
        let Some(p) = staff_state(self.world).candidates.get(candidate).cloned() else { return Err(HireError::Unavailable) };
        let minimum = minimum_reputation(p.level);
        if self.world.club(club).reputation < minimum {
            return Err(HireError::Reputation { minimum });
        }
        let year = crate::economy::year(self.world);
        let club_name = self.world.club(club).name.clone();
        let staff = staff_state_mut(self.world);
        staff.candidates.remove(candidate);
        staff.hired.retain(|m| m.role != p.role);
        staff.hired.push(StaffMember { since: year, ..p.clone() });
        staff.hired.sort_by_key(|m| m.role);
        self.emit_news(crate::news::NewsEvent::StaffHired {
            club: club_name,
            name: p.name,
            role: p.role,
            profile: p.profile,
            level: p.level,
            wage: p.salary,
        });
        Ok(())
    }

    /// `Comissao.demitir(Cargo)`
    pub fn fire_staff(&mut self, role: StaffRole) {
        staff_state_mut(self.world).hired.retain(|m| m.role != role);
    }

    /// `Comissao.pagarMes()`: the month's salaries, as a payment under "Diversos".
    pub(crate) fn pay_staff_month(&mut self) {
        let wages = staff_wages(self.world);
        if let Some(club) = my_club(self.world)
            && wages > 0
            && self.sys.config.on(Switch::Staff)
        {
            self.world.club_payment(club, wages.min(i32::MAX as i64) as i32, 0);
        }
    }

    /// `Comissao.gerarCandidatos(int)`: one of each tier per role (modest, middle and often
    /// top); better clubs see better professionals more often.
    fn draw_candidates(&mut self, month: i32) {
        let reputation = my_club(self.world).map_or(2, |c| self.world.club(c).reputation);
        let scale = 0.6 + 0.2 * reputation.clamp(0, 6) as f64;
        let mut candidates = Vec::new();
        for role in StaffRole::ALL {
            for i in 0..3 {
                let r = sorte!(self, "Comissao");
                let name = (r.next_int_bounded(FIRST_NAMES) as u16, r.next_int_bounded(SURNAMES) as u16);
                let base = match i {
                    0 => 1,
                    1 => 2 + r.next_int_bounded(2),
                    _ => 3 + r.next_int_bounded(3),
                };
                let better = r.next_int_bounded(100) < 15 * (reputation - 2).max(0);
                let level = (base + better as i32).clamp(1, MAX_LEVEL);
                let salary = java_round(BASE_SALARY[level as usize] as f64 * scale * (0.85 + r.next_double() * 0.3) / 1000.0) * 1000;
                let profile = r.next_int_bounded(PROFILES) as u16;
                candidates.push(StaffMember { role, name, level, salary, profile, since: 0 });
            }
        }
        let staff = staff_state_mut(self.world);
        staff.candidates_month = month;
        staff.candidates = candidates;
    }

    /// `Caixa.hoje()`: today as yyyymmdd.
    pub fn today_date(&self) -> i32 {
        let f = self.runtime.clock.fields(self.world.today_millis());
        f.year * 10_000 + (f.month + 1) * 100 + f.day
    }
}

/// `Comissao.nivel(Cargo)` for a specific human club.
pub fn staff_level_for(world: &World, config: &crate::config::ModConfig, club: ClubId, role: StaffRole) -> i32 {
    if !config.on(Switch::Staff) {
        return MAX_LEVEL;
    }
    staff_state_for(world, club).hired(role).map_or(0, |m| m.level)
}

/// `Comissao.nivel(Cargo)` for the systems that only read the world.
pub fn staff_level(world: &World, config: &crate::config::ModConfig, role: StaffRole) -> i32 {
    if !config.on(Switch::Staff) {
        return MAX_LEVEL;
    }
    staff_state(world).hired(role).map_or(0, |m| m.level)
}

/// `Comissao.folhaMensal()`
pub fn staff_wages(world: &World) -> i64 {
    staff_state(world).hired.iter().map(|m| m.salary).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use neofoot_model::saved::{Club, Coach};

    #[test]
    fn twenty_human_clubs_keep_independent_mod_states() {
        let mut world = World::default();
        for i in 0..20u32 {
            world.clubs.push(Club { id: (i + 100) as i32, human: true, reputation: 3, ..Default::default() });
            world.coaches.push(Coach { club_id: Some(ClubId(i)), fan_support: 50 + i as i32, ..Default::default() });
            world.game.human_coaches.push(CoachId(i));
        }
        assert_eq!(human_clubs(&world).len(), 20);

        for i in 0..20u32 {
            with_club(Some(ClubId(i)), || {
                set_own_tactics(&mut world, i % 2 == 0);
                sponsor_slots_mut(&mut world).auto = i % 3 == 0;
                investor_state_mut(&mut world).complaints = i as i32;
                cash_book_mut(&mut world).days.insert(20270101, (i as i64 + 1) * 1_000_000);
            });
        }

        for i in 0..20u32 {
            with_club(Some(ClubId(i)), || {
                assert_eq!(my_club(&world), Some(ClubId(i)));
                assert_eq!(own_tactics(&world), i % 2 == 0);
                assert_eq!(sponsor_slots(&world).auto, i % 3 == 0);
                assert_eq!(investor_state(&world).complaints, i as i32);
                assert_eq!(cash_book(&world).days.get(&20270101), Some(&((i as i64 + 1) * 1_000_000)));
                assert_eq!(crate::fans::confidence(&world), 50 + i as i32);
            });
        }
        // Club 0 stayed on top-level fields, clubs 1..20 stored in human_clubs map
        assert_eq!(world.mods.human_clubs.len(), 19);
    }
}
