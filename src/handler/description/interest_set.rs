use crate::HandlerDescription;

use std::{
    collections::HashSet,
    hash::{BuildHasher, Hash, RandomState},
};

/// Conservative event-kind summary for pre-dispatch filtering.
///
/// This can be useful if you can filter events before they are passed to
/// `dptree`. In this case you should keep updates that are in the `observed`
/// set.
#[derive(Debug, Clone)]
pub struct InterestSet<K, S = RandomState> {
    /// Event kinds potentially observed by this handler.
    ///
    /// I.e. the ones that can cause meaningful side-effects.
    pub observed: HashSet<K, S>,

    /// Event kinds potentially passed to the outer continuation.
    pub filtered: HashSet<K, S>,
}

/// An event kind that can be used with [`InterestSet`].
///
/// Usually this would be implemented by a field-less enumeration of all update
/// kinds.
pub trait EventKind<S = RandomState>: Sized {
    /// Set of all event kinds.
    fn full_set() -> HashSet<Self, S>;

    /// An empty set.
    fn empty_set() -> HashSet<Self, S>;
}

impl<K: EventKind<S>, S> InterestSet<K, S> {
    /// Describes a filter with no observable effects of its own.
    ///
    /// The caller must guarantee that every event reaching the continuation is
    /// in `filtered`. Skipping other events must be observationally equivalent
    /// to executing the filter, including errors and external effects.
    pub fn new_filter(filtered: HashSet<K, S>) -> Self {
        Self { observed: K::empty_set(), filtered }
    }
}

impl<T, S> HandlerDescription for InterestSet<T, S>
where
    T: EventKind<S> + Eq + Hash + Clone,
    S: BuildHasher + Clone,
    T: Send + Sync + 'static,
    S: Send + Sync + 'static,
{
    fn entry() -> Self {
        Self { observed: T::empty_set(), filtered: T::full_set() }
    }

    fn user_defined() -> Self {
        // Unknown callbacks require a conservative upper bound.
        Self { observed: T::full_set(), filtered: T::full_set() }
    }

    fn endpoint() -> Self {
        Self { observed: T::full_set(), filtered: T::empty_set() }
    }

    fn merge_chain(&self, other: &Self) -> Self {
        let mut filtered = HashSet::with_hasher(self.filtered.hasher().clone());
        filtered.extend(self.filtered.intersection(&other.filtered).cloned());
        Self { observed: self.merge_observed(other), filtered }
    }

    fn merge_branch(&self, other: &Self) -> Self {
        // The right branch may decline even when its pass set is empty.
        Self { observed: self.merge_observed(other), filtered: self.filtered.clone() }
    }
}

impl<T, S> InterestSet<T, S>
where
    T: Eq + Hash + Clone,
    S: BuildHasher + Clone,
{
    fn merge_observed(&self, other: &Self) -> HashSet<T, S> {
        let mut observed = self.observed.clone();
        observed.extend(self.filtered.intersection(&other.observed).cloned());
        observed
    }
}

impl<K: Hash + Eq, S: BuildHasher> Eq for InterestSet<K, S> {}

impl<K: Hash + Eq, S: BuildHasher> PartialEq for InterestSet<K, S> {
    fn eq(&self, other: &Self) -> bool {
        let Self { observed: l_obs, filtered: l_flt } = self;
        let Self { observed: r_obs, filtered: r_flt } = other;

        l_obs == r_obs && l_flt == r_flt
    }
}
