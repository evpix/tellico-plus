// SPDX-License-Identifier: GPL-2.0-or-later
//! Main window UI — port of src/mainwindow + detailedlistview +
//! groupview + entryview on egui.

pub mod dialogs;

use eframe::egui;

use crate::app::{Dialog, TellicoApp};
use crate::data::collection::CollectionType;
use crate::data::field::FieldType;

impl TellicoApp {
    /// Draw the whole main window.
    pub fn draw(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            self.draw_menu(ui);
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Entries: {}", self.doc.entry_count()));
                ui.separator();
                ui.label(&self.status);
            });
        });
        egui::SidePanel::left("groups").show(ctx, |ui| {
            self.draw_groups(ui);
        });
        egui::SidePanel::right("details").show(ctx, |ui| {
            self.draw_details(ui);
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            self.draw_entries(ui);
        });
        // modal dialogs on top
        self.draw_dialogs(ctx);
        self.draw_extra_dialogs(ctx);
    }

    fn draw_menu(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New Collection…").clicked() {
                    self.dialog = Dialog::NewCollection;
                    ui.close();
                }
                if ui.button("Open…").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("Tellico files", &["tc", "xml"])
                        .pick_file()
                    {
                        self.open_file(&p);
                    }
                    ui.close();
                }
                ui.menu_button("Open Recent", |ui| {
                    for p in self.recent_files.clone() {
                        if ui.button(p.display().to_string()).clicked() {
                            self.open_file(&p);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if ui.button("Save").clicked() {
                    self.save_file(false);
                    ui.close();
                }
                if ui.button("Save As…").clicked() {
                    self.save_file(true);
                    ui.close();
                }
                ui.separator();
                if ui.button("Import…").clicked() {
                    self.dialog = Dialog::Import;
                    ui.close();
                }
                if ui.button("Export…").clicked() {
                    if self.doc.entry_count() == 0 {
                        self.status = "Nothing to export — the collection is empty.".into();
                    } else {
                        self.dialog = Dialog::Export;
                    }
                    ui.close();
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("View", |ui| {
                if ui
                    .selectable_label(self.view_icons, "Icon view (covers)")
                    .clicked()
                {
                    self.view_icons = !self.view_icons;
                    ui.close();
                }
                if ui.selectable_label(!self.view_icons, "Table view").clicked() {
                    self.view_icons = false;
                    ui.close();
                }
                ui.separator();
                if ui.button("Print Preview (PDF)…").clicked() {
                    self.dialog = Dialog::Print;
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.button("Undo").clicked() {
                    self.undo();
                    ui.close();
                }
                if ui.button("Redo").clicked() {
                    self.redo();
                    ui.close();
                }
                ui.separator();
                if ui.button("Select All").clicked() {
                    self.selected =
                        self.visible_entries().iter().map(|e| e.borrow().id).collect();
                    ui.close();
                }
                if ui.button("Clear Selection").clicked() {
                    self.selected.clear();
                    ui.close();
                }
                ui.separator();
                if ui.button("Delete Selected…").clicked() {
                    if !self.selected.is_empty() {
                        self.dialog = Dialog::ConfirmDelete;
                    }
                    ui.close();
                }
                if ui.button("Merge Selected…").clicked() {
                    if self.selected.len() >= 2 {
                        self.dialog = Dialog::Merge;
                    } else {
                        self.status = "Select at least two entries to merge.".into();
                    }
                    ui.close();
                }
                if ui.button("Cite Selected (\\cite)").clicked() {
                    if !self.selected.is_empty() {
                        self.cite_selected();
                    } else {
                        self.status = "Select entries to cite.".into();
                    }
                    ui.close();
                }
            });
            ui.menu_button("Collection", |ui| {
                if ui.button("New Entry…").clicked() {
                    self.begin_edit(0);
                    ui.close();
                }
                if ui.button("Edit Entry…").clicked() {
                    if let Some(id) = self.current_entry {
                        self.begin_edit(id);
                    }
                    ui.close();
                }
                ui.separator();
                if ui.button("Internet Search…").clicked() {
                    self.fetch_results.clear();
                    self.fetch_selected.clear();
                    self.fetch_error.clear();
                    self.dialog = Dialog::Fetch;
                    ui.close();
                }
                if ui.button("Filter…").clicked() {
                    if self.filter_rules.is_empty() {
                        self.filter_rules
                            .push((String::new(), "contains".into(), String::new()));
                    }
                    self.dialog = Dialog::Filter;
                    ui.close();
                }
                if ui.button("Chart Report…").clicked() {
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
                if ui.button("Fields…").clicked() {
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
                if ui.button("Lend Current Entry…").clicked() {
                    if let Some(id) = self.current_entry {
                        self.dialog = Dialog::LendEntry(id);
                    }
                    ui.close();
                }
                if ui.button("Return Current Entry").clicked() {
                    if let Some(id) = self.current_entry {
                        self.return_entry(id);
                    }
                    ui.close();
                }
                if ui.button("Borrowers…").clicked() {
                    self.dialog = Dialog::Borrowers;
                    ui.close();
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("Settings…").clicked() {
                    self.settings_buf.clear();
                    self.dialog = Dialog::Settings;
                    ui.close();
                }
                if ui.button("About").clicked() {
                    self.dialog = Dialog::About;
                    ui.close();
                }
            });

            // quick-search field
            ui.with_layout(egui::Layout::right_to_left(egui::Align::RIGHT), |ui| {
                let mut q = self.filter_text.clone();
                ui.add(egui::TextEdit::singleline(&mut q).hint_text("Find… (Ctrl-F)"));
                if q != self.filter_text {
                    self.filter_text = q;
                }
                if ui.button("×").clicked() {
                    self.filter_text.clear();
                }
            });
        });
    }

    fn draw_groups(&mut self, ui: &mut egui::Ui) {
        ui.heading("Groups");
        ui.separator();
        // choose the grouping field
        let groupable: Vec<String> = self
            .doc
            .collection
            .fields
            .iter()
            .filter(|f| f.borrow().allows_grouped())
            .map(|f| f.borrow().name.clone())
            .collect();
        ui.horizontal(|ui| {
            ui.label("Group by:");
            egui::ComboBox::from_id_salt("groupfield")
                .selected_text(if self.group_field.is_empty() {
                    "—".to_string()
                } else {
                    self.group_field.clone()
                })
                .show_ui(ui, |ui| {
                    for name in groupable {
                        ui.selectable_value(&mut self.group_field, name.clone(), name);
                    }
                });
        });
        ui.separator();

        if self.group_field.is_empty() {
            ui.label(format!("All Entries ({})", self.doc.entry_count()));
            return;
        }

        let groups = self.doc.collection.group_by_field(&self.group_field);
        let total = self.doc.entry_count();
        ui.collapsing(format!("All Entries ({})", total), |ui| {
            ui.label("…");
        });
        for (gname, entries) in groups {
            let header = format!("{} ({})", gname, entries.len());
            ui.collapsing(header, |ui| {
                for e in &entries {
                    let title = e.borrow().field("title");
                    if ui.selectable_label(false, title).clicked() {
                        self.current_entry = Some(e.borrow().id);
                    }
                }
            });
        }
    }

    fn draw_entries(&mut self, ui: &mut egui::Ui) {
        if self.doc.collection.entries.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    ui.heading("No entries");
                    ui.label("Create one from Collection → New Entry…");
                })
            });
            return;
        }
        if self.view_icons {
            self.draw_icon_view(ui);
            return;
        }
        // which columns to show: title + up to 3 more
        let names: Vec<String> = self.doc.collection.field_names();
        let extra: Vec<String> = names
            .iter()
            .filter(|n| **n != "title" && n != &"cdate" && n != &"mdate" && n != &"loaned")
            .cloned()
            .take(3)
            .collect();

        let list = self.sorted_visible();
        egui::ScrollArea::vertical().show_rows(
            ui,
            ui.text_style_height(&egui::TextStyle::Body),
            list.len(),
            |ui, range| {
                egui::Grid::new("entries")
                    .striped(true)
                    .num_columns(extra.len() + 1)
                    .show(ui, |ui| {
                        // header
                        if ui.selectable_label(false, "Title").clicked() {
                            self.sort_col = "title".into();
                            self.sort_asc = if self.sort_col == "title" {
                                !self.sort_asc
                            } else {
                                true
                            };
                        }
                        for c in &extra {
                            if ui.selectable_label(false, c.as_str()).clicked() {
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
            },
        );
        // keyboard: delete
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) && !self.selected.is_empty() {
            self.dialog = Dialog::ConfirmDelete;
        }
    }

    fn draw_details(&mut self, ui: &mut egui::Ui) {
        ui.heading("Details");
        ui.separator();
        let id = match self.current_entry {
            Some(id) => id,
            None => {
                ui.label("Select an entry to see its details.");
                return;
            }
        };
        let e = match self.doc.collection.entries.iter().find(|e| e.borrow().id == id) {
            Some(e) => e.clone(),
            None => {
                ui.label("Entry no longer exists.");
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
                    ui.label("(image not available)");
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
            ui.label(format!("Created: {}", c));
        }
        if let Some(m) = mdate {
            ui.label(format!("Modified: {}", m));
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Edit…").clicked() {
                self.begin_edit(id);
            }
            if ui.button("Lend…").clicked() {
                self.dialog = Dialog::LendEntry(id);
            }
            if ui.button("Return").clicked() {
                self.return_entry(id);
            }
        });
    }

    /// Open the entry editor for an id (0 = new).
    pub fn begin_edit(&mut self, id: crate::data::entry::EntryId) {
        self.edit_id = id;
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
        match self.dialog.clone() {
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
        egui::Window::new("New Collection")
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("Choose a collection type:");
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
                        let icon_name =
                            crate::icons::icon_for_collection(t.to_int());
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
        egui::Window::new("About Tellico+")
            .open(&mut open)
            .show(ctx, |ui| {
                if let Some(logo) = self.logo() {
                    let size = logo.size_vec2();
                    let scale = (80.0 / size.x).min(1.0);
                    ui.image(egui::load::SizedTexture::new(logo.id(), size * scale));
                }
                ui.heading("Tellico+");
                ui.label("Collection management software, free and simple.");
                ui.label("Rust + egui port of the KDE Tellico application.");
                ui.separator();
                ui.label("Version 1.0.0");
                ui.label("Original: Copyright 2001 Robby Stephenson");
                ui.label("Rust port: evpix, 2026");
                ui.separator();
                ui.label("License: GNU GPL v2 or later");
                if ui.button("Close").clicked() {
                    self.dialog = Dialog::None;
                }
            });
        if !open {
            self.dialog = Dialog::None;
        }
    }

    fn dialog_confirm_delete(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let n = self.selected.len();
        let mut do_delete = false;
        egui::Window::new("Delete entries")
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(format!("Delete {} selected entries?", n));
                ui.horizontal(|ui| {
                    if ui.button("Delete").clicked() {
                        do_delete = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.dialog = Dialog::None;
                    }
                });
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_delete {
            self.delete_selected();
            self.dialog = Dialog::None;
        }
    }

    fn dialog_edit_entry(&mut self, ctx: &egui::Context, id: crate::data::entry::EntryId) {
        let mut open = true;
        let mut do_save = false;
        let mut do_delete = false;
        egui::Window::new(if id == 0 { "New Entry" } else { "Edit Entry" })
            .open(&mut open)
            .default_width(420.0)
            .show(ctx, |ui| {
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
                        ui.label(egui::RichText::new(fb.title.clone()).strong());
                        match fb.field_type {
                            FieldType::Para => {
                                ui.text_edit_multiline(&mut self.edit_buf[idx].1);
                            }
                            FieldType::Choice => {
                                let allowed = fb.allowed.clone();
                                if allowed.is_empty() {
                                    ui.text_edit_singleline(&mut self.edit_buf[idx].1);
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
                                // link: url::title (LinkFieldWidget)
                                let parts: Vec<&str> =
                                    self.edit_buf[idx].1.splitn(2, "::").collect();
                                let mut url = parts.first().map(|s| s.to_string()).unwrap_or_default();
                                let mut title = parts.get(1).map(|s| s.to_string()).unwrap_or_default();
                                ui.horizontal(|ui| {
                                    ui.text_edit_singleline(&mut url);
                                    ui.text_edit_singleline(&mut title);
                                });
                                self.edit_buf[idx].1 = if title.is_empty() {
                                    url
                                } else {
                                    format!("{}::{}", url, title)
                                };
                                ui.label("(url :: title)");
                            }
                            _ => {
                                ui.text_edit_singleline(&mut self.edit_buf[idx].1);
                            }
                        }
                        ui.spacing();
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        do_save = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.dialog = Dialog::None;
                    }
                    if id != 0 && ui.button("Delete").clicked() {
                        do_delete = true;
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

    fn dialog_lend(&mut self, ctx: &egui::Context, id: i64) {
        let mut open = true;
        let mut do_lend = false;
        egui::Window::new("Lend entry")
            .open(&mut open)
            .show(ctx, |ui| {
                let e = self
                    .doc
                    .collection
                    .entries
                    .iter()
                    .find(|e| e.borrow().id == id);
                let title = e.map(|e| e.borrow().field("title")).unwrap_or_default();
                ui.label(format!("Lend “{}” to:", title));
                ui.text_edit_singleline(&mut self.lend_borrower);
                ui.label("Due date (optional, yyyy-mm-dd):");
                ui.text_edit_singleline(&mut self.lend_due);
                ui.horizontal(|ui| {
                    if ui.button("Lend").clicked() {
                        do_lend = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.dialog = Dialog::None;
                    }
                });
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_lend {
            self.lend_entry(id, &self.lend_borrower.clone(), &self.lend_due.clone());
            self.lend_borrower.clear();
            self.lend_due.clear();
            self.dialog = Dialog::None;
        }
    }

    fn dialog_borrowers(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new("Borrowers")
            .open(&mut open)
            .default_width(360.0)
            .show(ctx, |ui| {
                if self.doc.collection.borrowers.is_empty() {
                    ui.label("No borrowers — lend an entry first.");
                } else {
                    egui::Grid::new("borrowers").striped(true).show(ui, |ui| {
                        ui.strong("Borrower");
                        ui.strong("Entry");
                        ui.strong("Loan date");
                        ui.strong("Due date");
                        ui.end_row();
                        for b in &self.doc.collection.borrowers {
                            for l in &b.loans {
                                ui.label(&b.name);
                                let title = self
                                    .doc
                                    .collection
                                    .entries
                                    .iter()
                                    .find(|e| e.borrow().id == l.entry_id)
                                    .map(|e| e.borrow().field("title"))
                                    .unwrap_or_else(|| format!("#{}", l.entry_id));
                                ui.label(title);
                                ui.label(&l.loan_date);
                                ui.label(if l.due_date.is_empty() {
                                    "—"
                                } else {
                                    &l.due_date
                                });
                                ui.end_row();
                            }
                        }
                    });
                }
                ui.separator();
                if ui.button("Close").clicked() {
                    self.dialog = Dialog::None;
                }
            });
        if !open {
            self.dialog = Dialog::None;
        }
    }

    fn dialog_fields(&mut self, ctx: &egui::Context) {
        // CollectionFieldsDialog port: edit titles/categories/allowed
        // values, add/delete fields, reorder. Field names and types
        // stay fixed (matching fields with data already stored).
        let mut open = true;
        let mut do_add = false;
        let mut do_delete: Option<usize> = None;
        let mut do_up: Option<usize> = None;
        let mut do_down: Option<usize> = None;
        let mut do_apply = false;
        egui::Window::new("Collection Fields")
            .open(&mut open)
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.label("Field structure of this collection:");
                ui.separator();
                let field_count = self.doc.collection.fields.len();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for i in 0..field_count {
                        let fname = self.doc.collection.fields[i].borrow().name.clone();
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(fname.clone()).strong());
                            ui.separator();
                            // edit title
                            let fdef = self.doc.collection.fields[i].clone();
                            let mut fb = fdef.borrow().clone();
                            ui.label("Title:");
                            ui.text_edit_singleline(&mut fb.title);
                            ui.label("Category:");
                            ui.text_edit_singleline(&mut fb.category);
                            // allowed values for choice fields
                            if fb.field_type == FieldType::Choice {
                                ui.label("Values:");
                                let mut allowed = fb.allowed.join("; ");
                                ui.text_edit_singleline(&mut allowed);
                                fb.allowed = allowed
                                    .split(';')
                                    .map(|s| s.trim().to_string())
                                    .filter(|s| !s.is_empty())
                                    .collect();
                            }
                            if fb.field_type == FieldType::Table || fb.field_type == FieldType::Table2 {
                                let mut cols = fb.property("columns").cloned().unwrap_or_default();
                                ui.label("Cols:");
                                ui.text_edit_singleline(&mut cols);
                                if cols.chars().all(|c| c.is_ascii_digit()) && !cols.is_empty() {
                                    fb.set_property("columns", &cols);
                                }
                            }
                            // write back
                            *self.doc.collection.fields[i].borrow_mut() = fb;
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("−").clicked() {
                                    do_delete = Some(i);
                                }
                                if i > 0 && ui.button("↑").clicked() {
                                    do_up = Some(i);
                                }
                                if i + 1 < field_count && ui.button("↓").clicked() {
                                    do_down = Some(i);
                                }
                            });
                        });
                        ui.separator();
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("+ Add field…").clicked() {
                        do_add = true;
                    }
                    if ui.button("Apply").clicked() {
                        do_apply = true;
                    }
                });
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if let Some(i) = do_delete {
            // like the C++ removeField: refuse to remove mandatory fields
            let name = self.doc.collection.fields[i].borrow().name.clone();
            if ["title", "cdate", "mdate"].contains(&name.as_str()) {
                self.status = format!("Field '{}' can't be removed.", name);
            } else {
                self.doc.collection.fields.remove(i);
                self.doc.dirty = true;
                self.status = format!("Field '{}' removed.", name);
            }
        }
        if let Some(i) = do_up {
            if i > 0 {
                self.doc.collection.fields.swap(i, i - 1);
                self.doc.dirty = true;
            }
        }
        if let Some(i) = do_down {
            if i + 1 < self.doc.collection.fields.len() {
                self.doc.collection.fields.swap(i, i + 1);
                self.doc.dirty = true;
            }
        }
        if do_add {
            self.dialog = Dialog::AddField;
        }
        if do_apply {
            self.doc.dirty = true;
            self.status = "Field structure updated.".into();
        }
    }

    /// AddField dialog (like the C++ AddFieldDialog): name/title/type/
    /// category/allowed/default, then insert into the collection.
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
                                    egui::Color32::from_rgb(54, 105, 170)
                                } else {
                                    egui::Color32::from_gray(40)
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

    /// Print preview dialog (printhandler.cpp): choose grouped and
    /// column headers, export to PDF.
    fn dialog_print(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_pdf = false;
        egui::Window::new("Print")
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("Print the collection as a PDF report:");
                ui.separator();
                ui.checkbox(&mut self.print_grouped, "Grouped by the first groupable field");
                ui.checkbox(&mut self.print_headers, "Print field headers");
                ui.separator();
                if ui.button("Save as PDF…").clicked() {
                    do_pdf = true;
                }
                if ui.button("Cancel").clicked() {
                    self.dialog = Dialog::None;
                }
            });
        if !open {
            self.dialog = Dialog::None;
        }
        if do_pdf {
            let path = rfd::FileDialog::new()
                .set_title("Print to PDF")
                .add_filter("PDF", &["pdf"])
                .save_file();
            if let Some(p) = path {
                match crate::print::export_pdf(
                    &self.doc,
                    &p,
                    self.print_grouped,
                    self.print_headers,
                ) {
                    Ok(n) => self.status = format!("Printed {} pages to {}.", n, p.display()),
                    Err(e) => self.status = format!("Print failed: {}", e),
                }
            }
            self.dialog = Dialog::None;
        }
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
        crate::data::field::FieldType::Line => "Line".into(),
        crate::data::field::FieldType::Para => "Paragraph".into(),
        crate::data::field::FieldType::Choice => "Choice".into(),
        crate::data::field::FieldType::Bool => "Yes/No".into(),
        crate::data::field::FieldType::Number => "Number".into(),
        crate::data::field::FieldType::Url => "URL".into(),
        crate::data::field::FieldType::Table2 => "Table".into(),
        crate::data::field::FieldType::Image => "Image".into(),
        crate::data::field::FieldType::Date => "Date".into(),
        crate::data::field::FieldType::Rating => "Rating".into(),
        crate::data::field::FieldType::Link => "Link".into(),
        _ => "Line".into(),
    }
}
