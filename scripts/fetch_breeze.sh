#!/bin/bash
# Собрать векторный набор Breeze SVG (KDE 6.14.0, LGPL) для Tellico+.
# Каждый SVG копируется под именем, которое понимает icons.rs;
# иконки Breeze монохромные и красятся через currentColor ->
# подменяем class ColorScheme-Text цветом текста при рендере.
set -e
BR=${1:-/tmp/breeze/x/breeze-icons-6.14.0}
OUT=resources/icons-breeze
rm -rf "$OUT"; mkdir -p "$OUT"

# (breeze-путь в actions/22, целевое имя приложения)
declare -A MAP=(
  # тулбар / UI
  [document-new]=tb-new-collection
  [document-open]=tb-open
  [document-save]=tb-save
  [document-print]=tb-print
  [entry-new]=tb-add-entry
  [document-edit]=tb-fields
  [office-chart-bar]=tb-reports
  [edit-link]=tb-links
  [view-filter]=tb-filter
  [view-group]=tb-group
  [view-list-details]=tb-view-list
  [view-list-icons]=tb-view-icons
  [edit-undo]=tb-undo
  [edit-redo]=tb-redo
  [edit-delete]=tb-delete
  [dialog-ok]=tb-check
  [window-close]=tb-close
  [help-contents]=tb-help
  [configure]=tb-configure
  [edit-find]=tb-find
  [go-up]=tb-up
  [go-down]=tb-down
  [arrow-up-double]=tb-updown
  [view-refresh]=tb-defaults
  [view-file-columns]=tb-graph-grid
  # UI-мелочи
  [news-subscribe]=ui-sparkle
  [im-user]=ui-person
  [im-user-away]=person_open
  [user]=person
  # звёзды/галочки/цитаты
  [view-media-favorite]=star_on
  [draw-star]=tw_star
  [view-media-favorite]=tw_sparkles
  [checkmark]=checkmark
  [format-text-blockquote]=cite
  [edit-link]=tw_link
  [go-up]=tw_point_up
  # типы коллекций (миметипы)
  [text-x-bibtex]=bibtex
  [audiobook]=book
  [audio-x-flac]=album
  [video-mp2t]=video
  [application-x-cbt]=comic
  [text-x-generic]=file
  [image-x-generic]=card
  [audio-x-generic]=game
  [application-x-archive]=boardgame
  [wine]=wine
)

# типы коллекций: bist粘连... см. ниже отдельный набор
declare -A MIMETYPE=(
  [text-x-bibtex]=bibtex
  [application-epub+zip]=book
  [audio-x-flac]=album
  [video-mp2t]=video
  [application-x-cbt]=comic
  [text-x-generic]=file
  [image-x-generic]=card
  [audio-x-generic]=game
  [application-x-archive]=boardgame
  [application-x-cd-image]=coin
  [application-vnd.oasis.opendocument.image]=stamp
  [application-x-fictionbook+xml]=wine
)

copy() { # src-file dst-name
  cp "$1" "$OUT/$2.svg"
}

# тулбарные экшены
for src in document-new document-open document-save document-print entry-new \
           document-edit office-chart-bar edit-link view-filter view-group \
           view-list-details view-list-icons edit-undo edit-redo edit-delete \
           dialog-ok window-close help-contents configure edit-find \
           go-up go-down arrow-up-double view-refresh view-file-columns \
           news-subscribe im-user im-user-away user checkmark \
           format-text-blockquote view-media-favorite draw-star; do
  f="$BR/icons/actions/22/$src.svg"
  [ -f "$f" ] || { echo "MISS action $src"; continue; }
  case "$src" in
    view-media-favorite) copy "$f" star_on; copy "$f" tw_sparkles; copy "$f" tw_star;;
    draw-star) copy "$f" star_off;;
    go-up) copy "$f" tb-up; copy "$f" tw_point_up;;
    im-user) copy "$f" ui-person;;
    im-user-away) copy "$f" person_open;;
    user) copy "$f" person;;
    news-subscribe) copy "$f" ui-sparkle;;
    format-text-blockquote) copy "$f" cite;;
    checkmark) copy "$f" checkmark;;
    edit-link) copy "$f" tb-links; copy "$f" tw_link;;
    *) copy "$f" "tb-$(echo $src | tr - _)";;
  esac
done

# «звёзды рейтинга» 1..10: Breeze не имеет кратных звёзд — рендерим их
# из star_on программно (icons.rs уже умеет рисовать звёзды сам;
# stars1..10 остаются векторными через SVG-генерацию ниже)
python3 - <<'EOF'
import os
star = open('resources/resources/icons-breeze/star_on.svg').read()
# подчистить: SVG со star_on = view-media-favorite (закрашенная звезда)
outline = open('resources/resources/icons-breeze/star_off.svg').read()  # draw-star контур
for k in range(1, 11):
    # k закрашенных + (10-k) контурных звёзд в ряд — генерируем свой SVG
    parts = []
    cell = 22
    w = cell * 10
    parts.append(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} 22">')
    parts.append('<defs><style type="text/css" id="current-color-scheme">.ColorScheme-Text { color:#232629; }</style></defs>')
    for i in range(10):
        filled = i < k
        src = star if filled else outline
        inner = src.split('viewBox', 1)[1]
        inner = inner.split('>', 1)[1]
        inner = inner.rsplit('</svg>', 1)[0]
        parts.append(f'<g transform="translate({i*cell},0)">{inner}</g>')
    parts.append('</svg>')
    open(f'resources/resources/icons-breeze/stars{k}.svg', 'w').write(''.join(parts))
print("stars1..10 generated")
EOF

# миметипы для типов коллекций
for src in text-x-bibtex application-epub+zip audio-x-flac video-mp2t \
           application-x-cbt text-x-generic image-x-generic audio-x-generic \
           application-x-archive application-x-cd-image \
           application-vnd.oasis.opendocument.image \
           application-x-fictionbook+xml; do
  f="$BR/icons/mimetypes/22/$src.svg"
  [ -f "$f" ] || { echo "MISS mime $src"; continue; }
  case "$src" in
    text-x-bibtex) copy "$f" bibtex;;
    application-epub+zip) copy "$f" book;;
    audio-x-flac) copy "$f" album;;
    video-mp2t) copy "$f" video;;
    application-x-cbt) copy "$f" comic;;
    text-x-generic) copy "$f" file;;
    image-x-generic) copy "$f" card;;
    audio-x-generic) copy "$f" game;;
    application-x-archive) copy "$f" boardgame;;
    application-x-cd-image) copy "$f" coin;;
    application-vnd.oasis.opendocument.image) copy "$f" stamp;;
    application-x-fictionbook+xml) copy "$f" wine;;
  esac
done

# nocover-* : «нет обложки» = перевёрнутый photographic film? проще:
# используйте image-x-generic + знак «нет» — берём emblem-pause? нет.
# В Breeze есть 'no' в emblems? — emblem-locked/unlocked. Оставляем PNG
# для nocover (фото-плейсхолдеры) как было: они содержательные.
echo "SVG-набор собран: $(ls $OUT | wc -l) файлов"
ls "$OUT" | head -50
