//! Not in the original: the store's window, and the wardrobe where a line-up's third kit is
//! picked from the ones bought (`crate::store`). Only with the `store` feature.
//!
//! The payment is only a rehearsal: no code is charged and no provider is asked anything, the
//! button that confirms it hands the goods over.

use eframe::egui::{self, Align2, Color32, Rect, Stroke, StrokeKind, pos2, vec2};
use neofoot_i18n::{Translator, args};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::controls::{self, Kind as Button};
use crate::screens::pitch::{Kits, kit_texture};
use crate::screens::{crest_volume, form, menu, widgets};
use crate::store::{self, Cart, Catalog, Good, Item, Kind, Look};
use crate::format::{self, price};
use crate::{glyphs, motion, theme};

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

impl Offer {
    fn name(&self, t: &Translator, catalog: &Catalog) -> String {
        match self {
            Offer::Group(kind, club) => group_name(t, catalog, *kind, club),
            Offer::Bundle(i) => catalog.bundles.get(*i).map(|b| b.name.clone()).unwrap_or_default(),
        }
    }

    /// The goods in the order they are shown: a bundle's kits come before its crests.
    fn goods<'a>(&'a self, catalog: &'a Catalog) -> Vec<&'a Good> {
        match self {
            Offer::Group(kind, club) => catalog.of(*kind, club).collect(),
            Offer::Bundle(i) => {
                let mut goods: Vec<&Good> = catalog.bundles.get(*i).into_iter().flat_map(|b| &b.goods).filter_map(|id| catalog.good(id)).collect();
                goods.sort_by_key(|g| g.kind == Kind::Crest);
                goods
            }
        }
    }

    /// What goes whole in the cart: a bundle or a lone good. The rest is picked first.
    fn whole(&self, goods: &[&Good]) -> Option<Item> {
        match (self, goods) {
            (Offer::Bundle(i), _) => Some(Item::Bundle(*i)),
            (Offer::Group(..), [good]) => Some(Item::Good(good.id.clone())),
            _ => None,
        }
    }
}

/// "Escudo de 1920": a good's name away from its page.
fn full_name(t: &Translator, good: &Good) -> String {
    match good.kind {
        Kind::Crest => t.text("store-item-crest", Some(&args([("name", good.name.clone())]))),
        Kind::Kit => good.name.clone(),
    }
}

/// What a card of the page sells.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Offer {
    /// The crests or the kits of a club, to pick from.
    Group(Kind, String),
    /// A bundle, by its place in the catalog: sold whole.
    Bundle(usize),
}

pub struct StoreState {
    page: Page,
    /// The offer whose details are open, in a window over the store's.
    offer: Option<Offer>,
    search: String,
    /// Whether the payment of the cart is open.
    paying: bool,
}

impl StoreState {
    pub fn new() -> Self {
        StoreState { page: Page::Front, offer: None, search: String::new(), paying: false }
    }

    /// Closes the payment, or the details when there is none.
    fn close_front(&mut self) {
        if !std::mem::take(&mut self.paying) {
            self.offer = None;
        }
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

/// The newest first, after the season's own; the ones without a year at the end.
fn newest_first(goods: &mut [&Good]) {
    goods.sort_by_key(|g| std::cmp::Reverse(g.year));
}

fn owned(id: &str) -> bool {
    store::with(|s| s.bought(id).is_some())
}

/// A good's picture in the middle of `rect`, as large as fits.
fn paint_good(ui: &egui::Ui, id: &str, rect: Rect) {
    if let Some(uri) = store::with(|s| s.picture(ui.ctx(), id, Look::Shelf)) {
        paint_picture(ui, &uri, rect);
    }
}

/// `paint_good` with the goalkeeper's kit, when it has one, behind the team's and as large.
fn paint_set(ui: &egui::Ui, id: &str, rect: Rect) {
    let Some(keeper) = store::with(|s| s.picture(ui.ctx(), id, Look::Keeper)) else { return paint_good(ui, id, rect) };
    // how far the one behind comes out, of a kit's side
    const OUT: f32 = 0.3;
    let side = rect.height().min(rect.width() / (1.0 + OUT));
    let at = |x: f32| Rect::from_center_size(rect.center() + vec2(x * side * OUT / 2.0, 0.0), vec2(side, side));
    paint_picture(ui, &keeper, at(1.0));
    paint_good(ui, id, at(-1.0));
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
    // Esc closes the window in front alone
    if (state.paying || state.offer.is_some()) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        state.close_front();
    }
    let catalog = store::with(|s| s.catalog());
    motion::dialog(ctx, "store", open, motion::DialogSize::Large, form::frame(), |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::STORE), &t.text("store-title", None)) {
            *open = false;
        }
        tabs(ui, state, &catalog, t);
        ui.add_space(12.0);
        egui::ScrollArea::vertical().id_salt(("store", state.page as usize)).auto_shrink([false, false]).show(ui, |ui| match state.page {
            Page::Mine => mine(ui, s, &catalog, t, files),
            page => shelf(ui, state, &catalog, t, page),
        });
        if (state.offer.is_some() || state.paying) && behind(ui) {
            state.close_front();
        }
    });
    if let Some(offer) = state.offer.clone() {
        let mut open = true;
        details(ctx, state, &catalog, &offer, t, files, &mut open);
        if !open {
            state.offer = None;
        }
    }
    if state.paying {
        let mut open = true;
        if payment(ctx, &catalog, t, files, &mut open) {
            store::with(|s| s.buy_cart(now()));
            state.offer = None;
            state.page = Page::Mine;
            open = false;
        }
        state.paying = open && !cart().items.is_empty();
    }
}

/// Dims a window that has another in front and takes its clicks; true when it was clicked. The
/// backdrop of `motion::dialog` is under every window, not only the one it belongs to.
pub(super) fn behind(ui: &mut egui::Ui) -> bool {
    let rect = ui.max_rect().expand(form::frame().inner_margin.sum().max_elem().max(32.0) / 2.0);
    let cover = ui.interact(rect, ui.scope_id().with("behind"), egui::Sense::click_and_drag());
    ui.painter().with_clip_rect(rect).rect_filled(rect, 12.0, Color32::from_black_alpha(110));
    cover.clicked()
}

/// Keeps a window over the one `behind` covers, which a press on it would bring to the front.
fn keep_in_front(ctx: &egui::Context, name: &str) {
    ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(("dialog", name))));
}

fn tabs(ui: &mut egui::Ui, state: &mut StoreState, catalog: &Catalog, t: &Translator) {
    let names: Vec<String> = PAGES.iter().map(|(_, key)| t.text(key, None)).collect();
    let active = PAGES.iter().position(|(p, _)| *p == state.page).unwrap_or(0);
    ui.horizontal(|ui| {
        if let Some(i) = controls::tabs(ui, &names, active) {
            state.page = PAGES[i].0;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            state.paying |= cart_button(ui, catalog, t);
            ui.add_space(4.0);
            if state.page != Page::Mine {
                ui.add(egui::TextEdit::singleline(&mut state.search).hint_text(t.text("store-search", None)).desired_width(230.0));
            }
        });
    });
}

fn cart() -> Cart {
    store::with(|s| s.cart())
}

/// The cart, with how many items it has and what they cost; true when it is to be paid.
fn cart_button(ui: &mut egui::Ui, catalog: &Catalog, t: &Translator) -> bool {
    let cart = cart();
    let some = !cart.items.is_empty();
    let text = if some { t.text("store-cart-total", Some(&args([("count", cart.items.len().to_string()), ("price", price(t, cart.cents(catalog)))]))) } else { t.text("store-cart", None) };
    let color = if some { Color32::WHITE } else { theme::MUTED };
    let galley = ui.painter().layout_no_wrap(text.clone(), theme::bold(13.0), color);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 50.0, 30.0), if some { egui::Sense::click() } else { egui::Sense::hover() });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, some, &text));
    let (fill, stroke) = if some { (theme::ACCENT, Stroke::NONE) } else { (theme::CARD, Stroke::new(1.0, theme::BORDER)) };
    ui.painter().rect(rect, 8.0, fill, stroke, StrokeKind::Inside);
    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(rect.left() + 21.0, rect.center().y), vec2(18.0, 18.0)), glyphs::CART, color);
    ui.painter().galley(pos2(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0), galley, color);
    some && response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn shelf(ui: &mut egui::Ui, state: &mut StoreState, catalog: &Catalog, t: &Translator, page: Page) {
    let groups = catalog.groups();
    let search = deunicode::deunicode(state.search.trim()).to_lowercase();
    let found = |name: &str| search.is_empty() || deunicode::deunicode(name).to_lowercase().contains(&search);
    let mut items: Vec<Offer> = Vec::new();
    if matches!(page, Page::Front | Page::Bundles) {
        items.extend(catalog.bundles.iter().enumerate().filter(|(_, b)| found(&b.name)).map(|(i, _)| Offer::Bundle(i)));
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
            items.push(Offer::Group(group.0, group.1.clone()));
        }
    }
    if let Some((kind, club)) = banner
        && show_banner(ui, catalog, t, *kind, club)
    {
        state.offer = Some(Offer::Group(*kind, club.clone()));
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
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), BANNER_HEIGHT), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, group_name(t, catalog, kind, club)));
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    ui.painter().rect(rect, 12.0, theme::SELECTION.gamma_multiply(0.6 + 0.15 * hover), Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.5 + 0.5 * hover)), StrokeKind::Inside);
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
    let clicked = button_at(ui, button, &t.text("store-button-pick", None), Button::Primary);
    ui.add_space(GAP);
    clicked || response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A button over what is already drawn, as wide as `rect`: it takes no room of the page.
fn button_at(ui: &mut egui::Ui, rect: Rect, text: &str, kind: Button) -> bool {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    controls::wide_button(&mut child, text, kind, true).clicked()
}

/// An offer of the page: a click on it opens its details, its button puts in the cart what
/// needs no picking.
fn card(ui: &mut egui::Ui, state: &mut StoreState, catalog: &Catalog, t: &Translator, offer: &Offer, width: f32) {
    let name = offer.name(t, catalog);
    let (rect, response) = ui.allocate_exact_size(vec2(width, CARD_HEIGHT), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    // the pictures of a card are only read when the scrolling brings it
    if !ui.is_rect_visible(rect) {
        return;
    }
    let goods = offer.goods(catalog);
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    ui.painter().rect(rect, 12.0, theme::CARD, Stroke::new(1.0, motion::mix(theme::BORDER, theme::ACCENT, hover)), StrokeKind::Inside);
    let art = Rect::from_min_size(rect.min, vec2(width, ART_HEIGHT)).shrink(1.0);
    ui.painter().rect_filled(art, egui::CornerRadius { nw: 11, ne: 11, sw: 0, se: 0 }, theme::HOVER);
    let of = |kind, n| goods.iter().copied().filter(move |g| g.kind == kind).take(n);
    let (detail, cost) = match offer {
        Offer::Group(kind, _) => {
            paint_row(ui, of(*kind, if *kind == Kind::Kit { 3 } else { 4 }), art, 104.0);
            (count(t, *kind, goods.len()), group_price(t, goods.iter().copied()))
        }
        // the two first kits and a crest tell what a bundle has
        Offer::Bundle(i) => {
            paint_row(ui, of(Kind::Kit, 2).chain(of(Kind::Crest, 1)), art, 104.0);
            (contents(t, &goods), price(t, catalog.bundles.get(*i).map_or(0, |b| b.cents)))
        }
    };
    let left = rect.left() + 12.0;
    let room = width - 24.0;
    let fitted = widgets::fit_text(ui.painter(), &name, theme::bold(14.5), room);
    ui.painter().text(pos2(left, rect.top() + ART_HEIGHT + 18.0), Align2::LEFT_CENTER, fitted, theme::bold(14.5), theme::TEXT);
    ui.painter().text(pos2(left, rect.top() + ART_HEIGHT + 38.0), Align2::LEFT_CENTER, detail, theme::regular(12.0), theme::MUTED);
    let bottom = rect.bottom() - 26.0;
    if !goods.is_empty() && goods.iter().all(|g| owned(&g.id)) {
        ui.painter().text(pos2(left, bottom), Align2::LEFT_CENTER, t.text("store-owned", None), theme::bold(15.0), theme::GOOD);
    } else {
        ui.painter().text(pos2(left, bottom), Align2::LEFT_CENTER, cost, theme::bold(15.0), theme::TEXT);
        let whole = offer.whole(&goods);
        let (key, kind) = match &whole {
            Some(item) if cart().items.contains(item) => ("store-button-remove", Button::Secondary),
            Some(_) => ("store-button-add", Button::Primary),
            None => ("store-button-pick", Button::Primary),
        };
        let button = Rect::from_min_max(pos2(rect.right() - 108.0, bottom - 16.0), pos2(rect.right() - 12.0, bottom + 16.0));
        if button_at(ui, button, &t.text(key, None), kind) {
            match whole {
                Some(item) => store::with(|s| s.toggle(item)),
                None => state.offer = Some(offer.clone()),
            }
        }
    }
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        state.offer = Some(offer.clone());
    }
}

/// "3 camisas + 6 escudos"
fn contents(t: &Translator, goods: &[&Good]) -> String {
    let many = |kind| goods.iter().filter(|g| g.kind == kind).count();
    let parts = [Kind::Kit, Kind::Crest].into_iter().filter(|&k| many(k) > 0).map(|k| count(t, k, many(k)));
    parts.collect::<Vec<_>>().join(" + ")
}

const ITEM_HEIGHT: f32 = 42.0;

/// What is in the cart, one under the other, each with its picture, its name, its club, its
/// price and the button that takes it out.
fn cart_rows(ui: &mut egui::Ui, catalog: &Catalog, t: &Translator, cart: &Cart) {
    ui.spacing_mut().item_spacing.y = 0.0;
    for (i, item) in cart.items.iter().enumerate() {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ITEM_HEIGHT), egui::Sense::hover());
        let goods = item.goods(catalog);
        let Some(good) = goods.iter().find(|g| g.kind == Kind::Kit).or(goods.first()).filter(|_| ui.is_rect_visible(rect)) else { continue };
        let (name, detail, cents) = match item {
            Item::Good(_) => {
                let club = catalog.club_name(&good.club).to_owned();
                (full_name(t, good), good.detail.iter().fold(club, |club, detail| format!("{club} · {detail}")), good.cents)
            }
            Item::Bundle(i) => (catalog.bundles[*i].name.clone(), contents(t, &goods), item.cents(catalog)),
        };
        let out = Rect::from_center_size(rect.right_center() - vec2(9.0, 0.0), vec2(22.0, 28.0));
        if remove_button(ui, out, i, &format!("{} {name}", t.text("store-button-remove", None))) {
            store::with(|s| s.toggle(item.clone()));
        }
        let kit = good.kind == Kind::Kit;
        let picture = if kit { vec2(48.0, 38.0) } else { vec2(30.0, 30.0) };
        paint_set(ui, &good.id, Rect::from_center_size(pos2(rect.left() + picture.x / 2.0, rect.center().y), picture));
        let cost = ui.painter().text(pos2(out.left() - 6.0, rect.center().y), Align2::RIGHT_CENTER, price(t, cents), theme::bold(13.0), theme::TEXT);
        let left = rect.left() + picture.x + 12.0;
        let line = |y: f32, text: &str, size: f32, color| {
            let text = widgets::fit_text(ui.painter(), text, theme::regular(size), cost.left() - left - 10.0);
            ui.painter().text(pos2(left, rect.center().y + y), Align2::LEFT_CENTER, text, theme::regular(size), color);
        };
        line(-7.5, &name, 13.0, theme::TEXT);
        line(8.5, &detail, 11.5, theme::MUTED);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, theme::BORDER));
    }
}

fn remove_button(ui: &mut egui::Ui, rect: Rect, row: usize, name: &str) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(("store-remove", row)), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    let (c, stroke) = (rect.center(), Stroke::new(1.6, motion::mix(theme::MUTED, theme::BAD, hover)));
    ui.painter().line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
    ui.painter().line_segment([c + vec2(-4.5, 4.5), c + vec2(4.5, -4.5)], stroke);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The total, after what the goods cost one by one when that is more.
fn total_row(ui: &mut egui::Ui, catalog: &Catalog, t: &Translator, cart: &Cart) {
    let cents = cart.cents(catalog);
    let apart: u32 = cart.items.iter().flat_map(|i| i.goods(catalog)).map(|g| g.cents).sum();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), egui::Sense::hover());
    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, t.text("store-total", None), theme::bold(15.0), theme::TEXT);
    let cost = ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, price(t, cents), theme::bold(26.0), theme::TEXT);
    if apart > cents {
        let old = ui.painter().text(pos2(cost.left() - 12.0, rect.center().y), Align2::RIGHT_CENTER, price(t, apart), theme::regular(15.0), theme::MUTED);
        ui.painter().hline(old.x_range(), old.center().y, Stroke::new(1.0, theme::MUTED));
    }
}

fn cart_title(t: &Translator, cart: &Cart) -> String {
    if cart.items.is_empty() {
        return t.text("store-cart", None);
    }
    t.text("store-cart-count", Some(&args([("count", cart.items.len().to_string())])))
}

/// The window of an offer: its goods, to pick from unless they are a bundle's, and on the right
/// the cart, with what was picked of every club.
fn details(ctx: &egui::Context, state: &mut StoreState, catalog: &Catalog, offer: &Offer, t: &Translator, files: &GameFiles, open: &mut bool) {
    const SIDE: f32 = 320.0;
    const MARGIN: f32 = 18.0;
    let goods = offer.goods(catalog);
    let bundle = offer.whole(&goods).filter(|i| matches!(i, Item::Bundle(_)));
    let cart = cart();
    motion::dialog(ctx, "store-offer", open, motion::DialogSize::Medium, form::frame(), |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::STORE), &offer.name(t, catalog)) {
            *open = false;
        }
        let area = ui.available_rect_before_wrap();
        let side = Rect::from_min_max(pos2(area.right() - SIDE, area.top()), area.max);
        let list = Rect::from_min_max(area.min, pos2(side.left() - GAP, area.bottom()));
        let columns = goods.len().clamp(1, 3);
        let rows = if goods.len() == 1 { 1 } else { goods.len().div_ceil(columns).clamp(2, 3) };
        let part = |room: f32, n: usize| ((room - GAP * (n as f32 - 1.0)) / n as f32).floor();
        let size = vec2(part(list.width(), columns), part(list.height(), rows));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        egui::ScrollArea::vertical().id_salt("store-goods").auto_shrink([false, false]).show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            for row in goods.chunks(columns) {
                ui.horizontal(|ui| {
                    for good in row {
                        let item = Item::Good(good.id.clone());
                        let is = if bundle.is_some() {
                            Tile::Shown
                        } else if owned(&good.id) {
                            Tile::Owned
                        } else if cart.bundled(catalog, &good.id) {
                            Tile::Bundled
                        } else if cart.items.contains(&item) {
                            Tile::Picked
                        } else {
                            Tile::Free
                        };
                        if tile(ui, t, good, size, is) {
                            store::with(|s| s.toggle(item));
                        }
                    }
                });
            }
        });
        ui.painter().rect(side, 12.0, theme::CARD, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(side.shrink(MARGIN)));
        {
            let ui = &mut child;
            ui.spacing_mut().item_spacing.y = 0.0;
            let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), egui::Sense::hover());
            widgets::paint_icon(ui.painter(), Rect::from_center_size(title.left_center() + vec2(10.0, -4.0), vec2(20.0, 20.0)), glyphs::CART, theme::TEXT);
            ui.painter().text(title.left_center() + vec2(28.0, -4.0), Align2::LEFT_CENTER, cart_title(t, &cart), theme::bold(16.0), theme::TEXT);
            let rows = ui.available_height() - 92.0;
            egui::ScrollArea::vertical().id_salt("store-taken").max_height(rows).auto_shrink([false, false]).show(ui, |ui| cart_rows(ui, catalog, t, &cart));
            ui.add_space(8.0);
            total_row(ui, catalog, t, &cart);
            ui.add_space(ui.available_height() - 34.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                state.paying |= controls::button(ui, &t.text("store-button-pay", None), Button::Primary, !cart.items.is_empty()).clicked();
                let Some(item) = bundle else { return };
                ui.add_space(8.0);
                let (text, kind) = if cart.items.contains(&item) {
                    (t.text("store-button-remove", None), Button::Secondary)
                } else {
                    (t.text("store-button-add-for", Some(&args([("price", price(t, item.cents(catalog)))]))), Button::Primary)
                };
                if !goods.iter().all(|g| owned(&g.id)) && controls::compact_button(ui, &text, kind, true).clicked() {
                    store::with(|s| s.toggle(item));
                }
            });
        }
        if state.paying && behind(ui) {
            state.paying = false;
        }
    });
    keep_in_front(ctx, "store-offer");
}

/// How a good stands in the window of its offer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tile {
    /// To pick, or already in the cart.
    Free,
    Picked,
    /// In the cart with a bundle: it only leaves with it.
    Bundled,
    /// Already bought: not to be bought again.
    Owned,
    /// Of the bundle whose window it is.
    Shown,
}

/// A good to pick; true when it was clicked.
fn tile(ui: &mut egui::Ui, t: &Translator, good: &Good, size: egui::Vec2, is: Tile) -> bool {
    let (has, fixed) = (is == Tile::Owned, is == Tile::Shown);
    let on = matches!(is, Tile::Picked | Tile::Bundled);
    let still = !matches!(is, Tile::Free | Tile::Picked);
    let (rect, response) = ui.allocate_exact_size(size, if still { egui::Sense::hover() } else { egui::Sense::click() });
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, !still, on, &good.name));
    let hover = motion::toward(ui.ctx(), response.id, response.hovered() && !still, motion::HOVER);
    let fill = if on { theme::SELECTION } else { motion::mix(theme::CARD, theme::HOVER, hover) };
    ui.painter().rect(rect, 11.0, fill, Stroke::new(1.0, if on { theme::ACCENT } else { theme::BORDER }), StrokeKind::Inside);
    if !ui.is_rect_visible(rect) {
        return response.clicked();
    }
    // the picture and the texts under it, in the middle of the tile
    let priced = has || !fixed;
    let detail = if good.detail.is_some() { 20.0 } else { 0.0 };
    let texts = detail + if priced { 58.0 } else { 34.0 };
    let side = (size.y - texts - 24.0).min(size.x - 40.0).min(320.0);
    let top = rect.center().y - (side + texts) / 2.0;
    paint_set(ui, &good.id, Rect::from_center_size(pos2(rect.center().x, top + side / 2.0), vec2(size.x - 12.0, side)));
    let name = widgets::fit_text(ui.painter(), &good.name, theme::bold(15.0), size.x - 12.0);
    ui.painter().text(pos2(rect.center().x, top + side + 22.0), Align2::CENTER_CENTER, name, theme::bold(15.0), theme::STAR);
    if let Some(text) = &good.detail {
        ui.painter().text(pos2(rect.center().x, top + side + 43.0), Align2::CENTER_CENTER, text, theme::regular(12.0), theme::MUTED);
    }
    if priced {
        let (text, color) = if has { (t.text("store-owned", None), theme::GOOD) } else { (price(t, good.cents), theme::TEXT) };
        ui.painter().text(pos2(rect.center().x, top + side + 46.0 + detail), Align2::CENTER_CENTER, text, theme::regular(13.5), color);
    }
    if !has && !fixed {
        let mark = Rect::from_min_size(rect.right_top() + vec2(-32.0, 12.0), vec2(20.0, 20.0));
        ui.painter().rect(mark, 5.0, if on { theme::ACCENT } else { theme::HEADER }, Stroke::new(1.5, if on { theme::ACCENT } else { theme::GRID }), StrokeKind::Inside);
        if on {
            let c = mark.center();
            ui.painter().line(vec![c + vec2(-5.0, 0.0), c + vec2(-1.5, 3.8), c + vec2(5.0, -4.0)], Stroke::new(2.4, Color32::WHITE));
        }
    }
    let response = if still { response } else { response.on_hover_cursor(egui::CursorIcon::PointingHand) };
    response.clicked()
}

/// The payment's window: all that is being bought and the code beside it; true once it is
/// confirmed.
fn payment(ctx: &egui::Context, catalog: &Catalog, t: &Translator, files: &GameFiles, open: &mut bool) -> bool {
    const CODE: f32 = 270.0;
    const TITLE: f32 = 32.0;
    const TOTAL: f32 = 48.0;
    const MARGIN: f32 = 14.0;
    let cart = cart();
    // as tall as what is bought, scrolled when the screen is too small for it
    let most = (ctx.content_rect().height() - 300.0).max(ITEM_HEIGHT * 3.0);
    let rows = (cart.items.len() as f32 * ITEM_HEIGHT).min(most);
    let tall = (TITLE + rows + TOTAL + 2.0 * MARGIN).max(CODE);
    let mut paid = false;
    motion::dialog(ctx, "store-payment", open, vec2(730.0, tall + 92.0), form::frame(), |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::STORE), &t.text("store-pay-title", None)) {
            *open = false;
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), tall), egui::Sense::hover());
        let code = Rect::from_center_size(pos2(rect.right() - CODE / 2.0, rect.center().y), vec2(CODE, CODE));
        rehearsal_code(ui.painter(), code, &t.text("store-pay-rehearsal", None));
        let list = Rect::from_min_max(rect.min, pos2(code.left() - 16.0, rect.bottom()));
        ui.painter().rect_filled(list, 10.0, theme::CARD);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list.shrink2(vec2(16.0, MARGIN))));
        {
            let ui = &mut child;
            ui.spacing_mut().item_spacing.y = 0.0;
            let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), TITLE), egui::Sense::hover());
            let name = widgets::fit_text(ui.painter(), &cart_title(t, &cart), theme::bold(16.0), title.width());
            ui.painter().text(title.left_center() - vec2(0.0, 4.0), Align2::LEFT_CENTER, name, theme::bold(16.0), theme::TEXT);
            let room = ui.available_height() - TOTAL;
            egui::ScrollArea::vertical().id_salt("store-paid").max_height(room).auto_shrink([false, false]).show(ui, |ui| cart_rows(ui, catalog, t, &cart));
            ui.add_space(TOTAL - 40.0);
            total_row(ui, catalog, t, &cart);
        }
        let (cancel, confirm) = form::footer(ui, &t.text("store-button-cancel", None), &t.text("store-button-confirm", None));
        *open &= !cancel;
        paid = confirm;
    });
    keep_in_front(ctx, "store-payment");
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
fn mine(ui: &mut egui::Ui, s: &mut CareerScreen, catalog: &Catalog, t: &Translator, files: &GameFiles) {
    let mut any = false;
    for (kind, club) in catalog.groups() {
        let goods: Vec<(&Good, i64)> = catalog.of(kind, &club).filter_map(|g| Some((g, store::with(|s| s.bought(&g.id))?))).collect();
        let Some(last) = goods.iter().map(|(_, day)| *day).max() else { continue };
        any = true;
        // a kit has its season under the name
        let row = if kind == Kind::Kit { 126.0 } else { 104.0 };
        menu::panel().fill(theme::CARD).inner_margin(egui::Margin::symmetric(16, 9)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(row - 18.0);
            ui.horizontal_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(290.0, 60.0), egui::Sense::hover());
                let name = widgets::fit_text(ui.painter(), &group_name(t, catalog, kind, &club), theme::bold(15.0), rect.width());
                ui.painter().text(rect.left_center() - vec2(0.0, 11.0), Align2::LEFT_CENTER, name, theme::bold(15.0), theme::TEXT);
                let day = format::date(t, &s.career.runtime.clock, last);
                let day = t.text("store-bought-on", Some(&args([("date", day)])));
                ui.painter().text(rect.left_center() + vec2(0.0, 12.0), Align2::LEFT_CENTER, day, theme::regular(12.0), theme::MUTED);
                egui::ScrollArea::horizontal().id_salt(("store-mine", kind == Kind::Kit, &club)).show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        let mut goods: Vec<&Good> = goods.iter().map(|(g, _)| *g).collect();
                        newest_first(&mut goods);
                        let used = store::with(|s| s.in_use(kind, &club).map(str::to_owned));
                        let own = match kind {
                            // `crest` would answer the bought one
                            Kind::Crest => files.season_crest(ui.ctx(), &club),
                            Kind::Kit => files.kit(ui.ctx(), &club, 2),
                        };
                        if let Some(choice) = choices(ui, t, &goods, (true, own), used.as_deref(), if kind == Kind::Kit { vec2(138.0, 106.0) } else { vec2(114.0, 84.0) }) {
                            store::with(|s| s.put_in_use(kind, &club, choice.as_deref()));
                            // as in the wardrobe: the kit picked is the one to play in
                            if kind == Kind::Kit && choice.is_some() {
                                s.career.world.clubs.iter_mut().filter(|c| c.human && c.file_ref == club).for_each(|c| c.kit = 2);
                            }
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

/// The season's own (when `season`) and the bought ones side by side, `used` marked. `Some(None)`
/// is the season's.
fn choices(ui: &mut egui::Ui, t: &Translator, goods: &[&Good], (season, own): (bool, Option<String>), used: Option<&str>, size: egui::Vec2) -> Option<Option<String>> {
    let mut picked = None;
    ui.spacing_mut().item_spacing.x = 8.0;
    let bought = goods.iter().any(|g| g.detail.is_some());
    if season && choice(ui, &t.text("store-season-own", None), bought.then_some(""), used.is_none(), size, |ui, rect| own.iter().for_each(|uri| paint_picture(ui, uri, rect))) {
        picked = Some(None);
    }
    for good in goods {
        if choice(ui, &good.name, good.detail.as_deref(), used == Some(good.id.as_str()), size, |ui, rect| paint_set(ui, &good.id, rect)) {
            picked = Some(Some(good.id.clone()));
        }
    }
    picked
}

/// One of [`choices`], its picture painted by `paint`; `detail` goes under the name.
fn choice(ui: &mut egui::Ui, name: &str, detail: Option<&str>, on: bool, size: egui::Vec2, paint: impl FnOnce(&egui::Ui, Rect)) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    if !ui.is_rect_visible(rect) {
        return response.clicked();
    }
    let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
    let fill = if on { theme::SELECTION } else { motion::mix(theme::PANEL, theme::HOVER, hover) };
    ui.painter().rect(rect, 9.0, fill, Stroke::new(if on { 1.5 } else { 1.0 }, if on { theme::ACCENT } else { theme::BORDER }), StrokeKind::Inside);
    // the larger ones of the wardrobe have larger texts
    let (font, line) = if size.y > 150.0 { (13.5, 20.0) } else { (11.0, 15.0) };
    let texts = 9.0 + line * if detail.is_some() { 2.0 } else { 1.0 };
    paint(ui, Rect::from_min_max(rect.min + vec2(4.0, 4.0), rect.max - vec2(4.0, texts + 2.0)));
    let text = |y: f32, text: &str, font: egui::FontId, color| {
        let text = widgets::fit_text(ui.painter(), text, font.clone(), size.x - 8.0);
        ui.painter().text(pos2(rect.center().x, rect.bottom() - y), Align2::CENTER_CENTER, text, font, color);
    };
    let bold = if on || size.y > 150.0 { theme::bold(font) } else { theme::regular(font) };
    text(texts - line / 2.0 - 2.0, name, bold, theme::TEXT);
    if let Some(detail) = detail {
        text(line / 2.0 + 6.0, detail, theme::regular(font - 1.0), theme::MUTED);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The wardrobe of the line-up: the kit that takes the place of the third, of the season's own
/// and the bought ones. Opens with the one in use marked; `picked` keeps the one clicked.
pub struct Wardrobe {
    picked: Option<String>,
}

impl Wardrobe {
    /// `None` when the club has no bought kit: the third is then picked as the other two. With
    /// no third of its own, the newest bought one starts picked.
    pub fn of(ctx: &egui::Context, files: &GameFiles, club: &str) -> Option<Self> {
        let newest = newest_kit(club)?;
        let used = store::with(|s| s.in_use(Kind::Kit, club).map(str::to_owned));
        Some(Wardrobe { picked: used.or_else(|| files.kit(ctx, club, 2).is_none().then_some(newest)) })
    }
}

/// The newest of the kits bought for a club.
fn newest_kit(club: &str) -> Option<String> {
    let catalog = store::with(|s| s.catalog());
    let mut goods: Vec<&Good> = catalog.of(Kind::Kit, club).filter(|g| owned(&g.id)).collect();
    newest_first(&mut goods);
    goods.first().map(|g| g.id.clone())
}

/// A club's kits to choose from: the season's, with the bought one in the third's place.
pub fn kits_to_choose(ctx: &egui::Context, files: &GameFiles, club: &str) -> Kits {
    let mut kits: Kits = std::array::from_fn(|i| kit_texture(ctx, files.kit(ctx, club, i)?));
    if let Some(uri) = store::third_kit(ctx, club) {
        kits[2] = kit_texture(ctx, uri).or(kits[2]);
    }
    kits
}

/// What stands in the third's place of a club without one, none of the bought ones in use yet:
/// the way to the wardrobe.
pub fn kit_to_offer(ctx: &egui::Context, club: &str) -> Option<egui::TextureId> {
    let id = newest_kit(club)?;
    kit_texture(ctx, store::with(|s| s.picture(ctx, &id, Look::Worn))?)
}

/// True when the club is to play in the kit picked, already the third.
pub fn wardrobe(ctx: &egui::Context, state: &mut Wardrobe, t: &Translator, files: &GameFiles, club: &str, open: &mut bool) -> bool {
    let catalog = store::with(|s| s.catalog());
    let mut goods: Vec<&Good> = catalog.of(Kind::Kit, club).filter(|g| owned(&g.id)).collect();
    newest_first(&mut goods);
    let own = files.kit(ctx, club, 2);
    let mut wear = false;
    // four in a row, two rows seen at a time
    const TILE: egui::Vec2 = vec2(230.0, 226.0);
    let shown = goods.len() + usize::from(own.is_some());
    let columns = shown.clamp(3, 4);
    let rows = shown.div_ceil(columns).min(2) as f32;
    let size = vec2(columns as f32 * (TILE.x + 8.0) + 4.0, rows * (TILE.y + 8.0) + 92.0);
    motion::dialog(ctx, "wardrobe", open, size, form::frame(), |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::TEAMS), &t.text("store-wardrobe-title", None)) {
            *open = false;
        }
        egui::ScrollArea::vertical().id_salt("wardrobe").max_height(ui.available_height() - 48.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                if let Some(choice) = choices(ui, t, &goods, (own.is_some(), own.clone()), state.picked.as_deref(), TILE) {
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
    keep_in_front(ctx, "wardrobe");
    wear
}
