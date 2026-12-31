//! Not in the original: the store's window, and the wardrobe where a line-up's third kit is
//! picked from the ones bought (`crate::store`). Only with the `store` feature.
//!
//! The payment is only a rehearsal: no code is charged and no provider is asked anything, the
//! button that confirms it hands the goods over.

use std::collections::BTreeSet;

use eframe::egui::{self, Align2, Color32, Rect, Stroke, StrokeKind, pos2, vec2};
use neofoot_i18n::{Translator, args};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::controls::{self, Kind as Button};
use crate::screens::pitch::{Kits, kit_texture};
use crate::screens::{crest_volume, form, menu, widgets};
use crate::store::{self, Bundle, Catalog, Good, Kind};
use crate::{format, glyphs, motion, theme};

const GAP: f32 = 14.0;
const COLUMNS: usize = 4;
const CARD_HEIGHT: f32 = 218.0;
const ART_HEIGHT: f32 = 122.0;
const BANNER_HEIGHT: f32 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Front,
    Kits,
    Crests,
    Bundles,
    Mine,
}

const PAGES: [(Page, &str); 5] =
    [(Page::Front, "store-tab-front"), (Page::Kits, "store-tab-kits"), (Page::Crests, "store-tab-crests"), (Page::Bundles, "store-tab-bundles"), (Page::Mine, "store-tab-mine")];

/// What is about to be paid.
struct Cart {
    name: String,
    goods: Vec<String>,
    cents: u32,
}

pub struct StoreState {
    page: Page,
    /// The crests or the kits of a club being picked, over the page.
    group: Option<(Kind, String)>,
    picked: BTreeSet<String>,
    search: String,
    cart: Option<Cart>,
}

impl StoreState {
    pub fn new() -> Self {
        StoreState { page: Page::Front, group: None, picked: BTreeSet::new(), search: String::new(), cart: None }
    }

    fn open_group(&mut self, kind: Kind, club: &str) {
        self.group = Some((kind, club.to_owned()));
        self.picked.clear();
    }
}

impl Default for StoreState {
    fn default() -> Self {
        Self::new()
    }
}

fn now() -> i64 {
    web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn price(t: &Translator, cents: u32) -> String {
    t.text("store-price", Some(&args([("amount", format!("{},{:02}", cents / 100, cents % 100))])))
}

fn group_name(t: &Translator, catalog: &Catalog, kind: Kind, club: &str) -> String {
    let key = match kind {
        Kind::Crest => "store-group-crests",
        Kind::Kit => "store-group-kits",
    };
    t.text(key, Some(&args([("club", catalog.club_name(club))])))
}

fn count(t: &Translator, kind: Kind, n: usize) -> String {
    let key = match kind {
        Kind::Crest => "store-count-crests",
        Kind::Kit => "store-count-kits",
    };
    t.text(key, Some(&args([("count", n)])))
}

fn owned(id: &str) -> bool {
    store::with(|s| s.bought(id).is_some())
}

/// A good's picture in the middle of `rect`, as large as fits.
fn paint_good(ui: &egui::Ui, id: &str, rect: Rect) {
    if let Some(uri) = store::with(|s| s.picture(ui.ctx(), id, false)) {
        paint_picture(ui, &uri, rect);
    }
}

fn paint_picture(ui: &egui::Ui, uri: &str, rect: Rect) {
    let side = rect.width().min(rect.height());
    if let Some(image) = crest_volume::scaled_down(ui.ctx(), uri, side) {
        image.paint_at(ui, Rect::from_center_size(rect.center(), vec2(side, side)));
    }
}

/// Pictures side by side in the middle of `rect`.
fn paint_row<'a>(ui: &egui::Ui, goods: impl Iterator<Item = &'a Good>, rect: Rect, side: f32) {
    // a kit's picture has room at its sides
    let goods: Vec<(&str, f32)> = goods.map(|g| (g.id.as_str(), if g.kind == Kind::Kit { side * 0.76 } else { side * 0.62 })).collect();
    let mut x = rect.center().x - goods.iter().map(|(_, w)| w).sum::<f32>() / 2.0;
    for (id, width) in goods {
        let kit = width > side * 0.7;
        let side = if kit { side } else { side * 0.56 };
        paint_good(ui, id, Rect::from_center_size(pos2(x + width / 2.0, rect.center().y), vec2(side, side)));
        x += width;
    }
}

pub fn window(s: &mut CareerScreen, state: &mut StoreState, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    // Esc closes the payment alone
    if state.cart.is_some() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        state.cart = None;
    }
    let catalog = store::with(|s| s.catalog());
    motion::dialog(ctx, "store", open, motion::DialogSize::Large, form::frame(), |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::STORE), &t.text("store-title", None)) {
            *open = false;
        }
        tabs(ui, state, t);
        ui.add_space(12.0);
        if let Some((kind, club)) = state.group.clone() {
            pick(ui, state, &catalog, t, kind, &club);
            return;
        }
        egui::ScrollArea::vertical().id_salt(("store", state.page as usize)).auto_shrink([false, false]).show(ui, |ui| match state.page {
            Page::Mine => mine(ui, s, &catalog, t, files),
            page => shelf(ui, state, &catalog, t, page),
        });
    });
    if let Some(cart) = &state.cart {
        let mut open = true;
        if payment(ctx, cart, t, files, &mut open) {
            store::with(|s| s.buy(&cart.goods, now()));
            state.picked.clear();
            state.group = None;
            state.page = Page::Mine;
            open = false;
        }
        if !open {
            state.cart = None;
        }
    }
}

fn tabs(ui: &mut egui::Ui, state: &mut StoreState, t: &Translator) {
    let names: Vec<String> = PAGES.iter().map(|(_, key)| t.text(key, None)).collect();
    // while a club's goods are picked, their page stays marked
    let page = match state.group {
        Some((Kind::Crest, _)) => Page::Crests,
        Some((Kind::Kit, _)) => Page::Kits,
        None => state.page,
    };
    let active = PAGES.iter().position(|(p, _)| *p == page).unwrap_or(0);
    ui.horizontal(|ui| {
        if let Some(i) = controls::tabs(ui, &names, active) {
            state.page = PAGES[i].0;
            state.group = None;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if page != Page::Mine && state.group.is_none() {
                ui.add(egui::TextEdit::singleline(&mut state.search).hint_text(t.text("store-search", None)).desired_width(230.0));
            }
        });
    });
}

/// One thing of a page: what is sold together, or a bundle.
enum Item<'a> {
    Group(Kind, &'a str),
    Bundle(&'a Bundle),
}

fn shelf(ui: &mut egui::Ui, state: &mut StoreState, catalog: &Catalog, t: &Translator, page: Page) {
    let groups = catalog.groups();
    let search = deunicode::deunicode(state.search.trim()).to_lowercase();
    let found = |name: &str| search.is_empty() || deunicode::deunicode(name).to_lowercase().contains(&search);
    let mut items: Vec<Item> = Vec::new();
    if matches!(page, Page::Front | Page::Bundles) {
        items.extend(catalog.bundles.iter().filter(|b| found(&b.name)).map(Item::Bundle));
    }
    // the first crests of the catalog are the front page's banner
    let banner = (page == Page::Front && search.is_empty()).then(|| groups.iter().find(|(kind, _)| *kind == Kind::Crest)).flatten();
    for group in &groups {
        let here = match page {
            Page::Front => banner != Some(group),
            Page::Kits => group.0 == Kind::Kit,
            Page::Crests => group.0 == Kind::Crest,
            Page::Bundles | Page::Mine => false,
        };
        if here && found(&group_name(t, catalog, group.0, &group.1)) {
            items.push(Item::Group(group.0, &group.1));
        }
    }
    if let Some((kind, club)) = banner
        && show_banner(ui, catalog, t, *kind, club)
    {
        state.open_group(*kind, club);
    }
    if items.is_empty() && banner.is_none() {
        nothing(ui, &t.text("store-nothing", None));
        return;
    }
    let width = ((ui.available_width() - GAP * (COLUMNS as f32 - 1.0)) / COLUMNS as f32).floor();
    for row in items.chunks(COLUMNS) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for item in row {
                card(ui, state, catalog, t, item, width);
            }
        });
        ui.add_space(GAP);
    }
}

fn nothing(ui: &mut egui::Ui, text: &str) {
    ui.add_space(ui.available_height() * 0.4);
    ui.vertical_centered(|ui| ui.label(egui::RichText::new(text).font(theme::regular(15.0)).color(theme::MUTED)));
}

/// "R$ 1,00", or "R$ 1,00 cada" where there is more than one to pick.
fn group_price<'a>(t: &Translator, goods: impl Iterator<Item = &'a Good>) -> String {
    let cents: Vec<u32> = goods.map(|g| g.cents).collect();
    let lowest = price(t, cents.iter().copied().min().unwrap_or(0));
    if cents.len() < 2 { lowest } else { t.text("store-price-each", Some(&args([("price", lowest)]))) }
}

/// The front page's banner; true when its goods are to be picked.
fn show_banner(ui: &mut egui::Ui, catalog: &Catalog, t: &Translator, kind: Kind, club: &str) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), BANNER_HEIGHT), egui::Sense::hover());
    ui.painter().rect(rect, 12.0, theme::SELECTION.gamma_multiply(0.6), Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.5)), StrokeKind::Inside);
    let goods: Vec<&Good> = catalog.of(kind, club).collect();
    let text = |y: f32, text: String, font, color| ui.painter().text(rect.left_top() + vec2(28.0, y), Align2::LEFT_CENTER, text, font, color);
    text(36.0, group_name(t, catalog, kind, club), theme::bold(25.0), theme::TEXT);
    text(70.0, count(t, kind, goods.len()), theme::regular(13.0), theme::MUTED);
    text(100.0, group_price(t, goods.iter().copied()), theme::bold(20.0), theme::TEXT);
    let shown = goods.len().min(6) as f32;
    let room = Rect::from_min_max(pos2(rect.left() + rect.width() * 0.38, rect.top()), rect.max - vec2(20.0, 0.0));
    let side = (room.width() / shown.max(1.0) - 8.0).min(118.0);
    for (i, good) in goods.iter().take(6).enumerate() {
        let x = room.right() - (side + 8.0) * (shown - i as f32 - 0.5);
        paint_good(ui, &good.id, Rect::from_center_size(pos2(x, room.center().y), vec2(side, side)));
    }
    let button = Rect::from_min_size(rect.left_top() + vec2(28.0, 126.0), vec2(120.0, 34.0));
    let clicked = button_at(ui, button, &t.text("store-button-pick", None));
    ui.add_space(GAP);
    clicked
}

/// A main button over what is already drawn, as wide as `rect`: it takes no room of the page.
fn button_at(ui: &mut egui::Ui, rect: Rect, text: &str) -> bool {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    controls::wide_button(&mut child, text, Button::Primary, true).clicked()
}

fn card(ui: &mut egui::Ui, state: &mut StoreState, catalog: &Catalog, t: &Translator, item: &Item, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, CARD_HEIGHT), egui::Sense::hover());
    ui.painter().rect(rect, 12.0, theme::CARD, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
    let art = Rect::from_min_size(rect.min, vec2(width, ART_HEIGHT)).shrink(1.0);
    ui.painter().rect_filled(art, egui::CornerRadius { nw: 11, ne: 11, sw: 0, se: 0 }, theme::HOVER);
    let (name, detail, cost, goods): (String, String, String, Vec<&Good>) = match item {
        Item::Group(kind, club) => {
            let goods: Vec<&Good> = catalog.of(*kind, club).collect();
            (group_name(t, catalog, *kind, club), count(t, *kind, goods.len()), group_price(t, goods.iter().copied()), goods)
        }
        Item::Bundle(bundle) => {
            let goods: Vec<&Good> = bundle.goods.iter().filter_map(|id| catalog.good(id)).collect();
            let of = |kind| goods.iter().filter(|g| g.kind == kind).count();
            let parts = [Kind::Kit, Kind::Crest].into_iter().filter(|&k| of(k) > 0).map(|k| count(t, k, of(k)));
            (bundle.name.clone(), parts.collect::<Vec<_>>().join(" + "), price(t, bundle.cents), goods)
        }
    };
    match item {
        // the two first kits and a crest tell what a bundle has
        Item::Bundle(_) => {
            let of = |kind, n| goods.iter().copied().filter(move |g| g.kind == kind).take(n);
            paint_row(ui, of(Kind::Kit, 2).chain(of(Kind::Crest, 1)), art, 104.0);
        }
        Item::Group(Kind::Kit, _) => paint_row(ui, goods.iter().copied().take(3), art, 104.0),
        Item::Group(Kind::Crest, _) => paint_row(ui, goods.iter().copied().take(4), art, 104.0),
    }
    let left = rect.left() + 12.0;
    let room = width - 24.0;
    let fitted = widgets::fit_text(ui.painter(), &name, theme::bold(14.5), room);
    ui.painter().text(pos2(left, rect.top() + ART_HEIGHT + 18.0), Align2::LEFT_CENTER, fitted, theme::bold(14.5), theme::TEXT);
    ui.painter().text(pos2(left, rect.top() + ART_HEIGHT + 38.0), Align2::LEFT_CENTER, detail, theme::regular(12.0), theme::MUTED);
    let bottom = rect.bottom() - 26.0;
    let all = !goods.is_empty() && goods.iter().all(|g| owned(&g.id));
    if all {
        ui.painter().text(pos2(left, bottom), Align2::LEFT_CENTER, t.text("store-owned", None), theme::bold(15.0), theme::GOOD);
        return;
    }
    ui.painter().text(pos2(left, bottom), Align2::LEFT_CENTER, cost, theme::bold(15.0), theme::TEXT);
    // a lone good is bought at once, the rest is picked first
    let alone = goods.len() == 1 || matches!(item, Item::Bundle(_));
    let key = if alone { "store-button-buy" } else { "store-button-pick" };
    let button = Rect::from_min_max(pos2(rect.right() - 108.0, bottom - 16.0), pos2(rect.right() - 12.0, bottom + 16.0));
    if !button_at(ui, button, &t.text(key, None)) {
        return;
    }
    match item {
        Item::Group(kind, club) if !alone => state.open_group(*kind, club),
        Item::Group(..) => state.cart = Some(Cart { name, goods: goods.iter().map(|g| g.id.clone()).collect(), cents: goods[0].cents }),
        Item::Bundle(bundle) => state.cart = Some(Cart { name, goods: bundle.goods.clone(), cents: bundle.cents }),
    }
}

/// The goods of a club to pick from, and what was picked on the right.
fn pick(ui: &mut egui::Ui, state: &mut StoreState, catalog: &Catalog, t: &Translator, kind: Kind, club: &str) {
    const SIDE: f32 = 380.0;
    let goods: Vec<&Good> = catalog.of(kind, club).collect();
    let height = ui.available_height();
    let list = ui.available_width() - SIDE - GAP;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.vertical(|ui| {
            ui.set_width(list);
            egui::ScrollArea::vertical().id_salt("store-goods").auto_shrink([false, false]).show(ui, |ui| {
                let size = vec2(((list - 2.0 * GAP) / 3.0).floor(), ((height - GAP) / 2.0).floor());
                ui.spacing_mut().item_spacing.y = GAP;
                for row in goods.chunks(3) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        for good in row {
                            let has = owned(&good.id);
                            let on = state.picked.contains(&good.id);
                            if tile(ui, t, good, size, has, on) && !state.picked.remove(&good.id) {
                                state.picked.insert(good.id.clone());
                            }
                        }
                    });
                }
            });
        });
        egui::Frame::new().fill(theme::CARD).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(18).show(ui, |ui| {
            ui.set_width(SIDE - 38.0);
            ui.set_height(height - 38.0);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(group_name(t, catalog, kind, club)).font(theme::bold(21.0)).color(theme::TEXT));
                ui.add_space(10.0);
                // in the catalog's order, not the picking's
                let picked: Vec<&Good> = goods.iter().copied().filter(|g| state.picked.contains(&g.id)).collect();
                let list = ui.available_height() - 96.0;
                egui::ScrollArea::vertical().id_salt("store-picked").max_height(list).auto_shrink([false, false]).show(ui, |ui| {
                    for good in &picked {
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), egui::Sense::hover());
                        paint_good(ui, &good.id, Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(28.0, 28.0)));
                        ui.painter().text(pos2(rect.left() + 42.0, rect.center().y), Align2::LEFT_CENTER, &good.name, theme::regular(13.0), theme::TEXT);
                        ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, price(t, good.cents), theme::bold(13.0), theme::TEXT);
                        ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::BORDER));
                    }
                });
                let cents: u32 = picked.iter().map(|g| g.cents).sum();
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), egui::Sense::hover());
                ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, t.text("store-total", None), theme::bold(15.0), theme::TEXT);
                ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, price(t, cents), theme::bold(26.0), theme::TEXT);
                ui.add_space((ui.available_height() - 34.0).max(0.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if controls::button(ui, &t.text("store-button-pay", None), Button::Primary, !picked.is_empty()).clicked() {
                        let name = if let [one] = picked.as_slice() { one.name.clone() } else { count(t, kind, picked.len()) };
                        let name = t.text("store-cart-name", Some(&args([("club", catalog.club_name(club).to_owned()), ("goods", name)])));
                        state.cart = Some(Cart { name, goods: picked.iter().map(|g| g.id.clone()).collect(), cents });
                    }
                    if controls::button(ui, &t.text("store-button-back", None), Button::Secondary, true).clicked() {
                        state.group = None;
                    }
                });
            });
        });
    });
}

/// A good to pick; true when it was clicked. One already bought can't be bought again.
fn tile(ui: &mut egui::Ui, t: &Translator, good: &Good, size: egui::Vec2, has: bool, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, if has { egui::Sense::hover() } else { egui::Sense::click() });
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, !has, on, &good.name));
    let hover = motion::toward(ui.ctx(), response.id, response.hovered() && !has, motion::HOVER);
    let fill = if on { theme::SELECTION } else { motion::mix(theme::CARD, theme::HOVER, hover) };
    ui.painter().rect(rect, 11.0, fill, Stroke::new(1.0, if on { theme::ACCENT } else { theme::BORDER }), StrokeKind::Inside);
    let side = (size.y - 86.0).min(size.x - 40.0);
    paint_good(ui, &good.id, Rect::from_center_size(pos2(rect.center().x, rect.top() + 14.0 + side / 2.0), vec2(side, side)));
    ui.painter().text(pos2(rect.center().x, rect.bottom() - 50.0), Align2::CENTER_CENTER, &good.name, theme::bold(15.0), theme::STAR);
    let (text, color) = if has { (t.text("store-owned", None), theme::GOOD) } else { (price(t, good.cents), theme::TEXT) };
    ui.painter().text(pos2(rect.center().x, rect.bottom() - 25.0), Align2::CENTER_CENTER, text, theme::regular(13.5), color);
    if !has {
        let mark = Rect::from_min_size(rect.right_top() + vec2(-32.0, 12.0), vec2(20.0, 20.0));
        ui.painter().rect(mark, 5.0, if on { theme::ACCENT } else { theme::HEADER }, Stroke::new(1.5, if on { theme::ACCENT } else { theme::GRID }), StrokeKind::Inside);
        if on {
            let c = mark.center();
            ui.painter().line(vec![c + vec2(-5.0, 0.0), c + vec2(-1.5, 3.8), c + vec2(5.0, -4.0)], Stroke::new(2.4, Color32::WHITE));
        }
    }
    let response = if has { response } else { response.on_hover_cursor(egui::CursorIcon::PointingHand) };
    response.clicked()
}

/// The payment's window; true once it is confirmed.
fn payment(ctx: &egui::Context, cart: &Cart, t: &Translator, files: &GameFiles, open: &mut bool) -> bool {
    let mut paid = false;
    motion::dialog(ctx, "store-payment", open, vec2(480.0, 380.0), form::frame(), |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::STORE), &t.text("store-pay-title", None)) {
            *open = false;
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 10.0, theme::CARD);
        if let Some(first) = cart.goods.first() {
            paint_good(ui, first, Rect::from_center_size(pos2(rect.left() + 36.0, rect.center().y), vec2(48.0, 48.0)));
        }
        let cost = ui.painter().text(rect.right_center() - vec2(14.0, 0.0), Align2::RIGHT_CENTER, price(t, cart.cents), theme::bold(19.0), theme::TEXT);
        let name = widgets::fit_text(ui.painter(), &cart.name, theme::bold(14.5), cost.left() - rect.left() - 82.0);
        ui.painter().text(pos2(rect.left() + 70.0, rect.center().y), Align2::LEFT_CENTER, name, theme::bold(14.5), theme::TEXT);
        ui.add_space(14.0);
        let (code, _) = ui.allocate_exact_size(vec2(ui.available_width(), 190.0), egui::Sense::hover());
        rehearsal_code(ui.painter(), Rect::from_center_size(code.center(), vec2(190.0, 190.0)), &t.text("store-pay-rehearsal", None));
        let (cancel, confirm) = form::footer(ui, &t.text("store-button-cancel", None), &t.text("store-button-confirm", None));
        *open &= !cancel;
        paid = confirm;
    });
    paid
}

/// The drawing of a code, which no phone reads, with what it is written over it.
fn rehearsal_code(painter: &egui::Painter, rect: Rect, text: &str) {
    const N: i32 = 29;
    painter.rect_filled(rect, 10.0, Color32::WHITE);
    let area = rect.shrink(11.0);
    let step = area.width() / N as f32;
    let corners = [(0, 0), (N - 7, 0), (0, N - 7)];
    for y in 0..N {
        for x in 0..N {
            let corner = corners.iter().find(|(a, b)| (a - 1..a + 8).contains(&x) && (b - 1..b + 8).contains(&y));
            let dark = match corner {
                Some((a, b)) => {
                    let (u, v) = (x - a, y - b);
                    let ring = (u - 3).abs().max((v - 3).abs());
                    ring == 3 || ring < 2
                }
                None => (x * x * 7 + y * y * 13 + x * y * 5 + x * 3 + y) % 11 < 5,
            };
            if dark {
                painter.rect_filled(Rect::from_min_size(area.min + vec2(x as f32, y as f32) * step, vec2(step, step)), 0.0, theme::HEADER);
            }
        }
    }
    let text = painter.layout_no_wrap(text.to_owned(), theme::bold(13.0), Color32::WHITE);
    let band = Rect::from_center_size(rect.center(), text.size() + vec2(22.0, 12.0));
    painter.rect(band, 6.0, theme::BAD, Stroke::new(3.0, Color32::WHITE), StrokeKind::Outside);
    painter.galley(band.center() - text.size() / 2.0, text, Color32::WHITE);
}

/// What was bought: each club's crests and kits, and which one is in use.
fn mine(ui: &mut egui::Ui, s: &CareerScreen, catalog: &Catalog, t: &Translator, files: &GameFiles) {
    const ROW: f32 = 104.0;
    let mut any = false;
    for (kind, club) in catalog.groups() {
        let goods: Vec<(&Good, i64)> = catalog.of(kind, &club).filter_map(|g| Some((g, store::with(|s| s.bought(&g.id))?))).collect();
        let Some(last) = goods.iter().map(|(_, day)| *day).max() else { continue };
        any = true;
        menu::panel().fill(theme::CARD).inner_margin(egui::Margin::symmetric(16, 9)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(ROW - 18.0);
            ui.horizontal_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(290.0, 60.0), egui::Sense::hover());
                let name = widgets::fit_text(ui.painter(), &group_name(t, catalog, kind, &club), theme::bold(15.0), rect.width());
                ui.painter().text(rect.left_center() - vec2(0.0, 11.0), Align2::LEFT_CENTER, name, theme::bold(15.0), theme::TEXT);
                let day = format::date(t, &s.career.runtime.clock, last);
                let day = t.text("store-bought-on", Some(&args([("date", day)])));
                ui.painter().text(rect.left_center() + vec2(0.0, 12.0), Align2::LEFT_CENTER, day, theme::regular(12.0), theme::MUTED);
                egui::ScrollArea::horizontal().id_salt(("store-mine", kind == Kind::Kit, &club)).show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        let goods: Vec<&Good> = goods.iter().map(|(g, _)| *g).collect();
                        let used = store::with(|s| s.in_use(kind, &club).map(str::to_owned));
                        let own = match kind {
                            // `crest` would answer the bought one
                            Kind::Crest => files.season_crest(ui.ctx(), &club),
                            Kind::Kit => files.kit(ui.ctx(), &club, 2),
                        };
                        if let Some(choice) = choices(ui, t, &goods, own, used.as_deref(), vec2(114.0, 84.0)) {
                            store::with(|s| s.put_in_use(kind, &club, choice.as_deref()));
                        }
                    });
                });
            });
        });
        ui.add_space(10.0);
    }
    if !any {
        nothing(ui, &t.text("store-mine-empty", None));
    }
}

/// The season's own and the bought ones side by side, `used` marked. `Some(None)` is the season's.
fn choices(ui: &mut egui::Ui, t: &Translator, goods: &[&Good], own: Option<String>, used: Option<&str>, size: egui::Vec2) -> Option<Option<String>> {
    let mut picked = None;
    ui.spacing_mut().item_spacing.x = 8.0;
    if choice(ui, &t.text("store-season-own", None), own.as_deref(), used.is_none(), size) {
        picked = Some(None);
    }
    for good in goods {
        let uri = store::with(|s| s.picture(ui.ctx(), &good.id, false));
        if choice(ui, &good.name, uri.as_deref(), used == Some(good.id.as_str()), size) {
            picked = Some(Some(good.id.clone()));
        }
    }
    picked
}

fn choice(ui: &mut egui::Ui, name: &str, uri: Option<&str>, on: bool, size: egui::Vec2) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    let fill = if on { theme::SELECTION } else { motion::mix(theme::PANEL, theme::HOVER, hover) };
    ui.painter().rect(rect, 9.0, fill, Stroke::new(if on { 1.5 } else { 1.0 }, if on { theme::ACCENT } else { theme::BORDER }), StrokeKind::Inside);
    let side = (size.y - 28.0).min(size.x - 8.0);
    if let Some(uri) = uri {
        paint_picture(ui, uri, Rect::from_center_size(pos2(rect.center().x, rect.top() + 4.0 + side / 2.0), vec2(side, side)));
    }
    let font = if on { theme::bold(11.0) } else { theme::regular(11.0) };
    let name = widgets::fit_text(ui.painter(), name, font.clone(), size.x - 6.0);
    ui.painter().text(pos2(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_CENTER, name, font, theme::TEXT);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The wardrobe of the line-up: the kit that takes the place of the third, of the season's own
/// and the bought ones. Opens with the one in use marked; `picked` keeps the one clicked.
pub struct Wardrobe {
    picked: Option<String>,
}

impl Wardrobe {
    /// `None` when the club has no bought kit: the third is then picked as the other two.
    pub fn of(club: &str) -> Option<Self> {
        store::with(|s| s.owns_any(Kind::Kit, club).then(|| Wardrobe { picked: s.in_use(Kind::Kit, club).map(str::to_owned) }))
    }
}

/// A club's kits with the bought one in the third's place.
pub fn with_bought_kit(ctx: &egui::Context, mut kits: Kits, club: &str) -> Kits {
    if let Some(uri) = store::third_kit(ctx, club) {
        kits[2] = kit_texture(ctx, uri).or(kits[2]);
    }
    kits
}

/// True when the club is to play in the kit picked, already the third.
pub fn wardrobe(ctx: &egui::Context, state: &mut Wardrobe, t: &Translator, files: &GameFiles, club: &str, open: &mut bool) -> bool {
    let catalog = store::with(|s| s.catalog());
    let goods: Vec<&Good> = catalog.of(Kind::Kit, club).filter(|g| owned(&g.id)).collect();
    let mut wear = false;
    motion::dialog(ctx, "wardrobe", open, vec2(580.0, 340.0), form::frame(), |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::TEAMS), &t.text("store-wardrobe-title", None)) {
            *open = false;
        }
        egui::ScrollArea::vertical().id_salt("wardrobe").max_height(ui.available_height() - 48.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                if let Some(choice) = choices(ui, t, &goods, files.kit(ui.ctx(), club, 2), state.picked.as_deref(), vec2(136.0, 176.0)) {
                    state.picked = choice;
                }
            });
        });
        let (cancel, confirm) = form::footer(ui, &t.text("store-button-cancel", None), &t.text("store-button-wear", None));
        if confirm {
            store::with(|s| s.put_in_use(Kind::Kit, club, state.picked.as_deref()));
            wear = true;
        }
        *open &= !cancel && !confirm;
    });
    wear
}
