# The Windows installer

How the installer is built, tested and released. The installer is Tauri's
NSIS bundle: one file, `Logos_0.1.0_x64-setup.exe`. It is **not signed**, so Windows SmartScreen
warns when it is first run (README, "Limits").

## What is in it

- The app (`Logos.exe` or `logos-app.exe`, whichever Tauri names it; the install test finds it).
- The web page template in `web`, from which `logos export-page` makes a page; the app holds its
  own copy.
- The bridge jar `logos-bridge-0.0.0.jar` beside the program. The jar keeps the bridge's own
  version (`bridge/build.gradle.kts`); the program finds it by that name (`BRIDGE_JAR` in
  `crates/logos-bridge-client/src/config.rs`).
- The examples, as `models/`.
- NetLogo is not in it.
- **The `logos` command-line program, as an optional component**. The wizard
  has a components page after the folder page with two boxes: "The logos command" (ticked) puts
  `logos.exe` beside the app, and "Add Logos to the PATH" (unticked) adds the install folder to the
  current user's `PATH`, so a new terminal finds `logos`. The uninstaller removes `logos.exe` and
  takes the folder out of the `PATH` again, leaving a `PATH` it never changed alone. Ticked by
  default because the README and getting-started tell people to run `logos`, it costs only disk
  space and a silent install (a class, a script) gets it without asking; the `PATH` is unticked
  because it changes the user's environment. Silent installs use `/CLI=0` (leave the command out)
  and `/PATH=1` (add it to the `PATH`), before `/D=`. `logos --version` prints
  `logos 0.1.0 (<12-character commit>)`, with `-dirty` after the commit for a build with
  uncommitted changes. A build outside git takes the commit from `LOGOS_BUILD_SHA` (older name
  `LOGOS_COMMIT`), else from `crates/logos-cli/build-sha.txt`, which `git archive` fills in, else
  prints `unknown`. Replay files record the same build id (`logosVersion`); it is never compared,
  so a file made by another build opens and replays.
- It registers `.lga` (Logos assignment) and `.lgs` (Logos submission) for the current user and
  puts a shortcut in the Start menu. The uninstaller removes both. A double-clicked file reaches
  the program as its first argument (`startup_model` in `main.rs`): an `.lga` unpacks and opens, an
  `.lgs` shows a message saying to open the assignment's model first, because checking a
  submission needs it.

## How it is configured

Tauri's own NSIS template has no page for optional components, so `tauri.bundle.conf.json` points
at a copy of it, `crates/logos-app/installer/installer.nsi` (`bundle.windows.nsis.template`), taken
from the tag `tauri-cli-v2.12.3` of the Tauri repository (the version the workflow installs) with
the edits marked `LOGOS` in it: a components page after the folder page; the two optional
sections and the `PATH` edit (PowerShell, in the current user's `Environment` key, kept as an
expandable string); `/CLI=` and `/PATH=` read in `.onInit`; the uninstaller's two lines; the
template's own `WebView2` and `Install` sections renamed with a leading `-` so the page does not
list them. The command's file comes from the environment variable `LOGOS_CLI_EXE`, which the
workflow sets after building `logos-cli`; a build outside the workflow needs it set too. When the
Tauri command line is upgraded, take the new upstream template and redo the `LOGOS` edits.

The wizard's pictures are the Logos mark on a dark background: `installer/header.bmp` (150x57, the strip at the top of each page) and `installer/sidebar.bmp` (164x314, the welcome and finish pages), set with `headerImage` and `sidebarImage` in `tauri.bundle.conf.json`, and `icons/icon.ico` as the icon of the installer. The uninstaller takes the same icon and header (two more `LOGOS` edits in the template, because Tauri has no setting for them). `installer/make-images.py` makes the two BMP files from `docs/media/logo` (Pillow and ImageMagick); run it again when the logo changes.


`crates/logos-app/tauri.conf.json` has `bundle.active` false, so `cargo build` and `cargo run` are
unchanged. `crates/logos-app/tauri.bundle.conf.json` is merged over it by
`tauri build --config tauri.bundle.conf.json`: it turns the bundle on, picks NSIS, lists the file
types and the resources. The version is in `tauri.conf.json` and `crates/logos-app/Cargo.toml`
(and `Cargo.lock`, `app/package.json`); the workflow refuses a build where they disagree.

## Paths of the building computer

Anything that is published is built through `cargo xtask release-build`, which runs the command
it is given with this computer's home, cargo, rustup, source and target folders rewritten, so the
programs carry none of them. A build on your own computer, from the repository root:

```powershell
cargo xtask release-build -- cargo build --release -p logos-web --target wasm32-unknown-unknown
cd app; npm run build; cd ..
cargo xtask release-build -- cargo build --release -p logos-cli
$env:LOGOS_CLI_EXE = "$PWD\target\release\logos.exe"
cd crates\logos-app
cargo xtask release-build -- tauri build --config tauri.bundle.conf.json --bundles nsis
```

## Features and license texts

The installer is built with the default features, as a source build is: that includes `llm-and-publishing` (the `llm:` extension, publishing, and the ODD data). It ships `THIRD-PARTY-LICENSES.txt` beside the program; the workflow runs `cargo xtask licenses --check` first.
