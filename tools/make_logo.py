"""Cut the CADCraft logo out of the person's picture and make the app/window icon sizes.

Usage: python make_logo.py <source.png> <out-folder>
"""
import sys
from collections import Counter
from PIL import Image, ImageDraw

src, out = sys.argv[1], sys.argv[2]
im = Image.open(src).convert("RGB")
W, H = im.size
px = im.load()


def green(p):
    r, g, b = p
    return g > 110 and g > r + 40 and g > b + 20


xs, ys = [], []
for y in range(0, H, 2):
    for x in range(0, W, 2):
        if green(px[x, y]):
            xs.append(x)
            ys.append(y)
x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
print("bounds", x0, y0, x1, y1)
side = max(x1 - x0, y1 - y0)
cx, cy = (x0 + x1) // 2, (y0 + y1) // 2
box = (cx - side // 2, cy - side // 2, cx - side // 2 + side, cy - side // 2 + side)
crop = im.crop(box).convert("RGBA")
S = crop.size[0]
m = Image.new("L", (S * 4, S * 4), 0)
ImageDraw.Draw(m).rounded_rectangle((8, 8, S * 4 - 8, S * 4 - 8), radius=int(S * 0.17 * 4), fill=255)
m = m.resize((S, S), Image.LANCZOS)
crop.putalpha(m)
crop.resize((512, 512), Image.LANCZOS).save(out + "/logo.png")
crop.resize((64, 64), Image.LANCZOS).save(out + "/logo64.png")
for n in (16, 32, 64):
    ic = crop.resize((n, n), Image.LANCZOS)
    with open(out + f"/icon{n}.rgba", "wb") as f:
        f.write(ic.tobytes())
c = Counter()
for p in crop.resize((128, 128)).getdata():
    if p[3] > 250:
        c[(p[0] // 8 * 8, p[1] // 8 * 8, p[2] // 8 * 8)] += 1
for col, n in c.most_common(8):
    print("#%02X%02X%02X" % col[:3], n)
