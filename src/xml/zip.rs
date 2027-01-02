// SPDX-License-Identifier: GPL-2.0-or-later
//! Zip container for `.tc` files — port of tellicozipexporter/
//! tellicozipimporter: a `.tc` file is a zip archive whose first
//! entry is `tellico.xml`.

use std::io::{Read, Write};

/// The XML entry of a `.tp` archive (the Tellico+ format is a zip
/// archive too since stage 57 — like the `.tc` it imports).
pub const TP_ENTRY: &str = "tellico-plus.xml";

/// Read the XML entry out of a `.tc` / `.tp` archive.
pub fn read_tc(path: &std::path::Path) -> Result<String, String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("could not open {}: {}", path.display(), e))?;
    let mut za = zip::ZipArchive::new(file)
        .map_err(|e| format!("{} is not a zip archive: {}", path.display(), e))?;
    // the data file is always the first entry in a tellico archive,
    // but look it up by name to be safe
    let names: Vec<String> = za
        .file_names()
        .filter_map(|n| n.ok().map(|s| s.to_string()))
        .collect();
    let entry_name = names
        .iter()
        .find(|n| n.ends_with(".xml"))
        .cloned()
        .ok_or_else(|| "no xml entry inside archive".to_string())?;
    let mut f = za
        .by_name(&entry_name)
        .map_err(|e| format!("could not read {}: {}", entry_name, e))?;
    let mut xml = String::new();
    f.read_to_string(&mut xml)
        .map_err(|e| format!("could not read {}: {}", entry_name, e))?;
    Ok(xml)
}

/// W57-3: covers stored as separate `images/…` entries (the original
/// Tellico `.tc` layout — the XML holds only an empty
/// `<image id="images/…"/>`). The id is the entry name, exactly like
/// the entry's field value refers to it.
pub fn read_tc_images(path: &std::path::Path) -> Vec<crate::data::image::Image> {
    let mut out = Vec::new();
    let Ok(file) = std::fs::File::open(path) else {
        return out;
    };
    let Ok(mut za) = zip::ZipArchive::new(file) else {
        return out;
    };
    for i in 0..za.len() {
        let Ok(mut f) = za.by_index(i) else {
            continue;
        };
        if f.is_dir() {
            continue;
        }
        let name = f.name().map(|n| n.to_string()).unwrap_or_default();
        if !name.starts_with("images/") || name.ends_with('/') {
            continue;
        }
        let mut data = Vec::new();
        if f.read_to_end(&mut data).is_err() || data.len() < 8 {
            continue;
        }
        let format = if data.starts_with(b"\x89PNG") {
            "png"
        } else if data.starts_with(b"\xff\xd8") {
            "jpeg"
        } else if data.starts_with(b"GIF8") {
            "gif"
        } else if data.starts_with(b"BM") {
            "bmp"
        } else {
            continue;
        };
        let (w, h) = image::ImageReader::new(std::io::Cursor::new(&data))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok())
            .map(|(w, h)| (w as i64, h as i64))
            .unwrap_or((0, 0));
        out.push(crate::data::image::Image {
            id: name,
            format: format.to_string(),
            width: w,
            height: h,
            data,
        });
    }
    out
}

/// Write the Tellico+ XML into a new `.tp` archive (deflate, like
/// the `.tc` container; the XML is found back by its `.xml` suffix).
pub fn write_tp(path: &std::path::Path, xml: &str) -> Result<(), String> {
    write_zip_entry(path, TP_ENTRY, xml)
}

/// Write `tellico.xml` into a new `.tc` archive.
pub fn write_tc(path: &std::path::Path, xml: &str) -> Result<(), String> {
    write_zip_entry(path, "tellico.xml", xml)
}

/// A zip archive with ONE deflate-compressed entry.
fn write_zip_entry(path: &std::path::Path, name: &str, xml: &str) -> Result<(), String> {
    let file = std::fs::File::create(path)
        .map_err(|e| format!("could not create {}: {}", path.display(), e))?;
    let mut zw = zip::ZipWriter::new(file);
    let options: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zw.start_file(name, options)
        .map_err(|e| format!("zip error: {}", e))?;
    zw.write_all(xml.as_bytes())
        .map_err(|e| format!("zip error: {}", e))?;
    zw.finish()
        .map_err(|e| format!("zip error: {}", e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tp_zip_roundtrip() {
        let dir = std::env::temp_dir().join("tellico_tp_zip_test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.tp");
        write_tp(&p, "<tellico-plus/>").unwrap();
        // the archive really is a zip with the Tellico+ entry
        assert!(std::fs::read(&p).unwrap().starts_with(b"PK"));
        assert_eq!(read_tc(&p).unwrap(), "<tellico-plus/>");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn zip_roundtrip() {
        let dir = std::env::temp_dir().join("tellico_zip_test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.tc");
        write_tc(&p, "<tellico/>").unwrap();
        assert_eq!(read_tc(&p).unwrap(), "<tellico/>");
        let _ = std::fs::remove_file(&p);
    }
}
