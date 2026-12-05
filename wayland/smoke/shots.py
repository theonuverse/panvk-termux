"""Screenshot checks. They test change and plausibility (a window exists, is centred, has text, shows the colour bars),
not pixel exactness: fonts, themes and colour management differ between phones."""
import io
import math

from PIL import Image, ImageChops


def load(png: bytes) -> Image.Image:
    return Image.open(io.BytesIO(png)).convert("RGB")


def _nonzero(img, tol=8):
    """Black/white mask: pixels with any channel above `tol`."""
    return img.point(lambda v: 255 if v > tol else 0).convert("L").point(lambda v: 255 if v else 0)


def window_bbox(img, tol=8):
    """Bounding box (x0, y0, x1, y1) of everything that is not the compositor's black background, or None."""
    r, g, b = img.split()
    mask = ImageChops.lighter(ImageChops.lighter(r, g), b).point(lambda v: 255 if v > tol else 0)
    return mask.getbbox()


def is_centered(bbox, size, tol=4):
    """Is the box centred in an image of `size`, within `tol` pixels on both axes?"""
    cx, cy = (bbox[0] + bbox[2]) / 2, (bbox[1] + bbox[3]) / 2
    return abs(cx - size[0] / 2) <= tol and abs(cy - size[1] / 2) <= tol


def dominant_color(img, box=None):
    region = img.crop(box) if box else img
    colors = region.getcolors(maxcolors=region.size[0] * region.size[1])
    return max(colors)[1]


def color_count(img, box=None, limit=100000):
    region = img.crop(box) if box else img
    colors = region.getcolors(maxcolors=limit)
    return len(colors) if colors is not None else limit


def differs(a, b, tol=24):
    return max(abs(x - y) for x, y in zip(a, b)) > tol


def count_not_color(img, box, color, tol=24, step=2):
    """Sampled number of pixels in `box` that differ from `color`."""
    px = img.load()
    n = 0
    for y in range(box[1], box[3], step):
        for x in range(box[0], box[2], step):
            if differs(px[x, y], color, tol):
                n += 1
    return n


def filled_box(img, bbox, color, tol=3):
    """The part of `bbox` whose rows and columns are mostly `color`: a window's content, without the title bar and borders around it."""
    region = img.crop(bbox)
    r, g, b = ImageChops.difference(region, Image.new("RGB", region.size, color)).split()
    mask = ImageChops.lighter(ImageChops.lighter(r, g), b).point(lambda v: 255 if v <= tol else 0)
    w, h = region.size
    cols = [x for x, v in enumerate(mask.resize((w, 1), Image.BOX).getdata()) if v > 127]
    rows = [y for y, v in enumerate(mask.resize((1, h), Image.BOX).getdata()) if v > 127]
    if not cols or not rows:
        return bbox
    return (bbox[0] + cols[0], bbox[1] + rows[0], bbox[0] + cols[-1] + 1, bbox[1] + rows[-1] + 1)


def stray_pixels(img, bbox, bg, center=None, radius=None, step=4):
    """Pixels inside `bbox` that are neither `bg` nor inside the circle the animated content stays in.
    Cache streaks and torn frames show up as pixels outside that circle."""
    x0, y0, x1, y1 = bbox
    cx, cy = center or ((x0 + x1) / 2, (y0 + y1) / 2)
    r = radius or 0.45 * min(x1 - x0, y1 - y0)
    px = img.load()
    n = 0
    for y in range(y0, y1, step):
        for x in range(x0, x1, step):
            if (x - cx) ** 2 + (y - cy) ** 2 > r * r and differs(px[x, y], bg, 12):
                n += 1
    return n


def text_bbox(img, box, bg, tol=40):
    """Bounding box of everything in `box` that differs from the background colour (text, cursor)."""
    region = img.crop(box)
    diff = ImageChops.difference(region, Image.new("RGB", region.size, bg))
    r, g, b = diff.split()
    mask = ImageChops.lighter(ImageChops.lighter(r, g), b).point(lambda v: 255 if v > tol else 0)
    bb = mask.getbbox()
    return None if bb is None else (bb[0] + box[0], bb[1] + box[1], bb[2] + box[0], bb[3] + box[1])


# the colours phone_client paints, as `screencap` reports them on the test phone (sRGB content in a Display-P3 capture)
BARS_AS_CAPTURED = [(234, 51, 35), (117, 251, 76), (0, 0, 255), (255, 255, 84), (117, 251, 253), (234, 51, 247)]


def bars_match(img, x=None, expected=BARS_AS_CAPTURED, tol=14):
    """Do six equal horizontal bands show the expected colours (sampled at the band centres, away from the moving white bar)?"""
    w, h = img.size
    x = x if x is not None else int(w * 0.8)
    px = img.load()
    bad = []
    for i, want in enumerate(expected):
        y = int((i + 0.5) * h / len(expected))
        got = px[x, y]
        if differs(got, want, tol):
            bad.append((i, got, want))
    return bad


def landscape_upright(img, text_box_top=(0, 0, 600, 300), text_box_bottom_left=(0, None, 80, None), bg=None):
    """Landscape screenshot with text at the top left, and none rotated into the bottom left corner.
    Returns (ok, detail)."""
    w, h = img.size
    if w <= h:
        return False, f"not landscape: {w}x{h}"
    bg = bg or dominant_color(img)
    top = text_bbox(img, text_box_top, bg)
    bl_box = (0, h - 400, 80, h)
    rotated = text_bbox(img, bl_box, bg)
    if top is None:
        return False, "no text at the top left"
    if rotated is not None:
        return False, f"text in the bottom left corner {rotated}: the picture is rotated"
    return True, "upright"


def circle_distance(p, c):
    return math.hypot(p[0] - c[0], p[1] - c[1])
