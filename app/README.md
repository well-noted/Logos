# Logos desktop app: front end

The front end of the Logos desktop app. The host is `crates/logos-app`, a Tauri 2 program that embeds what this folder builds into `app/dist`.

- TypeScript with Preact and Preact signals for the interface, CodeMirror 6 for the code editor, `marked` for Markdown, IBM Plex fonts (bundled, SIL Open Font License). Every dependency is MIT, Apache-2.0 or OFL; `npm ls --all` lists them.
- No server and no network port. The host talks to the front end through Tauri commands, events, and a Tauri channel for view frames.

## Building

Needs Node.js 22 or later (on Windows: `winget install OpenJS.NodeJS.LTS`).

```
cd app
npm ci
npm run build        # writes app/dist
cd ..
cargo run -p logos-app --release
```

`npm run watch` rebuilds on every change; rebuild the host to pick it up (Tauri embeds `app/dist` at compile time). `npm run check` type-checks; `node build.mjs --test` runs the front-end tests (theme contrast).

Without `app/dist`, `cargo build` still works and the app shows a page asking for the front end to be built, so `cargo test --workspace` doesn't need Node.

## The mobile companion's phone app

`src/mobile` is a second, separate front end: the web app paired phones open. `npm run build` writes it to `app/dist/mobile`, and the host includes it in the program and serves it from the companion's own listener over HTTPS (`crates/logos-app/src/companion.rs`). It talks only to that listener, never to Tauri. To look at it in a browser without Logos or a phone, `node dev/companion-harness/server.mjs [view|run|edit]` serves it on `http://localhost:47816/` with a made-up model; that stand-in has none of the listener's security.

## Opening a model from the command line

`logos-app path\to\model.nlogox` opens the model once NetLogo is ready.

## Working without NetLogo

`dev/mock-bridge.py` stands in for the JVM bridge so the screens can be worked on where NetLogo isn't installed (for example in a sandbox). It speaks enough of protocol 1 to open a model, run commands (also during a run), send snapshots, stream a pretend view, change a run's speed and stop condition, and answer monitors. It has no plots and its Apply removes nothing. It does not run NetLogo code, and no test of NetLogo behavior may use it.

```
LOGOS_JAVA=app/dev/mock-bridge.py
LOGOS_NETLOGO_HOME=<a folder containing app/netlogo-7.0.4.jar, which may be empty>
LOGOS_BRIDGE_JAR=<any existing file>
```

## Working with neither NetLogo nor Java

With the Engine setting on the native engine (the walkthrough, Settings, or "Use the native engine" on the start screen), the app starts no NetLogo: models open, run and show their view on the native engine (`crates/logos-native-bridge`), and NetLogo starts only when a model needs a primitive the native engine lacks. To try this on a computer that has NetLogo, hide it from the app (and from `logos`):

```
LOGOS_NO_NETLOGO=1
```

`crates/logos-cli/tests/no_netlogo.rs` runs `logos` this way, with no Java on its path either.

## How `src` is laid out

Each folder of `src` is one feature, and a few shell files sit at the top (`app.tsx`, `main.tsx`, `state.ts`, `ipc.ts`, `commands.ts`, `themes.ts`, `i18n.ts`). The three largest screens are built from small pieces so that each file does one job:

- `flow/tab.tsx` is the Flowchart tab; `flow/chart/` holds its state hooks (one per concern: selection, pointer, edits, viewport) and its sections. `flow/types.ts` has the shapes of the host's view.
- `landscape/tab.tsx` is the Landscape tab; `landscape/parts/` holds its hooks and panels in the same way. `landscape/scene.ts` is its three.js scene.
- `mobile/flow.tsx` is the phone's flowchart; `mobile/flowview/` holds its hooks and components.
- `view3d/core.ts` is what every three.js view shares (the renderer, the resize and draw loop, and disposal); `network`, `points` and `landscape` draw their own content on top of it. three.js loads on first use, so nothing reaches the scene files through a barrel.
- `calibration/parts/`, `view3d/legend/` and `classroom/` follow the same pattern: a thin top-level component, with the hooks and sections beside it.

The pattern for a large component is: one hook per cluster of state (it takes only the names it needs and returns the names others use), one component per section, and a short `context.ts` that gives the hooks' results one type.

`dev/` has stand-in hosts for looking at a screen in a browser; `dev/host.ts` is the one typed fake of the Tauri host they share, and `npx tsc -p dev --noEmit` checks them.

## Where things are

| File | What |
|---|---|
| `src/app.tsx` | The window: menus, regions, model document |
| `src/firstrun/launcher.tsx` | Start screen and first launch: finding NetLogo, the engine check |
| `src/interface/tab.tsx` | Interface tab: toolbar, run strip, widgets, the view, pop-out view |
| `src/editor/code.tsx`, `src/info/tab.tsx` | Code and Info tabs |
| `src/interface/editor.tsx` | Interface edit mode: moving, resizing, adding and deleting widgets, property sheets, world settings, undo |
| `src/shell/inspector.tsx` | Agent inspector, watches, pause when |
| `src/editor/search.ts`, `src/editor/searchpanel.tsx` | Search and replace across code, Info and widgets |
| `src/project/recovery.tsx` | Autosave on focus loss, restoring an autosaved copy, models changed on disk |
| `src/project/project.tsx` | Files activity, project setup and secrets |
| `src/project/data.tsx` | Data file preview and data dictionary editor |
| `src/experiments/panel.tsx`, `src/experiments/bspace.ts` | The experiment editor, the run dashboard and results |
| `src/shell/panels.tsx` | Activity bar, outline, bottom panel (Command Center, Output, Problems, Log, Activity), status bar |
| `src/settings/settings.tsx`, `src/themes.ts` | Settings, built-in and custom themes |
| `src/editor/netlogo.ts` | NetLogo names by class (from the primitive table and the model), for highlighting |
| `src/shell/menu.tsx`, `src/shell/dialog.tsx` | Context menus; confirmations with "Don't ask again" |
| `src/editor/diff.tsx` | Comparing the model's code with the saved file, git HEAD or another model |
| `src/interface/snap.ts` | Shift-drag snapping in interface edit mode |
| `src/commands.ts`, `src/shell/palette.tsx` | Every action, keyboard shortcuts, command palette |
| `src/state.ts`, `src/ipc.ts`, `src/view2d/frames.ts` | App state, calls into the host, view frames |
