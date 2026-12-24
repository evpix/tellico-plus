// SPDX-License-Identifier: GPL-2.0-or-later
//! Breeze visual style for Tellico+ — matches the KDE Tellico
//! screenshots: panel colors, accent, selection highlight.
//!
//! Light; the Settings dialog switches between them live.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui;

/// The full palette of one Breeze theme.
pub struct Pal {
    /// main window / menu / toolbar background
    pub bg_window: egui::Color32,
    /// dialog window background
    pub bg_panel: egui::Color32,
    /// input fields, table cells
    pub bg_field: egui::Color32,
    pub accent: egui::Color32,
    pub text: egui::Color32,
    pub text_dim: egui::Color32,
    pub selection: egui::Color32,
    pub warning: egui::Color32,
    #[allow(dead_code)]
    pub negative: egui::Color32,
}

/// Breeze Dark palette (KDE color scheme values).
pub const DARK: Pal = Pal {
    bg_window: egui::Color32::from_rgb(49, 54, 59),   // #31363b
    bg_panel: egui::Color32::from_rgb(42, 46, 50),    // #2a2e32
    bg_field: egui::Color32::from_rgb(31, 34, 38),    // #1f2226
    accent: egui::Color32::from_rgb(29, 153, 243),    // #1d99f3
    text: egui::Color32::from_rgb(233, 237, 240),     // #e9edf0
    text_dim: egui::Color32::from_rgb(130, 137, 144), // #828990
    selection: egui::Color32::from_rgb(42, 100, 166),
    warning: egui::Color32::from_rgb(246, 185, 61),
    negative: egui::Color32::from_rgb(239, 107, 100),
};

/// Breeze Light palette (KDE Breeze Light color scheme values).
pub const LIGHT: Pal = Pal {
    bg_window: egui::Color32::from_rgb(239, 240, 241), // #eff0f1
    bg_panel: egui::Color32::from_rgb(252, 252, 252),  // #fcfcfc
    bg_field: egui::Color32::from_rgb(252, 252, 252),  // #fcfcfc
    accent: egui::Color32::from_rgb(61, 174, 233),     // #3daee9
    text: egui::Color32::from_rgb(49, 54, 59),         // #31363b
    text_dim: egui::Color32::from_rgb(127, 140, 155),  // #7f8c9b
    selection: egui::Color32::from_rgb(61, 174, 233), // #3daee9
    warning: egui::Color32::from_rgb(246, 185, 61),
    negative: egui::Color32::from_rgb(218, 73, 58),    // #da4453
};

static LIGHT_MODE: AtomicBool = AtomicBool::new(false);

/// True when the Breeze Light theme is active.
pub fn is_light() -> bool {
    LIGHT_MODE.load(Ordering::Relaxed)
}

/// Switch the global theme flag (no style application — used at
/// startup BEFORE any context exists; the Settings dialog also calls
/// `apply` right after to restyle live).
pub fn set_light_mode(light: bool) {
    LIGHT_MODE.store(light, Ordering::Relaxed);
}

/// The palette of the ACTIVE theme (dark by default).
/// СПЛОШНОЙ фон выделенной строки (эталон 19_07):
/// 61,174,253 @ 96 — на bg (49,54,59) даёт (42,100,166)
pub const BREEZE_SEL_FILL: egui::Color32 =
    egui::Color32::from_rgba_premultiplied(61, 174, 253, 96);

/// Фон строки под НАВЕДЕНИЕМ (эталон): 61,174,253 @ 38 —
/// на bg (49,54,59) даёт серый (64,64,64), «прозрачная» карточка
pub const BREEZE_HOV_FILL: egui::Color32 =
    egui::Color32::from_rgba_premultiplied(61, 174, 253, 38);

/// Рамка hover-карточки (эталон): яркий Breeze-blue 29,153,243
pub const BREEZE_HOV_STROKE: egui::Color32 = egui::Color32::from_rgb(29, 153, 243);

pub fn pal() -> &'static Pal {
    if is_light() {
        &LIGHT
    } else {
        &DARK
    }
}

/// Apply the ACTIVE Breeze theme to an egui context (dark by default;
/// Breeze Light when the Settings dialog switched to it).
pub fn apply(ctx: &egui::Context) {
    if is_light() {
        apply_light(ctx);
    } else {
        apply_dark(ctx);
    }
    // В САМОМ КОНЦЕ — ПОСЛЕ apply_dark/light (их set_theme/set_style_of
    // может перезаписать стиль): скроллбар прилегает к краю панели
    // (без 10-15px зазора), а ХЕНДЛ красится цветом текста —
    // светло-серый на тёмной теме, тёмный на светлой: отчётливо
    // виден (дефолтные цвета сливались с фоном в обеих темах)
    ctx.all_styles_mut(|s| {
        // ГОРИЗОНТАЛЬНЫЙ РАЗДЕЛИТЕЛЬ ПОД КОЛОНКАМИ таблицы: линия
        // под заголовком (header_stroke), всегда видимая —
        // дефолтная в применённом стиле близка к нулю
        let line = if is_light() {
            egui::Color32::from_rgb(150, 155, 161) // Breeze светлая линия
        } else {
            egui::Color32::from_rgb(63, 68, 74) // Breeze тёмная линия
        };
        s.visuals.table.header_stroke = egui::Stroke::new(1.0, line);
        s.visuals.table.column_stroke = egui::Stroke::new(1.0, line);
        // ШАХМАТНЫЙ ФОН списка записей (как Krusader): ЧЁТНЫЕ строки
        // чуть СВЕТЛЕЕ, нечётные — базовый фон; чередование через
        // запись до конца списка, на всю ширину (пример из вложения
        // example_background.png: 56/56/56 и 46/46/46)
        s.visuals.table.striped = true;
        s.visuals.table.stripe_fill = Some(if is_light() {
            // светлая тема: полоса чуть ТЕМНЕЕ фона (пример 46 vs 56)
            egui::Color32::from_rgb(244, 245, 247)
        } else {
            // тёмная тема: полоса чуть СВЕТЛЕЕ фона (56 vs 46 в примере)
            egui::Color32::from_rgb(57, 62, 68)
        });
        // ВЫДЕЛЕНИЕ (hover/selected) НА ВСЮ ширину строки таблицы —
        // заливка ЯВНАЯ и постоянная (не «растёт» с контентом):
        // Breeze selection 61,174,253 с прозрачностью
        let sel = egui::Color32::from_rgba_premultiplied(61, 174, 253, 96);
        let hov = if is_light() {
            egui::Color32::from_rgba_premultiplied(61, 174, 253, 28)
        } else {
            egui::Color32::from_rgba_premultiplied(61, 174, 253, 38)
        };
        s.visuals.table.hovered_row_fill = Some(hov);
        s.visuals.table.selected_row_fill = Some(sel);
        // FLOATING с постоянной полупрозрачной полосой: трек
        // прозрачен (никогда не сливается с фоном), хендл — цвет
        // текста (foreground), всегда видим; при наведении
        // расширяется до полной ширины
        let mut scroll = egui::style::ScrollStyle::floating();
        scroll.bar_inner_margin = 0.0;
        // РАСПОЛОЖЕНИЕ ХЕНДЛА ПЛАВАЮЩЕГО СКРОЛЛА: egui рисует хендл
        // у max_cross = clip.max - outer_margin, где clip — КРАЙ
        // СВОЕГО контейнера. Панели (группы, просмотра) держат
        // хендл у края СВОЕЙ панели; таблица — у края СВОЕЙ зоны,
        // НЕ «наполовину под панелью просмотра»: полоса рисуется
        // ВНУТРИ clip-прямоугольника контейнера и соседнюю панель
        // не перекрывает. outer=0 => полоса у самого края, зазор 0;
        // полосе нужен 6px-отступ от края панели => СДВИГ делаем не
        // margin (он двигает ВНУТРЬ контент), а внешним отступом
        // хендла: -(-6) невозможно; поэтому 6px держим через
        // bar_width и floating_allocated_width (полоса не заходит
        // за границу, а зазор остаётся ≤6px в покое)
        // ЕДИНЫЙ ОТСТУП ХЕНДЛА от края контейнера: 6px. Хендл
        // рисуется у max_cross = clip.max - outer_margin, где
        // clip.max — край зоны КОНТЕНТА панели (группы, таблица,
        // просмотр записи). outer=6 => полоса кончается за 6px
        // до края СВОЕЙ панели: у групп — 6px от правого края
        // панели групп, у списка записей — 6px от панели просмотра
        // (никогда «наполовину под» соседней панелью: max_cross
        // отсчитывается от clip СВОЕГО контейнера, сосед не
        // перекрывается)
        scroll.bar_outer_margin = 6.0;
        scroll.floating_width = 3.0; // тонкая полоса в покое
        scroll.floating_allocated_width = 0.0;
        scroll.dormant_handle_opacity = 0.55;
        scroll.dormant_background_opacity = 0.0;
        scroll.foreground_color = true;
        s.spacing.scroll = scroll;
    });
}

/// Apply the Breeze Dark visuals to an egui context.

/// The three text sizes from the Settings dialog (textsize.rs):
/// Button — the button text; Body/Small/Heading/Monospace — the panels
/// and windows; the Name("field") style — the entry fields.
fn apply_text_sizes(style: &mut egui::Style) {
    let btn = crate::textsize::button();
    let pnl = crate::textsize::panel();
    let fld = crate::textsize::field();
    let ts = &mut style.text_styles;
    for (k, size) in [
        (egui::TextStyle::Button, btn),
        (egui::TextStyle::Body, pnl),
        (egui::TextStyle::Small, pnl - 2.0),
        (egui::TextStyle::Heading, pnl + 4.0),
        (egui::TextStyle::Monospace, pnl),
        (egui::TextStyle::Name("field".into()), fld),
    ] {
        ts.insert(k, egui::FontId::proportional(size));
    }
}

fn apply_dark(ctx: &egui::Context) {
    // egui 0.38: styles are per-theme; the app is always Breeze Dark
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let v = &mut style.visuals;

    // Breeze panel colors
    v.panel_fill = DARK.bg_window;
    v.window_fill = DARK.bg_panel;
    v.faint_bg_color = DARK.bg_window;
    v.extreme_bg_color = DARK.bg_field;
    v.code = egui::style::CodeVisuals {
        bg_color: DARK.bg_field,
        ..v.code
    };
    v.widgets = widget_styles_dark();
    for wv in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        wv.corner_radius = egui::CornerRadius::same(4);
    }
    v.selection = egui::style::Selection {
        bg_fill: DARK.selection,
        // the color of the SELECTED TEXT itself: white on the dark
        // blue selection background (was the accent blue — hard to
        // read)
        stroke: egui::Stroke::new(1.0, egui::Color32::WHITE),
    };
    v.hyperlink_color = DARK.accent;

    // — above, below, left and right — so the main window looks
    // evenly spaced
    style.spacing.item_spacing = egui::vec2(4.0, 4.0);
    style.spacing.button_padding = egui::vec2(4.0, 4.0);
    style.spacing.menu_margin = egui::Margin::same(4);
    // Breeze-ish rounding
    v.window_corner_radius = egui::CornerRadius::same(6);
    v.menu_corner_radius = egui::CornerRadius::same(6);
    // hover/active Breeze blue
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, DARK.accent);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, DARK.accent);
    apply_text_sizes(&mut style);
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// Apply the Breeze Light visuals to an egui context (
fn apply_light(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Light);
    let mut style = (*ctx.style_of(egui::Theme::Light)).clone();
    let v = &mut style.visuals;

    v.panel_fill = LIGHT.bg_window;
    v.window_fill = LIGHT.bg_panel;
    v.faint_bg_color = LIGHT.bg_window;
    v.extreme_bg_color = LIGHT.bg_field;
    v.code = egui::style::CodeVisuals {
        bg_color: LIGHT.bg_field,
        ..v.code
    };
    v.widgets = widget_styles_light();
    for wv in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        wv.corner_radius = egui::CornerRadius::same(4);
    }
    v.selection = egui::style::Selection {
        bg_fill: LIGHT.selection,
        // the SELECTED TEXT stays white on the blue selection
        stroke: egui::Stroke::new(1.0, egui::Color32::WHITE),
    };
    v.hyperlink_color = LIGHT.accent;
    // the same uniform 4px padding as the dark theme
    style.spacing.item_spacing = egui::vec2(4.0, 4.0);
    style.spacing.button_padding = egui::vec2(4.0, 4.0);
    style.spacing.menu_margin = egui::Margin::same(4);
    v.window_corner_radius = egui::CornerRadius::same(6);
    v.menu_corner_radius = egui::CornerRadius::same(6);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, LIGHT.accent);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, LIGHT.accent);
    apply_text_sizes(&mut style);
    ctx.set_style_of(egui::Theme::Light, style);
}

fn widget_styles_dark() -> egui::style::Widgets {
    let mut w = egui::style::Widgets::dark();
    // Breeze buttons: transparent bg, light frame on hover
    let line = egui::Color32::from_rgb(63, 68, 74);
    w.noninteractive.bg_fill = DARK.bg_window;
    w.noninteractive.bg_stroke = egui::Stroke::new(1.0, line);
    w.inactive.bg_fill = DARK.bg_window;
    w.inactive.bg_stroke = egui::Stroke::new(1.0, line);
    w.hovered.bg_fill = egui::Color32::from_rgb(60, 66, 72);
    w.hovered.bg_stroke = egui::Stroke::new(1.0, DARK.accent);
    w.active.bg_fill = egui::Color32::from_rgb(43, 122, 196);
    w.active.bg_stroke = egui::Stroke::new(1.0, DARK.accent);
    w.open.bg_fill = DARK.bg_window;
    w.open.bg_stroke = egui::Stroke::new(1.0, DARK.accent);
    w
}

fn widget_styles_light() -> egui::style::Widgets {
    let mut w = egui::style::Widgets::light();
    // Breeze Light buttons: light gray bg, gray frame, blue hover
    let line = egui::Color32::from_rgb(194, 199, 206); // #c2c7ce
    w.noninteractive.bg_fill = LIGHT.bg_window;
    w.noninteractive.bg_stroke = egui::Stroke::new(1.0, line);
    w.inactive.bg_fill = LIGHT.bg_window;
    w.inactive.bg_stroke = egui::Stroke::new(1.0, line);
    w.hovered.bg_fill = egui::Color32::from_rgb(227, 233, 238);
    w.hovered.bg_stroke = egui::Stroke::new(1.0, LIGHT.accent);
    w.active.bg_fill = egui::Color32::from_rgb(61, 174, 233);
    w.active.bg_stroke = egui::Stroke::new(1.0, LIGHT.accent);
    w.open.bg_fill = LIGHT.bg_window;
    w.open.bg_stroke = egui::Stroke::new(1.0, LIGHT.accent);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(c: egui::Color32) -> u32 {
        (c.r() as u32 * 299 + c.g() as u32 * 587 + c.b() as u32 * 114) / 1000
    }

    #[test]
    fn palette_dark_is_dark() {
        // the three main backgrounds must be dark and field darkest
        assert!(l(DARK.bg_window) < 80);
        assert!(l(DARK.bg_panel) < 80);
        assert!(l(DARK.bg_field) < l(DARK.bg_window));
        assert_eq!(DARK.accent.r(), 29);
        assert_eq!(DARK.accent.g(), 153);
        assert_eq!(DARK.accent.b(), 243);
        // pal() returns DARK while the light mode is off
        set_light_mode(false);
        assert!(!is_light());
        assert_eq!(pal().bg_window, DARK.bg_window);
    }

    #[test]
    fn palette_light_is_light() {
        // the light backgrounds are bright, the text is dark
        assert!(l(LIGHT.bg_window) > 200);
        assert!(l(LIGHT.bg_panel) > 240);
        assert!(l(LIGHT.text) < 80);
        assert!(l(LIGHT.text_dim) < 200);
        // the flag flips pal()
        set_light_mode(true);
        assert!(is_light());
        assert_eq!(pal().bg_window, LIGHT.bg_window);
        set_light_mode(false);
    }
}
