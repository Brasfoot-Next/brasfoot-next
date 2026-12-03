//! The academy's plan and staff tabs of the youth window (not in the mod, `BASE_REALISTA`):
//! the assistant's rules, its suggestions, the offers for the juniors and its log; the academy
//! staff with its candidates.

use brasfoot_i18n::{Translator, args};
use std::collections::HashMap;

use brasfoot_model::ids::{ClubId, PlayerId};
use brasfoot_model::mods::{YouthPlanAction, YouthPlanRules, YouthRole, YouthStaffMember};
use brasfoot_systems::youth_plan::{self, Suggestion};
use eframe::egui::{self, Color32};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::controls;
use crate::screens::modkit::{self, Cell, GOLD, GOLD_DARK};
use crate::screens::widgets;
use crate::screens::youth::{Pending, YouthState};
use crate::{format, theme};

/// The plan tab's figures, worked out again when the academy, the squad, the plan or the day
/// change.
struct Cache {
    key: (i64, usize, usize, usize, usize),
    rules: YouthPlanRules,
    suggestions: Vec<Suggestion>,
    projected: HashMap<PlayerId, i32>,
}

/// The plan and staff tabs' own state.
#[derive(Default)]
pub struct PlanState {
    cache: Option<Cache>,
    suggestion: Option<usize>,
    offer: Option<usize>,
    log: Option<usize>,
    candidates: Option<Vec<YouthStaffMember>>,
    candidate: Option<usize>,
}

fn stars(level: i32) -> String {
    (1..=5).map(|i| if i <= level { '★' } else { '☆' }).collect()
}

pub fn role_key(role: YouthRole) -> &'static str {
    match role {
        YouthRole::Coordinator => "youth-staff-role-coordinator",
        YouthRole::HeadScout => "youth-staff-role-head-scout",
        YouthRole::YouthCoach => "youth-staff-role-youth-coach",
        YouthRole::LoanManager => "youth-staff-role-loan-manager",
    }
}

fn action_key(action: YouthPlanAction) -> &'static str {
    match action {
        YouthPlanAction::Promoted => "youth-plan-action-promoted",
        YouthPlanAction::Released => "youth-plan-action-released",
        YouthPlanAction::Loaned => "youth-plan-action-loaned",
        YouthPlanAction::Scouted => "youth-plan-action-scouted",
        YouthPlanAction::Bought => "youth-plan-action-bought",
        YouthPlanAction::OfferReceived => "youth-plan-action-offer-received",
        YouthPlanAction::OfferRefused => "youth-plan-action-offer-refused",
        YouthPlanAction::Sold => "youth-plan-action-sold",
        YouthPlanAction::AgeLimitPromoted => "youth-plan-action-age-limit-promoted",
        YouthPlanAction::AgeLimitReleased => "youth-plan-action-age-limit-released",
        YouthPlanAction::ReleasedForTrials => "youth-plan-action-released-for-trials",
        YouthPlanAction::Trials => "youth-plan-action-trials",
    }
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(theme::bold(12.0)).color(GOLD));
    ui.add_space(4.0);
}

/// A rule's line: its switch, then its text with the rank (or another number) between − and +.
fn rule(ui: &mut egui::Ui, on: &mut bool, value: &mut i32, min: i32, max: i32, text: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed |= ui.checkbox(on, "").changed();
        if controls::stepper(ui, "−", *on && *value > min).clicked() {
            *value -= 1;
            changed = true;
        }
        ui.label(egui::RichText::new(value.to_string()).font(theme::bold(14.0)).color(if *on { Color32::WHITE } else { theme::MUTED }));
        if controls::stepper(ui, "+", *on && *value < max).clicked() {
            *value += 1;
            changed = true;
        }
        ui.add(egui::Label::new(egui::RichText::new(text).font(theme::regular(12.0)).color(if *on { theme::TEXT } else { theme::MUTED })).wrap());
    });
    changed
}

/// A number between − and + without a switch.
fn number(ui: &mut egui::Ui, value: &mut i32, min: i32, max: i32, step: i32, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        if controls::stepper(ui, "−", *value > min).clicked() {
            *value = (*value - step).max(min);
        }
        ui.label(egui::RichText::new(value.to_string()).font(theme::bold(14.0)).color(Color32::WHITE));
        if controls::stepper(ui, "+", *value < max).clicked() {
            *value = (*value + step).min(max);
        }
        ui.add(egui::Label::new(egui::RichText::new(text).font(theme::regular(12.0)).color(theme::TEXT)).wrap());
    });
}

/// Tab 5, "Planejamento": the rules on the left, the suggestions, offers and log on the right.
pub fn tab_plan(s: &mut CareerScreen, state: &mut YouthState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    let club = state.club;
    let height = ui.available_height() - 20.0;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(520.0);
            ui.set_height(height);
            rules_panel(s, club, ui, t);
        });
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.set_height(height);
            suggestions_panel(s, state, club, ui, t, files, height);
        });
    });
}

fn rules_panel(s: &mut CareerScreen, club: ClubId, ui: &mut egui::Ui, t: &Translator) {
    let world = &s.career.world;
    let coordinator = youth_plan::level(world, club, YouthRole::Coordinator);
    let does = match coordinator {
        0 => "youth-plan-coordinator-none",
        1 | 2 => "youth-plan-coordinator-suggests",
        3 => "youth-plan-coordinator-promotes",
        _ => "youth-plan-coordinator-all",
    };
    section(ui, &t.text("youth-plan-rules-title", None));
    modkit::item(Some(GOLD_DARK), None).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new(t.text("youth-plan-coordinator", Some(&args([("stars", stars(coordinator))])))).font(theme::bold(13.0)).color(Color32::WHITE));
        ui.add(egui::Label::new(egui::RichText::new(t.text(does, None)).font(theme::regular(11.5)).color(theme::MUTED)).wrap());
    });
    ui.add_space(8.0);
    let mut rules = world.mods.youth_plan.rules.clone();
    let (total, left) = youth_plan::budget(world, club);
    let auto = |needed: i32| if coordinator >= needed { t.text("youth-plan-auto", None) } else { t.text("youth-plan-manual", Some(&args([("level", needed.to_string())]))) };
    egui::ScrollArea::vertical().id_salt("youth-plan-rules").show(ui, |ui| {
        ui.label(egui::RichText::new(auto(youth_plan::AUTO_PROMOTE_LEVEL)).font(theme::bold(11.0)).color(GOLD_DARK));
        rule(ui, &mut rules.promote, &mut rules.promote_rank, 1, 6, &t.text("youth-plan-rule-promote", None));
        rule(ui, &mut rules.release, &mut rules.release_rank, 1, 6, &t.text("youth-plan-rule-release", None));
        ui.add_space(8.0);
        ui.label(egui::RichText::new(auto(youth_plan::AUTO_RECRUIT_LEVEL)).font(theme::bold(11.0)).color(GOLD_DARK));
        rule(ui, &mut rules.recruit, &mut rules.recruit_rank, 1, 6, &t.text("youth-plan-rule-recruit", None));
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            for (i, key) in ["youth-scout-position-goalkeeper", "youth-scout-position-fullback", "youth-scout-position-defender", "youth-scout-position-midfielder", "youth-scout-position-forward"].iter().enumerate() {
                ui.checkbox(&mut rules.recruit_positions[i], t.text(key, None));
            }
        });
        number(ui, &mut rules.budget_percent, 0, 50, 1, &t.text("youth-plan-budget", Some(&args([("total", format::money_short(t, total)), ("left", format::money_short(t, left))]))));
        number(ui, &mut rules.max_per_kid_percent, 10, 100, 10, &t.text("youth-plan-max-per-kid", None));
        rule(ui, &mut rules.loan, &mut rules.loan_min_level, 11, 20, &t.text("youth-plan-rule-loan", None));
        ui.add_space(8.0);
        ui.label(egui::RichText::new(t.text("youth-plan-always", None)).font(theme::bold(11.0)).color(GOLD_DARK));
        rule(ui, &mut rules.protect, &mut rules.protect_rank, 1, 6, &t.text("youth-plan-rule-protect", None));
        ui.add_space(8.0);
        ui.add(egui::Label::new(egui::RichText::new(t.text("youth-plan-notes", None)).font(theme::regular(11.0)).color(theme::MUTED)).wrap());
    });
    if rules != s.career.world.mods.youth_plan.rules {
        s.career.world.mods.youth_plan.rules = rules;
    }
}

/// The suggestions and the projections of the juniors, the young professionals and the kids
/// offers came for, from the cache when nothing changed.
fn figures(s: &CareerScreen, state: &mut YouthState, club: ClubId) -> (Vec<Suggestion>, HashMap<PlayerId, i32>) {
    let world = &s.career.world;
    let c = world.club(club);
    let plan = &world.mods.youth_plan;
    let key = (world.today_millis(), c.youth_squad.len(), c.squad.len(), plan.log.len(), plan.offers.len());
    let fresh = state.plan.cache.as_ref().is_some_and(|k| k.key == key && k.rules == plan.rules);
    if !fresh {
        let suggestions = youth_plan::suggestions(world, club);
        let players: Vec<PlayerId> = c.youth_squad.iter().chain(c.squad.iter()).copied().chain(plan.offers.iter().map(|o| o.player)).collect();
        let projected = youth_plan::projections(world, club, &players);
        state.plan.cache = Some(Cache { key, rules: plan.rules.clone(), suggestions, projected });
    }
    let cache = state.plan.cache.as_ref().expect("just filled");
    (cache.suggestions.clone(), cache.projected.clone())
}

fn suggestions_panel(s: &mut CareerScreen, state: &mut YouthState, club: ClubId, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, height: f32) {
    let (list, projected) = figures(s, state, club);
    let world = &s.career.world;
    section(ui, &t.text("youth-plan-suggestions-title", Some(&args([("count", list.len().to_string())]))));
    let rows: Vec<Vec<Cell>> = list
        .iter()
        .map(|&sug| {
            let p = sug.player();
            let x = world.player(p);
            let (key, color) = match sug {
                Suggestion::Promote(_) => ("youth-plan-suggest-promote", modkit::GREEN),
                Suggestion::Release(_) => ("youth-plan-suggest-release", modkit::RED),
                Suggestion::Loan(_) => ("youth-plan-suggest-loan", modkit::LIGHT_BLUE),
            };
            let projected = projected.get(&p).map_or("-".to_string(), |v| v.to_string());
            vec![
                Cell::colored(t.text(key, None), color),
                Cell::flagged(&x.name, x.country),
                Cell::from(widgets::position_short(t, x.position)),
                Cell::from(x.age),
                Cell::from(brasfoot_engine::tactics::best_value(world, p)),
                Cell::from(projected),
            ]
        })
        .collect();
    let columns = modkit::columns(
        t,
        &[
            ("youth-plan-column-action", 110.0),
            ("youth-plan-column-player", 210.0),
            ("youth-plan-column-position", 50.0),
            ("youth-plan-column-age", 50.0),
            ("youth-plan-column-rating", 70.0),
            ("youth-plan-column-projected", 110.0),
        ],
    );
    let table = (height * 0.36).max(90.0);
    modkit::select_table(ui, files, "youth-plan-suggestions", &columns, &rows, &mut state.plan.suggestion, table);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let picked = state.plan.suggestion.and_then(|i| list.get(i).copied());
        if controls::button(ui, &t.text("youth-plan-apply", None), controls::Kind::Primary, picked.is_some()).clicked()
            && let Some(sug) = picked
        {
            let career = &mut s.career;
            let done = career.systems.with(&mut career.world, &mut career.runtime, |m| m.apply_suggestion(sug));
            state.status = Some(if done { (t.text("youth-plan-applied", None), theme::GOOD) } else { (t.text("youth-plan-not-applied", None), theme::WARN) });
            state.plan.suggestion = None;
            state.mark_changed();
        }
        if controls::button(ui, &t.text("youth-plan-apply-all", None), controls::Kind::Secondary, !list.is_empty()).clicked() {
            let career = &mut s.career;
            let done = career.systems.with(&mut career.world, &mut career.runtime, |m| list.iter().filter(|&&sug| m.apply_suggestion(sug)).count());
            state.status = Some((t.text("youth-plan-applied-count", Some(&args([("count", done.to_string())]))), theme::GOOD));
            state.plan.suggestion = None;
            state.mark_changed();
        }
    });
    ui.add_space(8.0);

    let world = &s.career.world;
    let offers = world.mods.youth_plan.offers.clone();
    section(ui, &t.text("youth-plan-offers-title", Some(&args([("count", offers.len().to_string())]))));
    let rows: Vec<Vec<Cell>> = offers
        .iter()
        .map(|o| {
            let x = world.player(o.player);
            let buyer = world.club_by_game_id(o.buyer).map(|c| world.club(c).name.clone()).unwrap_or_default();
            let projected = projected.get(&o.player).map_or("-".to_string(), |v| v.to_string());
            vec![Cell::flagged(&x.name, x.country), Cell::from(x.age), Cell::from(projected), Cell::from(buyer), Cell::from(format::money_short(t, o.fee))]
        })
        .collect();
    let columns = modkit::columns(
        t,
        &[("youth-plan-column-player", 200.0), ("youth-plan-column-age", 50.0), ("youth-plan-column-projected", 110.0), ("youth-plan-column-buyer", 170.0), ("youth-plan-column-fee", 100.0)],
    );
    modkit::select_table(ui, files, "youth-plan-offers", &columns, &rows, &mut state.plan.offer, 90.0);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let picked = state.plan.offer.filter(|&i| i < offers.len());
        for (key, accept) in [("youth-plan-offer-accept", true), ("youth-plan-offer-decline", false)] {
            if controls::button(ui, &t.text(key, None), if accept { controls::Kind::Primary } else { controls::Kind::Secondary }, picked.is_some()).clicked()
                && let Some(i) = picked
            {
                let career = &mut s.career;
                let sold = career.systems.with(&mut career.world, &mut career.runtime, |m| m.answer_youth_offer(i, accept));
                if sold {
                    state.status = Some((t.text("youth-plan-offer-sold", None), theme::GOOD));
                }
                state.plan.offer = None;
                state.mark_changed();
            }
        }
    });
    ui.add_space(8.0);

    let world = &s.career.world;
    let log = &world.mods.youth_plan.log;
    section(ui, &t.text("youth-plan-log-title", None));
    let rows: Vec<Vec<Cell>> = log
        .iter()
        .rev()
        .take(150)
        .map(|e| {
            let value = match e.action {
                YouthPlanAction::Trials => e.value.to_string(),
                _ if e.value > 0 => format::money_short(t, e.value),
                _ => String::new(),
            };
            vec![Cell::from(format::date(t, &s.career.runtime.clock, e.day)), Cell::from(t.text(action_key(e.action), None)), Cell::from(&e.player), Cell::from(&e.other), Cell::from(value)]
        })
        .collect();
    let columns = modkit::columns(
        t,
        &[("youth-plan-column-date", 90.0), ("youth-plan-column-event", 190.0), ("youth-plan-column-player", 180.0), ("youth-plan-column-other", 150.0), ("youth-plan-column-value", 80.0)],
    );
    let rest = (ui.available_height() - 4.0).max(60.0);
    modkit::select_table(ui, files, "youth-plan-log", &columns, &rows, &mut state.plan.log, rest);
}

/// Tab 6, "Comissão da base": the four roles, the month's candidates, hiring and firing.
pub fn tab_staff(s: &mut CareerScreen, state: &mut YouthState, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    let club = state.club;
    if state.plan.candidates.is_none() {
        let career = &mut s.career;
        state.plan.candidates = Some(career.systems.with(&mut career.world, &mut career.runtime, |m| m.youth_staff_candidates()));
    }
    let candidates = state.plan.candidates.clone().unwrap_or_default();
    let world = &s.career.world;
    let entry = youth_plan::club_youth(world, club).cloned().unwrap_or_default();
    let mut fire = None;
    ui.columns(4, |cols| {
        for (i, role) in YouthRole::ALL.iter().enumerate() {
            let hired = entry.hired(*role).cloned();
            let level = hired.as_ref().map_or(0, |x| x.level);
            modkit::item(Some(if hired.is_some() { GOLD_DARK } else { theme::BORDER }), None).show(&mut cols[i], |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(t.text(role_key(*role), None).to_uppercase()).font(theme::bold(11.0)).color(GOLD));
                ui.add_space(4.0);
                match &hired {
                    Some(x) => {
                        ui.label(egui::RichText::new(brasfoot_model::brands::staff(x.name)).font(theme::bold(15.0)).color(Color32::WHITE));
                        ui.label(egui::RichText::new(stars(x.level)).font(theme::regular(12.0)).color(GOLD));
                        ui.label(egui::RichText::new(t.text("youth-staff-since", Some(&args([("salary", format::money_short(t, x.salary)), ("year", x.since.to_string())])))).font(theme::regular(11.0)).color(theme::MUTED));
                    }
                    None => {
                        ui.label(egui::RichText::new(t.text("youth-staff-vacant", None)).font(theme::bold(15.0)).color(theme::MUTED));
                        ui.label(egui::RichText::new(stars(0)).font(theme::regular(12.0)).color(theme::MUTED));
                        ui.label(" ");
                    }
                }
                ui.add_space(6.0);
                // room for three lines, so the buttons of the four cards line up
                ui.vertical(|ui| {
                    ui.set_min_height(44.0);
                    ui.add(egui::Label::new(egui::RichText::new(t.text(&format!("{}-level-{}", role_key(*role), level.clamp(0, 5)), None)).font(theme::regular(11.0)).color(theme::TEXT)).wrap());
                });
                ui.add_space(6.0);
                if let Some(x) = &hired
                    && controls::button(ui, &t.text("youth-staff-fire", None), controls::Kind::Secondary, true).clicked()
                {
                    fire = Some((*role, brasfoot_model::brands::staff(x.name), x.salary * youth_plan::FIRING_SALARIES));
                }
            });
        }
    });
    ui.add_space(10.0);
    let reputation = world.club(club).reputation;
    ui.label(egui::RichText::new(t.text("youth-staff-candidates", Some(&args([("wages", format::money_short(t, youth_plan::wages(world, club)))])))).font(theme::bold(12.0)).color(GOLD));
    ui.add_space(4.0);
    let rows: Vec<Vec<Cell>> = candidates
        .iter()
        .map(|x| {
            let minimum = brasfoot_systems::staff::minimum_reputation(x.level);
            let accepts = if reputation >= minimum { t.text("management-staff-accepts", None) } else { t.text("management-staff-refuses", Some(&args([("reputation", minimum.to_string())]))) };
            vec![Cell::from(t.text(role_key(x.role), None)), Cell::from(brasfoot_model::brands::staff(x.name)), Cell::from(stars(x.level)), Cell::from(format::money_short(t, x.salary)), Cell::from(accepts)]
        })
        .collect();
    let columns = modkit::columns(
        t,
        &[
            ("management-staff-column-role", 210.0),
            ("management-staff-column-name", 220.0),
            ("management-staff-column-level", 100.0),
            ("management-staff-column-salary", 120.0),
            ("management-staff-column-accepts", 180.0),
        ],
    );
    let height = ui.available_height() - 40.0;
    modkit::select_table(ui, files, "youth-staff-candidates", &columns, &rows, &mut state.plan.candidate, height);
    ui.add_space(4.0);
    if controls::button(ui, &t.text("youth-staff-hire", None), controls::Kind::Primary, state.plan.candidate.is_some()).clicked()
        && let Some(i) = state.plan.candidate.filter(|&i| i < candidates.len())
    {
        let x = &candidates[i];
        let text = match entry.hired(x.role) {
            Some(current) => t.text(
                "youth-staff-swap",
                Some(&args([
                    ("current", brasfoot_model::brands::staff(current.name)),
                    ("new", brasfoot_model::brands::staff(x.name)),
                    ("fine", format::money_short(t, current.salary * youth_plan::FIRING_SALARIES)),
                ])),
            ),
            None => t.text("youth-staff-hire-confirm", Some(&args([("name", brasfoot_model::brands::staff(x.name)), ("salary", format::money_short(t, x.salary))]))),
        };
        state.question = Some(modkit::confirm(t.text("youth-tab-staff", None), text));
        state.pending = Some(Pending::HireStaff(i));
    }
    if let Some((role, name, fine)) = fire {
        state.question = Some(modkit::confirm(t.text("youth-tab-staff", None), t.text("youth-staff-fire-confirm", Some(&args([("name", name), ("fine", format::money_short(t, fine))])))));
        state.pending = Some(Pending::FireStaff(role));
    }
}

/// Runs a confirmed hiring or firing.
pub fn run_pending(s: &mut CareerScreen, state: &mut YouthState, t: &Translator, pending: Pending) {
    let career = &mut s.career;
    match pending {
        Pending::HireStaff(i) => {
            let result = career.systems.with(&mut career.world, &mut career.runtime, |m| m.hire_youth_staff(i));
            state.status = Some(match result {
                Ok(()) => (t.text("youth-staff-hired", None), theme::GOOD),
                Err(youth_plan::YouthHireError::Reputation { minimum }) => (t.text("management-staff-refuses", Some(&args([("reputation", minimum.to_string())]))), theme::WARN),
                Err(youth_plan::YouthHireError::Unavailable) => (t.text("youth-staff-unavailable", None), theme::WARN),
            });
            state.plan.candidates = None;
            state.plan.candidate = None;
        }
        Pending::FireStaff(role) => {
            career.systems.with(&mut career.world, &mut career.runtime, |m| m.fire_youth_staff(role));
            state.status = Some((t.text("youth-staff-fired", None), theme::WARN));
        }
        _ => {}
    }
}
