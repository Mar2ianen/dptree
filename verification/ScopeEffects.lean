/- Presence-level dependency composition: the trusted adapter is the Rust
   BTreeMap/TypeId membership mapping; values and asynchronous effects are
   outside this theorem. The right inclusion rule is the source-linked
   right_effects policy in the production Rust module. -/
set_option warningAsError true

namespace ScopeEffects

abbrev Keys := Nat → Bool

def Subset (a b : Keys) : Prop := ∀ key, a key = true → b key = true

def required (left right guaranteed : Keys) (invokes : Bool) : Keys :=
  fun key => left key || (right key && invokes && !guaranteed key)

def outputs (left right : Keys) (chain : Bool) : Keys :=
  fun key => left key || (chain && right key)

theorem leftRequirements (l r g : Keys) (invokes : Bool) (env : Keys)
    (h : Subset (required l r g invokes) env) : Subset l env := by
  intro key hk
  apply h key
  simp [required, hk]

theorem rightRequirements (l r g env mid : Keys)
    (h : Subset (required l r g true) env)
    (preserves : Subset env mid) (provides : Subset g mid) : Subset r mid := by
  intro key hk
  cases hg : g key with
  | true => exact provides key hg
  | false =>
    apply preserves key
    apply h key
    simp [required, hk, hg]

theorem unreachableRequirements (l r g : Keys) (key : Nat) :
    required l r g false key = l key := by
  simp [required]

theorem chainOutputSound (l r mid final : Keys)
    (left : Subset l mid) (preserves : Subset mid final) (right : Subset r final) :
    Subset (outputs l r true) final := by
  intro key hk
  cases hl : l key with
  | true => exact preserves key (left key hl)
  | false =>
    apply right key
    simpa [outputs, hl] using hk

theorem branchOutputSound (l r mid final : Keys)
    (left : Subset l mid) (preserves : Subset mid final) :
    Subset (outputs l r false) final := by
  intro key hk
  apply preserves key
  apply left key
  simpa [outputs] using hk

theorem branchDoesNotExport (l r : Keys) (key : Nat) :
    outputs l r false key = l key := by
  simp [outputs]

#print axioms leftRequirements
#print axioms rightRequirements
#print axioms unreachableRequirements
#print axioms chainOutputSound
#print axioms branchOutputSound
#print axioms branchDoesNotExport

end ScopeEffects
