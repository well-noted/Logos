import Lake
open Lake DSL

-- Lean 4 v4.35.0 (lean-toolchain) and Mathlib's v4.35.0 tag, commit
-- 56a005855ea17e0b0958f73ec801ae140b0a1679. `lake-manifest.json` pins every dependency once
-- `lake update` has run.
package logos_verification where
  leanOptions := #[⟨`autoImplicit, false⟩]

require mathlib from git
  "https://github.com/leanprover-community/mathlib4" @ "v4.35.0"

@[default_target]
lean_lib Logos where
