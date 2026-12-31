//! Not in the original: in the modern layout a club's crest has volume, always facing the player:
//! a rounded edge lit from above, a light gloss and a soft shadow. It is made from the crest's
//! own picture when it is first shown, so it works for the game's files and for any data pack,
//! and no file changes. It is made at the very size it takes on the screen: the pictures have
//! only 60 pixels, and scaling them once more would blur the drawing.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions, load::ImagePoll, load::SizeHint};

use crate::layout::{self, Layout};

/// Crests drawn smaller than this keep the plain picture: the volume would not be seen.
const MIN_SIZE: f32 = 28.0;
/// The largest side made, in pixels; a bigger crest is scaled from it.
const MAX_SIDE: usize = 256;
/// Past this many crests, the ones no longer on the screen go; they are made again when shown.
const MAX_KEPT: usize = 300;
/// The small crests made in one pass; a big one with volume takes a whole pass.
const SMALL_A_PASS: usize = 8;

/// What is made from a crest's picture.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Look {
    /// The picture as it is, only scaled.
    Plain,
    Volume,
    /// For the rows of a table: the light spares the details, or a star of three pixels would be
    /// all glint and lose its color.
    SmallVolume,
}

impl Look {
    /// What one takes of `SMALL_A_PASS`.
    fn cost(self) -> usize {
        match self {
            Look::Plain => 1,
            Look::SmallVolume => 2,
            Look::Volume => SMALL_A_PASS,
        }
    }
}

#[derive(Default)]
struct Cache {
    /// By the address of the crest's picture, its side in pixels and its look; `None` when the picture
    /// could not be read.
    crests: HashMap<(String, usize, Look), Kept>,
    /// The last pass crests were made in, and the room it has left for more: only some a pass, so
    /// a screen full of them never stutters.
    made_in: (u64, usize),
}

struct Kept {
    texture: Option<TextureHandle>,
    /// The last pass it was asked for.
    shown: u64,
}

impl Cache {
    /// Makes room for one more. A list may ask for more crests than are kept: the ones of this
    /// pass and of the last stay, or they would be made again without end.
    fn make_room(&mut self, pass: u64) {
        if self.crests.len() >= MAX_KEPT {
            self.crests.retain(|_, kept| kept.shown + 1 >= pass);
        }
    }
}

/// The crest at `uri` as the layout wants it at `size` points: with volume in the modern layout,
/// or the picture as it is (also while the other is not ready). A small one is scaled down here
/// in every layout: the graphics card reads only some of the picture's pixels, and the crest of
/// a list came out jagged.
pub fn image(ctx: &egui::Context, uri: String, size: f32) -> egui::Image<'static> {
    let volume = layout::current() == Layout::Modern && size >= MIN_SIZE;
    if volume || size < MIN_SIZE {
        let side = ((size * ctx.pixels_per_point()).round() as usize).clamp(1, MAX_SIDE);
        if let Some(texture) = texture(ctx, &uri, side, if volume { Look::Volume } else { Look::Plain }) {
            return egui::Image::from_texture(egui::load::SizedTexture::from_handle(&texture));
        }
    }
    egui::Image::new(uri)
}

/// The crest at `uri` in the row of a table, where the modern layout wants volume too.
pub fn small(ctx: &egui::Context, uri: String, size: f32) -> egui::Image<'static> {
    let look = if layout::current() == Layout::Modern { Look::SmallVolume } else { Look::Plain };
    let side = ((size * ctx.pixels_per_point()).round() as usize).clamp(1, MAX_SIDE);
    match texture(ctx, &uri, side, look) {
        Some(texture) => egui::Image::from_texture(egui::load::SizedTexture::from_handle(&texture)),
        None => egui::Image::new(uri),
    }
}

/// Any picture scaled down here to fit a square of `size` points, centered in it, for the same
/// reason as the small crests; `None` while it is not ready.
pub fn scaled_down(ctx: &egui::Context, uri: &str, size: f32) -> Option<egui::Image<'static>> {
    let side = ((size * ctx.pixels_per_point()).round() as usize).clamp(1, MAX_SIDE);
    texture(ctx, uri, side, Look::Plain).map(|texture| egui::Image::from_texture(egui::load::SizedTexture::from_handle(&texture)))
}

/// `scaled_down` for a box, as large as fits in it.
pub fn paint_fitted(ui: &egui::Ui, uri: &str, rect: egui::Rect) {
    let Ok(ImagePoll::Ready { image }) = ui.ctx().try_load_image(uri, SizeHint::default()) else { return };
    let side = fitted_side(image.size, rect.size());
    if let Some(image) = scaled_down(ui.ctx(), uri, side) {
        image.paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(side)));
    }
}

/// The side of the square around a picture that fits in `room`.
fn fitted_side(picture: [usize; 2], room: egui::Vec2) -> f32 {
    let [w, h] = picture.map(|s| s.max(1) as f32);
    (room.x / w).min(room.y / h) * w.max(h)
}

fn texture(ctx: &egui::Context, uri: &str, side: usize, look: Look) -> Option<TextureHandle> {
    let cache = ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Cache>>>(egui::Id::unique("crest-volume")).clone());
    let mut cache = cache.lock().ok()?;
    let key = (uri.to_owned(), side, look);
    let pass = ctx.cumulative_pass_nr();
    if let Some(kept) = cache.crests.get_mut(&key) {
        kept.shown = pass;
        return kept.texture.clone();
    }
    if cache.made_in.0 != pass {
        cache.made_in = (pass, SMALL_A_PASS);
    }
    let cost = look.cost();
    if cache.made_in.1 < cost {
        ctx.request_repaint();
        return None;
    }
    let made = match ctx.try_load_image(uri, SizeHint::default()) {
        Ok(ImagePoll::Ready { image }) => {
            cache.made_in.1 -= cost;
            let made = if look == Look::Plain { scaled(&image, side) } else { with_volume(&image, side, look) };
            Some(ctx.load_texture(format!("volume-{side}-{look:?}/{uri}"), made, TextureOptions::LINEAR))
        }
        Ok(ImagePoll::Pending { .. }) => return None,
        Err(_) => None,
    };
    cache.make_room(pass);
    cache.crests.insert(key, Kept { texture: made.clone(), shown: pass });
    made
}

/// One value per pixel of a square picture.
type Plane = Vec<f32>;

/// The picture at `side` pixels, lit as a solid piece. The colors are the picture's; only the
/// light is new.
fn with_volume(picture: &ColorImage, side: usize, look: Look) -> ColorImage {
    let z = side as f32;
    // worked out with empty room around, so an edge that touches the picture's side is round too
    let room = side / 3 + 1;
    let wide = side + 2 * room;
    let (colors, alpha) = placed(picture, side, room);
    // the height: the rounded edge over a slight dome
    let edge = blurred(&alpha, wide, z * 0.03);
    let dome = blurred(&alpha, wide, z * 0.11);
    let height: Plane = edge.iter().zip(&dome).map(|(e, d)| z * (0.13 * e + 0.15 * d)).collect();
    let shadow = blurred(&alpha, wide, z * 0.018);
    let drop = ((z * 0.02).round() as usize).max(1);

    let mut pixels = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let i = (y + room) * wide + x + room;
            let dx = (height[i + 1] - height[i - 1]) / 2.0;
            let dy = (height[i + wide] - height[i - wide]) / 2.0;
            let n = 1.0 / (dx * dx + dy * dy + 1.0).sqrt();
            // the light comes from above, a little to the left; the glint is halfway to the eye
            let lit = ((0.40 * dx + 0.62 * dy + 0.675) * n).clamp(0.0, 1.0);
            let glint = ((0.22 * dx + 0.34 * dy + 0.915) * n).clamp(0.0, 1.0).powi(60);
            let rim = ((1.0 - edge[i]) * 2.0).clamp(0.0, 1.0) * lit * lit * 0.8;
            let hot = (glint * 0.10 + (lit - 0.80).max(0.0) * 1.7 + rim).min(1.0);
            // the dome is low over a detail apart from the crest
            let hot = if look == Look::SmallVolume { hot * ((dome[i] - 0.25) * 4.0).clamp(0.0, 1.0) } else { hot };
            let (u, v) = (x as f32 / z, y as f32 / z);
            let gloss = ((0.52 - v - 0.25 * (u - 0.5).powi(2)) * 7.0).clamp(0.0, 1.0) * (1.0 - v) * 0.20;
            let a = alpha[i];
            let shade = shadow[i - drop * wide] * 0.6 * (1.0 - a);
            // premultiplied: white is the coverage itself
            let color = |plane: &Plane| {
                let c = (plane[i] * (0.40 + 0.88 * lit)).min(a);
                let c = c + (a - c) * hot;
                let c = c + (a - c) * gloss;
                (c * 255.0).round() as u8
            };
            let [r, g, b] = [color(&colors[0]), color(&colors[1]), color(&colors[2])];
            pixels.push(Color32::from_rgba_premultiplied(r, g, b, ((a + shade).min(1.0) * 255.0).round() as u8));
        }
    }
    ColorImage::new([side, side], pixels)
}

/// The picture at `side` pixels, as it is.
fn scaled(picture: &ColorImage, side: usize) -> ColorImage {
    let ([r, g, b], a) = placed(picture, side, 0);
    let byte = |v: f32| (v * 255.0).round() as u8;
    let pixels = (0..side * side).map(|i| Color32::from_rgba_premultiplied(byte(r[i]), byte(g[i]), byte(b[i]), byte(a[i]))).collect();
    ColorImage::new([side, side], pixels)
}

/// The picture's premultiplied colors and its coverage, fitted in `side` pixels and centered
/// with `room` empty pixels around.
fn placed(picture: &ColorImage, side: usize, room: usize) -> ([Plane; 3], Plane) {
    let wide = side + 2 * room;
    let [w, h] = picture.size.map(|s| s.max(1));
    let scale = side as f32 / w.max(h) as f32;
    let (tw, th) = (((w as f32 * scale).round() as usize).clamp(1, side), ((h as f32 * scale).round() as usize).clamp(1, side));
    let source = image::Rgba32FImage::from_fn(w as u32, h as u32, |x, y| {
        let c = picture.pixels.get(y as usize * w + x as usize).copied().unwrap_or(Color32::TRANSPARENT);
        image::Rgba(c.to_array().map(|v| v as f32 / 255.0))
    });
    // at its own size the drawing stays pixel by pixel
    let fitted = if (tw, th) == (w, h) { source } else { image::imageops::resize(&source, tw as u32, th as u32, image::imageops::FilterType::CatmullRom) };
    let mut colors = [vec![0.0; wide * wide], vec![0.0; wide * wide], vec![0.0; wide * wide]];
    let mut alpha = vec![0.0; wide * wide];
    let (left, top) = (room + (side - tw) / 2, room + (side - th) / 2);
    for (x, y, p) in fitted.enumerate_pixels() {
        let i = (y as usize + top) * wide + x as usize + left;
        alpha[i] = p.0[3].clamp(0.0, 1.0);
        for (plane, v) in colors.iter_mut().zip(p.0) {
            plane[i] = v.clamp(0.0, alpha[i]);
        }
    }
    (colors, alpha)
}

/// A Gaussian blur of `sigma` pixels, the edge pixels repeated outwards.
fn blurred(plane: &[f32], side: usize, sigma: f32) -> Plane {
    let reach = (sigma * 3.0).ceil() as usize;
    let mut kernel: Vec<f32> = (0..=2 * reach).map(|i| (-0.5 * ((i as f32 - reach as f32) / sigma).powi(2)).exp()).collect();
    let total: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|k| *k /= total);
    // the rows, written as columns: twice is both directions and the right way around again
    let pass = |from: &[f32]| {
        let mut to = vec![0.0; side * side];
        let mut row = vec![0.0; side + 2 * reach];
        for y in 0..side {
            let line = &from[y * side..(y + 1) * side];
            row[..reach].fill(line[0]);
            row[reach..reach + side].copy_from_slice(line);
            row[reach + side..].fill(line[side - 1]);
            for x in 0..side {
                to[x * side + y] = row[x..x + kernel.len()].iter().zip(&kernel).map(|(v, k)| v * k).sum();
            }
        }
        to
    };
    pass(&pass(plane))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An invented crest: a grey disc on a transparent picture.
    fn disc(w: usize, h: usize) -> ColorImage {
        let radius = w.min(h) as f32 * 0.45;
        let pixels = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32 + 0.5 - w as f32 / 2.0, (i / w) as f32 + 0.5 - h as f32 / 2.0);
                if x.hypot(y) < radius { Color32::from_gray(120) } else { Color32::TRANSPARENT }
            })
            .collect();
        ColorImage::new([w, h], pixels)
    }

    const SIDE: usize = 128;

    #[test]
    fn the_crest_is_lit_from_above_and_stays_facing_the_player() {
        let v = with_volume(&disc(60, 60), SIDE, Look::Volume);
        let at = |x: usize, y: usize| v.pixels[y * SIDE + x];
        assert_eq!(at(0, 0), Color32::TRANSPARENT, "the corners stay empty");
        assert_eq!(at(64, 64).a(), 255);
        assert!(at(64, 10).r() > at(64, 117).r() + 20, "the top edge is brighter than the bottom one");
        // the same outline on both sides: nothing is turned
        for y in (0..SIDE).step_by(8) {
            for x in 0..SIDE / 2 {
                assert!(at(x, y).a().abs_diff(at(SIDE - 1 - x, y).a()) <= 2, "{x},{y}");
            }
        }
    }

    #[test]
    fn a_star_over_a_small_crest_keeps_its_color() {
        // a green star of eight pixels over a grey crest
        let star = |i: usize| (26..34).contains(&(i % 60)) && i / 60 < 8;
        let crest = |i: usize| (10..50).contains(&(i % 60)) && i / 60 >= 14;
        let pixels = (0..3600).map(|i| if star(i) { Color32::from_rgb(0, 140, 60) } else if crest(i) { Color32::from_gray(120) } else { Color32::TRANSPARENT });
        let v = with_volume(&ColorImage::new([60, 60], pixels.collect()), 22, Look::SmallVolume);
        let p = v.pixels[22 + 11];
        assert!(p.r() < 60 && p.g() > p.r() + 60, "{p:?}");
    }

    #[test]
    fn every_pixel_is_a_valid_premultiplied_color() {
        for picture in [disc(60, 60), disc(60, 36), disc(1, 1)] {
            for (side, look) in [(1, Look::Volume), (28, Look::Volume), (60, Look::Volume), (SIDE, Look::Volume), (1, Look::SmallVolume), (22, Look::SmallVolume)] {
                let v = with_volume(&picture, side, look);
                assert_eq!(v.size, [side, side]);
                assert!(v.pixels.iter().all(|p| p.r() <= p.a() && p.g() <= p.a() && p.b() <= p.a()));
            }
        }
    }

    #[test]
    fn a_long_list_keeps_all_its_crests_and_the_old_ones_go() {
        let mut cache = Cache::default();
        let show = |cache: &mut Cache, name: String, pass: u64| {
            cache.make_room(pass);
            cache.crests.insert((name, 18, Look::Plain), Kept { texture: None, shown: pass });
        };
        for i in 0..50 {
            show(&mut cache, format!("old {i}"), 1);
        }
        // more than are kept, all in one list
        for i in 0..MAX_KEPT + 100 {
            show(&mut cache, format!("list {i}"), 5);
        }
        assert_eq!(cache.crests.len(), MAX_KEPT + 100);
        // the list closed
        show(&mut cache, "another".into(), 9);
        assert_eq!(cache.crests.len(), 1);
    }

    #[test]
    fn a_small_crest_keeps_every_line_of_the_picture() {
        // lines of one pixel: read here and there they would come out black or white
        let lines = ColorImage::new([60, 60], (0..3600).map(|i| if i % 60 % 2 == 0 { Color32::WHITE } else { Color32::BLACK }).collect());
        let small = scaled(&lines, 20);
        assert_eq!(small.size, [20, 20]);
        assert!(small.pixels.iter().all(|p| p.a() == 255));
        let middle = &small.pixels[10 * 20 + 5..10 * 20 + 15];
        assert!(middle.iter().all(|p| (90..=165).contains(&p.r())), "{middle:?}");
    }

    #[test]
    fn a_picture_fits_its_box_whatever_its_shape() {
        let room = egui::vec2(32.0, 22.0);
        assert_eq!(fitted_side([480, 240], room), 32.0, "a wide one takes the width");
        assert_eq!(fitted_side([480, 480], room), 22.0, "a square one takes the height");
        assert_eq!(fitted_side([240, 480], room), 22.0);
    }

    #[test]
    fn a_wide_picture_keeps_its_proportion() {
        let solid = ColorImage::filled([60, 30], Color32::from_gray(200));
        let v = with_volume(&solid, SIDE, Look::Volume);
        let row = (0..SIDE).filter(|x| v.pixels[SIDE / 2 * SIDE + x].a() == 255).count() as f32;
        let column = (0..SIDE).filter(|y| v.pixels[y * SIDE + SIDE / 2].a() == 255).count() as f32;
        assert!((row / column - 2.0).abs() < 0.15, "{row} x {column}");
    }
}
