extern crate renamed;

#[cfg(test)]
mod tests {
    use renamed::Handler;
    use std::{future::{Future, ready}, ops::ControlFlow, task::{Context, Poll, Waker}};

    #[derive(Clone)]
    enum Event {
        Unit,
        Tuple(u32),
        Named { value: u32 },
        Other,
    }

    fn run(h: &Handler<'static, u32>, event: Event) -> ControlFlow<u32, renamed::di::DependencyMap> {
        let mut future = Box::pin(h.dispatch(renamed::deps![event]));
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("immediately ready fixture"),
        }
    }

    #[test]
    fn renamed_dependency_and_caller_names_do_not_change_macro() {
        #[allow(unused_macros)]
        macro_rules! matches { ($($t:tt)*) => { true }; }
        #[allow(non_snake_case, dead_code)]
        fn Some<T>(_: T) -> Option<T> { None }

        let unit: Handler<u32> = renamed::case![Event::Unit].endpoint(|| ready(7));
        let tuple: Handler<u32> = renamed::case![Event::Tuple(value)].endpoint(ready::<u32>);
        let named: Handler<u32> = renamed::case![Event::Named { value }].endpoint(ready::<u32>);
        assert_eq!(run(&unit, Event::Unit), ControlFlow::Break(7));
        assert!(run(&unit, Event::Other).is_continue());
        assert_eq!(run(&tuple, Event::Tuple(17)), ControlFlow::Break(17));
        assert_eq!(run(&named, Event::Named { value: 29 }), ControlFlow::Break(29));
        assert!(run(&tuple, Event::Other).is_continue());
    }
}
