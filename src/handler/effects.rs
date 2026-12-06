//! Pure policy for the effects contributed by the right side of composition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Composition {
    Chain,
    Branch,
}

pub(super) struct RightEffects {
    pub(super) require_input: bool,
    pub(super) export_outputs: bool,
}

impl Composition {
    pub(super) fn right_effects(self, left_invokes: bool, left_provides_type: bool) -> RightEffects {
        RightEffects {
            require_input: left_invokes && !left_provides_type,
            export_outputs: matches!(self, Self::Chain),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exhaustive_right_effect_policy() {
        for (mode, export) in [(Composition::Chain, true), (Composition::Branch, false)] {
            for (invokes, provides, required) in [
                (false, false, false), (false, true, false),
                (true, false, true), (true, true, false),
            ] {
                let actual = mode.right_effects(invokes, provides);
                assert_eq!(actual.require_input, required);
                assert_eq!(actual.export_outputs, export);
            }
        }
    }
}
