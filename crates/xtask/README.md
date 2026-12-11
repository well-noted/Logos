# xtask

Build and repository automation for Logos (cargo xtask ...).

Start with `src/main.rs`: its opening lines say what is in the crate. Modules: `conformance`, `corpus`, `encoding`, `engine_interface`, `extra_commands` (commands a source checkout can add), `license_texts`, `licenses`, `netlogo`.

Depends on: [`logos-bridge-client`](../logos-bridge-client).

## Tests

```
cargo test -p xtask
```

Tests that need Python 3 are `#[ignore]`d with the reason; run them with `cargo test -p xtask -- --ignored --test-threads=1`.

Run it as `cargo xtask <command>`; with no command it lists them. Two of its checks, `check-encoding` and `check-engine-interface`, are on the pull request checklist in [CONTRIBUTING.md](../../CONTRIBUTING.md).

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
