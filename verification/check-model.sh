#!/usr/bin/env bash
# Audit standalone models and the source-linked membership boundary.
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
audit_log=$(mktemp)
trap 'rm -f -- "$audit_log"' EXIT

{
    lean --version
    lean Flow.lean
    lean MultiFlow.lean
    lean ScopeEffects.lean
    lake env lean InterestSetProof.lean
} | tee "$audit_log"
python3 check_axioms.py "$audit_log"
python3 -B check_interest_set.py
