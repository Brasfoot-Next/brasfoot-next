//! The two sides of a room without the network: the host (or dedicated Cloudflare WASM server),
//! whose world is the truth, and a player, whose world follows it. The app feeds them the
//! messages and sends what they return.

use std::collections::BTreeMap;

use neofoot_model::ids::{ClubId, CoachId};
use neofoot_model::world::World;

use crate::protocol::{MAX_COACHES, Member, Offer, PROTOCOL, PeerId, Phase, PlayerKey, Refusal, Role, RoomState, RoundMove, ToHost, ToPeer};
use crate::rules::{
    AutoSubPlan, ClubSelectionMode, CustomClubSpec, OfferRejectReason, RoomPodium, RoomRules, can_join_mid_season, compute_podium, draw_eligible_club, eligible_clubs, validate_offer_fee,
};
use crate::sync::{self, Arena, Changes, Conflict, Part, Snapshot};

/// Who gets a message of the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    All,
    Peer(PeerId),
}

pub type Out = (Target, ToPeer);

/// What the host's app has to do for a player: the session cannot, it has no game.
#[derive(Clone, Debug, PartialEq)]
pub enum HostEvent {
    /// A player takes a club (`Career::add_room_coach`), optionally rebranding it via
    /// `custom_club`, then [`Host::assign`].
    TakeClub {
        key: PlayerKey,
        club: ClubId,
        coach_name: String,
        nationality: i32,
        custom_club: Option<CustomClubSpec>,
    },
    /// A player's move in the live round.
    Round { key: PlayerKey, action: RoundMove },
    /// A chat line, to show on the host's screen too.
    Chat { from: String, text: String },
    /// An offer for a player of the host's club.
    Offer(Offer),
    /// The answer to an offer the host made.
    OfferAnswer { offer: Offer, accepted: bool },
    /// A counter-offer for a player the host tried to buy.
    CounterOffer { offer: Offer, new_fee: i32 },
    /// An offer the host tried to make was rejected by room rules.
    OfferRejected { id: u32, reason: OfferRejectReason },
}

pub struct Host {
    pub room: RoomState,
    pub key: PlayerKey,
    pub career_id: String,
    /// The state every player has (or will have once the messages in flight arrive).
    snapshot: Snapshot,
    pub version: u64,
    /// The players connected, by the relay's number.
    peers: BTreeMap<PeerId, PlayerKey>,
    pub banned: Vec<PlayerKey>,
    app_version: String,
    draw_counter: u64,
}

impl Host {
    pub fn new(world: &World, career_id: String, room_name: String, key: PlayerKey, name: String, coach: Option<CoachId>, app_version: String) -> Self {
        let mut rules = RoomRules::private_default();
        rules.use_lobby = false;
        Self::new_with_rules(world, career_id, room_name, key, name, coach, app_version, rules)
    }

    pub fn new_with_rules(
        world: &World,
        career_id: String,
        room_name: String,
        key: PlayerKey,
        name: String,
        coach: Option<CoachId>,
        app_version: String,
        rules: RoomRules,
    ) -> Self {
        let phase = if rules.use_lobby { Phase::Lobby } else { Phase::Planning { deadline_unix: None } };
        let me = Member {
            key: key.clone(),
            name,
            role: Role::Host,
            coach,
            online: true,
            ready: false,
            afk_streak: 0,
            auto_sub: AutoSubPlan::default(),
            account_id: None,
        };
        Host {
            room: RoomState { name: room_name, members: vec![me], phase, rules, round_number: 0 },
            key,
            career_id,
            snapshot: Snapshot::of(world),
            version: 0,
            peers: BTreeMap::new(),
            banned: Vec::new(),
            app_version,
            draw_counter: 1,
        }
    }

    /// Creates a dedicated headless server host (e.g. Cloudflare Durable Object WASM) with no
    /// fake human host member in `room.members`.
    pub fn new_dedicated(
        world: &World,
        career_id: String,
        room_name: String,
        app_version: String,
        rules: RoomRules,
        initial_phase: Phase,
    ) -> Self {
        Host {
            room: RoomState { name: room_name, members: Vec::new(), phase: initial_phase, rules, round_number: 0 },
            key: "official-server".to_owned(),
            career_id,
            snapshot: Snapshot::of(world),
            version: 0,
            peers: BTreeMap::new(),
            banned: Vec::new(),
            app_version,
            draw_counter: 1,
        }
    }

    /// Restores a dedicated headless host from persisted Durable Object state.
    #[allow(clippy::too_many_arguments)]
    pub fn restore_dedicated(
        world: &World,
        room: RoomState,
        career_id: String,
        version: u64,
        peers: BTreeMap<PeerId, PlayerKey>,
        banned: Vec<PlayerKey>,
        app_version: String,
        draw_counter: u64,
    ) -> Self {
        Host {
            room,
            key: "official-server".to_owned(),
            career_id,
            snapshot: Snapshot::of(world),
            version,
            peers,
            banned,
            app_version,
            draw_counter,
        }
    }

    pub fn peers(&self) -> &BTreeMap<PeerId, PlayerKey> {
        &self.peers
    }

    pub fn draw_counter(&self) -> u64 {
        self.draw_counter
    }

    pub fn peer_key(&self, peer: PeerId) -> Option<&PlayerKey> {
        self.peers.get(&peer)
    }

    pub fn peer_of(&self, key: &str) -> Option<PeerId> {
        self.peers.iter().find(|(_, k)| k.as_str() == key).map(|(&p, _)| p)
    }

    /// The host's own changes since the last ones sent, to everyone.
    pub fn flush(&mut self, world: &World) -> Option<Out> {
        let changes = self.snapshot.diff(world, None);
        if changes.is_empty() {
            return None;
        }
        self.snapshot.commit(&changes).expect("the host's own changes fit its snapshot");
        self.version += 1;
        Some((Target::All, ToPeer::Changes { version: self.version, changes }))
    }

    /// A minute of the live round: the round as the host's screen has it and what changed in
    /// the day's matches, clubs and players (`only`); the rest goes with the next [`Self::flush`].
    pub fn round_frame(&mut self, world: &World, only: &[(Arena, u32)], round: Vec<u8>, waiting: Option<(PlayerKey, neofoot_model::ids::MatchId, bool, u32)>, over: bool) -> Out {
        let changes = self.snapshot.diff_parts(world, Some(only), &[Part::Game]);
        if !changes.is_empty() {
            self.snapshot.commit(&changes).expect("the host's own changes fit its snapshot");
            self.version += 1;
        }
        (Target::All, ToPeer::Round(crate::protocol::RoundFrame { round, changes, version: self.version, waiting, over }))
    }

    /// The state everyone should have; a player whose world hashes otherwise gets the career
    /// again.
    pub fn digest(&self) -> u64 {
        self.snapshot.digest()
    }

    fn room_out(&self) -> Out {
        (Target::All, ToPeer::Room(self.room.clone()))
    }

    /// Updates room rules while in the pre-game lobby.
    pub fn update_rules(&mut self, rules: RoomRules) -> Vec<Out> {
        if !self.room.phase.is_lobby() {
            return Vec::new();
        }
        self.room.rules = rules;
        vec![self.room_out()]
    }

    /// Starts the room from `Phase::Lobby` into `Phase::Planning`.
    pub fn start_room(&mut self, deadline_unix: Option<i64>) -> Vec<Out> {
        if !self.room.phase.is_lobby() {
            return Vec::new();
        }
        self.set_phase(Phase::Planning { deadline_unix })
    }

    /// Finishes the room once its season limit is reached, computing the final podium.
    pub fn finish_room(&mut self, world: &World) -> (RoomPodium, Vec<Out>) {
        let podium = compute_podium(world, &self.room.members, self.room.rules.official);
        let mut outs: Vec<Out> = self.flush(world).into_iter().collect();
        self.room.phase = Phase::Finished { podium: podium.clone() };
        outs.push(self.room_out());
        (podium, outs)
    }

    /// Tracks AFK streaks when a timed or forced round advances. Coaches who missed
    /// `rules.afk_evict_rounds` consecutive rounds are freed from their club (club returns to AI).
    /// Returns evicted `(key, member_name, club_id)` tuples plus outgoing messages.
    pub fn record_round_readiness(&mut self, world: &mut World) -> (Vec<(PlayerKey, String, ClubId)>, Vec<Out>) {
        self.room.round_number += 1;
        let limit = self.room.rules.afk_evict_rounds;
        let mut evicted = Vec::new();
        let mut outs = Vec::new();

        for m in &mut self.room.members {
            let Some(coach_id) = m.coach else { continue };
            if m.ready {
                m.afk_streak = 0;
                continue;
            }
            if limit == 0 {
                continue;
            }
            m.afk_streak = m.afk_streak.saturating_add(1);
            if m.afk_streak >= limit && m.role != Role::Host {
                if let Some(club_id) = world.coaches.get(coach_id.index()).and_then(|c| c.club_id) {
                    if let Some(c) = world.clubs.get_mut(club_id.index()) {
                        c.human = false;
                    }
                    if let Some(co) = world.coaches.get_mut(coach_id.index()) {
                        co.human = false;
                        co.club_id = None;
                    }
                    world.game.human_coaches.retain(|&c| c != coach_id);
                    world.game.human_clubs.retain(|&c| c != club_id);
                    evicted.push((m.key.clone(), m.name.clone(), club_id));
                }
                m.coach = None;
                m.afk_streak = 0;
                m.ready = false;
            }
        }

        for (key, _, _) in &evicted {
            if let Some(peer) = self.peer_of(key) {
                outs.push((Target::Peer(peer), ToPeer::Evicted { reason: format!("AFK por {limit} rodadas consecutivas") }));
            }
        }
        if !evicted.is_empty() {
            outs.extend(self.flush(world));
            outs.push(self.room_out());
        }
        (evicted, outs)
    }

    /// A message of a peer. `save` makes the career's save file, for a player who needs it.
    pub fn receive(&mut self, world: &mut World, peer: PeerId, message: ToHost, save: impl FnOnce(&World) -> (Vec<u8>, String)) -> (Vec<Out>, Option<HostEvent>) {
        let mut out = Vec::new();
        if let ToHost::Hello { key, name, protocol, app_version, copy, account_id } = message {
            if protocol != PROTOCOL || (!self.room.rules.official && app_version != self.app_version) {
                return (vec![(Target::Peer(peer), ToPeer::Refused(Refusal::Version))], None);
            }
            if self.banned.contains(&key) {
                return (vec![(Target::Peer(peer), ToPeer::Refused(Refusal::Banned))], None);
            }
            if self.room.rules.official {
                // the account is who he is; the key is no secret, every player of the room gets it
                let Some(account) = account_id.clone().filter(|s| !s.is_empty()) else {
                    return (vec![(Target::Peer(peer), ToPeer::Refused(Refusal::AccountRequired))], None);
                };
                if let Some(m) = self.room.member_mut(&key)
                    && m.account_id.as_ref() != Some(&account)
                {
                    if m.online {
                        return (vec![(Target::Peer(peer), ToPeer::Refused(Refusal::AccountRequired))], None);
                    }
                    // another account on the same computer: the first gets its place by account
                    m.key = format!("{key}~{}", m.account_id.as_deref().unwrap_or_default());
                }
            }
            // Re-attach by official account_id if the player logged in from another device/browser
            // with a different local key, preserving their club & coach automatically!
            if self.room.member(&key).is_none()
                && let Some(aid) = account_id.as_deref().filter(|s| !s.is_empty())
                && let Some(m) = self.room.members.iter_mut().find(|m| m.account_id.as_deref() == Some(aid))
            {
                let old_key = std::mem::replace(&mut m.key, key.clone());
                self.peers.retain(|_, k| *k != old_key);
            }
            let existing = self.room.member(&key).is_some();
            if !existing {
                if self.room.rules.official && account_id.as_deref().is_none_or(|s| s.is_empty()) {
                    return (vec![(Target::Peer(peer), ToPeer::Refused(Refusal::AccountRequired))], None);
                }
                if self.room.phase.is_finished() {
                    return (vec![(Target::Peer(peer), ToPeer::Refused(Refusal::RoomFinished))], None);
                }
                if !self.room.phase.is_lobby() && !can_join_mid_season(world, &self.room.rules) {
                    return (vec![(Target::Peer(peer), ToPeer::Refused(Refusal::ClosedMidSeason))], None);
                }
                if self.room.members.len() >= MAX_COACHES * 2 {
                    return (vec![(Target::Peer(peer), ToPeer::Refused(Refusal::Full))], None);
                }
            }
            let name: String = name.chars().filter(|c| !c.is_control()).take(24).collect();
            match self.room.member_mut(&key) {
                Some(m) => {
                    m.online = true;
                    m.name = name;
                    if account_id.is_some() {
                        m.account_id = account_id;
                    }
                }
                None => {
                    self.room.members.push(Member {
                        key: key.clone(),
                        name,
                        role: Role::Player,
                        coach: None,
                        online: true,
                        ready: false,
                        afk_streak: 0,
                        auto_sub: AutoSubPlan::default(),
                        account_id,
                    });
                }
            }
            self.peers.insert(peer, key);
            out.extend(self.flush(world));
            if copy.as_ref().is_some_and(|(id, digest)| *id == self.career_id && *digest == self.snapshot.digest()) {
                out.push((Target::Peer(peer), ToPeer::Same { version: self.version, room: self.room.clone() }));
            } else {
                let (bytes, config) = save(world);
                out.push((Target::Peer(peer), ToPeer::World { career_id: self.career_id.clone(), version: self.version, save: bytes, config, room: self.room.clone() }));
            }
            out.push(self.room_out());
            return (out, None);
        }
        let Some(key) = self.peers.get(&peer).cloned() else {
            // a message before the hello: nobody we know
            return (out, None);
        };
        match message {
            ToHost::Hello { .. } => unreachable!("handled above"),
            ToHost::Changes { seq, changes } => {
                out.extend(self.flush(world));
                match self.take_changes(world, &changes) {
                    Ok(()) => {
                        out.extend(self.flush(world));
                        out.push((Target::Peer(peer), ToPeer::Accepted { seq }));
                    }
                    Err(_) => {
                        let restore = self.snapshot.restore(world, &changes);
                        out.push((Target::Peer(peer), ToPeer::Conflict { seq, restore }));
                    }
                }
                (out, None)
            }
            ToHost::TakeClub { club, coach_name, nationality, custom_club } => {
                let has_club = self.room.member(&key).is_some_and(|m| m.coach.is_some());
                let coaches = self.room.coach_count();
                let phase_ok = self.room.phase.is_lobby() || (self.room.phase.is_planning() && can_join_mid_season(world, &self.room.rules));
                if has_club || coaches >= self.room.rules.coach_cap() || !phase_ok {
                    return (out, None);
                }
                let pool = eligible_clubs(world, &self.room.rules);
                let chosen = match (self.room.rules.selection, club) {
                    (ClubSelectionMode::RandomDraw, _) | (_, None) => {
                        self.draw_counter = self.draw_counter.wrapping_add(1);
                        let seed = self.snapshot.digest() ^ self.draw_counter.wrapping_mul(0x517cc1b727220a95);
                        draw_eligible_club(world, &self.room.rules, seed)
                    }
                    (_, Some(cid)) => pool.contains(&cid).then_some(cid),
                };
                let Some(club) = chosen else { return (out, None) };
                let custom_club = match self.room.rules.selection {
                    ClubSelectionMode::CreateOwnClub { .. } => custom_club.map(|s| s.sanitized()),
                    _ => None,
                };
                (out, Some(HostEvent::TakeClub { key, club, coach_name, nationality, custom_club }))
            }
            ToHost::Ready(ready) => {
                if let Some(m) = self.room.member_mut(&key) {
                    m.ready = ready;
                    if ready {
                        m.afk_streak = 0;
                    }
                }
                out.push(self.room_out());
                (out, None)
            }
            ToHost::SetAutoSub(plan) => {
                if let Some(m) = self.room.member_mut(&key) {
                    m.auto_sub = plan;
                }
                out.push(self.room_out());
                (out, None)
            }
            ToHost::Chat(text) => {
                let text: String = text.chars().filter(|c| !c.is_control()).take(300).collect();
                let from = self.room.member(&key).map(|m| m.name.clone()).unwrap_or_default();
                if text.trim().is_empty() {
                    return (out, None);
                }
                out.push((Target::All, ToPeer::Chat { from: from.clone(), text: text.clone() }));
                (out, Some(HostEvent::Chat { from, text }))
            }
            ToHost::Round(action) => (out, Some(HostEvent::Round { key, action })),
            ToHost::Offer(mut offer) => {
                offer.from = key.clone();
                offer.from_name = self.room.member(&key).map(|m| m.name.clone()).unwrap_or_default();
                if let Err(reason) = validate_offer_fee(world, &self.room.rules, offer.buyer, offer.player, offer.fee) {
                    return (vec![(Target::Peer(peer), ToPeer::OfferRejected { id: offer.id, reason })], None);
                }
                self.route_offer(world, offer)
            }
            ToHost::OfferAnswer { offer, accepted } => self.route_answer(offer, accepted),
            ToHost::CounterOffer { offer, new_fee } => {
                if let Err(reason) = validate_offer_fee(world, &self.room.rules, offer.buyer, offer.player, new_fee) {
                    return (vec![(Target::Peer(peer), ToPeer::OfferRejected { id: offer.id, reason })], None);
                }
                self.route_counter(offer, new_fee)
            }
        }
    }

    /// The host's own offer for a player of a human of the room.
    pub fn offer(&mut self, world: &World, mut offer: Offer) -> (Vec<Out>, Option<HostEvent>) {
        offer.from = self.key.clone();
        offer.from_name = self.room.member(&self.key).map(|m| m.name.clone()).unwrap_or_default();
        if let Err(reason) = validate_offer_fee(world, &self.room.rules, offer.buyer, offer.player, offer.fee) {
            return (Vec::new(), Some(HostEvent::OfferRejected { id: offer.id, reason }));
        }
        self.route_offer(world, offer)
    }

    /// The host's answer to an offer he got.
    pub fn answer(&mut self, offer: Offer, accepted: bool) -> (Vec<Out>, Option<HostEvent>) {
        self.route_answer(offer, accepted)
    }

    /// The host's counter-offer to an offer he got.
    pub fn counter_offer(&mut self, world: &World, offer: Offer, new_fee: i32) -> (Vec<Out>, Option<HostEvent>) {
        if let Err(reason) = validate_offer_fee(world, &self.room.rules, offer.buyer, offer.player, new_fee) {
            return (Vec::new(), Some(HostEvent::OfferRejected { id: offer.id, reason }));
        }
        self.route_counter(offer, new_fee)
    }

    /// An offer to the coach of the player's club; refused at once when he is away (except in
    /// Daily League where offers stay pending for async response).
    fn route_offer(&mut self, world: &World, offer: Offer) -> (Vec<Out>, Option<HostEvent>) {
        let club = world.players.get(offer.player.index()).and_then(|p| p.club);
        let owner = self
            .room
            .members
            .iter()
            .find(|m| m.coach.and_then(|c| world.coaches.get(c.index())).and_then(|c| c.club_id).is_some_and(|c| Some(c) == club))
            .map(|m| m.key.clone());
        match owner {
            Some(owner) if owner == self.key => (Vec::new(), Some(HostEvent::Offer(offer))),
            Some(owner) if let Some(peer) = self.peer_of(&owner) => (vec![(Target::Peer(peer), ToPeer::Offer(offer))], None),
            _ => self.route_answer(offer, false),
        }
    }

    fn route_answer(&mut self, offer: Offer, accepted: bool) -> (Vec<Out>, Option<HostEvent>) {
        if offer.from == self.key {
            return (Vec::new(), Some(HostEvent::OfferAnswer { offer, accepted }));
        }
        match self.peer_of(&offer.from) {
            Some(peer) => (vec![(Target::Peer(peer), ToPeer::OfferAnswer { offer, accepted })], None),
            None => (Vec::new(), None),
        }
    }

    fn route_counter(&mut self, offer: Offer, new_fee: i32) -> (Vec<Out>, Option<HostEvent>) {
        if offer.from == self.key {
            return (Vec::new(), Some(HostEvent::CounterOffer { offer, new_fee }));
        }
        match self.peer_of(&offer.from) {
            Some(peer) => (vec![(Target::Peer(peer), ToPeer::CounterOffer { offer, new_fee })], None),
            None => (Vec::new(), None),
        }
    }

    /// A player's change set, if it still fits; the world gets it.
    fn take_changes(&mut self, world: &mut World, changes: &Changes) -> Result<(), Conflict> {
        if self.room.phase == Phase::Round || self.room.phase.is_finished() {
            return Err(Conflict::Malformed("phase locked".into()));
        }
        self.snapshot.check(changes)?;
        let before = world.clone();
        if let Err(e) = sync::apply(world, changes) {
            *world = before;
            return Err(e);
        }
        Ok(())
    }

    /// The player took his club: his coach.
    pub fn assign(&mut self, world: &World, key: &str, coach: CoachId) -> Vec<Out> {
        if let Some(m) = self.room.member_mut(key) {
            m.coach = Some(coach);
            m.afk_streak = 0;
        }
        let mut out: Vec<Out> = self.flush(world).into_iter().collect();
        out.push(self.room_out());
        out
    }

    /// A peer's connection closed.
    pub fn left(&mut self, peer: PeerId) -> Vec<Out> {
        let Some(key) = self.peers.remove(&peer) else { return Vec::new() };
        // the same player may be connected again already
        let keeps_ready = self.room.rules.is_scheduled_daily();
        if !self.peers.values().any(|k| *k == key)
            && let Some(m) = self.room.member_mut(&key)
        {
            m.online = false;
            // with fixed hours he sets his team, closes the game and the round is played later
            m.ready &= keeps_ready;
        }
        vec![self.room_out()]
    }

    pub fn set_ready(&mut self, ready: bool) -> Vec<Out> {
        let key = self.key.clone();
        if let Some(m) = self.room.member_mut(&key) {
            m.ready = ready;
            if ready {
                m.afk_streak = 0;
            }
        }
        vec![self.room_out()]
    }

    pub fn set_auto_sub(&mut self, plan: AutoSubPlan) -> Vec<Out> {
        let key = self.key.clone();
        if let Some(m) = self.room.member_mut(&key) {
            m.auto_sub = plan;
        }
        vec![self.room_out()]
    }

    /// The room moves on: a new phase, and after the days everyone has to be ready again.
    pub fn set_phase(&mut self, phase: Phase) -> Vec<Out> {
        if phase.is_planning() {
            for m in &mut self.room.members {
                m.ready = false;
            }
        }
        self.room.phase = phase;
        vec![self.room_out()]
    }

    pub fn set_role(&mut self, key: &str, role: Role) -> Vec<Out> {
        if key != self.key
            && let Some(m) = self.room.member_mut(key)
        {
            m.role = role;
        }
        vec![self.room_out()]
    }

    /// Takes a player out of the room; with `ban`, he cannot come back while the room is open.
    /// His club goes on with the AI picking the line-ups, as for a player away.
    pub fn kick(&mut self, key: &str, ban: bool) -> Vec<Out> {
        if key == self.key {
            return Vec::new();
        }
        if ban && !self.banned.iter().any(|k| k == key) {
            self.banned.push(key.to_owned());
        }
        self.peers.retain(|_, k| k != key);
        if let Some(m) = self.room.member_mut(key) {
            m.online = false;
            m.ready = false;
        }
        vec![self.room_out()]
    }

    pub fn chat(&self, text: &str) -> Vec<Out> {
        let from = self.room.member(&self.key).map(|m| m.name.clone()).unwrap_or_default();
        vec![(Target::All, ToPeer::Chat { from, text: text.chars().take(300).collect() })]
    }

    /// Makes the snapshot again from the world (after the career was opened again).
    pub fn reset(&mut self, world: &World) {
        self.snapshot = Snapshot::of(world);
    }
}

/// What the player's app has to do after a host's message.
#[derive(Clone, Debug, PartialEq)]
pub enum PeerEvent {
    /// The career, to open from the save file's bytes, then [`Player::start`].
    World { save: Vec<u8>, config: String },
    /// The copy he has is the room's: open it, then [`Player::start`].
    Same,
    /// His change set clashed with another player's and was undone.
    Conflict,
    Refused(Refusal),
    Chat { from: String, text: String },
    Round(crate::protocol::RoundFrame),
    Offer(Offer),
    OfferAnswer { offer: Offer, accepted: bool },
    OfferRejected { id: u32, reason: OfferRejectReason },
    CounterOffer { offer: Offer, new_fee: i32 },
    Evicted { reason: String },
    /// The world went out of step (a message lost on a reconnection): ask for it again.
    Lost,
}

pub struct Player {
    pub key: PlayerKey,
    pub name: String,
    pub account_id: Option<String>,
    pub room: Option<RoomState>,
    pub career_id: Option<String>,
    snapshot: Option<Snapshot>,
    pub version: u64,
    next_seq: u32,
    in_flight: Option<(u32, Changes)>,
}

impl Player {
    pub fn new(key: PlayerKey, name: String) -> Self {
        Player { key, name, account_id: None, room: None, career_id: None, snapshot: None, version: 0, next_seq: 1, in_flight: None }
    }

    pub fn with_account(mut self, account_id: Option<String>) -> Self {
        self.account_id = account_id;
        self
    }

    /// The first message; `copy` is the career he has and its digest.
    pub fn hello(&self, app_version: &str, copy: Option<(String, u64)>) -> ToHost {
        ToHost::Hello {
            key: self.key.clone(),
            name: self.name.clone(),
            protocol: PROTOCOL,
            app_version: app_version.to_owned(),
            copy,
            account_id: self.account_id.clone(),
        }
    }

    /// The career is open: from here the player's world follows the host's.
    pub fn start(&mut self, world: &World) {
        self.snapshot = Some(Snapshot::of(world));
        self.in_flight = None;
    }

    pub fn started(&self) -> bool {
        self.snapshot.is_some()
    }

    pub fn digest(&self) -> Option<u64> {
        self.snapshot.as_ref().map(Snapshot::digest)
    }

    pub fn me(&self) -> Option<&Member> {
        self.room.as_ref()?.member(&self.key)
    }

    pub fn receive(&mut self, world: Option<&mut World>, message: ToPeer) -> Option<PeerEvent> {
        match message {
            ToPeer::Refused(r) => Some(PeerEvent::Refused(r)),
            ToPeer::World { career_id, version, save, config, room } => {
                self.career_id = Some(career_id);
                self.version = version;
                self.room = Some(room);
                self.snapshot = None;
                Some(PeerEvent::World { save, config })
            }
            ToPeer::Same { version, room } => {
                self.version = version;
                self.room = Some(room);
                Some(PeerEvent::Same)
            }
            ToPeer::Changes { version, changes } => {
                let (Some(world), Some(snapshot)) = (world, self.snapshot.as_mut()) else { return None };
                if version != self.version + 1 {
                    return Some(PeerEvent::Lost);
                }
                let pending = snapshot.diff(world, None);
                if sync::rebase(world, &changes, &pending, self.in_flight.as_ref().map(|(_, c)| c)).is_err() || snapshot.commit(&changes).is_err() {
                    return Some(PeerEvent::Lost);
                }
                self.version = version;
                None
            }
            ToPeer::Accepted { seq } => {
                if self.in_flight.as_ref().is_some_and(|(s, _)| *s == seq) {
                    self.in_flight = None;
                }
                None
            }
            ToPeer::Conflict { seq, restore } => {
                if self.in_flight.as_ref().is_some_and(|(s, _)| *s == seq) {
                    self.in_flight = None;
                }
                let world = world?;
                if sync::apply(world, &restore).is_err() {
                    return Some(PeerEvent::Lost);
                }
                Some(PeerEvent::Conflict)
            }
            ToPeer::Room(room) => {
                self.room = Some(room);
                None
            }
            ToPeer::Chat { from, text } => Some(PeerEvent::Chat { from, text }),
            ToPeer::Round(frame) => Some(PeerEvent::Round(frame)),
            ToPeer::Offer(offer) => Some(PeerEvent::Offer(offer)),
            ToPeer::OfferAnswer { offer, accepted } => Some(PeerEvent::OfferAnswer { offer, accepted }),
            ToPeer::OfferRejected { id, reason } => Some(PeerEvent::OfferRejected { id, reason }),
            ToPeer::CounterOffer { offer, new_fee } => Some(PeerEvent::CounterOffer { offer, new_fee }),
            ToPeer::Evicted { reason } => Some(PeerEvent::Evicted { reason }),
        }
    }

    /// A minute of the live round: the host's changes, taken as they are (the player changes
    /// nothing during the round but his substitutions, which the host plays too).
    pub fn apply_round(&mut self, world: &mut World, frame: &crate::protocol::RoundFrame) -> Result<(), Conflict> {
        let lost = || Conflict::Malformed("out of step".into());
        let snapshot = self.snapshot.as_mut().ok_or_else(lost)?;
        if frame.changes.is_empty() {
            return if frame.version == self.version { Ok(()) } else { Err(lost()) };
        }
        if frame.version != self.version + 1 {
            return Err(lost());
        }
        sync::apply(world, &frame.changes)?;
        snapshot.commit(&frame.changes)?;
        self.version = frame.version;
        Ok(())
    }

    /// What the player changed and has not sent, when nothing is waiting for the host's answer.
    pub fn outgoing(&mut self, world: &World) -> Option<ToHost> {
        if self.in_flight.is_some() {
            return None;
        }
        let snapshot = self.snapshot.as_ref()?;
        let changes = snapshot.diff(world, None);
        if changes.is_empty() {
            return None;
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.in_flight = Some((seq, changes.clone()));
        Some(ToHost::Changes { seq, changes })
    }

    /// Whether a change set is waiting for the host's answer.
    pub fn waiting(&self) -> bool {
        self.in_flight.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use neofoot_model::saved::{Club, Transfer};

    fn world() -> World {
        let mut w = World::default();
        for (i, name) in ["Vila Serena", "Porto Alto", "Rio Claro do Sul"].into_iter().enumerate() {
            w.clubs.push(Club { id: (i + 1) as i32, name: name.into(), cash: 1_000, country: 29, division: 1, ..Default::default() });
            w.game.clubs.push(ClubId(i as u32));
        }
        w
    }

    /// Delivers the host's messages to the players (peer 1 is `a`, 2 is `b`).
    fn deliver(out: Vec<Out>, players: &mut [(&mut Player, &mut World, PeerId)]) -> Vec<PeerEvent> {
        let mut events = Vec::new();
        for (target, message) in out {
            for (player, world, peer) in players.iter_mut() {
                if target == Target::All || target == Target::Peer(*peer) {
                    events.extend(player.receive(Some(world), message.clone()));
                }
            }
        }
        events
    }

    fn join(host: &mut Host, host_world: &mut World, player: &mut Player, peer: PeerId) -> World {
        let (out, _) = host.receive(host_world, peer, player.hello("1.0", None), |w| (crate::sync::encode(w), String::new()));
        let save = out.iter().find_map(|(_, m)| if let ToPeer::World { save, .. } = m { Some(save.clone()) } else { None }).expect("the career");
        let mut world: World = crate::sync::decode(&save).unwrap();
        for (_, m) in out {
            player.receive(Some(&mut world), m);
        }
        player.start(&world);
        world
    }

    #[test]
    fn an_offer_goes_to_the_club_s_coach_and_the_answer_back_to_the_buyer() {
        use neofoot_model::ids::{ClubId, PlayerId};
        use neofoot_model::saved::{Coach, Player as Footballer};
        let mut hw = world();
        hw.coaches.push(Coach { name: "Técnico A".into(), club_id: Some(ClubId(0)), ..Default::default() });
        hw.coaches.push(Coach { name: "Técnico B".into(), club_id: Some(ClubId(1)), ..Default::default() });
        hw.players.push(Footballer { name: "Zé Ninguém".into(), club: Some(ClubId(1)), ..Default::default() });
        let mut host = Host::new(&hw, "c1".into(), "Sala".into(), "h".into(), "Anfitrião".into(), None, "1.0".into());
        let mut a = Player::new("a".into(), "Ana".into());
        let mut b = Player::new("b".into(), "Bia".into());
        join(&mut host, &mut hw, &mut a, 1);
        join(&mut host, &mut hw, &mut b, 2);
        host.assign(&hw, "a", CoachId(0));
        host.assign(&hw, "b", CoachId(1));

        let offer = Offer { id: 7, from: "forged".into(), from_name: String::new(), player: PlayerId(0), buyer: ClubId(0), fee: 500, expires_at_unix: None, counter_of: None };
        let (out, event) = host.receive(&mut hw, 1, ToHost::Offer(offer), |_| unreachable!());
        assert!(event.is_none());
        let [(Target::Peer(2), ToPeer::Offer(got))] = &out[..] else { panic!("to Bia: {out:?}") };
        assert_eq!((got.from.as_str(), got.from_name.as_str(), got.fee), ("a", "Ana", 500));

        let (out, _) = host.receive(&mut hw, 2, ToHost::OfferAnswer { offer: got.clone(), accepted: true }, |_| unreachable!());
        assert!(matches!(&out[..], [(Target::Peer(1), ToPeer::OfferAnswer { accepted: true, .. })]));

        // with Bia away, the offer is turned down at once
        host.left(2);
        let offer = Offer { id: 8, from: String::new(), from_name: String::new(), player: PlayerId(0), buyer: ClubId(0), fee: 500, expires_at_unix: None, counter_of: None };
        let (out, _) = host.receive(&mut hw, 1, ToHost::Offer(offer), |_| unreachable!());
        assert!(matches!(&out[..], [(Target::Peer(1), ToPeer::OfferAnswer { accepted: false, .. })]));
    }

    #[test]
    fn two_players_and_the_host_end_with_the_same_world() {
        let mut hw = world();
        let mut host = Host::new(&hw, "c1".into(), "Sala".into(), "h".into(), "Anfitrião".into(), None, "1.0".into());
        let mut a = Player::new("a".into(), "Ana".into());
        let mut b = Player::new("b".into(), "Bia".into());
        let mut aw = join(&mut host, &mut hw, &mut a, 1);
        let mut bw = join(&mut host, &mut hw, &mut b, 2);
        assert_eq!(host.room.members.len(), 3);

        // each changes his club, the host plays a day, and both send at once
        aw.clubs[0].cash = 10;
        aw.game.transfers.push(Transfer { day: 1, ..Default::default() });
        bw.clubs[1].cash = 20;
        bw.game.transfers.push(Transfer { day: 2, ..Default::default() });
        hw.clubs[2].cash = 30;
        let from_a = a.outgoing(&aw).unwrap();
        let from_b = b.outgoing(&bw).unwrap();
        let (out, _) = host.receive(&mut hw, 1, from_a, |_| unreachable!());
        deliver(out, &mut [(&mut a, &mut aw, 1), (&mut b, &mut bw, 2)]);
        let (out, _) = host.receive(&mut hw, 2, from_b, |_| unreachable!());
        deliver(out, &mut [(&mut a, &mut aw, 1), (&mut b, &mut bw, 2)]);

        assert!(!a.waiting() && !b.waiting());
        assert_eq!(aw, hw);
        assert_eq!(bw, hw);
        assert_eq!(hw.game.transfers.iter().map(|t| t.day).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(a.digest(), Some(host.digest()));
    }

    #[test]
    fn the_second_of_two_changes_to_the_same_club_is_undone() {
        let mut hw = world();
        let mut host = Host::new(&hw, "c1".into(), "Sala".into(), "h".into(), "Anfitrião".into(), None, "1.0".into());
        let mut a = Player::new("a".into(), "Ana".into());
        let mut b = Player::new("b".into(), "Bia".into());
        let mut aw = join(&mut host, &mut hw, &mut a, 1);
        let mut bw = join(&mut host, &mut hw, &mut b, 2);
        aw.clubs[2].cash = 10;
        bw.clubs[2].cash = 20;
        let from_a = a.outgoing(&aw).unwrap();
        let from_b = b.outgoing(&bw).unwrap();
        let (out, _) = host.receive(&mut hw, 1, from_a, |_| unreachable!());
        deliver(out, &mut [(&mut a, &mut aw, 1), (&mut b, &mut bw, 2)]);
        let (out, _) = host.receive(&mut hw, 2, from_b, |_| unreachable!());
        let events = deliver(out, &mut [(&mut a, &mut aw, 1), (&mut b, &mut bw, 2)]);
        assert_eq!(events, [PeerEvent::Conflict]);
        assert_eq!(hw.clubs[2].cash, 10);
        assert_eq!(bw, hw);
        assert_eq!(aw, hw);
        assert!(b.outgoing(&bw).is_none());
    }

    #[test]
    fn a_player_with_the_same_copy_does_not_download_it_again() {
        let mut hw = world();
        let mut host = Host::new(&hw, "c1".into(), "Sala".into(), "h".into(), "Anfitrião".into(), None, "1.0".into());
        let a = Player::new("a".into(), "Ana".into());
        let digest = Snapshot::of(&hw).digest();
        let (out, _) = host.receive(&mut hw, 1, a.hello("1.0", Some(("c1".into(), digest))), |_| unreachable!());
        assert!(out.iter().any(|(_, m)| matches!(m, ToPeer::Same { .. })));
    }

    #[test]
    fn another_version_of_the_game_is_refused() {
        let mut hw = world();
        let mut host = Host::new(&hw, "c1".into(), "Sala".into(), "h".into(), "Anfitrião".into(), None, "1.0".into());
        let a = Player::new("a".into(), "Ana".into());
        let (out, _) = host.receive(&mut hw, 1, a.hello("0.9", None), |_| unreachable!());
        assert_eq!(out, [(Target::Peer(1), ToPeer::Refused(Refusal::Version))]);
    }

    #[test]
    fn the_room_waits_only_for_the_coaches_online() {
        let mut hw = world();
        let mut host = Host::new(&hw, "c1".into(), "Sala".into(), "h".into(), "Anfitrião".into(), Some(CoachId(0)), "1.0".into());
        let mut a = Player::new("a".into(), "Ana".into());
        let _aw = join(&mut host, &mut hw, &mut a, 1);
        host.assign(&hw, "a", CoachId(1));
        host.set_ready(true);
        assert!(!host.room.all_ready());
        host.left(1);
        assert!(host.room.all_ready());
    }

    #[test]
    fn a_league_with_fixed_hours_keeps_the_team_of_who_left_and_waits_for_the_hour() {
        let mut hw = world();
        let rules = RoomRules::official_daily(29, 1, "2027-W01-BRA".into());
        let mut host = Host::new_dedicated(&hw, "c1".into(), "Liga".into(), "1.0".into(), rules, Phase::Planning { deadline_unix: None });
        let mut a = Player::new("a".into(), "Ana".into()).with_account(Some("discord:1".into()));
        let _aw = join(&mut host, &mut hw, &mut a, 2);
        host.assign(&hw, "a", CoachId(0));
        assert!(!host.room.plays_on_time(), "nobody set a team");

        host.receive(&mut hw, 2, ToHost::Ready(true), |_| unreachable!());
        assert!(host.room.all_ready() && !host.room.advances_when_ready());
        host.left(2);
        let ana = host.room.member("a").unwrap();
        assert!(!ana.online && ana.ready);
        assert!(host.room.plays_on_time());
        assert_eq!(host.room.ready_count(), 1);
    }

    #[test]
    fn official_room_requires_account_and_evicts_afk_coach() {
        use neofoot_model::saved::Coach;
        let mut hw = world();
        hw.clubs[1].human = true;
        hw.coaches.push(Coach { name: "Bia".into(), human: true, club_id: Some(ClubId(1)), ..Default::default() });
        hw.game.human_coaches.push(CoachId(0));
        hw.game.human_clubs.push(ClubId(1));

        let rules = RoomRules::official_lightning(29, 1, "2027-W01-BRA".into());
        let mut host = Host::new_with_rules(&hw, "c1".into(), "Liga Oficial".into(), "server".into(), "Servidor".into(), None, "1.0".into(), rules);
        assert!(host.room.phase.is_lobby());

        // Guest without account is refused
        let guest = Player::new("g".into(), "Guest".into());
        let (out, _) = host.receive(&mut hw, 1, guest.hello("1.0", None), |_| unreachable!());
        assert_eq!(out, [(Target::Peer(1), ToPeer::Refused(Refusal::AccountRequired))]);

        // Authenticated player joins in lobby
        let mut p = Player::new("p1".into(), "Bia".into()).with_account(Some("discord:123".into()));
        let _pw = join(&mut host, &mut hw, &mut p, 2);
        host.assign(&hw, "p1", CoachId(0));
        host.start_room(None);
        assert!(host.room.phase.is_planning());

        // 3 consecutive AFK rounds evict Bia and return Club 1 to AI
        for round in 1..=3 {
            let (evicted, _) = host.record_round_readiness(&mut hw);
            if round < 3 {
                assert!(evicted.is_empty());
                assert!(hw.club(ClubId(1)).human);
            } else {
                assert_eq!(evicted.len(), 1);
                assert_eq!(evicted[0].0, "p1");
                assert!(!hw.club(ClubId(1)).human);
                assert!(host.room.member("p1").unwrap().coach.is_none());
            }
        }
    }
}
