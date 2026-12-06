//! The offer for a player of another club (`a.cz`, "Proposta pelo jogador"), direct purchase of
//! a listed player (`best.l.b`), and direct loan of a player listed for loan (`F.q(ah)`).

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::{ClubId, PlayerId};
use brasfoot_model::world::World;
use brasfoot_simulation::Sim;
use brasfoot_simulation::human::purchase::{self, BORROWED_MAX, LENT_MAX, ListedAnswer, LoanAnswer, OfferAnswer};
use brasfoot_systems::windows::{self, NextWindow, PurchaseBlock};
use eframe::egui;

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::controls;
use crate::screens::form::{self, Question, Reply};
use crate::screens::{menu, widgets};
use crate::{format, glyphs, motion};

/// What kind of transfer dialog is open.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Regular transfer proposal (`a.cz`).
    Offer,
    /// `cz.CZ`: the offer is for a junior, who joins the buyer's youth squad (`F.c(ah, int)`)
    /// and is never bought at a listed price.
    Youth,
    /// Direct purchase of a player listed for sale (`listed_for_sale`) at his asking price.
    BuyListed,
    /// Direct one-year loan of a player listed for loan (`listed_for_loan`).
    Loan,
}

/// What the open question does when answered.
#[derive(Clone, Copy)]
enum Pending {
    /// "Proposta de compra": the other human sells on "Sim".
    SaleBetweenHumans(i32),
    /// "Proposta de empréstimo": the other human lends on "Sim".
    LoanBetweenHumans,
    /// The answer of `l.b`; the dialog closes after it when he was bought.
    Listed(bool),
    /// The answer of `borrow_listed`; the dialog closes after it when he was borrowed.
    Loaned(bool),
    /// A message of `l.a` (0 to 5); "Compra realizada" signs him after it.
    Message(OfferAnswer, i32),
    /// "Deseja aumento de salário": the amount and the salary.
    Salary(i32, i32),
    /// "Contra-proposta": the club's price and the salary if any.
    Counter(i32, Option<i32>),
}

pub struct OfferState {
    pub player: PlayerId,
    /// `uE`: thousands.
    amount: String,
    /// `uH` after "Enviar": why the offer did not go, until the amount changes.
    feedback: Option<String>,
    question: Option<(Question, Pending)>,
    /// Development: send at the next frame.
    send_now: bool,
    mode: Mode,
}

impl OfferState {
    pub fn new(_world: &World, player: PlayerId) -> Self {
        OfferState { player, amount: String::new(), feedback: None, question: None, send_now: false, mode: Mode::Offer }
    }

    /// `new a.cz(dlg, alvo, meu, true)` of `BaseDialog`'s "Propor Compra para a Base".
    pub fn new_youth(world: &World, player: PlayerId) -> Self {
        OfferState { mode: Mode::Youth, ..Self::new(world, player) }
    }

    /// Direct purchase confirmation for a player listed for sale (`teams-button-buy`).
    pub fn new_buy_listed(world: &World, player: PlayerId) -> Self {
        OfferState { mode: Mode::BuyListed, ..Self::new(world, player) }
    }

    /// Direct loan confirmation for a player listed for loan (`teams-button-loan`).
    pub fn new_loan(world: &World, player: PlayerId) -> Self {
        OfferState { mode: Mode::Loan, ..Self::new(world, player) }
    }

    /// The amount as if typed (development: `BF_TAB=offer-<thousands>`).
    pub fn type_amount(&mut self, thousands: &str, send: bool) {
        self.amount = thousands.to_owned();
        self.send_now = send;
    }
}

pub fn window(s: &mut CareerScreen, state: &mut Option<OfferState>, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let (Some(st), Some(buyer)) = (state.as_mut(), s.career.human_club()) else {
        *open = false;
        return;
    };
    let listed_in_offer = st.mode == Mode::Offer && s.career.world.player(st.player).listed_for_sale;
    let height = match st.mode {
        Mode::BuyListed | Mode::Loan => 340.0,
        Mode::Offer if listed_in_offer => 420.0,
        Mode::Offer | Mode::Youth => 370.0,
    };
    motion::dialog(ctx, "offer", open, egui::vec2(form::WIDTH, height), form::frame(), |ui, open| {
        let (glyph, title_key) = match st.mode {
            Mode::Offer | Mode::Youth => (glyphs::MARKET, "transfer-offer-title"),
            Mode::BuyListed => (glyphs::FOR_SALE, "transfer-buy-title"),
            Mode::Loan => (glyphs::LOANS, "transfer-loan-title"),
        };
        if widgets::dialog_title(ui, files, Some(glyph), &t.text(title_key, None)) {
            *open = false;
        }
        form::player_card(ui, t, files, &s.career.world, st.player);
        ui.add_space(12.0);
        if let Some((q, pending)) = st.question.clone() {
            if let Some(reply) = form::question(ui, t, &q) {
                st.question = None;
                if answered(s, st.player, buyer, st.mode == Mode::Youth, pending, reply) {
                    *open = false;
                }
            }
            return;
        }
        match st.mode {
            Mode::BuyListed => {
                let x = s.career.world.player(st.player);
                let cash = s.career.world.club(buyer).cash;
                form::line(ui, &t.text("transfer-buy-listed-price", Some(&args([("amount", format::money(t, x.price as i64))]))));
                if x.price != x.market_value {
                    form::line(ui, &t.text("transfer-offer-fee", Some(&args([("amount", format::money(t, x.market_value as i64))]))));
                }
                form::line(ui, &t.text("transfer-buy-cash", Some(&args([("amount", format::money(t, cash))]))));
                if let Some(text) = &st.feedback {
                    ui.add_space(6.0);
                    form::feedback(ui, text, true);
                }
                let (cancel, confirm) = form::footer(ui, &t.text("transfer-offer-button-cancel", None), &t.text("transfer-buy-button", None));
                if cancel {
                    *open = false;
                }
                if confirm {
                    buy_listed_now(s, st, buyer, t);
                }
            }
            Mode::Loan => {
                let world = &s.career.world;
                let x = world.player(st.player);
                let until = world.today_millis() + 366 * 86_400_000;
                let used = purchase::borrowed_count(world, buyer);
                form::line(ui, &t.text("transfer-loan-salary", Some(&args([("salary", format::money(t, x.salary as i64))]))));
                form::line(ui, &t.text("transfer-loan-until", Some(&args([("date", format::date(t, &s.career.runtime.clock, until))]))));
                form::line(ui, &t.text("transfer-loan-slots", Some(&args([("used", used), ("max", BORROWED_MAX)]))));
                if let Some(text) = &st.feedback {
                    ui.add_space(6.0);
                    form::feedback(ui, text, true);
                }
                let (cancel, confirm) = form::footer(ui, &t.text("transfer-offer-button-cancel", None), &t.text("transfer-loan-button", None));
                if cancel {
                    *open = false;
                }
                if confirm {
                    borrow_listed_now(s, st, buyer, t);
                }
            }
            Mode::Offer | Mode::Youth => {
                let (market_value, listed, price) = {
                    let x = s.career.world.player(st.player);
                    (x.market_value, x.listed_for_sale, x.price)
                };
                form::line(ui, &t.text("transfer-offer-fee", Some(&args([("amount", format::money(t, market_value as i64))]))));
                let mut quick_buy = false;
                if st.mode == Mode::Offer && listed {
                    form::line(ui, &t.text("transfer-buy-listed-price", Some(&args([("amount", format::money(t, price as i64))]))));
                    ui.add_space(4.0);
                    let label = t.text("transfer-offer-buy-direct", Some(&args([("amount", format::money(t, price as i64))])));
                    if controls::wide_button(ui, &label, controls::Kind::Secondary, true).clicked() {
                        quick_buy = true;
                    }
                }
                ui.add_space(10.0);
                menu::field_label(ui, &t.text("transfer-offer-prompt", None));
                let before = st.amount.clone();
                form::money_field(ui, "offer-amount", &mut st.amount, None, (0, i64::MAX));
                if st.amount != before {
                    st.feedback = None;
                }
                ui.add_space(4.0);
                if let Some(text) = &st.feedback {
                    form::feedback(ui, text, true);
                } else if !st.amount.is_empty() {
                    // cz.oK(): what was typed, written out
                    match thousands(&st.amount) {
                        Some(v) => form::feedback(ui, &format::money(t, v as i64), false),
                        None => form::feedback(ui, &t.text("transfer-offer-invalid-value", None), true),
                    }
                }
                let (cancel, send) = form::footer(ui, &t.text("transfer-offer-button-cancel", None), &t.text("transfer-offer-button-send", None));
                if cancel {
                    *open = false;
                }
                if quick_buy {
                    buy_listed_now(s, st, buyer, t);
                } else if send || std::mem::take(&mut st.send_now) {
                    send_offer(s, st, buyer, t);
                }
            }
        }
    });
}

/// The text plus "000" as an `int`, as `cz.B(String)` reads it.
fn thousands(text: &str) -> Option<i32> {
    format!("{text}000").parse::<i32>().ok().filter(|v| *v >= 0)
}

fn purchase_block_text(s: &CareerScreen, t: &Translator) -> Option<String> {
    let block = windows::purchase_block(&s.career.world, &s.career.runtime.clock, &s.career.systems.config)?;
    let text = match block {
        PurchaseBlock::TransferBan => t.text("transfer-offer-transfer-ban", None),
        PurchaseBlock::WindowClosed(next) => {
            let when = match next {
                NextWindow::July => t.text("transfer-offer-window-july", None),
                NextWindow::Preseason(year) => t.text("transfer-offer-window-preseason", Some(&args([("year", year.to_string())]))),
            };
            t.text("transfer-offer-window-closed", Some(&args([("when", when)])))
        }
    };
    Some(text)
}

fn listed_answer_key(answer: ListedAnswer) -> &'static str {
    match answer {
        ListedAnswer::NotForSale => "transfer-offer-result-not-for-sale",
        ListedAnswer::Bought => "transfer-offer-result-done",
        ListedAnswer::OwnPlayer => "transfer-offer-result-own-player",
        ListedAnswer::SquadLimit => "transfer-offer-result-squad-limit-32",
        ListedAnswer::Unwilling => "transfer-offer-result-unwilling",
        ListedAnswer::NoMoney => "transfer-offer-result-no-cash",
    }
}

fn loan_answer_key(answer: LoanAnswer) -> &'static str {
    match answer {
        LoanAnswer::NotForLoan => "transfer-loan-result-not-for-loan",
        LoanAnswer::Borrowed => "transfer-loan-result-done",
        LoanAnswer::OwnPlayer => "transfer-offer-result-own-player",
        LoanAnswer::SquadLimit => "transfer-offer-result-squad-limit-32",
        LoanAnswer::BorrowedLimit => "transfer-loan-result-borrowed-limit",
        LoanAnswer::LentLimit => "transfer-loan-result-lent-limit",
        LoanAnswer::Unwilling => "transfer-offer-result-unwilling",
    }
}

/// Direct purchase of a player listed for sale (`best.l.b(F, ah)`).
fn buy_listed_now(s: &mut CareerScreen, st: &mut OfferState, buyer: ClubId, t: &Translator) {
    if let Some(text) = purchase_block_text(s, t) {
        st.feedback = Some(text);
        return;
    }
    let world = &s.career.world;
    let x = world.player(st.player);
    let buy_title = t.text("transfer-offer-buy-title", None);
    if !x.listed_for_sale {
        st.question = Some((Question { title: buy_title, text: t.text(listed_answer_key(ListedAnswer::NotForSale), None), yes_no: false }, Pending::Listed(false)));
        return;
    }
    let Some(seller) = x.club else {
        st.question = Some((Question { title: buy_title, text: t.text(listed_answer_key(ListedAnswer::NotForSale), None), yes_no: false }, Pending::Listed(false)));
        return;
    };
    if seller == buyer {
        st.question = Some((Question { title: buy_title, text: t.text(listed_answer_key(ListedAnswer::OwnPlayer), None), yes_no: false }, Pending::Listed(false)));
        return;
    }
    let price = x.price;
    if world.club(buyer).cash < price as i64 {
        st.question = Some((Question { title: buy_title, text: t.text(listed_answer_key(ListedAnswer::NoMoney), None), yes_no: false }, Pending::Listed(false)));
        return;
    }
    if world.club(seller).human {
        let coach = world.club(seller).coach.map(|c| world.coach(c).name.clone()).unwrap_or_default();
        let text = t.text("transfer-offer-accept-body", Some(&args([("coach", coach)])));
        st.question = Some((Question { title: t.text("transfer-offer-accept-title", None), text, yes_no: true }, Pending::SaleBetweenHumans(price)));
        return;
    }
    let answer = sim(s).buy_listed(st.player, buyer);
    if answer == ListedAnswer::Bought && s.teams_selected_player == Some(st.player) {
        s.teams_selected_player = None;
    }
    st.question = Some((Question { title: buy_title, text: t.text(listed_answer_key(answer), None), yes_no: false }, Pending::Listed(answer == ListedAnswer::Bought)));
}

/// Direct loan of a player listed for loan (`F.q(ah)`).
fn borrow_listed_now(s: &mut CareerScreen, st: &mut OfferState, buyer: ClubId, t: &Translator) {
    if let Some(text) = purchase_block_text(s, t) {
        st.feedback = Some(text);
        return;
    }
    let world = &s.career.world;
    let x = world.player(st.player);
    let loan_title = t.text("transfer-loan-title", None);
    let Some(owner) = x.club else {
        st.question = Some((Question { title: loan_title, text: t.text(loan_answer_key(LoanAnswer::NotForLoan), None), yes_no: false }, Pending::Loaned(false)));
        return;
    };
    if !x.listed_for_loan || x.on_loan {
        st.question = Some((Question { title: loan_title, text: t.text(loan_answer_key(LoanAnswer::NotForLoan), None), yes_no: false }, Pending::Loaned(false)));
        return;
    }
    if owner == buyer {
        st.question = Some((Question { title: loan_title, text: t.text(loan_answer_key(LoanAnswer::OwnPlayer), None), yes_no: false }, Pending::Loaned(false)));
        return;
    }
    if world.club(owner).human {
        let early = if world.club(buyer).squad.len() >= 35 {
            Some(LoanAnswer::SquadLimit)
        } else if purchase::borrowed_count(world, buyer) >= BORROWED_MAX {
            Some(LoanAnswer::BorrowedLimit)
        } else if purchase::lent_count(world, owner) >= LENT_MAX {
            Some(LoanAnswer::LentLimit)
        } else {
            None
        };
        if let Some(reason) = early {
            st.question = Some((Question { title: loan_title, text: t.text(loan_answer_key(reason), None), yes_no: false }, Pending::Loaned(false)));
            return;
        }
        let coach = world.club(owner).coach.map(|c| world.coach(c).name.clone()).unwrap_or_default();
        let text = t.text("transfer-loan-accept-body", Some(&args([("coach", coach)])));
        st.question = Some((Question { title: t.text("transfer-loan-accept-title", None), text, yes_no: true }, Pending::LoanBetweenHumans));
        return;
    }
    let answer = sim(s).borrow_listed(st.player, buyer);
    if answer == LoanAnswer::Borrowed && s.teams_selected_player == Some(st.player) {
        s.teams_selected_player = None;
    }
    st.question = Some((Question { title: loan_title, text: t.text(loan_answer_key(answer), None), yes_no: false }, Pending::Loaned(answer == LoanAnswer::Borrowed)));
}

/// `cz.oL()`
fn send_offer(s: &mut CareerScreen, st: &mut OfferState, buyer: ClubId, t: &Translator) {
    if let Some(text) = purchase_block_text(s, t) {
        st.feedback = Some(text);
        return;
    }
    let world = &s.career.world;
    let Some(amount) = thousands(&st.amount).filter(|&v| v > 0) else {
        st.feedback = Some(t.text("transfer-offer-invalid-value", None));
        return;
    };
    if world.club(buyer).cash < amount as i64 {
        st.feedback = Some(t.text("transfer-offer-exceeds-cash", None));
        return;
    }
    let x = world.player(st.player);
    let seller = x.club.expect("an offer is for a player with a club");
    let buy_title = t.text("transfer-offer-buy-title", None);
    if world.club(seller).human {
        let coach = world.club(seller).coach.map(|c| world.coach(c).name.clone()).unwrap_or_default();
        let text = t.text("transfer-offer-accept-body", Some(&args([("coach", coach)])));
        st.question = Some((Question { title: t.text("transfer-offer-accept-title", None), text, yes_no: true }, Pending::SaleBetweenHumans(amount)));
        return;
    }
    if x.listed_for_sale && amount >= x.price && st.mode != Mode::Youth {
        // cz.oM(): the purchase at the listed price
        let answer = sim(s).buy_listed(st.player, buyer);
        if answer == ListedAnswer::Bought && s.teams_selected_player == Some(st.player) {
            s.teams_selected_player = None;
        }
        st.question = Some((Question { title: buy_title, text: t.text(listed_answer_key(answer), None), yes_no: false }, Pending::Listed(answer == ListedAnswer::Bought)));
        return;
    }
    let answer = purchase::offer(&s.career.world, st.player, buyer, amount);
    let question = match answer {
        OfferAnswer::WantsSalary(salary) => {
            let text = t.text("transfer-offer-salary-body", Some(&args([("salary", format::money(t, salary as i64))])));
            (Question { title: t.text("transfer-offer-salary-title", None), text, yes_no: true }, Pending::Salary(amount, salary))
        }
        OfferAnswer::Counter { price, salary } => {
            let club = s.career.world.club(seller).name.clone();
            let price_text = format::money(t, price as i64);
            let text = match salary {
                Some(v) => t.text("transfer-offer-counter-body-salary", Some(&args([("club", club), ("price", price_text), ("salary", format::money(t, v as i64))]))),
                None => t.text("transfer-offer-counter-body", Some(&args([("club", club), ("price", price_text)]))),
            };
            (Question { title: t.text("transfer-offer-counter-title", None), text, yes_no: true }, Pending::Counter(price, salary))
        }
        _ => {
            let key = match answer {
                OfferAnswer::Accepted => "transfer-offer-result-done",
                OfferAnswer::OwnPlayer => "transfer-offer-result-own-player",
                OfferAnswer::SquadLimit => "transfer-offer-result-squad-limit-30",
                OfferAnswer::Unwilling => "transfer-offer-result-unwilling",
                OfferAnswer::NoMoney => "transfer-offer-result-no-cash",
                _ => "transfer-offer-result-refused",
            };
            (Question { title: buy_title, text: t.text(key, None), yes_no: false }, Pending::Message(answer, amount))
        }
    };
    st.question = Some(question);
}

/// The answer to the question; true when the dialog closes (`ub.dispose()`).
fn answered(s: &mut CareerScreen, p: PlayerId, buyer: ClubId, youth: bool, pending: Pending, reply: Reply) -> bool {
    let yes = reply == Reply::Yes;
    if youth {
        // cz.oL() with CZ: the salary he asked (F.ae), then F.c(ah, int) to the youth squad
        let (fee, salary) = match pending {
            Pending::SaleBetweenHumans(fee) if yes => (fee, None),
            Pending::Message(OfferAnswer::Accepted, fee) => (fee, None),
            Pending::Salary(fee, salary) if yes => (fee, Some(salary)),
            Pending::Counter(price, salary) if yes => (price, salary),
            _ => return false,
        };
        if let Some(salary) = salary {
            s.career.world.player_mut(p).salary = salary;
        }
        sim(s).transfer_youth(p, buyer, fee);
        return true;
    }
    match pending {
        Pending::SaleBetweenHumans(fee) if yes => sim(s).complete_sale_between_humans(p, buyer, fee),
        Pending::LoanBetweenHumans if yes => sim(s).lend(p, buyer),
        Pending::Listed(bought) => return bought,
        Pending::Loaned(borrowed) => return borrowed,
        // the message box closes either way, then the player signs
        Pending::Message(OfferAnswer::Accepted, fee) => sim(s).complete_purchase(p, buyer, fee, None),
        Pending::Salary(fee, salary) if yes => sim(s).complete_purchase(p, buyer, fee, Some(salary)),
        Pending::Counter(price, salary) if yes => sim(s).complete_purchase(p, buyer, price, salary),
        _ => return false,
    }
    if s.teams_selected_player == Some(p) {
        s.teams_selected_player = None;
    }
    true
}

fn sim(s: &mut CareerScreen) -> Sim<'_> {
    Sim { world: &mut s.career.world, runtime: &mut s.career.runtime, hooks: &mut s.career.systems, human: None }
}
