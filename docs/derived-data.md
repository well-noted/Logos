# Derived data

A model that reads a large data file and adds it up in NetLogo code pays for the adding up at
every first setup. Dust-Bowl-fixed reads three daily weather files (about 61,000 rows) and sums
them by station and month in `read-weather`; NetLogo's profiler puts that at 4.8 of setup's 5.8
seconds, and the per-row loop, not the CSV parsing, is most of it.

Derived data moves the adding up out of the model without hiding where the numbers come from. A
project declares a **recipe** in `logos.toml`: a source file, how to group its rows and what to
take of which columns. Logos computes it in Rust into a small CSV next to the source, with a
**sidecar** that cites the source and records the recipe, the source's fingerprint, and when the
file was made. The model reads the small file with NetLogo's own `csv` extension, so it runs as
fast in stock NetLogo as in Logos, and the derived file is recomputed whenever the source or the
recipe changes.

## A recipe

```toml
[[derived]]
output = "dustbowl-data/dust_bowl_weather_daily_1930s.station-months.csv"
source = "dustbowl-data/dust_bowl_weather_daily_1930s.csv"
description = "Each station's rain in each month"   # optional
date = "DATE"              # the column of dates, YYYY-MM-DD (anything after the day is ignored)
period = "month"           # month, year, or all (the default): what rows are grouped by in time
by = ["STATION_ID"]        # optional: columns rows are also grouped by

[[derived.column]]
name = "PRCP_MM_TOTAL"     # the column in the derived file
of = "PRCP_MM"             # the source column
stat = "total"             # sum, mean, min, max, count or total
min_count = 25             # optional: the value is left empty when fewer values were recorded
```

- **Rows** of the derived file are the groups found in the source: one per period (and per
  combination of the `by` columns). Groups are in time order; within a period, in the order
  their `by` values first appear in the source. A period with no rows has no row.
- **Columns**: `year` and `month` for `period = "month"`, `year` for `"year"`, nothing for
  `"all"`; then the `by` columns, named as in the source; then the recipe's columns in order.
- **Stats**: `sum`, `mean`, `min`, and `max` of the values recorded, `count` of them, and
  `total`, the sum scaled to the whole period (sum times the days in the month or year, divided
  by the values recorded), for daily data with missing days. Values are added in file order.
- **Missing values**: an empty field (or one of spaces) is not recorded. A field that is not a
  number is not recorded either, and the sidecar says how many there were. A group's value is
  empty when it has no recorded values (except `count` and `sum`, which are 0), or fewer than
  `min_count`.
- Numbers are written in the shortest form that reads back as the same double, so NetLogo reads
  exactly what Logos computed.
- A row whose date doesn't parse is left out and counted in the sidecar.

The source is read with the readers Logos uses for data files (`crates/logos-readers`): CSV and
TSV in any encoding the readers decode, Parquet, Feather, and Arrow. The output is always CSV.

Recipes live in `logos.toml`, not beside the source's dictionary: a dictionary describes what a
file is, a recipe describes what a project takes from it, and two projects can take different
things from one file.

## The sidecar: provenance

Next to `X.csv`, Logos writes `X.dictionary.toml`, an ordinary data dictionary (the format of
the project's other dictionaries) with a `[derived]` table:

```toml
description = "Derived by Logos from dust_bowl_weather_daily_1930s.csv: by month and STATION_ID, PRCP_MM_TOTAL = total of PRCP_MM (empty under 25 values). Made from the source by the recipe in logos.toml; edit the recipe, not this file."
source = "Derived by Logos from dustbowl-data/dust_bowl_weather_daily_1930s.csv. That file's source: Menne, M.J., ... doi:10.7289/V5D21VHZ. ..."
url = "..."            # the source dictionary's, when it has one
retrieved = "..."      # the source dictionary's
format = "csv"

[[column]]
name = "PRCP_MM_TOTAL"
type = "number"
unit = "mm"            # carried from the source column (counts are "values")
description = "total of PRCP_MM (sum scaled to the whole period) by month and STATION_ID; empty under 25 values"

[derived]
method = 1                         # the computation's version; a new one recomputes everything
recipe = "{...}"                   # the recipe as computed, canonical JSON
recipe_sha256 = "..."
made = "2026-10-28T21:14:03Z"
rows = 476
output_sha256 = "..."
source_rows = 14423
skipped_rows = 0                   # rows whose date didn't parse
not_numbers = 0                    # fields that weren't numbers

[[derived.sources]]
path = "dustbowl-data/dust_bowl_weather_daily_1930s.csv"
bytes = 1234567
sha256 = "..."
```

So a derived file is cited like any other data file: its dictionary's `source` names the file it
came from and repeats that file's own citation, and the recipe that turned one into the other is
in words in `description` and exactly in `[derived]`. Anything that shows a data file's
dictionary (the Project page, `data.read`, the assistant) shows the derived file's provenance
without knowing about derived data. `logos check` lists every recipe and whether its file is up
to date.

## When it is recomputed

A derived file is **up to date** when the file and its sidecar exist, the sidecar's
`recipe_sha256` and `method` match the recipe as it is now, every source's SHA-256 matches, and
the output's SHA-256 matches (a hand-edited output is recomputed, not trusted). Fingerprints are
content hashes, not modification times, so copying a folder or checking it out again doesn't
recompute anything, and touching a file without changing it doesn't either.

Out-of-date files are recomputed:

- **on project open**: the app's project check (which the app runs when a model opens) brings
  them up to date first;
- **by `logos check`**, which reports each recipe as `derived <output>`; `--no-derive` only
  reports;
- **by the capability `data.derive`**, which the assistant and the local API can call.

`project.check`, a read capability, only reports: a stale file is a warning that names what
changed, a source that is missing or a recipe that is wrong is an error.

## Capabilities

- `data.derived` (read): the project's recipes, each with its status (`fresh`, `missing`,
  `recipe-changed`, `source-changed`, `output-changed`, `unrecorded`, or `error`), what changed,
  and the sidecar's citation and when it was made. Returns no data values.
- `data.derive` (edit): recomputes the recipes that are out of date (or the one named by
  `output`, with `force` even when up to date). With a `recipe`, it first adds the recipe to
  `logos.toml` (replacing one with the same output) and lists the output in `[[files]]` as an
  input with its sidecar as dictionary. When the assistant or an MCP agent calls it, each source
  must be under the project's data grants (as for `data.read`); the result has the derived
  file's columns and row count, not its values.

The assistant's turn treats both as data tools: they are refused when the project's data may
not go to the provider, but they don't count against a turn's data budget, since they return no
data values.

## In the model

The model reads the derived file the way it read any other CSV. For Dust-Bowl, `read-weather`
becomes a reader of two small files per source (each station's monthly rain, and the stations'
pooled monthly heat and wind), which reproduce the old procedure's numbers exactly: the sums are
taken in the same order, and the shortest round-trip text reads back as the same double. The
derived files and the model can be opened in stock NetLogo; only recomputing them needs Logos.

Where the code lives: the computation in `crates/logos-readers/src/derive.rs` (`derive`), the
recipes, sidecar, and up-to-date check in `crates/logos-project/src/derived.rs`, the capabilities
in `crates/logos-capabilities/src/derived.rs`.

## Worked example: Dust-Bowl

In a folder outside the repository, next to a copy of the data
folder:

- `Dust-Bowl-baseline.nlogox` is Dust-Bowl-fixed unchanged;
- `Dust-Bowl-derived.nlogox` is the same model with `read-weather` reading the derived files
  (28 lines in place of 43, and the four helpers only the per-row loop used, 23 lines, are
  gone);
- `logos.toml` has six recipes, two per daily file: `<file>.station-months.csv`, each station's
  rain in each month (`total` of the precipitation column, `min_count = 25`, by month and station)
  and `<file>.months.csv`, the stations' pooled mean maximum temperature (and mean wind where
  the file has it) in each month.

`logos check` made the six files (476 to 1,076 rows, 3 to 32 KB, from 14,423 to 32,422 daily
rows each; about 3 seconds in a debug build, and 0.6 seconds to find them up to date again).

**Measured in NetLogo 7.0.4** (headless, `org.nlogo.headless.Main`, one process per run, the
machine otherwise idle). For each model and data period, one run: the first setup under the
`profiler` extension, then the data read again without the profiler (`timer`), then
`random-seed 7`, setup and 120 ticks of `go`. Four rounds; profiling copies with
`extensions [ csv profiler ]` and the experiment were made for the runs and removed after them.

| data period | first setup, profiled (s) | `read-weather`, profiled (s) | data read again, `timer` (s) |
| --- | --- | --- | --- |
| 1930-39 (Dust Bowl) | 2.55 to 2.78 → 0.83 to 0.87 | 2.19 to 2.37 → 0.24 to 0.28 | 1.50 to 1.71 → 0.25 to 0.31 |
| 1920-29 (control) | 2.09 to 2.35 → 0.77 to 0.89 | 1.75 to 1.98 → 0.20 to 0.27 | 1.27 to 1.38 → 0.23 to 0.32 |
| 2013-22 (control) | 2.19 to 2.62 → 0.77 to 1.08 | 1.79 to 2.16 → 0.20 to 0.38 | 1.32 to 1.35 → 0.21 to 0.29 |

(baseline → derived). Setup's first run is about a third of what it was; what is left is the
rest of setup (patches, homesteads, the behavior library) and reading the other data files. The
headless numbers are lower than the 5.8 seconds measured for Dust-Bowl-fixed before, which was
not headless.

**Checked in NetLogo**: for all three data periods, what setup read (`start-year`, the normal
and period rain, heat and wind, `prior-36`) prints identically from both models, and so does the
state after 120 ticks from the same seed (ticks, homesteads, departures, mean topsoil, storms,
wheat price). The derived files read with stock NetLogo's `csv` extension.

**Checked only in tests**: that the derived values equal a straightforward computation from the
source (`derived_values_equal_a_straightforward_computation`), that a changed source, recipe or
output, a missing sidecar, and a missing source are each noticed and that rewriting a source with
the same bytes is not (`a_changed_source_recipe_or_output_is_noticed`), what `logos check`
reports (`reports_derived_data_as_it_is`), and the capabilities, including the assistant's
refusal without a data grant (`crates/logos-capabilities/src/derived.rs`). Making the files when
the app opens a model was built but not tried in the running app.
