//! Shared execution and signature boundary for the four projection primitives.

use super::core::from_fn_with_flow;
use crate::{
    di::Injectable,
    send::{MaybeSend, MaybeSync},
    Handler, HandlerDescription, HandlerSignature, Type,
};
use std::{collections::BTreeSet, ops::ControlFlow, sync::Arc};

pub(super) enum Projection<T, Output> {
    Bind(T),
    Miss,
    Stop(Output),
}

// Keep one async state machine, rather than wrapping a scoped async helper.
// The original environment is retained even if a custom continuation modifies
// unrelated bindings; on Continue the entire map must be restored.
#[track_caller]
pub(super) fn project<'a, P, R, T, Output, Args, Descr>(
    description: Descr,
    projection: P,
    classify: fn(R) -> Projection<T, Output>,
    may_skip: bool,
) -> Handler<'a, Output, Descr>
where
    P: Injectable<R, Args> + MaybeSend + MaybeSync + 'a,
    R: 'static,
    T: Send + Sync + 'static,
    Output: 'a,
    Descr: HandlerDescription,
{
    let projection = Arc::new(projection);
    from_fn_with_flow(
        description,
        move |container, cont| {
            let projection = Arc::clone(&projection);
            async move {
                let value = match classify(projection.invoke(&container).await) {
                    Projection::Bind(value) => value,
                    Projection::Miss => return ControlFlow::Continue(container),
                    Projection::Stop(output) => return ControlFlow::Break(output),
                };
                let mut intermediate = container.clone();
                intermediate.insert(value);
                match cont(intermediate).await {
                    ControlFlow::Continue(_) => ControlFlow::Continue(container),
                    ControlFlow::Break(output) => ControlFlow::Break(output),
                }
            }
        },
        HandlerSignature::Other {
            obligations: P::obligations(),
            guaranteed_outcomes: BTreeSet::from([Type::of::<T>()]),
            conditional_outcomes: BTreeSet::new(),
            continues: true,
        },
        may_skip,
    )
}
