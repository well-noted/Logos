# logos-syntax

Lossless lexer and parser for NetLogo code.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `ast`, `builtin`, `declare`, `expr`, `ident`, `language`, `library`, `lexer`, `native`, `parser`, `stand_in`.

Depends on: [`logos-protocol`](../logos-protocol).

## Tests

```
cargo test -p logos-syntax
```

Tests that need NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`) are `#[ignore]`d with the reason; run them with `cargo test -p logos-syntax -- --ignored --test-threads=1`.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
