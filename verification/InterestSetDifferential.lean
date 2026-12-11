import InterestSetProof

open InterestSetActual InterestSetProof

private def states : List Member := [⟨false, false⟩, ⟨false, true⟩, ⟨true, false⟩, ⟨true, true⟩]

private def bits (s : Member) : Nat :=
  (if s.observed then 2 else 0) + (if s.filtered then 1 else 0)

def main : IO Unit := do
  for (label, run) in [("chain", runChain), ("branch", runBranch)] do
    for a in states do
      for b in states do
        IO.println s!"{label} {bits a} {bits b} {bits (observeComposition run a b)}"
