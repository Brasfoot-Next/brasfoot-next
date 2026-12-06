// Port of the new contract screen a.fy: the salary limit (rF), whether the player accepts
// (dr), the offer (rE) and the signature (dq); and of a.eg.qr(), the contracts the main screen
// warns about.

use brasfoot_engine::messages;
use brasfoot_model::ids::{ClubId, PlayerId};
use brasfoot_model::world::World;

/// The durations of the combo, in days ("6 meses", "1 ano", "2 anos", "3 anos").
pub const DURATIONS: [i64; 4] = [180, 365, 730, 1095];
/// The salary cut a player near the end of his contract accepts, by duration (%).
const CUT_ACCEPTED: [i32; 4] = [1, 3, 5, 12];
/// The raise any other player asks, by duration (%).
const RAISE_ASKED: [i32; 4] = [10, 12, 15, 5];

/// What the player says to an offer (`fy.rE()`).
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// He signed.
    Signed,
    /// He wants this salary, at most the limit; the original asks "Salário recusado" and
    /// signs it on "Sim".
    Asks(i32),
    /// The salary is at the limit or above it (`rF()`), except the limit itself when that is
    /// what the player asks.
    OverLimit(i32),
    /// No salary: nothing happens.
    Nothing,
}

/// `fy.rF()`: a quarter of the market value.
pub fn salary_limit(world: &World, p: PlayerId) -> i32 {
    brasfoot_model::rng::java_round(world.player(p).market_value as f64 * 0.25) as i32
}

/// `fy.dr(int)`: the least the player accepts, a cut if his contract ends within 60 days
/// (`F.fR()`), a raise otherwise.
fn least_accepted(world: &World, p: PlayerId, duration: usize) -> i32 {
    let player = world.player(p);
    let salary = player.salary;
    if player.contract_days_left(world.today_millis()) < 60 {
        salary - salary.wrapping_mul(CUT_ACCEPTED[duration]) / 100
    } else {
        salary + salary.wrapping_mul(RAISE_ASKED[duration]) / 100
    }
}

/// `fy.rE()`: offers `salary` for `duration` (an index of [`DURATIONS`]).
pub fn offer(world: &mut World, p: PlayerId, salary: i32, duration: usize) -> Answer {
    let limit = salary_limit(world, p);
    if salary > 0 && salary < limit {
        let least = least_accepted(world, p, duration);
        if salary >= least {
            sign(world, p, salary, duration);
            Answer::Signed
        } else {
            Answer::Asks(least.min(limit))
        }
    } else if salary == limit && least_accepted(world, p, duration) >= limit {
        // Not in the original, which answers this offer "Salário maior que o limite": a player
        // who wants the limit or more asks for the limit ("Salário recusado"), so offering the
        // salary he asked for was a dead end and only "Sim" on that question signed it. The
        // contract signed is the one that "Sim" gives.
        sign(world, p, salary, duration);
        Answer::Signed
    } else if salary >= limit {
        Answer::OverLimit(limit)
    } else {
        Answer::Nothing
    }
}

/// `fy.dq(int)`: the new contract runs `duration` from the end of the current one
/// (`F.a(long, false)`), at `salary`; the price goes back to the market value (`F.fm()`).
pub fn sign(world: &mut World, p: PlayerId, salary: i32, duration: usize) {
    let player = world.player_mut(p);
    player.price = player.market_value;
    player.contract_until += DURATIONS[duration] * 86_400_000;
    // F.c(false), F.aB(int) and F.fr are transient (the contract screen's state)
    player.salary = salary;
}

/// What the main screen told the human about his squad's contracts ([`main_screen_checks`]).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ContractNotes {
    /// Less than 31 days left: message 66 ("O jogador termina seu contrato em menos de 1 mês.").
    pub ending: Vec<PlayerId>,
    /// Ended: message 67 ("O jogador teve seu contrato encerrado.").
    pub ended: Vec<PlayerId>,
}

/// Port of `a.eg.qr()`, run when the main screen opens on the human's own club: with
/// `autoRenovaContrato` every ended contract runs 180 more days from today (`F.a(180, true)`);
/// then, by `avisoTerminoContrato`, 1 says which contracts ended (message 17/67, only without the
/// automatic renewal) and 2 says once which end within 30 days (message 16/66, `F.r(true)`;
/// `warned` is the transient `F.fr`, empty again after a load as in the game).
pub fn main_screen_checks(world: &mut World, warned: &mut std::collections::HashSet<PlayerId>, club: ClubId) -> ContractNotes {
    let mut notes = ContractNotes::default();
    let today = world.today_millis();
    let squad = world.club(club).squad.clone();
    // F.aB(F.fR()) only keeps the days left for the screens
    if world.game.auto_renew_contracts {
        for &p in &squad {
            if world.player(p).contract_days_left(today) <= 0 {
                world.player_mut(p).contract_until = today + 180 * 86_400_000;
            }
        }
    }
    let Some(coach) = world.club(club).coach else { return notes };
    if world.game.contract_end_warning == 1 && !world.game.auto_renew_contracts {
        for &p in &squad {
            if world.player(p).contract_days_left(today) <= 0 {
                let name = world.player(p).name.clone();
                messages::send(world, coach, 17, 67, name, String::new());
                notes.ended.push(p);
            }
        }
    } else if world.game.contract_end_warning == 2 {
        for &p in &squad {
            if !warned.contains(&p) && world.player(p).contract_days_left(today) < 31 {
                warned.insert(p);
                let name = world.player(p).name.clone();
                messages::send(world, coach, 16, 66, name, String::new());
                notes.ending.push(p);
            }
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use brasfoot_model::ids::CoachId;
    use brasfoot_model::saved::{Club, Coach, Player};

    use super::*;

    const DAY: i64 = 86_400_000;

    /// A made-up club with a coach and players whose contracts end in so many days (today is 0).
    fn world_with(players: &[(i32, i32, i64)]) -> (World, ClubId, Vec<PlayerId>) {
        let mut world = World::default();
        let club = ClubId(0);
        world.coaches.push(Coach { name: "Técnico Teste".into(), ..Default::default() });
        world.clubs.push(Club { name: "Clube Fictício".into(), coach: Some(CoachId(0)), human: true, ..Default::default() });
        let mut ids = Vec::new();
        for (i, &(salary, market_value, days)) in players.iter().enumerate() {
            world.players.push(Player { name: format!("Jogador {i}"), club: Some(club), salary, market_value, contract_until: days * DAY, ..Default::default() });
            ids.push(PlayerId(i as u32));
            world.club_mut(club).squad.push(PlayerId(i as u32));
        }
        (world, club, ids)
    }

    #[test]
    fn an_overpaid_player_signs_for_the_limit_he_asks() {
        // a youth player paid 10,200 with a limit of a quarter of 40,000
        let (mut world, _, ids) = world_with(&[(10_200, 40_000, 400)]);
        let p = ids[0];
        assert_eq!(salary_limit(&world, p), 10_000);
        assert_eq!(offer(&mut world, p, 9_000, 1), Answer::Asks(10_000));
        assert_eq!(offer(&mut world, p, 10_001, 1), Answer::OverLimit(10_000));
        assert_eq!(offer(&mut world, p, 10_000, 1), Answer::Signed);
        assert_eq!(world.player(p).salary, 10_000);
    }

    #[test]
    fn the_limit_is_still_refused_when_the_player_asks_less() {
        let (mut world, _, ids) = world_with(&[(1_000, 40_000, 400)]);
        assert_eq!(offer(&mut world, ids[0], 10_000, 1), Answer::OverLimit(10_000));
        assert_eq!(offer(&mut world, ids[0], 1_100, 0), Answer::Signed);
    }

    #[test]
    fn the_main_screen_warns_once_about_contracts_ending_within_a_month() {
        let (mut world, club, ids) = world_with(&[(1_000, 40_000, 20), (1_000, 40_000, 100)]);
        world.game.contract_end_warning = 2;
        let mut warned = std::collections::HashSet::new();
        let notes = main_screen_checks(&mut world, &mut warned, club);
        assert_eq!(notes.ending, vec![ids[0]]);
        let messages = &world.coach(CoachId(0)).messages;
        assert_eq!((messages.len(), messages[0].sender, messages[0].message_id), (1, 16, 66));
        assert_eq!(messages[0].text1, "Jogador 0");
        assert_eq!(main_screen_checks(&mut world, &mut warned, club), ContractNotes::default());
    }

    #[test]
    fn without_automatic_renewal_the_main_screen_says_which_contracts_ended() {
        let (mut world, club, ids) = world_with(&[(1_000, 40_000, 0), (1_000, 40_000, 100)]);
        world.game.contract_end_warning = 1;
        world.game.auto_renew_contracts = false;
        let notes = main_screen_checks(&mut world, &mut Default::default(), club);
        assert_eq!(notes.ended, vec![ids[0]]);
        assert_eq!(world.coach(CoachId(0)).messages[0].message_id, 67);
        // with it, the contract runs 180 more days and nothing is said
        world.game.auto_renew_contracts = true;
        assert_eq!(main_screen_checks(&mut world, &mut Default::default(), club), ContractNotes::default());
        assert_eq!(world.player(ids[0]).contract_until, 180 * DAY);
    }
}
