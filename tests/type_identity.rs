use dptree::{deps, from_fn, Handler, HandlerSignature, Type};
use std::{collections::{BTreeMap, BTreeSet}, ops::ControlFlow, panic::{catch_unwind, AssertUnwindSafe, Location}};

fn label<T: 'static>(name: &'static str) -> Type {
    Type { name, id: Type::of::<T>().id }
}

fn signature(inputs: &[Type], outputs: &[Type], continues: bool) -> HandlerSignature {
    HandlerSignature::Other {
        obligations: inputs.iter().map(|t| (*t, Location::caller())).collect(),
        guaranteed_outcomes: outputs.iter().copied().collect(),
        conditional_outcomes: BTreeSet::new(),
        continues,
    }
}

#[test]
fn diagnostic_label_is_not_dependency_identity() {
    let custom = signature(&[label::<u32>("logical label")], &[], false);
    dptree::type_check(&custom, &deps![42_u32], &[]);
    dptree::type_check(&custom, &deps![], &[label::<u32>("different label")]);
    let wrong = signature(&[label::<u64>("logical label")], &[], false);
    assert!(catch_unwind(AssertUnwindSafe(|| {
        dptree::type_check(&wrong, &deps![42_u32], &[label::<u32>("logical label")]);
    })).is_err());
}

fn producer() -> Handler<'static, u32> {
    from_fn(
        |mut env, cont| async move {
            env.insert(42_u32);
            cont(env).await
        },
        signature(&[], &[label::<u32>("producer label")], true),
    )
}

#[test]
fn chain_and_branch_match_guaranteed_outputs_by_type_id() {
    for h in [
        producer().endpoint(|v: u32| async move { v }),
        producer().branch(dptree::endpoint(|v: u32| async move { v })),
    ] {
        dptree::type_check(h.sig(), &deps![], &[]);
        assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(42));
    }
}

#[test]
fn different_display_name_cannot_disguise_a_missing_type() {
    let h: Handler<u32> = from_fn(
        |mut env, cont| async move {
            env.insert(17_u16);
            cont(env).await
        },
        signature(&[], &[label::<u16>(std::any::type_name::<u32>())], true),
    );
    let h = h.endpoint(|v: u32| async move { v });
    assert!(catch_unwind(AssertUnwindSafe(|| {
        dptree::type_check(h.sig(), &deps![], &[]);
    })).is_err());
}

#[test]
fn custom_obligation_label_works_after_builtin_producer() {
    let h: Handler<u32> = from_fn(
        |env, _| async move { ControlFlow::Break(*env.get::<u32>()) },
        signature(&[label::<u32>("consumer label")], &[], false),
    );
    let h = dptree::map(|| 9_u32).chain(h);
    dptree::type_check(h.sig(), &deps![], &[]);
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(9));
}

#[test]
fn public_type_ordering_contract_is_unchanged() {
    let first = label::<u32>("a");
    let second = label::<u32>("b");
    assert_ne!(first, second);
    let mut map = BTreeMap::new();
    map.insert(first, 1);
    map.insert(second, 2);
    assert_eq!(map.len(), 2);
}
