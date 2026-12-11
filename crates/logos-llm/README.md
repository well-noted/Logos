# logos-llm

Recording, replay and budgets for models that call language models.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `agreement`, `bridge`, `controls`, `counts`, `http`, `provider`, `proxy`, `record`, `redact`, `standin`.

Depends on: [`logos-project`](../logos-project).

Features:

- `stand-in`: a stand-in provider for tests, answering in the wire formats of the providers

## Tests

```
cargo test -p logos-llm
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
