#!/usr/bin/env bash
# Run from the repository root in the pinned lean-rust shell.
set -euo pipefail

root=$(git rev-parse --show-toplevel)
rel=verification/reachability
repo="$root/$rel"
out="$repo/evidence"
scratch=$(mktemp -d)
replay="$scratch/replay"
mutant="$scratch/mutant"
cleanup() {
  git -C "$root" worktree remove --force "$replay" 2>/dev/null || true
  git -C "$root" worktree remove --force "$mutant" 2>/dev/null || true
  rm -rf -- "$scratch"
}
trap cleanup EXIT
mkdir -p "$out" "$scratch/bin"

# Reuse downloaded dependencies, but force separate Cargo targets and extraction
# caches and Lean build outputs via independent clean worktrees.
git -C "$root" rev-parse HEAD > "$out/commit.txt"
nix flake metadata --json --no-write-lock-file "$LEAN_RUST_FLAKE" > "$out/nix-metadata.json"

verify_source_paths() {
  local checkout=$1 name
  for name in flow effects; do
    test "$(realpath "$checkout/$rel/src/$name.rs")" = "$checkout/src/handler/$name.rs"
  done
}

hash_sources() (
  cd "$1"
  sha256sum src/handler/{flow,effects}.rs "$rel"/{Cargo.lock,Cargo.toml,build.rs,src/lib.rs}
)

hash_outputs() (
  cd "$1"
  find lean/LeanRustGen -type f -name '*.lean' -print0 |
    LC_ALL=C sort -z | xargs -0 -r sha256sum
  sha256sum lean-rust.lock lean/lake-manifest.json
)

verify_positive() (
  cd "$1"
  prefix="$out/$2"
  export CARGO_TARGET_DIR="$scratch/target-$2"
  cargo lean-rust extract 2>&1 | tee "$prefix-extract.log"
  (cd lean && lake build LeanRustGen.Obligation.dptree_flow_verification) 2>&1 | tee "$prefix-lean-build.log"
  (cd lean && lake env lean Proofs/Reachability.lean) 2>&1 | tee "$prefix-axioms.log"
  cargo lean-rust check 2>&1 | tee "$prefix-check.log"
  python3 check_lock.py | tee "$prefix-lock-check.log"
  python3 audit_axioms.py "$prefix-axioms.log" | tee "$prefix-axiom-check.log"
  LEAN_RUST_REQUIRE=proved cargo build --locked 2>&1 | tee "$prefix-strict-build.log"
  git diff --exit-code -- Cargo.lock
  hash_outputs "$1" > "$prefix-outputs.sha256"
)

native_oracle() {
  local checkout=$1 name=$2
  rustc --edition 2024 "$checkout/$rel/differential.rs" -o "$scratch/bin/$name"
  "$scratch/bin/$name" > "$out/$name.tsv"
  test "$(wc -l < "$out/$name.tsv")" -eq 40
}

# The ordinary candidate is proven and compared before any mutation.
verify_source_paths "$root"
hash_sources "$root" > "$out/source.sha256"
verify_positive "$repo" baseline
diff -u "$repo/expected-outputs.sha256" "$out/baseline-outputs.sha256"
(
  cd "$repo/lean"
  shopt -s nullglob
  specs=(LeanRustGen/Embed/dptree_flow_verification/*/spec.lean)
  test "${#specs[@]}" -eq 1
  # Compile the exact embedded spec alone. Importing the generated package's
  # csimp/native wrappers could make this comparison call Rust on both sides.
  { cat "${specs[0]}"; printf '\n'; cat Differential.lean; } > "$scratch/RunDifferential.lean"
  lake env lean --run "$scratch/RunDifferential.lean"
) > "$out/lean.tsv"
test "$(wc -l < "$out/lean.tsv")" -eq 40
native_oracle "$root" rust
diff -u "$out/lean.tsv" "$out/rust.tsv"

# A pristine checkout must independently regenerate byte-identical evidence.
git -C "$root" worktree add --detach "$replay" HEAD
verify_source_paths "$replay"
hash_sources "$replay" > "$out/replay-source.sha256"
diff -u "$out/source.sha256" "$out/replay-source.sha256"
verify_positive "$replay/$rel" replay
diff -u "$out/baseline-outputs.sha256" "$out/replay-outputs.sha256"
native_oracle "$replay" recovered
diff -u "$out/lean.tsv" "$out/recovered.tsv"

git -C "$root" worktree add --detach "$mutant" HEAD
verify_source_paths "$mutant"
(cd "$mutant" && python3 "$rel/negative_controls.py")
native_oracle "$mutant" mutant
rc=0
diff -u "$out/lean.tsv" "$out/mutant.tsv" > "$out/mutant-differential.diff" || rc=$?
test "$rc" -eq 1
# Require both witness classes, not an arbitrary mismatch or compiler error.
grep -Fqx -- '-branch true false false true true false' "$out/mutant-differential.diff"
grep -Fqx -- '+branch true false false true false false' "$out/mutant-differential.diff"
grep -Fqx -- '-effects false true false true false' "$out/mutant-differential.diff"
grep -Fqx -- '+effects false true false true true' "$out/mutant-differential.diff"
(
  cd "$mutant/$rel"
  export CARGO_TARGET_DIR="$scratch/target-mutant"
  cargo lean-rust extract 2>&1 | tee "$out/mutant-extract.log"
  (cd lean && lake build LeanRustGen.Obligation.dptree_flow_verification) 2>&1 | tee "$out/mutant-lean-build.log"
  # This command can emit failed refinements in the lock even when it
  # exits successfully. Check the exact failed status set below.
  cargo lean-rust check > "$out/mutant-check.log" 2>&1 || cat "$out/mutant-check.log"
  python3 check_lock.py --failed branch_invokes --failed dependency_export |
    tee "$out/mutant-lock-check.log"
  cp lean-rust.lock "$out/mutant-lean-rust.lock"
  if LEAN_RUST_REQUIRE=proved cargo build --locked > "$out/mutant-strict-build.log" 2>&1; then
    echo "Strict build accepted disproved obligations" >&2
    exit 1
  fi
  grep -Ei 'branch_invokes|dependency_export|not proved|unproved|failed obligation' "$out/mutant-strict-build.log"
)
# The negative experiment never rewrites sources or the proof lock under
# review. Recheck the same reviewed checkout after the experiment.
hash_sources "$root" > "$out/restored-source.sha256"
diff -u "$out/source.sha256" "$out/restored-source.sha256"
hash_outputs "$repo" > "$out/restored-outputs.sha256"
diff -u "$out/baseline-outputs.sha256" "$out/restored-outputs.sha256"
(cd "$repo" && CARGO_TARGET_DIR="$scratch/target-baseline" LEAN_RUST_REQUIRE=proved cargo build --locked) 2>&1 | tee "$out/restored-strict-build.log"
echo "40 differential rows, two isolated negative controls, and clean proof replay passed."
