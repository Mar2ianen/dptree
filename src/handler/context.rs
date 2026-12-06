//! Poll-scoped instrumentation without changing the wrapped future's control flow.
use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

/// A context entered for each poll and for normal destruction of an instrumented future.
///
/// The guard is dropped before returning from poll, including Pending. It is
/// never held across an await and may borrow the context. Implementations must
/// not panic in guard destruction. The callbacks may have observable effects.
///
/// If entering the context or polling the future panics, the panic propagates.
/// Destruction during unwinding does not enter the context again. As with other
/// Rust destructors, a panic from a destructor during unwinding can abort.
pub trait PollContext {
    type Guard<'a>
    where
        Self: 'a;

    fn enter(&self) -> Self::Guard<'_>;
}

// poll_fn borrows this state inside the async frame; no unsafe pin projection
// or Unpin bound on the context or future is needed.
pub(super) struct Scoped<C: PollContext, F: Future> {
    context: C,
    future: Option<Pin<Box<F>>>,
}

impl<C: PollContext, F: Future> Scoped<C, F> {
    pub(super) fn new(context: C, future: F) -> Self {
        Self { context, future: Some(Box::pin(future)) }
    }

    pub(super) fn poll(&mut self, cx: &mut Context<'_>) -> Poll<F::Output> {
        let _guard = self.context.enter();
        let result = self.future.as_mut().expect("polled after completion").as_mut().poll(cx);
        if result.is_ready() {
            // Complete destruction under the existing guard, without re-entry.
            drop(self.future.take());
        }
        result
    }
}

impl<C: PollContext, F: Future> Drop for Scoped<C, F> {
    fn drop(&mut self) {
        let Some(future) = self.future.take() else {
            return;
        };
        if std::thread::panicking() {
            // A second call to user code could panic while unwinding.
            drop(future);
        } else {
            let _guard = self.context.enter();
            drop(future);
        }
    }
}
