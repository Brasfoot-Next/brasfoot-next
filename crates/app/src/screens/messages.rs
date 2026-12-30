//! The message center (`a.bn`, "Central de Mensagens"): the coach's messages, newest first
//! (`b.u`, the mod's `b.ar` renderer), the one picked on the right with the board's question
//! when it may fine the player.

use brasfoot_i18n::{Translator, args, labels};
use brasfoot_model::clock::Clock;
use brasfoot_model::ids::CoachId;
use brasfoot_model::mods::SponsorNews;
use brasfoot_model::saved::Message;
use brasfoot_model::world::World;
use eframe::egui::{self, Stroke};

use crate::game_files::GameFiles;
use crate::glyphs;
use crate::screens::career::CareerScreen;
use crate::screens::finances::{FinancesState, SPONSORS_TAB};
use crate::screens::{menu, widgets};
use crate::{format, motion, theme};
use crate::screens::controls;

/// `components.as.vm()` of the mod's newspaper messages (`b.ar`, `bfmod.Jornal`).
const NEWSPAPER: i32 = 77;

#[derive(Default)]
pub struct MessagesState {
    /// The index in the coach's list of the message shown (`bn.zX`).
    selected: Option<usize>,
    /// "Multado!" after a fine, for the message it was given on.
    fined: Option<usize>,
}

/// `best.ar.tP[vm()] + " " + vp()`: the subject column.
fn subject(t: &Translator, world: &World, m: &Message) -> String {
    if m.transfer_window.is_some_and(|w| w.last_week) {
        return t.text("message-window-last-week-subject", None);
    }
    let text1 = text1(t, world, m);
    if m.sender == NEWSPAPER {
        return t.text("message-center-newspaper", Some(&args([("text", text1)])));
    }
    let base = t.text(&format!("message-subject-{}", m.sender), None);
    if text1.is_empty() { base } else { t.text("message-center-subject", Some(&args([("subject", base), ("text", text1)]))) }
}

/// `vp()`, composed by the screens for the messages the port keeps as data (the stage or the
/// competition of a prize).
fn text1(t: &Translator, world: &World, m: &Message) -> String {
    if let Some(news) = &m.sponsor {
        match news.slot() {
            Some(slot) => labels::sponsor_slot(t, slot, true),
            None => t.text("message-sponsor-master", None),
        }
    } else if let Some(stage) = m.stage {
        widgets::stage_name(t, world, stage)
    } else if let Some(c) = m.competition {
        widgets::competition_name(t, world, c)
    } else {
        m.text1.clone()
    }
}

/// `vq()`, with the prize the port keeps as a number and the continental cup it keeps as a
/// confederation.
fn text2(t: &Translator, m: &Message) -> String {
    match (m.money, m.confederation) {
        (Some(money), _) => format::money(t, money),
        (None, Some(confederation)) => t.text(&format!("message-continental-title-{confederation}"), None),
        (None, None) => m.text2.clone(),
    }
}

/// Not in the original: what the commercial department tells about a sponsorship slot.
fn sponsor_body(t: &Translator, news: &SponsorNews) -> String {
    let slot = news.slot().map(|slot| labels::sponsor_slot(t, slot, false)).unwrap_or_default();
    let brand = brasfoot_model::brands::slot_brand;
    let master = |b: u16| brasfoot_model::brands::MASTER_BRANDS[b as usize].to_owned();
    match news {
        SponsorNews::Offers { count, .. } => {
            let mut values = args([("count", *count)]);
            values.set("slot", slot);
            t.text("message-sponsor-offers", Some(&values))
        }
        SponsorNews::Nobody { .. } => t.text("message-sponsor-nobody", Some(&args([("slot", slot)]))),
        SponsorNews::Expired { .. } => t.text("message-sponsor-expired", Some(&args([("slot", slot)]))),
        SponsorNews::Ended { brand: b, .. } => t.text("message-sponsor-ended", Some(&args([("slot", slot), ("brand", brand(*b))]))),
        SponsorNews::Signed { contract } => {
            let deal = labels::slot_description(t, contract, &|v| format::money_short(t, v));
            t.text("message-sponsor-signed", Some(&args([("slot", slot), ("brand", brand(contract.brand)), ("deal", deal)])))
        }
        SponsorNews::MasterSigned { contract } => {
            let deal = labels::master_description(t, contract, &|v| format::money_short(t, v));
            t.text("message-sponsor-master-signed", Some(&args([("brand", master(contract.brand)), ("deal", deal)])))
        }
        SponsorNews::MasterEnded { brand } => t.text("message-sponsor-master-ended", Some(&args([("brand", master(*brand))]))),
    }
}

/// `bn.a(as)`: the text, `$1` and `$2` filled in for the kinds that have them, else followed by
/// `vq()`.
fn body(t: &Translator, world: &World, clock: &Clock, m: &Message) -> String {
    if let Some(news) = &m.sponsor {
        return sponsor_body(t, news);
    }
    if let Some(news) = &m.transfer_window {
        let key = if news.last_week { "message-window-last-week" } else { "message-window-open" };
        return t.text(key, Some(&args([("date", format::day_month(clock, news.closes))])));
    }
    let (p1, p2) = (text2(t, m), text1(t, world, m));
    let key = format!("message-body-{}", m.message_id);
    match m.sender {
        24 | 28 | 29 | 34 => t.text(&key, Some(&args([("p1", p1), ("p2", String::new())]))),
        26 => t.text(&key, Some(&args([("p1", p1), ("p2", p2)]))),
        _ => {
            let text = if m.sender == NEWSPAPER { String::new() } else { t.text(&key, Some(&args([("p1", String::new()), ("p2", String::new())]))) };
            if p1.is_empty() { text } else { format!("{text} {p1}") }
        }
    }
}

fn date(s: &CareerScreen, t: &Translator, m: &Message) -> String {
    match m.day {
        Some(day) => format::date(t, &s.career.runtime.clock, day),
        None => m.date_text.clone(),
    }
}

pub fn window(s: &mut CareerScreen, state: &mut MessagesState, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let Some(club) = s.career.human_club() else {
        *open = false;
        return;
    };
    let Some(coach) = s.career.world.club(club).coach else {
        *open = false;
        return;
    };
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
    motion::dialog(ctx, "messages", open, egui::vec2(940.0, 560.0), frame, |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::MESSAGES), &t.text("message-center-title", None)) {
            *open = false;
        }
        let count = s.career.world.coach(coach).messages.len();
        if count == 0 {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.label(egui::RichText::new(t.text("message-center-empty", None)).font(theme::regular(14.0)).color(theme::MUTED)));
            return;
        }
        // the first row (the newest) is picked when the window opens
        let selected = *state.selected.get_or_insert(count - 1);
        if state.selected == Some(selected) && !s.career.world.coach(coach).messages[selected].read {
            s.career.read_message(coach, selected);
        }
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(380.0);
                list(s, state, ui, t, coach, height);
            });
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                if let Some(i) = state.selected
                    && shown(s, state, ui, t, coach, i, height)
                {
                    s.finances = Some(FinancesState::new(SPONSORS_TAB));
                    *open = false;
                }
            });
        });
    });
}

/// `bn.Ad`: date and subject, newest first; the unread ones in bold with a dot.
fn list(s: &mut CareerScreen, state: &mut MessagesState, ui: &mut egui::Ui, t: &Translator, coach: CoachId, height: f32) {
    menu::panel().inner_margin(8).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical().id_salt("messages-list").auto_shrink([false, false]).max_height(height - 20.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let count = s.career.world.coach(coach).messages.len();
            // the list goes from the newest, the last one, to the oldest
            let moved = widgets::arrow_row(ui, count, state.selected.map(|i| count - 1 - i.min(count - 1))).map(|row| count - 1 - row);
            for i in (0..count).rev() {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::click());
                if moved == Some(i) {
                    ui.scroll_to_rect(rect, None);
                }
                if response.clicked() || moved == Some(i) {
                    state.selected = Some(i);
                    s.career.read_message(coach, i);
                }
                let m = &s.career.world.coach(coach).messages[i];
                let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
                let fill = if state.selected == Some(i) { theme::SELECTION } else { motion::mix(egui::Color32::TRANSPARENT, theme::HOVER, hover) };
                let p = ui.painter();
                p.rect_filled(rect, 6.0, fill);
                if !m.read {
                    p.circle_filled(egui::pos2(rect.left() + 10.0, rect.top() + 15.0), 4.0, theme::ACCENT);
                }
                let font = if m.read { theme::regular(13.0) } else { theme::bold(13.0) };
                let room = egui::Rect::from_x_y_ranges(rect.left() + 22.0..=rect.right() - 8.0, rect.y_range());
                let mut job = egui::text::LayoutJob::simple_singleline(subject(t, &s.career.world, m), font, theme::TEXT);
                job.wrap = egui::text::TextWrapping::truncate_at_width(room.width());
                let galley = p.layout_job(job);
                p.galley(egui::pos2(room.left(), rect.top() + 6.0), galley, theme::TEXT);
                p.text(egui::pos2(room.left(), rect.bottom() - 12.0), egui::Align2::LEFT_CENTER, date(s, t, m), theme::regular(11.0), theme::MUTED);
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        });
    });
}

/// `bn.vd`: the message, and the question with "Multar" and "Não Multar" (`bn.Aa`, `zZ`).
/// True when the button of the sponsors was clicked.
fn shown(s: &mut CareerScreen, state: &mut MessagesState, ui: &mut egui::Ui, t: &Translator, coach: CoachId, i: usize, height: f32) -> bool {
    let mut sponsors = false;
    let (title, when, text, question, about_sponsor) = {
        let world = &s.career.world;
        let m = &world.coach(coach).messages[i];
        (subject(t, world, m), date(s, t, m), body(t, world, &s.career.runtime.clock, m), m.flag_rz, m.sponsor.is_some())
    };
    menu::panel().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(height - 34.0);
        ui.label(egui::RichText::new(title).font(theme::bold(17.0)));
        ui.label(egui::RichText::new(when).font(theme::regular(12.0)).color(theme::MUTED));
        ui.add_space(12.0);
        ui.label(egui::RichText::new(text).font(theme::regular(14.0)).line_height(Some(21.0)));
        ui.add_space(16.0);
        if question {
            ui.label(egui::RichText::new(t.text("message-center-fine-question", None)).font(theme::bold(13.0)));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let club = s.career.human_club();
                if controls::button(ui, &t.text("message-center-button-fine", None), controls::Kind::Primary, true).clicked()
                    && let Some(club) = club
                    && s.career.answer_fine(club, coach, i, true)
                {
                    state.fined = Some(i);
                }
                ui.add_space(8.0);
                if controls::button(ui, &t.text("message-center-button-dont-fine", None), controls::Kind::Secondary, true).clicked()
                    && let Some(club) = club
                {
                    s.career.answer_fine(club, coach, i, false);
                }
            });
        } else if state.fined == Some(i) {
            ui.label(egui::RichText::new(t.text("message-center-fined", None)).font(theme::bold(13.0)).color(theme::GOOD));
        } else if about_sponsor {
            sponsors = controls::button(ui, &t.text("message-center-button-sponsors", None), controls::Kind::Primary, true).clicked();
        }
    });
    sponsors
}

#[cfg(test)]
mod tests {
    use super::*;
    use brasfoot_model::mods::{MasterContract, MasterKind, SlotContract, SlotKind, SponsorSlot};

    #[test]
    fn the_commercial_department_tells_each_news() {
        let t = Translator::new(brasfoot_i18n::DEFAULT_LOCALE);
        let slot = SponsorSlot::Sleeve;
        let contract = SlotContract { slot, brand: (0, 0), kind: SlotKind::Fixed, yearly: 2_000_000, bonus: 0, years: 3, valid_until: 0 };
        let brand = brasfoot_model::brands::slot_brand((0, 0));
        for (news, says) in [
            (SponsorNews::Offers { slot, count: 1 }, "uma proposta. Ela vale"),
            (SponsorNews::Offers { slot, count: 3 }, "3 propostas. Elas valem"),
            (SponsorNews::Nobody { slot }, "nenhuma empresa"),
            (SponsorNews::Expired { slot }, "venceram"),
            (SponsorNews::Ended { slot, brand: (0, 0) }, brand.as_str()),
            (SponsorNews::Signed { contract }, "3 temporadas"),
        ] {
            let text = sponsor_body(&t, &news).replace(['\u{2068}', '\u{2069}'], "");
            assert!(text.contains(says) && text.contains("Manga"), "{text}");
        }
        let master = brasfoot_model::brands::MASTER_BRANDS[0];
        let contract = MasterContract { brand: 0, kind: MasterKind::Fixed, yearly: 2_000_000, bonus_top4: 0, bonus_league: 0, bonus_continental: 0, years: 3 };
        for (news, says) in [(SponsorNews::MasterSigned { contract }, "3 temporadas"), (SponsorNews::MasterEnded { brand: 0 }, "terminou")] {
            let text = sponsor_body(&t, &news).replace(['\u{2068}', '\u{2069}'], "");
            assert!(text.contains(says) && text.contains(master), "{text}");
        }
    }
}
