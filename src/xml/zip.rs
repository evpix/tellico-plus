// SPDX-License-Identifier: GPL-2.0-or-later
//! Zip container for `.tc` files — port of tellicozipexporter/
//! tellicozipimporter: a `.tc` file is a zip archive whose first
//! entry is `tellico.xml`.

use std::io::{Read, Write};

/// Read the `tellico.xml` out of a `.tc` archive.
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

/// Write `tellico.xml` into a new `.tc` archive.
pub fn write_tc(path: &std::path::Path, xml: &str) -> Result<(), String> {
    let file = std::fs::File::create(path)
        .map_err(|e| format!("could not create {}: {}", path.display(), e))?;
    let mut zw = zip::ZipWriter::new(file);
    let options: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zw.start_file("tellico.xml", options)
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
    fn zip_roundtrip() {
        let dir = std::env::temp_dir().join("tellico_zip_test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.tc");
        write_tc(&p, "<tellico/>").unwrap();
        assert_eq!(read_tc(&p).unwrap(), "<tellico/>");
        let _ = std::fs::remove_file(&p);
    }
}
