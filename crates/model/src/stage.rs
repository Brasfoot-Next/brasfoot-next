//! Methods of the stages of a competition (`best.L`, `f.s`, `f.z`).

use crate::saved::{Stage, StageKind};

impl Stage {
    /// `L.b()`: the competition kind of the stage; a knockout (`f.z.b()`) keeps it in `tR`.
    pub fn kind_code(&self) -> i32 {
        match self.class {
            StageKind::League => self.kind,
            StageKind::Knockout => self.competition_kind,
        }
    }
}

/// `components.aD`: a club's place in a state league (`f.bx`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StateRanking {
    /// `id`: the state.
    pub state: i32,
    /// `d`: the state league's division.
    pub division: i32,
    /// `SC`
    pub club: crate::ids::ClubId,
    /// `c`: the place.
    pub place: i32,
}
