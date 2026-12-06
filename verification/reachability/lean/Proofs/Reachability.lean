import LeanRustGen.Obligation.dptree_flow_verification

open Aeneas Aeneas.Std Result

namespace dptree_flow_verification

unseal Result in
theorem chain_invokes.proof.refines : chain_invokes.obligation.refines := by
  intro li lm ri rm
  cases li <;> cases lm <;> cases ri <;> cases rm <;> rfl

unseal Result in
theorem chain_misses.proof.refines : chain_misses.obligation.refines := by
  intro li lm ri rm
  cases li <;> cases lm <;> cases ri <;> cases rm <;> rfl

unseal Result in
theorem branch_invokes.proof.refines : branch_invokes.obligation.refines := by
  intro li lm ri rm
  cases li <;> cases lm <;> cases ri <;> cases rm <;> rfl

unseal Result in
theorem branch_misses.proof.refines : branch_misses.obligation.refines := by
  intro li lm ri rm
  cases li <;> cases lm <;> cases ri <;> cases rm <;> rfl

#print axioms chain_invokes.proof.refines
#print axioms chain_misses.proof.refines
#print axioms branch_invokes.proof.refines
#print axioms branch_misses.proof.refines

end dptree_flow_verification
