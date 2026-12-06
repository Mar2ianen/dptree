//! Public dependency signatures and their composition algebra.
use super::{effects::Composition, flow::Reachability};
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
        /// Required input types and their source locations.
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

/// A concrete type identifier with a diagnostic label.
///
/// Public ordering sorts first by label, then by identifier. DI availability
/// uses only the identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Type {
    /// The type name used for printing. DI lookup and composition use `id`;
    /// the public `Type` ordering/equality still includes this label.
    pub name: &'static str,

    /// The unique type identifier.
    pub id: TypeId,
}

impl Hash for Type {
    /// Hashing uses only the identifier; distinct labels may collide.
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

type Obligations = BTreeMap<Type, &'static Location<'static>>;
type Types = BTreeSet<Type>;

struct Effects<'a> {
    obligations: &'a Obligations,
    guaranteed: &'a Types,
    conditional: &'a Types,
}

impl<'a> Effects<'a> {
    fn of(sig: &'a HandlerSignature) -> Option<Self> {
        match sig {
            HandlerSignature::Entry => None,
            HandlerSignature::Other { obligations, guaranteed_outcomes, conditional_outcomes, .. } =>
                Some(Self { obligations, guaranteed: guaranteed_outcomes, conditional: conditional_outcomes }),
        }
    }

    fn compose(
        &self,
        next: &Self,
        mode: Composition,
        left_invokes: bool,
    ) -> (Obligations, Types, Types) {
        let policy = mode.right_effects(left_invokes, false);
        let mut obligations = self.obligations.clone();
        if policy.require_input {
            let guaranteed_ids: BTreeSet<_> = self.guaranteed.iter().map(|ty| ty.id).collect();
            for (ty, location) in next.obligations {
                if mode.right_effects(left_invokes, guaranteed_ids.contains(&ty.id)).require_input {
                    // Earlier source locations win for the same public Type key.
                    obligations.entry(*ty).or_insert(*location);
                }
            }
        }

        let (guaranteed, conditional) = if policy.export_outputs {
            (
                self.guaranteed.union(next.guaranteed).copied().collect(),
                self.conditional.union(next.conditional).copied().collect(),
            )
        } else {
            (self.guaranteed.clone(), self.conditional.clone())
        };
        (obligations, guaranteed, conditional)
    }
}

/// Shape of a built-in primitive, independent of its callback result.
pub(super) enum PrimitiveKind {
    Inspect,
    Guard,
    Bind(Type),
    OptionalBind(Type),
    Endpoint,
}

pub(super) struct SignatureFlow {
    pub(super) signature: HandlerSignature,
    may_skip: bool,
}

impl SignatureFlow {
    pub(super) fn entry() -> Self {
        Self { signature: HandlerSignature::Entry, may_skip: false }
    }

    pub(super) fn custom(signature: HandlerSignature) -> Self {
        // The public signature cannot distinguish declining from invoking.
        Self { signature, may_skip: true }
    }

    pub(super) fn primitive(obligations: Obligations, kind: PrimitiveKind) -> Self {
        use PrimitiveKind::*;
        let (guaranteed_outcomes, continues, may_skip) = match kind {
            Inspect => (Types::new(), true, false),
            Guard => (Types::new(), true, true),
            Bind(ty) => (Types::from([ty]), true, false),
            OptionalBind(ty) => (Types::from([ty]), true, true),
            Endpoint => (Types::new(), false, false),
        };
        Self {
            signature: HandlerSignature::Other {
                obligations,
                guaranteed_outcomes,
                conditional_outcomes: Types::new(),
                continues,
            },
            may_skip,
        }
    }

    // A non-filtering prefix cannot change the wrapped control-flow effects.
    pub(super) fn prepend_obligations(&self, obligations: Obligations) -> Self {
        let prefix = Self::primitive(obligations, PrimitiveKind::Inspect);
        match &self.signature {
            HandlerSignature::Entry => Self {
                signature: prefix.signature,
                may_skip: self.may_skip,
            },
            HandlerSignature::Other { .. } => prefix.chain(self),
        }
    }

    fn reachability(&self) -> Reachability {
        Reachability {
            invokes: match &self.signature {
                HandlerSignature::Entry => true,
                HandlerSignature::Other { continues, .. } => *continues,
            },
            misses: self.may_skip,
        }
    }

    #[track_caller]
    pub(super) fn chain(&self, next: &Self) -> Self {
        let right = Effects::of(&next.signature)
            .expect("Ill-typed handler chain: the second handler cannot be an entry");
        let flow = self.reachability().chain(next.reachability());
        let signature = match Effects::of(&self.signature) {
            None => next.signature.clone(),
            Some(left) => {
                if !self.reachability().invokes {
                    panic!("Dead code detected: since the first handler aborts execution, the second handler will never be called.");
                }
                let (obligations, guaranteed_outcomes, conditional_outcomes) =
                    left.compose(&right, Composition::Chain, true);
                HandlerSignature::Other {
                    obligations,
                    guaranteed_outcomes,
                    conditional_outcomes,
                    continues: flow.invokes,
                }
            }
        };
        Self { signature, may_skip: flow.misses }
    }

    #[track_caller]
    pub(super) fn branch(&self, next: &Self) -> Self {
        let right = Effects::of(&next.signature)
            .expect("Ill-typed handler branch: the second handler cannot be an entry");
        let left_flow = self.reachability();
        let flow = left_flow.branch(next.reachability());
        // Branch dispatch does not export its locally introduced bindings.
        let (obligations, guaranteed_outcomes, conditional_outcomes) = match Effects::of(&self.signature) {
            None => (right.obligations.clone(), Types::new(), Types::new()),
            Some(left) => left.compose(&right, Composition::Branch, left_flow.invokes),
        };
        Self {
            signature: HandlerSignature::Other {
                obligations,
                guaranteed_outcomes,
                conditional_outcomes,
                continues: flow.invokes,
            },
            may_skip: flow.misses,
        }
    }
}
