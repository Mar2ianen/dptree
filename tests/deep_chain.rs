#![cfg(not(target_arch = "wasm32"))]

//! Issue #4: deeply nested handler trees must not abort the process.
//!
//! Dispatch polling and dropping recurse per visited handler node, so an
//! unbounded tree overflows the stack. Built-in composition now enforces
//! `MAX_HANDLER_DEPTH` at construction time with a visited-nodes metric
//! (leaf = 1, `chain`/`branch` of `a` and `b` = `a + b + 1`): dispatch and
//! drop just below the limit are safe on an ordinary (2 MiB) thread stack,
//! and composing past the limit panics recoverably instead of aborting
//! later. Leaf-chain depths are odd under this metric, so the largest
//! reachable depth below the limit is `MAX_HANDLER_DEPTH - 1`.

use dptree::{deps, endpoint, entry, filter, Handler, MAX_HANDLER_DEPTH};
use std::{
    ops::ControlFlow,
    panic::{catch_unwind, AssertUnwindSafe},
};

/// Builds entry + `filters` continuing filters + one endpoint.
/// Depth is `2 * filters + 3` (each composition adds both sides plus one).
fn build_deep(filters: u32) -> Handler<'static, i32> {
    let mut h: Handler<'static, i32> = entry();
    for _ in 0..filters {
        h = h.chain(filter(|_: i32| true));
    }
    h.chain(endpoint(|_: i32| async { 1_i32 }))
}

/// Builds entry + `filters` continuing filters (no endpoint, so composition
/// stays signature-valid). Depth is `2 * filters + 1`.
fn build_continuing(filters: u32) -> Handler<'static, i32> {
    let mut h: Handler<'static, i32> = entry();
    for _ in 0..filters {
        h = h.chain(filter(|_: i32| true));
    }
    h
}

fn on_small_stack<F>(f: F)
where
    F: FnOnce() + Send + 'static,
{
    let joined =
        std::thread::Builder::new().stack_size(2 << 20).spawn(f).expect("spawn test thread").join();
    if let Err(payload) = joined {
        std::panic::resume_unwind(payload);
    }
}

fn expect_depth_panic<T>(attempt: Result<T, Box<dyn std::any::Any + Send>>, what: &str) {
    let payload = match attempt {
        Ok(_) => panic!("{what} past the limit must be rejected"),
        Err(payload) => payload,
    };
    let message = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or_default();
    assert!(
        message.contains("exceeds the maximum supported depth"),
        "unexpected panic message for {what}: {message:?}"
    );
}

#[test]
fn chain_near_max_depth_dispatches_and_drops_on_small_stack() {
    on_small_stack(|| {
        // Depth `2 * 510 + 3 == MAX_HANDLER_DEPTH - 1`
        let h = build_deep((MAX_HANDLER_DEPTH - 3) / 2);
        let outcome = futures::executor::block_on(h.dispatch(deps![3_i32]));
        assert_eq!(outcome, ControlFlow::Break(1));
        drop(h); // drop-only recursion is bounded by the same limit
    });
}

#[test]
fn branches_near_max_depth_dispatch_on_small_stack() {
    on_small_stack(|| {
        // entry + k declining branches + one endpoint branch:
        // depth `2 * k + 3 == MAX_HANDLER_DEPTH - 1`
        let mut h: Handler<'static, i32> = entry();
        for _ in 0..((MAX_HANDLER_DEPTH - 3) / 2) {
            h = h.branch(filter(|_: i32| false));
        }
        let h = h.branch(endpoint(|_: i32| async { 5_i32 }));
        let outcome = futures::executor::block_on(h.dispatch(deps![3_i32]));
        assert_eq!(outcome, ControlFlow::Break(5));
        drop(h);
    });
}

#[test]
fn balanced_clone_tree_depth_counts_visited_nodes() {
    on_small_stack(|| {
        // Doubling a shared subtree visits exponentially many nodes:
        // depth after k doublings is `2^(k+1) - 1`. Under a height metric
        // (`max + 1`) this stayed tiny while dispatch nesting exploded;
        // under the visited-nodes metric it must stop at the limit.
        let mut h: Handler<'static, i32> = filter(|_: i32| true);
        for _ in 0..9 {
            h = h.clone().chain(h.clone());
        }
        // Depth 1023 == MAX_HANDLER_DEPTH - 1: dispatch visits 512 leaves.
        let outcome = futures::executor::block_on(h.dispatch(deps![3_i32]));
        let ControlFlow::Continue(env) = outcome else { panic!("expected fallthrough") };
        assert_eq!(*env.get::<i32>(), 3);

        let attempt = catch_unwind(AssertUnwindSafe(|| h.clone().chain(h.clone())));
        expect_depth_panic(attempt, "balanced doubling");

        drop(h);
    });
}

#[test]
fn composing_past_max_depth_panics_at_construction() {
    on_small_stack(|| {
        // Continuing tree at depth `MAX_HANDLER_DEPTH - 1`: further
        // composition is signature-valid, so the depth limit itself is
        // what must reject it (not the dead-code check).
        let h = build_continuing((MAX_HANDLER_DEPTH - 1) / 2);

        let chain_attempt =
            catch_unwind(AssertUnwindSafe(|| h.clone().chain(filter(|_: i32| true))));
        expect_depth_panic(chain_attempt, "chain");

        let branch_attempt =
            catch_unwind(AssertUnwindSafe(|| h.clone().branch(filter(|_: i32| true))));
        expect_depth_panic(branch_attempt, "branch");

        drop(h); // still safe: the rejected compositions did not move or grow it
    });
}
