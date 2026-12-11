"""Cuts a Natural Earth raster (an equirectangular image of the whole world) into Web Mercator
raster tiles and packs them as a PMTiles v3 archive for the Landscape map's basemap.

    python make_raster_basemap.py NE2_LR_LC_SR_W_DR.tif out.pmtiles --maxzoom 5 --format webp --quality 80

Needs only Pillow and numpy. Natural Earth is public domain (naturalearthdata.com/about/terms-of-use),
so the archive carries no attribution duty. The source must cover the world as one picture with
longitude -180 to 180 across and latitude 90 to -90 down (Natural Earth's rasters do).

Tiles are 256 pixels, zoom 0 to --maxzoom, from the Web Mercator world (latitudes beyond 85.0511 are
not drawn). Each zoom starts from the source resampled to that zoom's width with a box filter, so low
zooms are not aliased; rows are then picked at the Mercator latitude of each output row, interpolating
between the two nearest.
"""
import argparse
import io
import math
import struct
import sys

import numpy as np
from PIL import Image

Image.MAX_IMAGE_PIXELS = None
TILE = 256
TYPES = {"png": 2, "jpeg": 3, "webp": 4}


def tile_id(z, x, y):
    acc = sum(4 ** i for i in range(z))
    n = 2 ** z
    d = 0
    s = n // 2
    while s > 0:
        rx = 1 if (x & s) else 0
        ry = 1 if (y & s) else 0
        d += s * s * ((3 * rx) ^ ry)
        if ry == 0:
            if rx == 1:
                x = n - 1 - x
                y = n - 1 - y
            x, y = y, x
        s //= 2
    return acc + d


def varint(n):
    out = bytearray()
    while n >= 128:
        out.append((n & 127) | 128)
        n >>= 7
    out.append(n)
    return bytes(out)


def encode(img, fmt, quality):
    b = io.BytesIO()
    if fmt == "png":
        img.save(b, "PNG", optimize=True)
    elif fmt == "jpeg":
        img.save(b, "JPEG", quality=quality, optimize=True)
    else:
        img.save(b, "WEBP", quality=quality, method=6)
    return b.getvalue()


def zoom_tiles(src, z):
    """Yields (x, y, image) for every tile of zoom z."""
    n = 2 ** z
    width = TILE * n
    flat = src.resize((width, width // 2), Image.BOX) if src.width != width else src
    a = np.asarray(flat, dtype=np.float32)  # rows: latitude 90 down to -90
    h = a.shape[0]
    # Mercator row m (0 at the top of the world, 0 to width) -> latitude -> source row.
    m = (np.arange(width, dtype=np.float64) + 0.5) / width
    lat = np.degrees(np.arctan(np.sinh(math.pi * (1 - 2 * m))))
    row = (90.0 - lat) / 180.0 * h - 0.5
    row = np.clip(row, 0, h - 1)
    r0 = np.floor(row).astype(np.int64)
    r1 = np.minimum(r0 + 1, h - 1)
    t = (row - r0).astype(np.float32)[:, None, None]
    for y in range(n):
        s0, s1 = y * TILE, (y + 1) * TILE
        band = a[r0[s0:s1]] * (1 - t[s0:s1]) + a[r1[s0:s1]] * t[s0:s1]
        band = np.clip(band + 0.5, 0, 255).astype(np.uint8)
        for x in range(n):
            yield x, y, Image.fromarray(band[:, x * TILE:(x + 1) * TILE], "RGB")


def build(tiles, fmt, maxzoom):
    tiles.sort(key=lambda t: t[0])
    data = b"".join(t[1] for t in tiles)
    entries = []
    off = 0
    for tid, blob in tiles:
        entries.append((tid, off, len(blob)))
        off += len(blob)
    root = bytearray(varint(len(entries)))
    last = 0
    for tid, _, _ in entries:
        root += varint(tid - last)
        last = tid
    for _ in entries:
        root += varint(1)
    for _, _, ln in entries:
        root += varint(ln)
    prev_end = None
    for _, o, ln in entries:
        root += varint(0 if prev_end == o else o + 1)
        prev_end = o + ln
    root = bytes(root)
    meta = b"{}"
    head = bytearray(127)
    head[0:7] = b"PMTiles"
    head[7] = 3
    struct.pack_into("<QQ", head, 8, 127, len(root))
    struct.pack_into("<QQ", head, 24, 127 + len(root), len(meta))
    struct.pack_into("<QQ", head, 40, 127 + len(root) + len(meta), 0)
    struct.pack_into("<QQ", head, 56, 127 + len(root) + len(meta), len(data))
    struct.pack_into("<QQQ", head, 72, len(tiles), len(tiles), len(tiles))
    head[96] = 1  # clustered
    head[97] = 1  # directories: no compression
    head[98] = 1  # tiles: no compression (png, jpeg and webp compress themselves)
    head[99] = TYPES[fmt]
    head[100] = 0
    head[101] = maxzoom
    struct.pack_into("<iiii", head, 102, -1800000000, -850511288, 1800000000, 850511288)
    return bytes(head) + root + meta + data


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("source")
    ap.add_argument("out")
    ap.add_argument("--maxzoom", type=int, default=5)
    ap.add_argument("--format", choices=list(TYPES), default="webp")
    ap.add_argument("--quality", type=int, default=80)
    args = ap.parse_args()
    src = Image.open(args.source).convert("RGB")
    if src.width != 2 * src.height:
        sys.exit(f"{args.source} is {src.size}: the source must be twice as wide as it is tall (the whole world)")
    tiles = []
    for z in range(args.maxzoom + 1):
        total = 0
        for x, y, img in zoom_tiles(src, z):
            blob = encode(img, args.format, args.quality)
            tiles.append((tile_id(z, x, y), blob))
            total += len(blob)
        print(f"zoom {z}: {4 ** z} tiles, {total / 1e6:.2f} MB", flush=True)
    archive = build(tiles, args.format, args.maxzoom)
    with open(args.out, "wb") as f:
        f.write(archive)
    print(f"{args.out}: {len(archive) / 1e6:.2f} MB, {len(tiles)} tiles")


if __name__ == "__main__":
    main()
