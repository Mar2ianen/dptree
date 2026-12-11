#![cfg(not(target_arch = "wasm32"))]

use dptree::{Handler, HandlerSignature, Type, deps, from_fn};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::ControlFlow,
};

#[test]
fn semantic_shadow_is_local_and_preserves_value() {
    let h: Handler<u32> = dptree::inspect(|| ())
        .branch(dptree::map(|| 99_u32).filter(|value: u32| {
            assert_eq!(value, 99);
            false
        }))
        .endpoint(|value: u32| async move { value });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![7_u32])), ControlFlow::Break(7));
}

#[test]
fn semantic_replacement_and_removal_return_exact_old_value() {
    let mut env = deps![1_u32, String::from("a")];
    let snapshot = env.clone();
    assert_eq!(*env.insert(2_u32).unwrap(), 1);
    assert_eq!(*env.get::<u32>(), 2);
    assert_eq!(*snapshot.get::<u32>(), 1);
    env.insert_container(deps![3_u32]);
    assert_eq!(*env.remove::<u32>().unwrap(), 3);
    assert!(env.try_get::<u32>().is_none());
    assert_eq!(&*env.get::<String>(), "a");
}

#[test]
fn semantic_try_filter_map_error_is_terminal() {
    let h: Handler<Result<(), u8>> = dptree::try_filter_map(|| Err::<Option<u32>, _>(7_u8))
        .endpoint(|_: u32| async { panic!("error reached endpoint") });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(Err(7)));
}

#[test]
fn semantic_pending_projection_is_cancelled() {
    use std::{
        future::{Future, pending},
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        task::{Context, Poll},
    };
    struct DropProbe(Arc<AtomicUsize>);
    impl Drop for DropProbe {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let count = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&count);
    let h: Handler<()> = dptree::map_async(move || {
        let probe = DropProbe(Arc::clone(&observed));
        async move {
            pending::<()>().await;
            drop(probe);
            1_u32
        }
    })
    .endpoint(|_: u32| async { panic!("pending projection reached endpoint") });
    let mut future = Box::pin(h.dispatch(deps![]));
    let waker = futures::task::noop_waker();
    let mut cx = Context::from_waker(&waker);
    assert!(matches!(future.as_mut().poll(&mut cx), Poll::Pending));
    assert_eq!(count.load(Ordering::SeqCst), 0);
    drop(future);
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#[test]
fn shared_snapshots_release_replaced_values_without_hidden_parent() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    struct Tracked(Arc<AtomicUsize>);
    impl Drop for Tracked {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    let old_count = Arc::new(AtomicUsize::new(0));
    let new_count = Arc::new(AtomicUsize::new(0));
    let mut current = deps![Tracked(Arc::clone(&old_count)), 7_u32];
    let snapshot = current.clone();
    let old = current.insert(Tracked(Arc::clone(&new_count))).unwrap();
    drop(old);
    assert_eq!(old_count.load(Ordering::SeqCst), 0);
    drop(snapshot);
    assert_eq!(old_count.load(Ordering::SeqCst), 1);
    assert_eq!(new_count.load(Ordering::SeqCst), 0);
    assert_eq!(*current.get::<u32>(), 7);
    drop(current);
    assert_eq!(new_count.load(Ordering::SeqCst), 1);
}

#[test]
fn scoped_projection_discards_unrelated_custom_continuation_mutations() {
    let h: Handler<()> = dptree::map(|| 99_u32);
    let initial = deps![7_u32, String::from("before")];
    let snapshot = initial.clone();
    let outcome = futures::executor::block_on(h.execute(initial, |mut env| async move {
        assert_eq!(*env.get::<u32>(), 99);
        env.remove::<String>();
        env.insert(true);
        env.insert(123_u32);
        ControlFlow::Continue(env)
    }));
    let ControlFlow::Continue(restored) = outcome else { panic!("expected fallthrough") };
    assert_eq!(*restored.get::<u32>(), 7);
    assert_eq!(&*restored.get::<String>(), "before");
    assert!(restored.try_get::<bool>().is_none());
    assert!(std::sync::Arc::ptr_eq(&snapshot.get::<u32>(), &restored.get::<u32>()));
}

#[test]
fn merge_shared_and_empty_maps_preserves_independent_bindings() {
    let donor = deps![1_u32, true];
    let mut empty = dptree::di::DependencyMap::new();
    empty.insert_container(donor.clone());
    assert!(empty.remove::<u16>().is_none());
    assert_eq!(*empty.remove::<u32>().unwrap(), 1);
    assert_eq!(*donor.get::<u32>(), 1);
    let mut receiver = donor.clone();
    receiver.insert_container(donor.clone());
    assert_eq!(*receiver.get::<u32>(), 1);
    receiver.insert_container(deps![2_u32, false]);
    assert_eq!(*receiver.get::<u32>(), 2);
    assert!(!*receiver.get::<bool>());
    assert_eq!(*donor.get::<u32>(), 1);
    assert!(*donor.get::<bool>());
}

#[test]
fn pending_outer_continuation_is_dropped_exactly_once() {
    use std::{
        future::{Future, pending},
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        task::{Context, Poll},
    };
    struct Probe(Arc<AtomicUsize>);
    impl Drop for Probe {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    let drops = Arc::new(AtomicUsize::new(0));
    let probe = Probe(Arc::clone(&drops));
    let handler: Handler<()> = dptree::entry()
        .chain(dptree::map(|| 9_u32))
        .branch(dptree::filter(|v: u32| v != 9))
        .chain(dptree::inspect(|v: u32| assert_eq!(v, 9)));
    let mut future = Box::pin(handler.execute(deps![7_u32], move |env| async move {
        assert_eq!(*env.get::<u32>(), 9);
        let _probe = probe;
        pending::<()>().await;
        ControlFlow::Continue(env)
    }));
    let waker = futures::task::noop_waker();
    let mut cx = Context::from_waker(&waker);
    assert!(matches!(future.as_mut().poll(&mut cx), Poll::Pending));
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(future);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn shared_donor_merge_preserves_arc_identity_and_both_snapshots() {
    use std::sync::Arc;
    let donor = deps![2_u32, String::from("donor")];
    let donor_alias = donor.clone();
    let mut receiver = deps![1_u32, true];
    let receiver_alias = receiver.clone();
    let value = donor.get::<u32>();
    receiver.insert_container(donor);
    assert!(Arc::ptr_eq(&value, &receiver.get::<u32>()));
    assert!(Arc::ptr_eq(&value, &donor_alias.get::<u32>()));
    assert_eq!(*receiver_alias.get::<u32>(), 1);
    assert!(*receiver.get::<bool>());
    assert_eq!(&*receiver.get::<String>(), "donor");
    assert!(receiver_alias.try_get::<String>().is_none());
    assert!(donor_alias.try_get::<bool>().is_none());
}

#[test]
fn mixed_map_custom_chain_rollback_is_whole_environment() {
    // #6 pinning test for the documented contract: rolling back a `map`
    // projection on Continue restores the entire pre-projection
    // environment, so a downstream custom (`from_fn`) insert is discarded
    // along with the producer's own binding. Per-key rollback would leak
    // branch-local bindings; see the `map`/`filter_map` docs.
    #[derive(Clone)]
    struct Inserted;

    let custom: Handler<()> = from_fn(
        |mut env, cont| async move {
            env.insert(Inserted);
            cont(env).await
        },
        HandlerSignature::Other {
            obligations: BTreeMap::new(),
            guaranteed_outcomes: BTreeSet::from([Type::of::<Inserted>()]),
            conditional_outcomes: BTreeSet::new(),
            continues: true,
        },
    );
    let h = dptree::map(|| String::from("produced")).chain(custom);
    let outcome = futures::executor::block_on(h.dispatch(deps![7_u32]));
    let ControlFlow::Continue(env) = outcome else { panic!("expected fallthrough") };
    assert_eq!(*env.get::<u32>(), 7);
    assert!(env.try_get::<String>().is_none(), "producer binding must be rolled back");
    assert!(
        env.try_get::<Inserted>().is_none(),
        "downstream custom insert is discarded by whole-environment restore"
    );
}

#[test]
fn projection_break_observes_produced_value_over_existing_binding() {
    // #8: on the Break path the produced value shadows the pre-existing
    // binding of the same type for downstream handlers; the Continue path
    // restores the original (pinned by
    // `semantic_shadow_is_local_and_preserves_value`).
    let h: Handler<u32> = dptree::map(|| 99_u32).endpoint(|value: u32| async move { value });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![7_u32])), ControlFlow::Break(99));

    let h: Handler<Result<u32, std::convert::Infallible>> =
        dptree::try_map(|| Ok::<u32, std::convert::Infallible>(42_u32))
            .endpoint(|value: u32| async move { Ok(value) });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![7_u32])), ControlFlow::Break(Ok(42)));

    // Same Break-wins shadowing for the optional projection.
    let h: Handler<u32> =
        dptree::filter_map(|| Some(55_u32)).endpoint(|value: u32| async move { value });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![7_u32])), ControlFlow::Break(55));
}

#[test]
fn try_map_rollback_also_discards_downstream_custom_insert() {
    // #6/#8, shared projection path: the `try_*` variants use the same
    // whole-environment restore as `map`/`filter_map`.
    let custom: Handler<Result<(), std::convert::Infallible>> =
        from_fn(
            |mut env, cont| async move {
                env.insert(true);
                cont(env).await
            },
            HandlerSignature::Other {
                obligations: BTreeMap::new(),
                guaranteed_outcomes: BTreeSet::from([Type::of::<bool>()]),
                conditional_outcomes: BTreeSet::new(),
                continues: true,
            },
        );
    let h = dptree::try_map(|| Ok::<u32, std::convert::Infallible>(99_u32)).chain(custom);
    let outcome = futures::executor::block_on(h.dispatch(deps![7_u32]));
    let ControlFlow::Continue(env) = outcome else { panic!("expected fallthrough") };
    assert_eq!(*env.get::<u32>(), 7);
    assert!(env.try_get::<bool>().is_none());
}

#[test]
fn try_filter_map_shadows_on_break_and_rolls_back_on_continue() {
    // #6/#8 coverage for the remaining projection variant (shared `project()` path).
    use std::convert::Infallible;

    let h: Handler<Result<u32, Infallible>> =
        dptree::try_filter_map(|| Ok::<Option<u32>, Infallible>(Some(77_u32)))
            .endpoint(|value: u32| async move { Ok(value) });
    assert_eq!(
        futures::executor::block_on(h.dispatch(deps![7_u32])),
        ControlFlow::Break(Ok(77))
    );

    let custom: Handler<Result<(), Infallible>> = from_fn(
        |mut env, cont| async move {
            env.insert('x');
            cont(env).await
        },
        HandlerSignature::Other {
            obligations: BTreeMap::new(),
            guaranteed_outcomes: BTreeSet::from([Type::of::<char>()]),
            conditional_outcomes: BTreeSet::new(),
            continues: true,
        },
    );
    let h = dptree::try_filter_map(|| Ok::<Option<u32>, Infallible>(Some(88_u32))).chain(custom);
    let outcome = futures::executor::block_on(h.dispatch(deps![7_u32]));
    let ControlFlow::Continue(env) = outcome else { panic!("expected fallthrough") };
    assert_eq!(*env.get::<u32>(), 7);
    assert!(env.try_get::<char>().is_none());
}
