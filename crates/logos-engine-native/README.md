# logos-engine-native

The native engine: NetLogo's world, random numbers and an interpreter for models' code, written from documentation, observed behavior and research.

Start with `src/lib.rs`: its opening lines say what is in the crate (25 modules).

Depends on: [`logos-geo`](../logos-geo), [`logos-hubnet`](../logos-hubnet), [`logos-landscape`](../logos-landscape), [`multiplex`](../multiplex), [`logos-nw`](../logos-nw), [`logos-platform-fs`](../logos-platform-fs), [`logos-protocol`](../logos-protocol), [`logos-syntax`](../logos-syntax), [`logos-video`](../logos-video).

Features:

- `gpu`: `diffuse` and `diffuse4` on a GPU (wgpu); off by default
- `jit`: hot code compiled to machine code with Cranelift; off unless a crate asks for it
- `profile`: calls and time for each primitive and procedure
- `test-hooks`: changes one primitive on purpose, for the tests of Compare engines; only tests turn it on
- `llm-and-publishing`: the primitives of the `llm` extension; the programs turn it on

## Tests

```
cargo test -p logos-engine-native
```

Tests that need NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`) are `#[ignore]`d with the reason; run them with `cargo test -p logos-engine-native -- --ignored --test-threads=1`.

The conformance tests compare against recordings of NetLogo 7.0.4 that are not in this repository; they skip, saying so (`LOGOS_CONFORMANCE_DIR` points at a copy). The engine's own map, in dependency order, is the top of `src/lib.rs`.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
