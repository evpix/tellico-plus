// SPDX-License-Identifier: GPL-2.0-or-later
//! Extra dialogs — ports of filterdialog.cpp,
//! reportdialog.cpp, exportdialog.cpp, importdialog.cpp,
//! configdialog.cpp (settings) on egui.

use eframe::egui;

use crate::i18n::{t, tf};
use crate::app::{Dialog, TellicoApp};
use crate::charts::{compute, ReportType};

impl TellicoApp {
    // ---------- Filter dialog (filterdialog.cpp) ----------

    pub(crate) fn dialog_filter(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_apply = false;
        egui::Window::new("Edit Filter")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t("Совпадение:"));
                    ui.selectable_value(&mut self.filter_match_all, true, t("все правила"));
                    ui.selectable_value(&mut self.filter_match_all, false, t("любое правило"));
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
                                    t("(любое поле)").to_string()
                                } else {
                                    rule.0.clone()
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut rule.0, String::new(), t("(любое поле)"));
                                    for n in &field_names {
                                        ui.selectable_value(&mut rule.0, n.clone(), n.clone());
                                    }
                                });
                            // function
                            let funcs: Vec<&'static str> = crate::data::filter::FilterFunction::all()
                                .iter()
                                .map(|f| f.clone().label_ru())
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
                if ui.button(t("+ Добавить правило")).clicked() {
                    self.filter_rules
                        .push((String::new(), t("содержит").into(), String::new()));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(t("Применить")).clicked() {
                        do_apply = true;
                    }
                    if ui.button(t("Отмена")).clicked() {
                        self.close_dialog_now(&Dialog::Filter);
                    }
                });
            });
        if !open {
            self.close_dialog_now(&Dialog::Filter);
        }
        if do_apply {
            self.apply_filter_rules();
            self.close_dialog_now(&Dialog::Filter);
        }
    }

    // ---------- Report dialog (reportdialog.cpp) ----------

    pub(crate) fn dialog_report(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_render = false;
        egui::Window::new("Chart Report")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t("Отчёт:"));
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
                        ui.label(t("Поле:"));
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
                if ui.button(t("Построить диаграмму")).clicked() {
                    do_render = true;
                }
                ui.separator();
                // bar chart drawn with egui
                let bars = compute(&self.doc, self.report_kind, &self.report_field);
                if bars.is_empty() {
                    ui.label(t("Нет данных для этого отчёта."));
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
            self.close_dialog_now(&Dialog::Report);
        }
        if do_render {
            self.status = format!("Chart rendered: {}", self.report_kind.title());
        }
    }

    // ---------- Export dialog (exportdialog.cpp) ----------

    pub(crate) fn dialog_export(&mut self, ctx: &egui::Context) {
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
                ui.label(t("Формат экспорта:"));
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
                if ui.button(t("Выбрать файл…")).clicked() {
                    do_export = true;
                }
                if ui.button(t("Отмена")).clicked() {
                    self.close_dialog_now(&Dialog::Export);
                }
            });
        if !open {
            self.close_dialog_now(&Dialog::Export);
        }
        if do_export {
            self.export_current_format();
            self.close_dialog_now(&Dialog::Export);
        }
    }

    // ---------- Import dialog (importdialog.cpp) ----------

    pub(crate) fn dialog_import(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut picked: Option<std::path::PathBuf> = None;
        egui::Window::new("Import")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .show(ctx, |ui| {
                let formats = vec![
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
                ui.label(t("Формат импорта:"));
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
                    if ui.button(t("Выбрать каталог…")).clicked() {
                        if let Some(d) = rfd::FileDialog::new()
                            .set_title(t("Каталог импорта"))
                            .pick_folder()
                        {
                            picked = Some(d);
                        }
                    }
                } else if ui.button(t("Выбрать файл…")).clicked() {
                    picked = rfd::FileDialog::new()
                        .set_title(t("Файл импорта"))
                        .add_filter(filter_name.0, &filter_name.1)
                        .pick_file();
                }
                if ui.button(t("Отмена")).clicked() {
                    self.close_dialog_now(&Dialog::Import);
                }
            });
        if !open {
            self.close_dialog_now(&Dialog::Import);
        }
        if let Some(p) = picked {
            self.import_current_format(&p);
            self.close_dialog_now(&Dialog::Import);
        }
    }

    // ---------- Merge dialog (entrymerger) ----------

    pub(crate) fn dialog_merge(&mut self, ctx: &egui::Context) {
        let open = true;
        let mut do_merge = false;
        egui::Window::new("Merge Entries")
            .default_pos(self.dialog_pos())
            .show(ctx, |ui| {
                ui.label(tf("Объединить {} выбранных записей в первую?", &[&self.selected.len()]));
                ui.label(t("Пустые поля заполняются из остальных; многозначные поля объединяются; конфликтующие значения берутся из первой записи."));
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(t("Объединить")).clicked() {
                        do_merge = true;
                    }
                    if ui.button(t("Отмена")).clicked() {
                        self.close_dialog_now(&Dialog::Merge);
                    }
                });
            });
        if !open {
            self.close_dialog_now(&Dialog::Merge);
        }
        if do_merge {
            self.merge_selected();
            self.close_dialog_now(&Dialog::Merge);
        }
    }

    // ---------- Settings (configdialog.cpp) ----------

    pub(crate) fn dialog_settings(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_save = false;
        // live language choice (applied immediately, saved on Save)
        let mut lang = crate::i18n::lang().to_string();
        egui::Window::new(t("Настройки"))
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.heading(t("Язык интерфейса"));
                ui.horizontal(|ui| {
                    ui.label(t("Язык:"));
                    egui::ComboBox::from_id_salt("settings-lang")
                        .selected_text(if lang == "ru" {
                            t("Русский")
                        } else {
                            t("English")
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut lang,
                                "ru".to_string(),
                                t("Русский"),
                            );
                            ui.selectable_value(
                                &mut lang,
                                "en".to_string(),
                                t("English"),
                            );
                        });
                    // switching applies live — every label is drawn
                    // through t() again on the next frame
                    if crate::i18n::lang() != lang {
                        crate::i18n::set_lang(&lang);
                    }
                });
                ui.separator();
                ui.heading(t("Экспорт"));
                for (key, label) in [
                    ("quote_style", "Кавычки BibTeX"),
                    ("bibtex_expand_macros", "Раскрывать макросы BibTeX"),
                    ("bibtex_package_url", "Добавлять package URL (BibTeX)"),
                    ("bibtex_skip_empty", "Пропускать пустые поля (BibTeX)"),
                    ("html_grouped", "Группировать HTML-экспорт"),
                    ("text_grouped", "Группировать текстовый экспорт"),
                ] {
                    let mut v = crate::config::get(key);
                    let mut checked = v == "1" || v == "true";
                    if key == "quote_style" {
                        // a text value, not a checkbox
                        ui.horizontal(|ui| {
                            ui.label(t(label));
                            egui::ComboBox::from_id_salt(key)
                                .selected_text(v.clone())
                                .show_ui(ui, |ui| {
                                    for q in ["braces", "quotes"] {
                                        ui.selectable_value(&mut v, q.to_string(), q);
                                    }
                                });
                            if v != crate::config::get(key) {
                                crate::config::set(key, &v);
                            }
                        });
                    } else {
                        if ui.checkbox(&mut checked, t(label)).changed() {
                            v = if checked { "1".into() } else { "0".into() };
                            crate::config::set(key, &v);
                        }
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(t("Сохранить")).clicked() {
                        do_save = true;
                    }
                    if ui.button(t("Отмена")).clicked() {
                        self.close_dialog_now(&Dialog::Settings);
                    }
                });
            });
        if !open {
            self.close_dialog_now(&Dialog::Settings);
        }
        if do_save {
            crate::config::set("lang", &lang);
            self.status = t("Настройки сохранены.").into();
            self.close_dialog_now(&Dialog::Settings);
        }
    }
}
