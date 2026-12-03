//! The crests an owner designs for a satellite (not in the game): the shield, its field and
//! charge are rasterised with antialiasing into a texture, cached by design; the letters are
//! drawn over it with the app's fonts, so they stay sharp at any size.

use std::collections::HashMap;
use std::sync::Mutex;

use brasfoot_model::mods::CrestDesign;
use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};

use crate::screens::editor::graphics::parse_hex_color;
use crate::theme;

pub const SHAPES: u8 = 6;
pub const PATTERNS: u8 = 11;
pub const EMBLEMS: u8 = 7;
pub const TEXT_STYLES: u8 = 4;
const STAR_GOLD: Color32 = Color32::from_rgb(0xe8, 0xbe, 0x50);

/// Three-colour palettes offered with the colour pickers.
pub const PALETTES: [[&str; 3]; 10] = [
    ["#1e3a8a", "#ffffff", "#e8be50"],
    ["#b91c1c", "#ffffff", "#111827"],
    ["#111827", "#ffffff", "#9ca3af"],
    ["#15803d", "#ffffff", "#e8be50"],
    ["#0ea5e9", "#ffffff", "#0c4a6e"],
    ["#7c3aed", "#f5f3ff", "#e8be50"],
    ["#ea580c", "#111827", "#ffffff"],
    ["#facc15", "#14532d", "#ffffff"],
    ["#7f1d1d", "#1e3a8a", "#facc15"],
    ["#ffffff", "#b91c1c", "#111827"],
];

fn colour(hex: &str) -> Color32 {
    parse_hex_color(hex).unwrap_or(Color32::GRAY)
}

fn luminance(c: Color32) -> f32 {
    (0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32) / 255.0
}

/// Black or white, whichever reads on `c`.
fn contrast(c: Color32) -> Color32 {
    if luminance(c) > 0.6 { Color32::from_rgb(0x11, 0x18, 0x27) } else { Color32::WHITE }
}

fn darker(c: Color32, k: f32) -> Color32 {
    Color32::from_rgb((c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8)
}

/// The box the shield fills, in [0, 1] of the picture; stars take the top.
fn shield_box(d: &CrestDesign) -> Rect {
    let top = if d.stars > 0 { 0.17 } else { 0.06 };
    Rect::from_min_max(pos2(0.12, top), pos2(0.88, 0.96))
}

fn quad(a: Pos2, c: Pos2, b: Pos2, n: usize, out: &mut Vec<Pos2>) {
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        out.push(pos2(u * u * a.x + 2.0 * u * t * c.x + t * t * b.x, u * u * a.y + 2.0 * u * t * c.y + t * t * b.y));
    }
}

fn ellipse(c: Pos2, rx: f32, ry: f32, from: f32, to: f32, n: usize, out: &mut Vec<Pos2>) {
    for i in 0..=n {
        let a = from + (to - from) * i as f32 / n as f32;
        out.push(pos2(c.x + rx * a.cos(), c.y + ry * a.sin()));
    }
}

/// The shield's outline, clockwise, in picture units.
fn outline(shape: u8, b: Rect) -> Vec<Pos2> {
    let (l, r, t, bot, w, h, cx) = (b.left(), b.right(), b.top(), b.bottom(), b.width(), b.height(), b.center().x);
    let mut p = Vec::new();
    match shape {
        // classic: flat top, straight sides, curves to a point
        0 => {
            p.extend([pos2(l, t), pos2(r, t), pos2(r, t + 0.42 * h)]);
            quad(pos2(r, t + 0.42 * h), pos2(r, t + 0.86 * h), pos2(cx, bot), 24, &mut p);
            quad(pos2(cx, bot), pos2(l, t + 0.86 * h), pos2(l, t + 0.42 * h), 24, &mut p);
        }
        // round-bottomed
        1 => {
            p.extend([pos2(l, t), pos2(r, t)]);
            ellipse(pos2(cx, t + 0.5 * h), w / 2.0, 0.5 * h, 0.0, std::f32::consts::PI, 40, &mut p);
        }
        // crowned top, round bottom
        2 => {
            p.extend([pos2(l, t), pos2(l + w * 0.25, t + 0.07 * h), pos2(cx, t), pos2(r - w * 0.25, t + 0.07 * h), pos2(r, t)]);
            ellipse(pos2(cx, t + 0.58 * h), w / 2.0, 0.42 * h, 0.0, std::f32::consts::PI, 40, &mut p);
        }
        // circle
        3 => {
            let rad = w.min(h) / 2.0;
            ellipse(b.center(), rad, rad, 0.0, std::f32::consts::TAU, 96, &mut p);
            p.pop();
        }
        // oval
        4 => {
            ellipse(b.center(), w * 0.43, h / 2.0, 0.0, std::f32::consts::TAU, 96, &mut p);
            p.pop();
        }
        // octagon badge
        _ => {
            let k = 0.22;
            p.extend([
                pos2(l + w * k, t),
                pos2(r - w * k, t),
                pos2(r, t + h * k),
                pos2(r, bot - h * k),
                pos2(r - w * k, bot),
                pos2(l + w * k, bot),
                pos2(l, bot - h * k),
                pos2(l, t + h * k),
            ]);
        }
    }
    p
}

/// Whether `q` is inside the polygon, and its distance to the outline.
fn inside(poly: &[Pos2], q: Pos2) -> (bool, f32) {
    let mut inside = false;
    let mut dist = f32::MAX;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        let ab = b - a;
        let t = ((q - a).dot(ab) / ab.length_sq().max(1e-9)).clamp(0.0, 1.0);
        dist = dist.min((a + ab * t - q).length());
    }
    (inside, dist)
}

/// Whether the field shows the second colour at (x, y) of the shield's box.
fn pattern(kind: u8, x: f32, y: f32) -> bool {
    match kind {
        1 => (x * 7.0).floor() as i32 % 2 == 1,
        2 => (y * 7.0).floor() as i32 % 2 == 1,
        3 => x > 0.5,
        4 => (x - y).abs() < 0.15,
        5 => (x < 0.5) != (y < 0.5),
        6 => {
            let v = (x - 0.5).abs() * 0.9;
            y > 0.36 + v && y < 0.58 + v
        }
        7 => (x - 0.5).abs() < 0.17,
        8 => ((x * 6.0).floor() as i32 + (y * 6.0).floor() as i32) % 2 == 1,
        9 => (y - 0.5).abs() < 0.13,
        10 => x + y > 1.0,
        _ => false,
    }
}

fn star(c: Pos2, r: f32, inner: f32) -> Vec<Pos2> {
    (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * inner };
            pos2(c.x + rr * a.cos(), c.y + rr * a.sin())
        })
        .collect()
}

/// The charge's outline in [-1, 1], or a disc for the ball.
fn emblem_shape(kind: u8) -> Vec<Pos2> {
    let p = |v: &[(f32, f32)]| v.iter().map(|&(x, y)| pos2(x, y)).collect();
    match kind {
        1 => star(Pos2::ZERO, 1.0, 0.42),
        2 => {
            let mut v = Vec::new();
            ellipse(Pos2::ZERO, 1.0, 1.0, 0.0, std::f32::consts::TAU, 48, &mut v);
            v.pop();
            v
        }
        3 => p(&[(-0.95, 0.65), (0.95, 0.65), (0.95, -0.55), (0.48, -0.05), (0.0, -0.8), (-0.48, -0.05), (-0.95, -0.55)]),
        4 => p(&[(0.25, -1.0), (-0.55, 0.12), (-0.05, 0.12), (-0.3, 1.0), (0.55, -0.18), (0.05, -0.18)]),
        5 => p(&[(-0.2, -1.0), (0.2, -1.0), (0.2, -0.3), (0.8, -0.3), (0.8, 0.1), (0.2, 0.1), (0.2, 1.0), (-0.2, 1.0), (-0.2, 0.1), (-0.8, 0.1), (-0.8, -0.3), (-0.2, -0.3)]),
        _ => p(&[
            (-0.65, 1.0),
            (0.65, 1.0),
            (0.55, -0.45),
            (0.75, -0.45),
            (0.75, -0.95),
            (0.45, -0.95),
            (0.45, -0.7),
            (0.15, -0.7),
            (0.15, -0.95),
            (-0.15, -0.95),
            (-0.15, -0.7),
            (-0.45, -0.7),
            (-0.45, -0.95),
            (-0.75, -0.95),
            (-0.75, -0.45),
            (-0.55, -0.45),
        ]),
    }
}

/// Where the charge goes and how big, in picture units.
fn emblem_spot(d: &CrestDesign, b: Rect) -> (Pos2, f32) {
    match d.text_style {
        1 | 2 if !d.text.is_empty() => (pos2(b.center().x, b.top() + 0.33 * b.height()), 0.15 * b.width()),
        3 if d.shape == 3 => (b.center(), 0.2 * b.width()),
        _ => (pos2(b.center().x, b.top() + 0.47 * b.height()), 0.24 * b.width()),
    }
}

/// The band the letters sit on, in the shield box's height.
const BAND: (f32, f32) = (0.57, 0.73);
/// A circle's ring of letters, as a share of its radius.
const RING: f32 = 0.24;

fn ring_style(d: &CrestDesign) -> bool {
    d.text_style == 3 && matches!(d.shape, 3 | 4)
}

fn band_style(d: &CrestDesign) -> bool {
    !d.text.is_empty() && (d.text_style == 2 || (d.text_style == 3 && !ring_style(d)))
}

/// The colour of one point of the picture.
fn sample(d: &CrestDesign, b: Rect, poly: &[Pos2], emblem: &(Vec<Pos2>, Pos2, f32), stars: &[Vec<Pos2>], q: Pos2) -> Option<Color32> {
    let (field, second, trim) = (colour(&d.colours[0]), colour(&d.colours[1]), colour(&d.colours[2]));
    for s in stars {
        let (inn, dist) = inside(s, q);
        if inn {
            return Some(if dist < 0.006 { darker(STAR_GOLD, 0.55) } else { STAR_GOLD });
        }
    }
    let (inn, dist) = inside(poly, q);
    if !inn {
        return None;
    }
    let border = 0.03;
    if dist < border {
        return Some(if dist < 0.007 { darker(trim, 0.6) } else { trim });
    }
    let radius = b.width().min(b.height()) / 2.0;
    if ring_style(d) {
        let ring = radius * RING;
        if dist < border + ring {
            return Some(darker(field, 0.75));
        }
        if dist < border + ring + 0.008 {
            return Some(trim);
        }
    } else if dist > border + 0.012 && dist < border + 0.02 {
        return Some(trim);
    }
    let (x, y) = ((q.x - b.left()) / b.width(), (q.y - b.top()) / b.height());
    // the charge over the field
    let (shape, at, size) = emblem;
    if d.emblem > 0 {
        let local = pos2((q.x - at.x) / size, (q.y - at.y) / size);
        let (ein, edist) = inside(shape, local);
        if ein {
            let edge = edist * size < 0.008;
            if d.emblem == 2 {
                // a ball: white with a dark pentagon
                let pent: Vec<Pos2> = (0..5)
                    .map(|i| {
                        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
                        pos2(0.4 * a.cos(), 0.4 * a.sin())
                    })
                    .collect();
                let dark = Color32::from_rgb(0x1f, 0x29, 0x37);
                return Some(if edge || inside(&pent, local).0 { dark } else { Color32::from_rgb(0xf8, 0xfa, 0xfc) });
            }
            return Some(if edge { darker(field, 0.45) } else { trim });
        }
    }
    if band_style(d) && y > BAND.0 && y < BAND.1 {
        let edge = (y - BAND.0).min(BAND.1 - y) < 0.012;
        return Some(if edge { darker(trim, 0.6) } else { trim });
    }
    Some(if pattern(d.pattern, x, y) { second } else { field })
}

/// The picture without letters, `size` pixels a side.
fn raster(d: &CrestDesign, size: usize) -> egui::ColorImage {
    let b = shield_box(d);
    let poly = outline(d.shape, b);
    let (at, esize) = emblem_spot(d, b);
    let emblem = (emblem_shape(d.emblem), at, esize);
    let n = d.stars.min(5) as usize;
    let stars: Vec<Vec<Pos2>> = (0..n).map(|i| star(pos2(0.5 + (i as f32 - (n as f32 - 1.0) / 2.0) * 0.11, 0.085, ), 0.045, 0.42)).collect();
    let ss = if size > 128 { 3 } else { 4 };
    let mut pixels = vec![Color32::TRANSPARENT; size * size];
    for py in 0..size {
        for px in 0..size {
            let (mut r, mut g, mut bl, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let q = pos2((px as f32 + (sx as f32 + 0.5) / ss as f32) / size as f32, (py as f32 + (sy as f32 + 0.5) / ss as f32) / size as f32);
                    if let Some(c) = sample(d, b, &poly, &emblem, &stars, q) {
                        r += c.r() as f32;
                        g += c.g() as f32;
                        bl += c.b() as f32;
                        a += 1.0;
                    }
                }
            }
            if a > 0.0 {
                let total = (ss * ss) as f32;
                // premultiplied: the colour's average times the coverage
                let k = 1.0 / total;
                pixels[py * size + px] = Color32::from_rgba_premultiplied((r * k) as u8, (g * k) as u8, (bl * k) as u8, (a * k * 255.0) as u8);
            }
        }
    }
    egui::ColorImage::new([size, size], pixels)
}

fn texture(ctx: &egui::Context, d: &CrestDesign, size: usize) -> egui::TextureHandle {
    static CACHE: Mutex<Option<HashMap<(CrestDesign, usize), egui::TextureHandle>>> = Mutex::new(None);
    let mut guard = CACHE.lock().expect("the crests' cache");
    let cache = guard.get_or_insert_with(HashMap::new);
    let key = (d.clone(), size);
    if let Some(t) = cache.get(&key) {
        return t.clone();
    }
    let t = ctx.load_texture(format!("crest-{}", cache.len()), raster(d, size), egui::TextureOptions::LINEAR);
    cache.insert(key, t.clone());
    t
}

/// Text centred on `at`, turned by `angle`.
fn rotated_text(painter: &egui::Painter, at: Pos2, text: &str, font: egui::FontId, color: Color32, angle: f32) {
    let galley = painter.layout_no_wrap(text.to_owned(), font, color);
    let half = galley.size() / 2.0;
    let rot = egui::emath::Rot2::from_angle(angle);
    let pos = at - rot * half;
    painter.add(egui::epaint::TextShape::new(pos, galley, color).with_angle(angle));
}

/// Text with a thin dark outline, readable on any field.
fn outlined(painter: &egui::Painter, at: Pos2, text: &str, font: egui::FontId, color: Color32, shadow: Color32, width: f32) {
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        painter.text(at + vec2(dx, dy) * width, egui::Align2::CENTER_CENTER, text, font.clone(), shadow);
    }
    painter.text(at, egui::Align2::CENTER_CENTER, text, font, color);
}

/// The crest in `rect`; `name` goes around a circle's ring.
pub fn paint(ui: &egui::Ui, rect: Rect, d: &CrestDesign, name: &str) {
    let side = rect.width().min(rect.height());
    let rect = Rect::from_center_size(rect.center(), vec2(side, side));
    let size = if side * ui.ctx().pixels_per_point() > 80.0 { 256 } else { 96 };
    let tex = texture(ui.ctx(), d, size);
    let painter = ui.painter_at(rect.expand(2.0));
    painter.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    if side < 20.0 {
        return;
    }
    let to = |p: Pos2| rect.min + vec2(p.x, p.y) * side;
    let b = shield_box(d);
    let (field, trim) = (colour(&d.colours[0]), colour(&d.colours[2]));
    let text = d.text.trim();
    if !text.is_empty() {
        let len = text.chars().count().max(1) as f32;
        if band_style(d) {
            let at = to(pos2(b.center().x, b.top() + (BAND.0 + BAND.1) / 2.0 * b.height()));
            let font = theme::bold((side * 0.135).min(side * 0.5 / len));
            painter.text(at, egui::Align2::CENTER_CENTER, text, font, contrast(trim));
        } else if d.text_style == 1 {
            let at = to(pos2(b.center().x, b.top() + 0.68 * b.height()));
            let font = theme::bold((side * 0.2).min(side * 0.62 / len));
            outlined(&painter, at, text, font, trim, darker(field, 0.35), (side / 90.0).max(1.0));
        }
    }
    if ring_style(d) && side >= 40.0 {
        // the name round the top of the ring, the letters at the bottom
        let radius = (b.width().min(b.height()) / 2.0 - 0.03 - b.width().min(b.height()) / 2.0 * RING / 2.0) * side;
        let centre = to(b.center());
        let label: String = name.to_uppercase();
        let font = theme::bold(side * 0.07);
        let step = side * 0.058 / radius;
        let count = label.chars().count() as f32;
        let span = (step * count).min(std::f32::consts::PI * 1.25);
        let step = span / count.max(1.0);
        let start = -std::f32::consts::FRAC_PI_2 - span / 2.0 + step / 2.0;
        for (i, ch) in label.chars().enumerate() {
            let a = start + i as f32 * step;
            let at = centre + vec2(a.cos(), a.sin()) * radius;
            rotated_text(&painter, at, &ch.to_string(), font.clone(), contrast(darker(field, 0.75)), a + std::f32::consts::FRAC_PI_2);
        }
        if !text.is_empty() {
            let at = centre + vec2(0.0, radius);
            rotated_text(&painter, at, text, theme::bold(side * 0.075), trim, 0.0);
        }
    }
}

/// A design to start from: the club's colours and initials.
pub fn starting_design(name: &str, colour1: &str, colour2: &str) -> CrestDesign {
    let initials: String = name.split_whitespace().filter_map(|w| w.chars().next()).filter(|c| c.is_alphanumeric()).take(3).collect::<String>().to_uppercase();
    let ok = |c: &str| parse_hex_color(c).is_some();
    CrestDesign {
        colours: [
            if ok(colour1) { colour1.to_lowercase() } else { "#1e3a8a".to_owned() },
            if ok(colour2) { colour2.to_lowercase() } else { "#ffffff".to_owned() },
            "#e8be50".to_owned(),
        ],
        text: initials,
        ..CrestDesign::default()
    }
}

/// A random design in the given colours.
pub fn shuffled(d: &CrestDesign, seed: u64) -> CrestDesign {
    let mut x = seed | 1;
    let mut next = |n: u8| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n as u64) as u8
    };
    CrestDesign {
        shape: next(SHAPES),
        pattern: next(PATTERNS),
        emblem: next(EMBLEMS),
        stars: if next(3) == 0 { next(4) } else { 0 },
        text_style: 1 + next(3),
        ..d.clone()
    }
}
