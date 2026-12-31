//! The online mode in the app (`docs/online.md`): the room's connection and session beside the
//! career on screen. The host's world is the truth and only the host plays the days; a player's
//! world follows it, and what he changes on his screens goes to the host as change sets.

pub mod identity;
pub mod net;

use std::collections::BTreeMap;

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::{ClubId, CoachId, MatchId, PlayerId};
use neofoot_model::world::World;
use neofoot_online::protocol::{Phase, PlayerKey, Refusal, Role, RoomState, RoundFrame, RoundMove, ToHost, ToPeer};
use neofoot_online::rules::{AutoSubPlan, ClubSelectionMode, CustomClubSpec, OfferRejectReason, RoomFormat, RoomRules, apply_custom_club, season_limit_reached};
use neofoot_online::session::{Host, HostEvent, Out, PeerEvent, Player, Target};
use neofoot_online::sync::Arena;
use neofoot_online::wire::Assembler;
use neofoot_persistence::native::{OnlineMeta, OnlineMember};
use eframe::egui;

use neofoot_simulation::human::round::LiveRound;

use crate::career::Career;
use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use net::{Connection, NetEvent};

/// Seconds a player's substitutions window holds the live round for everyone.
pub const PAUSE_SECONDS: f64 = 30.0;
/// Pauses a player may ask for in a match.
pub const PAUSES_PER_MATCH: u32 = 3;
/// Seconds after the player's last click before his world is compared with the room's.
const SETTLE: f64 = 0.4;

pub enum Side {
    Host(Box<Host>),
    Player(Box<Player>),
}

/// A chat line: who wrote it (empty for the room's own notes) and the text.
#[derive(Clone)]
pub struct ChatLine {
    pub from: String,
    pub text: String,
}

/// A window of the live round open for a player, which holds the round.
#[derive(Clone)]
pub struct Hold {
    pub key: PlayerKey,
    pub game_match: MatchId,
    pub half_time: bool,
    /// When it stops holding (the app's clock, seconds).
    pub until: f64,
    /// The minute it opened at and whether the player changed anything: out of time without
    /// a change, the AI makes the club's (`stand_in`).
    pub at: (i32, i32),
    pub moved: bool,
}

pub struct Online {
    pub conn: Connection,
    pub side: Side,
    pub code: String,
    pub title: String,
    pub listed: bool,
    pub assembler: Assembler,
    pub chat: Vec<ChatLine>,
    pub chat_input: String,
    /// Chat lines arrived while the panel was closed.
    pub unread: usize,
    pub panel_open: bool,
    /// The room is closed for this player, and why (a text for the screen).
    pub closed: Option<String>,
    /// He asked to leave the room (the host: to close it); the career screen closes.
    pub leave: bool,
    /// The host left and nobody took the room over yet.
    pub host_away: bool,
    /// The app's clock when the player last clicked or typed, until his world is looked at.
    touched: Option<f64>,
    /// Host: what the day's live round sends each minute, worked out when it starts.
    round_scope: Vec<(Arena, u32)>,
    /// Host: a player's window that holds the round.
    pub hold: Option<Hold>,
    /// Host: the pauses each player asked for, by match.
    pauses: BTreeMap<(PlayerKey, MatchId), u32>,
    /// Host: the room was simulating at the last frame and has advanced at least a day.
    advanced: bool,
    /// Player: the last minute of the round from the host.
    pub frame: Option<RoundFrame>,
    /// Player: the substitutions window of the hold already opened.
    pub hold_opened: Option<(MatchId, bool)>,
    /// The phase at the last frame, to notice when the days stop.
    last_phase: Option<Phase>,
    /// Host: when the players last heard the day being simulated.
    progress_at: f64,
    /// Host: the room's settings last told to the relay.
    told: Option<(String, bool, usize, Vec<String>)>,
    /// Player: the ready he asked for, sent once his last changes are in.
    want_ready: Option<bool>,
    /// Host: go on without waiting for everyone, once.
    pub force: bool,
    /// Offers of other humans for his players, waiting for his answer.
    pub offers: Vec<neofoot_online::protocol::Offer>,
    /// Counter-offers received back for players this coach tried to buy: `(original_offer, new_fee)`.
    pub counter_offers: Vec<(neofoot_online::protocol::Offer, i32)>,
    next_offer: u32,
    /// What the connection was opened with, to open it again.
    pub password: String,
    pub identity: identity::Identity,
    /// Last keepalive ping sent to the relay (`clock()` seconds).
    last_ping_at: f64,
    /// Automatic silent reconnect schedule for transient network/edge drops.
    pub reconnect_at: Option<f64>,
    reconnect_attempts: u8,
}

/// What the screens hear from the room.
pub enum Happening {
    /// A player's career arrived (or the copy he has is the room's).
    Career(Box<Career>),
    Closed(String),
}

impl Online {
    pub fn hosting(conn: Connection, host: Host, code: String, title: String, listed: bool) -> Self {
        Online::new(conn, Side::Host(Box::new(host)), code, title, listed)
    }

    pub fn joining(conn: Connection, player: Player, code: String) -> Self {
        Online::new(conn, Side::Player(Box::new(player)), code, String::new(), false)
    }

    fn new(conn: Connection, side: Side, code: String, title: String, listed: bool) -> Self {
        Online {
            conn,
            side,
            code,
            title,
            listed,
            assembler: Assembler::default(),
            chat: Vec::new(),
            chat_input: String::new(),
            unread: 0,
            panel_open: true,
            closed: None,
            host_away: false,
            touched: None,
            round_scope: Vec::new(),
            hold: None,
            pauses: BTreeMap::new(),
            advanced: false,
            frame: None,
            hold_opened: None,
            last_phase: None,
            progress_at: 0.0,
            told: None,
            want_ready: None,
            force: false,
            leave: false,
            offers: Vec::new(),
            counter_offers: Vec::new(),
            next_offer: 0,
            password: String::new(),
            identity: identity::Identity::load(),
            last_ping_at: clock(),
            reconnect_at: None,
            reconnect_attempts: 0,
        }
    }

    /// The connection again, after it dropped. A player says hello again when the relay lets
    /// him in, and gets the world he missed.
    pub fn reconnect(&mut self, ctx: &egui::Context) {
        let host = self.is_host();
        match Connection::open(ctx, &self.code, &self.identity.key, &self.identity.name, &self.password, host) {
            Ok(conn) => {
                self.conn = conn;
                self.closed = None;
                self.reconnect_at = None;
                self.last_ping_at = clock();
                self.assembler = Assembler::default();
                self.told = None;
            }
            Err(e) => self.closed = Some(e),
        }
    }

    pub fn is_reconnecting(&self) -> bool {
        self.reconnect_at.is_some()
    }

    pub fn is_host(&self) -> bool {
        matches!(self.side, Side::Host(_))
    }

    pub fn room(&self) -> Option<&RoomState> {
        match &self.side {
            Side::Host(h) => Some(&h.room),
            Side::Player(p) => p.room.as_ref(),
        }
    }

    pub fn my_key(&self) -> &str {
        match &self.side {
            Side::Host(h) => &h.key,
            Side::Player(p) => &p.key,
        }
    }

    pub fn me(&self) -> Option<&neofoot_online::protocol::Member> {
        let key = self.my_key().to_owned();
        self.room()?.member(&key)
    }

    pub fn my_role(&self) -> Role {
        self.me().map_or(Role::Player, |m| m.role)
    }

    pub fn ready(&self) -> bool {
        self.me().is_some_and(|m| m.ready)
    }

    pub fn phase(&self) -> Phase {
        self.room().map_or(Phase::Planning { deadline_unix: None }, |r| r.phase.clone())
    }

    pub fn rules(&self) -> RoomRules {
        self.room().map(|r| r.rules.clone()).unwrap_or_default()
    }

    fn send_outs(&mut self, outs: Vec<Out>) {
        for (target, message) in outs {
            let to = match target {
                Target::All => 0,
                Target::Peer(p) => p,
            };
            self.conn.to_peer(to, &message);
            // the host hears his own room
            if let (Target::All, ToPeer::Chat { from, text }) = (target, &message) {
                self.push_chat(from.clone(), text.clone());
            }
        }
    }

    fn push_chat(&mut self, from: String, text: String) {
        self.chat.push(ChatLine { from, text });
        if self.chat.len() > 200 {
            self.chat.remove(0);
        }
        if !self.panel_open {
            self.unread += 1;
        }
    }

    /// A note of the room in the chat (someone came, the days stopped).
    pub fn note(&mut self, text: String) {
        self.push_chat(String::new(), text);
    }

    /// An offer for a player of another human of the room: it goes to his coach, who answers
    /// on his own screen.
    pub fn send_offer(&mut self, world: &World, player: PlayerId, buyer: ClubId, fee: i32) {
        self.next_offer += 1;
        let ttl = self.rules().offer_ttl_seconds;
        let expires_at_unix = (ttl > 0).then(|| unix_now() + ttl as i64);
        let offer = neofoot_online::protocol::Offer {
            id: self.next_offer,
            from: String::new(),
            from_name: String::new(),
            player,
            buyer,
            fee,
            expires_at_unix,
            counter_of: None,
        };
        match &mut self.side {
            Side::Host(h) => {
                let (outs, event) = h.offer(world, offer);
                self.send_outs(outs);
                match event {
                    Some(HostEvent::OfferAnswer { offer, accepted }) => offer_answered(world, &offer, accepted),
                    Some(HostEvent::OfferRejected { reason, .. }) => offer_rejected(reason),
                    _ => {}
                }
            }
            Side::Player(_) => self.conn.to_host(&ToHost::Offer(offer)),
        }
    }

    /// Sends a counter-offer back to the buyer with `new_fee`.
    pub fn send_counter_offer(&mut self, world: &World, index: usize, new_fee: i32) {
        if index >= self.offers.len() {
            return;
        }
        let offer = self.offers.remove(index);
        match &mut self.side {
            Side::Host(h) => {
                let (outs, event) = h.counter_offer(world, offer, new_fee);
                self.send_outs(outs);
                match event {
                    Some(HostEvent::CounterOffer { offer, new_fee }) => self.counter_offers.push((offer, new_fee)),
                    Some(HostEvent::OfferRejected { reason, .. }) => offer_rejected(reason),
                    _ => {}
                }
            }
            Side::Player(_) => self.conn.to_host(&ToHost::CounterOffer { offer, new_fee }),
        }
    }

    /// Updates pre-round automatic substitution plan for this coach.
    pub fn set_auto_sub(&mut self, plan: AutoSubPlan) {
        match &mut self.side {
            Side::Host(h) => {
                let outs = h.set_auto_sub(plan);
                self.send_outs(outs);
            }
            Side::Player(_) => self.conn.to_host(&ToHost::SetAutoSub(plan)),
        }
    }

    /// Host starts the match career from `Phase::Lobby`.
    pub fn start_room(&mut self) {
        let deadline = next_turn_deadline(&self.rules());
        if let Side::Host(h) = &mut self.side {
            let outs = h.start_room(deadline);
            self.send_outs(outs);
        }
    }

    /// Host updates room rules while still in `Phase::Lobby`.
    pub fn update_rules(&mut self, rules: RoomRules) {
        if let Side::Host(h) = &mut self.side {
            let outs = h.update_rules(rules);
            self.send_outs(outs);
        }
    }

    /// His answer to an offer for one of his players. Accepted, his game makes the sale (`l.a`
    /// with the selling coach's yes) and the sale goes to the room with his next changes; an
    /// offer that no longer fits (the player left, the buyer has no money) is turned down.
    pub fn answer_offer(&mut self, career: &mut Career, index: usize, accepted: bool) {
        if index >= self.offers.len() {
            return;
        }
        let offer = self.offers.remove(index);
        let mine = career.human_club();
        let world = &career.world;
        let fits = world.players.get(offer.player.index()).is_some_and(|p| p.club.is_some() && p.club == mine) && world.clubs.get(offer.buyer.index()).is_some_and(|c| c.cash >= offer.fee as i64);
        let accepted = accepted && fits;
        if accepted {
            let mut sim = neofoot_simulation::Sim { world: &mut career.world, runtime: &mut career.runtime, hooks: &mut career.systems, human: None };
            sim.complete_sale_between_humans(offer.player, offer.buyer, offer.fee);
            // the sale goes with the next changes, now
            self.touched = Some(f64::MIN);
        }
        match &mut self.side {
            Side::Host(h) => {
                let (outs, event) = h.answer(offer, accepted);
                self.send_outs(outs);
                if let Some(HostEvent::OfferAnswer { offer, accepted }) = event {
                    offer_answered(&career.world, &offer, accepted);
                }
            }
            Side::Player(_) => self.conn.to_host(&ToHost::OfferAnswer { offer, accepted }),
        }
    }

    pub fn set_ready(&mut self, ready: bool) {
        match &mut self.side {
            Side::Host(h) => {
                let outs = h.set_ready(ready);
                self.send_outs(outs);
            }
            Side::Player(_) => {
                // his last changes go first: the host must have his line-up when he is ready
                self.want_ready = Some(ready);
                self.touched = Some(f64::MIN);
            }
        }
    }

    /// The ready the screens show: the one asked for until the host hears it.
    pub fn shown_ready(&self) -> bool {
        self.want_ready.unwrap_or_else(|| self.ready())
    }

    pub fn send_chat(&mut self) {
        let text = std::mem::take(&mut self.chat_input);
        if text.trim().is_empty() {
            return;
        }
        match &mut self.side {
            Side::Host(h) => {
                let outs = h.chat(&text);
                self.send_outs(outs);
            }
            Side::Player(_) => self.conn.to_host(&ToHost::Chat(text)),
        }
    }

    /// The player asks for a club (`None` = random draw), optionally creating a custom club.
    pub fn take_club(&mut self, club: Option<ClubId>, coach_name: &str, nationality: i32, custom_club: Option<CustomClubSpec>) {
        if let Side::Player(_) = self.side {
            self.conn.to_host(&ToHost::TakeClub { club, coach_name: coach_name.to_owned(), nationality, custom_club });
        }
    }

    /// The host's word on a player: co-host or not, out of the room.
    pub fn set_role(&mut self, key: &str, role: Role) {
        if let Side::Host(h) = &mut self.side {
            let outs = h.set_role(key, role);
            self.send_outs(outs);
        }
    }

    pub fn kick(&mut self, key: &str, ban: bool) {
        let Side::Host(h) = &mut self.side else { return };
        let peer = h.peer_of(key);
        let outs = h.kick(key, ban);
        if let Some(peer) = peer {
            self.conn.control(serde_json::json!({"t": "kick", "peer": peer, "ban": ban}));
        }
        self.send_outs(outs);
    }

    /// A co-host takes the room over while the host is away.
    pub fn claim(&mut self) {
        self.conn.control(serde_json::json!({"t": "claim"}));
    }

    /// The meta block the career's save keeps.
    pub fn meta(&self, career_id: &str) -> OnlineMeta {
        let room = self.room();
        OnlineMeta {
            career_id: career_id.to_owned(),
            code: self.code.clone(),
            title: room.map(|r| r.name.clone()).unwrap_or_else(|| self.title.clone()),
            copy: !self.is_host(),
            members: room.map(|r| r.members.iter().map(|m| OnlineMember { key: m.key.clone(), name: m.name.clone(), coach: m.coach.map(|c| c.0) }).collect()).unwrap_or_default(),
            cohosts: room.map(|r| r.members.iter().filter(|m| m.role == Role::CoHost).map(|m| m.key.clone()).collect()).unwrap_or_default(),
            listed: self.listed,
            rules_json: room.and_then(|r| serde_json::to_string(&r.rules).ok()),
        }
    }

    /// The relay's copy of the room's settings (the public list, who may take over).
    fn tell_relay(&mut self) {
        let Side::Host(h) = &self.side else { return };
        let cohosts: Vec<String> = h.room.members.iter().filter(|m| m.role == Role::CoHost).map(|m| m.key.clone()).collect();
        let coaches = h.room.members.iter().filter(|m| m.coach.is_some()).count();
        let told = (h.room.name.clone(), self.listed, coaches, cohosts.clone());
        if self.told.as_ref() == Some(&told) {
            return;
        }
        self.conn.control(serde_json::json!({"t": "meta", "title": told.0, "listed": told.1, "coaches": told.2, "cohosts": told.3}));
        self.told = Some(told);
    }

    /// Reads the connection. `career` is the player's world once he has one; a career that
    /// arrives, or the end of the room, comes back for the screen to act on.
    pub fn poll(&mut self, mut career: Option<&mut Career>, files: &GameFiles, t: &Translator, now: f64) -> (Vec<Happening>, Vec<HostEvent>) {
        let mut happenings = Vec::new();
        let mut host_events = Vec::new();
        if self.conn.open && self.closed.is_none() && now - self.last_ping_at >= 25.0 {
            self.last_ping_at = now;
            self.conn.control(serde_json::json!({"t": "ping"}));
        }
        for event in self.conn.poll() {
            match event {
                NetEvent::Welcome { host, .. } => {
                    self.host_away = host == 0;
                    self.reconnect_at = None;
                    self.reconnect_attempts = 0;
                    self.closed = None;
                    if host != 0 && !self.is_host() {
                        self.hello(career.as_deref());
                    }
                    if self.is_host() {
                        self.told = None;
                    }
                }
                NetEvent::Host(peer) => {
                    self.host_away = peer == 0;
                    if peer == 0 {
                        self.note(t.text("online-note-host-away", None));
                    } else if peer == self.conn.peer && !self.is_host() {
                        // this player took the room over: his world is the room's now
                        if let Some(c) = career.as_deref_mut() {
                            self.become_host(c, t);
                        }
                    } else if !self.is_host() {
                        self.note(t.text("online-note-host-back", None));
                        self.hello(career.as_deref());
                    }
                }
                NetEvent::Join { .. } => {}
                NetEvent::Leave { peer } => {
                    self.assembler.forget(peer);
                    if let Side::Host(h) = &mut self.side {
                        let name = h.peer_key(peer).and_then(|k| h.room.member(k)).map(|m| m.name.clone());
                        let outs = h.left(peer);
                        self.send_outs(outs);
                        if let Some(name) = name {
                            self.note(t.text("online-note-left", Some(&args([("name", name)]))));
                        }
                    }
                }
                NetEvent::Kicked { ban } => {
                    let key = if ban { "online-closed-banned" } else { "online-closed-kicked" };
                    self.closed = Some(t.text(key, None));
                    happenings.push(Happening::Closed(t.text(key, None)));
                }
                NetEvent::Closed(why) => {
                    if self.closed.is_none() {
                        if !self.leave && self.reconnect_attempts < 6 {
                            let delay = match self.reconnect_attempts {
                                0 => 1.0,
                                1 => 2.0,
                                2 => 4.0,
                                3 => 6.0,
                                _ => 10.0,
                            };
                            self.reconnect_attempts = self.reconnect_attempts.saturating_add(1);
                            self.reconnect_at = Some(now + delay);
                        } else {
                            let text = if why.is_empty() { t.text("online-closed-connection", None) } else { t.text("online-closed-error", Some(&args([("reason", why)]))) };
                            self.closed = Some(text.clone());
                            happenings.push(Happening::Closed(text));
                        }
                    }
                }
                NetEvent::Data { from, frame } => {
                    if self.is_host() {
                        let Some(message) = self.assembler.push::<ToHost>(from, &frame) else { continue };
                        let Ok(message) = message else { continue };
                        let Some(c) = career.as_deref_mut() else { continue };
                        let Side::Host(h) = &mut self.side else { continue };
                        let joined = matches!(message, ToHost::Hello { .. });
                        let name = if let ToHost::Hello { name, .. } = &message { name.clone() } else { String::new() };
                        let config = c.systems.config.to_text();
                        let (outs, event) = h.receive(&mut c.world, from, message, |w| {
                            let bytes = neofoot_persistence::native::encode_save(&Default::default(), w).unwrap_or_default();
                            (bytes, config)
                        });
                        let refused = outs.iter().any(|(_, m)| matches!(m, ToPeer::Refused(_)));
                        self.send_outs(outs);
                        if joined && !refused {
                            self.note(t.text("online-note-joined", Some(&args([("name", name)]))));
                        }
                        host_events.extend(event);
                    } else {
                        let Some(message) = self.assembler.push::<ToPeer>(from, &frame) else { continue };
                        let Ok(message) = message else { continue };
                        let Side::Player(p) = &mut self.side else { continue };
                        let event = p.receive(career.as_deref_mut().map(|c| &mut c.world), message);
                        match event {
                            None => {}
                            Some(PeerEvent::World { save, config }) => {
                                let id = p.career_id.clone().unwrap_or_default();
                                let title = p.room.as_ref().map(|r| r.name.clone()).unwrap_or_default();
                                match copy_career(&save, &config, &id, &title, files) {
                                    Ok(mut new) => {
                                        p.start(&new.world);
                                        new.me = p.me().and_then(|m| m.coach);
                                        self.title = title;
                                        new.online = Some(self.meta(&id));
                                        let _ = new.save_in_background();
                                        happenings.push(Happening::Career(Box::new(new)));
                                    }
                                    Err(e) => {
                                        let text = t.text("online-closed-error", Some(&args([("reason", e)])));
                                        self.closed = Some(text.clone());
                                        happenings.push(Happening::Closed(text));
                                    }
                                }
                            }
                            Some(PeerEvent::Same) => {
                                if let Some(c) = career.as_deref() {
                                    p.start(&c.world);
                                }
                            }
                            Some(PeerEvent::Conflict) => crate::notices::push(crate::notices::Notice::new(crate::notices::Kind::Warning, crate::notices::Text::key("online-conflict-title")).body(crate::notices::Text::key("online-conflict-body"))),
                            Some(PeerEvent::Refused(r)) => {
                                let key = match r {
                                    Refusal::Full => "online-closed-full",
                                    Refusal::Version => "online-closed-version",
                                    Refusal::Banned => "online-closed-banned",
                                    Refusal::AccountRequired => "online-closed-account",
                                    Refusal::RoomFinished => "online-closed-finished",
                                    Refusal::ClosedMidSeason => "online-closed-mid-season",
                                };
                                self.closed = Some(t.text(key, None));
                                happenings.push(Happening::Closed(t.text(key, None)));
                            }
                            Some(PeerEvent::Chat { from, text }) => self.push_chat(from, text),
                            Some(PeerEvent::Offer(offer)) => self.offers.push(offer),
                            Some(PeerEvent::OfferAnswer { offer, accepted }) => {
                                if let Some(c) = career.as_deref() {
                                    offer_answered(&c.world, &offer, accepted);
                                }
                            }
                            Some(PeerEvent::OfferRejected { reason, .. }) => offer_rejected(reason),
                            Some(PeerEvent::CounterOffer { offer, new_fee }) => self.counter_offers.push((offer, new_fee)),
                            Some(PeerEvent::Evicted { reason }) => {
                                self.note(reason.clone());
                                crate::notices::push(crate::notices::Notice::new(crate::notices::Kind::Warning, crate::notices::Text::key_with("online-evicted-notice", &[("reason", reason)])));
                            }
                            Some(PeerEvent::Round(frame)) => {
                                if let Some(c) = career.as_deref_mut()
                                    && p.apply_round(&mut c.world, &frame).is_err()
                                {
                                    self.hello(Some(c));
                                }
                                self.frame = Some(frame);
                            }
                            Some(PeerEvent::Lost) => self.hello(career.as_deref()),
                        }
                    }
                }
            }
        }
        // the player's own changes, a moment after he stops clicking
        if let Some(c) = career {
            self.send_changes(c, now);
            if let Side::Player(p) = &self.side {
                let coach = p.me().and_then(|m| m.coach);
                if coach.is_some() && c.me != coach {
                    c.me = coach;
                }
            }
        }
        if self.is_host() {
            self.tell_relay();
        }
        (happenings, host_events)
    }

    fn hello(&mut self, career: Option<&Career>) {
        let Side::Player(p) = &mut self.side else { return };
        let copy = career.and_then(|c| {
            let id = c.online.as_ref()?.career_id.clone();
            Some((id, neofoot_online::sync::Snapshot::of(&c.world).digest()))
        });
        if let Some(account) = &self.identity.account {
            // the relay checks who he is before the hello reaches the room
            self.conn.control(serde_json::json!({ "t": "auth", "token": account.token }));
        }
        let hello = p.hello(env!("CARGO_PKG_VERSION"), copy);
        self.conn.to_host(&hello);
    }

    /// The player clicked or typed: his world is looked at a moment later.
    pub fn touched(&mut self, now: f64) {
        self.touched = Some(now);
    }

    fn send_changes(&mut self, career: &mut Career, now: f64) {
        let Some(at) = self.touched else { return };
        if now - at < SETTLE {
            return;
        }
        let round = self.phase() == Phase::Round;
        match &mut self.side {
            Side::Player(p) => {
                if !p.started() || p.waiting() {
                    return;
                }
                if !round
                    && let Some(message) = p.outgoing(&career.world)
                {
                    self.conn.to_host(&message);
                    // the ready waits for the host's answer
                    return;
                }
                self.touched = None;
                if let Some(ready) = self.want_ready.take() {
                    self.conn.to_host(&ToHost::Ready(ready));
                }
            }
            Side::Host(h) => {
                self.touched = None;
                if let Some(out) = h.flush(&career.world) {
                    self.send_outs(vec![out]);
                }
            }
        }
    }

    /// The host's world goes to everyone now (after the days, a club taken).
    pub fn flush(&mut self, career: &Career) {
        if let Side::Host(h) = &mut self.side
            && let Some(out) = h.flush(&career.world)
        {
            self.send_outs(vec![out]);
        }
    }

    fn become_host(&mut self, career: &mut Career, t: &Translator) {
        let Side::Player(p) = &self.side else { return };
        let room = p.room.clone();
        let key = p.key.clone();
        let name = p.name.clone();
        let id = p.career_id.clone().unwrap_or_default();
        let rules = room.as_ref().map(|r| r.rules.clone()).unwrap_or_default();
        let mut host = Host::new_with_rules(&career.world, id.clone(), room.as_ref().map(|r| r.name.clone()).unwrap_or_default(), key.clone(), name, career.me, env!("CARGO_PKG_VERSION").to_owned(), rules);
        if let Some(room) = room {
            host.room.phase = room.phase;
            host.room.round_number = room.round_number;
            for m in room.members {
                if m.key == key {
                    continue;
                }
                host.room.members.push(neofoot_online::protocol::Member { online: false, ready: false, role: if m.role == Role::Host { Role::CoHost } else { m.role }, ..m });
            }
        }
        self.side = Side::Host(Box::new(host));
        self.told = None;
        // from now on this career is the room's: the save is a host's
        career.online = Some(self.meta(&id));
        self.note(t.text("online-note-took-over", None));
    }
}

/// A player's copy of the room's career, saved where his earlier copy of it was, if any.
fn copy_career(save: &[u8], config: &str, career_id: &str, title: &str, files: &GameFiles) -> Result<Career, String> {
    let path = crate::career::own_saves()
        .into_iter()
        .find(|(_, m)| m.online.as_ref().is_some_and(|o| o.copy && o.career_id == career_id))
        .map(|(p, _)| p)
        .unwrap_or_else(|| crate::career::free_save_path(&if title.is_empty() { "online".to_owned() } else { format!("{title} (online)") }));
    Career::from_room(save, path, files, config).map_err(|e| format!("{e:?}"))
}

/// The room's members as the host's save remembers them, for the room it opens again.
pub fn host_session(career: &Career, key: &str, name: &str, title: &str) -> Host {
    let rules = career
        .online
        .as_ref()
        .and_then(|o| o.rules_json.as_deref())
        .and_then(|j| serde_json::from_str::<RoomRules>(j).ok())
        .unwrap_or_else(|| {
            let mut r = RoomRules::private_default();
            r.use_lobby = false;
            r
        });
    host_session_with_rules(career, key, name, title, rules)
}

/// Starts a host session with explicit Multiplayer v2 rules.
pub fn host_session_with_rules(career: &Career, key: &str, name: &str, title: &str, rules: RoomRules) -> Host {
    let id = career.online.as_ref().map(|o| o.career_id.clone()).filter(|id| !id.is_empty()).unwrap_or_else(|| identity::random_hex(12));
    let me = career.my_coach();
    let mut host = Host::new_with_rules(&career.world, id, title.to_owned(), key.to_owned(), name.to_owned(), me, env!("CARGO_PKG_VERSION").to_owned(), rules);
    if let Some(meta) = &career.online {
        for m in &meta.members {
            if m.key == key {
                continue;
            }
            let role = if meta.cohosts.contains(&m.key) { Role::CoHost } else { Role::Player };
            host.room.members.push(neofoot_online::protocol::Member {
                key: m.key.clone(),
                name: m.name.clone(),
                role,
                coach: m.coach.map(CoachId),
                online: false,
                ready: false,
                afk_streak: 0,
                auto_sub: AutoSubPlan::default(),
                account_id: None,
            });
        }
    }
    host
}

/// The room's clock, in seconds: the app's own, because egui's stops while the window is
/// hidden, and a host in a hidden browser tab still has to answer the room.
pub fn clock() -> f64 {
    static START: std::sync::OnceLock<web_time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(web_time::Instant::now).elapsed().as_secs_f64()
}

/// One frame of the room beside a career: messages in and out, and the host's days.
pub fn frame(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    let Some(mut online) = s.online.take() else { return };
    let now = clock();
    if let Some(at) = online.reconnect_at {
        if now >= at {
            online.reconnect(ctx);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
    if ctx.input(|i| i.pointer.any_released() || !i.events.iter().all(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)))) {
        online.touched(now);
    }
    let before = s.career.human_club();
    let (happenings, events) = online.poll(Some(&mut s.career), files, t, now);
    // he took a club (or got his back): the screen shows it
    if let Some(club) = s.career.human_club()
        && before != Some(club)
    {
        s.club = club;
    }
    for happening in happenings {
        match happening {
            Happening::Career(career) => {
                s.career = *career;
                s.club = s.career.human_club().unwrap_or(s.club);
                s.close_windows();
            }
            Happening::Closed(text) => s.status = Some((text, crate::theme::WARN)),
        }
    }
    for event in events {
        host_event(s, &mut online, event, t, now);
    }
    if let Some(id) = s.career.online.as_ref().map(|o| o.career_id.clone()) {
        let meta = online.meta(&id);
        if s.career.online.as_ref() != Some(&meta) {
            s.career.online = Some(meta);
        }
    }
    if online.is_host() {
        host_days(s, &mut online, ctx, t);
        round_hold(s, &mut online, now);
    } else {
        player_round(s, &mut online);
    }
    let phase = online.phase();
    if online.last_phase.as_ref() != Some(&phase) {
        if phase.is_planning() && online.last_phase.is_some() {
            // the days stopped: the copy (or the host's save) is written
            if !s.career.saving() {
                let _ = s.career.save_in_background();
            }
        }
        online.last_phase = Some(phase);
    }
    if !online.conn.open || online.host_away {
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }
    s.online = Some(online);
}

fn host_event(s: &mut CareerScreen, online: &mut Online, event: HostEvent, t: &Translator, now: f64) {
    match event {
        HostEvent::TakeClub { key, club, coach_name, nationality, custom_club } => {
            if let Some(spec) = custom_club {
                let balanced = matches!(online.rules().selection, ClubSelectionMode::CreateOwnClub { balanced_squad: true });
                apply_custom_club(&mut s.career.world, club, &spec, balanced);
            }
            s.career.add_room_coach(club, &coach_name, nationality);
            let Some(&coach) = s.career.world.game.human_coaches.last() else { return };
            let Side::Host(h) = &mut online.side else { return };
            let name = h.room.member(&key).map(|m| m.name.clone()).unwrap_or_default();
            let outs = h.assign(&s.career.world, &key, coach);
            online.send_outs(outs);
            let club_name = s.career.world.club(club).name.clone();
            online.note(t.text("online-note-took-club", Some(&args([("name", name), ("club", club_name)]))));
        }
        HostEvent::Round { key, action } => round_move(s, online, &key, action, now),
        HostEvent::Chat { .. } => {}
        HostEvent::Offer(offer) => online.offers.push(offer),
        HostEvent::OfferAnswer { offer, accepted } => offer_answered(&s.career.world, &offer, accepted),
        HostEvent::CounterOffer { offer, new_fee } => online.counter_offers.push((offer, new_fee)),
        HostEvent::OfferRejected { reason, .. } => offer_rejected(reason),
    }
}

/// The host: with everyone ready (or when the turn deadline hits), the room advances directly
/// to the next matchday (skipping empty calendar days), plays the round, and checks season
/// limits & AFK streaks.
fn host_days(s: &mut CareerScreen, online: &mut Online, ctx: &egui::Context, t: &Translator) {
    let phase = online.phase();
    match phase {
        Phase::Lobby | Phase::Finished { .. } => {}
        Phase::Planning { deadline_unix } => {
            // Expire timed offers automatically
            let now_unix = unix_now();
            online.offers.retain(|o| o.expires_at_unix.is_none_or(|exp| exp > now_unix));

            let timed_out = deadline_unix.is_some_and(|d| now_unix >= d);
            if timed_out {
                ctx.request_repaint();
            }
            if !(online.force || timed_out || online.room().is_some_and(RoomState::advances_when_ready)) || s.round_open {
                return;
            }
            if !online.force && !online.room().is_some_and(RoomState::plays_on_time) {
                // nobody set a team for this hour: the round waits for the next one
                stop_days(s, online);
                return;
            }
            let was_forced_or_timed = online.force || timed_out;
            online.force = false;
            if was_forced_or_timed {
                if let Side::Host(h) = &mut online.side {
                    let (evicted, outs) = h.record_round_readiness(&mut s.career.world);
                    online.send_outs(outs);
                    for (_, name, _) in evicted {
                        online.note(format!("{name} foi removido por inatividade (clube voltou para a IA)."));
                    }
                }
            }
            online.flush(&s.career);
            if season_limit_reached(&s.career.world, &online.rules()) {
                if let Side::Host(h) = &mut online.side {
                    let (_, outs) = h.finish_room(&s.career.world);
                    online.send_outs(outs);
                }
                return;
            }
            if s.career.world.mods.pre_season.is_some() {
                // everyone left the pre-season window: the season starts (`f.az()`)
                if let Err(e) = s.career.start_season() {
                    s.status = Some((format!("{e:?}"), crate::theme::WARN));
                }
                s.close_pre_season();
                stop_days(s, online);
                return;
            }
            if !s.career.waiting_clubs().is_empty() {
                start_round(s, online, t);
                return;
            }
            online.advanced = false;
            set_phase(online, Phase::Simulating { day: s.career.world.game.day });
            ctx.request_repaint();
        }
        Phase::Simulating { .. } => {
            if online.advanced && stops_for_room(s) {
                if season_limit_reached(&s.career.world, &online.rules()) {
                    if let Side::Host(h) = &mut online.side {
                        let (_, outs) = h.finish_room(&s.career.world);
                        online.send_outs(outs);
                    }
                    return;
                }
                stop_days(s, online);
                return;
            }
            if !s.advance_one_day(t) {
                stop_days(s, online);
                return;
            }
            online.advanced = true;
            host_chores(s, online);
            let now = clock();
    if let Some(at) = online.reconnect_at {
        if now >= at {
            online.reconnect(ctx);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
            if now - online.progress_at > 1.0 {
                online.progress_at = now;
                set_phase(online, Phase::Simulating { day: s.career.world.game.day });
            }
            ctx.request_repaint();
        }
        Phase::Round => {
            if !s.round_open {
                // the host closed the round: the day is over
                online.flush(&s.career);
                stop_days(s, online);
            }
        }
    }
}

fn set_phase(online: &mut Online, phase: Phase) {
    if let Side::Host(h) = &mut online.side {
        let outs = h.set_phase(phase);
        online.send_outs(outs);
    }
}

fn stop_days(s: &mut CareerScreen, online: &mut Online) {
    online.flush(&s.career);
    let deadline_unix = next_turn_deadline(&online.rules());
    set_phase(online, Phase::Planning { deadline_unix });
}

/// What stops the days for the room: ONLY an actual matchday of a human club, season end, or
/// pre-season (skipping empty calendar days so 1 turn = 1 real match!).
fn stops_for_room(s: &CareerScreen) -> bool {
    let world = &s.career.world;
    world.game.season_over
        || !s.career.waiting_clubs().is_empty()
        || world.mods.pre_season.is_some()
        || s.awards.is_some()
        || s.summary.is_some()
}

/// What the host's screen does once a day for its own club, done for the players' clubs: the
/// contracts' checks (`eg.qr()`). The offers of the mod's windows for a player's squad, which
/// only the host's game keeps, are turned down (not in the original, where the human answers
/// on his screen).
fn host_chores(s: &mut CareerScreen, online: &Online) {
    let mine = s.career.human_club();
    let theirs: Vec<ClubId> = online.room().map(|r| r.members.iter().filter_map(|m| m.coach).filter_map(|c| s.career.world.coaches.get(c.index()).and_then(|c| c.club_id)).collect()).unwrap_or_default();
    for club in theirs {
        if Some(club) != mine {
            s.career.contract_checks(club);
        }
    }
    let offers: Vec<_> = s.career.systems.squad_offers.iter().filter(|o| s.career.world.player(o.player).club != mine).cloned().collect();
    for offer in offers {
        s.career.answer_squad_offer(offer, false);
    }
}

/// The day's live round: the clubs of players who are away or did not pick play with the
/// line-up they left (or the AI's), and the round starts on the host's screen.
fn start_round(s: &mut CareerScreen, online: &mut Online, _t: &Translator) {
    for (club, m) in s.career.waiting_clubs() {
        s.career.auto_lineup(club, m);
    }
    match s.career.start_live_round() {
        Ok(round) => {
            online.round_scope = round_scope(&s.career);
            online.pauses.clear();
            online.hold = None;
            online.flush(&s.career);
            set_phase(online, Phase::Round);
            send_round_frame(&s.career, online, &round);
            s.round_state = Some(crate::screens::round::RoundState::new(round));
            s.round_open = true;
        }
        Err(e) => {
            s.status = Some((format!("{e:?}"), crate::theme::WARN));
            stop_days(s, online);
        }
    }
}

/// The entities a minute of the round can change: today's matches, their clubs and players.
fn round_scope(career: &Career) -> Vec<(Arena, u32)> {
    let world = &career.world;
    let mut scope = Vec::new();
    let Some(day) = world.game.days.get(world.game.day.max(0) as usize) else { return scope };
    for &m in &day.matches {
        scope.push((Arena::Matches, m.0));
        let g = world.game_match(m);
        for club in [g.home, g.away].into_iter().flatten() {
            scope.push((Arena::Clubs, club.0));
            for &p in &world.club(club).squad {
                scope.push((Arena::Players, p.0));
            }
        }
    }
    for &c in &day.competitions {
        scope.push((Arena::Competitions, c.0));
    }
    scope
}

/// The host after each minute of the round (and when a window opens or closes).
fn send_round_frame(career: &Career, online: &mut Online, live: &LiveRound) {
    let Side::Host(h) = &mut online.side else { return };
    let round = neofoot_online::sync::to_cbor(live);
    let hold = online.hold.as_ref().map(|hold| (hold.key.clone(), hold.game_match, hold.half_time, 0u32));
    let out = h.round_frame(&career.world, &online.round_scope, round, hold, !live.on);
    online.send_outs(vec![out]);
}

/// The host's round again, as it is now (a window opened or closed).
fn resend_round(s: &CareerScreen, online: &mut Online) {
    if let Some(state) = s.round_state.as_ref() {
        send_round_frame(&s.career, online, &state.round);
    }
}

/// The name of the player whose window holds the host's round.
pub fn held_by(s: &CareerScreen) -> Option<String> {
    let online = s.online.as_ref()?;
    let key = &online.hold.as_ref()?.key;
    online.room()?.member(key).map(|m| m.name.clone())
}

/// Called by the round's screen after each minute on the host's screen; `asked` is the window
/// the game opened (a match and whether it is half time). The players of that match whose
/// clubs are theirs get it on their screens, and the round waits for them.
pub fn after_tick(s: &mut CareerScreen, live: &LiveRound, asked: Option<(MatchId, bool)>, now: f64) -> Option<(MatchId, bool)> {
    let mut online = s.online.take()?;
    let mut mine = asked;
    if let Some((m, half_time)) = asked {
        let g = s.career.world.game_match(m);
        let clubs: Vec<ClubId> = [g.home, g.away].into_iter().flatten().collect();
        let host_club = s.career.human_club();
        if !clubs.iter().any(|c| Some(*c) == host_club) {
            mine = None;
        }
        let at = (live.half(), live.minute());
        if online.hold.is_none()
            && let Some(key) = owner_online(&s.career, &online, &clubs)
        {
            online.hold = Some(Hold { key, game_match: m, half_time, until: now + PAUSE_SECONDS, at, moved: false });
        }
        if !half_time {
            // the clubs of players away: the AI makes the change their coach is not there for
            stand_in(s, &online, m, at, None);
        }
    }
    send_round_frame(&s.career, &mut online, live);
    s.online = Some(online);
    mine
}

/// The key of the player online whose club is one of `clubs` (not the host).
fn owner_online(career: &Career, online: &Online, clubs: &[ClubId]) -> Option<PlayerKey> {
    let room = online.room()?;
    let host_key = online.my_key();
    room.members
        .iter()
        .filter(|m| m.online && m.key != host_key)
        .find(|m| m.coach.and_then(|c| career.world.coaches.get(c.index()).and_then(|c| c.club_id)).is_some_and(|c| clubs.contains(&c)))
        .map(|m| m.key.clone())
}

/// Whether the round waits for a player's window.
pub fn round_held(s: &CareerScreen) -> bool {
    s.online.as_ref().is_some_and(|o| o.hold.is_some())
}

/// Whether this screen only shows the round the host plays.
pub fn round_is_remote(s: &CareerScreen) -> bool {
    s.online.as_ref().is_some_and(|o| !o.is_host())
}

fn round_hold(s: &mut CareerScreen, online: &mut Online, now: f64) {
    if online.hold.as_ref().is_some_and(|h| now > h.until) {
        let hold = online.hold.take().expect("checked above");
        if !hold.half_time && !hold.moved {
            stand_in(s, online, hold.game_match, hold.at, Some(&hold.key));
        }
        resend_round(s, online);
    }
}

/// The AI's change after a red card or an injury, for the human clubs of `m` that are not the
/// host's and whose coach is away (`late`: or let the window run out).
fn stand_in(s: &mut CareerScreen, online: &Online, m: MatchId, (half, minute): (i32, i32), late: Option<&str>) {
    let mine = s.career.human_club();
    let g = s.career.world.game_match(m);
    let sides = [g.home, g.away];
    for (side, club) in sides.into_iter().enumerate() {
        let Some(club) = club else { continue };
        if Some(club) == mine || !s.career.world.club(club).human {
            continue;
        }
        let owner = owner_online(&s.career, online, &[club]);
        if owner.is_none() || owner.as_deref() == late {
            s.career.stand_in_change(m, side, half, minute);
        }
    }
}

fn round_move(s: &mut CareerScreen, online: &mut Online, key: &str, action: RoundMove, now: f64) {
    let Some(state) = s.round_state.as_ref() else { return };
    let (half, minute) = (state.round.half(), state.round.minute());
    let club_of = |career: &Career| {
        online.room().and_then(|r| r.member(key)).and_then(|m| m.coach).and_then(|c| career.world.coaches.get(c.index()).and_then(|c| c.club_id))
    };
    let Some(club) = club_of(&s.career) else { return };
    match action {
        RoundMove::Swap { game_match, side, from, to } => {
            let g = s.career.world.game_match(game_match);
            let theirs = if side == 0 { g.home } else { g.away };
            if theirs != Some(club) || online.hold.as_ref().is_none_or(|h| h.key != key) {
                return;
            }
            let half_time = online.hold.as_ref().is_some_and(|h| h.half_time);
            let mut grid = neofoot_simulation::human::substitutions::match_grid(&s.career.world, game_match, side);
            s.career.move_in_match(&mut grid, from, to, half, minute, half_time);
            if let Some(h) = online.hold.as_mut() {
                h.moved = true;
            }
            resend_round(s, online);
        }
        RoundMove::Done => {
            if online.hold.as_ref().is_some_and(|h| h.key == key) {
                online.hold = None;
                resend_round(s, online);
            }
        }
        RoundMove::Pause => {
            if online.hold.is_some() || !state.round.on {
                return;
            }
            let Some(m) = state.round.rows().iter().filter_map(|r| r.game_match).find(|&m| {
                let g = s.career.world.game_match(m);
                g.home == Some(club) || g.away == Some(club)
            }) else {
                return;
            };
            let count = online.pauses.entry((key.to_owned(), m)).or_insert(0);
            if *count >= PAUSES_PER_MATCH {
                return;
            }
            *count += 1;
            online.hold = Some(Hold { key: key.to_owned(), game_match: m, half_time: false, until: now + PAUSE_SECONDS, at: (half, minute), moved: true });
            resend_round(s, online);
        }
    }
}

/// A player: the host's round on his screen, and his window when it is held for him.
fn player_round(s: &mut CareerScreen, online: &mut Online) {
    let Some(frame) = online.frame.take() else { return };
    let Ok(round) = neofoot_online::sync::from_cbor::<LiveRound>(&frame.round) else { return };
    match s.round_state.as_mut() {
        Some(state) => state.show_remote(round),
        None => {
            s.round_state = Some(crate::screens::round::RoundState::new(round));
            s.round_open = true;
        }
    }
    let my_key = online.my_key().to_owned();
    let held = frame.waiting.as_ref().filter(|w| w.0 == my_key).map(|w| (w.1, w.2));
    if held != online.hold_opened {
        online.hold_opened = held;
        if let Some(state) = s.round_state.as_mut() {
            match held {
                Some((m, half_time)) => crate::screens::round::open_substitutions_for(&s.career, state, m, half_time),
                None => state.close_substitutions(),
            }
        }
    }
    if let Some(state) = s.round_state.as_mut() {
        state.remote_wait = frame.waiting.as_ref().filter(|w| w.0 != my_key).map(|w| online.room().and_then(|r| r.member(&w.0)).map(|m| m.name.clone()).unwrap_or_default());
    }
}

/// A move in the player's substitutions window: to the host, which plays it.
pub fn send_round_move(s: &mut CareerScreen, action: RoundMove) {
    if let Some(online) = s.online.as_mut()
        && !online.is_host()
    {
        if matches!(action, RoundMove::Done) {
            online.hold_opened = None;
        }
        online.conn.to_host(&ToHost::Round(action));
    }
}

/// The player confirmed his line-up: he is ready for the round.
pub fn lineup_confirmed(s: &mut CareerScreen) {
    if let Some(online) = s.online.as_mut() {
        online.set_ready(true);
    }
}

/// The buyer hears how his offer went.
fn offer_answered(world: &World, offer: &neofoot_online::protocol::Offer, accepted: bool) {
    let name = world.players.get(offer.player.index()).map(|p| p.name.clone()).unwrap_or_default();
    let (kind, key) = if accepted { (crate::notices::Kind::Info, "online-offer-accepted") } else { (crate::notices::Kind::Warning, "online-offer-declined") };
    crate::notices::push(crate::notices::Notice::new(kind, crate::notices::Text::key_with(key, &[("player", name)])));
}

fn offer_rejected(reason: OfferRejectReason) {
    let key = match reason {
        OfferRejectReason::FeeTooLow => "online-offer-reject-low",
        OfferRejectReason::FeeTooHigh => "online-offer-reject-high",
        OfferRejectReason::InsufficientCash => "online-offer-reject-cash",
        OfferRejectReason::NotOwnedByTarget => "online-offer-reject-unavailable",
        OfferRejectReason::Expired => "online-offer-reject-expired",
        OfferRejectReason::SameClub => "online-offer-reject-same-club",
    };
    crate::notices::push(crate::notices::Notice::new(crate::notices::Kind::Warning, crate::notices::Text::key(key)));
}

pub fn unix_now() -> i64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
    }
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as i64
    }
}

fn next_turn_deadline(rules: &RoomRules) -> Option<i64> {
    let now = unix_now();
    match &rules.format {
        RoomFormat::Lightning { turn_seconds, .. } => Some(now + (*turn_seconds).max(30) as i64),
        RoomFormat::Private { turn_seconds } => turn_seconds.map(|s| now + s.max(15) as i64),
        RoomFormat::DailyLeague { schedule_hours_utc, .. } => {
            if schedule_hours_utc.is_empty() {
                return None;
            }
            let secs_per_day = 86_400i64;
            let day_start = now - now.rem_euclid(secs_per_day);
            let mut hours = schedule_hours_utc.clone();
            hours.sort_unstable();
            for h in &hours {
                let candidate = day_start + (*h as i64) * 3600;
                if candidate > now + 60 {
                    return Some(candidate);
                }
            }
            Some(day_start + secs_per_day + (hours[0] as i64) * 3600)
        }
    }
}
