# logos-platform-fs

The file reads the engine makes: std::fs on a computer, a table of the files a web page carries in a page.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `table`, `native`, `web`.

## Tests

```
cargo test -p logos-platform-fs
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
