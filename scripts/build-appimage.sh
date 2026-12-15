#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Build a Tellico+ AppImage (backlog item "Скрипты сборки AppImage").
#
# Requirements on the build machine: rustc/cargo, linuxdeploy
# (AppImage), appimagetool or libtool; FUSE must be available to run
# linuxdeploy (or set APPIMAGE_EXTRACT_AND_RUN=1 on FUSE-less CI).
#
# Usage: scripts/build-appimage.sh [output-dir]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/dist}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"

echo "==> building release binary"
cargo build --release --manifest-path "$ROOT/Cargo.toml"
BIN="$ROOT/target/release/tellico-plus"
test -x "$BIN"

echo "==> assembling AppDir"
APPDIR="$WORK/tellico-plus.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/128x128/apps"
install -m 755 "$BIN" "$APPDIR/usr/bin/tellico-plus"

cat > "$APPDIR/usr/share/applications/tellico-plus.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Tellico+
Comment=Collection management software, free and simple
Exec=tellico-plus
Icon=tellico-plus
Terminal=false
Categories=Office;Database;KDE;
EOF

# the embedded KDE application icon doubles as the AppImage icon
install -m 644 "$ROOT/icons/32-apps-tellico.png" \
        "$APPDIR/usr/share/icons/hicolor/128x128/apps/tellico-plus.png" || true
install -m 644 "$ROOT/icons/32-apps-tellico.png" "$APPDIR/tellico-plus.png" || true

# minimal AppRun (linuxdeploy provides a better one when present)
cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
SELF="$(readlink -f "$0")"
HERE="$(dirname "$SELF")"
exec "$HERE/usr/bin/tellico-plus" "$@"
EOF
chmod +x "$APPDIR/AppRun"

if command -v linuxdeploy >/dev/null 2>&1; then
    echo "==> running linuxdeploy"
    OUTPUT="$OUT" linuxdeploy --appdir "$APPDIR" \
        --desktop-file "$APPDIR/usr/share/applications/tellico-plus.desktop" \
        --output appimage
else
    echo "==> linuxdeploy not found, trying appimagetool"
    mkdir -p "$OUT"
    appimagetool "$APPDIR" "$OUT/Tellico+-x86_64.AppImage"
fi

echo "==> done: $OUT"
