# logos-project

Logos projects: a NetLogo model and the files around it, described in logos.toml.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `access`, `audit`, `background`, `carry`, `check`, `confirmed`, `derived`, `detect`, `dictionary`, `flow`, `odd`, `odd_draft`, `publication`, `sensitivity`, `split`.

Depends on: [`logos-nlogox`](../logos-nlogox), [`logos-readers`](../logos-readers), [`logos-syntax`](../logos-syntax).

## Tests

```
cargo test -p logos-project
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
