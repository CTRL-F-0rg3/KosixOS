from dataclasses import dataclass

from . import css, styles

FROSTED = 1
TITLE_LEFT = 2
TITLE_H = 38


@dataclass(frozen=True)
class Look:
    body: tuple
    body_at: int
    header: tuple
    header_at: int
    separator: tuple
    border: tuple
    title: tuple
    radius: int
    frosted: bool
    title_left: bool


def stops(fill, fallback):
    kind = fill[0]
    if kind in ("solid", "glass"):
        return (fill[1],) * 3, 128
    if kind == "vertical":
        a, b = fill[1], fill[2]
        return (a, mix(a, b), b), 128
    if kind == "horizontal":
        a, b = fill[1], fill[2]
        m = mix(a, b)
        return (m, m, m), 128
    if kind == "tri":
        _, vertical, a, m, b, at = fill
        if vertical:
            return (a, m, b), at
        return (m, m, m), 128
    if kind == "frosted":
        return stops(fill[1], fallback)
    return (fallback,) * 3, 128


def mix(a, b):
    return tuple(round((x + y) / 2) for x, y in zip(a, b))


def border_bottom(decls, r):
    d = decls.get("border-bottom") or decls.get("border-bottom-color")
    if not d:
        return None
    value = css.substitute(d.value, r.vars)
    for part in css.split_top(value):
        c = css.parse_color(part)
        if c is not None:
            return c
    return None


def compute(rules, variables, theme, mode):
    warns = []
    r = styles.Resolver(variables, theme["font"], warns)
    root = css.Element("html", root=True)
    desktop = css.Element("desktop", parent=root)
    win_el = css.Element("window", classes=("window",), parent=desktop)
    head_el = css.Element("window-header", classes=("window-header", "titlebar"), parent=win_el)
    win_decls = css.cascade(rules, win_el, set(), mode)
    head_decls = css.cascade(rules, head_el, set(), mode)
    win, _ = styles.compute(win_decls, r, theme["font"])
    head, _ = styles.compute(head_decls, r, theme["font"])
    body, body_at = stops(win.fill, theme["glass"])
    header, header_at = stops(head.fill, theme["surface"])
    separator = border_bottom(head_decls, r) or (*theme["border"][:3], theme["border"][3] * 140 // 255)
    border = win.border_color if win.border > 0 else theme["border"]
    return Look(
        body=body,
        body_at=body_at,
        header=header,
        header_at=header_at,
        separator=separator,
        border=border,
        title=head.color or theme["text"],
        radius=max(0, min(255, win.radius[0] if win.radius != (0, 0, 0, 0) else theme["radius"])),
        frosted=win.fill[0] in ("glass", "frosted"),
        title_left=(head.align or "left") == "left",
    ), [w for w in warns if "border-bottom" not in w[1]]


def u32(c):
    r, g, b, a = c
    return f"0x{a:02X}{r:02X}{g:02X}{b:02X}"


def rust(look):
    flags = (FROSTED if look.frosted else 0) | (TITLE_LEFT if look.title_left else 0)
    return (
        "Some(WindowLook { "
        f"body: [{', '.join(u32(c) for c in look.body)}], body_at: {look.body_at}, "
        f"header: [{', '.join(u32(c) for c in look.header)}], header_at: {look.header_at}, "
        f"separator: {u32(look.separator)}, border: {u32(look.border)}, title: {u32(look.title)}, "
        f"radius: {look.radius}, flags: {flags} }})"
    )


def rgba(c):
    r, g, b, a = c
    return f"rgba({r}, {g}, {b}, {a / 255:.3f})"


def gradient(colors, at):
    a, m, b = (rgba(c) for c in colors)
    return f"linear-gradient(180deg, {a} 0%, {m} {at * 100 / 255:.1f}%, {b} 100%)"


def preview_vars(look, theme):
    return {
        "--win-body": gradient(look.body, look.body_at),
        "--win-header": gradient(look.header, look.header_at),
        "--win-separator": rgba(look.separator),
        "--win-border": rgba(look.border),
        "--win-title": rgba(look.title),
        "--win-title-dim": rgba(theme["text-dim"]),
        "--win-radius": f"{look.radius}px",
        "--win-blur": f"{theme['blur'] if look.frosted else 0}px",
        "--win-shadow": rgba((*theme["shadow"][:3], 175)),
        "--win-close": rgba(theme["danger"]),
        "--win-title-align": "left" if look.title_left else "center",
        "--win-title-left": "76px" if look.title_left else "84px",
        "--win-title-right": "14px" if look.title_left else "84px",
    }
