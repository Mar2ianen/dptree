use dptree::{case, deps, Handler};
use std::ops::ControlFlow;

#[derive(Clone)]
enum Event {
    Unit,
    Tuple(u32),
    Named { value: u32 },
    Other,
}

// Exported macro internals must resolve independently of caller names.
#[test]
fn case_unit_is_independent_of_caller_matches_macro() {
    #[allow(unused_macros)]
    macro_rules! matches {
        ($expr:expr, $pat:pat) => {{ let _ = ::core::matches!($expr, $pat); true }};
    }
    let h: Handler<u32> = case![Event::Unit].endpoint(|| async { 7 });
    assert!(matches_control_flow(h.dispatch(deps![Event::Other])));
    assert_eq!(futures::executor::block_on(h.dispatch(deps![Event::Unit])), ControlFlow::Break(7));
}

fn matches_control_flow(future: impl std::future::Future<Output = ControlFlow<u32, dptree::di::DependencyMap>>) -> bool {
    futures::executor::block_on(future).is_continue()
}

#[test]
fn case_projection_is_independent_of_caller_option_constructor() {
    #[allow(non_snake_case, dead_code)]
    fn Some<T>(_: T) -> Option<T> { Option::None }

    let tuple: Handler<u32> = case![Event::Tuple(value)].endpoint(|value: u32| async move { value });
    let named: Handler<u32> = case![Event::Named { value }].endpoint(|value: u32| async move { value });
    assert_eq!(futures::executor::block_on(tuple.dispatch(deps![Event::Tuple(17)])), ControlFlow::Break(17));
    assert_eq!(futures::executor::block_on(named.dispatch(deps![Event::Named { value: 29 }])), ControlFlow::Break(29));
    assert!(matches_control_flow(tuple.dispatch(deps![Event::Other])));
    assert!(matches_control_flow(named.dispatch(deps![Event::Other])));
}
