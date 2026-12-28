# Roads and lakes in a place model

Roads and lakes are optional layers of the landscape import. The
research driver is the "bucket biology" question (Clancy and Bourret 2020; northwestern Montana
lakes): how far a lake is from a road, and which patches are lake at all. This page says what the
two layers are, where they come from and on what terms, what they cost to fetch, how the model
reads them, and what is not done. The library is `logos-geo`'s `place::osm`.

## What the user sees

On **New place**, in the data panel (and on the Landscape tab of a model that has a place), two
sources join the elevation and the rain:

| Source | Makes | Patch variables in the model |
| :--- | :--- | :--- |
| OpenStreetMap roads | The distance from each patch to the nearest road | `road-distance` (meters), `road?` |
| OpenStreetMap lakes | Lakes, ponds and reservoirs | `lake?` |

Both are off until the user ticks them. Each row says, before anything is fetched, how big the
download is likely to be and how long it takes, in words ("about 1 to 4 MB", "usually 5 seconds to
1½ minutes; the public map server is sometimes busy, so it can take a few minutes, and Logos asks
again up to 3 times before it gives up"). Nothing is sent until the user presses Build (New place)
or Get (Landscape tab); the press shows the host, the license, and the credit line, as it does for
the elevation.

## Where the data comes from, and on what terms

- **Source:** OpenStreetMap, through the public Overpass API (`overpass-api.de`). One request for
  the roads and one for the lakes, one at a time, user agent `Logos`, as the Overpass usage
  policy asks. The request carries the area's bounding box (the roads' box is widened by 0.05
  degrees, about 5 km) and nothing else.
- **License:** the Open Database License (ODbL) 1.0. Using the data needs the credit
  "© OpenStreetMap contributors" with a link to the license. A *database derived from it that is
  shared* must be shared under the ODbL too (share-alike). The files Logos writes from it
  (`roads.geojson`, `road-distance.asc`, `lakes.geojson`, `lakes.asc`) are such derived
  databases; `ATTRIBUTION.md` in the model's `data` folder says so and names them. A model that
  *uses* them in a run and shows results is not a share of the database; sharing the model's
  folder with those files is.
- **Credits in the model:** `data/ATTRIBUTION.md` (rewritten on every import, keeping the notices
  of earlier imports: elevation first and roads a week later keep both), the `source` and
  `license` of the two layers in `logos.toml`, the SHA-256 of every file written, and an Info
  section "Roads and lakes" with the credit line.
- **What counts as a road:** ways tagged `highway` with a value from `motorway` down to
  `residential`, `living_street`, `service`, and `track` (forest and farm tracks count). Footpaths,
  cycleways, steps, and roads that are only proposed or under construction do not.
- **What counts as a lake:** ways and multipolygon relations tagged `natural=water` or
  `landuse=reservoir`: lakes, ponds, reservoirs, and the banks of wide rivers, with islands as
  holes. A relation whose outer ways do not join into closed rings is dropped.
- **As mapped now.** OpenStreetMap is edited every day, so two imports a month apart can differ.
  The files record the SHA-256 of what was fetched; a re-import says what changed.
- **Not checked for this page:** that every tag combination people use for a pond is covered
  (a pond tagged only `water=pond` is missed), and the completeness of the map outside Europe
  and North America.

## Size and time

An Overpass answer has no size until it is fetched, so the page gives an estimate from the area:
roads 0.002 to 0.04 MB per square km (empty country to a town; counting the 5 km margin), lakes
0.001 to 0.02 MB per square km, never less than 0.05 MB. These are estimates, not measurements:

- One measurement was made for this page: the lakes of a 4.5 by 4.4 km area near
  Bigfork, Montana came to 54 KB (3 KB per square km, inside the range) and took 50 seconds
  because the public server was busy. The roads query could not be measured: the server answered
  502 and 504 for 70 seconds, and two mirrors answered with a database error. So the road range is
  a reasoned guess (about 1 to 20 km of road per square km, 1.5 KB per km of `out geom`
  geometry), and the time range reflects that the server can be slow or down.
- The fetcher asks up to three times (waits of 3 and 6 seconds) and then says so in words; the
  answers are cached, so a second Build for the same area asks nothing.
- A 400 patch by 400 patch world at 100 m (1,600 square km) comes to roughly 3 to 64 MB of road
  answer. Past that the page's size class warning for the whole world applies first.

## How the model reads them

The import writes the layers as ESRI ASCII grids on the world's own patches, north up:

- `data/road-distance.asc`: meters from each patch's *center* to the nearest road line as OpenStreetMap
  draws it, to 0.1 m. Only written when there is a road to measure to. It is exact for the lines
  as drawn, not for the patches the road touches: a patch the road clips at a corner may be 0.7
  patch sizes from its line.
- `data/lakes.asc`: 1 where the patch's center is inside a lake and outside its islands, else 0.

The model reads them with plain NetLogo (`file-open`, `file-read`), so NetLogo 7.0.4 and Logos
read the same numbers and nothing needs an extension. The app adds, as one undoable edit that
running again does not repeat:

```netlogo
patches-own [ elevation road-distance road? lake? ]
to setup
  clear-all
  setup-place
  load-elevation
  load-roads      ; reads data/road-distance.asc into road-distance and road?
  load-lakes      ; reads data/lakes.asc into lake?
  reset-ticks
end
```

`road?` is true where a road runs within half a patch of the center (`road-distance <= cell / 2`).
A patch with no data holds `road-distance` -9999. The 2D view draws road patches gray and lake
patches blue after the elevation shading; each procedure ends with one `ask patches … set pcolor`
line that a user deletes to color their own way. A model whose setup clears the patches after the
call is told so in a note. The logos.toml layers `road-distance` (kind `built`, group `built`) and
`lakes` (kind `hydrology`, group `water`) make the files appear in the Landscape tab beside the
relief.

## Tests

- `crates/logos-geo/tests/place_roads_lakes_golden.rs`: an 8 by 6 grid of 50 m patches, an
  L-shaped road, and a lake with an island, checked against matrices worked out by hand.
- `crates/logos-geo/tests/place_roads_lakes.rs`: the presses, the cache, the notices, a cancel
  between the two, and a later import that keeps what an earlier one wrote and credited.
- `crates/logos-app/src/roadlake.rs`: the code edit (declared, defined once, called after the
  elevation, idempotent, told when setup wipes the patches) and the Info section.
- `app/tests/osmlayers.test.ts`: the catalog entries, the estimates and their words, the wanted
  and approved ids, and the failure words.
- The demo place and its end-to-end check are described in
  [the demo place](#the-demo-place).

## The demo place

The lake-and-road example is a small place (36 by 41 patches of 100 m: 3.6 by 4.1 km) with
one lake, an island, a pond, and a road across it, built the way the app builds one: the blank
place model, then the roads and lakes imported and connected, credits written. The Overpass
answers are made up (in the shape Overpass sends), so the build needs no network, the folder holds
no OpenStreetMap data, and a rebuild gives the same files apart from the fetch times in
`logos.toml`. The model compiles in NetLogo 7.0.4, and the numbers it reports after `setup` are the
numbers in the files (checked on both engines). Its README has the command.

## Not done, and open

- The population layer of the research question (the third driver) is a further decision.
- Rivers as a patch layer (`rivers.asc`) and land cover stay as they were: the library has them,
  the data panel does not offer them yet.
- Other Overpass servers when `overpass-api.de` is down are not tried (the usage policy of each
  mirror was not read).
- A model opened later that has the files but whose code never reads them is not connected
  automatically, as an elevation is (`roadlake::apply` does the edit; no command or button calls it
  outside a download yet).
