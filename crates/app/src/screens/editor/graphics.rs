//! Procedural generation of club crests (`crest.png`) and kits (`kit.png`, `kit2.png`, `kit3.png`)
//! from a club's colors and name, plus `#rrggbb` color parsing and formatting.

use eframe::egui::Color32;
use image::{ImageFormat, Rgba, RgbaImage};

/// Parses a `#rrggbb` string into a [`Color32`].
pub fn parse_hex_color(hex: &str) -> Option<Color32> {
    let hex = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

/// Formats a [`Color32`] as lowercase `#rrggbb`.
pub fn format_hex_color(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn to_rgba(c: Color32, alpha: u8) -> Rgba<u8> {
    Rgba([c.r(), c.g(), c.b(), alpha])
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}

/// Up to 3 uppercase ASCII initials extracted from a club's name.
pub fn club_initials(name: &str) -> String {
    let ascii = deunicode::deunicode(name);
    let words: Vec<&str> = ascii
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut out = String::new();
    if words.len() >= 2 {
        for w in words.iter().take(3) {
            if let Some(ch) = w.chars().next() {
                out.push(ch.to_ascii_uppercase());
            }
        }
    } else if let Some(first) = words.first() {
        for ch in first.chars().take(3) {
            out.push(ch.to_ascii_uppercase());
        }
    }
    if out.is_empty() { "FC".to_owned() } else { out }
}

/// Minimal 5x7 bitmap glyphs for uppercase letters and digits used in generated crests.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0'..='9' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        _ => [0; 7],
    }
}

/// Generates a 64x64 PNG crest with a shield shape, one of 6 classic patterns, and club initials.
/// Note that in `club.toml`, `colors[0]` is text/detail and `colors[1]` is background/primary.
pub fn crest_png(name: &str, color_text: &str, color_bg: &str, pattern: usize) -> Vec<u8> {
    let fg = parse_hex_color(color_text).unwrap_or(Color32::WHITE);
    let bg = parse_hex_color(color_bg).unwrap_or(Color32::from_rgb(0x1e, 0x3a, 0x8a));
    let border_col = mix(fg, Color32::from_rgb(20, 20, 25), 0.35);
    let mut img = RgbaImage::new(64, 64);

    // Shield geometry in [0..64, 0..64]
    let shield_dist = |x: f32, y: f32| -> f32 {
        if !(6.0..=58.0).contains(&y) {
            return -1.0;
        }
        let half_w = if y < 32.0 {
            23.0
        } else {
            let t = (y - 32.0) / 26.0;
            23.0 * (1.0 - t * t * 0.92)
        };
        half_w - (x - 32.0).abs()
    };

    for py in 0..64 {
        for px in 0..64 {
            let x = px as f32 + 0.5;
            let y = py as f32 + 0.5;
            let d = shield_dist(x, y);
            if d < 0.0 {
                continue;
            }
            let alpha = (d * 1.6).clamp(0.0, 1.0);
            let is_border = d < 2.6 || y < 8.5;
            let fill = if is_border {
                border_col
            } else {
                match pattern % 6 {
                    // 0: vertical stripes
                    0 => {
                        let stripe = ((px as i32 - 9) / 7).rem_euclid(2);
                        if stripe == 0 { bg } else { fg }
                    }
                    // 1: halves
                    1 => {
                        if px < 32 { bg } else { fg }
                    }
                    // 2: diagonal sash
                    2 => {
                        let diag = (px as i32 - 32) + (py as i32 - 32);
                        if diag.abs() <= 7 { fg } else { bg }
                    }
                    // 3: horizontal band
                    3 => {
                        if (22..=38).contains(&py) { fg } else { bg }
                    }
                    // 4: quarters
                    4 => {
                        if (px < 32) == (py < 30) { bg } else { fg }
                    }
                    // 5: solid with inner ring
                    _ => {
                        if d < 4.5 { fg } else { bg }
                    }
                }
            };
            // subtle vertical sheen
            let shade = 1.08 - (py as f32 / 64.0) * 0.16;
            let r = (fill.r() as f32 * shade).clamp(0.0, 255.0) as u8;
            let g = (fill.g() as f32 * shade).clamp(0.0, 255.0) as u8;
            let b = (fill.b() as f32 * shade).clamp(0.0, 255.0) as u8;
            img.put_pixel(px, py, Rgba([r, g, b, (alpha * 255.0) as u8]));
        }
    }

    // Center badge & initials
    let initials = club_initials(name);
    let chars: Vec<char> = initials.chars().take(3).collect();
    let scale = 2i32;
    let char_w = 5 * scale;
    let gap = 2;
    let total_w = chars.len() as i32 * char_w + (chars.len() as i32 - 1).max(0) * gap;
    let total_h = 7 * scale;
    let start_x = 32 - total_w / 2;
    let start_y = 28 - total_h / 2;

    // Pill plate behind the initials so they are always legible on any pattern
    let plate_bg = mix(bg, Color32::BLACK, 0.45);
    for py in (start_y - 3)..(start_y + total_h + 3) {
        for px in (start_x - 4)..(start_x + total_w + 4) {
            if (0..64).contains(&px) && (0..64).contains(&py) && shield_dist(px as f32 + 0.5, py as f32 + 0.5) > 3.0 {
                img.put_pixel(px as u32, py as u32, to_rgba(plate_bg, 235));
            }
        }
    }

    for (idx, ch) in chars.iter().enumerate() {
        let rows = glyph_5x7(*ch);
        let ox = start_x + idx as i32 * (char_w + gap);
        for (ry, row_bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (row_bits >> (4 - rx)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = ox + rx * scale + sx;
                            let py = start_y + ry as i32 * scale + sy;
                            if (0..64).contains(&px) && (0..64).contains(&py) {
                                img.put_pixel(px as u32, py as u32, to_rgba(fg, 255));
                            }
                        }
                    }
                }
            }
        }
    }

    encode_png(&img)
}

/// Generates a 64x64 PNG football kit (`variant`: 0 = home, 1 = away, 2 = third).
pub fn kit_png(color_text: &str, color_bg: &str, variant: usize) -> Vec<u8> {
    let c_text = parse_hex_color(color_text).unwrap_or(Color32::WHITE);
    let c_bg = parse_hex_color(color_bg).unwrap_or(Color32::from_rgb(0x1e, 0x3a, 0x8a));

    let (body, trim) = match variant % 3 {
        0 => (c_bg, c_text),
        1 => (c_text, c_bg),
        _ => (mix(c_bg, Color32::from_rgb(20, 24, 34), 0.65), mix(c_text, Color32::from_rgb(245, 200, 66), 0.4)),
    };
    let outline = mix(body, Color32::BLACK, 0.55);

    let mut img = RgbaImage::new(64, 64);

    let in_shirt = |x: i32, y: i32| -> bool {
        if !(8..=56).contains(&y) {
            return false;
        }
        // Collar cutout at the top center
        if y < 14 && (x - 32).abs() < (14 - y) {
            return false;
        }
        // Sleeves (y: 10..28)
        if (10..=28).contains(&y) {
            let max_x = 18 + (y - 10) / 2;
            if (x - 32).abs() <= max_x {
                return true;
            }
        }
        // Torso (y: 10..56)
        (17..=47).contains(&x) && y >= 10
    };

    for py in 0..64i32 {
        for px in 0..64i32 {
            if !in_shirt(px, py) {
                continue;
            }
            let edge = !in_shirt(px - 1, py) || !in_shirt(px + 1, py) || !in_shirt(px, py - 1) || !in_shirt(px, py + 1);
            let collar_trim = py <= 16 && (px - 32).abs() <= 7;
            let cuff_trim = (25..=28).contains(&py) && !(17..=47).contains(&px);
            let bottom_trim = py >= 54;
            let stripe = variant == 0 && ((px - 17) / 6).rem_euclid(2) == 1 && (18..=46).contains(&px) && py > 15;
            let sash = variant == 2 && ((px - 32) + (py - 32)).abs() <= 4;

            let color = if edge {
                outline
            } else if collar_trim || cuff_trim || bottom_trim || stripe || sash {
                trim
            } else {
                body
            };
            img.put_pixel(px as u32, py as u32, to_rgba(color, 255));
        }
    }

    encode_png(&img)
}

fn encode_png(img: &RgbaImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    let _ = img.write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png);
    bytes
}
