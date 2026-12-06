use super::projection::{project, Projection as ProjectionEffect, ProjectionKind};

use crate::{
    di::{Asyncify, Injectable},
    send::{MaybeSend, MaybeSync},
    Handler, HandlerDescription,
};

/// Constructs a handler that passes a value of a new type further.
///
/// The result of invoking `proj` will be added to the container and passed
/// further in a handler chain.
///
/// See also: [`crate::filter_map`].
///
/// The projected value temporarily shadows an existing binding of the same type.
/// If the continuation returns Continue, the original container is returned;
/// external side effects are not rolled back.
#[must_use]
#[track_caller]
pub fn map<'a, Projection, Output, NewType, Args, Descr>(
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Asyncify<Projection>: Injectable<NewType, Args> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
    Descr: HandlerDescription,
    NewType: Send + Sync + 'static,
{
    map_with_description(Descr::map(), proj)
}

/// The asynchronous version of [`map`].
#[must_use]
#[track_caller]
pub fn map_async<'a, Projection, Output, NewType, Args, Descr>(
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Projection: Injectable<NewType, Args> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
    Descr: HandlerDescription,
    NewType: Send + Sync + 'static,
{
    map_async_with_description(Descr::map_async(), proj)
}

/// [`map`] with a custom description.
#[must_use]
#[track_caller]
pub fn map_with_description<'a, Projection, Output, NewType, Args, Descr>(
    description: Descr,
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Asyncify<Projection>: Injectable<NewType, Args> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
    Descr: HandlerDescription,
    NewType: Send + Sync + 'static,
{
    map_async_with_description(description, Asyncify(proj))
}

/// [`map_async`] with a custom description.
#[must_use]
#[track_caller]
pub fn map_async_with_description<'a, Projection, Output, NewType, Args, Descr>(
    description: Descr,
    proj: Projection,
) -> Handler<'a, Output, Descr>
where
    Projection: Injectable<NewType, Args> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
    Descr: HandlerDescription,
    NewType: Send + Sync + 'static,
{
    project(description, proj, ProjectionEffect::Bind, ProjectionKind::Required)
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;
    use super::*;
    use crate::{deps, help_inference};

    crate::cross_test! {
        async fn test_map() {
            let value = 123;

            let result = help_inference(map(move || value))
                .endpoint(move |event: i32| async move {
                    assert_eq!(event, value);
                    value
                })
                .dispatch(deps![])
                .await;

            assert!(result == ControlFlow::Break(value));
        }
    }
}
