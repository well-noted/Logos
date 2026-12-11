"""Make the two worlds' pre-fire fuel grids from the Canadian Forest Service's national FBP fuel type
grid, version 2014b (250 m, EPSG:3978). INTERNAL USE ONLY: the grid and every file made from it are
covered by the CFS "End-User Agreement for Digital Data" (internal use, no distribution), so this tool
writes the grids OUTSIDE the repository and writes only a .dictionary.toml inside it.

    python -I prepare_fuels_2014b.py <raw folder> <internal folder> <examples/heatwave-fires/data> [<2014b .tif>]

    raw folder       the folder fetch_open.py fills (manifest.json beside it); the zip in
                     nrcan-fbp-fuels-2014b/ is read from there unless a .tif is given
    internal folder  where the grids go: <internal folder>/<world>/fuels-2014b.asc (never in git)
    data             the repository's data folder: <world>/fuels-2014b.dictionary.toml goes here

The model finds the grids through its `internal-data-folder` setting (see the README).

Each 100 m patch takes the code of the 250 m cell that holds its center (nearest cell: the source
is coarser than the patch, so there is nothing to take a majority of). The 2014b codes collide with
the 2026 grid's (101 is C-1 in one and non-fuel in the other), so they are recoded to the model's
own codes, and the model's fuel table is the same for both grids.
"""
import site

site.addsitedir(site.getusersitepackages())

import json  # noqa: E402
import pathlib  # noqa: E402
import sys  # noqa: E402
import tempfile  # noqa: E402
import zipfile  # noqa: E402

import numpy as np  # noqa: E402

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import geotiff  # noqa: E402
import lcc  # noqa: E402
import prepare_world as pw  # noqa: E402
import utm  # noqa: E402

TIF = "nat_fbpfuels_2014b.tif"
ZIP = "nrcan-fbp-fuels-2014b/National_FBP_Fueltypes_version2014b.zip"
# 2014b code -> (model code, label). The model's codes: 1 to 7 are C-1 to C-7, 11 D-1, 31 O-1a, 101 and 105 non-fuel,
# 102 water, 650 M-1/M-2 at 50% conifer (a decision: the 2014b grid has one mixedwood class, M1, and no percent conifer).
RECODE = {
    0: (102, "No data: sea outside the grid's land mask (93% of these North Shore cells are water in WorldCover), treated as water"),
    101: (1, "C-1"), 102: (2, "C-2"), 103: (3, "C-3"), 105: (5, "C-5"), 107: (7, "C-7"), 108: (11, "D-1"),
    109: (650, "M-1 (the grid's one mixedwood class), run as M-1/M-2 at 50% conifer"), 116: (31, "O-1a"),
    118: (102, "Water"), 119: (101, "Non-fuel"), 120: (105, "Wetland (FBP fuel type unknown), treated as non-fuel"),
    121: (101, "Urban or built-up area, non-fuel"), 122: (105, "Vegetated non-fuel"),
}
CITATION = ("Canadian Forest Service. 2018. Canadian Wildland Fire Information System (CWFIS), Natural Resources Canada, "
            "Canadian Forest Service, Northern Forestry Centre, Edmonton, Alberta. http://cwfis.cfs.nrcan.gc.ca/.")


def sample(grid, env):
    """The 2014b code under each patch center, as (rows, cols) of the world."""
    px, py = pw.patch_centers(env)
    lat, lon = utm.inverse(px.ravel(), py.ravel(), pw.ZONE)
    x, y = lcc.forward(lat, lon)
    col = np.floor((x - grid.west) / grid.dx).astype(np.int64)
    row = np.floor((grid.north - y) / abs(grid.dy)).astype(np.int64)
    assert row.min() >= 0 and col.min() >= 0 and row.max() < grid.height and col.max() < grid.width, "window outside the grid"
    r0, r1, c0, c1 = row.min(), row.max() + 1, col.min(), col.max() + 1
    win = grid.window(int(r0), int(r1), int(c0), int(c1))
    return win[row - r0, col - c0].reshape(px.shape)


def main():
    raw = pathlib.Path(sys.argv[1])
    internal = pathlib.Path(sys.argv[2])
    data = pathlib.Path(sys.argv[3])
    manifest = json.loads((raw.parent / "manifest.json").read_text())
    tmp = None
    if len(sys.argv) > 4:
        tif = pathlib.Path(sys.argv[4])
    else:
        tmp = tempfile.TemporaryDirectory()
        zipfile.ZipFile(raw / ZIP).extract(TIF, tmp.name)
        tif = pathlib.Path(tmp.name) / TIF
    grid = geotiff.Grid(tif)
    summary = {}
    for world, box in pw.WORLDS.items():
        env = pw.envelope(box)
        codes = sample(grid, env)
        unknown = sorted(set(int(v) for v in np.unique(codes)) - set(RECODE))
        assert not unknown, f"codes not in the table: {unknown}"
        model = np.vectorize(lambda v: RECODE[int(v)][0])(codes)
        out = internal / world
        out.mkdir(parents=True, exist_ok=True)
        sha = pw.write_asc(out / "fuels-2014b.asc", model, env, lambda v: str(int(v)))
        present = {int(k): int(v) for k, v in zip(*np.unique(codes, return_counts=True))}
        place = (f"{pw.CRS}; patches of 100 m; envelope (xmin, xmax, ymin, ymax) = "
                 f"[{env[0]:.0f}, {env[1]:.0f}, {env[2]:.0f}, {env[3]:.0f}] m; "
                 f"from the box {box[0]} to {box[1]} N, {-box[2]} to {-box[3]} W")
        extra = ("[access]\n"
                 'status = "internal use only: the grid is NOT in this repository"\n'
                 'agreement = "Canadian Forest Service, End-User Agreement for Digital Data (28/02/2018): the Data may be used for mapping, analysis, research, evaluation and display; internal use only; no sale, loan, lease, distribution or transfer to a third party without Canada\'s written consent; the source must be acknowledged with the citation below wherever the Data is displayed."\n'
                 f"citation = {pw.toml_str(CITATION)}\n"
                 'where = "outside the repository; the model reads <internal-data-folder>/<place>/fuels-2014b.asc"\n'
                 'fallback = "with no file there, the model uses the 2026 grid (data/<place>/fuels.asc, Open Government Licence - Canada) and says so in fuel-source-used"\n'
                 'to_make_it = "get the grid from the CFS (cwfis.cfs.nrcan.gc.ca/downloads/fuels/archive/), accept its End-User Agreement yourself, and run tools/prepare_fuels_2014b.py"\n\n'
                 "[codes_2014b]\n" + "\n".join(
                     f'"{k}" = {{ model_code = {v[0]}, label = {pw.toml_str(v[1])} }}' for k, v in RECODE.items()))
        pw.write_dict(data / world / "fuels-2014b.dictionary.toml", {
            "description": (f"Pre-fire FBP fuel type of the {world} window, from the 250 m national grid version 2014b (built "
                            "from the 2011 land cover, the Canadian Forest Inventory 2000 and BC's biogeoclimatic "
                            "classification, so it predates the 2021 Lytton Creek fire). One model code per 100 m patch: the "
                            "code of the 250 m cell holding the patch center. The 2014b codes are recoded to the model's own "
                            "(see [codes_2014b]). INTERNAL USE ONLY: this file describes a grid that is not in the "
                            "repository (see [access]). Patches per 2014b code: "
                            + ", ".join(f"{k} {v}" for k, v in present.items()) + "."),
            "source": "Canadian Forest Service, Natural Resources Canada: National FBP Fuels grid, version 2014b, 250 m (CWFIS)",
            "format": "ESRI ASCII grid (not in the repository)",
            "crs": pw.CRS,
            "units": "fuel code of the model's table (the 2026 grid's coding; see data/<place>/fuels.asc.dictionary.toml [codes])",
            "place": place,
            "license": "CFS End-User Agreement for Digital Data: internal use only, no distribution (the CWFIS archive folder's licence page says Open Government Licence - Canada, but the zip bundles this agreement, which is the stricter term and is the one followed)",
            "error": ("Accuracy is not stated in the metadata. 250 m cells sampled at the patch center, so each source cell "
                      "covers about six patches and every feature smaller than 250 m is lost. The grid comes from "
                      "satellite land cover and inventories of about 2011 or earlier; it shows no slash or C-6, and its one "
                      "mixedwood class is run as M-1/M-2 at 50% conifer (a decision). EPSG:3978 (NAD83) is taken as WGS 84, "
                      "about 1 m apart here."),
        }, {"by": "examples/heatwave-fires/tools/prepare_fuels_2014b.py",
            "resampling": "the 250 m cell holding the patch center (EPSG:3978 to UTM 10N through lcc.py and utm.py), recoded to the model's codes",
            "output_sha256": sha},
            pw.source_entries(manifest, ["nrcan-fbp-fuels-2014b/National_FBP_Fueltypes_version2014b.zip",
                                         "nrcan-fbp-fuels-2014b/nat_fbpfuels_2014b_metadata.pdf"]), extra=extra)
        summary[world] = {"patches": int(model.size), "sha256": sha, "codes": present}
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
