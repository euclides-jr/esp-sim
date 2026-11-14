#!/usr/bin/env python3
"""Rasterize the native SVG and pack SSD1306 vertical pages. Requires ImageMagick."""
from pathlib import Path
import subprocess

assets = Path(__file__).resolve().parents[1] / "assets"
pixels = subprocess.check_output([
    "magick", str(assets / "mountains.svg"), "-resize", "128x64!",
    "-colorspace", "Gray", "-threshold", "50%", "-depth", "8", "gray:-",
])
assert len(pixels) == 128 * 64
pages = bytearray(1024)
for y in range(64):
    for x in range(128):
        if pixels[y * 128 + x] >= 128:
            pages[(y // 8) * 128 + x] |= 1 << (y % 8)
(assets / "mountains.ssd1306.bin").write_bytes(pages)
