//! Not in the original: notices shown as toasts in the bottom right corner of the window, over every screen.
//!
//! Anything can post one, from any thread and at any time ([`push`]): the screens, the threads
//! that work in the background, and the project's notice feed, a JSON file in the repository
//! ([`FEED_URL`], format in `docs/avisos.md`) read once when the app starts, so that the project
//! can announce something without a new release. A notice with an id is shown once per install:
//! closing it or following its link remembers the id (`<data dir>/notices.json` on the desktop,
//! `localStorage` in the browser).

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use brasfoot_i18n::{Args, Translator};
use eframe::egui;
use serde::Deserialize;

use crate::patches::download::{Phase, Progress};
use crate::screens::patches::phase_text;
use crate::screens::widgets;
use crate::{glyphs, motion, theme};

/// The feed of notices, read on start (the `main` branch of the repository).
pub const FEED_URL: &str = "https://raw.githubusercontent.com/Brasfoot-Next/brasfoot-next/main/notices.json";
/// The project's Discord server.
pub const DISCORD_URL: &str = "https://discord.gg/Hf6BXCdGzK";

/// How long a notice that goes away on its own stays, and its fades.
const DEFAULT_SECONDS: f64 = 6.0;
const FADE_IN: f64 = 0.25;
const FADE_OUT: f64 = 0.3;
/// The most notices on screen at once; the rest wait their turn.
const MAX_VISIBLE: usize = 3;
const WIDTH: f32 = 360.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Info,
    Success,
    Warning,
    Error,
    /// The project's community (Discord, announcements).
    Community,
}

impl Kind {
    fn color(self) -> egui::Color32 {
        match self {
            Kind::Info => theme::INFO,
            Kind::Success => theme::GOOD,
            Kind::Warning => theme::WARN,
            Kind::Error => theme::BAD,
            Kind::Community => DISCORD_BLURPLE,
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Kind::Info => glyphs::INFO,
            Kind::Success => glyphs::DONE,
            Kind::Warning | Kind::Error => glyphs::ALERT,
            Kind::Community => glyphs::MEGAPHONE,
        }
    }

    fn parse(text: &str) -> Kind {
        match text {
            "success" => Kind::Success,
            "warning" => Kind::Warning,
            "error" => Kind::Error,
            "community" => Kind::Community,
            _ => Kind::Info,
        }
    }
}

/// Discord's brand color.
pub const DISCORD_BLURPLE: egui::Color32 = egui::Color32::from_rgb(0x58, 0x65, 0xf2);

/// A text of a notice: a catalog key with its arguments, or text that came ready (the feed's,
/// already in the player's language).
#[derive(Clone, Debug, PartialEq)]
pub enum Text {
    Key(String, Vec<(String, String)>),
    Plain(String),
}

impl Text {
    pub fn key(key: &str) -> Text {
        Text::Key(key.to_owned(), Vec::new())
    }

    pub fn key_with(key: &str, args: &[(&str, String)]) -> Text {
        Text::Key(key.to_owned(), args.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect())
    }

    fn resolve(&self, t: &Translator) -> String {
        match self {
            Text::Plain(text) => text.clone(),
            Text::Key(key, list) if list.is_empty() => t.text(key, None),
            Text::Key(key, list) => {
                let mut args = Args::new();
                for (k, v) in list {
                    args.set(k.as_str(), v.clone());
                }
                t.text(key, Some(&args))
            }
        }
    }
}

/// What a notice's button does.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Opens a page in the browser.
    Url(String),
    /// Asks the screen on display to do something ([`take_requests`]).
    App(Request),
}

/// What a notice can ask of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// The career's message center.
    OpenMessages,
    /// Downloads the new version of the official database.
    UpdateDatabase,
}

#[derive(Clone, Debug)]
pub struct Notice {
    /// Shown once per install when set; also keeps the same notice from being queued twice.
    pub id: Option<String>,
    /// What it is about: it takes the place of the one on screen about the same.
    pub topic: Option<&'static str>,
    pub kind: Kind,
    /// Its icon (`glyphs`), when not its kind's.
    pub icon: Option<&'static str>,
    pub title: Text,
    pub body: Option<Text>,
    pub action: Option<(Text, Action)>,
    /// A download it follows, drawn as a bar.
    pub progress: Option<Progress>,
    /// Seconds on screen; `None` stays until closed.
    pub seconds: Option<f64>,
    /// Seconds to wait after the first frame it could be shown.
    pub delay: f64,
}

impl Notice {
    pub fn new(kind: Kind, title: Text) -> Notice {
        Notice { id: None, topic: None, kind, icon: None, title, body: None, action: None, progress: None, seconds: Some(DEFAULT_SECONDS), delay: 0.0 }
    }

    pub fn body(mut self, body: Text) -> Notice {
        self.body = Some(body);
        self
    }

    pub fn action(mut self, label: Text, action: Action) -> Notice {
        self.action = Some((label, action));
        self
    }

    /// Shown once per install.
    pub fn once(mut self, id: &str) -> Notice {
        self.id = Some(id.to_owned());
        self
    }

    /// Takes the place of the one on screen about the same thing.
    pub fn about(mut self, topic: &'static str) -> Notice {
        self.topic = Some(topic);
        self
    }

    pub fn icon(mut self, glyph: &'static str) -> Notice {
        self.icon = Some(glyph);
        self
    }

    pub fn progress(mut self, progress: Progress) -> Notice {
        self.progress = Some(progress);
        self
    }

    pub fn sticky(mut self) -> Notice {
        self.seconds = None;
        self
    }

    pub fn delay(mut self, seconds: f64) -> Notice {
        self.delay = seconds;
        self
    }
}

struct Live {
    notice: Notice,
    /// When it may come in (`ctx.input(|i| i.time)`), set on the first frame that sees it.
    due: Option<f64>,
    /// When it came on screen.
    shown: Option<f64>,
    /// When it started to fade out.
    closing: Option<f64>,
    /// Its button asked something of the app: it is not remembered as seen, for what was asked
    /// can fail and the notice has to come back.
    asked: bool,
    /// Its number in the order posted, for its area's id.
    serial: u64,
}

#[derive(Default)]
struct Center {
    queue: Vec<Live>,
    ctx: Option<egui::Context>,
    seen: Option<HashSet<String>>,
    requests: Vec<Request>,
    posted: u64,
}

fn center() -> &'static Mutex<Center> {
    static CENTER: OnceLock<Mutex<Center>> = OnceLock::new();
    CENTER.get_or_init(Default::default)
}

fn with<R>(f: impl FnOnce(&mut Center) -> R) -> R {
    let mut guard = center().lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

/// Posts a notice, from any thread. A notice whose id was seen, or is already queued, is dropped.
pub fn push(notice: Notice) {
    let ctx = with(|c| {
        if let Some(id) = &notice.id {
            let seen = c.seen.get_or_insert_with(load_seen);
            if seen.contains(id) || c.queue.iter().any(|l| l.notice.id.as_ref() == Some(id)) {
                return None;
            }
        }
        c.posted += 1;
        let live = Live { notice, due: None, shown: None, closing: None, asked: false, serial: c.posted };
        match c.queue.iter_mut().find(|l| l.notice.topic.is_some() && l.notice.topic == live.notice.topic) {
            Some(old) => *old = live,
            None => c.queue.push(live),
        }
        c.ctx.clone()
    });
    if let Some(ctx) = ctx {
        ctx.request_repaint();
    }
}

/// Takes a notice off the screen because what it said is no longer so.
pub fn withdraw(id: &str) {
    with(|c| c.queue.retain(|l| l.notice.id.as_deref() != Some(id)));
}

/// What the notices clicked asked of the app since the last call.
pub fn take_requests() -> Vec<Request> {
    with(|c| std::mem::take(&mut c.requests))
}

/// On the app's start: the context to wake, the app's own announcements and the feed.
pub fn start(ctx: &egui::Context) {
    with(|c| c.ctx = Some(ctx.clone()));
    for notice in announcements() {
        push(notice);
    }
    if std::env::var_os("BF_NO_FEED").is_none() {
        fetch_feed();
    }
}

/// The announcements this build carries.
fn announcements() -> Vec<Notice> {
    vec![
        Notice::new(Kind::Community, Text::key("notice-discord-title"))
            .body(Text::key("notice-discord-body"))
            .action(Text::key("notice-discord-action"), Action::Url(DISCORD_URL.to_owned()))
            .once("discord-invite")
            .sticky()
            .delay(2.5),
    ]
}

/// Draws the notices in the bottom right corner, the newest on top of the stack; called once per frame after the screen.
pub fn show(ctx: &egui::Context, t: &Translator) {
    let now = ctx.input(|i| i.time);
    let mut to_remember = Vec::new();
    let mut opened = Vec::new();
    let mut next_wake: Option<f64> = None;
    let mut animating = false;
    with(|c| {
        // the notices gone
        c.queue.retain(|l| {
            let gone = l.closing.is_some_and(|at| now - at >= FADE_OUT);
            if gone && !l.asked && let Some(id) = &l.notice.id {
                to_remember.push(id.clone());
            }
            !gone
        });
        let mut y = 16.0;
        let mut visible = 0;
        for live in c.queue.iter_mut() {
            let due = *live.due.get_or_insert(now + live.notice.delay);
            if now < due {
                next_wake = Some(next_wake.map_or(due, |w: f64| w.min(due)));
                continue;
            }
            if visible >= MAX_VISIBLE {
                break;
            }
            visible += 1;
            let shown = *live.shown.get_or_insert(now);
            if let (Some(seconds), None) = (live.notice.seconds, live.closing) {
                if now - shown >= seconds {
                    live.closing = Some(now);
                } else {
                    next_wake = Some(next_wake.map_or(shown + seconds, |w: f64| w.min(shown + seconds)));
                }
            }
            let appear = motion::ease_out(((now - shown) / FADE_IN).min(1.0) as f32);
            let vanish = live.closing.map_or(1.0, |at| (1.0 - (now - at) / FADE_OUT).max(0.0) as f32);
            if live.notice.progress.is_some() {
                next_wake = Some(next_wake.map_or(now + 0.2, |w: f64| w.min(now + 0.2)));
            }
            if appear < 1.0 || vanish < 1.0 {
                animating = true;
            }
            let slide = 24.0 * (1.0 - appear) + 24.0 * (1.0 - vanish);
            let outcome = draw(ctx, t, &live.notice, live.serial, egui::pos2(-16.0 + slide, -y), appear.min(vanish), live.seconds_left(now));
            y += outcome.height + 10.0;
            if outcome.closed && live.closing.is_none() {
                live.closing = Some(now);
            }
            if let Some(action) = outcome.clicked {
                live.closing.get_or_insert(now);
                match action {
                    Action::Url(url) => opened.push(url),
                    Action::App(request) => {
                        live.asked = true;
                        c.requests.push(request);
                    }
                }
            }
        }
        if !to_remember.is_empty() {
            let seen = c.seen.get_or_insert_with(load_seen);
            seen.extend(to_remember.iter().cloned());
            save_seen(seen);
        }
    });
    for url in opened {
        ctx.open_url(egui::OpenUrl::new_tab(url));
    }
    if animating {
        ctx.request_repaint();
    } else if let Some(at) = next_wake {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - now).max(0.0)));
    }
}

impl Live {
    /// The share of its time left, for the bar under a notice that goes away on its own.
    fn seconds_left(&self, now: f64) -> Option<f32> {
        let seconds = self.notice.seconds?;
        let shown = self.shown?;
        Some((1.0 - (now - shown) / seconds).clamp(0.0, 1.0) as f32)
    }
}

struct Outcome {
    height: f32,
    closed: bool,
    clicked: Option<Action>,
}

fn draw(ctx: &egui::Context, t: &Translator, notice: &Notice, serial: u64, offset: egui::Pos2, opacity: f32, left: Option<f32>) -> Outcome {
    let color = notice.kind.color();
    let mut closed = false;
    let mut clicked = None;
    let area = egui::Area::new(egui::Id::unique(("notice", serial)))
        .order(egui::Order::Tooltip)
        .anchor(egui::Align2::RIGHT_BOTTOM, offset.to_vec2())
        .show(ctx, |ui| {
            ui.set_opacity(opacity);
            let frame = egui::Frame::new()
                .fill(theme::PANEL_HIGH)
                .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.55)))
                .corner_radius(12)
                .inner_margin(egui::Margin { left: 18, right: 10, top: 12, bottom: 14 })
                .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(140) });
            let inner = frame.show(ui, |ui| {
                ui.set_width(WIDTH);
                ui.horizontal_top(|ui| {
                    let (badge, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                    let glyph = notice.icon.unwrap_or(notice.kind.glyph());
                    if !widgets::paint_icon_picture(ui.painter(), badge.shrink(2.0), glyph, color) {
                        ui.painter().rect_filled(badge, 9.0, color.gamma_multiply(0.22));
                        widgets::paint_glyph(ui.painter(), badge.shrink(7.0), glyph, color);
                    }
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.set_width(WIDTH - 34.0 - 6.0 - 38.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(egui::RichText::new(notice.title.resolve(t)).font(theme::bold(14.0)).color(theme::TEXT));
                        if let Some(body) = &notice.body {
                            ui.label(egui::RichText::new(body.resolve(t)).font(theme::regular(12.5)).color(theme::MUTED));
                        }
                        if let Some(progress) = &notice.progress {
                            let phase = progress.lock().map(|p| p.clone()).unwrap_or(Phase::Starting);
                            let (text, share) = phase_text(t, &phase);
                            ui.label(egui::RichText::new(text).font(theme::regular(12.5)).color(theme::MUTED));
                            ui.add(egui::ProgressBar::new(share.unwrap_or(0.0)).desired_height(6.0).fill(color));
                        }
                        if let Some((label, action)) = &notice.action {
                            ui.add_space(6.0);
                            if action_button(ui, &label.resolve(t), color).clicked() {
                                clicked = Some(action.clone());
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        if widgets::close_button(ui) {
                            closed = true;
                        }
                    });
                });
            });
            // a stripe of the kind's color down the left edge, and the time left along the bottom
            let rect = inner.response.rect;
            let stripe = egui::Rect::from_min_max(rect.left_top() + egui::vec2(0.0, 0.0), egui::pos2(rect.left() + 4.0, rect.bottom()));
            ui.painter().rect_filled(stripe, egui::CornerRadius { nw: 12, sw: 12, ne: 0, se: 0 }, color);
            if let Some(left) = left {
                let bar = egui::Rect::from_min_max(egui::pos2(rect.left() + 12.0, rect.bottom() - 4.0), egui::pos2(rect.left() + 12.0 + (rect.width() - 24.0) * left, rect.bottom() - 2.0));
                ui.painter().rect_filled(bar, 1.0, color.gamma_multiply(0.6));
            }
        });
    Outcome { height: area.response.rect.height(), closed, clicked }
}

fn action_button(ui: &mut egui::Ui, text: &str, color: egui::Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::bold(12.5), egui::Color32::WHITE);
    let size = galley.size() + egui::vec2(28.0, 12.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    ui.painter().rect_filled(rect, 8.0, motion::mix(color, color.gamma_multiply(1.25), hover));
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, egui::Color32::WHITE);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// --- the feed ---

/// `notices.json`: `{ "notices": [ ... ] }`.
#[derive(Deserialize, Default)]
struct Feed {
    #[serde(default)]
    notices: Vec<FeedNotice>,
}

#[derive(Deserialize)]
struct FeedNotice {
    id: String,
    #[serde(default)]
    kind: String,
    title: Localized,
    #[serde(default)]
    body: Option<Localized>,
    #[serde(default)]
    action: Option<FeedAction>,
    /// Seconds on screen; absent, it stays until closed.
    #[serde(default)]
    seconds: Option<f64>,
    #[serde(default)]
    delay: Option<f64>,
    /// `YYYY-MM-DD`, inclusive.
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    until: Option<String>,
    /// Versions of the app it is for (`0.2.35`), inclusive.
    #[serde(default)]
    min_version: Option<String>,
    #[serde(default)]
    max_version: Option<String>,
    /// `desktop` or `web`; absent, both.
    #[serde(default)]
    platform: Option<String>,
}

#[derive(Deserialize)]
struct FeedAction {
    label: Localized,
    url: String,
}

/// A text by locale (`{"pt-BR": "..."}`), or one text for every locale.
#[derive(Deserialize)]
#[serde(untagged)]
enum Localized {
    One(String),
    ByLocale(std::collections::BTreeMap<String, String>),
}

impl Localized {
    fn pick(&self, locale: &str) -> Option<String> {
        match self {
            Localized::One(text) => Some(text.clone()),
            Localized::ByLocale(map) => map.get(locale).or_else(|| map.get(brasfoot_i18n::DEFAULT_LOCALE)).or_else(|| map.values().next()).cloned(),
        }
    }
}

fn fetch_feed() {
    let request = ehttp::Request::get(FEED_URL);
    ehttp::fetch(request, |result| {
        let Ok(response) = result else { return };
        if !response.ok {
            return;
        }
        for notice in parse_feed(&response.bytes, brasfoot_i18n::DEFAULT_LOCALE, today(), current_version()) {
            push(notice);
        }
    });
}

/// The notices of a feed that are for this build today.
fn parse_feed(bytes: &[u8], locale: &str, today: i64, version: (u32, u32, u32)) -> Vec<Notice> {
    let Ok(feed) = serde_json::from_slice::<Feed>(bytes) else { return Vec::new() };
    let platform = if cfg!(target_arch = "wasm32") { "web" } else { "desktop" };
    feed.notices
        .into_iter()
        .filter(|n| n.from.as_deref().and_then(parse_date).is_none_or(|d| today >= d))
        .filter(|n| n.until.as_deref().and_then(parse_date).is_none_or(|d| today <= d))
        .filter(|n| n.min_version.as_deref().and_then(parse_version).is_none_or(|v| version >= v))
        .filter(|n| n.max_version.as_deref().and_then(parse_version).is_none_or(|v| version <= v))
        .filter(|n| n.platform.as_deref().is_none_or(|p| p == platform))
        .filter_map(|n| {
            let mut notice = Notice::new(Kind::parse(&n.kind), Text::Plain(n.title.pick(locale)?)).once(&format!("feed:{}", n.id));
            notice.seconds = n.seconds;
            notice.delay = n.delay.unwrap_or(1.0);
            if let Some(body) = n.body.and_then(|b| b.pick(locale)) {
                notice.body = Some(Text::Plain(body));
            }
            if let Some(action) = n.action
                && let Some(label) = action.label.pick(locale)
            {
                notice.action = Some((Text::Plain(label), Action::Url(action.url)));
            }
            Some(notice)
        })
        .collect()
}

fn current_version() -> (u32, u32, u32) {
    parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}

fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok());
    Some((parts.next()??, parts.next()??, parts.next().flatten().unwrap_or(0)))
}

/// Days since 1970-01-01 of a `YYYY-MM-DD`.
fn parse_date(text: &str) -> Option<i64> {
    let mut parts = text.trim().split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // days from civil (Howard Hinnant's algorithm)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

fn today() -> i64 {
    web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_secs() as i64 / 86_400).unwrap_or(0)
}

// --- the ids seen ---

#[derive(serde::Serialize, Deserialize, Default)]
struct Seen {
    seen: Vec<String>,
}

#[cfg(not(target_arch = "wasm32"))]
fn seen_path() -> std::path::PathBuf {
    crate::game_files::data_dir().join("notices.json")
}

#[cfg(target_arch = "wasm32")]
const SEEN_KEY: &str = "brasfoot-next-notices";

fn load_seen() -> HashSet<String> {
    // tests and screenshots: nothing remembered, nothing written
    if cfg!(test) || std::env::var_os("BF_SCREENSHOT").is_some() {
        return HashSet::new();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let text = std::fs::read_to_string(seen_path()).ok();
    #[cfg(target_arch = "wasm32")]
    let text = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(SEEN_KEY).ok().flatten());
    text.and_then(|t| serde_json::from_str::<Seen>(&t).ok()).map(|s| s.seen.into_iter().collect()).unwrap_or_default()
}

fn save_seen(seen: &HashSet<String>) {
    if cfg!(test) || std::env::var_os("BF_SCREENSHOT").is_some() {
        return;
    }
    let mut list: Vec<String> = seen.iter().cloned().collect();
    list.sort();
    let Ok(text) = serde_json::to_string(&Seen { seen: list }) else { return };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = seen_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, text);
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(SEEN_KEY, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"{"notices":[
        {"id":"a","kind":"warning","title":{"pt-BR":"Manutenção"},"body":"Texto","until":"2026-12-31"},
        {"id":"old","title":"Passou","until":"2026-01-01"},
        {"id":"new","title":"Nova versão","min_version":"9.0.0"},
        {"id":"link","title":"Fórum","action":{"label":"Abrir","url":"https://example.org"},"seconds":8}
    ]}"#;

    #[test]
    fn the_feed_keeps_what_is_for_this_build_today() {
        let today = parse_date("2026-12-06").unwrap();
        let notices = parse_feed(FEED.as_bytes(), "pt-BR", today, (0, 2, 35));
        assert_eq!(notices.len(), 2);
        assert_eq!(notices[0].kind, Kind::Warning);
        assert_eq!(notices[0].title, Text::Plain("Manutenção".into()));
        assert_eq!(notices[0].seconds, None);
        assert_eq!(notices[0].id.as_deref(), Some("feed:a"));
        assert_eq!(notices[1].action, Some((Text::Plain("Abrir".into()), Action::Url("https://example.org".into()))));
        assert_eq!(notices[1].seconds, Some(8.0));
    }

    #[test]
    fn a_broken_feed_gives_nothing() {
        assert!(parse_feed(b"not json", "pt-BR", 0, (0, 0, 0)).is_empty());
    }

    #[test]
    fn a_notice_takes_the_place_of_the_one_about_the_same() {
        push(Notice::new(Kind::Info, Text::key("first")).about("the-same"));
        push(Notice::new(Kind::Info, Text::key("second")).about("the-same"));
        let titles = with(|c| c.queue.iter().filter(|l| l.notice.topic == Some("the-same")).map(|l| l.notice.title.clone()).collect::<Vec<_>>());
        assert_eq!(titles, [Text::key("second")]);
    }

    #[test]
    fn dates_count_days_from_1970() {
        assert_eq!(parse_date("1970-01-01"), Some(0));
        assert_eq!(parse_date("2000-03-01"), Some(11_017));
        assert_eq!(parse_date("2026-13-01"), None);
    }
}
