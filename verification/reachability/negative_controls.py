import re

from pathlib import Path

# Mutate the actual production paths only in a disposable checkout. A
# transparent reference table or a deliberately false theorem can make a
# verifier fail without demonstrating linkage to the deployed transition.
mutations = {
    "src/handler/flow.rs": (
        "invokes: self.invokes && (next.invokes || next.misses),",
        "invokes: self.invokes && next.invokes,",
    ),
    "src/handler/effects.rs": (
        "export_outputs: matches!(self, Self::Chain),",
        "export_outputs: matches!(self, Self::Chain | Self::Branch),",
    ),
}
for filename, (original, mutated) in mutations.items():
    path = Path(filename)
    content = path.read_text()
    if content.count(original) != 1:
        raise SystemExit(f"stale semantic mutation: {filename}")
    path.write_text(content.replace(original, mutated))

# cargo-lean-rust 0.5.0 excludes a whole failed Lean module, not just its
# failing theorem. Isolate the unchanged proofs by module in this disposable
# checkout so a genuine failure does not mark its four neighbors failed too.

proof = Path("verification/reachability/lean/Proofs/Reachability.lean")
original = proof.read_text()
header, content = original.split("\nnamespace dptree_flow_verification\n", 1)
proofs, _audit = content.split("\n#print axioms ", 1)
expected = {
    "chain_invokes", "chain_misses", "branch_invokes", "branch_misses",
    "dependency_input", "dependency_export",
}
blocks = [block for block in proofs.strip().split("\n\n") if block]
observed = set()
for block in blocks:
    match = re.match(r"unseal Result in\ntheorem (\w+)\.proof\.refines ", block)
    if not match or match[1] not in expected - observed:
        raise SystemExit(f"stale proof split: {block}")
    name = match[1]
    observed.add(name)
    module = proof.with_name(f"Negative_{name}.lean")
    if module.exists():
        raise SystemExit(f"negative proof module already exists: {module}")
    module.write_text(f"{header}\nnamespace dptree_flow_verification\n\n"
                      f"{block}\n\nend dptree_flow_verification\n")
if observed != expected:
    raise SystemExit(f"missing proof blocks: {expected - observed}")
proof.unlink()
