# Tellico+ — *Collection management software, free and simple* (Rust/egui port)

Для русского см. [README.ru.md](README.ru.md).

![Tellico+ logo](resources/logo.png)

Rust + [egui](https://github.com/emilk/egui) port of the KDE [Tellico](https://tellico-project.org)
application (original: Copyright 2001 Robby Stephenson <robby@periapsis.org>).

The GUI is rendered with **egui/eframe using the OpenGL (glow) backend —
no Vulkan**.

## Description

Tellico+ makes it easy to track your books, videos, music, even your wine and
anything else. A simple and intuitive interface shows cover images, groupings,
and any detail you want.

The data model and file formats are ported from the original C++/Qt/KDE code:

- reads and writes **`.tc`** files (a zip archive containing `tellico.xml`)
- reads and writes the **tellico XML v11** format (see `resources/data/tellico.dtd`),
  including older syntax (self-closing `<field/>` elements)
- 13 standard collection types with their full default field sets
  (Book, Video, Album, Bibliography, Comic Book, Wine, Coin, Stamp, Card,
  Game, File, Board Game, Custom)

## Current features

- create a collection from 13 standard templates
- add / edit / delete entries, all field types (text, paragraph, choice,
  multi-choice, yes/no, number, URL, table, image, date, rating)
- custom fields per collection (Fields dialog)
- group entries by any groupable field (toolbar combo)
- live text filter (search across all fields)
- sorting by any column, configurable columns, table and icon (cover) views
- entry links: link groups between collections, custom link names,
  the Link List window and a clickable link graph
- lending: borrow/return with due dates and a borrowers view
- undo/redo for entry operations
- open/save `.tc` and `.xml`, recent files menu
- import several `.tc` collection files: each becomes its own collection
  with its own name in the program
- CSV export and import
- print preview with a selectable grouping and PDF export
  (embedded DejaVu fonts — Cyrillic works everywhere)
- report charts (histogram by any field), save as image
- color emoji in field values, rendered from the system emoji font
  (fontconfig + swash — the same way GTK and Qt load emoji)
- Russian/English interface, Breeze Dark/Light theme (switchable in Settings),
  text size settings (buttons, panels/windows, entry fields)
- vector icons and the rating star, redrawn without jagged edges
- tooltips on every button and combo box, in the current interface language
- keyboard shortcuts (Ctrl-O/S/N/A/Z/Y/Q, Del)

## Building

```sh
cargo build --release
./target/release/tellico-plus
```

Requires Rust 1.75+ and an X11 or Wayland display at runtime
(OpenGL 3 via EGL/GLX).

## Install

The `dist/` folder of the repository contains an install script, an uninstall
script, a desktop launcher entry and an icon. After building the binary:

```sh
cargo build --release
sh dist/install.sh
```

The script copies the binary, the icon and the desktop entry into your home
(`~/.local/bin/tellico-plus`, `~/.local/share/icons/tellico-plus.png`,
`~/.local/share/applications/tellico-plus.desktop`) — nothing outside the
home directory is touched, and running it again simply updates the files.
The program then appears in the application menu under the name Tellico+.

To remove the installed files:

```sh
sh dist/uninstall.sh
```

## License

GPL-2.0-or-later — see [LICENSE](LICENSE).
