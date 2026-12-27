//! The awards window (`bfmod.CerimoniaDialog`): the season's Ballon d'Or and the other awards,
//! the team of the year, the winners of every season, the clubs' history and the Hall of Fame.
//! It opens by itself when a season ends (`BolaDeOuro.fimDeTemporada`, button "Continuar") and
//! from the toolbar's "Prêmios" (`BolaDeOuro.mostrarHistorico`, on the winners).

use std::collections::HashMap;

use brasfoot_i18n::{Translator, args, labels};
use brasfoot_model::ids::ClubId;
use brasfoot_model::mods::{AwardExtra, AwardKind, ClubSeason, Idol, RecordKind, TeamSlot};
use brasfoot_model::world::World;
use brasfoot_systems::academy::YouthLabel;
use brasfoot_systems::awards::coaches::{self, CoachCandidate};
use brasfoot_systems::awards::season::{Candidate, Season};
use brasfoot_systems::awards::{club_coefficient, clubs, hall_of_fame, history};
use brasfoot_systems::config::ModConfig;
use brasfoot_systems::economy::year as economy_year;
use brasfoot_systems::super_mundial;
use eframe::egui::{self, Color32, Stroke, pos2, vec2};

use crate::game_files::GameFiles;
use crate::screens::career::CareerScreen;
use crate::screens::controls;
use crate::screens::modkit::{Cell, GOLD, GOLD_DARK, table};
use crate::screens::widgets;
use crate::{format, motion, theme};

/// `LARGURA`, `ALTURA`
const SIZE: egui::Vec2 = vec2(948.0, 668.0);
/// The header's gradient starts in this dark gold.
const HEADER_GOLD: Color32 = Color32::from_rgb(48, 38, 12);

/// The tabs, in their order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    BallonDor,
    GoldenShoe,
    GoldenGlove,
    GoldenBoy,
    Coach,
    TeamOfTheYear,
    Winners,
    Clubs,
    HallOfFame,
    SuperMundial,
}

const TABS: [(Tab, &str); 10] = [
    (Tab::BallonDor, "awards-ceremony-tab-ballon-dor"),
    (Tab::GoldenShoe, "awards-ceremony-tab-golden-shoe"),
    (Tab::GoldenGlove, "awards-ceremony-tab-golden-glove"),
    (Tab::GoldenBoy, "awards-ceremony-tab-golden-boy"),
    (Tab::Coach, "awards-ceremony-tab-coach"),
    (Tab::TeamOfTheYear, "awards-ceremony-tab-team-of-year"),
    (Tab::Winners, "awards-ceremony-tab-winners"),
    (Tab::Clubs, "awards-ceremony-tab-clubs"),
    (Tab::HallOfFame, "awards-ceremony-tab-hall-of-fame"),
    (Tab::SuperMundial, "awards-ceremony-tab-super-world-cup"),
];

/// The Hall of Fame's tabs.
const HALL_TABS: [&str; 8] = [
    "awards-ceremony-hall-tab-gallery",
    "awards-ceremony-hall-tab-scorers",
    "awards-ceremony-hall-tab-legends",
    "awards-ceremony-hall-tab-records",
    "awards-ceremony-hall-tab-gems",
    "awards-ceremony-hall-tab-squads",
    "awards-ceremony-hall-tab-greatest-clubs",
    "awards-ceremony-hall-tab-best-teams",
];
const HALL_TABS_PORTED: usize = 8;
/// The Hall of Fame's tabs that are not the mod's: the greatest clubs and the best teams.
const HALL_TAB_SQUADS: usize = 5;
const HALL_TAB_GREATEST: usize = 6;
const HALL_TAB_BEST_TEAMS: usize = 7;
/// Rows of the two all-time rankings, the human club's always added.
const RANKING_ROWS: usize = 100;

/// What the Clubes tab shows: the human coach's career or a club.
#[derive(Clone, Copy, PartialEq)]
enum ClubsChoice {
    Career,
    Club(ClubId),
}

pub struct AwardsState {
    season: Season,
    coaches: Vec<CoachCandidate>,
    /// Opened at the season's end: the button says "Continuar".
    announcing: bool,
    tab: Tab,
    hall_tab: usize,
    /// The season of the team of the year: None for the one shown.
    team_year: Option<i32>,
    clubs: Option<ClubsChoice>,
    super_mundial_tab: usize,
    super_mundial_conf: usize,
    hall_cache: Option<(usize, Vec<Vec<Cell>>)>,
}

impl AwardsState {
    /// `CerimoniaDialog.mostrar(owner, t, anuncio, aba)`
    pub fn new(world: &World, season: Season, announcing: bool, tab: Tab) -> Self {
        let coaches = coaches::ranking(world, &season);
        AwardsState {
            season,
            coaches,
            announcing,
            tab,
            hall_tab: 0,
            team_year: None,
            clubs: None,
            super_mundial_tab: 0,
            super_mundial_conf: 0,
            hall_cache: None,
        }
    }

    /// The tab and the Hall of Fame's tab by their index.
    pub fn select(&mut self, tab: usize, hall_tab: usize) {
        self.tab = TABS.get(tab).map_or(self.tab, |t| t.0);
        self.hall_tab = hall_tab.min(HALL_TABS_PORTED - 1);
    }
}

pub fn window(s: &mut CareerScreen, state: &mut AwardsState, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    let frame = egui::Frame::new().fill(theme::PANEL);
    let world = &s.career.world;
    motion::dialog(ctx, "awards", open, SIZE, frame, |ui, open| {
        header(ui, t, files, world, state);
        ui.scope(|ui| {
            ui.add_space(10.0);
            tabs(ui, t, state);
            ui.add_space(8.0);
            let body = (ui.available_height() - 52.0).max(0.0);
            ui.allocate_ui(vec2(ui.available_width(), body), |ui| {
                ui.set_min_height(body);
                match state.tab {
                    Tab::BallonDor => {
                        let rows = ballon_rows(t, world, &state.season.ballon_dor(30));
                        table(ui, files, "awards-ballon", &columns(t, BALLON_COLUMNS), &rows, true);
                    }
                    Tab::GoldenShoe => {
                        let rows = shoe_rows(t, world, &state.season.golden_shoe(20));
                        table(ui, files, "awards-shoe", &columns(t, SHOE_COLUMNS), &rows, true);
                    }
                    Tab::GoldenGlove => {
                        let rows = glove_rows(t, world, &state.season.golden_glove(world, 15));
                        table(ui, files, "awards-glove", &columns(t, GLOVE_COLUMNS), &rows, true);
                    }
                    Tab::GoldenBoy => {
                        let rows = ballon_rows(t, world, &state.season.golden_boy(15));
                        table(ui, files, "awards-golden-boy", &columns(t, BALLON_COLUMNS), &rows, true);
                    }
                    Tab::Coach => coach_tab(ui, t, files, world, state),
                    Tab::TeamOfTheYear => team_tab(ui, t, files, world, state),
                    Tab::Winners => {
                        let rows = winners_rows(t, world);
                        table(ui, files, "awards-winners", &columns(t, WINNERS_COLUMNS), &rows, false);
                    }
                    Tab::Clubs => clubs_tab(ui, t, files, world, state),
                    Tab::HallOfFame => hall_tab(ui, t, files, world, &s.career.systems.config, state),
                    Tab::SuperMundial => super_mundial_tab(ui, t, files, world, state),
                }
            });
            // the bottom bar: Continuar or Fechar on the right
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let key = if state.announcing { "awards-ceremony-button-continue" } else { "awards-ceremony-button-close" };
                if controls::button(ui, &t.text(key, None), controls::Kind::Primary, true).clicked() {
                    *open = false;
                }
            });
        });
        if ui.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)) {
            *open = false;
        }
    });
}

/// `cabecalho(Temporada, boolean)`: the Ballon d'Or of the season, the other winners below.
fn header(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, state: &AwardsState) {
    let season = &state.season;
    // the band goes over the dialog's margin, up to its edges
    let margin = f32::from(motion::DIALOG_MARGIN);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 176.0 - margin), egui::Sense::hover());
    let rect = egui::Rect::from_min_max(rect.min - vec2(margin, margin), rect.max + vec2(margin, 0.0));
    let painter = ui.painter();
    // the gradient from the dark gold to the background, a gold line at the bottom
    let mut mesh = egui::Mesh::default();
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), HEADER_GOLD);
    mesh.colored_vertex(rect.right_top(), theme::PANEL);
    mesh.colored_vertex(rect.right_bottom(), theme::PANEL);
    mesh.colored_vertex(rect.left_bottom(), motion::mix(HEADER_GOLD, theme::PANEL, 0.5));
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
    painter.add(egui::Shape::mesh(mesh));
    painter.rect_filled(egui::Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.right_bottom()), 0.0, GOLD_DARK);
    let ball = egui::Rect::from_min_size(rect.min + vec2(margin, 26.0), vec2(120.0, 120.0));
    widgets::paint_jar_image(ui, files, "aicons/bolaouro.png", ball);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(pos2(ball.right() + 18.0, rect.top() + 14.0), rect.right_bottom() - vec2(margin, 14.0))));
    let ui = &mut child;
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.label(egui::RichText::new(t.text("awards-ceremony-header-title", Some(&args([("year", season.year.to_string())])))).font(theme::bold(15.0)).color(GOLD));
    let subtitle = if state.announcing { "awards-ceremony-header-announce" } else { "awards-ceremony-header-leader" };
    ui.label(egui::RichText::new(t.text(subtitle, None)).font(theme::regular(12.0)).color(theme::MUTED));
    let Some(v) = season.ballon_dor(1).into_iter().next() else {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(t.text("awards-ceremony-header-nobody", None)).font(theme::regular(13.0)).color(theme::TEXT));
        return;
    };
    let p = world.player(v.player);
    ui.label(egui::RichText::new(&p.name).font(theme::bold(28.0)).color(Color32::WHITE));
    ui.horizontal(|ui| {
        widgets::flag(ui, files, p.country, 18.0);
        ui.add_space(4.0);
        let line = args([("club", club_name(t, world, v)), ("position", widgets::position_name(t, p.position)), ("age", v.age.to_string())]);
        ui.label(egui::RichText::new(t.text("awards-ceremony-header-club-line", Some(&line))).font(theme::regular(14.0)).color(theme::TEXT));
    });
    let stats = args([
        ("games", v.games.to_string()),
        ("goals", v.goals.to_string()),
        ("assists", v.assists.to_string()),
        ("rating", format::rating_two(t, v.rating)),
    ]);
    ui.label(egui::RichText::new(t.text("awards-ceremony-header-stats", Some(&stats))).font(theme::bold(13.0)).color(GOLD));
    let mut others = Vec::new();
    if let Some(c) = season.golden_shoe(1).first() {
        others.push(t.text("awards-ceremony-header-golden-shoe", Some(&args([("player", world.player(c.player).name.clone()), ("goals", c.goals.to_string())]))));
    }
    if let Some(c) = season.golden_glove(world, 1).first() {
        others.push(t.text("awards-ceremony-header-golden-glove", Some(&args([("player", world.player(c.player).name.clone())]))));
    }
    if let Some(c) = season.golden_boy(1).first() {
        others.push(t.text("awards-ceremony-header-golden-boy", Some(&args([("player", world.player(c.player).name.clone())]))));
    }
    if let Some(c) = state.coaches.first() {
        others.push(t.text("awards-ceremony-header-coach", Some(&args([("name", world.coach(c.coach).name.clone())]))));
    }
    if !others.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(others.join("   ·   ")).font(theme::regular(12.0)).color(theme::MUTED)).wrap());
    }
}

/// The tab strip: the selected tab in gold.
fn tabs(ui: &mut egui::Ui, t: &Translator, state: &mut AwardsState) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (tab, key) in TABS {
            if controls::tab(ui, &t.text(key, None), state.tab == tab, true, "").clicked() {
                state.tab = tab;
            }
        }
    });
}


/// A table column: its title's key and the original's preferred width.
type ColumnSpec = (&'static str, f32);

const BALLON_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-rank", 34.0),
    ("awards-ceremony-column-player", 210.0),
    ("awards-ceremony-column-position", 90.0),
    ("awards-ceremony-column-age", 50.0),
    ("awards-ceremony-column-club", 190.0),
    ("awards-ceremony-column-games-short", 40.0),
    ("awards-ceremony-column-goals-short", 40.0),
    ("awards-ceremony-column-assists-short", 40.0),
    ("awards-ceremony-column-rating", 55.0),
    ("awards-ceremony-column-points", 60.0),
];
const SHOE_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-rank", 34.0),
    ("awards-ceremony-column-player", 230.0),
    ("awards-ceremony-column-age", 50.0),
    ("awards-ceremony-column-club", 210.0),
    ("awards-ceremony-column-league-weight", 90.0),
    ("awards-ceremony-column-games-short", 45.0),
    ("awards-ceremony-column-goals", 50.0),
    ("awards-ceremony-column-points", 70.0),
];
const GLOVE_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-rank", 34.0),
    ("awards-ceremony-column-player", 250.0),
    ("awards-ceremony-column-age", 50.0),
    ("awards-ceremony-column-club", 250.0),
    ("awards-ceremony-column-games-short", 45.0),
    ("awards-ceremony-column-rating", 60.0),
    ("awards-ceremony-column-points", 60.0),
];
const COACH_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-rank", 34.0),
    ("awards-ceremony-column-coach", 190.0),
    ("awards-ceremony-column-club", 170.0),
    ("awards-ceremony-column-campaign", 190.0),
    ("awards-ceremony-column-finish", 45.0),
    ("awards-ceremony-column-expected", 65.0),
    ("awards-ceremony-column-titles", 200.0),
    ("awards-ceremony-column-points", 55.0),
];
const WINNERS_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-year", 45.0),
    ("awards-ceremony-column-winner-ballon-dor", 180.0),
    ("awards-ceremony-column-winner-golden-shoe", 180.0),
    ("awards-ceremony-column-winner-golden-glove", 170.0),
    ("awards-ceremony-column-winner-golden-boy", 170.0),
    ("awards-ceremony-column-winner-coach", 180.0),
];
const CLUB_HISTORY_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-year", 50.0),
    ("awards-ceremony-column-league", 180.0),
    ("awards-ceremony-column-finish", 45.0),
    ("awards-ceremony-column-titles", 290.0),
    ("awards-ceremony-column-top-scorer", 180.0),
    ("awards-ceremony-column-coach", 160.0),
];
const CAREER_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-year", 50.0),
    ("awards-ceremony-column-club", 190.0),
    ("awards-ceremony-column-league", 180.0),
    ("awards-ceremony-column-finish", 45.0),
    ("awards-ceremony-column-titles", 260.0),
    ("awards-ceremony-column-top-scorer", 180.0),
];
const GALLERY_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-player", 240.0),
    ("awards-ceremony-column-balls", 60.0),
    ("awards-ceremony-column-boots", 75.0),
    ("awards-ceremony-column-gloves", 60.0),
    ("awards-ceremony-column-golden-boys", 90.0),
    ("awards-ceremony-column-teams-of-year", 70.0),
    ("awards-ceremony-column-status", 230.0),
];
const SCORERS_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-rank", 34.0),
    ("awards-ceremony-column-player", 220.0),
    ("awards-ceremony-column-position", 80.0),
    ("awards-ceremony-column-games-short", 50.0),
    ("awards-ceremony-column-goals", 55.0),
    ("awards-ceremony-column-assists-short", 50.0),
    ("awards-ceremony-column-goals-per-game", 70.0),
    ("awards-ceremony-column-status", 230.0),
];
const LEGENDS_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-player", 200.0),
    ("awards-ceremony-column-position", 75.0),
    ("awards-ceremony-column-retired-year", 70.0),
    ("awards-ceremony-column-last-club", 170.0),
    ("awards-ceremony-column-games-short", 45.0),
    ("awards-ceremony-column-goals-short", 45.0),
    ("awards-ceremony-column-assists-short", 45.0),
    ("awards-ceremony-column-rating", 50.0),
    ("awards-ceremony-column-awards", 200.0),
];
const RECORDS_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-record", 320.0),
    ("awards-ceremony-column-rank", 30.0),
    ("awards-ceremony-column-player", 220.0),
    ("awards-ceremony-column-club", 200.0),
    ("awards-ceremony-column-year", 55.0),
    ("awards-ceremony-column-mark", 60.0),
];
const GEMS_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-player", 210.0),
    ("awards-ceremony-column-position", 80.0),
    ("awards-ceremony-column-age", 48.0),
    ("awards-ceremony-column-club", 190.0),
    ("awards-ceremony-column-strength", 55.0),
    ("awards-ceremony-column-potential", 130.0),
    ("awards-ceremony-column-revealed-in", 85.0),
    ("awards-ceremony-column-where", 95.0),
];
const SQUADS_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-rank", 34.0),
    ("awards-ceremony-column-club", 195.0),
    ("awards-ceremony-column-league", 150.0),
    ("awards-ceremony-column-starters", 65.0),
    ("awards-ceremony-column-reserves", 65.0),
    ("awards-ceremony-column-formation", 75.0),
    ("awards-ceremony-column-stars", 60.0),
    ("awards-ceremony-column-squad-value", 95.0),
    ("awards-ceremony-column-best-player", 180.0),
];

const GREATEST_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-rank", 34.0),
    ("awards-ceremony-column-club", 210.0),
    ("awards-ceremony-column-coefficient", 85.0),
    ("awards-ceremony-column-recent", 85.0),
    ("awards-ceremony-column-titles", 60.0),
    ("awards-ceremony-column-leagues", 55.0),
    ("awards-ceremony-column-continental", 85.0),
    ("awards-ceremony-column-world", 65.0),
    ("awards-ceremony-column-best-season", 120.0),
];

const BEST_TEAMS_COLUMNS: &[ColumnSpec] = &[
    ("awards-ceremony-column-rank", 34.0),
    ("awards-ceremony-column-club", 170.0),
    ("awards-ceremony-column-year", 50.0),
    ("awards-ceremony-column-coefficient", 80.0),
    ("awards-ceremony-column-league", 70.0),
    ("awards-ceremony-column-titles", 300.0),
    ("awards-ceremony-column-coach", 130.0),
    ("awards-ceremony-column-top-scorer", 150.0),
];

fn columns(t: &Translator, specs: &[ColumnSpec]) -> Vec<(String, f32)> {
    specs.iter().map(|(key, w)| (t.text(key, None), *w)).collect()
}






/// `nomeClube(Candidato)`
pub(crate) fn club_name(t: &Translator, world: &World, c: &Candidate) -> String {
    c.club.map(|k| world.club(k).name.clone()).unwrap_or_else(|| t.text("awards-ceremony-no-club", None))
}

/// `inteiro(double)`: `%.0f`.
fn whole(v: f64) -> String {
    format!("{v:.0}")
}

fn ordinal(t: &Translator, n: i32) -> String {
    t.text("awards-ceremony-ordinal", Some(&args([("n", n.to_string())])))
}

/// `tabelaBola`
fn ballon_rows(t: &Translator, world: &World, list: &[&Candidate]) -> Vec<Vec<Cell>> {
    list.iter()
        .enumerate()
        .map(|(i, c)| {
            let p = world.player(c.player);
            vec![
                Cell::from(i + 1),
                Cell::flagged(&p.name, p.country),
                widgets::position_name(t, p.position).into(),
                c.age.into(),
                club_name(t, world, c).into(),
                c.games.into(),
                c.goals.into(),
                c.assists.into(),
                format::rating_two(t, c.rating).into(),
                whole(c.points).into(),
            ]
        })
        .collect()
}

/// `tabelaChuteira`
fn shoe_rows(t: &Translator, world: &World, list: &[&Candidate]) -> Vec<Vec<Cell>> {
    list.iter()
        .enumerate()
        .map(|(i, c)| {
            let p = world.player(c.player);
            vec![
                Cell::from(i + 1),
                Cell::flagged(&p.name, p.country),
                c.age.into(),
                club_name(t, world, c).into(),
                t.text("awards-ceremony-league-weight", Some(&args([("weight", format::rating(t, c.league_weight))]))).into(),
                c.games.into(),
                c.goals.into(),
                format::rating(t, c.weighted_goals()).into(),
            ]
        })
        .collect()
}

/// `tabelaLuva`
fn glove_rows(t: &Translator, world: &World, list: &[&Candidate]) -> Vec<Vec<Cell>> {
    list.iter()
        .enumerate()
        .map(|(i, c)| {
            let p = world.player(c.player);
            vec![
                Cell::from(i + 1),
                Cell::flagged(&p.name, p.country),
                c.age.into(),
                club_name(t, world, c).into(),
                c.games.into(),
                format::rating_two(t, c.rating).into(),
                whole(c.points).into(),
            ]
        })
        .collect()
}

/// `tabelaTecnicos`: the top 20; a past season shows the recorded coach of the year.
fn coach_tab(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, state: &AwardsState) {
    let mut rows: Vec<Vec<Cell>> = state
        .coaches
        .iter()
        .take(20)
        .enumerate()
        .map(|(i, c)| {
            let club = world.club(c.club);
            let k = c.campaign.as_ref();
            vec![
                Cell::from(i + 1),
                Cell::flagged(&world.coach(c.coach).name, club.country),
                club.name.clone().into(),
                k.map(|k| labels::league(t, &k.league)).unwrap_or_default().into(),
                k.map(|k| ordinal(t, k.position)).unwrap_or_default().into(),
                k.map(|k| ordinal(t, k.expected)).unwrap_or_default().into(),
                labels::season_titles(t, &c.titles).into(),
                whole(c.points).into(),
            ]
        })
        .collect();
    if rows.is_empty() {
        for a in history::of_kind(&world.mods.awards, AwardKind::CoachOfTheYear) {
            if a.year == state.season.year {
                let extra = match &a.extra {
                    AwardExtra::Coach(summary) => labels::coach_summary(t, summary),
                    _ => String::new(),
                };
                rows.push(vec![Cell::from(1), Cell::flagged(&a.name, a.country), a.club.clone().unwrap_or_default().into(), extra.into()]);
            }
        }
    }
    if rows.is_empty() {
        rows.push(vec![Cell::default(), t.text("awards-ceremony-coach-unavailable", None).into()]);
    }
    table(ui, files, "awards-coach", &columns(t, COACH_COLUMNS), &rows, true);
}

/// `tabelaPremiados`: one row per year, newest first; a kind won twice in a year shows the last.
fn winners_rows(t: &Translator, world: &World) -> Vec<Vec<Cell>> {
    let mut by_year: std::collections::BTreeMap<i32, HashMap<AwardKind, &brasfoot_model::mods::Award>> = Default::default();
    for a in &world.mods.awards.awards {
        if a.kind != AwardKind::TeamOfTheYear {
            by_year.entry(a.year).or_default().insert(a.kind, a);
        }
    }
    let cell = |a: Option<&&brasfoot_model::mods::Award>| match a {
        Some(a) => {
            let text = t.text("awards-ceremony-winner-cell", Some(&args([("name", a.name.clone()), ("club", a.club.clone().unwrap_or_else(|| "-".to_owned()))])));
            Cell::flagged(text, a.country)
        }
        None => Cell::from("-"),
    };
    by_year
        .iter()
        .rev()
        .map(|(year, x)| {
            let mut row = vec![Cell::from(year)];
            for kind in [AwardKind::BallonDor, AwardKind::GoldenShoe, AwardKind::GoldenGlove, AwardKind::GoldenBoy, AwardKind::CoachOfTheYear] {
                row.push(cell(x.get(&kind)));
            }
            row
        })
        .collect()
}

/// A player of the team of the year on the pitch (`Escalado`).
pub(crate) struct Picked {
    pub slot: TeamSlot,
    pub name: String,
    pub club: String,
    pub country: i32,
}

/// `selecao(Temporada)`: the season shown (partial while it runs) and the past ones recorded.
fn team_tab(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, state: &mut AwardsState) {
    let season = &state.season;
    let mut years: Vec<i32> = history::of_kind(&world.mods.awards, AwardKind::TeamOfTheYear).iter().map(|a| a.year).filter(|&y| y != season.year).collect();
    years.sort_by(|a, b| b.cmp(a));
    years.dedup();
    let label = |year: Option<i32>| match year {
        None if season.current => t.text("awards-ceremony-team-partial", Some(&args([("year", season.year.to_string())]))),
        None => season.year.to_string(),
        Some(y) => y.to_string(),
    };
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t.text("awards-ceremony-team-season-label", None)).font(theme::bold(12.0)).color(GOLD));
        egui::ComboBox::from_id_salt("awards-team-year").width(140.0).selected_text(label(state.team_year)).show_ui(ui, |ui| {
            ui.selectable_value(&mut state.team_year, None, label(None));
            for &y in &years {
                ui.selectable_value(&mut state.team_year, Some(y), label(Some(y)));
            }
        });
    });
    ui.add_space(6.0);
    let team: Vec<Picked> = match state.team_year {
        None => season
            .team_of_the_year(world)
            .into_iter()
            .map(|(slot, c)| {
                let p = world.player(c.player);
                Picked { slot, name: p.name.clone(), club: club_name(t, world, c), country: p.country }
            })
            .collect(),
        Some(year) => history::of_kind(&world.mods.awards, AwardKind::TeamOfTheYear)
            .into_iter()
            .filter(|a| a.year == year)
            .filter_map(|a| match a.extra {
                AwardExtra::Slot(slot) => Some(Picked { slot, name: a.name.clone(), club: a.club.clone().unwrap_or_else(|| "-".into()), country: a.country }),
                _ => None,
            })
            .collect(),
    };
    let height = ui.available_height().max(200.0);
    let size = vec2((height * 1.45).min(ui.available_width()), height);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        paint_team(ui, files, rect, &team);
    });
}

/// `Campo`: the 4-3-3 attacking upwards, the places as fractions of the field.
fn slot_places(slot: TeamSlot) -> &'static [(f32, f32)] {
    match slot {
        TeamSlot::Goalkeeper => &[(0.5, 0.86)],
        TeamSlot::RightBack => &[(0.85, 0.64)],
        TeamSlot::CentreBack => &[(0.62, 0.70), (0.38, 0.70)],
        TeamSlot::LeftBack => &[(0.15, 0.64)],
        TeamSlot::Midfielder => &[(0.25, 0.43), (0.5, 0.47), (0.75, 0.43)],
        TeamSlot::Forward => &[(0.18, 0.18), (0.5, 0.13), (0.82, 0.18)],
    }
}

pub(crate) fn paint_team(ui: &mut egui::Ui, files: &GameFiles, rect: egui::Rect, team: &[Picked]) {
    crate::screens::pitch::paint_pitch(ui.painter(), rect);
    let field = rect.shrink2(vec2(40.0, 16.0));
    let mut used: HashMap<u8, usize> = HashMap::new();
    for e in team {
        let places = slot_places(e.slot);
        let n = used.entry(e.slot as u8).or_insert(0);
        let Some(&(fx, fy)) = places.get(*n) else { continue };
        *n += 1;
        let center = pos2(field.left() + fx * field.width(), field.top() + fy * field.height());
        let painter = ui.painter();
        // a gold disc with a shadow and the country's flag
        painter.circle_filled(center + vec2(2.0, 3.0), 17.0, Color32::from_black_alpha(90));
        painter.circle_filled(center, 17.0, GOLD_DARK);
        painter.circle_filled(center - vec2(0.0, 3.0), 13.0, Color32::from_rgb(250, 214, 110));
        painter.circle_stroke(center, 17.0, Stroke::new(1.5, GOLD));
        widgets::paint_jar_image(ui, files, &format!("aflags/{}.png", e.country), egui::Rect::from_center_size(center, vec2(18.0, 18.0)));
        let painter = ui.painter();
        for (text, font, color, dy) in [(&e.name, theme::bold(13.0), Color32::WHITE, 32.0), (&e.club, theme::regular(11.0), Color32::from_rgb(225, 235, 225), 47.0)] {
            painter.text(center + vec2(1.0, dy + 1.0), egui::Align2::CENTER_CENTER, text, font.clone(), Color32::from_black_alpha(160));
            painter.text(center + vec2(0.0, dy), egui::Align2::CENTER_CENTER, text, font, color);
        }
    }
}

/// `clubes()`: the human coach's career, or a league club's seasons and idols.
fn clubs_tab(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, state: &mut AwardsState) {
    let mut list = clubs::league_clubs(world);
    list.sort_by_key(|&c| world.club(c).name.to_lowercase());
    let me = crate::view::my_coach(world).map(|c| world.coach(c));
    let choice = *state.clubs.get_or_insert_with(|| match me.and_then(|c| c.club_id) {
        Some(club) if list.contains(&club) => ClubsChoice::Club(club),
        _ if me.is_some() => ClubsChoice::Career,
        _ => list.first().map(|&c| ClubsChoice::Club(c)).unwrap_or(ClubsChoice::Career),
    });
    let career_label = me.map(|c| t.text("awards-ceremony-clubs-my-career", Some(&args([("coach", c.name.clone())])))).unwrap_or_default();
    let shown = match choice {
        ClubsChoice::Career => career_label.clone(),
        ClubsChoice::Club(c) => world.club(c).name.clone(),
    };
    let mut picked = choice;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t.text("awards-ceremony-clubs-label", None)).font(theme::bold(12.0)).color(GOLD));
        egui::ComboBox::from_id_salt("awards-clubs").width(320.0).height(480.0).selected_text(shown).show_ui(ui, |ui| {
            if me.is_some() {
                ui.selectable_value(&mut picked, ClubsChoice::Career, &career_label);
            }
            for &c in &list {
                ui.selectable_value(&mut picked, ClubsChoice::Club(c), &world.club(c).name);
            }
        });
    });
    state.clubs = Some(picked);
    ui.add_space(6.0);
    let place = |l: &ClubSeason| if l.position > 0 { ordinal(t, l.position) } else { "-".to_owned() };
    let league = |l: &ClubSeason| l.league.as_ref().map(|k| labels::league(t, k)).unwrap_or_else(|| "-".to_owned());
    let scorer = |l: &ClubSeason| l.top_scorer.as_ref().map(|(n, g)| labels::club_top_scorer(t, n, *g)).unwrap_or_default();
    match picked {
        ClubsChoice::Club(club) => {
            let id = world.club(club).id;
            let seasons = clubs::history(world, id);
            let idols: Vec<&Idol> = world.mods.awards.idols.iter().filter(|i| i.club == id).collect();
            let idols_height = 210.0;
            ui.allocate_ui(vec2(ui.available_width(), (ui.available_height() - idols_height - 8.0).max(0.0)), |ui| {
                if seasons.is_empty() {
                    empty(ui, &t.text("awards-ceremony-clubs-empty-history", None));
                } else {
                    let rows: Vec<Vec<Cell>> = seasons
                        .iter()
                        .map(|l| vec![l.year.into(), league(l).into(), place(l).into(), labels::season_titles(t, &l.titles).into(), scorer(l).into(), l.coach.clone().unwrap_or_default().into()])
                        .collect();
                    table(ui, files, "awards-club-history", &columns(t, CLUB_HISTORY_COLUMNS), &rows, false);
                }
            });
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                idols_table(&mut cols[0], t, files, &idols, true);
                idols_table(&mut cols[1], t, files, &idols, false);
            });
        }
        ClubsChoice::Career => {
            let seasons = me.map(|c| clubs::coach_career(world, &c.name)).unwrap_or_default();
            if seasons.is_empty() {
                empty(ui, &t.text("awards-ceremony-clubs-empty-career", None));
            } else {
                let rows: Vec<Vec<Cell>> = seasons
                    .iter()
                    .map(|l| vec![l.year.into(), Cell::flagged(&l.name, l.country), league(l).into(), place(l).into(), labels::season_titles(t, &l.titles).into(), scorer(l).into()])
                    .collect();
                table(ui, files, "awards-career", &columns(t, CAREER_COLUMNS), &rows, false);
            }
        }
    }
}

/// `painelIdolos`: the club's top ten by goals or by games.
fn idols_table(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, idols: &[&Idol], goals: bool) {
    let mut list: Vec<&Idol> = idols.to_vec();
    if goals {
        list.sort_by(|a, b| b.goals.cmp(&a.goals));
    } else {
        list.sort_by(|a, b| b.games.cmp(&a.games));
    }
    let title = if goals { "awards-ceremony-idols-scorers" } else { "awards-ceremony-idols-games" };
    ui.label(egui::RichText::new(t.text(title, None)).font(theme::bold(12.0)).color(GOLD));
    let (first, second) = if goals { ("awards-ceremony-column-goals", "awards-ceremony-column-games") } else { ("awards-ceremony-column-games", "awards-ceremony-column-goals") };
    let specs = [("awards-ceremony-column-rank", 30.0), ("awards-ceremony-column-player", 220.0), (first, 55.0), (second, 55.0)];
    let rows: Vec<Vec<Cell>> = list
        .iter()
        .take(clubs::TOP_IDOLS)
        .enumerate()
        .map(|(i, x)| {
            let (a, b) = if goals { (x.goals, x.games) } else { (x.games, x.goals) };
            vec![Cell::from(i + 1), Cell::flagged(&x.name, x.country), a.into(), b.into()]
        })
        .collect();
    ui.allocate_ui(vec2(ui.available_width(), 186.0), |ui| table(ui, files, title, &columns(t, &specs), &rows, false));
}

fn empty(ui: &mut egui::Ui, text: &str) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| ui.label(egui::RichText::new(text).font(theme::regular(13.0)).color(theme::MUTED)));
}

/// `hallDaFama(Temporada)`: its own tabs.
fn hall_tab(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, config: &ModConfig, state: &mut AwardsState) {
    let not_ported = t.text("toolbar-not-ported", None);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, key) in HALL_TABS.iter().enumerate() {
            if controls::tab(ui, &t.text(key, None), state.hall_tab == i, i < HALL_TABS_PORTED, &not_ported).clicked() {
                state.hall_tab = i;
            }
        }
    });
    ui.add_space(6.0);
    if !state.hall_cache.as_ref().is_some_and(|(cached_tab, _)| *cached_tab == state.hall_tab) {
        let rows = build_hall_rows(t, world, config, state.hall_tab);
        state.hall_cache = Some((state.hall_tab, rows));
    }
    let rows = &state.hall_cache.as_ref().expect("cached").1;
    let (id, cols, highlight_first): (&str, Vec<(String, f32)>, bool) = match state.hall_tab {
        0 => ("awards-gallery", columns(t, GALLERY_COLUMNS), false),
        1 => ("awards-scorers", columns(t, SCORERS_COLUMNS), false),
        2 => ("awards-legends", columns(t, LEGENDS_COLUMNS), false),
        3 => ("awards-records", columns(t, RECORDS_COLUMNS), false),
        4 => ("awards-gems", columns(t, GEMS_COLUMNS), false),
        HALL_TAB_SQUADS => ("awards-squads", columns(t, SQUADS_COLUMNS), true),
        HALL_TAB_GREATEST => ("awards-greatest-clubs", greatest_columns(t), true),
        _ => ("awards-best-teams", columns(t, BEST_TEAMS_COLUMNS), true),
    };
    table(ui, files, id, &cols, rows, highlight_first);
}

fn build_hall_rows(t: &Translator, world: &World, config: &ModConfig, hall_tab: usize) -> Vec<Vec<Cell>> {
    match hall_tab {
        HALL_TAB_GREATEST => return greatest_rows(t, world),
        HALL_TAB_BEST_TEAMS => return best_team_rows(t, world),
        _ => {}
    }
    match hall_tab {
        0 => {
            // tabelaGaleria: each player's name and country from his last award
            let situations = hall_of_fame::situations(world);
            let mut last: HashMap<&str, &brasfoot_model::mods::Award> = HashMap::new();
            for a in &world.mods.awards.awards {
                last.insert(a.key.as_str(), a);
            }
            let count = |m: &history::AwardYears, kind| m.get(&kind).map(|y| y.len().to_string()).unwrap_or_default();
            hall_of_fame::gallery(world)
                .iter()
                .filter_map(|(key, m)| {
                    let a = last.get(key.as_str())?;
                    Some(vec![
                        Cell::flagged(&a.name, a.country),
                        count(m, AwardKind::BallonDor).into(),
                        count(m, AwardKind::GoldenShoe).into(),
                        count(m, AwardKind::GoldenGlove).into(),
                        count(m, AwardKind::GoldenBoy).into(),
                        count(m, AwardKind::TeamOfTheYear).into(),
                        situation(t, situations.get(key)).into(),
                    ])
                })
                .collect()
        }
        1 => hall_of_fame::top_scorers(world)
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let status = if c.retired > 0 {
                    t.text("hall-retired-in", Some(&args([("year", c.retired.to_string())])))
                } else {
                    c.club.clone().unwrap_or_else(|| "-".to_owned())
                };
                let per_game = if c.games > 0 { format::rating_two(t, c.goals as f64 / c.games as f64) } else { "-".to_owned() };
                vec![
                    Cell::from(i + 1),
                    Cell::flagged(&c.name, c.country),
                    widgets::position_name(t, c.position).into(),
                    c.games.into(),
                    c.goals.into(),
                    c.assists.into(),
                    per_game.into(),
                    status.into(),
                ]
            })
            .collect(),
        2 => {
            let awards = history::by_player(&world.mods.awards);
            let mut rows: Vec<Vec<Cell>> = hall_of_fame::legends(world)
                .iter()
                .map(|c| {
                    vec![
                        Cell::flagged(&c.name, c.country),
                        widgets::position_name(t, c.position).into(),
                        c.retired.into(),
                        c.club.clone().unwrap_or_else(|| "-".to_owned()).into(),
                        c.games.into(),
                        c.goals.into(),
                        c.assists.into(),
                        format::rating_two(t, c.rating()).into(),
                        awards.get(&c.key).map(|m| labels::award_counts(t, m)).unwrap_or_default().into(),
                    ]
                })
                .collect();
            if rows.is_empty() {
                rows.push(vec![t.text("awards-ceremony-legends-empty", None).into()]);
            }
            rows
        }
        3 => {
            // tabelaRecordes: five per record, the record's name on its first row
            let records = hall_of_fame::records(world);
            let mut rows = Vec::new();
            for kind in RecordKind::ALL {
                for (i, m) in records.iter().filter(|m| m.kind == kind).take(5).enumerate() {
                    let mark = if kind == RecordKind::Rating { format::rating_two(t, m.value) } else { format!("{}", m.value.round() as i64) };
                    rows.push(vec![
                        if i == 0 { labels::record_kind(t, kind) } else { String::new() }.into(),
                        Cell::from(i + 1),
                        Cell::flagged(&m.name, m.country),
                        m.club.clone().unwrap_or_else(|| "-".to_owned()).into(),
                        m.year.into(),
                        mark.into(),
                    ]);
                }
            }
            rows
        }
        4 => {
            // tabelaJoias
            let gems = hall_of_fame::gems_table(world, config);
            let mut rows: Vec<Vec<Cell>> = gems
                .into_iter()
                .map(|g| {
                    let potential = match g.report_label {
                        Some(YouthLabel::Star) => t.text("youth-report-star", None),
                        Some(YouthLabel::Promise) => t.text("youth-report-promise", None),
                        Some(YouthLabel::Squad) => t.text("youth-report-squad", None),
                        Some(YouthLabel::Expendable) => t.text("youth-report-expendable", None),
                        None => String::new(),
                    };
                    let where_str = match g.location {
                        hall_of_fame::GemLocation::Youth => t.text("awards-ceremony-gems-youth", None),
                        hall_of_fame::GemLocation::Pro => t.text("awards-ceremony-gems-pro", None),
                        hall_of_fame::GemLocation::Retired => t.text("awards-ceremony-gems-retired", None),
                    };
                    match g.age {
                        Some(age) => vec![
                            Cell::flagged(&g.name, g.country),
                            widgets::position_name(t, g.position).into(),
                            age.into(),
                            g.club.unwrap_or_else(|| t.text("awards-ceremony-no-club", None)).into(),
                            g.strength.unwrap_or(0).into(),
                            potential.into(),
                            g.year_revealed.into(),
                            where_str.into(),
                        ],
                        None => vec![
                            Cell::flagged(&g.name, g.country),
                            widgets::position_name(t, g.position).into(),
                            String::new().into(),
                            String::new().into(),
                            String::new().into(),
                            String::new().into(),
                            g.year_revealed.into(),
                            where_str.into(),
                        ],
                    }
                })
                .collect();
            if rows.is_empty() {
                rows.push(vec![t.text("awards-ceremony-gems-empty", None).into()]);
            }
            rows
        }
        _ => {
            // tabelaElencos
            let human = crate::view::my_club(world);
            let list = hall_of_fame::strongest_squads(world);
            list.into_iter()
                .enumerate()
                .filter(|(i, r)| *i < 100 || Some(r.club) == human)
                .map(|(i, r)| {
                    let mine = Some(r.club) == human;
                    let club_label = if mine {
                        t.text("awards-ceremony-squads-mine", Some(&args([("club", r.name)])))
                    } else {
                        r.name
                    };
                    let val_mi = format!("{:.0}", r.value as f64 / 1e6);
                    let best = t.text(
                        "awards-ceremony-squads-best",
                        Some(&args([("name", r.best_player), ("value", r.best_value.to_string())])),
                    );
                    let formation = super::lineup::FORMATION_KEYS.get(r.formation + 1).map(|k| t.text(k, None)).unwrap_or_default();
                    vec![
                        Cell::from(i + 1),
                        Cell::flagged(&club_label, r.country),
                        r.league.as_ref().map(|l| labels::competition(t, l)).unwrap_or_default().into(),
                        format::rating(t, r.starters).into(),
                        format::rating(t, r.reserves).into(),
                        formation.into(),
                        r.stars.into(),
                        t.text("awards-ceremony-squads-value-mi", Some(&args([("value", val_mi)]))).into(),
                        best.into(),
                    ]
                })
                .collect()
        }
    }
}

/// The greatest clubs' columns: the recent one names its span of seasons.
fn greatest_columns(t: &Translator) -> Vec<(String, f32)> {
    let mut cols = columns(t, GREATEST_COLUMNS);
    cols[3].0 = t.text("awards-ceremony-column-recent", Some(&args([("n", club_coefficient::RECENT_SEASONS.to_string())])));
    cols
}

/// The human coach's club, by game id.
fn human_club_id(world: &World) -> Option<i32> {
    crate::view::my_club(world).map(|c| world.club(c).id)
}

/// The club's name, marked when it is the human coach's.
fn ranking_club(t: &Translator, name: &str, country: i32, mine: bool) -> Cell {
    if mine {
        Cell { bold: true, ..Cell::flagged(t.text("awards-ceremony-squads-mine", Some(&args([("club", name.to_owned())]))), country) }
    } else {
        Cell::flagged(name, country)
    }
}

/// Not the mod's: the greatest clubs by the all-time coefficient.
fn greatest_rows(t: &Translator, world: &World) -> Vec<Vec<Cell>> {
    let human = human_club_id(world);
    let rows: Vec<Vec<Cell>> = club_coefficient::greatest_clubs(world)
        .into_iter()
        .enumerate()
        .filter(|(i, c)| *i < RANKING_ROWS || Some(c.club) == human)
        .map(|(i, c)| {
            let best = t.text("awards-ceremony-best-season", Some(&args([("year", c.best_year.to_string()), ("points", whole(c.best_season))])));
            vec![
                Cell::from(i + 1),
                ranking_club(t, &c.name, c.country, Some(c.club) == human),
                Cell::strong(whole(c.total)),
                whole(c.recent).into(),
                c.titles.into(),
                c.leagues.into(),
                c.continental.into(),
                c.world.into(),
                best.into(),
            ]
        })
        .collect();
    if rows.is_empty() {
        return vec![vec![t.text("awards-ceremony-rankings-empty", None).into()]];
    }
    rows
}

/// Not the mod's: the best club seasons ever, with what the season's row in the clubs' history
/// keeps (the titles won, the coach, the top scorer).
fn best_team_rows(t: &Translator, world: &World) -> Vec<Vec<Cell>> {
    let human = human_club_id(world);
    let history: HashMap<(i32, i32), &ClubSeason> = world.mods.awards.club_seasons.iter().map(|r| ((r.club, r.year), r)).collect();
    let rows: Vec<Vec<Cell>> = club_coefficient::best_seasons(world)
        .into_iter()
        .take(RANKING_ROWS)
        .map(|s| {
            let row = history.get(&(s.club, s.year)).copied();
            let (name, country) = match world.club_by_game_id(s.club) {
                Some(c) => (world.club(c).name.clone(), world.club(c).country),
                None => row.map(|r| (r.name.clone(), r.country)).unwrap_or_default(),
            };
            let league = match (s.league_position, s.division) {
                (0, _) => "-".to_owned(),
                (n, 1) => ordinal(t, n),
                (n, d) => t.text("awards-ceremony-division-finish", Some(&args([("n", n.to_string()), ("division", d.to_string())]))),
            };
            let titles = s
                .won
                .iter()
                .map(|w| match w {
                    club_coefficient::WonTitle::League(Some(label)) => labels::competition(t, label),
                    club_coefficient::WonTitle::League(None) => t.text("awards-ceremony-column-league", None),
                    club_coefficient::WonTitle::Competition(c) => widgets::competition_name(t, world, *c),
                    club_coefficient::WonTitle::SuperMundial => t.text("trophies-super-mundial", None),
                })
                .collect::<Vec<_>>()
                .join(", ");
            let scorer = row
                .and_then(|r| r.top_scorer.as_ref())
                .map(|(n, g)| t.text("awards-ceremony-top-scorer-goals", Some(&args([("name", n.clone()), ("goals", g.to_string())]))))
                .unwrap_or_default();
            vec![
                Cell::from(0),
                Cell { bold: Some(s.club) == human, ..Cell::flagged(name, country) },
                s.year.into(),
                Cell::strong(whole(s.points)),
                league.into(),
                titles.into(),
                row.and_then(|r| r.coach.clone()).unwrap_or_default().into(),
                scorer.into(),
            ]
        })
        .enumerate()
        .map(|(i, mut r)| {
            r[0] = Cell::from(i + 1);
            r
        })
        .collect();
    if rows.is_empty() {
        return vec![vec![t.text("awards-ceremony-rankings-empty", None).into()]];
    }
    rows
}

/// `HallDaFama.situacoes()` as text; a key not found is "Aposentado".
fn situation(t: &Translator, s: Option<&hall_of_fame::Situation>) -> String {
    match s {
        Some(hall_of_fame::Situation::RetiredIn(year)) => t.text("hall-retired-in", Some(&args([("year", year.to_string())]))),
        Some(hall_of_fame::Situation::Club(name)) => name.clone(),
        Some(hall_of_fame::Situation::Free) => t.text("hall-free-agent", None),
        Some(hall_of_fame::Situation::Retired) | None => t.text("hall-retired", None),
    }
}

/// `SuperMundialPainel`: the Super Mundial tab and its six sub-tabs.
fn super_mundial_tab(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, state: &mut AwardsState) {
    let year = economy_year(world);
    let edition = if super_mundial::drawn(world, year) { year } else { super_mundial::next_edition(year) };
    let sub_tabs = [
        t.text("super-mundial-tab-edition", Some(&args([("year", edition.to_string())]))),
        t.text("super-mundial-tab-groups", None),
        t.text("super-mundial-tab-knockout", None),
        t.text("super-mundial-tab-ranking", None),
        t.text("super-mundial-tab-editions", None),
        t.text("super-mundial-tab-prizes", None),
    ];
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, label) in sub_tabs.iter().enumerate() {
            if controls::tab(ui, label, state.super_mundial_tab == i, true, "").clicked() {
                state.super_mundial_tab = i;
            }
        }
    });
    ui.add_space(6.0);
    match state.super_mundial_tab {
        0 => sm_edition(ui, t, files, world, edition),
        1 => sm_groups(ui, t, files, world, edition),
        2 => sm_knockout(ui, t, files, world, edition),
        3 => sm_ranking(ui, t, files, world, edition, state),
        4 => sm_editions(ui, t, files, world, year),
        _ => sm_prizes(ui, t, files),
    }
}

fn sm_day_dm(world: &World, day_idx: i32) -> Option<String> {
    let d = world.game.days.get(day_idx.max(0) as usize)?;
    let f = brasfoot_model::clock::Clock::default().fields(d.date);
    Some(format!("{:02}/{:02}", f.day, f.month + 1))
}

fn sm_conf_name(t: &Translator, conf: i32) -> String {
    t.text(&format!("super-mundial-conf-{}", conf.clamp(0, 5)), None)
}

fn sm_edition(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, edition: i32) {
    let sm = &world.mods.super_mundial;
    let drawn = super_mundial::drawn(world, edition);
    let fixed = super_mundial::fixed(world, edition);

    ui.label(egui::RichText::new(t.text("super-mundial-title", Some(&args([("year", edition.to_string())])))).font(theme::bold(15.0)).color(GOLD));
    let host_info = sm.hosts.get(&edition);
    let base_line = match host_info {
        Some((country, city)) => t.text(
            "super-mundial-host-line",
            Some(&args([("country", labels::country(t, *country)), ("city", city.clone())])),
        ),
        None => t.text("super-mundial-host-tbd", Some(&args([("year", (edition - 2).to_string())]))),
    };
    let date_line = match sm.days.get(&edition).filter(|d| !d.is_empty()) {
        Some(days) => {
            let from = sm_day_dm(world, days[0]).unwrap_or_default();
            let to = sm_day_dm(world, *days.last().unwrap_or(&days[0])).unwrap_or_default();
            t.text("super-mundial-dates-known", Some(&args([("base", base_line), ("from", from), ("to", to), ("year", edition.to_string())])))
        }
        None => t.text("super-mundial-dates-tbd", Some(&args([("base", base_line), ("year", edition.to_string())]))),
    };
    ui.label(egui::RichText::new(date_line).font(theme::regular(12.0)).color(theme::TEXT));
    let status = if drawn {
        t.text("super-mundial-status-drawn", None)
    } else if fixed {
        t.text("super-mundial-status-fixed", Some(&args([("year", edition.to_string())])))
    } else {
        t.text("super-mundial-status-projection", Some(&args([("year", (edition - 1).to_string())])))
    };
    ui.label(egui::RichText::new(status).font(theme::regular(12.0)).color(theme::MUTED));
    ui.add_space(6.0);

    let mut slots = super_mundial::slots(world, edition);
    if !drawn {
        slots.sort_by(|a, b| a.confederation.cmp(&b.confederation).then_with(|| b.coefficient.total_cmp(&a.coefficient)));
    }
    let human_id = crate::view::my_club(world).map(|c| world.club(c).id);
    let mut rows: Vec<Vec<Cell>> = slots
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let first = if drawn {
                ((b'A' + (v.group.max(0) as u8)) as char).to_string()
            } else {
                (i + 1).to_string()
            };
            let mine = human_id == Some(v.club);
            let name_cell = if mine {
                Cell::flagged(&v.name, v.country)
            } else {
                Cell::flagged(&v.name, v.country)
            };
            vec![
                first.into(),
                name_cell,
                sm_conf_name(t, v.confederation).into(),
                labels::super_mundial_route(t, &v.route).into(),
                format::decimal(t, v.coefficient, 1).into(),
            ]
        })
        .collect();
    if host_info.is_none() {
        rows.push(vec![
            "-".into(),
            t.text("super-mundial-tbd-club", None).into(),
            "-".into(),
            t.text("super-mundial-tbd-host", None).into(),
            "-".into(),
        ]);
    }
    let cols = vec![
        (t.text(if drawn { "super-mundial-col-group" } else { "super-mundial-col-rank" }, None), 60.0),
        (t.text("super-mundial-col-club", None), 240.0),
        (t.text("super-mundial-col-conf", None), 110.0),
        (t.text("super-mundial-col-route", None), 310.0),
        (t.text("super-mundial-col-coef", None), 90.0),
    ];
    table(ui, files, "sm-edition", &cols, &rows, true);
}

fn sm_groups(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, edition: i32) {
    if !super_mundial::drawn(world, edition) {
        ui.label(egui::RichText::new(t.text("super-mundial-groups-not-drawn", Some(&args([("year", edition.to_string())])))).color(theme::MUTED));
        return;
    }
    let slots = super_mundial::slots(world, edition);
    let mut stats: HashMap<i32, [i32; 7]> = slots.iter().map(|v| (v.club, [0; 7])).collect();
    let mut any_match = false;
    for r in 0..3 {
        for m in super_mundial::round_matches(world, edition, r) {
            any_match = true;
            let g = world.game_match(m);
            if !g.played {
                continue;
            }
            if let (Some(h), Some(a)) = (g.home, g.away) {
                let (hid, aid) = (world.club(h).id, world.club(a).id);
                let (hg, ag) = (g.home_goals, g.away_goals);
                if let Some(n) = stats.get_mut(&hid) {
                    n[0] += 1;
                    n[if hg > ag { 1 } else if hg == ag { 2 } else { 3 }] += 1;
                    n[4] += hg;
                    n[5] += ag;
                    n[6] += if hg > ag { 3 } else if hg == ag { 1 } else { 0 };
                }
                if let Some(n) = stats.get_mut(&aid) {
                    n[0] += 1;
                    n[if ag > hg { 1 } else if ag == hg { 2 } else { 3 }] += 1;
                    n[4] += ag;
                    n[5] += hg;
                    n[6] += if ag > hg { 3 } else if ag == hg { 1 } else { 0 };
                }
            }
        }
    }
    if !any_match && edition != economy_year(world) {
        ui.label(egui::RichText::new(t.text("super-mundial-groups-unavailable", None)).color(theme::MUTED));
        return;
    }
    ui.label(egui::RichText::new(t.text("super-mundial-groups-note", None)).font(theme::regular(12.0)).color(theme::MUTED));
    ui.add_space(6.0);

    egui::ScrollArea::vertical().id_salt("sm-groups-scroll").show(ui, |ui| {
        for pair in 0..4 {
            ui.columns(2, |cols| {
                for side in 0..2 {
                    let g_idx = pair * 2 + side;
                    let mut group_slots: Vec<_> = slots.iter().filter(|v| v.group == g_idx as i32).collect();
                    group_slots.sort_by(|a, b| {
                        let x = stats.get(&a.club).copied().unwrap_or([0; 7]);
                        let y = stats.get(&b.club).copied().unwrap_or([0; 7]);
                        y[6].cmp(&x[6])
                            .then_with(|| (y[4] - y[5]).cmp(&(x[4] - x[5])))
                            .then_with(|| y[4].cmp(&x[4]))
                    });
                    let letter = ((b'A' + g_idx as u8) as char).to_string();
                    let g_cols = vec![
                        (t.text("super-mundial-group-header", Some(&args([("letter", letter)]))), 190.0),
                        (t.text("tables-column-games", None), 28.0),
                        (t.text("tables-column-wins", None), 28.0),
                        (t.text("tables-column-draws", None), 28.0),
                        (t.text("tables-column-losses", None), 28.0),
                        (t.text("tables-column-difference", None), 34.0),
                        (t.text("super-mundial-col-pts", None), 34.0),
                    ];
                    let g_rows: Vec<Vec<Cell>> = group_slots
                        .iter()
                        .map(|v| {
                            let n = stats.get(&v.club).copied().unwrap_or([0; 7]);
                            vec![
                                Cell::flagged(&v.name, v.country),
                                n[0].into(),
                                n[1].into(),
                                n[2].into(),
                                n[3].into(),
                                (n[4] - n[5]).into(),
                                n[6].into(),
                            ]
                        })
                        .collect();
                    table(&mut cols[side], files, &format!("sm-group-{g_idx}"), &g_cols, &g_rows, false);
                }
            });
            ui.add_space(6.0);
        }
    });
}

fn sm_knockout(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, edition: i32) {
    let Some(days) = world.mods.super_mundial.days.get(&edition) else {
        ui.label(egui::RichText::new(t.text("super-mundial-knockout-unavailable", None)).color(theme::MUTED));
        return;
    };
    let footer = match world.mods.super_mundial.editions.get(&edition) {
        Some(e) => {
            let ball = e.best_player.as_ref().map(|a| labels::super_mundial_best_player(t, a)).unwrap_or_else(|| "-".to_owned());
            (
                t.text("super-mundial-knockout-summary", Some(&args([("champion", e.champion.clone()), ("runner_up", e.runner_up.clone()), ("ball", ball)]))),
                GOLD,
            )
        }
        None => (t.text("super-mundial-knockout-note", None), theme::MUTED),
    };
    ui.label(egui::RichText::new(footer.0).font(theme::regular(12.0)).color(footer.1));
    ui.add_space(6.0);

    let mut rows: Vec<Vec<Cell>> = Vec::new();
    for r in 3..7.min(days.len()) {
        let stage = t.text(&format!("super-mundial-round-{}", r - 3), None);
        let date = sm_day_dm(world, days[r]).unwrap_or_default();
        let matches = super_mundial::round_matches(world, edition, r);
        if matches.is_empty() {
            rows.push(vec![
                stage.into(),
                date.into(),
                t.text("super-mundial-knockout-tbd", None).into(),
                String::new().into(),
                String::new().into(),
            ]);
            continue;
        }
        for m in matches {
            let g = world.game_match(m);
            let (Some(h), Some(a)) = (g.home, g.away) else { continue };
            let (hc, ac) = (world.club(h), world.club(a));
            let score = if g.played {
                if g.penalty_shootout.len() >= 2 && g.penalty_shootout[0] >= 0 {
                    t.text(
                        "super-mundial-knockout-penalties",
                        Some(&args([
                            ("home", g.home_goals.to_string()),
                            ("away", g.away_goals.to_string()),
                            ("ph", g.penalty_shootout[0].to_string()),
                            ("pa", g.penalty_shootout[1].to_string()),
                        ])),
                    )
                } else {
                    format!("{} x {}", g.home_goals, g.away_goals)
                }
            } else {
                "x".to_owned()
            };
            rows.push(vec![
                stage.clone().into(),
                date.clone().into(),
                Cell::flagged(&hc.name, hc.country),
                score.into(),
                Cell::flagged(&ac.name, ac.country),
            ]);
        }
    }
    let cols = vec![
        (t.text("super-mundial-col-stage", None), 90.0),
        (t.text("super-mundial-col-date", None), 60.0),
        (t.text("super-mundial-col-home", None), 260.0),
        (t.text("super-mundial-col-score", None), 170.0),
        (t.text("super-mundial-col-away", None), 260.0),
    ];
    table(ui, files, "sm-knockout", &cols, &rows, false);
}

fn sm_ranking(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, edition: i32, state: &mut AwardsState) {
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(t.text("super-mundial-ranking-conf", None)).font(theme::regular(12.0)).color(theme::TEXT));
        let selected = sm_conf_name(t, state.super_mundial_conf as i32);
        egui::ComboBox::from_id_salt("sm-ranking-conf").selected_text(selected).show_ui(ui, |ui| {
            for i in 0..6 {
                let name = sm_conf_name(t, i as i32);
                ui.selectable_value(&mut state.super_mundial_conf, i, name);
            }
        });
        ui.label(
            egui::RichText::new(t.text("super-mundial-ranking-note", Some(&args([("from", (edition - 4).to_string()), ("to", (edition - 1).to_string())]))))
                .font(theme::regular(11.0))
                .color(theme::MUTED),
        );
    });
    ui.add_space(6.0);

    let coef = super_mundial::ranking(world, edition);
    let slots = super_mundial::slots(world, edition);
    let conf = state.super_mundial_conf as i32;
    let mut list: Vec<_> = world
        .game
        .clubs
        .iter()
        .copied()
        .filter(|&c| {
            let cl = world.club(c);
            !brasfoot_systems::economy::is_national_team(world, c)
                && super_mundial::confederation(cl.country) == conf
                && coef.get(&cl.id).copied().unwrap_or(0.0) > 0.0
        })
        .collect();
    list.sort_by(|&a, &b| {
        let ca = coef.get(&world.club(a).id).copied().unwrap_or(0.0);
        let cb = coef.get(&world.club(b).id).copied().unwrap_or(0.0);
        cb.total_cmp(&ca)
    });
    if list.is_empty() {
        ui.label(egui::RichText::new(t.text("super-mundial-ranking-empty", None)).color(theme::MUTED));
        return;
    }
    let rows: Vec<Vec<Cell>> = list
        .into_iter()
        .take(60)
        .enumerate()
        .map(|(i, c)| {
            let cl = world.club(c);
            let pts = coef.get(&cl.id).copied().unwrap_or(0.0);
            let route = slots
                .iter()
                .find(|v| v.club == cl.id)
                .map(|v| labels::super_mundial_route(t, &v.route))
                .unwrap_or_default();
            vec![
                Cell::from(i + 1),
                Cell::flagged(&cl.name, cl.country),
                format::decimal(t, pts, 1).into(),
                route.into(),
            ]
        })
        .collect();
    let cols = vec![
        (t.text("super-mundial-col-rank", None), 40.0),
        (t.text("super-mundial-col-club", None), 280.0),
        (t.text("super-mundial-col-coef", None), 100.0),
        (t.text("super-mundial-col-route", None), 320.0),
    ];
    table(ui, files, "sm-ranking", &cols, &rows, false);
}

fn sm_editions(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, world: &World, year: i32) {
    let editions = &world.mods.super_mundial.editions;
    if editions.is_empty() {
        ui.label(
            egui::RichText::new(t.text("super-mundial-editions-empty", Some(&args([("year", super_mundial::next_edition(year).to_string())]))))
                .color(theme::MUTED),
        );
        return;
    }
    let rows: Vec<Vec<Cell>> = editions
        .iter()
        .rev()
        .map(|(&yr, e)| {
            let host = if e.host >= 0 {
                Cell::flagged(&labels::country(t, e.host), e.host)
            } else {
                "-".into()
            };
            let ball = e.best_player.as_ref().map(|a| labels::super_mundial_best_player(t, a)).unwrap_or_else(|| "-".to_owned());
            let boot = e.top_scorer.as_ref().map(|a| labels::super_mundial_top_scorer(t, a)).unwrap_or_else(|| "-".to_owned());
            let glove = e.goalkeeper.as_ref().map(|a| labels::super_mundial_goalkeeper(t, a)).unwrap_or_else(|| "-".to_owned());
            vec![yr.into(), host, e.champion.clone().into(), e.runner_up.clone().into(), ball.into(), boot.into(), glove.into()]
        })
        .collect();
    let cols = vec![
        (t.text("super-mundial-col-year", None), 45.0),
        (t.text("super-mundial-col-host", None), 110.0),
        (t.text("super-mundial-col-champion", None), 140.0),
        (t.text("super-mundial-col-runner-up", None), 130.0),
        (t.text("super-mundial-col-ball", None), 220.0),
        (t.text("super-mundial-col-boot", None), 160.0),
        (t.text("super-mundial-col-glove", None), 150.0),
    ];
    table(ui, files, "sm-editions", &cols, &rows, true);
}

fn sm_prizes(ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    ui.label(egui::RichText::new(t.text("super-mundial-prizes-note", None)).font(theme::regular(12.0)).color(theme::MUTED));
    ui.add_space(6.0);
    let uefa_range = t.text(
        "super-mundial-prize-uefa-range",
        Some(&args([("min", format::money(t, super_mundial::UEFA_MIN)), ("max", format::money(t, super_mundial::UEFA_MAX))])),
    );
    let rows = vec![
        vec![t.text("super-mundial-prize-uefa", None).into(), uefa_range.into()],
        vec![t.text("super-mundial-prize-conmebol", None).into(), format::money(t, super_mundial::CONMEBOL_FEE).into()],
        vec![t.text("super-mundial-prize-others", None).into(), format::money(t, super_mundial::OTHERS_FEE).into()],
        vec![t.text("super-mundial-prize-ofc", None).into(), format::money(t, super_mundial::OFC_FEE).into()],
        vec![t.text("super-mundial-prize-win", None).into(), format::money(t, super_mundial::WIN).into()],
        vec![t.text("super-mundial-prize-draw", None).into(), format::money(t, super_mundial::DRAW).into()],
        vec![t.text("super-mundial-prize-r16", None).into(), format::money(t, super_mundial::ROUND_OF_16).into()],
        vec![t.text("super-mundial-prize-qf", None).into(), format::money(t, super_mundial::QUARTER_FINALS).into()],
        vec![t.text("super-mundial-prize-sf", None).into(), format::money(t, super_mundial::SEMI_FINALS).into()],
        vec![t.text("super-mundial-prize-runner-up", None).into(), format::money(t, super_mundial::RUNNER_UP).into()],
        vec![t.text("super-mundial-prize-champion", None).into(), format::money(t, super_mundial::CHAMPION).into()],
    ];
    let cols = vec![
        (t.text("super-mundial-col-prize-stage", None), 420.0),
        (t.text("super-mundial-col-prize-amount", None), 240.0),
    ];
    table(ui, files, "sm-prizes", &cols, &rows, false);
}
