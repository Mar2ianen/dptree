# TODO — next development release

Target: the development release after the current 0.6.0 release candidate/stabilization ([release PR #3](https://github.com/Mar2ianen/dptree/pull/3)). This is not a blocker for the current release and not an implemented or accepted API.

## RFC: typed event-driven composition beyond first-match dispatch

### Motivation

The existing CPS Handler routes a single event through chain/branch and returns one ControlFlow result. Independent reactions to the same event (e.g. moderation, metrics and command processing) should not masquerade as filters or share a single first-match route. Application-defined events should also be first-class, without forcing a Telegram-specific abstraction.

### Design exploration

- [ ] Specify explicit multi-handler composition (working name `fanout`): each eligible handler runs against an independent logical DI snapshot. Define result aggregation, misses, errors, ordering and cancellation. Do not overload branch or duplicate a FnOnce continuation.
- [ ] Explore typed subscriptions and emission of application events (working names `on<E>` / `emit(E)`) as a separate opt-in layer on top of existing handlers. Names and signatures are undecided. Distinguish awaited dispatch from queued delivery; do not silently spawn tasks.
- [ ] Reuse type-keyed DI, tagged roles, descriptions, scope-aware signature analysis and poll-scoped instrumentation. Define sound signature/description algebra for fanout before implementation. Do not leak local bindings to siblings; shared mutable dependencies and side effects are not rolled back.
- [ ] Start with deterministic sequential execution. Consider bounded concurrency only with explicit error, cancellation, ordering and reentrancy semantics. Define nested emission, cycles, no subscribers, duplicate registration and missing dependencies. Never silently discard errors.

### Non-goals

Kafka, distributed brokers, durable queues/journals, consumer offsets, replay, serialization, persistence and delivery guarantees are not prerequisites. Existing chain, branch, dispatch and default behavior must remain compatible. Keep the core runtime-agnostic and free of normal dependencies; any optional scheduler integration must be explicit.

### Acceptance gates

- [ ] Review an RFC with observable semantics, examples outside Telegram, and compatibility/migration analysis.
- [ ] Model flow, DI scope and errors independently; add properties/differential tests and applicable source-linked verification gates per [verification contract](docs/verification.md).
- [ ] Test all-match/none-match, first and later errors, cancellation, reentrancy, DI shadowing, instrumentation, bounded concurrency and legacy behavior; benchmark overhead and allocations.
- [ ] Add opt-in API only after review, document feature flags and semantics, and provide a Teloxide integration example without making Teloxide a dependency.

Scope: event-driven programming as a composition paradigm, not a message-broker implementation.
