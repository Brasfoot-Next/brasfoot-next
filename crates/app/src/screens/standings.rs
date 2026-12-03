//! Tables (`a.ay`, 833x735): the competition and its stage, the table or the knockout rounds,
//! and on the right the statistics cards or the rounds.

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::{ClubId, MatchId, StageId};
use brasfoot_model::saved::StageKind;
use brasfoot_model::world::World;
use eframe::egui::{self, Color32, Stroke};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::widgets::{self, crest};
use crate::{format, motion, theme, view};
use crate::screens::controls;

pub fn window(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, Color32::BLACK));
    motion::dialog(ctx, "tables", open, egui::vec2(953.0, 735.0), frame, |ui, open| body(s, ui, t, files, open));
}

fn competition_category(world: &World, c: brasfoot_model::ids::CompetitionId) -> usize {
    use brasfoot_model::saved::CompetitionKind;
    if brasfoot_systems::super_mundial::is_super_mundial(world, c) {
        return 1;
    }
    match world.competition(c).class {
        CompetitionKind::NationalLeague
        | CompetitionKind::NationalCup
        | CompetitionKind::NationalSuperCup
        | CompetitionKind::StateChampionship
        | CompetitionKind::RegionalCup
        | CompetitionKind::FriendlyTournament => 0,
        CompetitionKind::ChampionsLeague
        | CompetitionKind::EuropaLeague
        | CompetitionKind::ConferenceLeague
        | CompetitionKind::Libertadores
        | CompetitionKind::CopaSudamericana
        | CompetitionKind::CafChampionsLeague
        | CompetitionKind::AfcChampionsLeague
        | CompetitionKind::ConcacafChampionsCup
        | CompetitionKind::OfcChampionsLeague
        | CompetitionKind::SuperCupE
        | CompetitionKind::SuperCupD
        | CompetitionKind::IntercontinentalCup => 1,
        _ => 2,
    }
}

fn stage_label(world: &World, t: &Translator, comp_id: brasfoot_model::ids::CompetitionId, stages: &[StageId], idx: usize) -> String {
    let comp = world.competition(comp_id);
    let st = stages[idx];
    let stage = world.stage(st);
    match stage.class {
        StageKind::League => {
            if stage.format_code == brasfoot_simulation::champions_2024::LEAGUE_PHASE {
                t.text("tables-stage-league-phase", None)
            } else if comp.main_stage == Some(st) && stage.groups.len() > 1 {
                t.text("tables-stage-groups", None)
            } else {
                t.text("tables-stage", Some(&args([("number", idx + 1)])))
            }
        }
        StageKind::Knockout => {
            if stage.phase_code == brasfoot_simulation::champions_2024::PLAYOFF {
                return t.text("tables-stage-playoff", None);
            }
            let main_pos = comp.main_stage.and_then(|m| stages.iter().position(|&s| s == m));
            if let Some(mp) = main_pos {
                if idx < mp {
                    let prelim_num = stages[..=idx].iter().filter(|&&s| world.stage(s).class == StageKind::Knockout).count();
                    return t.text("tables-stage-preliminary", Some(&args([("number", prelim_num)])));
                }
                return t.text("tables-stage-knockout", None);
            }
            t.text("tables-stage", Some(&args([("number", idx + 1)])))
        }
    }
}

fn stage_started(world: &World, st: StageId) -> bool {
    let stage = world.stage(st);
    match stage.class {
        StageKind::League => stage.groups.iter().any(|g| !g.clubs.is_empty()),
        StageKind::Knockout => stage.rounds.iter().any(|r| !r.first_leg.is_empty()),
    }
}

pub fn default_stage_index(world: &World, comp_id: brasfoot_model::ids::CompetitionId) -> usize {
    let stages = view::stages_of(world, comp_id);
    let comp = world.competition(comp_id);
    if let Some(main) = comp.main_stage
        && let Some(mp) = stages.iter().position(|&s| s == main)
    {
        if let Some(ko_after) = stages.iter().enumerate().skip(mp + 1).rev().find(|&(_, &s)| stage_started(world, s)) {
            return ko_after.0;
        }
        if stage_started(world, main) {
            return mp;
        }
    }
    stages.iter().rposition(|&s| stage_started(world, s)).unwrap_or(0)
}

fn body(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, open: &mut bool) {
    let world = &s.career.world;
    let competitions = view::competitions(world);
    let had_selection = s.standings_competition.is_some_and(|c| competitions.contains(&c));
    let current = s
        .standings_competition
        .filter(|c| competitions.contains(c))
        .or_else(|| view::league_place(world, s.club).map(|(c, _)| c))
        .or_else(|| competitions.first().copied());
    let mut chosen = current;
    let active_cat = current.map(|c| competition_category(world, c)).unwrap_or(0);
    let mut picked_cat = None;

    ui.add_space(12.0);
    // the top bar: the category buttons, the year and the X
    egui::Frame::new()
        .fill(theme::BACKGROUND)
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                for (cat, key) in [
                    (0, "tables-tab-national"),
                    (1, "tables-tab-international"),
                    (2, "tables-tab-national-teams"),
                ] {
                    let has_any = competitions.iter().any(|&c| competition_category(world, c) == cat);
                    if controls::tab(ui, &t.text(key, None), active_cat == cat, has_any, "").clicked() {
                        picked_cat = Some(cat);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::close_button(ui) {
                        *open = false;
                    }
                    ui.add_space(12.0);
                    let year = s.career.runtime.clock.fields(world.today_millis()).year;
                    ui.label(egui::RichText::new(year.to_string()).font(theme::bold(14.0)).color(Color32::WHITE));
                });
            });
        });
    ui.add_space(14.0);
    if let Some(cat) = picked_cat
        && let Some(&first) = competitions.iter().find(|&&c| competition_category(world, c) == cat)
    {
        s.standings_competition = Some(first);
        s.standings_stage = default_stage_index(world, first);
        chosen = Some(first);
    } else if !had_selection && let Some(c) = chosen {
        s.standings_stage = default_stage_index(world, c);
    }
    let Some(current) = chosen else {
        ui.label(t.text("tables-nothing-yet", None));
        return;
    };
    let cat = competition_category(world, current);
    let cat_competitions: Vec<_> = competitions.iter().copied().filter(|&c| competition_category(world, c) == cat).collect();
    let stages = view::stages_of(world, current);
    let mut show_rounds = s.standings_rounds;
    let mut chosen = current;
    let mut stage_index = s.standings_stage.min(stages.len().saturating_sub(1));
    ui.horizontal_top(|ui| {
        ui.add_space(14.0);
        // the left column (610 wide)
        ui.vertical(|ui| {
            ui.set_width(610.0);
            ui.horizontal(|ui| {
                if let Some(c) = widgets::competition_picker(ui, t, files, world, "competition", 290.0, Some(current), widgets::competition_name(t, world, current), &cat_competitions) {
                    chosen = c;
                }
                if stages.len() > 1 {
                    egui::ComboBox::from_id_salt("stage")
                        .width(180.0)
                        .selected_text(stage_label(world, t, current, &stages, stage_index))
                        .show_ui(ui, |ui| {
                            for i in 0..stages.len() {
                                ui.selectable_value(&mut stage_index, i, stage_label(world, t, current, &stages, i));
                            }
                        });
                }
            });
            ui.add_space(14.0);
            egui::ScrollArea::vertical().id_salt("table").max_height(570.0).show(ui, |ui| {
                if let Some(&stage) = stages.get(stage_index) {
                    match world.stage(stage).class {
                        StageKind::League => league(s, ui, t, files, stage),
                        StageKind::Knockout => {
                            let is_prelim = world.competition(current).main_stage.and_then(|m| stages.iter().position(|&st| st == m)).is_some_and(|mp| stage_index < mp);
                            knockout(world, ui, files, t, stage, is_prelim);
                        }
                    }
                } else {
                    ui.label(t.text("tables-nothing-yet", None));
                }
            });
        });
        ui.add_space(14.0);
        // the right column (300 wide): statistics or rounds, and the two tabs
        ui.vertical(|ui| {
            ui.set_width(300.0);
            let league_stage = stages.get(stage_index).filter(|&&st| world.stage(st).class == StageKind::League).copied();
            let rounds = show_rounds && league_stage.is_some();
            egui::ScrollArea::vertical().id_salt("right").max_height(580.0).show(ui, |ui| {
                ui.set_min_height(580.0);
                if rounds {
                    rounds_list(world, &s.career.runtime.clock, ui, t, league_stage.expect("checked"));
                } else {
                    statistics(s, ui, t, files, current);
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if controls::tab(ui, &t.text("tables-tab-statistics", None), !rounds, true, "").clicked() {
                    show_rounds = false;
                }
                if league_stage.is_some() && controls::tab(ui, &t.text("tables-rounds", None), rounds, true, "").clicked() {
                    show_rounds = true;
                }
            });
        });
    });
    s.standings_rounds = show_rounds;
    if chosen != current {
        s.standings_competition = Some(chosen);
        s.standings_stage = default_stage_index(world, chosen);
    } else {
        s.standings_competition = Some(current);
        s.standings_stage = stage_index;
    }
}

struct StageZones {
    bands: Vec<(usize, Color32, String)>,
    relegated: usize,
}

fn country_continental_slots(world: &World, comp: brasfoot_model::ids::CompetitionId, country_id: i32) -> usize {
    let c = world.competition(comp);
    c.country_slots
        .iter()
        .chain(&c.country_slots_yw)
        .filter(|s| s.country == country_id)
        .map(|s| s.slots.max(0) as usize)
        .sum()
}

fn stage_zones(world: &World, t: &Translator, stage: StageId) -> StageZones {
    let s = world.stage(stage);
    if s.format_code == brasfoot_simulation::champions_2024::LEAGUE_PHASE {
        // the Champions League's table of 36: 1st to 8th to the round of 16, 9th to 24th to the
        // play-off, the rest out
        let bands = vec![
            (8, theme::BAND_GREEN, t.text("tables-legend-round-of-16", None)),
            (16, theme::BAND_BLUE, t.text("tables-legend-playoff", None)),
            (12, theme::BAND_RED, t.text("tables-legend-eliminated", None)),
        ];
        return StageZones { bands, relegated: 0 };
    }
    let relegated = brasfoot_simulation::league::relegated_places(world, stage) as usize;
    let Some(comp_id) = s.competition else {
        return StageZones { bands: Vec::new(), relegated };
    };
    let comp = world.competition(comp_id);
    if comp.division > 1 {
        let divisions = comp.country_ref.map(|k| world.country(k).divisions.clone()).unwrap_or_default();
        let promoted = if (comp.division as usize - 2) < divisions.len() {
            world.competition(divisions[comp.division as usize - 2]).relegated as usize
        } else {
            0
        };
        let mut bands = Vec::new();
        if promoted > 0 {
            bands.push((promoted, theme::BAND_GREEN, t.text("tables-legend-promotion", None)));
        }
        return StageZones { bands, relegated };
    }

    let country_id = comp.country_ref.map(|k| world.country(k).country).unwrap_or(-1);
    if country_id < 0 {
        return StageZones { bands: Vec::new(), relegated };
    }
    let info = brasfoot_model::countries::country(country_id);
    let conf = info.map(|c| c.confederation).unwrap_or(-1);
    let level = info.map(|c| c.level).unwrap_or(0);
    let g = &world.game;
    let mut bands = Vec::new();
    let tier1 = [
        g.champions_league,
        g.libertadores,
        g.caf_champions_league,
        g.afc_champions_league,
        g.concacaf_champions_cup,
        g.ofc_champions_league,
    ];
    for c in tier1.into_iter().flatten() {
        let mut slots = country_continental_slots(world, c, country_id);
        if slots == 0 {
            let matches_conf = matches!(
                (world.competition(c).class, conf),
                (brasfoot_model::saved::CompetitionKind::ChampionsLeague, 0)
                    | (brasfoot_model::saved::CompetitionKind::Libertadores, 1)
                    | (brasfoot_model::saved::CompetitionKind::CafChampionsLeague, 2)
                    | (brasfoot_model::saved::CompetitionKind::AfcChampionsLeague, 3)
                    | (brasfoot_model::saved::CompetitionKind::ConcacafChampionsCup, 4)
                    | (brasfoot_model::saved::CompetitionKind::OfcChampionsLeague, 5)
            );
            if matches_conf {
                slots = match conf {
                    0 => match level {
                        20.. => 4,
                        19 => 3,
                        18 => 2,
                        _ => 1,
                    },
                    1 => match country_id {
                        29 => 6,
                        11 => 5,
                        _ if level >= 18 => 4,
                        _ => 2,
                    },
                    _ => if level >= 18 { 2 } else { 1 },
                };
            }
        }
        if slots > 0 {
            bands.push((slots, theme::BAND_BLUE, widgets::competition_name(t, world, c)));
            break;
        }
    }
    for c in [g.europa_league, g.copa_sudamericana].into_iter().flatten() {
        let mut slots = country_continental_slots(world, c, country_id);
        if slots == 0 {
            let matches_conf = matches!(
                (world.competition(c).class, conf),
                (brasfoot_model::saved::CompetitionKind::EuropaLeague, 0)
                    | (brasfoot_model::saved::CompetitionKind::CopaSudamericana, 1)
            );
            if matches_conf {
                slots = match conf {
                    0 => if level >= 19 { 2 } else { 1 },
                    1 => if country_id == 29 || country_id == 11 { 6 } else { 4 },
                    _ => 0,
                };
            }
        }
        if slots > 0 {
            bands.push((slots, theme::BAND_YELLOW, widgets::competition_name(t, world, c)));
            break;
        }
    }
    if let Some(c) = g.conference_league {
        let mut slots = country_continental_slots(world, c, country_id);
        if slots == 0 && conf == 0 {
            slots = 1;
        }
        if slots > 0 {
            bands.push((slots, theme::BAND_GREEN, widgets::competition_name(t, world, c)));
        }
    }
    StageZones { bands, relegated }
}

/// The row band of a club (`components.e.td()`): continental/promotion, relegation or neutral.
fn band(zones: &StageZones, index: usize, count: usize) -> Color32 {
    let mut end = 0;
    for &(slots, color, _) in &zones.bands {
        end += slots;
        if index < end {
            return color;
        }
    }
    if zones.relegated > 0 && index >= count.saturating_sub(zones.relegated) {
        theme::BAND_RED
    } else {
        theme::BAND_NEUTRAL
    }
}

fn league(s: &CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, stage: StageId) {
    let world = &s.career.world;
    let groups = view::standings(world, stage);
    let zones = stage_zones(world, t, stage);
    let columns = ["tables-column-points", "tables-column-games", "tables-column-wins", "tables-column-draws", "tables-column-losses", "tables-column-for", "tables-column-against", "tables-column-difference"];
    let xs = [188.0, 218.0, 248.0, 278.0, 308.0, 342.0, 376.0, 410.0];
    // not in the game: the last five results of each club, the latest on the right
    let form_x = 450.0;
    let table_width = 566.0;
    let form = recent_form(world, stage);
    ui.spacing_mut().item_spacing.y = 0.0;
    for (g, rows) in groups.iter().enumerate() {
        // `components.aw`: the group's header
        let (rect, _) = ui.allocate_exact_size(egui::vec2(table_width, 24.0), egui::Sense::hover());
        ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(rect.left() + 186.0, rect.top()), rect.max), 0.0, theme::HEADER);
        if groups.len() > 1 {
            ui.painter().text(rect.left_center() + egui::vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, t.text("tables-group-letter", Some(&args([("letter", ((b'A' + g as u8) as char).to_string())]))), theme::bold(12.0), theme::TEXT);
        }
        for (i, key) in columns.iter().enumerate() {
            ui.painter().text(egui::pos2(rect.left() + xs[i] + 15.0, rect.center().y), egui::Align2::CENTER_CENTER, t.text(key, None), theme::bold(12.0), theme::TEXT);
        }
        ui.painter().text(egui::pos2(rect.left() + form_x + 56.0, rect.center().y), egui::Align2::CENTER_CENTER, t.text("tables-column-last-five", None), theme::bold(12.0), theme::TEXT);
        let n = rows.len();
        for (i, r) in rows.iter().enumerate() {
            // `components.au`: a table row
            let (rect, response) = ui.allocate_exact_size(egui::vec2(table_width, 25.0), egui::Sense::hover());
            let hover = motion::toward(ui.ctx(), response.id, response.hovered(), motion::HOVER);
            let p = ui.painter();
            let tied = i > 0 && rows[i - 1].numbers[0] == r.numbers[0] && rows[i - 1].numbers[2] == r.numbers[2] && rows[i - 1].numbers[7] == r.numbers[7] && rows[i - 1].numbers[5] == r.numbers[5];
            if !tied {
                p.text(egui::pos2(rect.left() + 10.0, rect.center().y), egui::Align2::CENTER_CENTER, (i + 1).to_string(), theme::regular(12.0), theme::TEXT);
            }
            let band_color = if groups.len() == 1 { band(&zones, i, n) } else { theme::BAND_NEUTRAL };
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(rect.left() + 25.0, rect.top()), egui::vec2(5.0, rect.height() - 1.0)), 0.0, band_color);
            let name_rect = egui::Rect::from_min_max(egui::pos2(rect.left() + 32.0, rect.top()), egui::pos2(rect.left() + 186.0, rect.bottom() - 1.0));
            p.rect_filled(name_rect, 0.0, motion::mix(theme::CARD, theme::CARD_HOVER, hover));
            let numbers_rect = egui::Rect::from_min_max(egui::pos2(rect.left() + 186.0, rect.top()), egui::pos2(rect.right(), rect.bottom() - 1.0));
            p.rect_filled(numbers_rect, 0.0, motion::mix(theme::PANEL_HIGH, theme::CARD_HOVER, hover));
            let mut x = name_rect.left() + 4.0;
            if widgets::paint_club_badge(ui, files, world, r.club, egui::Rect::from_min_size(egui::pos2(x, rect.top() + 2.5), egui::vec2(20.0, 20.0))) {
                x += 24.0;
            }
            let p = ui.painter();
            let club_label = widgets::club_name(t, world, r.club);
            let name = widgets::fit_text(p, &club_label, theme::bold(12.0), name_rect.right() - x - 4.0);
            p.text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, name, theme::bold(12.0), theme::TEXT);
            for (k, v) in r.numbers.iter().enumerate() {
                p.text(egui::pos2(rect.left() + xs[k] + 15.0, rect.center().y), egui::Align2::CENTER_CENTER, v.to_string(), theme::bold(12.0), theme::TEXT);
            }
            if let Some(results) = form.get(&r.club) {
                let count = results.len();
                for (k, &result) in results.iter().enumerate() {
                    let center = egui::pos2(rect.left() + form_x + 12.0 + (5 - count + k) as f32 * 22.0, rect.center().y);
                    paint_result(p, center, result, k + 1 == count);
                }
            }
        }
        if groups.len() == 1 && (!zones.bands.is_empty() || zones.relegated > 0) {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 4.0);
                for &(_, color, ref label) in &zones.bands {
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().rect_filled(dot, 2.0, color);
                    ui.label(egui::RichText::new(label).font(theme::regular(11.0)).color(theme::MUTED));
                }
                if zones.relegated > 0 {
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().rect_filled(dot, 2.0, theme::BAND_RED);
                    ui.label(egui::RichText::new(t.text("tables-legend-relegation", None)).font(theme::regular(11.0)).color(theme::MUTED));
                }
            });
        }
        ui.add_space(16.0);
    }
}

fn knockout(world: &World, ui: &mut egui::Ui, files: &GameFiles, t: &Translator, stage: StageId, is_prelim: bool) {
    let rounds = view::knockout_rounds(world, stage);
    let total = rounds.len();
    for (i, round) in rounds.iter().enumerate().rev() {
        // `components.ax`: the round's header
        let (rect, _) = ui.allocate_exact_size(egui::vec2(470.0, 25.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 0.0, theme::HEADER);
        let title = if !is_prelim && total > 1 {
            match round.len() {
                1 => t.text("tables-round-final", None),
                2 => t.text("tables-round-semi", None),
                4 => t.text("tables-round-quarter", None),
                8 => t.text("tables-round-round16", None),
                _ => t.text("tables-knockout-round", Some(&args([("number", i + 1)]))),
            }
        } else {
            t.text("tables-knockout-round", Some(&args([("number", i + 1)])))
        };
        ui.painter().text(rect.left_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, title, theme::bold(12.0), Color32::from_rgb(0xef, 0xef, 0xef));
        for &(first, second) in round {
            let h = if second.is_some() { 55.0 } else { 30.0 };
            let (rect, _) = ui.allocate_exact_size(egui::vec2(470.0, h), egui::Sense::hover());
            ui.painter().rect_filled(rect.shrink2(egui::vec2(0.0, 1.0)), 0.0, theme::CARD);
            tie_line(world, ui, files, t, egui::Rect::from_min_size(rect.min, egui::vec2(470.0, 27.0)), first);
            if let Some(second) = second {
                tie_line(world, ui, files, t, egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 27.0), egui::vec2(470.0, 27.0)), second);
            }
        }
        ui.add_space(8.0);
    }
}

/// `components.av`: one leg, the winner in bold, penalties after the score.
fn tie_line(world: &World, ui: &mut egui::Ui, files: &GameFiles, t: &Translator, rect: egui::Rect, m: MatchId) {
    let g = world.game_match(m);
    let side = |c: Option<ClubId>| c.map(|c| widgets::club_name(t, world, c)).unwrap_or_default();
    let winner = g.winner.or(if g.home_goals > g.away_goals { g.home } else if g.away_goals > g.home_goals { g.away } else { None });
    let font = |c: Option<ClubId>| if g.played && winner == c && c.is_some() { theme::bold(12.0) } else { theme::regular(12.0) };
    let p = ui.painter();
    // each name between its crest (24) and the score (40 from the center)
    let room = rect.width() / 2.0 - 40.0 - 28.0;
    p.text(egui::pos2(rect.center().x - 40.0, rect.center().y), egui::Align2::RIGHT_CENTER, widgets::fit_text(p, &side(g.home), font(g.home), room), font(g.home), theme::TEXT);
    let mut score = widgets::score(world, m);
    if let [p0, p1] = g.penalty_shootout[..]
        && p0 >= 0
        && p1 >= 0
    {
        score = format!("{score} P:{p0}-{p1}");
    }
    p.text(rect.center(), egui::Align2::CENTER_CENTER, score, theme::bold(12.0), theme::TEXT);
    p.text(egui::pos2(rect.center().x + 40.0, rect.center().y), egui::Align2::LEFT_CENTER, widgets::fit_text(p, &side(g.away), font(g.away), room), font(g.away), theme::TEXT);
    for (c, x) in [(g.home, rect.left() + 4.0), (g.away, rect.right() - 24.0)] {
        if let Some(c) = c {
            widgets::paint_club_badge(ui, files, world, c, egui::Rect::from_min_size(egui::pos2(x, rect.top() + 3.0), egui::vec2(20.0, 20.0)));
        }
    }
}

fn card_rows(world: &World, ui: &mut egui::Ui, files: &GameFiles, rows: &[(Option<ClubId>, String, String, String)], empty: &str) {
    for i in 0..5 {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 0.0, theme::CARD);
        match rows.get(i) {
            Some((club, name, a, b)) => {
                let mut left = rect.left() + 6.0;
                if let Some(c) = *club
                    && widgets::paint_club_badge(ui, files, world, c, egui::Rect::from_center_size(egui::pos2(left + 9.0, rect.center().y), egui::vec2(18.0, 18.0)))
                {
                    left += 22.0;
                }
                let p = ui.painter();
                let label = widgets::fit_text(p, name, theme::bold(11.0), (rect.right() - 72.0 - left).max(40.0));
                p.text(egui::pos2(left, rect.center().y), egui::Align2::LEFT_CENTER, label, theme::bold(11.0), theme::TEXT);
                p.text(egui::pos2(rect.right() - 54.0, rect.center().y), egui::Align2::CENTER_CENTER, a, theme::bold(12.0), theme::TEXT);
                p.text(egui::pos2(rect.right() - 18.0, rect.center().y), egui::Align2::CENTER_CENTER, b, theme::bold(12.0), theme::TEXT);
            }
            None => {
                ui.painter().text(rect.left_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, empty, theme::bold(11.0), theme::TEXT);
            }
        }
    }
}

fn statistics(s: &CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, c: brasfoot_model::ids::CompetitionId) {
    let world = &s.career.world;
    let empty = t.text("tables-not-defined", None);
    let owner = |p: brasfoot_model::ids::PlayerId| {
        let x = world.player(p);
        let club = x.club.map(|c| world.club(c).name.clone()).unwrap_or_default();
        (x.club, format!("{} ({club})", x.name))
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    theme::header_strip(ui, &t.text("tables-top-scorers", None), &[&t.text("tables-goals", None), &t.text("tables-games", None)]);
    let scorers: Vec<(Option<ClubId>, String, String, String)> = view::top_scorers(world, c, 5)
        .into_iter()
        .map(|(p, g, j)| {
            let (club, text) = owner(p);
            (club, text, g.to_string(), j.to_string())
        })
        .collect();
    card_rows(world, ui, files, &scorers, &empty);
    ui.add_space(10.0);
    theme::header_strip(ui, &t.text("tables-best-ratings", None), &[&t.text("tables-rating", None), &t.text("tables-games", None)]);
    let ratings: Vec<(Option<ClubId>, String, String, String)> = view::best_ratings(world, c)
        .into_iter()
        .map(|(p, r, j)| {
            let x = world.player(p);
            let (club, text) = owner(p);
            (club, format!("{} - {}", widgets::position_short(t, x.position), text), format::rating_two(t, r), j.to_string())
        })
        .collect();
    card_rows(world, ui, files, &ratings, &empty);
    ui.add_space(10.0);
    theme::header_strip(ui, &t.text("tables-history", None), &[]);
    let h = view::competition_history(world, c);
    let mut lines: Vec<(String, String)> = Vec::new();
    let average = if h.games > 0 { format::rating_two(t, h.goals as f64 / h.games as f64) } else { "--".into() };
    lines.push((t.text("tables-goal-average", None), t.text("tables-goal-average-value", Some(&args([("average", average), ("goals", h.goals.to_string()), ("games", h.games.to_string())])))));
    let biggest = h.biggest_win.map(|m| {
        let g = world.game_match(m);
        let name = |c: Option<ClubId>| c.map(|c| widgets::club_name(t, world, c)).unwrap_or_default();
        format!("{} {} x {} {}", name(g.home), g.home_goals, g.away_goals, name(g.away))
    });
    lines.push((t.text("tables-biggest-win", None), biggest.unwrap_or_else(|| t.text("tables-no-big-win", None))));
    lines.push((t.text("tables-last-champion", None), h.last_champion.map(|c| widgets::club_name(t, world, c)).unwrap_or_else(|| empty.clone())));
    let winners = if h.most_titles.is_empty() { empty.clone() } else { h.most_titles.iter().map(|(c, n)| format!("{} ({n})", widgets::club_name(t, world, *c))).collect::<Vec<_>>().join("\n") };
    lines.push((t.text("tables-most-titles", None), winners));
    egui::Frame::new().fill(theme::CARD).inner_margin(5).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        // the values wrap inside the column instead of widening it past the window
        let label_width = lines
            .iter()
            .map(|(label, _)| ui.fonts_mut(|f| f.layout_no_wrap(label.clone(), theme::bold(11.0), Color32::WHITE).size().x))
            .fold(0.0, f32::max);
        let value_width = (ui.available_width() - label_width - 8.0).max(60.0);
        egui::Grid::new("history").num_columns(2).spacing([8.0, 10.0]).show(ui, |ui| {
            for (label, value) in lines {
                ui.allocate_ui(egui::vec2(label_width, 0.0), |ui| {
                    ui.label(egui::RichText::new(label).font(theme::bold(11.0)));
                });
                ui.allocate_ui(egui::vec2(value_width, 0.0), |ui| {
                    ui.set_max_width(value_width);
                    ui.add(egui::Label::new(egui::RichText::new(value).font(theme::regular(11.0))).wrap());
                });
                ui.end_row();
            }
        });
        if let Some(c) = h.last_champion {
            crest(ui, files, world, c, 40.0);
        }
    });
}

fn rounds_list(world: &World, clock: &brasfoot_model::clock::Clock, ui: &mut egui::Ui, t: &Translator, stage: StageId) {
    let rounds = view::league_rounds(world, stage);
    let kickoffs = crate::kickoff::Kickoffs::new(world);
    for (i, round) in rounds.iter().enumerate() {
        ui.label(egui::RichText::new(t.text("tables-round", Some(&args([("number", i + 1)])))).font(theme::bold(12.0)));
        for &m in round {
            let g = world.game_match(m);
            let name = |c: Option<ClubId>| c.map(|c| widgets::club_name(t, world, c)).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.add_sized([120.0, 20.0], egui::Label::new(egui::RichText::new(name(g.home)).font(theme::regular(11.0))).halign(egui::Align::Max).truncate());
                ui.add_sized([30.0, 20.0], egui::Label::new(egui::RichText::new(if g.played { format!("{}x{}", g.home_goals, g.away_goals) } else { "x".into() }).font(theme::bold(11.0))));
                ui.add_sized([120.0, 20.0], egui::Label::new(egui::RichText::new(name(g.away)).font(theme::regular(11.0))).truncate());
                // not in the game: the kick-off slot
                if let (Some(k), Some(day)) = (kickoffs.of(world, clock, m), world.game.days.get(g.day.max(0) as usize)) {
                    ui.label(egui::RichText::new(crate::format::kickoff(t, clock, day.date, k)).font(theme::regular(10.0)).color(theme::MUTED));
                }
            });
        }
        ui.add_space(8.0);
    }
}

/// A club's result in a match: won, drawn or lost.
#[derive(Clone, Copy, PartialEq)]
enum MatchResult {
    Won,
    Drawn,
    Lost,
}

/// The last five results of each club in the stage, oldest first (not in the game).
fn recent_form(world: &World, stage: StageId) -> std::collections::HashMap<ClubId, Vec<MatchResult>> {
    let mut out: std::collections::HashMap<ClubId, Vec<MatchResult>> = std::collections::HashMap::new();
    for round in view::league_rounds(world, stage) {
        for m in round {
            let g = world.game_match(m);
            let (Some(home), Some(away)) = (g.home, g.away) else { continue };
            if !g.played {
                continue;
            }
            let (h, a) = match g.home_goals.cmp(&g.away_goals) {
                std::cmp::Ordering::Greater => (MatchResult::Won, MatchResult::Lost),
                std::cmp::Ordering::Less => (MatchResult::Lost, MatchResult::Won),
                std::cmp::Ordering::Equal => (MatchResult::Drawn, MatchResult::Drawn),
            };
            out.entry(home).or_default().push(h);
            out.entry(away).or_default().push(a);
        }
    }
    for list in out.values_mut() {
        let skip = list.len().saturating_sub(5);
        list.drain(..skip);
    }
    out
}

/// A result's dot: green with a tick, grey with a dash, red with a cross; the latest ringed.
fn paint_result(p: &egui::Painter, center: egui::Pos2, result: MatchResult, latest: bool) {
    let color = match result {
        MatchResult::Won => theme::GOOD,
        MatchResult::Drawn => theme::MUTED,
        MatchResult::Lost => theme::BAD,
    };
    let radius = 7.5;
    p.circle_filled(center, radius, color);
    if latest {
        p.circle_stroke(center, radius + 2.0, egui::Stroke::new(1.5, color));
    }
    let stroke = egui::Stroke::new(1.8, egui::Color32::WHITE);
    match result {
        MatchResult::Won => {
            p.line(vec![center + egui::vec2(-3.5, 0.0), center + egui::vec2(-1.0, 2.5), center + egui::vec2(3.5, -2.5)], stroke);
        }
        MatchResult::Drawn => {
            p.line_segment([center + egui::vec2(-3.0, 0.0), center + egui::vec2(3.0, 0.0)], stroke);
        }
        MatchResult::Lost => {
            p.line_segment([center + egui::vec2(-2.8, -2.8), center + egui::vec2(2.8, 2.8)], stroke);
            p.line_segment([center + egui::vec2(-2.8, 2.8), center + egui::vec2(2.8, -2.8)], stroke);
        }
    }
}
