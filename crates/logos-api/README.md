# logos-api

The local API service: JSON-RPC 2.0 over a WebSocket on 127.0.0.1, calling the capability layer.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `client`, `connection`, `local_clients`, `protocol`, `server`.

Depends on: [`logos-capabilities`](../logos-capabilities), [`logos-secrets`](../logos-secrets).

## Tests

```
cargo test -p logos-api
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
