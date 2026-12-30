//! The third tab of "Estádio e Patrimônio" (`painelMarketing`) in the modern layout: the
//! marketing's level with its drawing, what it gives and what the next one brings, the commercial
//! income and the season's campaign. Not the mod's layout, which the classic one keeps; the
//! actions and the numbers are `Patrimonio`'s.

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::ClubId;
use neofoot_model::mods::{ClubAssets, Pillar};
use neofoot_systems::assets::{self as sys, CAMPAIGN_COST, CAMPAIGN_MARKETING, MAX_LEVEL};
use eframe::egui::{self, Align2, Color32, Rect, pos2, vec2};

use super::pillar_card::{self, Gain};
use super::stadium_tab::{GAP, NAMING_MARKETING, bar, card, fact, line, place, split, tile, title};
use super::{Action, AssetsState, act};
use crate::screens::career::CareerScreen;
use crate::screens::modkit::{GOLD, GREEN};
use crate::screens::{controls, widgets};
use crate::{format, theme};

const REVENUE: f32 = 132.0;
/// The least height the cards need; past it they grow with the window up to the other bound.
const HEIGHT: (f32, f32) = (528.0, 580.0);
/// The short gains of each campaign in the catalog.
const CAMPAIGN_GAINS: [usize; 4] = [0, 3, 4, 5];

pub(super) fn show(ui: &mut egui::Ui, s: &mut CareerScreen, state: &mut AssetsState, club: ClubId, data: &ClubAssets, t: &Translator) {
    let height = ui.available_height().clamp(HEIGHT.0, HEIGHT.1);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(area));
    let half = ((area.width() - GAP) / 2.0).floor();
    let right = area.min + vec2(half + GAP, 0.0);
    pillar_card::show(ui, Rect::from_min_size(area.min, vec2(half, height)), s, state, club, (Pillar::Marketing, data.marketing), gains, t);
    revenue_card(ui, Rect::from_min_size(right, vec2(half, REVENUE)), s, club, t);
    campaign_card(ui, Rect::from_min_size(right + vec2(0.0, REVENUE + GAP), vec2(half, height - REVENUE - GAP)), s, state, club, data, t);
}

fn gains(t: &Translator, level: i32, next: i32) -> Vec<Gain> {
    let (a, b) = (sys::marketing_gains(level), sys::marketing_gains(next));
    let share = |v: f64| if v > 0.0 { format::percent(t, v) } else { t.text("assets-pillar-nothing", None) };
    let naming = |level: i32| {
        let key = if level >= MAX_LEVEL {
            "assets-marketing-naming-free"
        } else if level >= NAMING_MARKETING {
            "assets-marketing-naming-open"
        } else {
            "assets-naming-locked"
        };
        t.text(key, None)
    };
    let mut rows: Vec<Gain> = ["assets-marketing-members", "assets-marketing-sponsor", "assets-prices-crowd"]
        .iter()
        .enumerate()
        .map(|(i, key)| Gain { caption: t.text(key, None), now: share(a[i]), next: share(b[i]), better: a[i] != b[i] })
        .collect();
    rows.push(Gain { caption: t.text("assets-naming-title", None), now: naming(level), next: naming(next), better: naming(level) != naming(next) });
    rows
}

/// The master sponsor, the members and the fans' confidence.
fn revenue_card(ui: &mut egui::Ui, rect: Rect, s: &CareerScreen, club: ClubId, t: &Translator) {
    let world = &s.career.world;
    let config = &s.career.systems.config;
    let inner = card(ui, rect);
    title(ui, inner, &t.text("assets-marketing-revenue", None));
    let row = Rect::from_min_max(inner.min + vec2(0.0, 30.0), inner.max);
    let amount = |ui: &egui::Ui, at: Rect, value: &str, unit: &str, color: Color32| {
        let wide = line(ui, at.left_center(), Align2::LEFT_CENTER, at.width(), value, theme::bold(16.0), color);
        line(ui, at.left_center() + vec2(wide + 2.0, 1.0), Align2::LEFT_CENTER, at.width() - wide, unit, theme::regular(11.0), theme::MUTED);
    };
    let below = |ui: &egui::Ui, at: Rect, text: &str, bonus: f64| {
        let share = if bonus > 1.0 { format::percent(t, bonus - 1.0) } else { String::new() };
        let taken = line(ui, at.right_bottom(), Align2::RIGHT_BOTTOM, 50.0, &share, theme::bold(11.0), GREEN);
        line(ui, at.left_bottom(), Align2::LEFT_BOTTOM, at.width() - taken - 4.0, text, theme::regular(11.0), theme::TEXT);
    };

    let at = split(row, 0, 3);
    let cell = tile(ui, at, false);
    fact(ui, cell, &t.text("assets-marketing-sponsor", None), "", theme::TEXT);
    let bonus = sys::sponsorship_factor_now(world, config, club);
    if let Some(k) = world.mods.master_sponsor.active() {
        amount(ui, cell, &format::mi(t, k.yearly), &t.text("assets-marketing-per-year", None), theme::TEXT);
        below(ui, cell, neofoot_model::brands::MASTER_BRANDS[k.brand as usize], bonus);
        ui.interact(at, ui.scope_id().with("master-sponsor"), egui::Sense::hover()).on_hover_text(neofoot_i18n::labels::master_kind(t, k.kind));
    } else {
        amount(ui, cell, &t.text("assets-marketing-no-contract", None), "", theme::MUTED);
        below(ui, cell, "", bonus);
    }

    let cell = tile(ui, split(row, 1, 3), false);
    fact(ui, cell, &t.text("assets-marketing-members", None), "", theme::TEXT);
    let monthly = neofoot_systems::fans::monthly_members(world, config);
    amount(ui, cell, &format::mi(t, monthly), &t.text("assets-per-month-short", None), theme::TEXT);
    let yearly = t.text("assets-per-year", Some(&args([("amount", format::mi(t, monthly * 12))])));
    below(ui, cell, &yearly, sys::members_factor_now(world, config, club));

    let cell = tile(ui, split(row, 2, 3), false);
    fact(ui, cell, &t.text("assets-marketing-fans", None), "", theme::TEXT);
    let confidence = neofoot_systems::fans::confidence(world);
    amount(ui, cell, &format!("{confidence}%"), "", theme::TEXT);
    bar(ui, Rect::from_min_max(pos2(cell.left(), cell.bottom() - 9.0), pos2(cell.right(), cell.bottom() - 3.0)), confidence as f32 / 100.0);
}

/// One campaign a season, each from a level of the marketing on.
fn campaign_card(ui: &mut egui::Ui, rect: Rect, s: &mut CareerScreen, state: &mut AssetsState, club: ClubId, data: &ClubAssets, t: &Translator) {
    let inner = card(ui, rect);
    title(ui, inner, &t.text("assets-marketing-campaign", None));
    let done = data.campaign_season == s.career.world.season();
    let list = Rect::from_min_max(inner.min + vec2(0.0, 28.0), inner.max);
    let height = (list.height() - 16.0) / 3.0;
    let mut campaign = None;
    for kind in 1..=3usize {
        let row = Rect::from_min_size(list.min + vec2(0.0, (kind - 1) as f32 * (height + 8.0)), vec2(list.width(), height));
        let chosen = done && data.campaign_kind == kind as i32;
        let needed = CAMPAIGN_MARKETING[kind];
        let reached = data.marketing >= needed;
        tile(ui, row, chosen);
        let picture = Rect::from_center_size(pos2(row.left() + 40.0, row.center().y), vec2(66.0, 66.0));
        widgets::paint_pillar_level(ui, picture, Pillar::Marketing, needed, reached);
        let hover = Rect::from_min_max(row.min, pos2(row.right() - 146.0, row.bottom()));
        let about = ["", "-cost", "-effect"].map(|end| t.text(&format!("assets-campaign-{kind}{end}"), None)).join("\n");
        ui.interact(hover, ui.scope_id().with(("campaign", kind)), egui::Sense::hover()).on_hover_text(about);

        let words = Rect::from_min_max(pos2(row.left() + 80.0, row.top()), pos2(row.right() - 146.0, row.bottom()));
        campaign_words(ui, words, kind, t);

        let label = if chosen {
            t.text("assets-campaign-button-done", None)
        } else {
            t.text("assets-campaign-button-invest", Some(&args([("cost", format::mi(t, CAMPAIGN_COST[kind]))])))
        };
        let unlocked = reached && !done;
        let lift = if reached { 0.0 } else { 9.0 };
        let button = Rect::from_center_size(pos2(row.right() - 74.0, row.center().y - lift), vec2(128.0, 32.0));
        if place(ui, button, true, |ui| controls::wide_button(ui, &label, if unlocked { controls::Kind::Primary } else { controls::Kind::Secondary }, unlocked).clicked()) {
            campaign = Some(kind as i32);
        }
        if !reached {
            let text = t.text("assets-naming-needs-marketing", Some(&args([("level", needed)])));
            line(ui, pos2(button.center().x, button.bottom() + 11.0), Align2::CENTER_CENTER, 128.0, &text, theme::regular(11.0), GOLD);
        }
    }
    if let Some(kind) = campaign {
        act(s, state, club, t, t.text("assets-campaign-error-title", None), Action::Campaign, |m| m.run_campaign(club, kind));
    }
}

/// A campaign's name over its gains, the lines centered in the height of `rect`.
fn campaign_words(ui: &egui::Ui, rect: Rect, kind: usize, t: &Translator) {
    const CHIP: f32 = 20.0;
    let mut chips = Vec::new();
    let mut at = vec2(0.0, 0.0);
    for i in 1..=CAMPAIGN_GAINS[kind] {
        let text = t.text(&format!("assets-campaign-{kind}-gain-{i}"), None);
        let galley = ui.painter().layout_no_wrap(text, theme::regular(11.0), theme::TEXT);
        let width = galley.size().x + 14.0;
        if at.x > 0.0 && at.x + width > rect.width() {
            at = vec2(0.0, at.y + CHIP + 4.0);
        }
        chips.push((at, width, galley));
        at.x += width + 4.0;
    }
    let top = rect.center().y - (22.0 + at.y + CHIP) / 2.0;
    line(ui, pos2(rect.left(), top + 7.0), Align2::LEFT_CENTER, rect.width(), &t.text(&format!("assets-campaign-{kind}-short"), None), theme::bold(13.0), theme::TEXT);
    for (at, width, galley) in chips {
        let chip = Rect::from_min_size(pos2(rect.left(), top + 22.0) + at, vec2(width, CHIP));
        ui.painter().rect_filled(chip, 5.0, theme::CARD);
        let place = chip.center() - galley.size() / 2.0;
        ui.painter().galley(place, galley, theme::TEXT);
    }
}
