# Language models, publishing and ODD in the installer

The Windows installer's program is built with the `llm-and-publishing` feature on. This page says what that
adds, what it does with your data, and where it stops. A model that does not use these features
runs exactly as it does without them: the same seed gives the same numbers, pictures, and errors
(checked on the models library with the feature off and on).

## NetLogo's `llm:` extension

A model written with NetLogo's LLM extension (`extensions [ llm ]`) runs in Logos's own engine. NetLogo
7.0.4 doesn't ship the extension; Logos runs its 35 primitives and follows the extension's own
configuration files and request formats (the LLM extension note).

- **Nothing is sent until a model calls `llm:`.** Opening a model, or running one that doesn't
  call the extension, makes no network request.
- **A call goes to the address the model's configuration names**, or to the provider's own
  address when it names none. The provider receives the prompt, the conversation so far and
  your key.
- **Logos asks once for each server.** The first time a model sends text to a server (host and
  port) you haven't approved, the app names the server, says what goes (the prompt the model
  builds, the conversation so far, anything the model read from a file into them, and your key)
  and asks Yes or No. Yes is remembered in your Settings (AI features, "Language model servers
  you approved"), never in the model's folder; "Forget them all" asks again. No stops that call
  with an error, and the model asks again at its next call. The check runs at every send, so a
  model that changes its configuration while it runs is asked about the new server. Servers on
  this computer (such as a local Ollama) never ask; the known providers do, because the prompt
  leaves your computer. A replay sends nothing and asks nothing.
- **From the command line** there is no window to ask in: `logos run --allow-llm-host HOST[:PORT]`
  (repeat it, or set `LOGOS_LLM_ALLOW_HOSTS` to a comma separated list) names each server a model
  may send to; a call to any other fails and says which flag to use. A bare host means the web's
  own ports; another port is another server.
- **Keys.** Logos never writes a key into a model, a recording or a log, and `llm:config` shows
  a key only as its first and last four characters. A key you store in Logos goes only to its own
  provider's address, to this computer, or to an address you named yourself. A model's own
  configuration can't send it anywhere else.
- **Protected data stays here.** If a model's folder holds a dataset that is `unreviewed`,
  withdrawn, restricted, or community-controlled without recorded permission, its `llm:` calls
  are refused. For datasets with another protected class, a call whose text holds any raw value
  of a protected column is refused, and the message names the rule and the column, never the
  value. These are the same rules a package or a web page export follows
  (`docs/protected-data-spec.md`). A model run on NetLogo itself with the extension is refused
  when its folder holds protected data, because NetLogo sends the prompts where Logos can't read
  them first.
- **Limits you can set.** By default Logos does not cap the number of calls or tokens a run
  uses: a model that calls a language model every step makes that many calls. Settings (AI
  features) has "Most language model calls per run" and "Most language model tokens per run",
  blank by default. With a limit set, the call that would pass it is not sent, the run stops with
  an error naming the setting, and the Command Center shows a count (`llm: call 12 of 50, 8312
  tokens`). Counts are for the model's run since it was opened, and `clear-all` doesn't reset
  them. Providers report tokens, not money, so tokens are the limit (a call retried after a
  rate-limit counts once). On the command line: `logos run --max-llm-calls N --max-llm-tokens N`;
  `--budget-tokens N` is different: it is for a whole experiment and starts no further runs once
  N tokens are used, but doesn't stop a run in progress. A call times out after 30 seconds
  unless the configuration says otherwise, and a rate-limit or server error is tried again up
  to five times, never beyond two minutes in all.
- **Same seed, same numbers** holds for everything except what a language model answers. A
  model's answers are not repeatable; a recording (`logos run --record-llm`) keeps them, and a
  replay gives the recorded answers back with no network and no key. A recording replays on
  the build that made it.
- **What a model's answer can do.** Logos shows a reply to the model as text. It does not run
  it. A model that passes a reply to `run` or `runresult` runs whatever the reply says; write such
  a model with that in mind.

## Publishing a model

Publish makes a package of a model with its evidence (CoMSES's layout, an RO-Crate, or both), and
can prepare a git repository from it.

- **Packaging is local.** It writes into a folder you name. Nothing is uploaded.
- **Two uploads exist, and each is yours to start:** a private GitHub repository made with your
  own `gh` login (Logos never sees a token; it asks first and can't make the repository public),
  and a Zenodo draft made with a token you stored in Logos's credential store (it is a draft;
  you publish it on Zenodo yourself).
- **Protected data is checked before a package is written.** A dataset that is `unreviewed`,
  withdrawn, or restricted refuses the package, and every text file is scanned for the raw values
  of protected columns. A package that fails the scan is not written.

## ODD

The ODD (Overview, Design concepts, and Details) of a model is kept as data beside it, in
`<model>.odd.json`: each element's text, whether you have checked it, and what Logos drafted it
from. Drafting reads the model; it makes no network request. Logos marks a checked element when
the model it was drafted from changes. The file travels with the model's exports.

## What this is not

- It is not a guarantee about what a provider does with a prompt. Read the provider's terms
  before you send it anything you would not post.
- A provider's answer can be wrong, and can differ each time.
