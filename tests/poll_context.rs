#![cfg(not(target_arch = "wasm32"))]

use dptree::{Handler, HandlerSignature, PollContext, deps};
use dptree::di::Asyncify;
use std::{
    future::{Future, pending, poll_fn},
    ops::ControlFlow,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{Arc, atomic::{AtomicUsize, Ordering}},
    task::{Context, Poll},
};

struct Empty;
impl PollContext for Empty {
    type Guard<'a> = ();
    fn enter(&self) {}
}

#[test]
fn factory_and_inner_dependencies_are_required_before_dispatch() {
    let h: Handler<u32> = dptree::endpoint(|v: u32| async move { v });
    let h = h.with_poll_context(Asyncify(|_: bool| Empty));
    for env in [deps![], deps![true], deps![7_u32]] {
        assert!(catch_unwind(AssertUnwindSafe(|| dptree::type_check(h.sig(), &env, &[]))).is_err());
    }
    let env = deps![true, 7_u32];
    dptree::type_check(h.sig(), &env, &[]);
    assert_eq!(futures::executor::block_on(h.dispatch(env)), ControlFlow::Break(7));
}

#[test]
fn terminal_and_declining_handlers_retain_distinct_reachability() {
    let terminal: Handler<()> = dptree::endpoint(|| async {});
    let terminal = terminal.with_poll_context(Asyncify(|| Empty));
    assert!(matches!(terminal.sig(), HandlerSignature::Other { continues: false, .. }));
    let h = dptree::entry().branch(terminal);
    assert!(catch_unwind(AssertUnwindSafe(|| h.endpoint(|| async {}))).is_err());

    let declining: Handler<u32> = dptree::filter(|| false).endpoint(|| async { 9 });
    let h = dptree::entry().branch(declining.with_poll_context(Asyncify(|| Empty)))
        .endpoint(|| async { 7 });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(7));
}

#[test]
fn wrapped_projection_and_entry_keep_continuation_bindings() {
    let h: Handler<u32> = dptree::map(|| 9_u32);
    let h = h.with_poll_context(Asyncify(|| Empty)).endpoint(|v: u32| async move { v });
    dptree::type_check(h.sig(), &deps![], &[]);
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(9));

    let h: Handler<u32> = dptree::entry();
    let h = dptree::entry().chain(h.with_poll_context(Asyncify(|_: bool| Empty)))
        .endpoint(|v: u32| async move { v });
    dptree::type_check(h.sig(), &deps![true, 4_u32], &[]);
    assert_eq!(futures::executor::block_on(h.dispatch(deps![true, 4_u32])), ControlFlow::Break(4));
}

struct Probe {
    depth: Arc<AtomicUsize>,
    enters: Arc<AtomicUsize>,
}
struct Guard<'a>(&'a AtomicUsize);
impl Drop for Guard<'_> {
    fn drop(&mut self) {
        assert_eq!(self.0.fetch_sub(1, Ordering::SeqCst), 1);
    }
}
impl PollContext for Probe {
    type Guard<'a> = Guard<'a>;
    fn enter(&self) -> Self::Guard<'_> {
        assert_eq!(self.depth.fetch_add(1, Ordering::SeqCst), 0);
        self.enters.fetch_add(1, Ordering::SeqCst);
        Guard(&self.depth)
    }
}
struct DropProbe(Arc<AtomicUsize>, Arc<AtomicUsize>);
impl Drop for DropProbe {
    fn drop(&mut self) {
        assert_eq!(self.0.load(Ordering::SeqCst), 1);
        self.1.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn guard_is_poll_scoped_and_cancellation_drops_inner_under_context() {
    let depth = Arc::new(AtomicUsize::new(0));
    let enters = Arc::new(AtomicUsize::new(0));
    let drops = Arc::new(AtomicUsize::new(0));
    let h: Handler<()> = {
        let depth = depth.clone();
        let drops = drops.clone();
        dptree::endpoint(move || {
            let depth = depth.clone();
            let drops = drops.clone();
            async move {
                assert_eq!(depth.load(Ordering::SeqCst), 1);
                let _drop_probe = DropProbe(depth.clone(), drops);
                poll_fn(|_| {
                    assert_eq!(depth.load(Ordering::SeqCst), 1);
                    Poll::Ready(())
                }).await;
                pending::<()>().await;
            }
        })
    };
    let h = h.with_poll_context(Asyncify({
        let depth = depth.clone();
        let enters = enters.clone();
        move || Probe { depth: depth.clone(), enters: enters.clone() }
    }));
    let mut fut = Box::pin(h.dispatch(deps![]));
    let waker = futures::task::noop_waker();
    let mut cx = Context::from_waker(&waker);
    for expected in 1..=2 {
        assert!(fut.as_mut().poll(&mut cx).is_pending());
        assert_eq!(depth.load(Ordering::SeqCst), 0);
        assert_eq!(enters.load(Ordering::SeqCst), expected);
    }
    drop(fut);
    assert_eq!(depth.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    assert_eq!(enters.load(Ordering::SeqCst), 3);
}
