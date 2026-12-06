//! The extracted functions call the exact production Reachability implementation.
mod flow;

lean_rust::lean! {
    pub mod spec;
    r#"
    -- Independent transition tables: match on observable path classes.
    def chainInvokes (li lm ri rm : Bool) : Bool :=
      match li, ri with
      | true, true => true
      | _, _ => false

    def chainMisses (li lm ri rm : Bool) : Bool :=
      match lm, li, rm with
      | true, _, _ => true
      | false, true, true => true
      | _, _, _ => false

    def branchInvokes (li lm ri rm : Bool) : Bool :=
      match li, ri, rm with
      | true, false, false => false
      | true, _, _ => true
      | _, _, _ => false

    def branchMisses (li lm ri rm : Bool) : Bool := lm
    "#
}

#[lean_rust::model(refines = spec::chainInvokes, check = false)]
pub fn chain_invokes(li: bool, lm: bool, ri: bool, rm: bool) -> bool {
    flow::Reachability { invokes: li, misses: lm }
        .chain(flow::Reachability { invokes: ri, misses: rm }).invokes
}

#[lean_rust::model(refines = spec::chainMisses, check = false)]
pub fn chain_misses(li: bool, lm: bool, ri: bool, rm: bool) -> bool {
    flow::Reachability { invokes: li, misses: lm }
        .chain(flow::Reachability { invokes: ri, misses: rm }).misses
}

#[lean_rust::model(refines = spec::branchInvokes, check = false)]
pub fn branch_invokes(li: bool, lm: bool, ri: bool, rm: bool) -> bool {
    flow::Reachability { invokes: li, misses: lm }
        .branch(flow::Reachability { invokes: ri, misses: rm }).invokes
}

#[lean_rust::model(refines = spec::branchMisses, check = false)]
pub fn branch_misses(li: bool, lm: bool, ri: bool, rm: bool) -> bool {
    flow::Reachability { invokes: li, misses: lm }
        .branch(flow::Reachability { invokes: ri, misses: rm }).misses
}
