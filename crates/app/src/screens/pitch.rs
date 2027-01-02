//! The pitch the app draws for the line-up (`a.bz`) and the substitutions window (`a.cD`), in
//! the theme instead of `aicons/campo.png`, and the players on it.

use neofoot_i18n::Translator;
use neofoot_model::ids::{ClubId, PlayerId};
use neofoot_model::world::World;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};

use crate::game_files::GameFiles;
use crate::screens::player_status::{StatusMark, paint_mark};
use crate::screens::widgets;
use crate::theme;

pub const TOKEN: f32 = 18.0;

/// The places 1..=25 on the original's 434x650 pitch (`components.ao.RJ`), top left of the
/// player's figure; the figure's center is 30 right and 25 down.
pub const PITCH_SLOTS: [(f32, f32); 26] = [
    (0.0, 0.0),
    (190.0, 565.0),
    (35.0, 425.0),
    (100.0, 485.0),
    (190.0, 485.0),
    (285.0, 485.0),
    (100.0, 405.0),
    (190.0, 405.0),
    (285.0, 405.0),
    (345.0, 425.0),
    (35.0, 265.0),
    (100.0, 315.0),
    (190.0, 315.0),
    (285.0, 315.0),
    (100.0, 205.0),
    (190.0, 205.0),
    (285.0, 205.0),
    (345.0, 265.0),
    (35.0, 55.0),
    (100.0, 115.0),
    (190.0, 115.0),
    (285.0, 115.0),
    (100.0, 35.0),
    (190.0, 30.0),
    (285.0, 35.0),
    (345.0, 55.0),
];

/// The center of a place (1 to 25) on a pitch drawn in `rect`.
pub fn slot_center(rect: Rect, slot: usize) -> Pos2 {
    let (x, y) = PITCH_SLOTS[slot];
    rect.min + vec2((x + 30.0) / 434.0 * rect.width(), (y + 25.0) / 650.0 * rect.height())
}

/// The pitch as the app draws it: stripes and the lines.
pub fn paint_pitch(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, 12.0, theme::PITCH_DARK);
    let inner = rect.shrink(6.0);
    let stripes = 12;
    let h = inner.height() / stripes as f32;
    for i in (0..stripes).step_by(2) {
        painter.rect_filled(Rect::from_min_size(pos2(inner.left(), inner.top() + i as f32 * h), vec2(inner.width(), h)), 0.0, theme::PITCH_LIGHT);
    }
    let line = Stroke::new(1.5, Color32::from_white_alpha(130));
    let field = rect.shrink(16.0);
    painter.rect_stroke(field, 2.0, line, egui::StrokeKind::Middle);
    painter.line_segment([field.left_center(), field.right_center()], line);
    painter.circle_stroke(field.center(), field.width() * 0.15, line);
    painter.circle_filled(field.center(), 3.0, Color32::from_white_alpha(150));
    for top in [true, false] {
        let (edge, dir) = if top { (field.top(), 1.0) } else { (field.bottom(), -1.0) };
        let area = |w: f32, h: f32| {
            let y2 = edge + dir * h;
            Rect::from_x_y_ranges(field.center().x - w / 2.0..=field.center().x + w / 2.0, edge.min(y2)..=edge.max(y2))
        };
        painter.rect_stroke(area(field.width() * 0.58, field.height() * 0.15), 0.0, line, egui::StrokeKind::Middle);
        painter.rect_stroke(area(field.width() * 0.28, field.height() * 0.055), 0.0, line, egui::StrokeKind::Middle);
        painter.circle_filled(pos2(field.center().x, edge + dir * field.height() * 0.105), 2.5, Color32::from_white_alpha(150));
        // the arc at the edge of the area, by how wide and how deep it is
        let (half, depth) = (field.width() * 0.1075, field.height() * 0.042);
        let radius = (half * half + depth * depth) / (2.0 * depth);
        let arc = (0..=24).map(|i| {
            let x = half * (i as f32 / 12.0 - 1.0);
            let y = (radius * radius - x * x).sqrt() - (radius - depth);
            pos2(field.center().x + x, edge + dir * (field.height() * 0.15 + y))
        });
        painter.line(arc.collect(), line);
    }
}

/// A player on the pitch: a disc in the position's color with his Overall (the number of the
/// squad's Overall column, `Motor.melhorValor`), his role on a tag at its top left, the name
/// under it and, if asked, his energy under the name.
#[allow(clippy::too_many_arguments)]
pub fn player_token(painter: &egui::Painter, t: &Translator, world: &World, p: PlayerId, center: Pos2, energy: bool, selected: bool, captain: bool) {
    let x = world.player(p);
    let overall = neofoot_engine::tactics::best_value(world, p);
    let tag = widgets::role_short(t, neofoot_engine::tactics::role(world, p));
    token_with_energy(painter, center, x.position, overall, energy.then_some(x.fitness), &x.name, Some(&tag), selected, captain);
}

/// A player on the pitch from his numbers.
#[allow(clippy::too_many_arguments)]
pub fn token_with_energy(painter: &egui::Painter, center: Pos2, position: i32, overall: i32, energy: Option<i32>, name: &str, tag: Option<&str>, selected: bool, captain: bool) {
    painter.circle_filled(center, TOKEN, theme::position_color(position));
    let ring = if selected { Stroke::new(3.0, Color32::WHITE) } else { Stroke::new(1.5, Color32::from_white_alpha(170)) };
    painter.circle_stroke(center, TOKEN, ring);
    painter.text(center, egui::Align2::CENTER_CENTER, overall.to_string(), theme::bold(13.0), Color32::WHITE);
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), theme::bold(10.0), Color32::WHITE);
    job.wrap = egui::text::TextWrapping::truncate_at_width(104.0);
    let galley = painter.layout_job(job);
    let pill = Rect::from_center_size(center + vec2(0.0, TOKEN + 10.0), galley.size() + vec2(10.0, 3.0));
    painter.rect_filled(pill, 7.0, Color32::from_black_alpha(165));
    painter.galley(pill.min + vec2(5.0, 1.5), galley, Color32::WHITE);
    if let Some(e) = energy {
        let e = e.clamp(0, 100);
        let bar_w = pill.width().max(48.0);
        let bar = Rect::from_min_size(pos2(center.x - bar_w / 2.0, pill.bottom() + 2.0), vec2(bar_w, 4.0));
        painter.rect_filled(bar, 2.0, Color32::from_black_alpha(190));
        let fill = Rect::from_min_size(bar.min, vec2(bar.width() * e as f32 / 100.0, bar.height()));
        painter.rect_filled(fill, 2.0, theme::energy_color(e));
    }
    if let Some(tag) = tag {
        role_tag(painter, center + vec2(-TOKEN * 0.95, -TOKEN * 0.8), tag);
    }
    if captain {
        captain_badge(painter, center + vec2(TOKEN * 0.8, -TOKEN * 0.8));
    }
}


/// The kits of a club ready to paint, by number; `None` the ones it does not have.
pub type Kits = [Option<egui::TextureId>; 3];

pub fn kits(ctx: &egui::Context, files: &GameFiles, world: &World, club: ClubId) -> Kits {
    std::array::from_fn(|i| {
        let club = world.club(club);
        let uri = files.kit(ctx, &club.file_ref, i);
        // a bought kit takes the place of the third only while it is worn: else the goalkeeper
        // would play in it. The place of the second, the one `worn` gives him, is then his own's,
        // or the season's third, the one he has when the team plays at home, when it has none
        #[cfg(feature = "store")]
        let uri = match i {
            1 if club.kit == 2 && crate::store::third_kit(ctx, &club.file_ref).is_some() => crate::store::keeper_kit(ctx, &club.file_ref).or_else(|| files.kit(ctx, &club.file_ref, 2)),
            2 if club.kit == 2 => crate::store::third_kit(ctx, &club.file_ref),
            _ => None,
        }
        .or(uri);
        kit_texture(ctx, uri?)
    })
}

/// A kit's picture ready to paint; `None` while it loads.
pub fn kit_texture(ctx: &egui::Context, uri: String) -> Option<egui::TextureId> {
    match egui::Image::new(uri).load_for_size(ctx, vec2(54.0, 54.0)) {
        Ok(egui::load::TexturePoll::Ready { texture }) => Some(texture.id),
        _ => None,
    }
}

/// The kit worn when the club chose `chosen`, which it may not have, and the goalkeeper's: the
/// last of the others.
pub fn worn(kits: &Kits, chosen: i32) -> (Option<usize>, Option<usize>) {
    let has = |i: &usize| kits[*i].is_some();
    let team = usize::try_from(chosen).ok().filter(|&i| i < kits.len()).filter(has).or_else(|| (0..kits.len()).find(has));
    let keeper = (0..kits.len()).rev().filter(|&i| Some(i) != team).find(has).or(team);
    (team, keeper)
}

/// The side of a kit on the line-up's pitch: as large as its seven lines leave, with the name and
/// the energy under it.
pub fn kit_side(pitch: Rect) -> f32 {
    ((pitch.height() - 163.0) / 7.0).round().clamp(32.0, 54.0)
}

const UV: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

/// The center of a place (1 to 25) on the line-up's pitch. Not the original's places, which are
/// close to each other: seven lines in the middle, the sides a little under them and the wings
/// between two lines, so that a kit, its name and the energy under it do not cover another.
pub fn kit_center(rect: Rect, slot: usize) -> Pos2 {
    let side = kit_side(rect);
    let step = (rect.height() - side - 28.0) / 6.0;
    // at least a name's height under the middle, so that long names do not meet
    let lower = (22.5 / step).max(0.32);
    let (x, line) = match slot {
        1 => (0.5, 6.0),
        2 => (0.105, 4.86),
        9 => (0.895, 4.86),
        10 => (0.105, 2.78),
        17 => (0.895, 2.78),
        18 => (0.105, 0.78),
        25 => (0.895, 0.78),
        // from the back: two lines of defenders, two of midfielders and two of forwards
        _ => {
            let (first, line) = match slot {
                3..=5 => (3, 5.0),
                6..=8 => (6, 4.0),
                11..=13 => (11, 3.0),
                14..=16 => (14, 2.0),
                19..=21 => (19, 1.0),
                _ => (22, 0.0),
            };
            match slot - first {
                0 => (0.302, line + lower),
                1 => (0.5, line),
                _ => (0.698, line + lower),
            }
        }
    };
    rect.min + vec2(x * rect.width(), side / 2.0 + 4.0 + line * step)
}

/// Where a place of the line-up's pitch answers to the pointer: the kit and the name under it.
pub fn kit_area(center: Pos2, side: f32) -> Rect {
    Rect::from_center_size(center + vec2(0.0, 8.0), vec2(72.0, side + 18.0))
}

/// The value of a player in a place of the pitch, his own best outside it.
pub fn value_at(world: &World, p: PlayerId, slot: Option<usize>) -> i32 {
    match slot {
        Some(slot) => neofoot_engine::value::mod_value(world.game.individual_skills, world.player(p), slot as i32),
        None => neofoot_engine::tactics::best_value(world, p),
    }
}

/// What a player on the line-up's pitch shows besides himself.
pub struct Worn<'a> {
    pub kit: egui::TextureId,
    /// [`kit_side`]
    pub side: f32,
    /// The place he is in; `None` while he is dragged.
    pub slot: Option<usize>,
    pub selected: bool,
    pub captain: bool,
    pub marks: &'a [(StatusMark, String)],
    /// In a match: the kinds of what he did in it, after his name, and whether he is hurt.
    pub events: &'a [i32],
    pub injured: bool,
}

/// The most events after a name.
const EVENTS: usize = 4;

/// The events of a player drawn as a disc, at its right, and his injury.
pub fn disc_events(painter: &egui::Painter, center: Pos2, events: &[i32], injured: bool) {
    for (i, &kind) in events.iter().take(EVENTS).enumerate() {
        let c = center + vec2(TOKEN + 9.0 + 14.0 * i as f32, 2.0);
        crate::screens::round::paint_event_kind(painter, Rect::from_center_size(c, vec2(13.0, 13.0)), kind);
    }
    if injured {
        injury_badge(painter, center + vec2(TOKEN * 0.8, -TOKEN * 0.8));
    }
}

fn injury_badge(painter: &egui::Painter, center: Pos2) {
    painter.circle(center, 9.5, Color32::WHITE, Stroke::new(1.5, theme::BAD));
    crate::screens::round::paint_event_kind(painter, Rect::from_center_size(center, vec2(13.0, 13.0)), neofoot_engine::simulate::event_kind::INJURY);
}

/// A player on the line-up's pitch: his kit, the role of the place at its top left, and under it
/// the value he has in that place on his position's color, the name with the marks of his
/// situation, and the energy. `room` is where the name has to stay.
pub fn kit_token(painter: &egui::Painter, t: &Translator, world: &World, p: PlayerId, center: Pos2, room: Rect, w: &Worn) {
    const NUMBER: f32 = 22.0;
    const MARK: f32 = 13.0;
    let x = world.player(p);
    let shirt = Rect::from_center_size(center, vec2(w.side, w.side));
    if w.selected {
        painter.circle(center, w.side * 0.6, Color32::from_white_alpha(45), Stroke::new(2.0, Color32::WHITE));
    }
    painter.image(w.kit, shirt.translate(vec2(0.0, 2.0)), UV, Color32::from_black_alpha(90));
    painter.image(w.kit, shirt, UV, Color32::WHITE);

    let marks = &w.marks[..w.marks.len().min(2)];
    let events = &w.events[..w.events.len().min(EVENTS)];
    let mut job = egui::text::LayoutJob::simple_singleline(x.name.clone(), theme::bold(10.5), Color32::WHITE);
    job.wrap = egui::text::TextWrapping::truncate_at_width(100.0);
    let name = painter.layout_job(job);
    let width = NUMBER + 5.0 + name.size().x + 6.0 + (MARK + 3.0) * (marks.len() + events.len()) as f32;
    let line = Rect::from_center_size(center + vec2(0.0, w.side / 2.0 + 9.0), vec2(width, 17.0));
    let shift = (room.left() - line.left()).max(0.0) + (room.right() - line.right()).min(0.0);
    let line = line.translate(vec2(shift, 0.0));
    painter.rect_filled(line, 5.0, Color32::from_black_alpha(175));
    let number = Rect::from_min_size(line.min, vec2(NUMBER, line.height()));
    painter.rect_filled(number, 5.0, theme::position_color(x.position));
    painter.text(number.center(), egui::Align2::CENTER_CENTER, value_at(world, p, w.slot).to_string(), theme::bold(10.5), Color32::WHITE);
    let after = number.right() + 5.0 + name.size().x + 4.0;
    painter.galley(pos2(number.right() + 5.0, line.center().y - name.size().y / 2.0), name, Color32::WHITE);
    for (i, (mark, _)) in marks.iter().enumerate() {
        let c = pos2(after + (MARK + 2.0) * i as f32 + MARK / 2.0, line.center().y);
        paint_mark(painter, Rect::from_center_size(c, vec2(MARK, MARK)), *mark);
    }
    for (i, &kind) in events.iter().enumerate() {
        let c = pos2(after + (MARK + 2.0) * (marks.len() + i) as f32 + MARK / 2.0, line.center().y);
        crate::screens::round::paint_event_kind(painter, Rect::from_center_size(c, vec2(MARK, MARK)), kind);
    }
    let bar = Rect::from_min_size(pos2(line.left() + 2.0, line.bottom() + 1.5), vec2(line.width() - 4.0, 3.5));
    painter.rect_filled(bar, 2.0, Color32::from_black_alpha(190));
    let energy = x.fitness.clamp(0, 100);
    painter.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * energy as f32 / 100.0, bar.height())), 2.0, theme::energy_color(energy));

    let tag = match w.slot {
        Some(slot) => t.text(&format!("role-short-{}", neofoot_engine::value::slot_kind(slot as i32)), None),
        None => widgets::role_short(t, neofoot_engine::tactics::role(world, p)),
    };
    role_tag(painter, center + vec2(-w.side * 0.48, -w.side * 0.34), &tag);
    let badge = center + vec2(w.side * 0.46, -w.side * 0.34);
    if w.captain {
        captain_badge(painter, badge + vec2(0.0, if w.injured { 18.0 } else { 0.0 }));
    }
    if w.injured {
        injury_badge(painter, badge);
    }
}

fn captain_badge(painter: &egui::Painter, center: Pos2) {
    painter.circle_filled(center, 7.5, theme::STAR);
    painter.text(center, egui::Align2::CENTER_CENTER, "C", theme::bold(9.0), theme::HEADER);
}

/// A kit nobody wears yet, in a place of the formation.
pub fn empty_kit(painter: &egui::Painter, kit: egui::TextureId, side: f32, center: Pos2, target: bool) {
    painter.image(kit, Rect::from_center_size(center, vec2(side, side)), UV, Color32::from_white_alpha(if target { 170 } else { 60 }));
}

/// The role's tag ("VOL") centered on `center`.
fn role_tag(painter: &egui::Painter, center: Pos2, tag: &str) {
    let galley = painter.layout_no_wrap(tag.to_owned(), theme::bold(8.5), Color32::WHITE);
    let rect = Rect::from_center_size(center, galley.size() + vec2(6.0, 1.0));
    painter.rect_filled(rect, 4.0, Color32::from_black_alpha(200));
    painter.rect_stroke(rect, 4.0, Stroke::new(1.0, Color32::from_white_alpha(90)), egui::StrokeKind::Inside);
    painter.galley(rect.min + vec2(3.0, 0.5), galley, Color32::WHITE);
}

/// What the marks of a player on the pitch mean: the number in the disc is his Overall, the tag
/// his role, the bar his energy; the disc's color his position.
pub fn legend(ui: &mut egui::Ui, t: &Translator, energy: bool) {
    legend_of(ui, t, energy, false);
}

/// [`legend`] for the players in their kits, whose Overall is next to the name.
pub fn kit_legend(ui: &mut egui::Ui, t: &Translator) {
    legend_of(ui, t, true, true);
}

fn legend_of(ui: &mut egui::Ui, t: &Translator, energy: bool, kits: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let label = |ui: &mut egui::Ui, key: &str| {
            ui.label(egui::RichText::new(t.text(key, None)).font(theme::regular(11.0)).color(theme::MUTED));
            ui.add_space(8.0);
        };
        // a mark goes down to the next row with its name, not without it
        let mark = |ui: &mut egui::Ui, size: Vec2, key: &str| {
            let name = ui.painter().layout_no_wrap(t.text(key, None), theme::regular(11.0), theme::MUTED).size().x;
            if ui.available_size_before_wrap().x < size.x + 4.0 + name {
                ui.end_row();
            }
            ui.allocate_exact_size(size, egui::Sense::hover()).0
        };
        let rect = mark(ui, vec2(22.0, 22.0), "pitch-legend-overall");
        if kits {
            ui.painter().rect_filled(Rect::from_center_size(rect.center(), vec2(22.0, 16.0)), 5.0, theme::position_color(3));
        } else {
            ui.painter().circle_filled(rect.center(), 10.0, theme::position_color(3));
        }
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "75", theme::bold(10.0), Color32::WHITE);
        label(ui, "pitch-legend-overall");
        let rect = mark(ui, vec2(28.0, 16.0), "pitch-legend-role");
        role_tag(ui.painter(), rect.center(), &widgets::role_short(t, neofoot_model::player::Role::DefensiveMidfielder));
        label(ui, "pitch-legend-role");
        if energy {
            let rect = mark(ui, vec2(30.0, 16.0), "pitch-legend-energy");
            let bar = Rect::from_center_size(rect.center(), vec2(28.0, 5.0));
            ui.painter().rect_filled(bar, 2.0, Color32::from_black_alpha(190));
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * 0.7, bar.height())), 2.0, theme::energy_color(70));
            label(ui, "pitch-legend-energy");
        }
        // full backs and centre backs share the color
        for (position, key) in [(0, "position-0"), (1, "pitch-legend-defence"), (3, "position-3"), (4, "position-4")] {
            let rect = mark(ui, vec2(10.0, 16.0), key);
            ui.painter().circle_filled(rect.center(), 4.5, theme::position_color(position));
            label(ui, key);
        }
    });
}

/// The tooltip of a player of the line-up or the substitutions: name, position and role, side
/// and age, Overall and energy, traits.
pub fn player_tooltip(ui: &mut egui::Ui, t: &Translator, world: &World, p: PlayerId) {
    use neofoot_i18n::args;
    let x = world.player(p);
    ui.label(egui::RichText::new(&x.name).font(theme::bold(13.0)).color(theme::TEXT));
    let line = t.text("player-line", Some(&args([("position", widgets::position_with_role(t, world, p)), ("side", widgets::side_short(t, x.side)), ("age", x.age.to_string())])));
    ui.label(egui::RichText::new(line).font(theme::regular(11.0)).color(theme::MUTED));
    ui.horizontal(|ui| {
        let overall = neofoot_engine::tactics::best_value(world, p);
        ui.label(egui::RichText::new(t.text("pitch-tip-overall", Some(&args([("value", overall)])))).font(theme::bold(12.0)).color(widgets::overall_color(overall, true)));
        ui.add_space(6.0);
        ui.label(egui::RichText::new(t.text("pitch-tip-energy", Some(&args([("value", x.fitness)])))).font(theme::bold(12.0)).color(theme::energy_color(x.fitness)));
    });
    let traits = format!("{}/{}", widgets::trait_short(t, x.trait1), widgets::trait_short(t, x.trait2));
    ui.label(egui::RichText::new(traits).font(theme::regular(11.0)).color(theme::MUTED));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_goalkeeper_wears_another_kit_and_a_kit_the_club_lacks_is_not_worn() {
        let id = |i| Some(egui::TextureId::User(i));
        let all = [id(0), id(1), id(2)];
        assert_eq!(worn(&all, 0), (Some(0), Some(2)));
        assert_eq!(worn(&all, 2), (Some(2), Some(1)));
        // a third kit chosen at another club
        assert_eq!(worn(&[id(0), id(1), None], 2), (Some(0), Some(1)));
        assert_eq!(worn(&[id(0), None, None], 0), (Some(0), Some(0)));
        assert_eq!(worn(&[None; 3], 0), (None, None));
    }

    #[test]
    fn no_place_of_the_line_up_covers_another() {
        for size in [vec2(580.0, 562.0), vec2(560.0, 400.0)] {
            let pitch = Rect::from_min_size(Pos2::ZERO, size);
            let side = kit_side(pitch);
            // the kit without its clear edge, and the name with the energy under it
            let boxes = |slot| {
                let c = kit_center(pitch, slot);
                let name = Rect::from_center_size(c + vec2(0.0, side / 2.0 + 11.5), vec2(124.0, 22.0));
                [Rect::from_center_size(c, vec2(side * 0.72, side * 0.9)), name]
            };
            for a in 1..=25 {
                assert!(boxes(a).iter().all(|r| r.top() >= 0.0 && r.bottom() <= size.y), "{a} leaves the pitch");
                for b in a + 1..=25 {
                    let covers = boxes(a).iter().any(|p| boxes(b).iter().any(|q| p.shrink(0.5).intersects(q.shrink(0.5))));
                    assert!(!covers, "{a} and {b} at {size:?}");
                    // nor takes its clicks and drops
                    let area = |slot| kit_area(kit_center(pitch, slot), side);
                    assert!(!area(a).shrink(0.5).intersects(area(b).shrink(0.5)), "the areas of {a} and {b} at {size:?}");
                }
            }
        }
    }
}
