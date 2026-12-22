#!/bin/sh
# Tellico+ — deleting files installed by install.sh.
# If the program is currently running, it needs to be terminated in advance.
set -e

NAME="tellico-plus"
rm -f "$HOME/.local/bin/$NAME" \
      "$HOME/.local/share/applications/$NAME.desktop" \
      "$HOME/.local/share/icons/$NAME.png"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$HOME/.local/share/applications" || true
fi
echo "Tellico+ has been removed."
