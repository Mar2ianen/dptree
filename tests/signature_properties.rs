#![cfg(not(target_arch = "wasm32"))]

use dptree::{deps, Handler};
use proptest::prelude::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[derive(Clone, Debug)]
enum Op {
    Add,
    Need,
    Guard(bool),
    Maybe(bool),
    Branch(Vec<Op>),
}

fn program() -> impl Strategy<Value = Vec<Op>> {
    let leaf = prop_oneof![
        Just(Op::Add),
        Just(Op::Need),
        any::<bool>().prop_map(Op::Guard),
        any::<bool>().prop_map(Op::Maybe),
    ];
    leaf.prop_recursive(4, 48, 5, |inner| {
        prop::collection::vec(inner, 0..5).prop_map(Op::Branch)
    }).prop_map(|op| vec![op]).prop_flat_map(|first| {
        // Keep the top level nonempty and exercise sequences as well as trees.
        prop::collection::vec(prop_oneof![Just(Op::Add), Just(Op::Need),
            any::<bool>().prop_map(Op::Guard)], 0..8)
            .prop_map(move |mut rest| {
                let mut out = first.clone();
                out.append(&mut rest);
                out
            })
    })
}

fn compile(ops: &[Op]) -> Handler<'static, ()> {
    let mut handler: Handler<()> = dptree::inspect(|| ());
    for op in ops {
        handler = match op {
            Op::Add => handler.map(|| 42_u32),
            Op::Need => handler.inspect(|_: u32| ()),
            Op::Guard(pass) => { let pass = *pass; handler.filter(move || pass) }
            Op::Maybe(pass) => { let pass = *pass; handler.filter_map(move || pass.then_some(42_u32)) }
            Op::Branch(child) => handler.branch(compile(child)),
        };
    }
    handler
}

// Independent conservative static oracle: predicates may pass or skip,
// all built-in branch-local projections are scoped. A sequence of these
// primitives always has a potential path to its outer continuation.
fn needs_input(ops: &[Op], mut present: bool) -> bool {
    for op in ops {
        match op {
            Op::Add | Op::Maybe(_) => present = true,
            Op::Need if !present => return true,
            Op::Branch(child) if needs_input(child, present) => return true,
            _ => {}
        }
    }
    false
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 8192, ..ProptestConfig::default() })]
    #[test]
    fn semantic_signature_matches_scope_oracle(ops in program()) {
        let h = compile(&ops);
        let accepted = catch_unwind(AssertUnwindSafe(|| {
            dptree::type_check(h.sig(), &deps![], &[]);
        })).is_ok();
        prop_assert_eq!(accepted, !needs_input(&ops, false), "{:?}", ops);
        if accepted {
            let result = catch_unwind(AssertUnwindSafe(|| {
                futures::executor::block_on(h.dispatch(deps![]))
            }));
            prop_assert!(result.is_ok(), "{:?}", ops);
        }
        let env = deps![7_u32];
        dptree::type_check(h.sig(), &env, &[]);
        prop_assert!(futures::executor::block_on(h.dispatch(env)).is_continue());
    }
}

#[test]
fn semantic_filtered_endpoint_can_fall_through_to_sibling() {
    let h: Handler<u32> = dptree::entry()
        .branch(dptree::filter(|| false).endpoint(|| async { 1 }))
        .endpoint(|| async { 2 });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])),
        std::ops::ControlFlow::Break(2));
}

#[test]
fn semantic_terminal_branch_does_not_require_dead_sibling_inputs() {
    let h: Handler<()> = dptree::entry()
        .branch(dptree::endpoint(|| async {}))
        .branch(dptree::endpoint(|_: u32| async {}));
    dptree::type_check(h.sig(), &deps![], &[]);
    assert!(futures::executor::block_on(h.dispatch(deps![])).is_break());
}

#[test]
fn semantic_custom_handler_can_decline_without_invoking_continuation() {
    use dptree::HandlerSignature;
    use std::{collections::{BTreeMap, BTreeSet}, ops::ControlFlow};
    let custom: Handler<u32> = dptree::from_fn(
        |env, _| async move { ControlFlow::Continue(env) },
        HandlerSignature::Other {
            obligations: BTreeMap::new(),
            guaranteed_outcomes: BTreeSet::new(),
            conditional_outcomes: BTreeSet::new(),
            continues: false,
        },
    );
    let h = dptree::entry().branch(custom).endpoint(|| async { 42 });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(42));
}

#[test]
fn semantic_conditional_outputs_cannot_discharge_required_inputs() {
    use dptree::{HandlerSignature, Type};
    use std::{collections::{BTreeMap, BTreeSet}, iter::FromIterator};
    let custom: Handler<()> = dptree::from_fn(
        |env, cont| cont(env),
        HandlerSignature::Other {
            obligations: BTreeMap::new(),
            guaranteed_outcomes: BTreeSet::new(),
            conditional_outcomes: BTreeSet::from_iter([Type::of::<u32>()]),
            continues: true,
        },
    );
    let h = custom.endpoint(|_: u32| async {});
    assert!(catch_unwind(AssertUnwindSafe(|| {
        dptree::type_check(h.sig(), &deps![], &[]);
    })).is_err());
}

#[test]
fn semantic_try_filter_false_and_error_have_distinct_control_flow() {
    use std::ops::ControlFlow;
    let h: Handler<Result<u32, u8>> = dptree::entry()
        .branch(dptree::try_filter(|| Ok(false)).endpoint(|| async { Ok(1) }))
        .endpoint(|| async { Ok(2) });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(Ok(2)));

    let h: Handler<Result<u32, u8>> = dptree::entry()
        .branch(dptree::try_filter(|| Err(7_u8)).endpoint(|| async { Ok(1) }))
        .endpoint(|| async { Ok(2) });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(Err(7)));
}

#[test]
fn semantic_async_branch_local_projection_does_not_escape() {
    let h: Handler<u32> = dptree::entry()
        .branch(dptree::map_async(|| async { 99_u32 }))
        .endpoint(|n: u32| async move { n });
    assert!(catch_unwind(AssertUnwindSafe(|| {
        dptree::type_check(h.sig(), &deps![], &[]);
    })).is_err());
    let deps = deps![7_u32];
    dptree::type_check(h.sig(), &deps, &[]);
    assert_eq!(futures::executor::block_on(h.dispatch(deps)), std::ops::ControlFlow::Break(7));
}

#[test]
fn semantic_terminal_branch_chain_is_rejected_at_construction() {
    let result = catch_unwind(|| {
        let _: Handler<()> = dptree::entry()
            .branch(dptree::endpoint(|| async {}))
            .endpoint(|| async {});
    });
    assert!(result.is_err());
}

#[test]
fn semantic_entry_chain_guarded_endpoint_can_miss() {
    let child: Handler<u32> = dptree::entry()
        .filter(|| false)
        .endpoint(|| async { 1 });
    let parent = dptree::entry().branch(child).endpoint(|| async { 2 });
    assert_eq!(futures::executor::block_on(parent.dispatch(deps![])), std::ops::ControlFlow::Break(2));
}

#[test]
fn semantic_entry_chain_unconditional_endpoint_cannot_miss() {
    let child: Handler<()> = dptree::entry().endpoint(|| async {});
    let parent: Handler<()> = dptree::entry().branch(child);
    assert!(matches!(parent.sig(), dptree::HandlerSignature::Other { continues: false, .. }));
}

#[test]
fn semantic_try_filter_map_none_falls_through_to_sibling_endpoint() {
    let child: Handler<Result<u32, u8>> =
        dptree::try_filter_map(|| Ok(None::<u32>)).endpoint(|v: u32| async move { Ok(v) });
    let h = dptree::entry().branch(child).endpoint(|| async { Ok(7) });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])), std::ops::ControlFlow::Break(Ok(7)));
}

#[test]
fn semantic_try_map_cannot_miss_with_unconditional_endpoint() {
    for projection in [Ok(5_u32), Err(7_u8)] {
        let child: Handler<Result<u32, u8>> =
            dptree::try_map(move || projection).endpoint(|v: u32| async move { Ok(v) });
        let h: Handler<Result<u32, u8>> = dptree::entry().branch(child);
        assert!(matches!(h.sig(), dptree::HandlerSignature::Other { continues: false, .. }));
        assert_eq!(futures::executor::block_on(h.dispatch(deps![])), std::ops::ControlFlow::Break(projection));
    }
}
