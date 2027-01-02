// SPDX-License-Identifier: GPL-2.0-or-later
//! Extra dialogs — ports of filterdialog.cpp,
//! reportdialog.cpp, exportdialog.cpp, importdialog.cpp,
//! configdialog.cpp (settings) on egui.

use eframe::egui;

use crate::i18n::{t, tf};
use crate::app::{Dialog, TellicoApp};
use crate::charts::{compute, ReportType};
use crate::breeze::pal;

impl TellicoApp {
    // ---------- Filter dialog (filterdialog.cpp) ----------

    pub(crate) fn dialog_filter(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_apply = false;
        egui::Window::new(t("Фильтр"))
            .default_pos(self.dialog_pos_lt(260.0, 150.0))
                .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t("Совпадение:"));
                    ui.selectable_value(&mut self.filter_match_all, true, t("все правила"));
                    ui.selectable_value(&mut self.filter_match_all, false, t("любое правило"));
                });
                ui.separator();
                let field_names: Vec<String> = self.doc.cur().field_names();
                // W57-5: the combo shows the localized titles, the rule
                // keeps the field NAME
                let field_titles: std::collections::HashMap<String, String> = self
                    .doc
                    .cur()
                    .fields
                    .iter()
                    .map(|f| {
                        (
                            f.borrow().name.clone(),
                            crate::ui::field_title_ru_pub(&f.borrow().name, &f.borrow().title),
                        )
                    })
                    .collect();
                // W56-16: «−» удалял правило ПРЯМО внутри цикла по
                // прежней длине списка — при удалении не последнего
                // правила следующая итерация читала за концом списка и
                // приложение ПАДАЛО (несохранённые данные терялись).
                // Индекс запоминается, удаление — после цикла.
                let mut remove_rule: Option<usize> = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for i in 0..self.filter_rules.len() {
                        ui.horizontal(|ui| {
                            // field selector (empty = any field)
                            let rule = &mut self.filter_rules[i];
                            egui::ComboBox::from_id_salt(format!("ff{}", i))
                                .selected_text(if rule.0.is_empty() {
                                    t("(любое поле)").to_string()
                                } else {
                                    field_titles.get(&rule.0).cloned().unwrap_or_else(|| rule.0.clone())
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut rule.0, String::new(), t("(любое поле)"));
                                    for n in &field_names {
                                        let shown = field_titles.get(n).cloned().unwrap_or_else(|| n.clone());
                                        ui.selectable_value(&mut rule.0, n.clone(), shown);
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
                                remove_rule = Some(i);
                            }
                        });
                    }
                });
                if let Some(i) = remove_rule {
                    self.filter_rules.remove(i);
                }
                if ui.button(t("+ Добавить правило")).clicked() {
                    self.filter_rules
                        .push((String::new(), t("содержит").into(), String::new()));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(t("Применить")).clicked() {
                        do_apply = true;
                    }
                    // W56-17: applied rules could not be switched off —
                    // the dialog only ever built them
                    if ui
                        .add_enabled(self.active_filter.is_some(), egui::Button::new(t("Сбросить")))
                        .on_disabled_hover_text(t("Фильтр не применён."))
                        .clicked()
                    {
                        self.clear_filter_rules();
                        self.close_dialog_now(&Dialog::Filter);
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
        egui::Window::new(t("Отчёт-диаграмма"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("chart-report"))
            .default_pos(self.dialog_pos_lt(260.0, 150.0))
                .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t("Отчёт:"));
                    for kind in [
                        ReportType::GroupSummary,
                        ReportType::CollectionSize,
                        ReportType::YearDistribution,
                    ] {
                        ui.selectable_value(&mut self.report_kind, kind, t(kind.title()));
                    }
                });
                // group field for GroupSummary/CollectionSize
                if self.report_kind != ReportType::YearDistribution {
                    // the picker shows the field TITLE (the name
                    // given when the field was created), not the
                    // internal field name; the first field is
                    // preselected so the combo never starts empty
                    if self.report_field.is_empty() {
                        if let Some(f) = self.doc.cur().fields.first() {
                            self.report_field = f.borrow().name.clone();
                        }
                    }
                    let groupable: Vec<(String, String)> = self
                        .doc
                        .cur()
                        .fields
                        .iter()
                        .map(|f| {
                            let fb = f.borrow();
                            (
                                fb.name.clone(),
                                crate::ui::field_title_ru(&fb.name, &fb.title),
                            )
                        })
                        .collect();
                    ui.horizontal(|ui| {
                        ui.label(t("Поле:"));
                        let sel_title = groupable
                            .iter()
                            .find(|(n, _)| *n == self.report_field)
                            .map(|(_, title)| title.clone())
                            .unwrap_or_else(|| "—".into());
                        egui::ComboBox::from_id_salt("report-field")
                            .selected_text(sel_title)
                            .show_ui(ui, |ui| {
                                for (n, title) in groupable {
                                    ui.selectable_value(&mut self.report_field, n.clone(), title);
                                }
                            });
                    });
                }
                if ui.button(t("Построить диаграмму")).clicked() {
                    do_render = true;
                }
                ui.separator();
                // the chart renders AFTER «Построить диаграмму» is
                // pressed (
                // a real COLUMN chart like the original Tellico chart
                // report: axes, value gridlines, bars with labels
                if self.report_rendered {
                    let bars =
                        compute(&self.doc, self.report_kind, &self.report_field);
                    if bars.is_empty() {
                        ui.label(t("Нет данных для этого отчёта."));
                    } else {
                        let max: i64 =
                            bars.iter().map(|b| b.value).max().unwrap_or(1).max(1);
                        ui.heading(t(self.report_kind.title()));
                        let n = bars.len();
                        let plot_h = 180.0f32;
                        let plot_w = ui.available_width().min(480.0);
                        let (rect, _) = ui
                            .allocate_exact_size(egui::vec2(plot_w, plot_h), egui::Sense::hover());
                        let pad_l = 40.0f32;
                        let pad_b = 16.0f32;
                        let pad_t = 8.0f32;
                        let inner = egui::Rect::from_min_max(
                            egui::pos2(rect.left() + pad_l, rect.top() + pad_t),
                            egui::pos2(rect.right(), rect.bottom() - pad_b),
                        );
                        let bar_color = egui::Color32::from_rgb(61, 174, 233);
                        let axis = egui::Color32::from_gray(130);
                        // value gridlines (4 steps, like the Qt chart)
                        for step in 0..=4 {
                            let v = max as f32 * step as f32 / 4.0;
                            let y = inner.bottom()
                                - (v / max as f32) * inner.height();
                            ui.painter().line_segment(
                                [egui::pos2(inner.left(), y), egui::pos2(inner.right(), y)],
                                egui::Stroke::new(
                                    if step == 0 { 1.5 } else { 0.5 },
                                    axis,
                                ),
                            );
                            let galley = ui.painter().layout_no_wrap(
                                format!("{}", v as i64),
                                egui::FontId::proportional(9.0),
                                egui::Color32::from_gray(150),
                            );
                            ui.painter().galley(
                                egui::pos2(
                                    inner.left() - galley.size().x - 4.0,
                                    y - galley.size().y / 2.0,
                                ),
                                galley,
                                egui::Color32::from_gray(150),
                            );
                        }
                        // the columns
                        let col_w = inner.width() / n as f32;
                        for (i, bar) in bars.iter().enumerate() {
                            let h = bar.value as f32 / max as f32
                                * inner.height();
                            let x0 = inner.left() + i as f32 * col_w + col_w * 0.15;
                            let bw = col_w * 0.7;
                            let r = egui::Rect::from_min_max(
                                egui::pos2(x0, inner.bottom() - h),
                                egui::pos2(x0 + bw, inner.bottom()),
                            );
                            ui.painter().rect_filled(r, 2.0, bar_color);
                            // the count on top of the column
                            let galley = ui.painter().layout_no_wrap(
                                format!("{}", bar.value),
                                egui::FontId::proportional(9.5),
                                pal().text,
                            );
                            ui.painter().galley(
                                egui::pos2(
                                    x0 + bw / 2.0 - galley.size().x / 2.0,
                                    inner.bottom() - h - galley.size().y - 2.0,
                                ),
                                galley,
                                pal().text,
                            );
                            // the label below, wrapped by the column
                            // width (a long group name fits)
                            let galley = ui.painter().layout(
                                bar.label.clone(),
                                egui::FontId::proportional(9.0),
                                egui::Color32::from_gray(170),
                                bw.max(28.0),
                            );
                            ui.painter().galley(
                                egui::pos2(x0 + bw / 2.0 - galley.size().x / 2.0, inner.bottom() + 2.0),
                                galley,
                                egui::Color32::from_gray(170),
                            );
                        }
                        let total: i64 = bars.iter().map(|b| b.value).sum();
                        ui.label(
                            egui::RichText::new(
                                tf("Всего записей: {}", &[&total]),
                            )
                            .italics(),
                        );
                    }
                } else {
                    ui.label(
                        egui::RichText::new(t(
                            "Нажмите «Построить диаграмму», чтобы построить отчёт.",
                        ))
                        .italics()
                        .color(egui::Color32::from_gray(150)),
                    );
                }
                ui.separator();
                // save the BUILT chart as an image — the format is
                // picked right here (
                ui.horizontal(|ui| {
                    ui.label(t("Формат:"));
                    egui::ComboBox::from_id_salt("chart-img-format")
                        .selected_text(&self.report_img_format)
                        .show_ui(ui, |ui| {
                            for f in ["PNG", "JPEG", "BMP"] {
                                ui.selectable_value(
                                    &mut self.report_img_format,
                                    f.to_string(),
                                    f,
                                );
                            }
                        });
                    if self.report_rendered
                        && ui.button(t("Сохранить диаграмму…")).clicked()
                    {
                        self.request_file_dialog(
                            crate::filedlg::FileDialogRequest::SaveChart {
                                format: self.report_img_format.clone(),
                            },
                        );
                    }
                });
            });
        if !open {
            self.close_dialog_now(&Dialog::Report);
            self.report_rendered = false;
        }
        if do_render {
            self.report_rendered = true;
            self.status = t("Диаграмма построена.");
        }
    }

    // ---------- Export dialog (exportdialog.cpp) ----------

    pub(crate) fn dialog_export(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_export = false;
        egui::Window::new(t("Экспорт"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("export-dialog"))
            .default_pos(self.dialog_pos_lt(200.0, 100.0))
                .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .show(ctx, |ui| {
                let mut formats = vec!["CSV", "HTML", "Text", "XML"];
                if self.doc.cur().coll_type == crate::data::collection::CollectionType::Bibtex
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
                ui.label(crate::i18n::tf(
                    "Будет экспортировано записей: {}",
                    &[&self.doc.entry_count()],
                ));
                ui.separator();
                // «Выбрать файл…» and «Отмена» share ONE row
                ui.horizontal(|ui| {
                    if ui.button(t("Выбрать файл…")).clicked() {
                        do_export = true;
                    }
                    if ui.button(t("Отмена")).clicked() {
                        self.close_dialog_now(&Dialog::Export);
                    }
                });
            });
        if !open {
            self.close_dialog_now(&Dialog::Export);
        }
        if do_export {
            // the native dialog runs on a background thread; the
            // export happens in apply_file_pick when it finishes
            self.request_file_dialog(crate::filedlg::FileDialogRequest::ExportCollection {
                format: self.export_format.clone(),
            });
        }
    }

    // ---------- Import dialog (importdialog.cpp) ----------

    pub(crate) fn dialog_import(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut request_pick: Option<crate::filedlg::FileDialogRequest> = None;
        egui::Window::new(t("Импорт"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("import-dialog"))
            .default_pos(self.dialog_pos_lt(200.0, 100.0))
                .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .show(ctx, |ui| {
                // only Tellico and CSV stay in the import formats (the
                // other importers remain in the library — the file
                // dialog is not offered for them any more)
                let formats = vec!["Tellico", "CSV"];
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
                // «Выбрать файл…» and «Отмена» share ONE row
                ui.horizontal(|ui| {
                    if ui.button(t("Выбрать файл…")).clicked() {
                        request_pick = Some(crate::filedlg::FileDialogRequest::ImportFile {
                            format: self.import_format.clone(),
                        });
                    }
                    if ui.button(t("Отмена")).clicked() {
                        self.close_dialog_now(&Dialog::Import);
                    }
                });
            });
        if !open {
            self.close_dialog_now(&Dialog::Import);
        }
        if let Some(req) = request_pick {
            // the native dialog runs on a background thread; the
            // import happens in apply_file_pick when it finishes
            self.request_file_dialog(req);
        }
    }

    // ---------- Merge dialog (entrymerger) ----------

    pub(crate) fn dialog_merge(&mut self, ctx: &egui::Context) {
        let mut do_merge = false;
        let mut open = true;
        // W57-5: a localised title and a working close button (the
        // window had neither)
        egui::Window::new(t("Объединение записей"))
            .id(egui::Id::unique("merge-dialog"))
            .default_pos(self.dialog_pos_lt(200.0, 80.0))
                .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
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
        if !open {
            // W57-5: the [x] button closes the window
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

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("settings-dialog"))
            .default_pos(self.dialog_pos_lt(230.0, 150.0))
                .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.heading(t("Язык интерфейса"));
                ui.horizontal(|ui| {
                    ui.label(t("Язык:"));
                    egui::ComboBox::from_id_salt("settings-lang")
                        .selected_text(if lang == "ru" {
                            "Русский".to_string()
                        } else {
                            "English".to_string()
                        })
                        .show_ui(ui, |ui| {
                            // названия ЯЗЫКОВ всегда на самом языке
                            // (endonym): «Русский» и в русском, и в
                            // английском интерфейсе (не «Russian»)
                            ui.selectable_value(
                                &mut lang,
                                "ru".to_string(),
                                "Русский",
                            );
                            ui.selectable_value(
                                &mut lang,
                                "en".to_string(),
                                "English",
                            );
                        });
                    // switching applies live — every label is drawn
                    // through t() again on the next frame
                    if crate::i18n::lang() != lang {
                        crate::i18n::set_lang(&lang);
                    }
                });
                ui.separator();

                // Light, applied live and saved into the config
                ui.heading(t("Тема оформления"));
                ui.horizontal(|ui| {
                    ui.label(t("Тема:"));
                    let light = crate::breeze::is_light();
                    let mut pick = light;
                    egui::ComboBox::from_id_salt("settings-theme")
                        .selected_text(if light {
                            t("Breeze Light")
                        } else {
                            t("Breeze Dark")
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut pick, false, t("Breeze Dark"));
                            ui.selectable_value(&mut pick, true, t("Breeze Light"));
                        });
                    if pick != light {
                        // live switch, like the language
                        crate::breeze::set_light_mode(pick);
                        crate::config::set("theme", if pick { "light" } else { "dark" });
                        crate::breeze::apply(ctx);
                        // the icons must be re-rendered for the theme
                        self.icon_cache.clear();
                    }
                });
                ui.separator();
                // the three text sizes (textsize.rs): buttons, the
                // panels/windows, and the entry fields — live sliders,
                // saved into the config on Сохранить
                ui.heading(t("Размер текста"));
                // no sliders: a numeric drag field per size — drag the
                // number left/right (or click and type) to change it
                let mut btn = crate::textsize::button();
                let mut pnl = crate::textsize::panel();
                let mut fld = crate::textsize::field();
                let speed = 0.05;
                egui::Grid::new("text-sizes")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(t("Кнопки:"))
                            .on_hover_text(t("Размер текста кнопок — тяните число влево/вправо"));
                        ui.add(
                            egui::DragValue::new(&mut btn)
                                .speed(speed)
                                .range(9.0..=24.0)
                                .suffix(" pt"),
                        );
                        ui.end_row();
                        ui.label(t("Панели и окна:"))
                            .on_hover_text(t("Размер текста панелей и окон — тяните число влево/вправо"));
                        ui.add(
                            egui::DragValue::new(&mut pnl)
                                .speed(speed)
                                .range(9.0..=24.0)
                                .suffix(" pt"),
                        );
                        ui.end_row();
                        ui.label(t("Поля записей:"))
                            .on_hover_text(t("Размер текста полей записи — тяните число влево/вправо"));
                        ui.add(
                            egui::DragValue::new(&mut fld)
                                .speed(speed)
                                .range(9.0..=24.0)
                                .suffix(" pt"),
                        );
                        ui.end_row();
                    });
                if (btn, pnl, fld)
                    != (crate::textsize::button(), crate::textsize::panel(), crate::textsize::field())
                {
                    crate::textsize::set_all(btn, pnl, fld);
                    crate::breeze::apply(ctx);
                }
                ui.separator();
                ui.heading(t("Экспорт"));
                // the four BibTeX options (кавычки/макросы/package
                // URL/пустые поля) are removed on user request — only
                // the export grouping switches remain here
                for (key, label) in [
                    ("html_grouped", "Группировать HTML-экспорт"),
                    ("text_grouped", "Группировать текстовый экспорт"),
                ] {
                    let mut checked = crate::config::get(key) == "1"
                        || crate::config::get(key) == "true";
                    if ui.checkbox(&mut checked, t(label)).changed() {
                        let v = if checked { "1".to_string() } else { "0".to_string() };
                        crate::config::set(key, &v);
                    }
                }
                ui.separator();
                // the settings file lives in ~/.config/tellico-plus —
                // shown with a hint; when it exists, it can be DELETED
                // (every setting returns to its default)
                ui.label(
                    egui::RichText::new(tf(
                        "Файл настроек: {}",
                        &[&crate::config::config_file_path().display().to_string()],
                    ))
                    .small()
                    .color(pal().text_dim),
                );
                if crate::config::config_file_exists() {
                    if ui.button(t("Удалить настройки")).clicked() {
                        crate::config::delete_config();
                        // the runtime sizes/language follow the resets
                        crate::textsize::set_all(15.0, 15.0, 15.0);
                        crate::textsize::save_to_config();
                        // W56-36: the language and the theme are reset in
                        // the RUNNING program too (the status promised
                        // «defaults» while the UI stayed in the chosen
                        // language/theme, and a following «Сохранить» wrote
                        // the non-default language back into the config)
                        crate::i18n::set_lang("ru");
                        crate::breeze::set_light_mode(false);
                        crate::breeze::apply(ui.ctx());
                        self.settings_backup = Some(crate::app::settings_snapshot());
                        self.status = t("Настройки удалены и восстановлены по умолчанию.").into();
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(t("Сохранить")).clicked() {
                        do_save = true;
                    }
                    if ui.button(t("Отмена")).clicked() {
                        // W53-5: отмена — вернуть снапшот настроек,
                        // сделанный при открытии окна (правки писались
                        // в config живьём; без отката они «сохранялись»)
                        if let Some(snap) = self.settings_backup.take() {
                            snap.restore(ctx);
                            self.icon_cache.clear();
                        }
                        self.close_dialog_now(&Dialog::Settings);
                    }
                });
            });
        if !open {
            // закрытие окна [x] — тоже ОТКАТ (как «Отмена»):
            // сохраняются настройки ТОЛЬКО кнопкой «Сохранить»
            if let Some(snap) = self.settings_backup.take() {
                snap.restore(ctx);
                self.icon_cache.clear();
            }
            self.close_dialog_now(&Dialog::Settings);
        }
        if do_save {
            crate::config::set("lang", &lang);
            crate::textsize::save_to_config();
            // коммит: снапшот открытия больше не нужен
            self.settings_backup = None;
            self.status = t("Настройки сохранены.").into();
            self.close_dialog_now(&Dialog::Settings);
        }
    }
}
