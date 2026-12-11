# logos-app

The Logos desktop app: a Tauri host for the front end in app/.

Start with `src/main.rs`: its opening lines say what is in the crate (70 modules).

Depends on: [`logos-api`](../logos-api), [`logos-bridge-client`](../logos-bridge-client), [`logos-capabilities`](../logos-capabilities), [`logos-experiment`](../logos-experiment), [`logos-export`](../logos-export), [`logos-geo`](../logos-geo), [`logos-interface`](../logos-interface), [`logos-landscape-record`](../logos-landscape-record), [`logos-llm`](../logos-llm), [`logos-lsp`](../logos-lsp), [`logos-native-bridge`](../logos-native-bridge), [`logos-nlogox`](../logos-nlogox), [`logos-project`](../logos-project), [`logos-protocol`](../logos-protocol), [`logos-publish`](../logos-publish), [`logos-readers`](../logos-readers), [`logos-secrets`](../logos-secrets), [`logos-syntax`](../logos-syntax).

Features:

- `gpu`: GPU diffusion; on by default (`--no-default-features` builds without wgpu)
- `jit`: machine-code compilation in the engine; on by default (`--no-default-features` builds without Cranelift)
- `llm-and-publishing`: the entry points of the language-model extension and publishing; on by default

## Tests

```
cargo test -p logos-app
```

Tests that need NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`) are `#[ignore]`d with the reason; run them with `cargo test -p logos-app -- --ignored --test-threads=1`.

On Linux the crate needs the WebKit libraries listed in [CONTRIBUTING.md](../../CONTRIBUTING.md). The front end it hosts is in `app/`; build that first so Tauri has something to embed.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
