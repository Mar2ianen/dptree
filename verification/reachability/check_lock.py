import argparse
import re
import tomllib
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("--failed", action="append", default=[])
args = parser.parse_args()
failed = {f"crate::{name}" for name in args.failed}

lock = tomllib.loads(Path("lean-rust.lock").read_text())
expected = {f"crate::{op}_{field}" for op in ("chain", "branch") for field in ("invokes", "misses")}
expected |= {"crate::dependency_input", "crate::dependency_export"}
assert lock["aeneas"] == "c5eb4a28cef65e0aa27743105308243e535a2a2b"
assert lock["charon"] == "0.1.313"
observed = set()
for model in lock["model"]:
    name = model["rust"]
    assert name in expected and name not in observed, name
    observed.add(name)
    method = name.removeprefix("crate::").split("_")[0]
    items = model["items"]
    module, method = ("effects", "right_effects") if method == "dependency" else ("flow", method)
    assert any(module in item["rust"] and item["rust"].endswith("::" + method) for item in items), items
    assert all(re.fullmatch(r"sha256:[0-9a-f]{64}", item["hash"]) for item in items), items
    obligations = model["obligation"]
    assert len(obligations) == 1, obligations
    obligation = obligations[0]
    status = "failed" if name in failed else "proved"
    assert obligation["label"] == "refines" and obligation["status"] == status, (name, obligation)
    assert set(obligation.get("axioms", [])) <= {"propext", "Classical.choice", "Quot.sound"}, obligation
assert observed == expected, observed
assert failed <= observed, failed - observed
print(f"Verified proof statuses: {len(observed) - len(failed)} proved, {len(failed)} expected failures")
