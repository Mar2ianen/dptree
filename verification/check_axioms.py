"""Fail closed if any expected theorem's kernel axiom audit is missing."""
import re
import sys
from pathlib import Path

allowed = {"propext", "Classical.choice", "Quot.sound"}
expected = {
    "noMissing",
    "branchRollback",
    "MultiFlow.noMissing",
    "MultiFlow.branchRollback",
    "MultiFlow.bindPreservesOther",
    "MultiFlow.bindProvides",
    "ScopeEffects.leftRequirements",
    "ScopeEffects.rightRequirements",
    "ScopeEffects.unreachableRequirements",
    "ScopeEffects.chainOutputSound",
    "ScopeEffects.branchOutputSound",
    "ScopeEffects.branchDoesNotExport",
    "InterestSetProof.chainExact",
    "InterestSetProof.branchExact",
    "InterestSetProof.chainSoundKinds",
    "InterestSetProof.branchSoundKinds",
    "InterestSetProof.skippedRightSound",
    "InterestSetProof.chainIdentity",
    "InterestSetProof.chainAssoc",
    "InterestSetProof.branchRightIdentity",
    "InterestSetProof.branchChainTransfer",
    "InterestSetProof.branchNotLeftIdentity",
    "InterestSetProof.branchNotAssoc",
    "InterestSetProof.compositionMonotone",
    "InterestSetProof.branchDependsOnReturn",
    "InterestSetProof.primitiveSound",
}
observed = set()
for line in Path(sys.argv[1]).read_text().splitlines():
    match = re.fullmatch(r"'([^']+)' (?:does not depend on any axioms|depends on axioms: \[(.*?)\])", line.strip())
    if not match:
        continue
    name, raw = match.groups()
    if name not in expected or name in observed:
        raise SystemExit(f"Unexpected or duplicate theorem: {name}")
    axioms = {item.strip() for item in raw.split(",")} if raw else set()
    if axioms - allowed:
        raise SystemExit(f"Unapproved axioms in {name}: {axioms - allowed}")
    observed.add(name)
if observed != expected:
    raise SystemExit(f"Missing kernel audit results: {expected - observed}")
print(f"Audited {len(observed)} theorem declarations")
