# logos-web

A model exported as a web page: the native engine built for WebAssembly, answering the page's calls as the app's workspace answers the app.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `page`.

Depends on: [`logos-bridge-client`](../logos-bridge-client), [`logos-engine-native`](../logos-engine-native), [`logos-interface`](../logos-interface), [`logos-native-bridge`](../logos-native-bridge), [`logos-nlogox`](../logos-nlogox), [`logos-platform-fs`](../logos-platform-fs), [`logos-protocol`](../logos-protocol), [`logos-syntax`](../logos-syntax).

## Tests

```
cargo test -p logos-web
```

None of its tests is `#[ignore]`d.

Build it for WebAssembly: `cargo build --release -p logos-web --target wasm32-unknown-unknown`. The front end's build puts the result in the web page template.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
