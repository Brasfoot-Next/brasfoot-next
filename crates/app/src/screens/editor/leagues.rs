//! The Leagues & State Leagues tab of the Editor: create and configure national leagues
//! (`leagues/<country>.toml`, 1..4 divisions) and Brazilian state leagues
//! (`state-leagues/<state>.toml`, 1..4 divisions), organize clubs visually across divisions by
//! level, and generate missing clubs with 1 click so any country can become a playable league.

use std::collections::BTreeSet;

use brasfoot_datapack::codes;
use brasfoot_datapack::format::{
    CLUB, CREST, DivisionFile, KITS, LeagueFile, SQUAD, StateDivisionFile, StateLeagueFile,
};
use brasfoot_i18n::{Translator, args};
use eframe::egui::{self, Color32, RichText, Stroke, vec2};

use crate::game_files::GameFiles;
use crate::screens::controls;
use crate::screens::menu;
use crate::theme;

use super::generator::generate_club;
use super::{
    EditorScreen, LeagueFilter, LeagueKindTab, Tab, country_label, min_teams_for_country,
    state_format_label, state_label,
};

impl EditorScreen {
    pub(super) fn show_leagues_tab(
        &mut self,
        ui: &mut egui::Ui,
        t: &Translator,
        files: &GameFiles,
    ) {
        ui.horizontal(|ui| {
            let subtabs = [
                t.text("editor-leagues-subtab-national", None),
                t.text("editor-leagues-subtab-state", None),
            ];
            let active = match self.league_kind_tab {
                LeagueKindTab::National => 0,
                LeagueKindTab::State => 1,
            };
            if let Some(idx) = controls::tabs(ui, &subtabs, active) {
                self.league_kind_tab = if idx == 0 {
                    LeagueKindTab::National
                } else {
                    LeagueKindTab::State
                };
            }
        });
        ui.add_space(10.0);

        match self.league_kind_tab {
            LeagueKindTab::National => self.show_national_leagues(ui, t, files),
            LeagueKindTab::State => self.show_state_leagues(ui, t, files),
        }
    }

    fn show_national_leagues(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        let total = ui.available_width();
        let avail_h = ui.available_height();
        let wide = total >= 860.0;
        if wide {
            let sidebar_w = 280.0;
            let gap = 12.0;
            let detail_w = (total - sidebar_w - gap).max(380.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    vec2(sidebar_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(sidebar_w);
                        self.national_leagues_sidebar(ui, t, files);
                    },
                );
                ui.allocate_ui_with_layout(
                    vec2(detail_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(detail_w);
                        self.national_league_detail(ui, t, files);
                    },
                );
            });
        } else {
            self.national_leagues_sidebar(ui, t, files);
            ui.add_space(12.0);
            self.national_league_detail(ui, t, files);
        }
    }

    fn national_leagues_sidebar(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        menu::panel().show(ui, |ui| {
            let inner_w = ui.available_width();
            ui.set_max_width(inner_w);
            ui.set_min_width(inner_w);
            ui.add(
                egui::TextEdit::singleline(&mut self.league_search)
                    .hint_text(t.text("editor-league-search-hint", None))
                    .desired_width((ui.available_width() - 16.0).max(40.0)),
            );
            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let filters = [
                    (LeagueFilter::All, "editor-league-filter-all"),
                    (LeagueFilter::Playable, "editor-league-filter-playable"),
                    (LeagueFilter::Configured, "editor-league-filter-configured"),
                    (LeagueFilter::NeedsTeams, "editor-league-filter-needs-teams"),
                ];
                for (f, key) in filters {
                    if controls::tab(ui, &t.text(key, None), self.league_filter == f, true, "").clicked() {
                        self.league_filter = f;
                    }
                }
            });
            ui.add_space(6.0);

            let query = deunicode::deunicode(&self.league_search).to_lowercase();
            let mut rows: Vec<(String, String, usize, usize, usize, bool)> = codes::COUNTRY_FIFA
                .iter()
                .filter_map(|&code| {
                    let name = country_label(t, code);
                    if !query.is_empty() {
                        let hay = deunicode::deunicode(&name).to_lowercase();
                        if !hay.contains(&query) && !code.to_lowercase().contains(&query) {
                            return None;
                        }
                    }
                    let count = self.country_club_count(code);
                    let needed = min_teams_for_country(code);
                    let playable = count >= needed;
                    let divs = self
                        .composed
                        .content
                        .leagues
                        .get(code)
                        .map_or(0, |l| l.divisions.len());
                    match self.league_filter {
                        LeagueFilter::All => {}
                        LeagueFilter::Playable if !playable => return None,
                        LeagueFilter::Configured if divs == 0 => return None,
                        LeagueFilter::NeedsTeams if playable => return None,
                        _ => {}
                    }
                    let modified = self.is_league_modified(code);
                    Some((code.to_owned(), name, count, needed, divs, modified))
                })
                .collect();

            rows.sort_by(|a, b| {
                (b.2 >= b.3)
                    .cmp(&(a.2 >= a.3))
                    .then_with(|| b.2.cmp(&a.2))
                    .then_with(|| a.1.cmp(&b.1))
            });

            let mut clicked = None;
            egui::Frame::new()
                .fill(theme::OUTER)
                .corner_radius(8)
                .inner_margin(6)
                .show(ui, |ui| {
                    let list_w = ui.available_width();
                    ui.set_max_width(list_w);
                    ui.set_min_width(list_w);
                    let row_w = (list_w - 10.0).max(80.0);
                    egui::ScrollArea::vertical()
                        .id_salt("editor-national-leagues-scroll")
                        .min_scrolled_height(460.0)
                        .max_height(520.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (code, name, count, needed, divs, modified) in &rows {
                                let selected = self.selected_league_country == *code;
                                let row_rect = ui.available_rect_before_wrap();
                                let row_rect = egui::Rect::from_min_size(row_rect.min, vec2(row_w, 30.0));
                                let resp = ui.interact(row_rect, ui.auto_id_with(("editor-league-row", code)), egui::Sense::click());
                                let fill = if selected {
                                    theme::SELECTION
                                } else if resp.hovered() {
                                    theme::HOVER
                                } else {
                                    Color32::TRANSPARENT
                                };
                                ui.painter().rect_filled(row_rect, 6.0, fill);
                                ui.scope_builder(egui::UiBuilder::new().max_rect(row_rect), |ui| {
                                    ui.horizontal_centered(|ui| {
                                        ui.add_space(6.0);
                                        if let Some(cid) = codes::country_id(code) {
                                            super::draw_flag(ui, files, cid, 16.0);
                                        }
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("{name} ({code})"))
                                                    .font(if selected { theme::bold(13.0) } else { theme::regular(13.0) })
                                                    .color(theme::TEXT),
                                            )
                                            .truncate(),
                                        );
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.add_space(6.0);
                                            let count_color = if count >= needed { theme::GOOD } else { theme::MUTED };
                                            ui.label(
                                                RichText::new(format!("{count}/{needed}"))
                                                    .font(theme::bold(11.0))
                                                    .color(count_color),
                                            );
                                            if *divs > 0 {
                                                super::badge(ui, &format!("{divs}D"), theme::ACCENT);
                                            }
                                            if *modified {
                                                ui.label(RichText::new("●").font(theme::bold(11.0)).color(theme::ACCENT));
                                            }
                                        });
                                    });
                                });
                                ui.allocate_rect(row_rect, egui::Sense::hover());
                                if resp.clicked() {
                                    clicked = Some(code.clone());
                                }
                            }
                        });
                });

            if let Some(code) = clicked {
                self.select_league_country(&code, t);
            }
        });
    }

    fn national_league_detail(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        let code = self.selected_league_country.clone();
        let country_name = country_label(t, &code);
        let club_count = self.country_club_count(&code);
        let needed = min_teams_for_country(&code);
        let playable = club_count >= needed;
        let is_modified = self.is_league_modified(&code);

        // Top Summary & Quick Club Generator Bar
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if let Some(cid) = codes::country_id(&code) {
                    super::draw_flag(ui, files, cid, 24.0);
                }
                ui.label(RichText::new(format!("{country_name} ({code})")).font(theme::bold(20.0)));
                let status_key = if playable {
                    "editor-league-status-playable"
                } else {
                    "editor-league-status-missing-teams"
                };
                let status_col = if playable { theme::GOOD } else { theme::BAD };
                super::badge(
                    ui,
                    &t.text(
                        status_key,
                        Some(&args([
                            ("clubs", club_count),
                            ("needed", needed),
                            ("missing", needed.saturating_sub(club_count)),
                        ])),
                    ),
                    status_col,
                );
                if is_modified {
                    super::badge(ui, &t.text("editor-badge-modified", None), theme::ACCENT);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if controls::button(ui, &t.text("editor-league-save", None), controls::Kind::Primary, true).clicked() {
                        self.save_national_league(t, files);
                    }
                    if is_modified
                        && controls::button(ui, &t.text("editor-league-restore", None), controls::Kind::Secondary, true).clicked()
                    {
                        self.restore_national_league(&code, t, files);
                    }
                });
            });

            ui.add_space(8.0);

            // Quick actions to populate clubs for this country
            ui.horizontal_wrapped(|ui| {
                if !playable {
                    let missing = needed.saturating_sub(club_count);
                    if controls::button(
                        ui,
                        &t.text("editor-league-generate-missing", Some(&args([("count", missing)]))),
                        controls::Kind::Primary,
                        true,
                    )
                    .clicked()
                    {
                        self.generate_clubs_into_country(&code, None, missing, t, files);
                    }
                }
                if controls::button(
                    ui,
                    &t.text("editor-league-generate-four", None),
                    controls::Kind::Secondary,
                    true,
                )
                .clicked()
                {
                    self.generate_clubs_into_country(&code, None, 4, t, files);
                }
                if controls::button(
                    ui,
                    &t.text("editor-league-new-club-here", None),
                    controls::Kind::Secondary,
                    true,
                )
                .clicked()
                {
                    self.club_country_filter = code.clone();
                    self.start_new_club(&code, None, t);
                    self.tab = Tab::Clubs;
                }
            });
        });

        ui.add_space(12.0);

        // Divisions Configuration Panel (1..4)
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(t.text("editor-league-divisions-title", None)).font(theme::bold(15.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let div_count = self.league_form.divisions.len();
                    if controls::button(
                        ui,
                        &t.text("editor-league-remove-division", None),
                        controls::Kind::Secondary,
                        div_count > 0,
                    )
                    .clicked()
                    {
                        self.league_form.divisions.pop();
                    }
                    if controls::button(
                        ui,
                        &t.text("editor-league-add-division", None),
                        controls::Kind::Secondary,
                        div_count < 4,
                    )
                    .clicked()
                    {
                        let next_div = (div_count + 1) as i32;
                        let default_teams = if next_div == 1 {
                            needed.max(10).min(20) as i32
                        } else {
                            10
                        };
                        self.league_form.divisions.push(DivisionFile {
                            division: next_div,
                            name: Some(format!("{} {country_name}", t.text("editor-league-default-prefix", None))),
                            division_name: Some(t.text("editor-division-default-name", Some(&args([("division", next_div)])))),
                            teams: default_teams,
                            ..DivisionFile::default()
                        });
                    }
                });
            });

            ui.add_space(8.0);

            if self.league_form.divisions.is_empty() {
                ui.label(
                    RichText::new(t.text("editor-league-using-default-format", None))
                        .font(theme::regular(13.0))
                        .color(theme::MUTED),
                );
            } else {
                for idx in 0..self.league_form.divisions.len() {
                    self.division_card(ui, t, idx);
                    ui.add_space(8.0);
                }
            }
        });

        ui.add_space(12.0);

        // Visual Club Division Organizer
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.country_division_clubs_organizer(ui, t, files, &code);
        });
    }

    fn division_card(&mut self, ui: &mut egui::Ui, t: &Translator, idx: usize) {
        let div_num = (idx + 1) as i32;
        self.league_form.divisions[idx].division = div_num;

        egui::Frame::new()
            .fill(theme::OUTER)
            .stroke(Stroke::new(1.0, theme::BORDER))
            .corner_radius(8)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(t.text("editor-division-heading", Some(&args([("division", div_num)]))))
                        .font(theme::bold(14.0))
                        .color(theme::ACCENT),
                );
                ui.add_space(6.0);

                let d = &mut self.league_form.divisions[idx];
                let mut champ_name = d.name.clone().unwrap_or_default();
                let mut div_name = d.division_name.clone().unwrap_or_default();

                // Row 1: Championship Name, Division Name, Total Teams, Turns
                ui.columns(4, |cols| {
                    cols[0].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-div-championship-name", None));
                        if ui.add(egui::TextEdit::singleline(&mut champ_name).desired_width((ui.available_width() - 16.0).max(28.0))).changed() {
                            d.name = (!champ_name.trim().is_empty()).then(|| champ_name.clone());
                        }
                    });
                    cols[1].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-div-name", None));
                        if ui.add(egui::TextEdit::singleline(&mut div_name).desired_width((ui.available_width() - 16.0).max(28.0))).changed() {
                            d.division_name = (!div_name.trim().is_empty()).then(|| div_name.clone());
                        }
                    });
                    cols[2].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-div-teams", None));
                        ui.horizontal(|ui| {
                            if controls::stepper(ui, "−", d.teams > 4).clicked() {
                                d.teams = (d.teams - 2).max(4);
                            }
                            ui.add(egui::DragValue::new(&mut d.teams).range(4..=96));
                            if controls::stepper(ui, "+", d.teams < 96).clicked() {
                                d.teams = (d.teams + 2).min(96);
                            }
                        });
                    });
                    cols[3].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-div-rounds", None));
                        menu::check_row(ui, &mut d.two_rounds, &t.text("editor-div-two-rounds", None), true);
                    });
                });

                ui.add_space(6.0);

                // Row 2: Groups, Knockout, Relegated, Direct Relegated / Promotion
                ui.columns(4, |cols| {
                    cols[0].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-div-groups", None));
                        let group_options = [0, 2, 4, 8, 12, 16];
                        let selected_text = if d.groups <= 1 {
                            t.text("editor-div-groups-none", None)
                        } else {
                            t.text("editor-div-groups-count", Some(&args([("count", d.groups)])))
                        };
                        egui::ComboBox::from_id_salt(("div-groups", idx))
                            .width(ui.available_width())
                            .selected_text(selected_text)
                            .show_ui(ui, |ui| {
                                for g in group_options {
                                    if g > 1 && d.teams / g < 2 {
                                        continue;
                                    }
                                    let lbl = if g == 0 {
                                        t.text("editor-div-groups-none", None)
                                    } else {
                                        t.text("editor-div-groups-count", Some(&args([("count", g)])))
                                    };
                                    if ui.selectable_label(d.groups == g, lbl).clicked() {
                                        d.groups = g;
                                    }
                                }
                            });
                    });
                    if d.groups > 1 && d.teams / d.groups < 2 {
                        d.groups = 0;
                    }
                    // When groups > 1 (and not overall table), `knockout_teams` is qualifiers PER GROUP.
                    let ko_options: Vec<i32> = if d.groups > 1 && !d.qualify_by_overall_table {
                        let per_group = d.teams / d.groups;
                        [0, 1, 2, 4, 8]
                            .into_iter()
                            .filter(|&k| {
                                k == 0
                                    || (k <= per_group
                                        && (k * d.groups) <= 64
                                        && (d.best_third_places || ((k * d.groups) as u32).is_power_of_two()))
                            })
                            .collect()
                    } else {
                        [0, 2, 4, 8, 16, 32]
                            .into_iter()
                            .filter(|&k| k == 0 || k <= d.teams)
                            .collect()
                    };
                    if !ko_options.contains(&d.knockout_teams) {
                        d.knockout_teams = 0;
                    }
                    cols[1].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-div-knockout", None));
                        let total_ko = if d.groups > 1 && !d.qualify_by_overall_table { d.knockout_teams * d.groups } else { d.knockout_teams };
                        let ko_text = if d.knockout_teams == 0 {
                            t.text("editor-div-knockout-none", None)
                        } else {
                            t.text("editor-div-knockout-teams", Some(&args([("count", total_ko)])))
                        };
                        egui::ComboBox::from_id_salt(("div-ko", idx))
                            .width(ui.available_width())
                            .selected_text(ko_text)
                            .show_ui(ui, |ui| {
                                for &k in &ko_options {
                                    let shown = if d.groups > 1 && !d.qualify_by_overall_table { k * d.groups } else { k };
                                    let lbl = if k == 0 {
                                        t.text("editor-div-knockout-none", None)
                                    } else {
                                        t.text("editor-div-knockout-teams", Some(&args([("count", shown)])))
                                    };
                                    if ui.selectable_label(d.knockout_teams == k, lbl).clicked() {
                                        d.knockout_teams = k;
                                    }
                                }
                            });
                    });
                    cols[2].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-div-relegated", None));
                        ui.horizontal(|ui| {
                            if controls::stepper(ui, "−", d.relegated > 0).clicked() {
                                d.relegated -= 1;
                                d.relegated_directly = d.relegated_directly.min(d.relegated);
                            }
                            ui.label(RichText::new(d.relegated.to_string()).font(theme::bold(14.0)));
                            if controls::stepper(ui, "+", d.relegated < 8).clicked() {
                                d.relegated += 1;
                                d.relegated_directly = d.relegated;
                            }
                        });
                    });
                    cols[3].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-div-options", None));
                        let mut two_legs = d.two_legged_knockout.first().copied().unwrap_or(true);
                        if menu::check_row(ui, &mut two_legs, &t.text("editor-div-ko-two-legs", None), d.knockout_teams > 0) {
                            d.two_legged_knockout = vec![two_legs; 7];
                        }
                        let mut penalties = d.tiebreak == 0;
                        if menu::check_row(ui, &mut penalties, &t.text("editor-div-penalties", None), true) {
                            d.tiebreak = if penalties { 0 } else { 1 };
                        }
                    });
                });
            });
    }

    fn country_division_clubs_organizer(
        &mut self,
        ui: &mut egui::Ui,
        t: &Translator,
        files: &GameFiles,
        country_code: &str,
    ) {
        ui.label(RichText::new(t.text("editor-league-clubs-by-division-title", None)).font(theme::bold(15.0)));
        ui.label(
            RichText::new(t.text("editor-league-clubs-by-division-hint", None))
                .font(theme::regular(12.0))
                .color(theme::MUTED),
        );
        ui.add_space(8.0);

        let mut clubs: Vec<(String, String, i32, i32)> = self
            .composed
            .content
            .clubs
            .values()
            .filter_map(|c| {
                let d = c.data.as_ref()?;
                if d.country != country_code {
                    return None;
                }
                Some((c.id.clone(), d.name.clone(), d.level, d.reputation))
            })
            .collect();
        clubs.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));

        if clubs.is_empty() {
            ui.label(RichText::new(t.text("editor-league-no-clubs-in-country", None)).color(theme::MUTED));
            return;
        }

        // Compute division boundaries from `league_form.divisions` (or default 20/20/20/20)
        let div_sizes: Vec<(i32, usize)> = if self.league_form.divisions.is_empty() {
            vec![(1, 20), (2, 20), (3, 20), (4, 20)]
        } else {
            self.league_form
                .divisions
                .iter()
                .map(|d| (d.division, d.teams.max(1) as usize))
                .collect()
        };

        let mut level_change: Option<(String, i32)> = None;
        let mut jump_to_club: Option<String> = None;

        egui::ScrollArea::vertical()
            .id_salt("country-clubs-organizer-scroll")
            .min_scrolled_height(320.0)
            .max_height(380.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut cursor = 0usize;
                for (div_idx, &(div_num, size)) in div_sizes.iter().enumerate() {
                    if cursor >= clubs.len() {
                        break;
                    }
                    let end = (cursor + size).min(clubs.len());
                    let slice = &clubs[cursor..end];
                    let prev_boundary_level = if cursor > 0 { Some(clubs[cursor - 1].2) } else { None };
                    let next_boundary_level = clubs.get(end).map(|c| c.2);

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(t.text(
                            "editor-league-division-group-header",
                            Some(&args([("division", div_num), ("count", slice.len() as i32), ("capacity", size as i32)])),
                        ))
                        .font(theme::bold(13.0))
                        .color(theme::ACCENT),
                    );
                    ui.add_space(2.0);

                    for (offset, (cid, cname, level, rep)) in slice.iter().enumerate() {
                        let rank = cursor + offset + 1;
                        egui::Frame::new()
                            .fill(if offset % 2 == 1 { theme::ROW_ALT } else { theme::OUTER })
                            .corner_radius(4)
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{rank:>2}."))
                                            .font(theme::bold(12.0))
                                            .color(theme::MUTED),
                                    );
                                    self.draw_club_crest(ui, files, cid, 18.0);
                                    ui.label(RichText::new(cname).font(theme::bold(13.0)));
                                    ui.label(
                                        RichText::new("★".repeat((*rep).clamp(0, 5) as usize))
                                            .font(theme::regular(11.0))
                                            .color(Color32::from_rgb(0xf5, 0xc8, 0x42)),
                                    );

                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button(t.text("editor-action-edit-club", None)).clicked() {
                                            jump_to_club = Some(cid.clone());
                                        }
                                        // Relegate to lower division
                                        if div_idx + 1 < div_sizes.len()
                                            && let Some(below_lvl) = next_boundary_level
                                            && ui
                                                .small_button("▼")
                                                .on_hover_text(t.text("editor-club-move-down-division", None))
                                                .clicked()
                                        {
                                            level_change = Some((cid.clone(), (below_lvl - 1).max(1)));
                                        }
                                        // Promote to upper division
                                        if div_idx > 0
                                            && let Some(above_lvl) = prev_boundary_level
                                            && ui
                                                .small_button("▲")
                                                .on_hover_text(t.text("editor-club-move-up-division", None))
                                                .clicked()
                                        {
                                            level_change = Some((cid.clone(), (above_lvl + 1).min(25)));
                                        }
                                        if ui.small_button("+").clicked() && *level < 25 {
                                            level_change = Some((cid.clone(), level + 1));
                                        }
                                        ui.label(
                                            RichText::new(format!("Nv {level}"))
                                                .font(theme::bold(12.0))
                                                .color(theme::TEXT),
                                        );
                                        if ui.small_button("−").clicked() && *level > 1 {
                                            level_change = Some((cid.clone(), level - 1));
                                        }
                                    });
                                });
                            });
                    }
                    cursor = end;
                }

                // Remaining clubs outside divisions
                if cursor < clubs.len() {
                    let top_div_min = clubs.get(cursor.saturating_sub(1)).map_or(10, |c| c.2);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(t.text(
                            "editor-league-outside-divisions-header",
                            Some(&args([("count", clubs.len() - cursor)])),
                        ))
                        .font(theme::bold(13.0))
                        .color(theme::MUTED),
                    );
                    for (offset, (cid, cname, level, _)) in clubs[cursor..].iter().enumerate() {
                        let rank = cursor + offset + 1;
                        egui::Frame::new()
                            .fill(theme::OUTER)
                            .corner_radius(4)
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{rank:>2}.")).font(theme::regular(12.0)).color(theme::MUTED));
                                    self.draw_club_crest(ui, files, cid, 18.0);
                                    ui.label(RichText::new(cname).font(theme::regular(13.0)));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button(t.text("editor-action-edit-club", None)).clicked() {
                                            jump_to_club = Some(cid.clone());
                                        }
                                        if ui
                                            .small_button("▲")
                                            .on_hover_text(t.text("editor-club-move-up-division", None))
                                            .clicked()
                                        {
                                            level_change = Some((cid.clone(), (top_div_min + 1).min(25)));
                                        }
                                        if ui.small_button("+").clicked() && *level < 25 {
                                            level_change = Some((cid.clone(), level + 1));
                                        }
                                        ui.label(RichText::new(format!("Nv {level}")).font(theme::bold(12.0)));
                                        if ui.small_button("−").clicked() && *level > 1 {
                                            level_change = Some((cid.clone(), level - 1));
                                        }
                                    });
                                });
                            });
                    }
                }
            });

        if let Some((cid, new_level)) = level_change {
            self.set_club_level(&cid, new_level, files);
        }
        if let Some(cid) = jump_to_club {
            self.select_club(&cid);
            self.tab = Tab::Clubs;
        }
    }

    fn show_state_leagues(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        let total = ui.available_width();
        let avail_h = ui.available_height();
        let wide = total >= 860.0;
        if wide {
            let sidebar_w = 280.0;
            let gap = 12.0;
            let detail_w = (total - sidebar_w - gap).max(380.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    vec2(sidebar_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(sidebar_w);
                        self.state_leagues_sidebar(ui, t);
                    },
                );
                ui.allocate_ui_with_layout(
                    vec2(detail_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(detail_w);
                        self.state_league_detail(ui, t, files);
                    },
                );
            });
        } else {
            self.state_leagues_sidebar(ui, t);
            ui.add_space(12.0);
            self.state_league_detail(ui, t, files);
        }
    }

    fn state_leagues_sidebar(&mut self, ui: &mut egui::Ui, t: &Translator) {
        menu::panel().show(ui, |ui| {
            let inner_w = ui.available_width();
            ui.set_max_width(inner_w);
            ui.set_min_width(inner_w);
            let mut clicked = None;
            egui::Frame::new()
                .fill(theme::OUTER)
                .corner_radius(8)
                .inner_margin(6)
                .show(ui, |ui| {
                    let list_w = ui.available_width();
                    ui.set_max_width(list_w);
                    ui.set_min_width(list_w);
                    let row_w = (list_w - 10.0).max(80.0);
                    egui::ScrollArea::vertical()
                        .id_salt("editor-state-leagues-scroll")
                        .min_scrolled_height(480.0)
                        .max_height(560.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for &st in &codes::STATE_CODES {
                                let selected = self.selected_state_league == st;
                                let count = self.state_club_count(st);
                                let divs = self
                                    .composed
                                    .content
                                    .state_leagues
                                    .get(st)
                                    .map_or(0, |l| l.divisions.len());
                                let modified = self.is_state_league_modified(st);

                                let row_rect = ui.available_rect_before_wrap();
                                let row_rect = egui::Rect::from_min_size(row_rect.min, vec2(row_w, 28.0));
                                let resp = ui.interact(row_rect, ui.auto_id_with(("editor-state-row", st)), egui::Sense::click());
                                let fill = if selected {
                                    theme::SELECTION
                                } else if resp.hovered() {
                                    theme::HOVER
                                } else {
                                    Color32::TRANSPARENT
                                };
                                ui.painter().rect_filled(row_rect, 6.0, fill);
                                ui.scope_builder(egui::UiBuilder::new().max_rect(row_rect), |ui| {
                                    ui.horizontal_centered(|ui| {
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new(format!("{} ({st})", state_label(t, st)))
                                                .font(if selected { theme::bold(13.0) } else { theme::regular(13.0) }),
                                        );
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.add_space(6.0);
                                            ui.label(
                                                RichText::new(t.text("initial-settings-teams-count", Some(&args([("count", count)]))))
                                                    .font(theme::regular(11.0))
                                                    .color(if count >= 6 { theme::GOOD } else { theme::MUTED }),
                                            );
                                            if divs > 0 {
                                                super::badge(ui, &format!("{divs}D"), theme::ACCENT);
                                            }
                                            if modified {
                                                ui.label(RichText::new("●").font(theme::bold(11.0)).color(theme::ACCENT));
                                            }
                                        });
                                    });
                                });
                                ui.allocate_rect(row_rect, egui::Sense::hover());
                                if resp.clicked() {
                                    clicked = Some(st.to_owned());
                                }
                            }
                        });
                });
            if let Some(st) = clicked {
                self.select_state_league(&st);
            }
        });
    }

    fn state_league_detail(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        let st = self.selected_state_league.clone();
        let st_name = state_label(t, &st);
        let club_count = self.state_club_count(&st);
        let is_modified = self.is_state_league_modified(&st);

        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{st_name} ({st})")).font(theme::bold(20.0)));
                super::badge(
                    ui,
                    &t.text("initial-settings-teams-count", Some(&args([("count", club_count)]))),
                    if club_count >= 6 { theme::GOOD } else { theme::BAD },
                );
                if is_modified {
                    super::badge(ui, &t.text("editor-badge-modified", None), theme::ACCENT);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if controls::button(ui, &t.text("editor-league-save", None), controls::Kind::Primary, true).clicked() {
                        self.save_state_league(t, files);
                    }
                    if is_modified
                        && controls::button(ui, &t.text("editor-league-restore", None), controls::Kind::Secondary, true).clicked()
                    {
                        self.restore_state_league(&st, t, files);
                    }
                });
            });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if controls::button(
                    ui,
                    &t.text("editor-league-generate-four", None),
                    controls::Kind::Secondary,
                    true,
                )
                .clicked()
                {
                    self.generate_clubs_into_country("BRA", Some(&st), 4, t, files);
                }
                if controls::button(
                    ui,
                    &t.text("editor-league-new-club-here", None),
                    controls::Kind::Secondary,
                    true,
                )
                .clicked()
                {
                    self.club_country_filter = "BRA".to_owned();
                    self.club_state_filter = st.clone();
                    self.start_new_club("BRA", Some(&st), t);
                    self.tab = Tab::Clubs;
                }
            });
        });

        ui.add_space(12.0);

        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(t.text("editor-league-divisions-title", None)).font(theme::bold(15.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let div_count = self.state_league_form.divisions.len();
                    if controls::button(
                        ui,
                        &t.text("editor-league-remove-division", None),
                        controls::Kind::Secondary,
                        div_count > 0,
                    )
                    .clicked()
                    {
                        self.state_league_form.divisions.pop();
                    }
                    if controls::button(
                        ui,
                        &t.text("editor-league-add-division", None),
                        controls::Kind::Secondary,
                        div_count < 4,
                    )
                    .clicked()
                    {
                        let next_div = (div_count + 1) as i32;
                        self.state_league_form.divisions.push(StateDivisionFile {
                            division: next_div,
                            format: codes::STATE_FORMATS[0].to_owned(),
                            relegated: 2,
                            tiebreak: 0,
                            two_legged_finals: [false, true, true],
                        });
                    }
                });
            });

            ui.add_space(8.0);
            if self.state_league_form.divisions.is_empty() {
                ui.label(RichText::new(t.text("editor-league-using-default-format", None)).color(theme::MUTED));
            } else {
                for idx in 0..self.state_league_form.divisions.len() {
                    let div_num = (idx + 1) as i32;
                    self.state_league_form.divisions[idx].division = div_num;
                    let d = &mut self.state_league_form.divisions[idx];
                    egui::Frame::new()
                        .fill(theme::OUTER)
                        .stroke(Stroke::new(1.0, theme::BORDER))
                        .corner_radius(8)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(t.text("editor-division-heading", Some(&args([("division", div_num)]))))
                                    .font(theme::bold(14.0))
                                    .color(theme::ACCENT),
                            );
                            ui.add_space(6.0);
                            ui.columns(3, |cols| {
                                cols[0].vertical(|ui| {
                                    menu::field_label(ui, &t.text("editor-state-format", None));
                                    egui::ComboBox::from_id_salt(("state-div-fmt", idx))
                                        .width(ui.available_width())
                                        .selected_text(state_format_label(t, &d.format))
                                        .show_ui(ui, |ui| {
                                            for &fmt in &codes::STATE_FORMATS {
                                                if ui.selectable_label(d.format == fmt, state_format_label(t, fmt)).clicked() {
                                                    d.format = fmt.to_owned();
                                                }
                                            }
                                        });
                                });
                                cols[1].vertical(|ui| {
                                    menu::field_label(ui, &t.text("editor-div-relegated", None));
                                    ui.horizontal(|ui| {
                                        if controls::stepper(ui, "−", d.relegated > 0).clicked() {
                                            d.relegated -= 1;
                                        }
                                        ui.label(RichText::new(d.relegated.to_string()).font(theme::bold(14.0)));
                                        if controls::stepper(ui, "+", d.relegated < 4).clicked() {
                                            d.relegated += 1;
                                        }
                                    });
                                });
                                cols[2].vertical(|ui| {
                                    menu::field_label(ui, &t.text("editor-div-options", None));
                                    let mut penalties = d.tiebreak == 0;
                                    if menu::check_row(ui, &mut penalties, &t.text("editor-div-penalties", None), true) {
                                        d.tiebreak = if penalties { 0 } else { 1 };
                                    }
                                    menu::check_row(ui, &mut d.two_legged_finals[2], &t.text("editor-state-final-two-legs", None), true);
                                });
                            });
                        });
                    ui.add_space(8.0);
                }
            }
        });
    }

    pub(super) fn select_league_country(&mut self, country_code: &str, t: &Translator) {
        self.selected_league_country = country_code.to_owned();
        if let Some(existing) = self.composed.content.leagues.get(country_code) {
            self.league_form = existing.clone();
        } else {
            let country_name = country_label(t, country_code);
            let needed = min_teams_for_country(country_code) as i32;
            self.league_form = LeagueFile {
                country: country_code.to_owned(),
                divisions: vec![DivisionFile {
                    division: 1,
                    name: Some(format!("{} {country_name}", t.text("editor-league-default-prefix", None))),
                    division_name: Some(t.text("editor-division-default-name", Some(&args([("division", 1)])))),
                    teams: needed,
                    ..DivisionFile::default()
                }],
            };
        }
    }

    pub(super) fn select_state_league(&mut self, state_code: &str) {
        self.selected_state_league = state_code.to_owned();
        if let Some(existing) = self.composed.content.state_leagues.get(state_code) {
            self.state_league_form = existing.clone();
        } else {
            self.state_league_form = StateLeagueFile {
                state: state_code.to_owned(),
                divisions: vec![StateDivisionFile {
                    division: 1,
                    format: codes::STATE_FORMATS[0].to_owned(),
                    relegated: 2,
                    tiebreak: 0,
                    two_legged_finals: [false, true, true],
                }],
            };
        }
    }

    pub(super) fn save_national_league(&mut self, t: &Translator, files: &GameFiles) {
        let code = self.selected_league_country.clone();
        let path = format!("leagues/{}.toml", code.to_lowercase());
        if self.league_form.divisions.is_empty() {
            self.remove_patch_file(&path);
        } else if let Ok(bytes) = brasfoot_datapack::write::league_bytes(&self.league_form) {
            self.manifest.remove.leagues.retain(|c| c != &code);
            self.write_patch_file(&path, bytes);
        }
        self.persist_and_recompose(files);
        self.status_message = Some((t.text("editor-status-league-saved", None), false));
    }

    fn restore_national_league(&mut self, code: &str, t: &Translator, files: &GameFiles) {
        let path = format!("leagues/{}.toml", code.to_lowercase());
        self.remove_patch_file(&path);
        self.manifest.remove.leagues.retain(|c| c != code);
        self.persist_and_recompose(files);
        self.select_league_country(code, t);
        self.status_message = Some((t.text("editor-status-league-restored", None), false));
    }

    pub(super) fn save_state_league(&mut self, t: &Translator, files: &GameFiles) {
        let st = self.selected_state_league.clone();
        let path = format!("state-leagues/{}.toml", st.to_lowercase());
        if self.state_league_form.divisions.is_empty() {
            self.remove_patch_file(&path);
        } else if let Ok(bytes) = brasfoot_datapack::write::state_league_bytes(&self.state_league_form) {
            self.manifest.remove.state_leagues.retain(|s| s != &st);
            self.write_patch_file(&path, bytes);
        }
        self.persist_and_recompose(files);
        self.status_message = Some((t.text("editor-status-state-league-saved", None), false));
    }

    fn restore_state_league(&mut self, st: &str, t: &Translator, files: &GameFiles) {
        let path = format!("state-leagues/{}.toml", st.to_lowercase());
        self.remove_patch_file(&path);
        self.manifest.remove.state_leagues.retain(|s| s != st);
        self.persist_and_recompose(files);
        self.select_state_league(st);
        self.status_message = Some((t.text("editor-status-league-restored", None), false));
    }

    pub(super) fn generate_clubs_into_country(
        &mut self,
        country_code: &str,
        state_code: Option<&str>,
        count: usize,
        t: &Translator,
        files: &GameFiles,
    ) {
        let mut existing_ids: BTreeSet<String> = self.composed.content.clubs.keys().cloned().collect();
        let start_idx = self.country_club_count(country_code);
        for i in 0..count {
            self.rng_seed = self.rng_seed.wrapping_add(509 + i as u64 * 37);
            let generated = generate_club(
                country_code,
                state_code,
                start_idx + i,
                &existing_ids,
                self.rng_seed,
                Some(&mut self.name_lists),
            );
            existing_ids.insert(generated.id.clone());
            if let Ok(club_b) = brasfoot_datapack::write::club_bytes(&generated.club) {
                self.write_patch_file(&format!("clubs/{}/{CLUB}", generated.id), club_b);
            }
            if let Ok(squad_b) = brasfoot_datapack::write::players_bytes(&generated.squad) {
                self.write_patch_file(&format!("clubs/{}/{SQUAD}", generated.id), squad_b);
            }
            self.write_patch_file(&format!("clubs/{}/{CREST}", generated.id), generated.crest);
            self.write_patch_file(&format!("clubs/{}/{}", generated.id, KITS[0]), generated.kit1);
            self.write_patch_file(&format!("clubs/{}/{}", generated.id, KITS[1]), generated.kit2);
        }
        self.persist_and_recompose(files);
        self.status_message = Some((
            t.text("editor-status-clubs-generated", Some(&args([("count", count)]))),
            false,
        ));
    }
}
