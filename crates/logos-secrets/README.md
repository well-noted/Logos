# logos-secrets

API keys and other secrets for Logos projects: OS credential store, or an encrypted file.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `dotenv`, `file`, `keyring_store`.

## Tests

```
cargo test -p logos-secrets
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
