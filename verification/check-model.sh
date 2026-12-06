#!/usr/bin/env bash
# The independent model is not a refinement proof of Rust execution.
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
audit_log=$(mktemp)
trap 'rm -f -- "$audit_log"' EXIT

{
    lean --version
    lean Flow.lean
    lean MultiFlow.lean
    lean ScopeEffects.lean
} | tee "$audit_log"
python3 check_axioms.py "$audit_log"
