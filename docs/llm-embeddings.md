# Embeddings in the LLM bridge

An **embedding** turns a text into a list of numbers so that texts with alike meaning get lists that
point the same way. A model can then ask "which of these is nearest to that?" without a chat reply.
Logos adds embeddings to both ways a model reaches a language model:

- the native engine's `llm:` extension, with five primitives;
- the Python LLM bridge (`logos-llm.nls` and `logos_llm.py`), which also runs in NetLogo 7.0.4.

The demo is the Embedding neighbors example.

## What NetLogo has, and what this is

NetLogo's LLM extension 1.1.0 has 35 primitives and none for embeddings.
The five below are **Logos's own additions** to the `llm:` namespace. A model that uses them runs on
the native engine and does not compile in NetLogo, even with the extension installed. The export
says so in its report. A model that has to open in NetLogo uses the bridge's `llm-embed`,
`llm-cosine`, and `llm-nearest`, which are Python and run the same there.

## The primitives

| Primitive | Reports or does |
| --- | --- |
| `llm:embed text` | the embedding of the text: a list of numbers |
| `llm:embed-all texts` | a list of embeddings, one for each text of the list, in its order |
| `llm:set-embedding-model name` | the embedding model for the calls that follow (the configuration key `embedding_model` does the same) |
| `llm:cosine a b` | the cosine of two lists of numbers, from -1 to 1 |
| `llm:nearest query vectors k` | the `k` vectors nearest to the query: `[[place cosine] ...]`, best first, places from 0 |

The bridge's names: `llm-embed text`, `llm-cosine a b`, `llm-nearest query vectors k`, with
`embedding_model` in the provider's table of `logos-llm.toml`.

`llm:embed-all` makes one call for each text, one after the other. That keeps every call a call of
its own: recorded, counted, and replayed by its place, as `llm:chat-all`'s are.

## Providers

| Provider | Endpoint | Default embedding model |
| --- | --- | --- |
| OpenAI | `/embeddings` | `text-embedding-3-small` |
| OpenRouter | `/embeddings` | `openai/text-embedding-3-small` |
| Together AI | `/embeddings` | `BAAI/bge-base-en-v1.5` |
| Google Gemini | `models/<model>:embedContent` | `gemini-embedding-001` |
| Ollama | `/api/embed` | `nomic-embed-text` |
| Anthropic, Groq, TypeSafe | none | an error that names the providers that can |

The bridge knows OpenAI (and servers that speak its format) and Ollama. A provider that has no
embeddings API refuses before anything is sent. Naming a provider with `llm:set-provider` drops the
embedding model chosen before, as it does the chat model, so each provider starts at its own.

## Recorded and replayed like chat

An embedding call goes through the same path as a chat call, so everything about chat calls holds:

- **Recording.** The recording proxy knows the embedding paths (`provider::is_embedding`). The call is
  one more line in the run's `llm/run-NNNNNN.jsonl`: the request, the response exactly as received (the
  vector with its digits as the provider wrote them), the model, the input tokens, and the agent and
  step tags. A record has no `text`.
- **Replay.** A replay answers the call from its place in the run, or by its content when calls
  were made together (`docs/replies-format.md`), with no provider and no key. The model's numbers repeat
  to the bit, because the replay hands back the recorded text and the engine reads it the same way.
- **The replies file.** `experiment.export_replies` and `import_replies` carry embedding calls with
  the chat calls, in the same manifest and under the same build id string; nothing in the format
  changed. `crates/logos-capabilities/tests/replies.rs` checks that a vector survives a round trip.
- **Counts.** `llm:usage` and `llm:usage-total` count an embedding call and its input tokens (the
  providers report no output tokens).

## The user's controls apply

*In the native `llm:` extension.* The bridge's calls are counted and limited by the experiment's own
controls (below).

Embedding calls use the same send as chat calls (`llm_send`), so the safety rules built for chat hold
without a second implementation:

- **P-1, limits.** An embedding call counts as one call, and its input tokens count as tokens, toward
  `--max-llm-calls` and `--max-llm-tokens` (Settings, `LOGOS_LLM_MAX_CALLS`, `LOGOS_LLM_MAX_TOKENS`).
  There is still no default limit. The call that would pass a limit is not sent.
- **P-2, consent.** The server is approved once, by the user, as for chat (the app asks;
  `--allow-llm-host` or `LOGOS_LLM_ALLOW_HOSTS` otherwise). A replay needs none.
- **E-1.** The text of an embedding request is checked against the protected datasets in the model's
  folder before it is sent, as a prompt is. A text that holds a protected value is refused.
- **K-1, keys.** A key goes only where the model's provider is. In the app it is the credential store's
  placeholder; the recording keeps no key. Gemini's key travels in the address, which the proxy
  removes before recording.

*In the Python bridge.* `logos run` counts an embedding call's input tokens toward `--budget-tokens`
(no further run starts once it is used up), `--calls-per-minute` paces the calls, `--llm-cache` answers
a repeated request from the experiment's earlier answers, and `--record-llm` and `--replay` record and
replay them. `--max-llm-calls`, `--max-llm-tokens`, and `--allow-llm-host` are for the `llm:`
extension only, as for chat. `crates/logos-cli/tests/embed_demo.rs` runs the demo through all of these.

## The similarity helpers are exact

`llm:cosine` and `llm:nearest` (and the bridge's `cosine` and `nearest`) are fixed procedures on
64-bit numbers, so the same vectors give the same bits on every platform and every run:

1. `dot(a, b)`: start from `0.0` and add the products from the first place to the last. Each product
   is rounded, then added and rounded again: no fused multiply-add. The order is part of the result:
   the sum of `1e16, 1, 1` is `1e16` in this order and `1e16 + 2` in another.
2. `cosine(a, b) = dot(a, b) / (sqrt(dot(a, a)) * sqrt(dot(b, b)))`, held to [-1, 1] (rounding can pass
   it by one step). The square root is the one function used, and IEEE 754 rounds it exactly.
   Vectors of different lengths, empty vectors, and a vector of zeros are errors.
3. `nearest` scores every candidate by cosine, sorts by score, best first, and breaks ties by the
   candidate's place, so equal scores keep the list's order. Nothing depends on a hash table, a
   thread or an unstable sort. Places count from 0, as `item` does.

The vectors themselves are read from the provider's reply with a correctly rounded parse
(`serde_json`'s `float_roundtrip`; Python's `float` is the same), so a recorded reply gives the same
numbers on a computer that did not make it.

Checked: `tests/llm_embed.rs` holds the bits of a cosine of two recorded vectors and of a fixed pair;
`test_logos_llm.py` holds the same bits for the Python module. The values were computed once with
Python on Windows and are asserted by the Rust engine on Linux, and by Python on Windows.

## Tests

- `crates/logos-llm`: the paths and replies of each provider's embedding format are read
  (`provider.rs`); the stand-in provider answers all three formats (`standin.rs`).
- `crates/logos-engine-native/tests/llm_embed.rs`: a model that embeds through the proxy is recorded and
  replays with the provider gone, for OpenAI's, Ollama's, and Gemini's formats; the checked-in recording
  `tests/llm/embed-recording.json` replays with nothing running; the limits, the consent, a provider
  with no embeddings, and the model name; the helpers to the bit.
- `crates/logos-llm/bridge/test_logos_llm.py`: the bridge's embedding calls and helpers.
- `crates/logos-cli/tests/embed_demo.rs`: the demo end to end on the native engine with Python 3:
  recorded, replayed with the stand-in stopped, counted by the token budget, answered from the cache.
- `crates/logos-capabilities`: an embedding call in a replies file, and the export's note on the
  primitives NetLogo does not have (`tests/require.rs`).

## Not built

- Batching several texts in one request (the providers allow it): every text is its own call.
- Choosing the number of dimensions, and other provider options (`dimensions`, `task_type`).
- A model that is not text (images), and reranking.
- A nearest-neighbor index for large sets: `llm:nearest` compares every candidate, fine for the
  hundreds of agents Logos models have.
