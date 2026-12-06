import re
import sys
from pathlib import Path

expected = {
    "dptree_flow_verification." + name + ".proof.refines"
    for name in ("chain_invokes", "chain_misses", "branch_invokes", "branch_misses",
                 "dependency_input", "dependency_export")
}
allowed = {"propext", "Classical.choice", "Quot.sound"}
observed = set()
for line in Path(sys.argv[1]).read_text().splitlines():
    match = re.fullmatch(r"'([^']+)' (?:does not depend on any axioms|depends on axioms: \[(.*?)\])", line.strip())
    if not match:
        continue
    name, raw = match.groups()
    assert name in expected and name not in observed, name
    axioms = {x.strip() for x in raw.split(",")} if raw else set()
    assert axioms <= allowed, (name, axioms)
    observed.add(name)
assert observed == expected, expected - observed
print("Kernel audit passed for all six extracted obligations")
