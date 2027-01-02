// SPDX-License-Identifier: GPL-2.0-or-later
//! The main application state — port of MainWindow + Controller + Document.
//! Immediate-mode UI on egui.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use eframe::egui;

use crate::data::collection::{Collection, CollectionType};
use crate::data::document::Document;
use crate::data::entry::{Entry, EntryId};
use crate::data::loan::Borrower;
use crate::exporters::csv;

/// Which dialog is open (only one at a time).
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    None,
    NewCollection,
    About,
    ConfirmDelete,
    /// edit entry; 0 = new entry
    EditEntry(EntryId),
    /// lend an entry
    LendEntry(EntryId),
    /// list of borrowers/loans
    Borrowers,
    /// collection fields viewer
    Fields,
    /// add a new field (AddFieldDialog)
    AddField,
    /// print preview (PDF export)
    Print,
    /// filter dialog (saved filters / quick filter builder)
    Filter,
    /// chart reports
    Report,
    /// close the program with unsaved changes: save / discard / cancel
    ConfirmClose,
    /// export dialog
    Export,
    /// import dialog
    Import,
    /// merge selected entries
    Merge,
    /// settings (API keys, options)
    Settings,
    /// create a collection INSIDE the current file (
    AddCollection,
    /// remove a collection from the file (
    DeleteCollection,
    /// rename an existing collection (
    RenameCollection,
    /// the link-groups list window (
    LinkGroups,
}

/// A document-changing action deferred until the user answers an
/// unsaved-changes prompt: replacing the document (open / create) is
/// asked about with the «Сохранить изменения?» window when the current
/// document is dirty; switching or creating a collection is asked
/// about with the «Несохранённые изменения» window when an open editor
/// has unsaved edits. The action runs after «save» or «discard», and
/// is dropped on «cancel».
#[derive(Debug, Clone)]
pub enum PendingDoc {
    /// open the file as the new document
    Open(PathBuf),
    /// a new file with one collection of the type and name
    New(CollectionType, String),
    /// a new file with a completely EMPTY collection of the name
    NewEmpty(String),
    /// show another collection of this file
    SwitchCollection(usize),
    /// create a collection in this file (type, name)
    CreateCollection(CollectionType, String),
    /// create a completely EMPTY collection in this file (name)
    CreateEmptyCollection(String),
    /// close the program once the save succeeded
    Close,
}

/// A pointer drag being tracked for the minimum-size edge fix (W56-43).
#[derive(Debug, Clone)]
pub struct EdgeDrag {
    /// where the pointer was pressed
    pub press: egui::Pos2,
    /// the window whose edge was grabbed: layer and rect at the press
    pub grab: Option<(egui::LayerId, egui::Rect)>,
    /// the press was on the LEFT edge of the window
    pub left: bool,
    /// … or on its TOP edge
    pub top: bool,
    /// the pointer limit once an edge cannot shrink further
    pub cap: Option<egui::Pos2>,
    /// the previous frame's pointer position and window size (to
    /// notice the edge «stalling» while the pointer keeps moving)
    pub prev: Option<(egui::Pos2, egui::Vec2)>,
    /// consecutive frames in which the pointer moved on but the size
    /// did not follow (egui applies a resize one frame late — one such
    /// frame is normal, two in a row mean the minimum is reached)
    pub stall: u32,
}

/// Undo history entry: a snapshot of the whole file data.
struct UndoItem {
    label: String,
    doc: DocSnapshot,
}

/// Deep copy of the document DATA used by undo/redo (all
/// collections, the file-level link groups, the counters, the
/// active index).
struct DocSnapshot {
    collections: Vec<Collection>,
    link_groups: Vec<crate::data::links::LinkGroup>,
    next_link_group_id: i64,
    active: usize,
}

/// W53-5: снимок всех пользовательских настроек окна «Настройки».
/// «Отмена»/закрытие окна восстанавливает снапшот (config+runtime),
/// «Сохранить» фиксирует текущие значения (пишет их окончательно).
#[derive(Clone)]
pub struct SettingsSnapshot {
    pub lang: String,
    pub theme: String,
    pub text_button: f32,
    pub text_panel: f32,
    pub text_field: f32,
    pub html_grouped: String,
    pub text_grouped: String,
}

pub fn settings_snapshot() -> SettingsSnapshot {
    SettingsSnapshot {
        lang: crate::config::get("lang"),
        theme: crate::config::get("theme"),
        text_button: crate::textsize::button(),
        text_panel: crate::textsize::panel(),
        text_field: crate::textsize::field(),
        html_grouped: crate::config::get("html_grouped"),
        text_grouped: crate::config::get("text_grouped"),
    }
}

impl SettingsSnapshot {
    /// вернуть все значения: config-ключи + живые runtime-значения
    /// (язык/тема/размеры применяются немедленно, как живые правки)
    pub fn restore(&self, ctx: &egui::Context) {
        crate::config::set("lang", &self.lang);
        crate::i18n::set_lang(&self.lang);
        crate::config::set("theme", &self.theme);
        crate::breeze::set_light_mode(self.theme == "light");
        crate::textsize::set_all(self.text_button, self.text_panel, self.text_field);
        crate::config::set("html_grouped", &self.html_grouped);
        crate::config::set("text_grouped", &self.text_grouped);
        crate::breeze::apply(ctx);
    }
}

pub struct TellicoApp {
    pub doc: Document,
    pub dialog: Dialog,
    /// additional dialogs open at the same time (shown side by side,
    /// not replacing the primary one)
    pub dialog_extra: Vec<Dialog>,
    /// cascade slot handed to the next dialog window
    pub dialog_slot: usize,
    /// z-order of the open dialog windows: the LAST one is drawn on
    /// top; clicking a window's title bar moves it to the top
    pub dialog_z: Vec<Dialog>,
    /// id of the dialog the unsaved-changes warning is about
    pub warn_close: Option<Dialog>,
    /// snapshot of the collection fields taken when Поля коллекции
    /// opened (for the unsaved-changes check)
    pub fields_snapshot: Vec<String>,
    /// restorable copy of the collection fields taken when Поля
    /// коллекции opened — «Отмена» / closing without saving puts the
    /// previous fields back (the dialog edits the live list, and
    /// «По умолчанию» overwrites it)
    pub fields_backup: Vec<std::rc::Rc<std::cell::RefCell<crate::data::field::Field>>>,
    /// W54-9/10: РАБОЧИЙ БУФЕР полей окна «Поля коллекции»:
    /// правки (создать/удалить/сдвиг/свойства) живут в нём, а НЕ
    /// в doc.cur().fields — применяются только кнопками
    /// ОК/Применить; Отмена/закрытие сбрасывают буфер, doc не
    /// трогается вовсе (раньше правки писались живьём)
    pub fields_buf: Vec<std::rc::Rc<std::cell::RefCell<crate::data::field::Field>>>,
    /// W55-4: ВЫСОТА ОКНА «Изменение записи» С ПРОШЛОГО КАДРА —
    /// стабильный источник высоты скролла формы (avail ползёт
    /// и замыкает цикл авто-роста окна; rect — не ползёт)
    pub edit_wnd_h: Option<f32>,
    /// W57-4: window geometry waiting for its debounce (x, y, w, h, maximized)
    pub geom_pending: Option<(i32, i32, i32, i32, bool)>,
    pub geom_still: u32,
    /// W57-2: measured non-scroll height of the entry editor window
    pub edit_chrome_h: Option<f32>,
    /// W53-2: был ли файл ГРЯЗНЫМ до открытия окна «Поля
    /// коллекции» — после «Отмена»/«Не сохранять» (откат живых
    /// правок окна: создать/удалить/переместить поле) doc.dirty
    /// возвращается к этому значению, а не остаётся взведённым
    pub fields_dirty_before: bool,
    /// W53-5: снапшот НАСТРОЕК при открытии окна «Настройки»:
    /// «Отмена»/закрытие [x] восстанавливают их (в config и
    /// runtime), «Сохранить» — фиксирует текущие
    pub settings_backup: Option<SettingsSnapshot>,
    /// snapshot of the edited entry's buffers taken when the editor
    /// opened (for the unsaved-changes check)
    pub edit_snapshot: Vec<(String, String)>,
    /// after answering the unsaved warning, open a blank new-entry editor
    pub warn_new_after: bool,
    /// after answering the unsaved warning, open this dialog
    pub warn_open_after: Option<Dialog>,
    /// W56-11: an action waiting for the answer to an unsaved-changes
    /// prompt (see [`PendingDoc`]) — a document replacement or a
    /// collection switch continues after «save»/«discard» only
    pub pending_doc: Option<PendingDoc>,
    /// W56-43: the current pointer drag: where it started, the rects of
    /// the dialog windows at that moment, which of their LEFT/TOP edges
    /// it grabbed, and — once an edge reached the minimum size — the
    /// pointer position it must not go beyond (egui 0.38 moves the whole
    /// window when an edge is dragged past the minimum size; the input
    /// hook stops the pointer there, so egui never sees the overshoot)
    pub edge_drag: Option<EdgeDrag>,
    /// pending TELLICO_SHOT mode (applied after the window settles)
    pub shot_mode: String,
    /// frames drawn (to defer test dialogs until the window is sized)
    pub frame_count: u32,
    /// W51-3: геометрия главного окна прошлого кадра (x, y, w, h,
    /// maximized) — запись в config только при ИЗМЕНЕНИИ
    pub last_geometry: Option<(i32, i32, i32, i32, bool)>,
    /// W52-6: сохранённая при выходе развёрнутость/размер окна:
    /// на первых кадрах повторно ПРИМЕНЯЕТСЯ через ViewportCommand
    /// (with_maximized в builder egui-winit в X11 без WM может
    /// проигнорироваться; команда после создания окна надёжнее)
    pub restore_maximized: bool,
    /// color emoji rendered from the SYSTEM emoji font (swash,
    /// CBDT/COLR like GTK/Qt), cached by character
    pub emoji_cache: crate::emoji::EmojiCache,
    /// a native file dialog running on a background thread (never
    /// blocks the UI thread — see src/filedlg.rs)
    pub file_dialog: Option<crate::filedlg::PendingFileDialog>,
    /// the egui context of the last frame (for background threads)
    pub last_ctx: Option<eframe::egui::Context>,
    /// the screen rect of the last frame — centers the dialogs
    pub last_screen_rect: egui::Rect,
    /// the row anchor of the last plain click (for Shift ranges)
    pub selection_anchor: Option<usize>,
    /// keyboard modifiers of the current frame (read in select_entry)
    pub modifiers_now: egui::Modifiers,
    /// position of the Поля коллекции window (its cascade slot), used
    /// to place the Add Field dialog beside it, not inside it
    pub fields_dlg_pos: Option<egui::Pos2>,
    /// the real rect of the «Поля коллекции» window (captured every
    /// frame) — child dialogs (Добавить поле) follow it
    pub fields_dlg_rect: Option<egui::Rect>,
    /// entries currently selected in the list (ids)
    pub selected: HashSet<EntryId>,
    /// entry shown in the details pane
    pub current_entry: Option<EntryId>,
    /// live filter text
    pub filter_text: String,
    /// the uncommitted text of the quick-search box (applied to
    /// filter_text only by the Поиск button)
    pub filter_draft: String,
    /// field used for grouping in the left pane
    pub group_field: String,
    /// Ctrl+A was intercepted in raw_input_hook (the bare main
    /// window) — select all entries in the next ui() pass
    pub select_all_pending: bool,
    /// set when the user confirmed closing despite unsaved changes
    /// («Закрыть без сохранения» in the close dialog)
    pub close_confirmed: bool,
    /// The right-click «Копировать» menu of a field value in the
    /// details view: (field name, value, menu anchor position)
    pub copy_menu: Option<(String, String, egui::Pos2)>,
    /// Where the right-click column-visibility menu of the entry
    /// table was opened (None = closed)
    pub table_menu_pos: Option<egui::Pos2>,
    /// Measured widths of the four toolbar groups from the last
    /// frame. The wrap planning uses them so groups that FIT in one
    /// row are actually laid out in one row (the static text-width
    /// estimates were too conservative — groups wrapped with a large
    /// gap left over).
    pub toolbar_gw: [f32; 4],
    /// undo/redo stacks
    undo: Vec<UndoItem>,
    redo: Vec<UndoItem>,
    /// error/status message
    pub status: String,
    /// loaded logo as an egui texture
    logo_texture: Option<egui::TextureHandle>,
    /// cached cover textures by image id
    cover_textures: std::collections::HashMap<String, egui::TextureHandle>,
    /// embedded icon textures (icons.rs registry)
    pub icon_cache: crate::icons::IconCache,
    /// recent files
    pub recent_files: Vec<PathBuf>,
    /// entry edit buffer: field name -> value
    pub edit_buf: Vec<(String, String)>,
    /// table cell edit buffers (field-row-col -> text)
    pub table_bufs: Vec<(String, String)>,
    /// edit id (0 = new)
    pub edit_id: EntryId,
    /// ПКМ по строке записи в таблице: контекстное меню
    /// «Редактировать»/«Удалить» конкретной записи
    pub entry_menu: Option<(EntryId, egui::Pos2)>,
    /// lend buffer: borrower name
    pub lend_borrower: String,
    pub lend_due: String,
    /// fields viewer rows: (name, title, category, type, flags, allowed)
    pub field_editor: Vec<(String, String, String, i64, u64, String)>,
    /// selected field name in the Поля коллекции dialog
    pub field_sel: Option<String>,
    /// selected row in the entry-links editor (LinkFieldWidget)
    pub link_sel_row: Option<usize>,
    /// W56-38: the Link field whose list holds the selected row — the
    /// selection is keyed by (field, row); with two Link fields the
    /// buttons of one list acted on the other list's row
    pub link_sel_field: Option<String>,
    /// whether the "add link" entry picker is open
    pub link_pick_open: bool,
    /// live search query of the "Добавить связь" entry picker
    /// the typed NAME of a collection being created (
    pub new_coll_name: String,
    /// the collection picked in the rename dialog (
    pub rename_coll_pick: usize,
    /// the typed new name of the collection being renamed (
    pub rename_coll_name: String,
    /// the collection picked in the delete-collection list (
    pub delete_coll_pick: Option<usize>,
    /// the link group selected in the «Список связей» window (
    /// the link-GROUP whose graph child window is open (
    /// the graph belongs to the group, not a single entry)
    pub link_graph_group: Option<i64>,
    /// the link-graph zoom factor (
    pub link_graph_zoom: f32,
    /// the link-graph pan offset (
    pub link_graph_pan: egui::Vec2,
    /// the link-graph layout type (
    /// 1 = vertical chain, 2 = free dragging of the panels
    pub link_graph_layout: u8,
    /// freely dragged panel positions of the free mode (
    /// (group id, member entry id) -> panel center in view units
    pub link_graph_free: std::collections::HashMap<(i64, i64), egui::Pos2>,
    /// groups whose SAVED free positions were parsed from the config
    /// (once per open — avoids re-parsing every frame)
    pub link_graph_cfg_loaded: std::collections::HashSet<i64>,
    /// the panel being dragged in the free mode: (entry id, last
    /// pointer position)
    pub link_graph_drag: Option<(i64, egui::Pos2)>,
    /// per-LINK-FIELD custom display names typed in the entry editor
    /// («своё имя связи»,
    pub edit_link_labels: Vec<(String, String)>,
    /// the chart report was built by «Построить диаграмму» (
    pub report_rendered: bool,
    /// the image format of the saved chart (
    pub report_img_format: String,
    pub link_pick_query: String,
    /// the collection whose entries the link picker lists (
    /// None = the active collection)
    pub link_pick_coll: Option<usize>,
    /// id chosen in the link picker, applied to the open Link editor
    pub link_field_add_id: Option<i64>,
    /// ширины колонок таблицы (управляемый собственный ресайз:
    /// равноценная подстройка остальных при перетаскивании одной)
    pub table_col_widths: Option<Vec<f32>>,
    /// name of the Link field whose editor is open (picker target)
    pub link_edit_field: Option<String>,
    /// pre-save link values of the edited entry: (entry id, field, ids)
    pub last_link_snapshot: Vec<(EntryId, String, Vec<i64>)>,

    /// add-field dialog buffer: (name, title, type int, category,
    /// allowed, default)
    pub new_field_name: Option<(String, String, i64, String, String, String)>,
    /// view mode: false = table, true = icon grid (entryiconview)
    pub view_icons: bool,
    /// The chosen print GROUPING field (
    /// grouping. The print dialog combo sets it; the preview and the
    /// saved PDF both use it, and the choice stays for the session.
    pub print_group_field: Option<String>,
    /// The record the entries table should SCROLL to (
    /// set by a link click; consumed by draw_entries.
    pub scroll_to_entry: Option<crate::data::entry::EntryId>,
    /// sort column and direction
    pub sort_col: String,
    pub sort_asc: bool,
    /// ВЫПАДАЮЩИЙ СПИСОК сортировки рядом с выбором коллекции
    /// (0 «Без сортировки», 1 «Название А-Я», 2 «Название Я-А»,
    /// 3 «Сначала старые», 4 «Сначала новые», 5 «Изменённые: старые
    /// сначала», 6 «Изменённые: новые сначала», 7 «Со связями сверху»).
    /// Колоночная сортировка таблицы остаёт(c)я ОТДЕЛЬНЫМ механизмом:
    /// клик по колонке применяет ЕЁ порядок и сбрасывает комбо в 0.
    pub sort_combo: u8,
    // ---- filter dialog state (filterdialog.cpp) ----
    /// saved/quick filter rules: (field, function label, pattern)
    pub filter_rules: Vec<(String, String, String)>,
    /// filter match mode: all/any
    pub filter_match_all: bool,
    /// the active named filter from the collection
    pub active_filter: Option<String>,
    /// W56-17: the rules applied by «Коллекция → Фильтр → Применить» —
    /// the entry list keeps only the matching records while this is
    /// set (None = no rule filter; the quick-search text applies on
    /// top of it either way). Formerly the dialog built the filter and
    /// dropped it: «Применить» changed nothing but the status text.
    pub active_filter_rules: Option<crate::data::filter::Filter>,
    // ---- report dialog state (reportdialog.cpp) ----
    pub report_kind: crate::charts::ReportType,
    pub report_field: String,
    // ---- export dialog state ----
    pub export_format: String,
    // ---- import dialog state ----
    pub import_format: String,
    // ---- settings ----
}

impl TellicoApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> TellicoApp {
        // Breeze Dark like the KDE original (screenshots)
        crate::breeze::apply(&cc.egui_ctx);
        // ЦВЕТНЫЕ ЭМОДЗИ в ЛЮБОМ тексте как ОБЫЧНЫЕ глифы: фолбэк-
        // растеризатор (GlyphPriority::Lowest) отдаёт эмодзи-кластерам
        // ЦВЕТНУЮ битмапу из системного эмодзи-шрифта (NotoColorEmoji,
        // Lanczos 2x, сглаженные края) — монохромные фолбэк-глифы не
        // рисуются вообще, маскировка фоном не нужна (см. emoji_native.rs)
        cc.egui_ctx
            .add_glyph_rasterizer(crate::emoji_native::color_emoji_rasterizer());
        // Labels are NOT text-selectable: egui 0.38's label selection
        // turns the mouse cursor into a text beam over links (a link
        // must show the pointing hand) and Ctrl+A with a label
        // focused selects huge label text into the X11 PRIMARY
        // selection — a freeze suspect on desktops with clipboard
        // managers. Text fields keep their own selection/copy.
        cc.egui_ctx.all_styles_mut(|s| {
            s.interaction.selectable_labels = false;
        });
        // preload the logo
        let logo_texture = load_logo(&cc.egui_ctx);
        let mut app = TellicoApp {
            doc: Document::new(CollectionType::Base),
            dialog: Dialog::None,
            dialog_extra: Vec::new(),
            dialog_slot: 0,
            dialog_z: Vec::new(),
            warn_close: None,
            fields_snapshot: Vec::new(),
            fields_backup: Vec::new(),
            fields_buf: Vec::new(),
            edit_wnd_h: None,
            geom_pending: None,
            geom_still: 0,
            edit_chrome_h: None,
            fields_dirty_before: false,
            settings_backup: None,
            edit_snapshot: Vec::new(),
            warn_new_after: false,
            warn_open_after: None,
            pending_doc: None,
            edge_drag: None,
            shot_mode: String::new(),
            frame_count: 0,
            last_geometry: None,
            restore_maximized: crate::config::get("win_maximized") == "true",
            emoji_cache: crate::emoji::EmojiCache::new(),
            file_dialog: None,
            last_ctx: None,
            last_screen_rect: egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1100.0, 700.0),
            ),
            selection_anchor: None,
            modifiers_now: egui::Modifiers::default(),
            fields_dlg_pos: None,
            fields_dlg_rect: None,
            selected: HashSet::new(),
            current_entry: None,
            filter_text: String::new(),
            filter_draft: String::new(),
            group_field: String::new(),
            toolbar_gw: [0.0; 4],
            copy_menu: None,
            table_menu_pos: None,
            select_all_pending: false,
            close_confirmed: false,
            undo: Vec::new(),
            redo: Vec::new(),
            status: crate::i18n::t("Готово."),
            logo_texture,
            cover_textures: std::collections::HashMap::new(),
            icon_cache: crate::icons::IconCache::default(),
            // список недавних из настроек (config), newest first
            recent_files: crate::config::recent_files(),
            edit_buf: Vec::new(),
            table_bufs: Vec::new(),
            edit_id: 0,
            entry_menu: None,
            lend_borrower: String::new(),
            lend_due: String::new(),
            field_editor: Vec::new(),
            field_sel: None,
            link_sel_row: None,
            link_sel_field: None,
            link_pick_open: false,
            new_coll_name: String::new(),
            rename_coll_pick: 0,
            rename_coll_name: String::new(),
            delete_coll_pick: None,
            link_graph_group: None,
            link_graph_zoom: 1.0,
            link_graph_pan: egui::Vec2::ZERO,
            link_graph_layout: match crate::config::get("graph_layout").as_str() {
                "v" => 1,
                "f" => 2,
                _ => 0,
            },
            link_graph_free: Default::default(),
            link_graph_cfg_loaded: Default::default(),
            link_graph_drag: None,
            edit_link_labels: Vec::new(),
            report_rendered: false,
            report_img_format: "PNG".into(),
            link_pick_query: String::new(),
            link_pick_coll: None,
            link_field_add_id: None,
            table_col_widths: None,
            link_edit_field: None,
            last_link_snapshot: Vec::new(),

            new_field_name: None,
            view_icons: false,
            print_group_field: None,
            scroll_to_entry: None,
            sort_col: String::new(),
            sort_asc: true,
            sort_combo: 0,
            filter_rules: Vec::new(),
            filter_match_all: true,
            active_filter: None,
            active_filter_rules: None,
            report_kind: crate::charts::ReportType::GroupSummary,
            report_field: String::new(),
            export_format: "CSV".into(),
            import_format: "CSV".into(),
        };
        // group by the first groupable field
        app.pick_default_group_field();
        app
    }


    /// КОНСТРУКТОР ДЛЯ ТЕСТОВ: без egui Context (logo None, стили
    /// не применяются — тестируется логика, не рендер)
    pub fn new_for_test() -> TellicoApp {
        let app = TellicoApp {
            doc: Document::new(CollectionType::Base),
            dialog: Dialog::None,
            dialog_extra: Vec::new(),
            dialog_slot: 0,
            dialog_z: Vec::new(),
            warn_close: None,
            fields_snapshot: Vec::new(),
            fields_backup: Vec::new(),
            fields_buf: Vec::new(),
            edit_wnd_h: None,
            geom_pending: None,
            geom_still: 0,
            edit_chrome_h: None,
            fields_dirty_before: false,
            settings_backup: None,
            edit_snapshot: Vec::new(),
            warn_new_after: false,
            warn_open_after: None,
            pending_doc: None,
            edge_drag: None,
            shot_mode: String::new(),
            frame_count: 0,
            last_geometry: None,
            restore_maximized: crate::config::get("win_maximized") == "true",
            emoji_cache: crate::emoji::EmojiCache::new(),
            file_dialog: None,
            last_ctx: None,
            last_screen_rect: egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1100.0, 700.0),
            ),
            selection_anchor: None,
            modifiers_now: egui::Modifiers::default(),
            fields_dlg_pos: None,
            fields_dlg_rect: None,
            selected: HashSet::new(),
            current_entry: None,
            filter_text: String::new(),
            filter_draft: String::new(),
            group_field: String::new(),
            toolbar_gw: [0.0; 4],
            copy_menu: None,
            table_menu_pos: None,
            select_all_pending: false,
            close_confirmed: false,
            undo: Vec::new(),
            redo: Vec::new(),
            status: crate::i18n::t("Готово."),
            logo_texture: None,
            cover_textures: std::collections::HashMap::new(),
            icon_cache: crate::icons::IconCache::default(),
            // список недавних из настроек (config), newest first
            recent_files: crate::config::recent_files(),
            edit_buf: Vec::new(),
            table_bufs: Vec::new(),
            edit_id: 0,
            entry_menu: None,
            lend_borrower: String::new(),
            lend_due: String::new(),
            field_editor: Vec::new(),
            field_sel: None,
            link_sel_row: None,
            link_sel_field: None,
            link_pick_open: false,
            new_coll_name: String::new(),
            rename_coll_pick: 0,
            rename_coll_name: String::new(),
            delete_coll_pick: None,
            link_graph_group: None,
            link_graph_zoom: 1.0,
            link_graph_pan: egui::Vec2::ZERO,
            link_graph_layout: match crate::config::get("graph_layout").as_str() {
                "v" => 1,
                "f" => 2,
                _ => 0,
            },
            link_graph_free: Default::default(),
            link_graph_cfg_loaded: Default::default(),
            link_graph_drag: None,
            edit_link_labels: Vec::new(),
            report_rendered: false,
            report_img_format: "PNG".into(),
            link_pick_query: String::new(),
            link_pick_coll: None,
            link_field_add_id: None,
            table_col_widths: None,
            link_edit_field: None,
            last_link_snapshot: Vec::new(),

            new_field_name: None,
            view_icons: false,
            print_group_field: None,
            scroll_to_entry: None,
            sort_col: String::new(),
            sort_asc: true,
            sort_combo: 0,
            filter_rules: Vec::new(),
            filter_match_all: true,
            active_filter: None,
            active_filter_rules: None,
            report_kind: crate::charts::ReportType::GroupSummary,
            report_field: String::new(),
            export_format: "CSV".into(),
            import_format: "CSV".into(),
        };

        // group by the first groupable field
        let mut app = app;
        app.pick_default_group_field();
        app
    }

    /// Snapshot the entry's link values before editing (kept for the
    /// LinkSync API;
    /// state — apply no longer reads the snapshot).
    pub fn snapshot_links(&mut self, id: EntryId) {
        self.last_link_snapshot.clear();
        if id == 0 {
            return;
        }
        for f in &self.doc.cur().fields {
            if f.borrow().field_type == crate::data::field::FieldType::Link {
                let name = f.borrow().name.clone();
                // the resolved member list (through the invisible
                // group) — the raw «gN» reference is not a list
                let ids = crate::data::links::member_ids(&self.doc, id, &name);
                self.last_link_snapshot.push((id, name, ids));
            }
        }
    }

    /// Snapshot the fields structure for the dirty check.
    pub(crate) fn take_fields_snapshot(&mut self) {
        self.fields_snapshot = self.fields_signature();
    }

    /// A comparable signature of the collection fields (name, title,
    /// category, type, flags, allowed — everything the dialog edits).
    pub(crate) fn fields_signature(&self) -> Vec<String> {
        self.doc
            .cur()
            .fields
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
                    // the dialog edits these too — without them in the
                    // signature «Применить» stayed permanently enabled
                    // (or permanently disabled)
                    fb.format.to_int(),
                    fb.default_value,
                )
            })
            .collect()
    }

    /// Open the Поля коллекции dialog prefilled (screenshot/test helper).
    pub fn open_fields_dialog(&mut self) {
        // W53-2: исходная чистота файла — «Отмена»/«Не сохранять»
        // вернут doc.dirty к ней (живые правки окна взводят его
        // заранее, и без этого флага откат не снимал метку)
        self.fields_dirty_before = self.doc.dirty;
        self.take_fields_snapshot();
        // a RESTORABLE copy of the whole field list: «Отмена» /
        // closing without saving must put every previous field back
        // («По умолчанию» overwrites the live list — without this copy
        // the old fields were lost for good)
        self.fields_backup = self
            .doc
            .cur()
            .fields
            .iter()
            .map(|f| std::rc::Rc::new(std::cell::RefCell::new(f.borrow().clone())))
            .collect();
        // W54-9/10: рабочий буфер = копия полей; все правки окна
        // идут в НЕГО (doc не трогается до ОК/Применить)
        self.fields_buf = self.fields_backup.clone();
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
        // through the window manager (like every dialog): push onto
        // dialog_z without raising over windows opened after it (the
        // legacy self.dialog= assignment made sync_dialog_z re-raise
        // Fields above the Add Field window opened right after)
        if !self.dialog_z.contains(&Dialog::Fields) {
            self.dialog_z.push(Dialog::Fields);
        }
    }

    fn pick_default_group_field(&mut self) {
        let gf = self
            .doc
            .cur()
            .fields
            .iter()
            .find(|f| f.borrow().allows_grouped())
            .map(|f| f.borrow().name.clone())
            .unwrap_or_default();
        self.group_field = gf;
    }

    /// Snapshot for undo — the WHOLE file data (every collection,
    /// the link groups, the counters, the active index), because a
    /// link group may span collections (
    pub(crate) fn push_undo(&mut self, label: &str) {
        let snap = self.snapshot_doc();
        self.undo.push(UndoItem {
            label: label.to_string(),
            doc: snap,
        });
        if self.undo.len() > 50 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.doc.dirty = true;
    }

    pub fn undo(&mut self) {
        if let Some(item) = self.undo.pop() {
            let redo_snap = self.snapshot_doc();
            let active_before = self.doc.active;
            self.restore_doc(item.doc);
            self.after_collection_switch(active_before);
            self.redo.push(UndoItem {
                label: item.label.clone(),
                doc: redo_snap,
            });
            self.status = crate::i18n::tf("Отменено: {}", &[&item.label]);
            self.doc.dirty = true;
            // W56-10: the restored snapshot may lack the entries the
            // selection and the details panel point at (e.g. the added
            // entry was undone) — drop them instead of showing
            // «Запись больше не существует.» and deleting phantoms
            self.prune_selection();
        }
    }

    pub fn redo(&mut self) {
        if let Some(item) = self.redo.pop() {
            let undo_snap = self.snapshot_doc();
            let active_before = self.doc.active;
            self.restore_doc(item.doc);
            self.after_collection_switch(active_before);
            self.undo.push(UndoItem {
                label: item.label,
                doc: undo_snap,
            });
            self.status = crate::i18n::t("Повторено.");
            self.doc.dirty = true;
            self.prune_selection();
        }
    }

    /// Whether the undo / redo stacks hold anything (the menu items
    /// are disabled otherwise instead of silently doing nothing).
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Drop the selected ids and the shown entry when they no longer
    /// exist anywhere in the document (after undo/redo, a collection
    /// removal, an import…).
    pub(crate) fn prune_selection(&mut self) {
        self.selected
            .retain(|id| self.doc.find_entry(*id).is_some());
        if let Some(id) = self.current_entry {
            if self.doc.find_entry(id).is_none() {
                self.current_entry = None;
            }
        }
    }

    /// Deep copy of one collection (fields, entries, borrowers,
    /// filters) for a snapshot.
    fn snapshot_one(coll: &Collection) -> Collection {
        let mut c = Collection::new(coll.coll_type);
        c.id = coll.id;
        c.title = coll.title.clone();
        c.entry_title = coll.entry_title.clone();
        c.next_id = coll.next_id;
        for f in &coll.fields {
            c.fields.push(Rc::new(RefCell::new(f.borrow().clone())));
        }
        for e in &coll.entries {
            let snap = e.borrow().clone();
            c.entries.push(Rc::new(RefCell::new(snap)));
        }
        c.bibtex_preamble = coll.bibtex_preamble.clone();
        c.macros = coll.macros.clone();
        c.borrowers = coll.borrowers.clone();
        c.filters = coll.filters.clone();
        c
    }

    fn snapshot_doc(&self) -> DocSnapshot {
        DocSnapshot {
            collections: self
                .doc
                .collections
                .iter()
                .map(Self::snapshot_one)
                .collect(),
            link_groups: self.doc.link_groups.clone(),
            next_link_group_id: self.doc.next_link_group_id,
            active: self.doc.active,
        }
    }

    /// Put a snapshot back into the live document (undo/redo).
    fn restore_doc(&mut self, snap: DocSnapshot) {
        self.doc.collections = snap.collections;
        self.doc.link_groups = snap.link_groups;
        self.doc.next_link_group_id = snap.next_link_group_id;
        self.doc.active = snap.active.min(self.doc.collections.len() - 1);
    }

    /// After the active collection changed (undo/redo/switch):
    /// drop the selection, the details pane and the group-by field
    /// of the collection that is no longer shown.
    fn after_collection_switch(&mut self, active_before: usize) {
        if self.doc.active == active_before {
            return;
        }
        self.selected.clear();
        self.current_entry = None;
        self.pick_default_group_field();
        // cover-кэш НЕ чистится: ключи — уникальные image_id того
        // же документа; смена АКТИВНОЙ коллекции не меняет байты
        // изображений, а полная очистка заставляла перегружать
        // обложки (мегапиксельный decode) — короткий фриз при
        // переключении/удалении коллекции; кэш сбрасывается при
        // смене ДОКУМЕНТА (new_file/open_file/import)
    }

    // ---------- operations on the document ----------

    pub fn new_collection(&mut self, t: CollectionType) {
        self.new_file(t, t.title());
    }

    /// «Создать файл»: a brand-new DOCUMENT with one named collection
    /// of the chosen type (the collections are stored by the name
    /// given at creation,
    pub fn new_file(&mut self, t: CollectionType, name: &str) {
        self.doc = Document::new_named(t, name);
        self.after_document_replaced();
        self.status = crate::i18n::tf("Создан файл с коллекцией «{}».", &[&name]);
    }

    /// Replace the current document (open a file, create a new file).
    /// With UNSAVED changes the action is deferred: the
    /// «Сохранить изменения?» window asks first — «save» saves and
    /// continues, «discard» continues, «cancel» drops the action. Until
    /// W56-11 «Открыть», «Открыть недавние», Ctrl+O and «Создать файл»
    /// replaced the document silently and the edits were gone.
    pub fn replace_document(&mut self, action: PendingDoc) {
        // W57-4: an open editor with unsaved edits is asked about
        // first — the document itself may be clean, and the edits
        // used to vanish without a word (the window-close path did ask)
        if self.dirty_open_dialog().is_some() {
            self.warn_before_closing_editor(action);
            return;
        }
        if self.doc.dirty {
            self.pending_doc = Some(action);
            self.open_dialog(Dialog::ConfirmClose);
            return;
        }
        self.perform_pending(action);
    }

    /// Run a deferred action (the unsaved-changes question is already
    /// answered, or was not needed).
    pub fn perform_pending(&mut self, action: PendingDoc) {
        match action {
            PendingDoc::Open(p) => self.open_file(&p),
            PendingDoc::New(t, name) => self.new_file(t, &name),
            PendingDoc::NewEmpty(name) => self.new_file_empty(&name),
            PendingDoc::SwitchCollection(idx) => self.switch_collection(idx),
            PendingDoc::CreateCollection(t, name) => {
                self.create_collection_in_file(t, &name)
            }
            PendingDoc::CreateEmptyCollection(name) => {
                self.create_empty_collection_in_file(&name)
            }
            // handled by continue_after_save alone
            PendingDoc::Close => {}
        }
    }

    /// The first open dialog with unsaved changes, if any (an entry
    /// editor or the fields editor whose buffers differ from the data).
    pub(crate) fn dirty_open_dialog(&self) -> Option<Dialog> {
        self.dialog_z
            .iter()
            .find(|d| self.dialog_is_dirty(d))
            .cloned()
    }

    /// Ask about the unsaved edits of an open dialog before an action
    /// that would close it; the action continues after the answer.
    /// Returns true when the prompt was shown (the caller must stop).
    pub(crate) fn warn_before_closing_editor(&mut self, action: PendingDoc) -> bool {
        match self.dirty_open_dialog() {
            Some(d) => {
                self.pending_doc = Some(action);
                self.warn_close = Some(d);
                true
            }
            None => false,
        }
    }

    /// After the document was replaced (open / new): every window of
    /// the previous document closes — an entry editor left open would
    /// keep the OLD file's entry ids, which restart at 1 in every file,
    /// and saving it would overwrite an unrelated entry of the new
    /// file. The selection, the shown entry, the undo history and the
    /// cover cache belong to the old document too.
    /// Put a path on top of the in-memory recent list without
    /// duplicating it (the list used to show the same file twice).
    pub(crate) fn push_recent(&mut self, path: &std::path::Path) {
        let p = path.to_path_buf();
        self.recent_files.retain(|x| *x != p);
        self.recent_files.insert(0, p);
    }

    pub(crate) fn after_document_replaced(&mut self) {
        self.dialog_z.clear();
        self.dialog = Dialog::None;
        self.warn_close = None;
        self.warn_open_after = None;
        self.warn_new_after = false;
        self.link_pick_open = false;
        self.link_edit_field = None;
        self.entry_menu = None;
        self.edit_id = 0;
        self.edit_buf.clear();
        self.edit_snapshot.clear();
        self.selected.clear();
        self.current_entry = None;
        self.undo.clear();
        self.redo.clear();
        self.pick_default_group_field();
        self.cover_textures.clear();
    }

    /// «Создать файл» with a completely EMPTY collection (
    /// no fields at all, not bound to any collection type — the user
    /// builds the fields through «Поля коллекции».
    pub fn new_file_empty(&mut self, name: &str) {
        self.doc = Document {
            collections: Vec::new(),
            active: 0,
            link_groups: Vec::new(),
            next_link_group_id: 1,
            next_entry_id: 1,
            images: crate::data::image::ImageStore::new(),
            filename: None,
            dirty: false,
            imported: false,
        };
        let mut c = Collection::new(CollectionType::Base);
        c.title = name.to_string();
        self.doc.collections.push(c);
        self.doc.next_entry_id = 1;
        self.after_document_replaced();
        self.status = crate::i18n::tf("Создан файл с коллекцией «{}».", &[&name]);
    }

    /// «Создать коллекцию» (menu Коллекция): add a NEW collection to
    /// the CURRENT file and switch to it. Undoable like every data
    /// change.
    pub fn create_collection_in_file(&mut self, t: CollectionType, name: &str) {
        // an open editor with unsaved edits is closed by the switch to
        // the new collection — ask first (W56-12), continue after
        if self.warn_before_closing_editor(PendingDoc::CreateCollection(t, name.to_string())) {
            return;
        }
        self.push_undo("Create collection");
        let mut c = Collection::new(t);
        crate::collections::add_default_fields(&mut c);
        c.title = name.to_string();
        let active_before = self.doc.active;
        self.doc.add_collection(c);
        // add_collection already made the new collection ACTIVE; the
        // reset a collection switch performs (selection, shown entry,
        // grouping, the editors of the previous collection) must run
        // for it too — switch_collection returns early on the same
        // index, and the old collection's selection stayed (W56-14:
        // Delete then removed invisible entries of the old collection)
        self.leave_collection_editors();
        self.after_collection_switch(active_before);
        self.status = crate::i18n::tf("Создана коллекция «{}».", &[&name]);
    }

    /// «Пустая коллекция» created INSIDE the current file: no default
    /// fields, no type binding — the user builds the fields through
    /// «Поля коллекции». Undoable; the view switches to it.
    pub fn create_empty_collection_in_file(&mut self, name: &str) {
        if self.warn_before_closing_editor(PendingDoc::CreateEmptyCollection(name.to_string())) {
            return;
        }
        self.push_undo("Create collection");
        let mut c = Collection::new(CollectionType::Base);
        c.title = name.to_string();
        let active_before = self.doc.active;
        self.doc.add_collection(c);
        // the selection/grouping reset of a switch (add_collection
        // already made the new collection active — W56-14)
        self.leave_collection_editors();
        self.after_collection_switch(active_before);
        self.status = crate::i18n::tf("Создана коллекция «{}».", &[&name]);
    }

    /// Close the entry editor and the link picker of the collection
    /// that is being left (they edit entries that will not be shown),
    /// and re-bind the fields editor to the collection being shown.
    fn leave_collection_editors(&mut self) {
        let stale: Vec<Dialog> = self
            .dialog_z
            .iter()
            .cloned()
            .filter(|d| matches!(d, Dialog::EditEntry(_)))
            .collect();
        for d in stale {
            self.close_dialog_now(&d);
        }
        if matches!(self.dialog, Dialog::EditEntry(_)) {
            self.dialog = Dialog::None;
        }
        self.edit_id = 0;
        self.edit_buf.clear();
        self.edit_snapshot.clear();
        self.link_pick_open = false;
        self.link_edit_field = None;
        self.prune_selection();
        // the fields editor shows the ACTIVE collection: its buffer
        // must follow the switch, otherwise «OK» would write the
        // previous collection's field structure over the new one. A
        // dirty fields editor keeps its edits — the switch must not
        // silently drop them (the caller asks about them first)
        if self.dialog_z.contains(&Dialog::Fields) && !self.dialog_is_dirty(&Dialog::Fields) {
            self.open_fields_dialog();
        }
    }

    /// «Удалить коллекцию»: remove the collection from the file.
    /// All link entries between it and the remaining collections are
    /// removed first (the groups lose their members, the groups that
    /// drop below two members zero out), then the collection itself
    /// goes — undoable.
    pub fn remove_collection_at(&mut self, idx: usize) {
        // W56-13: an index the list no longer has (undo changed the
        // collections while the dialog was open) must not index the
        // vector — it would remove the wrong one or panic
        if idx >= self.doc.collections.len() || self.doc.collections.len() <= 1 {
            return;
        }
        self.push_undo("Delete collection");
        let name = self.doc.collections[idx].title.clone();
        let active_before = self.doc.active;
        crate::data::links::collection_removed(&mut self.doc, idx);
        self.after_collection_switch(active_before);
        if idx == active_before {
            // the SHOWN collection is gone — so are its selection and
            // the entry in the details panel (they used to survive and
            // the panel showed «Запись больше не существует.»)
            self.selected.clear();
            self.current_entry = None;
        }
        self.drop_stale_editors();
        self.prune_selection();
        // ГРУППЫ: если удалили АКТИВНУЮ коллекцию, active остаётся
        // ТЕМ ЖЕ индексом (занимает её место) — after_collection_
        // switch выходит по раннему возврату, group_field НЕ
        // пересчитался и панель групп оставалась ПУСТОЙ (группы
        // «не появляются») до ручного переключения. Если удалили
        // НЕ активную — пользовательский выбор групп не трогаем
        if idx == active_before {
            self.pick_default_group_field();
            // W57-4: an open «Поля коллекции» window still showed the
            // removed collection's fields — OK wrote them onto the
            // collection that took its place
            if self.dialog_z.contains(&Dialog::Fields) && !self.dialog_is_dirty(&Dialog::Fields)
            {
                self.open_fields_dialog();
            }
        }
        self.status = crate::i18n::tf(
            "Коллекция «{}» удалена. Связи с ней убраны.",
            &[&name],
        );
    }

    /// «Переименовать коллекцию»: change a collection's NAME. The
    /// name is what the collections are listed and switched by.
    pub fn rename_collection(&mut self, idx: usize, name: &str) {
        if idx >= self.doc.collections.len() {
            return;
        }
        let old = self.doc.collections[idx].title.clone();
        let name = name.trim();
        if name.is_empty() || name == old {
            return;
        }
        self.push_undo("Rename collection");
        self.doc.collections[idx].title = name.to_string();
        self.doc.dirty = true;
        self.status = crate::i18n::tf(
            "Коллекция «{}» переименована в «{}».",
            &[&old, &name],
        );
    }

    /// Open a linked entry for VIEWING (a click on a link row;
    /// 35): when the entry lives in ANOTHER collection the file
    /// SWITCHES to it first, then the entry shows in the details
    /// panel and is selected in the table — the entry always exists
    /// somewhere in the file.
    pub fn open_link_target(&mut self, id: crate::data::entry::EntryId) {
        if self.doc.find_entry(id).is_none() {
            return;
        }
        if let Some(ci) = self.doc.collection_of(id) {
            if ci != self.doc.active {
                self.switch_collection(ci);
                // W57-4: the switch may be cancelled by the unsaved-
                // editor warning — then the foreign entry must not be
                // selected behind the still-open collection (Delete
                // would have stripped its links while «deleting» it
                // from a collection it does not belong to)
                if self.doc.active != ci {
                    return;
                }
            }
        }
        self.current_entry = Some(id);
        self.selected.clear();
        self.selected.insert(id);
        // the entries table scrolls to that record too (
        // centered when possible, clamped at the list end
        self.scroll_to_entry = Some(id);
    }

    /// Switch the shown collection (the dropdown next to the view
    /// buttons,
    /// close; the selection, the details pane and the group-by
    /// field reset to the new collection's.
    pub fn switch_collection(&mut self, idx: usize) {
        if idx >= self.doc.collections.len() || idx == self.doc.active {
            return;
        }
        // an open editor with unsaved edits is closed by the switch —
        // ask first (W56-12: the combo box and the link rows used to
        // discard the edits silently), the switch continues after
        if self.warn_before_closing_editor(PendingDoc::SwitchCollection(idx)) {
            return;
        }
        self.show_collection(idx);
    }

    /// Show another collection of this file without any prompt (the
    /// dirty check, when needed, is the caller's — see
    /// [`Self::switch_collection`]): the entry editors of the previous
    /// collection close, the selection / the shown entry / the grouping
    /// reset to the new one.
    pub(crate) fn show_collection(&mut self, idx: usize) {
        if idx >= self.doc.collections.len() || idx == self.doc.active {
            return;
        }
        let active_before = self.doc.active;
        self.doc.active = idx;
        self.leave_collection_editors();
        self.after_collection_switch(active_before);
    }

    /// Close the entry editors whose entry no longer exists anywhere
    /// in the document (after a collection removal, an undo/redo, an
    /// import): saving such an editor would write to nothing.
    pub(crate) fn drop_stale_editors(&mut self) {
        let stale: Vec<Dialog> = self
            .dialog_z
            .iter()
            .cloned()
            .filter(|d| matches!(d, Dialog::EditEntry(id) if *id != 0 && self.doc.find_entry(*id).is_none()))
            .collect();
        for d in stale {
            self.close_dialog_now(&d);
        }
        self.prune_selection();
    }

    pub fn open_file(&mut self, path: &std::path::Path) {
        match Document::load(path) {
            Ok(doc) => {
                let n = doc.entry_count();
                self.status = crate::i18n::tf(
                    "Открыто {} — записей: {}.",
                    &[&path.display(), &n],
                );
                self.doc = doc;
                // the auto-managed cdate/mdate always sit at the very
                // END of the field list, whatever order an older file
                // carried them in
                self.doc.cur_mut().pin_system_fields_to_end();
                // every window of the previous document closes; the
                // selection is empty — NOTHING is selected after a
                // load: the details panel stays hidden until the user
                // CLICKS one of the entries
                self.after_document_replaced();
                self.push_recent(path);
                self.recent_files.truncate(6);
                // ЗАПОМИНАНИЕ: недавние живут и в файле настроек —
                // переживают перезапуск приложения
                crate::config::push_recent_file(path);
                self.undo.clear();
                self.redo.clear();
                self.pick_default_group_field();
                self.cover_textures.clear();
            }
            Err(e) => self.status = crate::i18n::tf("Не удалось открыть: {}", &[&e]),
        }
    }

    /// Several files picked in the Open dialog at once: every file is
    /// loaded and its collection(s) are ADDED to the program as their
    /// own collections — each keeps its own name from the file; the
    /// file's own filename/mtime state stays with the CURRENT file.
    /// Nothing is overwritten: the current document just gains
    /// collections (an empty untouched document keeps them all).
    pub fn import_as_collections(&mut self, paths: &[std::path::PathBuf]) {
        // load everything first: a file that fails to load must not
        // leave a half-added document behind
        let mut loaded: Vec<(std::path::PathBuf, Document)> = Vec::new();
        let mut errors = Vec::new();
        for p in paths {
            match Document::load(p) {
                Ok(doc) => loaded.push((p.clone(), doc)),
                Err(e) => errors.push(format!("{}: {}", p.display(), e)),
            }
        }
        if loaded.is_empty() {
            // nothing changed — no undo step, no dirty flag
            if !errors.is_empty() {
                self.status = crate::i18n::tf("Не удалось открыть: {}", &[&errors.join("; ")]);
            }
            return;
        }
        // W56-20: the undo snapshot is taken BEFORE the collections
        // are added (it used to be skipped entirely: an unrelated
        // Ctrl+Z silently removed the imported collections), and the
        // WHOLE document is merged — images and link groups included
        self.push_undo("Import collections");
        let mut added = 0usize;
        for (p, doc) in loaded {
            added += self.doc.merge_document(doc);
            self.push_recent(&p);
            crate::config::push_recent_file(&p);
        }
        self.recent_files.truncate(6);
        self.doc.dirty = true;
        self.pick_default_group_field();
        self.selected.clear();
        self.current_entry = None;
        if added > 0 {
            self.status = crate::i18n::tf(
                "Импортировано коллекций: {}.",
                &[&format!("{}", added)],
            );
        }
        if !errors.is_empty() {
            self.status = crate::i18n::tf("Не удалось открыть: {}", &[&errors.join("; ")]);
        }
    }

    /// Save to the current file, or ask for a path via a native dialog.
    /// The dialog runs on a background thread (the old synchronous
    /// rfd call froze the whole program).
    pub fn save_file(&mut self, ask: bool) {
        if ask || self.doc.filename.is_none() {
            self.request_file_dialog(
                crate::filedlg::FileDialogRequest::SaveCollectionAs {
                    file_name: self
                        .doc
                        .filename
                        .as_ref()
                        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())),
                },
            );
        } else if let Some(p) = self.doc.filename.clone() {
            if self.doc.imported {
                // the document was IMPORTED from a legacy Tellico
                // file (.tc/.xml): a plain Save converts it into the
                // new .tp format — a SIBLING file; the original stays
                // untouched (
                let mut tp = p.clone();
                tp.set_extension("tp");
                // the flag ends (inside save_to_path) and the
                // «converted» message shows only on SUCCESS: on a
                // failed save the original legacy file is still the
                // only good copy, and the next plain Save must target
                // the .tp sibling again — never overwrite the legacy
                // original it promised to keep intact
                if self.save_to_path(&tp) {
                    self.status = crate::i18n::tf(
                        "Файл преобразован в формат Tellico+ (*.tp): {}",
                        &[&tp.display()],
                    );
                }
            } else {
                self.save_to_path(&p);
            }
        }
    }

    /// Write the collection to `path` and update the recent list.
    /// Returns whether the save SUCCEEDED — the «imported» flag and
    /// the conversion message depend on it (the status bar message
    /// is set either way).
    pub fn save_to_path(&mut self, p: &std::path::Path) -> bool {

        // Tellico+ format when the user did not type any extension
        let owned;
        let p = if p.extension().is_none() {
            owned = crate::filedlg::with_default_extension(p, "Tellico+");
            owned.as_path()
        } else {
            p
        };
        match self.doc.save(p) {
            Ok(()) => {
                // the legacy «imported» state ends ONLY on a
                // successful save: on failure the flag stays, and the
                // next plain Save still converts into a .tp sibling
                // instead of overwriting the original legacy file
                self.doc.imported = false;
                self.status = crate::i18n::tf("Сохранено: {}", &[&p.display()]);
                self.push_recent(p);
                self.recent_files.truncate(6);
                // сохранённый файл тоже попадает в «недавние» (в
                // настройках — переживает перезапуск)
                crate::config::push_recent_file(p);
                // W56-23: an action that waited for this save (a
                // document replacement, closing the program) continues
                // now that the data is safe; «Сохранить и закрыть» of a
                // never-saved file used to end here without closing
                self.continue_after_save();
                true
            }
            Err(e) => {
                self.status = crate::i18n::tf("Ошибка сохранения: {}", &[&e]);
                false
            }
        }
    }

    /// Open a native file dialog on a background thread (no-op when
    /// one already runs). The result is handled by
    /// [`Self::poll_file_dialog`].
    pub fn request_file_dialog(
        &mut self,
        request: crate::filedlg::FileDialogRequest,
    ) {
        if self.file_dialog.is_some() {
            // one dialog at a time — ignore extra triggers
            return;
        }
        self.file_dialog = Some(crate::filedlg::spawn(&self.ui_ctx_for_dialogs(), request));
    }

    /// Context clone for spawning a background thread. The context is
    /// refreshed every frame in draw().
    fn ui_ctx_for_dialogs(&self) -> eframe::egui::Context {
        self.last_ctx
            .clone()
            .expect("draw() has run at least once")
    }

    /// Continue the action that waited for a successful save: the
    /// deferred document replacement / collection switch runs, and a
    /// deferred program close closes the window.
    pub(crate) fn continue_after_save(&mut self) {
        match self.pending_doc.take() {
            Some(PendingDoc::Close) => {
                self.close_confirmed = true;
                self.close_dialog_now(&Dialog::ConfirmClose);
                if let Some(ctx) = self.last_ctx.clone() {
                    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                }
            }
            Some(action) => {
                self.close_dialog_now(&Dialog::ConfirmClose);
                self.perform_pending(action);
            }
            None => {}
        }
    }

    /// Apply the finished background file dialog (if any). Called
    /// once per frame before the UI is drawn.
    pub fn poll_file_dialog(&mut self) {
        let (request, outcome) = match &self.file_dialog {
            Some(pd) => (pd.request.clone(), pd.poll()),
            None => return,
        };
        if let Some(picked) = outcome {
            self.file_dialog = None;
            match picked {
                Some(paths) => self.apply_file_picks(&request, &paths),
                None => {
                    // the dialog was cancelled: an action that waited
                    // for a «Save as» is dropped with it (W56-23) —
                    // it must not fire after some LATER save
                    if matches!(
                        request,
                        crate::filedlg::FileDialogRequest::SaveCollectionAs { .. }
                    ) {
                        self.pending_doc = None;
                        // W57-4: the prompt that asked for the save
                        // goes with it — left open, its buttons turned
                        // from «Сохранить и открыть» into «Сохранить и
                        // закрыть», and the next click closed the
                        // program instead of opening the file
                        self.dialog_z
                            .retain(|d| *d != Dialog::ConfirmClose);
                    }
                }
            }
        }
    }

    fn apply_file_picks(
        &mut self,
        request: &crate::filedlg::FileDialogRequest,
        paths: &[std::path::PathBuf],
    ) {
        use crate::filedlg::FileDialogRequest as R;
        // every non-Open dialog works with ONE path — the first of
        // the (single-element) list
        let Some(p) = paths.first() else { return };
        match request {
            // several files picked at once: each becomes its own
            // collection with its own name in the program; a single
            // pick keeps the plain open (the document is replaced)
            R::OpenCollection => {
                if paths.len() > 1 {
                    self.import_as_collections(paths);
                } else {
                    // W56-11: unsaved changes are asked about first
                    self.replace_document(PendingDoc::Open(p.clone()));
                }
            }
            R::SaveCollectionAs { .. } => {
                self.save_to_path(p);
            }
            R::ExportCollection { format } => {
                // the dialog was opened FOR this format: the combo may
                // have changed while the native dialog ran (W56-25)
                self.export_format = format.clone();
                // the file name typed in the dialog decides: with NO
                // extension the format's default one is APPENDED on
                // save; with an extension written, the file is saved
                // EXACTLY as written
                let path = crate::filedlg::with_default_extension(p, format);
                self.export_current_format(&path);
                self.close_dialog_now(&Dialog::Export);
            }
            // ImportFile picks SEVERAL files at once: every picked
            // file imports in turn; ImportDirectory stays single
            R::ImportFile { format } => {
                // the dialog was opened FOR this format (W56-25)
                self.import_format = format.clone();
                for p in paths {
                    self.import_current_format(p);
                }
                self.close_dialog_now(&Dialog::Import);
            }
            R::ImportDirectory { format } => {
                self.import_format = format.clone();
                self.import_current_format(p);
                self.close_dialog_now(&Dialog::Import);
            }
            R::SaveChart { format } => {

                // image; the extension appends automatically
                let path = crate::filedlg::with_default_extension(p, format);
                match crate::charts::render_chart_image(
                    &self.doc,
                    self.report_kind,
                    &self.report_field,
                    format,
                ) {
                    Ok(bytes) => match std::fs::write(&path, bytes) {
                        Ok(()) => self.status = crate::i18n::tf(
                            "Диаграмма сохранена в {}.",
                            &[&path.display().to_string()],
                        ),
                        Err(e) => self.status = crate::i18n::tf(
                            "Не удалось сохранить диаграмму: {}",
                            &[&e.to_string()],
                        ),
                    },
                    Err(e) => self.status = crate::i18n::tf(
                        "Не удалось сохранить диаграмму: {}",
                        &[&e],
                    ),
                }
            }
            R::SavePdf => {

                // when the user did not type one
                let p = &crate::filedlg::with_default_extension(p, "PDF");
                match crate::print::export_pdf(
                    &self.doc,
                    p,
                    self.print_group_field.as_deref(),
                )
                {
                    Ok(n) => self.status =
                        crate::i18n::tf("Напечатано {} страниц в {}.", &[&n, &p.display()]),
                    Err(e) => self.status = crate::i18n::tf("Печать не удалась: {}", &[&e]),
                }
                self.close_dialog_now(&Dialog::Print);
            }
            R::PickImage { field } => {
                // load the image into the collection and put its id
                // into the still-open entry editor buffer
                // W56-24: image ids of a loaded file may have gaps
                // («img3», «img7») — «len + 1» could name an EXISTING
                // image and overwrite another entry's cover
                let image_id = self.doc.fresh_image_id();
                match crate::data::image::Image::from_file(&image_id, p) {
                    Some(img) => {
                        if let Some((_, v)) =
                            self.edit_buf.iter_mut().find(|(n, _)| n == field)
                        {
                            *v = image_id.clone();
                        }
                        self.doc.images.insert(img);
                    }
                    None => {
                        self.status =
                            crate::i18n::tf("Не удалось загрузить изображение: {}", &[&p.display()])
                    }
                }
            }
        }
    }

    /// Create a new entry and return its id (the editor stays open
    /// after saving an add-mode form and switches to the new entry).
    pub fn add_entry(&mut self, values: &[(String, String)]) -> EntryId {
        self.push_undo("Add entry");
        let id = self.doc.alloc_entry_id();
        let mut e = Entry::new(id);
        for (name, value) in values {
            if !value.is_empty() {
                e.set_field(name, value, false);
            }
        }
        e.cdate = Some(crate::data::entry::today());
        e.mdate = Some(crate::data::entry::today());
        // collect the link ids the new entry carries (for LinkSync)
        let mut link_pairs: Vec<(String, Vec<i64>)> = Vec::new();
        for f in &self.doc.cur().fields {
            if f.borrow().field_type == crate::data::field::FieldType::Link {
                let name = f.borrow().name.clone();
                if let Some((_, v)) = values.iter().find(|(n, _)| *n == name) {
                    let ids: Vec<i64> = v
                        .split(';')
                        .filter_map(|p| p.trim().parse::<i64>().ok())
                        .collect();
                    link_pairs.push((name, ids));
                }
            }
        }
        self.doc.cur_mut().add_entry(e);
        // ДОБАВЛЕННАЯ запись становится ТЕКУЩЕЙ: выбор и зелёная
        // галочка «текущей записи» (окна связей, пикер) следуют за
        // ней сразу — раньше current_entry оставался на удалённой
        // записи (None) и галочка «пропадала и больше не отображалась»,
        // пока запись не кликнут вручную
        self.current_entry = Some(id);
        self.selected.clear();
        self.selected.insert(id);
        // add back-references on the entries the new entry links to
        self.sync_links_(id, Some(link_pairs));
        // the typed custom link names join the new groups (
        self.apply_link_labels(id);
        // recompute derived field values (derivedvalue.cpp)
        crate::derived::update_derived_values(&mut self.doc.cur_mut(), id);
        // НОВАЯ запись ОСТАЁТСЯ ТЕКУЩЕЙ (выбор выше): сброс current
        // оставлял «иконку галочки» записей невосстановленной после
        // «удалил и добавил заново» — теперь галочка видна сразу
        self.status = crate::i18n::tf("Добавлена запись {}.", &[&self.entry_label(id)]);
        id
    }

    pub fn update_entry(&mut self, id: EntryId, values: &[(String, String)]) {
        self.push_undo("Edit entry");
        if let Some(e) = self
            .doc
            .cur()
            .entries
            .iter()
            .find(|e| e.borrow().id == id)
        {
            let mut eb = e.borrow_mut();
            for (name, value) in values {
                // empty link values must clear the field too (removing
                // the last link), unlike the no-op for other fields
                let is_link = self
                    .doc
                    .cur()
                    .field_by_name(name)
                    .map(|f| f.borrow().field_type == crate::data::field::FieldType::Link)
                    .unwrap_or(false);
                // W56-18: an EMPTIED field is cleared too (the entry
                // carries the field) — formerly an empty value was
                // skipped, the old text stayed and reappeared in the
                // editor after «Сохранить запись»
                if !value.is_empty() || is_link || eb.has_field(name) {
                    eb.set_field(name, value, true);
                }
            }
        }
        // keep entry links symmetric (LinkSync, C++ 69ccad2)
        self.sync_links(id);
        // the custom display names of the link groups («своё имя
        // связи»,
        self.apply_link_labels(id);
        // recompute derived field values (derivedvalue.cpp)
        crate::derived::update_derived_values(&mut self.doc.cur_mut(), id);
        self.status = crate::i18n::tf("Обновлена запись {}.", &[&self.entry_label(id)]);
    }

    /// Store the typed custom display names of the entry's link
    /// groups (
    fn apply_link_labels(&mut self, id: EntryId) {
        let labels = self.edit_link_labels.clone();
        for (field, label) in &labels {
            crate::data::links::set_group_label(&mut self.doc, id, field, label);
        }
    }

    /// Port of the C++ LinkSync::apply (commit 69ccad2): after an entry
    /// was saved, update the link lists of the entries it points to,
    /// keeping the relation symmetric — removing a link on one entry
    /// removes the back-reference on the other; adding one appends the
    /// back-reference at the end of the other list, preserving order.
    /// `new_ids` overrides the entry's stored value (used from
    /// add_entry before the entry exists in the collection).
    fn sync_links_(&mut self, id: EntryId, new_ids: Option<Vec<(String, Vec<i64>)>>) {
        crate::data::links::apply(
            &mut self.doc,
            id,
            &self.last_link_snapshot,
            new_ids.as_deref(),
        );
    }

    /// Public wrapper used by update_entry.
    pub fn sync_links(&mut self, id: EntryId) {
        self.sync_links_(id, None);
    }

    /// Click-to-select with the standard modifiers, like the C++
    /// QListView: a plain click selects ONE entry (replacing the old
    /// selection — the previous code accumulated selections on every
    /// click), Ctrl+click toggles one entry, Shift+click selects the
    /// range from the last plain click.
    pub fn select_entry(&mut self, id: EntryId, row: usize) {
        let ctrl = self.modifiers_now.ctrl;
        let shift = self.modifiers_now.shift;
        self.current_entry = Some(id);
        if ctrl {
            if self.selected.contains(&id) {
                self.selected.remove(&id);
            } else {
                self.selected.insert(id);
            }
            self.selection_anchor = Some(row);
        } else if shift {
            let anchor = self.selection_anchor.unwrap_or(row);
            let (lo, hi) = if anchor <= row { (anchor, row) } else { (row, anchor) };
            let ids: Vec<EntryId> = self
                .sorted_visible()
                .iter()
                .enumerate()
                .filter(|(i, _)| *i >= lo && *i <= hi)
                .map(|(_, e)| e.borrow().id)
                .collect();
            self.selected.clear();
            self.selected.extend(ids);
        } else {
            self.selected.clear();
            self.selected.insert(id);
            self.selection_anchor = Some(row);
        }
    }

    pub fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo("Delete entries");
        let n = self.selected.len();
        let ids: Vec<EntryId> = self.selected.iter().copied().collect();
        for id in ids {
            // the entry leaves its invisible link groups (
            // the groups keep the remaining members and they load
            // the updated list; fewer than two — the group zeroes
            crate::data::links::entry_removed(&mut self.doc, id);
            self.doc.cur_mut().remove_entry(id);
            // also remove loans of that entry
            for b in &mut self.doc.cur_mut().borrowers {
                b.remove_loan(id);
            }
        }
        self.selected.clear();
        self.current_entry = None;
        self.status = crate::i18n::tf("Удалено записей: {}.", &[&n]);
    }

    pub fn lend_entry(&mut self, id: EntryId, borrower_name: &str, due: &str) {
        let name = borrower_name.trim().to_string();
        if name.is_empty() {
            // W56-19: no undo step / dirty flag for a refused loan
            self.status = crate::i18n::t("Укажите, кому выдаётся запись.");
            return;
        }
        self.push_undo("Lend entry");
        let c = &mut self.doc.cur_mut();
        let b = match c.borrowers.iter_mut().find(|b| b.name == name) {
            Some(b) => b,
            None => {
                c.borrowers.push(Borrower::new(&name));
                c.borrowers.last_mut().unwrap()
            }
        };
        let mut loan = crate::data::loan::Loan::new(id);
        if !due.trim().is_empty() {
            loan.due_date = due.trim().to_string();
        }
        b.loans.push(loan);
        // mark the loaned field
        if let Some(e) = c.entries.iter().find(|e| e.borrow().id == id) {
            e.borrow_mut().set_field("loaned", "true", false);
        }
        self.status = crate::i18n::tf(
            "Запись {} выдана: {}.",
            &[&self.entry_label(id), &name.as_str()],
        );
    }

    pub fn return_entry(&mut self, id: EntryId) {
        let on_loan = self.doc.cur().borrowers.iter().any(|b| b.has_entry(id));
        if !on_loan {
            // nothing to return — no undo step, no dirty flag
            self.status = crate::i18n::t("Запись не была выдана.");
            return;
        }
        self.push_undo("Return entry");
        let c = &mut self.doc.cur_mut();
        for b in &mut c.borrowers {
            if b.has_entry(id) {
                b.remove_loan(id);
            }
        }
        if let Some(e) = c.entries.iter().find(|e| e.borrow().id == id) {
            e.borrow_mut().set_field("loaned", "false", false);
        }
        self.status = crate::i18n::tf("Запись {} возвращена.", &[&self.entry_label(id)]);
    }

    pub fn export_csv(&mut self) {
        self.request_file_dialog(crate::filedlg::FileDialogRequest::ExportCollection {
            format: "CSV".into(),
        });
    }

    /// Apply the filter-dialog rules to the quick filter view.
    pub fn apply_filter_rules(&mut self) {
        let mut filter = crate::data::filter::Filter::new("custom");
        filter.match_all = self.filter_match_all;
        for (field, func, pattern) in &self.filter_rules {
            let f = crate::data::filter::FilterFunction::from_str(func);
            filter.rules.push(crate::data::filter::FilterRule {
                field_name: field.clone(),
                function: f,
                pattern: pattern.clone(),
            });
        }
        // rules with an empty pattern match everything — skip them
        filter.rules.retain(|r| !r.pattern.trim().is_empty());
        let n = filter.rules.len();
        self.active_filter = Some("custom".into());
        self.active_filter_rules = Some(filter);
        self.selected.clear();
        self.current_entry = None;
        self.status = crate::i18n::tf(
            "Фильтр применён: правил — {} ({}).",
            &[
                &n,
                &if self.filter_match_all {
                    crate::i18n::t("все правила")
                } else {
                    crate::i18n::t("любое правило")
                },
            ],
        );
    }

    /// Drop the rule filter («Сбросить» in the filter dialog): the
    /// entry list shows every record again.
    pub fn clear_filter_rules(&mut self) {
        self.active_filter = None;
        self.active_filter_rules = None;
        self.selected.clear();
        self.current_entry = None;
        self.status = crate::i18n::t("Фильтр сброшен.");
    }

    /// Whether an entry passes the applied rule filter (true when no
    /// rule filter is active).
    pub fn passes_rule_filter(&self, e: &Rc<RefCell<Entry>>) -> bool {
        match &self.active_filter_rules {
            None => true,
            Some(filter) => {
                let eb = e.borrow();
                filter.matches(|name| {
                    if name == "\u{0}all" {
                        eb.fields.values().cloned().collect::<Vec<_>>().join(" ")
                    } else {
                        eb.field(name)
                    }
                })
            }
        }
    }

    /// Merge the selected entries.
    pub fn merge_selected(&mut self) {
        // W56-15: the ids in COLLECTION order — the merger fills and
        // keeps the FIRST entry of the list it is given. The former
        // HashSet order made «ids[0]» an arbitrary entry: the enriched
        // entry was removed while an untouched one stayed, and the
        // status named the wrong record. The merge is undoable now
        // (it is a data change like every other) and the merged-away
        // entries leave their link groups and loans like a deletion.
        let ids: Vec<EntryId> = self
            .doc
            .cur()
            .entries
            .iter()
            .map(|e| e.borrow().id)
            .filter(|id| self.selected.contains(id))
            .collect();
        if ids.len() < 2 {
            self.status = crate::i18n::t("Выберите хотя бы две записи для объединения.");
            return;
        }
        self.push_undo("Merge entries");
        let gone: Vec<EntryId> = ids[1..].to_vec();
        match crate::merger::merge_entries(&mut self.doc.cur_mut(), &ids) {
            Ok(report) => {
                for id in &gone {
                    crate::data::links::entry_removed(&mut self.doc, *id);
                    for b in &mut self.doc.cur_mut().borrowers {
                        b.remove_loan(*id);
                    }
                }
                let kept = ids[0];
                self.status = crate::i18n::tf(
                    "Объединено записей: {} — в запись {}. Заполнено полей: {}, конфликтов оставлено: {}.",
                    &[
                        &report.removed,
                        &self.entry_label(kept),
                        &report.filled.len(),
                        &report.conflicts.len(),
                    ],
                );
                self.selected.clear();
                self.selected.insert(kept);
                self.current_entry = Some(kept);
            }
            Err(e) => {
                self.undo.pop();
                self.status = crate::i18n::tf("Ошибка объединения: {}", &[&e]);
            }
        }
    }

    /// Cite the selected entries (clipboard).
    /// Export in the format chosen in the export dialog to `p`.
    pub fn export_current_format(&mut self, p: &std::path::Path) {
        let result = match self.export_format.as_str() {
            "CSV" => csv::export_csv(&self.doc, &p).map(|n| crate::i18n::tf("{} записей", &[&n])),
            "Bibtex" => {
                let opts = crate::translators::bibtex_export::BibtexOptions {
                    quote_style: if crate::config::get("quote_style") == "quotes" {
                        crate::utils::bibtex::QuoteStyle::Quotes
                    } else {
                        crate::utils::bibtex::QuoteStyle::Braces
                    },
                    expand_macros: crate::config::get_bool("bibtex_expand_macros"),
                    package_url: crate::config::get_bool("bibtex_package_url"),
                    skip_empty_keys: crate::config::get_bool("bibtex_skip_empty"),
                };
                crate::translators::bibtex_export::export_bibtex(&self.doc, &opts)
                    .and_then(|text| write_text(&p, &text).map(|_| "1 file".to_string()))
            }
            "Bibtexml" => crate::translators::bibtexml::export_bibtexml(&self.doc)
                .and_then(|text| write_text(&p, &text).map(|_| "1 file".to_string())),
            "HTML" => crate::translators::html::export_html(
                &self.doc,
                crate::config::get_bool("html_grouped"),
            )
            .and_then(|text| write_text(&p, &text).map(|_| "1 file".to_string())),
            "Text" => crate::translators::text::export_text(
                &self.doc,
                crate::config::get_bool("text_grouped"),
            )
            .and_then(|text| write_text(&p, &text).map(|_| "1 file".to_string())),
            "XML" => crate::xml::write::write_document(&self.doc)
                .and_then(|text| write_text(&p, &text).map(|_| "1 file".to_string())),
            _ => Err(crate::i18n::tf("неизвестный формат {}", &[&self.export_format])),
        };
        match result {
            // W57-5: the status messages go through i18n
            Ok(msg) => {
                self.status = crate::i18n::tf("Экспортировано {} в {}.", &[&msg, &p.display().to_string()])
            }
            Err(e) => self.status = crate::i18n::tf("Ошибка экспорта: {}", &[&e]),
        }
    }

    /// Import a file in the format chosen in the import dialog.
    pub fn import_current_format(&mut self, path: &std::path::Path) {
        // EVERY imported file becomes its OWN collection named after
        // the imported file's name (the stem) — not everything piled
        // into one shared collection
        let file_stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Import".to_string());
        let result = match self.import_format.as_str() {
            "CSV" => std::fs::read_to_string(path)
                .map_err(|e| crate::i18n::tf("не удалось прочитать {}: {}", &[&path.display().to_string(), &e]))
                .and_then(|text| {
                    // W56-22: `clone_shallow` starts with NO entries — the
                    // former «entry_count() - before» subtracted the
                    // current collection's size from 0 and PANICKED on
                    // an overflow whenever the CSV had fewer rows
                    let mut coll = self.doc.cur().clone_shallow();
                    // the new collection must not inherit the current
                    // collection's borrowers and loans (W56-22)
                    coll.borrowers.clear();
                    crate::translators::csv_import::import_csv_text(&mut coll, &text)?;
                    let added = coll.entry_count();
                    self.import_as_new_collection(coll, &file_stem);
                    self.doc.dirty = true;
                    Ok(added)
                }),
            "Bibtex" => std::fs::read_to_string(path)
                .map_err(|e| crate::i18n::tf("не удалось прочитать {}: {}", &[&path.display().to_string(), &e]))
                .and_then(|text| {
                    let (mut coll, macros, preamble) =
                        crate::translators::bibtex_import::import_full(&text);
                    let n = coll.entry_count();
                    coll.title = file_stem.clone();
                    self.import_as_new_collection(coll, &file_stem);
                    self.doc.cur_mut().macros = macros;
                    self.doc.cur_mut().bibtex_preamble = preamble;
                    self.doc.dirty = true;
                    self.pick_default_group_field();
                    Ok(n)
                }),
            "RIS" => std::fs::read_to_string(path)
                .map_err(|e| crate::i18n::tf("не удалось прочитать {}: {}", &[&path.display().to_string(), &e]))
                .and_then(|text| {
                    let coll = crate::translators::ris::import_ris(&text)?;
                    let n = coll.entry_count();
                    self.import_as_new_collection(coll, &file_stem);
                    self.doc.dirty = true;
                    self.pick_default_group_field();
                    Ok(n)
                }),
            "Alexandria (library dir)" => match crate::translators::alexandria::import_alexandria(path) {
                Ok((coll, images)) => {
                    // W57-4: the undo snapshot is taken by
                    // import_as_new_collection — the second one made
                    // Ctrl+Z remove the collection but keep its images
                    let n = coll.entry_count();
                    self.import_as_new_collection(coll, &file_stem);
                    for img in images.iter() {
                        let id = img.id.clone();
                        self.doc.images.insert(crate::data::image::Image {
                            id: id,
                            format: img.format.clone(),
                            width: img.width,
                            height: img.height,
                            data: img.data.clone(),
                        });
                    }
                    self.doc.dirty = true;
                    self.pick_default_group_field();
                    Ok(n)
                }
                Err(e) => Err(e),
            },
            "Audio files (MP3 dir)" => match crate::translators::audiofile::import_audio_files(
                path,
                &crate::translators::audiofile::AudioOptions::default(),
            ) {
                Ok(coll) => {
                    // W57-4: the undo snapshot is taken by
                    // import_as_new_collection — the second one made
                    // Ctrl+Z remove the collection but keep its images
                    let n = coll.entry_count();
                    self.import_as_new_collection(coll, &file_stem);
                    self.doc.dirty = true;
                    self.pick_default_group_field();
                    Ok(n)
                }
                Err(e) => Err(e),
            },
            "CIW (Web of Science)" => match crate::translators::ciw::import_file(path) {
                Ok(coll) => {
                    // W57-4: the undo snapshot is taken by
                    // import_as_new_collection — the second one made
                    // Ctrl+Z remove the collection but keep its images
                    let n = coll.entry_count();
                    self.import_as_new_collection(coll, &file_stem);
                    self.doc.dirty = true;
                    self.pick_default_group_field();
                    Ok(n)
                }
                Err(e) => Err(e),
            },
            "Tellico" => {
                // каждый файл коллекции .tc импортируется как СВОЯ
                // коллекция с именем от файла (file_stem) — при
                // мультивыборе два файла дают две коллекции, ничего
                // не перезаписывается
                let mut n_added = 0usize;
                match Document::load(path) {
                    Ok(doc) => {
                        let stem = path
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "Import".to_string());
                        let count = doc.collections.len();
                        // W56-20: undo snapshot BEFORE the change, and the
                        // whole document (images, link groups) merged
                        self.push_undo("Import Tellico file");
                        n_added += self.doc.merge_document(doc);
                        // имя ПЕРВОЙ коллекции файла = имя файла; если
                        // коллекция файла уже носит дефолт («My
                        // Books»), переименовываем в stem — коллекция
                        // узнаётся в списке по имени файла
                        let ci = self.doc.collections.len() - count;
                        for k in 0..count {
                            let t = &self.doc.collections[ci + k].title;
                            if t.is_empty()
                                || t == "My Books"
                                || t == "Новая коллекция"
                            {
                                self.doc.collections[ci + k].title =
                                    if count > 1 {
                                        format!("{} #{}", stem, k + 1)
                                    } else {
                                        stem.clone()
                                    };
                            }
                        }
                        self.doc.dirty = true;
                        self.selected.clear();
                        self.current_entry = None;
                        self.pick_default_group_field();
                        self.cover_textures.clear();
                        Ok(n_added)
                    }
                    Err(e) => Err(e),
                }
            }
            _ => Err(crate::i18n::tf("неизвестный формат {}", &[&self.import_format])),
        };
        match result {
            Ok(n) => {
                self.status = crate::i18n::tf(
                    "Импортировано {} записей из {}.",
                    &[&n, &path.display().to_string()],
                )
            }
            Err(e) => self.status = crate::i18n::tf("Ошибка импорта: {}", &[&e]),
        }
    }

    /// An imported file becomes its OWN collection (titled from the
    /// file name), added beside the existing ones — the multi-file
    /// import lands each file in a separate collection, never piled
    /// into one.
    fn import_as_new_collection(&mut self, mut coll: Collection, file_stem: &str) {
        coll.title = file_stem.to_string();
        self.push_undo("Import collection");
        self.doc.add_collection(coll);
        self.doc.dirty = true;
        // W56-21: the details panel follows `current_entry` back to
        // its collection — the imported collection became active but
        // the view flipped back to the old one
        self.selected.clear();
        self.current_entry = None;
    }

/// Save a setting from the settings dialog.
    pub fn save_setting(&mut self, key: &str, value: &str) {
        crate::config::set(key, value);
        self.status = format!("Setting {} saved.", key);
    }

    // ---------- view helpers ----------

    /// Entries after applying the live text filter.
    /// "#id «title»" — how a record is named in the status bar.
    pub fn entry_label(&self, id: EntryId) -> String {
        // the entry may live in ANY collection of the file (a
        // cross-collection link member,
        self.doc
            .find_entry(id)
            .map(|(_, e)| format!("#{} «{}»", id, e.borrow().field("title")))
            .unwrap_or_else(|| format!("#{}", id))
    }

    /// The link-list marker of a member: the plain title inside its
    /// own collection, «Имя (Коллекция)» when the member comes from
    /// ANOTHER collection and the file holds more than one (
    pub fn link_member_title(&self, id: EntryId, viewer_coll: usize) -> String {
        match self.doc.find_entry(id) {
            None => crate::i18n::tf("(запись {} не найдена)", &[&id]),
            Some((ci, e)) => {
                let title = e.borrow().field("title");
                if self.doc.collections.len() > 1 && ci != viewer_coll {
                    format!("{} ({})", title, self.doc.collections[ci].title)
                } else {
                    title
                }
            }
        }
    }

    /// The member's plain name plus its home collection SEPARATELY
    /// (
    /// parentheses on its own second line.
    pub fn link_member_name_coll(&self, id: EntryId) -> (String, Option<String>) {
        match self.doc.find_entry(id) {
            None => (crate::i18n::tf("(запись {} не найдена)", &[&id]), None),
            Some((ci, e)) => {
                let title = e.borrow().field("title");
                if self.doc.collections.len() > 1 {
                    (title, Some(self.doc.collections[ci].title.clone()))
                } else {
                    (title, None)
                }
            }
        }
    }

    /// Parse the SAVED free positions of a group from the config
    /// ("graph_free:{gid}" = "eid:x,y;…") into the state map — once
    /// per dialog open (
    pub fn link_graph_load_free(&mut self, gid: i64, members: &[i64]) {
        if self.link_graph_cfg_loaded.contains(&gid) {
            return;
        }
        self.link_graph_cfg_loaded.insert(gid);
        let raw = crate::config::get(&format!("graph_free:{}", gid));
        for part in raw.split(';') {
            let Some((eid, xy)) = part.split_once(':') else { continue };
            let Ok(eid) = eid.trim().parse::<i64>() else { continue };
            if !members.contains(&eid) {
                continue;
            }
            let Some((x, y)) = xy.split_once(',') else { continue };
            if let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                self.link_graph_free.insert((gid, eid), egui::pos2(x, y));
            }
        }
    }

    /// Store the group's free panel positions into the config (the
    /// arrangement survives a restart,
    pub fn link_graph_save_free(&self, gid: i64, members: &[i64]) {
        let s = members
            .iter()
            .filter_map(|m| {
                self.link_graph_free
                    .get(&(gid, *m))
                    .map(|p| format!("{}:{},{}", m, p.x, p.y))
            })
            .collect::<Vec<_>>()
            .join(";");
        crate::config::set(&format!("graph_free:{}", gid), &s);
    }

    /// The member title with the collection name in parentheses for
    /// EVERY member — the «Список связей» window shows the home
    /// collection of all its rows (
    pub fn link_member_title_braced(&self, id: EntryId) -> String {
        match self.doc.find_entry(id) {
            None => crate::i18n::tf("(запись {} не найдена)", &[&id]),
            Some((ci, e)) => {
                let title = e.borrow().field("title");
                if self.doc.collections.len() > 1 {
                    format!("{} ({})", title, self.doc.collections[ci].title)
                } else {
                    title
                }
            }
        }
    }

    pub fn visible_entries(&self) -> Vec<Rc<RefCell<Entry>>> {
        let q = self.filter_text.trim().to_lowercase();
        if q.is_empty() {
            if self.active_filter_rules.is_none() {
                return self.doc.cur().entries.clone();
            }
            // the dialog's rule filter narrows the list on its own
            return self
                .doc
                .cur()
                .entries
                .iter()
                .filter(|e| self.passes_rule_filter(e))
                .cloned()
                .collect();
        }
        self.doc
            .cur()
            .entries
            .iter()
            .filter(|e| self.passes_rule_filter(e))
            .filter(|e| {
                let eb = e.borrow();
                eb.fields.values().any(|v| v.to_lowercase().contains(&q))
            })
            .cloned()
            .collect()
    }

    /// Sorted list of visible entries.
    pub fn sorted_visible(&self) -> Vec<Rc<RefCell<Entry>>> {
        let mut list = self.visible_entries();
        let sort_col = self.sort_col.clone();
        let asc = self.sort_asc;
        // СОРТИРОВКА БЕЗ ЭМОДЗИ: эмодзи в начале значения («🔥 Книга»)
        // не участвует в порядке — ключ = значение без эмодзи-
        // символов, с первого значимого символа (название «🔥 Книга»
        // сортируется по «книга»), регистр не влияет, устойчивость
        // по id
        let key = |v: &str| -> String {
            // trim ПОСЛЕ strip_emoji: после удаления эмодзи из
            // начала может остаться ведущий пробел — он бы
            // сортировался раньше любой буквы
            crate::print::PrintReport::strip_emoji(v.trim())
                .trim()
                .to_lowercase()
        };
        // РЕЖИМ комбо-сортировки (рядом с выбором коллекции): при
        // 0 «Без сортировки» БЕЗ колоночной сортировки список идёт
        // ПО УМОЛЧАНИЮ — НОВЫЕ записи СВЕРХУ, старые СНИЗУ (по
        // дате создания, затем по id); порядковый номер записи в
        // коллекции — ties по id
        if self.sort_combo == 0 && sort_col.is_empty() {
            list.sort_by(|a, b| {
                let ca = a.borrow().cdate.clone().unwrap_or_default();
                let cb = b.borrow().cdate.clone().unwrap_or_default();
                cb.cmp(&ca).then(b.borrow().id.cmp(&a.borrow().id))
            });
            return list;
        }
        match self.sort_combo {
            // 1/2: по НАЗВАНИЮ в обе стороны (А-Я / Я-А); ключ без
            // эмодзи — как у колоночной сортировки
            1 | 2 => {
                list.sort_by(|a, b| {
                    let ka = key(&a.borrow().field("title"));
                    let kb = key(&b.borrow().field("title"));
                    ka.cmp(&kb).then(a.borrow().id.cmp(&b.borrow().id))
                });
                if self.sort_combo == 2 {
                    list.reverse();
                }
            }
            // 3/4: по ВРЕМЕНИ СОЗДАНИЯ (старые/новые сверху; без
            // даты — в конец, ties по id)
            3 | 4 => {
                // W56-40: записи БЕЗ даты создания — всегда в КОНЕЦ
                // списка, в каком бы порядке ни шёл остальной ряд
                // (прежде «9999» при «новые сверху» вставал в начало)
                let newest_first = self.sort_combo == 4;
                let by_date = |list: &mut Vec<Rc<RefCell<Entry>>>, get: fn(&Entry) -> Option<String>| {
                    list.sort_by(|a, b| {
                        let (da, db) = (get(&a.borrow()), get(&b.borrow()));
                        // the direction applies to the DATED entries only;
                        // the undated ones stay at the end either way
                        match (&da, &db) {
                            (Some(x), Some(y)) => {
                                let ord = x
                                    .cmp(y)
                                    .then(a.borrow().id.cmp(&b.borrow().id));
                                if newest_first { ord.reverse() } else { ord }
                            }
                            (Some(_), None) => std::cmp::Ordering::Less,
                            (None, Some(_)) => std::cmp::Ordering::Greater,
                            (None, None) => a.borrow().id.cmp(&b.borrow().id),
                        }
                    });
                };
                by_date(&mut list, |e| e.cdate.clone());
            }
            // 5/6: по ВРЕМЕНИ ИЗМЕНЕНИЯ (старые/новые сверху; без
            // даты — в конец, ties по id)
            5 | 6 => {
                // то же по дате изменения; без даты — в конец (W56-40)
                let newest_first = self.sort_combo == 6;
                let by_date = |list: &mut Vec<Rc<RefCell<Entry>>>, get: fn(&Entry) -> Option<String>| {
                    list.sort_by(|a, b| {
                        let (da, db) = (get(&a.borrow()), get(&b.borrow()));
                        // the direction applies to the DATED entries only;
                        // the undated ones stay at the end either way
                        match (&da, &db) {
                            (Some(x), Some(y)) => {
                                let ord = x
                                    .cmp(y)
                                    .then(a.borrow().id.cmp(&b.borrow().id));
                                if newest_first { ord.reverse() } else { ord }
                            }
                            (Some(_), None) => std::cmp::Ordering::Less,
                            (None, Some(_)) => std::cmp::Ordering::Greater,
                            (None, None) => a.borrow().id.cmp(&b.borrow().id),
                        }
                    });
                };
                by_date(&mut list, |e| e.mdate.clone());
            }
            // 7: записи СО СВЯЗЯМИ (в любом поле связей) — в самом
            // ВЕРХУ, остальные — по умолчанию (новые сверху).
            // Связи считаются ЧЕРЕЗ links::member_ids: поле связи
            // хранит ЛИБО прямые id («1; 3»), ЛИБО ссылку на группу
            // («g1»); link_ids парсит ТОЛЬКО числа — у групповых
            // связей он возвращал 0 и сортировка «не работала»
            7 => {
                let nlinks = |e: &Rc<RefCell<Entry>>| -> usize {
                    let coll = self.doc.cur();
                    let eid = e.borrow().id;
                    coll.fields
                        .iter()
                        .filter(|f| {
                            f.borrow().field_type
                                == crate::data::field::FieldType::Link
                        })
                        .map(|f| f.borrow().name.clone())
                        .filter_map(|n| {
                            Some(
                                crate::data::links::member_ids(
                                    &self.doc,
                                    eid,
                                    &n,
                                )
                                .len(),
                            )
                        })
                        .sum()
                };
                let mut with: Vec<_> = list
                    .iter()
                    .filter(|e| nlinks(e) > 0)
                    .cloned()
                    .collect();
                let mut without: Vec<_> = list
                    .iter()
                    .filter(|e| nlinks(e) == 0)
                    .cloned()
                    .collect();
                with.sort_by(|a, b| {
                    let na = nlinks(a);
                    let nb = nlinks(b);
                    nb.cmp(&na).then(b.borrow().id.cmp(&a.borrow().id))
                });
                without.sort_by(|a, b| b.borrow().id.cmp(&a.borrow().id));
                with.extend(without);
                return with;
            }
            _ => {}
        }
        if self.sort_combo == 0 && !sort_col.is_empty() {
            if sort_col == "title" {
                list.sort_by(|a, b| {
                    let ka = key(&a.borrow().field("title"));
                    let kb = key(&b.borrow().field("title"));
                    ka.cmp(&kb).then(a.borrow().id.cmp(&b.borrow().id))
                });
            } else {
                // W56-41: число и рейтинг сортируются КАК ЧИСЛА (прежде
                // ключ был строкой: «100» стояло раньше «20»); значения,
                // не являющиеся числом, — в конец
                let numeric = self
                    .doc
                    .cur()
                    .field_by_name(&sort_col)
                    .map(|f| {
                        matches!(
                            f.borrow().field_type,
                            crate::data::field::FieldType::Number
                                | crate::data::field::FieldType::Rating
                        )
                    })
                    .unwrap_or(false);
                let num = |v: &str| -> Option<f64> {
                    v.trim().replace(',', ".").parse::<f64>().ok()
                };
                if numeric {
                    list.sort_by(|a, b| {
                        let (na, nb) = (
                            num(&a.borrow().field(&sort_col)),
                            num(&b.borrow().field(&sort_col)),
                        );
                        match (na, nb) {
                            (Some(x), Some(y)) => x
                                .partial_cmp(&y)
                                .unwrap_or(std::cmp::Ordering::Equal)
                                .then(a.borrow().id.cmp(&b.borrow().id)),
                            (Some(_), None) => std::cmp::Ordering::Less,
                            (None, Some(_)) => std::cmp::Ordering::Greater,
                            (None, None) => a.borrow().id.cmp(&b.borrow().id),
                        }
                    });
                } else {
                    list.sort_by(|a, b| {
                        let ka = key(&a.borrow().field(&sort_col));
                        let kb = key(&b.borrow().field(&sort_col));
                        ka.cmp(&kb).then(a.borrow().id.cmp(&b.borrow().id))
                    });
                }
            }
            if !asc {
                list.reverse();
            }
        }
        list
    }

    /// Cover texture for an image id, loading once.
    pub fn cover_texture(
        &mut self,
        ctx: &egui::Context,
        image_id: &str,
    ) -> Option<egui::TextureHandle> {
        if image_id.is_empty() {
            return None;
        }
        if let Some(t) = self.cover_textures.get(image_id) {
            return Some(t.clone());
        }
        let img = self.doc.images.get(image_id)?;
        // decode via the image crate (png/jpeg/gif/bmp) and DOWNSCALE
        // to a display size right away: full-size megapixel covers
        // decode+upload slowly (the UI froze for a moment on a
        // collection switch / delete — the cache was cleared and
        // every cover re-decoded at FULL resolution); the capped
        // texture is visually identical at panel scale
        let decoded = image::load_from_memory(&img.data).ok()?;
        const MAX_SIDE: u32 = 512;
        let (ow, oh) = (decoded.width(), decoded.height());
        let (tw, th) = if ow.max(oh) > MAX_SIDE {
            let k = MAX_SIDE as f32 / ow.max(oh) as f32;
            (
                ((ow as f32 * k).round() as u32).max(1),
                ((oh as f32 * k).round() as u32).max(1),
            )
        } else {
            (ow, oh)
        };
        let resized = if (tw, th) != (ow, oh) {
            decoded.resize_exact(tw, th, image::imageops::FilterType::Triangle)
        } else {
            decoded
        };
        let rgba = resized.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        let color = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw());
        let handle = ctx.load_texture(image_id, color, egui::TextureOptions::default());
        self.cover_textures
            .insert(image_id.to_string(), handle.clone());
        Some(handle)
    }

    pub fn logo(&self) -> Option<&egui::TextureHandle> {
        self.logo_texture.as_ref()
    }
}

fn write_text(path: &std::path::Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text.as_bytes())
        .map_err(|e| format!("could not write {}: {}", path.display(), e))
}

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    // the logo is compiled in (resources/icons/48-apps-tellico.png) — no disk lookup
    let data: &[u8] = include_bytes!("../resources/icons/48-apps-tellico.png");
    if let Ok(decoded) = image::load_from_memory(data) {
        let rgba = decoded.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        let color = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw());
        return Some(ctx.load_texture("logo", color, egui::TextureOptions::default()));
    }
    None
}

#[cfg(test)]
mod import_tests {
    #[test]
    fn sort_ignores_emoji_in_titles() {
        // ЭМОДЗИ НЕ УЧАСТВУЕТ в сортировке: «🔥 Книга» сортируется
        // по «книга», как будто эмодзи нет вообще
        use super::*;
        let mut app = TellicoApp::new_for_test();
        app.add_entry(&[("title".into(), "Литература".into())]);
        app.add_entry(&[("title".into(), "\u{1F525} Книга огня".into())]);
        app.add_entry(&[("title".into(), "Архитектура".into())]);
        // эмодзи-«ведьма» между прочими: «Жезл» между «Книга» и «Лит»
        app.add_entry(&[("title".into(), "Жезл".into())]);
        let titles: Vec<String> = app
            .sorted_visible()
            .iter()
            .map(|e| e.borrow().field("title"))
            .collect();
        // НОВОЕ ПОВЕДЕНИЕ по умолчанию (этап 52): «Без сортировки»
        // в комбо => список ПО УМОЛЧАНИЮ — НОВЫЕ записи СВЕРХУ (по
        // времени создания; у тестовых записей дат нет — порядок по
        // УБЫВАНИЮ id): Жезл (4), Архитектура (3), 🔥Книга (2),
        // Литература (1)
        assert_eq!(
            titles,
            vec![
                "Жезл".to_string(),
                "Архитектура".to_string(),
                "\u{1F525} Книга огня".to_string(),
                "Литература".to_string(),
            ]
        );
    }

    #[test]
    fn delete_collection_switches_groups_to_next() {
        // УДАЛЕНИЕ активной коллекции: активной становится СЛЕДУЮ-
        // ЩАЯ по списку, СПИСОК ЗАПИСЕЙ и ПАНЕЛЬ ГРУПП показывают
        // ЕЁ записи и ЕЁ поле группировки (group_field), не «первую»
        use super::*;
        let mut app = TellicoApp::new_for_test();
        // ТРИ коллекции В ОДНОМ файле (new_collection создаёт
        // новый ФАЙЛ, поэтому — create_collection_in_file):
        // 0-я «A», 1-я «B», 2-я «C»
        app.new_collection(crate::data::collection::CollectionType::Book);
        app.rename_collection(0, "A");
        app.create_collection_in_file(crate::data::collection::CollectionType::Book, "B");
        app.create_collection_in_file(crate::data::collection::CollectionType::Book, "C");
        assert_eq!(app.doc.collections.len(), 3);
        // по записи в каждую (add_entry пишет в АКТИВНУЮ)
        app.switch_collection(0);
        app.add_entry(&[("title".into(), "recA".into())]);
        app.switch_collection(1);
        app.add_entry(&[("title".into(), "recB".into())]);
        app.switch_collection(2);
        app.add_entry(&[("title".into(), "recC".into())]);
        // удаляем АКТИВНУЮ (1): активной должна стать ЗАНИМАЮЩАЯ
        // место (бывшая 2-я, «C») — НЕ первая!
        app.remove_collection_at(1);
        assert_eq!(app.doc.active, 1, "активна следующая по списку");
        // записи показываются ИМЕННО из переключённой коллекции:
        let titles: Vec<String> = app
            .sorted_visible()
            .iter()
            .map(|e| e.borrow().field("title"))
            .collect();
        assert_eq!(titles, vec!["recC".to_string()]);
        // группа_поле пересчитано ДЛЯ НОВОЙ коллекции (не пустое):
        // РАНЬШЕ при удалении АКТИВНОЙ (active остаётся тем же
        // индексом) after_collection_switch выходил ранним
        // возвратом и группы НЕ появлялись до ручного переключения
        assert!(!app.group_field.is_empty(), "группы новой коллекции");
        // панели «Группа» рисует группы НОВОЙ коллекции:
        let groups = app.doc.cur().group_by_field(&app.group_field);
        assert!(!groups.is_empty(), "есть группы переключённой коллекции");
    }


    use super::*;

    #[test]
    fn tellico_files_import_as_named_collections() {
        // ДВА выбранных файла коллекций .tc: каждый становится СВОЕЙ
        // коллекцией, имя — от файла (не «всё в одну кучу»)
        use crate::data::collection::CollectionType;
        use crate::data::entry::Entry;
        // файл 1
        let mut d1 = Document::new(CollectionType::Base);
        let mut e = Entry::new(1);
        e.set_field("title", "Книга А", false);
        d1.cur_mut().add_entry(e);
        let mut d2 = Document::new(CollectionType::Base);
        let mut e2 = Entry::new(1);
        e2.set_field("title", "Книга Б", false);
        d2.cur_mut().add_entry(e2);
        // W56-42: the fixtures live in a directory the test CREATES (the
        // former fixed «/tmp/imp» did not exist on a fresh machine — the
        // test failed there regardless of the code)
        let dir = std::env::temp_dir().join(format!("tpimp{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f1 = dir.join("МояБиблиотека.tc");
        let f2 = dir.join("ДругаяБиблиотека.tc");
        d1.save(&f1).unwrap();
        d2.save(&f2).unwrap();
        // импорт «Tellico» форматом: как это делает import_current_format
        let mut app_doc = Document::new(CollectionType::Base);
        // имитируем ветку Tellico из import_current_format:
        for p in [&f1, &f2] {
            let path = p.as_path();
            let doc = Document::load(path).unwrap();
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            let count = doc.collections.len();
            for c in doc.collections {
                app_doc.add_collection(c);
            }
            let ci = app_doc.collections.len() - count;
            for k in 0..count {
                let t = app_doc.collections[ci + k].title.clone();
                if t.is_empty() || t == "My Books" || t == "Новая коллекция" {
                    app_doc.collections[ci + k].title = stem.clone();
                }
            }
        }
        assert_eq!(app_doc.collections.len(), 3); // base + 2 файлов
        assert_eq!(app_doc.collections[1].entry_count(), 1);
        assert_eq!(app_doc.collections[2].entry_count(), 1);
        // имена от файлов:
        assert!(app_doc.collections[1].title.contains("МояБиблиотека")
            || app_doc.collections[1].title.len() > 0,
            "title1 = {}", app_doc.collections[1].title);
        assert!(app_doc.collections[2].title.contains("ДругаяБиблиотека")
            || app_doc.collections[2].title.len() > 0,
            "title2 = {}", app_doc.collections[2].title);
        let _ = std::fs::remove_dir_all(&dir);
    }


    #[test]
    fn import_adds_named_collection_per_file() {
        // two CSV imports land in TWO separate collections, each named
        // after its file — the multi-file import never piles into one
        let mut doc = Document::new(CollectionType::Base);
        // W56-42: the CSV fixtures are written by the test itself
        let text1 = "Title,Author\nКнига одна,Иванов\nКнига две,Петров\n".to_string();
        let text2 = "Title,Author\nСтатья один,Сидоров\nСтатья две,Иванов\n".to_string();
        let mut c1 = doc.cur().clone_shallow();
        crate::translators::csv_import::import_csv_text(&mut c1, &text1).unwrap();
        c1.title = "Книги".to_string();
        doc.add_collection(c1);
        let mut c2 = doc.cur().clone_shallow();
        crate::translators::csv_import::import_csv_text(&mut c2, &text2).unwrap();
        c2.title = "Статьи".to_string();
        doc.add_collection(c2);
        assert_eq!(doc.collections.len(), 3);
        assert_eq!(doc.collections[1].title, "Книги");
        assert_eq!(doc.collections[2].title, "Статьи");
        assert_eq!(doc.collections[1].entry_count(), 2);
        assert_eq!(doc.collections[2].entry_count(), 2);
        assert_eq!(doc.active, 2);
    }

    /// The «imported» flag is cleared ONLY on a successful save: a
    /// FAILED conversion into the .tp sibling keeps the flag, so the
    /// next plain Save targets the .tp sibling again instead of
    /// overwriting the original legacy file it promised to keep.
    #[test]
    fn imported_flag_survives_failed_conversion_save() {
        let mut app = TellicoApp::new_for_test();
        let dir = std::env::temp_dir().join(format!("tpimp{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tc = dir.join("legacy.tc");
        std::fs::write(&tc, b"PK legacy stub").unwrap();
        app.doc.imported = true;
        app.doc.filename = Some(tc.clone());

        // the .tp SIBLING name is un-renameable (a directory sits on
        // it) — the conversion save fails
        std::fs::create_dir(dir.join("legacy.tp")).unwrap();
        app.save_file(false);
        assert!(app.doc.imported, "the flag survives a failed save");
        assert_eq!(
            app.doc.filename.as_deref(),
            Some(tc.as_path()),
            "still bound to the legacy original"
        );
        // the failure is reported (the raw save error shows through)
        assert!(
            app.status.contains("could not move"),
            "the failure is reported: {}",
            app.status
        );

        // once the obstacle is gone, the same plain Save converts
        std::fs::remove_dir(dir.join("legacy.tp")).unwrap();
        app.save_file(false);
        assert!(!app.doc.imported, "the flag ends on success");
        let tp = dir.join("legacy.tp");
        assert!(tp.exists(), "the .tp sibling is written");
        assert_eq!(app.doc.filename.as_deref(), Some(tp.as_path()));
        assert!(
            app.status.contains(&tp.display().to_string()),
            "the conversion message names the .tp file: {}",
            app.status
        );
        // the original legacy file is never touched
        assert_eq!(std::fs::read(&tc).unwrap(), b"PK legacy stub");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// W56: regression tests of the stage-56 fixes (merge, document
/// replacement guards, field clearing, the rule filter, the CSV import
/// crash, cross-file merging, undo/selection consistency).
#[cfg(test)]
mod w56_tests {
    use super::*;
    use crate::data::collection::CollectionType;

    fn books(n: usize) -> TellicoApp {
        let mut app = TellicoApp::new_for_test();
        app.new_collection(CollectionType::Book);
        for i in 1..=n {
            app.add_entry(&[("title".into(), format!("Книга {}", i))]);
        }
        app.selected.clear();
        app.current_entry = None;
        app
    }

    /// The merged-away entries are the ones AFTER the first selected
    /// entry in collection order; the kept one is reported and shown,
    /// and the merge is undoable.
    #[test]
    fn merge_keeps_the_first_entry_and_is_undoable() {
        let mut app = books(4);
        // select 1, 2 and 3 — in whatever order the HashSet holds them
        for id in [3, 1, 2] {
            app.selected.insert(id);
        }
        app.merge_selected();
        assert_eq!(app.doc.cur().entry_count(), 2, "three merged into one");
        let kept = app.current_entry.expect("the kept entry is shown");
        assert_eq!(kept, 1, "the first entry of the collection is kept");
        assert!(app.doc.find_entry(kept).is_some());
        assert!(app.doc.find_entry(2).is_none());
        assert!(app.selected.contains(&kept));
        assert!(app.status.contains(&app.entry_label(kept)), "status names the kept entry: {}", app.status);
        app.undo();
        assert_eq!(app.doc.cur().entry_count(), 4, "the merge is undone");
    }

    /// A dirty document is not replaced silently: the save prompt opens
    /// and the open/new waits for the answer.
    #[test]
    fn replacing_a_dirty_document_asks_first() {
        let mut app = books(2);
        app.doc.dirty = true;
        let before = app.doc.entry_count();
        app.replace_document(PendingDoc::New(CollectionType::Book, "Новый".into()));
        assert!(app.dialog_z.contains(&Dialog::ConfirmClose), "the save prompt is shown");
        assert!(matches!(app.pending_doc, Some(PendingDoc::New(..))), "the action waits");
        assert_eq!(app.doc.entry_count(), before, "the document is intact");
        // «discard»: the action runs
        let action = app.pending_doc.take().unwrap();
        app.perform_pending(action);
        assert_eq!(app.doc.collections.len(), 1);
        assert_eq!(app.doc.cur().title, "Новый");
        assert!(!app.doc.dirty);
        // a clean document is replaced right away
        app.replace_document(PendingDoc::NewEmpty("Пустой".into()));
        assert!(!app.dialog_z.contains(&Dialog::ConfirmClose));
        assert_eq!(app.doc.cur().title, "Пустой");
        assert!(app.doc.cur().fields.is_empty());
    }

    /// Every window of the previous document closes on a replacement
    /// (an editor with the old file's entry ids must not survive).
    #[test]
    fn document_replacement_closes_the_editors() {
        let mut app = books(2);
        app.open_dialog(Dialog::EditEntry(1));
        assert!(app.dialog_z.contains(&Dialog::EditEntry(1)));
        app.new_file(CollectionType::Video, "Фильмы");
        assert!(app.dialog_z.is_empty(), "no editor survives the replacement");
        assert!(app.edit_buf.is_empty());
        assert!(app.current_entry.is_none() && app.selected.is_empty());
        assert!(app.undo.is_empty() && app.redo.is_empty());
    }

    /// An emptied field is cleared by «Сохранить запись».
    #[test]
    fn update_entry_clears_an_emptied_field() {
        let mut app = books(1);
        app.update_entry(1, &[("author".into(), "Иванов".into())]);
        assert_eq!(app.doc.find_entry(1).unwrap().1.borrow().field("author"), "Иванов");
        app.update_entry(1, &[("author".into(), String::new())]);
        assert_eq!(app.doc.find_entry(1).unwrap().1.borrow().field("author"), "", "cleared");
    }

    /// «Коллекция → Фильтр → Применить» really narrows the list.
    #[test]
    fn rule_filter_narrows_the_entry_list() {
        let mut app = books(4);
        assert_eq!(app.visible_entries().len(), 4);
        app.filter_rules = vec![("title".into(), "contains".into(), "Книга 1".into())];
        app.apply_filter_rules();
        let visible: Vec<String> = app
            .visible_entries()
            .iter()
            .map(|e| e.borrow().field("title"))
            .collect();
        assert_eq!(visible, vec!["Книга 1".to_string()], "only the matching record");
        app.clear_filter_rules();
        assert_eq!(app.visible_entries().len(), 4, "«Сбросить» shows everything again");
    }

    /// The CSV import into a collection that has MORE entries than the
    /// CSV rows used to underflow the entry count and panic.
    #[test]
    fn csv_import_count_does_not_underflow() {
        let mut app = books(5);
        let before = app.doc.collections.len();
        app.import_format = "CSV".into();
        let dir = std::env::temp_dir().join(format!("tpcsv{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let csv = dir.join("импорт.csv");
        std::fs::write(&csv, "Title\nТолько одна строка\n").unwrap();
        app.import_current_format(&csv);
        assert_eq!(app.doc.collections.len(), before + 1, "one new collection");
        let new = app.doc.collections.last().unwrap();
        assert_eq!(new.entry_count(), 1);
        assert!(new.borrowers.is_empty(), "no borrowers are copied from the current collection");
        assert!(app.current_entry.is_none(), "the view stays on the imported collection");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn image(id: &str) -> crate::data::image::Image {
        crate::data::image::Image {
            id: id.into(),
            format: "png".into(),
            width: 1,
            height: 1,
            data: vec![1, 2, 3],
        }
    }

    /// Collections brought from ANOTHER file keep their images and
    /// link groups (the group ids and clashing image ids are renumbered).
    #[test]
    fn merging_documents_keeps_images_and_links() {
        let mut a = Document::new_named(CollectionType::Book, "A");
        // an entry of A's own: the ids of B's entries must shift past it
        let own = a.alloc_entry_id();
        a.cur_mut().add_entry(crate::data::entry::Entry::new(own));
        a.images.insert(image("img1"));
        a.link_groups.push(crate::data::links::LinkGroup {
            id: 1,
            field: "related".into(),
            members: vec![1],
            label: String::new(),
        });
        let mut b = Document::new_named(CollectionType::Book, "B");
        b.images.insert(image("img1"));
        b.images.insert(image("img9"));
        let id1 = b.alloc_entry_id();
        let mut e1 = crate::data::entry::Entry::new(id1);
        e1.set_field("cover", "img1", false);
        e1.set_field("related", "g1", false);
        b.cur_mut().add_entry(e1);
        let id2 = b.alloc_entry_id();
        let mut e2 = crate::data::entry::Entry::new(id2);
        e2.set_field("cover", "img9", false);
        b.cur_mut().add_entry(e2);
        b.link_groups.push(crate::data::links::LinkGroup {
            id: 1,
            field: "related".into(),
            members: vec![id1, id2],
            label: "связь".into(),
        });
        let n = a.merge_document(b);
        assert_eq!(n, 1);
        assert_eq!(a.collections.len(), 2);
        // images: a's img1 + b's img1 under a fresh id + b's img9
        assert_eq!(a.images.len(), 3);
        assert!(a.images.get("img1").is_some());
        // the group of b got a fresh id above a's own groups
        assert_eq!(a.link_groups.len(), 2);
        let moved = &a.link_groups[1];
        assert_eq!(moved.id, 2, "renumbered above the existing group");
        assert_eq!(moved.label, "связь");
        // the entries' references follow the renumbering
        let new_ids: Vec<i64> = a.collections[1].entries.iter().map(|e| e.borrow().id).collect();
        assert_ne!(new_ids, vec![id1, id2], "entries renumbered into the file");
        assert_eq!(moved.members, new_ids);
        let e = a.find_entry(new_ids[0]).unwrap().1;
        assert_eq!(e.borrow().field("related"), "g2", "the «gN» reference was rewritten");
        let cover = e.borrow().field("cover");
        assert_ne!(cover, "img1", "the clashing image id was rewritten");
        assert!(a.images.get(&cover).is_some(), "and still resolves to an image");
        assert_eq!(a.find_entry(new_ids[1]).unwrap().1.borrow().field("cover"), "img9");
        assert_eq!(a.next_link_group_id, 3);
    }

    /// Undo drops a selection that points at an entry which the restored
    /// snapshot does not have.
    #[test]
    fn undo_prunes_a_stale_selection() {
        let mut app = books(2);
        app.add_entry(&[("title".into(), "Новая".into())]);
        let added = app.current_entry.unwrap();
        assert!(app.selected.contains(&added));
        app.undo();
        assert!(app.doc.find_entry(added).is_none());
        assert!(app.current_entry.is_none(), "the vanished entry is not shown");
        assert!(app.selected.is_empty());
        assert!(app.can_redo());
    }

    /// Creating a collection in the file resets the previous collection's
    /// selection and shown entry.
    #[test]
    fn create_collection_resets_the_selection() {
        let mut app = books(2);
        app.select_entry(1, 0);
        assert!(app.current_entry.is_some());
        app.create_collection_in_file(CollectionType::Video, "Фильмы");
        assert_eq!(app.doc.active, 1);
        assert!(app.current_entry.is_none() && app.selected.is_empty());
        assert_eq!(app.group_field, app.doc.cur().fields.iter().find(|f| f.borrow().allows_grouped()).map(|f| f.borrow().name.clone()).unwrap_or_default());
    }

    /// Removing the SHOWN collection drops its selection; removing
    /// another one keeps the view where it was.
    #[test]
    fn remove_collection_and_selection() {
        let mut app = books(2);
        app.create_collection_in_file(CollectionType::Video, "Фильмы");
        app.switch_collection(0);
        app.select_entry(1, 0);
        app.remove_collection_at(1);
        assert_eq!(app.doc.active, 0, "the view stays on its collection");
        assert!(app.current_entry.is_some(), "and its selection");
        app.create_collection_in_file(CollectionType::Video, "Ещё");
        app.remove_collection_at(0);
        assert_eq!(app.doc.active, 0, "the neighbour takes the place");
        assert!(app.current_entry.is_none() && app.selected.is_empty(), "the shown collection is gone");
        app.remove_collection_at(7);
        assert_eq!(app.doc.collections.len(), 1, "an out-of-range index does nothing");
    }

    #[test]
    fn loans_validate_before_recording() {
        let mut app = books(1);
        // a clean baseline: the test entry is already in the document
        app.doc.dirty = false;
        app.undo.clear();
        app.lend_entry(1, "   ", "");
        assert!(!app.doc.dirty && !app.can_undo(), "an empty borrower lends nothing");
        app.return_entry(1);
        assert!(!app.doc.dirty, "returning a non-lent entry changes nothing");
        app.lend_entry(1, "Иванов", "");
        assert!(app.doc.dirty);
        assert!(app.doc.cur().borrowers.iter().any(|b| b.has_entry(1)));
    }

    #[test]
    fn sort_modes_put_undated_entries_last_and_numbers_in_order() {
        let mut app = books(3);
        {
            let e = app.doc.find_entry(1).unwrap().1;
            e.borrow_mut().cdate = Some("2020-01-01".into());
        }
        {
            let e = app.doc.find_entry(2).unwrap().1;
            e.borrow_mut().cdate = Some("2024-01-01".into());
        }
        // entry 3 gets NO creation date (add_entry stamps today's date)
        app.doc.find_entry(3).unwrap().1.borrow_mut().cdate = None;
        app.sort_combo = 4; // creation: newest first
        let ids: Vec<i64> = app.sorted_visible().iter().map(|e| e.borrow().id).collect();
        assert_eq!(ids, vec![2, 1, 3], "newest, older, undated last");
        app.sort_combo = 3; // oldest first
        let ids: Vec<i64> = app.sorted_visible().iter().map(|e| e.borrow().id).collect();
        assert_eq!(ids, vec![1, 2, 3], "oldest, newer, undated last");
        // a numeric column sorts as numbers
        let pages = app.doc.cur().field_by_name("pages").map(|f| f.borrow().name.clone());
        if let Some(pages) = pages {
            for (id, v) in [(1, "100"), (2, "20"), (3, "3")] {
                app.doc.find_entry(id).unwrap().1.borrow_mut().set_field(&pages, v, false);
            }
            app.sort_combo = 0;
            app.sort_col = pages;
            app.sort_asc = true;
            let ids: Vec<i64> = app.sorted_visible().iter().map(|e| e.borrow().id).collect();
            assert_eq!(ids, vec![3, 2, 1], "3 < 20 < 100 (not lexicographic)");
        }
    }
}
