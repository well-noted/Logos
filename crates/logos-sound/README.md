# logos-sound

A General MIDI synthesizer of Logos's own, a reader of WAV, AIFF and AU files, and the audio output they play through, for the sound extension.

Start with `src/lib.rs`: its opening lines say what is in the crate. Modules: `files`, `output`, `patches`, `synth`.

## Tests

```
cargo test -p logos-sound
```

None of its tests is `#[ignore]`d.

The rules for every crate (the same numbers as NetLogo, how to write tests, error handling) are in [CONTRIBUTING.md](../../CONTRIBUTING.md); how the crates fit together is in [docs/architecture.md](../../docs/architecture.md).
