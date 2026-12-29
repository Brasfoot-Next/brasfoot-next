//! What can be done with a player of the human's club: the squad's right-button menu
//! (`eg.HB`), the sell window (`a.jc`, "Vender Jogador", with auction `components.an`) and
//! squad numbering (`a.ce`).

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::{ClubId, PlayerId};
use brasfoot_model::world::World;
use brasfoot_simulation::Sim;
use eframe::egui::{self, Stroke};

use crate::game_files::GameFiles;
use crate::glyphs;
use crate::screens::career::CareerScreen;
use crate::screens::{contract, menu, retire, widgets};
use crate::{format, motion, theme};
use crate::screens::controls;

/// The entries of `eg.HB`.
#[derive(Clone, Copy, PartialEq)]
pub enum PlayerAction {
    /// "Propor contrato" (`qS`)
    Contract,
    /// "Vender Jogador" (`qX`)
    Sell,
    /// "Aposentar Jogador" (`qW`)
    Retire,
    /// "Escolher número" (`ce`)
    Number,
    /// "Histórico do jogador" (`qC`)
    History,
    /// "Cancelar empréstimo" (`qG`)
    CancelLoan,
    /// "Comprar jogador" (`qF`)
    BuyLoaned,
    /// "Pôr para empréstimo" / "Não pôr para empréstimo" (`qE`)
    ToggleLoan,
}

/// `qW` is only there for the players over 32.
pub fn can_retire(world: &World, p: PlayerId) -> bool {
    world.player(p).age > 32
}

/// `eg.HB`: the menu, a separator between the groups as the original has them. Returns the
/// entry clicked.
pub fn context_menu(ui: &mut egui::Ui, t: &Translator, world: &World, p: PlayerId) -> Option<PlayerAction> {
    ui.spacing_mut().item_spacing.y = 0.0;
    let not_yet = t.text("toolbar-not-ported", None);
    let x = world.player(p);
    let mut picked = None;
    let mut entry = |ui: &mut egui::Ui, key: &str, action: Option<PlayerAction>, enabled: bool| {
        if widgets::menu_entry(ui, &t.text(key, None), enabled && action.is_some(), &not_yet) {
            picked = action;
            ui.close();
        }
    };
    entry(ui, "player-menu-contract", Some(PlayerAction::Contract), true);
    widgets::menu_separator(ui);
    entry(ui, "player-menu-sell", Some(PlayerAction::Sell), !x.listed_for_sale);
    entry(ui, "player-menu-retire", Some(PlayerAction::Retire), can_retire(world, p));
    widgets::menu_separator(ui);
    entry(ui, "player-menu-number", Some(PlayerAction::Number), true);
    widgets::menu_separator(ui);
    entry(ui, "player-menu-history", Some(PlayerAction::History), true);
    widgets::menu_separator(ui);
    let can_buy = x.on_loan && x.club.is_some_and(|c| world.club(c).cash >= x.market_value as i64);
    entry(ui, "player-menu-cancel-loan", Some(PlayerAction::CancelLoan), x.on_loan);
    entry(ui, "player-menu-buy-loaned", Some(PlayerAction::BuyLoaned), can_buy);
    widgets::menu_separator(ui);
    let loan_key = if x.listed_for_loan { "player-menu-no-loan" } else { "player-menu-loan" };
    entry(ui, loan_key, Some(PlayerAction::ToggleLoan), !x.on_loan);
    picked
}

/// What an entry does.
pub fn apply(s: &mut CareerScreen, p: PlayerId, action: PlayerAction) {
    match action {
        PlayerAction::Contract => {
            s.contract_state = Some(contract::ContractState::new(&s.career.world, p));
            s.contract_open = true;
        }
        PlayerAction::Sell => s.sell = Some(SellState::new(&s.career.world, p)),
        PlayerAction::Retire => s.retire = Some(retire::RetireState::new(&s.career.world, p)),
        PlayerAction::Number => {
            s.numbers = Some(NumberState::new(&s.career.world, s.club, p));
        }
        PlayerAction::History => s.open_player = Some(p),
        PlayerAction::CancelLoan => {
            let mut sim = Sim { world: &mut s.career.world, runtime: &mut s.career.runtime, hooks: &mut s.career.systems, human: None };
            sim.cancel_loan(p);
        }
        PlayerAction::BuyLoaned => {
            let club = s.club;
            let mut sim = Sim { world: &mut s.career.world, runtime: &mut s.career.runtime, hooks: &mut s.career.systems, human: None };
            sim.buy_loaned(club, p);
        }
        PlayerAction::ToggleLoan => {
            let x = s.career.world.player_mut(p);
            x.listed_for_loan = !x.listed_for_loan;
        }
    }
}

/// `a.jc`: the asked price in thousands (`uE`), the market value to start from.
pub struct SellState {
    pub player: PlayerId,
    price: String,
    auction: bool,
    result: Option<Option<(ClubId, i32)>>,
    error: bool,
}

impl SellState {
    pub fn new(world: &World, p: PlayerId) -> Self {
        SellState {
            player: p,
            price: (world.player(p).market_value / 1000).to_string(),
            auction: true,
            result: None,
            error: false,
        }
    }
}

/// `jc.Nl`: the release fee, by the days of contract left (`F.fR()`).
fn release_fee_percent(days: i32) -> i32 {
    match days {
        d if d <= 0 => 0,
        1..=30 => 12,
        31..=60 => 20,
        61..=90 => 22,
        91..=180 => 25,
        181..=722 => 30,
        _ => 35,
    }
}

pub fn sell_window(s: &mut CareerScreen, state: &mut SellState, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
    let mut listed = None;
    let mut run_auction = None;
    let height = match (&state.result, state.error) {
        (Some(_), _) => 205.0,
        (None, true) => 335.0,
        (None, false) => 305.0,
    };
    motion::dialog(ctx, "sell-player", open, egui::vec2(440.0, height), frame, |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::FOR_SALE), &t.text("sell-player-title", None)) {
            *open = false;
        }
        let world = &s.career.world;
        let x = world.player(state.player);
        ui.label(egui::RichText::new(&x.name).font(theme::bold(16.0)).color(theme::STAR));
        ui.add_space(10.0);
        if let Some(outcome) = state.result {
            match outcome {
                Some((buyer, fee)) => {
                    let club = world.club(buyer);
                    egui::Frame::new()
                        .fill(theme::CARD)
                        .stroke(Stroke::new(1.0, theme::BORDER))
                        .corner_radius(8)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                widgets::crest(ui, files, world, buyer, 32.0);
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(t.text(
                                        "sell-player-auction-won",
                                        Some(&args([("club", club.name.clone()), ("price", format::money(t, fee as i64))])),
                                    ))
                                    .font(theme::bold(14.0))
                                    .color(theme::GOOD),
                                );
                            });
                        });
                }
                None => {
                    ui.label(egui::RichText::new(t.text("sell-player-auction-none", None)).font(theme::regular(13.0)).color(theme::WARN));
                }
            }
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if controls::button(ui, &t.text("awards-ceremony-button-close", None), controls::Kind::Primary, true).clicked() {
                    *open = false;
                }
            });
            return;
        }
        // Km, Kn: auction (`dE`) or fixed price (`dD`)
        let modes = [t.text("sell-player-radio-auction", None), t.text("sell-player-radio-fixed", None)];
        ui.horizontal(|ui| {
            let check = menu::check(ui, state.auction, true);
            let label = ui.add(egui::Label::new(egui::RichText::new(&modes[0]).font(theme::regular(13.0))).sense(egui::Sense::click()));
            if check.clicked() || label.clicked() {
                state.auction = true;
            }
        });
        ui.horizontal(|ui| {
            let check = menu::check(ui, !state.auction, true);
            let label = ui.add(egui::Label::new(egui::RichText::new(&modes[1]).font(theme::regular(13.0))).sense(egui::Sense::click()));
            if check.clicked() || label.clicked() {
                state.auction = false;
            }
        });
        ui.add_space(12.0);
        menu::field_label(ui, &t.text("sell-player-label-fixed-price", None));
        let edit = ui.add(egui::TextEdit::singleline(&mut state.price).desired_width(160.0).margin(egui::vec2(8.0, 6.0)));
        // jc.oK(): the price written out, or "valor inválido"
        let thousands: Option<i64> = state.price.trim().parse::<i64>().ok().filter(|v| *v >= 0);
        let shown = match thousands {
            Some(v) => format::money(t, v * 1000),
            None => t.text("sell-player-invalid-value", None),
        };
        ui.label(egui::RichText::new(shown).font(theme::bold(13.0)).color(if thousands.is_some() { theme::TEXT } else { theme::TEXT_RED }));
        let _ = edit;
        ui.add_space(12.0);
        let days = brasfoot_model::player::days_between(world.today_millis(), x.contract_until);
        ui.label(egui::RichText::new(t.text("sell-player-note-contract-fee", None)).font(theme::regular(12.0)).color(theme::MUTED));
        ui.label(egui::RichText::new(t.text("sell-player-note-estimated-fee", Some(&args([("percent", release_fee_percent(days))])))).font(theme::regular(12.0)).color(theme::MUTED));
        if state.error {
            ui.add_space(6.0);
            menu::error(ui, &t.text("sell-player-error-invalid-price", None));
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if controls::button(ui, &t.text("sell-player-button-fix-price", None), controls::Kind::Primary, true).clicked() {
                match thousands.and_then(|v| i32::try_from(v * 1000).ok()) {
                    Some(price) if state.auction => run_auction = Some(price),
                    Some(price) => {
                        listed = Some(price);
                        *open = false;
                    }
                    None => state.error = true,
                }
            }
            if controls::button(ui, &t.text("sell-player-button-cancel", None), controls::Kind::Secondary, true).clicked() {
                *open = false;
            }
        });
    });
    if let Some(price) = run_auction {
        let mut sim = Sim { world: &mut s.career.world, runtime: &mut s.career.runtime, hooks: &mut s.career.systems, human: None };
        let outcome = sim.auction_player(state.player, price);
        if outcome.is_some() {
            s.selected_player = None;
        }
        state.result = Some(outcome);
    }
    // jc.dD(): for sale (c(true)) at the asked price (ag(int))
    if let Some(price) = listed {
        let x = s.career.world.player_mut(state.player);
        x.listed_for_sale = true;
        x.price = price;
    }
}

/// `a.ce`: squad numbering ("Numeração do elenco").
pub struct NumberState {
    pub club: ClubId,
    pub selected: Option<PlayerId>,
    number: i32,
    error: Option<&'static str>,
}

impl NumberState {
    pub fn new(world: &World, club: ClubId, player: PlayerId) -> Self {
        let number = first_free_number(world, club);
        NumberState { club, selected: Some(player), number, error: None }
    }
}

/// `ce.oz()`: smallest number in `1..=99` not yet used by the squad.
fn first_free_number(world: &World, club: ClubId) -> i32 {
    let squad = &world.club(club).squad;
    for n in 1..=99 {
        if !squad.iter().any(|&p| world.player(p).shirt_number == n) {
            return n;
        }
    }
    1
}

/// `ce.nz()`: automatic shirt numbering by position.
fn auto_number(world: &mut World, club: ClubId) {
    let squad = world.club(club).squad.clone();
    for &p in &squad {
        world.player_mut(p).shirt_number = 0;
    }
    const PRESETS: [&[i32]; 6] = [
        &[1, 12, 22],
        &[2, 6, 13, 16],
        &[3, 4, 14, 15],
        &[7, 10, 19, 20],
        &[9, 11, 21, 23],
        &[5, 8, 17, 18],
    ];
    let mut used = [0usize; 6];
    for &p in &squad {
        let pl = world.player(p);
        let mut idx = pl.position.clamp(0, 4) as usize;
        if idx == 3 && pl.side == 0 {
            idx = 5;
        }
        if used[idx] < PRESETS[idx].len() {
            let num = PRESETS[idx][used[idx]];
            used[idx] += 1;
            world.player_mut(p).shirt_number = num;
        }
    }
    for &p in &squad {
        if world.player(p).shirt_number <= 0 {
            let free = first_free_number(world, club);
            world.player_mut(p).shirt_number = free;
        }
    }
}

pub fn number_window(s: &mut CareerScreen, state: &mut NumberState, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12);
    motion::dialog(ctx, "squad-numbers", open, egui::vec2(540.0, 460.0), frame, |ui, open| {
        if widgets::dialog_title(ui, files, None, &t.text("squad-numbers-title", None)) {
            *open = false;
        }
        ui.add_space(6.0);
        let squad = {
            let mut list = s.career.world.club(state.club).squad.clone();
            list.sort_by(|&a, &b| {
                let pa = s.career.world.player(a);
                let pb = s.career.world.player(b);
                pa.position.cmp(&pb.position).then_with(|| pa.name.cmp(&pb.name))
            });
            list
        };
        ui.columns(2, |cols| {
            cols[0].label(egui::RichText::new(t.text("squad-numbers-select", None)).font(theme::bold(12.0)));
            cols[0].add_space(4.0);
            egui::ScrollArea::vertical().id_salt("squad-numbers-list").max_height(300.0).show(&mut cols[0], |ui| {
                for &p in &squad {
                    let pl = s.career.world.player(p);
                    let selected = state.selected == Some(p);
                    let label = if pl.shirt_number > 0 {
                        format!("#{}  {}", pl.shirt_number, pl.name)
                    } else {
                        pl.name.clone()
                    };
                    if ui.selectable_label(selected, label).clicked() {
                        state.selected = Some(p);
                        state.error = None;
                    }
                }
            });
            cols[0].add_space(8.0);
            cols[0].horizontal(|ui| {
                if controls::button(ui, &t.text("squad-numbers-auto", None), controls::Kind::Secondary, true).clicked() {
                    auto_number(&mut s.career.world, state.club);
                    state.number = first_free_number(&s.career.world, state.club);
                    state.error = None;
                }
                if controls::button(ui, &t.text("squad-numbers-clear-all", None), controls::Kind::Secondary, true).clicked() {
                    for &p in &squad {
                        s.career.world.player_mut(p).shirt_number = 0;
                    }
                    state.number = first_free_number(&s.career.world, state.club);
                    state.error = None;
                }
            });

            cols[1].add_space(20.0);
            cols[1].label(egui::RichText::new(t.text("squad-numbers-prompt", None)).font(theme::regular(12.0)));
            cols[1].add_space(8.0);
            cols[1].add(egui::DragValue::new(&mut state.number).range(1..=99).speed(0.2));
            cols[1].add_space(8.0);
            if controls::button(&mut cols[1], &t.text("squad-numbers-choose", None), controls::Kind::Primary, true).clicked() {
                if let Some(p) = state.selected {
                    let taken = squad.iter().any(|&other| s.career.world.player(other).shirt_number == state.number);
                    if taken {
                        state.error = Some("squad-numbers-taken");
                    } else {
                        s.career.world.player_mut(p).shirt_number = state.number;
                        state.number = first_free_number(&s.career.world, state.club);
                        state.error = None;
                    }
                } else {
                    state.error = Some("squad-numbers-none-selected");
                }
            }
            if let Some(err) = state.error {
                cols[1].add_space(8.0);
                menu::error(&mut cols[1], &t.text(err, None));
            }
            cols[1].add_space(24.0);
            if controls::button(&mut cols[1], &t.text("squad-numbers-clear-selected", None), controls::Kind::Secondary, state.selected.is_some()).clicked() {
                if let Some(p) = state.selected {
                    s.career.world.player_mut(p).shirt_number = 0;
                    state.number = first_free_number(&s.career.world, state.club);
                    state.error = None;
                }
            }
        });
    });
}
