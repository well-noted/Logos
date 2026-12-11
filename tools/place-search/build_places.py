"""Builds app/src/placesearch/places.txt from Natural Earth's populated places (public domain).

Usage: python -I tools/place-search/build_places.py ne_10m_populated_places_simple.zip app/src/placesearch/places.txt
Natural Earth, 1:10m Cultural Vectors, Populated Places (simple), version 4.1.0 (naturalearthdata.com).
"""
import io, struct, sys, zipfile, hashlib

zpath, out = sys.argv[1], sys.argv[2]
z = zipfile.ZipFile(zpath)
f = z.read("ne_10m_populated_places_simple.dbf")
n, hl, rl = struct.unpack("<xxxxIHH", f[:12])
fields, o = [], 32
while f[o] != 0x0D:
    fields.append((f[o:o + 11].split(b"\0")[0].decode(), f[o + 16]))
    o += 32
rows = []
for i in range(n):
    r = f[hl + i * rl: hl + (i + 1) * rl]
    p, d = 1, {}
    for nm, ln in fields:
        d[nm] = r[p:p + ln].decode("utf-8").strip()
        p += ln
    rows.append(d)

countries, regions, places = [], [], []
cidx, ridx = {}, {}
def intern(table, index, s):
    if s not in index:
        index[s] = len(table)
        table.append(s)
    return index[s]
for d in rows:
    name = d["name"]
    if not name or "|" in name:
        continue
    c = intern(countries, cidx, d["adm0name"])
    r = intern(regions, ridx, d["adm1name"])
    places.append((name, r, c, round(float(d["latitude"]), 2), round(float(d["longitude"]), 2), int(float(d["pop_max"] or 0))))
places.sort(key=lambda t: (-t[5], t[0]))
lines = ["#countries"] + countries + ["#regions"] + regions + ["#places"]
for nm, r, c, la, lo, pop in places:
    lines.append(f"{nm}|{r}|{c}|{la:g}|{lo:g}|{pop}")
with open(out, "w", encoding="utf-8", newline="\n") as fh:
    fh.write("\n".join(lines) + "\n")
data = open(out, "rb").read()
print(len(places), "places,", len(countries), "countries,", len(regions), "regions,", len(data), "bytes, sha256", hashlib.sha256(data).hexdigest())
