-- Execute the same specification used by the kernel proofs, not a second
-- fixture or an evaluation of the extracted Rust translations.
def main : IO Unit := do
  let bits := [false, true]
  for branch in bits do
    let op := if branch then "branch" else "chain"
    let invokes := if branch then spec.branchInvokes else spec.chainInvokes
    let misses := if branch then spec.branchMisses else spec.chainMisses
    for li in bits do
      for lm in bits do
        for ri in bits do
          for rm in bits do
            IO.println s!"{op} {li} {lm} {ri} {rm} {invokes li lm ri rm} {misses li lm ri rm}"
  for chain in bits do
    for invokes in bits do
      for supplied in bits do
        let input := spec.dependencyInput chain invokes supplied
        let output := spec.dependencyExport chain invokes supplied
        IO.println s!"effects {chain} {invokes} {supplied} {input} {output}"
