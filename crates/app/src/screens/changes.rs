//! Not in the original: the tab "Histórico de alterações" of the window of the updates: what changed on the screens, each with its picture before and after.

use neofoot_i18n::{Translator, args};
use eframe::egui::{self, Align2, Color32, Rect, pos2, vec2};

use crate::screens::menu::Picture;
use crate::screens::{controls, modkit, widgets};
use crate::{motion, theme};

/// A change: its texts are the catalog's `change-<id>` and `change-<id>-detail`.
struct Change {
    id: &'static str,
    /// The release it came in; `None` for what no release had yet when it was written.
    version: Option<&'static str>,
    before: Picture,
    after: Picture,
}

macro_rules! change {
    ($id:literal, $version:expr) => {
        Change { id: $id, version: $version, before: change!(@picture $id, "-before.jpg"), after: change!(@picture $id, "-after.jpg") }
    };
    (@picture $id:literal, $side:literal) => {
        (concat!("bytes://changes/", $id, $side), include_bytes!(concat!("../../assets/changes/", $id, $side)))
    };
}

/// The newest first, the changes of a release together.
const CHANGES: &[Change] = &[
    change!("stadium-ranking", Some("0.3.1")),
    change!("stadium-pictures", Some("0.3.1")),
    change!("teams-stadium", Some("0.3.1")),
    change!("teams-status", Some("0.3.1")),
    change!("last-search", Some("0.3.1")),
    change!("database-notice", Some("0.3.1")),
    change!("credits", Some("0.3.1")),
    change!("trait-icons", Some("0.3.1")),
    change!("table-traits", Some("0.3.1")),
    change!("purchase-offer", Some("0.3.1")),
    change!("substitutions", Some("0.3.1")),
    change!("match-end", Some("0.3.1")),
    change!("window-sizes", Some("0.3.1")),
    change!("skipped-scores", Some("0.3.1")),
    change!("lineup", Some("0.3.0")),
    change!("stadium", Some("0.3.0")),
    change!("search", Some("0.3.0")),
    change!("menu-icons", Some("0.3.0")),
    change!("crests", Some("0.3.0")),
    change!("pitch-score", Some("0.3.0")),
];

const LIST_WIDTH: f32 = 230.0;
const ROW_HEIGHT: f32 = 32.0;
const GROUP_HEIGHT: f32 = 34.0;

#[derive(Default)]
pub struct ChangesState {
    selected: usize,
    /// The picture of before is the one on screen.
    before: bool,
}

/// The changes by release: where each one's start and how many they are.
fn groups() -> impl Iterator<Item = (Option<&'static str>, std::ops::Range<usize>)> {
    let mut start = 0;
    CHANGES.chunk_by(|a, b| a.version == b.version).map(move |group| {
        let range = start..start + group.len();
        start = range.end;
        (group[0].version, range)
    })
}

impl ChangesState {
    fn select(&mut self, ctx: &egui::Context, row: usize) {
        if row != self.selected {
            self.forget_pictures(ctx);
            self.selected = row;
            self.before = false;
        }
    }

    /// Only the pictures of the change on screen stay in memory.
    pub fn forget_pictures(&self, ctx: &egui::Context) {
        let change = &CHANGES[self.selected];
        ctx.forget_image(change.before.0);
        ctx.forget_image(change.after.0);
    }

    pub fn show(&mut self, ui: &mut egui::Ui, t: &Translator) {
        let (area, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let (list, change) = area.split_left_right_at_x(area.left() + LIST_WIDTH);
        self.list(&mut ui.new_child(egui::UiBuilder::new().max_rect(list)), t);
        self.change(&mut ui.new_child(egui::UiBuilder::new().max_rect(change.with_min_x(change.left() + 14.0))), t);
    }

    /// The releases, the one of the change on screen open with its changes.
    fn list(&mut self, ui: &mut egui::Ui, t: &Translator) {
        let moved = widgets::arrow_row(ui, CHANGES.len(), Some(self.selected));
        if let Some(row) = moved {
            self.select(ui.ctx(), row);
        }
        let selected = self.selected;
        let mut picked = None;
        egui::ScrollArea::vertical().id_salt("changes-list").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (version, rows) in groups() {
                let title = match version {
                    Some(version) => t.text("changes-version", Some(&args([("version", version.to_owned())]))),
                    None => t.text("changes-latest", None),
                };
                let open = rows.contains(&selected);
                if group_row(ui, &title, rows.len(), open).clicked() && !open {
                    picked = Some(rows.start);
                }
                if !open {
                    continue;
                }
                for i in rows {
                    let on = i == selected;
                    let title = t.text(&format!("change-{}", CHANGES[i].id), None);
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), egui::Sense::click());
                    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &title));
                    let rect = rect.with_min_x(rect.left() + 12.0);
                    let fill = if on { theme::SELECTION } else { motion::mix(theme::CARD, theme::HOVER, motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER)) };
                    ui.painter().rect_filled(rect, 7.0, fill);
                    let font = if on { theme::bold(13.0) } else { theme::regular(13.0) };
                    ui.painter().text(pos2(rect.left() + 12.0, rect.center().y), Align2::LEFT_CENTER, title, font, theme::TEXT);
                    if on && moved.is_some() {
                        ui.scroll_to_rect(rect, None);
                    }
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = Some(i);
                    }
                }
                ui.add_space(4.0);
            }
        });
        if let Some(row) = picked {
            self.select(ui.ctx(), row);
        }
    }

    fn change(&mut self, ui: &mut egui::Ui, t: &Translator) {
        let change = &CHANGES[self.selected];
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(t.text(&format!("change-{}", change.id), None)).font(theme::bold(16.0)));
            let sides = [t.text("changes-before", None), t.text("changes-after", None)];
            ui.add_space((ui.available_width() - controls::segmented_width(ui, &sides)).max(0.0));
            if let Some(side) = controls::segmented(ui, &sides, usize::from(!self.before)) {
                self.before = side == 0;
            }
        });
        ui.add(egui::Label::new(egui::RichText::new(t.text(&format!("change-{}-detail", change.id), None)).font(theme::regular(13.0)).color(theme::MUTED)).truncate());
        ui.add_space(6.0);
        let buttons = 30.0 + 12.0;
        let (frame, _) = ui.allocate_exact_size(ui.available_size() - vec2(0.0, buttons + ui.spacing().item_spacing.y), egui::Sense::hover());
        ui.painter().rect(frame, 8.0, theme::CARD, egui::Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
        paint_picture(ui, if self.before { change.before } else { change.after }, frame.shrink(8.0));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let (first, last) = (self.selected == 0, self.selected + 1 == CHANGES.len());
            if controls::button(ui, &t.text("changes-previous", None), controls::Kind::Secondary, !first).clicked() && !first {
                self.select(ui.ctx(), self.selected - 1);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if controls::button(ui, &t.text("changes-next", None), controls::Kind::Secondary, !last).clicked() && !last {
                    self.select(ui.ctx(), self.selected + 1);
                }
            });
        });
    }
}

/// A release in the list, with how many changes it has.
fn group_row(ui: &mut egui::Ui, title: &str, changes: usize, open: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), GROUP_HEIGHT), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, title));
    let painter = ui.painter();
    if response.hovered() && !open {
        painter.rect_filled(rect, 7.0, theme::HOVER);
    }
    painter.rect_stroke(rect, 7.0, egui::Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    let at = pos2(rect.left() + 15.0, rect.center().y);
    let arrow = if open { [vec2(-4.5, -3.5), vec2(4.5, -3.5), vec2(0.0, 4.5)] } else { [vec2(-3.5, -4.5), vec2(4.5, 0.0), vec2(-3.5, 4.5)] };
    painter.add(egui::Shape::convex_polygon(arrow.map(|p| at + p).to_vec(), modkit::GOLD, egui::Stroke::NONE));
    painter.text(pos2(rect.left() + 27.0, rect.center().y), Align2::LEFT_CENTER, title, theme::bold(13.0), modkit::GOLD);
    painter.text(pos2(rect.right() - 11.0, rect.center().y), Align2::RIGHT_CENTER, changes, theme::regular(12.0), theme::MUTED);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The picture whole and centered in `area`, never above its own size.
fn paint_picture(ui: &egui::Ui, (uri, bytes): Picture, area: Rect) {
    let Ok(poll) = egui::Image::from_bytes(uri, bytes).load_for_size(ui.ctx(), area.size()) else { return };
    let (Some(texture), Some(size)) = (poll.texture_id(), poll.size()) else { return };
    let scale = (area.width() / size.x).min(area.height() / size.y).min(1.0);
    ui.painter().image(texture, Rect::from_center_size(area.center(), size * scale), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_change_has_its_texts_and_pictures() {
        let keys = neofoot_i18n::keys(neofoot_i18n::DEFAULT_LOCALE);
        for change in CHANGES {
            assert!(keys.contains_key(format!("change-{}", change.id).as_str()), "{}", change.id);
            assert!(keys.contains_key(format!("change-{}-detail", change.id).as_str()), "{}", change.id);
            for (uri, bytes) in [change.before, change.after] {
                assert!(bytes.starts_with(&[0xff, 0xd8]), "{uri} is a jpeg");
            }
        }
    }

    #[test]
    fn the_changes_of_a_release_are_together() {
        let mut seen: Vec<Option<&str>> = CHANGES.iter().map(|c| c.version).collect();
        seen.dedup();
        for (i, version) in seen.iter().enumerate() {
            assert!(!seen[..i].contains(version), "{version:?} is listed twice");
        }
    }
}
