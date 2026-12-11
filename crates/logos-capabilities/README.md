# logos-capabilities

What Logos can do to a project, described once for the app, the local API, the MCP server and the assistant.

Start with `src/lib.rs`: its opening lines say what is in the crate (43 modules).

Depends on: [`logos-engine-native`](../logos-engine-native), [`logos-experiment`](../logos-experiment), [`logos-geo`](../logos-geo), [`logos-landscape`](../logos-landscape), [`logos-llm`](../logos-llm), [`logos-lsp`](../logos-lsp), [`logos-nlogox`](../logos-nlogox), [`logos-project`](../logos-project), [`logos-protocol`](../logos-protocol), [`logos-publish`](../logos-publish), [`logos-readers`](../logos-readers), [`logos-syntax`](../logos-syntax).

Features:

- `llm-and-publishing`: the language-model and publishing capabilities; off here until a program (`logos-app`, `logos-cli`) turns it on, as it does by default

## Tests

```
cargo test -p logos-capabilities
```

Tests that need NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`) are `#[ignore]`d with the reason; run them with `cargo test -p logos-capabilities -- --ignored --test-threads=1`.

The generated references are written by examples: `cargo run -p logos-capabilities --features llm-and-publishing --example reference` (`protocol/API.md`) and the same with `--example python` (`python/src/logos_client/_capabilities.py`). A test fails while either is out of date.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
