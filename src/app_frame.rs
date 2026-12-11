// SPDX-License-Identifier: GPL-2.0-or-later
//! eframe App implementation: per-frame update + keyboard shortcuts.

use eframe::egui;

impl eframe::App for crate::app::TellicoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // keyboard shortcuts
        ctx.input(|i| {
            let ctrl = i.modifiers.ctrl;
            if ctrl && i.key_pressed(egui::Key::O) {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Tellico files", &["tc", "xml"])
                    .pick_file()
                {
                    self.open_file(&p);
                }
            }
            if ctrl && i.key_pressed(egui::Key::S) {
                self.save_file(false);
            }
            if ctrl && i.key_pressed(egui::Key::N) {
                self.dialog = crate::app::Dialog::NewCollection;
            }
            if ctrl && i.key_pressed(egui::Key::A) {
                self.selected = self.visible_entries().iter().map(|e| e.borrow().id).collect();
            }
            if ctrl && i.key_pressed(egui::Key::Z) {
                self.undo();
            }
            if ctrl && i.key_pressed(egui::Key::Y) {
                self.redo();
            }
            if ctrl && i.key_pressed(egui::Key::Q) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });

        self.draw(ctx);
    }
}
