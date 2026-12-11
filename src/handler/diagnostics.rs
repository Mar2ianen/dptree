//! Validation and error reporting for declared dependencies.
use super::signature::{HandlerSignature, Type};
use crate::di::DependencyMap;
use std::{collections::BTreeSet, fmt::Write};

/// Diagnostics are printed alphabetically by label, even though `Type`
/// identity/ordering is by `TypeId` only (#7).
fn by_label<'a>(types: impl IntoIterator<Item = &'a Type>) -> Vec<&'a Type> {
    let mut types: Vec<&'a Type> = types.into_iter().collect();
    types.sort_by(|a, b| a.name.cmp(b.name).then_with(|| a.id.cmp(&b.id)));
    types
}

fn print_types<'a>(
    types: impl IntoIterator<Item = &'a Type>,
    f: impl Fn(&Type) -> String,
) -> String {
    let mut res = String::new();
    let mut types = types.into_iter();

    if let Some(ty) = types.next() {
        write!(res, "{}", f(ty)).unwrap();
    }
    for ty in types {
        write!(res, "\n    {}", f(ty)).unwrap();
    }

    res
}

/// Performs run-time type checking.
///
/// Validate the declared requirements before [`crate::Handler::execute`] or
/// [`crate::Handler::dispatch`]. This checks type availability, not user
/// callback behavior.
///
/// `sig` can be obtained from [`crate::Handler::sig`]. `assumptions` are added
/// to the types of values from `container`.
///
/// # Panics
///
/// Panics if a declared requirement is absent from both the container and
/// assumptions. The diagnostic includes missing types and their source
/// locations.
///
/// # Examples
///
/// ```should_panic
/// use dptree::prelude::*;
///
/// #[derive(Clone)]
/// struct A;
/// #[derive(Clone)]
/// struct B;
///
/// // Requires both `A` and `B` to be present in the container.
/// let handler: Handler<()> = dptree::entry().filter(|_: A| true).endpoint(|_: B| async { () });
///
/// // Ok.
/// dptree::type_check(handler.sig(), &dptree::deps![A, B], &[]);
///
/// // Panics with a proper message.
/// dptree::type_check(handler.sig(), &dptree::deps![A /* Missing `B` */], &[]);
/// ```
pub fn type_check(sig: &HandlerSignature, container: &DependencyMap, assumptions: &[Type]) {
    let HandlerSignature::Other { obligations, .. } = sig else {
        return;
    };

    let available = |ty: &Type| {
        container.bindings().contains_key(&ty.id) || assumptions.iter().any(|a| a.id == ty.id)
    };
    if obligations.keys().any(|ty| !available(ty)) {
        let provided = container
            .bindings()
            .iter()
            .map(|(id, dep)| Type { id: *id, name: dep.type_name })
            .chain(assumptions.iter().copied())
            .collect::<BTreeSet<_>>();

        let provided_sorted = by_label(provided.iter());
        let required_sorted = by_label(obligations.keys());
        let collisions = required_sorted
            .iter()
            .filter(|ty| !available(ty))
            .flat_map(|ty| {
                provided_sorted
                    .iter()
                    .filter(move |candidate| candidate.name == ty.name && candidate.id != ty.id)
                    .map(move |candidate| {
                        format!(
                            "    Same type name, different TypeId: `{}` requested {:?}, provided \
                             {:?}.\n",
                            ty.name, ty.id, candidate.id
                        )
                    })
            })
            .collect::<String>();
        let required = print_types(required_sorted.iter().copied(), |ty| format!("`{}`", ty.name));
        let provided = print_types(provided_sorted.iter().copied(), |ty| format!("`{}`", ty.name));
        let missing = print_types(by_label(obligations.keys().filter(|ty| !available(ty))), |ty| {
            format!("`{}` from {}", ty.name, obligations[ty])
        });
        panic!(
            "Your handler accepts the following types:\n    {}\nBut only the following values were given to it:\n    {}\nThe missing values are:\n    {}\n\nMake sure all the required values are provided to the handler. For more information, visit <https://docs.rs/dptree/latest/dptree>.\n{}",
            required, provided, missing, collisions,
        );
    }
}
