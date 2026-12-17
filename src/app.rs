// SPDX-License-Identifier: GPL-2.0-or-later
//! The main application state — port of MainWindow + Controller + Document.
//! Immediate-mode UI on egui.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use eframe::egui;

use crate::data::collection::{Collection, CollectionType};
use crate::data::document::Document;
use crate::data::entry::{Entry, EntryId};
use crate::data::loan::Borrower;
use crate::exporters::csv;

/// Which dialog is open (only one at a time).
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    None,
    NewCollection,
    About,
    ConfirmDelete,
    /// edit entry; 0 = new entry
    EditEntry(EntryId),
    /// lend an entry
    LendEntry(EntryId),
    /// list of borrowers/loans
    Borrowers,
    /// collection fields viewer
    Fields,
    /// add a new field (AddFieldDialog)
    AddField,
    /// print preview (PDF export)
    Print,
    /// filter dialog (saved filters / quick filter builder)
    Filter,
    /// chart reports
    Report,
    /// close the program with unsaved changes: save / discard / cancel
    ConfirmClose,
    /// export dialog
    Export,
    /// import dialog
    Import,
    /// merge selected entries
    Merge,
    /// settings (API keys, options)
    Settings,
}

/// Undo history entry: snapshot of the collection.
struct UndoItem {
    label: String,
    coll: Collection,
}

pub struct TellicoApp {
    pub doc: Document,
    pub dialog: Dialog,
    /// additional dialogs open at the same time (shown side by side,
    /// not replacing the primary one)
    pub dialog_extra: Vec<Dialog>,
    /// cascade slot handed to the next dialog window
    pub dialog_slot: usize,
    /// z-order of the open dialog windows: the LAST one is drawn on
    /// top; clicking a window's title bar moves it to the top
    pub dialog_z: Vec<Dialog>,
    /// id of the dialog the unsaved-changes warning is about
    pub warn_close: Option<Dialog>,
    /// snapshot of the collection fields taken when Поля коллекции
    /// opened (for the unsaved-changes check)
    pub fields_snapshot: Vec<String>,
    /// snapshot of the edited entry's buffers taken when the editor
    /// opened (for the unsaved-changes check)
    pub edit_snapshot: Vec<(String, String)>,
    /// after answering the unsaved warning, open a blank new-entry editor
    pub warn_new_after: bool,
    /// after answering the unsaved warning, open this dialog
    pub warn_open_after: Option<Dialog>,
    /// pending TELLICO_SHOT mode (applied after the window settles)
    pub shot_mode: String,
    /// frames drawn (to defer test dialogs until the window is sized)
    pub frame_count: u32,
    /// color emoji rendered from the SYSTEM emoji font (swash,
    /// CBDT/COLR like GTK/Qt), cached by character
    pub emoji_cache: crate::emoji::EmojiCache,
    /// a native file dialog running on a background thread (never
    /// blocks the UI thread — see src/filedlg.rs)
    pub file_dialog: Option<crate::filedlg::PendingFileDialog>,
    /// the egui context of the last frame (for background threads)
    pub last_ctx: Option<eframe::egui::Context>,
    /// the row anchor of the last plain click (for Shift ranges)
    pub selection_anchor: Option<usize>,
    /// keyboard modifiers of the current frame (read in select_entry)
    pub modifiers_now: egui::Modifiers,
    /// position of the Поля коллекции window (its cascade slot), used
    /// to place the Add Field dialog beside it, not inside it
    pub fields_dlg_pos: Option<egui::Pos2>,
    /// the real rect of the «Поля коллекции» window (captured every
    /// frame) — child dialogs (Добавить поле) follow it
    pub fields_dlg_rect: Option<egui::Rect>,
    /// entries currently selected in the list (ids)
    pub selected: HashSet<EntryId>,
    /// entry shown in the details pane
    pub current_entry: Option<EntryId>,
    /// live filter text
    pub filter_text: String,
    /// the uncommitted text of the quick-search box (applied to
    /// filter_text only by the Поиск button)
    pub filter_draft: String,
    /// field used for grouping in the left pane
    pub group_field: String,
    /// Ctrl+A was intercepted in raw_input_hook (the bare main
    /// window) — select all entries in the next ui() pass
    pub select_all_pending: bool,
    /// set when the user confirmed closing despite unsaved changes
    /// («Закрыть без сохранения» in the close dialog)
    pub close_confirmed: bool,
    /// The right-click «Копировать» menu of a field value in the
    /// details view: (field name, value, menu anchor position)
    pub copy_menu: Option<(String, String, egui::Pos2)>,
    /// Where the right-click column-visibility menu of the entry
    /// table was opened (None = closed)
    pub table_menu_pos: Option<egui::Pos2>,
    /// Measured widths of the four toolbar groups from the last
    /// frame. The wrap planning uses them so groups that FIT in one
    /// row are actually laid out in one row (the static text-width
    /// estimates were too conservative — groups wrapped with a large
    /// gap left over).
    pub toolbar_gw: [f32; 4],
    /// undo/redo stacks
    undo: Vec<UndoItem>,
    redo: Vec<UndoItem>,
    /// error/status message
    pub status: String,
    /// loaded logo as an egui texture
    logo_texture: Option<egui::TextureHandle>,
    /// cached cover textures by image id
    cover_textures: std::collections::HashMap<String, egui::TextureHandle>,
    /// embedded icon textures (icons.rs registry)
    pub icon_cache: crate::icons::IconCache,
    /// recent files
    pub recent_files: Vec<PathBuf>,
    /// entry edit buffer: field name -> value
    pub edit_buf: Vec<(String, String)>,
    /// table cell edit buffers (field-row-col -> text)
    pub table_bufs: Vec<(String, String)>,
    /// edit id (0 = new)
    pub edit_id: EntryId,
    /// lend buffer: borrower name
    pub lend_borrower: String,
    pub lend_due: String,
    /// fields viewer rows: (name, title, category, type, flags, allowed)
    pub field_editor: Vec<(String, String, String, i64, u64, String)>,
    /// selected field name in the Поля коллекции dialog
    pub field_sel: Option<String>,
    /// selected row in the entry-links editor (LinkFieldWidget)
    pub link_sel_row: Option<usize>,
    /// whether the "add link" entry picker is open
    pub link_pick_open: bool,
    /// live search query of the "Добавить связь" entry picker
    pub link_pick_query: String,
    /// id chosen in the link picker, applied to the open Link editor
    pub link_field_add_id: Option<i64>,
    /// name of the Link field whose editor is open (picker target)
    pub link_edit_field: Option<String>,
    /// pre-save link values of the edited entry: (entry id, field, ids)
    pub last_link_snapshot: Vec<(EntryId, String, Vec<i64>)>,

    /// add-field dialog buffer: (name, title, type int, category,
    /// allowed, default)
    pub new_field_name: Option<(String, String, i64, String, String, String)>,
    /// view mode: false = table, true = icon grid (entryiconview)
    pub view_icons: bool,
    /// print options from the print dialog
    pub print_grouped: bool,
    pub print_headers: bool,
    /// sort column and direction
    pub sort_col: String,
    pub sort_asc: bool,
    // ---- filter dialog state (filterdialog.cpp) ----
    /// saved/quick filter rules: (field, function label, pattern)
    pub filter_rules: Vec<(String, String, String)>,
    /// filter match mode: all/any
    pub filter_match_all: bool,
    /// the active named filter from the collection
    pub active_filter: Option<String>,
    // ---- report dialog state (reportdialog.cpp) ----
    pub report_kind: crate::charts::ReportType,
    pub report_field: String,
    // ---- export dialog state ----
    pub export_format: String,
    // ---- import dialog state ----
    pub import_format: String,
    // ---- settings ----
}

impl TellicoApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> TellicoApp {
        // Breeze Dark like the KDE original (screenshots)
        crate::breeze::apply(&cc.egui_ctx);
        // Labels are NOT text-selectable: egui 0.38's label selection
        // turns the mouse cursor into a text beam over links (a link
        // must show the pointing hand) and Ctrl+A with a label
        // focused selects huge label text into the X11 PRIMARY
        // selection — a freeze suspect on desktops with clipboard
        // managers. Text fields keep their own selection/copy.
        cc.egui_ctx.all_styles_mut(|s| {
            s.interaction.selectable_labels = false;
        });
        // preload the logo
        let logo_texture = load_logo(&cc.egui_ctx);
        let mut app = TellicoApp {
            doc: Document::new(CollectionType::Base),
            dialog: Dialog::None,
            dialog_extra: Vec::new(),
            dialog_slot: 0,
            dialog_z: Vec::new(),
            warn_close: None,
            fields_snapshot: Vec::new(),
            edit_snapshot: Vec::new(),
            warn_new_after: false,
            warn_open_after: None,
            shot_mode: String::new(),
            frame_count: 0,
            emoji_cache: crate::emoji::EmojiCache::new(),
            file_dialog: None,
            last_ctx: None,
            selection_anchor: None,
            modifiers_now: egui::Modifiers::default(),
            fields_dlg_pos: None,
            fields_dlg_rect: None,
            selected: HashSet::new(),
            current_entry: None,
            filter_text: String::new(),
            filter_draft: String::new(),
            group_field: String::new(),
            toolbar_gw: [0.0; 4],
            copy_menu: None,
            table_menu_pos: None,
            select_all_pending: false,
            close_confirmed: false,
            undo: Vec::new(),
            redo: Vec::new(),
            status: String::from("Готово."),
            logo_texture,
            cover_textures: std::collections::HashMap::new(),
            icon_cache: crate::icons::IconCache::default(),
            recent_files: Vec::new(),
            edit_buf: Vec::new(),
            table_bufs: Vec::new(),
            edit_id: 0,
            lend_borrower: String::new(),
            lend_due: String::new(),
            field_editor: Vec::new(),
            field_sel: None,
            link_sel_row: None,
            link_pick_open: false,
            link_pick_query: String::new(),
            link_field_add_id: None,
            link_edit_field: None,
            last_link_snapshot: Vec::new(),

            new_field_name: None,
            view_icons: false,
            print_grouped: true,
            print_headers: true,
            sort_col: "title".into(),
            sort_asc: true,
            filter_rules: Vec::new(),
            filter_match_all: true,
            active_filter: None,
            report_kind: crate::charts::ReportType::GroupSummary,
            report_field: String::new(),
            export_format: "CSV".into(),
            import_format: "CSV".into(),
        };
        // group by the first groupable field
        app.pick_default_group_field();
        app
    }

    /// Snapshot the entry's link values before editing (LinkSync needs
    /// the pre-edit state to compute the delta).
    pub fn snapshot_links(&mut self, id: EntryId) {
        self.last_link_snapshot.clear();
        if id == 0 {
            return;
        }
        if let Some(e) = self
            .doc
            .collection
            .entries
            .iter()
            .find(|e| e.borrow().id == id)
        {
            for f in &self.doc.collection.fields {
                if f.borrow().field_type == crate::data::field::FieldType::Link {
                    let name = f.borrow().name.clone();
                    let ids = e.borrow().link_ids(&name);
                    self.last_link_snapshot.push((id, name, ids));
                }
            }
        }
    }

    /// Snapshot the fields structure for the dirty check.
    pub(crate) fn take_fields_snapshot(&mut self) {
        self.fields_snapshot = self.fields_signature();
    }

    /// A comparable signature of the collection fields (name, title,
    /// category, type, flags, allowed — everything the dialog edits).
    pub(crate) fn fields_signature(&self) -> Vec<String> {
        self.doc
            .collection
            .fields
            .iter()
            .map(|f| {
                let fb = f.borrow();
                format!(
                    "{}|{}|{}|{}|{}|{}|{}|{}",
                    fb.name,
                    fb.title,
                    fb.category,
                    fb.field_type.to_int(),
                    fb.flags,
                    fb.allowed.join(";"),
                    // the dialog edits these too — without them in the
                    // signature «Применить» stayed permanently enabled
                    // (or permanently disabled)
                    fb.format.to_int(),
                    fb.default_value,
                )
            })
            .collect()
    }

    /// Open the Поля коллекции dialog prefilled (screenshot/test helper).
    pub fn open_fields_dialog(&mut self) {
        self.take_fields_snapshot();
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
        // through the window manager (like every dialog): push onto
        // dialog_z without raising over windows opened after it (the
        // legacy self.dialog= assignment made sync_dialog_z re-raise
        // Fields above the Add Field window opened right after)
        if !self.dialog_z.contains(&Dialog::Fields) {
            self.dialog_z.push(Dialog::Fields);
        }
    }

    fn pick_default_group_field(&mut self) {
        let gf = self
            .doc
            .collection
            .fields
            .iter()
            .find(|f| f.borrow().allows_grouped())
            .map(|f| f.borrow().name.clone())
            .unwrap_or_default();
        self.group_field = gf;
    }

    /// Snapshot for undo.
    fn push_undo(&mut self, label: &str) {
        let coll = self.snapshot_coll();
        self.undo.push(UndoItem {
            label: label.to_string(),
            coll,
        });
        if self.undo.len() > 50 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.doc.dirty = true;
    }

    pub fn undo(&mut self) {
        if let Some(item) = self.undo.pop() {
            let redo_snap = self.snapshot_coll();
            self.doc.collection = item.coll;
            self.redo.push(UndoItem {
                label: item.label.clone(),
                coll: redo_snap,
            });
            self.status = format!("Undo: {}", item.label);
            self.doc.dirty = true;
        }
    }

    pub fn redo(&mut self) {
        if let Some(item) = self.redo.pop() {
            let undo_snap = self.snapshot_coll();
            self.doc.collection = item.coll;
            self.undo.push(UndoItem {
                label: item.label,
                coll: undo_snap,
            });
            self.status = "Redo".into();
            self.doc.dirty = true;
        }
    }

    fn snapshot_coll(&self) -> Collection {
        let mut coll = Collection::new(self.doc.collection.coll_type);
        coll.title = self.doc.collection.title.clone();
        coll.entry_title = self.doc.collection.entry_title.clone();
        coll.next_id = self.doc.collection.next_id;
        for f in &self.doc.collection.fields {
            coll.fields.push(Rc::new(RefCell::new(f.borrow().clone())));
        }
        for e in &self.doc.collection.entries {
            let snap = e.borrow().clone();
            coll.entries.push(Rc::new(RefCell::new(snap)));
        }
        coll.bibtex_preamble = self.doc.collection.bibtex_preamble.clone();
        coll.macros = self.doc.collection.macros.clone();
        coll.borrowers = self.doc.collection.borrowers.clone();
        coll.filters = self.doc.collection.filters.clone();
        coll
    }

    // ---------- operations on the document ----------

    pub fn new_collection(&mut self, t: CollectionType) {
        self.doc = Document::new(t);
        self.selected.clear();
        self.current_entry = None;
        self.undo.clear();
        self.redo.clear();
        self.pick_default_group_field();
        self.cover_textures.clear();
        self.status = crate::i18n::tf("Создана коллекция «{}».", &[&t.title()]);
    }

    pub fn open_file(&mut self, path: &std::path::Path) {
        match Document::load(path) {
            Ok(doc) => {
                self.status = format!(
                    "Opened {} — {} entries.",
                    path.display(),
                    doc.entry_count()
                );
                self.doc = doc;
                // the auto-managed cdate/mdate always sit at the very
                // END of the field list, whatever order an older file
                // carried them in
                self.doc.collection.pin_system_fields_to_end();
                self.selected.clear();
                // NOTHING is selected after a load: the details
                // panel stays hidden until the user CLICKS one of
                // the entries
                self.current_entry = None;
                self.recent_files.insert(0, path.to_path_buf());
                self.recent_files.truncate(6);
                self.undo.clear();
                self.redo.clear();
                self.pick_default_group_field();
                self.cover_textures.clear();
            }
            Err(e) => self.status = crate::i18n::tf("Не удалось открыть: {}", &[&e]),
        }
    }

    /// Save to the current file, or ask for a path via a native dialog.
    /// The dialog runs on a background thread (the old synchronous
    /// rfd call froze the whole program).
    pub fn save_file(&mut self, ask: bool) {
        if ask || self.doc.filename.is_none() {
            self.request_file_dialog(
                crate::filedlg::FileDialogRequest::SaveCollectionAs {
                    file_name: self
                        .doc
                        .filename
                        .as_ref()
                        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())),
                },
            );
        } else if let Some(p) = self.doc.filename.clone() {
            self.save_to_path(&p);
        }
    }

    /// Write the collection to `path` and update the recent list.
    pub fn save_to_path(&mut self, p: &std::path::Path) {
        match self.doc.save(p) {
            Ok(()) => {
                self.status = crate::i18n::tf("Сохранено: {}", &[&p.display()]);
                self.recent_files.insert(0, p.to_path_buf());
                self.recent_files.truncate(6);
            }
            Err(e) => self.status = crate::i18n::tf("Ошибка сохранения: {}", &[&e]),
        }
    }

    /// Open a native file dialog on a background thread (no-op when
    /// one already runs). The result is handled by
    /// [`Self::poll_file_dialog`].
    pub fn request_file_dialog(
        &mut self,
        request: crate::filedlg::FileDialogRequest,
    ) {
        if self.file_dialog.is_some() {
            // one dialog at a time — ignore extra triggers
            return;
        }
        self.file_dialog = Some(crate::filedlg::spawn(&self.ui_ctx_for_dialogs(), request));
    }

    /// Context clone for spawning a background thread. The context is
    /// refreshed every frame in draw().
    fn ui_ctx_for_dialogs(&self) -> eframe::egui::Context {
        self.last_ctx
            .clone()
            .expect("draw() has run at least once")
    }

    /// Apply the finished background file dialog (if any). Called
    /// once per frame before the UI is drawn.
    pub fn poll_file_dialog(&mut self) {
        let (request, outcome) = match &self.file_dialog {
            Some(pd) => (pd.request.clone(), pd.poll()),
            None => return,
        };
        if let Some(picked) = outcome {
            self.file_dialog = None;
            if let Some(p) = picked {
                self.apply_file_pick(&request, &p);
            }
        }
    }

    fn apply_file_pick(
        &mut self,
        request: &crate::filedlg::FileDialogRequest,
        p: &std::path::Path,
    ) {
        use crate::filedlg::FileDialogRequest as R;
        match request {
            R::OpenCollection => self.open_file(p),
            R::SaveCollectionAs { .. } => self.save_to_path(p),
            R::ExportCollection { format } => {
                // the file name typed in the dialog decides: with NO
                // extension the format's default one is APPENDED on
                // save; with an extension written, the file is saved
                // EXACTLY as written
                let path = crate::filedlg::with_default_extension(p, format);
                self.export_current_format(&path);
                self.close_dialog_now(&Dialog::Export);
            }
            R::ImportFile { .. } | R::ImportDirectory { .. } => {
                self.import_current_format(p);
                self.close_dialog_now(&Dialog::Import);
            }
            R::SavePdf => {
                match crate::print::export_pdf(&self.doc, p, self.print_grouped, self.print_headers)
                {
                    Ok(n) => self.status =
                        crate::i18n::tf("Напечатано {} страниц в {}.", &[&n, &p.display()]),
                    Err(e) => self.status = crate::i18n::tf("Печать не удалась: {}", &[&e]),
                }
                self.close_dialog_now(&Dialog::Print);
            }
            R::PickImage { field } => {
                // load the image into the collection and put its id
                // into the still-open entry editor buffer
                let image_id = format!("img{}", self.doc.images.len() + 1);
                match crate::data::image::Image::from_file(&image_id, p) {
                    Some(img) => {
                        if let Some((_, v)) =
                            self.edit_buf.iter_mut().find(|(n, _)| n == field)
                        {
                            *v = image_id.clone();
                        }
                        self.doc.images.insert(img);
                    }
                    None => {
                        self.status =
                            crate::i18n::tf("Не удалось загрузить изображение: {}", &[&p.display()])
                    }
                }
            }
        }
    }

    /// Create a new entry and return its id (the editor stays open
    /// after saving an add-mode form and switches to the new entry).
    pub fn add_entry(&mut self, values: &[(String, String)]) -> EntryId {
        self.push_undo("Add entry");
        let id = self.doc.collection.next_entry_id();
        let mut e = Entry::new(id);
        for (name, value) in values {
            if !value.is_empty() {
                e.set_field(name, value, false);
            }
        }
        e.cdate = Some(crate::data::entry::today());
        e.mdate = Some(crate::data::entry::today());
        // collect the link ids the new entry carries (for LinkSync)
        let mut link_pairs: Vec<(String, Vec<i64>)> = Vec::new();
        for f in &self.doc.collection.fields {
            if f.borrow().field_type == crate::data::field::FieldType::Link {
                let name = f.borrow().name.clone();
                if let Some((_, v)) = values.iter().find(|(n, _)| *n == name) {
                    let ids: Vec<i64> = v
                        .split(';')
                        .filter_map(|p| p.trim().parse::<i64>().ok())
                        .collect();
                    link_pairs.push((name, ids));
                }
            }
        }
        self.doc.collection.add_entry(e);
        // add back-references on the entries the new entry links to
        self.sync_links_(id, Some(link_pairs));
        // recompute derived field values (derivedvalue.cpp)
        crate::derived::update_derived_values(&mut self.doc.collection, id);
        // a freshly added entry is NOT auto-selected: the details
        // panel appears only after the user clicks an entry
        self.current_entry = None;
        self.status = crate::i18n::tf("Добавлена запись {}.", &[&self.entry_label(id)]);
        id
    }

    pub fn update_entry(&mut self, id: EntryId, values: &[(String, String)]) {
        self.push_undo("Edit entry");
        if let Some(e) = self
            .doc
            .collection
            .entries
            .iter()
            .find(|e| e.borrow().id == id)
        {
            let mut eb = e.borrow_mut();
            for (name, value) in values {
                // empty link values must clear the field too (removing
                // the last link), unlike the no-op for other fields
                let is_link = self
                    .doc
                    .collection
                    .field_by_name(name)
                    .map(|f| f.borrow().field_type == crate::data::field::FieldType::Link)
                    .unwrap_or(false);
                if !value.is_empty() || is_link {
                    eb.set_field(name, value, true);
                }
            }
        }
        // keep entry links symmetric (LinkSync, C++ 69ccad2)
        self.sync_links(id);
        // recompute derived field values (derivedvalue.cpp)
        crate::derived::update_derived_values(&mut self.doc.collection, id);
        self.status = crate::i18n::tf("Обновлена запись {}.", &[&self.entry_label(id)]);
    }

    /// Port of the C++ LinkSync::apply (commit 69ccad2): after an entry
    /// was saved, update the link lists of the entries it points to,
    /// keeping the relation symmetric — removing a link on one entry
    /// removes the back-reference on the other; adding one appends the
    /// back-reference at the end of the other list, preserving order.
    /// `new_ids` overrides the entry's stored value (used from
    /// add_entry before the entry exists in the collection).
    fn sync_links_(&mut self, id: EntryId, new_ids: Option<Vec<(String, Vec<i64>)>>) {
        crate::data::links::apply(
            &mut self.doc.collection,
            id,
            &self.last_link_snapshot,
            new_ids.as_deref(),
        );
    }

    /// Public wrapper used by update_entry.
    pub fn sync_links(&mut self, id: EntryId) {
        self.sync_links_(id, None);
    }

    /// Click-to-select with the standard modifiers, like the C++
    /// QListView: a plain click selects ONE entry (replacing the old
    /// selection — the previous code accumulated selections on every
    /// click), Ctrl+click toggles one entry, Shift+click selects the
    /// range from the last plain click.
    pub fn select_entry(&mut self, id: EntryId, row: usize) {
        let ctrl = self.modifiers_now.ctrl;
        let shift = self.modifiers_now.shift;
        self.current_entry = Some(id);
        if ctrl {
            if self.selected.contains(&id) {
                self.selected.remove(&id);
            } else {
                self.selected.insert(id);
            }
            self.selection_anchor = Some(row);
        } else if shift {
            let anchor = self.selection_anchor.unwrap_or(row);
            let (lo, hi) = if anchor <= row { (anchor, row) } else { (row, anchor) };
            let ids: Vec<EntryId> = self
                .sorted_visible()
                .iter()
                .enumerate()
                .filter(|(i, _)| *i >= lo && *i <= hi)
                .map(|(_, e)| e.borrow().id)
                .collect();
            self.selected.clear();
            self.selected.extend(ids);
        } else {
            self.selected.clear();
            self.selected.insert(id);
            self.selection_anchor = Some(row);
        }
    }

    pub fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo("Delete entries");
        let n = self.selected.len();
        let ids: Vec<EntryId> = self.selected.iter().copied().collect();
        for id in ids {
            // remove back-references to this entry in link fields
            // (C++ removeentries + LinkSync)
            for f in &self.doc.collection.fields {
                if f.borrow().field_type == crate::data::field::FieldType::Link {
                    let fname = f.borrow().name.clone();
                    let holders: Vec<EntryId> = self
                        .doc
                        .collection
                        .entries
                        .iter()
                        .filter(|e| e.borrow().link_ids(&fname).contains(&id))
                        .map(|e| e.borrow().id)
                        .collect();
                    for h in holders {
                        if h == id {
                            continue;
                        }
                        if let Some(e) = self
                            .doc
                            .collection
                            .entries
                            .iter()
                            .find(|e| e.borrow().id == h)
                        {
                            let mut back = e.borrow().link_ids(&fname);
                            back.retain(|b| *b != id);
                            e.borrow_mut().set_link_ids(&fname, &back);
                        }
                    }
                }
            }
            self.doc.collection.remove_entry(id);
            // also remove loans of that entry
            for b in &mut self.doc.collection.borrowers {
                b.remove_loan(id);
            }
        }
        self.selected.clear();
        self.current_entry = None;
        self.status = crate::i18n::tf("Удалено записей: {}.", &[&n]);
    }

    pub fn lend_entry(&mut self, id: EntryId, borrower_name: &str, due: &str) {
        self.push_undo("Lend entry");
        let c = &mut self.doc.collection;
        let name = borrower_name.trim();
        if name.is_empty() {
            return;
        }
        let b = match c.borrowers.iter_mut().find(|b| b.name == name) {
            Some(b) => b,
            None => {
                c.borrowers.push(Borrower::new(name));
                c.borrowers.last_mut().unwrap()
            }
        };
        let mut loan = crate::data::loan::Loan::new(id);
        if !due.trim().is_empty() {
            loan.due_date = due.trim().to_string();
        }
        b.loans.push(loan);
        // mark the loaned field
        if let Some(e) = c.entries.iter().find(|e| e.borrow().id == id) {
            e.borrow_mut().set_field("loaned", "true", false);
        }
        self.status = crate::i18n::tf("Запись {} выдана: {}.", &[&self.entry_label(id), &name]);
    }

    pub fn return_entry(&mut self, id: EntryId) {
        self.push_undo("Return entry");
        let c = &mut self.doc.collection;
        for b in &mut c.borrowers {
            if b.has_entry(id) {
                b.remove_loan(id);
            }
        }
        if let Some(e) = c.entries.iter().find(|e| e.borrow().id == id) {
            e.borrow_mut().set_field("loaned", "false", false);
        }
        self.status = crate::i18n::tf("Запись {} возвращена.", &[&self.entry_label(id)]);
    }

    pub fn export_csv(&mut self) {
        self.request_file_dialog(crate::filedlg::FileDialogRequest::ExportCollection {
            format: "CSV".into(),
        });
    }

    /// Apply the filter-dialog rules to the quick filter view.
    pub fn apply_filter_rules(&mut self) {
        let coll = &self.doc.collection;
        let mut filter = crate::data::filter::Filter::new("");
        filter.match_all = self.filter_match_all;
        for (field, func, pattern) in &self.filter_rules {
            let f = crate::data::filter::FilterFunction::from_str(func);
            filter.rules.push(crate::data::filter::FilterRule {
                field_name: field.clone(),
                function: f,
                pattern: pattern.clone(),
            });
        }
        let _ = coll;
        self.active_filter = Some("custom".into());
        self.status = format!(
            "Filter applied: {} rules ({}).",
            filter.rules.len(),
            if filter.match_all { "all" } else { "any" }
        );
    }

    /// Merge the selected entries.
    pub fn merge_selected(&mut self) {
        let ids: Vec<EntryId> = self.selected.iter().copied().collect();
        match crate::merger::merge_entries(&mut self.doc.collection, &ids) {
            Ok(report) => {
                self.status = format!(
                    "Merged {} entries into #{}: {} fields filled, {} conflicts kept-first.",
                    report.removed,
                    ids[0],
                    report.filled.len(),
                    report.conflicts.len()
                );
                self.selected.clear();
                self.current_entry = Some(ids[0]);
            }
            Err(e) => self.status = crate::i18n::tf("Ошибка объединения: {}", &[&e]),
        }
    }

    /// Cite the selected entries (clipboard).
    /// Export in the format chosen in the export dialog to `p`.
    pub fn export_current_format(&mut self, p: &std::path::Path) {
        let result = match self.export_format.as_str() {
            "CSV" => csv::export_csv(&self.doc, &p).map(|n| format!("{} entries", n)),
            "Bibtex" => {
                let opts = crate::translators::bibtex_export::BibtexOptions {
                    quote_style: if crate::config::get("quote_style") == "quotes" {
                        crate::utils::bibtex::QuoteStyle::Quotes
                    } else {
                        crate::utils::bibtex::QuoteStyle::Braces
                    },
                    expand_macros: crate::config::get_bool("bibtex_expand_macros"),
                    package_url: crate::config::get_bool("bibtex_package_url"),
                    skip_empty_keys: crate::config::get_bool("bibtex_skip_empty"),
                };
                crate::translators::bibtex_export::export_bibtex(&self.doc, &opts)
                    .and_then(|text| write_text(&p, &text).map(|_| "1 file".to_string()))
            }
            "Bibtexml" => crate::translators::bibtexml::export_bibtexml(&self.doc)
                .and_then(|text| write_text(&p, &text).map(|_| "1 file".to_string())),
            "HTML" => crate::translators::html::export_html(
                &self.doc,
                crate::config::get_bool("html_grouped"),
            )
            .and_then(|text| write_text(&p, &text).map(|_| "1 file".to_string())),
            "Text" => crate::translators::text::export_text(
                &self.doc,
                crate::config::get_bool("text_grouped"),
            )
            .and_then(|text| write_text(&p, &text).map(|_| "1 file".to_string())),
            "XML" => crate::xml::write::write_document(&self.doc)
                .and_then(|text| write_text(&p, &text).map(|_| "1 file".to_string())),
            _ => Err(format!("unknown format {}", self.export_format)),
        };
        match result {
            Ok(msg) => self.status = format!("Exported {} to {}.", msg, p.display()),
            Err(e) => self.status = format!("Export failed: {}", e),
        }
    }

    /// Import a file in the format chosen in the import dialog.
    pub fn import_current_format(&mut self, path: &std::path::Path) {
        let result = match self.import_format.as_str() {
            "CSV" => std::fs::read_to_string(path)
                .map_err(|e| format!("could not read {}: {}", path.display(), e))
                .and_then(|text| {
                    let before = self.doc.collection.entry_count();
                    let mut coll = self.doc.collection.clone_shallow();
                    crate::translators::csv_import::import_csv_text(&mut coll, &text)?;
                    let added = coll.entry_count() - before;
                    self.doc.collection = coll;
                    self.doc.dirty = true;
                    Ok(added)
                }),
            "Bibtex" => std::fs::read_to_string(path)
                .map_err(|e| format!("could not read {}: {}", path.display(), e))
                .and_then(|text| {
                    let (coll, macros, preamble) =
                        crate::translators::bibtex_import::import_full(&text);
                    let n = coll.entry_count();
                    self.replace_with_bibtex(coll, macros, preamble);
                    Ok(n)
                }),
            "RIS" => std::fs::read_to_string(path)
                .map_err(|e| format!("could not read {}: {}", path.display(), e))
                .and_then(|text| {
                    let coll = crate::translators::ris::import_ris(&text)?;
                    let n = coll.entry_count();
                    self.replace_with_bibtex(coll, Vec::new(), String::new());
                    Ok(n)
                }),
            "Alexandria (library dir)" => match crate::translators::alexandria::import_alexandria(path) {
                Ok((coll, images)) => {
                    self.push_undo("Import Alexandria library");
                    let n = coll.entry_count();
                    self.doc.collection = coll;
                    for img in images.iter() {
                        let id = img.id.clone();
                        self.doc.images.insert(crate::data::image::Image {
                            id: id,
                            format: img.format.clone(),
                            width: img.width,
                            height: img.height,
                            data: img.data.clone(),
                        });
                    }
                    self.doc.dirty = true;
                    self.pick_default_group_field();
                    Ok(n)
                }
                Err(e) => Err(e),
            },
            "Audio files (MP3 dir)" => match crate::translators::audiofile::import_audio_files(
                path,
                &crate::translators::audiofile::AudioOptions::default(),
            ) {
                Ok(coll) => {
                    self.push_undo("Import audio files");
                    let n = coll.entry_count();
                    self.doc.collection = coll;
                    self.doc.dirty = true;
                    self.pick_default_group_field();
                    Ok(n)
                }
                Err(e) => Err(e),
            },
            "CIW (Web of Science)" => match crate::translators::ciw::import_file(path) {
                Ok(coll) => {
                    self.push_undo("Import CIW");
                    let n = coll.entry_count();
                    self.doc.collection = coll;
                    self.doc.dirty = true;
                    self.pick_default_group_field();
                    Ok(n)
                }
                Err(e) => Err(e),
            },
            "Tellico" => {
                self.open_file(path);
                Ok(0)
            }
            _ => Err(format!("unknown format {}", self.import_format)),
        };
        if self.import_format != "Tellico" {
            match result {
                Ok(n) => {
                    self.status = format!("Imported {} entries from {}.", n, path.display())
                }
                Err(e) => self.status = format!("Import failed: {}", e),
            }
        }
    }

    /// Swap the current collection for an imported bibliography.
    fn replace_with_bibtex(&mut self, coll: Collection, macros: Vec<(String, String)>, preamble: String) {
        self.push_undo("Import bibliography");
        self.doc.collection = coll;
        self.doc.collection.macros = macros;
        self.doc.collection.bibtex_preamble = preamble;
        self.doc.dirty = true;
        self.pick_default_group_field();
    }

    /// Save a setting from the settings dialog.
    pub fn save_setting(&mut self, key: &str, value: &str) {
        crate::config::set(key, value);
        self.status = format!("Setting {} saved.", key);
    }

    // ---------- view helpers ----------

    /// Entries after applying the live text filter.
    /// "#id «title»" — how a record is named in the status bar.
    pub fn entry_label(&self, id: EntryId) -> String {
        self.doc
            .collection
            .entries
            .iter()
            .find(|e| e.borrow().id == id)
            .map(|e| format!("#{} «{}»", id, e.borrow().field("title")))
            .unwrap_or_else(|| format!("#{}", id))
    }

    pub fn visible_entries(&self) -> Vec<Rc<RefCell<Entry>>> {
        let q = self.filter_text.trim().to_lowercase();
        if q.is_empty() {
            return self.doc.collection.entries.clone();
        }
        self.doc
            .collection
            .entries
            .iter()
            .filter(|e| {
                let eb = e.borrow();
                eb.fields.values().any(|v| v.to_lowercase().contains(&q))
            })
            .cloned()
            .collect()
    }

    /// Sorted list of visible entries.
    pub fn sorted_visible(&self) -> Vec<Rc<RefCell<Entry>>> {
        let mut list = self.visible_entries();
        let sort_col = self.sort_col.clone();
        let asc = self.sort_asc;
        if sort_col == "title" {
            list.sort_by(|a, b| {
                let ka = crate::data::field_format::sort_key_title(&a.borrow().field("title"));
                let kb = crate::data::field_format::sort_key_title(&b.borrow().field("title"));
                ka.cmp(&kb).then(a.borrow().id.cmp(&b.borrow().id))
            });
        } else {
            list.sort_by(|a, b| {
                let va = a.borrow().field(&sort_col);
                let vb = b.borrow().field(&sort_col);
                va.cmp(&vb).then(a.borrow().id.cmp(&b.borrow().id))
            });
        }
        if !asc {
            list.reverse();
        }
        list
    }

    /// Cover texture for an image id, loading once.
    pub fn cover_texture(
        &mut self,
        ctx: &egui::Context,
        image_id: &str,
    ) -> Option<egui::TextureHandle> {
        if image_id.is_empty() {
            return None;
        }
        if let Some(t) = self.cover_textures.get(image_id) {
            return Some(t.clone());
        }
        let img = self.doc.images.get(image_id)?;
        // decode via the image crate (png/jpeg/gif/bmp)
        let decoded = image::load_from_memory(&img.data).ok()?;
        let rgba = decoded.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        let color = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw());
        let handle = ctx.load_texture(image_id, color, egui::TextureOptions::default());
        self.cover_textures
            .insert(image_id.to_string(), handle.clone());
        Some(handle)
    }

    pub fn logo(&self) -> Option<&egui::TextureHandle> {
        self.logo_texture.as_ref()
    }
}

fn write_text(path: &std::path::Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text.as_bytes())
        .map_err(|e| format!("could not write {}: {}", path.display(), e))
}

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    // the logo is compiled in (icons/48-apps-tellico.png) — no disk lookup
    let data: &[u8] = include_bytes!("../icons/48-apps-tellico.png");
    if let Ok(decoded) = image::load_from_memory(data) {
        let rgba = decoded.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        let color = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw());
        return Some(ctx.load_texture("logo", color, egui::TextureOptions::default()));
    }
    None
}
