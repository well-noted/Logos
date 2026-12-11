# logos-landscape-record

A landscape model's view hints, its patch grids from a run, and recordings of a run (the CLI's export and the app's button share it).

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `protected`, `runs`, `stamp`.

Depends on: [`logos-geo`](../logos-geo), [`logos-native-bridge`](../logos-native-bridge), [`logos-nlogox`](../logos-nlogox), [`logos-protocol`](../logos-protocol).

## Tests

```
cargo test -p logos-landscape-record
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
