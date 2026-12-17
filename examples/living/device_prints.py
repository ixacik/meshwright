"""Generate the printed and illuminated details for living/devices.mesh."""
from math import cos, sin, pi
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).parent
FONTS = Path("/System/Library/Fonts/Supplemental")
WHITE = "#efeff0"


def lettering(image, word, center, size, color, face="Arial Black"):
    font = ImageFont.truetype(str(FONTS / (face + ".ttf")), 160)
    mask = Image.new("L", (2000, 300))
    ImageDraw.Draw(mask).text((0, 0), word, 255, font)
    x, y = center
    image.paste(color, (x - size[0] // 2, y - size[1] // 2),
                mask.crop(mask.getbbox()).resize(size, Image.Resampling.LANCZOS))


def purifier():
    # The -Z meridian is a quarter turn from the seam. The print is 41 x 8 mm.
    wrap = Image.new("RGB", (4096, 960), "#49494b")
    lettering(wrap, "PHILIPS", (1024, 500), (223, 44), WHITE)
    wrap.save(HERE / "pureprotect.png")

    # Auto, connected, good air quality. Leave inactive warnings dark.
    panel = Image.new("RGB", (1024, 1024), "black")
    d = ImageDraw.Draw(panel)

    def circle(x, y, r, width=4):
        d.ellipse((x-r, y-r, x+r, y+r), outline=WHITE, width=width)

    def bar(x, y, vertical=False):
        pts = [(-24, 0), (-17, -5), (17, -5), (24, 0), (17, 5), (-17, 5)]
        if vertical:
            pts = [(v, u) for u, v in pts]
        d.polygon([(x+u, y+v) for u, v in pts], WHITE)

    for x, segments in [(512, "abcdef"), (618, "abcdefg")]:
        for seg, dx, dy in zip("abcdefg", [0,31,31,0,-31,-31,0], [-60,-30,30,60,30,-30,0]):
            if seg in segments:
                bar(x+dx, 446+dy, dx != 0)
    # LED diffuser, clipped to a shallow arc with a fine dot pattern.
    for y in range(545, 613, 4):
        for x in range(356, 670, 4):
            falloff = ((x-512)/157)**2 + ((y-545)/69)**2
            if falloff < 1:
                k = 1 - falloff**2 * .7
                d.ellipse((x, y, x+3, y+3), (0, int(226*k), int(255*k)))
    for r in (12, 23, 34):
        d.arc((315-r, 410-r, 315+r, 410+r), 230, 310, WHITE, 6)
    circle(315, 410, 4)
    d.arc((368, 301, 412, 345), -80, 252, WHITE, 5)
    lettering(panel, "A", (390, 323), (19, 20), WHITE, "Arial Bold")
    circle(344, 674, 13, 5)
    for i in range(8):
        a = i*pi/4
        d.line([(344+r*cos(a), 674+r*sin(a)) for r in (20, 28)], WHITE, 5)
    d.arc((484, 647, 540, 701), -59, 239, WHITE, 6)
    d.line((512, 640, 512, 673), WHITE, 6)
    for a in [12, 192]:
        d.arc((650, 645, 708, 703), a, a+156, WHITE, 5)
    for x in [663, 679, 695]:
        circle(x, 674, 5, 6)
    panel.save(HERE / "pureprotect_led.png")


def qi(phone):
    pad = Image.new("RGB", (768, 768), "#929295" if phone else "#8a8a8d")
    d = ImageDraw.Draw(pad)
    c = "#cfcfd0"
    x = 363 if phone else 384
    d.arc((x-44, 344, x+32, 421), 94, 263, c, 14)
    d.arc((x-44, 344, x+32, 421), 287, 351, c, 14)
    d.rounded_rectangle((x-7, 344, x+6, 445), 6, c)
    d.ellipse((x+8, 320, x+25, 337), c)
    if phone:
        lettering(pad, "2", (408, 377), (46, 46), c, "Arial Rounded Bold")
        lettering(pad, "25W", (408, 420), (50, 16), c, "Arial Bold")
    pad.save(HERE / ("sq312_phone.png" if phone else "sq312_base.png"))


if __name__ == "__main__":
    purifier()
    qi(True)
    qi(False)
