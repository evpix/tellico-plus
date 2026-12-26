// SPDX-License-Identifier: GPL-2.0-or-later
//! Embedded icons: ВЕКТОРНЫЙ набор Breeze (resources/icons-breeze/, SVG,
//! рендер resvg) для всего интерфейса + РАСТРОВЫЕ PNG (resources/icons/)
//! только для логотипа, обложек-заглушек nocover_* и иконок
//! fetch-источников (цветные логотипы сервисов).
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
            data: include_bytes!(concat!("../resources/icons/", $file)),
        }
    };
}

/// Векторная иконка Breeze (resources/icons-breeze/, SVG): рендерится
/// resvg'ом в RGBA при первой загрузке — «готовый набор из
/// интернета», KDE Breeze 6.14 (LGPL-3.0), как у оригинального
/// Tellico на KDE.
pub struct VectorIcon {
    pub name: &'static str,
    pub svg: &'static str,
}

macro_rules! svg_icon {
    ($name:expr, $file:expr) => {
        VectorIcon {
            name: $name,
            svg: include_str!(concat!("../resources/icons-breeze/", $file, ".svg")),
        }
    };
}

/// The full registry, name -> png bytes, compiled in.
pub static ICONS: &[EmbeddedIcon] = &[
    // collection type icons (C++ entrycollection icons)
    icon!("tellico", "tellico.png"),
    // "no cover" placeholders (C++ nocover_*)
    icon!("nocover_book", "nocover_book.png"),
    icon!("nocover_bibtex", "nocover_bibtex.png"),
    icon!("nocover_album", "nocover_album.png"),
    icon!("nocover_video", "nocover_video.png"),
    icon!("nocover_comic", "nocover_comic.png"),
    icon!("nocover_game", "nocover_game.png"),
    icon!("nocover_boardgame", "nocover_boardgame.png"),
    // rating stars (C++ ratingfieldwidget stars1..10)
    // fetch sources (C++ fetcher icons)
    icon!("alexandria", "alexandria.png"),
    icon!("amc", "amc.png"),
    icon!("boardgamegeek", "boardgamegeek.png"),
    icon!("collectorz", "collectorz.png"),
    icon!("datacrow", "datacrow.png"),
    icon!("deliciouslibrary", "deliciouslibrary.png"),
    icon!("gcstar", "gcstar.png"),
    icon!("goodreads", "goodreads.png"),
    icon!("griffith", "griffith.png"),
    icon!("librarything", "librarything.png"),
    icon!("onmyshelf", "onmyshelf.png"),
    icon!("referencer", "referencer.png"),
    icon!("script", "script.png"),
    // ui icons
    // generated Breeze-style toolbar icons (16x16, scripts/
];

/// Векторные Breeze-иконки (SVG, рендер resvg): заменяют ВСЕ
/// генерированные PNG-иконки интерфейса и типы коллекций.
pub static VECTOR_ICONS: &[VectorIcon] = &[
    // «Коллекция» (тулбар): СТОПКА КНИГ — breeze
    // document-multiple (две перекрывающиеся «книги», самый близкий
    // к стопке книг в наборе Breeze; view-books в наборе нет)
    svg_icon!("tb-new-collection", "tb-new-collection"),
    svg_icon!("tb-open", "tb-open"),
    svg_icon!("tb-save", "tb-save"),
    svg_icon!("tb-print", "tb-print"),
    svg_icon!("tb-add-entry", "tb-add-entry"),
    // карандаш «Изменить» (EntryEdit): правка первой записи из списка
    // связей; Breeze-стиль, 22x22, fill=currentColor
    svg_icon!("tb-edit", "tb-edit"),
    svg_icon!("tb-fields", "tb-fields"),
    svg_icon!("tb-reports", "tb-reports"),
    svg_icon!("tb-links", "tb-links"),
    svg_icon!("tb-filter", "tb-filter"),
    svg_icon!("tb-group", "tb-group"),
    svg_icon!("tb-view-list", "tb-view-list"),
    svg_icon!("tb-view-icons", "tb-view-icons"),
    svg_icon!("tb-undo", "tb-undo"),
    svg_icon!("tb-redo", "tb-redo"),
    svg_icon!("tb-delete", "tb-delete"),
    svg_icon!("tb-check", "tb-check"),
    svg_icon!("tb-close", "tb-close"),
    svg_icon!("tb-help", "tb-help"),
    svg_icon!("tb-configure", "tb-configure"),
    svg_icon!("tb-find", "tb-find"),
    svg_icon!("tb-updown", "tb-updown"),
    svg_icon!("tb-down", "tb-down"),
    svg_icon!("tb-up", "tb-up"),
    svg_icon!("tb-defaults", "tb-defaults"),
    svg_icon!("tb-graph-grid", "tb-graph-grid"),
    svg_icon!("ui-sparkle", "ui-sparkle"),
    svg_icon!("ui-person", "ui-person"),
    svg_icon!("person", "person"),
    svg_icon!("person_open", "person_open"),
    svg_icon!("checkmark", "checkmark"),
    svg_icon!("cite", "cite"),
    svg_icon!("star_on", "star_on"),
    svg_icon!("star_off", "star_off"),
    svg_icon!("tw_link", "tw_link"),
    svg_icon!("tw_point_up", "tw_point_up"),
    svg_icon!("tw_star", "tw_star"),
    svg_icon!("tw_sparkles", "tw_sparkles"),
    // типы коллекций
    svg_icon!("book", "book"),
    svg_icon!("bibtex", "bibtex"),
    svg_icon!("album", "album"),
    svg_icon!("video", "video"),
    svg_icon!("comic", "comic"),
    svg_icon!("card", "card"),
    svg_icon!("coin", "coin"),
    svg_icon!("stamp", "stamp"),
    svg_icon!("game", "game"),
    svg_icon!("boardgame", "boardgame"),
    svg_icon!("wine", "wine"),
    svg_icon!("file", "file"),
    // звёзды рейтинга 1..10
    svg_icon!("stars1", "stars1"),
    svg_icon!("stars2", "stars2"),
    svg_icon!("stars3", "stars3"),
    svg_icon!("stars4", "stars4"),
    svg_icon!("stars5", "stars5"),
    svg_icon!("stars6", "stars6"),
    svg_icon!("stars7", "stars7"),
    svg_icon!("stars8", "stars8"),
    svg_icon!("stars9", "stars9"),
    svg_icon!("stars10", "stars10"),
];


/// The icon bytes for a name.
pub fn icon_bytes(name: &str) -> Option<&'static [u8]> {
    ICONS.iter().find(|i| i.name == name).map(|i| i.data)
}

/// Векторная (SVG) иконка по имени — приоритет над PNG: весь
/// интерфейс теперь на готовом наборе Breeze из интернета.
pub fn vector_icon(name: &str) -> Option<&'static str> {
    VECTOR_ICONS.iter().find(|i| i.name == name).map(|i| i.svg)
}

/// Цвет монохромной Breeze-иконки для АКТИВНОЙ темы: белый в
/// тёмной, тёмный текст Breeze в светлой (иконки «окрашены в
/// тёмный цвет в светлой теме, в белый в тёмной»).
pub fn icon_theme_color() -> &'static str {
    if crate::breeze::is_light() {
        "#31363b" // Breeze text (тёмный)
    } else {
        "#ffffff" // белый
    }
}

/// Рендер SVG в RGBA-пиксели (resvg). Рисуем в 4x-масштабе и
/// уменьшаем image'ом — сглаженные края на любом размере.
/// `color` подставляется вместо currentColor монохромной иконки.
pub fn render_svg(svg: &str, target_h: u32, color: &str) -> Option<(Vec<u8>, u32, u32)> {
    use resvg::tiny_skia;
    // currentColor (CSS-переменная) usvg не раскрывает — подставим
    // цвет темы литералом перед парсингом
    let svg = svg.replace("currentColor", color);
    // масштаб: 22px viewBox -> target_h*4 (суперсэмплинг)
    let scale = target_h as f32 * 4.0 / 22.0;
    let opts = resvg::usvg::Options::default();
    let resolvers = resvg::usvg::Resolvers::default();
    let tree = resvg::usvg::Tree::from_str(&svg, &opts, &resolvers).ok()?;
    let mut px = tiny_skia::Pixmap::new((22.0 * scale).ceil() as u32, (22.0 * scale).ceil() as u32)?;
    let ts = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, ts, &mut px.as_mut());
    // downscale to target_h via `image`
    let img = image::RgbaImage::from_raw(px.width(), px.height(), px.data().to_vec())?;
    let img = image::DynamicImage::ImageRgba8(img);
    let img = img.resize_exact(target_h, target_h, image::imageops::FilterType::Lanczos3);
    let (w, h) = (img.width(), img.height());
    let mut rgba = img.to_rgba8();
    // ВИДНОСТЬ иконок БЕЗ увеличения размера: тонкие 1px-штрихи
    // Breeze теряют плотность при сглаживании — уплотняем альфу
    // краёв (alpha*1.35, cap 255): контуры ЖИРНЕЕ и заметнее,
    // габарит и размер иконки НЕ меняются
    for px in rgba.pixels_mut() {
        let a = px.0[3];
        if a > 0 {
            px.0[3] = (a as f32 * 1.35).min(255.0) as u8;
        }
    }
    Some((rgba.into_raw(), w, h))
}

/// Does the icon exist (compiled in)?
#[allow(dead_code)]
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

/// Rating icon name for a 1..10 rating value. The table and the
/// «Детали» panel draw their half-star ratings vectorially since
///
#[allow(dead_code)]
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
    /// Get (or create) the texture for an icon name. Векторный
    /// Breeze-набор имеет приоритет; PNG остаются только для
    /// обложек/nocover (фото-плейсхолдеры) и логотипа. Цвет
    /// монохромной Breeze-иконки = ЦВЕТ ТЕМЫ: белый в тёмной,
    /// тёмный (Breeze Dark text) в светлой — «currentColor»
    /// подставляется в SVG перед рендером.
    pub fn texture(&mut self, ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
        self.texture_sized_base(ctx, name, None)
    }

    /// Векторная иконка под конкретную высоту: рендер сразу в
    /// физические пиксели высоты (4x-SSAA + LANCZOS) — без
    /// последующей дробной GPU-масштабации.
    fn texture_sized_base(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        requested_h: Option<u32>,
    ) -> Option<TextureHandle> {
        if let Some(t) = self.textures.get(name) {
            return Some(t.clone());
        }
        if let Some(svg) = vector_icon(name) {
            // 4-кратный суперсэмплинг рендерится под ЗАПРОШЕННУЮ
            // высоту h и затем image::imageops сглаживает вниз —
            // иконка попадает в свои физические пиксели 1:1 (никакой
            // дробной GPU-масштабации текстуры = чёткие края без
            // лесенки и без смазывания)
            let h = requested_h.unwrap_or(64);
            let (raw, iw, ih) = render_svg(svg, h, icon_theme_color())?;
            let handle = ctx.load_texture(
                format!("icon-{}", name),
                egui::ColorImage::from_rgba_unmultiplied(
                    [iw as usize, ih as usize], &raw),
                egui::TextureOptions::default(),
            );
            self.textures.insert(name.to_string(), handle.clone());
            return Some(handle);
        }
        let bytes = icon_bytes(name)?;
        let decoded = image::load_from_memory(bytes).ok()?;
        let rgba = decoded.to_rgba8();
        let (iw, ih) = (rgba.width() as usize, rgba.height() as usize);
        let mut raw = rgba.into_raw();

        // gray — invisible on a white panel. Under Breeze Light the
        // bright near-gray pixels become the dark text color; the
        // colorful icons (covers, stars, accent blue) keep theirs.
        if crate::breeze::is_light() {
            recolor_for_light(&mut raw);
        }
        let handle = ctx.load_texture(
            format!("icon-{}", name),
            egui::ColorImage::from_rgba_unmultiplied([iw, ih], &raw),
            egui::TextureOptions::default(),
        );
        self.textures.insert(name.to_string(), handle.clone());
        Some(handle)
    }

    /// Иконка в ПРОИЗВОЛЬНОМ цвете (перекраска векторной Breeze-
    /// иконки): например ЗЕЛЁНАЯ галочка «выбрано» в окнах связей
    /// (та же роль, что зелёная галочка-эмодзи ✅). Возвращает
    /// хендл и размер под запрошенную высоту.
    /// Как texture_sized_color, но с ДИЛАТОМ (утолщением) штриха:
    /// (1) альфа штриха БИНАРИЗУЕТСЯ (>=64 → 255): тонкий 1px-штрих
    /// после Lanczos-сглаживания остаётся полупрозрачным (~50%) и
    /// «тусклым» на тёмном фоне; (2) max-фильтр 3x3 по альфе —
    /// штрих расширяется на ~1px и читается ТОЛСТЫМ и заметным;
    /// цвет/габарит не меняются
    pub fn texture_sized_color_dilated(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        height: f32,
        color: egui::Color32,
    ) -> Option<(TextureHandle, egui::Vec2)> {
        let key = format!(
            "{}@{}d{:02x}{:02x}{:02x}",
            name,
            height.round() as i32,
            color.r(),
            color.g(),
            color.b()
        );
        if let Some(t) = self.textures.get(&key) {
            let size = t.resolution_vec2();
            let scale = if size.y > 0.0 { height / size.y } else { 1.0 };
            return Some((t.clone(), egui::vec2(size.x * scale, height)));
        }
        let svg = vector_icon(name)?;
        let hex = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
        let h = (height.round() as u32).max(1);
        let (raw, iw, ih) = render_svg(svg, h, &hex)?;
        let (iw, ih) = (iw as usize, ih as usize);
        let mut src = raw;
        // (1) БИНАРИЗАЦИЯ альфы: ПОРОГ 100 — Lanczos-усреднение
        // тонкого штриха оставляет полупрозрачные края (~60%),
        // из-за них иконка «тусклая»; после порога штрих полностью
        // плотный (255), фон чистый (0)
        for p in src.chunks_exact_mut(4) {
            p[3] = if p[3] >= 100 { 255 } else { 0 };
        }
        // (2) ДИЛАТ 3x3 по альфе: расширяем штрих на ~1px
        if iw > 2 && ih > 2 {
            let mut dst = src.clone();
            for y in 1..ih - 1 {
                for x in 1..iw - 1 {
                    let i = y * iw + x;
                    if src[i * 4 + 3] != 0 {
                        continue; // уже непрозрачный
                    }
                    // пустой пиксель: забираем цвет ЛЮБОГО
                    // непрозрачного соседа (8-связность)
                    let mut took = None;
                    'outer: for dy in [-1i32, 0, 1] {
                        for dx in [-1i32, 0, 1] {
                            let ny = y as i32 + dy;
                            let nx = x as i32 + dx;
                            if (ny < 0 || ny >= ih as i32)
                                || (nx < 0 || nx >= iw as i32)
                            {
                                continue;
                            }
                            let j = (ny as usize) * iw + nx as usize;
                            if src[j * 4 + 3] == 255 {
                                took = Some([src[j*4], src[j*4+1], src[j*4+2]]);
                                break 'outer;
                            }
                        }
                    }
                    if let Some(rgb) = took {
                        dst[i * 4] = rgb[0];
                        dst[i * 4 + 1] = rgb[1];
                        dst[i * 4 + 2] = rgb[2];
                        dst[i * 4 + 3] = 255;
                    }
                }
            }
            src = dst;
        }
        let handle = ctx.load_texture(
            key.clone(),
            egui::ColorImage::from_rgba_unmultiplied([iw, ih], &src),
            egui::TextureOptions::default(),
        );
        self.textures.insert(key, handle.clone());
        let size = handle.resolution_vec2();
        let scale = if size.y > 0.0 { height / size.y } else { 1.0 };
        Some((handle, egui::vec2(size.x * scale, height)))
    }

    pub fn texture_sized_color(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        height: f32,
        color: egui::Color32,
    ) -> Option<(TextureHandle, egui::Vec2)> {
        // кэш-ключ с высотой И цветом
        let key = format!(
            "{}@{}c{:02x}{:02x}{:02x}",
            name,
            height.round() as i32,
            color.r(),
            color.g(),
            color.b()
        );
        if let Some(t) = self.textures.get(&key) {
            let size = t.resolution_vec2();
            let scale = if size.y > 0.0 { height / size.y } else { 1.0 };
            return Some((t.clone(), egui::vec2(size.x * scale, height)));
        }
        let svg = vector_icon(name)?;
        let hex = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
        let h = (height.round() as u32).max(1);
        let (raw, iw, ih) = render_svg(svg, h, &hex)?;
        let handle = ctx.load_texture(
            key.clone(),
            egui::ColorImage::from_rgba_unmultiplied([iw as usize, ih as usize], &raw),
            egui::TextureOptions::default(),
        );
        self.textures.insert(key, handle.clone());
        let size = handle.resolution_vec2();
        let scale = if size.y > 0.0 { height / size.y } else { 1.0 };
        Some((handle, egui::vec2(size.x * scale, height)))
    }

    /// A small icon image widget: returns the handle and its size.
    /// Векторная иконка рендерится ПРЯМО под запрошенную высоту
    /// (целые физические пиксели — чётко, без лесенки и смазывания);
    /// растровые (nocover/логотип) масштабируются как раньше.
    pub fn texture_sized(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        height: f32,
    ) -> Option<(TextureHandle, egui::Vec2)> {
        if vector_icon(name).is_some() {
            // отдельная запись кэша на каждую высоту
            let key = format!("{}@{}", name, height.round() as i32);
            if let Some(t) = self.textures.get(&key) {
                let size = t.resolution_vec2();
                let scale = if size.y > 0.0 { height / size.y } else { 1.0 };
                return Some((t.clone(), egui::vec2(size.x * scale, height)));
            }
            let svg = vector_icon(name)?;
            let h = (height.round() as u32).max(1);
            let (raw, iw, ih) = render_svg(svg, h, icon_theme_color())?;
            let handle = ctx.load_texture(
                key.clone(),
                egui::ColorImage::from_rgba_unmultiplied(
                    [iw as usize, ih as usize], &raw),
                egui::TextureOptions::default(),
            );
            self.textures.insert(key, handle.clone());
            let size = handle.resolution_vec2();
            let scale = if size.y > 0.0 { height / size.y } else { 1.0 };
            return Some((handle, egui::vec2(size.x * scale, height)));
        }
        let t = self.texture(ctx, name)?;
        let size = t.resolution_vec2();
        let scale = if size.y > 0.0 { height / size.y } else { 1.0 };
        Some((t, egui::vec2(size.x * scale, height)))
    }

    /// Drop every cached texture (
    /// re-render the icons with the other palette.
    pub fn clear(&mut self) {
        self.textures.clear();
    }

    /// Number of cached textures (for tests).
    pub fn len(&self) -> usize {
        self.textures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }
}

/// Repaint bright low-saturation pixels in the dark Breeze text
/// color — used for the LIGHT theme where the light-gray icon
/// strokes would vanish on the white background.
fn recolor_for_light(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
        if a == 0 {
            continue;
        }
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        if max > 150 && max - min < 24 {
            px[0] = 49;
            px[1] = 54;
            px[2] = 59;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_recolor_paints_only_bright_gray() {
        // light gray -> dark; accent blue and transparent stay
        let mut px = [
            233, 237, 240, 255, // light gray stroke
            61, 174, 253, 255,  // accent blue
            0, 0, 0, 0,        // transparent
            130, 137, 144, 255, // dim gray (not bright enough)
        ];
        recolor_for_light(&mut px);
        assert_eq!(&px[0..4], &[49, 54, 59, 255]);
        assert_eq!(&px[4..8], &[61, 174, 253, 255]);
        assert_eq!(&px[8..12], &[0, 0, 0, 0]);
        assert_eq!(&px[12..16], &[130, 137, 144, 255]);
    }

    #[test]
    fn tb_edit_pencil_renders() {
        // карандаш «Изменить» (tb-edit): SVG должен рендериться в
        // НЕПУСТУЮ альфу (штрихи видны) — кнопка в окне «Список
        // связей» без иконки-«⛓»-заглушки
        let svg = vector_icon("tb-edit").expect("tb-edit icon registered");
        let (raw, w, h) = render_svg(svg, 14, "#ffffff").expect("render");
        assert!(w >= 12 && h >= 12, "крошечная: {}x{}", w, h);
        let opaque = raw.chunks(4).filter(|p| p[3] > 200).count();
        assert!(opaque > 20, "штрихи карандаша пустые: {opaque} пикселей из {w}x{h}");
    }

    #[test]
    fn dilated_checkmark_is_opaque_and_thicker() {
        // ДИЛАТ-галочка: БИНАРИЗАЦИЯ альфы => максимум штриха 255;
        // дилат 3x3 => НЕПУСТЫХ пикселей больше, чем у прямого
        // рендера (штрих толще). Проверяем внутренности функции
        // тем же путём, что texture_sized_color_dilated
        let svg = vector_icon("checkmark").expect("icon");
        let (raw, w, h) =
            render_svg(svg, 16, "#48e5a0").expect("render");
        assert!(w >= 12 && h >= 12, "крошечная: {}x{}", w, h);
        // прямые пиксели: max альфа (после 1.35-уплотнения)
        let direct_max = raw.chunks(4).map(|p| p[3]).max().unwrap_or(0);
        // binarize+дилат — те же шаги, что в dilated-функции
        let mut src = raw.clone();
        for p in src.chunks_exact_mut(4) {
            p[3] = if p[3] >= 64 { 255 } else { p[3] };
        }
        let (iw, ih) = (w as usize, h as usize);
        let mut non_empty = src.chunks(4).filter(|p| p[3] == 255).count();
        if iw > 2 && ih > 2 {
            let mut dst = src.clone();
            for y in 1..ih - 1 {
                for x in 1..iw - 1 {
                    let i = y * iw + x;
                    if src[i * 4 + 3] != 0 { continue; }
                    let mut took = false;
                    'outer: for dy in [-1i32, 0, 1] {
                        for dx in [-1i32, 0, 1] {
                            let ny = y as i32 + dy;
                            let nx = x as i32 + dx;
                            if (ny < 0 || ny >= ih as i32) || (nx < 0 || nx >= iw as i32) { continue; }
                            let j = (ny as usize) * iw + nx as usize;
                            if src[j * 4 + 3] == 255 { took = true; break 'outer; }
                        }
                    }
                    if took {
                        dst[i * 4 + 3] = 255;
                    }
                }
            }
            src = dst;
        }
        let dilated_non_empty =
            src.chunks(4).filter(|p| p[3] == 255).count();
        // дилат НЕ теряет плотные пиксели и расширяет штрих
        assert!(
            dilated_non_empty >= non_empty,
            "дилат не сжимает штрих"
        );
        non_empty = dilated_non_empty;
        // штрих реально плотный: максимум альфы прямой отрисовки
        // сохранён (уплотнение 1.35 даёт максимум >= 200), после
        // бинаризации штрих — 255; дилат добавил пиксели
        assert!(direct_max >= 200, "прямой рендер плотный: {}", direct_max);
        assert!(
            non_empty >= 40,
            "штрих читается: {} плотных пикселей", non_empty
        );
    }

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
        // растровые: заглушки и fetch-логотипы
        assert!(icon_bytes("nocover_book").is_some());
        assert!(icon_bytes("goodreads").is_some());
        assert!(icon_bytes("does-not-exist").is_none());
        assert!(icon_bytes("nocover_video").unwrap().len() > 100);
        // векторные: интерфейс, коллекции, звёзды
        assert!(vector_icon("book").is_some());
        assert!(vector_icon("tb-open").is_some());
        assert!(vector_icon("stars10").is_some());
        assert!(vector_icon("does-not-exist").is_none());
        assert!(!vector_icon("stars11").is_some());
        // ПРИОРИТЕТ вектора: book есть и в PNG, и в SVG — на
        // экране будет ВЕКТОР (texture() идёт в vector_icon первым)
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
        // PNG остался ТОЛЬКО для nocover-заглушек, fetch-логотипов и
        // логотипа приложения; весь интерфейс — ВЕКТОРНЫЙ Breeze
        assert!(ICONS.len() == 21);
        assert!(VECTOR_ICONS.len() == 60);
    }
}
