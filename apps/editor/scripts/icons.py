"""Write the editor's icons for the web (`assets/icons/*.svg`) as one-colour filled paths.

Exact tints an icon on the web only when its SVG is a template: filled paths in one colour, no
stroke. These are drawn as strokes (1.5 on a 16 grid, as in the mockup) and written out as
outlines. Every shape winds clockwise in screen coordinates and every hole counter-clockwise, so
one nonzero path holds them all: overlaps join and rings keep their holes. Apple draws the SF
Symbols `app.forma` names instead.

Run from apps/editor: `python3 scripts/icons.py`.
"""
import math
import os
import sys

W = 1.5  # stroke width on the 16 grid
R = W / 2
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "..", "assets", "icons")


def f(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def circle(cx, cy, r, cw=True):
    s = 1 if cw else 0
    return (f"M{f(cx + r)} {f(cy)}A{f(r)} {f(r)} 0 1 {s} {f(cx - r)} {f(cy)}"
            f"A{f(r)} {f(r)} 0 1 {s} {f(cx + r)} {f(cy)}Z")


def ellipse(cx, cy, rx, ry, cw=True):
    s = 1 if cw else 0
    return (f"M{f(cx + rx)} {f(cy)}A{f(rx)} {f(ry)} 0 1 {s} {f(cx - rx)} {f(cy)}"
            f"A{f(rx)} {f(ry)} 0 1 {s} {f(cx + rx)} {f(cy)}Z")


def area(pts):
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(pts, pts[1:] + pts[:1])) / 2


def poly(pts, cw=True):
    # Screen coordinates: positive shoelace area is clockwise.
    if (area(pts) > 0) != cw:
        pts = pts[::-1]
    return "M" + "L".join(f"{f(x)} {f(y)}" for x, y in pts) + "Z"


def segment(p, q, w=W):
    (x1, y1), (x2, y2) = p, q
    dx, dy = x2 - x1, y2 - y1
    n = math.hypot(dx, dy) or 1
    nx, ny = -dy / n * w / 2, dx / n * w / 2
    return poly([(x1 + nx, y1 + ny), (x2 + nx, y2 + ny), (x2 - nx, y2 - ny), (x1 - nx, y1 - ny)])


def line(*pts, closed=False, w=W):
    """A stroked polyline with round caps and joins."""
    pts = list(pts)
    if closed:
        pts = pts + [pts[0]]
    out = [segment(a, b, w) for a, b in zip(pts, pts[1:])]
    out += [circle(x, y, w / 2) for x, y in pts]
    return "".join(out)


def rrect(x, y, w, h, r, cw=True):
    r = min(r, w / 2, h / 2)
    s = 1 if cw else 0
    if cw:
        return (f"M{f(x + r)} {f(y)}H{f(x + w - r)}A{f(r)} {f(r)} 0 0 {s} {f(x + w)} {f(y + r)}"
                f"V{f(y + h - r)}A{f(r)} {f(r)} 0 0 {s} {f(x + w - r)} {f(y + h)}"
                f"H{f(x + r)}A{f(r)} {f(r)} 0 0 {s} {f(x)} {f(y + h - r)}"
                f"V{f(y + r)}A{f(r)} {f(r)} 0 0 {s} {f(x + r)} {f(y)}Z")
    return (f"M{f(x + r)} {f(y)}A{f(r)} {f(r)} 0 0 {s} {f(x)} {f(y + r)}"
            f"V{f(y + h - r)}A{f(r)} {f(r)} 0 0 {s} {f(x + r)} {f(y + h)}"
            f"H{f(x + w - r)}A{f(r)} {f(r)} 0 0 {s} {f(x + w)} {f(y + h - r)}"
            f"V{f(y + r)}A{f(r)} {f(r)} 0 0 {s} {f(x + w - r)} {f(y)}Z")


def box(x, y, w, h, r):
    """A stroked rounded rectangle: the band between two rounded rectangles."""
    return rrect(x - R, y - R, w + W, h + W, r + R) + rrect(x + R, y + R, w - W, h - W, max(r - R, 0), cw=False)


def ring(cx, cy, r):
    return circle(cx, cy, r + R) + circle(cx, cy, r - R, cw=False)


def ellipse_ring(cx, cy, rx, ry):
    return ellipse(cx, cy, rx + R, ry + R) + ellipse(cx, cy, rx - R, ry - R, cw=False)


def cubic(p0, p1, p2, p3, n=12):
    pts = []
    for i in range(n + 1):
        t = i / n
        a, b, c, d = (1 - t) ** 3, 3 * (1 - t) ** 2 * t, 3 * (1 - t) * t * t, t ** 3
        pts.append((a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0], a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1]))
    return pts


def arc_pts(cx, cy, rx, ry, a0, a1, n=12):
    return [(cx + rx * math.cos(a0 + (a1 - a0) * i / n), cy + ry * math.sin(a0 + (a1 - a0) * i / n)) for i in range(n + 1)]


ICONS = {
    "person": ring(8, 5.5, 2.5) + line(*(cubic((3, 13.5), (3.7, 10.9), (5.7, 9.5), (8, 9.5)) + cubic((8, 9.5), (10.3, 9.5), (12.3, 10.9), (13, 13.5))[1:])),
    "system": line((2.5, 6), (2.5, 2.5), (6, 2.5)) + line((10, 2.5), (13.5, 2.5), (13.5, 6)) + line((2.5, 10), (2.5, 13.5), (6, 13.5)) + line((13.5, 10), (13.5, 13.5), (10, 13.5)) + box(6, 6, 4, 4, 1),
    "container": box(2.5, 3, 11, 10, 2) + line((2.5, 6.5), (13.5, 6.5)),
    "component": box(2.5, 2.5, 4.5, 4.5, 1) + box(9, 2.5, 4.5, 4.5, 1) + box(2.5, 9, 4.5, 4.5, 1) + box(9, 9, 4.5, 4.5, 1),
    "code": line((5.5, 4.5), (2, 8), (5.5, 11.5)) + line((10.5, 4.5), (14, 8), (10.5, 11.5)) + line((9, 3), (7, 13)),
    "database": ellipse_ring(8, 4, 5, 2) + line((3, 4), (3, 12)) + line((13, 4), (13, 12)) + line(*arc_pts(8, 12, 5, 2, 0, math.pi)) + line(*arc_pts(8, 8, 5, 2, 0, math.pi)),
    "flow": ring(4, 12, 1.5) + ring(11, 4, 1.5) + line((5.5, 12), (9, 12), *arc_pts(9, 10, 2, 2, math.pi / 2, 0, 6)[1:], (11, 5.5)),
    "sidebar": box(2, 3, 12, 10, 2) + line((6, 3), (6, 13)),
    "chevron-down": line((3.5, 6), (8, 10.5), (12.5, 6)),
    "chevron-right": line((6, 3.5), (10.5, 8), (6, 12.5)),
    "chevron-up": line((3.5, 10), (8, 5.5), (12.5, 10)),
    "ok": ring(8, 8, 6) + line((5.5, 8.2), (7.2, 9.9), (10.5, 6.3)),
    "error": ring(8, 8, 6) + line((6, 6), (10, 10)) + line((10, 6), (6, 10)),
    "incoming": line((13, 8), (3.5, 8)) + line((7, 4.5), (3.5, 8), (7, 11.5)),
    "outgoing": line((3, 8), (12.5, 8)) + line((9, 4.5), (12.5, 8), (9, 11.5)),
    "wrap": line((2, 3), (14, 3)) + line((2, 7.5), (11.5, 7.5), *arc_pts(11.5, 10, 2.5, 2.5, -math.pi / 2, math.pi / 2)[1:], (8, 12.5)) + line((10, 10.5), (8, 12.5), (10, 14.5)) + line((2, 12.5), (4.5, 12.5)),
    "undo": line((5.5, 3.5), (2.5, 6.5), (5.5, 9.5)) + line((2.5, 6.5), (9.5, 6.5), *arc_pts(9.5, 10, 3.5, 3.5, -math.pi / 2, math.pi / 2)[1:], (7, 13.5)),
    "redo": line((10.5, 3.5), (13.5, 6.5), (10.5, 9.5)) + line((13.5, 6.5), (6.5, 6.5), *arc_pts(6.5, 10, 3.5, 3.5, -math.pi / 2, -3 * math.pi / 2)[1:], (9, 13.5)),
    "fit": line((9.5, 2.5), (13.5, 2.5), (13.5, 6.5)) + line((6.5, 13.5), (2.5, 13.5), (2.5, 9.5)) + line((13.5, 2.5), (9, 7)) + line((2.5, 13.5), (7, 9)),
    # The style icons of SPEC §5.7 (`database` is above), and the endpoint kind.
    "endpoint": ring(3.5, 8, 1.5) + line((5, 8), (11, 8)) + line((9, 5.5), (12, 8), (9, 10.5)) + line((13.5, 4), (13.5, 12)),
    "user": ring(8, 5.5, 2.5) + line(*(cubic((3, 13.5), (3.7, 10.9), (5.7, 9.5), (8, 9.5)) + cubic((8, 9.5), (10.3, 9.5), (12.3, 10.9), (13, 13.5))[1:])),
    "users": ring(6, 5.5, 2.25) + line(*(cubic((1.75, 13.5), (2.3, 11), (4, 9.5), (6, 9.5)) + cubic((6, 9.5), (8, 9.5), (9.7, 11), (10.25, 13.5))[1:])) + line(*arc_pts(11, 5.5, 2, 2, -math.pi / 2, math.pi / 2, 8)) + line((12, 9.6), *arc_pts(11.5, 13.5, 2.75, 3.9, -math.pi / 2, 0, 6)[1:]),
    "browser": box(2, 3, 12, 10, 1.5) + line((2, 6), (14, 6)) + circle(4, 4.5, 0.6) + circle(5.8, 4.5, 0.6),
    "mobile": box(4.5, 1.75, 7, 12.5, 1.5) + line((7, 12), (9, 12)),
    "desktop": box(2, 2.5, 12, 8.5, 1.5) + line((8, 11), (8, 13.5)) + line((5.5, 13.5), (10.5, 13.5)),
    "server": box(2.5, 2.5, 11, 4.5, 1) + box(2.5, 9, 11, 4.5, 1) + circle(5, 4.75, 0.7) + circle(5, 11.25, 0.7),
    "api": line((5, 3), (4, 3), (4, 7), (2.5, 8), (4, 9), (4, 13), (5, 13)) + line((11, 3), (12, 3), (12, 7), (13.5, 8), (12, 9), (12, 13), (11, 13)) + circle(8, 8, 0.9),
    "queue": box(2, 4.5, 3, 7, 0.75) + box(6.5, 4.5, 3, 7, 0.75) + box(11, 4.5, 3, 7, 0.75),
    "storage": box(2, 4, 12, 8, 1.5) + line((2, 9), (14, 9)) + circle(11.5, 10.5, 0.6),
    "cache": line((9, 1.75), (3.5, 9), (8, 9), (7, 14.25), (12.5, 7), (8, 7), closed=True),
    "cloud": line(*(arc_pts(4.75, 10.25, 2.75, 2.75, math.pi / 2, 3 * math.pi / 2 - 0.35, 8) + arc_pts(8.5, 7, 3.75, 3.75, math.pi + 0.5, 2 * math.pi - 0.2, 10) + arc_pts(11.5, 10.25, 2.75, 2.75, -math.pi / 2 - 0.4, math.pi / 2, 8)), closed=True),
    "lock": box(3, 7, 10, 7, 1.5) + line(*arc_pts(8, 5.5, 3, 3, math.pi, 2 * math.pi, 10)) + line((5, 5.5), (5, 7)) + line((11, 5.5), (11, 7)) + line((8, 9.75), (8, 11.25)),
    "key": ring(5, 8, 2.75) + line((7.75, 8), (14, 8)) + line((12, 8), (12, 10.5)) + line((14, 8), (14, 10)),
    "mail": box(2, 3.5, 12, 9, 1.5) + line((2.5, 4.5), (8, 9), (13.5, 4.5)),
    "payment": box(1.75, 3.5, 12.5, 9, 1.5) + line((1.75, 6.75), (14.25, 6.75)) + line((4.5, 10), (7, 10)),
    "cart": line((1.5, 2.5), (3.5, 2.5), (5, 10.5), (12.5, 10.5), (14, 5), (4.2, 5)) + circle(6, 13.25, 1) + circle(11.5, 13.25, 1),
    "search": ring(7, 7, 4.25) + line((10.25, 10.25), (14, 14)),
    "chart": line((2, 14), (14, 14)) + line((4, 14), (4, 9)) + line((8, 14), (8, 3)) + line((12, 14), (12, 7)),
    "file": line((4, 1.75), (9.5, 1.75), (12.5, 4.75), (12.5, 14.25), (4, 14.25), closed=True) + line((9.5, 1.75), (9.5, 4.75), (12.5, 4.75)),
    "folder": line((1.75, 3.5), (6, 3.5), (7.5, 5), (14.25, 5), (14.25, 13), (1.75, 13), closed=True),
    "gear": ring(8, 8, 2) + ring(8, 8, 4.75) + "".join(segment((8 + 4.75 * math.cos(a), 8 + 4.75 * math.sin(a)), (8 + 6.5 * math.cos(a), 8 + 6.5 * math.sin(a)), 2) for a in [i * math.pi / 4 for i in range(8)]),
    "bell": line(*(arc_pts(8, 7, 4, 4, math.pi, 2 * math.pi, 10)), (12, 10.5), (13.5, 12), (2.5, 12), (4, 10.5), (4, 7)) + line((6.75, 14), (9.25, 14)) + line((8, 2), (8, 3)),
    "globe": ring(8, 8, 6) + line((2, 8), (14, 8)) + ellipse_ring(8, 8, 2.5, 6),
}

for name, d in ICONS.items():
    with open(os.path.join(OUT, f"{name}.svg"), "w") as fh:
        fh.write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="{d}"/></svg>\n')
print(len(ICONS), "icons")
