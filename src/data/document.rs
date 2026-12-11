// SPDX-License-Identifier: GPL-2.0-or-later
//! Document — port of src/document.h/cpp. The document holds the
//! current collection, its images, and file-level state (name, dirty).

use super::collection::{Collection, CollectionType};
use super::image::ImageStore;

/// The tellico DTD public identifier, written into saved files.
pub const DOCTYPE: &str = "-//Robby Stephenson/DTD Tellico V11.0//EN";
pub const DOCTYPE_URL: &str = "http://periapsis.org/tellico/dtd/v11/tellico.dtd";

pub const SYNTAX_VERSION: u32 = 11;

#[derive(Debug)]
pub struct Document {
    pub collection: Collection,
    pub images: ImageStore,
    /// opened/saved file, if any
    pub filename: Option<std::path::PathBuf>,
    /// true when there are unsaved modifications
    pub dirty: bool,
}

impl Document {
    /// A brand-new document with the given collection type.
    pub fn new(coll_type: CollectionType) -> Document {
        let mut coll = Collection::new(coll_type);
        crate::collections::add_default_fields(&mut coll);
        Document {
            collection: coll,
            images: ImageStore::new(),
            filename: None,
            dirty: false,
        }
    }

    /// Replace the whole collection (after loading a file).
    pub fn set_collection(&mut self, coll: Collection) {
        self.collection = coll;
        self.dirty = false;
    }

    pub fn entry_count(&self) -> usize {
        self.collection.entry_count()
    }

    pub fn title(&self) -> String {
        self.collection.title.clone()
    }

    /// Save to the current filename or a given path.
    /// `.tc` files are zip archives containing tellico.xml;
    /// `.xml` files are the plain XML.
    pub fn save(&mut self, path: &std::path::Path) -> Result<(), String> {
        let xml = crate::xml::write::write_document(self)?;
        let is_tc = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("tc"))
            .unwrap_or(false);
        if is_tc {
            crate::xml::zip::write_tc(path, &xml)?;
        } else {
            std::fs::write(path, xml.as_bytes())
                .map_err(|e| format!("could not write {}: {}", path.display(), e))?;
        }
        self.filename = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    /// Load a `.tc` or `.xml` file. A `.tc` file may be a zip archive
    /// containing tellico.xml, or (older files) the plain XML itself —
    /// like the C++ importer, detect by magic, not extension.
    pub fn load(path: &std::path::Path) -> Result<Document, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("could not read {}: {}", path.display(), e))?;
        let xml: String = if bytes.starts_with(b"PK") {
            // zip archive
            crate::xml::zip::read_tc(path)?
        } else {
            String::from_utf8(bytes).map_err(|e| {
                format!(
                    "{} is neither zip nor UTF-8 XML: {}",
                    path.display(),
                    e
                )
            })?
        };
        let (coll, images) = crate::xml::read::read_document(&xml)?;
        let mut doc = Document {
            collection: coll,
            images,
            filename: Some(path.to_path_buf()),
            dirty: false,
        };
        if doc.collection.fields.is_empty() {
            // safety: never an empty field set
            let t = doc.collection.coll_type;
            let mut c = Collection::new(t);
            crate::collections::add_default_fields(&mut c);
            doc.collection = c;
        }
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
