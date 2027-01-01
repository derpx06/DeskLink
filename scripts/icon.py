#!/usr/bin/env python3
"""icon.py : draws DeskLink's icon everywhere it is kept, from the one drawing below. Needs rsvg-convert and ImageMagick.

A computer's screen and a phone, in the periwinkle of the apps on near-black, and coral where the two meet. Run it after a change,
then macos/icon.py. The one-colour symbols (tray, notification, themed icon) are drawings of their own."""
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RES = ROOT / "android/src/main/res"


def rounded(x, y, w, h, r):
    return f"M{x + r} {y}H{x + w - r}A{r} {r} 0 0 1 {x + w} {y + r}V{y + h - r}A{r} {r} 0 0 1 {x + w - r} {y + h}H{x + r}A{r} {r} 0 0 1 {x} {y + h - r}V{y + r}A{r} {r} 0 0 1 {x + r} {y}Z"


# The shapes, in a square of 128; each with the line its two colours run along: on the tile, and alone on a light or a dark page.
SCREEN = rounded(22, 31, 70, 46, 12), (22, 31, 92, 77), ("#C6CCFF", "#6873FF"), ("#8791FF", "#4A55EE")
STAND = rounded(43, 85, 26, 6, 3), (43, 85, 69, 91), ("#98A1F0", "#727BD6"), ("#99A1E8", "#7F88DC")
PHONE = rounded(75, 47, 31, 50, 10), (75, 47, 106, 97), ("#FFFFFF", "#CDD3FF"), ("#C3CAFF", "#98A2FA")
MEET = "M85 47H92V65A12 12 0 0 1 80 77H75V57A10 10 0 0 1 85 47Z", (75, 47, 92, 77), ("#FFB38A", "#FF6F5E"), ("#FFA77C", "#FF6A58")
MARK = SCREEN, STAND, PHONE, MEET
INK, INK_LINE = ("#34377A", "#0F1022"), (20, 8, 108, 120)
GLOW, GLOW_AT = "#8D97FF", (40, 20, 86)


def svg(shape: str, size: int = 128) -> str:
    """`shape`: "tile" (the app icon), "square" (to the edges, for who cuts it themselves), "round", or "mark" (no tile)."""
    alone = shape == "mark"
    gradients, paths = "", ""
    for at, (path, (x1, y1, x2, y2), *colours) in enumerate(MARK):
        a, b = colours[alone]
        gradients += f'<linearGradient id="m{at}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>'
        paths += f'<path d="{path}" fill="url(#m{at})"/>'
    if alone:
        box = "16 16 96 96"
    else:
        x1, y1, x2, y2 = INK_LINE
        cx, cy, r = GLOW_AT
        gradients += f'<linearGradient id="ink" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="{INK[0]}"/><stop offset="1" stop-color="{INK[1]}"/></linearGradient>'
        gradients += f'<radialGradient id="glow" cx="{cx}" cy="{cy}" r="{r}" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="{GLOW}" stop-opacity=".55"/><stop offset="1" stop-color="{GLOW}" stop-opacity="0"/></radialGradient>'
        gradients += '<linearGradient id="rim" x1="0" y1="8" x2="0" y2="120" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#FFF" stop-opacity=".42"/><stop offset="1" stop-color="#FFF" stop-opacity=".1"/></linearGradient>'
        corner = {"tile": 27, "square": 0, "round": 56}[shape]
        tile = rounded(8, 8, 112, 112, corner) if corner else "M8 8H120V120H8Z"
        rim = f'<path d="{rounded(8.75, 8.75, 110.5, 110.5, corner - .75)}" fill="none" stroke="url(#rim)" stroke-width="1.5"/>' if corner else ""
        # In a circle the mark steps back a little, so that the phone's corner keeps its distance.
        if shape == "round":
            paths = f'<g transform="translate(64 64) scale(.84) translate(-64 -64)">{paths}</g>'
        paths = f'<path d="{tile}" fill="url(#ink)"/><path d="{tile}" fill="url(#glow)"/>{rim}{paths}'
        box = "0 0 128 128" if shape == "tile" else "8 8 112 112"
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="{box}"><defs>{gradients}</defs>{paths}</svg>\n'


def png(shape: str, size: int, to: Path) -> None:
    subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size), "-o", to], input=svg(shape).encode(), check=True)


def vector(note: str, side: int, dp: int, scale: float, alone: bool) -> str:
    """The mark as an Android drawable of `side` units, `scale` of the drawing's size, in the middle."""
    out = f'<?xml version="1.0" encoding="utf-8"?>\n<!-- {note} Drawn by scripts/icon.py. -->\n<vector xmlns:android="http://schemas.android.com/apk/res/android" xmlns:aapt="http://schemas.android.com/aapt"\n    android:width="{dp}dp" android:height="{dp}dp" android:viewportWidth="{side}" android:viewportHeight="{side}">\n'
    edge = f"{side / 2 - 64 * scale:g}"
    out += f'    <group android:scaleX="{scale}" android:scaleY="{scale}" android:translateX="{edge}" android:translateY="{edge}">\n'
    for path, (x1, y1, x2, y2), *colours in MARK:
        a, b = colours[alone]
        out += f'        <path android:pathData="{path}">\n            <aapt:attr name="android:fillColor">\n                <gradient android:type="linear" android:startX="{x1}" android:startY="{y1}" android:endX="{x2}" android:endY="{y2}" android:startColor="{a}" android:endColor="{b}" />\n            </aapt:attr>\n        </path>\n'
    return out + "    </group>\n</vector>\n"


def ground() -> str:
    """The launcher's own ground, 108 units with the middle 72 in view."""
    k = 72 / 112
    x1, y1, x2, y2 = (18 + (v - 8) * k for v in INK_LINE)
    cx, cy, r = 18 + (GLOW_AT[0] - 8) * k, 18 + (GLOW_AT[1] - 8) * k, GLOW_AT[2] * k
    fill = '    <path android:pathData="M0 0H108V108H0Z">\n        <aapt:attr name="android:fillColor">\n            <gradient {} />\n        </aapt:attr>\n    </path>\n'
    return ('<?xml version="1.0" encoding="utf-8"?>\n<!-- Drawn by scripts/icon.py. -->\n<vector xmlns:android="http://schemas.android.com/apk/res/android" xmlns:aapt="http://schemas.android.com/aapt"\n'
            '    android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108">\n'
            + fill.format(f'android:type="linear" android:startX="{x1:.1f}" android:startY="{y1:.1f}" android:endX="{x2:.1f}" android:endY="{y2:.1f}" android:startColor="{INK[0]}" android:endColor="{INK[1]}"')
            + fill.format(f'android:type="radial" android:centerX="{cx:.1f}" android:centerY="{cy:.1f}" android:gradientRadius="{r:.1f}" android:startColor="#8C{GLOW[1:]}" android:endColor="#00{GLOW[1:]}"')
            + "</vector>\n")


def main() -> None:
    for to in "data/icons/hicolor/scalable/apps/derx06.desklink.com.svg", "website/public/app-icon.svg":
        (ROOT / to).write_text(svg("tile"))
    (ROOT / "src/marks/desklink-mark.svg").write_text(svg("mark"))
    for name in "icon", "adaptive_icon":
        (ROOT / f"android/{name}.svg").write_text(svg("square", 512))
    png("square", 180, ROOT / "website/public/apple-touch-icon.png")
    png("square", 512, ROOT / "android/fastlane/metadata/android/en-US/images/icon.png")
    for name, size in {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}.items():
        png("tile", size, RES / f"mipmap-{name}/ic_launcher.png")
        png("round", size, RES / f"mipmap-{name}/ic_launcher_round.png")
    (RES / "drawable-v26/ic_launcher_background.xml").write_text(ground())
    (RES / "drawable-v26/ic_launcher_foreground.xml").write_text(vector("The launcher icon's mark, inside the circle every launcher keeps.", 108, 108, .58, False))
    (RES / "drawable/splash_icon.xml").write_text(vector("The launch splash's icon: the mark alone; it stands on the app's own ground.", 108, 108, .58, True))
    (RES / "drawable/app_icon_mark_color.xml").write_text(vector("The mark without its tile, for a light and a dark page.", 92, 48, 1, True))
    with tempfile.TemporaryDirectory() as work:
        sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
        for size in sizes:
            png("tile", size, Path(work) / f"{size}.png")
        subprocess.run(["magick", *(f"{work}/{size}.png" for size in sizes), ROOT / "windows/DeskLink/Assets/DeskLink.ico"], check=True)


if __name__ == "__main__":
    main()
