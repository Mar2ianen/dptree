//! Public dependency signatures and their composition algebra.
use std::{any::TypeId, collections::{BTreeMap, BTreeSet}, hash::{Hash, Hasher}, panic::Location};

/// A run-time handler signature. Used only for run-time type inference and
/// checking of handler chains.
///
/// See [`crate::type_check`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HandlerSignature {
    /// The signature corresponding to [`crate::entry`].
    Entry,
    /// A conservative summary of required inputs and continuation outputs.
    Other {
        /// The map from types that this handler accepts to locations where they
        /// are required in source code.
        obligations: BTreeMap<Type, &'static Location<'static>>,

        /// Types guaranteed to be present when the outer continuation is invoked.
        /// This does not describe the map returned by dispatch on Continue.
        guaranteed_outcomes: BTreeSet<Type>,

        /// The set of types that this handler may provide, but only
        /// conditionally. These types cannot be relied upon by subsequent
        /// handlers.
        conditional_outcomes: BTreeSet<Type>,

        /// Whether this handler might invoke its outer continuation.
        /// A handler can return Continue without invoking it.
        continues: bool,
    },
}

/// A run-time representation of a type. Used only for run-time type inference
/// and checking of handler chains.
///
/// Type name field placed before type identifier field so that the derived Ord
/// implementation sorts types alphabetically.
/// See [`crate::type_check`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Type {
    /// The type name used for printing. DI lookup and composition use `id`;
    /// the public `Type` ordering/equality still includes this label.
    pub name: &'static str,

    /// The unique type identifier.
    pub id: TypeId,
}

impl Hash for Type {
    /// Hashing is done by type identifiers (type names are ignored).
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl Type {
    /// Constructs [`Type`] from a static type.
    #[must_use]
    pub fn of<T>() -> Self
    where
        T: 'static,
    {
        Self { id: TypeId::of::<T>(), name: std::any::type_name::<T>() }
    }
}

pub(super) fn infer_chain(
    self_obligations: &BTreeMap<Type, &'static Location<'static>>,
    self_guaranteed_outcomes: &BTreeSet<Type>,
    self_conditional_outcomes: &BTreeSet<Type>,
    next_obligations: &BTreeMap<Type, &'static Location<'static>>,
    next_guaranteed_outcomes: &BTreeSet<Type>,
    next_conditional_outcomes: &BTreeSet<Type>,
    next_continues: bool,
) -> HandlerSignature {
    let guaranteed_ids: BTreeSet<_> = self_guaranteed_outcomes.iter().map(|ty| ty.id).collect();
    HandlerSignature::Other {
        // Take the union of (the first handler's input types) and (the difference
        // between the second handler's input types and the first handler's output
        // types). The difference is needed because the first handler can pass values to
        // the second one by calling it. The first handler's obligations take priority
        // over those of the second one.
        obligations: next_obligations
            .clone()
            .into_iter()
            .filter(|(ty, _location)| {
                !guaranteed_ids.contains(&ty.id)
            })
            .chain(self_obligations.clone())
            .collect(),

        // Since the first handler can call the second one, guaranteed outcomes are the
        // union of first handler's guaranteed outcomes and next handler's guaranteed
        // outcomes. If the first handler decides not to call the second one, in this
        // situation the guaranteed types can be ignored.
        guaranteed_outcomes: self_guaranteed_outcomes
            .union(next_guaranteed_outcomes)
            .cloned()
            .collect(),

        // Conditional outputs from either continuation remain possible outputs.
        // They never discharge a required input.
        conditional_outcomes: self_conditional_outcomes
            .union(next_conditional_outcomes)
            .cloned()
            .collect(),

        continues: next_continues,
    }
}

pub(super) fn infer_branch(
    self_obligations: &BTreeMap<Type, &'static Location<'static>>,
    self_guaranteed_outcomes: &BTreeSet<Type>,
    self_conditional_outcomes: &BTreeSet<Type>,
    self_continues: bool,
    next_obligations: &BTreeMap<Type, &'static Location<'static>>,
    right_can_miss: bool,
) -> HandlerSignature {
    let obligations = if self_continues {
        let guaranteed_ids: BTreeSet<_> = self_guaranteed_outcomes.iter().map(|ty| ty.id).collect();
        next_obligations
            .iter()
            .filter(|(ty, _)| !guaranteed_ids.contains(&ty.id))
            .map(|(ty, location)| (*ty, *location))
            .chain(self_obligations.clone())
            .collect()
    } else {
        // Keep accepting existing dead branches, but do not require
        // dependencies for code that cannot be invoked.
        self_obligations.clone()
    };

    HandlerSignature::Other {
        obligations,
        guaranteed_outcomes: self_guaranteed_outcomes.clone(),
        conditional_outcomes: self_conditional_outcomes.clone(),
        continues: self_continues && right_can_miss,
    }
}

