//! The Clubs & Squads tab of the Editor: browse, filter, create, duplicate, restore or delete
//! clubs; edit `club.toml`, crests, kits and classic rivalries; manage `squad.csv` and `youth.csv`
//! with 1-click toggles, player creation/editing, transfers between clubs and squad generation.

use brasfoot_datapack::codes;
use brasfoot_datapack::format::{
    CLUB, CREST, ClubFile, CoachFile, KITS, SQUAD, StadiumFile, YOUTH,
};
use brasfoot_datapack::legacy::slug;
use brasfoot_datapack::read::is_slug;
use brasfoot_i18n::{Translator, args};
use eframe::egui::{self, Color32, RichText, Stroke, vec2};

use crate::game_files::GameFiles;
use crate::screens::controls;
use crate::screens::menu;
use crate::theme;

use super::generator::{draw_person_name, generate_player, generate_squad};
use super::graphics::{crest_png, format_hex_color, kit_png, parse_hex_color};
use super::{
    ClubFilter, ClubForm, EditorScreen, ImageSlot, PlayerModal, SquadTab, TransferModal,
    country_label, position_color, position_label, side_label, state_label, trait_label,
};

impl EditorScreen {
    pub(super) fn show_clubs_tab(
        &mut self,
        ui: &mut egui::Ui,
        t: &Translator,
        files: &GameFiles,
    ) {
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
                        self.clubs_sidebar(ui, t, files);
                    },
                );
                ui.allocate_ui_with_layout(
                    vec2(detail_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(detail_w);
                        self.club_detail_panel(ui, t, files);
                    },
                );
            });
        } else {
            self.clubs_sidebar(ui, t, files);
            ui.add_space(12.0);
            self.club_detail_panel(ui, t, files);
        }
    }

    fn clubs_sidebar(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        menu::panel().show(ui, |ui| {
            let inner_w = ui.available_width();
            ui.set_max_width(inner_w);
            ui.set_min_width(inner_w);

            // Top actions: New Club, Duplicate
            ui.columns(2, |cols| {
                if controls::wide_button(&mut cols[0], &t.text("editor-club-new", None), controls::Kind::Primary, true).clicked() {
                    let default_country = if self.club_country_filter.is_empty() {
                        "BRA".to_owned()
                    } else {
                        self.club_country_filter.clone()
                    };
                    self.start_new_club(&default_country, None, t);
                }
                let has_selected = self.selected_club.is_some() && !self.club_form.is_new;
                if controls::wide_button(&mut cols[1], &t.text("editor-club-duplicate", None), controls::Kind::Secondary, has_selected).clicked() {
                    self.duplicate_selected_club(t);
                }
            });
            ui.add_space(6.0);

            // Search box (subtract TextEdit horizontal margin so it doesn't expand the panel)
            ui.add(
                egui::TextEdit::singleline(&mut self.club_search)
                    .hint_text(t.text("editor-club-search-hint", None))
                    .desired_width((ui.available_width() - 16.0).max(40.0)),
            );
            ui.add_space(6.0);

            // Country & State filter row
            ui.horizontal(|ui| {
                let selected_country_text = if self.club_country_filter.is_empty() {
                    t.text("editor-filter-all-countries", None)
                } else {
                    country_label(t, &self.club_country_filter)
                };
                egui::ComboBox::from_id_salt("editor-club-country-filter")
                    .width(if self.club_country_filter == "BRA" { 145.0 } else { (ui.available_width() - 4.0).max(40.0) })
                    .truncate()
                    .selected_text(selected_country_text)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(self.club_country_filter.is_empty(), t.text("editor-filter-all-countries", None)).clicked() {
                            self.club_country_filter.clear();
                            self.club_state_filter.clear();
                        }
                        for &code in &codes::COUNTRY_FIFA {
                            let label = format!("{} ({code})", country_label(t, code));
                            if ui.selectable_label(self.club_country_filter == code, label).clicked() {
                                self.club_country_filter = code.to_owned();
                                if code != "BRA" {
                                    self.club_state_filter.clear();
                                }
                            }
                        }
                    });

                if self.club_country_filter == "BRA" {
                    let state_text = if self.club_state_filter.is_empty() {
                        t.text("editor-filter-all-states", None)
                    } else {
                        self.club_state_filter.clone()
                    };
                    egui::ComboBox::from_id_salt("editor-club-state-filter")
                        .width((ui.available_width() - 4.0).max(40.0))
                        .truncate()
                        .selected_text(state_text)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(self.club_state_filter.is_empty(), t.text("editor-filter-all-states", None)).clicked() {
                                self.club_state_filter.clear();
                            }
                            for &st in &codes::STATE_CODES {
                                if ui.selectable_label(self.club_state_filter == st, st).clicked() {
                                    self.club_state_filter = st.to_owned();
                                }
                            }
                        });
                }
            });
            ui.add_space(6.0);

            // Diagnostic filter pills
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let filters = [
                    (ClubFilter::All, "editor-filter-all"),
                    (ClubFilter::Modified, "editor-filter-modified"),
                    (ClubFilter::MissingCrest, "editor-filter-no-crest"),
                    (ClubFilter::MissingKit, "editor-filter-no-kit"),
                    (ClubFilter::SmallSquad, "editor-filter-small-squad"),
                ];
                for (f, key) in filters {
                    if controls::tab(ui, &t.text(key, None), self.club_filter == f, true, "").clicked() {
                        self.club_filter = f;
                    }
                }
            });
            ui.add_space(6.0);

            // Filtered club list
            let query = deunicode::deunicode(&self.club_search).to_lowercase();
            let mut matching: Vec<(String, String, String, Option<String>, i32, bool)> = self
                .composed
                .content
                .clubs
                .values()
                .filter_map(|club| {
                    let data = club.data.as_ref()?;
                    if !self.club_country_filter.is_empty() && data.country != self.club_country_filter {
                        return None;
                    }
                    if self.club_country_filter == "BRA"
                        && !self.club_state_filter.is_empty()
                        && data.state.as_deref() != Some(self.club_state_filter.as_str())
                    {
                        return None;
                    }
                    let modified = self.is_club_modified(&club.id);
                    match self.club_filter {
                        ClubFilter::All => {}
                        ClubFilter::Modified if !modified => return None,
                        ClubFilter::MissingCrest if club.pictures.contains(CREST) => return None,
                        ClubFilter::MissingKit if club.pictures.contains(KITS[0]) => return None,
                        ClubFilter::SmallSquad
                            if club.squad.as_ref().is_some_and(|s| s.len() >= 16) =>
                        {
                            return None
                        }
                        _ => {}
                    }
                    if !query.is_empty() {
                        let hay_name = deunicode::deunicode(&data.name).to_lowercase();
                        let hay_id = club.id.to_lowercase();
                        if !hay_name.contains(&query) && !hay_id.contains(&query) {
                            return None;
                        }
                    }
                    Some((
                        club.id.clone(),
                        data.name.clone(),
                        data.country.clone(),
                        data.state.clone(),
                        data.level,
                        modified,
                    ))
                })
                .collect();

            matching.sort_by(|a, b| b.4.cmp(&a.4).then_with(|| a.1.cmp(&b.1)));

            ui.label(
                RichText::new(t.text(
                    "editor-clubs-listed",
                    Some(&args([("count", matching.len())])),
                ))
                .font(theme::regular(11.0))
                .color(theme::MUTED),
            );
            ui.add_space(4.0);

            let mut clicked_club = None;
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
                        .id_salt("editor-clubs-list")
                        .min_scrolled_height(460.0)
                        .max_height(520.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (id, name, country, state, level, modified) in &matching {
                                let selected = !self.club_form.is_new && self.selected_club.as_deref() == Some(id.as_str());
                                let row_rect = ui.available_rect_before_wrap();
                                let row_rect = egui::Rect::from_min_size(row_rect.min, vec2(row_w, 30.0));
                                let resp = ui.interact(row_rect, ui.auto_id_with(("editor-club-row", id)), egui::Sense::click());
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
                                        self.draw_club_crest(ui, files, id, 20.0);
                                        ui.add_space(4.0);
                                        if let Some(cid) = codes::country_id(country) {
                                            super::draw_flag(ui, files, cid, 14.0);
                                        }
                                        let max_name_w = (ui.available_width() - 52.0).max(40.0);
                                        ui.allocate_ui_with_layout(
                                            vec2(max_name_w, 20.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.set_max_width(max_name_w);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(name)
                                                            .font(if selected { theme::bold(13.0) } else { theme::regular(13.0) })
                                                            .color(theme::TEXT),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.add_space(6.0);
                                            ui.label(
                                                RichText::new(format!("Nv {level}"))
                                                    .font(theme::bold(11.0))
                                                    .color(theme::MUTED),
                                            );
                                            if let Some(uf) = state {
                                                ui.label(
                                                    RichText::new(uf)
                                                        .font(theme::regular(10.0))
                                                        .color(theme::MUTED),
                                                );
                                            }
                                            if *modified {
                                                ui.label(
                                                    RichText::new("●")
                                                        .font(theme::bold(11.0))
                                                        .color(theme::ACCENT),
                                                );
                                            }
                                        });
                                    });
                                });
                                ui.allocate_rect(row_rect, egui::Sense::hover());
                                if resp.clicked() {
                                    clicked_club = Some(id.clone());
                                }
                            }
                        });
                });

            if let Some(id) = clicked_club {
                self.select_club(&id);
            }
        });
    }

    fn club_detail_panel(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        if self.selected_club.is_none() && !self.club_form.is_new {
            if let Some(first) = self.composed.content.clubs.keys().next().cloned() {
                self.select_club(&first);
            } else {
                menu::panel().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(t.text("editor-no-club-selected", None)).color(theme::MUTED));
                });
                return;
            }
        }

        // Club Metadata & Visuals Panel
        menu::panel().show(ui, |ui| {
            let w = ui.available_width();
            ui.set_max_width(w);
            ui.set_min_width(w);
            self.club_header_and_form(ui, t, files);
        });

        ui.add_space(10.0);

        // Squad & Youth Table Panel (shown once the club exists in the composed database)
        if !self.club_form.is_new {
            menu::panel().show(ui, |ui| {
                let w = ui.available_width();
                ui.set_max_width(w);
                ui.set_min_width(w);
                self.club_squad_panel(ui, t, files);
            });
        }
    }

    fn club_header_and_form(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        let is_new = self.club_form.is_new;
        let current_id = self.club_form.id.clone();
        let is_modified = !is_new && self.is_club_modified(&current_id);

        // Title bar with Save, Restore, Delete
        ui.horizontal(|ui| {
            let title = if is_new {
                t.text("editor-club-creating-title", None)
            } else {
                self.club_form.name.clone()
            };
            ui.label(RichText::new(title).font(theme::bold(18.0)));
            if !is_new {
                ui.label(RichText::new(format!("({current_id})")).font(theme::regular(12.0)).color(theme::MUTED));
            }
            if is_modified {
                super::badge(ui, &t.text("editor-badge-modified", None), theme::ACCENT);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if controls::button(ui, &t.text("editor-club-save", None), controls::Kind::Primary, true).clicked() {
                    self.save_club_form(t, files);
                }
                if !is_new {
                    if controls::button(ui, &t.text("editor-club-delete", None), controls::Kind::Secondary, true).clicked() {
                        self.delete_club(&current_id, t, files);
                        return;
                    }
                    if is_modified
                        && controls::button(ui, &t.text("editor-club-restore", None), controls::Kind::Secondary, true).clicked()
                    {
                        self.restore_club(&current_id, t, files);
                        return;
                    }
                }
            });
        });

        ui.add_space(8.0);

        // Top row: Crest + Kits on the left, Color Banner preview & Art Generator on the right
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let club_id_for_pics = if is_new { String::new() } else { current_id.clone() };
            self.picture_slot(ui, t, files, &club_id_for_pics, ImageSlot::Crest, &t.text("editor-pic-crest", None));
            self.picture_slot(ui, t, files, &club_id_for_pics, ImageSlot::Kit1, &t.text("editor-pic-kit1", None));
            self.picture_slot(ui, t, files, &club_id_for_pics, ImageSlot::Kit2, &t.text("editor-pic-kit2", None));
            self.picture_slot(ui, t, files, &club_id_for_pics, ImageSlot::Kit3, &t.text("editor-pic-kit3", None));
            ui.add_space(4.0);

            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width());
                ui.horizontal(|ui| {
                    // Club colors preview banner
                    let fg = parse_hex_color(&self.club_form.color1).unwrap_or(Color32::WHITE);
                    let bg = parse_hex_color(&self.club_form.color2).unwrap_or(Color32::from_rgb(0x1e, 0x3a, 0x8a));
                    egui::Frame::new()
                        .fill(bg)
                        .stroke(Stroke::new(1.5, fg))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(12, 6))
                        .show(ui, |ui| {
                            ui.set_max_width(175.0);
                            let preview_name = if self.club_form.name.trim().is_empty() {
                                t.text("editor-club-preview-placeholder", None)
                            } else {
                                self.club_form.name.clone()
                            };
                            ui.add(egui::Label::new(RichText::new(preview_name).font(theme::bold(14.0)).color(fg)).truncate());
                        });

                    if controls::button(
                        ui,
                        &t.text("editor-club-generate-art", None),
                        controls::Kind::Secondary,
                        !is_new,
                    )
                    .clicked()
                    {
                        self.club_form.crest_pattern = (self.club_form.crest_pattern + 1) % 6;
                        self.regenerate_club_art(&current_id, t, files);
                    }
                });

                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(t.text("editor-pic-drop-hint", None))
                            .font(theme::regular(11.0))
                            .color(theme::MUTED),
                    )
                    .truncate(),
                );
            });
        });

        ui.add_space(8.0);

        // Form Grid: Row 1 (Name, Slug if new, Country, State)
        ui.columns(if is_new { 4 } else { 3 }, |cols| {
            cols[0].vertical(|ui| {
                menu::field_label(ui, &t.text("editor-field-club-name", None));
                let changed = full_text_edit(ui, &mut self.club_form.name).changed();
                if changed && is_new {
                    self.club_form.slug_input = slug(&self.club_form.name);
                }
            });
            let next_col = if is_new {
                cols[1].vertical(|ui| {
                    menu::field_label(ui, &t.text("editor-field-club-slug", None));
                    full_text_edit(ui, &mut self.club_form.slug_input);
                });
                2
            } else {
                1
            };
            cols[next_col].vertical(|ui| {
                menu::field_label(ui, &t.text("editor-field-country", None));
                egui::ComboBox::from_id_salt("editor-club-form-country")
                    .width((ui.available_width() - 4.0).max(40.0))
                    .truncate()
                    .selected_text(format!("{} ({})", country_label(t, &self.club_form.country), self.club_form.country))
                    .show_ui(ui, |ui| {
                        for &code in &codes::COUNTRY_FIFA {
                            let label = format!("{} ({code})", country_label(t, code));
                            if ui.selectable_label(self.club_form.country == code, label).clicked() {
                                self.club_form.country = code.to_owned();
                                if code == "BRA" && self.club_form.state.is_empty() {
                                    self.club_form.state = "SP".to_owned();
                                }
                            }
                        }
                    });
            });
            cols[next_col + 1].vertical(|ui| {
                if self.club_form.country == "BRA" {
                    menu::field_label(ui, &t.text("editor-field-state", None));
                    egui::ComboBox::from_id_salt("editor-club-form-state")
                        .width((ui.available_width() - 4.0).max(40.0))
                        .truncate()
                        .selected_text(format!("{} ({})", state_label(t, &self.club_form.state), self.club_form.state))
                        .show_ui(ui, |ui| {
                            for &st in &codes::STATE_CODES {
                                let label = format!("{} ({st})", state_label(t, st));
                                if ui.selectable_label(self.club_form.state == st, label).clicked() {
                                    self.club_form.state = st.to_owned();
                                }
                            }
                        });
                } else {
                    menu::field_label(ui, &t.text("editor-field-state", None));
                    ui.label(RichText::new(t.text("editor-field-state-brazil-only", None)).font(theme::regular(12.0)).color(theme::MUTED));
                }
            });
        });

        ui.add_space(6.0);

        // Form Grid: Row 2 (Level, Reputation, Color 1, Color 2)
        ui.columns(4, |cols| {
            cols[0].vertical(|ui| {
                menu::field_label(ui, &t.text("editor-field-level", None));
                ui.horizontal(|ui| {
                    if controls::stepper(ui, "−", self.club_form.level > 1).clicked() {
                        self.club_form.level -= 1;
                    }
                    ui.label(RichText::new(self.club_form.level.to_string()).font(theme::bold(15.0)));
                    if controls::stepper(ui, "+", self.club_form.level < 25).clicked() {
                        self.club_form.level += 1;
                    }
                });
            });
            cols[1].vertical(|ui| {
                menu::field_label(ui, &t.text("editor-field-reputation", None));
                ui.horizontal(|ui| {
                    if controls::stepper(ui, "−", self.club_form.reputation > 0).clicked() {
                        self.club_form.reputation -= 1;
                    }
                    let stars = "★".repeat(self.club_form.reputation.clamp(0, 5) as usize);
                    ui.label(
                        RichText::new(format!("{} {}", self.club_form.reputation, stars))
                            .font(theme::bold(14.0))
                            .color(Color32::from_rgb(0xf5, 0xc8, 0x42)),
                    );
                    if controls::stepper(ui, "+", self.club_form.reputation < 5).clicked() {
                        self.club_form.reputation += 1;
                    }
                });
            });
            cols[2].vertical(|ui| {
                menu::field_label(ui, &t.text("editor-field-color-text", None));
                color_field(ui, &mut self.club_form.color1);
            });
            cols[3].vertical(|ui| {
                menu::field_label(ui, &t.text("editor-field-color-bg", None));
                color_field(ui, &mut self.club_form.color2);
            });
        });

        ui.add_space(6.0);

        // Form Grid: Row 3 (Stadium Name, Capacity, Coach Name, Coach Country)
        ui.columns(4, |cols| {
            cols[0].vertical(|ui| {
                menu::field_label(ui, &t.text("editor-field-stadium", None));
                full_text_edit(ui, &mut self.club_form.stadium_name);
            });
            cols[1].vertical(|ui| {
                menu::field_label(ui, &t.text("editor-field-capacity", None));
                ui.horizontal(|ui| {
                    if controls::stepper(ui, "−", self.club_form.stadium_capacity > 1000).clicked() {
                        self.club_form.stadium_capacity = (self.club_form.stadium_capacity - 2000).max(1000);
                    }
                    ui.add(
                        egui::DragValue::new(&mut self.club_form.stadium_capacity)
                            .speed(500.0)
                            .range(1000..=120000),
                    );
                    if controls::stepper(ui, "+", self.club_form.stadium_capacity < 120000).clicked() {
                        self.club_form.stadium_capacity = (self.club_form.stadium_capacity + 2000).min(120000);
                    }
                });
            });
            cols[2].vertical(|ui| {
                menu::field_label(ui, &t.text("editor-field-coach", None));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.club_form.coach_name)
                            .desired_width((ui.available_width() - 56.0).max(40.0)),
                    );
                    if controls::stepper(ui, "🎲", true)
                        .on_hover_text(t.text("editor-draw-random-name", None))
                        .clicked()
                    {
                        self.rng_seed = self.rng_seed.wrapping_add(19);
                        self.club_form.coach_name = draw_person_name(
                            &self.club_form.coach_country,
                            self.rng_seed,
                            Some(&mut self.name_lists),
                        );
                    }
                });
            });
            cols[3].vertical(|ui| {
                menu::field_label(ui, &t.text("editor-field-coach-country", None));
                egui::ComboBox::from_id_salt("editor-club-form-coach-country")
                    .width((ui.available_width() - 4.0).max(40.0))
                    .truncate()
                    .selected_text(format!("{} ({})", country_label(t, &self.club_form.coach_country), self.club_form.coach_country))
                    .show_ui(ui, |ui| {
                        for &code in &codes::COUNTRY_FIFA {
                            let label = format!("{} ({code})", country_label(t, code));
                            if ui.selectable_label(self.club_form.coach_country == code, label).clicked() {
                                self.club_form.coach_country = code.to_owned();
                            }
                        }
                    });
            });
        });

        ui.add_space(6.0);

        // Row 4: Classic Rivals (`rivals`)
        menu::field_label(ui, &t.text("editor-field-rivals", None));
        ui.horizontal_wrapped(|ui| {
            let mut to_remove = None;
            for (idx, rival_id) in self.club_form.rivals.iter().enumerate() {
                let rival_name = self
                    .composed
                    .content
                    .clubs
                    .get(rival_id)
                    .and_then(|c| c.data.as_ref())
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| rival_id.clone());
                egui::Frame::new()
                    .fill(theme::CARD)
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .corner_radius(6)
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{rival_name} ({rival_id})")).font(theme::regular(12.0)));
                            if ui
                                .small_button("×")
                                .on_hover_text(t.text("editor-rival-remove", None))
                                .clicked()
                            {
                                to_remove = Some(idx);
                            }
                        });
                    });
            }
            if let Some(idx) = to_remove {
                self.club_form.rivals.remove(idx);
            }

            // Add rival combo/search
            egui::ComboBox::from_id_salt("editor-add-rival-combo")
                .width(240.0)
                .selected_text(t.text("editor-rival-add", None))
                .show_ui(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.club_form.rival_search)
                            .hint_text(t.text("editor-club-search-hint", None))
                            .desired_width(200.0),
                    );
                    let q = deunicode::deunicode(&self.club_form.rival_search).to_lowercase();
                    let same_country = self.club_form.country.clone();
                    let candidates: Vec<(String, String)> = self
                        .composed
                        .content
                        .clubs
                        .values()
                        .filter_map(|c| {
                            let d = c.data.as_ref()?;
                            if c.id == self.club_form.id || self.club_form.rivals.contains(&c.id) {
                                return None;
                            }
                            if q.is_empty() && d.country != same_country {
                                return None;
                            }
                            if !q.is_empty()
                                && !deunicode::deunicode(&d.name).to_lowercase().contains(&q)
                                && !c.id.contains(&q)
                            {
                                return None;
                            }
                            Some((c.id.clone(), d.name.clone()))
                        })
                        .take(40)
                        .collect();
                    for (cid, cname) in candidates {
                        if ui.selectable_label(false, format!("{cname} ({cid})")).clicked() {
                            self.club_form.rivals.push(cid);
                        }
                    }
                });
        });
    }

    fn picture_slot(
        &mut self,
        ui: &mut egui::Ui,
        t: &Translator,
        files: &GameFiles,
        club_id: &str,
        slot: ImageSlot,
        label: &str,
    ) {
        ui.allocate_ui_with_layout(
            vec2(64.0, 76.0),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                let (rect, resp) = ui.allocate_exact_size(vec2(56.0, 56.0), egui::Sense::click());
                let hovered = resp.hovered();
                ui.painter().rect_filled(
                    rect,
                    8.0,
                    if hovered { theme::CARD_HOVER } else { theme::OUTER },
                );
                ui.painter().rect_stroke(
                    rect,
                    8.0,
                    Stroke::new(1.0, if hovered { theme::ACCENT } else { theme::BORDER }),
                    egui::StrokeKind::Inside,
                );
                if !club_id.is_empty() {
                    let file_name = slot.file_name();
                    let path = format!("clubs/{club_id}/{file_name}");
                    if let Some(uri) = self.picture_uri(ui.ctx(), files, &path) {
                        let inner = rect.shrink(4.0);
                        ui.put(inner, egui::Image::new(uri).fit_to_exact_size(inner.size()));
                    } else {
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "+",
                            theme::bold(18.0),
                            theme::MUTED,
                        );
                    }
                } else {
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "+",
                        theme::bold(18.0),
                        theme::MUTED,
                    );
                }
                if !club_id.is_empty()
                    && resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(t.text("editor-pic-click-hint", None))
                        .clicked()
                {
                    self.open_image_upload(club_id.to_owned(), slot);
                }
                ui.label(RichText::new(label).font(theme::regular(11.0)).color(theme::MUTED));
            },
        );
    }

    fn club_squad_panel(&mut self, ui: &mut egui::Ui, t: &Translator, files: &GameFiles) {
        let Some(club_id) = self.selected_club.clone() else { return };
        let youth = self.squad_tab == SquadTab::Youth;
        let (main_len, youth_len, players) = {
            let club = self.composed.content.clubs.get(&club_id);
            let main = club.and_then(|c| c.squad.as_ref()).cloned().unwrap_or_default();
            let yth = club.and_then(|c| c.youth.as_ref()).cloned().unwrap_or_default();
            let list = if youth { yth.clone() } else { main.clone() };
            (main.len(), yth.len(), list)
        };
        let starters_count = players.iter().filter(|p| p.starter).count();

        // Squad sub-tabs & action buttons
        ui.horizontal(|ui| {
            let tabs = [
                t.text("editor-squad-tab-main", Some(&args([("count", main_len)]))),
                t.text("editor-squad-tab-youth", Some(&args([("count", youth_len)]))),
            ];
            if let Some(idx) = controls::tabs(ui, &tabs, if youth { 1 } else { 0 }) {
                self.squad_tab = if idx == 0 { SquadTab::Main } else { SquadTab::Youth };
                self.selected_player = None;
            }

            ui.add_space(6.0);
            let starter_color = if starters_count == 11 { theme::GOOD } else { theme::MUTED };
            ui.label(
                RichText::new(t.text("editor-squad-starters", Some(&args([("count", starters_count)]))))
                    .font(theme::bold(12.0))
                    .color(starter_color),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if controls::button(
                    ui,
                    &t.text("editor-player-add", None),
                    controls::Kind::Primary,
                    true,
                )
                .clicked()
                {
                    self.open_add_player_modal(&club_id, youth);
                }
                if controls::button(
                    ui,
                    &t.text("editor-squad-generate", None),
                    controls::Kind::Secondary,
                    true,
                )
                .on_hover_text(t.text("editor-squad-generate-hint", None))
                .clicked()
                {
                    self.generate_club_squad(&club_id, youth, t, files);
                }
                if controls::button(
                    ui,
                    &t.text("editor-squad-auto-starters", None),
                    controls::Kind::Secondary,
                    !players.is_empty(),
                )
                .clicked()
                {
                    self.auto_pick_starters(&club_id, youth, t, files);
                }
            });
        });

        ui.add_space(8.0);

        if players.is_empty() {
            egui::Frame::new()
                .fill(theme::OUTER)
                .corner_radius(8)
                .inner_margin(16)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(t.text("editor-squad-empty", None)).color(theme::MUTED));
                });
            return;
        }

        let inner_w = (ui.available_width() - 28.0).max(480.0);
        // Fixed columns: starter(26) + pos(40) + side(30) + country(52) + age(34) + pot(60) + star(44) + wc(34) + actions(96) + 10*spacing(60) = 476
        let rem_w = (inner_w - 476.0).max(140.0);
        let name_w = (rem_w * 0.54).floor();
        let traits_w = (rem_w - name_w).floor();

        // Squad Table Header
        egui::Frame::new()
            .fill(theme::HEADER)
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    header_cell(ui, &t.text("editor-col-starter", None), 26.0);
                    header_cell(ui, &t.text("editor-col-pos", None), 40.0);
                    header_cell(ui, &t.text("editor-col-side", None), 30.0);
                    header_cell(ui, &t.text("editor-col-name", None), name_w);
                    header_cell(ui, &t.text("editor-col-country", None), 52.0);
                    header_cell(ui, &t.text("editor-col-age", None), 34.0);
                    header_cell(ui, &t.text("editor-col-potential", None), 60.0);
                    header_cell(ui, &t.text("editor-col-star", None), 44.0);
                    header_cell(ui, &t.text("editor-col-world-class", None), 34.0);
                    header_cell(ui, &t.text("editor-col-traits", None), traits_w);
                    header_cell(ui, &t.text("editor-col-actions", None), 96.0);
                });
            });

        ui.add_space(2.0);

        let mut updated_players = players.clone();
        let mut changed = false;
        let mut edit_idx = None;
        let mut transfer_idx = None;
        let mut delete_idx = None;

        egui::ScrollArea::vertical()
            .id_salt("editor-squad-scroll")
            .min_scrolled_height(360.0)
            .max_height(440.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, p) in players.iter().enumerate() {
                    let selected = self.selected_player == Some(i);
                    let bg = if selected {
                        theme::SELECTION
                    } else if i % 2 == 1 {
                        theme::ROW_ALT
                    } else {
                        theme::OUTER
                    };
                    egui::Frame::new()
                        .fill(bg)
                        .corner_radius(4)
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                // 1. Starter toggle
                                table_cell(ui, 26.0, |ui| {
                                    let mut st = p.starter;
                                    if menu::check(ui, st, true)
                                        .on_hover_text(t.text("editor-col-starter", None))
                                        .clicked()
                                    {
                                        st = !st;
                                        updated_players[i].starter = st;
                                        changed = true;
                                    }
                                });

                                // 2. Position badge
                                table_cell(ui, 40.0, |ui| {
                                    super::badge(ui, &position_label(t, &p.position), position_color(&p.position));
                                });

                                // 3. Side
                                table_cell(ui, 30.0, |ui| {
                                    ui.label(
                                        RichText::new(side_label(t, &p.side))
                                            .font(theme::bold(11.0))
                                            .color(theme::MUTED),
                                    );
                                });

                                // 4. Name (clickable to edit)
                                table_cell(ui, name_w, |ui| {
                                    let display_name = if p.name.trim().is_empty() {
                                        t.text("editor-player-drawn-name", None)
                                    } else {
                                        p.name.clone()
                                    };
                                    let name_color = if p.name.trim().is_empty() {
                                        theme::MUTED
                                    } else {
                                        theme::TEXT
                                    };
                                    let r = ui.add(
                                        egui::Label::new(
                                            RichText::new(display_name)
                                                .font(theme::bold(12.5))
                                                .color(name_color),
                                        )
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                    );
                                    if r.clicked() {
                                        self.selected_player = Some(i);
                                    }
                                    if r.double_clicked() {
                                        edit_idx = Some(i);
                                    }
                                });

                                // 5. Country flag + code
                                table_cell(ui, 52.0, |ui| {
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    if let Some(cid) = codes::country_id(&p.country) {
                                        super::draw_flag(ui, files, cid, 13.0);
                                    }
                                    ui.label(RichText::new(&p.country).font(theme::regular(11.0)).color(theme::MUTED));
                                });

                                // 6. Age
                                table_cell(ui, 34.0, |ui| {
                                    ui.label(RichText::new(p.age.to_string()).font(theme::regular(12.0)));
                                });

                                // 7. Potential (0-10)
                                table_cell(ui, 60.0, |ui| {
                                    let pot_color = if p.potential >= 8 {
                                        theme::GOOD
                                    } else if p.potential >= 5 {
                                        theme::ACCENT
                                    } else {
                                        theme::MUTED
                                    };
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    if ui.small_button("−").clicked() && p.potential > 0 {
                                        updated_players[i].potential = (p.potential - 1).max(0);
                                        changed = true;
                                    }
                                    ui.label(RichText::new(p.potential.to_string()).font(theme::bold(12.0)).color(pot_color));
                                    if ui.small_button("+").clicked() && p.potential < 10 {
                                        updated_players[i].potential = (p.potential + 1).min(10);
                                        changed = true;
                                    }
                                });

                                // 8. Star (Craque) 1-click toggle
                                table_cell(ui, 44.0, |ui| {
                                    let star_col = if p.star {
                                        Color32::from_rgb(0xf5, 0xc8, 0x42)
                                    } else {
                                        theme::MUTED.gamma_multiply(0.4)
                                    };
                                    if ui
                                        .add(egui::Button::new(RichText::new("★").font(theme::bold(14.0)).color(star_col)).frame(false))
                                        .on_hover_text(t.text("editor-col-star", None))
                                        .clicked()
                                    {
                                        let next = !p.star;
                                        updated_players[i].star = next;
                                        if !next {
                                            updated_players[i].world_class = false;
                                        }
                                        changed = true;
                                    }
                                });

                                // 9. World Class (Top Mundial) 1-click toggle
                                table_cell(ui, 34.0, |ui| {
                                    let wc_col = if p.world_class {
                                        Color32::from_rgb(0xef, 0x44, 0x44)
                                    } else {
                                        theme::MUTED.gamma_multiply(0.4)
                                    };
                                    if ui
                                        .add(egui::Button::new(RichText::new("✪").font(theme::bold(14.0)).color(wc_col)).frame(false))
                                        .on_hover_text(t.text("editor-col-world-class", None))
                                        .clicked()
                                    {
                                        let next = !p.world_class;
                                        updated_players[i].world_class = next;
                                        if next {
                                            updated_players[i].star = true;
                                        }
                                        changed = true;
                                    }
                                });

                                // 10. Traits
                                table_cell(ui, traits_w, |ui| {
                                    let mut traits_text = String::new();
                                    if !p.trait1.is_empty() {
                                        traits_text.push_str(&trait_label(t, &p.trait1));
                                    }
                                    if !p.trait2.is_empty() {
                                        if !traits_text.is_empty() {
                                            traits_text.push_str(" · ");
                                        }
                                        traits_text.push_str(&trait_label(t, &p.trait2));
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(traits_text)
                                                .font(theme::regular(11.0))
                                                .color(theme::MUTED),
                                        )
                                        .truncate(),
                                    );
                                });

                                // 11. Row Actions (Edit, Transfer, Delete)
                                table_cell(ui, 96.0, |ui| {
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    if ui
                                        .small_button(&t.text("editor-action-edit-short", None))
                                        .on_hover_text(t.text("editor-player-edit", None))
                                        .clicked()
                                    {
                                        edit_idx = Some(i);
                                    }
                                    if ui
                                        .small_button("⇄")
                                        .on_hover_text(t.text("editor-player-transfer", None))
                                        .clicked()
                                    {
                                        transfer_idx = Some(i);
                                    }
                                    if ui
                                        .small_button("🗑")
                                        .on_hover_text(t.text("editor-player-delete", None))
                                        .clicked()
                                    {
                                        delete_idx = Some(i);
                                    }
                                });
                            });
                        });
                }
            });

        if let Some(idx) = delete_idx {
            updated_players.remove(idx);
            changed = true;
            if self.selected_player == Some(idx) {
                self.selected_player = None;
            }
        }
        if changed {
            self.write_players(&club_id, youth, &updated_players, files);
        }
        if let Some(idx) = edit_idx
            && let Some(row) = players.get(idx).cloned()
        {
            self.player_modal = Some(PlayerModal {
                club_id: club_id.clone(),
                youth,
                index: Some(idx),
                keep_adding: false,
                row,
                error: None,
            });
        }
        if let Some(idx) = transfer_idx
            && let Some(row) = players.get(idx)
        {
            self.transfer_modal = Some(TransferModal {
                from_club: club_id,
                youth,
                player_index: idx,
                player_name: if row.name.is_empty() {
                    t.text("editor-player-drawn-name", None)
                } else {
                    row.name.clone()
                },
                search: String::new(),
                target_club: None,
            });
        }
    }

    /// Starts creating a new club in the form.
    pub(super) fn start_new_club(&mut self, country: &str, state: Option<&str>, t: &Translator) {
        let default_name = t.text("editor-new-club-default-name", None);
        let default_slug = slug(&default_name);
        let st = state.unwrap_or("SP").to_owned();
        self.rng_seed = self.rng_seed.wrapping_add(1);
        let coach_name = draw_person_name(country, self.rng_seed, Some(&mut self.name_lists));
        self.club_form = ClubForm {
            id: format!("{}/{default_slug}", country.to_lowercase()),
            is_new: true,
            slug_input: default_slug,
            name: default_name,
            country: country.to_owned(),
            state: st,
            level: 12,
            reputation: 2,
            color1: "#ffffff".to_owned(),
            color2: "#1e3a8a".to_owned(),
            stadium_name: t.text("editor-new-club-default-stadium", None),
            stadium_capacity: 20000,
            coach_name,
            coach_country: country.to_owned(),
            rivals: Vec::new(),
            rival_search: String::new(),
            crest_pattern: 0,
        };
    }

    /// Loads an existing club from the composed database into `club_form`.
    pub(super) fn select_club(&mut self, club_id: &str) {
        let Some(club) = self.composed.content.clubs.get(club_id) else { return };
        let Some(data) = &club.data else { return };
        self.selected_club = Some(club_id.to_owned());
        self.selected_player = None;
        let slug_part = club_id.split_once('/').map_or(club_id, |(_, s)| s).to_owned();
        self.club_form = ClubForm {
            id: club_id.to_owned(),
            is_new: false,
            slug_input: slug_part,
            name: data.name.clone(),
            country: data.country.clone(),
            state: data.state.clone().unwrap_or_else(|| "SP".to_owned()),
            level: data.level,
            reputation: data.reputation,
            color1: data.colors[0].clone(),
            color2: data.colors[1].clone(),
            stadium_name: data.stadium.name.clone(),
            stadium_capacity: data.stadium.capacity,
            coach_name: data.coach.name.clone(),
            coach_country: data.coach.country.clone(),
            rivals: data.rivals.clone(),
            rival_search: String::new(),
            crest_pattern: 0,
        };
    }

    fn duplicate_selected_club(&mut self, t: &Translator) {
        let Some(id) = self.selected_club.clone() else { return };
        self.select_club(&id);
        self.club_form.is_new = true;
        self.club_form.name = format!("{} II", self.club_form.name);
        self.club_form.slug_input = slug(&self.club_form.name);
        self.status_message = Some((t.text("editor-status-duplicating-club", None), false));
    }

    pub(super) fn save_club_form(&mut self, t: &Translator, files: &GameFiles) {
        if self.club_form.name.trim().is_empty() {
            self.status_message = Some((t.text("editor-error-club-name-empty", None), true));
            return;
        }
        if parse_hex_color(&self.club_form.color1).is_none() || parse_hex_color(&self.club_form.color2).is_none() {
            self.status_message = Some((t.text("editor-error-bad-color", None), true));
            return;
        }

        let country_lower = self.club_form.country.to_lowercase();
        let target_id = if self.club_form.is_new {
            let s = if is_slug(&self.club_form.slug_input) {
                self.club_form.slug_input.clone()
            } else {
                slug(&self.club_form.name)
            };
            format!("{country_lower}/{s}")
        } else {
            // If the user changed the club's country, move the club to the new country folder
            let old_slug = self.club_form.id.split_once('/').map_or(self.club_form.id.as_str(), |(_, s)| s);
            format!("{country_lower}/{old_slug}")
        };

        let old_id = self.club_form.id.clone();
        let moved_country = !self.club_form.is_new && old_id != target_id;

        let club_file = ClubFile {
            name: self.club_form.name.trim().to_owned(),
            country: self.club_form.country.clone(),
            state: if self.club_form.country == "BRA" {
                Some(self.club_form.state.clone())
            } else {
                None
            },
            level: self.club_form.level.clamp(1, 25),
            reputation: self.club_form.reputation.clamp(0, 5),
            colors: [
                self.club_form.color1.trim().to_lowercase(),
                self.club_form.color2.trim().to_lowercase(),
            ],
            rivals: self.club_form.rivals.clone(),
            stadium: StadiumFile {
                name: if self.club_form.stadium_name.trim().is_empty() {
                    self.club_form.name.trim().to_owned()
                } else {
                    self.club_form.stadium_name.trim().to_owned()
                },
                capacity: self.club_form.stadium_capacity.clamp(1000, 120000),
            },
            coach: CoachFile {
                name: if self.club_form.coach_name.trim().is_empty() {
                    draw_person_name(&self.club_form.coach_country, 42, Some(&mut self.name_lists))
                } else {
                    self.club_form.coach_name.trim().to_owned()
                },
                country: self.club_form.coach_country.clone(),
            },
        };

        if let Ok(bytes) = brasfoot_datapack::write::club_bytes(&club_file) {
            self.write_patch_file(&format!("clubs/{target_id}/{CLUB}"), bytes);
        }

        // Un-remove if it was previously in manifest.remove.clubs
        self.manifest.remove.clubs.retain(|c| c != &target_id);

        if self.club_form.is_new {
            // Generate initial squad, crest and kits so the new club is immediately valid
            self.rng_seed = self.rng_seed.wrapping_add(101);
            let squad = generate_squad(
                &club_file.country,
                club_file.level,
                club_file.reputation,
                false,
                self.rng_seed,
                Some(&mut self.name_lists),
            );
            if let Ok(csv_bytes) = brasfoot_datapack::write::players_bytes(&squad) {
                self.write_patch_file(&format!("clubs/{target_id}/{SQUAD}"), csv_bytes);
            }
            let crest = crest_png(&club_file.name, &club_file.colors[0], &club_file.colors[1], self.club_form.crest_pattern);
            let kit1 = kit_png(&club_file.colors[0], &club_file.colors[1], 0);
            let kit2 = kit_png(&club_file.colors[0], &club_file.colors[1], 1);
            self.write_patch_file(&format!("clubs/{target_id}/{CREST}"), crest);
            self.write_patch_file(&format!("clubs/{target_id}/{}", KITS[0]), kit1);
            self.write_patch_file(&format!("clubs/{target_id}/{}", KITS[1]), kit2);
        } else if moved_country {
            // Copy squad, youth and pictures to the new country folder and remove the old one
            if let Some(old_club) = self.composed.content.clubs.get(&old_id).cloned() {
                if let Some(sq) = &old_club.squad
                    && let Ok(b) = brasfoot_datapack::write::players_bytes(sq)
                {
                    self.write_patch_file(&format!("clubs/{target_id}/{SQUAD}"), b);
                }
                if let Some(yt) = &old_club.youth
                    && let Ok(b) = brasfoot_datapack::write::players_bytes(yt)
                {
                    self.write_patch_file(&format!("clubs/{target_id}/{YOUTH}"), b);
                }
                for pic in &old_club.pictures {
                    let old_path = format!("clubs/{old_id}/{pic}");
                    if let Some(bytes) = self.read_any_file(files, &old_path) {
                        self.write_patch_file(&format!("clubs/{target_id}/{pic}"), bytes);
                    }
                }
            }
            self.remove_club_internal(&old_id, files);
        }

        self.club_form.is_new = false;
        self.club_form.id = target_id.clone();
        self.selected_club = Some(target_id.clone());
        self.persist_and_recompose(files);
        self.select_club(&target_id);
        self.status_message = Some((t.text("editor-status-club-saved", None), false));
    }

    fn regenerate_club_art(&mut self, club_id: &str, t: &Translator, files: &GameFiles) {
        let crest = crest_png(
            &self.club_form.name,
            &self.club_form.color1,
            &self.club_form.color2,
            self.club_form.crest_pattern,
        );
        let kit1 = kit_png(&self.club_form.color1, &self.club_form.color2, 0);
        let kit2 = kit_png(&self.club_form.color1, &self.club_form.color2, 1);
        let kit3 = kit_png(&self.club_form.color1, &self.club_form.color2, 2);
        self.write_patch_file(&format!("clubs/{club_id}/{CREST}"), crest);
        self.write_patch_file(&format!("clubs/{club_id}/{}", KITS[0]), kit1);
        self.write_patch_file(&format!("clubs/{club_id}/{}", KITS[1]), kit2);
        self.write_patch_file(&format!("clubs/{club_id}/{}", KITS[2]), kit3);
        self.persist_and_recompose(files);
        self.status_message = Some((t.text("editor-status-art-generated", None), false));
    }

    pub(super) fn open_add_player_modal(&mut self, club_id: &str, youth: bool) {
        let club_country = self
            .composed
            .content
            .clubs
            .get(club_id)
            .and_then(|c| c.data.as_ref())
            .map(|d| d.country.clone())
            .unwrap_or_else(|| "BRA".to_owned());
        self.rng_seed = self.rng_seed.wrapping_add(13);
        let row = generate_player(
            &club_country,
            "MF",
            "R",
            false,
            youth,
            self.club_form.level,
            self.club_form.reputation,
            self.rng_seed,
            Some(&mut self.name_lists),
        );
        self.player_modal = Some(PlayerModal {
            club_id: club_id.to_owned(),
            youth,
            index: None,
            keep_adding: false,
            row,
            error: None,
        });
    }

    fn generate_club_squad(&mut self, club_id: &str, youth: bool, t: &Translator, files: &GameFiles) {
        let (country, level, reputation) = self
            .composed
            .content
            .clubs
            .get(club_id)
            .and_then(|c| c.data.as_ref())
            .map(|d| (d.country.clone(), d.level, d.reputation))
            .unwrap_or_else(|| ("BRA".to_owned(), 12, 2));
        self.rng_seed = self.rng_seed.wrapping_add(97);
        let squad = generate_squad(&country, level, reputation, youth, self.rng_seed, Some(&mut self.name_lists));
        self.write_players(club_id, youth, &squad, files);
        self.status_message = Some((t.text("editor-status-squad-generated", None), false));
    }

    fn auto_pick_starters(&mut self, club_id: &str, youth: bool, t: &Translator, files: &GameFiles) {
        let Some(club) = self.composed.content.clubs.get(club_id) else { return };
        let mut players = if youth {
            club.youth.clone().unwrap_or_default()
        } else {
            club.squad.clone().unwrap_or_default()
        };
        for p in &mut players {
            p.starter = false;
        }
        // Pick 1 GK, 2 FB, 2 CB, 4 MF, 2 FW by highest potential
        let targets = [("GK", 1usize), ("FB", 2), ("CB", 2), ("MF", 4), ("FW", 2)];
        let mut chosen = 0;
        for (pos, quota) in targets {
            let mut indices: Vec<usize> = players
                .iter()
                .enumerate()
                .filter(|(_, p)| p.position == pos && !p.starter)
                .map(|(i, _)| i)
                .collect();
            indices.sort_by(|&a, &b| players[b].potential.cmp(&players[a].potential));
            for idx in indices.into_iter().take(quota) {
                players[idx].starter = true;
                chosen += 1;
            }
        }
        // Fill remaining up to 11 if a position had fewer players
        if chosen < 11 {
            let mut rest: Vec<usize> = players
                .iter()
                .enumerate()
                .filter(|(_, p)| !p.starter && p.position != "GK")
                .map(|(i, _)| i)
                .collect();
            rest.sort_by(|&a, &b| players[b].potential.cmp(&players[a].potential));
            for idx in rest.into_iter().take(11 - chosen) {
                players[idx].starter = true;
            }
        }
        self.write_players(club_id, youth, &players, files);
        self.status_message = Some((t.text("editor-status-starters-picked", None), false));
    }

    pub(super) fn show_player_modal(&mut self, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
        let Some(mut modal) = self.player_modal.take() else { return };
        let mut open = true;
        let mut close_after = false;

        let title = if modal.index.is_some() {
            t.text("editor-player-edit-title", None)
        } else {
            t.text("editor-player-add-title", None)
        };

        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(480.0, 380.0))
            .frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(18))
            .show(ctx, |ui| {
                if let Some(err) = &modal.error {
                    menu::error(ui, err);
                }

                // Name + Random Name button
                menu::field_label(ui, &t.text("editor-field-player-name", None));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.row.name)
                            .hint_text(t.text("editor-field-player-name-hint", None))
                            .desired_width(ui.available_width() - 110.0),
                    );
                    if controls::button(ui, &t.text("editor-draw-random-name", None), controls::Kind::Secondary, true).clicked() {
                        self.rng_seed = self.rng_seed.wrapping_add(31);
                        modal.row.name = draw_person_name(&modal.row.country, self.rng_seed, Some(&mut self.name_lists));
                    }
                });

                ui.add_space(8.0);

                // Position, Side, Country
                ui.columns(3, |cols| {
                    cols[0].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-col-pos", None));
                        egui::ComboBox::from_id_salt("modal-player-pos")
                            .width(ui.available_width())
                            .selected_text(position_label(t, &modal.row.position))
                            .show_ui(ui, |ui| {
                                for &pos in &codes::POSITIONS {
                                    if ui.selectable_label(modal.row.position == pos, position_label(t, pos)).clicked() {
                                        modal.row.position = pos.to_owned();
                                    }
                                }
                            });
                    });
                    cols[1].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-col-side", None));
                        egui::ComboBox::from_id_salt("modal-player-side")
                            .width(ui.available_width())
                            .selected_text(side_label(t, &modal.row.side))
                            .show_ui(ui, |ui| {
                                for &s in &codes::SIDES {
                                    if ui.selectable_label(modal.row.side == s, side_label(t, s)).clicked() {
                                        modal.row.side = s.to_owned();
                                    }
                                }
                            });
                    });
                    cols[2].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-col-country", None));
                        egui::ComboBox::from_id_salt("modal-player-country")
                            .width(ui.available_width())
                            .selected_text(format!("{} ({})", country_label(t, &modal.row.country), modal.row.country))
                            .show_ui(ui, |ui| {
                                for &code in &codes::COUNTRY_FIFA {
                                    let label = format!("{} ({code})", country_label(t, code));
                                    if ui.selectable_label(modal.row.country == code, label).clicked() {
                                        modal.row.country = code.to_owned();
                                    }
                                }
                            });
                    });
                });

                ui.add_space(8.0);

                // Age & Potential
                let (min_age, max_age) = if modal.youth { (16, 20) } else { (16, 48) };
                modal.row.age = modal.row.age.clamp(min_age, max_age);
                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-col-age", None));
                        ui.horizontal(|ui| {
                            if controls::stepper(ui, "−", modal.row.age > min_age).clicked() {
                                modal.row.age -= 1;
                            }
                            ui.label(RichText::new(modal.row.age.to_string()).font(theme::bold(15.0)));
                            if controls::stepper(ui, "+", modal.row.age < max_age).clicked() {
                                modal.row.age += 1;
                            }
                        });
                    });
                    cols[1].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-col-potential", None));
                        ui.horizontal(|ui| {
                            if controls::stepper(ui, "−", modal.row.potential > 0).clicked() {
                                modal.row.potential -= 1;
                            }
                            ui.label(RichText::new(format!("{}/10", modal.row.potential)).font(theme::bold(15.0)));
                            if controls::stepper(ui, "+", modal.row.potential < 10).clicked() {
                                modal.row.potential += 1;
                            }
                        });
                    });
                });

                ui.add_space(8.0);

                // Trait 1 & Trait 2
                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-field-trait1", None));
                        trait_combo(ui, t, "modal-player-trait1", &mut modal.row.trait1);
                    });
                    cols[1].vertical(|ui| {
                        menu::field_label(ui, &t.text("editor-field-trait2", None));
                        trait_combo(ui, t, "modal-player-trait2", &mut modal.row.trait2);
                    });
                });

                ui.add_space(10.0);

                // Checkboxes: Starter, Star, World Class
                ui.horizontal_wrapped(|ui| {
                    menu::check_row(ui, &mut modal.row.starter, &t.text("editor-col-starter", None), true);
                    ui.add_space(12.0);
                    if menu::check_row(ui, &mut modal.row.star, &t.text("editor-col-star", None), true) && !modal.row.star {
                        modal.row.world_class = false;
                    }
                    ui.add_space(12.0);
                    if menu::check_row(ui, &mut modal.row.world_class, &t.text("editor-col-world-class", None), true) && modal.row.world_class {
                        modal.row.star = true;
                    }
                });

                if modal.index.is_none() {
                    ui.add_space(6.0);
                    menu::check_row(ui, &mut modal.keep_adding, &t.text("editor-player-keep-adding", None), true);
                }

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if controls::button(ui, &t.text("editor-cancel", None), controls::Kind::Secondary, true).clicked() {
                        close_after = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if controls::button(ui, &t.text("editor-save", None), controls::Kind::Primary, true).clicked() {
                            let mut list = self
                                .composed
                                .content
                                .clubs
                                .get(&modal.club_id)
                                .and_then(|c| if modal.youth { c.youth.clone() } else { c.squad.clone() })
                                .unwrap_or_default();
                            match modal.index {
                                Some(idx) if idx < list.len() => list[idx] = modal.row.clone(),
                                _ => list.push(modal.row.clone()),
                            }
                            self.write_players(&modal.club_id, modal.youth, &list, files);
                            if modal.index.is_none() && modal.keep_adding {
                                self.rng_seed = self.rng_seed.wrapping_add(47);
                                modal.row.name = draw_person_name(&modal.row.country, self.rng_seed, Some(&mut self.name_lists));
                            } else {
                                close_after = true;
                            }
                        }
                    });
                });
            });

        if open && !close_after {
            self.player_modal = Some(modal);
        }
    }

    pub(super) fn show_transfer_modal(&mut self, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
        let Some(mut modal) = self.transfer_modal.take() else { return };
        let mut open = true;
        let mut done = false;

        egui::Window::new(t.text("editor-player-transfer-title", None))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(440.0, 380.0))
            .frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(18))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(t.text(
                        "editor-player-transfer-subtitle",
                        Some(&args([("player", modal.player_name.clone())])),
                    ))
                    .font(theme::bold(14.0)),
                );
                ui.add_space(8.0);
                ui.add(
                    egui::TextEdit::singleline(&mut modal.search)
                        .hint_text(t.text("editor-club-search-hint", None))
                        .desired_width(ui.available_width()),
                );
                ui.add_space(6.0);

                let q = deunicode::deunicode(&modal.search).to_lowercase();
                let targets: Vec<(String, String, String)> = self
                    .composed
                    .content
                    .clubs
                    .values()
                    .filter_map(|c| {
                        let d = c.data.as_ref()?;
                        if c.id == modal.from_club {
                            return None;
                        }
                        if !q.is_empty()
                            && !deunicode::deunicode(&d.name).to_lowercase().contains(&q)
                            && !c.id.contains(&q)
                        {
                            return None;
                        }
                        Some((c.id.clone(), d.name.clone(), d.country.clone()))
                    })
                    .take(100)
                    .collect();

                egui::Frame::new()
                    .fill(theme::OUTER)
                    .corner_radius(6)
                    .inner_margin(6)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical()
                            .id_salt("transfer-target-scroll")
                            .max_height(210.0)
                            .show(ui, |ui| {
                                for (cid, cname, ccountry) in &targets {
                                    let picked = modal.target_club.as_deref() == Some(cid.as_str());
                                    if ui
                                        .selectable_label(picked, format!("{cname} ({ccountry} · {cid})"))
                                        .clicked()
                                    {
                                        modal.target_club = Some(cid.clone());
                                    }
                                }
                            });
                    });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if controls::button(ui, &t.text("editor-cancel", None), controls::Kind::Secondary, true).clicked() {
                        done = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if controls::button(
                            ui,
                            &t.text("editor-player-transfer-confirm", None),
                            controls::Kind::Primary,
                            modal.target_club.is_some(),
                        )
                        .clicked()
                            && let Some(target_id) = modal.target_club.clone()
                        {
                            self.transfer_player(&modal.from_club, modal.youth, modal.player_index, &target_id, t, files);
                            done = true;
                        }
                    });
                });
            });

        if open && !done {
            self.transfer_modal = Some(modal);
        }
    }
}

fn full_text_edit(ui: &mut egui::Ui, text: &mut String) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(text)
            .desired_width((ui.available_width() - 16.0).max(28.0)),
    )
}

fn header_cell(ui: &mut egui::Ui, text: &str, width: f32) {
    ui.allocate_ui_with_layout(
        vec2(width, 18.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            ui.add(egui::Label::new(RichText::new(text).font(theme::bold(11.0)).color(theme::MUTED)).truncate());
        },
    );
}

fn table_cell(ui: &mut egui::Ui, width: f32, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        vec2(width, 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            add_contents(ui);
        },
    );
}

fn color_field(ui: &mut egui::Ui, hex: &mut String) {
    ui.horizontal(|ui| {
        let mut rgba = parse_hex_color(hex).unwrap_or(Color32::WHITE).to_array();
        if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
            *hex = format_hex_color(Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], 255));
        }
        ui.add(egui::TextEdit::singleline(hex).desired_width((ui.available_width() - 16.0).max(28.0)));
    });
}

fn trait_combo(ui: &mut egui::Ui, t: &Translator, id_salt: &str, value: &mut String) {
    let selected = if value.is_empty() {
        t.text("editor-trait-none", None)
    } else {
        trait_label(t, value)
    };
    egui::ComboBox::from_id_salt(id_salt)
        .width(ui.available_width())
        .selected_text(selected)
        .show_ui(ui, |ui| {
            if ui.selectable_label(value.is_empty(), t.text("editor-trait-none", None)).clicked() {
                value.clear();
            }
            for &tr in &codes::TRAITS {
                if ui.selectable_label(value == tr, trait_label(t, tr)).clicked() {
                    *value = tr.to_owned();
                }
            }
        });
}
