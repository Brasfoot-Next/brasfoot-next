//! The app answers at once: a click on a squad row selects it in the next frame, wherever on the
//! row it lands (also on its text), and dialogs close with Esc and fade out. Fictional career.

use brasfoot_i18n::{DEFAULT_LOCALE, Translator};
use brasfoot_next::career::Career;
use brasfoot_next::game_files::GameFiles;
use brasfoot_next::{App, theme};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

fn harness() -> Harness<'static, App> {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/../simulation/tests/fixtures/human-start.s22");
    let files = GameFiles::locate();
    let scratch = std::env::temp_dir().join(format!("brasfoot-next-interaction-{}", std::process::id()));
    std::fs::create_dir_all(scratch.join("brasfoot-next/saves")).expect("scratch dir");
    // SAFETY: set before anything reads it, in this test binary only
    unsafe { std::env::set_var("XDG_DATA_HOME", &scratch) };
    // both tests import into the same .bfn: one at a time
    static IMPORT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let mut career = {
        let _guard = IMPORT.lock().unwrap_or_else(|e| e.into_inner());
        Career::import(std::path::Path::new(fixture), &files).expect("the fixture imports")
    };
    career.world.mods.master_sponsor.contract = Some(brasfoot_model::mods::MasterContract {
        brand: 0,
        kind: brasfoot_model::mods::MasterKind::Fixed,
        yearly: 10_000_000,
        bonus_top4: 0,
        bonus_league: 0,
        bonus_continental: 0,
        years: 3,
    });
    career.world.mods.master_sponsor.offers.clear();
    // the window's offers and loan requests for the squad are drawn from a clock-seeded random:
    // a dialog on some runs would cover the rows
    career.systems.config.set(brasfoot_systems::config::Switch::Offers, false);
    career.systems.config.set(brasfoot_systems::config::Switch::LoanRequests, false);
    let app = App::with_career(Translator::new(DEFAULT_LOCALE), files, career);
    let mut ready = false;
    let mut harness = Harness::builder().with_size(egui::vec2(1360.0, 768.0)).build_ui_state(
        move |ui, app: &mut App| {
            if !ready {
                ui.ctx().set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                egui_extras::install_image_loaders(ui.ctx());
                theme::apply(ui.ctx());
                ready = true;
                return;
            }
            app.show(ui);
        },
        app,
    );
    harness.run_steps(4);
    harness
}

fn selected(harness: &mut Harness<'static, App>) -> Option<String> {
    let screen = harness.state_mut().career_screen().expect("in a career");
    screen.selected_player.map(|p| screen.career.world.player(p).name.clone())
}

#[test]
fn a_click_on_a_row_selects_it_in_the_next_frame() {
    let mut harness = harness();
    assert_eq!(selected(&mut harness), None);
    harness.get_by_label("Jacques Rivière").click();
    harness.step();
    assert_eq!(selected(&mut harness).as_deref(), Some("Jacques Rivière"));
    // the frame that shows it was asked for, no mouse move needed
    harness.get_by_label("Ugo Gervais").click();
    harness.step();
    assert_eq!(selected(&mut harness).as_deref(), Some("Ugo Gervais"));
}

#[test]
fn the_clubs_cash_opens_the_finances() {
    let mut harness = harness();
    assert!(harness.state_mut().career_screen().expect("in a career").finances.is_none());
    harness.get_by_role_and_label(egui::Role::Button, "Finanças").click();
    harness.run_steps(3);
    assert!(harness.state_mut().career_screen().expect("in a career").finances.is_some());
}

#[test]
fn the_rival_opens_the_teams_and_the_competition_the_tables() {
    let mut harness = harness();
    let screen = harness.state_mut().career_screen().expect("in a career");
    let world = &screen.career.world;
    let next = world.game_match(brasfoot_next::view::next_match(world, screen.club).expect("a next match"));
    let rival = if next.home == Some(screen.club) { next.away } else { next.home }.expect("a rival");
    let competition = next.competition.expect("a competition");
    let tip = format!("Abrir Times: {}", world.club(rival).name);
    harness.get_by_role_and_label(egui::Role::Button, &tip).click();
    harness.run_steps(3);
    let screen = harness.state_mut().career_screen().expect("in a career");
    assert!(screen.teams_open);
    assert_eq!(screen.viewed_club, Some(rival));
    screen.teams_open = false;
    harness.run_steps(30);
    harness.get_all_by_role(egui::Role::Button).find(|n| n.accesskit_node().label().is_some_and(|l| l.starts_with("Abrir Tabelas: "))).expect("the competition's button").click();
    harness.run_steps(3);
    let screen = harness.state_mut().career_screen().expect("in a career");
    assert!(screen.tables_open);
    assert_eq!(screen.standings_competition, Some(competition));
}

#[test]
fn the_arrows_move_the_selected_row() {
    let mut harness = harness();
    harness.get_by_label("Jacques Rivière").click();
    harness.step();
    harness.key_press(egui::Key::ArrowDown);
    harness.step();
    let below = selected(&mut harness);
    assert!(below.is_some() && below.as_deref() != Some("Jacques Rivière"));
    harness.key_press(egui::Key::ArrowUp);
    harness.step();
    assert_eq!(selected(&mut harness).as_deref(), Some("Jacques Rivière"));
    // past the first row it stays there
    for _ in 0..60 {
        harness.key_press(egui::Key::ArrowUp);
        harness.step();
    }
    let first = selected(&mut harness);
    harness.key_press(egui::Key::ArrowUp);
    harness.step();
    assert_eq!(selected(&mut harness), first);
    // under a window the squad does not move
    harness.state_mut().career_screen().expect("in a career").tables_open = true;
    harness.run_steps(20);
    harness.key_press(egui::Key::ArrowDown);
    harness.run_steps(2);
    assert_eq!(selected(&mut harness), first);
}

#[test]
fn the_arrows_move_the_teams_table_and_not_the_one_behind_it() {
    let mut harness = harness();
    harness.state_mut().career_screen().expect("in a career").teams_open = true;
    harness.run_steps(20);
    assert_eq!(harness.state_mut().career_screen().expect("in a career").teams_selected_player, None);
    harness.key_press(egui::Key::ArrowDown);
    harness.run_steps(2);
    assert!(harness.state_mut().career_screen().expect("in a career").teams_selected_player.is_some());
    assert_eq!(selected(&mut harness), None);
}

#[test]
fn esc_closes_a_dialog() {
    let mut harness = harness();
    harness.state_mut().career_screen().expect("in a career").tables_open = true;
    harness.run_steps(20);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(20);
    assert!(!harness.state_mut().career_screen().expect("in a career").tables_open);
}

#[test]
fn teams_dialog_opens_and_closes_with_esc() {
    let mut harness = harness();
    harness.state_mut().career_screen().expect("in a career").teams_open = true;
    harness.run_steps(20);
    assert!(harness.state_mut().career_screen().expect("in a career").teams_open);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(20);
    assert!(!harness.state_mut().career_screen().expect("in a career").teams_open);
}

#[test]
fn lineup_dialog_opens_and_closes_with_esc() {
    let mut harness = harness();
    harness.state_mut().career_screen().expect("in a career").lineup_open = true;
    harness.run_steps(20);
    assert!(harness.state_mut().career_screen().expect("in a career").lineup_open);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(20);
    assert!(!harness.state_mut().career_screen().expect("in a career").lineup_open);
}

#[test]
fn contract_dialog_opens_and_closes_with_esc() {
    let mut harness = harness();
    let player = {
        let screen = harness.state_mut().career_screen().expect("in a career");
        let club = screen.career.human_club().unwrap();
        screen.career.world.club(club).squad[0]
    };
    {
        let screen = harness.state_mut().career_screen().expect("in a career");
        screen.contract_state = Some(brasfoot_next::screens::contract::ContractState::new(&screen.career.world, player));
        screen.contract_open = true;
    }
    harness.run_steps(20);
    assert!(harness.state_mut().career_screen().expect("in a career").contract_open);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(20);
    assert!(!harness.state_mut().career_screen().expect("in a career").contract_open);
}

#[test]
fn offer_dialog_opens_and_closes_with_esc() {
    let mut harness = harness();
    let player = {
        let screen = harness.state_mut().career_screen().expect("in a career");
        let club = screen.career.human_club().unwrap();
        let other = screen.career.world.game.clubs.iter().copied().find(|&c| c != club).unwrap();
        screen.career.world.club(other).squad[0]
    };
    {
        let screen = harness.state_mut().career_screen().expect("in a career");
        screen.offer_state = Some(brasfoot_next::screens::offer::OfferState::new(&screen.career.world, player));
        screen.offer_open = true;
    }
    harness.run_steps(20);
    assert!(harness.state_mut().career_screen().expect("in a career").offer_open);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(20);
    assert!(!harness.state_mut().career_screen().expect("in a career").offer_open);
}

#[test]
fn the_round_stays_open_until_it_ends() {
    let mut harness = harness();
    {
        let screen = harness.state_mut().career_screen().expect("in a career");
        if let Ok(lr) = screen.career.start_live_round() {
            screen.round_state = Some(brasfoot_next::screens::round::RoundState::new(lr));
            screen.round_open = true;
        }
    }
    harness.run_steps(20);
    if harness.state_mut().career_screen().expect("in a career").round_open {
        // the round can't be left halfway: Esc does nothing
        harness.key_press(egui::Key::Escape);
        harness.run_steps(20);
        assert!(harness.state_mut().career_screen().expect("in a career").round_open);
    }
}

#[test]
fn youth_dialog_opens_and_closes_with_esc() {
    let mut harness = harness();
    let club = harness.state_mut().career_screen().expect("in a career").club;
    {
        let screen = harness.state_mut().career_screen().expect("in a career");
        screen.youth_state = Some(brasfoot_next::screens::youth::YouthState::new(club));
        screen.youth_open = true;
    }
    harness.run_steps(20);
    assert!(harness.state_mut().career_screen().expect("in a career").youth_open);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(20);
    assert!(!harness.state_mut().career_screen().expect("in a career").youth_open);
}

#[test]
fn history_dialog_opens_and_closes_with_esc() {
    let mut harness = harness();
    harness.state_mut().career_screen().expect("in a career").history_open = true;
    harness.run_steps(20);
    assert!(harness.state_mut().career_screen().expect("in a career").history_open);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(20);
    assert!(!harness.state_mut().career_screen().expect("in a career").history_open);
}

#[test]
fn trophies_dialog_opens_and_closes_with_esc() {
    let mut harness = harness();
    let club = harness.state_mut().career_screen().expect("in a career").club;
    {
        let screen = harness.state_mut().career_screen().expect("in a career");
        screen.trophies_club = Some(club);
        screen.trophies_open = true;
    }
    harness.run_steps(20);
    assert!(harness.state_mut().career_screen().expect("in a career").trophies_open);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(20);
    assert!(!harness.state_mut().career_screen().expect("in a career").trophies_open);
}

fn synthetic_harness(listed_for_sale: bool, listed_for_loan: bool) -> (Harness<'static, App>, brasfoot_model::ids::ClubId, brasfoot_model::ids::ClubId, brasfoot_model::ids::PlayerId, i32, i64) {
    use brasfoot_model::clock::Clock;
    use brasfoot_model::ids::{ClubId, CoachId, PlayerId};
    use brasfoot_model::saved::{Club, Coach, Day, Player};

    let mut career = Career::empty();
    career.runtime.clock = Clock::fixed(1_798_761_600_000, "America/Sao_Paulo");
    career.systems.config.set(brasfoot_systems::config::Switch::UserWindow, false);
    career.systems.config.set(brasfoot_systems::config::Switch::Offers, false);
    career.systems.config.set(brasfoot_systems::config::Switch::LoanRequests, false);
    career.world.game.start_year = 2027;
    career.world.game.season = 1;
    career.world.game.days.push(Day { date: career.runtime.clock.date_now(2027, 0, 3), ..Default::default() });
    career.world.game.day = 0;

    let buyer = ClubId(0);
    let seller = ClubId(1);
    let coach = CoachId(0);
    let price = 1_234_567;
    let cash_before = 5_000_000;

    career.world.coaches.push(Coach { name: "Treinador".into(), id: 1, country: 29, human: true, club_id: Some(buyer), reputation: 4, ..Default::default() });
    career.world.game.coaches.push(coach);
    career.world.game.human_coaches.push(coach);

    career.world.clubs.push(Club { id: 0, name: "Meu Clube".into(), country: 29, reputation: 4, human: true, coach: Some(coach), cash: cash_before, ..Default::default() });
    career.world.clubs.push(Club { id: 1, name: "Clube Vendedor".into(), country: 29, reputation: 2, human: false, cash: 2_000_000, ..Default::default() });
    career.world.game.clubs.extend([buyer, seller]);
    career.world.game.human_clubs.push(buyer);

    let player = PlayerId(0);
    career.world.players.push(Player {
        name: "Craque Alvo".into(),
        country: 29,
        age: 23,
        position: 4,
        strength: 70,
        club: Some(seller),
        market_value: price,
        price,
        salary: 50_000,
        listed_for_sale,
        listed_for_loan,
        ..Default::default()
    });
    career.world.club_mut(seller).squad.push(player);
    career.world.game.players.push(player);
    career.world.mods.master_sponsor.contract = Some(brasfoot_model::mods::MasterContract {
        brand: 0,
        kind: brasfoot_model::mods::MasterKind::Fixed,
        yearly: 10_000_000,
        bonus_top4: 0,
        bonus_league: 0,
        bonus_continental: 0,
        years: 3,
    });

    let files = GameFiles::locate();
    let app = App::with_career(Translator::new(DEFAULT_LOCALE), files, career);
    let mut ready = false;
    let mut harness = Harness::builder().with_size(egui::vec2(1360.0, 768.0)).build_ui_state(
        move |ui, app: &mut App| {
            if !ready {
                ui.ctx().set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                egui_extras::install_image_loaders(ui.ctx());
                theme::apply(ui.ctx());
                ready = true;
                return;
            }
            app.show(ui);
        },
        app,
    );
    harness.run_steps(4);
    (harness, buyer, seller, player, price, cash_before)
}

#[test]
fn buying_a_listed_player_from_teams_uses_direct_buy_at_listed_price() {
    let (mut harness, buyer, seller, player, price, cash_before) = synthetic_harness(true, false);
    {
        let screen = harness.state_mut().career_screen().expect("in a career");
        screen.viewed_club = Some(seller);
        screen.teams_open = true;
    }
    harness.run_steps(10);
    // Click "Comprar" directly in Times without clicking a row first (verifies default selection too)
    harness.get_by_label("Comprar").click();
    harness.run_steps(10);
    assert!(harness.query_by_label("Comprar jogador").is_some());
    assert!(harness.query_by_label("Sua proposta (em milhares de $):").is_none());
    // Confirm inside the direct-buy dialog (the last "Comprar" button belongs to the top modal)
    let buttons: Vec<_> = harness.query_all_by_label("Comprar").collect();
    buttons.last().expect("direct buy confirm button").click();
    harness.run_steps(10);
    assert!(harness.query_by_label("Compra realizada").is_some());
    harness.get_by_label("OK").click();
    harness.run_steps(10);
    let screen = harness.state_mut().career_screen().expect("in a career");
    assert!(!screen.offer_open);
    assert_eq!(screen.career.world.player(player).club, Some(buyer));
    assert_eq!(screen.career.world.club(buyer).cash, cash_before - price as i64);
}

#[test]
fn borrowing_a_listed_player_from_teams_completes_the_loan() {
    let (mut harness, buyer, seller, player, _price, cash_before) = synthetic_harness(false, true);
    {
        let screen = harness.state_mut().career_screen().expect("in a career");
        screen.viewed_club = Some(seller);
        screen.teams_open = true;
    }
    harness.run_steps(10);
    harness.get_by_label("Empréstimo").click();
    harness.run_steps(10);
    assert!(harness.query_by_label("Pegar jogador por empréstimo").is_some());
    harness.get_by_label("Pegar emprestado").click();
    harness.run_steps(10);
    assert!(harness.query_by_label("Empréstimo realizado").is_some());
    harness.get_by_label("OK").click();
    harness.run_steps(10);
    let screen = harness.state_mut().career_screen().expect("in a career");
    assert!(!screen.offer_open);
    assert_eq!(screen.career.world.player(player).club, Some(buyer));
    assert!(screen.career.world.player(player).on_loan);
    assert_eq!(screen.career.world.club(buyer).cash, cash_before);
    assert!(screen.career.world.game.loans.iter().any(|l| l.player == Some(player) && l.owner == Some(seller)));
}
