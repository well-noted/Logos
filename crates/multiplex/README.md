# multiplex

Measures and removal experiments on multiplex networks, for the multiplex extension.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `alaska`, `corpus`, `curve`, `edgelist`, `network`, `node`, `pair`, `removal`, `rng`, `robinson`, `synthetic`, `whole`.

## Tests

```
cargo test -p multiplex
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
