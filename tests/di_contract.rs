#![cfg(not(target_arch = "wasm32"))]

use dptree::{deps, Handler};
use std::ops::ControlFlow;

#[test]
fn semantic_shadow_is_local_and_preserves_value() {
    let h: Handler<u32> = dptree::inspect(|| ())
        .branch(dptree::map(|| 99_u32).filter(|value: u32| {
            assert_eq!(value, 99);
            false
        }))
        .endpoint(|value: u32| async move { value });
    assert_eq!(futures::executor::block_on(h.dispatch(deps![7_u32])),
        ControlFlow::Break(7));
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
    assert_eq!(futures::executor::block_on(h.dispatch(deps![])),
        ControlFlow::Break(Err(7)));
}

#[test]
fn semantic_pending_projection_is_cancelled() {
    use std::{future::{pending, Future}, sync::{Arc, atomic::{AtomicUsize, Ordering}}, task::{Context, Poll}};
    struct DropProbe(Arc<AtomicUsize>);
    impl Drop for DropProbe {
        fn drop(&mut self) { self.0.fetch_add(1, Ordering::SeqCst); }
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
    }).endpoint(|_: u32| async { panic!("pending projection reached endpoint") });
    let mut future = Box::pin(h.dispatch(deps![]));
    let waker = futures::task::noop_waker();
    let mut cx = Context::from_waker(&waker);
    assert!(matches!(future.as_mut().poll(&mut cx), Poll::Pending));
    assert_eq!(count.load(Ordering::SeqCst), 0);
    drop(future);
    assert_eq!(count.load(Ordering::SeqCst), 1);
}
