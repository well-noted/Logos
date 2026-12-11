# Repository layout

Where things are in this repository. To build and test it, see [CONTRIBUTING.md](../CONTRIBUTING.md);
for how the parts fit together, see [architecture.md](architecture.md).

## Layout

```
Cargo.toml                 the Rust workspace (every folder under crates/)
Cargo.lock                 the exact dependency versions
rust-toolchain.toml        the stable channel, with rustfmt and clippy
CONTRIBUTING.md            how to build, test and change Logos
README.md                  what Logos is, for users
app/                       the desktop app's front end (TypeScript, Preact); app/README.md
  src/                     the front end; src/mobile/ is the mobile companion's phone app
  tests/                   the front end's tests (node build.mjs --test)
  dev/                     the harnesses that run parts of the front end in a browser
bridge/                    the JVM bridge into NetLogo 7.0.4, GPL-3.0-or-later (bridge/LICENSE)
crates/                    the Rust crates; each has a README.md
protocol/
  PROTOCOL.md              the bridge protocol, for both sides
  API.md                   the capabilities, for the local API, Python and MCP (generated)
python/                    the Python client, logos-client (python/README.md, python/tests)
corpus/
  own/aa4-combined/        AA4-Combined and its data (CC BY-NC-SA 3.0)
  published/               JCAA models (CC BY 4.0, MIT) with licenses and the NetLogo comparison method
  conformance-models/      the 24 conformance models from the Models Library (CC BY-NC-SA 3.0)
  landscape/               the landscape test grids (corpus/landscape/README.md)
  multiplex/               the multiplex extension's test networks
  manifest.toml            the models the corpus tests read, with their hashes
  conformance.toml         the conformance suite: models, seeds and file hashes
examples/                  Logos's own models, listed in the Models Library by library.toml
equations/                 the equation catalog (catalog.jsonl), its golden values and the
                           NetLogo code each equation inserts into a model
verification/              machine-checked claims about the equations (claims.toml, lean/)
landscape/                 primitives.toml, the landscape extension's primitives as data, and
                           the NetLogo code of its equations
multiplex/primitives.toml  the multiplex extension's primitives, as data
tools/                     scripts that are not part of a build
  worlds/                  compare.py: the native engine's worlds, run every way, compared
  installer/               a test of the Windows installer
  equations/               records NetLogo's values for the equation catalog (golden.py) and
                           checks the multiplex equations against the full model
  landscape/               checks of the landscape equations, and GRASS GIS reference outputs
  basemap/                 makes the map tiles the Landscape view's basemap uses
  place-search/            builds the list of places the Place search uses
  latex-png/               turns LaTeX into the picture for a model's Info tab
  java-trig/               records Java's sin and cos, for the engine's trigonometry test
docs/                      the guides, design notes and reports (docs/README.md is the index)
.github/workflows/         ci.yml (Windows), release-installer.yml
```

Some of these folders hold files the public source tree leaves out; a link to one of them in a
guide shows as plain text there.

The recordings of NetLogo 7.0.4 that the conformance tests compare against are not in this
repository; the tests that need them skip, saying so.

## The crates

```
crates/
  logos-app/               the desktop app's host (Tauri): open models, runs, settings
  logos-cli/               the `logos` command
  logos-capabilities/      what Logos can do to a project, described once for the app, the
                           local API, the MCP server and the assistant
  logos-api/               the local API: JSON-RPC over a WebSocket on 127.0.0.1
  logos-engine-native/     the native engine: NetLogo's world, random numbers and interpreter
  logos-native-bridge/     the bridge protocol answered by the native engine, so models run
                           without NetLogo or Java
  logos-bridge-client/     starts the JVM bridge and talks to it
  logos-protocol/          the bridge protocol's messages (protocol/PROTOCOL.md)
  logos-experiment/        BehaviorSpace experiments, designs, calibration, comparing engines
  logos-syntax/            the lossless lexer and parser for NetLogo code
  logos-lsp/               diagnostics and the language server (`logos lsp`)
  logos-nlogox/            reads and edits .nlogox files without losing anything
  logos-project/           projects: logos.toml, checks, split code, the Flowchart's file
  logos-secrets/           keys in Windows' credential store or an encrypted file
  logos-llm/               recording, replay and budgets for models that call language models
  logos-readers/           the files a user attaches or grants to the assistant, read as
                           untrusted input
  logos-geo/               geospatial operations for the gis extension
  logos-nw/                network analysis for the nw extension
  logos-landscape/         terrain, water flow, cost and visibility on grids, for the landscape
                           extension
  logos-landscape-record/  a landscape model's view hints, its patch grids from a run, and
                           recordings of a run
  multiplex/               measures and removal experiments on multiplex networks, for the
                           multiplex extension
  logos-hohokam/           canal layers for the Hohokam irrigation model
  logos-hubnet/            a HubNet server for models on the native engine
  logos-sound/             a synthesizer and sound files for the sound extension
  logos-video/             recordings and movies for the vid extension
  logos-interface/         what running a model's interface needs on any computer: the model
                           built from a model file, and the commands buttons and widgets give
  logos-web/               the native engine built for WebAssembly, for models exported as a web
                           page
  logos-export/            models exported as a web page, as one HTML file
  logos-platform-fs/       the file reads the engine makes: std::fs, or the files a web page
                           carries
  logos-protect/           shareable derivatives of protected data files
  logos-publish/           publishing a model with its evidence: CoMSES's layout, an RO-Crate,
                           and the routes to CoMSES and Zenodo
  xtask/                   repository automation (cargo xtask ...)
```

## Toolchain

| Tool | Version | Used for |
| :--- | :--- | :--- |
| Rust (rustup) | stable; at least 1.97 (`rust-version` in `Cargo.toml`) | everything under `crates/` |
| C toolchain | Visual Studio Build Tools 2022 ("Desktop development with C++") on Windows; Xcode command line tools on macOS; `build-essential` and the libraries in [CONTRIBUTING.md](../CONTRIBUTING.md) on Linux | the linker Rust needs, and some dependencies |
| Node.js | 22 or later (CI uses 24) | the front end in `app/` |
| JDK | 17 or later | building the bridge; NetLogo's own runtime runs it |
| NetLogo | 7.0.4, installed normally | the bridge compiles against and runs with its jars; not needed for the native engine |
| Python | 3.10 or later (optional) | the Python client, notebooks, and models that use the `py` extension |

## Finding NetLogo

Logos looks for NetLogo 7.0.4 in `LOGOS_NETLOGO_HOME`, in the folder chosen in the walkthrough
or Settings, and in the usual install folders (`C:\Program Files\NetLogo 7.0.4\` and the
like). Paths with spaces work. `LOGOS_BRIDGE_JAR` names a bridge jar other than the one
built in `bridge/build/libs`. `LOGOS_NO_NETLOGO=1` hides NetLogo from the app and from `logos`,
to try the native engine alone on a computer that has NetLogo.

## Repository automation

`cargo xtask` with no command lists the repository's automation: the corpus, the conformance
report, the native engine's coverage of the Models Library and its speed against NetLogo, the
dependency licenses, the encoding check and the engine interface check.
