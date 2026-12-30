//! Not in the original: the app's updates on screen (`crate::updater`). A card on the opening
//! screen and a pill on the career's toolbar say when a new version is there, downloading or
//! installed; the window lists every release with its notes, to update by hand, go back to an older
//! one, or turn the automatic updates on and off, and beside it the history of the changes.

use neofoot_i18n::{Translator, args};
use eframe::egui::{self, Align2, Color32, Rect, Stroke, pos2, vec2};

use crate::game_files::GameFiles;
use crate::screens::changes::ChangesState;
use crate::screens::form::{Question, Reply};
use crate::screens::{controls, menu, modkit, widgets};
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

const LIST_WIDTH: f32 = 210.0;
const ROW_HEIGHT: f32 = 53.0;
const STATUS_HEIGHT: f32 = 64.0;
const FOOTER_HEIGHT: f32 = 56.0;

/// The window "Atualizações": the releases, and the history of the changes.
#[derive(Default)]
pub struct Updates {
    pub open: bool,
    /// The tab on screen is the history.
    history: bool,
    /// The release whose notes are on screen; the running one until the player picks another.
    selected: Option<Version>,
    /// The older version asked for, waiting for the answer.
    going_back: Option<(Version, Question)>,
    changes: ChangesState,
}

impl Updates {
    /// True when the player asked to restart.
    pub fn window(&mut self, ctx: &egui::Context, t: &Translator, files: &GameFiles) -> bool {
        let mut restart = false;
        let mut open = self.open;
        motion::dialog(ctx, "updates", &mut open, motion::DialogSize::Medium, egui::Frame::new().fill(theme::PANEL), |ui, open| {
            if widgets::dialog_title(ui, files, Some(glyphs::DOWNLOAD), &t.text("updates-title", None)) {
                *open = false;
            }
            ui.add_space(2.0);
            if let Some(tab) = controls::tabs(ui, &[t.text("updates-tab-versions", None), t.text("changes-title", None)], usize::from(self.history)) {
                self.history = tab == 1;
                self.changes.forget_pictures(ui.ctx());
            }
            ui.add_space(6.0);
            if self.history {
                self.changes.show(ui, t);
            } else {
                restart = self.versions(ui, t);
            }
        });
        if self.open && !open {
            self.changes.forget_pictures(ctx);
        }
        self.open = open;
        if let Some((version, question)) = self.going_back.take() {
            let mut question = Some(question);
            match modkit::question_overlay(ctx, t, "updates", &mut question) {
                Some(Reply::Yes) => updater::install(version),
                Some(_) => {}
                None => self.going_back = question.map(|q| (version, q)),
            }
        }
        restart
    }

    fn versions(&mut self, ui: &mut egui::Ui, t: &Translator) -> bool {
        let snap = updater::snapshot();
        let restart = status(ui, t, &snap);
        ui.add_space(6.0);
        let (area, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let current = Version::current();
        let find = |v: Version| snap.releases.iter().position(|r| r.version == v);
        let Some(selected) = self.selected.and_then(find).or_else(|| find(current)).or(if snap.releases.is_empty() { None } else { Some(0) }) else {
            ui.painter().text(area.min + vec2(2.0, 14.0), Align2::LEFT_CENTER, t.text("updates-no-releases", None), theme::regular(13.0), theme::MUTED);
            return restart;
        };
        let (list, notes) = area.split_left_right_at_x(area.left() + LIST_WIDTH);
        if let Some(row) = release_list(&mut ui.new_child(egui::UiBuilder::new().max_rect(list)), t, &snap.releases, selected) {
            self.selected = Some(snap.releases[row].version);
        }
        let release = &snap.releases[selected];
        let card = notes.with_min_x(notes.left() + 14.0);
        ui.painter().rect(card, 8.0, theme::CARD, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
        let (text, footer) = card.split_top_bottom_at_y(card.bottom() - FOOTER_HEIGHT);
        ui.painter().hline(footer.x_range(), footer.top(), Stroke::new(1.0, theme::BORDER));
        paint_notes(&mut ui.new_child(egui::UiBuilder::new().max_rect(text.shrink2(vec2(18.0, 14.0)))), t, release);
        let footer = egui::UiBuilder::new().max_rect(footer.shrink2(vec2(18.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center));
        let ui = &mut ui.new_child(footer);
        if ui.link(t.text("updates-button-page", None)).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(&release.page));
        }
        if release.version != current {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let newer = release.version > current;
                let enabled = snap.blocked.is_none() && !matches!(snap.phase, Phase::Downloading { .. });
                let (key, kind) = if newer { ("updates-button-install", controls::Kind::Primary) } else { ("updates-button-go-back", controls::Kind::Secondary) };
                if controls::button(ui, &t.text(key, None), kind, enabled).clicked() && enabled {
                    if newer {
                        updater::install(release.version);
                    } else {
                        let title = t.text("updates-back-title", Some(&args([("version", version_arg(release.version))])));
                        let text = t.text("updates-back-question", Some(&args([("current", version_arg(current))])));
                        self.going_back = Some((release.version, modkit::confirm(title, text)));
                    }
                }
            });
        }
        restart
    }
}

/// The version running, what the updater is doing, and the automatic updates. True when the
/// player asked to restart.
fn status(ui: &mut egui::Ui, t: &Translator, snap: &updater::Snapshot) -> bool {
    let mut restart = false;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), STATUS_HEIGHT), egui::Sense::hover());
    ui.painter().rect(rect, 8.0, theme::CARD, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    let named = |key: &str, v: Version| t.text(key, Some(&args([("version", version_arg(v))])));
    let (glyph, color, text) = match &snap.phase {
        Phase::Failed(e) => (glyphs::ALERT, theme::WARN, t.text("updates-status-failed", Some(&args([("reason", e.clone())])))),
        Phase::Downloading { version, .. } => (glyphs::DOWNLOAD, theme::ACCENT, named("updates-downloading", *version)),
        Phase::Installed(v) => (glyphs::DONE, theme::GOOD, named("updates-installed", *v)),
        Phase::Checking => (glyphs::DOWNLOAD, theme::ACCENT, t.text("updates-status-checking", None)),
        _ if snap.blocked.is_some() => {
            let key = match snap.blocked {
                Some(Blocked::Development) => "updates-blocked-development",
                Some(Blocked::ReadOnly) => "updates-blocked-read-only",
                _ => "updates-blocked-platform",
            };
            (glyphs::ALERT, theme::WARN, t.text(key, None))
        }
        Phase::Available(v) => (glyphs::DOWNLOAD, theme::ACCENT, named("updates-available", *v)),
        _ => (glyphs::DONE, theme::GOOD, t.text("updates-status-up-to-date", None)),
    };
    let middle = rect.center().y;
    let icon = Rect::from_center_size(pos2(rect.left() + 29.0, middle), vec2(30.0, 30.0));
    ui.painter().circle_filled(icon.center(), 15.0, color.gamma_multiply(0.22));
    widgets::paint_icon(ui.painter(), icon.shrink(7.0), glyph, color);

    // from the right: the buttons, and the text takes the rest
    let right = egui::UiBuilder::new().max_rect(rect.shrink2(vec2(14.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center));
    let buttons = &mut ui.new_child(right);
    let busy = matches!(snap.phase, Phase::Checking | Phase::Downloading { .. });
    if matches!(snap.phase, Phase::Installed(_)) {
        restart = controls::button(buttons, &t.text("updates-button-restart", None), controls::Kind::Primary, true).clicked();
    } else if controls::button(buttons, &t.text("updates-button-check", None), controls::Kind::Secondary, !busy).clicked() && !busy {
        updater::check();
    }
    if snap.blocked.is_none() {
        buttons.add_space(12.0);
        let mut on = snap.settings.automatic;
        let label = buttons.add(egui::Label::new(egui::RichText::new(t.text("updates-automatic", None)).font(theme::bold(13.0))).sense(egui::Sense::click()));
        let check = menu::check(buttons, on, true);
        if label.clicked() || check.clicked() {
            on = !on;
            updater::set_automatic(on);
            if on {
                updater::check();
            }
        }
        for part in [label, check] {
            part.on_hover_text(t.text("updates-automatic-detail", None));
        }
    }
    let left = Rect::from_min_max(pos2(icon.right() + 14.0, rect.top()), pos2(buttons.min_rect().left() - 14.0, rect.bottom()));
    let title = t.text("updates-current", Some(&args([("version", version_arg(Version::current()))])));
    ui.painter().text(pos2(left.left(), middle - 10.0), Align2::LEFT_CENTER, title, theme::bold(15.0), theme::TEXT);
    let line = egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(left.left(), middle + 1.0), left.max)).layout(egui::Layout::top_down(egui::Align::Min));
    let line = &mut ui.new_child(line);
    match snap.phase {
        Phase::Downloading { done, total, .. } => progress(line, t, done, total),
        _ => {
            let color = if matches!(glyph, glyphs::ALERT) { theme::WARN } else { theme::MUTED };
            line.add(egui::Label::new(egui::RichText::new(text).font(theme::regular(13.0)).color(color)).truncate());
        }
    }
    restart
}

/// The releases, newest first; the row picked, by a click or the arrows.
fn release_list(ui: &mut egui::Ui, t: &Translator, releases: &[updater::Release], selected: usize) -> Option<usize> {
    let newest = releases.iter().find(|r| !r.prerelease).map(|r| r.version);
    let moved = widgets::arrow_row(ui, releases.len(), Some(selected));
    let mut picked = moved;
    egui::ScrollArea::vertical().id_salt("updates-releases").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for (i, release) in releases.iter().enumerate() {
            let on = i == selected;
            let version = version_arg(release.version);
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &version));
            let fill = if on { theme::SELECTION } else { motion::mix(theme::CARD, theme::HOVER, motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER)) };
            let painter = ui.painter();
            painter.rect_filled(rect, 7.0, fill);
            painter.text(rect.left_top() + vec2(12.0, 18.0), Align2::LEFT_CENTER, version, theme::bold(14.0), theme::TEXT);
            if !release.date.is_empty() {
                painter.text(rect.left_top() + vec2(12.0, 37.0), Align2::LEFT_CENTER, format::iso_date_medium(t, &release.date), theme::regular(12.0), if on { theme::TEXT } else { theme::MUTED });
            }
            let tag = if release.version == Version::current() {
                Some(("updates-tag-current", theme::GOOD))
            } else if Some(release.version) == newest {
                Some(("updates-tag-newest", theme::ACCENT))
            } else if release.prerelease {
                Some(("updates-tag-prerelease", theme::WARN))
            } else {
                None
            };
            if let Some((key, color)) = tag {
                let galley = painter.layout_no_wrap(t.text(key, None), theme::bold(11.0), color);
                let pill = Rect::from_center_size(pos2(rect.right() - 12.0 - galley.size().x / 2.0 - 8.0, rect.top() + 18.0), galley.size() + vec2(16.0, 5.0));
                // over the panel's color, so that it reads on the lit row too
                painter.rect_filled(pill, pill.height() / 2.0, motion::mix(theme::PANEL, color, 0.2));
                painter.galley(pill.min + vec2(8.0, 2.5), galley, color);
            }
            if on && moved.is_some() {
                ui.scroll_to_rect(rect, None);
            }
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                picked = Some(i);
            }
        }
    });
    picked
}

fn paint_notes(ui: &mut egui::Ui, t: &Translator, release: &updater::Release) {
    let notes = Notes::read(&release.notes);
    egui::ScrollArea::vertical().id_salt(("updates-notes", release.version.to_string())).auto_shrink([false, false]).show(ui, |ui| {
        if notes == Notes::default() {
            ui.label(egui::RichText::new(t.text("updates-no-notes", None)).font(theme::regular(13.0)).color(theme::MUTED));
            return;
        }
        if !notes.title.is_empty() {
            ui.add(egui::Label::new(egui::RichText::new(&notes.title).font(theme::bold(16.0))).wrap());
            ui.add_space(8.0);
        }
        ui.spacing_mut().item_spacing.y = 3.0;
        for (i, (topic, text)) in notes.items.iter().enumerate() {
            if i > 0 {
                ui.add_space(8.0);
                let y = ui.cursor().top();
                ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, theme::BORDER.gamma_multiply(0.6)));
                ui.add_space(9.0);
            }
            if !topic.is_empty() {
                ui.add(egui::Label::new(egui::RichText::new(topic).font(theme::bold(13.0))).wrap());
            }
            if !text.is_empty() {
                ui.add(egui::Label::new(egui::RichText::new(text).font(theme::regular(13.0)).color(theme::MUTED)).wrap());
            }
        }
    });
}

/// A release's notes as the window shows them: its title and its items, each with the subject
/// it starts with ("Online: ..."), if any.
#[derive(Debug, Default, PartialEq)]
struct Notes {
    title: String,
    items: Vec<(String, String)>,
}

impl Notes {
    /// The longest beginning of an item taken as its subject.
    const LONGEST_TOPIC: usize = 48;

    fn read(notes: &str) -> Notes {
        let mut lines: Vec<String> = Vec::new();
        let mut title = String::new();
        // a line that is not an item goes on with the one before, until a blank line
        let mut going = false;
        for line in notes.lines() {
            let line = line.trim().replace("**", "").replace('`', "");
            let heading = line.starts_with('#');
            let text = line.trim_start_matches('#').trim();
            // GitHub's own list of pull requests, down to the end
            if text.starts_with("What's Changed") || text.starts_with("Full Changelog") {
                break;
            }
            if text.is_empty() {
                going = false;
            } else if let Some(item) = text.strip_prefix("- ").or_else(|| text.strip_prefix("* ")) {
                lines.push(item.trim().to_owned());
                going = true;
            } else if title.is_empty() && lines.is_empty() {
                title = text.to_owned();
            } else if going && !heading {
                let last = lines.last_mut().expect("an item is going on");
                last.push(' ');
                last.push_str(text);
            } else {
                lines.push(text.to_owned());
                going = !heading;
            }
        }
        let items = lines
            .into_iter()
            .map(|line| match line.split_once(": ") {
                Some((topic, text)) if topic.chars().count() <= Self::LONGEST_TOPIC => (topic.to_owned(), capitalized(text)),
                _ => (String::new(), line),
            })
            .collect();
        Notes { title: capitalized(without_version(&title)), items }
    }
}

/// "v0.3.0: new screens" and "feat: new screens (v0.3.0)" without the version, already on screen.
fn without_version(title: &str) -> &str {
    let mut title = title;
    if let Some((before, after)) = title.split_once(": ") {
        if Version::parse(before).is_some() || ["feat", "fix", "chore"].contains(&before) {
            title = after;
        }
    }
    match title.rsplit_once(" (") {
        Some((before, version)) if version.strip_suffix(')').and_then(Version::parse).is_some() => before,
        _ => title,
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.trim().chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(topic: &str, text: &str) -> (String, String) {
        (topic.to_owned(), text.to_owned())
    }

    #[test]
    fn the_notes_are_read_by_subject() {
        let notes = Notes::read("v1.2.3: new screens\n\n- **Squad**: a new column,\n  with icons.\n- One more thing.\n\n**Full Changelog**: https://example.com/v1.2.2...v1.2.3");
        assert_eq!(notes, Notes { title: "New screens".into(), items: vec![item("Squad", "A new column, with icons."), item("", "One more thing.")] });
    }

    #[test]
    fn the_list_of_pull_requests_is_left_out() {
        assert_eq!(Notes::read("## What's Changed\n* A change by @someone in https://example.com/1\n\n**Full Changelog**: https://example.com"), Notes::default());
        assert_eq!(Notes::read(""), Notes::default());
    }

    #[test]
    fn the_title_loses_the_version() {
        assert_eq!(without_version("feat: updates and saves (v0.2.34)"), "updates and saves");
        assert_eq!(without_version("Goals (and more)"), "Goals (and more)");
    }
}
