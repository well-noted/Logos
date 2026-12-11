# Corpus

Models used by the round-trip tests and the conformance tests. `manifest.toml` lists every model, where it comes from and its SHA-256 hash.

## Commands

```
cargo xtask corpus list           show every entry and collection
cargo xtask corpus verify         check available files against their hashes
cargo xtask corpus verify --all   also fail if NetLogo or a download is missing
cargo xtask corpus fetch          download `url` entries into corpus/.cache, then verify
```

`verify` without `--all` skips entries whose NetLogo install isn't present, so it passes on machines and CI jobs without NetLogo. Set `LOGOS_NETLOGO_HOME` if NetLogo is installed somewhere other than the default location.

## Manifest format (version 1)

```toml
version = 1

[[model]]
id = "aa4-combined"              # lowercase letters, digits, `-` and `.`; unique
set = "C3"                       # corpus set (C1 to C4, see manifest.toml)
source = "repo"                  # "repo" | "netlogo-install" | "url"
path = "own/aa4-combined/AA4-Combined.nlogox"
sha256 = "d01ec708..."           # 64 lowercase hex characters
license = "CC-BY-NC-SA-3.0"      # SPDX identifier where one exists
netlogo = "7.0.4"                # required for source = "netlogo-install"
url = "https://..."              # required for source = "url", not allowed otherwise
tags = ["primary", "file-io"]    # optional
notes = "..."                    # optional

[[collection]]                   # many files, no per-file hashes
id = "nl704.models-library"
set = "C1"
source = "netlogo-install"       # the only supported source for collections
netlogo = "7.0.4"
root = "models"
extensions = ["nlogox"]
license = "various"
notes = "..."                    # optional
```

How `path` is resolved:

| `source` | `path` is relative to |
|---|---|
| `repo` | this `corpus/` folder |
| `netlogo-install` | the NetLogo install folder for the `netlogo` version |
| `url` | `corpus/.cache/<id>/` (a plain file name) |

Paths always use `/`, even on Windows, and may not contain `..`.

## Published models (C4)

`published/` holds models from journal articles (JCAA), unchanged, each folder with its license and a README; `published/compare/` has the method and NetLogo 7.0.4's tables for checking them. Tags `published` and `jcaa`; `expected-fail-B1` marks a model the native engine is known to get wrong until `n-of` with N equal to the agentset's size draws as NetLogo does. See `published/README.md`.

## Reference results

`reference/` holds output produced by NetLogo itself, used as the expected values in conformance tests. Each file is listed in `manifest.toml` with the tag `reference`, except the files in `reference/conformance/`, which its own `index.json` lists with their hashes.

`reference/conformance/` holds the native engine's conformance recordings: the world of each model in `conformance.toml` after setup and after chosen counts of `go` iterations, random number sequences and the primitive table. `cargo xtask conformance record` writes them; the format and how to make them are in `reference/conformance/README.md`. The models are listed in `manifest.toml` with the tag `conformance`.

`conformance-models/` holds copies of the Models Library files those recordings were made from, so the conformance tests run without NetLogo; its README has the license.

`aa4-n3-limit1-netlogo-7.0.4.csv` was produced with NetLogo 7.0.4's headless BehaviorSpace on Windows, on NetLogo's bundled Java runtime. `netlogo-headless.bat` in 7.0.4 fails when NetLogo is installed in a path with spaces (NetLogo 7.0.4's launcher does not quote the path), so Java was called directly:

```powershell
$NL = "C:\Program Files\NetLogo 7.0.4"
& "$NL\runtime\bin\java.exe" -Xmx4g "-Dfile.encoding=UTF-8" "-Djava.awt.headless=true" `
  "-Dnetlogo.extensions.dir=$NL\extensions" "-Dnetlogo.models.dir=$NL\models" "-Dnetlogo.docs.dir=$NL" `
  --add-exports=java.base/java.lang=ALL-UNNAMED --add-exports=java.desktop/sun.awt=ALL-UNNAMED --add-exports=java.desktop/sun.java2d=ALL-UNNAMED `
  -cp "$NL\app\netlogo-7.0.4.jar" org.nlogo.headless.Main `
  --model "<repo>\corpus\own\aa4-combined\AA4-Combined.nlogox" `
  --experiment N3-limit1 `
  --table "<repo>\corpus\reference\aa4-n3-limit1-netlogo-7.0.4.csv"
```

Headless BehaviorSpace does not update plots unless `--update-plots` is given; this file was produced without it.

## Legacy conversion

`legacy/` holds `.nlogo` files and NetLogo 7.0.4's GUI conversion of each, used by `a9_conversion_matches_the_netlogo_gui` (`crates/logos-bridge-client/tests/model_tools.rs`). The test pairs `<name>.nlogo` with `<name>-gui-7.0.4.nlogox`. The folder is ignored by git until each file's license is recorded; until then it is not in the repository.

To make a GUI conversion: open the `.nlogo` in NetLogo 7.0.4 with File > Open, accept the conversion, choose **Skip** when asked whether to convert widgets to the new sizes, and save with File > Save As under the name above. Don't run the model first.

Current files: `lhv.nlogo` (Long House Valley, NetLogo 5.0.3; license not yet known) and `ants-benchmark.nlogo` (`test/fileformat/Ants Benchmark.nlogo` from the NetLogo repository at `v7.0.4`, NetLogo 6.0-M4; BSD license in its info tab). `*-resized.nlogox` files are GUI conversions with "Resize and adjust positions", kept for comparison.

## Rules

- Files under `corpus/` are test fixtures. Don't edit them; add a new entry instead. `.gitattributes` stops git from changing their line endings.
- Every model committed here has a `LICENSE.md` in its folder.
- Models from the Models Library and CoMSES are referenced, not committed.
- Changing a hash means the reference results recorded for that model are no longer valid. Re-record them in the same PR.

## License

**A statement of what the project intends, not legal advice.** Nothing in this folder is under the repository's MIT or Apache-2.0 license.

- **The models** are NetLogo 7.0.4 Models Library files (copyright Uri Wilensky) and
  AA4-Combined, all under Creative Commons Attribution-NonCommercial-ShareAlike 3.0
  (CC BY-NC-SA 3.0): give credit, don't use them commercially, and share changes under the same
  license. Each model's Info tab and `manifest.toml` (`license`) say so. Entries in
  `manifest.toml` that are only downloaded or read from a NetLogo install keep the license they
  came with.
- **The recordings** in `reference/` are data made by running those models in NetLogo 7.0.4,
  and are offered under the same license, CC BY-NC-SA 3.0. They will not be in the public
  source tree: they are published as an archive attached to a release, with a script that
  downloads it and checks its hashes. The conformance tests skip, with a message, when
  the archive is not there. The saved primitive tables are never published (see
  `reference/README.md`).
- **Logos's programs do not read this folder** (only tests do), so nothing here is needed to
  build or run Logos.

**If you use Logos commercially**, leave `corpus/` and the recordings archive out of what you
distribute or use, and don't run the conformance tests on them; the engine, the app and the
CLI do not need them. The JVM bridge in `bridge/` is GPL-3.0-or-later and needs an installed
NetLogo (also GPL); if you can't accept the GPL for that part, leave `bridge/` out as well and
use the native engine (the README's license section says what is under which license).
