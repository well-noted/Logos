"""Makes glo30_like.tif: a tiny GeoTIFF in the layout of the Copernicus DEM GLO-30 files.

Tiled (32 x 32), DEFLATE compressed with the floating-point predictor (PREDICTOR=3), f32
samples, WGS 84 geographic, with GDAL_NODATA. Only the standard library is used. Run:

    python make_cog_fixture.py glo30_like.tif

The values are 500 + col + 2 * row, and the cell at column 5, row 7 is the no-data value
-32768. The image is 64 x 48 cells of 0.0005 degrees, its north-west corner at 10.0 E, 41.0 N.
"""

import struct
import sys
import zlib

W, H, TW, TH = 64, 48, 32, 32
CELL, WEST, NORTH = 0.0005, 10.0, 41.0
NODATA = -32768.0


def value(col, row):
    return NODATA if (col, row) == (5, 7) else 500.0 + col + 2.0 * row


def encode_tile(tx, ty):
    out = bytearray()
    for r in range(TH):
        row = ty * TH + r
        floats = [value(tx * TW + c, row) if row < H else 0.0 for c in range(TW)]
        raw = b"".join(struct.pack("<f", f) for f in floats)
        # Floating-point predictor: byte planes, most significant byte first ...
        planes = bytearray(4 * TW)
        for x in range(TW):
            for b in range(4):
                planes[b * TW + x] = raw[x * 4 + (3 - b)]
        # ... then each byte minus the one before it.
        for i in range(len(planes) - 1, 0, -1):
            planes[i] = (planes[i] - planes[i - 1]) & 0xFF
        out += planes
    return zlib.compress(bytes(out))


def main(path):
    tiles = [encode_tile(tx, ty) for ty in range((H + TH - 1) // TH) for tx in range(W // TW)]
    data = b"".join(tiles)
    header = 8
    offsets, pos = [], header
    for t in tiles:
        offsets.append(pos)
        pos += len(t)
    ifd_at = pos + (pos & 1)
    nodata = b"-32768\x00"
    scale = struct.pack("<3d", CELL, CELL, 0.0)
    tie = struct.pack("<6d", 0.0, 0.0, 0.0, WEST, NORTH, 0.0)
    keys = struct.pack("<16H", 1, 1, 0, 3, 1024, 0, 1, 2, 1025, 0, 1, 1, 2048, 0, 1, 4326)
    counts = struct.pack("<%dI" % len(tiles), *[len(t) for t in tiles])
    offs = struct.pack("<%dI" % len(tiles), *offsets)
    # (tag, type, count, payload); payloads over 4 bytes go after the directory.
    entries = [
        (256, 4, 1, struct.pack("<I", W)),
        (257, 4, 1, struct.pack("<I", H)),
        (258, 3, 1, struct.pack("<H", 32)),
        (259, 3, 1, struct.pack("<H", 8)),
        (262, 3, 1, struct.pack("<H", 1)),
        (277, 3, 1, struct.pack("<H", 1)),
        (317, 3, 1, struct.pack("<H", 3)),
        (322, 4, 1, struct.pack("<I", TW)),
        (323, 4, 1, struct.pack("<I", TH)),
        (324, 4, len(tiles), offs),
        (325, 4, len(tiles), counts),
        (339, 3, 1, struct.pack("<H", 3)),
        (33550, 12, 3, scale),
        (33922, 12, 6, tie),
        (34735, 3, 16, keys),
        (42113, 2, len(nodata), nodata),
    ]
    ifd_size = 2 + 12 * len(entries) + 4
    extra_at = ifd_at + ifd_size
    body, extra = bytearray(), bytearray()
    for tag, typ, count, payload in entries:
        if len(payload) <= 4:
            value_field = payload.ljust(4, b"\x00")
        else:
            value_field = struct.pack("<I", extra_at + len(extra))
            extra += payload + (b"\x00" if len(payload) & 1 else b"")
        body += struct.pack("<HHI", tag, typ, count) + value_field
    ifd = struct.pack("<H", len(entries)) + bytes(body) + struct.pack("<I", 0)
    with open(path, "wb") as f:
        f.write(b"II" + struct.pack("<HI", 42, ifd_at))
        f.write(data)
        f.write(b"\x00" * (ifd_at - pos))
        f.write(ifd)
        f.write(extra)


if __name__ == "__main__":
    main(sys.argv[1])
