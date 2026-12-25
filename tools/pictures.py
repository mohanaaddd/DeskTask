"""Turns the raw renders into PNGs on a wallpaper-like background, plus one overview sheet."""
import pathlib
import sys

from PIL import Image

src = pathlib.Path(sys.argv[1])
made = []
for f in sorted(src.glob("*.bgra")):
    name, size, _ = f.name.split(".")
    w, h = map(int, size.split("x"))
    layer = Image.frombytes("RGBa", (w, h), f.read_bytes(), "raw", "BGRa").convert("RGBA")
    back = Image.new("RGBA", (w, h), (196, 210, 230, 255))
    back.alpha_composite(layer)
    back.convert("RGB").save(src / f"{name}.png")
    made.append((name, back))
    f.unlink()

width = 1800
x = y = row = 0
spots = []
for name, im in made:
    if x + im.width > width:
        x, y, row = 0, y + row, 0
    spots.append((im, x, y))
    x += im.width
    row = max(row, im.height)
sheet = Image.new("RGB", (width, y + row), (196, 210, 230))
for im, x, y in spots:
    sheet.paste(im.convert("RGB"), (x, y))
sheet.save(src / "sheet.png")
