//! The newspaper screen (`bfmod.JornalDialog`, "Gazeta do Brasfoot"): headlines by
//! section on the left, the article on a sheet of newspaper print on the right.

use brasfoot_i18n::{Translator, args, labels};
use brasfoot_model::mods::{Article, Pillar};
use brasfoot_systems::news::NewsEvent;
use eframe::egui::{self, Color32, Stroke, vec2};

use crate::game_files::GameFiles;
use crate::glyphs;
use crate::screens::career::CareerScreen;
use crate::screens::modkit::{GOLD, GOLD_DARK};
use crate::screens::widgets;
use crate::{motion, theme};
use crate::screens::controls;

const PAPER: Color32 = Color32::from_rgb(0xf4, 0xef, 0xe4);
const INK: Color32 = Color32::from_rgb(0x22, 0x20, 0x1c);
const INK_MUTED: Color32 = Color32::from_rgb(0x6b, 0x65, 0x5b);

pub struct NewspaperState {
    pub selected_section: usize,
    pub selected_article_id: Option<i32>,
}

impl Default for NewspaperState {
    fn default() -> Self {
        NewspaperState {
            selected_section: 0,
            selected_article_id: None,
        }
    }
}

const SECTIONS: [&str; 6] = [
    "newspaper-section-all",
    "newspaper-section-market",
    "newspaper-section-your-club",
    "newspaper-section-records",
    "newspaper-section-youth",
    "newspaper-section-world",
];

fn section_index(t: &Translator, section: &str) -> Option<usize> {
    SECTIONS.iter().skip(1).position(|key| t.text(key, None) == section).map(|i| i + 1)
}

fn section_color(t: &Translator, section: &str) -> Color32 {
    match section_index(t, section) {
        Some(1) => Color32::from_rgb(0x3b, 0x82, 0xf6),
        Some(2) => Color32::from_rgb(0xe8, 0xbe, 0x50),
        Some(3) => Color32::from_rgb(0xa7, 0x8b, 0xfa),
        Some(4) => Color32::from_rgb(0x4c, 0xc3, 0x8a),
        _ => Color32::from_rgb(0x94, 0xa3, 0xb8),
    }
}

pub fn window(
    s: &mut CareerScreen,
    state: &mut NewspaperState,
    ctx: &egui::Context,
    t: &Translator,
    files: &GameFiles,
    open: &mut bool,
) {
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, GOLD_DARK))
        .inner_margin(16);

    motion::dialog(ctx, "newspaper-dialog", open, vec2(1000.0, 660.0), frame, |ui, open| {
        body(s, state, ui, t, files, open);
    });
}

fn body(
    s: &mut CareerScreen,
    state: &mut NewspaperState,
    ui: &mut egui::Ui,
    t: &Translator,
    files: &GameFiles,
    open: &mut bool,
) {
    if widgets::dialog_title_with(ui, files, Some(glyphs::NEWSPAPER), &t.text("newspaper-title", None), |ui| {
        ui.add_space(8.0);
        ui.label(egui::RichText::new(t.text("newspaper-subtitle", None)).font(theme::regular(12.0)).color(theme::MUTED));
    }) {
        *open = false;
    }

    ui.add_space(10.0);

    // Section bar
    let names: Vec<String> = SECTIONS.iter().map(|key| t.text(key, None)).collect();
    if let Some(i) = controls::tabs(ui, &names, state.selected_section) {
        state.selected_section = i;
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);

    let articles: Vec<Article> = s.career.world.mods.articles.clone();
    let current_filter = &names[state.selected_section];

    let filtered: Vec<&Article> = articles
        .iter()
        .rev()
        .filter(|a| state.selected_section == 0 || &a.section == current_filter)
        .collect();

    if state.selected_article_id.is_none() && !filtered.is_empty() {
        state.selected_article_id = Some(filtered[0].id);
    }

    // Mark active article as read
    if let Some(id) = state.selected_article_id {
        if let Some(pos) = s.career.world.mods.articles.iter().position(|a| a.id == id) {
            s.career.world.mods.articles[pos].read = true;
        }
    }

    let avail_height = (ui.available_height() - 8.0).max(0.0);

    ui.horizontal(|ui| {
        // Left Column: Headlines
        ui.allocate_ui_with_layout(vec2(360.0, avail_height), egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("newspaper-headlines")
                .show(ui, |ui| {
                    if filtered.is_empty() {
                        ui.add_space(20.0);
                        ui.label(egui::RichText::new(t.text("newspaper-empty", None)).color(theme::MUTED));
                        return;
                    }

                    for a in &filtered {
                        let selected = state.selected_article_id == Some(a.id);
                        let col = section_color(t, &a.section);
                        let bg = if selected {
                            theme::PANEL_HIGH
                        } else {
                            Color32::from_rgb(0x1a, 0x23, 0x33)
                        };

                        let item_frame = egui::Frame::new()
                            .fill(bg)
                            .stroke(if selected { Stroke::new(1.0, GOLD) } else { Stroke::new(1.0, theme::BORDER) })
                            .corner_radius(4.0)
                            .inner_margin(8.0);

                        let resp = item_frame.show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                // Section badge
                                ui.label(egui::RichText::new(&a.section).font(theme::bold(10.0)).color(col));
                                ui.add_space(4.0);
                                ui.label(egui::RichText::new(&a.date).font(theme::regular(10.0)).color(theme::MUTED));
                                if !a.read {
                                    ui.add_space(4.0);
                                    ui.label(egui::RichText::new("●").color(GOLD).font(theme::bold(10.0)));
                                }
                            });
                            ui.add_space(2.0);
                            ui.label(
                                egui::RichText::new(&a.title)
                                    .font(if a.read { theme::regular(13.0) } else { theme::bold(13.0) })
                                    .color(if selected { Color32::WHITE } else { theme::TEXT }),
                            );
                        });

                        if resp.response.interact(egui::Sense::click()).clicked() {
                            state.selected_article_id = Some(a.id);
                        }

                        ui.add_space(4.0);
                    }
                });
        });

        ui.add_space(8.0);

        // Right Column: Paper sheet article view
        let paper_frame = egui::Frame::new()
            .fill(PAPER)
            .corner_radius(4.0)
            .stroke(Stroke::new(1.0, Color32::from_rgb(0xd8, 0xd0, 0xc0)))
            .inner_margin(24.0);

        // the sheet is a column of its own: inside the row it would lay the article out in one
        // line, wider than the window
        let width = ui.available_width() - 48.0;
        let height = avail_height - 48.0;
        paper_frame.show(ui, |ui| {
            ui.set_min_size(vec2(width, height));
            ui.set_max_width(width);
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("newspaper-body")
                .show(ui, |ui| {
                    if let Some(id) = state.selected_article_id {
                        if let Some(a) = filtered.iter().find(|art| art.id == id) {
                            render_article(ui, t, a);
                        } else {
                            ui.label(egui::RichText::new(t.text("newspaper-no-selection", None)).color(INK_MUTED));
                        }
                    } else {
                        ui.label(egui::RichText::new(t.text("newspaper-no-selection", None)).color(INK_MUTED));
                    }
                });
            });
        });
    });
}

fn render_article(ui: &mut egui::Ui, t: &Translator, a: &Article) {
    let col = section_color(t, &a.section);

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(&a.section).font(theme::bold(12.0)).color(col));
        ui.label(egui::RichText::new("•").color(INK_MUTED));
        ui.label(egui::RichText::new(&a.date).font(theme::regular(12.0)).color(INK_MUTED));
    });

    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(&a.title)
            .font(theme::bold(20.0))
            .color(INK),
    );

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(10.0);

    // Simple HTML parsing for <b>, <br>, etc.
    let text = a.body.replace("<br><br>", "\n\n").replace("<br>", "\n");
    let parts: Vec<&str> = text.split("\n\n").collect();

    for paragraph in parts {
        let lines: Vec<&str> = paragraph.split('\n').collect();
        for line in lines {
            let clean = line.replace("<b>", "").replace("</b>", "");
            let is_bullet = clean.trim_start().starts_with('•');

            if line.contains("<b>") && !is_bullet {
                ui.label(
                    egui::RichText::new(clean.trim())
                        .font(theme::bold(14.0))
                        .color(INK),
                );
            } else if is_bullet {
                ui.label(
                    egui::RichText::new(clean.trim())
                        .font(theme::regular(13.0))
                        .color(INK),
                );
            } else {
                ui.label(
                    egui::RichText::new(clean.trim())
                        .font(theme::regular(13.5))
                        .color(INK),
                );
            }
        }
        ui.add_space(8.0);
    }
}

/// Drains `ModSystems::pending_news` and appends localized `Article`s to `world.mods.articles`.
pub fn drain_news(s: &mut CareerScreen, t: &Translator) {
    if s.career.systems.pending_news.is_empty() {
        return;
    }
    let events: Vec<NewsEvent> = s.career.systems.pending_news.drain(..).collect();
    let date = {
        let f = s.career.runtime.clock.fields(s.career.world.today_millis());
        format!("{:02}/{:02}/{}", f.day, f.month + 1, f.year)
    };
    let sec_club = t.text("newspaper-section-your-club", None);
    let sec_market = t.text("newspaper-section-market", None);
    let sec_youth = t.text("newspaper-section-youth", None);
    let sec_world = t.text("newspaper-section-world", None);
    let pillar_name = |p: Pillar| -> String { labels::pillar(t, p) };

    for ev in events {
        let (section, title, body) = match ev {
            NewsEvent::StaffHired { club, name, role, profile, level, wage } => {
                let name = brasfoot_model::brands::staff(name);
                (
                    sec_club.clone(),
                    t.text("news-staff-hired-title", Some(&args([("club", club), ("name", name.clone())]))),
                    t.text(
                        "news-staff-hired-body",
                        Some(&args([
                            ("name", name),
                            ("role", t.text(labels::staff_role_key(role), None)),
                            ("profile", labels::staff_profile(t, profile).to_lowercase()),
                            ("level", level.to_string()),
                            ("wage", crate::format::money(t, wage)),
                        ])),
                    ),
                )
            }
            NewsEvent::OwnerArrived { club, owner, injection } => (
                sec_world.clone(),
                t.text("news-owner-arrived-title", Some(&args([("club", club.clone())]))),
                t.text(
                    "news-owner-arrived-body",
                    Some(&args([("club", club), ("owner", brasfoot_model::brands::owner(owner)), ("injection", crate::format::mi(t, injection))])),
                ),
            ),
            NewsEvent::OwnerLeft { club } => (
                sec_world.clone(),
                t.text("news-owner-left-title", Some(&args([("club", club.clone())]))),
                t.text("news-owner-left-body", Some(&args([("club", club)]))),
            ),
            NewsEvent::FacilityInaugurated { club, pillar, level, cost } => {
                let facility = pillar_name(pillar);
                (
                    sec_world.clone(),
                    t.text("news-facility-title", Some(&args([("club", club.clone()), ("facility", facility.clone()), ("level", level.to_string())]))),
                    t.text(
                        "news-facility-body",
                        Some(&args([
                            ("club", club),
                            ("facility", facility),
                            ("level", level.to_string()),
                            ("cost", crate::format::mi(t, cost)),
                        ])),
                    ),
                )
            }
            NewsEvent::SatelliteFacilityUpgraded { parent, satellite, pillar, level } => {
                let facility = pillar_name(pillar);
                (
                    sec_club.clone(),
                    t.text("news-satellite-facility-title", Some(&args([("parent", parent.clone()), ("facility", facility.clone()), ("satellite", satellite.clone())]))),
                    t.text(
                        "news-satellite-facility-body",
                        Some(&args([("parent", parent), ("satellite", satellite), ("facility", facility), ("level", level.to_string())])),
                    ),
                )
            }
            NewsEvent::MarketingCampaign { club, kind, cost } => {
                let key = match kind {
                    1 => "news-campaign-title-1",
                    2 => "news-campaign-title-2",
                    _ => "news-campaign-title-3",
                };
                (
                    sec_club.clone(),
                    t.text(key, Some(&args([("club", club.clone())]))),
                    t.text("news-campaign-body", Some(&args([("club", club), ("cost", crate::format::mi(t, cost))]))),
                )
            }
            NewsEvent::AcademyTrials { club, count } => (
                sec_youth.clone(),
                t.text("news-academy-trials-title", Some(&args([("count", count.to_string())]))),
                t.text("news-academy-trials-body", Some(&args([("club", club), ("count", count.to_string())]))),
            ),
            NewsEvent::YouthPlanReport { club, promoted, loaned, released } => (
                sec_youth.clone(),
                t.text("news-youth-plan-report-title", Some(&args([("club", club.clone())]))),
                t.text(
                    "news-youth-plan-report-body",
                    Some(&args([("club", club), ("promoted", promoted.to_string()), ("loaned", loaned.to_string()), ("released", released.to_string())])),
                ),
            ),
            NewsEvent::YouthOffer { player, buyer, fee } => (
                sec_youth.clone(),
                t.text("news-youth-offer-title", Some(&args([("buyer", buyer.clone()), ("player", player.clone())]))),
                t.text("news-youth-offer-body", Some(&args([("buyer", buyer), ("player", player), ("fee", crate::format::money(t, fee))]))),
            ),
            NewsEvent::StadiumExpanded { club, capacity } => (
                sec_world.clone(),
                t.text("news-stadium-expanded-title", Some(&args([("club", club.clone()), ("capacity", crate::format::thousands(t, capacity as i64))]))),
                t.text("news-stadium-expanded-body", Some(&args([("club", club), ("capacity", crate::format::thousands(t, capacity as i64))]))),
            ),
            NewsEvent::LoanWindowSummary { count } => (
                sec_market.clone(),
                t.text("news-loan-window-title", None),
                t.text("news-loan-window-body", Some(&args([("count", count.to_string())]))),
            ),
            NewsEvent::LoanFine { player, owner, club, fine } => (
                sec_market.clone(),
                t.text("news-loan-fine-title", None),
                t.text(
                    "news-loan-fine-body",
                    Some(&args([("player", player), ("owner", owner), ("club", club), ("fine", crate::format::mi(t, fine))])),
                ),
            ),
            NewsEvent::SuperMundialRenamed => (
                sec_world.clone(),
                t.text("news-sm-renamed-title", None),
                t.text("news-sm-renamed-body", None),
            ),
            NewsEvent::SuperMundialHost { country, city, edition } => (
                sec_world.clone(),
                t.text("news-sm-host-title", Some(&args([("country", labels::country(t, country)), ("edition", edition.to_string())]))),
                t.text("news-sm-host-body", Some(&args([("country", labels::country(t, country)), ("city", city), ("edition", edition.to_string())]))),
            ),
            NewsEvent::SuperMundialQualified { edition, count } => (
                sec_world.clone(),
                t.text("news-sm-qualified-title", Some(&args([("edition", edition.to_string()), ("count", count.to_string())]))),
                t.text("news-sm-qualified-body", Some(&args([("edition", edition.to_string())]))),
            ),
            NewsEvent::SuperMundialDraw { edition } => (
                sec_world.clone(),
                t.text("news-sm-draw-title", Some(&args([("edition", edition.to_string())]))),
                t.text("news-sm-draw-body", Some(&args([("edition", edition.to_string())]))),
            ),
            NewsEvent::SuperMundialPayout { club, amount } => (
                sec_club.clone(),
                t.text("news-sm-payout-title", Some(&args([("club", club.clone()), ("amount", crate::format::mi(t, amount))]))),
                t.text("news-sm-payout-body", Some(&args([("club", club), ("amount", crate::format::money(t, amount))]))),
            ),
            NewsEvent::SuperMundialChampion { edition, champion, runner_up } => (
                sec_world.clone(),
                t.text("news-sm-champion-title", Some(&args([("edition", edition.to_string()), ("champion", champion.clone())]))),
                t.text("news-sm-champion-body", Some(&args([("edition", edition.to_string()), ("champion", champion), ("runner_up", runner_up)]))),
            ),
        };
        let id = s.career.world.mods.articles.last().map(|a| a.id + 1).unwrap_or(1);
        s.career.world.mods.articles.push(Article {
            id,
            date: date.clone(),
            section,
            title,
            body,
            read: false,
        });
        if s.career.world.mods.articles.len() > 800 {
            s.career.world.mods.articles.remove(0);
        }
    }
}
