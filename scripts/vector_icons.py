#!/usr/bin/env python3
"""Regenerate every toolbar/UI icon as a high-resolution MASTER.

The user asked for vector-crisp icons (no staircase edges). The app
rasterizes textures at runtime, so we render every icon as an
anti-aliased 128x128 master (8x supersampled shapes) — displayed at
16px the edges come out smooth at any scale, like Breeze SVG icons.

Every tb-*, ui-*, tw_* and the graph-grid icon is redrawn from scratch
with the same Breeze look (light-gray strokes, one accent blue).
Run from the repo root: python3 scripts/vector_icons.py
"""
import os
import sys

from PIL import Image, ImageDraw

OUT = sys.argv[1] if len(sys.argv) > 1 else "icons"
S = 128          # master resolution
SS = 4           # supersampling factor for the AA rendering
FG = (233, 237, 240, 255)     # Breeze light gray for dark theme
ACCENT = (61, 174, 233, 255)  # Breeze blue
WARN = (246, 185, 61, 255)    # Breeze yellow (only the rating star)
GRAY = (150, 158, 166, 255)   # secondary stroke


def master(draw_fn):
    """Render one icon at 128x128 with 4x supersampling."""
    big = Image.new("RGBA", (S * SS, S * SS), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)
    draw_fn(d, S * SS)
    return big.resize((S, S), Image.LANCZOS)


def save(img, name):
    img.save(os.path.join(OUT, name))
    print(" ", name)


def R(d, box, col, w=None, rad=None):
    """rounded-rect stroke, coordinates in master units (0..1)."""
    x0, y0, x1, y1 = [v * S * SS for v in box]
    w = (w or 0.06) * S * SS
    rad = (rad if rad is not None else 0.12) * S * SS
    d.rounded_rectangle([x0, y0, x1, y1], rad, outline=col, width=int(w))


def L(d, a, b, col, w=0.055):
    d.line(
        [a[0] * S * SS, a[1] * S * SS, b[0] * S * SS, b[1] * S * SS],
        fill=col,
        width=int(w * S * SS),
    )


def P(d, pts, col, w=0.055):
    xy = [(p[0] * S * SS, p[1] * S * SS) for p in pts]
    d.line(xy, fill=col, width=int(w * S * SS), joint="curve")


def C(d, c, r, col, w=0.055):
    x, y = c[0] * S * SS, c[1] * S * SS
    rr = r * S * SS
    d.ellipse([x - rr, y - rr, x + rr, y + rr], outline=col, width=int(w * S * SS))


def CD(d, c, r, col):
    x, y = c[0] * S * SS, c[1] * S * SS
    rr = r * S * SS
    d.ellipse([x - rr, y - rr, x + rr, y + rr], fill=col)


# ---------------------------------------------------------------- icons

def ic_new_coll(d, s):
    # a blank page + a sparkle: new collection
    R(d, (0.16, 0.08, 0.84, 0.92), FG)
    L(d, (0.32, 0.30), (0.68, 0.30), FG)
    L(d, (0.32, 0.44), (0.68, 0.44), FG)
    L(d, (0.32, 0.58), (0.56, 0.58), FG)
    CD(d, (0.78, 0.78), 0.10, ACCENT)
    L(d, (0.78, 0.68), (0.78, 0.88), (255, 255, 255, 255), 0.03)
    L(d, (0.68, 0.78), (0.88, 0.78), (255, 255, 255, 255), 0.03)


def ic_open(d, s):
    # an opening folder
    P(d, [(0.10, 0.24), (0.10, 0.80), (0.90, 0.80), (0.90, 0.36), (0.46, 0.36)], FG, 0.06)
    P(d, [(0.10, 0.24), (0.40, 0.24), (0.46, 0.36)], FG, 0.06)
    R(d, (0.30, 0.44, 0.74, 0.86), ACCENT, 0.05, 0.08)


def ic_save(d, s):
    # a floppy
    R(d, (0.14, 0.10, 0.86, 0.90), FG)
    R(d, (0.34, 0.10, 0.66, 0.38), FG, 0.05, 0.05)
    L(d, (0.42, 0.12), (0.42, 0.36), (0, 0, 0, 120), 0.04)
    L(d, (0.58, 0.12), (0.58, 0.36), (0, 0, 0, 120), 0.04)
    R(d, (0.28, 0.52, 0.72, 0.86), ACCENT, 0.05, 0.06)
    L(d, (0.36, 0.62), (0.64, 0.62), (255, 255, 255, 220), 0.03)
    L(d, (0.36, 0.72), (0.56, 0.72), (255, 255, 255, 220), 0.03)


def ic_print(d, s):
    # a printer: body + paper
    R(d, (0.12, 0.36, 0.88, 0.72), FG)
    R(d, (0.28, 0.10, 0.72, 0.40), FG, 0.05, 0.03)
    L(d, (0.36, 0.18), (0.64, 0.18), GRAY, 0.03)
    L(d, (0.36, 0.28), (0.64, 0.28), GRAY, 0.03)
    R(d, (0.26, 0.70, 0.74, 0.92), FG, 0.05, 0.03)
    CD(d, (0.20, 0.54), 0.045, ACCENT)
    L(d, (0.36, 0.80), (0.64, 0.80), GRAY, 0.03)
    L(d, (0.36, 0.86), (0.54, 0.86), GRAY, 0.03)


def ic_add_entry(d, s):
    # a card + a plus
    R(d, (0.10, 0.14, 0.66, 0.86), FG)
    L(d, (0.20, 0.32), (0.56, 0.32), FG)
    L(d, (0.20, 0.46), (0.56, 0.46), FG)
    L(d, (0.20, 0.60), (0.44, 0.60), FG)
    CD(d, (0.76, 0.74), 0.155, ACCENT)
    L(d, (0.76, 0.64), (0.76, 0.84), (255, 255, 255, 255), 0.035)
    L(d, (0.66, 0.74), (0.86, 0.74), (255, 255, 255, 255), 0.035)


def ic_fields(d, s):
    # a form with fields
    R(d, (0.12, 0.08, 0.88, 0.92), FG)
    L(d, (0.24, 0.26), (0.76, 0.26), FG, 0.045)
    R(d, (0.24, 0.38, 0.76, 0.52), ACCENT, 0.035, 0.04)
    L(d, (0.24, 0.62), (0.76, 0.62), FG, 0.045)
    L(d, (0.24, 0.74), (0.60, 0.74), FG, 0.045)


def ic_reports(d, s):
    # a bar chart
    R(d, (0.12, 0.10, 0.88, 0.90), FG)
    R(d, (0.24, 0.56, 0.38, 0.78), ACCENT, None, 0.02)
    R(d, (0.44, 0.40, 0.58, 0.78), FG, None, 0.02)
    R(d, (0.64, 0.24, 0.78, 0.78), ACCENT, None, 0.02)


def ic_links(d, s):
    # two cards connected by a chain line
    R(d, (0.06, 0.10, 0.44, 0.50), FG)
    R(d, (0.56, 0.50, 0.94, 0.90), FG)
    P(d, [(0.36, 0.42), (0.64, 0.58)], ACCENT, 0.05)
    CD(d, (0.40, 0.44), 0.06, ACCENT)
    CD(d, (0.60, 0.56), 0.06, ACCENT)


def ic_filter(d, s):
    # a funnel
    P(d, [(0.10, 0.18), (0.90, 0.18), (0.60, 0.52), (0.60, 0.84), (0.40, 0.84), (0.40, 0.52)], FG, 0.06)


def ic_group(d, s):
    # three sorted rows + a right-pointing triangle
    for y in (0.14, 0.40, 0.66):
        R(d, (0.08, y, 0.60, y + 0.20), FG, None, 0.06)
    d.polygon([(0.70 * S * SS, 0.28 * S * SS), (0.92 * S * SS, 0.50 * S * SS),
               (0.70 * S * SS, 0.72 * S * SS)], fill=ACCENT)


def ic_view_list(d, s):
    # rows
    R(d, (0.12, 0.10, 0.88, 0.90), FG)
    for y in (0.24, 0.40, 0.56, 0.72):
        CD(d, (0.24, y), 0.035, ACCENT if y == 0.24 else FG)
        L(d, (0.34, y), (0.78, y), FG, 0.035)


def ic_view_icons(d, s):
    # a 2x2 grid of tiles
    for (x, y) in [(0.14, 0.14), (0.54, 0.14), (0.14, 0.54), (0.54, 0.54)]:
        col = ACCENT if (x, y) == (0.14, 0.14) else FG
        R(d, (x, y, x + 0.32, y + 0.32), col, None, 0.05)


def ic_undo(d, s):
    # a curved arrow sweeping LEFT with a full triangular arrowhead
    d.arc([0.24 * S * SS, 0.24 * S * SS, 0.80 * S * SS, 0.80 * S * SS],
          60, 270, fill=ACCENT, width=int(0.06 * S * SS))
    # the arrowhead at the arc's left end, pointing down-left
    d.polygon(
        [
            (0.52 * S * SS, 0.80 * S * SS),
            (0.30 * S * SS, 0.60 * S * SS),
            (0.62 * S * SS, 0.62 * S * SS),
        ],
        fill=ACCENT,
    )


def ic_redo(d, s):
    # a curved arrow sweeping RIGHT with a full triangular arrowhead
    d.arc([0.20 * S * SS, 0.24 * S * SS, 0.76 * S * SS, 0.80 * S * SS],
          -90, 120, fill=ACCENT, width=int(0.06 * S * SS))
    # the arrowhead at the arc's right end, pointing down-right
    d.polygon(
        [
            (0.48 * S * SS, 0.80 * S * SS),
            (0.70 * S * SS, 0.60 * S * SS),
            (0.38 * S * SS, 0.62 * S * SS),
        ],
        fill=ACCENT,
    )


def ic_delete(d, s):
    # a trash bin: can + lid + handle, ribs inside
    R(d, (0.26, 0.30, 0.74, 0.90), FG, 0.055, 0.08)
    d.polygon([(0.22 * S * SS, 0.24 * S * SS), (0.78 * S * SS, 0.24 * S * SS),
               (0.78 * S * SS, 0.30 * S * SS), (0.22 * S * SS, 0.30 * S * SS)],
              fill=FG)
    R(d, (0.40, 0.14, 0.60, 0.25), FG, 0.045, 0.03)
    L(d, (0.40, 0.40), (0.40, 0.82), GRAY, 0.035)
    L(d, (0.52, 0.40), (0.52, 0.82), GRAY, 0.035)
    L(d, (0.64, 0.40), (0.64, 0.82), GRAY, 0.035)


def ic_check(d, s):
    # a checkmark in a box
    R(d, (0.12, 0.12, 0.88, 0.88), FG)
    P(d, [(0.28, 0.52), (0.44, 0.68), (0.72, 0.34)], ACCENT, 0.07)


def ic_close(d, s):
    # an X in a box
    R(d, (0.12, 0.12, 0.88, 0.88), FG)
    P(d, [(0.32, 0.32), (0.68, 0.68)], FG, 0.06)
    P(d, [(0.32, 0.68), (0.68, 0.32)], FG, 0.06)


def ic_help(d, s):
    # a question mark: the hook drawn as THREE strokes meeting exactly
    w = int(0.09 * S * SS)
    # left arm down to mid, top arc to right arm, right arm down
    L(d, (0.32, 0.34), (0.32, 0.48), FG, 0.09)
    d.arc([0.32 * S * SS, 0.16 * S * SS, 0.68 * S * SS, 0.52 * S * SS],
          180, 360, fill=FG, width=w)
    L(d, (0.68, 0.34), (0.68, 0.44), FG, 0.09)
    L(d, (0.68, 0.44), (0.5, 0.62), FG, 0.09)
    L(d, (0.5, 0.62), (0.5, 0.70), FG, 0.09)
    CD(d, (0.5, 0.86), 0.06, FG)


def ic_configure(d, s):
    # a gear
    C(d, (0.5, 0.5), 0.30, FG, 0.07)
    C(d, (0.5, 0.5), 0.11, FG, 0.06)
    import math
    for k in range(8):
        a = k * math.pi / 4
        x0, y0 = 0.5 + 0.40 * math.cos(a), 0.5 + 0.40 * math.sin(a)
        x1, y1 = 0.5 + 0.52 * math.cos(a), 0.5 + 0.52 * math.sin(a)
        L(d, (x0, y0), (x1, y1), FG, 0.09)


def ic_find(d, s):
    # a magnifier: lens + thick diagonal handle STARTING at the ring
    C(d, (0.42, 0.40), 0.26, FG, 0.07)
    # the handle starts exactly on the ring's edge (45° point)
    r = 0.26 + 0.035
    import math
    x0 = 0.42 + r * math.cos(math.pi / 4)
    y0 = 0.40 + r * math.sin(math.pi / 4)
    d.line([(x0 * S * SS, y0 * S * SS), (0.88 * S * SS, 0.86 * S * SS)],
           fill=FG, width=int(0.12 * S * SS))


def ic_up(d, s):
    P(d, [(0.5, 0.18), (0.86, 0.54), (0.68, 0.54), (0.68, 0.86), (0.32, 0.86), (0.32, 0.54), (0.14, 0.54)], FG, 0.05)


def ic_down(d, s):
    P(d, [(0.5, 0.82), (0.86, 0.46), (0.68, 0.46), (0.68, 0.14), (0.32, 0.14), (0.32, 0.46), (0.14, 0.46)], FG, 0.05)


def ic_updown(d, s):
    # two full arrowheads + shafts: up at left, down at right
    d.polygon([(0.34 * S * SS, 0.10 * S * SS), (0.52 * S * SS, 0.32 * S * SS),
               (0.16 * S * SS, 0.32 * S * SS)], fill=FG)
    L(d, (0.34, 0.30), (0.34, 0.90), FG, 0.075)
    d.polygon([(0.66 * S * SS, 0.90 * S * SS), (0.84 * S * SS, 0.68 * S * SS),
               (0.48 * S * SS, 0.68 * S * SS)], fill=FG)
    L(d, (0.66, 0.10), (0.66, 0.70), FG, 0.075)


def ic_defaults(d, s):
    # a reset: an almost-full circle with a triangular arrowhead
    d.arc([0.18 * S * SS, 0.18 * S * SS, 0.82 * S * SS, 0.82 * S * SS],
          -60, 230, fill=FG, width=int(0.07 * S * SS))
    # the arrowhead where the arc STARTS (upper right), pointing right
    d.polygon(
        [
            (0.82 * S * SS, 0.34 * S * SS),
            (0.98 * S * SS, 0.42 * S * SS),
            (0.82 * S * SS, 0.52 * S * SS),
        ],
        fill=FG,
    )


def ic_graph_grid(d, s):
    # four visibly aligned panels (the free-mode reset)
    for (x, y) in [(0.06, 0.06), (0.54, 0.06), (0.06, 0.54), (0.54, 0.54)]:
        col = ACCENT if (x, y) == (0.06, 0.06) else FG
        R(d, (x, y, x + 0.40, y + 0.40), col, 0.045, 0.07)
        L(d, (x + 0.10, y + 0.20), (x + 0.30, y + 0.20), col, 0.035)
        L(d, (x + 0.10, y + 0.28), (x + 0.24, y + 0.28), col, 0.03)


def ic_sparkle(d, s):
    # a four-ray sparkle
    P(d, [(0.5, 0.08), (0.58, 0.42), (0.92, 0.5), (0.58, 0.58), (0.5, 0.92), (0.42, 0.58), (0.08, 0.5), (0.42, 0.42)], ACCENT, 0.05)


def ic_person(d, s):
    CD(d, (0.5, 0.32), 0.16, FG)
    d.pieslice([0.18 * S * SS, 0.52 * S * SS, 0.82 * S * SS, 1.0 * S * SS], 180, 360, fill=FG)


def ic_person_open(d, s):
    CD(d, (0.38, 0.32), 0.14, FG)
    d.pieslice([0.10 * S * SS, 0.52 * S * SS, 0.66 * S * SS, 1.0 * S * SS], 180, 360, fill=FG)
    CD(d, (0.74, 0.36), 0.09, ACCENT)
    d.pieslice([0.62 * S * SS, 0.62 * S * SS, 0.94 * S * SS, 1.0 * S * SS], 180, 360, fill=ACCENT)


# The rating star — a proper 5-point star with anti-aliased edges,
# used by the interactive picker's background/emphasis drawing. The
# on/off halves (left colored / right gray) come from the caller's
# clipping — the ICON is the star shape itself.
def star_points(cx, cy, r):
    # the star's point UP (screen y grows downward: start at -90°)
    import math
    pts = []
    for k in range(10):
        a = -math.pi / 2 + k * math.pi / 5
        rr = r if k % 2 == 0 else r * 0.42
        pts.append((cx + rr * math.cos(a), cy + rr * math.sin(a)))
    return pts


def ic_star_on(d, s):
    pts = star_points(0.5, 0.5, 0.42)
    d.polygon([(x * S * SS, y * S * SS) for x, y in pts], fill=WARN)


def ic_star_off(d, s):
    pts = star_points(0.5, 0.5, 0.42)
    d.polygon([(x * S * SS, y * S * SS) for x, y in pts], outline=GRAY, width=int(0.05 * S * SS))


def ic_checkmark(d, s):
    P(d, [(0.14, 0.52), (0.40, 0.78), (0.90, 0.22)], ACCENT, 0.10)


def ic_tw_link(d, s):
    ic_links(d, s)


def ic_tw_point_up(d, s):
    P(d, [(0.5, 0.10), (0.90, 0.62), (0.66, 0.62), (0.66, 0.90), (0.34, 0.90), (0.34, 0.62), (0.10, 0.62)], FG, 0.05)


def ic_tw_star(d, s):
    ic_star_on(d, s)


def ic_tw_books(d, s):
    # two books
    R(d, (0.10, 0.20, 0.46, 0.86), FG)
    R(d, (0.54, 0.20, 0.90, 0.86), FG)
    L(d, (0.28, 0.20), (0.28, 0.86), GRAY, 0.03)
    L(d, (0.72, 0.20), (0.72, 0.86), GRAY, 0.03)


def ic_tw_person(d, s):
    ic_person(d, s)


def ic_tw_sparkles(d, s):
    ic_sparkle(d, s)


def ic_cite(d, s):
    # quotation marks
    for x in (0.22, 0.62):
        d.arc([(x - 0.14) * S * SS, 0.24 * S * SS, (x + 0.14) * S * SS, 0.62 * S * SS], 160, 350, fill=FG, width=int(0.06 * S * SS))
        CD(d, (x, 0.74), 0.05, FG)


ICONS = {
    "tb-new-collection.png": ic_new_coll,
    "tb-open.png": ic_open,
    "tb-save.png": ic_save,
    "tb-print.png": ic_print,
    "tb-add-entry.png": ic_add_entry,
    "tb-fields.png": ic_fields,
    "tb-reports.png": ic_reports,
    "tb-links.png": ic_links,
    "tb-filter.png": ic_filter,
    "tb-group.png": ic_group,
    "tb-view-list.png": ic_view_list,
    "tb-view-icons.png": ic_view_icons,
    "tb-undo.png": ic_undo,
    "tb-redo.png": ic_redo,
    "tb-delete.png": ic_delete,
    "tb-check.png": ic_check,
    "tb-close.png": ic_close,
    "tb-help.png": ic_help,
    "tb-configure.png": ic_configure,
    "tb-find.png": ic_find,
    "tb-up.png": ic_up,
    "tb-down.png": ic_down,
    "tb-updown.png": ic_updown,
    "tb-defaults.png": ic_defaults,
    "tb-graph-grid.png": ic_graph_grid,
    "ui-sparkle.png": ic_sparkle,
    "ui-person.png": ic_person,
    "person.png": ic_person,
    "person-open.png": ic_person_open,
    "checkmark.png": ic_checkmark,
    "cite.png": ic_cite,
    "star_on.png": ic_star_on,
    "star_off.png": ic_star_off,
    "tw_link.png": ic_tw_link,
    "tw_point_up.png": ic_tw_point_up,
    "tw_star.png": ic_tw_star,
    "tw_books.png": ic_tw_books,
    "tw_person.png": ic_tw_person,
    "tw_sparkles.png": ic_tw_sparkles,
}

for name, fn in ICONS.items():
    img = master(fn)
    save(img, name)

print("vector_icons.py OK")
