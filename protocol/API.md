# Logos local API

The capabilities Logos offers to programs: the local API service, the Python client, the MCP server and the in-app assistant all call these.

Protocol version: 1.

## Connecting

The desktop app runs the service while it is open; `logos serve [folder]` runs it without the app. Each server listens on a free port of `127.0.0.1` only and writes a connection file, `api/<host>-<pid>.json`, in Logos's configuration folder (`%APPDATA%\Logos` on Windows, `~/Library/Application Support/Logos` on macOS, `~/.config/logos` elsewhere, or `LOGOS_CONFIG_DIR`):

```json
{ "protocol": 1, "host": "app", "port": 49731, "token": "<64 hex digits>", "pid": 1234, "folder": null }
```

On Unix the file can be read only by the user. The token is new each time a server starts, so a token from an earlier run is refused, and the file is removed when the server stops. A client that finds several files tries the app's first, then `logos serve`'s, newest first. A file left behind by a server that was killed fails to connect, and the next server to start removes it.

The client opens a WebSocket to `ws://127.0.0.1:<port>` without an `Origin` header; handshakes with one, which web pages in a browser send, are refused. Every message is a JSON-RPC 2.0 request or response in a text frame.

The first call must be `logos.hello`:

```json
{ "jsonrpc": "2.0", "id": 1, "method": "logos.hello",
  "params": { "token": "...", "client": "my-script", "protocol": 1, "channel": "api", "project": "C:/Models/AA4" } }
```

- `client` names the client in the Activity log and the undo history.
- `channel` is `api` for scripts and the Python client, `mcp` for the MCP server. It is a label the client gives, not a boundary: it decides what the AI features switch covers and how the client is listed, never what data the client gets.
- `project`, optional, limits the session to that folder. A `logos serve` session is always limited to the folder it serves.
- `key`, optional, is the key of a local agent the user marked in Settings (Local agents): `logos mcp` reads it from `LOGOS_MCP_KEY`, and the Python client takes it as `connect(..., key=...)` or from `LOGOS_KEY`. The user marks a program that runs on this computer, with its model if it has one. A project set to local only (`[data.access] local-only`) gives its data, under its grants, to a session with such a key and to no other client, whatever channel it names (`api` included; security review F-14). This holds in the app's API server and in `logos serve`; the app's own chat needs no key. Logos keeps only the key's hash. A key it doesn't know is refused (`-32011`). The client's name carries no such trust, since any client can give any name.

The response gives the session number, the protocol version, the host (`app` or `serve`) and Logos's version. Until a hello succeeds, every other call is refused; a new hello on the same connection ends the session it had. After it, a method is a capability's name and its params are the capability's parameters (below). A request without an `id` is a notification and gets no response.

## In the app

While the app is open, its service works on the models the user has open:

- Reads see the open documents as edited, before they are saved.
- Edits to an open model apply to it as one undo step labeled with the client's name, and the editors follow; edits to a model that isn't open change its file.
- Commands, runs, observing, snapshots and Apply need the model open in the app, and use its interactive workspace: a run shows in the run strip and the view as any run does.
- Experiments start as the experiment editor's Run does, on the model as saved.
- A session must name its `project`. The first time a client uses a project, the user is asked once in the app; the answer is remembered. A refused client gets error -32011.
- Sessions start in *Ask before every change*. A call that needs approval waits for the user's answer on an approval card, which shows what it would do. The user can approve once, reject, allow everything for the rest of the session, or allow that sort of call (its categories) for the session, optionally remembered for the client and project. Spending and network access always ask. A call whose card goes unanswered for 30 minutes, or whose client disconnects, is refused.

## MCP server

`logos mcp [FOLDER]` speaks the Model Context Protocol over standard input and output, for coding assistants and other agents. To add it to Claude Code for one project:

```
claude mcp add logos -- logos mcp C:\Models\AA4
```

- **Revisions.** The server implements MCP 2026-07-28, where every request carries `io.modelcontextprotocol/protocolVersion` in `_meta` and there is no handshake; it answers `server/discover`, and a request naming another version gets error -32022 with the supported list. Clients of the earlier revisions, which start with `initialize`, are also served: 2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05, with the client's version if it is one of these and 2025-11-25 otherwise. Batches are not supported. The server offers tools only.
- **Tools.** Every capability is a tool, in table order, with the capability's description and parameter schema. The tool name is the capability's name with dots replaced by underscores (`model.set_procedure` is `model_set_procedure`), because clients pass tool names to model APIs that allow only letters, digits, `_` and `-`; the tool's `title` is the capability's name. Descriptions say "Reads only" or name the categories, and the annotations follow them (`readOnlyHint` for reads, `destructiveHint` for edits, `openWorldHint` for spending and network). Results come back as `structuredContent` (an object only, before 2026-07-28) and as JSON text. A capability's error, including a refusal or a rejection, is a result with `isError: true`, so the agent can read it; an unknown tool is error -32602.
- **Where calls go.** The first tool call connects to the running app through the local API, as a client on the `mcp` channel with FOLDER as its project, named by the client's `clientInfo` (for example `claude-code`) or `--name`. The user allows the client once for the project and approves its changes on cards; a call waits while its card waits. If the app is refused or AI features are off, the call returns that refusal and `logos mcp` doesn't go around it. Without the app (or with `--headless`), the calls go to a layer on FOLDER's files and its own NetLogo, as `logos serve` does, which may do only what `--allow` grants. A `logos serve` running on the same folder is used like the app. Listing tools connects to nothing.
- **Stopping.** The server stops when its standard input closes. Standard output carries only MCP messages; Activity lines and errors go to standard error.

## Errors

| Code | Meaning |
|---|---|
| -32700 | Not JSON |
| -32600 | Not a JSON-RPC 2.0 request |
| -32601 | No capability has that name |
| -32602 | The parameters don't match the capability's schema, or are invalid for it |
| -32001 | No `logos.hello` yet, or a wrong token |
| -32002 | The client speaks another protocol version |
| -32010 | No such model, file, name, experiment or run |
| -32011 | Refused: by the approval policy, by the user, or because AI features are off |
| -32012 | NetLogo or the bridge reported an error, or no engine is available |
| -32013 | Anything else |

Errors from capabilities carry `data.kind`, the layer's name for the error.

## Sessions and actors

Every call belongs to a session, and every session acts for an actor: `user`, `assistant`, `notebook`, or an external client by the name it gives. Writes record the actor in the Activity log, the undo history and run records. A session may be limited to one project folder; paths outside it are refused.

Most model capabilities take an optional `model`: a path relative to the session's model folder. Without it, the call is about the model chosen with `project.open`.

## Categories

Each capability lists what it does, for the approval policy:

| Category | Meaning |
|---|---|
| `read` | Reads the project or the model; changes nothing |
| `edit` | Changes a file in the project |
| `run` | Runs model code in a workspace |
| `experiment` | Starts runs on experiment workers |
| `spend` | Can cost money through a provider |
| `network` | Can reach a host outside the machine |

## Approvals

Reads always run. Anything else follows the session's mode:

| Mode | Edits | Runs, experiments, spending, network |
|---|---|---|
| Ask before every change (default) | Ask | Ask |
| Ask before running or spending | Run at once, as undoable steps | Ask |
| Read only | Refused | Refused |

"Ask" shows an approval card in the app with what the call would do; edits show the change they would make. Parameters are checked before the card is shown. The user can approve once, approve that capability for the rest of the session, or reject; a rejected call returns a `refused` error and changes nothing. Where there is no app to ask (`logos serve`), a session's token grants categories: calls in them run, anything else is refused. The user's own actions in the app need no approval.

While AI features are off in the app's settings, the app refuses the assistant and MCP sessions; local API sessions are not affected, and neither are commands run in a terminal.

`data.list`, `data.read` and `data.describe` read only under the grants in the project's `logos.toml` (`[data.access]`) that the user confirmed on this computer. The app records them outside the project, in `confirmed-grants.json` in Logos's configuration folder, when the user changes data access in the chat's Data control or on the Project page, or allows what `logos.toml` asks for; `logos serve` and `logos mcp` read the same record. A grant written anywhere else (a cloned repository, an unpacked archive, model code, an editor), and a grant whose folder now leads somewhere else (it became a link), don't apply until the user allows them in the app. Meanwhile the grants the user confirmed last apply, and a refusal (`refused`) says what waits. A statistical file (`.sav`, `.zsav`, `.dta`, `.sas7bdat`, `.xpt`) is read by the project's `[python] interpreter` only once the user confirmed that too, or by `python` on the PATH when the project names none; an unconfirmed interpreter, or one on a network path, is not started and the read is refused with the reason.

What the data calls refuse, and how:

- **Local only.** A project with `local-only = true` refuses every data call (`refused`, rule `local-only`) from a session that may send what it reads off this computer: the assistant when its turn's provider isn't local (the app says so for each turn), and every client of the local API or MCP that connected without a local agent's key (`key` in `logos.hello`), whatever channel it named (scripts on `api` need a key too). It is decided for each call, by the project the call reads. The user's own sessions in the app, notebooks and the paired phone are not refused. The assistant's `project.open` doesn't leave the chat's project: a model whose folder has a `logos.toml` of its own is refused, and paths are judged where links lead. In the app, under local only with a provider elsewhere, the assistant's results of `model.code`, `model.info`, `model.try_run`, `workspace.command`, `workspace.run`, `workspace.observe`, `workspace.snapshot`, `experiment.run`, `experiment.results`, `notebook.run_cell` and `notebook.read` (and their errors from running code) go to the provider only when the user chooses Send on a card showing exactly what would go; a withheld one reaches the model as `result withheld (local-only)`. Clients of the API are not asked: with a key they get results as before, and what they do with them is theirs.
- **Exclusions.** A pattern in `exclude` that matches a folder covers everything under it, as in `.gitignore`: `raw`, `raw/` and `raw/*` all exclude `raw/2025/b.csv`, and `**` is any depth (`**/cache`). Excluded folders are left out of `data.list`. The defaults (listed on the Project page) also leave out the folders and files programs keep keys and tokens in: `.ssh`, `.aws`, `.azure`, `.gnupg`, `.docker`, `.kube`, `.config/gcloud`, `.config/gh`, `.config/rclone`, and `*.pem`, `*.p12`, `*.pfx`, `*.kdbx`, `id_rsa*`, `id_ed25519*`, `*credentials*`, `client_secret*`, `token.json`, `.netrc`, `.npmrc`, `.pypirc`, `.pgpass`, `.git-credentials`.
- **Outside the grants.** A path under no grant is refused as `outside` whether or not it exists, and the refusal names the path as it was asked for, never where a link leads.
- **Hard links.** A file with more than one name on disk is refused (rule `hard-link`), since the other name may be outside the grant or excluded, unless the project has `allow-hard-links = true` in `[data.access]` (confirmed by the user like a grant).
- **Shapefiles and grids.** A `.shp` is read with its `.dbf`, `.shx`, `.prj` and `.cpg`, an `.asc` or `.grd` with its `.prj`; each that exists is checked like the dataset, and the read is refused with that file's rule when one is refused.
- **Sizes.** `data.describe` cuts each value, column name and label to 200 characters and holds its result to 64 KB, leaving out columns with a note; a data dictionary in `data.read` is cut to 16 KB. `data.derive` reads a source of at most 256 MB, and for every session but the user's only under the grants.

Every write and every refusal is recorded in the Activity log with its actor (`activity.read`).

## Secrets

No capability returns a secret's value. `secrets.state` gives names, required or optional, and whether each is set.

## Capabilities

<!-- capabilities: generated by `cargo run -p logos-capabilities --features llm-and-publishing --example reference`; do not edit by hand -->

| Capability | Categories | Description |
|---|---|---|
| `capabilities.list` | read | Lists every capability with its categories and the JSON Schemas of its parameters and result. |
| `project.open` | read | Chooses the model this session works on: a .nlogox file, or a folder with a logos.toml or a single .nlogox. |
| `project.info` | read | Describes the model's project from logos.toml: engine, files with their roles, Python settings. |
| `project.check` | read | Runs logos check on the model's project: input files, output folders, data dictionaries, Python and its packages, secrets, the engine. |
| `model.code` | read | Reads the model's code (the Code tab), with the include files it names. |
| `model.info` | read | Reads the model's Info tab (Markdown). |
| `model.export_nlogox` | read | Exports the model as a `.nlogox` file for NetLogo, with the files it needs next to it (such as `logos-time.nls`) and a report of native-only features that were translated or disabled. |
| `model.widgets` | read | Lists the Interface tab's widgets with their kind, position, size and settings, in file order. |
| `widget.infer_unbound` | read | Detects unbound parameters, commands, and reporters in the model's code and infers widget types and bounds; for a model built from a concept chart, also the sliders, monitors and plots Build code made, with the chart's values, that the Interface doesn't have yet. |
| `model.experiments` | read | Lists the model's BehaviorSpace experiments with their settings, commands, metrics and varied variables. |
| `model.outline` | read | Lists the code's declarations and procedures: extensions, includes, globals, breeds, agent variables by owner, procedures and reporters with return types where known. |
| `model.diagnostics` | read | Reports the code's compile errors: NetLogo's, from its compiler when an engine is available, and Logos's parser's; and warnings for code that compiles but is likely a mistake, each saying how to fix it. Check it after every change to the code, and fix the warnings too. |
| `model.try_run` | run | Tries the model in a world of its own on the native engine, from the code as it is now: runs setup, go a number of times and each other button once, then reads the monitors and the reporters given, and says which step failed with NetLogo's message. The model's own world and run don't change. Use it after changing the code or building it from the flowchart, before saying the change works. |
| `model.check_target` | run | Checks whether the model reproduces a published result: give the target in words with its source, and the checks that say it in numbers (reporters read at given steps, with the values, range or trend the paper gives: a figure's pattern, a table's numbers, a deterministic model's exact states). Runs the model in a world of its own on the native engine, as model.try_run does, and reports whether it matches or the first difference. Use it whenever you write or change a model to replicate a result, and report the match or the difference: code that runs isn't a replication until it passes. |
| `model.references` | read | Finds where a procedure, global, breed or agent variable is defined and used in the code and its include files. |
| `secrets.state` | read | Lists the secret names the project declares, required or optional, and whether each is set. Values are never returned. |
| `settings.ai` | read | Reports the AI and GABM switches and the configured providers, chat models and decision APIs, with whether each key is set. Keys are never returned. |
| `activity.read` | read | Lists recent writes and refusals by every actor (user, assistant, notebook, clients), newest last. |
| `model.set_code` | edit | Replaces the model's whole code (the Code tab). The running model gets it on Apply. Mind NetLogo's contexts: only the observer may ask all patches or all turtles (a turtle asks patch-here or neighbors); the observer reads an agent's variable with of (mean [ x ] of homesteads) and an agent's reporter with with or of (count homesteads with [ broke? ]); the patches and the observer (globals) are NetLogo's own, never breeds. Then check the change with model.diagnostics and try it with model.try_run before saying it works. |
| `model.replace_in_code` | edit | Replaces a piece of the code that occurs exactly once with new text. Then check the change with model.diagnostics and try it with model.try_run before saying it works. |
| `model.set_procedure` | edit | Replaces a procedure in the code with new text, or adds it at the end of the code if there is none with that name. Mind NetLogo's contexts: only the observer may ask all patches or all turtles (a turtle asks patch-here or neighbors); the observer reads an agent's variable with of (mean [ x ] of homesteads) and an agent's reporter with with or of (count homesteads with [ broke? ]); the patches and the observer (globals) are NetLogo's own, never breeds. Then check the change with model.diagnostics and try it with model.try_run before saying it works. |
| `model.set_info` | edit | Replaces the model's Info tab (Markdown). |
| `model.add_widget` | edit | Adds a widget to the Interface tab with NetLogo's default settings for its kind. |
| `model.set_widget_attribute` | edit | Sets one attribute of a widget, as NetLogo writes it in the model file. |
| `model.delete_widget` | edit | Deletes a widget from the Interface tab. |
| `experiment.set_attribute` | edit | Sets one attribute of a BehaviorSpace experiment, as NetLogo writes it (repetitions, run order, name, ...). |
| `experiment.set_text` | edit | Sets the text of one part of a BehaviorSpace experiment: its setup or go commands, a condition, or another part that holds text. |
| `experiment.set_metrics` | edit | Replaces a BehaviorSpace experiment's metrics with a list of reporters. |
| `experiment.set_values` | edit | Sets the values a BehaviorSpace experiment tries for a variable, as a list; adds the variable if the experiment doesn't vary it yet. |
| `experiment.set_stepped` | edit | Sets a variable of a BehaviorSpace experiment to a stepped range, [first step last]; adds the variable if needed. |
| `experiment.remove_variable` | edit | Stops a BehaviorSpace experiment from varying a variable. |
| `experiment.duplicate` | edit | Copies a BehaviorSpace experiment under a new name, right after it. |
| `experiment.delete` | edit | Deletes a BehaviorSpace experiment from the model. |
| `model.view_hints` | read | Lists the 3D view's legend and label hints in the model's code (the `; @view3d*` comment lines): what each class of a patch variable is called and how it is drawn, which variables hold the river and canals, named places, counts, the sentence under the title, shown settings, names for cases, and the recorded run. `hints` are numbered from 0 within each kind; `leftover` are lines the view does not understand; `included` are hints read from the `.nls` files the model includes (with their file; edits never change those files). Also the `off` hint (no 3D picture of the patches), the `network` hint (the network drawn as floors or lifted) and its `floor` labels, and the conversation hints: `points` (a bubble for each turn, from reporters that report one list entry per turn), `marker` (a named place) and `measure` (the number the model measured for each turn). |
| `model.add_view_hint` | edit | Adds a legend or label hint to the 3D view (a `; @view3d*` comment line in the model's code), such as the name of a class of a patch variable, a place label, a count, a name for a case, or a shown setting. Only these comment lines change: the model's own code and results never do. A reporter (the river's, a count's) may only read the model. A hint of a kind a model has once (the look, the water, the river, its name, the about sentence, the recorded run) sets it; a class for a variable and value already named replaces that one. See model.view_hints for what is there. |
| `model.replace_view_hint` | edit | Replaces one legend or label hint of the 3D view with another of the same kind (see model.view_hints for the kinds and numbers). Only the view's comment lines change. |
| `model.remove_view_hint` | edit | Removes one legend or label hint of the 3D view (see model.view_hints for the kinds and numbers). Only the view's comment lines change. |
| `model.view_hover` | read | Lists the rows of the hover and tap cards in the model's code (the `; @view-hover <agents> <reporter> "<label>" ["<note>"] [decimals=<n>]` comment lines): for turtles, links or a breed, a value shown on a card when the pointer rests on one. `rows` are numbered from 0 in the order of the lines; `leftover` are lines that are not understood, with what is wrong. Patch rows are read but no card is drawn for them yet. |
| `model.add_view_hover` | edit | Adds a row to the hover and tap cards (a `; @view-hover ...` comment line in the model's code): which agents (`turtles`, `links` or a breed's plural name), the variable or read-only reporter to show, its label, and optionally a note and digits after the point. Only these comment lines change: the model's own code and results never do. See model.view_hover for what is there. |
| `model.remove_view_hover` | edit | Removes one row of the hover and tap cards (see model.view_hover for the numbers). Only the hover comment lines change. |
| `llm_bridge.add` | edit | Adds the Logos LLM bridge to the model: writes logos-llm.nls, logos_llm.py and logos-llm.toml next to it, lists them in logos.toml, and adds the bridge to the code's extensions and __includes. |
| `llm_bridge.settings` | read | Reads the Logos LLM bridge's settings (logos-llm.toml): providers, agent types with their prompts and responses, messages and decisions, and whether the keys they need are set. |
| `llm_bridge.set_settings` | edit | Writes the Logos LLM bridge's settings (logos-llm.toml), replacing them. Keys are never stored there. |
| `behavior.list_paradigms` | read | List the 8 behavioral decision models and 5 interaction topologies (Part B). |
| `behavior.read` | read | Read the project's behavior module settings (behavior.toml) and model wiring. |
| `behavior.apply` | edit | Apply behavior module settings: write behavior.toml & behavior.nls and wire <model>.nlogox. |
| `behavior.tournament` | edit | Configure a multi-decision-model tournament BehaviorSpace experiment sweeping <breed>-paradigm across selected decision models. |
| `behavior.rename` | edit | Rename the agent behavior and ecology libraries' names in a model made before they described what they are (logos-action, logos-epsilon, logos-wind-erosion): in its code, Interface, experiments, <model>.experiments.toml and its notebooks, with behavior.toml and behavior.nls, ecology.toml and ecology.nls regenerated, and <model>.renamed.json, the map from old names to new that results saved before are read with. |
| `ecology.list_models` | read | List the ecological process library's process kinds and their models: wind erosion (the WEQ's first steps with Chepil's monthly climatic factor, RWEQ, and four saltation flux laws) and soil quality (Janssen 2010), with each model's reference, inputs, parameters and assumptions. |
| `ecology.read` | read | Read the project's ecological process settings (ecology.toml), where the model calls each process, and the inputs left unmapped. |
| `ecology.apply` | edit | Apply ecological process settings: write ecology.toml and ecology.nls, and add the include, patch variables, parameter sliders and model choosers to <model>.nlogox. |
| `ecology.tournament` | edit | Configure a BehaviorSpace experiment that runs each of a process's models (<process>-model) once per replicate from matched seeds, to compare them. |
| `fire_spread.list` | read | Describe the fire-spread library: the FBP system's surface rates of spread with slope and wind and minimum-travel-time arrival times, with its references, fuel types, inputs, commands, outputs and limits. |
| `fire_spread.read` | read | Read whether the model has fire-spread.nls beside it and includes it. |
| `fire_spread.apply` | edit | Add the fire-spread library to a model: write fire-spread.nls beside it and add it to the model's __includes. The file declares its own globals and patch variables (all named fire-spread-...); the model sets the terrain, fuel and weather and calls fire-spread-setup, fire-spread-ignite and fire-spread-solve. |
| `noise_color.list` | read | Describe the noise-color library: detrended fluctuation analysis (Peng et al. 1994) as plain NetLogo reporters, with its references, the exponent each noise color gives, its reporters, method and limits. |
| `noise_color.read` | read | Read whether the model has noise-color.nls beside it and includes it. |
| `noise_color.apply` | edit | Add the noise-color library to a model: write noise-color.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls dfa-alpha, dfa-summary and the other dfa- reporters. |
| `resilience_indicators.list` | read | Describe the resilience-indicators library: early-warning signals of tipping points (rolling and expanding windows, univariate and multivariate) as plain NetLogo reporters, with its references, indicators, reporters, method and limits. |
| `resilience_indicators.read` | read | Read whether the model has resilience-indicators.nls beside it and includes it. |
| `resilience_indicators.apply` | edit | Add the resilience-indicators library to a model: write resilience-indicators.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls ews-rolling-tau, ews-expanding-warnings and the other ews- reporters. |
| `quantwealth.list` | read | Describe the QuantWealth library: a grave-wealth index (Nørtoft 2022, 2025; Nørtoft and Rohrlach 2026) as plain NetLogo reporters over a grave table and a type dictionary, with its references, columns, reporters, method, the choices that differ from the authors' scripts, and limits. |
| `quantwealth.read` | read | Read whether the model has quantwealth.nls beside it and includes it. |
| `quantwealth.apply` | edit | Add the QuantWealth library to a model: write quantwealth.nls beside it and add it to the model's __includes. It adds no variables or widgets (it declares the csv extension); the model calls qw-read-table, qw-graves, qw-level-a, qw-level-b and the other qw- reporters. |
| `economics.list` | read | Describe the economics paradigms library: five independent groups of NetLogo reporters (strategic reporting with detection risk, directed cross-breed ties, true and reported payoffs, credit-chain bankruptcy after Battiston et al. 2007, collateral-constrained borrowing after Kiyotaki and Moore 1997 with Arslan et al. 2016's capital-adequacy rule), with references, reporters, method and limits. |
| `economics.read` | read | Read whether the model has economics-paradigms.nls beside it and includes it. |
| `economics.apply` | edit | Add the economics paradigms library to a model: write economics-paradigms.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls the ecp- reporters of the groups it wants. |
| `memetics.list` | read | Describe the memetics library: cultural-transmission update rules (neutral copying, transmission biases, Axelrod dissemination, the naming game, bounded confidence) as plain NetLogo reporters, with their references, rules, random draws, published targets and limits. |
| `memetics.read` | read | Read whether the model has memetics.nls beside it and includes it. |
| `memetics.apply` | edit | Add the memetics library to a model: write memetics.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls the meme- reporters (meme-wf-step, meme-bias-choose, meme-axelrod-step, meme-ng-step-mixed, meme-deffuant-step and the others). |
| `equation.list` | read | List the equations that can be put in a model's code, by subject and topic, with each one's kind (patch-layer, reporter or page-only), check status, evidence and source: the landscape equations (slope, hillshade, flow accumulation, cost distance, wetness index, hillslope diffusion, walking time, wind erosion) with their inputs, result and arguments; the library reporters with their arguments, what they report and how to call them; the page-only ones with their code; and the equations that cannot be put in code yet, with the reason. |
| `equation.read` | read | Read which equations the model's code already has, whether its patch variables and the library files they need are there, and the files beside the model. |
| `equation.preview` | read | Show what putting an equation in the model's code would change, without changing anything: for a landscape (patch-layer) equation the include, the result's patch variable, the update procedure and an optional call in setup; for a reporter equation the include and the call to use. |
| `equation.apply` | edit | Put an equation in the model's code as plain NetLogo, as one undo step. A landscape (patch-layer) equation: copy the library file beside the model, add its include, declare the result's patch variable and add one update procedure (optionally called at the end of setup). A reporter equation: copy its library file beside the model and add the include; the model calls the reporter where it needs the number (callTemplate). Page-only equations cannot be applied. |
| `workspace.command` | run | Runs NetLogo commands in the model's interactive workspace, as the Command Center does (for example setup). |
| `workspace.run` | run | Runs the model like a forever button for a number of iterations or until a reporter is true, and waits for the end. |
| `workspace.observe` | read | Reports the values of NetLogo reporters in the model's interactive workspace without changing the run. A session that may only read can use the model's variables and breeds and the NetLogo reporters that only read, but not the model's procedures or extensions. |
| `workspace.snapshot` | read | Returns the view as NetLogo draws it, as a PNG. |
| `workspace.apply` | run | Installs the model's current code in its running workspace, as NetLogo's Check button does; a dry run reports what the model would lose. |
| `experiment.start` | experiment | Starts a BehaviorSpace experiment on parallel workspaces, or resumes its newest results; results go to the project's results folder. |
| `experiment.progress` | read | Reports a started experiment's state and how many runs are done, failed and left. |
| `experiment.stop` | experiment | Stops a started experiment: no new runs start, and runs in progress stop after their current step. It can be resumed. |
| `experiment.results` | read | Lists the model's experiment results folders, oldest first, with run counts and the Parquet and table files. |
| `experiment.run` | read | Reads one finished run of an experiment: its run record (engine, files and their hashes, seed, parameters, how it ended) and its measurements. |
| `experiment.export_replies` | edit | Writes the language model replies recorded in a results folder to one file with what a replay needs: the model's and input files' SHA-256, each run's seed and measurements, and every call, which holds no keys; the file is also an RO-Crate with the license and authors given. |
| `experiment.import_replies` | edit | Checks that the model and input files are the ones a file of replies was recorded with, saying what differs if not, and writes a results folder from it that replays with no keys or network. |
| `experiment.calibrate` | experiment | Starts a calibration (ABC-SMC, NSGA-II, Gaussian-process expected improvement, simulated annealing, differential evolution, IPOP-CMA-ES with a local search polish, or Morris screening followed by a fit) of an experiment's parameters against observed values, or continues one: each call that continues reads the wave that finished and begins the next. |
| `experiment.calibration` | read | Reads a saved calibration (its spec, every wave and its result), or lists the model's calibrations with their method, waves done and best distance. |
| `analysis.morans_i` | read | Moran's I (Moran 1950; Cliff and Ord 1981), the spatial autocorrelation of one value per patch on a grid, with rook or queen neighbors and optional wrapping. |
| `analysis.ripley` | read | Ripley's K and L (translation edge correction; Ohser and Stoyan 1981) of a point pattern in a rectangular window, at each radius given. |
| `analysis.inequality` | read | The Gini coefficient, Lorenz curve and Theil's T index of a list of non-negative values, and with groups Theil's T split into between and within groups. |
| `analysis.aoristic` | read | Aoristic sums (Ratcliffe 2000; Crema 2012): each site's one unit of probability spread uniformly over its date range and added up in each time bin. |
| `analysis.power_spectrum` | read | The log-log slope of a time series' periodogram (Priestley 1981), which says its noise colour: white about 0, pink about -1, brown about -2. |
| `analysis.dfa` | read | Detrended fluctuation analysis (DFA-1) of a time series: its scaling exponent alpha, another measure of noise colour. |
| `analysis.brainerd_robinson` | read | The Brainerd-Robinson similarity coefficient (Brainerd 1951; Robinson 1951) between every pair of assemblages, from their artifact-type counts. |
| `analysis.paired_comparison` | read | Compares two parameter settings run with common random numbers (the same seeds): the paired differences first minus second, their mean and a 95% t-interval for it. |
| `analysis.brainerd_robinson_network` | read | The network of assemblages joined by Brainerd-Robinson similarity (Peeples and Roberts 2013): ties at or above a threshold, or every pair weighted by its coefficient, with each assemblage's degree, strength and connected component. |
| `analysis.sum_calibration` | read | Calibrates radiocarbon dates on a calibration curve you supply (Stuiver and Reimer 1993; Bronk Ramsey 2009) and adds up their probabilities: the summed probability distribution used as a proxy for activity through time. |
| `flow.read` | read | Reads the model's flowchart: agent types and variables, parameters, procedures with the agents they run as, what each calls, reads, writes, creates and removes, the order of steps in setup and go, outputs, data files, decision rules and analyses, and the ODD process overview built from it. A model can have several concept charts (an annual one beside a monthly one, say): the result lists them, and "chart" picks one by name; the main chart, which Build code builds from, if left out. |
| `flow.add` | edit | Adds agent types, variables, parameters (as widgets), procedures and steps to the model, as the Flowchart's Add does: it only inserts lines, places a new procedure near the procedures for the same agents, and wraps a step in ask when the caller runs as other agents. A last step goes before the caller's tick. A step with "when" (a reporter or condition, such as a decision's reporter) runs only where it holds: {"add": "call", "from": "proc:GO", "to": "proc:ABANDON-LAND", "when": "debt-too-high?"} gives ask homesteads [ if debt-too-high? [ abandon-land ] ]. Where Build code left a line marked "; TODO (fill in):" for a step, fill that line with flow.fill instead, so the step is where the chart puts it. Then check the change with model.diagnostics and try it with model.try_run before saying it works. |
| `flow.fill` | edit | Fills in lines of the model's code marked "; TODO (fill in):", which building code from a concept chart leaves where the chart doesn't say enough: each fill replaces one marked line with statements (a comment with the line's text is kept above them). Nothing else in the code can change, so what the chart determined stays as it is. Then check the fills with model.diagnostics and try them with model.try_run before saying they work. |
| `flow.concept` | edit | Changes one of the model's concept charts (the Flowchart; "chart" names it, the main chart if left out; with "create": true a chart the model doesn't have yet is made first, blank or a copy of "copyOf", such as an annual chart beside a monthly one) with the edits its canvas makes: adds, changes and removes blocks and edges, marks sliders and random variation, sets the chart's settings or lays it out again, all or none. In the app the edits wait on the canvas for the user to approve or dismiss, unless the user's settings make them at once; the result says which wait, and later calls say what the user decided. It never changes the model's code: flow.build does, and flow.add runs a step from go, setup or another procedure of the code (a call, which a chart edit can't make). Use what the model has: every chart has the patches (agent:PATCHES) and globals (agent:OBSERVER), and the breeds in the code or planned with Add are agent:<NAME>; give a block to one of them as its owner instead of adding an agent type for it, and name a state after a variable its owner already has to use that variable (flow.read lists them). |
| `flow.build` | edit | Builds as much working code as the model's main concept chart determines (only the main chart builds; another chart, such as an annual summary beside a monthly chart, is refused), as the Flowchart's Build code does: breeds, variables, globals, procedures, decisions, setup and go, inserting lines only, as one model edit the user can undo. Concept blocks are bound to the code built from them; the sliders, monitors and plots it makes wait in the Interface's drawer; what the chart doesn't determine is marked "; TODO (fill in):" for flow.fill. Then check the change with model.diagnostics and try it with model.try_run before saying it works. |
| `analysis.catalog` | read | Lists the 16 discipline-categorized scientific notebook analysis templates and their slot schemas. |
| `notebook.generate` | edit | Generates runnable Python or R notebook cells for a list of discipline-categorized analysis items. |
| `notebook.read` | read | Reads a Jupyter notebook (.ipynb) in the project: its kernel, cells and cell outputs. |
| `notebook.add_cell` | edit | Adds a code or markdown cell to a notebook (.ipynb), creating the notebook if needed. |
| `notebook.set_cell` | edit | Replaces the source of one cell in a notebook (.ipynb). |
| `notebook.move_cell` | edit | Moves a cell to another position in a notebook (.ipynb). |
| `notebook.delete_cell` | edit | Deletes a cell from a notebook (.ipynb). |
| `notebook.run_cell` | run | Runs one cell or all code cells of a notebook (.ipynb) on its kernel, saves the outputs in the notebook, and returns them. |
| `notebook.restart` | run | Restarts a notebook's kernel, clearing its in-memory state. |
| `analysis.surrogate` | read | Fits a Gaussian-process surrogate of a metric's final values to an experiment's runs: length scales per parameter, replicate noise, leave-one-out R², and predictions with uncertainty at given parameter values. |
| `data.list` | read | Lists the files in the data locations the user granted (logos.toml [data.access]), with size, kind, modified time and whether data.read can read each. Excluded files are not listed. |
| `data.read` | read | Reads a file under the data locations the user granted: text and documents by offset and length, a PDF by pages, a spreadsheet by sheet and rows, a table as its schema, rows and row count, an image as an image, a geospatial file as a description. Each result says what it did not return. Paths outside the grants are refused. |
| `data.describe` | read | Summarizes a table or spreadsheet under the granted data locations: each column's type, missing values, distinct values, and minimum, maximum, mean and standard deviation or most common values, from at most 100,000 rows. |
| `data.derived` | read | Lists the project's derived data recipes (logos.toml [[derived]]): each small file Logos makes from a source file, the recipe, whether the file is up to date with its recipe and source, and the citation its sidecar gives. Returns no data values. |
| `data.derive` | edit | Makes the project's derived data files that are out of date (or one, or all with force): each a small CSV computed in Rust from a source file by a recipe in logos.toml (group rows by month, year and columns; take sums, means, counts, minimums, maximums or period totals), with a sidecar citing the source and recording the recipe and the source's fingerprint. With a recipe, adds it to logos.toml first. For the assistant and every client, sources must be under the data grants. Returns columns and row counts, not values. |
| `build.features` | read | Lists the optional features this build of Logos was compiled with. |
| `publish.describe` | read | The description of the model that a publishing package's metadata files (codemeta.json, CITATION.cff, .zenodo.json, the RO-Crate) are written from: [publication] and [[authors]] in logos.toml with the model's tool and extensions, and which fields are still missing. |
| `publish.package` | edit, network | Packages the model with its evidence for publishing: its files, inputs, ODD and Info tab, the chosen results with their recorded replies, an RO-Crate of the runs (Process Run Crate) and every file's SHA-256, with codemeta.json, CITATION.cff, .zenodo.json and LICENSE from one description; in CoMSES's layout, as an RO-Crate, or both. Uploads nothing unless the user confirms a push of the git repository to a new private GitHub repository with their own gh login; publishing is the user's own step. |

### `capabilities.list`

Lists every capability with its categories and the JSON Schemas of its parameters and result.

Categories: read.

Parameters:

- none

Result: list of Info

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "No parameters.",
    "title": "NoParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Category": {
        "description": "What a capability does, for the approval policy. A capability may\nhave more than one.",
        "oneOf": [
          {
            "const": "read",
            "description": "Reads the project or the model; changes nothing.",
            "type": "string"
          },
          {
            "const": "edit",
            "description": "Changes a file in the project.",
            "type": "string"
          },
          {
            "const": "run",
            "description": "Runs model code in a workspace.",
            "type": "string"
          },
          {
            "const": "experiment",
            "description": "Starts runs on experiment workers.",
            "type": "string"
          },
          {
            "const": "spend",
            "description": "Can cost money through a provider.",
            "type": "string"
          },
          {
            "const": "network",
            "description": "Can reach a host outside the machine.",
            "type": "string"
          }
        ]
      },
      "Info": {
        "description": "A capability as clients see it: the row of the table.",
        "properties": {
          "categories": {
            "items": {
              "$ref": "#/$defs/Category"
            },
            "type": "array"
          },
          "description": {
            "type": "string"
          },
          "name": {
            "type": "string"
          },
          "params": {
            "description": "JSON Schema of the parameters (an object)."
          },
          "result": {
            "description": "JSON Schema of the result."
          }
        },
        "required": [
          "name",
          "description",
          "categories",
          "params",
          "result"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "items": {
      "$ref": "#/$defs/Info"
    },
    "title": "Array_of_Info",
    "type": "array"
  }
}
```

</details>

### `project.open`

Chooses the model this session works on: a .nlogox file, or a folder with a logos.toml or a single .nlogox.

Categories: read.

Parameters:

- `path` (string): A `.nlogox` file, or a folder with a `logos.toml` or exactly one `.nlogox`.

Result: Opened

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "What to open.",
    "properties": {
      "path": {
        "description": "A `.nlogox` file, or a folder with a `logos.toml` or exactly one `.nlogox`.",
        "type": "string"
      }
    },
    "required": [
      "path"
    ],
    "title": "OpenParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "model": {
        "description": "The model's full path.",
        "type": "string"
      },
      "project": {
        "description": "Whether the folder is a Logos project (has a `logos.toml`).",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "project"
    ],
    "title": "Opened",
    "type": "object"
  }
}
```

</details>

### `project.info`

Describes the model's project from logos.toml: engine, files with their roles, Python settings.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: ProjectSummary

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "FileSummary": {
        "properties": {
          "description": {
            "type": [
              "string",
              "null"
            ]
          },
          "dictionary": {
            "type": [
              "string",
              "null"
            ]
          },
          "language": {
            "type": [
              "string",
              "null"
            ]
          },
          "path": {
            "description": "Relative to the project folder, with `/` separators.",
            "type": "string"
          },
          "role": {
            "description": "`input`, `output`, `code` or `config`.",
            "type": "string"
          }
        },
        "required": [
          "path",
          "role"
        ],
        "type": "object"
      },
      "PythonSummary": {
        "properties": {
          "interpreter": {
            "type": [
              "string",
              "null"
            ]
          },
          "requirements": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "dir": {
        "description": "The project folder.",
        "type": "string"
      },
      "engine": {
        "description": "The engine the project was last run on, for example `netlogo-7.0.4`.",
        "type": [
          "string",
          "null"
        ]
      },
      "files": {
        "items": {
          "$ref": "#/$defs/FileSummary"
        },
        "type": "array"
      },
      "model": {
        "description": "The model file, relative to the folder.",
        "type": "string"
      },
      "project": {
        "description": "Whether the folder has a `logos.toml`; without one the other fields are empty.",
        "type": "boolean"
      },
      "python": {
        "anyOf": [
          {
            "$ref": "#/$defs/PythonSummary"
          },
          {
            "type": "null"
          }
        ]
      }
    },
    "required": [
      "dir",
      "model",
      "project",
      "files"
    ],
    "title": "ProjectSummary",
    "type": "object"
  }
}
```

</details>

### `project.check`

Runs logos check on the model's project: input files, output folders, data dictionaries, Python and its packages, secrets, the engine.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: list of Finding

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Finding": {
        "properties": {
          "message": {
            "type": "string"
          },
          "severity": {
            "description": "`ok`, `warning` or `error`.",
            "type": "string"
          },
          "subject": {
            "description": "What was checked: `model`, `file data/map.txt`, `python`, `secret ANTHROPIC_API_KEY`.",
            "type": "string"
          }
        },
        "required": [
          "severity",
          "subject",
          "message"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "items": {
      "$ref": "#/$defs/Finding"
    },
    "title": "Array_of_Finding",
    "type": "array"
  }
}
```

</details>

### `model.code`

Reads the model's code (the Code tab), with the include files it names.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Code

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "code": {
        "description": "The code section, as NetLogo's Code tab shows it.",
        "type": "string"
      },
      "includes": {
        "description": "The files named in `__includes`, as written.",
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "required": [
      "code",
      "includes"
    ],
    "title": "Code",
    "type": "object"
  }
}
```

</details>

### `model.info`

Reads the model's Info tab (Markdown).

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: InfoText

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "info": {
        "description": "The Info tab's Markdown.",
        "type": "string"
      }
    },
    "required": [
      "info"
    ],
    "title": "InfoText",
    "type": "object"
  }
}
```

</details>

### `model.export_nlogox`

Exports the model as a `.nlogox` file for NetLogo, with the files it needs next to it (such as `logos-time.nls`) and a report of native-only features that were translated or disabled.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Exported

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ExportReport": {
        "description": "What the export did to the model, so the person knows what NetLogo will and will not run.",
        "properties": {
          "carriedFeatures": {
            "default": [],
            "description": "Features carried as they are: as files beside the model, as comments NetLogo ignores, or\nin the Logos block at the end of the code.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "compile": {
            "default": "",
            "description": "Whether NetLogo compiled the export: \"not compiled\" when it wasn't tried.",
            "type": "string"
          },
          "compileErrors": {
            "default": [],
            "description": "The errors NetLogo found when it compiled the export.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "disabledFeatures": {
            "description": "Features NetLogo can't run, whose code is held in `@logos:disabled` comments with a\nstand-in NetLogo runs; opening the export in Logos puts it back.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "features": {
            "default": [],
            "description": "The ids of the Logos features the model uses (the feature table's rows), which the\nLogos block lists too.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "summary": {
            "description": "One sentence for the person.",
            "type": "string"
          },
          "translatedFeatures": {
            "description": "Native-only features replaced by NetLogo code: continuous time (events and state\ninterrupts), through the `logos-time.nls` given in `files`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          }
        },
        "required": [
          "disabledFeatures",
          "translatedFeatures",
          "summary"
        ],
        "type": "object"
      },
      "ExportedFile": {
        "description": "A file the exported model needs in its folder.",
        "properties": {
          "name": {
            "description": "The file's name as the model's `__includes` gives it, relative to the `.nlogox`.",
            "type": "string"
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "text"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "copies": {
        "default": [],
        "description": "The model's data files and notices (`data/...`, `ATTRIBUTION.md`, `PROVENANCE.md`), relative to its folder: copied as\nthey are beside the export when it is written to another folder. `logos.toml` is not here: it travels in the block.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "files": {
        "description": "The files to save next to it, such as `logos-time.nls`.",
        "items": {
          "$ref": "#/$defs/ExportedFile"
        },
        "type": "array"
      },
      "nlogox": {
        "description": "The model as a `.nlogox` file NetLogo 7 opens.",
        "type": "string"
      },
      "report": {
        "$ref": "#/$defs/ExportReport"
      }
    },
    "required": [
      "nlogox",
      "files",
      "report"
    ],
    "title": "Exported",
    "type": "object"
  }
}
```

</details>

### `model.widgets`

Lists the Interface tab's widgets with their kind, position, size and settings, in file order.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: list of Widget

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "AgentKind": {
        "enum": [
          "Observer",
          "Turtle",
          "Patch",
          "Link"
        ],
        "type": "string"
      },
      "Choice": {
        "properties": {
          "code": {
            "description": "The value as NetLogo code, ready to put after `set <variable>`: strings are quoted.",
            "type": "string"
          },
          "kind": {
            "description": "`string`, `double`, `boolean` or `list`.",
            "type": "string"
          },
          "label": {
            "description": "The value as the chooser shows it.",
            "type": "string"
          }
        },
        "required": [
          "kind",
          "code",
          "label"
        ],
        "type": "object"
      },
      "Pen": {
        "properties": {
          "color": {
            "description": "NetLogo stores colors as Java ARGB integers.",
            "format": "int32",
            "type": "integer"
          },
          "display": {
            "type": "string"
          },
          "interval": {
            "format": "double",
            "type": "number"
          },
          "legend": {
            "type": "boolean"
          },
          "mode": {
            "description": "0 line, 1 bar, 2 point.",
            "format": "int32",
            "type": "integer"
          },
          "setup": {
            "type": "string"
          },
          "update": {
            "type": "string"
          }
        },
        "required": [
          "display",
          "interval",
          "mode",
          "color",
          "legend",
          "setup",
          "update"
        ],
        "type": "object"
      },
      "Widget": {
        "description": "One widget, with its index in the `<widgets>` section.",
        "properties": {
          "color": {
            "description": "The color of a slider, switch, chooser or input box (a `; @widget-color` line in the\ncode), as [`crate::colors::normalize`] writes it: a NetLogo color name, a NetLogo color\nnumber, or `#rrggbb`.",
            "type": [
              "string",
              "null"
            ]
          },
          "data": {
            "$ref": "#/$defs/WidgetData"
          },
          "display": {
            "description": "The label NetLogo shows, when the file sets one.",
            "type": [
              "string",
              "null"
            ]
          },
          "element": {
            "description": "The element name as written (`slider`, `view`, ...).",
            "type": "string"
          },
          "height": {
            "format": "int32",
            "type": "integer"
          },
          "index": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "label": {
            "description": "The label of a slider or chooser that only Logos shows (a `; @widget-label` line in the\ncode); NetLogo shows the variable's name.",
            "type": [
              "string",
              "null"
            ]
          },
          "oldSize": {
            "description": "`sizeVersion=\"0\"`: a widget converted from a model saved before NetLogo 6.4 that keeps\nits old size.",
            "type": "boolean"
          },
          "problems": {
            "description": "Attributes that were missing or unreadable, with the value used instead.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "width": {
            "format": "int32",
            "type": "integer"
          },
          "x": {
            "format": "int32",
            "type": "integer"
          },
          "y": {
            "format": "int32",
            "type": "integer"
          }
        },
        "required": [
          "index",
          "element",
          "x",
          "y",
          "width",
          "height",
          "oldSize",
          "data",
          "problems"
        ],
        "type": "object"
      },
      "WidgetData": {
        "oneOf": [
          {
            "properties": {
              "fontSize": {
                "format": "int32",
                "type": "integer"
              },
              "frameRate": {
                "format": "double",
                "type": "number"
              },
              "kind": {
                "const": "view",
                "type": "string"
              },
              "maxPxcor": {
                "format": "int32",
                "type": "integer"
              },
              "maxPycor": {
                "format": "int32",
                "type": "integer"
              },
              "minPxcor": {
                "format": "int32",
                "type": "integer"
              },
              "minPycor": {
                "format": "int32",
                "type": "integer"
              },
              "patchSize": {
                "format": "double",
                "type": "number"
              },
              "showTickCounter": {
                "type": "boolean"
              },
              "tickCounterLabel": {
                "type": [
                  "string",
                  "null"
                ]
              },
              "updateMode": {
                "description": "0 continuous, 1 on ticks.",
                "format": "int32",
                "type": "integer"
              },
              "wrapX": {
                "type": "boolean"
              },
              "wrapY": {
                "type": "boolean"
              }
            },
            "required": [
              "kind",
              "minPxcor",
              "maxPxcor",
              "minPycor",
              "maxPycor",
              "patchSize",
              "wrapX",
              "wrapY",
              "fontSize",
              "updateMode",
              "showTickCounter",
              "frameRate"
            ],
            "type": "object"
          },
          {
            "properties": {
              "actionKey": {
                "maxLength": 1,
                "minLength": 1,
                "type": [
                  "string",
                  "null"
                ]
              },
              "agentKind": {
                "$ref": "#/$defs/AgentKind"
              },
              "disableUntilTicks": {
                "type": "boolean"
              },
              "forever": {
                "type": "boolean"
              },
              "kind": {
                "const": "button",
                "type": "string"
              },
              "source": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "source",
              "forever",
              "agentKind",
              "disableUntilTicks"
            ],
            "type": "object"
          },
          {
            "properties": {
              "kind": {
                "const": "slider",
                "type": "string"
              },
              "max": {
                "type": "string"
              },
              "min": {
                "description": "Minimum, maximum and step are reporters in NetLogo, kept as written.",
                "type": "string"
              },
              "step": {
                "type": "string"
              },
              "units": {
                "type": [
                  "string",
                  "null"
                ]
              },
              "value": {
                "format": "double",
                "type": "number"
              },
              "variable": {
                "type": "string"
              },
              "vertical": {
                "type": "boolean"
              }
            },
            "required": [
              "kind",
              "variable",
              "min",
              "max",
              "step",
              "value",
              "vertical"
            ],
            "type": "object"
          },
          {
            "properties": {
              "kind": {
                "const": "switch",
                "type": "string"
              },
              "on": {
                "type": "boolean"
              },
              "variable": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "on"
            ],
            "type": "object"
          },
          {
            "properties": {
              "choices": {
                "items": {
                  "$ref": "#/$defs/Choice"
                },
                "type": "array"
              },
              "current": {
                "format": "uint",
                "minimum": 0,
                "type": "integer"
              },
              "kind": {
                "const": "chooser",
                "type": "string"
              },
              "variable": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "choices",
              "current"
            ],
            "type": "object"
          },
          {
            "properties": {
              "inputType": {
                "description": "`number`, `color`, `string`, `reporter` or `command`.",
                "type": "string"
              },
              "kind": {
                "const": "input",
                "type": "string"
              },
              "multiline": {
                "type": "boolean"
              },
              "value": {
                "type": "string"
              },
              "variable": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "inputType",
              "value",
              "multiline"
            ],
            "type": "object"
          },
          {
            "properties": {
              "fontSize": {
                "format": "int32",
                "type": "integer"
              },
              "kind": {
                "const": "monitor",
                "type": "string"
              },
              "precision": {
                "format": "int32",
                "type": "integer"
              },
              "source": {
                "type": "string"
              },
              "units": {
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "source",
              "precision",
              "fontSize"
            ],
            "type": "object"
          },
          {
            "properties": {
              "autoPlotX": {
                "type": "boolean"
              },
              "autoPlotY": {
                "type": "boolean"
              },
              "kind": {
                "const": "plot",
                "type": "string"
              },
              "legend": {
                "type": "boolean"
              },
              "pens": {
                "items": {
                  "$ref": "#/$defs/Pen"
                },
                "type": "array"
              },
              "setup": {
                "type": "string"
              },
              "update": {
                "type": "string"
              },
              "xAxis": {
                "type": [
                  "string",
                  "null"
                ]
              },
              "xMax": {
                "format": "double",
                "type": "number"
              },
              "xMin": {
                "format": "double",
                "type": "number"
              },
              "yAxis": {
                "type": [
                  "string",
                  "null"
                ]
              },
              "yMax": {
                "format": "double",
                "type": "number"
              },
              "yMin": {
                "format": "double",
                "type": "number"
              }
            },
            "required": [
              "kind",
              "xMin",
              "xMax",
              "yMin",
              "yMax",
              "autoPlotX",
              "autoPlotY",
              "legend",
              "setup",
              "update",
              "pens"
            ],
            "type": "object"
          },
          {
            "properties": {
              "fontSize": {
                "format": "int32",
                "type": "integer"
              },
              "kind": {
                "const": "output",
                "type": "string"
              }
            },
            "required": [
              "kind",
              "fontSize"
            ],
            "type": "object"
          },
          {
            "properties": {
              "backgroundDark": {
                "format": "int32",
                "type": [
                  "integer",
                  "null"
                ]
              },
              "backgroundLight": {
                "format": "int32",
                "type": [
                  "integer",
                  "null"
                ]
              },
              "fontSize": {
                "format": "int32",
                "type": "integer"
              },
              "kind": {
                "const": "note",
                "type": "string"
              },
              "markdown": {
                "type": "boolean"
              },
              "text": {
                "type": "string"
              },
              "textColorDark": {
                "format": "int32",
                "type": [
                  "integer",
                  "null"
                ]
              },
              "textColorLight": {
                "format": "int32",
                "type": [
                  "integer",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "text",
              "fontSize",
              "markdown"
            ],
            "type": "object"
          },
          {
            "description": "An element NetLogo 7.0.4 doesn't read either (`view3d` and anything newer).",
            "properties": {
              "kind": {
                "const": "unknown",
                "type": "string"
              }
            },
            "required": [
              "kind"
            ],
            "type": "object"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "items": {
      "$ref": "#/$defs/Widget"
    },
    "title": "Array_of_Widget",
    "type": "array"
  }
}
```

</details>

### `widget.infer_unbound`

Detects unbound parameters, commands, and reporters in the model's code and infers widget types and bounds; for a model built from a concept chart, also the sliders, monitors and plots Build code made, with the chart's values, that the Interface doesn't have yet.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: UnboundReport

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "UnboundItem": {
        "description": "An unbound identifier or procedure in the model's code that can be promoted to an\nInterface widget or declared in `globals [...]`.",
        "properties": {
          "choices": {
            "description": "For a chooser: inferred string choices in source order.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "column": {
            "description": "1-based character column of the first occurrence in the code.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "defaultValue": {
            "description": "For a slider: default numeric value.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "display": {
            "description": "For a monitor or plot a concept chart suggests: the widget's label.",
            "type": [
              "string",
              "null"
            ]
          },
          "end": {
            "description": "Byte end offset in the code section.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "forever": {
            "description": "For a button: whether the command calls `tick` and should default to `forever = true`.",
            "type": [
              "boolean",
              "null"
            ]
          },
          "line": {
            "description": "1-based line number of the first occurrence in the code.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "max": {
            "description": "For a slider: maximum bound (e.g. `\"1.0\"` or `\"100\"`).",
            "type": [
              "string",
              "null"
            ]
          },
          "min": {
            "description": "For a slider: minimum bound (e.g. `\"0.0\"` or `\"1\"`).",
            "type": [
              "string",
              "null"
            ]
          },
          "name": {
            "description": "The identifier or procedure name as written in the first occurrence.",
            "type": "string"
          },
          "on": {
            "description": "For a switch: default boolean state.",
            "type": [
              "boolean",
              "null"
            ]
          },
          "reason": {
            "description": "Why this widget kind and range were inferred.",
            "type": "string"
          },
          "role": {
            "description": "`\"parameter\"`, `\"command\"`, or `\"reporter\"`.",
            "type": "string"
          },
          "source": {
            "description": "For a monitor or plot a concept chart suggests: the monitor's reporter, or the command\nthe plot's pen runs each tick.",
            "type": [
              "string",
              "null"
            ]
          },
          "start": {
            "description": "Byte start offset in the code section.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "step": {
            "description": "For a slider: increment step (e.g. `\"0.01\"` or `\"1\"`).",
            "type": [
              "string",
              "null"
            ]
          },
          "widgetKind": {
            "description": "Inferred widget kind: `\"slider\"`, `\"switch\"`, `\"chooser\"`, `\"input\"`, `\"button\"`, or `\"monitor\"`.",
            "type": "string"
          },
          "xAxis": {
            "description": "For a plot a concept chart suggests: the axis labels.",
            "type": [
              "string",
              "null"
            ]
          },
          "yAxis": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "name",
          "role",
          "widgetKind",
          "reason",
          "line",
          "column",
          "start",
          "end"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "Result of `widget.infer_unbound` for a model.",
    "properties": {
      "chart": {
        "default": [],
        "description": "Monitors and plots that the model's concept chart suggests and the model doesn't have\nyet; role `\"output\"`.",
        "items": {
          "$ref": "#/$defs/UnboundItem"
        },
        "type": "array"
      },
      "commands": {
        "items": {
          "$ref": "#/$defs/UnboundItem"
        },
        "type": "array"
      },
      "parameters": {
        "items": {
          "$ref": "#/$defs/UnboundItem"
        },
        "type": "array"
      },
      "reporters": {
        "items": {
          "$ref": "#/$defs/UnboundItem"
        },
        "type": "array"
      }
    },
    "required": [
      "parameters",
      "commands",
      "reporters"
    ],
    "title": "UnboundReport",
    "type": "object"
  }
}
```

</details>

### `model.experiments`

Lists the model's BehaviorSpace experiments with their settings, commands, metrics and varied variables.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: list of Experiment

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Experiment": {
        "properties": {
          "attributes": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "The experiment element's attributes as written (repetitions, run order, ...).",
            "type": "object"
          },
          "index": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "name": {
            "type": [
              "string",
              "null"
            ]
          },
          "parts": {
            "description": "The elements inside it that hold text (setup, go, metrics, conditions, ...), in order.",
            "items": {
              "$ref": "#/$defs/Part"
            },
            "type": "array"
          },
          "valueSets": {
            "description": "The varied variables.",
            "items": {
              "$ref": "#/$defs/ValueSet"
            },
            "type": "array"
          }
        },
        "required": [
          "index",
          "attributes",
          "parts",
          "valueSets"
        ],
        "type": "object"
      },
      "Part": {
        "properties": {
          "element": {
            "type": "string"
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "element",
          "text"
        ],
        "type": "object"
      },
      "ValueSet": {
        "description": "A value set of an experiment as written in the file.",
        "oneOf": [
          {
            "properties": {
              "kind": {
                "const": "enumerated",
                "type": "string"
              },
              "values": {
                "description": "NetLogo literals, as in the `value` attributes.",
                "items": {
                  "type": "string"
                },
                "type": "array"
              },
              "variable": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "values"
            ],
            "type": "object"
          },
          {
            "properties": {
              "first": {
                "type": "string"
              },
              "kind": {
                "const": "stepped",
                "type": "string"
              },
              "last": {
                "type": "string"
              },
              "step": {
                "type": "string"
              },
              "variable": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "first",
              "step",
              "last"
            ],
            "type": "object"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "items": {
      "$ref": "#/$defs/Experiment"
    },
    "title": "Array_of_Experiment",
    "type": "array"
  }
}
```

</details>

### `model.outline`

Lists the code's declarations and procedures: extensions, includes, globals, breeds, agent variables by owner, procedures and reporters with return types where known.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: list of OutlineEntry

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "OutlineEntry": {
        "description": "One row of a model's outline.",
        "properties": {
          "detail": {
            "description": "A procedure's parameters (`[a b]`) or a breed's singular name.",
            "type": [
              "string",
              "null"
            ]
          },
          "end": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "group": {
            "description": "For an agent variable or a breed, the declaration it is in: `turtles-own`,\n`wolves-own`, `breed`, `directed-link-breed`, ...",
            "type": [
              "string",
              "null"
            ]
          },
          "kind": {
            "description": "`extensions`, `includes`, `globals`, `breed`, `variables`, `procedure` or `reporter`.",
            "type": "string"
          },
          "line": {
            "description": "The line in the code, from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "name": {
            "type": "string"
          },
          "returns": {
            "description": "For a reporter, the type it returns, where that can be told.",
            "type": [
              "string",
              "null"
            ]
          },
          "start": {
            "description": "Byte offsets in the code.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          }
        },
        "required": [
          "name",
          "kind",
          "start",
          "end",
          "line"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "items": {
      "$ref": "#/$defs/OutlineEntry"
    },
    "title": "Array_of_OutlineEntry",
    "type": "array"
  }
}
```

</details>

### `model.diagnostics`

Reports the code's compile errors: NetLogo's, from its compiler when an engine is available, and Logos's parser's; and warnings for code that compiles but is likely a mistake, each saying how to fix it. Check it after every change to the code, and fix the warnings too.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Diagnostics

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Problem": {
        "properties": {
          "column": {
            "description": "From 1, in characters.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "endColumn": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "endLine": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "file": {
            "description": "The include file the problem is in, as NetLogo names it; absent for the model's code.",
            "type": [
              "string",
              "null"
            ]
          },
          "line": {
            "description": "From 1, in the code (or the include file).",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "message": {
            "type": "string"
          },
          "origin": {
            "description": "`netlogo` or `logos`.",
            "type": "string"
          },
          "severity": {
            "description": "`error`, or `warning` for code that runs but is likely a mistake (a breed standing in\nfor NetLogo's own patches or observer), with how to fix it in the message.",
            "type": "string"
          }
        },
        "required": [
          "message",
          "severity",
          "origin",
          "line",
          "column",
          "endLine",
          "endColumn"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "netlogoChecked": {
        "description": "Whether NetLogo's compiler checked the code. Without an engine, only Logos's parser\ndid, and some errors NetLogo would report are missing.",
        "type": "boolean"
      },
      "problems": {
        "items": {
          "$ref": "#/$defs/Problem"
        },
        "type": "array"
      }
    },
    "required": [
      "netlogoChecked",
      "problems"
    ],
    "title": "Diagnostics",
    "type": "object"
  }
}
```

</details>

### `model.try_run`

Tries the model in a world of its own on the native engine, from the code as it is now: runs setup, go a number of times and each other button once, then reads the monitors and the reporters given, and says which step failed with NetLogo's message. The model's own world and run don't change. Use it after changing the code or building it from the flowchart, before saying the change works.

Categories: run.

Parameters:

- `go` (integer, optional): How many times go runs after setup (default 10, at most 1000), unless it stops itself.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `reporters` (list of string, optional): Reporters read at the end, to check the model does what it should (`mean [ topsoil ] of patches`, `count homesteads`).
- `seed` (integer, optional): The random seed (default 42), so a trial can be repeated.

Result: Trial

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "go": {
        "description": "How many times go runs after setup (default 10, at most 1000), unless it stops itself.",
        "format": "uint32",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "reporters": {
        "default": [],
        "description": "Reporters read at the end, to check the model does what it should\n(`mean [ topsoil ] of patches`, `count homesteads`).",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "seed": {
        "description": "The random seed (default 42), so a trial can be repeated.",
        "format": "int32",
        "type": [
          "integer",
          "null"
        ]
      }
    },
    "title": "TryParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Observed": {
        "properties": {
          "error": {
            "description": "NetLogo's message, when it didn't.",
            "type": [
              "string",
              "null"
            ]
          },
          "reporter": {
            "type": "string"
          },
          "value": {
            "description": "The value as NetLogo prints it, when the reporter ran.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "reporter"
        ],
        "type": "object"
      },
      "TrialStep": {
        "properties": {
          "commands": {
            "description": "The commands run, as the observer.",
            "type": [
              "string",
              "null"
            ]
          },
          "error": {
            "description": "NetLogo's message when the step failed, or that it ran out of time.",
            "type": [
              "string",
              "null"
            ]
          },
          "iterations": {
            "description": "For go, how many times it finished.",
            "format": "uint32",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "step": {
            "description": "`build`, `startup`, `setup`, `go`, or `button` and its label.",
            "type": "string"
          },
          "stopped": {
            "description": "Whether go stopped itself.",
            "type": "boolean"
          },
          "ticks": {
            "description": "The tick counter afterwards, once ticks have started.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          }
        },
        "required": [
          "step",
          "stopped"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "output": {
        "description": "What the model printed, cut to its first 4000 characters.",
        "type": "string"
      },
      "ran": {
        "description": "Whether every step ran, and every monitor and reporter reported, with no error.",
        "type": "boolean"
      },
      "reported": {
        "description": "The model's monitors, then the reporters asked for, at the end.",
        "items": {
          "$ref": "#/$defs/Observed"
        },
        "type": "array"
      },
      "steps": {
        "items": {
          "$ref": "#/$defs/TrialStep"
        },
        "type": "array"
      }
    },
    "required": [
      "ran",
      "steps",
      "reported",
      "output"
    ],
    "title": "Trial",
    "type": "object"
  }
}
```

</details>

### `model.check_target`

Checks whether the model reproduces a published result: give the target in words with its source, and the checks that say it in numbers (reporters read at given steps, with the values, range or trend the paper gives: a figure's pattern, a table's numbers, a deterministic model's exact states). Runs the model in a world of its own on the native engine, as model.try_run does, and reports whether it matches or the first difference. Use it whenever you write or change a model to replicate a result, and report the match or the difference: code that runs isn't a replication until it passes.

Categories: run.

Parameters:

- `checks` (list of TargetCheck): What the target says, as reporters read at given steps.
- `go` (string, optional): The commands for one step; the model's go button or `go` if left out.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `seed` (integer, optional): The random seed (default 42), so the check can be repeated.
- `setup` (string, optional): The commands that start a run; the model's setup button or `setup` if left out.
- `target` (string): The published result the model should reproduce, in words, with its source ("Nowak and May 1992, Figure 3: from one defector in the centre, the share of cooperators settles near 0.32").

Result: TargetResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "TargetCheck": {
        "additionalProperties": false,
        "properties": {
          "at": {
            "description": "The steps to read it at: 0 is right after setup, n after the step has run n times.",
            "items": {
              "format": "uint32",
              "minimum": 0,
              "type": "integer"
            },
            "type": "array"
          },
          "expect": {
            "default": [],
            "description": "The values the target gives, one for each step in `at` or one for all: numbers, or text\nand true/false for exact states.",
            "items": true,
            "type": "array"
          },
          "max": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "min": {
            "description": "A range every reading must be in, for a pattern rather than numbers.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "reporter": {
            "description": "The reporter, as the observer runs it (`count patches with [ cooperator? ] / count\npatches`).",
            "type": "string"
          },
          "tolerance": {
            "description": "How far a number may be from the value expected (default 0: exactly).",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "trend": {
            "description": "A pattern over the readings in step order: `rising`, `falling` or `steady` (within the\ntolerance).",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "reporter",
          "at"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "checks": {
        "description": "What the target says, as reporters read at given steps.",
        "items": {
          "$ref": "#/$defs/TargetCheck"
        },
        "type": "array"
      },
      "go": {
        "description": "The commands for one step; the model's go button or `go` if left out.",
        "type": [
          "string",
          "null"
        ]
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "seed": {
        "description": "The random seed (default 42), so the check can be repeated.",
        "format": "int32",
        "type": [
          "integer",
          "null"
        ]
      },
      "setup": {
        "description": "The commands that start a run; the model's setup button or `setup` if left out.",
        "type": [
          "string",
          "null"
        ]
      },
      "target": {
        "description": "The published result the model should reproduce, in words, with its source (\"Nowak and\nMay 1992, Figure 3: from one defector in the centre, the share of cooperators settles\nnear 0.32\").",
        "type": "string"
      }
    },
    "required": [
      "target",
      "checks"
    ],
    "title": "TargetParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "CheckResult": {
        "properties": {
          "at": {
            "items": {
              "format": "uint32",
              "minimum": 0,
              "type": "integer"
            },
            "type": "array"
          },
          "difference": {
            "description": "The first difference, in words.",
            "type": [
              "string",
              "null"
            ]
          },
          "expected": {
            "description": "What the target says, in words.",
            "type": "string"
          },
          "got": {
            "description": "The value at each step, as NetLogo prints it; none where the step wasn't reached or the\nreporter failed.",
            "items": {
              "type": [
                "string",
                "null"
              ]
            },
            "type": "array"
          },
          "matched": {
            "type": "boolean"
          },
          "reporter": {
            "type": "string"
          }
        },
        "required": [
          "reporter",
          "at",
          "got",
          "expected",
          "matched"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "checks": {
        "items": {
          "$ref": "#/$defs/CheckResult"
        },
        "type": "array"
      },
      "error": {
        "description": "What failed before the checks could be read: the model not building, or setup or a step\nfailing.",
        "type": [
          "string",
          "null"
        ]
      },
      "matched": {
        "description": "Whether every check matched.",
        "type": "boolean"
      },
      "stepsRun": {
        "description": "The steps that ran, and whether the step stopped itself before the last one needed.",
        "format": "uint32",
        "minimum": 0,
        "type": "integer"
      },
      "stopped": {
        "type": "boolean"
      },
      "summary": {
        "description": "In a sentence: the match, or the first difference.",
        "type": "string"
      },
      "target": {
        "type": "string"
      }
    },
    "required": [
      "target",
      "matched",
      "checks",
      "stepsRun",
      "stopped",
      "summary"
    ],
    "title": "TargetResult",
    "type": "object"
  }
}
```

</details>

### `model.references`

Finds where a procedure, global, breed or agent variable is defined and used in the code and its include files.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `name` (string): A procedure, global, breed (plural) or agent variable, in any case.

Result: list of Symbol

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "A name in the code.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "name": {
        "description": "A procedure, global, breed (plural) or agent variable, in any case.",
        "type": "string"
      }
    },
    "required": [
      "name"
    ],
    "title": "NameParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Location": {
        "properties": {
          "column": {
            "description": "From 1, in characters.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "file": {
            "description": "The include file, relative to the model's folder; absent for the model's code.",
            "type": [
              "string",
              "null"
            ]
          },
          "line": {
            "description": "From 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "text": {
            "description": "The whole line, without its line break.",
            "type": "string"
          }
        },
        "required": [
          "line",
          "column",
          "text"
        ],
        "type": "object"
      },
      "Symbol": {
        "properties": {
          "definitions": {
            "items": {
              "$ref": "#/$defs/Location"
            },
            "type": "array"
          },
          "kind": {
            "description": "`procedure`, `global`, `breed` or `variable`.",
            "type": "string"
          },
          "owner": {
            "description": "For an agent variable: `TURTLE`, `PATCH`, `LINK` or a breed's plural name.",
            "type": [
              "string",
              "null"
            ]
          },
          "uses": {
            "description": "Uses in procedure bodies, in the model's code and its include files. Uses outside the\ncode (buttons, monitors, experiments) are not listed. Code that uses extensions needs\nNetLogo's primitive table; without it, only definitions are found.",
            "items": {
              "$ref": "#/$defs/Location"
            },
            "type": "array"
          }
        },
        "required": [
          "kind",
          "definitions",
          "uses"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "items": {
      "$ref": "#/$defs/Symbol"
    },
    "title": "Array_of_Symbol",
    "type": "array"
  }
}
```

</details>

### `secrets.state`

Lists the secret names the project declares, required or optional, and whether each is set. Values are never returned.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: list of SecretState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "SecretState": {
        "properties": {
          "name": {
            "type": "string"
          },
          "required": {
            "type": "boolean"
          },
          "set": {
            "description": "Whether a value is available to runs. The value itself is never returned.",
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "required",
          "set"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "items": {
      "$ref": "#/$defs/SecretState"
    },
    "title": "Array_of_SecretState",
    "type": "array"
  }
}
```

</details>

### `settings.ai`

Reports the AI and GABM switches and the configured providers, chat models and decision APIs, with whether each key is set. Keys are never returned.

Categories: read.

Parameters:

- none

Result: AiState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "No parameters.",
    "title": "NoParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ProviderKind": {
        "description": "A provider Logos or a model can call.",
        "oneOf": [
          {
            "const": "anthropic",
            "description": "Anthropic's Messages API.",
            "type": "string"
          },
          {
            "const": "openai",
            "description": "OpenAI's API, or any endpoint compatible with it.",
            "type": "string"
          },
          {
            "const": "ollama",
            "description": "A local or remote Ollama server.",
            "type": "string"
          },
          {
            "const": "jev",
            "description": "Jev, TypeSafe AI's decision model.",
            "type": "string"
          },
          {
            "const": "openai-decisions",
            "description": "OpenAI's Decisions API.",
            "type": "string"
          },
          {
            "const": "microsoft-decision",
            "description": "Microsoft-Decision-1 in Microsoft Foundry.",
            "type": "string"
          }
        ]
      },
      "ProviderState": {
        "properties": {
          "decision": {
            "description": "A decision API, used by models only.",
            "type": "boolean"
          },
          "endpoint": {
            "type": [
              "string",
              "null"
            ]
          },
          "keyName": {
            "description": "The secret that holds the key; absent for providers that need none.",
            "type": [
              "string",
              "null"
            ]
          },
          "keySet": {
            "description": "Whether that secret has a value. The value itself is never returned.",
            "type": "boolean"
          },
          "kind": {
            "$ref": "#/$defs/ProviderKind"
          },
          "label": {
            "type": "string"
          },
          "model": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "kind",
          "label",
          "decision",
          "keySet"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "aiFeatures": {
        "description": "The assistant and agent connections.",
        "type": "boolean"
      },
      "gabmFeatures": {
        "description": "The LLM bridge, decision APIs, recording and the call log.",
        "type": "boolean"
      },
      "providers": {
        "items": {
          "$ref": "#/$defs/ProviderState"
        },
        "type": "array"
      }
    },
    "required": [
      "aiFeatures",
      "gabmFeatures",
      "providers"
    ],
    "title": "AiState",
    "type": "object"
  }
}
```

</details>

### `activity.read`

Lists recent writes and refusals by every actor (user, assistant, notebook, clients), newest last.

Categories: read.

Parameters:

- none

Result: list of ActivityEntry

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "No parameters.",
    "title": "NoParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ActivityEntry": {
        "properties": {
          "actor": {
            "description": "`user`, `assistant`, `notebook` or a client's name.",
            "type": "string"
          },
          "capability": {
            "type": "string"
          },
          "outcome": {
            "$ref": "#/$defs/Outcome"
          },
          "summary": {
            "type": "string"
          },
          "timeMs": {
            "description": "Milliseconds since 1970-01-01 UTC.",
            "format": "uint64",
            "minimum": 0,
            "type": "integer"
          }
        },
        "required": [
          "timeMs",
          "actor",
          "capability",
          "summary",
          "outcome"
        ],
        "type": "object"
      },
      "Outcome": {
        "oneOf": [
          {
            "enum": [
              "done",
              "failed"
            ],
            "type": "string"
          },
          {
            "const": "refused",
            "description": "Refused by the policy or the AI switch.",
            "type": "string"
          },
          {
            "const": "rejected",
            "description": "The user rejected the approval card.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "items": {
      "$ref": "#/$defs/ActivityEntry"
    },
    "title": "Array_of_ActivityEntry",
    "type": "array"
  }
}
```

</details>

### `model.set_code`

Replaces the model's whole code (the Code tab). The running model gets it on Apply. Mind NetLogo's contexts: only the observer may ask all patches or all turtles (a turtle asks patch-here or neighbors); the observer reads an agent's variable with of (mean [ x ] of homesteads) and an agent's reporter with with or of (count homesteads with [ broke? ]); the patches and the observer (globals) are NetLogo's own, never breeds. Then check the change with model.diagnostics and try it with model.try_run before saying it works.

Categories: edit.

Parameters:

- `code` (string): The whole Code tab.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "code": {
        "description": "The whole Code tab.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "code"
    ],
    "title": "SetCodeParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.replace_in_code`

Replaces a piece of the code that occurs exactly once with new text. Then check the change with model.diagnostics and try it with model.try_run before saying it works.

Categories: edit.

Parameters:

- `find` (string): Text that occurs exactly once in the code.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `replace` (string)

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "find": {
        "description": "Text that occurs exactly once in the code.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "replace": {
        "type": "string"
      }
    },
    "required": [
      "find",
      "replace"
    ],
    "title": "ReplaceParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.set_procedure`

Replaces a procedure in the code with new text, or adds it at the end of the code if there is none with that name. Mind NetLogo's contexts: only the observer may ask all patches or all turtles (a turtle asks patch-here or neighbors); the observer reads an agent's variable with of (mean [ x ] of homesteads) and an agent's reporter with with or of (count homesteads with [ broke? ]); the patches and the observer (globals) are NetLogo's own, never breeds. Then check the change with model.diagnostics and try it with model.try_run before saying it works.

Categories: edit.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `name` (string): The procedure's name.
- `text` (string): The whole procedure, from `to` or `to-report` to `end`, with that name.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "name": {
        "description": "The procedure's name.",
        "type": "string"
      },
      "text": {
        "description": "The whole procedure, from `to` or `to-report` to `end`, with that name.",
        "type": "string"
      }
    },
    "required": [
      "name",
      "text"
    ],
    "title": "ProcedureParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.set_info`

Replaces the model's Info tab (Markdown).

Categories: edit.

Parameters:

- `info` (string): The whole Info tab, in Markdown.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "info": {
        "description": "The whole Info tab, in Markdown.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "info"
    ],
    "title": "InfoParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.add_widget`

Adds a widget to the Interface tab with NetLogo's default settings for its kind.

Categories: edit.

Parameters:

- `kind` (string): `button`, `slider`, `switch`, `chooser`, `inputBox`, `monitor`, `plot`, `output` or `note`.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `name` (string): The widget's variable, commands, reporter or text, by kind.
- `x` (integer): Position on the Interface tab, in pixels.
- `y` (integer)

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "kind": {
        "description": "`button`, `slider`, `switch`, `chooser`, `inputBox`, `monitor`, `plot`, `output` or\n`note`.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "name": {
        "description": "The widget's variable, commands, reporter or text, by kind.",
        "type": "string"
      },
      "x": {
        "description": "Position on the Interface tab, in pixels.",
        "format": "int32",
        "type": "integer"
      },
      "y": {
        "format": "int32",
        "type": "integer"
      }
    },
    "required": [
      "kind",
      "x",
      "y",
      "name"
    ],
    "title": "AddWidgetParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.set_widget_attribute`

Sets one attribute of a widget, as NetLogo writes it in the model file.

Categories: edit.

Parameters:

- `attribute` (string): The attribute as NetLogo writes it (`min`, `max`, `display`, ...), or `logosColor` for a slider's, switch's, chooser's or input box's color (a NetLogo color name such as `violet`, a NetLogo color number such as `105`, or `#rrggbb`; empty removes it), which is written as a `; @widget-color` comment line in the code, never in the widget.
- `index` (integer): The widget's index, as `model.widgets` lists it.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `value` (string)

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "attribute": {
        "description": "The attribute as NetLogo writes it (`min`, `max`, `display`, ...), or `logosColor` for a\nslider's, switch's, chooser's or input box's color (a NetLogo color name such as `violet`, a\nNetLogo color number such as `105`, or `#rrggbb`; empty removes it), which is written as a\n`; @widget-color` comment\nline in the code, never in the widget.",
        "type": "string"
      },
      "index": {
        "description": "The widget's index, as `model.widgets` lists it.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "value": {
        "type": "string"
      }
    },
    "required": [
      "index",
      "attribute",
      "value"
    ],
    "title": "WidgetAttributeParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.delete_widget`

Deletes a widget from the Interface tab.

Categories: edit.

Parameters:

- `index` (integer): The widget's index, as `model.widgets` lists it.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "index": {
        "description": "The widget's index, as `model.widgets` lists it.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "index"
    ],
    "title": "WidgetParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `experiment.set_attribute`

Sets one attribute of a BehaviorSpace experiment, as NetLogo writes it (repetitions, run order, name, ...).

Categories: edit.

Parameters:

- `attribute` (string): The attribute as NetLogo writes it (`repetitions`, `sequentialRunOrder`, ...); `name` renames the experiment.
- `experiment` (string): The experiment's name.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `value` (string)

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "attribute": {
        "description": "The attribute as NetLogo writes it (`repetitions`, `sequentialRunOrder`, ...); `name`\nrenames the experiment.",
        "type": "string"
      },
      "experiment": {
        "description": "The experiment's name.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "value": {
        "type": "string"
      }
    },
    "required": [
      "experiment",
      "attribute",
      "value"
    ],
    "title": "ExperimentAttributeParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `experiment.set_text`

Sets the text of one part of a BehaviorSpace experiment: its setup or go commands, a condition, or another part that holds text.

Categories: edit.

Parameters:

- `experiment` (string): The experiment's name.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `part` (string): The element that holds the text, as `model.experiments` lists it (`setup`, `go`, ...).
- `text` (string)

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "experiment": {
        "description": "The experiment's name.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "part": {
        "description": "The element that holds the text, as `model.experiments` lists it (`setup`, `go`, ...).",
        "type": "string"
      },
      "text": {
        "type": "string"
      }
    },
    "required": [
      "experiment",
      "part",
      "text"
    ],
    "title": "ExperimentTextParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `experiment.set_metrics`

Replaces a BehaviorSpace experiment's metrics with a list of reporters.

Categories: edit.

Parameters:

- `experiment` (string): The experiment's name.
- `metrics` (list of string): Every metric reporter, in order.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "experiment": {
        "description": "The experiment's name.",
        "type": "string"
      },
      "metrics": {
        "description": "Every metric reporter, in order.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "experiment",
      "metrics"
    ],
    "title": "MetricsParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `experiment.set_values`

Sets the values a BehaviorSpace experiment tries for a variable, as a list; adds the variable if the experiment doesn't vary it yet.

Categories: edit.

Parameters:

- `experiment` (string): The experiment's name.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `values` (list of string): NetLogo literals, as BehaviorSpace writes them (`5`, `"a"`, `true`).
- `variable` (string)

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "experiment": {
        "description": "The experiment's name.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "values": {
        "description": "NetLogo literals, as BehaviorSpace writes them (`5`, `\"a\"`, `true`).",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "variable": {
        "type": "string"
      }
    },
    "required": [
      "experiment",
      "variable",
      "values"
    ],
    "title": "ValuesParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `experiment.set_stepped`

Sets a variable of a BehaviorSpace experiment to a stepped range, [first step last]; adds the variable if needed.

Categories: edit.

Parameters:

- `experiment` (string): The experiment's name.
- `first` (string): `[first step last]`, as BehaviorSpace writes them.
- `last` (string)
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `step` (string)
- `variable` (string)

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "experiment": {
        "description": "The experiment's name.",
        "type": "string"
      },
      "first": {
        "description": "`[first step last]`, as BehaviorSpace writes them.",
        "type": "string"
      },
      "last": {
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "step": {
        "type": "string"
      },
      "variable": {
        "type": "string"
      }
    },
    "required": [
      "experiment",
      "variable",
      "first",
      "step",
      "last"
    ],
    "title": "SteppedParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `experiment.remove_variable`

Stops a BehaviorSpace experiment from varying a variable.

Categories: edit.

Parameters:

- `experiment` (string): The experiment's name.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `variable` (string)

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "experiment": {
        "description": "The experiment's name.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "variable": {
        "type": "string"
      }
    },
    "required": [
      "experiment",
      "variable"
    ],
    "title": "VariableParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `experiment.duplicate`

Copies a BehaviorSpace experiment under a new name, right after it.

Categories: edit.

Parameters:

- `experiment` (string): The experiment to copy.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `new_name` (string): The copy's name, not used by another experiment.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "experiment": {
        "description": "The experiment to copy.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "new_name": {
        "description": "The copy's name, not used by another experiment.",
        "type": "string"
      }
    },
    "required": [
      "experiment",
      "new_name"
    ],
    "title": "DuplicateParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `experiment.delete`

Deletes a BehaviorSpace experiment from the model.

Categories: edit.

Parameters:

- `experiment` (string): The experiment's name.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "experiment": {
        "description": "The experiment's name.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "experiment"
    ],
    "title": "ExperimentParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.view_hints`

Lists the 3D view's legend and label hints in the model's code (the `; @view3d*` comment lines): what each class of a patch variable is called and how it is drawn, which variables hold the river and canals, named places, counts, the sentence under the title, shown settings, names for cases, and the recorded run. `hints` are numbered from 0 within each kind; `leftover` are lines the view does not understand; `included` are hints read from the `.nls` files the model includes (with their file; edits never change those files). Also the `off` hint (no 3D picture of the patches), the `network` hint (the network drawn as floors or lifted) and its `floor` labels, and the conversation hints: `points` (a bubble for each turn, from reporters that report one list entry per turn), `marker` (a named place) and `measure` (the number the model measured for each turn).

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: HintDoc

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left out.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ViewHintsParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "IncludedHint": {
        "description": "A hint that an included file carries.",
        "properties": {
          "file": {
            "description": "The file, as the model's `__includes` names it.",
            "type": "string"
          },
          "hint": {
            "$ref": "#/$defs/ViewHint"
          }
        },
        "required": [
          "file",
          "hint"
        ],
        "type": "object"
      },
      "ViewHint": {
        "description": "One legend or label hint.",
        "oneOf": [
          {
            "additionalProperties": false,
            "description": "Whether the 3D view opens in the natural look.",
            "properties": {
              "kind": {
                "const": "look",
                "type": "string"
              },
              "natural": {
                "type": "boolean"
              }
            },
            "required": [
              "kind",
              "natural"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "This model has no meaningful 3D picture of its patches (`; @view3d off`): the 3D tab says so and offers the patches anyway.",
            "properties": {
              "kind": {
                "const": "off",
                "type": "string"
              }
            },
            "required": [
              "kind"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "What one value of a patch variable is called in the key, and how it is drawn.",
            "properties": {
              "kind": {
                "const": "class",
                "type": "string"
              },
              "label": {
                "description": "The name shown in the key.",
                "type": "string"
              },
              "style": {
                "description": "`ground` (the terrain's own tan), `water`, or a color as `#rrggbb`.",
                "type": "string"
              },
              "value": {
                "description": "The value (a whole number).",
                "format": "double",
                "type": "number"
              },
              "variable": {
                "description": "The patch variable.",
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "value",
              "label",
              "style"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Which patch variables hold the river and the canals.",
            "properties": {
              "above": {
                "description": "The share (0 to 1) of its largest value from which a patch counts as river; 0 when any value above 0 does.",
                "format": "double",
                "type": "number"
              },
              "canal": {
                "description": "The canal's number on a patch (0 elsewhere).",
                "type": [
                  "string",
                  "null"
                ]
              },
              "flow": {
                "description": "The water passing a patch.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "water",
                "type": "string"
              },
              "names": {
                "description": "A global that is the list of the canals' names.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "order": {
                "description": "A patch's place along its canal from the head gate.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "river": {
                "description": "A patch variable high where the river is.",
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "above"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "The model's own river as a read-only NetLogo reporter run for each patch (above 0 on river patches), and which way it runs.",
            "properties": {
              "direction": {
                "description": "A compass word (north ... northwest) or degrees clockwise from north.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "river",
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "What to call the river on the map.",
            "properties": {
              "kind": {
                "const": "river_name",
                "type": "string"
              },
              "name": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "name"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A named place at world coordinates.",
            "properties": {
              "kind": {
                "const": "place",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "note": {
                "description": "A line shown when the label is hovered or tapped.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "x": {
                "format": "double",
                "type": "number"
              },
              "y": {
                "format": "double",
                "type": "number"
              }
            },
            "required": [
              "kind",
              "x",
              "y",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "\"PART of WHOLE label\": two read-only reporters.",
            "properties": {
              "kind": {
                "const": "count",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "part": {
                "type": "string"
              },
              "whole": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "label",
              "part",
              "whole"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A sentence or two shown under the title.",
            "properties": {
              "kind": {
                "const": "about",
                "type": "string"
              },
              "text": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "text"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Plain words for the line under the picture about what is real and what is not (the ground's age, what is drawn to fit).",
            "properties": {
              "kind": {
                "const": "caption",
                "type": "string"
              },
              "text": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "text"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A name for the turtles' symbol in the key (`A farm family`).",
            "properties": {
              "kind": {
                "const": "agents",
                "type": "string"
              },
              "label": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Ground that changes by degrees: a read-only reporter run for each patch that gives 0 to 1, how far the patch is pulled toward a color.",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": "string"
              },
              "kind": {
                "const": "tint",
                "type": "string"
              },
              "label": {
                "description": "The name shown in the key.",
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter",
              "color",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Lines drawn where a patch variable changes from one patch to the next (survey sections, say).",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": "string"
              },
              "kind": {
                "const": "lines",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "variable": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "color",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Something in the air over the whole picture: a read-only reporter that gives one number from 0 to 1 (the dust of a storm month), the color it turns the picture toward, and a name for it.",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": "string"
              },
              "kind": {
                "const": "haze",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter",
              "color",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A setting whose current value is shown with the title.",
            "properties": {
              "kind": {
                "const": "show",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "note": {
                "type": [
                  "string",
                  "null"
                ]
              },
              "setting": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "setting",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A name for the picture when a setting has a value (the first rule that fits is used).",
            "properties": {
              "kind": {
                "const": "scenario",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "op": {
                "description": "`<`, `<=`, `>`, `>=` or `=`.",
                "type": "string"
              },
              "setting": {
                "type": "string"
              },
              "value": {
                "format": "double",
                "type": "number"
              }
            },
            "required": [
              "kind",
              "setting",
              "op",
              "value",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A recorded run the view can compare with (the recording itself is made by the app's button, not here).",
            "properties": {
              "folder": {
                "description": "Its folder, inside the model's folder.",
                "type": "string"
              },
              "kind": {
                "const": "reference",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "others": {
                "description": "Other settings that must match it.",
                "items": {
                  "type": "string"
                },
                "type": "array"
              },
              "setting": {
                "description": "The setting that names the case.",
                "type": "string"
              }
            },
            "required": [
              "kind",
              "label",
              "folder",
              "setting",
              "others"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A network drawn in 3D: one translucent floor per layer, every node in the same place on every floor (`; @view3d-network`).",
            "properties": {
              "floors": {
                "description": "`breed` for one floor per link breed, or a link variable for one floor per distinct value; the links lie on one floor when left out.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "height": {
                "description": "A turtle variable or a reporter without inputs: the height of a node in the lifted view.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "network",
                "type": "string"
              },
              "of": {
                "description": "The nodes: a turtle breed, or `turtles` when left out.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "order": {
                "description": "The floors' order, bottom first: `listed`, `value`, `weight`, `links` or `group`.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "size": {
                "description": "A turtle variable or a reporter without inputs: the size of a node.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "top": {
                "description": "How many links per floor are shown at the start (1 to 5000).",
                "format": "uint32",
                "minimum": 0,
                "type": [
                  "integer",
                  "null"
                ]
              },
              "weight": {
                "description": "A link variable: arc thickness and the ranking of the top links.",
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "The label, color and group of one floor (`; @view3d-floor`).",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "group": {
                "description": "A word that puts floors together when the order is `group`.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "floor",
                "type": "string"
              },
              "label": {
                "description": "The name shown on the floor and in the list.",
                "type": "string"
              },
              "value": {
                "description": "A link breed name, a number or a text value, as the `floors` key of the network line gives it.",
                "type": "string"
              }
            },
            "required": [
              "kind",
              "value",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A conversation drawn in 3D, a bubble for each turn (`; @view3d-points`). Each key names a reporter without inputs that reports a list\nwith one entry for each turn so far, in turn order, all of one length.",
            "properties": {
              "group": {
                "description": "The speaker of each turn (a number or a word); each distinct value gets a color.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "keep": {
                "description": "How many recent turns are shown at the start: 0 for all (the view's own number when left out).",
                "format": "uint32",
                "minimum": 0,
                "type": [
                  "integer",
                  "null"
                ]
              },
              "kind": {
                "const": "points",
                "type": "string"
              },
              "label": {
                "description": "The text shown when a turn is hovered.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "open": {
                "description": "`time` (Meaning over time, the default) or `space` (needs `z`): the view the tab opens on.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "x": {
                "description": "The first meaning axis of each turn.",
                "type": "string"
              },
              "y": {
                "description": "The second meaning axis of each turn.",
                "type": "string"
              },
              "z": {
                "description": "A third meaning axis of each turn, when the model has one (it opens the \"Meaning space\" view).",
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "x",
              "y"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A named place drawn as a cone with a dashed trail, such as the topic (`; @view3d-marker`): reporters that report one number each.",
            "properties": {
              "kind": {
                "const": "marker",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "x": {
                "type": "string"
              },
              "y": {
                "type": "string"
              },
              "z": {
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "label",
              "x",
              "y"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "The number the model measured for each turn, such as the gap to the turn before (`; @view3d-measure`): a reporter that reports a list\nwith one number for each turn. It is shown as the model gives it; the view never computes a distance of its own.",
            "properties": {
              "kind": {
                "const": "measure",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter",
              "label"
            ],
            "type": "object"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "The hints of a model's code, and the lines of it the view's reader does not understand.",
    "properties": {
      "base": {
        "description": "The plain `view3d height=... color=...` lines, kept as they are.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "hints": {
        "items": {
          "$ref": "#/$defs/ViewHint"
        },
        "type": "array"
      },
      "included": {
        "description": "Hints read from the `.nls` files the model includes (`__includes`), for reading only: an edit changes the model's own code, never\nan included file, and a kind the model's own code has once is not read again from a file.",
        "items": {
          "$ref": "#/$defs/IncludedHint"
        },
        "type": "array"
      },
      "leftover": {
        "description": "Lines of the family that are not understood (an unknown tag, a bad argument): kept as they are.",
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "required": [
      "base",
      "hints",
      "leftover",
      "included"
    ],
    "title": "HintDoc",
    "type": "object"
  }
}
```

</details>

### `model.add_view_hint`

Adds a legend or label hint to the 3D view (a `; @view3d*` comment line in the model's code), such as the name of a class of a patch variable, a place label, a count, a name for a case, or a shown setting. Only these comment lines change: the model's own code and results never do. A reporter (the river's, a count's) may only read the model. A hint of a kind a model has once (the look, the water, the river, its name, the about sentence, the recorded run) sets it; a class for a variable and value already named replaces that one. See model.view_hints for what is there.

Categories: edit.

Parameters:

- `hint` (ViewHint): The hint to add.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "ViewHint": {
        "description": "One legend or label hint.",
        "oneOf": [
          {
            "additionalProperties": false,
            "description": "Whether the 3D view opens in the natural look.",
            "properties": {
              "kind": {
                "const": "look",
                "type": "string"
              },
              "natural": {
                "type": "boolean"
              }
            },
            "required": [
              "kind",
              "natural"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "This model has no meaningful 3D picture of its patches (`; @view3d off`): the 3D tab says so and offers the patches anyway.",
            "properties": {
              "kind": {
                "const": "off",
                "type": "string"
              }
            },
            "required": [
              "kind"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "What one value of a patch variable is called in the key, and how it is drawn.",
            "properties": {
              "kind": {
                "const": "class",
                "type": "string"
              },
              "label": {
                "description": "The name shown in the key.",
                "type": "string"
              },
              "style": {
                "description": "`ground` (the terrain's own tan), `water`, or a color as `#rrggbb`.",
                "type": "string"
              },
              "value": {
                "description": "The value (a whole number).",
                "format": "double",
                "type": "number"
              },
              "variable": {
                "description": "The patch variable.",
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "value",
              "label",
              "style"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Which patch variables hold the river and the canals.",
            "properties": {
              "above": {
                "description": "The share (0 to 1) of its largest value from which a patch counts as river; 0 when any value above 0 does.",
                "format": "double",
                "type": "number"
              },
              "canal": {
                "description": "The canal's number on a patch (0 elsewhere).",
                "type": [
                  "string",
                  "null"
                ]
              },
              "flow": {
                "description": "The water passing a patch.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "water",
                "type": "string"
              },
              "names": {
                "description": "A global that is the list of the canals' names.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "order": {
                "description": "A patch's place along its canal from the head gate.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "river": {
                "description": "A patch variable high where the river is.",
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "above"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "The model's own river as a read-only NetLogo reporter run for each patch (above 0 on river patches), and which way it runs.",
            "properties": {
              "direction": {
                "description": "A compass word (north ... northwest) or degrees clockwise from north.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "river",
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "What to call the river on the map.",
            "properties": {
              "kind": {
                "const": "river_name",
                "type": "string"
              },
              "name": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "name"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A named place at world coordinates.",
            "properties": {
              "kind": {
                "const": "place",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "note": {
                "description": "A line shown when the label is hovered or tapped.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "x": {
                "format": "double",
                "type": "number"
              },
              "y": {
                "format": "double",
                "type": "number"
              }
            },
            "required": [
              "kind",
              "x",
              "y",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "\"PART of WHOLE label\": two read-only reporters.",
            "properties": {
              "kind": {
                "const": "count",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "part": {
                "type": "string"
              },
              "whole": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "label",
              "part",
              "whole"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A sentence or two shown under the title.",
            "properties": {
              "kind": {
                "const": "about",
                "type": "string"
              },
              "text": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "text"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Plain words for the line under the picture about what is real and what is not (the ground's age, what is drawn to fit).",
            "properties": {
              "kind": {
                "const": "caption",
                "type": "string"
              },
              "text": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "text"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A name for the turtles' symbol in the key (`A farm family`).",
            "properties": {
              "kind": {
                "const": "agents",
                "type": "string"
              },
              "label": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Ground that changes by degrees: a read-only reporter run for each patch that gives 0 to 1, how far the patch is pulled toward a color.",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": "string"
              },
              "kind": {
                "const": "tint",
                "type": "string"
              },
              "label": {
                "description": "The name shown in the key.",
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter",
              "color",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Lines drawn where a patch variable changes from one patch to the next (survey sections, say).",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": "string"
              },
              "kind": {
                "const": "lines",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "variable": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "color",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Something in the air over the whole picture: a read-only reporter that gives one number from 0 to 1 (the dust of a storm month), the color it turns the picture toward, and a name for it.",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": "string"
              },
              "kind": {
                "const": "haze",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter",
              "color",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A setting whose current value is shown with the title.",
            "properties": {
              "kind": {
                "const": "show",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "note": {
                "type": [
                  "string",
                  "null"
                ]
              },
              "setting": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "setting",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A name for the picture when a setting has a value (the first rule that fits is used).",
            "properties": {
              "kind": {
                "const": "scenario",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "op": {
                "description": "`<`, `<=`, `>`, `>=` or `=`.",
                "type": "string"
              },
              "setting": {
                "type": "string"
              },
              "value": {
                "format": "double",
                "type": "number"
              }
            },
            "required": [
              "kind",
              "setting",
              "op",
              "value",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A recorded run the view can compare with (the recording itself is made by the app's button, not here).",
            "properties": {
              "folder": {
                "description": "Its folder, inside the model's folder.",
                "type": "string"
              },
              "kind": {
                "const": "reference",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "others": {
                "description": "Other settings that must match it.",
                "items": {
                  "type": "string"
                },
                "type": "array"
              },
              "setting": {
                "description": "The setting that names the case.",
                "type": "string"
              }
            },
            "required": [
              "kind",
              "label",
              "folder",
              "setting",
              "others"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A network drawn in 3D: one translucent floor per layer, every node in the same place on every floor (`; @view3d-network`).",
            "properties": {
              "floors": {
                "description": "`breed` for one floor per link breed, or a link variable for one floor per distinct value; the links lie on one floor when left out.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "height": {
                "description": "A turtle variable or a reporter without inputs: the height of a node in the lifted view.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "network",
                "type": "string"
              },
              "of": {
                "description": "The nodes: a turtle breed, or `turtles` when left out.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "order": {
                "description": "The floors' order, bottom first: `listed`, `value`, `weight`, `links` or `group`.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "size": {
                "description": "A turtle variable or a reporter without inputs: the size of a node.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "top": {
                "description": "How many links per floor are shown at the start (1 to 5000).",
                "format": "uint32",
                "minimum": 0,
                "type": [
                  "integer",
                  "null"
                ]
              },
              "weight": {
                "description": "A link variable: arc thickness and the ranking of the top links.",
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "The label, color and group of one floor (`; @view3d-floor`).",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "group": {
                "description": "A word that puts floors together when the order is `group`.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "floor",
                "type": "string"
              },
              "label": {
                "description": "The name shown on the floor and in the list.",
                "type": "string"
              },
              "value": {
                "description": "A link breed name, a number or a text value, as the `floors` key of the network line gives it.",
                "type": "string"
              }
            },
            "required": [
              "kind",
              "value",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A conversation drawn in 3D, a bubble for each turn (`; @view3d-points`). Each key names a reporter without inputs that reports a list\nwith one entry for each turn so far, in turn order, all of one length.",
            "properties": {
              "group": {
                "description": "The speaker of each turn (a number or a word); each distinct value gets a color.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "keep": {
                "description": "How many recent turns are shown at the start: 0 for all (the view's own number when left out).",
                "format": "uint32",
                "minimum": 0,
                "type": [
                  "integer",
                  "null"
                ]
              },
              "kind": {
                "const": "points",
                "type": "string"
              },
              "label": {
                "description": "The text shown when a turn is hovered.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "open": {
                "description": "`time` (Meaning over time, the default) or `space` (needs `z`): the view the tab opens on.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "x": {
                "description": "The first meaning axis of each turn.",
                "type": "string"
              },
              "y": {
                "description": "The second meaning axis of each turn.",
                "type": "string"
              },
              "z": {
                "description": "A third meaning axis of each turn, when the model has one (it opens the \"Meaning space\" view).",
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "x",
              "y"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A named place drawn as a cone with a dashed trail, such as the topic (`; @view3d-marker`): reporters that report one number each.",
            "properties": {
              "kind": {
                "const": "marker",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "x": {
                "type": "string"
              },
              "y": {
                "type": "string"
              },
              "z": {
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "label",
              "x",
              "y"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "The number the model measured for each turn, such as the gap to the turn before (`; @view3d-measure`): a reporter that reports a list\nwith one number for each turn. It is shown as the model gives it; the view never computes a distance of its own.",
            "properties": {
              "kind": {
                "const": "measure",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter",
              "label"
            ],
            "type": "object"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "hint": {
        "$ref": "#/$defs/ViewHint",
        "description": "The hint to add."
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left out.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "hint"
    ],
    "title": "AddViewHintParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.replace_view_hint`

Replaces one legend or label hint of the 3D view with another of the same kind (see model.view_hints for the kinds and numbers). Only the view's comment lines change.

Categories: edit.

Parameters:

- `hint` (ViewHint): The hint to put in its place, of the same kind.
- `index` (integer): Which one of that kind, counting from 0 in the order model.view_hints lists them.
- `kind` (string): The kind of the hint to replace (`class`, `place`, `count`, ...), as model.view_hints shows it.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "ViewHint": {
        "description": "One legend or label hint.",
        "oneOf": [
          {
            "additionalProperties": false,
            "description": "Whether the 3D view opens in the natural look.",
            "properties": {
              "kind": {
                "const": "look",
                "type": "string"
              },
              "natural": {
                "type": "boolean"
              }
            },
            "required": [
              "kind",
              "natural"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "This model has no meaningful 3D picture of its patches (`; @view3d off`): the 3D tab says so and offers the patches anyway.",
            "properties": {
              "kind": {
                "const": "off",
                "type": "string"
              }
            },
            "required": [
              "kind"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "What one value of a patch variable is called in the key, and how it is drawn.",
            "properties": {
              "kind": {
                "const": "class",
                "type": "string"
              },
              "label": {
                "description": "The name shown in the key.",
                "type": "string"
              },
              "style": {
                "description": "`ground` (the terrain's own tan), `water`, or a color as `#rrggbb`.",
                "type": "string"
              },
              "value": {
                "description": "The value (a whole number).",
                "format": "double",
                "type": "number"
              },
              "variable": {
                "description": "The patch variable.",
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "value",
              "label",
              "style"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Which patch variables hold the river and the canals.",
            "properties": {
              "above": {
                "description": "The share (0 to 1) of its largest value from which a patch counts as river; 0 when any value above 0 does.",
                "format": "double",
                "type": "number"
              },
              "canal": {
                "description": "The canal's number on a patch (0 elsewhere).",
                "type": [
                  "string",
                  "null"
                ]
              },
              "flow": {
                "description": "The water passing a patch.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "water",
                "type": "string"
              },
              "names": {
                "description": "A global that is the list of the canals' names.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "order": {
                "description": "A patch's place along its canal from the head gate.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "river": {
                "description": "A patch variable high where the river is.",
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "above"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "The model's own river as a read-only NetLogo reporter run for each patch (above 0 on river patches), and which way it runs.",
            "properties": {
              "direction": {
                "description": "A compass word (north ... northwest) or degrees clockwise from north.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "river",
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "What to call the river on the map.",
            "properties": {
              "kind": {
                "const": "river_name",
                "type": "string"
              },
              "name": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "name"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A named place at world coordinates.",
            "properties": {
              "kind": {
                "const": "place",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "note": {
                "description": "A line shown when the label is hovered or tapped.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "x": {
                "format": "double",
                "type": "number"
              },
              "y": {
                "format": "double",
                "type": "number"
              }
            },
            "required": [
              "kind",
              "x",
              "y",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "\"PART of WHOLE label\": two read-only reporters.",
            "properties": {
              "kind": {
                "const": "count",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "part": {
                "type": "string"
              },
              "whole": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "label",
              "part",
              "whole"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A sentence or two shown under the title.",
            "properties": {
              "kind": {
                "const": "about",
                "type": "string"
              },
              "text": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "text"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Plain words for the line under the picture about what is real and what is not (the ground's age, what is drawn to fit).",
            "properties": {
              "kind": {
                "const": "caption",
                "type": "string"
              },
              "text": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "text"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A name for the turtles' symbol in the key (`A farm family`).",
            "properties": {
              "kind": {
                "const": "agents",
                "type": "string"
              },
              "label": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Ground that changes by degrees: a read-only reporter run for each patch that gives 0 to 1, how far the patch is pulled toward a color.",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": "string"
              },
              "kind": {
                "const": "tint",
                "type": "string"
              },
              "label": {
                "description": "The name shown in the key.",
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter",
              "color",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Lines drawn where a patch variable changes from one patch to the next (survey sections, say).",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": "string"
              },
              "kind": {
                "const": "lines",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "variable": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "variable",
              "color",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "Something in the air over the whole picture: a read-only reporter that gives one number from 0 to 1 (the dust of a storm month), the color it turns the picture toward, and a name for it.",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": "string"
              },
              "kind": {
                "const": "haze",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter",
              "color",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A setting whose current value is shown with the title.",
            "properties": {
              "kind": {
                "const": "show",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "note": {
                "type": [
                  "string",
                  "null"
                ]
              },
              "setting": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "setting",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A name for the picture when a setting has a value (the first rule that fits is used).",
            "properties": {
              "kind": {
                "const": "scenario",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "op": {
                "description": "`<`, `<=`, `>`, `>=` or `=`.",
                "type": "string"
              },
              "setting": {
                "type": "string"
              },
              "value": {
                "format": "double",
                "type": "number"
              }
            },
            "required": [
              "kind",
              "setting",
              "op",
              "value",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A recorded run the view can compare with (the recording itself is made by the app's button, not here).",
            "properties": {
              "folder": {
                "description": "Its folder, inside the model's folder.",
                "type": "string"
              },
              "kind": {
                "const": "reference",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "others": {
                "description": "Other settings that must match it.",
                "items": {
                  "type": "string"
                },
                "type": "array"
              },
              "setting": {
                "description": "The setting that names the case.",
                "type": "string"
              }
            },
            "required": [
              "kind",
              "label",
              "folder",
              "setting",
              "others"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A network drawn in 3D: one translucent floor per layer, every node in the same place on every floor (`; @view3d-network`).",
            "properties": {
              "floors": {
                "description": "`breed` for one floor per link breed, or a link variable for one floor per distinct value; the links lie on one floor when left out.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "height": {
                "description": "A turtle variable or a reporter without inputs: the height of a node in the lifted view.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "network",
                "type": "string"
              },
              "of": {
                "description": "The nodes: a turtle breed, or `turtles` when left out.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "order": {
                "description": "The floors' order, bottom first: `listed`, `value`, `weight`, `links` or `group`.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "size": {
                "description": "A turtle variable or a reporter without inputs: the size of a node.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "top": {
                "description": "How many links per floor are shown at the start (1 to 5000).",
                "format": "uint32",
                "minimum": 0,
                "type": [
                  "integer",
                  "null"
                ]
              },
              "weight": {
                "description": "A link variable: arc thickness and the ranking of the top links.",
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "The label, color and group of one floor (`; @view3d-floor`).",
            "properties": {
              "color": {
                "description": "`#rrggbb`.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "group": {
                "description": "A word that puts floors together when the order is `group`.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "kind": {
                "const": "floor",
                "type": "string"
              },
              "label": {
                "description": "The name shown on the floor and in the list.",
                "type": "string"
              },
              "value": {
                "description": "A link breed name, a number or a text value, as the `floors` key of the network line gives it.",
                "type": "string"
              }
            },
            "required": [
              "kind",
              "value",
              "label"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A conversation drawn in 3D, a bubble for each turn (`; @view3d-points`). Each key names a reporter without inputs that reports a list\nwith one entry for each turn so far, in turn order, all of one length.",
            "properties": {
              "group": {
                "description": "The speaker of each turn (a number or a word); each distinct value gets a color.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "keep": {
                "description": "How many recent turns are shown at the start: 0 for all (the view's own number when left out).",
                "format": "uint32",
                "minimum": 0,
                "type": [
                  "integer",
                  "null"
                ]
              },
              "kind": {
                "const": "points",
                "type": "string"
              },
              "label": {
                "description": "The text shown when a turn is hovered.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "open": {
                "description": "`time` (Meaning over time, the default) or `space` (needs `z`): the view the tab opens on.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "x": {
                "description": "The first meaning axis of each turn.",
                "type": "string"
              },
              "y": {
                "description": "The second meaning axis of each turn.",
                "type": "string"
              },
              "z": {
                "description": "A third meaning axis of each turn, when the model has one (it opens the \"Meaning space\" view).",
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "x",
              "y"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "A named place drawn as a cone with a dashed trail, such as the topic (`; @view3d-marker`): reporters that report one number each.",
            "properties": {
              "kind": {
                "const": "marker",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "x": {
                "type": "string"
              },
              "y": {
                "type": "string"
              },
              "z": {
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "kind",
              "label",
              "x",
              "y"
            ],
            "type": "object"
          },
          {
            "additionalProperties": false,
            "description": "The number the model measured for each turn, such as the gap to the turn before (`; @view3d-measure`): a reporter that reports a list\nwith one number for each turn. It is shown as the model gives it; the view never computes a distance of its own.",
            "properties": {
              "kind": {
                "const": "measure",
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "reporter": {
                "type": "string"
              }
            },
            "required": [
              "kind",
              "reporter",
              "label"
            ],
            "type": "object"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "hint": {
        "$ref": "#/$defs/ViewHint",
        "description": "The hint to put in its place, of the same kind."
      },
      "index": {
        "description": "Which one of that kind, counting from 0 in the order model.view_hints lists them.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "kind": {
        "description": "The kind of the hint to replace (`class`, `place`, `count`, ...), as model.view_hints shows it.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left out.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "kind",
      "index",
      "hint"
    ],
    "title": "ReplaceViewHintParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.remove_view_hint`

Removes one legend or label hint of the 3D view (see model.view_hints for the kinds and numbers). Only the view's comment lines change.

Categories: edit.

Parameters:

- `index` (integer): Which one of that kind, counting from 0 in the order model.view_hints lists them.
- `kind` (string): The kind of the hint to remove (`class`, `place`, `count`, ...).
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "index": {
        "description": "Which one of that kind, counting from 0 in the order model.view_hints lists them.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "kind": {
        "description": "The kind of the hint to remove (`class`, `place`, `count`, ...).",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left out.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "kind",
      "index"
    ],
    "title": "RemoveViewHintParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.view_hover`

Lists the rows of the hover and tap cards in the model's code (the `; @view-hover <agents> <reporter> "<label>" ["<note>"] [decimals=<n>]` comment lines): for turtles, links or a breed, a value shown on a card when the pointer rests on one. `rows` are numbered from 0 in the order of the lines; `leftover` are lines that are not understood, with what is wrong. Patch rows are read but no card is drawn for them yet.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: HoverDoc

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left out.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ViewHoverParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "HoverLeftover": {
        "description": "A hover line that is not understood: kept as it is.",
        "properties": {
          "line": {
            "description": "The line's number, counting from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "text": {
            "type": "string"
          },
          "why": {
            "description": "What is wrong, in words for the person who wrote the line.",
            "type": "string"
          }
        },
        "required": [
          "line",
          "text",
          "why"
        ],
        "type": "object"
      },
      "HoverRow": {
        "additionalProperties": false,
        "description": "One row of a card.",
        "properties": {
          "agents": {
            "description": "`turtles`, `links`, a breed's plural name, or `patches` (read, but no card is drawn for patches). Lower case.",
            "type": "string"
          },
          "decimals": {
            "default": null,
            "description": "Digits after the point (0 to 10), asked for as `precision (<reporter>) <n>`.",
            "format": "uint8",
            "maximum": 255,
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "label": {
            "description": "The words before the value on the card.",
            "type": "string"
          },
          "note": {
            "default": null,
            "description": "Small text after the value, such as units.",
            "type": [
              "string",
              "null"
            ]
          },
          "reporter": {
            "description": "A turtle or link variable, or a reporter with no inputs, run in the agent's context. It may only read.",
            "type": "string"
          }
        },
        "required": [
          "agents",
          "reporter",
          "label"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "The hover lines of a model's code.",
    "properties": {
      "leftover": {
        "items": {
          "$ref": "#/$defs/HoverLeftover"
        },
        "type": "array"
      },
      "rows": {
        "items": {
          "$ref": "#/$defs/HoverRow"
        },
        "type": "array"
      }
    },
    "required": [
      "rows",
      "leftover"
    ],
    "title": "HoverDoc",
    "type": "object"
  }
}
```

</details>

### `model.add_view_hover`

Adds a row to the hover and tap cards (a `; @view-hover ...` comment line in the model's code): which agents (`turtles`, `links` or a breed's plural name), the variable or read-only reporter to show, its label, and optionally a note and digits after the point. Only these comment lines change: the model's own code and results never do. See model.view_hover for what is there.

Categories: edit.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `row` (HoverRow): The row to add.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "HoverRow": {
        "additionalProperties": false,
        "description": "One row of a card.",
        "properties": {
          "agents": {
            "description": "`turtles`, `links`, a breed's plural name, or `patches` (read, but no card is drawn for patches). Lower case.",
            "type": "string"
          },
          "decimals": {
            "default": null,
            "description": "Digits after the point (0 to 10), asked for as `precision (<reporter>) <n>`.",
            "format": "uint8",
            "maximum": 255,
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "label": {
            "description": "The words before the value on the card.",
            "type": "string"
          },
          "note": {
            "default": null,
            "description": "Small text after the value, such as units.",
            "type": [
              "string",
              "null"
            ]
          },
          "reporter": {
            "description": "A turtle or link variable, or a reporter with no inputs, run in the agent's context. It may only read.",
            "type": "string"
          }
        },
        "required": [
          "agents",
          "reporter",
          "label"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left out.",
        "type": [
          "string",
          "null"
        ]
      },
      "row": {
        "$ref": "#/$defs/HoverRow",
        "description": "The row to add."
      }
    },
    "required": [
      "row"
    ],
    "title": "AddViewHoverParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `model.remove_view_hover`

Removes one row of the hover and tap cards (see model.view_hover for the numbers). Only the hover comment lines change.

Categories: edit.

Parameters:

- `index` (integer): Which row, counting from 0 in the order model.view_hover lists them.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "index": {
        "description": "Which row, counting from 0 in the order model.view_hover lists them.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left out.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "index"
    ],
    "title": "RemoveViewHoverParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `llm_bridge.add`

Adds the Logos LLM bridge to the model: writes logos-llm.nls, logos_llm.py and logos-llm.toml next to it, lists them in logos.toml, and adds the bridge to the code's extensions and __includes.

Categories: edit.

Parameters:

- `agent_type` (string, optional): A first agent type, such as a breed's name.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `provider` (ProviderSettings, optional): The provider every agent type uses unless it has its own.

Result: AddResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "ProviderSettings": {
        "description": "A chat provider's settings, for every agent type or one.",
        "properties": {
          "address": {
            "default": "",
            "description": "Ollama's address or an OpenAI-compatible server's; empty for the provider's own.",
            "type": "string"
          },
          "addressInput": {
            "default": "",
            "description": "The interface input box whose value overrides the address.",
            "type": "string"
          },
          "key": {
            "default": "",
            "description": "The environment variable holding the key; empty for the kind's default name.",
            "type": "string"
          },
          "kind": {
            "default": "",
            "description": "`anthropic`, `openai` or `ollama`.",
            "type": "string"
          },
          "maxTokens": {
            "default": null,
            "format": "uint32",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "model": {
            "default": "",
            "type": "string"
          },
          "temperature": {
            "default": null,
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          }
        },
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "agent_type": {
        "default": null,
        "description": "A first agent type, such as a breed's name.",
        "type": [
          "string",
          "null"
        ]
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "provider": {
        "anyOf": [
          {
            "$ref": "#/$defs/ProviderSettings"
          },
          {
            "type": "null"
          }
        ],
        "default": null,
        "description": "The provider every agent type uses unless it has its own."
      }
    },
    "title": "AddParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "Added": {
        "description": "What adding the bridge to a model's folder does.",
        "properties": {
          "kept": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "listed": {
            "description": "Files listed in `logos.toml`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "written": {
            "description": "Files written; existing files are kept.",
            "items": {
              "type": "string"
            },
            "type": "array"
          }
        },
        "required": [
          "written",
          "kept",
          "listed"
        ],
        "type": "object"
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "$ref": "#/$defs/Added"
      }
    },
    "required": [
      "change",
      "files"
    ],
    "title": "AddResult",
    "type": "object"
  }
}
```

</details>

### `llm_bridge.settings`

Reads the Logos LLM bridge's settings (logos-llm.toml): providers, agent types with their prompts and responses, messages and decisions, and whether the keys they need are set.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: BridgeState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "SettingsParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "AgentType": {
        "description": "How an agent type uses the bridge: its prompt, memory and response.",
        "properties": {
          "default": {
            "default": null,
            "description": "The value when the reply can't be read and the rule is `default`.",
            "type": [
              "string",
              "null"
            ]
          },
          "fields": {
            "default": [],
            "description": "For `json`: the reply's keys, set as the agent's variables of the same names.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "memory": {
            "default": 0,
            "description": "Past turns each agent keeps.",
            "format": "uint32",
            "minimum": 0,
            "type": "integer"
          },
          "onFailure": {
            "default": "",
            "description": "`retry`, `default` or `stop`.",
            "type": "string"
          },
          "options": {
            "default": [],
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "prompt": {
            "default": "",
            "description": "With model reporters in brackets, such as `[food-storage]`.",
            "type": "string"
          },
          "provider": {
            "anyOf": [
              {
                "$ref": "#/$defs/ProviderSettings"
              },
              {
                "type": "null"
              }
            ],
            "default": null,
            "description": "This agent type's own provider, when it differs from the shared one."
          },
          "range": {
            "default": null,
            "maxItems": 2,
            "minItems": 2,
            "prefixItems": [
              {
                "format": "double",
                "type": "number"
              },
              {
                "format": "double",
                "type": "number"
              }
            ],
            "type": [
              "array",
              "null"
            ]
          },
          "response": {
            "default": "",
            "description": "`text`, `choice`, `number` or `json`.",
            "type": "string"
          },
          "retries": {
            "default": 0,
            "format": "uint32",
            "minimum": 0,
            "type": "integer"
          },
          "system": {
            "default": "",
            "type": "string"
          }
        },
        "type": "object"
      },
      "BridgeSettings": {
        "description": "`logos-llm.toml`.",
        "properties": {
          "agents": {
            "additionalProperties": {
              "$ref": "#/$defs/AgentType"
            },
            "default": {},
            "description": "By agent type: a breed's name, `turtles`, `patches` or `observer`.",
            "type": "object"
          },
          "decisions": {
            "additionalProperties": {
              "$ref": "#/$defs/Decision"
            },
            "default": {},
            "type": "object"
          },
          "messages": {
            "additionalProperties": {
              "items": {
                "type": "string"
              },
              "type": "array"
            },
            "default": {},
            "description": "Which agent types may send messages to which.",
            "type": "object"
          },
          "provider": {
            "$ref": "#/$defs/ProviderSettings",
            "default": {
              "address": "",
              "addressInput": "",
              "key": "",
              "kind": "",
              "maxTokens": null,
              "model": "",
              "temperature": null
            }
          }
        },
        "type": "object"
      },
      "Decision": {
        "description": "A decision the user defines.",
        "properties": {
          "address": {
            "default": "",
            "description": "The decision API's address (a Microsoft Foundry endpoint); empty for the provider's own.",
            "type": "string"
          },
          "agents": {
            "default": [],
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "instructions": {
            "default": "",
            "type": "string"
          },
          "kind": {
            "default": "",
            "description": "`choice`, `predicate` or `score`.",
            "type": "string"
          },
          "model": {
            "default": "",
            "type": "string"
          },
          "options": {
            "default": [],
            "description": "A choice's options or a score's levels, in order.",
            "items": {
              "$ref": "#/$defs/DecisionOption"
            },
            "type": "array"
          },
          "pick": {
            "default": "",
            "description": "`top` (the most probable option) or `sample` (NetLogo picks with the model's random\nnumbers).",
            "type": "string"
          },
          "provider": {
            "default": "",
            "description": "`jev`, `openai-decisions`, `microsoft-decision`, or `chat` (the agent type's chat model).",
            "type": "string"
          },
          "situation": {
            "default": "",
            "description": "A prompt template with model reporters in brackets.",
            "type": "string"
          }
        },
        "type": "object"
      },
      "DecisionOption": {
        "properties": {
          "description": {
            "default": "",
            "type": "string"
          },
          "name": {
            "default": "",
            "type": "string"
          }
        },
        "type": "object"
      },
      "KeyState": {
        "properties": {
          "name": {
            "type": "string"
          },
          "set": {
            "description": "Whether a run would get a value for it (project or user scope, or the environment).",
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "set"
        ],
        "type": "object"
      },
      "ProviderSettings": {
        "description": "A chat provider's settings, for every agent type or one.",
        "properties": {
          "address": {
            "default": "",
            "description": "Ollama's address or an OpenAI-compatible server's; empty for the provider's own.",
            "type": "string"
          },
          "addressInput": {
            "default": "",
            "description": "The interface input box whose value overrides the address.",
            "type": "string"
          },
          "key": {
            "default": "",
            "description": "The environment variable holding the key; empty for the kind's default name.",
            "type": "string"
          },
          "kind": {
            "default": "",
            "description": "`anthropic`, `openai` or `ollama`.",
            "type": "string"
          },
          "maxTokens": {
            "default": null,
            "format": "uint32",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "model": {
            "default": "",
            "type": "string"
          },
          "temperature": {
            "default": null,
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          }
        },
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "included": {
        "description": "Whether the code includes `logos-llm.nls` and the `py` extension.",
        "type": "boolean"
      },
      "keys": {
        "description": "The keys the settings need and whether each is set (values never leave the store).",
        "items": {
          "$ref": "#/$defs/KeyState"
        },
        "type": "array"
      },
      "present": {
        "description": "Whether the model's folder has the bridge's settings file.",
        "type": "boolean"
      },
      "settings": {
        "$ref": "#/$defs/BridgeSettings"
      }
    },
    "required": [
      "present",
      "included",
      "settings",
      "keys"
    ],
    "title": "BridgeState",
    "type": "object"
  }
}
```

</details>

### `llm_bridge.set_settings`

Writes the Logos LLM bridge's settings (logos-llm.toml), replacing them. Keys are never stored there.

Categories: edit.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `settings` (BridgeSettings)

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "AgentType": {
        "description": "How an agent type uses the bridge: its prompt, memory and response.",
        "properties": {
          "default": {
            "default": null,
            "description": "The value when the reply can't be read and the rule is `default`.",
            "type": [
              "string",
              "null"
            ]
          },
          "fields": {
            "default": [],
            "description": "For `json`: the reply's keys, set as the agent's variables of the same names.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "memory": {
            "default": 0,
            "description": "Past turns each agent keeps.",
            "format": "uint32",
            "minimum": 0,
            "type": "integer"
          },
          "onFailure": {
            "default": "",
            "description": "`retry`, `default` or `stop`.",
            "type": "string"
          },
          "options": {
            "default": [],
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "prompt": {
            "default": "",
            "description": "With model reporters in brackets, such as `[food-storage]`.",
            "type": "string"
          },
          "provider": {
            "anyOf": [
              {
                "$ref": "#/$defs/ProviderSettings"
              },
              {
                "type": "null"
              }
            ],
            "default": null,
            "description": "This agent type's own provider, when it differs from the shared one."
          },
          "range": {
            "default": null,
            "maxItems": 2,
            "minItems": 2,
            "prefixItems": [
              {
                "format": "double",
                "type": "number"
              },
              {
                "format": "double",
                "type": "number"
              }
            ],
            "type": [
              "array",
              "null"
            ]
          },
          "response": {
            "default": "",
            "description": "`text`, `choice`, `number` or `json`.",
            "type": "string"
          },
          "retries": {
            "default": 0,
            "format": "uint32",
            "minimum": 0,
            "type": "integer"
          },
          "system": {
            "default": "",
            "type": "string"
          }
        },
        "type": "object"
      },
      "BridgeSettings": {
        "description": "`logos-llm.toml`.",
        "properties": {
          "agents": {
            "additionalProperties": {
              "$ref": "#/$defs/AgentType"
            },
            "default": {},
            "description": "By agent type: a breed's name, `turtles`, `patches` or `observer`.",
            "type": "object"
          },
          "decisions": {
            "additionalProperties": {
              "$ref": "#/$defs/Decision"
            },
            "default": {},
            "type": "object"
          },
          "messages": {
            "additionalProperties": {
              "items": {
                "type": "string"
              },
              "type": "array"
            },
            "default": {},
            "description": "Which agent types may send messages to which.",
            "type": "object"
          },
          "provider": {
            "$ref": "#/$defs/ProviderSettings",
            "default": {
              "address": "",
              "addressInput": "",
              "key": "",
              "kind": "",
              "maxTokens": null,
              "model": "",
              "temperature": null
            }
          }
        },
        "type": "object"
      },
      "Decision": {
        "description": "A decision the user defines.",
        "properties": {
          "address": {
            "default": "",
            "description": "The decision API's address (a Microsoft Foundry endpoint); empty for the provider's own.",
            "type": "string"
          },
          "agents": {
            "default": [],
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "instructions": {
            "default": "",
            "type": "string"
          },
          "kind": {
            "default": "",
            "description": "`choice`, `predicate` or `score`.",
            "type": "string"
          },
          "model": {
            "default": "",
            "type": "string"
          },
          "options": {
            "default": [],
            "description": "A choice's options or a score's levels, in order.",
            "items": {
              "$ref": "#/$defs/DecisionOption"
            },
            "type": "array"
          },
          "pick": {
            "default": "",
            "description": "`top` (the most probable option) or `sample` (NetLogo picks with the model's random\nnumbers).",
            "type": "string"
          },
          "provider": {
            "default": "",
            "description": "`jev`, `openai-decisions`, `microsoft-decision`, or `chat` (the agent type's chat model).",
            "type": "string"
          },
          "situation": {
            "default": "",
            "description": "A prompt template with model reporters in brackets.",
            "type": "string"
          }
        },
        "type": "object"
      },
      "DecisionOption": {
        "properties": {
          "description": {
            "default": "",
            "type": "string"
          },
          "name": {
            "default": "",
            "type": "string"
          }
        },
        "type": "object"
      },
      "ProviderSettings": {
        "description": "A chat provider's settings, for every agent type or one.",
        "properties": {
          "address": {
            "default": "",
            "description": "Ollama's address or an OpenAI-compatible server's; empty for the provider's own.",
            "type": "string"
          },
          "addressInput": {
            "default": "",
            "description": "The interface input box whose value overrides the address.",
            "type": "string"
          },
          "key": {
            "default": "",
            "description": "The environment variable holding the key; empty for the kind's default name.",
            "type": "string"
          },
          "kind": {
            "default": "",
            "description": "`anthropic`, `openai` or `ollama`.",
            "type": "string"
          },
          "maxTokens": {
            "default": null,
            "format": "uint32",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "model": {
            "default": "",
            "type": "string"
          },
          "temperature": {
            "default": null,
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          }
        },
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "settings": {
        "$ref": "#/$defs/BridgeSettings"
      }
    },
    "required": [
      "settings"
    ],
    "title": "SetSettingsParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `behavior.list_paradigms`

List the 8 behavioral decision models and 5 interaction topologies (Part B).

Categories: read.

Parameters:

- none

Result: ParadigmCatalog

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "title": "EmptyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ParadigmDescriptor": {
        "properties": {
          "breedOwnVars": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "defaultReporters": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "description": {
            "type": "string"
          },
          "id": {
            "type": "string"
          },
          "kind": {
            "$ref": "#/$defs/ParadigmKind"
          },
          "label": {
            "type": "string"
          },
          "recommendedAnalyses": {
            "items": true,
            "type": "array"
          },
          "reference": {
            "type": "string"
          },
          "sliders": {
            "items": {
              "$ref": "#/$defs/SliderSpec"
            },
            "type": "array"
          }
        },
        "required": [
          "kind",
          "id",
          "label",
          "reference",
          "description",
          "breedOwnVars",
          "sliders",
          "defaultReporters",
          "recommendedAnalyses"
        ],
        "type": "object"
      },
      "ParadigmKind": {
        "enum": [
          "random-utility",
          "satisficing",
          "prospect-theory",
          "q-learning",
          "cultural-imitation",
          "consumat",
          "bounded-confidence",
          "planned-behavior"
        ],
        "type": "string"
      },
      "SliderSpec": {
        "properties": {
          "default": {
            "format": "double",
            "type": "number"
          },
          "max": {
            "format": "double",
            "type": "number"
          },
          "min": {
            "format": "double",
            "type": "number"
          },
          "name": {
            "type": "string"
          },
          "step": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "name",
          "min",
          "max",
          "default",
          "step"
        ],
        "type": "object"
      },
      "TopologyDescriptor": {
        "properties": {
          "description": {
            "type": "string"
          },
          "examplePeersExpr": {
            "type": "string"
          },
          "id": {
            "type": "string"
          },
          "kind": {
            "$ref": "#/$defs/TopologyKind"
          },
          "label": {
            "type": "string"
          },
          "sliders": {
            "items": {
              "$ref": "#/$defs/SliderSpec"
            },
            "type": "array"
          }
        },
        "required": [
          "kind",
          "id",
          "label",
          "description",
          "sliders",
          "examplePeersExpr"
        ],
        "type": "object"
      },
      "TopologyKind": {
        "enum": [
          "moore-radius",
          "von-neumann",
          "small-world",
          "scale-free",
          "mean-field"
        ],
        "type": "string"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "paradigms": {
        "items": {
          "$ref": "#/$defs/ParadigmDescriptor"
        },
        "type": "array"
      },
      "topologies": {
        "items": {
          "$ref": "#/$defs/TopologyDescriptor"
        },
        "type": "array"
      }
    },
    "required": [
      "paradigms",
      "topologies"
    ],
    "title": "ParadigmCatalog",
    "type": "object"
  }
}
```

</details>

### `behavior.read`

Read the project's behavior module settings (behavior.toml) and model wiring.

Categories: read.

Parameters:

- `model` (string, optional)

Result: BehaviorState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ActionOption": {
        "properties": {
          "attitude": {
            "type": [
              "string",
              "null"
            ]
          },
          "control": {
            "type": [
              "string",
              "null"
            ]
          },
          "name": {
            "type": "string"
          },
          "norm": {
            "type": [
              "string",
              "null"
            ]
          },
          "probability": {
            "type": [
              "string",
              "null"
            ]
          },
          "utility": {
            "default": "0",
            "type": "string"
          }
        },
        "required": [
          "name"
        ],
        "type": "object"
      },
      "BehaviorSettings": {
        "properties": {
          "breeds": {
            "additionalProperties": {
              "$ref": "#/$defs/BreedBehavior"
            },
            "default": {},
            "type": "object"
          },
          "names": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Names given otherwise because the model already used them: the usual name, then\nthe one given, such as `action = \"homesteads-action\"`.",
            "type": "object"
          }
        },
        "type": "object"
      },
      "BehaviorWiring": {
        "description": "Inspects where a model's code calls the 3-stage behavioral lifecycle procedures.",
        "properties": {
          "decideIn": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "hasGo": {
            "type": "boolean"
          },
          "hasSetup": {
            "type": "boolean"
          },
          "initIn": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "observeIn": {
            "items": {
              "type": "string"
            },
            "type": "array"
          }
        },
        "required": [
          "initIn",
          "decideIn",
          "observeIn",
          "hasSetup",
          "hasGo"
        ],
        "type": "object"
      },
      "BreedBehavior": {
        "properties": {
          "decisions": {
            "description": "Further decisions, each with its own options, decided by the breed's paradigm with its\nown memory (`[[breeds.<breed>.decisions]]`); `options` stays the breed's first decision.",
            "items": {
              "$ref": "#/$defs/BreedDecision"
            },
            "type": "array"
          },
          "enabled_paradigms": {
            "description": "Additional paradigms enabled for multi-paradigm tournaments or runtime chooser switching.",
            "items": {
              "$ref": "#/$defs/ParadigmKind"
            },
            "type": "array"
          },
          "heterogeneous_shares": {
            "additionalProperties": {
              "format": "double",
              "type": "number"
            },
            "description": "Population shares for `\"heterogeneous-mix\"` mode (e.g. `{\"satisficing\": 0.6, \"cultural-imitation\": 0.4}`).",
            "type": "object"
          },
          "options": {
            "default": [
              {
                "name": "cooperate",
                "utility": "1.0"
              },
              {
                "name": "defect",
                "utility": "0.5"
              }
            ],
            "items": {
              "$ref": "#/$defs/ActionOption"
            },
            "type": "array"
          },
          "paradigm": {
            "$ref": "#/$defs/ParadigmKind",
            "default": "random-utility"
          },
          "paradigm_switch_rate": {
            "description": "Optional per-tick probability that an agent in `\"heterogeneous-mix\"` mode adopts a higher-payoff peer's paradigm.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "parameters": {
            "additionalProperties": {
              "format": "double",
              "type": "number"
            },
            "type": "object"
          },
          "payoff_reporter": {
            "default": "0",
            "type": "string"
          },
          "reference_adaptation": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "satisfaction_reporter": {
            "type": [
              "string",
              "null"
            ]
          },
          "singular": {
            "type": [
              "string",
              "null"
            ]
          },
          "topology": {
            "$ref": "#/$defs/TopologyKind",
            "default": "moore-radius"
          },
          "uncertainty_reporter": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "BreedDecision": {
        "description": "A further decision of a breed: its own options and payoff, decided by the paradigm the\nagent follows for all its decisions. Its code is the first decision's with every name of the\ndecision's own made distinct ([`decision_names`]).",
        "properties": {
          "name": {
            "default": "",
            "type": "string"
          },
          "options": {
            "default": [],
            "items": {
              "$ref": "#/$defs/ActionOption"
            },
            "type": "array"
          },
          "payoff_reporter": {
            "description": "What the decision earns, for the model's call to its observe procedure.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "BreedNames": {
        "description": "The names the model calls a breed's decision by.",
        "properties": {
          "action": {
            "description": "The agent variable that holds the choice.",
            "type": "string"
          },
          "decide": {
            "type": "string"
          },
          "init": {
            "type": "string"
          },
          "observe": {
            "type": "string"
          },
          "paradigm": {
            "description": "The paradigm chooser.",
            "type": "string"
          }
        },
        "required": [
          "init",
          "decide",
          "observe",
          "paradigm",
          "action"
        ],
        "type": "object"
      },
      "ParadigmKind": {
        "enum": [
          "random-utility",
          "satisficing",
          "prospect-theory",
          "q-learning",
          "cultural-imitation",
          "consumat",
          "bounded-confidence",
          "planned-behavior"
        ],
        "type": "string"
      },
      "SliderSpec": {
        "properties": {
          "default": {
            "format": "double",
            "type": "number"
          },
          "max": {
            "format": "double",
            "type": "number"
          },
          "min": {
            "format": "double",
            "type": "number"
          },
          "name": {
            "type": "string"
          },
          "step": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "name",
          "min",
          "max",
          "default",
          "step"
        ],
        "type": "object"
      },
      "TopologyKind": {
        "enum": [
          "moore-radius",
          "von-neumann",
          "small-world",
          "scale-free",
          "mean-field"
        ],
        "type": "string"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "files": {
        "description": "The settings file and the generated code's file.",
        "items": {
          "type": "string"
        },
        "maxItems": 2,
        "minItems": 2,
        "type": "array"
      },
      "included": {
        "type": "boolean"
      },
      "legacy": {
        "description": "Whether the model still has the library's names from before the rename (`logos-...`), which\nModel > Agent behavior... offers to rename ([`plan_rename`]).",
        "type": "boolean"
      },
      "names": {
        "additionalProperties": {
          "$ref": "#/$defs/BreedNames"
        },
        "description": "Each configured breed's procedures and chooser, by the names the model uses.",
        "type": "object"
      },
      "observerReporters": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "present": {
        "type": "boolean"
      },
      "renamable": {
        "description": "The libraries whose names from before the rename the model still has (\"behavior\", \"ecology\"),\nwhich [`plan_rename`] renames together.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "replicate": {
        "description": "The variable that numbers a tournament's replicates.",
        "type": "string"
      },
      "requiredSliders": {
        "items": {
          "$ref": "#/$defs/SliderSpec"
        },
        "type": "array"
      },
      "settings": {
        "$ref": "#/$defs/BehaviorSettings"
      },
      "wiring": {
        "$ref": "#/$defs/BehaviorWiring"
      }
    },
    "required": [
      "present",
      "included",
      "settings",
      "wiring",
      "requiredSliders",
      "observerReporters",
      "legacy",
      "renamable",
      "files",
      "names",
      "replicate"
    ],
    "title": "BehaviorState",
    "type": "object"
  }
}
```

</details>

### `behavior.apply`

Apply behavior module settings: write behavior.toml & behavior.nls and wire <model>.nlogox.

Categories: edit.

Parameters:

- `add_widgets` (boolean, optional): Whether to automatically create missing Interface sliders and paradigm choosers.
- `breed` (string, optional): Target breed to configure (used when `settings` is omitted or to upsert a single breed).
- `config` (BreedBehavior, optional): Single-breed behavior configuration to upsert into `logos-behavior.toml`.
- `model` (string, optional)
- `settings` (BehaviorSettings, optional): Full `BehaviorSettings` table (when replacing or configuring multiple breeds at once).

Result: BehaviorApplyOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "ActionOption": {
        "properties": {
          "attitude": {
            "type": [
              "string",
              "null"
            ]
          },
          "control": {
            "type": [
              "string",
              "null"
            ]
          },
          "name": {
            "type": "string"
          },
          "norm": {
            "type": [
              "string",
              "null"
            ]
          },
          "probability": {
            "type": [
              "string",
              "null"
            ]
          },
          "utility": {
            "default": "0",
            "type": "string"
          }
        },
        "required": [
          "name"
        ],
        "type": "object"
      },
      "BehaviorSettings": {
        "properties": {
          "breeds": {
            "additionalProperties": {
              "$ref": "#/$defs/BreedBehavior"
            },
            "default": {},
            "type": "object"
          },
          "names": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Names given otherwise because the model already used them: the usual name, then\nthe one given, such as `action = \"homesteads-action\"`.",
            "type": "object"
          }
        },
        "type": "object"
      },
      "BreedBehavior": {
        "properties": {
          "decisions": {
            "description": "Further decisions, each with its own options, decided by the breed's paradigm with its\nown memory (`[[breeds.<breed>.decisions]]`); `options` stays the breed's first decision.",
            "items": {
              "$ref": "#/$defs/BreedDecision"
            },
            "type": "array"
          },
          "enabled_paradigms": {
            "description": "Additional paradigms enabled for multi-paradigm tournaments or runtime chooser switching.",
            "items": {
              "$ref": "#/$defs/ParadigmKind"
            },
            "type": "array"
          },
          "heterogeneous_shares": {
            "additionalProperties": {
              "format": "double",
              "type": "number"
            },
            "description": "Population shares for `\"heterogeneous-mix\"` mode (e.g. `{\"satisficing\": 0.6, \"cultural-imitation\": 0.4}`).",
            "type": "object"
          },
          "options": {
            "default": [
              {
                "name": "cooperate",
                "utility": "1.0"
              },
              {
                "name": "defect",
                "utility": "0.5"
              }
            ],
            "items": {
              "$ref": "#/$defs/ActionOption"
            },
            "type": "array"
          },
          "paradigm": {
            "$ref": "#/$defs/ParadigmKind",
            "default": "random-utility"
          },
          "paradigm_switch_rate": {
            "description": "Optional per-tick probability that an agent in `\"heterogeneous-mix\"` mode adopts a higher-payoff peer's paradigm.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "parameters": {
            "additionalProperties": {
              "format": "double",
              "type": "number"
            },
            "type": "object"
          },
          "payoff_reporter": {
            "default": "0",
            "type": "string"
          },
          "reference_adaptation": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "satisfaction_reporter": {
            "type": [
              "string",
              "null"
            ]
          },
          "singular": {
            "type": [
              "string",
              "null"
            ]
          },
          "topology": {
            "$ref": "#/$defs/TopologyKind",
            "default": "moore-radius"
          },
          "uncertainty_reporter": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "BreedDecision": {
        "description": "A further decision of a breed: its own options and payoff, decided by the paradigm the\nagent follows for all its decisions. Its code is the first decision's with every name of the\ndecision's own made distinct ([`decision_names`]).",
        "properties": {
          "name": {
            "default": "",
            "type": "string"
          },
          "options": {
            "default": [],
            "items": {
              "$ref": "#/$defs/ActionOption"
            },
            "type": "array"
          },
          "payoff_reporter": {
            "description": "What the decision earns, for the model's call to its observe procedure.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "ParadigmKind": {
        "enum": [
          "random-utility",
          "satisficing",
          "prospect-theory",
          "q-learning",
          "cultural-imitation",
          "consumat",
          "bounded-confidence",
          "planned-behavior"
        ],
        "type": "string"
      },
      "TopologyKind": {
        "enum": [
          "moore-radius",
          "von-neumann",
          "small-world",
          "scale-free",
          "mean-field"
        ],
        "type": "string"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "add_widgets": {
        "default": true,
        "description": "Whether to automatically create missing Interface sliders and paradigm choosers.",
        "type": "boolean"
      },
      "breed": {
        "default": null,
        "description": "Target breed to configure (used when `settings` is omitted or to upsert a single breed).",
        "type": [
          "string",
          "null"
        ]
      },
      "config": {
        "anyOf": [
          {
            "$ref": "#/$defs/BreedBehavior"
          },
          {
            "type": "null"
          }
        ],
        "default": null,
        "description": "Single-breed behavior configuration to upsert into `logos-behavior.toml`."
      },
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      },
      "settings": {
        "anyOf": [
          {
            "$ref": "#/$defs/BehaviorSettings"
          },
          {
            "type": "null"
          }
        ],
        "default": null,
        "description": "Full `BehaviorSettings` table (when replacing or configuring multiple breeds at once)."
      }
    },
    "title": "BehaviorApplyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "ActionOption": {
        "properties": {
          "attitude": {
            "type": [
              "string",
              "null"
            ]
          },
          "control": {
            "type": [
              "string",
              "null"
            ]
          },
          "name": {
            "type": "string"
          },
          "norm": {
            "type": [
              "string",
              "null"
            ]
          },
          "probability": {
            "type": [
              "string",
              "null"
            ]
          },
          "utility": {
            "default": "0",
            "type": "string"
          }
        },
        "required": [
          "name"
        ],
        "type": "object"
      },
      "AddedFile": {
        "properties": {
          "name": {
            "type": "string"
          },
          "wrote": {
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "wrote"
        ],
        "type": "object"
      },
      "BehaviorSettings": {
        "properties": {
          "breeds": {
            "additionalProperties": {
              "$ref": "#/$defs/BreedBehavior"
            },
            "default": {},
            "type": "object"
          },
          "names": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Names given otherwise because the model already used them: the usual name, then\nthe one given, such as `action = \"homesteads-action\"`.",
            "type": "object"
          }
        },
        "type": "object"
      },
      "BehaviorState": {
        "properties": {
          "files": {
            "description": "The settings file and the generated code's file.",
            "items": {
              "type": "string"
            },
            "maxItems": 2,
            "minItems": 2,
            "type": "array"
          },
          "included": {
            "type": "boolean"
          },
          "legacy": {
            "description": "Whether the model still has the library's names from before the rename (`logos-...`), which\nModel > Agent behavior... offers to rename ([`plan_rename`]).",
            "type": "boolean"
          },
          "names": {
            "additionalProperties": {
              "$ref": "#/$defs/BreedNames"
            },
            "description": "Each configured breed's procedures and chooser, by the names the model uses.",
            "type": "object"
          },
          "observerReporters": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "present": {
            "type": "boolean"
          },
          "renamable": {
            "description": "The libraries whose names from before the rename the model still has (\"behavior\", \"ecology\"),\nwhich [`plan_rename`] renames together.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "replicate": {
            "description": "The variable that numbers a tournament's replicates.",
            "type": "string"
          },
          "requiredSliders": {
            "items": {
              "$ref": "#/$defs/SliderSpec"
            },
            "type": "array"
          },
          "settings": {
            "$ref": "#/$defs/BehaviorSettings"
          },
          "wiring": {
            "$ref": "#/$defs/BehaviorWiring"
          }
        },
        "required": [
          "present",
          "included",
          "settings",
          "wiring",
          "requiredSliders",
          "observerReporters",
          "legacy",
          "renamable",
          "files",
          "names",
          "replicate"
        ],
        "type": "object"
      },
      "BehaviorWiring": {
        "description": "Inspects where a model's code calls the 3-stage behavioral lifecycle procedures.",
        "properties": {
          "decideIn": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "hasGo": {
            "type": "boolean"
          },
          "hasSetup": {
            "type": "boolean"
          },
          "initIn": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "observeIn": {
            "items": {
              "type": "string"
            },
            "type": "array"
          }
        },
        "required": [
          "initIn",
          "decideIn",
          "observeIn",
          "hasSetup",
          "hasGo"
        ],
        "type": "object"
      },
      "BreedBehavior": {
        "properties": {
          "decisions": {
            "description": "Further decisions, each with its own options, decided by the breed's paradigm with its\nown memory (`[[breeds.<breed>.decisions]]`); `options` stays the breed's first decision.",
            "items": {
              "$ref": "#/$defs/BreedDecision"
            },
            "type": "array"
          },
          "enabled_paradigms": {
            "description": "Additional paradigms enabled for multi-paradigm tournaments or runtime chooser switching.",
            "items": {
              "$ref": "#/$defs/ParadigmKind"
            },
            "type": "array"
          },
          "heterogeneous_shares": {
            "additionalProperties": {
              "format": "double",
              "type": "number"
            },
            "description": "Population shares for `\"heterogeneous-mix\"` mode (e.g. `{\"satisficing\": 0.6, \"cultural-imitation\": 0.4}`).",
            "type": "object"
          },
          "options": {
            "default": [
              {
                "name": "cooperate",
                "utility": "1.0"
              },
              {
                "name": "defect",
                "utility": "0.5"
              }
            ],
            "items": {
              "$ref": "#/$defs/ActionOption"
            },
            "type": "array"
          },
          "paradigm": {
            "$ref": "#/$defs/ParadigmKind",
            "default": "random-utility"
          },
          "paradigm_switch_rate": {
            "description": "Optional per-tick probability that an agent in `\"heterogeneous-mix\"` mode adopts a higher-payoff peer's paradigm.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "parameters": {
            "additionalProperties": {
              "format": "double",
              "type": "number"
            },
            "type": "object"
          },
          "payoff_reporter": {
            "default": "0",
            "type": "string"
          },
          "reference_adaptation": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "satisfaction_reporter": {
            "type": [
              "string",
              "null"
            ]
          },
          "singular": {
            "type": [
              "string",
              "null"
            ]
          },
          "topology": {
            "$ref": "#/$defs/TopologyKind",
            "default": "moore-radius"
          },
          "uncertainty_reporter": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "BreedDecision": {
        "description": "A further decision of a breed: its own options and payoff, decided by the paradigm the\nagent follows for all its decisions. Its code is the first decision's with every name of the\ndecision's own made distinct ([`decision_names`]).",
        "properties": {
          "name": {
            "default": "",
            "type": "string"
          },
          "options": {
            "default": [],
            "items": {
              "$ref": "#/$defs/ActionOption"
            },
            "type": "array"
          },
          "payoff_reporter": {
            "description": "What the decision earns, for the model's call to its observe procedure.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "BreedNames": {
        "description": "The names the model calls a breed's decision by.",
        "properties": {
          "action": {
            "description": "The agent variable that holds the choice.",
            "type": "string"
          },
          "decide": {
            "type": "string"
          },
          "init": {
            "type": "string"
          },
          "observe": {
            "type": "string"
          },
          "paradigm": {
            "description": "The paradigm chooser.",
            "type": "string"
          }
        },
        "required": [
          "init",
          "decide",
          "observe",
          "paradigm",
          "action"
        ],
        "type": "object"
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      },
      "ParadigmKind": {
        "enum": [
          "random-utility",
          "satisficing",
          "prospect-theory",
          "q-learning",
          "cultural-imitation",
          "consumat",
          "bounded-confidence",
          "planned-behavior"
        ],
        "type": "string"
      },
      "SliderSpec": {
        "properties": {
          "default": {
            "format": "double",
            "type": "number"
          },
          "max": {
            "format": "double",
            "type": "number"
          },
          "min": {
            "format": "double",
            "type": "number"
          },
          "name": {
            "type": "string"
          },
          "step": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "name",
          "min",
          "max",
          "default",
          "step"
        ],
        "type": "object"
      },
      "TopologyKind": {
        "enum": [
          "moore-radius",
          "von-neumann",
          "small-world",
          "scale-free",
          "mean-field"
        ],
        "type": "string"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "addedWidgets": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "items": {
          "$ref": "#/$defs/AddedFile"
        },
        "type": "array"
      },
      "observerReporters": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "state": {
        "$ref": "#/$defs/BehaviorState"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "files",
      "addedWidgets",
      "observerReporters",
      "state",
      "change",
      "summary"
    ],
    "title": "BehaviorApplyOutput",
    "type": "object"
  }
}
```

</details>

### `behavior.tournament`

Configure a multi-decision-model tournament BehaviorSpace experiment sweeping <breed>-paradigm across selected decision models.

Categories: edit.

Parameters:

- `breed` (string, optional)
- `experiment_name` (string, optional)
- `heterogeneous_shares` (object, optional)
- `include_heterogeneous_mix` (boolean, optional)
- `model` (string, optional)
- `paradigms` (list of ParadigmKind, optional)
- `primary_metric` (string, optional)
- `repetitions` (integer, optional)
- `time_limit` (integer, optional)

Result: BehaviorTournamentOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "ParadigmKind": {
        "enum": [
          "random-utility",
          "satisficing",
          "prospect-theory",
          "q-learning",
          "cultural-imitation",
          "consumat",
          "bounded-confidence",
          "planned-behavior"
        ],
        "type": "string"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "breed": {
        "default": "turtles",
        "type": "string"
      },
      "experiment_name": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      },
      "heterogeneous_shares": {
        "additionalProperties": {
          "format": "double",
          "type": "number"
        },
        "default": {},
        "type": "object"
      },
      "include_heterogeneous_mix": {
        "default": false,
        "type": "boolean"
      },
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      },
      "paradigms": {
        "default": [
          "random-utility",
          "satisficing",
          "cultural-imitation"
        ],
        "items": {
          "$ref": "#/$defs/ParadigmKind"
        },
        "type": "array"
      },
      "primary_metric": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      },
      "repetitions": {
        "default": 10,
        "format": "uint32",
        "minimum": 0,
        "type": "integer"
      },
      "time_limit": {
        "default": 100,
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      }
    },
    "title": "BehaviorTournamentParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "analyses": {
        "items": true,
        "type": "array"
      },
      "change": {
        "$ref": "#/$defs/Change"
      },
      "experiment": {
        "type": "string"
      },
      "metrics": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      },
      "sweptParadigms": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "variable": {
        "type": "string"
      }
    },
    "required": [
      "experiment",
      "variable",
      "sweptParadigms",
      "metrics",
      "analyses",
      "change",
      "summary"
    ],
    "title": "BehaviorTournamentOutput",
    "type": "object"
  }
}
```

</details>

### `behavior.rename`

Rename the agent behavior and ecology libraries' names in a model made before they described what they are (logos-action, logos-epsilon, logos-wind-erosion): in its code, Interface, experiments, <model>.experiments.toml and its notebooks, with behavior.toml and behavior.nls, ecology.toml and ecology.nls regenerated, and <model>.renamed.json, the map from old names to new that results saved before are read with.

Categories: edit.

Parameters:

- `model` (string, optional)

Result: BehaviorRenameOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "BehaviorRenameParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "description": "The files beside the model that were changed or added.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "left": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "names": {
        "additionalProperties": {
          "type": "string"
        },
        "type": "object"
      },
      "skipped": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "names",
      "files",
      "skipped",
      "left",
      "change",
      "summary"
    ],
    "title": "BehaviorRenameOutput",
    "type": "object"
  }
}
```

</details>

### `ecology.list_models`

List the ecological process library's process kinds and their models: wind erosion (the WEQ's first steps with Chepil's monthly climatic factor, RWEQ, and four saltation flux laws) and soil quality (Janssen 2010), with each model's reference, inputs, parameters and assumptions.

Categories: read.

Parameters:

- none

Result: EcologyCatalog

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "title": "EmptyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "InputSpec": {
        "description": "A named input of a process kind: what it means, its units, and the placeholder used when the\nhost doesn't map it.",
        "properties": {
          "default": {
            "description": "A placeholder NetLogo expression, not a fact about any place.",
            "type": "string"
          },
          "description": {
            "type": "string"
          },
          "name": {
            "type": "string"
          },
          "unit": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "unit",
          "description",
          "default"
        ],
        "type": "object"
      },
      "KindDescriptor": {
        "properties": {
          "description": {
            "type": "string"
          },
          "inputs": {
            "items": {
              "$ref": "#/$defs/InputSpec"
            },
            "type": "array"
          },
          "kind": {
            "$ref": "#/$defs/ProcessKind"
          },
          "label": {
            "type": "string"
          },
          "models": {
            "items": {
              "$ref": "#/$defs/ModelDescriptor"
            },
            "type": "array"
          },
          "quantity": {
            "description": "What its models report each step (`loss` or `change`) and in what units.",
            "type": "string"
          },
          "unit": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "label",
          "description",
          "quantity",
          "unit",
          "inputs",
          "models"
        ],
        "type": "object"
      },
      "ModelDescriptor": {
        "properties": {
          "assumptions": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "description": {
            "type": "string"
          },
          "id": {
            "$ref": "#/$defs/ProcessModel"
          },
          "inputs": {
            "description": "The inputs it reads (see the kind's inputs for units).",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "kind": {
            "$ref": "#/$defs/ProcessKind"
          },
          "label": {
            "type": "string"
          },
          "parameters": {
            "items": {
              "$ref": "#/$defs/ParameterSpec"
            },
            "type": "array"
          },
          "reference": {
            "type": "string"
          }
        },
        "required": [
          "id",
          "kind",
          "label",
          "reference",
          "description",
          "assumptions",
          "inputs",
          "parameters"
        ],
        "type": "object"
      },
      "ParameterSpec": {
        "description": "A model parameter: its Interface slider and where its default comes from.",
        "properties": {
          "default": {
            "format": "double",
            "type": "number"
          },
          "description": {
            "type": "string"
          },
          "max": {
            "format": "double",
            "type": "number"
          },
          "min": {
            "format": "double",
            "type": "number"
          },
          "name": {
            "type": "string"
          },
          "source": {
            "type": "string"
          },
          "step": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "name",
          "min",
          "max",
          "default",
          "step",
          "description",
          "source"
        ],
        "type": "object"
      },
      "ProcessKind": {
        "enum": [
          "wind-erosion",
          "soil-quality"
        ],
        "type": "string"
      },
      "ProcessModel": {
        "enum": [
          "chepil-1962",
          "bagnold-1941",
          "owen-1964",
          "kawamura-1951",
          "white-1979",
          "rweq-1998",
          "janssen-2010-reversible",
          "janssen-2010-hysteresis",
          "janssen-2010-irreversible"
        ],
        "type": "string"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "kinds": {
        "items": {
          "$ref": "#/$defs/KindDescriptor"
        },
        "type": "array"
      }
    },
    "required": [
      "kinds"
    ],
    "title": "EcologyCatalog",
    "type": "object"
  }
}
```

</details>

### `ecology.read`

Read the project's ecological process settings (ecology.toml), where the model calls each process, and the inputs left unmapped.

Categories: read.

Parameters:

- `model` (string, optional)

Result: EcologyState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$defs": {
      "EcologySettings": {
        "properties": {
          "names": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Names given otherwise because the model already used them: the usual name, then\nthe one given.",
            "type": "object"
          },
          "processes": {
            "additionalProperties": {
              "$ref": "#/$defs/ProcessConfig"
            },
            "default": {},
            "type": "object"
          }
        },
        "type": "object"
      },
      "EcologyWiring": {
        "description": "Which procedures of the model's code call each process's step.",
        "properties": {
          "calledIn": {
            "additionalProperties": {
              "items": {
                "type": "string"
              },
              "type": "array"
            },
            "description": "Process name to the procedures that call `<process>-step`.",
            "type": "object"
          }
        },
        "required": [
          "calledIn"
        ],
        "type": "object"
      },
      "OutputMapping": {
        "description": "Where a process's result goes in the host model.",
        "properties": {
          "max": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "min": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "scale": {
            "default": "1",
            "description": "NetLogo expression: the variable's change per unit of the result (a loss is subtracted,\na change added).",
            "type": "string"
          },
          "variable": {
            "description": "The patch variable the result changes.",
            "type": "string"
          }
        },
        "required": [
          "variable"
        ],
        "type": "object"
      },
      "ProcessConfig": {
        "properties": {
          "inputs": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Input name to a NetLogo patch reporter giving it in the input's units.",
            "type": "object"
          },
          "kind": {
            "$ref": "#/$defs/ProcessKind",
            "default": "wind-erosion"
          },
          "model": {
            "$ref": "#/$defs/ProcessModel",
            "default": "owen-1964",
            "description": "The model the process runs."
          },
          "models": {
            "description": "More models compiled in, to switch with the chooser `logos-<process>-model` or compare in\na tournament.",
            "items": {
              "$ref": "#/$defs/ProcessModel"
            },
            "type": "array"
          },
          "output": {
            "anyOf": [
              {
                "$ref": "#/$defs/OutputMapping"
              },
              {
                "type": "null"
              }
            ]
          },
          "parameters": {
            "additionalProperties": {
              "format": "double",
              "type": "number"
            },
            "description": "Slider defaults other than the sourced ones.",
            "type": "object"
          }
        },
        "type": "object"
      },
      "ProcessKind": {
        "enum": [
          "wind-erosion",
          "soil-quality"
        ],
        "type": "string"
      },
      "ProcessModel": {
        "enum": [
          "chepil-1962",
          "bagnold-1941",
          "owen-1964",
          "kawamura-1951",
          "white-1979",
          "rweq-1998",
          "janssen-2010-reversible",
          "janssen-2010-hysteresis",
          "janssen-2010-irreversible"
        ],
        "type": "string"
      },
      "SliderSpec": {
        "properties": {
          "default": {
            "format": "double",
            "type": "number"
          },
          "max": {
            "format": "double",
            "type": "number"
          },
          "min": {
            "format": "double",
            "type": "number"
          },
          "name": {
            "type": "string"
          },
          "step": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "name",
          "min",
          "max",
          "default",
          "step"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "included": {
        "type": "boolean"
      },
      "observerReporters": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "present": {
        "type": "boolean"
      },
      "requiredSliders": {
        "items": {
          "$ref": "#/$defs/SliderSpec"
        },
        "type": "array"
      },
      "settings": {
        "$ref": "#/$defs/EcologySettings"
      },
      "unmappedInputs": {
        "additionalProperties": {
          "items": {
            "type": "string"
          },
          "type": "array"
        },
        "description": "Process name to the inputs left on their placeholders.",
        "type": "object"
      },
      "wiring": {
        "$ref": "#/$defs/EcologyWiring"
      }
    },
    "required": [
      "present",
      "included",
      "settings",
      "wiring",
      "requiredSliders",
      "observerReporters",
      "unmappedInputs"
    ],
    "title": "EcologyState",
    "type": "object"
  }
}
```

</details>

### `ecology.apply`

Apply ecological process settings: write ecology.toml and ecology.nls, and add the include, patch variables, parameter sliders and model choosers to <model>.nlogox.

Categories: edit.

Parameters:

- `add_widgets` (boolean, optional): Whether to add the parameters' sliders and the model choosers that are missing.
- `config` (ProcessConfig, optional): Its configuration.
- `model` (string, optional)
- `process` (string, optional): The process to add or replace (a NetLogo name such as `wind-erosion`).
- `settings` (EcologySettings, optional): The whole settings, replacing the file's.

Result: EcologyApplyOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "EcologySettings": {
        "properties": {
          "names": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Names given otherwise because the model already used them: the usual name, then\nthe one given.",
            "type": "object"
          },
          "processes": {
            "additionalProperties": {
              "$ref": "#/$defs/ProcessConfig"
            },
            "default": {},
            "type": "object"
          }
        },
        "type": "object"
      },
      "OutputMapping": {
        "description": "Where a process's result goes in the host model.",
        "properties": {
          "max": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "min": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "scale": {
            "default": "1",
            "description": "NetLogo expression: the variable's change per unit of the result (a loss is subtracted,\na change added).",
            "type": "string"
          },
          "variable": {
            "description": "The patch variable the result changes.",
            "type": "string"
          }
        },
        "required": [
          "variable"
        ],
        "type": "object"
      },
      "ProcessConfig": {
        "properties": {
          "inputs": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Input name to a NetLogo patch reporter giving it in the input's units.",
            "type": "object"
          },
          "kind": {
            "$ref": "#/$defs/ProcessKind",
            "default": "wind-erosion"
          },
          "model": {
            "$ref": "#/$defs/ProcessModel",
            "default": "owen-1964",
            "description": "The model the process runs."
          },
          "models": {
            "description": "More models compiled in, to switch with the chooser `logos-<process>-model` or compare in\na tournament.",
            "items": {
              "$ref": "#/$defs/ProcessModel"
            },
            "type": "array"
          },
          "output": {
            "anyOf": [
              {
                "$ref": "#/$defs/OutputMapping"
              },
              {
                "type": "null"
              }
            ]
          },
          "parameters": {
            "additionalProperties": {
              "format": "double",
              "type": "number"
            },
            "description": "Slider defaults other than the sourced ones.",
            "type": "object"
          }
        },
        "type": "object"
      },
      "ProcessKind": {
        "enum": [
          "wind-erosion",
          "soil-quality"
        ],
        "type": "string"
      },
      "ProcessModel": {
        "enum": [
          "chepil-1962",
          "bagnold-1941",
          "owen-1964",
          "kawamura-1951",
          "white-1979",
          "rweq-1998",
          "janssen-2010-reversible",
          "janssen-2010-hysteresis",
          "janssen-2010-irreversible"
        ],
        "type": "string"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "add_widgets": {
        "default": true,
        "description": "Whether to add the parameters' sliders and the model choosers that are missing.",
        "type": "boolean"
      },
      "config": {
        "anyOf": [
          {
            "$ref": "#/$defs/ProcessConfig"
          },
          {
            "type": "null"
          }
        ],
        "default": null,
        "description": "Its configuration."
      },
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      },
      "process": {
        "default": null,
        "description": "The process to add or replace (a NetLogo name such as `wind-erosion`).",
        "type": [
          "string",
          "null"
        ]
      },
      "settings": {
        "anyOf": [
          {
            "$ref": "#/$defs/EcologySettings"
          },
          {
            "type": "null"
          }
        ],
        "default": null,
        "description": "The whole settings, replacing the file's."
      }
    },
    "title": "EcologyApplyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "AddedFile": {
        "properties": {
          "name": {
            "type": "string"
          },
          "wrote": {
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "wrote"
        ],
        "type": "object"
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "EcologySettings": {
        "properties": {
          "names": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Names given otherwise because the model already used them: the usual name, then\nthe one given.",
            "type": "object"
          },
          "processes": {
            "additionalProperties": {
              "$ref": "#/$defs/ProcessConfig"
            },
            "default": {},
            "type": "object"
          }
        },
        "type": "object"
      },
      "EcologyState": {
        "properties": {
          "included": {
            "type": "boolean"
          },
          "observerReporters": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "present": {
            "type": "boolean"
          },
          "requiredSliders": {
            "items": {
              "$ref": "#/$defs/SliderSpec"
            },
            "type": "array"
          },
          "settings": {
            "$ref": "#/$defs/EcologySettings"
          },
          "unmappedInputs": {
            "additionalProperties": {
              "items": {
                "type": "string"
              },
              "type": "array"
            },
            "description": "Process name to the inputs left on their placeholders.",
            "type": "object"
          },
          "wiring": {
            "$ref": "#/$defs/EcologyWiring"
          }
        },
        "required": [
          "present",
          "included",
          "settings",
          "wiring",
          "requiredSliders",
          "observerReporters",
          "unmappedInputs"
        ],
        "type": "object"
      },
      "EcologyWiring": {
        "description": "Which procedures of the model's code call each process's step.",
        "properties": {
          "calledIn": {
            "additionalProperties": {
              "items": {
                "type": "string"
              },
              "type": "array"
            },
            "description": "Process name to the procedures that call `<process>-step`.",
            "type": "object"
          }
        },
        "required": [
          "calledIn"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      },
      "OutputMapping": {
        "description": "Where a process's result goes in the host model.",
        "properties": {
          "max": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "min": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "scale": {
            "default": "1",
            "description": "NetLogo expression: the variable's change per unit of the result (a loss is subtracted,\na change added).",
            "type": "string"
          },
          "variable": {
            "description": "The patch variable the result changes.",
            "type": "string"
          }
        },
        "required": [
          "variable"
        ],
        "type": "object"
      },
      "ProcessConfig": {
        "properties": {
          "inputs": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Input name to a NetLogo patch reporter giving it in the input's units.",
            "type": "object"
          },
          "kind": {
            "$ref": "#/$defs/ProcessKind",
            "default": "wind-erosion"
          },
          "model": {
            "$ref": "#/$defs/ProcessModel",
            "default": "owen-1964",
            "description": "The model the process runs."
          },
          "models": {
            "description": "More models compiled in, to switch with the chooser `logos-<process>-model` or compare in\na tournament.",
            "items": {
              "$ref": "#/$defs/ProcessModel"
            },
            "type": "array"
          },
          "output": {
            "anyOf": [
              {
                "$ref": "#/$defs/OutputMapping"
              },
              {
                "type": "null"
              }
            ]
          },
          "parameters": {
            "additionalProperties": {
              "format": "double",
              "type": "number"
            },
            "description": "Slider defaults other than the sourced ones.",
            "type": "object"
          }
        },
        "type": "object"
      },
      "ProcessKind": {
        "enum": [
          "wind-erosion",
          "soil-quality"
        ],
        "type": "string"
      },
      "ProcessModel": {
        "enum": [
          "chepil-1962",
          "bagnold-1941",
          "owen-1964",
          "kawamura-1951",
          "white-1979",
          "rweq-1998",
          "janssen-2010-reversible",
          "janssen-2010-hysteresis",
          "janssen-2010-irreversible"
        ],
        "type": "string"
      },
      "SliderSpec": {
        "properties": {
          "default": {
            "format": "double",
            "type": "number"
          },
          "max": {
            "format": "double",
            "type": "number"
          },
          "min": {
            "format": "double",
            "type": "number"
          },
          "name": {
            "type": "string"
          },
          "step": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "name",
          "min",
          "max",
          "default",
          "step"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "addedWidgets": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "items": {
          "$ref": "#/$defs/AddedFile"
        },
        "type": "array"
      },
      "observerReporters": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "state": {
        "$ref": "#/$defs/EcologyState"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "files",
      "addedWidgets",
      "observerReporters",
      "state",
      "change",
      "summary"
    ],
    "title": "EcologyApplyOutput",
    "type": "object"
  }
}
```

</details>

### `ecology.tournament`

Configure a BehaviorSpace experiment that runs each of a process's models (<process>-model) once per replicate from matched seeds, to compare them.

Categories: edit.

Parameters:

- `experiment_name` (string, optional)
- `model` (string, optional)
- `models` (list of ProcessModel, optional): The models to compare, all of the process's kind.
- `primary_metric` (string, optional): The metric the comparison plots; `<process>-cumulative-<quantity>` by default.
- `process` (string, optional): The process whose models are compared; it is created if the settings lack it.
- `repetitions` (integer, optional)
- `time_limit` (integer, optional)

Result: EcologyTournamentOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "ProcessModel": {
        "enum": [
          "chepil-1962",
          "bagnold-1941",
          "owen-1964",
          "kawamura-1951",
          "white-1979",
          "rweq-1998",
          "janssen-2010-reversible",
          "janssen-2010-hysteresis",
          "janssen-2010-irreversible"
        ],
        "type": "string"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "experiment_name": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      },
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      },
      "models": {
        "default": [
          "bagnold-1941",
          "owen-1964",
          "white-1979"
        ],
        "description": "The models to compare, all of the process's kind.",
        "items": {
          "$ref": "#/$defs/ProcessModel"
        },
        "type": "array"
      },
      "primary_metric": {
        "default": null,
        "description": "The metric the comparison plots; `<process>-cumulative-<quantity>` by default.",
        "type": [
          "string",
          "null"
        ]
      },
      "process": {
        "default": "wind-erosion",
        "description": "The process whose models are compared; it is created if the settings lack it.",
        "type": "string"
      },
      "repetitions": {
        "default": 10,
        "format": "uint32",
        "minimum": 0,
        "type": "integer"
      },
      "time_limit": {
        "default": 100,
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      }
    },
    "title": "EcologyTournamentParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "analyses": {
        "items": true,
        "type": "array"
      },
      "change": {
        "$ref": "#/$defs/Change"
      },
      "experiment": {
        "type": "string"
      },
      "metrics": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      },
      "sweptModels": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "variable": {
        "type": "string"
      }
    },
    "required": [
      "experiment",
      "variable",
      "sweptModels",
      "metrics",
      "analyses",
      "change",
      "summary"
    ],
    "title": "EcologyTournamentOutput",
    "type": "object"
  }
}
```

</details>

### `fire_spread.list`

Describe the fire-spread library: the FBP system's surface rates of spread with slope and wind and minimum-travel-time arrival times, with its references, fuel types, inputs, commands, outputs and limits.

Categories: read.

Parameters:

- none

Result: FireSpreadCatalog

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "title": "EmptyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "FireSpreadEntry": {
        "properties": {
          "arguments": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "description": {
            "type": "string"
          },
          "kind": {
            "description": "`command`, `reporter`, `patch variable` or `patch reporter`.",
            "type": "string"
          },
          "name": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "kind",
          "arguments",
          "description"
        ],
        "type": "object"
      },
      "FireSpreadFuel": {
        "properties": {
          "code": {
            "type": "string"
          },
          "label": {
            "type": "string"
          }
        },
        "required": [
          "code",
          "label"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "commands": {
        "items": {
          "$ref": "#/$defs/FireSpreadEntry"
        },
        "type": "array"
      },
      "description": {
        "type": "string"
      },
      "file": {
        "type": "string"
      },
      "fuels": {
        "items": {
          "$ref": "#/$defs/FireSpreadFuel"
        },
        "type": "array"
      },
      "id": {
        "type": "string"
      },
      "inputs": {
        "description": "What the model sets, what it calls, and what it reads back.",
        "items": {
          "$ref": "#/$defs/FireSpreadEntry"
        },
        "type": "array"
      },
      "label": {
        "type": "string"
      },
      "limits": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "outputs": {
        "items": {
          "$ref": "#/$defs/FireSpreadEntry"
        },
        "type": "array"
      },
      "references": {
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "required": [
      "id",
      "label",
      "description",
      "file",
      "references",
      "fuels",
      "inputs",
      "commands",
      "outputs",
      "limits"
    ],
    "title": "FireSpreadCatalog",
    "type": "object"
  }
}
```

</details>

### `fire_spread.read`

Read whether the model has fire-spread.nls beside it and includes it.

Categories: read.

Parameters:

- `model` (string, optional)

Result: FireSpreadState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "included": {
        "type": "boolean"
      },
      "present": {
        "type": "boolean"
      }
    },
    "required": [
      "present",
      "included"
    ],
    "title": "FireSpreadState",
    "type": "object"
  }
}
```

</details>

### `fire_spread.apply`

Add the fire-spread library to a model: write fire-spread.nls beside it and add it to the model's __includes. The file declares its own globals and patch variables (all named fire-spread-...); the model sets the terrain, fuel and weather and calls fire-spread-setup, fire-spread-ignite and fire-spread-solve.

Categories: edit.

Parameters:

- `model` (string, optional)

Result: FireSpreadApplyOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "AddedFile": {
        "properties": {
          "name": {
            "type": "string"
          },
          "wrote": {
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "wrote"
        ],
        "type": "object"
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "items": {
          "$ref": "#/$defs/AddedFile"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "files",
      "change",
      "summary"
    ],
    "title": "FireSpreadApplyOutput",
    "type": "object"
  }
}
```

</details>

### `noise_color.list`

Describe the noise-color library: detrended fluctuation analysis (Peng et al. 1994) as plain NetLogo reporters, with its references, the exponent each noise color gives, its reporters, method and limits.

Categories: read.

Parameters:

- none

Result: NoiseColorCatalog

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "title": "EmptyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "NoiseColorGuide": {
        "properties": {
          "alpha": {
            "description": "The exponent DFA gives a noise of this color.",
            "format": "double",
            "type": "number"
          },
          "color": {
            "type": "string"
          },
          "meaning": {
            "type": "string"
          }
        },
        "required": [
          "color",
          "alpha",
          "meaning"
        ],
        "type": "object"
      },
      "NoiseColorReporter": {
        "properties": {
          "arguments": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "description": {
            "type": "string"
          },
          "drawsRandomNumbers": {
            "description": "Whether it draws from the caller's random-number generator.",
            "type": "boolean"
          },
          "name": {
            "type": "string"
          },
          "returns": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "arguments",
          "returns",
          "description",
          "drawsRandomNumbers"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "colors": {
        "items": {
          "$ref": "#/$defs/NoiseColorGuide"
        },
        "type": "array"
      },
      "description": {
        "type": "string"
      },
      "file": {
        "type": "string"
      },
      "id": {
        "type": "string"
      },
      "label": {
        "type": "string"
      },
      "limits": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "method": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "references": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "reporters": {
        "items": {
          "$ref": "#/$defs/NoiseColorReporter"
        },
        "type": "array"
      }
    },
    "required": [
      "id",
      "label",
      "description",
      "file",
      "references",
      "colors",
      "reporters",
      "method",
      "limits"
    ],
    "title": "NoiseColorCatalog",
    "type": "object"
  }
}
```

</details>

### `noise_color.read`

Read whether the model has noise-color.nls beside it and includes it.

Categories: read.

Parameters:

- `model` (string, optional)

Result: NoiseColorState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "included": {
        "description": "Whether the model's code includes it.",
        "type": "boolean"
      },
      "present": {
        "description": "Whether `noise-color.nls` is beside the model.",
        "type": "boolean"
      }
    },
    "required": [
      "present",
      "included"
    ],
    "title": "NoiseColorState",
    "type": "object"
  }
}
```

</details>

### `noise_color.apply`

Add the noise-color library to a model: write noise-color.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls dfa-alpha, dfa-summary and the other dfa- reporters.

Categories: edit.

Parameters:

- `model` (string, optional)

Result: NoiseColorApplyOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "AddedFile": {
        "properties": {
          "name": {
            "type": "string"
          },
          "wrote": {
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "wrote"
        ],
        "type": "object"
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "items": {
          "$ref": "#/$defs/AddedFile"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "files",
      "change",
      "summary"
    ],
    "title": "NoiseColorApplyOutput",
    "type": "object"
  }
}
```

</details>

### `resilience_indicators.list`

Describe the resilience-indicators library: early-warning signals of tipping points (rolling and expanding windows, univariate and multivariate) as plain NetLogo reporters, with its references, indicators, reporters, method and limits.

Categories: read.

Parameters:

- none

Result: ResilienceIndicatorsCatalog

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "title": "EmptyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ResilienceIndicator": {
        "description": "One indicator, by the name the reporters take.",
        "properties": {
          "description": {
            "description": "What it measures and why it moves near a transition, in plain language, to help choose it.",
            "type": "string"
          },
          "expectedNearTransition": {
            "description": "What a rise toward a transition looks like for this indicator, as the literature states it.",
            "type": "string"
          },
          "formula": {
            "type": "string"
          },
          "kind": {
            "description": "`univariate` (one series) or `multivariate` (a list of columns).",
            "type": "string"
          },
          "label": {
            "type": "string"
          },
          "name": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "kind",
          "label",
          "description",
          "formula",
          "expectedNearTransition"
        ],
        "type": "object"
      },
      "ResilienceIndicatorsReporter": {
        "properties": {
          "arguments": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "description": {
            "type": "string"
          },
          "drawsRandomNumbers": {
            "description": "Whether it draws from the caller's random-number generator.",
            "type": "boolean"
          },
          "name": {
            "type": "string"
          },
          "returns": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "arguments",
          "returns",
          "description",
          "drawsRandomNumbers"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "description": {
        "type": "string"
      },
      "file": {
        "type": "string"
      },
      "id": {
        "type": "string"
      },
      "indicators": {
        "items": {
          "$ref": "#/$defs/ResilienceIndicator"
        },
        "type": "array"
      },
      "label": {
        "type": "string"
      },
      "limits": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "method": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "references": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "reporters": {
        "items": {
          "$ref": "#/$defs/ResilienceIndicatorsReporter"
        },
        "type": "array"
      },
      "verify": {
        "description": "Choices made where the sources could not be read, to be checked against them.",
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "required": [
      "id",
      "label",
      "description",
      "file",
      "references",
      "indicators",
      "reporters",
      "method",
      "limits",
      "verify"
    ],
    "title": "ResilienceIndicatorsCatalog",
    "type": "object"
  }
}
```

</details>

### `resilience_indicators.read`

Read whether the model has resilience-indicators.nls beside it and includes it.

Categories: read.

Parameters:

- `model` (string, optional)

Result: ResilienceIndicatorsState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "included": {
        "description": "Whether the model's code includes it.",
        "type": "boolean"
      },
      "present": {
        "description": "Whether `resilience-indicators.nls` is beside the model.",
        "type": "boolean"
      }
    },
    "required": [
      "present",
      "included"
    ],
    "title": "ResilienceIndicatorsState",
    "type": "object"
  }
}
```

</details>

### `resilience_indicators.apply`

Add the resilience-indicators library to a model: write resilience-indicators.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls ews-rolling-tau, ews-expanding-warnings and the other ews- reporters.

Categories: edit.

Parameters:

- `model` (string, optional)

Result: ResilienceIndicatorsApplyOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "AddedFile": {
        "properties": {
          "name": {
            "type": "string"
          },
          "wrote": {
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "wrote"
        ],
        "type": "object"
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "items": {
          "$ref": "#/$defs/AddedFile"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "files",
      "change",
      "summary"
    ],
    "title": "ResilienceIndicatorsApplyOutput",
    "type": "object"
  }
}
```

</details>

### `quantwealth.list`

Describe the QuantWealth library: a grave-wealth index (Nørtoft 2022, 2025; Nørtoft and Rohrlach 2026) as plain NetLogo reporters over a grave table and a type dictionary, with its references, columns, reporters, method, the choices that differ from the authors' scripts, and limits.

Categories: read.

Parameters:

- none

Result: QuantwealthCatalog

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "title": "EmptyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "QuantwealthReporter": {
        "properties": {
          "arguments": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "description": {
            "type": "string"
          },
          "drawsRandomNumbers": {
            "description": "Whether it draws from the caller's random-number generator.",
            "type": "boolean"
          },
          "name": {
            "type": "string"
          },
          "returns": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "arguments",
          "returns",
          "description",
          "drawsRandomNumbers"
        ],
        "type": "object"
      },
      "QuantwealthRole": {
        "description": "One column role the reporters read from a table, and the default column it is mapped to.",
        "properties": {
          "defaultColumn": {
            "type": "string"
          },
          "meaning": {
            "type": "string"
          },
          "required": {
            "type": "boolean"
          },
          "role": {
            "type": "string"
          },
          "table": {
            "type": "string"
          }
        },
        "required": [
          "role",
          "defaultColumn",
          "table",
          "required",
          "meaning"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "choices": {
        "description": "Where the 2026 authors' scripts, or the paper, differ from what this library computes.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "description": {
        "type": "string"
      },
      "file": {
        "type": "string"
      },
      "id": {
        "type": "string"
      },
      "label": {
        "type": "string"
      },
      "limits": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "method": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "references": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "reporters": {
        "items": {
          "$ref": "#/$defs/QuantwealthReporter"
        },
        "type": "array"
      },
      "roles": {
        "description": "The columns a table is read from, by role; a mapping renames them.",
        "items": {
          "$ref": "#/$defs/QuantwealthRole"
        },
        "type": "array"
      }
    },
    "required": [
      "id",
      "label",
      "description",
      "file",
      "references",
      "roles",
      "reporters",
      "method",
      "choices",
      "limits"
    ],
    "title": "QuantwealthCatalog",
    "type": "object"
  }
}
```

</details>

### `quantwealth.read`

Read whether the model has quantwealth.nls beside it and includes it.

Categories: read.

Parameters:

- `model` (string, optional)

Result: QuantwealthState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "included": {
        "description": "Whether the model's code includes it.",
        "type": "boolean"
      },
      "present": {
        "description": "Whether `quantwealth.nls` is beside the model.",
        "type": "boolean"
      }
    },
    "required": [
      "present",
      "included"
    ],
    "title": "QuantwealthState",
    "type": "object"
  }
}
```

</details>

### `quantwealth.apply`

Add the QuantWealth library to a model: write quantwealth.nls beside it and add it to the model's __includes. It adds no variables or widgets (it declares the csv extension); the model calls qw-read-table, qw-graves, qw-level-a, qw-level-b and the other qw- reporters.

Categories: edit.

Parameters:

- `model` (string, optional)

Result: QuantwealthApplyOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "AddedFile": {
        "properties": {
          "name": {
            "type": "string"
          },
          "wrote": {
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "wrote"
        ],
        "type": "object"
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "items": {
          "$ref": "#/$defs/AddedFile"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "files",
      "change",
      "summary"
    ],
    "title": "QuantwealthApplyOutput",
    "type": "object"
  }
}
```

</details>

### `economics.list`

Describe the economics paradigms library: five independent groups of NetLogo reporters (strategic reporting with detection risk, directed cross-breed ties, true and reported payoffs, credit-chain bankruptcy after Battiston et al. 2007, collateral-constrained borrowing after Kiyotaki and Moore 1997 with Arslan et al. 2016's capital-adequacy rule), with references, reporters, method and limits.

Categories: read.

Parameters:

- none

Result: EconomicsCatalog

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "title": "EmptyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "EconomicsParadigm": {
        "description": "One of the five paradigms: usable without the others.",
        "properties": {
          "description": {
            "type": "string"
          },
          "id": {
            "type": "string"
          },
          "label": {
            "type": "string"
          },
          "limits": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "method": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "references": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "reporters": {
            "items": {
              "$ref": "#/$defs/EconomicsReporter"
            },
            "type": "array"
          },
          "status": {
            "description": "`published form`, `constructed`, or `published form with constructed parts`.",
            "type": "string"
          },
          "verify": {
            "description": "Values or forms to check at the source (read only through a summarizing fetch tool).",
            "items": {
              "type": "string"
            },
            "type": "array"
          }
        },
        "required": [
          "id",
          "label",
          "status",
          "description",
          "references",
          "reporters",
          "method",
          "verify",
          "limits"
        ],
        "type": "object"
      },
      "EconomicsReporter": {
        "description": "One reporter of a paradigm.",
        "properties": {
          "arguments": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "description": {
            "type": "string"
          },
          "drawsRandomNumbers": {
            "description": "Whether it draws from the caller's random-number generator.",
            "type": "boolean"
          },
          "name": {
            "type": "string"
          },
          "returns": {
            "type": "string"
          },
          "source": {
            "description": "`published` (a form printed in a cited paper) or `constructed` (built for this library).",
            "type": "string"
          }
        },
        "required": [
          "name",
          "arguments",
          "returns",
          "description",
          "source",
          "drawsRandomNumbers"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "description": {
        "type": "string"
      },
      "file": {
        "type": "string"
      },
      "id": {
        "type": "string"
      },
      "label": {
        "type": "string"
      },
      "paradigms": {
        "items": {
          "$ref": "#/$defs/EconomicsParadigm"
        },
        "type": "array"
      }
    },
    "required": [
      "id",
      "label",
      "description",
      "file",
      "paradigms"
    ],
    "title": "EconomicsCatalog",
    "type": "object"
  }
}
```

</details>

### `economics.read`

Read whether the model has economics-paradigms.nls beside it and includes it.

Categories: read.

Parameters:

- `model` (string, optional)

Result: EconomicsState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "included": {
        "description": "Whether the model's code includes it.",
        "type": "boolean"
      },
      "present": {
        "description": "Whether `economics-paradigms.nls` is beside the model.",
        "type": "boolean"
      }
    },
    "required": [
      "present",
      "included"
    ],
    "title": "EconomicsState",
    "type": "object"
  }
}
```

</details>

### `economics.apply`

Add the economics paradigms library to a model: write economics-paradigms.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls the ecp- reporters of the groups it wants.

Categories: edit.

Parameters:

- `model` (string, optional)

Result: EconomicsApplyOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "AddedFile": {
        "properties": {
          "name": {
            "type": "string"
          },
          "wrote": {
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "wrote"
        ],
        "type": "object"
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "items": {
          "$ref": "#/$defs/AddedFile"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "files",
      "change",
      "summary"
    ],
    "title": "EconomicsApplyOutput",
    "type": "object"
  }
}
```

</details>

### `memetics.list`

Describe the memetics library: cultural-transmission update rules (neutral copying, transmission biases, Axelrod dissemination, the naming game, bounded confidence) as plain NetLogo reporters, with their references, rules, random draws, published targets and limits.

Categories: read.

Parameters:

- none

Result: MemeticsCatalog

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "title": "EmptyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "MemeticsGroup": {
        "properties": {
          "draws": {
            "description": "The random draws they make, in order.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "id": {
            "type": "string"
          },
          "label": {
            "type": "string"
          },
          "rules": {
            "description": "The rules, in words and symbols.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "source": {
            "description": "The published sources of the rules, short form (full citations are in `references`).",
            "type": "string"
          },
          "targets": {
            "items": {
              "$ref": "#/$defs/MemeticsTarget"
            },
            "type": "array"
          }
        },
        "required": [
          "id",
          "label",
          "source",
          "rules",
          "draws",
          "targets"
        ],
        "type": "object"
      },
      "MemeticsReference": {
        "properties": {
          "citation": {
            "type": "string"
          },
          "doi": {
            "type": [
              "string",
              "null"
            ]
          },
          "status": {
            "description": "`DOI_CHECKED`, `IN_SURVEY` or `FROM_MEMORY`.",
            "type": "string"
          }
        },
        "required": [
          "citation",
          "status"
        ],
        "type": "object"
      },
      "MemeticsReporter": {
        "properties": {
          "arguments": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "description": {
            "type": "string"
          },
          "drawsRandomNumbers": {
            "description": "Whether it draws from the caller's random-number generator.",
            "type": "boolean"
          },
          "group": {
            "description": "The group (`a` to `e`, or `helpers`) the reporter belongs to.",
            "type": "string"
          },
          "kind": {
            "description": "`reporter` or `command`.",
            "type": "string"
          },
          "name": {
            "type": "string"
          },
          "returns": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "group",
          "kind",
          "arguments",
          "returns",
          "description",
          "drawsRandomNumbers"
        ],
        "type": "object"
      },
      "MemeticsTarget": {
        "description": "A published or analytic result a model can check the group's rules against. Always an\nensemble statement (a mean over seeded replicates against a stated tolerance), never a claim\nabout one run.",
        "properties": {
          "kind": {
            "description": "`analytic`, `published` or `from-memory`.",
            "type": "string"
          },
          "source": {
            "type": "string"
          },
          "statement": {
            "type": "string"
          },
          "tested": {
            "description": "What `tests/memetics.rs` checks against it and with what tolerance.",
            "type": "string"
          }
        },
        "required": [
          "statement",
          "source",
          "kind",
          "tested"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "description": {
        "type": "string"
      },
      "file": {
        "type": "string"
      },
      "groups": {
        "items": {
          "$ref": "#/$defs/MemeticsGroup"
        },
        "type": "array"
      },
      "id": {
        "type": "string"
      },
      "label": {
        "type": "string"
      },
      "limits": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "method": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "references": {
        "items": {
          "$ref": "#/$defs/MemeticsReference"
        },
        "type": "array"
      },
      "reporters": {
        "items": {
          "$ref": "#/$defs/MemeticsReporter"
        },
        "type": "array"
      }
    },
    "required": [
      "id",
      "label",
      "description",
      "file",
      "references",
      "groups",
      "reporters",
      "method",
      "limits"
    ],
    "title": "MemeticsCatalog",
    "type": "object"
  }
}
```

</details>

### `memetics.read`

Read whether the model has memetics.nls beside it and includes it.

Categories: read.

Parameters:

- `model` (string, optional)

Result: MemeticsState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "included": {
        "description": "Whether the model's code includes it.",
        "type": "boolean"
      },
      "present": {
        "description": "Whether `memetics.nls` is beside the model.",
        "type": "boolean"
      }
    },
    "required": [
      "present",
      "included"
    ],
    "title": "MemeticsState",
    "type": "object"
  }
}
```

</details>

### `memetics.apply`

Add the memetics library to a model: write memetics.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls the meme- reporters (meme-wf-step, meme-bias-choose, meme-axelrod-step, meme-ng-step-mixed, meme-deffuant-step and the others).

Categories: edit.

Parameters:

- `model` (string, optional)

Result: MemeticsApplyOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "AddedFile": {
        "properties": {
          "name": {
            "type": "string"
          },
          "wrote": {
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "wrote"
        ],
        "type": "object"
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "items": {
          "$ref": "#/$defs/AddedFile"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "files",
      "change",
      "summary"
    ],
    "title": "MemeticsApplyOutput",
    "type": "object"
  }
}
```

</details>

### `equation.list`

List the equations that can be put in a model's code, by subject and topic, with each one's kind (patch-layer, reporter or page-only), check status, evidence and source: the landscape equations (slope, hillshade, flow accumulation, cost distance, wetness index, hillslope diffusion, walking time, wind erosion) with their inputs, result and arguments; the library reporters with their arguments, what they report and how to call them; the page-only ones with their code; and the equations that cannot be put in code yet, with the reason.

Categories: read.

Parameters:

- none

Result: EquationCatalog

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "title": "EmptyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ArgDescriptor": {
        "additionalProperties": false,
        "properties": {
          "default": {
            "description": "What the call gets when the user gives nothing; `None`: the user must give it.",
            "type": [
              "string",
              "null"
            ]
          },
          "description": {
            "type": "string"
          },
          "name": {
            "type": "string"
          },
          "unit": {
            "type": "string"
          },
          "valueType": {
            "default": "number",
            "description": "`number`, `list` (of numbers), `agentset`, `string` or `boolean`.",
            "type": "string"
          }
        },
        "required": [
          "name",
          "description",
          "unit"
        ],
        "type": "object"
      },
      "CheckStatus": {
        "description": "How far the equation's formula has been checked against its source.",
        "oneOf": [
          {
            "const": "checked",
            "description": "Read in a primary source, and a second read agreed.",
            "type": "string"
          },
          {
            "const": "draft",
            "description": "Not checked: shown labeled as a draft.",
            "type": "string"
          },
          {
            "const": "from-showcase",
            "description": "The code comes from a showcase model or a Logos library, as it runs there.",
            "type": "string"
          }
        ]
      },
      "EquationDescriptor": {
        "properties": {
          "arguments": {
            "description": "What the procedure or reporter is given, in call order.",
            "items": {
              "$ref": "#/$defs/ArgDescriptor"
            },
            "type": "array"
          },
          "available": {
            "description": "False for the equations that cannot be put in code yet.",
            "type": "boolean"
          },
          "callTemplate": {
            "description": "How a model calls a reporter: its name and its arguments' names.",
            "type": [
              "string",
              "null"
            ]
          },
          "code": {
            "description": "A reporter's text in its library file, or a page-only equation's code to copy.",
            "type": [
              "string",
              "null"
            ]
          },
          "description": {
            "type": "string"
          },
          "evidence": {
            "description": "One line: what was read and where, or which showcase file the code comes from.",
            "type": "string"
          },
          "files": {
            "description": "The library files the code includes, in this order (`requiresFiles`, then `libraryFile`).",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "id": {
            "description": "The equation's id: the landscape equations (`slope`, `hillshade`, ...) and the entries of\n`equations/catalog.jsonl`.",
            "type": "string"
          },
          "inputs": {
            "description": "The patch variables a patch-layer procedure reads.",
            "items": {
              "$ref": "#/$defs/VarDescriptor"
            },
            "type": "array"
          },
          "kind": {
            "$ref": "#/$defs/EquationKind"
          },
          "label": {
            "type": "string"
          },
          "libraryFile": {
            "description": "The library file with the equation's code (none for page-only ones).",
            "type": [
              "string",
              "null"
            ]
          },
          "procedure": {
            "description": "A patch-layer equation's procedure (\"\" for the others).",
            "type": "string"
          },
          "reference": {
            "type": "string"
          },
          "reporter": {
            "description": "A reporter equation's reporter.",
            "type": [
              "string",
              "null"
            ]
          },
          "requiresFiles": {
            "description": "The files included before `libraryFile`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "result": {
            "anyOf": [
              {
                "$ref": "#/$defs/VarDescriptor"
              },
              {
                "type": "null"
              }
            ],
            "description": "The patch variable a patch-layer procedure writes."
          },
          "returns": {
            "anyOf": [
              {
                "$ref": "#/$defs/ReturnsDescriptor"
              },
              {
                "type": "null"
              }
            ],
            "description": "What a reporter reports."
          },
          "sameNumbers": {
            "description": "The line the page shows under the code.",
            "type": "string"
          },
          "source": {
            "description": "The source as recorded, if any.",
            "type": [
              "string",
              "null"
            ]
          },
          "status": {
            "$ref": "#/$defs/CheckStatus"
          },
          "subject": {
            "description": "The subject the list groups it under (the first of `subjects`).",
            "type": "string"
          },
          "subjects": {
            "description": "Every subject it is listed under.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "topic": {
            "description": "The heading inside a subject.",
            "type": "string"
          },
          "unavailableReason": {
            "description": "Why, for an unavailable one.",
            "type": [
              "string",
              "null"
            ]
          },
          "usesRandom": {
            "description": "The reporter draws random numbers (the draw order is in its comment).",
            "type": "boolean"
          }
        },
        "required": [
          "id",
          "label",
          "description",
          "reference",
          "kind",
          "subject",
          "subjects",
          "topic",
          "status",
          "evidence",
          "available",
          "files",
          "requiresFiles",
          "procedure",
          "inputs",
          "arguments",
          "usesRandom",
          "sameNumbers"
        ],
        "type": "object"
      },
      "EquationKind": {
        "description": "What kind of equation it is, and so what \"Use in my code\" does with it.",
        "oneOf": [
          {
            "const": "patch-layer",
            "description": "Reads patch variables and writes one through an `update-<result>` procedure.",
            "type": "string"
          },
          {
            "const": "reporter",
            "description": "A library reporter: numbers (or a list, or an agentset) in, a number or a list out. Apply\ncopies its library file and adds the include; the model calls it where it wants.",
            "type": "string"
          },
          {
            "const": "page-only",
            "description": "No Apply: the page shows the code to copy.",
            "type": "string"
          }
        ]
      },
      "ReturnsDescriptor": {
        "additionalProperties": false,
        "description": "What a reporter reports.",
        "properties": {
          "description": {
            "type": "string"
          },
          "name": {
            "type": "string"
          },
          "unit": {
            "type": "string"
          },
          "valueType": {
            "default": "number",
            "description": "`number` or `list`.",
            "type": "string"
          }
        },
        "required": [
          "name",
          "description",
          "unit"
        ],
        "type": "object"
      },
      "VarDescriptor": {
        "properties": {
          "description": {
            "type": "string"
          },
          "name": {
            "description": "The patch variable's default name in the inserted code.",
            "type": "string"
          },
          "unit": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "description",
          "unit"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "equations": {
        "items": {
          "$ref": "#/$defs/EquationDescriptor"
        },
        "type": "array"
      }
    },
    "required": [
      "equations"
    ],
    "title": "EquationCatalog",
    "type": "object"
  }
}
```

</details>

### `equation.read`

Read which equations the model's code already has, whether its patch variables and the library files they need are there, and the files beside the model.

Categories: read.

Parameters:

- `model` (string, optional)

Result: EquationState

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParam",
    "type": "object"
  },
  "result": {
    "$defs": {
      "EquationKind": {
        "description": "What kind of equation it is, and so what \"Use in my code\" does with it.",
        "oneOf": [
          {
            "const": "patch-layer",
            "description": "Reads patch variables and writes one through an `update-<result>` procedure.",
            "type": "string"
          },
          {
            "const": "reporter",
            "description": "A library reporter: numbers (or a list, or an agentset) in, a number or a list out. Apply\ncopies its library file and adds the include; the model calls it where it wants.",
            "type": "string"
          },
          {
            "const": "page-only",
            "description": "No Apply: the page shows the code to copy.",
            "type": "string"
          }
        ]
      },
      "EquationStatus": {
        "properties": {
          "applied": {
            "description": "Patch-layer: the model has a procedure of the equation's default name. Reporter: the model\nincludes its library file. Page-only: always false.",
            "type": "boolean"
          },
          "available": {
            "type": "boolean"
          },
          "called": {
            "description": "Whether the model's code calls the procedure (or uses the reporter) anywhere.",
            "type": "boolean"
          },
          "files": {
            "items": {
              "$ref": "#/$defs/FilePlan"
            },
            "type": "array"
          },
          "id": {
            "type": "string"
          },
          "inputs": {
            "items": {
              "$ref": "#/$defs/InputState"
            },
            "type": "array"
          },
          "kind": {
            "$ref": "#/$defs/EquationKind"
          },
          "procedure": {
            "description": "The procedure (patch-layer) or the reporter.",
            "type": "string"
          },
          "result": {
            "type": "string"
          },
          "resultDeclared": {
            "description": "The result's patch variable is declared.",
            "type": "boolean"
          }
        },
        "required": [
          "id",
          "kind",
          "available",
          "applied",
          "procedure",
          "inputs",
          "result",
          "resultDeclared",
          "called",
          "files"
        ],
        "type": "object"
      },
      "FilePlan": {
        "properties": {
          "action": {
            "description": "`copy` (applying writes it), `keep` (it is already there) or `none`.",
            "type": "string"
          },
          "name": {
            "type": "string"
          },
          "status": {
            "$ref": "#/$defs/FileStatus"
          }
        },
        "required": [
          "name",
          "status",
          "action"
        ],
        "type": "object"
      },
      "FileStatus": {
        "description": "What the file beside the model is.",
        "oneOf": [
          {
            "const": "absent",
            "description": "Not there: applying copies it.",
            "type": "string"
          },
          {
            "const": "same",
            "description": "There and the same as the library's.",
            "type": "string"
          },
          {
            "const": "different",
            "description": "A different file of that name: applying stops.",
            "type": "string"
          },
          {
            "const": "included-elsewhere",
            "description": "The model includes it from another folder; nothing is copied.",
            "type": "string"
          }
        ]
      },
      "InputState": {
        "properties": {
          "found": {
            "description": "Whether the model has a patch variable of that name.",
            "type": "boolean"
          },
          "name": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "found"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "equations": {
        "items": {
          "$ref": "#/$defs/EquationStatus"
        },
        "type": "array"
      },
      "hasSetup": {
        "description": "The model has a `setup` procedure to call from.",
        "type": "boolean"
      },
      "patchVariables": {
        "description": "The model's patch variables, to choose inputs from.",
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "required": [
      "equations",
      "patchVariables",
      "hasSetup"
    ],
    "title": "EquationState",
    "type": "object"
  }
}
```

</details>

### `equation.preview`

Show what putting an equation in the model's code would change, without changing anything: for a landscape (patch-layer) equation the include, the result's patch variable, the update procedure and an optional call in setup; for a reporter equation the include and the call to use.

Categories: read.

Parameters:

- `arguments` (object, optional): NetLogo expressions for the procedure's arguments, by argument name, used where the procedure is called.
- `callInSetup` (boolean, optional): Call the procedure at the end of `setup` (before `reset-ticks`), with the arguments.
- `equation` (string, optional): The equation's id (`equation.list`).
- `inputs` (object, optional): The model's patch variable for each input, by the input's default name; an input not named here is read from the patch variable of its default name.
- `model` (string, optional)
- `procedure` (string, optional): The procedure's name (default: the equation's `update-...`).
- `result` (string, optional): The patch variable the result is written to (default: the equation's).

Result: EquationPreview

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "arguments": {
        "additionalProperties": {
          "type": "string"
        },
        "default": {},
        "description": "NetLogo expressions for the procedure's arguments, by argument name, used where the\nprocedure is called.",
        "type": "object"
      },
      "callInSetup": {
        "default": false,
        "description": "Call the procedure at the end of `setup` (before `reset-ticks`), with the arguments.",
        "type": "boolean"
      },
      "equation": {
        "default": "",
        "description": "The equation's id (`equation.list`).",
        "type": "string"
      },
      "inputs": {
        "additionalProperties": {
          "type": "string"
        },
        "default": {},
        "description": "The model's patch variable for each input, by the input's default name; an input not\nnamed here is read from the patch variable of its default name.",
        "type": "object"
      },
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      },
      "procedure": {
        "default": null,
        "description": "The procedure's name (default: the equation's `update-...`).",
        "type": [
          "string",
          "null"
        ]
      },
      "result": {
        "default": null,
        "description": "The patch variable the result is written to (default: the equation's).",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "EquationParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "EquationKind": {
        "description": "What kind of equation it is, and so what \"Use in my code\" does with it.",
        "oneOf": [
          {
            "const": "patch-layer",
            "description": "Reads patch variables and writes one through an `update-<result>` procedure.",
            "type": "string"
          },
          {
            "const": "reporter",
            "description": "A library reporter: numbers (or a list, or an agentset) in, a number or a list out. Apply\ncopies its library file and adds the include; the model calls it where it wants.",
            "type": "string"
          },
          {
            "const": "page-only",
            "description": "No Apply: the page shows the code to copy.",
            "type": "string"
          }
        ]
      },
      "FilePlan": {
        "properties": {
          "action": {
            "description": "`copy` (applying writes it), `keep` (it is already there) or `none`.",
            "type": "string"
          },
          "name": {
            "type": "string"
          },
          "status": {
            "$ref": "#/$defs/FileStatus"
          }
        },
        "required": [
          "name",
          "status",
          "action"
        ],
        "type": "object"
      },
      "FileStatus": {
        "description": "What the file beside the model is.",
        "oneOf": [
          {
            "const": "absent",
            "description": "Not there: applying copies it.",
            "type": "string"
          },
          {
            "const": "same",
            "description": "There and the same as the library's.",
            "type": "string"
          },
          {
            "const": "different",
            "description": "A different file of that name: applying stops.",
            "type": "string"
          },
          {
            "const": "included-elsewhere",
            "description": "The model includes it from another folder; nothing is copied.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "addedVariables": {
        "description": "The patch variable added to `patches-own` (none if the model has it).",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "callTemplate": {
        "description": "How the model calls a reporter, with the arguments given.",
        "type": [
          "string",
          "null"
        ]
      },
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "description": "The library files: copied beside the model, kept, or included from elsewhere.",
        "items": {
          "$ref": "#/$defs/FilePlan"
        },
        "type": "array"
      },
      "kind": {
        "$ref": "#/$defs/EquationKind"
      },
      "notes": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "procedure": {
        "description": "The procedure (patch-layer) or the reporter.",
        "type": "string"
      },
      "procedureText": {
        "description": "The procedure as it goes into the model's code; a reporter's text in its library file.",
        "type": "string"
      },
      "sameNumbers": {
        "description": "The line shown under the code.",
        "type": "string"
      },
      "setupCall": {
        "description": "The line added to `setup`, if any.",
        "type": [
          "string",
          "null"
        ]
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "summary",
      "kind",
      "procedureText",
      "procedure",
      "addedVariables",
      "files",
      "notes",
      "sameNumbers",
      "change"
    ],
    "title": "EquationPreview",
    "type": "object"
  }
}
```

</details>

### `equation.apply`

Put an equation in the model's code as plain NetLogo, as one undo step. A landscape (patch-layer) equation: copy the library file beside the model, add its include, declare the result's patch variable and add one update procedure (optionally called at the end of setup). A reporter equation: copy its library file beside the model and add the include; the model calls the reporter where it needs the number (callTemplate). Page-only equations cannot be applied.

Categories: edit.

Parameters:

- `arguments` (object, optional): NetLogo expressions for the procedure's arguments, by argument name, used where the procedure is called.
- `callInSetup` (boolean, optional): Call the procedure at the end of `setup` (before `reset-ticks`), with the arguments.
- `equation` (string, optional): The equation's id (`equation.list`).
- `inputs` (object, optional): The model's patch variable for each input, by the input's default name; an input not named here is read from the patch variable of its default name.
- `model` (string, optional)
- `procedure` (string, optional): The procedure's name (default: the equation's `update-...`).
- `result` (string, optional): The patch variable the result is written to (default: the equation's).

Result: EquationApplyOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "arguments": {
        "additionalProperties": {
          "type": "string"
        },
        "default": {},
        "description": "NetLogo expressions for the procedure's arguments, by argument name, used where the\nprocedure is called.",
        "type": "object"
      },
      "callInSetup": {
        "default": false,
        "description": "Call the procedure at the end of `setup` (before `reset-ticks`), with the arguments.",
        "type": "boolean"
      },
      "equation": {
        "default": "",
        "description": "The equation's id (`equation.list`).",
        "type": "string"
      },
      "inputs": {
        "additionalProperties": {
          "type": "string"
        },
        "default": {},
        "description": "The model's patch variable for each input, by the input's default name; an input not\nnamed here is read from the patch variable of its default name.",
        "type": "object"
      },
      "model": {
        "default": null,
        "type": [
          "string",
          "null"
        ]
      },
      "procedure": {
        "default": null,
        "description": "The procedure's name (default: the equation's `update-...`).",
        "type": [
          "string",
          "null"
        ]
      },
      "result": {
        "default": null,
        "description": "The patch variable the result is written to (default: the equation's).",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "EquationParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "AddedFile": {
        "properties": {
          "name": {
            "type": "string"
          },
          "wrote": {
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "wrote"
        ],
        "type": "object"
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "EquationKind": {
        "description": "What kind of equation it is, and so what \"Use in my code\" does with it.",
        "oneOf": [
          {
            "const": "patch-layer",
            "description": "Reads patch variables and writes one through an `update-<result>` procedure.",
            "type": "string"
          },
          {
            "const": "reporter",
            "description": "A library reporter: numbers (or a list, or an agentset) in, a number or a list out. Apply\ncopies its library file and adds the include; the model calls it where it wants.",
            "type": "string"
          },
          {
            "const": "page-only",
            "description": "No Apply: the page shows the code to copy.",
            "type": "string"
          }
        ]
      },
      "EquationState": {
        "properties": {
          "equations": {
            "items": {
              "$ref": "#/$defs/EquationStatus"
            },
            "type": "array"
          },
          "hasSetup": {
            "description": "The model has a `setup` procedure to call from.",
            "type": "boolean"
          },
          "patchVariables": {
            "description": "The model's patch variables, to choose inputs from.",
            "items": {
              "type": "string"
            },
            "type": "array"
          }
        },
        "required": [
          "equations",
          "patchVariables",
          "hasSetup"
        ],
        "type": "object"
      },
      "EquationStatus": {
        "properties": {
          "applied": {
            "description": "Patch-layer: the model has a procedure of the equation's default name. Reporter: the model\nincludes its library file. Page-only: always false.",
            "type": "boolean"
          },
          "available": {
            "type": "boolean"
          },
          "called": {
            "description": "Whether the model's code calls the procedure (or uses the reporter) anywhere.",
            "type": "boolean"
          },
          "files": {
            "items": {
              "$ref": "#/$defs/FilePlan"
            },
            "type": "array"
          },
          "id": {
            "type": "string"
          },
          "inputs": {
            "items": {
              "$ref": "#/$defs/InputState"
            },
            "type": "array"
          },
          "kind": {
            "$ref": "#/$defs/EquationKind"
          },
          "procedure": {
            "description": "The procedure (patch-layer) or the reporter.",
            "type": "string"
          },
          "result": {
            "type": "string"
          },
          "resultDeclared": {
            "description": "The result's patch variable is declared.",
            "type": "boolean"
          }
        },
        "required": [
          "id",
          "kind",
          "available",
          "applied",
          "procedure",
          "inputs",
          "result",
          "resultDeclared",
          "called",
          "files"
        ],
        "type": "object"
      },
      "FilePlan": {
        "properties": {
          "action": {
            "description": "`copy` (applying writes it), `keep` (it is already there) or `none`.",
            "type": "string"
          },
          "name": {
            "type": "string"
          },
          "status": {
            "$ref": "#/$defs/FileStatus"
          }
        },
        "required": [
          "name",
          "status",
          "action"
        ],
        "type": "object"
      },
      "FileStatus": {
        "description": "What the file beside the model is.",
        "oneOf": [
          {
            "const": "absent",
            "description": "Not there: applying copies it.",
            "type": "string"
          },
          {
            "const": "same",
            "description": "There and the same as the library's.",
            "type": "string"
          },
          {
            "const": "different",
            "description": "A different file of that name: applying stops.",
            "type": "string"
          },
          {
            "const": "included-elsewhere",
            "description": "The model includes it from another folder; nothing is copied.",
            "type": "string"
          }
        ]
      },
      "InputState": {
        "properties": {
          "found": {
            "description": "Whether the model has a patch variable of that name.",
            "type": "boolean"
          },
          "name": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "found"
        ],
        "type": "object"
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "addedVariables": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "callTemplate": {
        "description": "How the model calls a reporter, with the arguments given.",
        "type": [
          "string",
          "null"
        ]
      },
      "change": {
        "$ref": "#/$defs/Change"
      },
      "files": {
        "items": {
          "$ref": "#/$defs/AddedFile"
        },
        "type": "array"
      },
      "kind": {
        "$ref": "#/$defs/EquationKind"
      },
      "notes": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "procedure": {
        "type": "string"
      },
      "setupCall": {
        "type": [
          "string",
          "null"
        ]
      },
      "state": {
        "$ref": "#/$defs/EquationState"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "kind",
      "files",
      "procedure",
      "addedVariables",
      "notes",
      "state",
      "change",
      "summary"
    ],
    "title": "EquationApplyOutput",
    "type": "object"
  }
}
```

</details>

### `workspace.command`

Runs NetLogo commands in the model's interactive workspace, as the Command Center does (for example setup).

Categories: run.

Parameters:

- `command` (string): NetLogo commands, as typed in the Command Center's observer line (`setup`).
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: CommandResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "command": {
        "description": "NetLogo commands, as typed in the Command Center's observer line (`setup`).",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "command"
    ],
    "title": "CommandParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "output": {
        "description": "What the commands printed (`print`, `show`, `output-print`).",
        "type": "string"
      },
      "ticks": {
        "description": "The tick counter afterwards, if ticks have started.",
        "format": "double",
        "type": [
          "number",
          "null"
        ]
      }
    },
    "required": [
      "output"
    ],
    "title": "CommandResult",
    "type": "object"
  }
}
```

</details>

### `workspace.run`

Runs the model like a forever button for a number of iterations or until a reporter is true, and waits for the end.

Categories: run.

Parameters:

- `command` (string, optional): The commands each iteration runs, as a forever button's (default `go`).
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `ticks` (integer, optional): How many iterations at most.
- `until` (string, optional): A reporter checked after each iteration; the run ends when it reports true.

Result: RunResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "command": {
        "default": "go",
        "description": "The commands each iteration runs, as a forever button's (default `go`).",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "ticks": {
        "description": "How many iterations at most.",
        "format": "uint64",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      },
      "until": {
        "description": "A reporter checked after each iteration; the run ends when it reports true.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "RunRequest",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "error": {
        "description": "NetLogo's message when the run ended with an error.",
        "type": [
          "string",
          "null"
        ]
      },
      "iterations": {
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      },
      "output": {
        "default": "",
        "description": "What the model printed during the run.",
        "type": "string"
      },
      "reason": {
        "description": "`ticks`, `condition`, `stopped` (the model stopped itself), or `error`.",
        "type": "string"
      },
      "ticks": {
        "format": "double",
        "type": [
          "number",
          "null"
        ]
      }
    },
    "required": [
      "iterations",
      "reason"
    ],
    "title": "RunResult",
    "type": "object"
  }
}
```

</details>

### `workspace.observe`

Reports the values of NetLogo reporters in the model's interactive workspace without changing the run. A session that may only read can use the model's variables and breeds and the NetLogo reporters that only read, but not the model's procedures or extensions.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `reporters` (list of string): NetLogo reporters (`count turtles`, `mean [energy] of sheep`).

Result: list of Observed

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "reporters": {
        "description": "NetLogo reporters (`count turtles`, `mean [energy] of sheep`).",
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "required": [
      "reporters"
    ],
    "title": "ObserveParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Observed": {
        "properties": {
          "error": {
            "description": "NetLogo's message, when it didn't.",
            "type": [
              "string",
              "null"
            ]
          },
          "reporter": {
            "type": "string"
          },
          "value": {
            "description": "The value as NetLogo prints it, when the reporter ran.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "reporter"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "items": {
      "$ref": "#/$defs/Observed"
    },
    "title": "Array_of_Observed",
    "type": "array"
  }
}
```

</details>

### `workspace.snapshot`

Returns the view as NetLogo draws it, as a PNG.

Categories: read.

Parameters:

- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Snapshot

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "The model to read.",
    "properties": {
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ModelParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "pngBase64": {
        "description": "The view as a PNG file, in base64.",
        "type": "string"
      }
    },
    "required": [
      "pngBase64"
    ],
    "title": "Snapshot",
    "type": "object"
  }
}
```

</details>

### `workspace.apply`

Installs the model's current code in its running workspace, as NetLogo's Check button does; a dry run reports what the model would lose.

Categories: run.

Parameters:

- `dry_run` (boolean, optional): Only report what applying would do.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: ApplyResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "dry_run": {
        "default": false,
        "description": "Only report what applying would do.",
        "type": "boolean"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ApplyParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "applied": {
        "description": "Whether the code was installed (false for a dry run or a compile error).",
        "type": "boolean"
      },
      "errors": {
        "description": "NetLogo's compile errors, if the code doesn't compile.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "losses": {
        "description": "What the running model loses: variables whose values go, breeds whose agents die.",
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "required": [
      "applied",
      "losses",
      "errors"
    ],
    "title": "ApplyResult",
    "type": "object"
  }
}
```

</details>

### `experiment.start`

Starts a BehaviorSpace experiment on parallel workspaces, or resumes its newest results; results go to the project's results folder.

Categories: experiment.

Parameters:

- `experiment` (string): The BehaviorSpace experiment's name.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `resume` (boolean, optional): Continue the newest results folder of this experiment, skipping finished runs.
- `workers` (integer, optional): Parallel workspaces; the experiment's setting if left out.

Result: Started

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "experiment": {
        "description": "The BehaviorSpace experiment's name.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "resume": {
        "default": false,
        "description": "Continue the newest results folder of this experiment, skipping finished runs.",
        "type": "boolean"
      },
      "workers": {
        "description": "Parallel workspaces; the experiment's setting if left out.",
        "format": "uint",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      }
    },
    "required": [
      "experiment"
    ],
    "title": "StartParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "id": {
        "description": "For `experiment.progress` and `experiment.stop`.",
        "type": "string"
      }
    },
    "required": [
      "id"
    ],
    "title": "Started",
    "type": "object"
  }
}
```

</details>

### `experiment.progress`

Reports a started experiment's state and how many runs are done, failed and left.

Categories: read.

Parameters:

- `id` (string): The id `experiment.start` returned.

Result: ExperimentProgress

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "id": {
        "description": "The id `experiment.start` returned.",
        "type": "string"
      }
    },
    "required": [
      "id"
    ],
    "title": "IdParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "done": {
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      },
      "failed": {
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      },
      "results": {
        "description": "The results folder.",
        "type": "string"
      },
      "state": {
        "description": "`running`, `stopping`, `finished`, `stopped` or `failed`.",
        "type": "string"
      },
      "total": {
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      }
    },
    "required": [
      "state",
      "done",
      "failed",
      "total",
      "results"
    ],
    "title": "ExperimentProgress",
    "type": "object"
  }
}
```

</details>

### `experiment.stop`

Stops a started experiment: no new runs start, and runs in progress stop after their current step. It can be resumed.

Categories: experiment.

Parameters:

- `id` (string): The id `experiment.start` returned.

Result: Stopped

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "id": {
        "description": "The id `experiment.start` returned.",
        "type": "string"
      }
    },
    "required": [
      "id"
    ],
    "title": "IdParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "summary"
    ],
    "title": "Stopped",
    "type": "object"
  }
}
```

</details>

### `experiment.results`

Lists the model's experiment results folders, oldest first, with run counts and the Parquet and table files.

Categories: read.

Parameters:

- `experiment` (string, optional): Only this experiment's results; all experiments' if left out.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: list of ResultsFolder

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "experiment": {
        "description": "Only this experiment's results; all experiments' if left out.",
        "type": [
          "string",
          "null"
        ]
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "ResultsParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ResultsFolder": {
        "properties": {
          "created": {
            "description": "When the folder was created (local time, RFC 3339).",
            "type": "string"
          },
          "experiment": {
            "type": "string"
          },
          "finished": {
            "description": "Runs saved so far.",
            "format": "uint64",
            "minimum": 0,
            "type": "integer"
          },
          "folder": {
            "description": "Relative to the project folder.",
            "type": "string"
          },
          "parquet": {
            "description": "`results.parquet`, written when every run has finished, relative to the project folder.",
            "type": [
              "string",
              "null"
            ]
          },
          "runs": {
            "format": "uint64",
            "minimum": 0,
            "type": "integer"
          },
          "table": {
            "description": "BehaviorSpace table output, relative to the project folder.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "folder",
          "experiment",
          "created",
          "runs",
          "finished"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "items": {
      "$ref": "#/$defs/ResultsFolder"
    },
    "title": "Array_of_ResultsFolder",
    "type": "array"
  }
}
```

</details>

### `experiment.run`

Reads one finished run of an experiment: its run record (engine, files and their hashes, seed, parameters, how it ended) and its measurements.

Categories: read.

Parameters:

- `folder` (string): The results folder, as `experiment.results` lists it.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `run` (integer): The run number, from 1.

Result: AnyValue

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "folder": {
        "description": "The results folder, as `experiment.results` lists it.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "run": {
        "description": "The run number, from 1.",
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      }
    },
    "required": [
      "folder",
      "run"
    ],
    "title": "RunParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "title": "AnyValue"
  }
}
```

</details>

### `experiment.export_replies`

Writes the language model replies recorded in a results folder to one file with what a replay needs: the model's and input files' SHA-256, each run's seed and measurements, and every call, which holds no keys; the file is also an RO-Crate with the license and authors given.

Categories: edit.

Parameters:

- `authors` (array, optional): The authors, each with an optional ORCID iD. Left out, the project's `[[authors]]` in `logos.toml`; when that is empty too, ask the user and pass them here.
- `folder` (boolean, optional): Write the same files into a folder instead of a zip (for a package whose own RO-Crate describes them); `out` is then the folder, `RESULTS.replies` if left out.
- `license` (string, optional): The replies' license: an SPDX id or a URL. Left out, they are unlicensed (the default); `CC-BY-4.0` is the one to suggest to the user.
- `out` (string, optional): The file to write; `RESULTS.replies.zip` next to the results folder if left out.
- `results` (string): The results folder whose recorded calls to export, relative to the session's model folder (as `experiment.results` lists them).
- `saveAuthors` (boolean, optional): Also write `authors` into `logos.toml`.
- `withModel` (boolean, optional): Put the model and its input files in the file too, so it replays on its own. Their own license travels with them (the NetLogo Models Library's models are CC BY-NC-SA).

Result: ExportedReplies

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "Person": {
        "description": "Someone who made the model and its results.",
        "properties": {
          "name": {
            "type": "string"
          },
          "orcid": {
            "description": "An ORCID iD, `0000-0002-1825-0097`.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "name"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "authors": {
        "default": null,
        "description": "The authors, each with an optional ORCID iD. Left out, the project's `[[authors]]` in\n`logos.toml`; when that is empty too, ask the user and pass them here.",
        "items": {
          "$ref": "#/$defs/Person"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "folder": {
        "default": false,
        "description": "Write the same files into a folder instead of a zip (for a package whose own RO-Crate\ndescribes them); `out` is then the folder, `RESULTS.replies` if left out.",
        "type": "boolean"
      },
      "license": {
        "default": null,
        "description": "The replies' license: an SPDX id or a URL. Left out, they are unlicensed (the default);\n`CC-BY-4.0` is the one to suggest to the user.",
        "type": [
          "string",
          "null"
        ]
      },
      "out": {
        "default": null,
        "description": "The file to write; `RESULTS.replies.zip` next to the results folder if left out.",
        "type": [
          "string",
          "null"
        ]
      },
      "results": {
        "description": "The results folder whose recorded calls to export, relative to the session's model\nfolder (as `experiment.results` lists them).",
        "type": "string"
      },
      "saveAuthors": {
        "default": false,
        "description": "Also write `authors` into `logos.toml`.",
        "type": "boolean"
      },
      "withModel": {
        "default": false,
        "description": "Put the model and its input files in the file too, so it replays on its own. Their own\nlicense travels with them (the NetLogo Models Library's models are CC BY-NC-SA).",
        "type": "boolean"
      }
    },
    "required": [
      "results"
    ],
    "title": "ExportParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Person": {
        "description": "Someone who made the model and its results.",
        "properties": {
          "name": {
            "type": "string"
          },
          "orcid": {
            "description": "An ORCID iD, `0000-0002-1825-0097`.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "name"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "An export's result.",
    "properties": {
      "authors": {
        "items": {
          "$ref": "#/$defs/Person"
        },
        "type": "array"
      },
      "bytes": {
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      },
      "calls": {
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      },
      "file": {
        "type": "string"
      },
      "license": {
        "description": "The license the replies are offered under; `None` when unlicensed.",
        "type": [
          "string",
          "null"
        ]
      },
      "runs": {
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      },
      "sha256": {
        "type": "string"
      },
      "withModel": {
        "description": "Whether the model and its files are in it, with their own license.",
        "type": "boolean"
      }
    },
    "required": [
      "file",
      "runs",
      "calls",
      "bytes",
      "sha256",
      "authors",
      "withModel"
    ],
    "title": "ExportedReplies",
    "type": "object"
  }
}
```

</details>

### `experiment.import_replies`

Checks that the model and input files are the ones a file of replies was recorded with, saying what differs if not, and writes a results folder from it that replays with no keys or network.

Categories: edit.

Parameters:

- `file` (string): The file (or folder) of replies, relative to the session's model folder.
- `out` (string, optional): The results folder to write; `results/EXPERIMENT-imported-DATE` if left out.

Result: ImportedReplies

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "file": {
        "description": "The file (or folder) of replies, relative to the session's model folder.",
        "type": "string"
      },
      "out": {
        "default": null,
        "description": "The results folder to write; `results/EXPERIMENT-imported-DATE` if left out.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "file"
    ],
    "title": "ImportParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "engine": {
        "description": "The engine the replies were recorded on, and its version, which the replay needs.",
        "type": "string"
      },
      "engineVersion": {
        "type": "string"
      },
      "experiment": {
        "type": "string"
      },
      "folder": {
        "description": "The results folder written, relative to the model's folder: replay it with\n`experiment.start` and `replay`, or `logos run --replay`.",
        "type": "string"
      },
      "runs": {
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      },
      "tool": {
        "description": "The tool whose language the model is in, and its version.",
        "type": "string"
      },
      "toolVersion": {
        "type": "string"
      }
    },
    "required": [
      "folder",
      "experiment",
      "tool",
      "toolVersion",
      "engine",
      "engineVersion",
      "runs"
    ],
    "title": "ImportedReplies",
    "type": "object"
  }
}
```

</details>

### `experiment.calibrate`

Starts a calibration (ABC-SMC, NSGA-II, Gaussian-process expected improvement, simulated annealing, differential evolution, IPOP-CMA-ES with a local search polish, or Morris screening followed by a fit) of an experiment's parameters against observed values, or continues one: each call that continues reads the wave that finished and begins the next.

Categories: experiment.

Parameters:

- `action` (CalibrateAction)
- `experiment` (string, optional): `start`: the BehaviorSpace experiment whose settings, engine and metrics each wave runs with. `continue`: only for a calibration the app started.
- `folder` (string, optional): `continue`: the calibration's folder, as `start` returned it.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `spec` (value, optional): `start`: what to calibrate, as the app saves it: `method` (an object with `kind` of `abc-smc` with `particles`, `waves` and `quantile`; `nsga2` with `population` and `generations`; `gp-ei` with `initial`, `batch` and `waves`; `simulated-annealing` with `iterations`, `initial_temperature`, `cooling_rate` and `step_size`; `differential-evolution` with `population`, `f`, `cr` and `generations`; `hybrid-evolutionary` (IPOP-CMA-ES, then a local search) with `generations`, `restarts`, `population`, `sigma`, `local_search` (`none`, `nelder-mead`, `solis-wets` or `both`) and `polish_waves`; or `morris-fit` (Morris screening, then a fit of the parameters that matter) with `trajectories`, `levels`, `keep` and `then`, the method that fits them), `parameters` (a list of `name`, `min`, `max`), `targets` (a list of `metric`, `observed` and optionally `scale`) optionally `seed`, and optionally `replication` (`replicates`, `commonRandomNumbers`, and `adaptive` with `halfWidth` and `maxReplicates`), which runs each setting's replicates itself with seeds it chooses.

Result: CalibrateOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "CalibrateAction": {
        "oneOf": [
          {
            "const": "start",
            "description": "Begin a calibration and its first wave.",
            "type": "string"
          },
          {
            "const": "continue",
            "description": "Read the wave that finished and begin the next.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "action": {
        "$ref": "#/$defs/CalibrateAction"
      },
      "experiment": {
        "description": "`start`: the BehaviorSpace experiment whose settings, engine and metrics each wave\nruns with. `continue`: only for a calibration the app started.",
        "type": [
          "string",
          "null"
        ]
      },
      "folder": {
        "description": "`continue`: the calibration's folder, as `start` returned it.",
        "type": [
          "string",
          "null"
        ]
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "spec": {
        "description": "`start`: what to calibrate, as the app saves it: `method` (an object with `kind` of\n`abc-smc` with `particles`, `waves` and `quantile`; `nsga2` with `population` and\n`generations`; `gp-ei` with `initial`, `batch` and `waves`; `simulated-annealing` with\n`iterations`, `initial_temperature`, `cooling_rate` and `step_size`;\n`differential-evolution` with `population`, `f`, `cr` and `generations`;\n`hybrid-evolutionary` (IPOP-CMA-ES, then a local search) with `generations`, `restarts`,\n`population`, `sigma`, `local_search` (`none`, `nelder-mead`, `solis-wets` or `both`) and\n`polish_waves`; or `morris-fit` (Morris screening, then a fit of the parameters that\nmatter) with `trajectories`, `levels`, `keep` and `then`, the method that fits them), `parameters` (a list\nof `name`, `min`, `max`), `targets` (a list of `metric`, `observed` and optionally\n`scale`) optionally `seed`, and optionally `replication` (`replicates`, `commonRandomNumbers`, and `adaptive` with `halfWidth` and `maxReplicates`), which runs each setting's replicates itself with seeds it chooses."
      }
    },
    "required": [
      "action"
    ],
    "title": "CalibrateParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "experimentId": {
        "description": "The running wave's id for `experiment.progress` and `experiment.stop`.",
        "type": [
          "string",
          "null"
        ]
      },
      "folder": {
        "description": "The calibration's folder, relative to the project.",
        "type": "string"
      },
      "result": {
        "description": "What the calibration has found so far: its best parameter set and estimates."
      },
      "state": {
        "description": "`running` (a wave is running: wait for `experiment.progress` to finish, then\n`continue`), `finished`, or `needs-continue` (the last wave stopped or failed; call\n`continue` to run it again).",
        "type": "string"
      },
      "summary": {
        "description": "What happened, in a sentence.",
        "type": "string"
      },
      "wave": {
        "description": "The wave running, or the last wave done.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "waves": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      }
    },
    "required": [
      "folder",
      "state",
      "wave",
      "waves",
      "summary",
      "result"
    ],
    "title": "CalibrateOutput",
    "type": "object"
  }
}
```

</details>

### `experiment.calibration`

Reads a saved calibration (its spec, every wave and its result), or lists the model's calibrations with their method, waves done and best distance.

Categories: read.

Parameters:

- `folder` (string, optional): A calibration's folder, as `experiment.calibrate` returned it. Without it the model's calibrations are listed, newest first.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: AnyValue

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "folder": {
        "description": "A calibration's folder, as `experiment.calibrate` returned it. Without it the model's\ncalibrations are listed, newest first.",
        "type": [
          "string",
          "null"
        ]
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "CalibrationParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "title": "AnyValue"
  }
}
```

</details>

### `analysis.morans_i`

Moran's I (Moran 1950; Cliff and Ord 1981), the spatial autocorrelation of one value per patch on a grid, with rook or queen neighbors and optional wrapping.

Categories: read.

Parameters:

- `height` (integer): Patches down.
- `neighborhood` (Neighborhood, optional): `rook` (default) or `queen`.
- `values` (list of number): One value per patch, row by row; `null` is a patch without data.
- `width` (integer): Patches across.
- `wrap_x` (boolean, optional): The west and east edges are joined.
- `wrap_y` (boolean, optional): The north and south edges are joined.

Result: MoransIOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "Neighborhood": {
        "oneOf": [
          {
            "const": "rook",
            "description": "The four patches sharing an edge.",
            "type": "string"
          },
          {
            "const": "queen",
            "description": "The eight patches sharing an edge or a corner.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "height": {
        "description": "Patches down.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "neighborhood": {
        "$ref": "#/$defs/Neighborhood",
        "description": "`rook` (default) or `queen`."
      },
      "values": {
        "description": "One value per patch, row by row; `null` is a patch without data.",
        "items": {
          "format": "double",
          "type": [
            "number",
            "null"
          ]
        },
        "type": "array"
      },
      "width": {
        "description": "Patches across.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "wrap_x": {
        "default": false,
        "description": "The west and east edges are joined.",
        "type": "boolean"
      },
      "wrap_y": {
        "default": false,
        "description": "The north and south edges are joined.",
        "type": "boolean"
      }
    },
    "required": [
      "width",
      "height",
      "values"
    ],
    "title": "MoransIParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "i": {
        "description": "Moran's I: near 1 where like values sit together, near -1 where they alternate, about\n-1/(n-1) with no pattern.",
        "format": "double",
        "type": "number"
      },
      "patches": {
        "description": "Patches with data.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      }
    },
    "required": [
      "i",
      "patches"
    ],
    "title": "MoransIOutput",
    "type": "object"
  }
}
```

</details>

### `analysis.ripley`

Ripley's K and L (translation edge correction; Ohser and Stoyan 1981) of a point pattern in a rectangular window, at each radius given.

Categories: read.

Parameters:

- `points` (list of list of number): The points, each `[x, y]`.
- `radii` (list of number): The radii to estimate at; each must be less than the window's shorter side (a quarter of it is the usual largest).
- `window` (Window): The rectangle the points were observed in.

Result: RipleyOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "Window": {
        "additionalProperties": false,
        "properties": {
          "max_x": {
            "format": "double",
            "type": "number"
          },
          "max_y": {
            "format": "double",
            "type": "number"
          },
          "min_x": {
            "format": "double",
            "type": "number"
          },
          "min_y": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "min_x",
          "max_x",
          "min_y",
          "max_y"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "points": {
        "description": "The points, each `[x, y]`.",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "maxItems": 2,
          "minItems": 2,
          "type": "array"
        },
        "type": "array"
      },
      "radii": {
        "description": "The radii to estimate at; each must be less than the window's shorter side (a quarter\nof it is the usual largest).",
        "items": {
          "format": "double",
          "type": "number"
        },
        "type": "array"
      },
      "window": {
        "$ref": "#/$defs/Window",
        "description": "The rectangle the points were observed in."
      }
    },
    "required": [
      "points",
      "window",
      "radii"
    ],
    "title": "RipleyParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "RipleyRow": {
        "properties": {
          "k": {
            "description": "Ripley's K with translation edge correction.",
            "format": "double",
            "type": "number"
          },
          "l": {
            "description": "`sqrt(K / pi)` (Besag 1977).",
            "format": "double",
            "type": "number"
          },
          "radius": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "radius",
          "k",
          "l"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "rows": {
        "items": {
          "$ref": "#/$defs/RipleyRow"
        },
        "type": "array"
      }
    },
    "required": [
      "rows"
    ],
    "title": "RipleyOutput",
    "type": "object"
  }
}
```

</details>

### `analysis.inequality`

The Gini coefficient, Lorenz curve and Theil's T index of a list of non-negative values, and with groups Theil's T split into between and within groups.

Categories: read.

Parameters:

- `groups` (array, optional): The group of each value (a number from 0), to split Theil's T into between and within groups (Shorrocks 1980).
- `values` (list of number): Non-negative values (wealth, harvests, house sizes), at least one positive.

Result: InequalityOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "groups": {
        "description": "The group of each value (a number from 0), to split Theil's T into between and within\ngroups (Shorrocks 1980).",
        "items": {
          "format": "uint",
          "minimum": 0,
          "type": "integer"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "values": {
        "description": "Non-negative values (wealth, harvests, house sizes), at least one positive.",
        "items": {
          "format": "double",
          "type": "number"
        },
        "type": "array"
      }
    },
    "required": [
      "values"
    ],
    "title": "InequalityParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Decomposition": {
        "properties": {
          "between": {
            "format": "double",
            "type": "number"
          },
          "within": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "between",
          "within"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "decomposition": {
        "anyOf": [
          {
            "$ref": "#/$defs/Decomposition"
          },
          {
            "type": "null"
          }
        ]
      },
      "gini": {
        "format": "double",
        "type": "number"
      },
      "lorenz": {
        "description": "Points `[population share, value share]` of the Lorenz curve.",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "maxItems": 2,
          "minItems": 2,
          "type": "array"
        },
        "type": "array"
      },
      "theil": {
        "description": "Theil's T (Theil 1967): 0 for equal values, `ln N` when one of N holds everything.",
        "format": "double",
        "type": "number"
      }
    },
    "required": [
      "gini",
      "theil",
      "lorenz"
    ],
    "title": "InequalityOutput",
    "type": "object"
  }
}
```

</details>

### `analysis.aoristic`

Aoristic sums (Ratcliffe 2000; Crema 2012): each site's one unit of probability spread uniformly over its date range and added up in each time bin.

Categories: read.

Parameters:

- `bins` (list of list of number): The time bins, `[start, end)`, sorted and not overlapping.
- `ranges` (list of list of number): Each site's possible dates, `[start, end]` in the same units as the bins (years, say).

Result: AoristicOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "bins": {
        "description": "The time bins, `[start, end)`, sorted and not overlapping.",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "maxItems": 2,
          "minItems": 2,
          "type": "array"
        },
        "type": "array"
      },
      "ranges": {
        "description": "Each site's possible dates, `[start, end]` in the same units as the bins (years, say).",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "maxItems": 2,
          "minItems": 2,
          "type": "array"
        },
        "type": "array"
      }
    },
    "required": [
      "ranges",
      "bins"
    ],
    "title": "AoristicParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "sums": {
        "description": "The expected number of sites in each bin.",
        "items": {
          "format": "double",
          "type": "number"
        },
        "type": "array"
      }
    },
    "required": [
      "sums"
    ],
    "title": "AoristicOutput",
    "type": "object"
  }
}
```

</details>

### `analysis.power_spectrum`

The log-log slope of a time series' periodogram (Priestley 1981), which says its noise colour: white about 0, pink about -1, brown about -2.

Categories: read.

Parameters:

- `max_frequency` (integer): The highest bin fitted, at most `N / 2`.
- `min_frequency` (integer): The lowest frequency bin fitted (from 1; frequency is `k / N` cycles per sample).
- `series` (list of number): A time series of the model's measurements.

Result: PowerSpectrumOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "max_frequency": {
        "description": "The highest bin fitted, at most `N / 2`.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "min_frequency": {
        "description": "The lowest frequency bin fitted (from 1; frequency is `k / N` cycles per sample).",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "series": {
        "description": "A time series of the model's measurements.",
        "items": {
          "format": "double",
          "type": "number"
        },
        "type": "array"
      }
    },
    "required": [
      "series",
      "min_frequency",
      "max_frequency"
    ],
    "title": "PowerSpectrumParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "points": {
        "description": "The `[log10 frequency, log10 power]` points fitted.",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "maxItems": 2,
          "minItems": 2,
          "type": "array"
        },
        "type": "array"
      },
      "slope": {
        "description": "The slope of log10 power on log10 frequency: about 0 for white noise, -1 for pink and\n-2 for brown.",
        "format": "double",
        "type": "number"
      }
    },
    "required": [
      "slope",
      "points"
    ],
    "title": "PowerSpectrumOutput",
    "type": "object"
  }
}
```

</details>

### `analysis.dfa`

Detrended fluctuation analysis (DFA-1) of a time series: its scaling exponent alpha, another measure of noise colour.

Categories: read.

Parameters:

- `max_box` (integer)
- `min_box` (integer): The smallest box size (at least 4).
- `n_boxes` (integer): How many box sizes between them.
- `series` (list of number)

Result: DfaOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "max_box": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "min_box": {
        "description": "The smallest box size (at least 4).",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "n_boxes": {
        "description": "How many box sizes between them.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "series": {
        "items": {
          "format": "double",
          "type": "number"
        },
        "type": "array"
      }
    },
    "required": [
      "series",
      "min_box",
      "max_box",
      "n_boxes"
    ],
    "title": "DfaParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "alpha": {
        "description": "The scaling exponent: about 0.5 for white noise, 1 for pink, 1.5 for brown.",
        "format": "double",
        "type": "number"
      },
      "points": {
        "description": "The `[log10 box size, log10 fluctuation]` points fitted.",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "maxItems": 2,
          "minItems": 2,
          "type": "array"
        },
        "type": "array"
      }
    },
    "required": [
      "alpha",
      "points"
    ],
    "title": "DfaOutput",
    "type": "object"
  }
}
```

</details>

### `analysis.brainerd_robinson`

The Brainerd-Robinson similarity coefficient (Brainerd 1951; Robinson 1951) between every pair of assemblages, from their artifact-type counts.

Categories: read.

Parameters:

- `assemblages` (list of list of number): One row of artifact-type counts for each assemblage, the types in the same order.
- `names` (array, optional): Names of the assemblages, for the result; numbers from 0 when left out.

Result: BrainerdRobinsonOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "assemblages": {
        "description": "One row of artifact-type counts for each assemblage, the types in the same order.",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "type": "array"
        },
        "type": "array"
      },
      "names": {
        "description": "Names of the assemblages, for the result; numbers from 0 when left out.",
        "items": {
          "type": "string"
        },
        "type": [
          "array",
          "null"
        ]
      }
    },
    "required": [
      "assemblages"
    ],
    "title": "BrainerdRobinsonParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "matrix": {
        "description": "`matrix[i][j]` is the coefficient of assemblages i and j: 200 for identical\npercentage profiles, 0 for none in common, `null` for an assemblage with no artifacts.",
        "items": {
          "items": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "type": "array"
        },
        "type": "array"
      },
      "names": {
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "required": [
      "names",
      "matrix"
    ],
    "title": "BrainerdRobinsonOutput",
    "type": "object"
  }
}
```

</details>

### `analysis.paired_comparison`

Compares two parameter settings run with common random numbers (the same seeds): the paired differences first minus second, their mean and a 95% t-interval for it.

Categories: read.

Parameters:

- `first` (list of number): An output of the first setting for each seed.
- `second` (list of number): The same output of the second setting, run with the same seeds.
- `seeds` (list of integer): The seeds both settings were run with.

Result: AnyValue

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "first": {
        "description": "An output of the first setting for each seed.",
        "items": {
          "format": "double",
          "type": "number"
        },
        "type": "array"
      },
      "second": {
        "description": "The same output of the second setting, run with the same seeds.",
        "items": {
          "format": "double",
          "type": "number"
        },
        "type": "array"
      },
      "seeds": {
        "description": "The seeds both settings were run with.",
        "items": {
          "format": "int64",
          "type": "integer"
        },
        "type": "array"
      }
    },
    "required": [
      "seeds",
      "first",
      "second"
    ],
    "title": "PairedComparisonParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "title": "AnyValue"
  }
}
```

</details>

### `analysis.brainerd_robinson_network`

The network of assemblages joined by Brainerd-Robinson similarity (Peeples and Roberts 2013): ties at or above a threshold, or every pair weighted by its coefficient, with each assemblage's degree, strength and connected component.

Categories: read.

Parameters:

- `assemblages` (list of list of number): One row of artifact-type counts for each assemblage, the types in the same order.
- `names` (array, optional): Names of the assemblages; numbers from 0 when left out.
- `threshold` (number, optional): Join two assemblages when their coefficient is at least this (0 to 200). Left out, every pair that has a coefficient is joined and the coefficient is the tie's weight.

Result: BrainerdRobinsonNetworkOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "assemblages": {
        "description": "One row of artifact-type counts for each assemblage, the types in the same order.",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "type": "array"
        },
        "type": "array"
      },
      "names": {
        "description": "Names of the assemblages; numbers from 0 when left out.",
        "items": {
          "type": "string"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "threshold": {
        "description": "Join two assemblages when their coefficient is at least this (0 to 200). Left out, every\npair that has a coefficient is joined and the coefficient is the tie's weight.",
        "format": "double",
        "type": [
          "number",
          "null"
        ]
      }
    },
    "required": [
      "assemblages"
    ],
    "title": "BrainerdRobinsonNetworkParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "NetworkNode": {
        "properties": {
          "component": {
            "description": "Its connected component, numbered from 0.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "degree": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "name": {
            "type": "string"
          },
          "strength": {
            "description": "The sum of the weights of its ties.",
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "name",
          "degree",
          "strength",
          "component"
        ],
        "type": "object"
      },
      "NetworkTie": {
        "properties": {
          "a": {
            "type": "string"
          },
          "b": {
            "type": "string"
          },
          "coefficient": {
            "description": "The Brainerd-Robinson coefficient, 0 to 200.",
            "format": "double",
            "type": "number"
          },
          "weight": {
            "description": "The coefficient over 200.",
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "a",
          "b",
          "coefficient",
          "weight"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "components": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "nodes": {
        "items": {
          "$ref": "#/$defs/NetworkNode"
        },
        "type": "array"
      },
      "ties": {
        "items": {
          "$ref": "#/$defs/NetworkTie"
        },
        "type": "array"
      }
    },
    "required": [
      "nodes",
      "ties",
      "components"
    ],
    "title": "BrainerdRobinsonNetworkOutput",
    "type": "object"
  }
}
```

</details>

### `analysis.sum_calibration`

Calibrates radiocarbon dates on a calibration curve you supply (Stuiver and Reimer 1993; Bronk Ramsey 2009) and adds up their probabilities: the summed probability distribution used as a proxy for activity through time.

Categories: read.

Parameters:

- `curve` (array, optional): The calibration curve as rows of `[calendar age BP, radiocarbon age BP, sigma]`. Give this or `curve_file`.
- `curve_file` (string, optional): A calibration curve file in the project (IntCal20, SHCal20 or Marine20 `.14c`, or a table of `cal BP, 14C BP, sigma`), relative to the model's folder.
- `dates` (list of list of number): The radiocarbon dates, each `[age BP, error]`.
- `from` (number): The first calendar year (BP) of the result.
- `normalize` (boolean, optional): Divide the sum by the number of dates, so it integrates to 1.
- `ranges` (number, optional): Also give, for each date, the shortest ranges holding this probability (0.954 for the usual 2-sigma range).
- `step` (number, optional): The step between calendar years (default 1).
- `to` (number): The last calendar year (BP) of the result.

Result: SumCalibrationOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "curve": {
        "description": "The calibration curve as rows of `[calendar age BP, radiocarbon age BP, sigma]`. Give\nthis or `curve_file`.",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "maxItems": 3,
          "minItems": 3,
          "type": "array"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "curve_file": {
        "description": "A calibration curve file in the project (IntCal20, SHCal20 or Marine20 `.14c`, or a\ntable of `cal BP, 14C BP, sigma`), relative to the model's folder.",
        "type": [
          "string",
          "null"
        ]
      },
      "dates": {
        "description": "The radiocarbon dates, each `[age BP, error]`.",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "maxItems": 2,
          "minItems": 2,
          "type": "array"
        },
        "type": "array"
      },
      "from": {
        "description": "The first calendar year (BP) of the result.",
        "format": "double",
        "type": "number"
      },
      "normalize": {
        "default": false,
        "description": "Divide the sum by the number of dates, so it integrates to 1.",
        "type": "boolean"
      },
      "ranges": {
        "description": "Also give, for each date, the shortest ranges holding this probability (0.954 for the\nusual 2-sigma range).",
        "format": "double",
        "type": [
          "number",
          "null"
        ]
      },
      "step": {
        "description": "The step between calendar years (default 1).",
        "format": "double",
        "type": [
          "number",
          "null"
        ]
      },
      "to": {
        "description": "The last calendar year (BP) of the result.",
        "format": "double",
        "type": "number"
      }
    },
    "required": [
      "dates",
      "from",
      "to"
    ],
    "title": "SumCalibrationParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "DateRanges": {
        "properties": {
          "date": {
            "description": "The date, `[age BP, error]`.",
            "items": {
              "format": "double",
              "type": "number"
            },
            "maxItems": 2,
            "minItems": 2,
            "type": "array"
          },
          "ranges": {
            "description": "`[from, to]` calendar years BP.",
            "items": {
              "items": {
                "format": "double",
                "type": "number"
              },
              "maxItems": 2,
              "minItems": 2,
              "type": "array"
            },
            "type": "array"
          }
        },
        "required": [
          "date",
          "ranges"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "ranges": {
        "items": {
          "$ref": "#/$defs/DateRanges"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "sum": {
        "description": "The summed probability for each year, per year.",
        "items": {
          "format": "double",
          "type": "number"
        },
        "type": "array"
      },
      "years": {
        "description": "The calendar years BP.",
        "items": {
          "format": "double",
          "type": "number"
        },
        "type": "array"
      }
    },
    "required": [
      "years",
      "sum"
    ],
    "title": "SumCalibrationOutput",
    "type": "object"
  }
}
```

</details>

### `flow.read`

Reads the model's flowchart: agent types and variables, parameters, procedures with the agents they run as, what each calls, reads, writes, creates and removes, the order of steps in setup and go, outputs, data files, decision rules and analyses, and the ODD process overview built from it. A model can have several concept charts (an annual one beside a monthly one, say): the result lists them, and "chart" picks one by name; the main chart, which Build code builds from, if left out.

Categories: read.

Parameters:

- `chart` (string, optional): Which of the model's charts, by name (the result lists them); the main chart if left out.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: FlowReadOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "chart": {
        "default": null,
        "description": "Which of the model's charts, by name (the result lists them); the main chart if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "FlowReadParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Behavior": {
        "description": "What a `behavior` row holds, for its details.",
        "properties": {
          "options": {
            "description": "The options the agents choose between (\"expand\", \"hold\", \"retire\").",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "outputs": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "paradigm": {
            "description": "The paradigm `behavior.toml` sets for the agent type (\"random-utility\").",
            "type": [
              "string",
              "null"
            ]
          },
          "paradigms": {
            "description": "The paradigms its agents can be given, when the settings allow more than one.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "procedures": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "settings": {
            "description": "The names folded into the row, by kind.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "variables": {
            "items": {
              "type": "string"
            },
            "type": "array"
          }
        },
        "required": [
          "settings",
          "variables",
          "procedures",
          "outputs"
        ],
        "type": "object"
      },
      "Block": {
        "properties": {
          "behavior": {
            "anyOf": [
              {
                "$ref": "#/$defs/Behavior"
              },
              {
                "type": "null"
              }
            ],
            "description": "For an agent type's `behavior` row: the paradigm folded into it ([`behavior`])."
          },
          "code": {
            "description": "For a block in a concept chart whose code was built: the block of the code\nit was built into, which it stands for (the block is then bound).",
            "type": [
              "string",
              "null"
            ]
          },
          "container": {
            "description": "For a variable or a concept chart's state: the agent block it is a row of (its owner's\ncontainer), which places it ([`contain`]).",
            "type": [
              "string",
              "null"
            ]
          },
          "conventions": {
            "description": "For a process in a concept chart: the conventions the chart says it follows.",
            "items": {
              "$ref": "#/$defs/Convention"
            },
            "type": "array"
          },
          "description": {
            "description": "For a block in a concept chart: what it stands for, in the user's words.",
            "type": [
              "string",
              "null"
            ]
          },
          "detail": {
            "description": "A short description: \"slider 0 to 100\", \"monitor\", \"reads data/map.txt\".",
            "type": [
              "string",
              "null"
            ]
          },
          "entry": {
            "description": "For a procedure that a button or an experiment runs: \"button\", \"forever button\",\n\"experiment\".",
            "type": [
              "string",
              "null"
            ]
          },
          "group": {
            "description": "The code section the definition is in, when the code is split.",
            "type": [
              "string",
              "null"
            ]
          },
          "height": {
            "format": "double",
            "type": "number"
          },
          "hidden": {
            "type": "boolean"
          },
          "id": {
            "description": "Stable while the name stays the same: `proc:GO`, `var:WOLVES:ENERGY`, `param:DENSITY`.",
            "type": "string"
          },
          "kind": {
            "$ref": "#/$defs/BlockKind"
          },
          "location": {
            "anyOf": [
              {
                "$ref": "#/$defs/DefinedAt"
              },
              {
                "type": "null"
              }
            ]
          },
          "name": {
            "description": "The name as written in the code, or the label of a metric.",
            "type": "string"
          },
          "note": {
            "type": [
              "string",
              "null"
            ]
          },
          "owner": {
            "description": "For a variable, the agent block that owns it. For a procedure, the agent block it runs\nas, when that is known.",
            "type": [
              "string",
              "null"
            ]
          },
          "parts": {
            "description": "For a concept block standing for several blocks of the code: those in the code, in\norder ([`FlowFile::parts`]). Such a block is bound, as one with `code` is.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "role": {
            "anyOf": [
              {
                "$ref": "#/$defs/Role"
              },
              {
                "type": "null"
              }
            ],
            "description": "For a process in a concept chart: natural or social."
          },
          "slider": {
            "description": "For a state or agent type in a concept chart: its starting value or count\nis a slider.",
            "type": "boolean"
          },
          "state": {
            "$ref": "#/$defs/BlockState"
          },
          "style": {
            "anyOf": [
              {
                "$ref": "#/$defs/NoteStyle"
              },
              {
                "type": "null"
              }
            ],
            "description": "For a concept chart's note: its style ([`text::NoteStyle`]), which sizes it."
          },
          "warning": {
            "description": "Why the code behind the block is likely a mistake, with how to fix it: a breed standing\nin for NetLogo's own patches or observer ([`logos_syntax::stand_in`]).",
            "type": [
              "string",
              "null"
            ]
          },
          "width": {
            "format": "double",
            "type": "number"
          },
          "x": {
            "format": "double",
            "type": "number"
          },
          "y": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "id",
          "kind",
          "name",
          "state",
          "x",
          "y",
          "width",
          "height",
          "hidden"
        ],
        "type": "object"
      },
      "BlockKind": {
        "oneOf": [
          {
            "const": "agent",
            "description": "An agent type: a breed, turtles, patches, links, or the observer (which owns globals).",
            "type": "string"
          },
          {
            "const": "variable",
            "description": "A state variable: a global or an agent variable.",
            "type": "string"
          },
          {
            "const": "parameter",
            "description": "A global an interface widget defines (slider, switch, chooser, input box).",
            "type": "string"
          },
          {
            "const": "process",
            "description": "A command procedure (`to`).",
            "type": "string"
          },
          {
            "const": "reporter",
            "description": "A reporter procedure (`to-report`).",
            "type": "string"
          },
          {
            "const": "decision",
            "description": "A behavior-library decision rule.",
            "type": "string"
          },
          {
            "const": "metric",
            "description": "What the model reports: a monitor, a plot, or a BehaviorSpace metric.",
            "type": "string"
          },
          {
            "const": "data",
            "description": "A file the code reads or writes.",
            "type": "string"
          },
          {
            "const": "analysis",
            "description": "An analysis.",
            "type": "string"
          },
          {
            "const": "note",
            "description": "Text the user added.",
            "type": "string"
          },
          {
            "const": "state",
            "description": "A quantity in a concept chart (a fish stock, a price), owned by an agent type, the\npatches or the world; it has no code yet.",
            "type": "string"
          }
        ]
      },
      "BlockState": {
        "description": "Whether a block is in the code.",
        "oneOf": [
          {
            "const": "bound",
            "description": "Bound to a name in the code.",
            "type": "string"
          },
          {
            "const": "planned",
            "description": "Drawn by the user; its code hasn't been written yet.",
            "type": "string"
          }
        ]
      },
      "Chart": {
        "description": "One chart of a model.",
        "properties": {
          "file": {
            "description": "The chart's file, beside the model, whether or not it exists yet.",
            "type": "string"
          },
          "first": {
            "description": "The first chart, `<model>.flow.json`.",
            "type": "boolean"
          },
          "main": {
            "description": "The model's main chart, which Build code and Fill in build from.",
            "type": "boolean"
          },
          "name": {
            "description": "What the chart is called; flowchart capabilities and commands take it as `chart`.",
            "type": "string"
          }
        },
        "required": [
          "name",
          "file",
          "first",
          "main"
        ],
        "type": "object"
      },
      "ChartSettings": {
        "description": "The settings of one concept chart, kept in its diagram file.",
        "properties": {
          "colors": {
            "additionalProperties": false,
            "description": "A CSS color for each kind (`#2e7d32`); a kind left out has the theme's color.",
            "properties": {
              "agent": {
                "type": "string"
              },
              "decision": {
                "type": "string"
              },
              "natural": {
                "type": "string"
              },
              "note": {
                "type": "string"
              },
              "social": {
                "type": "string"
              },
              "state": {
                "type": "string"
              }
            },
            "type": "object"
          },
          "direction": {
            "$ref": "#/$defs/Direction",
            "default": "down"
          },
          "rateSliders": {
            "description": "Whether an influence's rate and a decision's threshold are sliders when their edge\ndoesn't say; otherwise they are values set in `setup`.",
            "type": "boolean"
          },
          "shapes": {
            "additionalProperties": false,
            "default": {},
            "description": "A shape for each kind; a kind left out has its default.",
            "properties": {
              "agent": {
                "$ref": "#/$defs/Shape"
              },
              "decision": {
                "$ref": "#/$defs/Shape"
              },
              "natural": {
                "$ref": "#/$defs/Shape"
              },
              "note": {
                "$ref": "#/$defs/Shape"
              },
              "social": {
                "$ref": "#/$defs/Shape"
              },
              "state": {
                "$ref": "#/$defs/Shape"
              }
            },
            "type": "object"
          },
          "timeUnit": {
            "default": "year",
            "description": "What one step of the sequence stands for: \"year\", \"day\", \"season\".",
            "type": "string"
          }
        },
        "type": "object"
      },
      "Convention": {
        "description": "A modeling convention the chart says a block follows. Build code adds no\nconvention on its own; it writes the code for the ones the chart states.",
        "oneOf": [
          {
            "const": "random",
            "description": "A process that varies at random (\"Weather: calm and stormy years\"): a state it changes\ntakes a random value in its range each time step, or changes by a random amount\ninstead of a fixed rate.",
            "type": "string"
          }
        ]
      },
      "Count": {
        "description": "How many agents of a type setup makes.",
        "properties": {
          "count": {
            "type": "string"
          },
          "owner": {
            "type": "string"
          }
        },
        "required": [
          "owner",
          "count"
        ],
        "type": "object"
      },
      "DefinedAt": {
        "description": "Where a block is defined: a source and a byte range in its text.",
        "properties": {
          "end": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "file": {
            "description": "`None` for the model's code; otherwise the `__includes` file as written.",
            "type": [
              "string",
              "null"
            ]
          },
          "start": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          }
        },
        "required": [
          "start",
          "end"
        ],
        "type": "object"
      },
      "Diagram": {
        "properties": {
          "blocks": {
            "items": {
              "$ref": "#/$defs/Block"
            },
            "type": "array"
          },
          "chart": {
            "anyOf": [
              {
                "$ref": "#/$defs/ChartSettings"
              },
              {
                "type": "null"
              }
            ],
            "description": "The concept chart's settings, when the diagram file has them."
          },
          "edges": {
            "items": {
              "$ref": "#/$defs/Edge"
            },
            "type": "array"
          },
          "ends": {
            "description": "How a run ends: `go` stopping itself, and the experiments' limits ([`ends`]).",
            "items": {
              "$ref": "#/$defs/End"
            },
            "type": "array"
          },
          "missing": {
            "description": "Blocks the diagram file places that are no longer in the code (renamed or deleted).",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "schedules": {
            "items": {
              "$ref": "#/$defs/Schedule"
            },
            "type": "array"
          },
          "setup": {
            "anyOf": [
              {
                "$ref": "#/$defs/Setup"
              },
              {
                "type": "null"
              }
            ],
            "description": "What `setup` starts the model with, for the concept chart's Setup box ([`setup`])."
          }
        },
        "required": [
          "blocks",
          "edges",
          "schedules",
          "missing"
        ],
        "type": "object"
      },
      "Direction": {
        "description": "Which way the sequence of a time step runs.",
        "oneOf": [
          {
            "const": "down",
            "description": "Top to bottom; a decision's branches side by side.",
            "type": "string"
          },
          {
            "const": "right",
            "description": "Left to right; a decision's branches one above the other.",
            "type": "string"
          }
        ]
      },
      "Edge": {
        "properties": {
          "after": {
            "description": "For a planned call: the caller's step it comes after.",
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "conditional": {
            "description": "Every use is inside `if`, `ifelse` or `while`.",
            "type": "boolean"
          },
          "context": {
            "description": "The agent block the code runs as, when it is not the caller's own (inside `ask`).",
            "type": [
              "string",
              "null"
            ]
          },
          "count": {
            "description": "How many places in the code this edge stands for.",
            "format": "uint32",
            "minimum": 0,
            "type": "integer"
          },
          "from": {
            "type": "string"
          },
          "fromSide": {
            "anyOf": [
              {
                "$ref": "#/$defs/Side"
              },
              {
                "type": "null"
              }
            ],
            "description": "For a line of a concept chart: the side of the block it leaves and of the block it comes\ninto, when the user chose them (Ctrl and a drag of the line's end); none leaves the side\nto the layout."
          },
          "kind": {
            "$ref": "#/$defs/EdgeKind"
          },
          "label": {
            "description": "For a decision's outcome in a concept chart: the answer it stands for.",
            "type": [
              "string",
              "null"
            ]
          },
          "planned": {
            "description": "Drawn by the user; no code yet.",
            "type": "boolean"
          },
          "sign": {
            "anyOf": [
              {
                "$ref": "#/$defs/Sign"
              },
              {
                "type": "null"
              }
            ],
            "description": "For an influence in a concept chart: its direction, when the user gave one."
          },
          "slider": {
            "description": "For an influence in a concept chart: whether its rate or threshold is a\nslider; none when the chart's default decides.",
            "type": [
              "boolean",
              "null"
            ]
          },
          "to": {
            "type": "string"
          },
          "toSide": {
            "anyOf": [
              {
                "$ref": "#/$defs/Side"
              },
              {
                "type": "null"
              }
            ]
          }
        },
        "required": [
          "from",
          "to",
          "kind",
          "count",
          "conditional",
          "planned"
        ],
        "type": "object"
      },
      "EdgeKind": {
        "oneOf": [
          {
            "const": "calls",
            "description": "A procedure, metric or button runs a procedure.",
            "type": "string"
          },
          {
            "const": "reads",
            "description": "Uses a variable's or parameter's value, or reads a data file.",
            "type": "string"
          },
          {
            "const": "writes",
            "description": "Sets a variable, or writes a data file.",
            "type": "string"
          },
          {
            "const": "runsAfter",
            "description": "The next step of an entry procedure's schedule.",
            "type": "string"
          },
          {
            "const": "creates",
            "description": "Creates agents of a type (`create-<breeds>`, `hatch`, `sprout`).",
            "type": "string"
          },
          {
            "const": "removes",
            "description": "Removes agents of a type (`die`).",
            "type": "string"
          },
          {
            "const": "leadsTo",
            "description": "In a concept chart: the next process or decision within one time step.",
            "type": "string"
          },
          {
            "const": "yes",
            "description": "In a concept chart: what follows when a decision's answer is yes.",
            "type": "string"
          },
          {
            "const": "no",
            "description": "In a concept chart: what follows when a decision's answer is no.",
            "type": "string"
          },
          {
            "const": "outcome",
            "description": "In a concept chart: what follows when a decision with more than two answers picks the\none the edge's label names (\"expand\"); a decision's answers are either yes and no or\nsuch outcomes.",
            "type": "string"
          },
          {
            "const": "influences",
            "description": "In a concept chart: a state acts on a process, a decision or another state, or a\nprocess changes a state.",
            "type": "string"
          }
        ]
      },
      "End": {
        "description": "One way a run ends.",
        "properties": {
          "after": {
            "description": "An experiment's time limit, in ticks.",
            "format": "uint64",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "by": {
            "description": "Who ends it: `go`, or an experiment's name.",
            "type": "string"
          },
          "condition": {
            "description": "The condition, as written (`ticks >= 120`); none when `go` stops every time or an\nexperiment has only a time limit.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "by"
        ],
        "type": "object"
      },
      "NoteFont": {
        "description": "A note's font. Each is a font the app bundles or a family every system has, since the app\nloads no fonts from the web.",
        "oneOf": [
          {
            "const": "sans",
            "description": "The app's own sans serif (IBM Plex Sans).",
            "type": "string"
          },
          {
            "const": "system",
            "description": "The system's interface font.",
            "type": "string"
          },
          {
            "const": "serif",
            "description": "The system's serif.",
            "type": "string"
          },
          {
            "const": "mono",
            "description": "The app's monospace (IBM Plex Mono).",
            "type": "string"
          },
          {
            "const": "hand",
            "description": "The system's handwriting font.",
            "type": "string"
          }
        ]
      },
      "NoteStyle": {
        "additionalProperties": false,
        "description": "The style of a concept chart's note. Every field is optional; one left out has its\ndefault, so `{}` is a note with the default look.",
        "properties": {
          "align": {
            "anyOf": [
              {
                "$ref": "#/$defs/TextAlign"
              },
              {
                "type": "null"
              }
            ],
            "description": "Centered when left out."
          },
          "bold": {
            "type": "boolean"
          },
          "color": {
            "description": "The text's color as `#rrggbb`; the theme's text color when left out.",
            "type": [
              "string",
              "null"
            ]
          },
          "font": {
            "anyOf": [
              {
                "$ref": "#/$defs/NoteFont"
              },
              {
                "type": "null"
              }
            ]
          },
          "italic": {
            "description": "Left out, a boxed note is italic and plain text isn't.",
            "type": [
              "boolean",
              "null"
            ]
          },
          "plain": {
            "description": "Plain text, with no box around it.",
            "type": "boolean"
          },
          "runs": {
            "description": "The note's text in pieces, each with its own style, when some of its words differ from\nthe rest; joined, their texts are the note's text exactly. Left out, the whole note has\nthe style above.",
            "items": {
              "$ref": "#/$defs/TextRun"
            },
            "type": "array"
          },
          "size": {
            "description": "The size of the text in pixels at 100% zoom, from 4 to 400; 12 when left out.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "underline": {
            "type": "boolean"
          },
          "vertical": {
            "anyOf": [
              {
                "$ref": "#/$defs/Vertical"
              },
              {
                "type": "null"
              }
            ],
            "description": "Turned a quarter turn; left out, it reads across."
          },
          "width": {
            "description": "The width its lines wrap at, in pixels along the text (before it is turned). Left out,\na boxed note is as wide as other blocks and plain text is as wide as its longest line.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "Role": {
        "description": "What a process in a concept chart stands for.",
        "oneOf": [
          {
            "const": "natural",
            "description": "Weather, growth, erosion: what happens without anyone deciding it.",
            "type": "string"
          },
          {
            "const": "social",
            "description": "Planting, trading, policy: what people or institutions do.",
            "type": "string"
          }
        ]
      },
      "Schedule": {
        "description": "The steps of a command procedure in code order. For the entry procedures (which come first\nin [`Diagram::schedules`]) this is the \"process overview and scheduling\" part of ODD.",
        "properties": {
          "entry": {
            "type": "string"
          },
          "steps": {
            "items": {
              "$ref": "#/$defs/Step"
            },
            "type": "array"
          }
        },
        "required": [
          "entry",
          "steps"
        ],
        "type": "object"
      },
      "Setup": {
        "description": "What setup starts the model with.",
        "properties": {
          "counts": {
            "items": {
              "$ref": "#/$defs/Count"
            },
            "type": "array"
          },
          "starts": {
            "items": {
              "$ref": "#/$defs/Start"
            },
            "type": "array"
          }
        },
        "required": [
          "starts"
        ],
        "type": "object"
      },
      "Shape": {
        "description": "The outline of a concept block.",
        "oneOf": [
          {
            "enum": [
              "rectangle",
              "ellipse",
              "diamond",
              "hexagon",
              "parallelogram"
            ],
            "type": "string"
          },
          {
            "const": "rounded",
            "description": "A rectangle with rounded corners.",
            "type": "string"
          },
          {
            "const": "titled",
            "description": "A box with a title bar, as agent types are drawn in a diagram read from code.",
            "type": "string"
          },
          {
            "const": "note",
            "description": "A sheet with a folded corner.",
            "type": "string"
          }
        ]
      },
      "Side": {
        "description": "A side of a block, where a line of the concept chart joins it.",
        "enum": [
          "top",
          "right",
          "bottom",
          "left"
        ],
        "type": "string"
      },
      "Sign": {
        "description": "The direction of an influence: more of the source means more (`+`) or less (`-`) of the\ntarget.",
        "enum": [
          "+",
          "-"
        ],
        "type": "string"
      },
      "Source": {
        "description": "Where a starting value comes from.",
        "oneOf": [
          {
            "const": "data",
            "description": "Data read from a file, in a procedure that reads one.",
            "type": "string"
          },
          {
            "const": "widget",
            "description": "A slider, chooser, switch or input box (`widget` names which).",
            "type": "string"
          },
          {
            "const": "formula",
            "description": "An expression of other values.",
            "type": "string"
          },
          {
            "const": "value",
            "description": "A number, a word, a list, a color or `nobody`.",
            "type": "string"
          }
        ]
      },
      "Start": {
        "description": "One variable `setup` gives a value.",
        "properties": {
          "note": {
            "description": "The comment at the end of its line.",
            "type": [
              "string",
              "null"
            ]
          },
          "owner": {
            "description": "The agent block that owns it (`agent:OBSERVER` for a global).",
            "type": "string"
          },
          "source": {
            "$ref": "#/$defs/Source"
          },
          "value": {
            "description": "The value as written (`initial-topsoil`, `40`, `800 * initial-farm-size`).",
            "type": "string"
          },
          "variable": {
            "type": "string"
          },
          "via": {
            "description": "The procedure setup runs that sets it, when not setup itself (`read-data`).",
            "type": [
              "string",
              "null"
            ]
          },
          "widget": {
            "description": "For a widget: its kind (`slider`, `chooser`, `switch`, `input box`).",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "owner",
          "variable",
          "source",
          "value"
        ],
        "type": "object"
      },
      "Step": {
        "description": "One step of an entry procedure: a procedure it runs, in code order.",
        "properties": {
          "block": {
            "type": "string"
          },
          "conditional": {
            "type": "boolean"
          },
          "context": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "block",
          "conditional"
        ],
        "type": "object"
      },
      "TextAlign": {
        "description": "How the lines of a note line up.",
        "enum": [
          "left",
          "center",
          "right"
        ],
        "type": "string"
      },
      "TextRun": {
        "additionalProperties": false,
        "description": "A piece of a note's text with a style of its own; a field left out is the note's.",
        "properties": {
          "bold": {
            "type": [
              "boolean",
              "null"
            ]
          },
          "color": {
            "description": "`#rrggbb`.",
            "type": [
              "string",
              "null"
            ]
          },
          "italic": {
            "type": [
              "boolean",
              "null"
            ]
          },
          "size": {
            "description": "From 4 to 400 pixels.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "text": {
            "type": "string"
          },
          "underline": {
            "type": [
              "boolean",
              "null"
            ]
          }
        },
        "required": [
          "text"
        ],
        "type": "object"
      },
      "Vertical": {
        "description": "A note turned a quarter turn, to label a column or a section.",
        "oneOf": [
          {
            "const": "up",
            "description": "Turned to the left: it reads from bottom to top.",
            "type": "string"
          },
          {
            "const": "down",
            "description": "Turned to the right: it reads from top to bottom.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "chart": {
        "$ref": "#/$defs/Chart",
        "description": "The chart read."
      },
      "charts": {
        "description": "Every chart of the model: the first (`<model>.flow.json`), then the others\n(`<model>.<name>.flow.json`). Build code builds from the main one.",
        "items": {
          "$ref": "#/$defs/Chart"
        },
        "type": "array"
      },
      "diagram": {
        "$ref": "#/$defs/Diagram",
        "description": "Blocks (agent types with their variables, parameters, procedures, decision rules,\noutputs, data files, analyses, and planned blocks), edges, and the steps of each\ncommand procedure in code order, entries first."
      },
      "oddSchedule": {
        "description": "The \"process overview and scheduling\" part of ODD, in Markdown, from the steps of the\nprocedures that buttons and experiments run.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "diagram",
      "chart",
      "charts"
    ],
    "title": "FlowReadOutput",
    "type": "object"
  }
}
```

</details>

### `flow.add`

Adds agent types, variables, parameters (as widgets), procedures and steps to the model, as the Flowchart's Add does: it only inserts lines, places a new procedure near the procedures for the same agents, and wraps a step in ask when the caller runs as other agents. A last step goes before the caller's tick. A step with "when" (a reporter or condition, such as a decision's reporter) runs only where it holds: {"add": "call", "from": "proc:GO", "to": "proc:ABANDON-LAND", "when": "debt-too-high?"} gives ask homesteads [ if debt-too-high? [ abandon-land ] ]. Where Build code left a line marked "; TODO (fill in):" for a step, fill that line with flow.fill instead, so the step is where the chart puts it. Then check the change with model.diagnostics and try it with model.try_run before saying it works.

Categories: edit.

Parameters:

- `additions` (list of Addition): What to add. Each is `{"add": "agent", "plural", "singular"}`, `{"add": "variable", "owner": "agent:SHEEP", "name"}` (`agent:OBSERVER` for a global), `{"add": "parameter", "name", "widget": "slider"}`, `{"add": "procedure", "name", "reporter", "owner"}` or `{"add": "call", "from": "proc:GO", "to": "proc:GRAZE", "after": 2}` (after the caller's step 2, counting from 0, as `flow.read` lists its steps; the last step if left out).
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "Addition": {
        "description": "Something to add to the model.",
        "oneOf": [
          {
            "description": "A turtle breed.",
            "properties": {
              "add": {
                "const": "agent",
                "type": "string"
              },
              "plural": {
                "type": "string"
              },
              "singular": {
                "type": "string"
              }
            },
            "required": [
              "add",
              "plural",
              "singular"
            ],
            "type": "object"
          },
          {
            "description": "A global (`owner` is `agent:OBSERVER`) or an agent variable.",
            "properties": {
              "add": {
                "const": "variable",
                "type": "string"
              },
              "name": {
                "type": "string"
              },
              "owner": {
                "type": "string"
              }
            },
            "required": [
              "add",
              "owner",
              "name"
            ],
            "type": "object"
          },
          {
            "description": "A global defined by a widget: `slider`, `switch`, `chooser` or `input`.",
            "properties": {
              "add": {
                "const": "parameter",
                "type": "string"
              },
              "name": {
                "type": "string"
              },
              "widget": {
                "type": "string"
              }
            },
            "required": [
              "add",
              "name",
              "widget"
            ],
            "type": "object"
          },
          {
            "properties": {
              "add": {
                "const": "procedure",
                "type": "string"
              },
              "name": {
                "type": "string"
              },
              "owner": {
                "default": null,
                "description": "The agent block it runs as.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "reporter": {
                "type": "boolean"
              }
            },
            "required": [
              "add",
              "name",
              "reporter"
            ],
            "type": "object"
          },
          {
            "description": "`from` runs `to` (both procedure blocks), after its step number `after` (an index into\n`from`'s steps), or as its last step (before `tick` when `from` has it). With `when`, a\nreporter or condition in NetLogo, `to` runs only where it holds, asked of the agents\nthat run `to`: `ask homesteads [ if debt-too-high? [ abandon-land ] ]` (a decision's\nbranch).",
            "properties": {
              "add": {
                "const": "call",
                "type": "string"
              },
              "after": {
                "default": null,
                "format": "uint",
                "minimum": 0,
                "type": [
                  "integer",
                  "null"
                ]
              },
              "from": {
                "type": "string"
              },
              "to": {
                "type": "string"
              },
              "when": {
                "type": [
                  "string",
                  "null"
                ]
              }
            },
            "required": [
              "add",
              "from",
              "to"
            ],
            "type": "object"
          },
          {
            "description": "`procedure` (a procedure block in the code, usually `proc:SETUP`) sets `name`, a\nvariable of `owner`, to `value`, a NetLogo expression: `set` for a global, inside `ask`\nfor an agent variable, before `reset-ticks` when the procedure has it and otherwise as\nits last line. The variable is in the code or added with it (a drag from setup to\npatches or globals on the Flowchart).",
            "properties": {
              "add": {
                "const": "set",
                "type": "string"
              },
              "name": {
                "type": "string"
              },
              "owner": {
                "type": "string"
              },
              "procedure": {
                "type": "string"
              },
              "value": {
                "type": "string"
              }
            },
            "required": [
              "add",
              "procedure",
              "owner",
              "name",
              "value"
            ],
            "type": "object"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "additions": {
        "description": "What to add. Each is `{\"add\": \"agent\", \"plural\", \"singular\"}`, `{\"add\": \"variable\",\n\"owner\": \"agent:SHEEP\", \"name\"}` (`agent:OBSERVER` for a global), `{\"add\": \"parameter\",\n\"name\", \"widget\": \"slider\"}`, `{\"add\": \"procedure\", \"name\", \"reporter\", \"owner\"}` or\n`{\"add\": \"call\", \"from\": \"proc:GO\", \"to\": \"proc:GRAZE\", \"after\": 2}` (after the\ncaller's step 2, counting from 0, as `flow.read` lists its steps; the last step if\nleft out).",
        "items": {
          "$ref": "#/$defs/Addition"
        },
        "type": "array"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "additions"
    ],
    "title": "FlowAddParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `flow.fill`

Fills in lines of the model's code marked "; TODO (fill in):", which building code from a concept chart leaves where the chart doesn't say enough: each fill replaces one marked line with statements (a comment with the line's text is kept above them). Nothing else in the code can change, so what the chart determined stays as it is. Then check the fills with model.diagnostics and try them with model.try_run before saying they work.

Categories: edit.

Parameters:

- `fills` (list of Fill): Code for lines marked `; TODO (fill in):`. Each is `{"todo": "<the line's text after TODO (fill in):>", "code": "<statements that replace the line>"}`, with `"procedure"` when several marked lines say the same.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "Fill": {
        "additionalProperties": false,
        "description": "Code for one line marked [`TODO`].",
        "properties": {
          "code": {
            "description": "The NetLogo that takes the line's place: one or more statements, without `to` or `end`.",
            "type": "string"
          },
          "procedure": {
            "default": null,
            "description": "The procedure the line is in; needed only when several marked lines say the same.",
            "type": [
              "string",
              "null"
            ]
          },
          "todo": {
            "description": "The line's text after \"TODO (fill in):\", as [`todos`] lists it.",
            "type": "string"
          }
        },
        "required": [
          "todo",
          "code"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "fills": {
        "description": "Code for lines marked `; TODO (fill in):`. Each is `{\"todo\": \"<the line's text after\nTODO (fill in):>\", \"code\": \"<statements that replace the line>\"}`, with `\"procedure\"`\nwhen several marked lines say the same.",
        "items": {
          "$ref": "#/$defs/Fill"
        },
        "type": "array"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "fills"
    ],
    "title": "FlowFillParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `flow.concept`

Changes one of the model's concept charts (the Flowchart; "chart" names it, the main chart if left out; with "create": true a chart the model doesn't have yet is made first, blank or a copy of "copyOf", such as an annual chart beside a monthly one) with the edits its canvas makes: adds, changes and removes blocks and edges, marks sliders and random variation, sets the chart's settings or lays it out again, all or none. In the app the edits wait on the canvas for the user to approve or dismiss, unless the user's settings make them at once; the result says which wait, and later calls say what the user decided. It never changes the model's code: flow.build does, and flow.add runs a step from go, setup or another procedure of the code (a call, which a chart edit can't make). Use what the model has: every chart has the patches (agent:PATCHES) and globals (agent:OBSERVER), and the breeds in the code or planned with Add are agent:<NAME>; give a block to one of them as its owner instead of adding an agent type for it, and name a state after a variable its owner already has to use that variable (flow.read lists them).

Categories: edit.

Parameters:

- `chart` (string, optional): Which of the model's charts to change, by name (`flow.read` lists them); the main chart if left out.
- `copyOf` (string, optional): With `create`: the chart to copy, by name.
- `create` (boolean, optional): Make the chart named `chart` first when the model doesn't have it: blank, or a copy of the chart `copyOf` (its blocks, links, notes, settings and layout). `edits` can then be empty. The chart's file is `<model>.<chart>.flow.json`.
- `edits` (list of ConceptEdit): The edits, made in order, all or none, as the Flowchart's canvas sends them: `{"op": "add", "block": {"id": "concept:<n>", "kind": "state", "name": "Fish price", "owner": "agent:OBSERVER", "x": 0, "y": 0, "description": "..."}}` (a new id, `concept:` and a number no block uses; a process is `"kind": "process"` with `"role": "natural"` or `"social"`; the kinds are `process`, `state`, `decision`, `agent` and `note`), `{"op": "change", "id", "name", "kind", "owner", "description", "detail", "slider", "conventions", "style"}` (only the fields that change; a note's `style` is the whole of how its text looks, replacing the one it had, and an added note can have one too: `{"plain": true, "size": 28, "font": "serif", "bold": true, "italic": false, "underline": true, "color": "#1565c0", "align": "left", "vertical": "up", "width": 240}`, each optional: `plain` is text with no box, `size` 4 to 400 pixels, `font` one of `sans`, `system`, `serif`, `mono`, `hand`, `align` `left`, `center` or `right`, `vertical` `up` (reads bottom to top) or `down`, `width` where its lines wrap, and `runs` to style some words: the note's text in pieces, `[{"text": "Plow "}, {"text": "more", "bold": true, "color": "#c62828"}]`, joined exactly its text, each with the `bold`, `italic`, `underline`, `color` and `size` that differ; flow.read gives a note's style), `{"op": "remove", "ids"}`, `{"op": "connect", "from", "to", "kind", "sign", "label"}` (`leadsTo`, `yes`, `no`, `outcome` or `influences`; left out, the blocks' kinds pick it; joining an agent type, of the chart or `agent:<NAME>`, makes it the other block's owner), `{"op": "changeEdge", "from", "to", "kind", "sign", "clearSign", "slider", "clearSlider", "label"}`, `{"op": "disconnect", "from", "to"}`, `{"op": "attach", "from", "to", "fromSide", "toSide"}` (the side, `top`, `right`, `bottom` or `left`, of each block the line joins; one left out goes back to the layout's), `{"op": "addOutcome", "from", "to", "label"}` (a decision with more than two answers, such as a homestead's choice to expand, hold, retire or conserve, has an outcome for each, labeled with the answer and leading to its own step; the first outcome turns the decision's yes and no into outcomes "yes" and "no"; a label is unique to its decision and has no quotes), `{"op": "relabelOutcome", "from", "label", "newLabel"}`, `{"op": "removeOutcome", "from", "label"}`, `{"op": "chart", "settings"}` or `{"op": "layout"}`. Later edits may use the blocks earlier ones add.
- `keepPlaces` (boolean, optional): Keep the `x` and `y` given for added blocks. Otherwise Logos places each added block next to a block it is joined to in the same edits.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: FlowConceptOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "BlockKind": {
        "oneOf": [
          {
            "const": "agent",
            "description": "An agent type: a breed, turtles, patches, links, or the observer (which owns globals).",
            "type": "string"
          },
          {
            "const": "variable",
            "description": "A state variable: a global or an agent variable.",
            "type": "string"
          },
          {
            "const": "parameter",
            "description": "A global an interface widget defines (slider, switch, chooser, input box).",
            "type": "string"
          },
          {
            "const": "process",
            "description": "A command procedure (`to`).",
            "type": "string"
          },
          {
            "const": "reporter",
            "description": "A reporter procedure (`to-report`).",
            "type": "string"
          },
          {
            "const": "decision",
            "description": "A behavior-library decision rule.",
            "type": "string"
          },
          {
            "const": "metric",
            "description": "What the model reports: a monitor, a plot, or a BehaviorSpace metric.",
            "type": "string"
          },
          {
            "const": "data",
            "description": "A file the code reads or writes.",
            "type": "string"
          },
          {
            "const": "analysis",
            "description": "An analysis.",
            "type": "string"
          },
          {
            "const": "note",
            "description": "Text the user added.",
            "type": "string"
          },
          {
            "const": "state",
            "description": "A quantity in a concept chart (a fish stock, a price), owned by an agent type, the\npatches or the world; it has no code yet.",
            "type": "string"
          }
        ]
      },
      "ChartSettings": {
        "description": "The settings of one concept chart, kept in its diagram file.",
        "properties": {
          "colors": {
            "additionalProperties": false,
            "description": "A CSS color for each kind (`#2e7d32`); a kind left out has the theme's color.",
            "properties": {
              "agent": {
                "type": "string"
              },
              "decision": {
                "type": "string"
              },
              "natural": {
                "type": "string"
              },
              "note": {
                "type": "string"
              },
              "social": {
                "type": "string"
              },
              "state": {
                "type": "string"
              }
            },
            "type": "object"
          },
          "direction": {
            "$ref": "#/$defs/Direction",
            "default": "down"
          },
          "rateSliders": {
            "description": "Whether an influence's rate and a decision's threshold are sliders when their edge\ndoesn't say; otherwise they are values set in `setup`.",
            "type": "boolean"
          },
          "shapes": {
            "additionalProperties": false,
            "default": {},
            "description": "A shape for each kind; a kind left out has its default.",
            "properties": {
              "agent": {
                "$ref": "#/$defs/Shape"
              },
              "decision": {
                "$ref": "#/$defs/Shape"
              },
              "natural": {
                "$ref": "#/$defs/Shape"
              },
              "note": {
                "$ref": "#/$defs/Shape"
              },
              "social": {
                "$ref": "#/$defs/Shape"
              },
              "state": {
                "$ref": "#/$defs/Shape"
              }
            },
            "type": "object"
          },
          "timeUnit": {
            "default": "year",
            "description": "What one step of the sequence stands for: \"year\", \"day\", \"season\".",
            "type": "string"
          }
        },
        "type": "object"
      },
      "ConceptEdit": {
        "description": "One change to a concept chart. The app sends these as the user draws; each is checked\nagainst the file, and a batch that fails changes nothing.",
        "oneOf": [
          {
            "description": "Adds a block. Its id is `concept:<n>` and not yet used ([`next_id`]).",
            "properties": {
              "block": {
                "$ref": "#/$defs/PlannedBlock"
              },
              "op": {
                "const": "add",
                "type": "string"
              }
            },
            "required": [
              "op",
              "block"
            ],
            "type": "object"
          },
          {
            "description": "Changes a block; fields left out stay as they are. An empty owner, description or\ndetail removes it.",
            "properties": {
              "code": {
                "default": null,
                "description": "The block of the code it stands for (`proc:WEATHER`, `var:PATCHES:SOIL`), as Link\nto the code finds it; empty unlinks it. No code changes.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "conventions": {
                "default": null,
                "description": "For a process: the conventions it follows ([`Convention`]), all of them.",
                "items": {
                  "$ref": "#/$defs/Convention"
                },
                "type": [
                  "array",
                  "null"
                ]
              },
              "description": {
                "default": null,
                "type": [
                  "string",
                  "null"
                ]
              },
              "detail": {
                "default": null,
                "description": "For an agent type: the name of one of them (`fisher`), which Build code uses for\nthe breed's singular.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "id": {
                "type": "string"
              },
              "kind": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/ConceptKind"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "name": {
                "default": null,
                "type": [
                  "string",
                  "null"
                ]
              },
              "op": {
                "const": "change",
                "type": "string"
              },
              "owner": {
                "default": null,
                "type": [
                  "string",
                  "null"
                ]
              },
              "slider": {
                "default": null,
                "description": "For a state or an agent type: whether its starting value (or count) is a slider.",
                "type": [
                  "boolean",
                  "null"
                ]
              },
              "style": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/NoteStyle"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null,
                "description": "For a note: its whole style ([`NoteStyle`]: boxed or plain text, size, font, bold,\nitalic, underline, color, alignment, vertical, width), replacing the one it had;\n`{}` draws it as a note with no style set."
              }
            },
            "required": [
              "op",
              "id"
            ],
            "type": "object"
          },
          {
            "description": "Removes blocks, with their edges and saved places.",
            "properties": {
              "ids": {
                "items": {
                  "type": "string"
                },
                "type": "array"
              },
              "op": {
                "const": "remove",
                "type": "string"
              }
            },
            "required": [
              "op",
              "ids"
            ],
            "type": "object"
          },
          {
            "description": "Sets the blocks of the code a concept block stands for when it stands for several (steps\nmerged into one concept), in order; empty leaves it standing for its `code` alone.",
            "properties": {
              "id": {
                "type": "string"
              },
              "op": {
                "const": "parts",
                "type": "string"
              },
              "parts": {
                "items": {
                  "type": "string"
                },
                "type": "array"
              }
            },
            "required": [
              "op",
              "id",
              "parts"
            ],
            "type": "object"
          },
          {
            "description": "Joins two blocks. Without a kind, the kinds of the blocks pick it ([`edge_kind`]).\nFrom or to an agent type, it makes the agent type the other block's owner instead.\nTwo blocks have at most one edge from the first to the second; a new one replaces it.\nAn outcome's `label` is the answer it stands for; left out, it is \"outcome <n>\".",
            "properties": {
              "from": {
                "type": "string"
              },
              "kind": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/EdgeKind"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "label": {
                "default": null,
                "type": [
                  "string",
                  "null"
                ]
              },
              "op": {
                "const": "connect",
                "type": "string"
              },
              "sign": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/Sign"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "to": {
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "to"
            ],
            "type": "object"
          },
          {
            "description": "Changes an edge's kind or sign; `clearSign: true` removes the sign. For an influence,\n`slider` says whether its rate (or a decision's threshold) is a slider, and\n`clearSlider: true` leaves that to the chart's default ([`ChartSettings::rate_sliders`]).\nFor an outcome, `label` renames the answer it stands for.",
            "properties": {
              "clearSign": {
                "default": false,
                "type": "boolean"
              },
              "clearSlider": {
                "default": false,
                "type": "boolean"
              },
              "from": {
                "type": "string"
              },
              "kind": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/EdgeKind"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "label": {
                "default": null,
                "type": [
                  "string",
                  "null"
                ]
              },
              "op": {
                "const": "changeEdge",
                "type": "string"
              },
              "sign": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/Sign"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "slider": {
                "default": null,
                "type": [
                  "boolean",
                  "null"
                ]
              },
              "to": {
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "to"
            ],
            "type": "object"
          },
          {
            "description": "Removes the edge from one block to another.",
            "properties": {
              "from": {
                "type": "string"
              },
              "op": {
                "const": "disconnect",
                "type": "string"
              },
              "to": {
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "to"
            ],
            "type": "object"
          },
          {
            "description": "Joins the edge from one block to another at the sides given: `fromSide` of the block it\nleaves, `toSide` of the block it comes into. A side left out is left to the layout.",
            "properties": {
              "from": {
                "type": "string"
              },
              "fromSide": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/Side"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "op": {
                "const": "attach",
                "type": "string"
              },
              "to": {
                "type": "string"
              },
              "toSide": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/Side"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              }
            },
            "required": [
              "op",
              "from",
              "to"
            ],
            "type": "object"
          },
          {
            "description": "Gives a decision an outcome (an answer of a choice with more than two, such as\n\"expand\") that leads to `to`, replacing an edge from the decision to `to`. A decision\nanswered yes or no until now gets outcomes \"yes\" and \"no\" in their place.",
            "properties": {
              "from": {
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "op": {
                "const": "addOutcome",
                "type": "string"
              },
              "to": {
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "to",
              "label"
            ],
            "type": "object"
          },
          {
            "description": "Renames a decision's outcome.",
            "properties": {
              "from": {
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "newLabel": {
                "type": "string"
              },
              "op": {
                "const": "relabelOutcome",
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "label",
              "newLabel"
            ],
            "type": "object"
          },
          {
            "description": "Removes a decision's outcome, with its edge.",
            "properties": {
              "from": {
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "op": {
                "const": "removeOutcome",
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "label"
            ],
            "type": "object"
          },
          {
            "description": "Sets the chart's settings.",
            "properties": {
              "op": {
                "const": "chart",
                "type": "string"
              },
              "settings": {
                "$ref": "#/$defs/ChartSettings"
              }
            },
            "required": [
              "op",
              "settings"
            ],
            "type": "object"
          },
          {
            "description": "Places every block other than notes again ([`layout`]).",
            "properties": {
              "op": {
                "const": "layout",
                "type": "string"
              }
            },
            "required": [
              "op"
            ],
            "type": "object"
          }
        ]
      },
      "ConceptKind": {
        "description": "The meaning of a concept block, which picks its shape and color.",
        "enum": [
          "natural",
          "social",
          "state",
          "decision",
          "agent",
          "note"
        ],
        "type": "string"
      },
      "Convention": {
        "description": "A modeling convention the chart says a block follows. Build code adds no\nconvention on its own; it writes the code for the ones the chart states.",
        "oneOf": [
          {
            "const": "random",
            "description": "A process that varies at random (\"Weather: calm and stormy years\"): a state it changes\ntakes a random value in its range each time step, or changes by a random amount\ninstead of a fixed rate.",
            "type": "string"
          }
        ]
      },
      "Direction": {
        "description": "Which way the sequence of a time step runs.",
        "oneOf": [
          {
            "const": "down",
            "description": "Top to bottom; a decision's branches side by side.",
            "type": "string"
          },
          {
            "const": "right",
            "description": "Left to right; a decision's branches one above the other.",
            "type": "string"
          }
        ]
      },
      "EdgeKind": {
        "oneOf": [
          {
            "const": "calls",
            "description": "A procedure, metric or button runs a procedure.",
            "type": "string"
          },
          {
            "const": "reads",
            "description": "Uses a variable's or parameter's value, or reads a data file.",
            "type": "string"
          },
          {
            "const": "writes",
            "description": "Sets a variable, or writes a data file.",
            "type": "string"
          },
          {
            "const": "runsAfter",
            "description": "The next step of an entry procedure's schedule.",
            "type": "string"
          },
          {
            "const": "creates",
            "description": "Creates agents of a type (`create-<breeds>`, `hatch`, `sprout`).",
            "type": "string"
          },
          {
            "const": "removes",
            "description": "Removes agents of a type (`die`).",
            "type": "string"
          },
          {
            "const": "leadsTo",
            "description": "In a concept chart: the next process or decision within one time step.",
            "type": "string"
          },
          {
            "const": "yes",
            "description": "In a concept chart: what follows when a decision's answer is yes.",
            "type": "string"
          },
          {
            "const": "no",
            "description": "In a concept chart: what follows when a decision's answer is no.",
            "type": "string"
          },
          {
            "const": "outcome",
            "description": "In a concept chart: what follows when a decision with more than two answers picks the\none the edge's label names (\"expand\"); a decision's answers are either yes and no or\nsuch outcomes.",
            "type": "string"
          },
          {
            "const": "influences",
            "description": "In a concept chart: a state acts on a process, a decision or another state, or a\nprocess changes a state.",
            "type": "string"
          }
        ]
      },
      "NoteFont": {
        "description": "A note's font. Each is a font the app bundles or a family every system has, since the app\nloads no fonts from the web.",
        "oneOf": [
          {
            "const": "sans",
            "description": "The app's own sans serif (IBM Plex Sans).",
            "type": "string"
          },
          {
            "const": "system",
            "description": "The system's interface font.",
            "type": "string"
          },
          {
            "const": "serif",
            "description": "The system's serif.",
            "type": "string"
          },
          {
            "const": "mono",
            "description": "The app's monospace (IBM Plex Mono).",
            "type": "string"
          },
          {
            "const": "hand",
            "description": "The system's handwriting font.",
            "type": "string"
          }
        ]
      },
      "NoteStyle": {
        "additionalProperties": false,
        "description": "The style of a concept chart's note. Every field is optional; one left out has its\ndefault, so `{}` is a note with the default look.",
        "properties": {
          "align": {
            "anyOf": [
              {
                "$ref": "#/$defs/TextAlign"
              },
              {
                "type": "null"
              }
            ],
            "description": "Centered when left out."
          },
          "bold": {
            "type": "boolean"
          },
          "color": {
            "description": "The text's color as `#rrggbb`; the theme's text color when left out.",
            "type": [
              "string",
              "null"
            ]
          },
          "font": {
            "anyOf": [
              {
                "$ref": "#/$defs/NoteFont"
              },
              {
                "type": "null"
              }
            ]
          },
          "italic": {
            "description": "Left out, a boxed note is italic and plain text isn't.",
            "type": [
              "boolean",
              "null"
            ]
          },
          "plain": {
            "description": "Plain text, with no box around it.",
            "type": "boolean"
          },
          "runs": {
            "description": "The note's text in pieces, each with its own style, when some of its words differ from\nthe rest; joined, their texts are the note's text exactly. Left out, the whole note has\nthe style above.",
            "items": {
              "$ref": "#/$defs/TextRun"
            },
            "type": "array"
          },
          "size": {
            "description": "The size of the text in pixels at 100% zoom, from 4 to 400; 12 when left out.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "underline": {
            "type": "boolean"
          },
          "vertical": {
            "anyOf": [
              {
                "$ref": "#/$defs/Vertical"
              },
              {
                "type": "null"
              }
            ],
            "description": "Turned a quarter turn; left out, it reads across."
          },
          "width": {
            "description": "The width its lines wrap at, in pixels along the text (before it is turned). Left out,\na boxed note is as wide as other blocks and plain text is as wide as its longest line.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "PlannedBlock": {
        "description": "A block the user drew that has no code yet.",
        "properties": {
          "code": {
            "description": "For a block in a concept chart: the id of the block of the code that Build code made\nfrom it (`proc:FISH`, `var:OBSERVER:FISH-STOCK`). While that block is in the code, the\nconcept block is bound to it and isn't built again.",
            "type": [
              "string",
              "null"
            ]
          },
          "conventions": {
            "description": "For a process in a concept chart: the modeling conventions the chart says it\nfollows, which Build code writes the code for.",
            "items": {
              "$ref": "#/$defs/Convention"
            },
            "type": "array"
          },
          "description": {
            "description": "For a block in a concept chart: what it stands for, in the user's words (written as a\ncomment in the code).",
            "type": [
              "string",
              "null"
            ]
          },
          "detail": {
            "description": "For an agent type, its singular name; for a parameter, its widget (`slider`, ...).",
            "type": [
              "string",
              "null"
            ]
          },
          "id": {
            "type": "string"
          },
          "kind": {
            "$ref": "#/$defs/BlockKind"
          },
          "name": {
            "type": "string"
          },
          "note": {
            "type": [
              "string",
              "null"
            ]
          },
          "owner": {
            "type": [
              "string",
              "null"
            ]
          },
          "role": {
            "anyOf": [
              {
                "$ref": "#/$defs/Role"
              },
              {
                "type": "null"
              }
            ],
            "description": "For a process in a concept chart: natural or social."
          },
          "slider": {
            "description": "For a state or an agent type in a concept chart: its starting value, or how\nmany there are at the start, is a slider rather than a value set in `setup`.",
            "type": "boolean"
          },
          "style": {
            "anyOf": [
              {
                "$ref": "#/$defs/NoteStyle"
              },
              {
                "type": "null"
              }
            ],
            "description": "For a note in a concept chart: how its text looks, boxed or plain; left out, the note\nis drawn in the default style."
          },
          "x": {
            "format": "double",
            "type": "number"
          },
          "y": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "id",
          "kind",
          "name",
          "x",
          "y"
        ],
        "type": "object"
      },
      "Role": {
        "description": "What a process in a concept chart stands for.",
        "oneOf": [
          {
            "const": "natural",
            "description": "Weather, growth, erosion: what happens without anyone deciding it.",
            "type": "string"
          },
          {
            "const": "social",
            "description": "Planting, trading, policy: what people or institutions do.",
            "type": "string"
          }
        ]
      },
      "Shape": {
        "description": "The outline of a concept block.",
        "oneOf": [
          {
            "enum": [
              "rectangle",
              "ellipse",
              "diamond",
              "hexagon",
              "parallelogram"
            ],
            "type": "string"
          },
          {
            "const": "rounded",
            "description": "A rectangle with rounded corners.",
            "type": "string"
          },
          {
            "const": "titled",
            "description": "A box with a title bar, as agent types are drawn in a diagram read from code.",
            "type": "string"
          },
          {
            "const": "note",
            "description": "A sheet with a folded corner.",
            "type": "string"
          }
        ]
      },
      "Side": {
        "description": "A side of a block, where a line of the concept chart joins it.",
        "enum": [
          "top",
          "right",
          "bottom",
          "left"
        ],
        "type": "string"
      },
      "Sign": {
        "description": "The direction of an influence: more of the source means more (`+`) or less (`-`) of the\ntarget.",
        "enum": [
          "+",
          "-"
        ],
        "type": "string"
      },
      "TextAlign": {
        "description": "How the lines of a note line up.",
        "enum": [
          "left",
          "center",
          "right"
        ],
        "type": "string"
      },
      "TextRun": {
        "additionalProperties": false,
        "description": "A piece of a note's text with a style of its own; a field left out is the note's.",
        "properties": {
          "bold": {
            "type": [
              "boolean",
              "null"
            ]
          },
          "color": {
            "description": "`#rrggbb`.",
            "type": [
              "string",
              "null"
            ]
          },
          "italic": {
            "type": [
              "boolean",
              "null"
            ]
          },
          "size": {
            "description": "From 4 to 400 pixels.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "text": {
            "type": "string"
          },
          "underline": {
            "type": [
              "boolean",
              "null"
            ]
          }
        },
        "required": [
          "text"
        ],
        "type": "object"
      },
      "Vertical": {
        "description": "A note turned a quarter turn, to label a column or a section.",
        "oneOf": [
          {
            "const": "up",
            "description": "Turned to the left: it reads from bottom to top.",
            "type": "string"
          },
          {
            "const": "down",
            "description": "Turned to the right: it reads from top to bottom.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "chart": {
        "default": null,
        "description": "Which of the model's charts to change, by name (`flow.read` lists them); the main\nchart if left out.",
        "type": [
          "string",
          "null"
        ]
      },
      "copyOf": {
        "default": null,
        "description": "With `create`: the chart to copy, by name.",
        "type": [
          "string",
          "null"
        ]
      },
      "create": {
        "default": false,
        "description": "Make the chart named `chart` first when the model doesn't have it: blank, or a copy of\nthe chart `copyOf` (its blocks, links, notes, settings and layout). `edits` can then be\nempty. The chart's file is `<model>.<chart>.flow.json`.",
        "type": "boolean"
      },
      "edits": {
        "description": "The edits, made in order, all or none, as the Flowchart's canvas sends them: `{\"op\":\n\"add\", \"block\": {\"id\": \"concept:<n>\", \"kind\": \"state\", \"name\": \"Fish price\", \"owner\":\n\"agent:OBSERVER\", \"x\": 0, \"y\": 0, \"description\": \"...\"}}` (a new id, `concept:` and a\nnumber no block uses; a process is `\"kind\": \"process\"` with `\"role\": \"natural\"` or\n`\"social\"`; the kinds are `process`, `state`, `decision`, `agent` and `note`), `{\"op\":\n\"change\", \"id\", \"name\", \"kind\", \"owner\", \"description\", \"detail\", \"slider\",\n\"conventions\", \"style\"}` (only the fields that change; a note's `style` is the whole of\nhow its text looks, replacing the one it had, and an added note can have one too:\n`{\"plain\": true, \"size\": 28, \"font\": \"serif\", \"bold\": true, \"italic\": false,\n\"underline\": true, \"color\": \"#1565c0\", \"align\": \"left\", \"vertical\": \"up\", \"width\":\n240}`, each optional: `plain` is text with no box, `size` 4 to 400 pixels, `font` one of\n`sans`, `system`, `serif`, `mono`, `hand`, `align` `left`, `center` or `right`,\n`vertical` `up` (reads bottom to top) or `down`, `width` where its lines wrap, and `runs`\nto style some words: the note's text in pieces, `[{\"text\": \"Plow \"}, {\"text\": \"more\",\n\"bold\": true, \"color\": \"#c62828\"}]`, joined exactly its text, each with the `bold`,\n`italic`, `underline`, `color` and `size` that differ; flow.read gives a note's style),\n`{\"op\": \"remove\", \"ids\"}`, `{\"op\":\n\"connect\", \"from\", \"to\", \"kind\", \"sign\", \"label\"}` (`leadsTo`, `yes`, `no`, `outcome` or\n`influences`; left out, the blocks' kinds pick it; joining an agent type, of the chart or\n`agent:<NAME>`, makes it the other block's owner),\n`{\"op\": \"changeEdge\", \"from\", \"to\", \"kind\", \"sign\", \"clearSign\", \"slider\",\n\"clearSlider\", \"label\"}`, `{\"op\": \"disconnect\", \"from\", \"to\"}`, `{\"op\": \"attach\",\n\"from\", \"to\", \"fromSide\", \"toSide\"}` (the side, `top`, `right`, `bottom` or `left`, of\neach block the line joins; one left out goes back to the layout's), `{\"op\": \"addOutcome\",\n\"from\", \"to\", \"label\"}` (a decision with more than two answers, such as a homestead's\nchoice to expand, hold, retire or conserve, has an outcome for each, labeled with the\nanswer and leading to its own step; the first outcome turns the decision's yes and no\ninto outcomes \"yes\" and \"no\"; a label is unique to its decision and has no quotes),\n`{\"op\": \"relabelOutcome\", \"from\", \"label\", \"newLabel\"}`, `{\"op\": \"removeOutcome\",\n\"from\", \"label\"}`, `{\"op\": \"chart\", \"settings\"}` or `{\"op\": \"layout\"}`. Later edits may\nuse the blocks earlier ones add.",
        "items": {
          "$ref": "#/$defs/ConceptEdit"
        },
        "type": "array"
      },
      "keepPlaces": {
        "default": false,
        "description": "Keep the `x` and `y` given for added blocks. Otherwise Logos places each added block\nnext to a block it is joined to in the same edits.",
        "type": "boolean"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "edits"
    ],
    "title": "FlowConceptParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "BlockKind": {
        "oneOf": [
          {
            "const": "agent",
            "description": "An agent type: a breed, turtles, patches, links, or the observer (which owns globals).",
            "type": "string"
          },
          {
            "const": "variable",
            "description": "A state variable: a global or an agent variable.",
            "type": "string"
          },
          {
            "const": "parameter",
            "description": "A global an interface widget defines (slider, switch, chooser, input box).",
            "type": "string"
          },
          {
            "const": "process",
            "description": "A command procedure (`to`).",
            "type": "string"
          },
          {
            "const": "reporter",
            "description": "A reporter procedure (`to-report`).",
            "type": "string"
          },
          {
            "const": "decision",
            "description": "A behavior-library decision rule.",
            "type": "string"
          },
          {
            "const": "metric",
            "description": "What the model reports: a monitor, a plot, or a BehaviorSpace metric.",
            "type": "string"
          },
          {
            "const": "data",
            "description": "A file the code reads or writes.",
            "type": "string"
          },
          {
            "const": "analysis",
            "description": "An analysis.",
            "type": "string"
          },
          {
            "const": "note",
            "description": "Text the user added.",
            "type": "string"
          },
          {
            "const": "state",
            "description": "A quantity in a concept chart (a fish stock, a price), owned by an agent type, the\npatches or the world; it has no code yet.",
            "type": "string"
          }
        ]
      },
      "ChangeKind": {
        "description": "The kinds of change the approval setting chooses Manual or Auto for. The first four are\nchart edits; Build code and Fill in change the model's code.",
        "oneOf": [
          {
            "const": "add",
            "description": "Adding blocks and edges.",
            "type": "string"
          },
          {
            "const": "change",
            "description": "Changing names, kinds, owners, descriptions, signs, kinds of edge and marks.",
            "type": "string"
          },
          {
            "const": "remove",
            "description": "Removing blocks and edges.",
            "type": "string"
          },
          {
            "const": "chart",
            "description": "The chart's settings and Lay out again.",
            "type": "string"
          },
          {
            "const": "build",
            "description": "Build code.",
            "type": "string"
          },
          {
            "const": "fill",
            "description": "Filling in the lines Build code marked.",
            "type": "string"
          }
        ]
      },
      "Chart": {
        "description": "One chart of a model.",
        "properties": {
          "file": {
            "description": "The chart's file, beside the model, whether or not it exists yet.",
            "type": "string"
          },
          "first": {
            "description": "The first chart, `<model>.flow.json`.",
            "type": "boolean"
          },
          "main": {
            "description": "The model's main chart, which Build code and Fill in build from.",
            "type": "boolean"
          },
          "name": {
            "description": "What the chart is called; flowchart capabilities and commands take it as `chart`.",
            "type": "string"
          }
        },
        "required": [
          "name",
          "file",
          "first",
          "main"
        ],
        "type": "object"
      },
      "ChartSettings": {
        "description": "The settings of one concept chart, kept in its diagram file.",
        "properties": {
          "colors": {
            "additionalProperties": false,
            "description": "A CSS color for each kind (`#2e7d32`); a kind left out has the theme's color.",
            "properties": {
              "agent": {
                "type": "string"
              },
              "decision": {
                "type": "string"
              },
              "natural": {
                "type": "string"
              },
              "note": {
                "type": "string"
              },
              "social": {
                "type": "string"
              },
              "state": {
                "type": "string"
              }
            },
            "type": "object"
          },
          "direction": {
            "$ref": "#/$defs/Direction",
            "default": "down"
          },
          "rateSliders": {
            "description": "Whether an influence's rate and a decision's threshold are sliders when their edge\ndoesn't say; otherwise they are values set in `setup`.",
            "type": "boolean"
          },
          "shapes": {
            "additionalProperties": false,
            "default": {},
            "description": "A shape for each kind; a kind left out has its default.",
            "properties": {
              "agent": {
                "$ref": "#/$defs/Shape"
              },
              "decision": {
                "$ref": "#/$defs/Shape"
              },
              "natural": {
                "$ref": "#/$defs/Shape"
              },
              "note": {
                "$ref": "#/$defs/Shape"
              },
              "social": {
                "$ref": "#/$defs/Shape"
              },
              "state": {
                "$ref": "#/$defs/Shape"
              }
            },
            "type": "object"
          },
          "timeUnit": {
            "default": "year",
            "description": "What one step of the sequence stands for: \"year\", \"day\", \"season\".",
            "type": "string"
          }
        },
        "type": "object"
      },
      "ConceptEdit": {
        "description": "One change to a concept chart. The app sends these as the user draws; each is checked\nagainst the file, and a batch that fails changes nothing.",
        "oneOf": [
          {
            "description": "Adds a block. Its id is `concept:<n>` and not yet used ([`next_id`]).",
            "properties": {
              "block": {
                "$ref": "#/$defs/PlannedBlock"
              },
              "op": {
                "const": "add",
                "type": "string"
              }
            },
            "required": [
              "op",
              "block"
            ],
            "type": "object"
          },
          {
            "description": "Changes a block; fields left out stay as they are. An empty owner, description or\ndetail removes it.",
            "properties": {
              "code": {
                "default": null,
                "description": "The block of the code it stands for (`proc:WEATHER`, `var:PATCHES:SOIL`), as Link\nto the code finds it; empty unlinks it. No code changes.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "conventions": {
                "default": null,
                "description": "For a process: the conventions it follows ([`Convention`]), all of them.",
                "items": {
                  "$ref": "#/$defs/Convention"
                },
                "type": [
                  "array",
                  "null"
                ]
              },
              "description": {
                "default": null,
                "type": [
                  "string",
                  "null"
                ]
              },
              "detail": {
                "default": null,
                "description": "For an agent type: the name of one of them (`fisher`), which Build code uses for\nthe breed's singular.",
                "type": [
                  "string",
                  "null"
                ]
              },
              "id": {
                "type": "string"
              },
              "kind": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/ConceptKind"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "name": {
                "default": null,
                "type": [
                  "string",
                  "null"
                ]
              },
              "op": {
                "const": "change",
                "type": "string"
              },
              "owner": {
                "default": null,
                "type": [
                  "string",
                  "null"
                ]
              },
              "slider": {
                "default": null,
                "description": "For a state or an agent type: whether its starting value (or count) is a slider.",
                "type": [
                  "boolean",
                  "null"
                ]
              },
              "style": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/NoteStyle"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null,
                "description": "For a note: its whole style ([`NoteStyle`]: boxed or plain text, size, font, bold,\nitalic, underline, color, alignment, vertical, width), replacing the one it had;\n`{}` draws it as a note with no style set."
              }
            },
            "required": [
              "op",
              "id"
            ],
            "type": "object"
          },
          {
            "description": "Removes blocks, with their edges and saved places.",
            "properties": {
              "ids": {
                "items": {
                  "type": "string"
                },
                "type": "array"
              },
              "op": {
                "const": "remove",
                "type": "string"
              }
            },
            "required": [
              "op",
              "ids"
            ],
            "type": "object"
          },
          {
            "description": "Sets the blocks of the code a concept block stands for when it stands for several (steps\nmerged into one concept), in order; empty leaves it standing for its `code` alone.",
            "properties": {
              "id": {
                "type": "string"
              },
              "op": {
                "const": "parts",
                "type": "string"
              },
              "parts": {
                "items": {
                  "type": "string"
                },
                "type": "array"
              }
            },
            "required": [
              "op",
              "id",
              "parts"
            ],
            "type": "object"
          },
          {
            "description": "Joins two blocks. Without a kind, the kinds of the blocks pick it ([`edge_kind`]).\nFrom or to an agent type, it makes the agent type the other block's owner instead.\nTwo blocks have at most one edge from the first to the second; a new one replaces it.\nAn outcome's `label` is the answer it stands for; left out, it is \"outcome <n>\".",
            "properties": {
              "from": {
                "type": "string"
              },
              "kind": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/EdgeKind"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "label": {
                "default": null,
                "type": [
                  "string",
                  "null"
                ]
              },
              "op": {
                "const": "connect",
                "type": "string"
              },
              "sign": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/Sign"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "to": {
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "to"
            ],
            "type": "object"
          },
          {
            "description": "Changes an edge's kind or sign; `clearSign: true` removes the sign. For an influence,\n`slider` says whether its rate (or a decision's threshold) is a slider, and\n`clearSlider: true` leaves that to the chart's default ([`ChartSettings::rate_sliders`]).\nFor an outcome, `label` renames the answer it stands for.",
            "properties": {
              "clearSign": {
                "default": false,
                "type": "boolean"
              },
              "clearSlider": {
                "default": false,
                "type": "boolean"
              },
              "from": {
                "type": "string"
              },
              "kind": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/EdgeKind"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "label": {
                "default": null,
                "type": [
                  "string",
                  "null"
                ]
              },
              "op": {
                "const": "changeEdge",
                "type": "string"
              },
              "sign": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/Sign"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "slider": {
                "default": null,
                "type": [
                  "boolean",
                  "null"
                ]
              },
              "to": {
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "to"
            ],
            "type": "object"
          },
          {
            "description": "Removes the edge from one block to another.",
            "properties": {
              "from": {
                "type": "string"
              },
              "op": {
                "const": "disconnect",
                "type": "string"
              },
              "to": {
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "to"
            ],
            "type": "object"
          },
          {
            "description": "Joins the edge from one block to another at the sides given: `fromSide` of the block it\nleaves, `toSide` of the block it comes into. A side left out is left to the layout.",
            "properties": {
              "from": {
                "type": "string"
              },
              "fromSide": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/Side"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              },
              "op": {
                "const": "attach",
                "type": "string"
              },
              "to": {
                "type": "string"
              },
              "toSide": {
                "anyOf": [
                  {
                    "$ref": "#/$defs/Side"
                  },
                  {
                    "type": "null"
                  }
                ],
                "default": null
              }
            },
            "required": [
              "op",
              "from",
              "to"
            ],
            "type": "object"
          },
          {
            "description": "Gives a decision an outcome (an answer of a choice with more than two, such as\n\"expand\") that leads to `to`, replacing an edge from the decision to `to`. A decision\nanswered yes or no until now gets outcomes \"yes\" and \"no\" in their place.",
            "properties": {
              "from": {
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "op": {
                "const": "addOutcome",
                "type": "string"
              },
              "to": {
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "to",
              "label"
            ],
            "type": "object"
          },
          {
            "description": "Renames a decision's outcome.",
            "properties": {
              "from": {
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "newLabel": {
                "type": "string"
              },
              "op": {
                "const": "relabelOutcome",
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "label",
              "newLabel"
            ],
            "type": "object"
          },
          {
            "description": "Removes a decision's outcome, with its edge.",
            "properties": {
              "from": {
                "type": "string"
              },
              "label": {
                "type": "string"
              },
              "op": {
                "const": "removeOutcome",
                "type": "string"
              }
            },
            "required": [
              "op",
              "from",
              "label"
            ],
            "type": "object"
          },
          {
            "description": "Sets the chart's settings.",
            "properties": {
              "op": {
                "const": "chart",
                "type": "string"
              },
              "settings": {
                "$ref": "#/$defs/ChartSettings"
              }
            },
            "required": [
              "op",
              "settings"
            ],
            "type": "object"
          },
          {
            "description": "Places every block other than notes again ([`layout`]).",
            "properties": {
              "op": {
                "const": "layout",
                "type": "string"
              }
            },
            "required": [
              "op"
            ],
            "type": "object"
          }
        ]
      },
      "ConceptKind": {
        "description": "The meaning of a concept block, which picks its shape and color.",
        "enum": [
          "natural",
          "social",
          "state",
          "decision",
          "agent",
          "note"
        ],
        "type": "string"
      },
      "Convention": {
        "description": "A modeling convention the chart says a block follows. Build code adds no\nconvention on its own; it writes the code for the ones the chart states.",
        "oneOf": [
          {
            "const": "random",
            "description": "A process that varies at random (\"Weather: calm and stormy years\"): a state it changes\ntakes a random value in its range each time step, or changes by a random amount\ninstead of a fixed rate.",
            "type": "string"
          }
        ]
      },
      "Decided": {
        "description": "A proposal the user decided on, reported to the one who proposed it.",
        "properties": {
          "id": {
            "format": "uint64",
            "minimum": 0,
            "type": "integer"
          },
          "outcome": {
            "$ref": "#/$defs/ProposalOutcome"
          },
          "summary": {
            "type": "string"
          }
        },
        "required": [
          "id",
          "summary",
          "outcome"
        ],
        "type": "object"
      },
      "Direction": {
        "description": "Which way the sequence of a time step runs.",
        "oneOf": [
          {
            "const": "down",
            "description": "Top to bottom; a decision's branches side by side.",
            "type": "string"
          },
          {
            "const": "right",
            "description": "Left to right; a decision's branches one above the other.",
            "type": "string"
          }
        ]
      },
      "EdgeKind": {
        "oneOf": [
          {
            "const": "calls",
            "description": "A procedure, metric or button runs a procedure.",
            "type": "string"
          },
          {
            "const": "reads",
            "description": "Uses a variable's or parameter's value, or reads a data file.",
            "type": "string"
          },
          {
            "const": "writes",
            "description": "Sets a variable, or writes a data file.",
            "type": "string"
          },
          {
            "const": "runsAfter",
            "description": "The next step of an entry procedure's schedule.",
            "type": "string"
          },
          {
            "const": "creates",
            "description": "Creates agents of a type (`create-<breeds>`, `hatch`, `sprout`).",
            "type": "string"
          },
          {
            "const": "removes",
            "description": "Removes agents of a type (`die`).",
            "type": "string"
          },
          {
            "const": "leadsTo",
            "description": "In a concept chart: the next process or decision within one time step.",
            "type": "string"
          },
          {
            "const": "yes",
            "description": "In a concept chart: what follows when a decision's answer is yes.",
            "type": "string"
          },
          {
            "const": "no",
            "description": "In a concept chart: what follows when a decision's answer is no.",
            "type": "string"
          },
          {
            "const": "outcome",
            "description": "In a concept chart: what follows when a decision with more than two answers picks the\none the edge's label names (\"expand\"); a decision's answers are either yes and no or\nsuch outcomes.",
            "type": "string"
          },
          {
            "const": "influences",
            "description": "In a concept chart: a state acts on a process, a decision or another state, or a\nprocess changes a state.",
            "type": "string"
          }
        ]
      },
      "NoteFont": {
        "description": "A note's font. Each is a font the app bundles or a family every system has, since the app\nloads no fonts from the web.",
        "oneOf": [
          {
            "const": "sans",
            "description": "The app's own sans serif (IBM Plex Sans).",
            "type": "string"
          },
          {
            "const": "system",
            "description": "The system's interface font.",
            "type": "string"
          },
          {
            "const": "serif",
            "description": "The system's serif.",
            "type": "string"
          },
          {
            "const": "mono",
            "description": "The app's monospace (IBM Plex Mono).",
            "type": "string"
          },
          {
            "const": "hand",
            "description": "The system's handwriting font.",
            "type": "string"
          }
        ]
      },
      "NoteStyle": {
        "additionalProperties": false,
        "description": "The style of a concept chart's note. Every field is optional; one left out has its\ndefault, so `{}` is a note with the default look.",
        "properties": {
          "align": {
            "anyOf": [
              {
                "$ref": "#/$defs/TextAlign"
              },
              {
                "type": "null"
              }
            ],
            "description": "Centered when left out."
          },
          "bold": {
            "type": "boolean"
          },
          "color": {
            "description": "The text's color as `#rrggbb`; the theme's text color when left out.",
            "type": [
              "string",
              "null"
            ]
          },
          "font": {
            "anyOf": [
              {
                "$ref": "#/$defs/NoteFont"
              },
              {
                "type": "null"
              }
            ]
          },
          "italic": {
            "description": "Left out, a boxed note is italic and plain text isn't.",
            "type": [
              "boolean",
              "null"
            ]
          },
          "plain": {
            "description": "Plain text, with no box around it.",
            "type": "boolean"
          },
          "runs": {
            "description": "The note's text in pieces, each with its own style, when some of its words differ from\nthe rest; joined, their texts are the note's text exactly. Left out, the whole note has\nthe style above.",
            "items": {
              "$ref": "#/$defs/TextRun"
            },
            "type": "array"
          },
          "size": {
            "description": "The size of the text in pixels at 100% zoom, from 4 to 400; 12 when left out.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "underline": {
            "type": "boolean"
          },
          "vertical": {
            "anyOf": [
              {
                "$ref": "#/$defs/Vertical"
              },
              {
                "type": "null"
              }
            ],
            "description": "Turned a quarter turn; left out, it reads across."
          },
          "width": {
            "description": "The width its lines wrap at, in pixels along the text (before it is turned). Left out,\na boxed note is as wide as other blocks and plain text is as wide as its longest line.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "PlannedBlock": {
        "description": "A block the user drew that has no code yet.",
        "properties": {
          "code": {
            "description": "For a block in a concept chart: the id of the block of the code that Build code made\nfrom it (`proc:FISH`, `var:OBSERVER:FISH-STOCK`). While that block is in the code, the\nconcept block is bound to it and isn't built again.",
            "type": [
              "string",
              "null"
            ]
          },
          "conventions": {
            "description": "For a process in a concept chart: the modeling conventions the chart says it\nfollows, which Build code writes the code for.",
            "items": {
              "$ref": "#/$defs/Convention"
            },
            "type": "array"
          },
          "description": {
            "description": "For a block in a concept chart: what it stands for, in the user's words (written as a\ncomment in the code).",
            "type": [
              "string",
              "null"
            ]
          },
          "detail": {
            "description": "For an agent type, its singular name; for a parameter, its widget (`slider`, ...).",
            "type": [
              "string",
              "null"
            ]
          },
          "id": {
            "type": "string"
          },
          "kind": {
            "$ref": "#/$defs/BlockKind"
          },
          "name": {
            "type": "string"
          },
          "note": {
            "type": [
              "string",
              "null"
            ]
          },
          "owner": {
            "type": [
              "string",
              "null"
            ]
          },
          "role": {
            "anyOf": [
              {
                "$ref": "#/$defs/Role"
              },
              {
                "type": "null"
              }
            ],
            "description": "For a process in a concept chart: natural or social."
          },
          "slider": {
            "description": "For a state or an agent type in a concept chart: its starting value, or how\nmany there are at the start, is a slider rather than a value set in `setup`.",
            "type": "boolean"
          },
          "style": {
            "anyOf": [
              {
                "$ref": "#/$defs/NoteStyle"
              },
              {
                "type": "null"
              }
            ],
            "description": "For a note in a concept chart: how its text looks, boxed or plain; left out, the note\nis drawn in the default style."
          },
          "x": {
            "format": "double",
            "type": "number"
          },
          "y": {
            "format": "double",
            "type": "number"
          }
        },
        "required": [
          "id",
          "kind",
          "name",
          "x",
          "y"
        ],
        "type": "object"
      },
      "Proposal": {
        "description": "A chart edit waiting for the user.",
        "properties": {
          "blocks": {
            "description": "The blocks it adds, changes or removes.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "edges": {
            "description": "The edges it adds, changes or removes, as `[from, to]`.",
            "items": {
              "items": {
                "type": "string"
              },
              "maxItems": 2,
              "minItems": 2,
              "type": "array"
            },
            "type": "array"
          },
          "edit": {
            "$ref": "#/$defs/ConceptEdit"
          },
          "id": {
            "description": "Unique while the app runs.",
            "format": "uint64",
            "minimum": 0,
            "type": "integer"
          },
          "kind": {
            "$ref": "#/$defs/ChangeKind"
          },
          "needs": {
            "description": "Earlier proposals it needs: the ones that add the blocks and edges it uses.",
            "items": {
              "format": "uint64",
              "minimum": 0,
              "type": "integer"
            },
            "type": "array"
          },
          "summary": {
            "description": "What it does, in a few words.",
            "type": "string"
          }
        },
        "required": [
          "id",
          "edit",
          "kind",
          "summary",
          "blocks",
          "edges",
          "needs"
        ],
        "type": "object"
      },
      "ProposalOutcome": {
        "description": "What became of a proposal.",
        "oneOf": [
          {
            "enum": [
              "approved",
              "dismissed"
            ],
            "type": "string"
          },
          {
            "const": "noLongerApplies",
            "description": "The user's own edits to the chart made it impossible.",
            "type": "string"
          }
        ]
      },
      "Role": {
        "description": "What a process in a concept chart stands for.",
        "oneOf": [
          {
            "const": "natural",
            "description": "Weather, growth, erosion: what happens without anyone deciding it.",
            "type": "string"
          },
          {
            "const": "social",
            "description": "Planting, trading, policy: what people or institutions do.",
            "type": "string"
          }
        ]
      },
      "Shape": {
        "description": "The outline of a concept block.",
        "oneOf": [
          {
            "enum": [
              "rectangle",
              "ellipse",
              "diamond",
              "hexagon",
              "parallelogram"
            ],
            "type": "string"
          },
          {
            "const": "rounded",
            "description": "A rectangle with rounded corners.",
            "type": "string"
          },
          {
            "const": "titled",
            "description": "A box with a title bar, as agent types are drawn in a diagram read from code.",
            "type": "string"
          },
          {
            "const": "note",
            "description": "A sheet with a folded corner.",
            "type": "string"
          }
        ]
      },
      "Side": {
        "description": "A side of a block, where a line of the concept chart joins it.",
        "enum": [
          "top",
          "right",
          "bottom",
          "left"
        ],
        "type": "string"
      },
      "Sign": {
        "description": "The direction of an influence: more of the source means more (`+`) or less (`-`) of the\ntarget.",
        "enum": [
          "+",
          "-"
        ],
        "type": "string"
      },
      "TextAlign": {
        "description": "How the lines of a note line up.",
        "enum": [
          "left",
          "center",
          "right"
        ],
        "type": "string"
      },
      "TextRun": {
        "additionalProperties": false,
        "description": "A piece of a note's text with a style of its own; a field left out is the note's.",
        "properties": {
          "bold": {
            "type": [
              "boolean",
              "null"
            ]
          },
          "color": {
            "description": "`#rrggbb`.",
            "type": [
              "string",
              "null"
            ]
          },
          "italic": {
            "type": [
              "boolean",
              "null"
            ]
          },
          "size": {
            "description": "From 4 to 400 pixels.",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "text": {
            "type": "string"
          },
          "underline": {
            "type": [
              "boolean",
              "null"
            ]
          }
        },
        "required": [
          "text"
        ],
        "type": "object"
      },
      "Vertical": {
        "description": "A note turned a quarter turn, to label a column or a section.",
        "oneOf": [
          {
            "const": "up",
            "description": "Turned to the left: it reads from bottom to top.",
            "type": "string"
          },
          {
            "const": "down",
            "description": "Turned to the right: it reads from top to bottom.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "applied": {
        "description": "The edits made at once, as one step the user can undo.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "chart": {
        "$ref": "#/$defs/Chart",
        "description": "The chart changed."
      },
      "decided": {
        "description": "What the user decided on this session's earlier proposals since the last call.",
        "items": {
          "$ref": "#/$defs/Decided"
        },
        "type": "array"
      },
      "summary": {
        "description": "What happened, in a few words.",
        "type": "string"
      },
      "waiting": {
        "description": "The edits waiting on the Flowchart for the user to approve or dismiss. The chart\ndoesn't have them until the user approves.",
        "items": {
          "$ref": "#/$defs/Proposal"
        },
        "type": "array"
      }
    },
    "required": [
      "summary",
      "applied",
      "waiting",
      "decided",
      "chart"
    ],
    "title": "FlowConceptOutput",
    "type": "object"
  }
}
```

</details>

### `flow.build`

Builds as much working code as the model's main concept chart determines (only the main chart builds; another chart, such as an annual summary beside a monthly chart, is refused), as the Flowchart's Build code does: breeds, variables, globals, procedures, decisions, setup and go, inserting lines only, as one model edit the user can undo. Concept blocks are bound to the code built from them; the sliders, monitors and plots it makes wait in the Interface's drawer; what the chart doesn't determine is marked "; TODO (fill in):" for flow.fill. Then check the change with model.diagnostics and try it with model.try_run before saying it works.

Categories: edit.

Parameters:

- `chart` (string, optional): The chart to build from, which must be the model's main chart; the main chart if left out.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.

Result: BuildView

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "chart": {
        "default": null,
        "description": "The chart to build from, which must be the model's main chart; the main chart if left\nout.",
        "type": [
          "string",
          "null"
        ]
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left\nout.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "FlowBuildParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "Change": {
        "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
        "properties": {
          "elements": {
            "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
            "items": {
              "$ref": "#/$defs/ElementChange"
            },
            "type": [
              "array",
              "null"
            ]
          },
          "inserted": {
            "type": "string"
          },
          "line": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "model": {
            "type": "string"
          },
          "offset": {
            "description": "Where the change starts in the file: byte offset, and line from 1.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "removed": {
            "description": "The text the change removed and inserted there, as written in the file.",
            "type": "string"
          },
          "summary": {
            "description": "What was done, in a few words.",
            "type": "string"
          },
          "unchanged": {
            "description": "Whether the file is the same as before.",
            "type": "boolean"
          }
        },
        "required": [
          "model",
          "summary",
          "unchanged",
          "offset",
          "line",
          "removed",
          "inserted"
        ],
        "type": "object"
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What Build code makes, or made.",
    "properties": {
      "change": {
        "$ref": "#/$defs/Change",
        "description": "The model change, by element, as the approval cards show it."
      },
      "summary": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "toPlace": {
        "description": "The sliders and switches to place from the Interface's drawer before NetLogo can\ncompile the model.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "todos": {
        "description": "How many lines marked \"TODO (fill in)\" the code has.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      }
    },
    "required": [
      "change",
      "summary",
      "todos",
      "toPlace"
    ],
    "title": "BuildView",
    "type": "object"
  }
}
```

</details>

### `analysis.catalog`

Lists the 16 discipline-categorized scientific notebook analysis templates and their slot schemas.

Categories: read.

Parameters:

- `discipline` (string, optional): Optional discipline substring filter.

Result: AnalysisCatalogOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "discipline": {
        "default": null,
        "description": "Optional discipline substring filter.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "title": "AnalysisCatalogParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "AnalysisSlotDescriptor": {
        "description": "Slot descriptor for a discipline-categorized analysis template.",
        "properties": {
          "defaultValue": {
            "type": [
              "string",
              "null"
            ]
          },
          "kind": {
            "type": "string"
          },
          "label": {
            "type": "string"
          },
          "name": {
            "type": "string"
          },
          "required": {
            "type": "boolean"
          }
        },
        "required": [
          "name",
          "label",
          "kind",
          "required"
        ],
        "type": "object"
      },
      "AnalysisTemplateDescriptor": {
        "description": "One of the 16 discipline-categorized notebook analysis templates.",
        "properties": {
          "acceptsMetricsList": {
            "type": "boolean"
          },
          "discipline": {
            "type": "string"
          },
          "kind": {
            "type": "string"
          },
          "purpose": {
            "type": "string"
          },
          "slots": {
            "items": {
              "$ref": "#/$defs/AnalysisSlotDescriptor"
            },
            "type": "array"
          },
          "title": {
            "type": "string"
          }
        },
        "required": [
          "discipline",
          "kind",
          "title",
          "purpose",
          "slots",
          "acceptsMetricsList"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "Catalog of discipline-categorized notebook analysis templates returned by `analysis.catalog`.",
    "properties": {
      "disciplines": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "templates": {
        "items": {
          "$ref": "#/$defs/AnalysisTemplateDescriptor"
        },
        "type": "array"
      }
    },
    "required": [
      "disciplines",
      "templates"
    ],
    "title": "AnalysisCatalogOutput",
    "type": "object"
  }
}
```

</details>

### `notebook.generate`

Generates runnable Python or R notebook cells for a list of discipline-categorized analysis items.

Categories: edit.

Parameters:

- `append` (boolean, optional): Whether to append to `notebook` if it already exists (`true` by default).
- `experiment` (string, optional): Experiment name for headers and ODD+D metadata.
- `items` (list of AnalysisItem, optional): Chosen discipline-categorized or standard analysis items to generate.
- `kernel` (string, optional): `"python"` (default) or `"r"`.
- `metrics` (list of string, optional): Optional default metrics list from the experiment.
- `notebook` (string, optional): Path to the `.ipynb` file to create or append to, relative to the project folder.
- `results_dir` (string, optional): Path to the experiment results folder, relative to the project folder.
- `source_format` (string, optional): `"parquet"` (default) or `"csv"`.
- `variables` (list of string, optional): Optional default swept variables list from the experiment.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "AnalysisItem": {
        "description": "An analysis item chosen for an experiment.",
        "properties": {
          "bindings": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Named slot bindings for discipline-specific templates.",
            "type": "object"
          },
          "discipline": {
            "description": "Scientific discipline category (e.g. `\"Physics & Stat Mech\"`, `\"Ecology & Dynamical Systems\"`).",
            "type": "string"
          },
          "kind": {
            "default": "",
            "description": "Template ID (`line_over_ticks`, `order_parameter_susceptibility`, `phase_portrait_2d`, etc.).",
            "type": "string"
          },
          "metric": {
            "description": "Primary metric reporter (a single-metric field kept for older files).",
            "type": "string"
          },
          "metrics": {
            "description": "Ordered list of metric reporters for multi-metric templates (e.g. `compartment_stack_rt`, `shannon_entropy_divergence`).",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "parameter": {
            "description": "Optional parameter name to group or plot against (kept for older files).",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "append": {
        "default": true,
        "description": "Whether to append to `notebook` if it already exists (`true` by default).",
        "type": "boolean"
      },
      "experiment": {
        "default": "experiment",
        "description": "Experiment name for headers and ODD+D metadata.",
        "type": "string"
      },
      "items": {
        "default": [],
        "description": "Chosen discipline-categorized or standard analysis items to generate.",
        "items": {
          "$ref": "#/$defs/AnalysisItem"
        },
        "type": "array"
      },
      "kernel": {
        "default": "python",
        "description": "`\"python\"` (default) or `\"r\"`.",
        "type": "string"
      },
      "metrics": {
        "default": [],
        "description": "Optional default metrics list from the experiment.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "notebook": {
        "default": "analysis.ipynb",
        "description": "Path to the `.ipynb` file to create or append to, relative to the project folder.",
        "type": "string"
      },
      "results_dir": {
        "default": "results",
        "description": "Path to the experiment results folder, relative to the project folder.",
        "type": "string"
      },
      "source_format": {
        "default": "parquet",
        "description": "`\"parquet\"` (default) or `\"csv\"`.",
        "type": "string"
      },
      "variables": {
        "default": [],
        "description": "Optional default swept variables list from the experiment.",
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "title": "NotebookGenerateParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `notebook.read`

Reads a Jupyter notebook (.ipynb) in the project: its kernel, cells and cell outputs.

Categories: read.

Parameters:

- `notebook` (string): Path to the `.ipynb` file, relative to the project folder.

Result: NotebookView

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "notebook": {
        "description": "Path to the `.ipynb` file, relative to the project folder.",
        "type": "string"
      }
    },
    "required": [
      "notebook"
    ],
    "title": "NotebookPathParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "AnalysisItem": {
        "description": "An analysis item chosen for an experiment.",
        "properties": {
          "bindings": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Named slot bindings for discipline-specific templates.",
            "type": "object"
          },
          "discipline": {
            "description": "Scientific discipline category (e.g. `\"Physics & Stat Mech\"`, `\"Ecology & Dynamical Systems\"`).",
            "type": "string"
          },
          "kind": {
            "default": "",
            "description": "Template ID (`line_over_ticks`, `order_parameter_susceptibility`, `phase_portrait_2d`, etc.).",
            "type": "string"
          },
          "metric": {
            "description": "Primary metric reporter (a single-metric field kept for older files).",
            "type": "string"
          },
          "metrics": {
            "description": "Ordered list of metric reporters for multi-metric templates (e.g. `compartment_stack_rt`, `shannon_entropy_divergence`).",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "parameter": {
            "description": "Optional parameter name to group or plot against (kept for older files).",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "CellOutput": {
        "description": "One output item of a code cell in a Jupyter `.ipynb` file.",
        "properties": {
          "ename": {
            "type": [
              "string",
              "null"
            ]
          },
          "evalue": {
            "type": [
              "string",
              "null"
            ]
          },
          "kind": {
            "description": "`stream`, `execute_result`, `display_data`, or `error`.",
            "type": "string"
          },
          "pngBase64": {
            "type": [
              "string",
              "null"
            ]
          },
          "text": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "kind"
        ],
        "type": "object"
      },
      "NotebookCell": {
        "description": "One cell of a notebook as Logos and capability clients see it.",
        "properties": {
          "analysis": {
            "anyOf": [
              {
                "$ref": "#/$defs/AnalysisItem"
              },
              {
                "type": "null"
              }
            ],
            "description": "The analysis a Logos-made cell draws (`metadata.logos.analysis`), so it can be changed\nand made again."
          },
          "cellType": {
            "description": "`code` or `markdown`.",
            "type": "string"
          },
          "data": {
            "description": "The results folder a Logos-made data cell reads (`metadata.logos.data`).",
            "type": [
              "string",
              "null"
            ]
          },
          "executionCount": {
            "format": "uint64",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "id": {
            "type": [
              "string",
              "null"
            ]
          },
          "index": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "odd": {
            "description": "The ODD element a cell of \"ODD from the model\" drafts (`metadata.logos.odd`).",
            "type": [
              "string",
              "null"
            ]
          },
          "outputs": {
            "default": [],
            "items": {
              "$ref": "#/$defs/CellOutput"
            },
            "type": "array"
          },
          "source": {
            "type": "string"
          }
        },
        "required": [
          "index",
          "cellType",
          "source"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "A parsed `.ipynb` document as returned by `notebook.read`.",
    "properties": {
      "cells": {
        "items": {
          "$ref": "#/$defs/NotebookCell"
        },
        "type": "array"
      },
      "kernel": {
        "description": "`python` or `r`.",
        "type": "string"
      },
      "path": {
        "type": "string"
      }
    },
    "required": [
      "path",
      "kernel",
      "cells"
    ],
    "title": "NotebookView",
    "type": "object"
  }
}
```

</details>

### `notebook.add_cell`

Adds a code or markdown cell to a notebook (.ipynb), creating the notebook if needed.

Categories: edit.

Parameters:

- `cell_type` (string, optional): `"code"` or `"markdown"` (default `"code"`).
- `index` (integer, optional): Optional 0-based index to insert before; appends at the end if omitted.
- `notebook` (string): Path to the `.ipynb` file, relative to the project folder.
- `source` (string): The cell's source lines.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "cell_type": {
        "default": "code",
        "description": "`\"code\"` or `\"markdown\"` (default `\"code\"`).",
        "type": "string"
      },
      "index": {
        "description": "Optional 0-based index to insert before; appends at the end if omitted.",
        "format": "uint",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      },
      "notebook": {
        "description": "Path to the `.ipynb` file, relative to the project folder.",
        "type": "string"
      },
      "source": {
        "description": "The cell's source lines.",
        "type": "string"
      }
    },
    "required": [
      "notebook",
      "source"
    ],
    "title": "AddCellParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `notebook.set_cell`

Replaces the source of one cell in a notebook (.ipynb).

Categories: edit.

Parameters:

- `index` (integer): 0-based cell index.
- `notebook` (string): Path to the `.ipynb` file, relative to the project folder.
- `source` (string): New source text for the cell.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "index": {
        "description": "0-based cell index.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "notebook": {
        "description": "Path to the `.ipynb` file, relative to the project folder.",
        "type": "string"
      },
      "source": {
        "description": "New source text for the cell.",
        "type": "string"
      }
    },
    "required": [
      "notebook",
      "index",
      "source"
    ],
    "title": "SetCellParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `notebook.move_cell`

Moves a cell to another position in a notebook (.ipynb).

Categories: edit.

Parameters:

- `index` (integer): The cell's 0-based index now.
- `notebook` (string): Path to the `.ipynb` file, relative to the project folder.
- `to` (integer): Target 0-based index for the cell.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "index": {
        "description": "The cell's 0-based index now.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "notebook": {
        "description": "Path to the `.ipynb` file, relative to the project folder.",
        "type": "string"
      },
      "to": {
        "description": "Target 0-based index for the cell.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      }
    },
    "required": [
      "notebook",
      "index",
      "to"
    ],
    "title": "MoveCellParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `notebook.delete_cell`

Deletes a cell from a notebook (.ipynb).

Categories: edit.

Parameters:

- `index` (integer): 0-based index of the cell to delete.
- `notebook` (string): Path to the `.ipynb` file, relative to the project folder.

Result: Change

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "index": {
        "description": "0-based index of the cell to delete.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "notebook": {
        "description": "Path to the `.ipynb` file, relative to the project folder.",
        "type": "string"
      }
    },
    "required": [
      "notebook",
      "index"
    ],
    "title": "DeleteCellParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Action": {
        "oneOf": [
          {
            "enum": [
              "added",
              "removed",
              "changed"
            ],
            "type": "string"
          },
          {
            "const": "moved",
            "description": "Only its position or size changed (widgets).",
            "type": "string"
          }
        ]
      },
      "DiffLine": {
        "description": "One line of a text diff, with its line numbers before and after (from 1, in the code or\nthe Info text).",
        "properties": {
          "kind": {
            "$ref": "#/$defs/LineKind"
          },
          "new": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "old": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "text": {
            "type": "string"
          }
        },
        "required": [
          "kind",
          "text"
        ],
        "type": "object"
      },
      "ElementChange": {
        "description": "One element that changed.",
        "properties": {
          "action": {
            "$ref": "#/$defs/Action"
          },
          "details": {
            "description": "For widgets, experiments and other elements: each setting that changed, as\n`setting: before → after`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "lines": {
            "description": "For code and Info: the changed lines with a little context.",
            "items": {
              "$ref": "#/$defs/DiffLine"
            },
            "type": "array"
          },
          "name": {
            "description": "The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,\n`experiment N3-limit1`, `turtle shape house`.",
            "type": "string"
          },
          "part": {
            "$ref": "#/$defs/ElementPart"
          }
        },
        "required": [
          "part",
          "name",
          "action",
          "details",
          "lines"
        ],
        "type": "object"
      },
      "ElementPart": {
        "oneOf": [
          {
            "enum": [
              "code",
              "info",
              "widget",
              "experiment"
            ],
            "type": "string"
          },
          {
            "const": "section",
            "description": "Another section of the file, such as turtle shapes or preview commands.",
            "type": "string"
          }
        ]
      },
      "LineKind": {
        "oneOf": [
          {
            "enum": [
              "same",
              "removed",
              "added"
            ],
            "type": "string"
          },
          {
            "const": "gap",
            "description": "Lines left out between two hunks.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What an edit changed in the model file: the smallest span that differs, and the `.nlogox`\nelements it changed when the file is a model.",
    "properties": {
      "elements": {
        "description": "For `.nlogox` files: the procedures, declarations, widgets, experiments or sections\nthat changed.",
        "items": {
          "$ref": "#/$defs/ElementChange"
        },
        "type": [
          "array",
          "null"
        ]
      },
      "inserted": {
        "type": "string"
      },
      "line": {
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "model": {
        "type": "string"
      },
      "offset": {
        "description": "Where the change starts in the file: byte offset, and line from 1.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "removed": {
        "description": "The text the change removed and inserted there, as written in the file.",
        "type": "string"
      },
      "summary": {
        "description": "What was done, in a few words.",
        "type": "string"
      },
      "unchanged": {
        "description": "Whether the file is the same as before.",
        "type": "boolean"
      }
    },
    "required": [
      "model",
      "summary",
      "unchanged",
      "offset",
      "line",
      "removed",
      "inserted"
    ],
    "title": "Change",
    "type": "object"
  }
}
```

</details>

### `notebook.run_cell`

Runs one cell or all code cells of a notebook (.ipynb) on its kernel, saves the outputs in the notebook, and returns them.

Categories: run.

Parameters:

- `index` (integer, optional): 0-based index of the cell to run; runs all code cells in order if omitted.
- `notebook` (string): Path to the `.ipynb` file, relative to the project folder.

Result: RunCellResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "index": {
        "description": "0-based index of the cell to run; runs all code cells in order if omitted.",
        "format": "uint",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      },
      "notebook": {
        "description": "Path to the `.ipynb` file, relative to the project folder.",
        "type": "string"
      }
    },
    "required": [
      "notebook"
    ],
    "title": "RunCellParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "AnalysisItem": {
        "description": "An analysis item chosen for an experiment.",
        "properties": {
          "bindings": {
            "additionalProperties": {
              "type": "string"
            },
            "description": "Named slot bindings for discipline-specific templates.",
            "type": "object"
          },
          "discipline": {
            "description": "Scientific discipline category (e.g. `\"Physics & Stat Mech\"`, `\"Ecology & Dynamical Systems\"`).",
            "type": "string"
          },
          "kind": {
            "default": "",
            "description": "Template ID (`line_over_ticks`, `order_parameter_susceptibility`, `phase_portrait_2d`, etc.).",
            "type": "string"
          },
          "metric": {
            "description": "Primary metric reporter (a single-metric field kept for older files).",
            "type": "string"
          },
          "metrics": {
            "description": "Ordered list of metric reporters for multi-metric templates (e.g. `compartment_stack_rt`, `shannon_entropy_divergence`).",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "parameter": {
            "description": "Optional parameter name to group or plot against (kept for older files).",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "type": "object"
      },
      "CellOutput": {
        "description": "One output item of a code cell in a Jupyter `.ipynb` file.",
        "properties": {
          "ename": {
            "type": [
              "string",
              "null"
            ]
          },
          "evalue": {
            "type": [
              "string",
              "null"
            ]
          },
          "kind": {
            "description": "`stream`, `execute_result`, `display_data`, or `error`.",
            "type": "string"
          },
          "pngBase64": {
            "type": [
              "string",
              "null"
            ]
          },
          "text": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "kind"
        ],
        "type": "object"
      },
      "NotebookCell": {
        "description": "One cell of a notebook as Logos and capability clients see it.",
        "properties": {
          "analysis": {
            "anyOf": [
              {
                "$ref": "#/$defs/AnalysisItem"
              },
              {
                "type": "null"
              }
            ],
            "description": "The analysis a Logos-made cell draws (`metadata.logos.analysis`), so it can be changed\nand made again."
          },
          "cellType": {
            "description": "`code` or `markdown`.",
            "type": "string"
          },
          "data": {
            "description": "The results folder a Logos-made data cell reads (`metadata.logos.data`).",
            "type": [
              "string",
              "null"
            ]
          },
          "executionCount": {
            "format": "uint64",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "id": {
            "type": [
              "string",
              "null"
            ]
          },
          "index": {
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "odd": {
            "description": "The ODD element a cell of \"ODD from the model\" drafts (`metadata.logos.odd`).",
            "type": [
              "string",
              "null"
            ]
          },
          "outputs": {
            "default": [],
            "items": {
              "$ref": "#/$defs/CellOutput"
            },
            "type": "array"
          },
          "source": {
            "type": "string"
          }
        },
        "required": [
          "index",
          "cellType",
          "source"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "cells": {
        "items": {
          "$ref": "#/$defs/NotebookCell"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "summary",
      "cells"
    ],
    "title": "RunCellResult",
    "type": "object"
  }
}
```

</details>

### `notebook.restart`

Restarts a notebook's kernel, clearing its in-memory state.

Categories: run.

Parameters:

- `notebook` (string): Path to the `.ipynb` file, relative to the project folder.

Result: RestartResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "notebook": {
        "description": "Path to the `.ipynb` file, relative to the project folder.",
        "type": "string"
      }
    },
    "required": [
      "notebook"
    ],
    "title": "NotebookPathParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "summary"
    ],
    "title": "RestartResult",
    "type": "object"
  }
}
```

</details>

### `analysis.surrogate`

Fits a Gaussian-process surrogate of a metric's final values to an experiment's runs: length scales per parameter, replicate noise, leave-one-out R², and predictions with uncertainty at given parameter values.

Categories: read.

Parameters:

- `at` (list of list of number, optional): Parameter values to predict at, one list per point in the order of `parameters`.
- `folder` (string): The results folder, as `experiment.results` lists it.
- `kernel` (string, optional): `matern52` (the default) or `rbf`.
- `metric` (string): The metric to predict, one of the experiment's metrics.
- `model` (string, optional): A `.nlogox` path relative to the session's model folder; the session's model if left out.
- `parameters` (array, optional): The parameters to predict from; the experiment's variables that vary across the runs if left out.

Result: SurrogateOutput

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "at": {
        "default": [],
        "description": "Parameter values to predict at, one list per point in the order of `parameters`.",
        "items": {
          "items": {
            "format": "double",
            "type": "number"
          },
          "type": "array"
        },
        "type": "array"
      },
      "folder": {
        "description": "The results folder, as `experiment.results` lists it.",
        "type": "string"
      },
      "kernel": {
        "default": null,
        "description": "`matern52` (the default) or `rbf`.",
        "type": [
          "string",
          "null"
        ]
      },
      "metric": {
        "description": "The metric to predict, one of the experiment's metrics.",
        "type": "string"
      },
      "model": {
        "description": "A `.nlogox` path relative to the session's model folder; the session's model if left out.",
        "type": [
          "string",
          "null"
        ]
      },
      "parameters": {
        "default": null,
        "description": "The parameters to predict from; the experiment's variables that vary across the runs if\nleft out.",
        "items": {
          "type": "string"
        },
        "type": [
          "array",
          "null"
        ]
      }
    },
    "required": [
      "folder",
      "metric"
    ],
    "title": "SurrogateParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "metric": {
        "type": "string"
      },
      "parameters": {
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "predictions": {
        "items": true,
        "type": "array"
      },
      "summary": true
    },
    "required": [
      "metric",
      "parameters",
      "summary",
      "predictions"
    ],
    "title": "SurrogateOutput",
    "type": "object"
  }
}
```

</details>

### `data.list`

Lists the files in the data locations the user granted (logos.toml [data.access]), with size, kind, modified time and whether data.read can read each. Excluded files are not listed.

Categories: read.

Parameters:

- `max` (integer, optional): At most this many files; 500 when left out, never more than 2,000.

Result: DataListResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "How many files to list.",
    "properties": {
      "max": {
        "description": "At most this many files; 500 when left out, never more than 2,000.",
        "format": "uint",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      }
    },
    "title": "DataListParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ListEntry": {
        "description": "One file under the grants.",
        "properties": {
          "bytes": {
            "format": "uint64",
            "minimum": 0,
            "type": "integer"
          },
          "kind": {
            "description": "`text`, `pdf`, `table`, `spreadsheet`, `document`, `image` or `geo`; none for a kind\nLogos doesn't read.",
            "type": [
              "string",
              "null"
            ]
          },
          "modifiedMs": {
            "description": "Milliseconds since 1970-01-01 UTC.",
            "format": "uint64",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "path": {
            "description": "Relative to the project with `/`, or absolute.",
            "type": "string"
          },
          "readable": {
            "description": "Whether `data.read` can read it.",
            "type": "boolean"
          },
          "why": {
            "description": "Why it can't be read, when it can't.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "path",
          "bytes",
          "readable"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What `data.list` returns.",
    "properties": {
      "entries": {
        "items": {
          "$ref": "#/$defs/ListEntry"
        },
        "type": "array"
      },
      "grants": {
        "description": "The granted locations, as `logos.toml` gives them.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "more": {
        "description": "More files than were listed.",
        "type": "boolean"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "summary",
      "grants",
      "entries",
      "more"
    ],
    "title": "DataListResult",
    "type": "object"
  }
}
```

</details>

### `data.read`

Reads a file under the data locations the user granted: text and documents by offset and length, a PDF by pages, a spreadsheet by sheet and rows, a table as its schema, rows and row count, an image as an image, a geospatial file as a description. Each result says what it did not return. Paths outside the grants are refused.

Categories: read.

Parameters:

- `firstPage` (integer, optional): PDF: the first page, counted from 1.
- `firstRow` (integer, optional): Table or sheet: the first row, counted from 0 after the header.
- `lastPage` (integer, optional): PDF: the last page.
- `length` (integer, optional): Text and documents: bytes of text to return (at most 65,536).
- `offset` (integer, optional): Text and documents: the first byte of the text to return.
- `path` (string): Relative to the project folder, or absolute; it must be under a grant.
- `rows` (integer, optional): Table or sheet: how many rows (at most 200).
- `sheet` (string, optional): Spreadsheet: the sheet; all sheets when left out.

Result: DataReadResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "What to read. Fields that don't apply to the file's kind are ignored.",
    "properties": {
      "firstPage": {
        "description": "PDF: the first page, counted from 1.",
        "format": "uint32",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      },
      "firstRow": {
        "description": "Table or sheet: the first row, counted from 0 after the header.",
        "format": "uint",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      },
      "lastPage": {
        "description": "PDF: the last page.",
        "format": "uint32",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      },
      "length": {
        "description": "Text and documents: bytes of text to return (at most 65,536).",
        "format": "uint64",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      },
      "offset": {
        "description": "Text and documents: the first byte of the text to return.",
        "format": "uint64",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      },
      "path": {
        "description": "Relative to the project folder, or absolute; it must be under a grant.",
        "type": "string"
      },
      "rows": {
        "description": "Table or sheet: how many rows (at most 200).",
        "format": "uint",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      },
      "sheet": {
        "description": "Spreadsheet: the sheet; all sheets when left out.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "path"
    ],
    "title": "DataReadParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ImageResult": {
        "description": "An image `data.read` returns.",
        "properties": {
          "data": {
            "description": "Base64.",
            "type": "string"
          },
          "height": {
            "format": "uint32",
            "minimum": 0,
            "type": "integer"
          },
          "mimeType": {
            "description": "`image/png`, `image/jpeg`, `image/gif` or `image/webp`.",
            "type": "string"
          },
          "width": {
            "format": "uint32",
            "minimum": 0,
            "type": "integer"
          }
        },
        "required": [
          "mimeType",
          "data",
          "width",
          "height"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "bytes": {
        "description": "The file's size.",
        "format": "uint64",
        "minimum": 0,
        "type": "integer"
      },
      "detail": {
        "type": "string"
      },
      "dictionary": {
        "description": "The file's data dictionary, when `logos.toml` names one.",
        "type": [
          "string",
          "null"
        ]
      },
      "image": {
        "anyOf": [
          {
            "$ref": "#/$defs/ImageResult"
          },
          {
            "type": "null"
          }
        ],
        "description": "For an image."
      },
      "kind": {
        "description": "`text`, `pdf`, `table`, `spreadsheet`, `document`, `image` or `geo`.",
        "type": "string"
      },
      "notes": {
        "description": "What was not returned (\"showing 50 of 120,000 rows\") and how the file was read.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "path": {
        "type": "string"
      },
      "summary": {
        "description": "What was read: the path and the range.",
        "type": "string"
      },
      "text": {
        "description": "The text: a document's text, a table's schema and rows, a PDF's pages, a dataset's\ndescription. Empty for an image.",
        "type": "string"
      }
    },
    "required": [
      "summary",
      "path",
      "kind",
      "detail",
      "bytes",
      "text",
      "notes"
    ],
    "title": "DataReadResult",
    "type": "object"
  }
}
```

</details>

### `data.describe`

Summarizes a table or spreadsheet under the granted data locations: each column's type, missing values, distinct values, and minimum, maximum, mean and standard deviation or most common values, from at most 100,000 rows.

Categories: read.

Parameters:

- `path` (string): A table or spreadsheet under a grant.
- `sheet` (string, optional): For a spreadsheet: the sheet; the first when left out.

Result: DataDescribeResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "path": {
        "description": "A table or spreadsheet under a grant.",
        "type": "string"
      },
      "sheet": {
        "description": "For a spreadsheet: the sheet; the first when left out.",
        "type": [
          "string",
          "null"
        ]
      }
    },
    "required": [
      "path"
    ],
    "title": "DataDescribeParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "ColumnSummary": {
        "description": "One column's summary.",
        "properties": {
          "distinct": {
            "description": "Distinct values among the rows read, counted up to 10,000.",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "label": {
            "description": "The variable label, where the file has one.",
            "type": [
              "string",
              "null"
            ]
          },
          "max": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "mean": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "min": {
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "missing": {
            "description": "Missing values among the rows read (empty, NA, NaN, null).",
            "format": "uint",
            "minimum": 0,
            "type": "integer"
          },
          "name": {
            "type": "string"
          },
          "sd": {
            "description": "Standard deviation (sample).",
            "format": "double",
            "type": [
              "number",
              "null"
            ]
          },
          "top": {
            "description": "For text columns: the most common values with their counts, at most five.",
            "items": {
              "maxItems": 2,
              "minItems": 2,
              "prefixItems": [
                {
                  "type": "string"
                },
                {
                  "format": "uint",
                  "minimum": 0,
                  "type": "integer"
                }
              ],
              "type": "array"
            },
            "type": "array"
          },
          "type": {
            "description": "`integer`, `number`, `boolean`, `text`, `date`, ... (declared by the file, or inferred).",
            "type": "string"
          }
        },
        "required": [
          "name",
          "type",
          "missing",
          "distinct",
          "top"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "A table's summary.",
    "properties": {
      "columns": {
        "items": {
          "$ref": "#/$defs/ColumnSummary"
        },
        "type": "array"
      },
      "format": {
        "type": "string"
      },
      "name": {
        "type": "string"
      },
      "notes": {
        "description": "What the summary did not cover (\"from the first 100,000 of 2,400,000 rows\").",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "rowsRead": {
        "description": "Rows the summary read.",
        "format": "uint",
        "minimum": 0,
        "type": "integer"
      },
      "summary": {
        "type": "string"
      },
      "totalRows": {
        "description": "Rows in the table, when known.",
        "format": "uint",
        "minimum": 0,
        "type": [
          "integer",
          "null"
        ]
      }
    },
    "required": [
      "summary",
      "name",
      "format",
      "rowsRead",
      "columns",
      "notes"
    ],
    "title": "DataDescribeResult",
    "type": "object"
  }
}
```

</details>

### `data.derived`

Lists the project's derived data recipes (logos.toml [[derived]]): each small file Logos makes from a source file, the recipe, whether the file is up to date with its recipe and source, and the citation its sidecar gives. Returns no data values.

Categories: read.

Parameters:

- none

Result: DataDerivedResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "title": "DataDerivedParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "DerivedEntry": {
        "description": "One recipe and its file.",
        "properties": {
          "citation": {
            "description": "The sidecar's citation: the source and that file's own source.",
            "type": [
              "string",
              "null"
            ]
          },
          "described": {
            "description": "The recipe in words.",
            "type": "string"
          },
          "made": {
            "description": "When the file was made (UTC), from the sidecar.",
            "type": [
              "string",
              "null"
            ]
          },
          "reason": {
            "description": "Why it is out of date, or what is wrong, in words.",
            "type": "string"
          },
          "recipe": {
            "$ref": "#/$defs/Recipe"
          },
          "rows": {
            "description": "Rows in the derived file, from the sidecar.",
            "format": "int64",
            "type": [
              "integer",
              "null"
            ]
          },
          "sidecar": {
            "description": "The sidecar: the derived file's data dictionary, with its provenance.",
            "type": "string"
          },
          "status": {
            "description": "`fresh`, `missing`, `unrecorded`, `recipe-changed`, `source-changed`, `output-changed`\nor `error`.",
            "type": "string"
          }
        },
        "required": [
          "recipe",
          "sidecar",
          "status",
          "reason",
          "described"
        ],
        "type": "object"
      },
      "Measure": {
        "additionalProperties": false,
        "description": "One column of the derived table.",
        "properties": {
          "min_count": {
            "description": "The value is left empty when the group has fewer recorded values than this.",
            "format": "uint32",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "name": {
            "description": "The column's name in the derived file.",
            "type": "string"
          },
          "of": {
            "description": "The source column.",
            "type": "string"
          },
          "stat": {
            "$ref": "#/$defs/Stat"
          }
        },
        "required": [
          "name",
          "of",
          "stat"
        ],
        "type": "object"
      },
      "Period": {
        "description": "What rows are grouped by in time.",
        "oneOf": [
          {
            "enum": [
              "year",
              "month"
            ],
            "type": "string"
          },
          {
            "const": "all",
            "description": "One group for the whole file (or one per combination of the `by` columns).",
            "type": "string"
          }
        ]
      },
      "Recipe": {
        "additionalProperties": false,
        "description": "One `[[derived]]` recipe.",
        "properties": {
          "by": {
            "description": "Columns rows are also grouped by.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "columns": {
            "description": "The derived columns, in order.",
            "items": {
              "$ref": "#/$defs/Measure"
            },
            "type": "array"
          },
          "date": {
            "description": "The column of dates, `YYYY-MM-DD`; needed for a period other than `all`.",
            "type": [
              "string",
              "null"
            ]
          },
          "description": {
            "description": "What the file is for, in a few words.",
            "type": [
              "string",
              "null"
            ]
          },
          "output": {
            "description": "The derived file, a `.csv` relative to the project folder.",
            "type": "string"
          },
          "period": {
            "$ref": "#/$defs/Period",
            "default": "all"
          },
          "source": {
            "description": "The file it is made from, relative to the project folder.",
            "type": "string"
          }
        },
        "required": [
          "output",
          "source",
          "columns"
        ],
        "type": "object"
      },
      "Stat": {
        "description": "What a derived column takes of the values recorded in a group.",
        "oneOf": [
          {
            "enum": [
              "sum",
              "mean",
              "min",
              "max",
              "count"
            ],
            "type": "string"
          },
          {
            "const": "total",
            "description": "The sum scaled to the whole period: sum times the days in the month or year, divided by\nthe values recorded. For daily data with missing days.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "recipes": {
        "items": {
          "$ref": "#/$defs/DerivedEntry"
        },
        "type": "array"
      }
    },
    "required": [
      "recipes"
    ],
    "title": "DataDerivedResult",
    "type": "object"
  }
}
```

</details>

### `data.derive`

Makes the project's derived data files that are out of date (or one, or all with force): each a small CSV computed in Rust from a source file by a recipe in logos.toml (group rows by month, year and columns; take sums, means, counts, minimums, maximums or period totals), with a sidecar citing the source and recording the recipe and the source's fingerprint. With a recipe, adds it to logos.toml first. For the assistant and every client, sources must be under the data grants. Returns columns and row counts, not values.

Categories: edit.

Parameters:

- `force` (boolean, optional): Make the file even when it is up to date.
- `output` (string, optional): Make only the recipe with this output; all recipes when left out.
- `recipe` (Recipe, optional): A recipe to add to logos.toml first (replacing the one with the same output). Its output is listed in [[files]] as an input, with the sidecar as its dictionary.

Result: DataDeriveResult

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "Measure": {
        "additionalProperties": false,
        "description": "One column of the derived table.",
        "properties": {
          "min_count": {
            "description": "The value is left empty when the group has fewer recorded values than this.",
            "format": "uint32",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "name": {
            "description": "The column's name in the derived file.",
            "type": "string"
          },
          "of": {
            "description": "The source column.",
            "type": "string"
          },
          "stat": {
            "$ref": "#/$defs/Stat"
          }
        },
        "required": [
          "name",
          "of",
          "stat"
        ],
        "type": "object"
      },
      "Period": {
        "description": "What rows are grouped by in time.",
        "oneOf": [
          {
            "enum": [
              "year",
              "month"
            ],
            "type": "string"
          },
          {
            "const": "all",
            "description": "One group for the whole file (or one per combination of the `by` columns).",
            "type": "string"
          }
        ]
      },
      "Recipe": {
        "additionalProperties": false,
        "description": "One `[[derived]]` recipe.",
        "properties": {
          "by": {
            "description": "Columns rows are also grouped by.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "columns": {
            "description": "The derived columns, in order.",
            "items": {
              "$ref": "#/$defs/Measure"
            },
            "type": "array"
          },
          "date": {
            "description": "The column of dates, `YYYY-MM-DD`; needed for a period other than `all`.",
            "type": [
              "string",
              "null"
            ]
          },
          "description": {
            "description": "What the file is for, in a few words.",
            "type": [
              "string",
              "null"
            ]
          },
          "output": {
            "description": "The derived file, a `.csv` relative to the project folder.",
            "type": "string"
          },
          "period": {
            "$ref": "#/$defs/Period",
            "default": "all"
          },
          "source": {
            "description": "The file it is made from, relative to the project folder.",
            "type": "string"
          }
        },
        "required": [
          "output",
          "source",
          "columns"
        ],
        "type": "object"
      },
      "Stat": {
        "description": "What a derived column takes of the values recorded in a group.",
        "oneOf": [
          {
            "enum": [
              "sum",
              "mean",
              "min",
              "max",
              "count"
            ],
            "type": "string"
          },
          {
            "const": "total",
            "description": "The sum scaled to the whole period: sum times the days in the month or year, divided by\nthe values recorded. For daily data with missing days.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "force": {
        "default": false,
        "description": "Make the file even when it is up to date.",
        "type": "boolean"
      },
      "output": {
        "description": "Make only the recipe with this output; all recipes when left out.",
        "type": [
          "string",
          "null"
        ]
      },
      "recipe": {
        "anyOf": [
          {
            "$ref": "#/$defs/Recipe"
          },
          {
            "type": "null"
          }
        ],
        "description": "A recipe to add to logos.toml first (replacing the one with the same output). Its\noutput is listed in [[files]] as an input, with the sidecar as its dictionary."
      }
    },
    "title": "DataDeriveParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "DeriveOutcome": {
        "description": "What happened to one recipe.",
        "properties": {
          "before": {
            "description": "The status before: `fresh`, `missing`, `unrecorded`, `recipe-changed`,\n`source-changed`, `output-changed` or `error`.",
            "type": "string"
          },
          "columns": {
            "description": "The derived file's columns, when it was made.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "error": {
            "type": [
              "string",
              "null"
            ]
          },
          "made": {
            "type": "boolean"
          },
          "notNumbers": {
            "description": "Source fields that weren't empty and weren't numbers, left out.",
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "output": {
            "type": "string"
          },
          "reason": {
            "description": "Why it was made again, or why it wasn't.",
            "type": "string"
          },
          "rows": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "skippedRows": {
            "description": "Source rows left out because their date didn't parse.",
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          },
          "source": {
            "type": "string"
          },
          "sourceRows": {
            "format": "uint",
            "minimum": 0,
            "type": [
              "integer",
              "null"
            ]
          }
        },
        "required": [
          "output",
          "source",
          "before",
          "reason",
          "made",
          "columns"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "outcomes": {
        "items": {
          "$ref": "#/$defs/DeriveOutcome"
        },
        "type": "array"
      },
      "summary": {
        "type": "string"
      }
    },
    "required": [
      "summary",
      "outcomes"
    ],
    "title": "DataDeriveResult",
    "type": "object"
  }
}
```

</details>

### `build.features`

Lists the optional features this build of Logos was compiled with.

Categories: read.

Parameters:

- none

Result: BuiltWith

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "No parameters.",
    "title": "NoParams",
    "type": "object"
  },
  "result": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "features": {
        "description": "The optional features compiled in, such as `llm-and-publishing`.",
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "required": [
      "features"
    ],
    "title": "BuiltWith",
    "type": "object"
  }
}
```

</details>

### `publish.describe`

The description of the model that a publishing package's metadata files (codemeta.json, CITATION.cff, .zenodo.json, the RO-Crate) are written from: [publication] and [[authors]] in logos.toml with the model's tool and extensions, and which fields are still missing.

Categories: read.

Parameters:

- none

Result: Described

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "description": "No parameters.",
    "title": "NoParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Author": {
        "properties": {
          "name": {
            "type": "string"
          },
          "orcid": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "name"
        ],
        "type": "object"
      },
      "Description": {
        "description": "Everything the metadata files say, from one place.",
        "properties": {
          "authors": {
            "items": {
              "$ref": "#/$defs/Author"
            },
            "type": "array"
          },
          "date": {
            "description": "The release date, `YYYY-MM-DD`.",
            "type": "string"
          },
          "derivedFrom": true,
          "description": {
            "type": [
              "string",
              "null"
            ]
          },
          "extensions": {
            "description": "The NetLogo extensions the model uses (`py`, `csv`), in its order.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "keywords": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "license": {
            "description": "The model's license (an SPDX id), as the user chose it.",
            "type": [
              "string",
              "null"
            ]
          },
          "model": {
            "description": "The model file's name in the project.",
            "type": "string"
          },
          "related": {
            "items": true,
            "type": "array"
          },
          "repository": {
            "type": [
              "string",
              "null"
            ]
          },
          "resultsLicense": {
            "description": "The results' and recorded replies' license; `None`: unlicensed.",
            "type": [
              "string",
              "null"
            ]
          },
          "title": {
            "type": "string"
          },
          "tool": {
            "type": "string"
          },
          "toolVersion": {
            "type": "string"
          },
          "version": {
            "type": "string"
          }
        },
        "required": [
          "title",
          "version",
          "date",
          "authors",
          "keywords",
          "related",
          "model",
          "tool",
          "toolVersion",
          "extensions"
        ],
        "type": "object"
      },
      "Missing": {
        "description": "What a package or a route still needs from the user, by field.",
        "properties": {
          "defaulted": {
            "description": "Fields a package can do without, with what was used instead.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "required": {
            "description": "Fields CoMSES and Zenodo require before publishing: `license`, `authors`,\n`description`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          }
        },
        "required": [
          "defaulted",
          "required"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "properties": {
      "description": {
        "$ref": "#/$defs/Description"
      },
      "missing": {
        "$ref": "#/$defs/Missing"
      }
    },
    "required": [
      "description",
      "missing"
    ],
    "title": "Described",
    "type": "object"
  }
}
```

</details>

### `publish.package`

Packages the model with its evidence for publishing: its files, inputs, ODD and Info tab, the chosen results with their recorded replies, an RO-Crate of the runs (Process Run Crate) and every file's SHA-256, with codemeta.json, CITATION.cff, .zenodo.json and LICENSE from one description; in CoMSES's layout, as an RO-Crate, or both. Uploads nothing unless the user confirms a push of the git repository to a new private GitHub repository with their own gh login; publishing is the user's own step.

Categories: edit, network.

Parameters:

- `confirmPush` (boolean, optional): The user's explicit yes to the push. Without it nothing leaves the machine and the call fails with what would be pushed.
- `experiments` (list of string, optional): Experiments whose newest results to include.
- `form` (Form, optional): `comses` (CoMSES's layout, form A, with a checklist for uploading it), `ro-crate` (form B) or `both`. The user chooses.
- `github` (string, optional): Also make a git repository in this folder holding the package in CoMSES's layout, committed and tagged for CoMSES's GitHub import. No remote is added; nothing is pushed.
- `out` (string, optional): Where the packages go; `publish` in the model's folder if left out.
- `push` (string, optional): With `github`: also create this PRIVATE repository on GitHub (`OWNER/NAME`) with the user's own `gh` login and push the branch and the tag to it. Needs `confirmPush`. Nothing is ever made public from here.
- `release` (boolean, optional): With `push`: also make a GitHub release of the tag with the package zip attached.
- `results` (list of string, optional): Results folders to include, relative to the model's folder.

Result: Packaged

<details><summary>JSON Schemas</summary>

```json
{
  "params": {
    "$defs": {
      "Form": {
        "description": "Which packages to write (the user picks A, B or both).",
        "oneOf": [
          {
            "const": "comses",
            "description": "A: CoMSES's layout.",
            "type": "string"
          },
          {
            "const": "ro-crate",
            "description": "B: an RO-Crate.",
            "type": "string"
          },
          {
            "const": "both",
            "description": "Both, as two packages.",
            "type": "string"
          }
        ]
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "additionalProperties": false,
    "properties": {
      "confirmPush": {
        "default": false,
        "description": "The user's explicit yes to the push. Without it nothing leaves the machine and the\ncall fails with what would be pushed.",
        "type": "boolean"
      },
      "experiments": {
        "default": [],
        "description": "Experiments whose newest results to include.",
        "items": {
          "type": "string"
        },
        "type": "array"
      },
      "form": {
        "$ref": "#/$defs/Form",
        "default": "comses",
        "description": "`comses` (CoMSES's layout, form A, with a checklist for uploading it), `ro-crate` (form\nB) or `both`. The user chooses."
      },
      "github": {
        "default": null,
        "description": "Also make a git repository in this folder holding the package in CoMSES's layout,\ncommitted and tagged for CoMSES's GitHub import. No remote is added; nothing is pushed.",
        "type": [
          "string",
          "null"
        ]
      },
      "out": {
        "default": null,
        "description": "Where the packages go; `publish` in the model's folder if left out.",
        "type": [
          "string",
          "null"
        ]
      },
      "push": {
        "default": null,
        "description": "With `github`: also create this PRIVATE repository on GitHub (`OWNER/NAME`) with the\nuser's own `gh` login and push the branch and the tag to it. Needs `confirmPush`.\nNothing is ever made public from here.",
        "type": [
          "string",
          "null"
        ]
      },
      "release": {
        "default": false,
        "description": "With `push`: also make a GitHub release of the tag with the package zip attached.",
        "type": "boolean"
      },
      "results": {
        "default": [],
        "description": "Results folders to include, relative to the model's folder.",
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "title": "PackageParams",
    "type": "object"
  },
  "result": {
    "$defs": {
      "Author": {
        "properties": {
          "name": {
            "type": "string"
          },
          "orcid": {
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "name"
        ],
        "type": "object"
      },
      "Description": {
        "description": "Everything the metadata files say, from one place.",
        "properties": {
          "authors": {
            "items": {
              "$ref": "#/$defs/Author"
            },
            "type": "array"
          },
          "date": {
            "description": "The release date, `YYYY-MM-DD`.",
            "type": "string"
          },
          "derivedFrom": true,
          "description": {
            "type": [
              "string",
              "null"
            ]
          },
          "extensions": {
            "description": "The NetLogo extensions the model uses (`py`, `csv`), in its order.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "keywords": {
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "license": {
            "description": "The model's license (an SPDX id), as the user chose it.",
            "type": [
              "string",
              "null"
            ]
          },
          "model": {
            "description": "The model file's name in the project.",
            "type": "string"
          },
          "related": {
            "items": true,
            "type": "array"
          },
          "repository": {
            "type": [
              "string",
              "null"
            ]
          },
          "resultsLicense": {
            "description": "The results' and recorded replies' license; `None`: unlicensed.",
            "type": [
              "string",
              "null"
            ]
          },
          "title": {
            "type": "string"
          },
          "tool": {
            "type": "string"
          },
          "toolVersion": {
            "type": "string"
          },
          "version": {
            "type": "string"
          }
        },
        "required": [
          "title",
          "version",
          "date",
          "authors",
          "keywords",
          "related",
          "model",
          "tool",
          "toolVersion",
          "extensions"
        ],
        "type": "object"
      },
      "Layout": {
        "description": "Which package: CoMSES's layout (A) or an RO-Crate (B).",
        "enum": [
          "comses",
          "ro-crate"
        ],
        "type": "string"
      },
      "Licenses": {
        "description": "The licenses a package carries, shown side by side: the model's and the results' are\nseparate choices, and neither is set from the other.",
        "properties": {
          "model": {
            "type": [
              "string",
              "null"
            ]
          },
          "results": {
            "type": [
              "string",
              "null"
            ]
          },
          "sentence": {
            "type": "string"
          },
          "source": {
            "description": "The license of the model this one is based on, which travels with its attribution.",
            "type": [
              "string",
              "null"
            ]
          }
        },
        "required": [
          "sentence"
        ],
        "type": "object"
      },
      "Missing": {
        "description": "What a package or a route still needs from the user, by field.",
        "properties": {
          "defaulted": {
            "description": "Fields a package can do without, with what was used instead.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "required": {
            "description": "Fields CoMSES and Zenodo require before publishing: `license`, `authors`,\n`description`.",
            "items": {
              "type": "string"
            },
            "type": "array"
          }
        },
        "required": [
          "defaulted",
          "required"
        ],
        "type": "object"
      },
      "Package": {
        "description": "A package as written.",
        "properties": {
          "bytes": {
            "format": "uint64",
            "minimum": 0,
            "type": "integer"
          },
          "dir": {
            "type": "string"
          },
          "files": {
            "items": {
              "$ref": "#/$defs/Written"
            },
            "type": "array"
          },
          "layout": {
            "$ref": "#/$defs/Layout"
          }
        },
        "required": [
          "layout",
          "dir",
          "files",
          "bytes"
        ],
        "type": "object"
      },
      "Pushed": {
        "description": "What was pushed.",
        "properties": {
          "private": {
            "type": "boolean"
          },
          "releaseUrl": {
            "description": "The release's page, when one was made.",
            "type": [
              "string",
              "null"
            ]
          },
          "url": {
            "type": "string"
          }
        },
        "required": [
          "url",
          "private"
        ],
        "type": "object"
      },
      "Repository": {
        "properties": {
          "commit": {
            "type": "string"
          },
          "dir": {
            "type": "string"
          },
          "next": {
            "description": "What the person does next, in order.",
            "items": {
              "type": "string"
            },
            "type": "array"
          },
          "tag": {
            "description": "The release's tag, `v` and the version.",
            "type": "string"
          }
        },
        "required": [
          "dir",
          "tag",
          "commit",
          "next"
        ],
        "type": "object"
      },
      "Written": {
        "description": "A file as written.",
        "properties": {
          "bytes": {
            "format": "uint64",
            "minimum": 0,
            "type": "integer"
          },
          "path": {
            "description": "Its path in the package, with `/`.",
            "type": "string"
          },
          "sha256": {
            "type": "string"
          }
        },
        "required": [
          "path",
          "sha256",
          "bytes"
        ],
        "type": "object"
      }
    },
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "description": "What [`build`] wrote.",
    "properties": {
      "checklist": {
        "description": "The guided upload's checklist, beside the package in CoMSES's layout.",
        "type": [
          "string",
          "null"
        ]
      },
      "description": {
        "$ref": "#/$defs/Description"
      },
      "licenses": {
        "$ref": "#/$defs/Licenses"
      },
      "missing": {
        "$ref": "#/$defs/Missing"
      },
      "packages": {
        "items": {
          "$ref": "#/$defs/Package"
        },
        "type": "array"
      },
      "pushed": {
        "anyOf": [
          {
            "$ref": "#/$defs/Pushed"
          },
          {
            "type": "null"
          }
        ],
        "description": "The GitHub repository, when it was pushed."
      },
      "repository": {
        "anyOf": [
          {
            "$ref": "#/$defs/Repository"
          },
          {
            "type": "null"
          }
        ],
        "description": "The git repository, when asked for."
      },
      "warnings": {
        "items": {
          "type": "string"
        },
        "type": "array"
      }
    },
    "required": [
      "description",
      "missing",
      "packages",
      "licenses",
      "warnings"
    ],
    "title": "Packaged",
    "type": "object"
  }
}
```

</details>

<!-- end of capabilities -->
