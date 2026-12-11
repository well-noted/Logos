"""Fetch the open data for the two windows into a raw folder outside the repository, and record each
file's URL, date, size and SHA-256 in <raw folder>/../manifest.json (SOURCES.md is written from it).

    python fetch_open.py <raw folder>

Sources and licenses (each checked on its own page, 2026-11-16):
- Copernicus DEM GLO-30 tiles, AWS open data: free of charge under the Copernicus DEM licence.
- ESA WorldCover 10 m 2021 v200, AWS open data: CC BY 4.0.
- ECCC daily climate observations, MSC GeoMet API: ECCC Data Servers End-use Licence (open, attribution).
- BC Wildfire Service historical fire perimeters and incident points, BC WFS: Open Government Licence - BC.
- NRCan national FBP fuel types 2026 (30 m, SCANFI 2.0), WCS clips: Open Government Licence - Canada.
Nothing here needs an account. (The BC Wildfire Service's own fuel type layer is "Access Only" and is
not fetched.)
"""
import datetime
import hashlib
import json
import pathlib
import sys

import requests

DEM = [(50, 122), (50, 121), (49, 124), (49, 123)]
WORLDCOVER = [(48, 123), (48, 126)]
# (climate identifier, name, years)
STATIONS = [
    ("1108446", "VANCOUVER HARBOUR CS", ("1941", "2021")),
    ("1108447", "VANCOUVER INT'L A", ("1941",)),
    ("1108395", "VANCOUVER INTL A", ("2021",)),
    ("1114745", "LYTTON 2", ("1941", "2021")),
    ("1114746", "LYTTON RCS", ("2021",)),
    ("1114738", "LYTTON A", ("2021",)),
    ("1114620", "LILLOOET", ("1941",)),
    ("1114619", "LILLOOET", ("2021",)),
    ("1100120", "AGASSIZ CDA", ("1941", "2021")),
    ("1100119", "AGASSIZ RCS", ("2021",)),
]
WFS = "https://openmaps.gov.bc.ca/geo/pub/wfs"
WFS_QUERIES = [
    ("bcws-perimeters", "K71086-2021.geojson", "WHSE_LAND_AND_NATURAL_RESOURCE.PROT_HISTORICAL_FIRE_POLYS_SP",
     "FIRE_NUMBER='K71086' AND FIRE_YEAR=2021"),
    ("bcws-incidents", "K71086-2021.geojson", "WHSE_LAND_AND_NATURAL_RESOURCE.PROT_HISTORICAL_INCIDENTS_SP",
     "FIRE_NUMBER='K71086' AND FIRE_YEAR=2021"),
    ("bcws-perimeters", "1941-both-windows.geojson", "WHSE_LAND_AND_NATURAL_RESOURCE.PROT_HISTORICAL_FIRE_POLYS_SP",
     "FIRE_YEAR=1941 AND BBOX(SHAPE,-123.6,49.0,-121.0,50.7,'EPSG:4326')"),
    ("bcws-incidents", "1941-both-windows.geojson", "WHSE_LAND_AND_NATURAL_RESOURCE.PROT_HISTORICAL_INCIDENTS_SP",
     "FIRE_YEAR=1941 AND BBOX(SHAPE,-123.6,49.0,-120.6,50.7,'EPSG:4326')"),
]
LICENSES = {
    "copernicus-dem": "Copernicus DEM licence: GLO-30 Public free of charge for the general public (https://dataspace.copernicus.eu/explore-data/data-collections/copernicus-contributing-missions/collections-description/COP-DEM)",
    "worldcover": "CC BY 4.0 (ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium)",
    "eccc-daily": "ECCC Data Servers End-use Licence v2.1.1 (https://eccc-msc.github.io/open-data/licence/readme_en/): open, attribution 'Data Source: Environment and Climate Change Canada'",
    "bcws-perimeters": "Open Government Licence - British Columbia (https://www2.gov.bc.ca/gov/content?id=A519A56BC2BF44E4A008B33FCF527F61)",
    "bcws-incidents": "Open Government Licence - British Columbia (https://www2.gov.bc.ca/gov/content?id=A519A56BC2BF44E4A008B33FCF527F61)",
    "nrcan-fbp-fuels": "Open Government Licence - Canada (https://open.canada.ca/en/open-government-licence-canada), per the dataset record 851e6a27-a250-41e6-9cd0-d7ff96455dd6",
}
WCS = "https://ca.nfis.org/mapserver/cgi-bin/fbp_eng.cgi"
# The worlds' UTM 10N envelopes (prepare_world.py's envelope of WORLDS), each edge sampled and
# taken to EPSG:3978 through utm.py and lcc.py, padded by 300 m and rounded outward to the
# coverage's 30 m grid (origin -2341500, 2851423.97736665). A first clip from the latitude and
# longitude boxes alone (files fbp30m2026-<world>.tif) fell short of the envelopes' corners.
FUEL_BOXES = {}


def fuel_boxes():
    import math
    import numpy as np
    import lcc
    import utm
    envelopes = {"lytton": (590800.0, 656000.0, 5550500.0, 5593200.0),
                 "north-shore": (478100.0, 521900.0, 5458500.0, 5485400.0)}
    x0g, y0g = -2341500.0, 2851423.97736665
    for name, (e0, e1, n0, n1) in envelopes.items():
        t = np.linspace(0.0, 1.0, 60)
        ee = np.concatenate([e0 + (e1 - e0) * t, e0 + (e1 - e0) * t, np.full(60, e0), np.full(60, e1)])
        nn = np.concatenate([np.full(60, n0), np.full(60, n1), n0 + (n1 - n0) * t, n0 + (n1 - n0) * t])
        lat, lon = utm.inverse(ee, nn, 10)
        x, y = lcc.forward(lat, lon)
        xmin = x0g + 30 * math.floor((x.min() - 300 - x0g) / 30)
        xmax = x0g + 30 * math.ceil((x.max() + 300 - x0g) / 30)
        ymin = y0g - 30 * math.ceil((y0g - (y.min() - 300)) / 30)
        ymax = y0g - 30 * math.floor((y0g - (y.max() + 300)) / 30)
        FUEL_BOXES[name] = (xmin, xmax, ymin, ymax)
    return FUEL_BOXES


def main():
    raw = pathlib.Path(sys.argv[1])
    manifest_path = raw.parent / "manifest.json"
    manifest = json.loads(manifest_path.read_text()) if manifest_path.exists() else {}
    s = requests.Session()
    s.headers["User-Agent"] = "research-data-client/1.0"

    def save(source, name, url, params=None):
        folder = raw / source
        folder.mkdir(parents=True, exist_ok=True)
        target = folder / name
        key = f"{source}/{name}"
        if target.exists() and key in manifest:
            return
        r = s.get(url, params=params, timeout=600)
        r.raise_for_status()
        target.write_bytes(r.content)
        manifest[key] = {
            "url": r.url,
            "retrieved": datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds"),
            "bytes": len(r.content),
            "sha256": hashlib.sha256(r.content).hexdigest(),
            "license": LICENSES[source],
        }
        manifest_path.write_text(json.dumps(manifest, indent=1, sort_keys=True))
        print("wrote", key, len(r.content), flush=True)

    for la, lo in DEM:
        n = f"Copernicus_DSM_COG_10_N{la}_00_W{lo}_00_DEM"
        save("copernicus-dem", n + ".tif", f"https://copernicus-dem-30m.s3.amazonaws.com/{n}/{n}.tif")
    for la, lo in WORLDCOVER:
        n = f"ESA_WorldCover_10m_2021_v200_N{la}W{lo}_Map.tif"
        save("worldcover", n, f"https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/{n}")
    for ident, _, years in STATIONS:
        for year in years:
            save("eccc-daily", f"{ident}-{year}.json", "https://api.weather.gc.ca/collections/climate-daily/items",
                 {"f": "json", "CLIMATE_IDENTIFIER": ident, "datetime": f"{year}-04-01/{year}-08-31",
                  "limit": 500, "sortby": "LOCAL_DATE"})
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
    for world, (xmin, xmax, ymin, ymax) in fuel_boxes().items():
        save("nrcan-fbp-fuels", f"fbp30m2026-{world}-envelope.tif", WCS,
             [("SERVICE", "WCS"), ("VERSION", "2.0.1"), ("REQUEST", "GetCoverage"), ("COVERAGEID", "fbp30m2026wcs"),
              ("FORMAT", "image/tiff"), ("SUBSET", f"x({xmin:.6f},{xmax:.6f})"), ("SUBSET", f"y({ymin:.6f},{ymax:.6f})")])
    for source, name, layer, cql in WFS_QUERIES:
        save(source, name, WFS, {"service": "WFS", "version": "2.0.0", "request": "GetFeature", "typeName": layer,
                                 "outputFormat": "json", "srsName": "EPSG:4326", "CQL_FILTER": cql})


if __name__ == "__main__":
    main()
