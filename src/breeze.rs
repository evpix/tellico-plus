// SPDX-License-Identifier: GPL-2.0-or-later
//! Breeze Dark visual style for Tellico+ — matches the KDE Tellico
//! screenshots: panel colors, accent #1d99f3, selection highlight.

use eframe::egui;

/// Breeze Dark palette (KDE color scheme values).
pub const BG_WINDOW: egui::Color32 = egui::Color32::from_rgb(49, 54, 59); // #31363b
pub const BG_PANEL: egui::Color32 = egui::Color32::from_rgb(42, 46, 50); // #2a2e32
pub const BG_FIELD: egui::Color32 = egui::Color32::from_rgb(31, 34, 38); // #1f2226
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(29, 153, 243); // #1d99f3
pub const TEXT: egui::Color32 = egui::Color32::from_rgb(233, 237, 240); // #e9edf0
pub const TEXT_DIM: egui::Color32 = egui::Color32::from_rgb(130, 137, 144); // #828990
pub const SELECTION: egui::Color32 = egui::Color32::from_rgb(42, 100, 166);
#[allow(dead_code)]
pub const WARNING: egui::Color32 = egui::Color32::from_rgb(246, 185, 61);
#[allow(dead_code)]
pub const NEGATIVE: egui::Color32 = egui::Color32::from_rgb(239, 107, 100);

/// Apply the Breeze Dark visuals to an egui context.
pub fn apply(ctx: &egui::Context) {
    // egui 0.38: styles are per-theme; the app is always Breeze Dark
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let v = &mut style.visuals;

    // Breeze panel colors
    v.panel_fill = BG_WINDOW;
    v.window_fill = BG_PANEL;
    v.faint_bg_color = BG_WINDOW;
    v.extreme_bg_color = BG_FIELD;
    v.code = egui::style::CodeVisuals {
        bg_color: BG_FIELD,
        ..v.code
    };
    v.widgets = widget_styles();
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
        bg_fill: SELECTION,
        // the color of the SELECTED TEXT itself: white on the dark
        // blue selection background (was the accent blue — hard to
        // read)
        stroke: egui::Stroke::new(1.0, egui::Color32::WHITE),
    };
    v.hyperlink_color = ACCENT;
    // этап 37: a UNIFORM 4px padding around every interface element
    // — above, below, left and right — so the main window looks
    // evenly spaced
    style.spacing.item_spacing = egui::vec2(4.0, 4.0);
    style.spacing.button_padding = egui::vec2(4.0, 4.0);
    style.spacing.menu_margin = egui::Margin::same(4);
    // Breeze-ish rounding
    v.window_corner_radius = egui::CornerRadius::same(6);
    v.menu_corner_radius = egui::CornerRadius::same(6);
    // hover/active Breeze blue
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    ctx.set_style_of(egui::Theme::Dark, style);
}

fn widget_styles() -> egui::style::Widgets {
    let mut w = egui::style::Widgets::dark();
    // Breeze buttons: transparent bg, light frame on hover
    let line = egui::Color32::from_rgb(63, 68, 74);
    w.noninteractive.bg_fill = BG_WINDOW;
    w.noninteractive.bg_stroke = egui::Stroke::new(1.0, line);
    w.inactive.bg_fill = BG_WINDOW;
    w.inactive.bg_stroke = egui::Stroke::new(1.0, line);
    w.hovered.bg_fill = egui::Color32::from_rgb(60, 66, 72);
    w.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    w.active.bg_fill = egui::Color32::from_rgb(43, 122, 196);
    w.active.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    w.open.bg_fill = BG_WINDOW;
    w.open.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_is_dark() {
        // the three main backgrounds must be dark and field darkest
        let l = |c: egui::Color32| {
            (c.r() as u32 * 299 + c.g() as u32 * 587 + c.b() as u32 * 114) / 1000
        };
        assert!(l(BG_WINDOW) < 80);
        assert!(l(BG_PANEL) < 80);
        assert!(l(BG_FIELD) < l(BG_WINDOW));
        assert_eq!(ACCENT.r(), 29);
        assert_eq!(ACCENT.g(), 153);
        assert_eq!(ACCENT.b(), 243);
    }
}
