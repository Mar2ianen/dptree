import InterestSetActual

set_option warningAsError true

namespace InterestSetProof

open InterestSetActual

/-- A per-kind witness from executing a stage with its actual continuation.
Effects of the stage and nested stages are counted separately; invocation
and the result returned by the stage need not coincide. -/
structure Outcome where
  observed : Bool
  invoked : Bool
  returnedContinue : Bool
  deriving DecidableEq, Repr

def invokes (x : Outcome) : Bool := x.invoked

def runChain (left right : Outcome) : Outcome :=
  if left.invoked then
    ⟨left.observed || right.observed, right.invoked, left.returnedContinue⟩
  else left

/-- Branch fallback depends on the right result, not on whether it
invoked its inert continuation. The whole route returns the left stage's
actual result (which can depend on the nested continuation). -/
def runBranch (left right : Outcome) : Outcome :=
  if left.invoked then
    ⟨left.observed || right.observed, right.returnedContinue, left.returnedContinue⟩
  else left

def fits (s : Member) (x : Outcome) : Bool :=
  (!x.observed || s.observed) && (!invokes x || s.filtered)

def outcomes : List Outcome :=
  [⟨false, false, false⟩, ⟨false, false, true⟩, ⟨false, true, false⟩, ⟨false, true, true⟩,
   ⟨true, false, false⟩, ⟨true, false, true⟩, ⟨true, true, false⟩, ⟨true, true, true⟩]

/-- The input summaries bound behaviors but do not rule out decline or
termination. Compute the exact abstraction over the behaviors they allow. -/
def observeComposition (run : Outcome → Outcome → Outcome) (a b : Member) : Member :=
  let results := (outcomes.filter (fits a)).flatMap fun l =>
    (outcomes.filter (fits b)).map (run l)
  ⟨results.any Outcome.observed, results.any invokes⟩

theorem chainExact (a b : Member) :
    mergeChain a b = observeComposition runChain a b := by
  rcases a with ⟨ao, af⟩
  rcases b with ⟨bo, bf⟩
  cases ao <;> cases af <;> cases bo <;> cases bf <;> rfl

theorem branchExact (a b : Member) :
    mergeBranch a b = observeComposition runBranch a b := by
  rcases a with ⟨ao, af⟩
  rcases b with ⟨bo, bf⟩
  cases ao <;> cases af <;> cases bo <;> cases bf <;> rfl

private theorem everyOutcome (x : Outcome) : x ∈ outcomes := by
  rcases x with ⟨o, i, r⟩
  cases o <;> cases i <;> cases r <;> decide

private theorem compositionSound (a b : Member) (l r : Outcome)
    (run : Outcome → Outcome → Outcome)
    (hl : fits a l = true) (hr : fits b r = true) :
    fits (observeComposition run a b) (run l r) = true := by
  let results := (outcomes.filter (fits a)).flatMap fun x =>
    (outcomes.filter (fits b)).map (run x)
  have hm : run l r ∈ results := by
    apply List.mem_flatMap.mpr
    refine ⟨l, List.mem_filter.mpr ⟨everyOutcome l, hl⟩, ?_⟩
    exact List.mem_map.mpr ⟨r, List.mem_filter.mpr ⟨everyOutcome r, hr⟩, rfl⟩
  have observe (h : (run l r).observed = true) :
      results.any Outcome.observed = true :=
    List.any_eq_true.mpr ⟨run l r, hm, h⟩
  have pass (h : invokes (run l r) = true) : results.any invokes = true :=
    List.any_eq_true.mpr ⟨run l r, hm, h⟩
  change (!(run l r).observed || results.any Outcome.observed) &&
    (!invokes (run l r) || results.any invokes) = true
  apply Bool.and_eq_true_iff.mpr
  constructor
  · cases h : (run l r).observed <;> simp [h, observe]
  · cases h : invokes (run l r) <;> simp [h, pass]

/-- For any kind domain (no enumeration or finite-domain assumption), both
composition rules cover every applicable pair of concrete outcome witnesses. -/
theorem chainSoundKinds {K : Type u} (a b : K → Member) (l r : K → Outcome)
    (hl : ∀ k, fits (a k) (l k) = true) (hr : ∀ k, fits (b k) (r k) = true) :
    ∀ k, fits (mergeChain (a k) (b k)) (runChain (l k) (r k)) = true := by
  intro k
  rw [chainExact]
  exact compositionSound _ _ _ _ _ (hl k) (hr k)

theorem branchSoundKinds {K : Type u} (a b : K → Member) (l r : K → Outcome)
    (hl : ∀ k, fits (a k) (l k) = true) (hr : ∀ k, fits (b k) (r k) = true) :
    ∀ k, fits (mergeBranch (a k) (b k)) (runBranch (l k) (r k)) = true := by
  intro k
  rw [branchExact]
  exact compositionSound _ _ _ _ _ (hl k) (hr k)

/-- When the left never invokes the continuation there need not even be
an outcome witness for the right. -/
theorem skippedRightSound (a b : Member) (x : Outcome)
    (h : fits a x = true) (skip : invokes x = false) :
    fits (mergeChain a b) x = true ∧ fits (mergeBranch a b) x = true := by
  rcases a with ⟨ao, af⟩
  rcases b with ⟨bo, bf⟩
  rcases x with ⟨xo, xi, xr⟩
  cases ao <;> cases af <;> cases bo <;> cases bf <;> cases xo <;> cases xi <;> cases xr <;>
    simp_all [fits, invokes, mergeChain, mergeBranch, mergeObserved]

theorem chainIdentity (a : Member) : mergeChain entry a = a ∧ mergeChain a entry = a := by
  rcases a with ⟨ao, af⟩
  cases ao <;> cases af <;> exact ⟨rfl, rfl⟩

theorem chainAssoc (a b c : Member) :
    mergeChain (mergeChain a b) c = mergeChain a (mergeChain b c) := by
  rcases a with ⟨ao, af⟩
  rcases b with ⟨bo, bf⟩
  rcases c with ⟨co, cf⟩
  cases ao <;> cases af <;> cases bo <;> cases bf <;> cases co <;> cases cf <;> rfl

theorem branchRightIdentity (a : Member) : mergeBranch a entry = a := by
  rcases a with ⟨ao, af⟩
  cases ao <;> cases af <;> rfl

theorem branchChainTransfer (a b c : Member) :
    mergeChain a (mergeBranch b c) = mergeBranch (mergeChain a b) c := by
  rcases a with ⟨ao, af⟩
  rcases b with ⟨bo, bf⟩
  rcases c with ⟨co, cf⟩
  cases ao <;> cases af <;> cases bo <;> cases bf <;> cases co <;> cases cf <;> rfl

theorem branchNotLeftIdentity :
    mergeBranch entry (newFilter false) ≠ newFilter false := by decide

theorem branchNotAssoc :
    mergeBranch (mergeBranch entry (newFilter false)) endpoint ≠
      mergeBranch entry (mergeBranch (newFilter false) endpoint) := by decide

def subset (a b : Member) : Prop :=
  (a.observed = true → b.observed = true) ∧ (a.filtered = true → b.filtered = true)

set_option maxHeartbeats 800000 in
theorem compositionMonotone (a b a' b' : Member)
    (ha : subset a a') (hb : subset b b') :
    subset (mergeChain a b) (mergeChain a' b') ∧
    subset (mergeBranch a b) (mergeBranch a' b') := by
  rcases a with ⟨ao, af⟩
  rcases b with ⟨bo, bf⟩
  rcases a' with ⟨ao', af'⟩
  rcases b' with ⟨bo', bf'⟩
  cases ao <;> cases af <;> cases bo <;> cases bf <;>
    cases ao' <;> cases af' <;> cases bo' <;> cases bf' <;>
    simp_all [subset, mergeChain, mergeBranch, mergeObserved]

theorem branchDependsOnReturn :
    invokes (runBranch ⟨false, true, true⟩ ⟨false, false, true⟩) = true ∧
    invokes (runBranch ⟨false, true, false⟩ ⟨false, true, false⟩) = false :=
  ⟨rfl, rfl⟩

/-- The entry, a pure filter, and a terminating endpoint satisfy their
primitive contracts; the unknown callback covers every witness. -/
theorem primitiveSound (pass o returns : Bool) (x : Outcome) :
    fits entry ⟨false, true, returns⟩ = true ∧
    fits (newFilter pass) ⟨false, pass, if pass then returns else true⟩ = true ∧
    fits endpoint ⟨o, false, false⟩ = true ∧ fits userDefined x = true := by
  rcases x with ⟨xo, xi, xr⟩
  cases pass <;> cases o <;> cases returns <;> cases xo <;> cases xi <;> cases xr <;> decide

#print axioms chainExact
#print axioms branchExact
#print axioms chainSoundKinds
#print axioms branchSoundKinds
#print axioms skippedRightSound
#print axioms chainIdentity
#print axioms chainAssoc
#print axioms branchRightIdentity
#print axioms branchChainTransfer
#print axioms branchNotLeftIdentity
#print axioms branchNotAssoc
#print axioms compositionMonotone
#print axioms branchDependsOnReturn
#print axioms primitiveSound

end InterestSetProof
