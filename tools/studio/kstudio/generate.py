import json
import re
from dataclasses import dataclass, field
from pathlib import Path

from . import css, markup, pylogic, styles, window

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
UA_CSS = (HERE / "ua.css").read_text(encoding="utf-8")
STATES = [set(), {"hover"}, {"hover", "active"}, {"checked"}, {"checked", "hover"}]
THEME_COLORS = ["background", "surface", "surface-alt", "glass", "border", "hover", "pressed", "text", "text-dim", "accent", "on-accent", "danger", "shadow"]
THEME_SIZES = ["radius", "radius-small", "font", "font-small", "font-title", "blur"]


class BuildError(Exception):
    def __init__(self, file, line, message):
        super().__init__(f"{file}:{line}: {message}")
        self.file = file
        self.line = line
        self.message = message


@dataclass
class Project:
    path: Path
    name: str
    id: str
    autostart: bool
    license: str
    html: str
    css: str
    logic: str

    @staticmethod
    def load(path):
        path = Path(path)
        meta = json.loads((path / "project.json").read_text(encoding="utf-8")) if (path / "project.json").exists() else {}
        name = meta.get("name", path.name)
        return Project(
            path=path,
            name=name,
            id=meta.get("id", slug(name)),
            autostart=bool(meta.get("autostart", False)),
            license=meta.get("license", "GPL-3.0-only"),
            html=(path / "desktop.html").read_text(encoding="utf-8"),
            css=(path / "style.css").read_text(encoding="utf-8") if (path / "style.css").exists() else "",
            logic=(path / "logic.py").read_text(encoding="utf-8") if (path / "logic.py").exists() else "from kosix import *\n",
        )

    def save(self):
        self.path.mkdir(parents=True, exist_ok=True)
        meta = {"name": self.name, "id": self.id, "autostart": self.autostart, "license": self.license}
        (self.path / "project.json").write_text(json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        (self.path / "desktop.html").write_text(self.html, encoding="utf-8")
        (self.path / "style.css").write_text(self.css, encoding="utf-8")
        (self.path / "logic.py").write_text(self.logic, encoding="utf-8")


def slug(name):
    s = re.sub(r"[^a-z0-9]+", "-", name.lower().translate(str.maketrans("ąćęłńóśźż", "acelnoszz"))).strip("-")
    return s or "desktop"


@dataclass
class Sheet:
    rules: list
    warnings: list = field(default_factory=list)

    @staticmethod
    def load(user_css):
        try:
            ua = css.parse(UA_CSS, origin=0)
        except css.CssError as e:
            raise BuildError("ua.css", e.line, str(e))
        try:
            user = css.parse(user_css, origin=1, order_start=len(ua))
        except css.CssError as e:
            raise BuildError("style.css", e.line, str(e))
        return Sheet(ua + user)


def theme_vars(variables, warnings):
    r = styles.Resolver(variables, 14, warnings)
    out = {}
    for name in THEME_COLORS:
        v = variables.get("--" + name)
        c = css.parse_color(css.substitute(v, variables)) if v else None
        if c is None:
            raise BuildError("style.css", 0, f"--{name}: niepoprawny kolor {v!r}")
        out[name] = c
    for name in THEME_SIZES:
        v = css.substitute(variables.get("--" + name, "0px"), variables)
        out[name] = r.px(v, 14)
    out["animations"] = css.substitute(variables.get("--animations", "1"), variables).strip() not in ("0", "false")
    out["buttons-right"] = css.substitute(variables.get("--buttons-right", "0"), variables).strip() in ("1", "true")
    ind = css.parse_color(css.substitute(variables.get("--dock-indicator", "#c4a8ff"), variables))
    out["dock-indicator"] = ind
    return out


def rust_theme(t):
    parts = []
    for name in THEME_COLORS:
        parts.append(f"{name.replace('-', '_')}: Some({styles.rust_color(t[name])})")
    for name in THEME_SIZES:
        parts.append(f"{name.replace('-', '_')}: Some({t[name]})")
    parts.append(f"animations: Some({'true' if t['animations'] else 'false'})")
    parts.append(f"buttons_right: Some({'true' if t['buttons-right'] else 'false'})")
    return "ThemeVars {\n            " + ",\n            ".join(parts) + ",\n        }"


def icon_variant(name):
    return "Icon::" + "".join(p.capitalize() for p in name.split("-"))


class Compiler:
    def __init__(self, project):
        self.project = project
        self.warnings = []
        try:
            self.doc = markup.parse(project.html)
        except markup.MarkupError as e:
            raise BuildError("desktop.html", e.line, str(e))
        self.sheet = Sheet.load(project.css)
        try:
            self.program = pylogic.Program(project.logic)
        except pylogic.LogicError as e:
            raise BuildError(e.source, e.line, str(e))
        self.vars = {}
        self.themes = {}
        for mode in ("dark", "light"):
            try:
                self.vars[mode] = css.root_vars(self.sheet.rules, mode)
                self.themes[mode] = theme_vars(self.vars[mode], self.warnings)
            except css.CssError as e:
                raise BuildError("style.css", e.line, str(e))
        self.table = [(styles.DEFAULT, styles.DEFAULT)]
        self.index = {(styles.DEFAULT, styles.DEFAULT): 0}
        self.root_el = css.Element("html", root=True)
        self.desktop_el = css.Element("desktop", parent=self.root_el)

    def style_index(self, pair):
        if pair not in self.index:
            self.index[pair] = len(self.table)
            self.table.append(pair)
        return self.index[pair]

    def computed(self, node, el, parent_font, mode):
        rules = self.sheet.rules
        variables = self.vars[mode]
        warns = []
        resolver = styles.Resolver(variables, self.themes[mode]["font"], warns)
        inline = []
        if "style" in node.attrs:
            try:
                inline = css.parse(f"x{{{node.attrs['style']}}}", origin=2)[0].declarations
            except css.CssError as e:
                raise BuildError("desktop.html", node.line, f"style: {e}")
        out = []
        font = parent_font
        for i, states in enumerate(STATES):
            decls = css.cascade(rules, el, states, mode)
            for d in inline:
                decls[d.name] = d
            c, f = styles.compute(decls, resolver, parent_font)
            if i == 0:
                font = f
            out.append(c)
        for line, msg in warns:
            entry = ("style.css", line, msg)
            if entry not in self.warnings:
                self.warnings.append(entry)
        return out, font

    def node_styles(self, node, el, fonts):
        dark, fd = self.computed(node, el, fonts[0], "dark")
        light, fl = self.computed(node, el, fonts[1], "light")
        return [self.style_index((d, l)) for d, l in zip(dark, light)], (fd, fl)

    def expr(self, code, loop_vars, line):
        try:
            return self.program.add_expr(code, loop_vars, line)
        except pylogic.LogicError as e:
            raise BuildError(e.source, e.line or line, str(e))

    def handler(self, code, loop_vars, line):
        try:
            return self.program.add_markup_handler(code, loop_vars, line)
        except pylogic.LogicError as e:
            raise BuildError(e.source, e.line or line, str(e))

    def parts(self, parts, loop_vars, line):
        out = []
        for p in parts:
            if p[0] == "lit":
                out.append(f"Part::Lit({pylogic.rust_escape(p[1])})")
            else:
                out.append(f"Part::Expr({self.expr(p[1], loop_vars, line)}, {pylogic.rust_escape(p[2])})")
        return "&[" + ", ".join(out) + "]"

    def var(self, node):
        try:
            return self.program.var_index(node.attrs["bind"], node.line)
        except pylogic.LogicError as e:
            raise BuildError(e.source, e.line, str(e))

    def build(self, node, parent_el, fonts, loop_vars, depth):
        pad = "    " * depth
        if node.kind == "for":
            target, iterable = node.attrs["each"].split(" in ", 1)
            target = target.strip()
            expr = self.expr(iterable, loop_vars, node.line)
            children = [self.build(c, parent_el, fonts, loop_vars + [target], depth + 1) for c in node.children]
            return self.chain(f"Node::new(Kind::Each({expr}), [0; 5])", children, [], pad)
        if node.tag == "#text":
            return f"Node::new(Kind::Text({self.parts(node.parts, loop_vars, node.line)}), [0; 5])"
        el = css.Element(node.tag, node.id, node.classes, parent_el)
        indices, child_fonts = self.node_styles(node, el, fonts)
        a = node.attrs
        kind = node.kind
        if kind == "box":
            k = "Kind::Box"
        elif kind == "text":
            k = f"Kind::Text({self.parts(node.parts, loop_vars, node.line)})"
        elif kind == "icon":
            name = a["name"]
            if "{" in name:
                parts = markup.text_parts(name, node.line)
                if len(parts) != 1 or parts[0][0] != "expr":
                    raise BuildError("desktop.html", node.line, "dynamiczna nazwa ikony musi być jednym wyrażeniem {…}")
                k = f"Kind::Icon(IconSrc::Expr({self.expr(parts[0][1], loop_vars, node.line)}))"
            else:
                k = f"Kind::Icon(IconSrc::Named({icon_variant(name)}))"
        elif kind == "image":
            k = f"Kind::Image({pylogic.rust_escape(a['src'])})"
        elif kind == "toggle":
            k = f"Kind::Toggle({self.var(node)})"
        elif kind == "slider":
            k = f"Kind::Slider {{ var: {self.var(node)}, min: {int(a.get('min', 0))}, max: {int(a.get('max', 100))} }}"
        elif kind == "progress":
            k = f"Kind::Progress {{ value: {self.expr(a['value'], loop_vars, node.line)}, max: {int(a.get('max', 100))} }}"
        elif kind == "input":
            submit = f"Some({self.handler(a['onsubmit'], loop_vars, node.line)})" if "onsubmit" in a else "None"
            k = f"Kind::Input {{ var: {self.var(node)}, placeholder: {pylogic.rust_escape(a.get('placeholder', ''))}, submit: {submit} }}"
        else:
            raise BuildError("desktop.html", node.line, f"nieobsługiwany element {node.tag}")
        calls = []
        if "onclick" in a:
            calls.append(f".on_click({self.handler(a['onclick'], loop_vars, node.line)})")
        if "onchange" in a:
            calls.append(f".on_change({self.handler(a['onchange'], loop_vars, node.line)})")
        if "onrightclick" in a:
            calls.append(f".on_right_click({self.handler(a['onrightclick'], loop_vars, node.line)})")
        if "if" in a:
            calls.append(f".show_if({self.expr(a['if'], loop_vars, node.line)})")
        if "checked" in a:
            calls.append(f".checked_if({self.expr(a['checked'], loop_vars, node.line)})")
        if "tooltip" in a:
            calls.append(f".tooltip({self.parts(markup.text_parts(a['tooltip'], node.line), loop_vars, node.line)})")
        if any(css.uses_ancestor_states(self.sheet.rules, el, m) for m in ("dark", "light")):
            calls.append(".follow_parent()")
        children = [self.build(c, el, child_fonts, loop_vars, depth + 1) for c in node.children] if kind == "box" else []
        return self.chain(f"Node::new({k}, [{', '.join(map(str, indices))}])", children, calls, pad)

    def chain(self, head, children, calls, pad):
        if not children and not calls:
            return head
        lines = [head]
        for c in children:
            lines.append(f"{pad}    .child({c})")
        for call in calls:
            lines.append(f"{pad}    {call}")
        return "\n".join(lines)

    def layer(self, node):
        a = node.attrs
        fonts = (self.themes["dark"]["font"], self.themes["light"]["font"])
        code = self.build(node, self.desktop_el, fonts, [], 3)
        tag = node.tag
        reserve = a.get("reserve", "true" if tag == "panel" else "false") in ("true", "1", "tak")
        if tag == "dock":
            pinned = ", ".join(pylogic.rust_escape(x) for x in a.get("apps", "").split())
            ind = self.themes["dark"]["dock-indicator"]
            kind = (
                "LayerKind::Dock(DockSpec { "
                f"edge: {pylogic.rust_escape(a.get('edge', 'bottom'))}, tile: {int(a.get('tile', 48))}, magnify: {int(a.get('magnify', 22))}, "
                f"margin: {int(a.get('margin', 10))}, autohide: {str(a.get('autohide', 'false') in ('true', '1')).lower()}, "
                f"launcher: {str(a.get('launcher', 'true') in ('true', '1')).lower()}, indicator: Some({styles.rust_color(ind)}), pinned: &[{pinned}] }})"
            )
            reserve = False
        elif tag == "launcher":
            kind = "LayerKind::Launcher"
        elif tag == "toasts":
            kind = "LayerKind::Toasts"
        elif tag == "popup":
            autoclose = a.get("autoclose", "true") in ("true", "1", "tak")
            kind = f"LayerKind::Popup {{ name: {pylogic.rust_escape(node.id)}, autoclose: {str(autoclose).lower()} }}"
        else:
            kind = "LayerKind::Static"
        return f"        Layer {{\n            node: {code},\n            kind: {kind},\n            reserve: {str(reserve).lower()},\n        }}"

    def window_look(self, mode):
        look, warns = window.compute(self.sheet.rules, self.vars[mode], self.themes[mode], mode)
        for line, msg in warns:
            entry = ("style.css", line, msg)
            if entry not in self.warnings:
                self.warnings.append(entry)
        return window.rust(look)

    def view(self):
        layers = [self.layer(n) for n in self.doc.layers]
        d = self.doc.attrs
        p = self.program
        events = p.events
        opt = lambda v: f"Some({v})" if v is not None else "None"
        timers = ", ".join(f"({ms}, {h})" for ms, h in events["timers"])
        binds = ", ".join(f"({mods}, 0x{usage:02X}, {h})" for mods, usage, h, _ in events["binds"])
        dark_table = [styles.rust_style(d_) for d_, _ in self.table]
        light_table = [styles.rust_style(l_) for _, l_ in self.table]
        same = dark_table == light_table
        lines = [
            "use sys_studio::prelude::*;",
            "",
            f"static STYLES_DARK: [Style; {len(dark_table)}] = [",
            *[f"    {s}," for s in dark_table],
            "];",
            "",
        ]
        if not same:
            lines += [f"static STYLES_LIGHT: [Style; {len(light_table)}] = [", *[f"    {s}," for s in light_table], "];", ""]
        wallpaper = d.get("wallpaper", "night: 7")
        lines += [
            "pub fn spec() -> Spec {",
            "    Spec {",
            f"        name: {pylogic.rust_escape(self.project.name)},",
            f"        wallpaper: {pylogic.rust_escape(wallpaper)},",
            f"        fit: {pylogic.rust_escape(d.get('fit', 'fill'))},",
            f"        dark: {str(d.get('dark', 'true') not in ('false', '0', 'nie')).lower()},",
            f"        workspaces: {int(d.get('workspaces', 4))},",
            f"        utc_offset_min: {int(d.get('utc-offset', 60))},",
            f"        theme: [{rust_theme(self.themes['dark'])}, {rust_theme(self.themes['light'])}],",
            f"        window: [{self.window_look('dark')}, {self.window_look('light')}],",
            f"        styles: [&STYLES_DARK, {'&[]' if same else '&STYLES_LIGHT'}],",
            "        layers: vec![",
            *[l + "," for l in layers],
            "        ],",
            "        events: Events {",
            f"            start: {opt(events['start'])},",
            f"            windows: {opt(events['windows'])},",
            f"            super_key: {opt(events['super_key'])},",
            f"            timers: &[{timers}],",
            f"            binds: &[{binds}],",
            "        },",
            "    }",
            "}",
        ]
        return "\n".join(lines) + "\n"


def compile_project(project):
    c = Compiler(project)
    view = c.view()
    logic = c.program.rust()
    crate = project.id.replace("-", "_")
    cargo = (
        "[package]\n"
        f'name = "{crate}"\n'
        'version = "0.1.0"\n'
        'edition = "2024"\n'
        f'license = "{project.license}"\n\n'
        "[dependencies]\n"
        'rt = { path = "../../rt" }\n'
        'sys-studio = { path = "../../sys/studio" }\n'
    )
    main = (
        "#![no_std]\n#![no_main]\n\nextern crate alloc;\n\nmod logic;\nmod view;\n\nrt::entry!(main);\n\n"
        "fn main() {\n    sys_studio::shell::start(view::spec(), logic::Logic::new());\n}\n"
    )
    header = f"// Wygenerowane przez KosixOS Studio z projektu {project.path.name}/ — zmiany wprowadzaj w projekcie.\n\n"
    files = {
        "Cargo.toml": cargo,
        "src/main.rs": header + main,
        "src/view.rs": header + view,
        "src/logic.rs": header + logic,
    }
    return files, c.warnings


def install(project, repo=REPO):
    files, warnings = compile_project(project)
    target = repo / "userspace" / "de" / project.id
    for rel, text in files.items():
        p = target / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")
    register_member(repo, f"de/{project.id}")
    set_session(repo, project)
    return target, warnings


def register_member(repo, member):
    cargo = repo / "userspace" / "Cargo.toml"
    text = cargo.read_text(encoding="utf-8")
    for key in ("members", "default-members"):
        m = re.search(rf"^{key}\s*=\s*\[(.*?)\]", text, re.S | re.M)
        if not m:
            continue
        members = re.findall(r'"([^"]+)"', m.group(1))
        if member in members:
            continue
        members.append(member)
        new = f"{key} = [" + ", ".join(f'"{x}"' for x in members) + "]"
        text = text[: m.start()] + new + text[m.end():]
    cargo.write_text(text, encoding="utf-8")


def set_session(repo, project):
    session = repo / "rootfs" / "etc" / "sys" / "session"
    binary = f"/usr/bin/{project.id}"
    lines = []
    if session.exists():
        lines = [l for l in session.read_text(encoding="utf-8").splitlines() if l.strip() and l.strip() != binary]
    lines = [l for l in lines if not l.startswith("/usr/bin/") or not (repo / "userspace" / "de" / l.split("/")[-1]).exists()]
    if project.autostart:
        lines.append(binary)
    session.parent.mkdir(parents=True, exist_ok=True)
    session.write_text("".join(l + "\n" for l in lines), encoding="utf-8")
