import html
import re
import unicodedata

RUST_KEYWORDS = set("""
as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move
mut pub ref return self Self static struct super trait true type unsafe use where while
""".split())

C_KEYWORDS = set("""
auto break case char const continue default do double else enum extern float for goto if inline int long
register restrict return short signed sizeof static struct switch typedef union unsigned void volatile while
bool true false NULL nullptr namespace class template typename public private protected virtual override
using new delete auto constexpr include define ifdef ifndef endif pragma
""".split())

C_TYPES = set("""
uint8_t uint16_t uint32_t uint64_t int8_t int16_t int32_t int64_t size_t ssize_t uintptr_t intptr_t
""".split())

SH_KEYWORDS = set("""
if then else elif fi for in do done case esac while function return local export source cd echo
just cargo rustup make install cp mkdir sudo dd git python3 qemu-system-x86_64 cc tcc
""".split())

TOKEN = re.compile(r"""
    (?P<com>//[^\n]*|/\*.*?\*/)
  | (?P<str>"(?:\\.|[^"\\])*"|b'(?:\\.|[^'\\])'|'(?:\\.|[^'\\])')
  | (?P<num>\b(?:0x[0-9A-Fa-f_]+|0b[01_]+|0o[0-7_]+|\d[\d_]*(?:\.\d+)?)(?:[uif](?:8|16|32|64|128|size))?\b)
  | (?P<mac>\b[a-z_][a-z0-9_]*!)
  | (?P<attr>\#!?\[[^\]\n]*\])
  | (?P<pre>^\s*\#\s*[a-z]+)
  | (?P<id>\b[A-Za-z_][A-Za-z0-9_]*\b)
""", re.S | re.X | re.M)

SH_TOKEN = re.compile(r"""
    (?P<com>(?:^|(?<=\s))\#[^\n]*)
  | (?P<str>"(?:\\.|[^"\\])*"|'[^']*')
  | (?P<num>\b\d+\b)
  | (?P<id>[A-Za-z_][A-Za-z0-9_.-]*)
""", re.X | re.M)

TOML_TOKEN = re.compile(r"""
    (?P<com>\#[^\n]*)
  | (?P<sec>^\s*\[[^\]\n]+\])
  | (?P<str>"(?:\\.|[^"\\])*")
  | (?P<key>^\s*[A-Za-z0-9_.-]+(?=\s*=))
  | (?P<num>\b\d+\b|\btrue\b|\bfalse\b)
""", re.X | re.M)


def span(cls, text):
    return f'<span class="hl-{cls}">{html.escape(text)}</span>'


def highlight(code, lang):
    lang = (lang or "").lower()
    if lang in ("rust", "rs", "c", "cpp", "c++", "h", "hpp"):
        return highlight_c_like(code, lang in ("rust", "rs"))
    if lang in ("sh", "bash", "shell", "console", "just"):
        return highlight_regex(code, SH_TOKEN, lambda kind, text: kind == "id" and text in SH_KEYWORDS and "kw")
    if lang == "toml":
        return highlight_regex(code, TOML_TOKEN, lambda kind, text: {"sec": "kw", "key": "fn"}.get(kind))
    return html.escape(code)


def highlight_regex(code, pattern, classify):
    out, pos = [], 0
    for m in pattern.finditer(code):
        kind, text = m.lastgroup, m.group()
        cls = {"com": "com", "str": "str", "num": "num"}.get(kind) or classify(kind, text)
        out.append(html.escape(code[pos:m.start()]))
        out.append(span(cls, text) if cls else html.escape(text))
        pos = m.end()
    out.append(html.escape(code[pos:]))
    return "".join(out)


def highlight_c_like(code, rust):
    keywords = RUST_KEYWORDS if rust else C_KEYWORDS

    def is_type(text, before):
        if rust:
            return text[0].isupper()
        return text in C_TYPES or text.endswith("_t") or re.search(r"\b(struct|enum|class)\s+$", before) is not None

    def classify(kind, text, before, after):
        if kind == "mac":
            return "mac" if rust else None
        if kind in ("attr", "pre"):
            return "mac" if (kind == "attr") == rust else None
        if kind != "id":
            return None
        if text in keywords:
            return "kw"
        if is_type(text, before):
            return "type"
        if after.lstrip().startswith("("):
            return "fn"
        return None

    out, pos = [], 0
    for m in TOKEN.finditer(code):
        kind, text = m.lastgroup, m.group()
        before, after = code[max(0, m.start() - 8):m.start()], code[m.end():m.end() + 3]
        cls = {"com": "com", "str": "str", "num": "num"}.get(kind) or classify(kind, text, before, after)
        out.append(html.escape(code[pos:m.start()]))
        out.append(span(cls, text) if cls else html.escape(text))
        pos = m.end()
    out.append(html.escape(code[pos:]))
    return "".join(out)


def slugify(text):
    text = text.replace("ł", "l").replace("Ł", "L")
    text = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode()
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-") or "sekcja"


INLINE_CODE = re.compile(r"(`+)(.+?)\1")
LINK = re.compile(r"\[([^\]]+)\]\(([^)\s]+)\)")
BOLD = re.compile(r"\*\*(.+?)\*\*")
ITALIC = re.compile(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])|(?<![\w])_(?!\s)(.+?)(?<!\s)_(?![\w])")


class Renderer:
    def __init__(self, link_rewriter=lambda url: url, heading_shift=0):
        self.rewrite = link_rewriter
        self.heading_shift = heading_shift
        self.headings = []
        self.slugs = set()
        self.counters = [0, 0, 0]

    def inline(self, text):
        stash = []

        def keep(fragment):
            stash.append(fragment)
            return f"\x00{len(stash) - 1}\x00"

        text = INLINE_CODE.sub(lambda m: keep(f"<code>{html.escape(m.group(2).strip())}</code>"), text)
        text = LINK.sub(lambda m: keep(self.link(m.group(1), m.group(2))), text)
        text = html.escape(text, quote=False)
        text = BOLD.sub(r"<strong>\1</strong>", text)
        text = ITALIC.sub(lambda m: f"<em>{m.group(1) or m.group(2)}</em>", text)
        text = text.replace(" -- ", " – ")
        return re.sub(r"\x00(\d+)\x00", lambda m: stash[int(m.group(1))], text)

    def link(self, label, url):
        url = self.rewrite(url)
        if url is None:
            return self.inline(label)
        return f'<a href="{html.escape(url)}">{self.inline(label)}</a>'

    def heading(self, level, text):
        number = ""
        if level <= 3:
            self.counters[level - 1] += 1
            for i in range(level, 3):
                self.counters[i] = 0
            number = ".".join(str(n) for n in self.counters[:level])
        base = slugify(text)
        slug, n = base, 2
        while slug in self.slugs:
            slug, n = f"{base}-{n}", n + 1
        self.slugs.add(slug)
        self.headings.append((level, number, text, slug))
        label = f'<span class="kx-num">{number}</span> ' if number and level <= 2 else ""
        return f'<h{level} id="{slug}">{label}{self.inline(text)}<a class="kx-anchor" href="#{slug}">#</a></h{level}>'

    def render(self, source):
        return "\n".join(self.blocks(source.splitlines()))

    def blocks(self, lines):
        out, i = [], 0
        while i < len(lines):
            line = lines[i]
            stripped = line.strip()
            if not stripped:
                i += 1
            elif stripped.startswith("```"):
                lang = stripped[3:].strip()
                body = []
                i += 1
                while i < len(lines) and not lines[i].strip().startswith("```"):
                    body.append(lines[i])
                    i += 1
                i += 1
                attr = f' data-lang="{html.escape(lang)}"' if lang and lang != "text" else ""
                out.append(f"<pre{attr}><code>{highlight(chr(10).join(body), lang)}</code></pre>")
            elif m := re.match(r"(#{1,4})\s+(.*)", line):
                out.append(self.heading(min(len(m.group(1)) + self.heading_shift, 4), m.group(2).strip()))
                i += 1
            elif re.fullmatch(r"-{3,}|\*{3,}", stripped):
                out.append("<hr>")
                i += 1
            elif stripped.startswith("|") and i + 1 < len(lines) and re.fullmatch(r"\|?[\s:|-]+\|?", lines[i + 1].strip()):
                rows = []
                while i < len(lines) and lines[i].strip().startswith("|"):
                    rows.append(lines[i].strip())
                    i += 1
                out.append(self.table(rows))
            elif stripped.startswith(">"):
                quoted = []
                while i < len(lines) and lines[i].strip().startswith(">"):
                    quoted.append(re.sub(r"^\s*>\s?", "", lines[i]))
                    i += 1
                out.append(self.quote(quoted))
            elif re.match(r"\s*([-*]|\d+\.)\s+", line):
                start = i
                while i < len(lines) and (re.match(r"\s*([-*]|\d+\.)\s+", lines[i]) or (lines[i].startswith("  ") and lines[i].strip())):
                    i += 1
                out.append(self.list(lines[start:i]))
            else:
                para = []
                while i < len(lines) and lines[i].strip() and not self.starts_block(lines[i], lines[i + 1] if i + 1 < len(lines) else ""):
                    para.append(lines[i].strip())
                    i += 1
                out.append(f"<p>{self.inline(' '.join(para))}</p>")
        return out

    @staticmethod
    def starts_block(line, following):
        s = line.strip()
        return (
            s.startswith(("```", ">", "#"))
            or re.match(r"\s*([-*]|\d+\.)\s+", line) is not None
            or (s.startswith("|") and re.fullmatch(r"\|?[\s:|-]+\|?", following.strip() or "x") is not None)
        )

    def table(self, rows):
        def cells(row):
            return [c.strip() for c in re.split(r"(?<!\\)\|", row.strip().strip("|"))]

        head = "".join(f"<th>{self.inline(c)}</th>" for c in cells(rows[0]))
        body = "".join(
            "<tr>" + "".join(f"<td>{self.inline(c.replace(chr(92) + '|', '|'))}</td>" for c in cells(r)) + "</tr>"
            for r in rows[2:]
        )
        return f'<div class="kx-table"><table><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table></div>'

    def quote(self, lines):
        first = lines[0] if lines else ""
        cls = ""
        if re.match(r"\*\*(Uwaga|Ostrzeżenie|Note|Warning)", first):
            cls = ' class="kx-warn"'
        elif re.match(r"\*\*(Wskazówka|Dobra praktyka|Tip|Good practice)", first):
            cls = ' class="kx-tip"'
        inner = Renderer(self.rewrite)
        inner.slugs = self.slugs
        return f"<blockquote{cls}>{''.join(inner.blocks(lines))}</blockquote>"

    def list(self, lines):
        ordered = re.match(r"\s*\d+\.", lines[0]) is not None
        indent = len(lines[0]) - len(lines[0].lstrip())
        items, current = [], None
        for line in lines:
            m = re.match(r"(\s*)([-*]|\d+\.)\s+(.*)", line)
            if m and len(m.group(1)) == indent:
                current = [m.group(3)]
                items.append(current)
            elif current is not None:
                current.append(line[indent + 2:] if line.startswith(" " * (indent + 2)) else line.strip())
        tag = "ol" if ordered else "ul"
        rendered = []
        for item in items:
            text, nested = [], []
            for part in item:
                (nested if nested or re.match(r"\s*([-*]|\d+\.)\s+", part) and text else text).append(part)
            body = self.inline(" ".join(t.strip() for t in text))
            if nested:
                body += self.list(nested)
            rendered.append(f"<li>{body}</li>")
        return f"<{tag}>{''.join(rendered)}</{tag}>"

    def toc(self, max_level=2):
        out, open_sub = ["<ol>"], False
        for level, number, text, slug in self.headings:
            if level > max_level:
                continue
            label = f"{number} {self.inline(text)}"
            if level == 1:
                if open_sub:
                    out.append("</ol></li>")
                    open_sub = False
                elif len(out) > 1:
                    out.append("</li>")
                out.append(f'<li><a href="#{slug}">{label}</a>')
            else:
                if not open_sub:
                    out.append("<ol>")
                    open_sub = True
                out.append(f'<li><a href="#{slug}">{label}</a></li>')
        out.append("</ol></li></ol>" if open_sub else ("</li></ol>" if len(out) > 1 else "</ol>"))
        return "".join(out)


def front_matter(source):
    meta = {}
    if source.startswith("---\n"):
        end = source.index("\n---", 4)
        for line in source[4:end].splitlines():
            if ":" in line:
                key, value = line.split(":", 1)
                meta[key.strip()] = value.strip()
        source = source[end + 4:].lstrip("\n")
    return meta, source
