# logos-landscape

Terrain, water flow, cost and visibility on grids, for the landscape extension.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `ascii`, `corpus`, `cost`, `erosion`, `grid`, `hydro`, `stats`, `strict`, `synthetic`, `terrain`, `view`, `walkers`, `water`, `wind`, `wind_field`.

## Tests

```
cargo test -p logos-landscape
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
