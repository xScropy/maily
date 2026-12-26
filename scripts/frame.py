"""Turns raw screenshots into the README's pictures: rounded corners, a soft shadow, small files."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

images = Path(__file__).parent.parent / "docs" / "images"
raw = images / "raw"


def corners(size, radius):
    """A mask with smooth round corners. Only the corners are drawn large and reduced."""
    big = Image.new("L", (radius * 8, radius * 8))
    ImageDraw.Draw(big).ellipse((0, 0, radius * 8 - 1, radius * 8 - 1), fill=255)
    dot = big.resize((radius * 2, radius * 2), Image.LANCZOS)
    mask, (w, h), r = Image.new("L", size, 255), size, radius
    for x, y in ((0, 0), (1, 0), (0, 1), (1, 1)):
        mask.paste(dot.crop((x * r, y * r, x * r + r, y * r + r)), (x * (w - r), y * (h - r)))
    return mask


def framed(picture, radius=20, room=44):
    mask = corners(picture.size, radius)
    size = (picture.width + room * 2, picture.height + room * 2)
    # A shadow has no detail, so it is blurred at a quarter of the size.
    small = Image.new("L", (size[0] // 4, size[1] // 4))
    small.paste(mask.resize((picture.width // 4, picture.height // 4)).point(lambda v: v * 105 // 255), (room // 4, room // 4 + 3))
    shadow = small.filter(ImageFilter.GaussianBlur(4)).resize(size, Image.BICUBIC)
    canvas = Image.merge("RGBA", [Image.new("L", size, c) for c in (40, 16, 30)] + [shadow])
    canvas.paste(picture, (room, room), mask)
    alpha = shadow
    alpha.paste(255, (room, room), mask)
    canvas.putalpha(alpha)
    return canvas


def load(name, width):
    p = Image.open(raw / f"{name}.png").convert("RGB")
    return p.resize((width, round(p.height * width / p.width)), Image.LANCZOS, reducing_gap=2)


def save(picture, name):
    picture.save(images / f"{name}.webp", quality=88, method=4)


names = ["today-light", "today-dark", "read", "sort", "snooze", "pictures", "arabic", "clear-out", "search", "write", "meetings", "accounts", "glass"]
with ThreadPoolExecutor(6) as pool:
    list(pool.map(lambda n: save(framed(load(n, 1920)), n), names))

# Four colours in one picture.
tiles = [framed(load(f"tint-{t}", 940), 14, 26) for t in ("green", "blue", "red", "violet")]
w, h = tiles[0].size
sheet = Image.new("RGBA", (w * 2, h * 2))
for i, tile in enumerate(tiles):
    sheet.alpha_composite(tile, (i % 2 * w, i // 2 * h))
save(sheet, "colours")

# The narrow window, list and email side by side.
pair = [framed(load(f"narrow-{n}", 900), 18, 34) for n in ("list", "mail")]
both = Image.new("RGBA", (pair[0].width * 2, pair[0].height))
for i, tile in enumerate(pair):
    both.alpha_composite(tile, (i * tile.width, 0))
save(both, "narrow")

print(f"{sum(f.stat().st_size for f in images.glob('*.webp')) / 1e6:.1f} MB in {len(list(images.glob('*.webp')))} pictures")
