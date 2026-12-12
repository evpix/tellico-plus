// SPDX-License-Identifier: GPL-2.0-or-later
//! Main window UI — port of src/mainwindow + detailedlistview +
//! groupview + entryview on egui, matching the KDE Tellico look:
//! menu bar, icon toolbar, left "Group" panel, split view, welcome
//! pane and a two-sided status bar.

pub mod dialogs;

use eframe::egui;

use crate::app::{Dialog, TellicoApp};
use crate::breeze::{ACCENT, BG_FIELD, BG_PANEL, BG_WINDOW, SELECTION, TEXT, TEXT_DIM};
use crate::data::collection::CollectionType;
use crate::data::field::FieldType;

impl TellicoApp {
    /// A button with a 16px icon and a text label (toolbar/dialog style).
    fn icon_button(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
        enabled: bool,
    ) -> bool {
        let img = self.icon_cache.texture_sized(ui.ctx(), icon, 16.0);
        let txt = egui::RichText::new(label).color(if enabled { TEXT } else { TEXT_DIM });
        let btn = match &img {
            Some((tex, size)) => ui.add_enabled(
                enabled,
                egui::Button::image_and_text(
                    egui::Image::new(egui::load::SizedTexture::new(tex.id(), *size)),
                    txt,
                ),
            ),
            None => ui.add_enabled(enabled, egui::Button::new(txt)),
        };
        enabled && btn.clicked()
    }

    /// Position for the next dialog window: cascade so several open
    /// dialogs are visible side by side ("новые окна отображаются
    /// вместе с другими, не скрывая их") — each window steps right and
    /// down from the previous one. A monotonically increasing slot
    /// counter hands out positions in the order dialogs are created;
    /// it wraps after 7 so long sessions drift back to the origin.
    pub fn dialog_pos(&mut self) -> egui::Pos2 {
        self.dialog_slot = (self.dialog_slot + 1) % 7;
        let k = self.dialog_slot as f32;
        egui::Pos2::new(30.0 + 110.0 * k, 70.0 + 70.0 * k)
    }

    /// Draw the whole main window (Breeze Dark, like screenshot 1).
    /// egui 0.38: App::ui receives the root Ui, and panels
    /// (egui::Panel) are laid out onto it.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // menu bar
        egui::Panel::top("menu").show(ui, |ui| {
            self.draw_menu(ui);
        });
        // toolbar under the menu, like the KDE KToolBar
        egui::Panel::top("toolbar").show(ui, |ui| {
            self.draw_toolbar(ui);
        });
        // status bar: "Готово." left, entry count right
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&self.status).color(TEXT_DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("Всего записей: {}", self.doc.entry_count()))
                            .color(TEXT),
                    );
                });
            });
        });
        // left "Группа" panel
        egui::Panel::left("groups")
            .resizable(true)
            .default_size(200.0)
            .min_size(140.0)
            .show(ui, |ui| {
                self.draw_groups(ui);
            });
        // right details panel (hidden for an empty collection, like
        // the KDE welcome screenshot)
        if !self.doc.collection.entries.is_empty() {
            egui::Panel::right("details")
                .resizable(true)
                .default_size(260.0)
                .min_size(180.0)
                .show(ui, |ui| {
                    self.draw_details(ui);
                });
        }
        egui::CentralPanel::default().show(ui, |ui| {
            self.draw_entries(ui);
        });
        // modal dialogs: the additional ones (dialog_extra) are drawn
        // first (they get the lower cascade slots), then the primary —
        // several windows open at once, all visible side by side
        self.draw_dialogs(&ctx);
        self.draw_extra_dialogs(&ctx);
        // (the dialogs set self.dialog = None when closing; an extra
        // that closed drops out of the list here)
        let mut extras = std::mem::take(&mut self.dialog_extra);
        self.dialog_extra = extras
            .iter()
            .filter(|d| **d != crate::app::Dialog::None)
            .cloned()
            .collect::<Vec<_>>();
        for d in &extras {
            if *d != crate::app::Dialog::None {
                self.render_dialog(&ctx, d.clone());
            }
        }
        // the link "add link" entry picker (LinkFieldWidget)
        self.dialog_link_picker(&ctx);
    }

    /// Entry picker for adding an entry link (like the C++
    /// QInputDialog::getItem in LinkFieldWidget::slotAddLink).
    fn dialog_link_picker(&mut self, ctx: &egui::Context) {
        if !self.link_pick_open {
            return;
        }
        let mut close = false;
        let mut pick: Option<i64> = None;
        egui::Window::new("Добавить связь")
            .fixed_size(egui::vec2(360.0, 380.0))
            .open(&mut self.link_pick_open)
            .show(ctx, |ui| {
                ui.label("🔗 Выберите запись для связи:");
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for e in &self.doc.collection.entries {
                        let id = e.borrow().id;
                        let title = e.borrow().field("title");
                        // no self-links (C++ skips the current entry)
                        if Some(id) == self.current_entry || id == self.edit_id {
                            continue;
                        }
                        if ui
                            .selectable_label(
                                false,
                                format!("#{} — {}", id, title),
                            )
                            .clicked()
                        {
                            pick = Some(id);
                            close = true;
                        }
                    }
                });
                ui.separator();
                if ui.button("Отмена").clicked() {
                    close = true;
                }
            });
        if close {
            self.link_pick_open = false;
        }
        if let Some(id) = pick {
            // append the link to every open Link field buffer (the
            // dialog stays open; LinkSync symmetry happens on save)
            for (_, v) in self.edit_buf.iter_mut() {
                // only the buffer that is a link field gets it — done by
                // the caller below via link_field_add_id
            }
            self.link_field_add_id = Some(id);
            self.link_pick_open = false;
        }
    }

    /// Menu bar: Файл, Правка, Вид, Коллекция, Настройка, Справка
    /// (the screenshots show the KDE Russian menu order).
    fn draw_menu(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.menu_button("Файл", |ui| self.menu_file(ui));
            ui.menu_button("Правка", |ui| self.menu_edit(ui));
            ui.menu_button("Вид", |ui| self.menu_view(ui));
            ui.menu_button("Коллекция", |ui| self.menu_collection(ui));
            ui.menu_button("Настройка", |ui| self.menu_settings(ui));
            ui.menu_button("Справка", |ui| self.menu_help(ui));
        });
    }

    fn menu_file(&mut self, ui: &mut egui::Ui) {
        if ui.button("Новая коллекция…").clicked() {
            self.dialog = Dialog::NewCollection;
            ui.close();
        }
        if ui.button("Открыть…").clicked() {
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("Tellico files", &["tc", "xml"])
                .pick_file()
            {
                self.open_file(&p);
            }
            ui.close();
        }
        ui.menu_button("Открыть недавние", |ui| {
            for p in self.recent_files.clone() {
                if ui.button(p.display().to_string()).clicked() {
                    self.open_file(&p);
                    ui.close();
                }
            }
        });
        ui.separator();
        if ui.button("Сохранить").clicked() {
            self.save_file(false);
            ui.close();
        }
        if ui.button("Сохранить как…").clicked() {
            self.save_file(true);
            ui.close();
        }
        ui.separator();
        if ui.button("Импорт…").clicked() {
            self.dialog = Dialog::Import;
            ui.close();
        }
        if ui.button("Экспорт…").clicked() {
            if self.doc.entry_count() == 0 {
                self.status = "Нечего экспортировать — коллекция пуста.".into();
            } else {
                self.dialog = Dialog::Export;
            }
            ui.close();
        }
        ui.separator();
        if ui.button("Печать…").clicked() {
            self.dialog = Dialog::Print;
            ui.close();
        }
        ui.separator();
        if ui.button("Выход").clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn menu_edit(&mut self, ui: &mut egui::Ui) {
        if ui.button("Отменить").clicked() {
            self.undo();
            ui.close();
        }
        if ui.button("Повторить").clicked() {
            self.redo();
            ui.close();
        }
        ui.separator();
        if ui.button("Выделить всё").clicked() {
            self.selected = self.visible_entries().iter().map(|e| e.borrow().id).collect();
            ui.close();
        }
        if ui.button("Снять выделение").clicked() {
            self.selected.clear();
            ui.close();
        }
        ui.separator();
        if ui.button("Удалить выделенные…").clicked() {
            if !self.selected.is_empty() {
                self.dialog = Dialog::ConfirmDelete;
            }
            ui.close();
        }
        if ui.button("Объединить выделенные…").clicked() {
            if self.selected.len() >= 2 {
                self.dialog = Dialog::Merge;
            } else {
                self.status = "Выберите хотя бы две записи для объединения.".into();
            }
            ui.close();
        }
        if ui.button("Цитировать выделенные (\\cite)").clicked() {
            if !self.selected.is_empty() {
                self.cite_selected();
            } else {
                self.status = "Выберите записи для цитирования.".into();
            }
            ui.close();
        }
    }

    fn menu_view(&mut self, ui: &mut egui::Ui) {
        if ui
            .selectable_label(!self.view_icons, "Обычный вид (таблица)")
            .clicked()
        {
            self.view_icons = false;
            ui.close();
        }
        if ui.selectable_label(self.view_icons, "Вид значками (обложки)").clicked() {
            self.view_icons = true;
            ui.close();
        }
        ui.separator();
        if ui.button("Предпросмотр печати (PDF)…").clicked() {
            self.dialog = Dialog::Print;
            ui.close();
        }
    }

    fn menu_collection(&mut self, ui: &mut egui::Ui) {
        if ui.button("Новая запись…").clicked() {
            self.begin_edit(0);
            ui.close();
        }
        if ui.button("Изменить запись…").clicked() {
            if let Some(id) = self.current_entry {
                self.begin_edit(id);
            }
            ui.close();
        }
        ui.separator();
        if ui.button("Поиск в Интернете…").clicked() {
            self.fetch_results.clear();
            self.fetch_selected.clear();
            self.fetch_error.clear();
            self.dialog = Dialog::Fetch;
            ui.close();
        }
        if ui.button("Фильтр…").clicked() {
            if self.filter_rules.is_empty() {
                self.filter_rules
                    .push((String::new(), "contains".into(), String::new()));
            }
            self.dialog = Dialog::Filter;
            ui.close();
        }
        if ui.button("Отчёт-диаграмма…").clicked() {
            if self.report_field.is_empty() {
                self.report_field = self
                    .doc
                    .collection
                    .fields
                    .iter()
                    .find(|f| f.borrow().allows_grouped())
                    .map(|f| f.borrow().name.clone())
                    .unwrap_or_default();
            }
            self.dialog = Dialog::Report;
            ui.close();
        }
        ui.separator();
        if ui.button("Поля…").clicked() {
            self.field_editor = self
                .doc
                .collection
                .fields
                .iter()
                .map(|f| {
                    let fb = f.borrow();
                    (
                        fb.name.clone(),
                        fb.title.clone(),
                        fb.category.clone(),
                        fb.field_type.to_int(),
                        fb.flags,
                        fb.allowed.join(";"),
                    )
                })
                .collect();
            self.dialog = Dialog::Fields;
            ui.close();
        }
        ui.separator();
        if ui.button("Выдать текущую запись…").clicked() {
            if let Some(id) = self.current_entry {
                self.dialog = Dialog::LendEntry(id);
            }
            ui.close();
        }
        if ui.button("Вернуть текущую запись").clicked() {
            if let Some(id) = self.current_entry {
                self.return_entry(id);
            }
            ui.close();
        }
        if ui.button("Должники…").clicked() {
            self.dialog = Dialog::Borrowers;
            ui.close();
        }
    }

    fn menu_settings(&mut self, ui: &mut egui::Ui) {
        if ui.button("Настроить Tellico…").clicked() {
            self.settings_buf.clear();
            self.dialog = Dialog::Settings;
            ui.close();
        }
    }

    fn menu_help(&mut self, ui: &mut egui::Ui) {
        if ui.button("Справка…").clicked() {
            self.dialog = Dialog::About;
            ui.close();
        }
        if ui.button("О программе Tellico").clicked() {
            self.dialog = Dialog::About;
            ui.close();
        }
    }

    /// Toolbar matching screenshot 1: icon+text actions left, the
    /// "Группировать" combo, then the filter box and the Фильтр button.
    fn draw_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(3.0);
        // deferred actions, applied after all borrows end
        let mut act_new_coll = false;
        let mut act_open = false;
        let mut act_save = false;
        let mut act_print = false;
        let mut act_add_entry = false;
        let mut act_fields = false;
        let mut act_report = false;
        let mut act_filter_dialog = false;
        ui.add_space(1.0);
        ui.horizontal(|ui| {
            // Новая коллекция
            if self.tool_clicked(ui, "tb-new-collection", "Новая коллекция") {
                act_new_coll = true;
            }
            // Открыть
            if self.tool_clicked(ui, "tb-open", "Открыть") {
                act_open = true;
            }
            // Сохранить (enabled when dirty)
            let dirty = self.doc.dirty;
            if self.tool_clicked_enabled(ui, "tb-save", "Сохранить", dirty) {
                act_save = true;
            }
            // Печать
            if self.tool_clicked(ui, "tb-print", "Печать") {
                act_print = true;
            }
            ui.separator();
            // Добавить запись
            if self.tool_clicked(ui, "tb-add-entry", "Добавить запись") {
                act_add_entry = true;
            }
            // Поля
            if self.tool_clicked(ui, "tb-fields", "Поля") {
                act_fields = true;
            }
            // Отчёты
            if self.tool_clicked(ui, "tb-reports", "Отчёты") {
                act_report = true;
            }
            ui.separator();
            // "Группировать" combo (group-by selector in the toolbar)
            let groupable_any = self
                .doc
                .collection
                .fields
                .iter()
                .any(|f| f.borrow().allows_grouped());
            if groupable_any {
                let cur_title = self
                    .doc
                    .collection
                    .field_by_name(&self.group_field)
                    .map(|f| f.borrow().title.clone())
                    .unwrap_or_else(|| "Группировать".into());
                egui::ComboBox::from_id_salt("tb-group")
                    .selected_text(cur_title)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for f in &self.doc.collection.fields {
                            if f.borrow().allows_grouped() {
                                let title = f.borrow().title.clone();
                                let name = f.borrow().name.clone();
                                ui.selectable_value(
                                    &mut self.group_field,
                                    name,
                                    &format!("  {}  ", title),
                                );
                            }
                        }
                    });
            }
            ui.separator();
            // Фильтр box + button (accent when a filter is active);
            // shrink when the toolbar is crowded (egui right panel edge)
            let mut q = self.filter_text.clone();
            let avail = ui.available_width();
            let w = (avail - 120.0).clamp(90.0, 190.0);
            ui.add(
                egui::TextEdit::singleline(&mut q)
                    .hint_text("Фильтр...")
                    .desired_width(w),
            );
            let filtered = !self.filter_text.is_empty() || self.active_filter.is_some();
            let ftex = if filtered { ACCENT } else { TEXT_DIM };
            if ui.button(egui::RichText::new("Фильтр").color(ftex)).clicked() {
                act_filter_dialog = true;
            }
        });
        ui.add_space(3.0);
        // apply deferred actions (borrow checker safe)
        if act_new_coll {
            self.dialog = Dialog::NewCollection;
        }
        if act_open {
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("Tellico files", &["tc", "xml"])
                .pick_file()
            {
                self.open_file(&p);
            }
        }
        if act_save {
            self.save_file(false);
        }
        if act_print {
            self.dialog = Dialog::Print;
        }
        if act_add_entry {
            self.begin_edit(0);
        }
        if act_fields {
            self.field_editor = self
                .doc
                .collection
                .fields
                .iter()
                .map(|f| {
                    let fb = f.borrow();
                    (
                        fb.name.clone(),
                        fb.title.clone(),
                        fb.category.clone(),
                        fb.field_type.to_int(),
                        fb.flags,
                        fb.allowed.join(";"),
                    )
                })
                .collect();
            self.dialog = Dialog::Fields;
        }
        if act_report {
            if self.report_field.is_empty() {
                self.report_field = self
                    .doc
                    .collection
                    .fields
                    .iter()
                    .find(|f| f.borrow().allows_grouped())
                    .map(|f| f.borrow().name.clone())
                    .unwrap_or_default();
            }
            self.dialog = Dialog::Report;
        }
        if act_filter_dialog {
            if self.filter_rules.is_empty() {
                self.filter_rules
                    .push((String::new(), "contains".into(), String::new()));
            }
            self.dialog = Dialog::Filter;
        }
    }

    /// A toolbar button with a 16px icon + text label; true when clicked.
    fn tool_clicked(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
    ) -> bool {
        self.tool_clicked_enabled(ui, icon, label, true)
    }

    fn tool_clicked_enabled(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
        enabled: bool,
    ) -> bool {
        let img = self.icon_cache.texture_sized(ui.ctx(), icon, 16.0);
        let txt = egui::RichText::new(label).color(if enabled { TEXT } else { TEXT_DIM });
        let btn = match &img {
            Some((tex, size)) => ui.add(egui::Button::image_and_text(
                egui::Image::new(egui::load::SizedTexture::new(tex.id(), *size)),
                txt,
            )),
            None => ui.add(egui::Button::new(txt)),
        };
        enabled && btn.clicked()
    }

    /// A toolbar button with a 16px icon + text label (KDE style).
    fn tool_button(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
        action: impl FnOnce(&mut TellicoApp),
    ) {
        self.tool_button_enabled(ui, icon, label, true, action);
    }

    fn tool_button_enabled(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
        enabled: bool,
        action: impl FnOnce(&mut TellicoApp),
    ) {
        let img = self.icon_cache.texture_sized(ui.ctx(), icon, 16.0);
        let txt = egui::RichText::new(label).color(if enabled { TEXT } else { TEXT_DIM });
        let btn = match &img {
            Some((tex, size)) => ui.add(
                egui::Button::image_and_text(
                    egui::Image::new(egui::load::SizedTexture::new(tex.id(), *size)),
                    txt.clone(),
                ),
            ),
            None => ui.add(egui::Button::new(txt)),
        };
        if enabled && btn.clicked() {
            action(self);
        }
    }

    /// Left "Группа" panel: the group selector as a header combo and
    /// the tree of groups with entry counts, like groupview.cpp.
    fn draw_groups(&mut self, ui: &mut egui::Ui) {
        let frame = egui::Frame::default().fill(BG_PANEL).inner_margin(egui::Margin::same(6));
        frame.show(ui, |ui| {
            // panel caption like the KDE group view ("Группа" header)
            ui.label(egui::RichText::new("Группа").strong());
            ui.separator();
            // header combo like the KDE group view header
            let groupable: Vec<String> = self
                .doc
                .collection
                .fields
                .iter()
                .filter(|f| f.borrow().allows_grouped())
                .map(|f| f.borrow().title.clone())
                .collect();
            egui::ComboBox::from_id_salt("groupfield-header")
                .selected_text(if self.group_field.is_empty() {
                    "Группа".to_string()
                } else {
                    self.doc
                        .collection
                        .field_by_name(&self.group_field)
                        .map(|f| f.borrow().title.clone())
                        .unwrap_or_else(|| "Группа".into())
                })
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for f in &self.doc.collection.fields {
                        if f.borrow().allows_grouped() {
                            let title = f.borrow().title.clone();
                            let name = f.borrow().name.clone();
                            ui.selectable_value(
                                &mut self.group_field,
                                name,
                                &format!("  {}  ", title),
                            );
                        }
                    }
                });
            ui.separator();
            let _ = groupable;

            // "Все записи" + groups with counts
            let total = self.doc.entry_count();
            let header = format!("Все записи ({})", total);
            if self.group_field.is_empty() {
                if ui
                    .selectable_label(false, &header)
                    .on_hover_text("Все записи коллекции")
                    .clicked()
                {
                    self.selected.clear();
                }
                return;
            }
            if ui.selectable_label(false, &header).clicked() {
                self.selected.clear();
            }
            let groups = self.doc.collection.group_by_field(&self.group_field);
            for (gname, entries) in groups {
                let header = format!("{} ({})", gname, entries.len());
                ui.collapsing(egui::RichText::new(header).color(TEXT), |ui| {
                    for e in &entries {
                        let title = e.borrow().field("title");
                        if ui.selectable_label(false, title).clicked() {
                            self.current_entry = Some(e.borrow().id);
                        }
                    }
                });
            }
        });
    }

    /// The central area: view-mode toggle in the corner + the entries
    /// table ("Название" + extra columns), or the welcome pane when
    /// the collection is empty (screenshot 1).
    fn draw_entries(&mut self, ui: &mut egui::Ui) {
        // corner view-mode toggles (list / icons) always visible, like
        // the KDE detailedlistview corner buttons (screenshot 1)
        ui.horizontal(|ui| {
            let list_on = !self.view_icons;
            let icons_on = self.view_icons;
            let list = ui.selectable_label(list_on, "☰");
            if list.clicked() {
                self.view_icons = false;
            }
            let ic = ui.selectable_label(icons_on, "▦");
            if ic.clicked() {
                self.view_icons = true;
            }
            ui.separator();
            ui.label(
                egui::RichText::new(format!(
                    "{} — {}",
                    self.doc.collection.coll_type.title(),
                    self.doc.collection.title.as_str()
                ))
                .color(TEXT_DIM)
                .small(),
            );
        });
        ui.separator();
        if self.doc.collection.entries.is_empty() {
            self.draw_welcome(ui);
            return;
        }
        if self.view_icons {
            self.draw_icon_view(ui);
            return;
        }
        // table: title + up to 3 extra columns
        let names: Vec<String> = self.doc.collection.field_names();
        let extra: Vec<String> = names
            .iter()
            .filter(|n| **n != "title" && n != &"cdate" && n != &"mdate" && n != &"loaned")
            .cloned()
            .take(3)
            .collect();

        let list = self.sorted_visible();
        let row_h = ui.text_style_height(&egui::TextStyle::Body);
        egui::ScrollArea::vertical().show_rows(ui, row_h, list.len(), |ui, range| {
            egui::Grid::new("entries")
                .striped(true)
                .num_columns(extra.len() + 1)
                .show(ui, |ui| {
                    // header: "Название" first (screenshot 1)
                    if ui
                        .selectable_label(false, egui::RichText::new("Название").strong())
                        .clicked()
                    {
                        self.sort_col = "title".into();
                        self.sort_asc = if self.sort_col == "title" {
                            !self.sort_asc
                        } else {
                            true
                        };
                    }
                    for c in &extra {
                        let ftitle = self
                            .doc
                            .collection
                            .field_by_name(c)
                            .map(|f| field_title_ru(c, &f.borrow().title))
                            .unwrap_or_else(|| c.clone());
                        if ui.selectable_label(false, egui::RichText::new(ftitle).strong()).clicked()
                        {
                            self.sort_col = c.clone();
                            self.sort_asc = !self.sort_asc;
                        }
                    }
                    ui.end_row();
                    for e in &list[range] {
                        let id = e.borrow().id;
                        let selected = self.selected.contains(&id);
                        let title = e.borrow().field("title");
                        if ui.selectable_label(selected, title).clicked() {
                            self.current_entry = Some(id);
                            if selected {
                                self.selected.remove(&id);
                            } else {
                                self.selected.insert(id);
                            }
                        }
                        for c in &extra {
                            // rating columns draw as star icons
                            // (ratingfieldwidget.cpp)
                            let is_rating = self
                                .doc
                                .collection
                                .field_by_name(c)
                                .map(|f| f.borrow().field_type == FieldType::Rating)
                                .unwrap_or(false);
                            if is_rating {
                                let v = e.borrow().field(c);
                                let stars: i64 = v.trim().parse().unwrap_or(0);
                                if stars > 0 {
                                    if let Some((tex, size)) = self.icon_cache.texture_sized(
                                        ui.ctx(),
                                        &crate::icons::rating_icon(stars),
                                        12.0,
                                    ) {
                                        ui.image((tex.id(), size));
                                    } else {
                                        ui.label(v.clone());
                                    }
                                } else {
                                    ui.label("-");
                                }
                            } else {
                                ui.label(e.borrow().field(c));
                            }
                        }
                        ui.end_row();
                    }
                });
        });
        // keyboard: delete
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) && !self.selected.is_empty() {
            self.dialog = Dialog::ConfirmDelete;
        }
    }

    /// The welcome pane shown for an empty collection (screenshot 1):
    /// logo + title + subtitle + a boxed welcome text.
    fn draw_welcome(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                // logo + big title
                ui.horizontal(|ui| {
                    if let Some(logo) = self.logo() {
                        let size = logo.size_vec2();
                        let scale = (56.0 / size.x).min(1.0);
                        ui.image(egui::load::SizedTexture::new(logo.id(), size * scale));
                        ui.add_space(12.0);
                    }
                    ui.heading(egui::RichText::new("Tellico").size(28.0).strong());
                });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Приложение для управления коллекциями, свободное и простое")
                        .italics()
                        .color(TEXT_DIM),
                );
                ui.add_space(16.0);
                // boxed welcome card with the accent border
                let frame = egui::Frame::default()
                    .fill(BG_WINDOW)
                    .stroke(egui::Stroke::new(1.0, SELECTION))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(14));
                frame.show(ui, |ui| {
                    ui.set_max_width(560.0);
                    ui.heading("📚 Добро пожаловать в Tellico — диспетчер коллекций, разработанный KDE");
                    ui.add_space(6.0);
                    ui.label(
                        "Tellico — это диспетчер коллекций книг, фильмов, музыки и всего того, \
                         что возможно каталогизировать. Он поддерживает библиотечные книги, \
                         музыку, видео, комиксы, монеты, марки, карточки, настольные игры, \
                         вино и библиографии.",
                    );
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(
                            "✨ Начните с «Коллекция → Новая коллекция…» или «Файл → Открыть…», \
                             затем добавьте записи через «Коллекция → Новая запись…» \
                             или поиск в Интернете.",
                        )
                        .color(TEXT_DIM),
                    );
                });
            });
        });
    }

    /// Right details panel ("Детали"): cover, fields, dates, actions.
    fn draw_details(&mut self, ui: &mut egui::Ui) {
        let frame = egui::Frame::default().fill(BG_PANEL).inner_margin(egui::Margin::same(6));
        frame.show(ui, |ui| {
            ui.heading(egui::RichText::new("Детали").strong());
            ui.separator();
            let id = match self.current_entry {
                Some(id) => id,
                None => {
                    ui.label(
                        egui::RichText::new("👆 Выберите запись, чтобы увидеть её детали.")
                            .color(TEXT_DIM),
                    );
                    return;
                }
            };
            let e = match self.doc.collection.entries.iter().find(|e| e.borrow().id == id) {
                Some(e) => e.clone(),
                None => {
                    ui.label("Запись больше не существует.");
                    return;
                }
            };
            // cover image if the collection has an image field
            let img_field = self
                .doc
                .collection
                .fields
                .iter()
                .find(|f| f.borrow().field_type == FieldType::Image)
                .map(|f| f.borrow().name.clone());
            if let Some(fname) = img_field {
                let image_id = e.borrow().field(&fname);
                if !image_id.is_empty() {
                    if let Some(tex) = self.cover_texture(ui.ctx(), &image_id) {
                        let size = tex.size_vec2();
                        let scale = (140.0 / size.x).min(1.0);
                        ui.image(egui::load::SizedTexture::new(tex.id(), size * scale));
                    } else {
                        ui.label("(изображение недоступно)");
                    }
                }
            }
            for f in &self.doc.collection.fields {
                let fb = f.borrow();
                if fb.field_type == FieldType::Image || fb.name == "cdate" || fb.name == "mdate" {
                    continue;
                }
                let value = e.borrow().formatted_field(&fb);
                if value.is_empty() {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("{}:", fb.title)).strong());
                    ui.label(value);
                });
            }
            let (cdate, mdate) = {
                let eb = e.borrow();
                (eb.cdate.clone(), eb.mdate.clone())
            };
            if let Some(c) = cdate {
                ui.label(egui::RichText::new(format!("Создано: {}", c)).color(TEXT_DIM).small());
            }
            if let Some(m) = mdate {
                ui.label(
                    egui::RichText::new(format!("Изменено: {}", m))
                        .color(TEXT_DIM)
                        .small(),
                );
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Изменить…").clicked() {
                    self.begin_edit(id);
                }
                if ui.button("Выдать…").clicked() {
                    self.dialog = Dialog::LendEntry(id);
                }
                if ui.button("Вернуть").clicked() {
                    self.return_entry(id);
                }
            });
        });
    }

    /// Open the entry editor for an id (0 = new).
    pub fn begin_edit(&mut self, id: crate::data::entry::EntryId) {
        self.edit_id = id;
        self.link_sel_row = None;
        self.link_field_add_id = None;
        self.link_edit_field = None;
        // snapshot link values for the symmetric LinkSync on save
        self.snapshot_links(id);
        self.table_bufs.clear();
        self.edit_buf = if id == 0 {
            Vec::new()
        } else {
            let e = self
                .doc
                .collection
                .entries
                .iter()
                .find(|e| e.borrow().id == id);
            match e {
                Some(e) => self
                    .doc
                    .collection
                    .fields
                    .iter()
                    .map(|f| {
                        let fb = f.borrow();
                        (fb.name.clone(), e.borrow().field(&fb.name))
                    })
                    .collect(),
                None => Vec::new(),
            }
        };
        self.dialog = Dialog::EditEntry(id);
    }

    fn draw_dialogs(&mut self, ctx: &egui::Context) {
        let d = self.dialog.clone();
        self.render_dialog(ctx, d);
    }

    /// Render one dialog by its kind (used for both the primary
    /// self.dialog and the side-by-side dialog_extra windows).
    fn render_dialog(&mut self, ctx: &egui::Context, d: Dialog) {
        match d {
            Dialog::None => {}
            Dialog::NewCollection => self.dialog_new_collection(ctx),
            Dialog::About => self.dialog_about(ctx),
            Dialog::ConfirmDelete => self.dialog_confirm_delete(ctx),
            Dialog::EditEntry(id) => self.dialog_edit_entry(ctx, id),
            Dialog::LendEntry(id) => self.dialog_lend(ctx, id),
            Dialog::Borrowers => self.dialog_borrowers(ctx),
            Dialog::Fields => self.dialog_fields(ctx),
            Dialog::AddField => self.dialog_add_field(ctx),
            Dialog::Print => self.dialog_print(ctx),
            // the extra dialogs (fetch, filter, report, export, import,
            // merge, settings) are drawn by dialogs.rs
            _ => {}
        }
    }

    fn dialog_new_collection(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut create: Option<CollectionType> = None;
        egui::Window::new("Новая коллекция")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("Выберите тип коллекции:");
                ui.spacing();
                for t in [
                    CollectionType::Book,
                    CollectionType::Video,
                    CollectionType::Album,
                    CollectionType::Bibtex,
                    CollectionType::ComicBook,
                    CollectionType::Wine,
                    CollectionType::Coin,
                    CollectionType::Stamp,
                    CollectionType::Card,
                    CollectionType::Game,
                    CollectionType::File,
                    CollectionType::BoardGame,
                ] {
                    ui.horizontal(|ui| {
                        // the embedded type icon (C++ collection icons)
                        let icon_name = crate::icons::icon_for_collection(t.to_int());
                        if let Some((tex, size)) = self
                            .icon_cache
                            .texture_sized(ui.ctx(), icon_name, 16.0)
                        {
                            ui.image((tex.id(), size));
                        }
                        if ui.button(t.title()).clicked() {
                            create = Some(t);
                        }
                    });
                }
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if let Some(t) = create {
            self.new_collection(t);
            self.dialog = Dialog::None;
        }
    }

    fn dialog_about(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new("О программе Tellico")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .show(ctx, |ui| {
                if let Some(logo) = self.logo() {
                    let size = logo.size_vec2();
                    let scale = (80.0 / size.x).min(1.0);
                    ui.image(egui::load::SizedTexture::new(logo.id(), size * scale));
                }
                ui.heading("Tellico+");
                ui.label("Приложение для управления коллекциями, свободное и простое.");
                ui.label("Rust + egui порт приложения KDE Tellico.");
                ui.separator();
                ui.label(
                    egui::RichText::new(
                        "Tellico оригинал: © Rob Shearer и разработчики KDE.\n\
                         Лицензия: GPL-2.0-or-later.",
                    )
                    .small()
                    .color(TEXT_DIM),
                );
                ui.separator();
                if ui.button("Закрыть").clicked() {
                    self.dialog = Dialog::None;
                }
            });
        if !open {
            self.dialog = Dialog::None;
        }
    }

    fn dialog_confirm_delete(&mut self, ctx: &egui::Context) {
        let n = self.selected.len();
        let mut open = true;
        let mut do_del = false;
        egui::Window::new("Удаление записей")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(format!("Удалить {} выбранных записей?", n));
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Удалить").clicked() {
                        do_del = true;
                    }
                    if ui.button("Отмена").clicked() {
                        self.dialog = Dialog::None;
                    }
                });
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_del {
            self.delete_selected();
            self.dialog = Dialog::None;
        }
    }

    fn dialog_lend(&mut self, ctx: &egui::Context, id: i64) {
        let mut open = true;
        let mut do_lend = false;
        egui::Window::new("Выдача записи")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .show(ctx, |ui| {
                let e = self
                    .doc
                    .collection
                    .entries
                    .iter()
                    .find(|e| e.borrow().id == id);
                let title = e.map(|e| e.borrow().field("title")).unwrap_or_default();
                ui.label(format!("Выдать «{}»:", title));
                ui.label("Кому:");
                ui.text_edit_singleline(&mut self.lend_borrower);
                ui.label("До какой даты (гггг-мм-дд):");
                ui.text_edit_singleline(&mut self.lend_due);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Выдать").clicked() {
                        do_lend = true;
                    }
                    if ui.button("Отмена").clicked() {
                        self.dialog = Dialog::None;
                    }
                });
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_lend {
            self.lend_entry(id, &self.lend_borrower.clone(), &self.lend_due.clone());
            self.dialog = Dialog::None;
        }
    }

    fn dialog_borrowers(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new("Должники")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .default_width(420.0)
            .show(ctx, |ui| {
                // loaned = entries with the "loaned" flag set
                let loans: Vec<_> = self
                    .doc
                    .collection
                    .entries
                    .iter()
                    .filter(|e| {
                        let eb = e.borrow();
                        eb.field("loaned") == "true" || !eb.field("loaned-to").is_empty()
                    })
                    .cloned()
                    .collect();
                // header with the person icon (KDE borrower icon)
                ui.horizontal(|ui| {
                    if let Some((tex, size)) = self
                        .icon_cache
                        .texture_sized(ui.ctx(), "person", 16.0)
                    {
                        ui.image(egui::load::SizedTexture::new(tex.id(), size));
                    }
                    ui.label(egui::RichText::new("Выданные записи:").strong());
                });
                ui.separator();
                if loans.is_empty() {
                    ui.label("Нет выданных записей.");
                } else {
                    egui::Grid::new("borrowers").striped(true).show(ui, |ui| {
                        ui.strong("Запись");
                        ui.strong("Кому");
                        ui.strong("До");
                        ui.end_row();
                        for e in loans {
                            let (b, d) = {
                                let eb = e.borrow();
                                (
                                    eb.field("loaned-to"),
                                    format!("до {}", eb.field("loaned-until")),
                                )
                            };
                            ui.label(e.borrow().field("title"));
                            ui.label(b);
                            ui.label(d);
                            ui.end_row();
                        }
                    });
                }
                ui.separator();
                if ui.button("Закрыть").clicked() {
                    self.dialog = Dialog::None;
                }
            });
        if !open {
            self.dialog = Dialog::None;
        }
    }

    /// Print preview dialog (printhandler.cpp): grouped + headers,
    /// export to PDF.
    fn dialog_print(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_pdf = false;
        egui::Window::new("Печать")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("Печать коллекции в виде отчёта PDF:");
                ui.separator();
                ui.checkbox(&mut self.print_grouped, "Группировать по первому группируемому полю");
                ui.checkbox(&mut self.print_headers, "Печатать заголовки полей");
                ui.separator();
                if ui.button("Сохранить как PDF…").clicked() {
                    do_pdf = true;
                }
                if ui.button("Отмена").clicked() {
                    self.dialog = Dialog::None;
                }
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_pdf {
            let path = rfd::FileDialog::new()
                .set_title("Печать в PDF")
                .add_filter("PDF", &["pdf"])
                .save_file();
            if let Some(p) = path {
                match crate::print::export_pdf(&self.doc, &p, self.print_grouped, self.print_headers)
                {
                    Ok(n) => self.status = format!("Напечатано {} страниц в {}.", n, p.display()),
                    Err(e) => self.status = format!("Печать не удалась: {}", e),
                }
            }
            self.dialog = Dialog::None;
        }
    }
    fn dialog_edit_entry(&mut self, ctx: &egui::Context, id: crate::data::entry::EntryId) {
        let mut open = true;
        let mut do_save = false;
        let mut do_delete = false;
        let mut do_new = false;
        egui::Window::new(if id == 0 { "Новая запись" } else { "Изменение записи" })
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .default_width(460.0)
            .show(ctx, |ui| {
                // the "Общее" tab (screenshot 3): an egui::TextEdit-like
                // tab caption above the framed form
                ui.horizontal(|ui| {
                    let tab = egui::RichText::new("Общее").strong().color(ACCENT);
                    let resp = ui.selectable_label(true, tab);
                    let _ = resp;
                    ui.separator();
                });
                egui::Frame::group(ui.style())
                    .stroke(egui::Stroke::new(1.0, ACCENT))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let field_names: Vec<String> = self.doc.collection.field_names();
                    for fname in field_names {
                        // find the field definition
                        let fdef = match self.doc.collection.field_by_name(&fname) {
                            Some(f) => f,
                            None => continue,
                        };
                        let fb = fdef.borrow().clone();
                        if fb.name == "cdate" || fb.name == "mdate" {
                            continue; // auto-managed
                        }
                        // locate the buffer for this field
                        let idx = self.edit_buf.iter().position(|(n, _)| *n == fname);
                        let idx = match idx {
                            Some(i) => i,
                            None => {
                                let default = if id == 0 {
                                    fb.default_value.clone()
                                } else {
                                    String::new()
                                };
                                self.edit_buf.push((fname.clone(), default));
                                self.edit_buf.len() - 1
                            }
                        };
                        let label = field_title_ru(&fb.name, &fb.title);
                        ui.label(egui::RichText::new(label).strong());
                        match fb.field_type {
                            FieldType::Para => {
                                ui.text_edit_multiline(&mut self.edit_buf[idx].1);
                            }
                            FieldType::Choice => {
                                let allowed = fb.allowed.clone();
                                if allowed.is_empty() {
                                    ui.text_edit_singleline(&mut self.edit_buf[idx].1);
                                } else if fb.allows_multiple() {
                                    // multi-select choice: dropdown with
                                    // checkboxes; the chosen values are
                                    // stored in order, joined with "; "
                                    let cur = self.edit_buf[idx].1.clone();
                                    let chosen: Vec<String> = cur
                                        .split(';')
                                        .map(|v| v.trim().to_string())
                                        .filter(|v| !v.is_empty())
                                        .collect();
                                    // edits made inside the popup (borrow
                                    // checker: collect then apply)
                                    let mut edited: Option<Vec<String>> = None;
                                    egui::ComboBox::from_id_salt(format!(
                                        "mchoice-{}",
                                        fname
                                    ))
                                    .selected_text(if chosen.is_empty() {
                                        "—".to_string()
                                    } else {
                                        chosen.join("; ")
                                    })
                                    .show_ui(ui, |ui| {
                                        for a in &allowed {
                                            let on = chosen.contains(a);
                                            let mut val = on;
                                            ui.checkbox(&mut val, a.clone());
                                            if val != on {
                                                let mut newv = chosen.clone();
                                                if val {
                                                    newv.push(a.clone());
                                                } else {
                                                    newv.retain(|v| v != a);
                                                }
                                                // keep the allowed order
                                                edited = Some(
                                                    allowed
                                                        .iter()
                                                        .filter(|x| newv.contains(x))
                                                        .cloned()
                                                        .collect(),
                                                );
                                            }
                                        }
                                    });
                                    if let Some(newv) = edited {
                                        self.edit_buf[idx].1 = newv.join("; ");
                                    }
                                } else {
                                    let cur = self.edit_buf[idx].1.clone();
                                    let sel = allowed.iter().position(|a| *a == cur);
                                    let mut choice = sel.unwrap_or(0);
                                    egui::ComboBox::from_id_salt(format!("choice-{}", fname))
                                        .selected_text(if allowed.is_empty() {
                                            String::new()
                                        } else {
                                            allowed[choice.min(allowed.len() - 1)].clone()
                                        })
                                        .show_ui(ui, |ui| {
                                            for (i, a) in allowed.iter().enumerate() {
                                                ui.selectable_value(&mut choice, i, a.clone());
                                            }
                                        });
                                    if choice < allowed.len() {
                                        self.edit_buf[idx].1 = allowed[choice].clone();
                                    }
                                }
                            }
                            FieldType::Bool => {
                                let mut b = self.edit_buf[idx].1 == "true";
                                ui.checkbox(&mut b, "");
                                self.edit_buf[idx].1 = if b { "true".into() } else { "false".into() };
                            }
                            FieldType::Number | FieldType::Rating => {
                                ui.text_edit_singleline(&mut self.edit_buf[idx].1);
                                if !self.edit_buf[idx].1.chars().all(|c| c.is_ascii_digit()) {
                                    ui.label("(numbers only)");
                                }
                            }
                            FieldType::Date => {
                                ui.text_edit_singleline(&mut self.edit_buf[idx].1);
                                ui.label("(yyyy-mm-dd)");
                            }
                            FieldType::Image => {
                                ui.text_edit_singleline(&mut self.edit_buf[idx].1);
                                if ui.button("Pick image…").clicked() {
                                    if let Some(p) = rfd::FileDialog::new()
                                        .add_filter(
                                            "Images",
                                            &["png", "jpg", "jpeg", "gif", "bmp"],
                                        )
                                        .pick_file()
                                    {
                                        let image_id =
                                            format!("img{}", self.doc.images.len() + 1);
                                        if let Some(img) =
                                            crate::data::image::Image::from_file(&image_id, &p)
                                        {
                                            self.edit_buf[idx].1 = image_id.clone();
                                            self.doc.images.insert(img);
                                        }
                                    }
                                }
                            }
                            FieldType::Table | FieldType::Table2 => {
                                // mini table editor like TableFieldWidget:
                                // cells separated by "::", rows by U+2028;
                                // the column count from the "columns" property
                                let cols = fb
                                    .property("columns")
                                    .and_then(|c| c.parse::<usize>().ok())
                                    .map(|c| c.clamp(1, 10))
                                    .unwrap_or(1);
                                let rows: Vec<Vec<String>> = self.edit_buf[idx]
                                    .1
                                    .split('\u{2028}')
                                    .map(|row| {
                                        let mut cells: Vec<String> =
                                            row.split("::").map(|s| s.to_string()).collect();
                                        cells.resize(cols, String::new());
                                        cells
                                    })
                                    .collect();
                                ui.label(format!("Table ({} columns; cells separated by ::)", cols));
                                let mut new_rows: Vec<String> = Vec::new();
                                for (r, row) in rows.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        let mut joined = String::new();
                                        for (c, cell) in row.iter().take(cols).enumerate() {
                                            let key = format!("{}-{}-{}", fb.name, r, c);
                                            let slot = self.table_bufs.iter().position(|(k, _)| *k == key);
                                            let slot = match slot {
                                                Some(i) => i,
                                                None => {
                                                    self.table_bufs.push((key, cell.clone()));
                                                    self.table_bufs.len() - 1
                                                }
                                            };
                                            let mut v = self.table_bufs[slot].1.clone();
                                            ui.text_edit_singleline(&mut v);
                                            self.table_bufs[slot].1 = v.clone();
                                            joined.push_str(&v);
                                            if c + 1 < cols {
                                                joined.push_str("::");
                                            }
                                        }
                                        new_rows.push(joined);
                                    });
                                }
                                ui.horizontal(|ui| {
                                    if ui.button("+ row").clicked() {
                                        // add one empty row of empty cells
                                        let empty_row = vec![String::new(); cols].join("::");
                                        let mut val = self.edit_buf[idx].1.clone();
                                        if !val.is_empty() {
                                            val.push('\u{2028}');
                                        }
                                        val.push_str(&empty_row);
                                        self.edit_buf[idx].1 = val;
                                    }
                                });
                                self.edit_buf[idx].1 = new_rows.join("\u{2028}");
                            }
                            FieldType::Link => {
                                // entry links (LinkFieldWidget, C++ 69ccad2):
                                // a list of linked entries with
                                // Добавить/Удалить/Вверх/Вниз; double-click
                                // opens the linked entry for editing
                                let ids: Vec<i64> = self.edit_buf[idx]
                                    .1
                                    .split(';')
                                    .filter_map(|p| p.trim().parse::<i64>().ok())
                                    .collect();
                                let mut do_add_link = false;
                                let mut do_remove: Option<usize> = None;
                                let mut do_up: Option<usize> = None;
                                let mut do_down: Option<usize> = None;
                                let mut open_id: Option<i64> = None;
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_min_width(220.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt(format!("link-list-{}", fb.name))
                                        .max_height(110.0)
                                        .show(ui, |ui| {
                                            for (row, id) in ids.iter().enumerate() {
                                                let title = self
                                                    .doc
                                                    .collection
                                                    .entries
                                                    .iter()
                                                    .find(|e| e.borrow().id == *id)
                                                    .map(|e| e.borrow().field("title"))
                                                    .unwrap_or_else(|| {
                                                        format!("(запись {} не найдена)", id)
                                                    });
                                                let resp = ui.selectable_label(
                                                    self.link_sel_row == Some(row),
                                                    format!("#{} — {}", id, title),
                                                );
                                                if resp.clicked() {
                                                    self.link_sel_row = Some(row);
                                                }
                                                if resp.double_clicked() {
                                                    open_id = Some(*id);
                                                }
                                            }
                                            if ids.is_empty() {
                                                ui.label(
                                                    egui::RichText::new("🔗 Нет связей")
                                                        .italics()
                                                        .color(TEXT_DIM),
                                                );
                                            }
                                        });
                                    ui.separator();
                                    ui.horizontal(|ui| {
                                        if self
                                            .icon_button(ui, "tb-add-entry", "Добавить связь…", true)
                                        {
                                            do_add_link = true;
                                        }
                                        if self
                                            .icon_button(
                                                ui,
                                                "tb-delete",
                                                "Удалить связь",
                                                self.link_sel_row.is_some(),
                                            )
                                        {
                                            do_remove = self.link_sel_row;
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        if self
                                            .icon_button(
                                                ui,
                                                "tb-up",
                                                "Вверх",
                                                self.link_sel_row.map(|r| r > 0).unwrap_or(false),
                                            )
                                        {
                                            do_up = self.link_sel_row;
                                        }
                                        if self
                                            .icon_button(
                                                ui,
                                                "tb-down",
                                                "Вниз",
                                                self.link_sel_row
                                                    .map(|r| r + 1 < ids.len())
                                                    .unwrap_or(false),
                                            )
                                        {
                                            do_down = self.link_sel_row;
                                        }
                                    });
                                });
                                // apply list edits back to the buffer
                                let mut ids = ids;
                                if let Some(r) = do_remove {
                                    if r < ids.len() {
                                        ids.remove(r);
                                        self.link_sel_row = None;
                                    }
                                }
                                if let Some(r) = do_up {
                                    if r > 0 && r < ids.len() {
                                        ids.swap(r - 1, r);
                                        self.link_sel_row = Some(r - 1);
                                    }
                                }
                                if let Some(r) = do_down {
                                    if r + 1 < ids.len() {
                                        ids.swap(r, r + 1);
                                        self.link_sel_row = Some(r + 1);
                                    }
                                }
                                if do_add_link {
                                    // pick-an-entry combo (like the C++
                                    // QInputDialog::getItem): all entries
                                    // except the current one
                                    self.link_pick_open = !self.link_pick_open;
                                    self.link_edit_field = Some(fb.name.clone());
                                }
                                // apply the id chosen in the picker (no duplicates)
                                if let Some(new_id) = self.link_field_add_id.take() {
                                    if !ids.contains(&new_id) {
                                        ids.push(new_id);
                                        self.link_sel_row = Some(ids.len() - 1);
                                    }
                                }
                                self.edit_buf[idx].1 = ids
                                    .iter()
                                    .map(|i| i.to_string())
                                    .collect::<Vec<_>>()
                                    .join("; ");
                                // double-click opens the linked entry editor
                                if let Some(lid) = open_id {
                                    self.begin_edit(lid);
                                }
                            }
                            _ => {
                                ui.text_edit_singleline(&mut self.edit_buf[idx].1);
                            }
                        }
                        ui.spacing();
                    }
                });
                });
                ui.separator();
                // bottom buttons (screenshot 3): Новая запись / Закрыть /
                // Сохранить запись / Справка
                ui.horizontal(|ui| {
                    if ui.button("Новая запись").clicked() {
                        do_new = true;
                    }
                    if ui.button("Закрыть").clicked() {
                        self.dialog = Dialog::None;
                    }
                    if ui.button("Сохранить запись").clicked() {
                        do_save = true;
                    }
                    if ui.button("Справка").clicked() {
                        self.status = "Заполните поля записи и нажмите «Сохранить запись».".into();
                    }
                });
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_delete {
            self.selected.clear();
            self.selected.insert(id);
            self.delete_selected();
            self.dialog = Dialog::None;
        }
        if do_new {
            // keep the dialog open with cleared fields (entryeditdialog)
            self.begin_edit(0);
        }
        if do_save {
            let values = self.edit_buf.clone();
            if id == 0 {
                self.add_entry(&values);
            } else {
                self.update_entry(id, &values);
            }
            self.dialog = Dialog::None;
        }
    }

        fn dialog_fields(&mut self, ctx: &egui::Context) {
        // "Поля коллекции" (screenshot 2) — port of the C++
        // CollectionFieldsDialog. Two columns: left "Текущие поля"
        // list with Создать/Удалить/↑/↓; right "Свойства поля",
        // "Параметры значения", "Характеристики поля" of the selected
        // field. Bottom: По умолчанию | OK / Отмена / Применить /
        // Справка.
        let mut open = true;
        let mut do_add = false;
        let mut do_delete: Option<usize> = None;
        let mut do_up: Option<usize> = None;
        let mut do_down: Option<usize> = None;
        let mut do_apply = false;
        let mut do_ok = false;
        let mut do_defaults = false;

        // selected field in the left list (first by default)
        if self.field_sel.is_none() {
            self.field_sel = self.doc.collection.fields.first().map(|f| f.borrow().name.clone());
        }
        let sel_name = self.field_sel.clone().unwrap_or_default();
        let sel_idx = self
            .doc
            .collection
            .fields
            .iter()
            .position(|f| f.borrow().name == sel_name);
        let field_count = self.doc.collection.fields.len();

        egui::Window::new("Поля коллекции")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .default_size(egui::vec2(740.0, 560.0))
            .show(ctx, |ui| {
                // ================ two columns ================
                ui.horizontal(|ui| {
                    // ---- left column: Текущие поля ----
                    let left_w = 180.0;
                    ui.vertical(|ui| {
                        ui.set_width(left_w);
                        ui.label(egui::RichText::new("Текущие поля").strong());
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .id_salt("fields-list")
                            .max_height(240.0)
                            .show(ui, |ui| {
                                for i in 0..field_count {
                                    let f = self.doc.collection.fields[i].borrow();
                                    let is_sel = Some(f.name.clone()) == self.field_sel;
                                    if ui
                                        .selectable_label(is_sel, &f.title)
                                        .clicked()
                                    {
                                        self.field_sel = Some(f.name.clone());
                                    }
                                }
                            });
                        ui.separator();
                        // Создать / Удалить / ↑ / ↓
                        ui.horizontal(|ui| {
                            if ui.button("Создать…").clicked() {
                                do_add = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    sel_idx.map(|i| i > 0).unwrap_or(false),
                                    egui::Button::new("↑ Вверх"),
                                )
                                .clicked()
                            {
                                do_up = sel_idx;
                            }
                            if ui
                                .add_enabled(
                                    sel_idx.map(|i| i + 1 < field_count).unwrap_or(false),
                                    egui::Button::new("↓ Вниз"),
                                )
                                .clicked()
                            {
                                do_down = sel_idx;
                            }
                        });
                        if ui
                            .add_enabled(
                                sel_idx.is_some(),
                                egui::Button::new("Удалить"),
                            )
                            .clicked()
                        {
                            do_delete = sel_idx;
                        }
                    });

                    ui.separator();

                    // ---- right column: field properties ----
                    ui.vertical(|ui| {
                        match sel_idx {
                            None => {
                                ui.label("Выберите поле слева.");
                            }
                            Some(i) => {
                                let fdef = self.doc.collection.fields[i].clone();
                                let mut fb = fdef.borrow().clone();

                                // (a) Свойства поля
                                ui.label(egui::RichText::new("Свойства поля").strong());
                                ui.separator();
                                egui::Grid::new("field-props")
                                    .num_columns(2)
                                    .show(ui, |ui| {
                                        ui.label("Название:");
                                        ui.text_edit_singleline(&mut fb.title);
                                        ui.end_row();
                                        ui.label("Категория:");
                                        ui.text_edit_singleline(&mut fb.category);
                                        ui.end_row();
                                        ui.label("Описание:");
                                        let mut desc =
                                            fb.property("description").cloned().unwrap_or_default();
                                        ui.text_edit_singleline(&mut desc);
                                        fb.set_property("description", &desc);
                                        ui.end_row();
                                        ui.label("Тип:");
                                        ui.label(
                                            egui::RichText::new(type_name(fb.field_type.to_int()))
                                                .color(TEXT_DIM),
                                        );
                                        ui.end_row();
                                    });

                                ui.add_space(8.0);
                                // (b) Параметры значения
                                ui.label(egui::RichText::new("Параметры значения").strong());
                                ui.separator();
                                egui::Grid::new("field-vals")
                                    .num_columns(2)
                                    .show(ui, |ui| {
                                        ui.label("Значение по умолчанию:");
                                        ui.text_edit_singleline(&mut fb.default_value);
                                        ui.end_row();
                                        ui.label("Шаблон значений:");
                                        let mut tmpl =
                                            fb.property("template").cloned().unwrap_or_default();
                                        ui.text_edit_singleline(&mut tmpl);
                                        fb.set_property("template", &tmpl);
                                        ui.end_row();
                                        ui.label("Допустимые значения:");
                                        if fb.field_type == FieldType::Choice {
                                            let mut allowed = fb.allowed.join("; ");
                                            ui.text_edit_singleline(&mut allowed);
                                            fb.allowed = allowed
                                                .split(';')
                                                .map(|s| s.trim().to_string())
                                                .filter(|s| !s.is_empty())
                                                .collect();
                                        } else {
                                            ui.label(
                                                egui::RichText::new("(для типа «Выбор»)")
                                                    .small()
                                                    .color(TEXT_DIM),
                                            );
                                        }
                                        ui.end_row();
                                        ui.label("Форматирование:");
                                        let fmts: [(&str, i64); 5] = [
                                            ("Без форматирования", 0),
                                            ("Форматировать как заголовок", 1),
                                            ("Форматировать как имя", 2),
                                            ("Форматировать как дату", 3),
                                            ("Без изменений", 4),
                                        ];
                                        let cur_int = fb.format.to_int();
                                        let pick = fmts
                                            .iter()
                                            .position(|(_, v)| *v == cur_int)
                                            .unwrap_or(1);
                                        let mut new_pick = pick;
                                        egui::ComboBox::from_id_salt("field-format")
                                            .selected_text(fmts[new_pick].0)
                                            .show_ui(ui, |ui| {
                                                for (j, (t, _)) in fmts.iter().enumerate() {
                                                    ui.selectable_value(&mut new_pick, j, *t);
                                                }
                                            });
                                        fb.format = crate::data::field::FieldFormatType::from_int(
                                            fmts[new_pick].1,
                                        );
                                        ui.end_row();
                                    });

                                ui.add_space(8.0);
                                // (c) Характеристики поля
                                ui.label(egui::RichText::new("Характеристики поля").strong());
                                ui.separator();
                                let mut completion = fb.allows_completion();
                                ui.checkbox(&mut completion, "Автоматическое дополнение");
                                if completion {
                                    fb.flags |= crate::data::field::ALLOW_COMPLETION;
                                } else {
                                    fb.flags &= !crate::data::field::ALLOW_COMPLETION;
                                }
                                let mut multiple = fb.allows_multiple();
                                ui.checkbox(&mut multiple, "Разрешить несколько значений");
                                if multiple {
                                    fb.flags |= crate::data::field::ALLOW_MULTIPLE;
                                } else {
                                    fb.flags &= !crate::data::field::ALLOW_MULTIPLE;
                                }
                                let mut grouped = fb.allows_grouped();
                                ui.checkbox(&mut grouped, "Разрешить группировку");
                                if grouped {
                                    fb.flags |= crate::data::field::ALLOW_GROUPED;
                                } else {
                                    fb.flags &= !crate::data::field::ALLOW_GROUPED;
                                }
                                // write back the edited field
                                *self.doc.collection.fields[i].borrow_mut() = fb;
                            }
                        }
                    });
                });

                // ============ bottom buttons ============
                ui.add_space(6.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("По умолчанию").clicked() {
                        do_defaults = true;
                    }
                    // right-aligned group, laid out inside the same row
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Справка").clicked() {
                            self.status = "Поля коллекции: настройка структуры полей.".into();
                        }
                        if ui.button("Применить").clicked() {
                            do_apply = true;
                        }
                        if ui.button("Отмена").clicked() {
                            self.dialog = Dialog::None;
                            self.field_sel = None;
                        }
                        if ui.button("OK").clicked() {
                            do_ok = true;
                        }
                    });
                });
            });
        if !open {
            self.field_sel = None;
            self.dialog = Dialog::None;
        }
        if let Some(i) = do_delete {
            // like the C++ removeField: refuse to remove mandatory fields
            let name = self.doc.collection.fields[i].borrow().name.clone();
            if ["title", "cdate", "mdate"].contains(&name.as_str()) {
                self.status = format!("Поле «{}» нельзя удалить.", name);
            } else {
                self.doc.collection.fields.remove(i);
                self.field_sel = None;
                self.doc.dirty = true;
                self.status = format!("Поле «{}» удалено.", name);
            }
        }
        if let Some(i) = do_up {
            if i > 0 {
                self.doc.collection.fields.swap(i, i - 1);
                self.field_sel = None;
                self.doc.dirty = true;
            }
        }
        if let Some(i) = do_down {
            if i + 1 < self.doc.collection.fields.len() {
                self.doc.collection.fields.swap(i, i + 1);
                self.field_sel = None;
                self.doc.dirty = true;
            }
        }
        if do_add {
            self.dialog = Dialog::AddField;
        }
        if do_defaults {
            // restore this collection type's default fields
            let t = self.doc.collection.coll_type;
            let mut fresh = crate::data::collection::Collection::new(t);
            crate::collections::add_default_fields(&mut fresh);
            self.doc.collection.fields = fresh.fields;
            self.field_sel = None;
            self.doc.dirty = true;
            self.status = "Поля восстановлены к значениям по умолчанию.".into();
        }
        if do_apply || do_ok {
            self.doc.dirty = true;
            self.status = "Структура полей обновлена.".into();
        }
        if do_ok {
            self.field_sel = None;
            self.dialog = Dialog::None;
        }
    }

fn dialog_add_field(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_create = false;
        if self.new_field_name.is_none() {
            self.new_field_name = Some((
                String::new(),
                "New Field".into(),
                1, // Line
                "General".into(),
                String::new(),
                String::new(),
            ));
        }
        let buf = self.new_field_name.clone().unwrap();
        let (mut name, mut title, mut ftype, mut category, mut allowed, mut default_v) = buf;
        egui::Window::new("Add Field")
            .default_pos(self.dialog_pos())
            .open(&mut open)
            .show(ctx, |ui| {
                egui::Grid::new("add-field").striped(true).show(ui, |ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut name);
                    ui.end_row();
                    ui.label("Title:");
                    ui.text_edit_singleline(&mut title);
                    ui.end_row();
                    ui.label("Type:");
                    let types: [(&str, i64); 10] = [
                        ("Line", 1),
                        ("Paragraph", 2),
                        ("Choice", 3),
                        ("Yes/No", 4),
                        ("Number", 6),
                        ("URL", 7),
                        ("Table", 9),
                        ("Image", 10),
                        ("Date", 12),
                        ("Rating", 14),
                    ];
                    let cur = types.iter().position(|(_, v)| *v == ftype).unwrap_or(0);
                    let mut sel = cur;
                    egui::ComboBox::from_id_salt("new-field-type")
                        .selected_text(types[sel.min(types.len() - 1)].0)
                        .show_ui(ui, |ui| {
                            for (i, (t, _)) in types.iter().enumerate() {
                                ui.selectable_value(&mut sel, i, *t);
                            }
                        });
                    ftype = types[sel].1;
                    ui.end_row();
                    ui.label("Category:");
                    ui.text_edit_singleline(&mut category);
                    ui.end_row();
                    ui.label("Allowed values (choice/rating):");
                    ui.text_edit_singleline(&mut allowed);
                    ui.end_row();
                    ui.label("Default value:");
                    ui.text_edit_singleline(&mut default_v);
                    ui.end_row();
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Add").clicked() {
                        do_create = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.dialog = Dialog::Fields;
                    }
                });
            });
        if !open {
            self.new_field_name = None;
            self.dialog = Dialog::Fields;
        }
        if do_create {
            let name = name.trim().to_string();
            if name.is_empty() {
                self.status = "Field name can't be empty.".into();
            } else if self.doc.collection.field_by_name(&name).is_some() {
                self.status = format!("A field named '{}' already exists.", name);
            } else {
                let mut f = crate::data::field::Field::new(
                    &name,
                    if title.trim().is_empty() { &name } else { title.trim() },
                );
                f.category = if category.trim().is_empty() {
                    "General".into()
                } else {
                    category.trim().to_string()
                };
                f.field_type = crate::data::field::FieldType::from_int(ftype);
                f.allowed = allowed
                    .split(';')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                f.default_value = default_v.trim().to_string();
                if f.field_type == crate::data::field::FieldType::Table {
                    f.set_property("columns", "2");
                }
                self.doc.collection.add_field(f);
                self.doc.dirty = true;
                self.status = format!("Field '{}' added.", name);
                self.new_field_name = None;
                self.dialog = Dialog::Fields;
            }
        } else {
            self.new_field_name = Some((name, title, ftype, category, allowed, default_v));
        }
    }

    /// Icon view — port of entryiconview.cpp: a grid of cover
    /// thumbnails with the title under each, click to select.
    fn draw_icon_view(&mut self, ui: &mut egui::Ui) {
        let list = self.sorted_visible();
        // find the image field
        let img_field = self
            .doc
            .collection
            .fields
            .iter()
            .find(|f| f.borrow().field_type == FieldType::Image)
            .map(|f| f.borrow().name.clone());
        let nocover_name: &'static str = crate::icons::nocover_icon(
            self.doc.collection.coll_type.to_int(),
        );
        let tile_w = 96.0;
        let tile_h = 130.0;
        let cols = ((ui.available_width() / (tile_w + 12.0)).floor() as usize).max(1);
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (chunk_idx, chunk) in list.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    for e in chunk {
                        let eb = e.borrow().clone();
                        let id = eb.id;
                        let selected = self.selected.contains(&id);
                        let title = eb.field("title");
                        let cover_id = img_field
                            .as_ref()
                            .map(|f| eb.field(f))
                            .unwrap_or_default();
                        ui.vertical(|ui| {
                            let frame = egui::Frame::default()
                                .fill(if selected {
                                    SELECTION
                                } else {
                                    BG_PANEL
                                })
                                .corner_radius(4.0)
                                .inner_margin(egui::Margin::same(4));
                            let resp = frame
                                .show(ui, |ui| {
                                    ui.set_min_size(egui::vec2(tile_w, tile_h - 22.0));
                                    // cover image via the shared texture helper
                                    if let Some(tex) = self.cover_texture(ui.ctx(), &cover_id) {
                                        let size = egui::vec2(tile_w, tile_h - 26.0);
                                        ui.image((tex.id(), size));
                                    } else if let Some((tex, size)) = self
                                        .icon_cache
                                        .texture_sized(ui.ctx(), nocover_name, tile_h - 40.0)
                                    {
                                        // the embedded "no cover" placeholder
                                        ui.add_space((tile_h - 40.0 - size.y) / 2.0);
                                        ui.image((tex.id(), size));
                                        ui.set_min_height(tile_h - 26.0);
                                    } else {
                                        ui.set_min_height(tile_h - 26.0);
                                    }
                                })
                                .response;
                            if resp.clicked() {
                                self.selected.clear();
                                self.selected.insert(id);
                                self.current_entry = Some(id);
                            }
                            ui.label(
                                egui::RichText::new(if title.len() > 18 {
                                    format!("{}…", &title[..17])
                                } else {
                                    title.clone()
                                })
                                .small(),
                            );
                            let _ = chunk_idx;
                        });
                    }
                });
            }
        });
    }


}


fn load_rgba(img: &crate::data::image::Image) -> Vec<egui::Color32> {
    if let Ok(d) = image::load_from_memory(&img.data) {
        let rgba = d.to_rgba8();
        rgba.into_raw()
            .chunks(4)
            .map(|p| egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
            .collect()
    } else {
        Vec::new()
    }
}

fn type_name(t: i64) -> String {
    match crate::data::field::FieldType::from_int(t) {
        crate::data::field::FieldType::Line => "Простой текст".into(),
        crate::data::field::FieldType::Para => "Абзац".into(),
        crate::data::field::FieldType::Choice => "Выбор".into(),
        crate::data::field::FieldType::Bool => "Да/Нет".into(),
        crate::data::field::FieldType::Number => "Число".into(),
        crate::data::field::FieldType::Url => "Ссылка".into(),
        crate::data::field::FieldType::Table2 => "Таблица".into(),
        crate::data::field::FieldType::Image => "Изображение".into(),
        crate::data::field::FieldType::Date => "Дата".into(),
        crate::data::field::FieldType::Rating => "Рейтинг".into(),
        crate::data::field::FieldType::Link => "Ссылка+текст".into(),
        _ => "Простой текст".into(),
    }
}

/// Russian titles for the standard field names (the data layer keeps
/// English names like the C++ .tc files; the UI localizes like i18n).
fn field_title_ru(name: &str, fallback: &str) -> String {
    match name {
        "title" => "Название".into(),
        "cdate" => "Дата создания".into(),
        "mdate" => "Дата изменения".into(),
        "loaned" => "Выдано".into(),
        "cover" => "Обложка".into(),
        "author" | "authors" => "Автор".into(),
        "publisher" => "Издательство".into(),
        "isbn" => "ISBN".into(),
        "pub_year" | "year" => "Год".into(),
        "edition" => "Издание".into(),
        "genre" | "genres" => "Жанр".into(),
        "language" => "Язык".into(),
        "series" => "Серия".into(),
        "keyword" | "keywords" => "Ключевые слова".into(),
        "rating" => "Рейтинг".into(),
        "pages" => "Страниц".into(),
        "notes" => "Заметки".into(),
        "abstract" => "Аннотация".into(),
        "translator" => "Переводчик".into(),
        "artist" => "Художник".into(),
        "album" => "Альбом".into(),
        "track" => "Трек".into(),
        "director" => "Режиссёр".into(),
        "actor" | "actors" => "Актёры".into(),
        "producer" => "Продюсер".into(),
        "writer" => "Сценарист".into(),
        "studio" => "Студия".into(),
        "format" => "Формат".into(),
        "running_time" | "duration" => "Длительность".into(),
        "certification" => "Возрастной рейтинг".into(),
        "region" => "Регион".into(),
        "medium" => "Носитель".into(),
        "borrower" | "loaned-to" => "Кому выдано".into(),
        _ => fallback.to_string(),
    }
}
