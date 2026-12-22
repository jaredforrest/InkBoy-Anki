"""Generate SD-card bitmaps from the existing licensed InkBoy variable font."""
from pathlib import Path
import argparse
import struct
import shutil
import sqlite3
from PIL import Image, ImageDraw, ImageFont
from fontTools.ttLib import TTFont

SIZES = (10, 12, 14, 16, 18, 20, 24, 28, 32, 40, 48, 64)


def generate(output, font_path, collection=None, license_path=None):
    output.mkdir(parents=True, exist_ok=True)
    with TTFont(font_path, fontNumber=0) as face:
        supported = set(face.getBestCmap())
        variable = "fvar" in face
    requested = supported
    if collection is not None:
        requested = set(range(32, 127)) | {176, 215, 8594}
        with sqlite3.connect(collection.resolve().as_uri() + "?mode=ro", uri=True) as db:
            rows = db.execute("select distinct n.flds from notes n join cards c on c.nid=n.id "
                              "join decks d on d.id=c.did where instr(d.name,'Mandarin Bridge')>0 "
                              "or instr(d.name,'Unit Conversions')>0 or instr(n.flds,'inkboy:v1:')>0")
            for (fields,) in rows:
                requested.update(ord(char) for char in fields if ord(char) >= 32)
        missing = requested - supported
        if missing:
            print(f"Font lacks {len(missing)} requested codepoints; unsupported glyphs will use the renderer fallback.")
    codepoints = sorted(requested & supported)
    for size in SIZES:
        font = ImageFont.truetype(str(font_path), size)
        if variable:
            axes = font.get_variation_axes()
            values = [axis["default"] for axis in axes]
            for i, axis in enumerate(axes):
                if axis["name"].lower() == b"weight":
                    values[i] = max(axis["minimum"], min(axis["maximum"], 550 if size >= 16 else 600))
            font.set_variation_by_axes(values)
        index, bitmaps = [], bytearray()
        for cp in codepoints:
            text = chr(cp)
            left, top, right, bottom = font.getbbox(text)
            width, height = right - left, bottom - top
            advance = round(font.getlength(text))
            if not (0 <= width <= 255 and 0 <= height <= 255 and -128 <= left <= 127 and -128 <= top <= 127):
                raise ValueError(f"Unsupported glyph bounds: {cp}")
            index.append(struct.pack("<IIHBBbbH", cp, len(bitmaps), advance, width, height, left, top, 0))
            if width and height:
                image = Image.new("L", (width, height), 255)
                ImageDraw.Draw(image).text((-left, -top), text, font=font, fill=0)
                bitmaps.extend(image.convert("1", dither=Image.Dither.NONE).tobytes())
        path = output / f"font-{size}.ibf"
        path.write_bytes(struct.pack("<4sII", b"IBF1", size, len(codepoints)) + b"".join(index) + bitmaps)
        print(path.name, path.stat().st_size)
    if license_path:
        shutil.copyfile(license_path, output / "OFL.txt")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument("--font", type=Path, required=True, help="Licensed CJK font file")
    parser.add_argument("--collection", type=Path, help="Optional read-only Anki collection to limit glyphs")
    parser.add_argument("--license", type=Path, help="Open Font License text to ship with font assets")
    args = parser.parse_args()
    generate(args.directory, args.font, args.collection, args.license)
