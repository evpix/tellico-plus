#!/bin/sh
# Tellico+ — install in system:
#   * binary        → ~/.local/bin/punto-lincher
#   * icon          → ~/.local/share/icons/punto-lincher.png
#   * menu item      → ~/.local/share/applications/punto-lincher.desktop
# Nothing is touched outside $HOME; running it again updates the files.
set -e

NAME="tellico-plus"
HERE="$(cd "$(dirname "$0")" && pwd)"

BIN_SRC="$HERE/../target/release/$NAME"
[ -x "$BIN_SRC" ] || BIN_SRC="$HERE/$NAME"
DESKTOP_SRC="$HERE/$NAME.desktop"
ICON_SRC="$HERE/$NAME.png"

if [ ! -x "$BIN_SRC" ]; then
    echo "error: the binary $NAME was not found either in target/release or near the script" >&2
    echo "first, build it: cargo build --release" >&2
    exit 1
fi
for f in "$DESKTOP_SRC" "$ICON_SRC"; do
    if [ ! -f "$f" ]; then
        echo "error: not found $f" >&2
        exit 1
    fi
done

BIN_DST="$HOME/.local/bin"
APPS_DST="$HOME/.local/share/applications"
ICON_DST="$HOME/.local/share/icons"

mkdir -p "$BIN_DST" "$APPS_DST" "$ICON_DST"

install -m 0755 "$BIN_SRC" "$BIN_DST/$NAME"
install -m 0644 "$ICON_SRC" "$ICON_DST/$NAME.png"
install -m 0644 "$DESKTOP_SRC" "$APPS_DST/$NAME.desktop"

echo "installed:"
echo "  $BIN_DST/$NAME"
echo "  $ICON_DST/$NAME.png"
echo "  $APPS_DST/$NAME.desktop          (menu item)"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPS_DST" || true
fi
echo "Tellico+ is installed; restart the session or launch it from the menu."
