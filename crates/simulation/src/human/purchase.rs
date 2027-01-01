// Port of the purchase of another club's player by a human club: the offer (best.l.a(F, ah,
// int) with c(F, ah)), the purchase of a listed player (best.l.b(F, ah) with d(F, ah)) and what
// a.cz.oL() does when the deal is done (F.a(ah, int, ...), then best.l.a(ah, F): the seller fills
// the positions it was left short of).

use neofoot_model::ids::{ClubId, PlayerId};
use neofoot_model::world::World;

use crate::Sim;

/// `l.a(F, ah, int)`'s answer (0 to 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferAnswer {
    /// 0 "Oferta recusada"
    Refused,
    /// 1 "Compra realizada"
    Accepted,
    /// 2 "Jogador do seu time" (never returned by the offer, kept for its message)
    OwnPlayer,
    /// 3 "Limite de 30 jogadores alcançado" (never returned by the offer)
    SquadLimit,
    /// 4 "Não deseja se transferir para o seu time"
    Unwilling,
    /// 5 "Sem dinheiro para comprar este jogador" (never returned by the offer)
    NoMoney,
    /// 6: the club accepts, the player wants this salary to come.
    WantsSalary(i32),
    /// 7: the club asks this price, and the player this salary if any.
    Counter { price: i32, salary: Option<i32> },
}

/// `l.b(F, ah)`'s answer (0 to 5), the purchase at the listed price.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListedAnswer {
    /// 0 "Não está à venda"
    NotForSale,
    /// 1 "Compra realizada": the player has moved.
    Bought,
    /// 2 "Jogador do seu time"
    OwnPlayer,
    /// 3 "Limite de 32 jogadores alcançado" (the check is 35)
    SquadLimit,
    /// 4 "Não deseja se transferir para o seu time"
    Unwilling,
    /// 5 "Sem dinheiro para comprar este jogador"
    NoMoney,
}

/// The answer of `l.a(F, ah)`, the loan of a player listed for loan, in the order it checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoanAnswer {
    /// 5: not listed for loan (`F.fz()`).
    NotForLoan,
    /// 2: the player is already at the borrowing club.
    OwnPlayer,
    /// 6: the borrowing club has 35 players or more.
    SquadLimit,
    /// 3: the borrowing club already has `BORROWED_MAX` players on loan.
    BorrowedLimit,
    /// 4: `l.d(F, ah)`, the player does not want to come.
    Unwilling,
    /// 1: lent for a year (`F.q(ah)`).
    Borrowed,
}

/// The buying club's squad cap (`ah.kc().size() >= 35`).
const SQUAD_CAP: usize = 35;
/// `bs.An`: maximum players borrowed at a club simultaneously.
pub const BORROWED_MAX: usize = 4;
/// `bs.Ao`: maximum players of a club out on loan simultaneously.
pub const LENT_MAX: usize = 10;

/// The loans whose player is now at `club` (the count in `l.a(F, ah)`, over `SR.bt()`).
pub fn borrowed_count(world: &World, club: ClubId) -> usize {
    world.game.loans.iter().filter(|l| l.player.is_some_and(|p| world.player(p).club == Some(club))).count()
}

/// `l.c(F, ah)` and `l.d(F, ah)`: 0 the player comes, 2 he comes for twice his salary (`cu`),
/// 1 he does not come. By the buyer's and the seller's reputations and confederations.
fn willingness(world: &World, p: PlayerId, buyer: ClubId) -> (i32, i32) {
    let b = world.club(buyer);
    if confederation(world, buyer) == 0 {
        return (0, 0);
    }
    let player = world.player(p);
    let seller = player.club.map(|c| world.club(c).reputation).unwrap_or(0);
    // F.gh(): the confederation of the player's club, -1 without one
    let player_confederation = player.club.map(|c| confederation(world, c)).unwrap_or(-1);
    if player_confederation == 0 && seller >= 4 {
        if b.reputation >= 4 || b.division == 1 {
            return (0, 0);
        }
        if b.reputation >= 3 || b.division == 1 {
            return (2, player.salary.wrapping_mul(2));
        }
    } else if (seller >= 3 && b.reputation >= 3) || (seller == 3 && (b.reputation == 2 || b.reputation == 1)) || seller <= 2 {
        return (0, 0);
    }
    (1, 0)
}

/// `ah.gg()`: the confederation of the club's country.
fn confederation(world: &World, club: ClubId) -> i32 {
    neofoot_model::countries::confederation(world.club(club).country)
}

/// `l.a(F, ah, int)`: the seller's price from its depth at the player's position, then the
/// player's will. Prices are in `int`, as in the original.
pub fn offer(world: &World, p: PlayerId, buyer: ClubId, amount: i32) -> OfferAnswer {
    let player = world.player(p);
    let seller = player.club.expect("an offer is for a player with a club");
    let counts = squad_counts(world, seller);
    const ENOUGH: [i32; 5] = [3, 4, 4, 5, 4];
    const SCARCE: [f64; 6] = [1.5, 1.5, 1.5, 1.5, 2.0, 1.0];
    const SHORT: [f64; 6] = [1.0, 1.0, 1.0, 1.0, 1.5, 2.0];
    const PREMIUM: [f64; 6] = [0.5, 0.2, 0.2, 0.2, 0.5, 1.0];
    const DISCOUNT: [i32; 6] = [15, 20, 20, 10, 10, 2];
    let position = player.position as usize;
    let value = player.market_value;
    let round = |share: f64| (value as f64 * share).round() as i64 as i32;
    let price = if counts[position] >= ENOUGH[position] {
        if player.strength >= 30 && player.age <= 35 {
            value.wrapping_add(round(PREMIUM[position]))
        } else {
            // Math.round((float) (fk() * var8[pos] / 100)), the product in int
            value.wrapping_sub((value.wrapping_mul(DISCOUNT[position]) / 100) as f32 as i32)
        }
    } else if counts[position] == 1 {
        value.wrapping_add(round(SCARCE[position]))
    } else {
        value.wrapping_add(round(SHORT[position]))
    };
    if amount >= price {
        return match willingness(world, p, buyer) {
            (1, _) => OfferAnswer::Unwilling,
            (2, salary) => OfferAnswer::WantsSalary(salary),
            _ => OfferAnswer::Accepted,
        };
    }
    if world.club(buyer).cash >= price as i64 {
        match willingness(world, p, buyer) {
            (0, _) => return OfferAnswer::Counter { price, salary: None },
            (2, salary) => return OfferAnswer::Counter { price, salary: Some(salary) },
            _ => {}
        }
    }
    OfferAnswer::Refused
}

/// `ah.J(false)`: the squad by position, loans left out (the sixth count is the holding
/// midfielders).
fn squad_counts(world: &World, club: ClubId) -> [i32; 6] {
    let mut counts = [0; 6];
    for &p in &world.club(club).squad {
        let x = world.player(p);
        if !x.on_loan {
            counts[x.position as usize] += 1;
            if x.position == 3 && x.style == 0 {
                counts[5] += 1;
            }
        }
    }
    counts
}

impl Sim<'_> {
    /// `l.b(F, ah)`: the purchase of a listed player at his price. Not in the original: another
    /// human who sells him pays the release fee, as when a club of the computer buys him.
    pub fn buy_listed(&mut self, p: PlayerId, buyer: ClubId) -> ListedAnswer {
        let player = self.world.player(p);
        if !player.listed_for_sale {
            return ListedAnswer::NotForSale;
        }
        if player.club == Some(buyer) {
            return ListedAnswer::OwnPlayer;
        }
        let price = player.price;
        if self.world.club(buyer).cash < price as i64 {
            return ListedAnswer::NoMoney;
        }
        if self.world.club(buyer).squad.len() >= SQUAD_CAP {
            return ListedAnswer::SquadLimit;
        }
        if willingness(self.world, p, buyer).0 == 1 {
            return ListedAnswer::Unwilling;
        }
        self.sell(p, buyer, price);
        ListedAnswer::Bought
    }

    /// `l.a(F, ah)`: the loan of a player listed for loan, for a year (`F.q(ah)`). The owner's
    /// own limit of players out on loan (`bs.Ao`) is not checked here, as in the original.
    pub fn borrow_listed(&mut self, p: PlayerId, borrower: ClubId) -> LoanAnswer {
        let player = self.world.player(p);
        if !player.listed_for_loan {
            return LoanAnswer::NotForLoan;
        }
        if player.club == Some(borrower) {
            return LoanAnswer::OwnPlayer;
        }
        if self.world.club(borrower).squad.len() >= SQUAD_CAP {
            return LoanAnswer::SquadLimit;
        }
        if borrowed_count(self.world, borrower) >= BORROWED_MAX {
            return LoanAnswer::BorrowedLimit;
        }
        if willingness(self.world, p, borrower).0 == 1 {
            return LoanAnswer::Unwilling;
        }
        self.lend(p, borrower);
        LoanAnswer::Borrowed
    }

    /// `cz.oL()` once the deal is done: the player moves for `fee`, with the salary he asked if
    /// any (`F.ae(int)`), and the seller fills the positions it is now short of (`l.a(ah, F)`).
    pub fn complete_purchase(&mut self, p: PlayerId, buyer: ClubId, fee: i32, salary: Option<i32>) {
        if let Some(salary) = salary {
            self.world.player_mut(p).salary = salary;
        }
        let seller = self.world.player(p).club.expect("a purchase is from a club");
        self.transfer(p, buyer, fee);
        self.refill_after_sale(seller, p);
    }

    /// `cz.oL()` when the player's club is another human's and he accepts: the player moves.
    pub fn complete_sale_between_humans(&mut self, p: PlayerId, buyer: ClubId, fee: i32) {
        self.transfer(p, buyer, fee);
    }

    /// `l.a(ah, F)`: for each position the seller is short of ({2, 3, 3, 5, 3}), it signs a player
    /// of the sold one's position and strength (the original passes his, whatever the position).
    fn refill_after_sale(&mut self, club: ClubId, sold: PlayerId) {
        const MINIMUM: [i32; 5] = [2, 3, 3, 5, 3];
        let (position, strength) = {
            let x = self.world.player(sold);
            (x.position, x.strength)
        };
        let counts = squad_counts(self.world, club);
        for (i, &minimum) in MINIMUM.iter().enumerate() {
            if counts[i] < minimum {
                self.sign_for_position(club, position, strength);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use neofoot_engine::hooks::NoSystems;
    use neofoot_model::clock::Clock;
    use neofoot_model::rng::RandomSource;
    use neofoot_model::runtime::Runtime;
    use neofoot_model::saved::{Club, Day, Loan, Player};

    use super::*;

    fn test_world() -> (World, Runtime, ClubId, ClubId, PlayerId) {
        let mut world = World::default();
        let mut runtime = Runtime::new(RandomSource::deterministic(1));
        runtime.clock = Clock::fixed(1_798_761_600_000, "America/Sao_Paulo");
        world.game.days.push(Day { date: runtime.clock.date_now(2027, 0, 3), ..Default::default() });
        world.game.day = 0;

        let buyer = ClubId(0);
        let seller = ClubId(1);
        world.clubs.push(Club { id: 0, name: "Buyer FC".into(), country: 29, reputation: 4, human: true, cash: 5_000_000, ..Default::default() });
        world.clubs.push(Club { id: 1, name: "Seller FC".into(), country: 29, reputation: 3, human: false, cash: 5_000_000, ..Default::default() });
        world.game.clubs.extend([buyer, seller]);

        let p = PlayerId(0);
        world.players.push(Player {
            name: "Alvo".into(),
            club: Some(seller),
            market_value: 1_234_567,
            price: 1_234_567,
            salary: 50_000,
            listed_for_sale: true,
            listed_for_loan: true,
            ..Default::default()
        });
        world.club_mut(seller).squad.push(p);
        world.game.players.push(p);

        (world, runtime, buyer, seller, p)
    }

    #[test]
    fn a_sale_between_humans_moves_the_fee_once() {
        let (mut world, mut runtime, buyer, seller, p) = test_world();
        world.club_mut(seller).human = true;
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };

        sim.complete_sale_between_humans(p, buyer, 2_000_000);
        assert_eq!(world.player(p).club, Some(buyer));
        assert!(world.player(p).sold_between_humans);
        assert_eq!(world.club(buyer).cash, 3_000_000);
        assert_eq!(world.club(buyer).finances.expense_transfers, 2_000_000);
        assert_eq!(world.club(seller).cash, 7_000_000);
        assert_eq!(world.club(seller).finances.income_transfers, 2_000_000);
    }

    #[test]
    fn a_human_pays_the_release_fee_of_a_listed_player_another_human_buys() {
        let (mut world, mut runtime, buyer, seller, p) = test_world();
        world.club_mut(seller).human = true;
        // four months of contract: 25 in 100
        let until = world.today_millis() + 120 * 86_400_000;
        let x = world.player_mut(p);
        (x.contract_until, x.price, x.market_value) = (until, 1_000_000, 1_000_000);
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };

        assert_eq!(sim.buy_listed(p, buyer), ListedAnswer::Bought);
        assert_eq!(world.club(buyer).cash, 4_000_000);
        assert_eq!(world.club(seller).cash, 5_750_000);
        assert_eq!(world.club(seller).finances.income_transfers, 1_000_000);
        assert_eq!(world.club(seller).finances.expense_type8, 250_000);
    }

    #[test]
    fn a_club_of_the_computer_pays_no_release_fee() {
        let (mut world, mut runtime, buyer, seller, p) = test_world();
        world.player_mut(p).contract_until = world.today_millis() + 120 * 86_400_000;
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };

        assert_eq!(sim.buy_listed(p, buyer), ListedAnswer::Bought);
        assert_eq!(world.club(seller).cash, 5_000_000);
    }

    #[test]
    fn a_loan_between_humans_moves_no_money() {
        let (mut world, mut runtime, buyer, seller, p) = test_world();
        world.club_mut(seller).human = true;
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };

        assert_eq!(sim.borrow_listed(p, buyer), LoanAnswer::Borrowed);
        assert_eq!(world.club(buyer).cash, 5_000_000);
        assert_eq!(world.club(seller).cash, 5_000_000);
    }

    #[test]
    fn buy_listed_transfers_at_exact_listed_price() {
        let (mut world, mut runtime, buyer, seller, p) = test_world();
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };

        assert_eq!(sim.buy_listed(p, buyer), ListedAnswer::Bought);
        assert_eq!(world.player(p).club, Some(buyer));
        assert!(!world.player(p).listed_for_sale);
        assert!(!world.player(p).listed_for_loan);
        assert_eq!(world.club(buyer).cash, 5_000_000 - 1_234_567);
        assert!(world.club(buyer).squad.contains(&p));
        assert!(!world.club(seller).squad.contains(&p));
    }

    #[test]
    fn borrow_listed_transfers_player_on_loan_and_enforces_limits() {
        let (mut world, mut runtime, buyer, seller, p) = test_world();
        let mut hooks = NoSystems::default();
        let mut sim = Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None };

        assert_eq!(sim.borrow_listed(p, buyer), LoanAnswer::Borrowed);
        assert_eq!(world.player(p).club, Some(buyer));
        assert!(world.player(p).on_loan);
        assert!(!world.player(p).listed_for_loan);
        assert!(!world.player(p).listed_for_sale);
        assert_eq!(world.club(buyer).cash, 5_000_000);
        assert_eq!(borrowed_count(&world, buyer), 1);
        assert!(world.game.loans.iter().any(|l| l.player == Some(p) && l.owner == Some(seller)));

        // lend() clears the listing, so he is no longer for loan
        assert_eq!(Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None }.borrow_listed(p, buyer), LoanAnswer::NotForLoan);
    }

    #[test]
    fn borrow_listed_checks_in_the_order_of_l_a() {
        let (mut world, mut runtime, buyer, seller, p) = test_world();
        let mut hooks = NoSystems::default();

        // Not listed for loan
        world.player_mut(p).listed_for_loan = false;
        assert_eq!(Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None }.borrow_listed(p, buyer), LoanAnswer::NotForLoan);

        // Own player
        world.player_mut(p).listed_for_loan = true;
        assert_eq!(Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None }.borrow_listed(p, seller), LoanAnswer::OwnPlayer);

        // Borrowed cap (4)
        for i in 1..=BORROWED_MAX {
            let pid = PlayerId(i as u32);
            world.players.push(Player { name: format!("Emp {i}"), club: Some(buyer), on_loan: true, ..Default::default() });
            world.club_mut(buyer).squad.push(pid);
            world.game.loans.push(Loan { until: 0, owner: Some(seller), flag_po: false, player: Some(pid) });
        }
        assert_eq!(Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None }.borrow_listed(p, buyer), LoanAnswer::BorrowedLimit);

        // The owner's lent cap (`bs.Ao`) is not part of l.a(F, ah)
        world.game.loans.clear();
        let other = ClubId(2);
        world.clubs.push(Club { id: 2, name: "Other FC".into(), country: 29, reputation: 4, ..Default::default() });
        for i in 0..LENT_MAX {
            let pid = PlayerId(world.players.len() as u32);
            world.players.push(Player { name: format!("Out {i}"), club: Some(other), on_loan: true, ..Default::default() });
            world.game.loans.push(Loan { until: 0, owner: Some(seller), flag_po: false, player: Some(pid) });
        }
        assert_eq!(Sim { world: &mut world, runtime: &mut runtime, hooks: &mut hooks, human: None }.borrow_listed(p, buyer), LoanAnswer::Borrowed);
    }
}
