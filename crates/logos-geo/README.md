# logos-geo

Spatial index, vector and raster operations and coordinate systems compatible with NetLogo's gis extension.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `crs`, `envelope`, `index`, `io`, `java`, `place`, `point_pattern`, `raster`, `space`, `store`, `vector`, `wind`.

Depends on: [`logos-landscape`](../logos-landscape), [`logos-platform-fs`](../logos-platform-fs).

## Tests

```
cargo test -p logos-geo
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
