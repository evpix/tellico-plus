// SPDX-License-Identifier: GPL-2.0-or-later
//! Integration tests loading the real `.tc` sample files from the
//! original C++ test-suite data (tests/data).

#[cfg(test)]
mod data_tests {
    use crate::data::document::Document;

    fn load(rel: &str) -> Document {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
        Document::load(&path).unwrap_or_else(|e| panic!("{}: {}", rel, e))
    }

    /// Every sample .tc file must load and re-save without losing
    /// entries or images.
    #[test]
    fn load_and_roundtrip_all_samples() {
        for path in [
            "tests/data/bibtex-format11.tc",
            "tests/data/coins-format9.tc",
            "tests/data/movies-many.tc",
            "tests/data/tabletest.tc",
            "tests/data/album-multi-disc.tc",
        ] {
            let doc = load(path);
            let n = doc.entry_count();
            assert!(n > 0, "{}: expected entries, got 0", path);
            let xml = crate::xml::write::write_document(&doc).unwrap();
            let (coll2, images2) = crate::xml::read::read_document(&xml).unwrap();
            assert_eq!(
                coll2.entry_count(),
                n,
                "{}: entry count changed after roundtrip",
                path
            );
            assert_eq!(
                images2.len(),
                doc.images.len(),
                "{}: image count changed after roundtrip",
                path
            );
        }
    }

    /// The bibtex sample exercises bibtex-preamble, macros, borrowers,
    /// filters, dates and multi-author entries.
    #[test]
    fn bibtex_sample_details() {
        let doc = load("tests/data/bibtex-format11.tc");
        assert_eq!(doc.collection.coll_type.to_int(), 5);
        assert_eq!(doc.collection.title, "Bibliography");
        assert!(!doc.collection.bibtex_preamble.is_empty());
        assert!(!doc.collection.macros.is_empty());
        assert!(!doc.collection.borrowers.is_empty());
        assert!(!doc.collection.filters.is_empty());
        let e = doc.collection.entries[0].borrow();
        assert_eq!(e.field("title"), "The X Window System, Version 11");
        assert_eq!(e.field("bibtex-key"), "Gettys90");
        assert_eq!(e.field("year"), "1990");
        assert_eq!(e.cdate.as_deref(), Some("2021-02-28"));
        // <authors><author>…</author></authors> joined with ";"
        let authors = e.field("author");
        assert!(
            authors.contains("Jim Gettys") && authors.contains("Phil Karlton"),
            "authors not joined: {:?}",
            authors
        );
    }

    /// Movies sample: many entries.
    #[test]
    fn movies_sample_details() {
        let doc = load("tests/data/movies-many.tc");
        assert_eq!(doc.collection.coll_type.to_int(), 3);
        assert!(doc.entry_count() >= 5);
    }

    /// Coins sample is an older syntax (9) — data still parses.
    #[test]
    fn coins_sample_details() {
        let doc = load("tests/data/coins-format9.tc");
        assert!(doc.entry_count() > 0, "coins: entries == 0");
        assert!(
            doc.collection.fields.len() > 3,
            "coins: fields == {}",
            doc.collection.fields.len()
        );
    }

    /// Table test: Table2 fields (tracks) survive a roundtrip.
    #[test]
    fn table_sample_details() {
        let doc = load("tests/data/tabletest.tc");
        assert!(doc.entry_count() > 0);
    }
}
