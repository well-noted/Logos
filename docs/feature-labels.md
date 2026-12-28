# Names on the map

A model can ship a file of names for its map: its canals, its river, its places. Logos draws them over the
Interface tab's view and over the 3D tab's natural look. They help a viewer tell which canal is which, and
which water is the river, without getting in the way of the picture:

* **At rest**, the names are muted (about four-fifths strength). Each one is strong type with a white halo, so
  it reads over fields, sand, and water. It sits on open ground beside what it names, with a short tick
  pointing to it.

* **Pointing at a name** (or tabbing to it with the keyboard) brings it to full strength and fades the others.
  It also outlines what the name names in yellow: the canal, or the river's edge. A small card shows the
  name's note and where it comes from.

* **Names on the map** turns them off and on. In the 2D view it is a switch at the top right of the view; in
  the 3D tab it is a checkbox beside *Flow*. Logos remembers the choice on this computer, for every model.

The names change nothing in the model:

* nothing is added to its code but one comment line;
* the model's stamp does not include the file or the line, as with every `view3d` line;
* no number of a run changes.

Logos reads the file, and reads the model's canal and river variables the same way the 3D tab already does.

The names look the same in the light and dark themes, because they sit on the map, not on the app.

## The file

The model names its file with a hint line in its code:

```
; @logos:view3d-labels data/feature-labels.csv
```

The path is relative to the model's folder. It must stay inside that folder (no `..`, no drive or leading
slash), use forward slashes, and end in `.csv`. Logos reads at most a megabyte of it.

The file is a CSV with a header row. Its columns, in this order:

| Column | What it holds |
|---|---|
| `name` | The name as shown. Needed. |
| `kind` | `canal`, `river`, or `place`; another word is drawn like a place. A canal's name is upright, a river's is italic. |
| `x`, `y` | Where the name goes, in **patch coordinates** (pxcor and pycor). Put it beside its feature, on open ground. Needed. |
| `feature` | What the name names, for the outline: a canal's number (the value of the model's canal variable, the `canal=` of its `view3d-water` line), `river`, or empty for none (a `river` name with this empty names the river). |
| `note` | One plain sentence shown on the card when the name is pointed at. May be empty. |
| `source` | Where the name comes from, in words a student can follow, e.g. "Turney's 1929 canal map". Shown on the card as "Source: …". |

Some notes on the format:

* **Fields with commas or quotes** go in double quotes, with `""` for a quote inside one.
* **The reader matches columns by their header**, so their order may differ.
* **Extra columns are ignored.** An optional column added later (an `angle`, say) does not break older copies of Logos.

What happens to rows the reader cannot use:

* A row with no name, or with an `x` or `y` that is not a number, is skipped. The 3D tab's status line says
  which line was wrong.
* A `feature` that is not a number or `river` is drawn without an outline.

Example:

```
name,kind,x,y,feature,note,source
Example Canal,canal,12,-4,1,"Dug about AD 900; carries water from the river to the fields north of it.",Turney's 1929 canal map
"Local Name (Example River)",river,30,-40,river,"The river every canal on the map was dug from.","O'odham name: ..."
```

Beside the file goes a data dictionary, `feature-labels.dictionary.toml`. It follows the form every
digitized data file in a model uses:

* where the names come from;
* the columns and their units;
* how the names were chosen and placed;
* the file's SHA-256.

The `x` and `y` are a placement the model's authors chose, and the dictionary says so.

### Names

For a model of a real place, write the place's Indigenous name first, then the older name once in
brackets: "Local Name (Example River)". Each Indigenous name needs its own source in `source`. Where no sourced
Indigenous name exists, use the historical name as the source has it, and say so in the dictionary. Never
make one up.

## Where the names go

Logos puts each name at its `x` and `y`. If that patch is water, a canal (from the model's `view3d-water`
or `view3d-river` line) or, in the 2D view, a mark the model draws at setup (its turtles at step 0, a village say), the name moves to the nearest open patch within four patches. So a name never sits
on the water it names, even when the canals are dug in a different place in another run.

A canal's name has a tick to the nearest cell of its canal. A river's name has none, because it sits beside
the river.

In the 3D tab, the file's names take the place of two older labels:

* the river name from the hint `view3d-label river "…"`, when the file names the river;
* the model's own name for any canal the file names.

The 3D tab never hides a file's name when zoomed out, as it does the model's own canal names. When two names
would overlap, a place keeps its spot and a file's name moves by a line or is hidden.

## In NetLogo

NetLogo does not read this file through Logos. A model that wants its names in NetLogo too can read the same
CSV with its own code and put them on patches as `plabel`, under a switch of its own.
That is the model's own code, so it is part of the model and its stamp, unlike the names Logos draws.
