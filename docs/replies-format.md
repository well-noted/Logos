# The format of exported replies

A file of replies holds an experiment's recorded language model calls and what a replay needs:
the model's and input files' SHA-256, the engine, each run's seed and measurements, and every
call (request, settings, reply, tokens, and reasoning status). It holds no keys: recordings never
store authentication headers or key query parameters, and secret values are replaced wherever
they appear. Export scrubs the calls again with the provider keys in its
environment and the project's secrets.

`logos replies export RESULTS` writes one; `logos replies import FILE [FOLDER] --replay`
checks it against a model and replays it with no keys, network, or compute. The capabilities are
`experiment.export_replies` and `experiment.import_replies` (`protocol/API.md`).

The file is Logos's own format (the manifest and the call files, which import reads) and an
RO-Crate 1.1 at the same time (`ro-crate-metadata.json`, which import ignores), so Zenodo,
journals and repositories get a standard description of it. The license and authors rules are below.

## License and authors

- **License:** none by default. Export suggests CC-BY-4.0 (`logos replies export` asks when run
  in a terminal; `--license CC-BY-4.0`, another SPDX id or a URL, or `--license none`). The
  license covers the replies and their description. The model's own license is the model's:
  with `--with-model` the model and its files travel with their license, and export says so
  (the NetLogo Models Library's models are CC BY-NC-SA).
- **Authors:** from `[[authors]]` in the project's `logos.toml`:

  ```toml
  [[authors]]
  name = "Ada Lovelace"
  orcid = "0000-0002-1825-0097"   # optional; the check digit is checked
  ```

  When the project names none, export asks for them in a terminal (`--author "NAME, ORCID"`
  otherwise) and can save the answer there (`--save-authors`). The `[[authors]]` tables are
  left out of `logos.toml`'s hash in the results' provenance (as is a `[publication]` table), so
  naming the authors after recording doesn't stop those results from being replayed or resumed.

## The file

A zip (deflate), named `NAME.replies.zip` by default. The same results export to the same
bytes: the files are in a fixed order with fixed times, and the manifest has no export time.

**The folder form.** The same files can be carried unzipped, as a folder (`--folder`; the
capability's `folder`), for a publishing package that puts them in its `results/` and
describes each file in its own RO-Crate. The folder form has no `ro-crate-metadata.json` of its
own (a nested one would describe the same files twice); everything else is the same, and
import and `show` read a folder as they read a zip. Files the manifest doesn't list, such as
the package's own, are ignored.

**Across tools.** The format names no tool's particulars: the manifest names the
tool, its version, the engine that ran, and its version; seeds are integers of any size; a
call record is the provider's request and response, whatever made the call. NetLogo is the
only tool today; Mesa and others write the same format when they come.

| Path | What it is |
|---|---|
| `manifest.json` | The format, the experiment, the engine, the file hashes, the runs, and the SHA-256 of every other file in the zip |
| `README.md` | What the file is and how to replay it, its license and authors, for a reader who doesn't know Logos |
| `ro-crate-metadata.json` | The RO-Crate 1.1 description (below); not read by import |
| `experiment.json` | The results folder's experiment description, as `logos run` wrote it (`RunMeta`) |
| `runs/NNNNNN.json` | Each finished run's record: settings, measurements, seed, engine and file hashes |
| `calls/run-NNNNNN.jsonl` | Each run's calls, one JSON object per line, in the order the run made them (a results folder keeps them in `llm/`) |
| `calls/outside-runs.jsonl` | Calls made outside any run (pre- and post-experiment commands), if any |
| `project/...` | With `--with-model`: the model and the files it depends on, at their paths in the project |

Import reads only the files the manifest lists, and refuses a zip whose files don't match the
manifest's SHA-256, a path that leaves the zip (`..`, absolute paths, drive letters), or a
newer format version. Files it doesn't know are ignored, the RO-Crate description among them,
so a later version can add files that this version's import passes over.

## `manifest.json`

```json
{
  "format": "logos-replies",
  "version": 1,
  "logosVersion": "0.1.0 (0123456789ab)",
  "experiment": "commons",
  "tool": "NetLogo",
  "toolVersion": "7.0.4",
  "engine": "native",
  "engineVersion": "native-0.0.0",
  "recorded": "2026-11-01T10:12:03.120-07:00",
  "runCount": 3,
  "model": "commons.nlogox",
  "files": [
    {"path": "commons.nlogox", "role": "model", "sha256": "..."},
    {"path": "logos.toml", "role": "project", "sha256": "..."},
    {"path": "logos-llm.toml", "role": "config", "sha256": "..."}
  ],
  "runs": [
    {"run": 1, "seed": -1934520337, "calls": 12, "inputTokens": 540, "outputTokens": 38,
     "models": ["anthropic/stand-in-sonnet", "ollama/stand-in-gemma", "openai/stand-in-vllm"]}
  ],
  "outsideRuns": 0,
  "withModel": false,
  "license": "CC-BY-4.0",
  "authors": [{"name": "Ada Lovelace", "orcid": "0000-0002-1825-0097"}],
  "contents": [
    {"path": "experiment.json", "sha256": "...", "bytes": 1520},
    {"path": "runs/000001.json", "sha256": "...", "bytes": 2210},
    {"path": "calls/run-000001.jsonl", "sha256": "...", "bytes": 31877}
  ]
}
```

- `logosVersion` is the build that exported the replies, as `logos --version` prints it: the
  version and 12 characters of the commit, with `-dirty` after it for a build with uncommitted
  changes, or `unknown` when the build could not tell (see `docs/installer.md`). Files written
  before December 2026 hold the bare version (`0.0.0`). It is a record only: opening and
  replaying never compare it with the running build, so a file from another build still opens.
- `tool` is the tool whose language the model is written in (`NetLogo`) and `toolVersion` the
  version its results are those of. `engine` is the engine that ran it (`netlogo`,
  `native`) and `engineVersion` its version as the results record it (NetLogo's `7.0.4`, or
  the native engine's `native-...`). A recording replays on the engine that made it: a
  replay compares the engine, as resuming does, and refuses another.
- `files` are the files the runs depended on, as the results folder recorded them (E3): the
  model, `logos.toml`, an experiments file, and the project's listed files except outputs.
  Paths are relative to the project folder with `/`, or absolute for a file outside it (such a
  file can't go in `project/`, and an import compares it at that path).
- `datasets` and `containsProtectedInputs` appear only when the project has data dictionaries
  (`datasets` lists the datasets they describe; `crates/logos-protected-data/src/lib.rs`).
- `license` is `null` when the replies are unlicensed; `authors` is empty when none were named.
- `runs` lists the finished runs with recorded calls. `seed` is the seed Logos gave the run, or `null` when the experiment sets its own seed. It is an integer of any size,
  since tools' seeds differ (NetLogo's are 32-bit, Python's arbitrary): a JSON number when it
  fits in a signed 64-bit integer, else a string of decimal digits. Python's own `random` is not
  seeded by Logos (each run record says so).

## `ro-crate-metadata.json`

An RO-Crate 1.1 metadata file (https://w3id.org/ro/crate/1.1), made from the manifest, so it too
is the same for the same results:

- the metadata descriptor, `conformsTo` RO-Crate 1.1, `about` the root;
- the root `Dataset`: `name` ("Recorded language model replies: EXPERIMENT"), `description`,
  `datePublished` (the day the experiment was recorded), `license` (the license's SPDX page,
  when there is one), `author` (each a `Person`, by ORCID iD when given), `isBasedOn` the model,
  and `hasPart` every file of the zip but the descriptor;
- one `File` per part with `name`, `encodingFormat`, `contentSize`, and `sha256` (the context
  adds the Workflow Run RO-Crate's `sha256` term);
- the model: with `--with-model` its file is also a `SoftwareSourceCode` in NetLogo; without,
  a `SoftwareSourceCode` entity `#model` named by `sha256:...`, published separately.

RO-Crate 1.1 asks the root to name a license. An unlicensed export leaves it out by design; a repository asks for one at deposit. The description was checked by Logos's own
tests (its structure, every part's hash); it has not been run through an RO-Crate validator,
which this computer doesn't have.

## A call (`calls/*.jsonl`)

Each line is a `CallRecord` (`crates/logos-llm/src/record.rs`), as the recording proxy stored
it:

| Field | What it is |
|---|---|
| `run`, `seq` | The run and the call's position in it, from 1 |
| `provider` | `anthropic`, `openai` (and compatible servers: vLLM, llama.cpp, Ollama's `/v1`), `google`, `ollama`, `typesafe`, `microsoft`, `perplexity` |
| `started`, `elapsedMs` | When the call was made, and how long it took |
| `method`, `path`, `upstream` | The request line as the provider got it (keys in the query removed), and where it went |
| `request` | The request body: JSON when it was JSON |
| `requestHeaders` | Headers that describe the call (`anthropic-version`, `user-agent`); never authentication |
| `status`, `contentType`, `response` | The response as received; for a stream, all its chunks joined |
| `stream` | For a streamed response, each chunk with its arrival time in milliseconds |
| `model`, `settings` | The model asked for, and the request's settings other than the prompt (temperature, token limits, thinking) |
| `text` | The reply's text, assembled from a stream |
| `tokens` | `input`, `output`, and `reasoning` as the provider counted them |
| `reasoning` | `status` (`returned`, `summarized-by-provider`, `redacted-or-encrypted`, `not-provided`) and the `text` when there is one |
| `agent`, `step` | From the `X-Logos-Tag` header: which agent asked, at which tick |
| `cached`, `replayed` | Answered from the experiment's cache, or from a recording |
| `error` | Why the provider couldn't be reached or the proxy refused the call |

A replay compares each request's method, path, and body with the recorded call at the same
position, and answers with the recorded status, content type and body (the stream chunk by
chunk). Headers aren't compared: they carry library versions and retry counts.

Calls a model makes together reach the proxy in any order. Examples are NetLogo's LLM extension's
`llm:chat-all` and `llm:chat-async`, and the Python bridge's threads. So a request that differs
from the call at its position takes the earliest recorded call of the run that hasn't answered
yet and is the same request. Its answer waits up to two seconds for the call recorded at its own
position to arrive too. Calls made together arrive within moments of each other.

If no call fills that position in time, the replay stops there, as for any other difference: a
request recorded nowhere in the run, or a recording that differs from what the model now asks,
stops the replay where it differs.

The same request recorded more than once with different answers:
- Asked in turn (one agent asking twice, or the native engine), it arrives in its recorded order
  and is answered by position.
- If those recorded calls were in flight at the same time (their `started` and `elapsed_ms`
  overlap), or one arrives out of order, the replay stops and names the calls. Which caller got
  which answer depended on timing, so it can't be known.

A run that leaves recorded calls unanswered is a mismatch.

Identical requests aren't always told apart. Take a batch of identical requests recorded with
different answers, from a provider that answered each one before the next was sent, so the
recorded calls didn't overlap. Every arrival in the replay then matches its own position, and the
answers go to the callers in arrival order, with no error, though that order may differ from the
recording's. Real providers take longer to answer than a batch takes to send, so their recorded
calls overlap and such a replay stops instead.

One case can't repeat, on NetLogo with its LLM extension: two `llm:chat-async` calls from the same
agent in flight at once. The second request carries the agent's history, and whether the first
exchange is in it yet depends on timing, so the request itself differs from run to run, in
recording too. Calls in flight from different agents replay exactly, and the native engine has
no such race.

## Calls nobody heard an answer to

A call whose client closed its connection before any of the answer reached it (a client's own
timeout, a crash) is not a call of the run: it is not in `calls/*.jsonl`, and the calls that
follow it are numbered as if it had not been made, so `seq` runs 1 to n in every run. A client
that timed out and asked again appears once, with the answer it received. The recording's
results folder lists the left-out requests in `abandoned-calls.jsonl` (run, arrival number,
start time, how long the client waited, the request); it is not part of an exported file and a
replay never reads it. Recordings made before this rule have no such file and replay as they
always did; the format version is unchanged.

## Versions

`version` is 1. A change that an older import could misread raises it; adding a field or a
file doesn't. An import refuses a version newer than its own and says to update Logos.
