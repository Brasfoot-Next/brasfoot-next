//! The connection to a room through the relay (`server/relay`): a WebSocket that carries the
//! relay's control messages (JSON text) and the room's messages (binary, `neofoot_online::wire`),
//! and the relay's two HTTP calls (a room for a host, the public list).

use std::sync::{Arc, Mutex};

use neofoot_online::protocol::PeerId;
use eframe::egui;
use serde::Deserialize;
use serde::Serialize;

/// The relay's address: `BF_RELAY` when the app runs, or `BF_RELAY_URL` when it was built.
pub fn relay_url() -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(url) = std::env::var("BF_RELAY")
        && !url.is_empty()
    {
        return Some(url.trim_end_matches('/').to_owned());
    }
    option_env!("BF_RELAY_URL").filter(|u| !u.is_empty()).map(|u| u.trim_end_matches('/').to_owned())
}

/// What came from the relay.
#[derive(Debug)]
pub enum NetEvent {
    /// In the room: our number, the host's (0 while there is none) and the room's code.
    Welcome { peer: PeerId, host: PeerId },
    /// The room has a new host, or none (0).
    Host(PeerId),
    /// Someone came in (only the host hears it).
    Join { peer: PeerId },
    /// Someone left (only the host hears it).
    Leave { peer: PeerId },
    /// The host took us out of the room.
    Kicked { ban: bool },
    /// A room's message: who sent it (the host's number for a player) and its frame.
    Data { from: PeerId, frame: Vec<u8> },
    /// The connection is over.
    Closed(String),
}

pub struct Connection {
    sender: ewebsock::WsSender,
    receiver: ewebsock::WsReceiver,
    pub peer: PeerId,
    pub host: PeerId,
    /// The numbers of the messages sent in pieces.
    number: u32,
    pub open: bool,
}

#[derive(Deserialize)]
struct Control {
    t: String,
    #[serde(default)]
    peer: PeerId,
    #[serde(default)]
    host: PeerId,
    #[serde(default)]
    ban: bool,
}

fn encode_query(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl Connection {
    /// Connects to the room `code`, as its host or as a player.
    pub fn open(ctx: &egui::Context, code: &str, key: &str, name: &str, password: &str, as_host: bool) -> Result<Self, String> {
        let relay = relay_url().ok_or_else(|| "relay".to_owned())?;
        let ws = relay.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1);
        let mut url = format!("{ws}/rooms/{}/ws?key={}&name={}", encode_query(code), encode_query(key), encode_query(name));
        if as_host {
            url.push_str("&host=1");
        }
        if !password.is_empty() {
            url.push_str(&format!("&password={}", encode_query(password)));
        }
        let ctx = ctx.clone();
        let (sender, receiver) = ewebsock::connect_with_wakeup(url, ewebsock::Options::default(), move || ctx.request_repaint()).map_err(|e| e.to_string())?;
        Ok(Connection { sender, receiver, peer: 0, host: 0, number: 0, open: true })
    }

    /// What arrived since the last frame.
    pub fn poll(&mut self) -> Vec<NetEvent> {
        let mut events = Vec::new();
        while let Some(event) = self.receiver.try_recv() {
            match event {
                ewebsock::WsEvent::Opened => {}
                ewebsock::WsEvent::Message(ewebsock::WsMessage::Text(text)) => {
                    let Ok(c) = serde_json::from_str::<Control>(&text) else { continue };
                    match c.t.as_str() {
                        "welcome" => {
                            self.peer = c.peer;
                            self.host = c.host;
                            events.push(NetEvent::Welcome { peer: c.peer, host: c.host });
                        }
                        "host" => {
                            self.host = c.peer;
                            events.push(NetEvent::Host(c.peer));
                        }
                        "join" => events.push(NetEvent::Join { peer: c.peer }),
                        "leave" => events.push(NetEvent::Leave { peer: c.peer }),
                        "kicked" => events.push(NetEvent::Kicked { ban: c.ban }),
                        _ => {}
                    }
                }
                ewebsock::WsEvent::Message(ewebsock::WsMessage::Binary(bytes)) => {
                    // to the host, the sender's number comes first; to a player it is the host
                    if self.is_host() {
                        if bytes.len() >= 4 {
                            let from = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                            events.push(NetEvent::Data { from, frame: bytes[4..].to_vec() });
                        }
                    } else {
                        events.push(NetEvent::Data { from: self.host, frame: bytes });
                    }
                }
                ewebsock::WsEvent::Message(_) => {}
                ewebsock::WsEvent::Error(e) => {
                    self.open = false;
                    events.push(NetEvent::Closed(e));
                }
                ewebsock::WsEvent::Closed => {
                    self.open = false;
                    events.push(NetEvent::Closed(String::new()));
                }
            }
        }
        events
    }

    pub fn is_host(&self) -> bool {
        self.peer != 0 && self.peer == self.host
    }

    /// A message to the host.
    pub fn to_host<T: Serialize>(&mut self, message: &T) {
        self.number = self.number.wrapping_add(1);
        for frame in neofoot_online::wire::frames(message, self.number) {
            self.sender.send(ewebsock::WsMessage::Binary(frame));
        }
    }

    /// A message of the host to one player (`target`) or to all (0).
    pub fn to_peer<T: Serialize>(&mut self, target: PeerId, message: &T) {
        self.number = self.number.wrapping_add(1);
        for frame in neofoot_online::wire::frames(message, self.number) {
            let mut bytes = Vec::with_capacity(frame.len() + 4);
            bytes.extend_from_slice(&target.to_be_bytes());
            bytes.extend_from_slice(&frame);
            self.sender.send(ewebsock::WsMessage::Binary(bytes));
        }
    }

    /// A control message to the relay.
    pub fn control(&mut self, value: serde_json::Value) {
        self.sender.send(ewebsock::WsMessage::Text(value.to_string()));
    }
}

/// The answer of an HTTP call, filled in when it arrives.
pub type Pending<T> = Arc<Mutex<Option<Result<T, String>>>>;

/// A room in the public list.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Listing {
    pub code: String,
    pub title: String,
    pub host: String,
    pub players: u32,
    pub coaches: u32,
    #[serde(default)]
    pub max_coaches: u32,
    pub password: bool,
    pub version: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub official: bool,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub season: i32,
    #[serde(default)]
    pub next_round_unix: Option<i64>,
    #[serde(default)]
    pub country: i32,
    #[serde(default)]
    pub division: i32,
    #[serde(default)]
    pub create_own_club: bool,
}

/// Official Weekly League catalog returned by `GET /official/catalog`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct OfficialCatalog {
    pub week_id: String,
    pub league_name: String,
    pub country: i32,
    pub division: i32,
    pub ends_at_unix: i64,
    #[serde(default)]
    pub max_concurrent_rooms: u32,
    #[serde(default)]
    pub daily_rooms: Vec<Listing>,
    #[serde(default)]
    pub lightning_rooms: Vec<Listing>,
}

/// One row of the official global leaderboard (`GET /official/ranking`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct LeaderboardRow {
    pub rank: u32,
    pub account_id: String,
    pub handle: String,
    pub score: i32,
    pub titles: u32,
    pub rooms_played: u32,
    pub best_club: String,
}

#[derive(Deserialize)]
struct LeaderboardReply {
    #[serde(default)]
    rankings: Vec<LeaderboardRow>,
}

/// Official player profile + active official rooms (`GET /official/me`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct OfficialProfile {
    pub account_id: String,
    pub handle: String,
    #[serde(default)]
    pub avatar_url: String,
    pub score: i32,
    pub titles: u32,
    pub rooms_played: u32,
    #[serde(default)]
    pub active_rooms: Vec<Listing>,
    #[serde(default)]
    pub trophies: Vec<TrophyEntry>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct TrophyEntry {
    pub week_id: String,
    pub league_name: String,
    pub club_name: String,
    pub position: i32,
    pub score: i32,
    pub finished_at_unix: i64,
}

#[derive(Deserialize)]
struct Listings {
    rooms: Vec<Listing>,
}

#[derive(Deserialize)]
struct Created {
    code: String,
}

/// An HTTP call whose JSON answer, turned into `U` by `map`, fills the returned slot.
fn fetch_json<T: serde::de::DeserializeOwned + 'static, U: Send + 'static>(ctx: &egui::Context, request: ehttp::Request, map: fn(T) -> U) -> Pending<U> {
    let pending: Pending<U> = Arc::new(Mutex::new(None));
    let slot = pending.clone();
    let ctx = ctx.clone();
    ehttp::fetch(request, move |result| {
        let value = result.and_then(|r| if r.ok { serde_json::from_slice::<T>(&r.bytes).map(map).map_err(|e| e.to_string()) } else { Err(format!("{} {}", r.status, r.text().unwrap_or_default())) });
        if let Ok(mut s) = slot.lock() {
            *s = Some(value);
        }
        ctx.request_repaint();
    });
    pending
}

/// The public rooms.
pub fn list_rooms(ctx: &egui::Context) -> Option<Pending<Vec<Listing>>> {
    let relay = relay_url()?;
    Some(fetch_json(ctx, ehttp::Request::get(format!("{relay}/rooms")), |l: Listings| l.rooms))
}

/// Official Weekly League catalog (`GET /official/catalog`).
pub fn official_catalog(ctx: &egui::Context) -> Option<Pending<OfficialCatalog>> {
    let relay = relay_url()?;
    Some(fetch_json(ctx, ehttp::Request::get(format!("{relay}/official/catalog")), |c: OfficialCatalog| c))
}

/// Official global leaderboard (`GET /official/ranking`).
pub fn official_ranking(ctx: &egui::Context) -> Option<Pending<Vec<LeaderboardRow>>> {
    let relay = relay_url()?;
    Some(fetch_json(ctx, ehttp::Request::get(format!("{relay}/official/ranking")), |r: LeaderboardReply| r.rankings))
}

/// Authenticated player profile & active official rooms (`GET /official/me`).
pub fn official_profile(ctx: &egui::Context, token: &str) -> Option<Pending<OfficialProfile>> {
    let relay = relay_url()?;
    let mut req = ehttp::Request::get(format!("{relay}/official/me"));
    req.headers.insert("authorization", format!("Bearer {token}"));
    Some(fetch_json(ctx, req, |p: OfficialProfile| p))
}

/// Joins or spawns an official room slot for a given format (`"daily"` or `"lightning"`).
pub fn join_official(ctx: &egui::Context, token: &str, format: &str, create_own_club: bool) -> Result<Pending<String>, String> {
    let relay = relay_url().ok_or_else(|| "relay".to_owned())?;
    let body = serde_json::to_vec(&serde_json::json!({ "format": format, "create_own_club": create_own_club })).map_err(|e| e.to_string())?;
    let mut req = ehttp::Request::post(format!("{relay}/official/join"), body);
    req.headers.insert("content-type", "application/json");
    req.headers.insert("authorization", format!("Bearer {token}"));
    Ok(fetch_json(ctx, req, |c: Created| c.code))
}

#[derive(Clone, Debug, Deserialize)]
pub struct DiscordPollReply {
    pub pending: bool,
    #[serde(default)]
    pub account_id: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub avatar_url: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub token: String,
}

/// Fetches raw image bytes (e.g. Discord avatar PNG) asynchronously.
pub fn fetch_bytes(ctx: &egui::Context, url: &str) -> Pending<Vec<u8>> {
    let pending: Pending<Vec<u8>> = Arc::new(Mutex::new(None));
    let slot = pending.clone();
    let ctx = ctx.clone();
    ehttp::fetch(ehttp::Request::get(url), move |result| {
        let value = result.and_then(|r| if r.ok { Ok(r.bytes) } else { Err(format!("HTTP {}", r.status)) });
        if let Ok(mut s) = slot.lock() {
            *s = Some(value);
        }
        ctx.request_repaint();
    });
    pending
}

/// Polls whether the browser Discord OAuth2 flow for `key` has finished (`GET /auth/discord/poll`).
pub fn poll_discord_auth(ctx: &egui::Context, key: &str) -> Option<Pending<DiscordPollReply>> {
    let relay = relay_url()?;
    Some(fetch_json(ctx, ehttp::Request::get(format!("{relay}/auth/discord/poll?key={}", encode_query(key))), |r: DiscordPollReply| r))
}

/// URL to start Discord OAuth login in the user's browser (with `identify guilds.join`).
pub fn discord_auth_url(key: &str) -> Option<String> {
    let relay = relay_url()?;
    Some(format!("{relay}/auth/discord?key={}", encode_query(key)))
}

/// The settings of a room the host opens.
#[derive(Clone, Debug, Default, Serialize)]
pub struct RoomRequest {
    pub key: String,
    /// The code the room had last time; the relay keeps it when it can.
    pub code: String,
    pub title: String,
    pub listed: bool,
    pub password: String,
    pub version: String,
    #[serde(default)]
    pub max_coaches: u32,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub rules_json: String,
}

/// Asks the relay for a room; the answer is its code.
pub fn create_room(ctx: &egui::Context, request: &RoomRequest) -> Result<Pending<String>, String> {
    let relay = relay_url().ok_or_else(|| "relay".to_owned())?;
    let body = serde_json::to_vec(request).map_err(|e| e.to_string())?;
    let mut http = ehttp::Request::post(format!("{relay}/rooms"), body);
    http.headers.insert("content-type", "application/json");
    Ok(fetch_json(ctx, http, |c: Created| c.code))
}

/// Takes the answer out of its slot once it is there.
pub fn take<T>(pending: &Pending<T>) -> Option<Result<T, String>> {
    pending.lock().ok().and_then(|mut p| p.take())
}
