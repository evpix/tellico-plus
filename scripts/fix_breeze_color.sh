#!/bin/bash
# Вернуть SVG-иконкам честный currentColor (цвет задаётся при
# рендере в icons.rs под тему: тёмный на светлой, белый на тёмной).
set -e
cd "$(dirname "$0")/.."
for f in resources/icons-breeze/*.svg; do
  sed -i 's/fill:#e9edf0/fill:currentColor/g' "$f"
done
grep -rl "fill:#e9edf0" resources/icons-breeze/ | wc -l
