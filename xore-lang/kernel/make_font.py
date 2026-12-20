#!/usr/bin/env python3
# Zamienia czcionkę konsoli Linuksa (PSF2, 8x16) na moduł xore `font.xro`.
# Użycie: python3 make_font.py /usr/share/kbd/consolefonts/default8x16.psfu.gz > font.xro
import gzip, struct, sys

data = gzip.open(sys.argv[1]).read()
magic, version, header_size, flags, count, glyph_size, height, width = struct.unpack("<8I", data[:32])
assert magic == 0x864AB572 and width == 8 and height == 16
first, last = 32, 126
rows = []
for code in range(first, last + 1):
    glyph = data[header_size + code * glyph_size: header_size + (code + 1) * glyph_size]
    rows.append("    " + ", ".join(f"0x{b:02x}" for b in glyph) + ",  // " + repr(chr(code)))
print(f"""// Czcionka 8x16 (znaki ASCII {first}..{last}), wygenerowana przez make_font.py
// z czcionki konsoli Linuksa (default8x16). Każdy znak to 16 bajtów — wiersze od góry,
// najstarszy bit to lewy piksel.

public const WIDTH : u64 = 8;
public const HEIGHT : u64 = 16;
public const FIRST : u8 = {first};
public const LAST : u8 = {last};

public const GLYPHS : [u8; {(last - first + 1) * 16}] = [
""" + "\n".join(rows) + "\n];")
