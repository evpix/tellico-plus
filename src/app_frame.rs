// SPDX-License-Identifier: GPL-2.0-or-later
//! eframe App implementation (egui 0.38): App::ui + keyboard
//! shortcuts. App::ui receives the root Ui; panels are drawn onto it.

use eframe::egui;

impl eframe::App for crate::app::TellicoApp {
    /// Intercept the raw input BEFORE egui processes it.
    ///
    /// Ctrl+A in the BARE main window (no dialog open) selects all
    /// ENTRIES — like the original Tellico — and never reaches egui,
    /// so the focused quick-search TextEdit cannot run its internal
    /// select-all either. This is the same reason the «Поле
    /// коллекции» / «Изменение записи» dialogs never froze: with a
    /// dialog open the key goes through unchanged (the standard
    /// select-all keeps working inside their text fields).
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if intercept_select_all(self.dialog_z.is_empty(), &mut raw_input.events) {
            self.select_all_pending = true;
        }
    }

    /// Runs right after each frame, BEFORE eframe hands the output
    /// commands to egui-winit.
    ///
    /// The stock egui-winit forwards every `TextSelectionSettled`
    /// command to the X11 PRIMARY selection via arboard. arboard's
    /// X11 write re-asserts the selection ownership and takes a data
    /// lock on every call; with a clipboard manager (klipper / GNOME
    /// Clipboard) immediately querying the new PRIMARY owner, the
    /// serve thread holds that lock and the UI thread blocks on it —
    /// the Ctrl+A freeze. Dropping the command here keeps stock
    /// crates (no vendored patch): the middle-click PRIMARY paste is
    /// a niche feature, while Ctrl+C/X/V (the CLIPBOARD selection,
    /// `OutputCommand::CopyText`) stay fully working.
    fn output_hook(&mut self, _ctx: &egui::Context, output: &mut egui::FullOutput) {
        output
            .platform_output
            .commands
            .retain(|c| !matches!(c, egui::OutputCommand::TextSelectionSettled(_)));
    }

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
            // Ctrl+A was already intercepted in raw_input_hook (the
            // event never reaches egui in the bare main window) —
            // consume the flag here. Selecting also when a text
            // field (the quick-search box) has focus: egui never sees
            // the key, so its internal select-all cannot push the
            // selection into the X11 PRIMARY clipboard (the freeze).
            if self.select_all_pending {
                self.select_all_pending = false;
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

        // window close with unsaved changes: eframe asks the app once
        // (close_requested) — the close is canceled and a dialog
        // offers save / discard / cancel instead. Without it the
        // window would just vanish with the changes lost.
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.doc.dirty && !self.close_confirmed {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if !self.dialog_z.contains(&crate::app::Dialog::ConfirmClose) {
                    self.open_dialog(crate::app::Dialog::ConfirmClose);
                }
            } else {
                // the user just confirmed the close (or nothing to
                // save) — let it through
                self.close_confirmed = false;
            }
        }

        self.draw(ui);
    }
}

/// Take the Ctrl+A press out of the event stream (the bare main
/// window) so egui never processes it — the focused quick-search
/// TextEdit cannot run its internal select-all, whose settled
/// selection used to be pushed into the X11 PRIMARY selection and
/// deadlock clipboard-manager desktops (the Ctrl+A freeze). Returns
/// true when the key was intercepted; `ui()` then selects all
/// ENTRIES instead (like the original Tellico). With a dialog open
/// (`dialogs_open == false` here) the key goes through unchanged.
fn intercept_select_all(bare_main_window: bool, events: &mut Vec<egui::Event>) -> bool {
    let is_ctrl_a = |e: &egui::Event| {
        matches!(
            e,
            egui::Event::Key {
                key: egui::Key::A,
                modifiers,
                pressed: true,
                ..
            } if modifiers.command_only()
        )
    };
    if !bare_main_window || !events.iter().any(is_ctrl_a) {
        return false;
    }
    events.retain(|e| !is_ctrl_a(e));
    true
}

#[cfg(test)]
mod tests {
    use super::intercept_select_all;
    use eframe::egui;

    fn ctrl_a() -> egui::Event {
        // egui-winit sets BOTH `ctrl` and `command` for a Linux/Windows
        // Ctrl press (lib.rs: self.modifiers.command = ctrl) — the
        // plain Modifiers::CTRL const does not carry `command`
        let mut m = egui::Modifiers::CTRL;
        m.command = true;
        egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            modifiers: m,
            repeat: false,
            pressed: true,
        }
    }

    #[test]
    fn bare_window_intercepts_ctrl_a() {
        let mut events = vec![ctrl_a()];
        assert!(intercept_select_all(true, &mut events));
        assert!(events.is_empty(), "egui never sees the key");
    }

    #[test]
    fn dialog_open_passes_ctrl_a_through() {
        let mut events = vec![ctrl_a()];
        assert!(!intercept_select_all(false, &mut events));
        assert_eq!(events.len(), 1, "dialogs keep the standard select-all");
    }

    #[test]
    fn plain_a_and_other_modifiers_untouched() {
        let mut events = vec![
            egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                modifiers: egui::Modifiers::NONE,
                repeat: false,
                pressed: true,
            },
            egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                modifiers: egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                repeat: false,
                pressed: true,
            },
            egui::Event::Text("a".into()),
        ];
        assert!(!intercept_select_all(true, &mut events));
        assert_eq!(events.len(), 3);
    }
}
