// SPDX-License-Identifier: GPL-2.0-or-later
//! ONIX 2.1 export — a native port of xslt/tellico2onix.xsl +
//! src/translators/onixexporter.cpp (which zips onix.xml + images).
//! Only book/bibliography collections, like the XSLT's terminate check.

use std::fmt::Write as _;
use std::io::Write;

use crate::data::collection::CollectionType;
use crate::data::document::Document;

#[allow(dead_code)]
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[allow(dead_code)]
/// Generate the ONIX XML text (the tellico2onix.xsl output structure).
pub fn onix_text(doc: &Document, sent_date: &str) -> Result<String, String> {
    let coll = &doc.collection;
    if coll.coll_type != CollectionType::Book && coll.coll_type != CollectionType::Bibtex {
        return Err("ONIX export only works for book collections and bibliographies.".into());
    }
    let mut w = String::new();
    let _ = writeln!(w, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        w,
        r#"<!DOCTYPE ONIXMessage SYSTEM "http://www.editeur.org/onix/2.1/reference/onix-international.dtd">"#
    );
    let _ = writeln!(w, "<ONIXMessage>");
    let _ = writeln!(w, " <Header>");
    let _ = writeln!(w, "  <SentDate>{}</SentDate>", esc(sent_date));
    let _ = writeln!(w, "  <MessageNote>{}</MessageNote>", esc(&coll.title));
    let _ = writeln!(w, " </Header>");

    for e in &coll.entries {
        let eb = e.borrow();
        let _ = writeln!(w, " <Product>");
        let _ = writeln!(w, "  <RecordReference>{}</RecordReference>", eb.id);
        let _ = writeln!(w, "  <NotificationType>03</NotificationType>");
        let _ = writeln!(w, "  <RecordSourceName>Tellico+ 1.0</RecordSourceName>");
        let _ = writeln!(
            w,
            "  <ISBN>{}</ISBN>",
            esc(&eb.field("isbn").replace('-', ""))
        );
        let _ = writeln!(w, "  <ProductForm>BA</ProductForm>");
        let _ = writeln!(w, "  <DistinctiveTitle>{}</DistinctiveTitle>", esc(&eb.field("title")));
        // authors -> contributors
        for author in eb.field("author").split("; ") {
            let author = author.trim();
            if author.is_empty() {
                continue;
            }
            let _ = writeln!(w, "  <Contributor>");
            let _ = writeln!(w, "   <ContributorRole>A01</ContributorRole>");
            let _ = writeln!(w, "   <PersonName>{}</PersonName>", esc(author));
            let _ = writeln!(w, "  </Contributor>");
        }
        let comments = eb.field("comments");
        if !comments.is_empty() {
            let _ = writeln!(w, "  <OtherText>");
            let _ = writeln!(w, "   <TextTypeCode>12</TextTypeCode>");
            let _ = writeln!(w, "   <TextFormat>00</TextFormat>");
            let _ = writeln!(w, "   <Text>{}</Text>", esc(&comments));
            let _ = writeln!(w, "  </OtherText>");
        }
        // covers: png not supported by ONIX
        let cover = eb.field("cover").to_lowercase();
        if cover.ends_with("jpg") || cover.ends_with("jpeg") || cover.ends_with("gif") {
            let format = if cover.ends_with("gif") { "02" } else { "03" };
            let _ = writeln!(w, "  <MediaFile>");
            let _ = writeln!(w, "   <MediaFileTypeCode>04</MediaFileTypeCode>");
            let _ = writeln!(w, "   <MediaFileFormatCode>{}</MediaFileFormatCode>", format);
            let _ = writeln!(w, "   <MediaFileLinkTypeCode>06</MediaFileLinkTypeCode>");
            let _ = writeln!(w, "   <MediaFileLink>images/{}</MediaFileLink>", esc(&eb.field("cover")));
            let _ = writeln!(w, "  </MediaFile>");
        }
        let isbn_clean = eb.field("isbn").replace('-', "");
        if !isbn_clean.is_empty() {
            let _ = writeln!(w, "  <ProductWebsite>");
            let _ = writeln!(w, "   <ProductWebsiteDescription>Amazon</ProductWebsiteDescription>");
            let _ = writeln!(
                w,
                "   <ProductWebsiteLink>http://www.amazon.com/exec/obidos/ASIN/{}</ProductWebsiteLink>",
                esc(&isbn_clean)
            );
            let _ = writeln!(w, "  </ProductWebsite>");
        }
        let publisher = eb
            .field("publisher")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if !publisher.is_empty() {
            let _ = writeln!(w, "  <PublisherName>{}</PublisherName>", esc(&publisher));
        }
        let _ = writeln!(w, " </Product>");
    }
    let _ = writeln!(w, "</ONIXMessage>");
    Ok(w)
}

#[allow(dead_code)]
/// Export as a .zip with onix.xml (+ images/ covers), like the C++ exec().
pub fn export_onix(doc: &Document, path: &std::path::Path, include_images: bool) -> Result<usize, String> {
    use chrono::Local;
    let sent = Local::now().format("%Y%m%d%H%M").to_string();
    let xml = onix_text(doc, &sent)?;
    let file = std::fs::File::create(path)
        .map_err(|e| format!("could not create {}: {}", path.display(), e))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let options: zip::write::FileOptions<()> = zip::write::FileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("onix.xml", options.clone())
        .map_err(|e| e.to_string())?;
    zip.write_all(xml.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut n_images = 0;
    if include_images {
        let img_field = crate::print::cover_field(&doc.collection);
        for e in &doc.collection.entries {
            let eb = e.borrow();
            let cover_id = img_field
                .as_ref()
                .map(|f| eb.field(f))
                .unwrap_or_default();
            if cover_id.is_empty() {
                continue;
            }
            // png is not supported by ONIX
            let lower = cover_id.to_lowercase();
            if !(lower.ends_with("jpg") || lower.ends_with("jpeg") || lower.ends_with("gif")) {
                continue;
            }
            if let Some(img) = doc.images.get(&cover_id) {
                let name = format!("images/{}", cover_id);
                if zip.start_file(name, options.clone()).is_ok() {
                    if zip.write_all(&img.data).is_ok() {
                        n_images += 1;
                    }
                }
            }
        }
    }
    let _ = zip.finish();
    Ok(n_images)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::entry::Entry;

    #[test]
    fn onix_structure() {
        let mut doc = Document::new(CollectionType::Book);
        let id = doc.collection.next_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", "A Book", false);
        e.set_field("author", "Doe, John; Smith, Jane", false);
        e.set_field("isbn", "1-55558-088-2", false);
        e.set_field("publisher", "Digital Press", false);
        e.set_field("comments", "Nice book", false);
        doc.collection.add_entry(e);
        let xml = onix_text(&doc, "202612111200").unwrap();
        assert!(xml.contains("<ONIXMessage>"));
        assert!(xml.contains("<ProductForm>BA</ProductForm>"));
        assert!(xml.contains("<ISBN>1555580882</ISBN>"));
        assert!(xml.contains("<PersonName>Doe, John</PersonName>"));
        assert!(xml.contains("<PublisherName>Digital Press</PublisherName>"));
        assert!(xml.contains("onix-international.dtd"));
        // two contributors
        assert_eq!(xml.matches("<Contributor>").count(), 2);
    }

    #[test]
    fn only_books() {
        let doc = Document::new(CollectionType::Video);
        assert!(onix_text(&doc, "x").is_err());
    }

    #[test]
    fn zip_written() {
        let mut doc = Document::new(CollectionType::Book);
        let id = doc.collection.next_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", "B", false);
        doc.collection.add_entry(e);
        let tmp = std::env::temp_dir().join("tellico-onix-test.zip");
        let n = export_onix(&doc, &tmp, false).unwrap();
        assert_eq!(n, 0); // no images
        let data = std::fs::read(&tmp).unwrap();
        assert!(data.len() > 100);
        assert!(data.starts_with(b"PK"));
        let _ = std::fs::remove_file(&tmp);
    }
}
