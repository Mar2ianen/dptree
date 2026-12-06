//! Scope contracts for tagged dependencies, also used by the pre-merge fixture.
#![allow(unexpected_cfgs, reason = "The engine-only tree does not yet declare the optional Tagged feature; remove this allowance when PR #1 lands.")]
#![cfg(all(feature = "tagged-dependencies", not(target_arch = "wasm32")))]
use dptree::{Handler, Tagged, deps, type_check};
use std::{
    ops::ControlFlow,
    panic::{catch_unwind, AssertUnwindSafe},
};

enum Reply {}
enum Pinned {}

#[test]
fn branch_local_role_does_not_satisfy_outer_chain() {
    let h: Handler<u32> = dptree::entry()
        .branch(dptree::map(|| Tagged::<Reply, _>::new(1_u32)))
        .endpoint(|value: Tagged<Reply, u32>| async move { value.into_inner() });

    for env in [deps![], deps![7_u32], deps![Tagged::<Pinned, _>::new(7_u32)]] {
        assert!(catch_unwind(AssertUnwindSafe(|| type_check(h.sig(), &env, &[]))).is_err());
    }
    let env = deps![Tagged::<Reply, _>::new(73_u32)];
    type_check(h.sig(), &env, &[]);
    assert_eq!(futures::executor::block_on(h.dispatch(env)), ControlFlow::Break(73));
}

#[test]
fn chain_provides_exact_role_and_preserves_other_roles() {
    let h: Handler<(u32, u32, u32)> = dptree::entry()
        .map(|| Tagged::<Reply, _>::new(23_u32))
        .endpoint(|plain: u32, reply: Tagged<Reply, u32>, pin: Tagged<Pinned, u32>| async move {
            (plain, reply.into_inner(), pin.into_inner())
        });
    let env = deps![7_u32, Tagged::<Pinned, _>::new(17_u32)];
    type_check(h.sig(), &env, &[]);
    assert_eq!(futures::executor::block_on(h.dispatch(env)), ControlFlow::Break((7, 23, 17)));
}

#[test]
fn declined_branch_restores_original_role_or_requires_it_in_sibling() {
    let branch = dptree::filter_map(|| Some(Tagged::<Reply, _>::new(99_u32)))
        .filter(|| false)
        .endpoint(|| async { 0 });
    let h: Handler<u32> = dptree::entry()
        .branch(branch)
        .branch(dptree::endpoint(|r: Tagged<Reply, u32>| async move { r.into_inner() }));
    assert!(catch_unwind(AssertUnwindSafe(|| type_check(h.sig(), &deps![], &[]))).is_err());
    let env = deps![Tagged::<Reply, _>::new(37_u32)];
    type_check(h.sig(), &env, &[]);
    assert_eq!(futures::executor::block_on(h.dispatch(env)), ControlFlow::Break(37));
}
