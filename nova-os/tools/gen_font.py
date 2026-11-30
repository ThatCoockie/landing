#!/usr/bin/env python3
"""Erzeugt kantengeglaettete Bitmap-Schriften fuer NovaOS aus der Schrift "Inter".

Der Kernel kann (noch) keine Schriftdateien lesen. Deshalb rendern wir die
benoetigten Zeichen einmalig hier vor und betten sie als Graustufen-Bitmaps ein.

Aufruf:  python3 tools/gen_font.py
Ergebnis: src/font_data.rs und src/fonts/*.bin
"""
import os
from PIL import Image, ImageDraw, ImageFont

FONT_DIR = "/usr/share/fonts/opentype/inter"
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_RS = os.path.join(ROOT, "src", "font_data.rs")
OUT_BIN = os.path.join(ROOT, "src", "fonts")

CHARS = [chr(c) for c in range(32, 127)] + list("ÄÖÜäöüß€§°´²³µ–—…•·×✓")

FONTS = [
    ("REGULAR", "Inter-Regular.otf", 14),
    ("SEMIBOLD", "Inter-SemiBold.otf", 14),
    ("BOLD_LARGE", "Inter-Bold.otf", 26),
]


def render(font, ch):
    l, t, r, b = font.getbbox(ch, anchor="ls")
    w, h = max(r - l, 0), max(b - t, 0)
    if w == 0 or h == 0:
        return l, t, 0, 0, b""
    img = Image.new("L", (w, h), 0)
    ImageDraw.Draw(img).text((-l, -t), ch, font=font, fill=255, anchor="ls")
    return l, t, w, h, img.tobytes()


def main():
    os.makedirs(OUT_BIN, exist_ok=True)
    rs = [
        "// Automatisch erzeugt von tools/gen_font.py - nicht von Hand bearbeiten.",
        "// Schrift: Inter (SIL Open Font License 1.1, https://rsms.me/inter/)",
        "use crate::font::{Font, Glyph};",
        "",
    ]
    for name, file, size in FONTS:
        font = ImageFont.truetype(os.path.join(FONT_DIR, file), size)
        ascent, descent = font.getmetrics()
        missing = render(font, "")[4]
        glyphs, data = [], bytearray()
        for ch in sorted(set(CHARS), key=ord):
            l, t, w, h, bits = render(font, ch)
            if ch != " " and bits == missing:
                print(f"{name}: Zeichen {ch!r} fehlt in der Schrift, uebersprungen")
                continue
            adv = round(font.getlength(ch))
            glyphs.append(f"    Glyph {{ cp: {ord(ch)}, w: {w}, h: {h}, x: {l}, y: {t}, adv: {adv}, off: {len(data)} }},")
            data += bits
        binname = name.lower() + ".bin"
        with open(os.path.join(OUT_BIN, binname), "wb") as f:
            f.write(data)
        rs.append(f"pub static {name}: Font = Font {{")
        rs.append(f"    ascent: {ascent},")
        rs.append(f"    descent: {descent},")
        rs.append(f'    data: include_bytes!("fonts/{binname}"),')
        rs.append("    glyphs: &[")
        rs.extend(glyphs)
        rs.append("    ],")
        rs.append("};")
        rs.append("")
        print(f"{name}: {len(glyphs)} Zeichen, {len(data)} Bytes")
    with open(OUT_RS, "w") as f:
        f.write("\n".join(rs))


if __name__ == "__main__":
    main()
