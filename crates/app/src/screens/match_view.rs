//! The match on top of the round screen, drawn. While it is played: a pitch where the ball goes
//! where the play is (the side with the ball by the possession, the shots and the events the
//! screen has reached), with the players passing it. Once the round is over: the players'
//! ratings, as the line-ups of the round results (`a.hk`: `hk.Lr`, `hk.Ls`, `F.gk()`).
//!
//! The pitch is the app's own: the original shows no play. It reads the match and never
//! touches the game's random numbers; its choices come from a hash of the match and the minute.

use std::collections::{HashSet, VecDeque};

use brasfoot_engine::simulate::event_kind;
use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::{MatchId, PlayerId};
use brasfoot_model::saved::{Match, MatchEvent};
use brasfoot_model::world::World;
use brasfoot_simulation::human::substitutions::match_grid;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, pos2, vec2};

use crate::game_files::GameFiles;
use crate::screens::pitch::PITCH_SLOTS;
use crate::screens::round::{event_text, paint_event_icon};
use crate::screens::widgets;
use crate::{format, theme};

/// `MatchEvent::detail` of a goal.
pub const OWN_GOAL: i32 = 2;
const PENALTY: i32 = 3;
const FREE_KICK: i32 = 4;

/// A point of the pitch: x from the home goal (0) to the away goal (1), y from the top (0) to
/// the bottom (1). The home side attacks to the right.
type Spot = Pos2;

/// A side and one of its players.
type Holder = (usize, PlayerId);

#[derive(Clone, Copy, PartialEq)]
enum Move {
    /// The ball travels to a team mate, who runs to meet it.
    Pass,
    /// The player runs with it.
    Carry,
    /// A shot: fast and straight.
    Shot,
    /// The ball stays (a whistle, the ball in the net).
    Hold,
    /// The ball is put somewhere else at once (the kick-off, a goal kick).
    Place,
}

struct Segment {
    to: Spot,
    seconds: f32,
    kind: Move,
    /// Who has the ball once it gets there.
    holder: Option<Holder>,
    /// The side with the ball during the move.
    team: usize,
    /// The receiver's name shows when he gets it.
    show_name: bool,
}

struct Caption {
    at: f32,
    seconds: f32,
    text: String,
    /// A goal: "GOL!" over the pitch, the event under it.
    goal: bool,
}

/// The players on the pitch now, by side: who and the place (1 to 25).
struct Sides([Vec<(PlayerId, usize)>; 2]);

impl Sides {
    fn of(world: &World, m: MatchId) -> Sides {
        let side = |s: usize| {
            let grid = match_grid(world, m, s);
            (1..=25).filter_map(|slot| grid.places[slot].map(|p| (p, slot))).collect()
        };
        Sides([side(0), side(1)])
    }

    fn slot(&self, side: usize, p: PlayerId) -> Option<usize> {
        self.0[side].iter().find(|(q, _)| *q == p).map(|&(_, s)| s)
    }

    fn keeper(&self, side: usize) -> Option<PlayerId> {
        self.0[side].iter().min_by_key(|(_, s)| *s).map(|&(p, _)| p)
    }
}

/// Small random numbers of the drawing only: SplitMix64 on the match and the minute.
struct Dice(u64);

impl Dice {
    fn new(m: MatchId, half: i32, minute: i32) -> Dice {
        Dice((m.0 as u64) << 20 ^ (half as u64) << 10 ^ minute as u64)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }
}

/// Where a place of the line-up stands: its depth from the own goal (0 to 1) and its side
/// (0 left, 1 right, as the player looks at the other goal), from the line-up pitch.
fn place(slot: usize) -> (f32, f32) {
    let (x, y) = PITCH_SLOTS[slot];
    (1.0 - (y + 25.0) / 650.0, (x + 30.0) / 434.0)
}

/// A side's x for its own progress (0 at its goal, 1 at the other).
fn along(side: usize, progress: f32) -> f32 {
    if side == 0 { progress } else { 1.0 - progress }
}

fn progress_of(side: usize, x: f32) -> f32 {
    if side == 0 { x } else { 1.0 - x }
}

/// Where a player stands with the ball at `ball`: the block goes up when its side pushes and
/// back when it defends, and leans towards the ball.
fn shape(side: usize, slot: usize, ball: Spot, team: usize) -> Spot {
    let (depth, left) = place(slot);
    let push = ((progress_of(side, ball.x) - 0.15) / 0.7).clamp(0.0, 1.0);
    let defend = 0.04 + depth * 0.38;
    let attack = 0.12 + depth * 0.78;
    let mut d = defend + (attack - defend) * push;
    if side == team {
        d += 0.03 * depth;
    }
    let mut y = if side == 0 { left } else { 1.0 - left };
    y += (ball.y - y) * 0.2 * (depth * 3.0).min(1.0);
    pos2(along(side, d.clamp(0.03, 0.97)), y.clamp(0.05, 0.95))
}

fn ease_out(u: f32) -> f32 {
    1.0 - (1.0 - u) * (1.0 - u)
}

/// The play on the pitch of one match.
pub struct PitchPlay {
    game_match: MatchId,
    /// The minute last planned: (half, minute).
    key: Option<(i32, i32)>,
    clock: f32,
    /// The events already shown (indexes into the match's events).
    seen: HashSet<usize>,
    shots: [i32; 2],
    on_target: [i32; 2],
    from: Spot,
    started_at: f32,
    queue: VecDeque<Segment>,
    holder: Option<Holder>,
    team: usize,
    captions: Vec<Caption>,
    /// The holder whose name shows, and until when.
    named: Option<(PlayerId, f32)>,
    /// Goals the screen has reached that the pitch has not scored yet: the event, its side and
    /// when the ball goes in. The score waits for them.
    pending: Vec<(usize, usize, f32)>,
    /// The seconds the notice that the sides changed ends still has.
    notice: f32,
    /// The narration so far, a line a minute at most.
    told: Vec<Told>,
    /// The penalties waiting on the spot for their result ([`Live::held`]).
    held: Vec<usize>,
}

/// A line of the narration that was on screen: its half and minute, the side with the ball and
/// which of [`PLAYS`].
struct Told {
    at: (i32, i32),
    team: usize,
    play: usize,
}

/// The lines on the play, from the own goal to the other.
const PLAYS: [&str; 4] = ["match-view-defending", "match-view-midfield", "match-view-attacking", "match-view-danger"];

/// The seconds the notice of the second half stays, whatever the round's speed.
const NOTICE: f32 = 3.0;

/// What the round screen says about the match this frame.
pub struct Live {
    /// The round goes on: not paused, no window over it.
    pub running: bool,
    /// The clock of the screen: (half, minute).
    pub minute: (i32, i32),
    /// The minutes go on (not half time, not over).
    pub playing: bool,
    /// The match is played minute by minute (a human club's), so its numbers grow live.
    pub live_numbers: bool,
    /// How much faster than real time the play runs (the screen's speed).
    pub speed: f32,
    /// The penalties whose result was not told yet (indexes into the match's events): the ball
    /// waits on the spot, whoever takes it.
    pub held: Vec<usize>,
    /// The width the score takes on the pitch's top left corner; 0 when it is over the pitch.
    pub board: f32,
}

impl PitchPlay {
    pub fn new(m: MatchId) -> PitchPlay {
        PitchPlay {
            game_match: m,
            key: None,
            clock: 0.0,
            seen: HashSet::new(),
            shots: [0; 2],
            on_target: [0; 2],
            from: pos2(0.5, 0.5),
            started_at: 0.0,
            queue: VecDeque::new(),
            holder: None,
            team: 0,
            captions: Vec::new(),
            named: None,
            pending: Vec::new(),
            notice: 0.0,
            told: Vec::new(),
            held: Vec::new(),
        }
    }

    /// How visible the notice that the sides changed ends is (0 to 1). A goal goes over it.
    pub fn change_of_ends(&self) -> f32 {
        if self.captions.iter().any(|c| c.goal && c.at <= self.clock) { 0.0 } else { (self.notice / 0.3).clamp(0.0, 1.0) }
    }

    pub fn game_match(&self) -> MatchId {
        self.game_match
    }

    /// The goals of each side the pitch has not scored yet.
    pub fn goals_to_come(&self) -> [i32; 2] {
        let mut goals = [0; 2];
        for &(_, side, _) in &self.pending {
            goals[side] += 1;
        }
        goals
    }

    /// Whether an event waits for the pitch (a goal not in yet).
    pub fn waits(&self, event: usize) -> bool {
        self.pending.iter().any(|&(e, _, _)| e == event)
    }

    /// Where the queue ends: the time and the ball.
    fn end(&self) -> (f32, Spot) {
        let mut at = self.started_at;
        let mut spot = self.from;
        for s in &self.queue {
            at += s.seconds;
            spot = s.to;
        }
        (at, spot)
    }

    fn busy_for(&self) -> f32 {
        (self.end().0 - self.clock).max(0.0)
    }

    fn push(&mut self, segment: Segment) {
        if self.queue.is_empty() && self.started_at < self.clock {
            self.started_at = self.clock;
        }
        self.queue.push_back(segment);
    }

    /// Stops what is going on where the ball is now: a player with it keeps it, a ball in the
    /// air is nobody's.
    fn cut(&mut self) {
        let (ball, team) = self.ball();
        if let Some(s) = self.queue.front() {
            self.holder = if matches!(s.kind, Move::Carry | Move::Hold | Move::Place) { s.holder } else { None };
        }
        self.from = ball;
        self.team = team;
        self.queue.clear();
        self.started_at = self.clock;
    }

    /// The ball now and the side that has it.
    fn ball(&self) -> (Spot, usize) {
        match self.queue.front() {
            Some(s) => {
                let u = if s.seconds <= 0.0 { 1.0 } else { ((self.clock - self.started_at) / s.seconds).clamp(0.0, 1.0) };
                let u = match s.kind {
                    Move::Pass => ease_out(u),
                    Move::Hold => 0.0,
                    Move::Place => 1.0,
                    _ => u,
                };
                (self.from + (s.to - self.from) * u, s.team)
            }
            None => (self.from, self.team),
        }
    }

    fn caption(&mut self, text: String, seconds: f32, goal: bool) {
        let at = self.end().0.max(self.clock);
        self.captions.push(Caption { at, seconds, text, goal });
    }

    /// The team mate nearest to `to` once the ball is there, but the one passing.
    fn receiver(&self, sides: &Sides, side: usize, to: Spot, but: Option<PlayerId>) -> Option<PlayerId> {
        sides.0[side]
            .iter()
            .filter(|(p, slot)| Some(*p) != but && *slot != 1)
            .min_by(|a, b| {
                let da = shape(side, a.1, to, side).distance(to);
                let db = shape(side, b.1, to, side).distance(to);
                da.total_cmp(&db)
            })
            .map(|&(p, _)| p)
    }

    fn last_holder(&self) -> Option<Holder> {
        self.queue.iter().rev().find_map(|s| s.holder).or(self.holder)
    }

    /// A pass to whoever is nearest a point of `side`'s progress.
    fn pass_to(&mut self, sides: &Sides, side: usize, progress: f32, y: f32, show_name: bool, who: Option<PlayerId>) {
        let to = pos2(along(side, progress.clamp(0.03, 0.97)), y.clamp(0.06, 0.94));
        let but = self.last_holder().map(|h| h.1);
        let Some(p) = who.or_else(|| self.receiver(sides, side, to, but)) else { return };
        let from = self.end().1;
        let seconds = (0.35 + from.distance(to) * 1.4).clamp(0.4, 1.1);
        self.push(Segment { to, seconds, kind: Move::Pass, holder: Some((side, p)), team: side, show_name });
    }

    fn carry(&mut self, side: usize, by: f32, y: f32) {
        let Some(h) = self.last_holder().filter(|h| h.0 == side) else { return };
        let from = self.end().1;
        let to = pos2(along(side, (progress_of(side, from.x) + by).clamp(0.05, 0.9)), y.clamp(0.06, 0.94));
        self.push(Segment { to, seconds: 0.7, kind: Move::Carry, holder: Some(h), team: side, show_name: false });
    }

    fn hold(&mut self, seconds: f32) {
        let (_, to) = self.end();
        let team = self.queue.back().map(|s| s.team).unwrap_or(self.team);
        let holder = self.last_holder();
        self.push(Segment { to, seconds, kind: Move::Hold, holder, team, show_name: false });
    }

    fn place(&mut self, to: Spot, holder: Option<Holder>, team: usize) {
        self.push(Segment { to, seconds: 0.05, kind: Move::Place, holder, team, show_name: false });
    }

    /// The ball changes sides where it is: the nearest player of `side` wins it.
    fn win_ball(&mut self, sides: &Sides, side: usize) {
        if self.queue.back().map(|s| s.team).unwrap_or(self.team) == side {
            return;
        }
        let (_, at) = self.end();
        if let Some(p) = self.receiver(sides, side, at, None) {
            let to = pos2(at.x + if side == 0 { 0.03 } else { -0.03 }, at.y);
            self.push(Segment { to, seconds: 0.45, kind: Move::Pass, holder: Some((side, p)), team: side, show_name: false });
        }
    }

    /// A minute of passes of the side with the ball, without a shot.
    fn passes(&mut self, sides: &Sides, side: usize, dice: &mut Dice) {
        self.win_ball(sides, side);
        let count = 2 + (dice.next() % 2) as usize;
        for _ in 0..count {
            let (_, at) = self.end();
            let progress = progress_of(side, at.x) + dice.range(-0.1, 0.2);
            let y = at.y + dice.range(-0.32, 0.32);
            if dice.unit() < 0.25 {
                self.carry(side, dice.range(0.04, 0.1), at.y + dice.range(-0.08, 0.08));
            }
            let show = dice.unit() < 0.45;
            self.pass_to(sides, side, progress.clamp(0.12, 0.8), y, show, None);
        }
    }

    /// The build-up of a chance: up to the edge of the box, the last pass to the shooter.
    fn build_up(&mut self, sides: &Sides, side: usize, shooter: Option<PlayerId>, helper: Option<PlayerId>, dice: &mut Dice) {
        self.win_ball(sides, side);
        let (_, at) = self.end();
        if progress_of(side, at.x) < 0.45 {
            self.pass_to(sides, side, dice.range(0.5, 0.62), dice.range(0.2, 0.8), false, None);
        }
        let helper = helper.filter(|&p| sides.slot(side, p).is_some() && Some(p) != shooter);
        self.pass_to(sides, side, dice.range(0.68, 0.78), dice.range(0.15, 0.85), true, helper);
        let shooter = shooter.filter(|&p| sides.slot(side, p).is_some());
        self.pass_to(sides, side, dice.range(0.82, 0.88), dice.range(0.32, 0.68), true, shooter);
    }

    /// The shot at the other goal: in, saved by the keeper or wide.
    fn shot(&mut self, sides: &Sides, side: usize, outcome: Outcome, dice: &mut Dice) {
        let other = 1 - side;
        let goal_x = along(side, 1.0);
        let beyond = if side == 0 { 0.012 } else { -0.012 };
        match outcome {
            Outcome::Goal => {
                let to = pos2(goal_x + beyond, 0.5 + dice.range(-0.045, 0.045));
                self.push(Segment { to, seconds: 0.35, kind: Move::Shot, holder: None, team: side, show_name: false });
                self.hold(1.6);
                let kicker = sides.0[other].iter().max_by_key(|(_, s)| *s).map(|&(p, _)| (other, p));
                self.place(pos2(0.5, 0.5), kicker, other);
                self.hold(0.5);
            }
            Outcome::Saved => {
                let to = pos2(along(side, 0.965), 0.5 + dice.range(-0.06, 0.06));
                let keeper = sides.keeper(other).map(|p| (other, p));
                self.push(Segment { to, seconds: 0.4, kind: Move::Shot, holder: keeper, team: other, show_name: false });
                self.hold(0.6);
            }
            Outcome::Wide => {
                let up = if dice.unit() < 0.5 { -1.0 } else { 1.0 };
                let to = pos2(goal_x + beyond * 2.5, 0.5 + up * dice.range(0.1, 0.2));
                self.push(Segment { to, seconds: 0.4, kind: Move::Shot, holder: None, team: side, show_name: false });
                self.hold(0.6);
                let keeper = sides.keeper(other).map(|p| (other, p));
                self.place(pos2(along(other, 0.06), 0.5), keeper, other);
                self.hold(0.3);
            }
        }
    }

    /// The kick an event tells: the ball is in 0.35 after the shot starts, and the score waits for it.
    fn kick(&mut self, t: &Translator, world: &World, sides: &Sides, (i, e): (usize, &MatchEvent), side: usize, dice: &mut Dice) {
        let outcome = outcome_of(e);
        let shot_at = self.end().0.max(self.clock);
        let goal = matches!(outcome, Outcome::Goal);
        self.shot(sides, side, outcome, dice);
        if goal {
            self.captions.push(Caption { at: shot_at + 0.35, seconds: 2.2, text: event_text(t, world, e), goal: true });
            self.pending.push((i, side, shot_at + 0.35));
        } else {
            self.captions.push(Caption { at: shot_at + 0.3, seconds: 2.0, text: event_text(t, world, e), goal: false });
        }
    }

    /// A penalty: the taker runs to the spot with the ball.
    fn run_to_spot(&mut self, t: &Translator, sides: &Sides, side: usize, taker: Option<PlayerId>) {
        let spot = pos2(along(side, 0.885), 0.5);
        self.win_ball(sides, side);
        self.caption(t.text("match-view-penalty", None), 1.6, false);
        let taker = taker.filter(|&p| sides.slot(side, p).is_some()).or_else(|| self.receiver(sides, side, spot, None));
        if let Some(p) = taker {
            self.push(Segment { to: spot, seconds: 0.7, kind: Move::Carry, holder: Some((side, p)), team: side, show_name: true });
        }
    }

    /// The penalties the round's windows tell: the ball goes to the spot and waits there, and the
    /// kick is taken when its result is told.
    fn penalties(&mut self, t: &Translator, world: &World, g: &Match, sides: &Sides, live: &Live) {
        let side_of = |e: &MatchEvent| [g.home, g.away].iter().position(|&c| c.is_some() && c == e.club);
        let mut dice = Dice::new(self.game_match, live.minute.0, live.minute.1);
        for i in std::mem::replace(&mut self.held, live.held.clone()) {
            let Some(e) = g.events.get(i).filter(|_| !live.held.contains(&i) && self.seen.insert(i)) else { continue };
            let Some(side) = side_of(e) else { continue };
            self.cut();
            let taker = e.player.filter(|&p| sides.slot(side, p).is_some()).map(|p| (side, p));
            self.place(pos2(along(side, 0.885), 0.5), taker, side);
            self.kick(t, world, sides, (i, e), side, &mut dice);
            // counted here: the next minute has no shot of it left to show
            for (now, before) in [(&g.shots, &mut self.shots), (&g.shots_on_target, &mut self.on_target)] {
                *before = [now.first().copied().unwrap_or(0), now.get(1).copied().unwrap_or(0)];
            }
        }
    }

    /// The minute the screen just reached: its events, its shots, or passes.
    fn plan(&mut self, t: &Translator, world: &World, g: &Match, sides: &Sides, live: &Live) {
        let (h, a) = (g.home, g.away);
        let side_of = |club| if Some(club) == h { Some(0) } else if Some(club) == a { Some(1) } else { None };
        let (half, minute) = live.minute;
        let mut dice = Dice::new(self.game_match, half, minute);
        if self.key.is_none() {
            // opened in the middle of a match: what was shown is not played again
            self.seen = g.events.iter().enumerate().filter(|(i, e)| e.done && !live.held.contains(i)).map(|(i, _)| i).collect();
            self.shots = [g.shots.first().copied().unwrap_or(0), g.shots.get(1).copied().unwrap_or(0)];
            self.on_target = [g.shots_on_target.first().copied().unwrap_or(0), g.shots_on_target.get(1).copied().unwrap_or(0)];
            return;
        }
        // the kick-off of a half
        if minute == 0 {
            self.cut();
            let side = if half == 2 { 1 } else { 0 };
            let kicker = sides.0[side].iter().max_by_key(|(_, s)| *s).map(|&(p, _)| (side, p));
            self.place(pos2(0.5, 0.5), kicker, side);
            self.hold(0.6);
            return;
        }
        let fresh: Vec<usize> = (0..g.events.len()).filter(|&i| g.events[i].done && !self.seen.contains(&i) && !live.held.contains(&i)).collect();
        self.seen.extend(fresh.iter().copied());
        let assist = |e: &MatchEvent| g.events.iter().find(|x| x.kind == event_kind::ASSIST && x.club == e.club && x.half == e.half && x.minute == e.minute).and_then(|x| x.player);
        let mut chances = 0;
        let mut goals = [0; 2];
        let mut missed = [0; 2];
        for &i in &fresh {
            let e = &g.events[i];
            let Some(side) = e.club.and_then(side_of) else { continue };
            match e.kind {
                event_kind::GOAL | event_kind::MISSED_PENALTY => {
                    if chances == 0 {
                        self.cut();
                    }
                    chances += 1;
                    let scored = e.kind == event_kind::GOAL;
                    if scored {
                        goals[side] += 1;
                    } else {
                        missed[side] += 1;
                    }
                    let shooter = e.player.filter(|_| !(scored && e.detail == OWN_GOAL));
                    if e.detail == PENALTY || !scored {
                        self.run_to_spot(t, sides, side, shooter);
                        self.hold(0.9);
                    } else if e.detail == FREE_KICK {
                        self.win_ball(sides, side);
                        self.caption(t.text("match-view-free-kick", None), 1.6, false);
                        let spot = pos2(along(side, dice.range(0.72, 0.78)), dice.range(0.3, 0.7));
                        let taker = shooter.filter(|&p| sides.slot(side, p).is_some()).or_else(|| self.receiver(sides, side, spot, None));
                        self.place(spot, taker.map(|p| (side, p)), side);
                        self.hold(1.0);
                    } else {
                        self.build_up(sides, side, shooter, assist(e), &mut dice);
                    }
                    self.kick(t, world, sides, (i, e), side, &mut dice);
                }
                event_kind::ASSIST => {}
                _ => self.caption(event_text(t, world, e), 2.0, false),
            }
        }
        // the shots of the minute that were not goals
        let mut shots = [0; 2];
        let mut saved = [0; 2];
        for side in 0..2 {
            let total = g.shots.get(side).copied().unwrap_or(0);
            let on = g.shots_on_target.get(side).copied().unwrap_or(0);
            if live.live_numbers {
                shots[side] = (total - self.shots[side] - goals[side] - missed[side]).max(0);
                saved[side] = (on - self.on_target[side] - goals[side]).clamp(0, shots[side]);
            } else {
                // played before: its shots spread over the minutes
                let goals_total = if side == 0 { g.home_goals } else { g.away_goals };
                let rest = (total - goals_total).max(0) as f32;
                if dice.unit() < rest / 95.0 {
                    shots[side] = 1;
                    let on_rest = (on - goals_total).max(0) as f32;
                    saved[side] = (dice.unit() < on_rest / rest.max(1.0)) as i32;
                }
            }
            self.shots[side] = total;
            self.on_target[side] = on;
        }
        // a penalty being told keeps the ball on the spot
        if chances > 0 || !live.held.is_empty() {
            return;
        }
        // a chance, when the play is free for it
        if self.busy_for() < 0.4 {
            for side in 0..2 {
                if shots[side] > 0 {
                    let shooter = sides.0[side].iter().filter(|(_, s)| *s >= 10).nth((dice.next() % 6) as usize).map(|&(p, _)| p);
                    self.build_up(sides, side, shooter, None, &mut dice);
                    let name = shooter.map(|p| world.player(p).name.clone()).unwrap_or_default();
                    let outcome = if saved[side] > 0 { Outcome::Saved } else { Outcome::Wide };
                    let text = match outcome {
                        Outcome::Saved => {
                            let keeper = sides.keeper(1 - side).map(|p| world.player(p).name.clone()).unwrap_or_default();
                            t.text("match-view-save", Some(&args([("player", keeper)])))
                        }
                        _ => t.text("match-view-wide", Some(&args([("player", name)]))),
                    };
                    let at = self.end().0;
                    self.shot(sides, side, outcome, &mut dice);
                    self.captions.push(Caption { at: at + 0.3, seconds: 1.8, text, goal: false });
                    return;
                }
            }
        }
        // a minute of passes, by the possession
        if self.busy_for() < 0.3 {
            let home_share = g.possession.first().copied().unwrap_or(50) as f32 / 100.0;
            let side = if dice.unit() < home_share { 0 } else { 1 };
            self.passes(sides, side, &mut dice);
        }
    }

    /// The frame's time and the minute the screen just reached. Runs before anything shows the
    /// score: a goal of the new minute is pending from the frame it comes in, so the score never
    /// shows it before the ball is in.
    pub fn step(&mut self, ctx: &egui::Context, t: &Translator, world: &World, live: &Live) {
        if live.running {
            let seconds = ctx.input(|i| i.stable_dt).min(0.1);
            self.clock += seconds * live.speed;
            self.notice = (self.notice - seconds).max(0.0);
            ctx.request_repaint();
        }
        let g = world.game_match(self.game_match);
        if g.home.is_some() && g.away.is_some() && live.playing && self.key != Some(live.minute) {
            if live.minute.0 == 2 && self.key.is_some_and(|(half, _)| half == 1) {
                self.notice = NOTICE;
            }
            let sides = Sides::of(world, self.game_match);
            self.plan(t, world, g, &sides, live);
            self.key = Some(live.minute);
        }
        if self.held != live.held {
            let sides = Sides::of(world, self.game_match);
            if let Some(e) = live.held.iter().find(|i| !self.held.contains(i)).and_then(|&i| g.events.get(i))
                && let Some(side) = [g.home, g.away].iter().position(|&c| c.is_some() && c == e.club)
                && self.pending.is_empty()
            {
                self.cut();
                self.run_to_spot(t, &sides, side, e.player);
            }
            self.penalties(t, world, g, &sides, live);
        }
        self.advance();
        if live.running {
            self.tell(live);
        }
    }

    /// The side with the ball and which of [`PLAYS`] it is at.
    fn now(&self) -> (usize, usize) {
        let (ball, team) = self.ball();
        let progress = progress_of(team, ball.x);
        let play = if progress > 0.8 && (ball.y - 0.5).abs() < 0.32 {
            3
        } else if progress > 0.62 {
            2
        } else if progress > 0.36 {
            1
        } else {
            0
        };
        (team, play)
    }

    /// Keeps the line on screen: of each minute the one nearest to a goal, and none that says
    /// the same as the one before.
    fn tell(&mut self, live: &Live) {
        if !live.playing || live.minute.1 == 0 {
            return;
        }
        let (team, play) = self.now();
        let line = Told { at: live.minute, team, play };
        let same = |a: &Told, b: &Told| (a.team, a.play) == (b.team, b.play);
        let count = self.told.len();
        match self.told.last() {
            Some(last) if last.at == line.at => {
                if play > last.play && !(count > 1 && same(&self.told[count - 2], &line)) {
                    self.told[count - 1] = line;
                }
            }
            Some(last) if same(last, &line) => {}
            _ => self.told.push(line),
        }
    }

    /// The narration so far, in order: the half and minute, the side and the catalog key.
    pub fn told(&self) -> impl Iterator<Item = ((i32, i32), usize, &'static str)> + '_ {
        self.told.iter().map(|l| (l.at, l.team, PLAYS[l.play]))
    }

    /// The segments done by now.
    fn advance(&mut self) {
        while let Some(s) = self.queue.front() {
            if self.clock < self.started_at + s.seconds {
                break;
            }
            self.started_at += s.seconds;
            self.from = s.to;
            self.team = s.team;
            self.holder = s.holder;
            if s.show_name
                && let Some((_, p)) = s.holder
            {
                self.named = Some((p, self.clock + 1.3));
            }
            self.queue.pop_front();
        }
        if self.queue.is_empty() && self.started_at < self.clock {
            self.started_at = self.clock;
        }
        self.captions.retain(|c| c.at + c.seconds > self.clock);
        self.pending.retain(|&(_, _, at)| at > self.clock);
    }
}

#[derive(Clone, Copy)]
enum Outcome {
    Goal,
    Saved,
    Wide,
}

/// How the kick of a goal or of a missed penalty ends.
fn outcome_of(e: &MatchEvent) -> Outcome {
    if e.kind == event_kind::GOAL {
        Outcome::Goal
    } else if e.other_player.is_some() {
        Outcome::Saved
    } else {
        Outcome::Wide
    }
}

/// The colors of the two sides on the pitch (one theme: not the clubs' colors).
pub const SIDE_COLORS: [Color32; 2] = [theme::MATCH_HOME, theme::MATCH_AWAY];

/// The pitch across: the home goal on the left.
fn paint_field(p: &egui::Painter, rect: Rect, field: Rect) {
    p.rect_filled(rect, 10.0, theme::PITCH_DARK);
    let stripes = 14;
    let w = field.width() / stripes as f32;
    for i in (0..stripes).step_by(2) {
        p.rect_filled(Rect::from_min_size(pos2(field.left() + i as f32 * w, rect.top() + 4.0), vec2(w, rect.height() - 8.0)), 0.0, theme::PITCH_LIGHT);
    }
    let line = Stroke::new(1.5, Color32::from_white_alpha(130));
    p.rect_stroke(field, 1.0, line, egui::StrokeKind::Middle);
    p.line_segment([field.center_top(), field.center_bottom()], line);
    p.circle_stroke(field.center(), field.height() * 0.15, line);
    p.circle_filled(field.center(), 2.5, Color32::from_white_alpha(150));
    for left in [true, false] {
        let (edge, dir) = if left { (field.left(), 1.0) } else { (field.right(), -1.0) };
        let area = |w: f32, h: f32| {
            let x2 = edge + dir * w;
            Rect::from_x_y_ranges(edge.min(x2)..=edge.max(x2), field.center().y - h / 2.0..=field.center().y + h / 2.0)
        };
        p.rect_stroke(area(field.width() * 0.16, field.height() * 0.6), 0.0, line, egui::StrokeKind::Middle);
        p.rect_stroke(area(field.width() * 0.055, field.height() * 0.28), 0.0, line, egui::StrokeKind::Middle);
        p.circle_filled(pos2(edge + dir * field.width() * 0.11, field.center().y), 2.0, Color32::from_white_alpha(150));
        // the goal, outside the line
        let goal = Rect::from_x_y_ranges(
            if left { edge - 7.0..=edge } else { edge..=edge + 7.0 },
            field.center().y - field.height() * 0.07..=field.center().y + field.height() * 0.07,
        );
        p.rect_filled(goal, 1.0, Color32::from_white_alpha(40));
        p.rect_stroke(goal, 1.0, Stroke::new(1.5, Color32::from_white_alpha(200)), egui::StrokeKind::Middle);
    }
}

/// The pitch with the play: the third where the ball is in the color of the side that has it,
/// the players, the ball, the names and the goal, and under it a line on who has the ball.
/// [`PitchPlay::step`] has to run first in the frame.
pub fn pitch(ui: &mut egui::Ui, t: &Translator, world: &World, play: &mut PitchPlay, live: &Live, size: egui::Vec2) -> Rect {
    let m = play.game_match;
    let sides = Sides::of(world, m);

    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let field = rect.shrink2(vec2(14.0, 10.0));
    let p = ui.painter_at(rect.expand(2.0));
    paint_field(&p, rect, field);
    // the sides change ends in the second half: the pitch is seen from its other touchline, and
    // only here; the play keeps the home goal at 0
    let turned = live.minute.0 == 2;
    let at = |s: Spot| {
        let s = if turned { pos2(1.0 - s.x, 1.0 - s.y) } else { s };
        pos2(field.left() + s.x * field.width(), field.top() + s.y * field.height())
    };

    let (ball, team) = play.ball();
    // the third of the ball, lit for the side that has it
    let third = (ball.x * 3.0).floor().clamp(0.0, 2.0);
    let third = if turned { 2.0 - third } else { third };
    let zone = Rect::from_x_y_ranges(field.left() + field.width() * third / 3.0..=field.left() + field.width() * (third + 1.0) / 3.0, field.y_range());
    p.rect_filled(zone, 0.0, SIDE_COLORS[team].gamma_multiply(0.16));
    // which way it goes
    let dir = if team == 0 { 1.0 } else { -1.0 };
    let arrow = if turned { -dir } else { dir };
    for k in 0..3 {
        let c = pos2(zone.center().x + arrow * (k as f32 - 1.0) * 12.0, field.bottom() - 9.0);
        let tip = c + vec2(arrow * 5.0, 0.0);
        p.line_segment([c + vec2(-arrow * 2.0, -5.0), tip], Stroke::new(2.0, SIDE_COLORS[team].gamma_multiply(0.8)));
        p.line_segment([c + vec2(-arrow * 2.0, 5.0), tip], Stroke::new(2.0, SIDE_COLORS[team].gamma_multiply(0.8)));
    }

    // the players
    let front = play.queue.front();
    let u = front.map(|s| if s.seconds <= 0.0 { 1.0 } else { ((play.clock - play.started_at) / s.seconds).clamp(0.0, 1.0) }).unwrap_or(1.0);
    // the ball at someone's feet: while he runs with it or waits, not while it travels
    let carrier = match front {
        Some(s) if matches!(s.kind, Move::Carry | Move::Hold | Move::Place) => s.holder.or(play.holder),
        Some(_) => None,
        None => play.holder,
    };
    let receiver = front.filter(|s| s.kind == Move::Pass).and_then(|s| s.holder.map(|h| (h, s.to)));
    let mut name_at = None;
    for (side, players) in sides.0.iter().enumerate() {
        for (i, &(pl, slot)) in players.iter().enumerate() {
            let wobble = vec2((play.clock * 1.1 + i as f32 * 1.7 + side as f32).sin(), (play.clock * 0.9 + i as f32 * 2.3).cos()) * 0.006;
            let mut spot = shape(side, slot, ball, team) + wobble;
            let mut has_it = false;
            if carrier == Some((side, pl)) {
                spot = ball + vec2(-dir * 0.012, 0.0);
                has_it = true;
            } else if let Some(((s, r), to)) = receiver
                && s == side
                && r == pl
            {
                spot = spot + (to - spot) * ease_out(u);
            }
            let c = at(spot);
            let keeper = slot == 1;
            let color = if keeper { SIDE_COLORS[side].gamma_multiply(0.6) } else { SIDE_COLORS[side] };
            p.circle_filled(c + vec2(0.0, 1.5), 6.0, Color32::from_black_alpha(70));
            p.circle_filled(c, 5.5, color);
            p.circle_stroke(c, 5.5, Stroke::new(if has_it { 2.0 } else { 1.0 }, if has_it { Color32::WHITE } else { Color32::from_black_alpha(120) }));
            if has_it && play.named.is_some_and(|(n, until)| n == pl && play.clock < until) {
                name_at = Some((c, pl, side));
            }
        }
    }
    // the ball, a little higher in the air on long passes and shots
    let lift = front.filter(|s| matches!(s.kind, Move::Pass | Move::Shot)).map(|s| (u * std::f32::consts::PI).sin() * play.from.distance(s.to).min(0.4) * 18.0).unwrap_or(0.0);
    let b = at(ball);
    p.circle_filled(b + vec2(1.0, 2.0), 3.2, Color32::from_black_alpha(90));
    p.circle_filled(b - vec2(0.0, lift), 3.6, Color32::WHITE);
    p.circle_stroke(b - vec2(0.0, lift), 3.6, Stroke::new(1.0, Color32::from_black_alpha(160)));

    if let Some((c, pl, side)) = name_at {
        let galley = p.layout_no_wrap(world.player(pl).name.clone(), theme::bold(11.0), Color32::WHITE);
        let mut pill = Rect::from_center_size(c - vec2(0.0, 17.0), galley.size() + vec2(10.0, 4.0));
        // inside the pitch, near the goals too
        pill = pill.translate(vec2((rect.left() + 2.0 - pill.left()).max(0.0) + (rect.right() - 2.0 - pill.right()).min(0.0), 0.0));
        p.rect_filled(pill, 6.0, Color32::from_black_alpha(190));
        p.rect_filled(Rect::from_min_size(pill.left_top() + vec2(0.0, 3.0), vec2(3.0, pill.height() - 6.0)), 1.0, SIDE_COLORS[side]);
        p.galley(pill.min + vec2(5.0, 2.0), galley, Color32::WHITE);
    }

    // the goal, big; the other captions over the bottom of the pitch
    if let Some(c) = play.captions.iter().rev().find(|c| c.at <= play.clock) {
        let fade = ((c.at + c.seconds - play.clock) / 0.3).clamp(0.0, 1.0) * ((play.clock - c.at) / 0.15).clamp(0.0, 1.0);
        if c.goal {
            p.rect_filled(field, 0.0, Color32::from_black_alpha((90.0 * fade) as u8));
            let pop = 1.0 + 0.25 * (1.0 - ((play.clock - c.at) / 0.25).clamp(0.0, 1.0));
            p.text(field.center() - vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, t.text("match-view-goal", None), theme::bold(40.0 * pop), Color32::WHITE.gamma_multiply(fade));
            p.text(field.center() + vec2(0.0, 22.0), egui::Align2::CENTER_CENTER, &c.text, theme::bold(14.0), theme::STAR.gamma_multiply(fade));
        } else {
            let galley = p.layout_no_wrap(c.text.clone(), theme::bold(12.0), Color32::WHITE);
            // centered on what the score leaves free
            let left = if live.board > 0.0 { rect.left() + live.board } else { field.left() };
            let pill = Rect::from_center_size(pos2((left + field.right()) / 2.0, field.top() + 16.0), galley.size() + vec2(16.0, 6.0));
            p.rect_filled(pill, 8.0, Color32::from_black_alpha((200.0 * fade) as u8));
            p.galley(pill.min + vec2(8.0, 3.0), galley, Color32::WHITE.gamma_multiply(fade));
        }
    }

    // under it, the line on who has the ball; with the score on the corner the screen puts it
    // elsewhere
    if live.board == 0.0 {
        let (line, _) = ui.allocate_exact_size(vec2(size.x, 22.0), egui::Sense::hover());
        narration(ui, t, world, play, live, line);
    }
    rect
}

/// The line on the play, in the middle of `line`: who has the ball and where.
pub fn narration(ui: &egui::Ui, t: &Translator, world: &World, play: &PitchPlay, live: &Live, line: Rect) {
    let g = world.game_match(play.game_match);
    let (Some(h), Some(a)) = (g.home, g.away) else { return };
    let (team, now) = play.now();
    let club = world.club(if team == 0 { h } else { a }).name.clone();
    let key = live.playing.then(|| PLAYS[now]);
    if let Some(key) = key {
        let text = t.text(key, Some(&args([("club", club)])));
        let mut job = egui::text::LayoutJob::simple_singleline(text, theme::regular(12.0), theme::TEXT);
        job.wrap = egui::text::TextWrapping::truncate_at_width(line.width() - 28.0);
        let galley = ui.painter().layout_job(job);
        let x = line.center().x - (galley.size().x + 14.0) / 2.0;
        ui.painter().circle_filled(pos2(x + 4.0, line.center().y), 4.0, SIDE_COLORS[team]);
        ui.painter().galley(pos2(x + 14.0, line.center().y - galley.size().y / 2.0), galley, theme::TEXT);
    }
}

/// A player's rating of the match (`F.gk()` for its day), if he has one.
fn rating_of(world: &World, g: &Match, p: PlayerId) -> Option<f64> {
    world.player(p).ratings.iter().rev().find(|r| r.day == g.day).map(|r| r.rating)
}

/// `b.aN`: "sn" under 2, "10" at 10, else one decimal.
fn rating_text(t: &Translator, r: Option<f64>) -> String {
    match r {
        Some(r) if r >= 10.0 => "10".to_owned(),
        Some(r) if r >= 2.0 => format::rating(t, r),
        _ => t.text("player-history-no-rating", None),
    }
}

/// The players of a match for its ratings: of each side the starters by place, then those who came
/// on (`hk.Lr`, `hk.Ls`); and the best on the pitch, with his rating.
type Rated = ([(Vec<PlayerId>, Vec<PlayerId>); 2], Option<(PlayerId, f64)>);

fn rated(world: &World, m: MatchId) -> Rated {
    let g = world.game_match(m);
    let lists = |side: usize| {
        let starters = if side == 0 { &g.home_starters } else { &g.away_starters };
        let slots = g.lineup_slots.get(side);
        let mut order: Vec<(i32, PlayerId)> = starters
            .iter()
            .enumerate()
            .map(|(i, &p)| (slots.and_then(|s| s.get(i)).copied().filter(|&s| s > 0).unwrap_or(world.player(p).slot), p))
            .collect();
        order.sort_by_key(|&(slot, _)| slot);
        let came = if side == 0 { g.home_list_fl.clone() } else { g.away_list_fm.clone() };
        (order.into_iter().map(|(_, p)| p).collect::<Vec<_>>(), came)
    };
    let sides = [lists(0), lists(1)];
    let best = sides
        .iter()
        .flat_map(|(a, b)| a.iter().chain(b.iter()))
        .filter_map(|&p| rating_of(world, g, p).filter(|&r| r >= 2.0).map(|r| (p, r)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    (sides, best)
}

/// The ratings once the round is over: the best on the pitch in a strip of his own, and each side
/// under its color, who came on right after the starters.
pub fn final_ratings(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, m: MatchId, height: f32) {
    const STRIP: f32 = 40.0;
    let g = world.game_match(m);
    let (sides, best) = rated(world, m);
    let mut rows = height;
    if let Some((p, rating)) = best {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), STRIP), egui::Sense::hover());
        ui.painter().rect(rect, 8.0, theme::STAR.gamma_multiply(0.14), Stroke::new(1.0, theme::STAR.gamma_multiply(0.45)), egui::StrokeKind::Inside);
        let y = rect.center().y;
        widgets::paint_star(ui, files, Rect::from_center_size(pos2(rect.left() + 24.0, y), vec2(20.0, 20.0)), true, false);
        let title = ui.painter().text(pos2(rect.left() + 44.0, y), egui::Align2::LEFT_CENTER, t.text("match-best-title", None), theme::bold(12.5), theme::STAR);
        let badge = Rect::from_center_size(pos2(rect.right() - 33.0, y), vec2(38.0, 20.0));
        rating_badge(ui.painter(), t, badge, Some(rating));
        let name = ui.painter().text(pos2(title.right() + 12.0, y), egui::Align2::LEFT_CENTER, &world.player(p).name, theme::bold(12.5), theme::TEXT);
        let side = usize::from(sides[1].0.contains(&p) || sides[1].1.contains(&p));
        let club = [g.home, g.away][side].map(|c| world.club(c).name.clone()).unwrap_or_default();
        let goals = g.events.iter().filter(|e| e.done && e.kind == event_kind::GOAL && e.detail != OWN_GOAL && e.player == Some(p)).count();
        let mut a = args([("goals", goals as i32)]);
        a.set("club", club);
        let about = t.text("match-best-about", Some(&a));
        let about = widgets::fit_text(ui.painter(), &about, theme::regular(12.5), badge.left() - name.right() - 24.0);
        ui.painter().text(pos2(name.right() + 12.0, y), egui::Align2::LEFT_CENTER, about, theme::regular(12.5), theme::MUTED);
        ui.add_space(10.0);
        rows -= STRIP + 10.0;
    }
    egui::ScrollArea::vertical().id_salt(("final-ratings", m.0)).max_height(rows).auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 22.0;
        ui.columns(2, |cols| {
            for (side, (starters, came)) in sides.iter().enumerate() {
                let ui = &mut cols[side];
                ui.spacing_mut().item_spacing.y = 0.0;
                let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), egui::Sense::hover());
                ui.painter().rect_filled(line.with_max_y(line.top() + 2.0), 1.0, SIDE_COLORS[side]);
                for &p in starters.iter().chain(came) {
                    rating_row(ui, t, world, g, p, None, best.map(|b| b.0) == Some(p));
                }
            }
        });
    });
}

/// The ratings of both sides of a match already played, each player with his goals, cards and
/// substitution, and the best on the pitch.
pub fn ratings(ui: &mut egui::Ui, t: &Translator, world: &World, m: MatchId, height: f32) {
    let g = world.game_match(m);
    let (sides, best) = rated(world, m);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t.text("match-ratings-title", None)).font(theme::bold(14.0)));
        if let Some((p, r)) = best {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let text = t.text("match-ratings-best", Some(&args([("player", world.player(p).name.clone()), ("rating", rating_text(t, Some(r)))])));
                ui.label(egui::RichText::new(text).font(theme::bold(12.0)).color(theme::STAR));
            });
        }
    });
    ui.add_space(6.0);
    egui::ScrollArea::vertical().id_salt(("match-ratings", m.0)).max_height(height).auto_shrink([false, false]).show(ui, |ui| {
        ui.columns(2, |cols| {
            for (side, (starters, came)) in sides.iter().enumerate() {
                let ui = &mut cols[side];
                ui.spacing_mut().item_spacing.y = 2.0;
                for &p in starters {
                    rating_row(ui, t, world, g, p, Some(side), best.map(|b| b.0) == Some(p));
                }
                if !came.is_empty() {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(t.text("match-ratings-substitutes", None)).font(theme::bold(11.0)).color(theme::MUTED));
                    for &p in came {
                        rating_row(ui, t, world, g, p, Some(side), best.map(|b| b.0) == Some(p));
                    }
                }
            }
        });
    });
}

/// A rating on its color.
fn rating_badge(painter: &egui::Painter, t: &Translator, badge: Rect, rating: Option<f64>) {
    let color = match rating {
        Some(r) if r >= 2.0 => widgets::rating_color(r),
        _ => theme::MUTED,
    };
    painter.rect_filled(badge, 5.0, color.gamma_multiply(0.18));
    painter.text(badge.center(), egui::Align2::CENTER_CENTER, rating_text(t, rating), theme::bold(12.0), color);
}

/// A player and his rating; `side` gives the row the mark of its color.
fn rating_row(ui: &mut egui::Ui, t: &Translator, world: &World, g: &Match, p: PlayerId, side: Option<usize>, best: bool) {
    let x = world.player(p);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    if best {
        painter.rect_filled(rect, 6.0, theme::STAR.gamma_multiply(0.12));
    }
    if let Some(side) = side {
        painter.rect_filled(Rect::from_min_size(rect.min + vec2(0.0, 7.0), vec2(3.0, 8.0)), 1.0, SIDE_COLORS[side]);
    }
    let chip = Rect::from_min_size(rect.min + vec2(if side.is_some() { 8.0 } else { 4.0 }, 3.0), vec2(20.0, 16.0));
    painter.rect_filled(chip, 4.0, theme::position_color(x.position));
    painter.text(chip.center(), egui::Align2::CENTER_CENTER, t.text(&format!("position-short-{}", x.position.clamp(0, 4)), None), theme::bold(10.0), Color32::WHITE);
    // the rating on the right
    let rating = rating_of(world, g, p);
    let badge = Rect::from_min_size(pos2(rect.right() - 40.0, rect.top() + 2.0), vec2(38.0, 18.0));
    rating_badge(&painter, t, badge, rating);
    // what he did, right to left before the rating
    let mine: Vec<&MatchEvent> = g
        .events
        .iter()
        .filter(|e| {
            (e.player == Some(p) && matches!(e.kind, event_kind::YELLOW | event_kind::SECOND_YELLOW | event_kind::RED | event_kind::INJURY | event_kind::SUBSTITUTION))
                || (e.player == Some(p) && e.kind == event_kind::GOAL && e.detail != OWN_GOAL)
                || (e.other_player == Some(p) && e.kind == event_kind::SUBSTITUTION)
        })
        .collect();
    let mut right = badge.left() - 4.0;
    for e in mine.iter().rev().take(5) {
        let icon = Rect::from_min_size(pos2(right - 15.0, rect.top() + 3.0), vec2(15.0, 15.0));
        paint_event_icon(&painter, icon, e);
        right -= 16.0;
    }
    let name = Rect::from_x_y_ranges(chip.right() + 6.0..=right - 4.0, rect.y_range());
    let mut job = egui::text::LayoutJob::simple_singleline(x.name.clone(), if best { theme::bold(12.0) } else { theme::regular(12.0) }, theme::TEXT);
    job.wrap = egui::text::TextWrapping::truncate_at_width(name.width().max(10.0));
    let galley = painter.layout_job(job);
    painter.galley(pos2(name.left(), rect.center().y - galley.size().y / 2.0), galley, theme::TEXT);
    if !mine.is_empty() {
        response.on_hover_ui(|ui| {
            for e in &mine {
                ui.label(egui::RichText::new(event_text(t, world, e)).font(theme::regular(12.0)));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_narration_keeps_the_nearest_to_a_goal_of_each_minute() {
        let mut play = PitchPlay::new(MatchId(0));
        let mut at = |minute: i32, x: f32| {
            play.from = pos2(x, 0.5);
            play.tell(&Live { running: true, minute: (1, minute), playing: true, live_numbers: true, speed: 1.0, held: Vec::new(), board: 0.0 });
        };
        at(1, 0.2);
        at(1, 0.9);
        at(1, 0.5);
        // the same line as the minute before is not told again
        at(2, 0.9);
        at(3, 0.5);
        let told: Vec<_> = play.told().collect();
        assert_eq!(told, [((1, 1), 0, "match-view-danger"), ((1, 3), 0, "match-view-midfield")]);
    }
}
