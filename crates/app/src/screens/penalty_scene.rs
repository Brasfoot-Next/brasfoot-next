//! Not in the original: the kick of a penalty drawn as its commentary tells it (`a.gb`). Each
//! line of the preparation, of the strike and of the end has its own movement; nothing is drawn
//! by lot here, the drawing only follows the lines the simulation picked.

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Shape, Stroke, TextureId, Vec2, pos2, vec2};

use crate::screens::penalties::paint_kit;
use crate::screens::widgets;
use crate::{motion, theme};

pub const SIZE: Vec2 = vec2(460.0, 206.0);
/// The goal: its posts, its bar and the ground.
const GOAL: Rect = Rect { min: pos2(98.0, 32.0), max: pos2(362.0, 118.0) };
/// The ball on the spot.
const SPOT: Pos2 = pos2(230.0, 184.0);
/// How long a pose takes to become the next one.
const MOVE: f32 = 0.5;
/// How long the ball takes after the post or the goalkeeper.
const REBOUND: f32 = 0.35;

const SKIN: Color32 = Color32::from_rgb(0xc9, 0x8f, 0x63);
const HAIR: Color32 = Color32::from_rgb(0x2a, 0x1c, 0x14);
const BOOTS: Color32 = Color32::from_rgb(0x0b, 0x0d, 0x12);
const GLOVES: Color32 = Color32::from_rgb(0xf4, 0xd0, 0x3f);
const KEEPER_SHORTS: Color32 = Color32::from_rgb(0x2b, 0x33, 0x44);
const SPARK: Color32 = Color32::from_rgb(0xff, 0xd5, 0x4a);
const BOMB: Color32 = Color32::from_rgb(0xff, 0xb3, 0x47);

/// `gb.rJ()`'s fourth and fifth lines: "Manda uma bomba e...", "Tenta uma cavadinha e...".
const POWER: i32 = 3;
const CHIP: i32 = 4;

/// Who is on the drawing.
pub struct Cast {
    pub taker_kit: Option<TextureId>,
    /// `None` when the side has no goalkeeper on the pitch.
    pub keeper_kit: Option<Option<TextureId>>,
    pub taker_position: i32,
    /// The taker's club, for his shorts and socks and for the crowd.
    pub colors: [Color32; 2],
}

/// The lines of the kick, as `PenaltyKick` has them.
#[derive(Clone, Copy)]
pub struct Lines {
    pub preparation: i32,
    pub strike: i32,
    pub scored: bool,
    pub outcome: i32,
}

/// The seconds each part begins, counted as `elapsed`.
#[derive(Clone, Copy)]
pub struct Times {
    pub preparation: f32,
    pub strike: f32,
    /// The ball gets to the goal: the last line.
    pub end: f32,
}

/// How long the ball flies: a chip is slow.
fn flight_time(lines: Lines) -> f32 {
    if lines.strike == CHIP { 0.8 } else { 0.45 }
}

/// A player from the middle of his shirt: the hands and the feet from there, all of it turned
/// around it.
#[derive(Clone, Copy)]
struct Pose {
    at: Pos2,
    turn: f32,
    hands: [Vec2; 2],
    feet: [Vec2; 2],
}

const fn pose(x: f32, y: f32, turn: f32, hands: [(f32, f32); 2], feet: [(f32, f32); 2]) -> Pose {
    Pose {
        at: pos2(x, y),
        turn,
        hands: [vec2(hands[0].0, hands[0].1), vec2(hands[1].0, hands[1].1)],
        feet: [vec2(feet[0].0, feet[0].1), vec2(feet[1].0, feet[1].1)],
    }
}

impl Pose {
    fn toward(self, to: Pose, t: f32) -> Pose {
        let mix = |a: [Vec2; 2], b: [Vec2; 2]| [0, 1].map(|i| a[i] + (b[i] - a[i]) * t);
        Pose { at: self.at.lerp(to.at, t), turn: egui::lerp(self.turn..=to.turn, t), hands: mix(self.hands, to.hands), feet: mix(self.feet, to.feet) }
    }

    /// The feet going back and forth, `steps` of them already given.
    fn walking(mut self, steps: f32) -> Pose {
        let s = (steps * std::f32::consts::PI).sin();
        self.feet = [vec2(-9.0 - 7.0 * s, 48.0 - 4.0 * s.max(0.0)), vec2(9.0 - 7.0 * s, 48.0 + 4.0 * s.min(0.0))];
        self
    }
}

const WITH_BALL: Pose = pose(84.0, 149.0, 3.0, [(-29.0, 4.0), (27.0, 12.0)], [(-9.0, 50.0), (9.0, 50.0)]);
const READY: Pose = pose(166.0, 153.0, 8.0, [(-30.0, 0.0), (28.0, 4.0)], [(-17.0, 45.0), (9.0, 50.0)]);
const KICKING: Pose = pose(200.0, 151.0, -10.0, [(-31.0, -12.0), (30.0, -4.0)], [(-6.0, 52.0), (24.0, 40.0)]);
/// With the tip of the boot, the leg higher.
const TOE_POKE: Pose = pose(196.0, 151.0, -20.0, [(-32.0, -16.0), (30.0, -14.0)], [(-4.0, 52.0), (34.0, 30.0)]);
const SLIPPED: Pose = pose(176.0, 173.0, -78.0, [(-34.0, -14.0), (33.0, -10.0)], [(-16.0, 44.0), (18.0, 46.0)]);
const WATCHING: Pose = pose(140.0, 153.0, 0.0, [(-27.0, 6.0), (27.0, 6.0)], [(-9.0, 50.0), (9.0, 50.0)]);
const CELEBRATING: Pose = pose(140.0, 153.0, 0.0, [(-30.0, -44.0), (30.0, -44.0)], [(-14.0, 48.0), (14.0, 48.0)]);
const SORRY: Pose = pose(140.0, 153.0, 0.0, [(-10.0, -40.0), (10.0, -40.0)], [(-9.0, 50.0), (9.0, 50.0)]);

/// The taker at the end of each line of `gb.py()`, and whether the ball is still in his hands.
fn preparation(line: i32) -> (Pose, bool) {
    match line {
        // "ajeita com carinho", "coloca a bola na marca"
        1 => (pose(206.0, 157.0, 38.0, [(8.0, 22.0), (32.0, 12.0)], [(-24.0, 30.0), (-4.0, 40.0)]), false),
        5 => (pose(208.0, 155.0, 34.0, [(8.0, 20.0), (30.0, 16.0)], [(-22.0, 34.0), (-2.0, 42.0)]), false),
        // "caminha em direção a marca"
        2 => (Pose { at: pos2(150.0, 149.0), ..WITH_BALL }, true),
        // "parece confiante pra bater"
        3 => (pose(176.0, 152.0, 0.0, [(-22.0, 16.0), (22.0, 16.0)], [(-15.0, 50.0), (15.0, 50.0)]), false),
        // "corre em direção à bola"
        4 => (pose(172.0, 151.0, 16.0, [(-29.0, -18.0), (26.0, 10.0)], [(-20.0, 42.0), (14.0, 46.0)]), false),
        _ => (READY, false),
    }
}

const KEEPER_WAITS: Pose = pose(230.0, 79.0, 0.0, [(-33.0, -4.0), (33.0, -4.0)], [(-13.0, 48.0), (13.0, 48.0)]);

const fn dive(x: f32, y: f32, turn: f32) -> Pose {
    pose(x, y, turn, [(-8.0, -50.0), (8.0, -50.0)], [(-10.0, 50.0), (12.0, 44.0)])
}

const fn lean(x: f32, turn: f32) -> Pose {
    pose(x, 80.0, turn, [(-33.0, -4.0), (33.0, -4.0)], [(-13.0, 48.0), (13.0, 48.0)])
}

/// The end of a kick, as its last line tells it (`gb.nO()`).
struct End {
    /// Where the ball goes from the spot: the goal, the post, the goalkeeper's hands, and on.
    ball: Vec<Pos2>,
    keeper: Pose,
    taker: Pose,
}

fn end(scored: bool, outcome: i32) -> End {
    let (ball, keeper, taker): (&[(f32, f32)], Pose, Pose) = match (scored, outcome) {
        (true, 0) => (&[(312.0, 86.0)], dive(168.0, 92.0, -66.0), WATCHING),
        // "a bola estufa as redes"; "goleiro de um lado e bola do outro"
        (true, 1) => (&[(262.0, 62.0)], dive(196.0, 86.0, -40.0), WATCHING),
        (true, 2) => (&[(134.0, 82.0)], dive(306.0, 94.0, 72.0), WATCHING),
        // "a torcida vibra"; "cobrança perfeita"; "no canto"; "bateu com perfeição"
        (true, 3) => (&[(304.0, 72.0)], dive(168.0, 92.0, -66.0), CELEBRATING),
        (true, 4) => (&[(112.0, 46.0)], dive(172.0, 78.0, -52.0), WATCHING),
        (true, 5) => (&[(350.0, 108.0)], dive(290.0, 96.0, 72.0), WATCHING),
        (true, _) => (&[(347.0, 47.0)], dive(286.0, 78.0, 50.0), CELEBRATING),
        // held; pushed away
        (false, 0) => (&[(134.0, 60.0)], dive(170.0, 80.0, -62.0), SORRY),
        (false, 3) => (&[(330.0, 62.0), (410.0, 34.0)], dive(292.0, 82.0, 62.0), SORRY),
        // the post; the post, the goalkeeper and out
        (false, 1) => (&[(362.0, 64.0), (394.0, 150.0)], dive(168.0, 92.0, -66.0), SORRY),
        (false, 5) => (&[(98.0, 58.0), (136.0, 84.0), (52.0, 112.0)], dive(152.0, 95.0, -66.0), SORRY),
        // wide; he slips; in the stands
        (false, 2) => (&[(432.0, 72.0)], lean(246.0, 16.0), SORRY),
        (false, 4) => (&[(74.0, 136.0)], lean(230.0, 0.0), SLIPPED),
        (false, _) => (&[(292.0, 15.0)], pose(230.0, 80.0, 0.0, [(-30.0, -20.0), (30.0, -20.0)], [(-13.0, 48.0), (13.0, 48.0)]), SORRY),
    };
    End { ball: ball.iter().map(|&(x, y)| pos2(x, y)).collect(), keeper, taker }
}

/// The path to the goal: over the goalkeeper with a chip, straight without it.
fn on_the_way(lines: Lines, to: Pos2, t: f32) -> Pos2 {
    let low = !lines.scored && matches!(lines.outcome, 4 | 6);
    let lift = if lines.strike == CHIP && !low { 40.0 * 4.0 * t * (1.0 - t) } else { 0.0 };
    SPOT.lerp(to, t) - vec2(0.0, lift)
}

/// The drawing's points on the screen.
struct Canvas<'a> {
    painter: &'a egui::Painter,
    origin: Pos2,
    scale: f32,
}

impl Canvas<'_> {
    fn at(&self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }

    fn line(&self, a: Pos2, b: Pos2, width: f32, color: Color32) {
        self.painter.line_segment([self.at(a), self.at(b)], Stroke::new(width * self.scale, color));
    }

    fn rect(&self, a: Pos2, b: Pos2, rounding: impl Into<egui::CornerRadius>, color: Color32) {
        self.painter.rect_filled(Rect::from_min_max(self.at(a), self.at(b)), rounding, color);
    }

    fn dot(&self, p: Pos2, radius: f32, color: Color32) {
        self.painter.circle_filled(self.at(p), radius * self.scale, color);
    }

    /// The stands behind the goal; `party` with the colors of who scored, the arms up.
    fn crowd(&self, party: Option<([Color32; 2], f32)>) {
        const ROWS: u32 = 8;
        const SEATS: u32 = 47;
        const CLOTHES: [Color32; 5] = [
            Color32::from_rgb(0x2e, 0x38, 0x4d),
            Color32::from_rgb(0x38, 0x44, 0x5d),
            Color32::from_rgb(0x25, 0x2f, 0x45),
            Color32::from_rgb(0x43, 0x4f, 0x67),
            Color32::from_rgb(0x4f, 0x43, 0x40),
        ];
        let face = if party.is_some() { Color32::from_rgb(0x9c, 0x74, 0x55) } else { Color32::from_rgb(0x69, 0x51, 0x42) };
        self.rect(pos2(0.0, 0.0), pos2(SIZE.x, GOAL.max.y), egui::CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, Color32::from_rgb(0x11, 0x1a, 0x2c));
        // one mesh for everybody
        let mut mesh = Mesh::default();
        let mut quad = |x: f32, y: f32, w: f32, h: f32, color: Color32| {
            mesh.add_colored_rect(Rect::from_min_size(self.at(pos2(x, y)), vec2(w, h) * self.scale), color);
        };
        for row in 0..ROWS {
            for seat in 0..SEATS {
                // the corners are round
                if row == 0 && (seat == 0 || seat + 1 == SEATS) {
                    continue;
                }
                // always the same crowd
                let who = (row * 71 + seat * 37 + (row ^ seat) * 13) % 101;
                let x = seat as f32 * 10.0 + (row % 2) as f32 * 5.0 + who as f32 / 101.0 * 2.0;
                let mut y = 3.5 + row as f32 * 12.5;
                let clothes = match party {
                    Some((colors, time)) => {
                        y -= 2.5 * (time * 9.0 + who as f32).sin().max(0.0);
                        [colors[0], colors[1], CLOTHES[3]][who as usize % 3].gamma_multiply(0.8)
                    }
                    None => CLOTHES[who as usize % CLOTHES.len()],
                };
                if party.is_some() && who % 5 < 3 {
                    quad(x - 4.2, y - 3.0, 1.3, 7.0, face);
                    quad(x + 2.9, y - 3.0, 1.3, 7.0, face);
                }
                quad(x - 1.5, y - 1.0, 3.0, 4.6, face);
                quad(x - 2.2, y - 0.2, 4.4, 3.0, face);
                quad(x - 3.2, y + 3.8, 6.4, 5.0, clothes);
            }
        }
        self.painter.add(Shape::mesh(mesh));
        self.rect(pos2(0.0, 104.0), pos2(SIZE.x, GOAL.max.y), 0.0, theme::PANEL);
    }

    /// The net, pushed by a ball at `hit` with a strength.
    fn net(&self, hit: Option<(Pos2, f32)>) {
        self.rect(GOAL.min, GOAL.max, 0.0, Color32::from_black_alpha(105));
        let color = Color32::from_rgba_unmultiplied(0x9a, 0xa8, 0xc2, 120);
        let pushed = |x: f32, y: f32| {
            let mut p = pos2(x, y);
            if let Some((ball, strength)) = hit {
                let away = p - ball;
                let (distance, reach) = (away.length(), 26.0 + strength * 2.2);
                if distance < reach {
                    p += away / (distance + 0.01) * strength * (std::f32::consts::PI * distance / reach).sin();
                }
            }
            self.at(p.clamp(GOAL.min, GOAL.max))
        };
        let stroke = Stroke::new(0.8 * self.scale, color);
        for i in 1..22 {
            let x = GOAL.min.x + 12.0 * i as f32;
            self.painter.add(Shape::line((0..=20).map(|j| pushed(x, GOAL.min.y + 4.3 * j as f32)).collect(), stroke));
        }
        for i in 1..7 {
            let y = GOAL.min.y + 12.0 * i as f32;
            self.painter.add(Shape::line((0..=44).map(|j| pushed(GOAL.min.x + 6.0 * j as f32, y)).collect(), stroke));
        }
    }

    fn field(&self) {
        let chalk = Color32::from_white_alpha(120);
        self.rect(pos2(0.0, 118.0), pos2(SIZE.x, SIZE.y), egui::CornerRadius { nw: 0, ne: 0, sw: 10, se: 10 }, theme::PITCH_LIGHT);
        self.rect(pos2(0.0, 142.0), pos2(SIZE.x, 170.0), 0.0, theme::PITCH_DARK);
        self.line(pos2(0.0, 118.0), pos2(SIZE.x, 118.0), 1.4, chalk);
        self.line(pos2(40.0, 118.0), pos2(12.0, 205.0), 1.2, chalk);
        self.line(pos2(420.0, 118.0), pos2(448.0, 205.0), 1.2, chalk);
        for x in [GOAL.min.x, GOAL.max.x] {
            self.rect(pos2(x - 2.5, 30.0), pos2(x + 2.5, 119.0), 1.5, Color32::WHITE);
        }
        self.rect(pos2(GOAL.min.x - 2.5, 30.0), pos2(GOAL.max.x + 2.5, 35.0), 1.5, Color32::WHITE);
        self.dot(SPOT + vec2(0.0, 2.0), 2.6, Color32::from_white_alpha(190));
    }

    fn ball(&self, p: Pos2, size: f32) {
        widgets::paint_ball(self.painter, Rect::from_center_size(self.at(p), Vec2::splat(size * self.scale)));
    }

    /// A player over his pose: the legs, the shorts, the arms, the shirt and the head.
    fn player(&self, pose: Pose, size: f32, kit: Option<TextureId>, position: i32, colors: [Color32; 2], keeper: bool) {
        let turn = egui::emath::Rot2::from_angle(pose.turn.to_radians());
        let on = |v: Vec2| pose.at + turn * v * size;
        let limb = |a: Vec2, b: Vec2, width: f32, color: Color32| {
            self.line(on(a), on(b), width * size, color);
            self.dot(on(a), width * size / 2.0, color);
            self.dot(on(b), width * size / 2.0, color);
        };
        let [shorts, socks] = colors;
        for (hip, foot) in [(vec2(-7.0, 28.0), pose.feet[0]), (vec2(7.0, 28.0), pose.feet[1])] {
            let knee = hip + (foot - hip) * 0.5;
            limb(hip, knee, 7.0, SKIN);
            limb(knee, foot, 6.5, socks);
            self.dot(on(foot + vec2(-1.8, 2.0)), 3.4 * size, BOOTS);
            self.dot(on(foot + vec2(1.8, 2.0)), 3.4 * size, BOOTS);
        }
        for side in [[vec2(-14.0, 18.0), vec2(1.0, 18.0), vec2(-0.5, 37.0), vec2(-15.0, 37.0)], [vec2(-1.0, 18.0), vec2(14.0, 18.0), vec2(15.0, 37.0), vec2(0.5, 37.0)]] {
            let points = side.map(|v| self.at(on(v))).to_vec();
            self.painter.add(Shape::convex_polygon(points, shorts, Stroke::new(0.6 * self.scale, Color32::from_black_alpha(90))));
        }
        for (shoulder, hand) in [(vec2(-20.0, -9.0), pose.hands[0]), (vec2(20.0, -9.0), pose.hands[1])] {
            limb(shoulder, hand, 6.0, SKIN);
            if keeper {
                self.dot(on(hand), 6.0 * size, GLOVES);
            }
        }
        paint_kit(self.painter, kit, position, self.at(on(vec2(0.0, 0.0))), 55.0 * size * self.scale, pose.turn, 1.0);
        // the taker with his back to who watches
        self.dot(on(vec2(0.0, -31.5)), 9.8 * size, HAIR);
        if keeper {
            self.dot(on(vec2(0.0, -28.2)), 8.0 * size, SKIN);
        }
    }

    /// What is left behind by a ball: a trail thinner to its start.
    fn trail(&self, points: &[Pos2], width: f32, color: Color32) {
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else { return };
        let across = (last - first).normalized().rot90() * width / 2.0;
        let mut mesh = Mesh::default();
        for (i, &p) in points.iter().enumerate() {
            let t = i as f32 / (points.len() - 1).max(1) as f32;
            for side in [-1.0, 1.0] {
                mesh.colored_vertex(self.at(p + across * side * t.max(0.06)), color.gamma_multiply(t));
            }
            if i > 0 {
                let k = 2 * i as u32;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        self.painter.add(Shape::mesh(mesh));
    }

    fn dashes(&self, points: &[Pos2]) {
        let points: Vec<Pos2> = points.iter().map(|&p| self.at(p)).collect();
        self.painter.extend(Shape::dashed_line(&points, Stroke::new(1.6 * self.scale, Color32::from_white_alpha(150)), 3.0, 5.0));
    }

    /// Where the ball hits, `age` seconds ago.
    fn spark(&self, p: Pos2, radius: f32, age: f32) {
        if !(0.0..0.9).contains(&age) {
            return;
        }
        let color = SPARK.gamma_multiply(((0.9 - age) / 0.4).min(1.0));
        for k in 0..8 {
            let way = Vec2::angled(k as f32 * std::f32::consts::FRAC_PI_4);
            self.line(p + way * radius * 0.55, p + way * radius, 2.0, color);
        }
    }
}

/// The kick at a moment, over `rect`.
pub fn paint(painter: &egui::Painter, rect: Rect, cast: &Cast, lines: Lines, times: Times, elapsed: f32) {
    let painter = &painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let c = Canvas { painter, origin: rect.min, scale: rect.width() / SIZE.x };
    let end = end(lines.scored, lines.outcome);
    let kicked = times.end - flight_time(lines);
    let flight = ((elapsed - kicked) / flight_time(lines)).clamp(0.0, 1.0);
    let after = elapsed - times.end;
    let slips = !lines.scored && lines.outcome == 4;
    let stands = !lines.scored && lines.outcome == 6;
    let first = end.ball[0];

    let party = lines.scored && lines.outcome == 3 && after >= 0.0;
    c.crowd(party.then_some((cast.colors, after)));
    // where the ball is, and what is behind it
    let way: Vec<Pos2> = if flight > 0.0 { (0..=24).map(|i| on_the_way(lines, first, flight * i as f32 / 24.0)).collect() } else { Vec::new() };
    let mut ball = way.last().copied().unwrap_or(SPOT);
    let mut rebounds = Vec::new();
    for (i, leg) in end.ball.windows(2).enumerate() {
        let t = ((after - i as f32 * REBOUND) / REBOUND).clamp(0.0, 1.0);
        if t > 0.0 {
            ball = leg[0].lerp(leg[1], t);
            rebounds.push([leg[0], ball]);
        }
    }
    if stands && flight >= 0.6 {
        // over the bar: behind the goal
        c.dashes(&way);
        c.spark(first, 17.0, after);
        c.ball(ball, egui::lerp(18.0..=12.0, flight));
    }
    // the net gives way at once and comes half back
    let push = if lines.scored && after >= 0.0 { (after / 0.1).min(1.0) * (1.0 - 0.35 * ((after - 0.1) / 0.5).clamp(0.0, 1.0)) } else { 0.0 };
    let strength = if lines.outcome == 1 { 16.0 } else { 7.0 };
    c.net((push > 0.0).then_some((ball, strength * push)));
    c.field();

    if let Some(kit) = cast.keeper_kit {
        let pose = KEEPER_WAITS.toward(end.keeper, motion::ease_out(flight));
        c.player(pose, 0.8, kit, 0, [KEEPER_SHORTS; 2], true);
    }

    // the taker, from line to line
    let (prepared, holds) = preparation(lines.preparation);
    let eased = |from: f32, seconds: f32| motion::ease_out(((elapsed - from) / seconds).clamp(0.0, 1.0));
    let mut at_spot = eased(times.preparation, MOVE);
    let (taker, in_hands) = if elapsed < times.strike {
        let line = times.strike - times.preparation;
        let into = ((elapsed - times.preparation) / line).clamp(0.0, 1.0);
        match lines.preparation {
            2 => {
                at_spot = 0.0;
                (WITH_BALL.toward(prepared, into).walking(into * 5.0), true)
            }
            4 => (WITH_BALL.toward(prepared, into).walking(into * 8.0), into <= 0.0),
            _ => (WITH_BALL.toward(prepared, at_spot), into <= 0.0),
        }
    } else {
        if holds {
            at_spot = eased(times.strike, MOVE);
        }
        let kick = if slips { SLIPPED } else if lines.strike == 1 { TOE_POKE } else { KICKING };
        let run = 0.35;
        let pose = if elapsed < kicked - run {
            prepared.toward(READY, eased(times.strike, MOVE))
        } else if elapsed < kicked {
            let t = ((elapsed - (kicked - run)) / run).clamp(0.0, 1.0);
            READY.toward(kick, t)
        } else if slips {
            SLIPPED
        } else {
            kick.toward(end.taker, eased(times.end, MOVE))
        };
        (pose, false)
    };
    if slips && elapsed >= kicked {
        c.line(pos2(170.0, 197.0), pos2(220.0, 194.0), 5.0, Color32::from_rgb(0x5d, 0x4a, 0x2e));
    }
    c.player(taker, 0.82, cast.taker_kit, cast.taker_position, cast.colors, false);

    if flight <= 0.0 {
        // from his hand to the spot
        let hand = taker.at + vec2(25.0, 11.0);
        let place = if in_hands { hand } else { (WITH_BALL.at + vec2(25.0, 11.0)).lerp(SPOT, at_spot) };
        c.ball(place, 18.0);
        return;
    }
    if stands && flight >= 0.6 {
        return;
    }
    // the ball is hit
    if matches!(lines.strike, 1 | POWER) && !slips {
        c.spark(SPOT, 16.0, elapsed - kicked);
    }
    if lines.strike == CHIP || (after >= 0.0 && !lines.scored) {
        c.dashes(&way);
    } else {
        let (width, color) = if lines.strike == POWER { (18.0, BOMB.gamma_multiply(0.8)) } else { (10.0, Color32::from_white_alpha(130)) };
        c.trail(&way, width, color);
    }
    for leg in &rebounds {
        c.dashes(leg);
    }
    // the post and the hands
    for (i, &p) in end.ball.iter().enumerate() {
        if !lines.scored && ((i == 0 && outcome_hits(lines.outcome)) || (i > 0 && i + 1 < end.ball.len())) {
            c.spark(p, if i == 0 { 17.0 } else { 12.0 }, after - i as f32 * REBOUND);
        }
    }
    c.ball(ball, egui::lerp(20.0..=15.0, flight));
}

/// Whether a miss ends in the post or in the goalkeeper before anything else.
fn outcome_hits(outcome: i32) -> bool {
    matches!(outcome, 0 | 1 | 3 | 5)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The goalkeeper's gloves at the end.
    fn gloves(p: Pose) -> [Pos2; 2] {
        p.hands.map(|h| p.at + egui::emath::Rot2::from_angle(p.turn.to_radians()) * h * 0.8)
    }

    #[test]
    fn the_ball_ends_in_the_goal_only_when_it_is_a_goal() {
        for outcome in 0..7 {
            let goal = end(true, outcome);
            assert_eq!(goal.ball.len(), 1);
            assert!(GOAL.contains(goal.ball[0]), "goal {outcome}");
            assert!(gloves(goal.keeper).iter().all(|g| g.distance(goal.ball[0]) > 12.0), "goal {outcome}");
            // the one the goalkeeper holds stays in his gloves, in front of the line
            let miss = end(false, outcome);
            let last = *miss.ball.last().unwrap();
            assert_eq!(GOAL.contains(last), outcome == 0, "miss {outcome}");
        }
    }

    #[test]
    fn the_ball_touches_what_the_line_says() {
        let touched = |outcome: i32, leg: usize| {
            let e = end(false, outcome);
            gloves(e.keeper).iter().any(|g| g.distance(e.ball[leg]) < 14.0)
        };
        assert!(touched(0, 0) && touched(3, 0));
        // off the post, in his body
        let back = end(false, 5);
        assert!(back.keeper.at.distance(back.ball[1]) < 22.0);
        for outcome in [1, 5] {
            let x = end(false, outcome).ball[0].x;
            assert!(x == GOAL.min.x || x == GOAL.max.x, "miss {outcome}");
        }
    }
}
