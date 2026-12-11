# Landscape test grids and GRASS references

Test data for `crates/logos-landscape` (the `landscape` extension).

| Path | What it is |
| :--- | :--- |
| `grids/<name>.asc` | The synthetic test grids of `logos_landscape::synthetic`, as ESRI ASCII grids: 24 by 18 cells of 10 m. |
| `grids/terrain100.asc` | The Stage 1 terrain, 100 by 100 cells of 10 m: a copy of `dem_100.asc` from the MedLand-GRASS example's `data/` folder, which `make_terrain.py` there writes (seed 42). |
| `grids/cost-<name>.asc` | Cost surfaces for `landscape:cost-distance` (three synthetic ones, and one from the Stage 1 terrain's slope). |
| `grids/evol30.asc` | The 30 by 30 terrain of the MedLand-GRASS recording (the MedLand-GRASS example's `tests/fixture/terrain.txt` as a grid), which the erosion runs start from; `evol30.bedrock.asc` (1.5 m of soil), `evol30.thin.asc` (no soil on a quarter of the cells, 1 cm on another quarter) and `evol30.cover.asc` (the recording's first-year cover factor) are written from it. |
| `grids/<name>.mm.asc` | The crate's own filled surface of the grid, rounded to millimeters: what `r.watershed` is run on (it works in whole millimeters). |
| `grids/<name>.padded.asc` | For a world that wraps: the grid with one ring of cells from the far side around it, so a program that knows nothing of wrapping gives the wrapped world's 3 by 3 results on the inner cells. |
| `jobs.json` | Which GRASS modules are run on which file. |
| `grass/<name>/<map>.asc` | GRASS's outputs (`r.out.ascii`, 17 decimals, -9999 for null). |
| `stage1/000N_{elev,soil,ed}.asc` | The yearly output grids of the MedLand-GRASS recording (five years of `r.landscape.evol`), unpacked from the MedLand-GRASS example's `tests/fixture/grids/*.asc.gz` with `gzip -dc`. Each file's SHA-256 is the one the recording's `calls.jsonl` gives for that output. |
| `grass/record.json` | The GRASS version, every command run and each output's SHA-256. |

The grid files and `jobs.json` are written by the crate
(`cargo run -p logos-landscape --example make_grids -- corpus/landscape`), and
`crates/logos-landscape/tests/corpus.rs` fails if they are not what it writes. The GRASS outputs
were recorded once on a PC with GRASS GIS 8.5.0:

```
grass --tmp-project XY --exec python tools/landscape/grass_refs.py corpus/landscape
```

`crates/logos-landscape/tests/grass.rs` compares the crate with them, so the tests need no
GRASS. The `evol` runs need the `r.landscape.evol` add-on (Ullah, Barton and Mitasova) installed
in GRASS; they use its `-k` flag, which keeps its working maps. The `landdyn` runs need the
LandDyn script of the MedLand reconstruction (a GRASS 8 version of the MedLand project's GRASS 6
`r.landscape.evol`), which is not part of GRASS or of this repository: `LOGOS_LANDDYN_SCRIPT`
names the file, and without it those runs are skipped and their recorded outputs kept. If a test grid changes, make the files again and then record GRASS again.

GRASS was run as a separate program. Nothing here or in the crate is taken from its source
code. The files under `grass/` are its outputs on our own grids: data, not code.

The grids are the Logos project's own, under the repository's license.
