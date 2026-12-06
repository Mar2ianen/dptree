use super::projection::{project, Projection as ProjectionEffect, ProjectionKind};

use crate::{
    di::{Asyncify, Injectable},
    send::{MaybeSend, MaybeSync},
    Fallible, Handler, HandlerDescription,
};

/// Constructs a fallible handler that passes a value of a new type further.
///
/// Like [`map`](crate::map), the result of invoking `proj` is added to the
/// container and passed further down the chain, but `proj` returns
/// [`Result<NewType, E>`]:
///
///  - `Ok(v)`: `v` is inserted into the container and the continuation
///    is called.
///  - `Err(e)`: the handler short-circuits and returns
///    [`std::ops::ControlFlow::Break`] with an error value built from `e`, without
///    calling the continuation.
///
/// The handler `Output` must be fallible (i.e. implement [`Fallible`]); in
/// practice this means it is a `Result<T, E>`, and `E` is the error type that
/// `proj` returns on failure.
///
/// See also: [`try_filter_map`](crate::try_filter_map).
///
/// The projected value temporarily shadows an existing binding of the same type.
/// If the continuation returns `Continue`, the original container is returned;
/// external side effects are not rolled back.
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
    use std::ops::ControlFlow;
    use super::*;
    use crate::{deps, help_inference};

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
