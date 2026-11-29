//! Smart AI (not in the original mod): the board's appetite for risk. Most AI boards keep the
//! wages covered and sell when in the red; a bold one, while chasing a title, promotion or a
//! continental place, borrows and spends beyond that. It either climbs or falls into the bank's
//! stages (ban, intervention), as clubs do in real life (about 1-2% of clubs a year).

use brasfoot_model::ids::ClubId;
use brasfoot_model::world::World;

/// The share of AI boards, in percent, that are bold.
pub const BOLD_SHARE: u64 = 20;
/// The league places a bold board counts as within reach of something.
const CHASING_PLACES: usize = 4;
/// The reputation from which a club always plays for something.
const BIG_CLUB: i32 = 3;

/// Whether the club's board is bold: fixed per club (by its id), with the smart AI only.
pub fn bold_board(world: &World, club: ClubId) -> bool {
    let c = world.club(club);
    world.mods.smart_ai && !c.human && mix(c.id as u64) % 100 < BOLD_SHARE
}

/// Whether the club plays for something now: a big club, or one in its league's top places.
pub fn chasing(world: &World, club: ClubId) -> bool {
    let c = world.club(club);
    if c.reputation >= BIG_CLUB {
        return true;
    }
    let Some(country) = world.game.countries.iter().copied().find(|&k| world.country(k).country == c.country) else { return false };
    for &league in &world.country(country).divisions {
        let Some(table) = world.competition(league).league else { continue };
        if let Some(place) = world.stage(table).clubs.iter().position(|&k| k == club) {
            return place < CHASING_PLACES;
        }
    }
    false
}

/// A bold board playing for something: it borrows, spends and keeps no wage cushion.
pub fn gambling(world: &World, club: ClubId) -> bool {
    bold_board(world, club) && chasing(world, club)
}

/// A fixed scramble of the club's id (splitmix64), so that the bold boards spread evenly.
fn mix(id: u64) -> u64 {
    let mut z = id.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
