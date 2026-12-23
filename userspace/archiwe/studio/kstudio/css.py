import re
from dataclasses import dataclass, field

STATE_PSEUDOS = {"hover", "active", "checked"}

NAMED_COLORS = {
    "transparent": (0, 0, 0, 0),
    "black": (0, 0, 0, 255),
    "white": (255, 255, 255, 255),
    "red": (255, 0, 0, 255),
    "green": (0, 128, 0, 255),
    "lime": (0, 255, 0, 255),
    "blue": (0, 0, 255, 255),
    "yellow": (255, 255, 0, 255),
    "orange": (255, 165, 0, 255),
    "purple": (128, 0, 128, 255),
    "violet": (238, 130, 238, 255),
    "pink": (255, 192, 203, 255),
    "cyan": (0, 255, 255, 255),
    "magenta": (255, 0, 255, 255),
    "gray": (128, 128, 128, 255),
    "grey": (128, 128, 128, 255),
    "silver": (192, 192, 192, 255),
    "navy": (0, 0, 128, 255),
    "teal": (0, 128, 128, 255),
    "gold": (255, 215, 0, 255),
    "indigo": (75, 0, 130, 255),
    "crimson": (220, 20, 60, 255),
    "coral": (255, 127, 80, 255),
    "salmon": (250, 128, 114, 255),
    "turquoise": (64, 224, 208, 255),
    "slategray": (112, 128, 144, 255),
    "rebeccapurple": (102, 51, 153, 255),
}


class CssError(Exception):
    def __init__(self, message, line=0):
        super().__init__(message)
        self.line = line


@dataclass
class Compound:
    tag: str | None = None
    ids: list = field(default_factory=list)
    classes: list = field(default_factory=list)
    pseudos: list = field(default_factory=list)
    root: bool = False

    def specificity(self):
        a = len(self.ids)
        b = len(self.classes) + len(self.pseudos) + (1 if self.root else 0)
        c = 1 if self.tag and self.tag != "*" else 0
        return a, b, c


@dataclass
class Selector:
    parts: list
    combinators: list
    text: str

    def specificity(self):
        total = [0, 0, 0]
        for p in self.parts:
            for i, v in enumerate(p.specificity()):
                total[i] += v
        return tuple(total)

    def subject(self):
        return self.parts[-1]

    def ancestor_states(self):
        return any(set(p.pseudos) & STATE_PSEUDOS for p in self.parts[:-1])


@dataclass
class Declaration:
    name: str
    value: str
    important: bool
    line: int


@dataclass
class Rule:
    selectors: list
    declarations: list
    line: int
    origin: int
    order: int


SELECTOR_TOKEN = re.compile(r"\s*(>|\+|~)\s*|\s+|([#.:]?[\w-]+|\*)")


def parse_compound(text, line):
    c = Compound()
    for m in re.finditer(r"([#.:]?)([\w-]+|\*)", text):
        prefix, name = m.group(1), m.group(2)
        if prefix == "#":
            c.ids.append(name)
        elif prefix == ".":
            c.classes.append(name)
        elif prefix == ":":
            if name == "root":
                c.root = True
            else:
                c.pseudos.append(name)
        else:
            c.tag = name.lower()
    rest = re.sub(r"([#.:]?)([\w-]+|\*)", "", text)
    if rest.strip():
        raise CssError(f"nieobsługiwany fragment selektora: {rest.strip()!r}", line)
    return c


def parse_selector(text, line):
    text = text.strip()
    if not text:
        raise CssError("pusty selektor", line)
    tokens = re.split(r"(\s*>\s*|\s*[+~]\s*|\s+)", text)
    parts, combinators = [], []
    for i, tok in enumerate(tokens):
        if i % 2 == 0:
            parts.append(parse_compound(tok, line))
        else:
            sym = tok.strip()
            if sym in ("+", "~"):
                raise CssError(f"kombinator {sym!r} nie jest obsługiwany", line)
            combinators.append(">" if sym == ">" else " ")
    return Selector(parts, combinators, text)


def strip_comments(text):
    return re.sub(r"/\*.*?\*/", lambda m: "\n" * m.group(0).count("\n"), text, flags=re.S)


def parse(text, origin=1, order_start=0):
    text = strip_comments(text)
    rules = []
    pos = 0
    order = order_start
    layer_depth = 0
    while True:
        while pos < len(text) and text[pos] in " \t\r\n":
            pos += 1
        if pos >= len(text):
            break
        if text[pos] == "}":
            if layer_depth == 0:
                raise CssError("nadmiarowy '}'", text.count("\n", 0, pos) + 1)
            layer_depth -= 1
            pos += 1
            continue
        brace = text.find("{", pos)
        if brace < 0:
            raise CssError("brak '{' po selektorze", text.count("\n", 0, pos) + 1)
        head = text[pos:brace].strip()
        line = text.count("\n", 0, pos) + 1 + text[pos:brace].count("\n", 0, len(text[pos:brace]) - len(text[pos:brace].lstrip()))
        if head.startswith("@layer"):
            layer_depth += 1
            pos = brace + 1
            continue
        if head.startswith("@"):
            depth, i = 1, brace + 1
            while i < len(text) and depth:
                depth += {"{": 1, "}": -1}.get(text[i], 0)
                i += 1
            if not head.startswith("@font-face"):
                raise CssError(f"reguła {head.split()[0]} nie jest obsługiwana", line)
            pos = i
            continue
        end = text.find("}", brace)
        if end < 0:
            raise CssError("brak '}'", line)
        body = text[brace + 1:end]
        selectors = [parse_selector(s, line) for s in head.split(",")]
        decls = []
        body_line = text.count("\n", 0, brace) + 1
        for chunk in split_declarations(body):
            offset = body[:body.find(chunk)].count("\n") if chunk in body else 0
            chunk = chunk.strip()
            if not chunk:
                continue
            if ":" not in chunk:
                raise CssError(f"niepoprawna deklaracja: {chunk!r}", body_line + offset)
            name, value = chunk.split(":", 1)
            value = value.strip()
            important = False
            if value.endswith("!important"):
                important = True
                value = value[: -len("!important")].strip()
            decls.append(Declaration(name.strip().lower() if not name.strip().startswith("--") else name.strip(), value, important, body_line + offset))
        rules.append(Rule(selectors, decls, line, origin, order))
        order += 1
        pos = end + 1
    return rules


def split_declarations(body):
    out, depth, cur = [], 0, ""
    for ch in body:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == ";" and depth == 0:
            out.append(cur)
            cur = ""
        else:
            cur += ch
    out.append(cur)
    return out


@dataclass
class Element:
    tag: str
    id: str | None = None
    classes: tuple = ()
    parent: "Element | None" = None
    root: bool = False


def compound_matches(c, el, states, mode):
    if el.root:
        if c.ids or c.pseudos or c.tag not in (None, "*", "html"):
            return False
        if not c.root and not c.classes and c.tag != "html":
            return False
        return all(cls == mode for cls in c.classes)
    if c.root:
        return False
    if c.tag and c.tag != "*" and c.tag != el.tag:
        return False
    if any(i != el.id for i in c.ids):
        return False
    if any(cls not in el.classes for cls in c.classes):
        return False
    for p in c.pseudos:
        if p not in STATE_PSEUDOS or p not in states:
            return False
    return True


def selector_matches(sel, el, states, mode):
    if not compound_matches(sel.parts[-1], el, states, mode):
        return False
    return match_ancestors(sel, len(sel.parts) - 2, el, states, mode)


def match_ancestors(sel, index, el, states, mode):
    if index < 0:
        return True
    comb = sel.combinators[index]
    part = sel.parts[index]
    anc = el.parent
    while anc is not None:
        if compound_matches(part, anc, states, mode) and match_ancestors(sel, index - 1, anc, states, mode):
            return True
        if comb == ">":
            return False
        anc = anc.parent
    return False


def cascade(rules, el, states, mode):
    matched = []
    for rule in rules:
        best = None
        for sel in rule.selectors:
            if selector_matches(sel, el, states, mode):
                spec = sel.specificity()
                best = spec if best is None or spec > best else best
        if best is not None:
            matched.append((rule, best))
    result = {}
    weights = {}
    for rule, spec in matched:
        for d in rule.declarations:
            weight = (d.important, rule.origin, spec, rule.order)
            if d.name not in weights or weight >= weights[d.name]:
                weights[d.name] = weight
                result[d.name] = d
    return result


def uses_ancestor_states(rules, el, mode):
    for rule in rules:
        for sel in rule.selectors:
            if sel.ancestor_states() and selector_matches(sel, el, STATE_PSEUDOS, mode):
                return True
    return False


def root_vars(rules, mode):
    root = Element("html", root=True)
    decls = cascade(rules, root, set(), mode)
    return {k: d.value for k, d in decls.items() if k.startswith("--")}


VAR_RE = re.compile(r"var\(\s*(--[\w-]+)\s*(?:,\s*([^()]*(?:\([^()]*\)[^()]*)*))?\)")


def substitute(value, variables, depth=0):
    if depth > 8:
        return value

    def repl(m):
        name, fallback = m.group(1), m.group(2)
        if name in variables:
            return substitute(variables[name], variables, depth + 1)
        if fallback is not None:
            return fallback.strip()
        raise CssError(f"nieznana zmienna {name}")

    return VAR_RE.sub(repl, value)


def parse_color(text):
    t = text.strip().lower()
    if t in NAMED_COLORS:
        return NAMED_COLORS[t]
    if t.startswith("#"):
        h = t[1:]
        if len(h) in (3, 4):
            h = "".join(c * 2 for c in h)
        if len(h) == 6:
            h += "ff"
        if len(h) == 8 and all(c in "0123456789abcdef" for c in h):
            v = int(h, 16)
            return (v >> 24) & 255, (v >> 16) & 255, (v >> 8) & 255, v & 255
        return None
    m = re.fullmatch(r"(rgba?|hsla?)\((.*)\)", t)
    if not m:
        return None
    args = [a for a in re.split(r"[\s,/]+", m.group(2).strip()) if a]
    if len(args) not in (3, 4):
        return None

    def channel(a, scale=255):
        if a.endswith("%"):
            return float(a[:-1]) / 100 * scale
        return float(a)

    alpha = 255
    if len(args) == 4:
        a = args[3]
        alpha = round(float(a[:-1]) / 100 * 255) if a.endswith("%") else round(float(a) * 255)
    if m.group(1).startswith("rgb"):
        r, g, b = (round(channel(a)) for a in args[:3])
    else:
        h = float(args[0].replace("deg", "")) % 360 / 360
        s = channel(args[1], 1)
        l = channel(args[2], 1)
        import colorsys

        rr, gg, bb = colorsys.hls_to_rgb(h, l, s)
        r, g, b = round(rr * 255), round(gg * 255), round(bb * 255)
    clamp = lambda v: max(0, min(255, int(v)))
    return clamp(r), clamp(g), clamp(b), clamp(alpha)


def split_top(text, sep=None):
    out, depth, cur = [], 0, ""
    for ch in text:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        is_sep = (ch == sep) if sep else ch.isspace()
        if is_sep and depth == 0:
            if cur.strip():
                out.append(cur.strip())
            cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur.strip())
    return out


def color_hex(c):
    r, g, b, a = c
    return f"#{r:02x}{g:02x}{b:02x}{a:02x}"
