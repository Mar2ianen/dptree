#![cfg(not(target_arch = "wasm32"))]

//! Desired contract: these tests intentionally fail on the audited baseline.
use dptree::{deps, Handler, HandlerSignature};
use std::panic::{catch_unwind, AssertUnwindSafe};

fn rejects(handler: &Handler<()>) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        dptree::type_check(handler.sig(), &deps![], &[]);
    }))
    .is_err()
}

#[test]
fn branch_local_map_does_not_satisfy_outer_chain() {
    let h: Handler<()> = dptree::entry()
        .branch(dptree::map(|| 42_u32))
        .endpoint(|_: u32| async {});
    assert!(rejects(&h), "type_check accepted a branch-local dependency");
}

#[test]
fn branch_local_map_does_not_satisfy_sibling() {
    let h: Handler<()> = dptree::entry()
        .branch(dptree::map(|| 42_u32))
        .branch(dptree::endpoint(|_: u32| async {}));
    assert!(rejects(&h), "type_check accepted a dependency absent in the sibling");
}

#[test]
fn unconditional_endpoint_cannot_regain_continuation() {
    let h: Handler<()> = dptree::entry()
        .branch(dptree::endpoint(|| async {}))
        .branch(dptree::inspect(|| ()));
    assert!(matches!(h.sig(), HandlerSignature::Other { continues: false, .. }),
        "branch metadata revived an unreachable continuation");
}

#[test]
fn linear_projection_is_available_to_its_continuation() {
    let h: Handler<()> = dptree::entry()
        .filter_map(|| Some(42_u32))
        .endpoint(|value: u32| async move { assert_eq!(value, 42); });
    assert!(!rejects(&h));
    assert!(futures::executor::block_on(h.dispatch(deps![])).is_break());
}
