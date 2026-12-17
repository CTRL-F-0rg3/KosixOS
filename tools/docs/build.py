#!/usr/bin/env python3
import argparse
import datetime
import html
import re
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mdlite import Renderer, front_matter  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
DOCS = ROOT / "docs"
THEME = DOCS / "theme"
MANUALS = DOCS / "manual"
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

NAV = [("index.html", "Start"), ("manual/aplikacje.html", "Aplikacje"), ("manual/sterowniki.html", "Sterowniki"),
       ("manual/system.html", "System"), ("manual/porty.html", "Porty"), ("api/system/rt/index.html", "API"),
       ("man/index.html", "man")]

SYSTEM_CRATES = [
    ("rt", "Runtime każdego programu: wywołania systemowe, pliki, procesy, IPC, schematy, czas, konfiguracja, i18n."),
    ("wire", "Protokół kompozytora loom: okna, powierzchnie w pamięci współdzielonej, zdarzenia, style."),
    ("vise", "Grafika 2D: płótno ARGB, gradienty, szkło, cienie, tekst, ścieżki, SVG, obrazy i makro vise!."),
    ("sys_app", "Szkielet aplikacji okienkowej: trait App, okno, motyw, dekoracje i przezroczystość."),
    ("sys_widgets", "Widżety w trybie natychmiastowym (Ui), układ, menu, siatka aplikacji, ikony systemowe."),
    ("sys_theme", "Motyw systemu (theme.conf) i reguły okien (windows.conf)."),
    ("sys_wallpaper", "Dekodowanie PNG/JPEG/QOI/BMP/PPM, dopasowanie i generatory tapet."),
    ("sys_shell", "Pulpit nad loom: katalog aplikacji z /usr/share/apps, launcher, skróty."),
    ("sys_dock", "Dok z kafelkami aplikacji."),
    ("sys_panel", "Górny pasek środowiska."),
    ("sys_studio", "Runtime środowisk generowanych przez KosixOS Studio."),
    ("sound", "Dekodowanie WAV/MP3, resampling i wyjście do audio:pcm."),
    ("term", "Emulator terminala: VT, pseudoterminale, klawiatura, renderowanie."),
    ("luaconf", "Mały interpreter Lua do plików konfiguracji."),
    ("display", "EDID, DisplayID, CEA, DisplayPort i HDMI: tryby i ramki InfoFrame dla sterowników GPU."),
    ("gesture", "Rozpoznawanie gestów gładzika wspólne dla i2chidd i ps2d."),
    ("kfat", "FAT12/16/32 (partycja boot:)."),
    ("kosixfs", "System plików KosixFS: format dysku i operacje."),
    ("accounts", "Konta: passwd, group, shadow (PBKDF2-SHA256)."),
]
STD_CRATES = [
    ("egui", "API egui 0.29 rysowane przez vise, z motywem systemu."),
    ("eframe", "Okno i pętla zdarzeń dla aplikacji egui na KosixOS."),
]

MANUAL_ORDER = ["aplikacje", "sterowniki", "system", "porty"]


def prefix_for(depth):
    return "../" * depth


def page(title, body, depth, active="", extra_class=""):
    p = prefix_for(depth)
    nav = "".join(
        f'<a href="{p}{href}"{" class=active" if href == active else ""}>{label}</a>' for href, label in NAV
    )
    return f"""<!DOCTYPE html>
<html lang="pl">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(title)} · KosixOS</title>
<link rel="stylesheet" href="{p}assets/fonts.css">
<link rel="stylesheet" href="{p}assets/tokens.css">
<link rel="stylesheet" href="{p}assets/kosix.css">
</head>
<body class="{extra_class}">
<header class="kx-top"><a class="kx-brand" href="{p}index.html">{MARK}<span>KosixOS <small>Dokumentacja</small></span></a>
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


def manual_link(url):
    if url.startswith("api:"):
        return "../api/" + url[4:]
    if url.startswith("man:"):
        return "../man/" + url[4:] + ".html"
    return re.sub(r"^([\w-]+)\.md(#|$)", r"\1.html\2", url)


def printed_link(url):
    if url.startswith(("api:", "man:")):
        return None
    return re.sub(r"^([\w-]+)\.md(#.*)?$", r"\1.pdf", url)


def render_manual(path, for_pdf=False):
    meta, source = front_matter(path.read_text())
    renderer = Renderer(printed_link if for_pdf else manual_link)
    content = renderer.render(source)
    name = path.stem
    pdf_link = "" if for_pdf else f'<a class="kx-pdf" href="../pdf/{name}.pdf">Pobierz PDF</a>'
    toc = f'<nav class="kx-toc"><h2>Spis treści</h2>{renderer.toc()}{pdf_link}</nav>'
    cover = f"""<section class="kx-cover">{COVER_ART}
<div class="kx-kicker">{html.escape(meta.get("kicker", "KosixOS"))}</div>
<h1>{html.escape(meta.get("title", name))}</h1>
<p class="kx-lead">{html.escape(meta.get("subtitle", ""))}</p>
<p class="kx-meta">KosixOS {html.escape(version())} · {datetime.date.today().isoformat()}</p></section>"""
    if for_pdf:
        body = f'<div class="kx-layout"><main class="kx-content">{cover}{toc}{content}</main></div>'
    else:
        body = f'<div class="kx-layout">{toc}<main class="kx-content">{cover}{content}</main></div>'
    return meta, page(meta.get("title", name), body, 1, f"manual/{name}.html", "kx-manual")


def manual_paths():
    known = [MANUALS / f"{n}.md" for n in MANUAL_ORDER if (MANUALS / f"{n}.md").exists()]
    rest = sorted(p for p in MANUALS.glob("*.md") if p not in known)
    return known + rest


def build_manuals():
    out = OUT / "manual"
    out.mkdir(parents=True, exist_ok=True)
    metas = []
    for path in manual_paths():
        meta, text = render_manual(path)
        (out / f"{path.stem}.html").write_text(text)
        _, printable = render_manual(path, for_pdf=True)
        (out / f"{path.stem}.print.html").write_text(printable)
        metas.append((path.stem, meta))
    return metas


def man_title(text):
    first = text.strip().splitlines()[0] if text.strip() else ""
    return first.strip()


def build_man():
    out = OUT / "man"
    out.mkdir(parents=True, exist_ok=True)
    pages = []
    for path in sorted(MAN_PAGES.glob("*.txt")):
        text = path.read_text()
        pages.append((path.stem, man_title(text)))
        body = f"""<div class="kx-portal kx-man"><p><a href="index.html">← strony podręcznika</a></p>
<h1>man {html.escape(path.stem)}</h1><pre>{html.escape(text)}</pre></div>"""
        (out / f"{path.stem}.html").write_text(page(f"man {path.stem}", body, 1, "man/index.html"))
    cards = "".join(
        f'<a class="kx-card" href="{n}.html"><h3>man {html.escape(n)}</h3><p>{html.escape(t)}</p></a>' for n, t in pages
    )
    body = f"""<div class="kx-portal"><h1>Strony podręcznika</h1>
<p class="kx-sub">Te same strony, które w systemie pokazuje polecenie <code>man</code> (rootfs/usr/share/man).</p>
<div class="kx-cards">{cards}</div></div>"""
    (out / "index.html").write_text(page("man", body, 1, "man/index.html"))
    return pages


def crate_cards(kind, crates, available):
    cards = []
    for name, desc in crates:
        if available and not (OUT / "api" / kind / name / "index.html").exists():
            continue
        href = f"api/{kind}/{name}/index.html"
        tag = "std" if kind == "std" else "no_std"
        cards.append(f"""<a class="kx-card" href="{href}"><span class="kx-tag">{tag}</span>
<h3><code>{name}</code></h3><p>{html.escape(desc)}</p></a>""")
    return "".join(cards)


def build_index(manuals, api, man_pages):
    manual_cards = "".join(
        f"""<div class="kx-card"><span class="kx-tag">{html.escape(m.get("kicker", "Podręcznik"))}</span>
<h3>{html.escape(m.get("title", n))}</h3><p>{html.escape(m.get("subtitle", ""))}</p>
<div class="kx-links"><a href="manual/{n}.html">Czytaj</a><a href="pdf/{n}.pdf">PDF</a><a href="manual/{n}.md">Markdown</a></div></div>"""
        for n, m in manuals
    )
    system = crate_cards("system", SYSTEM_CRATES, "system" in api)
    std = crate_cards("std", STD_CRATES, "std" in api)
    missing = "" if api else '<p class="kx-sub">Dokumentacja API nie została jeszcze zbudowana: uruchom <code>just docs</code>.</p>'
    body = f"""<section class="kx-hero">{MARK}<h1>Dokumentacja KosixOS</h1>
<p>Podręczniki dla twórców aplikacji, sterowników i portów oraz pełna dokumentacja API bibliotek systemu.</p></section>
<div class="kx-portal">
<h2>Podręczniki</h2><p class="kx-sub">Do czytania w przeglądarce albo jako PDF.</p>
<div class="kx-cards">{manual_cards}</div>
<h2>API bibliotek systemu</h2><p class="kx-sub">Workspace <code>userspace/</code>, target <code>x86_64-unknown-none</code>, <code>#![no_std]</code> + <code>alloc</code>.</p>
{missing}<div class="kx-cards">{system}</div>
<h2>API bibliotek std</h2><p class="kx-sub">Workspace <code>userspace/std/</code>, target <code>x86_64-unknown-kosix</code> (Rust std na musl).</p>
<div class="kx-cards">{std}</div>
<h2>Strony man</h2><p class="kx-sub">{len(man_pages)} stron podręcznika systemowego.</p>
<div class="kx-cards"><a class="kx-card" href="man/index.html"><h3>man</h3><p>{", ".join(html.escape(n) for n, _ in man_pages)}</p></a></div>
</div>
<footer class="kx-footer">KosixOS {html.escape(version())} · wygenerowano {datetime.date.today().isoformat()} · <code>just docs</code></footer>"""
    (OUT / "index.html").write_text(page("Dokumentacja", body, 0, "index.html"))


def copy_sources():
    (OUT / "manual").mkdir(parents=True, exist_ok=True)
    for path in manual_paths():
        shutil.copy(path, OUT / "manual" / path.name)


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
  home.href = root + "../../index.html";
  home.innerHTML = {mark!r} + "Dokumentacja KosixOS";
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
    manuals = build_manuals()
    copy_sources()
    man_pages = build_man()
    build_index(manuals, api, man_pages)
    print(f"strona: {OUT / 'index.html'}")


def build_pdf(names):
    import os

    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    os.environ.setdefault("QTWEBENGINE_CHROMIUM_FLAGS", "--disable-gpu --no-sandbox")
    from PySide6.QtCore import QMarginsF, QUrl
    from PySide6.QtGui import QPageLayout, QPageSize
    from PySide6.QtWebEngineCore import QWebEnginePage
    from PySide6.QtWidgets import QApplication

    app = QApplication(sys.argv[:1])
    page_ = QWebEnginePage()
    layout = QPageLayout(QPageSize(QPageSize.A4), QPageLayout.Portrait, QMarginsF(16, 16, 16, 18), QPageLayout.Millimeter)
    queue = list(names)
    pdf_dir = OUT / "pdf"
    pdf_dir.mkdir(parents=True, exist_ok=True)
    (MANUALS / "pdf").mkdir(parents=True, exist_ok=True)
    current = {}

    def next_job():
        if not queue:
            app.quit()
            return
        name = queue.pop(0)
        current["name"] = name
        page_.load(QUrl.fromLocalFile(str(OUT / "manual" / f"{name}.print.html")))

    def loaded(ok):
        if not ok:
            print(f"nie wczytano {current['name']}", file=sys.stderr)
            app.exit(1)
            return
        page_.printToPdf(str(pdf_dir / f"{current['name']}.pdf"), layout)

    def printed(path, ok):
        if not ok:
            print(f"błąd PDF: {path}", file=sys.stderr)
            app.exit(1)
            return
        shutil.copy(path, MANUALS / "pdf" / Path(path).name)
        print(f"pdf: {MANUALS / 'pdf' / Path(path).name}")
        next_job()

    page_.loadFinished.connect(loaded)
    page_.pdfPrintingFinished.connect(printed)
    next_job()
    sys.exit(app.exec())


def main():
    parser = argparse.ArgumentParser(description="Dokumentacja KosixOS")
    parser.add_argument("command", choices=["header", "site", "pdf", "all"])
    args = parser.parse_args()
    if args.command == "header":
        write_header()
    elif args.command == "site":
        build_site()
    elif args.command in ("pdf", "all"):
        if args.command == "all":
            build_site()
        build_pdf([p.stem for p in manual_paths()])


if __name__ == "__main__":
    main()
