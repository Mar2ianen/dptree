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


// Run potentially aborting cases in a child test process, so a regression
// fails this test rather than killing the entire test binary.
#[test]
fn context_panics_propagate_without_process_abort() {
    const CASE: &str = "DPTREE_CONTEXT_PANIC_CASE";
    if let Ok(case) = std::env::var(CASE) {
        struct PanicContext {
            calls: Arc<AtomicUsize>,
            panic_on: usize,
        }
        impl PollContext for PanicContext {
            type Guard<'a> = ();
            fn enter(&self) {
                let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
                if call >= self.panic_on {
                    panic!("context panic");
                }
            }
        }
        struct CountDrop(Arc<AtomicUsize>);
        impl Drop for CountDrop {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let (panic_on, panic_in_handler, expected, expected_calls, expected_drops) =
            match case.as_str() {
                "enter" => (1, false, "context panic", 1, 0),
                "inner" => (2, true, "handler panic", 1, 1),
                "cancel" => (2, false, "context panic", 2, 1),
                "unrelated" => (2, false, "unrelated panic", 1, 1),
                _ => panic!("unknown subprocess case"),
            };
        let calls = Arc::new(AtomicUsize::new(0));
        let drops = Arc::new(AtomicUsize::new(0));
        let h: Handler<()> = dptree::endpoint({
            let drops = drops.clone();
            move || {
                let drops = drops.clone();
                async move {
                    let _probe = CountDrop(drops);
                    if panic_in_handler {
                        panic!("handler panic");
                    }
                    pending::<()>().await;
                }
            }
        });
        let h = h.with_poll_context(Asyncify({
            let calls = calls.clone();
            move || PanicContext { calls: calls.clone(), panic_on }
        }));
        let error = catch_unwind(AssertUnwindSafe(|| {
            let mut future = Box::pin(h.dispatch(deps![]));
            let waker = futures::task::noop_waker();
            let mut cx = Context::from_waker(&waker);
            assert!(future.as_mut().poll(&mut cx).is_pending());
            if case == "unrelated" {
                panic!("unrelated panic");
            }
            drop(future);
        })).expect_err("panic should propagate");
        assert_eq!(error.downcast_ref::<&str>().copied(), Some(expected));
        assert_eq!(calls.load(Ordering::SeqCst), expected_calls);
        assert_eq!(drops.load(Ordering::SeqCst), expected_drops);
        return;
    }
    for case in ["enter", "inner", "cancel", "unrelated"] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "context_panics_propagate_without_process_abort", "--nocapture"])
            .env(CASE, case)
            .output()
            .unwrap();
        assert!(output.status.success(), "{case}: {:?}\n{}", output.status, String::from_utf8_lossy(&output.stderr));
    }
}

#[test]
fn ready_and_nested_contexts_enter_once_and_unwind_in_order() {
    use std::sync::Mutex;
    type Trace = Arc<Mutex<Vec<&'static str>>>;

    struct TraceContext {
        trace: Trace,
        enter: &'static str,
        exit: &'static str,
    }
    struct TraceGuard<'a>(&'a TraceContext);
    impl Drop for TraceGuard<'_> {
        fn drop(&mut self) {
            self.0.trace.lock().unwrap().push(self.0.exit);
        }
    }
    impl PollContext for TraceContext {
        type Guard<'a> = TraceGuard<'a>;
        fn enter(&self) -> Self::Guard<'_> {
            self.trace.lock().unwrap().push(self.enter);
            TraceGuard(self)
        }
    }
    struct ReadyDrop(Trace);
    impl Drop for ReadyDrop {
        fn drop(&mut self) {
            self.0.lock().unwrap().push("body drop");
        }
    }
    let trace = Trace::default();
    let h: Handler<u32> = dptree::endpoint({
        let trace = trace.clone();
        move || {
            let probe = ReadyDrop(trace.clone());
            async move {
                probe.0.lock().unwrap().push("body");
                73
            }
        }
    });
    let h = h.with_poll_context(Asyncify({
        let trace = trace.clone();
        move || TraceContext { trace: trace.clone(), enter: "inner enter", exit: "inner exit" }
    })).with_poll_context(Asyncify({
        let trace = trace.clone();
        move || TraceContext { trace: trace.clone(), enter: "outer enter", exit: "outer exit" }
    }));
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])), ControlFlow::Break(73));
    assert_eq!(*trace.lock().unwrap(), [
        "outer enter", "inner enter", "body", "body drop", "inner exit", "outer exit"
    ]);
}
