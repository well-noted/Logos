# logos-readers

Readers for the files a user gives the assistant or grants it: text, PDF, tables, spreadsheets, documents, images and geospatial files, as untrusted input with size and time limits.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `derive`, `document`, `geo`, `helper`, `image`, `pdf`, `stats`, `table`, `text`, `tests`.

Depends on: [`logos-geo`](../logos-geo).

## Tests

```
cargo test -p logos-readers
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
