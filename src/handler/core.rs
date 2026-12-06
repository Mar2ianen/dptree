use crate::{
    description,
    di::Injectable,
    PollContext,
    prelude::DependencyMap,
    send::{BoxFuture, MaybeSend, MaybeSync},
    HandlerDescription,
};

use std::{future::Future, ops::ControlFlow, sync::Arc};
use super::signature::{HandlerSignature, SignatureFlow};

/// A composable asynchronous handler with a declared dependency signature.
///
/// A handler receives an environment and a one-shot continuation. It may invoke
/// the continuation, return Continue without invoking it, or terminate with Break.
///
/// ## The difference between chaining and branching
///
/// `a.chain(b).chain(c)` passes control from a to b to c. If b declines,
/// c is not invoked.
///
/// `a.branch(b).chain(c)` runs b with its own terminal continuation inside a.
/// If b returns Continue, c is invoked with that returned environment.
/// If b returns Break, dispatch terminates.
///
/// Built-in projections restore their original environment on Continue.
/// External effects are not rolled back.
pub struct Handler<'a, Output, Descr = description::Unspecified> {
    data: Arc<HandlerData<Descr, DynFn<'a, Output>>>,
}

struct HandlerData<Descr, F: ?Sized> {
    description: Descr,
    flow: SignatureFlow,
    f: F,
}

#[cfg(not(target_arch = "wasm32"))]
type DynFn<'a, Output> =
    dyn Fn(DependencyMap, Cont<'a, Output>) -> HandlerResult<'a, Output> + Send + Sync + 'a;
#[cfg(target_arch = "wasm32")]
type DynFn<'a, Output> = dyn Fn(DependencyMap, Cont<'a, Output>) -> HandlerResult<'a, Output> + 'a;

/// The one-shot continuation of a handler.
pub type Cont<'a, Output> = ContInner<'a, Output>;
#[cfg(not(target_arch = "wasm32"))]
type ContInner<'a, Output> =
    Box<dyn FnOnce(DependencyMap) -> HandlerResult<'a, Output> + Send + Sync + 'a>;
#[cfg(target_arch = "wasm32")]
type ContInner<'a, Output> = Box<dyn FnOnce(DependencyMap) -> HandlerResult<'a, Output> + 'a>;

/// The erased future returned by an executing handler.
pub type HandlerResult<'a, Output> = BoxFuture<'a, ControlFlow<Output, DependencyMap>>;

// `#[derive(Clone)]` obligates all type parameters to satisfy `Clone` as well,
// but we do not need it here because of `Arc`.
impl<Output, Descr> Clone for Handler<'_, Output, Descr> {
    fn clone(&self) -> Self {
        Handler { data: Arc::clone(&self.data) }
    }
}

impl<'a, Output, Descr> Handler<'a, Output, Descr>
where
    Output: 'a,
    Descr: HandlerDescription,
{
    /// Chain two handlers to form a [chain of responsibility].
    ///
    /// Chaining is different from branching. See ["The difference between
    /// chaining and
    /// branching"](#the-difference-between-chaining-and-branching).
    ///
    /// This method makes use of [`HandlerSignature`] (stored in every handler)
    /// to perform run-time type inference of the resulting handler
    /// signature; this information is used by [`crate::type_check`] to make
    /// sure that all required types are provided _before_ execution.
    ///
    /// # Examples
    ///
    /// ```
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() {
    /// use dptree::prelude::*;
    ///
    /// let handler: Handler<_> =
    ///     dptree::filter(|x: i32| x > 0).chain(dptree::endpoint(|| async { "done" }));
    ///
    /// assert_eq!(handler.dispatch(dptree::deps![10]).await, ControlFlow::Break("done"));
    /// assert_eq!(
    ///     handler.dispatch(dptree::deps![-10]).await,
    ///     ControlFlow::Continue(dptree::deps![-10])
    /// );
    ///
    /// # }
    /// ```
    ///
    /// [chain of responsibility]: https://en.wikipedia.org/wiki/Chain-of-responsibility_pattern
    #[must_use]
    #[track_caller]
    pub fn chain(self, next: Self) -> Self {
        let description = self.description().merge_chain(next.description());

        let flow = self.data.flow.chain(&next.data.flow);

        from_fn_with_flow(
            description,
            move |event, cont| {
                let this = self.clone();
                let next = next.clone();

                this.execute(event, |event| next.execute_boxed(event, cont))
            },
            flow,
        )
    }

    /// Branch into a nested handler, then fall through on `Continue`.
    ///
    /// Chaining is different from branching. See ["The difference between
    /// chaining and
    /// branching"](#the-difference-between-chaining-and-branching).
    ///
    /// This method makes use of [`HandlerSignature`] (stored in every handler)
    /// to perform run-time type inference of the resulting handler
    /// signature; this information is used by [`crate::type_check`] to make
    /// sure that all required types are provided _before_ execution.
    ///
    /// # Examples
    ///
    /// ```
    /// use dptree::prelude::*;
    ///
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() {
    ///
    /// #[derive(Debug, PartialEq)]
    /// enum Output {
    ///     Five,
    ///     One,
    ///     GT,
    /// }
    ///
    /// let dispatcher: Handler<_> = dptree::entry()
    ///     .branch(dptree::filter(|num: i32| num == 5).endpoint(|| async move { Output::Five }))
    ///     .branch(dptree::filter(|num: i32| num == 1).endpoint(|| async move { Output::One }))
    ///     .branch(dptree::filter(|num: i32| num > 2).endpoint(|| async move { Output::GT }));
    ///
    /// assert_eq!(dispatcher.dispatch(dptree::deps![5]).await, ControlFlow::Break(Output::Five));
    /// assert_eq!(dispatcher.dispatch(dptree::deps![1]).await, ControlFlow::Break(Output::One));
    /// assert_eq!(dispatcher.dispatch(dptree::deps![3]).await, ControlFlow::Break(Output::GT));
    /// assert_eq!(
    ///     dispatcher.dispatch(dptree::deps![0]).await,
    ///     ControlFlow::Continue(dptree::deps![0])
    /// );
    /// # }
    /// ```
    #[must_use]
    #[track_caller]
    pub fn branch(self, next: Self) -> Self
    where
        Output: MaybeSend,
    {
        let required_update_kinds_set = self.description().merge_branch(next.description());

        let flow = self.data.flow.branch(&next.data.flow);

        from_fn_with_flow(
            required_update_kinds_set,
            move |event, cont| {
                let this = self.clone();
                let next = next.clone();

                this.execute(event, |event| async move {
                    match next.dispatch(event).await {
                        ControlFlow::Continue(event) => cont(event).await,
                        ControlFlow::Break(output) => ControlFlow::Break(output),
                    }
                })
            },
            flow,
        )
    }

    /// Runs a context factory before this handler and enters the context for
    /// each poll and normal destruction of the wrapped future.
    /// During unwinding the remaining future is dropped without re-entering
    /// the context; see [`PollContext`].
    ///
    /// The factory's requirements are added before the wrapped requirements.
    /// The wrapped handler's continuation effects and reachability are retained.
    /// The description conservatively includes arbitrary factory/context effects.
    /// The factory is run even if a subsequent filter declines the event.
    ///
    /// Unlike a general future transformer, this API always polls the actual
    /// handler and returns its unchanged control-flow result.
    #[must_use]
    #[track_caller]
    pub fn with_poll_context<F, C, Args>(self, factory: F) -> Self
    where
        F: Injectable<C, Args> + MaybeSend + MaybeSync + 'a,
        C: PollContext + MaybeSend + 'static,
    {
        let description = Descr::user_defined().merge_chain(self.description());
        let flow = self.data.flow.prepend_obligations(F::obligations());
        let factory = Arc::new(factory);
        from_fn_with_flow(
            description,
            move |deps, cont| {
                let factory = Arc::clone(&factory);
                let handler = self.clone();
                async move {
                    let context = factory.invoke(&deps).await;
                    let mut scoped = super::context::Scoped::new(context, handler.execute_boxed(deps, cont));
                    std::future::poll_fn(|cx| scoped.poll(cx)).await
                }
            },
            flow,
        )
    }

    /// Executes this handler with a continuation.
    ///
    /// Usually, you do not want to call this method by yourself, if you do not
    /// write your own handler implementation. If you wish to execute handler
    /// without a continuation, take a look at the [`Handler::dispatch`] method.
    ///
    /// **NOTE**: If you are using [`DependencyMap`], you should first call
    /// [`crate::type_check`] to type-check your handler against a container;
    /// otherwise, type checking will be delayed until the actual execution,
    /// which can make things harder to debug.
    ///
    /// # Examples
    ///
    /// ```
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() {
    /// use dptree::prelude::*;
    ///
    /// let handler: Handler<_> = dptree::filter(|x: i32| x > 0);
    ///
    /// let output = handler.execute(dptree::deps![10], |_| async { ControlFlow::Break("done") }).await;
    /// assert_eq!(output, ControlFlow::Break("done"));
    ///
    /// # }
    /// ```
    pub async fn execute<Cont, ContFut>(
        self,
        input: DependencyMap,
        cont: Cont,
    ) -> ControlFlow<Output, DependencyMap>
    where
        Cont: FnOnce(DependencyMap) -> ContFut,
        Cont: MaybeSend + MaybeSync + 'a,
        ContFut: Future<Output = ControlFlow<Output, DependencyMap>> + MaybeSend + 'a,
    {
        (self.data.f)(input, Box::new(|event| Box::pin(cont(event)))).await
    }

    // The continuation already has the erased representation. Do not box it
    // again when passing it between composed handlers.
    async fn execute_boxed(
        self,
        input: DependencyMap,
        cont: Cont<'a, Output>,
    ) -> ControlFlow<Output, DependencyMap> {
        (self.data.f)(input, cont).await
    }

    /// Executes this handler.
    ///
    /// Returns [`ControlFlow::Break`] when a handler terminates dispatch (including
    /// fallible handler errors), or [`ControlFlow::Continue`] on fallthrough.
    ///
    /// **NOTE**: If you are using [`DependencyMap`], you should first call
    /// [`crate::type_check`] to type-check your handler against a container;
    /// otherwise, type checking will be delayed until the actual execution,
    /// which can make things harder to debug.
    pub async fn dispatch(&self, input: DependencyMap) -> ControlFlow<Output, DependencyMap> {
        (self.data.f)(input, Box::new(|event| Box::pin(async move { ControlFlow::Continue(event) }))).await
    }

    /// Returns the description associated with this handler.
    pub fn description(&self) -> &Descr {
        &self.data.description
    }

    /// Returns this handler's run-time type signature.
    pub fn sig(&self) -> &HandlerSignature {
        &self.data.flow.signature
    }
}

/// Constructs a handler from a function.
///
/// `sig` is the run-time handler signature used for type inference and
/// checking. Custom handlers must honor their declared obligations and
/// continuation outputs, and preserve incoming types both when calling the
/// continuation and when returning Continue. New bindings returned by a
/// custom branch are not inferred by the built-in analyzer.
///
/// Most of the time, you do not want to use this function. Take a look at more
/// specialised functions: [`crate::endpoint`], [`crate::filter`],
/// [`crate::filter_map`], etc.
#[must_use]
pub fn from_fn<'a, F, Fut, Output, Descr>(f: F, sig: HandlerSignature) -> Handler<'a, Output, Descr>
where
    F: Fn(DependencyMap, Cont<'a, Output>) -> Fut,
    F: MaybeSend + MaybeSync + 'a,
    Fut: Future<Output = ControlFlow<Output, DependencyMap>> + MaybeSend + 'a,
    Descr: HandlerDescription,
{
    from_fn_with_description(Descr::user_defined(), f, sig)
}

/// [`from_fn`] with a custom description.
#[must_use]
pub fn from_fn_with_description<'a, F, Fut, Output, Descr>(
    description: Descr,
    f: F,
    sig: HandlerSignature,
) -> Handler<'a, Output, Descr>
where
    F: Fn(DependencyMap, Cont<'a, Output>) -> Fut,
    F: MaybeSend + MaybeSync + 'a,
    Fut: Future<Output = ControlFlow<Output, DependencyMap>> + MaybeSend + 'a,
{
    from_fn_with_flow(description, f, SignatureFlow::custom(sig))
}

pub(super) fn from_fn_with_flow<'a, F, Fut, Output, Descr>(
    description: Descr,
    f: F,
    flow: SignatureFlow,
) -> Handler<'a, Output, Descr>
where
    F: Fn(DependencyMap, Cont<'a, Output>) -> Fut,
    F: MaybeSend + MaybeSync + 'a,
    Fut: Future<Output = ControlFlow<Output, DependencyMap>> + MaybeSend + 'a,
{
    from_boxed_with_flow(
        description,
        move |event, cont| Box::pin(f(event, cont)) as HandlerResult<'a, Output>,
        flow,
    )
}

// A separate constructor for functions that already return an erased future.
fn from_boxed_with_flow<'a, F, Output, Descr>(
    description: Descr,
    f: F,
    flow: SignatureFlow,
) -> Handler<'a, Output, Descr>
where
    F: Fn(DependencyMap, Cont<'a, Output>) -> HandlerResult<'a, Output>
        + MaybeSend + MaybeSync + 'a,
{
    Handler {
        data: Arc::new(HandlerData {
            f,
            description,
            flow,
        }),
    }
}


/// Constructs an entry point handler.
///
/// The entry forwards its input unchanged to the supplied continuation.
///
/// # Signature
///
/// The run-time type signature of this handler is `HandlerSignature::Entry`.
#[must_use]
#[track_caller]
pub fn entry<'a, Output, Descr>() -> Handler<'a, Output, Descr>
where
    Output: 'a,
    Descr: HandlerDescription,
{
    from_boxed_with_flow(Descr::entry(), |event, cont| cont(event), SignatureFlow::entry())
}

#[cfg(test)]
pub(crate) fn help_inference<Output>(h: Handler<Output>) -> Handler<Output> {
    h
}


#[cfg(test)]
#[path = "core_tests.rs"]
mod tests;
