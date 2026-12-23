#!/usr/bin/env python3
import argparse
import datetime
import html
import re
import shutil
import sys
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mdlite import Renderer, front_matter  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
DOCS = ROOT / "docs"
THEME = DOCS / "theme"
OUT = ROOT / "build" / "docs"
FONTS = ROOT / "userspace" / "assets" / "fonts"
MAN_PAGES = ROOT / "rootfs" / "usr" / "share" / "man"
API_SOURCES = {
    "system": ROOT / "userspace" / "target" / "x86_64-unknown-none" / "doc",
    "std": ROOT / "userspace" / "std" / "target" / "x86_64-unknown-kosix" / "doc",
}

MARK = """<svg class="kx-mark" viewBox="0 0 64 64" aria-hidden="true"><defs><linearGradient id="kxg" x1="0" y1="0" x2="1" y2="1">
<stop offset="0" stop-color="#8b5cf6"/><stop offset="1" stop-color="#3b82f6"/></linearGradient></defs>
<rect width="64" height="64" rx="16" fill="url(#kxg)"/>
<path d="M20 15h8v14l13-14h10L36 31l16 18H41.5L28 33.5V49h-8z" fill="#fff"/></svg>"""

COVER_ART = """<svg class="kx-cover-art" viewBox="0 0 600 340" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
<defs><radialGradient id="ca1" cx=".2" cy=".2" r=".8"><stop offset="0" stop-color="#8b5cf6" stop-opacity=".55"/><stop offset="1" stop-color="#8b5cf6" stop-opacity="0"/></radialGradient>
<radialGradient id="ca2" cx=".85" cy=".35" r=".7"><stop offset="0" stop-color="#3b82f6" stop-opacity=".45"/><stop offset="1" stop-color="#3b82f6" stop-opacity="0"/></radialGradient></defs>
<rect width="600" height="340" fill="url(#ca1)"/><rect width="600" height="340" fill="url(#ca2)"/>
<g fill="none" stroke="#7c3aed" stroke-opacity=".18">
<circle cx="470" cy="120" r="70"/><circle cx="470" cy="120" r="110"/><circle cx="470" cy="120" r="150"/></g>
<g transform="translate(436 86) scale(1.06)"><rect width="64" height="64" rx="16" fill="#7c3aed"/>
<path d="M20 15h8v14l13-14h10L36 31l16 18H41.5L28 33.5V49h-8z" fill="#fff"/></g></svg>"""

CRATES = {
    "system": [
        ("rt", "Runtime każdego programu: wywołania systemowe, pliki, procesy, IPC, schematy, czas, konfiguracja, i18n.",
         "The runtime of every program: system calls, files, processes, IPC, schemes, time, configuration, i18n."),
        ("sound", "Dekodowanie WAV/MP3, resampling i wyjście do audio:pcm.",
         "WAV/MP3 decoding, resampling and output to audio:pcm."),
        ("term", "Emulator terminala: VT, pseudoterminale, klawiatura, renderowanie.",
         "Terminal emulator core: VT, pseudo terminals, keyboard, rendering."),
        ("luaconf", "Mały interpreter Lua do plików konfiguracji.", "A small Lua interpreter for configuration files."),
        ("display", "EDID, DisplayID, CEA, DisplayPort i HDMI: tryby i ramki InfoFrame dla sterowników GPU.",
         "EDID, DisplayID, CEA, DisplayPort and HDMI: modes and InfoFrames for GPU drivers."),
        ("gesture", "Rozpoznawanie gestów gładzika wspólne dla i2chidd i ps2d.",
         "Touchpad gesture recognition shared by i2chidd and ps2d."),
        ("kfat", "FAT12/16/32 (partycja boot:).", "FAT12/16/32 (the boot: partition)."),
        ("kosixfs", "System plików KosixFS: format dysku i operacje.", "The KosixFS file system: disk format and operations."),
        ("accounts", "Konta: passwd, group, shadow (PBKDF2-SHA256).", "Accounts: passwd, group, shadow (PBKDF2-SHA256)."),
    ],
    "std": [
    ],
}


COMPONENT_DIR = "komponenty"
# Component pages in reading order; files not listed here come last.
COMPONENTS = ["przeglad", "jadro", "sysd", "power", "fsd", "piped", "authd", "konta", "autostart", "kosh", "ttyd", "seriald",
              "vgpu", "displayd", "sterowniki-gpu", "nowa-grafika", "ps2d", "i2chidd", "netd", "btd", "soundd", "rt",
              "biblioteki-xore"]


def in_order(folder, order):
    known = [folder / f"{n}.md" for n in order if (folder / f"{n}.md").exists()]
    return known + sorted(p for p in folder.glob("*.md") if p not in known)


@dataclass
class Lang:
    code: str
    base: str
    sources: Path
    order: list
    text: dict

    @property
    def depth(self):
        return self.base.count("/")

    @property
    def out(self):
        return OUT / self.base if self.base else OUT

    @property
    def pdf_store(self):
        return self.sources / "pdf"

    def manual_paths(self):
        return in_order(self.sources, self.order)

    def component_paths(self):
        return in_order(self.sources / COMPONENT_DIR, COMPONENTS)


PL = Lang("pl", "", DOCS / "manual", ["aplikacje", "sterowniki", "system", "porty", "bootloader", "workshop-gate", "vise"], {
    "docs": "Dokumentacja", "start": "Start", "toc": "Spis treści", "download": "Pobierz PDF",
    "nav": ["Aplikacje", "Sterowniki", "System", "Porty", "Bootloader", "GPU", "Vise"], "other": "EN",
    "hero": "Dokumentacja KosixOS",
    "lead": "Podręczniki dla twórców aplikacji, sterowników i portów oraz pełna dokumentacja API bibliotek systemu.",
    "manuals": "Podręczniki", "manuals_sub": "Do czytania w przeglądarce albo jako PDF.",
    "read": "Czytaj", "kicker": "Podręcznik",
    "api_system": "API bibliotek systemu",
    "api_system_sub": "Workspace <code>userspace/</code>, target <code>x86_64-unknown-none</code>, <code>#![no_std]</code> + <code>alloc</code>.",
    "api_std": "API bibliotek std",
    "api_std_sub": "Workspace <code>userspace/std/</code>, target <code>x86_64-unknown-kosix</code> (Rust std na musl).",
    "api_missing": "Dokumentacja API nie została jeszcze zbudowana: uruchom <code>just docs</code>.",
    "man": "Strony man", "man_sub": "{n} stron podręcznika systemowego.",
    "generated": "wygenerowano",
    "components": "Komponenty", "components_sub": "Osobna strona dla każdej działającej części systemu.",
    "components_title": "Podręcznik komponentów",
    "components_lead": "Każda działająca część KosixOS: co robi, jak działa w środku, jak ją ustawić, sprawdzić i zmienić.",
})

EN = Lang("en", "en/", DOCS / "manual" / "en", ["applications", "drivers", "system", "porting", "bootloader", "workshop-gate", "vise"], {
    "docs": "Documentation", "start": "Home", "toc": "Contents", "download": "Download PDF",
    "nav": ["Applications", "Drivers", "System", "Porting", "Bootloader", "GPU", "Vise"], "other": "PL",
    "hero": "KosixOS Documentation",
    "lead": "Manuals for application, driver and port developers, and the complete API reference of the system libraries.",
    "manuals": "Manuals", "manuals_sub": "Read them in the browser or as PDF.",
    "read": "Read", "kicker": "Manual",
    "api_system": "System library API",
    "api_system_sub": "Workspace <code>userspace/</code>, target <code>x86_64-unknown-none</code>, <code>#![no_std]</code> + <code>alloc</code>.",
    "api_std": "std library API",
    "api_std_sub": "Workspace <code>userspace/std/</code>, target <code>x86_64-unknown-kosix</code> (Rust std on musl).",
    "api_missing": "The API reference has not been built yet: run <code>just docs</code>.",
    "man": "man pages", "man_sub": "{n} system manual pages (in Polish).",
    "generated": "generated",
})

LANGS = [PL, EN]


def other_lang(lang):
    return EN if lang is PL else PL


def up(depth):
    return "../" * depth


def page(lang, title, body, depth, active="", extra_class=""):
    p = up(depth)
    t = lang.text
    links = [(f"{lang.base}index.html", t["start"])]
    links += [(f"{lang.base}manual/{name}.html", label) for name, label in zip(lang.order, t["nav"])]
    if lang.component_paths():
        links.append((f"{lang.base}manual/{COMPONENT_DIR}/{lang.component_paths()[0].stem}.html", t["components"]))
    links += [("api/system/rt/index.html", "API"), ("man/index.html", "man")]
    nav = "".join(f'<a href="{p}{href}"{" class=active" if href == active else ""}>{label}</a>' for href, label in links)
    other = other_lang(lang)
    nav += f'<a href="{p}{other.base}index.html">{t["other"]}</a>'
    return f"""<!DOCTYPE html>
<html lang="{lang.code}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(title)} · KosixOS</title>
<link rel="stylesheet" href="{p}assets/fonts.css">
<link rel="stylesheet" href="{p}assets/tokens.css">
<link rel="stylesheet" href="{p}assets/kosix.css">
</head>
<body class="{extra_class}">
<header class="kx-top"><a class="kx-brand" href="{p}{lang.base}index.html">{MARK}<span>KosixOS <small>{t["docs"]}</small></span></a>
<nav class="kx-nav">{nav}</nav></header>
{body}
</body>
</html>
"""


def version():
    return (ROOT / "VERSION").read_text().strip() if (ROOT / "VERSION").exists() else "dev"


def copy_assets():
    assets = OUT / "assets"
    (assets / "fonts").mkdir(parents=True, exist_ok=True)
    for name in ("tokens.css", "fonts.css", "kosix.css"):
        shutil.copy(THEME / name, assets / name)
    for font in FONTS.glob("*.ttf"):
        shutil.copy(font, assets / "fonts" / font.name)
    shutil.copy(FONTS / "OFL.txt", assets / "fonts" / "OFL.txt")


def copy_api():
    found = {}
    for name, src in API_SOURCES.items():
        dest = OUT / "api" / name
        if dest.exists():
            shutil.rmtree(dest)
        if src.is_dir():
            shutil.copytree(src, dest)
            found[name] = True
    return found


MANUAL_LINK = re.compile(r"^((?:[\w.-]+/)*)([\w-]+)\.md(#.*)?$")


def web_link(depth):
    def rewrite(url):
        if url.startswith("api:"):
            return up(depth) + "api/" + url[4:]
        if url.startswith("man:"):
            return up(depth) + "man/" + url[4:] + ".html"
        return MANUAL_LINK.sub(lambda m: f"{m[1]}{m[2]}.html{m[3] or ''}", url)

    return rewrite


def printed_link(url):
    if url.startswith(("api:", "man:")):
        return None
    if m := MANUAL_LINK.match(url):
        return f"{COMPONENT_DIR}.pdf" if m[1] else f"{m[2]}.pdf"
    return url


def component_anchor(name):
    return f"{COMPONENT_DIR}-{name}"


def printed_component_link(url):
    """Inside the combined PDF a component is a chapter, other manuals are files next to it."""
    m = MANUAL_LINK.match(url)
    return f"#{component_anchor(m[2])}" if m and not m[1] else printed_link(url.removeprefix("../"))


def cover_section(kicker, title, lead):
    return f"""<section class="kx-cover">{COVER_ART}
<div class="kx-kicker">{html.escape(kicker)}</div>
<h1>{html.escape(title)}</h1>
<p class="kx-lead">{html.escape(lead)}</p>
<p class="kx-meta">KosixOS {html.escape(version())} · {datetime.date.today().isoformat()}</p></section>"""


def render_manual(lang, path, for_pdf=False, pdf=None, depth=None):
    depth = depth or lang.depth + 1
    meta, source = front_matter(path.read_text())
    renderer = Renderer(printed_link if for_pdf else web_link(depth))
    content = renderer.render(source)
    name = path.stem
    t = lang.text
    download = "" if for_pdf else f'<a class="kx-pdf" href="{up(depth - lang.depth)}pdf/{pdf or name}.pdf">{t["download"]}</a>'
    toc = f'<nav class="kx-toc"><h2>{t["toc"]}</h2>{renderer.toc()}{download}</nav>'
    cover = cover_section(meta.get("kicker", "KosixOS"), meta.get("title", name), meta.get("subtitle", ""))
    if for_pdf:
        body = f'<div class="kx-layout"><main class="kx-content">{cover}{toc}{content}</main></div>'
    else:
        body = f'<div class="kx-layout">{toc}<main class="kx-content">{cover}{content}</main></div>'
    return meta, page(lang, meta.get("title", name), body, depth, f"{lang.base}manual/{name}.html", "kx-manual")


def build_manuals(lang):
    out = lang.out / "manual"
    out.mkdir(parents=True, exist_ok=True)
    metas = []
    for path in lang.manual_paths():
        meta, text = render_manual(lang, path)
        (out / f"{path.stem}.html").write_text(text)
        _, printable = render_manual(lang, path, for_pdf=True)
        (out / f"{path.stem}.print.html").write_text(printable)
        shutil.copy(path, out / path.name)
        metas.append((path.stem, meta))
    return metas


def build_components(lang):
    """One HTML page per component and one printable document with all of them."""
    paths = lang.component_paths()
    if not paths:
        return []
    out = lang.out / "manual" / COMPONENT_DIR
    out.mkdir(parents=True, exist_ok=True)
    renderer = Renderer(printed_component_link, heading_shift=1)
    chapters, metas = [], []
    for path in paths:
        meta, text = render_manual(lang, path, pdf=COMPONENT_DIR, depth=lang.depth + 2)
        (out / f"{path.stem}.html").write_text(text)
        shutil.copy(path, out / path.name)
        metas.append((f"{COMPONENT_DIR}/{path.stem}", meta))
        _, source = front_matter(path.read_text())
        lead = html.escape(meta.get("subtitle", ""))
        chapters.append(f'{renderer.heading(1, meta.get("title", path.stem))}'
                        f'<p class="kx-lead" id="{component_anchor(path.stem)}">{lead}</p>{renderer.render(source)}')
    t = lang.text
    toc = f'<nav class="kx-toc"><h2>{t["toc"]}</h2>{renderer.toc(max_level=1)}</nav>'
    cover = cover_section(t["components"], t["components_title"], t["components_lead"])
    body = f'<div class="kx-layout"><main class="kx-content">{cover}{toc}{"".join(chapters)}</main></div>'
    printable = page(lang, t["components_title"], body, lang.depth + 1, "", "kx-manual")
    (lang.out / "manual" / f"{COMPONENT_DIR}.print.html").write_text(printable)
    return metas


def man_title(text):
    return text.strip().splitlines()[0].strip() if text.strip() else ""


def build_man():
    out = OUT / "man"
    out.mkdir(parents=True, exist_ok=True)
    pages = []
    for path in sorted(MAN_PAGES.glob("*.txt")):
        text = path.read_text()
        pages.append((path.stem, man_title(text)))
        body = f"""<div class="kx-portal kx-man"><p><a href="index.html">← man</a></p>
<h1>man {html.escape(path.stem)}</h1><pre>{html.escape(text)}</pre></div>"""
        (out / f"{path.stem}.html").write_text(page(PL, f"man {path.stem}", body, 1, "man/index.html"))
    cards = "".join(
        f'<a class="kx-card" href="{n}.html"><h3>man {html.escape(n)}</h3><p>{html.escape(t)}</p></a>' for n, t in pages
    )
    body = f"""<div class="kx-portal"><h1>Strony podręcznika</h1>
<p class="kx-sub">Te same strony, które w systemie pokazuje polecenie <code>man</code> (rootfs/usr/share/man).</p>
<div class="kx-cards">{cards}</div></div>"""
    (out / "index.html").write_text(page(PL, "man", body, 1, "man/index.html"))
    return pages


def crate_cards(lang, kind, available):
    p = up(lang.depth)
    cards = []
    for name, pl, en in CRATES[kind]:
        if available and not (OUT / "api" / kind / name / "index.html").exists():
            continue
        desc = en if lang is EN else pl
        tag = "std" if kind == "std" else "no_std"
        cards.append(f"""<a class="kx-card" href="{p}api/{kind}/{name}/index.html"><span class="kx-tag">{tag}</span>
<h3><code>{name}</code></h3><p>{html.escape(desc)}</p></a>""")
    return "".join(cards)


def component_section(lang, components):
    if not components:
        return ""
    t = lang.text
    cards = "".join(
        f"""<a class="kx-card" href="manual/{n}.html"><span class="kx-tag">{html.escape(m.get("kicker", "").split("·")[-1].strip())}</span>
<h3>{html.escape(m.get("title", n))}</h3><p>{html.escape(m.get("subtitle", ""))}</p></a>"""
        for n, m in components
    )
    return f"""<h2>{t["components"]}</h2>
<p class="kx-sub">{t["components_sub"]} <a href="pdf/{COMPONENT_DIR}.pdf">PDF</a></p>
<div class="kx-cards">{cards}</div>
"""


def build_index(lang, manuals, components, api, man_pages):
    t = lang.text
    p = up(lang.depth)
    manual_cards = "".join(
        f"""<div class="kx-card"><span class="kx-tag">{html.escape(m.get("kicker", t["kicker"]))}</span>
<h3>{html.escape(m.get("title", n))}</h3><p>{html.escape(m.get("subtitle", ""))}</p>
<div class="kx-links"><a href="manual/{n}.html">{t["read"]}</a><a href="pdf/{n}.pdf">PDF</a><a href="manual/{n}.md">Markdown</a></div></div>"""
        for n, m in manuals
    )
    missing = "" if api else f'<p class="kx-sub">{t["api_missing"]}</p>'
    body = f"""<section class="kx-hero">{MARK}<h1>{t["hero"]}</h1><p>{t["lead"]}</p></section>
<div class="kx-portal">
<h2>{t["manuals"]}</h2><p class="kx-sub">{t["manuals_sub"]}</p>
<div class="kx-cards">{manual_cards}</div>
{component_section(lang, components)}<h2>{t["api_system"]}</h2><p class="kx-sub">{t["api_system_sub"]}</p>
{missing}<div class="kx-cards">{crate_cards(lang, "system", "system" in api)}</div>
<h2>{t["api_std"]}</h2><p class="kx-sub">{t["api_std_sub"]}</p>
<div class="kx-cards">{crate_cards(lang, "std", "std" in api)}</div>
<h2>{t["man"]}</h2><p class="kx-sub">{t["man_sub"].format(n=len(man_pages))}</p>
<div class="kx-cards"><a class="kx-card" href="{p}man/index.html"><h3>man</h3><p>{", ".join(html.escape(n) for n, _ in man_pages)}</p></a></div>
</div>
<footer class="kx-footer">KosixOS {html.escape(version())} · {t["generated"]} {datetime.date.today().isoformat()} · <code>just docs</code></footer>"""
    (lang.out / "index.html").write_text(page(lang, t["docs"], body, lang.depth, f"{lang.base}index.html"))


def rustdoc_header():
    tokens = (THEME / "tokens.css").read_text()
    match = re.search(r"@media[^{]*prefers-color-scheme: dark\)\s*\{(.*)\}\s*$", tokens, re.S)
    light = tokens[:match.start()] if match else tokens
    dark = match.group(1).replace(":root", ':root[data-theme="dark"]') if match else ""
    fonts = (THEME / "fonts.css").read_text()
    css = light + dark + (THEME / "rustdoc.css").read_text()
    mark = MARK.replace('class="kx-mark"', "").replace('id="kxg"', 'id="kxg-rd"').replace("url(#kxg)", "url(#kxg-rd)")
    script = f"""<script>
document.addEventListener("DOMContentLoaded", function () {{
  var vars = document.querySelector('meta[name="rustdoc-vars"]');
  var root = (vars && vars.dataset.rootPath) || "./";
  var css = document.createElement("link");
  css.rel = "stylesheet";
  css.href = root + "../../assets/fonts.css";
  document.head.appendChild(css);
  var side = document.querySelector("nav.sidebar");
  if (!side) return;
  var home = document.createElement("a");
  home.className = "kx-home";
  home.href = root + "../../en/index.html";
  home.innerHTML = {mark!r} + "KosixOS Docs";
  side.insertBefore(home, side.firstChild);
}});
</script>"""
    fonts_inline = re.sub(r', url\("fonts/[^)]*\) format\("truetype"\)', "", fonts)
    return f"<style>\n{fonts_inline}\n{css}\n</style>\n{script}\n"


def write_header():
    OUT.mkdir(parents=True, exist_ok=True)
    target = OUT / "rustdoc-header.html"
    text = rustdoc_header()
    if not target.exists() or target.read_text() != text:
        target.write_text(text)
    print(target)


def build_site():
    OUT.mkdir(parents=True, exist_ok=True)
    copy_assets()
    api = copy_api()
    man_pages = build_man()
    for lang in LANGS:
        manuals = build_manuals(lang)
        build_index(lang, manuals, build_components(lang), api, man_pages)
        print(f"strona ({lang.code}): {lang.out / 'index.html'}")


def build_pdf():
    import os

    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    os.environ.setdefault("QTWEBENGINE_CHROMIUM_FLAGS", "--disable-gpu --no-sandbox")
    from PySide6.QtCore import QMarginsF, QUrl
    from PySide6.QtGui import QPageLayout, QPageSize
    from PySide6.QtWebEngineCore import QWebEnginePage
    from PySide6.QtWidgets import QApplication

    app = QApplication(sys.argv[:1])
    web = QWebEnginePage()
    layout = QPageLayout(QPageSize(QPageSize.A4), QPageLayout.Portrait, QMarginsF(16, 16, 16, 18), QPageLayout.Millimeter)
    queue = [(lang, p.stem) for lang in LANGS for p in lang.manual_paths()]
    queue += [(lang, COMPONENT_DIR) for lang in LANGS if lang.component_paths()]
    current = {}

    def next_job():
        if not queue:
            app.quit()
            return
        lang, name = queue.pop(0)
        current.update(lang=lang, name=name)
        (lang.out / "pdf").mkdir(parents=True, exist_ok=True)
        lang.pdf_store.mkdir(parents=True, exist_ok=True)
        web.load(QUrl.fromLocalFile(str(lang.out / "manual" / f"{name}.print.html")))

    def loaded(ok):
        if not ok:
            print(f"nie wczytano {current['name']}", file=sys.stderr)
            app.exit(1)
            return
        web.printToPdf(str(current["lang"].out / "pdf" / f"{current['name']}.pdf"), layout)

    def printed(path, ok):
        if not ok:
            print(f"błąd PDF: {path}", file=sys.stderr)
            app.exit(1)
            return
        stored = current["lang"].pdf_store / Path(path).name
        shutil.copy(path, stored)
        print(f"pdf: {stored}")
        next_job()

    web.loadFinished.connect(loaded)
    web.pdfPrintingFinished.connect(printed)
    next_job()
    sys.exit(app.exec())


def main():
    parser = argparse.ArgumentParser(description="KosixOS documentation")
    parser.add_argument("command", choices=["header", "site", "pdf", "all"])
    args = parser.parse_args()
    if args.command == "header":
        write_header()
    elif args.command == "site":
        build_site()
    else:
        if args.command == "all":
            build_site()
        build_pdf()


if __name__ == "__main__":
    main()
