use crate::{
    description,
    prelude::DependencyMap,
    send::{BoxFuture, MaybeSend, MaybeSync},
    HandlerDescription,
};

use std::{collections::BTreeSet, future::Future, ops::ControlFlow, sync::Arc};
use super::signature::{infer_chain, infer_branch, HandlerSignature};

/// An instance that receives an input and decides whether to break a chain or
/// pass the value further.
///
/// In order to create this structure, you can use the predefined functions from
/// [`crate`].
///
/// ## The difference between chaining and branching
///
/// Handlers can be chained via [`Handler::chain`] and branched via
/// [`Handler::branch`]. To understand the difference between the two, consider
/// the following examples: `a.chain(b).c` and `a.branch(b).c`.
///
/// In `a.chain(b).c`, the handler `a` is given the rest of the handler chain,
/// `b` and `c`; if `a` decides to pass the value further, it invokes `b`. Then,
/// if `b` decides to pass the value further, it invokes `c`. Thus, the handler
/// chain is _linear_.
///
/// In `a.branch(b).c`, if `a` decides to pass the value further, it invokes
/// `b`. But since `b` is "branched", it receives an empty chain, so it cannot
/// invoke `c`. Instead, if `b` decides to continue execution
/// ([`ControlFlow::Continue`]), `a` invokes `c`; otherwise
/// ([`ControlFlow::Break`]), the process is terminated. The handler chain is
/// _nested_.
///
/// To sum up, chaining looks like this:
///
/// ```txt
/// a -> b -> c
/// ```
///
/// And branching looks like this:
///
/// ```txt
/// a -> b
///   -> c
/// ```
///
/// A chained filter that declines skips the outer continuation. A branched
/// filter that declines returns to the outer continuation, provided `a` called
/// its continuation. A `Break` from either handler terminates dispatch.
pub struct Handler<'a, Output, Descr = description::Unspecified> {
    data: Arc<HandlerData<Descr, DynFn<'a, Output>>>,
}

struct HandlerData<Descr, F: ?Sized> {
    description: Descr,
    sig: HandlerSignature,
    // May return Continue without invoking the outer continuation.
    may_skip: bool,
    f: F,
}

#[cfg(not(target_arch = "wasm32"))]
type DynFn<'a, Output> =
    dyn Fn(DependencyMap, Cont<'a, Output>) -> HandlerResult<'a, Output> + Send + Sync + 'a;
#[cfg(target_arch = "wasm32")]
type DynFn<'a, Output> = dyn Fn(DependencyMap, Cont<'a, Output>) -> HandlerResult<'a, Output> + 'a;

/// A continuation representing the rest of a handler chain.
pub type Cont<'a, Output> = ContInner<'a, Output>;
#[cfg(not(target_arch = "wasm32"))]
type ContInner<'a, Output> =
    Box<dyn FnOnce(DependencyMap) -> HandlerResult<'a, Output> + Send + Sync + 'a>;
#[cfg(target_arch = "wasm32")]
type ContInner<'a, Output> = Box<dyn FnOnce(DependencyMap) -> HandlerResult<'a, Output> + 'a>;

/// An output type produced by a handler.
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
        let required_update_kinds_set = self.description().merge_chain(next.description());

        let may_skip = self.data.may_skip || (self.can_continue() && next.data.may_skip);
        let new_sig = match (&self.data.sig, &next.data.sig) {
            (_, HandlerSignature::Entry) => {
                panic!("Ill-typed handler chain: the second handler cannot be an entry")
            }
            (HandlerSignature::Entry, other_sig @ HandlerSignature::Other { .. }) => {
                other_sig.clone()
            }
            (
                HandlerSignature::Other {
                    obligations: self_obligations,
                    guaranteed_outcomes: self_guaranteed_outcomes,
                    conditional_outcomes: self_conditional_outcomes,
                    continues: self_continues,
                },
                HandlerSignature::Other {
                    obligations: next_obligations,
                    guaranteed_outcomes: next_guaranteed_outcomes,
                    conditional_outcomes: next_conditional_outcomes,
                    continues: next_continues,
                },
            ) => {
                if !self_continues {
                    panic!(
                        "Dead code detected: since the first handler aborts execution, the second \
                         handler will never be called."
                    );
                }

                infer_chain(
                    self_obligations,
                    self_guaranteed_outcomes,
                    self_conditional_outcomes,
                    next_obligations,
                    next_guaranteed_outcomes,
                    next_conditional_outcomes,
                    *next_continues,
                )
            }
        };

        from_fn_with_flow(
            required_update_kinds_set,
            move |event, cont| {
                let this = self.clone();
                let next = next.clone();

                this.execute(event, |event| next.execute(event, cont))
            },
            new_sig,
            may_skip,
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

        let may_skip = self.data.may_skip;
        let right_can_miss = next.can_continue() || next.data.may_skip;
        let new_sig = match (&self.data.sig, &next.data.sig) {
            (_, HandlerSignature::Entry) => {
                panic!("Ill-typed handler branch: the second handler cannot be an entry")
            }
            (HandlerSignature::Entry, HandlerSignature::Other { obligations, .. }) => {
                // A branch runs dispatch, not execute: its local projections are
                // gone when it returns Continue. Never export its outputs.
                HandlerSignature::Other {
                    obligations: obligations.clone(),
                    guaranteed_outcomes: BTreeSet::new(),
                    conditional_outcomes: BTreeSet::new(),
                    continues: right_can_miss,
                }
            }
            (
                HandlerSignature::Other {
                    obligations: self_obligations,
                    guaranteed_outcomes: self_guaranteed_outcomes,
                    conditional_outcomes: self_conditional_outcomes,
                    continues: self_continues,
                },
                HandlerSignature::Other { obligations: next_obligations, .. },
            ) => infer_branch(
                self_obligations,
                self_guaranteed_outcomes,
                self_conditional_outcomes,
                *self_continues,
                next_obligations,
                right_can_miss,
            ),
        };

        from_fn_with_flow(
            required_update_kinds_set,
            move |event, cont| {
                let this = self.clone();
                let next = next.clone();

                this.execute(event, |event| async move {
                    match next.dispatch(event).await {
                        ControlFlow::Continue(event) => cont(event).await,
                        done => done,
                    }
                })
            },
            new_sig,
            may_skip,
        )
    }

    fn can_continue(&self) -> bool {
        match &self.data.sig {
            HandlerSignature::Entry => true,
            HandlerSignature::Other { continues, .. } => *continues,
        }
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
        self.clone().execute(input, |event| async move { ControlFlow::Continue(event) }).await
    }

    /// Returns the description associated with this handler.
    pub fn description(&self) -> &Descr {
        &self.data.description
    }

    /// Returns this handler's run-time type signature.
    pub fn sig(&self) -> &HandlerSignature {
        &self.data.sig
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
    // Custom handlers may return Continue without calling their continuation.
    // The existing public signature cannot express that distinction.
    from_fn_with_flow(description, f, sig, true)
}

pub(crate) fn from_fn_with_flow<'a, F, Fut, Output, Descr>(
    description: Descr,
    f: F,
    sig: HandlerSignature,
    may_skip: bool,
) -> Handler<'a, Output, Descr>
where
    F: Fn(DependencyMap, Cont<'a, Output>) -> Fut,
    F: MaybeSend + MaybeSync + 'a,
    Fut: Future<Output = ControlFlow<Output, DependencyMap>> + MaybeSend + 'a,
{
    Handler {
        data: Arc::new(HandlerData {
            f: move |event, cont| Box::pin(f(event, cont)) as HandlerResult<_>,
            description,
            sig,
            may_skip,
        }),
    }
}

/// Constructs an entry point handler.
///
/// This function is only used to specify other handlers upon it (see the root
/// examples).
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
    from_fn_with_flow(Descr::entry(), |event, cont| cont(event), HandlerSignature::Entry, false)
}

#[cfg(test)]
pub(crate) fn help_inference<Output>(h: Handler<Output>) -> Handler<Output> {
    h
}


#[cfg(test)]
#[path = "core_tests.rs"]
mod tests;
