#!/usr/bin/env python3
"""icon.py : draws DeskLink.icns from the Linux app's icon. Needs rsvg-convert and ImageMagick."""
import struct
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
DRAWING = HERE.parent / "data/icons/hicolor/scalable/apps/derx06.desklink.com.svg"
# The names Apple has for the sizes; the ones for sharp screens are of the same number of points and twice the pixels.
SIZES = {"icp4": 16, "icp5": 32, "ic11": 32, "ic12": 64, "ic07": 128, "ic13": 256, "ic08": 256, "ic14": 512, "ic09": 512, "ic10": 1024}


def draw(size: int) -> bytes:
    # macOS has the tile in 824 of 1024; in the drawing it is 112 of 128, with its shadow under it.
    tile = str(size * 942 // 1024)
    drawn = subprocess.run(["rsvg-convert", "-w", tile, "-h", tile, DRAWING], check=True, capture_output=True).stdout
    whole = ["magick", "png:-", "-background", "none", "-gravity", "center", "-extent", f"{size}x{size}", "-strip", "png32:-"]
    return subprocess.run(whole, check=True, input=drawn, capture_output=True).stdout


pictures = b"".join(name.encode() + struct.pack(">I", len(picture) + 8) + picture for name, picture in ((name, draw(size)) for name, size in SIZES.items()))
(HERE / "DeskLink.icns").write_bytes(b"icns" + struct.pack(">I", len(pictures) + 8) + pictures)
