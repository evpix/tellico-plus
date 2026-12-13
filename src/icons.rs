// SPDX-License-Identifier: GPL-2.0-or-later
//! Embedded icons — the repo's icons/ directory compiled into the
//! binary (the C++ version installed them as KDE resources; here
//! include_bytes! carries every icon so the app is self-contained).
//!
//! Usage mirrors the C++ IconManager: a name like "book" or
//! "nocover_video" resolves to decoded image data + a texture handle.

use eframe::egui;
use eframe::egui::TextureHandle;

/// One embedded icon: (name, bytes).
pub struct EmbeddedIcon {
    pub name: &'static str,
    pub data: &'static [u8],
}

macro_rules! icon {
    ($name:expr, $file:expr) => {
        EmbeddedIcon {
            name: $name,
            data: include_bytes!(concat!("../icons/", $file)),
        }
    };
}

/// The full registry, name -> png bytes, compiled in.
pub static ICONS: &[EmbeddedIcon] = &[
    // colored Twemoji PNGs (egui renders font emoji glyphs
    // monochrome — CBDT/COLR tables are unsupported — so the UI emoji
    // are drawn as color PNG icons instead)
    icon!("tw-books", "tw_books.png"),
    icon!("tw-sparkles", "tw_sparkles.png"),
    icon!("tw-point-up", "tw_point_up.png"),
    icon!("tw-link", "tw_link.png"),
    icon!("tw-star", "tw_star.png"),
    icon!("tw-person", "tw_person.png"),
    // collection type icons (C++ entrycollection icons)
    icon!("tellico", "tellico.png"),
    icon!("book", "book.png"),
    icon!("bibtex", "bibtex.png"),
    icon!("album", "album.png"),
    icon!("video", "video.png"),
    icon!("comic", "comic.png"),
    icon!("coin", "coin.png"),
    icon!("stamp", "stamp.png"),
    icon!("card", "card.png"),
    icon!("game", "game.png"),
    icon!("boardgame", "boardgame.png"),
    icon!("wine", "wine.png"),
    icon!("file", "file.png"),
    // "no cover" placeholders (C++ nocover_*)
    icon!("nocover_book", "nocover_book.png"),
    icon!("nocover_bibtex", "nocover_bibtex.png"),
    icon!("nocover_album", "nocover_album.png"),
    icon!("nocover_video", "nocover_video.png"),
    icon!("nocover_comic", "nocover_comic.png"),
    icon!("nocover_game", "nocover_game.png"),
    icon!("nocover_boardgame", "nocover_boardgame.png"),
    // rating stars (C++ ratingfieldwidget stars1..10)
    icon!("stars1", "stars1.png"),
    icon!("stars2", "stars2.png"),
    icon!("stars3", "stars3.png"),
    icon!("stars4", "stars4.png"),
    icon!("stars5", "stars5.png"),
    icon!("stars6", "stars6.png"),
    icon!("stars7", "stars7.png"),
    icon!("stars8", "stars8.png"),
    icon!("stars9", "stars9.png"),
    icon!("stars10", "stars10.png"),
    icon!("star_on", "star_on.png"),
    icon!("star_off", "star_off.png"),
    // fetch sources (C++ fetcher icons)
    icon!("alexandria", "alexandria.png"),
    icon!("amc", "amc.png"),
    icon!("boardgamegeek", "boardgamegeek.png"),
    icon!("collectorz", "collectorz.png"),
    icon!("datacrow", "datacrow.png"),
    icon!("deliciouslibrary", "deliciouslibrary.png"),
    icon!("discogs", "discogs.png"),
    icon!("gcstar", "gcstar.png"),
    icon!("goodreads", "goodreads.png"),
    icon!("griffith", "griffith.png"),
    icon!("librarything", "librarything.png"),
    icon!("onmyshelf", "onmyshelf.png"),
    icon!("referencer", "referencer.png"),
    icon!("script", "script.png"),
    icon!("sru", "sru.png"),
    // ui icons
    icon!("checkmark", "checkmark.png"),
    icon!("cite", "cite.png"),
    icon!("person", "person.png"),
    icon!("person_open", "person-open.png"),
    // generated Breeze-style toolbar icons (16x16, scripts/
    // gen_toolbar_icons.py) — match the C++ KDE actions
    icon!("tb-new-collection", "tb-new-collection.png"),
    icon!("tb-open", "tb-open.png"),
    icon!("tb-save", "tb-save.png"),
    icon!("tb-print", "tb-print.png"),
    icon!("tb-add-entry", "tb-add-entry.png"),
    icon!("tb-fields", "tb-fields.png"),
    icon!("tb-reports", "tb-reports.png"),
    icon!("tb-filter", "tb-filter.png"),
    icon!("tb-group", "tb-group.png"),
    icon!("tb-view-list", "tb-view-list.png"),
    icon!("tb-view-icons", "tb-view-icons.png"),
    icon!("tb-undo", "tb-undo.png"),
    icon!("tb-redo", "tb-redo.png"),
    icon!("tb-delete", "tb-delete.png"),
    icon!("tb-check", "tb-check.png"),
    icon!("tb-close", "tb-close.png"),
    icon!("tb-help", "tb-help.png"),
    icon!("tb-configure", "tb-configure.png"),
    icon!("tb-find", "tb-find.png"),
    icon!("tb-up", "tb-up.png"),
    icon!("tb-down", "tb-down.png"),
    icon!("tb-updown", "tb-updown.png"),
    icon!("tb-defaults", "tb-defaults.png"),
];

/// The icon bytes for a name.
pub fn icon_bytes(name: &str) -> Option<&'static [u8]> {
    ICONS.iter().find(|i| i.name == name).map(|i| i.data)
}

/// Does the icon exist (compiled in)?
pub fn has_icon(name: &str) -> bool {
    ICONS.iter().any(|i| i.name == name)
}

/// The icon name for a collection type ("book", "album", …), used for
/// the window icon and collection-type pickers.
pub fn icon_for_collection(coll_type: i64) -> &'static str {
    use crate::data::collection::CollectionType;
    match crate::data::collection::CollectionType::from_int(coll_type) {
        CollectionType::Book | CollectionType::Bibtex => "book",
        CollectionType::Album => "album",
        CollectionType::Video => "video",
        CollectionType::ComicBook => "comic",
        CollectionType::Coin => "coin",
        CollectionType::Stamp => "stamp",
        CollectionType::Card => "card",
        CollectionType::Game => "game",
        CollectionType::BoardGame => "boardgame",
        CollectionType::Wine => "wine",
        CollectionType::File => "file",
        _ => "tellico",
    }
}

/// The "no cover" placeholder icon for a collection type.
pub fn nocover_icon(coll_type: i64) -> &'static str {
    use crate::data::collection::CollectionType;
    match crate::data::collection::CollectionType::from_int(coll_type) {
        CollectionType::Book => "nocover_book",
        CollectionType::Bibtex => "nocover_bibtex",
        CollectionType::Album => "nocover_album",
        CollectionType::Video => "nocover_video",
        CollectionType::ComicBook => "nocover_comic",
        CollectionType::Game => "nocover_game",
        CollectionType::BoardGame => "nocover_boardgame",
        _ => "nocover_book",
    }
}

/// Rating icon name for a 1..10 rating value.
pub fn rating_icon(rating: i64) -> String {
    format!("stars{}", rating.clamp(1, 10))
}

/// A texture cache for embedded icons: load once per name, keep the
/// handle for the app's lifetime.
#[derive(Default)]
pub struct IconCache {
    textures: std::collections::HashMap<String, TextureHandle>,
}

impl IconCache {
    /// Get (or create) the texture for an icon name.
    pub fn texture(&mut self, ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
        if let Some(t) = self.textures.get(name) {
            return Some(t.clone());
        }
        let bytes = icon_bytes(name)?;
        let decoded = image::load_from_memory(bytes).ok()?;
        let rgba = decoded.to_rgba8();
        let handle = ctx.load_texture(
            format!("icon-{}", name),
            egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                &rgba.into_raw(),
            ),
            egui::TextureOptions::default(),
        );
        self.textures.insert(name.to_string(), handle.clone());
        Some(handle)
    }

    /// A small icon image widget: returns the handle and its size.
    pub fn texture_sized(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        height: f32,
    ) -> Option<(TextureHandle, egui::Vec2)> {
        let t = self.texture(ctx, name)?;
        let size = t.size_vec2();
        let scale = if size.y > 0.0 { height / size.y } else { 1.0 };
        Some((t, egui::vec2(size.x * scale, height)))
    }

    /// Number of cached textures (for tests).
    pub fn len(&self) -> usize {
        self.textures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_icons_embedded() {
        // every registered icon decodes
        for i in ICONS {
            let decoded = image::load_from_memory(i.data);
            assert!(
                decoded.is_ok(),
                "icon {} does not decode",
                i.name
            );
        }
    }

    #[test]
    fn icon_lookup() {
        assert!(icon_bytes("book").is_some());
        assert!(icon_bytes("does-not-exist").is_none());
        assert!(has_icon("stars10"));
        assert!(!has_icon("stars11"));
        assert!(icon_bytes("nocover_video").unwrap().len() > 100);
    }

    #[test]
    fn collection_icons() {
        assert_eq!(icon_for_collection(2), "book"); // Book
        assert_eq!(icon_for_collection(3), "video");
        assert_eq!(icon_for_collection(4), "album");
        assert_eq!(nocover_icon(4), "nocover_album");
        assert_eq!(rating_icon(7), "stars7");
        assert_eq!(rating_icon(99), "stars10");
        assert_eq!(rating_icon(-2), "stars1");
    }

    #[test]
    fn icon_count() {
        // 47 icons listed of 67 files: the window-app icons and the
        // remaining sources are addressed separately
        assert!(ICONS.len() >= 40);
    }
}
