# Verification

Machine-checked claims about the equations Logos packages. `claims.toml` lists each claim in words and the rungs it has reached:

- **property**: a property test on the Rust code (`crates/<crate>/tests/properties.rs`),
  run by `cargo test` on random inputs with a stated tolerance. Evidence, not proof.
- **lean**: a proof in Lean 4 with Mathlib, in `lean/`, about the mathematics in exact
  arithmetic. It covers every size, and says nothing about floating point or about the Rust
  unless a property test checks the same statement on the code.

No claim is shown as checked by Lean alone.

## Running the Lean proofs

On Linux, with elan installed:

```bash
cd verification/lean
lake exe cache get   # Mathlib's compiled files for the pinned commit
lake build
```

A proof counts as checked when `lake build` passes, the files contain no `sorry` or `admit`,
and `#print axioms` on each theorem lists only `propext`, `Classical.choice` and `Quot.sound`.
