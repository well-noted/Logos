# logos-nlogox

Reads and edits NetLogo .nlogox files without losing anything: edits replace byte spans.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `colors`, `companions`, `experiments`, `labels`, `outbound`, `text`, `tree`, `validate`, `widgets`.

Features:

- `serde, schemars`: serialization and JSON Schemas of the widget types

## Tests

```
cargo test -p logos-nlogox
```

Tests that need NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`) are `#[ignore]`d with the reason; run them with `cargo test -p logos-nlogox -- --ignored --test-threads=1`.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
