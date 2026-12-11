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

#[cfg(all(test, feature = "tagged-dependencies"))]
mod tagged_tests {
    use renamed::{Handler, Tagged};
    use std::{future::{Future, ready}, ops::ControlFlow, task::{Context, Poll, Waker}};

    enum Reply {}
    enum Pinned {}

    #[test]
    fn downstream_roles_on_library_msrv() {
        let handler: Handler<u32> = renamed::entry()
            .map(|| Tagged::<Reply, _>::new(23_u32))
            .endpoint(|plain: u32, reply: Tagged<Reply, u32>, pin: Tagged<Pinned, u32>| {
                ready(plain + reply.into_inner() + pin.into_inner())
            });
        let deps = renamed::deps![7_u32, Tagged::<Pinned, _>::new(17_u32)];
        renamed::type_check(handler.sig(), &deps, &[]);
        let mut future = Box::pin(handler.dispatch(deps));
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => assert_eq!(value, ControlFlow::Break(47)),
            Poll::Pending => panic!("immediately ready fixture"),
        }
    }
}
