// SPDX-License-Identifier: GPL-2.0-or-later
//! Extra dialogs — ports of fetchdialog.cpp, filterdialog.cpp,
//! reportdialog.cpp, exportdialog.cpp, importdialog.cpp,
//! configdialog.cpp (settings) on egui.

use eframe::egui;

use crate::app::{Dialog, TellicoApp};
use crate::charts::{compute, ReportType};
use crate::fetch::FetchKey;

impl TellicoApp {
    pub fn draw_extra_dialogs(&mut self, ctx: &egui::Context) {
        match self.dialog.clone() {
            Dialog::Fetch => self.dialog_fetch(ctx),
            Dialog::Filter => self.dialog_filter(ctx),
            Dialog::Report => self.dialog_report(ctx),
            Dialog::Export => self.dialog_export(ctx),
            Dialog::Import => self.dialog_import(ctx),
            Dialog::Merge => self.dialog_merge(ctx),
            Dialog::Settings => self.dialog_settings(ctx),
            _ => {}
        }
    }

    // ---------- Fetch dialog (fetchdialog.cpp) ----------

    fn dialog_fetch(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_search = false;
        let mut do_add = false;
        let mut do_close = false;
        egui::Window::new("Internet Search")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .default_width(560.0)
            .default_height(420.0)
            .show(ctx, |ui| {
                // source combo
                let sources =
                    crate::fetch::available_fetchers(self.doc.collection.coll_type);
                ui.horizontal(|ui| {
                    ui.label("Source:");
                    if sources.is_empty() {
                        ui.label(
                            egui::RichText::new("no source for this collection type").small(),
                        );
                    } else {
                        // the embedded source icon (C++ fetcher icons)
                        let lower = self.fetch_source.to_lowercase();
                        let icon_name: &str = match lower.as_str() {
                            s if s.contains("musicbrainz") => "sru",
                            s if s.contains("discogs") => "discogs",
                            s if s.contains("moviedb") || s.contains("tmdb") => "tellico",
                            _ => "tellico",
                        };
                        if let Some((tex, size)) = self
                            .icon_cache
                            .texture_sized(ui.ctx(), icon_name, 14.0)
                        {
                            ui.image((tex.id(), size));
                        }
                        if self.fetch_source.is_empty() {
                            self.fetch_source = sources[0].to_string();
                        }
                        egui::ComboBox::from_id_salt("fetch-source")
                            .selected_text(&self.fetch_source)
                            .show_ui(ui, |ui| {
                                for s in sources {
                                    if ui
                                        .selectable_value(&mut self.fetch_source, s.to_string(), s)
                                        .clicked()
                                    {
                                        self.fetch_results.clear();
                                        self.fetch_selected.clear();
                                    }
                                }
                            });
                    }
                });
                // search key
                ui.horizontal(|ui| {
                    ui.label("Search by:");
                    let keys = match self.fetch_source.as_str() {
                        "OpenLibrary" => vec![
                            FetchKey::Title,
                            FetchKey::Person,
                            FetchKey::ISBN,
                            FetchKey::LCCN,
                        ],
                        "TheMovieDB" => vec![FetchKey::Title, FetchKey::Person],
                        _ => vec![FetchKey::Title],
                    };
                    if !keys.contains(&self.fetch_key) {
                        self.fetch_key = keys[0];
                    }
                    egui::ComboBox::from_id_salt("fetch-key")
                        .selected_text(self.fetch_key.label())
                        .show_ui(ui, |ui| {
                            for k in keys {
                                ui.selectable_value(
                                    &mut self.fetch_key,
                                    k,
                                    k.label(),
                                );
                            }
                        });
                });
                ui.text_edit_singleline(&mut self.fetch_term);
                ui.horizontal(|ui| {
                    if ui.button("Search").clicked() {
                        do_search = true;
                    }
                    if ui.button("Close").clicked() {
                        do_close = true;
                    }
                });
                if !self.fetch_error.is_empty() {
                    ui.label(
                        egui::RichText::new(format!("Error: {}", self.fetch_error)).color(
                            egui::Color32::RED,
                        ),
                    );
                }
                ui.separator();
                // results list with checkboxes
                if !self.fetch_results.is_empty() {
                    ui.label(format!(
                        "{} results — select to add:",
                        self.fetch_results.len()
                    ));
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for (i, r) in self.fetch_results.iter().enumerate() {
                            let mut checked = self.fetch_selected.contains(&i);
                            ui.checkbox(&mut checked, &r.title);
                            if checked {
                                self.fetch_selected.insert(i);
                            } else {
                                self.fetch_selected.remove(&i);
                            }
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Add Selected").clicked() {
                            do_add = true;
                        }
                        if ui
                            .button(format!("Select All ({})", self.fetch_results.len()))
                            .clicked()
                        {
                            for i in 0..self.fetch_results.len() {
                                self.fetch_selected.insert(i);
                            }
                        }
                    });
                } else if self.fetch_error.is_empty() {
                    ui.label("No results yet.");
                }
            });
        if !open || do_close {
            self.dialog = Dialog::None;
        }
        if do_search {
            self.run_fetch();
        }
        if do_add {
            self.add_fetched();
        }
    }

    // ---------- Filter dialog (filterdialog.cpp) ----------

    fn dialog_filter(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_apply = false;
        egui::Window::new("Edit Filter")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Match:");
                    ui.selectable_value(&mut self.filter_match_all, true, "all rules");
                    ui.selectable_value(&mut self.filter_match_all, false, "any rule");
                });
                ui.separator();
                let field_names: Vec<String> = self.doc.collection.field_names();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for i in 0..self.filter_rules.len() {
                        ui.horizontal(|ui| {
                            // field selector (empty = any field)
                            let rule = &mut self.filter_rules[i];
                            egui::ComboBox::from_id_salt(format!("ff{}", i))
                                .selected_text(if rule.0.is_empty() {
                                    "(any field)".to_string()
                                } else {
                                    rule.0.clone()
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut rule.0, String::new(), "(any field)");
                                    for n in &field_names {
                                        ui.selectable_value(&mut rule.0, n.clone(), n.clone());
                                    }
                                });
                            // function
                            let funcs: Vec<&'static str> = crate::data::filter::FilterFunction::all()
                                .iter()
                                .map(|f| f.clone().to_str())
                                .collect();
                            egui::ComboBox::from_id_salt(format!("fop{}", i))
                                .selected_text(&rule.1)
                                .show_ui(ui, |ui| {
                                    for f in funcs {
                                        ui.selectable_value(&mut rule.1, f.to_string(), f);
                                    }
                                });
                            ui.text_edit_singleline(&mut rule.2);
                            if ui.button("−").clicked() {
                                self.filter_rules.remove(i);
                            }
                        });
                    }
                });
                if ui.button("+ Add rule").clicked() {
                    self.filter_rules
                        .push((String::new(), "contains".into(), String::new()));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Apply").clicked() {
                        do_apply = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.dialog = Dialog::None;
                    }
                });
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_apply {
            self.apply_filter_rules();
            self.dialog = Dialog::None;
        }
    }

    // ---------- Report dialog (reportdialog.cpp) ----------

    fn dialog_report(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_render = false;
        egui::Window::new("Chart Report")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Report:");
                    for t in [
                        ReportType::GroupSummary,
                        ReportType::CollectionSize,
                        ReportType::YearDistribution,
                    ] {
                        ui.selectable_value(&mut self.report_kind, t, t.title());
                    }
                });
                // group field for GroupSummary/CollectionSize
                if self.report_kind != ReportType::YearDistribution {
                    let groupable: Vec<String> = self
                        .doc
                        .collection
                        .fields
                        .iter()
                        .map(|f| f.borrow().name.clone())
                        .collect();
                    ui.horizontal(|ui| {
                        ui.label("Field:");
                        egui::ComboBox::from_id_salt("report-field")
                            .selected_text(if self.report_field.is_empty() {
                                "—".into()
                            } else {
                                self.report_field.clone()
                            })
                            .show_ui(ui, |ui| {
                                for n in groupable {
                                    ui.selectable_value(&mut self.report_field, n.clone(), n);
                                }
                            });
                    });
                }
                if ui.button("Render Chart").clicked() {
                    do_render = true;
                }
                ui.separator();
                // bar chart drawn with egui
                let bars = compute(&self.doc, self.report_kind, &self.report_field);
                if bars.is_empty() {
                    ui.label("No data for this report.");
                } else {
                    let max: i64 = bars.iter().map(|b| b.value).max().unwrap_or(1).max(1);
                    ui.heading(self.report_kind.title());
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for bar in &bars {
                            ui.horizontal(|ui| {
                                let frac = bar.value as f32 / max as f32;
                                let bar_color = egui::Color32::from_rgb(54, 105, 170);
                                let (rect, resp) =
                                    ui.allocate_exact_size(egui::vec2(220.0, 14.0), egui::Sense::hover());
                                let full = rect.width();
                                ui.painter().rect_filled(
                                    rect,
                                    3.0,
                                    egui::Color32::from_gray(60),
                                );
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        rect.min,
                                        egui::vec2(full * frac, rect.height()),
                                    ),
                                    3.0,
                                    bar_color,
                                );
                                let _ = resp;
                                ui.label(format!("{} ({})", bar.label, bar.value));
                            });
                        }
                    });
                    let total: i64 = bars.iter().map(|b| b.value).sum();
                    ui.label(egui::RichText::new(format!("Total: {}", total)).italics());
                }
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_render {
            self.status = format!("Chart rendered: {}", self.report_kind.title());
        }
    }

    // ---------- Export dialog (exportdialog.cpp) ----------

    fn dialog_export(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_export = false;
        egui::Window::new("Export Collection")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .show(ctx, |ui| {
                let mut formats = vec!["CSV", "HTML", "Text", "XML"];
                if self.doc.collection.coll_type == crate::data::collection::CollectionType::Bibtex
                {
                    formats.push("Bibtex");
                    formats.push("Bibtexml");
                }
                if !formats.contains(&self.export_format.as_str()) {
                    self.export_format = formats[0].to_string();
                }
                ui.label("Export format:");
                egui::ComboBox::from_id_salt("export-format")
                    .selected_text(&self.export_format)
                    .show_ui(ui, |ui| {
                        for f in formats {
                            ui.selectable_value(&mut self.export_format, f.to_string(), f);
                        }
                    });
                ui.separator();
                ui.label(format!(
                    "{} entries will be exported.",
                    self.doc.entry_count()
                ));
                ui.separator();
                if ui.button("Choose File…").clicked() {
                    do_export = true;
                }
                if ui.button("Cancel").clicked() {
                    self.dialog = Dialog::None;
                }
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_export {
            self.export_current_format();
            self.dialog = Dialog::None;
        }
    }

    // ---------- Import dialog (importdialog.cpp) ----------

    fn dialog_import(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut picked: Option<std::path::PathBuf> = None;
        egui::Window::new("Import")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .show(ctx, |ui| {
                let mut formats = vec![
                    "Tellico",
                    "CSV",
                    "Bibtex",
                    "RIS",
                    "CIW (Web of Science)",
                    "Alexandria (library dir)",
                    "Audio files (MP3 dir)",
                ];
                if !formats.contains(&self.import_format.as_str()) {
                    self.import_format = formats[0].to_string();
                }
                ui.label("Import format:");
                egui::ComboBox::from_id_salt("import-format")
                    .selected_text(&self.import_format)
                    .show_ui(ui, |ui| {
                        for f in formats {
                            ui.selectable_value(&mut self.import_format, f.to_string(), f);
                        }
                    });
                ui.separator();
                let filter_name = match self.import_format.as_str() {
                    "Tellico" => ("Tellico files", vec!["tc", "xml"]),
                    "CSV" => ("CSV", vec!["csv"]),
                    "Bibtex" => ("Bibtex", vec!["bib", "txt"]),
                    "RIS" => ("RIS", vec!["ris", "txt"]),
                    "CIW (Web of Science)" => ("CIW", vec!["ciw", "txt"]),
                    _ => ("All files", vec![]),
                };
                let needs_dir = matches!(
                    self.import_format.as_str(),
                    "Alexandria (library dir)" | "Audio files (MP3 dir)"
                );
                if needs_dir {
                    if ui.button("Choose Directory…").clicked() {
                        if let Some(d) = rfd::FileDialog::new()
                            .set_title("Import directory")
                            .pick_folder()
                        {
                            picked = Some(d);
                        }
                    }
                } else if ui.button("Choose File…").clicked() {
                    picked = rfd::FileDialog::new()
                        .set_title("Import file")
                        .add_filter(filter_name.0, &filter_name.1)
                        .pick_file();
                }
                if ui.button("Cancel").clicked() {
                    self.dialog = Dialog::None;
                }
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if let Some(p) = picked {
            self.import_current_format(&p);
            self.dialog = Dialog::None;
        }
    }

    // ---------- Merge dialog (entrymerger) ----------

    fn dialog_merge(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_merge = false;
        egui::Window::new("Merge Entries")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Merge {} selected entries into the first one?",
                    self.selected.len()
                ));
                ui.label("Empty fields are filled from the others; multi-value fields are unioned; conflicting values keep the first.");
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Merge").clicked() {
                        do_merge = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.dialog = Dialog::None;
                    }
                });
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_merge {
            self.merge_selected();
            self.dialog = Dialog::None;
        }
    }

    // ---------- Settings (configdialog.cpp) ----------

    fn dialog_settings(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_save = false;
        // load current values into the buffer once
        if self.settings_buf.is_empty() {
            self.settings_buf = vec![
                ("tmdb_token".to_string(), crate::config::get("tmdb_token")),
                ("musicbrainz_token".to_string(), crate::config::get("musicbrainz_token")),
                ("discogs_token".to_string(), crate::config::get("discogs_token")),
                ("quote_style".to_string(), crate::config::get("quote_style")),
                (
                    "bibtex_expand_macros".to_string(),
                    crate::config::get("bibtex_expand_macros"),
                ),
                (
                    "bibtex_package_url".to_string(),
                    crate::config::get("bibtex_package_url"),
                ),
                (
                    "bibtex_skip_empty".to_string(),
                    crate::config::get("bibtex_skip_empty"),
                ),
                ("html_grouped".to_string(), crate::config::get("html_grouped")),
                ("text_grouped".to_string(), crate::config::get("text_grouped")),
            ];
        }
        let mut saved_key: Option<String> = None;
        egui::Window::new("Settings")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.heading("Fetch API keys");
                for row in self.settings_buf.iter_mut() {
                    ui.horizontal(|ui| {
                        ui.label(row.0.clone());
                        ui.text_edit_singleline(&mut row.1);
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        do_save = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.dialog = Dialog::None;
                    }
                });
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_save {
            for (k, v) in self.settings_buf.clone() {
                crate::config::set(&k, &v);
                if k == "tmdb_token" {
                    saved_key = Some(v.clone());
                }
            }
            self.status = "Settings saved.".into();
            self.settings_buf.clear();
            self.dialog = Dialog::None;
        }
        let _ = saved_key;
    }
}
