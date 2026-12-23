import math

NAMES = [
    "terminal", "folder", "settings", "power", "apps", "search", "close", "minimize", "maximize", "plus", "wifi", "volume", "battery", "clock",
    "home", "image", "music", "code", "info", "check", "chevron-left", "chevron-right", "chevron-up", "chevron-down", "bell", "lock", "globe",
    "text", "monitor", "window", "trash", "game", "play", "pause", "previous", "next", "bluetooth", "usb",
    "file", "volume-mute", "volume-low", "ethernet",
]

W = 2.0


def fmt(v):
    return f"{v:.2f}".rstrip("0").rstrip(".")


class Path:
    def __init__(self):
        self.cmds = []

    def move(self, x, y):
        self.cmds.append(f"M{fmt(x)} {fmt(y)}")
        return self

    def line_to(self, x, y):
        self.cmds.append(f"L{fmt(x)} {fmt(y)}")
        return self

    def cubic(self, x1, y1, x2, y2, x, y):
        self.cmds.append(f"C{fmt(x1)} {fmt(y1)} {fmt(x2)} {fmt(y2)} {fmt(x)} {fmt(y)}")
        return self

    def close(self):
        self.cmds.append("Z")
        return self

    def append(self, other):
        self.cmds.extend(other.cmds)
        return self

    def svg(self):
        return " ".join(self.cmds)


def polygon(points):
    p = Path()
    for i, (x, y) in enumerate(points):
        p.move(x, y) if i == 0 else p.line_to(x, y)
    return p.close()


def circle(cx, cy, r, reverse=False):
    k = 0.5522848 * r
    p = Path().move(cx + r, cy)
    if reverse:
        p.cubic(cx + r, cy - k, cx + k, cy - r, cx, cy - r)
        p.cubic(cx - k, cy - r, cx - r, cy - k, cx - r, cy)
        p.cubic(cx - r, cy + k, cx - k, cy + r, cx, cy + r)
        p.cubic(cx + k, cy + r, cx + r, cy + k, cx + r, cy)
    else:
        p.cubic(cx + r, cy + k, cx + k, cy + r, cx, cy + r)
        p.cubic(cx - k, cy + r, cx - r, cy + k, cx - r, cy)
        p.cubic(cx - r, cy - k, cx - k, cy - r, cx, cy - r)
        p.cubic(cx + k, cy - r, cx + r, cy - k, cx + r, cy)
    return p.close()


def ring(cx, cy, r, width):
    return circle(cx, cy, r + width / 2).append(circle(cx, cy, r - width / 2, True))


def point(cx, cy, r, deg):
    a = math.radians(deg)
    return cx + r * math.cos(a), cy - r * math.sin(a)


def arc(cx, cy, r, width, start, end):
    steps = 24
    outer, inner = r + width / 2, r - width / 2
    pts = [point(cx, cy, outer, start + (end - start) * i / steps) for i in range(steps + 1)]
    pts += [point(cx, cy, inner, start + (end - start) * i / steps) for i in reversed(range(steps + 1))]
    return polygon(pts)


def ellipse(cx, cy, rx, ry, reverse):
    steps = 32
    pts = []
    for i in range(steps):
        k = steps - i if reverse else i
        a = k / steps * math.tau
        pts.append((cx + rx * math.cos(a), cy + ry * math.sin(a)))
    return polygon(pts)


def ellipse_ring(cx, cy, rx, ry, w):
    return ellipse(cx, cy, rx + w / 2, ry + w / 2, False).append(ellipse(cx, cy, rx - w / 2, ry - w / 2, True))


def rect(x, y, w, h):
    return polygon([(x, y), (x + w, y), (x + w, y + h), (x, y + h)])


def rect_rev(x, y, w, h):
    return polygon([(x, y), (x, y + h), (x + w, y + h), (x + w, y)])


def frame(x, y, w, h, t):
    return rect(x, y, w, h).append(rect_rev(x + t, y + t, w - 2 * t, h - 2 * t))


def line(x0, y0, x1, y1, w):
    dx, dy = x1 - x0, y1 - y0
    length = max(math.hypot(dx, dy), 0.001)
    nx, ny = -dy / length * w / 2, dx / length * w / 2
    return polygon([(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)])


def polyline(points, w):
    p = Path()
    for a, b in zip(points, points[1:]):
        p.append(line(a[0], a[1], b[0], b[1], w))
    return p


def gear():
    p = circle(12, 12, 7)
    for i in range(8):
        deg = i * 45
        a, b = point(12, 12, 6, deg - 11), point(12, 12, 6, deg + 11)
        c, d = point(12, 12, 10.5, deg + 8), point(12, 12, 10.5, deg - 8)
        p.append(polygon([a, d, c, b]))
    return p.append(circle(12, 12, 3, True))


APP_DOTS = ["#8b5cf6", "#6366f1", "#3b82f6", "#d946ef", "#a78bfa", "#06b6d4", "#f43f5e", "#f59e0b", "#10b981"]


def app_dot(i):
    return circle(5 + (i % 3) * 7, 5 + (i // 3) * 7, 2.9)


def build(name):
    if name == "terminal":
        return frame(2, 4, 20, 16, W).append(polyline([(6.5, 9), (9.5, 12), (6.5, 15)], W)).append(line(11.5, 15.5, 17, 15.5, W))
    if name == "folder":
        return polygon([(2, 5), (9, 5), (11, 7.5), (22, 7.5), (22, 19.5), (2, 19.5)])
    if name == "settings":
        return gear()
    if name == "power":
        return arc(12, 13, 7.5, W, 125, 415).append(line(12, 2.5, 12, 11, W))
    if name == "apps":
        p = Path()
        for i in range(len(APP_DOTS)):
            p.append(app_dot(i))
        return p
    if name == "search":
        return ring(10, 10, 6.5, W).append(line(15, 15, 20.5, 20.5, 2.5))
    if name == "close":
        return line(6, 6, 18, 18, W).append(line(18, 6, 6, 18, W))
    if name == "minimize":
        return line(6, 12, 18, 12, W)
    if name == "maximize":
        return frame(5, 5, 14, 14, W)
    if name == "plus":
        return line(12, 5, 12, 19, W).append(line(5, 12, 19, 12, W))
    if name == "wifi":
        return arc(12, 19, 15, W, 50, 130).append(arc(12, 19, 10, W, 50, 130)).append(arc(12, 19, 5, W, 50, 130)).append(circle(12, 19, 1.6))
    if name == "volume":
        return polygon([(3, 9), (7, 9), (12, 4.5), (12, 19.5), (7, 15), (3, 15)]).append(arc(12, 12, 4.5, W, -50, 50)).append(arc(12, 12, 8.5, W, -50, 50))
    if name == "battery":
        return frame(2, 7, 18, 10, W).append(rect(20, 10, 2, 4)).append(rect(5, 10, 9, 4))
    if name == "clock":
        return ring(12, 12, 9, W).append(polyline([(12, 6.5), (12, 12), (16, 14)], W))
    if name == "home":
        return polygon([(12, 3), (22, 12), (19, 12), (19, 21), (14.5, 21), (14.5, 15), (9.5, 15), (9.5, 21), (5, 21), (5, 12), (2, 12)])
    if name == "image":
        return frame(2, 4, 20, 16, W).append(polygon([(4, 18), (9.5, 11), (13, 15), (15.5, 12.5), (20, 18)])).append(circle(16, 8.5, 1.8))
    if name == "music":
        return (circle(7, 18, 3).append(circle(17, 16, 3)).append(rect(8.5, 5, 2, 13)).append(rect(18.5, 3, 2, 13))
                .append(polygon([(8.5, 5), (20.5, 3), (20.5, 6.5), (8.5, 8.5)])))
    if name == "code":
        return polyline([(8, 6), (2.5, 12), (8, 18)], W).append(polyline([(16, 6), (21.5, 12), (16, 18)], W)).append(line(13.5, 4, 10.5, 20, W))
    if name == "info":
        return ring(12, 12, 9, W).append(circle(12, 7.8, 1.4)).append(line(12, 10.5, 12, 17, W))
    if name == "check":
        return polyline([(4.5, 12.5), (9.5, 17.5), (19.5, 6.5)], 2.5)
    if name == "chevron-left":
        return polyline([(15, 5), (8, 12), (15, 19)], W)
    if name == "chevron-right":
        return polyline([(9, 5), (16, 12), (9, 19)], W)
    if name == "chevron-up":
        return polyline([(5, 15), (12, 8), (19, 15)], W)
    if name == "chevron-down":
        return polyline([(5, 9), (12, 16), (19, 9)], W)
    if name == "bell":
        p = (Path().move(12, 3).cubic(16.5, 3, 18, 6.5, 18, 10).line_to(18, 15).line_to(20.5, 18).line_to(3.5, 18).line_to(6, 15)
             .line_to(6, 10).cubic(6, 6.5, 7.5, 3, 12, 3).close())
        return p.append(circle(12, 20.5, 2))
    if name == "lock":
        return rect(4, 10, 16, 11).append(arc(12, 10, 5, W, 0, 180))
    if name == "globe":
        return ring(12, 12, 9, W).append(ellipse_ring(12, 12, 4, 9, 1.6)).append(line(3.5, 12, 20.5, 12, 1.6))
    if name == "text":
        return frame(4, 2, 16, 20, W).append(line(8, 8, 16, 8, 1.6)).append(line(8, 12, 16, 12, 1.6)).append(line(8, 16, 13, 16, 1.6))
    if name == "monitor":
        return frame(2, 3, 20, 14, W).append(rect(11, 17, 2, 3)).append(rect(7, 19.5, 10, 2))
    if name == "window":
        return frame(2, 4, 20, 16, W).append(rect(2, 4, 20, 5))
    if name == "trash":
        return (rect(3.5, 5, 17, 2).append(rect(9, 2.5, 6, 2.5)).append(polygon([(5.5, 8.5), (18.5, 8.5), (17, 21.5), (7, 21.5)]))
                .append(rect_rev(9, 11, 1.6, 8)).append(rect_rev(13.4, 11, 1.6, 8)))
    if name == "game":
        p = (Path().move(7, 6).line_to(17, 6).cubic(21, 6, 23, 17, 20.5, 18.5).cubic(18.5, 19.5, 16.5, 15.5, 15, 15.5).line_to(9, 15.5)
             .cubic(7.5, 15.5, 5.5, 19.5, 3.5, 18.5).cubic(1, 17, 3, 6, 7, 6).close())
        return p.append(rect_rev(6, 9.6, 5, 1.8)).append(rect_rev(7.6, 8, 1.8, 5)).append(circle(16.5, 9.5, 1.3, True)).append(circle(16.5, 12.5, 1.3, True))
    if name == "play":
        return polygon([(7, 4), (20, 12), (7, 20)])
    if name == "pause":
        return rect(6, 4, 4, 16).append(rect(14, 4, 4, 16))
    if name == "previous":
        return rect(5, 5, 2.5, 14).append(polygon([(19, 5), (19, 19), (8.5, 12)]))
    if name == "next":
        return rect(16.5, 5, 2.5, 14).append(polygon([(5, 5), (15.5, 12), (5, 19)]))
    if name == "bluetooth":
        return polyline([(7, 7.5), (17, 16.5), (12, 21), (12, 3), (17, 7.5), (7, 16.5)], W)
    if name == "usb":
        return (line(12, 5, 12, 18, W).append(polygon([(9, 6.5), (12, 2), (15, 6.5)])).append(circle(12, 19.5, 2.5))
                .append(polyline([(12, 15), (7, 12), (7, 9.5)], W)).append(rect(5.5, 6.5, 3, 3))
                .append(polyline([(12, 13), (17, 10), (17, 8.5)], W)).append(circle(17, 7, 1.8)))
    if name == "file":
        return polygon([(5, 2), (14, 2), (19, 7), (19, 22), (5, 22)]).append(polygon([(7, 4), (7, 20), (17, 20), (17, 9), (12, 9), (12, 4)]))
    if name in ("volume-mute", "volume-low"):
        p = polygon([(3, 9), (7, 9), (12, 4.5), (12, 19.5), (7, 15), (3, 15)])
        if name == "volume-low":
            return p.append(arc(12, 12, 4.5, W, -50, 50))
        return p.append(line(15, 9, 21, 15, W)).append(line(21, 9, 15, 15, W))
    if name == "ethernet":
        return (rect(9, 2, 6, 5).append(rect(11, 7, 2, 4)).append(rect(4, 11, 16, 2)).append(rect(4, 13, 2, 4)).append(rect(18, 13, 2, 4))
                .append(rect(2, 17, 6, 5)).append(rect(16, 17, 6, 5)))
    raise KeyError(name)


SVG = {name: build(name).svg() for name in NAMES}


def svg(name, color="currentColor"):
    if name == "apps":
        dots = "".join(f'<path fill="{c}" d="{app_dot(i).svg()}"/>' for i, c in enumerate(APP_DOTS))
        return f'<svg viewBox="0 0 24 24" width="100%" height="100%" preserveAspectRatio="xMidYMid meet">{dots}</svg>'
    return f'<svg viewBox="0 0 24 24" width="100%" height="100%" preserveAspectRatio="xMidYMid meet"><path fill="{color}" fill-rule="nonzero" d="{SVG[name]}"/></svg>'
