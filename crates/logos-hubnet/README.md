# logos-hubnet

A HubNet server: NetLogo's HubNet Client logs in to a model run by Logos's own engine.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `announce`, `interface`, `java`, `messages`, `mirror`, `server`.

Depends on: [`logos-nlogox`](../logos-nlogox).

## Tests

```
cargo test -p logos-hubnet
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
