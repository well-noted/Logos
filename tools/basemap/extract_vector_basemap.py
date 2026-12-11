"""Extracts the low zooms of a PMTiles v3 vector archive (for example a Protomaps planet build,
https://build.protomaps.com/YYYYMMDD.pmtiles, OpenStreetMap data under the ODbL) into a small archive,
reading only the bytes it needs with HTTP range requests. The same job as `pmtiles extract --maxzoom`
from go-pmtiles, in Python with no dependencies, so no binary is run.

    python extract_vector_basemap.py plan    URL --maxzoom 6
    python extract_vector_basemap.py extract URL OUT.pmtiles --maxzoom 6 [--limit-mb 1024]

`plan` reads the header, the metadata and the directories only and prints each zoom's tile count and
byte size. `extract` then downloads the tiles of zoom 0 to --maxzoom, which sit together at the start of
the data in a clustered archive (tile ids are ordered by zoom first), and writes them with a new
directory. A local file path works as well as a URL.

The output keeps the source's tile and directory compression and its metadata (which names the vector
layers). A map that draws it must show "© OpenStreetMap contributors" (ODbL).
"""
import argparse
import gzip
import json
import struct
import sys
import urllib.request


class Source:
    def __init__(self, where):
        self.where = where
        self.requests = 0
        self.bytes = 0

    def read(self, offset, length):
        self.requests += 1
        self.bytes += length
        if self.where.startswith("http"):
            req = urllib.request.Request(self.where, headers={"Range": f"bytes={offset}-{offset + length - 1}", "User-Agent": "logos-basemap-measure"})
            with urllib.request.urlopen(req, timeout=120) as r:
                data = r.read()
        else:
            with open(self.where, "rb") as f:
                f.seek(offset)
                data = f.read(length)
        if len(data) != length:
            raise SystemExit(f"asked for {length} bytes at {offset}, got {len(data)}")
        return data


def u64(b, at):
    return struct.unpack_from("<Q", b, at)[0]


def varints(b):
    at = 0

    def one():
        nonlocal at
        out = 0
        shift = 0
        while True:
            c = b[at]
            at += 1
            out |= (c & 0x7F) << shift
            if not c & 0x80:
                return out
            shift += 7

    return one


def parse_dir(b):
    one = varints(b)
    n = one()
    es = [[0, 0, 0, 0] for _ in range(n)]  # tile id, offset, length, run length
    last = 0
    for e in es:
        last += one()
        e[0] = last
    for e in es:
        e[3] = one()
    for e in es:
        e[2] = one()
    for i, e in enumerate(es):
        o = one()
        e[1] = es[i - 1][1] + es[i - 1][2] if o == 0 and i > 0 else o - 1
    return es


def tile_zoom(tid):
    z = 0
    acc = 0
    while True:
        n = 4 ** z
        if tid < acc + n:
            return z
        acc += n
        z += 1


def first_id(z):
    return sum(4 ** i for i in range(z))


def varint(n):
    out = bytearray()
    while n >= 128:
        out.append((n & 127) | 128)
        n >>= 7
    out.append(n)
    return bytes(out)


def unpack(blob, comp):
    return gzip.decompress(blob) if comp == 2 else blob


def pack(blob, comp):
    return gzip.compress(blob, 9) if comp == 2 else blob


def load(src, maxid):
    head = src.read(0, 127)
    if head[:7] != b"PMTiles" or head[7] != 3:
        sys.exit("not a PMTiles v3 archive")
    root_off, root_len = u64(head, 8), u64(head, 16)
    meta_off, meta_len = u64(head, 24), u64(head, 32)
    leaf_off = u64(head, 40)
    data_off = u64(head, 56)
    icomp = head[97]
    entries = []

    def walk(off, length, depth=0):
        es = parse_dir(unpack(src.read(off, length), icomp))
        for i, e in enumerate(es):
            if e[0] > maxid:
                break
            if e[3] > 0:
                entries.append(e)
            elif depth < 3:
                walk(leaf_off + e[1], e[2], depth + 1)

    walk(root_off, root_len)
    meta = unpack(src.read(meta_off, meta_len), icomp) if meta_len else b"{}"
    return head, entries, meta, data_off


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("mode", choices=["plan", "extract"])
    ap.add_argument("source")
    ap.add_argument("out", nargs="?")
    ap.add_argument("--maxzoom", type=int, default=6)
    ap.add_argument("--limit-mb", type=int, default=1024)
    args = ap.parse_args()
    src = Source(args.source)
    maxid = first_id(args.maxzoom + 1) - 1
    head, entries, meta, data_off = load(src, maxid)
    entries = [e for e in entries if e[0] <= maxid]
    entries.sort()
    for e in entries:
        e[3] = min(e[3], maxid - e[0] + 1)  # a run that goes on into a higher zoom is cut at the last wanted tile
    print(f"tile type {head[99]}, tile compression {head[98]}, directory compression {head[97]}, zooms {head[100]} to {head[101]}")
    per = {}
    for e in entries:
        for k in range(e[3]):
            z = tile_zoom(e[0] + k)
            c = per.setdefault(z, [0, 0])
            c[0] += 1
            c[1] += e[2] if k == 0 else 0
    run = 0
    for z in sorted(per):
        run += per[z][1]
        print(f"zoom {z}: {per[z][0]} tiles, {per[z][1] / 1e6:.2f} MB (cumulative {run / 1e6:.2f} MB)")
    try:
        layers = [l["id"] for l in json.loads(meta).get("vector_layers", [])]
        print("vector layers:", ", ".join(layers))
    except Exception:
        pass
    print(f"read so far: {src.requests} requests, {src.bytes / 1e6:.2f} MB")
    if args.mode == "plan":
        return
    if not args.out:
        sys.exit("extract needs an output file")
    start = min(e[1] for e in entries)
    end = max(e[1] + e[2] for e in entries)
    if (end - start) > args.limit_mb * 1024 * 1024:
        sys.exit(f"the tiles span {(end - start) / 1e6:.0f} MB, over the {args.limit_mb} MB limit; nothing downloaded")
    # Download the span in pieces of at most 32 MB.
    chunks = []
    at = start
    while at < end:
        n = min(32 * 1024 * 1024, end - at)
        chunks.append(src.read(data_off + at, n))
        at += n
        print(f"downloaded {(at - start) / 1e6:.1f} of {(end - start) / 1e6:.1f} MB", flush=True)
    span = b"".join(chunks)
    # Write each tile once, in tile-id order, with new offsets.
    tiles = bytearray()
    out_entries = []
    seen = {}
    for e in entries:
        blob = span[e[1] - start:e[1] - start + e[2]]
        key = (e[1], e[2])
        if key not in seen:
            seen[key] = len(tiles)
            tiles += blob
        out_entries.append((e[0], seen[key], e[2], e[3]))
    icomp = head[97]
    d = bytearray(varint(len(out_entries)))
    last = 0
    for e in out_entries:
        d += varint(e[0] - last)
        last = e[0]
    for e in out_entries:
        d += varint(e[3])
    for e in out_entries:
        d += varint(e[2])
    prev_end = None
    for e in out_entries:
        d += varint(0 if prev_end == e[1] else e[1] + 1)
        prev_end = e[1] + e[2]
    root = pack(bytes(d), icomp)
    metadata = pack(meta, icomp)
    h = bytearray(head)
    struct.pack_into("<QQ", h, 8, 127, len(root))
    struct.pack_into("<QQ", h, 24, 127 + len(root), len(metadata))
    struct.pack_into("<QQ", h, 40, 127 + len(root) + len(metadata), 0)
    struct.pack_into("<QQ", h, 56, 127 + len(root) + len(metadata), len(tiles))
    addressed = sum(e[3] for e in out_entries)
    struct.pack_into("<QQQ", h, 72, addressed, len(out_entries), len(seen))
    h[101] = args.maxzoom
    with open(args.out, "wb") as f:
        f.write(bytes(h) + root + metadata + bytes(tiles))
    print(f"{args.out}: {(127 + len(root) + len(metadata) + len(tiles)) / 1e6:.2f} MB, {addressed} tiles; {src.requests} requests, {src.bytes / 1e6:.1f} MB read")


if __name__ == "__main__":
    main()
