"""Draws the three pictures in assets/ from the logo and Inter. Needs Pillow; run only when the logo changes."""
import pathlib
from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

here = pathlib.Path(__file__).resolve().parent
PANEL, WHITE = (0x17, 0x1B, 0x2B), (0xF7, 0xF2, 0xF8)

def logo(px):
    """The ring and the leaf-shaped hole in it, as two masks."""
    k = px * 4 / 32
    ring, hole = Image.new("L", (px * 4, px * 4)), Image.new("L", (px * 4, px * 4))
    d = ImageDraw.Draw(ring)
    d.rectangle([7 * k, 2 * k, 25 * k - 1, 30 * k - 1], fill=255)
    d.rectangle([2 * k, 7 * k, 30 * k - 1, 25 * k - 1], fill=255)
    ImageDraw.Draw(hole).rounded_rectangle([8 * k, 8 * k, 24 * k - 1, 24 * k - 1], 9.5 * k, fill=255, corners=(True, False, True, False))
    small = lambda m: m.resize((px, px), Image.LANCZOS)
    return small(ring), small(hole)

ring, hole = logo(512)
mask = Image.composite(Image.new("RGB", ring.size, WHITE), Image.new("RGB", ring.size, PANEL), ring)
mask.putalpha(ImageChops.invert(hole))
mask.quantize(64, method=Image.Quantize.FASTOCTREE).save(here / "assets/logo.png", optimize=True)

H = 48
font = ImageFont.truetype(str(here.parent / "assets/fonts/Inter-SemiBold.ttf"), 29)
wide = H + int(font.getlength("Overgrove")) + 12
ink = Image.new("L", (wide, H))
ring, hole = logo(32)
ink.paste(ImageChops.subtract(ring, hole), (8, 8))
ImageDraw.Draw(ink).text((H, H / 2), "Overgrove", fill=255, font=font, anchor="lm")
# the same picture eight times as big and without the edge, from the logo's left side to the last letter
K = 8
big = Image.new("L", (wide * K, H * K))
ring, hole = logo(32 * K)
big.paste(ImageChops.subtract(ring, hole), (8 * K, 8 * K))
ImageDraw.Draw(big).text((H * K, H * K / 2), "Overgrove", fill=255, font=font.font_variant(size=29 * K), anchor="lm")
box = big.getbbox()
big = big.crop((box[0], 0, box[2], H * K))
name = Image.new("LA", big.size, 255)
name.putalpha(big)
name.save(here / "assets/name.png", optimize=True)
# a soft dark edge keeps it readable on snow and sky
soft = ink.filter(ImageFilter.GaussianBlur(2.5)).point(lambda v: min(150, v))
word = Image.composite(Image.new("RGB", ink.size, "white"), Image.new("RGB", ink.size, (16, 19, 31)), ink)
word.putalpha(ImageChops.lighter(ink, soft))
word.save(here / "assets/word.png", optimize=True)
