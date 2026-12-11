# logos-protocol

Message types and framing for the Logos bridge protocol (protocol/PROTOCOL.md).

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `binary`, `display`, `experiment`, `frame`, `value`.

## Tests

```
cargo test -p logos-protocol
```

None of its tests is `#[ignore]`d.

A change here is a change to the protocol: update `protocol/PROTOCOL.md` and `bridge/` in the same change.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
