// SPDX-License-Identifier: GPL-2.0-or-later
//! Cite actions — port of src/cite/ (clipboard, lyxpipe). Writes a
//! "\cite{key, key}" string for selected entries to the clipboard
//! (arboard) or a LyX pipe file.

use crate::data::collection::CollectionType;
use crate::data::entry::Entry;
use crate::utils::bibtex;

/// Build the \cite{...} text for entries (Cite::Clipboard::cite).
pub fn cite_text(entries: &[&Entry], coll_type: CollectionType) -> Option<String> {
    if entries.is_empty() || coll_type != CollectionType::Bibtex {
        return None;
    }
    let mut s = String::from("\\cite{");
    for e in entries {
        // the explicit bibtex-key field, or the generated key
        let key = {
            let k = e.field("bibtex-key");
            if !k.is_empty() {
                k
            } else {
                let author = e.field("author");
                let author = author.split(';').next().unwrap_or("").trim().to_string();
                let mut year = e.field("year");
                if year.is_empty() {
                    year = e.field("pub_year");
                }
                bibtex::bibtex_key_from(&author, &e.field("title"), &year)
            }
        };
        if key.is_empty() {
            continue;
        }
        s.push_str(&key);
        s.push_str(", ");
    }
    s.truncate(s.len() - 2); // trailing ", "
    s.push('}');
    Some(s)
}

/// Copy the cite text to the system clipboard (Cite::Clipboard).
/// Not reachable from the GUI since the Правка menu item was removed
/// on user request; kept as a port of the C++ Cite feature (the
/// library API still covers it, see TODO.md).
#[allow(dead_code)]
pub fn cite_clipboard(entries: &[&Entry], coll_type: CollectionType) -> Result<String, String> {
    let text = cite_text(entries, coll_type)
        .ok_or_else(|| "cite needs a bibliography collection with entries".to_string())?;
    arboard::Clipboard::new()
        .and_then(|mut cb| cb.set_text(text.clone()))
        .map_err(|e| format!("could not set clipboard: {}", e))?;
    Ok(text)
}

/// Send the cite text to a LyX pipe (Cite::Lyxpipe) — the C++ version
/// writes "LYXCMD:tellico:citation:" + keys into ~/.lyxpipe.in.
#[allow(dead_code)]
pub fn cite_lyxpipe(entries: &[&Entry], coll_type: CollectionType) -> Result<String, String> {
    let text = cite_text(entries, coll_type)
        .ok_or_else(|| "cite needs a bibliography collection with entries".to_string())?;
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let pipe = format!("{}/.lyxpipe.in", home);
    let cmd = format!("LYXCMD:tellico:citation:{}", text);
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&pipe)
        .map_err(|e| format!("could not open {}: {}", pipe, e))?;
    f.write_all(cmd.as_bytes())
        .map_err(|e| format!("could not write pipe: {}", e))?;
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::add_default_fields;
    use crate::data::collection::{Collection, CollectionType};

    fn bib_coll_with_entry() -> (Collection, Entry) {
        let mut c = Collection::new(CollectionType::Bibtex);
        add_default_fields(&mut c);
        let mut e = Entry::new(1);
        e.set_field("title", "The X Window System", false);
        e.set_field("author", "Gettys, Jim", false);
        e.set_field("bibtex-key", "Gettys90", false);
        e.set_field("year", "1990", false);
        (c, e)
    }

    #[test]
    fn cite_build() {
        let (_c, e) = bib_coll_with_entry();
        let t = cite_text(&[&e], CollectionType::Bibtex).unwrap();
        assert_eq!(t, "\\cite{Gettys90}");
    }

    #[test]
    fn cite_generated_key() {
        let (_c, mut e) = bib_coll_with_entry();
        e.fields.remove("bibtex-key");
        let t = cite_text(&[&e], CollectionType::Bibtex).unwrap();
        assert!(t.contains("\\cite{gettys-txws1990}"), "{}", t);
    }

    #[test]
    fn only_bibtex() {
        let (_c, e) = bib_coll_with_entry();
        assert!(cite_text(&[&e], CollectionType::Book).is_none());
    }
}
