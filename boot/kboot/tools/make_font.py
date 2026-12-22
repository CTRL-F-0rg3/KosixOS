#!/usr/bin/env python3
"""Generates lib/kboot/font.xro: anti-aliased bitmap fonts for the kboot menu.

Glyphs come from Noto Sans (userspace/assets/fonts, SIL Open Font License) rendered
with Qt. Each glyph is stored cropped to its bounding box as 8-bit coverage.

usage: make_font.py <fonts dir> <output .xro>
"""
import sys

from PySide6.QtCore import Qt
from PySide6.QtGui import QFont, QFontDatabase, QFontMetrics, QGuiApplication, QImage, QPainter

EXTRA = "ąćęłńóśźżĄĆĘŁŃÓŚŹŻ…↑↓←→·•–—„”"
CHARACTERS = [chr(c) for c in range(32, 127)] + list(EXTRA)
FONTS = [
    ("BODY", "NotoSans-Regular.ttf", 17),
    ("SMALL", "NotoSans-Regular.ttf", 14),
    ("TITLE", "NotoSans-Bold.ttf", 30),
]


def render(path, pixel_size):
    family = QFontDatabase.applicationFontFamilies(QFontDatabase.addApplicationFont(path))[0]
    font = QFont(family)
    font.setPixelSize(pixel_size)
    font.setHintingPreference(QFont.PreferFullHinting)
    metrics = QFontMetrics(font)
    ascent, height = metrics.ascent(), metrics.height()
    glyphs = []
    for ch in CHARACTERS:
        advance = metrics.horizontalAdvance(ch)
        width = advance + pixel_size
        image = QImage(width, height, QImage.Format_Grayscale8)
        image.fill(0)
        painter = QPainter(image)
        painter.setRenderHint(QPainter.TextAntialiasing)
        painter.setFont(font)
        painter.setPen(Qt.white)
        painter.drawText(pixel_size // 2, ascent, ch)
        painter.end()
        pixels = [[image.pixelColor(x, y).red() for x in range(width)] for y in range(height)]
        rows = [y for y in range(height) if any(pixels[y])]
        cols = [x for x in range(width) if any(pixels[y][x] for y in range(height))]
        if not rows:
            glyphs.append((advance, 0, 0, 0, 0, []))
            continue
        top, bottom, left, right = rows[0], rows[-1] + 1, cols[0], cols[-1] + 1
        data = [pixels[y][x] for y in range(top, bottom) for x in range(left, right)]
        glyphs.append((advance, left - pixel_size // 2 + 64, top, right - left, bottom - top, data))
    return height, ascent, glyphs


def array(name, kind, values, per_line=24):
    lines = []
    for i in range(0, len(values), per_line):
        lines.append("    " + ", ".join(str(v) for v in values[i:i + per_line]) + ",")
    return f"const {name} : [{kind}; {len(values)}] = [\n" + "\n".join(lines) + "\n];\n"


def main():
    fonts_dir, output = sys.argv[1], sys.argv[2]
    QGuiApplication([])
    parts = [
        "// Czcionki menu kboot: Noto Sans (licencja SIL OFL 1.1, userspace/assets/fonts/OFL.txt)\n"
        "// wygładzone przez Qt. Wygenerowane przez tools/make_font.py — nie zmieniać ręcznie.\n"
        "// Znak: szerokość kroku, ramka (x + 64, y, szerokość, wysokość) i krycie 0..255 pikseli ramki.\n\n",
        array("EXTRA_CODES", "u32", [ord(c) for c in EXTRA]),
        f"\npublic const GLYPH_COUNT : usize = {len(CHARACTERS)};\n",
    ]
    for name, file, size in FONTS:
        height, ascent, glyphs = render(f"{fonts_dir}/{file}", size)
        offsets, data = [], []
        for glyph in glyphs:
            offsets.append(len(data))
            data.extend(glyph[5])
        parts.append(f"\npublic const {name}_HEIGHT : u64 = {height};\npublic const {name}_ASCENT : u64 = {ascent};\n")
        parts.append(array(f"{name}_ADVANCE", "u8", [g[0] for g in glyphs]))
        parts.append(array(f"{name}_X", "u8", [g[1] for g in glyphs]))
        parts.append(array(f"{name}_Y", "u8", [g[2] for g in glyphs]))
        parts.append(array(f"{name}_WIDTH", "u8", [g[3] for g in glyphs]))
        parts.append(array(f"{name}_ROWS", "u8", [g[4] for g in glyphs]))
        parts.append(array(f"{name}_OFFSET", "u32", offsets, 12))
        parts.append(array(f"{name}_DATA", "u8", data, 32))
    parts.append('''
// Numer znaku w tablicach (`none` — brak w czcionce).
public fn glyph_index(code : u32) -> usize? {
    if code >= 32 and code < 127 {
        return some((code - 32) as usize);
    }
    for i in 0..EXTRA_CODES.len() {
        if EXTRA_CODES[i] == code {
            return some(95 + i);
        }
    }
    none
}

public struct Glyph {
    public advance : u64,
    public x       : i64,
    public y       : u64,
    public width   : u64,
    public rows    : u64,
    // Początek krycia w tablicy `*_DATA`.
    public data    : usize,
}
''')
    for name, _, _ in FONTS:
        lower = name.lower()
        parts.append(f'''
public fn {lower}_glyph(index : usize) -> Glyph = Glyph {{
    advance: {name}_ADVANCE[index] as u64,
    x: {name}_X[index] as i64 - 64,
    y: {name}_Y[index] as u64,
    width: {name}_WIDTH[index] as u64,
    rows: {name}_ROWS[index] as u64,
    data: {name}_OFFSET[index] as usize,
}};

public fn {lower}_data(index : usize) -> u8 = {name}_DATA[index];
''')
    with open(output, "w") as out:
        out.write("".join(parts))


if __name__ == "__main__":
    main()
