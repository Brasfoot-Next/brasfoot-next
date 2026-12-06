//! The messages of a room. They travel through the relay (`server/relay`) as binary frames,
//! compressed CBOR (`sync::encode`), split in pieces when big (`wire`).

use brasfoot_model::ids::{ClubId, CoachId, MatchId, PlayerId};
use serde::{Deserialize, Serialize};

use crate::sync::Changes;

/// The secret that says who a player is, kept on his computer or browser; never shown.
pub type PlayerKey = String;

/// The number the relay gives each connection.
pub type PeerId = u32;

/// The most human coaches in a room.
pub const MAX_COACHES: usize = 8;

/// The version of these messages; a room only takes peers that speak the same one.
pub const PROTOCOL: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Host,
    CoHost,
    Player,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub key: PlayerKey,
    pub name: String,
    pub role: Role,
    /// The coach he plays as, once he took a club.
    pub coach: Option<CoachId>,
    pub online: bool,
    pub ready: bool,
}

/// What the room is doing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Phase {
    /// The players change their clubs; the days go on when they are all ready.
    Planning,
    /// The host plays the days.
    Simulating { day: i32 },
    /// The live round: the host plays the minutes.
    Round,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomState {
    pub name: String,
    pub members: Vec<Member>,
    pub phase: Phase,
}

impl RoomState {
    pub fn member(&self, key: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.key == key)
    }

    pub fn member_mut(&mut self, key: &str) -> Option<&mut Member> {
        self.members.iter_mut().find(|m| m.key == key)
    }

    /// The members with a club whose say the room waits for.
    pub fn coaches_online(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|m| m.online && m.coach.is_some())
    }

    pub fn all_ready(&self) -> bool {
        self.coaches_online().all(|m| m.ready)
    }
}

/// A peer to the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToHost {
    /// The first message: who he is and the copy of the career he has, if any.
    Hello { key: PlayerKey, name: String, protocol: u32, app_version: String, copy: Option<(String, u64)> },
    /// What he changed in his world since the last state he got.
    Changes { seq: u32, changes: Changes },
    /// He takes a club without a human coach.
    TakeClub { club: ClubId, coach_name: String, nationality: i32 },
    Ready(bool),
    Chat(String),
    /// A move in the live round (`round`).
    Round(RoundMove),
    /// An offer for a player of another human's club, for its owner to answer.
    Offer(Offer),
    /// The owner's answer to an offer he got.
    OfferAnswer { offer: Offer, accepted: bool },
}

/// An offer between two humans of the room (`l.a` asked the selling coach on the same screen;
/// online he is on his own). The seller's game makes the sale when he accepts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    /// The buyer's number for it, to match the answer.
    pub id: u32,
    /// The buyer, as the host knows him (what the buyer sends here is ignored).
    pub from: PlayerKey,
    pub from_name: String,
    pub player: PlayerId,
    pub buyer: ClubId,
    pub fee: i32,
}

/// The host to one peer or to all.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToPeer {
    /// Refused at the door.
    Refused(Refusal),
    /// The whole career, as a save file (`.bfn` bytes), and the room. `config` is the text of
    /// the host's `bfmod.config`, which rules the mod systems.
    World { career_id: String, version: u64, save: Vec<u8>, config: String, room: RoomState },
    /// The career is the one he has: only the room.
    Same { version: u64, room: RoomState },
    /// What changed in the host's world; `version` counts the change sets.
    Changes { version: u64, changes: Changes },
    /// His change set `seq` is in (it came back in a `Changes`).
    Accepted { seq: u32 },
    /// His change set `seq` clashed with someone else's: `restore` undoes it.
    Conflict { seq: u32, restore: Changes },
    Room(RoomState),
    Chat { from: String, text: String },
    /// The live round's state after a minute.
    Round(RoundFrame),
    /// An offer for one of his players.
    Offer(Offer),
    /// The answer to an offer he made.
    OfferAnswer { offer: Offer, accepted: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    Full,
    Version,
    Banned,
}

/// What a player does in the live round's substitutions window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RoundMove {
    /// Two places of his match swapped (`cD.H(int, int)`); `side` 0 is home.
    Swap { game_match: MatchId, side: usize, from: usize, to: usize },
    /// He closed the window.
    Done,
    /// He opens the window himself (a pause).
    Pause,
}

/// The round as the host's screen shows it, after a minute.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoundFrame {
    /// The round itself (`LiveRound` without its engines), as CBOR.
    pub round: Vec<u8>,
    pub changes: Changes,
    pub version: u64,
    /// A window open for a player (his key, the match, half time) and the seconds it has left.
    pub waiting: Option<(PlayerKey, MatchId, bool, u32)>,
    pub over: bool,
}
