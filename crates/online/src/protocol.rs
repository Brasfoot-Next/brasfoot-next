//! The messages of a room. They travel through the relay or Cloudflare Official Server as
//! binary frames, compressed CBOR (`sync::encode`), split in pieces when big (`wire`).

use neofoot_model::ids::{ClubId, CoachId, MatchId, PlayerId};
use serde::{Deserialize, Serialize};

use crate::rules::{AutoSubPlan, CustomClubSpec, OfferRejectReason, RoomPodium, RoomRules};
use crate::sync::Changes;

/// The secret that says who a player is, kept on his computer or browser; never shown.
pub type PlayerKey = String;

/// The number the relay gives each connection.
pub type PeerId = u32;

/// The most human coaches in a room (supports a full 20-club national league).
pub const MAX_COACHES: usize = 20;

/// The version of these messages; a room only takes peers that speak the same one.
pub const PROTOCOL: u32 = 2;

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
    /// Consecutive timed/forced rounds missed without marking Ready.
    #[serde(default)]
    pub afk_streak: u8,
    /// Pre-round automatic substitution plan (Daily League & offline stand-in).
    #[serde(default)]
    pub auto_sub: AutoSubPlan,
    /// Optional official account id (Discord / email account for Official Rooms).
    #[serde(default)]
    pub account_id: Option<String>,
}

/// What the room is doing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Phase {
    /// Pre-game lobby: players join, pick/draw/create clubs, host adjusts rules and starts.
    Lobby,
    /// The players manage their clubs; the round advances when all are ready or deadline hits.
    Planning {
        #[serde(default)]
        deadline_unix: Option<i64>,
    },
    /// The host/server advances calendar days until the next matchday (skipping empty days).
    Simulating { day: i32 },
    /// The live round: the host plays the minutes.
    Round,
    /// The room reached its target season limit: final podium and weighted ranking.
    Finished { podium: RoomPodium },
}

impl Phase {
    pub fn is_planning(&self) -> bool {
        matches!(self, Phase::Planning { .. })
    }

    pub fn is_lobby(&self) -> bool {
        matches!(self, Phase::Lobby)
    }

    pub fn is_finished(&self) -> bool {
        matches!(self, Phase::Finished { .. })
    }

    pub fn deadline_unix(&self) -> Option<i64> {
        match self {
            Phase::Planning { deadline_unix } => *deadline_unix,
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomState {
    pub name: String,
    pub members: Vec<Member>,
    pub phase: Phase,
    #[serde(default)]
    pub rules: RoomRules,
    /// Count of completed match rounds in this room.
    #[serde(default)]
    pub round_number: u32,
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

    pub fn coach_count(&self) -> usize {
        self.members.iter().filter(|m| m.coach.is_some()).count()
    }

    pub fn all_ready(&self) -> bool {
        self.coaches_online().all(|m| m.ready)
    }

    /// The coaches whose team is set for the next round, connected or not.
    pub fn ready_count(&self) -> usize {
        self.members.iter().filter(|m| m.coach.is_some() && m.ready).count()
    }

    /// Whether everyone being ready plays the round at once. Never in a league with fixed
    /// hours: there, ready means queued for the next hour.
    pub fn advances_when_ready(&self) -> bool {
        !self.rules.is_scheduled_daily() && self.all_ready()
    }

    /// Whether the round is played when its time comes. A league with fixed hours skips the
    /// hour when no coach set his team.
    pub fn plays_on_time(&self) -> bool {
        !self.rules.is_scheduled_daily() || self.ready_count() > 0
    }
}

/// A peer to the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToHost {
    /// The first message: who he is and the copy of the career he has, if any.
    Hello {
        key: PlayerKey,
        name: String,
        protocol: u32,
        app_version: String,
        copy: Option<(String, u64)>,
        #[serde(default)]
        account_id: Option<String>,
    },
    /// What he changed in his world since the last state he got.
    Changes { seq: u32, changes: Changes },
    /// He takes a club (`None` draws randomly among eligible clubs), optionally rebranding it
    /// in `CreateOwnClub` mode.
    TakeClub {
        club: Option<ClubId>,
        coach_name: String,
        nationality: i32,
        #[serde(default)]
        custom_club: Option<CustomClubSpec>,
    },
    Ready(bool),
    SetAutoSub(AutoSubPlan),
    Chat(String),
    /// A move in the live round (`round`).
    Round(RoundMove),
    /// An offer for a player of another human's club, for its owner to answer.
    Offer(Offer),
    /// The owner's answer to an offer he got.
    OfferAnswer { offer: Offer, accepted: bool },
    /// A counter-offer sent back by the selling coach with a new fee.
    CounterOffer { offer: Offer, new_fee: i32 },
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
    /// Optional unix timestamp (seconds) after which the offer expires automatically.
    #[serde(default)]
    pub expires_at_unix: Option<i64>,
    /// If set, this offer is a counter-offer referencing an earlier offer id.
    #[serde(default)]
    pub counter_of: Option<u32>,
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
    /// An offer was rejected by room rules (e.g. official market anti-cheat band).
    OfferRejected { id: u32, reason: OfferRejectReason },
    /// A counter-offer arrived for the buyer to accept or decline.
    CounterOffer { offer: Offer, new_fee: i32 },
    /// The player was evicted from their club (e.g. consecutive AFK rounds).
    Evicted { reason: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    Full,
    Version,
    Banned,
    AccountRequired,
    RoomFinished,
    ClosedMidSeason,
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
