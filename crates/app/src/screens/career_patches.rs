//! Not in the original: the window "Patches" (menu Opções), with the national leagues and clubs of
//! the data sources that enter the career in the next season, and the sources themselves. What
//! enters is `neofoot_simulation::expansion`.

use std::sync::Arc;

use eframe::egui::{self, RichText};
use neofoot_i18n::{Translator, args};
use neofoot_model::mods::Expansion;
use neofoot_model::world::World;
use neofoot_simulation::expansion;
use neofoot_simulation::new_game::NewGame;

use crate::game_files::GameFiles;
use crate::notices::{self, Notice};
use crate::patches::Loaded;
use crate::screens::career::CareerScreen;
use crate::screens::new_game::{collate, country_name, flag};
use crate::screens::patches::PatchesScreen;
use crate::screens::{controls, menu, widgets};
use crate::{glyphs, motion, theme};

const COLUMNS: usize = 3;
const ROW: f32 = 34.0;

#[derive(Default)]
pub struct CareerPatches {
    on_sources: bool,
    sources: Option<PatchesScreen>,
    offer: Option<Offer>,
}

/// What the database offers the career, worked out once per database.
struct Offer {
    loaded: Arc<Loaded>,
    database: NewGame,
    leagues: Vec<League>,
    /// The clubs the leagues already played would get.
    new_clubs: usize,
}

struct League {
    country: i32,
    name: String,
    teams: i32,
    playing: bool,
}

impl Offer {
    fn new(loaded: Arc<Loaded>, world: &World, t: &Translator) -> Offer {
        let (teams, configs, states) = neofoot_datapack::database::to_templates(&loaded.database.content);
        let mut database = NewGame::new(teams, configs);
        database.state_configs = states;
        let played = expansion::played_countries(world);
        let mut leagues: Vec<League> = database
            .leagues
            .iter()
            .map(|l| League { country: l.country, name: country_name(t, l.country), teams: l.teams, playing: played.contains(&l.country) })
            .collect();
        // the ones to choose first
        leagues.sort_by_cached_key(|l| (l.playing, collate(&l.name)));
        let new_clubs = expansion::missing_clubs(world, &database, &played).len();
        Offer { loaded, database, leagues, new_clubs }
    }
}

pub fn window(s: &mut CareerScreen, state: &mut CareerPatches, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    motion::dialog(ctx, "career-patches", open, motion::DialogSize::Medium, egui::Frame::new().fill(theme::PANEL), |ui, open| {
        if widgets::dialog_title(ui, files, Some(glyphs::DATABASE), &t.text("patches-title", None)) {
            *open = false;
        }
        ui.add_space(2.0);
        let names = [t.text("career-patches-tab-season", None), t.text("career-patches-tab-sources", None)];
        if let Some(tab) = controls::tabs(ui, &names, usize::from(state.on_sources)) {
            state.on_sources = tab == 1;
        }
        ui.add_space(6.0);
        if state.on_sources {
            egui::ScrollArea::vertical().id_salt("career-patches-sources").auto_shrink([false, false]).show(ui, |ui| {
                state.sources.get_or_insert_with(PatchesScreen::in_career).sources(ui, t, &files.patches);
            });
            return;
        }
        if s.online.is_some() || s.career.online.as_ref().is_some_and(|o| o.copy) {
            message(ui, &t.text("career-patches-online", None));
        } else if !expansion::can_expand(&s.career.world) {
            message(ui, &t.text("career-patches-imported", None));
        } else {
            next_season(&mut s.career.world, state, ui, t, files);
        }
    });
}

fn message(ui: &mut egui::Ui, text: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(text).font(theme::regular(14.0)).color(theme::MUTED));
}

fn next_season(world: &mut World, state: &mut CareerPatches, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
    if !files.patches.ready() {
        ui.horizontal(|ui| {
            ui.spinner();
            message(ui, &t.text("patches-database-loading", None));
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
        return;
    }
    let Some(loaded) = files.patches.loaded() else {
        message(ui, &t.text("patches-database-empty", None));
        return;
    };
    let (mut countries, mut new_clubs) = world.mods.expansion.as_ref().map(|e| (e.countries.clone(), e.new_clubs)).unwrap_or_default();
    let mut changed = false;
    if state.offer.as_ref().is_none_or(|o| !Arc::ptr_eq(&o.loaded, &loaded)) {
        state.offer = Some(Offer::new(loaded, world, t));
        // what was chosen comes from the database as it is now
        changed = world.mods.expansion.is_some();
    }
    let Some(offer) = &state.offer else { return };
    let year = (world.game.start_year + world.season()).to_string();
    ui.label(RichText::new(t.text("career-patches-intro", Some(&args([("year", year.clone())])))).font(theme::regular(13.0)).color(theme::MUTED));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let any = offer.new_clubs > 0;
        let clicked = menu::check(ui, new_clubs && any, any).clicked();
        ui.add_space(4.0);
        let color = if any { theme::TEXT } else { theme::MUTED };
        let label = ui.add(egui::Label::new(RichText::new(t.text("career-patches-new-clubs", None)).font(theme::bold(13.0)).color(color)).sense(egui::Sense::click()));
        if any && (clicked || label.clicked()) {
            new_clubs = !new_clubs;
            changed = true;
        }
        let detail = if any { t.text("career-patches-new-clubs-detail", Some(&args([("count", offer.new_clubs)]))) } else { t.text("career-patches-no-new-clubs", None) };
        ui.label(RichText::new(detail).font(theme::regular(12.0)).color(theme::MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let all: Vec<i32> = offer.leagues.iter().filter(|l| !l.playing).map(|l| l.country).collect();
            let every = !all.is_empty() && all.iter().all(|c| countries.contains(c));
            let key = if every { "career-patches-clear" } else { "career-patches-select-all" };
            if controls::button(ui, &t.text(key, None), controls::Kind::Secondary, !all.is_empty()).clicked() {
                countries = if every { Vec::new() } else { all };
                changed = true;
            }
        });
    });
    ui.add_space(8.0);
    let height = (ui.available_height() - 52.0).max(120.0);
    egui::ScrollArea::vertical().id_salt("career-patches-leagues").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
        let width = (ui.available_width() - 12.0 - 8.0 * (COLUMNS - 1) as f32) / COLUMNS as f32;
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        for row in offer.leagues.chunks(COLUMNS) {
            ui.horizontal(|ui| {
                for league in row {
                    let chosen = countries.contains(&league.country);
                    if league_cell(ui, t, files, league, chosen, width) {
                        if chosen {
                            countries.retain(|&c| c != league.country);
                        } else {
                            countries.push(league.country);
                        }
                        changed = true;
                    }
                }
            });
        }
    });
    if changed {
        world.mods.expansion = expansion::plan(world, &offer.database, &countries, new_clubs);
    }
    ui.add_space(8.0);
    let summary = match &world.mods.expansion {
        Some(e) => t.text("career-patches-summary", Some(&counts(&year, e.countries.len(), e.teams.len()))),
        None => t.text("career-patches-nothing", None),
    };
    ui.label(RichText::new(summary).font(theme::bold(14.0)).color(if world.mods.expansion.is_some() { theme::GOOD } else { theme::MUTED }));
    ui.label(RichText::new(t.text("career-patches-save-hint", None)).font(theme::regular(12.0)).color(theme::MUTED));
}

/// A league to choose, or one of the career: true when clicked.
fn league_cell(ui: &mut egui::Ui, t: &Translator, files: &GameFiles, league: &League, chosen: bool, width: f32) -> bool {
    let sense = if league.playing { egui::Sense::hover() } else { egui::Sense::click() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, ROW), sense);
    let fill = if chosen {
        theme::SELECTION
    } else if response.hovered() && !league.playing {
        theme::HOVER
    } else {
        theme::CARD
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    let mut clicked = response.clicked();
    // a child of its own: the cell already took its place in the row
    let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(8.0, 0.0))));
    {
        let ui = &mut cell;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            clicked |= menu::check(ui, chosen || league.playing, !league.playing).clicked();
            flag(ui, files, league.country, 18.0);
            let detail = if league.playing { t.text("career-patches-playing", None) } else { t.text("initial-settings-teams-count", Some(&args([("count", league.teams)]))) };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(detail).font(theme::regular(12.0)).color(theme::MUTED));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(&league.name).font(theme::regular(13.0)).color(if league.playing { theme::MUTED } else { theme::TEXT })).truncate().selectable(false));
                });
            });
        });
    }
    if !league.playing {
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    clicked
}

/// The catalog's arguments, the counts as numbers so that they choose the plural.
fn counts(year: &str, leagues: usize, clubs: usize) -> neofoot_i18n::Args<'static> {
    let mut args = args([("leagues", leagues), ("clubs", clubs)]);
    args.set("year", year.to_owned());
    args
}

/// Tells the player when what he chose entered: `seen` is the choice as the last frame saw it.
pub fn tell_what_entered(world: &World, seen: &mut Option<Seen>, t: &Translator) {
    let waiting = world.mods.expansion.as_ref().map(|e| Seen::new(world, e));
    if waiting.is_none()
        && let Some(before) = seen.as_ref()
        && world.season() > before.season
    {
        let year = (world.game.start_year + world.season() - 1).to_string();
        let numbers = counts(&year, before.leagues, before.clubs);
        let text = |key: &str| notices::Text::Plain(t.text(key, Some(&numbers)));
        notices::push(Notice::new(notices::Kind::Info, text("notice-expansion-title")).body(text("notice-expansion-body")));
    }
    *seen = waiting;
}

/// What waits for the next season, as the notice tells it.
pub struct Seen {
    season: i32,
    leagues: usize,
    clubs: usize,
}

impl Seen {
    fn new(world: &World, e: &Expansion) -> Seen {
        Seen { season: world.season(), leagues: e.countries.len(), clubs: e.teams.len() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_count_leagues_and_clubs() {
        let t = Translator::new(neofoot_i18n::DEFAULT_LOCALE);
        let text = |key: &str, leagues, clubs| t.text(key, Some(&counts("2028", leagues, clubs))).replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(text("career-patches-summary", 1, 20), "Em 2028: 1 liga nova e 20 times novos");
        assert_eq!(text("career-patches-summary", 0, 1), "Em 2028: nenhuma liga nova e 1 time novo");
        assert_eq!(text("notice-expansion-title", 2, 40), "Novidades na temporada 2028");
        assert_eq!(text("notice-expansion-body", 2, 40), "Entraram 2 ligas e 40 times.");
        assert_eq!(text("notice-expansion-body", 0, 3), "Entraram 3 times novos.");
    }
}
