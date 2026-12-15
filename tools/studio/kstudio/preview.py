import hashlib
import html
import shutil
import struct
import subprocess
import sys
import time
import traceback
import zlib
from dataclasses import dataclass, field
from pathlib import Path

from . import css, markup, window
from .api import PreviewHost, module_for, parse_key
from .generate import REPO, UA_CSS, theme_vars
from .icons import NAMES as ICON_NAMES, svg

CACHE = Path.home() / ".cache" / "kosix-studio"
WALLGEN_SRC = Path(__file__).resolve().parents[1] / "wallgen"
CPP = REPO / "userspace" / "sys" / "cpp"
FONTS = REPO / "userspace" / "assets" / "fonts"
APPS_DIR = REPO / "rootfs" / "usr" / "share" / "apps"


def load_apps():
    apps = []
    for f in sorted(APPS_DIR.glob("*.app")):
        app = {"id": f.stem, "name": f.stem, "exec": "", "icon": "window", "color": "#5b5f7a", "pinned": False}
        for line in f.read_text(encoding="utf-8").splitlines():
            if "=" in line and not line.strip().startswith("#"):
                k, v = (x.strip() for x in line.split("=", 1))
                if k in ("name", "exec", "icon", "color"):
                    app[k] = v
                elif k == "pinned":
                    app["pinned"] = v in ("true", "yes", "tak", "1")
        if app["icon"] not in ICON_NAMES:
            app["icon"] = "window"
        apps.append(app)
    return apps


def wallgen_binary():
    target = CACHE / "wallgen"
    sources = [WALLGEN_SRC / "wallgen.cpp", WALLGEN_SRC / "kosix" / "sys.h"] + [CPP / "src" / f for f in ("wallpaper.cpp", "base.cpp", "canvas.cpp", "inflate.cpp")]
    newest = max(p.stat().st_mtime for p in sources + list((CPP / "include" / "sys").glob("*.hpp")))
    if target.exists() and target.stat().st_mtime >= newest:
        return target
    CACHE.mkdir(parents=True, exist_ok=True)
    compiler = shutil.which("g++") or shutil.which("clang++")
    if not compiler:
        return None
    cmd = [compiler, "-O2", "-std=c++20", "-DSYS_HOSTED", "-fno-exceptions", f"-I{WALLGEN_SRC}", f"-I{CPP / 'include'}", str(sources[0])]
    cmd += [str(p) for p in sources[2:]] + ["-o", str(target)]
    result = subprocess.run(cmd, capture_output=True, text=True)
    return target if result.returncode == 0 else None


def wallpaper_image(spec, fit, size):
    config = spec if "=" in spec else f"source = {spec}\nfit = {fit}"
    if config.strip().startswith("source = file:") or "file:" in config:
        path = config.split("file:", 1)[1].split("\n")[0].strip()
        local = REPO / "rootfs" / path.lstrip("/")
        config = config.replace(path, str(local)) if local.exists() else config
    key = hashlib.sha1(f"{config}|{size}".encode()).hexdigest()[:16]
    out = CACHE / f"wall-{key}.ppm"
    png = out.with_suffix(".png")
    if png.exists():
        return png
    binary = wallgen_binary()
    if binary is None:
        return None
    with open(out, "wb") as f:
        r = subprocess.run([str(binary), config, str(size[0]), str(size[1])], stdout=f)
    if r.returncode != 0:
        return None
    ppm_to_png(out, png)
    out.unlink()
    return png


def ppm_to_png(src, dst):
    data = src.read_bytes()
    fields, pos = [], 0
    while len(fields) < 4:
        while data[pos:pos + 1].isspace():
            pos += 1
        if data[pos:pos + 1] == b"#":
            pos = data.index(b"\n", pos)
            continue
        end = pos
        while not data[end:end + 1].isspace():
            end += 1
        fields.append(data[pos:end])
        pos = end
    pos += 1
    w, h = int(fields[1]), int(fields[2])
    row = w * 3
    raw = b"".join(b"\0" + data[pos + y * row:pos + (y + 1) * row] for y in range(h))

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    dst.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b""))


WINDOW_PARTS = {"window", "window-header", "titlebar"}


def window_looks(rules, errors):
    looks = {}
    for mode in ("dark", "light"):
        try:
            variables = css.root_vars(rules, mode)
            theme = theme_vars(variables, [])
            look, _ = window.compute(rules, variables, theme, mode)
            looks[mode] = window.preview_vars(look, theme)
        except Exception as e:
            errors.append(("style.css", getattr(e, "line", 0), f"okno: {e}"))
    return looks


def styles_window(sel):
    last = sel.parts[-1]
    return last.tag in WINDOW_PARTS or any(c in WINDOW_PARTS for c in last.classes)


def preview_css(rules):
    ua, user = [], []
    for rule in rules:
        selectors = [s for s in rule.selectors if not styles_window(s)]
        if not selectors:
            continue
        sels = ", ".join(selector_text(s) for s in selectors)
        decls = "; ".join(f"{d.name}: {d.value}{' !important' if d.important else ''}" for d in rule.declarations)
        (ua if rule.origin == 0 else user).append(f"{sels} {{ {decls} }}")
    return "@layer ua {\n" + "\n".join(ua) + "\n}\n" + "\n".join(user)


def selector_text(sel):
    out = []
    for i, part in enumerate(sel.parts):
        if i:
            out.append(" > " if sel.combinators[i - 1] == ">" else " ")
        s = ""
        if part.root:
            s += ":root"
        elif part.tag == "html":
            s += "html"
        elif part.tag and part.tag != "*":
            s += "k-" + part.tag
        elif part.tag == "*":
            s += "*"
        s += "".join("#" + i for i in part.ids) + "".join("." + c for c in part.classes)
        for p in part.pseudos:
            s += "[data-checked]" if p == "checked" else ":" + p
        out.append(s or "*")
    return "".join(out)


@dataclass
class State:
    screen: tuple = (1280, 800)
    workspace: int = 0
    workspaces: int = 4
    open: list = field(default_factory=list)
    windows: list = field(default_factory=list)
    toasts: list = field(default_factory=list)
    log: list = field(default_factory=list)
    dark: bool = True
    accent: str | None = None
    wallpaper: str = "night: 7"
    files: dict = field(default_factory=dict)
    apps: list = field(default_factory=list)
    started: float = field(default_factory=time.monotonic)
    next_id: int = 1

    def add_window(self, title, app="terminal"):
        for w in self.windows:
            w["focused"] = False
        self.windows.append({"id": self.next_id, "title": title, "focused": True, "minimized": False, "workspace": self.workspace, "app": app})
        self.next_id += 1

    def launch(self, target):
        app = next((a for a in self.apps if a["id"] == target), None)
        self.add_window(app["name"] if app else target, app["id"] if app else target)


class Preview:
    def __init__(self):
        self.state = State()
        self.state.apps = load_apps()
        self.doc = None
        self.g = {}
        self.handlers = {}
        self.timers = []
        self.events = {}
        self.errors = []
        self.css = ""
        self.suppress = None
        self.fit = "fill"
        self.dock_attrs = {}
        self.looks = {}

    def error(self, where, exc):
        tb = traceback.extract_tb(exc.__traceback__)
        line = next((f.lineno for f in reversed(tb) if f.filename in ("logic.py", "<markup>")), 0)
        source = "logic.py" if any(f.filename == "logic.py" for f in tb) else "desktop.html"
        message = f"{where}: {type(exc).__name__}: {exc}"
        if (source, line, message) not in self.errors:
            self.errors.append((source, line, message))

    def load(self, project, keep_state=True):
        self.errors = []
        old = self.state
        self.state = State(screen=old.screen, apps=old.apps)
        if keep_state:
            self.state.windows = old.windows
            self.state.next_id = old.next_id
            self.state.workspace = old.workspace
        if not self.state.windows:
            self.state.add_window("Terminal")
        try:
            self.doc = markup.parse(project.html)
        except markup.MarkupError as e:
            self.doc = None
            self.errors.append(("desktop.html", e.line, str(e)))
            return
        attrs = self.doc.attrs
        self.state.workspaces = int(attrs.get("workspaces", 4))
        self.state.dark = attrs.get("dark", "true") not in ("false", "0", "nie")
        self.state.wallpaper = attrs.get("wallpaper", "night: 7")
        self.fit = attrs.get("fit", "fill")
        self.dock_attrs = next((l.attrs for l in self.doc.layers if l.tag == "dock"), {})
        try:
            rules = css.parse(UA_CSS, 0) + css.parse(project.css, 1, 1000)
        except css.CssError as e:
            self.errors.append(("style.css", e.line, str(e)))
            rules = css.parse(UA_CSS, 0)
        self.css = preview_css(rules)
        self.looks = window_looks(rules, self.errors)
        host = PreviewHost(self.state)
        module = module_for(host)
        sys.modules["kosix"] = module
        self.g = {"__name__": "logic", **{n: getattr(module, n) for n in module.__all__}}
        try:
            exec(compile(project.logic, "logic.py", "exec"), self.g)
        except Exception as e:
            self.error("logic.py", e)
            return
        self.timers = []
        self.events = {}
        for value in list(self.g.values()):
            if not callable(value):
                continue
            if getattr(value, "__kosix_every__", None):
                self.timers.append([value.__kosix_every__ / 1000, time.monotonic() + value.__kosix_every__ / 1000, value])
            for attr in ("__kosix_start__", "__kosix_windows__", "__kosix_super__"):
                if getattr(value, attr, False):
                    self.events[attr] = value
        if "__kosix_start__" in self.events:
            self.call(self.events["__kosix_start__"])

    def call(self, fn, *args):
        try:
            fn(*args)
        except Exception as e:
            self.error(getattr(fn, "__name__", "obsługa"), e)

    def eval(self, code, scope):
        try:
            return eval(compile(code, "<markup>", "eval"), self.g, dict(scope))
        except Exception as e:
            self.error(f"wyrażenie {code!r}", e)
            return None

    def run(self, code, scope):
        saved = {k: self.g[k] for k in scope if k in self.g}
        self.g.update(scope)
        try:
            exec(compile(code, "<markup>", "exec"), self.g)
        except Exception as e:
            self.error(f"zdarzenie {code!r}", e)
        finally:
            for k in scope:
                self.g.pop(k, None)
            self.g.update(saved)

    def tick(self):
        now = time.monotonic()
        for t in self.timers:
            if now >= t[1]:
                t[1] = now + t[0]
                self.call(t[2])
        self.state.toasts = [t for t in self.state.toasts if t["until"] > time.time()]

    def text(self, parts, scope):
        out = []
        for p in parts:
            if p[0] == "lit":
                out.append(p[1])
            else:
                v = self.eval(p[1], scope)
                try:
                    out.append(format(v, p[2]))
                except Exception:
                    out.append(str(v))
        return "".join(out)

    def handler(self, code, scope):
        key = f"h{len(self.handlers)}"
        self.handlers[key] = ("run", code, dict(scope))
        return key

    def render_node(self, node, scope, out):
        if node.kind == "for":
            target, iterable = node.attrs["each"].split(" in ", 1)
            items = self.eval(iterable, scope)
            try:
                items = list(items or [])
            except TypeError:
                items = []
            for item in items:
                inner = dict(scope)
                inner[target.strip()] = item
                for c in node.children:
                    self.render_node(c, inner, out)
            return
        if node.tag == "#text":
            out.append(html.escape(self.text(node.parts, scope)))
            return
        a = node.attrs
        if "if" in a and not self.eval(a["if"], scope):
            return
        tag = "k-" + node.tag
        attrs = []
        if node.id:
            attrs.append(f'id="{html.escape(node.id)}"')
        if node.classes:
            attrs.append(f'class="{html.escape(" ".join(node.classes))}"')
        if "style" in a:
            attrs.append(f'style="{html.escape(a["style"])}"')
        if "checked" in a and self.eval(a["checked"], scope):
            attrs.append("data-checked")
        if "onclick" in a:
            attrs.append(f'data-click="{self.handler(a["onclick"], scope)}"')
        if "onrightclick" in a:
            attrs.append(f'data-rclick="{self.handler(a["onrightclick"], scope)}"')
        if "tooltip" in a:
            attrs.append(f'data-tip="{html.escape(self.text(markup.text_parts(a["tooltip"], node.line), scope))}"')
        inner = ""
        kind = node.kind
        if kind == "text":
            inner = html.escape(self.text(node.parts, scope))
        elif kind == "icon":
            name = a["name"]
            if "{" in name:
                name = self.text(markup.text_parts(name, node.line), scope)
            inner = svg(name) if name in ICON_NAMES else ""
        elif kind == "image":
            local = REPO / "rootfs" / a["src"].lstrip("/")
            inner = f'<img src="{local.as_uri()}">' if local.exists() else ""
        elif kind in ("toggle", "slider", "input"):
            var = a["bind"]
            value = self.g.get(var)
            key = f"v{len(self.handlers)}"
            self.handlers[key] = ("bind", var, a.get("onchange"), a.get("onsubmit"), dict(scope))
            attrs.append(f'data-bind="{key}"')
            if kind == "toggle":
                if value:
                    attrs.append("data-on")
                inner = "<k-knob></k-knob>"
            elif kind == "slider":
                lo, hi = int(a.get("min", 0)), int(a.get("max", 100))
                pct = 0 if hi == lo else max(0, min(100, (int(value or 0) - lo) * 100 / (hi - lo)))
                attrs.append(f'data-min="{lo}" data-max="{hi}"')
                inner = f'<k-track><k-fill style="width:{pct:.1f}%"></k-fill></k-track><k-thumb style="left:{pct:.1f}%"></k-thumb>'
            else:
                inner = f'<input value="{html.escape(str(value if value is not None else ""))}" placeholder="{html.escape(a.get("placeholder", ""))}">'
        elif kind == "progress":
            v = self.eval(a["value"], scope) or 0
            hi = int(a.get("max", 100)) or 1
            pct = max(0, min(100, float(v) * 100 / hi))
            inner = f'<k-fill style="width:{pct:.1f}%"></k-fill>'
        children = []
        for c in node.children:
            self.render_node(c, scope, children)
        out.append(f"<{tag} {' '.join(attrs)}>{inner}{''.join(children)}</{tag}>")

    def app_tile(self, app, extra=""):
        return f'<k-tile style="--tile-color:{html.escape(app["color"])}" {extra}>{svg(app["icon"], "white")}</k-tile>'

    def render_dock(self, node):
        a = node.attrs
        attrs = [f'class="{html.escape(" ".join(node.classes))}"'] if node.classes else []
        if node.id:
            attrs.append(f'id="{html.escape(node.id)}"')
        pinned_ids = a.get("apps", "").split()
        apps = [x for x in self.state.apps if x["id"] in pinned_ids] if pinned_ids else [x for x in self.state.apps if x["pinned"]]
        running = {}
        for w in self.state.windows:
            running.setdefault(w.get("app"), []).append(w)
        tiles = []
        known = {x["id"] for x in apps}
        extra_apps = [x for x in self.state.apps if x["id"] in running and x["id"] not in known]
        for app in apps + extra_apps:
            wins = running.get(app["id"], [])
            dots = "".join("<k-dot></k-dot>" for _ in wins[:3])
            focused = " data-focused" if any(w["focused"] for w in wins) else ""
            tiles.append(f'<k-slot data-app="{app["id"]}" data-tip="{html.escape(app["name"])}"{focused}>{self.app_tile(app)}<k-dots>{dots}</k-dots></k-slot>')
        if a.get("launcher", "true") in ("true", "1"):
            tiles.append(f'<k-slot data-launcher data-tip="Aplikacje"><k-tile class="launcher-tile">{svg("apps")}</k-tile></k-slot>')
        tile = int(a.get("tile", 48))
        magnify = int(a.get("magnify", 22))
        edge = a.get("edge", "bottom")
        return (f'<k-dock {" ".join(attrs)} data-edge="{edge}" style="--tile:{tile}px;--magnify:{magnify}" '
                f'data-magnify="{magnify}">{"".join(tiles)}</k-dock>')

    def render_launcher(self):
        if "launcher" not in self.state.open:
            return ""
        apps = "".join(
            f'<k-app data-app="{a["id"]}">{self.app_tile(a)}<span>{html.escape(a["name"])}</span></k-app>' for a in self.state.apps
        )
        return f'<k-launcher-view><k-search>Szukaj aplikacji…</k-search><k-grid>{apps}</k-grid></k-launcher-view>'

    def render_toasts(self, node):
        items = []
        for t in self.state.toasts:
            icon = t["icon"] if t["icon"] in ICON_NAMES else "info"
            items.append(f'<k-toast><k-toast-icon>{svg(icon)}</k-toast-icon><div><b>{html.escape(t["title"])}</b><p>{html.escape(t["body"])}</p></div></k-toast>')
        return f'<k-toasts>{"".join(items)}</k-toasts>'

    def render_windows(self):
        look = self.looks.get("dark" if self.state.dark else "light", {})
        style = "".join(f"{k}:{v};" for k, v in look.items())
        out = [f"<style>k-windows {{{style}}}</style>"]
        visible = [w for w in self.state.windows if w["workspace"] == self.state.workspace and not w["minimized"]]
        sw, sh = self.state.screen
        ww = max(320, min(1100, sw * 3 // 5))
        wh = max(200, min(700, sh * 3 // 5)) + window.TITLE_H
        ax, ay, aw, ah = 8, 41, sw - 16, sh - 49
        for i, w in enumerate(visible):
            focused = " data-focused" if w["focused"] else ""
            step = i // 2 % 4
            x = ax + aw // 10 + step * 40 if i % 2 == 0 else ax + aw - ww - aw // 14 - step * 40
            y = ay + ah // 9 + (i % 2) * ah // 7 + step * 34
            out.append(
                f'<k-window data-win="{w["id"]}" style="left:{x}px;top:{y}px;width:{ww}px;height:{wh}px"{focused}><k-titlebar><k-lights><i></i><i></i><i></i></k-lights>'
                f'<span>{html.escape(w["title"])}</span></k-titlebar><k-body></k-body></k-window>'
            )
        return "".join(out)

    def render(self):
        self.handlers = {}
        if self.doc is None:
            return '<k-desktop><k-error>Popraw błąd w desktop.html</k-error></k-desktop>'
        layers = []
        for node in self.doc.layers:
            if node.tag == "dock":
                layers.append(self.render_dock(node))
            elif node.tag == "launcher":
                layers.append(self.render_launcher())
            elif node.tag == "toasts":
                layers.append(self.render_toasts(node))
            elif node.tag == "popup":
                if node.id in self.state.open:
                    out = []
                    self.render_node(node, {}, out)
                    layers.append(out[0].replace("<k-popup ", f'<k-popup data-popup="{html.escape(node.id)}" ', 1) if out else "")
            else:
                self.render_node(node, {}, layers)
        return f'<k-windows>{self.render_windows()}</k-windows><k-desktop>{"".join(layers)}</k-desktop>'

    def wallpaper(self):
        return wallpaper_image(self.state.wallpaper, self.fit, self.state.screen)

    def autoclose(self, inside):
        self.suppress = None
        for name in list(self.state.open):
            node = next((l for l in self.doc.layers if l.tag == "popup" and l.id == name), None) if self.doc else None
            autoclose = node is None or node.attrs.get("autoclose", "true") in ("true", "1", "tak")
            if name == "launcher":
                autoclose = "launcher" not in inside
            if autoclose and name not in inside:
                self.state.open.remove(name)
                self.suppress = name

    def press(self, inside, key=None):
        self.autoclose(inside)
        self.click(key)

    def click(self, key):
        entry = self.handlers.get(key)
        if not entry or entry[0] != "run":
            return
        before = list(self.state.open)
        self.run(entry[1], entry[2])
        if self.suppress and self.suppress in self.state.open and self.suppress not in before:
            self.state.open.remove(self.suppress)

    def set_value(self, key, value, submit=False):
        entry = self.handlers.get(key)
        if not entry or entry[0] != "bind":
            return
        _, var, onchange, onsubmit, scope = entry
        self.g[var] = value
        if onchange:
            self.run(onchange, scope)
        if submit and onsubmit:
            self.run(onsubmit, scope)

    def dock_click(self, app_id):
        wins = [w for w in self.state.windows if w.get("app") == app_id]
        if not wins:
            self.state.launch(app_id)
            self.windows_changed()
            return
        focused = next((w for w in wins if w["focused"]), None)
        target = wins[0] if focused is None else focused
        if focused and len(wins) == 1:
            focused["minimized"], focused["focused"] = True, False
        else:
            for w in self.state.windows:
                w["focused"] = w is target
            target["minimized"] = False
            self.state.workspace = target["workspace"]
        self.windows_changed()

    def window_click(self, win_id):
        for w in self.state.windows:
            w["focused"] = w["id"] == win_id
        self.windows_changed()

    def windows_changed(self):
        if "__kosix_windows__" in self.events:
            self.call(self.events["__kosix_windows__"])

    def super_key(self):
        if "__kosix_super__" in self.events:
            self.call(self.events["__kosix_super__"])
        elif any(l.tag == "launcher" for l in self.doc.layers):
            if "launcher" in self.state.open:
                self.state.open.remove("launcher")
            else:
                self.state.open.append("launcher")

    def escape(self):
        if self.state.open:
            self.state.open.pop()

    def key(self, combo):
        try:
            pressed = parse_key(combo)
        except ValueError:
            return
        for value in list(self.g.values()):
            key = getattr(value, "__kosix_bind__", None)
            if not key:
                continue
            try:
                if parse_key(key) == pressed:
                    self.call(value)
            except ValueError:
                pass

    def launch_app(self, app_id):
        self.state.launch(app_id)
        if "launcher" in self.state.open:
            self.state.open.remove("launcher")
        self.windows_changed()

    def handle(self, e):
        kind = e.get("type")
        inside = e.get("inside")
        if inside is not None and kind not in ("press", "value"):
            self.autoclose(inside)
        if kind == "press":
            self.press(inside or [], e.get("key"))
        elif kind == "value":
            if inside is not None:
                self.autoclose(inside)
            self.set_value(e["key"], e["value"], e.get("submit", False))
        elif kind == "dock":
            self.dock_click(e["app"])
        elif kind == "launch":
            self.launch_app(e["app"])
        elif kind == "launcher":
            if self.suppress != "launcher":
                self.state.open.append("launcher")
        elif kind == "window":
            self.window_click(e["id"])
        elif kind == "escape":
            self.escape()
        elif kind == "super":
            self.super_key()
        elif kind == "key":
            self.key(e["combo"])
