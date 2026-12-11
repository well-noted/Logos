# logos-native-bridge

The bridge protocol (protocol/PROTOCOL.md) answered by the native engine, so models run without NetLogo.

Start with `src/lib.rs`: its opening lines say what is in the crate (24 modules).

Depends on: [`logos-bridge-client`](../logos-bridge-client), [`logos-engine-native`](../logos-engine-native), [`logos-experiment`](../logos-experiment), [`logos-hubnet`](../logos-hubnet), [`logos-interface`](../logos-interface), [`logos-nlogox`](../logos-nlogox), [`logos-sound`](../logos-sound), [`logos-syntax`](../logos-syntax), [`logos-video`](../logos-video).

Features:

- `server`: the bridge server and the sweeps built on it (coverage, equality, speed); on by default
- `sound, video`: sound output and movies for the `sound` and `vid` extensions; on by default
- `gpu, jit, profile`: the matching engine features, which the programs turn on

## Tests

```
cargo test -p logos-native-bridge
```

Tests that need NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`) and Python 3 are `#[ignore]`d with the reason; run them with `cargo test -p logos-native-bridge -- --ignored --test-threads=1`.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
