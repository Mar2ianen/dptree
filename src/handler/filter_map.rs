use super::projection::{project, Projection as ProjectionEffect, ProjectionKind};

use crate::{
    di::{Asyncify, Injectable},
    send::{MaybeSend, MaybeSync},
    Handler, HandlerDescription,
};

/// Constructs a handler that optionally passes a value of a new type further.
///
/// If the `proj` function returns `Some(v)` then `v` will be added to the
/// container and passed further in a handler chain. If the function returns
/// `None`, then the handler will return [`std::ops::ControlFlow::Continue`] with the old
/// container.
///
/// The projected value temporarily shadows an existing binding of the same type.
/// If the continuation returns `Continue`, the original container is returned;
/// external side effects are not rolled back.
#[must_use]
#[track_caller]
pub fn filter_map<'a, Projection, Output, NewType, Args, Descr>(
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Asyncify<Projection>: Injectable<Option<NewType>, Args> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
    Descr: HandlerDescription,
    NewType: Send + Sync + 'static,
{
    filter_map_with_description(Descr::filter_map(), proj)
}

/// The asynchronous version of [`filter_map`].
#[must_use]
#[track_caller]
pub fn filter_map_async<'a, Projection, Output, NewType, Args, Descr>(
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Projection: Injectable<Option<NewType>, Args> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
    Descr: HandlerDescription,
    NewType: Send + Sync + 'static,
{
    filter_map_async_with_description(Descr::filter_map_async(), proj)
}

/// [`filter_map`] with a custom description.
#[must_use]
#[track_caller]
pub fn filter_map_with_description<'a, Projection, Output, NewType, Args, Descr>(
    description: Descr,
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Asyncify<Projection>: Injectable<Option<NewType>, Args> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
    NewType: Send + Sync + 'static,
{
    filter_map_async_with_description(description, Asyncify(proj))
}

/// [`filter_map_async`] with a custom description.
#[must_use]
#[track_caller]
pub fn filter_map_async_with_description<'a, Projection, Output, NewType, Args, Descr>(
    description: Descr,
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Projection: Injectable<Option<NewType>, Args> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
    NewType: Send + Sync + 'static,
{
    project(
        description,
        proj,
        |result| match result {
            Some(value) => ProjectionEffect::Bind(value),
            None => ProjectionEffect::Miss,
        },
        ProjectionKind::Optional,
    )
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;
    use super::*;
    use crate::{deps, help_inference};

    crate::cross_test! {
        async fn test_some() {
            let value = 123;

            let result = help_inference(filter_map(move || Some(value)))
                .endpoint(move |event: i32| async move {
                    assert_eq!(event, value);
                    value
                })
                .dispatch(deps![])
                .await;

            assert!(result == ControlFlow::Break(value));
        }

        async fn test_none() {
            let result = help_inference(filter_map(|| None::<i32>))
                .endpoint(|| async move { unreachable!() })
                .dispatch(deps![])
                .await;

            assert!(result == ControlFlow::Continue(crate::deps![]));
        }
    }
}
