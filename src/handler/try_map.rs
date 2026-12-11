use super::projection::{Projection as ProjectionEffect, ProjectionKind, project};

use crate::{
    Fallible, Handler, HandlerDescription,
    di::{Asyncify, Injectable},
    send::{MaybeSend, MaybeSync},
};

/// Constructs a fallible handler that passes a value of a new type further.
///
/// Like [`map`](crate::map), the result of invoking `proj` is added to the
/// container and passed further down the chain, but `proj` returns
/// [`Result<NewType, E>`]:
///
///  - `Ok(v)`: `v` is inserted into the container and the continuation is
///    called.
///  - `Err(e)`: the handler short-circuits and returns
///    [`std::ops::ControlFlow::Break`] with an error value built from `e`,
///    without calling the continuation.
///
/// The handler `Output` must be fallible (i.e. implement [`Fallible`]); in
/// practice this means it is a `Result<T, E>`, and `E` is the error type that
/// `proj` returns on failure.
///
/// See also: [`try_filter_map`](crate::try_filter_map).
///
/// The projected value temporarily shadows an existing binding of the same
/// type: downstream handlers observe the produced value instead of the old
/// binding. If the continuation returns `Break`, dispatch ends; the produced
/// value is the one downstream observed. If it returns `Continue`, the
/// entire environment from before this handler is restored (#6/#8): the
/// projected binding is rolled back, and any bindings downstream handlers
/// (such as custom [`crate::from_fn`] handlers) inserted, removed, or
/// overwritten while the projected value was in scope are discarded too.
/// This whole-environment restore — not a per-key rollback of only the
/// projected type — is what keeps branch-local bindings from leaking.
/// External side effects are not rolled back.
#[must_use]
#[track_caller]
pub fn try_map<'a, Projection, Output, NewType, Args, Descr>(
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Asyncify<Projection>:
        Injectable<Result<NewType, Output::Error>, Args> + MaybeSend + MaybeSync + 'a,
    Output: Fallible + 'a,
    Output::Error: MaybeSend,
    Descr: HandlerDescription,
    NewType: Send + Sync + 'static,
{
    try_map_with_description(Descr::try_map(), proj)
}

/// The asynchronous version of [`try_map`].
#[must_use]
#[track_caller]
pub fn try_map_async<'a, Projection, Output, NewType, Args, Descr>(
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Projection: Injectable<Result<NewType, Output::Error>, Args> + MaybeSend + MaybeSync + 'a,
    Output: Fallible + 'a,
    Output::Error: MaybeSend,
    Descr: HandlerDescription,
    NewType: Send + Sync + 'static,
{
    try_map_async_with_description(Descr::try_map_async(), proj)
}

/// [`try_map`] with a custom description.
#[must_use]
#[track_caller]
pub fn try_map_with_description<'a, Projection, Output, NewType, Args, Descr>(
    description: Descr,
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Asyncify<Projection>:
        Injectable<Result<NewType, Output::Error>, Args> + MaybeSend + MaybeSync + 'a,
    Output: Fallible + 'a,
    Output::Error: MaybeSend,
    NewType: Send + Sync + 'static,
{
    try_map_async_with_description(description, Asyncify(proj))
}

/// [`try_map_async`] with a custom description.
#[must_use]
#[track_caller]
pub fn try_map_async_with_description<'a, Projection, Output, NewType, Args, Descr>(
    description: Descr,
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Projection: Injectable<Result<NewType, Output::Error>, Args> + MaybeSend + MaybeSync + 'a,
    Output: Fallible + 'a,
    Output::Error: MaybeSend,
    NewType: Send + Sync + 'static,
{
    project(
        description,
        proj,
        |result| match result {
            Ok(value) => ProjectionEffect::Bind(value),
            Err(error) => ProjectionEffect::Stop(Output::from_error(error)),
        },
        ProjectionKind::Required,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{deps, help_inference};
    use std::ops::ControlFlow;

    type Out = Result<i32, &'static str>;

    crate::cross_test! {
        async fn ok_inserts_and_continues() {
            let result = help_inference::<Out>(try_map(move || Ok(123)))
                .endpoint(move |event: i32| async move {
                    assert_eq!(event, 123);
                    Ok(event)
                })
                .dispatch(deps![])
                .await;

            assert_eq!(result, ControlFlow::Break(Ok(123)));
        }

        async fn err_short_circuits_past_endpoint() {
            let result = help_inference::<Out>(try_map(|| Err::<i32, _>("nope")))
                .endpoint(|| async move { unreachable!() })
                .dispatch(deps![])
                .await;

            assert_eq!(result, ControlFlow::Break(Err("nope")));
        }

        async fn async_variant() {
            let result = help_inference::<Out>(try_map_async(move || async move { Ok(123) }))
                .endpoint(move |event: i32| async move { Ok(event) })
                .dispatch(deps![])
                .await;

            assert_eq!(result, ControlFlow::Break(Ok(123)));
        }
    }
}
