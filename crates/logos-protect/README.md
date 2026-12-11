# logos-protect

Deterministic transforms that make shareable derivatives of protected data files.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `coarsen`, `constants`, `error`, `protect`, `pseudonym`, `spec`, `table`.

Depends on: [`logos-project`](../logos-project).

## Tests

```
cargo test -p logos-protect
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
