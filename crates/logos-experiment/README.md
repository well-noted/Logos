# logos-experiment

BehaviorSpace experiments: run them through the bridge and write NetLogo's output formats.

Start with `src/lib.rs`: its opening lines say what is in the crate (27 modules).

Depends on: [`logos-bridge-client`](../logos-bridge-client), [`logos-engine-native`](../logos-engine-native), [`logos-hubnet`](../logos-hubnet), [`logos-interface`](../logos-interface), [`logos-landscape`](../logos-landscape), [`logos-llm`](../logos-llm), [`logos-nlogox`](../logos-nlogox), [`logos-syntax`](../logos-syntax).

Features:

- `gpu`: GPU diffusion, which the programs turn on
- `llm-and-publishing`: recording the LLM extension of NetLogo; the programs turn it on

## Tests

```
cargo test -p logos-experiment
```

Tests that need NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`) are `#[ignore]`d with the reason; run them with `cargo test -p logos-experiment -- --ignored --test-threads=1`.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
