//! Global Player Search tab of the Editor: search across every club's squad and youth players by
//! name, position, nationality, potential, star/world-class status, or duplicate names, and edit,
//! transfer or delete any player directly.

use std::collections::HashMap;

use brasfoot_datapack::codes;
use brasfoot_datapack::format::PlayerRow;
use brasfoot_i18n::{Translator, args};
use eframe::egui::{self, Color32, RichText, vec2};

use crate::game_files::GameFiles;
use crate::screens::menu;
use crate::theme;

use super::{
    EditorScreen, PlayerModal, SquadTab, Tab, TransferModal, country_label, position_color,
    position_label, side_label, trait_label,
};

struct SearchHit {
    club_id: String,
    club_name: String,
    youth: bool,
    index: usize,
    player: PlayerRow,
}

impl EditorScreen {
    pub(super) fn show_search_tab(
        &mut self,
        ui: &mut egui::Ui,
        t: &Translator,
        files: &GameFiles,
    ) {
        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Filter controls row 1
            ui.columns(4, |cols| {
                cols[0].vertical(|ui| {
                    menu::field_label(ui, &t.text("editor-search-player-name", None));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.player_search_query)
                            .hint_text(t.text("editor-search-player-hint", None))
                            .desired_width((ui.available_width() - 16.0).max(28.0)),
                    );
                });
                cols[1].vertical(|ui| {
                    menu::field_label(ui, &t.text("editor-col-pos", None));
                    let pos_text = if self.player_search_pos.is_empty() {
                        t.text("editor-filter-all", None)
                    } else {
                        position_label(t, &self.player_search_pos)
                    };
                    egui::ComboBox::from_id_salt("editor-search-pos")
                        .width((ui.available_width() - 4.0).max(40.0))
                        .truncate()
                        .selected_text(pos_text)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(self.player_search_pos.is_empty(), t.text("editor-filter-all", None)).clicked() {
                                self.player_search_pos.clear();
                            }
                            for &pos in &codes::POSITIONS {
                                if ui.selectable_label(self.player_search_pos == pos, position_label(t, pos)).clicked() {
                                    self.player_search_pos = pos.to_owned();
                                }
                            }
                        });
                });
                cols[2].vertical(|ui| {
                    menu::field_label(ui, &t.text("editor-col-country", None));
                    let country_text = if self.player_search_country.is_empty() {
                        t.text("editor-filter-all-countries", None)
                    } else {
                        country_label(t, &self.player_search_country)
                    };
                    egui::ComboBox::from_id_salt("editor-search-country")
                        .width((ui.available_width() - 4.0).max(40.0))
                        .truncate()
                        .selected_text(country_text)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(self.player_search_country.is_empty(), t.text("editor-filter-all-countries", None)).clicked() {
                                self.player_search_country.clear();
                            }
                            for &code in &codes::COUNTRY_FIFA {
                                let label = format!("{} ({code})", country_label(t, code));
                                if ui.selectable_label(self.player_search_country == code, label).clicked() {
                                    self.player_search_country = code.to_owned();
                                }
                            }
                        });
                });
                cols[3].vertical(|ui| {
                    menu::field_label(ui, &t.text("editor-search-min-potential", None));
                    ui.add(egui::Slider::new(&mut self.player_search_min_pot, 0..=10));
                });
            });

            ui.add_space(8.0);

            // Filter controls row 2: Checkboxes
            ui.horizontal_wrapped(|ui| {
                menu::check_row(ui, &mut self.player_search_stars_only, &t.text("editor-search-stars-only", None), true);
                ui.add_space(12.0);
                menu::check_row(ui, &mut self.player_search_wc_only, &t.text("editor-search-wc-only", None), true);
                ui.add_space(12.0);
                menu::check_row(ui, &mut self.player_search_duplicates_only, &t.text("editor-search-duplicates-only", None), true);
            });
        });

        ui.add_space(12.0);

        // Compute duplicate name+country counts when `player_search_duplicates_only` is on
        let mut name_counts: HashMap<(String, String), usize> = HashMap::new();
        if self.player_search_duplicates_only {
            for club in self.composed.content.clubs.values() {
                for p in club.squad.iter().flatten().chain(club.youth.iter().flatten()) {
                    let norm = deunicode::deunicode(p.name.trim()).to_lowercase();
                    if !norm.is_empty() {
                        *name_counts.entry((norm, p.country.clone())).or_insert(0) += 1;
                    }
                }
            }
        }

        let query = deunicode::deunicode(self.player_search_query.trim()).to_lowercase();
        let mut hits: Vec<SearchHit> = Vec::new();
        let mut total_matches = 0usize;

        for club in self.composed.content.clubs.values() {
            let Some(data) = &club.data else { continue };
            let lists = [
                (false, club.squad.as_deref().unwrap_or(&[])),
                (true, club.youth.as_deref().unwrap_or(&[])),
            ];
            for (youth, rows) in lists {
                for (index, p) in rows.iter().enumerate() {
                    if !self.player_search_pos.is_empty() && p.position != self.player_search_pos {
                        continue;
                    }
                    if !self.player_search_country.is_empty() && p.country != self.player_search_country {
                        continue;
                    }
                    if p.potential < self.player_search_min_pot {
                        continue;
                    }
                    if self.player_search_stars_only && !p.star {
                        continue;
                    }
                    if self.player_search_wc_only && !p.world_class {
                        continue;
                    }
                    if self.player_search_duplicates_only {
                        let norm = deunicode::deunicode(p.name.trim()).to_lowercase();
                        if norm.is_empty() || name_counts.get(&(norm, p.country.clone())).copied().unwrap_or(0) < 2 {
                            continue;
                        }
                    }
                    if !query.is_empty() {
                        let norm_name = deunicode::deunicode(&p.name).to_lowercase();
                        if !norm_name.contains(&query) {
                            continue;
                        }
                    }
                    total_matches += 1;
                    if hits.len() < 250 {
                        hits.push(SearchHit {
                            club_id: club.id.clone(),
                            club_name: data.name.clone(),
                            youth,
                            index,
                            player: p.clone(),
                        });
                    }
                }
            }
        }

        let mut open_club: Option<(String, bool)> = None;
        let mut edit_hit: Option<SearchHit> = None;
        let mut transfer_hit: Option<SearchHit> = None;
        let mut delete_hit: Option<(String, bool, usize)> = None;

        menu::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(t.text(
                    "editor-search-results-count",
                    Some(&args([("shown", hits.len()), ("total", total_matches)])),
                ))
                .font(theme::bold(13.0))
                .color(theme::MUTED),
            );
            ui.add_space(6.0);

            egui::ScrollArea::vertical()
                .id_salt("editor-global-search-scroll")
                .min_scrolled_height(420.0)
                .max_height(500.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, hit) in hits.iter().enumerate() {
                        let p = &hit.player;
                        egui::Frame::new()
                            .fill(if idx % 2 == 1 { theme::ROW_ALT } else { theme::OUTER })
                            .corner_radius(4)
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    // Pos badge
                                    search_cell(ui, 44.0, |ui| {
                                        super::badge(ui, &position_label(t, &p.position), position_color(&p.position));
                                    });
                                    // Side
                                    search_cell(ui, 28.0, |ui| {
                                        ui.label(RichText::new(side_label(t, &p.side)).font(theme::bold(11.0)).color(theme::MUTED));
                                    });
                                    // Player Name
                                    search_cell(ui, 185.0, |ui| {
                                        let label = if p.name.is_empty() {
                                            t.text("editor-player-drawn-name", None)
                                        } else {
                                            p.name.clone()
                                        };
                                        ui.add(egui::Label::new(RichText::new(label).font(theme::bold(13.0))).truncate());
                                    });
                                    // Club (clickable)
                                    search_cell(ui, 195.0, |ui| {
                                        ui.horizontal(|ui| {
                                            self.draw_club_crest(ui, files, &hit.club_id, 18.0);
                                            if ui
                                                .add(
                                                    egui::Label::new(
                                                        RichText::new(&hit.club_name)
                                                            .font(theme::regular(12.0))
                                                            .color(theme::TEXT_BLUE),
                                                    )
                                                    .truncate()
                                                    .sense(egui::Sense::click()),
                                                )
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                open_club = Some((hit.club_id.clone(), hit.youth));
                                            }
                                        });
                                    });
                                    // Country & Age & Pot
                                    search_cell(ui, 130.0, |ui| {
                                        ui.horizontal(|ui| {
                                            if let Some(cid) = codes::country_id(&p.country) {
                                                super::draw_flag(ui, files, cid, 14.0);
                                            }
                                            ui.label(RichText::new(format!("{} · {}a · Pot {}", p.country, p.age, p.potential)).font(theme::regular(11.5)).color(theme::MUTED));
                                        });
                                    });
                                    // Star / WC
                                    search_cell(ui, 42.0, |ui| {
                                        ui.horizontal(|ui| {
                                            if p.star {
                                                ui.label(RichText::new("★").color(Color32::from_rgb(0xf5, 0xc8, 0x42)));
                                            }
                                            if p.world_class {
                                                ui.label(RichText::new("✪").color(Color32::from_rgb(0xef, 0x44, 0x44)));
                                            }
                                        });
                                    });
                                    // Traits
                                    search_cell(ui, 150.0, |ui| {
                                        let mut tr = String::new();
                                        if !p.trait1.is_empty() {
                                            tr.push_str(&trait_label(t, &p.trait1));
                                        }
                                        if !p.trait2.is_empty() {
                                            if !tr.is_empty() {
                                                tr.push_str(" · ");
                                            }
                                            tr.push_str(&trait_label(t, &p.trait2));
                                        }
                                        ui.add(egui::Label::new(RichText::new(tr).font(theme::regular(11.0)).color(theme::MUTED)).truncate());
                                    });

                                    // Actions
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui
                                            .small_button("🗑")
                                            .on_hover_text(t.text("editor-player-delete", None))
                                            .clicked()
                                        {
                                            delete_hit = Some((hit.club_id.clone(), hit.youth, hit.index));
                                        }
                                        if ui
                                            .small_button("⇄")
                                            .on_hover_text(t.text("editor-player-transfer", None))
                                            .clicked()
                                        {
                                            transfer_hit = Some(SearchHit {
                                                club_id: hit.club_id.clone(),
                                                club_name: hit.club_name.clone(),
                                                youth: hit.youth,
                                                index: hit.index,
                                                player: p.clone(),
                                            });
                                        }
                                        if ui
                                            .small_button(&t.text("editor-action-edit-short", None))
                                            .on_hover_text(t.text("editor-player-edit", None))
                                            .clicked()
                                        {
                                            edit_hit = Some(SearchHit {
                                                club_id: hit.club_id.clone(),
                                                club_name: hit.club_name.clone(),
                                                youth: hit.youth,
                                                index: hit.index,
                                                player: p.clone(),
                                            });
                                        }
                                    });
                                });
                            });
                    }
                });
        });

        if let Some((cid, youth)) = open_club {
            self.select_club(&cid);
            self.squad_tab = if youth { SquadTab::Youth } else { SquadTab::Main };
            self.tab = Tab::Clubs;
        }
        if let Some(hit) = edit_hit {
            self.player_modal = Some(PlayerModal {
                club_id: hit.club_id,
                youth: hit.youth,
                index: Some(hit.index),
                keep_adding: false,
                row: hit.player,
                error: None,
            });
        }
        if let Some(hit) = transfer_hit {
            self.transfer_modal = Some(TransferModal {
                from_club: hit.club_id,
                youth: hit.youth,
                player_index: hit.index,
                player_name: if hit.player.name.is_empty() {
                    t.text("editor-player-drawn-name", None)
                } else {
                    hit.player.name
                },
                search: String::new(),
                target_club: None,
            });
        }
        if let Some((cid, youth, idx)) = delete_hit {
            let mut list = self
                .composed
                .content
                .clubs
                .get(&cid)
                .and_then(|c| if youth { c.youth.clone() } else { c.squad.clone() })
                .unwrap_or_default();
            if idx < list.len() {
                list.remove(idx);
                self.write_players(&cid, youth, &list, files);
            }
        }
    }
}

fn search_cell(ui: &mut egui::Ui, width: f32, add_contents: impl FnOnce(&mut egui::Ui)) {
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
