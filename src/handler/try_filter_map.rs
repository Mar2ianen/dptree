use super::projection::{Projection as ProjectionEffect, ProjectionKind, project};

use crate::{
    Fallible, Handler, HandlerDescription,
    di::{Asyncify, Injectable},
    send::{MaybeSend, MaybeSync},
};

/// Constructs a fallible handler that optionally passes a value of a new type
/// further.
///
/// Like [`filter_map`](crate::filter_map), `proj` may add a value to the
/// container, but it returns [`Result<Option<NewType>, E>`]:
///
///  - `Ok(Some(v))`: `v` is inserted into the container and the continuation is
///    called.
///  - `Ok(None)`: the handler returns [`std::ops::ControlFlow::Continue`] (it
///    tries the next branch), just like `filter_map` returning `None`.
///  - `Err(e)`: the handler short-circuits and returns
///    [`std::ops::ControlFlow::Break`] with an error value built from `e`.
///
/// The handler `Output` must be fallible (i.e. implement [`Fallible`]); in
/// practice this means it is a `Result<T, E>`, and `E` is the error type that
/// `proj` returns on failure.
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
pub fn try_filter_map<'a, Projection, Output, NewType, Args, Descr>(
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Asyncify<Projection>:
        Injectable<Result<Option<NewType>, Output::Error>, Args> + MaybeSend + MaybeSync + 'a,
    Output: Fallible + 'a,
    Output::Error: MaybeSend,
    Descr: HandlerDescription,
    NewType: Send + Sync + 'static,
{
    try_filter_map_with_description(Descr::try_filter_map(), proj)
}

/// The asynchronous version of [`try_filter_map`].
#[must_use]
#[track_caller]
pub fn try_filter_map_async<'a, Projection, Output, NewType, Args, Descr>(
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Projection:
        Injectable<Result<Option<NewType>, Output::Error>, Args> + MaybeSend + MaybeSync + 'a,
    Output: Fallible + 'a,
    Output::Error: MaybeSend,
    Descr: HandlerDescription,
    NewType: Send + Sync + 'static,
{
    try_filter_map_async_with_description(Descr::try_filter_map_async(), proj)
}

/// [`try_filter_map`] with a custom description.
#[must_use]
#[track_caller]
pub fn try_filter_map_with_description<'a, Projection, Output, NewType, Args, Descr>(
    description: Descr,
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Asyncify<Projection>:
        Injectable<Result<Option<NewType>, Output::Error>, Args> + MaybeSend + MaybeSync + 'a,
    Output: Fallible + 'a,
    Output::Error: MaybeSend,
    NewType: Send + Sync + 'static,
{
    try_filter_map_async_with_description(description, Asyncify(proj))
}

/// [`try_filter_map_async`] with a custom description.
#[must_use]
#[track_caller]
pub fn try_filter_map_async_with_description<'a, Projection, Output, NewType, Args, Descr>(
    description: Descr,
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Projection:
        Injectable<Result<Option<NewType>, Output::Error>, Args> + MaybeSend + MaybeSync + 'a,
    Output: Fallible + 'a,
    Output::Error: MaybeSend,
    NewType: Send + Sync + 'static,
{
    project(
        description,
        proj,
        |result| match result {
            Ok(Some(value)) => ProjectionEffect::Bind(value),
            Ok(None) => ProjectionEffect::Miss,
            Err(error) => ProjectionEffect::Stop(Output::from_error(error)),
        },
        ProjectionKind::Optional,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{deps, help_inference};
    use std::ops::ControlFlow;

    type Out = Result<i32, &'static str>;

    crate::cross_test! {
        async fn ok_some_inserts_and_continues() {
            let result = help_inference::<Out>(try_filter_map(move || Ok(Some(123))))
                .endpoint(move |event: i32| async move {
                    assert_eq!(event, 123);
                    Ok(event)
                })
                .dispatch(deps![])
                .await;

            assert_eq!(result, ControlFlow::Break(Ok(123)));
        }

        async fn ok_none_continues_to_next_branch() {
            let result = help_inference::<Out>(try_filter_map(|| Ok::<Option<i32>, &str>(None)))
                .endpoint(|| async move { unreachable!() })
                .dispatch(deps![])
                .await;

            assert!(matches!(result, ControlFlow::Continue(_)));
        }

        async fn err_short_circuits_past_endpoint() {
            let result = help_inference::<Out>(try_filter_map(|| Err::<Option<i32>, _>("nope")))
                .endpoint(|| async move { unreachable!() })
                .dispatch(deps![])
                .await;

            assert_eq!(result, ControlFlow::Break(Err("nope")));
        }

        async fn async_variant() {
            let result = help_inference::<Out>(try_filter_map_async(move || async move {
                Ok::<Option<i32>, &str>(Some(123))
            }))
            .endpoint(move |event: i32| async move { Ok(event) })
            .dispatch(deps![])
            .await;

            assert_eq!(result, ControlFlow::Break(Ok(123)));
        }
    }
}
