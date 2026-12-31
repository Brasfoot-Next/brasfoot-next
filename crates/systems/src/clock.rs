// Port of bfmod.BolaDeOuro.tick: the mod's clock. The mod has no thread; the game's player card
// (components.m) calls it every time the main screen is built, and every periodic system hangs
// off it, in this order.

use crate::Mod;
use crate::staff::{human_clubs, with_club};

impl Mod<'_> {
    /// `BolaDeOuro.tick(Object)` without its window parts (`Diagnostico`, `Menu.instalar`).
    pub fn main_screen_tick(&mut self) {
        let clubs = human_clubs(self.world);
        // Taticas.prepararProximo: the automatic tactics of every human club's next match
        for &club in &clubs {
            with_club(Some(club), || self.prepare_next_tactic());
        }
        self.runtime.checkpoint("mod Estadios");
        self.stadiums_tick();
        self.runtime.checkpoint("mod Base");
        self.academy_tick();
        self.youth_plan_tick();
        self.runtime.checkpoint("mod Jornal");
        self.news_tick();
        self.runtime.checkpoint("mod Economia");
        self.economy_tick();
        self.runtime.checkpoint("mod Olheiros");
        for &club in &clubs {
            with_club(Some(club), || self.scouts_tick());
        }
        self.runtime.checkpoint("mod Torcida");
        for &club in &clubs {
            with_club(Some(club), || self.fans_tick());
        }
        self.runtime.checkpoint("mod Mensal");
        self.monthly_tick();
        self.runtime.checkpoint("mod Patrocinio");
        for &club in &clubs {
            with_club(Some(club), || self.master_sponsor_tick());
        }
        self.runtime.checkpoint("mod Investidor");
        for &club in &clubs {
            with_club(Some(club), || self.investor_tick());
        }
        self.runtime.checkpoint("mod Cotas");
        for &club in &clubs {
            with_club(Some(club), || {
                self.sponsor_slots_tick();
                self.auto_sponsors();
            });
        }
        self.runtime.checkpoint("mod Caixa");
        for &club in &clubs {
            with_club(Some(club), || self.cash_tick());
        }
        self.runtime.checkpoint("mod Emprestimos");
        self.loans_tick();
        self.runtime.checkpoint("mod SuperMundial");
        self.super_mundial_tick();
        self.runtime.checkpoint("mod end");
    }
}
