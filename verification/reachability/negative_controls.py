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
