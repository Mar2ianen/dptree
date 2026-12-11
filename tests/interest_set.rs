#![cfg(not(target_arch = "wasm32"))]

use dptree::{
    Handler, HandlerDescription, deps,
    description::{EventKind, InterestSet},
    filter_with_description,
};
use proptest::prelude::*;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Kind(u8);

impl EventKind for Kind {
    fn full_set() -> HashSet<Self> {
        (0..8).map(Kind).collect()
    }
    fn empty_set() -> HashSet<Self> {
        HashSet::new()
    }
}

fn kinds(mask: u8) -> HashSet<Kind> {
    (0..8).filter(|k| mask & (1 << k) != 0).map(Kind).collect()
}

fn predicate(mask: u8) -> Handler<'static, (), InterestSet<Kind>> {
    filter_with_description(InterestSet::new_filter(kinds(mask)), move |kind: Kind| {
        mask & (1 << kind.0) != 0
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4096, ..ProptestConfig::default() })]
    #[test]
    fn semantic_interest_set_covers_actual_dispatch(a in any::<u8>(), b in any::<u8>(), c in any::<u8>()) {
        let h = dptree::entry()
            .branch(predicate(a).chain(predicate(b)).endpoint(|| async {}))
            .branch(predicate(c).endpoint(|| async {}));
        let expected = kinds((a & b) | c);
        prop_assert_eq!(&h.description().observed, &expected);
        for kind in Kind::full_set() {
            let result = futures::executor::block_on(h.dispatch(deps![kind]));
            prop_assert_eq!(result.is_break(), expected.contains(&kind));
        }
    }

    #[test]
    fn semantic_interest_set_merge_truth_table(ao in any::<u8>(), af in any::<u8>(), bo in any::<u8>(), bf in any::<u8>()) {
        let a = InterestSet { observed: kinds(ao), filtered: kinds(af) };
        let b = InterestSet { observed: kinds(bo), filtered: kinds(bf) };
        let chain = a.merge_chain(&b);
        let branch = a.merge_branch(&b);
        for kind in Kind::full_set() {
            let seen = a.observed.contains(&kind) ||
                (a.filtered.contains(&kind) && b.observed.contains(&kind));
            prop_assert_eq!(chain.observed.contains(&kind), seen);
            prop_assert_eq!(branch.observed.contains(&kind), seen);
            prop_assert_eq!(chain.filtered.contains(&kind), a.filtered.contains(&kind) && b.filtered.contains(&kind));
            prop_assert_eq!(branch.filtered.contains(&kind), a.filtered.contains(&kind));
        }
    }
}

#[test]
fn context_factory_observes_even_events_rejected_by_inner_filter() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    struct Empty;
    impl dptree::PollContext for Empty {
        type Guard<'a> = ();
        fn enter(&self) {}
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let h = predicate(1).endpoint(|| async {}).with_poll_context(dptree::di::Asyncify({
        let calls = calls.clone();
        move || {
            calls.fetch_add(1, Ordering::SeqCst);
            Empty
        }
    }));
    assert_eq!(h.description().observed, Kind::full_set());
    assert!(h.description().filtered.is_empty());
    assert!(futures::executor::block_on(h.dispatch(deps![Kind(7)])).is_continue());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn branch_falls_through_on_continue_not_on_inert_continuation_call() {
    use dptree::{HandlerSignature, from_fn_with_description};
    use std::{
        ops::ControlFlow,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };

    for (invokes_then_breaks, expected_outer_calls) in [(false, 1), (true, 0)] {
        let right = from_fn_with_description(
            <InterestSet<Kind> as HandlerDescription>::user_defined(),
            move |event, inert| async move {
                if invokes_then_breaks {
                    assert!(inert(event).await.is_continue());
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(event)
                }
            },
            HandlerSignature::Other {
                obligations: Default::default(),
                guaranteed_outcomes: Default::default(),
                conditional_outcomes: Default::default(),
                continues: invokes_then_breaks,
            },
        );
        let branch = predicate(1).branch(right);
        assert_eq!(branch.description().filtered, kinds(1));
        let outer_calls = Arc::new(AtomicUsize::new(0));
        let composed = branch.endpoint({
            let calls = outer_calls.clone();
            move || {
                let calls = calls.clone();
                async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                }
            }
        });
        assert!(futures::executor::block_on(composed.dispatch(deps![Kind(0)])).is_break());
        assert_eq!(outer_calls.load(Ordering::SeqCst), expected_outer_calls);
    }
}
