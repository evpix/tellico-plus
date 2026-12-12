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

## Этап 6 — fetch-источники (частично сделано)

- [x] Каркас `fetch/` (FetchKey/Request/Result, HTTP через ureq/rustls).
- [x] OpenLibrary (query.json, авторы, обложки) — src/fetch/openlibrary.rs.
- [x] TheMovieDB (поиск фильмов/персоналий, постеры) — src/fetch/themoviedb.rs.
- [x] Диалог поиска (меню Collection → Internet Search…) с выбором
      источника/ключа, чекбоксами результатов, добавлением в коллекцию.
- [x] API-ключи в настройках (JSON-конфиг ~/.config/tellico-plus).
- [ ] Остальные ~55 источников оригинала (Amazon, Discogs, IGDB, MusicBrainz,
      z39.50 и т.д.) — переносить по мере надобности.

## Этап 7 — прочее (backlog)

## Этап 7 — прочее (сделано в этой итерации)

- [x] Bibtex импорт/экспорт (парсер вместо btparse, макросы, преамбулы,
      ключи, crossref, стили кавычек) — src/translators/bibtex_*.
- [x] Bibtexml экспорт (authorlist/editorlist/keywords) — bibtexml.rs.
- [x] RIS импорт (tag/type maps, страничные SP/EP) — ris.rs.
- [x] CSV-импорт с маппингом заголовков (title/name) — csv_import.rs.
- [x] HTML и Text экспортёры — html.rs, text.rs.
- [x] Расширенный быстрый фильтр (field=value, regexp-правила) —
      filter_parser.rs + диалог фильтров.
- [x] Диаграммы-отчёты (Group Summary / Collection Size / Year
      Distribution) — charts.rs + окно отчётов с egui-барами.
- [x] Cite (\cite{...} в буфер обмена и LyX-pipe) — cite.rs.
- [x] Merge записей (заполнение пустых полей + объединение
      мульти-полей) — merger.rs.
- [x] Утилиты: ISBN-валидатор с полными таблицами Международного
      ISBN-агентства (1805+49 диапазонов), UPC-контрольная сумма, LCCN
      formalize, bibtexhandler (ключи, таблица трансляции LaTeX↔UTF-8,
      80 символов) — src/utils/.
- [x] Конфиг JSON (~/.config/tellico-plus) вместо KConfig + диалог
      настроек — config.rs.
- [x] Диалоги импорта/экспорта со выбором формата.
- [x] Тесты: 52 (было 12).

## Этап 8 — печать, ONIX, редакторы (сделано)

- [x] Печать → PDF: собственный писатель PDF 1.4 в src/print.rs (A4,
      Helvetica/WinAnsi, разбивка на страницы, группированный отчёт как
      tellico-printing.xsl) + диалог Print в меню View.
- [x] ONIX-экспорт: натуральный порт xslt/tellico2onix.xsl (ONIX 2.1:
      Header/SentDate, Product/Contributor, MediaFile, Amazon-ссылка)
      + zip-архив с onix.xml и обложками — translators/onix.rs.
- [x] Редактор полей коллекции (CollectionFieldsDialog): правка
      заголовка/категории/allowed-значений/колонок таблиц, удаление
      полей, перемещение вверх/вниз, диалог добавления поля
      (name/title/type/category/default) — ui/mod.rs.
- [x] Поля Table/Table2 и Link в редакторе записей: табличный виджет
      (ячейки через «::», строки через U+2028) и url::title —
      TableFieldWidget/LinkFieldWidget.
- [x] Icon view (entryiconview): сетка обложек с выделением и
      переключателем представлений в меню View.
- [x] Импортёры: Alexandria (.yaml библиотеки, авторы-списки,
      edition→binding, isbn-fixup, обложки) и аудиофайлов (свой
      читатель ID3v1 + ID3v2.3/2.4 тегов вместо TagLib: TIT2/TPE1/
      TALB/TPE2/TYER/TCON/TRCK/COMM, жанры, длительность по MPEG-
      заголовку, группировка в альбомы) — translators/alexandria.rs,
      translators/audiofile.rs.
- [x] Fetch MusicBrainz (ws/2 release search, artist-credit, Cover
      Art Archive) и Discogs (database/search, tracklist из деталей
      релиза) для альбомов; ключи API в настройках — fetch/
      musicbrainz.rs, fetch/discogs.rs.
- [x] Тесты: 69.

## Этап 9 — встроенные иконки и новые источники (сделано)

- [x] Иконки из репозитория icons/ вшиты в бинарник (include_bytes!,
      47 иконок: типы коллекций, nocover-заглушки, звёзды рейтинга
      stars1–10, иконки источников, person/checkmark/cite) —
      src/icons.rs; иконка окна = icons/32-apps-tellico.png без
      чтения с диска.
- [x] GUI использует иконки: nocover-заглушка в icon view по типу
      коллекции, звёзды рейтинга в таблице записей, иконки типов в
      диалоге New Collection, иконка источника в диалоге Fetch.
- [x] Fetch BoardGameGeek (публичный XMLAPI2 без ключа: search +
      thing, designer/artist/publisher/category/mechanic, рейтинг)
      для настольных игр — fetch/boardgamegeek.rs.
- [x] Fetch LoC SRU (z3950.loc.gov, SRU 1.1 + MODS: title/namePart/
      publisher/dateIssued/identifier) для книг — fetch/sru.rs.
- [x] Импортёр CIW (Web of Science: FN/VR-записи, теги TI/AU/SO/PY/
      VL/BP/AB/DE/DO, мультистрочные авторы) — translators/ciw.rs,
      пункт в диалоге импорта.
- [x] Тесты: 83.

## Этап 10 — интерфейс по скриншотам KDE Tellico (сделано)

- [x] Тёмная тема Breeze Dark (breeze.rs: #31363b панели, #1d99f3
      акцент, выделение как в KDE) применяется при запуске.
- [x] Главное окно по скриншоту 1: русское меню (Файл/Правка/Вид/
      Коллекция/Настройка/Справка), тулбар с иконками+текстом (Новая
      коллекция, Открыть, Сохранить, Печать, Добавить запись, Поля,
      Отчёты, combo Группировать, поле Фильтр… + кнопка Фильтр),
      левая панель «Группа» с комбо-заголовком и «Все записи (N)»,
      toggle-кнопки вида (☰/▦) в углу таблицы, welcome-панель с
      вшитым логотипом, статусбар «Готово. | Всего записей: N»;
      панель «Детали» скрыта для пустой коллекции.
- [x] Диалог «Поля коллекции» по скриншоту 2: слева «Текущие поля»
      с Создать…/↑ Вверх/↓ Вниз/Удалить, справа «Свойства поля» /
      «Параметры значения» (шаблон, допустимые значения,
      форматирование) / «Характеристики поля» (3 чекбокса), низ:
      По умолчанию | OK/Отмена/Применить/Справка.
- [x] Диалог «Изменение записи» по скриншоту 3: таб «Общее», рамка
      формы с полем «Название», низ: Новая запись/Закрыть/Сохранить
      запись/Справка.
- [x] 23 иконки тулбара Breeze-стиля сгенерированы скриптом
      scripts/gen_toolbar_icons.py (PIL) и вшиты вместе с
      остальными; всего 70 иконок в бинарнике.
- [x] Русские названия стандартных полей в UI (field_title_ru) —
      данные в .tc остаются английскими, как в оригинале.
- [x] Проверено скриншотами под Xvfb (TELLICO_SHOT=…): все три
      экрана совпадают с референсами по данным VLM-проверки.
- [x] Тесты: 84.

## Этап 11 — поле связей, egui 0.38, эмодзи, окна рядом (сделано)

- [x] Поле связей между записями (коммит C++ 69ccad2) полностью
      перенесено: тип поля Link=100 (всегда AllowMultiple),
      Entry::link_ids()/links(), XML-экспорт с атрибутом id
      (<related id="2">Название</related> — id приоритетен при чтении),
      виджет редактора связей (список + Добавить связь/Удалить/Вверх/
      Вниз, двойной клик открывает связанную запись, диалог выбора
      записи без связей с самой собой), симметричная синхронизация
      LinkSync (добавление связи добавляет обратную ссылку на другой
      записи, удаление — удаляет; порядок ссылок сохраняется),
      удаление записей вычищает обратные ссылки; тесты на roundtrip
      и индексацию.
- [x] egui/eframe обновлены 0.33 → 0.38: новый trait App::ui
      (корневой Ui вместо Context), панели egui::Panel::top/bottom/
      left/right со .show(ui), Context::set_theme/style_of/
      set_style_of, CodeVisuals вместо code_bg_color, ImageSource для
      изображений; wayland-sys собирается через dlopen (прямая
      зависимость wayland-backend с фичей dlopen — системная
      libwayland-client не нужна), rfd собран с xdg-portal+async-std.
- [x] Эмодзи в интерфейсе: eframe фича system_fonts + явный
      system_font_fallback=true — недостающие глифы (в т.ч. эмодзи
      ⭐/✨/📚/👆/🔗) подгружаются из системных шрифтов (Noto Color
      Emoji через fontconfig); эмодзи добавлены в тексты UI
      (welcome-панель, подсказки, заголовки диалогов).
- [x] Новые окна рядом с другими: каскадное позиционирование всех
      диалогов (каждое следующее окно получает слот со смещением
      110×70, слоты выдаются по порядку создания), одновременное
      отображение нескольких диалогов (dialog_extra: списки
      диалогов рисуются вместе с основным, каждое окно в своём
      каскадном слоте, ни одно не скрывает главное окно и соседей).
- [x] Иконки: полный аудит — все 74 зарегистрированные иконки
      используются (тулбар, рейтинг, обложки, диалоги выбора типов,
      fetch-источники, должники); Link-редактор использует
      tb-add-entry/tb-delete/tb-up/tb-down; иконка person в диалоге
      Должники.
- [x] Зависимые (derived) поля: порт derivedvalue.cpp — шаблоны
      "%{field}" (спец-ключ @id, индексы значений %{author:2}/
      %{author:-1}, первая колонка таблиц), update_derived_values()
      пересчитывает значения при сохранении записи, проверка
      рекурсивных шаблонов is_recursive; тесты.
- [x] Мультивыбор Choice-полей (разрешить несколько значений):
      выпадающий список с чекбоксами, значения хранятся в порядке
      allowed через "; ".
- [x] Тесты: 89.

## Этап 12 — оконный менеджер, диалог «Поля коллекции», защита от потери изменений (сделано)

- [x] Диалог «Поля коллекции» переверстан: кнопки Создать…/Удалить/
      Вверх/Вниз смещены НАД списком «Текущие поля»; список и правая
      колонка (Свойства поля/Параметры значения/Характеристики поля)
      занимают всю высоту окна (egui::Panel::left + ScrollArea с
      auto_shrink(false) внутри окна, нижний ряд кнопок —
      Panel::bottom); окно регулируется мышью по высоте, как и по
      ширине; прокрутка списка на всю доступную ширину панели.
- [x] Оконный менеджер dialog_z: все диалоги приложения (включая
      Поля коллекции и Изменение записи) — равноправные окна в общем
      z-порядке; окна открываются одновременно (Fields + EditEntry +
      Должники вместе), клик по телу окна поднимает его наверх
      (raise_dialog), повторное открытие уже открытого окна фокусирует
      его; главный экран всегда остаётся видимым.
- [x] Предупреждение о несохранённых изменениях: «Поля коллекции»
      сравнивает структуру полей со снимком при открытии, «Изменение
      записи» — буферы со снимком entry; при закрытии окна (X/Закрыть/
      Отмена) или открытии другого окна поверх dirty-редактора (в т.ч.
      двойной клик по связи Link и «Новая запись») показывается
      «Несохранённые изменения» с кнопками Сохранить / Не сохранять /
      Отмена; без ответа окно не закрывается и другое не открывается;
      после ответа выполняется отложенное действие (закрытие или
      открытие следующего окна, снятие снапшотов).
- [x] Тестовые TELLICO_SHOT-режимы обновлены (fields/multi/warn/
      raise), скриншоты под Xvfb проверены визуально (VLM).

## Оставшийся backlog

- [ ] Полная локализация i18n (po-файлы) — сейчас только русские
      строки в UI; переводы других языков не подключены.
- [ ] XSLT-импорт внешних шаблонов (нужен XSLT-процессор — сейчас
      HTML/ONIX/PDF генерируются нативно без XSLT).
- [ ] Полный btparse-совместимый разбор .bib (вложенные конкатенации
      макросов в значениях, @proceedings-специфика).
- [ ] Barcode-сканирование (v4l) — платформозависимо.
- [ ] Остальные fetch-источники (~48: Amazon, IGDB, Goodreads,
      ComicVine, Anime/Manga-источники…) и импортёры (PDF, Collectorz,
      AMC, GCstar…). Key-источники требуют персональных ключей.
- [ ] DBus-интерфейс, KNS newstuff, обновление записей (entryupdater),
      экспорт Alexandria.
- [ ] Скрипты сборки AppImage/flatpak под Rust.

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
