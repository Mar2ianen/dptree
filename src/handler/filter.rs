use super::guard::{guard, Decision};

use crate::{
    di::{Asyncify, Injectable},
    handler::core::Handler,
    send::{MaybeSend, MaybeSync},
    HandlerDescription,
};

/// Constructs a handler that filters input with the predicate `pred`.
///
/// The predicate receives its declared dependencies. True invokes the outer
/// continuation; false returns [`ControlFlow::Continue`](std::ops::ControlFlow::Continue)
/// without invoking it.
#[must_use]
#[track_caller]
pub fn filter<'a, Pred, Output, FnArgs, Descr>(pred: Pred) -> Handler<'a, Output, Descr>
where
    Asyncify<Pred>: Injectable<bool, FnArgs> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
    Descr: HandlerDescription,
{
    filter_with_description(Descr::filter(), pred)
}

/// The asynchronous version of [`filter`].
#[must_use]
#[track_caller]
pub fn filter_async<'a, Pred, Output, FnArgs, Descr>(pred: Pred) -> Handler<'a, Output, Descr>
where
    Pred: Injectable<bool, FnArgs> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
    Descr: HandlerDescription,
{
    filter_async_with_description(Descr::filter_async(), pred)
}

/// [`filter`] with a custom description.
#[must_use]
#[track_caller]
pub fn filter_with_description<'a, Pred, Output, FnArgs, Descr>(
    description: Descr,
    pred: Pred,
) -> Handler<'a, Output, Descr>
where
    Asyncify<Pred>: Injectable<bool, FnArgs> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
{
    filter_async_with_description(description, Asyncify(pred))
}

/// [`filter_async`] with a custom description.
#[must_use]
#[track_caller]
pub fn filter_async_with_description<'a, Pred, Output, FnArgs, Descr>(
    description: Descr,
    pred: Pred,
) -> Handler<'a, Output, Descr>
where
    Pred: Injectable<bool, FnArgs> + MaybeSend + MaybeSync + 'a,
    Output: 'a,
{
    guard(description, pred, |pass| {
        if pass {
            Decision::Pass
        } else {
            Decision::Miss
        }
    })
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;
    use super::*;
    use crate::{deps, help_inference};

    crate::cross_test! {
        async fn test_filter() {
            let input_value = 123;
            let input = deps![input_value];
            let output = 7;

            let result = help_inference(filter_async(move |event: i32| async move {
                assert_eq!(event, input_value);
                true
            }))
            .endpoint(move |event: i32| async move {
                assert_eq!(event, input_value);
                output
            })
            .dispatch(input)
            .await;

            assert!(result == ControlFlow::Break(output));
        }

        async fn test_and_then_filter() {
            let input = 123;
            let output = 7;

            let result = help_inference(filter(move |event: i32| {
                assert_eq!(event, input);
                true
            }))
            .chain(
                filter_async(move |event: i32| async move {
                    assert_eq!(event, input);
                    true
                })
                .endpoint(move |event: i32| async move {
                    assert_eq!(event, input);
                    output
                }),
            )
            .dispatch(deps![input])
            .await;

            assert!(result == ControlFlow::Break(output));
        }
    }
}
