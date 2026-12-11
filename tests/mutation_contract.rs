#![cfg(not(target_arch = "wasm32"))]

use dptree::{deps, Handler, HandlerSignature, Type};
use std::{
    any::Any,
    collections::{hash_map::DefaultHasher, HashSet},
    hash::{Hash, Hasher},
    ops::ControlFlow,
    panic::{catch_unwind, AssertUnwindSafe},
};

fn panic_message(payload: Box<dyn Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<String>() {
        return s.clone();
    }
    if let Some(s) = payload.downcast_ref::<&str>() {
        return (*s).to_string();
    }
    panic!("expected textual diagnostic");
}

#[test]
fn semantic_dependency_map_equality_is_equality_of_type_sets() {
    // Enumerate all subsets of four distinct type IDs, not just equal lengths.
    fn make(mask: u8, value: u8) -> dptree::di::DependencyMap {
        let mut map = dptree::di::DependencyMap::new();
        if mask & 1 != 0 { map.insert(value); }
        if mask & 2 != 0 { map.insert(u16::from(value)); }
        if mask & 4 != 0 { map.insert(u32::from(value)); }
        if mask & 8 != 0 { map.insert(u64::from(value)); }
        map
    }
    for a in 0..16 {
        for b in 0..16 {
            assert_eq!(make(a, 1) == make(b, 2), a == b);
        }
    }
}

#[test]
fn semantic_diagnostics_identify_types_without_exposing_values() {
    let map = deps![13_u32, String::from("private payload")];
    let debug = format!("{map:?}");
    assert!(debug.contains("Dependency {"), "{}", debug);
    assert!(debug.contains("type_name"));
    assert!(debug.contains("u32"));
    assert!(debug.contains("String"));
    assert!(!debug.contains("private payload"));

    let panic = catch_unwind(AssertUnwindSafe(|| map.get::<bool>())).unwrap_err();
    let message = panic_message(panic);
    for expected in ["bool", "u32", "String"] {
        assert!(message.contains(expected), "{}", message);
    }
}

#[test]
fn semantic_type_check_reports_all_missing_types_and_obligations() {
    let h: Handler<()> = dptree::endpoint(|_: u8, _: u16, _: u32| async {});
    match h.sig() {
        HandlerSignature::Other { obligations, .. } => {
            assert_eq!(obligations.len(), 3);
            for ty in [Type::of::<u8>(), Type::of::<u16>(), Type::of::<u32>()] {
                assert!(obligations.contains_key(&ty));
                assert!(obligations[&ty].file().ends_with("mutation_contract.rs"));
            }
        }
        _ => panic!("missing signature"),
    }
    let panic = catch_unwind(AssertUnwindSafe(|| {
        dptree::type_check(h.sig(), &deps![0_u8], &[]);
    })).unwrap_err();
    let message = panic_message(panic);
    for expected in [
        "Your handler accepts the following types:",
        "But only the following values were given to it:",
        "The missing values are:",
        "Make sure all the required values are provided",
        "u8", "u16", "u32",
    ] {
        assert!(message.contains(expected), "{}", message);
    }
    dptree::type_check(h.sig(), &deps![0_u8, 0_u16], &[Type::of::<u32>()]);
}

#[test]
fn semantic_type_hash_matches_type_id() {
    let ty = Type::of::<u32>();
    let mut actual = DefaultHasher::new();
    ty.hash(&mut actual);
    let mut expected = DefaultHasher::new();
    ty.id.hash(&mut expected);
    assert_eq!(actual.finish(), expected.finish());
}

#[test]
fn semantic_interest_set_equality_checks_both_components() {
    use dptree::description::InterestSet;
    fn set(mask: u8) -> HashSet<u8> {
        (0..3).filter(|k| mask & (1 << k) != 0).collect()
    }
    for a in 0..8 {
        for b in 0..8 {
            for c in 0..8 {
                for d in 0..8 {
                    let l = InterestSet { observed: set(a), filtered: set(b) };
                    let r = InterestSet { observed: set(c), filtered: set(d) };
                    assert_eq!(l == r, a == c && b == d);
                }
            }
        }
    }
}

#[test]
fn semantic_filter_map_success_and_failure_preserve_scope() {
    for pass in [false, true] {
        let h: Handler<u32> = dptree::entry()
            .branch(dptree::filter_map(move || pass.then_some(99_u32))
                .filter(|value: u32| { assert_eq!(value, 99); false }))
            .endpoint(|value: u32| async move { value });
        let input = deps![7_u32];
        dptree::type_check(h.sig(), &input, &[]);
        assert_eq!(futures::executor::block_on(h.dispatch(input)), ControlFlow::Break(7));
    }
    let h: Handler<u32> = dptree::filter_map(|| Some(99_u32)).endpoint(|v: u32| async move { v });
    dptree::type_check(h.sig(), &deps![], &[]);
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(99));
}

#[test]
fn semantic_fallible_projections_cover_success_miss_error_and_rollback() {
    for result in [Ok(Some(99_u32)), Ok(None), Err(7_u8)] {
        let h: Handler<Result<u32, u8>> = dptree::entry()
            .branch(dptree::try_filter_map(move || result)
                .filter(|v: u32| { assert_eq!(v, 99); false }))
            .endpoint(|value: u32| async move { Ok(value) });
        let expected = result.map(|_| 11_u32);
        let input = deps![11_u32];
        dptree::type_check(h.sig(), &input, &[]);
        assert_eq!(futures::executor::block_on(h.dispatch(input)), ControlFlow::Break(expected));
    }
    for result in [Ok(99_u32), Err(7_u8)] {
        let h: Handler<Result<u32, u8>> = dptree::try_map(move || result)
            .endpoint(|v: u32| async move { Ok(v) });
        dptree::type_check(h.sig(), &deps![], &[]);
        assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(result));
    }
}
