//! The online room beside the career (`docs/online.md`): the panel with the players, their
//! clubs and who is ready, the chat, the host's controls; the button that replaces the day's
//! button; and the choice of a club for a player who just came in.

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::ClubId;
use brasfoot_online::protocol::{Phase, Role};
use eframe::egui::{self, RichText, Stroke, vec2};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::controls::{self, Kind};
use crate::screens::widgets;
use crate::{glyphs, motion, theme};

#[derive(Default)]
pub struct RoomPanelState {
    pub filter: String,
    pub coach_name: String,
    pub picked: Option<ClubId>,
    /// The player closed the club list: he watches until he opens it again.
    pub dismissed: bool,
    /// The club list, worked out once (sorted by country and division).
    clubs: Option<Vec<ClubId>>,
    /// Development: what `dev_actions` did already.
    #[cfg(not(target_arch = "wasm32"))]
    dev_done: [bool; 3],
}

/// The day's button of an online career.
pub fn play_button(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, _files: &GameFiles) {
    let Some(online) = s.online.as_ref() else { return };
    let phase = online.phase();
    let has_club = s.career.human_club().is_some();
    let ready = online.shown_ready();
    let waiting = s.career.human_waiting().is_some();
    let (ready_count, coaches) = online.room().map(|r| (r.coaches_online().filter(|m| m.ready).count(), r.coaches_online().count())).unwrap_or((0, 0));
    let connected = online.closed.is_none();
    let width = ui.available_width();
    let (text, enabled, kind) = match phase {
        Phase::Simulating { .. } => (t.text("online-simulating", None), false, Kind::Secondary),
        Phase::Round => (t.text("online-live-round", None), true, Kind::Primary),
        Phase::Planning if !has_club => (t.text("online-pick-club", None), !online.is_host(), Kind::Primary),
        Phase::Planning if waiting && !ready => (t.text("home-pick-team", None), true, Kind::Primary),
        Phase::Planning if ready => (t.text("online-not-ready", None), true, Kind::Secondary),
        Phase::Planning => (t.text("online-ready", None), true, Kind::Primary),
    };
    ui.allocate_ui(vec2(width, 36.0), |ui| {
        if controls::wide_button(ui, &text, kind, enabled && connected).clicked() {
            match phase {
                Phase::Round => s.round_open = s.round_state.is_some(),
                Phase::Planning if !has_club => s.room_state.dismissed = false,
                Phase::Planning if waiting && !ready => {
                    s.lineup_state = None;
                    s.lineup_open = true;
                }
                Phase::Planning => {
                    if let Some(o) = s.online.as_mut() {
                        o.set_ready(!ready);
                    }
                }
                Phase::Simulating { .. } => {}
            }
        }
    });
    ui.add_space(2.0);
    let line = match phase {
        Phase::Simulating { .. } => t.text("online-simulating-detail", None),
        Phase::Round => t.text("online-live-round-detail", None),
        Phase::Planning => t.text("online-ready-count", Some(&args([("ready", ready_count.to_string()), ("total", coaches.to_string())]))),
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(line).font(theme::regular(12.0)).color(theme::MUTED));
        if s.online.as_ref().is_some_and(|o| o.is_host()) && phase == Phase::Planning && ready_count < coaches {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let response = ui.add(egui::Label::new(RichText::new(t.text("online-force", None)).font(theme::regular(12.0)).color(theme::ACCENT)).sense(egui::Sense::click()));
                if response.on_hover_text(t.text("online-force-tip", None)).clicked()
                    && let Some(o) = s.online.as_mut()
                {
                    o.force = true;
                }
            });
        }
    });
}

/// The room's panel, in a corner over the career; folded, a small bar.
pub fn panel(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    #[cfg(not(target_arch = "wasm32"))]
    dev_actions(s);
    let Some(online) = s.online.as_ref() else { return };
    let open = online.panel_open;
    let screen = ctx.content_rect();
    let width = 320.0;
    let area = egui::Area::new(egui::Id::unique("online-room-panel")).order(egui::Order::Foreground).fixed_pos(egui::pos2(screen.right() - width - 12.0, if open { screen.bottom() - 460.0 } else { screen.bottom() - 52.0 }));
    area.show(ctx, |ui| {
        ui.set_width(width);
        egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(10).inner_margin(10).show(ui, |ui| {
            ui.set_width(width - 20.0);
            header(s, ui, t);
            if s.online.as_ref().is_some_and(|o| o.panel_open) {
                ui.add_space(6.0);
                status(s, ui, t);
                ui.add_space(6.0);
                members(s, ui, t, files);
                ui.add_space(6.0);
                chat(s, ui, t);
            }
        });
    });
    offers(s, ctx, t, files);
    if s.online.as_ref().is_some_and(|o| !o.is_host() && o.closed.is_none() && o.room().is_some()) && s.career.human_club().is_none() && !s.room_state.dismissed {
        club_picker(s, ctx, t, files);
    }
}

fn header(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator) {
    let Some(online) = s.online.as_mut() else { return };
    ui.horizontal(|ui| {
        widgets::icon_glyph(ui, glyphs::USERS, 16.0, theme::ACCENT);
        let title = online.room().map(|r| r.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| t.text("online-room", None));
        ui.label(RichText::new(title).font(theme::bold(13.0)));
        ui.label(RichText::new(&online.code).font(theme::bold(13.0)).color(theme::ACCENT));
        if widgets::icon_button(ui, glyphs::COPY, 14.0, theme::MUTED, true).on_hover_text(t.text("online-copy-invite", None)).clicked() {
            ui.ctx().copy_text(invite_text(t, &online.code));
            crate::notices::push(crate::notices::Notice::new(crate::notices::Kind::Info, crate::notices::Text::key("online-invite-copied")));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let fold = if online.panel_open { "−" } else { "+" };
            if ui.add(egui::Label::new(RichText::new(fold).font(theme::bold(16.0)).color(theme::MUTED)).sense(egui::Sense::click())).clicked() {
                online.panel_open = !online.panel_open;
                online.unread = 0;
            }
            if !online.panel_open && online.unread > 0 {
                ui.label(RichText::new(t.text("online-unread", Some(&args([("count", online.unread.to_string())])))).font(theme::bold(11.0)).color(theme::WARN));
            }
        });
    });
}

/// The text to send a friend: the code and the site's link that opens the room.
pub fn invite_text(t: &Translator, code: &str) -> String {
    t.text("online-invite-text", Some(&args([("code", code.to_owned()), ("link", format!("https://brasfoot-next.github.io/brasfoot-next/?sala={code}"))])))
}

fn status(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator) {
    let ctx = ui.ctx().clone();
    let Some(online) = s.online.as_mut() else { return };
    if let Some(why) = online.closed.clone() {
        ui.label(RichText::new(why).font(theme::regular(12.0)).color(theme::BAD));
        if controls::button(ui, &t.text("online-reconnect", None), Kind::Primary, true).clicked() {
            online.reconnect(&ctx);
        }
        return;
    }
    let text = match online.phase() {
        Phase::Planning => t.text("online-phase-planning", None),
        Phase::Simulating { .. } => t.text("online-simulating", None),
        Phase::Round => t.text("online-live-round", None),
    };
    ui.label(RichText::new(text).font(theme::regular(12.0)).color(theme::MUTED));
    if online.host_away {
        ui.label(RichText::new(t.text("online-host-away", None)).font(theme::regular(12.0)).color(theme::WARN));
        if online.my_role() == Role::CoHost && controls::button(ui, &t.text("online-take-over", None), Kind::Primary, true).clicked() {
            online.claim();
        }
    }
    let (key, tip) = if online.is_host() { ("online-close-room", "online-close-room-tip") } else { ("online-leave", "online-leave-tip") };
    if controls::compact_button(ui, &t.text(key, None), Kind::Secondary, true).on_hover_text(t.text(tip, None)).clicked() {
        online.leave = true;
    }
}

fn members(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, _files: &GameFiles) {
    let Some(online) = s.online.as_ref() else { return };
    let Some(room) = online.room().cloned() else { return };
    let host = online.is_host();
    let me = online.my_key().to_owned();
    let world = &s.career.world;
    let mut action: Option<(String, u8)> = None;
    egui::ScrollArea::vertical().id_salt("online-members").max_height(150.0).show(ui, |ui| {
        for m in &room.members {
            ui.horizontal(|ui| {
                let dot = if m.online { theme::GOOD } else { theme::MUTED.gamma_multiply(0.5) };
                let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.0, dot);
                let name = if m.key == me { t.text("online-you", Some(&args([("name", m.name.clone())]))) } else { m.name.clone() };
                ui.label(RichText::new(name).font(theme::bold(12.0)));
                let role = match m.role {
                    Role::Host => Some("online-role-host"),
                    Role::CoHost => Some("online-role-cohost"),
                    Role::Player => None,
                };
                if let Some(role) = role {
                    ui.label(RichText::new(t.text(role, None)).font(theme::regular(10.0)).color(theme::ACCENT));
                }
                let club = m.coach.and_then(|c| world.coaches.get(c.index())).and_then(|c| c.club_id).map(|c| world.club(c).name.clone());
                ui.label(RichText::new(club.unwrap_or_else(|| t.text("online-no-club", None))).font(theme::regular(11.0)).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if m.ready {
                        widgets::icon_glyph(ui, glyphs::DONE, 14.0, theme::GOOD).on_hover_text(t.text("online-is-ready", None));
                    }
                    if host && m.key != me {
                        ui.menu_button(RichText::new("⋯").font(theme::bold(13.0)), |ui| {
                            let cohost = m.role == Role::CoHost;
                            let key = if cohost { "online-unmake-cohost" } else { "online-make-cohost" };
                            if ui.button(t.text(key, None)).clicked() {
                                action = Some((m.key.clone(), if cohost { 0 } else { 1 }));
                                ui.close();
                            }
                            if m.online && ui.button(t.text("online-kick", None)).clicked() {
                                action = Some((m.key.clone(), 2));
                                ui.close();
                            }
                            if ui.button(t.text("online-ban", None)).clicked() {
                                action = Some((m.key.clone(), 3));
                                ui.close();
                            }
                        });
                    }
                });
            });
        }
    });
    if let (Some((key, what)), Some(online)) = (action, s.online.as_mut()) {
        match what {
            0 => online.set_role(&key, Role::Player),
            1 => online.set_role(&key, Role::CoHost),
            2 => online.kick(&key, false),
            _ => online.kick(&key, true),
        }
    }
}

fn chat(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator) {
    let Some(online) = s.online.as_mut() else { return };
    online.unread = 0;
    egui::Frame::new().fill(theme::HEADER).corner_radius(6).inner_margin(6).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical().id_salt("online-chat").max_height(160.0).min_scrolled_height(160.0).stick_to_bottom(true).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for line in &online.chat {
                if line.from.is_empty() {
                    ui.label(RichText::new(&line.text).font(theme::regular(11.0)).italics().color(theme::MUTED));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new(format!("{}:", line.from)).font(theme::bold(12.0)).color(theme::TEXT_BLUE));
                        ui.label(RichText::new(&line.text).font(theme::regular(12.0)));
                    });
                }
            }
        });
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let edit = ui.add(egui::TextEdit::singleline(&mut online.chat_input).hint_text(t.text("online-chat-hint", None)).desired_width(ui.available_width() - 60.0).char_limit(300));
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if controls::compact_button(ui, &t.text("online-chat-send", None), Kind::Secondary, true).clicked() || enter {
            online.send_chat();
            edit.request_focus();
        }
    });
}

/// A player who came in without a club picks one: the clubs without a human coach.
fn club_picker(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    let state = &mut s.room_state;
    if state.coach_name.is_empty() {
        state.coach_name = s.online.as_ref().and_then(|o| o.me().map(|m| m.name.clone())).unwrap_or_default();
    }
    let world = &s.career.world;
    let clubs = state.clubs.get_or_insert_with(|| {
        let mut clubs: Vec<ClubId> = crate::view::competitions(world)
            .into_iter()
            .filter_map(|c| world.competition(c).league)
            .flat_map(|stage| world.stage(stage).clubs.clone())
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        clubs.retain(|c| seen.insert(*c));
        clubs
    });
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(16);
    let mut open = true;
    let mut take = None;
    motion::dialog(ctx, "online-club-picker", &mut open, vec2(560.0, 560.0), frame, |ui, _| {
        ui.label(RichText::new(t.text("online-pick-club-title", None)).font(theme::bold(18.0)));
        ui.label(RichText::new(t.text("online-pick-club-detail", None)).font(theme::regular(12.0)).color(theme::MUTED));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(t.text("online-coach-name", None));
            ui.add(egui::TextEdit::singleline(&mut state.coach_name).desired_width(200.0).char_limit(30));
        });
        ui.horizontal(|ui| {
            ui.label(t.text("online-club-search", None));
            ui.add(egui::TextEdit::singleline(&mut state.filter).desired_width(200.0));
        });
        ui.add_space(6.0);
        let filter = crate::screens::new_game::collate(state.filter.trim());
        egui::ScrollArea::vertical().id_salt("online-clubs").max_height(370.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for &c in clubs.iter() {
                let club = world.club(c);
                if club.human || (!filter.is_empty() && !crate::screens::new_game::collate(&club.name).contains(&filter)) {
                    continue;
                }
                let selected = state.picked == Some(c);
                ui.horizontal(|ui| {
                    widgets::crest(ui, files, world, c, 18.0);
                    let text = RichText::new(&club.name).font(theme::regular(13.0)).color(if selected { theme::ACCENT } else { theme::TEXT });
                    if ui.add(egui::Label::new(text).sense(egui::Sense::click())).clicked() {
                        state.picked = Some(c);
                    }
                });
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let ready = state.picked.is_some() && !state.coach_name.trim().is_empty();
            if controls::button(ui, &t.text("online-take-club", None), Kind::Primary, ready).clicked()
                && let Some(c) = state.picked
            {
                take = Some((c, state.coach_name.trim().to_owned(), world.club(c).country));
            }
            ui.label(RichText::new(t.text("online-pick-club-spectator", None)).font(theme::regular(11.0)).color(theme::MUTED));
        });
    });
    if let (Some((club, name, country)), Some(online)) = (take, s.online.as_mut()) {
        online.take_club(club, &name, country);
    }
    if !open {
        // he watches without a club; the button of the main screen opens the list again
        s.room_state.dismissed = true;
    }
}

/// The first offer of another human for one of his players: accept or turn it down.
fn offers(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    let Some(offer) = s.online.as_ref().and_then(|o| o.offers.first().cloned()) else { return };
    let world = &s.career.world;
    let Some(player) = world.players.get(offer.player.index()) else { return };
    let text = t.text(
        "online-offer-body",
        Some(&args([
            ("name", offer.from_name.clone()),
            ("club", world.club(offer.buyer).name.clone()),
            ("player", player.name.clone()),
            ("fee", crate::format::money(t, offer.fee as i64).trim().to_owned()),
        ])),
    );
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(16);
    let mut open = true;
    let mut answer = None;
    motion::dialog(ctx, "online-offer", &mut open, vec2(420.0, 150.0), frame, |ui, _| {
        ui.horizontal(|ui| {
            widgets::crest(ui, files, world, offer.buyer, 28.0);
            ui.label(RichText::new(t.text("online-offer-title", None)).font(theme::bold(17.0)));
        });
        ui.add_space(8.0);
        ui.label(RichText::new(text).font(theme::regular(13.0)));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if controls::button(ui, &t.text("online-offer-accept", None), Kind::Primary, true).clicked() {
                answer = Some(true);
            }
            if controls::button(ui, &t.text("online-offer-decline", None), Kind::Secondary, true).clicked() {
                answer = Some(false);
            }
        });
    });
    if !open {
        answer = Some(false);
    }
    if let (Some(accepted), Some(online)) = (answer, s.online.as_mut()) {
        online.answer_offer(&mut s.career, 0, accepted);
    }
}

/// Development, for screenshots of a room: `BF_ONLINE_TAKE` takes the first free club of the
/// league of the host's, `BF_ONLINE_CHAT=<text>` says it once, `BF_ONLINE_OFFER=<amount>`
/// offers it for the best player of the host's club.
#[cfg(not(target_arch = "wasm32"))]
fn dev_actions(s: &mut CareerScreen) {
    let Some(online) = s.online.as_mut() else { return };
    let Some(room) = online.room().cloned() else { return };
    let world = &s.career.world;
    let host_club = room.members.iter().find(|m| m.role == Role::Host).and_then(|m| m.coach).and_then(|c| world.coaches.get(c.index())).and_then(|c| c.club_id);
    let done = &mut s.room_state.dev_done;
    if !done[0] && std::env::var_os("BF_ONLINE_TAKE").is_some() && online.me().is_some_and(|m| m.coach.is_none()) && !online.is_host() {
        done[0] = true;
        let near = host_club.map(|c| world.club(c));
        let free = world.game.clubs.iter().copied().find(|&c| !world.club(c).human && near.is_none_or(|n| world.club(c).division == n.division && world.club(c).country == n.country));
        if let Some(c) = free {
            online.take_club(c, &online.identity.name.clone(), world.club(c).country);
        }
    }
    if !done[1] && let Ok(text) = std::env::var("BF_ONLINE_CHAT") {
        done[1] = true;
        online.chat_input = text;
        online.send_chat();
    }
    if !done[2]
        && let Ok(amount) = std::env::var("BF_ONLINE_OFFER")
        && online.me().is_some_and(|m| m.coach.is_some())
        && let Some(mine) = s.career.human_club()
        && let Some(theirs) = host_club
    {
        done[2] = true;
        let best = world.club(theirs).squad.iter().copied().max_by_key(|&p| world.player(p).strength);
        if let Some(p) = best {
            online.send_offer(world, p, mine, amount.parse().unwrap_or(1_000_000));
        }
    }
}
