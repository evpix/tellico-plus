// SPDX-License-Identifier: GPL-2.0-or-later
//! eframe App implementation (egui 0.38): App::ui + keyboard
//! shortcuts. App::ui receives the root Ui; panels are drawn onto it.

use eframe::egui;

impl eframe::App for crate::app::TellicoApp {
    /// Intercept the raw input BEFORE egui processes it.
    ///
    /// Ctrl+A selects all ENTRIES — like the original Tellico — only
    /// in the BARE main window: no dialog may be open AND no text
    /// field may hold the keyboard focus. With the quick-search box
    /// («Введите текст») focused the key goes through UNCHANGED: egui
    /// selects the field's own text and the entry list is untouched
    /// (the search field is where the user edits text). The frozen
    /// select-all cannot come back: output_hook drops the
    /// TextSelectionSettled command, so egui never pushes a selection
    /// into the X11 PRIMARY clipboard.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let bare_window =
            self.dialog_z.is_empty() && !ctx.egui_wants_keyboard_input();
        if intercept_select_all(bare_window, &mut raw_input.events) {
            self.select_all_pending = true;
        }
        // W56-43: an edge drag that reached the minimum window size must
        // not move the window — the pointer events stop at the limit
        // found by stabilize_edge_drag (egui 0.38 would otherwise shift
        // the whole window by the overshoot)
        if let Some(drag) = &self.edge_drag {
            if let Some(cap) = drag.cap {
                for event in raw_input.events.iter_mut() {
                    match event {
                        egui::Event::PointerMoved(pos)
                        | egui::Event::PointerButton { pos, .. } => {
                            if drag.left {
                                pos.x = pos.x.min(cap.x);
                            }
                            if drag.top {
                                pos.y = pos.y.min(cap.y);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        // interaction helper (testing): TELLICO_CLICK="x,y@frame" feeds a
        // real pointer click into the window at the given frame — for
        // screenshot checks under Xvfb (no XTEST in the sandbox)
        if let Ok(spec) = std::env::var("TELLICO_CLICK") {
            if let Some((pos, at)) = parse_click_spec(&spec) {
                let button = |pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                if self.frame_count == at {
                    raw_input.events.push(egui::Event::PointerMoved(pos));
                    raw_input.events.push(button(true));
                } else if self.frame_count == at + 1 {
                    raw_input.events.push(button(false));
                }
            }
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
        // W52-6: на первых кадрах повторно применяем сохранённую
        // РАЗВЁРНУТОСТЬ окна командой viewport: with_maximized
        // из ViewportBuilder egui-winit в X11-сессиях может
        // игнорироваться (без WM нечем разворачивать, а некоторые
        // WM перекрывают стартовую геометрию сессией) — команда
        // ПОСЛЕ создания окна разворачивает надёжно; после
        // применения (или если сохранено «не развёрнуто») флаг
        // снимается. Пишем мы развёрнутость ПОЗЖЕ — только по
        // фактическому состоянию (guard ниже), так что повторная
        // команда не портит сохранение
        if self.restore_maximized {
            if self.frame_count < 60 {
                let ctx = ui.ctx().clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            } else {
                // разворот не удалялся — прекращаем попытки (guard
                // ниже начнёт писать фактическую геометрию)
                self.restore_maximized = false;
            }
        }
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
            // W56-28: undo/redo of the DOCUMENT only in the bare main
            // window (no dialog, no text field focused): inside a text
            // field Ctrl+Z undoes the TEXT being edited — it used to
            // restore the previous document snapshot behind the editor
            // as well. Ctrl+Shift+Z is «redo» (it used to undo too).
            let bare_window =
                self.dialog_z.is_empty() && !ctx.egui_wants_keyboard_input();
            let shift = i.modifiers.shift;
            if ctrl && i.key_pressed(egui::Key::Z) {
                if bare_window {
                    if shift {
                        self.redo();
                    } else {
                        self.undo();
                    }
                }
            }
            if ctrl && i.key_pressed(egui::Key::Y) && bare_window {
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
        // W56-29: unsaved edits inside an open editor (entry / fields)
        // are asked about too — the document itself may still be clean
        let dirty_dialog = self
            .dialog_z
            .iter()
            .any(|d| self.dialog_is_dirty(d));
        if ctx.input(|i| i.viewport().close_requested()) {
            if (self.doc.dirty || dirty_dialog) && !self.close_confirmed {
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

        // W49-3/W50-3/W51-3: запоминаем геометрию главного окна
        // (позиция, размер, развёрнутость) — ПИШЕМ ТОЛЬКО ПРИ
        // ИЗМЕНЕНИИ: каждый кадр файл перезаписывался 5 раз
        // (дергали диск), а главное — НА ПЕРВЫХ КАДРАХ после
        // запуска eframe ещё НЕ применил сохранённые позицию и
        // развёрнутость (viewport outer_rect/maximized отражают
        // ДЕФОЛТНОЕ окно), и «пустые» значения ЗАТИРАЛИ
        // сохранённые (из-за этого позиция и развёрнутость
        // «не запоминались»); теперь состояние кэшируется и
        // пишется в config.json только когда ИЗМЕНИЛОСЬ,
        // причём maximized НЕ затирается, пока его значение
        // устаканится (не первый кадр после старта)
        let (outer_rect, maximized) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.maximized.unwrap_or(false))
        });
        if let Some(rect) = outer_rect {
            // состояние прошлого кадра (None = первый кадр: пропускаем)
            let prev = self.last_geometry.clone();
            let cur = (
                rect.left() as i32,
                rect.top() as i32,
                rect.width() as i32,
                rect.height() as i32,
                maximized,
            );
            let stabilized = self.frame_count > 2;
            let changed = prev != Some(cur);
            // пока идёт ПОВТОРНОЕ применение сохранённой развёрну-
            // тости (первые кадры) — config НЕ трогаем: если разворот
            // у WM не получилось, «фактическое» maximized=false НЕ
            // затирает сохранённое true (запись вернётся, когда
            // состояние устаканится или изменится по-настоящему)
            let restoring = self.restore_maximized;
            if changed && stabilized && !restoring {
                if !maximized {
                    crate::config::set("win_x", &format!("{}", rect.left() as i32));
                    crate::config::set("win_y", &format!("{}", rect.top() as i32));
                    crate::config::set("win_w", &format!("{}", rect.width() as i32));
                    crate::config::set("win_h", &format!("{}", rect.height() as i32));
                }
                crate::config::set("win_maximized", if maximized { "true" } else { "false" });
            }
            if self.frame_count > 2 {
                self.last_geometry = Some(cur);
            }
        }

        self.draw(ui);
    }
}

/// Parse the TELLICO_CLICK test spec «x,y@frame».
fn parse_click_spec(spec: &str) -> Option<(egui::Pos2, u32)> {
    let (xy, frame) = spec.split_once('@')?;
    let (x, y) = xy.split_once(',')?;
    Some((
        egui::pos2(x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?),
        frame.trim().parse::<u32>().ok()?,
    ))
}

/// Take the Ctrl+A press out of the event stream (the bare main
/// window with no focused text field) so egui never processes it —
/// the entry list selection is done by the app instead (like the
/// original Tellico). With a dialog open or a text field focused
/// (`bare_main_window == false`) the key goes through unchanged:
/// egui runs the standard select-all inside the focused TextEdit
/// (the quick-search box «Введите текст» selects only its own
/// text). The old Ctrl+A freeze cannot return either way: the
/// output_hook drops every TextSelectionSettled command, so a
/// settled selection is never pushed into the X11 PRIMARY selection.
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
    fn click_spec_parses() {
        let (pos, at) = super::parse_click_spec("300,150@40").unwrap();
        assert_eq!((pos.x, pos.y, at), (300.0, 150.0, 40));
        assert!(super::parse_click_spec("nope").is_none());
        assert!(super::parse_click_spec("1,2").is_none());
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
    fn focused_text_field_passes_ctrl_a_through() {
        // a focused text field (the quick-search box) keeps the
        // standard select-all of ITS OWN text — the entry list is not
        // selected behind the field
        let mut events = vec![ctrl_a()];
        assert!(!intercept_select_all(false, &mut events));
        assert_eq!(events.len(), 1);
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
