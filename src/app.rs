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
}

/// Undo history entry: snapshot of the collection.
struct UndoItem {
    label: String,
    coll: Collection,
}

pub struct TellicoApp {
    pub doc: Document,
    pub dialog: Dialog,
    /// entries currently selected in the list (ids)
    pub selected: HashSet<EntryId>,
    /// entry shown in the details pane
    pub current_entry: Option<EntryId>,
    /// live filter text
    pub filter_text: String,
    /// field used for grouping in the left pane
    pub group_field: String,
    /// undo/redo stacks
    undo: Vec<UndoItem>,
    redo: Vec<UndoItem>,
    /// error/status message
    pub status: String,
    /// loaded logo as an egui texture
    logo_texture: Option<egui::TextureHandle>,
    /// cached cover textures by image id
    cover_textures: std::collections::HashMap<String, egui::TextureHandle>,
    /// recent files
    pub recent_files: Vec<PathBuf>,
    /// entry edit buffer: field name -> value
    pub edit_buf: Vec<(String, String)>,
    /// edit id (0 = new)
    pub edit_id: EntryId,
    /// lend buffer: borrower name
    pub lend_borrower: String,
    pub lend_due: String,
    /// fields viewer rows: (name, title, category, type, flags, allowed)
    pub field_editor: Vec<(String, String, String, i64, u64, String)>,
    /// sort column and direction
    pub sort_col: String,
    pub sort_asc: bool,
}

impl TellicoApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> TellicoApp {
        // preload the logo
        let logo_texture = load_logo(&cc.egui_ctx);
        let mut app = TellicoApp {
            doc: Document::new(CollectionType::Base),
            dialog: Dialog::None,
            selected: HashSet::new(),
            current_entry: None,
            filter_text: String::new(),
            group_field: String::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            status: String::from("Welcome to Tellico+ — create or open a collection."),
            logo_texture,
            cover_textures: std::collections::HashMap::new(),
            recent_files: Vec::new(),
            edit_buf: Vec::new(),
            edit_id: 0,
            lend_borrower: String::new(),
            lend_due: String::new(),
            field_editor: Vec::new(),
            sort_col: "title".into(),
            sort_asc: true,
        };
        // group by the first groupable field
        app.pick_default_group_field();
        app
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
        self.status = format!("New {} collection created.", t.title());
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
                self.selected.clear();
                self.current_entry = self.doc.collection.entries.first().map(|e| e.borrow().id);
                self.recent_files.insert(0, path.to_path_buf());
                self.recent_files.truncate(6);
                self.undo.clear();
                self.redo.clear();
                self.pick_default_group_field();
                self.cover_textures.clear();
            }
            Err(e) => self.status = format!("Could not open: {}", e),
        }
    }

    /// Save to the current file, or ask for a path via a native dialog.
    pub fn save_file(&mut self, ask: bool) {
        let path = if ask || self.doc.filename.is_none() {
            rfd::FileDialog::new()
                .set_title("Save collection")
                .add_filter("Tellico files", &["tc", "xml"])
                .save_file()
        } else {
            self.doc.filename.clone()
        };
        if let Some(p) = path {
            match self.doc.save(&p) {
                Ok(()) => {
                    self.status = format!("Saved {}.", p.display());
                    self.recent_files.insert(0, p.clone());
                    self.recent_files.truncate(6);
                }
                Err(e) => self.status = format!("Save failed: {}", e),
            }
        }
    }

    pub fn add_entry(&mut self, values: &[(String, String)]) {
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
        self.doc.collection.add_entry(e);
        self.current_entry = Some(id);
        self.status = format!("Entry #{} added.", id);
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
                if !value.is_empty() {
                    eb.set_field(name, value, true);
                }
            }
        }
        self.status = format!("Entry #{} updated.", id);
    }

    pub fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo("Delete entries");
        let n = self.selected.len();
        let ids: Vec<EntryId> = self.selected.iter().copied().collect();
        for id in ids {
            self.doc.collection.remove_entry(id);
            // also remove loans of that entry
            for b in &mut self.doc.collection.borrowers {
                b.remove_loan(id);
            }
        }
        self.selected.clear();
        self.current_entry = None;
        self.status = format!("Deleted {} entries.", n);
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
        self.status = format!("Lent entry #{} to {}.", id, name);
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
        self.status = format!("Entry #{} returned.", id);
    }

    pub fn export_csv(&mut self) {
        let path = rfd::FileDialog::new()
            .set_title("Export to CSV")
            .add_filter("CSV", &["csv"])
            .save_file();
        if let Some(p) = path {
            match csv::export_csv(&self.doc, &p) {
                Ok(n) => self.status = format!("Exported {} entries to {}.", n, p.display()),
                Err(e) => self.status = format!("Export failed: {}", e),
            }
        }
    }

    // ---------- view helpers ----------

    /// Entries after applying the live text filter.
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

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    // the logo lives next to the executable / at the repo root
    let candidates = [
        std::path::PathBuf::from("logo.png"),
        std::path::PathBuf::from("../logo.png"),
        std::path::PathBuf::from("/usr/share/tellico-plus/logo.png"),
    ];
    for p in candidates {
        if let Ok(data) = std::fs::read(&p) {
            if let Ok(decoded) = image::load_from_memory(&data) {
                let rgba = decoded.to_rgba8();
                let (w, h) = (rgba.width() as usize, rgba.height() as usize);
                let color = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw());
                return Some(ctx.load_texture("logo", color, egui::TextureOptions::default()));
            }
        }
    }
    None
}
