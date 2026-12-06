//! Pure reachability algebra; independent of TypeId, allocation and futures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Reachability {
    // The outer continuation may be invoked.
    pub(super) invokes: bool,
    // The handler may return Continue without invoking the outer continuation.
    pub(super) misses: bool,
}

impl Reachability {
    pub(super) fn chain(self, next: Self) -> Self {
        Self {
            invokes: self.invokes && next.invokes,
            misses: self.misses || (self.invokes && next.misses),
        }
    }

    pub(super) fn branch(self, next: Self) -> Self {
        Self {
            invokes: self.invokes && (next.invokes || next.misses),
            misses: self.misses,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Reachability;

    // A bitset of possible observable transitions, not a second Boolean formula.
    // 0: stop only; 1: invoke; 2: miss; 3: invoke or miss.
    fn state(bits: usize) -> Reachability {
        Reachability { invokes: bits & 1 != 0, misses: bits & 2 != 0 }
    }

    #[test]
    fn exhaustive_composition_table() {
        let chain = [[0, 0, 0, 0], [0, 1, 2, 3], [2, 2, 2, 2], [2, 3, 2, 3]];
        let branch = [[0, 0, 0, 0], [0, 1, 1, 1], [2, 2, 2, 2], [2, 3, 3, 3]];
        for (left, row) in chain.iter().enumerate() {
            for (right, expected) in row.iter().enumerate() {
                assert_eq!(state(left).chain(state(right)), state(*expected), "chain: {left} {right}");
                assert_eq!(state(left).branch(state(right)), state(branch[left][right]), "branch: {left} {right}");
            }
        }
    }

    #[test]
    fn chain_associative_for_all_abstract_states() {
        for a in 0..4 {
            for b in 0..4 {
                for c in 0..4 {
                    let (a, b, c) = (state(a), state(b), state(c));
                    assert_eq!(a.chain(b).chain(c), a.chain(b.chain(c)));
                }
            }
        }
    }
}
