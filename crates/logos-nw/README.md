# logos-nw

Network analysis for the nw extension on Logos's native engine.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `files`, `generate`, `gephi`, `jvm`, `louvain`.

## Tests

```
cargo test -p logos-nw
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
