# logos-export

Models exported as a web page: one model, or a series with a picker, with the engine, the interface and the Info tab in one HTML file that runs offline with nothing installed.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `protected`.

Depends on: [`logos-nlogox`](../logos-nlogox), [`logos-syntax`](../logos-syntax).

## Tests

```
cargo test -p logos-export
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
