# Contributing to Logos

Thank you for reading the code. This page gets you from a clone to a passing test run, tells you
which tests need more than Rust, and lists what a change has to keep true.

For what the parts are and how they fit together, read [docs/architecture.md](docs/architecture.md)
first, then [docs/repo-layout.md](docs/repo-layout.md) for where each thing lives. Every crate has a
`README.md`, and the top of each crate's `lib.rs` (or `main.rs`) is its map.

## The rule everything serves

A model run with the same seed gives the same numbers, pictures, and error messages as
NetLogo 7.0.4, bit for bit. Faster paths (closures, the JIT, parallel mode, the GPU) must give what
the plain interpreter gives. When you are unsure whether a change is safe, ask whether it can change
a number, the order of random draws, or the text of an error. If it can, it needs the equality
checks below, not just a passing unit test.

## Build

You need Rust (stable, 1.97 or later; `rust-toolchain.toml` selects it and adds rustfmt and clippy)
and, for the app's front end, Node.js 22 or later. Clone, then build the front end before the app,
because Tauri embeds `app/dist` when `logos-app` is compiled:

```
git clone https://github.com/well-noted/Logos.git
cd Logos
cd app && npm ci && npm run build && cd ..
cargo build --release -p logos-app -p logos-cli
```

Without the front end the app still builds and shows a page asking for it. The native engine and
the `logos` command need neither the front end, NetLogo, nor Java.

### Windows

Install Visual Studio Build Tools 2022 with the "Desktop development with C++" workload (the MSVC
linker), then Rust from rustup. This is the supported platform; `.github/workflows/ci.yml` builds
and tests it on `windows-latest`.

### Linux

Builds and tests on Linux are in testing. On Ubuntu, install
what Tauri, sound and USB need:

```
sudo apt-get install -y --no-install-recommends \
  build-essential pkg-config libssl-dev libxdo-dev file curl wget \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  libgtk-3-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev \
  libasound2-dev libudev-dev
```

Every crate except `logos-app` builds without the WebKit libraries, so
`cargo build --release --workspace --exclude logos-app` is enough to work on the engine. A few
tests record answers made on Windows (backslash paths, CRLF line ends) and are `#[ignore]`d on
other systems.

### macOS

Install the Xcode command line tools (`xcode-select --install`) and Rust, then build as described
above. Mac builds are in testing, and a prebuilt Mac download is not offered yet. The JIT needs
executable memory, so a Mac build is ad-hoc signed without the hardened runtime.

### The WebAssembly engine

Models exported as web pages carry the native engine built for WebAssembly, and the front end's
build puts it in the page template:

```
rustup target add wasm32-unknown-unknown
cargo build --release -p logos-web --target wasm32-unknown-unknown
```

Build it before the front end, and the front end before the app: without it `npm run build` prints
a warning, and that build of the app can't export web pages.

### The JVM bridge and NetLogo

Only the NetLogo engine needs these; the native engine does not. Install NetLogo 7.0.4 and a JDK
17 or later, then:

```
cd bridge
./gradlew jar          # .\gradlew.bat jar on Windows
```

Logos finds NetLogo through `LOGOS_NETLOGO_HOME` and the usual install folders, and the bridge jar
through `LOGOS_BRIDGE_JAR` or `bridge/build/libs`. See [bridge/README.md](bridge/README.md).

## Test

Run the whole Rust workspace, the front end's tests and its type check:

```
cargo test --workspace
cd app && npm test && npx tsc --noEmit -p .
```

`cargo test --workspace` needs neither NetLogo, nor Python's packages, nor a GPU: tests that need
them are `#[ignore]`d with the reason, or skip and say why. CI also builds in release mode
(`--release`), which several slow tests expect.

### One crate

```
cargo test -p logos-syntax                    # one crate
cargo test -p logos-engine-native --test recorded    # one integration-test file
cargo test -p logos-experiment gini           # tests whose name contains "gini"
cargo test -p logos-engine-native -- --list   # every test name, without running
```

### What needs something more

| Tests | Need | How to run |
| :--- | :--- | :--- |
| Compared with NetLogo itself (`logos-native-bridge`, `logos-bridge-client`, parts of `logos-capabilities`, `logos-experiment`, `logos-cli`) | NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`) | `cargo test -p <crate> -- --ignored --test-threads=1` |
| Conformance against NetLogo's recordings | the recordings, in `LOGOS_CONFORMANCE_DIR`; they are not in this repository | skipped with a message when absent |
| `py` extension, notebooks | Python 3.10 or later; the notebook tests also need `numpy`, `pandas` and `matplotlib` | installed in the Python on your path |
| `sr` extension | R | ignored without it |
| GPU diffusion | the `gpu` feature and an adapter | `cargo test -p logos-engine-native --features gpu`; with no adapter a test fails unless `LOGOS_GPU_ALLOW_NONE=1` |
| The Python client | `cargo build -p logos-cli` first (the tests start `logos serve`; `LOGOS_BIN` names another build), then `pip install -e "./python[test]"` | `cd python && pytest tests` |
| The Java bridge | NetLogo 7.0.4 and a JDK | `cd bridge && ./gradlew test` |
| The build without default features | nothing extra | `cargo test -p logos-capabilities -p logos-cli -p logos-engine-native --no-default-features` |
| The JIT | the `jit` feature; at run time it is on for x86-64 Windows and Linux unless `LOGOS_JIT=0`, and elsewhere only when `LOGOS_JIT` is set | `cargo test -p logos-engine-native --features jit` |

Some `#[ignore]`d tests are slow, not unavailable (a model run for minutes, timings). Their reason
says so; run them with `--ignored` when you change what they cover.

### The equality sweep

When a change could alter what a model computes or draws, run the equality sweep: it compares the
world NetLogo leaves with the world the native engine leaves, for every model in the Models Library,
after setup and after every go step. It needs NetLogo 7.0.4 and the bridge jar. The full description
and options are in [docs/equality-sweep.md](docs/equality-sweep.md); the short form is:

```
cargo build --release -p logos-native-bridge --features jit --example equality --example worlds
target/release/examples/equality --out equality-out --commit $(git rev-parse --short HEAD)
```

`--only TEXT` runs the models whose path contains the text, and `--every K` runs a sample. To
check that the engine's own modes (tree, closures, JIT) leave the same worlds, run
`tools/worlds/compare.py` (its header says how). "Within X percent" is never a result: a world
matches exactly, or the model is reported as differing, with the step and the line.

## Before you open a pull request

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`, and the crate-level tests above that your change touches
- [ ] In `app/`: `npm test` and `npx tsc --noEmit -p .`, if you changed the front end
- [ ] `cargo xtask check-encoding` (no mis-encoded text) and `cargo xtask check-engine-interface`
      (the engine interface document has a row for every method)
- [ ] Generated files regenerated, not edited by hand: after changing a capability,
      `cargo run -p logos-capabilities --features llm-and-publishing --example reference` (writes `protocol/API.md`) and
      `--example python` (with the same `--features`; writes `python/src/logos_client/_capabilities.py`); after changing what the
      engine supports, `cargo xtask conformance report` and `cargo xtask native-coverage` write
      `docs/conformance-report.md` and `docs/native-coverage.md`
- [ ] A change that could alter numbers, random-draw order, drawings or error text has the equality
      sweep (or the part of it that covers the change) in the description, with numbers
- [ ] A change to the bridge protocol updates `protocol/PROTOCOL.md`, `logos-protocol`, and `bridge/`
      together
- [ ] New tests for new behavior, and a refactor shows it changed nothing: say how (the same test
      list before and after, a byte-identical moved file, the sweep)
- [ ] A user-visible change has its page in `docs/` updated, and the README's table if it is new

One concern per commit, with a plain descriptive title.

## How to write code here

**Comments are for the next reader.** Say what the code does and why, in American spelling. Do not
narrate history ("now", "previously", "as before"), name the person or ticket that asked for it, or
number steps: the version control log has those. A module's first lines (`//!`) say what is in it and
the one rule that keeps it honest.

**Do not "improve" logic in a refactor.** A move or a restructuring changes where code lives, not
what it computes. If you find a bug while moving code, fix it in its own commit, with a test.

**The files that must not change by accident.** The fdlibm ports (`strict*.rs`) and `hqr2` in
`linalg.rs` are bit-exact copies of published algorithms; move them if you must, but do not
edit them. Random draws are made in NetLogo's order; do not reorder iteration over agents.

**Tests sit beside the code they test.** A short test module stays at the bottom of its file. A
module of about 400 lines or more goes in a sibling `tests.rs` (`#[cfg(test)] mod tests;`) that starts
with `use super::*;`, so it keeps access to private items. Name a test for what it checks, not for the
step of the work that wrote it.

### Error handling

Three styles are in use, and each has one job:

- **Engine and protocol errors are `String` messages** (usually in a `Result<_, String>`): their text
  is what NetLogo says, and tests compare it. Do not wrap them in an error type that changes the text
  on display.
- **Library crates and the app use `thiserror` enums** where callers need to match on the kind of
  failure, and `Result<_, String>` where a message is all a caller will use.
- **`anyhow` is for `xtask` only**, the repository's own automation.

### Dependencies

`cargo xtask licenses --check` fails on a dependency whose license is not allowed. A dependency that is only for tests goes in `[dev-dependencies]`. If you remove the last use
of a dependency, remove it from the manifest.

## Licenses

Logos is MIT OR Apache-2.0 (see `LICENSE-MIT` and `LICENSE-APACHE`), except `bridge/`, which runs
inside NetLogo's process and is GPL-3.0-or-later (`bridge/LICENSE`). Models in `corpus/` keep their
own licenses.
