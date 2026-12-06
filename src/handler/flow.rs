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
