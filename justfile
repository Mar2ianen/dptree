default:
    @just --list

test:
    cargo test --all-targets
    cargo test --doc

properties:
    cargo test --test semantic_properties --test di_contract --test di_state_machine --test interest_set --test signature_properties --test mutation_contract --test signature_fuzz_properties --test reachability --test injectable_contract --test binary_properties --test case_hygiene --test type_identity --test poll_context

compat:
    cargo test --manifest-path compat/Cargo.toml

red:
    cargo test --test signature_regressions

fuzz seconds="60":
    cargo +nightly fuzz run semantic -- -max_total_time={{seconds}} -max_len=97
    cargo +nightly fuzz run signature -- -max_total_time={{seconds}} -max_len=96
    cargo +nightly fuzz run binary -- -max_total_time={{seconds}} -max_len=129

# Full unit/integration campaign; fail if baseline or score gate fails.
# 80% is a provisional floor, not a substitute for reviewing every survivor.
mutation:
    cargo fetch
    cargo gamma run --no-config -p dptree --test-package dptree --whole-test-binaries --jobs 2 --minimum-test-timeout 60 --min-score 80

lean:
    cd verification && lean Flow.lean && lean MultiFlow.lean

check: test compat lean

metrics iterations="10000":
    cargo run --release --example dispatch_metrics -- {{iterations}}

# Opt-in compatibility check; not part of the default verification gate.
wasm-check:
    cargo check --lib --target wasm32-unknown-unknown

msrv:
    cargo +1.85.0 test --manifest-path compat/edition2015/Cargo.toml
