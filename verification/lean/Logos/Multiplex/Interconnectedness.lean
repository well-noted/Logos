import Mathlib

/-!
# The interconnectedness of a multiplex network

Claim `multiplex.interconnectedness` of `verification/claims.toml`: equation 2 of Baggio et al.
(2016), its reduction to `Σ k (k − 1) / (N L (L − 1))`, its bounds and special values, and that
removing nodes, layers or links never raises it while `N` and `L` are held at their starting
values (the multiplex design note, section 3.5; the verified-equations list, claim 1).

The objects, as the `multiplex` crate has them:

* `N` nodes and `L` layers; `a i α` says that node `i` has a copy in layer `α` (it is active
  there, in the context's activity direction).
* `layerCount a i`, the number of layers node `i` is active in: `multiplex:layer-count`.
* `interlayerLinks a`, the sum over the nodes of `k (k − 1)` in whole numbers (with `0 − 1 = 0`,
  as the crate's `saturating_sub`): the crate's `Multiplex::interlayer_links`.
* `interconnectedness a`, that sum over `N L (L − 1)` with whole-number subtraction, which is 0
  when `N = 0` or `L < 2`. Lean divides by 0 to give 0, which is what the crate returns there.

What a proof here does not cover: the crate computes the quotient in 64-bit floating point (one
rounding of the division, and of the two conversions when the counts pass 2⁵³), and whether the
crate's removals and cascades really only take copies away. The property tests in
`crates/multiplex/tests/properties.rs` check that on the code.
-/

namespace Logos.Multiplex

open Finset

variable {N L : ℕ}

/-- Which node has a copy in which layer. -/
abbrev Activity (N L : ℕ) := Fin N → Fin L → Bool

/-- The number of layers node `i` is active in. -/
def layerCount (a : Activity N L) (i : Fin N) : ℕ :=
  (univ.filter fun α => a i α = true).card

/-- The sum over the nodes of `k (k − 1)`: the interlayer links, each pair of layers counted
both ways. -/
def interlayerLinks (a : Activity N L) : ℕ :=
  ∑ i, layerCount a i * (layerCount a i - 1)

/-- `multiplex:interconnectedness`: `Σ k (k − 1) / (N L (L − 1))`. -/
noncomputable def interconnectedness (a : Activity N L) : ℝ :=
  (interlayerLinks a : ℝ) / ((N * L * (L - 1) : ℕ) : ℝ)

/-- A rank-4 adjacency tensor (De Domenico et al. 2013): `M i α j β` links node `i`'s copy in
layer `α` to node `j`'s copy in layer `β`. -/
abbrev Tensor (N L : ℕ) := Fin N → Fin L → Fin N → Fin L → ℕ

/-- The tensor of a multiplex with activity `a`: between two different layers, a node's copy
links only to its own copy, and only where it has both. Links within a layer (`α = β`) are not
constrained; equation 2 doesn't read them. -/
def IsMultiplex (a : Activity N L) (M : Tensor N L) : Prop :=
  ∀ i α j β, α ≠ β → M i α j β = if i = j ∧ a i α = true ∧ a i β = true then 1 else 0

/-- Equation 2 of Baggio et al. (2016), as written:
`I = Z⁻¹ Σ_{α,β} (1 − δ_αβ) Σ_{i,j} M^{iα}_{jβ}` with `Z = N L (L − 1)`. The factor
`(1 − δ_αβ)` is written as "0 where `α = β`". -/
noncomputable def equationTwo (M : Tensor N L) : ℝ :=
  ((∑ α, ∑ β, if α = β then 0 else ∑ i, ∑ j, M i α j β : ℕ) : ℝ) /
    ((N * L * (L - 1) : ℕ) : ℝ)

/-! ## The reduction -/

/-- For one node active in the layers where `A` holds: the ordered pairs of different layers it
is active in both of number `k (k − 1)`. -/
theorem ordered_pairs (A : Fin L → Bool) :
    (∑ α, ∑ β, if α = β then 0 else if A α = true ∧ A β = true then 1 else 0) =
      (univ.filter fun α => A α = true).card *
        ((univ.filter fun α => A α = true).card - 1) := by
  set s := univ.filter fun α => A α = true with hs
  have key : ∀ α β : Fin L,
      (if α = β then 0 else if A α = true ∧ A β = true then 1 else 0 : ℕ) =
        if (α, β) ∈ s.offDiag then 1 else 0 := by
    intro α β
    by_cases hab : α = β
    · subst hab
      simp [Finset.mem_offDiag]
    · by_cases hα : A α = true <;> by_cases hβ : A β = true <;>
        simp [hs, hab, hα, hβ, Finset.mem_offDiag]
  calc (∑ α, ∑ β, if α = β then 0 else if A α = true ∧ A β = true then 1 else 0)
      = ∑ α, ∑ β, (if (α, β) ∈ s.offDiag then 1 else 0 : ℕ) := by
        refine sum_congr rfl fun α _ => sum_congr rfl fun β _ => key α β
    _ = ∑ p : Fin L × Fin L, (if p ∈ s.offDiag then 1 else 0 : ℕ) :=
        (Fintype.sum_prod_type (fun p : Fin L × Fin L => if p ∈ s.offDiag then 1 else 0)).symm
    _ = s.offDiag.card := by
        rw [← Finset.sum_filter, Finset.filter_mem_eq_inter, Finset.univ_inter,
          Finset.card_eq_sum_ones]
    _ = s.card * (s.card - 1) := by
        rw [Finset.offDiag_card, Nat.mul_sub_one]

/-- **The reduction.** For a multiplex, equation 2's double sum over layers and nodes is the sum
over the nodes of `k (k − 1)`. -/
theorem numerator_eq (a : Activity N L) (M : Tensor N L) (h : IsMultiplex a M) :
    (∑ α, ∑ β, if α = β then 0 else ∑ i, ∑ j, M i α j β) = interlayerLinks a := by
  -- Between two different layers only `j = i` is left of the sum over `j`.
  have inner : ∀ α β, α ≠ β →
      ∑ i, ∑ j, M i α j β = ∑ i, if a i α = true ∧ a i β = true then 1 else 0 := by
    intro α β hab
    refine sum_congr rfl fun i _ => ?_
    rw [Finset.sum_eq_single i]
    · rw [h i α i β hab]
      simp
    · intro j _ hji
      rw [h i α j β hab]
      simp [Ne.symm hji]
    · intro hi
      exact absurd (Finset.mem_univ i) hi
  calc (∑ α, ∑ β, if α = β then 0 else ∑ i, ∑ j, M i α j β)
      = ∑ α, ∑ β, ∑ i,
          (if α = β then 0 else if a i α = true ∧ a i β = true then 1 else 0 : ℕ) := by
        refine sum_congr rfl fun α _ => sum_congr rfl fun β _ => ?_
        by_cases hab : α = β
        · simp [hab]
        · rw [if_neg hab, inner α β hab]
          simp [hab]
    _ = ∑ α, ∑ i, ∑ β,
          (if α = β then 0 else if a i α = true ∧ a i β = true then 1 else 0 : ℕ) :=
        sum_congr rfl fun α _ => Finset.sum_comm
    _ = ∑ i, ∑ α, ∑ β,
          (if α = β then 0 else if a i α = true ∧ a i β = true then 1 else 0 : ℕ) :=
        Finset.sum_comm
    _ = interlayerLinks a :=
        sum_congr rfl fun i _ => ordered_pairs (a i)

/-- **Equation 2 is the interconnectedness** the crate computes, for every multiplex. -/
theorem equationTwo_eq (a : Activity N L) (M : Tensor N L) (h : IsMultiplex a M) :
    equationTwo M = interconnectedness a := by
  unfold equationTwo interconnectedness
  rw [numerator_eq a M h]

/-! ## Bounds and special values -/

theorem layerCount_le (a : Activity N L) (i : Fin N) : layerCount a i ≤ L :=
  (Finset.card_filter_le _ _).trans (by simp)

theorem interlayerLinks_le (a : Activity N L) : interlayerLinks a ≤ N * L * (L - 1) := by
  unfold interlayerLinks
  calc ∑ i, layerCount a i * (layerCount a i - 1)
      ≤ ∑ _i : Fin N, L * (L - 1) := by
        refine Finset.sum_le_sum fun i _ => ?_
        exact Nat.mul_le_mul (layerCount_le a i) (Nat.sub_le_sub_right (layerCount_le a i) 1)
    _ = N * L * (L - 1) := by
        rw [Finset.sum_const, Finset.card_univ, Fintype.card_fin, smul_eq_mul, mul_assoc]

/-- **`I` is between 0 and 1.** -/
theorem interconnectedness_mem_Icc (a : Activity N L) :
    interconnectedness a ∈ Set.Icc (0 : ℝ) 1 := by
  unfold interconnectedness
  constructor
  · positivity
  · rcases Nat.eq_zero_or_pos (N * L * (L - 1)) with hz | hz
    · rw [hz]
      simp
    · rw [div_le_one (by exact_mod_cast hz)]
      exact_mod_cast interlayerLinks_le a

/-- **0 when no node is in two layers.** -/
theorem interconnectedness_eq_zero (a : Activity N L) (h : ∀ i, layerCount a i ≤ 1) :
    interconnectedness a = 0 := by
  have : interlayerLinks a = 0 := by
    unfold interlayerLinks
    refine Finset.sum_eq_zero fun i _ => ?_
    have : layerCount a i - 1 = 0 := by have := h i; omega
    rw [this, mul_zero]
  unfold interconnectedness
  rw [this]
  simp

/-- **1 when every node is in every layer**, for at least one node and two layers. -/
theorem interconnectedness_eq_one (hN : 0 < N) (hL : 2 ≤ L) :
    interconnectedness (fun (_ : Fin N) (_ : Fin L) => true) = 1 := by
  have hk : ∀ i : Fin N, layerCount (fun (_ : Fin N) (_ : Fin L) => true) i = L := by
    intro i
    simp [layerCount]
  have hsum : interlayerLinks (fun (_ : Fin N) (_ : Fin L) => true) = N * L * (L - 1) := by
    unfold interlayerLinks
    simp only [hk]
    rw [Finset.sum_const, Finset.card_univ, Fintype.card_fin, smul_eq_mul, mul_assoc]
  unfold interconnectedness
  rw [hsum]
  have : (0 : ℝ) < ((N * L * (L - 1) : ℕ) : ℝ) := by
    have : 0 < L - 1 := by omega
    have : 0 < N * L * (L - 1) := by positivity
    exact_mod_cast this
  exact div_self (ne_of_gt this)

/-- **`1 / N` when one node is in every layer** and every other node in at most one. -/
theorem interconnectedness_eq_inv (a : Activity N L) (hL : 2 ≤ L) (v : Fin N)
    (hv : ∀ α, a v α = true) (hrest : ∀ i, i ≠ v → layerCount a i ≤ 1) :
    interconnectedness a = 1 / N := by
  have hkv : layerCount a v = L := by simp [layerCount, hv]
  have hsum : interlayerLinks a = L * (L - 1) := by
    unfold interlayerLinks
    rw [Finset.sum_eq_single v]
    · rw [hkv]
    · intro i _ hi
      have : layerCount a i - 1 = 0 := by have := hrest i hi; omega
      rw [this, mul_zero]
    · intro hv'
      exact absurd (Finset.mem_univ v) hv'
  have hN : (0 : ℝ) < N := by exact_mod_cast Fin.pos v
  have hLL : (0 : ℝ) < ((L * (L - 1) : ℕ) : ℝ) := by
    have : 0 < L - 1 := by omega
    have : 0 < L * (L - 1) := by positivity
    exact_mod_cast this
  unfold interconnectedness
  rw [hsum, show N * L * (L - 1) = N * (L * (L - 1)) by ring, Nat.cast_mul]
  field_simp

/-! ## Monotone under removal

Removing nodes, layers or links, under any cascade, leaves each node's copies a subset of what
they were. With `N` and `L` held, that can only lower `I`. -/

/-- `b` has no copy that `a` lacks. -/
def Le (b a : Activity N L) : Prop := ∀ i α, b i α = true → a i α = true

theorem layerCount_mono {a b : Activity N L} (h : Le b a) (i : Fin N) :
    layerCount b i ≤ layerCount a i := by
  unfold layerCount
  refine Finset.card_le_card fun α hα => ?_
  simp only [Finset.mem_filter, Finset.mem_univ, true_and] at hα ⊢
  exact h i α hα

theorem interlayerLinks_mono {a b : Activity N L} (h : Le b a) :
    interlayerLinks b ≤ interlayerLinks a := by
  unfold interlayerLinks
  refine Finset.sum_le_sum fun i _ => ?_
  have := layerCount_mono h i
  exact Nat.mul_le_mul this (Nat.sub_le_sub_right this 1)

/-- **Removing copies never raises `I`.** -/
theorem interconnectedness_mono {a b : Activity N L} (h : Le b a) :
    interconnectedness b ≤ interconnectedness a := by
  unfold interconnectedness
  gcongr
  exact_mod_cast interlayerLinks_mono h

/-- The activity left after removing node `v`. -/
def removeNode (a : Activity N L) (v : Fin N) : Activity N L :=
  fun i α => a i α && decide (i ≠ v)

/-- The activity left after removing layer `γ`. -/
def removeLayer (a : Activity N L) (γ : Fin L) : Activity N L :=
  fun i α => a i α && decide (α ≠ γ)

theorem removeNode_le (a : Activity N L) (v : Fin N) : Le (removeNode a v) a := by
  intro i α h
  simp only [removeNode, Bool.and_eq_true] at h
  exact h.1

theorem removeLayer_le (a : Activity N L) (γ : Fin L) : Le (removeLayer a γ) a := by
  intro i α h
  simp only [removeLayer, Bool.and_eq_true] at h
  exact h.1

/-- `multiplex:relative-interconnectedness`: the two sums divided, `I / I₀` with `N` and `L`
held. -/
noncomputable def relative (a a₀ : Activity N L) : ℝ :=
  (interlayerLinks a : ℝ) / (interlayerLinks a₀ : ℝ)

/-- **`I / I₀` is between 0 and 1** while the copies are a subset of the reference's. (The crate
reports an error where the reference has no interlayer link; Lean's quotient is 0 there.) -/
theorem relative_mem_Icc {a a₀ : Activity N L} (h : Le a a₀) :
    relative a a₀ ∈ Set.Icc (0 : ℝ) 1 := by
  unfold relative
  constructor
  · positivity
  · rcases Nat.eq_zero_or_pos (interlayerLinks a₀) with hz | hz
    · rw [hz]
      simp
    · rw [div_le_one (by exact_mod_cast hz)]
      exact_mod_cast interlayerLinks_mono h

/-- **Along a robustness curve** (each step removes copies), `I / I₀` never rises. -/
theorem relative_antitone {a₀ : Activity N L} (curve : ℕ → Activity N L)
    (step : ∀ n, Le (curve (n + 1)) (curve n)) {m n : ℕ} (hmn : m ≤ n) :
    relative (curve n) a₀ ≤ relative (curve m) a₀ := by
  have hle : Le (curve n) (curve m) := by
    induction hmn with
    | refl => exact fun _ _ h => h
    | step _ ih => exact fun i α h => ih i α (step _ i α h)
  unfold relative
  gcongr
  exact_mod_cast interlayerLinks_mono hle

end Logos.Multiplex
