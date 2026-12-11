use dptree::{Handler, HandlerSignature, Type, deps, from_fn};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::ControlFlow,
    panic::{AssertUnwindSafe, Location, catch_unwind},
};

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
    assert!(
        catch_unwind(AssertUnwindSafe(|| {
            dptree::type_check(&wrong, &deps![42_u32], &[label::<u32>("logical label")]);
        }))
        .is_err()
    );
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
    assert!(
        catch_unwind(AssertUnwindSafe(|| {
            dptree::type_check(h.sig(), &deps![], &[]);
        }))
        .is_err()
    );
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
fn public_type_identity_is_label_insensitive() {
    use std::{
        cmp::Ordering,
        collections::{HashMap, HashSet},
        hash::{Hash, Hasher},
    };

    let first = label::<u32>("a");
    let second = label::<u32>("b");
    // #7: Eq/Ord/Hash all agree on TypeId; name is purely presentational.
    assert_eq!(first, second);
    assert_eq!(first.cmp(&second), Ordering::Equal);
    assert_eq!(first.partial_cmp(&second), Some(Ordering::Equal));
    let hash_of = |ty: &Type| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        ty.hash(&mut hasher);
        hasher.finish()
    };
    assert_eq!(hash_of(&first), hash_of(&second));

    let mut map = BTreeMap::new();
    map.insert(first, 1);
    map.insert(second, 2);
    assert_eq!(map.len(), 1);
    assert_eq!(map[&label::<u32>("canonical-ish")], 2);

    let mut hash_map = HashMap::new();
    hash_map.insert(first, 1);
    hash_map.insert(second, 2);
    assert_eq!(hash_map.len(), 1);

    let set: BTreeSet<Type> = [first].into_iter().collect();
    let hash_set: HashSet<Type> = [first].into_iter().collect();
    assert!(set.contains(&second));
    assert!(hash_set.contains(&second));

    // Same label, different id stays distinct.
    let other = label::<u64>("a");
    assert_ne!(first, other);
    assert!(!set.contains(&other));
}

#[test]
fn alias_obligations_deduplicate_and_lookup_by_canonical_type() {
    let custom: Handler<u32> = from_fn(
        |env, cont| async move { cont(env).await },
        signature(&[label::<u32>("consumer label")], &[], true),
    );
    let h = custom.chain(dptree::endpoint(|v: u32| async move { v }));
    let HandlerSignature::Other { obligations, .. } = h.sig() else { unreachable!() };
    assert_eq!(obligations.len(), 1, "alias and canonical obligations for one TypeId must merge");
    // Lookup by the canonical Type must find the alias-stored entry.
    assert!(obligations.contains_key(&Type::of::<u32>()));
    dptree::type_check(h.sig(), &deps![], &[label::<u32>("yet another label")]);
}

#[test]
fn trait_objects_require_the_exact_stored_type() {
    use std::sync::Arc;
    trait Data: Send + Sync {
        fn value(&self) -> u32;
    }
    struct Concrete;
    impl Data for Concrete {
        fn value(&self) -> u32 {
            42
        }
    }

    let h: Handler<u32> = dptree::endpoint(|data: Arc<dyn Data>| async move { data.value() });
    let wrong = deps![Arc::new(Concrete)];
    assert!(wrong.try_get::<Arc<dyn Data>>().is_none());
    assert!(catch_unwind(AssertUnwindSafe(|| dptree::type_check(h.sig(), &wrong, &[]))).is_err());
    let data: Arc<dyn Data> = Arc::new(Concrete);
    let env = deps![data.clone()];
    dptree::type_check(h.sig(), &env, &[]);
    assert!(Arc::ptr_eq(&data, &*env.get::<Arc<dyn Data>>()));
    assert_eq!(futures::executor::block_on(h.dispatch(env)), ControlFlow::Break(42));
}

#[test]
fn genuinely_identical_type_names_are_not_identical_types() {
    use dptree::di::DependencyMap;
    use std::any::{TypeId, type_name};
    let (env, name, id) = {
        #[derive(Clone)]
        struct Same;
        (deps![Same], type_name::<Same>(), TypeId::of::<Same>())
    };
    #[derive(Clone)]
    struct Same;
    assert_eq!(name, type_name::<Same>());
    assert_ne!(id, TypeId::of::<Same>());
    assert!(env.try_get::<Same>().is_none());

    let h: Handler<()> = dptree::endpoint(|_: Same| async {});
    for check in [
        catch_unwind(AssertUnwindSafe(|| dptree::type_check(h.sig(), &env, &[]))).unwrap_err(),
        catch_unwind(AssertUnwindSafe(|| {
            let _ = env.get::<Same>();
        }))
        .unwrap_err(),
    ] {
        let msg = check.downcast_ref::<String>().expect("formatted diagnostic");
        assert!(msg.contains("Same type name, different TypeId"), "{msg}");
    }
    let _: DependencyMap = env;
}
