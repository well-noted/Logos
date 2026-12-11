"""Make the two worlds' grids from the raw downloads: elevation (mean of Copernicus GLO-30 cells),
land cover (majority of ESA WorldCover cells), the Lytton Creek fire's perimeter and origin (2021),
and the BC Wildfire Service's 1941 fire perimeters. One value per 100 m patch, in WGS 84 / UTM
zone 10N, written as ESRI ASCII grids (with .prj) and CSV tables, each with a <file name>.dictionary.toml (elevation.asc.dictionary.toml).

    python -I prepare_world.py <raw folder> <examples/heatwave-fires/data>

The raw folder is outside the repository (fetch_open.py fills it, with manifest.json beside it).
Run with -I; the user's site-packages are added explicitly so numpy, tifffile and shapely load.
"""
import site

site.addsitedir(site.getusersitepackages())

import datetime  # noqa: E402
import hashlib  # noqa: E402
import json  # noqa: E402
import math  # noqa: E402
import pathlib  # noqa: E402
import sys  # noqa: E402

import numpy as np  # noqa: E402
import shapely  # noqa: E402
from shapely.geometry import shape  # noqa: E402
from shapely.ops import transform  # noqa: E402

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import geotiff  # noqa: E402
import lcc  # noqa: E402
import tifffile  # noqa: E402
import utm  # noqa: E402

ZONE = 10
CELL = 100.0
WORLDS = {
    # lat south, lat north, lon west, lon east: chosen to hold the Lytton Creek fire's whole
    # perimeter (50.15 to 50.43 N, 121.66 to 120.88 W) with a margin, and on the North Shore the
    # 1941 fires from Howe Sound to Indian Arm and Coquitlam (BCWS 1941 perimeters).
    "lytton": (50.10, 50.47, -121.72, -120.82),
    "north-shore": (49.28, 49.52, -123.30, -122.70),
}
PRJ = ('PROJCS["WGS_1984_UTM_Zone_10N",GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",SPHEROID["WGS_1984",'
       '6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],'
       'PROJECTION["Transverse_Mercator"],PARAMETER["False_Easting",500000.0],PARAMETER["False_Northing",0.0],'
       'PARAMETER["Central_Meridian",-123.0],PARAMETER["Scale_Factor",0.9996],PARAMETER["Latitude_Of_Origin",0.0],'
       'UNIT["Meter",1.0]]')
CRS = "WGS 84 / UTM zone 10N (EPSG:32610)"
WORLDCOVER_CLASSES = {10: "tree cover", 20: "shrubland", 30: "grassland", 40: "cropland", 50: "built-up",
                      60: "bare / sparse vegetation", 70: "snow and ice", 80: "permanent water bodies",
                      90: "herbaceous wetland", 95: "mangroves", 100: "moss and lichen"}


def envelope(box):
    s, n, w, e = box
    lat = np.array([s, s, n, n, s, n])
    lon = np.array([w, e, w, e, (w + e) / 2, (w + e) / 2])
    x, y = utm.forward(lat, lon, ZONE)
    x0, x1 = math.floor(x.min() / CELL) * CELL, math.ceil(x.max() / CELL) * CELL
    y0, y1 = math.floor(y.min() / CELL) * CELL, math.ceil(y.max() / CELL) * CELL
    return x0, x1, y0, y1


def bin_points(env, x, y):
    """Patch index (row from the north, row-major) of each point, or -1 outside."""
    x0, x1, y0, y1 = env
    w, h = int(round((x1 - x0) / CELL)), int(round((y1 - y0) / CELL))
    col = np.floor((x - x0) / CELL).astype(np.int64)
    row = np.floor((y1 - y) / CELL).astype(np.int64)
    ok = (col >= 0) & (col < w) & (row >= 0) & (row < h)
    return np.where(ok, row * w + col, -1), w, h


def tiles_for(kind, raw):
    return sorted((raw / kind).glob("*.tif"))


def elevation(env, box, raw):
    w, h = int(round((env[1] - env[0]) / CELL)), int(round((env[3] - env[2]) / CELL))
    total = np.zeros(w * h)
    count = np.zeros(w * h, dtype=np.int64)
    s, n, wl, el = box
    pad = 0.02
    used = []
    for path in tiles_for("copernicus-dem", raw):
        g = geotiff.Grid(path)
        # PixelIsPoint: the first pixel's center is at the tie point
        r0 = max(0, int(math.floor((g.north - (n + pad)) / g.dy)))
        r1 = min(g.height, int(math.ceil((g.north - (s - pad)) / g.dy)) + 1)
        c0 = max(0, int(math.floor(((wl - pad) - g.west) / g.dx)))
        c1 = min(g.width, int(math.ceil(((el + pad) - g.west) / g.dx)) + 1)
        if r0 >= r1 or c0 >= c1:
            continue
        used.append(path.name)
        z = g.window(r0, r1, c0, c1).astype(np.float64)
        rows = np.arange(r0, r1)
        cols = np.arange(c0, c1)
        lat = g.north - rows * g.dy
        lon = g.west + cols * g.dx
        for i, la in enumerate(lat):
            x, y = utm.forward(np.full(len(lon), la), lon, ZONE)
            idx, _, _ = bin_points(env, x, y)
            ok = idx >= 0
            total += np.bincount(idx[ok], weights=z[i, ok], minlength=w * h)
            count += np.bincount(idx[ok], minlength=w * h)
    assert count.min() > 0, "a patch with no DEM cell"
    mean = np.round(total / count, 2)
    return mean.reshape(h, w), w, h, used, int(count.min()), int(count.max())


def landcover(env, box, raw):
    w, h = int(round((env[1] - env[0]) / CELL)), int(round((env[3] - env[2]) / CELL))
    codes = sorted(WORLDCOVER_CLASSES)
    lut = np.full(256, -1, dtype=np.int64)
    for k, c in enumerate(codes):
        lut[c] = k
    counts = np.zeros((w * h) * len(codes), dtype=np.int64)
    s, n, wl, el = box
    pad = 0.02
    used = []
    for path in tiles_for("worldcover", raw):
        g = geotiff.Grid(path)
        # PixelIsArea: pixel centers half a cell in from the corner tie point
        r0 = max(0, int(math.floor((g.north - (n + pad)) / g.dy)))
        r1 = min(g.height, int(math.ceil((g.north - (s - pad)) / g.dy)))
        c0 = max(0, int(math.floor(((wl - pad) - g.west) / g.dx)))
        c1 = min(g.width, int(math.ceil(((el + pad) - g.west) / g.dx)))
        if r0 >= r1 or c0 >= c1:
            continue
        used.append(path.name)
        lon = g.west + (np.arange(c0, c1) + 0.5) * g.dx
        for rs in range(r0, r1, 256):
            re_ = min(r1, rs + 256)
            block = g.window(rs, re_, c0, c1)
            for i in range(re_ - rs):
                la = g.north - (rs + i + 0.5) * g.dy
                x, y = utm.forward(np.full(len(lon), la), lon, ZONE)
                idx, _, _ = bin_points(env, x, y)
                cls = lut[block[i]]
                ok = (idx >= 0) & (cls >= 0)
                counts += np.bincount(idx[ok] * len(codes) + cls[ok], minlength=counts.size)
    counts = counts.reshape(w * h, len(codes))
    assert counts.sum(axis=1).min() > 0, "a patch with no land cover cell"
    major = np.array(codes)[np.argmax(counts, axis=1)]  # ties go to the lowest code
    return major.reshape(h, w), used


# The national FBP fuel type grid's codes (NRCan 2026, 30 m, SCANFI 2.0). Labels from the CWFIS
# style of the same coding (cffdrs_fbp_fuel_types SLD, GetStyles, fetched 2026-11-16) and the
# dataset record 851e6a27-a250-41e6-9cd0-d7ff96455dd6. (FBP type, percent conifer for M-1/M-2, burns?)
FBP_CODES = {
    1: ("C-1", None, True, "C-1 Spruce-Lichen Woodland"),
    2: ("C-2", None, True, "C-2 Boreal Spruce"),
    3: ("C-3", None, True, "C-3 Mature Jack or Lodgepole Pine"),
    4: ("C-4", None, True, "C-4 Immature Jack or Lodgepole Pine"),
    5: ("C-5", None, True, "C-5 Red and White Pine"),
    7: ("C-7", None, True, "C-7 Ponderosa Pine / Douglas Fir"),
    11: ("D-1", None, True, "D-1 Leafless Aspen"),
    13: ("D-1", None, True, "D-1/D-2 Aspen in the CWFIS legend; the 2026 record says value 13 is vegetated fuel with no effective FBP match. Mapped to D-1 here: a decision for the model"),
    31: ("O-1a", None, True, "O-1a Matted Grass"),
    101: ("non-fuel", None, False, "Non-fuel"),
    102: ("water", None, False, "Water"),
    105: ("non-fuel", None, False, "Vegetated Non-Fuel"),
    415: ("M-1", 15, True, "M-1 Boreal Mixedwood - Leafless (15% Conifer)"),
    625: ("M-1/M-2", 25, True, "M-1/M-2 Boreal Mixedwood - Green (25% Conifer)"),
    650: ("M-1/M-2", 50, True, "M-1/M-2 Boreal Mixedwood - Green (50% Conifer)"),
    675: ("M-1/M-2", 75, True, "M-1/M-2 Boreal Mixedwood - Green (75% Conifer)"),
}


def fuels(env, world, raw):
    """Majority of the 30 m national FBP fuel cells (EPSG:3978, pixel is area) whose centers fall in
    each patch, ties to the lowest code."""
    w, h = int(round((env[1] - env[0]) / CELL)), int(round((env[3] - env[2]) / CELL))
    path = raw / "nrcan-fbp-fuels" / f"fbp30m2026-{world}-envelope.tif"
    t = tifffile.TiffFile(path)
    page = t.pages[0]
    a = page.asarray()
    sx, sy, _ = page.tags[33550].value
    _, _, _, x0, y0, _ = page.tags[33922].value
    codes = sorted(set(int(v) for v in np.unique(a)))
    lut = {c: k for k, c in enumerate(codes)}
    idx_of = np.vectorize(lambda v: lut[int(v)])
    counts = np.zeros((w * h) * len(codes), dtype=np.int64)
    xs = x0 + (np.arange(a.shape[1]) + 0.5) * sx
    for r in range(a.shape[0]):
        y = y0 - (r + 0.5) * sy
        lat, lon = lcc.inverse(xs, np.full(len(xs), y))
        ex, ny = utm.forward(lat, lon, ZONE)
        idx, _, _ = bin_points(env, ex, ny)
        cls = idx_of(a[r])
        ok = idx >= 0
        counts += np.bincount(idx[ok] * len(codes) + cls[ok], minlength=counts.size)
    counts = counts.reshape(w * h, len(codes))
    assert counts.sum(axis=1).min() > 0, "a patch with no fuel cell"
    major = np.array(codes)[np.argmax(counts, axis=1)]
    return major.reshape(h, w), path.name, counts.sum(axis=1).min(), counts.sum(axis=1).max()


def horn_stats(z):
    """Percent slope by the fire-spread spec's rule (Horn 1981, edge estimates on), for the dictionary."""
    h, w = z.shape
    zx = np.empty_like(z)
    zy = np.empty_like(z)
    for r in range(h):
        for c in range(w):
            e = z[r, c]

            def at(dr, dc):
                rr, cc = r + dr, c + dc
                return z[rr, cc] if 0 <= rr < h and 0 <= cc < w else e
            a, b, c_ = at(-1, -1), at(-1, 0), at(-1, 1)
            d, f = at(0, -1), at(0, 1)
            g, hh, i = at(1, -1), at(1, 0), at(1, 1)
            zx[r, c] = ((c_ + 2.0 * f + i) - (a + 2.0 * d + g)) / (8.0 * CELL)
            zy[r, c] = ((a + 2.0 * b + c_) - (g + 2.0 * hh + i)) / (8.0 * CELL)
    gs = 100.0 * np.sqrt(zx * zx + zy * zy)
    return gs


def project_geom(geom):
    return transform(lambda x, y, z=None: utm.forward(np.asarray(y), np.asarray(x), ZONE), geom)


def patch_centers(env):
    x0, x1, y0, y1 = env
    w, h = int(round((x1 - x0) / CELL)), int(round((y1 - y0) / CELL))
    xs = x0 + (np.arange(w) + 0.5) * CELL
    ys = y1 - (np.arange(h) + 0.5) * CELL
    return np.meshgrid(xs, ys)


def write_asc(path, grid, env, fmt, nodata=-9999):
    h, w = grid.shape
    lines = [f"ncols {w}", f"nrows {h}", f"xllcorner {int(env[0])}", f"yllcorner {int(env[2])}",
             f"cellsize {int(CELL)}", f"NODATA_value {nodata}"]
    for row in grid:
        lines.append(" ".join(fmt(v) for v in row))
    data = ("\n".join(lines) + "\n").encode("utf-8")
    path.write_bytes(data)
    path.with_suffix(".prj").write_bytes(PRJ.encode("utf-8"))
    return hashlib.sha256(data).hexdigest()


def fmt_elev(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s == "-0" else s


def toml_str(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def write_dict(path, fields, derived, sources, columns=None, extra=""):
    out = []
    for k, v in fields.items():
        out.append(f"{k} = {toml_str(v) if isinstance(v, str) else v}")
    out.append("")
    out.append("[derived]")
    for k, v in derived.items():
        out.append(f"{k} = {toml_str(v) if isinstance(v, str) else json.dumps(v)}")
    for s in sources:
        out.append("")
        out.append("[[derived.sources]]")
        for k, v in s.items():
            out.append(f"{k} = {toml_str(v) if isinstance(v, str) else v}")
    for col in columns or []:
        out.append("")
        out.append("[[column]]")
        for k, v in col.items():
            out.append(f"{k} = {toml_str(v)}")
    if extra:
        out.append("")
        out.append(extra.rstrip("\n"))
    path.write_bytes(("\n".join(out) + "\n").encode("utf-8"))


def source_entries(manifest, keys):
    out = []
    for k in keys:
        m = manifest[k]
        out.append({"file": k, "url": m["url"], "retrieved": m["retrieved"], "bytes": m["bytes"], "sha256": m["sha256"]})
    return out


def main():
    raw = pathlib.Path(sys.argv[1])
    out_root = pathlib.Path(sys.argv[2])
    manifest = json.loads((raw.parent / "manifest.json").read_text())
    perims_1941 = json.loads((raw / "bcws-perimeters" / "1941-both-windows.geojson").read_text())["features"]
    lytton_perim = json.loads((raw / "bcws-perimeters" / "K71086-2021.geojson").read_text())["features"][0]
    lytton_origin = json.loads((raw / "bcws-incidents" / "K71086-2021.geojson").read_text())["features"][0]
    by = "examples/heatwave-fires/tools/prepare_world.py"
    summary = {}
    for world, box in WORLDS.items():
        out = out_root / world
        out.mkdir(parents=True, exist_ok=True)
        env = envelope(box)
        place = (f"{CRS}; patches of 100 m; envelope (xmin, xmax, ymin, ymax) = "
                 f"[{env[0]:.0f}, {env[1]:.0f}, {env[2]:.0f}, {env[3]:.0f}] m; "
                 f"from the box {box[0]} to {box[1]} N, {-box[2]} to {-box[3]} W")
        z, w, h, dem_used, cmin, cmax = elevation(env, box, raw)
        sha = write_asc(out / "elevation.asc", z, env, fmt_elev)
        gs = horn_stats(z)
        write_dict(out / "elevation.asc.dictionary.toml", {
            "description": (f"Elevation of the {world} window: one value per 100 m patch ({w} by {h}), the mean of the "
                            f"Copernicus GLO-30 cells whose centers fall in the patch ({cmin} to {cmax} cells), in meters "
                            "to the centimeter. Row 1 is the north edge. GLO-30 is a surface model (2011 to 2015): in "
                            "forest it is the top of the canopy, not the ground, which adds slope at forest edges. The fire "
                            "model takes slope from this grid by Horn's rule with edge estimates (fire-spread-spec.md, "
                            f"section 4): percent slope here ranges from {gs.min():.1f} to {gs.max():.1f}, mean {gs.mean():.1f}."),
            "source": "Copernicus DEM GLO-30 Public (produced by DLR and Airbus, provided under COPERNICUS by the European Union and ESA)",
            "format": "ESRI ASCII grid",
            "crs": CRS,
            "units": "m",
            "place": place,
            "license": "Copernicus DEM licence: GLO-30 Public is free of charge for the general public, with the producers credited (https://dataspace.copernicus.eu/explore-data/data-collections/copernicus-contributing-missions/collections-description/COP-DEM)",
            "error": "GLO-30's specified absolute vertical accuracy is better than 4 m (90% linear error) (to verify against the product handbook); the canopy surface adds more under forest; averaging to 100 m smooths both.",
        }, {"by": by, "resampling": "mean of source cells (pixel-is-point centers) inside each patch", "output_sha256": sha},
            source_entries(manifest, [f"copernicus-dem/{n}" for n in dem_used]))
        lc, wc_used = landcover(env, box, raw)
        sha = write_asc(out / "landcover.asc", lc, env, lambda v: str(int(v)))
        present = {int(k): int(v) for k, v in zip(*np.unique(lc, return_counts=True))}
        write_dict(out / "landcover.asc.dictionary.toml", {
            "description": (f"Land cover of the {world} window: one ESA WorldCover 2021 class code per 100 m patch, the "
                            "majority of the 10 m cells whose centers fall in the patch (ties to the lowest code). Patches "
                            "per class: " + ", ".join(f"{k} {WORLDCOVER_CLASSES[k]} {v}" for k, v in present.items())
                            + ". Context only: the model's fuel layer is fuels.asc (the national FBP fuel type grid)."),
            "source": "ESA WorldCover 10 m 2021 v200 (Zanaga et al. 2022, doi:10.5281/zenodo.7254221)",
            "format": "ESRI ASCII grid",
            "crs": CRS,
            "units": "class code",
            "place": place,
            "license": "CC BY 4.0: (c) ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium",
            "error": "WorldCover v200's reported global overall accuracy is about 77% (to verify against the v200 validation report); majority resampling to 100 m drops small patches of any class.",
        }, {"by": by, "resampling": "majority of source cells (pixel-is-area centers) inside each patch, ties to the lowest code",
            "output_sha256": sha}, source_entries(manifest, [f"worldcover/{n}" for n in wc_used]),
            extra="[classes]\n" + "\n".join(f'"{k}" = {toml_str(v)}' for k, v in WORLDCOVER_CLASSES.items()))
        fu, fu_file, fmin, fmax = fuels(env, world, raw)
        sha = write_asc(out / "fuels.asc", fu, env, lambda v: str(int(v)))
        present = {int(k): int(v) for k, v in zip(*np.unique(fu, return_counts=True))}
        agree_water = int(((fu == 102) & (lc == 80)).sum())
        write_dict(out / "fuels.asc.dictionary.toml", {
            "description": (f"FBP fuel type of the {world} window: one code of the national FBP fuel type grid per 100 m "
                            f"patch, the majority of the 30 m cells whose centers fall in the patch ({fmin} to {fmax} "
                            "cells; ties to the lowest code). The 2026 edition, which includes burned areas up to 2025: "
                            "inside the Lytton Creek fire's perimeter it shows the land after the 2021 fire, not the "
                            "fuels that burned (a pre-fire edition is not published as open data). Today's fuels stand "
                            "in for 1941. Patches per code: " + ", ".join(f"{k} {v}" for k, v in present.items())
                            + f". As a check of the two projections, {agree_water} patches are water in both this grid "
                            "and WorldCover."),
            "source": "Natural Resources Canada, Canadian Forest Service: Canadian National Fire Behaviour Prediction (FBP) Fuel Type (FT) Layer, 2026, 30 m (from SCANFI 2.0), WCS coverage fbp30m2026wcs",
            "format": "ESRI ASCII grid",
            "crs": CRS,
            "units": "fuel code (see [codes])",
            "place": place,
            "license": "Open Government Licence - Canada (https://open.canada.ca/en/open-government-licence-canada), per the open.canada.ca record 851e6a27-a250-41e6-9cd0-d7ff96455dd6",
            "error": "Accuracy is not stated in the dataset record. The grid is a national product from forest inventory (SCANFI) and rules; slash (S-1 to S-3) and C-6 are not represented; code 13 is vegetation with no effective FBP match (see [codes]). EPSG:3978 (NAD83) was taken as WGS 84, about 1 m apart here. Majority resampling to 100 m drops small patches.",
        }, {"by": by, "resampling": "majority of source cells (pixel-is-area centers, EPSG:3978 to UTM 10N through lcc.py and utm.py) inside each patch, ties to the lowest code",
            "output_sha256": sha}, source_entries(manifest, [f"nrcan-fbp-fuels/{fu_file}"]),
            extra="[codes]\n" + "\n".join(
                f'"{k}" = {{ fbp = {toml_str(v[0])}, percent_conifer = {v[1] if v[1] is not None else -1}, burns = {str(v[2]).lower()}, label = {toml_str(v[3])} }}'
                for k, v in FBP_CODES.items()))
        px, py = patch_centers(env)
        # 1941 perimeters inside the window
        rows = []
        fires = np.zeros((h, w), dtype=np.int64)
        feats = []
        for f in perims_1941:
            g = project_geom(shape(f["geometry"]))
            inside = shapely.contains_xy(g, px, py)
            if inside.any():
                feats.append((f["properties"], g, inside))
        feats.sort(key=lambda t: (t[0]["FIRE_DATE"] or "", str(t[0]["FIRE_NUMBER"]), t[0]["OBJECTID"]))
        for k, (pr, g, inside) in enumerate(feats, start=1):
            new = inside & (fires == 0)
            fires[new] = k
            c = g.centroid
            rows.append([k, pr["FIRE_NUMBER"], pr["FIRE_DATE"][:10] if pr["FIRE_DATE"] else "", pr["FIRE_CAUSE"],
                         pr["FIRE_SIZE_HECTARES"], int(inside.sum()), round(c.x, 1), round(c.y, 1),
                         int(math.floor((c.x - env[0]) / CELL)), int(math.floor((c.y - env[2]) / CELL))])
        sha_g = write_asc(out / "fires-1941.asc", fires, env, lambda v: str(int(v)))
        table = "id,fire_number,fire_date,cause,size_ha_recorded,patches_inside,centroid_x_m,centroid_y_m,centroid_pxcor,centroid_pycor\n"
        table += "".join(",".join(str(v) for v in r) + "\n" for r in rows)
        (out / "fires-1941.csv").write_bytes(table.encode("utf-8"))
        perim_key = ["bcws-perimeters/1941-both-windows.geojson"]
        common = {
            "source": "BC Wildfire Service, Fire Perimeters - Historical (WHSE_LAND_AND_NATURAL_RESOURCE.PROT_HISTORICAL_FIRE_POLYS_SP)",
            "crs": CRS, "place": place,
            "license": "Open Government Licence - British Columbia (https://www2.gov.bc.ca/gov/content?id=A519A56BC2BF44E4A008B33FCF527F61)",
            "error": "Not stated in the layer. 1941 perimeters were mapped by the Forest Service of the day, by methods not recorded here; some records carry a 2007 load date in FIRE_DATE (a data-entry date, not the fire's). Patches are inside if their centers are.",
        }
        write_dict(out / "fires-1941.asc.dictionary.toml", dict(
            description=(f"The 1941 fire perimeters the BC Wildfire Service holds inside the {world} window, as a grid of "
                         "fire ids (0 = no 1941 fire; where two overlap, the earlier keeps the patch). The table "
                         "fires-1941.csv gives each id's record."),
            format="ESRI ASCII grid", units="fire id", **common),
            {"by": by, "rasterizing": "patch center inside the polygon", "output_sha256": sha_g},
            source_entries(manifest, perim_key))
        write_dict(out / "fires-1941.csv.dictionary.toml", dict(
            description=f"One row per 1941 fire perimeter inside the {world} window, ids as in fires-1941.asc.",
            format="csv", units="see columns", **common),
            {"by": by, "rows": len(rows), "output_sha256": hashlib.sha256(table.encode()).hexdigest()},
            source_entries(manifest, perim_key), columns=[
                {"name": "id", "type": "integer", "description": "The id in fires-1941.asc, in order of fire date."},
                {"name": "fire_number", "type": "string", "description": "BCWS FIRE_NUMBER."},
                {"name": "fire_date", "type": "date", "description": "BCWS FIRE_DATE (2007-05-16 is a load date, not the fire's)."},
                {"name": "cause", "type": "string", "description": "BCWS FIRE_CAUSE (Lightning or Person)."},
                {"name": "size_ha_recorded", "type": "number", "unit": "ha", "description": "BCWS FIRE_SIZE_HECTARES."},
                {"name": "patches_inside", "type": "integer", "unit": "ha", "description": "Patches (1 ha each) whose centers are inside."},
                {"name": "centroid_x_m", "type": "number", "unit": "m", "description": "Polygon centroid, UTM 10N easting."},
                {"name": "centroid_y_m", "type": "number", "unit": "m", "description": "Polygon centroid, UTM 10N northing."},
                {"name": "centroid_pxcor", "type": "integer", "description": "Patch column of the centroid, from the west, 0-based."},
                {"name": "centroid_pycor", "type": "integer", "description": "Patch row of the centroid, from the south, 0-based."},
            ])
        info = {"width": w, "height": h, "envelope": env, "fires_1941": len(rows), "slope_mean": float(gs.mean())}
        if world == "lytton":
            g = project_geom(shape(lytton_perim["geometry"]))
            inside = shapely.contains_xy(g, px, py)
            sha_p = write_asc(out / "perimeter-2021.asc", inside.astype(int), env, lambda v: str(int(v)))
            pr = lytton_perim["properties"]
            write_dict(out / "perimeter-2021.asc.dictionary.toml", {
                "description": (f"The Lytton Creek fire (BCWS K71086, 2021) as mapped: 1 where the patch center is inside the "
                                f"final perimeter, else 0. {int(inside.sum())} patches (ha) inside; the record gives "
                                f"{pr['FIRE_SIZE_HECTARES']} ha. Fire date {pr['FIRE_DATE'][:10]}, cause '{pr['FIRE_CAUSE']}'. "
                                "This is the final perimeter, not one of a given day."),
                "source": common["source"], "format": "ESRI ASCII grid", "crs": CRS, "units": "0 or 1", "place": place,
                "license": common["license"],
                "error": "Not stated in the layer; final perimeters are mapped from aerial survey or imagery and include unburned islands.",
            }, {"by": by, "rasterizing": "patch center inside the polygon", "output_sha256": sha_p},
                source_entries(manifest, ["bcws-perimeters/K71086-2021.geojson"]))
            op = lytton_origin["properties"]
            ox, oy = utm.forward(np.array([op["LATITUDE"]]), np.array([op["LONGITUDE"]]), ZONE)
            ox, oy = float(ox[0]), float(oy[0])
            ign = ("fire_number,ignition_date,cause,latitude,longitude,x_m,y_m,pxcor,pycor\n"
                   f"K71086,{op['IGNITION_DATE'][:10]},{op['FIRE_CAUSE']},{op['LATITUDE']},{op['LONGITUDE']},"
                   f"{ox:.1f},{oy:.1f},{int(math.floor((ox - env[0]) / CELL))},{int(math.floor((oy - env[2]) / CELL))}\n")
            (out / "ignition-2021.csv").write_bytes(ign.encode("utf-8"))
            write_dict(out / "ignition-2021.csv.dictionary.toml", {
                "description": ("The Lytton Creek fire's recorded origin (BCWS incident point). The record gives the date "
                                "only, not the hour; the hour comes from other sources (to fetch)."),
                "source": "BC Wildfire Service, Fire Incident Locations - Historical (WHSE_LAND_AND_NATURAL_RESOURCE.PROT_HISTORICAL_INCIDENTS_SP)",
                "format": "csv", "crs": CRS, "units": "see columns", "place": place, "license": common["license"],
                "error": "The point is given to 1e-4 degrees (about 10 m); how it was located is not stated.",
            }, {"by": by, "rows": 1, "output_sha256": hashlib.sha256(ign.encode()).hexdigest()},
                source_entries(manifest, ["bcws-incidents/K71086-2021.geojson"]), columns=[
                    {"name": "fire_number", "type": "string", "description": "BCWS fire number."},
                    {"name": "ignition_date", "type": "date", "description": "BCWS IGNITION_DATE."},
                    {"name": "cause", "type": "string", "description": "BCWS FIRE_CAUSE."},
                    {"name": "latitude", "type": "number", "unit": "degree", "description": "As recorded."},
                    {"name": "longitude", "type": "number", "unit": "degree", "description": "As recorded."},
                    {"name": "x_m", "type": "number", "unit": "m", "description": "UTM 10N easting."},
                    {"name": "y_m", "type": "number", "unit": "m", "description": "UTM 10N northing."},
                    {"name": "pxcor", "type": "integer", "description": "Patch column, from the west, 0-based."},
                    {"name": "pycor", "type": "integer", "description": "Patch row, from the south, 0-based."},
                ])
            info["perimeter_patches"] = int(inside.sum())
            info["origin_patch"] = ign.splitlines()[1].split(",")[-2:]
        summary[world] = info
        print(world, info, flush=True)
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
