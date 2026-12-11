# logos-video

Recordings saved as MP4 files of H.264 video, compressed by the system's encoder or written in Rust, and movies and cameras read through the system's media framework, for the vid extension.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `mp4`, `encode`, `media`.

Features:

- `media`: the Windows H.264 encoder and movies and cameras through Media Foundation

## Tests

```
cargo test -p logos-video
```

Tests that need Windows' H.264 encoder are `#[ignore]`d with the reason; run them with `cargo test -p logos-video -- --ignored --test-threads=1`.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
