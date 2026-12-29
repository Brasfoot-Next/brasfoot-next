//! Attendance and gate income of a match (`best.v`).

use brasfoot_model::countries;
use brasfoot_model::ids::{ClubId, MatchId};
use brasfoot_model::rng::java_round;
use brasfoot_model::runtime::Runtime;
use brasfoot_model::saved::{Stadium, StageKind};
use brasfoot_model::world::World;

/// `aq.qK`: default ticket prices of the four sectors, by competition kind and then by division,
/// reputation or confederation (see [`default_prices`]).
const DEFAULT_PRICES: [&[[i32; 4]]; 9] = [
    &[[5, 15, 20, 30], [3, 12, 15, 25]],
    &[[3, 12, 15, 30], [10, 15, 25, 80], [7, 13, 20, 70], [5, 12, 17, 40], [3, 12, 15, 30]],
    &[[3, 12, 15, 30], [3, 12, 15, 30], [3, 12, 15, 30], [7, 13, 20, 70], [10, 15, 25, 80], [10, 15, 25, 80]],
    &[[3, 5, 12, 20], [3, 12, 15, 30], [3, 12, 15, 30], [5, 12, 20, 50], [10, 15, 25, 70], [10, 15, 25, 70]],
    &[[30, 45, 65, 200], [20, 35, 55, 150]],
    &[[0, 0, 0, 0]],
    &[[20, 25, 45, 150], [20, 25, 40, 120]],
    &[[0, 0, 0, 0]],
    &[[20, 25, 45, 150], [20, 25, 40, 120]],
];

/// `v.a(int, ah)`: the default prices of a club's ground for a competition kind.
pub fn default_prices(world: &World, kind: i32, club: ClubId) -> [i32; 4] {
    let kind = if kind == 10 { 2 } else { kind };
    let c = world.club(club);
    let confederation = countries::confederation(c.country).min(1);
    match kind {
        1 => DEFAULT_PRICES[1][c.division as usize],
        2 | 3 => DEFAULT_PRICES[kind as usize][c.reputation as usize],
        4 | 6 | 8 => DEFAULT_PRICES[kind as usize][confederation as usize],
        5 | 7 => DEFAULT_PRICES[1][c.division as usize],
        _ => [10, 25, 35, 50],
    }
}

/// The prices of a club's ground in a kind of competition. Not the original's, which has the
/// suggested prices or one manual price for every match (`do`, `dp`): the player may set a price
/// for each kind (`ModState::ticket_prices`), at the club's own ground.
pub fn ticket_prices(world: &World, ground: &Stadium, own_ground: bool, kind: i32, club: ClubId) -> [i32; 4] {
    let id = world.club(club).id;
    let set = world.mods.ticket_prices.iter().find(|p| own_ground && p.club == id && p.kind == kind);
    match set {
        Some(p) => p.prices.unwrap_or_else(|| default_prices(world, kind, club)),
        None if ground.automatic_prices => default_prices(world, kind, club),
        None => [ground.ticket_prices[0], ground.ticket_prices[1], ground.ticket_prices[2], ground.ticket_prices[3]],
    }
}

/// The crowd of a sector at a price: 3% less for each unit over the suggested one, 3% more for
/// each unit under it.
fn crowd_at(crowd: i32, suggested: i32, price: i32) -> i32 {
    crowd + (java_round(0.03 * crowd as f64) * (suggested - price) as i64) as i32
}

/// How much the crowd and the income of a match change with these prices, as fractions of the
/// suggested ones', for a ground full in proportion to its sectors.
pub fn price_effect(capacity: [i32; 4], suggested: [i32; 4], prices: [i32; 4]) -> (f64, f64) {
    let (mut crowd, mut income) = ([0i64; 2], [0i64; 2]);
    for i in 0..4 {
        for (side, price) in [suggested[i], prices[i]].into_iter().enumerate() {
            let seats = crowd_at(capacity[i], suggested[i], price).max(0) as i64;
            crowd[side] += seats;
            income[side] += seats * price as i64;
        }
    }
    let change = |v: [i64; 2]| if v[0] > 0 { v[1] as f64 / v[0] as f64 - 1.0 } else { 0.0 };
    (change(crowd), change(income))
}

fn scaled(value: i32, factor: f64) -> i32 {
    java_round(value as f64 * factor) as i32
}

/// Port of `v.b(I)`: the match's attendance per sector and its gate income.
pub fn play_gate(world: &mut World, runtime: &mut Runtime, ground: &Stadium, game_match: MatchId) {
    let m = world.game_match(game_match);
    let home = m.home.expect("home club");
    let away = m.away.expect("away club");
    let own_stadium = m.stadium;
    let competition = world.competition(m.competition.expect("a match with a competition"));
    let (kind, subkind) = (competition.kind, competition.subkind);
    let knockout = m.stage.is_some_and(|s| world.stage(s).class == StageKind::Knockout);
    let prices_for_kind = default_prices(world, kind, home);
    let capacity = ground.capacity.clone();
    const BASE: [[i32; 4]; 6] =
        [[200, 500, 50, 0], [1000, 5000, 1200, 20], [2000, 10000, 1500, 50], [4000, 20000, 2500, 300], [4500, 30000, 3500, 400], [5000, 40000, 5500, 500]];
    let home_club = world.club(home);
    let division = home_club.division as usize;
    let mut crowd = BASE[home_club.reputation as usize];
    if kind == 3 || kind == 10 {
        crowd = crowd.map(|v| scaled(v, 0.7));
    }
    if kind == 0 {
        crowd = crowd.map(|v| scaled(v, 0.4));
    }
    let mut share = 0.3;
    if knockout {
        share += 0.15;
    }
    if kind == 4 || kind == 7 || kind == 9 {
        share += 0.3;
    } else if kind == 6 || kind == 8 || kind == 11 {
        share += 0.15;
    }
    for i in 0..4 {
        crowd[i] += scaled(capacity[i], share);
    }
    let gap = world.club(away).reputation - world.club(home).reputation;
    let factor = [0.0, 0.05, 0.1, 0.15, 0.2, 0.25][gap.unsigned_abs() as usize];
    for v in crowd.iter_mut() {
        if gap > 0 {
            *v += scaled(*v, factor);
        } else if gap < 0 {
            *v -= scaled(*v, factor);
        }
    }
    let support = world.club(home).coach.map(|c| world.coach(c).fan_support).unwrap_or(80);
    let support = support as f64 / 100.0;
    for v in crowd.iter_mut() {
        *v = scaled(*v, support);
    }
    const NOISE: [[i32; 4]; 5] = [[10, 20, 5, 0], [100, 500, 200, 10], [300, 1000, 400, 20], [400, 1200, 500, 30], [500, 1500, 1000, 50]];
    for i in 0..4 {
        let bound = NOISE[division][i];
        if bound > 0 {
            crowd[i] += runtime.rng.fresh_int(bound);
        }
    }
    let own_ground = own_stadium.is_some() && own_stadium == world.club(home).stadium;
    let prices = ticket_prices(world, ground, own_ground, kind, home);
    for i in 0..4 {
        crowd[i] = crowd_at(crowd[i], prices_for_kind[i], prices[i]);
    }
    let mut income = 0;
    for i in 0..4 {
        crowd[i] = crowd[i].max(0).min(capacity[i]);
        income += crowd[i] * prices[i];
    }
    if kind == 7 {
        income *= if subkind != 7 { 3 } else { 5 };
    } else if kind == 9 {
        income *= 2;
    }
    let m = world.game_match_mut(game_match);
    m.attendance = crowd.to_vec();
    m.income = income;
}

#[cfg(test)]
mod tests {
    use super::*;
    use brasfoot_model::mods::TicketPrices;
    use brasfoot_model::saved::Club;

    fn world() -> (World, Stadium, ClubId) {
        let mut world = World::default();
        world.clubs.push(Club { id: 7, division: 1, reputation: 4, country: 29, ..Default::default() });
        (world, Stadium { automatic_prices: false, ticket_prices: vec![11, 16, 26, 81], ..Default::default() }, ClubId(0))
    }

    #[test]
    fn a_price_set_for_a_competition_counts_only_in_it_and_at_home() {
        let (mut world, ground, club) = world();
        world.mods.ticket_prices.push(TicketPrices { club: 7, kind: 4, prices: Some([25, 35, 50, 140]) });
        world.mods.ticket_prices.push(TicketPrices { club: 7, kind: 2, prices: None });
        assert_eq!(ticket_prices(&world, &ground, true, 4, club), [25, 35, 50, 140]);
        assert_eq!(ticket_prices(&world, &ground, true, 2, club), default_prices(&world, 2, club));
        assert_eq!(ticket_prices(&world, &ground, true, 1, club), [11, 16, 26, 81], "the manual price is still for the rest");
        assert_eq!(ticket_prices(&world, &ground, false, 4, club), [11, 16, 26, 81], "another club's ground keeps its own");
    }

    #[test]
    fn a_price_over_the_suggested_one_takes_three_percent_of_the_crowd_for_each_unit() {
        assert_eq!(crowd_at(1000, 10, 10), 1000);
        assert_eq!(crowd_at(1000, 10, 12), 940);
        assert_eq!(crowd_at(1000, 10, 5), 1150);
        let (crowd, income) = price_effect([1000, 0, 0, 0], [10; 4], [12; 4]);
        assert!((crowd + 0.06).abs() < 1e-9 && (income - 0.128).abs() < 1e-9, "{crowd} {income}");
    }
}
