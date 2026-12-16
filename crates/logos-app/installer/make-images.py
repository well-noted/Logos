#!/usr/bin/env python3
"""Makes the installer's two wizard pictures from the logo in docs/media/logo.

    python make-images.py

Writes header.bmp (150x57, the strip at the top of each page) and sidebar.bmp (164x314, the
welcome and finish pages), the sizes NSIS expects, as 24-bit BMP files beside this script. The
background is dark so the pictures sit well on both light and dark Windows themes. Needs Pillow
and ImageMagick (`magick`), which draws the SVG files. Run it again after the logo changes.
"""
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
LOGO = HERE.parents[2] / "docs" / "media" / "logo"
DARK = (0x17, 0x22, 0x1C)
GREEN = (0x1F, 0x4D, 0x3A)


def draw(svg: Path, height: int) -> Image.Image:
    """The SVG as an RGBA picture `height` pixels tall (drawn large, then scaled down)."""
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "logo.png"
        subprocess.run(
            ["magick", "-background", "none", "-density", "600", str(svg), "-resize", f"x{height * 4}", str(out)],
            check=True,
        )
        img = Image.open(out).convert("RGBA")
    width = round(img.width * height / img.height)
    return img.resize((width, height), Image.LANCZOS)


def paste_center(base: Image.Image, img: Image.Image, y: int) -> None:
    base.paste(img, ((base.width - img.width) // 2, y), img)


def header() -> Image.Image:
    base = Image.new("RGB", (150, 57), DARK)
    lockup = draw(LOGO / "logos-lockup-on-dark.svg", 36)
    paste_center(base, lockup, (57 - lockup.height) // 2)
    return base


def sidebar() -> Image.Image:
    w, h = 164, 314
    base = Image.new("RGB", (w, h), DARK)
    # A slow fade from the dark base to the logo's green at the bottom edge.
    for y in range(h):
        t = (y / (h - 1)) ** 2
        row = tuple(round(DARK[i] + (GREEN[i] - DARK[i]) * t) for i in range(3))
        base.paste(Image.new("RGB", (w, 1), row), (0, y))
    mark = draw(LOGO / "logos-mark.svg", 96)
    paste_center(base, mark, 52)
    lockup = draw(LOGO / "logos-lockup-on-dark.svg", 128)
    # The word beside the mark is the right-hand part of the lockup.
    word = lockup.crop((round(lockup.width * 0.30), 0, lockup.width, lockup.height))
    word = word.resize((124, round(word.height * 124 / word.width)), Image.LANCZOS)
    paste_center(base, word, 170)
    return base


def main() -> int:
    header().save(HERE / "header.bmp", "BMP")
    sidebar().save(HERE / "sidebar.bmp", "BMP")
    print("wrote header.bmp (150x57) and sidebar.bmp (164x314)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
