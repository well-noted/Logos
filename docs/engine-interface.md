# The engine interface

Everything Logos asks of a modeling engine, in one place: each call the bridge protocol
carries, each method of the `Engine` trait, what it does, who makes the call, whether it
depends on NetLogo's own model code or on what NetLogo draws, and whether the native engine's
bridge answers it the same way. Someone who adds an engine, or replaces one, starts here.

An engine is reached in two ways:

- **The bridge protocol** (`protocol/PROTOCOL.md`): JSON requests, responses and notifications,
  and binary frames, between a client and a bridge process. NetLogo 7.0.4 is served by a Java
  bridge (`bridge/`); the native engine (`logos-engine-native`) is served by a bridge written
  in Rust (`logos-native-bridge`) that runs inside the client's process and speaks the same
  protocol. The client is `logos-bridge-client`.
- **The `Engine` trait** (`crates/logos-capabilities/src/engine.rs`): the few operations the
  capability layer needs (run commands, run a model, read reporters, take a picture, apply code,
  run experiments). The capability layer is what the app's assistant, `logos mcp`, the Python
  client and `logos serve`'s local API call. Each host implements the trait on top of a bridge.

`cargo xtask check-engine-interface` fails, naming the method, when `protocol/PROTOCOL.md`, the
`Engine` trait or the bridge sources have a method that this document has no row for, or when
this document has a row for a method that is gone. A test in `crates/xtask` runs the same check,
so `cargo test` fails too. The rows are the tables below: the name in the first cell is what the
check reads.

## How to read the tables

**Callers** are listed by crate and file. "Every client" means the handshake or shutdown that
`logos-bridge-client` sends for any bridge it starts. Tests are not listed unless nothing else
calls the method.

**NetLogo needed** says what ties the call to NetLogo, in these terms:

- *Model*: NetLogo's compiler, its runtime or its language semantics produce the answer.
  Another engine needs its own equivalent, or the call has no meaning for it.
- *View*: the answer is NetLogo's drawing of the world.
- *Plots*: the answer is NetLogo's plot objects (the interface's plots, with their pens).
- *Window*: nothing here needs NetLogo's GUI window; the Java bridge runs NetLogo headless. The
  Command Center, the output area, widgets and plots exist only as what the bridge reports.
- *None*: the call is about Logos's own bookkeeping or is engine-neutral.
- *NetLogo only*: the call is defined by NetLogo and the native bridge does not answer it.

**Native bridge** says whether the native engine's bridge answers the call: *same*, *differs*
(with how), or *no* (it answers `-32601`, method not found, as the Java bridge does for the
native-only methods).

**Family** places the method for the planned split of the protocol into a core every tool
serves and families a bridge declares. Every row has one, and `cargo xtask check-engine-interface`
fails, naming the method, for a row with none or with a name not in this list. A method added
before that split gets its family when it is made.

- *core*: what any tool must serve: the handshake and shutdown, open and dispose, advance and
  run, observe, command, agent state, stop. Today's forms are NetLogo-shaped, and the split
  changes them: `engine.hello` also names the tool and its families; `workspace.open` takes
  parameters and a seed, and describes the model; `workspace.run` gains advance to a time and the
  batched form; `workspace.command` and `workspace.observe` take the tool's own language;
  `workspace.runSettings` (speed, delay, streams) may move to the view family; the agent-state
  frame (6.2) becomes tool-neutral; `workspace.output` and `run.observed` stay as they are.
- *netlogo-language*: NetLogo's compiler and language services: the primitive table, check,
  recompile, references, program, world export, converting legacy files.
- *view*: view frames and snapshots (NetLogo's drawing of the world).
- *plots*: the interface's plots.
- *behaviorspace*: `experiment.*`, and the `Engine` methods that start and follow experiments.
- *hubnet*: HubNet servers and their panel.
- *dialogs*: questions the model's code asks the user.
- *media*: sound and video.
- *native-engine*: options and reports that exist only for the native engine, and
  `workspace.flowPause`, which fits no other family.
- *test-only*: methods only tests call (`hubnet.*` clients, `workspace.openString`).

Workspace ids from the native bridge start at 1048576 (2^20), so a client that talks to both
bridges can tell them apart.

## 1. Which host uses which bridge

| Host | Where | Engine it reaches |
| :--- | :--- | :--- |
| The app | `crates/logos-app/src/session.rs` | One native bridge in the process, always; the Java bridge when NetLogo is installed and the model needs it. Each model's workspace belongs to one of them (`Sessions::bridge_of`). |
| `logos serve` and `logos mcp` | `crates/logos-cli/src/serve.rs` | One bridge, chosen when it starts: the project's `[engine] kind` native gives the native bridge; otherwise the Java bridge. |
| `logos run`, `logos compare-engines` | `crates/logos-cli/src/run.rs`, `compare.rs` | The Java bridge for NetLogo runs; the native runner (`logos-experiment/src/native.rs`) for native runs. |
| `logos check`, `logos convert` | `crates/logos-cli/src/check.rs`, `lsp.rs` | The Java bridge, started for the call. |
| The language server | `crates/logos-lsp/src/server.rs` | The Java bridge (the primitive table and compile checks). |
| Developer tools | `crates/xtask/src/conformance.rs`, `crates/logos-native-bridge/src/coverage.rs` | The Java bridge to record, the native bridge to compare and to sweep the Models Library. |

## 2. Bridge protocol: engine (PROTOCOL.md 5.1)

| Method | Family | What it does | Callers | NetLogo needed | Native bridge |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `engine.hello` | core | The handshake, first request on every bridge. Carries the protocol version and returns the bridge's version, the NetLogo and Java versions, the extension folders and the Models Library folder. | Every client: `logos-bridge-client/src/client.rs` (when it spawns or starts a bridge). | Model: the version fields describe NetLogo and its Java runtime. | Differs: `netlogoVersion` is null, `javaVersion` and `javaVendor` are empty, `extensionsDirs` is empty, and `modelsDir` is the Models Library of an installed NetLogo 7.0.4 if there is one, else empty. |
| `engine.primitives` | netlogo-language | The primitive table: the syntax of every core primitive and of the primitives of the extensions asked for, the built-in agent variables, constants, keywords, breed patterns and type masks. | `logos-app/src/main.rs` and `language.rs` (the editor's language); `logos-cli/src/serve.rs` (language for checks); `logos-lsp/src/server.rs`; `xtask/src/conformance.rs` (records it); `logos-native-bridge/examples/coverage.rs`. | Model: NetLogo reads it from its own tokenizer and extensions. | Differs: Logos's own table plus the tables of the extensions NetLogo 7.0.4 bundles (written from their documentation, `logos-syntax/src/extensions.txt`); an extension NetLogo does not bundle is refused with `-32602`. Each primitive has an extra `native` flag that says whether the native engine runs it. |
| `engine.shutdown` | core | Disposes every workspace and ends the bridge. | Every client (`Bridge::shutdown`): app, `logos-cli`, `logos-lsp`, `xtask`. | None. | Same. |

## 3. Bridge protocol: workspaces (PROTOCOL.md 5.2)

A workspace is one opened model with its world and its own thread in the bridge.

| Method | Family | What it does | Callers | NetLogo needed | Native bridge |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `workspace.open` | core | Creates a workspace from a model file and compiles it. A model that does not compile still gets a workspace, with the errors listed. | `logos-app/src/session.rs` (opening a model); `logos-cli/src/serve.rs` (a workspace per model); `logos-cli/src/check.rs`; `logos-lsp/src/server.rs`; `logos-experiment/src/runner.rs` (loading an experiment); `xtask/src/conformance.rs`. | Model: NetLogo's reader and compiler. | Differs: the result also has `unsupported`, the primitives the model uses that the native engine lacks (the model opens; they fail when they run). |
| `workspace.startup` | core | Runs the `startup` of a model that `workspace.open` opened without running it. The app opens a model on the native engine to see whether it can run it, and runs `startup` only once the engine is settled. | `logos-app/src/session.rs` (opening a model on the native engine). | None. | Native bridge only: the Java bridge answers `-32601`. |
| `workspace.openString` | test-only | The same, from the text of a model. | Tests only (`logos-bridge-client/tests`, `logos-lsp/tests/s4.rs`, `logos-native-bridge/tests`). | Model. | Same. |
| `workspace.command` | core | Runs commands as the observer on the workspace's main random number generator. Optionally sends a view and agent snapshot afterwards. | `logos-app/src/session.rs` (the Command Center, buttons, setup); `logos-app/src/api.rs` and `logos-cli/src/serve.rs` (`Engine::command`, and `Engine::snapshot` through `export-view`). | Model. Window: none; the Command Center is the app's own line. | Same. |
| `workspace.check` | netlogo-language | Compiles a version of the model's code in the workspace's context without installing it, and returns the first compile error. Editors call it as the user types. | `logos-lsp/src/server.rs`; `logos-cli/src/serve.rs` (`check`, `Engine::apply`). | Model: NetLogo's compiler. | Same. |
| `workspace.recompile` | netlogo-language | Installs new code in the running workspace the way NetLogo's Check button does, keeping the world, and reports what the world loses; a dry run only reports. | `logos-app/src/session.rs` (apply and its dry run); `logos-cli/src/serve.rs` (`Engine::apply`). | Model: NetLogo's rules for what survives a recompile. | Differs: when the new code declares other globals, variables or breeds, the world is built again from the new code and `worldCleared` is true. |
| `workspace.references` | netlogo-language | What NetLogo's front end resolves each procedure call and variable in the code to; used to check Logos's own parser. | Tests only (`logos-syntax/tests/full.rs`). | NetLogo only: it asks NetLogo's front end. | No (`-32601`). |
| `workspace.observe` | core | Evaluates reporters without affecting the run (on a clone of the random number generator); one failing reporter does not fail the others. | `logos-app/src/session.rs` (monitors, the tick counter and the reporters the app evaluates for the user); `logos-app/src/api.rs` and `logos-cli/src/serve.rs` (`Engine::observe`); `xtask/src/conformance.rs`. | Model. | Same. |
| `workspace.program` | netlogo-language | The compiled model's declarations and procedures. | `xtask/src/conformance.rs` and `logos-syntax/tests` (checking Logos's parser against NetLogo). | Model. | Same. |
| `workspace.run` | core | Starts a forever-button-style run in the background, with optional view, agent and observe streams, a speed, a delay and a stop condition. Returns at once; the run ends with `run.finished`. | `logos-app/src/session.rs` (go buttons, running to a condition); `logos-cli/src/serve.rs` (`Engine::run`). | Model. View: only when the view stream is on. | Same, with every option (`speed`, `delayMillis`, `stopWhen`, `update`). |
| `workspace.snapshot` | view | Sends the current view and agent state as binary frames, with run number 0. | `logos-app/src/session.rs`. | View. | Same call; the picture is Logos's own rendering (Section 8). |
| `workspace.plots` | plots | Returns every plot with all its points, and starts `run.plots` notifications for changes. | `logos-app/src/session.rs` (the plots panel). | Plots: NetLogo's plot objects. | Same call; plots are the native engine's own. |
| `workspace.runSettings` | core | Changes a run in progress between two iterations: speed, delay, stop condition, streams. | `logos-app/src/session.rs` (the speed slider, the stream switches). | Model. | Same; `applied` is false when no run is active. |
| `workspace.stop` | core | Asks the run to stop after its current iteration; during an experiment run it ends the run after its current step. | `logos-app/src/session.rs`; `logos-experiment/src/runner.rs`. | Model. | Same for interactive runs; there are no experiment runs on the native bridge. |
| `workspace.exportWorld` | netlogo-language | Writes the world as NetLogo's `export-world` does. | Tests only (`logos-native-bridge/tests/world_files.rs`). | Model. | Differs: the file matches NetLogo 7.0.4's except the date and the drawing, which is the native engine's own PNG. |
| `workspace.engineOptions` | native-engine | Sets parallel mode (`off`, `exact`, `fast`), GPU diffusion and machine code (`jit`: true or false; left out, the model keeps the engine's default, which is on under x86-64 Windows and Linux) for the workspace's runs, and the Pythons the `py` extension uses (the project's, a held one, Settings'). | `logos-app/src/session.rs` (when a model opens on the native engine with a setting that differs from what a model gets unasked, or a Python named). | NetLogo only: native-only feature. | Answers; the Java bridge does not (`-32601`). |
| `workspace.engineReport` | native-engine | What parallel mode has done in the workspace's runs, by reason, and what machine code was made for its model. | Tests only (`logos-native-bridge/tests/protocol.rs`). | NetLogo only: native-only feature. | Answers; the Java bridge does not. |
| `workspace.userDialogs` | dialogs | Says whether the client answers the questions the model's code asks (`user-message`, `user-input`, `user-one-of` and the others). On, the code sends `workspace.userRequest` and waits; off, `user-message` prints and the others fail with a runtime error. | `logos-app/src/session.rs` (on, for models opened in the app). | NetLogo only: native-only call; NetLogo shows its own dialogs in its window, which the Java bridge does not have. | Answers; the Java bridge does not. |
| `workspace.userReply` | dialogs | The user's answer to a `workspace.userRequest`, answered at once even while the workspace is busy. | `logos-app/src/session.rs`. | NetLogo only: native-only call. | Answers; the Java bridge does not. |
| `workspace.sound` | media | Says whether the `sound` extension plays through the system's audio output with Logos's own General MIDI synthesizer. | `logos-app/src/session.rs`. | NetLogo only: native-only call; NetLogo plays sound through its own Java runtime. | Answers; the Java bridge does not. |
| `workspace.video` | media | Says whether the `vid` extension opens movies and cameras through the system's media framework. | `logos-app/src/session.rs`. | NetLogo only: native-only call. | Answers; the Java bridge does not. |
| `workspace.hubnet` | hubnet | The port the model's HubNet server listens on, the server's name and the names of the clients logged in. | `logos-bridge-client` (`Bridge::hubnet`, which reads the Java bridge's `-32601` as no server), `logos-app/src/session.rs` (the HubNet panel). | NetLogo only: native-only call; NetLogo shows these in its HubNet Control Center window. | Answers; the Java bridge does not. |
| `workspace.hubnetKick` | hubnet | Kicks a client off the model's HubNet server: the client is told "Kicked from Control Center." and the model gets its exit message. Answered at once, even during a run. | `logos-bridge-client` (`Bridge::hubnet_kick`), `logos-app/src/session.rs` (the HubNet panel's Kick). | NetLogo only: native-only call; NetLogo kicks from its HubNet Control Center window. | Answers; the Java bridge does not. |
| `workspace.flowPause` | native-engine | Makes the workspace's thread wait a given number of seconds after the model prints a line that starts with a marker, once that line has been sent as `workspace.output`, so a client can follow the model's steps one at a time. Zero turns it off. Answered at once, even during a run; a new setting, `workspace.stop` or `workspace.dispose` ends a pause in progress. | `logos-app/src/session.rs` (the flowchart's Watch the flow, with the marker from `logos-project/src/flow/watch.rs`). | Model: it pauses the model's own output thread; the model's code has no pause of its own. | Same (`logos-native-bridge/src/flow_pause.rs`). |
| `workspace.recordStart` | native-engine | Records the workspace's view into a GIF or MP4 file as the view is drawn, at every `display`, optionally every given number of ticks, and at the end of a run; ends a recording already under way and returns its summary. | `logos-app/src/session.rs` (recording a run); `logos-cli/src/record.rs` (`logos record`). | NetLogo only: native-only call; it draws the world with the native engine's own rendering. | Answers; the Java bridge does not. |
| `workspace.recordStop` | native-engine | Ends the workspace's recording and returns its summary (path, frames, bytes, whether it was cut short, any error). A recording is also ended, and its file completed, when the workspace is disposed. | `logos-app/src/session.rs`; `logos-cli/src/record.rs`. | NetLogo only: native-only call. | Answers; the Java bridge does not. |
| `workspace.recordFramesStart` | view | Java bridge only: takes NetLogo's own view (`export-view`'s picture) at every `display`, optionally every given number of ticks, and at the end of a run, and writes each frame as a PNG to a spool file the client names; ends a recording already under way and returns what its spool holds. The client encodes the spool with the native recorder's encoder (`recorder::encode_spool`), so both engines make the same files. | `logos-app/src/session.rs` (recording a run on NetLogo); `logos-cli/src/record.rs` (`logos record --engine netlogo`). | View: the frames are NetLogo's drawing of the world. | No (`-32601`); the native bridge records with `workspace.recordStart`. |
| `workspace.recordFramesStop` | view | Java bridge only: ends the workspace's recording, closes its spool and says what it holds (frames, frames left out at a limit, any error). A recording's spool is also closed when the workspace is disposed. | `logos-app/src/session.rs`; `logos-cli/src/record.rs` (`logos record --engine netlogo`). | View. | No (`-32601`). |
| `workspace.mouse` | native-engine | The pointer over the client's 2D view, for the model's `mouse-down?`, `mouse-inside?`, `mouse-xcor` and `mouse-ycor`: whether it is inside the world's picture, whether the primary button is down, and where it is in world coordinates. It is answered at once, even during a run, so code waiting on `mouse-down?` sees the button come up. | `logos-app/src/session/mouse.rs` (the view's pointer). | Model: the model's mouse reporters read it. Native-only call. | Answers; the Java bridge does not. |
| `workspace.journal` | native-engine | A run's journal, for making the run again exactly: the interface's globals at the start, each command and run of commands, and the mouse reads. `action` is `start`, `take`, `replay`, `endReplay` or `stop`. | `logos-app/src/session/mouse.rs` (recording and replaying a run with its clicks). | Model: it replays the model's mouse reads. Native-only call. | Answers; the Java bridge does not. |
| `workspace.dispose` | core | Stops any run, disposes the workspace and frees its memory. | Every host that opens a workspace: app, `logos-cli`, `logos-lsp`, `logos-experiment`, `xtask`. | None. | Same. |

## 4. Bridge protocol: models (PROTOCOL.md 5.3)

| Method | Family | What it does | Callers | NetLogo needed | Native bridge |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model.convertLegacy` | netlogo-language | Converts an older `.nlogo` file to `.nlogox` as NetLogo's GUI does when it opens and saves one, including its automatic rewriting of old code. | `logos-app/src/main.rs` (the `model_convert` command); `logos-cli/src/lsp.rs` (`logos convert`). | NetLogo only: NetLogo's reader and converter. | No (`-32601`); the app asks the NetLogo bridge when it can. |

## 5. Bridge protocol: experiments (PROTOCOL.md 5.4)

BehaviorSpace experiments run on NetLogo's own run code through these four methods. The native
bridge does not answer them: native experiments run in the client's own process on
`logos-experiment/src/native.rs`, which reads the same experiment definitions and writes the
same results folders, without the protocol.

| Method | Family | What it does | Callers | NetLogo needed | Native bridge |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `experiment.load` | behaviorspace | Reads an experiment from the model or from a separate BehaviorSpace XML file, compiles its commands and reporters in the workspace, and keeps it under an id. | `logos-experiment/src/runner.rs`, used by `logos-app/src/experiments.rs` and `compare.rs`, and by `logos-cli/src/run.rs` and `compare.rs`. | NetLogo only: BehaviorSpace's loader. | No (`-32601`). |
| `experiment.run` | behaviorspace | Runs one run of a loaded experiment and answers when it ends, with its settings, measurements, reason and errors. | `logos-experiment/src/runner.rs`. | NetLogo only: BehaviorSpace's `Worker`. | No (`-32601`). |
| `experiment.command` | behaviorspace | Runs the experiment's pre-experiment or post-experiment commands. | `logos-experiment/src/runner.rs`. | NetLogo only. | No (`-32601`). |
| `experiment.close` | behaviorspace | Unloads an experiment. | `logos-experiment/src/runner.rs`. | NetLogo only. | No (`-32601`). |

## 6. Bridge protocol: notifications from the bridge (PROTOCOL.md 5.5)

| Method | Family | What it does | Callers | NetLogo needed | Native bridge |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `workspace.output` | core | Text the model printed. `outputArea` is true for the Output widget's primitives and false for `print`, `show`, `type` and `write`. | `logos-app/src/session.rs` (the Command Center and the output area); `logos-cli/src/serve.rs` (collected into `Engine::command`'s and `Engine::run`'s output). | Model. Window: none; the split between the two outputs is a flag. | Same. |
| `run.observed` | core | Values of the reporters a run's observe stream asked for, every given number of ticks. | `logos-app/src/session.rs`. | Model. | Same. |
| `workspace.mouseReplayed` | native-engine | During a mouse replay, the journal's entries the reads just reached, so a client can show where the replayed clicks were. Drawing them changes nothing in the model. | `logos-app/src/session.rs` (shows the replayed clicks). | None: native-only notification. | Sends it; the Java bridge does not. |
| `run.plots` | plots | Plot changes since the last `workspace.plots` result or `run.plots`. | `logos-app/src/session.rs`. | Plots. | Same. |
| `run.finished` | core | A run has ended, with the reason (`stopped`, `completed`, `halted`, `error`, `condition`), the iteration count, the ticks and any error. | `logos-app/src/session.rs`; `Bridge::wait_run_finished` in `logos-bridge-client/src/client.rs` for `logos-cli/src/serve.rs`. | Model. | Same. |
| `experiment.progress` | behaviorspace | During an `experiment.run`, the run's steps and ticks, at most every 250 ms. | `logos-app/src/experiments.rs` (the progress bars). | NetLogo only: part of the experiment methods. | Never sent. |
| `workspace.hubnetChanged` | hubnet | The model's HubNet server started or stopped, or a client logged in or left: the port, the server's name and the clients, as `workspace.hubnet` reports them. | `logos-app/src/session.rs` (keeps the HubNet panel current). | NetLogo only: native-only notification. | Sent; the Java bridge never sends it. |
| `workspace.userRequest` | dialogs | A question the model's code asks, after `workspace.userDialogs` is on; the code waits for `workspace.userReply`. | `logos-app/src/session.rs` (opens the dialog). | NetLogo only: native-only notification. | Sent; the Java bridge never sends it. |

## 7. Bridge protocol: HubNet test clients (PROTOCOL.md 5.6)

NetLogo's own HubNet client, logged in to a HubNet server at a port, so tests can play a client
against NetLogo's server and the native engine's and compare what each sends. The methods are
only in the Java bridge and are used only by tests.

| Method | Family | What it does | Callers | NetLogo needed | Native bridge |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `hubnet.connect` | test-only | Logs a NetLogo HubNet client in at a host and port; returns its id and the interface the server sent. | `logos-native-bridge/tests/hubnet.rs`. | NetLogo only: NetLogo's HubNet client classes. | No (`-32601`). |
| `hubnet.send` | test-only | Sends a widget's value as the client's widgets do. | `logos-native-bridge/tests/hubnet.rs`. | NetLogo only. | No (`-32601`). |
| `hubnet.receive` | test-only | Waits for messages from the server and returns them. | `logos-native-bridge/tests/hubnet.rs`. | NetLogo only. | No (`-32601`). |
| `hubnet.close` | test-only | Closes a client. | `logos-native-bridge/tests/hubnet.rs`. | NetLogo only. | No (`-32601`). |

## 8. Bridge protocol: binary frames (PROTOCOL.md Section 6)

Binary frames travel beside the JSON messages (frame kind `0x02`; JSON messages are kind
`0x01`). Both carry a header with the workspace, the run (0 for a snapshot), a sequence number
and the ticks.

| Frame | Family | What it carries | Callers | NetLogo needed | Native bridge |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `6.1` View frame | view | The view as RGBA pixels at the view's size, sent by a run's view stream and by `workspace.snapshot`. | `logos-app/src/session.rs` (`DataFrame::View`, sent on to the web view); `Bridge::next_data_frame` in `logos-bridge-client`. | View: NetLogo's own rendering (`HeadlessWorkspace.exportView`). | Differs: the pixels are Logos's own rendering (`logos-native-bridge/src/render.rs`), compared against NetLogo's pictures in `tests/view.rs`; link arrowheads, some shapes and labels can differ. |
| `6.2` Agent state | core | Patch colors, and the turtle and link columns (position, heading, color, size, shape, breed, hidden), read without drawing a random number. The app draws the world from it. | `logos-app/src/session.rs` (`DataFrame::Agents`). | Model: NetLogo's shape list order and breed order index the columns. | Same layout (`logos-native-bridge/src/frames.rs`). |

## 9. The `Engine` trait

The capability layer calls these. The three implementations are:

- **The app** (`AppHost` in `crates/logos-app/src/api.rs`): goes through the app's sessions, so
  a model that is open in the editor is the model the call works on. Each model's engine is the
  bridge its workspace is on.
- **`logos serve`** (`BridgeEngine` in `crates/logos-cli/src/serve.rs`): one workspace per
  model on the one bridge it started (Java or native), and experiments as `logos run` child
  processes.
- **`NativeEngine`** (`crates/logos-capabilities/src/native_engine.rs`): the native engine used
  directly in the process with no bridge. Only tests construct it; no host in the product does.

Capability names are in the Capability column; the same name also exists as a protocol method
(`workspace.command`, `workspace.run`, `workspace.observe`, `workspace.snapshot`), but they are
different layers: the capability takes a model path, the protocol method takes a workspace id.
Callers of every capability: the app's assistant (`logos-app/src/assistant.rs`), `logos mcp`
(`logos-cli/src/mcp.rs`), the Python client (`python/src/logos_client/_capabilities.py`) and the
local API (`logos-api`).

| Method | Family | Capability | What it does | NetLogo needed | How each host does it |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `Engine::command` | core | `workspace.command` | Runs commands in the model's interactive workspace and returns what they printed and the tick count. | Model. | App: `workspace.command` on the model's bridge. `logos serve`: `workspace.command`, then `workspace.observe` for ticks. `NativeEngine`: runs in process. Same on either engine. |
| `Engine::run` | core | `workspace.run` | Runs a forever button's commands for some iterations or until a reporter is true, and waits for the end; returns the iterations, the reason, the ticks, any error and the output. | Model. | App: runs through the session (`workspace.run` with a stop condition). `logos serve`: `workspace.run` and `Bridge::wait_run_finished`. `NativeEngine`: in process. The reason is `ticks`, `condition`, `stopped`, `halted` or `error` in all. |
| `Engine::observe` | core | `workspace.observe` | Evaluates reporters without changing the run; one value or error per reporter. For a session that may not run the model it runs none of the model's code: `startup` doesn't run first, and a reporter that isn't known to only read (`logos-capabilities/src/reading.rs`) gets an error. | Model. | App and `logos serve`: `workspace.observe`, values shown as `print` shows them. `NativeEngine`: in process. |
| `Engine::snapshot` | view | `workspace.snapshot` | The view as a PNG. `startup` doesn't run first for a session that may not run the model. | View. | App and `logos serve`: run `export-view` into a temporary file with `workspace.command` and read it; on the native bridge that is Logos's own rendering. `NativeEngine`: no, it returns an error (it draws no view). |
| `Engine::apply` | netlogo-language | `workspace.apply` | Installs the model's current code in its workspace, as NetLogo's Check button does; a dry run says what the world would lose. | Model: NetLogo's rules for what survives a recompile. | App: the session's check and apply (`workspace.recompile`). `logos serve`: `workspace.check` then `workspace.recompile`. On the native bridge the world is rebuilt when the declarations change (see `workspace.recompile`). `NativeEngine`: always opens the model again, so the world is lost. |
| `Engine::experiment_start` | behaviorspace | `experiment.start` | Starts a BehaviorSpace experiment on worker workspaces, or resumes the newest results folder; returns an id. | NetLogo only when it runs on NetLogo (the `experiment.*` protocol methods); the native runner needs none. | App: its own experiment runner (`logos-app/src/experiments.rs`), on NetLogo through `experiment.load` and `experiment.run` or on the native runner, by the project's engine setting; refuses a model with unsaved changes. `logos serve`: starts `logos run` as a child process (`--engine native` on a native project). `NativeEngine`: asks a host-supplied runner. |
| `Engine::experiment_start_design` | behaviorspace | `experiment.calibrate` | Starts the experiment with a given design table and output folder: one wave of a calibration. Default: refuses. | NetLogo only when it runs on NetLogo; same as above. | App: implemented (the Calibration section of the experiment editor). `logos serve`: refuses, since `logos run` takes no design table. `NativeEngine`: refuses. |
| `Engine::experiment_progress` | behaviorspace | `experiment.progress` | The state of a started experiment and how many runs are done, failed and left. | None; it reads the results folder. | App: its runner's state. `logos serve`: the child process's state and the results folder. |
| `Engine::experiment_stop` | behaviorspace | `experiment.stop` | Stops starting new runs and stops those in progress after their current step. | None for the call. | App: its runner. `logos serve`: kills the child process; runs in progress are not saved and resuming runs them again. |

## 10. What no caller uses

Protocol methods that nothing in the product calls (tests and developer tools aside), kept as
they are:

- `workspace.openString`: used by tests to open a model from text.
- `workspace.references`: used only to check Logos's own parser against NetLogo's front end.
- `workspace.program`: used by the conformance recorder and parser tests.
- `workspace.exportWorld`: used by tests that compare the world file with NetLogo's.
- `workspace.engineReport`: the native bridge's parallel-mode report; no screen shows it.
- `hubnet.connect`, `hubnet.send`, `hubnet.receive`, `hubnet.close`: tests only, by design.

Methods the Java bridge has that the native bridge lacks: `workspace.references`,
`model.convertLegacy`, `experiment.load`, `experiment.run`, `experiment.command`,
`experiment.close`, `hubnet.*`, and the `experiment.progress` notification. Methods the native
bridge has that the Java bridge lacks: `workspace.engineOptions`, `workspace.engineReport`,
`workspace.userDialogs`, `workspace.userReply`, `workspace.sound`, `workspace.video`,
`workspace.hubnet`, `workspace.hubnetKick`, and the `workspace.userRequest` and
`workspace.hubnetChanged` notifications.

## 11. Callers that reach NetLogo outside the protocol

These do not go through a bridge call, so another engine would not satisfy them:

- **Finding and starting NetLogo.** `logos-bridge-client/src/config.rs` looks for an install
  (`LOGOS_NETLOGO_HOME`, the saved folder, the default folders; a folder counts when it has
  `app/netlogo-<version>.jar`), starts the Java runtime in `runtime/bin` with the bridge jar and
  NetLogo's jar on the class path, and passes the extension and models folders as system
  properties. `logos-app/src/engine.rs` reads the same install layout to name its version, and
  `logos-project/src/check.rs` reports whether an install is found.
- **The extensions panel.** `logos-app/src/nlext.rs` reads and writes NetLogo's extension
  folders (the install's `extensions` and `extensions/.bundled`, and the user's NetLogo folder
  under `NetLogo/7.0/extensions` with its `installed-libraries.conf`) and downloads from NetLogo's
  library repository, as NetLogo's Extensions Manager does.
- **The Models Library.** `xtask/src/corpus.rs`, `xtask/src/conformance.rs` and the native
  bridge's sweep (`logos-native-bridge/src/coverage.rs`) read the install's `models` folder; the
  native bridge's `engine.hello` reports it as `modelsDir`.
- **Taking a picture.** `Engine::snapshot` in the app and in `logos serve` sends NetLogo's
  `export-view` primitive through `workspace.command` and reads the file it writes.
- **Primitive tables recorded from NetLogo.** The extension primitive table and the
  conformance recordings were produced by running NetLogo;
  they are private test references, and only tests read them. The native engine's own
  tables (`logos-syntax/src/builtin.txt` and `extensions.txt`) are written from NetLogo's
  documentation.
- **NetLogo's file formats.** Logos reads and writes `.nlogox` models (`logos-nlogox`),
  BehaviorSpace experiment definitions and results (`logos-experiment`), and NetLogo's
  world-file layout, and exports to NetLogo (`logos-capabilities/src/export.rs`), without
  asking an engine. A second engine with other model files needs its own readers, or a common
  model description, behind these.
- **Calls that bypass the protocol for the native engine.** `logos-experiment/src/native.rs`
  and `logos-capabilities/src/trial.rs` use `logos-engine-native` directly in the process for
  native experiments and trials. These are not NetLogo, but they are an engine reached without
  the protocol or the `Engine` trait.
