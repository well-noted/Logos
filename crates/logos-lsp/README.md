# logos-lsp

Editor support for NetLogo code: diagnostics and the language server.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `analysis`, `diagnostics`, `program`, `server`, `text`, `unbound`, `warnings`.

Depends on: [`logos-bridge-client`](../logos-bridge-client), [`logos-nlogox`](../logos-nlogox), [`logos-protocol`](../logos-protocol), [`logos-syntax`](../logos-syntax).

## Tests

```
cargo test -p logos-lsp
```

Tests that need NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`) are `#[ignore]`d with the reason; run them with `cargo test -p logos-lsp -- --ignored --test-threads=1`.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
