//! Small pieces the screens share.

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::{ClubId, CompetitionId, MatchId};
use neofoot_model::mods::Pillar;
use neofoot_model::world::World;
use eframe::egui::{self, IntoAtoms as _};

use crate::game_files::GameFiles;
use crate::layout::{self, Layout};
use crate::screens::menu;
use crate::{glyphs, theme};

/// A picture of `assets/icons`, for the modern layout.
macro_rules! picture {
    ($name:literal) => {
        Some((concat!("bytes://icons/", $name, ".png"), &include_bytes!(concat!("../../assets/icons/", $name, ".png"))[..]))
    };
}

/// A club's display name, falling back to its country's name for national teams with empty `name`.
pub fn club_name(t: &Translator, world: &World, club: ClubId) -> String {
    let c = world.club(club);
    if c.name.trim().is_empty() && c.country >= 0 {
        neofoot_i18n::labels::country(t, c.country)
    } else {
        c.name.clone()
    }
}

/// The crest of the game's files at `size` points, or the country's flag for a national team without one.
fn club_picture(ctx: &egui::Context, files: &GameFiles, c: &neofoot_model::saved::Club, size: f32) -> Option<egui::Image<'static>> {
    if let Some(uri) = files.crest(ctx, &c.file_ref) {
        return Some(crate::screens::crest_volume::image(ctx, uri, size));
    }
    let flag = (c.team_file_id < 0 && c.country >= 0).then(|| files.jar_image(ctx, &format!("aflags/{}.png", c.country))).flatten();
    flag.map(egui::Image::new)
}

/// Paints a club's crest (or national flag for national teams) inside `rect`. Returns true if painted.
pub fn paint_club_badge(ui: &egui::Ui, files: &GameFiles, world: &World, club: ClubId, rect: egui::Rect) -> bool {
    let c = world.club(club);
    if let Some(design) = designed_crest(world, club) {
        crate::screens::crest_art::paint(ui, rect, design, &c.name);
        return true;
    }
    if let Some(picture) = club_picture(ui.ctx(), files, c, rect.height()) {
        picture.paint_at(ui, rect);
        true
    } else {
        false
    }
}

/// The procedural crest designed for a club (custom multiplayer club or rebranded satellite),
/// worn instead of the game's bundled picture.
pub fn designed_crest(world: &World, club: ClubId) -> Option<&neofoot_model::mods::CrestDesign> {
    let id = world.club(club).id;
    world
        .mods
        .custom_crests
        .get(&id)
        .or_else(|| world.mods.satellites.as_ref().and_then(|s| s.management(id)).and_then(|m| m.crest_design.as_ref()))
}

/// A club's crest, or its initial on the theme's card when the game has no picture.
pub fn crest(ui: &mut egui::Ui, files: &GameFiles, world: &World, club: ClubId, size: f32) {
    let c = world.club(club);
    // a satellite rebranded by its owner wears its generated crest
    if let Some(design) = designed_crest(world, club) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
        crate::screens::crest_art::paint(ui, rect, design, &c.name);
        return;
    }
    crest_original(ui, files, world, club, size);
}

/// The crest from the game's files, whatever the club's owner chose.
pub fn crest_original(ui: &mut egui::Ui, files: &GameFiles, world: &World, club: ClubId, size: f32) {
    let c = world.club(club);
    if let Some(picture) = club_picture(ui.ctx(), files, c, size) {
        ui.add(picture.fit_to_exact_size(egui::vec2(size, size)));
    } else {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), size / 2.0, theme::PANEL_HIGH);
        ui.painter().circle_stroke(rect.center(), size / 2.0 - 0.5, egui::Stroke::new(1.0, theme::GRID));
        let initial = c.name.chars().next().unwrap_or(' ').to_string();
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, initial, theme::bold(size * 0.45), theme::TEXT);
    }
}

/// `text` cut with "…" so that it fits in `max_width` with `font`.
pub fn fit_text(painter: &egui::Painter, text: &str, font: egui::FontId, max_width: f32) -> String {
    let width = |s: &str| painter.layout_no_wrap(s.to_owned(), font.clone(), egui::Color32::WHITE).size().x;
    if width(text) <= max_width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut keep = chars.len();
    while keep > 0 {
        keep -= 1;
        let cut = format!("{}…", chars[..keep].iter().collect::<String>().trim_end());
        if width(&cut) <= max_width {
            return cut;
        }
    }
    String::new()
}

/// A soft light behind a stadium's drawing.
pub fn glow(ui: &egui::Ui, center: egui::Pos2, radius: egui::Vec2) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, theme::ACCENT.gamma_multiply(0.30));
    const N: u32 = 48;
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + egui::vec2(a.cos() * radius.x, a.sin() * radius.y), egui::Color32::TRANSPARENT);
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    ui.painter().add(mesh);
}

/// A country's flag from the game jar (`/aflags/{id}.png`).
pub fn flag(ui: &mut egui::Ui, files: &GameFiles, id: i32, size: f32) {
    if let Some(uri) = files.jar_image(ui.ctx(), &format!("aflags/{id}.png")) {
        ui.add(egui::Image::new(uri).fit_to_exact_size(egui::vec2(size, size)));
    } else {
        ui.add_space(size);
    }
}

/// A competition's name: the saved one, or composed from the catalog for the competitions this
/// app created (the original composed them in Portuguese when it created them).
pub fn competition_name(t: &Translator, world: &World, c: CompetitionId) -> String {
    let label = world.competition_label(c);
    if !matches!(label, neofoot_model::labels::CompetitionLabel::Unnamed) {
        return neofoot_i18n::labels::competition(t, &label);
    }
    use neofoot_model::saved::CompetitionKind;
    let key = match world.competition(c).class {
        CompetitionKind::ChampionsLeague => "competition-kind-champions-league",
        CompetitionKind::EuropaLeague => "competition-kind-europa-league",
        CompetitionKind::ConferenceLeague => "competition-kind-conference-league",
        CompetitionKind::Libertadores => "competition-kind-libertadores",
        CompetitionKind::CopaSudamericana => "competition-kind-copa-sudamericana",
        CompetitionKind::CafChampionsLeague => "competition-kind-caf-champions",
        CompetitionKind::AfcChampionsLeague => "competition-kind-afc-champions",
        CompetitionKind::ConcacafChampionsCup => "competition-kind-concacaf-champions",
        CompetitionKind::OfcChampionsLeague => "competition-kind-ofc-champions",
        CompetitionKind::SuperCupE => "competition-kind-super-cup-e",
        CompetitionKind::SuperCupD => "competition-kind-super-cup-d",
        CompetitionKind::WorldCup => "competition-kind-world-cup",
        CompetitionKind::EuropeanChampionship => "competition-kind-euro",
        CompetitionKind::CopaAmerica => "competition-kind-copa-america",
        CompetitionKind::AfricaCupOfNations => "competition-kind-afcon",
        CompetitionKind::AsianCup => "competition-kind-asian-cup",
        CompetitionKind::GoldCup => "competition-kind-gold-cup",
        CompetitionKind::OceaniaNationsCup => "competition-kind-ofc-cup",
        CompetitionKind::NationsLeagueM | CompetitionKind::NationsLeagueN => "competition-kind-nations-league",
        CompetitionKind::Finalissima => "competition-kind-finalissima",
        CompetitionKind::EuroQualifiers
        | CompetitionKind::SouthAmericanQualifiers
        | CompetitionKind::AfricanQualifiers
        | CompetitionKind::AsianQualifiers
        | CompetitionKind::ConcacafQualifiers
        | CompetitionKind::OceaniaQualifiers => "competition-kind-qualifiers",
        _ => return neofoot_i18n::labels::competition(t, &label),
    };
    t.text(key, None)
}

/// The country of a national competition (league, cup, super cup, state or regional
/// championship), for its flag; none for the continental and world ones.
pub fn competition_country(world: &World, c: CompetitionId) -> Option<i32> {
    use neofoot_model::saved::CompetitionKind;
    let comp = world.competition(c);
    let country = match comp.class {
        CompetitionKind::NationalSuperCup => Some(comp.country),
        CompetitionKind::StateChampionship | CompetitionKind::RegionalCup => Some(neofoot_datapack::codes::BRAZIL),
        _ => comp.country_ref.map(|k| world.country(k).country),
    };
    country.filter(|&id| id >= 0)
}

/// A competition's flag, or its room when it has no country.
pub fn competition_flag(ui: &mut egui::Ui, files: &GameFiles, world: &World, c: CompetitionId, size: f32) {
    match competition_country(world, c) {
        Some(country) => flag(ui, files, country, size),
        None => {
            ui.add_space(size);
        }
    }
}

/// A drop-down of competitions with their flags: `shown` is the text when none is chosen. The
/// competition picked, if any.
#[allow(clippy::too_many_arguments)]
pub fn competition_picker(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, id: &str, width: f32, current: Option<CompetitionId>, shown: String, choices: &[CompetitionId]) -> Option<CompetitionId> {
    let mut picked = None;
    ui.horizontal(|ui| {
        if let Some(c) = current {
            competition_flag(ui, files, world, c, 16.0);
        }
        egui::ComboBox::from_id_salt(id).width(width).height(400.0).selected_text(shown).show_ui(ui, |ui| {
            fill_combo(ui);
            for &c in choices {
                ui.horizontal(|ui| {
                    competition_flag(ui, files, world, c, 16.0);
                    if ui.selectable_label(current == Some(c), competition_name(t, world, c)).clicked() {
                        picked = Some(c);
                    }
                });
            }
        });
    });
    picked
}

/// Port of `f.s.getNome()`: the league's name without "Campeonato ...", and the division.
pub fn stage_name(t: &Translator, world: &World, stage: neofoot_model::ids::StageId) -> String {
    let name = neofoot_i18n::labels::stage(t, &world.stage_label(stage));
    // not in the original: a cup's stage has no name of its own, so its competition's
    match world.stage(stage).competition {
        Some(c) if name.is_empty() => competition_name(t, world, c),
        _ => name,
    }
}

/// `aq.rI`: G, L, Z, M, A.
pub fn position_short(t: &Translator, position: i32) -> String {
    t.text(&format!("position-short-{position}"), None)
}

pub fn position_name(t: &Translator, position: i32) -> String {
    t.text(&format!("position-{position}"), None)
}

/// The role inside the position (`Motor.NOMES`).
pub fn role_name(t: &Translator, role: neofoot_model::player::Role) -> String {
    t.text(&format!("role-{}", role.index()), None)
}

/// The position's name, with the role when the position has two ("Meia (Volante)").
pub fn position_with_role(t: &Translator, world: &neofoot_model::world::World, p: neofoot_model::ids::PlayerId) -> String {
    let x = world.player(p);
    let (position, role) = (position_name(t, x.position), role_name(t, neofoot_engine::tactics::role(world, p)));
    if position == role { position } else { t.text("player-position-with-role", Some(&neofoot_i18n::args([("position", position), ("role", role)]))) }
}

pub fn role_short(t: &Translator, role: neofoot_model::player::Role) -> String {
    t.text(&format!("role-short-{}", role.index()), None)
}

/// `aq.rK`: D, E.
pub fn side_short(t: &Translator, side: i32) -> String {
    t.text(&format!("side-short-{side}"), None)
}

/// `aq.qN`: the traits' abbreviations.
pub fn trait_short(t: &Translator, id: i32) -> String {
    t.text(&format!("trait-short-{id}"), None)
}

/// The picture of a trait (`assets/traits`), for the modern layout.
fn trait_picture(id: i32) -> Option<menu::Picture> {
    macro_rules! picture {
        ($name:literal) => {
            Some((concat!("bytes://traits/", $name, ".png"), &include_bytes!(concat!("../../assets/traits/", $name, ".png"))[..]))
        };
    }
    match id {
        0 => picture!("positioning"),
        1 => picture!("penalty-saving"),
        2 => picture!("reflexes"),
        3 => picture!("coming-out"),
        4 => picture!("playmaking"),
        5 => picture!("heading"),
        6 => picture!("crossing"),
        7 => picture!("tackling"),
        8 => picture!("dribbling"),
        9 => picture!("finishing"),
        10 => picture!("marking"),
        11 => picture!("passing"),
        12 => picture!("stamina"),
        13 => picture!("speed"),
        _ => None,
    }
}

/// A combo of the traits by name, with their pictures in the modern layout.
pub fn trait_combo(ui: &mut egui::Ui, id: &str, t: &Translator, any: &str, value: &mut Option<i32>, items: &[(i32, String)]) {
    let entry = |id: i32, name: &str, side: f32| -> egui::Atoms<'static> {
        let name = name.to_owned();
        match trait_picture(id).filter(|_| layout::current() == Layout::Modern) {
            Some((uri, bytes)) => (egui::Image::from_bytes(uri, bytes).fit_to_exact_size(egui::Vec2::splat(side)), name).into_atoms(),
            None => name.into_atoms(),
        }
    };
    let any = t.text(any, None);
    // no taller than the text, or the combo would grow with a trait chosen
    let shown = value.and_then(|v| items.iter().find(|(x, _)| *x == v)).map_or_else(|| any.clone().into_atoms(), |(v, name)| entry(*v, name, 15.0));
    egui::ComboBox::from_id_salt(id).width(ui.available_width() - 8.0).height(400.0).selected_text(shown).show_ui(ui, |ui| {
        // the rows close together, for all the traits to show without scrolling, and of a height of
        // their own: the list is measured before its pictures load
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.spacing_mut().button_padding.y = 2.0;
        ui.spacing_mut().interact_size.y = 24.0;
        ui.selectable_value(value, None, any);
        for (v, name) in items {
            ui.selectable_value(value, Some(*v), entry(*v, name, 18.0));
        }
    });
}

/// A player's traits by their abbreviations, ending at `right`: each after its picture in the
/// modern layout.
pub fn paint_traits(painter: &egui::Painter, t: &Translator, right: egui::Pos2, traits: [i32; 2], font: egui::FontId) {
    if layout::current() != Layout::Modern {
        let text = format!("{} / {}", trait_short(t, traits[0]), trait_short(t, traits[1]));
        painter.text(right, egui::Align2::RIGHT_CENTER, text, font, theme::TEXT);
        return;
    }
    let mut x = right.x;
    for id in traits.into_iter().rev() {
        let name = painter.text(egui::pos2(x, right.y), egui::Align2::RIGHT_CENTER, trait_short(t, id), font.clone(), theme::TEXT);
        let picture = egui::Rect::from_center_size(egui::pos2(name.left() - 12.0, right.y), egui::Vec2::splat(18.0));
        menu::modern_picture(painter, picture, trait_picture(id), true);
        x = picture.left() - 7.0;
    }
}

/// The width of a table's column of traits: with the pictures of the modern layout, or the
/// abbreviations alone.
pub fn traits_column() -> f32 {
    if layout::current() == Layout::Modern { TRAITS_WITH_PICTURES } else { TRAITS_AS_TEXT }
}

const TRAITS_WITH_PICTURES: f32 = 102.0;
const TRAITS_AS_TEXT: f32 = 58.0;

/// Whether a table narrower than its columns leaves the traits' pictures out: what they take.
pub fn traits_pictures_room() -> f32 {
    traits_column() - TRAITS_AS_TEXT
}

/// A player's traits in the cell of a table: one under the other's in every row, each after its
/// picture; the abbreviations alone in the classic layout and in a cell without the room.
pub fn paint_traits_cell(painter: &egui::Painter, t: &Translator, cell: egui::Rect, traits: [i32; 2], font: egui::FontId, color: egui::Color32) {
    paint_traits_marked(painter, t, cell, traits, font, color, None);
}

/// [`paint_traits_cell`] with the trait that matters there, `marked`, in the color of the stars.
pub fn paint_traits_marked(painter: &egui::Painter, t: &Translator, cell: egui::Rect, traits: [i32; 2], font: egui::FontId, color: egui::Color32, marked: Option<i32>) {
    let color_of = |id: i32| if marked == Some(id) { theme::STAR } else { color };
    const PICTURE: f32 = 16.0;
    const STEP: f32 = 47.0;
    if layout::current() != Layout::Modern || cell.width() < TRAITS_WITH_PICTURES - 1.0 {
        let text = format!("{}/{}", trait_short(t, traits[0]), trait_short(t, traits[1]));
        let color = traits.into_iter().find(|&id| marked == Some(id)).map_or(color, color_of);
        painter.text(cell.center(), egui::Align2::CENTER_CENTER, text, font, color);
        return;
    }
    let left = cell.center().x - STEP + 1.0;
    for (i, id) in traits.into_iter().enumerate() {
        let x = left + STEP * i as f32;
        menu::modern_picture(painter, egui::Rect::from_center_size(egui::pos2(x + PICTURE / 2.0, cell.center().y), egui::Vec2::splat(PICTURE)), trait_picture(id), true);
        painter.text(egui::pos2(x + PICTURE + 4.0, cell.center().y), egui::Align2::LEFT_CENTER, trait_short(t, id), font.clone(), color_of(id));
    }
}

/// The ball of the drawn scenes.
pub fn paint_ball(painter: &egui::Painter, rect: egui::Rect) {
    if !menu::modern_picture(painter, rect, Some(("bytes://opening/ball.png", &include_bytes!("../../assets/opening/ball.png")[..])), true) {
        paint_icon(painter, rect, crate::glyphs::SOCCER_BALL, egui::Color32::WHITE);
    }
}

/// A value from 0 to 100 as a bar over `rect` with `text` on it.
pub fn bar_at(ui: &mut egui::Ui, rect: egui::Rect, value: i32, text: &str, color: egui::Color32) {
    if modern_bars() {
        paint_inset_bar(ui.painter(), rect, value, text, color);
        return;
    }
    ui.put(rect, egui::ProgressBar::new(value.clamp(0, 100) as f32 / 100.0).desired_width(rect.width()).fill(color).text(text));
}

/// "2 x 1", or "x" when not played (`I.t(false)`).
pub fn score(world: &World, m: MatchId) -> String {
    let g = world.game_match(m);
    if g.played { format!("{} x {}", g.home_goals, g.away_goals) } else { "x".to_owned() }
}

/// The first leg of a tie's second leg, with its clubs: "Vitória 2 x 1 Vasco".
pub fn first_leg_text(t: &Translator, world: &World, m: MatchId) -> Option<String> {
    first_leg_with(t, world, m, |name| name.to_owned())
}

/// [`first_leg_text`] in `max_width`: the clubs' names are cut, never the goals.
pub fn first_leg_fitted(painter: &egui::Painter, t: &Translator, world: &World, m: MatchId, font: egui::FontId, max_width: f32) -> Option<String> {
    let width = |s: String| painter.layout_no_wrap(s, font.clone(), egui::Color32::WHITE).size().x;
    let whole = first_leg_text(t, world, m)?;
    if width(whole.clone()) <= max_width {
        return Some(whole);
    }
    let goals = width(first_leg_with(t, world, m, |_| String::new())?);
    first_leg_with(t, world, m, |name| fit_text(painter, name, font.clone(), (max_width - goals) / 2.0))
}

fn first_leg_with(t: &Translator, world: &World, m: MatchId, name: impl Fn(&str) -> String) -> Option<String> {
    let first = world.game_match(crate::view::first_leg(world, m)?);
    let club = |c: neofoot_model::ids::ClubId| name(&world.club(c).name);
    let values = [("home", club(first.home?)), ("home-goals", first.home_goals.to_string()), ("away-goals", first.away_goals.to_string()), ("away", club(first.away?))];
    Some(t.text("first-leg-score", Some(&args(values))))
}

/// A rating colored like the game's NM column: red below 5, green above 7.
pub fn rating_color(rating: f64) -> egui::Color32 {
    if rating < 5.0 {
        theme::TEXT_RED
    } else if rating > 7.0 {
        theme::TEXT_GREEN
    } else {
        theme::TEXT
    }
}

/// A picture of the game's jar at a size.
pub fn jar_icon(ui: &mut egui::Ui, files: &GameFiles, path: &str, size: f32) {
    if let Some(uri) = files.jar_image(ui.ctx(), path) {
        ui.add(egui::Image::new(uri).fit_to_exact_size(egui::vec2(size, size)));
    } else {
        ui.add_space(size);
    }
}

/// A clickable button with a jar image.
pub fn jar_button(ui: &mut egui::Ui, files: &GameFiles, path: &str, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(rect, 3.0, theme::HOVER);
    }
    if let Some(uri) = files.jar_image(ui.ctx(), path) {
        egui::Image::new(uri).fit_to_exact_size(egui::vec2(size, size)).paint_at(ui, rect);
    }
    response
}

/// Whether the bars of a value are drawn as [`paint_inset_bar`].
pub fn modern_bars() -> bool {
    layout::current() == Layout::Modern
}

/// The size of an Overall's badge.
const OVERALL_BADGE: egui::Vec2 = egui::vec2(30.0, 16.0);

/// The Overall on a badge of its color; in the classic layout only the number, in `font`.
pub fn paint_overall(painter: &egui::Painter, center: egui::Pos2, value: i32, font: egui::FontId) {
    if layout::current() == Layout::Classic {
        painter.text(center, egui::Align2::CENTER_CENTER, value.to_string(), font, theme::rating_color(value));
        return;
    }
    const RADIUS: u8 = 4;
    let (left, right, text) = theme::overall_badge(value);
    let badge = egui::Rect::from_center_size(center, OVERALL_BADGE);
    if left == right {
        painter.rect_filled(badge, RADIUS, left);
    } else {
        // the round ends in one color each, the passage from one to the other between them
        let middle = badge.shrink2(egui::vec2(RADIUS as f32, 0.0));
        painter.rect_filled(badge.with_max_x(middle.left()), egui::CornerRadius { nw: RADIUS, sw: RADIUS, ne: 0, se: 0 }, left);
        painter.rect_filled(badge.with_min_x(middle.right()), egui::CornerRadius { nw: 0, sw: 0, ne: RADIUS, se: RADIUS }, right);
        let mut mesh = egui::Mesh::default();
        for (corner, color) in [(middle.left_top(), left), (middle.right_top(), right), (middle.right_bottom(), right), (middle.left_bottom(), left)] {
            mesh.colored_vertex(corner, color);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    }
    painter.text(center, egui::Align2::CENTER_CENTER, value.to_string(), theme::bold(11.0), text);
}

/// The color of an Overall drawn without its badge, over the dark panels: `light` for a text.
pub fn overall_color(value: i32, light: bool) -> egui::Color32 {
    if layout::current() == Layout::Classic {
        return theme::rating_color(value);
    }
    let (_, color, _) = theme::overall_badge(value);
    if light && value < 90 { color.lerp_to_gamma(egui::Color32::WHITE, 0.45) } else { color }
}

/// The height of [`paint_inset_bar`], and the dark edge the same all around its blue part.
const INSET_BAR: f32 = 16.0;
const INSET_EDGE: f32 = 2.0;

/// How long the blue part of an inset bar is: at least what its number takes, `text` wide.
fn inset_length(bar: f32, height: f32, value: i32, text: f32) -> f32 {
    let room = bar - 2.0 * INSET_EDGE;
    (room * value.clamp(0, 100) as f32 / 100.0).max(text + 12.0).max(height - 2.0 * INSET_EDGE).min(room)
}

/// The bars of the modern layout, for a value from 0 to 100: a blue part in relief set into a
/// dark groove, with the number at its end. Another `color` than the accent takes its place.
pub fn paint_inset_bar(painter: &egui::Painter, cell: egui::Rect, value: i32, text: &str, color: egui::Color32) {
    let bar = egui::Rect::from_center_size(cell.center(), egui::vec2(cell.width(), cell.height().min(INSET_BAR)));
    let text = painter.layout_no_wrap(text.to_owned(), theme::bold(if bar.height() < INSET_BAR { 10.0 } else { 11.0 }), egui::Color32::WHITE);
    paint_pill(painter, bar, egui::Color32::from_rgb(0x05, 0x08, 0x10), egui::Color32::from_rgb(0x11, 0x19, 0x2b));
    let mut fill = bar.shrink(INSET_EDGE);
    fill.set_width(inset_length(bar.width(), bar.height(), value, text.size().x));
    let (top, bottom) = if color == theme::ACCENT {
        (egui::Color32::from_rgb(0x5b, 0x9b, 0xff), egui::Color32::from_rgb(0x25, 0x63, 0xd8))
    } else {
        (color.lerp_to_gamma(egui::Color32::WHITE, 0.12), color.lerp_to_gamma(egui::Color32::BLACK, 0.35))
    };
    paint_pill(painter, fill, top, bottom);
    painter.galley(egui::pos2(fill.right() - 6.0 - text.size().x, fill.center().y - text.size().y / 2.0), text, egui::Color32::WHITE);
}

/// A rect with round ends, from one color at the top to another at the bottom.
fn paint_pill(painter: &egui::Painter, rect: egui::Rect, top: egui::Color32, bottom: egui::Color32) {
    const STEPS: u32 = 12;
    let radius = rect.height() / 2.0;
    let half_pixel = 0.5 / painter.pixels_per_point();
    let mut mesh = egui::Mesh::default();
    for (center, start) in [(rect.right() - radius, -0.25), (rect.left() + radius, 0.25)] {
        for i in 0..=STEPS {
            let out = egui::Vec2::angled((start + 0.5 * i as f32 / STEPS as f32) * std::f32::consts::TAU);
            let edge = egui::pos2(center, rect.center().y) + out * radius;
            // the edge fades within a pixel, as egui's own shapes
            let inside = edge - out * half_pixel;
            mesh.colored_vertex(inside, top.lerp_to_gamma(bottom, ((inside.y - rect.top()) / rect.height()).clamp(0.0, 1.0)));
            mesh.colored_vertex(edge + out * half_pixel, egui::Color32::TRANSPARENT);
        }
    }
    let points = 2 * (STEPS + 1);
    for i in 0..points {
        let next = (i + 1) % points;
        if i > 0 && next > 0 {
            mesh.add_triangle(0, 2 * i, 2 * next);
        }
        mesh.add_triangle(2 * i, 2 * i + 1, 2 * next + 1);
        mesh.add_triangle(2 * i, 2 * next + 1, 2 * next);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The confidence bars of the club panel: a dark track filled with the club's text color and
/// the percentage on it (`Visual.barra`).
pub fn club_bar(ui: &mut egui::Ui, value: i32, color: egui::Color32) -> egui::Response {
    if modern_bars() {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(122.0), 15.0), egui::Sense::hover());
        paint_inset_bar(ui.painter(), rect, value, &format!("{value}%"), theme::ACCENT);
        return response;
    }
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(122.0), 14.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::HEADER);
    let fill = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * value.clamp(0, 100) as f32 / 100.0, rect.height()));
    ui.painter().rect_filled(fill, 0.0, color);
    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, color), egui::StrokeKind::Inside);
    let light = color.r() as u32 + color.g() as u32 + color.b() as u32 > 380;
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, format!("{value}%"), theme::regular(9.0), if light { theme::HEADER } else { theme::TEXT });
    response
}

/// The energy column: a slim bar colored by what is left, with the percentage.
pub fn energy_bar(ui: &mut egui::Ui, value: i32) {
    paint_energy_bar(ui.painter(), ui.max_rect(), value);
}

pub fn paint_energy_bar(painter: &egui::Painter, cell: egui::Rect, value: i32) {
    let rect = egui::Rect::from_center_size(cell.center(), egui::vec2((cell.width() - 12.0).max(20.0), 13.0));
    painter.rect_filled(rect, 1.0, theme::HEADER);
    let fill = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * value.clamp(0, 100) as f32 / 100.0, rect.height()));
    painter.rect_filled(fill, 1.0, theme::energy_color(value));
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, format!("{value}%"), theme::regular(9.0), egui::Color32::WHITE);
}

/// `best.aq` round names, as catalog keys (`ps`, `px`, `py`, `pz`, `pA`, `pB`, `pC`, `pD`,
/// `pX`, `abY`).
const ROUNDS_PS: [&str; 7] = ["preliminary-1", "preliminary-2", "pre-round-of-16", "round-of-16", "quarterfinal", "semifinal", "final"];
const ROUNDS_PX: [&str; 7] = ["preliminary-stage", "first-stage", "pre-round-of-16", "round-of-16", "quarterfinal", "semifinal", "final"];
const ROUNDS_FROM_FIRST_STAGE: [&str; 6] = ["first-stage", "pre-round-of-16", "round-of-16", "quarterfinal", "semifinal", "final"];

fn default_round_names(phase_code: i32, last_round: i32) -> &'static [&'static str] {
    match (phase_code, last_round) {
        (1068, _) => &["playoff-decider"],
        (6006, _) => &["pre-round-of-16"],
        (neofoot_simulation::champions_2024::PLAYOFF, _) => &["league-playoff"],
        (_, 6) => &ROUNDS_PX,
        (_, 5) => &ROUNDS_FROM_FIRST_STAGE,
        (_, 4) => &ROUNDS_FROM_FIRST_STAGE[1..],
        (_, 3) => &ROUNDS_FROM_FIRST_STAGE[2..],
        (_, 2) => &ROUNDS_FROM_FIRST_STAGE[3..],
        (_, 1) => &ROUNDS_FROM_FIRST_STAGE[4..],
        (_, 0) => &["decider"],
        _ => &ROUNDS_PS,
    }
}

/// `L.io()`: the round a stage is at, "3ª rodada" for a table (`f.s`) or the knockout round with
/// its leg (`f.z`, names from `zB()`; `at.b(L)` never gives its own).
pub fn round_text(t: &Translator, world: &World, stage: neofoot_model::ids::StageId) -> String {
    let s = world.stage(stage);
    round_text_at(t, world, stage, s.round, s.leg)
}

/// [`round_text`] for a given round and leg (a table's round from 1, a knockout's from 0).
fn round_text_at(t: &Translator, world: &World, stage: neofoot_model::ids::StageId, round: i32, leg: i32) -> String {
    let s = world.stage(stage);
    if s.class == neofoot_model::saved::StageKind::League {
        return t.text("round-league", Some(&args([("round", round.to_string())])));
    }
    // the original writes ZG back from 7 to 6 here, a getter with a side effect; the screen only
    // reads, so it uses 6 without storing it
    let last = if s.last_round == 7 { 6 } else { s.last_round };
    let names = default_round_names(s.phase_code, last);
    let index = (names.len() as i32 - 1 - last + round).clamp(0, names.len() as i32 - 1) as usize;
    let mut key = names[index];
    if last == 0 && round == 0 && (s.competition_kind == 4 || s.competition_kind == 5) {
        key = names[0];
    }
    if last == 1 && s.competition_kind == 4 && round == 0 {
        key = "preliminary-r1";
    }
    if last == 1 && s.competition_kind == 4 && round == 1 {
        key = "preliminary-r2";
    }
    let name = t.text(&format!("round-name-{key}"), None);
    let two_legged = usize::try_from(round).ok().and_then(|r| s.rounds.get(r)).is_some_and(|r| r.two_legged);
    if two_legged { t.text("round-leg", Some(&args([("name", name), ("leg", leg.to_string())]))) } else { name }
}

/// `I.hI()`: the competition and the round of a match.
pub fn match_round_text(t: &Translator, world: &World, m: neofoot_model::ids::MatchId) -> String {
    let g = world.game_match(m);
    let competition = g.competition.map(|c| competition_name(t, world, c)).unwrap_or_default();
    match g.stage {
        Some(st) => {
            // not the stage's current round, which moves on when the day's matches end: the
            // match's own (its day among the table's, its round and leg in the knockout)
            let s = world.stage(st);
            let (round, leg) = if s.class == neofoot_model::saved::StageKind::League {
                let at = s.numbers.iter().position(|&d| d == g.day).map(|i| i as i32 + 1);
                (at.unwrap_or(s.round), s.leg)
            } else {
                let found = s.rounds.iter().enumerate().find_map(|(i, r)| {
                    if r.first_leg.contains(&m) {
                        Some((i as i32, 1))
                    } else if r.second_leg.contains(&m) {
                        Some((i as i32, 2))
                    } else {
                        None
                    }
                });
                found.unwrap_or((s.round, s.leg))
            };
            t.text("match-round", Some(&args([("competition", competition), ("round", round_text_at(t, world, st, round, leg))])))
        }
        None => competition,
    }
}

/// The top of a dialog: an icon (`glyphs`), the title, and a close button on the right. True
/// when the close button was clicked.
pub fn dialog_title(ui: &mut egui::Ui, files: &GameFiles, icon: Option<&str>, title: &str) -> bool {
    dialog_title_with(ui, files, icon, title, |_| {})
}

/// `dialog_title` of the windows of a club's stadium: in the modern layout its icon is the club's
/// own stadium, when the data packs have its drawing.
pub fn stadium_title(ui: &mut egui::Ui, files: &GameFiles, world: &World, club: ClubId, title: &str) -> bool {
    let modern = layout::current() == Layout::Modern;
    let own = modern.then(|| files.own_stadium(ui.ctx(), &world.club(club).file_ref)).flatten();
    let Some(uri) = own else { return dialog_title(ui, files, Some(glyphs::STADIUM), title) };
    title_row(
        ui,
        |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(30.0, 24.0), egui::Sense::hover());
            if let Some(image) = crate::screens::crest_volume::scaled_down(ui.ctx(), &uri, rect.width()) {
                image.paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), rect.width())));
            }
            ui.add_space(6.0);
        },
        title,
        |_| {},
    )
}

/// `dialog_title` with more after the title (a counter, a status).
pub fn dialog_title_with(ui: &mut egui::Ui, files: &GameFiles, icon: Option<&str>, title: &str, after: impl FnOnce(&mut egui::Ui)) -> bool {
    let _ = files;
    title_row(
        ui,
        |ui| {
            if let Some(glyph) = icon {
                icon_glyph(ui, glyph, 24.0, theme::ACCENT);
                ui.add_space(6.0);
            }
        },
        title,
        after,
    )
}

/// A window's title between what comes before and after it, and the close button at the end; true
/// when it was clicked.
fn title_row(ui: &mut egui::Ui, before: impl FnOnce(&mut egui::Ui), title: &str, after: impl FnOnce(&mut egui::Ui)) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        before(ui);
        ui.label(egui::RichText::new(title).font(theme::bold(18.0)).color(theme::TEXT));
        after(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = close_button(ui);
        });
    });
    ui.add_space(10.0);
    close
}

/// A slider with two handles over `min..=max`; the handle nearest the press moves. Returns true
/// when the range changed.
pub fn range_slider(ui: &mut egui::Ui, range: &mut (i32, i32), min: i32, max: i32, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::click_and_drag());
    let track = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width() - 16.0, 4.0));
    let to_x = |v: i32| track.left() + track.width() * (v - min) as f32 / (max - min).max(1) as f32;
    let to_v = |x: f32| (min as f32 + ((x - track.left()) / track.width()).clamp(0.0, 1.0) * (max - min) as f32).round() as i32;
    let before = *range;
    if let Some(pos) = response.interact_pointer_pos() {
        let id = response.id.with("handle");
        // the handle picked when the press starts stays picked through the drag
        let high = if response.drag_started() || response.clicked() || !ui.memory(|m| m.data.get_temp::<bool>(id).is_some()) {
            let pick = (pos.x - to_x(range.1)).abs() < (pos.x - to_x(range.0)).abs() || (range.0 == range.1 && pos.x > to_x(range.1));
            ui.memory_mut(|m| m.data.insert_temp(id, pick));
            pick
        } else {
            ui.memory(|m| m.data.get_temp::<bool>(id)).unwrap_or(false)
        };
        let v = to_v(pos.x);
        if high {
            range.1 = v.max(range.0);
        } else {
            range.0 = v.min(range.1);
        }
    }
    if response.drag_stopped() {
        ui.memory_mut(|m| m.data.remove::<bool>(response.id.with("handle")));
    }
    let p = ui.painter();
    p.rect_filled(track, 2.0, theme::HEADER);
    let filled = egui::Rect::from_x_y_ranges(to_x(range.0)..=to_x(range.1), track.y_range());
    p.rect_filled(filled, 2.0, theme::ACCENT);
    for v in [range.0, range.1] {
        let c = egui::pos2(to_x(v), rect.center().y);
        p.circle_filled(c, 7.0, theme::TEXT);
        p.circle_stroke(c, 7.0, egui::Stroke::new(2.0, theme::ACCENT));
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    *range != before
}

/// Not in the original: the up and down arrows move a table's selected row. The row they lead to
/// this frame, None when they were not pressed. They are left alone while a text is being typed,
/// a menu is open, or a window covers the table.
pub fn arrow_row(ui: &egui::Ui, rows: usize, selected: Option<usize>) -> Option<usize> {
    let ctx = ui.ctx();
    if rows == 0 || ctx.memory(|m| m.focused()).is_some() || egui::Popup::is_any_open(ctx) {
        return None;
    }
    // every window is centered, so the one at the center of the screen is the one in use
    if ctx.layer_id_at(ctx.content_rect().center()).is_some_and(|top| top != ui.layer_id()) {
        return None;
    }
    let presses = |key| ctx.input_mut(|i| i.count_and_consume_key(egui::Modifiers::NONE, key));
    let (up, down) = (presses(egui::Key::ArrowUp), presses(egui::Key::ArrowDown));
    if up == down {
        return None;
    }
    let row = match selected {
        Some(i) => (i + down).saturating_sub(up).min(rows - 1),
        None => 0,
    };
    ctx.request_repaint();
    Some(row)
}

/// Scrolls just enough to show a row of a `show_rows` list, asked before its rows are painted;
/// `first` is the first row painted.
pub fn scroll_to_row(ui: &egui::Ui, first: usize, row: usize, height: f32) {
    let top = ui.max_rect().top() + (row as f32 - first as f32) * height;
    ui.scroll_to_rect(egui::Rect::from_min_size(egui::pos2(ui.max_rect().left(), top), egui::vec2(1.0, height)), None);
}

/// A picture of the game's jar painted into `rect`.
pub fn paint_jar_image(ui: &mut egui::Ui, files: &GameFiles, path: &str, rect: egui::Rect) {
    if let Some(uri) = files.jar_image(ui.ctx(), path) {
        egui::Image::new(uri).fit_to_exact_size(rect.size()).paint_at(ui, rect);
    }
}

/// Makes the entries of a combo take its whole width, so that the scroll bar stays at its right
/// edge. A list of plain labels does it alone; one of rows (a flag, then the name) shrinks to them.
pub fn fill_combo(ui: &mut egui::Ui) {
    ui.set_min_width(ui.available_width());
}

/// An entry of a toolbar menu (the game's popup menus): a row as wide as the menu's longest
/// text, lit under the mouse. Entries not ported yet are greyed out and say so. True when clicked.
pub fn menu_entry(ui: &mut egui::Ui, text: &str, enabled: bool, not_ported: &str) -> bool {
    let color = if enabled { theme::TEXT } else { theme::MUTED };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::regular(13.0), color);
    // egui measures a menu before showing it: the longest text gives the width of every row
    let least = (galley.size().x + 20.0).max(140.0);
    let width = if ui.is_sizing_pass() { least } else { ui.available_width().max(least) };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 26.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let hover = crate::motion::toward(ui.ctx(), response.id, enabled && response.hovered(), crate::motion::HOVER);
    if hover > 0.0 {
        ui.painter().rect_filled(rect, 6.0, crate::motion::mix(egui::Color32::TRANSPARENT, theme::SELECTION, hover));
    }
    ui.painter().galley(egui::pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0), galley, color);
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    } else {
        response.on_hover_text(not_ported);
        false
    }
}

/// The thin line between the groups of a menu.
pub fn menu_separator(ui: &mut egui::Ui) {
    let width = if ui.is_sizing_pass() { 0.0 } else { ui.available_width() };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 5.0), egui::Sense::hover());
    ui.painter().line_segment([rect.left_center(), rect.right_center()], egui::Stroke::new(1.0, theme::BORDER));
}

/// A position's letter on a rounded badge in its color.
pub fn paint_position_badge(painter: &egui::Painter, t: &Translator, center: egui::Pos2, position: i32) {
    let rect = egui::Rect::from_center_size(center, egui::vec2(20.0, 18.0));
    painter.rect_filled(rect, 5.0, theme::position_color(position));
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, position_short(t, position), theme::bold(10.0), egui::Color32::WHITE);
}

/// `aq.rC`, `aq.rE`, `aq.rD`: the style, the marking and where to attack (`ah.kj()[1..=3]`).
const TACTICS: [(&str, &[&str]); 3] = [
    ("lineup-play-style", &["lineup-style-balanced", "lineup-style-all-out-attack", "lineup-style-counter-attack"]),
    ("lineup-marking", &["lineup-marking-light", "lineup-marking-heavy", "lineup-marking-very-heavy"]),
    ("lineup-attack-focus", &["lineup-attack-center", "lineup-attack-flanks"]),
];

/// The picture of a tactic (`assets/tactics`) by its catalog key, for the modern layout.
fn tactic_picture(key: &str) -> Option<menu::Picture> {
    macro_rules! picture {
        ($name:literal) => {
            Some((concat!("bytes://tactics/", $name, ".png"), &include_bytes!(concat!("../../assets/tactics/", $name, ".png"))[..]))
        };
    }
    match key {
        "lineup-style-balanced" => picture!("balanced"),
        "lineup-style-all-out-attack" => picture!("all-out-attack"),
        "lineup-style-counter-attack" => picture!("counter-attack"),
        "lineup-marking-light" => picture!("marking-light"),
        "lineup-marking-heavy" => picture!("marking-heavy"),
        "lineup-marking-very-heavy" => picture!("marking-very-heavy"),
        "lineup-attack-center" => picture!("center"),
        "lineup-attack-flanks" => picture!("flanks"),
        _ => None,
    }
}

/// A tactic's name, after its picture in the modern layout.
fn tactic(t: &Translator, key: &str, side: f32) -> egui::Atoms<'static> {
    let name = t.text(key, None);
    match tactic_picture(key).filter(|_| layout::current() == Layout::Modern) {
        Some((uri, bytes)) => (egui::Image::from_bytes(uri, bytes).fit_to_exact_size(egui::Vec2::splat(side)), name).into_atoms(),
        None => name.into_atoms(),
    }
}

/// `Taticas.texto(int[])`: a club's style, marking and where it attacks on one line, each clamped
/// as `estilo`, `marcacao` and `concentrar` do.
pub fn tactics_line(ui: &mut egui::Ui, t: &Translator, tactics: &[i32]) {
    for (i, (_, keys)) in TACTICS.iter().enumerate() {
        let current = (tactics.get(i + 1).copied().unwrap_or(0).max(0) as usize).min(keys.len() - 1);
        ui.add_space(6.0);
        if let Some(picture) = tactic_picture(keys[current]).filter(|_| layout::current() == Layout::Modern) {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(17.0), egui::Sense::hover());
            menu::modern_picture(ui.painter(), rect, Some(picture), true);
        }
        let name = if i == 1 { t.text("match-substitutions-marking", Some(&args([("marking", current as i32)]))) } else { t.text(keys[current], None) };
        ui.label(egui::RichText::new(name).font(theme::regular(12.0)).color(theme::TEXT));
    }
}

/// The three tactics combos side by side (`bz.Bg`, `Bh`, `Bi`; `cD.Do`, `Dp`, `Dn`): each
/// writes its index into `kj()[1..=3]`.
pub fn tactics_combos(ui: &mut egui::Ui, t: &Translator, id: &str, tactics: &mut Vec<i32>) {
    if tactics.len() < 4 {
        tactics.resize(4, 0);
    }
    let width = ((ui.available_width() - 24.0) / 3.0).clamp(110.0, 170.0);
    ui.horizontal_top(|ui| {
        for (i, (label, keys)) in TACTICS.iter().enumerate() {
            let index = i + 1;
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.label(egui::RichText::new(t.text(label, None)).font(theme::bold(12.0)).color(theme::MUTED));
                let current = (tactics[index].max(0) as usize).min(keys.len() - 1);
                egui::ComboBox::from_id_salt((id, index)).width(width - 8.0).selected_text(tactic(t, keys[current], 15.0)).show_ui(ui, |ui| {
                    // of a height of their own: the list is measured before its pictures load
                    ui.spacing_mut().interact_size.y = 24.0;
                    for (k, key) in keys.iter().enumerate() {
                        if ui.selectable_label(current == k, tactic(t, key, 18.0)).clicked() {
                            tactics[index] = k as i32;
                        }
                    }
                });
            });
            ui.add_space(8.0);
        }
    });
}

/// The dialogs' close button: a cross that lights under the mouse. True when clicked.
pub fn close_button(ui: &mut egui::Ui) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
    let hover = crate::motion::toward(ui.ctx(), response.id, response.hovered(), crate::motion::HOVER);
    ui.painter().rect_filled(rect, 6.0, crate::motion::mix(egui::Color32::TRANSPARENT, theme::PANEL_HIGH, hover));
    let c = rect.center();
    let stroke = egui::Stroke::new(1.8, crate::motion::mix(theme::MUTED, theme::TEXT, hover));
    ui.painter().line_segment([c + egui::vec2(-6.0, -6.0), c + egui::vec2(6.0, 6.0)], stroke);
    ui.painter().line_segment([c + egui::vec2(-6.0, 6.0), c + egui::vec2(6.0, -6.0)], stroke);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// An icon (`glyphs`) painted centered in `rect`; its picture in the modern layout.
pub fn paint_icon(painter: &egui::Painter, rect: egui::Rect, glyph: &str, color: egui::Color32) {
    if !paint_icon_picture(painter, rect, glyph, color) {
        paint_glyph(painter, rect, glyph, color);
    }
}

/// The picture of an icon, in the modern layout; false when the glyph is the one to show. The
/// gray or see-through colors of what is off or already read dim it.
pub fn paint_icon_picture(painter: &egui::Painter, rect: egui::Rect, glyph: &str, color: egui::Color32) -> bool {
    let gray_when_on = matches!(glyph, glyphs::USERS | glyphs::COPY);
    let on = color.is_opaque() && color != theme::GRID && (color != theme::MUTED || gray_when_on);
    menu::modern_picture(painter, rect, icon_picture(glyph, color), on)
}

/// The glyph of an icon in `color`, in every layout.
pub fn paint_glyph(painter: &egui::Painter, rect: egui::Rect, glyph: &str, color: egui::Color32) {
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, glyph, theme::icon_font(rect.height()), color);
}

/// The picture of an icon in the modern layout: the toolbar's (`assets/menu`) or one of
/// `assets/icons`. The color tells apart the two that change with what they show.
fn icon_picture(glyph: &str, color: egui::Color32) -> Option<menu::Picture> {
    match glyph {
        glyphs::CASH => picture!("cash"),
        glyphs::MESSAGES => picture!("messages"),
        glyphs::LINEUP => picture!("lineup"),
        glyphs::HEAD_TO_HEAD => picture!("head-to-head"),
        glyphs::FOR_SALE if color == theme::GOOD => picture!("listed"),
        glyphs::FOR_SALE => picture!("for-sale"),
        glyphs::CONTRACT => picture!("contract"),
        glyphs::RETIRE => picture!("retire"),
        glyphs::CAREER => picture!("career"),
        glyphs::CLUB_RECORD => picture!("club-record"),
        glyphs::LOANS => picture!("loans"),
        glyphs::USERS => picture!("squad"),
        glyphs::HOURGLASS => picture!("hourglass"),
        glyphs::STAR => picture!("star"),
        glyphs::SHIELD => picture!("shield"),
        glyphs::PROMOTED => picture!("promoted"),
        glyphs::RELEGATED => picture!("relegated"),
        glyphs::RUNNER_UP => picture!("runner-up"),
        glyphs::ELIMINATED => picture!("eliminated"),
        glyphs::LOCK => picture!("lock"),
        glyphs::SAVE => picture!("save"),
        glyphs::DONE => picture!("done"),
        glyphs::ALERT if color == theme::BAD => picture!("error"),
        glyphs::ALERT => picture!("alert"),
        glyphs::INFO => picture!("info"),
        glyphs::MEGAPHONE => picture!("megaphone"),
        glyphs::COPY => picture!("copy"),
        glyphs::BUG => picture!("bug"),
        glyphs::LIGHTBULB => picture!("lightbulb"),
        glyphs::DATABASE => picture!("database"),
        glyphs::EXTERNAL => picture!("external"),
        glyphs::HEART => picture!("heart"),
        glyphs::REFRESH => picture!("refresh"),
        glyphs::SOCCER_BALL => menu::picture(menu::Glyph::Ball),
        glyphs::DOWNLOAD => menu::picture(menu::Glyph::Import),
        _ => super::career::menu_picture(glyph),
    }
}

/// The golden ball of the year's best player, in the team of the year.
pub fn paint_best_player(ui: &mut egui::Ui, files: &GameFiles, rect: egui::Rect) {
    if !menu::modern_picture(ui.painter(), rect, picture!("best-player"), true) {
        paint_jar_image(ui, files, "aicons/bolaouro_s2.png", rect);
    }
}

/// A pitch's condition by name (`I.dX()`, 0 the best), the same in every screen. The original has
/// other words for it in the line-up (`aq.pb`).
pub fn pitch_condition(t: &Translator, condition: i32) -> String {
    let keys = ["assets-pitch-0", "assets-pitch-1", "assets-pitch-2", "assets-pitch-3"];
    t.text(keys[condition.clamp(0, 3) as usize], None)
}

/// Paints the picture of a pitch's condition in `rect` (a square), in the modern layout; false
/// when there is none to show.
pub fn paint_pitch_condition(painter: &egui::Painter, rect: egui::Rect, condition: i32) -> bool {
    let picture = match condition {
        ..=0 => picture!("pitch-0"),
        1 => picture!("pitch-1"),
        2 => picture!("pitch-2"),
        _ => picture!("pitch-3"),
    };
    menu::modern_picture(painter, rect, picture, true)
}

/// The cup of a competition without a picture of its own.
pub fn paint_generic_cup(ui: &mut egui::Ui, files: &GameFiles, rect: egui::Rect) {
    let square = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(rect.width().min(rect.height())));
    if !menu::modern_picture(ui.painter(), square, picture!("cup"), true) {
        paint_jar_image(ui, files, "aicons/trgen.png", rect);
    }
}

/// The seats of a stadium's sector (0 to 3, as its capacity); false in the classic layout, where
/// a sector is only its name.
pub fn paint_sector(painter: &egui::Painter, rect: egui::Rect, sector: usize) -> bool {
    let picture = match sector {
        0 => picture!("sector-general"),
        1 => picture!("sector-stand"),
        2 => picture!("sector-chairs"),
        _ => picture!("sector-box"),
    };
    menu::modern_picture(painter, rect, picture, true)
}

/// The stadium as the arena's level (1 to 5) makes it; false in the classic layout.
pub fn paint_arena_level(painter: &egui::Painter, rect: egui::Rect, level: i32) -> bool {
    let picture = match level {
        ..=1 => picture!("arena-1"),
        2 => picture!("arena-2"),
        3 => picture!("arena-3"),
        4 => picture!("arena-4"),
        _ => picture!("arena-5"),
    };
    menu::modern_picture(painter, rect, picture, true)
}

/// What the tabs of the club tell of, with its picture.
#[derive(Clone, Copy)]
pub enum ClubPicture {
    /// A campaign (1 to 3).
    Campaign(usize),
    Sponsor,
    Members,
    Fans,
    Crowd,
    Naming,
    Upkeep,
    Income,
    Squad,
    Gate,
    HomeGames,
    InjuryTime,
    YouthGrowth,
    Fitness,
    Trial,
    Scouting,
    Result,
    Payroll,
    Forecast,
    Bank,
    Owner,
    Tickets,
    Sales,
    Signings,
    Prizes,
    Fines,
    Stadium,
    Coins,
    Points,
    Goals,
    Target,
    /// A sector of the stands (0 to 3).
    Sector(usize),
    Competition,
    Suggested,
}

/// The picture of something of the club, dim when it is out of reach; false in the classic layout.
pub fn paint_club_picture(ui: &egui::Ui, rect: egui::Rect, which: ClubPicture, reached: bool) -> bool {
    let picture = match which {
        ClubPicture::Campaign(..=1) => picture!("campaign-members"),
        ClubPicture::Campaign(2) => picture!("campaign-tour"),
        ClubPicture::Campaign(_) => picture!("campaign-festival"),
        ClubPicture::Sponsor => picture!("sponsor"),
        ClubPicture::Members => picture!("members"),
        ClubPicture::Fans => picture!("heart"),
        ClubPicture::Crowd => picture!("crowd"),
        ClubPicture::Naming => picture!("naming-rights"),
        ClubPicture::Upkeep => picture!("stadium-upkeep"),
        ClubPicture::Income => picture!("cash"),
        ClubPicture::Squad => picture!("squad-value"),
        ClubPicture::Gate => picture!("stadium-gate"),
        ClubPicture::HomeGames => picture!("home-games"),
        ClubPicture::InjuryTime => picture!("injury-time"),
        ClubPicture::YouthGrowth => picture!("youth-growth"),
        ClubPicture::Fitness => picture!("fitness"),
        ClubPicture::Trial => picture!("trial"),
        ClubPicture::Scouting => picture!("scouting"),
        ClubPicture::Result => picture!("career"),
        ClubPicture::Payroll => picture!("payroll"),
        ClubPicture::Forecast => picture!("forecast"),
        ClubPicture::Bank => picture!("bank"),
        ClubPicture::Owner => picture!("owner"),
        ClubPicture::Tickets => picture!("tickets"),
        ClubPicture::Sales => picture!("listed"),
        ClubPicture::Signings => picture!("signings"),
        ClubPicture::Prizes => Some(("bytes://menu/awards.png", &include_bytes!("../../assets/menu/awards.png")[..])),
        ClubPicture::Fines => picture!("fines"),
        ClubPicture::Stadium => Some(("bytes://menu/stadium.png", &include_bytes!("../../assets/menu/stadium.png")[..])),
        ClubPicture::Coins => Some(("bytes://menu/finances.png", &include_bytes!("../../assets/menu/finances.png")[..])),
        ClubPicture::Points => picture!("points"),
        ClubPicture::Goals => Some(("bytes://opening/ball.png", &include_bytes!("../../assets/opening/ball.png")[..])),
        ClubPicture::Target => picture!("target"),
        ClubPicture::Sector(sector) => return paint_sector(ui.painter(), rect, sector),
        ClubPicture::Competition => picture!("cup"),
        ClubPicture::Suggested => picture!("lightbulb"),
    };
    menu::modern_picture(ui.painter(), rect, picture, reached)
}

/// The picture in the corner of a card of numbers, and the room the texts leave for it.
const CARD_PICTURE: f32 = 42.0;

/// The width the texts of a card of numbers may take, with or without a picture in its corner.
pub fn card_text_width(ui: &egui::Ui, picture: Option<ClubPicture>) -> f32 {
    let pictured = picture.is_some() && layout::current() == Layout::Modern;
    ui.available_width() - if pictured { CARD_PICTURE + 4.0 } else { 0.0 }
}

pub fn paint_card_picture(ui: &egui::Ui, card: egui::Rect, picture: Option<ClubPicture>) {
    if let Some(picture) = picture {
        let center = egui::pos2(card.right() - 8.0 - CARD_PICTURE / 2.0, card.center().y);
        paint_club_picture(ui, egui::Rect::from_center_size(center, egui::Vec2::splat(CARD_PICTURE)), picture, true);
    }
}

/// What a level (0 to 5) of the training centre, of the academy or of the marketing looks like, dim
/// when it was not built; false in the classic layout.
pub fn paint_pillar_level(ui: &egui::Ui, rect: egui::Rect, pillar: Pillar, level: i32, built: bool) -> bool {
    let picture = match pillar {
        Pillar::Arena => return paint_arena_level(ui.painter(), rect, level),
        Pillar::TrainingCentre => match level {
            ..=0 => picture!("training-0"),
            1 => picture!("training-1"),
            2 => picture!("training-2"),
            3 => picture!("training-3"),
            4 => picture!("training-4"),
            _ => picture!("training-5"),
        },
        Pillar::Academy => match level {
            ..=0 => picture!("academy-0"),
            1 => picture!("academy-1"),
            2 => picture!("academy-2"),
            3 => picture!("academy-3"),
            4 => picture!("academy-4"),
            _ => picture!("academy-5"),
        },
        Pillar::Marketing => match level {
            ..=0 => picture!("marketing-0"),
            1 => picture!("marketing-1"),
            2 => picture!("marketing-2"),
            3 => picture!("marketing-3"),
            4 => picture!("marketing-4"),
            _ => picture!("marketing-5"),
        },
    };
    let Some((uri, bytes)) = picture.filter(|_| layout::current() == Layout::Modern) else { return false };
    ui.ctx().include_bytes(uri, bytes);
    if let Some(image) = crate::screens::crest_volume::scaled_down(ui.ctx(), uri, rect.width()) {
        image.tint(if built { egui::Color32::WHITE } else { egui::Color32::WHITE.gamma_multiply(0.35) }).paint_at(ui, rect);
    }
    true
}

/// The stadium's upkeep, a lawn mower; false in the classic layout.
pub fn paint_upkeep(painter: &egui::Painter, rect: egui::Rect) -> bool {
    menu::modern_picture(painter, rect, picture!("stadium-upkeep"), true)
}

/// The gate income, a ticket office; false in the classic layout.
pub fn paint_gate(painter: &egui::Painter, rect: egui::Rect) -> bool {
    menu::modern_picture(painter, rect, picture!("stadium-gate"), true)
}

/// Paints a player's star or world-class star in `rect` (using the jar icon or a glyph fallback).
pub fn paint_star(ui: &egui::Ui, files: &GameFiles, rect: egui::Rect, star: bool, world_class: bool) {
    let icon = if world_class {
        Some("aicons/estrelared.png")
    } else if star {
        Some("aicons/estrela.png")
    } else {
        None
    };
    let Some(icon) = icon else { return };
    if menu::modern_picture(ui.painter(), rect, if world_class { picture!("world-star") } else { picture!("star") }, true) {
        return;
    }
    if let Some(uri) = files.jar_image(ui.ctx(), icon) {
        egui::Image::new(uri).paint_at(ui, rect);
    } else {
        let color = if world_class { theme::BAD } else { theme::STAR };
        paint_icon(ui.painter(), rect, crate::glyphs::STAR, color);
    }
}

/// An icon of `size`.
pub fn icon_glyph(ui: &mut egui::Ui, glyph: &str, size: f32, color: egui::Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    paint_icon(ui.painter(), rect, glyph, color);
    response
}

/// A clickable icon that lights up under the mouse; `color` is its own tint.
pub fn icon_button(ui: &mut egui::Ui, glyph: &str, size: f32, color: egui::Color32, enabled: bool) -> egui::Response {
    let pad = (size * 0.22).round();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size + 2.0 * pad, size + 2.0 * pad), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let hover = crate::motion::toward(ui.ctx(), response.id, enabled && response.hovered(), crate::motion::HOVER);
    ui.painter().rect_filled(rect, 8.0, crate::motion::mix(theme::CARD, theme::PANEL_HIGH, hover));
    let tint = if enabled { color } else { color.gamma_multiply(0.35) };
    paint_icon(ui.painter(), rect.shrink(pad), glyph, tint);
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

#[cfg(test)]
mod tests {
    use super::*;
    use neofoot_model::saved::{Competition, CompetitionKind};

    #[test]
    fn a_stage_without_a_name_takes_its_competitions() {
        use neofoot_model::ids::StageId;
        use neofoot_model::saved::Stage;
        let t = Translator::new(neofoot_i18n::DEFAULT_LOCALE);
        let mut world = World::default();
        world.competitions.push(Competition { class: CompetitionKind::SuperCupE, ..Default::default() });
        world.stages.push(Stage { competition: Some(CompetitionId(0)), ..Default::default() });
        world.stages.push(Stage { name: "Copa Exemplo".into(), competition: Some(CompetitionId(0)), ..Default::default() });
        world.stages.push(Stage::default());
        assert_eq!(stage_name(&t, &world, StageId(0)), "Recopa Sul-Americana");
        assert_eq!(stage_name(&t, &world, StageId(1)), "Copa Exemplo");
        assert_eq!(stage_name(&t, &world, StageId(2)), "");
    }

    #[test]
    fn continental_super_cups_match_their_real_names() {
        let t = Translator::new(neofoot_i18n::DEFAULT_LOCALE);
        let mut world = World::default();
        let recopa = CompetitionId(0);
        world.competitions.push(Competition { class: CompetitionKind::SuperCupE, ..Default::default() });
        let uefa = CompetitionId(1);
        world.competitions.push(Competition { class: CompetitionKind::SuperCupD, ..Default::default() });
        assert_eq!(competition_name(&t, &world, recopa), "Recopa Sul-Americana");
        assert_eq!(competition_name(&t, &world, uefa), "Supercopa da Europa");
    }

    #[test]
    fn the_blue_part_of_a_bar_holds_its_number_and_leaves_the_same_edge_when_full() {
        assert_eq!(inset_length(120.0, 16.0, 50, 14.0), 58.0);
        assert_eq!(inset_length(120.0, 16.0, 4, 7.0), 19.0);
        assert_eq!(inset_length(120.0, 16.0, 0, 7.0), 19.0);
        assert_eq!(inset_length(120.0, 16.0, 100, 28.0), 116.0);
    }
}
