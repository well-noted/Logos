# logos-publish

Publishing a model with its evidence: CoMSES's layout, an RO-Crate, or both, and the routes to CoMSES and Zenodo.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `checklist`, `describe`, `github`, `meta`, `package`, `protected`, `push`, `rocrate`, `zenodo`.

Depends on: [`logos-experiment`](../logos-experiment), [`logos-llm`](../logos-llm), [`logos-nlogox`](../logos-nlogox), [`logos-project`](../logos-project), [`logos-syntax`](../logos-syntax).

## Tests

```
cargo test -p logos-publish
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
