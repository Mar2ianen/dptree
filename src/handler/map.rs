use super::projection::{Projection as ProjectionEffect, ProjectionKind, project};

use crate::{
    Handler, HandlerDescription,
    di::{Asyncify, Injectable},
    send::{MaybeSend, MaybeSync},
};

/// Constructs a handler that passes a value of a new type further.
///
/// The result of invoking `proj` will be added to the container and passed
/// further in a handler chain.
///
/// See also: [`crate::filter_map`].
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
    use super::*;
    use crate::{deps, help_inference};
    use std::ops::ControlFlow;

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
