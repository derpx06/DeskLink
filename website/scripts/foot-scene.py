# Builds the footer's parallax layers from the hero render, at dusk in the page's colours.
# hero-wide is the scene, bg-wide the same scene without the devices (a clean plate), depth-wide its depth map.
# Layers, back to front (the wordmark goes between shelf and desk in the page):
#   wall    the pegboard, pin boxes, gamepad and its shelf (the whole plate; everything else covers it)
#   shelf   keyboard, tablet stand and its shelf (cut with GrabCut: they sit flush with the wall in the depth map)
#   desk    the desk top and mat, eraser, knife
#   items   pen cup and books (standing up from the desk)
#   laptop  laptop, phone and pencil (cut from the scene where it differs from the plate)
#   near    cup and plant
# Run from website/: python3 scripts/foot-scene.py  (needs numpy, scipy, opencv-python, Pillow)
# NIGHT=1: the same cut-outs (masks and fills come from the day render: same camera, same geometry) filled with the
# night render's pixels (public/hero/night/), ungraded (the night render is already lit), into public/foot/night/.
import os
import numpy as np, cv2
from scipy import ndimage as nd
from PIL import Image

H = "public/hero/"
hero = np.asarray(Image.open(H + "hero-wide.webp").convert("RGB")).astype(np.float32)
plate = np.asarray(Image.open(H + "bg-wide.webp").convert("RGB")).astype(np.float32)
depth = np.asarray(Image.open(H + "depth-wide.webp").convert("L")).astype(np.int16)
h, w = depth.shape
yy, xx = np.mgrid[0:h, 0:w]
DESK_LINE = 992   # first desk row on device-free columns

def clean(m, close=25):
    m = nd.binary_closing(nd.binary_opening(m, iterations=2), structure=np.ones((close, close)))
    return nd.binary_fill_holes(m)

def biggest(m, min_px=4000):
    lab, n = nd.label(m)
    if not n: return m
    s = nd.sum(m, lab, range(1, n + 1))
    return np.isin(lab, 1 + np.where(s > min_px)[0])

# devices: where the scene differs from the plate and stands in front of the wall; the laptop's keyboard half lies
# on the dark mat, so it gets a looser threshold of its own
diff = np.abs(hero - plate).max(axis=2)
dev = biggest(clean(diff > 24)) & (depth > 45)
y0, y1, x0, x1 = 930, 1139, 912, 1744
base = clean(diff[y0:y1, x0:x1] > 9, 21)
lab, n = nd.label(base)
dev[y0:y1, x0:x1] |= lab == 1 + np.argmax(nd.sum(base, lab, range(1, n + 1)))
dev = nd.binary_fill_holes(nd.binary_closing(dev, structure=np.ones((7, 7))))
lab, n = nd.label(dev)
near = np.zeros_like(dev)
for i in range(1, n + 1):          # cup (right) and plant (left of the laptop, above the desk line) stand nearest
    ys, xs = np.where(lab == i)
    if ys.min() < DESK_LINE - 60 and (xs.mean() < 900 or xs.mean() > 1800):
        near |= lab == i
laptop = dev & ~near

# desk: the top and everything on it (deeper than the wall, below the shelves). The depth map was rendered with the
# devices in, so the wall behind them reads as near: cut that above the desk line.
desk = clean((depth > 50) & (yy > 760), 9) & ~(nd.binary_dilation(dev, iterations=12) & (yy < DESK_LINE))
stand = biggest(desk & (yy < DESK_LINE - 6), 1500)     # what rises above the desk edge, then down to where it stands
items = desk & (yy < DESK_LINE + 14) & nd.binary_dilation(stand, structure=np.ones((41, 3)))
desk_only = desk & ~items

# shelf objects: GrabCut in a box round each (run on crops: the full frame crashes it)
bgr = cv2.cvtColor(plate.astype(np.uint8), cv2.COLOR_RGB2BGR)
shelf = np.zeros((h, w), bool)
for (x, y, bw, bh) in [(1660, 250, 500, 190), (580, 515, 290, 290)]:     # keyboard; tablet stand and its shelf
    pad = 30; X, Y = max(0, x - pad), max(0, y - pad)
    crop = np.ascontiguousarray(bgr[Y:y + bh + pad, X:x + bw + pad])
    m = np.zeros(crop.shape[:2], np.uint8)
    cv2.grabCut(crop, m, (x - X, y - Y, bw, bh), np.zeros((1, 65)), np.zeros((1, 65)), 8, cv2.GC_INIT_WITH_RECT)
    shelf[Y:y + bh + pad, X:x + bw + pad] |= (m == 1) | (m == 3)
shelf = biggest(nd.binary_fill_holes(nd.binary_opening(shelf, iterations=1)), 2000)

# what lies behind the shelf objects and the standing items, painted in, so a layer that moves never shows its own
# copy in the layer behind it
hole = nd.binary_dilation(shelf | items, iterations=10)
plate_bg = plate.copy()
lab, n = nd.label(hole); fills = []
for i in range(1, n + 1):
    # the pegboard repeats along each row, so fill from the same rows a whole pattern away: pick the shift whose copy
    # best matches a ring round the hole, from sources outside every hole
    m = lab == i
    ys, xs = np.where(m)
    ring = nd.binary_dilation(m, iterations=12) & ~hole
    ry, rx = np.where(ring); ry, rx = ry[::5], rx[::5]
    best, best_dx = None, 0
    for dx in range(-(np.ptp(xs) + 120), np.ptp(xs) + 121):
        if abs(dx) < np.ptp(xs) // 2 + 12: continue
        sx = rx + dx
        if sx.min() < 0 or sx.max() >= w or (xs + dx).min() < 0 or (xs + dx).max() >= w: continue
        if hole[ys, xs + dx].any(): continue
        e = np.mean((plate[ry, sx] - plate[ry, rx]) ** 2)
        if best is None or e < best: best, best_dx = e, dx
    plate_bg[ys, xs] = plate[ys, xs + best_dx]; fills.append((ys, xs, best_dx))
    print("hole", i, "filled from", best_dx, "px away, ring error", round(float(best or 0), 1))
desk_bg = desk_only | (nd.binary_dilation(items, iterations=10) & (yy >= DESK_LINE - 40))

NIGHT = os.environ.get("NIGHT") == "1"
if NIGHT:   # same masks and fills, night pixels
    N_ = "public/hero/night/"; ld = lambda f: np.asarray(Image.open(N_ + f).convert("RGB").resize((w, h), Image.LANCZOS)).astype(np.float32)
    hero, plate = ld("hero-wide.webp"), ld("bg-wide.webp"); plate_bg = plate.copy()
    for ys, xs, dx in fills: plate_bg[ys, xs] = plate[ys, xs + dx]
# dusk in the page's colours: a lilac room, warm light from the laptop screen
lin, lin_plate, lin_bg = (hero / 255.0) ** 1.1, (plate / 255.0) ** 1.1, (plate_bg / 255.0) ** 1.1
d2 = ((xx - 1300) / 1000.0) ** 2 + ((yy - 880) / 700.0) ** 2
glow = np.exp(-d2 * 1.5)[..., None]
room = np.array([0.74, 0.73, 1.0])     # towards #f7f5fc paper and #6d4aff violet
lamp = np.array([0.30, 0.15, 0.03])
grade = (lambda l: l) if NIGHT else (lambda l: l * (room + glow * lamp))
g_plate, g_hero, g_bg = grade(lin_plate), grade(lin), grade(lin_bg)
screen = (xx >= 962) & (xx <= 1638) & (yy >= 580) & (yy <= 976)
g_hero[screen] = lin[screen]            # the screen gives light, it is not lit

top, bot = 150, 1300                    # the band the footer shows: shelves to the desk's front edge
OUT = "public/foot/night" if NIGHT else "public/foot"
os.makedirs(OUT, exist_ok=True)
for f in os.listdir(OUT):
    if os.path.isfile(OUT + "/" + f): os.remove(OUT + "/" + f)

def feather(m, s=1.4):
    return cv2.GaussianBlur((m * 255).astype(np.uint8), (0, 0), s)

def out(rgb, mask, name):
    rgb = np.clip(rgb[top:bot] ** (1 / 1.1) * 255, 0, 255).astype(np.uint8)
    if mask is None: im = Image.fromarray(rgb)
    else: im = Image.fromarray(np.dstack([rgb, feather(mask)[top:bot]]), "RGBA")
    for wd in (2560, 1280):
        im.resize((wd, round(im.height * wd / im.width)), Image.LANCZOS).save(f"{OUT}/{name}-{wd}.webp", quality=76, method=6)

out(g_bg, None, "wall")
out(g_plate, shelf, "shelf")
out(g_bg, desk_bg, "desk")
out(g_plate, items, "items")
out(g_hero, laptop, "laptop")
out(g_hero, near, "near")
print("layers written; band", w, "x", bot - top)
os._exit(0)   # OpenCV crashes in its teardown after grabCut; everything is written by now
