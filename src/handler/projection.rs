//! The common rollback boundary for built-in projections.
use crate::{di::DependencyMap, Cont, send::MaybeSend};
use std::ops::ControlFlow;

// Keep the original map: custom continuations may change unrelated bindings.
// Returning their map and merely undoing the projected type would not preserve
// the existing semantics.
pub(super) async fn scoped<'a, T, Output>(
    original: DependencyMap,
    value: T,
    cont: Cont<'a, Output>,
) -> ControlFlow<Output, DependencyMap>
where
    T: Send + Sync + 'static,
    Output: 'a + MaybeSend,
{
    let mut intermediate = original.clone();
    intermediate.insert(value);
    match cont(intermediate).await {
        ControlFlow::Continue(_) => ControlFlow::Continue(original),
        ControlFlow::Break(result) => ControlFlow::Break(result),
    }
}
