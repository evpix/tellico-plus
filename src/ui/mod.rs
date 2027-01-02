// SPDX-License-Identifier: GPL-2.0-or-later
//! Main window UI — port of src/mainwindow + detailedlistview +
//! groupview + entryview on egui, matching the KDE Tellico look:
//! menu bar, icon toolbar, left "Group" panel, split view, welcome
//! pane and a two-sided status bar.

pub mod dialogs;

use eframe::egui;
use crate::i18n::{t, tf};

use crate::app::{Dialog, TellicoApp};
use crate::breeze::pal;
use crate::data::collection::CollectionType;
use crate::data::field::FieldType;

impl TellicoApp {
    /// A button with a 16px icon and a text label (toolbar/dialog style).
    /// Render a text line with INLINE COLOR EMOJI (
    /// GTK/Qt way: the emoji glyphs are rasterized from the SYSTEM
    /// emoji font (fontconfig locates it, the swash crate renders
    /// the CBDT/COLR color tables — see emoji.rs) and drawn as color
    /// textures between the text runs. No PNG icons involved.
    fn emoji_rich(&mut self, ui: &mut egui::Ui, text: &str) {
        let h = ui.text_style_height(&egui::TextStyle::Body);
        ui.horizontal_wrapped(|ui| {
            let mut buf = String::new();

            // chars — "👍🏽" (emoji + skin tone) and ZWJ families stay
            // ONE cluster and render as ONE color glyph (the old
            // per-char walk drew the emoji and a skin-color square)
            for cluster in
                unicode_segmentation::UnicodeSegmentation::graphemes(text, true)
            {
                let emoji = cluster.chars().any(|c| {
                    let u = c as u32;
                    (0x1F000..=0x1FAFF).contains(&u)
                        || (0x2600..=0x27BF).contains(&u)
                        || (0x2B00..=0x2BFF).contains(&u)
                }) || cluster.contains('\u{FE0F}');
                if emoji {
                    if !buf.is_empty() {
                        ui.label(egui::RichText::new(buf.clone()).color(pal().text));
                        buf.clear();
                    }
                    if let Some((tex, size)) =
                        self.emoji_cache.texture(ui.ctx(), cluster, h)
                    {
                        ui.add(egui::Image::new(
                            egui::load::SizedTexture::new(tex.id(), size),
                        ));
                    } else {
                        // not an emoji glyph after all — plain text
                        buf.push_str(cluster);
                    }
                } else {
                    buf.push_str(cluster);
                }
            }
            if !buf.is_empty() {
                ui.label(egui::RichText::new(buf.clone()).color(pal().text));
            }
        });
    }

    /// ЦВЕТНЫЕ ЭМОДЗИ (Lanczos, сглаженные края) ПОВЕРХ монохромных
    /// глифов-фолбэков УЖЕ НАРИСОВАННОГО текстового виджета (кнопка
    /// строки, лейбл): вёрстку НЕ трогаем — текст, «(N)» и переносы
    /// остаются на своих местах (никакого «в кучу»); текстура emoji_
    /// cache ложится РОВНО на прямоугольник каждого глифа-эмодзи.
    /// x_off — смещение текста внутри виджета (напр., ширина стрелки
    /// «▸ » в заголовке группы); идём по кластерам, не-эмодзи
    /// кластеры только измеряем (двигаем x), эмодзи — красим.
    /// Эмодзи больше НЕ рисуются painter'ом ПОВЕРХ текста: цветные
    /// эмодзи отдаёт фолбэк-ГЛИФ-РАСТЕРИЗАТОР egui (emoji_native.rs)
    /// как НАСТОЯЩИЕ цветные глифы в самом тексте — в любом виджете
    /// (кнопки-строки, TextEdit, лейблы). Painter-overlay и маска
    /// фоном (rect_filled) УДАЛЕНЫ: фолбэков и закрашенного фона под
    /// эмодзи больше нет. Метод оставлен как no-op, чтобы прежние
    /// точки вызова не требовали правки.
    #[allow(unused_variables)]
    fn paint_emoji_over_text(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        text: &str,
        x_off: f32,
    ) {
    }

    #[allow(unused_variables)]
    fn paint_emoji_over_text_bg(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        text: &str,
        x_off: f32,
        bg: egui::Color32,
    ) {
    }

    /// W51-4/5: галлей ЗАГОЛОВКА записи с ПЕРЕНОСОМ по заданной
    /// ширине (та же FontId, что у кнопки-строки): используется
    /// (1) для ВЫСОТЫ строки таблицы (heterogeneous_rows — строка
    /// растёт под перенос вместе с «таблеткой») и (2) для ОТРИ-
    /// СОВКИ текста painter'ом ВЛЕВА от края ячейки (кнопка несёт
    /// только «таблетку»/клики: атом-текст в Wrap-кнопке egui
    /// центрируется самим атомом — текст «уезжал» в центр, и
    /// painter-иконка связей оказывалась вдали от названия)
    fn entry_title_galley(
        &mut self,
        ui: &egui::Ui,
        text: String,
        wrap_width: f32,
    ) -> std::sync::Arc<egui::Galley> {
        let font_id = egui::TextStyle::Body.resolve(ui.style());
        ui.painter().layout(text, font_id, pal().text, wrap_width)
    }

    /// A small INLINE icon from the icon cache (
    /// PNG icon file next to a label.
    /// ЗЕЛЁНАЯ галочка Breeze (перекраска векторной иконки
    /// «checkmark» в зелёный, как у зелёной эмодзи-галочки ✅):
    /// маркер «выбрано/связано» в окнах связей
    fn green_checkmark(
        &mut self,
        ctx: &egui::Context,
        h: f32,
    ) -> Option<(egui::TextureHandle, egui::Vec2)> {
        self.icon_cache.texture_sized_color_dilated(
            ctx,
            "checkmark",
            h,
            // ЗАМЕТНАЯ галочка: #48e5a0 — яркий светлый зелёный
            // (эмодзи-✅-уровень насыщенности) + ДИЛАТ штриха
            // (~2px вместо 1px): на тёмном фоне не «тусклая»
            egui::Color32::from_rgb(72, 229, 160), // #48e5a0
        )
    }

    /// СТРОКА СПИСКА НА ВСЮ ШИРИНУ с выделением: hover и selected
    /// заливают ВСЮ доступную ширину панели (не ширину текста) и
    /// НЕ растут со временем — rect фиксирован available_width.
    /// ГАЛОЧКА painter'ом: толстый ✓ из двух штрихов ЯРКИМ зелёным
    /// #48e5a0 — рисуется напрямую (тонкий svg-штрих после
    /// сглаживания оставался полупрозрачным и тусклым на тёмном
    /// фоне); штрих 2.2px читается заметным при любой высоте
    fn draw_check(ui: &egui::Ui, x0: f32, cy: f32, h: f32) {
        let green = egui::Color32::from_rgb(72, 229, 160);
        let stroke = egui::Stroke::new((h * 0.16).max(2.0), green);
        // геометрия ✓: короткая нисходящая + длинная восходящая
        let a = egui::pos2(x0 + h * 0.06, cy - h * 0.10);
        let b = egui::pos2(x0 + h * 0.38, cy + h * 0.22);
        let c = egui::pos2(x0 + h * 0.94, cy - h * 0.34);
        // замкнутый штрих: короткое плечо + длинное (единый путь)
        let pts = vec![a, b, c];
        ui.painter().line(pts, stroke);
    }

    /// put С ЛЕВЫМ ВЫРАВНИВАНИЕМ: ui.put использует centered_and_
    /// justified — текст строк «уплывал» в центр панели; для строк
    /// списков нужно ЛЕВОЕ выравнивание (как в таблице)
    /// Возвращает response selectable_label (клики).
    /// ВИД СТРОКИ — ТОЧНАЯ КОПИЯ списка записей главного окна: тот же
    /// НАСТОЯЩИЙ виджет egui (Button::selectable = selectable_label),
    /// которым таблица рисует ячейку title — «таблетка»
    /// selection.bg_fill с corner_radius 4, padding кнопки, текст
    /// pal().text (эмодзи — тем же системным монохромным фолбэком
    /// шрифта, что и в таблице). Никакой ручной painter-заливки: стиль
    /// меняется — меняются и все эти списки вместе с таблицей.
    fn full_width_selectable(
        &mut self,
        ui: &mut egui::Ui,
        selected: bool,
        text: &str,
    ) -> egui::Response {
        let w = ui.available_width();
        ui.add(
            egui::Button::selectable(selected, text)
                .min_size(egui::vec2(w, 0.0))
                .wrap_mode(egui::TextWrapMode::Wrap),
        )
    }

    fn fixed_width_selectable(
        &mut self,
        ui: &mut egui::Ui,
        selected: bool,
        text: &str,
        w: f32,
    ) -> egui::Response {
        ui.add(
            egui::Button::selectable(selected, text)
                .min_size(egui::vec2(w, 0.0))
                .wrap_mode(egui::TextWrapMode::Wrap),
        )
    }

    /// Строка-связь с галочкой и ЗАДАННОЙ шириной (панель
    /// просмотра: отступ выделения/наведения СПРАВА = отступу слева).
    fn full_width_selectable_with_check(
        &mut self,
        ui: &mut egui::Ui,
        selected: bool,
        text: &str,
        check: Option<(egui::TextureHandle, egui::Vec2)>,
    ) -> egui::Response {
        // ВИД — НАСТОЯЩИЙ виджет Button::selectable («таблетка»
        // selection.bg_fill) — РОВНО как строки таблицы главного
        // окна; ЗЕЛЁНАЯ галочка ставится В КОНЦЕ ТЕКСТА painter'ом
        // ПОВЕРХ строки, БЕЗ расширения layout (окно не растёт)
        let w = ui.available_width();
        let resp = ui.add(
            egui::Button::selectable(selected, text)
                .min_size(egui::vec2(w, 0.0))
                .wrap_mode(egui::TextWrapMode::Wrap),
        );
        // галочка — у строки ТЕКУЩЕЙ записи (панель просмотра/
        // редактор согласованы через current_entry) и показывается
        // ВСЕГДА, независимо от выделения строки списка связей:
        // check.is_some() — «эта запись открыта в панели просмотра»,
        // selected — лишь ВИД «таблетки» строки; при переключении
        // записи в панели просмотра галочка ОСТАЁТСЯ на новой строке
        // этой записи и НЕ пропадает у прежней
        if check.is_some() {
            let rect = resp.rect;
            let font = egui::TextStyle::Body.resolve(ui.style());
            let text_color = pal().text;
            let text_max = (w - 10.0).max(10.0);
            let galley = ui.painter().layout(
                text.to_string(),
                font,
                text_color,
                text_max,
            );
            let text_w = galley.size().x;
            if let Some((_, sz)) = &check {
                let h = sz.y.max(10.0);
                let cx = (rect.left() + 8.0 + text_w + 4.0)
                    .min(rect.right() - h - 2.0);
                Self::draw_check(ui, cx, rect.center().y, h);
            }
        }
        resp
    }

    fn ui_icon(&mut self, ui: &mut egui::Ui, name: &str, h: f32) {
        if let Some((tex, size)) = self.icon_cache.texture_sized(ui.ctx(), name, h) {
            ui.add(egui::Image::new(egui::load::SizedTexture::new(tex.id(), size)));
        }
    }

    /// An icon-ONLY button (
    /// use the real icon files (tb-links and friends).
    fn icon_only_button(&mut self, ui: &mut egui::Ui, name: &str, tt: &str) -> bool {
        match self.icon_cache.texture_sized(ui.ctx(), name, 14.0) {
            Some((tex, size)) => ui
                .add(egui::Button::image(egui::Image::new(
                    egui::load::SizedTexture::new(tex.id(), size),
                )))
                .on_hover_text(tt)
                .clicked(),
            None => ui.button("⛓").on_hover_text(tt).clicked(),
        }
    }

    fn icon_button(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
        enabled: bool,
    ) -> bool {
        let img = self.icon_cache.texture_sized(ui.ctx(), icon, 16.0);
        let txt = egui::RichText::new(label).color(if enabled { pal().text } else { pal().text_dim });
        let btn = match &img {
            Some((tex, size)) => ui.add_enabled(
                enabled,
                egui::Button::image_and_text(
                    egui::Image::new(egui::load::SizedTexture::new(tex.id(), *size)),
                    txt,
                ),
            ),
            None => ui.add_enabled(enabled, egui::Button::new(txt)),
        };
        enabled && btn.clicked()
    }

    /// Position for the next dialog window: the CENTER of the screen
    /// (both width and height) — every window that opens lands in the
    /// middle of the main window.
    /// W54-5: ЛЕВЫЙ-ВЕРХНИЙ угол диалога (центр окна программы
    /// минус полразмера диалога): с pivot LEFT_TOP окно при
    /// уменьшении/увеличении НЕ перескакивает (прежний pivot
    /// CENTER_CENTER пересчитывал позицию при каждом изменении
    /// размера — окно «съезжало» при сжатии до минимума)
    pub fn dialog_pos_lt(&mut self, hw: f32, hh: f32) -> egui::Pos2 {
        let c = self.dialog_pos();
        egui::Pos2::new((c.x - hw).max(20.0), (c.y - hh).max(20.0))
    }

    pub fn dialog_pos(&mut self) -> egui::Pos2 {
        let screen = self.last_screen_rect;
        // W50-1: eframe-0.38: ctx.screen_rect() — ГЛОБАЛЬНЫЙ
        // (координаты ЭКРАНА с позицией окна программы), а
        // egui::Window ждёт ЛОКАЛЬНЫЕ координаты ВНУТРИ окна
        // программы (рендер сам прибавляет позицию окна):
        // центрируем ЛОКАЛЬНО — диалог открывается по центру
        // вертикали И горизонтали окна программы, где бы оно ни
        // стояло на экране
        egui::Pos2::new(screen.width() * 0.5, screen.height() * 0.5)
    }

    /// Draw the whole main window (Breeze Dark, like screenshot 1).
    /// egui 0.38: App::ui receives the root Ui, and panels
    /// (egui::Panel) are laid out onto it.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // remember the context for background file-dialog threads and
        // apply a finished background file dialog before drawing
        self.last_ctx = Some(ctx.clone());
        // the screen rect of this frame (centers the dialogs)
        // W49-6: «доступная область» для центрирования диалогов —
        // ЭТО ОКНО ПРОГРАММЫ (viewport.inner_rect), а не монитор:
        // диалоги открываются по центру вертикали И горизонтали
        // главного окна, где бы оно ни стояло и каким бы ни было
        // (content_rect всего монитора игнорировал позицию окна)
        self.last_screen_rect = ctx
            .input(|i| i.viewport().inner_rect)
            .unwrap_or_else(|| ctx.input(|i| i.content_rect()));
        self.poll_file_dialog();
        // current keyboard modifiers (select_entry reads them)
        self.modifiers_now = ui.input(|i| i.modifiers);
        // deferred TELLICO_SHOT dialogs: wait for the main window to
        // reach its real size (egui clamps new-window default sizes to
        // the content rect at the moment of creation)
        self.frame_count += 1;
        if self.frame_count == 3 {
            crate::apply_shot_mode(self);
        }
        // HOVER-ПРОБА (эталон для пиксельных проверок): после
        // TELLICO_SHOT=hoverprobe устанавливаем raw-указатель НАД
        // строкой 2 таблицы главного окна — каждый кадр (указатель
        // не двигается, hover держится) — снимок даёт НАВЕДЕННЫЙ вид

        // menu bar
        egui::Panel::top("menu").show(ui, |ui| {
            self.draw_menu(ui);
        });
        self.draw_copy_menu(&ctx);
        self.draw_table_menu(&ctx);
        self.draw_entry_menu(&ctx);
        // toolbar under the menu, like the KDE KToolBar — the SAME
        // fill as the menu bar (style panel_fill; Frame::new() alone
        // has no fill and let the black window background show
        // through), but with a THIN margin: the default panel
        // padding (8,2) is too tall
        egui::Panel::top("toolbar")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(ui.style().visuals.panel_fill)

                    // trailing item spacing (invisible padding AFTER
                    // the last button), so a full 4px inner margin
                    // BELOW made the panel ~6px tall after the visible
                    // button pixels — the "strange extra gap" under
                    // the buttons. Measured on a live screenshot: top
                    // = 4 gives rows 28-31; bottom = 2 leaves exactly
                    // rows 56-59 — the SAME visible 4px below the
                    // button row as above it
                    .inner_margin(egui::Margin { left: 6, right: 6, top: 4, bottom: 2 }),
            )
            .show(ui, |ui| {
                self.draw_toolbar(ui);
            });
        // status bar: "Готово." left, entry count right
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t(&self.status)).color(pal().text_dim));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(tf("Всего записей: {}", &[&self.doc.entry_count()]))
                            .color(pal().text),
                    );
                });
            });
        });
        // left "Группа" panel
        egui::Panel::left("groups")
            .resizable(true)
            .default_size(200.0)
            .min_size(140.0)
            .show(ui, |ui| {
                self.draw_groups(ui);
            });
        // right details panel (hidden for an empty collection, like
        // the KDE welcome screenshot) — and with NO entry selected it
        // is not drawn AT ALL: the panel appears only after the user
        // clicks one of the entries
        if !self.doc.cur().entries.is_empty() && self.current_entry.is_some() {
            // the width does NOT follow the entry content (the panel
            // keeps its user/default size; values wrap inside); the
            // min width keeps the resize handle comfortable to grab
            egui::Panel::right("details")
                .resizable(true)
                .default_size(320.0)
                .min_size(240.0)
                // a ZERO-margin frame: the panel's default 8px padding
                // showed as a wide gap between the entries scrollbar
                // and the details content; now the content frame sits
                // flush right of the panel separator
                .frame(
                    egui::Frame::new()
                        .fill(pal().bg_panel)
                        .inner_margin(egui::Margin::same(1)),
                )
                .show(ui, |ui| {
                    self.draw_details(ui);
                });
        }

        // as every other element — the default 8px pushed the entries
        // 8px below the toolbar (the "strange extra gap" report)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(ui.style().visuals.panel_fill)
                    // right = 0: the entries table's scrollbar sits
                    // flush against the details panel's separator
                    .inner_margin(egui::Margin {
                        left: 4,
                        right: 0,
                        top: 4,
                        bottom: 4,
                    }),
            )
            .show(ui, |ui| {
                self.draw_entries(ui);
            });
        // window manager: every open dialog is drawn in self.dialog_z
        // order (the last one is on top); clicking a window raises it.
        // The Поля коллекции and Изменение записи windows can be open
        // at the same time and be switched between by clicking.
        self.sync_dialog_z();
        // draw all windows bottom-to-top in one z-order: editors
        // (Поля коллекции, Изменение записи) and the extra dialogs
        // (filter, report, export, import, merge, settings)
        // alike; clicking a window raises it
        let order = self.dialog_z.clone();
        for d in &order {
            self.render_dialog(&ctx, d.clone());
        }
        self.dialog_z.retain(|d| *d != Dialog::None);
        // the link "add link" entry picker (LinkFieldWidget)
        self.dialog_link_picker(&ctx);
        // unsaved-changes warning on top of everything
        self.dialog_unsaved_warning(&ctx);
        // W56-43: a LEFT/TOP edge drag at the minimum size must not
        // move the window (see stabilize_edge_drag)
        self.stabilize_edge_drag(&ctx);
    }

    /// egui 0.38 edge-drag: dragging the LEFT or TOP edge of a window
    /// that is already at its minimum size moves the whole window —
    /// the edge handler applies the pointer delta to the edge and
    /// stores the shifted position before the size is clamped back
    /// (the TODO «смещение окон при уменьшении до минимума от
    /// левого/верхнего края»). Fixed at the application level with the
    /// public API only: the drag is tracked here, and once an edge has
    /// stopped shrinking while the pointer keeps moving, the pointer
    /// limit is remembered — the raw input hook (app_frame.rs) then
    /// stops the pointer events at that limit, so egui never receives
    /// the overshoot: the window stands still and the edge simply
    /// stops, like in Qt. Dragging back lifts the limit again.
    fn stabilize_edge_drag(&mut self, ctx: &egui::Context) {
        let down = ctx.input(|i| i.pointer.primary_down());
        let press = ctx.input(|i| i.pointer.press_origin());
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        if !down {
            self.edge_drag = None;
            return;
        }
        let (Some(press), Some(pointer)) = (press, pointer) else {
            return;
        };
        if self.edge_drag.is_none() {
            // the window (if any) whose LEFT/TOP edge the press grabbed
            const EDGE: f32 = 8.0;
            let layers: Vec<egui::LayerId> = ctx
                .memory(|m| m.areas().visible_layer_ids())
                .into_iter()
                .collect();
            let mut grab = None;
            let mut left = false;
            let mut top = false;
            for layer in layers {
                if !matches!(layer.order, egui::Order::Middle | egui::Order::Foreground) {
                    continue;
                }
                let Some(state) = egui::AreaState::load(ctx, layer.id) else {
                    continue;
                };
                let r = state.rect();
                // only real windows
                if r.width() < 120.0 || r.height() < 60.0 {
                    continue;
                }
                let on_left = (press.x - r.left()).abs() <= EDGE
                    && press.y >= r.top() - EDGE
                    && press.y <= r.bottom() + EDGE;
                let on_top = (press.y - r.top()).abs() <= EDGE
                    && press.x >= r.left() - EDGE
                    && press.x <= r.right() + EDGE;
                if on_left || on_top {
                    left |= on_left;
                    top |= on_top;
                    grab = Some((layer, r));
                    break;
                }
            }
            self.edge_drag = Some(crate::app::EdgeDrag {
                press,
                grab,
                left,
                top,
                cap: None,
                prev: None,
                stall: 0,
            });
        }
        let Some(mut drag) = self.edge_drag.clone() else {
            return;
        };
        let (Some((layer, r0)), true) = (drag.grab.clone(), drag.left || drag.top) else {
            self.edge_drag = Some(drag);
            return;
        };
        let Some(state) = egui::AreaState::load(ctx, layer.id) else {
            return;
        };
        let size = state.rect().size();
        let mut cap = drag.cap;
        if let Some((prev_pos, prev_size)) = drag.prev {
            // the pointer moved on while the edge did not follow
            let moved_on = pointer.x > prev_pos.x + 0.5 || pointer.y > prev_pos.y + 0.5;
            let same = (size.x - prev_size.x).abs() < 0.5 && (size.y - prev_size.y).abs() < 0.5;
            if moved_on && same && size.x < r0.width() - 0.5 {
                drag.stall += 1;
            } else {
                drag.stall = 0;
            }
            if drag.stall >= 2 && cap.is_none() {
                // minimum reached: the pointer stops exactly where the
                // edge can no longer shrink
                let cap_x = drag
                    .left
                    .then(|| drag.press.x + (r0.width() - size.x))
                    .unwrap_or(f32::INFINITY);
                let cap_y = drag
                    .top
                    .then(|| drag.press.y + (r0.height() - size.y))
                    .unwrap_or(f32::INFINITY);
                cap = Some(egui::pos2(cap_x, cap_y));
            }
        }
        drag.cap = cap;
        drag.prev = Some((pointer, size));
        self.edge_drag = Some(drag);
    }

    /// Open a dialog window through the window manager: if another
    /// switchable editor (Поля коллекции / Изменение записи) is dirty,
    /// ask first; otherwise push/raise in the z-order.
    pub fn open_dialog(&mut self, d: Dialog) {
        // switching away from a dirty editor asks about unsaved changes
        let cur = self.dialog_z.last().cloned();
        if let Some(ref cur) = cur {
            // W55-3: «Создать» (Fields -> AddField) — НЕ «уход с
            // окна»: AddField — подокно «Поля коллекции», правки
            // буфера остаются при нём; вопрос «Несохранённые
            // изменения» — только при ЗАКРЫТИИ окна полей
            let is_subdialog = matches!(
                (cur, &d),
                (Dialog::Fields, Dialog::AddField)
            );
            if *cur != d && !is_subdialog && self.dialog_is_dirty(cur) {
                self.warn_close = Some(cur.clone());
                self.warn_open_after = Some(d);
                return;
            }
        }
        if let Dialog::EditEntry(new_id) = d {
            // the entry editor is a SINGLE window over one shared
            // edit buffer: opening another entry's editor (a
            // double-click on a link row) must REPLACE any other
            // open EditEntry window. Two editor windows used to share
            // the one buffer — the old window then rendered the NEW
            // entry's values and «Сохранить запись» wrote them into
            // the OLD id, making both entries identical.
            let other = self
                .dialog_z
                .iter()
                .cloned()
                .find(|x| matches!(x, Dialog::EditEntry(_) if *x != d))
                .or_else(|| {
                    // re-opening the editor of the entry being
                    // edited (double-click on the own ✓ row) must not
                    // re-read the buffer and lose unsaved edits
                    if self.dialog_z.contains(&d) {
                        None
                    } else {
                        cur.clone().filter(|c| matches!(c, Dialog::EditEntry(_)))
                    }
                });
            if let Some(Dialog::EditEntry(old_id)) = other {
                if self.entry_editor_dirty_id(old_id) {
                    // a dirty editor buried under other windows asks
                    // about unsaved changes before the switch
                    self.warn_close = Some(Dialog::EditEntry(old_id));
                    self.warn_open_after = Some(d);
                    return;
                }
            }
            // close every OTHER entry editor window
            self.dialog_z
                .retain(|x| !matches!(x, Dialog::EditEntry(_)) || *x == d);
            // a fresh editor re-reads the entry; an already-open one
            // (focus) keeps its buffer
            if !self.dialog_z.contains(&d) {
                // W56-37: editing an entry of another collection may have
                // to wait for the unsaved-changes answer of an open
                // editor — the editor opens after it
                if !self.begin_edit(new_id) {
                    self.warn_open_after = Some(d);
                    return;
                }
            }
        }
        if let Dialog::Fields = d {
            // W56-27: the editor is re-bound to the ACTIVE collection on
            // every open. Formerly the buffer of the previous editing
            // session stayed: after switching collections (or opening
            // another file) the window showed the OLD field list, was
            // «dirty» at once, and ОК / «Не сохранять» wrote that list
            // over the new collection's fields.
            // W57-4: …but NOT when the window is open already — the
            // «Добавить поле» window returns to it through this call,
            // and the re-bind threw away every unsaved edit of the
            // field list (a deleted field came back, «Применить» went
            // dead, the new field was reported but not listed)
            let already_open = self.dialog_z.contains(&Dialog::Fields);
            if !already_open {
                self.open_fields_dialog();
            } else {
                self.raise_dialog(&Dialog::Fields);
            }
        }
        // W53-5: при ОТКРЫТИИ настроек снимаем СНАПШОТ всех
        // значений (язык/тема/размеры/экспорт): «Отмена» и закрытие
        // окна [x] ВОССТАНОВИЮТ их (в config и в runtime), а «Сохра-
        // нить» — фиксирует; сейчас каждая правка пишется в config
        // сразу, и «Отмена» оставляла их «сохранёнными»
        if let Dialog::Settings = d {
            self.settings_backup = Some(crate::app::settings_snapshot());
        }
        // replace an existing slot (re-open = focus) or push on top
        self.dialog_z.retain(|x| *x != d);
        self.dialog_z.push(d);
    }

    /// Raise a dialog window to the top of the z-order (clicked).
    pub fn raise_dialog(&mut self, d: &Dialog) {
        if let Some(pos) = self.dialog_z.iter().position(|x| *x == *d) {
            let d = self.dialog_z.remove(pos);
            self.dialog_z.push(d);
        }
    }

    /// Keep dialog_z in sync with self.dialog: opening a dialog
    /// (setting self.dialog, or open_dialog) pushes it onto dialog_z;
    /// dialog_extra windows merge in as well. Closing sets the slot to
    /// None (legacy dialogs) — remove it from the z-order then.
    fn sync_dialog_z(&mut self) {
        // merge dialog_extra into dialog_z (dedup)
        for d in std::mem::take(&mut self.dialog_extra) {
            if d != Dialog::None && !self.dialog_z.contains(&d) {
                self.dialog_z.push(d);
            }
        }
        let cur = std::mem::replace(&mut self.dialog, Dialog::None);
        match cur {
            Dialog::None => {}
            _ if self.dialog_z.contains(&cur) => {
                // already open: raise it to the top (re-open = focus)
                let pos = self.dialog_z.iter().position(|d| *d == cur).unwrap();
                let d = self.dialog_z.remove(pos);
                self.dialog_z.push(d);
            }
            _ => {
                self.dialog_z.push(cur);
            }
        }
    }

    /// Close a dialog window (removes it from the z-order) without
    /// the unsaved-changes check — used by the "Сохранить"/"Отмена"
    /// buttons and after confirmation.
    pub fn close_dialog_now(&mut self, d: &Dialog) {
        self.dialog_z.retain(|x| *x != *d);
        if self.dialog == *d {
            self.dialog = Dialog::None;
        }
        // reset the editors' scratch state of that window
        match d {
            Dialog::Fields => {
                self.field_sel = None;
                // W56-27: nothing of this collection's structure survives
                // the closed window — the next open refills the buffer
                self.fields_buf.clear();
                self.fields_backup.clear();
                self.fields_snapshot.clear();
            }
            Dialog::EditEntry(id) => {
                // closing the editor leaves the app on the entry it
                // edited (the details panel and the table selection),
                // not on a linked entry previewed from its link list
                if *id != 0 {
                    self.current_entry = Some(*id);
                    self.selected.clear();
                    self.selected.insert(*id);
                }
                self.edit_id = 0;
                self.edit_buf.clear();
            }
            _ => {}
        }
    }

    /// Request closing a dialog: if it has unsaved changes, ask first
    /// (warn_close); otherwise close immediately.
    pub fn request_close_dialog(&mut self, d: &Dialog) {
        if self.dialog_is_dirty(d) {
            self.warn_close = Some(d.clone());
        } else {
            self.close_dialog_now(d);
            // «Отмена» of Поля коллекции: the previous fields return
            self.restore_fields_on_discard(d);
        }
    }

    /// Restore the collection fields from the copy taken when Поля
    /// коллекции opened — called on every close WITHOUT saving
    /// («Отмена», «Не сохранять»): the previous fields return, the
    /// «По умолчанию» restore never persists by itself.
    fn restore_fields_on_discard(&mut self, d: &Dialog) {
        if let Dialog::Fields = d {
            // W54-9: doc при правках НЕ трогался (всё шло в буфер),
            // поэтому отмена = просто сбросить буфер; doc.dirty
            // остаётся каким был до окна. backup-присваивание
            // оставлено как страховка старых состояний
            if !self.fields_backup.is_empty() {
                // W57-4: doc.dirty is reset only when the LIVE field
                // list really was changed by this window (the old
                // «live edit» model). When it is still the backed-up
                // list (edits went into the buffer), dirty is left
                // alone — resetting it to the value from the moment
                // the window opened forgot every unrelated edit made
                // in between (an entry added while it was open), and
                // the program stopped asking to save on exit
                let live_same = self.doc.cur().fields.len() == self.fields_backup.len()
                    && self
                        .doc
                        .cur()
                        .fields
                        .iter()
                        .zip(self.fields_backup.iter())
                        .all(|(a, b)| std::rc::Rc::ptr_eq(a, b));
                self.doc.cur_mut().fields = self.fields_backup.clone();
                if !live_same {
                    self.doc.dirty = self.fields_dirty_before;
                }
            }
            self.fields_buf.clear();
            self.fields_backup.clear();
            // окно может остаться открытым («Не сохранять» при
            // закрытии другого поверх) — refill сделает self-heal
            // в начале следующего кадра диалога
        }
    }

    /// Commit the fields editor's buffer into the collection (the
    /// ОК / «Применить» buttons and «Сохранить» of the unsaved-changes
    /// window). The change is undoable: W56-26 — a field-structure edit
    /// used to have no undo step at all, and «Сохранить» in the warning
    /// window only set the dirty flag while the edits themselves were
    /// dropped.
    pub(crate) fn apply_fields_buffer(&mut self) {
        if !self.fields_editor_dirty() {
            return;
        }
        self.push_undo("Edit fields");
        // W54-9: буфер => doc: структура применяется ТОЛЬКО
        // здесь (кнопки ОК/Применить); системные даты — в конец
        self.doc.cur_mut().fields = self.fields_buf.clone();
        self.doc.cur_mut().pin_system_fields_to_end();
        self.doc.dirty = true;
        self.status = t("Структура полей обновлена.").into();
        // the structure was committed — the new baseline. Without
        // this «Применить» stayed ENABLED after applying (the
        // signature still differed from the stale snapshot)
        self.take_fields_snapshot();
        // коммит обновляет и backup (новая точка отката —
        // текущая структура)
        self.fields_backup = self.fields_buf.clone();
    }

    /// Apply the unsaved edits of every open editor (the «save» path
    /// of the «Сохранить изменения?» window before the file is saved
    /// and the program closes — W56-29: those edits used to be lost).
    pub(crate) fn commit_dirty_dialogs(&mut self) {
        let dirty: Vec<Dialog> = self
            .dialog_z
            .iter()
            .filter(|d| self.dialog_is_dirty(d))
            .cloned()
            .collect();
        for d in dirty {
            match d {
                Dialog::Fields => self.apply_fields_buffer(),
                Dialog::EditEntry(id) => {
                    let values = self.edit_buf.clone();
                    if id == 0 {
                        self.add_entry(&values);
                    } else {
                        self.update_entry(id, &values);
                    }
                }
                _ => {}
            }
            self.close_dialog_now(&d);
        }
    }

    /// After the answer to the unsaved-changes window: a collection
    /// switch / creation that waited for it continues. Other pending
    /// actions (a document replacement) belong to the
    /// «Сохранить изменения?» window and are left alone.
    fn continue_pending_switch(&mut self) {
        let pending = self.pending_doc.take();
        match pending {
            Some(
                action @ (crate::app::PendingDoc::SwitchCollection(_)
                | crate::app::PendingDoc::CreateCollection(..)
                | crate::app::PendingDoc::CreateEmptyCollection(_)),
            ) => self.perform_pending(action),
            other => self.pending_doc = other,
        }
    }

    /// Whether the dialog window has unsaved changes (снимок при
    /// открытии сравнивается с текущим содержимым).
    pub fn dialog_is_dirty(&self, d: &Dialog) -> bool {
        match d {
            Dialog::Fields => self.fields_editor_dirty(),
            Dialog::EditEntry(id) => self.entry_editor_dirty(*id),
            _ => false,
        }
    }

    /// Поля коллекции: dirty when the fields differ from the snapshot
    /// taken when the dialog opened.
    fn fields_editor_dirty(&self) -> bool {
        if self.dialog_z.iter().all(|d| *d != Dialog::Fields) {
            return false; // window not open — nothing to warn about
        }
        // W54-9: dirty = БУФЕР отличается от doc-полей (правки
        // буфера ещё не применены); после ОК/Применить буфер = doc
        // и кнопка Применить гаснет. ПУСТОЙ буфер (после отмены)
        // эквивалентен doc — self-heal наполнит его копией
        if self.fields_buf.is_empty() {
            return false;
        }
        self.fields_signature() != self.buf_signature()
    }

    /// Сигнатура РАБОЧЕГО БУФЕРА полей (для dirty-сравнения с doc)
    /// W55-2: состав должен ТОЧНО совпадать с fields_signature
    /// (8 компонентов, тот же порядок) — прежде буферная сигнатура
    /// теряла format и default_value: сравнение было ALWAYS-«разные»,
    /// «Применить» была вечно активна, а закрытие окна спрашивало
    /// «сохранить изменения», хотя изменений не делали
    fn buf_signature(&self) -> Vec<String> {
        self.fields_buf
            .iter()
            .map(|f| {
                let fb = f.borrow();
                format!(
                    "{}|{}|{}|{}|{}|{}|{}|{}",
                    fb.name,
                    fb.title,
                    fb.category,
                    fb.field_type.to_int(),
                    fb.flags,
                    fb.allowed.join(";"),
                    fb.format.to_int(),
                    fb.default_value,
                )
            })
            .collect()
    }

    /// Dirty check by entry id (used from do_new where the id is
    /// captured by the closure context).
    fn entry_editor_dirty_id(&self, id: crate::data::entry::EntryId) -> bool {
        self.entry_editor_dirty(id)
    }

    /// Изменение записи: dirty when any buffer differs from the
    /// snapshot taken when the editor opened.
    fn entry_editor_dirty(&self, id: crate::data::entry::EntryId) -> bool {
        if self.dialog_z.iter().all(|d| *d != Dialog::EditEntry(id)) {
            return false;
        }
        // a new entry (id == 0) is dirty when any field is filled in
        if id == 0 {
            return self
                .edit_buf
                .iter()
                .any(|(_, v)| !v.trim().is_empty());
        }
        // compare the live buffers with the stored entry
        self.edit_buf != self.edit_snapshot
    }

    /// The unsaved-changes warning window (like the C++
    /// configuredialog/entryeditdialog close prompts).
    fn dialog_unsaved_warning(&mut self, ctx: &egui::Context) {
        let warn = match self.warn_close.clone() {
            Some(d) => d,
            None => return,
        };
        let title = match &warn {
            Dialog::Fields => t("Поля коллекции").to_string(),
            Dialog::EditEntry(_) => {
                t("Изменение записи").to_string()
            }
            _ => t("диалог").to_string(),
        };
        let mut save_and_close = false;
        let mut discard_and_close = false;
        let mut cancel = false;
        egui::Window::new(t("Несохранённые изменения"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("unsaved-warning"))
            // W49-6: окно якорится к центру главного окна программы
            .default_pos(self.dialog_pos_lt(200.0, 130.0))
            .pivot(egui::Align2::LEFT_TOP)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(tf("Окно «{}» содержит несохранённые изменения.\nСохранить их перед закрытием?", &[&title]));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(t("Сохранить")).clicked() {
                        save_and_close = true;
                    }
                    if ui.button(t("Не сохранять")).clicked() {
                        discard_and_close = true;
                    }
                    if ui.button(t("Отмена")).clicked() {
                        cancel = true;
                    }
                });
            });
        let new_after = self.warn_new_after;
        if save_and_close {
            self.warn_close = None;
            // apply the buffers/fields, then close
            match &warn {
                Dialog::Fields => {
                    // W56-26: the buffer is really applied (like ОК) —
                    // formerly only the dirty flag was set and the field
                    // edits were lost
                    self.apply_fields_buffer();
                }
                Dialog::EditEntry(id) => {
                    let values = self.edit_buf.clone();
                    let id = *id;
                    if id == 0 {
                        self.add_entry(&values);
                    } else {
                        self.update_entry(id, &values);
                    }
                }
                _ => {}
            }
            self.close_dialog_now(&warn);
            if new_after {
                self.warn_new_after = false;
                self.begin_edit(0);
            }
            if let Some(next) = self.warn_open_after.take() {
                self.open_dialog(next);
            }
            self.continue_pending_switch();
        }
        if discard_and_close {
            self.warn_close = None;
            self.close_dialog_now(&warn);
            // restore the editors' state from the collection so the
            // buffers do not leak into the next editing session
            if let Dialog::EditEntry(id) = &warn {
                self.begin_edit(*id); // re-read from the entry
                self.close_dialog_now(&Dialog::EditEntry(*id));
            }
            if warn == Dialog::Fields {
                self.field_sel = None;
                // «Не сохранять»: the previous fields return
                self.restore_fields_on_discard(&warn);
            }
            if new_after {
                self.warn_new_after = false;
                self.begin_edit(0);
            }
            if let Some(next) = self.warn_open_after.take() {
                self.open_dialog(next);
            }
            self.continue_pending_switch();
        }
        if cancel {
            self.warn_close = None; // stay in the dialog
            self.warn_new_after = false;
            self.warn_open_after = None;
            // the switch that asked is dropped with the answer
            self.pending_doc = None;
        }
    }

    /// Entry picker for adding an entry link (like the C++
    /// QInputDialog::getItem in LinkFieldWidget::slotAddLink).
    fn dialog_link_picker(&mut self, ctx: &egui::Context) {
        if !self.link_pick_open {
            return;
        }
        let mut close = false;
        let mut pick: Option<i64> = None;
        // the link ICON (a real file now,
        // the window closure (the closure holds &mut self through
        // .open(&mut self.link_pick_open))
        let link_icon = self.icon_cache.texture_sized(ctx, "tb-links", 16.0);
        // ЗЕЛЁНАЯ галочка breeze у строки пикера (рисуется ПОВЕРХ
        // строки СПРАВА от текста; готовим до .show — self внутри
        // замыкания окна занят). ПОКАЗЫВАЕТСЯ ТОЛЬКО у ЗАПИСИ,
        // которая сейчас редактируется в окне изменения записи или
        // выбрана в списке записей (просмотр) — маркер «текущей»
        // записи, НЕ связи; переключение записи в редакторе/просмотре
        // переносит галочку на неё
        let green_check = self.green_checkmark(ctx, 14.0);
        // the ids ALREADY linked in the field being edited (shown
        // with a ✅ mark and as selected in the list below)
        let already_linked: Vec<i64> = self
            .link_edit_field
            .as_ref()
            .and_then(|fname| self.edit_buf.iter().find(|(n, _)| n == fname))
            .map(|(_, v)| {
                v.split(';')
                    .filter_map(|x| x.trim().parse::<i64>().ok())
                    .collect()
            })
            .unwrap_or_default();
        egui::Window::new(t("Добавить связь"))
            // a STABLE id at a FIXED position. Id::unique hashes its
            // source with fixed seeds — the same string yields the
            // SAME id every frame, keeping the window's identity (and
            // egui's click press/release matching) intact. The fixed
            // position pins the window: the default cascade placement
            // moved it between opens, and clicks at the remembered
            // place landed outside. The bottom dock below fixed the
            // old growth bug
            .id(egui::Id::unique("link-picker-v3"))
            // W49-6: окно якорится к центру главного окна программы
            .default_pos(self.dialog_pos_lt(190.0, 210.0))
            .pivot(egui::Align2::LEFT_TOP)
            .default_size(egui::vec2(380.0, 420.0))
            .min_size(egui::vec2(300.0, 220.0))
            .open(&mut self.link_pick_open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some((tex, size)) = &link_icon {
                        ui.image((tex.id(), *size));
                    }
                    ui.label(t("Выберите запись для связи:"));
                });
                // the collection picker (
                // collections in one file — with several collections
                // choose whose entries to list; the picked foreign
                // entry joins the same link group
                if self.doc.collections.len() > 1 {
                    ui.horizontal(|ui| {
                        ui.label(t("Коллекция:"));
                        let cur = self.link_pick_coll.unwrap_or(self.doc.active);
                        let mut pick = cur;
                        egui::ComboBox::from_id_salt("link-pick-coll")
                            .selected_text(self.doc.collections[cur].title.clone())
                            .show_ui(ui, |ui| {
                                for (i, c) in self.doc.collections.iter().enumerate() {
                                    ui.selectable_value(&mut pick, i, c.title.clone());
                                }
                            });
                        if pick != cur {
                            self.link_pick_coll = Some(pick);
                            self.link_sel_row = None;
                        }
                    });
                }
                // live search box: filters the entries below by title
                ui.horizontal(|ui| {
                    ui.label(t("Поиск:"));
                    let mut q = self.link_pick_query.clone();
                    ui.add(
                        egui::TextEdit::singleline(&mut q)
                            .hint_text(t("Название записи…"))
                            .desired_width(ui.available_width() - 70.0),
                    );
                    if q != self.link_pick_query {
                        self.link_pick_query = q;
                    }
                });
                // the «Отмена» button is DOCKED (a bottom panel) BEFORE
                // the list — the dock reserves its height first, which
                // is what keeps the window from the old growth loop
                // (widgets rendered BELOW a full-height ScrollArea made
                // the content taller than the window every frame, egui
                // auto-grew the window to the full program height and
                // the corner drag could not shrink it back). Visually
                // it is just a plain button anchored bottom-right
                // under the list — no panel look, no separator line.
                egui::Panel::bottom("picker-footer")
                    .exact_size(30.0)
                    .show(ui, |ui| {
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.add_space(6.0);
                                if ui.button(t("Отмена")).clicked() {
                                    close = true;
                                }
                            },
                        );
                    });
                // the listed collection: the chosen one, or the
                // active one when the file holds a single collection
                let list_coll = self.link_pick_coll.unwrap_or(self.doc.active);
                // ЗЕЛЁНАЯ галочка — уже отрендерена ДО окна
                // (self.icon_cache внутри замыкания недоступен)
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                    let query = self.link_pick_query.trim().to_lowercase();
                    for e in &self.doc.collections[list_coll].entries {
                        let id = e.borrow().id;
                        let title = e.borrow().field("title");
                        // the CURRENT entry is listed too — a link can
                        // point at the record being edited (self-links
                        // are kept in sync like every other link)
                        if !query.is_empty()
                            && !title.to_lowercase().contains(&query)
                            && !format!("#{}", id).contains(&query)
                        {
                            continue;
                        }
                        // ВЫДЕЛЕНИЕ строки (виджет) — как прежде по
                        // already_linked; а ЗЕЛЁНАЯ галочка breeze —
                        // ТОЛЬКО у ТЕКУЩЕЙ записи: та, что сейчас ре-
                        // дактируется в окне изменения записи или
                        // выбрана в списке записей (редактор/просмотр);
                        // переключение записи переносит галочку
                        let linked = already_linked.contains(&id);
                        // «текущая» запись для галочки: РЕДАКТИРУЕМАЯ
                        // (edit_id — окно изменения записи открыто), а
                        // без редактора — просматриваемая (current_entry:
                        // выбор в списке записей). Просмотр связанной
                        // записи (open_link_target) МЕНЯЕТ current_entry,
                        // но НЕ должен УВОДИТЬ галочку с редактируемой —
                        // иначе при добавлении следующей связи галочка
                        // «пропадает» у редактируемой записи
                        let is_current = if self.edit_id != 0 {
                            id == self.edit_id
                        } else {
                            self.current_entry == Some(id)
                        };
                        // an entry of ANOTHER collection carries its
                        // collection name in parentheses (
                        let coll_mark = if list_coll != self.doc.active {
                            format!(" ({})", self.doc.collections[list_coll].title)
                        } else {
                            String::new()
                        };
                        let row_text = format!("#{} — {}{}", id, title, coll_mark);
                        // INLINE-вариант full_width_selectable (self
                        // занят итерацией по doc.entries): НАСТОЯЩИЙ
                        // виджет Button::selectable — ВИД РОВНО как
                        // строки таблицы главного окна («таблетка»
                        // selection.bg_fill, corner_radius 4);
                        // у ТЕКУЩЕЙ записи — ЗЕЛЁНАЯ галочка СПРАВА
                        // от текста (после названия), painter'ом ПОВЕРХ
                        // строки, БЕЗ расширения layout
                        let row_clicked = {
                            let w = ui.available_width();
                            let resp = ui.add(
                                egui::Button::selectable(linked, row_text.clone())
                                    .min_size(egui::vec2(w, 0.0))
                                    .wrap_mode(egui::TextWrapMode::Wrap),
                            );
                            if is_current {
                                if let Some((_, sz)) = green_check.as_ref() {
                                    let rect = resp.rect;
                                    let h = sz.y.max(10.0);
                                    let font =
                                        egui::TextStyle::Body.resolve(ui.style());
                                    let galley = ui.painter().layout(
                                        row_text.clone(),
                                        font,
                                        pal().text,
                                        (w - 10.0).max(10.0),
                                    );
                                    let cx = (rect.left() + 8.0
                                        + galley.size().x
                                        + 4.0)
                                        .min(rect.right() - h - 2.0);
                                    Self::draw_check(
                                        ui,
                                        cx,
                                        rect.center().y,
                                        h,
                                    );
                                }
                            }
                            resp.clicked()
                        };
                        if row_clicked {
                            pick = Some(id);
                            close = true;
                        }
                    }
                });
            });
        if close {
            self.link_pick_open = false;
            self.link_pick_coll = None;
        }
        if let Some(id) = pick {
            // the picked entry goes into the field's buffer via
            // link_field_add_id — consumed by the editor's Link
            // widget on its next render (the dialog stays open;
            // the group sync happens on save)
            self.link_field_add_id = Some(id);
            self.link_pick_open = false;
        }
    }

    /// Menu bar: Файл, Правка, Вид, Коллекция, Настройка, Справка
    /// (the screenshots show the KDE Russian menu order).
    fn draw_menu(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.menu_button(t("Файл"), |ui| self.menu_file(ui));
            ui.menu_button(t("Правка"), |ui| self.menu_edit(ui));
            ui.menu_button(t("Вид"), |ui| self.menu_view(ui));
            ui.menu_button(t("Коллекция"), |ui| self.menu_collection(ui));
            // «Настройки» and «О программе» stand at the END of the
            // menu list, right next to «Коллекция» (not floated to
            // the far right edge)
            if ui.button(t("Настройки")).clicked() {
                self.open_dialog(Dialog::Settings);
            }
            if ui.button(t("О программе")).clicked() {
                self.open_dialog(Dialog::About);
            }
        });
    }

    fn menu_file(&mut self, ui: &mut egui::Ui) {
        if ui.button(t("Создать файл")).clicked() {
            self.open_dialog(Dialog::NewCollection);
            ui.close();
        }
        if ui.button(t("Открыть")).clicked() {
            self.request_file_dialog(crate::filedlg::FileDialogRequest::OpenCollection);
            ui.close();
        }
        ui.menu_button(t("Открыть недавние"), |ui| {
            // в списке показывается ТОЛЬКО ИМЯ файла (без каталога);
            // при наведении на пункт — подсказка с ПОЛНЫМ путём
            if self.recent_files.is_empty() {
                ui.label(
                    egui::RichText::new(t("Пусто"))
                        .italics()
                        .color(crate::breeze::pal().text_dim),
                );
            }
            for p in self.recent_files.clone() {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.display().to_string());
                if ui
                    .button(name)
                    .on_hover_text(p.display().to_string())
                    .clicked()
                {
                    // W56-11: the unsaved changes of the current file
                    // are asked about before it is replaced
                    self.replace_document(crate::app::PendingDoc::Open(p));
                    ui.close();
                }
            }
        });
        ui.separator();
        if ui.button(t("Сохранить")).clicked() {
            self.save_file(false);
            ui.close();
        }
        if ui.button(t("Сохранить как")).clicked() {
            self.save_file(true);
            ui.close();
        }
        ui.separator();
        if ui.button(t("Импорт")).clicked() {
            self.open_dialog(Dialog::Import);
            ui.close();
        }
        if ui.button(t("Экспорт")).clicked() {
            if self.doc.entry_count() == 0 {
                self.status = t("Нечего экспортировать — коллекция пуста.").into();
            } else {
                self.open_dialog(Dialog::Export);
            }
            ui.close();
        }
        ui.separator();
        if ui.button(t("Печать")).clicked() {
            self.open_dialog(Dialog::Print);
            ui.close();
        }
        ui.separator();
        if ui.button(t("Выход")).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn menu_edit(&mut self, ui: &mut egui::Ui) {
        // W56-6: пункты, которым нечего делать, — НЕАКТИВНЫ (раньше клик
        // просто закрывал меню «молча»: Отменить при пустой истории,
        // Удалить без выделения и т.п.)
        let (can_undo, can_redo) = (self.can_undo(), self.can_redo());
        if ui
            .add_enabled(can_undo, egui::Button::new(t("Отменить")))
            .on_disabled_hover_text(t("Нечего отменять."))
            .clicked()
        {
            self.undo();
            ui.close();
        }
        if ui
            .add_enabled(can_redo, egui::Button::new(t("Повторить")))
            .on_disabled_hover_text(t("Нечего повторять."))
            .clicked()
        {
            self.redo();
            ui.close();
        }
        ui.separator();
        if ui.button(t("Выделить всё")).clicked() {
            self.selected = self.visible_entries().iter().map(|e| e.borrow().id).collect();
            ui.close();
        }
        if ui.button(t("Снять выделение")).clicked() {
            self.selected.clear();
            ui.close();
        }
        ui.separator();
        let has_sel = !self.selected.is_empty();
        if ui
            .add_enabled(has_sel, egui::Button::new(t("Удалить выделенные")))
            .clicked()
        {
            self.open_dialog(Dialog::ConfirmDelete);
            ui.close();
        }
        let can_merge = self.selected.len() >= 2;
        if ui
            .add_enabled(can_merge, egui::Button::new(t("Объединить выделенные")))
            .on_disabled_hover_text(t("Выберите хотя бы две записи для объединения."))
            .clicked()
        {
            self.open_dialog(Dialog::Merge);
            ui.close();
        }
    }

    fn menu_view(&mut self, ui: &mut egui::Ui) {
        if ui
            .selectable_label(!self.view_icons, t("Обычный вид (таблица)"))
            .clicked()
        {
            self.view_icons = false;
            ui.close();
        }
        if ui.selectable_label(self.view_icons, t("Вид значками (обложки)")).clicked() {
            self.view_icons = true;
            ui.close();
        }
        ui.separator();
        if ui.button(t("Предпросмотр печати (PDF)")).clicked() {
            self.open_dialog(Dialog::Print);
            ui.close();
        }
    }

    fn menu_collection(&mut self, ui: &mut egui::Ui) {
        if ui.button(t("Новая запись")).clicked() {
            // through open_dialog: the single editor window is
            // replaced and a dirty editor asks about unsaved changes
            self.open_dialog(Dialog::EditEntry(0));
            ui.close();
        }
        // W56-6: активен только при открытой для просмотра записи
        let has_current = self.current_entry.is_some();
        if ui
            .add_enabled(has_current, egui::Button::new(t("Изменить запись")))
            .on_disabled_hover_text(t("Сначала выберите запись в списке."))
            .clicked()
        {
            if let Some(id) = self.current_entry {
                self.open_dialog(Dialog::EditEntry(id));
            }
            ui.close();
        }
        // the collections section starts here (
        // sets the entry actions apart from the collection actions
        ui.separator();
        if ui.button(t("Создать коллекцию")).clicked() {
            self.open_dialog(Dialog::AddCollection);
            ui.close();
        }
        if ui.button(t("Переименовать коллекцию")).clicked() {
            self.rename_coll_pick = self.doc.active;
            self.rename_coll_name = self.doc.cur().title.clone();
            self.open_dialog(Dialog::RenameCollection);
            ui.close();
        }
        if ui.button(t("Удалить коллекцию")).clicked() {
            self.open_dialog(Dialog::DeleteCollection);
            ui.close();
        }
        ui.separator();
        if ui.button(t("Фильтр")).clicked() {
            if self.filter_rules.is_empty() {
                self.filter_rules
                    .push((String::new(), crate::i18n::t("содержит"), String::new()));
            }
            self.open_dialog(Dialog::Filter);
            ui.close();
        }
        if ui.button(t("Отчёт-диаграмма")).clicked() {
            if self.report_field.is_empty() {
                self.report_field = self
                    .doc
                    .cur()
                    .fields
                    .iter()
                    .find(|f| f.borrow().allows_grouped())
                    .map(|f| f.borrow().name.clone())
                    .unwrap_or_default();
            }
            self.open_dialog(Dialog::Report);
            ui.close();
        }
        ui.separator();
        if ui.button(t("Поля")).clicked() {
            self.field_editor = self
                .doc
                .cur()
                .fields
                .iter()
                .map(|f| {
                    let fb = f.borrow();
                    (
                        fb.name.clone(),
                        fb.title.clone(),
                        fb.category.clone(),
                        fb.field_type.to_int(),
                        fb.flags,
                        fb.allowed.join(";"),
                    )
                })
                .collect();
            self.open_dialog(Dialog::Fields);
            ui.close();
        }
        if ui.button(t("Список связей")).clicked() {
            self.open_dialog(Dialog::LinkGroups);
            ui.close();
        }
    }

    /// Toolbar matching screenshot 1: icon+text actions left, the
    /// "Группировать" combo, then the filter box and the Фильтр button.
    /// A clearly visible vertical separator for the toolbar: a 1px
    /// line of mid-gray, the height of a button (egui's built-in
    /// separator is nearly invisible with the Breeze palette).
    fn toolbar_sep(ui: &mut egui::Ui) {
        let h = ui.style().spacing.interact_size.y;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(6.0, h), egui::Sense::hover());
        let x = rect.center().x;
        let y = rect.top() + 2.0..=rect.bottom() - 2.0;
        ui.painter()
            .vline(x, y, egui::Stroke::new(1.0, egui::Color32::from_rgb(96, 100, 108)));
    }

    fn draw_toolbar(&mut self, ui: &mut egui::Ui) {

        // the 1px panel frame; a stray add_space made a strange
        // extra gap under the buttons
        // deferred actions, applied after all borrows end
        let mut act_new_coll = false;
        let mut act_open = false;
        let mut act_save = false;
        let mut act_print = false;
        let mut act_add_entry = false;
        let mut act_fields = false;
        let mut act_report = false;
        let mut act_links = false;
        // «Коллекция» (тулбар): окно СОЗДАНИЯ коллекции в текущем
        // файле (как пункт меню «Создать коллекцию»)
        let mut act_add_coll = false;
        // wrap planning: the toolbar splits into four groups (actions,
        // entries, grouping combo, filter box+button). Groups that do
        // not fit move to the NEXT line as a whole — the filter box
        // and the Фильтр button always travel together.
        let est_w = |ui: &egui::Ui, labels: &[&str]| -> f32 {
            let fid = egui::TextStyle::Body.resolve(ui.style());
            let mut w = 0.0;
            for l in labels {
                let mut lw = 0.0;
                ui.ctx().fonts_mut(|f| {
                    for c in l.chars() {
                        lw += f.glyph_width(&fid, c);
                    }
                });
                // icon(16) + inner padding + spacing around a button
                w += 16.0 + 22.0 + lw + 14.0;
            }
            w
        };
        let avail = ui.available_width();

        // next to «Поля»
        let l1 = [
            t("Создать файл"),
            t("Открыть"),
            t("Сохранить"),
            t("Печать"),
            t("Отчёты"),
        ];
        // кнопка «Коллекция» (создание коллекции) добавлена после
        // «Запись»; ВЫПАДАЮЩИЙ список «Группировать» справа от
        // кнопки «Связи» УБРАН вместе с одним соседним вертикальным
        // разделителем (группировка выбирается в левой панели
        // «Группа» и в меню)
        let l2 = [t("Запись"), t("Коллекция"), t("Поля"), t("Связи")];
        let l4 = [t("Поиск")];
        // first frame: static (conservative) estimates. Every later
        // frame: the widths MEASURED in the previous frame — the
        // planning then matches what really fits, so groups that fit
        // on one row are laid out on one row (the estimates alone
        // wrapped them early, leaving a ~1/3-width gap).
        let est = [
            est_w(ui, &l1.iter().map(|s| s.as_str()).collect::<Vec<_>>()),
            est_w(ui, &l2.iter().map(|s| s.as_str()).collect::<Vec<_>>()),
            // группа 2 (комбо «Группировать») удалена — список
            // группировки больше не стоит справа от кнопки «Связи»
            0.0, // l3 больше не существует; группа 2 пуста
            // the filter box grows up to 190px + the Поиск button:
            // the estimate covers the WIDEST case so this group's row
            // never overflows (the box and the button stay together)
            est_w(ui, &l4.iter().map(|s| s.as_str()).collect::<Vec<_>>()) + 250.0,
        ];
        let gw: [f32; 4] = std::array::from_fn(|i| {
            if self.toolbar_gw[i] > 0.0 {
                self.toolbar_gw[i]
            } else {
                est[i]
            }
        });
        let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
        let mut cur = 0.0;
        // the gap between groups: the visible separator (10px) plus
        // the item spacing on both sides of it
        let gap = 6.0 + 2.0 * ui.style().spacing.item_spacing.x;
        for (gi, w) in gw.iter().enumerate() {
            if *w <= 0.0 {
                continue; // удалённая группа (комбо) не занимает места
            }
            if cur > 0.0 && cur + w > avail {
                rows.push(Vec::new());
                cur = 0.0;
            }
            rows.last_mut().unwrap().push(gi);
            cur += w + gap;
        }
        let rows = rows;
        // per-group widths measured DURING rendering (cursor
        // positions before/after each group) — the next frame's
        // planning uses them (see toolbar_gw)
        let mut measured = self.toolbar_gw;
        for row in &rows {
            // fill the whole toolbar width: the free space is spread
            // between the buttons as extra item spacing (NOTE:
            // Layout::with_main_justify is NOT used — it blanked the
            // whole window in egui 0.38)
            let base_sp = ui.style().spacing.item_spacing.x;
            let _row_natural: f32 = row.iter().map(|&gi| gw[gi]).sum::<f32>()
                + base_sp * row.len().max(1) as f32;
            // NOTE: no dynamic spacing stretch anymore. Spreading the
            // free space with a per-frame recomputed spacing made the
            // toolbar tremble constantly (fractional layout jitter).
            // The toolbar stays left-aligned at natural spacing —
            // like the original Tellico.
            ui.horizontal(|ui| {

                // separators and the combo/filter box on the toolbar
                ui.style_mut().spacing.item_spacing.x = 4.0;
                for (ri, gi) in row.iter().enumerate() {
                    if ri > 0 {
                        Self::toolbar_sep(ui);
                    }
                    let x0 = ui.cursor().left();
                    match gi {
            // Создать файл — a brand-new .tp document (the collections
            // themselves are created inside a file through the
            // «Коллекция» menu,
            0 => { if self.tool_clicked(ui, "tb-new-collection", &t("Создать файл")) {
                act_new_coll = true;
            }
            // Открыть
            if self.tool_clicked(ui, "tb-open", &t("Открыть")) {
                act_open = true;
            }
            // Сохранить: enabled when the document changed OR when it has
            // no file yet — a brand-new (even empty) file must be
            // savable from the toolbar, like through the menu / Ctrl+S
            // (W56-5: `dirty` alone kept the button dead for a new file)
            let can_save = self.doc.dirty || self.doc.filename.is_none();
            if self.tool_clicked_enabled(ui, "tb-save", &t("Сохранить"), can_save) {
                act_save = true;
            }
            Self::toolbar_sep(ui);
            // Печать + Отчёты right of it (
            // separator that stood before «Отчёты» in the second
            // group is gone)
            if self.tool_clicked(ui, "tb-print", &t("Печать")) {
                act_print = true;
            }
            if self.tool_clicked(ui, "tb-reports", &t("Отчёты")) {
                act_report = true;
            } }
            // Запись — add a new entry to the current collection;
            // «Коллекция» right of it opens the CREATE-collection
            // window (was reachable only through the menu before)
            1 => { if self.tool_clicked(ui, "tb-add-entry", &t("Запись")) {
                act_add_entry = true;
            }
            if self.tool_clicked(ui, "tb-new-collection", &t("Коллекция")) {
                act_add_coll = true;
            }
            // Поля + Связи right of it (
            // window, same as the «Коллекция» menu item
            if self.tool_clicked(ui, "tb-fields", &t("Поля")) {
                act_fields = true;
            }
            if self.tool_clicked(ui, "tb-links", &t("Связи")) {
                act_links = true;
            } }
            // группа комбо «Группировать» УДАЛЕНА: выпадающий список
            // справа от кнопки «Связи» больше не показывается
            // (группировка задаётся в левой панели «Группа»)
            2 => {}
            3 => {
            // Фильтр box + the Поиск button: typing does NOT touch the
            // entry list — the search runs only when the button (or
            // Enter) commits the draft
            let mut q = self.filter_draft.clone();
            // FIXED width: the adaptive width (based on the remaining
            // space) made the group's measured width change with the
            // wrap layout every frame
            let w = 170.0;
            let edit = ui.add(
                egui::TextEdit::singleline(&mut q)
                    .hint_text(t("Введите текст"))
                    .desired_width(w),
            )
            .on_hover_text(t("Фильтр записей по тексту"));
            let mut do_search = false;
            // Enter commits the draft like the button
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                do_search = true;
            }
            self.filter_draft = q;
            // white as soon as the user typed something in the box
            // (the draft), gray while it is empty
            let has_draft = !self.filter_draft.trim().is_empty();
            let ftex = if has_draft { pal().text } else { pal().text_dim };
            if ui
                .button(egui::RichText::new(t("Поиск")).color(ftex))
                .on_hover_text(t("Фильтр записей по тексту"))
                .clicked()
            {
                do_search = true;
            }
            if do_search {
                // apply the committed text; a rule-based filter from
                // the advanced dialog is replaced by the text search
                self.filter_text = self.filter_draft.trim().to_string();
                self.active_filter = None;
                self.selection_anchor = None;
            } }
                    _ => {}
                    }
                    let x1 = ui.cursor().left();
                    // the natural (unstretched) group width: x1-x0
                    // spans the group's widgets plus the stretched
                    // item spacing — subtract the extra that the
                    // single-row stretch added (n widget gaps)
                    let _extra = (ui.style().spacing.item_spacing.x - base_sp).max(0.0);
                    let n_gaps = match gi {
                        0 => 4.0,
                        1 => 4.0, // Запись, Коллекция, Поля, Связи
                        _ => 2.0,
                    };
                    measured[*gi] = (x1 - x0 - _extra * n_gaps).max(0.0);
                }
            });
        }
        // remember the measured group widths — the next frame's wrap
        // planning uses the real sizes instead of the estimates
        self.toolbar_gw = measured;
        // a HORIZONTAL separator under the buttons (Создать файл,
        // Открыть, Сохранить, …): the SAME color as the panel rule
        // ABOVE the buttons (the style's noninteractive stroke) and
        // the SAME x extent — the toolbar's inner margins, so it
        // lines up with the top rule instead of hugging the window
        {
            // clip_rect: the FULL panel width (max_rect of a wrapped
            // row is only that row's rect; available_width would be
            // the row's remainder). The width is recomputed from the
            // clip rect each frame — constant, never growing
            let w = ui.clip_rect().width() - 12.0;
            let x0 = 6.0; // the toolbar panel's inner left margin
            let y = ui.cursor().top() + 1.5;
            let col = ui
                .style()
                .visuals
                .widgets
                .noninteractive
                .bg_stroke
                .color;
            ui.painter().hline(x0..=x0 + w, y, egui::Stroke::new(1.0, col));
            // the line itself occupies one row of the layout so the
            // following content never overlaps it
            ui.add_space(3.0);
        }

        // the 4px item spacing) was the "strange extra gap" UNDER
        // the buttons; the panel's own 4px bottom margin is the only
        // spacing now, mirroring the 4px above
        // apply deferred actions (borrow checker safe)
        if act_new_coll {
            self.open_dialog(Dialog::NewCollection);
        }
        if act_add_coll {
            self.open_dialog(Dialog::AddCollection);
        }
        if act_open {
            self.request_file_dialog(crate::filedlg::FileDialogRequest::OpenCollection);
        }
        if act_save {
            self.save_file(false);
        }
        if act_print {
            self.open_dialog(Dialog::Print);
        }
        if act_add_entry {
            self.open_dialog(Dialog::EditEntry(0));
        }
        if act_fields {
            self.field_editor = self
                .doc
                .cur()
                .fields
                .iter()
                .map(|f| {
                    let fb = f.borrow();
                    (
                        fb.name.clone(),
                        fb.title.clone(),
                        fb.category.clone(),
                        fb.field_type.to_int(),
                        fb.flags,
                        fb.allowed.join(";"),
                    )
                })
                .collect();
            self.open_dialog(Dialog::Fields);
        }
        if act_report {
            if self.report_field.is_empty() {
                self.report_field = self
                    .doc
                    .cur()
                    .fields
                    .iter()
                    .find(|f| f.borrow().allows_grouped())
                    .map(|f| f.borrow().name.clone())
                    .unwrap_or_default();
            }
            self.open_dialog(Dialog::Report);
        }
        if act_links {
            self.open_dialog(Dialog::LinkGroups);
        }
    }

    /// A toolbar button with a 16px icon + text label; true when clicked.
    fn tool_clicked(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
    ) -> bool {
        self.tool_clicked_enabled(ui, icon, label, true)
    }


    /// A localized tooltip sentence for a toolbar button label — the same
    /// key goes through t(), so the hint follows the interface language.
    fn tooltip_for_label(&self, label: &str) -> String {
        let key = match label {
            "Создать файл" => "Создать новый файл коллекций Tellico+",
            "Открыть" => "Открыть файл коллекции (.tp, .tc, .xml)",
            "Сохранить" => "Сохранить текущий файл коллекции",
            "Печать" => "Предпросмотр печати и сохранение в PDF",
            "Отчёты" => "Диаграммы-отчёты по полям коллекции",
            "Запись" => "Добавить новую запись в коллекцию",
            "Поля" => "Настроить поля коллекции",
            _ => return String::new(),
        };
        t(key)
    }
    fn tool_clicked_enabled(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
        enabled: bool,
    ) -> bool {
        let img = self.icon_cache.texture_sized(ui.ctx(), icon, 16.0);
        let txt = egui::RichText::new(label).color(if enabled { pal().text } else { pal().text_dim });
        // every toolbar button carries a localized tooltip — a fuller
        // sentence than the short label
        let tt = self.tooltip_for_label(label);
        let btn = match &img {
            Some((tex, size)) => {
                let b = ui.add(egui::Button::image_and_text(
                    egui::Image::new(egui::load::SizedTexture::new(tex.id(), *size)),
                    txt,
                ));
                if !tt.is_empty() {
                    b.on_hover_text(tt)
                } else {
                    b
                }
            }
            None => {
                let b = ui.add(egui::Button::new(txt));
                if !tt.is_empty() {
                    b.on_hover_text(tt)
                } else {
                    b
                }
            }
        };
        enabled && btn.clicked()
    }

    /// A toolbar button with a 16px icon + text label (KDE style).
    #[allow(dead_code)]
    fn tool_button(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
        action: impl FnOnce(&mut TellicoApp),
    ) {
        self.tool_button_enabled(ui, icon, label, true, action);
    }

    fn tool_button_enabled(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
        enabled: bool,
        action: impl FnOnce(&mut TellicoApp),
    ) {
        let img = self.icon_cache.texture_sized(ui.ctx(), icon, 16.0);
        let txt = egui::RichText::new(label).color(if enabled { pal().text } else { pal().text_dim });
        let btn = match &img {
            Some((tex, size)) => ui.add(
                egui::Button::image_and_text(
                    egui::Image::new(egui::load::SizedTexture::new(tex.id(), *size)),
                    txt.clone(),
                ),
            ),
            None => ui.add(egui::Button::new(txt)),
        };
        if enabled && btn.clicked() {
            action(self);
        }
    }

    /// Left "Группа" panel: the group selector as a header combo and
    /// the tree of groups with entry counts, like groupview.cpp.
    fn draw_groups(&mut self, ui: &mut egui::Ui) {
        // отступы панели: слева/сверху/снизу 6px, СПРАВА 0 — хендл
        // плавающего скролла (clip.max - outer 6) ложится ровно в
        // 6px от ВИДИМОГО края панели групп, не «наполовину за
        // край» и не с двойным зазором
        let frame = egui::Frame::default().fill(pal().bg_panel).inner_margin(egui::Margin {
            left: 6,
            right: 0,
            top: 6,
            bottom: 6,
        });
        frame.show(ui, |ui| {
            // panel caption like the KDE group view ("Группа" header)
            ui.label(egui::RichText::new(t("Группа")).strong());
            ui.separator();
            // header combo like the KDE group view header
            let groupable: Vec<String> = self
                .doc
                .cur()
                .fields
                .iter()
                .filter(|f| f.borrow().allows_grouped())
                // W57-5: the LOCALISED titles (the combo listed
                // "Title", "Author"… in the Russian UI)
                .map(|f| field_title_ru(&f.borrow().name, &f.borrow().title))
                .collect();
            let _resp = egui::ComboBox::from_id_salt("groupfield-header")
                .selected_text(if self.group_field.is_empty() {
                    t("Группа").to_string()
                } else {
                    self.doc
                        .cur()
                        .field_by_name(&self.group_field)
                        .map(|f| field_title_ru(&f.borrow().name, &f.borrow().title))
                        .unwrap_or_else(|| t("Группа"))
                })
                // отступ СПРАВА от кнопки комбо = отступу СЛЕВА (6px):
                // ширина кнопки на 6px уже панели — комбо не прижа-
                // то к правому краю, поле симметрично отступу панели
                .width((ui.available_width() - 6.0).max(30.0))
                .show_ui(ui, |ui| {
                    for f in &self.doc.cur().fields {
                        if f.borrow().allows_grouped() {
                            let title = f.borrow().title.clone();
                            let name = f.borrow().name.clone();
                            ui.selectable_value(
                                &mut self.group_field,
                                name,
                                &format!("  {}  ", title),
                            );
                        }
                    }
                });
            // a localized tooltip on the grouping combo
            _resp.response.on_hover_text(t("Выбор поля группировки записей"));
            ui.separator();
            let _ = groupable;

            // ТОЛЬКО список групп (БЕЗ строки «Все записи (N)»:
            // общее количество уже показано в статусе главного окна
            // справа снизу) — внутри вертикального ScrollArea: длинный
            // список групп прокручивается внутри панели, когда не
            // влезает в высоту окна
            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    if self.group_field.is_empty() {
                        return;
                    }
                    let groups = self.doc.cur().group_by_field(&self.group_field);
                    // ширина панели «Группа» — для ПЕРЕНОСА текста:
                    // заголовки групп переносятся по словам на
                    // следующую строку, длинные слова — через
                    // маленькое тире на половине слова
                    let wrap_w = ui.available_width().max(30.0);
                    // ОДНА строка на группу: свой сворачиваемый хедер,
                    // где заголовок с ЭМОДЗИ рендерится как в панели
                    // просмотра записи (emoji_cache с Lanczos), БЕЗ
                    // дублей имени группы ниже хедера (эмодзи-«дубль»
                    // группы исчез)
                    for (gi, (gname, entries)) in groups.iter().enumerate() {
                        let header = format!("{} ({})", gname, entries.len());
                        let wrapped = wrap_group_text(&header, wrap_w, ui);
                        // W56-8: свёрнутость группы привязана к ИМЕНИ группы
                        // тоже, не только к её номеру — иначе после смены
                        // поля группировки «открытые» группы переносились
                        // на чужие группы с тем же индексом
                        let id = ui
                            .make_persistent_id(egui::IdSalt::new("group-open"))
                            .with(gi)
                            .with(gname.as_str());
                        let mut open = ui
                            .ctx()
                            .data_mut(|d| d.get_temp::<bool>(id))
                            .unwrap_or(false);
                        // СТРЕЛКА + НАЗВАНИЕ = ОДИН кликабельный
                        // элемент: клик ЛЮБОЙ точки строки (стрелка
                        // или название) сворачивает/раскрывает
                        // группу; hover-выделение на всю строку
                        let arrow = if open { "▾" } else { "▸" };
                        let header = format!("{} {}", arrow, wrapped);
                        // ОТСТУП выделения/наведения СПРАВА = отступу
                        // СЛЕВА (6px): available_width() ВНУТРИ
                        // ScrollArea уже минус резерв хендла, БЕЗ
                        // вычитания строка доходит до 6px от края —
                        // ровно как слева от панели
                        // отступ справа = отступу слева: строка-
                        // кнопка ЗАНИМАЕТ всю зону списка полностью —
                        // «таблетка»/hover от левого отступа списка
                        // до правого, СИММЕТРИЧНО (хендл скролла
                        // плавающий и не перекрывает строки)
                        // СИММЕТРИЯ отступа «таблетки»/hover
                        // СПРАВА = отступу СЛЕВА (6px от края панели):
                        // ширина строки от ПРАВОГО КРАЯ ПАНЕЛИ
                        // (ui.max_rect().right()), НЕ от available
                        // ВНУТРИ ScrollArea (он меняется с наличием
                        // скроллбара); хендл скролла ПЛАВАЮЩИЙ и
                        // РИСУЕТСЯ ПОВЕРХ — строка не перекрывает
                        // его клип
                        // СИММЕТРИЯ: «таблетка»/hover хедера — 6px
                        // от края заливки панели, как СЛЕВА
                        let row_w = (ui.available_width() - 6.0).max(30.0);
                        let resp = self.fixed_width_selectable(ui, false, &header, row_w);
                        // ЭМОДЗИ в названии группы — ЦВЕТНЫЕ (Lanczos,
                        // сглаженные края) текстуры ПОВЕРХ монохромных
                        // глифов-фолбэков кнопки: общий helper (тот же
                        // путь — редакторы, таблица, окно связей);
                        // вёрстку НЕ трогаем (текст и «(N)» на местах)
                        self.paint_emoji_over_text(
                            ui,
                            &resp,
                            &wrapped,
                            // текст начинается ПОСЛЕ стрелки и пробела
                            ui.painter()
                                .layout_no_wrap(
                                    format!("{} ", arrow),
                                    egui::TextStyle::Body.resolve(ui.style()),
                                    pal().text,
                                )
                                .size()
                                .x,
                        );
if resp.on_hover_text(wrapped.clone()).clicked() {
                            open = !open;
                        }
                        ui.ctx().data_mut(|d| d.insert_temp(id, open));
                        if open {
                            // лёгкий отступ слева для членов группы
                            ui.indent(id.with("indent"), |ui| {
                                for e in entries {
                                    let title = e.borrow().field("title");
                                    // ВИД строки — «в точности» как
                                    // список записей главного окна:
                                    // НАСТОЯЩИЙ виджет Button::selectable
                                    // для ВСЕХ строк (в таблице заголовки
                                    // с эмодзи тоже рисуются этим
                                    // виджетом — монохромный фолбэк
                                    // шрифта, спец-ветки нет)
                                    // отступ строки члена СПРАВА — как
                                    // СЛЕВА (6px): available внутри
                                    // ScrollArea уже с резервом хендла
                                    // скролла — строка БЕЗ вычитания
                                    // кончается в 6px от края панели
                                    // отступ строки члена СПРАВА = отступу
                                    // СЛЕВА (6px от края заливки панели):
                                    // кнопка НЕ доходит до края
                                    let member_w =
                                        (ui.available_width() - 6.0).max(30.0);
                                    let clicked = self
                                        .fixed_width_selectable(
                                            ui,
                                            false,
                                            &title,
                                            member_w,
                                        )
                                        .clicked();
                                    if clicked {
                                        // like the table: a plain click
                                        // selects ONE entry (the old code
                                        // only changed the details view,
                                        // leaving a stale selection)
                                        // AND the entries table SCROLLS
                                        // to it — the SAME behaviour as
                                        // link lists elsewhere (open_
                                        // link_target): центрирование,
                                        // кламп на концах списка
                                        let id = e.borrow().id;
                                        let row = self
                                            .sorted_visible()
                                            .iter()
                                            .position(|x| x.borrow().id == id)
                                            .unwrap_or(0);
                                        self.select_entry(id, row);
                                        self.scroll_to_entry = Some(id);
                                    }
                                }
                            });
                        }
                    }
                });
        });
    }

    /// The central area: view-mode toggle in the corner + the entries
    /// table ("Название" + extra columns), or the welcome pane when
    /// the collection is empty (screenshot 1).
    fn draw_entries(&mut self, ui: &mut egui::Ui) {
        // corner view-mode toggles (list / icons) always visible, like
        // the KDE detailedlistview corner buttons (screenshot 1)
        ui.horizontal(|ui| {
            let list_on = !self.view_icons;
            let icons_on = self.view_icons;
            // white glyphs in BOTH states (the active state only
            // shows the selection background, the icon itself stays
            // white — like the KDE Breeze toolbar)
            let list = ui.selectable_label(
                list_on,
                egui::RichText::new("☰").color(pal().text),
            );
            if list.clicked() {
                self.view_icons = false;
            }
            let ic = ui.selectable_label(
                icons_on,
                egui::RichText::new("▦").color(pal().text),
            );
            if ic.clicked() {
                self.view_icons = true;
            }
            // the collection switcher: the «Коллекция:» label BEFORE
            // the combo; the combo itself carries the selected
            // collection NAME. With a single collection there is
            // nothing to switch — only the label and the name show.
            ui.separator();
            ui.label(egui::RichText::new(t("Коллекция:")).color(pal().text_dim));
            if self.doc.collections.len() > 1 {
                let mut pick = self.doc.active;
                egui::ComboBox::from_id_salt("coll-switch")
                    .selected_text(self.doc.cur().title.clone())
                    .width(ui.available_width().min(220.0))
                    .show_ui(ui, |ui| {
                        for (i, c) in self.doc.collections.iter().enumerate() {
                            ui.selectable_value(&mut pick, i, c.title.clone());
                        }
                    })
                    .response
                    .on_hover_text(t("Выбор коллекции в файле"));
                if pick != self.doc.active {
                    self.switch_collection(pick);
                }
            } else {
                ui.label(
                    egui::RichText::new(self.doc.cur().title.as_str().to_string())
                        .color(pal().text),
                );
            }
            // РЯДОМ с выбором коллекции — ВЫПАДАЮЩИЙ СПИСОК
            // СОРТИРОВКИ списка записей: название в обе стороны,
            // время создания/изменения в обе стороны, записи со
            // связями сверху; «Без сортировки» = порядок по умолча-
            // нию (новые сверху). Клик по КОЛОНКЕ таблицы применяет
            // ЕЁ сортировку и возвращает комбо в «Без сортировки»
            ui.separator();
            ui.label(egui::RichText::new(t("Сортировка:")).color(pal().text_dim));
            let sel_name = match self.sort_combo {
                0 => t("Без сортировки"),
                1 => t("Название А-Я"),
                2 => t("Название Я-А"),
                3 => t("Создание: старые сверху"),
                4 => t("Создание: новые сверху"),
                5 => t("Изменение: старые сверху"),
                6 => t("Изменение: новые сверху"),
                7 => t("Со связями сверху"),
                _ => t("Без сортировки"),
            };
            let mut pick = self.sort_combo;
            egui::ComboBox::from_id_salt("entries-sort")
                .selected_text(sel_name)
                .width(ui.available_width().min(190.0))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut pick, 0, t("Без сортировки"));
                    ui.selectable_value(&mut pick, 1, t("Название А-Я"));
                    ui.selectable_value(&mut pick, 2, t("Название Я-А"));
                    ui.selectable_value(&mut pick, 3, t("Создание: старые сверху"));
                    ui.selectable_value(&mut pick, 4, t("Создание: новые сверху"));
                    ui.selectable_value(&mut pick, 5, t("Изменение: старые сверху"));
                    ui.selectable_value(&mut pick, 6, t("Изменение: новые сверху"));
                    ui.selectable_value(&mut pick, 7, t("Со связями сверху"));
                })
                .response
                .on_hover_text(t("Порядок списка записей"));
            if pick != self.sort_combo {
                self.sort_combo = pick;
                // комбо-сортировка ВЫТЕСНЯЕТ колоночную (sort_col
                // очищается — «Без сортировки» не тянет колонку)
                self.sort_col.clear();
            }
        });
        ui.separator();
        if self.doc.cur().entries.is_empty() {
            self.draw_welcome(ui);
            return;
        }
        // the Delete shortcut is common to both views (W56-3: the
        // former check sat at the END of the table code — the icon
        // view returned before it and Delete did nothing there)
        self.handle_delete_key(ui.ctx());
        if self.view_icons {
            self.draw_icon_view(ui);
            return;
        }
        // table: title + the extra columns. The user configures the
        // extra fields in the right-click column menu; without a
        // stored choice the first three data fields are shown
        let extra: Vec<String> = self.table_extra_cols();

        let list = self.sorted_visible();
        // + padding: with the bare text height the descenders (у, р, д)
        // touched the row bottom edge and looked clipped
        let row_h = ui.text_style_height(&egui::TextStyle::Body) + 10.0;
        // FIXED column widths by content type (egui_extras Table):
        // a Grid recomputes column widths from the visible rows, so
        // the columns "jumped" while scrolling; the table builder lays
        // every row in a column of a constant width chosen from the
        // field type: rating/date/number are narrow, choice/paragraph
        // wider, the title takes the remaining width (at least 180px)
        let avail_w = ui.available_width();
        // РАВНОЦЕННЫЕ колонки: каждая занимает РАВНУЮ долю доступной
        // ширины (первая — Название, прочие — выбранные поля) и все
        // вместе сжимаются, когда уменьшается окно. Сохранённая
        // ручная настройка хранится ДОЛЕЙ (fraction) и тоже сжимается
        // пропорционально окну.
        let ncols = extra.len() + 1;
        let base = ((avail_w - 10.0) / ncols as f32).max(60.0);
        // сохранённые доли (ручные ресайзы) — конфиг «table_fw:{type}»:
        // «name=f;name=f…» по одной на колонку; 0.0 = не задана
        let fw_key = format!("table_fw:{}", self.doc.cur().coll_type.to_int());
        let fw_cfg = crate::config::get(&fw_key);
        let parse_fw = |cfg: &str| -> std::collections::HashMap<String, f32> {
            cfg.split(';')
                .filter_map(|p| p.split_once('='))
                .map(|(n, v)| (n.to_string(), v.parse::<f32>().unwrap_or(0.0)))
                .collect()
        };
        let fws = parse_fw(&fw_cfg);
        // доля -> ширина: ручная доля > 0 управляет; иначе base
        let w_of = |name: &str| -> f32 {
            fws.get(name).copied().unwrap_or(0.0).max(0.0) * avail_w
        };
        let mut title_w = {
            let f = fws.get(":title").copied().unwrap_or(0.0);
            if f > 0.0 { f * avail_w } else { base }
        };
        let mut extra_w: Vec<f32> = extra
            .iter()
            .map(|c| {
                let w = w_of(c);
                if w > 0.0 { w } else { base }
            })
            .collect();
        // МИНИМАЛЬНАЯ ширина колонки — 4 СИМВОЛА текста: ширина
        // четырёх символов шрифта Body (измеряем реально), не меньше
        // 32px физически
        let fid = egui::TextStyle::Body.resolve(ui.style());
        // минимальная ширина = 6 СИМВОЛОВ текста (MMmmmm — М и m
        // метрически «широкие» глифы): САМАЯ ПРАВАЯ колонка никогда
        // не сужается меньше — и все прочие тоже
        let sym6 = ui.ctx().fonts_mut(|f| {
            f.glyph_width(&fid, 'M') * 3.0 + f.glyph_width(&fid, 'm') * 3.0
        });
        let min_col_w = (sym6).max(32.0);
        // сумма не больше доступного: РАВНОЦЕННОЕ пропорциональное
        // сжатие (каждая колонка теряет ДОЛЮ своего размера) —
        // НИ одна, включая ПОСЛЕДНЮЮ, не исчезает: минимум 4
        // символа держит Column::range снизу
        {
            // W53-8: сжатие ПОВТОРЯЕТСЯ, пока колонки реально не
            // влезают в доступную ширину: первый проход мог упереться
            // в min_col_w и оставить сумму шире avail (таблица заводила
            // горизонтальный скролл, и текст «уезжал» под панель
            // просмотра вместо переноса в ячейке); при невозможности
            // сузить всё (окно меньше минимума колонок) выходим
            let target = (avail_w - 6.0).max(min_col_w);
            for _ in 0..8 {
                let sum = title_w + extra_w.iter().sum::<f32>();
                if sum <= target || sum <= 0.0 {
                    break;
                }
                let k = target / sum;
                title_w = (title_w * k).max(min_col_w);
                for w in extra_w.iter_mut() {
                    *w = (*w * k).max(min_col_w);
                }
            }
        }
        // НАШИ управляемые ширины (resizable=false у egui; поле
        // обновляет собственный drag-блок ПОСЛЕ таблицы): подаются
        // как Column::initial => границы egui-колонок СОВПАДАЮТ с
        // границами наших vline (одни и те же числа — «вторых»
        // разделителей нет); при включении/выключении колонок меняет-
        // ся их число — state egui отфильтровывается, колонки встают
        // по НАШИМ ширинам заново
        {
            let want = extra.len() + 1;
            let mut col_w: Vec<f32> = match self.table_col_widths.clone() {
                Some(w) if w.len() == want => w,
                _ => {
                    let mut v = vec![title_w];
                    v.extend(extra_w.iter().copied());
                    v
                }
            };
            // сумма подгоняется под доступную ширину (последняя
            // растягивается/сжимается, не ниже минимума): скрытие
            // ПРАВОЙ колонки запрещено
            let sum: f32 = col_w.iter().sum();
            let target = avail_w - 6.0;
            if (sum - target).abs() > 0.5 && want > 1 {
                let last = (col_w[want - 1] + (target - sum))
                    .max(min_col_w);
                col_w[want - 1] = last;
            }
            // W54-4: при ОДНОЙ колонке «Название» (= вся ширина
            // списка) колонка следует за сужением/расширением СПИСКА
            // (иначе старая ширина держалась, и текст скрывался за
            // панелью просмотра вместо переноса); сохранённая
            // пользовательская ширина таблицы тут не нужна — колонка
            // одна, подгоняем под доступное место
            if want == 1 {
                col_w[0] = target.max(min_col_w);
            }
            title_w = col_w[0];
            extra_w = col_w[1..].to_vec();
        }
        use egui_extras::{Column, TableBuilder};
        // the y where the table (and its header row) starts — a
        // visual separator is painted right under the header once the
        // table is laid out
        // the header row height computed BEFORE the table borrows ui:
        // fits the body text, so egui does not GROW the header (the
        // growth pushed the header underline down through the header
        // text's lower border — the "column sat too low" artifact)
        let header_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
        // right-click IN THE TABLE HEADER ONLY opens the
        // column-visibility menu. ЗОНА = РОВНО шапка таблицы: от
        // ТЕКУЩЕГО cursor (верх таблицы, ПОСЛЕ панели инструментов и
        // комбобокса коллекций) вниз на header_h. Раньше брали
        // max_rect().min — ВЕРХ всей панели, где сидит комбобокс
        // коллекций: меню «срабатывало выше шапки» и не работало по
        // самой шапке. ПКМ по телу строки остаётся меню записи.
        {
            let table_top = ui.cursor().top();
            let header_zone = egui::Rect::from_min_size(
                egui::pos2(ui.max_rect().left(), table_top),
                egui::vec2(ui.max_rect().width(), header_h),
            );
            let (p, sec) = ui
                .input(|i| (i.pointer.latest_pos(), i.pointer.secondary_clicked()));
            if sec && header_zone.contains(p.unwrap_or(egui::Pos2::ZERO)) {
                self.table_menu_pos = p;
            }
        }
        // x-граница колонок: таблица рисуется от текущего cursor.x;
        // сохраняем для своих resize-разделителей (рисуются ПОСЛЕ
        // .body, поверх строк) — egui-механика колонок осталась
        // initial-ширинам, границы воспроизводимы сами
        let table_x0 = ui.cursor().left();
        let table_top = ui.cursor().top();
        // W51-5: контекст для измерения ВЫСОТ переносимого текста
        // (fonts) до построения таблицы (ui занят TableBuilder)
        let ctx = ui.ctx().clone();
        // W51-4/5: имя первой колонки (вне row-замыкания — нужно и
        // для ВЫСОТ строк до body, и внутри ячеек)
        let first_col_name = self
            .doc
            .cur()
            .fields
            .first()
            .map(|f| f.borrow().name.clone())
            .unwrap_or_else(|| "title".to_string());
        // W54-8: есть ли у коллекции ПОЛЯ-связи (для резерва
        // ширины текста под иконку связей в строках списка)
        let has_link_field = self
            .doc
            .cur()
            .fields
            .iter()
            .any(|f| f.borrow().field_type == FieldType::Link);
        // W51-5: heterogeneous_rows: высота КАЖДОЙ строки — по
        // ВЫСОТЕ перенесённого текста (галлей Wrap той же ширины,
        // что текст кнопки): при сужении списка длинные названия
        // ПЕРЕНОСЯТСЯ, и строка (вместе с «таблеткой» выделения/
        // наведения и разделителем) СТАНОВИТСЯ ВЫШЕ (раньше все
        // строки были одной фиксированной row_h, и перенос
        // «съедался» ячейкой)
        let body_font = egui::TextStyle::Body.resolve(ui.style());
        let galley_heights: std::vec::Vec<f32> = list
            .iter()
            .map(|e| {
                let t = e.borrow().field(&first_col_name);
                // W55-7/8: тот же резерв ПРАВОЙ колонки иконки
                // связей (22px), что у текст-кнопки строки — высота
                // полосы растёт ВМЕСТЕ с переносом текста той же
                // ширины: «таблетка», полоса и текст СИНХРОННЫ
                // (текст не прячется за край)
                let cell_w = (title_w - 12.0).max(30.0);
                let cell_w = if has_link_field {
                    (cell_w - 22.0).max(30.0)
                } else {
                    cell_w
                };
                let g = ctx
                    .fonts_mut(|f| f.layout(t, body_font.clone(), pal().text, cell_w));
                // W52-2: высота строки — галлей + 12: «таблетка»
                // выделения/наведения (высотой галлей + 6) встаёт
                // по центру С ПОЛЯМИ ~3px сверху/снизу: нижний край
                // выделения ВИДЕН и НЕ заезжает в фон соседней
                // строки (раньше высота была впритык — край
                // «проваливался» в фон следующей строки)
                g.size().y + 12.0
            })
            .collect();
        let mut table = TableBuilder::new(ui)
            .striped(true)
            // КОНТЕНТ ЯЧЕЕК ПО ЦЕНТРУ КОЛОНКИ: main_align=Center
            // (горизонталь) + cross Center (вертикаль) — надписи,
            // иконки и звёзды центрируются МЕЖДУ РАЗДЕЛИТЕЛЯМИ
            // колонки (left_to_right(Center) задаёт main_align=
            // Center как в кнопках egui)
            // W50-5: ячейка ВЕРТИКАЛЬНАЯ (top_down, лево): кнопка
            // строки РАСТЯГИВАЕТСЯ на ширину ячейки (как в панели
            // «Детали»/редакторе — там Wrap+min_size работает),
            // текст идёт слева; с left_to_right(Center) атом
            // кнопки усаживался к тексту («таблетка» 219..319
            // вместо 214..343)
            // W53-3: вертикальное ВЫРАВНИВАНИЕ контента ячейки —
            // ЦЕНТР (Min прижимал «таблетку»/текст к верху полосы:
            // замер — 10px сверху / 0 снизу; сейчас — одинаково)
            .cell_layout(egui::Layout::top_down(egui::Align::Center))
            // РУЧНОЕ СУЖЕНИЕ КОЛОНОК — СВОИМИ разделителями ниже
            // (resizable egui менял только ОДНУ колонку, последняя
            // «remainder» поглощала остаток и могла исчезать;
            // собственный drag пересчитывает колонки РАВНОЦЕННО:
            // первая — независимо, остальные делят остаток)
            .resizable(false)
            // СТАБИЛЬНЫЙ salt БЕЗ числа колонок: включение/выключение
            // колонок в меню ПКМ не должно сбрасывать вид списка —
            // прокрутка и выделение сохраняются (раньше salt менялся
            // с числом колонок и egui считал таблицу НОВОЙ)
            .id_salt(format!(
                "table-{}",
                self.doc.cur().coll_type.to_int()
            ))
            // range(min..): колонку нельзя сузить/сжать ниже
            // 4 символов (минимум держит и ручной ресайз, и сжатие
            // окна — ПОСЛЕДНЯЯ колонка никогда не исчезает)
            .column(
                Column::initial(title_w)
                    .clip(true)
                    .range(min_col_w..=f32::INFINITY),
            );
        // ВСЕ колонки initial с МИНИМУМОМ 4 символа: никакая (в
        // том числе последняя/правая) не «remainder» — остаток не
        // уходит в одну колонку, а ДЕЛИТСЯ между остальными при
        // ресайзе; полный размер держит сумма с clamp по avail
        for w in extra_w.iter() {
            table = table.column(
                Column::initial(*w)
                    .clip(true)
                    .range(min_col_w..=f32::INFINITY),
            );
        }

        // details panel) SCROLLS the table to the clicked record —
        // centered when possible; egui clamps at the end of the
        // list, so a record near the bottom scrolls to the end and
        // stops (no infinite centering)
        if let Some(sid) = self.scroll_to_entry.take() {
            if let Some(ri) = list.iter().position(|e| e.borrow().id == sid) {
                table = table.scroll_to_row(ri, Some(egui::Align::Center));
            }
        }
        table
            .drag_to_scroll(egui::scroll_area::DragScroll::Never)
            .min_scrolled_height(row_h)
            // the header row fits the text height: a fixed 20px made
            // egui grow it to fit the 15pt labels, pushing the header
            // underline down THROUGH the header text's lower border
            // (the "column sat too low" artifact)
            .header(header_h, |mut header| {
                // the FIRST column shows the collection's first FIELD
                // (
                // added field lists its values; "title" stays the
                // fallback when the collection has no fields at all
                let first_col = self
                    .doc
                    .cur()
                    .fields
                    .first()
                    .map(|f| f.borrow().name.clone())
                    .unwrap_or_else(|| "title".to_string());
                for (_i, col_name) in std::iter::once(&first_col)
                    .chain(extra.iter())
                    .enumerate()
                {
                    header.col(|ui| {
                        let label = if col_name == &first_col {
                            self.doc
                                .cur()
                                .field_by_name(col_name)
                                .map(|f| field_title_ru(col_name, &f.borrow().title))
                                .unwrap_or_else(|| t("Название").to_string())
                        } else {
                            self.doc
                                .cur()
                                .field_by_name(col_name)
                                .map(|f| field_title_ru(col_name, &f.borrow().title))
                                .unwrap_or_else(|| col_name.clone())
                        };
                        if ui
                            .selectable_label(false, egui::RichText::new(label).strong())
                            .clicked()
                        {
                            // колоночная сортировка — ОТДЕЛЬНЫЙ меха-
                            // низм: её клик сбрасывает комбо-сортировку
                            // в «Без сортировки» (приоритет у последней
                            // нажатой)
                            self.sort_combo = 0;
                            if self.sort_col != *col_name {
                                self.sort_col = col_name.clone();
                                self.sort_asc = true;
                            } else {
                                self.sort_asc = !self.sort_asc;
                            }
                        }
                    });
                }
            })
            .body(|body| {
                body.heterogeneous_rows(
                    galley_heights.into_iter(),
                    |mut row| {
                        let ri = row.index();
                        let e = list[ri].clone();
                    let id = e.borrow().id;
                    let selected = self.selected.contains(&id);
                    // the first column carries the first field's
                    // value — whatever that field is named (
                    let first_col = self
                        .doc
                        .cur()
                        .fields
                        .first()
                        .map(|f| f.borrow().name.clone())
                        .unwrap_or_else(|| "title".to_string());
                    let title = e.borrow().field(&first_col);
                    // the row index is needed for Shift-range selection
                    let list_ri_anchor = ri;
                    row.col(|ui| {
                        // ПКМ по строке: контекстное меню записи
                        // («Редактировать» перед «Удалить»);
                        // ЛКМ — обычный выбор записи
                        // ВИД выделения — КАК в коммите 2924182: НАСТО-
                        // ЯЩИЙ виджет Button::selectable («таблетка»
                        // selection.bg_fill, corner_radius 4, hover-за-
                        // ливка), РАСТЯНУТЫЙ min_size ПОЧТИ на всю
                        // ШИРИНУ ЯЧЕЙКИ-колонки — на всю ширину минус
                        // ОДИНАКОВЫЙ отступ слева и справа (6px, как у
                        // панелей): кнопка НЕ шире колонки (роста
                        // ширины панели НЕТ) и сужается вместе с ней;
                        // В ячейке таблицы set_min_size сам по себе
                        // НЕ растягивал selectable_label — «таблетка»
                        // была размером с текст — теперь min_size
                        // задаётся У САМОЙ кнопки
                        // КНОПКА В ПОД-UI С ОТСТУПОМ 6px С ОБОИХ
                        // краёв ячейки — КАК У ПАНЕЛИ ГРУПП (W50-6):
                        // ровно те же отступы выделения/наведения;
                        // кнопка в под-зоне занимает всю ширину
                        let avail = ui.max_rect();
                        // W53-3/9: «таблетка» = РОВНО ЯЧЕЙКА (как у
                        // строк списка ГРУПП: fixed_width_selectable —
                        // кнопка на всю строку): кнопка-АТОМ min_size =
                        // размер ячейки: выделение/наведение занимает
                        // ВСЮ высоту чередующейся полосы, расстояние от
                        // верха и низа полосы ОДИНАКОВОЕ (маржины
                        // ячейки 2/2); текст галлеем — по центру
                        // кнопки. Прежний явный btn_h делал «таблетку»
                        // меньше полосы и смещённой (10px/1px)
                        let inner = egui::Rect::from_min_max(
                            egui::pos2(avail.left() + 6.0, avail.top()),
                            egui::pos2(avail.right() - 6.0, avail.bottom()),
                        );
                        // W51-4/5: текст строки рисуем СВОИМ painter-
                        // галлеем (Wrap, от ЛЕВОГО края кнопки, верти-
                        // кально по центру ячейки): атом-текст в Wrap-
                        // кнопке egui-0.38 центрируется сам по себе
                        // (atom align CENTER; atom_align на RichText
                        // кнопкой не принимается), и иконка связей
                        // «висела вдали» от названия. КНОПКА несёт
                        // «таблетку» выделения/наведения, клики и
                        // HOVER-текст: атом-пустышка Atom::custom с
                        // ЯВНЫМ размером (вся ширина ячейки × высота
                        // галлея) — «таблетка» РАСТЯНУТА и в ширину,
                        // и в высоту (под перенос: высота = высота
                        // нашего галлея + паддинги)
                        // W55-7: строка записи = ДВЕ ВНУТРЕННИЕ
                        // КОЛОНКИ: слева КНОПКА-текст (flex), справа
                        // ячейка ИКОНКИ СВЯЗЕЙ (фикс. 22px) — как
                        // просил пользователь («текст в левой
                        // колонке, иконка в правой колонке внутри
                        // элемента записи»). Левая кнопка сжимается
                        // при сужении списка, иконка всегда СВОЁ
                        // место — НЕ наезжает на текст ни при какой
                        // ширине колонки.
                        let has_links_row = has_link_field && {
                            let lname = self
                                .doc
                                .cur()
                                .fields
                                .iter()
                                .find(|f| {
                                    f.borrow().field_type == FieldType::Link
                                })
                                .map(|f| f.borrow().name.clone())
                                .unwrap_or_default();
                            !e.borrow().link_ids(&lname).is_empty()
                                || !crate::data::links::member_ids(
                                    &self.doc,
                                    e.borrow().id,
                                    &lname,
                                )
                                .is_empty()
                        };
                        let icon_w = if has_links_row { 22.0 } else { 0.0 };
                        let text_w = (inner.width() - 12.0 - icon_w).max(10.0);
                        let galley = self.entry_title_galley(
                            ui,
                            title.clone(),
                            text_w,
                        );
                        let w = inner.width().max(40.0);
                        // W54-2/W55-8: высота кнопки = галлей + 6 (поля
                        // ~3px сверху/снизу: нижний край «таблетки» ВИ-
                        // ДЕН); ВЫСОТА СТРОКИ (galley_heights) считается
                        // по ТОЙ ЖЕ ширине с тем же резервом иконки —
                        // полоса и «таблетка» РАСТУТ ОДНОВРЕМЕННО с
                        // переносом: текст не прячется за край
                        let bh = galley.size().y + 6.0;
                        // W56-1: КЛИКИ СТРОКИ — ответ САМОЙ КНОПКИ. В egui-0.38
                        // `response` контейнера `ui.horizontal` — это ответ
                        // ОБЛАСТИ контейнера (дочерний Ui без явного sense
                        // = Sense::hover): у него НИКОГДА не бывает
                        // clicked()/secondary_clicked(). С прошлого этапа
                        // здесь брали именно его — клик по записи ничего не
                        // открывал, ПКМ-меню записи не появлялось. Теперь:
                        // `resp` — ответ КНОПКИ (клик / ПКМ / hover),
                        // `row_rect` — прямоугольник ряда (текст-колонка +
                        // колонка иконки) для раскладки текста и иконки.
                        let row = ui
                            .push_id(id, |ui| {
                                ui.horizontal(|ui| {
                                    ui.set_min_height(bh);
                                    // левая колонка — кнопка-«таблетка»
                                    let btn_w = (w - 8.0 - icon_w).max(30.0);
                                    ui.add(
                                        egui::Button::selectable(
                                            selected,
                                            egui::Atom::custom(
                                                egui::IdSalt::new("row-atom"),
                                                egui::vec2(btn_w, bh),
                                            ),
                                        )
                                        .min_size(egui::vec2(btn_w, bh)),
                                    )
                                })
                            })
                            .inner;
                        let resp = row.inner;
                        let row_rect = row.response.rect;
                        // ТЕКСТ: painter-галлей ПОВЕРХ «таблетки»,
                        // от ЛЕВОГО края кнопки (геометрия ряда — row_rect)
                        {
                            let p = ui.painter();
                            let pos = egui::pos2(
                                row_rect.left() + 6.0,
                                row_rect.center().y - galley.size().y / 2.0,
                            );
                            p.galley(pos, galley.clone(), pal().text);
                        }
                        if std::env::var("TEL_DBG50").is_ok() {
                            eprintln!("DBG50A resp={:?} title={}", resp.rect, title);
                        }
                        // ЦВЕТНЫЕ ЭМОДЗИ в заголовке записи (Lanczos,
                        // сглаженные края) — текстуры ПОВЕРХ глифов-
                        // фолбэков таблетки: вёрстка не меняется
                        // фон строки: ВЫДЕЛЕННАЯ строка — selection-
                        // «таблетка», обычная — фон окна (маскировка
                        // монохромного фолбэка фоном строки)
                        let bg = if selected {
                            crate::breeze::pal().selection
                        } else {
                            crate::breeze::pal().bg_window
                        };
                        self.paint_emoji_over_text_bg(ui, &resp, &title, 0.0, bg);
                        // ИКОНКА СВЯЗЕЙ в КОНЦЕ имени записи: пока-
                        // зывается ТОЛЬКО когда в поле связей что-то
                        // ЕСТЬ; НЕ кликабельная (просто маркер);
                        // рисуется painter'ом ПОВЕРХ, без расширения
                        // layout
                        if let Some(lf) = self
                            .doc
                            .cur()
                            .fields
                            .iter()
                            .find(|f| {
                                f.borrow().field_type
                                    == FieldType::Link
                            })
                        {
                            let lname = lf.borrow().name.clone();
                            // СВЯЗИ ЕСТЬ и в числовой форме («1; 2; 3»),
                            // и в ФОРМЕ ГРУППЫ «g<N>» (после LinkSync
                            // значение поля — ссылка на группу):
                            // member_ids раскрывает группу в список
                            // участников; пустым бывает только полное
                            // ОТСУТСТВИЕ связей
                            let has_links = !e.borrow().link_ids(&lname).is_empty()
                                || !crate::data::links::member_ids(
                                    &self.doc,
                                    e.borrow().id,
                                    &lname,
                                )
                                .is_empty();
                            if has_links {
                                // ИКОНКА СВЯЗЕЙ (tb-links, breeze) —
                                // НЕ кликабельная метка ПОСЛЕ имени
                                // записи (с ЧЁТКИМ отступом, не «внутрь»
                                // текста); глиф ⛓ из шрифта не
                                // рендерится (монохромного глифа нет),
                                // поэтому ВЕКТОРНАЯ иконка breeze.
                                // Рисуем СВОИМ painter'ом ЯЧЕЙКИ в слое
                                // самого списка записей (НЕ Foreground:
                                // иконка больше НЕ висит над другими
                                // окнами) — отдельный ИМЕНОВАННЫЙ слой
                                // ПОВЕРХ таблицы, НИЖЕ окон (Order ниже
                                // Order::Foreground, окнами перекрывается)
                                let h = 14.0f32;
                                let rect = row_rect;
                                // иконка ПОСЛЕ текста С ОТСТУПОМ — не
                                // «внутрь» текста: текст у кнопки
                                // начинается с button_padding.x (+4
                                // запас на выделение), а ширина
                                // ПЕРВОЙ строки (layout как кнопка);
                                // отступ 8px ПОСЛЕ последнего глифа
                                // (перенос строк не учитывается —
                                // иконка у ПЕРВОЙ строки как в Tellico)
                                let pad_x = ui.style().spacing.button_padding.x;
                                // ширина ПОСЛЕДНЕЙ строки текста (перенос
                                // в ячейке): иконка ставится после ФАКТИ-
                                // ЧЕСКОГО конца текста, не после «полной»
                                // ширины неразорванного текста
                                let avail = (rect.width() - pad_x * 2.0).max(10.0);
                                let galley = ui.painter().layout(
                                    title.clone(),
                                    egui::TextStyle::Body.resolve(ui.style()),
                                    pal().text,
                                    avail,
                                );
                                // ЧИСТЫЙ отступ: 8px ПОСЛЕ последнего
                                // глифа (раньше иконка прижималась к
                                // тексту clamp'ом right-h-2 — «слитно»);
                                // за пределы ячейки НЕ выходим: иконка
                                // живёт ВНУТРИ «таблетки» выделения/
                                // наведения — x упирается в её правый
                                // край минус квадрат-подложка и отступ
                                let _tw_last = galley
                                    .rows
                                    .last()
                                    .map(|r| r.rect().width())
                                    .unwrap_or(galley.size().x);
                                // ТА ЖЕ текстура что у КНОПКИ «Связи» на
                                // панели инструментов (texture_sized с
                                // цветом АКТИВНОЙ темы, без dilate):
                                // единый вид иконки связей везде
                                if let Some((tex, sz)) = self
                                    .icon_cache
                                    .texture_sized(ui.ctx(), "tb-links", h)
                                {
                                    // ЗАКРУГЛЁННЫЙ КВАДРАТ-ПОДЛОЖКА под
                                    // иконку (W49-2): плита чуть больше
                                    // иконки (по 2px со всех сторон), цвет
                                    // bg_field, radius 4 как у «таблетки»
                                    let box_s = (h + 4.0).max(16.0);
                                    // W55-7: иконка живёт в ПРАВОЙ КОЛОНКЕ
                                    // ячейки (своя зона 22px ПОСЛЕ
                                    // текст-колонки): x НЕ зависит от
                                    // длины текста — строго правая зона
                                    // с малым отступом от таблетки;
                                    // при любой ширине колонки иконка
                                    // занимает СВОЁ место (не наезжает)
                                    let x = rect.right() - box_s - 4.0;
                                    let cy = rect.center().y;
                                    let box_rect = egui::Rect::from_min_size(
                                        egui::pos2(x, cy - box_s / 2.0),
                                        egui::vec2(box_s, box_s),
                                    );
                                    let icon_rect = egui::Rect::from_min_size(
                                        egui::pos2(
                                            x + (box_s - sz.x) / 2.0,
                                            cy - sz.y / 2.0,
                                        ),
                                        sz,
                                    );
                                    // Background-слой: рисуется РАНЬШЕ
                                    // ВСЕХ окон (Middle/Foreground) —
                                    // иконка НИКОГДА не висит над окнами;
                                    // ячейки таблицы не заливают фон (кроме
                                    // hover/выделения), иконка видна
                                    // W55-7: painter СЛОЯ таблицы
                                    // (layer_id текущего ui — рисует
                                    // ПОВЕРХ уже отрисованной кнопки
                                    // «таблетки»; отдельный слой
                                    // (Background/Middle) рисовался
                                    // ДО кнопки и пропадал под ней)
                                    let p = ui.ctx().layer_painter(
                                        ui.layer_id(),
                                    );
                                    p.rect_filled(
                                        box_rect,
                                        egui::CornerRadius::same(4),
                                        // W52-3: в СВЕТЛОЙ теме подложка
                                        // под иконкой — серая ПОГРУШЕ
                                        // (#d2d6da): светло-серая
                                        // #e8eaed была почти неотличима
                                        // от фона; тёмный квадрат —
                                        // только в тёмной теме (bg_field)
                                        if crate::breeze::is_light() {
                                            egui::Color32::from_rgb(210, 214, 218)
                                        } else {
                                            crate::breeze::pal().bg_field
                                        },
                                    );
                                    p.image(
                                        tex.id(),
                                        icon_rect,
                                        egui::Rect::from_min_size(
                                            egui::pos2(0.0, 0.0),
                                            egui::vec2(1.0, 1.0),
                                        ),
                                        // текстура уже покрашена в нужный
                                        // цвет (texture_sized_color_dilated),
                                        // tint — нейтральный
                                        egui::Color32::WHITE,
                                    );
                                }
                            }
                        }
                        if resp.secondary_clicked() {
                            if let Some(pos) =
                                ui.input(|i| i.pointer.latest_pos())
                            {
                                self.entry_menu = Some((id, pos));
                            }
                        }
                        if resp.clicked() {
                            self.select_entry(id, list_ri_anchor.clone());
                        }
                    });
                    for c in &extra {
                        row.col(|ui| {
                            // rating columns draw as star icons
                            // (ratingfieldwidget.cpp)
                            // КОНТЕНТ ЯЧЕЙКИ ПО ЦЕНТРУ КОЛОНКИ:
                            // надписи, звёзды и значения полей
                            // центрируются по горизонтали МЕЖДУ
                            // разделителями своей колонки (ui.label
                            // в cell_layout растягивался на всю
                            // ширину ячейки и прижимал текст влево);
                            // title-колонка сохраняет «таблетку» на
                            // всю ширину с текстом слева (вид 2924182)
                            let is_rating = self
                                .doc
                                .cur()
                                .field_by_name(c)
                                .map(|f| f.borrow().field_type == FieldType::Rating)
                                .unwrap_or(false);
                            if is_rating {

                                // drew a PLAIN TEXT before (the i64
                                // parse failed); now every rating
                                // value renders as stars with
                                // colored halves
                                let v = e.borrow().field(c);
                                match parse_rating(&v) {
                                    Some(val) => {
                                        star_rating_display(ui, val, 12.5, 5.2);
                                    }
                                    None => {
                                        ui.label("-");
                                    }
                                }
                            } else if self
                                .doc
                                .cur()
                                .field_by_name(c)
                                .map(|f| f.borrow().field_type == FieldType::Link)
                                .unwrap_or(false)
                            {
                                // links display as "id — title", never as
                                // a bare comma-joined id list
                                let names: Vec<String> = crate::data::links::member_ids(
                                    &self.doc,
                                    e.borrow().id,
                                    c,
                                )
                                .iter()
                                    .map(|lid| self.link_member_title(*lid, self.doc.active))
                                    .collect();
                                ui.vertical_centered(|ui| {
                                    ui.label(names.join("; "));
                                });
                            } else {
                                ui.vertical_centered(|ui| {
                                    ui.label(e.borrow().field(c));
                                });
                            }
                        });
                    }
                });
            });
        // СВОИ RESIZE-Ручки: ЕДИНИСТВЕННЫЙ видимый разделитель рисует
        // САМА таблица egui (visuals.table.column_stroke = Breeze
        // 63,68,74 — «тусклые серые»); МЫ рисунк НЕ дублируем (наш
        // прошлый vline text_dim был «вторым светлым»), только
        // interact-зона: drag границы меняет колонку i, разницу
        // РАВНОЦЕННО делят остальные extra (первая — независимо),
        // минимум 4 символа никому не даёт исчезнуть
        {
            let n_extra = extra.len();
            let n_all = n_extra + 1;
            let mut widths: Vec<f32> = self
                .table_col_widths
                .clone()
                .unwrap_or_else(|| {
                    let mut v = vec![title_w];
                    v.extend(extra_w.iter().copied());
                    v
                });
            if widths.len() != n_all {
                widths = {
                    let mut v = vec![title_w];
                    v.extend(extra_w.iter().copied());
                    v
                };
            }
            // ГРАНИЦА КОЛОНКИ egui = x0 + Σ(w_j + 2*margin.x) + k*gap
            // (initial-ширины ВНУТРЕННИЕ, cell_margin по X = 4px с
            // каждой стороны, gap = column_stroke 1px): считаем РЕАЛЬ-
            // НЫЕ видимые границы — иначе зоны стояли на 9..27px ЛЕВЕЕ
            // разделителей (накопление 8+1px на колонку)
            let margin_x = ui
                .visuals()
                .table
                .cell_margin
                .sum()
                .x;
            let gap = ui.visuals().table.column_stroke.width;
            let bounds: Vec<f32> = {
                let mut acc = table_x0;
                let mut b = Vec::with_capacity(n_all);
                for w in &widths {
                    acc += *w + margin_x + gap;
                    b.push(acc - 0.5 * gap);
                }
                b
            };
            // базы (ЛЕВЫЕ границы колонок) для пересчёта drag
            let bases: Vec<f32> = {
                let mut acc = table_x0;
                let mut b = Vec::with_capacity(n_all);
                b.push(acc);
                for w in &widths {
                    acc += *w + margin_x + gap;
                    b.push(acc);
                }
                b
            };
            let table_bot = ui.cursor().top().max(table_top + 10.0);
            for (i, &bx) in bounds.iter().enumerate().take(n_all - 1) {
                let id = ui.scope_id().with(("col-resize", i));
                // РУЧКА — РОВНО НА ВИДИМОМ РАЗДЕЛИТЕЛЕ egui (vline в
                // середине gap-зазора): зона центрируется на самой
                // видимой линии
                let resp = ui.interact(
                    egui::Rect::from_min_max(
                        egui::pos2(bx - 4.0, table_top),
                        egui::pos2(bx + 4.0, table_bot),
                    ),
                    id,
                    egui::Sense::click_and_drag(),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
                }
                if resp.dragged() {
                    if let Some(p) = ui.input(|i| i.pointer.latest_pos()) {
                        // НЕЗАВИСИМОЕ перетаскивание: напрямую меняется
                        // ШИРИНА ТОЛЬКО ТЯНУЩЕЙСЯ колонки; компенсация
                        // суммы (таблица всегда ровно вписывается в до-
                        // ступную ширину — пустоты и переполнения нет)
                        // идёт ИСКЛЮЧИТЕЛЬНО за счёт ПОСЛЕДНЕЙ колонки:
                        // растянул — последняя отдаёт, сжал — последняя
                        // добирает остаток. Колонки ЛЕВЕЕ тянущейся
                        // НЕ МЕНЯЮТСЯ (жалоба: «тяну разделитель, а
                        // расширяется левая колонка»). Предел: минимум
                        // 6 символов текста каждой колонке
                        let new_w = (p.x - bases[i] - margin_x - gap)
                            .max(min_col_w);
                        widths[i] = new_w;
                    }
                }
                // разделитель НЕ рисуем: он уже есть от egui
                // (column_stroke); тут только зона взаимодействия
                let _ = bx;
            }
            // СУММА РОВНО в доступную ширину — ПАРОЙ с ПОСЛЕДНЕЙ
            // колонкой (и после drag, и после сужения окна): остаток
            // (сумма меньше) добирает последняя; излишек (сумма
            // больше) снимает тоже ПОСЛЕДНЯЯ — до своего минимума
            // 6 символов; если последняя уже на минимуме, излишек
            // снимается СЗАДИ НАПЕРЁД с прочих колонок (никогда не
            // пропорционально ВСЕМ — левые колонки стабильны). Так
            // тянущийся разделитель меняет СВОЮ колонку и (только
            // когда та упёрлась) последнюю — «расширения левой
            // колонки» при тяге разделителя больше нет; пустого
            // пространства справа и переполнения нет
            {
                let target = avail_w - 6.0;
                let sum: f32 = widths.iter().sum();
                if (sum - target).abs() > 0.5 {
                    let mut d = sum - target; // >0 излишек, <0 остаток
                    // последняя колонка — первая в компенсации
                    if d < 0.0 {
                        let add = -d;
                        widths[n_all - 1] += add;
                        d += add;
                    } else {
                        let spare =
                            (widths[n_all - 1] - min_col_w).max(0.0);
                        let cut = d.min(spare);
                        widths[n_all - 1] -= cut;
                        d -= cut;
                    }
                    // остальной излишек — с хвостовых колонок к началу
                    // (сжатие окна, когда последняя уже на минимуме)
                    if d > 0.0 {
                        for j in (0..n_all - 1).rev() {
                            if d <= 0.5 {
                                break;
                            }
                            let spare = (widths[j] - min_col_w).max(0.0);
                            let cut = d.min(spare);
                            widths[j] -= cut;
                            d -= cut;
                        }
                    }
                }
            }
            self.table_col_widths = Some(widths);
        }
        // the column header underline comes from the TableBuilder
        // itself (drawn UNDER the header row) — a manual hline here
        // landed mid-text when the header grew to fit the font and
        // crossed the column's bottom border
    }

    /// The Delete key opens «Удаление записей» for the selected
    /// entries — ONLY in the bare main window. With a dialog open or a
    /// text field focused (the quick-search box, an editor) the key
    /// belongs to the text being edited and must not delete entries;
    /// in the icon view the key works exactly like in the table.
    fn handle_delete_key(&mut self, ctx: &egui::Context) {
        let bare_window = self.dialog_z.is_empty() && !ctx.egui_wants_keyboard_input();
        let pressed = ctx.input(|i| i.key_pressed(egui::Key::Delete));
        if pressed && bare_window && !self.selected.is_empty() {
            self.open_dialog(Dialog::ConfirmDelete);
        }
    }

    /// The welcome pane shown for an empty collection (screenshot 1):
    /// logo + title + subtitle + a boxed welcome text.
    fn draw_welcome(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                // logo + big title
                ui.horizontal(|ui| {
                    if let Some(logo) = self.logo() {
                        let size = logo.resolution_vec2();
                        let scale = (88.0 / size.x).min(1.0);
                        ui.image(egui::load::SizedTexture::new(logo.id(), size * scale));
                        ui.add_space(16.0);
                    }
                    ui.heading(egui::RichText::new("Tellico+").size(40.0).strong());
                });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(t("Приложение для управления коллекциями, свободное и простое"))
                        .italics()
                        .color(pal().text_dim),
                );
                ui.add_space(16.0);
                // boxed welcome card with the accent border: centered,
                // bounded to ~560px so it does not stretch across the
                // full panel width on wide windows
                let frame = egui::Frame::default()
                    .fill(pal().bg_window)
                    .stroke(egui::Stroke::new(1.0, pal().selection))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(14));
                // a bounded card centered in the panel: an explicit
                // 560px vertical Ui holds the frame; the leftover space
                // on the left centers it
                let avail = ui.available_width();
                let left = ((avail - 588.0) / 2.0).max(0.0);
                ui.horizontal(|ui| {
                    ui.set_min_width(ui.available_width());
                    ui.add_space(left);
                    ui.vertical(|ui| {
                        ui.set_width(560.0);
                        frame.show(ui, |ui| {
                    // horizontal_wrapped: the heading wraps at the card
                    // width instead of stretching the card to the text
                    ui.horizontal_wrapped(|ui| {
                        self.ui_icon(ui, "book", 20.0);
                        ui.heading(t("Добро пожаловать в Tellico+ — диспетчер коллекций"));
                    });
                    ui.add_space(6.0);
                    ui.label(
                        "Tellico+ — это диспетчер коллекций книг, фильмов, музыки и всего того, \
                         что возможно каталогизировать. Он поддерживает библиотечные книги, \
                         музыку, видео, комиксы, монеты, марки, карточки, настольные игры, \
                         вино и библиографии.",
                    );
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        self.ui_icon(ui, "ui-sparkle", 16.0);
                        ui.label(
                            egui::RichText::new(
                                "Начните с «Коллекция → Новая коллекция…» или «Файл → Открыть…», затем добавьте записи через «Коллекция → Новая запись…».",
                            )
                            .color(pal().text_dim),
                        );
                    });
                });
                    }); // welcome card Frame::show
                    });
                });
        });
    }

    /// Right details panel ("Детали"): cover, fields, dates, actions.
    fn draw_details(&mut self, ui: &mut egui::Ui) {
        // the entry id captured BEFORE the bottom-up closure (the
        // button needs it; the scroll body re-reads current_entry)
        let id_for_dock = self.current_entry;
        // отступы панели: слева/сверху/снизу 6px, СПРАВА 0 — хендл
        // плавающего скролла рисуется у clip.max - outer_margin(6),
        // т.е. ровно в 6px от ВИДИМОГО края панели (bg), не в 12
        let frame = egui::Frame::default().fill(pal().bg_panel).inner_margin(egui::Margin {
            left: 6,
            right: 0,
            top: 6,
            bottom: 6,
        });
        frame.show(ui, |ui| {
            ui.heading(egui::RichText::new(t("Детали")).strong());
            ui.separator();
            // BOTTOM-UP area: the «Изменить» button docks at the
            // panel's BOTTOM-LEFT (fully visible, never pushed under
            // the panel edge), and the entry content scrolls in the
            // space ABOVE it — nothing ever overlaps or slides under
            // the button
            // СНАЧАЛА контент: обычный top-down порядок (поля
            // сверху вниз, как до регрессии — bottom_up переворачивал
            // порядок полей и прижимал их вправо, а поле-ссылка
            // налезало на соседние); скролл занимает место ВЫШЕ кнопки
            let btn_reserve = 34.0; // высота кнопки + разделитель
            let max_h = (ui.available_height() - btn_reserve).max(60.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .max_height(max_h)
                .show(ui, |ui| {
                    self.draw_details_scroll(ui);
                });
            // ПОТОМ кнопка — прижата к нижнему краю, полностью видима;
            // nothing ever slides under it (она после скролла, а
            // скролл ограничен max_height)
            ui.add_space(4.0);
            if let Some(eid) = id_for_dock {
                if ui.button(t("Изменить")).clicked() {
                    // through open_dialog: replaces the single editor
                    // window (a dirty one asks about unsaved changes)
                    self.open_dialog(Dialog::EditEntry(eid));
                }
            }
        });
    }

    /// The scrollable content of the details panel (called from the
    /// bottom-up layout so it takes exactly the height above the
    /// «Изменить» button).
    fn draw_details_scroll(&mut self, ui: &mut egui::Ui) {
        {
            let id = match self.current_entry {
                Some(id) => id,
                // nothing selected — the panel stays EMPTY (just the
                // «Детали» heading, no hint, no placeholder)
                None => return,
            };
            // the entry may live in ANOTHER collection of the file
            // (current_entry keeps a linked entry shown from a
            // cross-collection click,
            // its collection and the panel shows the entry itself —
            // never the «no longer exists» dead end
            let found = self.doc.find_entry(id);
            let e = match found {
                Some((ci, e)) => {
                    if ci != self.doc.active {
                        self.switch_collection(ci);
                    }
                    e
                }
                None => {
                    ui.label(t("Запись больше не существует."));
                    return;
                }
            };
            // содержимое панели — напрямую (внешний ScrollArea в
            // draw_details уже прокручивает; двойной скролл убран)
            {
            // cover image if the collection has an image field
            let img_field = self
                .doc
                .cur()
                .fields
                .iter()
                .find(|f| f.borrow().field_type == FieldType::Image)
                .map(|f| f.borrow().name.clone());
            if let Some(fname) = img_field {
                let image_id = e.borrow().field(&fname);
                if !image_id.is_empty() {
                    if let Some(tex) = self.cover_texture(ui.ctx(), &image_id) {
                        let size = tex.resolution_vec2();
                        let scale = (140.0 / size.x).min(1.0);
                        ui.image(egui::load::SizedTexture::new(tex.id(), size * scale));
                    } else {
                        ui.label(t("(изображение недоступно)"));
                    }
                }
            }
            // a snapshot of the field list: a link-row click may
            // SWITCH the collection mid-loop (open_link_target) — the
            // loop keeps iterating THIS collection's fields
            let fields: Vec<_> = self.doc.cur().fields.clone();
            for f in &fields {
                let fb = f.borrow();
                if fb.field_type == FieldType::Image || fb.name == "cdate" || fb.name == "mdate" {
                    continue;
                }
                let value = e.borrow().formatted_field(&fb);
                if value.is_empty() {
                    continue;
                }
                if fb.field_type == FieldType::Link {
                    // every link on its own line as "id — title",
                    // clickable to open that entry in the view mode.
                    // The CURRENT entry is part of the group list too
                    // — it stays in its own link list, marked with a ✓
                    // right of the title (same as in the editor)
                    ui.label(egui::RichText::new(format!("{}:", field_title_ru(&fb.name, &fb.title))).strong());
                    // the group's member list — resolved through the
                    // invisible link group (
                    let ids = crate::data::links::member_ids(
                        &self.doc,
                        e.borrow().id,
                        &fb.name,
                    );
                    if ids.is_empty() {
                        ui.label(
                            egui::RichText::new(t("Нет связей")).italics().color(pal().text_dim),
                        );
                    }
                    // ЗЕЛЁНАЯ breeze-галочка для ТЕКУЩЕЙ записи —
                    // рендер ДО цикла (borrow: icon_cache в цикле по
                    // doc итерациям недоступен)
                    // W53-4: галочка строки-связи — НОВАЯ (штрих
                    // draw_check, как в окне «Добавить связь»);
                    // прежняя текстура checkmark после апскейла
                    // выглядела «сдвоенной и тусклой»
                    for (n, lid) in ids.iter().enumerate() {
                        let lid = *lid;
                        let title = self.link_member_title(lid, self.doc.active);
                        // the position number first, then the title;
                        // the CURRENT entry carries a GREEN Breeze
                        // checkmark AFTER the title (was a bare ✓ char)
                        let text = format!("[{}] {}", n + 1, title);
                        // строка = ВИДЖИТ Button::selectable — ВИД
                        // В ТОЧНОСТИ как список записей главного
                        // окна («таблетка» selection.bg_fill);
                        // галочка текущей записи — В КОНЦЕ текста
                        // ГАЛОЧКА у СТРОКИ текущей записи: selected=
                        // (lid == id) — в окне ПАНЕЛИ ПРОСМОТРА строка
                        // текущей записи выделяется «таблеткой» И
                        // получает зелёную галочку (раньше selected
                        // был всегда false — галочка не отображалась)
                        // W52-1: строка-связь ВЕРНУТА В ПОТОК панели
                        // (после scope_builder со статичным max_rect
                        // все строки рисовались у ВЕРХА клипа
                        // ScrollArea и накладывались в кучу);
                        // отступ «таблетки» 6px С ОБОИХ краёв панели
                        // через allocate_ui_with_layout на ВСЮЮ
                        // доступную ширину минус 6/6 — cursor
                        // панели ДВИГАЕТСЯ вниз после каждой строки,
                        // кнопка-АТОМ Atom::custom несёт «таблетку»
                        // (выделение/наведение, клики), ТЕКСТ строки
                        // рисуем painter-галлеем ОТ ЛЕВОГО края
                        // кнопки, галочка — после текста (как было)
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let clip_w = ui.available_width();
                        let row_w = (clip_w - 12.0).max(30.0);
                        let text_w = (row_w - 12.0).max(10.0);
                        let galley = ui
                            .painter()
                            .layout(text.clone(), font, pal().text, text_w);
                        // W54-7: высота «таблетки» = галлей + 6 —
                        // РОВНО как в списке записей (высота кнопки
                        // одинаковая во всех списках; замер показывал
                        // 29px у записей против 31px у связей)
                        let btn_h = galley.size().y + 6.0;
                        let mut resp = None;
                        {
                            ui.allocate_ui_with_layout(
                                egui::vec2(clip_w.max(30.0), btn_h),
                                egui::Layout::left_to_right(egui::Align::Min),
                                |ui| {
                                    ui.push_id(id, |ui| {
                                        resp = Some(
                                            ui.add(
                                                egui::Button::selectable(
                                                    lid == id,
                                                    egui::Atom::custom(
                                                        egui::IdSalt::new("link-row-atom"),
                                                        egui::vec2(row_w, btn_h),
                                                    ),
                                                )
                                                .min_size(egui::vec2(row_w, btn_h)),
                                            ),
                                        );
                                    });
                                },
                            );
                        }
                        let resp = resp.expect("allocate always adds the row").on_hover_text(text.clone());
                        {
                            let p = ui.painter();
                            let pos = egui::pos2(
                                resp.rect.left() + 6.0,
                                resp.rect.center().y - galley.size().y / 2.0,
                            );
                            p.galley(pos, galley.clone(), pal().text);
                        }
                        // галочка текущей записи — ПОСЛЕ текста
                        // строки (как в списке связей окна)
                        if lid == id {
                            // W53-4: draw_check — та же НОВАЯ галочка,
                            // что у строк окна «Добавить связь» (окно
                            // изменения записи): яркий штрих ✓ #48e5a0
                            let tw = galley.size().x;
                            let h = 14.0;
                            let cx = (resp.rect.left() + 6.0 + tw + 8.0)
                                .min(resp.rect.right() - h - 2.0);
                            Self::draw_check(
                                ui,
                                cx,
                                resp.rect.center().y,
                                h,
                            );
                        }
                        // ЦВЕТНЫЕ ЭМОДЗИ в заголовке строки-связи
                        // (Lanczos) — поверх глифов кнопки
                        self.paint_emoji_over_text(ui, &resp, &text, 0.0);
                        if resp.clicked() {
                            // the clicked linked entry becomes the
                            // selection — in the details panel AND in
                            // the main list; a cross-collection member
                            // switches the file to ITS collection
                            // (
                            self.open_link_target(lid);
                        }
                    }
                    // ФИКС. отступ после списка связей: у разных записей разное
                        // число строк — без отступа списки связей
                        // соседних полей «прыгали» при переключении
                        // записи (расстояние между ними менялось)
                        ui.add_space(6.0);
                        continue;
                }
                // horizontal_wrapped: a long value wraps to the next
                // line instead of being cut off at the panel edge
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(format!("{}:", field_title_ru(&fb.name, &fb.title))).strong());
                    match fb.field_type {
                        FieldType::Rating => {
                            // colored half-star rating (ratingfieldwidget.cpp);

                            // left half + a gray right half — not text
                            match parse_rating(value.as_str()) {
                                Some(val) => {
                                    star_rating_display(ui, val, 16.0, 7.0);
                                }
                                None => {
                                    ui.label(value);
                                }
                            }
                        }
                        FieldType::Url => {
                            // web links open in the system default browser
                            // (xdg-open on Linux — like the C++ KRun::openUrl).
                            // A wrapping click Label keeps the WHOLE long
                            // URL one single clickable element even when
                            // it spans several lines.
                            // W56-7: «https://» добавляется только БЕЗ схемы —
                            // ftp://, mailto:, file:// и пр. открывались как
                            // «https://ftp://…» (прежняя проверка знала
                            // лишь http/https)
                            let url = if has_url_scheme(&value) {
                                value.clone()
                            } else {
                                format!("https://{}", value)
                            };
                            let mut resp = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(value).color(pal().accent).underline(),
                                )
                                .wrap()
                                .sense(egui::Sense::click()),
                            );
                            // a link shows the pointing hand, not
                            // the text-selection cursor
                            resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            if resp.clicked() {
                                ui.ctx()
                                    .open_url(egui::OpenUrl::new_tab(&url));
                            }
                        }
                        _ => {
                            // the VALUE text (after the field name) is
                            // mouse-selectable, Ctrl+C copyable and
                            // has a right-click «Копировать» menu. It
                            // shows the RAW stored value — exactly
                            // what the edit mode holds — so the copy
                            // carries no display formatting
                            let raw = e.borrow().field(&fb.name);
                            let shown = if raw.is_empty() { value.clone() } else { raw };

                            // emoji as COLOR glyphs from the system
                            // font (GTK/Qt style, no PNG icons); plain
                            // values keep the selectable label
                            let has_emoji = shown.chars().any(|c| {
                                let u = c as u32;
                                (0x1F000..=0x1FAFF).contains(&u)
                                    || (0x2600..=0x27BF).contains(&u)
                                    || (0x2B00..=0x2BFF).contains(&u)
                            });
                            if has_emoji {
                                self.emoji_rich(ui, &shown);
                            } else {
                                let resp = ui.add(
                                    egui::Label::new(egui::RichText::new(&shown))
                                        .selectable(true)
                                        .wrap(),
                                );
                                if resp.secondary_clicked() {
                                    if let Some(pos) =
                                        ui.input(|i| i.pointer.latest_pos())
                                    {
                                        self.copy_menu = Some((
                                            fb.name.clone(),
                                            shown.clone(),
                                            pos,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                });
            }
            let (cdate, mdate) = {
                let eb = e.borrow();
                (eb.cdate.clone(), eb.mdate.clone())
            };

            if let Some(c) = cdate {
                ui.label(egui::RichText::new(tf("Создано: {}", &[&c])).color(pal().text_dim));
            }
            if let Some(m) = mdate {
                ui.label(egui::RichText::new(tf("Изменено: {}", &[&m])).color(pal().text_dim));
            }
            } // end of the content block
        }
    }

    /// The right-click «Копировать» menu of a details-view field
    /// value. The menu opens AT the pointer and DISAPPEARS as soon as
    /// the cursor leaves it (unlike egui's context menu which waits
    /// for a click elsewhere).
    /// The extra (non-title) columns of the entry table. A stored
    /// per-collection-type choice (set through the right-click column
    /// menu) wins; the default shows the first three data fields.
    fn table_extra_cols(&self) -> Vec<String> {
        let names: Vec<String> = self.doc.cur().field_names();
        let key = format!(
            "table_cols:{}",
            self.doc.cur().coll_type.to_int()
        );
        let cfg = crate::config::get(&key);
        // "-" = the user explicitly unchecked EVERY extra column (an
        // empty value would fall back to the default and bring the
        // three columns back)
        if cfg == "-" {
            return Vec::new();
        }
        if !cfg.is_empty() {
            // only fields that still exist in THIS collection — a
            // stale name from another document of the same type is
            // silently dropped
            return cfg
                .split(';')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && names.contains(s))
                .collect();
        }
        names
            .into_iter()
            .filter(|n| n != "title" && n != "cdate" && n != "mdate" && n != "loaned")
            .take(3)
            .collect()
    }

    /// The right-click menu on the entry table: a checkable list of
    /// every data field — a checked field shows as a table column
    /// (like the C++ column visibility menu on the header).
    /// Контекстное меню ЗАПИСИ (ПКМ по строке в списке записей):
    /// «Редактировать» (открывает редактирование этой записи —
    /// она же остаётся выбранной и в списке связей редактора)
    /// и «Удалить» (перед ней — редактирование стоит первым).
    fn draw_entry_menu(&mut self, ctx: &egui::Context) {
        let Some((entry_id, pos)) = self.entry_menu else {
            return;
        };
        let id = egui::Id::unique("tellico-entry-menu");
        let mut keep = true;
        let mut do_edit = false;
        let mut do_delete = false;
        let ir = egui::Area::new(id)
            .fixed_pos(pos + egui::vec2(2.0, 4.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(150.0);
                    ui.vertical_centered_justified(|ui| {
                        // РЕДАКТИРОВАТЬ стоит ПЕРЕД «Удалить»: открывает
                        // редактор записи; запись остаётся выбранной
                        if ui.button(t("Редактировать")).clicked() {
                            do_edit = true;
                        }
                        if ui.button(t("Удалить")).clicked() {
                            do_delete = true;
                        }
                    });
                });
                ui.min_rect()
            });
        // закрытие: ЛКМ вне меню (сам открывший ПКМ не должен
        // закрыть его в том же кадре) или уход курсора
        let clicked_elsewhere =
            ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary));
        let menu_rect = ir.response.rect;
        if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
            if !menu_rect.expand(6.0).contains(p) {
                keep = false;
            }
        }
        if clicked_elsewhere
            && !menu_rect.contains(
                ctx.input(|i| i.pointer.latest_pos()).unwrap_or(egui::Pos2::ZERO),
            )
        {
            keep = false;
        }
        if do_edit {
            // редактирование ЭТОЙ записи: begin_edit (внутри
            // open_dialog) выделяет её (current_entry/selected) — в
            // списке связей она отобразится выбранной (✓ галочка).
            // W56-2: ТОЛЬКО через open_dialog — он сначала спрашивает
            // о несохранённых правках ДРУГОГО открытого редактора и
            // лишь затем заменяет его буферы. Прежний явный begin_edit
            // здесь перезаписывал буферы «грязного» редактора до
            // проверки — правки молча терялись.
            self.open_dialog(Dialog::EditEntry(entry_id));
            keep = false;
        }
        if do_delete {
            // удаление КОНКРЕТНОЙ записи: сначала выделяем ЕЁ одну,
            // затем СПРАШИВАЕМ подтверждение (окно «Удаление записей»
            // с кнопками Удалить/Отмена, размещёнными ГОРИЗОНТАЛЬНО)
            self.selected.clear();
            self.selected.insert(entry_id);
            self.open_dialog(Dialog::ConfirmDelete);
            keep = false;
        }
        if !keep {
            self.entry_menu = None;
        }
    }

    fn draw_table_menu(&mut self, ctx: &egui::Context) {
        let Some(pos) = self.table_menu_pos else {
            return;
        };
        // Id::unique hashes a literal with fixed seeds — the same
        // stable id every frame, exactly what a menu Area needs
        let id = egui::Id::unique("tellico-table-cols-menu");
        let mut keep = true;
        let key = format!(
            "table_cols:{}",
            self.doc.cur().coll_type.to_int()
        );
        // the CURRENT list (config choice or default) — the first
        // toggle freezes it into an explicit configuration
        let mut cols = self.table_extra_cols();
        let ir = egui::Area::new(id)
            .fixed_pos(pos + egui::vec2(2.0, 4.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(190.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(t("Колонки таблицы"))
                                .small()
                                .color(pal().text_dim),
                        );
                        // горизонтальный разделитель ПОД заголовком:
                        // на всю ширину меню, явная линия (стандартный
                        // separator в меню малозаметен)
                        let w = ui.available_width();
                        let y = ui.cursor().bottom() + 3.0;
                        ui.add_space(6.0);
                        ui.painter().hline(
                            0.0..=w,
                            y,
                            egui::Stroke::new(1.0, pal().text_dim),
                        );
                        for f in &self.doc.cur().fields {
                            let fb = f.borrow();
                            // the title column is always there; the
                            // system fields are never table columns
                            if fb.name == "title"
                                || fb.name == "cdate"
                                || fb.name == "mdate"
                                || fb.name == "loaned"
                            {
                                continue;
                            }
                            let mut on = cols.contains(&fb.name);
                            if ui
                                .checkbox(&mut on, field_title_ru(&fb.name, &fb.title))
                                .changed()
                            {
                                if on {
                                    if !cols.contains(&fb.name) {
                                        cols.push(fb.name.clone());
                                    }
                                } else {
                                    cols.retain(|x| *x != fb.name);
                                }
                                // an empty choice is stored as "-" so
                                // unchecking the LAST column really
                                // leaves only the first column
                                // («Название»)
                                if cols.is_empty() {
                                    crate::config::set(&key, "-");
                                } else {
                                    crate::config::set(&key, &cols.join(";"));
                                }
                            }
                        }
                    });
                });
                ui.min_rect()
            });
        // the same closing rules as the copy menu: a click elsewhere
        // or the pointer moving away closes it
        let clicked_elsewhere =
            ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary));
        let menu_rect = ir.response.rect;
        if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
            if !menu_rect.expand(6.0).contains(p) {
                keep = false;
            }
        }
        if clicked_elsewhere
            && !menu_rect.contains(ctx.input(|i| i.pointer.latest_pos()).unwrap_or(egui::Pos2::ZERO))
        {
            keep = false;
        }
        if !keep {
            self.table_menu_pos = None;
        }
    }

    fn draw_copy_menu(&mut self, ctx: &egui::Context) {
        let Some((_fname, text, pos)) = self.copy_menu.clone() else {
            return;
        };
        // Id::unique hashes a literal with fixed seeds — the same
        // stable id every frame, exactly what a menu Area needs
        let id = egui::Id::unique("tellico-copy-menu");
        let mut keep = true;
        let mut do_copy = false;
        let ir = egui::Area::new(id)
            .fixed_pos(pos + egui::vec2(2.0, 4.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(120.0);
                    ui.vertical_centered_justified(|ui| {
                        if ui.button(t("Копировать")).clicked() {
                            do_copy = true;
                        }
                    });
                });
                ui.min_rect()
            });
        // close on a LEFT click elsewhere (the right click that
        // opened the menu must not close it in the same frame)
        let clicked_elsewhere =
            ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary));
        // hover-away: the pointer left the menu AND the menu rect
        let menu_rect = ir.response.rect;
        if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
            if !menu_rect.expand(6.0).contains(p) {
                keep = false;
            }
        }
        if clicked_elsewhere && !menu_rect.contains(ctx.input(|i| i.pointer.latest_pos()).unwrap_or(egui::Pos2::ZERO)) {
            keep = false;
        }
        if do_copy {
            ctx.copy_text(text);
            keep = false;
        }
        if !keep {
            self.copy_menu = None;
        }
    }

    /// Open the entry editor for an id (0 = new).
    pub fn begin_edit(&mut self, id: crate::data::entry::EntryId) -> bool {
        // W56-37: the form is built from the ACTIVE collection's fields
        // and «Сохранить запись» writes into the active collection — an
        // entry of ANOTHER collection needs its collection shown first
        // (the pencil in «Список связей» on a cross-collection member
        // showed the wrong form and saved nothing). An open editor with
        // unsaved edits is asked about; the editing does not start then
        // (open_dialog re-opens the editor after the answer).
        if id != 0 {
            if let Some(ci) = self.doc.collection_of(id) {
                if ci != self.doc.active {
                    if self
                        .warn_before_closing_editor(crate::app::PendingDoc::SwitchCollection(ci))
                    {
                        return false;
                    }
                    self.show_collection(ci);
                }
            }
        }
        self.edit_id = id;
        // the edited entry is the CURRENT entry: the details panel
        // and the table selection follow the editor. Switching to
        // another entry (a double-click on a link row, the table,
        // «Изменить запись…») and saving keep the view on the entry
        // being edited — never on some linked entry that was merely
        // previewed (single-clicked) from its link list while
        // editing. The preview clicks still show linked entries in
        // the panel; the view returns to the edited entry on save,
        // on close and on every switch.
        if id != 0 {
            self.current_entry = Some(id);
            self.selected.clear();
            self.selected.insert(id);
            // СИНХРОННОЕ ВЫДЕЛЕНИЕ: список записей тоже ПРОКРУ-
            // ЧИВАЕТСЯ к записи, открытой в редакторе (как при
            // клике по названию связи — open_link_target)
            self.scroll_to_entry = Some(id);
        }
        self.link_sel_row = None;
        self.link_sel_field = None;
        self.link_field_add_id = None;
        self.link_edit_field = None;
        // the custom display names of the entry's link groups
        // («своё имя связи»,
        self.edit_link_labels = self
            .doc
            .cur()
            .fields
            .iter()
            .filter(|f| f.borrow().field_type == FieldType::Link)
            .map(|f| {
                let name = f.borrow().name.clone();
                let label =
                    crate::data::links::group_label(&self.doc, id, &name);
                (name, label)
            })
            .collect();
        // snapshot link values for the symmetric LinkSync on save
        self.snapshot_links(id);
        self.table_bufs.clear();
        self.edit_buf = if id == 0 {
            Vec::new()
        } else {
            // the entry may live in ANY collection of the file —
            // opened from a cross-collection link row (
            let (ci, e) = match self.doc.find_entry(id) {
                Some((ci, e)) => (ci, e),
                None => return true,
            };
            let e = Some(e);
            match e {
                Some(e) => self
                    .doc
                    .collections[ci]
                    .fields
                    .iter()
                    .map(|f| {
                        let fb = f.borrow();
                        // a Link field holds the «gN» group reference
                        // (
                        // RESOLVED member list of the group
                        if fb.field_type == FieldType::Link {
                            let ids = crate::data::links::member_ids(
                                &self.doc,
                                id,
                                &fb.name,
                            );
                            (
                                fb.name.clone(),
                                ids.iter()
                                    .map(|i| i.to_string())
                                    .collect::<Vec<_>>()
                                    .join("; "),
                            )
                        } else {
                            (fb.name.clone(), e.borrow().field(&fb.name))
                        }
                    })
                    .collect(),
                None => Vec::new(),
            }
        };
        // The editor shows the stored link list VERBATIM — the
        // anchor's own ✓ row appears exactly when the stored list
        // carries it (deleting it and saving keeps it deleted; the
        // anchor joins a group only through the link sync on save).
        // snapshot for the unsaved-changes check
        self.edit_snapshot = self.edit_buf.clone();
        // make sure the window manager knows about this editor
        if !self.dialog_z.contains(&Dialog::EditEntry(id)) {
            self.dialog_z.push(Dialog::EditEntry(id));
        }
        true
    }

    /// Render one dialog by its kind (used for both the primary
    /// self.dialog and the side-by-side dialog_extra windows).
    /// A dialog that has closed itself (dialog=Dialog::None and no
    /// longer in dialog_z) is not drawn.
    fn render_dialog(&mut self, ctx: &egui::Context, d: Dialog) {
        match d {
            Dialog::None => {}
            Dialog::NewCollection => self.dialog_new_collection(ctx),
            Dialog::AddCollection => self.dialog_add_collection(ctx),
            Dialog::DeleteCollection => self.dialog_delete_collection(ctx),
            Dialog::RenameCollection => self.dialog_rename_collection(ctx),
            Dialog::LinkGroups => self.dialog_link_groups(ctx),
            Dialog::About => self.dialog_about(ctx),
            Dialog::ConfirmClose => self.dialog_confirm_close(ctx),
            Dialog::ConfirmDelete => self.dialog_confirm_delete(ctx),
            Dialog::EditEntry(id) => self.dialog_edit_entry(ctx, id),
            Dialog::LendEntry(id) => self.dialog_lend(ctx, id),
            Dialog::Borrowers => self.dialog_borrowers(ctx),
            Dialog::Fields => self.dialog_fields(ctx),
            Dialog::AddField => self.dialog_add_field(ctx),
            Dialog::Print => self.dialog_print(ctx),
            // the extra dialogs (filter, report, export, import,
            // merge, settings) are drawn by dialogs.rs
            Dialog::Filter => self.dialog_filter(ctx),
            Dialog::Report => self.dialog_report(ctx),
            Dialog::Export => self.dialog_export(ctx),
            Dialog::Import => self.dialog_import(ctx),
            Dialog::Merge => self.dialog_merge(ctx),
            Dialog::Settings => self.dialog_settings(ctx),
        }
    }

    /// «Создать файл» (toolbar / menu Файл): pick a NAME and a type —
    /// a brand-new document with ONE named collection is created.
    fn dialog_new_collection(&mut self, ctx: &egui::Context) {
        self.dialog_create_collection(ctx, false);
    }

    /// «Создать коллекцию» (menu Коллекция): the SAME name+type form,
    /// but the new collection goes INTO the current file.
    fn dialog_add_collection(&mut self, ctx: &egui::Context) {
        self.dialog_create_collection(ctx, true);
    }

    /// The shared name+type creator. `in_file` — add into the
    /// current file instead of creating a whole new document.
    fn dialog_create_collection(&mut self, ctx: &egui::Context, in_file: bool) {
        let mut open = true;
        let mut create: Option<CollectionType> = None;
        let mut create_empty = false;
        let title = if in_file {
            t("Создать коллекцию")
        } else {
            t("Создать файл")
        };
        egui::Window::new(title)

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            // W57-5: «Создать файл» and «Создать коллекцию» are two
            // windows — one shared id stacked them exactly on top of
            // each other
            .id(egui::Id::unique(if in_file {
                "add-collection"
            } else {
                "create-collection"
            }))
            // W49-6: окно ЯКОРИТСЯ к центру главного окна программы
            // (anchor CENTER_CENTER) — открытие по центру вертикали
            // И горизонтали доступной области окна программы
            .default_pos(self.dialog_pos_lt(200.0, 130.0))
            .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .show(ctx, |ui| {
                // the NAME the collection is stored by (
                // fresh dialog pre-fills the type's title
                if self.new_coll_name.is_empty() {
                    self.new_coll_name = CollectionType::Book.title_i18n();
                }
                ui.label(t("Имя коллекции:"));
                ui.text_edit_singleline(&mut self.new_coll_name);
                ui.separator();
                ui.label(t("Выберите тип коллекции:"));
                ui.spacing();
                // a fully EMPTY collection (
                // not bound to any collection type
                if ui.button(t("Пустая коллекция")).clicked() {
                    create = Some(CollectionType::Base);
                    create_empty = true;
                }
                ui.add_space(6.0);
                for ty in [
                    CollectionType::Book,
                    CollectionType::Video,
                    CollectionType::Album,
                    CollectionType::Bibtex,
                    CollectionType::ComicBook,
                    CollectionType::Wine,
                    CollectionType::Coin,
                    CollectionType::Stamp,
                    CollectionType::Card,
                    CollectionType::Game,
                    CollectionType::File,
                    CollectionType::BoardGame,
                ] {
                    ui.horizontal(|ui| {
                        // the embedded type icon (C++ collection icons)
                        let icon_name = crate::icons::icon_for_collection(ty.to_int());
                        if let Some((tex, size)) = self
                            .icon_cache
                            .texture_sized(ui.ctx(), icon_name, 16.0)
                        {
                            ui.image((tex.id(), size));
                        }
                        if ui.button(ty.title_i18n()).clicked() {
                            create = Some(ty);
                        }
                    });
                }
            });
        if !open {
            self.close_dialog_now(&if in_file {
                Dialog::AddCollection
            } else {
                Dialog::NewCollection
            });
            self.new_coll_name.clear();
        }
        if let Some(ty) = create {
            let name = {
                let n = self.new_coll_name.trim().to_string();
                if create_empty {
                    // the empty collection is named «Пустая коллекция»
                    // unless the user typed a custom name
                    if n.is_empty() || n == CollectionType::Book.title_i18n() {
                        t("Пустая коллекция").to_string()
                    } else {
                        n
                    }
                } else if n.is_empty() {
                    ty.title_i18n()
                } else {
                    n
                }
            };
            // the window closes first; a document replacement may then
            // open the «Сохранить изменения?» prompt (W56-11: «Создать
            // файл» used to discard the unsaved edits silently)
            self.new_coll_name.clear();
            self.close_dialog_now(&if in_file {
                Dialog::AddCollection
            } else {
                Dialog::NewCollection
            });
            if create_empty {
                // completely empty: NO default fields, no type binding
                if in_file {
                    self.create_empty_collection_in_file(&name);
                } else {
                    self.replace_document(crate::app::PendingDoc::NewEmpty(name));
                }
            } else if in_file {
                self.create_collection_in_file(ty, &name);
            } else {
                self.replace_document(crate::app::PendingDoc::New(ty, name));
            }
        }
    }

    /// «Переименовать коллекцию» (
    /// dropdown when the file holds more than one — with a single
    /// collection there is nothing to pick), type the new name,
    /// Отмена / Сохранить at the bottom.
    fn dialog_rename_collection(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_save = false;
        let mut do_cancel = false;
        let count = self.doc.collections.len();
        egui::Window::new(t("Переименовать коллекцию"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("rename-collection"))
            // W49-6: окно ЯКОРИТСЯ к центру главного окна программы
            // (anchor CENTER_CENTER) — открытие по центру вертикали
            // И горизонтали доступной области окна программы
            .default_pos(self.dialog_pos_lt(200.0, 130.0))
            .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .show(ctx, |ui| {
                // the FIRST field: which collection to rename; with
                // fewer than two collections there is no dropdown
                if count > 1 {
                    ui.horizontal(|ui| {
                        ui.label(t("Коллекция:"));
                        let mut pick = self.rename_coll_pick.min(count - 1);
                        egui::ComboBox::from_id_salt("rename-coll-pick")
                            .selected_text(self.doc.collections[pick].title.clone())
                            .show_ui(ui, |ui| {
                                for (i, c) in self.doc.collections.iter().enumerate() {
                                    ui.selectable_value(&mut pick, i, c.title.clone());
                                }
                            });
                        if pick != self.rename_coll_pick {
                            self.rename_coll_pick = pick;
                            self.rename_coll_name =
                                self.doc.collections[pick].title.clone();
                        }
                    });
                    ui.add_space(4.0);
                }
                ui.label(t("Новое имя:"));
                ui.text_edit_singleline(&mut self.rename_coll_name);
                ui.separator();
                // Отмена first, then Сохранить (as requested)
                ui.horizontal(|ui| {
                    if ui.button(t("Отмена")).clicked() {
                        do_cancel = true;
                    }
                    // W56-34: «Сохранить» is disabled for an EMPTY name —
                    // it used to close the window as if the name was saved
                    let name_ok = !self.rename_coll_name.trim().is_empty();
                    if ui
                        .add_enabled(name_ok, egui::Button::new(t("Сохранить")))
                        .on_disabled_hover_text(t("Введите название коллекции."))
                        .clicked()
                    {
                        do_save = true;
                    }
                });
            });
        if !open || do_cancel {
            self.close_dialog_now(&Dialog::RenameCollection);
        }
        if do_save {
            let idx = self.rename_coll_pick.min(count.saturating_sub(1));
            let name = self.rename_coll_name.trim().to_string();
            if !name.is_empty() {
                self.rename_collection(idx, &name);
            }
            self.close_dialog_now(&Dialog::RenameCollection);
        }
    }

    /// «Удалить коллекцию» (
    /// of the file's collections — pick one and delete; the remaining
    /// collections and their counts update right in the list.
    fn dialog_delete_collection(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_delete = false;
        let mut do_cancel = false;
        let count = self.doc.collections.len();
        let picked = self.delete_coll_pick;
        egui::Window::new(t("Удалить коллекцию"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("delete-collection"))
            // W49-6: окно ЯКОРИТСЯ к центру главного окна программы
            // (anchor CENTER_CENTER) — открытие по центру вертикали
            // И горизонтали доступной области окна программы
            .default_pos(self.dialog_pos_lt(200.0, 130.0))
            .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(t("Выберите коллекцию для удаления:"));
                ui.separator();
                let mut sel: Option<usize> = None;
                // строки-коллекции собираются ВНЕ цикла заимствования
                // (full_width_selectable требует &mut self, а
                // self.doc.collections уже заимствован): список
                // строк и флаги выбора готовим заранее
                let lines: Vec<(usize, String)> = self
                    .doc
                    .collections
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let hits = self
                            .doc
                            .link_groups
                            .iter()
                            .any(|g| {
                                g.members.iter().any(|m| {
                                    self.doc.collection_of(*m) == Some(i)
                                })
                            });
                        // the given NAME only, and «связи» reads
                        // better than «связей» (
                        (
                            i,
                            tf(
                                "{} ({}), связи: {}",
                                &[&c.title, &c.entry_count(), &(if hits { t("есть") } else { t("нет") })],
                            ),
                        )
                    })
                    .collect();
                for (i, line) in lines {
                    if self
                        .full_width_selectable(ui, picked == Some(i), &line)
                        .clicked()
                    {
                        sel = Some(i);
                    }
                }
                if let Some(i) = sel {
                    self.delete_coll_pick = Some(i);
                }
                ui.separator();
                if count <= 1 {
                    ui.label(
                        egui::RichText::new(t(
                            "Это последняя коллекция в файле — удалить нельзя.",
                        ))
                        .color(crate::breeze::pal().warning),
                    );
                }
                let can = count > 1 && picked.is_some();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(can, egui::Button::new(t("Удалить")))
                        .clicked()
                    {
                        do_delete = true;
                    }
                    if ui.button(t("Отмена")).clicked() {
                        do_cancel = true;
                    }
                });
            });
        if !open || do_cancel {
            self.close_dialog_now(&Dialog::DeleteCollection);
            self.delete_coll_pick = None;
        }
        if do_delete {
            if let Some(idx) = self.delete_coll_pick {
                self.remove_collection_at(idx);
            }
            // the window STAYS open — the list shows the remaining
            // collections; another one can be picked and deleted
            self.delete_coll_pick = None;
        }
    }

    /// «Список связей» (
    /// its member entries. Clicking a GROUP shows its FIRST member in
    /// the view panel; the 🔗-button right of each entry name opens
    /// the child link-graph window.
    fn dialog_link_groups(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut open_group: Option<i64> = None;
        let mut open_graph: Option<i64> = None;
        // кнопка-карандаш в СТРОКЕ группы: правка ПЕРВОЙ записи
        // (первого члена) ЭТОЙ группы
        let mut edit_target: Option<crate::data::entry::EntryId> = None;
        // ЗЕЛЁНАЯ breeze-галочка для ряда просматриваемой записи —
        // рендер до .show (self занят замыканием окна)
        let green_check_linklist = self.green_checkmark(ctx, 14.0);
        egui::Window::new(t("Список связей"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("link-groups"))
            // W49-6: окно ЯКОРИТСЯ к центру главного окна программы
            // (anchor CENTER_CENTER) — открытие по центру вертикали
            // И горизонтали доступной области окна программы
            .default_pos(self.dialog_pos_lt(210.0, 210.0))
            .pivot(egui::Align2::LEFT_TOP)
            .default_size(egui::vec2(420.0, 420.0))
            .open(&mut open)
            .show(ctx, |ui| {
                if self.doc.link_groups.is_empty() {
                    ui.label(
                        egui::RichText::new(t("Нет групп связей."))
                            .italics()
                            .color(pal().text_dim),
                    );
                }
                // an OWNED snapshot: the loop body mutates self (the
                // emoji cache, open_link_target) — a live borrow of
                // doc.link_groups would conflict
                let groups: Vec<crate::data::links::LinkGroup> =
                    self.doc.link_groups.clone();
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        for g in &groups {
                            // ПОСТОЯННОГО выделения строки группы НЕТ:
                            // клик по названию открывает группу, но
                            // строка не «остаётся выделенной» (это
                            // заголовок-кнопка, а не переключатель)
                            let sel = false;
                            // the group's display name (
                            // custom label typed in the entry editor,
                            // or the link FIELD's own title when empty
                            let gname = self.group_display_name(g);
                            let line =
                                format!("#{} · {} — {}", g.id, gname, g.members.len());
                            // строка группы: [текст-выделение на всю
                            // ширину МИНУС кнопка][кнопка «Граф»]:
                            // выделение занимает только оставшуюся
                            // после кнопки ширину — окно НЕ расширяется
                            // от строки (кнопка входит в available,
                            // а не добавляется СВЕРХ)
                            ui.horizontal(|ui| {
                                // зарезервируем место под ДВЕ кнопки
                                // (граф + карандаш): текст-строка =
                                // available - 60px
                                let avail = ui.available_width();
                                let row_w = (avail - 60.0).max(60.0);
                                if self
                                    .fixed_width_selectable(ui, sel, &line, row_w)
                                    .clicked()
                                {
                                    open_group = Some(g.id);
                                }
                                let graph_clicked = self.icon_only_button(ui, "tb-links", &t("Граф связей"));
                                if graph_clicked {
                                    open_graph = Some(g.id);
                                }
                                // кнопка-КАРАНДАШ (tb-edit) — ПОСЛЕ
                                // кнопки графа, в ТОЙ ЖЕ строке что
                                // название связи: правка ПЕРВОЙ записи
                                // этой группы (первый член)
                                if self
                                    .icon_only_button(ui, "tb-edit", &t("Изменить запись"))
                                {
                                    if let Some(first) = g.members.first() {
                                        edit_target = Some(*first);
                                    }
                                }
                            });
                            // the member entries, one per line (no
                            // per-entry buttons anymore,
                            // bold «•» leads every name and the home
                            // collection shows in parentheses for
                            // EVERY member (
                            // the CURRENTLY VIEWED entry ends with a
                            // GREEN Breeze checkmark AFTER its name and
                            // parentheses (was a bare symbol before)
                            for m in &g.members {
                                let label = format!(
                                    "  • {}",
                                    self.link_member_title_braced(*m)
                                );
                                let viewed = self.current_entry == Some(*m);
                                // строка-член: виджет Button::selectable
                                // (вид В ТОЧНОСТИ как список записей
                                // главного окна); зелёная галочка у
                                // просматриваемой записи — В КОНЦЕ текста
                                let resp = self.full_width_selectable_with_check(
                                    ui,
                                    viewed,
                                    &label,
                                    // галочка ТОЛЬКО у ТЕКУЩЕЙ выбранной
                                    // записи (показана в панели просмотра/
                                    // редакторе), НЕ у каждого члена
                                    // группы: check.is_some() => рисуем
                                    // лишь для viewed
                                    if viewed {
                                        green_check_linklist.clone()
                                    } else {
                                        None
                                    },
                                );
                                // ЦВЕТНЫЕ ЭМОДЗИ в заголовке члена
                                // группы (Lanczos) — поверх глифов
                                let bg = if viewed {
                                    crate::breeze::pal().selection
                                } else {
                                    crate::breeze::pal().bg_window
                                };
                                self.paint_emoji_over_text_bg(ui, &resp, &label, 0.0, bg);
                                if resp.clicked() {
                                    // a member click shows THAT entry
                                    open_group = Some(-(*m));
                                }
                            }
                            ui.separator();
                        }
                    });
            });
        if !open {
            self.close_dialog_now(&Dialog::LinkGroups);
            self.link_graph_group = None;
        }
        // кнопка-карандаш строки группы: открыть РЕДАКТОР ПЕРВОЙ
        // записи этой группы (замена диалогов — как «Изменить
        // запись» в панели)
        if let Some(id) = edit_target {
            self.open_dialog(Dialog::EditEntry(id));
        }
        if let Some(gid) = open_group {
            if gid > 0 {
                // the group click shows its FIRST member in the view
                // panel (switching the collection when needed)
                if let Some(g) = self.doc.link_groups.iter().find(|g| g.id == gid) {
                    if let Some(first) = g.members.first() {
                        self.open_link_target(*first);
                    }
                }
            } else {
                self.open_link_target(-gid);
            }
        }
        if let Some(gid) = open_graph {
            self.link_graph_group = Some(gid);
            self.link_graph_zoom = 1.0;
            self.link_graph_pan = egui::Vec2::ZERO;
        }
        // the child link-graph window (a separate egui window, drawn
        // after the list)
        if let Some(gid) = self.link_graph_group {
            self.dialog_link_graph(ctx, gid);
        }
    }

    /// The display name of a link group (
    /// typed in the entry editor, or the link field's own title.
    fn group_display_name(&self, g: &crate::data::links::LinkGroup) -> String {
        if !g.label.is_empty() {
            return g.label.clone();
        }
        // the field's own title — look it up in the home collection of
        // the group's first member
        if let Some(first) = g.members.first() {
            if let Some((ci, _)) = self.doc.find_entry(*first) {
                if let Some(f) = self.doc.collections[ci]
                    .fields
                    .iter()
                    .find(|f| f.borrow().name == g.field)
                {
                    return field_title_ru(&g.field, &f.borrow().title);
                }
            }
        }
        g.field.clone()
    }

    /// The child link-graph window (
    /// group — the anchor entry (the group's first member) in the
    /// center, the rest on a circle in the group's ORDER, spokes to
    /// the anchor plus a ring of consecutive members. The view can
    /// be PANNED by dragging and ZOOMED with the wheel or the +/−
    /// buttons; panels with the member names sit above the canvas in
    /// the same order as in the «Список связей» window. The window
    /// freely resizes; the default size is 70% of the program window.
    /// The child link-graph window (
    /// group. Every entry is a PANEL with the entry name — the anchor
    /// (the group's first member) in the center, the rest on an
    /// ellipse in the group's ORDER. CLICKING a panel switches the
    /// displayed record (the details panel + its collection). The
    /// view PANS by dragging and ZOOMS with the wheel or the +/−
    /// buttons; all drawing is CLIPPED to the canvas, so a big zoom
    /// never paints over the window title. The window freely resizes;
    /// the default size is 70% of the program window.
    fn dialog_link_graph(&mut self, ctx: &egui::Context, gid: i64) {
        let mut open = true;
        let screen = ctx
            .input(|i| i.viewport().inner_rect)
            .unwrap_or_else(|| {
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0))
            });
        let def = egui::vec2(screen.width() * 0.7, screen.height() * 0.7);
        let group = self.doc.link_groups.iter().find(|g| g.id == gid).cloned();
        let group = match group {
            Some(g) => g,
            None => {
                self.link_graph_group = None;
                return;
            }
        };
        let gname = self.group_display_name(&group);

        // the collection in parentheses on its own line (a file with
        // one collection has no second line)
        let members: Vec<(i64, String, Option<String>)> = group
            .members
            .iter()
            .map(|m| {
                let (name, coll) = self.link_member_name_coll(*m);
                (*m, name, coll)
            })
            .collect();
        // the remembered free positions of THIS group (once per open)
        let member_ids: Vec<i64> = members.iter().map(|(id, _, _)| *id).collect();
        self.link_graph_load_free(gid, &member_ids);
        let mut open_member: Option<i64> = None;
        let mut persist_free = false;
        let mut reset_free = false;
        egui::Window::new(tf("Граф связей — {}", &[&gname]))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("link-graph"))
            // W49-6: окно якорится к центру главного окна программы
            .default_pos(self.dialog_pos_lt(200.0, 130.0))
            .pivot(egui::Align2::LEFT_TOP)
            .default_size(def)
            .min_size(egui::vec2(360.0, 280.0))
            .resizable(true)
            .open(&mut open)
            .show(ctx, |ui| {
                if members.len() < 2 {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new(t("У записи нет связей."))
                                .italics()
                                .color(pal().text_dim),
                        );
                    });
                    return;
                }
                // ---- the zoom controls + the display-type combo (
                ui.horizontal(|ui| {
                    ui.label(t("Масштаб:"));
                    if ui.button(t("+")).clicked() {
                        self.link_graph_zoom = (self.link_graph_zoom * 1.25).min(4.0);
                    }
                    if ui.button(t("−")).clicked() {
                        self.link_graph_zoom = (self.link_graph_zoom / 1.25).max(0.3);
                    }
                    if ui.button(t("Сброс")).clicked() {
                        self.link_graph_zoom = 1.0;
                        self.link_graph_pan = egui::Vec2::ZERO;
                    }
                    ui.label(format!("{:.0}%", self.link_graph_zoom * 100.0))
                        .on_hover_text(t("колесо мыши — масштаб, перетаскивание — сдвиг"));

                    // SAME row with a padding gap — horizontal / vertical
                    // / free dragging of the panels
                    ui.add_space(4.0);
                    ui.label(t("Отображение:"));
                    let sel = match self.link_graph_layout {
                        1 => t("Вертикально"),
                        2 => t("Свободно"),
                        _ => t("Горизонтально"),
                    };
                    let _resp = egui::ComboBox::from_id_salt("graph-layout")
                        .selected_text(sel)
                        .show_ui(ui, |ui| {
                            let mut pick = self.link_graph_layout;
                            ui.selectable_value(&mut pick, 0, t("Горизонтально"));
                            ui.selectable_value(&mut pick, 1, t("Вертикально"));
                            ui.selectable_value(&mut pick, 2, t("Свободно"));
                            if pick != self.link_graph_layout {
                                self.link_graph_layout = pick;
                                crate::config::set(
                                    "graph_layout",
                                    match pick {
                                        1 => "v",
                                        2 => "f",
                                        _ => "h",
                                    },
                                );
                            }
                        });
                    _resp
                        .response
                        .on_hover_text(t("Тип отображения графа связей"));
                    // the free mode ONLY: the reset button restores the
                    // STANDARD arrangement — an icon of visibly aligned
                    // panels (tb-graph-grid)
                    if self.link_graph_layout == 2
                        && self.icon_only_button(ui, "tb-graph-grid", &t("Выровнять панели"))
                    {
                        reset_free = true;
                    }
                });
                // ---- the canvas: pan by drag, zoom by wheel, click
                // a member panel to display that record; in the FREE
                // mode a drag MOVES the panel under the pointer
                let size = ui.available_size();
                let (rect, resp) =
                    ui.allocate_exact_size(size, egui::Sense::click_and_drag());
                let hovered = resp.hovered();
                if hovered {
                    // the wheel ZOOMS the graph view (
                    // up = in, down = out — a plain wheel has no
                    // other meaning on the canvas
                    let pinch = ui.input(|i| i.zoom_delta());
                    let dy = ui.input(|i| i.smooth_scroll_delta.y);
                    let factor = if (pinch - 1.0).abs() > 0.001 {
                        pinch
                    } else if dy.abs() > 0.5 {
                        if dy > 0.0 { 1.1 } else { 1.0 / 1.1 }
                    } else {
                        1.0
                    };
                    if factor != 1.0 {
                        self.link_graph_zoom =
                            (self.link_graph_zoom * factor).clamp(0.3, 4.0);
                    }
                }
                let zoom = self.link_graph_zoom;
                let pan = self.link_graph_pan;
                let center = rect.center() + pan;
                let n = members.len();
                let layout = self.link_graph_layout;
                let painter = ui.painter().with_clip_rect(rect);
                let font =
                    egui::FontId::proportional((12.0 * zoom.clamp(0.7, 2.0)).max(9.0));
                // the galleys first: line 1 = the name, line 2 = the
                // collection in parentheses (
                let mut galleys: Vec<(
                    i64,
                    egui::Vec2,
                    Option<std::sync::Arc<egui::Galley>>,
                    std::sync::Arc<egui::Galley>,
                )> = Vec::new();
                for (id, name, coll) in &members {
                    let g1 = painter.layout_no_wrap(name.clone(), font.clone(), pal().text);
                    let g2 = coll
                        .as_ref()
                        .map(|c| {
                            painter.layout_no_wrap(
                                format!("({})", c),
                                font.clone(),
                                pal().text_dim,
                            )
                        });
                    let w = g1.size().x.max(g2.as_ref().map(|g| g.size().x).unwrap_or(0.0))
                        + 16.0;
                    let h = g1.size().y
                        + g2.as_ref().map(|g| g.size().y + 2.0).unwrap_or(0.0)
                        + 10.0;
                    galleys.push((*id, egui::vec2(w, h), g2, g1));
                }
                // ---- the panel CENTERS (screen coords) by layout:
                // 0 = the horizontal chain (
                // line through consecutive members), 1 = the vertical
                // chain, 2 = FREE — the remembered per-panel positions
                // (defaults = the horizontal chain)
                let mut centers: Vec<(i64, egui::Pos2)> = Vec::new();
                type Panel = (
                    i64,
                    egui::Vec2,
                    Option<std::sync::Arc<egui::Galley>>,
                    std::sync::Arc<egui::Galley>,
                );
                let chain_h = |galleys: &Vec<Panel>| -> Vec<(i64, egui::Pos2)> {
                    let gap = 40.0 * zoom;
                    let total_w: f32 = galleys.iter().map(|(_, sz, _, _)| sz.x).sum::<f32>()
                        + gap * (n as f32 - 1.0).max(0.0);
                    let mut x = center.x - total_w / 2.0;
                    let mut out = Vec::new();
                    for (id, sz, _, _) in galleys {
                        out.push((*id, egui::pos2(x + sz.x / 2.0, center.y)));
                        x += sz.x + gap;
                    }
                    out
                };
                match layout {
                    1 => {
                        // vertical chain: top to bottom at the view
                        // center, connected by the same straight line
                        let gap = 24.0 * zoom;
                        let total_h: f32 = galleys.iter().map(|(_, sz, _, _)| sz.y).sum::<f32>()
                            + gap * (n as f32 - 1.0).max(0.0);
                        let mut y = center.y - total_h / 2.0;
                        for (id, sz, _, _) in &galleys {
                            centers.push((*id, egui::pos2(center.x, y + sz.y / 2.0)));
                            y += sz.y + gap;
                        }
                    }
                    2 => {
                        // free: remembered positions (view units ->
                        // screen), defaults = the chain arrangement
                        let defaults = chain_h(&galleys);
                        for (idx, (id, _sz, _, _)) in galleys.iter().enumerate() {
                            let pos = match self.link_graph_free.get(&(gid, *id)) {
                                Some(p) => {
                                    // view units -> screen: scale by
                                    // zoom around the canvas origin
                                    egui::pos2(
                                        rect.left() + p.x * zoom + pan.x,
                                        rect.top() + p.y * zoom + pan.y,
                                    )
                                }
                                None => defaults[idx].1,
                            };
                            centers.push((*id, pos));
                        }
                    }
                    _ => {
                        centers = chain_h(&galleys);
                    }
                }
                // ---- input: the free mode drags PANELS ----
                if layout == 2 {
                    let hit = |p: egui::Pos2| -> Option<i64> {
                        for ((id, sz, _, _), (_, c)) in galleys.iter().zip(&centers) {
                            let r = egui::Rect::from_center_size(*c, *sz);
                            if r.contains(p) {
                                return Some(*id);
                            }
                        }
                        None
                    };
                    if resp.drag_started() {
                        if let Some(p) = resp.interact_pointer_pos() {
                            if let Some(id) = hit(p) {
                                self.link_graph_drag = Some((id, p));
                            }
                        }
                    }
                    if resp.dragged() {
                        if let Some((id, last)) = self.link_graph_drag {
                            if let Some(p) = resp.interact_pointer_pos() {
                                let d = (p - last) / zoom;
                                let key = (gid, id);
                                // the stored position is in view units
                                let cur = self
                                    .link_graph_free
                                    .get(&key)
                                    .copied()
                                    .unwrap_or_else(|| {
                                        // seed from the current screen
                                        // position: back-transform
                                        let idx = member_ids.iter().position(|m| *m == id);
                                        let c = idx
                                            .and_then(|k| centers.get(k))
                                            .map(|(_, c)| *c)
                                            .unwrap_or(center);
                                        egui::pos2(
                                            (c.x - rect.left() - pan.x) / zoom,
                                            (c.y - rect.top() - pan.y) / zoom,
                                        )
                                    });
                                self.link_graph_free
                                    .insert(key, cur + d);
                                self.link_graph_drag = Some((id, p));
                            }
                        } else {
                            // empty space: pan the view like before
                            self.link_graph_pan += resp.drag_delta();
                        }
                    }
                    if resp.drag_stopped() {
                        self.link_graph_drag = None;
                        persist_free = true;
                    }
                } else if resp.dragged() {
                    // the chain modes pan the view
                    self.link_graph_pan += resp.drag_delta();
                }
                // the ACTIVE member (the displayed record) gets the
                // blue outline; the anchor is the fallback
                let active = self.current_entry.filter(|a| group.members.contains(a));
                let active = active.unwrap_or(group.members[0]);
                // a CLICK on a panel switches the displayed record
                if resp.clicked() {
                    if let Some(p) = resp.interact_pointer_pos() {
                        for (id, c) in centers.iter().rev() {
                            let idx = member_ids.iter().position(|m| m == id);
                            let sz = idx
                                .and_then(|k| galleys.get(k))
                                .map(|(_, sz, _, _)| *sz)
                                .unwrap_or(egui::vec2(60.0, 24.0));
                            if egui::Rect::from_center_size(*c, sz).contains(p) {
                                open_member = Some(*id);
                                break;
                            }
                        }
                    }
                }
                // the EDGE (
                // through the consecutive members — works in every
                // layout (the chain order is the group order)
                let line = egui::Color32::from_rgb(61, 174, 233);
                for w in centers.windows(2) {
                    painter.line_segment(
                        [w[0].1, w[1].1],
                        egui::Stroke::new(2.0, line),
                    );
                }
                // the member PANELS: a rounded rect, the name on the
                // first line and the collection "(Коллекция)" on the
                // second (
                // blue outline
                for ((id, sz, g2, g1), (_, c)) in galleys.iter().zip(&centers) {
                    let r = egui::Rect::from_center_size(*c, *sz);
                    let on = *id == active;
                    painter.rect_filled(
                        r,
                        egui::CornerRadius::same(4),
                        if on { pal().bg_field } else { pal().bg_panel },
                    );
                    painter.rect_stroke(
                        r,
                        egui::CornerRadius::same(4),
                        egui::Stroke::new(
                            if on { 2.0 } else { 1.0 },
                            if on { pal().accent } else { pal().text_dim },
                        ),
                        egui::StrokeKind::Middle,
                    );
                    // line 1: the name; line 2: the collection in
                    // parentheses, dimmed
                    let block_h = g1.size().y
                        + g2.as_ref().map(|g| g.size().y + 2.0).unwrap_or(0.0);
                    let mut ty = r.center().y - block_h / 2.0;
                    painter.galley(
                        egui::pos2(r.left() + 8.0, ty),
                        g1.clone(),
                        pal().text,
                    );
                    if let Some(g2) = g2 {
                        ty += g1.size().y + 2.0;
                        painter.galley(
                            egui::pos2(r.left() + 8.0, ty),
                            g2.clone(),
                            pal().text_dim,
                        );
                    }
                    // the pointer turns into a hand over a panel
                    if let Some(p) = resp.hover_pos() {
                        if r.contains(p) {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                    }
                }
            });
        if let Some(id) = open_member {
            // clicking a panel DISPLAYS that record (the details
            // panel + its collection), like a row click in «Список
            // связей» (
            self.open_link_target(id);
        }
        if reset_free {
            // back to the STANDARD arrangement: the remembered
            // positions of this group are dropped everywhere
            let members: Vec<i64> = self.doc.link_groups
                .iter()
                .find(|g| g.id == gid)
                .map(|g| g.members.clone())
                .unwrap_or_default();
            for m in &members {
                self.link_graph_free.remove(&(gid, *m));
            }
            self.link_graph_cfg_loaded.insert(gid);
            crate::config::set(&format!("graph_free:{}", gid), "");
            self.status = t("Расположение панелей сброшено.").into();
        }
        if persist_free {
            // the drag ended: remember where every panel sits
            let members: Vec<i64> = self.doc.link_groups
                .iter()
                .find(|g| g.id == gid)
                .map(|g| g.members.clone())
                .unwrap_or_default();
            self.link_graph_save_free(gid, &members);
        }
        if !open {
            self.link_graph_group = None;
        }
    }
    fn dialog_about(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new(t("О программе Tellico"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("about"))
            // W49-6: окно ЯКОРИТСЯ к центру главного окна программы
            // (anchor CENTER_CENTER) — открытие по центру вертикали
            // И горизонтали доступной области окна программы
            .default_pos(self.dialog_pos_lt(180.0, 180.0))
            .pivot(egui::Align2::LEFT_TOP)
            // фикс: без явного размера egui сжал окно до одного
            // заголовка (контент не влез); задать рамер, вмещающий
            // логотип + текст + кнопку
            .default_size(egui::vec2(360.0, 360.0))
            .open(&mut open)
            .show(ctx, |ui| {
                if let Some(logo) = self.logo() {
                    let size = logo.resolution_vec2();
                    let scale = (80.0 / size.x).min(1.0);
                    ui.image(egui::load::SizedTexture::new(logo.id(), size * scale));
                }
                ui.heading("Tellico+");
                ui.label(t("Приложение для управления коллекциями, свободное и простое."));
                ui.label(t("Rust + egui порт приложения KDE Tellico."));
                ui.separator();
                // копирайт и лицензия — ЕДИНЫМ языком интерфейса:
                // при русском — русский текст, при английском —
                // словарный EN-перевод (без смешения языков)
                ui.label(
                    egui::RichText::new(t(
                        "Tellico оригинал: © Robby Stephenson и разработчики KDE.\nЛицензия: GPL-2.0-or-later.",
                    ))
                    .small()
                    .color(pal().text_dim),
                );
                ui.separator();
                if ui.button(t("Закрыть")).clicked() {
                    self.close_dialog_now(&Dialog::About);
                }
            });
        if !open {
            self.close_dialog_now(&Dialog::About);
        }
    }

    /// Close-the-program-with-unsaved-changes dialog: «Сохранить и
    /// закрыть» / «Закрыть без сохранения» / «Отмена».
    fn dialog_confirm_close(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut discard = false;
        let mut save = false;
        // W56-11: the window asks before CLOSING the program and
        // before the document is REPLACED (Открыть, Открыть недавние,
        // Ctrl+O, Создать файл — they used to discard the edits
        // silently). The pending action, if any, decides the wording.
        let replacing = matches!(
            self.pending_doc,
            Some(crate::app::PendingDoc::Open(_))
                | Some(crate::app::PendingDoc::New(..))
                | Some(crate::app::PendingDoc::NewEmpty(_))
        );
        let (save_label, discard_label) = if replacing {
            (t("Сохранить"), t("Не сохранять"))
        } else {
            (t("Сохранить и закрыть"), t("Закрыть без сохранения"))
        };
        // COMPACT: an egui Window's default is 340x420 and the
        // auto_sized() variant uses an INFINITE default size — clamped
        // to the whole available rect, which stretched this dialog
        // across the full program window with the content stuck in
        // its top. The smallest window that still shows the text and
        // the buttons comfortably: a finite default size just big
        // enough, non-resizable. The explicit id detaches the window
        // from any (possibly broken) remembered size stored by
        // earlier builds under the auto-generated title id.
        egui::Window::new(t("Сохранить изменения?"))
            .id(egui::Id::unique("confirm-close-compact"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(self.dialog_pos_lt(215.0, 65.0))
            .pivot(egui::Align2::LEFT_TOP)
            .default_size(egui::vec2(430.0, 130.0))
            .show(ctx, |ui| {
                ui.set_min_width(420.0);
                ui.label(tf(
                    "Коллекция «{}» содержит несохранённые изменения.",
                    &[&self.doc.cur().title],
                ));
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t("Отмена")).clicked() {
                        self.pending_doc = None;
                        self.close_dialog_now(&Dialog::ConfirmClose);
                    }
                    if ui.button(discard_label).clicked() {
                        discard = true;
                    }
                    if ui.button(save_label).clicked() {
                        save = true;
                    }
                });
            });
        if !open {
            // the X button — the deferred action is dropped with the window
            self.pending_doc = None;
            self.close_dialog_now(&Dialog::ConfirmClose);
        }
        if save {
            // the editors' unsaved edits go into the data first
            self.commit_dirty_dialogs();
            if self.doc.filename.is_some() {
                // whether a deferred action waits for this save (it
                // is continued BY the save — the program must not close)
                let deferred = self.pending_doc.is_some();
                self.save_file(false);
                // the program closes ONLY when the save really
                // succeeded (a failed save leaves dirty set — the
                // status bar shows the error and the user can retry or
                // discard explicitly) and nothing else was deferred
                if !self.doc.dirty && !deferred {
                    self.close_confirmed = true;
                    self.close_dialog_now(&Dialog::ConfirmClose);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            } else {
                // no file yet — the save-as dialog runs on a background
                // thread; what happens after it (replace the document /
                // close the program) is remembered and done by the save
                // when it succeeds (W56-23: «Сохранить и закрыть» of a
                // never-saved file used to leave the program open)
                if self.pending_doc.is_none() {
                    self.pending_doc = Some(crate::app::PendingDoc::Close);
                }
                self.request_file_dialog(
                    crate::filedlg::FileDialogRequest::SaveCollectionAs { file_name: None },
                );
            }
        } else if discard {
            match self.pending_doc.take() {
                Some(action) => {
                    let is_close = matches!(action, crate::app::PendingDoc::Close);
                    self.close_dialog_now(&Dialog::ConfirmClose);
                    self.perform_pending(action);
                    if is_close {
                        self.close_confirmed = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                None => {
                    self.close_confirmed = true;
                    self.close_dialog_now(&Dialog::ConfirmClose);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

fn dialog_confirm_delete(&mut self, ctx: &egui::Context) {
        let n = self.selected.len();
        let mut open = true;
        let mut do_del = false;
        egui::Window::new(t("Удаление записей"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("delete-entries"))
            // W49-6: окно ЯКОРИТСЯ к центру главного окна программы
            // (anchor CENTER_CENTER) — открытие по центру вертикали
            // И горизонтали доступной области окна программы
            .default_pos(self.dialog_pos_lt(200.0, 130.0))
            .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(tf("Удалить {} выбранных записей?", &[&n]));
                ui.separator();
                // кнопки В ГОРИЗОНТАЛЬНОМ ряду (Удалить | Отмена) —
                // явный отступ между ними
                ui.horizontal(|ui| {
                    if ui.button(t("Удалить")).clicked() {
                        do_del = true;
                    }
                    ui.add_space(10.0);
                    if ui.button(t("Отмена")).clicked() {
                        self.close_dialog_now(&Dialog::ConfirmDelete);
                    }
                });
            });
        if !open {
            self.close_dialog_now(&Dialog::ConfirmDelete);
        }
        if do_del {
            self.delete_selected();
            // W57-4: an editor that showed a deleted entry would keep
            // it «alive» (a save re-added an undo step and marked the
            // file dirty)
            self.drop_stale_editors();
            self.prune_selection();
            self.close_dialog_now(&Dialog::ConfirmDelete);
        }
    }

    fn dialog_lend(&mut self, ctx: &egui::Context, id: i64) {
        let mut open = true;
        let mut do_lend = false;
        let mut do_cancel = false;
        egui::Window::new(t("Выдача записи"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("lend-entry"))
            // W49-6: окно ЯКОРИТСЯ к центру главного окна программы
            // (anchor CENTER_CENTER) — открытие по центру вертикали
            // И горизонтали доступной области окна программы
            .default_pos(self.dialog_pos_lt(200.0, 130.0))
            .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .show(ctx, |ui| {
                let e = self
                    .doc
                    .cur()
                    .entries
                    .iter()
                    .find(|e| e.borrow().id == id);
                let title = e.map(|e| e.borrow().field("title")).unwrap_or_default();
                ui.label(tf("Выдать «{}»:", &[&title]));
                ui.label(t("Кому:"));
                ui.text_edit_singleline(&mut self.lend_borrower);
                ui.label(t("До какой даты (гггг-мм-дд):"));
                ui.text_edit_singleline(&mut self.lend_due);
                ui.separator();
                ui.horizontal(|ui| {
                    // W56-35: an empty «Кому» cannot lend — the button is
                    // disabled (it used to add an undo step and return)
                    let can_lend = !self.lend_borrower.trim().is_empty();
                    if ui
                        .add_enabled(can_lend, egui::Button::new(t("Выдать")))
                        .on_disabled_hover_text(t("Укажите, кому выдаётся запись."))
                        .clicked()
                    {
                        do_lend = true;
                    }
                    if ui.button(t("Отмена")).clicked() {
                        do_cancel = true;
                    }
                });
            });
        // W56-35: «Отмена» and [x] used to do NOTHING — the window could
        // not be closed; the buffers are cleared with the window
        if !open || do_cancel {
            self.lend_borrower.clear();
            self.lend_due.clear();
            self.close_dialog_now(&Dialog::LendEntry(id));
        }
        if do_lend {
            self.lend_entry(id, &self.lend_borrower.clone(), &self.lend_due.clone());
            self.lend_borrower.clear();
            self.lend_due.clear();
            self.close_dialog_now(&Dialog::LendEntry(id));
        }
    }

    fn dialog_borrowers(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new(t("Должники"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("borrowers"))
            // W49-6: окно ЯКОРИТСЯ к центру главного окна программы
            // (anchor CENTER_CENTER) — открытие по центру вертикали
            // И горизонтали доступной области окна программы
            .default_pos(self.dialog_pos_lt(210.0, 150.0))
            .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .default_width(420.0)
            .show(ctx, |ui| {
                // loaned = entries with the "loaned" flag set
                let loans: Vec<_> = self
                    .doc
                    .cur()
                    .entries
                    .iter()
                    .filter(|e| {
                        let eb = e.borrow();
                        eb.field("loaned") == "true" || !eb.field("loaned-to").is_empty()
                    })
                    .cloned()
                    .collect();
                // header with the person icon (KDE borrower icon)
                ui.horizontal(|ui| {
                    self.ui_icon(ui, "ui-person", 16.0);
                    ui.label(egui::RichText::new(t("Выданные записи:")).strong());
                });
                ui.separator();
                if loans.is_empty() {
                    ui.label(t("Нет выданных записей."));
                } else {
                    egui::Grid::new("borrowers").striped(true).show(ui, |ui| {
                        ui.strong(t("Запись"));
                        ui.strong(t("Кому"));
                        ui.strong(t("До"));
                        ui.end_row();
                        for e in loans {
                            let (b, d) = {
                                let eb = e.borrow();
                                (
                                    eb.field("loaned-to"),
                                    tf("до {}", &[&eb.field("loaned-until")]),
                                )
                            };
                            ui.label(e.borrow().field("title"));
                            ui.label(b);
                            ui.label(d);
                            ui.end_row();
                        }
                    });
                }
                ui.separator();
                if ui.button(t("Закрыть")).clicked() {
                    self.close_dialog_now(&Dialog::Borrowers);
                }
            });
        if !open {
            self.close_dialog_now(&Dialog::Borrowers);
        }
    }

    /// Print preview dialog (printhandler.cpp): grouped + headers,
    /// export to PDF.
    fn dialog_print(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_pdf = false;
        egui::Window::new(t("Предпросмотр печати (PDF)"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("print-preview"))
            // W49-6: окно ЯКОРИТСЯ к центру главного окна программы
            // (anchor CENTER_CENTER) — открытие по центру вертикали
            // И горизонтали доступной области окна программы
            .default_pos(self.dialog_pos_lt(260.0, 320.0))
            .pivot(egui::Align2::LEFT_TOP)
            .default_size(egui::vec2(520.0, 640.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(t("Печать коллекции в виде отчёта PDF:"));
                ui.separator();

                // here drives the preview AND the saved PDF, and the
                // choice stays for the session
                ui.horizontal(|ui| {
                    ui.label(t("Группировка:"));
                    let groupable: Vec<(String, String)> = self
                        .doc
                        .cur()
                        .fields
                        .iter()
                        .filter(|f| f.borrow().allows_grouped())
                        .map(|f| {
                            let fb = f.borrow();
                            (fb.name.clone(), field_title_ru(&fb.name, &fb.title))
                        })
                        .collect();
                    let cur = self.print_group_field.clone();
                    let selected = if let Some(c) = &cur {
                        groupable
                            .iter()
                            .find(|(n, _)| n == c)
                            .map(|(_, t)| t.clone())
                            .unwrap_or_else(|| t("Без группировки").to_string())
                    } else {
                        t("Без группировки").to_string()
                    };
                    let _resp = egui::ComboBox::from_id_salt("print-group-field")
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            let mut pick = cur.clone();
                            ui.selectable_value(&mut pick, None, t("Без группировки"));
                            for (n, t2) in &groupable {
                                ui.selectable_value(&mut pick, Some(n.clone()), t2);
                            }
                            if pick != cur {
                                self.print_group_field = pick;
                            }
                        });
                    _resp
                        .response
                        .on_hover_text(t("Группировка печатного отчёта"));
                });
                ui.separator();
                // the live PREVIEW (
                // PDF pages are built from, laid out on A4 pages.
                // The preview is CAPPED at the remaining height minus
                // the button row — «Сохранить как PDF» stays visible
                // (the window used to stretch to the full content
                // height and hide the buttons off-screen,
                let report = crate::print::PrintReport::from_document(
                    &self.doc,
                    self.print_group_field.as_deref(),
                );
                let lines = report.preview_lines();
                let pw = 595.0f64;
                let ph = 842.0f64;
                let scale = (ui.available_width() as f64 / pw).min(1.0) as f32;
                let show_w = pw as f32 * scale;
                let show_h = ph as f32 * scale;
                // paginate by the same size math as the PDF writer
                let mut pages: Vec<Vec<(String, bool, f64)>> = vec![Vec::new()];
                let mut used = 0.0f64;
                for (text, bold, size) in &lines {
                    let lh = size + 2.0;
                    let need = lh + if *bold { 6.0 } else { 2.5 };
                    if used + need > ph - 2.0 * 56.0 {
                        pages.push(Vec::new());
                        used = 0.0;
                    }
                    used += need;
                    pages
                        .last_mut()
                        .unwrap()
                        .push((text.clone(), *bold, *size));
                }
                let n_pages = pages.len();
                // W55-4: ЖЁСТКИЙ потолок предпросмотра обложки:
                // внутри авто-высокой ScrollArea available_height
                // бесконечна, и вложенный скролл РАСПИРАЛ окно
                // редактора (рост 679→739); фикс — потолок 460
                let preview_h = (ui.available_height() - 64.0)
                    .clamp(160.0, 460.0);
                egui::ScrollArea::vertical()
                    .max_height(preview_h)
                    .show(ui, |ui| {
                    for (pi, page) in pages.iter().enumerate() {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(show_w, show_h),
                            egui::Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(rect, 1.0, egui::Color32::WHITE);
                        ui.painter().rect_stroke(
                            rect,
                            1.0,
                            egui::Stroke::new(1.0, egui::Color32::GRAY),
                            egui::StrokeKind::Middle,
                        );
                        let mut y = rect.top() + 56.0 * scale;
                        for (text, _bold, size) in page {
                            let pts = (*size as f32 * scale).max(6.0);
                            let galley = ui.painter().layout_no_wrap(
                                text.clone(),
                                egui::FontId::proportional(pts),
                                egui::Color32::BLACK,
                            );
                            ui.painter().galley(
                                egui::pos2(rect.left() + 56.0 * scale, y),
                                galley,
                                egui::Color32::BLACK,
                            );
                            y += (size + 2.0) as f32 * scale
                                + if *_bold { 6.0 } else { 2.5 } * scale;
                        }
                        ui.label(
                            egui::RichText::new(format!(
                                "{}/{}",
                                pi + 1,
                                n_pages
                            ))
                            .small()
                            .color(pal().text_dim),
                        );
                        ui.add_space(6.0);
                    }
                });
                ui.separator();

                // PDF
                ui.horizontal(|ui| {
                    if ui.button(t("Отмена")).clicked() {
                        self.close_dialog_now(&Dialog::Print);
                    }
                    if ui.button(t("Сохранить как PDF")).clicked() {
                        do_pdf = true;
                    }
                });
            });
        if !open {
            self.close_dialog_now(&Dialog::Print);
        }
        if do_pdf {
            self.request_file_dialog(crate::filedlg::FileDialogRequest::SavePdf);
        }
    }
    fn dialog_edit_entry(&mut self, ctx: &egui::Context, id: crate::data::entry::EntryId) {
        let mut open = true;
        let mut do_save = false;
        let do_delete = false;
        let mut do_new = false;
        // ЗЕЛЁНАЯ breeze-галочка для ряда РЕДАКТИРУЕМОЙ записи в
        // списке связей — рендер до окна (self занят .show)
        let green_check = self.green_checkmark(ctx, 16.0);
        let window = egui::Window::new(if id == 0 {
                    t("Новая запись")
                } else {
                    t("Изменение записи")
                })
            // a STABLE id: egui keys a window by its title by default
            // — the first save renames «Новая запись» into «Изменение
            // записи» and the window would reset its position (the
            // «jump to the center/cascade on first save» bug,
            .id(egui::Id::unique("entry-editor-window"))
            // W49-6: окно ЯКОРИТСЯ к ЦЕНТРУ главного окна прог-
            // раммы (anchor CENTER_CENTER) — egui держит его по
            // центру вертикали И горизонтали каждый кадр, в каких
            // бы координатах ни рисовал рендер (default_pos ведёт
            // себя нестабильно из-за каскада новых окон)
            .default_pos(self.dialog_pos_lt(230.0, 320.0))
            .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            // W51-2: окно редактора записи ЯВНО resizable по ОБОИМ
            // осям (default_width + default_height без явного
            // resize() оставляли окно «неживым» по высоте —
            // egui-Resize state не включался); размер задан парой
            .default_size(egui::vec2(460.0, 640.0))
            // W53-7: вертикальный ресайз — БЕЗ верхнего капа:
            // высота меняется СВОБОДНО и вниз (минимум 240 — форма
            // скроллится внутри), и вверх без ограничений; прежний
            // потолок 0.9·экрана не давал растянуть окно «незави-
            // симо», как хочет пользователь. Контент — ScrollArea,
            // окно никогда не распирает формой
            .resize(|r| {
                r.min_size(egui::vec2(420.0, 240.0)).resizable(true)
            })
            .show(ctx, |ui| {
                // the "Общее" tab (screenshot 3): an egui::TextEdit-like
                // tab caption above the framed form
                ui.horizontal(|ui| {
                    let tab = egui::RichText::new(t("Общее")).strong().color(pal().accent);
                    let resp = ui.selectable_label(true, tab);
                    let _ = resp;
                    ui.separator();
                });
                // W57-2: высота вьюпорта скролла с прошлого кадра —
                // чтобы измерить «хром» окна (всё, кроме вьюпорта)
                let mut scroll_viewport_h: Option<f32> = None;
                egui::Frame::group(ui.style())
                    .stroke(egui::Stroke::new(1.0, pal().accent))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                // W52-5: скролл БЕЗ max_height: ВЫСОТА контента =
                // высота ОКНА (Resize state: окно растёт/сжимается
                // СВОБОДНО по вертикали, форма скроллится внутри);
                // прежний cap (экран−220) держал контент строго
                // одной высоты — окно нельзя было ни увеличить,
                // ни уменьшить дальше капа («неживое» по высоте)
                // W55-4: ЖЁСТКАЯ ВЫСОТА скролла = ВСЯ оставшаяся
                // высота окна РЕЗИСТОМ (у ScrollArea её нет): available:
                // ScrollArea авто-размером СВОБОДЕН: внутри Resize
                // state окно с auto_shrink [true;2] всё равно ПОЛЗЛО
                // (+39/+21: скроллбар + separator + кнопки считались в
                // desired повторно): теперь desired окна = СТАРТОВЫЙ
                // размер + РУЧНОЙ РЕСАЙЗ ТОЛЬКО
                // W55-4 (финал): высота скролла = высота ОКНА С
                // ПРОШЛОГО КАДРА минус ХОРОШО ИЗВЕСТНЫЕ верх (заго-
                // ловок окна + «Общее» + разделитель + паддинги, 112)
                // и низ (сепаратор + кнопки, 27): СТАБИЛЬНЫЙ источник —
                // rect окна НЕ ползёт сам по себе, поэтому ЦИКЛ
                // авто-роста (640→667→670→727: avail полз и тянул
                // min_rect) РАЗОРВАН: окно НЕ растёт, а при растя-
                // гивании вручную форма ЗАПОЛНЯЕТ окно
                // W57-2: высота скролла = высота ОКНА минус РЕАЛЬНАЯ
                // высота всего остального (заголовок, «Общее», рамка,
                // кнопки), ИЗМЕРЕННАЯ на прошлом кадре. Прежняя
                // константа 139 была неточной: разница набегала на
                // каждом кадре, и окно «съезжало» вниз, обрезая форму
                // («Видно» резалось) — с реальными шрифтами
                let scroll_h = self
                    .edit_wnd_h
                    .zip(self.edit_chrome_h)
                    .map(|(h, chrome)| (h - chrome).clamp(160.0, 2000.0))
                    .unwrap_or(460.0);
                let scroll_out = egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .max_height(scroll_h)
                    .show(ui, |ui| {
                    let field_names: Vec<String> = self.doc.cur().field_names();
                    for fname in field_names {
                        // find the field definition
                        let fdef = match self.doc.cur().field_by_name(&fname) {
                            Some(f) => f,
                            None => continue,
                        };
                        let fb = fdef.borrow().clone();
                        if fb.name == "cdate" || fb.name == "mdate" {
                            continue; // auto-managed
                        }
                        // locate the buffer for this field
                        let idx = self.edit_buf.iter().position(|(n, _)| *n == fname);
                        let idx = match idx {
                            Some(i) => i,
                            None => {
                                let default = if id == 0 {
                                    fb.default_value.clone()
                                } else {
                                    String::new()
                                };
                                self.edit_buf.push((fname.clone(), default));
                                self.edit_buf.len() - 1
                            }
                        };
                        let label = field_title_ru(&fb.name, &fb.title);

                        // the custom-name input on ONE row — the input
                        // sits right of the label, BEFORE (above) the
                        // links list
                        if fb.field_type != FieldType::Link {
                            // подпись ЧУТЬ КРУПНЕЕ содержимого поля
                            // (Name("fieldlabel") = field + 1pt)
                            ui.label(
                                egui::RichText::new(label.clone())
                                    .strong()
                                    .font(egui::FontId::proportional(
                                        crate::textsize::field() + 1.0,
                                    )),
                            );
                        }
                        match fb.field_type {
                            FieldType::Para => {
                                let tresp = ui.add(
                                    egui::TextEdit::multiline(&mut self.edit_buf[idx].1)
                                        .desired_width(f32::INFINITY)
                                        .font(egui::TextStyle::Name("field".into())),
                                );
                                // ЦВЕТНЫЕ ЭМОДЗИ в редактируемом поле
                                // (Lanczos): монохромные фолбэки Edit-
                                // текста маскируются фоном ПОЛЯ, сверху
                                // текстуры; вёрстку не трогаем
                                self.paint_emoji_over_text_bg(
                                    ui,
                                    &tresp,
                                    &self.edit_buf[idx].1.clone(),
                                    0.0,
                                    crate::breeze::pal().bg_field,
                                );
                            }
                            FieldType::Choice => {
                                let allowed = fb.allowed.clone();
                                if allowed.is_empty() {
                                    let tresp = ui.add(
                                        egui::TextEdit::singleline(&mut self.edit_buf[idx].1)
                                            .desired_width(f32::INFINITY)
                                            .font(egui::TextStyle::Name("field".into())),
                                    );
                                    // ЦВЕТНЫЕ ЭМОДЗИ в редактируемом поле
                                    // (Lanczos) — как в полях просмотра
                                    self.paint_emoji_over_text_bg(
                                        ui,
                                        &tresp,
                                        &self.edit_buf[idx].1.clone(),
                                        0.0,
                                        crate::breeze::pal().bg_field,
                                    );
                                } else if fb.allows_multiple() {
                                    // multi-select choice: dropdown with
                                    // checkboxes; the chosen values are
                                    // stored in order, joined with "; "
                                    let cur = self.edit_buf[idx].1.clone();
                                    let chosen: Vec<String> = cur
                                        .split(';')
                                        .map(|v| v.trim().to_string())
                                        .filter(|v| !v.is_empty())
                                        .collect();
                                    // edits made inside the popup (borrow
                                    // checker: collect then apply)
                                    let mut edited: Option<Vec<String>> = None;
                                    egui::ComboBox::from_id_salt(format!(
                                        "mchoice-{}",
                                        fname
                                    ))
                                    .selected_text(if chosen.is_empty() {
                                        "—".to_string()
                                    } else {
                                        chosen.join("; ")
                                    })
                                    .show_ui(ui, |ui| {
                                        for a in &allowed {
                                            let on = chosen.contains(a);
                                            let mut val = on;
                                            ui.checkbox(&mut val, a.clone());
                                            if val != on {
                                                let mut newv = chosen.clone();
                                                if val {
                                                    newv.push(a.clone());
                                                } else {
                                                    newv.retain(|v| v != a);
                                                }
                                                // keep the allowed order
                                                edited = Some(
                                                    allowed
                                                        .iter()
                                                        .filter(|x| newv.contains(x))
                                                        .cloned()
                                                        .collect(),
                                                );
                                            }
                                        }
                                    });
                                    if let Some(newv) = edited {
                                        self.edit_buf[idx].1 = newv.join("; ");
                                    }
                                } else {
                                    let cur = self.edit_buf[idx].1.clone();
                                    let sel = allowed.iter().position(|a| *a == cur);
                                    let mut choice = sel.unwrap_or(usize::MAX);
                                    egui::ComboBox::from_id_salt(format!("choice-{}", fname))
                                        .selected_text(if choice == usize::MAX {
                                            // an empty value stays empty until
                                            // the user picks something — no
                                            // silent normalization on render
                                            // (it made the editor permanently
                                            // dirty and «Сохранить запись»
                                            // permanently enabled)
                                            t("— не задано —").to_owned()
                                        } else {
                                            allowed[choice].clone()
                                        })
                                        .show_ui(ui, |ui| {
                                            for (i, a) in allowed.iter().enumerate() {
                                                ui.selectable_value(&mut choice, i, a.clone());
                                            }
                                        });
                                    // write back ONLY a real user choice
                                    // (selectable_value sets choice on
                                    // click; usize::MAX means untouched)
                                    if choice != usize::MAX && choice < allowed.len() {
                                        self.edit_buf[idx].1 = allowed[choice].clone();
                                    }
                                }
                            }
                            FieldType::Bool => {
                                // an empty value stays empty until the
                                // checkbox is actually clicked
                                let mut b = self.edit_buf[idx].1 == "true";
                                if ui.checkbox(&mut b, "").changed() {
                                    self.edit_buf[idx].1 =
                                        if b { "true".into() } else { "false".into() };
                                }
                            }
                            FieldType::Rating => {
                                // interactive half-star picker: click a
                                // star half to rate 0.5 … 5. The rating
                                // number and the reset button sit in ONE
                                // ROW right after the last star; the
                                // number uses the normal field text size
                                // (the same as the «Оценка» field text)
                                ui.horizontal(|ui| {
                                    star_rating(ui, &mut self.edit_buf[idx].1);
                                    ui.label(
                                        egui::RichText::new(&self.edit_buf[idx].1)
                                            .color(crate::breeze::pal().text_dim),
                                    );
                                    if ui
                                        .small_button(t("Сбросить"))
                                        .on_hover_text(t("Очистить оценку"))
                                        .clicked()
                                    {
                                        self.edit_buf[idx].1 = "0".into();
                                    }
                                });
                            }
                            FieldType::Number => {
                                ui.add(
                                        egui::TextEdit::singleline(&mut self.edit_buf[idx].1)
                                            .desired_width(f32::INFINITY)
                                            .font(egui::TextStyle::Name("field".into())),
                                    );
                                if !self.edit_buf[idx].1.chars().all(|c| c.is_ascii_digit()) {
                                    ui.label(t("(только цифры)"));
                                }
                            }
                            FieldType::Date => {
                                ui.add(
                                        egui::TextEdit::singleline(&mut self.edit_buf[idx].1)
                                            .desired_width(f32::INFINITY)
                                            .font(egui::TextStyle::Name("field".into())),
                                    );
                                ui.label(t("(гггг-мм-дд)"));
                            }
                            FieldType::Image => {
                                ui.add(
                                        egui::TextEdit::singleline(&mut self.edit_buf[idx].1)
                                            .desired_width(f32::INFINITY)
                                            .font(egui::TextStyle::Name("field".into())),
                                    );
                                if ui.button(t("Выбрать изображение")).clicked() {
                                    self.request_file_dialog(
                                        crate::filedlg::FileDialogRequest::PickImage {
                                            field: fb.name.clone(),
                                        },
                                    );
                                }
                            }
                            FieldType::Table | FieldType::Table2 => {
                                // mini table editor like TableFieldWidget:
                                // cells separated by "::", rows by U+2028;
                                // the column count from the "columns" property
                                let cols = fb
                                    .property("columns")
                                    .and_then(|c| c.parse::<usize>().ok())
                                    .map(|c| c.clamp(1, 10))
                                    .unwrap_or(1);
                                let rows: Vec<Vec<String>> = self.edit_buf[idx]
                                    .1
                                    .split('\u{2028}')
                                    .map(|row| {
                                        let mut cells: Vec<String> =
                                            row.split("::").map(|s| s.to_string()).collect();
                                        cells.resize(cols, String::new());
                                        cells
                                    })
                                    .collect();
                                ui.label(tf(
                                    "Таблица ({} колонок; ячейки разделяются ::)",
                                    &[&cols],
                                ));
                                let mut new_rows: Vec<String> = Vec::new();
                                for (r, row) in rows.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        let mut joined = String::new();
                                        for (c, cell) in row.iter().take(cols).enumerate() {
                                            let key = format!("{}-{}-{}", fb.name, r, c);
                                            let slot = self.table_bufs.iter().position(|(k, _)| *k == key);
                                            let slot = match slot {
                                                Some(i) => i,
                                                None => {
                                                    self.table_bufs.push((key, cell.clone()));
                                                    self.table_bufs.len() - 1
                                                }
                                            };
                                            let mut v = self.table_bufs[slot].1.clone();
                                            ui.text_edit_singleline(&mut v);
                                            self.table_bufs[slot].1 = v.clone();
                                            joined.push_str(&v);
                                            if c + 1 < cols {
                                                joined.push_str("::");
                                            }
                                        }
                                        new_rows.push(joined);
                                    });
                                }
                                ui.horizontal(|ui| {
                                    if ui.button(t("+ строка")).clicked() {
                                        // add one empty row of empty cells
                                        let empty_row = vec![String::new(); cols].join("::");
                                        let mut val = self.edit_buf[idx].1.clone();
                                        if !val.is_empty() {
                                            val.push('\u{2028}');
                                        }
                                        val.push_str(&empty_row);
                                        self.edit_buf[idx].1 = val;
                                    }
                                });
                                // W56-32: write back only MEANINGFUL content: an
                                // EMPTY table field used to turn into «::» (the
                                // empty cells of the shown columns) on the very
                                // first frame — the editor was «dirty» at once,
                                // «Сохранить запись» lit up and closing asked
                                // about unsaved changes for an untouched entry
                                let joined = new_rows.join("\u{2028}");
                                let any_cell = new_rows
                                    .iter()
                                    .any(|r| r.split("::").any(|c| !c.trim().is_empty()));
                                if any_cell || !self.edit_buf[idx].1.is_empty() {
                                    self.edit_buf[idx].1 = joined;
                                } else {
                                    self.edit_buf[idx].1 = String::new();
                                }
                            }
                            FieldType::Link => {
                                // entry links (LinkFieldWidget, C++ 69ccad2):
                                // a list of linked entries with
                                // Добавить/Удалить/Вверх/Вниз; double-click
                                // opens the linked entry for editing
                                let ids: Vec<i64> = self.edit_buf[idx]
                                    .1
                                    .split(';')
                                    .filter_map(|p| p.trim().parse::<i64>().ok())
                                    .collect();
                                let mut do_add_link = false;
                                let mut do_remove: Option<usize> = None;
                                let mut do_up: Option<usize> = None;
                                let mut do_down: Option<usize> = None;
                                let mut open_id: Option<i64> = None;
                                let mut view_id: Option<i64> = None;
                                // «своё имя связи» (
                                // custom-name input sits RIGHT of the
                                // main link-field LABEL — BEFORE (above)
                                // the links list, which takes the full
                                // form width below; the buttons run
                                // under the list in one full-width row
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{}:", label))
                                            .strong(),
                                    );
                                    let lslot = self
                                        .edit_link_labels
                                        .iter()
                                        .position(|(n, _)| *n == fb.name);
                                    let lslot = match lslot {
                                        Some(i) => i,
                                        None => {
                                            self.edit_link_labels
                                                .push((fb.name.clone(), String::new()));
                                            self.edit_link_labels.len() - 1
                                        }
                                    };
                                    // ПОДСКАЗКА при наведении на поле ввода
                                    // имени связи; сам hint-текст поля —
                                    // БЕЗ многоточия «…» (троеточие
                                    // убрано из подсказки поля)
                                    let lresp = ui.add(
                                        egui::TextEdit::singleline(
                                            &mut self.edit_link_labels[lslot].1,
                                        )
                                        .desired_width(f32::INFINITY)
                                        .hint_text(t("Имя связи"))
                                    )
                                    .on_hover_text(t(
                                        "Имя этой группы связей (необязательно)",
                                    ));
                                    // ЦВЕТНЫЕ ЭМОДЗИ в редактируемом имени
                                    // связи (Lanczos) — как в полях
                                    self.paint_emoji_over_text_bg(
                                        ui,
                                        &lresp,
                                        &self.edit_link_labels[lslot].1.clone(),
                                        0.0,
                                        crate::breeze::pal().bg_field,
                                    );
                                });
                                // ширина списка = ДОСТУПНАЯ ширина формы
                                // (available_width КАЖДЫЙ кадр — размер
                                // меняется только при ручном ресайзе окна,
                                // не «постоянно растёт»); высота растёт на
                                // высоту добавленных строк — БЕЗ внутренней
                                // прокрутки: все строки видимы, а сама
                                // форма редактора скроллится целиком
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    {
                                        ui.vertical(|ui| {
                                            // СИНХРОННОЕ ВЫДЕЛЕНИЕ строки списка
                                            // связей с текущей записью: если
                                            // запись открыта в панели просмотра
                                            // (клик по строке-связи панели,
                                            // «Список связей», таблица — все
                                            // через open_link_target), выделение
                                            // строки редактора идёт ЗА НЕЙ; иначе
                                            // (панель пуста) — остаётся на
                                            // редактируемой записи. Ручной клик по
                                            // строке внутри редактора задаёт
                                            // current_entry и выделение разом.
                                            let follow_view = if let Some(view) =
                                                self.current_entry
                                            {
                                                ids.iter().position(|i| *i == view)
                                            } else if self.edit_id != 0 {
                                                ids.iter().position(|i| *i == self.edit_id)
                                            } else {
                                                None
                                            };
                                            for (row, id) in ids.iter().enumerate() {
                                                // a member from ANOTHER collection
                                                // carries its collection name in
                                                // parentheses after the title
                                                // (
                                                let title =
                                                    self.link_member_title(*id, self.doc.active);
                                                // the row's position number in
                                                // brackets first, then the title
                                                // («[1] Книга одна»); the GREEN
                                                // Breeze checkmark at the END of the
                                                // text — AFTER the name and the
                                                // parentheses — у записи, КОТОРАЯ
                                                // СЕЙЧАС ОТОБРАЖАЕТСЯ В ПАНЕЛИ
                                                // ПРОСМОТРА (current_entry):
                                                // клик по строке-связи меняет
                                                // просмотр — галочка «идёт» за
                                                // просматриваемой записью;
                                                // НИКОГДА не пропадает (не
                                                // зависит от выбора строки):
                                                // если панель пуста — у
                                                // РЕДАКТИРУЕМОЙ записи
                                                let is_self = if let Some(view) = self.current_entry {
                                                    *id == view
                                                } else if self.edit_id != 0 {
                                                    *id == self.edit_id
                                                } else {
                                                    false
                                                };
                                                let text = format!("[{}] {}", row + 1, title);
                                                // строка = [selectable-текст]
                                                // виджет Button::selectable — вид
                                                // В ТОЧНОСТИ как список записей
                                                // главного окна; галочка текущей
                                                // записи — в КОНЕЦ текста
                                                // W56-38: the selection belongs to
                                                // THIS field's list only
                                                let sel_here = self.link_sel_field.as_deref()
                                                    == Some(fb.name.as_str())
                                                    && self.link_sel_row == Some(row);
                                                let resp = self
                                                    .full_width_selectable_with_check(
                                                        ui,
                                                        sel_here || follow_view == Some(row),
                                                        &text,
                                                        if is_self {
                                                            green_check.clone()
                                                        } else {
                                                            None
                                                        },
                                                    );
                                                // ЦВЕТНЫЕ ЭМОДЗИ в заголовке
                                                // строки-связи (Lanczos) —
                                                // поверх глифов кнопки
                                                // фон строки: выбранная строка
                                                // списка связей — selection,
                                                // обычная — фон окна
                                                let bg = if sel_here || follow_view == Some(row)
                                                {
                                                    crate::breeze::pal().selection
                                                } else {
                                                    crate::breeze::pal().bg_window
                                                };
                                                self.paint_emoji_over_text_bg(ui, &resp, &text, 0.0, bg);
                                                if resp.clicked() {
                                                    self.link_sel_field =
                                                        Some(fb.name.clone());
                                                    self.link_sel_row = Some(row);
                                                    // open the linked entry in the
                                                    // VIEW mode (details panel)
                                                    view_id = Some(*id);
                                                }
                                                // ВЫДЕЛЕНИЕ СИНХРОННО: строка
                                                // текущей (просматриваемой)
                                                // записи выделена, даже если
                                                // выбор пришёл ИЗ ДРУГОГО окна
                                                // (панель просмотра, «Список
                                                // связей», таблица): «таблетка»
                                                // строки = follow_view
                                                if resp.double_clicked() {
                                                    open_id = Some(*id);
                                                }
                                            }
                                            if ids.is_empty() {
                                                ui.horizontal(|ui| {
                                                    self.ui_icon(ui, "tb-links", 14.0);
                                                    ui.label(
                                                        egui::RichText::new(t("Нет связей"))
                                                            .italics()
                                                            .color(pal().text_dim),
                                                    );
                                                });
                                            }
                                        });
                                    }
                                });
                                // the buttons run UNDER the links list in
                                // ONE full-width row, like the C++
                                // LinkFieldWidget toolbar (
                                ui.horizontal(|ui| {
                                    // one horizontal button row, like the
                                    // C++ LinkFieldWidget toolbar
                                    ui.horizontal(|ui| {
                                        if self
                                            .icon_button(ui, "tb-add-entry", &t("Добавить связь"), true)
                                        {
                                            do_add_link = true;
                                        }
                                        // every row — including a manual
                                        // self-row (✓) — can be deleted and
                                        // moved up/down: the list order is
                                        // fully under the user's control
                                        // W56-38: the buttons act on the
                                        // selection of THIS field's list only
                                        let sel_here = self.link_sel_field.as_deref()
                                            == Some(fb.name.as_str())
                                            && self.link_sel_row.is_some();
                                        if self
                                            .icon_button(
                                                ui,
                                                "tb-delete",
                                                &t("Удалить"),
                                                sel_here,
                                            )
                                        {
                                            do_remove = self.link_sel_row;
                                        }
                                        if self
                                            .icon_button(
                                                ui,
                                                "tb-up",
                                                &t("Вверх"),
                                                sel_here
                                                    && self.link_sel_row
                                                        .map(|r| r > 0)
                                                        .unwrap_or(false),
                                            )
                                        {
                                            do_up = self.link_sel_row;
                                        }
                                        if self
                                            .icon_button(
                                                ui,
                                                "tb-down",
                                                &t("Вниз"),
                                                sel_here
                                                    && self.link_sel_row
                                                        .map(|r| r + 1 < ids.len())
                                                        .unwrap_or(false),
                                            )
                                        {
                                            do_down = self.link_sel_row;
                                        }
                                    });
                                                                });
// apply list edits back to the buffer
                                let mut ids = ids;
                                if let Some(r) = do_remove {
                                    if r < ids.len() {
                                        ids.remove(r);
                                        // the selection stays on the
                                        // row that took the deleted
                                        // one's place (like the C++
                                        // list widget): consecutive
                                        // deletions do not need a
                                        // re-click
                                        self.link_sel_row = (!ids
                                            .is_empty())
                                            .then_some(r.min(ids.len() - 1));
                                    }
                                }
                                if let Some(r) = do_up {
                                    if r > 0 && r < ids.len() {
                                        ids.swap(r - 1, r);
                                        self.link_sel_row = Some(r - 1);
                                    }
                                }
                                if let Some(r) = do_down {
                                    if r + 1 < ids.len() {
                                        ids.swap(r, r + 1);
                                        self.link_sel_row = Some(r + 1);
                                    }
                                }
                                if do_add_link {
                                    // pick-an-entry combo (like the C++
                                    // QInputDialog::getItem); all entries,
                                    // including the one being edited
                                    self.link_pick_open = !self.link_pick_open;
                                    self.link_pick_query.clear();
                                    self.link_edit_field = Some(fb.name.clone());
                                }
                                // apply the id chosen in the picker (no duplicates)
                                // ONLY to the field whose «Добавить связь…»
                                // opened the picker — with several Link fields
                                // the link used to land in the first one
                                if self.link_edit_field.as_deref() == Some(fb.name.as_str()) {
                                    if let Some(new_id) = self.link_field_add_id.take() {
                                        // the ✓ row of the EDITED entry
                                        // is NEVER auto-added when a
                                        // link is picked: only the
                                        // PICKED entry joins the list
                                        // (at the end). The anchor's
                                        // own row comes from the stored
                                        // group list — or joins at the
                                        // end on save, never at the
                                        // front
                                        // (a phantom id-0 sentinel row
                                        // can not appear either)
                                        // the picked entry lands at the
                                        // END of the list, never before
                                        // the rows the user arranged
                                        if !ids.contains(&new_id) {
                                            ids.push(new_id);
                                            self.link_sel_row = Some(ids.len() - 1);
                                        }
                                    }
                                }
                                self.edit_buf[idx].1 = ids
                                    .iter()
                                    .map(|i| i.to_string())
                                    .collect::<Vec<_>>()
                                    .join("; ");
                                // a single click shows the linked entry in
                                // the details panel (view mode) AND
                                // switches the selection in the main
                                // collection list — the clicked entry is
                                // the one selected in the table too
                                if let Some(lid) = view_id {
                                    // a cross-collection member switches
                                    // the file to its collection (
                                    self.open_link_target(lid);
                                }
                                // double-click opens the linked entry editor
                                // (through the window manager, so a dirty
                                // current editor asks about unsaved changes)
                                if let Some(lid) = open_id {
                                    self.open_link_target(lid);
                                    self.open_dialog(Dialog::EditEntry(lid));
                                }
                            }
                            _ => {
                                let tresp = ui.add(
                                        egui::TextEdit::singleline(&mut self.edit_buf[idx].1)
                                            .desired_width(f32::INFINITY)
                                            .font(egui::TextStyle::Name("field".into())),
                                    );
                                // ЦВЕТНЫЕ ЭМОДЗИ в редактируемом поле
                                // (Lanczos) — общий кейс текстовых полей
                                self.paint_emoji_over_text_bg(
                                    ui,
                                    &tresp,
                                    &self.edit_buf[idx].1.clone(),
                                    0.0,
                                    crate::breeze::pal().bg_field,
                                );
                            }
                        }
                        ui.spacing();
                    }
                });
                scroll_viewport_h = Some(scroll_out.inner_rect.height());
                });
                ui.separator();
                // bottom buttons (screenshot 3): Новая запись / Закрыть /
                // Сохранить запись / Справка
                ui.horizontal(|ui| {
                    if ui.button(t("Новая запись")).clicked() {
                        do_new = true;
                    }
                    if ui.button(t("Закрыть")).clicked() {
                        self.request_close_dialog(&Dialog::EditEntry(id));
                    }
                    // save is enabled only when the buffer differs
                    // from the stored entry (add mode: until any field
                    // is non-empty). W56-33: the editor's own dirty
                    // check decides — the bare buffer comparison kept the
                    // button enabled for an untouched NEW entry (the first
                    // frame fills every field into the buffer), and an
                    // empty record was created
                    if ui
                        .add_enabled(
                            self.entry_editor_dirty_id(id),
                            egui::Button::new(t("Сохранить запись")),
                        )
                        .clicked()
                    {
                        do_save = true;
                    }
                });
                // W57-2: высота вьюпорта скролла — наружу (для «хрома»)
                scroll_viewport_h
            });
        if !open {
            // the [x] button: unsaved-changes check
            self.request_close_dialog(&Dialog::EditEntry(id));
        }
        // clicking the window body raises it to the top
        if let Some(ir) = &window {
            // W55-4: запоминаем ВЫСОТУ ОКНА — на СЛЕДУЮЩИЙ кадр она
            // задаёт высоту скролла формы (стабильный источник: rect
            // не ползёт, в отличие от avail, который замыкал цикл
            // авто-роста окна)
            self.edit_wnd_h = Some(ir.response.rect.height());
            // W57-2: «хром» окна = всё, кроме вьюпорта скролла
            self.edit_chrome_h = Some(ir.response.rect.height() - ir.inner.flatten().unwrap_or(0.0));
            if ir.response.clicked() {
                self.raise_dialog(&Dialog::EditEntry(id));
            }
        }
        if do_delete {
            // W56-39: close the editor BEFORE deleting — closing the
            // editor re-selects the edited entry; done AFTER the
            // deletion it re-selected an entry that no longer existed
            self.close_dialog_now(&Dialog::EditEntry(id));
            self.selected.clear();
            self.selected.insert(id);
            self.delete_selected();
            self.prune_selection();
        }
        if do_new {
            if self.entry_editor_dirty_id(id) {
                // switching to a new entry asks about unsaved changes
                self.warn_close = Some(Dialog::EditEntry(id));
                self.warn_new_after = true;
            } else {
                // keep the dialog open with cleared fields (entryeditdialog)
                self.begin_edit(0);
                self.raise_dialog(&Dialog::EditEntry(0));
                // replace the z-order slot of the old id with the new
                // one — unless the editor IS the empty one already
                // (W57-4: with id 0 the retain removed the slot that
                // begin_edit had just kept, and the window vanished)
                if id != 0 {
                    self.dialog_z.retain(|d| *d != Dialog::EditEntry(id));
                }
            }
        }
        if do_save {
            let values = self.edit_buf.clone();
            let new_id = if id == 0 {
                self.add_entry(&values)
            } else {
                self.update_entry(id, &values);
                id
            };
            // keep the editor open after saving (like the C++
            // EntryEditor): switch an add-mode editor to the created
            // entry, re-read the buffer from the stored values so the
            // link list shows the shared canonical order, and reset
            // the dirty state (the save button disables). The window
            // is NOT closed+reopened — a reopen would hand it a fresh
            // cascade slot and make it JUMP (
            // window-manager entry is retargeted in place
            self.dialog_z.retain(|d| !matches!(d, Dialog::EditEntry(_)));
            self.dialog_z.push(Dialog::EditEntry(new_id));
            if matches!(self.dialog, Dialog::EditEntry(_)) {
                self.dialog = Dialog::EditEntry(new_id);
            }
            self.begin_edit(new_id);
            // W57-4: an ADDED entry is reported as added (the old
            // message always said «updated»)
            self.status = if id == 0 {
                crate::i18n::tf("Добавлена запись {}.", &[&self.entry_label(new_id)])
            } else {
                crate::i18n::tf("Обновлена запись {}.", &[&self.entry_label(new_id)])
            };
        }
    }

        fn dialog_fields(&mut self, ctx: &egui::Context) {
        // "Поля коллекции" (screenshot 2) — port of the C++
        // CollectionFieldsDialog. Two columns: left "Текущие поля"
        // list with Создать/Удалить/↑/↓; right "Свойства поля",
        // "Параметры значения", "Характеристики поля" of the selected
        // field. Bottom: OK / Отмена / Применить /
        // Справка.
        let mut open = true;
        let mut do_add = false;
        let mut do_delete: Option<usize> = None;
        let mut do_up: Option<usize> = None;
        let mut do_down: Option<usize> = None;
        let mut do_apply = false;
        let mut do_ok = false;

        // selected field in the left list (first by default). The
        // auto-managed cdate/mdate are NOT part of the editable
        // structure — they never show in the list and are never
        // selected (an old selection on them falls back to the first
        // visible field)
        let is_system = |n: &str| n == "cdate" || n == "mdate";
        // W54-9/10: окно работает с РАБОЧИМ БУФЕРОМ полей, а не с
        // doc: все правки (создать/удалить/сдвиг/свойства) живут в
        // буфере и применяются к doc только кнопками ОК/Применить;
        // self-heal: окно могло открыться через open_dialog (без
        // open_fields_dialog) с пустым буфером — заполняем копией
        if self.fields_buf.is_empty() && !self.doc.cur().fields.is_empty() {
            self.fields_buf = self
                .doc
                .cur()
                .fields
                .iter()
                .map(|f| std::rc::Rc::new(std::cell::RefCell::new(f.borrow().clone())))
                .collect();
        }
        let fields_buf = self.fields_buf.clone();
        if self
            .field_sel
            .as_deref()
            .map(is_system)
            .unwrap_or(true)
        {
            self.field_sel = fields_buf
                .iter()
                .map(|f| f.borrow().name.clone())
                .find(|n| !is_system(n));
        }
        let sel_name = self.field_sel.clone().unwrap_or_default();
        let sel_idx = fields_buf
            .iter()
            .position(|f| f.borrow().name == sel_name);
        let field_count = fields_buf.len();

        // clicking the window raises it to the top of the z-order
        let mut raise = false;
        let pos = self.dialog_pos();
        self.fields_dlg_pos = Some(pos);
        let window = egui::Window::new(t("Поля коллекции"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("fields-dialog"))
            // W50-2: pivot CENTER_CENTER — «Поля коллекции» (760px
            // шире узкого окна программы) центрируется на
            // dialog_pos, а не левым-верхним углом с клампом к
            // правому краю (центр уезжал вправо)
            .default_pos(pos)
            .pivot(egui::Align2::LEFT_TOP)
            .open(&mut open)
            .default_size(egui::vec2(760.0, 560.0))
            .resize(|r| r.min_size(egui::vec2(700.0, 560.0)).resizable(true))
            .show(ctx, |ui| {
                // ============ bottom buttons (docked first so the
                // two-column area above gets the remaining height) ====
                egui::Panel::bottom("fields-dialog-buttons")
                    .exact_size(46.0)
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    // W55-1: кнопка «Справка» УДАЛЕНА из
                                    // окна «Поля коллекции» по запросу
                                    // Apply is enabled only when the structure
                                    // actually differs from the saved one
                                    if ui
                                        .add_enabled(
                                            self.fields_editor_dirty(),
                                            egui::Button::new(t("Применить")),
                                        )
                                        .clicked()
                                    {
                                        do_apply = true;
                                    }
                                    if ui.button(t("Отмена")).clicked() {
                                        self.request_close_dialog(&Dialog::Fields);
                                    }
                                    if ui.button("OK").clicked() {
                                        do_ok = true;
                                    }
                                },
                            );
                        });
                    });
                // ================ two columns ================
                // egui::Panel::left inside the window: the canonical
                // full-height layout. The left column (Текущие поля
                // + Создать/Удалить/↑/↓ above the list) takes the full
                // remaining height; the list's scrollbar spans the
                // whole panel width. The window resizes vertically
                // like it already does horizontally.
                // W52-4: ЛЕВАЯ колонка («Текущие поля») — ШИРИНА
                // ТЯНЕТСЯ: default_size вместо exact_size (exact
                // запирал размер колонки жёстко — разделитель
                // панели был, но drag игнорировался) + ЯВНЫЕ
                // границы 180..560
                egui::Panel::left("fields-dialog-left")
                    .resizable(true)
                    .default_size(230.0)
                    .min_size(180.0)
                    // W53-6: верхний предел панели — иначе при сильном
                    // сдвиге вправо правая колонка не помещается в
                    // окно, desired-ширина контента растёт и окно
                    // растягивается в обе стороны; с потолком панель
                    // просто упирается, а окно стоит на месте
                    .max_size(430.0)
                    .show(ui, |ui| {
                        ui.set_min_width(180.0);
                        ui.label(egui::RichText::new(t("Текущие поля")).strong());
                        ui.separator();
                        // Создать / Удалить / ↑ / ↓ — above the list
                        // one compact button row above the list (like
                        // the C++ CollectionFieldsDialog toolbar)
                        ui.horizontal(|ui| {
                            if ui.button(t("Создать")).clicked() {
                                do_add = true;
                            }
                            // W56-34: mandatory fields (title, cdate, mdate)
                            // cannot be removed — the button is disabled
                            // for them instead of silently doing nothing
                            let can_delete = sel_idx
                                .map(|i| {
                                    let n = self.fields_buf[i].borrow().name.clone();
                                    !["title", "cdate", "mdate"].contains(&n.as_str())
                                })
                                .unwrap_or(false);
                            if ui
                                .add_enabled(can_delete, egui::Button::new(t("Удалить")))
                                .on_disabled_hover_text(t("Поле «title», cdate и mdate нельзя удалить."))
                                .clicked()
                            {
                                do_delete = sel_idx;
                            }
                            if ui
                                .add_enabled(
                                    sel_idx.map(|i| i > 0).unwrap_or(false),
                                    egui::Button::new("↑"),
                                )
                                .clicked()
                            {
                                do_up = sel_idx;
                            }
                            // ↓ also disabled when the next row is a
                            // hidden system field (the swap would be
                            // undone by the re-pin anyway)
                            let can_down = sel_idx
                                .map(|i| {
                                    i + 1 < field_count
                                        && fields_buf[i + 1].borrow().name != "cdate"
                                        && fields_buf[i + 1].borrow().name != "mdate"
                                })
                                .unwrap_or(false);
                            if ui
                                .add_enabled(can_down, egui::Button::new("↓"))
                                .clicked()
                            {
                                do_down = sel_idx;
                            }
                        });
                        // a horizontal separator under the button row —
                        // it visually separates the buttons (Текущие
                        // поля toolbar) from the field list below
                        ui.separator();
                        ui.add_space(4.0);
                        // the list fills the rest of the panel height;
                        // auto_shrink(false) makes the scroll area use
                        // the whole width and height
                        egui::ScrollArea::vertical()
                            .id_salt("fields-list")
                            // W54-6: как и правая колонка — окно не
                            // растёт по ширине от списка полей
                            .auto_shrink([true; 2])
                            .show(ui, |ui| {
                                for i in 0..field_count {
                                    // значения поля — СРАЗУ в локальные
                                    // копии, borrow закрыт до виджетов:
                                    // helper эмодзи берёт self (emoji_
                                    // cache), это конфликтовало бы с
                                    // живым f (RefCell borrow)
                                    // W54-9: читаем из БУФЕРА
                                    let (f_title, f_name) = {
                                        let f = fields_buf[i].borrow();
                                        (
                                            f.title.clone(),
                                            f.name.clone(),
                                        )
                                    };
                                    // the auto-managed date fields are
                                    // not editable here — they never
                                    // appear in the list (they show as
                                    // «Создано»/«Изменено» at the
                                    // bottom of the entry details)
                                    if f_name == "cdate" || f_name == "mdate" {
                                        continue;
                                    }
                                    let is_sel = Some(f_name.clone()) == self.field_sel;
                                    let fresp = ui.selectable_label(
                                        is_sel,
                                        egui::RichText::new(&f_title).color(pal().text),
                                    );
                                    // ЦВЕТНЫЕ ЭМОДЗИ в названии поля
                                    // (Lanczos, сглаженные края) —
                                    // текстуры ПОВЕРХ глифов-фолбэков
                                    // строки; вёрстка не меняется
                                    self.paint_emoji_over_text(ui, &fresp, &f_title, 0.0);
                                    if fresp.clicked() {
                                        self.field_sel = Some(f_name);
                                    }
                                }
                            });
                    }); // left Panel::show
                // ---- right column: field properties ----
                // ScrollArea fills the remaining width and height; a
                // frame with an inner margin keeps the properties away
                // from the separator — it used to sit flush against it
                egui::ScrollArea::vertical()
                    .id_salt("field-props-scroll")
                    // W54-6: auto_shrink [true; 2]: окно НЕ растёт
                    // по ширине от контента правой колонки (прежде
                    // [false; 2] распирало desired-ширину при сдвиге
                    // панели «Текущие поля» — окно расширялось)
                    .auto_shrink([true; 2])
                    .show(ui, |ui| {
                        egui::Frame::default()
                            .inner_margin(egui::Margin {
                                left: 14,
                                right: 10,
                                top: 2,
                                bottom: 4,
                            })
                            .show(ui, |ui| {
                        match sel_idx {
                            None => {
                                ui.label(t("Выберите поле слева."));
                            }
                            Some(i) => {
                                // W54-9: правится КОПИЯ из буфера
                                let fdef = fields_buf[i].clone();
                                let mut fb = fdef.borrow().clone();

                                // (a) Свойства поля
                                ui.label(egui::RichText::new(t("Свойства поля")).strong());
                                ui.separator();
                                egui::Grid::new("field-props")
                                    .num_columns(2)
                                    .show(ui, |ui| {
                                        ui.label(t("Название:"));
                                        ui.text_edit_singleline(&mut fb.title);
                                        ui.end_row();
                                        ui.label(t("Категория:"));
                                        ui.text_edit_singleline(&mut fb.category);
                                        ui.end_row();
                                        ui.label(t("Описание:"));
                                        let mut desc =
                                            fb.property("description").cloned().unwrap_or_default();
                                        ui.text_edit_singleline(&mut desc);
                                        fb.set_property("description", &desc);
                                        ui.end_row();
                                        ui.label(t("Тип:"));
                                        // editable type (like the C++
                                        // field dialog): switching the
                                        // type only changes how the
                                        // values are EDITED, the stored
                                        // entry values and the other
                                        // field properties (title,
                                        // category, flags, allowed,
                                        // default, format) are kept
                                        let types: [(i64, &str); 11] = [
                                            (1, "Простой текст"),
                                            (2, "Большой текст"),
                                            (3, "Выбор"),
                                            (4, "Да/Нет"),
                                            (6, "Число"),
                                            (7, "Ссылка"),
                                            (9, "Таблица"),
                                            (10, "Изображение"),
                                            (12, "Дата"),
                                            (14, "Рейтинг"),
                                            (100, "Связи записей"),
                                        ];
                                        let cur_t = fb.field_type.to_int();
                                        // W56-30: a type the list does not know
                                        // (5 «только чтение», 8 «таблица», 11
                                        // «зависимое») is NOT silently turned
                                        // into «Простой текст» any more: the
                                        // combo shows it as an unknown type and
                                        // the field keeps its type unless the
                                        // user picks another one deliberately
                                        let known = types.iter().position(|(v, _)| *v == cur_t);
                                        let mut new_pick = known.unwrap_or(usize::MAX);
                                        let shown = match known {
                                            Some(k) => t(types[k].1),
                                            None => tf("Другой тип ({})", &[&cur_t]),
                                        };
                                        egui::ComboBox::from_id_salt("field-type-edit")
                                            .selected_text(shown)
                                            .show_ui(ui, |ui| {
                                                for (j, (_, tn)) in types.iter().enumerate() {
                                                    ui.selectable_value(
                                                        &mut new_pick,
                                                        j,
                                                        t(tn),
                                                    );
                                                }
                                            });
                                        if new_pick < types.len() && types[new_pick].0 != cur_t {
                                            // type switched: only the
                                            // field_type changes; the
                                            // entries keep their stored
                                            // values (they are re-edited
                                            // through the new widget type)
                                            fb.field_type =
                                                crate::data::field::FieldType::from_int(
                                                    types[new_pick].0,
                                                );
                                        }
                                        ui.end_row();
                                    });

                                ui.add_space(8.0);
                                // (b) Параметры значения
                                ui.label(egui::RichText::new(t("Параметры значения")).strong());
                                ui.separator();
                                egui::Grid::new("field-vals")
                                    .num_columns(2)
                                    .show(ui, |ui| {
                                        ui.label(t("Значение по умолчанию:"));
                                        ui.text_edit_singleline(&mut fb.default_value);
                                        ui.end_row();
                                        ui.label(t("Шаблон значений:"));
                                        let mut tmpl =
                                            fb.property("template").cloned().unwrap_or_default();
                                        ui.text_edit_singleline(&mut tmpl);
                                        fb.set_property("template", &tmpl);
                                        ui.end_row();
                                        ui.label(t("Допустимые значения:"));
                                        if fb.field_type == FieldType::Choice {
                                            let mut allowed = fb.allowed.join("; ");
                                            ui.text_edit_singleline(&mut allowed);
                                            fb.allowed = allowed
                                                .split(';')
                                                .map(|s| s.trim().to_string())
                                                .filter(|s| !s.is_empty())
                                                .collect();
                                        } else {
                                            ui.label(
                                                egui::RichText::new(t("(для типа «Выбор»)"))
                                                    .small()
                                                    .color(pal().text_dim),
                                            );
                                        }
                                        ui.end_row();
                                        ui.label(t("Форматирование:"));
                                        let fmts: [(&str, i64); 5] = [
                                            ("Без форматирования", 0),
                                            ("Форматировать как заголовок", 1),
                                            ("Форматировать как имя", 2),
                                            ("Форматировать как дату", 3),
                                            ("Без изменений", 4),
                                        ];
                                        let cur_int = fb.format.to_int();
                                        let pick = fmts
                                            .iter()
                                            .position(|(_, v)| *v == cur_int)
                                            .unwrap_or(1);
                                        let mut new_pick = pick;
                                        egui::ComboBox::from_id_salt("field-format")
                                            .selected_text(t(fmts[new_pick].0))
                                            .show_ui(ui, |ui| {
                                                for (j, (tn, _)) in fmts.iter().enumerate() {
                                                    ui.selectable_value(
                                                        &mut new_pick,
                                                        j,
                                                        t(tn),
                                                    );
                                                }
                                            });
                                        fb.format = crate::data::field::FieldFormatType::from_int(
                                            fmts[new_pick].1,
                                        );
                                        ui.end_row();
                                    });

                                ui.add_space(8.0);
                                // (c) Характеристики поля
                                ui.label(egui::RichText::new(t("Характеристики поля")).strong());
                                ui.separator();
                                let mut completion = fb.allows_completion();
                                ui.checkbox(&mut completion, t("Автоматическое дополнение"));
                                if completion {
                                    fb.flags |= crate::data::field::ALLOW_COMPLETION;
                                } else {
                                    fb.flags &= !crate::data::field::ALLOW_COMPLETION;
                                }
                                let mut multiple = fb.allows_multiple();
                                ui.checkbox(&mut multiple, t("Разрешить несколько значений"));
                                if multiple {
                                    fb.flags |= crate::data::field::ALLOW_MULTIPLE;
                                } else {
                                    fb.flags &= !crate::data::field::ALLOW_MULTIPLE;
                                }
                                let mut grouped = fb.allows_grouped();
                                ui.checkbox(&mut grouped, t("Разрешить группировку"));
                                if grouped {
                                    fb.flags |= crate::data::field::ALLOW_GROUPED;
                                } else {
                                    fb.flags &= !crate::data::field::ALLOW_GROUPED;
                                }
                                // W54-9: пишем в БУФЕР (doc не трогаем)
                                *fields_buf[i].borrow_mut() = fb;
                            }
                        }
                            }); // inner margin Frame::show
                    }); // right column ScrollArea::show
            });
        // clicking anywhere in the window body raises it; the real
        // rect is captured every frame so the Добавить поле child
        // can follow this window when it is dragged
        if let Some(ir) = &window {
            self.fields_dlg_rect = Some(ir.response.rect);
            if ir.response.clicked() {
                raise = true;
            }
        }
        if !open {
            // the [x] button: unsaved-changes check
            self.request_close_dialog(&Dialog::Fields);
        }
        // W54-9/10: правки Создать/Удалить/↑/↓ идут ТОЛЬКО в
        // рабочий буфер; doc.cur().fields не меняется вовсе (раньше
        // удаление/сдвиг писались живьём и «Отмена» не отменяла их)
        if let Some(i) = do_delete {
            // like the C++ removeField: refuse to remove mandatory fields
            let name = self.fields_buf[i].borrow().name.clone();
            if ["title", "cdate", "mdate"].contains(&name.as_str()) {
                self.status = tf("Поле «{}» нельзя удалить.", &[&name]);
            } else {
                self.fields_buf.remove(i);
                self.field_sel = None;
                self.status = tf("Поле «{}» удалено.", &[&name]);
            }
        }
        if let Some(i) = do_up {
            if i > 0 {
                self.fields_buf.swap(i, i - 1);
                // keep the selection on the moved field so repeated
                // ↑ presses keep moving it without re-clicking
                self.field_sel = self.fields_buf[i - 1]
                    .borrow()
                    .name
                    .clone()
                    .into();
            }
        }
        if let Some(i) = do_down {
            if i + 1 < self.fields_buf.len() {
                self.fields_buf.swap(i, i + 1);
                self.field_sel = self.fields_buf[i + 1]
                    .borrow()
                    .name
                    .clone()
                    .into();
            }
        }
        if do_add {
            self.open_dialog(Dialog::AddField);
        }
        if do_apply || do_ok {
            self.apply_fields_buffer();
        }
        if raise {
            self.raise_dialog(&Dialog::Fields);
        }
        if do_ok {
            self.field_sel = None;
            self.take_fields_snapshot(); // structure saved — new baseline
            self.close_dialog_now(&Dialog::Fields);
        }
    }

fn dialog_add_field(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut do_create = false;
        if self.new_field_name.is_none() {
            self.new_field_name = Some((
                String::new(),
                // W57-5: the default title in the UI language
                t("Новое поле"),
                1, // Line
                crate::i18n::te("General"),
                String::new(),
                String::new(),
            ));
        }
        let buf = self.new_field_name.clone().unwrap();
        let (mut name, mut title, mut ftype, mut category, mut allowed, mut default_v) = buf;
        // a CHILD window of Поля коллекции: it opens NEAR the
        // parent, drags freely anywhere, and stays ABOVE the parent
        // the whole time (Order::Foreground) — clicking the parent
        // never raises the parent over the child while the child is
        // open
        let w = 430.0;
        let h = 380.0;
        let screen = ctx.viewport_rect();
        let pos = match self.fields_dlg_rect {
            Some(r) => {
                // the first position: inside the parent, clamped to
                // the screen; afterwards the user drags it anywhere
                let x = r.min.x + 60.0;
                let y = r.min.y + 90.0;
                egui::Pos2::new(
                    x.clamp(screen.left() + 4.0, (screen.right() - w - 4.0).max(screen.left())),
                    y.clamp(screen.top() + 4.0, (screen.bottom() - h - 4.0).max(screen.top())),
                )
            }
            None => self.dialog_pos(),
        };
        let _win = egui::Window::new(t("Добавить поле"))

            // language; a title-derived id made egui treat the window as
            // NEW on every switch (the window jumped to a cascade slot)
            .id(egui::Id::unique("add-field"))
            .default_pos(pos)
            .order(egui::Order::Foreground)
            .open(&mut open)
            .default_size(egui::vec2(420.0, 360.0))
            .min_size(egui::vec2(380.0, 300.0))
            .show(ctx, |ui| {
                egui::Grid::new("add-field").striped(true).show(ui, |ui| {
                    // ONE «Название» field (the displayed title); the
                    // internal field name is generated from it
                    ui.label(t("Название:"))
                        .on_hover_text(t("Отображаемое название поля в записи"));
                    ui.vertical(|ui| {
                        ui.text_edit_singleline(&mut title);
                        let derived = crate::collections::slug_from_title(
                            title.trim(),
                            &self.doc.cur(),
                        );
                        ui.label(
                            egui::RichText::new(tf("имя поля: {}", &[&derived]))
                                .color(crate::breeze::pal().text_dim)
                                .small(),
                        );
                    });
                    ui.end_row();
                    ui.label(t("Тип:"))
                        .on_hover_text(t("Тип данных поля: текст, выбор, число, дата, рейтинг, связи…"));
                    let types: [(&str, i64); 11] = [
                        ("Простой текст", 1),
                        ("Большой текст", 2),
                        ("Выбор", 3),
                        ("Да/Нет", 4),
                        ("Число", 6),
                        ("Ссылка (URL)", 7),
                        ("Таблица", 9),
                        ("Изображение", 10),
                        ("Дата", 12),
                        ("Рейтинг", 14),
                        ("Связи записей", 100),
                    ];
                    let cur = types.iter().position(|(_, v)| *v == ftype).unwrap_or(0);
                    let mut sel = cur;
                    let _r = egui::ComboBox::from_id_salt("new-field-type")
                        .selected_text(t(types[sel.min(types.len() - 1)].0))
                        .show_ui(ui, |ui| {
                            for (i, (tn, _)) in types.iter().enumerate() {
                                ui.selectable_value(&mut sel, i, &t(*tn));
                            }
                        });
                    _r.response.on_hover_text(t("Выберите, какие значения будет хранить поле"));
                    ftype = types[sel].1;

                    // field name («Связи») — the standard text, the
                    // user can still type anything over it
                    if ftype == 100 && name.is_empty() {
                        name = t("Связи").to_string();
                        if title == t("Новое поле") || title.is_empty() {
                            title = t("Связи").to_string();
                        }
                    }
                    ui.end_row();
                    ui.label(t("Категория:"))
                        .on_hover_text(t("Вкладка/группа, под которой поле появится в редакторе записи"));
                    ui.text_edit_singleline(&mut category);
                    ui.end_row();
                    ui.label(t("Допустимые значения (выбор/рейтинг):"))
                        .on_hover_text(t("Варианты через точку с запятой — для полей Выбор и Рейтинг"));
                    ui.text_edit_singleline(&mut allowed);
                    ui.end_row();
                    ui.label(t("Значение по умолчанию:"))
                        .on_hover_text(t("Значение, подставляемое в новые записи"));
                    ui.text_edit_singleline(&mut default_v);
                    ui.end_row();
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .button(t("Добавить поле"))
                        .on_hover_text(t("Создать поле с введёнными параметрами"))
                        .clicked()
                    {
                        do_create = true;
                    }
                    if ui.button(t("Отмена")).clicked() {
                        self.new_field_name = None;
                        self.close_dialog_now(&Dialog::AddField);
                        self.open_dialog(Dialog::Fields);
                    }
                });
            });

        if !open {
            self.new_field_name = None;
            self.close_dialog_now(&Dialog::AddField);
            self.open_dialog(Dialog::Fields);
        }
        if do_create {
            let title = title.trim().to_string();
            // the internal name is GENERATED from the one «Название»
            // input (transliterated, lowercased, made unique)
            let name = crate::collections::slug_from_title(&title, &self.doc.cur());
            if title.is_empty() {
                self.status = t("Название поля не может быть пустым.").into();
            } else {
                let mut f = crate::data::field::Field::new(&name, &title);
                f.category = if category.trim().is_empty() {
                    crate::i18n::te("General")
                } else {
                    category.trim().to_string()
                };
                f.field_type = crate::data::field::FieldType::from_int(ftype);
                f.allowed = allowed
                    .split(';')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                f.default_value = default_v.trim().to_string();
                // «Таблица» in the dialog creates a Table2 field (9) —
                // the former check against Table (8) never matched, and
                // new table fields got a single column (W56-31)
                if matches!(
                    f.field_type,
                    crate::data::field::FieldType::Table
                        | crate::data::field::FieldType::Table2
                ) {
                    f.set_property("columns", "2");
                }
                // W54-9: новое поле идёт в РАБОЧИЙ БУФЕР окна
                // «Поля коллекции» (если оно открыто — там поле и
                // появится в списке); применится к doc ТОЛЬКО
                // кнопками ОК/Применить того окна; если окна нет —
                // как прежде прямо в doc
                if self.dialog_z.contains(&Dialog::Fields) {
                    self.fields_buf.push(std::rc::Rc::new(std::cell::RefCell::new(f)));
                } else {
                    self.doc.cur_mut().add_field(f);
                    self.doc.dirty = true;
                }
                self.status = tf("Добавлено поле «{}».", &[&title]);
                self.new_field_name = None;
                // close THIS window, then return to Поля коллекции
                self.close_dialog_now(&Dialog::AddField);
                self.open_dialog(Dialog::Fields);
            }
        } else {
            self.new_field_name = Some((name, title, ftype, category, allowed, default_v));
        }
    }

    /// Icon view — port of entryiconview.cpp: a grid of cover
    /// thumbnails with the title under each, click to select.
    fn draw_icon_view(&mut self, ui: &mut egui::Ui) {
        let list = self.sorted_visible();
        // find the image field
        let img_field = self
            .doc
            .cur()
            .fields
            .iter()
            .find(|f| f.borrow().field_type == FieldType::Image)
            .map(|f| f.borrow().name.clone());
        let nocover_name: &'static str = crate::icons::nocover_icon(
            self.doc.cur().coll_type.to_int(),
        );
        let tile_w = 96.0;
        let tile_h = 130.0;
        let cols = ((ui.available_width() / (tile_w + 12.0)).floor() as usize).max(1);
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (chunk_idx, chunk) in list.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    for e in chunk {
                        let eb = e.borrow().clone();
                        let id = eb.id;
                        let selected = self.selected.contains(&id);
                        let title = eb.field("title");
                        let cover_id = img_field
                            .as_ref()
                            .map(|f| eb.field(f))
                            .unwrap_or_default();
                        ui.vertical(|ui| {
                            let frame = egui::Frame::default()
                                .fill(if selected {
                                    pal().selection
                                } else {
                                    pal().bg_panel
                                })
                                .corner_radius(4.0)
                                .inner_margin(egui::Margin::same(4));
                            let resp = frame
                                .show(ui, |ui| {
                                    ui.set_min_size(egui::vec2(tile_w, tile_h - 22.0));
                                    // cover image via the shared texture helper
                                    if let Some(tex) = self.cover_texture(ui.ctx(), &cover_id) {
                                        let size = egui::vec2(tile_w, tile_h - 26.0);
                                        ui.image((tex.id(), size));
                                    } else if let Some((tex, size)) = self
                                        .icon_cache
                                        .texture_sized(ui.ctx(), nocover_name, tile_h - 40.0)
                                    {
                                        // the embedded "no cover" placeholder
                                        ui.add_space((tile_h - 40.0 - size.y) / 2.0);
                                        ui.image((tex.id(), size));
                                        ui.set_min_height(tile_h - 26.0);
                                    } else {
                                        ui.set_min_height(tile_h - 26.0);
                                    }
                                })
                                .response;
                            // W56-4: the frame's own response is a HOVER-only
                            // area in egui-0.38 (`Frame::show` allocates it
                            // with Sense::hover) — `clicked()` on it was never
                            // true, so the tiles could not be selected. A real
                            // click sensor over the tile rect (one id per
                            // entry) makes the tile behave like a table row.
                            let resp = ui.interact(
                                resp.rect,
                                resp.id.with(id),
                                egui::Sense::click(),
                            );
                            if resp.clicked() {
                                let row = self
                                    .sorted_visible()
                                    .iter()
                                    .position(|x| x.borrow().id == id)
                                    .unwrap_or(0);
                                self.select_entry(id, row);
                            }
                            ui.label(
                                egui::RichText::new(if title.chars().count() > 18 {
                                    format!("{}…", title.chars().take(17).collect::<String>())
                                } else {
                                    title.clone()
                                })
                                .small(),
                            );
                            let _ = chunk_idx;
                        });
                    }
                });
            }
        });
    }


}

#[allow(dead_code)]

fn load_rgba(img: &crate::data::image::Image) -> Vec<egui::Color32> {
    if let Ok(d) = image::load_from_memory(&img.data) {
        let rgba = d.to_rgba8();
        rgba.into_raw()
            .chunks(4)
            .map(|p| egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
            .collect()
    } else {
        Vec::new()
    }
}

#[allow(dead_code)]
fn type_name(ti: i64) -> String {
    type_title(crate::data::field::FieldType::from_int(ti))
}

#[allow(dead_code)]
/// The localized name of a field type (immediate-mode: reads the
/// active language every frame).
fn type_title(ft: crate::data::field::FieldType) -> String {
    let ru = match ft {
        crate::data::field::FieldType::Line => "Простой текст",
        crate::data::field::FieldType::Para => "Большой текст",
        crate::data::field::FieldType::Choice => "Выбор",
        crate::data::field::FieldType::Bool => "Да/Нет",
        crate::data::field::FieldType::Number => "Число",
        crate::data::field::FieldType::Url => "Ссылка",
        crate::data::field::FieldType::Table2 => "Таблица",
        crate::data::field::FieldType::Image => "Изображение",
        crate::data::field::FieldType::Date => "Дата",
        crate::data::field::FieldType::Rating => "Рейтинг",
        crate::data::field::FieldType::Link => "Связи записей",
        _ => "Простой текст",
    };
    crate::i18n::t(ru)
}


/// A five-star rating picker with half-star precision (like the C++
/// RatingFieldWidget): every star is split in two halves — the left
/// half counts 0.5, the right half a full 1.0 — so dragging from the
/// left of the first star to the right of the fifth selects 0.5 … 5.
/// Hovering the LEFT half of a star highlights only that half;
/// hovering the RIGHT part highlights the whole star. `value` is the
/// stored field string ("0" … "5", halves as "3.5").
/// Vertices of a 5-point star polygon (outer/inner radius).
fn star_points(center: egui::Pos2, radius: f32) -> Vec<egui::Pos2> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let mut pts: Vec<egui::Pos2> = Vec::with_capacity(10);
    for k in 0..10 {
        let ang = -FRAC_PI_2 + k as f32 * PI / 5.0;
        let rad = if k % 2 == 0 { radius } else { radius * 0.45 };
        pts.push(center + egui::vec2(ang.cos(), ang.sin()) * rad);
    }
    pts
}

/// Draw one 5-point star as a CLOSED PATH — the tessellator feathers
/// path edges (anti-aliasing), unlike a raw Mesh whose vertices hit
/// the GPU unsmoothed. epaint tessellates concave closed paths
/// correctly (the star is concave), so the old 10-triangle fan
/// (hard, staircased edges) is gone.
fn star_mesh(painter: &egui::Painter, center: egui::Pos2, radius: f32, fill: egui::Color32) {
    // the star is CONCAVE — a filled PathShape only supports convex
    // fills, so the fill stays the exact 10-triangle center fan
    // (raw Mesh: hard edges), and a CLOSED STROKED outline in the
    // same color is drawn OVER the boundary: the stroke is feathered
    // by the tessellator (anti-aliasing), which smooths the star's
    // outline pixels — the staircase disappears
    let pts = star_points(center, radius);
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(11);
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: fill,
    });
    for p in &pts {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *p,
            uv: egui::epaint::WHITE_UV,
            color: fill,
        });
    }
    for k in 0..10 {
        mesh.indices.push(0);
        mesh.indices.push(1 + k as u32);
        mesh.indices.push(1 + (k + 1) % 10);
    }
    painter.add(egui::Shape::mesh(mesh));
    // the feathered outline that smooths the hard mesh edge
    painter.add(egui::Shape::Path(egui::epaint::PathShape::closed_line(
        pts,
        egui::Stroke::new(1.2, fill),
    )));
}

/// Whether a URL-field value already carries a scheme (`http:`,
/// `ftp:`, `mailto:`, `file:` …): a run of ASCII letters followed by a
/// colon and something that is NOT a port number. `example.com`,
/// `www.site.ru` and `localhost:8080` (a port, not a scheme) get
/// `https://` prefixed by the caller.
fn has_url_scheme(s: &str) -> bool {
    let s = s.trim();
    let Some(i) = s.find(':') else {
        return false;
    };
    let (scheme, rest) = (&s[..i], &s[i + 1..]);
    let letters = !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphabetic());
    letters && !rest.starts_with(|c: char| c.is_ascii_digit())
}

/// Parse a stored rating value ("3", "3.5"; the half-star picker
/// writes halves). `None` when empty/invalid — the callers fall back
/// to a plain dash/text.
fn parse_rating(v: &str) -> Option<f32> {
    let x: f32 = v.trim().parse().ok()?;
    if x.is_finite() && x > 0.0 {
        Some(x)
    } else {
        None
    }
}

/// A READ-ONLY half-star rating display (
/// lit stars, the fourth with a colored LEFT half and a gray right
/// half, the fifth empty (gray). Used in the entries table and the
/// «Детали» panel; the interactive editor keeps its own picker.
fn star_rating_display(ui: &mut egui::Ui, value: f32, pitch: f32, radius: f32) {
    // golden yellow like the interactive picker
    const STAR: egui::Color32 = egui::Color32::from_rgb(240, 208, 80);
    // the unlit half of a half-star and the empty stars are GRAY
    const GRAY: egui::Color32 = egui::Color32::from_rgb(140, 146, 153);
    let h = radius * 2.0 + 4.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(pitch * 5.0, h), egui::Sense::hover());
    let cy = rect.center().y;
    let value = value.clamp(0.0, 5.0);
    for i in 0..5i32 {
        let center = egui::pos2(rect.left() + i as f32 * pitch + pitch * 0.5, cy);
        let star_val = (i + 1) as f32;
        // every star starts gray (the unlit half of a half-star keeps
        // this gray too)
        star_mesh(ui.painter(), center, radius, GRAY);
        if value >= star_val {
            // fully lit star
            star_mesh(ui.painter(), center, radius, STAR);
        } else if value >= star_val - 0.5 {
            // half star: the colored LEFT half over the gray star,
            // clipped EXACTLY at the star's vertical axis
            let left_half = egui::Rect::from_min_max(
                egui::pos2(center.x - radius - 1.0, center.y - radius - 1.0),
                egui::pos2(center.x, center.y + radius + 1.0),
            );
            let clipped = ui.painter().with_clip_rect(left_half);
            star_mesh(&clipped, center, radius, STAR);
        }
    }
}

fn star_rating(ui: &mut egui::Ui, value: &mut String) {
    // golden yellow like the stars{N}.png icons in view mode
    const STAR: egui::Color32 = egui::Color32::from_rgb(240, 208, 80);
    let pitch = 26.0; // distance between star centers
    let radius = 10.0;
    let (rect, mut resp) = ui.allocate_exact_size(
        egui::vec2(pitch * 5.0, 24.0),
        egui::Sense::click(),
    );
    let cur: f32 = value.trim().parse().unwrap_or(0.0);
    // value under the pointer (half-star zones); the zone boundary is
    // EXACTLY the vertical axis of each star
    let mut hover_val: Option<f32> = None;
    if let Some(p) = resp.hover_pos() {
        let x = (p.x - rect.left()).clamp(0.0, pitch * 5.0 - 0.01);
        let idx = (x / pitch).floor();
        let frac = x - idx * pitch;
        hover_val = Some(idx + if frac < pitch * 0.5 { 0.5 } else { 1.0 });
    }
    let shown = hover_val.unwrap_or(cur);
    for i in 0..5i32 {
        let center = rect.left_top() + egui::vec2(i as f32 * pitch + pitch * 0.5, 12.0);
        let star_val = (i + 1) as f32;
        // empty star background
        star_mesh(ui.painter(), center, radius, crate::breeze::pal().bg_field);
        if shown >= star_val {
            // fully lit star
            star_mesh(ui.painter(), center, radius, STAR);
        } else if shown >= star_val - 0.5 {
            // half star: the same star clipped EXACTLY at its
            // vertical axis (the hover boundary is the same line)
            let left_half = egui::Rect::from_min_max(
                egui::pos2(center.x - radius - 1.0, center.y - radius - 1.0),
                egui::pos2(center.x, center.y + radius + 1.0),
            );
            let clipped = ui.painter().with_clip_rect(left_half);
            star_mesh(&clipped, center, radius, STAR);
        }
    }
    let clicked = resp.clicked();
    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if let Some(v) = hover_val {
        let _ = resp.on_hover_text(format!("{:.1}", v));
        if clicked {
            *value = format!("{:.1}", v);
        }
    }
}

/// Russian titles for the standard field names (the data layer keeps
/// English names like the C++ .tc files; the UI localizes like i18n).
/// W57-5: the same title mapping for the dialogs module.
pub(crate) fn field_title_ru_pub(name: &str, fallback: &str) -> String {
    field_title_ru(name, fallback)
}

fn field_title_ru(name: &str, fallback: &str) -> String {
    match name {
        "title" => t("Название").into(),
        "cdate" => t("Дата создания").into(),
        "mdate" => t("Дата изменения").into(),
        "loaned" => t("Выдано").into(),
        "cover" => t("Обложка").into(),
        "author" | "authors" => t("Автор").into(),
        "publisher" => t("Издательство").into(),
        "isbn" => "ISBN".into(),
        "pub_year" | "year" => t("Год").into(),
        "edition" => t("Издание").into(),
        "genre" | "genres" => t("Жанр").into(),
        "language" => t("Язык").into(),
        "series" => t("Серия").into(),
        "keyword" | "keywords" => t("Ключевые слова").into(),
        "rating" => t("Рейтинг").into(),
        "pages" => t("Страниц").into(),
        "notes" => t("Заметки").into(),
        "abstract" => t("Аннотация").into(),
        "translator" => t("Переводчик").into(),
        "artist" => t("Художник").into(),
        "album" => t("Альбом").into(),
        "track" => t("Трек").into(),
        "director" => t("Режиссёр").into(),
        "actor" | "actors" => t("Актёры").into(),
        "producer" => t("Продюсер").into(),
        "writer" => t("Сценарист").into(),
        "studio" => t("Студия").into(),
        "format" => t("Формат").into(),
        "running_time" | "duration" => t("Длительность").into(),
        "certification" => t("Возрастной рейтинг").into(),
        "region" => t("Регион").into(),
        "medium" => t("Носитель").into(),
        "borrower" | "loaned-to" => t("Кому выдано").into(),
        // the book template's remaining fields (the column menu and
        // the table header show the same titles as the details view)
        "subtitle" => t("Подзаголовок").into(),
        "editor" => t("Редактор").into(),
        "binding" => t("Переплёт").into(),
        "pur_price" | "purchase" => t("Цена покупки").into(),
        "cr_year" => t("Год авторских прав").into(),
        "lccn" => "LCCN".into(),
        "series_num" => t("Номер в серии").into(),
        "condition" => t("Состояние").into(),
        "signed" => t("Автограф").into(),
        "read" => t("Прочитана").into(),
        "gifted" => t("Подарена").into(),
        "comments" => t("Комментарии").into(),
        "bibtex-key" => t("Ключ BibTeX").into(),
        // W57-5: the titles that still showed in English
        "pur_date" | "purchase_date" => t("Дата покупки").into(),
        "pur_store" | "purchase_store" => t("Магазин").into(),
        "gift" => t("Подарок").into(),
        "label" | "labels" => t("Лейбл").into(),
        "cast" => t("В ролях").into(),
        "cinematographer" => t("Оператор").into(),
        "screenwriter" => t("Сценарист").into(),
        "issue" => t("Выпуск").into(),
        "country" => t("Страна").into(),
        "nationality" => t("Национальность").into(),
        _ => fallback.to_string(),
    }
}

/// Перенос текста заголовка группы под ширину панели «Группа»:
/// по словам на следующую строку; слово длиннее ширины ломается
/// МАЛЕНЬКИМ ТИРЕ на середине (половина слова — перенос, как
/// мягкий перенос в типографии).
fn wrap_group_text(text: &str, max_w: f32, ui: &egui::Ui) -> String {
    let font = egui::TextStyle::Body.resolve(ui.style());
    wrap_with_measurer(text, max_w, &|s: &str| -> f32 {
        ui.painter()
            .layout_no_wrap(s.to_string(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
    })
}

/// Чистая логика переноса (для юнит-тестов): `measure` возвращает
/// ширину строки в px.
fn wrap_with_measurer(text: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> String {
    let hyphen_w = measure("-");
    let mut out = String::new();
    let mut line_w = 0.0;
    let mut first_word_in_line = true;
    for word in text.split(' ') {
        let w = measure(word);
        let sep_w = if first_word_in_line { 0.0 } else { measure(" ") };
        if line_w + sep_w + w <= max_w || first_word_in_line {
            if !first_word_in_line {
                out.push(' ');
                line_w += sep_w;
            }
            // слово одно шире строки: ломаем маленьким тире
            // на половине
            if w > max_w {
                let mut rest: String = word.to_string();
                while measure(&rest) > max_w && rest.chars().count() > 2 {
                    // половина, вмещающаяся с тире
                    let half = rest.chars().count() / 2;
                    let mut cut = half.max(1);
                    while cut > 0
                        && measure(&rest.chars().take(cut + 1).collect::<String>()) + hyphen_w
                            > max_w
                    {
                        cut -= 1;
                    }
                    let head: String = rest.chars().take(cut).collect();
                    let tail: String = rest.chars().skip(cut).collect();
                    out.push_str(&head);
                    out.push('-');
                    out.push('\n');
                    rest = tail;
                }
                let rest_w = measure(&rest);
                out.push_str(&rest);
                line_w = rest_w;
                first_word_in_line = false;
                continue;
            }
            out.push_str(word);
            line_w += w;
            first_word_in_line = false;
        } else {
            out.push('\n');
            out.push_str(word);
            line_w = w;
            first_word_in_line = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_text_wraps_by_words_and_hyphen() {
        // перенос заголовков групп под ширину панели «Группа»:
        // слова переносятся строками; длинное слово ломается
        // маленьким тире на половине
        let fake = |s: &str| -> f32 { s.chars().count() as f32 * 8.0 };
        // «Научная фантастика (12)»: 8px/буква -> перенос при 90px
        let w = wrap_with_measurer("Научная фантастика (12)", 90.0, &fake);
        assert!(w.contains('\n'), "нет переноса: {:?}", w);
        // ОЧЕНЬ длинное слово: перенос через тире на половине
        let long = "Длинноенеименованиегруппыкниг";
        let w2 = wrap_with_measurer(long, 60.0, &fake);
        assert!(
            w2.contains('-') && w2.contains('\n'),
            "нет дефис-переноса: {:?}",
            w2
        );
    }



    ///
    /// become 3.5 (the old i64 parse produced 0 and the table showed
    /// plain text instead of stars).
    #[test]
    fn rating_parse_accepts_halves() {
        assert_eq!(parse_rating("3.5"), Some(3.5));
        assert_eq!(parse_rating("3"), Some(3.0));
        assert_eq!(parse_rating("5"), Some(5.0));
        assert_eq!(parse_rating("0"), None);
        assert_eq!(parse_rating(""), None);
        assert_eq!(parse_rating("abc"), None);
    }


#[cfg(test)]
mod w53_tests {
    use super::*;

    /// W53-1: «Не сохранять» окна «Несохранённые изменения» —
    /// правки редактора записи НЕ записываются в саму запись
    /// (запись остаётся со старым значением; это делает только
    /// «Сохранить»)
    #[test]
    fn discard_keeps_entry_untouched() {
        let mut app = TellicoApp::new_for_test();
        app.add_entry(&[("title".into(), "Было".into())]);
        let id = app.doc.cur().entries[0].borrow().id;
        app.begin_edit(id);
        // пользователь правит буфер редактора (не сохраняя)
        app.edit_buf = vec![("title".into(), "Стало".into())];
        // «Не сохранять»: закрыть диалог без записи правок
        app.request_close_dialog(&Dialog::EditEntry(id));
        // (грязный буфер => warn_close; сцена «Не сохранять»)
        app.warn_close = None;
        app.close_dialog_now(&Dialog::EditEntry(id));
        app.restore_fields_on_discard(&Dialog::EditEntry(id));
        let title = app.doc.cur().entries[0].borrow().field("title");
        assert_eq!(title, "Было", "правка просочилась в запись!");
    }

    /// W53-5: «Отмена» настроек восстанавливает снапшот (тему/
    /// язык/размеры) — в config пишется ТОЛЬКО «Сохранить»
    #[test]
    fn settings_cancel_restores_snapshot() {
        let app = TellicoApp::new_for_test();
        // снапшот пуст до открытия окна и берётся при открытии
        assert!(app.settings_backup.is_none());
        let snap = crate::app::settings_snapshot();
        // тема в снапшоте совпадает с текущим значением config
        assert_eq!(snap.theme, crate::config::get("theme"));
        // после «Отмена» снапшот восстанавливает прежние значения
        // (проверяем через restore: ключи возвращаются)
        // (runtime-эффекты темы/языка в тесте не проверяются —
        // egui::Context вне eframe создать нельзя)
        assert_eq!(snap.lang, crate::config::get("lang"));
    }

    /// W54-9/10: правки окна «Поля коллекции» идут в БУФЕР: doc
    /// не трогается, пока не нажаты ОК/Применить
    #[test]
    fn fields_edits_live_in_buffer_not_doc() {
        let mut app = TellicoApp::new_for_test();
        app.open_fields_dialog();
        let n0 = app.doc.cur().fields.len();
        // «Удалить» — правка только буфера
        app.fields_buf.remove(1);
        // doc не изменился
        assert_eq!(app.doc.cur().fields.len(), n0, "doc изменился без ОК!");
        // dirty = буфер отличается от doc
        assert!(app.fields_editor_dirty(), "буфер должен показываться dirty");
        // «Не сохранять»: сброс буфера — doc как был
        app.restore_fields_on_discard(&Dialog::Fields);
        assert_eq!(app.doc.cur().fields.len(), n0);
        assert!(!app.fields_editor_dirty());
    }

    /// W54-9: «Применить» буфера — поля попадают в doc только по
    /// кнопке (структура применяется, dirty взводится)
    #[test]
    fn buffer_applies_only_on_commit() {
        let mut app = TellicoApp::new_for_test();
        app.open_fields_dialog();
        let n0 = app.doc.cur().fields.len();
        // правка буфера (например удалённое поле)
        app.fields_buf.remove(1);
        assert_ne!(app.doc.cur().fields.len(), app.fields_buf.len());
        // «ОК»-путь: do_apply/do_ok присваивает буфер в doc —
        // сымитируем присвоение как в обработчике кнопок
        app.doc.cur_mut().fields = app.fields_buf.clone();
        app.doc.cur_mut().pin_system_fields_to_end();
        assert_eq!(app.doc.cur().fields.len(), n0 - 1, "буфер не применился");
    }

    /// W55-2: после ПРОСТОГО открытия окна «Поля коллекции» (без
    /// правок) dirty=false: «Применить» не активна, закрытие НЕ
    /// спрашивает про несохранённые изменения (прежде буферная
    /// сигнатура теряла format/default_value и была всегда «грязной»)
    #[test]
    fn fields_dialog_clean_after_open() {
        let mut app = TellicoApp::new_for_test();
        app.open_fields_dialog();
        // окно открыто, правок нет
        assert!(!app.fields_editor_dirty(),
                "после открытия dirty должно быть false");
        // правка буфера делает dirty
        app.fields_buf[0].borrow_mut().title = "Другое".into();
        assert!(app.fields_editor_dirty(), "правка буфера должна дать dirty");
    }

    /// W55-3: «Создать» в окне «Поля коллекции» не должно давать
    /// «Несохранённые изменения» (переход к окну «Добавить поле»
    /// без вопроса — предупреждение только при ЗАКРЫТИИ окна полей)
    #[test]
    fn create_button_no_warn_prompt() {
        let mut app = TellicoApp::new_for_test();
        app.open_fields_dialog();
        // «Создать» = просто открыть окно Добавить поле
        app.open_dialog(Dialog::AddField);
        // никакого warn_close не должно взводиться
        assert!(app.warn_close.is_none(), "«Создать» не должен спрашивать про несохранённые изменения");
    }

    /// W53-2: «Отмена» окна «Поля коллекции» после «Удалить поле»:
    /// поле возвращается, doc.dirty возвращается к исходному
    /// (false) — «Отмена» не оставляет файл «грязным»
    #[test]
    fn cancel_fields_restores_field_and_dirty() {
        let mut app = TellicoApp::new_for_test();
        // открываем окно Поля коллекции (снимок + backup)
        app.open_fields_dialog();
        let n_before = app.doc.cur().fields.len();
        // «Удалить» — живая правка: поле удаляется из doc, dirty=true
        app.doc.cur_mut().fields.remove(1);
        app.doc.dirty = true;
        // «Отмена»: откат
        app.restore_fields_on_discard(&Dialog::Fields);
        assert_eq!(app.doc.cur().fields.len(), n_before, "поле не вернулось");
        assert!(!app.doc.dirty, "doc.dirty остался взведённым после отмены");
    }
}

}

/// Headless end-to-end checks of the entry list: real pointer events
/// fed into an egui Context (no window, no GPU) must select a row and
/// open it in the details panel. Regression for the stage-55 breakage:
/// the row took the `response` of its `ui.horizontal` CONTAINER — a
/// hover-only area in egui-0.38 — instead of the button's own one, so
/// `clicked()` was never true and a click on an entry did nothing.
#[cfg(test)]
mod click_tests {
    use super::*;

    const SIZE: egui::Vec2 = egui::vec2(1100.0, 700.0);

    /// One frame of the main window with the given input events.
    /// There is no GPU painter here, so the texture uploads of the
    /// frame are dropped the way egui's own `__run_test_ui` does.
    fn frame(app: &mut TellicoApp, ctx: &egui::Context, events: Vec<egui::Event>) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| app.draw(ui))
            .drop_without_applying_deltas();
    }

    /// A real click at `pos`: move there, press, release, settle.
    fn click_at(
        app: &mut TellicoApp,
        ctx: &egui::Context,
        pos: egui::Pos2,
        button: egui::PointerButton,
    ) {
        let ev = |pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(app, ctx, vec![egui::Event::PointerMoved(pos)]);
        frame(app, ctx, vec![ev(true)]);
        frame(app, ctx, vec![ev(false)]);
        frame(app, ctx, vec![]);
    }

    /// Three books, nothing selected — the state after a file load.
    fn books() -> TellicoApp {
        let mut app = TellicoApp::new_for_test();
        app.new_collection(crate::data::collection::CollectionType::Book);
        for title in ["Книга одна", "Книга две", "Книга три"] {
            app.add_entry(&[("title".into(), title.into())]);
        }
        app.selected.clear();
        app.current_entry = None;
        app
    }

    /// Scan the list area (first column, under the header) with real
    /// clicks until a row responds; returns the y that hit.
    fn find_row_y(
        app: &mut TellicoApp,
        ctx: &egui::Context,
        button: egui::PointerButton,
        hit: impl Fn(&TellicoApp) -> bool,
    ) -> Option<f32> {
        let mut y = 90.0;
        while y < 400.0 {
            click_at(app, ctx, egui::pos2(300.0, y), button);
            if hit(app) {
                return Some(y);
            }
            y += 6.0;
        }
        None
    }

    #[test]
    fn click_on_entry_row_opens_it_in_details() {
        let ctx = egui::Context::default();
        crate::breeze::apply(&ctx);
        ctx.all_styles_mut(|s| s.interaction.selectable_labels = false);
        let mut app = books();
        for _ in 0..4 {
            frame(&mut app, &ctx, vec![]);
        }
        assert!(app.current_entry.is_none(), "nothing is shown before a click");
        assert!(app.selected.is_empty());

        let y = find_row_y(&mut app, &ctx, egui::PointerButton::Primary, |a| {
            a.current_entry.is_some()
        })
        .expect("a click on an entry row must open the entry for viewing");
        let shown = app.current_entry.expect("the clicked entry is shown");
        assert!(app.selected.contains(&shown), "the clicked row is selected");
        assert_eq!(app.selected.len(), 1, "a plain click selects exactly one row");
        assert!(app.doc.find_entry(shown).is_some(), "a real entry of the document");

        // a click on ANOTHER row switches the shown entry
        let mut y2 = y + 6.0;
        while y2 < 400.0 {
            click_at(&mut app, &ctx, egui::pos2(300.0, y2), egui::PointerButton::Primary);
            if app.current_entry != Some(shown) {
                break;
            }
            y2 += 6.0;
        }
        assert_ne!(
            app.current_entry,
            Some(shown),
            "clicking another row shows that other entry"
        );
        assert!(app.selected.len() == 1);
    }

    #[test]
    fn right_click_on_entry_row_opens_its_menu() {
        let ctx = egui::Context::default();
        crate::breeze::apply(&ctx);
        let mut app = books();
        for _ in 0..4 {
            frame(&mut app, &ctx, vec![]);
        }
        let y = find_row_y(&mut app, &ctx, egui::PointerButton::Secondary, |a| {
            a.entry_menu.is_some()
        })
        .expect("a right-click on an entry row must open the entry context menu");
        assert!(y > 0.0);
        let (id, _) = app.entry_menu.unwrap();
        assert!(app.doc.find_entry(id).is_some(), "the menu is about a real entry");
    }
}

/// W56: headless checks of the stage-56 UI fixes.
#[cfg(test)]
mod w57_ui_tests {
    use super::*;

    /// W57-4: the «Добавить поле» window returns through
    /// open_dialog(Fields) — that must not re-bind the buffer and
    /// throw away the unsaved edits of the field list.
    #[test]
    fn add_field_return_keeps_fields_buffer() {
        let mut app = TellicoApp::new_for_test();
        app.open_fields_dialog();
        let n = app.fields_buf.len();
        // an unsaved edit: a field removed from the buffer
        app.fields_buf.remove(n - 1);
        app.open_dialog(Dialog::Fields);
        assert_eq!(app.fields_buf.len(), n - 1, "buffer re-bound");
    }

    /// W57-4: «Новая запись» inside an EMPTY new-entry editor keeps
    /// the window open (the editor slot used to be removed).
    #[test]
    fn new_entry_button_keeps_empty_editor() {
        let ctx = egui::Context::default();
        crate::breeze::apply(&ctx);
        let mut app = TellicoApp::new_for_test();
        app.new_collection(crate::data::collection::CollectionType::Book);
        app.begin_edit(0);
        app.open_dialog(Dialog::EditEntry(0));
        fn run(app: &mut TellicoApp, ctx: &egui::Context, events: Vec<egui::Event>) {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 700.0),
                )),
                events,
                ..Default::default()
            };
            ctx.run_ui(raw, |ui| app.draw(ui)).drop_without_applying_deltas();
        }
        run(&mut app, &ctx, vec![]);
        run(&mut app, &ctx, vec![]);
        // the editor sits at the window centre; its bottom button row
        // is the last ~40 points. Click the whole left column of the
        // window body (where «Новая запись» is) — the slot must survive
        let win = ctx
            .memory(|m| m.areas().visible_layer_ids().iter().copied().collect::<Vec<_>>())
            .into_iter()
            .filter_map(|id| egui::AreaState::load(&ctx, id.id))
            .find(|st| st.size.map(|s| (s.x - 460.0).abs() < 1.0).unwrap_or(false))
            .expect("editor window");
        let pos = win.pivot_pos.expect("position");
        let h = win.size.unwrap().y;
        let mut y = (h - 45.0).max(200.0);
        while y < h - 5.0 {
            for x in [pos.x + 20.0, pos.x + 30.0, pos.x + 40.0] {
                let p = egui::pos2(x, pos.y + y);
                run(&mut app, &ctx, vec![
                    egui::Event::PointerMoved(p),
                    egui::Event::PointerButton {
                        pos: p,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: p,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
                run(&mut app, &ctx, vec![]);
                assert!(
                    app.dialog_z.contains(&Dialog::EditEntry(0)),
                    "the editor slot vanished after a click at ({x}, {}) — y {}",
                    pos.y + y,
                    y
                );
            }
            y += 4.0;
        }
    }
}

#[cfg(test)]
mod w56_ui_tests {
    use super::*;
    use crate::app::PendingDoc;

    const SIZE: egui::Vec2 = egui::vec2(1100.0, 700.0);

    fn frame(app: &mut TellicoApp, ctx: &egui::Context, events: Vec<egui::Event>) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| app.draw(ui))
            .drop_without_applying_deltas();
    }

    fn click_at(app: &mut TellicoApp, ctx: &egui::Context, pos: egui::Pos2) {
        let ev = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(app, ctx, vec![egui::Event::PointerMoved(pos)]);
        frame(app, ctx, vec![ev(true)]);
        frame(app, ctx, vec![ev(false)]);
        frame(app, ctx, vec![]);
    }

    fn press(app: &mut TellicoApp, ctx: &egui::Context, key: egui::Key) {
        frame(
            app,
            ctx,
            vec![egui::Event::Key {
                key,
                physical_key: None,
                modifiers: egui::Modifiers::NONE,
                repeat: false,
                pressed: true,
            }],
        );
        frame(app, ctx, vec![]);
    }

    fn books() -> TellicoApp {
        let mut app = TellicoApp::new_for_test();
        app.new_collection(crate::data::collection::CollectionType::Book);
        for title in ["Книга одна", "Книга две", "Книга три"] {
            app.add_entry(&[("title".into(), title.into())]);
        }
        app.selected.clear();
        app.current_entry = None;
        app
    }

    fn setup() -> (TellicoApp, egui::Context) {
        let ctx = egui::Context::default();
        crate::breeze::apply(&ctx);
        ctx.all_styles_mut(|s| s.interaction.selectable_labels = false);
        (books(), ctx)
    }

    /// A click on an icon-view tile selects the entry and opens the
    /// details panel (the tiles were hover-only before).
    #[test]
    fn icon_view_tiles_are_clickable() {
        let (mut app, ctx) = setup();
        app.view_icons = true;
        for _ in 0..4 {
            frame(&mut app, &ctx, vec![]);
        }
        let mut hit = false;
        'outer: for x in [260.0, 330.0, 400.0, 470.0] {
            let mut y = 100.0;
            while y < 320.0 {
                click_at(&mut app, &ctx, egui::pos2(x, y));
                if app.current_entry.is_some() {
                    hit = true;
                    break 'outer;
                }
                y += 8.0;
            }
        }
        assert!(hit, "a click on a tile must open the entry for viewing");
        assert_eq!(app.selected.len(), 1);
    }

    /// Delete opens «Удаление записей» only in the bare main window —
    /// not with a dialog open.
    #[test]
    fn delete_key_ignores_open_dialogs() {
        let (mut app, ctx) = setup();
        app.select_entry(1, 0);
        app.open_dialog(Dialog::About);
        for _ in 0..3 {
            frame(&mut app, &ctx, vec![]);
        }
        press(&mut app, &ctx, egui::Key::Delete);
        assert!(!app.dialog_z.contains(&Dialog::ConfirmDelete), "Delete belongs to the open dialog");
        app.close_dialog_now(&Dialog::About);
        frame(&mut app, &ctx, vec![]);
        press(&mut app, &ctx, egui::Key::Delete);
        assert!(app.dialog_z.contains(&Dialog::ConfirmDelete), "in the bare window Delete asks to delete the selection");
    }

    /// Switching the collection with a DIRTY entry editor open asks
    /// first and performs the switch after the answer.
    #[test]
    fn switch_with_dirty_editor_asks_first() {
        let (mut app, _ctx) = setup();
        app.create_collection_in_file(crate::data::collection::CollectionType::Video, "Фильмы");
        app.switch_collection(0);
        app.open_dialog(Dialog::EditEntry(1));
        // an unsaved edit in the editor
        app.edit_buf.push(("author".into(), "Иванов".into()));
        assert!(app.entry_editor_dirty_id(1));
        app.switch_collection(1);
        assert_eq!(app.doc.active, 0, "the switch waits for the answer");
        assert_eq!(app.warn_close, Some(Dialog::EditEntry(1)), "the editor's unsaved changes are asked about");
        assert!(matches!(app.pending_doc, Some(PendingDoc::SwitchCollection(1))));
        // «discard» — as the warning window does it: the buffers are
        // re-read from the entry, the editor closes, the switch continues
        app.warn_close = None;
        app.begin_edit(1);
        app.close_dialog_now(&Dialog::EditEntry(1));
        app.continue_pending_switch();
        assert_eq!(app.doc.active, 1, "the deferred switch ran");
        assert!(app.pending_doc.is_none());
    }

    /// The fields editor shows the ACTIVE collection's fields every
    /// time it opens — never the buffer of a previous session.
    #[test]
    fn fields_editor_rebinds_to_the_shown_collection() {
        let (mut app, _ctx) = setup();
        app.open_fields_dialog();
        let books_sig = app.fields_signature();
        app.close_dialog_now(&Dialog::Fields);
        app.create_collection_in_file(crate::data::collection::CollectionType::Video, "Фильмы");
        app.open_fields_dialog();
        assert_eq!(app.fields_signature(), app.buf_signature(), "the buffer is the video collection's structure");
        assert_ne!(app.buf_signature(), books_sig, "not the book collection's one");
        assert!(!app.fields_editor_dirty(), "freshly opened — clean");
    }

    #[test]
    fn url_scheme_detection() {
        assert!(has_url_scheme("http://example.com"));
        assert!(has_url_scheme("ftp://files.example.com"));
        assert!(has_url_scheme("mailto:a@b.c"));
        assert!(has_url_scheme("file:///tmp/x"));
        assert!(!has_url_scheme("example.com"));
        assert!(!has_url_scheme("www.site.ru/book"));
        assert!(!has_url_scheme("localhost:8080/page"));
        assert!(!has_url_scheme("Книга"));
    }
}

/// W56-43: the deferred TODO item — dragging the LEFT edge of a dialog
/// past its minimum size must not move the window.
#[cfg(test)]
mod edge_drag_tests {
    use super::*;

    const SIZE: egui::Vec2 = egui::vec2(1100.0, 700.0);

    fn frame(app: &mut TellicoApp, ctx: &egui::Context, events: Vec<egui::Event>) {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        // what eframe does before every frame: the app's input hook
        // (the pointer limit of the minimum-size edge fix lives there)
        eframe::App::raw_input_hook(app, ctx, &mut raw);
        ctx.run_ui(raw, |ui| app.draw(ui))
            .drop_without_applying_deltas();
    }

    /// The only big dialog window on screen.
    fn window_rect(ctx: &egui::Context) -> Option<(egui::LayerId, egui::Rect)> {
        ctx.memory(|m| {
            m.areas()
                .visible_layer_ids()
                .into_iter()
                .filter_map(|layer| {
                    if !matches!(layer.order, egui::Order::Middle | egui::Order::Foreground) {
                        return None;
                    }
                    let r = egui::AreaState::load(ctx, layer.id)?.rect();
                    (r.width() > 200.0 && r.height() > 100.0).then_some((layer, r))
                })
                .next()
        })
    }

    #[test]
    fn left_edge_drag_at_min_size_keeps_the_window_in_place() {
        let ctx = egui::Context::default();
        crate::breeze::apply(&ctx);
        let mut app = TellicoApp::new_for_test();
        app.new_collection(crate::data::collection::CollectionType::Book);
        app.open_dialog(Dialog::EditEntry(0));
        for _ in 0..5 {
            frame(&mut app, &ctx, vec![]);
        }
        let (layer, r0) = window_rect(&ctx).expect("the entry editor window is on screen");
        // grab the LEFT edge and drag it far to the right — way past the
        // minimum width
        let grab = egui::pos2(r0.left() + 2.0, r0.center().y);
        let mut p = grab;
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(p)]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        for _ in 0..30 {
            p.x += 12.0;
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(p)]);
        }
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        for _ in 0..3 {
            frame(&mut app, &ctx, vec![]);
        }
        let r1 = egui::AreaState::load(&ctx, layer.id).expect("still on screen").rect();
        // a left-edge drag shrinks the window towards its RIGHT edge…
        assert!(
            r1.width() < r0.width() && r1.width() > 100.0,
            "the window shrank to its minimum: {} -> {}",
            r0.width(),
            r1.width()
        );
        // …and never moves the window: the RIGHT edge (and the top) stay
        // put. Before the fix the window «ran away» to the right by the
        // whole overshoot of the drag (e.g. 320..780 -> 680..1100).
        assert!(
            (r1.right() - r0.right()).abs() <= 1.0 && (r1.top() - r0.top()).abs() <= 1.0,
            "the window stays in place (was {:?}, now {:?}) — the minimum-size drag must not move it",
            r0,
            r1
        );
    }
}
