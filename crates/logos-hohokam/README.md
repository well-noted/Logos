# logos-hohokam

Canal layers for the Hohokam irrigation model: canals derived from terrain, longitude and latitude to UTM, GeoJSON lines.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `asc`, `derive`, `geojson`, `seriation`, `utm`.

Depends on: [`logos-landscape`](../logos-landscape).

## Tests

```
cargo test -p logos-hohokam
```

None of its tests is `#[ignore]`d.

The crate also builds a command-line program (`src/main.rs`) that makes canal layers for a region.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
