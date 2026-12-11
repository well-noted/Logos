# logos-interface

What running a model's interface needs on any computer, a desktop or a web page: the engine's model built from a model file, and the commands buttons and widgets give.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `commands`, `frames`, `open`, `sdm`.

Depends on: [`logos-engine-native`](../logos-engine-native), [`logos-nlogox`](../logos-nlogox), [`logos-protocol`](../logos-protocol).

## Tests

```
cargo test -p logos-interface
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
