//! Not in the original: the app's updates on screen (`crate::updater`). A card on the opening
//! screen and a pill on the career's toolbar say when a new version is there, downloading or
//! installed; the window lists every release, to update by hand, go back to an older one, or
//! turn the automatic updates on and off.

use brasfoot_i18n::{Translator, args};
use eframe::egui::{self, Color32, Stroke, vec2};

use crate::screens::{controls, menu, widgets};
use crate::updater::{self, Blocked, Phase, Version};
use crate::{format, glyphs, motion, theme};

/// What the player asked for on an updates screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    pub open_window: bool,
    /// Close and start again, on the version just installed.
    pub restart: bool,
}

fn version_arg(v: Version) -> String {
    v.to_string()
}

/// The card on top of the opening screen, when there is news: a newer version, its download,
/// its install, or why it failed.
pub fn banner(ui: &mut egui::Ui, t: &Translator) -> Asked {
    let mut asked = Asked::default();
    let snap = updater::snapshot();
    let current = version_arg(Version::current());
    let (glyph, color, title, detail) = match &snap.phase {
        Phase::Available(v) => (glyphs::DOWNLOAD, theme::ACCENT, t.text("updates-available", Some(&args([("version", version_arg(*v))]))), t.text("updates-available-detail", Some(&args([("current", current)])))),
        Phase::Downloading { version, .. } => (glyphs::DOWNLOAD, theme::ACCENT, t.text("updates-downloading", Some(&args([("version", version_arg(*version))]))), String::new()),
        Phase::Installed(v) => (glyphs::DONE, theme::GOOD, t.text("updates-installed", Some(&args([("version", version_arg(*v))]))), t.text("updates-installed-detail", None)),
        Phase::Failed(e) if snap.settings.automatic => (glyphs::ALERT, theme::WARN, t.text("updates-failed", None), e.clone()),
        _ => return asked,
    };
    egui::Frame::new()
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(30.0, 30.0), egui::Sense::hover());
                widgets::paint_icon(ui.painter(), icon, glyph, color);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(title).font(theme::bold(15.0)).color(theme::TEXT));
                    if !detail.is_empty() {
                        ui.label(egui::RichText::new(detail).font(theme::regular(12.0)).color(theme::MUTED));
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| match &snap.phase {
                Phase::Available(v) => {
                    if snap.blocked.is_none() && controls::button(ui, &t.text("updates-button-update", None), controls::Kind::Primary, true).clicked() {
                        updater::install(*v);
                    }
                    if controls::button(ui, &t.text("updates-button-versions", None), controls::Kind::Secondary, true).clicked() {
                        asked.open_window = true;
                    }
                }
                Phase::Downloading { done, total, .. } => progress(ui, t, *done, *total),
                Phase::Installed(_) => {
                    asked.restart = controls::button(ui, &t.text("updates-button-restart", None), controls::Kind::Primary, true).clicked();
                }
                _ => {
                    if controls::button(ui, &t.text("updates-button-retry", None), controls::Kind::Secondary, true).clicked() {
                        updater::check();
                    }
                    if controls::button(ui, &t.text("updates-button-versions", None), controls::Kind::Secondary, true).clicked() {
                        asked.open_window = true;
                    }
                }
            });
        });
    ui.add_space(14.0);
    asked
}

fn progress(ui: &mut egui::Ui, t: &Translator, done: u64, total: u64) {
    let share = if total > 0 { done as f32 / total as f32 } else { 0.0 };
    let text = t.text("updates-percent", Some(&args([("percent", ((share * 100.0).round() as i32).to_string())])));
    ui.add(egui::ProgressBar::new(share).desired_width(ui.available_width().min(360.0)).fill(theme::ACCENT).text(text));
}

/// The pill on the career's toolbar: shown only while there is news. True when clicked.
pub fn toolbar_pill(ui: &mut egui::Ui, t: &Translator) -> bool {
    let snap = updater::snapshot();
    let (text, color) = match snap.phase {
        Phase::Available(v) => (t.text("updates-pill-available", Some(&args([("version", version_arg(v))]))), theme::ACCENT),
        Phase::Downloading { done, total, .. } => {
            let percent = if total > 0 { done * 100 / total } else { 0 };
            (t.text("updates-pill-downloading", Some(&args([("percent", percent.to_string())]))), theme::ACCENT)
        }
        Phase::Installed(v) => (t.text("updates-pill-installed", Some(&args([("version", version_arg(v))]))), theme::GOOD),
        _ => return false,
    };
    let galley = ui.painter().layout_no_wrap(text, theme::bold(12.0), Color32::WHITE);
    let size = galley.size() + vec2(40.0, 12.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    ui.painter().rect_filled(rect, rect.height() / 2.0, color.gamma_multiply(0.75 + 0.25 * hover));
    widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(egui::pos2(rect.left() + 16.0, rect.center().y), vec2(16.0, 16.0)), glyphs::DOWNLOAD, Color32::WHITE);
    ui.painter().galley(egui::pos2(rect.left() + 30.0, rect.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.on_hover_text(t.text("updates-pill-tip", None)).clicked()
}

/// The window "Atualizações e versões". True when the player asked to restart.
pub fn window(ctx: &egui::Context, t: &Translator, open: &mut bool) -> bool {
    let mut restart = false;
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(16);
    motion::dialog(ctx, "updates", open, vec2(760.0, 620.0), frame, |ui, open| {
        let snap = updater::snapshot();
        ui.horizontal(|ui| {
            let (icon, _) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::hover());
            widgets::paint_icon(ui.painter(), icon, glyphs::DOWNLOAD, theme::ACCENT);
            ui.label(egui::RichText::new(t.text("updates-title", None)).font(theme::bold(20.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::close_button(ui) {
                    *open = false;
                }
            });
        });
        ui.add_space(8.0);
        let current = Version::current();
        ui.label(egui::RichText::new(t.text("updates-current", Some(&args([("version", version_arg(current))])))).font(theme::bold(14.0)));
        let status = match &snap.phase {
            Phase::Idle => String::new(),
            Phase::Checking => t.text("updates-status-checking", None),
            Phase::UpToDate => t.text("updates-status-up-to-date", None),
            Phase::Available(v) => t.text("updates-available", Some(&args([("version", version_arg(*v))]))),
            Phase::Downloading { version, .. } => t.text("updates-downloading", Some(&args([("version", version_arg(*version))]))),
            Phase::Installed(v) => t.text("updates-installed", Some(&args([("version", version_arg(*v))]))),
            Phase::Failed(e) => t.text("updates-status-failed", Some(&args([("reason", e.clone())]))),
        };
        if !status.is_empty() {
            let color = match snap.phase {
                Phase::Failed(_) => theme::WARN,
                Phase::Installed(_) => theme::GOOD,
                _ => theme::MUTED,
            };
            ui.label(egui::RichText::new(status).font(theme::regular(13.0)).color(color));
        }
        if let Phase::Downloading { done, total, .. } = snap.phase {
            ui.add_space(4.0);
            progress(ui, t, done, total);
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let on = snap.settings.automatic;
            let r = menu::check(ui, on, snap.blocked.is_none());
            let label = ui.add(egui::Label::new(egui::RichText::new(t.text("updates-automatic", None)).font(theme::bold(13.0))).sense(egui::Sense::click()));
            if snap.blocked.is_none() && (r.clicked() || label.clicked()) {
                updater::set_automatic(!on);
                if !on {
                    updater::check();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if matches!(snap.phase, Phase::Installed(_)) && controls::button(ui, &t.text("updates-button-restart", None), controls::Kind::Primary, true).clicked() {
                    restart = true;
                }
                let busy = matches!(snap.phase, Phase::Checking | Phase::Downloading { .. });
                if controls::button(ui, &t.text("updates-button-check", None), controls::Kind::Secondary, !busy).clicked() && !busy {
                    updater::check();
                }
            });
        });
        ui.label(egui::RichText::new(t.text("updates-automatic-detail", None)).font(theme::regular(12.0)).color(theme::MUTED));
        if let Some(why) = snap.blocked {
            ui.add_space(6.0);
            let key = match why {
                Blocked::Development => "updates-blocked-development",
                Blocked::ReadOnly => "updates-blocked-read-only",
                Blocked::Platform => "updates-blocked-platform",
            };
            menu::error(ui, &t.text(key, None));
        }
        ui.add_space(8.0);
        ui.label(egui::RichText::new(t.text("updates-rollback-warning", None)).font(theme::regular(12.0)).color(theme::WARN));
        menu::section(ui, &t.text("updates-versions", None));
        if snap.releases.is_empty() {
            ui.label(egui::RichText::new(t.text("updates-no-releases", None)).color(theme::MUTED));
        }
        let newest = snap.releases.iter().find(|r| !r.prerelease).map(|r| r.version);
        let busy = matches!(snap.phase, Phase::Downloading { .. });
        egui::ScrollArea::vertical().id_salt("updates-releases").auto_shrink([false, false]).show(ui, |ui| {
            for release in &snap.releases {
                egui::Frame::new().fill(theme::CARD).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(8).inner_margin(10).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&release.tag).font(theme::bold(14.0)));
                        let tag = |ui: &mut egui::Ui, key: &str, color: Color32| {
                            egui::Frame::new().fill(color.gamma_multiply(0.2)).corner_radius(8).inner_margin(egui::Margin::symmetric(8, 1)).show(ui, |ui| {
                                ui.label(egui::RichText::new(t.text(key, None)).font(theme::bold(11.0)).color(color));
                            });
                        };
                        if release.version == current {
                            tag(ui, "updates-tag-current", theme::GOOD);
                        }
                        if Some(release.version) == newest {
                            tag(ui, "updates-tag-newest", theme::ACCENT);
                        }
                        if release.prerelease {
                            tag(ui, "updates-tag-prerelease", theme::WARN);
                        }
                        if !release.date.is_empty() {
                            ui.label(egui::RichText::new(format::iso_date_medium(t, &release.date)).font(theme::regular(12.0)).color(theme::MUTED));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if release.version != current {
                                let key = if release.version > current { "updates-button-install" } else { "updates-button-go-back" };
                                let enabled = !busy && snap.blocked.is_none();
                                if controls::button(ui, &t.text(key, None), controls::Kind::Secondary, enabled).clicked() && enabled {
                                    updater::install(release.version);
                                }
                            }
                            if ui.link(t.text("updates-button-page", None)).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(&release.page));
                            }
                        });
                    });
                    let notes = summary(&release.notes);
                    if !notes.is_empty() {
                        ui.label(egui::RichText::new(notes).font(theme::regular(12.0)).color(theme::MUTED));
                    }
                });
                ui.add_space(6.0);
            }
        });
    });
    restart
}

/// The first lines of a release's notes, without the markdown marks.
fn summary(notes: &str) -> String {
    notes
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '*', '-', ' ']).trim())
        .filter(|l| !l.is_empty() && !l.starts_with("**Full Changelog**") && !l.starts_with("Full Changelog"))
        .take(4)
        .collect::<Vec<_>>()
        .join("\n")
}
