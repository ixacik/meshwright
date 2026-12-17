"""Generate the Honeywell fascia print and the reflective LCD albedo at rest."""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).parent
INK = "#10170f"
FONTS = Path("/System/Library/Fonts/Supplemental")


def fascia():
    # Entire 127 x 86 mm fascia, including the material outside the print.
    image = Image.new("RGB", (2540, 1720), "#f3eee1")
    font = ImageFont.truetype(str(FONTS / "Arial Black.ttf"), 148)
    mask = Image.new("L", (1100, 200))
    brush = ImageDraw.Draw(mask)
    x = 0
    for letter in "Honeywell":
        brush.text((x, 0), letter, 255, font)
        x += font.getlength(letter) - 6
    mark = mask.crop(mask.getbbox()).resize((536, 102), Image.Resampling.LANCZOS)
    image.paste("#655f56", (1002, 84, 1538, 186), mark)
    image.save(HERE / "honeywell.png")


def digit(draw, n, x, y, w, h, t):
    # Seven tapered segments. The top line has much finer electrodes.
    def bar(cx, cy, length, vertical=False):
        a = length / 2 - t * .16
        b = t / 2
        corners = [(-a, 0), (b-a, -b), (a-b, -b), (a, 0), (a-b, b), (b-a, b)]
        if vertical:
            corners = [(v, u) for u, v in corners]
        draw.polygon([(cx + u, cy + v) for u, v in corners], INK)

    active = {1: "bc", 2: "abged", 3: "abgcd", 4: "fgbc", 5: "afgcd"}[n]
    for i, segment in enumerate("agd"):
        if segment in active:
            bar(x+w/2, y+i*h/2, w)
    for segment, dx, dy in [("f", 0, .25), ("b", w, .25), ("e", 0, .75), ("c", w, .75)]:
        if segment in active:
            bar(x+dx, y+dy*h, h/2, True)


def lcd():
    # Screen coordinates measured relative to the inside of the bezel.
    y, x = np.ogrid[:840, :1500]
    edge = np.minimum(np.minimum(x, 1499-x), np.minimum(y, 839-y))
    tint = 1 - .41*np.exp(-edge/22) - .07*(x/1500) + .035*(y/840)
    image = Image.fromarray((tint[:, :, None] * [109, 119, 102]).astype("uint8"))
    d = ImageDraw.Draw(image)
    for x, n in zip((70, 161, 248, 338, 819, 910, 1001), (1, 3, 1, 4, 2, 2, 5)):
        digit(d, n, x, 146, 60, 127, 8)
    for x, y in [(240, 182), (240, 238), (985, 270)]:
        d.ellipse((x-5, y-5, x+5, y+5), INK)
    for x in (742, 948):
        digit(d, 2, x, 325, 145, 277, 31)
    digit(d, 5, 1153, 502, 59, 109, 14)
    d.ellipse((1122, 605, 1137, 620), INK)
    d.text((1335, 280), "MAN", INK, ImageFont.truetype(str(FONTS / "Arial Narrow Bold.ttf"), 73), anchor="ls")
    for w, h in [(32, 94), (15, 44)]:
        t = np.linspace(0, 2*np.pi, 81)
        d.line([(1176+w*np.sin(a)*(1-.39*np.cos(a)), 411-h*(1+np.cos(a))/2) for a in t], INK, 8)
    for x in range(100, 1400, 19):
        d.line((x, 665, x+7, 665), "#535d50", 4)
    d.arc((230, 698, 318, 785), 285, 615, INK, 8)
    d.line((274, 695, 274, 738), INK, 9)
    d.line([(727, 767), (727, 703), (796, 703)], INK, 9)
    d.line((753, 691, 753, 712), INK, 8)
    d.line((729, 727, 763, 727), INK, 8)
    d.line((726, 793, 825, 700), INK, 11)
    for i in range(4):
        d.line((768+17*i, 782, 768+17*i, 778-16*i), INK, 10)
    d.line((756, 786, 824, 786), INK, 9)
    image.save(HERE / "thermostat_lcd.png")


if __name__ == "__main__":
    fascia()
    lcd()
