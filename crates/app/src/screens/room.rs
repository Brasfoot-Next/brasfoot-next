//! The online room beside the career (`docs/online.md`): Modern room overlay, pre-game Lobby,
//! eligible club picker & "Criar seu próprio time" studio with procedural crests, timed offers
//! with counter-offers, pre-round auto-sub plan, and Final Podium screen.

use neofoot_i18n::{Translator, args};
use neofoot_model::ids::ClubId;
use neofoot_model::mods::CrestDesign;
use neofoot_online::protocol::{Phase, Role};
use neofoot_online::rules::{AutoSubPlan, ClubSelectionMode, CustomClubSpec, RoomFormat, RoomPodium, eligible_clubs};
use eframe::egui::{self, Color32, RichText, Stroke, vec2};

use crate::game_files::GameFiles;
use crate::layout::{self, Layout};
use crate::online::unix_now;
use crate::screens::career::CareerScreen;
use crate::screens::controls::{self, Kind};
use crate::screens::crest_art;
use crate::screens::modkit::{GOLD, GREEN};
use crate::screens::widgets::{self, ClubPicture};
use crate::{glyphs, motion, theme};

pub struct RoomPanelState {
    pub filter: String,
    pub coach_name: String,
    pub picked: Option<ClubId>,
    /// The player closed the club list: he watches until he opens it again.
    pub dismissed: bool,
    /// The player closed the final podium dialog (can reopen via play button).
    pub podium_dismissed: bool,
    /// Custom club studio state ("Criar seu próprio time ao entrar na sala").
    pub custom_name: String,
    pub custom_short: String,
    pub custom_stadium: String,
    pub custom_palette: usize,
    pub custom_crest: CrestDesign,
    pub custom_seed: u64,
    /// Counter-offer fee text input.
    pub counter_fee_text: String,
    #[cfg(not(target_arch = "wasm32"))]
    dev_done: [bool; 4],
}

impl Default for RoomPanelState {
    fn default() -> Self {
        let palette = crest_art::PALETTES[0];
        RoomPanelState {
            filter: String::new(),
            coach_name: String::new(),
            picked: None,
            dismissed: false,
            podium_dismissed: false,
            custom_name: String::new(),
            custom_short: String::new(),
            custom_stadium: String::new(),
            custom_palette: 0,
            custom_crest: crest_art::starting_design("NF", palette[0], palette[1]),
            custom_seed: 1,
            counter_fee_text: String::new(),
            #[cfg(not(target_arch = "wasm32"))]
            dev_done: [false; 4],
        }
    }
}

fn format_countdown(deadline: i64) -> String {
    let rem = (deadline - unix_now()).max(0);
    if rem >= 3600 {
        format!("{:02}h{:02}m", rem / 3600, (rem % 3600) / 60)
    } else {
        format!("{:02}:{:02}", rem / 60, rem % 60)
    }
}

/// The day's button of an online career (with live turn countdown, Lobby start, or Podium).
pub fn play_button(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, _files: &GameFiles) {
    let Some(online) = s.online.as_ref() else { return };
    let phase = online.phase();
    let has_club = s.career.human_club().is_some();
    let ready = online.shown_ready();
    let waiting = s.career.human_waiting().is_some();
    let (ready_count, coaches) = online.room().map(|r| (r.coaches_online().filter(|m| m.ready).count(), r.coaches_online().count())).unwrap_or((0, 0));
    let connected = online.closed.is_none();
    // fixed hours: ready is a team set and queued, and who closed the game counts too
    let scheduled = online.rules().is_scheduled_daily() && has_club;
    let sending = ready && !online.ready();
    let has_match = s.career.human_club().is_some_and(|c| crate::view::next_match(&s.career.world, c).is_some());
    let (set_count, all_coaches) = online.room().map_or((0, 0), |r| (r.ready_count(), r.coach_count()));
    let width = ui.available_width();
    let countdown = phase.deadline_unix().map(format_countdown);

    let (text, enabled, kind) = match &phase {
        Phase::Lobby => (t.text("online-lobby-start", None), online.is_host(), Kind::Primary),
        Phase::Finished { .. } => (t.text("online-finished-podium", None), true, Kind::Primary),
        Phase::Simulating { .. } => (t.text("online-simulating", None), false, Kind::Secondary),
        Phase::Round => (t.text("online-live-round", None), true, Kind::Primary),
        Phase::Planning { .. } if !has_club => (t.text("online-pick-club", None), !online.is_host(), Kind::Primary),
        Phase::Planning { .. } if scheduled && sending => (t.text("online-lineup-sending", None), false, Kind::Secondary),
        Phase::Planning { .. } if scheduled && ready => (t.text("online-lineup-set", None), true, Kind::Done),
        Phase::Planning { .. } if waiting && !ready || scheduled && has_match => (t.text("home-pick-team", None), true, Kind::Primary),
        Phase::Planning { .. } if ready => (t.text("online-not-ready", None), true, Kind::Secondary),
        Phase::Planning { .. } => (t.text("online-ready", None), true, Kind::Primary),
    };
    let button_label = match (&phase, &countdown) {
        (Phase::Planning { .. }, Some(cd)) => format!("{text} ({cd})"),
        _ => text,
    };
    ui.allocate_ui(vec2(width, 36.0), |ui| {
        if controls::wide_button(ui, &button_label, kind, enabled && connected).clicked() {
            match phase {
                Phase::Lobby => {
                    if let Some(o) = s.online.as_mut()
                        && o.is_host()
                    {
                        o.start_room();
                    }
                }
                Phase::Finished { .. } => {
                    s.room_state.podium_dismissed = false;
                }
                Phase::Round => s.round_open = s.round_state.is_some(),
                Phase::Planning { .. } if !has_club => s.room_state.dismissed = false,
                Phase::Planning { .. } if waiting && !ready || scheduled && has_match => {
                    s.lineup_state = None;
                    s.lineup_open = true;
                }
                Phase::Planning { .. } => {
                    if let Some(o) = s.online.as_mut() {
                        o.set_ready(!ready);
                    }
                }
                Phase::Simulating { .. } => {}
            }
        }
    });
    ui.add_space(2.0);
    let line = match &phase {
        Phase::Lobby => t.text("online-phase-lobby", None),
        Phase::Finished { .. } => t.text("online-phase-finished", None),
        Phase::Simulating { .. } => t.text("online-simulating-detail", None),
        Phase::Round => t.text("online-live-round-detail", None),
        Phase::Planning { .. } if scheduled => {
            t.text("online-lineup-count", Some(&args([("ready", set_count.to_string()), ("total", all_coaches.to_string())])))
        }
        Phase::Planning { .. } => {
            let base = t.text("online-ready-count", Some(&args([("ready", ready_count.to_string()), ("total", coaches.to_string())])));
            match countdown {
                Some(cd) => format!("{base} · Tempo: {cd}"),
                None => base,
            }
        }
    };
    if phase.deadline_unix().is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(line).font(theme::regular(12.0)).color(theme::MUTED));
        if s.online.as_ref().is_some_and(|o| o.is_host()) && phase.is_planning() && ready_count < coaches {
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
    if scheduled && phase.is_planning() && !sending {
        ui.add(egui::Label::new(RichText::new(t.text(lineup_hint(ready, set_count), None)).font(theme::regular(11.0)).color(if ready { theme::GOOD } else { theme::MUTED })).wrap());
    }
}

/// What happens at the next hour of a league with fixed hours, for this coach.
fn lineup_hint(ready: bool, set_count: usize) -> &'static str {
    match (ready, set_count) {
        (true, _) => "online-lineup-queued",
        (false, 0) => "online-lineup-nobody",
        (false, _) => "online-lineup-missing",
    }
}

/// The room's panel, in a corner over the career, plus Lobby, Club Picker, Offers and Podium.
pub fn panel(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    #[cfg(not(target_arch = "wasm32"))]
    dev_actions(s);
    let Some(online) = s.online.as_ref() else { return };
    let open = online.panel_open;
    let phase = online.phase();
    let official = online.rules().official;
    let screen = ctx.content_rect();
    let width = 360.0;
    let panel_h = if open { 480.0 } else { 48.0 };
    let area = egui::Area::new(egui::Id::unique("online-room-panel"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(screen.right() - width - 14.0, (screen.bottom() - panel_h).max(52.0)));
    area.show(ctx, |ui| {
        ui.set_width(width);
        let accent = if official { GOLD } else { theme::ACCENT };
        let frame_resp = egui::Frame::new()
            .fill(theme::PANEL)
            .stroke(Stroke::new(1.0, theme::BORDER))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(width - 28.0);
                header(s, ui, t);
                if s.online.as_ref().is_some_and(|o| o.panel_open) {
                    ui.add_space(8.0);
                    status(s, ui, t);
                    ui.add_space(8.0);
                    auto_sub_bar(s, ui, t);
                    ui.add_space(8.0);
                    members(s, ui, t, files);
                    ui.add_space(8.0);
                    chat(s, ui, t);
                }
            });
        let top_bar = egui::Rect::from_min_size(
            egui::pos2(frame_resp.response.rect.left() + 12.0, frame_resp.response.rect.top()),
            vec2((frame_resp.response.rect.width() - 24.0).max(0.0), 2.5),
        );
        ui.painter().rect_filled(top_bar, 2.0, accent);
    });

    if phase.is_lobby() {
        lobby_modal(s, ctx, t, files);
    }
    if let Phase::Finished { podium } = phase
        && !s.room_state.podium_dismissed
    {
        podium_modal(s, ctx, t, &podium);
    }
    offers(s, ctx, t, files);
    counter_offers(s, ctx, t, files);
    if s.online.as_ref().is_some_and(|o| !o.is_host() && o.closed.is_none() && o.room().is_some() && !o.phase().is_finished())
        && s.career.human_club().is_none()
        && !s.room_state.dismissed
    {
        club_picker(s, ctx, t, files);
    }
}

fn header(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator) {
    let Some(online) = s.online.as_mut() else { return };
    let accent = if online.rules().official { GOLD } else { theme::ACCENT };
    let title = online
        .room()
        .map(|r| r.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| t.text("online-room", None));

    // Row 1: crisp vector icon + truncated title on left, dedicated minimize button on right (zero overlap)
    ui.horizontal(|ui| {
        let total_w = ui.available_width();
        let (icon_rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
        ui.painter().rect_filled(icon_rect, 6.0, accent.gamma_multiply(0.18));
        widgets::paint_glyph(ui.painter(), icon_rect.shrink(4.0), glyphs::USERS, accent);
        ui.add_space(4.0);

        let right_reserve = if !online.panel_open && online.unread > 0 { 92.0 } else { 32.0 };
        let title_w = (total_w - 22.0 - 12.0 - right_reserve).max(80.0);
        let mut job = egui::text::LayoutJob::simple_singleline(title.clone(), theme::bold(13.0), Color32::WHITE);
        job.wrap = egui::text::TextWrapping::truncate_at_width(title_w);
        let galley = ui.painter().layout_job(job);
        let (t_rect, t_resp) = ui.allocate_exact_size(vec2(title_w, 22.0), egui::Sense::hover());
        ui.painter().galley(egui::pos2(t_rect.left(), t_rect.center().y - galley.size().y * 0.5), galley, Color32::WHITE);
        t_resp.on_hover_text(title);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (btn_rect, btn_resp) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::click());
            let fill = if btn_resp.hovered() { theme::CARD_HOVER } else { theme::CARD };
            ui.painter().rect_filled(btn_rect, 6.0, fill);
            ui.painter().rect_stroke(btn_rect, 6.0, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
            let fold = if online.panel_open { "−" } else { "+" };
            let f_galley = ui.painter().layout_no_wrap(fold.to_owned(), theme::bold(14.0), theme::TEXT);
            ui.painter().galley(btn_rect.center() - f_galley.size() * 0.5, f_galley, theme::TEXT);
            if btn_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                online.panel_open = !online.panel_open;
                online.unread = 0;
            }
            if !online.panel_open && online.unread > 0 {
                small_badge(ui, &t.text("online-unread", Some(&args([("count", online.unread.to_string())]))), theme::WARN);
            }
        });
    });

    // Row 2 (only when open): clickable room code copy chip + clean leave button on the right
    if online.panel_open {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let code_label = format!("{}  Copiar", online.code);
            let c_galley = ui.painter().layout_no_wrap(code_label, theme::bold(11.0), theme::ACCENT);
            let chip_size = vec2(c_galley.size().x + 16.0, 22.0);
            let (c_rect, c_resp) = ui.allocate_exact_size(chip_size, egui::Sense::click());
            let c_fill = if c_resp.hovered() { theme::ACCENT.gamma_multiply(0.24) } else { theme::ACCENT.gamma_multiply(0.14) };
            ui.painter().rect_filled(c_rect, 5.0, c_fill);
            ui.painter().galley(c_rect.center() - c_galley.size() * 0.5, c_galley, theme::ACCENT);
            if c_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t.text("online-copy-invite", None)).clicked() {
                ui.ctx().copy_text(invite_text(t, &online.code));
                crate::notices::push(crate::notices::Notice::new(crate::notices::Kind::Info, crate::notices::Text::key("online-invite-copied")));
            }

            let rules = online.rules();
            let fmt_text = match rules.format {
                RoomFormat::DailyLeague { rounds_per_day, .. } => format!("Semanal {rounds_per_day}/dia"),
                RoomFormat::Lightning { turn_seconds, .. } => format!("Relâmpago {}m", turn_seconds / 60),
                RoomFormat::Private { turn_seconds: Some(sec) } => format!("Turno {}m", sec / 60),
                RoomFormat::Private { turn_seconds: None } => "Livre".into(),
            };
            small_badge(ui, &fmt_text, accent);
            if let Some(max) = rules.max_seasons {
                small_badge(ui, &format!("T{}/{max}", s.career.world.season()), theme::MUTED);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (key, tip) = if online.is_host() { ("online-close-room", "online-close-room-tip") } else { ("online-leave", "online-leave-tip") };
                let s_galley = ui.painter().layout_no_wrap("Sair".to_owned(), theme::bold(11.0), theme::MUTED);
                let (s_rect, s_resp) = ui.allocate_exact_size(vec2(s_galley.size().x + 14.0, 22.0), egui::Sense::click());
                if s_resp.hovered() {
                    ui.painter().rect_filled(s_rect, 5.0, theme::BAD.gamma_multiply(0.18));
                }
                let s_col = if s_resp.hovered() { theme::BAD } else { theme::MUTED };
                ui.painter().galley(s_rect.center() - s_galley.size() * 0.5, s_galley, s_col);
                if s_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t.text(tip, None)).clicked() {
                    let _ = key;
                    online.leave = true;
                }
            });
        });
    }
}

pub fn invite_text(t: &Translator, code: &str) -> String {
    t.text("online-invite-text", Some(&args([("code", code.to_owned()), ("link", format!("https://play.neofoot.app/?sala={code}"))])))
}

fn status(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator) {
    let ctx = ui.ctx().clone();
    let Some(online) = s.online.as_mut() else { return };
    if online.is_reconnecting() {
        egui::Frame::new()
            .fill(theme::WARN.gamma_multiply(0.14))
            .stroke(Stroke::new(1.0, theme::WARN.gamma_multiply(0.45)))
            .corner_radius(7)
            .inner_margin(egui::Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Reconectando automaticamente à sala...").font(theme::bold(11.5)).color(theme::WARN));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if controls::compact_button(ui, "Agora", Kind::Secondary, true).clicked() {
                            online.reconnect(&ctx);
                        }
                    });
                });
            });
        return;
    }
    if let Some(why) = online.closed.clone() {
        egui::Frame::new()
            .fill(theme::BAD.gamma_multiply(0.14))
            .stroke(Stroke::new(1.0, theme::BAD.gamma_multiply(0.45)))
            .corner_radius(7)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(why).font(theme::regular(11.5)).color(theme::BAD)).wrap());
                ui.add_space(6.0);
                if controls::compact_button(ui, &t.text("online-reconnect", None), Kind::Primary, true).clicked() {
                    online.reconnect(&ctx);
                }
            });
        return;
    }
    if online.rules().is_scheduled_daily()
        && let Some(room) = online.room()
        && let Phase::Planning { deadline_unix } = room.phase
    {
        let (set, total) = (room.ready_count(), room.coach_count());
        let ready = online.ready();
        ui.horizontal(|ui| {
            let color = if set > 0 { theme::GOOD } else { theme::MUTED };
            small_badge(ui, &t.text("online-lineup-count", Some(&args([("ready", set.to_string()), ("total", total.to_string())]))), color);
            if let Some(d) = deadline_unix {
                small_badge(ui, &t.text("online-next-round", Some(&args([("time", format_countdown(d))]))), theme::ACCENT);
            }
        });
        if s.career.human_club().is_some() {
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(t.text(lineup_hint(ready, set), None)).font(theme::regular(11.5)).color(theme::MUTED)).wrap());
        }
        return;
    }
    let text = match online.phase() {
        Phase::Lobby => t.text("online-phase-lobby", None),
        Phase::Planning { .. } => t.text("online-phase-planning", None),
        Phase::Simulating { .. } => t.text("online-simulating", None),
        Phase::Round => t.text("online-live-round", None),
        Phase::Finished { .. } => t.text("online-phase-finished", None),
    };
    ui.add(egui::Label::new(RichText::new(text).font(theme::regular(11.5)).color(theme::MUTED)).wrap());
    if online.host_away {
        ui.add_space(4.0);
        ui.label(RichText::new(t.text("online-host-away", None)).font(theme::regular(11.5)).color(theme::WARN));
        if online.my_role() == Role::CoHost && controls::compact_button(ui, &t.text("online-take-over", None), Kind::Primary, true).clicked() {
            online.claim();
        }
    }
}

/// Pre-round automatic substitution plan selector (especially useful in Daily League).
fn auto_sub_bar(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator) {
    let Some(online) = s.online.as_mut() else { return };
    if s.career.human_club().is_none() {
        return;
    }
    let current = online.me().map_or(AutoSubPlan::AssistantAuto, |m| m.auto_sub);
    let label = |p: AutoSubPlan| match p {
        AutoSubPlan::Off => t.text("online-autosub-off", None),
        AutoSubPlan::AssistantAuto => t.text("online-autosub-assistant", None),
        AutoSubPlan::Conservative => t.text("online-autosub-conservative", None),
        AutoSubPlan::Aggressive => t.text("online-autosub-aggressive", None),
    };
    let mut picked = current;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Subs auto:").font(theme::bold(11.0)).color(theme::MUTED));
        egui::ComboBox::from_id_salt("online-autosub-plan")
            .width(220.0)
            .selected_text(label(picked))
            .show_ui(ui, |ui| {
                for plan in [AutoSubPlan::AssistantAuto, AutoSubPlan::Conservative, AutoSubPlan::Aggressive, AutoSubPlan::Off] {
                    ui.selectable_value(&mut picked, plan, label(plan));
                }
            });
    });
    if picked != current {
        online.set_auto_sub(picked);
    }
}

fn members(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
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
                let club_id = m.coach.and_then(|c| world.coaches.get(c.index())).and_then(|c| c.club_id);
                if let Some(cid) = club_id {
                    widgets::crest(ui, files, world, cid, 14.0);
                }
                let name = if m.key == me { t.text("online-you", Some(&args([("name", m.name.clone())]))) } else { m.name.clone() };
                ui.label(RichText::new(name).font(theme::bold(12.0)));
                let club = club_id.map(|c| world.club(c).name.clone());
                ui.label(RichText::new(club.unwrap_or_else(|| t.text("online-no-club", None))).font(theme::regular(11.0)).color(theme::MUTED));
                if m.afk_streak > 0 {
                    small_badge(ui, &format!("AFK {}", m.afk_streak), theme::WARN);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if m.ready {
                        widgets::icon_glyph(ui, glyphs::DONE, 14.0, theme::GOOD).on_hover_text(t.text("online-is-ready", None));
                    }
                    if host && m.key != me {
                        ui.menu_button(RichText::new("...").font(theme::bold(12.0)), |ui| {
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
        egui::ScrollArea::vertical().id_salt("online-chat").max_height(130.0).min_scrolled_height(110.0).stick_to_bottom(true).show(ui, |ui| {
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
        let edit = ui.add(egui::TextEdit::singleline(&mut online.chat_input).hint_text(t.text("online-chat-hint", None)).desired_width(ui.available_width() - 64.0).char_limit(300));
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if controls::compact_button(ui, &t.text("online-chat-send", None), Kind::Secondary, true).clicked() || enter {
            online.send_chat();
            edit.request_focus();
        }
    });
}

/// Pre-game Lobby modal shown while `Phase::Lobby` is active.
fn lobby_modal(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    let Some(online) = s.online.as_ref() else { return };
    let Some(room) = online.room().cloned() else { return };
    let is_host = online.is_host();
    let has_club = s.career.human_club().is_some();
    let code = online.code.clone();
    let rules = room.rules.clone();
    let modern = layout::current() == Layout::Modern;
    let world = &s.career.world;

    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(14);
    let mut keep = true;
    let mut start_clicked = false;
    let mut open_picker = false;

    motion::dialog(ctx, "online-lobby-dialog", &mut keep, vec2(640.0, 480.0), frame, |ui, _| {
        ui.horizontal(|ui| {
            if modern {
                let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), egui::Sense::hover());
                widgets::paint_club_picture(ui, r, ClubPicture::Competition, true);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(&room.name).font(theme::bold(18.0)).color(Color32::WHITE));
                ui.label(RichText::new(format!("Lobby pré-jogo · Código {code} · {}/{} técnicos", room.coach_count(), rules.coach_cap())).font(theme::regular(12.0)).color(theme::MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if controls::compact_button(ui, &t.text("online-copy-invite", None), Kind::Secondary, true).clicked() {
                    ctx.copy_text(invite_text(t, &code));
                    crate::notices::push(crate::notices::Notice::new(crate::notices::Kind::Info, crate::notices::Text::key("online-invite-copied")));
                }
            });
        });
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            let seasons = rules.max_seasons.map_or_else(|| "Temporadas ilimitadas".into(), |n| format!("{n} temporada(s)"));
            small_badge(ui, &seasons, GOLD);
            let sel = match rules.selection {
                ClubSelectionMode::FreePick => "Escolha livre",
                ClubSelectionMode::RandomDraw => "Sorteio automático",
                ClubSelectionMode::CreateOwnClub { balanced_squad: true } => "Criar próprio clube (equilibrado)",
                ClubSelectionMode::CreateOwnClub { balanced_squad: false } => "Criar próprio clube",
            };
            small_badge(ui, sel, theme::ACCENT);
            if rules.official {
                small_badge(ui, "Sala Oficial", GREEN);
            }
        });
        ui.add_space(10.0);
        egui::ScrollArea::vertical().id_salt("lobby-members-grid").max_height(280.0).show(ui, |ui| {
            for m in &room.members {
                egui::Frame::new().fill(theme::CARD).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(8).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let club_id = m.coach.and_then(|c| world.coaches.get(c.index())).and_then(|c| c.club_id);
                        if let Some(cid) = club_id {
                            widgets::crest(ui, files, world, cid, 24.0);
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&m.name).font(theme::bold(13.0)));
                            let club_name = club_id.map(|c| world.club(c).name.clone()).unwrap_or_else(|| t.text("online-no-club", None));
                            ui.label(RichText::new(club_name).font(theme::regular(11.5)).color(theme::MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let badge = if m.online { ("Online", GREEN) } else { ("Offline", theme::MUTED) };
                            small_badge(ui, badge.0, badge.1);
                        });
                    });
                });
                ui.add_space(5.0);
            }
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if !has_club && !is_host && controls::button(ui, &t.text("online-pick-club", None), Kind::Primary, true).clicked() {
                open_picker = true;
            }
            if is_host && controls::button(ui, &t.text("online-lobby-start", None), Kind::Primary, true).clicked() {
                start_clicked = true;
            }
        });
    });

    if open_picker {
        s.room_state.dismissed = false;
    }
    if start_clicked && let Some(o) = s.online.as_mut() {
        o.start_room();
    }
}

/// Modern Club Picker, Random Draw, and "Criar seu próprio time" studio.
fn club_picker(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    let rules = s.online.as_ref().map(|o| o.rules()).unwrap_or_default();
    let state = &mut s.room_state;
    if state.coach_name.is_empty() {
        state.coach_name = s.online.as_ref().and_then(|o| o.me().map(|m| m.name.clone())).unwrap_or_default();
    }
    let world = &s.career.world;
    let eligible = eligible_clubs(world, &rules);
    let create_mode = matches!(rules.selection, ClubSelectionMode::CreateOwnClub { .. });
    let random_mode = matches!(rules.selection, ClubSelectionMode::RandomDraw);

    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
    let size = if create_mode { vec2(780.0, 580.0) } else { vec2(600.0, 560.0) };
    let mut open = true;
    let mut take: Option<(Option<ClubId>, String, i32, Option<CustomClubSpec>)> = None;

    motion::dialog(ctx, "online-club-picker", &mut open, size, frame, |ui, _| {
        let heading = if create_mode {
            t.text("online-custom-club-title", None)
        } else {
            t.text("online-pick-club-title", None)
        };
        ui.label(RichText::new(heading).font(theme::bold(18.0)).color(GOLD));
        ui.label(RichText::new(t.text("online-pick-club-detail", None)).font(theme::regular(12.0)).color(theme::MUTED));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(t.text("online-coach-name", None));
            ui.add(egui::TextEdit::singleline(&mut state.coach_name).desired_width(220.0).char_limit(30));
        });
        ui.add_space(8.0);

        if random_mode {
            ui.label(RichText::new(format!("Esta sala usa sorteio automático entre {} clubes elegíveis.", eligible.len())).font(theme::regular(13.0)));
            ui.add_space(12.0);
            let ready = !eligible.is_empty() && !state.coach_name.trim().is_empty();
            if controls::button(ui, "Sortear meu clube", Kind::Primary, ready).clicked() {
                let country = eligible.first().map_or(29, |&c| world.club(c).country);
                take = Some((None, state.coach_name.trim().to_owned(), country, None));
            }
            return;
        }

        let draw_list = |ui: &mut egui::Ui, state: &mut RoomPanelState| {
            ui.horizontal(|ui| {
                ui.label(t.text("online-club-search", None));
                ui.add(egui::TextEdit::singleline(&mut state.filter).desired_width(200.0));
            });
            ui.add_space(6.0);
            let filter = crate::screens::new_game::collate(state.filter.trim());
            egui::ScrollArea::vertical().id_salt("online-clubs-v2").max_height(360.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for &c in &eligible {
                    let club = world.club(c);
                    if !filter.is_empty() && !crate::screens::new_game::collate(&club.name).contains(&filter) {
                        continue;
                    }
                    let selected = state.picked == Some(c);
                    let avg = if club.squad.is_empty() {
                        0
                    } else {
                        club.squad.iter().map(|&p| neofoot_engine::tactics::best_value(world, p)).sum::<i32>() / club.squad.len() as i32
                    };
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), egui::Sense::click());
                    let fill = if selected {
                        theme::SELECTION
                    } else if resp.hovered() {
                        theme::HOVER
                    } else {
                        theme::CARD
                    };
                    ui.painter().rect_filled(rect, 6.0, fill);
                    let inner = rect.shrink2(vec2(8.0, 4.0));
                    let crest_rect = egui::Rect::from_min_size(inner.min, vec2(22.0, 22.0));
                    widgets::paint_club_badge(ui, files, world, c, crest_rect);
                    ui.painter().text(
                        egui::pos2(crest_rect.right() + 8.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("{} (Div {} · {}★)", club.name, club.division, club.reputation),
                        theme::bold(12.5),
                        if selected { Color32::WHITE } else { theme::TEXT },
                    );
                    if avg > 0 {
                        widgets::paint_overall(ui.painter(), egui::pos2(rect.right() - 24.0, rect.center().y), avg, theme::bold(11.0));
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        state.picked = Some(c);
                    }
                    ui.add_space(3.0);
                }
            });
        };

        if create_mode {
            ui.columns(2, |cols| {
                cols[0].label(RichText::new("1. Escolha a vaga na liga").font(theme::bold(13.0)).color(theme::ACCENT));
                draw_list(&mut cols[0], state);

                cols[1].label(RichText::new("2. Personalize seu clube").font(theme::bold(13.0)).color(GOLD));
                cols[1].add_space(4.0);
                cols[1].label(t.text("online-custom-club-name", None));
                cols[1].add(egui::TextEdit::singleline(&mut state.custom_name).desired_width(280.0).char_limit(28));
                cols[1].label(t.text("online-custom-club-short", None));
                if cols[1].add(egui::TextEdit::singleline(&mut state.custom_short).desired_width(90.0).char_limit(4)).changed() {
                    state.custom_short = state.custom_short.to_uppercase();
                    state.custom_crest.text = state.custom_short.clone();
                }
                cols[1].label(t.text("online-custom-club-stadium", None));
                cols[1].add(egui::TextEdit::singleline(&mut state.custom_stadium).desired_width(280.0).char_limit(32));
                cols[1].add_space(8.0);
                cols[1].horizontal(|ui| {
                    let (preview, _) = ui.allocate_exact_size(vec2(86.0, 86.0), egui::Sense::hover());
                    let label = if state.custom_name.is_empty() { "NeoFoot" } else { &state.custom_name };
                    crest_art::paint(ui, preview, &state.custom_crest, label);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            if controls::compact_button(ui, &t.text("online-custom-club-shuffle", None), Kind::Secondary, true).clicked() {
                                state.custom_seed = state.custom_seed.wrapping_add(17);
                                state.custom_crest = crest_art::shuffled(&state.custom_crest, state.custom_seed);
                                if !state.custom_short.is_empty() {
                                    state.custom_crest.text = state.custom_short.clone();
                                }
                            }
                            if controls::compact_button(ui, "Paleta", Kind::Secondary, true).clicked() {
                                state.custom_palette = (state.custom_palette + 1) % crest_art::PALETTES.len();
                                let pal = crest_art::PALETTES[state.custom_palette];
                                state.custom_crest.colours = [pal[0].into(), pal[1].into(), pal[2].into()];
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Formato:");
                            let mut sh = state.custom_crest.shape as i32;
                            if ui.add(egui::DragValue::new(&mut sh).range(0..=(crest_art::SHAPES as i32 - 1))).changed() {
                                state.custom_crest.shape = sh as u8;
                            }
                            ui.label("Padrão:");
                            let mut pat = state.custom_crest.pattern as i32;
                            if ui.add(egui::DragValue::new(&mut pat).range(0..=(crest_art::PATTERNS as i32 - 1))).changed() {
                                state.custom_crest.pattern = pat as u8;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Emblema:");
                            let mut em = state.custom_crest.emblem as i32;
                            if ui.add(egui::DragValue::new(&mut em).range(0..=(crest_art::EMBLEMS as i32 - 1))).changed() {
                                state.custom_crest.emblem = em as u8;
                            }
                            ui.label("Estrelas:");
                            let mut st = state.custom_crest.stars as i32;
                            if ui.add(egui::DragValue::new(&mut st).range(0..=5)).changed() {
                                state.custom_crest.stars = st as u8;
                            }
                        });
                    });
                });
            });
        } else {
            draw_list(ui, state);
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let custom_ok = !create_mode || !state.custom_name.trim().is_empty();
            let ready = state.picked.is_some() && !state.coach_name.trim().is_empty() && custom_ok;
            if controls::button(ui, &t.text("online-take-club", None), Kind::Primary, ready).clicked()
                && let Some(c) = state.picked
            {
                let spec = create_mode.then(|| CustomClubSpec {
                    name: state.custom_name.trim().to_owned(),
                    short_name: state.custom_short.trim().to_owned(),
                    stadium_name: state.custom_stadium.trim().to_owned(),
                    colour1: state.custom_crest.colours[0].clone(),
                    colour2: state.custom_crest.colours[1].clone(),
                    crest: state.custom_crest.clone(),
                });
                take = Some((Some(c), state.coach_name.trim().to_owned(), world.club(c).country, spec));
            }
            ui.label(RichText::new(t.text("online-pick-club-spectator", None)).font(theme::regular(11.0)).color(theme::MUTED));
        });
    });

    if let (Some((club, name, country, spec)), Some(online)) = (take, s.online.as_mut()) {
        online.take_club(club, &name, country, spec);
    }
    if !open {
        s.room_state.dismissed = true;
    }
}

/// Incoming transfer offer modal with countdown and Counter-Offer support.
fn offers(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    let Some(offer) = s.online.as_ref().and_then(|o| o.offers.first().cloned()) else { return };
    let world = &s.career.world;
    let Some(player) = world.players.get(offer.player.index()) else { return };
    if s.room_state.counter_fee_text.is_empty() {
        s.room_state.counter_fee_text = ((offer.fee as f64 * 1.15) as i64).to_string();
    }
    let text = t.text(
        "online-offer-body",
        Some(&args([
            ("name", offer.from_name.clone()),
            ("club", world.club(offer.buyer).name.clone()),
            ("player", player.name.clone()),
            ("fee", crate::format::money(t, offer.fee as i64).trim().to_owned()),
        ])),
    );
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
    let mut open = true;
    let mut answer = None;
    let mut counter: Option<i32> = None;

    motion::dialog(ctx, "online-offer", &mut open, vec2(460.0, 210.0), frame, |ui, _| {
        ui.horizontal(|ui| {
            widgets::crest(ui, files, world, offer.buyer, 28.0);
            ui.label(RichText::new(t.text("online-offer-title", None)).font(theme::bold(17.0)));
            if let Some(exp) = offer.expires_at_unix {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    small_badge(ui, &t.text("online-offer-expires", Some(&args([("time", format_countdown(exp))]))), theme::WARN);
                });
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new(text).font(theme::regular(13.0)));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Contra-proposta:").font(theme::regular(12.0)).color(theme::MUTED));
            ui.add(egui::TextEdit::singleline(&mut s.room_state.counter_fee_text).desired_width(130.0));
            if controls::compact_button(ui, &t.text("online-offer-counter", None), Kind::Secondary, true).clicked()
                && let Ok(val) = s.room_state.counter_fee_text.trim().parse::<i32>()
                && val > 0
            {
                counter = Some(val);
            }
        });
        ui.add_space(10.0);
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
    if let Some(new_fee) = counter {
        s.room_state.counter_fee_text.clear();
        let w = &s.career.world;
        if let Some(online) = s.online.as_mut() {
            online.send_counter_offer(w, 0, new_fee);
        }
    } else if let (Some(accepted), Some(online)) = (answer, s.online.as_mut()) {
        s.room_state.counter_fee_text.clear();
        online.answer_offer(&mut s.career, 0, accepted);
    }
}

/// Incoming counter-offers for players this coach tried to buy.
fn counter_offers(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, _files: &GameFiles) {
    let Some((offer, new_fee)) = s.online.as_ref().and_then(|o| o.counter_offers.first().cloned()) else { return };
    let world = &s.career.world;
    let player_name = world.players.get(offer.player.index()).map(|p| p.name.clone()).unwrap_or_default();
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, GOLD)).corner_radius(12);
    let mut open = true;
    let mut accept = None;
    motion::dialog(ctx, "online-counter-offer", &mut open, vec2(430.0, 160.0), frame, |ui, _| {
        ui.label(RichText::new(t.text("online-offer-counter", None)).font(theme::bold(17.0)).color(GOLD));
        ui.add_space(6.0);
        ui.label(format!("O clube vendedor pediu {} por {player_name}. Aceitar e reenviar proposta?", crate::format::money(t, new_fee as i64).trim()));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if controls::button(ui, &t.text("online-offer-accept", None), Kind::Primary, true).clicked() {
                accept = Some(true);
            }
            if controls::button(ui, &t.text("online-offer-decline", None), Kind::Secondary, true).clicked() {
                accept = Some(false);
            }
        });
    });
    if !open {
        accept = Some(false);
    }
    if let Some(yes) = accept {
        if let Some(online) = s.online.as_mut() {
            online.counter_offers.remove(0);
            if yes {
                online.send_offer(&s.career.world, offer.player, offer.buyer, new_fee);
            }
        }
    }
}

/// Final Podium celebration screen (`Phase::Finished { podium }`).
fn podium_modal(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, podium: &RoomPodium) {
    let modern = layout::current() == Layout::Modern;
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.5, GOLD)).corner_radius(14);
    let mut open = true;
    motion::dialog(ctx, "online-podium-dialog", &mut open, vec2(740.0, 540.0), frame, |ui, close| {
        ui.horizontal(|ui| {
            if modern {
                let (r, _) = ui.allocate_exact_size(vec2(38.0, 38.0), egui::Sense::hover());
                widgets::paint_club_picture(ui, r, ClubPicture::Prizes, true);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(t.text("online-podium-title", None)).font(theme::bold(20.0)).color(GOLD));
                ui.label(RichText::new(format!("{} · Temporada {} ({})", podium.league_name, podium.season, podium.year)).font(theme::regular(12.5)).color(theme::MUTED));
            });
        });
        ui.add_space(12.0);
        ui.columns(2, |cols| {
            egui::Frame::new().fill(theme::CARD).stroke(Stroke::new(1.2, GOLD)).corner_radius(10).inner_margin(12).show(&mut cols[0], |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t.text("online-podium-champion", None).to_uppercase()).font(theme::bold(11.0)).color(GOLD));
                ui.label(RichText::new(&podium.champion_club).font(theme::bold(18.0)).color(Color32::WHITE));
                if let Some(coach) = &podium.champion_coach {
                    ui.label(RichText::new(format!("Técnico: {coach}")).font(theme::regular(12.0)).color(GREEN));
                }
            });
            egui::Frame::new().fill(theme::CARD).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(10).inner_margin(12).show(&mut cols[1], |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t.text("online-podium-runner-up", None).to_uppercase()).font(theme::bold(11.0)).color(theme::MUTED));
                ui.label(RichText::new(&podium.runner_up_club).font(theme::bold(18.0)).color(theme::TEXT));
            });
        });
        ui.add_space(8.0);
        ui.columns(3, |cols| {
            if let Some((scorer, club, goals)) = &podium.top_scorer {
                stat_tile(&mut cols[0], &t.text("online-podium-top-scorer", None), scorer, &format!("{club} · {goals} gols"));
            }
            if let Some((club, gf)) = &podium.best_attack {
                stat_tile(&mut cols[1], &t.text("online-podium-best-attack", None), club, &format!("{gf} gols pró"));
            }
            if let Some((club, ga)) = &podium.best_defense {
                stat_tile(&mut cols[2], &t.text("online-podium-best-defense", None), club, &format!("{ga} gols sofridos"));
            }
        });
        ui.add_space(10.0);
        ui.label(RichText::new("Classificação dos técnicos da sala").font(theme::bold(13.0)).color(theme::ACCENT));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("podium-coaches-table").max_height(210.0).show(ui, |ui| {
            for row in &podium.rankings {
                egui::Frame::new().fill(theme::CARD).corner_radius(6).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let col = if row.is_champion { GOLD } else { theme::TEXT };
                        ui.label(RichText::new(format!("#{}", row.position)).font(theme::bold(13.0)).color(col));
                        ui.label(RichText::new(format!("{} ({})", row.member_name, row.club_name)).font(theme::bold(12.5)).color(col));
                        ui.label(
                            RichText::new(t.text("online-podium-expected", Some(&args([("pos", row.expected_position.to_string())]))))
                                .font(theme::regular(11.0))
                                .color(theme::MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if row.official_score > 0 {
                                small_badge(ui, &format!("+{} pts oficiais", row.official_score), GOLD);
                            }
                            ui.label(RichText::new(format!("{} pts · {}V {}E {}D", row.points, row.wins, row.draws, row.losses)).font(theme::regular(11.5)).color(theme::MUTED));
                        });
                    });
                });
                ui.add_space(4.0);
            }
        });
        ui.add_space(8.0);
        if controls::button(ui, "Fechar pódio", Kind::Secondary, true).clicked() {
            *close = false;
        }
    });
    if !open {
        s.room_state.podium_dismissed = true;
    }
}

fn stat_tile(ui: &mut egui::Ui, label: &str, value: &str, detail: &str) {
    egui::Frame::new().fill(theme::CARD).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(8).inner_margin(8).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(label.to_uppercase()).font(theme::bold(10.0)).color(theme::MUTED));
        ui.label(RichText::new(value).font(theme::bold(13.0)).color(theme::TEXT));
        ui.label(RichText::new(detail).font(theme::regular(11.0)).color(GREEN));
    });
}

fn small_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new().fill(color.gamma_multiply(0.16)).corner_radius(4).inner_margin(egui::Margin::symmetric(6, 2)).show(ui, |ui| {
        ui.label(RichText::new(text).font(theme::bold(10.5)).color(color));
    });
}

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
            online.take_club(Some(c), &online.identity.name.clone(), world.club(c).country, None);
        }
    }
    if !done[1]
        && let Ok(text) = std::env::var("BF_ONLINE_CHAT")
    {
        done[1] = true;
        online.chat_input = text;
        online.send_chat();
    }
    if !done[3]
        && std::env::var_os("BF_ONLINE_LINEUP").is_some()
        && let Some(club) = s.career.human_club()
        && let Some(m) = crate::view::next_match(&s.career.world, club)
    {
        done[3] = true;
        let lineup = neofoot_simulation::human::lineup::LineupScreen::open(&mut s.career.world, club, m);
        if lineup.confirm(&mut s.career.world).is_ok() {
            online.set_ready(true);
        }
        return;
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
