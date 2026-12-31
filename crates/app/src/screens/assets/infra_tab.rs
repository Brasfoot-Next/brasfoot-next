//! The second tab of "Estádio e Patrimônio" (`painelInfra`) in the modern layout: the training
//! centre, the academy and the youth squad.

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::ClubId;
use neofoot_model::mods::{ClubAssets, Pillar};
use neofoot_systems::assets::{self as sys, MAX_LEVEL};
use eframe::egui::{self, Align2, Rect, pos2, vec2};

use super::AssetsState;
use super::pillar_card::{self, Gain};
use super::stadium_tab::{GAP, card, line, place, title};
use crate::screens::career::CareerScreen;
use crate::screens::controls;
use crate::screens::widgets::ClubPicture;
use crate::{format, theme};

const YOUTH: f32 = 58.0;
/// The least height the cards need; past it they grow with the window up to the other bound.
const HEIGHT: (f32, f32) = (528.0, 580.0);

pub(super) fn show(ui: &mut egui::Ui, s: &mut CareerScreen, state: &mut AssetsState, club: ClubId, data: &ClubAssets, t: &Translator) {
    let height = ui.available_height().clamp(HEIGHT.0, HEIGHT.1);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(area));
    let size = vec2(((area.width() - GAP) / 2.0).floor(), height - YOUTH - GAP);
    let right = area.min + vec2(size.x + GAP, 0.0);
    pillar_card::show(ui, Rect::from_min_size(area.min, size), s, state, club, (Pillar::TrainingCentre, data.training_centre), training, t);
    pillar_card::show(ui, Rect::from_min_size(right, size), s, state, club, (Pillar::Academy, data.academy), academy, t);
    youth_card(ui, Rect::from_min_max(pos2(area.left(), area.bottom() - YOUTH), area.max), s, state, club, t);
}

fn training(t: &Translator, level: i32, next: i32) -> Vec<Gain> {
    let (a, b) = (sys::training_gains(level), sys::training_gains(next));
    let nothing = || t.text("assets-pillar-nothing", None);
    let share = |v: f64| if v > 0.0 { format::percent(t, v) } else { nothing() };
    let less = |v: f64| if v > 0.0 { t.text("assets-change", Some(&args([("sign", "-".to_owned()), ("value", format::decimal(t, v * 100.0, 0))]))) } else { nothing() };
    // the ceiling of the young professionals rises too, with the last two levels only
    let growth = |level: i32, v: f64| {
        let points = level - (MAX_LEVEL - 2);
        if points > 0 { t.text("assets-training-growth-ceiling", Some(&args([("growth", share(v)), ("points", points.to_string())]))) } else { share(v) }
    };
    let row = |picture: ClubPicture, key: &str, now: String, next: String| {
        let better = now != next;
        Gain { picture, caption: t.text(key, None), now, next, better }
    };
    vec![
        row(ClubPicture::InjuryTime, "assets-training-injuries", less(a[0]), less(b[0])),
        row(ClubPicture::YouthGrowth, "assets-training-growth", growth(level, a[1]), growth(next, b[1])),
        row(ClubPicture::Fitness, "assets-training-preparation", share(a[2]), share(b[2])),
    ]
}

fn academy(t: &Translator, level: i32, next: i32) -> Vec<Gain> {
    let (a, b) = (sys::academy_gains(level), sys::academy_gains(next));
    let kids = |n: i32| t.text("assets-academy-up-to", Some(&args([("count", n)])));
    let share = |v: f64| if v > 0.0 { format::percent(t, v) } else { t.text("assets-pillar-nothing", None) };
    let scouting = |level: i32| t.text(&format!("assets-academy-scouting-{level}"), None);
    let row = |picture: ClubPicture, key: &str, now: String, next: String| Gain { picture, caption: t.text(key, None), now, next, better: true };
    vec![
        row(ClubPicture::Trial, "assets-academy-kids", kids(a.0), kids(b.0)),
        row(ClubPicture::YouthGrowth, "assets-academy-growth", share(a.1), share(b.1)),
        row(ClubPicture::Scouting, "assets-academy-scouting", scouting(level), scouting(next)),
    ]
}

/// The youth squad and the way to its panel.
fn youth_card(ui: &mut egui::Ui, rect: Rect, s: &CareerScreen, state: &mut AssetsState, club: ClubId, t: &Translator) {
    let world = &s.career.world;
    // contarJuniores: the youth players of the club
    let count = world.game.youth_players.iter().filter(|&&p| world.player(p).club == Some(club)).count();
    let target = sys::youth_target(world, &s.career.systems.config, club);
    let inner = card(ui, rect);
    let middle = inner.center().y;
    let used = title(ui, Rect::from_min_max(pos2(inner.left(), middle - 10.0), inner.max), &t.text("assets-youth-title", None));
    let left = inner.left() + used + 24.0;
    let wide = line(ui, pos2(left, middle), Align2::LEFT_CENTER, 60.0, &count.to_string(), theme::bold(18.0), theme::TEXT);
    let text = t.text("assets-youth-target", Some(&args([("target", target)])));
    line(ui, pos2(left + wide + 6.0, middle + 1.0), Align2::LEFT_CENTER, 300.0, &text, theme::regular(13.0), theme::MUTED);
    let button = Rect::from_min_max(pos2(inner.right() - 200.0, middle - 16.0), pos2(inner.right(), middle + 16.0));
    if place(ui, button, true, |ui| controls::button(ui, &t.text("assets-button-open-youth", None), controls::Kind::Secondary, true).clicked()) {
        state.open_youth = true;
    }
}
