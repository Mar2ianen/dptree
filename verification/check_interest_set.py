"""Check the selected Rust source and two semantic negative controls."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from extract_interest_set import extract

here = Path(__file__).resolve().parent
source = here.parent / "src/handler/description/interest_set.rs"
checked = here / "InterestSetActual.lean"
proof = here / "InterestSetProof.lean"
original = source.read_bytes()
expected = checked.read_bytes()
proof_bytes = proof.read_bytes()
mutants = (
    (
        b"filtered: self.filtered.clone()",
        b"filtered: other.filtered.clone()",
        "mergeBranch",
    ),
    (
        b"observed.extend(self.filtered.intersection(&other.observed).cloned());",
        b"observed.extend(self.observed.intersection(&other.observed).cloned());",
        "mergeObserved",
    ),
)


def check(candidate):
    if extract(candidate).encode() != expected:
        raise ValueError("stale generated InterestSet membership algebra")


check(original)
with tempfile.TemporaryDirectory() as tmp:
    directory = Path(tmp)
    (directory / proof.name).write_bytes(proof_bytes)
    (directory / "lean-toolchain").write_bytes((here / "lean-toolchain").read_bytes())
    env = os.environ | {"LEAN_PATH": tmp}
    for old, new, label in mutants:
        if original.count(old) != 1:
            raise SystemExit(f"missing or ambiguous negative-control mutation: {label}")
        mutant = original.replace(old, new, 1)
        try:
            check(mutant)
        except ValueError as error:
            if str(error) != "stale generated InterestSet membership algebra":
                raise
        else:
            raise SystemExit(f"{label}: stale source was accepted")

        # The supported mutated source can be translated and its generated
        # module can be compiled. A failure of the *unchanged proof* is
        # the semantic negative, not a failure to parse/extract the Rust.
        generated = extract(mutant).encode()
        if generated.partition(b"\nnamespace")[2] == expected.partition(b"\nnamespace")[2]:
            raise SystemExit(f"{label}: mutation changed only provenance")
        (directory / checked.name).write_bytes(generated)
        subprocess.run(
            ["lean", "-o", checked.with_suffix(".olean").name, checked.name],
            cwd=tmp, env=env, check=True,
        )
        run = subprocess.run(
            ["lean", proof.name], cwd=tmp, env=env, text=True, capture_output=True,
        )
        if run.returncode == 0 or "Tactic `rfl` failed" not in run.stdout:
            print(run.stdout, run.stderr, file=sys.stderr)
            raise SystemExit(f"{label}: the unchanged semantic proof was not rejected as expected")
        print(f"{label}: stale source and fresh false proof rejected")

if source.read_bytes() != original or checked.read_bytes() != expected or proof.read_bytes() != proof_bytes:
    raise SystemExit("production source, generated positive model, or original proof was modified")
check(original)
print("InterestSet source/model replay verified")
