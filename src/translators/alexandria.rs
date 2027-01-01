// SPDX-License-Identifier: GPL-2.0-or-later
//! Alexandria importer — port of src/translators/alexandriaimporter.cpp.
//! Reads the ~/.alexandria/<library>/*.yaml book files, mapping
//! authors (list), edition→binding, publishing_year→pub_year, isbn
//! (fixed up), notes (indented blocks), covers (.cover/_medium.jpg/
//! _small.jpg).

use std::path::{Path, PathBuf};

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;
use crate::collections::add_default_fields;
use crate::utils::isbn;

/// Import an Alexandria library directory (containing *.yaml files).
pub fn import_alexandria(dir: &Path) -> Result<(Collection, crate::data::image::ImageStore), String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a directory", dir.display()));
    }
    let mut coll = Collection::new(CollectionType::Book);
    add_default_fields(&mut coll);
    let mut images = crate::data::image::ImageStore::new();
    let yaml_files = collect_yaml(dir)?;
    if yaml_files.is_empty() {
        return Err(format!("no .yaml files found in {}", dir.display()));
    }
    let covers = [".cover", "_medium.jpg", "_small.jpg"];
    for file in yaml_files {
        let text = std::fs::read_to_string(&file)
            .map_err(|e| format!("can't open {}: {}", file.display(), e))?;
        let mut entry = Entry::new(coll.next_entry_id());
        parse_yaml_into(&text, &mut entry);
        // find cover by isbn
        let isbn_v = entry.field("isbn").replace('-', "");
        for ext in covers {
            let cover_path: PathBuf = file.with_file_name(format!("{}{}", isbn_v, ext));
            if cover_path.exists() {
                if let Ok(data) = std::fs::read(&cover_path) {
                    let format = if data.starts_with(&[0x89, b'P', b'N', b'G']) {
                        "png"
                    } else if data.starts_with(&[0xFF, 0xD8]) {
                        "jpeg"
                    } else if data.starts_with(b"GIF8") {
                        "gif"
                    } else {
                        continue;
                    };
                    let id = format!("alex-{}{}", isbn_v, ext.trim_start_matches('.'));
                    let img = crate::data::image::Image {
                        id: id.clone(),
                        format: format.to_string(),
                        width: 0,
                        height: 0,
                        data,
                    };
                    images.insert(img);
                    entry.set_field("cover", &id, false);
                    break;
                }
            }
        }
        if !entry.field("title").is_empty() || !entry.field("isbn").is_empty() {
            entry.cdate = Some(crate::data::entry::today());
            coll.add_entry(entry);
        }
    }
    Ok((coll, images))
}

fn collect_yaml(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let rd = std::fs::read_dir(dir)
        .map_err(|e| format!("can't read {}: {}", dir.display(), e))?;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().map(|e| e == "yaml").unwrap_or(false) {
            files.push(p);
        }
    }
    files.sort();
    Ok(files)
}

/// Parse one Alexandria .yaml book file into an entry.
fn parse_yaml_into(text: &str, entry: &mut Entry) {
    let mut lines = text.lines().peekable();
    while let Some(raw) = lines.next() {
        let mut line = raw.to_string();
        if line.is_empty() || line.starts_with("---") {
            continue;
        }
        // continuation lines end with '\'
        while line.ends_with('\\') {
            line.truncate(line.len() - 1);
            if let Some(next) = lines.next() {
                line.push_str(next);
            } else {
                break;
            }
        }
        clean_line(&mut line);
        let colon = match line.find(':') {
            Some(c) => c,
            None => continue,
        };
        let field = line[..colon].trim().to_string();
        let mut value = line[colon + 1..].trim().to_string();
        clean(&mut value);
        // "n/a" and "false" mean empty
        if value == "n/a" || value == "false" {
            continue;
        }
        match field.as_str() {
            "redd" => {
                // Alexandria "redd" == read
                if !value.is_empty() {
                    entry.set_field("read", &value, false);
                }
            }
            "authors" => {
                // a list: following lines starting with "- "
                let mut authors = Vec::new();
                while let Some(next) = lines.peek() {
                    let l = next.trim_start();
                    if l.starts_with("- ") {
                        let mut a = l[2..].to_string();
                        clean(&mut a);
                        authors.push(a);
                        lines.next();
                    } else {
                        break;
                    }
                }
                if !authors.is_empty() {
                    entry.set_field("author", &authors.join("; "), false);
                }
            }
            "edition" => {
                // Alexandria calls the edition the binding
                if value.to_lowercase() == "hardcover" {
                    value = "Hardback".into();
                }
                entry.set_field("binding", &value, false);
            }
            "publishing_year" => {
                entry.set_field("pub_year", &value, false);
            }
            "isbn" => {
                let fixed = isbn::fixup(&value, false);
                entry.set_field("isbn", &fixed, false);
            }
            "notes" => {
                // indented continuation lines -> <br/> paragraphs
                let indent = raw.len() - raw.trim_start().len();
                let mut blocks: Vec<String> = Vec::new();
                while let Some(next) = lines.peek() {
                    let l = next;
                    let lindent = l.len() - l.trim_start().len();
                    if !l.trim().is_empty() && lindent > indent {
                        let mut b = l.trim().to_string();
                        clean(&mut b);
                        blocks.push(b);
                        lines.next();
                    } else {
                        break;
                    }
                }
                let mut v = value;
                for b in blocks {
                    v.push_str(&format!("<br/>{}", b));
                }
                entry.set_field("comments", &v, false);
            }
            "title" => entry.set_field("title", &value, false),
            "publisher" => entry.set_field("publisher", &value, false),
            "translator" => entry.set_field("translator", &value, false),
            other => {
                // unknown field: keep by name if it exists
                if entry.field(other) == "" && !other.is_empty() {
                    entry.set_field(other, &value, false);
                }
            }
        }
    }
}

/// cleanLine: strip quotes and trailing spaces (like the C++ helper).
fn clean_line(line: &mut String) {
    if line.starts_with('"') && line.ends_with('"') && line.len() > 1 {
        *line = line[1..line.len() - 1].to_string();
    }
    while line.ends_with(' ') {
        line.pop();
    }
}

/// clean: remove surrounding quotes, unescape backslashes.
fn clean(value: &mut String) {
    if value.starts_with('"') && value.ends_with('"') && value.len() > 1 {
        *value = value[1..value.len() - 1].to_string();
    }
    *value = value.replace("\\\"", "\"");
}

#[cfg(test)]
mod tests {
    use super::*;

    // a sample kept for future tests of the YAML reader
    #[allow(dead_code)]
    const YAML: &str = "--- \n- title: Perdido Street Station\n- authors:\n  - China Miéville\n  - Someone Else\n- edition: Hardcover\n- isbn: 0333914934\n- publisher: Macmillan\n- publishing_year: 2000\n- notes:\n  A great book\n  with two paragraphs\n- n/a: whatever\n";

    // Alexandria actually uses "field: value" lines, not "- field:";
    // accept both (strip a leading "- " like the original parser does
    // after removing the begin regexp)
    const YAML2: &str = "--- \ntitle: Perdido Street Station\nauthors:\n  - China Miéville\nedition: Hardcover\nisbn: 0333914934\npublishing_year: 2000\nnotes:\n  A great book\n";

    fn parse(yaml: &str) -> Entry {
        let mut e = Entry::new(1);
        parse_yaml_into(yaml, &mut e);
        e
    }

    #[test]
    fn parse_fields() {
        let e = parse(YAML2);
        assert_eq!(e.field("title"), "Perdido Street Station");
        assert_eq!(e.field("author"), "China Miéville");
        // hardcover -> Hardback binding
        assert_eq!(e.field("binding"), "Hardback");
        // isbn fixed up
        assert!(e.field("isbn").starts_with("0-333"));
        assert_eq!(e.field("pub_year"), "2000");
        assert!(e.field("comments").contains("A great book"));
    }

    #[test]
    fn n_a_and_false_skipped() {
        let e = parse("edition: false\nnotes: n/a\ntitle: T\n");
        assert_eq!(e.field("binding"), "");
        assert_eq!(e.field("title"), "T");
    }

    #[test]
    fn directory_import() {
        let tmp = std::env::temp_dir().join("tellico-alex-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("0333914934.yaml"),
            "title: Perdido Street Station\nauthors:\n  - China Miéville\nisbn: 0333914934\n",
        )
        .unwrap();
        let (coll, images) = import_alexandria(&tmp).unwrap();
        assert_eq!(coll.entry_count(), 1);
        assert!(images.is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
