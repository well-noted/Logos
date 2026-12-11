# Architecture

How a model file becomes a running model, and how the parts that use it fit together. For the
folders, see [repo-layout.md](repo-layout.md); for the rules a change has to keep, see
[CONTRIBUTING.md](../CONTRIBUTING.md).

The promise that shapes everything: **a model run with the same seed gives the same numbers,
pictures, and error messages as NetLogo 7.0.4, bit for bit.** Every faster path (closures, the JIT,
parallel mode, the GPU) has to give what the plain interpreter gives.

## The picture

```mermaid
flowchart TD
    subgraph model["From a model file to a running model"]
        F[".nlogox file"] --> NX["logos-nlogox<br/>lossless read and edit"]
        NX --> SY["logos-syntax<br/>lossless parse of the code"]
        SY --> CO["logos-engine-native: compile<br/>names resolved, tree of code"]
        CO --> EV["eval<br/>tree interpreter"]
        CO --> CL["closure<br/>closures, and the JIT"]
        EV --- PR["prims<br/>the primitives"]
        CL --- PR
    end

    subgraph seam["The bridge protocol seam"]
        BC["logos-bridge-client<br/>and logos-protocol"] --> JB["bridge/<br/>NetLogo on the JVM"]
        BC --> NB["logos-native-bridge<br/>the native engine"]
    end
    NB --> CO

    subgraph caps["One capability table"]
        CAP["logos-capabilities<br/>Layer, Host, Session"]
    end
    CAP --> API["logos-api<br/>JSON-RPC over a WebSocket"]
    API --> PY["python/<br/>logos-client"]
    API --> MCP["logos mcp"]
    CAP --> APP["logos-app<br/>Tauri host"]
    APP --> FE["app/<br/>front end"]
    CAP -.->|"generates"| DOC["protocol/API.md<br/>_capabilities.py"]
```

## From `.nlogox` to a running model

1. **`logos-nlogox`** reads a NetLogo 7 model file and keeps its text exactly as read, with an
   element tree of byte spans. An edit replaces the spans it changes, so a file Logos has not
   touched stays byte for byte the same, and a file it has edited differs only where the edit is.
2. **`logos-syntax`** lexes and parses the model's code. `parse` is lossless: every byte of the
   source belongs to exactly one token, and it never stops at an error. `parse_with` also parses
   procedure bodies into statements and expressions, using the primitive table (NetLogo's own, or
   Logos's `builtin` table written from the NetLogo Dictionary) and says what each name refers to.
3. **`logos-engine-native` `compile`** turns that parse into the tree of `code`: every name
   resolved, every local variable given a slot in a frame, constants folded the way NetLogo's
   compiler folds them (`fold`). A primitive the engine does not have compiles to a node that
   fails when it runs, and is listed so a caller can open the model on NetLogo instead.
4. **`eval`** interprets the tree on the `world`, with the primitives in `prims`. It is the
   reference for what a model means.
5. **`closure`** turns each procedure into Rust closures that take the same steps in the same
   order, with the same errors and the same random draws. With the `jit` feature, procedures that
   have run a few times are compiled again into machine code through Cranelift
   (`closure/jit.rs`). Both are checked against `eval` by comparing whole worlds.

`logos-interface` is the part that builds the engine's model from a model file (interface globals,
plots, the view's world) and the commands a button or widget gives, so the desktop app, the
command line, and a model exported as a web page (`logos-web`) get the same model from the same
file.

The engine's own map, in dependency order, is the `//!` at the top of
`crates/logos-engine-native/src/lib.rs`.

## The bridge protocol seam

Everything that runs a model talks to an engine through one protocol, specified in
[protocol/PROTOCOL.md](../protocol/PROTOCOL.md): JSON-RPC 2.0 for control and binary frames for bulk
data (the view, agent columns). `logos-protocol` holds the message types, and
`logos-bridge-client` is the client.

Two engines answer it:

- **`bridge/`** is a JVM process that runs NetLogo's own `HeadlessWorkspace`. The client starts
  it as a child process and talks over standard input and output. It needs NetLogo 7.0.4
  installed.
- **`logos-native-bridge`** answers the same protocol with the native engine, on threads in the
  same process, so a model runs with no NetLogo and no Java.

Because both answer the same messages, code that uses a bridge (BehaviorSpace experiments in
`logos-experiment`, the capabilities, the app) does not care which engine is on the other side,
and the same experiment can run on both to compare them (`logos-experiment` `compare`, the
equality sweep).

## One capability table

`logos-capabilities` describes what Logos can do to a project once: each capability has a name,
typed parameters and result (with JSON Schemas generated from the Rust types), categories (reads, changes
a file, runs model code, starts experiment runs, can cost money, can reach another host), and a
description. A `Layer` runs them, in a
`Session` whose actor (the user, the assistant, a notebook, an external client) is recorded with
every write. The layer does not know where it runs: what it needs from its surroundings (open
buffers, bridges, secret state) comes from a `Host`, which is the app's in the desktop app and the
files on disk for `logos serve`.

Every front door calls the same table:

| Front door | How it reaches the table |
| :--- | :--- |
| The desktop app and its assistant | `logos-app` builds a `Layer` over its own `Host` (`api.rs`, `assistant.rs`) |
| The local API | `logos-api` serves a `Layer` as JSON-RPC over a WebSocket on `127.0.0.1` |
| The Python client | `python/` (`logos-client`) is a client of the local API |
| The MCP server | `logos mcp` lists the table as tools and sends calls to the running app through the local API, or to a headless `Layer` on the folder's files |

The table also generates its own documentation, so it cannot drift from the code:
`cargo run -p logos-capabilities --features llm-and-publishing --example reference` writes the capability reference into
[protocol/API.md](../protocol/API.md), and the same with `--example python` writes the Python client's typed
methods (`python/src/logos_client/_capabilities.py`). Tests fail while either is out of date.
Both describe a build with the default features; a build with `--no-default-features` lacks the capabilities of the `llm-and-publishing` feature.

## The app: host and front end

The desktop app is two programs in one window:

- **`logos-app`** is the host, a Tauri application in Rust. It owns the open models, the running
  bridges, the settings, and the local API server while the app is open, and answers the front end
  through Tauri commands.
- **`app/`** is the front end, TypeScript with Preact, built by esbuild into `app/dist`. Tauri
  embeds that folder when `logos-app` is compiled, so the front end is built first.

The front end never names a command string outside one file: `app/src/ipc.ts` wraps every host
command with its types.

## Other parts

- **`logos-experiment`** runs BehaviorSpace experiments (through a bridge or on the native
  engine), writes NetLogo's output formats, and holds the analysis tools over results.
- **`logos-project`** reads a project (`logos.toml`, checks, the Flowchart's file); `logos-readers`
  reads the files a user gives the assistant, as untrusted input.
- **`logos-web` and `logos-export`** build a model into one HTML file: the native engine compiled
  to WebAssembly, with the interface and Info tab, running offline.
- **Extension crates** (`logos-geo` for `gis`, `logos-nw` for `nw`, `logos-landscape`,
  `multiplex`, `logos-hubnet`, `logos-sound`, `logos-video`) hold the code of one extension
  each, so the engine's primitives stay thin and the extension's tests stay close to its code.
- **`logos-platform-fs`** is the one place the engine reads files, so a web build can lend a table
  of the files the page carries instead.
