import re
from dataclasses import dataclass, field, fields, replace

from .css import CssError, parse_color, split_top, substitute

IGNORED = {
    "font-family", "box-sizing", "min-width", "min-height", "max-width", "max-height", "flex-shrink", "white-space",
    "text-overflow", "cursor", "line-height", "position", "inset", "user-select", "pointer-events", "outline",
    "-webkit-backdrop-filter", "letter-spacing", "z-index", "content", "src", "font-display", "font-style",
}

TRANSITION_DEFAULT = 0


@dataclass(frozen=True)
class Shadow:
    dx: int
    dy: int
    blur: int
    color: tuple


@dataclass(frozen=True)
class Computed:
    fill: tuple = ("none",)
    radius: tuple = (0, 0, 0, 0)
    border: int = 0
    border_color: tuple = (0, 0, 0, 0)
    shadow: Shadow | None = None
    visible: bool = True
    dir: str = "row"
    items: str = "stretch"
    justify: str = "start"
    gap: int = 0
    padding: tuple = (0, 0, 0, 0)
    margin: tuple = (0, 0, 0, 0)
    margin_auto: int = 0
    width: tuple = ("auto",)
    height: tuple = ("auto",)
    grow: int = 0
    basis_zero: bool = False
    top: tuple | None = None
    right: tuple | None = None
    bottom: tuple | None = None
    left: tuple | None = None
    color: tuple | None = None
    font_size: int | None = None
    weight: str | None = None
    align: str | None = None
    opacity: int = 255
    clip: bool = False
    transition: int = 0


DEFAULT = Computed()


class Resolver:
    def __init__(self, variables, root_font, warnings):
        self.vars = variables
        self.root_font = root_font
        self.warnings = warnings

    def warn(self, decl, message):
        self.warnings.append((decl.line, message))

    def length(self, text, font, allow_pct=True):
        t = text.strip().lower()
        if t == "auto":
            return ("auto",)
        m = re.fullmatch(r"(-?[\d.]+)(px|%|em|rem)?", t)
        if not m:
            raise CssError(f"niepoprawna długość {text!r}")
        v, unit = float(m.group(1)), m.group(2) or "px"
        if unit == "%":
            if not allow_pct:
                raise CssError("procenty nie są tu obsługiwane")
            return ("pct", round(v))
        if unit == "em":
            v *= font
        elif unit == "rem":
            v *= self.root_font
        if unit == "px" and m.group(2) is None and v != 0:
            raise CssError(f"brak jednostki w {text!r}")
        return ("px", round(v))

    def px(self, text, font):
        kind = self.length(text, font, allow_pct=False)
        if kind[0] != "px":
            raise CssError(f"oczekiwano wartości w px: {text!r}")
        return kind[1]

    def color(self, text):
        c = parse_color(text)
        if c is None:
            raise CssError(f"niepoprawny kolor {text!r}")
        return c


def box4(values):
    if len(values) == 1:
        return [values[0]] * 4
    if len(values) == 2:
        return [values[0], values[1], values[0], values[1]]
    if len(values) == 3:
        return [values[0], values[1], values[2], values[1]]
    return values[:4]


def gradient(text, r):
    m = re.fullmatch(r"linear-gradient\((.*)\)", text.strip(), re.S)
    if not m:
        return None
    args = split_top(m.group(1), ",")
    angle = 180.0
    first = args[0].strip().lower()
    if first.startswith("to "):
        angle = {"to bottom": 180, "to top": 0, "to right": 90, "to left": 270}.get(first, 180)
        args = args[1:]
    elif re.fullmatch(r"-?[\d.]+(deg|turn|rad)", first):
        num = float(re.match(r"-?[\d.]+", first).group(0))
        angle = num * 360 if first.endswith("turn") else num * 57.2958 if first.endswith("rad") else num
        args = args[1:]
    stops = []
    for i, a in enumerate(args):
        tokens = split_top(a)
        pos = None
        if len(tokens) > 1 and tokens[1].endswith("%"):
            pos = float(tokens[1][:-1]) / 100
        stops.append([r.color(tokens[0]), pos])
    if len(stops) < 2:
        raise CssError("gradient potrzebuje dwóch kolorów")
    stops[0][1] = 0.0 if stops[0][1] is None else stops[0][1]
    stops[-1][1] = 1.0 if stops[-1][1] is None else stops[-1][1]
    for i, st in enumerate(stops):
        if st[1] is None:
            st[1] = i / (len(stops) - 1)
    angle %= 360
    nearest = min((0, 90, 180, 270, 360), key=lambda x: abs(x - angle)) % 360
    vertical = nearest in (0, 180)
    if nearest in (0, 270):
        stops = [[c, 1 - p] for c, p in reversed(stops)]
    a, b = stops[0][0], stops[-1][0]
    if len(stops) == 2:
        return ("vertical" if vertical else "horizontal", a, b)
    mid, at = stops[len(stops) // 2]
    return ("tri", vertical, a, mid, b, max(1, min(254, round(at * 255))))


def weight_of(text):
    t = text.strip().lower()
    n = {"normal": 400, "bold": 700, "bolder": 700, "lighter": 300, "medium": 500}.get(t)
    if n is None:
        n = int(t)
    if n <= 400:
        return "regular"
    if n <= 500:
        return "medium"
    return "bold"


def duration(text):
    for part in split_top(text.replace(",", " ")):
        m = re.fullmatch(r"([\d.]+)(ms|s)", part)
        if m:
            v = float(m.group(1))
            return round(v * 1000 if m.group(2) == "s" else v)
    return 0


def compute(decls, r, parent_font):
    s = {}
    font = parent_font
    if "font-size" in decls:
        d = decls["font-size"]
        try:
            font = r.px(substitute(d.value, r.vars), parent_font)
            s["font_size"] = font
        except CssError as e:
            r.warn(d, str(e))
    background = None
    glass = False
    for name, d in decls.items():
        if name.startswith("--"):
            continue
        try:
            value = substitute(d.value, r.vars).strip()
            apply(name, value, s, r, font, d)
            if name in ("background", "background-color"):
                background = s.pop("_background")
            if name in ("backdrop-filter",):
                glass = s.pop("_glass")
        except CssError as e:
            r.warn(d, f"{name}: {e}")
        except (ValueError, IndexError):
            r.warn(d, f"{name}: niepoprawna wartość {d.value!r}")
    if glass:
        if background and background[0] in ("vertical", "horizontal", "tri"):
            s["fill"] = ("frosted", background)
        else:
            tint = background[1] if background and background[0] == "solid" else (0, 0, 0, 0)
            s["fill"] = ("glass", tint)
    elif background:
        s["fill"] = background
    return replace(DEFAULT, **s), font


def apply(name, value, s, r, font, d):
    low = value.lower()
    if name in IGNORED or name.startswith("-webkit"):
        return
    if name in ("background", "background-color"):
        if low in ("none", "transparent"):
            s["_background"] = ("none",)
            return
        g = gradient(value, r)
        s["_background"] = g if g else ("solid", r.color(value))
    elif name == "backdrop-filter":
        s["_glass"] = "blur" in low
    elif name == "border":
        if low in ("none", "0"):
            s["border"] = 0
            return
        width, color = 1, None
        for part in split_top(value):
            if re.fullmatch(r"[\d.]+(px)?", part):
                width = r.px(part if part.endswith("px") or part == "0" else part + "px", font)
            elif part.lower() in ("solid", "dashed", "dotted", "double"):
                continue
            elif part.lower() == "none":
                width = 0
            else:
                color = r.color(part)
        s["border"] = width
        if color:
            s["border_color"] = color
    elif name == "border-width":
        s["border"] = r.px(value, font)
    elif name == "border-color":
        s["border_color"] = r.color(value)
    elif name == "border-style":
        if low == "none":
            s["border"] = 0
    elif name == "border-radius":
        parts = [r.length(p, font) for p in split_top(value.split("/")[0])]
        vals = [9999 if p[0] == "pct" and p[1] >= 50 else p[1] if p[0] == "px" else 0 for p in parts]
        tl, tr, br, bl = box4(vals)
        s["radius"] = (tl, tr, br, bl)
    elif name in ("border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"):
        idx = ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"].index(name)
        radius = list(s.get("radius", (0, 0, 0, 0)))
        radius[idx] = r.px(value, font)
        s["radius"] = tuple(radius)
    elif name == "box-shadow":
        if low == "none":
            s["shadow"] = None
            return
        first = split_top(value, ",")[0]
        parts = split_top(first)
        if "inset" in [p.lower() for p in parts]:
            raise CssError("cień inset nie jest obsługiwany")
        nums = [p for p in parts if re.fullmatch(r"-?[\d.]+(px)?", p)]
        colors = [p for p in parts if p not in nums]
        nums = [r.px(n if n.endswith("px") or float(n) == 0 else n + "px", font) for n in nums]
        nums += [0] * (3 - len(nums))
        color = r.color(colors[0]) if colors else (0, 0, 0, 128)
        s["shadow"] = Shadow(nums[0], nums[1], nums[2], color)
    elif name == "display":
        if low == "none":
            s["visible"] = False
        elif low in ("flex", "inline-flex"):
            s["visible"] = True
        elif low == "block":
            s["visible"] = True
            s["dir"] = "column"
        else:
            raise CssError(f"display: {value} nie jest obsługiwane")
    elif name == "visibility":
        s["visible"] = low != "hidden"
    elif name == "flex-direction":
        if low not in ("row", "column"):
            raise CssError("dozwolone: row, column")
        s["dir"] = low
    elif name == "align-items":
        mapping = {"stretch": "stretch", "flex-start": "start", "start": "start", "center": "center", "flex-end": "end", "end": "end", "normal": "stretch"}
        s["items"] = mapping[low]
    elif name == "justify-content":
        mapping = {"flex-start": "start", "start": "start", "normal": "start", "center": "center", "flex-end": "end", "end": "end",
                   "space-between": "between", "space-around": "around", "space-evenly": "evenly"}
        s["justify"] = mapping[low]
    elif name in ("gap", "row-gap", "column-gap"):
        s["gap"] = r.px(split_top(value)[0], font)
    elif name in ("padding", "margin"):
        parts = split_top(value)
        if name == "margin":
            auto = 0
            vals = []
            for i, p in enumerate(box4(parts)):
                if p.lower() == "auto":
                    auto |= [4, 2, 8, 1][i]
                    vals.append(0)
                else:
                    vals.append(r.px(p, font))
            s["margin_auto"] = auto
            s["margin"] = tuple(vals)
        else:
            s["padding"] = tuple(r.px(p, font) for p in box4(parts))
    elif re.fullmatch(r"(padding|margin)-(top|right|bottom|left)", name):
        kind, side = name.split("-")
        idx = ["top", "right", "bottom", "left"].index(side)
        cur = list(s.get(kind, (0, 0, 0, 0)))
        if kind == "margin" and low == "auto":
            s["margin_auto"] = s.get("margin_auto", 0) | [4, 2, 8, 1][idx]
            cur[idx] = 0
        else:
            cur[idx] = r.px(value, font)
        s[kind] = tuple(cur)
    elif name in ("width", "height"):
        s[name] = r.length(value, font)
    elif name in ("top", "right", "bottom", "left"):
        s[name] = r.length(value, font)
    elif name == "flex":
        parts = split_top(value)
        if low == "none":
            s["grow"], s["basis_zero"] = 0, False
        elif low == "auto":
            s["grow"], s["basis_zero"] = 1, False
        else:
            s["grow"] = round(float(parts[0]))
            basis = parts[2] if len(parts) > 2 else "0"
            s["basis_zero"] = basis in ("0", "0px", "0%")
    elif name == "flex-grow":
        s["grow"] = round(float(value))
    elif name == "flex-basis":
        s["basis_zero"] = low in ("0", "0px", "0%")
    elif name == "color":
        s["color"] = r.color(value)
    elif name == "font-weight":
        s["weight"] = weight_of(value)
    elif name == "text-align":
        mapping = {"left": "left", "start": "left", "center": "center", "right": "right", "end": "right"}
        s["align"] = mapping[low]
    elif name == "opacity":
        v = float(value[:-1]) / 100 if value.endswith("%") else float(value)
        s["opacity"] = max(0, min(255, round(v * 255)))
    elif name in ("overflow", "overflow-x", "overflow-y"):
        s["clip"] = low in ("hidden", "clip")
    elif name == "transition":
        s["transition"] = duration(value)
    elif name == "transition-duration":
        s["transition"] = duration(value)
    elif name == "font-size":
        return
    elif name == "font":
        raise CssError("użyj font-size i font-weight")
    else:
        raise CssError("właściwość nie jest obsługiwana")


def rust_color(c):
    r, g, b, a = c
    if a == 255:
        return f"Color::hex(0x{r:02X}{g:02X}{b:02X})"
    return f"Color::rgba({r}, {g}, {b}, {a})"


def rust_len(v):
    if v[0] == "auto":
        return "Len::Auto"
    if v[0] == "px":
        return f"Len::Px({v[1]})"
    return f"Len::Pct({v[1]})"


def rust_paint(f):
    if f[0] == "solid":
        return f"Paint::Solid({rust_color(f[1])})"
    if f[0] == "vertical":
        return f"Paint::Vertical({rust_color(f[1])}, {rust_color(f[2])})"
    if f[0] == "horizontal":
        return f"Paint::Horizontal({rust_color(f[1])}, {rust_color(f[2])})"
    _, vertical, a, m, b, at = f
    return f"Paint::Tri {{ vertical: {str(vertical).lower()}, from: {rust_color(a)}, mid: {rust_color(m)}, to: {rust_color(b)}, at: {at} }}"


def rust_fill(f):
    if f[0] == "none":
        return "Fill::None"
    if f[0] == "solid":
        return f"Fill::Solid({rust_color(f[1])})"
    if f[0] == "glass":
        return f"Fill::Glass({rust_color(f[1])})"
    if f[0] == "vertical":
        return f"Fill::Vertical({rust_color(f[1])}, {rust_color(f[2])})"
    if f[0] == "horizontal":
        return f"Fill::Horizontal({rust_color(f[1])}, {rust_color(f[2])})"
    if f[0] == "frosted":
        return f"Fill::Frosted({rust_paint(f[1])})"
    return f"Fill::Gradient({rust_paint(f)})"


def rust_style(c):
    out = []
    look = []
    if c.fill != DEFAULT.fill:
        look.append(f"fill: {rust_fill(c.fill)}")
    if c.radius != DEFAULT.radius:
        tl, tr, br, bl = c.radius
        look.append(f"radius: Radii {{ tl: {tl}, tr: {tr}, br: {br}, bl: {bl} }}")
    if c.border:
        look.append(f"border: {c.border}")
    if c.border_color != DEFAULT.border_color:
        look.append(f"border_color: {rust_color(c.border_color)}")
    if c.shadow:
        sh = c.shadow
        look.append(f"shadow: Some(Shadow {{ dx: {sh.dx}, dy: {sh.dy}, blur: {sh.blur}, color: {rust_color(sh.color)} }})")
    if look:
        out.append("look: BoxStyle { " + ", ".join(look) + ", ..Style::DEFAULT.look }")
    simple = {
        "visible": lambda v: "false" if not v else None,
        "dir": lambda v: f"Dir::{v.capitalize()}",
        "items": lambda v: f"Items::{v.capitalize()}",
        "justify": lambda v: f"Justify::{v.capitalize()}",
        "gap": str,
        "padding": lambda v: f"[{', '.join(map(str, v))}]",
        "margin": lambda v: f"[{', '.join(map(str, v))}]",
        "margin_auto": str,
        "width": rust_len,
        "height": rust_len,
        "grow": str,
        "basis_zero": lambda v: "true" if v else "false",
        "top": lambda v: f"Some({rust_len(v)})",
        "right": lambda v: f"Some({rust_len(v)})",
        "bottom": lambda v: f"Some({rust_len(v)})",
        "left": lambda v: f"Some({rust_len(v)})",
        "color": lambda v: f"Some({rust_color(v)})",
        "font_size": lambda v: f"Some({v})",
        "weight": lambda v: f"Some(Weight::{v.capitalize()})",
        "align": lambda v: f"Some(Align::{v.capitalize()})",
        "opacity": str,
        "clip": lambda v: "true" if v else "false",
        "transition": str,
    }
    for f in fields(Computed):
        if f.name not in simple:
            continue
        v = getattr(c, f.name)
        if v == getattr(DEFAULT, f.name):
            continue
        text = simple[f.name](v)
        if text is not None:
            out.append(f"{f.name}: {text}")
    if not out:
        return "Style::DEFAULT"
    return "Style { " + ", ".join(out) + ", ..Style::DEFAULT }"
