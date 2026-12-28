//! The human coach's job: the board that sacks him (`a.dm`) and the clubs that want him
//! (`a.gO`), an unemployed coach's or one with a club. Both wait for the player's answer once
//! the day is over, before the next one.

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::ClubId;
use brasfoot_model::runtime::Sacking;
use eframe::egui::{self, Color32, RichText, vec2};

use crate::career::JobOffer;
use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::{controls, form, modkit, widgets};
use crate::{glyphs, motion, theme, view};

const WIDTH: f32 = 560.0;

/// Whether the player has a sacking to read or offers to answer. In an online room a player
/// without a club picks one in the room's own window (`room::window`), and the host's world can
/// not change on one screen only.
pub fn waiting(s: &CareerScreen) -> bool {
    s.online.is_none() && !(s.career.runtime.sackings.is_empty() && s.career.job_offers.is_empty())
}

/// The sackings first, then the offers, one coach at a time.
pub fn window(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    if s.online.is_some() {
        s.career.runtime.sackings.clear();
        s.career.job_offers.clear();
        return;
    }
    // the day's own screens come first: the round he was sacked after, the season's end, and
    // any player offer already on screen
    if s.round_open || s.awards.is_some() || s.summary.is_some() || !s.career.systems.squad_offers.is_empty() {
        return;
    }
    if let Some(sacking) = s.career.runtime.sackings.first().cloned() {
        sacked_window(s, &sacking, ctx, t, files);
        return;
    }
    // drop clubs already taken by another human coach (or empty offers) before showing the dialog
    while let Some(offer) = s.career.job_offers.first_mut() {
        offer.clubs.retain(|&c| !s.career.world.club(c).human);
        if !offer.clubs.is_empty() {
            break;
        }
        s.career.job_offers.remove(0);
    }
    if let Some(offer) = s.career.job_offers.first().cloned() {
        offers_window(s, &offer, ctx, t, files);
    }
}

fn sacked_window(s: &mut CareerScreen, sacking: &Sacking, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    let mut open = true;
    motion::dialog(ctx, "coach-sacked", &mut open, vec2(WIDTH, 250.0), form::frame(), |ui, open| {
        let world = &s.career.world;
        let coach = world.coach(sacking.coach).name.clone();
        let club = world.club(sacking.club).name.clone();
        if widgets::dialog_title(ui, files, Some(glyphs::COACHES), &t.text("job-sacked-title", None)) {
            *open = false;
        }
        ui.add_space(8.0);
        modkit::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                widgets::crest(ui, files, world, sacking.club, 48.0);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    modkit::strong(ui, &t.text("job-sacked-text", Some(&args([("coach", coach), ("club", club)]))), 14.0, Color32::WHITE);
                    // aq.sg: 1 the debts, 2 or 3 the results
                    let reason = match sacking.reason {
                        1 => "job-sacked-reason-debts",
                        2 => "job-sacked-reason-results",
                        _ => "job-sacked-reason-confidence",
                    };
                    modkit::text(ui, &t.text(reason, None), 13.0, theme::TEXT);
                    if let Some(successor) = sacking.successor {
                        let name = world.coach(successor).name.clone();
                        modkit::text(ui, &t.text("job-sacked-successor", Some(&args([("coach", name)]))), 12.0, theme::MUTED);
                    }
                });
            });
        });
        ui.add_space(10.0);
        modkit::text(ui, &t.text("job-sacked-next", None), 12.0, theme::MUTED);
        ui.add_space((ui.available_height() - 36.0).max(8.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if controls::button(ui, &t.text("job-sacked-continue", None), controls::Kind::Primary, true).clicked() {
                *open = false;
            }
        });
    });
    if !open {
        s.career.runtime.sackings.remove(0);
        // the line-up of the club he left
        s.lineup_state = None;
        s.lineup_open = false;
    }
}

fn offers_window(s: &mut CareerScreen, offer: &JobOffer, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    let mut taken = None;
    let mut refused = false;
    // neither Esc nor a click outside: a stray one would refuse every club
    let mut keep = true;
    let height = 150.0 + 58.0 * offer.clubs.len().min(6) as f32;
    motion::dialog(ctx, "job-offers", &mut keep, vec2(WIDTH, height), form::frame(), |ui, _| {
        let world = &s.career.world;
        let coach = world.coach(offer.coach);
        ui.horizontal(|ui| {
            widgets::icon_glyph(ui, glyphs::COACHES, 22.0, theme::ACCENT);
            ui.label(RichText::new(t.text("job-offers-title", None)).font(theme::bold(17.0)).color(Color32::WHITE));
        });
        ui.add_space(6.0);
        let current = coach.club_id.map(|c| world.club(c).name.clone());
        let intro = match &current {
            Some(club) => t.text("job-offers-intro-employed", Some(&args([("coach", coach.name.clone()), ("club", club.clone())]))),
            None => t.text("job-offers-intro", Some(&args([("coach", coach.name.clone())]))),
        };
        modkit::text(ui, &intro, 13.0, theme::MUTED);
        ui.add_space(10.0);
        let list = (ui.available_height() - 50.0).max(58.0);
        egui::ScrollArea::vertical().max_height(list).auto_shrink([false, true]).show(ui, |ui| {
            for &club in &offer.clubs {
                if club_row(ui, t, files, s, club) {
                    taken = Some(club);
                }
            }
        });
        ui.add_space((ui.available_height() - 36.0).max(8.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let refuse = match current {
                Some(club) => t.text("job-offers-stay", Some(&args([("club", club)]))),
                None => t.text("job-offers-refuse", None),
            };
            refused = controls::button(ui, &refuse, controls::Kind::Secondary, true).clicked();
        });
    });
    if let Some(club) = taken {
        s.career.job_offers.remove(0);
        if s.career.take_job(offer.coach, club) {
            s.club = club;
            s.selected_player = None;
            s.lineup_state = None;
            s.lineup_open = false;
        }
    } else if refused {
        s.career.job_offers.remove(0);
    }
}

/// A club that wants the coach: its crest, league, place and squad; true when he takes it.
fn club_row(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, s: &CareerScreen, club: ClubId) -> bool {
    let world = &s.career.world;
    let mut taken = false;
    modkit::item(None, Some(theme::CARD)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            widgets::crest(ui, files, world, club, 36.0);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(widgets::club_name(t, world, club)).font(theme::bold(14.0)).color(Color32::WHITE));
                    widgets::flag(ui, files, world.club(club).country, 14.0);
                });
                // not the cash: the books start again with the new coach (`ah.lg()`)
                let squad = &world.club(club).squad;
                let strength = squad.iter().map(|&p| world.player(p).strength as i64).sum::<i64>() / squad.len().max(1) as i64;
                let line = match view::league_place(world, club) {
                    Some((league, place)) => {
                        t.text("job-offers-club", Some(&args([("league", widgets::competition_name(t, world, league)), ("place", place.to_string()), ("strength", strength.to_string())])))
                    }
                    None => t.text("job-offers-club-no-league", Some(&args([("strength", strength.to_string())]))),
                };
                ui.label(RichText::new(line).font(theme::regular(12.0)).color(theme::MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                taken = controls::button(ui, &t.text("job-offers-take", None), controls::Kind::Primary, true).clicked();
            });
        });
    });
    taken
}
