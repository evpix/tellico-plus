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
                // background thread — the sync rfd call froze the UI
                self.request_file_dialog(crate::filedlg::FileDialogRequest::OpenCollection);
            }
            if ctrl && i.key_pressed(egui::Key::S) {
                self.save_file(false);
            }
            if ctrl && i.key_pressed(egui::Key::N) {
                // through the window manager (z-order + dirty checks),
                // not a raw field write
                self.open_dialog(crate::app::Dialog::NewCollection);
            }
            // Ctrl+A selects all ENTRIES only in the bare main
            // window: no dialog may be open (the entry editor's
            // Ctrl+A must never touch the entry selection behind it)
            // and no text field may have the keyboard focus (inside a
            // TextEdit egui handles Ctrl+A itself — select the text)
            if ctrl
                && i.key_pressed(egui::Key::A)
                && self.dialog_z.is_empty()
                && !ctx.egui_wants_keyboard_input()
            {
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
