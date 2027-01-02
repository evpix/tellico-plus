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
mod filedlg;
mod filter_parser;
mod merger;
mod breeze;
mod textsize;
mod derived;
mod emoji;
mod emoji_native;
mod i18n;
mod icons;
mod print;
mod translators;
mod ui;
mod utils;
mod xml;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // the saved interface language (Settings → Язык)
    crate::i18n::set_lang(&crate::config::get("lang"));
    // the saved theme (Settings → Тема): Breeze Light when chosen
    if crate::config::get("theme") == "light" {
        crate::breeze::set_light_mode(true);
    }
    // the saved text sizes (Settings → Размер текста)
    crate::textsize::init_from_config();
    // screenshot helper (testing): TELLICO_SHOT=fields|edit|newcoll
    // opens the given dialog on the first frame
    let shot = std::env::var("TELLICO_SHOT").unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: {
            // TELLICO_WIN_W/H: узкое окно для скриншот-проверок
            // сжатия колонок и переносов в панели Группа
            let env_w = std::env::var("TELLICO_WIN_W")
                .ok()
                .and_then(|v| v.parse::<f32>().ok());
            let env_h = std::env::var("TELLICO_WIN_H")
                .ok()
                .and_then(|v| v.parse::<f32>().ok());
            // W49-3: ЗАПОМИНАНИЕ ГЕОМЕТРИИ ОКНА: при прошлом выходе
            // в config.json записаны позиция/размер/развёрнутость
            // (сохраняются каждый кадр закрытия); восстанавливаем их,
            // чтобы пользователю не приходилось снова двигать окно
            // и жать «развернуть». Переменные TELLICO_WIN_W/H (скрин-
            // шот-тесты) имеют приоритет, как и развёрнутость.
            let saved = crate::config::get("win_maximized") == "true";
            let sw = crate::config::get("win_w").parse::<f32>().ok();
            let sh = crate::config::get("win_h").parse::<f32>().ok();
            let sx = crate::config::get("win_x").parse::<f32>().ok();
            let sy = crate::config::get("win_y").parse::<f32>().ok();
            let w = env_w.or(sw).unwrap_or(1100.0);
            let h = env_h.or(sh).unwrap_or(700.0);
            // позицию применяем ВСЕГДА (и при развёрнутости):
            // после снятия maximized окно вернётся на сохранённое
            // место, а не в дефолтный угол экрана
            let mut vb = egui::ViewportBuilder::default().with_inner_size([w, h]);
            if let (Some(x), Some(y)) = (sx, sy) {
                vb = vb.with_position([x, y]);
            }
            if saved {
                vb = vb.with_maximized(true);
            }
            vb
        }
            // W54-тесты: если задан TELLICO_WIN_W/H (скриншот-
            // проверки узких окон), минимум окна НЕ мешает тесту
            .with_min_inner_size([
                std::env::var("TELLICO_WIN_W")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                    .map(|w| w.min(700.0))
                    .unwrap_or(700.0),
                450.0,
            ])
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
            // store the mode: dialogs open a few frames later, once
            // the main window has its real size (egui clamps a new
            // window's default_size to the content rect of the moment,
            // which is tiny on the very first frames)
            app.shot_mode = shot;
            Ok(Box::new(app))
        }),
    )
}

/// Open the requested TELLICO_SHOT dialogs — called from the app's
/// draw() once the main window has settled (frame counter ≥ 3).
pub fn apply_shot_mode(app: &mut app::TellicoApp) {
    let shot = app.shot_mode.clone();
    if shot.is_empty() {
        return;
    }
    match shot.as_str() {
        "fields" => app.open_fields_dialog(),
        "multi" => {
            // Fields + EditEntry open at the same time (the
            // window manager z-order keeps both on screen); the
            // third window demonstrates more than two
            app.open_fields_dialog();
            app.open_dialog(crate::app::Dialog::EditEntry(0));
            app.open_dialog(crate::app::Dialog::Borrowers);
        }
        "warn" => {
            // an entry editor with unsaved changes: opening
            // another dialog (Fields) must show the warning and
            // NOT switch until the user answers
            app.begin_edit(0);
            app.edit_buf.push(("title".into(), "Черновик".into()));
            app.open_dialog(crate::app::Dialog::Fields);
        }
        "raise" => {
            // z-order self-test: two windows open; simulate
            // clicking the Fields window raises it on top
            app.open_fields_dialog();
            app.open_dialog(crate::app::Dialog::EditEntry(0));
            // the edit editor is on top; now "click" Fields
            app.raise_dialog(&crate::app::Dialog::Fields);
        }
        "edit" => {
            app.begin_edit(0);
        }
        "newcoll" => {
            app.dialog = app::Dialog::NewCollection;
        }
        "book" => {
            app.new_collection(crate::data::collection::CollectionType::Book);
        }
        "bookfull" => {
            // 30 entries: the list scrolls; the scrollbar must sit at
            // the right edge of the entries panel at the FULL width
            app.new_collection(crate::data::collection::CollectionType::Book);
            for k in 1..=30 {
                app.add_entry(&[
                    ("title".into(), format!("Книга {:02} о программировании", k)),
                    (
                        "author".into(),
                        format!("Автор {}{}", "АБВГДЕЖЗИК".chars().nth(k % 10).unwrap(), "ов"),
                    ),
                    ("year".into(), format!("{}", 1990 + (k * 7) % 35)),
                    ("rating".into(), format!("{}", (k % 5) + 1)),
                ]);
            }
            // like after a file load: nothing is selected or shown —
            // the details panel appears only after a click on a row
            app.selected.clear();
            app.current_entry = None;
        }
        "about" => {
            // окно «О программе» (проверка языка текста)
            app.open_dialog(crate::app::Dialog::About);
        }
        "narrow" => {
            // УЗКОЕ окно (700px): колонки таблицы сжаты равномерно,
            // панель Группа узкая — заголовок длинной группы ПЕРЕНО-
            // сится (по словам / через тире на половине слова)
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("genre", "Жанр");
            f.flags = crate::data::field::ALLOW_GROUPED;
            app.doc.cur_mut().add_field(f);
            for k in 1..=30 {
                app.add_entry(&[
                    ("title".into(), format!("Книга {:02}", k)),
                    ("author".into(), "Автор".into()),
                    ("year".into(), "2001".into()),
                    ("rating".into(), "4".into()),
                    (
                        "genre".into(),
                        if k % 3 == 0 {
                            "Современная зарубежная литература".into()
                        } else {
                            "Длинныйжанрназваниекотороеневлезает".into()
                        },
                    ),
                ]);
            }
            app.group_field = "genre".into();
        }
        "colmenu" => {
            // меню «Колонки таблицы» открыто (проверка разделителя)
            app.new_collection(crate::data::collection::CollectionType::Book);
            app.add_entry(&[("title".into(), "Книга".into()), ("author".into(), "Автор".into()),
                ("year".into(), "2001".into()), ("rating".into(), "4".into())]);
            app.table_menu_pos = Some(egui::pos2(300.0, 200.0));
        }
        "viewlink" => {
            // просмотр записи со связями: панель «Детали» рисует
            // поле-ссылку аккуратными строками, без налезания
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[
                ("title".into(), "Книга одна".into()),
                ("author".into(), "Автор Разов".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга две".into()),
                ("author".into(), "Автор Двое".into()),
            ]);
            app.update_entry(1, &[("related".into(), "1; 2".into())]);
            app.current_entry = Some(1);
        }
        "full30" => {
            // 30 entries + a selected entry: the entries table
            // SCROLLS while the details panel is open (scrollbar gap
            // measurement)
            app.new_collection(crate::data::collection::CollectionType::Book);
            for k in 1..=30 {
                app.add_entry(&[
                    ("title".into(), format!("Книга {:02} о программировании", k)),
                    (
                        "author".into(),
                        format!("Автор {}{}", "АБВГДЕЖЗИК".chars().nth(k % 10).unwrap(), "ов"),
                    ),
                    ("year".into(), format!("{}", 1990 + (k * 7) % 35)),
                    ("rating".into(), format!("{}", (k % 5) + 1)),
                ]);
            }
            app.current_entry = Some(app.doc.cur().entries[2].borrow().id);
        }
        "longview" => {
            // ДЛИННАЯ запись: панель просмотра скроллится — хендл
            // плавающего скролла виден ВЕСЬ (проверка зазора 6px от
            // края панели и что полоса не «оторвана» при ресайзе)
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut para = String::new();
            for k in 1..=40 {
                para.push_str(&format!(
                    "Абзац {}: длинный текст о программировании и коллекциях,                      который заполняет панель просмотра записи до скролла. ",
                    k
                ));
            }
            app.add_entry(&[
                ("title".into(), "Толстая книга о тестировании скроллбара".into()),
                ("author".into(), "Автор Длинный".into()),
                ("year".into(), "2024".into()),
                ("rating".into(), "5".into()),
                ("genre".into(), "Техническая литература".into()),
                ("comments".into(), para),
            ]);
            app.current_entry = Some(app.doc.cur().entries[0].borrow().id);
        }
        "addfield" => {
            // the Add Field dialog on top of Поля коллекции (the
            // buttons must actually close it)
            app.open_fields_dialog();
            app.open_dialog(crate::app::Dialog::AddField);
        }
        "en" => {
            // English UI over a full book collection: the table columns,
            // toolbar and menu all switch through t()
            // W57-4: the screenshot mode must not overwrite the
            // user's saved interface language
            crate::i18n::set_lang_runtime("en");
            app.new_collection(crate::data::collection::CollectionType::Book);
            for k in 1..=25 {
                app.add_entry(&[
                    ("title".into(), format!("Programming Book {:02}", k)),
                    (
                        "author".into(),
                        format!("Author {}{}", "ABCDEFGHIJ".chars().nth(k % 10).unwrap(), "son"),
                    ),
                    ("year".into(), format!("{}", 1990 + (k * 7) % 35)),
                    ("rating".into(), format!("{}", (k % 5) + 1)),
                ]);
            }
        }
        "multicoll" => {

            // a group + comics) — the dropdown appears next to the
            // view buttons, links may cross collections
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            if let Some(pos) = app
                .doc
                .cur()
                .fields
                .iter()
                .position(|x| x.borrow().name == "related")
            {
                let f = app.doc.cur_mut().fields.remove(pos);
                app.doc.cur_mut().fields.insert(1, f);
            }
            app.add_entry(&[
                ("title".into(), "Книга одна".into()),
                ("author".into(), "Автор Разов".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга две".into()),
                ("author".into(), "Автор Двоев".into()),
            ]);
            app.update_entry(1, &[("related".into(), "1; 2".into())]);
            // a second named collection INSIDE the same file
            let mut c = crate::data::collection::Collection::new(
                crate::data::collection::CollectionType::ComicBook,
            );
            crate::collections::add_default_fields(&mut c);
            c.title = "Комиксы".into();
            app.doc.add_collection(c);
            app.doc.active = 0;
            // a comic entry (a global id — above the books' 1, 2)
            let id = app.doc.alloc_entry_id();
            let mut e = crate::data::entry::Entry::new(id);
            e.set_field("title", "Ран", true);
            app.doc.collections[1].add_entry(e);
            // the editor of entry 1 opens right away (like the
            // linkedit demo) — deterministic test position
            app.begin_edit(1);
            app.open_dialog(crate::app::Dialog::EditEntry(1));
        }
        "crossview" => {

            // the editor of the comic entry shows the group with the
            // BOOKS entries marked by their collection name
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[
                ("title".into(), "Книга одна".into()),
                ("author".into(), "Автор Разов".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга две".into()),
                ("author".into(), "Автор Двоев".into()),
            ]);
            let mut c = crate::data::collection::Collection::new(
                crate::data::collection::CollectionType::ComicBook,
            );
            crate::collections::add_default_fields(&mut c);
            c.title = "Комиксы".into();
            app.doc.add_collection(c);
            app.doc.active = 1;
            let cid = app.doc.alloc_entry_id();
            let mut e = crate::data::entry::Entry::new(cid);
            e.set_field("title", "Ран", true);
            app.doc.cur_mut().add_entry(e);
            app.doc.active = 0;
            // the books' entry 1 links itself, entry 2 AND the comic:
            // ONE group spanning both collections
            app.update_entry(1, &[("related".into(), format!("1; 2; {}", cid))]);
            // the comics side: the editor of «Ран» shows the group
            app.doc.active = 1;
            app.begin_edit(cid);
            app.open_dialog(crate::app::Dialog::EditEntry(cid));
        }
        "deleteadd" => {
            // УДАЛЕНИЕ и ПОВТОРНОЕ ДОБАВЛЕНИЕ записей: после
            // delete_selected у current_entry оставался удалённый id
            // (галочка «текущей» пропадала навсегда) — теперь
            // add_entry сразу делает новую запись ТЕКУЩЕЙ (выбор +
            // зелёная галочка в окнах связей и пикере)
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[("title".into(), "Старая".into())]);
            app.add_entry(&[("title".into(), "Ещё старая".into())]);
            app.update_entry(1, &[("related".into(), "1; 2".into())]);
            // пользователь выделяет ОБЕ и удаляет:
            app.selected.insert(1);
            app.selected.insert(2);
            app.delete_selected();
            // ...и добавляет новые записи заново СВЯЗАННЫМИ:
            let a = app.add_entry(&[("title".into(), "Новая А".into())]);
            let b = app.add_entry(&[("title".into(), "Новая Б".into())]);
            let _ = b;
            // add_entry ставит current на ПОСЛЕДНЮЮ добавленную:
            assert_eq!(app.current_entry, Some(b));
            assert!(app.selected.contains(&b));
            // группа связей и окно «Список связей» показывают
            // галочку у ТЕКУЩЕЙ записи:
            app.update_entry(a, &[("related".into(), format!("{}; {}", a, b))]);
            app.open_dialog(crate::app::Dialog::LinkGroups);
        }
        "afterdelete" => {

            // deleted programmatically — the books' own pair keeps
            // its group; «Книга одна»'s editor shows the two rows
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[("title".into(), "Книга одна".into())]);
            app.add_entry(&[("title".into(), "Книга две".into())]);
            let mut c = crate::data::collection::Collection::new(
                crate::data::collection::CollectionType::ComicBook,
            );
            crate::collections::add_default_fields(&mut c);
            c.title = "Комиксы".into();
            app.doc.add_collection(c);
            app.doc.active = 0;
            let cid = app.doc.alloc_entry_id();
            let mut e = crate::data::entry::Entry::new(cid);
            e.set_field("title", "Ран", true);
            app.doc.collections[1].add_entry(e);
            app.update_entry(1, &[("related".into(), format!("1; 2; {}", cid))]);
            app.remove_collection_at(1);
            app.begin_edit(1);
            app.open_dialog(crate::app::Dialog::EditEntry(1));
        }
        "emojigroup" => {
            // ПАНЕЛЬ ГРУПП: заголовок группы с ЭМОДЗИ в названии
            // жанра — цветная текстура ЛОЖИТСЯ ПОВЕРХ монохромного
            // глифа-фолбэка кнопки, вёрстка заголовка не меняется
            app.new_collection(crate::data::collection::CollectionType::Book);
            app.add_entry(&[
                ("title".into(), "Книга огня".into()),
                ("genre".into(), "\u{1F525} Огонь".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга воды".into()),
                ("genre".into(), "\u{1F30A} Вода".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Просто".into()),
                ("genre".into(), "\u{1F525} Огонь".into()),
            ]);
            app.group_field = "genre".into();
        }
        "emojilinks" => {
            // РЕДАКТОР ЗАПИСИ + ОКНО «СПИСОК СВЯЗЕЙ» + ПОЛЯ КОЛЛЕКЦИИ:
            // связанные записи с ЭМОДЗИ в названиях — строки списков
            // рисуются цветными текстурами поверх глифов
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            if let Some(pos) = app
                .doc
                .cur()
                .fields
                .iter()
                .position(|x| x.borrow().name == "related")
            {
                let f = app.doc.cur_mut().fields.remove(pos);
                app.doc.cur_mut().fields.insert(1, f);
            }
            // поле коллекции с эмодзи в НАЗВАНИИ (для «Поля коллекции»)
            app.add_entry(&[
                ("title".into(), "\u{1F525} Книга огня".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "\u{1F30A} Книга воды".into()),
            ]);
            app.update_entry(1, &[("related".into(), "1; 2".into())]);
            app.begin_edit(1);
            app.open_dialog(crate::app::Dialog::EditEntry(1));
            app.open_dialog(crate::app::Dialog::LinkGroups);
            app.open_dialog(crate::app::Dialog::Fields);
        }
        "linksort" => {
            // СОРТИРОВКА «Со связями сверху»: запись со связями —
            // в самом верху списка записей
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[("title".into(), "Книга без связей 1".into())]);
            app.add_entry(&[("title".into(), "Книга со связями".into())]);
            app.add_entry(&[("title".into(), "Книга без связей 2".into())]);
            app.update_entry(2, &[("related".into(), "1; 3".into())]);
            app.sort_combo = 7;
        }
        "linkgroupsort" => {
            // СОРТИРОВКА «Со связями сверху» с ГРУППОВОЙ связью
            // (редактор связей пишет «gN»): member_ids учитывает
            // группу — запись-член поднимается в верх списка
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[("title".into(), "Книга без связей 1".into())]);
            app.add_entry(&[("title".into(), "Книга со связями".into())]);
            app.add_entry(&[("title".into(), "Книга без связей 2".into())]);
            // СВЯЗЬ ЧЕРЕЗ ГРУППУ (как окно редактора связей): поле
            // записи хранит «g1» — ссылку на группу
            app.doc.next_link_group_id = 2;
            app.doc.link_groups.push(crate::data::links::LinkGroup {
                id: 1,
                field: "related".into(),
                members: vec![2],
                label: String::new(),
            });
            app.update_entry(2, &[("related".into(), "g1".into())]);
            app.sort_combo = 7;
        }
        "longtitle" => {
            // ДЛИННОЕ название + связь: иконка связей НЕ должна
            // «внутрь» текста (отступ вправо всегда)
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[("title".into(), "Очень длинное название книги которое не влезает в колонку таблицы целиком".into())]);
            app.add_entry(&[("title".into(), "Книга 2".into())]);
            app.update_entry(1, &[("related".into(), "2".into())]);
        }
        "emojiview" => {
            // ПАНЕЛЬ ПРОСМОТРА: запись с простым эмодзи 🔥 в title —
            // поле в панели должно рисоваться ЦВЕТНОЙ текстурой
            app.new_collection(crate::data::collection::CollectionType::Book);
            app.add_entry(&[
                ("title".into(), "\u{1F525} Книга огня".into()),
                ("author".into(), "Автор Разов".into()),
            ]);
            app.current_entry = Some(1);
        }
        "emojieditfire" => {
            // РЕДАКТОР ЗАПИСИ с ЭМОДЗИ в TextEdit-поле «Название»:
            // цветной Lanczos-глиф прямо в редактируемом тексте;
            // related-связь на запись 2 — строка в списке связей
            // редактора С ГАЛОЧКОЙ (запись 1 = текущая)
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[("title".into(), "\u{1F525} Книга огня".into())]);
            app.add_entry(&[("title".into(), "\u{1F30A} Книга воды".into())]);
            app.update_entry(1, &[("related".into(), "2".into())]);
            app.begin_edit(1);
            app.open_dialog(crate::app::Dialog::EditEntry(1));
        }
        "emojifield" => {

            // must render them as COLOR glyphs from the system
            // emoji font (no PNG icons)
            app.new_collection(crate::data::collection::CollectionType::Book);
            app.add_entry(&[
                ("title".into(), "\u{1F525} Книга огня".into()),
                ("author".into(), "\u{1F60E} Автор Крутой".into()),
            ]);

            // family — both must render as ONE color glyph, not as the
            // emoji plus a skin-color square
            app.add_entry(&[
                ("title".into(), "\u{1F44D}\u{1F3FD} Тон кожи".into()),
                ("author".into(), "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F466} Семья".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Просто книга".into()),
                ("author".into(), "Автор Простой".into()),
            ]);
            app.current_entry = Some(app.doc.cur().entries[1].borrow().id);
        }
        "crosspanel" => {

            // CROSS-COLLECTION link — clicking the comic row must
            // switch the file to its collection and show it
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[
                ("title".into(), "Книга одна".into()),
                ("author".into(), "Автор Разов".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга две".into()),
                ("author".into(), "Автор Двоев".into()),
            ]);

            // rows to SEE the table scroll to a clicked link record
            for n in 3..=40 {
                let t = format!("Заполнение {}", n);
                let a = format!("Автор {}", n);
                app.add_entry(&[
                    ("title".into(), t),
                    ("author".into(), a),
                ]);
            }
            let mut c = crate::data::collection::Collection::new(
                crate::data::collection::CollectionType::ComicBook,
            );
            crate::collections::add_default_fields(&mut c);
            c.title = "Комиксы".into();
            app.doc.add_collection(c);
            app.doc.active = 0;
            let cid = app.doc.alloc_entry_id();
            let mut e = crate::data::entry::Entry::new(cid);
            e.set_field("title", "Ран", true);
            app.doc.collections[1].add_entry(e);
            app.update_entry(1, &[("related".into(), format!("1; 2; {}", cid))]);
            // the details panel shows «Книга одна» with its links
            app.current_entry = Some(1);
            app.selected.clear();
            app.selected.insert(1);
        }
        "linklistwin" => {
            // окно «Список связей»: группы с членами; просматриваемая
            // запись выделена на всю ширину с зелёной галочкой
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            for title in ["Книга одна", "Книга две", "Книга три"] {
                app.add_entry(&[("title".into(), title.into())]);
            }
            app.update_entry(1, &[("related".into(), "1; 2; 3".into())]);
            app.current_entry = Some(1);
            app.open_dialog(crate::app::Dialog::LinkGroups);
        }
        "twogroups" => {
            // ДВЕ группы связей: кнопки [граф][карандаш] у КАЖДОЙ
            // строки группы (карандаш ПОСЛЕ граф-кнопки)
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            let mut f2 = crate::data::field::Field::new("series", "Серия");
            f2.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f2);
            for title in ["Книга одна", "Книга две", "Книга три", "Книга четыре"] {
                app.add_entry(&[("title".into(), title.into())]);
            }
            app.update_entry(1, &[("related".into(), "1; 2".into())]);
            app.update_entry(3, &[("series".into(), "3; 4".into())]);
            app.open_dialog(crate::app::Dialog::LinkGroups);
        }
        "graphwin" => {

            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            for title in ["Книга одна", "Книга две", "Книга три"] {
                app.add_entry(&[("title".into(), title.into())]);
            }
            app.update_entry(1, &[("related".into(), "1; 2; 3".into())]);
            app.open_dialog(crate::app::Dialog::LinkGroups);
            if let Some(g) = app.doc.link_groups.first() {
                app.link_graph_group = Some(g.id);
            }
        }
        "graphmulti" => {

            // panels show the home collection in parentheses on the
            // SECOND line; the display-type combo sits after the zoom
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[("title".into(), "Книга одна".into())]);
            app.add_entry(&[("title".into(), "Книга две".into())]);
            let mut c = crate::data::collection::Collection::new(
                crate::data::collection::CollectionType::ComicBook,
            );
            crate::collections::add_default_fields(&mut c);
            c.title = "Комиксы".into();
            app.doc.add_collection(c);
            let cid = app.doc.alloc_entry_id();
            let mut e = crate::data::entry::Entry::new(cid);
            e.set_field("title", "Ран", true);
            app.doc.collections[1].add_entry(e);
            // add_collection above made the COMICS the active one; the
            // link group below lives in the BOOKS (collection 0)
            app.doc.active = 0;
            app.update_entry(1, &[("related".into(), format!("1; 2; {}", cid))]);
            app.open_dialog(crate::app::Dialog::LinkGroups);
            if let Some(g) = app.doc.link_groups.first() {
                app.link_graph_group = Some(g.id);
            }
        }
        "graphfree" => {

            // mode — the panels are draggable, the reset button (the
            // aligned-panels icon) shows next to the combo
            app.shot_mode = "graphmulti".into();
            crate::apply_shot_mode(app);
            app.shot_mode = "graphfree".into();
            app.link_graph_layout = 2;
        }
        "firstfield" => {

            // «Пустая коллекция» path — NO default fields at all)
            // with a custom first field — the table column must list
            // ITS values
            app.new_file_empty("Заметки");
            let f = crate::data::field::Field::new("note", "Заметка");
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[("note".into(), "Купить хлеб".into())]);
            app.add_entry(&[("note".into(), "Позвонить в сервис".into())]);
            app.add_entry(&[("note".into(), "Прочитать статью".into())]);
        }
        "newfield" => {

            // pre-picked as Link — the NAME input must prefill «Связи»
            app.open_dialog(crate::app::Dialog::Fields);
            app.open_dialog(crate::app::Dialog::AddField);
            app.new_field_name = Some((
                String::new(),
                "New Field".into(),
                100,
                "General".into(),
                String::new(),
                String::new(),
            ));
        }
        "linkedit" => {
            // a collection with a Link field: the editor's link list
            // spans the full width, grows with the row count and shows
            // "id — title" per row
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            // put the link field right after "title" so the widget is
            // visible without scrolling the editor form
            if let Some(pos) = app
                .doc
                .cur()
                .fields
                .iter()
                .position(|x| x.borrow().name == "related")
            {
                let f = app.doc.cur_mut().fields.remove(pos);
                app.doc.cur_mut().fields.insert(1, f);
            }
            app.add_entry(&[
                ("title".into(), "Книга одна".into()),
                ("author".into(), "Автор Разов".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга две".into()),
                ("author".into(), "Автор Двоев".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга три".into()),
                ("author".into(), "Автор Трёшев".into()),
            ]);
            // entry 1 links to 2 and 3: ONE shared self-inclusive
            // group list — every member stores the same list with
            // every member in it (its own ✓ row included)
            app.update_entry(1, &[("related".into(), "1; 2; 3".into())]);
            app.begin_edit(1);
            app.open_dialog(crate::app::Dialog::EditEntry(1));
        }
        "viewsync" => {
            // W48-1 СЦЕНАРИЙ: редактор записи 1 ОТКРЫТ, ЗАТЕМ «клик»
            // по записи 2 в панели просмотра (current=2, как делает
            // open_link_target): выделение строки [2] в списке связей
            // РЕДАКТОРА должно СИНХРОННО перейти к записи 2
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            // related СРАЗУ после title — список связей виден БЕЗ
            // прокрутки формы редактора (для скрин-проверки)
            if let Some(pos) = app.doc.cur().fields.iter()
                .position(|x| x.borrow().name == "related")
            {
                let f = app.doc.cur_mut().fields.remove(pos);
                app.doc.cur_mut().fields.insert(1, f);
            }
            app.add_entry(&[("title".into(), "Книга одна".into())]);
            app.add_entry(&[("title".into(), "Книга две".into())]);
            app.update_entry(1, &[("related".into(), "1; 2".into())]);
            app.begin_edit(1);
            app.open_dialog(crate::app::Dialog::EditEntry(1));
            // «клик» в панели просмотра по связи [2] — запись 2
            // (как open_link_target): W48-1 — выделение строки [2]
            // списка связей редактора синхронно идёт за записью 2
            app.current_entry = Some(2);
        }
        "viewedit" => {
            // РЕДАКТОР записи 1 + ПАНЕЛЬ ПРОСМОТРА записи 2: галочка
            // в списке связей редактора — у ЗАПИСИ 2 (просматриваемой),
            // НЕ у записи 1 (редактируемой)
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            if let Some(pos) = app.doc.cur().fields.iter()
                .position(|x| x.borrow().name == "related")
            {
                let f = app.doc.cur_mut().fields.remove(pos);
                app.doc.cur_mut().fields.insert(1, f);
            }
            app.add_entry(&[("title".into(), "Книга одна".into())]);
            app.add_entry(&[("title".into(), "Книга две".into())]);
            app.add_entry(&[("title".into(), "Книга три".into())]);
            app.update_entry(1, &[("related".into(), "1; 2; 3".into())]);
            app.current_entry = Some(2);
            app.begin_edit(1);
            app.open_dialog(crate::app::Dialog::EditEntry(1));
        }
        "rating" => {
            // the editor with the interactive half-star rating picker
            // AND the details panel + the table column with the SAME
            // 3.5 value — both display modes must show 3.5 STARS
            // (
            app.new_collection(crate::data::collection::CollectionType::Book);
            // move the rating field right after the title
            if let Some(pos) = app
                .doc
                .cur()
                .fields
                .iter()
                .position(|x| x.borrow().field_type == crate::data::field::FieldType::Rating)
            {
                let f = app.doc.cur_mut().fields.remove(pos);
                app.doc.cur_mut().fields.insert(1, f);
            }
            app.add_entry(&[
                ("title".into(), "Книга с оценкой".into()),
                ("rating".into(), "3.5".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга без оценки".into()),
                ("rating".into(), "5".into()),
            ]);
            app.begin_edit(1);
            // the details panel shows the same half stars
            app.current_entry = Some(1);
        }
        "fieldsdlg" => {
            // Поля коллекции + its child window Добавить поле
            app.new_collection(crate::data::collection::CollectionType::Book);
            app.add_entry(&[("title".into(), "Книга".into())]);
            app.open_dialog(crate::app::Dialog::Fields);
            app.open_dialog(crate::app::Dialog::AddField);
        }
        "editidle" => {
            // the editor of an UNCHANGED entry: «Сохранить запись»
            // must be disabled; the status shows the updated-record
            // message in Russian with id + title
            app.new_collection(crate::data::collection::CollectionType::Book);
            app.add_entry(&[
                ("title".into(), "Книга одна".into()),
                ("author".into(), "Автор Разов".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга две".into()),
                ("author".into(), "Автор Двоев".into()),
            ]);
            app.begin_edit(1);
            // the status like after a real save (update_entry(1, ...))
            let _ = app.update_entry(1, &[("author".into(), "Автор Разов".into())]);
        }
        "linksview" => {
            // view mode: the details panel's link list shows the
            // CURRENT entry too, marked with a ✓
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[
                ("title".into(), "Книга одна".into()),
                ("author".into(), "Автор Разов".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга две".into()),
                ("author".into(), "Автор Двоев".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга три".into()),
                ("author".into(), "Автор Трёшев".into()),
            ]);
            // entry 1 links to 2 and 3: the shared group list
            // includes the viewed entry itself (the ✓ row)
            app.update_entry(1, &[("related".into(), "1; 2; 3".into())]);
            app.current_entry = Some(1);
        }
        "closedlg" => {
            // the close-with-unsaved-changes dialog
            app.new_collection(crate::data::collection::CollectionType::Book);
            app.add_entry(&[("title".into(), "Книга одна".into())]);
            app.doc.dirty = true;
            app.open_dialog(crate::app::Dialog::ConfirmClose);
        }
        "selall" => {
            // simulate the Ctrl+A state: all visible entries selected
            app.new_collection(crate::data::collection::CollectionType::Book);
            for i in 1..=30 {
                let title = format!("Книга {:02}", i);
                let author = if i % 3 == 0 { "Иванов" } else if i % 3 == 1 { "Петров" } else { "Сидоров" };
                app.add_entry(&[("title".into(), title), ("author".into(), author.into())]);
            }
            app.selected = app.visible_entries().iter().map(|e| e.borrow().id).collect();
            app.status = "DBG placeholder".into();
        }
        "report" => {
            // the chart report dialog with the field picker
            app.new_collection(crate::data::collection::CollectionType::Book);
            app.add_entry(&[("title".into(), "Книга один".into()), ("author".into(), "Иванов".into())]);
            app.add_entry(&[("title".into(), "Книга два".into()), ("author".into(), "Петров".into())]);
            app.add_entry(&[("title".into(), "Книга три".into()), ("author".into(), "Иванов".into())]);
            app.open_dialog(crate::app::Dialog::Report);
        }
        "importdlg" => {
            // Импорт with the one-line buttons
            app.open_dialog(crate::app::Dialog::Import);
        }
        "exportdlg" => {
            // Экспорт with the one-line buttons
            app.open_dialog(crate::app::Dialog::Export);
        }
        "linkpick" => {
            // the editor with the link field + the picker open:
            // linked entries show ✅ and stay selected
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            if let Some(pos) = app
                .doc
                .cur()
                .fields
                .iter()
                .position(|x| x.borrow().name == "related")
            {
                let f = app.doc.cur_mut().fields.remove(pos);
                app.doc.cur_mut().fields.insert(1, f);
            }
            app.add_entry(&[("title".into(), "Запись один".into())]);
            app.add_entry(&[("title".into(), "Запись два".into())]);
            app.add_entry(&[("title".into(), "Запись три".into())]);
            for i in 4..=40 {
                app.add_entry(&[(("title".into()), format!("Запись {:02}", i))]);
            }
            // entry 1 links to 2 and 3 (the normal editor flow —
            // the shared list marks them ✅ in the picker)
            app.update_entry(1, &[("related".into(), "1; 2; 3".into())]);
            app.begin_edit(1);
            app.link_edit_field = Some("related".into());
            app.link_pick_open = true;
        }
        "linkadd" => {
            // the editor of a NEW entry with NO links: picking the
            // FIRST link must add ONLY the picked entry to the list —
            // the edited entry's own ✓ row must not sneak in, and the
            // row lands at the end (the user's empty-list flow)
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            app.add_entry(&[("title".into(), "Запись один".into())]);
            app.add_entry(&[("title".into(), "Запись два".into())]);
            app.add_entry(&[("title".into(), "Запись три".into())]);
            app.begin_edit(0);
            app.open_dialog(crate::app::Dialog::EditEntry(0));
            app.link_edit_field = Some("related".into());
            app.link_pick_open = true;
        }
        "viewlinks" => {
            // the details panel of an entry with links (clickable
            // "id — title" lines) and a long wrapping URL
            app.new_collection(crate::data::collection::CollectionType::Book);
            let mut f = crate::data::field::Field::new("related", "Связи записей");
            f.field_type = crate::data::field::FieldType::Link;
            app.doc.cur_mut().add_field(f);
            let mut url = crate::data::field::Field::new("url", "Сайт");
            url.field_type = crate::data::field::FieldType::Url;
            app.doc.cur_mut().add_field(url);
            app.add_entry(&[
                ("title".into(), "Книга одна".into()),
                (
                    "url".into(),
                    "https://www.example.org/very/long/path/that/does/not/fit/one/line?section=books&lang=ru&id=1234567890".into(),
                ),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга две".into()),
            ]);
            app.add_entry(&[
                ("title".into(), "Книга три".into()),
            ]);
            app.update_entry(1, &[("related".into(), "2; 3".into())]);
            app.current_entry = Some(1);
        }
        "settings" => {

            // Breeze Dark / Breeze Light theme combo
            app.open_dialog(crate::app::Dialog::Settings);
        }
        "printdlg" => {

            // collection name with the grouping in parentheses, no
            // "Title" column header line
            app.new_collection(crate::data::collection::CollectionType::Book);
            for k in 1..=6 {
                app.add_entry(&[
                    ("title".into(), format!("Книга {:02} о море", k)),
                    ("author".into(), format!("Автор {}ов", k)),
                    ("year".into(), format!("{}", 1990 + k)),
                ]);
            }
            app.print_group_field = Some("author".into());
            app.open_dialog(crate::app::Dialog::Print);
        }
        // W57-2: generic «dialog:<Name>» — opens ANY window over sample
        // data (three books + a second collection), for screenshot checks
        // of every window of the program
        m if m.starts_with("dialog:") => {
            use crate::app::Dialog as D;
            app.new_collection(crate::data::collection::CollectionType::Book);
            for k in 1..=3 {
                app.add_entry(&[
                    ("title".into(), format!("Книга {:02}", k)),
                    ("author".into(), format!("Автор {}ов", k)),
                    ("year".into(), format!("{}", 1990 + k)),
                ]);
            }
            app.create_collection_in_file(
                crate::data::collection::CollectionType::Video,
                "Фильмы",
            );
            app.switch_collection(0);
            app.selected.clear();
            app.current_entry = None;
            let name = &m["dialog:".len()..];
            match name {
                "RenameCollection" => app.open_dialog(D::RenameCollection),
                "DeleteCollection" => app.open_dialog(D::DeleteCollection),
                "AddCollection" => app.open_dialog(D::AddCollection),
                "Merge" => {
                    app.select_entry(1, 0);
                    app.selected.insert(2);
                    app.open_dialog(D::Merge);
                }
                "Filter" => app.open_dialog(D::Filter),
                "Borrowers" => app.open_dialog(D::Borrowers),
                "ConfirmDelete" => {
                    app.select_entry(1, 0);
                    app.open_dialog(D::ConfirmDelete);
                }
                "LendEntry" => {
                    app.select_entry(1, 0);
                    app.open_dialog(D::LendEntry(1));
                }
                "Fields" => app.open_fields_dialog(),
                "AddField" => app.open_dialog(D::AddField),
                "Settings" => app.open_dialog(D::Settings),
                "LinkGroups" => app.open_dialog(D::LinkGroups),
                "Export" => app.open_dialog(D::Export),
                "Import" => app.open_dialog(D::Import),
                "Print" => app.open_dialog(D::Print),
                "Report" => app.open_dialog(D::Report),
                "NewCollection" => app.open_dialog(D::NewCollection),
                "About" => app.open_dialog(D::About),
                "ConfirmClose" => app.open_dialog(D::ConfirmClose),
                "EditEntry" => {
                    app.select_entry(1, 0);
                    app.open_dialog(D::EditEntry(1));
                }
                "EditNew" => app.open_dialog(D::EditEntry(0)),
                other => eprintln!("TELLICO_SHOT: unknown dialog «{other}»"),
            }
        }
        _ => {}
    }
    app.shot_mode.clear();
}

/// App icon = the embedded resources/icons/32-apps-tellico.png (KDE app icon),
/// no filesystem lookups: the binary is self-contained.
fn load_icon() -> egui::IconData {
    let data: &[u8] = include_bytes!("../resources/icons/32-apps-tellico.png");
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
