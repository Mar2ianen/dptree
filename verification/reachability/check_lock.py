import tomllib
from pathlib import Path

lock = tomllib.loads(Path("lean-rust.lock").read_text())
expected = {f"crate::{op}_{field}" for op in ("chain", "branch") for field in ("invokes", "misses")}
observed = set()
for model in lock["model"]:
    name = model["rust"]
    assert name in expected and name not in observed, name
    observed.add(name)
    method = name.removeprefix("crate::").split("_")[0]
    items = model["items"]
    assert any("flow" in item["rust"] and item["rust"].endswith("::" + method) for item in items), items
    assert all(item["hash"].startswith("sha256:") for item in items), items
    obligations = model["obligation"]
    assert len(obligations) == 1, obligations
    obligation = obligations[0]
    assert obligation["label"] == "refines" and obligation["status"] == "proved", obligation
    assert set(obligation.get("axioms", [])) <= {"propext", "Classical.choice", "Quot.sound"}, obligation
assert observed == expected, observed
print("Four source-linked reachability obligations proved")
