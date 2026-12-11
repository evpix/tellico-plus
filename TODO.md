# TODO.md — план переписывания Tellico-Plus на Rust + egui

Цель: полный перевод C++/Qt/KDE-приложения (≈145 000 строк) на Rust с GUI
на `egui`/`eframe` (рендеринг — OpenGL/glow, **без Vulkan**).

## Принципы переноса

- Оригинальный код — эталон форматов данных и поведения. Руст-версия
  обязана читать и писать те же файлы: `.tc` (zip + `tellico.xml`) и
  plain-XML (синтаксис 11).
- Сохраняемые файлы не меняем: `logo.png`, `LICENSE`, `tellico.dtd`.
- Модель данных в Rust — `Rc<RefCell<…>>` вместо `QSharedData`/`KSharedPtr`,
  идентичность (`id`) вместо указателей.
- GUI переписываем на `egui` (immediate mode); часть виджетов Qt
  (QListView/QTreeView/QStackedWidget) заменяется эквивалентами egui
  (SidePanel + Table/Scroll).
- KDE-специфика (DBus-интерфейс, KNS «Get Hot New Stuff», Plasma-виджеты,
  уведомления KNotify, KCrash) в первый этап не переносится — вместо этого
  логирование в консоль и файл.
- Сеть: `ureq` (Rust-native HTTP), TLS через rustls — без Qt-network.
- Fetch-модули (IMDB, Discogs и пр.) — поэтапно: сначала общий каркас
  `fetch/` с интерфейсом, потом источники.

## Этап 0 — каркас (сделано)

- [x] Rust-проект: `Cargo.toml`, `src/main.rs`, eframe/egui, запуск окна.
- [x] Пустое окно приложения с логотипом, меню File/Edit/Collection.
- [x] Удалены CMake/KDE-файлы сборки, po/, doc/, icons (кроме logo.png).

## Этап 1 — ядро данных (src/core, src/models → src/data/)

- [x] `data::field` — Field: типы (Line/Para/Choice/Bool/Number/URL/Table2/
      Image/Date/Rating/Link), флаги (AllowMultiple/AllowGrouped/
      AllowCompletion/NoDelete/NoEdit/Derived), формат (Plain/Title/Name/
      Date/None), свойства (`props`), категория, описание, allowed-списки.
- [x] `data::field_format` — форматирование значений (автоформат имён/названий).
- [x] `data::entry` — Entry: id, поля, `field()/set_field()`, `title()`.
- [x] `data::collection` — Collection: типы (Base..BoardGame + Custom=101),
      title, поля по имени, списки записей, bibtex-preamble, macros,
      borrowers, фильтры.
- [x] `data::document` — Document: текущая коллекция, filename, изменённость
      (dirty), командный стек заменён на простые операции (undo/redo — этап 5).
- [x] `data::filter` — Filter и правила (equals, contains, begins with…).
- [x] `data::loan` + `borrower` — заимствования, who/uid/due/loaned dates.
- [x] `data::image` — образы: id, format, width/height, данные, base64.

## Этап 2 — XML I/O (src/translators → src/xml/)

- [x] Парсер `tellico.xml` v11 на `quick-xml`: корень `tellico`,
      `collection@type/title/entryTitle`, `fields/field/prop`,
      `bibtex-preamble`, `macros/macro`, `entry@id` c дочерними `field`
      текстовыми узлами, дата `cdate/mdate` (y/m/d), `images/image`,
      `borrowers/borrower/loan`, `filters/filter/rule`.
- [x] Обработка self-closing элементов (`<field/>`) — старый синтаксис 9.
- [x] `valueToXML` (запись): те же узлы, escape, кодировка UTF-8.
- [x] Zip-контейнер `.tc` (чтение и запись через `zip` crate).
- [x] `Document::load()` / `Document::save()` / `save_as()`.
- [x] `cargo test` — 12 тестов, включая полный roundtrip реальных `.tc`
      файлов из C++-test-suite (bibtex-format11, coins-format9,
      movies-many, tabletest, album-multi-disc).

## Этап 3 — GUI на egui (src/gui → src/ui/)

- [x] Главное окно: меню (File/Edit/View/Collection/Help).
- [x] Статус-строка с количеством записей.
- [x] Панель групп (левая): группировка по выбранному полю, счётчики.
- [x] Список записей (центральная колонка) с колонками Title + первая
      не-титульная колонка, по клику — просмотр записи.
- [x] Детальный просмотр записи (правая панель): все поля, изображение
      обложки (image field → base64 → ColorImage).
- [x] Диалог добавления/редактирования записи (модальное окно egui):
      Line/Para/Choice/Bool/Number/URL/Date/Rating/Image — ввод по типу.
- [x] Диалог удаления записи с подтверждением.
- [x] «New collection» — выбор типа из 13 стандартных шаблонов + Custom.
- [x] Открытие/сохранение файлов: file browser (rfd native dialog),
      последние файлы (recent files) в меню.
- [x] Фильтрация (быстрый поиск) — live text filter по всем полям.
- [x] Сортировка колонок (по title, по полю).
- [x] Экспорт CSV (все поля с данными) / импорт CSV (простой, по заголовкам).
- [x] About-диалог (логотип, версия, автор).
- [x] Горячие клавиши: Ctrl-O (Open), Ctrl-S (Save), Ctrl-N (New), Ctrl-A
      (Select all), Ctrl-Z/Y (Undo/Redo), Ctrl-Q (Quit), Del (удаление записи).

## Этап 4 — коллекции-шаблоны (src/collections → src/collections/)

- [x] Все 13 стандартных типов коллекций с полными наборами полей
      (перенесены из C++: Book, Video, Album/Music, Bibtex, ComicBook,
      Wine, Coin, Stamp, Card, Game, File, BoardGame + Base/Custom).
- [x] Choice-поля с allowed-списками (жанры, форматы и т.п.).

## Этап 5 — интерактивные функции

- [x] Заимствования: выдать/вернуть книгу, список должников, срок возврата.
- [x] Undo/Redo (простая история операций: add/delete/edit entry).
- [x] Group view ↔ flat view переключение.
- [x] Мультивыделение записей с пакетным удалением.

## Этап 6 — fetch-источники (незакончено, backlog)

- [ ] Каркас `fetch/` (Executor, Result, Config).
- [ ] Первые источники: TheMovieDB, Discogs, IGDB, OpenLibrary
      (в оригинале — десятки; переносятся по мере возможности).
- [ ] API-ключи в настройках (без KConfig → JSON-конфиг).

## Этап 7 — прочее (backlog)

- [ ] Полный перевод i18n (локализация интерфейса, po-файлы).
- [ ] Диаграммы/отчёты (charts), печать, экспорт HTML/PDF/Bibtex/BibTeXml/
      CSV-расширенный, ONIX и др. импортёры/экспортёры.
- [ ] Модификация полей коллекции (CollectionFieldsDialog).
- [ ] Barcode-сканирование (v4l) — платформозависимо, отложено.
- [ ] Полное покрытие тестами (cargo test) на data-слой.
- [ ] Скрипты сборки для AppImage/flatpak обновить под Rust.

## Что уже работает (этапы 0–5)

Окно egui-приложения открывается, поддерживает:
создание коллекции одного из 13 типов (шаблоны полей как в C++-версии),
открытие/сохранение `.tc` и `.xml`, редактирование записей во всех типах
полей, группировку и фильтрацию, заимствования, undo/redo, экспорт CSV,
логотип в About.

## Чего ещё не хватает (после этого коммита)

- Fetch-источники (TheMovieDB, Discogs, …) — каркаса нет, реальных
  источников нет.
- Продвинутые экспортёры (HTML-отчёты, Bibtex, …) и импортёры
  (Bibtex, RIS, CSV advanced, …).
- Локализация, печать, диаграммы.
- Поле Table/Table2 и Link-поля в GUI (данные сохраняются, но редактор
  упрощён — текстовый).
- Редактор структуры полей (диалог Fields пока только просмотр).
