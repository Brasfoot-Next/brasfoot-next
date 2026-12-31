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
use super::price_button::{self, Offer};
use super::stadium_tab::{GAP, NAMING_MARKETING, bar, card, line, split, tile, title};
use super::{Action, AssetsState, act};
use crate::screens::career::CareerScreen;
use crate::screens::modkit::GREEN;
use crate::screens::widgets::{self, MarketingPicture};
use crate::{format, theme};

const REVENUE: f32 = 132.0;
/// The least height the cards need; past it they grow with the window up to the other bound.
const HEIGHT: (f32, f32) = (528.0, 580.0);
/// The gains of a campaign, with the picture of each and the campaigns that bring it.
const CAMPAIGN_COLUMNS: [(&str, MarketingPicture, &[usize]); 5] = [
    ("income", MarketingPicture::Income, &[2, 3]),
    ("squad", MarketingPicture::Squad, &[2, 3]),
    ("fans", MarketingPicture::Fans, &[1, 2, 3]),
    ("members", MarketingPicture::Members, &[1, 2, 3]),
    ("crowd", MarketingPicture::Crowd, &[1, 3]),
];
/// A picture beside a text, and the room it takes with the gap.
const PICTURE: f32 = 18.0;
const PICTURE_ROOM: f32 = 22.0;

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
    let mut rows: Vec<Gain> = [("assets-marketing-members", MarketingPicture::Members), ("assets-marketing-sponsor", MarketingPicture::Sponsor), ("assets-prices-crowd", MarketingPicture::Crowd)]
        .iter()
        .enumerate()
        .map(|(i, &(key, picture))| Gain { picture: Some(picture), caption: t.text(key, None), now: share(a[i]), next: share(b[i]), better: a[i] != b[i] })
        .collect();
    rows.push(Gain { picture: Some(MarketingPicture::Naming), caption: t.text("assets-naming-title", None), now: naming(level), next: naming(next), better: naming(level) != naming(next) });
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

    let caption = |ui: &egui::Ui, cell: Rect, picture: MarketingPicture, key: &str| {
        let middle = cell.top() + 7.0;
        widgets::paint_marketing_picture(ui, Rect::from_center_size(pos2(cell.left() + PICTURE / 2.0 - 1.0, middle), vec2(PICTURE, PICTURE)), picture, true);
        line(ui, pos2(cell.left() + PICTURE_ROOM - 1.0, middle), Align2::LEFT_CENTER, cell.width() - PICTURE_ROOM + 5.0, &t.text(key, None), theme::regular(11.0), theme::MUTED);
    };

    let at = split(row, 0, 3);
    let cell = tile(ui, at, false);
    caption(ui, cell, MarketingPicture::Sponsor, "assets-marketing-sponsor");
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
    caption(ui, cell, MarketingPicture::Members, "assets-marketing-members");
    let monthly = neofoot_systems::fans::monthly_members(world, config);
    amount(ui, cell, &format::mi(t, monthly), &t.text("assets-per-month-short", None), theme::TEXT);
    let yearly = t.text("assets-per-year", Some(&args([("amount", format::mi(t, monthly * 12))])));
    below(ui, cell, &yearly, sys::members_factor_now(world, config, club));

    let cell = tile(ui, split(row, 2, 3), false);
    caption(ui, cell, MarketingPicture::Fans, "assets-marketing-fans");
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
    let cash = s.career.world.club(club).cash;
    let mut campaign = None;
    for kind in 1..=3usize {
        let row = Rect::from_min_size(list.min + vec2(0.0, (kind - 1) as f32 * (height + 8.0)), vec2(list.width(), height));
        let chosen = done && data.campaign_kind == kind as i32;
        let needed = CAMPAIGN_MARKETING[kind];
        let reached = data.marketing >= needed;
        tile(ui, row, chosen);
        let picture = Rect::from_center_size(pos2(row.left() + 42.0, row.center().y), vec2(66.0, 66.0));
        widgets::paint_marketing_picture(ui, picture, MarketingPicture::Campaign(kind), reached);
        let about = ["", "-cost", "-effect"].map(|end| t.text(&format!("assets-campaign-{kind}{end}"), None)).join("\n");
        ui.interact(row, ui.scope_id().with(("campaign", kind)), egui::Sense::hover()).on_hover_text(about);

        // the name and the button over the gains, a line between them
        let words = Rect::from_min_max(pos2(row.left() + 84.0, row.center().y - 44.0), pos2(row.right() - 10.0, row.center().y + 44.0));
        let offer = if chosen {
            Offer::Done(t.text("assets-campaign-button-done", None))
        } else if !reached {
            Offer::Locked(t.text("assets-campaign-level", Some(&args([("level", needed)]))))
        } else if done {
            Offer::Off(t.text("assets-campaign-invest", None))
        } else {
            Offer::Open(t.text("assets-campaign-invest", None))
        };
        let name = t.text(&format!("assets-campaign-{kind}-short"), None);
        let name_width = ui.painter().layout_no_wrap(name.clone(), theme::bold(13.0), theme::TEXT).size().x;
        let middle = words.top() + 17.0;
        let (button, clicked) = price_button::show(ui, kind, pos2(words.right(), middle), (words.width() - name_width - 8.0, 32.0), offer, Some((CAMPAIGN_COST[kind], cash)), t);
        if clicked {
            campaign = Some(kind as i32);
        }
        line(ui, pos2(words.left(), middle), Align2::LEFT_CENTER, button.left() - words.left() - 8.0, &name, theme::bold(13.0), theme::TEXT);
        ui.painter().hline(words.x_range(), words.top() + 42.0, egui::Stroke::new(1.0, theme::BORDER));
        campaign_gains(ui, words.with_min_y(words.top() + 50.0), kind, t);
    }
    if let Some(kind) = campaign {
        act(s, state, club, t, t.text("assets-campaign-error-title", None), Action::Campaign, |m| m.run_campaign(club, kind));
    }
}

/// What a campaign brings, every campaign with the same columns so they compare at a glance.
fn campaign_gains(ui: &egui::Ui, rect: Rect, kind: usize, t: &Translator) {
    // the income is a range, wider than the others
    let share = rect.width() / (CAMPAIGN_COLUMNS.len() as f32 + 0.45);
    let mut left = rect.left();
    for (column, picture, campaigns) in CAMPAIGN_COLUMNS {
        let width = if column == "income" { share * 1.45 } else { share };
        line(ui, pos2(left, rect.top() + 7.0), Align2::LEFT_CENTER, width - 4.0, &t.text(&format!("assets-campaign-{column}"), None), theme::regular(11.0), theme::MUTED);
        let middle = rect.top() + 27.0;
        if campaigns.contains(&kind) {
            widgets::paint_marketing_picture(ui, Rect::from_center_size(pos2(left + PICTURE / 2.0 - 1.0, middle), vec2(PICTURE, PICTURE)), picture, true);
            let value = t.text(&format!("assets-campaign-{kind}-{column}"), None);
            line(ui, pos2(left + PICTURE_ROOM - 1.0, middle), Align2::LEFT_CENTER, width - PICTURE_ROOM - 1.0, &value, theme::bold(13.0), GREEN);
        } else {
            line(ui, pos2(left, middle), Align2::LEFT_CENTER, width - 4.0, "–", theme::bold(13.0), theme::GRID);
        }
        left += width;
    }
}
