// SPDX-License-Identifier: GPL-2.0-or-later
//! Document — port of src/document.h/cpp. A `.tp` file of Tellico+
//! holds SEVERAL named collections (
//! between them in the UI, and entry links may CROSS collections
//! through the document-level link groups.

use super::collection::{Collection, CollectionType};
use super::image::ImageStore;
use super::entry::EntryId;
use super::links::LinkGroup;

/// File-wide entry id (see [`Document::next_entry_id`]).
pub type EntryIdGlobal = EntryId;

/// The tellico DTD public identifier, written into legacy `.tc`
/// exports (the original Tellico format).
pub const DOCTYPE: &str = "-//Robby Stephenson/DTD Tellico V11.0//EN";
pub const DOCTYPE_URL: &str = "http://periapsis.org/tellico/dtd/v11/tellico.dtd";

pub const SYNTAX_VERSION: u32 = 11;

/// The `.tp` (Tellico Plus) format version written into new files.
pub const TP_SYNTAX_VERSION: u32 = 1;

#[derive(Debug)]
pub struct Document {
    /// ALL collections stored in this file, in the order they were
    /// created. Entry ids are unique across the whole file (each
    /// collection's counter is seeded above every existing id), so
    /// a link group may span collections.
    pub collections: Vec<Collection>,
    /// index into `collections` of the collection shown in the UI
    pub active: usize,
    /// Invisible link groups (
    /// every link list. They live at the FILE level because a group
    /// may join entries of DIFFERENT collections (
    pub link_groups: Vec<LinkGroup>,
    /// next link-group id
    pub next_link_group_id: i64,
    /// the FILE-WIDE entry id allocator: entry ids are unique
    /// across ALL collections (a link group may join entries of
    /// different collections). A collection built STANDALONE
    /// (a translator, an import) holds local ids and is renumbered
    /// into this space the moment it enters the document.
    pub next_entry_id: EntryIdGlobal,
    pub images: ImageStore,
    /// opened/saved file, if any
    pub filename: Option<std::path::PathBuf>,
    /// true when there are unsaved modifications
    pub dirty: bool,
    /// true when the document was loaded from a legacy Tellico file
    /// (`.tc`/`.xml`) — the next plain Save converts it into the
    /// new `.tp` format (a sibling file; the original stays intact)
    pub imported: bool,
}

/// Write the new content of `path` THROUGH A TEMPORARY FILE that
/// is renamed over the target at the very end: the previous file
/// stays intact until the fresh content is fully written and
/// flushed, so a failure (disk full, crash, power loss mid-write)
/// can never leave a truncated half-file in place of the old
/// good one. The temp file lives in the SAME directory (the
/// rename must not cross a filesystem) and is removed on failure.
fn save_atomically(
    path: &std::path::Path,
    write: impl FnOnce(&std::path::Path) -> Result<(), String>,
) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "tellico".to_string());
    // unique per process and per save (the counter guards a
    // quickly repeated save)
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = dir.join(format!(
        ".{}.save{}.{}",
        name,
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let result = write(&tmp)
        .and_then(|()| {
            // flush the fresh content to disk BEFORE the rename:
            // without it a power loss right after the rename could
            // leave the target name pointing at an empty file
            std::fs::File::open(&tmp)
                .and_then(|f| f.sync_all())
                .map_err(|e| format!("could not flush {}: {}", tmp.display(), e))
        })
        .and_then(|()| {
            std::fs::rename(&tmp, path).map_err(|e| {
                format!(
                    "could not move {} to {}: {}",
                    tmp.display(),
                    path.display(),
                    e
                )
            })
        });
    if result.is_err() {
        // no half-written leftovers next to the saved file
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

impl Document {
    /// A brand-new document with the given collection type, named
    /// after the type («Книги» for books and so on).
    pub fn new(coll_type: CollectionType) -> Document {
        Self::new_named(coll_type, coll_type.title())
    }

    /// A brand-new document with one collection of the given type
    /// and the user-given NAME (the name the collections are listed
    /// and switched by).
    pub fn new_named(coll_type: CollectionType, name: &str) -> Document {
        let mut coll = Collection::new(coll_type);
        coll.title = name.to_string();
        crate::collections::add_default_fields(&mut coll);
        let mut doc = Document {
            collections: Vec::new(),
            active: 0,
            link_groups: Vec::new(),
            next_link_group_id: 1,
            next_entry_id: 1,
            images: ImageStore::new(),
            filename: None,
            dirty: false,
            imported: false,
        };
        doc.collections.push(coll);
        doc
    }

    /// Replace the whole document with one collection (after
    /// importing a legacy single-collection file).
    pub fn set_collection(&mut self, coll: Collection) {
        self.collections = vec![coll];
        self.link_groups.clear();
        self.next_link_group_id = 1;
        self.active = 0;
        self.dirty = false;
    }

    pub fn cur(&self) -> &Collection {
        &self.collections[self.active.min(self.collections.len() - 1)]
    }

    pub fn cur_mut(&mut self) -> &mut Collection {
        let i = self.active.min(self.collections.len() - 1);
        &mut self.collections[i]
    }

    pub fn entry_count(&self) -> usize {
        self.cur().entry_count()
    }

    pub fn title(&self) -> String {
        self.cur().title.clone()
    }

    /// Allocate the next FILE-WIDE entry id (globally unique).
    pub fn alloc_entry_id(&mut self) -> EntryIdGlobal {
        let id = self.next_entry_id;
        self.next_entry_id += 1;
        // keep the active collection's own counter in sync for
        // anything that still reads it
        let i = self.active.min(self.collections.len() - 1);
        if self.collections[i].next_id <= id {
            self.collections[i].next_id = id + 1;
        }
        id
    }

    /// The highest entry id used anywhere in the file (entry ids
    /// are globally unique).
    pub fn max_entry_id(&self) -> i64 {
        let mut max = 0;
        for c in &self.collections {
            if c.next_id > max {
                max = c.next_id;
            }
            for e in &c.entries {
                if e.borrow().id >= max {
                    max = e.borrow().id + 1;
                }
            }
        }
        max
    }

    /// Renumber a STANDALONE collection's entries into the file's
    /// global id space and remap the raw link-id lists with them
    /// (a «gN» reference is file-wide already and stays).
    fn renumber_into_global(
        &mut self,
        mut coll: Collection,
    ) -> (Collection, std::collections::HashMap<EntryIdGlobal, EntryIdGlobal>) {
        let mut map = std::collections::HashMap::new();
        for e in &mut coll.entries {
            let old = e.borrow().id;
            let fresh = self.next_entry_id;
            self.next_entry_id += 1;
            e.borrow_mut().id = fresh;
            map.insert(old, fresh);
        }
        coll.next_id = self.next_entry_id;
        // W56-20: the loans point at entry ids too — they follow the
        // entries into the global id space (formerly a loan kept the
        // OLD id and could never be returned: the entry «was not found»)
        for b in &mut coll.borrowers {
            for l in &mut b.loans {
                if let Some(fresh) = map.get(&l.entry_id) {
                    l.entry_id = *fresh;
                }
            }
        }
        // remap the raw link lists (a «gN» reference is file-wide
        // already, a legacy id list is collection-local)
        let link_fields: Vec<String> = coll
            .fields
            .iter()
            .filter(|f| f.borrow().field_type == crate::data::field::FieldType::Link)
            .map(|f| f.borrow().name.clone())
            .collect();
        for e in &coll.entries {
            let mut eb = e.borrow_mut();
            for lf in &link_fields {
                let raw = eb.field(lf);
                if raw.is_empty() || raw.starts_with('g') {
                    continue;
                }
                let remapped: Vec<i64> = raw
                    .split(';')
                    .filter_map(|x| x.trim().parse::<i64>().ok())
                    // W57-3: an id unknown to the map is a dangling
                    // reference from the file — kept verbatim it could
                    // hit an unrelated entry of the target document
                    .filter_map(|old| map.get(&old).copied())
                    .collect();
                if !remapped.is_empty() {
                    eb.set_link_ids(lf, &remapped);
                }
            }
        }
        (coll, map)
    }

    /// Add a collection to THIS file: its entries are renumbered
    /// into the file's global id space, so ids never clash across
    /// collections. Returns the index (the new collection becomes
    /// the active one) and the old→new entry id map.
    pub fn add_collection_mapped(
        &mut self,
        coll: Collection,
    ) -> (usize, std::collections::HashMap<EntryIdGlobal, EntryIdGlobal>) {
        let (coll, map) = self.renumber_into_global(coll);
        let idx = self.collections.len();
        self.collections.push(coll);
        self.active = idx;
        (idx, map)
    }

    /// Add a collection to THIS file (see [`Self::add_collection_mapped`]).
    pub fn add_collection(&mut self, coll: Collection) -> usize {
        self.add_collection_mapped(coll).0
    }

    /// A fresh image id that clashes with no stored image.
    pub fn fresh_image_id(&self) -> String {
        let max = self
            .images
            .iter()
            .filter_map(|img| img.id.strip_prefix("img")?.parse::<i64>().ok())
            .max()
            .unwrap_or(0);
        format!("img{}", max + 1)
    }

    /// Bring EVERY collection of ANOTHER document into this one
    /// (several files picked in Open at once, «Импорт → Tellico»):
    /// the entries are renumbered into the global id space, the
    /// file-level link groups are appended under FRESH ids (the
    /// incoming «gN» references are rewritten to them — W56-20:
    /// they used to be dropped, or to resolve to THIS file's unrelated
    /// group with the same number), and the images are copied —
    /// re-numbered on an id collision, the entry image fields follow.
    /// Returns the number of collections added.
    pub fn merge_document(&mut self, mut other: Document) -> usize {
        use std::collections::HashMap;
        // the incoming link groups get ids above every id of this file
        let base = self.next_link_group_id.max(
            self.link_groups.iter().map(|g| g.id + 1).max().unwrap_or(1),
        );
        let gid_map: HashMap<i64, i64> = other
            .link_groups
            .iter()
            .enumerate()
            .map(|(k, g)| (g.id, base + k as i64))
            .collect();
        // images: an id that exists here already gets a fresh one
        let mut img_map: HashMap<String, String> = HashMap::new();
        for img in other.images.iter() {
            if self.images.get(&img.id).is_some() {
                let mut fresh = self.fresh_image_id();
                while self.images.get(&fresh).is_some() || img_map.values().any(|v| *v == fresh) {
                    fresh = format!("img{}", fresh.trim_start_matches("img").parse::<i64>().unwrap_or(0) + 1);
                }
                img_map.insert(img.id.clone(), fresh);
            }
        }
        let mut id_maps: Vec<HashMap<EntryIdGlobal, EntryIdGlobal>> = Vec::new();
        let count = other.collections.len();
        for coll in &mut other.collections {
            let img_fields: Vec<String> = coll
                .fields
                .iter()
                .filter(|f| f.borrow().field_type == crate::data::field::FieldType::Image)
                .map(|f| f.borrow().name.clone())
                .collect();
            // the Link fields of the collection AND every field the
            // incoming link groups refer to (a group may outlive its
            // field in the collection's field list)
            let mut link_fields: Vec<String> = coll
                .fields
                .iter()
                .filter(|f| f.borrow().field_type == crate::data::field::FieldType::Link)
                .map(|f| f.borrow().name.clone())
                .collect();
            for g in &other.link_groups {
                if !link_fields.contains(&g.field) {
                    link_fields.push(g.field.clone());
                }
            }
            for e in &coll.entries {
                let mut eb = e.borrow_mut();
                for lf in &link_fields {
                    let raw = eb.field(lf);
                    if let Some(old) = raw.strip_prefix('g').and_then(|g| g.parse::<i64>().ok()) {
                        if let Some(new) = gid_map.get(&old) {
                            eb.set_field(lf, &format!("g{}", new), false);
                        }
                    }
                }
                for imf in &img_fields {
                    let v = eb.field(imf);
                    if let Some(new) = img_map.get(&v) {
                        eb.set_field(imf, new, false);
                    }
                }
            }
            let coll = std::mem::replace(coll, Collection::new(coll.coll_type));
            let (_idx, map) = self.add_collection_mapped(coll);
            id_maps.push(map);
        }
        // the groups' members follow their entries into the new ids
        for (k, g) in other.link_groups.iter().enumerate() {
            let mut members = Vec::new();
            for m in &g.members {
                let mapped = id_maps
                    .iter()
                    .find_map(|mp| mp.get(m).copied())
                    .unwrap_or(*m);
                members.push(mapped);
            }
            self.link_groups.push(crate::data::links::LinkGroup {
                id: base + k as i64,
                field: g.field.clone(),
                members,
                label: g.label.clone(),
            });
        }
        if !other.link_groups.is_empty() {
            self.next_link_group_id = base + other.link_groups.len() as i64;
        }
        for img in other.images.iter() {
            let mut copy = crate::data::image::Image {
                id: img.id.clone(),
                format: img.format.clone(),
                width: img.width,
                height: img.height,
                data: img.data.clone(),
            };
            if let Some(new) = img_map.get(&img.id) {
                copy.id = new.clone();
            }
            self.images.insert(copy);
        }
        count
    }

    /// Replace the ACTIVE collection with a freshly built (imported)
    /// one: the old entries leave every link group first (
    /// groups live at the file level), then the new collection is
    /// renumbered into the global id space and swapped in.
    pub fn replace_active_collection(&mut self, coll: Collection) {
        let old_ids: Vec<i64> = self.cur().entries.iter().map(|e| e.borrow().id).collect();
        for id in old_ids {
            crate::data::links::entry_removed(self, id);
        }
        let (coll, _id_map) = self.renumber_into_global(coll);
        let i = self.active.min(self.collections.len() - 1);
        self.collections[i] = coll;
    }

    /// Find an entry by its (file-wide unique) id: the index of its
    /// collection and the entry itself.
    pub fn find_entry(&self, id: i64) -> Option<(usize, std::rc::Rc<std::cell::RefCell<super::entry::Entry>>)> {
        for (i, c) in self.collections.iter().enumerate() {
            if let Some(e) = c.entries.iter().find(|e| e.borrow().id == id) {
                return Some((i, e.clone()));
            }
        }
        None
    }

    /// The name of the collection an entry belongs to (for the
    /// «Имя (Коллекция)» marker in link lists).
    pub fn collection_name_of(&self, id: i64) -> Option<String> {
        self.find_entry(id)
            .map(|(i, _)| self.collections[i].title.clone())
    }

    /// The index of the collection an entry belongs to.
    pub fn collection_of(&self, id: i64) -> Option<usize> {
        self.find_entry(id).map(|(i, _)| i)
    }

    /// Save to the given path, dispatching by the file extension:
    /// `.tp` — the multi-collection Tellico+ format; `.tc` — the
    /// legacy zip archive of the ACTIVE collection; anything else —
    /// the plain Tellico XML of the active collection. The write
    /// itself is ATOMIC (see [`save_atomically`]): a failure never
    /// damages the previous file.
    pub fn save(&mut self, path: &std::path::Path) -> Result<(), String> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "tp" {
            // the Tellico+ file is a zip archive (like a `.tc`): the XML
            // is deflate-compressed — covers and long texts shrink many
            // times over against the plain XML of the previous versions
            let xml = crate::xml::tp::write_tp(self)?;
            save_atomically(path, |tmp| crate::xml::zip::write_tp(tmp, &xml))?;
        } else {
            // a legacy `.tc`/`.xml` file holds ONE collection only:
            // saving a multi-collection document there used to
            // SILENTLY DROP every collection except the active one —
            // refuse, with a hint at the `.tp` format
            if self.collections.len() > 1 {
                return Err(crate::i18n::tf(
                    "В файле .tc/.xml сохраняется только активная коллекция, а в документе их {}. Сохраните документ в формате Tellico+ (*.tp).",
                    &[&self.collections.len()],
                ));
            }
            let xml = crate::xml::write::write_document(self)?;
            if ext == "tc" {
                save_atomically(path, |tmp| crate::xml::zip::write_tc(tmp, &xml))?;
            } else {
                save_atomically(path, |tmp| {
                    std::fs::write(tmp, xml.as_bytes())
                        .map_err(|e| format!("could not write {}: {}", tmp.display(), e))
                })?;
            }
        }
        // only a fully successful save rebinds the file name and
        // clears the dirty flag — a failed save changes nothing
        self.filename = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    /// Load a file, dispatching by CONTENT first and by extension
    /// second. A zip archive (the `PK` magic bytes) holds either the
    /// Tellico+ XML — the `.tp` format, a packed archive since stage 57
    /// like the `.tc` it imports — or the legacy `tellico.xml` of a
    /// `.tc` file; a plain XML document is a Tellico+ file written by an
    /// older version or a legacy Tellico XML. Files saved by the previous
    /// versions (plain-XML `.tp`) keep opening unchanged.
    pub fn load(path: &std::path::Path) -> Result<Document, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("could not read {}: {}", path.display(), e))?;
        let is_tp = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("tp"))
            .unwrap_or(false);
        let mut zip_images: Vec<crate::data::image::Image> = Vec::new();
        let xml = if bytes.starts_with(b"PK") {
            // a zip archive: .tp (Tellico+) or .tc (legacy) — the
            // root element below tells them apart
            let xml = crate::xml::zip::read_tc(path)?;
            // W57-3: covers kept as separate `images/…` entries
            zip_images = crate::xml::zip::read_tc_images(path);
            xml
        } else if bytes.starts_with(b"<")
            // W57-3: a BOM or leading blank lines are not an error
            || bytes.starts_with(b"\xef\xbb\xbf")
            || bytes.iter().take_while(|b| b.is_ascii_whitespace()).count() > 0
        {
            let text = String::from_utf8(bytes).map_err(|e| {
                format!("{} is not UTF-8 XML: {}", path.display(), e)
            })?;
            text.trim_start_matches('\u{feff}').trim_start().to_string()
        } else {
            return Err(format!(
                "{} is neither a Tellico+ file, nor a zip archive, nor UTF-8 XML",
                path.display()
            ));
        };
        if xml.contains("<tellico-plus") {
            let mut doc = crate::xml::tp::read_tp(&xml)?;
            Self::merge_zip_images(&mut doc, zip_images);
            doc.filename = Some(path.to_path_buf());
            doc.imported = false;
            return Ok(doc);
        }
        if is_tp {
            return Err(format!(
                "{} is not a Tellico+ (.tp) file: no <tellico-plus> root element",
                path.display()
            ));
        }
        // plain legacy Tellico XML — the single-collection import
        let mut doc = Self::load_legacy(path, &xml)?;
        Self::merge_zip_images(&mut doc, zip_images);
        Ok(doc)
    }

    /// Add covers read from `images/…` zip entries (W57-3); an image
    /// already present inline wins.
    fn merge_zip_images(doc: &mut Document, images: Vec<crate::data::image::Image>) {
        for img in images {
            if doc.images.get(&img.id).is_none() {
                doc.images.insert(img);
            }
        }
    }

    /// Import a legacy single-collection Tellico XML document.
    fn load_legacy(path: &std::path::Path, xml: &str) -> Result<Document, String> {
        let (mut coll, images, link_groups, next_group_id) = crate::xml::read::read_document(xml)?;
        let mut doc = Document {
            collections: Vec::new(),
            active: 0,
            link_groups,
            next_link_group_id: next_group_id,
            next_entry_id: 1,
            images,
            filename: Some(path.to_path_buf()),
            dirty: false,
            imported: true,
        };
        if coll.fields.is_empty() {
            // a file without field descriptions used to lose ALL its
            // records: a fresh EMPTY collection was pushed in place of
            // the loaded one. Substitute the DEFAULT fields of the
            // collection type instead — the loaded entries stay.
            crate::collections::add_default_fields(&mut coll);
        }
        doc.collections.push(coll);
        doc.next_entry_id = doc.max_entry_id().max(1);
        Ok(doc)
    }

    /// Human title for the window bar.
    pub fn window_title(&self) -> String {
        let name = self
            .filename
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|p| p.to_str())
            .unwrap_or("Untitled");
        format!("{} — Tellico+", name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    ///
    /// loads with the `imported` flag; a save converts it into the
    /// new `.tp` format — a SIBLING file, the original untouched.
    #[test]
    fn tc_import_converts_into_tp_on_save() {
        let dir = std::env::temp_dir().join(format!("tpconv{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // build a legacy .tc through the writer
        let mut doc = Document::new(CollectionType::Book);
        doc.cur_mut().id = 7;
        {
            let id = doc.alloc_entry_id();
            let mut e = super::super::entry::Entry::new(id);
            e.set_field("title", "Тёмная башня", true);
            doc.cur_mut().add_entry(e);
        }
        let tc = dir.join("sample.tc");
        let xml = crate::xml::write::write_document(&doc).unwrap();
        crate::xml::zip::write_tc(&tc, &xml).unwrap();

        // load it back — the single collection with its entries
        let mut loaded = Document::load(&tc).unwrap();
        assert!(loaded.imported, "a legacy load is marked imported");
        assert_eq!(loaded.cur().entries.len(), 1);
        assert_eq!(
            loaded.cur().entries[0].borrow().field("title"),
            "Тёмная башня"
        );

        // a plain save converts into a .tp sibling
        let tp = dir.join("sample.tp");
        loaded.save(&tp).unwrap();
        assert!(tp.exists(), "the .tp sibling is written");
        assert!(tc.exists(), "the original .tc stays untouched");

        // and the .tp loads as a proper Tellico+ document
        let back = Document::load(&tp).unwrap();
        assert!(!back.imported);
        assert_eq!(back.collections.len(), 1);
        assert_eq!(back.cur().entries.len(), 1);
        assert_eq!(
            back.cur().entries[0].borrow().field("title"),
            "Тёмная башня"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The `.tp` file is saved as a ZIP archive (like the imported
    /// `.tc`); plain-XML `.tp` files of the earlier versions still open
    /// and are re-saved as archives.
    #[test]
    fn tp_file_is_a_zip_archive_and_plain_tp_still_opens() {
        let dir = std::env::temp_dir().join(format!("tpzip{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut doc = Document::new_named(CollectionType::Book, "Книги");
        let id = doc.alloc_entry_id();
        let mut e = super::super::entry::Entry::new(id);
        e.set_field("title", "Тёмная башня", true);
        doc.cur_mut().add_entry(e);

        let tp = dir.join("new.tp");
        doc.save(&tp).unwrap();
        let bytes = std::fs::read(&tp).unwrap();
        assert!(bytes.starts_with(b"PK"), "the .tp file is a zip archive");
        let back = Document::load(&tp).unwrap();
        assert!(!back.imported);
        assert_eq!(back.cur().entries.len(), 1);
        assert_eq!(back.cur().entries[0].borrow().field("title"), "Тёмная башня");

        // a plain-XML .tp written by an earlier version
        let xml = crate::xml::tp::write_tp(&doc).unwrap();
        let old = dir.join("old.tp");
        std::fs::write(&old, xml.as_bytes()).unwrap();
        let mut back2 = Document::load(&old).unwrap();
        assert_eq!(back2.cur().entries.len(), 1, "the old plain .tp still opens");
        back2.save(&old).unwrap();
        assert!(std::fs::read(&old).unwrap().starts_with(b"PK"), "re-saved as an archive");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ATOMIC SAVE: a save whose final rename fails (the target name
    /// is taken by a directory) must leave the PREVIOUS file intact,
    /// change no document state and clean up its temp file.
    #[test]
    fn failed_save_keeps_old_file_intact() {
        let dir = std::env::temp_dir().join(format!("tpatomic{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.tp");
        let mut doc = Document::new(CollectionType::Book);
        doc.save(&good).unwrap();
        let before = std::fs::read(&good).unwrap();

        // the target name cannot be renamed over — a directory sits
        // on it, so the (successful) temp write + flush dies at rename
        let occupied = dir.join("occupied.tp");
        std::fs::create_dir(&occupied).unwrap();
        doc.dirty = true;
        assert!(doc.save(&occupied).is_err(), "rename over a dir fails");

        // the previous good file is untouched by the failure…
        assert_eq!(std::fs::read(&good).unwrap(), before);
        // …and so is the document state: the flag and the file name
        // reset only after a fully successful save
        assert!(doc.dirty, "a failed save does not clear dirty");
        assert_eq!(
            doc.filename.as_deref(),
            Some(good.as_path()),
            "a failed save does not rebind the file name"
        );
        // no half-written temp leftovers next to the saved files
        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".save"))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(leftovers.is_empty(), "temp files removed: {:?}", leftovers);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A multi-collection document must NOT silently drop every
    /// collection except the active one on a `.tc`/`.xml` save: the
    /// save is refused with a hint at the `.tp` format.
    #[test]
    fn multi_collection_save_to_tc_is_refused() {
        let mut doc = Document::new(CollectionType::Book);
        let mut c2 = Collection::new(CollectionType::ComicBook);
        crate::collections::add_default_fields(&mut c2);
        c2.title = "Комиксы".into();
        doc.add_collection(c2);
        doc.active = 0;

        let dir = std::env::temp_dir().join(format!("tpmultic{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["multi.tc", "multi.xml"] {
            let p = dir.join(name);
            let err = doc.save(&p).unwrap_err();
            assert!(
                err.contains("*.tp"),
                "the error hints at saving as .tp: {}",
                err
            );
            assert!(!p.exists(), "nothing was written to {}", p.display());
        }
        // the document state is untouched by the refused saves…
        assert!(doc.filename.is_none());
        // …and the .tp format still saves every collection
        let tp = dir.join("multi.tp");
        doc.save(&tp).unwrap();
        let back = Document::load(&tp).unwrap();
        assert_eq!(back.collections.len(), 2, "both collections survive");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A legacy file whose collection carries NO field descriptions
    /// keeps its ENTRIES: the default fields of the type are
    /// substituted into the loaded collection instead of replacing
    /// it with a fresh empty one (which dropped every record).
    #[test]
    fn legacy_file_without_fields_keeps_entries() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<tellico xmlns="http://periapsis.org/tellico/" syntaxVersion="11">
 <collection type="2" title="Books">
  <entry id="1"><title>The Dark Knight Returns</title></entry>
  <entry id="2"><title>Watchmen</title></entry>
 </collection>
</tellico>"#;
        let dir = std::env::temp_dir().join(format!("tpnoflds{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("nofields.xml");
        std::fs::write(&p, xml).unwrap();

        let mut doc = Document::load(&p).unwrap();
        assert!(!doc.cur().fields.is_empty(), "default fields substituted");
        assert_eq!(doc.cur().entry_count(), 2, "the records survive the load");
        assert_eq!(
            doc.cur().entries[0].borrow().field("title"),
            "The Dark Knight Returns"
        );
        // and they survive the round-trip back to disk too
        let out = dir.join("nofields.tc");
        doc.save(&out).unwrap();
        let back = Document::load(&out).unwrap();
        assert_eq!(back.cur().entry_count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn fixture(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
    }

    /// W57-3: loans and saved filters used to vanish from `.tp` files
    /// (the writer never emitted them).
    #[test]
    fn tp_roundtrip_keeps_loans_and_filters() {
        let mut doc = Document::new_named(crate::data::collection::CollectionType::Book, "Книги");
        let id = doc.alloc_entry_id();
        let mut e = crate::data::entry::Entry::new(id);
        e.set_field("title", "A", true);
        doc.cur_mut().add_entry(e);
        doc.cur_mut().borrowers.push(crate::data::loan::Borrower {
            name: "Иван".into(),
            uid: "u1".into(),
            loans: vec![crate::data::loan::Loan {
                uid: "u1".into(),
                entry_id: id,
                loan_date: "2027-01-02".into(),
                due_date: "2027-02-01".into(),
            }],
        });
        doc.cur_mut().filters.push(crate::data::filter::Filter {
            name: "Мои".into(),
            match_all: true,
            rules: vec![],
        });
        let dir = std::env::temp_dir().join(format!("tp-loans-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join("loans.tp");
        doc.save(&out).unwrap();
        let back = Document::load(&out).unwrap();
        assert_eq!(back.cur().borrowers.len(), 1);
        assert_eq!(back.cur().borrowers[0].loans[0].entry_id, id);
        assert_eq!(back.cur().filters.len(), 1);
        assert_eq!(back.cur().filters[0].name, "Мои");
        // the legacy single-collection export keeps them too
        let xml = crate::xml::write::write_document(&doc).unwrap();
        assert!(xml.contains("<borrowers>") && xml.contains("<filters>"));
        let (coll, _i, _g, _n) = crate::xml::read::read_document(&xml).unwrap();
        assert_eq!(coll.borrowers.len(), 1);
        assert_eq!(coll.filters.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// W57-3: the original Tellico fixtures — separate `images/`
    /// covers and table tracks must come through.
    #[test]
    fn legacy_fixtures_load_covers_and_tables() {
        let doc = Document::load(&fixture("with-image.tc")).unwrap();
        assert!(
            doc.images.iter().any(|i| i.id.starts_with("images/")),
            "cover from the images/ entry: {:?}",
            doc.images.iter().map(|i| i.id.clone()).collect::<Vec<_>>()
        );
        let doc = Document::load(&fixture("album-multi-disc.tc")).unwrap();
        let e = doc.cur().entries[0].borrow();
        // the album field is named `track` (type 8); the rows come
        // from <tracks><track><column>…
        assert!(
            e.field("track").contains("::") && e.field("track").contains('\u{2028}'),
            "tracks table reassembled: {:?}",
            e.field("track")
        );
        assert!(e.field("column").is_empty());
        // two identical labels collapse into one value
        assert_eq!(e.field("label"), "Concord Records");
    }

    /// W57-3: a BOM or blank lines before the root element are fine.
    #[test]
    fn legacy_xml_with_bom_opens() {
        let dir = std::env::temp_dir().join(format!("tp-bom-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join("bom.xml");
        let xml = "\u{feff}\n\n<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tellico syntaxVersion=\"11\"><collection type=\"2\" title=\"B\"><fields><field name=\"title\" title=\"Title\" type=\"1\"/></fields><entry id=\"1\"><title>T &amp; U</title></entry></collection></tellico>";
        std::fs::write(&out, xml).unwrap();
        let doc = Document::load(&out).unwrap();
        assert_eq!(doc.cur().entries[0].borrow().field("title"), "T & U");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
