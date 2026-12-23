import json
import re
import shutil
import sys
from pathlib import Path

from PySide6.QtCore import QObject, QProcess, QRect, QSize, Qt, QTimer, QUrl, Signal, Slot
from PySide6.QtGui import QAction, QColor, QFont, QKeySequence, QPainter, QSyntaxHighlighter, QTextCharFormat, QTextCursor, QTextFormat
from PySide6.QtWebChannel import QWebChannel
from PySide6.QtWebEngineCore import QWebEngineSettings
from PySide6.QtWebEngineWidgets import QWebEngineView
from PySide6.QtWidgets import (
    QApplication, QCheckBox, QComboBox, QDockWidget, QFileDialog, QFormLayout, QInputDialog, QLabel, QLineEdit,
    QListWidget, QListWidgetItem, QMainWindow, QMessageBox, QPlainTextEdit, QSplitter, QTabWidget, QTextBrowser,
    QTextEdit, QToolBar, QWidget,
)

from . import api, markup
from .generate import ARCHIVE, REPO, BuildError, Project, compile_project, install, slug
from .icons import NAMES as ICON_NAMES
from .preview import FONTS, Preview

HERE = Path(__file__).resolve().parent
TEMPLATE = ARCHIVE / "desktops" / "aurora"
RESOLUTIONS = [(1280, 800), (1366, 768), (1440, 900), (1600, 900), (1920, 1080), (1024, 768)]

PALETTE = {
    "keyword": "#c792ea",
    "string": "#c3e88d",
    "number": "#f78c6c",
    "comment": "#697098",
    "tag": "#82aaff",
    "attr": "#ffcb6b",
    "func": "#82aaff",
    "property": "#89ddff",
    "deco": "#ff9cac",
}

SNIPPETS = {
    "desktop.html": {
        "Panel z zegarem": '<panel id="bar">\n  <workspaces labels="true"/>\n  <spacer/>\n  <clock format="%H:%M"/>\n</panel>\n',
        "Widżet": '<widget id="card">\n  <text class="title">Tytuł</text>\n  <text>{wartosc}</text>\n</widget>\n',
        "Popup": '<popup id="menu">\n  <button onclick="hide(\'menu\')"><icon name="close"/><text>Zamknij</text></button>\n</popup>\n',
        "Przycisk": '<button onclick="notify(\'Cześć\')"><icon name="star"/><text>Kliknij</text></button>\n',
        "Pętla for": '<for each="item in items">\n  <text>{item}</text>\n</for>\n',
        "Przełącznik": '<row><text>Opcja</text><spacer/><toggle bind="opcja" onchange="notify(str(opcja))"/></row>\n',
        "Suwak": '<slider bind="wartosc" min="0" max="100"/>\n',
        "Pasek postępu": '<progress value="procent" max="100"/>\n',
        "Pole tekstowe": '<input bind="tekst" placeholder="Wpisz…" onsubmit="dodaj()"/>\n',
        "Dock": '<dock tile="48" magnify="22" edge="bottom"/>\n',
        "Launcher i powiadomienia": "<launcher/>\n<toasts/>\n",
    },
    "style.css": {
        "Szkło": "#id {\n  background: var(--glass);\n  backdrop-filter: blur(var(--blur));\n  border: 1px solid var(--border);\n  border-radius: var(--radius);\n  box-shadow: 0 8px 24px var(--shadow);\n}\n",
        "Gradient": "#id {\n  background: linear-gradient(180deg, #3b1d6e, #120b24);\n}\n",
        "Hover i checked": "button:hover {\n  background: var(--hover);\n}\n\nbutton:checked {\n  background: var(--accent);\n  color: var(--on-accent);\n}\n",
        "Wyśrodkowany pasek": "#bar {\n  top: 8px;\n  left: 0;\n  right: 0;\n  margin: 0 auto;\n  width: 900px;\n  height: 40px;\n}\n",
        "Motyw jasny": ":root.light {\n  --glass: rgba(255, 255, 255, 0.8);\n  --text: #1e1830;\n}\n",
    },
    "logic.py": {
        "Przy starcie": "@on_start\ndef start():\n    notify(\"Witaj\", \"Środowisko gotowe\")\n",
        "Cyklicznie": "@every(1000)\ndef tick():\n    global licznik\n    licznik += 1\n",
        "Skrót klawiszowy": "@bind(\"LOGO+T\")\ndef terminal():\n    launch(\"terminal\")\n",
        "Zmiana okien": "@on_windows\ndef okna():\n    global liczba_okien\n    liczba_okien = len(windows())\n",
        "Klawisz Super": "@on_super\ndef super_key():\n    toggle(\"launcher\")\n",
    },
}


def fmt(color, bold=False, italic=False):
    f = QTextCharFormat()
    f.setForeground(QColor(color))
    if bold:
        f.setFontWeight(QFont.Weight.Bold)
    f.setFontItalic(italic)
    return f


class Highlighter(QSyntaxHighlighter):
    def __init__(self, document, language):
        super().__init__(document)
        self.rules = []
        self.block_comment = None
        p = PALETTE
        if language == "html":
            self.rules = [
                (r"</?[\w-]+|/?>", fmt(p["tag"])),
                (r"\b[\w-]+(?==)", fmt(p["attr"])),
                (r'"[^"]*"|\'[^\']*\'', fmt(p["string"])),
                (r"\{[^}\n]*\}", fmt(p["property"])),
            ]
            self.block_comment = (r"<!--", r"-->", fmt(p["comment"], italic=True))
        elif language == "css":
            self.rules = [
                (r"^[^{}:;]+(?=\{)|^[^{}:;]+,$", fmt(p["tag"])),
                (r"[\w-]+(?=\s*:[^:])", fmt(p["property"])),
                (r"--[\w-]+", fmt(p["attr"])),
                (r"#[0-9a-fA-F]{3,8}\b|\b\d+(\.\d+)?(px|%|ms|s|deg)?\b", fmt(p["number"])),
                (r"\b(var|rgba?|hsla?|linear-gradient|radial-gradient|blur)\b(?=\()", fmt(p["func"])),
                (r'"[^"]*"', fmt(p["string"])),
            ]
            self.block_comment = (r"/\*", r"\*/", fmt(p["comment"], italic=True))
        elif language == "python":
            keywords = "and as assert break continue def del elif else for from global if import in is lambda not or pass return while with True False None"
            self.rules = [
                (r"\b(" + "|".join(keywords.split()) + r")\b", fmt(p["keyword"], bold=True)),
                (r"\b(" + "|".join(api.API) + r")\b(?=\()", fmt(p["func"])),
                (r"@\w+", fmt(p["deco"])),
                (r"\b\d+(\.\d+)?\b", fmt(p["number"])),
                (r'[fr]?"[^"\n]*"|[fr]?\'[^\'\n]*\'', fmt(p["string"])),
                (r"#[^\n]*", fmt(p["comment"], italic=True)),
            ]
        elif language == "rust":
            keywords = "as break const continue else enum fn for if impl in let loop match mod move mut pub ref return self Self static struct trait true false type use where while"
            self.rules = [
                (r"\b(" + "|".join(keywords.split()) + r")\b", fmt(p["keyword"], bold=True)),
                (r"\b[A-Z]\w*", fmt(p["tag"])),
                (r"\b\d+(\.\d+)?\b", fmt(p["number"])),
                (r'"(\\.|[^"\\])*"', fmt(p["string"])),
                (r"//[^\n]*", fmt(p["comment"], italic=True)),
            ]
        self.rules = [(re.compile(r, re.M), f) for r, f in self.rules]

    def highlightBlock(self, text):
        for regex, f in self.rules:
            for m in regex.finditer(text):
                self.setFormat(m.start(), m.end() - m.start(), f)
        if not self.block_comment:
            return
        start_re, end_re, f = self.block_comment
        self.setCurrentBlockState(0)
        start = 0
        if self.previousBlockState() != 1:
            m = re.search(start_re, text)
            start = m.start() if m else -1
        while start >= 0:
            m = re.compile(end_re).search(text, start)
            if m:
                length = m.end() - start
                self.setFormat(start, length, f)
                n = re.compile(start_re).search(text, start + length)
                start = n.start() if n else -1
            else:
                self.setCurrentBlockState(1)
                self.setFormat(start, len(text) - start, f)
                break


class LineNumbers(QWidget):
    def __init__(self, editor):
        super().__init__(editor)
        self.editor = editor

    def sizeHint(self):
        return QSize(self.editor.gutter_width(), 0)

    def paintEvent(self, event):
        self.editor.paint_gutter(event)


class Editor(QPlainTextEdit):
    def __init__(self, language, read_only=False):
        super().__init__()
        self.indent = "    " if language == "python" else "  "
        font = QFont("JetBrains Mono")
        font.setStyleHint(QFont.StyleHint.Monospace)
        font.setPointSize(10)
        self.setFont(font)
        self.setLineWrapMode(QPlainTextEdit.LineWrapMode.NoWrap)
        self.setTabStopDistance(self.fontMetrics().horizontalAdvance(" ") * 4)
        self.setReadOnly(read_only)
        self.setStyleSheet("QPlainTextEdit { background: #1a1826; color: #e4e0f2; selection-background-color: #3d3466; border: none; }")
        self.highlighter = Highlighter(self.document(), language)
        self.gutter = LineNumbers(self)
        self.error_lines = set()
        self.blockCountChanged.connect(lambda _: self.setViewportMargins(self.gutter_width(), 0, 0, 0))
        self.updateRequest.connect(self.scroll_gutter)
        self.cursorPositionChanged.connect(self.mark_lines)
        self.setViewportMargins(self.gutter_width(), 0, 0, 0)

    def gutter_width(self):
        return 16 + self.fontMetrics().horizontalAdvance("9") * max(3, len(str(self.blockCount())))

    def scroll_gutter(self, rect, dy):
        if dy:
            self.gutter.scroll(0, dy)
        else:
            self.gutter.update(0, rect.y(), self.gutter.width(), rect.height())

    def resizeEvent(self, event):
        super().resizeEvent(event)
        r = self.contentsRect()
        self.gutter.setGeometry(QRect(r.left(), r.top(), self.gutter_width(), r.height()))

    def paint_gutter(self, event):
        painter = QPainter(self.gutter)
        painter.fillRect(event.rect(), QColor("#15131f"))
        block = self.firstVisibleBlock()
        top = round(self.blockBoundingGeometry(block).translated(self.contentOffset()).top())
        height = self.fontMetrics().height()
        while block.isValid() and top <= event.rect().bottom():
            number = block.blockNumber() + 1
            painter.setPen(QColor("#ff6b6b") if number in self.error_lines else QColor("#5a5675"))
            painter.drawText(0, top, self.gutter.width() - 8, height, Qt.AlignmentFlag.AlignRight, str(number))
            block = block.next()
            top += round(self.blockBoundingRect(block).height()) if block.isValid() else height

    def set_errors(self, lines):
        self.error_lines = set(lines)
        self.mark_lines()
        self.gutter.update()

    def mark_lines(self):
        selections = []
        current = QTextEdit.ExtraSelection()
        current.format.setBackground(QColor("#221f33"))
        current.format.setProperty(QTextFormat.Property.FullWidthSelection, True)
        current.cursor = self.textCursor()
        current.cursor.clearSelection()
        selections.append(current)
        for line in self.error_lines:
            block = self.document().findBlockByNumber(line - 1)
            if not block.isValid():
                continue
            sel = QTextEdit.ExtraSelection()
            sel.format.setUnderlineStyle(QTextCharFormat.UnderlineStyle.WaveUnderline)
            sel.format.setUnderlineColor(QColor("#ff6b6b"))
            sel.format.setProperty(QTextFormat.Property.FullWidthSelection, True)
            sel.format.setBackground(QColor("#3a1e28"))
            sel.cursor = QTextCursor(block)
            selections.append(sel)
        self.setExtraSelections(selections)

    def go_to(self, line):
        block = self.document().findBlockByNumber(max(0, line - 1))
        cursor = QTextCursor(block)
        self.setTextCursor(cursor)
        self.centerCursor()
        self.setFocus()

    def set_text_keep_scroll(self, text):
        if self.toPlainText() == text:
            return
        bar = self.verticalScrollBar().value()
        self.setPlainText(text)
        self.verticalScrollBar().setValue(bar)

    def keyPressEvent(self, event):
        if event.key() == Qt.Key.Key_Tab and not self.isReadOnly():
            self.insertPlainText(self.indent)
            return
        if event.key() in (Qt.Key.Key_Return, Qt.Key.Key_Enter) and not self.isReadOnly():
            line = self.textCursor().block().text()
            indent = re.match(r"\s*", line).group(0)
            if line.rstrip().endswith((":", "{", ">")) and not line.rstrip().endswith(("/>", "-->")) and not re.search(r"</[\w-]+>\s*$", line):
                indent += self.indent
            super().keyPressEvent(event)
            self.insertPlainText(indent)
            return
        super().keyPressEvent(event)


class Bridge(QObject):
    received = Signal(dict)
    loaded = Signal()

    @Slot()
    def ready(self):
        self.loaded.emit()

    @Slot(str)
    def event(self, payload):
        self.received.emit(json.loads(payload))


def api_help():
    rows = "".join(f"<tr><td><code>{f.signature(n)}</code></td><td>{f.doc}</td></tr>" for n, f in api.API.items())
    decos = "".join(f"<tr><td><code>@{n}</code></td><td>{d}</td></tr>" for n, d in api.DECORATORS.items())
    builtins = ", ".join(f"<code>{b}</code>" for b in api.BUILTINS)
    tags = (
        "<b>Kontenery:</b> desktop, panel, widget, popup, box, row, column, div, section, group, card, item, spacer, button<br>"
        "<b>Liście:</b> text/label, icon(name), image(src), toggle/slider/input(bind, onchange, onsubmit), progress(value, max)<br>"
        "<b>Makra:</b> workspaces(labels), clock(format), date, title, tasks<br>"
        "<b>Warstwy specjalne:</b> dock(edge, tile, magnify, margin, autohide, launcher, apps), launcher, toasts<br>"
        "<b>Atrybuty wspólne:</b> id, class, if, onclick, onrightclick, checked, tooltip, style<br>"
        "<b>Pętla:</b> &lt;for each=\"x in wyrazenie\"&gt; … &lt;/for&gt;, tekst: {wyrażenie} lub {wyrażenie:spec}<br>"
        "<b>Pseudoklasy CSS:</b> :hover, :active, :checked; motyw jasny: <code>:root.light</code><br>"
        "<b>Okna aplikacji:</b> <code>window</code> (background, backdrop-filter, border, border-radius) i "
        "<code>window-header</code> (background, color, text-align, border-bottom) — rysuje je kompozytor, gradient do 3 kolorów<br>"
        "<b>Tapety:</b> night: N, nebula: N, solid, linear, radial, mesh, file"
    )
    icons = ", ".join(ICON_NAMES)
    return (
        "<style>td{padding:3px 8px;vertical-align:top} code{color:#82aaff}</style>"
        f"<h3>Znaczniki</h3><p>{tags}</p><h3>Ikony</h3><p>{icons}</p>"
        f"<h3>API (from kosix import *)</h3><table>{rows}</table>"
        f"<h3>Dekoratory</h3><table>{decos}</table><h3>Funkcje wbudowane</h3><p>{builtins}</p>"
    )


def fonts_css():
    faces = [("Noto Sans", "NotoSans-Regular.ttf", 400), ("Noto Sans", "NotoSans-Medium.ttf", 500), ("Noto Sans", "NotoSans-Bold.ttf", 700),
             ("Noto Sans Mono", "NotoSansMono-Regular.ttf", 400), ("Noto Sans Mono", "NotoSansMono-Bold.ttf", 700)]
    return "\n".join(
        f'@font-face {{ font-family: "{family}"; src: url("{QUrl.fromLocalFile(str(FONTS / file)).toString()}"); font-weight: {weight}; }}'
        for family, file, weight in faces
    )


class Studio(QMainWindow):
    def __init__(self, path):
        super().__init__()
        self.project = None
        self.preview = Preview()
        self.page_ready = False
        self.last_html = None
        self.last_wallpaper = None
        self.dirty = False
        self.loading = False
        self.process = None

        self.editors = {
            "desktop.html": Editor("html"),
            "style.css": Editor("css"),
            "logic.py": Editor("python"),
        }
        self.rust = {"view.rs": Editor("rust", True), "logic.rs": Editor("rust", True)}
        self.tabs = QTabWidget()
        for name, editor in self.editors.items():
            self.tabs.addTab(editor, name)
            editor.textChanged.connect(self.changed)
        self.tabs.addTab(self.project_form(), "projekt")
        for name, editor in self.rust.items():
            self.tabs.addTab(editor, f"{name} ⟵")

        self.view = QWebEngineView()
        settings = self.view.settings()
        settings.setAttribute(QWebEngineSettings.WebAttribute.LocalContentCanAccessFileUrls, True)
        settings.setAttribute(QWebEngineSettings.WebAttribute.LocalContentCanAccessRemoteUrls, False)
        self.bridge = Bridge()
        self.bridge.loaded.connect(self.page_loaded)
        self.bridge.received.connect(self.on_event)
        self.channel = QWebChannel()
        self.channel.registerObject("studio", self.bridge)
        self.view.page().setWebChannel(self.channel)
        self.view.setUrl(QUrl.fromLocalFile(str(HERE / "web" / "index.html")))

        splitter = QSplitter()
        splitter.addWidget(self.tabs)
        splitter.addWidget(self.view)
        splitter.setSizes([560, 900])
        self.setCentralWidget(splitter)

        self.problems = QListWidget()
        self.problems.itemActivated.connect(self.jump)
        self.problems.itemClicked.connect(self.jump)
        self.console = QPlainTextEdit()
        self.console.setReadOnly(True)
        self.console.setFont(QFont("monospace", 9))
        self.console.setMaximumBlockCount(5000)
        help_view = QTextBrowser()
        help_view.setHtml(api_help())
        self.bottom = QTabWidget()
        self.bottom.addTab(self.problems, "Problemy")
        self.bottom.addTab(self.console, "Konsola")
        self.bottom.addTab(help_view, "Dokumentacja")
        dock = QDockWidget("", self)
        dock.setTitleBarWidget(QWidget())
        dock.setWidget(self.bottom)
        dock.setFeatures(QDockWidget.DockWidgetFeature.NoDockWidgetFeatures)
        self.addDockWidget(Qt.DockWidgetArea.BottomDockWidgetArea, dock)
        self.resizeDocks([dock], [190], Qt.Orientation.Vertical)

        self.build_toolbar()
        self.debounce = QTimer(self, singleShot=True, interval=350, timeout=self.rebuild)
        self.ticker = QTimer(self, interval=250, timeout=self.tick)
        self.ticker.start()
        self.resize(1600, 980)
        if path:
            self.open_project(path)
        else:
            self.open_project(TEMPLATE)

    def project_form(self):
        w = QWidget()
        form = QFormLayout(w)
        self.name_edit = QLineEdit()
        self.id_edit = QLineEdit()
        self.autostart = QCheckBox("uruchamiaj automatycznie po starcie (/etc/sys/session)")
        self.name_edit.textEdited.connect(self.name_changed)
        self.id_edit.textEdited.connect(lambda _: self.changed())
        self.autostart.toggled.connect(lambda _: self.changed())
        form.addRow("Nazwa", self.name_edit)
        form.addRow("Id (nazwa binarki)", self.id_edit)
        form.addRow("", self.autostart)
        self.path_label = QLabel()
        self.path_label.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        form.addRow("Katalog", self.path_label)
        info = QLabel(
            "Generuj zapisuje crate do <code>userspace/archiwe/de/&lt;id&gt;</code> i dodaje go do workspace.<br>"
            "Po <code>just iso</code> środowisko jest dostępne jako <code>/usr/bin/&lt;id&gt;</code>."
        )
        info.setWordWrap(True)
        form.addRow(info)
        return w

    def build_toolbar(self):
        bar = QToolBar("Główne")
        bar.setMovable(False)
        self.addToolBar(bar)

        def action(text, slot, shortcut=None):
            a = QAction(text, self)
            a.triggered.connect(slot)
            if shortcut:
                a.setShortcut(QKeySequence(shortcut))
            bar.addAction(a)
            return a

        action("Nowy", self.new_project, "Ctrl+N")
        action("Otwórz", self.choose_project, "Ctrl+O")
        action("Zapisz", self.save, "Ctrl+S")
        bar.addSeparator()
        action("Generuj Rust", self.generate, "Ctrl+G")
        action("Zbuduj ISO", lambda: self.run_just(["iso"]), "Ctrl+B")
        action("Uruchom w QEMU", lambda: self.run_just(["run"]), "F5")
        self.stop_action = action("Stop", self.stop_process)
        self.stop_action.setEnabled(False)
        bar.addSeparator()
        action("Restart podglądu", self.restart_preview, "Ctrl+R")
        self.dark_box = QCheckBox("ciemny")
        self.dark_box.setChecked(True)
        self.dark_box.toggled.connect(self.toggle_dark)
        bar.addWidget(self.dark_box)
        self.resolution = QComboBox()
        for w, h in RESOLUTIONS:
            self.resolution.addItem(f"{w}×{h}", (w, h))
        self.resolution.currentIndexChanged.connect(self.change_resolution)
        bar.addWidget(self.resolution)
        bar.addSeparator()
        snippets = QComboBox()
        snippets.addItem("Wstaw fragment…")
        for file, items in SNIPPETS.items():
            for label in items:
                snippets.addItem(f"{file}: {label}", (file, label))
        snippets.activated.connect(lambda i: self.insert_snippet(snippets, i))
        bar.addWidget(snippets)

    def insert_snippet(self, combo, index):
        data = combo.itemData(index)
        combo.setCurrentIndex(0)
        if not data:
            return
        file, label = data
        editor = self.editors[file]
        self.tabs.setCurrentWidget(editor)
        editor.insertPlainText(SNIPPETS[file][label])
        editor.setFocus()

    def open_project(self, path):
        path = Path(path)
        if not (path / "desktop.html").exists():
            QMessageBox.warning(self, "KosixOS Studio", f"{path} nie zawiera desktop.html")
            return
        self.project = Project.load(path)
        self.loading = True
        self.editors["desktop.html"].setPlainText(self.project.html)
        self.editors["style.css"].setPlainText(self.project.css)
        self.editors["logic.py"].setPlainText(self.project.logic)
        self.name_edit.setText(self.project.name)
        self.id_edit.setText(self.project.id)
        self.autostart.setChecked(self.project.autostart)
        self.path_label.setText(str(path.resolve()))
        self.loading = False
        self.dirty = False
        self.update_title()
        self.rebuild(keep_state=False)

    def sync_project(self):
        p = self.project
        p.html = self.editors["desktop.html"].toPlainText()
        p.css = self.editors["style.css"].toPlainText()
        p.logic = self.editors["logic.py"].toPlainText()
        p.name = self.name_edit.text().strip() or "Pulpit"
        p.id = slug(self.id_edit.text().strip() or p.name)
        p.autostart = self.autostart.isChecked()

    def name_changed(self, text):
        if not self.id_edit.isModified():
            self.id_edit.setText(slug(text))
        self.changed()

    def changed(self):
        if self.loading:
            return
        self.dirty = True
        self.update_title()
        self.debounce.start()

    def update_title(self):
        name = self.project.name if self.project else "bez projektu"
        self.setWindowTitle(f"{'● ' if self.dirty else ''}{name} — KosixOS Studio")

    def rebuild(self, keep_state=True):
        if not self.project:
            return
        self.sync_project()
        problems = []
        try:
            files, warnings = compile_project(self.project)
            self.rust["view.rs"].set_text_keep_scroll(files["src/view.rs"])
            self.rust["logic.rs"].set_text_keep_scroll(files["src/logic.rs"])
            problems += [("ostrzeżenie", f, l, m) for f, l, m in warnings]
        except BuildError as e:
            problems.append(("błąd", e.file, e.line, e.message))
        except (markup.MarkupError, SyntaxError) as e:
            problems.append(("błąd", "desktop.html" if isinstance(e, markup.MarkupError) else "logic.py", getattr(e, "line", None) or getattr(e, "lineno", 0) or 0, str(e)))
        except Exception as e:
            problems.append(("błąd", "generator", 0, f"{type(e).__name__}: {e}"))
        self.preview.load(self.project, keep_state=keep_state)
        problems += [("podgląd", f, l, m) for f, l, m in self.preview.errors]
        self.show_problems(problems)
        self.push(full=True)

    def show_problems(self, problems):
        self.problems.clear()
        lines = {name: [] for name in self.editors}
        for level, file, line, message in problems:
            item = QListWidgetItem(f"{level}  {file}:{line}  {message}")
            item.setData(Qt.ItemDataRole.UserRole, (file, line))
            item.setForeground(QColor("#ff6b6b" if level == "błąd" else "#ffcb6b" if level == "ostrzeżenie" else "#82aaff"))
            self.problems.addItem(item)
            if file in lines and line:
                lines[file].append(line)
        for name, editor in self.editors.items():
            editor.set_errors(lines[name])
        if not problems:
            item = QListWidgetItem("✓ brak problemów — projekt da się wygenerować")
            item.setForeground(QColor("#7ee787"))
            self.problems.addItem(item)
        elif any(p[0] == "błąd" for p in problems):
            self.bottom.setCurrentWidget(self.problems)

    def jump(self, item):
        data = item.data(Qt.ItemDataRole.UserRole)
        if not data:
            return
        file, line = data
        if file in self.editors:
            self.tabs.setCurrentWidget(self.editors[file])
            self.editors[file].go_to(line)

    def page_loaded(self):
        self.page_ready = True
        self.view.page().runJavaScript(f"kosix.fonts({json.dumps(fonts_css())})")
        self.push(full=True)

    def push(self, full=False):
        if not self.page_ready:
            return
        before = len(self.preview.errors)
        html = self.preview.render()
        state = {"dark": self.preview.state.dark, "accent": self.preview.state.accent}
        if full:
            state["css"] = self.preview.css
            state["screen"] = list(self.preview.state.screen)
        if full or html != self.last_html:
            state["html"] = html
            self.last_html = html
        wallpaper_key = (self.preview.state.wallpaper, self.preview.fit, self.preview.state.screen)
        if full or wallpaper_key != self.last_wallpaper:
            png = self.preview.wallpaper()
            state["wallpaper"] = QUrl.fromLocalFile(str(png)).toString() if png else ""
            self.last_wallpaper = wallpaper_key
        if self.dark_box.isChecked() != self.preview.state.dark:
            self.dark_box.blockSignals(True)
            self.dark_box.setChecked(self.preview.state.dark)
            self.dark_box.blockSignals(False)
        self.view.page().runJavaScript(f"kosix.update({json.dumps(state)})")
        self.flush_log()
        if len(self.preview.errors) != before:
            self.show_problems([("podgląd", f, l, m) for f, l, m in self.preview.errors])

    def flush_log(self):
        for line in self.preview.state.log:
            self.console.appendPlainText(f"[podgląd] {line}")
        self.preview.state.log.clear()

    def on_event(self, event):
        self.preview.handle(event)
        self.push()

    def tick(self):
        self.preview.tick()
        self.push()

    def toggle_dark(self, on):
        self.preview.state.dark = on
        self.push()

    def change_resolution(self, index):
        self.preview.state.screen = tuple(self.resolution.itemData(index))
        self.push(full=True)

    def restart_preview(self):
        self.sync_project()
        self.preview.state.windows = []
        self.preview.state.open = []
        self.preview.state.toasts = []
        self.rebuild(keep_state=False)

    def save(self):
        if not self.project:
            return False
        self.sync_project()
        self.project.save()
        self.dirty = False
        self.update_title()
        self.statusBar().showMessage(f"zapisano {self.project.path}", 3000)
        return True

    def maybe_save(self):
        if not self.dirty:
            return True
        answer = QMessageBox.question(self, "KosixOS Studio", "Zapisać zmiany w projekcie?",
                                      QMessageBox.StandardButton.Save | QMessageBox.StandardButton.Discard | QMessageBox.StandardButton.Cancel)
        if answer == QMessageBox.StandardButton.Save:
            return self.save()
        return answer == QMessageBox.StandardButton.Discard

    def choose_project(self):
        if not self.maybe_save():
            return
        path = QFileDialog.getExistingDirectory(self, "Otwórz projekt", str(ARCHIVE / "desktops"))
        if path:
            self.open_project(path)

    def new_project(self):
        if not self.maybe_save():
            return
        name, ok = QInputDialog.getText(self, "Nowy projekt", "Nazwa środowiska:")
        if not ok or not name.strip():
            return
        target = ARCHIVE / "desktops" / slug(name)
        if target.exists():
            QMessageBox.warning(self, "KosixOS Studio", f"{target} już istnieje")
            return
        shutil.copytree(TEMPLATE, target)
        project = Project.load(target)
        project.name = name.strip()
        project.id = slug(name)
        project.autostart = False
        project.save()
        self.open_project(target)

    def generate(self):
        if not self.save():
            return False
        try:
            target, warnings = install(self.project)
        except BuildError as e:
            self.show_problems([("błąd", e.file, e.line, e.message)])
            QMessageBox.critical(self, "Generowanie", str(e))
            return False
        except Exception as e:
            QMessageBox.critical(self, "Generowanie", f"{type(e).__name__}: {e}")
            return False
        self.console.appendPlainText(f"wygenerowano {target.relative_to(REPO)} ({len(warnings)} ostrzeżeń)")
        for f, l, m in warnings:
            self.console.appendPlainText(f"  ostrzeżenie {f}:{l}: {m}")
        self.bottom.setCurrentWidget(self.console)
        self.statusBar().showMessage(f"wygenerowano {target}", 5000)
        return True

    def run_just(self, args):
        if self.process:
            QMessageBox.information(self, "KosixOS Studio", "Poprzednie polecenie jeszcze trwa.")
            return
        if not self.generate():
            return
        just = shutil.which("just")
        if not just:
            QMessageBox.critical(self, "KosixOS Studio", "Nie znaleziono programu just w PATH.")
            return
        self.process = QProcess(self)
        self.process.setWorkingDirectory(str(REPO))
        self.process.setProcessChannelMode(QProcess.ProcessChannelMode.MergedChannels)
        self.process.readyReadStandardOutput.connect(self.read_process)
        self.process.finished.connect(self.process_finished)
        self.console.appendPlainText(f"$ just {' '.join(args)}")
        self.bottom.setCurrentWidget(self.console)
        self.stop_action.setEnabled(True)
        self.process.start(just, args)

    def read_process(self):
        text = bytes(self.process.readAllStandardOutput()).decode("utf-8", "replace")
        text = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", text)
        self.console.moveCursor(QTextCursor.MoveOperation.End)
        self.console.insertPlainText(text)
        self.console.moveCursor(QTextCursor.MoveOperation.End)

    def process_finished(self, code, status):
        self.console.appendPlainText(f"[zakończono, kod {code}]")
        if code == 0:
            iso = sorted((REPO / "build" / "iso").glob("*.iso"), key=lambda p: p.stat().st_mtime)
            if iso:
                self.console.appendPlainText(f"najnowszy obraz: {iso[-1]}")
        self.process = None
        self.stop_action.setEnabled(False)

    def stop_process(self):
        if self.process:
            self.process.kill()

    def closeEvent(self, event):
        if self.maybe_save():
            if self.process:
                self.process.kill()
                self.process.waitForFinished(2000)
            event.accept()
        else:
            event.ignore()


DARK_QSS = """
QWidget { background: #1f1c2c; color: #e4e0f2; }
QToolBar { border: none; spacing: 6px; padding: 4px; background: #17151f; }
QToolButton { padding: 5px 10px; border-radius: 6px; }
QToolButton:hover { background: #2e2944; }
QToolButton:disabled { color: #5a5675; }
QTabWidget::pane { border: none; }
QTabBar::tab { padding: 6px 14px; background: #17151f; color: #a8a0c0; }
QTabBar::tab:selected { background: #1a1826; color: #ffffff; border-bottom: 2px solid #8b5cf6; }
QListWidget, QTextBrowser, QPlainTextEdit { background: #15131f; border: none; }
QLineEdit, QComboBox { background: #15131f; border: 1px solid #3a3452; border-radius: 5px; padding: 4px 6px; }
QSplitter::handle { background: #2a2540; }
QStatusBar { background: #17151f; }
"""


def run(path=None):
    QApplication.setAttribute(Qt.ApplicationAttribute.AA_ShareOpenGLContexts)
    app = QApplication.instance() or QApplication(sys.argv)
    app.setApplicationName("KosixOS Studio")
    app.setStyleSheet(DARK_QSS)
    window = Studio(path)
    window.show()
    return app.exec()
