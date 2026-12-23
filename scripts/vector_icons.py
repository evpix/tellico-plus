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
    """Render one icon at 128x128 with 4x supersampling, then
    AUTO-CENTER: the content's bounding box is shifted so its center
    lands EXACTLY at (63.5, 63.5) — no icon sits crooked in its cell."""
    big = Image.new("RGBA", (S * SS, S * SS), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)
    draw_fn(d, S * SS)
    # auto-center on the supersampled canvas: bbox of non-transparent
    bbox = big.getbbox()  # alpha channel bbox = the content extent
    if bbox:
        cx = (bbox[0] + bbox[2]) / 2.0
        cy = (bbox[1] + bbox[3]) / 2.0
        target = (S * SS - 1) / 2.0
        dx = int(round(target - cx))
        dy = int(round(target - cy))
        if dx or dy:
            shifted = Image.new("RGBA", (S * SS, S * SS), (0, 0, 0, 0))
            shifted.paste(big, (dx, dy), big)
            big = shifted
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
    # a blank page + a plus badge at the page's bottom-right corner
    R(d, (0.16, 0.08, 0.80, 0.84), FG)
    L(d, (0.30, 0.28), (0.66, 0.28), FG)
    L(d, (0.30, 0.42), (0.66, 0.42), FG)
    L(d, (0.30, 0.56), (0.54, 0.56), FG)
    # the badge centered at (0.74, 0.74), the plus exactly centered
    CD(d, (0.74, 0.74), 0.14, ACCENT)
    L(d, (0.74, 0.65), (0.74, 0.83), (255, 255, 255, 255), 0.032)
    L(d, (0.65, 0.74), (0.83, 0.74), (255, 255, 255, 255), 0.032)


def ic_open(d, s):
    # an opening folder: back + tab + the accent document, all
    # symmetric about x=0.5 and centered
    P(d, [(0.10, 0.26), (0.10, 0.84), (0.90, 0.84), (0.90, 0.40)], FG, 0.06)
    P(d, [(0.10, 0.26), (0.42, 0.26), (0.52, 0.40), (0.90, 0.40)], FG, 0.06)
    R(d, (0.26, 0.42, 0.74, 0.90), ACCENT, 0.05, 0.06)


def ic_save(d, s):
    # a floppy: the label centered (0.34..0.66), shutter centered,
    # the label's two holes symmetric about x=0.5
    R(d, (0.14, 0.10, 0.86, 0.90), FG)
    R(d, (0.34, 0.10, 0.66, 0.38), FG, 0.05, 0.05)
    L(d, (0.43, 0.14), (0.43, 0.34), (0, 0, 0, 120), 0.04)
    L(d, (0.57, 0.14), (0.57, 0.34), (0, 0, 0, 120), 0.04)
    R(d, (0.28, 0.52, 0.72, 0.86), ACCENT, 0.05, 0.06)
    L(d, (0.36, 0.62), (0.64, 0.62), (255, 255, 255, 220), 0.03)
    L(d, (0.36, 0.72), (0.64, 0.72), (255, 255, 255, 220), 0.03)


def ic_print(d, s):
    # a printer: body + paper in + tray out; everything symmetric
    # about x=0.5 (the accent LED moved to the LEFT side balanced by
    # nothing — Breeze puts it off-center; here symmetric instead)
    R(d, (0.12, 0.36, 0.88, 0.72), FG)
    R(d, (0.28, 0.10, 0.72, 0.40), FG, 0.05, 0.03)
    L(d, (0.36, 0.18), (0.64, 0.18), GRAY, 0.03)
    L(d, (0.36, 0.28), (0.64, 0.28), GRAY, 0.03)
    R(d, (0.26, 0.70, 0.74, 0.92), FG, 0.05, 0.03)
    CD(d, (0.19, 0.54), 0.045, ACCENT)
    L(d, (0.36, 0.78), (0.64, 0.78), GRAY, 0.03)
    L(d, (0.36, 0.85), (0.64, 0.85), GRAY, 0.03)


def ic_add_entry(d, s):
    # an entry card + an add badge at the bottom-right; the plus is
    # EXACTLY centered in the badge (old one was off by half a stroke)
    R(d, (0.10, 0.14, 0.62, 0.86), FG)
    L(d, (0.18, 0.30), (0.54, 0.30), FG)
    L(d, (0.18, 0.44), (0.54, 0.44), FG)
    L(d, (0.18, 0.58), (0.42, 0.58), FG)
    CD(d, (0.76, 0.76), 0.15, ACCENT)
    L(d, (0.76, 0.67), (0.76, 0.85), (255, 255, 255, 255), 0.032)
    L(d, (0.67, 0.76), (0.85, 0.76), (255, 255, 255, 255), 0.032)


def ic_fields(d, s):
    # a form with fields
    R(d, (0.12, 0.08, 0.88, 0.92), FG)
    L(d, (0.24, 0.26), (0.76, 0.26), FG, 0.045)
    R(d, (0.24, 0.38, 0.76, 0.52), ACCENT, 0.035, 0.04)
    L(d, (0.24, 0.62), (0.76, 0.62), FG, 0.045)
    L(d, (0.24, 0.74), (0.60, 0.74), FG, 0.045)


def ic_reports(d, # bar chart
    s):
    # a bar chart on a page: three bars symmetric about x=0.5 with
    # equal gaps (0.22..0.38, 0.44..0.60, 0.66..0.82? — center bar
    # 0.44..0.60 is NOT centered; use 0.42..0.58 with bars at
    # 0.20..0.36 and 0.64..0.80)
    R(d, (0.12, 0.10, 0.88, 0.90), FG)
    R(d, (0.20, 0.56, 0.36, 0.78), ACCENT, None, 0.02)
    R(d, (0.42, 0.40, 0.58, 0.78), FG, None, 0.02)
    R(d, (0.64, 0.24, 0.80, 0.78), ACCENT, None, 0.02)


def ic_links(d, s):
    # two cards connected by a chain line
    R(d, (0.06, 0.10, 0.44, 0.50), FG)
    R(d, (0.56, 0.50, 0.94, 0.90), FG)
    P(d, [(0.36, 0.42), (0.64, 0.58)], ACCENT, 0.05)
    CD(d, (0.40, 0.44), 0.06, ACCENT)
    CD(d, (0.60, 0.56), 0.06, ACCENT)


def ic_filter(d, s):
    # a funnel: perfectly symmetric about x=0.5 (the stem centered)
    P(d, [(0.10, 0.18), (0.90, 0.18), (0.61, 0.55), (0.61, 0.86),
          (0.39, 0.86), (0.39, 0.55)], FG, 0.06)


def ic_group(d, s):
    # three sorted rows + a right-pointing triangle
    for y in (0.14, 0.40, 0.66):
        R(d, (0.08, y, 0.60, y + 0.20), FG, None, 0.06)
    d.polygon([(0.70 * S * SS, 0.28 * S * SS), (0.92 * S * SS, 0.50 * S * SS),
               (0.70 * S * SS, 0.72 * S * SS)], fill=ACCENT)


def ic_view_list(d, s):
    # rows: 4 rows evenly spaced (y 0.23..0.77, step 0.18), dots at a
    # single x, equal line extents — symmetric about x=0.5
    R(d, (0.12, 0.10, 0.88, 0.90), FG)
    for k, y in enumerate((0.23, 0.41, 0.59, 0.77)):
        CD(d, (0.24, y), 0.036, ACCENT if k == 0 else FG)
        L(d, (0.35, y), (0.76, y), FG, 0.035)


def ic_view_icons(d, s):
    # a 2x2 grid of tiles EXACTLY symmetric: columns 0.14 and
    # (0.86-0.32)=0.54 — wait, use 0.14..0.46 and 0.54..0.86: gap
    # centered at 0.5 (0.46..0.54), rows the same
    for (x, y) in [(0.14, 0.14), (0.54, 0.14), (0.14, 0.54), (0.54, 0.54)]:
        col = ACCENT if (x, y) == (0.14, 0.14) else FG
        R(d, (x, y, x + 0.32, y + 0.32), col, None, 0.05)


def ic_undo(d, s):
    # a circular arrow: a 300-degree arc with a clean triangular head
    # at the arc's END (top-left), pointing counter-clockwise. The arc
    # leaves a gap at the top-LEFT where the head sits.
    import math
    cx = cy = 0.5 * S * SS
    r = 0.31 * S * SS
    w = int(0.062 * S * SS)
    # arc from 170deg clockwise around to 30deg (sweep 260 through
    # the bottom): PIL draws start->end going clockwise
    d.arc([cx - r, cy - r, cx + r, cy + r], 170, 170 + 260, fill=ACCENT, width=w)
    # the head at the arc END (170+260=430=70deg, upper-right),
    # pointing along the travel (clockwise tangent at 70deg = 160deg)
    a = math.radians(170 + 260)
    px, py = cx + r * math.cos(a), cy + r * math.sin(a)
    t = math.radians(170 + 260 + 90)
    hl = 0.15 * S * SS
    hw = 0.09 * S * SS
    tx, ty = math.cos(t), math.sin(t)
    d.polygon([(px + tx * hl, py + ty * hl),
               (px - ty * hw, py + tx * hw),
               (px + ty * hw, py - tx * hw)], fill=ACCENT)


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
    # a checkmark in a box: the tick's vertex at x=0.44, arms to
    # (0.28, 0.56) and (0.70, 0.30) — the two arm lengths balance the
    # visual center at (0.49, 0.43)
    R(d, (0.12, 0.12, 0.88, 0.88), FG)
    P(d, [(0.28, 0.56), (0.44, 0.70), (0.70, 0.32)], ACCENT, 0.07)


def ic_close(d, s):
    # an X in a box
    R(d, (0.12, 0.12, 0.88, 0.88), FG)
    P(d, [(0.32, 0.32), (0.68, 0.68)], FG, 0.06)
    P(d, [(0.32, 0.68), (0.68, 0.32)], FG, 0.06)


def ic_help(d, s):
    # a question mark perfectly symmetric about x=0.5 and centered in
    # y (content 0.14..0.90): hook arc + stem + dot
    w = int(0.095 * S * SS)
    # the hook: a semicircle 0.30..0.70 wide, from the left arm down
    # around the top to the right arm
    d.arc([0.30 * S * SS, 0.16 * S * SS, 0.70 * S * SS, 0.56 * S * SS],
          180, 360, fill=FG, width=w)
    # the left arm: from the arc's left end straight down to the stem
    L(d, (0.30, 0.36), (0.30, 0.42), FG, 0.095)
    # the right arm: from the arc's right end down to mid, angled to
    # the stem top
    L(d, (0.70, 0.36), (0.70, 0.46), FG, 0.095)
    L(d, (0.70, 0.46), (0.50, 0.64), FG, 0.095)
    # the stem: exactly x=0.5
    L(d, (0.50, 0.52), (0.50, 0.72), FG, 0.095)
    # the dot: exactly x=0.5
    CD(d, (0.50, 0.87), 0.062, FG)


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
    # a magnifier: the lens at (0.42, 0.40), the handle along the
    # EXACT 45deg ray from the lens center — same dx, dy for both ends
    import math
    cx, cy, r = 0.42, 0.40, 0.26
    C(d, (cx, cy), r, FG, 0.072)
    k = math.sqrt(0.5)  # unit diagonal step
    x0 = cx + k * (r + 0.036)
    y0 = cy + k * (r + 0.036)
    x1 = cx + k * (r + 0.036 + 0.40)
    y1 = cy + k * (r + 0.036 + 0.40)
    d.line([(x0 * S * SS, y0 * S * SS), (x1 * S * SS, y1 * S * SS)],
           fill=FG, width=int(0.125 * S * SS))


def ic_up(d, s):
    # an up arrow: the shaft EXACTLY centered (x 0.38..0.62), the
    # head symmetric about x=0.5; content spans y 0.12..0.88
    P(d, [(0.5, 0.12), (0.88, 0.50), (0.62, 0.50), (0.62, 0.88),
          (0.38, 0.88), (0.38, 0.50), (0.12, 0.50)], FG, 0.05)


def ic_down(d, s):
    # a down arrow: the EXACT vertical mirror of ic_up
    P(d, [(0.5, 0.88), (0.88, 0.50), (0.62, 0.50), (0.62, 0.12),
          (0.38, 0.12), (0.38, 0.50), (0.12, 0.50)], FG, 0.05)


def ic_updown(d, s):
    # an up arrow and a down arrow side by side — each drawn as ONE
    # 7-point outline polygon (the same family as ic_up/ic_down), the
    # two arrows mirrored about x=0.5 with equal y extents
    # up arrow centered x=0.25:
    d.polygon([(0.25 * S * SS, 0.10 * S * SS), (0.40 * S * SS, 0.26 * S * SS),
               (0.325 * S * SS, 0.26 * S * SS), (0.325 * S * SS, 0.90 * S * SS),
               (0.175 * S * SS, 0.90 * S * SS), (0.175 * S * SS, 0.26 * S * SS),
               (0.10 * S * SS, 0.26 * S * SS)], outline=FG, width=int(0.05 * S * SS))
    # down arrow centered x=0.75 (the exact mirror):
    d.polygon([(0.75 * S * SS, 0.90 * S * SS), (0.90 * S * SS, 0.74 * S * SS),
               (0.825 * S * SS, 0.74 * S * SS), (0.825 * S * SS, 0.10 * S * SS),
               (0.675 * S * SS, 0.10 * S * SS), (0.675 * S * SS, 0.74 * S * SS),
               (0.60 * S * SS, 0.74 * S * SS)], outline=FG, width=int(0.05 * S * SS))


def ic_defaults(d, s):
    # a reset: an almost-full circle (arc 40..340deg) with a symmetric
    # arrowhead at the TOP (x=0.5) pointing RIGHT — the whole icon
    # balanced: circle centered (0.5, 0.5), gap at the top, head there
    import math
    cx = cy = 0.5 * S * SS
    r = 0.32 * S * SS
    w = int(0.072 * S * SS)
    # the arc from 40deg (upper right) clockwise around to -40deg
    # (upper left) — the long way (320 deg), gap at the top
    d.arc([cx - r, cy - r, cx + r, cy + r], 40, 320 + 40, fill=FG, width=w)
    # the arrowhead AT the arc's start (40deg), tangent pointing
    # clockwise (right-down at that point): triangle centered on the
    # arc point, long axis along the tangent
    a = math.radians(40)
    px, py = cx + r * math.cos(a), cy + r * math.sin(a)
    t = math.radians(40 + 90)  # tangent direction (clockwise)
    hl = 0.12 * S * SS  # head length
    hw = 0.075 * S * SS  # head half-width
    tx, ty = math.cos(t), math.sin(t)
    # triangle: tip at p + t*hl, base at p perpendicular ±hw
    d.polygon([(px + tx * hl, py + ty * hl),
               (px - ty * hw, py + tx * hw),
               (px + ty * hw, py - tx * hw)], fill=FG)


def ic_graph_grid(d, s):
    # four visibly aligned panels (the free-mode reset)
    for (x, y) in [(0.06, 0.06), (0.54, 0.06), (0.06, 0.54), (0.54, 0.54)]:
        col = ACCENT if (x, y) == (0.06, 0.06) else FG
        R(d, (x, y, x + 0.40, y + 0.40), col, 0.045, 0.07)
        L(d, (x + 0.10, y + 0.20), (x + 0.30, y + 0.20), col, 0.035)
        L(d, (x + 0.10, y + 0.28), (x + 0.24, y + 0.28), col, 0.03)


def ic_sparkle(d, s):
    # a four-ray sparkle, EXACTLY symmetric about both axes: each arm
    # from the center (0.5, 0.5) to the tip; the tips at the four
    # cardinal points, the inner pinch points mirrored
    P(d, [(0.5, 0.06), (0.585, 0.415), (0.94, 0.5), (0.585, 0.585),
          (0.5, 0.94), (0.415, 0.585), (0.06, 0.5), (0.415, 0.415)],
      ACCENT, 0.05)


def ic_person(d, s):
    # a bust: the head EXACTLY at x=0.5, the shoulders a symmetric
    # half-ellipse; content vertically centered (0.16..0.96 -> shift
    # to 0.12..0.92)
    CD(d, (0.5, 0.30), 0.155, FG)
    d.pieslice([0.20 * S * SS, 0.50 * S * SS, 0.80 * S * SS, 0.92 * S * SS],
               180, 360, fill=FG)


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
    # a big up-pointing arrow: shaft EXACTLY centered (0.36..0.64),
    # head symmetric — the same geometry family as ic_up
    P(d, [(0.5, 0.08), (0.92, 0.50), (0.64, 0.50), (0.64, 0.90),
          (0.36, 0.90), (0.36, 0.50), (0.08, 0.50)], FG, 0.05)


def ic_tw_star(d, s):
    ic_star_on(d, s)


def ic_tw_books(d, s):
    # two books mirrored about x=0.5: spines at 0.28 and 0.72 — the
    # same distance from the edges (0.10/0.90)
    R(d, (0.10, 0.20, 0.46, 0.86), FG)
    R(d, (0.54, 0.20, 0.90, 0.86), FG)
    L(d, (0.28, 0.20), (0.28, 0.86), GRAY, 0.03)
    L(d, (0.72, 0.20), (0.72, 0.86), GRAY, 0.03)


def ic_tw_person(d, s):
    ic_person(d, s)


def ic_tw_sparkles(d, s):
    ic_sparkle(d, s)


def ic_cite(d, s):
    # two quotation marks symmetric about x=0.5: arcs centered 0.28
    # and 0.72 (each 0.16 from the middle), dots below each arc
    for x in (0.28, 0.72):
        d.arc([(x - 0.14) * S * SS, 0.22 * S * SS, (x + 0.14) * S * SS, 0.60 * S * SS],
              160, 350, fill=FG, width=int(0.062 * S * SS))
        CD(d, (x, 0.74), 0.052, FG)


class FLIP:
    """Marker: render the wrapped icon, then mirror it left-right."""
    def __init__(self, fn):
        self.fn = fn


def master_flip(draw_fn):
    """Render draw_fn's icon, then mirror it left-right — an EXACT
    pixel-level mirror (ic_redo is the mirror of ic_undo)."""
    big = Image.new("RGBA", (S * SS, S * SS), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)
    draw_fn(d, S * SS)
    big = big.transpose(Image.FLIP_LEFT_RIGHT)
    # the same auto-centering as master():
    bbox = big.getbbox()
    if bbox:
        cx = (bbox[0] + bbox[2]) / 2.0
        cy = (bbox[1] + bbox[3]) / 2.0
        target = (S * SS - 1) / 2.0
        dx = int(round(target - cx))
        dy = int(round(target - cy))
        if dx or dy:
            shifted = Image.new("RGBA", (S * SS, S * SS), (0, 0, 0, 0))
            shifted.paste(big, (dx, dy), big)
            big = shifted
    return big.resize((S, S), Image.LANCZOS)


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
    "tb-redo.png": FLIP(ic_undo),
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
    if isinstance(fn, FLIP):
        img = master_flip(fn.fn)
    else:
        img = master(fn)
    save(img, name)

print("vector_icons.py OK")
