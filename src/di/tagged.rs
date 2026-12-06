use std::{fmt, marker::PhantomData};

/// A dependency of type `T` with an explicit compile-time role `Tag`.
///
/// Enable the `tagged-dependencies` feature to use this type. The dependency
/// map keys it by the entire type: `Tagged<A, T>`, `Tagged<B, T>` and untagged
/// `T` are different entries. Inserting a second value of the exact same
/// tagged type still replaces the first. Tags do not change the behavior of
/// untagged dependencies or make missing dependencies a compile-time error.
///
/// The tag is not stored. It can be an uninhabited marker type, and does not
/// need to implement `Clone` to inject a cloneable value.
///
/// ```
/// use dptree::{deps, di::DependencyMap, Tagged};
///
/// enum Original {}
/// enum Replied {}
///
/// let mut deps: DependencyMap = deps![100_u32];
/// deps.insert(Tagged::<Original, _>::new(80_u32));
/// deps.insert(Tagged::<Replied, _>::new(50_u32));
///
/// assert_eq!(*deps.get::<u32>(), 100);
/// assert_eq!(*deps.get::<Tagged<Original, u32>>().as_inner(), 80);
/// assert_eq!(*deps.get::<Tagged<Replied, u32>>().as_inner(), 50);
/// ```
#[repr(transparent)]
pub struct Tagged<Tag, T> {
    inner: T,
    // Use the tag only as a type key; do not inherit its auto-trait or clone
    // requirements and do not allow subtyping of its role.
    tag: PhantomData<fn(Tag) -> Tag>,
}

impl<Tag, T> Tagged<Tag, T> {
    /// Wraps a value with the role `Tag`.
    #[must_use]
    pub const fn new(inner: T) -> Self {
        Self { inner, tag: PhantomData }
    }

    /// Borrows the wrapped value without erasing its role in the map.
    #[must_use]
    pub const fn as_inner(&self) -> &T {
        &self.inner
    }

    /// Unwraps the value.
    #[must_use]
    pub fn into_inner(self) -> T {
        self.inner
    }
}

impl<Tag, T: Clone> Clone for Tagged<Tag, T> {
    fn clone(&self) -> Self {
        Self::new(self.inner.clone())
    }
}

impl<Tag, T: fmt::Debug> fmt::Debug for Tagged<Tag, T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("Tagged").field(&self.inner).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::Tagged;
    use crate::{deps, help_inference, type_check};
    use std::{mem::size_of, ops::ControlFlow, rc::Rc};

    // Marker types need not implement Send, Sync or Clone.
    type Replied = Rc<()>;
    enum Pinned {}

    #[test]
    fn marker_bounds_are_not_inherited_and_aliases_share_the_exact_key() {
        struct NonCloneMarker {
            _local: Rc<()>,
        }
        type Alias = NonCloneMarker;

        fn assert_traits<T: Send + Sync + Clone>() {}
        assert_traits::<Tagged<NonCloneMarker, u32>>();

        let mut env = deps![Tagged::<NonCloneMarker, _>::new(17_u32), 99_u32];
        assert_eq!(*env.get::<Tagged<Alias, u32>>().as_inner(), 17);
        let old = env.insert(Tagged::<Alias, _>::new(23_u32)).unwrap();
        assert_eq!(*old.as_inner(), 17);

        env.insert_container(deps![
            Tagged::<Alias, _>::new(29_u32),
            Tagged::<Pinned, _>::new(31_u32),
        ]);
        assert_eq!(*env.remove::<Tagged<NonCloneMarker, u32>>().unwrap().as_inner(), 29);
        assert!(env.try_get::<Tagged<Alias, u32>>().is_none());
        assert_eq!(*env.get::<Tagged<Pinned, u32>>().as_inner(), 31);
        assert_eq!(*env.get::<u32>(), 99);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn type_check_rejects_missing_or_wrong_role() {
        use std::panic::{catch_unwind, AssertUnwindSafe};

        let h = help_inference(crate::endpoint(|_: Tagged<Replied, u32>| async {}));
        for env in [
            deps![],
            deps![9_u32],
            deps![Tagged::<Pinned, _>::new(9_u32)],
            deps![9_u32, Tagged::<Pinned, _>::new(9_u32)],
        ] {
            assert!(catch_unwind(AssertUnwindSafe(|| type_check(h.sig(), &env, &[]))).is_err());
        }
        type_check(h.sig(), &deps![Tagged::<Replied, _>::new(9_u32)], &[]);
    }

    crate::cross_test! {
        fn exact_tags_have_separate_slots_under_the_same_value_type() {
            let mut deps = deps![100_u32, Tagged::<Replied, _>::new(50_u32)];
            deps.insert(Tagged::<Pinned, _>::new(20_u32));
            let old = deps.insert(Tagged::<Replied, _>::new(51_u32)).unwrap();
            assert_eq!((*old).clone().into_inner(), 50);
            assert_eq!(*deps.get::<Tagged<Replied, u32>>().as_inner(), 51);
            assert_eq!(*deps.get::<Tagged<Pinned, u32>>().as_inner(), 20);
            assert_eq!(*deps.get::<u32>(), 100);
            assert_eq!(size_of::<Tagged<Replied, u32>>(), size_of::<u32>());
        }

        async fn filter_map_preserves_original_and_injects_both_tagged_roles() {
            let handler = help_inference(crate::filter_map(|m: u32| Some(Tagged::<Replied, _>::new(m / 2))))
                .filter_map(|m: u32| Some(Tagged::<Pinned, _>::new(m / 5)))
                .endpoint(|m: u32, reply: Tagged<Replied, u32>, pin: Tagged<Pinned, u32>| async move {
                    (m, reply.into_inner(), pin.into_inner())
                });
            let deps = deps![100_u32];
            type_check(handler.sig(), &deps, &[]);
            assert_eq!(handler.dispatch(deps).await, ControlFlow::Break((100, 50, 20)));
        }

        async fn declining_branch_does_not_change_its_sibling() {
            let skipped = crate::filter_map(|_: u32| Some(Tagged::<Replied, _>::new(50_u32)))
                .filter(|| false)
                .endpoint(|| async { 0 });
            let handler = help_inference(crate::entry())
                .branch(skipped)
                .branch(crate::endpoint(|m: u32, r: Tagged<Replied, u32>| async move {
                    (m + r.into_inner()) as i32
                }));
            let deps = deps![100_u32, Tagged::<Replied, _>::new(40_u32)];
            assert_eq!(handler.dispatch(deps).await, ControlFlow::Break(140));
        }
    }
}
