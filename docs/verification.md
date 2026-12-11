# Verification contract

Baseline: `004c5e0724d6fc81d966276c593c2f0dcefcad17`. The initial red-test slice was followed by the signature correction candidate. Do not merge until the exact candidate satisfies all required gates.

## Observable contract
- A chain invokes its continuation only on the matching path; a branch that returns Continue falls through. A Break terminates the route, including an error result.
- Built-in projections introduce scoped bindings. On Continue the exact previous values are restored, not merely the set of types. External side effects are not rolled back.
- On a path accepted by the dependency analyzer, every reachable built-in handler must have its required inputs, assuming custom handlers honor their declared contracts.
- A terminal route must not be reported as capable of invoking an unreachable outer continuation.

## Evidence layers
- Keep the existing native tests; add tests asserting values, flow and side effects rather than DependencyMap's key-only equality.
- `semantic_properties` shares a small independent interpreter with the fuzz target. It covers nested branch rollback, same-type shadowing, guards, endpoints, and trace order. One injected value type in the flow oracle, bounded depth 4, up to 96 bytes. Separate 4,096-case state-machine tests exercise three distinct type slots, replacement, removal, merge and cloned snapshots. InterestSet tests compare 4,096 generated route combinations against dispatch and independently exercise the per-kind merge algebra. It is not complete API coverage. The separate compat workspace runs both the local and exact published 0.5.1 crate on the same generated programs and compares their observed flow, values and trace.
- `signature_regressions` is intentionally red until the signature bug is fixed; a failing test is not ignored or inverted.
- Gamma from microsoft/ox-tools tests sensitivity of the suite. A failing unmutated baseline blocks the campaign. The initial Gamma pilot selects semantic_* tests, separately from intentionally failing signature regressions; its provisional minimum assertion-killed score is 80%. The full-suite mutation campaign is now enabled. Do not equate timeouts, unviable or uncovered mutants with kills. Review survivor reports; no blanket suppressions.
- `verification/Flow.lean` is an independent one-slot specification with a soundness proof and a branch rollback lemma. MultiFlow extends this specification to arbitrary type keys and includes non-clobbering and binding lemmas. It is NOT production-linked proof evidence. The proof must be checked by Lean; kernel axiom output must be audited. No sorry/admit or new axioms.

## Required before semantic production changes are mergeable
1. Establish exact-source provenance using the pinned Aeneas/lean-rust workflow from teloxide-fork (do not duplicate a production helper in a test-only verification crate). Extract the pure signature algebra and prove refinement against independent scope-aware semantics. If extraction is blocked, report the unsupported feature and maintain explicit proof boundaries.
2. Refine the arbitrary-type-set model to explicitly distinguish continuation vs returned environment effects, reachability, custom-handler contracts and InterestSet. Prove soundness and composition laws. Run clean extraction, strict proved build, kernel axiom audit, source/obligation hashes, negative gates and executable Lean differential.
3. Differential test public dptree API against pinned upstream 0.5.1. Separate intentional bug fixes from compatibility behavior; exercise cancellation, error paths, multi-type and duplicate bindings, descriptions, sync/async. WASM is outside the required CI matrix; retain existing target-dependent execution bounds and avoid unnecessary compatibility breaks.
4. Commit lockfiles for reproducible CI/tool dependencies, pin toolchains and actions, preserve minimized seeds and mutation results. Expand property/fuzz workloads and investigate surviving mutations.
5. Benchmark Arc/DI/continuation allocations separately under realistic concurrency; no ownership changes without semantic evidence.

Reference: [teloxide verification policy](https://github.com/Mar2ianen/teloxide-fork/blob/next/docs/development/verification.md), [Gamma pilot](https://github.com/Mar2ianen/teloxide-fork/blob/next/.github/workflows/mutation-gamma.yml), [Ox tools](https://github.com/microsoft/ox-tools).

Initial status: test/fuzz/Lean/Gamma execution NOT RUN when authored (no local toolchain). Source-linked proof, complete differential coverage, lockfile and mutation review remain BLOCKED/OPEN. Do not treat this document or abstract theorem as a certification of Rust.

## Signature correction candidate

The public signature layout is unchanged. The internal `may_skip` bit distinguishes a path returning Continue without calling the outer continuation from a path invoking it. Branches do not export local projections; conditional outputs do not discharge requirements. Dead branches remain constructible, but their unreachable inputs are not required. Custom `from_fn` handlers are conservatively assumed able to decline; they must preserve incoming type bindings on continuation/Continue. The pure built-in algebra is the proof boundary; arbitrary custom closures cannot be certified by their declarations alone. Source-linked extraction and refinement are still required before merge. Added generated scope-analysis properties and custom-handler/terminal fallback regression tests.

## Mutation follow-up

Initial selected-test campaign on `d305abb`: 33 killed / 57 survived / 90 total (36.7%). Added direct contracts for type-set equality, diagnostic contents, type hashing, signature obligations, InterestSet equality, successful filter/fallible projections and rollback. Removed the `semantic_` filter from the Gamma command: run the complete discovered unit/integration suite, retaining the 80% floor. Upload reports even on failure. Do not count unviable or equivalent mutants as assertion kills; classify and justify individually.

The second fuzz target `signature` shares a multi-type scope oracle with a dedicated property suite (8,192 generated programs and 32,768 short programs). It checks exact inferred requirements, all four initial type subsets accepted by the analyzer, dispatch outcomes and restored type bindings. Invalid inputs are inspected through signatures, not intentional caught panics in libFuzzer. Its bounded grammar includes branches, guards, scoped projections and guarded endpoints; unconditional terminal branches are covered by separate reachability tests.

## Reachability and sanitizer follow-up

Added exhaustive trees up to four leaves with all independent guard assignments, using concrete evaluation rather than signature algebra. Fuzz run `47677425431` hit the 2 GiB RSS ceiling at ~160k iterations; live heap was ~26 MB. This is not sufficient to diagnose a library leak or dismiss the OOM. Preserve and replay the recorded bytes `e3 a2 ff ff`; test 10,000 repeated evaluations in Rust and ASan. CI fuzzing uses four independent 30-second processes per target, preserving corpus within each job and keeping RSS/leak/error checks enabled. The unsegmented long-run RSS behavior remains an open investigation; `just fuzz` still supports a long soak.

Gamma full-suite run `47677603883` on `b1d2b4c`: 111 killed / 11 survived / 122 total (91.0%); zero timeout/OOM/uncovered. Remaining equivalent candidates include `Self::default()` vs `Default::default()` in DependencyMap::new and dropping `can_continue` from a chain expression evaluated only for constructible chains. These are not suppressed. Added targeted entry/fallible reachability tests and a more precise debug assertion. Standalone Lean model CI now uses the pinned official Lean Action and existing Lean toolchain, rather than provisioning a full extraction environment for a core-only specification; kernel axiom inventory fails closed. Source-linked extraction remains a separate required gate, not implied by this standalone check.

## Native-first verification and follow-up

WASM is excluded from required CI. Existing target-dependent callback and future bounds are retained; native execution still requires Send/Sync. Compatibility is best-effort, and changes should not deliberately break it without a substantive reason. Active support and dedicated CI require both actual downstream WASM consumers and a maintainer responsible for WASM compatibility, tests and regressions (see [platform support](../README.md#platform-support)). Use `just wasm-check` for an opt-in library compilation check (requires the wasm32-unknown-unknown target). The root Lean module imports both standalone models so leanchecker checks the complete package. RSS replay writes exact bytes (not escaped text). `injectable_contract` checks arities 0–12, exact argument values and signature type sets, duplicate-type clone semantics, and concurrent dispatch isolation. These tests are not a source-linked proof.

## Runtime refactor and measurement

The signature algebra, diagnostics, runtime and tests now have distinct modules. All built-in projections share one scoped rollback implementation; it intentionally retains the original full environment even if a custom continuation changes unrelated bindings. Built-in `Injectable::invoke` avoids constructing a bound Arc for each invocation, while the default supports existing custom injectors. Source-linked extraction is not yet complete. The dispatch metrics workflow compares the same example against the exact pre-refactor semantic baseline `a84f6d5` using release builds and preserving common dependency versions from the baseline lockfile. It records five samples, allocations/reallocations, requested bytes, peak additional live requested bytes and retained requested bytes. Timing includes instrumentation and input cloning; it is not an RSS measurement or a production latency guarantee. No timing threshold is set on shared runners. Persistent path-copy maps require separate evidence.

## Copy-on-write and CPS follow-up

DependencyMap uses a lazily allocated, copy-on-write binding table. Clones have independent logical bindings and retain shared values, but exact Arc strong counts are not an API guarantee. Removing a missing key does not copy a shared table. A shared table is copied on mutation; this is not a persistent path-copy tree. The new tests cover pointer identity, destructor lifetime, shared donor merges, rollback of unrelated custom continuation mutations, and cancellation of pending outer continuations. Built-in chain nodes pass an already erased continuation directly, entry no longer boxes an already boxed future, and dispatch borrows its Handler instead of cloning it.

The measured COW comparison is run 47684260102 on 35fa693: endpoint with 17 bindings 1848 -> 56 allocated bytes per dispatch, 6 -> 2 allocation calls; 32 rejected branches 17512 -> 11080 bytes. Native, property and signature regression jobs passed on that commit. These measurements do not certify new commits or solve long-run ASan RSS behavior.

The runtime uses only std. MaybeSend/MaybeSync preserve the original target-dependent contracts. Panic diagnostics are plain text; the previous terminal color dependency is removed. Source-linked extraction/refinement and exact-head mutation/fuzz evidence are mandatory before merge.

## Primitive cleanup

PrimitiveKind centralizes obligations, guaranteed outputs and the two independent reachability properties. Guard decisions are explicit (Pass, Miss, Stop), and are consumed before awaiting the continuation so non-Send output types remain supported. ProjectionKind distinguishes required and optional projections. DI merging distinguishes empty, identical shared, and distinct tables; one downcast helper enforces the TypeId invariant. InterestSet uses one observed-set composition rule, and its filter description contract explicitly includes error and external-effect observability. Diagnostic text and source locations remain covered by regression tests. No new proof claim: Aeneas source linkage is still open.

## Library MSRV and downstream macro compatibility

The normal library declares Rust 1.85 (edition 2024). An isolated edition-2015
consumer tests the library on 1.85.0 without resolving the development-only
test and fuzz dependency graph. This does not promise that all verification
tools run on the library MSRV. The case macro resolves its core paths through
a hidden re-export in the defining crate, not the consumer's extern prelude.

Built-in injection borrows the stored value directly before cloning it;
the public owning get/try_get API is unchanged. Shared donor merges clone
individual bindings into the destination, without a temporary donor map.

## Source-linked reachability pilot (not yet accepted)

The isolated verification crate links the production flow.rs via a Git symlink. Four obligations cover both observable reachability bits of chain and branch for every Boolean input. Aeneas/Charon and Lean are pinned to the same toolchain as the teloxide verification workflow; no runtime dependency is introduced. CI must check the actual extracted model and require proved status, and upload the generated artifacts. First-run outputs and proof status are not yet checked in; do not treat the pilot as a reproducible formal gate until extraction, lock, clean-checkout replay, negative gates and axiom audit have been reviewed. The proof does not cover dependency set operations, custom handlers, or asynchronous execution. Native exhaustive tests cover all 16 abstract state pairs and all 64 chain triples.

## Fixed-input RSS diagnosis and toolchain reproducibility

The RSS investigation runs the same prior RSS-limit bytes and a 96-operation projection/read input for 20,000 iterations under a native release allocator and two ASan quarantine configurations. It records process peak RSS and the native RSS series. The reduced-quarantine run is diagnostic only; default ASan/LSan and the original fuzz gates remain unchanged. No leak diagnosis follows solely from peak RSS. The stable and nightly versions in native, mutation, fuzz and metrics CI are pinned to 1.100.1 and nightly-2026-12-06 respectively, based on the successful 3f88de3 runs. Dependency lockfile reproducibility is not yet complete.


## Upstream issue audit

All 11 issue records in teloxide/dptree (open and closed) were read, including
their discussion. This inventory is not a claim that every requested API is
implemented.

| Issue | Disposition |
| --- | --- |
| [#27](https://github.com/teloxide/dptree/issues/27) | Reproducer in the thread is an exact-type mismatch (Arc of concrete vs trait object); add a direct regression and distinguish equal diagnostic names with unequal TypeIds. Original larger reproducer unavailable as a self-contained fixture. |
| [#35](https://github.com/teloxide/dptree/issues/35) | Type identity by `TypeId` consistently in composition, availability checks, equality, ordering, and hashing; the label is purely presentational and diagnostics sort by label at print time (fork issue #7, resolved in 0.6.0-rc.2). |
| [#34](https://github.com/teloxide/dptree/issues/34) | Moved to teloxide #1335; belongs to webhook router API, not dptree. |
| [#32](https://github.com/teloxide/dptree/issues/32) | Fallible filter before command handling is supported by try_filter_async. |
| [#30](https://github.com/teloxide/dptree/issues/30) | Reporter resolved async Send issue in their own locking code. |
| [#26](https://github.com/teloxide/dptree/issues/26) | Fallible filters/projections implemented; error is terminal Break and tested. |
| [#25](https://github.com/teloxide/dptree/issues/25) | CPS semantics: returning Continue differs from invoking the continuation; documented and tested. |
| [#24](https://github.com/teloxide/dptree/issues/24) | Full compile-time no-panic guarantee not part of dynamic DI contract. Startup validation for built-ins is the relevant invariant, conditional on truthful custom handlers. |
| [#22](https://github.com/teloxide/dptree/issues/22) | Historical Rust nightly regression; stable/MSRV CI covers current builds. |
| [#18](https://github.com/teloxide/dptree/issues/18) | Tuple-like macro documentation corrected upstream. |
| [#9](https://github.com/teloxide/dptree/issues/9) | Requested destructive environment replacement, closed as inactive; not implemented. It needs a separately designed removal-effect signature rather than weakening the current preservation invariant. |

## Tracing boundary and upstream issue #27

The public PollContext hook is limited to entering an RAII context around each poll and destruction of the wrapped future. The engine retains ownership of the continuation and the result; unlike an unconstrained future transformer, a hook cannot suppress invocation or substitute the returned ControlFlow. Factory obligations are prefixed to the original signature, both reachability bits are preserved, and arbitrary observable factory effects use a conservative description. Tests cover missing dependencies, projection/entry, terminal vs declining flow, interests, and cancellation. This is not a proof of arbitrary user-defined context behavior; source-linked refinement remains open.

Fixed-input RSS experiment on 141c967 (run 47688027900): prior input default ASan peak 404244 KiB, reduced quarantine 82144 KiB, native final VmRSS 2340 KiB; deep projections default 450960 KiB, reduced 82228 KiB, native final 2608 KiB. Both native runs plateaued. The evidence supports ASan quarantine as a major contributor, not a proof of leak freedom for all inputs. Default ASan and leak checks are retained.

## Committed dependency resolutions

Root, compatibility, edition-2015 MSRV consumer, and fuzz lockfiles were generated by Rust 1.100.1 in the successful lock capture job 146206482512 (run 47688853758) and committed byte-for-byte. Native and compatibility tests run --locked. Fuzz and mutation jobs fetch locked graphs and reject changes to the lockfiles. The benchmark begins from the committed candidate lock and resolves only additional baseline requirements in the historical checkout. This does not yet include the separate Aeneas verification crate's generated lock or transitive Nix inputs; those are part of the unfinished formal replay gate.

## Source-linked effect policy and first extraction result

The first pilot run 47687911450 successfully extracted Reachability::chain/branch from the production symlink. It failed after extraction because lean! generates snake_case Rust names for camelCase Lean definitions. The model references are corrected. The shared production Effects::compose adapter now uses the pure effects.rs policy for right-input inclusion and output export; two additional source-linked obligations and eight finite policy cases cover both decisions. ScopeEffects.lean independently proves arbitrary-key input availability and chain/branch output soundness under preservation and declared-guarantee assumptions. BTreeMap operations, TypeId equality, adapter/source-location mapping and arbitrary callbacks remain explicit boundaries tested in Rust, not silently included in the extraction claim. The formal Cargo graph is seeded from teloxide's reviewed UTF-16 lock at 360c12d with the root package name replaced (same exact dependencies), then checked with --locked. The six generated obligation statuses and kernel axiom audit must pass; generated artifacts and strict clean replay still need confirmation.

## PollContext unwind boundary

Review 6212703834 identified a double panic when context entry failed during poll and Scoped::drop called enter again. Normal cancellation retains context-scoped destruction, but unwind destruction deliberately skips re-entry. Ready destruction uses the active poll guard and avoids an extra entry. Subprocess tests distinguish recoverable panic propagation from process abort; a nested Ready trace checks enter/exit order. User guard destructors must not panic; arbitrary destructor panics during unwind remain subject to normal Rust semantics.

## Review 6212739933 follow-up

The source-linked run 47689946406 extracted all six functions, but every refinement was marked failed. Downloaded the exact generated models/obligations and inspected them: the declared obligation names and argument types match the proofs; the generated code has no external function or type references. Removed the two absent External library targets from this pilot's Lake configuration. The proof scripts explicitly unfold the generated wrapper, production method and independent specification before exhaustive Boolean elimination, as in the teloxide proof style. This is a candidate correction, not a confirmed proof. CI now runs the generated-obligation build, direct proof compilation, lock status check, axiom audit and strict build independently with recorded diagnostics; any failure fails the job. No proof status or axiom gate is waived. Subprocess panic regression now also covers cancellation-time enter failure and unrelated unwinding, with exact callback and destructor counts.

## Tagged integration

The typed-role branch integrates the engine at `85c213de9e723b67b3b22ea3d56a81db89d40ce1` and the original Tagged implementation at `c5bb2043335abc305b680ab5bc8359d22c30e5e9`, preserving both histories. The temporary overlay, historical Git-object lookup and temporary unexpected_cfgs allowance are retired in this integrated tree. Native CI executes default and all-feature suites, the dedicated tagged_scope regressions and both configurations of the isolated edition-2015 MSRV consumer. The actual combined commit must pass CI; historical overlay evidence is not a substitute.

## Source-linked pilot result

Run [47693902214](https://github.com/Mar2ianen/dptree/actions/runs/47693902214) on the engine commit `85c213de9e723b67b3b22ea3d56a81db89d40ce1` proved all six source-linked refinement obligations (dependency input/export, chain invokes/misses, branch invokes/misses). The kernel audit reported only Classical.choice, Quot.sound and propext, and the strict build passed. This is historical evidence for that engine commit, not a proof of the entire async dispatcher, TypeId/BTreeMap adapter or arbitrary callbacks, and not a substitute for the formal gate on the integrated candidate.

## Exact-candidate replay and executable differential

The reachability CI job runs the independent Lean specification and a native
Rust executable over all 40 rows (16 for chain, 16 for branch, eight for
right-hand dependency policy). The Rust executable and extraction crate
both point to the source used by the dispatcher. The comparison covers the
finite pure rules, not the async dispatcher, TypeId collections, or stack
limits. The job hashes sources, generated Lean, and lockfiles and repeats
extraction, proof checking, axiom audit and the strict build in a clean Git
worktree. Reproducibility means both fresh checkouts agree for that job's
pinned toolchain and resolved dependencies, not all platforms or toolchains.

In a third worktree, the negative controls remove the branch-miss alternative
and change branch export to true in the real Rust modules. Both must produce
specific native/spec disagreements and exactly two failed refinement
obligations; a strict proved build must reject them. The original source and
proof outputs are checked again unchanged. The baseline, replay, mutation
logs, manifests and digests are retained as CI artifacts.

The reviewed digest reference was captured from
[rc.2 run 48728620185](https://github.com/Mar2ianen/dptree/actions/runs/48728620185)
on merge tree `0c7b601f`. An intentional proof, toolchain or semantic input
change must explain any changed digests in review; a rerun does not silently
regenerate the reference file.

The mutation checkout isolates the unchanged proof texts in one module per
obligation: the pinned checker excludes an entire failing module, so without
this isolation a failed theorem would contaminate the status of its neighbors.
The reviewed proofs and their stable positive digests are not rewritten.

## InterestSet membership refinement

`verification/extract_interest_set.py` translates the actual production
`InterestSet` primitive and merge bodies into per-kind membership operations.
It accepts only a small, audited grammar of the current standard HashSet
constructions, clones, intersections and extensions. It pins the surrounding
Rust binding context and records the raw source digest. The checked-in Lean
translation must exactly replay; unsupported changes fail closed. There are no
changes to the HashSet implementation, allocations or production dispatch path.

The independent Lean semantics enumerates per-kind witnesses with separate
effect observation, continuation invocation and returned-Continue bits. A
right branch that declines without calling its inert continuation falls
through; a right branch that calls it and subsequently returns Break does not.
The concrete model groups actual observations at stage boundaries, without
modeling value contents, order, suspension, or number of callback invocations.
Lean proves exactness for this upper-bound abstraction, soundness for arbitrary
kind domains, monotonicity, chain identity/associativity, branch right identity,
and the chain/branch composition law. Branch is conservatively not left-unital
or associative; Lean checks both counterexamples.

Membership reasoning trusts extensional std HashSet operations, lawful
Eq/Hash/Clone and hasher contracts, total EventKind universes / correct empty
sets, and honest effect/continuation descriptions from user callbacks. Neither
the Rust-to-membership interpreter nor arbitrary handlers or the async
dispatcher are machine-verified. Native checks compare all 32 algebra rows
against the independent Lean executable using distinct colliding Eq keys and a
custom hasher, in addition to route/property tests. The generation check
rejects both stale source and freshly translated incorrect equations for two
semantic mutations; Lean checks the unchanged proofs, and the positive source,
translation and proof are verified untouched. These checks extend rather than
replace the separate Aeneas reachability replay and strict-build gate.
