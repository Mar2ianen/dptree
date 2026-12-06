//! Validation and error reporting for declared dependencies.
use super::signature::{HandlerSignature, Type};
use crate::di::DependencyMap;
use colored::Colorize;
use std::{collections::BTreeSet, fmt::Write};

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
/// If you are using [`DependencyMap`], you should call this function _before_
/// executing the handler via [`Handler::execute`] or [`Handler::dispatch`]. If
/// you do _not_ call this function before execution, type checking will be
/// delayed until the actual execution, which can make things harder to debug.
///
/// `sig` can be obtained from [`Handler::sig`]. `assumptions` are added to the
/// types of values from `container`.
///
/// # Panics
///
/// If `container` does not contain all the types that the handler accepts; in
/// this case, helpful diagnostic information about missing types and code
/// locations is displayed.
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
    match sig {
        HandlerSignature::Entry => {}
        HandlerSignature::Other {
            obligations,
            guaranteed_outcomes: _,
            conditional_outcomes: _,
            continues: _,
        } => {
            // Type names are diagnostic labels. The actual DI key is TypeId.
            let available = |ty: &Type| {
                container.bindings().contains_key(&ty.id) || assumptions.iter().any(|a| a.id == ty.id)
            };
            if obligations.keys().any(|ty| !available(ty)) {
                let container_types = container
                    .bindings()
                    .iter()
                    .map(|(type_id, dep)| Type { id: *type_id, name: dep.type_name })
                    .chain(assumptions.iter().cloned())
                    .collect::<BTreeSet<_>>();

                let handler_accepts_msg = "Your handler accepts the following types:".to_owned();
                let provided_types_msg = "But only the following values were given to it:".to_owned();
                let missing_types_msg = "The missing values are:".to_owned();
                let note_msg = "Make sure all the required values are provided to the handler. For more information, visit <https://docs.rs/dptree/latest/dptree>.".to_owned();

                panic!(
                    "{}\n    {}\n{}\n    {}\n{}\n    {}\n\n{}\n",
                    if cfg!(test) {
                        handler_accepts_msg
                    } else {
                        handler_accepts_msg.red().bold().to_string()
                    },
                    print_types(obligations.keys(), |ty| format!("`{}`", ty.name)),
                    if cfg!(test) {
                        provided_types_msg
                    } else {
                        provided_types_msg.red().bold().to_string()
                    },
                    print_types(&container_types, |ty| format!("`{}`", ty.name)),
                    if cfg!(test) {
                        missing_types_msg
                    } else {
                        missing_types_msg.red().bold().to_string()
                    },
                    print_types(
                        obligations.keys().filter(|ty| !available(ty)),
                        |ty| { format!("`{}` from {}", ty.name, obligations[ty]) },
                    ),
                    note_msg,
                );
            }
        }
    }
}

