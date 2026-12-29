# Logos bridge protocol

Version: **1**. Protocol 1 adds snapshots, commands and settings during a run, stop conditions, on-ticks streams and printed output; sections marked "protocol 1" describe them. Any change to this file changes the protocol for both sides. A PR that changes it also updates `crates/logos-protocol` and `bridge/` in the same PR.

This document defines how a Logos process (the **client**, written in Rust) talks to the JVM bridge (the **bridge**, written in Java, running NetLogo's `HeadlessWorkspace`).

## 1. Process model

- The client starts the bridge as a child process using NetLogo's bundled Java runtime:

  ```
  <install>\runtime\bin\java.exe <JVM options> -cp "<bridge.jar>;<install>\app\netlogo-<version>.jar" org.logos.bridge.Main
  ```

  The JVM options are listed in `docs/repo-layout.md` under "Finding NetLogo". The classpath separator is `;` on Windows and `:` elsewhere.
- One bridge process serves one NetLogo version and hosts any number of workspaces.
- **stdin** carries messages from client to bridge. **stdout** carries messages from bridge to client. Both are binary streams of frames (section 2). Nothing else may be written to stdout. NetLogo output that would normally go to stdout (`print`, `show`, `type`, `write`) is captured and sent as `workspace.output` notifications.
- **stderr** carries human-readable log lines only. The client copies them to its log. The client never parses stderr.
- When the bridge reads end-of-file on stdin, it disposes all workspaces and exits within 2 seconds. This is how the bridge exits when the client crashes or is killed.
- **The native engine's bridge** (`crates/logos-native-bridge`) speaks this same protocol over three pipes inside the client's own process (`Bridge::in_process`): requests, then responses, notifications and binary frames, then log lines, in place of stdin, stdout and stderr. It needs neither Java nor NetLogo. Its workspace ids start at 1048576 (2^20), so a client that talks to both bridges at once never sees one id twice. Where it differs from the Java bridge, this document says so with "(native bridge)".

## 2. Framing

Every message is one frame:

| Bytes | Field |
|---|---|
| 4 | `length`: unsigned 32-bit little-endian. Number of bytes after this field. |
| 1 | `kind`: `0x01` = JSON message, `0x02` = binary data |
| `length - 1` | payload |

- Maximum frame size is 256 MiB. A receiver that reads a larger `length` treats the stream as corrupt and closes it.
- `kind = 0x01`: the payload is one UTF-8 JSON object (section 3).
- `kind = 0x02`: the payload is a binary data frame (section 6).

## 3. JSON messages

JSON messages use the JSON-RPC 2.0 shapes: request, response, notification.

- **Requests** go from client to bridge only. `id` is a positive integer chosen by the client, unique among requests in flight.
- **Responses** go from bridge to client and carry the request's `id`. The bridge may answer requests for different workspaces in any order.
- **Notifications** have no `id`. They go from bridge to client only.
- Field names are `camelCase`.

Example:

```json
{"jsonrpc":"2.0","id":7,"method":"workspace.command","params":{"workspace":1,"source":"setup"}}
{"jsonrpc":"2.0","id":7,"result":{}}
```

### 3.1 Handshake

The first request must be `engine.hello`. The bridge rejects every other method with error `1000 NotInitialized` until the handshake succeeds.

## 4. Threading and ordering

- Each workspace has one job thread owned by the bridge. Every request that touches a workspace runs on that thread, in the order the requests arrived.
- While a workspace runs a `workspace.run`, it accepts `workspace.stop`, `workspace.observe`, `workspace.command`, `workspace.snapshot`, `workspace.runSettings`, `workspace.flowPause` (answered at once) and `workspace.dispose` (protocol 1). `workspace.observe`, `workspace.command`, `workspace.snapshot` and `workspace.runSettings` are carried out between two iterations, in arrival order, and answered then. A `workspace.observe` is also answered at a `display` inside an iteration, when no other request waits before it (section 5.2, `workspace.run`, "`display` inside an iteration"). Other requests fail with `1005 Busy`.
- While a workspace runs an `experiment.run`, it accepts only `workspace.stop`, `workspace.observe` (answered when the run ends) and `workspace.dispose`.
- Requests for different workspaces run in parallel.
- `engine.*` and `model.*` requests run on a separate bridge thread and never wait for a workspace.

## 5. Methods

Types used below: `WorkspaceId` is a positive integer. `Value` is defined in section 7. `SourceSpan` is `{ "start": int, "end": int, "file": string | null }`, character offsets into the source that failed. When `file` is null, the offsets refer to the source string sent in the request (for `workspace.command` and `workspace.observe`) or to the model's code section (for `workspace.open`). Otherwise `file` names the `__includes` file. NetLogo compiles typed commands and reporters inside a wrapper, and the bridge removes the wrapper's length from the positions it reports.

### 5.1 Engine

**`engine.hello`**

```
params: { "protocolVersion": 1, "client": string }
result: { "protocolVersion": 1, "bridgeVersion": string, "netlogoVersion": string | null,
          "javaVersion": string, "javaVendor": string,
          "extensionsDirs": [string], "modelsDir": string }
```

If `protocolVersion` differs from the bridge's, the bridge returns error `1006 ProtocolMismatch` and exits.

`netlogoVersion` is read from the NetLogo jar's manifest. It is null only when NetLogo is not on the classpath, which happens in the bridge's own unit tests and never in normal use. `extensionsDirs` and `modelsDir` come from the `netlogo.extensions.dir` and `netlogo.models.dir` system properties; `extensionsDirs` lists the user extensions folder and its `.bundled` subfolder.

**`engine.primitives`**

Returns the primitive table that `logos-semantic` uses: the syntax of every core primitive and of the primitives of the requested extensions, as NetLogo 7.0.4 defines them.

```
params: { "extensions": [string] }          // extensions to load first, e.g. ["nw", "table"]
result: { "netlogoVersion": string,          // "NetLogo 7.0.4"
          "primitives": [ {
              "name": string,                  // lower case: "fd", "nw:generate-random"
              "kind": "command" | "reporter",
              "left": ArgType | null,          // the left argument of an infix reporter
              "args": [ArgType],               // arguments on the right, in order
              "returns": ArgType | null,       // null for commands
              "defaultArgCount": int,          // NetLogo's Syntax.dfault
              "minimumArgCount": int,          // NetLogo's Syntax.minimum
              "variadic": bool,                // takes a variable number of arguments in parentheses
              "precedence": int,
              "isRightAssociative": bool,
              "agentClass": string,            // e.g. "OTPL", "-T--", as NetLogo writes it
              "blockAgentClass": string | null,
              "introducesContext": bool,
              "canBeConcise": bool,            // usable by name alone where an anonymous
                                               // procedure is expected (`foreach xs print`)
              "extension": string | null } ],  // e.g. "nw"; null for core primitives
          "agentVariables": { "observer" | "turtle" | "patch" | "link":
                              [ { "name": string, "type": ArgType } ] },  // built-in, in order
          "constants": [ { "name": string, "value": Value } ],   // true, false, nobody, e, pi,
                                                                 // color names
          "keywords": [string],                // to, to-report, end, globals, ...
          "breedPrimitives": [ {               // a primitive row as above, plus:
              "breedKind": "turtle" | "directed-link" | "undirected-link" } ],
                                               // "name" is a pattern: "create-<breeds>"
          "typeMasks": { string: int } }       // number, list, command, reporter, reference,
                                               // commandBlock, reporterBlock, repeatable,
                                               // optional, codeBlock, symbol, wildcard, and
                                               // commandPrecedence, normalPrecedence

ArgType: { "name": string, "mask": int }
```

`mask` is NetLogo's type bit mask (`org.nlogo.core.Syntax`), which includes the repeatable and optional flags. `name` is NetLogo's own name for the mask (`org.nlogo.core.TypeNames.name`), as its error messages show it, for example `"agent or agentset"` or `"command block (optional)"`. The bridge passes both through without translating.

Core primitives are the names `org.nlogo.parse.TokenMapper` knows, including the internal `__` primitives: 459 in NetLogo 7.0.4. Breed primitives such as `create-<breeds>` are templates in NetLogo. They are listed under `breedPrimitives`, one row per pattern and kind of breed, with `<breeds>` standing for the plural name and `<breed>` for the singular. The bridge finds them by declaring one breed of each kind and asking NetLogo's breed handling (`BreedIdentifierHandler`, `TokenMapper.breedInstruction`) which names it derives and what each one is. Keywords other than `to`, `to-report` and `end` include any name ending in `-own`. Extension primitives are read after a temporary workspace with `extensions [ ... ]` has compiled. An extension NetLogo can't find fails with `-32602` and NetLogo's message. The rows are sorted by name.

**`engine.shutdown`**

```
params: {}
result: {}
```

The bridge disposes every workspace, sends the response, and exits with code 0.

### 5.2 Workspaces

**`workspace.open`**

Creates a workspace and opens a model file in it. Use a file path, not a string, for any model that reads files relative to its own folder (`file-open`, `import-*`, `__includes`); NetLogo sets the current directory from the path.

```
params: { "path": string, "startup"?: bool }
result: { "workspace": WorkspaceId,
          "modelVersion": string,               // the model file's version attribute
          "compiled": bool,
          "errors": [ { "message": string, "span": SourceSpan } ] }
```

A model that fails to compile still produces a workspace (so the editor can show the errors). `compiled` is false and `errors` lists the problems. `modelVersion` is the `version` attribute of the file's `<model>` element.

(native bridge) The result also has `"unsupported": [string]`: the primitives the model's code uses that the native engine lacks, lower case. The model opens and runs; those primitives fail when they run. The Java bridge doesn't send the field, and clients read its absence as an empty list.

With `startup` true, the bridge runs the model's `startup` procedure, if it has one and the model compiled, right after it answers, as NetLogo's window does when it opens a model. An error in it is sent as `workspace.output` text, and the model stays open. Without it, `startup` doesn't run, as when headless NetLogo opens a model for an experiment or a client opens one only to check its code.

A file NetLogo can't read (missing, unreadable, or written by a newer NetLogo version) fails with `1004 ModelOpenFailed` and creates no workspace.

**`workspace.startup`** (native bridge)

Runs the `startup` of a model opened without it, as `startup` true would have, for a client that first looks at `unsupported` to choose the engine. The answer comes before `startup` runs. The Java bridge doesn't answer it (`-32601`).

```
params: { "workspace": WorkspaceId }
result: {}
```

**`workspace.openString`**

Same result as `workspace.open`, for tests and for models with no file dependencies.

```
params: { "contents": string, "format": "nlogox", "startup"?: bool }
```

**`workspace.command`**

Runs NetLogo commands as the observer. This and the run commands are the only things that may advance the model's main random number generator (`world.mainRNG`).

```
params: { "workspace": WorkspaceId, "source": string,
          "snapshot"?: { "view": bool, "agents": bool },       // protocol 1
          "continuousFps"?: number }                           // native bridge
result: {}
```

During a `workspace.run`, the commands run between two iterations, on the main random number generator, in arrival order, and the response is sent when they have run (G1). Each of them is a job of its own, as a command typed in NetLogo's Command Center during a forever button is, so an `every` in them keeps its own times. A run with queued commands gives the same results as the same commands sent between `repeat 1` runs, for models without `every` (each `repeat 1` run is a job of its own).

`snapshot` (protocol 1): when no run is active, the bridge sends a snapshot (see `workspace.snapshot`) after the commands, also when they failed with a runtime error. During a run it is ignored; the run's own frames show the result.

`continuousFps` (native bridge): the commands also send frames while they run, at most this many a second, as a `"continuous"` stream of `workspace.run` does part way through an iteration, so a long command (a once button) shows its world as NetLogo's continuous view updates do. The frames are snapshot frames (run 0, numbered on from the snapshots, the view always, the agents when `snapshot` asks for them), and observations that wait are answered at them. They read the world only, so the commands do the same with them or without. The Java bridge ignores it.

Errors: `1001 CompilerError`, `1002 RuntimeError`.

**`workspace.check`**

Compiles `source`, a version of the model's code section, the way opening the model would (with the workspace's interface globals, extensions, include files and system dynamics code), without installing it: the workspace keeps running the code it has. Returns NetLogo's compile errors; NetLogo stops at the first, so there is at most one. Editors call it as the user types.

`interfaceGlobals`, when given, replaces the workspace's interface globals. A model whose code didn't compile when it was opened has none in its workspace, so editors pass the globals of the model's widgets. Include files are read from disk.

```
params: { "workspace": WorkspaceId, "source": string,
          "interfaceGlobals"?: [string] }
result: { "errors": [ { "message": string, "span": SourceSpan } ] }
```

Offsets in the span are UTF-16 code units into `source`, or into the include file named by `file`.

**`workspace.recompile`** (protocol 1)

Installs `source` as the model's code section in the workspace, the way NetLogo's Check button does (netlogo-gui `CompilerManager` at v7.0.4), without reopening the model. The world is kept: variables keep their values by name, variables the new code no longer declares lose theirs, variables it adds start at 0, and turtles and links of a breed it no longer declares die. Plot code is compiled again. `losses` lists what the world loses, so the app can warn first.

With `"dryRun": true` the source is compiled and `losses` is computed, but nothing in the workspace changes. `interfaceGlobals` works as in `workspace.check`.

```
params: { "workspace": WorkspaceId, "source": string, "dryRun"?: bool,
          "interfaceGlobals"?: [string] }
result: { "applied": bool, "worldCleared": false,
          "losses": [ { "kind": "breed" | "linkBreed", "name": string, "agents": int }
                    | { "kind": "global" | "turtleVariable" | "patchVariable" | "linkVariable", "name": string }
                    | { "kind": "breedVariable", "breed": string, "name": string } ] }
```

- Names are as NetLogo stores them (upper case).
- `worldCleared` is always false; NetLogo's Check never clears the world. It is in the result so a later engine that does can say so. (native bridge) When the new code declares the same globals, variables and breeds, the world is kept; when it declares others, the native engine can't keep the world yet: it builds the model again from the new code and `worldCleared` is true.
- A compile error: `1001` with the span, and the workspace keeps its code. During a run: `1005` (Busy); the client stops the run first, as NetLogo's Check stops forever buttons.

**`workspace.references`**

What NetLogo's compiler front end resolves each procedure call and variable reference in `source` to. The bridge parses `source` again with NetLogo's front end (`org.nlogo.parse.FrontEnd`) in the workspace's dialect, with its interface globals, extensions and include files, and walks the syntax trees. The trees from the front end are used because the optimizer and bytecode generator rewrite compiled procedures. Used to check Logos's own parser (S1). Code generated from a system dynamics diagram is not included.

```
params: { "workspace": WorkspaceId, "source": string }   // the model's code section
result: { "references": [ { "start": int, "end": int,   // UTF-16 offsets
                            "file": string | null,      // include file, null for source
                            "kind": "procedure" | "global" | "turtle" | "patch" | "link"
                                    | "turtle-or-link" | "breed" | "local",
                            "name": string } ] }        // lower case, as written
```

Arguments of concise anonymous procedures (`foreach xs print`) are made up by NetLogo and not reported. A compile error is returned as `1001`.

**`workspace.observe`**

Evaluates reporters without affecting the run. Each reporter runs with a job owner holding a clone of `world.mainRNG`, the same way BehaviorSpace evaluates metrics. Reporters that change model state (`[set x 0] of turtles` and similar) are not prevented by the bridge; avoiding them is the caller's responsibility.

```
params: { "workspace": WorkspaceId, "reporters": [string] }
result: { "ticks": number | null,              // null before reset-ticks
          "values": [ { "ok": Value } | { "error": ErrorData } ] }
```

The reporters are compiled once per distinct string and the compiled form is cached per workspace. The result has one entry per reporter, in order. One failing reporter does not fail the others.

There is deliberately no `workspace.report` method. Reading a value through `HeadlessWorkspace.report` uses the main random number generator and can change the run.

**`workspace.program`**

The compiled model's declarations and procedures as NetLogo holds them (`org.nlogo.core.Program` and the workspace's procedure table). Used to check `logos-syntax` against NetLogo. Fails with `1005 Busy` during a run.

```
params: { "workspace": WorkspaceId }
result: { "globals": [string],              // declared in the code
          "interfaceGlobals": [string],     // defined by widgets
          "turtlesOwn": [string], "patchesOwn": [string], "linksOwn": [string],
          "breeds": [ { "name": string, "singular": string, "isLinkBreed": bool,
                        "isDirected": bool, "owns": [string] } ],
          "procedures": [ { "name": string, "isReporter": bool,
                            "args": [string],   // declared parameters only
                            "file": string | null } ] }
```

Names are upper case, as NetLogo stores them. The variable lists leave out NetLogo's built-in variables (`who`, `pcolor`, ...). Breeds list turtle breeds, then link breeds, each in declaration order. For a model with a system dynamics diagram, the globals and procedures NetLogo generates from the diagram are included.

**`workspace.run`**

Runs a command repeatedly, the way a forever button does, and returns immediately. The run continues in the background until one of: the command executes `stop` at the top level of the procedure (NetLogo's forever-button rule, detected the same way BehaviorSpace detects it), `repeat` iterations have completed, `workspace.stop` is called, or a runtime error occurs.

The whole run is one NetLogo job, as a forever button of NetLogo's GUI is: `every` keeps its times across the run's iterations (NetLogo keys them to the job), so `every 2 [ ... ]` runs its commands once every two seconds of the run, not at every iteration. The bridge's work between two iterations (frames, observations, the stop condition, the pause, and the requests that wait) is done inside that job, on NetLogo's job thread. Each `workspace.run` is a new job, so a run of `repeat 1` (Step) is like pressing a once button: an `every` runs its commands at each of them.

```
params: { "workspace": WorkspaceId,
          "source": string,                    // usually "go"
          "repeat": int | null,                // null = until stopped
          "stream": {
             "view": Stream | null,
             "agents": Stream | null,
             "observe": { "reporters": [string], "everyTicks": int } | null },
          "speed"?: number,                    // protocol 1: NetLogo's speed slider, -50 to 50
          "delayMillis"?: number,              // protocol 1: pause after each iteration
          "stopWhen"?: string,                 // protocol 1: a reporter, see below
          "agents"?: { "kind": "observer" } }  // protocol 1
result: { "run": int }

Stream: { "everyTicks": int, "maxFps": number, "update"?: "iteration" | "ticks" | "continuous" }
```

- `view`: send a view frame (section 6.1) after an iteration when at least `everyTicks` ticks have passed since the last frame and at least `1/maxFps` seconds have passed. Frames are rendered on the job thread between iterations. The first frame (sequence 0) shows the state before the first iteration, and a final frame is always sent when the run ends, so the client sees the end state. `everyTicks` defaults to 1 and `maxFps` to 30.
- `agents`: send an agent-state frame (section 6.2) under the same rule, with the same first and final frames.
- `observe`: send a `run.observed` notification every `everyTicks` ticks, with values computed as in `workspace.observe`. On the native bridge, a run whose tick counter (its iteration count before `reset-ticks`) hasn't moved since the last notification also gets one after an iteration that ran `display`, at most every 50 ms, and otherwise every 200 ms. A forever button that never ticks, such as one waiting for clicks, keeps its monitors current that way, as NetLogo's monitors are. The values are read without changing the run (the random numbers are put back), so the run is the same whatever is observed.
- `update` (protocol 1): `"iteration"` (the default) sends frames under the rule above; `"ticks"` also requires the tick counter to have changed since the last frame, as NetLogo's "on ticks" view updates. `"continuous"` (native bridge) sends frames as `"iteration"` does between iterations, and also part way through one, at most `maxFps` a second, as NetLogo's "continuous" updates redraw the view while a procedure runs: the engine stops for a frame at the turns of `repeat`, `while`, `loop`, `foreach` and `ask` when one is due, sends the continuous streams' frames that are due and answers the observations that wait, then goes on. Such a frame is not a `display`: it makes no recorded frame and waits out no pace. It reads the world only, so the run is the same in any mode. Code in parallel mode's worker threads, and loops compiled to machine code, don't stop for frames; an `ask` compiled to machine code stops between its agents. The Java bridge accepts only `"iteration"` and `"ticks"`.
- `speed` (protocol 1): paces the run as NetLogo's GUI does at that position of its speed slider (`window/UpdateManager.scala` at `v7.0.4`, tick-based policy): around the middle (0), at most about the model's frame rate in ticks per second; below the middle, a pause after each tick, from 1 ms just below 0 to 9 s at -50; toward 50, unpaced. Absent: unpaced.
- `delayMillis` (protocol 1): a further pause after each iteration.
- `stopWhen` (protocol 1): a reporter evaluated after each iteration through the observation path. When it reports true, the run ends with reason `"condition"`. When it reports anything else than true or false, or fails, the run ends with reason `"error"`. A reporter that doesn't compile is returned as the response's `1001 CompilerError`, and no run starts.
- `agents` (protocol 1): who runs the command. Only `{ "kind": "observer" }` is accepted; `"turtles"`, `"patches"`, `"links"` and a breed are reserved for agent forever buttons and fail with `-32602`. A second `workspace.run` while one is active fails with `1005 Busy`; that rule is where several runs per workspace would be allowed later.

For models that don't use ticks, "ticks passed" counts iterations instead. View frames and agent frames of one run each have their own sequence numbers, starting at 0.

**`display` inside an iteration.** NetLogo's window redraws its view when the code runs `display`, part way through a procedure: a model draws a storm's dust clouds moving within one month's `go` that way. A run with a `view` or `agents` stream does the same. At each `display` in an iteration it:
- sends a frame of each stream whose `1/maxFps` seconds have passed since its last frame. `everyTicks` and `update` don't hold these frames back: they show the world part way through a tick. They take the streams' next sequence numbers, and carry the tick counter as it is then;
- answers the `workspace.observe` requests that wait, in arrival order, up to the first request of another kind, which waits with everything after it for the iteration to end as before. The reporters see the world as it is at the `display` (a reporter that is true only while the storm is drawn reports true), and are evaluated on a copy of the random number generator like any observation, so a run gives the same results with or without them. A compile error in a reporter asked there comes back as a `1002 RuntimeError` with the compiler's message on the native engine;
- waits out the run's pace before the code goes on, when the run has a `speed`: as long as an iteration may take at that speed plus the pause below the middle of the slider, so the picture stays as long as NetLogo's window holds a redraw (its GUI paces a `display` as it paces a tick). Observations that come during the wait are answered then, and a `workspace.stop` ends it.

The pace after the iteration counts from the end of its last `display`. The iteration's own frames follow under the usual rule, so the frame after an iteration may be left out when a `display` frame was sent less than `1/maxFps` before; the run's final frame is always sent. A run without streams, a `workspace.command` and an `experiment.run` do nothing at `display` (HubNet's clients are updated there as before).

The command is compiled as `source` followed by NetLogo's `__experimentstepend`, the same way BehaviorSpace compiles its go commands (`lab/Worker.scala` at `v7.0.4`). That is how a `stop` at the top level of the procedure is detected. Each iteration runs on the model's main random number generator, so a run gives the same results as the same commands sent through `workspace.command`. A compile error is returned as the response, and no run starts. The response `{ "run": int }` is sent once the command has compiled, before the first iteration.

**`workspace.snapshot`** (protocol 1)

Sends the workspace's current view and agent state as binary frames (section 6) with run number 0. Snapshot frames have their own sequence numbers per workspace, starting at 0. During a `workspace.run` the snapshot is taken between two iterations.

```
params: { "workspace": WorkspaceId, "view"?: bool, "agents"?: bool }   // view defaults to true, agents to false
result: {}
```

**`workspace.plots`** (protocol 1)

Returns every plot with all its points. From then on the bridge sends the workspace's plot changes as `run.plots` notifications (section 5.5): during a run after an iteration that changed a plot, at most at the view stream's `maxFps` (or the model's frame rate when there is no view stream), once more when the run ends, and after a `workspace.command` with `snapshot` and after `workspace.snapshot`. During a run it is answered between two iterations.

```
params: { "workspace": WorkspaceId }
result: { "plots": [ Plot ] }
Plot:   { "name": string, "xMin": number, "xMax": number, "yMin": number, "yMax": number,
          "autoPlotX": bool, "autoPlotY": bool, "legend": bool, "pens": [ Pen ] }
Pen:    { "name": string, "color": int, "mode": int, "interval": number, "hidden": bool,
          "inLegend": bool, "temporary": bool, "reset": bool,
          "points": [ [x: number, y: number, penDown: bool, color: int] ] }
```

- Colors are ARGB as an unsigned 32-bit integer (`0xFF000000` is opaque black).
- `mode`: 0 line, 1 bar, 2 point, as in NetLogo's `set-plot-pen-mode`.
- Interactive runs update plots, as the NetLogo GUI does. `experiment.run` keeps them off unless `updatePlots` is true.
- Plot code runs on the plot manager's own random number generator, so plots never change a run (section 9).

**`workspace.runSettings`** (protocol 1)

Changes a run in progress, between two iterations. Fields that are absent are left as they are.

```
params: { "workspace": WorkspaceId,
          "speed"?: number | null,              // as in workspace.run; null for no pacing
          "delayMillis"?: number,
          "stopWhen"?: string | null,           // null or "" removes the condition
          "stream"?: { "view"?: Stream | null, "agents"?: Stream | null } }   // null stops the stream
result: { "applied": bool }                     // false when no run was active
```

A `stopWhen` that doesn't compile fails with `1001 CompilerError`, and nothing is changed. A stream set again continues its sequence numbers.

**`workspace.stop`**

Asks the run to stop after the current iteration, as pressing a forever button a second time does in NetLogo. The current iteration is not interrupted. The run then ends with a `run.finished` notification whose `reason` is `"halted"`. During an `experiment.run`, the run ends after its current step and the `experiment.run` response has `reason` `"halted"`. Calling it when nothing is running does nothing. `workspace.dispose` during a run stops it the same way before disposing.

```
params: { "workspace": WorkspaceId }
result: {}
```

**`workspace.exportWorld`**

```
params: { "workspace": WorkspaceId, "path": string }
result: {}
```

(native bridge) The file is what NetLogo 7.0.4's `export-world` writes, except for the date and the drawing: the drawing is the native bridge's own picture of it, in a PNG of its own encoding.

**`workspace.recordStart`** (native bridge), and **`workspace.recordStop`** below

(A model on NetLogo is recorded with `workspace.recordFramesStart` below, which the client encodes into the same kind of file.)

Records the workspace's view into a file, as the view is drawn (the picture `export-view` writes): a GIF, or an MP4 when `path` ends in `.mp4` (the MP4 plays at 25 frames a second whatever `fps` says). A relative `path` is the model's folder's. Frames are taken at every `display` the code runs, however close together (the recording has no `maxFps` and needs no view stream), at the end of each tick or command when `everyTicks` is given and that many ticks have passed, and at the end of a run. With `ticksWithoutDisplay` true and no `everyTicks`, a model whose `go` calls no `display` also gets frames as with `everyTicks` 1: a `go` is an iteration of a run, or a command during which the tick counter goes up, and tick frames taken before the first `go` that calls `display` are left out of the file. A model's vector overlays (`; @view-overlay NAME vector X Y ...`, docs/view-overlays.md) are drawn into each frame as the app draws them while their `show` reporter reports true: sampled at the frame with the random numbers left as they were, with the particles moved by the recording's own time (`1 / fps` a frame) and placed by a generator of the recorder's own, so the same run gives the same file. With `clicks` `"pulse"` each press in the view (`workspace.mouse` going down inside it) from the start of the recording on starts a ring at the click point in the next frame, which spreads and fades over 0.8 seconds of the recording (at least 3 frames); `"invisible"`, the default, draws none. Drawing a frame reads the world only: no random number is drawn and nothing the model can see changes, so a run is the same with and without a recording. Both are accepted during a run. A recording under way when `recordStart` comes is ended first (its summary is `ended`). `path` must end in `.gif` or `.mp4` (anything else is refused, so a model file can't be written over). Params of the wrong type, `maxBytes` or `maxFrames` of 0, `everyTicks` of 0 or less, `scale` outside 0 to 1 and `fps` outside 0.01 to 100 are refused with `INVALID_PARAMS`. Defaults: `fps` 10, `maxFrames` 600, `scale` 1 (the picture's size relative to the view, in whole blocks of pixels: 0.5 is half), `maxBytes` 64 MiB: a GIF may pass it by at most two frames, and an MP4, which is cut to fit when it is written, only when its first frame alone is larger. A tick frame is also taken when the tick counter (or, without one, the run's iteration count) went back since the last, as after `setup`. A recording ends, and its file is complete, when the workspace is disposed.

```
recordStart params: { "workspace": WorkspaceId, "path": string, "everyTicks"?: number, "ticksWithoutDisplay"?: boolean, "maxFrames"?: number,
                      "scale"?: number, "fps"?: number, "maxBytes"?: number, "clicks"?: "invisible" | "pulse" }
recordStart result: { "recording": true, "ended": summary | null }
recordStop  params: { "workspace": WorkspaceId }
recordStop  result: summary = { "path": string, "frames": number, "framesWritten": number, "framesDropped": number,
                      "framesSkippedResized": number, "width": number, "height": number, "bytes": number,
                      "truncated": null | "frameCap" | "sizeLimit", "sizeWarning": bool, "writer": string | null,
                      "error": string | null }
```

**`workspace.recordStop`** (native bridge)

Ends the workspace's recording and returns the summary above; a recording is also ended, and its file completed, when the workspace is disposed.

**`workspace.recordFramesStart`** (Java bridge), and **`workspace.recordFramesStop`** below

Records the workspace's view as NetLogo draws it, for a client that encodes the file itself: the client asks the native bridge's encoder to make the GIF or MP4 from it (`recorder::encode_spool` in `logos-native-bridge`), so a recording on NetLogo is the same kind of file as `workspace.recordStart` makes, with the same limits and summary. Each frame is `HeadlessWorkspace.exportView()`, the picture NetLogo's `export-view` writes, written to the file `spool` as a PNG after its length in bytes (4 bytes, little-endian). Frames are taken at every `display` the code runs, during a run or a command, at the end of each tick or command when `everyTicks` is given and that many ticks have passed since the last such frame (or the tick counter, or without one the run's iteration count, went back), and at the end of a run unless the last frame was taken at the end of its last iteration: the rules of `workspace.recordStart`, `ticksWithoutDisplay` included. With it, a `go` that calls `display` makes the tick frames taken before it not part of the recording: `skip` lists their places in the spool (from 0), and `frames` doesn't count them. Frames past `maxFrames` (default 600), or once the spool holds `maxSpoolBytes` (default 1 GiB), are counted and not drawn. Taking a frame reads the world only: no random number is drawn and no NetLogo code runs, so a run is the same with and without a recording. Both are accepted during a run, and are answered at once. A recording under way when `recordFramesStart` comes is ended first, and `ended` says what its spool holds. A spool that can't be created is refused with `INVALID_PARAMS`, as are `everyTicks` of 0 or less and `maxFrames` or `maxSpoolBytes` under 1. A frame that fails to draw or write ends the recording (the run goes on), and `error` says why. When the workspace is disposed its spool is closed. The native bridge doesn't answer either (`-32601`).

```
recordFramesStart params: { "workspace": WorkspaceId, "spool": string, "everyTicks"?: number, "ticksWithoutDisplay"?: boolean,
                            "maxFrames"?: int, "maxSpoolBytes"?: int }
recordFramesStart result: { "recording": true, "ended": spool | null }
recordFramesStop  params: { "workspace": WorkspaceId }
recordFramesStop  result: spool = { "spool": string, "frames": int, "skip": [int], "dropped": int,
                            "truncated": null | "sizeLimit", "error": string | null }
```

**`workspace.recordFramesStop`** (Java bridge)

Ends the workspace's recording, closes its spool and says what it holds (above). Without a recording it is refused with `INVALID_PARAMS`.

**`workspace.engineOptions`** (native bridge)

Parallel mode and GPU diffusion for the workspace's runs, as experiments have them: `parallel` is `"off"`, `"exact"` (asks whose agents draw no random numbers run on several threads, and the results are NetLogo's) or `"fast"` (results differ from NetLogo's where agents draw); `gpu` runs `diffuse` and `diffuse4` on a GPU, with the same results as on the processor. `jit` compiles the procedures that run often to machine code as they run, with the same results; it needs a build with the `jit` feature and the engine's closures on. The result's `notes` say what each does, or why the GPU or machine code is off. `python` names the Pythons the `py` extension's `py:python3` and `py:python` report, before the search NetLogo makes without a saved path: `project`, the project's `[python] interpreter` the user confirmed, then `settings`, Logos's from Settings, each when it runs as Python 3; `held` is one `logos.toml` names that the user hasn't confirmed, which is never used, and the model's output says so. They last until the workspace is disposed, through `workspace.recompile`.

```
params: { "workspace": WorkspaceId, "parallel"?: "off" | "exact" | "fast", "gpu"?: bool, "jit"?: bool,
          "python"?: { "project"?: string | null, "held"?: string | null, "settings"?: string | null } }
result: { "notes": [string] }
```

**`workspace.engineReport`** (native bridge)

What parallel mode has done in the workspace's runs: asks that ran independently, on several threads, and those that ran as in NetLogo, by reason; `parallel` is null when it is off. `jit` says what machine code has been made for the workspace's model: how many functions, their bytes and the time making them took, how many parts of them run as machine code and how many are still calls of the engine's closures, and how many bodies stayed closures because too little of them compiles; it is null when machine code is off.

```
params: { "workspace": WorkspaceId }
result: { "parallel": { "independentAsks": int, "threadedAsks": int, "threadedAgents": int, "dependentAsks": { string: int } } | null,
          "jit": { "functions": int, "bytes": int, "microseconds": int, "nativeParts": int, "closureCalls": int, "leftAsClosures": int } | null }
```

**`workspace.userDialogs`** (native bridge)

Says whether the client answers the questions the model's code asks with `user-message`, `user-input`, `user-yes-or-no?`, `user-one-of`, `user-file`, `user-new-file` and `user-directory`. With `on` true, the code that asks sends a `workspace.userRequest` notification and waits, inside the command or run, for the `workspace.userReply` with the same `request`; `workspace.dispose` while it waits halts the code. With `on` false, the default (the command line, MCP, experiments), `user-message` prints its message as `print` does and the others fail with a runtime error that says they need the Logos app. The Java bridge doesn't answer it (`-32601`).

```
params: { "workspace": WorkspaceId, "on": bool }
result: {}
```

**`workspace.sound`** (native bridge)

Says whether the `sound` extension's notes, drums and sound files play through the system's
audio output, with Logos's own General MIDI synthesizer. With `on` true,
as the app asks, they play as in NetLogo's window, and `audio` says whether the system has an
output to play them on. With `on` false, the default (the command line, MCP, experiments),
nothing sounds and `sound:__synth-dump` is empty, as in NetLogo run headless; the primitives
still check their names. The Java bridge doesn't answer it (`-32601`).

```
params: { "workspace": WorkspaceId, "on": bool }
result: { "audio": bool }
```

**`workspace.video`** (native bridge)

Says whether the `vid` extension opens movies and cameras, read through the system's media
framework (Media Foundation, on Windows). With `on` true, as the app asks,
`vid:camera-names` lists the system's cameras and `vid:movie-open` opens movie files, as in
NetLogo's window, and `media` says whether this system's movies and cameras can be read. With
`on` false, the default (the command line, MCP, experiments), there are no cameras and no
movies, as in NetLogo run headless; the extension's recorder works either way. The Java
bridge doesn't answer it (`-32601`).

```
params: { "workspace": WorkspaceId, "on": bool }
result: { "media": bool }
```

**`workspace.hubnet`** (native bridge)

The HubNet server the model's `hubnet-reset` started: the port it listens on,
`null` before a reset, the server's name (the computer's, which the HubNet Clients on the
network list it by; `null` with no server), and the names of the clients logged in, in the
order they logged in, for the app to show as NetLogo's HubNet Control Center does. Changes come
as `workspace.hubnetChanged` notifications (Section 5.5), so the app needn't ask again. The Java
bridge doesn't answer it (`-32601`): there NetLogo's own HubNet runs the server, NetLogo run
headless has no Control Center, and NetLogo offers no documented way to read its clients or kick
one, so the app shows HubNet only for a model on the native engine.

```
params: { "workspace": WorkspaceId }
result: { "port": int | null, "server": string | null, "clients": [string] }
```

**`workspace.hubnetKick`** (native bridge)

Kicks a client off the model's HubNet server, as the Kick button of NetLogo's HubNet Control
Center does: the client is told "Kicked from Control Center." (the text NetLogo's
`hubnet-kick-all-clients` sends) and disconnected, the model gets the client's exit message, and
a `workspace.hubnetChanged` follows. `kicked` is false when no server runs or no client of that
name is logged in. It is answered at once, also during a run. The Java bridge doesn't answer it
(`-32601`), as `workspace.hubnet`.

```
params: { "workspace": WorkspaceId, "client": string }
result: { "kicked": bool }
```

**`workspace.userReply`** (native bridge)

The user's answer to a `workspace.userRequest`. It is answered at once, even while the workspace is busy: the bridge doesn't queue it behind the code that is waiting for it. `answer` is null for a message, the text typed for `input`, true or false for `yesOrNo`, the place of the choice in `choices` (from 0) for `oneOf`, and a path or null (cancelled; the primitive reports false) for `file`, `newFile` and `directory`. `halt` true halts the model's code instead, as NetLogo's Halt button in these dialogs does.

```
params: { "workspace": WorkspaceId, "request": int, "answer"?: any, "halt"?: bool }
result: {}
```

**`workspace.flowPause`**

Watch the flow's pause. After the model prints a line that starts with `mark` (the Logos app's run-only copy of the code prints `@logos-flow ` lines, `crates/logos-project/src/flow/watch.rs`), the thread that printed it waits `seconds`, after the line has been sent as `workspace.output`, so the client can follow the steps one at a time; the model's code has no pause of its own. Other lines don't wait. `seconds` 0 turns the pause off. It is answered at once, even during a run or while the workspace's thread is pausing, and not queued behind the code. A new setting ends a pause in progress; `workspace.stop` and `workspace.dispose` end it too, and no pause starts until the code that was running when they came has finished. It lasts until the workspace is disposed. A negative `seconds` fails with `-32602`. Both bridges answer it.

```
params: { "workspace": WorkspaceId, "seconds": number, "mark": string }
result: {}
```

**`workspace.mouse`** (native bridge)

The pointer over the client's 2D view, for the model's `mouse-down?`, `mouse-inside?`, `mouse-xcor` and `mouse-ycor`. `inside` says the pointer is over the world's picture, `down` that the primary button is held, and `x`, `y` where it is in world coordinates. The engine keeps NetLogo's rules: the button reads as up outside the view, and outside it `mouse-xcor` and `mouse-ycor` keep the last place inside. It is answered at once, even during a run, and not queued, so code waiting on `mouse-down?` sees the button come up. A workspace no client has sent this to reports false, false, 0 and 0, as NetLogo's headless workspace does.

```
params: { "workspace": WorkspaceId, "inside": bool, "down": bool, "x": number, "y": number }
result: {}
```

**`workspace.journal`** (native bridge)

A run's journal, for making the run again exactly: the interface's globals when it started, then each command and each run of commands (the number of iterations it made, split where a command came between two of them), and the mouse journal: each change a mouse read saw, with the number of the read (`[read, down, inside, x, y]`), counted from the start. Reads of the mouse made to look at the world (`workspace.observe`, a reporter at a `display`) aren't counted. `action` is:

- `start`: a new journal from now on;
- `take`: the journal so far, which goes on. `end` holds the world's hash then (`world_hash`) and the ticks. `notes` says what the journal can't make again (code halted part way through an iteration, code recompiled during it);
- `replay`: from now on, the mouse reads report what `mouse` (a journal's) says, read for read, not the live mouse. A client then runs the journal's steps (`set` for each global, `workspace.journal` `start`, then this, then each command, and each run with `repeat` set to its iterations) and compares the journal it takes at the end with the one it replayed;
- `endReplay`: back to the live mouse;
- `stop`: no journal.

```
params: { "workspace": WorkspaceId, "action": "start" | "take" | "replay" | "endReplay" | "stop", "mouse"?: [[int, bool, bool, number, number]] }
result (take): { "version": 1, "globals": [[name, code]], "steps": [{ "command": string } | { "run": string, "iterations": int, "stopWhen"?: string, "end"?: string }],
                 "mouse": [[int, bool, bool, number, number]], "mouseReads": int, "notes": [string], "end": { "hash": string, "ticks": number | null } }
result (others): {}
```

**`workspace.mouseReplayed`** (notification, native bridge)

During a mouse replay, the journal's entries the reads just reached (after each command and each iteration), so a client can show where the replayed clicks were. Drawing them changes nothing in the model.

```
params: { "workspace": WorkspaceId, "entries": [[int, bool, bool, number, number]] }
```

**`workspace.dispose`**

Stops any run, disposes the workspace and frees its memory.

```
params: { "workspace": WorkspaceId }
result: {}
```

### 5.3 Models

**`model.convertLegacy`**

Converts a `.nlogo` file to `.nlogox` the way NetLogo 7.0.4's GUI does when it opens an older model and the user saves it, using NetLogo's own reader, auto-converter and writer. Code written for older versions is rewritten by NetLogo's auto-conversion (for example NetLogo 5's `?` in `foreach` becomes `[ ?1 -> ... ]`), and the version is set to `NetLogo 7.0.4`. Never writes to `sourcePath`.

```
params: { "sourcePath": string, "outputPath": string }   // outputPath must end in .nlogox
result: { "outputPath": string,
          "sourceVersion": string,          // the source's version line, e.g. "NetLogo 5.0.3"
          "warnings": [string] }            // auto-conversion problems; the GUI shows the same
```

- Fails with `1007 FileExists` if `outputPath` exists, including one created while the conversion runs; the file is created with create-new semantics.
- Fails with `1004 ModelOpenFailed` if the source can't be read or isn't a NetLogo model.
- `.nlogo3d` files are not supported yet (`-32602`).
- When auto-conversion fails for part of the model, the GUI shows the errors and, if the user continues, opens the partly converted model. This method does the same: it writes the partly converted model and returns the errors as `warnings`.
- (native bridge) Not answered (`-32601`): converting needs NetLogo's own reader and converter. The native bridge doesn't answer `experiment.*` either; native experiments run on Logos's own runner (`logos_experiment::native`). Its `engine.primitives` gives Logos's own table with the tables of the extensions NetLogo 7.0.4 bundles, written from their documentation (`crates/logos-syntax/src/extensions.txt`); an extension NetLogo doesn't bundle is refused (`-32602`). Each primitive also has `"native": bool`, whether the native engine runs it.

### 5.4 Experiments

BehaviorSpace experiments, read with NetLogo's own loader and run by NetLogo's own run code (`org.nlogo.lab.Worker` at `v7.0.4`): variable settings (including `random-seed` and world dimensions), setup, go with `__experimentstepend`, the stop condition, the time limit, metrics every step, at the end or when `runMetricsCondition` reports true, post-run commands, and the handling of runtime errors are all BehaviorSpace's. Metrics, the stop condition and the metrics condition run on a clone of the main random number generator, as in BehaviorSpace.

The client decides which run goes to which workspace and when. This is what makes resuming an experiment (skip runs already recorded) and budgets (start no more runs) possible. As in headless BehaviorSpace, a workspace is reused for many runs without being reopened, so a model whose setup doesn't clear the world carries state from one run to the next.

A `Cell` is a setting or a measured value: `{ "value": Value, "text": string }`, or `{ "error": { "type": string, "message": string }, "text": string }` for a metric that failed. `text` is what BehaviorSpace writes for it in table and spreadsheet output (strings without quotes; a failed metric as `<RuntimePrimitiveException>` or similar). Clients write output files from `text`, so number formatting is the engine's.

**`experiment.load`**

Reads an experiment from the model the workspace was opened from, or from a separate BehaviorSpace XML file (`file`, as `--setup-file` in headless NetLogo), and compiles its commands and reporters in the workspace. The experiment stays loaded in the bridge, under the returned id, until `experiment.close` or shutdown; any workspace of the same model can run it.

```
params: { "workspace": WorkspaceId, "name": string, "file"?: string }
result: { "experiment": int, "name": string, "repetitions": int, "sequentialRunOrder": bool,
          "runMetricsEveryStep": bool, "runMetricsCondition": string, "timeLimit": int,
          "exitCondition": string, "preExperiment": string, "setup": string, "go": string,
          "postRun": string, "postExperiment": string,
          "metrics": [string],      // without commented-out metrics, as BehaviorSpace uses them
          "variables": [string],    // the variable columns of table output, in order
          "runs": [[ { "name": string, ...Cell } ]],   // settings of run 1, 2, ... in order
          "worldDimensions": { "minPxcor": int, "maxPxcor": int, "minPycor": int, "maxPycor": int } }
```

- A workspace opened with `workspace.openString` has no model file, so `file` is required.
- No experiment with that name: `-32602`, with `data.experiments` listing the names found.
- A compile error in any of the experiment's commands or reporters: `1001`.

**`experiment.run`**

Runs one run of a loaded experiment in the workspace and answers when the run ends. Plot updates are off during the run unless `updatePlots` is true, as in headless BehaviorSpace.

```
params: { "workspace": WorkspaceId, "experiment": int, "runNumber": int, "updatePlots"?: bool,
          "seed"?: int }
result: { "runNumber": int, "settings": [ { "name": string, ...Cell } ],
          "reason": "completed" | "halted" | "failed",
          "steps": int,
          "measurements": [ { "step": int, "values": [Cell] } ],   // one Cell per metric
          "errors": [ { "type": string, "message": string } ],
          "elapsedMillis": number }
```

- `seed` (protocol 1) seeds the main random number generator before BehaviorSpace sets the run's variables and runs setup, so a `random-seed` variable of the experiment, or `random-seed` in the model's setup, replaces it.
- `"completed"`: the run ended normally (stop condition, time limit, or the go commands executed `stop`) and the post-run commands ran.
- `"halted"`: `workspace.stop` ended the run after its current step. A halted run is not measured at the end and its post-run commands don't run.
- `"failed"`: BehaviorSpace abandoned the run, for example because a variable doesn't exist or the stop condition reported something other than true or false. `errors` says why.
- Runtime errors in setup, go, metrics or post-run commands are listed in `errors` and, as in BehaviorSpace, the run continues.
- `steps` counts completed steps, as in the `[step]` column.
- While the run goes on, the bridge sends `experiment.progress` notifications (section 5.5), at most one every 250 ms per run (protocol 1).

**`experiment.command`**

Runs the experiment's pre-experiment or post-experiment commands in the workspace. BehaviorSpace runs them in its first workspace, before the first run and after the last. Plot updates are off while they run unless `updatePlots` is true, as in `experiment.run`.

```
params: { "workspace": WorkspaceId, "experiment": int, "which": "preExperiment" | "postExperiment",
          "updatePlots"?: bool }
result: { "error": { "type": string, "message": string } | null }
```

**`experiment.close`**

```
params: { "experiment": int }
result: {}
```

### 5.5 Notifications (bridge to client)

| Method | Params |
|---|---|
| `workspace.output` | `{ "workspace": WorkspaceId, "text": string, "outputArea": bool }` — text printed by the model. `outputArea` is true for `output-print`, `output-show`, `output-type` and `output-write` (NetLogo's Output widget) and false for `print`, `show`, `type` and `write` (NetLogo's Command Center). `outputArea` was added after protocol 0; a missing value means false |
| `run.observed` | `{ "workspace": WorkspaceId, "run": int, "ticks": number \| null, "values": [ {"ok": Value} \| {"error": ErrorData} ] }` |
| `experiment.progress` | `{ "workspace": WorkspaceId, "experiment": int, "runNumber": int, "steps": int, "ticks": number \| null, "elapsedMillis": number }` — during an `experiment.run`: one with `steps` 0 when the run starts, then after a step at most one every 250 ms (protocol 1). The run's end is the `experiment.run` response |
| `run.plots` | `{ "workspace": WorkspaceId, "run": int, "ticks": number \| null, "plots": [ { "name": string, "xMin": number, "xMax": number, "yMin": number, "yMax": number, "pens": [ Pen ], "removedPens": [string] } ] }` — plot changes since the last `workspace.plots` result or `run.plots` (protocol 1). Only plots that changed are listed, and in them only pens with new points; a pen's `points` are the new ones, or all of them with `reset` true after `clear-plot`, `plot-pen-reset` or a new temporary pen. `run` is 0 after a command or snapshot |
| `workspace.userRequest` | (native bridge) `{ "workspace": WorkspaceId, "request": int, "kind": "message" \| "input" \| "yesOrNo" \| "oneOf" \| "file" \| "newFile" \| "directory", "prompt": string, "choices": [string] \| null }` — a question the model's code asks, after `workspace.userDialogs` with `on` true; the code waits for the `workspace.userReply` with the same `request`. `prompt` is the value the code gave, as `print` shows it ("" for the file dialogs); `choices` are `user-one-of`'s items as `print` shows them |
| `workspace.hubnetChanged` | (native bridge) `{ "workspace": WorkspaceId, "port": int \| null, "server": string \| null, "clients": [string] }` — the model's HubNet server started (`clients` empty), a client logged in or left (it logged out, was kicked or its connection broke), or the server stopped (`port` and `server` null), as `workspace.hubnet` reports them. A `hubnet-reset` that starts a server again sends one with no port, then one with the new port |
| `run.finished` | `{ "workspace": WorkspaceId, "run": int, "reason": "stopped" \| "completed" \| "halted" \| "error" \| "condition", "iterations": int, "ticks": number \| null, "elapsedMillis": number, "error": ErrorData \| null }` |

`reason` values: `"stopped"` = the command executed `stop`; `"completed"` = `repeat` iterations finished; `"halted"` = `workspace.stop`, `workspace.dispose` or bridge shutdown; `"error"` = runtime error; `"condition"` = the `stopWhen` reporter reported true (protocol 1). `iterations` counts completed iterations; an iteration that fails with a runtime error is not counted.

### 5.6 HubNet clients for tests (Java bridge)

NetLogo's own HubNet test client, logged in to a HubNet server at a port: NetLogo's in this bridge (after `hubnet-reset`), the native engine's, or any other. Tests play clients with it against either server and compare what each sends (`crates/logos-native-bridge/tests/hubnet.rs`). The native bridge doesn't have these methods.

```
hubnet.connect  params: { "port": int, "host": string?, "userId": string, "clientType": string? }
                result: { "client": int, "activityName": string, "interface": string }
hubnet.send     params: { "client": int, "tag": string, "value": JSON }   result: {}
hubnet.receive  params: { "client": int, "timeoutMs": int? }
                result: { "messages": [ Message ], "dead": bool }
hubnet.close    params: { "client": int, "reason": string? }               result: {}
```

`host` defaults to 127.0.0.1 and `clientType` to "COMPUTER". `interface` is the client interface the server sent, as NetLogo prints it. A client the server refuses fails with `1002 RuntimeError` ("dead client: ..."), as does one the server doesn't answer within 20 seconds. `send` sends a widget's value as the client's widgets do (a JSON number as a double, an array as a NetLogo list). `receive` waits up to `timeoutMs` (default 1000) for the first message and 100 ms for each after; `dead` says whether the connection ended. Each `Message` is `{ "kind": string, ... }` with the message's class name as `kind`: a `ViewUpdate` or `AgentPerspectiveMessage` has its data as `bytes` (base64); a `WidgetControl` its `tag` and `value`; an `OverrideMessage` its `clear` flag, `agents` (the kind) and `variable`, and either `overrides` (each agent's number and value) or `who` (the numbers cleared); a `PlotControl` its `plot`, `value` and `text`; any other message its `text`, as NetLogo prints it. The bridge's `engine.shutdown` closes every client.

## 6. Binary data frames

A binary frame (`kind = 0x02`) starts with a common header. All integers are little-endian.

| Bytes | Field |
|---|---|
| 1 | `type`: `0x01` = view frame, `0x02` = agent state |
| 4 | `workspace` (u32) |
| 4 | `run` (u32); 0 for snapshot frames (protocol 1) |
| 8 | `sequence` (u64), increasing per run and frame type, starting at 0 |
| 8 | `ticks` (f64); NaN when ticks have not been reset |

### 6.1 View frame (`type = 0x01`)

| Bytes | Field |
|---|---|
| 4 | `width` in pixels (u32) |
| 4 | `height` in pixels (u32) |
| `width × height × 4` | pixels, row-major from the top-left, each pixel R, G, B, A (one byte each) |

The image is NetLogo's own rendering of the view (`HeadlessWorkspace.exportView`), so it matches what the NetLogo GUI shows.

### 6.2 Agent state (`type = 0x02`)

Layout version 1 (protocol 1). It adds the version byte and the link columns to the original layout; the patch and turtle columns are unchanged.

| Bytes | Field |
|---|---|
| 1 | `layoutVersion` (u8), 1 |
| 4 | `patchCount` (u32) |
| 4 | `minPxcor` (i32) |
| 4 | `maxPxcor` (i32) |
| 4 | `minPycor` (i32) |
| 4 | `maxPycor` (i32) |
| `patchCount × 4` | patch colors as RGBA, row by row from the top-left patch (`minPxcor`, `maxPycor`). Alpha is always 255: NetLogo draws patches opaque. |
| 4 | `turtleCount` (u32) |
| then one column after another, each `turtleCount` long: | |
| `× 8` | `who` (f64) |
| `× 8` | `xcor` (f64) |
| `× 8` | `ycor` (f64) |
| `× 8` | `heading` (f64) |
| `× 4` | `color` as RGBA |
| `× 8` | `size` (f64) |
| `× 2` | `shapeIndex` (u16), index into the model's turtle shapes in NetLogo's shape list order: `default` first, then the others sorted by name |
| `× 2` | `breedIndex` (u16), 0 = `turtles`, then breeds in declaration order |
| `× 1` | `hidden` (u8, 0 or 1) |
| 4 | `linkCount` (u32) |
| then one column after another, each `linkCount` long: | |
| `× 8` | `end1` (f64), the `who` of the first end |
| `× 8` | `end2` (f64), the `who` of the second end |
| `× 4` | `color` as RGBA |
| `× 8` | `thickness` (f64) |
| `× 2` | `shapeIndex` (u16), index into the model's link shapes in the same order as turtle shapes |
| `× 2` | `breedIndex` (u16), 0 = `links`, then link breeds in declaration order |
| `× 1` | `hidden` (u8, 0 or 1) |
| `× 1` | `directed` (u8, 0 or 1) |

Agent state is read on the job thread between iterations. Reading it does not use the random number generator: patch colors come from the array NetLogo's renderer uses (`World.patchColors`), and turtles and links are read with `TreeAgentSet.iterator` (turtles in `who` order, links by `end1`, `end2` and breed), not with a shuffling agentset iteration.

Size: 25 (common header) + 1 + 20 + 4 × patches + 4 + 49 × turtles + 4 + 34 × links bytes. With 10,201 patches, 10,000 turtles and no links, 530,858 bytes (518 KiB).

## 7. Values

NetLogo values are encoded in JSON as:

| NetLogo | JSON |
|---|---|
| number | JSON number. The bridge writes doubles with Java's `Double.toString`, or, where Java 17's form would read back as a neighboring double (some doubles past 2^63), with the fewest correctly rounded digits that read back, so the client parses the exact same 64-bit value. |
| string | JSON string |
| boolean | `true` / `false` |
| list | JSON array of values |
| `nobody` | `{"nobody": true}` |
| turtle | `{"turtle": who}` |
| patch | `{"patch": [pxcor, pycor]}` |
| link | `{"link": [end1Who, end2Who], "breed": string}` |
| agentset | `{"agentset": "turtles" \| "patches" \| "links" \| "observer", "count": int}` |
| anonymous procedure | `{"procedure": string}` (source text) |
| extension object (for example a `table`) | `{"extension": string, "display": string}` (the value as `show` would print it) |
| anything else | `{"display": string}` |
| NaN, Infinity, -Infinity (JSON has no such numbers) | `{"display": "NaN"}`, `{"display": "Infinity"}`, `{"display": "-Infinity"}`; both engines write them so, and a client reads them back as numbers |

A turtle or link that has died is encoded as `nobody`, as NetLogo reports it.

## 8. Errors

Errors use the JSON-RPC `error` object: `{ "code": int, "message": string, "data": ErrorData }`. Standard JSON-RPC codes (-32700, -32600, -32601, -32602, -32603) keep their usual meaning.

| Code | Name | `data` |
|---|---|---|
| 1000 | NotInitialized | — |
| 1001 | CompilerError | `{ "span": SourceSpan }` |
| 1002 | RuntimeError | `{ "agent": string \| null, "procedure": string \| null, "netlogoStack": string }` |
| 1003 | NoSuchWorkspace | — |
| 1004 | ModelOpenFailed | `{ "path": string, "cause": string }` |
| 1005 | Busy | `{ "run": int }` |
| 1006 | ProtocolMismatch | `{ "bridge": int, "client": int }` |
| 1007 | FileExists | `{ "path": string }` |
| 1099 | Internal | `{ "javaStack": string }` |

`ErrorData` in `workspace.observe` and notifications is `{ "code": int, "message": string, ...the data fields above }`.

A `RuntimeError` or `CompilerError` never ends the bridge process. The workspace stays usable.

## 9. Open points

- Settled: `HeadlessWorkspace.exportView` is called on the job thread between iterations. `RunTest.runMatchesTheSameStepsAsCommands` checks that a run with frames gives the same model state as the same steps without them.
- Settled: top-level `stop` is detected with `__experimentstepend`, as in BehaviorSpace.
- Settled (protocol 1): plot code runs on the plot manager's own random number generator, a clone of the main one made when the workspace is created (`plotRNG` in workspace/AbstractWorkspace.scala at v7.0.4). Updating plots never draws from the main generator. `ProtocolOneTest.plotCodeDoesNotChangeTheMainRandomNumbers` checks it.
- Decide whether `workspace.output` should be buffered per iteration to avoid one notification per `print`.
