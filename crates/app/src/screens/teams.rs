//! The Teams screen (`a.iA`, "Ver time"): browse any club in the world, its squad, coach,
//! confidence, trophies and players with their career history.

use neofoot_i18n::{Translator, args};
use neofoot_model::countries;
use neofoot_model::ids::{ClubId, CompetitionId, PlayerId};
use neofoot_model::player::attribute;
use neofoot_model::world::World;
use eframe::egui::{self, Color32, Stroke};

use crate::game_files::GameFiles;
use crate::glyphs;
use crate::layout::{self, Layout};
use crate::screens::career::CareerScreen;
use crate::screens::player_status::{next_competition, paint_mark, player_status};
use crate::screens::{contract, offer, youth};
use crate::screens::widgets::{self, crest, flag};
use crate::{format, motion, theme, view};
use crate::screens::controls;

const BRAZILIAN_STATES: [&str; 27] = [
    "AC", "AL", "AM", "AP", "BA", "CE", "DF", "ES", "GO", "MA", "MG", "MS", "MT", "PA", "PB", "PE",
    "PI", "PR", "RJ", "RN", "RO", "RR", "RS", "SC", "SE", "SP", "TO",
];

pub(crate) const REPUTATIONS: [&str; 6] = [
    "teams-reputation-0",
    "teams-reputation-1",
    "teams-reputation-2",
    "teams-reputation-3",
    "teams-reputation-4",
    "teams-reputation-5",
];

/// The least width of the club's data in its header.
const CLUB_DATA: f32 = 210.0;
/// The confidence bars of the club's header, and the space between them and their names.
const CONFIDENCE_BAR: f32 = 160.0;
const CONFIDENCE_GAP: f32 = 8.0;
/// The marks of a player's situation after his name: how many at most, the size of each and its
/// room.
const MARKS: usize = 3;
const MARK: f32 = 14.0;
const MARK_STEP: f32 = 17.0;
/// The crest of the club's header.
const CREST: f32 = 56.0;
/// The stadium at the right of the club's header: its drawing, how small it gets in a narrow
/// window, and the spaces around its texts.
const STADIUM_WIDTH: f32 = 140.0;
const STADIUM_MIN_WIDTH: f32 = 90.0;
const STADIUM_GAP: f32 = 14.0;
/// Under the squad: the space and the row of buttons.
const TABLE_GAP: f32 = 8.0;
const BUTTONS_HEIGHT: f32 = 36.0;

pub fn window(s: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles, open: &mut bool) {
    if !*open {
        // matches may be played before it opens again
        s.teams_next_competition = None;
        s.teams_crowd = None;
    }
    let frame = egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, Color32::BLACK));
    motion::dialog(ctx, "teams", open, motion::DialogSize::Large, frame, |ui, open| {
        body(s, ui, t, files, open);
    });
}

/// A confidence bar with its value at the end of the colored part, or right after it when the
/// part is too short for the text.
fn confidence_bar(ui: &mut egui::Ui, bar: egui::Rect, value: i32) {
    if widgets::modern_bars() {
        widgets::paint_inset_bar(ui.painter(), bar, value, &format!("{value}%"), theme::ACCENT);
        return;
    }
    const PADDING: f32 = 8.0;
    let share = value.clamp(0, 100) as f32 / 100.0;
    ui.put(bar, egui::ProgressBar::new(share).desired_width(bar.width()).fill(theme::ACCENT));
    let text = ui.painter().layout_no_wrap(format!("{value}%"), theme::regular(12.0), Color32::WHITE);
    // the bar never draws less than its round ends
    let end = bar.left() + (bar.width() * share).max(bar.height());
    let inside = end - PADDING - text.size().x;
    let x = if inside >= bar.left() + PADDING { inside } else { end + 6.0 };
    ui.painter().galley(egui::pos2(x, bar.center().y - text.size().y / 2.0), text, Color32::WHITE);
}

fn body(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, open: &mut bool) {
    let viewed_club_id = s.viewed_club.unwrap_or(s.club);
    let human_club_id = s.career.human_club();

    // Top title bar with close button
    if widgets::dialog_title(ui, files, Some(glyphs::TEAMS), &t.text("teams-title", None)) {
        *open = false;
    }
    ui.add_space(10.0);

    ui.horizontal_top(|ui| {
        // Left Column: Club Tree, Selected Player Card, Cash
        ui.vertical(|ui| {
            ui.set_width(310.0);
            left_column(s, ui, t, files, viewed_club_id, human_club_id);
        });

        ui.add_space(12.0);

        // Right Column: Club Header, Toolbar, Squad Table, Bottom Actions
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            right_column(s, ui, t, files, viewed_club_id, human_club_id, open);
        });
    });
}

fn left_column(
    s: &mut CareerScreen,
    ui: &mut egui::Ui,
    t: &Translator,
    files: &GameFiles,
    viewed: ClubId,
    human_club_id: Option<ClubId>,
) {
    // Search filter input
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut s.teams_search)
                .hint_text(t.text("teams-search-placeholder", None))
                .desired_width(ui.available_width()),
        );
    });
    ui.add_space(6.0);

    // Club Tree in scroll area
    let mut picked_club = None;
    egui::Frame::new().fill(theme::OUTER).inner_margin(6).corner_radius(4).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical().id_salt("teams-tree").max_height(280.0).show(ui, |ui| {
            if let Some(c) = club_tree(ui, t, files, &s.career.world, &s.teams_search, viewed, false) {
                picked_club = Some(c);
            }
        });
    });
    if let Some(c) = picked_club {
        s.viewed_club = Some(c);
        s.teams_selected_player = None;
    }

    ui.add_space(8.0);

    // Selected Player Card
    let squad = listed_squad(&s.career.world, viewed);
    let selected_player_id = s.teams_selected_player.filter(|p| squad.contains(p)).or_else(|| squad.first().copied());

    if let Some(player_id) = selected_player_id {
        player_card(ui, t, files, &s.career.world, &s.career.runtime.clock, &mut s.teams_player_tab, player_id);
    }

    // Cash label at bottom
    if let Some(human_club) = human_club_id {
        let cash = s.career.world.club(human_club).cash;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if layout::current() == Layout::Modern {
                widgets::icon_glyph(ui, glyphs::CASH, 16.0, theme::GOOD);
            } else if let Some(uri) = files.jar_image(ui.ctx(), "aicons/iconmoneys.png") {
                ui.add(egui::Image::new(uri).fit_to_exact_size(egui::vec2(16.0, 16.0)));
            }
            ui.label(
                egui::RichText::new(t.text("teams-cash", Some(&args([("amount", format::money(t, cash))]))))
                    .font(theme::bold(12.0))
                    .color(theme::GOOD),
            );
        });
    }
}

/// The clubs by country, division and regionals (`iA`'s tree); with `internationals`, the clubs
/// of no league after them ("Internacionais", `ah.kn()` false), as `a.h` and `a.jH` list them.
pub(crate) fn club_tree(
    ui: &mut egui::Ui,
    t: &Translator,
    files: &GameFiles,
    world: &World,
    search_query: &str,
    viewed: ClubId,
    internationals: bool,
) -> Option<ClubId> {
    let mut clicked_club = None;
    let query = search_query.trim().to_lowercase();

    for &country_id in &world.game.league_countries {
        let country = world.country(country_id);
        let code = countries::country(country.country).map(|c| c.code.to_lowercase()).unwrap_or_default();
        let country_name = t.text(&format!("country-{code}"), None);

        // Check if country or any club matches search query
        let matches_country = query.is_empty() || country_name.to_lowercase().contains(&query);

        let mut matching_divisions: Vec<(CompetitionId, Vec<ClubId>)> = Vec::new();
        for &league_id in &country.divisions {
            let comp = world.competition(league_id);
            if let Some(stage_id) = comp.league {
                let clubs = world.stage(stage_id).clubs.clone();
                let filtered: Vec<ClubId> = clubs
                    .into_iter()
                    .filter(|&c| matches_country || world.club(c).name.to_lowercase().contains(&query))
                    .collect();
                if !filtered.is_empty() {
                    matching_divisions.push((league_id, filtered));
                }
            }
        }

        let matching_regionals: Vec<ClubId> = country
            .list_hw
            .iter()
            .copied()
            .filter(|&c| matches_country || world.club(c).name.to_lowercase().contains(&query))
            .collect();

        if matching_divisions.is_empty() && matching_regionals.is_empty() {
            continue;
        }

        let id = ui.make_persistent_id(format!("country-node-{}", country_id.0));
        let open_by_default = !query.is_empty() || country.clubs.contains(&viewed);

        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open_by_default)
            .show_header(ui, |ui| {
                flag(ui, files, country.country, 14.0);
                ui.label(egui::RichText::new(&country_name).font(theme::bold(12.0)));
            })
            .body(|ui| {
                for (league_id, mut clubs) in matching_divisions {
                    let div_name = widgets::competition_name(t, world, league_id);
                    let div_id = ui.make_persistent_id(format!("league-node-{}", league_id.0));
                    let div_open = !query.is_empty() || clubs.contains(&viewed);

                    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), div_id, div_open)
                        .show_header(ui, |ui| {
                            ui.label(egui::RichText::new(&div_name).font(theme::regular(11.0)).color(theme::MUTED));
                        })
                        .body(|ui| {
                            clubs.sort_by(|&a, &b| world.club(a).name.cmp(&world.club(b).name));
                            for c in clubs {
                                if club_row(ui, files, world, c, viewed) {
                                    clicked_club = Some(c);
                                }
                            }
                        });
                }

                if !matching_regionals.is_empty() {
                    let reg_id = ui.make_persistent_id(format!("reg-node-{}", country_id.0));
                    let reg_open = !query.is_empty() || matching_regionals.contains(&viewed);
                    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), reg_id, reg_open)
                        .show_header(ui, |ui| {
                            ui.label(egui::RichText::new(t.text("teams-regionals", None)).font(theme::regular(11.0)).color(theme::MUTED));
                        })
                        .body(|ui| {
                            let mut regs = matching_regionals.clone();
                            regs.sort_by(|&a, &b| world.club(a).name.cmp(&world.club(b).name));
                            for c in regs {
                                if club_row(ui, files, world, c, viewed) {
                                    clicked_club = Some(c);
                                }
                            }
                        });
                }
            });
    }

    if internationals {
        let mut others: Vec<ClubId> = world
            .game
            .clubs
            .iter()
            .copied()
            .filter(|&c| !world.club(c).league_club)
            .filter(|&c| query.is_empty() || world.club(c).name.to_lowercase().contains(&query))
            .collect();
        if !others.is_empty() {
            others.sort_by(|&a, &b| world.club(a).name.cmp(&world.club(b).name));
            let id = ui.make_persistent_id("internationals-node");
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, !query.is_empty())
                .show_header(ui, |ui| {
                    ui.label(egui::RichText::new(t.text("friendly-internationals", None)).font(theme::bold(12.0)));
                })
                .body(|ui| {
                    for c in others {
                        if club_row(ui, files, world, c, viewed) {
                            clicked_club = Some(c);
                        }
                    }
                });
        }
    }

    clicked_club
}

fn club_row(ui: &mut egui::Ui, files: &GameFiles, world: &World, club: ClubId, viewed: ClubId) -> bool {
    let name = &world.club(club).name;
    let selected = club == viewed;
    let mut clicked = false;

    ui.horizontal(|ui| {
        crest(ui, files, world, club, 16.0);
        if ui.selectable_label(selected, name).clicked() {
            clicked = true;
        }
    });

    clicked
}

fn player_card(
    ui: &mut egui::Ui,
    t: &Translator,
    files: &GameFiles,
    world: &World,
    clock: &neofoot_model::clock::Clock,
    tab: &mut usize,
    player_id: PlayerId,
) {
    let p = world.player(player_id);

    egui::Frame::new().fill(theme::PANEL).inner_margin(8).corner_radius(4).stroke(Stroke::new(1.0, theme::BORDER)).show(ui, |ui| {
        // Player header
        ui.horizontal(|ui| {
            flag(ui, files, p.country, 14.0);
            let pos = widgets::position_with_role(t, world, player_id);
            ui.label(egui::RichText::new(format!("{} - {pos}", p.name)).font(theme::bold(12.0)));
            if p.star || p.world_class {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                widgets::paint_star(ui, files, rect, p.star, p.world_class);
            }
        });
        ui.add_space(4.0);

        // Tabs: Info | Carreira
        if let Some(i) = controls::tabs(ui, &[t.text("teams-tab-info", None), t.text("teams-tab-career", None)], *tab) {
            *tab = i;
        }
        ui.separator();

        if *tab == 0 {
            // Tab Info
            egui::Grid::new("teams-player-info").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                if !world.game.individual_skills {
                    ui.label(egui::RichText::new(t.text("teams-player-strength", Some(&args([("strength", p.strength.to_string())])))).font(theme::bold(11.0)));
                } else {
                    ui.label("");
                }
                ui.label(egui::RichText::new(t.text("teams-player-age", Some(&args([("age", p.age.to_string())])))).font(theme::bold(11.0)));
                ui.end_row();

                ui.label(t.text("teams-player-games", Some(&args([("games", p.career_games.to_string())]))));
                ui.label(t.text("teams-player-goals", Some(&args([("goals", p.career_goals.to_string())]))));
                ui.end_row();

                ui.label(t.text("teams-player-pass", Some(&args([("value", format::money(t, p.market_value as i64))]))));
                ui.label(t.text("teams-player-salary", Some(&args([("salary", format::money(t, p.salary as i64))]))));
                ui.end_row();

                let traits = format!("{} / {}", widgets::trait_short(t, p.trait1), widgets::trait_short(t, p.trait2));
                ui.label(traits);
                ui.label(widgets::side_short(t, p.side));
                ui.end_row();
            });

            if p.injured_until > world.today_millis() {
                ui.add_space(4.0);
                let date = format::date(t, clock, p.injured_until);
                ui.label(egui::RichText::new(t.text("teams-player-injury-end", Some(&args([("date", date)])))).color(theme::BAD));
            }
        } else {
            // Tab Carreira
            egui::ScrollArea::vertical().id_salt("teams-player-career").max_height(140.0).show(ui, |ui| {
                egui::Grid::new("teams-career-table").striped(true).spacing([6.0, 2.0]).show(ui, |ui| {
                    ui.label(egui::RichText::new(t.text("teams-career-col-year", None)).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(t.text("teams-career-col-club", None)).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(t.text("teams-career-col-games", None)).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(t.text("teams-career-col-goals", None)).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(t.text("teams-career-col-yellow", None)).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(t.text("teams-career-col-red", None)).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(t.text("teams-career-col-injury", None)).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(t.text("teams-career-col-assists", None)).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(t.text("teams-career-col-average", None)).font(theme::bold(10.0)));
                    ui.end_row();

                    let mut tot_games = 0;
                    let mut tot_goals = 0;
                    let mut tot_yellow = 0;
                    let mut tot_red = 0;
                    let mut tot_injuries = 0;
                    let mut tot_assists = 0;
                    let mut tot_rating_sum = 0.0;
                    let mut tot_rated_games = 0;

                    for stat in p.season_stats.iter().rev().take(10) {
                        tot_games += stat.games;
                        tot_goals += stat.goals;
                        tot_yellow += stat.yellow_cards;
                        tot_red += stat.red_cards;
                        tot_injuries += stat.injuries;
                        tot_assists += stat.assists;
                        tot_rating_sum += stat.rating_sum;
                        tot_rated_games += stat.rated_games;

                        ui.label(stat.season.to_string());
                        let club_name = if stat.club_id >= 0 && (stat.club_id as usize) < world.clubs.len() {
                            world.club(ClubId(stat.club_id as u32)).name.clone()
                        } else {
                            t.text("teams-career-promoted", None)
                        };
                        ui.label(club_name);
                        ui.label(stat.games.to_string());
                        ui.label(stat.goals.to_string());
                        ui.label(stat.yellow_cards.to_string());
                        ui.label(stat.red_cards.to_string());
                        ui.label(stat.injuries.to_string());
                        ui.label(stat.assists.to_string());
                        let avg = if stat.rated_games > 0 { format!("{:.1}", stat.rating_sum / stat.rated_games as f64) } else { "-".to_owned() };
                        ui.label(avg);
                        ui.end_row();
                    }

                    // Total carreira row
                    ui.label(egui::RichText::new(t.text("teams-career-total", None)).font(theme::bold(10.0)));
                    ui.label("");
                    ui.label(egui::RichText::new(tot_games.to_string()).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(tot_goals.to_string()).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(tot_yellow.to_string()).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(tot_red.to_string()).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(tot_injuries.to_string()).font(theme::bold(10.0)));
                    ui.label(egui::RichText::new(tot_assists.to_string()).font(theme::bold(10.0)));
                    let tot_avg = if tot_rated_games > 0 { format!("{:.1}", tot_rating_sum / tot_rated_games as f64) } else { "-".to_owned() };
                    ui.label(egui::RichText::new(tot_avg).font(theme::bold(10.0)));
                    ui.end_row();
                });
            });
        }
    });
}

fn right_column(
    s: &mut CareerScreen,
    ui: &mut egui::Ui,
    t: &Translator,
    files: &GameFiles,
    viewed: ClubId,
    human_club_id: Option<ClubId>,
    open: &mut bool,
) {
    let crowd = match s.teams_crowd {
        Some((club, crowd)) if club == viewed => crowd,
        _ => {
            let crowd = view::average_home_crowd(&s.career.world, viewed);
            s.teams_crowd = Some((viewed, crowd));
            crowd
        }
    };

    // Club Header Panel (`wf`)
    let mut tool = None;
    egui::Frame::new().fill(theme::PANEL_HIGH).inner_margin(12).corner_radius(6).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let world = &s.career.world;
        let club = world.club(viewed);
        let header = ui.horizontal(|ui| {
            // drawn after the rest, in the middle of the height the club's data takes
            let crest_left = ui.allocate_exact_size(egui::vec2(CREST, CREST), egui::Sense::hover()).0.left();
            ui.add_space(10.0);
            ui.vertical(|ui| {
                // the bars stay in place from one club to the next, unless its data is longer
                ui.set_min_width(CLUB_DATA);
                ui.label(egui::RichText::new(&club.name).font(theme::bold(18.0)).color(Color32::WHITE));
                let coach_name = club.coach.map(|c| world.coach(c).name.clone()).unwrap_or_else(|| t.text("teams-coach-interim", None));
                ui.label(egui::RichText::new(format!("{} {coach_name}", t.text("teams-coach", None))).font(theme::regular(12.0)).color(theme::MUTED));

                ui.horizontal(|ui| {
                    let rep_key = REPUTATIONS[club.reputation.clamp(0, 5) as usize];
                    ui.label(egui::RichText::new(t.text(rep_key, None)).font(theme::bold(11.0)).color(theme::ACCENT));
                    ui.label("•");

                    if let Some(country_id) = find_club_country(world, viewed) {
                        flag(ui, files, country_id, 14.0);
                        let code = countries::country(country_id).map(|c| c.code.to_lowercase()).unwrap_or_default();
                        let c_name = t.text(&format!("country-{code}"), None);
                        // the state only for Brazilian clubs: elsewhere `state` is meaningless
                        let display_country = match BRAZILIAN_STATES.get(club.state as usize) {
                            Some(state) if country_id == 29 => format!("{c_name} ({state})"),
                            _ => c_name,
                        };
                        ui.label(egui::RichText::new(display_country).font(theme::regular(11.0)));
                    }
                });

                let squad_value: i64 = club.squad.iter().map(|&p| world.player(p).market_value as i64).sum();
                ui.label(
                    egui::RichText::new(t.text("teams-squad-value", Some(&args([("value", format::money(t, squad_value))]))))
                        .font(theme::bold(11.0))
                        .color(theme::GOOD),
                );
            });

            // after the club's data, the confidence bars, one under the other, and the club's tools under them
            let (board, fans) = if let Some(coach) = club.coach {
                (world.coach(coach).board_confidence, world.coach(coach).fan_support)
            } else {
                (90, 80)
            };
            let bars = [(t.text("teams-board-confidence", None), board), (t.text("teams-fan-confidence", None), fans)];
            // both bars start after the longest name
            let label_width = bars.iter().map(|(name, _)| ui.painter().layout_no_wrap(name.clone(), theme::regular(11.0), theme::TEXT).size().x).fold(0.0, f32::max).ceil();
            let block_width = label_width + CONFIDENCE_GAP + CONFIDENCE_BAR;
            ui.add_space(24.0);
            let bars_right = ui.vertical(|ui| {
                for (name, value) in bars {
                    let (row, _) = ui.allocate_exact_size(egui::vec2(block_width, 18.0), egui::Sense::hover());
                    ui.painter().text(row.left_center(), egui::Align2::LEFT_CENTER, name, theme::regular(11.0), theme::TEXT);
                    let bar = egui::Rect::from_min_max(egui::pos2(row.right() - CONFIDENCE_BAR, row.top()), row.max);
                    confidence_bar(ui, bar, value);
                }
                ui.add_space(2.0);
                tool = club_tools(ui, t);
            }).response.rect.right();
            (crest_left, bars_right)
        });
        let (crest_left, bars_right) = header.inner;
        let row = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), header.response.rect.y_range());
        let place = egui::Rect::from_min_size(egui::pos2(crest_left, row.center().y - CREST / 2.0), egui::vec2(CREST, CREST));
        crest(&mut ui.new_child(egui::UiBuilder::new().max_rect(place)), files, world, viewed, CREST);
        stadium(ui, egui::Rect::from_min_max(egui::pos2(bars_right + STADIUM_GAP, row.top()), row.max), t, files, world, viewed, crowd);
    });

    if let Some(tool) = tool {
        open_tool(s, tool, viewed);
    }

    ui.add_space(6.0);

    // Squad Table (`b.U`)
    // its own scope: the table takes the spacing away for its rows only
    ui.scope(|ui| squad_table(s, ui, t, files, viewed));

    ui.add_space(TABLE_GAP);

    // Bottom Action Buttons: Empréstimo, Comprar, Fazer oferta, Fechar (or Renovar if own club)
    ui.horizontal(|ui| {
        // the squad table above takes the spacing away; the buttons get it back
        ui.spacing_mut().item_spacing.x = 10.0;
        let is_own_club = human_club_id == Some(viewed);
        let squad = listed_squad(&s.career.world, viewed);
        let selected_player_id = s.teams_selected_player.filter(|p| squad.contains(p)).or_else(|| squad.first().copied());
        let selected_player = selected_player_id.map(|p| s.career.world.player(p));

        if is_own_club {
            let renew_enabled = selected_player_id.is_some();
            if controls::button(ui, &t.text("contract-title", None), controls::Kind::Secondary, renew_enabled).clicked() {
                if let Some(p) = selected_player_id {
                    s.contract_state = Some(contract::ContractState::new(&s.career.world, p));
                    s.contract_open = true;
                }
            }
        } else {
            let loan_enabled = selected_player.map(|p| p.listed_for_loan).unwrap_or(false);
            let buy_enabled = selected_player.map(|p| p.listed_for_sale).unwrap_or(false);
            let offer_enabled = selected_player_id.is_some();

            if controls::button(ui, &t.text("teams-button-loan", None), controls::Kind::Secondary, loan_enabled).on_hover_text(t.text("teams-action-loan-tooltip", None)).clicked() {
                if let Some(p) = selected_player_id {
                    s.offer_state = Some(offer::OfferState::new_loan(&s.career.world, p));
                    s.offer_open = true;
                }
            }

            if controls::button(ui, &t.text("teams-button-buy", None), controls::Kind::Secondary, buy_enabled).on_hover_text(t.text("teams-action-buy-tooltip", None)).clicked() {
                if let Some(p) = selected_player_id {
                    s.offer_state = Some(offer::OfferState::new_buy_listed(&s.career.world, p));
                    s.offer_open = true;
                }
            }

            if controls::button(ui, &t.text("teams-button-offer", None), controls::Kind::Primary, offer_enabled).on_hover_text(t.text("teams-action-offer-tooltip", None)).clicked() {
                if let Some(p) = selected_player_id {
                    s.offer_state = Some(offer::OfferState::new(&s.career.world, p));
                    s.offer_open = true;
                }
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if controls::button(ui, &t.text("teams-button-close", None), controls::Kind::Secondary, true).clicked() {
                *open = false;
            }
        });
    });
}

/// The club's stadium at the right of `room`, its drawing centered with the crest, and before it
/// its name, seats and average crowd. Not in the original.
fn stadium(ui: &egui::Ui, room: egui::Rect, t: &Translator, files: &GameFiles, world: &World, club: ClubId, crowd: Option<i32>) {
    let club = world.club(club);
    let Some(ground) = club.stadium.map(|id| world.stadium(id)) else { return };
    let painter = ui.painter();
    let seats: i64 = ground.capacity.iter().map(|&n| n as i64).sum();
    let facts = [
        (t.text("teams-stadium-capacity", None), format::thousands(t, seats)),
        (t.text("teams-stadium-crowd", None), crowd.map_or_else(|| "-".to_owned(), |n| format::thousands(t, n as i64))),
    ]
    .map(|(name, value)| (painter.layout_no_wrap(name, theme::regular(11.0), theme::MUTED), painter.layout_no_wrap(value, theme::bold(12.0), theme::TEXT)));
    const VALUE_GAP: f32 = 7.0;
    let facts_width = facts.iter().map(|(name, value)| name.size().x + VALUE_GAP + value.size().x).fold(0.0, f32::max);

    // in a narrow window the drawing shrinks, and goes without the texts if they still do not fit
    let texts_fit = room.width() >= facts_width + STADIUM_GAP + STADIUM_MIN_WIDTH;
    let width = STADIUM_WIDTH.min(if texts_fit { room.width() - facts_width - STADIUM_GAP } else { room.width() });
    if width < STADIUM_MIN_WIDTH {
        return;
    }
    // over a part of the header's margins
    let area = egui::Rect::from_min_max(egui::pos2(room.right() - width, room.top() - 8.0), room.max + egui::vec2(0.0, 8.0));
    widgets::glow(ui, area.center(), area.size() * 0.55);
    let image = egui::Image::new(files.stadium(ui.ctx(), &club.file_ref)).show_loading_spinner(false);
    if let Some(size) = image.load_and_calc_size(ui, area.size()) {
        image.paint_at(ui, egui::Rect::from_center_size(area.center(), size));
    }
    if !texts_fit {
        return;
    }
    let right = area.left() - STADIUM_GAP;
    // a long name gets smaller before it is cut
    let name_width = right - room.left();
    let fits = |size: &f32| painter.layout_no_wrap(ground.name.clone(), theme::bold(*size), Color32::WHITE).size().x <= name_width;
    let font = theme::bold([14.0, 13.0, 12.0].into_iter().find(fits).unwrap_or(11.0));
    let name = widgets::fit_text(painter, &ground.name, font.clone(), name_width);
    let place = painter.text(egui::pos2(right, room.center().y - 23.0), egui::Align2::RIGHT_CENTER, &name, font, Color32::WHITE);
    if name != ground.name {
        ui.interact(place, ui.scope_id().with("stadium-name"), egui::Sense::hover()).on_hover_text(&ground.name);
    }
    for (i, (name, value)) in facts.into_iter().enumerate() {
        let y = room.center().y + 2.0 + 22.0 * i as f32;
        let value_left = right - value.size().x;
        let name_left = value_left - VALUE_GAP - name.size().x;
        painter.galley(egui::pos2(name_left, y - name.size().y / 2.0), name, theme::MUTED);
        painter.galley(egui::pos2(value_left, y - value.size().y / 2.0), value, theme::TEXT);
    }
}

/// The buttons of the club's toolbar (`wg`).
#[derive(Clone, Copy)]
enum Tool {
    Matches,
    Trophies,
    Record,
    Transfers,
    Youth,
}

/// The club's toolbar; the button clicked, if any.
fn club_tools(ui: &mut egui::Ui, t: &Translator) -> Option<Tool> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        for (tool, glyph, name) in [
            (Tool::Matches, glyphs::CALENDAR, "calendar-title"),
            (Tool::Trophies, glyphs::TROPHY, "trophies-title"),
            (Tool::Record, glyphs::CLUB_RECORD, "home-club-record"),
            (Tool::Transfers, glyphs::MARKET, "teams-transfers"),
            (Tool::Youth, glyphs::YOUTH, "toolbar-youth"),
        ] {
            if widgets::icon_button(ui, glyph, 20.0, theme::TEXT, true).on_hover_text(t.text(name, None)).clicked() {
                clicked = Some(tool);
            }
        }
    });
    clicked
}

/// Opens the window of a toolbar's button, on this club's.
fn open_tool(s: &mut CareerScreen, tool: Tool, club: ClubId) {
    match tool {
        Tool::Matches => {
            s.calendar_club = Some(club);
            s.calendar_open = true;
        }
        Tool::Trophies => {
            s.trophies_club = Some(club);
            s.trophies_open = true;
        }
        // iA.qP(): the club's record (a.hw)
        Tool::Record => s.club_history = Some(club),
        // iA.sC(): the transfers (a.hC(ah, 0))
        Tool::Transfers => {
            s.history_club = Some(club);
            s.history_from = Some(club);
            s.history_open = true;
        }
        Tool::Youth => {
            s.youth_state = Some(youth::YouthState::new(club));
            s.youth_open = true;
        }
    }
}

fn squad_table(s: &mut CareerScreen, ui: &mut egui::Ui, t: &Translator, files: &GameFiles, viewed: ClubId) {
    let world = &s.career.world;
    let competition = match s.teams_next_competition {
        Some((club, competition)) if club == viewed => competition,
        _ => {
            let competition = next_competition(world, viewed);
            s.teams_next_competition = Some((viewed, competition));
            competition
        }
    };
    let skills = world.game.individual_skills;
    let squad = listed_squad(world, viewed);

    let mut columns: Vec<(&str, f32)> = vec![
        ("squad-column-position", 24.0),
        ("", 24.0), // flag
        ("squad-column-name", 160.0),
        ("squad-column-side", 26.0),
    ];

    if skills {
        for key in [
            "squad-column-goalkeeping",
            "squad-column-defending",
            "squad-column-playmaking",
            "squad-column-finishing",
            "squad-column-speed",
            "squad-column-technique",
            "squad-column-passing",
        ] {
            columns.push((key, 32.0));
        }
    } else {
        columns.push(("squad-column-strength", 30.0));
    }
    // not in the original, which has the columns "V" and "E" at the end instead: being for sale or
    // for loan is among the marks after the name
    columns.push(("squad-column-rating", 48.0));

    columns.extend([
        ("squad-column-salary", 80.0),
        ("squad-column-value", 80.0),
        ("squad-column-traits", 55.0),
        ("squad-column-career-goals", 32.0),
        ("squad-column-assists", 30.0),
        ("squad-column-age", 32.0),
    ]);

    let fixed: f32 = columns.iter().filter(|(k, _)| *k != "squad-column-name").map(|(_, w)| w).sum();
    let name_width = (ui.available_width() - fixed - 2.0).max(120.0);
    let widths: Vec<f32> = columns.iter().map(|(k, w)| if *k == "squad-column-name" { name_width } else { *w }).collect();
    let total: f32 = widths.iter().sum();

    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    let ctx = ui.ctx().clone();

    // Table Header
    let (header, _) = ui.allocate_exact_size(egui::vec2(total, 24.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(header, 0.0, theme::PANEL);
    painter.line_segment([header.left_bottom(), header.right_bottom()], Stroke::new(1.0, theme::GRID));

    let mut x = header.left();
    for ((key, _), w) in columns.iter().zip(&widths) {
        let cell = egui::Rect::from_min_size(egui::pos2(x, header.top()), egui::vec2(*w, header.height()));
        painter.line_segment([cell.right_top(), cell.right_bottom()], Stroke::new(1.0, theme::GRID));
        if !key.is_empty() {
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, t.text(key, None), theme::regular(11.0), theme::TEXT);
        }
        x += w;
    }

    let mut current = s.teams_selected_player.or_else(|| squad.first().copied());
    let moved = widgets::arrow_row(ui, squad.len(), current.and_then(|p| squad.iter().position(|&x| x == p))).map(|i| squad[i]);
    current = moved.or(current);
    let mut clicked = moved;
    let mut opened = None;

    // down to the buttons, which stay on the window's bottom edge
    let rows_height = (ui.available_height() - TABLE_GAP - BUTTONS_HEIGHT).max(120.0);
    egui::ScrollArea::vertical().id_salt("teams-squad-scroll").max_height(rows_height).auto_shrink([true, false]).show(ui, |ui| {
        for (i, &p) in squad.iter().enumerate() {
            let (rect, response) = ui.allocate_exact_size(egui::vec2(total, 20.0), egui::Sense::click());
            if moved == Some(p) {
                ui.scroll_to_rect(rect, None);
            }
            if response.clicked() {
                clicked = Some(p);
                current = Some(p);
            }
            if response.double_clicked() {
                opened = Some(p);
            }
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            if !ui.is_rect_visible(rect) {
                continue;
            }

            let pl = world.player(p);
            let base = if i % 2 == 0 { theme::PANEL } else { theme::ROW_ALT };
            let hover = motion::toward(&ctx, response.id, response.hovered(), motion::HOVER);
            let select = motion::toward(&ctx, response.id.with("sel"), current == Some(p), motion::SELECT);

            let painter = ui.painter();
            painter.rect_filled(rect, 0.0, motion::mix(motion::mix(base, theme::HOVER, hover), theme::SELECTION, select));

            if select > 0.0 {
                let mark = egui::Rect::from_center_size(egui::pos2(rect.left() + 1.5, rect.center().y), egui::vec2(3.0, rect.height() * select));
                painter.rect_filled(mark, 0.0, theme::ACCENT);
            }

            let mut cur_x = rect.left();

            // P (position)
            let w_pos = widths[0];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_pos, rect.height()));
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, widgets::position_short(t, pl.position), theme::bold(10.0), theme::TEXT);
            cur_x += w_pos;

            // Flag
            let w_flag = widths[1];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_flag, rect.height()));
            if let Some(uri) = files.jar_image(&ctx, &format!("aflags/{}.png", pl.country)) {
                let img_rect = egui::Rect::from_center_size(cell.center(), egui::vec2(13.0, 13.0));
                egui::Image::new(uri).paint_at(ui, img_rect);
            }
            cur_x += w_flag;

            // Name
            let w_name = widths[2];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_name, rect.height()));
            let name_color = if pl.listed_for_sale { theme::TEXT_BLUE } else { theme::TEXT };
            let marks = player_status(world, &s.career.runtime.clock, t, competition, p);
            let marks_width = MARK_STEP * marks.len().min(MARKS) as f32;
            let star_width = if pl.star || pl.world_class { 14.0 } else { 0.0 };
            let name = widgets::fit_text(&painter, &pl.name, theme::regular(11.0), w_name - 8.0 - marks_width - star_width);
            let name_rect = painter.text(egui::pos2(cell.left() + 4.0, cell.center().y), egui::Align2::LEFT_CENTER, name, theme::regular(11.0), name_color);
            let marks_rect = egui::Rect::from_min_size(egui::pos2(name_rect.right() + 4.0, rect.top()), egui::vec2(marks_width, rect.height()));
            for (i, (mark, _)) in marks.iter().take(MARKS).enumerate() {
                let center = egui::pos2(marks_rect.left() + MARK_STEP * (i as f32 + 0.5), cell.center().y);
                paint_mark(painter, egui::Rect::from_center_size(center, egui::vec2(MARK, MARK)), *mark);
            }
            if !marks.is_empty() && response.hover_pos().is_some_and(|pos| marks_rect.contains(pos)) {
                let tips: Vec<&str> = marks.iter().map(|(_, tip)| tip.as_str()).collect();
                response.clone().on_hover_text_at_pointer(tips.join("\n"));
            }
            if pl.star || pl.world_class {
                let star_rect = egui::Rect::from_center_size(egui::pos2(cell.right() - 8.0, cell.center().y), egui::vec2(10.0, 10.0));
                widgets::paint_star(ui, files, star_rect, pl.star, pl.world_class);
            }
            cur_x += w_name;

            // L (Side)
            let w_side = widths[3];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_side, rect.height()));
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, widgets::side_short(t, pl.side), theme::regular(10.0), theme::TEXT);
            cur_x += w_side;

            let mut col_idx = 4;
            if skills {
                for attr_id in [
                    attribute::GOALKEEPING,
                    attribute::DEFENDING,
                    attribute::PLAYMAKING,
                    attribute::FINISHING,
                    attribute::SPEED,
                    attribute::TECHNIQUE,
                    attribute::PASSING,
                ] {
                    let w_attr = widths[col_idx];
                    let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_attr, rect.height()));
                    let val = pl.attributes[attr_id as usize];
                    painter.text(cell.center(), egui::Align2::CENTER_CENTER, val.to_string(), theme::regular(10.0), theme::TEXT);
                    cur_x += w_attr;
                    col_idx += 1;
                }
            } else {
                let w_str = widths[col_idx];
                let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_str, rect.height()));
                painter.text(cell.center(), egui::Align2::CENTER_CENTER, pl.strength.to_string(), theme::bold(11.0), theme::TEXT);
                cur_x += w_str;
                col_idx += 1;
            }

            // Overall
            let w_rating = widths[col_idx];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_rating, rect.height()));
            let overall = neofoot_engine::tactics::best_value(world, p);
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, overall.to_string(), theme::bold(11.0), theme::rating_color(overall));
            cur_x += w_rating;
            col_idx += 1;

            // Salário
            let w_sal = widths[col_idx];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_sal, rect.height()));
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, format::money(t, pl.salary as i64), theme::regular(10.0), theme::TEXT);
            cur_x += w_sal;
            col_idx += 1;

            // Valor
            let w_val = widths[col_idx];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_val, rect.height()));
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, format::money(t, pl.market_value as i64), theme::regular(10.0), theme::TEXT);
            cur_x += w_val;
            col_idx += 1;

            // Car.
            let w_car = widths[col_idx];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_car, rect.height()));
            let traits_str = format!("{}/{}", widgets::trait_short(t, pl.trait1), widgets::trait_short(t, pl.trait2));
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, traits_str, theme::regular(10.0), theme::TEXT);
            cur_x += w_car;
            col_idx += 1;

            // GC (Career goals)
            let w_gc = widths[col_idx];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_gc, rect.height()));
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, pl.career_goals.to_string(), theme::regular(10.0), theme::TEXT);
            cur_x += w_gc;
            col_idx += 1;

            // A (Assists)
            let w_a = widths[col_idx];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_a, rect.height()));
            let (assists, _, _) = pl.season_totals(world.season());
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, assists.to_string(), theme::regular(10.0), theme::TEXT);
            cur_x += w_a;
            col_idx += 1;

            // Idade
            let w_age = widths[col_idx];
            let cell = egui::Rect::from_min_size(egui::pos2(cur_x, rect.top()), egui::vec2(w_age, rect.height()));
            painter.text(cell.center(), egui::Align2::CENTER_CENTER, pl.age.to_string(), theme::regular(10.0), theme::TEXT);
        }
    });

    if let Some(p) = clicked {
        s.teams_selected_player = Some(p);
    }
    if let Some(p) = opened {
        s.open_player = Some(p);
    }
}

fn listed_squad(world: &World, club: ClubId) -> Vec<PlayerId> {
    let mut squad = world.club(club).squad.clone();
    squad.sort_by(|&a, &b| {
        let (x, y) = (world.player(a), world.player(b));
        x.position.cmp(&y.position).then(x.style.cmp(&y.style)).then(y.strength.cmp(&x.strength)).then(y.star.cmp(&x.star))
    });
    squad
}

/// The country (`pais`) a club belongs to, looked up among every country of the game, not only
/// those with a playable league (a club of a country without one used to show as Brazilian).
fn find_club_country(world: &World, club: ClubId) -> Option<i32> {
    world.game.countries.iter().map(|&c| world.country(c)).find(|country| {
        country.clubs.contains(&club) || country.list_hw.contains(&club) || country.clubs_hv.contains(&club)
    }).map(|country| country.country)
}
