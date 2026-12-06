default:
    @just --list

test:
    cargo test --all-targets
    cargo test --doc

properties:
    cargo test --test semantic_properties --test di_contract

red:
    cargo test --test signature_regressions

fuzz seconds="60":
    cargo +nightly fuzz run semantic -- -max_total_time={{seconds}} -max_len=97

# Run only after the selected baseline tests pass. No suppression of survivors.
mutation:
    cargo fetch
    cargo gamma run --no-config -p dptree --test-package dptree --whole-test-binaries --jobs 2 --minimum-test-timeout 60

lean:
    cd verification && lean Flow.lean

check: test lean
