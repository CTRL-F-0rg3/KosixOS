#!/usr/bin/env python3
"""Składa podręcznik xore z pliku Markdown do PDF (Cairo + Pango, bez LaTeX-a i pandoca).

Użycie: python3 docs/manual/render.py docs/manual/manual.md docs/xore-manual.pdf

Obsługiwany Markdown (to, czego używa podręcznik):
    # Rozdział           (nowa strona, numer rozdziału, wpis w spisie treści)
    ## Podrozdział, ### Punkt
    akapity z `kodem`, **pogrubieniem** i *kursywą*
    - lista, 1. lista numerowana
    > uwaga (ramka z tłem)
    | tabela | z | nagłówkiem |
    ```xore / ```xore-run / ```sh / ```output / ```text   — bloki kodu (xore z kolorami)
    ---                  (pozioma linia)
Strona tytułowa to pierwsze linie pliku aż do pierwszego `#`: `title:`, `subtitle:`, `version:`.
"""

import html
import re
import sys

import cairo
import gi

gi.require_version("Pango", "1.0")
gi.require_version("PangoCairo", "1.0")
from gi.repository import Pango, PangoCairo  # noqa: E402

# ---------- wygląd ----------

MM = 72 / 25.4
PAGE_WIDTH, PAGE_HEIGHT = 210 * MM, 297 * MM
MARGIN_LEFT, MARGIN_RIGHT = 22 * MM, 22 * MM
MARGIN_TOP, MARGIN_BOTTOM = 22 * MM, 24 * MM
TEXT_WIDTH = PAGE_WIDTH - MARGIN_LEFT - MARGIN_RIGHT

BODY_FONT = "Noto Sans"
MONO_FONT = "DejaVu Sans Mono"
BODY_SIZE = 10.2
CODE_SIZE = 8.6

INK = (0.13, 0.14, 0.17)
MUTED = (0.42, 0.44, 0.50)
ACCENT = (0.90, 0.45, 0.05)
ACCENT_DARK = (0.62, 0.27, 0.02)
CODE_BACKGROUND = (0.965, 0.962, 0.955)
CODE_BORDER = (0.86, 0.84, 0.80)
NOTE_BACKGROUND = (1.0, 0.965, 0.90)
TABLE_HEADER = (0.95, 0.93, 0.90)
RULE = (0.85, 0.84, 0.82)

# Kolory składni (te same rodzaje tokenów co we wtyczkach i w komunikatach o błędach).
SYNTAX = {
    "keyword": "#a626a4",
    "type": "#0f7d8c",
    "string": "#3d8a2e",
    "number": "#b85c00",
    "comment": "#8a8f98",
    "function": "#2f5fd0",
    "constant": "#b5267a",
    "operator": "#555a66",
}

KEYWORDS = set("""use import crate as let mut own const fn type struct enum trait impl public private
pure inline async await extern where requires ensures if elif else match for in while break
continue return fail catch self Self and or not some none true false""".split())
TYPES = set("i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char str unit".split())

TOKEN = re.compile(
    r"""(?P<comment>//[^\n]*)
      |(?P<string>f?"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])+')
      |(?P<number>\b(?:0x[0-9a-fA-F_]+|0b[01_]+|0o[0-7_]+|\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?)\b)
      |(?P<word>[A-Za-z_][A-Za-z0-9_]*)
      |(?P<operator>->|=>|\|>|\?\?|::|\.\.=?|[-+*/%=<>!&|^~?])
      |(?P<other>\s+|.)""",
    re.VERBOSE,
)


def span(color, text, bold=False):
    weight = ' weight="bold"' if bold else ""
    return f'<span foreground="{color}"{weight}>{html.escape(text)}</span>'


def highlight_xore(code):
    """Kod xore jako znaczniki Pango z kolorami."""
    out = []
    tokens = [m for m in TOKEN.finditer(code)]
    for index, match in enumerate(tokens):
        kind = match.lastgroup
        text = match.group()
        if kind == "word":
            following = code[match.end():match.end() + 1]
            if text in KEYWORDS:
                out.append(span(SYNTAX["keyword"], text, bold=True))
            elif text in TYPES:
                out.append(span(SYNTAX["type"], text))
            elif text.isupper() and len(text) > 1:
                out.append(span(SYNTAX["constant"], text))
            elif text[0].isupper():
                out.append(span(SYNTAX["type"], text))
            elif following == "(":
                out.append(span(SYNTAX["function"], text))
            else:
                out.append(html.escape(text))
        elif kind in ("comment", "string", "number", "operator"):
            out.append(span(SYNTAX[kind], text))
        else:
            out.append(html.escape(text))
    return "".join(out)


def highlight_shell(code):
    lines = []
    for line in code.split("\n"):
        if line.lstrip().startswith("#"):
            lines.append(span(SYNTAX["comment"], line))
            continue
        command, hash_mark, comment = line.partition("  #")
        text = html.escape(command)
        text = re.sub(r"^(\$ )", lambda m: span(SYNTAX["operator"], m.group(1)), text)
        if hash_mark:
            text += span(SYNTAX["comment"], "  #" + comment)
        lines.append(text)
    return "\n".join(lines)


def inline_markup(text):
    """`kod`, **pogrubienie**, *kursywa* → znaczniki Pango."""
    parts = re.split(r"(`[^`]+`)", text)
    out = []
    for part in parts:
        if part.startswith("`") and part.endswith("`") and len(part) > 1:
            code = html.escape(part[1:-1])
            out.append(f'<span font_family="{MONO_FONT}" size="{int(BODY_SIZE * 0.88 * 1024)}" '
                       f'foreground="#8c3b00" background="#f3efe8">{code}</span>')
        else:
            escaped = html.escape(part, quote=False)
            escaped = re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", escaped)
            escaped = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"<i>\1</i>", escaped)
            out.append(escaped)
    return "".join(out)


# ---------- czytanie Markdown ----------

def parse(source):
    lines = source.split("\n")
    meta = {}
    index = 0
    while index < len(lines) and not lines[index].startswith("# "):
        key, colon, value = lines[index].partition(":")
        if colon:
            meta[key.strip()] = value.strip()
        index += 1

    blocks = []
    paragraph = []

    def flush():
        if paragraph:
            blocks.append(("para", " ".join(paragraph)))
            paragraph.clear()

    while index < len(lines):
        line = lines[index]
        stripped = line.strip()
        if stripped.startswith("```"):
            flush()
            language = stripped[3:].strip() or "text"
            code = []
            index += 1
            while index < len(lines) and not lines[index].strip().startswith("```"):
                code.append(lines[index])
                index += 1
            blocks.append(("code", language, "\n".join(code)))
        elif line.startswith("#"):
            flush()
            level = len(line) - len(line.lstrip("#"))
            blocks.append(("heading", level, line[level:].strip()))
        elif stripped == "---":
            flush()
            blocks.append(("rule",))
        elif stripped.startswith("|"):
            flush()
            rows = []
            while index < len(lines) and lines[index].strip().startswith("|"):
                row = lines[index].strip()[1:-1]
                # `\|` to znak | wewnątrz komórki, a nie granica kolumny.
                cells = [cell.strip().replace("\\|", "|") for cell in re.split(r"(?<!\\)\|", row)]
                if not all(re.fullmatch(r":?-+:?", cell) for cell in cells):
                    rows.append(cells)
                index += 1
            blocks.append(("table", rows))
            continue
        elif stripped.startswith("> "):
            flush()
            note = []
            while index < len(lines) and lines[index].strip().startswith(">"):
                note.append(lines[index].strip()[1:].strip())
                index += 1
            blocks.append(("note", " ".join(note)))
            continue
        elif re.match(r"^(\s*)(- |\d+\. )", line):
            flush()
            items = []
            while index < len(lines) and re.match(r"^(\s*)(- |\d+\. )", lines[index]):
                match = re.match(r"^(\s*)(- |\d+\. )(.*)", lines[index])
                indent = len(match.group(1)) // 2
                marker = "•" if match.group(2) == "- " else match.group(2).strip()
                text = match.group(3)
                index += 1
                # Ciąg dalszy punktu w kolejnych liniach (wcięty).
                while index < len(lines) and lines[index].startswith("  ") and \
                        not re.match(r"^(\s*)(- |\d+\. )", lines[index]) and lines[index].strip():
                    text += " " + lines[index].strip()
                    index += 1
                items.append((indent, marker, text))
            blocks.append(("list", items))
            continue
        elif not stripped:
            flush()
        else:
            paragraph.append(stripped)
        index += 1
    flush()
    return meta, blocks


# ---------- składanie stron ----------

class Document:
    def __init__(self, path, meta, outline):
        self.surface = cairo.PDFSurface(path, PAGE_WIDTH, PAGE_HEIGHT)
        self.surface.set_metadata(cairo.PDF_METADATA_TITLE, meta.get("title", "xore"))
        self.surface.set_metadata(cairo.PDF_METADATA_AUTHOR, meta.get("author", "xore"))
        self.cr = cairo.Context(self.surface)
        self.meta = meta
        self.outline = outline  # True: dodawaj zakładki PDF
        self.page = 1
        self.y = MARGIN_TOP
        self.chapter = ""
        self.headings = []  # (poziom, numer, tytuł, strona)
        self.outline_parents = {0: cairo.PDF_OUTLINE_ROOT}

    # --- tekst ---

    def layout(self, markup, font, size, width=TEXT_WIDTH, align=Pango.Alignment.LEFT, spacing=1.0):
        layout = PangoCairo.create_layout(self.cr)
        description = Pango.FontDescription.from_string(f"{font} {size}")
        layout.set_font_description(description)
        layout.set_width(int(width * Pango.SCALE))
        layout.set_wrap(Pango.WrapMode.WORD_CHAR)
        layout.set_alignment(align)
        layout.set_line_spacing(spacing)
        layout.set_markup(markup, -1)
        return layout

    @staticmethod
    def height(layout):
        return layout.get_pixel_extents()[1].height

    def draw(self, layout, x, y, color=INK):
        self.cr.set_source_rgb(*color)
        self.cr.move_to(x, y)
        PangoCairo.show_layout(self.cr, layout)

    # --- strony ---

    def bottom(self):
        return PAGE_HEIGHT - MARGIN_BOTTOM

    def ensure(self, needed):
        if self.y + needed > self.bottom():
            self.new_page()

    def new_page(self):
        self.footer()
        self.cr.show_page()
        self.page += 1
        self.y = MARGIN_TOP

    def footer(self):
        if self.page <= 1:
            return
        cr = self.cr
        cr.set_source_rgb(*RULE)
        cr.set_line_width(0.6)
        cr.move_to(MARGIN_LEFT, PAGE_HEIGHT - 15 * MM)
        cr.line_to(PAGE_WIDTH - MARGIN_RIGHT, PAGE_HEIGHT - 15 * MM)
        cr.stroke()
        left = self.layout(html.escape(f"xore — {self.meta.get('short', 'podręcznik')}"), BODY_FONT, 8)
        self.draw(left, MARGIN_LEFT, PAGE_HEIGHT - 13.5 * MM, MUTED)
        right = self.layout(html.escape(self.chapter), BODY_FONT, 8, align=Pango.Alignment.RIGHT)
        self.draw(right, MARGIN_LEFT, PAGE_HEIGHT - 13.5 * MM, MUTED)
        number = self.layout(str(self.page), BODY_FONT, 8, align=Pango.Alignment.CENTER)
        self.draw(number, MARGIN_LEFT, PAGE_HEIGHT - 13.5 * MM, INK)

    def finish(self):
        self.footer()
        self.surface.finish()

    # --- strona tytułowa i spis treści ---

    def title_page(self):
        cr = self.cr
        cr.set_source_rgb(0.11, 0.13, 0.20)
        cr.rectangle(0, 0, PAGE_WIDTH, PAGE_HEIGHT)
        cr.fill()
        gradient = cairo.LinearGradient(0, PAGE_HEIGHT * 0.55, 0, PAGE_HEIGHT)
        gradient.add_color_stop_rgb(0, 0.11, 0.13, 0.20)
        gradient.add_color_stop_rgb(1, 0.45, 0.15, 0.32)
        cr.set_source(gradient)
        cr.rectangle(0, PAGE_HEIGHT * 0.55, PAGE_WIDTH, PAGE_HEIGHT * 0.45)
        cr.fill()
        cr.set_source_rgb(*ACCENT)
        cr.rectangle(MARGIN_LEFT, 92 * MM, 30 * MM, 2.2 * MM)
        cr.fill()

        logo = self.layout('<span weight="heavy">xore</span>', BODY_FONT, 64)
        self.draw(logo, MARGIN_LEFT - 2, 50 * MM, (1, 1, 1))
        title = self.layout(f'<span weight="bold">{html.escape(self.meta.get("title", ""))}</span>',
                            BODY_FONT, 24)
        self.draw(title, MARGIN_LEFT, 102 * MM, (1, 1, 1))
        subtitle = self.layout(html.escape(self.meta.get("subtitle", "")), BODY_FONT, 13)
        self.draw(subtitle, MARGIN_LEFT, 102 * MM + self.height(title) + 4 * MM, (0.85, 0.86, 0.90))

        sample = self.meta.get("sample", "").replace("\\n", "\n")
        if sample:
            code = self.layout(highlight_dark(sample), MONO_FONT, 11)
            cr.set_source_rgba(1, 1, 1, 0.06)
            box_height = self.height(code) + 12 * MM
            cr.rectangle(MARGIN_LEFT, 150 * MM, TEXT_WIDTH, box_height)
            cr.fill()
            self.draw(code, MARGIN_LEFT + 6 * MM, 156 * MM, (0.9, 0.9, 0.92))

        version = self.layout(html.escape(self.meta.get("version", "")), BODY_FONT, 10)
        self.draw(version, MARGIN_LEFT, PAGE_HEIGHT - 30 * MM, (0.85, 0.86, 0.90))
        self.new_page()

    def contents(self, entries):
        """Spis treści; `entries` to nagłówki z poprzedniego przebiegu (z numerami stron)."""
        self.chapter = "Spis treści"
        heading = self.layout('<span weight="bold">Spis treści</span>', BODY_FONT, 22)
        self.draw(heading, MARGIN_LEFT, self.y, INK)
        self.y += self.height(heading) + 8 * MM
        for level, number, title, page in entries:
            if level > 2:
                continue
            indent = 0 if level == 1 else 8 * MM
            size = 10.5 if level == 1 else 9.5
            weight = "bold" if level == 1 else "normal"
            label = f"{number}  {title}" if number else title
            text = self.layout(f'<span weight="{weight}">{inline_markup(label)}</span>', BODY_FONT, size,
                               width=TEXT_WIDTH - indent - 14 * MM)
            needed = self.height(text) + (3 * MM if level == 1 else 1.4 * MM)
            self.ensure(needed)
            if level == 1:
                self.y += 1.6 * MM
            self.draw(text, MARGIN_LEFT + indent, self.y, INK if level == 1 else MUTED)
            page_text = self.layout(str(page), BODY_FONT, size, align=Pango.Alignment.RIGHT)
            self.draw(page_text, MARGIN_LEFT, self.y, INK)
            self.cr.tag_begin(cairo.TAG_LINK, f"dest='{anchor(number, title)}'")
            self.cr.rectangle(MARGIN_LEFT, self.y, TEXT_WIDTH, self.height(text))
            self.cr.set_source_rgba(0, 0, 0, 0)
            self.cr.fill()
            self.cr.tag_end(cairo.TAG_LINK)
            self.y += needed
        self.new_page()

    # --- bloki ---

    def heading(self, level, number, title):
        if level == 1:
            if self.y > MARGIN_TOP:
                self.new_page()
            self.chapter = f"{number}. {title}" if number else title
            label = self.layout(f'<span weight="bold" letter_spacing="1500">ROZDZIAŁ {number}</span>'
                                if number else " ", BODY_FONT, 9)
            self.draw(label, MARGIN_LEFT, self.y, ACCENT)
            self.y += self.height(label) + 2 * MM
            text = self.layout(f'<span weight="bold">{inline_markup(title)}</span>', BODY_FONT, 24)
            self.mark(level, number, title)
            self.draw(text, MARGIN_LEFT, self.y, INK)
            self.y += self.height(text) + 3 * MM
            self.cr.set_source_rgb(*ACCENT)
            self.cr.rectangle(MARGIN_LEFT, self.y, 18 * MM, 1.4 * MM)
            self.cr.fill()
            self.y += 8 * MM
            return
        size = 15 if level == 2 else 11.5
        label = f"{number}  {title}" if number else title
        text = self.layout(f'<span weight="bold">{inline_markup(label)}</span>', BODY_FONT, size)
        before = 7 * MM if level == 2 else 4.5 * MM
        # Nagłówek nie zostaje sam na dole strony.
        self.ensure(before + self.height(text) + 22 * MM)
        if self.y > MARGIN_TOP:
            self.y += before
        self.mark(level, number, title)
        self.draw(text, MARGIN_LEFT, self.y, INK if level == 2 else ACCENT_DARK)
        self.y += self.height(text) + (3 * MM if level == 2 else 2 * MM)

    def mark(self, level, number, title):
        """Zapamiętuje nagłówek (spis treści), ustawia cel linków i zakładkę PDF."""
        self.headings.append((level, number, title, self.page))
        self.cr.tag_begin(cairo.TAG_DEST, f"name='{anchor(number, title)}'")
        self.cr.tag_end(cairo.TAG_DEST)
        if self.outline and level <= 2:
            parent = self.outline_parents.get(level - 1, cairo.PDF_OUTLINE_ROOT)
            label = f"{number} {title}" if number else title
            label = re.sub(r"[`*]", "", label)
            item = self.surface.add_outline(parent, label, f"page={self.page} pos=[0 {self.y}]",
                                            cairo.PDF_OUTLINE_FLAG_OPEN if level == 1 else 0)
            self.outline_parents[level] = item

    def paragraph(self, text):
        layout = self.layout(inline_markup(text), BODY_FONT, BODY_SIZE, spacing=1.18)
        self.flow_layout(layout, MARGIN_LEFT)
        self.y += 3.2 * MM

    def flow_layout(self, layout, x, color=INK):
        """Rysuje akapit, dzieląc go między strony linia po linii."""
        iterator = layout.get_iter()
        lines = []
        while True:
            extents = iterator.get_line_extents()[1]
            lines.append((extents.y / Pango.SCALE, extents.height / Pango.SCALE))
            if not iterator.next_line():
                break
        total = self.height(layout)
        if self.y + total <= self.bottom():
            self.draw(layout, x, self.y, color)
            self.y += total
            return
        # Dzielimy: rysujemy całość z przycięciem do kolejnych stron.
        start = 0.0
        index = 0
        while index < len(lines):
            room = self.bottom() - self.y
            end_index = index
            while end_index < len(lines) and lines[end_index][0] + lines[end_index][1] - start <= room:
                end_index += 1
            if end_index == index:
                self.new_page()
                continue
            end = lines[end_index - 1][0] + lines[end_index - 1][1]
            self.cr.save()
            self.cr.rectangle(x - 2, self.y, TEXT_WIDTH + 4, end - start)
            self.cr.clip()
            self.draw(layout, x, self.y - start, color)
            self.cr.restore()
            self.y += end - start
            start = end
            index = end_index
            if index < len(lines):
                self.new_page()

    def bullet_list(self, items):
        for indent, marker, text in items:
            x = MARGIN_LEFT + 4 * MM + indent * 6 * MM
            layout = self.layout(inline_markup(text), BODY_FONT, BODY_SIZE,
                                 width=TEXT_WIDTH - (x - MARGIN_LEFT) - 2 * MM, spacing=1.15)
            marker_layout = self.layout(html.escape(marker), BODY_FONT, BODY_SIZE)
            self.ensure(min(self.height(layout), 14 * MM))
            self.draw(marker_layout, x - 4.5 * MM, self.y, ACCENT if marker == "•" else INK)
            self.flow_layout(layout, x)
            self.y += 1.6 * MM
        self.y += 2 * MM

    def note(self, text):
        layout = self.layout(inline_markup(text), BODY_FONT, BODY_SIZE - 0.4,
                             width=TEXT_WIDTH - 12 * MM, spacing=1.15)
        height = self.height(layout) + 7 * MM
        self.ensure(height)
        self.cr.set_source_rgb(*NOTE_BACKGROUND)
        self.cr.rectangle(MARGIN_LEFT, self.y, TEXT_WIDTH, height)
        self.cr.fill()
        self.cr.set_source_rgb(*ACCENT)
        self.cr.rectangle(MARGIN_LEFT, self.y, 1.3 * MM, height)
        self.cr.fill()
        self.draw(layout, MARGIN_LEFT + 7 * MM, self.y + 3.5 * MM)
        self.y += height + 4 * MM

    def code(self, language, code):
        if language in ("xore", "xore-run"):
            markup = highlight_xore(code)
        elif language in ("sh", "shell"):
            markup = highlight_shell(code)
        else:
            markup = html.escape(code)
        is_output = language == "output"
        lines = markup.split("\n")
        padding = 3.2 * MM
        line_layouts = [self.layout(line or " ", MONO_FONT, CODE_SIZE, width=TEXT_WIDTH - 2 * padding)
                        for line in lines]
        index = 0
        label = {"output": "wynik", "sh": "terminal", "xore-run": "program"}.get(language)
        while index < len(line_layouts):
            self.ensure(padding * 2 + self.height(line_layouts[index]) + 2)
            # Ile linii zmieści się na tej stronie.
            room = self.bottom() - self.y - 2 * padding
            used = 0.0
            end = index
            while end < len(line_layouts) and used + self.height(line_layouts[end]) <= room:
                used += self.height(line_layouts[end])
                end += 1
            box_height = used + 2 * padding
            background = (0.13, 0.14, 0.18) if is_output else CODE_BACKGROUND
            self.cr.set_source_rgb(*background)
            rounded(self.cr, MARGIN_LEFT, self.y, TEXT_WIDTH, box_height, 1.6 * MM)
            self.cr.fill_preserve()
            self.cr.set_source_rgb(*(background if is_output else CODE_BORDER))
            self.cr.set_line_width(0.5)
            self.cr.stroke()
            if label and index == 0:
                tag = self.layout(f'<span weight="bold">{label}</span>', BODY_FONT, 6.5,
                                  align=Pango.Alignment.RIGHT, width=TEXT_WIDTH - 2.5 * MM)
                self.draw(tag, MARGIN_LEFT, self.y + 1.2 * MM, MUTED if not is_output else (0.6, 0.62, 0.68))
            y = self.y + padding
            for layout in line_layouts[index:end]:
                self.draw(layout, MARGIN_LEFT + padding, y, (0.88, 0.89, 0.91) if is_output else INK)
                y += self.height(layout)
            self.y += box_height
            index = end
            if index < len(line_layouts):
                self.new_page()
        self.y += 4 * MM

    def table(self, rows):
        if not rows:
            return
        columns = len(rows[0])
        # Szerokości kolumn według najdłuższego tekstu (z ograniczeniem).
        lengths = [max(len(re.sub(r"[`*]", "", row[c])) if c < len(row) else 0 for row in rows)
                   for c in range(columns)]
        lengths = [min(max(length, 6), 60) for length in lengths]
        total = sum(lengths)
        widths = [TEXT_WIDTH * length / total for length in lengths]
        padding = 1.8 * MM
        for row_index, row in enumerate(rows):
            header = row_index == 0
            layouts = []
            for c in range(columns):
                cell = row[c] if c < len(row) else ""
                markup = inline_markup(cell)
                if header:
                    markup = f"<b>{markup}</b>"
                layouts.append(self.layout(markup, BODY_FONT, BODY_SIZE - 1.2, width=widths[c] - 2 * padding))
            height = max(self.height(layout) for layout in layouts) + 2 * padding
            self.ensure(height)
            if header:
                self.cr.set_source_rgb(*TABLE_HEADER)
                self.cr.rectangle(MARGIN_LEFT, self.y, TEXT_WIDTH, height)
                self.cr.fill()
            x = MARGIN_LEFT
            for c, layout in enumerate(layouts):
                self.draw(layout, x + padding, self.y + padding)
                x += widths[c]
            self.cr.set_source_rgb(*RULE)
            self.cr.set_line_width(0.5)
            self.cr.move_to(MARGIN_LEFT, self.y + height)
            self.cr.line_to(MARGIN_LEFT + TEXT_WIDTH, self.y + height)
            self.cr.stroke()
            self.y += height
        self.y += 4 * MM

    def rule(self):
        self.ensure(8 * MM)
        self.y += 3 * MM
        self.cr.set_source_rgb(*RULE)
        self.cr.set_line_width(0.6)
        self.cr.move_to(MARGIN_LEFT, self.y)
        self.cr.line_to(MARGIN_LEFT + TEXT_WIDTH, self.y)
        self.cr.stroke()
        self.y += 5 * MM


def highlight_dark(code):
    """Kod na ciemnym tle strony tytułowej: jaśniejsze kolory."""
    markup = highlight_xore(code)
    for dark, light in {SYNTAX["keyword"]: "#ff79c6", SYNTAX["type"]: "#8be9fd",
                        SYNTAX["string"]: "#a5e075", SYNTAX["function"]: "#82aaff",
                        SYNTAX["comment"]: "#8a90a0", SYNTAX["number"]: "#ffb86c",
                        SYNTAX["operator"]: "#c0c4d0", SYNTAX["constant"]: "#ff9ac8"}.items():
        markup = markup.replace(dark, light)
    return markup


def rounded(cr, x, y, width, height, radius):
    cr.new_sub_path()
    cr.arc(x + width - radius, y + radius, radius, -1.5708, 0)
    cr.arc(x + width - radius, y + height - radius, radius, 0, 1.5708)
    cr.arc(x + radius, y + height - radius, radius, 1.5708, 3.1416)
    cr.arc(x + radius, y + radius, radius, 3.1416, 4.7124)
    cr.close_path()


def anchor(number, title):
    return "h-" + (number or re.sub(r"[^a-z0-9]+", "-", title.lower())).replace(".", "-")


def number_headings(blocks):
    """Nadaje numery: rozdziały 1, 2...; podrozdziały 1.1, 1.2...; punkty 1.1.1..."""
    counters = [0, 0, 0]
    numbered = []
    for block in blocks:
        if block[0] == "heading":
            level, title = block[1], block[2]
            unnumbered = title.endswith("{-}")
            title = title.replace("{-}", "").strip()
            if unnumbered:
                numbered.append(("heading", level, "", title))
                continue
            counters[level - 1] += 1
            for deeper in range(level, 3):
                counters[deeper] = 0
            number = ".".join(str(counter) for counter in counters[:level])
            numbered.append(("heading", level, number, title))
        else:
            numbered.append(block)
    return numbered


def render(meta, blocks, path, contents_entries, outline):
    document = Document(path, meta, outline)
    document.title_page()
    document.contents(contents_entries)
    for block in blocks:
        kind = block[0]
        if kind == "heading":
            document.heading(block[1], block[2], block[3])
        elif kind == "para":
            document.paragraph(block[1])
        elif kind == "code":
            document.code(block[1], block[2])
        elif kind == "list":
            document.bullet_list(block[1])
        elif kind == "note":
            document.note(block[1])
        elif kind == "table":
            document.table(block[1])
        elif kind == "rule":
            document.rule()
    document.finish()
    return document.headings


def main():
    source_path, output_path = sys.argv[1], sys.argv[2]
    meta, blocks = parse(open(source_path, encoding="utf-8").read())
    blocks = number_headings(blocks)
    # Dwa przebiegi: pierwszy ustala strony nagłówków, drugi wpisuje je do spisu treści.
    # Spis treści może mieć różną długość, więc powtarzamy, aż strony się ustalą.
    entries = [(b[1], b[2], b[3], 0) for b in blocks if b[0] == "heading"]
    for _ in range(3):
        headings = render(meta, blocks, output_path, entries, outline=False)
        if headings == entries:
            break
        entries = headings
    render(meta, blocks, output_path, entries, outline=True)
    print(f"{output_path}: {len(entries)} headings")


if __name__ == "__main__":
    main()
