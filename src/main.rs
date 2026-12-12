// SPDX-License-Identifier: GPL-2.0-or-later
//! Tellico+ — collection management software, free and simple.
//! Rust + egui port of the KDE Tellico application.
//!
//! Rendering uses eframe with the glow (OpenGL) backend only —
//! no Vulkan.

mod app;
mod app_frame;
mod charts;
mod cite;
mod collections;
mod config;
mod data;
mod data_tests;
mod exporters;
mod fetch;
mod filter_parser;
mod merger;
mod breeze;
mod derived;
mod icons;
mod print;
mod translators;
mod ui;
mod utils;
mod xml;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // screenshot helper (testing): TELLICO_SHOT=fields|edit|newcoll
    // opens the given dialog on the first frame
    let shot = std::env::var("TELLICO_SHOT").unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 700.0])
            .with_min_inner_size([700.0, 450.0])
            .with_icon(load_icon()),
        // glow = OpenGL backend; no wgpu/Vulkan anywhere
        renderer: eframe::Renderer::Glow,
        // load system fonts on demand for glyphs the bundled fonts
        // lack (CJK, and emoji like ⭐ 😀 ← Noto Color Emoji via
        // fontconfig)
        system_font_fallback: true,
        ..Default::default()
    };
    eframe::run_native(
        "Tellico+",
        options,
        Box::new(move |cc| {
            let mut app = app::TellicoApp::new(cc);
            match shot.as_str() {
                "fields" => app.open_fields_dialog(),
                "multi" => {
                    // several dialogs open at once: they must be
                    // positioned side by side, not covering each other
                    app.open_fields_dialog(); // dialog = Fields
                    let fields = app.dialog.clone();
                    app.begin_edit(0); // dialog = EditEntry
                    let edit = app.dialog.clone();
                    // primary stays the edit dialog; fields and
                    // borrowers render as side-by-side windows
                    app.dialog_extra.push(fields);
                    app.dialog_extra.push(crate::app::Dialog::Borrowers);
                    app.dialog = edit;
                }
                "edit" => app.begin_edit(0),
                "newcoll" => {
                    app.dialog = app::Dialog::NewCollection;
                }
                "book" => {
                    app.new_collection(crate::data::collection::CollectionType::Book);
                }
                _ => {}
            }
            Ok(Box::new(app))
        }),
    )
}

/// App icon = the embedded icons/32-apps-tellico.png (KDE app icon),
/// no filesystem lookups: the binary is self-contained.
fn load_icon() -> egui::IconData {
    let data: &[u8] = include_bytes!("../icons/32-apps-tellico.png");
    if let Ok(img) = image::load_from_memory(data) {
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width(), rgba.height());
        return egui::IconData {
            rgba: rgba.into_raw(),
            width: w,
            height: h,
        };
    }
    egui::IconData::default()
}
