import ast
import re
from dataclasses import dataclass, field
from html.parser import HTMLParser

from .icons import NAMES as ICON_NAMES

CONTAINERS = {"box", "row", "column", "div", "section", "group", "card", "item", "spacer", "button", "panel", "widget", "popup", "dock", "launcher", "toasts", "workspaces", "tasks"}
LEAVES = {"text", "label", "icon", "image", "toggle", "slider", "progress", "input", "clock", "date", "title"}
LAYER_ONLY = {"dock", "launcher", "toasts", "popup"}
VOID = {"icon", "image", "toggle", "slider", "progress", "input", "clock", "date", "title", "workspaces", "tasks", "dock", "launcher", "toasts", "spacer"}

COMMON_ATTRS = {"id", "class", "if", "onclick", "onrightclick", "checked", "tooltip", "style"}
TAG_ATTRS = {
    "desktop": {"wallpaper", "fit", "workspaces", "utc-offset", "dark", "name"},
    "icon": {"name"},
    "image": {"src"},
    "toggle": {"bind", "onchange"},
    "slider": {"bind", "min", "max", "onchange"},
    "progress": {"value", "max"},
    "input": {"bind", "placeholder", "onsubmit", "onchange"},
    "for": {"each"},
    "dock": {"edge", "tile", "magnify", "margin", "autohide", "launcher", "apps"},
    "popup": {"autoclose", "reserve"},
    "panel": {"reserve"},
    "widget": {"reserve"},
    "clock": {"format"},
    "workspaces": {"labels"},
}


class MarkupError(Exception):
    def __init__(self, message, line=0):
        super().__init__(message)
        self.line = line


@dataclass
class Node:
    tag: str
    kind: str
    attrs: dict
    line: int
    children: list = field(default_factory=list)
    parts: list = field(default_factory=list)
    classes: tuple = ()
    id: str | None = None
    uid: int = 0


@dataclass
class Document:
    attrs: dict
    layers: list
    line: int = 1


def text_parts(text, line):
    if "{" not in text and "}" not in text:
        return [("lit", text)] if text else []
    try:
        tree = ast.parse("f" + repr(text), mode="eval")
    except SyntaxError as e:
        raise MarkupError(f"błąd w wyrażeniu {{...}}: {e.msg}", line)
    parts = []
    for v in tree.body.values:
        if isinstance(v, ast.Constant):
            parts.append(("lit", v.value))
        else:
            spec = ""
            if v.format_spec is not None:
                spec = "".join(c.value for c in v.format_spec.values if isinstance(c, ast.Constant))
            parts.append(("expr", ast.unparse(v.value), spec))
    return parts


def collapse(text):
    return re.sub(r"\s+", " ", text).strip()


class Builder(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.stack = []
        self.root = None
        self.errors = []

    def error_at(self, message):
        raise MarkupError(message, self.getpos()[0])

    def handle_starttag(self, tag, attrs):
        self.open(tag, attrs, self.getpos()[0])
        if tag in VOID:
            self.pop_tag(tag)

    def handle_startendtag(self, tag, attrs):
        self.open(tag, attrs, self.getpos()[0])
        self.pop_tag(tag)

    def open(self, tag, attrs, line):
        attrs = {k: ("true" if v is None else v) for k, v in attrs}
        if tag == "desktop":
            if self.root is not None or self.stack:
                self.error_at("<desktop> może wystąpić tylko raz, jako korzeń")
            node = Node("desktop", "box", attrs, line)
            self.root = node
            self.stack.append(node)
            return
        if not self.stack:
            self.error_at(f"<{tag}> musi być wewnątrz <desktop>")
        if tag not in CONTAINERS and tag not in LEAVES and tag != "for":
            self.error_at(f"nieznany element <{tag}>")
        parent = self.stack[-1]
        if parent.kind not in ("box", "for"):
            self.error_at(f"<{parent.tag}> nie może zawierać elementów")
        if tag in LAYER_ONLY and parent.tag != "desktop":
            self.error_at(f"<{tag}> musi być bezpośrednio w <desktop>")
        allowed = COMMON_ATTRS | TAG_ATTRS.get(tag, set())
        for a in attrs:
            if a not in allowed:
                self.error_at(f"<{tag}> nie ma atrybutu {a!r}")
        kind = "for" if tag == "for" else ("box" if tag in CONTAINERS else tag)
        if kind == "label":
            kind = "text"
        node = Node(tag, kind, attrs, line)
        node.id = attrs.get("id")
        node.classes = tuple(attrs.get("class", "").split())
        parent.children.append(node)
        self.stack.append(node)

    def handle_endtag(self, tag):
        if tag in VOID:
            return
        self.pop_tag(tag)

    def pop_tag(self, tag):
        if not self.stack or self.stack[-1].tag != tag:
            expected = self.stack[-1].tag if self.stack else "nic"
            self.error_at(f"zamknięcie </{tag}>, a otwarty jest <{expected}>")
        self.stack.pop()

    def handle_data(self, data):
        text = collapse(data)
        if not text:
            return
        if not self.stack:
            self.error_at("tekst poza <desktop>")
        parent = self.stack[-1]
        line = self.getpos()[0]
        if parent.kind == "text":
            parent.parts.extend(text_parts(text, line))
        elif parent.kind in ("box", "for") and parent.tag != "desktop":
            anon = Node("#text", "text", {}, line)
            anon.parts = text_parts(text, line)
            parent.children.append(anon)
        else:
            self.error_at(f"<{parent.tag}> nie może zawierać tekstu")


def expand(node):
    a = node.attrs
    if node.tag == "workspaces":
        label = "{__ws + 1}" if a.get("labels") in ("true", "1", "tak") else ""
        button = Node("button", "box", {"class": "workspace", "checked": "workspace() == __ws", "onclick": "switch_workspace(__ws)"}, node.line)
        button.classes = ("workspace",)
        if label:
            t = Node("#text", "text", {}, node.line)
            t.parts = text_parts(label, node.line)
            button.children.append(t)
        loop = Node("for", "for", {"each": "__ws in range(workspaces())"}, node.line, [button])
        node.children = [loop]
    elif node.tag == "tasks":
        button = Node("button", "box", {"class": "task", "checked": "__w['focused']", "onclick": "activate(__w['id'])", "tooltip": "{__w['title']}"}, node.line)
        button.classes = ("task",)
        label = Node("text", "text", {"class": "task-title"}, node.line)
        label.classes = ("task-title",)
        label.parts = text_parts("{__w['title']}", node.line)
        button.children.append(label)
        node.children = [Node("for", "for", {"each": "__w in windows()"}, node.line, [button])]
    elif node.tag == "clock":
        node.kind = "text"
        node.parts = text_parts("{time(" + repr(a.get("format", "%H:%M")) + ")}", node.line)
    elif node.tag == "date":
        node.kind = "text"
        node.parts = text_parts("{date()}", node.line)
    elif node.tag == "title":
        node.kind = "text"
        node.parts = text_parts("{focused_title()}", node.line)
    for c in node.children:
        expand(c)


def validate(node):
    a = node.attrs
    if node.kind == "icon":
        name = a.get("name", "")
        if not name:
            raise MarkupError("<icon> wymaga atrybutu name", node.line)
        if "{" not in name and name not in ICON_NAMES:
            raise MarkupError(f"nieznana ikona {name!r} (dostępne: {', '.join(ICON_NAMES)})", node.line)
    if node.kind in ("toggle", "slider", "input") and not a.get("bind", "").isidentifier():
        raise MarkupError(f"<{node.tag}> wymaga bind=\"nazwa_zmiennej\"", node.line)
    if node.kind == "progress" and "value" not in a:
        raise MarkupError("<progress> wymaga value=\"wyrażenie\"", node.line)
    if node.kind == "image" and not a.get("src"):
        raise MarkupError("<image> wymaga src", node.line)
    if node.kind == "for":
        each = a.get("each", "")
        try:
            tree = ast.parse(f"for {each}: pass")
            target = tree.body[0].target
        except SyntaxError:
            raise MarkupError("each musi mieć postać \"x in wyrażenie\"", node.line)
        if not isinstance(target, ast.Name):
            raise MarkupError("each obsługuje jedną zmienną pętli", node.line)
    if node.tag == "popup" and not node.id:
        raise MarkupError("<popup> wymaga id", node.line)
    for c in node.children:
        validate(c)


def parse(text):
    b = Builder()
    try:
        b.feed(text)
        b.close()
    except MarkupError:
        raise
    if b.stack:
        raise MarkupError(f"niezamknięty element <{b.stack[-1].tag}>", b.stack[-1].line)
    if b.root is None:
        raise MarkupError("brak elementu <desktop>", 1)
    root = b.root
    for layer in root.children:
        if layer.kind not in ("box", "for") and layer.tag != "#text":
            raise MarkupError(f"<{layer.tag}> nie może być bezpośrednio w <desktop> — owiń go w <widget>", layer.line)
        if layer.tag == "#text":
            raise MarkupError("tekst bezpośrednio w <desktop> — owiń go w <widget>", layer.line)
        if layer.kind == "for":
            raise MarkupError("<for> nie może być bezpośrednio w <desktop>", layer.line)
    expand(root)
    validate(root)
    uid = 0

    def number(n):
        nonlocal uid
        uid += 1
        n.uid = uid
        for c in n.children:
            number(c)

    number(root)
    return Document(root.attrs, root.children, root.line)


def walk(node):
    yield node
    for c in node.children:
        yield from walk(c)


def expressions(doc):
    for layer in doc.layers:
        for n in walk(layer):
            for p in n.parts:
                if p[0] == "expr":
                    yield n, p[1]
