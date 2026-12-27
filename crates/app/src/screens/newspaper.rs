//! The newspaper screen (`bfmod.JornalDialog`, "Gazeta do Brasfoot"): the masthead with the
//! edition line and "Marcar tudo como lido", the sections with their unread counts and "Só não
//! lidas", the headlines on the left and the article on a sheet of newspaper print on the right.

use brasfoot_i18n::{Translator, args, labels};
use brasfoot_model::mods::{Article, Pillar};
use brasfoot_systems::news::NewsEvent;
use eframe::egui::{self, Color32, Stroke, vec2};
use eframe::egui::text::{LayoutJob, TextFormat};

use crate::game_files::GameFiles;
use crate::glyphs;
use crate::screens::career::CareerScreen;
use crate::screens::controls;
use crate::screens::modkit::{GOLD, GOLD_DARK};
use crate::screens::{menu, widgets};
use crate::{motion, theme};

/// `JornalDialog`'s paper and inks.
const PAPER: Color32 = Color32::from_rgb(0xf4, 0xef, 0xe4);
const PAPER_EDGE: Color32 = Color32::from_rgb(0xd8, 0xd0, 0xc0);
const INK: Color32 = Color32::from_rgb(0x22, 0x20, 0x1c);
const INK_MUTED: Color32 = Color32::from_rgb(0x6b, 0x65, 0x5b);
/// The window's size (`JornalDialog`, 1000x660).
const SIZE: egui::Vec2 = vec2(1040.0, 680.0);
const LIST_WIDTH: f32 = 370.0;

#[derive(Default)]
pub struct NewspaperState {
    pub selected_section: usize,
    pub selected_article_id: Option<i32>,
    /// "Só não lidas"
    pub unread_only: bool,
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

/// `JornalDialog`'s section colours.
fn section_color(t: &Translator, section: &str) -> Color32 {
    match section_index(t, section) {
        Some(1) => Color32::from_rgb(0x3b, 0x82, 0xf6),
        Some(2) => Color32::from_rgb(0xe8, 0xbe, 0x50),
        Some(3) => Color32::from_rgb(0xa7, 0x8b, 0xfa),
        Some(4) => Color32::from_rgb(0x4c, 0xc3, 0x8a),
        _ => Color32::from_rgb(0x94, 0xa3, 0xb8),
    }
}

/// A section colour dark enough to read on the paper.
fn on_paper(color: Color32) -> Color32 {
    motion::mix(color, INK, 0.35)
}

pub fn window(s: &mut CareerScreen, state: &mut NewspaperState, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(2.0, GOLD_DARK)).corner_radius(10).inner_margin(egui::Margin { left: 20, right: 16, top: 14, bottom: 16 });
    motion::dialog(ctx, "newspaper-dialog", open, SIZE, frame, |ui, open| {
        body(s, state, ui, t, files, open);
    });
}

fn body(s: &mut CareerScreen, state: &mut NewspaperState, ui: &mut egui::Ui, t: &Translator, _files: &GameFiles, open: &mut bool) {
    let names: Vec<String> = SECTIONS.iter().map(|key| t.text(key, None)).collect();
    let unread = |section: usize, articles: &[Article]| articles.iter().filter(|a| !a.read && (section == 0 || a.section == names[section])).count();

    // the masthead
    let total_unread = unread(0, &s.career.world.mods.articles);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            let mut job = LayoutJob::default();
            job.append(&t.text("newspaper-title", None).to_uppercase(), 0.0, TextFormat { font_id: theme::bold(28.0), color: GOLD, extra_letter_spacing: 1.5, ..Default::default() });
            ui.label(job);
            let date = s.career.runtime.clock.fields(s.career.world.today_millis());
            let date = format!("{:02}/{:02}/{}", date.day, date.month + 1, date.year);
            ui.label(egui::RichText::new(t.text("newspaper-edition", Some(&args([("date", date), ("unread", total_unread.to_string())])))).font(theme::regular(12.0)).color(theme::MUTED));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::close_button(ui) {
                *open = false;
            }
            ui.add_space(6.0);
            if controls::compact_button(ui, &t.text("newspaper-button-mark-all-read", None), controls::Kind::Secondary, total_unread > 0).clicked() {
                for a in &mut s.career.world.mods.articles {
                    a.read = true;
                }
            }
        });
    });
    ui.add_space(8.0);
    let (rule, _) = ui.allocate_exact_size(vec2(ui.available_width(), 2.0), egui::Sense::hover());
    ui.painter().rect_filled(rule, 0.0, GOLD_DARK);
    ui.add_space(10.0);

    // the sections, with their unread counts, and "Só não lidas"
    let labels: Vec<String> = (0..SECTIONS.len())
        .map(|i| match unread(i, &s.career.world.mods.articles) {
            0 => names[i].clone(),
            n => t.text("newspaper-section-unread", Some(&args([("section", names[i].clone()), ("count", n.to_string())]))),
        })
        .collect();
    ui.horizontal(|ui| {
        // the tabs wrap in their own room, the check box keeps its place on the right
        let room = ui.available_width() - 140.0;
        ui.allocate_ui_with_layout(vec2(room, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            if let Some(i) = controls::tabs(ui, &labels, state.selected_section) {
                state.selected_section = i;
                state.selected_article_id = None;
            }
        });
        ui.add_space(12.0);
        if menu::check_row(ui, &mut state.unread_only, &t.text("newspaper-filter-unread-only", None), true) {
            state.selected_article_id = None;
        }
    });
    ui.add_space(12.0);

    // newest first; an article read while shown stays in "Só não lidas"
    let articles = &s.career.world.mods.articles;
    let shown: Vec<usize> = (0..articles.len())
        .rev()
        .filter(|&i| state.selected_section == 0 || articles[i].section == names[state.selected_section])
        .filter(|&i| !state.unread_only || !articles[i].read || Some(articles[i].id) == state.selected_article_id)
        .collect();
    if state.selected_article_id.is_none_or(|id| !shown.iter().any(|&i| articles[i].id == id)) {
        state.selected_article_id = shown.first().map(|&i| articles[i].id);
    }
    let selected = shown.iter().position(|&i| Some(articles[i].id) == state.selected_article_id);
    if let Some(at) = selected {
        s.career.world.mods.articles[shown[at]].read = true;
    }

    let height = ui.available_height().max(0.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(vec2(LIST_WIDTH, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_size(vec2(LIST_WIDTH, height));
            headlines(ui, t, &s.career.world.mods.articles, &shown, state);
        });
        ui.add_space(12.0);
        let width = ui.available_width();
        ui.allocate_ui_with_layout(vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            sheet(ui, t, &s.career.world.mods.articles, &shown, selected, state, vec2(width, height));
        });
    });
}

/// The headline cards (`JornalDialog.Cartao`).
fn headlines(ui: &mut egui::Ui, t: &Translator, articles: &[Article], shown: &[usize], state: &mut NewspaperState) {
    egui::ScrollArea::vertical().id_salt("newspaper-headlines").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        if shown.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                widgets::icon_glyph(ui, glyphs::NEWSPAPER, 40.0, theme::GRID);
                ui.add_space(8.0);
                ui.label(egui::RichText::new(t.text("newspaper-empty-title", None)).font(theme::bold(15.0)).color(theme::TEXT));
                ui.label(egui::RichText::new(t.text("newspaper-empty-body", None)).font(theme::regular(12.0)).color(theme::MUTED));
            });
            return;
        }
        let moved = widgets::arrow_row(ui, shown.len(), shown.iter().position(|&i| state.selected_article_id == Some(articles[i].id))).map(|row| shown[row]);
        for &i in shown {
            let a = &articles[i];
            let selected = state.selected_article_id == Some(a.id);
            let color = section_color(t, &a.section);
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 64.0), egui::Sense::click());
            let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
            let fill = if selected { theme::SELECTION.gamma_multiply(0.55) } else { motion::mix(theme::CARD, theme::CARD_HOVER, hover) };
            let p = ui.painter();
            p.rect_filled(rect, 8.0, fill);
            p.rect_stroke(rect, 8.0, Stroke::new(1.0, if selected { GOLD } else { theme::BORDER }), egui::StrokeKind::Inside);
            p.rect_filled(egui::Rect::from_min_size(rect.left_top() + vec2(0.0, 8.0), vec2(3.0, rect.height() - 16.0)), 2.0, color);
            let left = rect.left() + 14.0;
            p.text(egui::pos2(left, rect.top() + 14.0), egui::Align2::LEFT_CENTER, a.section.to_uppercase(), theme::bold(10.0), color);
            p.text(egui::pos2(rect.right() - 12.0, rect.top() + 14.0), egui::Align2::RIGHT_CENTER, &a.date, theme::regular(10.0), theme::MUTED);
            let mut x = left;
            if !a.read {
                p.circle_filled(egui::pos2(x + 3.5, rect.top() + 38.0), 3.5, theme::ACCENT);
                x += 13.0;
            }
            let font = if a.read { theme::regular(13.0) } else { theme::bold(13.0) };
            let mut job = LayoutJob::simple(a.title.clone(), font, if a.read { theme::MUTED } else { theme::TEXT }, rect.right() - 12.0 - x);
            job.wrap.max_rows = 2;
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(egui::pos2(x, rect.top() + 26.0), galley, theme::TEXT);
            if moved == Some(i) {
                ui.scroll_to_rect(rect, None);
            }
            if response.clicked() || moved == Some(i) {
                state.selected_article_id = Some(a.id);
            }
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    });
}

/// The article on its sheet, with the way to the previous and next ones under it.
fn sheet(ui: &mut egui::Ui, t: &Translator, articles: &[Article], shown: &[usize], selected: Option<usize>, state: &mut NewspaperState, size: egui::Vec2) {
    let footer = 44.0;
    let paper = egui::Frame::new().fill(PAPER).corner_radius(6).stroke(Stroke::new(1.0, PAPER_EDGE)).inner_margin(egui::Margin::symmetric(34, 26)).shadow(egui::Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(90),
    });
    let inner = vec2(size.x - 72.0, size.y - footer - 56.0);
    paper.show(ui, |ui| {
        ui.set_min_size(inner);
        ui.set_max_size(inner);
        egui::ScrollArea::vertical().id_salt("newspaper-body").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(inner.x - 10.0);
            match selected {
                Some(at) => article(ui, t, &articles[shown[at]]),
                None => {
                    ui.add_space(inner.y / 2.0 - 30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new(t.text("newspaper-no-selection", None)).font(theme::regular(14.0)).color(INK_MUTED));
                    });
                }
            }
        });
    });
    ui.add_space(10.0);
    let Some(at) = selected else { return };
    ui.horizontal(|ui| {
        if controls::compact_button(ui, &format!("← {}", t.text("newspaper-previous", None)), controls::Kind::Secondary, at > 0).clicked() {
            state.selected_article_id = Some(articles[shown[at - 1]].id);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if controls::compact_button(ui, &format!("{} →", t.text("newspaper-next", None)), controls::Kind::Secondary, at + 1 < shown.len()).clicked() {
                state.selected_article_id = Some(articles[shown[at + 1]].id);
            }
            ui.with_layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                let position = t.text("newspaper-position", Some(&args([("at", (at + 1).to_string()), ("total", shown.len().to_string())])));
                ui.label(egui::RichText::new(position).font(theme::regular(12.0)).color(theme::MUTED));
            });
        });
    });
}

fn article(ui: &mut egui::Ui, t: &Translator, a: &Article) {
    let color = on_paper(section_color(t, &a.section));
    ui.label(egui::RichText::new(a.section.to_uppercase()).font(theme::bold(11.0)).color(color));
    ui.add_space(4.0);
    ui.label(egui::RichText::new(&a.title).font(theme::bold(26.0)).color(INK));
    ui.add_space(6.0);
    ui.label(egui::RichText::new(t.text("newspaper-byline", Some(&args([("date", a.date.clone())])))).font(theme::regular(12.0)).color(INK_MUTED));
    ui.add_space(10.0);
    // a thick and a thin rule, as under a newspaper's headline
    let width = ui.available_width();
    let (rule, _) = ui.allocate_exact_size(vec2(width, 6.0), egui::Sense::hover());
    ui.painter().rect_filled(egui::Rect::from_min_size(rule.left_top(), vec2(width, 2.0)), 0.0, INK);
    ui.painter().rect_filled(egui::Rect::from_min_size(rule.left_top() + vec2(0.0, 4.0), vec2(width, 1.0)), 0.0, INK);
    ui.add_space(14.0);
    for (n, paragraph) in paragraphs(&a.body).into_iter().enumerate() {
        let lead = n == 0;
        let bullet = paragraph.first().is_some_and(|(text, _)| text.trim_start().starts_with('•'));
        let size = if lead { 16.0 } else { 15.0 };
        let mut job = LayoutJob::default();
        job.wrap.max_width = width - if bullet { 14.0 } else { 0.0 };
        for (text, bold) in paragraph {
            let format = TextFormat { font_id: if bold { theme::bold(size) } else { theme::regular(size) }, color: INK, line_height: Some(size * 1.45), ..Default::default() };
            job.append(&text, 0.0, format);
        }
        if bullet {
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(job);
            });
        } else {
            ui.label(job);
        }
        ui.add_space(if lead { 12.0 } else { 9.0 });
    }
}

/// The article's HTML (`<b>`, `<br>` and whatever an imported save brings) as paragraphs of
/// runs, each run bold or not.
fn paragraphs(html: &str) -> Vec<Vec<(String, bool)>> {
    let mut out: Vec<Vec<(String, bool)>> = vec![Vec::new()];
    let mut bold = false;
    let mut rest = html;
    let push = |out: &mut Vec<Vec<(String, bool)>>, text: &str, bold: bool| {
        let text = decode_entities(text);
        if text.is_empty() {
            return;
        }
        let last = out.last_mut().expect("one paragraph");
        match last.last_mut() {
            Some((prev, b)) if *b == bold => prev.push_str(&text),
            _ => last.push((text, bold)),
        }
    };
    let new_paragraph = |out: &mut Vec<Vec<(String, bool)>>| {
        if !out.last().is_some_and(|p| p.is_empty()) {
            out.push(Vec::new());
        }
    };
    while let Some(start) = rest.find('<') {
        push(&mut out, &rest[..start], bold);
        let Some(end) = rest[start..].find('>') else {
            rest = &rest[start..];
            break;
        };
        let tag = rest[start + 1..start + end].trim().to_ascii_lowercase();
        let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        match name {
            "b" | "strong" => bold = !tag.starts_with('/'),
            "br" | "p" | "div" | "ul" | "ol" | "h1" | "h2" | "h3" | "tr" => new_paragraph(&mut out),
            "li" if !tag.starts_with('/') => {
                new_paragraph(&mut out);
                push(&mut out, "• ", bold);
            }
            _ => {}
        }
        rest = &rest[start + end + 1..];
    }
    push(&mut out, rest, bold);
    // the runs trimmed at the paragraph's ends, empty paragraphs dropped
    out.into_iter()
        .filter_map(|mut runs| {
            if let Some((first, _)) = runs.first_mut() {
                *first = first.trim_start().to_owned();
            }
            if let Some((last, _)) = runs.last_mut() {
                *last = last.trim_end().to_owned();
            }
            runs.retain(|(text, _)| !text.is_empty());
            (!runs.is_empty()).then_some(runs)
        })
        .collect()
}

fn decode_entities(text: &str) -> String {
    text.replace("&nbsp;", " ").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::paragraphs;

    #[test]
    fn the_html_becomes_paragraphs_with_bold_runs() {
        let p = paragraphs("<b>Clube Fictício fecha com a Marca</b><br><br>Contrato de <b>3 anos</b>.<br>• Um item");
        assert_eq!(p.len(), 3);
        assert_eq!(p[0], vec![("Clube Fictício fecha com a Marca".to_string(), true)]);
        assert_eq!(p[1], vec![("Contrato de ".to_string(), false), ("3 anos".to_string(), true), (".".to_string(), false)]);
        assert_eq!(p[2], vec![("• Um item".to_string(), false)]);
    }

    #[test]
    fn imported_html_keeps_its_text() {
        let p = paragraphs("<p>A &amp; B</p><ul><li>um</li><li>dois</li></ul>");
        assert_eq!(p, vec![vec![("A & B".to_string(), false)], vec![("• um".to_string(), false)], vec![("• dois".to_string(), false)]]);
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
