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
        self.tick(ui);
    }
}

impl crate::app::TellicoApp {
    /// One frame of the main window: input hooks are eframe's, this is
    /// everything else (shortcuts, close handling, geometry memory,
    /// the drawing). Split from `eframe::App::ui` so that a headless
    /// test can run the very same frame path (W57-1: the first frame
    /// used to deadlock here in release builds — the window never
    /// appeared — and the drawing-only tests could not notice).
    pub(crate) fn tick(&mut self, ui: &mut egui::Ui) {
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
        // keyboard shortcuts. W57-1: everything that takes the egui
        // Context lock again (`egui_wants_keyboard_input`,
        // `send_viewport_cmd`, …) runs OUTSIDE the `ctx.input` closure —
        // the closure already holds the read lock, and a nested lock
        // DEADLOCKS in release builds. The `egui_wants_keyboard_input`
        // call inside the closure froze the very first frame: eframe
        // shows the window only after a frame, so the program «did not
        // open» at all. Ctrl+Q / Ctrl+S had the same trap with
        // `send_viewport_cmd`.
        let bare_window = self.dialog_z.is_empty() && !ctx.egui_wants_keyboard_input();
        let (shift, open, save, new, undo, redo, quit) = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl;
            (
                i.modifiers.shift,
                ctrl && i.key_pressed(egui::Key::O),
                ctrl && i.key_pressed(egui::Key::S),
                ctrl && i.key_pressed(egui::Key::N),
                ctrl && i.key_pressed(egui::Key::Z),
                (ctrl && i.key_pressed(egui::Key::Y))
                    || (ctrl && i.modifiers.shift && i.key_pressed(egui::Key::Z)),
                ctrl && i.key_pressed(egui::Key::Q),
            )
        });
        if open {
            // background thread — the sync rfd call froze the UI
            self.request_file_dialog(crate::filedlg::FileDialogRequest::OpenCollection);
        }
        if save {
            self.save_file(false);
        }
        if new {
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
        // W57-4: `undo` is also true for Ctrl+Shift+Z — the second
        // `if` ran redo a SECOND time (two steps per keypress)
        if undo && bare_window {
            if shift {
                self.redo();
            } else {
                self.undo();
            }
        } else if redo && bare_window {
            self.redo();
        }
        if quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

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
            if self.close_confirmed || (!self.doc.dirty && !dirty_dialog) {
                // the window is about to go: a geometry still waiting
                // for its debounce must reach the config now
                self.save_geometry();
            }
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
            // W57-4: the geometry is written when it has been STABLE
            // for a few frames — during a drag or resize it changed
            // on every frame, and each change rewrote the whole config
            if stabilized && !restoring {
                if changed {
                    self.geom_pending = Some(cur);
                    self.geom_still = 0;
                } else if self.geom_pending.is_some() {
                    self.geom_still += 1;
                    if self.geom_still >= 15 {
                        self.save_geometry();
                    }
                }
            }
            if self.frame_count > 2 {
                self.last_geometry = Some(cur);
            }
        }

        self.draw(ui);
    }
}

impl crate::app::TellicoApp {
    /// Write the pending window geometry (W57-4, debounced).
    pub(crate) fn save_geometry(&mut self) {
        let Some((x, y, w, h, maximized)) = self.geom_pending.take() else {
            return;
        };
        if !maximized {
            crate::config::set("win_x", &format!("{}", x));
            crate::config::set("win_y", &format!("{}", y));
            crate::config::set("win_w", &format!("{}", w));
            crate::config::set("win_h", &format!("{}", h));
        }
        crate::config::set("win_maximized", if maximized { "true" } else { "false" });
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
mod frame_tests {
    use super::*;

    /// W57-1: the WHOLE frame path of the real program — eframe's input
    /// hook, then the frame body (shortcuts, close handling, geometry,
    /// drawing). The first frame used to deadlock here: a Context lock
    /// was taken inside the `ctx.input` closure (debug: egui panics after
    /// 10 s «Deadlock?»; release: the window never appeared). The
    /// drawing-only tests could not see it.
    #[test]
    fn the_real_frame_path_runs_without_deadlock() {
        let ctx = egui::Context::default();
        crate::breeze::apply(&ctx);
        let mut app = crate::app::TellicoApp::new_for_test();
        app.new_collection(crate::data::collection::CollectionType::Book);
        app.add_entry(&[("title".into(), "Книга".into())]);
        let frame = |app: &mut crate::app::TellicoApp, events: Vec<egui::Event>| {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 700.0),
                )),
                events,
                ..Default::default()
            };
            eframe::App::raw_input_hook(app, &ctx, &mut raw);
            ctx.run_ui(raw, |ui| app.tick(ui))
                .drop_without_applying_deltas();
        };
        for _ in 0..5 {
            frame(&mut app, vec![]);
        }
        // the shortcuts still work through the same path: Ctrl+Z in the
        // bare window undoes the document change
        let key = |k: egui::Key| egui::Event::Key {
            key: k,
            physical_key: None,
            modifiers: egui::Modifiers::CTRL,
            repeat: false,
            pressed: true,
        };
        // egui learns the modifiers from their own event (winit does
        // the same), the key event itself does not carry them
        frame(
            &mut app,
            vec![egui::Event::ModifiersChanged(egui::Modifiers::CTRL), key(egui::Key::Z)],
        );
        frame(&mut app, vec![]);
        assert_eq!(app.doc.entry_count(), 0, "Ctrl+Z undid the addition");
        assert!(app.can_redo());
    }

    /// W57-4: Ctrl+Shift+Z is ONE redo — it used to run redo twice.
    #[test]
    fn ctrl_shift_z_redoes_once() {
        let ctx = egui::Context::default();
        crate::breeze::apply(&ctx);
        let mut app = crate::app::TellicoApp::new_for_test();
        app.new_collection(crate::data::collection::CollectionType::Book);
        app.add_entry(&[("title".into(), "A".into())]);
        app.add_entry(&[("title".into(), "B".into())]);
        app.undo();
        app.undo();
        assert_eq!(app.doc.entry_count(), 0);
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0))),
            events: vec![
                egui::Event::ModifiersChanged(egui::Modifiers::CTRL | egui::Modifiers::SHIFT),
                egui::Event::Key {
                    key: egui::Key::Z,
                    physical_key: None,
                    modifiers: egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                    repeat: false,
                    pressed: true,
                },
            ],
            ..Default::default()
        };
        eframe::App::raw_input_hook(&mut app, &ctx, &mut raw);
        ctx.run_ui(raw, |ui| app.tick(ui)).drop_without_applying_deltas();
        assert_eq!(app.doc.entry_count(), 1, "one redo step per keypress");
    }

    /// W57-5: an argument containing "{}" must not swallow the next placeholder.
    #[test]
    fn tf_handles_braces_in_arguments() {
        let s = crate::i18n::tf("{} и {}", &[&"{}".to_string(), &"x".to_string()]);
        assert_eq!(s, "{} и x");
    }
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

#[cfg(test)]
mod editor_geometry_tests {
    use eframe::egui;

    /// W57-2: the entry editor window must keep its size: the form
    /// scroll height is derived from the window height minus the
    /// MEASURED chrome. The old hard-coded 139 was off with real fonts,
    /// so the scroll area shrank a little on every frame («Видно» was
    /// cut off at the window bottom in a real X11 session).
    #[test]
    fn editor_window_keeps_its_height() {
        let ctx = egui::Context::default();
        crate::breeze::apply(&ctx);
        let mut app = crate::app::TellicoApp::new_for_test();
        app.new_collection(crate::data::collection::CollectionType::Book);
        app.add_entry(&[("title".into(), "Книга".into())]);
        app.begin_edit(0);
        let mut heights = Vec::new();
        for _ in 0..60 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 700.0),
                )),
                ..Default::default()
            };
            eframe::App::raw_input_hook(&mut app, &ctx, &mut raw.clone());
            ctx.run_ui(raw, |ui| app.tick(ui)).drop_without_applying_deltas();
            let ids: Vec<_> = ctx.memory(|m| m.areas().visible_layer_ids().iter().copied().collect());
            for id in ids {
                if let Some(st) = egui::AreaState::load(&ctx, id.id) {
                    if let Some(size) = st.size {
                        if (size.x - 460.0).abs() < 1.0 {
                            heights.push(size.y);
                        }
                    }
                }
            }
        }
        assert!(heights.len() >= 59, "editor window visible: {}", heights.len());
        let first = heights[0];
        let last = *heights.last().unwrap();
        assert!(first >= 590.0, "editor window height {first}");
        assert!((first - last).abs() < 1.0, "editor height drifts: {first} -> {last}");
        let chrome = app.edit_chrome_h.expect("chrome measured");
        assert!(chrome > 50.0 && chrome < 250.0, "chrome {chrome}");
        assert!((app.edit_wnd_h.unwrap() - chrome - 460.0).abs() < 1.0);
    }
}
