//! Poll-scoped instrumentation without changing the wrapped future's control flow.
use std::{future::Future, pin::Pin, task::{Context, Poll}};

/// A context entered for each poll and for destruction of an instrumented future.
///
/// The guard is dropped before returning from poll, including Pending. It is
/// never held across an await and may borrow the context. Implementations must
/// not panic in guard destruction. The callbacks may have observable effects.
pub trait PollContext {
    type Guard<'a> where Self: 'a;

    fn enter(&self) -> Self::Guard<'_>;
}

// This does not implement Future: poll_fn borrows it inside the async frame,
// so neither C: Unpin nor unsafe pin projection is required.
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
        self.future.as_mut().expect("future lives until Scoped is dropped").as_mut().poll(cx)
    }
}

impl<C: PollContext, F: Future> Drop for Scoped<C, F> {
    fn drop(&mut self) {
        let _guard = self.context.enter();
        drop(self.future.take());
    }
}
