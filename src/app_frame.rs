// SPDX-License-Identifier: GPL-2.0-or-later
//! eframe App implementation (egui 0.38): App::ui + keyboard
//! shortcuts. App::ui receives the root Ui; panels are drawn onto it.

use eframe::egui;

impl eframe::App for crate::app::TellicoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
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
            // Ctrl+A selects all ENTRIES only when no text field has
            // the keyboard focus; inside a TextEdit (filter box, entry
            // editor) egui handles Ctrl+A itself (select the text) and
            // the entry list must NOT be touched
            if ctrl && i.key_pressed(egui::Key::A) && !ctx.egui_wants_keyboard_input() {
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

        self.draw(ui);
    }
}
