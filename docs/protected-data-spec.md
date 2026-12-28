# Protected Data Declaration: a specification for data dictionaries

Version 0.3 (draft), 2026-12-02.

Status: draft for review. Names, values, and defaults may change before 1.0. The key words MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119.

## 1. Motivation

Research data that concern Indigenous peoples and lands, archaeological and other culturally significant sites, or identifiable individuals travel easily: they are copied into models, exports, recordings, packages, and shared compute. Once they have left the machine they cannot be recalled.

The CARE Principles for Indigenous Data Governance (Collective benefit, Authority to control, Responsibility, Ethics) ask that data serve the communities they come from and that those communities hold authority over them (Carroll et al. 2020). The Indigenous data sovereignty literature makes the same point as a matter of rights and self-determination (Kukutai and Taylor 2016). Open-science principles such as FAIR do not address who has authority over data; this specification adds the missing record.

This document defines a small, tool-neutral declaration that sits beside a data file, in the data dictionary, and states: what class of data it is, who holds authority over it, whether permission has been recorded, what may be done with it, and what a tool must do when the answer is "not this".

References:

- Carroll, S. R., Garba, I., Figueroa-Rodriguez, O. L., et al. (2020). The CARE Principles for Indigenous Data Governance. *Data Science Journal*, 19(1), 43.
- Kukutai, T., and Taylor, J. (eds.) (2016). *Indigenous Data Sovereignty: Toward an Agenda.* ANU Press, Canberra.

## 2. Scope and file layout

A dictionary `D/<name>.dictionary.toml` covers three things, and they add up:

1. File form: `D/<name>` when it is a file whose name has an extension (`sites.csv.dictionary.toml` covers `sites.csv`).
2. Stem form: every file `D/<name>.<ext>` with exactly one extension that is not itself a dictionary (`sites.dictionary.toml` covers `sites.csv` and `sites.geojson`, never `sites.derived.csv`).
3. Folder form: when `D/<name>/` is a folder, every file under it at any depth except dictionaries (`fitness-runs.dictionary.toml` covers everything under `fitness-runs/`).

A data file is governed by every dictionary that covers it, and every rule is evaluated against every class present across all of them (3.1). A data file in an exportable path that no dictionary covers is a missing dictionary (3.1.1). For a protected dataset whose raw file is not beside its dictionary, a tool looks in `D/private/`, then in `data/private/` of `D` and of each folder above it; if none is found the result is "protected source missing", a refusal. In provenance, a covered file is listed by its path and the folder form by the folder path with a trailing `/`. A tool MUST use the same resolver in every language it is implemented in.

A dataset is a data file (for example `harvest.csv`). Its dictionary is a TOML file named `<data file name>.dictionary.toml` in the same directory. The dictionary describes the dataset; this specification adds a `[sensitivity]` table and per-column keys to it. All keys are optional in the file. Keys a tool does not know MUST be ignored, not rejected, except `class` values outside the vocabulary below, which MUST be an error.

A dictionary with no `[sensitivity]` table has class `unreviewed`.

## 3. The declaration

```toml
[sensitivity]
class = "community-controlled"   # see 3.1
indigenous = true                # data concern, or were collected from or about, Indigenous peoples or lands
authority = "Example Nation Cultural Office"   # the body or person with authority over the data
contact = "records@example.org"
permission = "recorded"          # none | pending | recorded
permission_note = "Agreement of 2026-03-02 with the cultural office; research use, aggregated results only."
care_statement = "The results return to the nation as a land-use summary; the researcher keeps the raw table local."
cluster = "transformed-only"     # no | transformed-only | yes
withdrawn = false
withdrawn_on = ""                # ISO 8601 date
```

Field meanings:

| key | type | default | meaning |
|---|---|---|---|
| `class` | string | `unreviewed` | the class, see 3.1 |
| `indigenous` | boolean | `false` | true if the data concern, or were collected from or about, Indigenous peoples or lands. Set by a person, never inferred. |
| `authority` | string | empty | who holds authority over the data (CARE: Authority to control) |
| `contact` | string | empty | how to reach the authority or custodian |
| `permission` | `none`, `pending`, `recorded` | `none` | whether consultation or permission has been obtained. The tool records it; the tool does not decide it. |
| `permission_note` | string | empty | who, when, scope (free text) |
| `care_statement` | string | empty | how the data serve collective benefit and what responsibility the user carries |
| `cluster` | `no`, `transformed-only`, `yes` | `no` | whether the dataset, raw or derived, may be copied to a shared compute cluster |
| `withdrawn` | boolean | `false` | the authority has withdrawn the dataset |
| `withdrawn_on` | string | empty | ISO 8601 date of withdrawal |

### 3.1 Classes

There is one strictness order, used for display and for choosing which class to name first in a message:

`public` < `unreviewed` < `personal` < `site-location` < `community-controlled` < `restricted`

The order is not a rule engine. A conforming tool MUST NOT reduce a dataset to a single "effective" class and apply only that class's rules. Each rule below is evaluated against every class present: the file's class and the class of every column (a column without its own class has the file's class). A `site-location` file with one `community-controlled` column is therefore blocked from shipping raw by the `site-location` rule and also needs the `community-controlled` conditions. A tool SHOULD keep the order in one place in its code and pin it with a test.

- `public`: may be shipped in a model, a package, a recording, or a public repository, and copied to a cluster.
- `site-location`: locates archaeological, sacred, ceremonial, or similar sites, or households. Raw values MUST NOT leave the machine or enter anything shipped; only a transformed derivative (coarsened to a grid, or dropped) may.
- `personal`: describes individuals. Treated like `site-location`; a pseudonymized or aggregated derivative may be shipped.
- `community-controlled`: a community or body holds authority. The data may be used and shipped only if `permission = "recorded"` and `authority` and `care_statement` are non-empty.
- `restricted`: no tool exports, packages, records, or copies the data. Local reading only. Never to a cluster.
- `unreviewed`: nobody has classified the dataset. It may be used locally. It is a warning in checks, and an error for any model that is exported, packaged, or published.

### 3.1.1 Fail closed

Anything unreadable or mistyped MUST be a refusal that names the rule, never a skip or a default. This includes: a TOML parse error; a key of the wrong type (`class = 1`, `withdrawn = "true"`, `indigenous = "yes"`); an unknown `class`; a data file in an exportable path with no dictionary; and, in a package with protected inputs, a file that cannot be scanned (see section 6.1).

An empty `class = ""` is an unknown class and an error. It is not `unreviewed`; only a missing `class` is.

### 3.1.2 Legacy answer

Earlier tools recorded only an upload answer: `[sensitivity] answer = "yes"` or `"unsure"` (the data may concern a community or a site). A dictionary with such an answer and no `class` MUST be treated, for gating, as `restricted` until a person sets a class. Tools that write dictionaries SHOULD write `class = "unreviewed"` plus a note in that case, and the data check SHOULD say exactly what to set. `answer = "no"` with no `class` is `unreviewed`.

### 3.2 Columns

Each column entry may carry its own sensitivity and a transform:

```toml
[[column]]
name = "easting"
sensitivity = "site-location"   # default: the file's class
transform = "coarsen"           # drop | coarsen | pseudonymize | aggregate | none (default none)
grid_km = 10.0                  # coarsen
min_cell = 5                    # aggregate
```

## 4. Transforms

A tool that offers transforms MUST implement them as follows, so that two tools produce the same derived file from the same input. All transforms are deterministic: no clock, no global randomness.

- `drop`: the column is removed from the derived file.
- `coarsen`: a coordinate pair is snapped to the center of the grid cell that contains it: `center = (floor(v / g) + 0.5) * g`, with `g = grid_km * 1000` meters in the dataset's own projected meters. The cell origin is (0, 0) of the coordinate system. For geographic degrees, convert with a sphere of radius R = 6,371,008.8 m, so one degree of latitude = R * pi / 180 = 111,195.08 m (this one value is used everywhere; one longitude degree is that value times the cosine of the latitude). The default `grid_km` is 10.0. The minimums are `grid_km` >= 1.0 and `min_cell` >= 2; smaller values MUST be rejected with a message that says what to set. A coarsened point never moves more than `g * sqrt(2) / 2`; coarsening twice gives the same result as once; two points in one cell give one output.
- `pseudonymize`: HMAC-SHA256 of the value under a secret key held outside the exported tree (32 random bytes, created on first use, never exported); the output is `p-` followed by the first 12 hexadecimal digits. The same key and value give the same pseudonym.
- `aggregate`: group by the remaining non-numeric columns; sum or count the numeric ones. Groups with fewer than `min_cell` source rows (default 5; the minimum is 2, smaller values MUST be rejected) are removed. The number of removed groups and rows is recorded in the provenance and MUST NOT be shown by cell.

A derived file is written as `<name>.derived.csv` with `<name>.derived.dictionary.toml`. The derived dictionary carries the strictest class that remains, `derived_from` (source file name and the SHA-256 of the source), `transforms` (column, transform, parameters), `suppressed_cells`, `suppressed_rows`, and the date. The raw file is kept in a private directory that tools MUST exclude from exports.

## 5. Provenance and revocation

Any record a tool produces from a model that reads datasets (a run recording, a reply package, a published package) SHOULD carry a `[[datasets]]` list with, for each dataset: file name, SHA-256 of its dictionary, `class`, `indigenous`, the transforms applied, `permission`, and `withdrawn`. If any dataset is not `public`, the record SHOULD also state `contains_protected_inputs = true`.

If `withdrawn = true`, a conforming tool MUST refuse to export or package anything that uses the dataset and SHOULD warn when a model that uses it is opened.

## 6. Checks

A tool that claims conformance MUST be able to refuse, before an export or package is finished, in these cases. Each case is evaluated against every class present (3.1), and an unreadable or mistyped dictionary is itself a refusal (3.1.1):

1. A dataset used by an exported, packaged, or published model has class `unreviewed`, or a legacy answer of `yes` or `unsure` without a class (3.1.2).
2. A raw `site-location` or `personal` file is in an exportable path.
3. A `community-controlled` dataset lacks `permission = "recorded"`, `authority`, or `care_statement`.
4. A dataset is `restricted` or `withdrawn`.
5. A text file in the export contains a value from a non-public column of a dataset the model uses (see 6.1).
6. A model that uses a dataset with `indigenous = true`, or a class other than `public` or `unreviewed`, lacks documentation that names the authority or community and cites the CARE Principles.

Check 6 has one source of truth per implementation set: the acknowledgement file name, the CARE citation text, the words "CARE Principles", and the strictness order are defined once, and every other implementation (for example a scripting front end) MUST either call that implementation or be pinned to it by a shared test, so that they cannot drift.

An author MAY override a refusal with an explicit force option; the tool then MUST print the reason and write it into the export's provenance.

### 6.1 Value scan

Build a fingerprint set from the raw files of the datasets in use: numeric strings with 4 or more digits or 5 or more decimals, and any string cell of 6 or more characters in a non-public column. Scan every text file in the export (comma- and tab-separated values, plain text, JSON, TOML, Markdown, model source). On a hit, report the file and only the first and last two characters of the value; never print the value. Images and other binary files cannot be scanned; they rely on the provenance flag in section 5 and on check 6. Whether a file is media is decided by its content, never by its extension: recognized signatures are PNG, JPEG, GIF, WEBP (RIFF), ISO base media (`ftyp`), OGG, WOFF and WOFF2, TrueType and OpenType. Archives and PDF are containers, not media, and are refused when protected inputs exist. A file with a media name but no media signature is scanned as text if it is valid UTF-8 and refused otherwise (a `.zip` renamed `.png` is an archive, not an image). In a package with protected inputs, a file the tool cannot scan (unknown or binary content, archive, PDF, spreadsheet, columnar format) MUST be refused. Media can never be scanned, so with protected inputs it ships only beside the documentation of check 6, in pages and in packages. Anything the tool cannot decide is refused. A tool SHOULD decode UTF-16, SHOULD normalize Unicode (NFKC) on both sides of the comparison, SHOULD strip grouping separators (`,`, `_`, spaces) inside digit runs, and SHOULD normalize scientific notation to decimal before comparing.

### 6.2 Cluster rule

For a directory of datasets a tool SHOULD be able to list which may be copied to a shared cluster: class `public`, or `cluster = "transformed-only"` (derived files only), or `cluster = "yes"`. Everything else stays local.

## 7. Conformance

A tool conforms to level 1 if it reads the declaration in sections 3 and 3.2, treats a missing table as `unreviewed`, rejects unknown class values, and performs checks 1 to 4 of section 6.

A tool conforms to level 2 if it also implements the transforms of section 4 exactly, writes the provenance of section 5, and performs the value scan of 6.1 and check 6.

A tool conforms to level 3 if it also implements the cluster rule of 6.2.

A tool that claims support MUST state the specification version and level, and MUST NOT write `class = "public"` or `indigenous = false` on its own judgment; those are set by a person who has read the dataset's terms.

## 8. Worked example

All data below are invented.

`orchard-plots.csv` (synthetic):

```csv
plot,easting,northing,trees,owner
a1,412350.0,3701200.0,40,Rivera
a2,413980.0,3702410.0,12,Chen
a3,421100.0,3708800.0,31,Rivera
```

`orchard-plots.csv.dictionary.toml`:

```toml
description = "Synthetic orchard plots, for illustration only."
source = "Invented for this specification."
license = "CC0 1.0"

[sensitivity]
class = "personal"
indigenous = false
cluster = "transformed-only"

[[column]]
name = "plot"
sensitivity = "public"

[[column]]
name = "easting"
sensitivity = "site-location"
transform = "coarsen"
grid_km = 10.0

[[column]]
name = "northing"
sensitivity = "site-location"
transform = "coarsen"
grid_km = 10.0

[[column]]
name = "trees"
sensitivity = "public"

[[column]]
name = "owner"
transform = "pseudonymize"
```

With `grid_km = 10`, the cell size is 10,000 m. Easting 412350.0 becomes `(floor(412350 / 10000) + 0.5) * 10000 = 415000.0`; northing 3701200.0 becomes `3705000.0`. The first two plots share a cell and so share the same coarsened coordinates; the third lands in another (easting 425000.0, northing 3705000.0). The owner column becomes `p-` plus twelve hexadecimal digits that differ by key but never reveal the name. Counting trees by coarsened cell with `min_cell = 5` would give two cells holding two rows and one row; both are below five, so both are removed and the derived dictionary records `suppressed_cells = 2`, `suppressed_rows = 3`.

A model that reads `orchard-plots.csv` and is exported with the raw file in its exportable path is refused under check 2. The same model, built on `orchard-plots.derived.csv`, is accepted; its recording lists the derived dictionary under `[[datasets]]` with `contains_protected_inputs = true` because the source class is not `public`.

## 9. What this does not do

- It records governance. It does not replace consultation with the communities, nations, custodians, or individuals concerned, and `permission = "recorded"` is a statement by the user, not proof of agreement.
- It cannot decide whether data are Indigenous, sacred or sensitive. A person sets `indigenous` and `class`.
- It cannot read images (GIFs included), audio, video, fonts, or scanned documents as values; only the printable text runs inside a picture, video, sound, or font are scanned, and a scanned document's text is not recognized. Such files carry the provenance flag and the documentation check only.
- Coarsening and aggregation reduce, but do not remove, the risk of re-identification; the grid and the minimum cell size are defaults, not guarantees. Small or distinctive datasets may need stronger treatment or none at all.
- It does not enforce anything outside the tools that implement it. A person with the raw file can still copy it.
- It is not legal advice and does not satisfy any law, ethics board, or data agreement by itself.

## 10. Known limits

- Media is decided by content (magic bytes), not by extension, and anything undecidable is refused. A media file with an unrecognized signature is refused, not passed.
- Pictures (images and GIFs), video, sound, and fonts cannot be scanned for protected content: a file is decided to be one of these by its content (its magic bytes), not its name. They carry the provenance flag, and a model that uses a dataset with `indigenous = true` or a class above `unreviewed` needs the acknowledgement and CARE text (check 6) before they ship.
- Archives and spreadsheets cannot be read reliably; when protected inputs exist they are refused, not skipped. Move the content into a plain text format to ship it.
- The value scan finds only values it can fingerprint (numbers with enough digits or decimals, long strings). Short or common values, paraphrases, and derived quantities are not found.
- Derived files are believed only when their recorded hash matches a different, existing source file; a hand-written derived dictionary is not evidence.
- Every check depends on a person having set the class correctly. The tools do not infer it.

## 11. Changes

0.3 (2026-12-02): dictionary resolver (file, stem, and folder forms, added together); PDF counted as a container; media decided by content and undecidable files refused; single source for the G4 text; `class = ""` is an error; radius statement corrected to 111,195.08 m per degree (0.2 and earlier said 111,194.93, which is the value for R = 6,371,000 m); minimums restated.

0.2 (2026-12-02): one strictness order, display only; each rule is evaluated against every class present; fail closed on unreadable or mistyped input; legacy `yes` and `unsure` answers gate as `restricted`; minimums `grid_km` >= 1.0 and `min_cell` >= 2; metres per degree fixed at 111,194.93; known limits.

0.1 (2026-12-01): first draft.
