//! The extracted functions call the exact production Reachability implementation.
mod flow;
mod effects;

lean_rust::lean! {
    pub mod spec;
    r#"
    -- Independent transition tables: match on observable path classes.
    def chainInvokes (li _lm ri _rm : Bool) : Bool :=
      match li, ri with
      | true, true => true
      | _, _ => false

    def chainMisses (li lm _ri rm : Bool) : Bool :=
      match lm, li, rm with
      | true, _, _ => true
      | false, true, true => true
      | _, _, _ => false

    def branchInvokes (li _lm ri rm : Bool) : Bool :=
      match li, ri, rm with
      | true, false, false => false
      | true, _, _ => true
      | _, _, _ => false

    def branchMisses (_li lm _ri _rm : Bool) : Bool := lm
    def dependencyInput (_chain invokes supplied : Bool) : Bool :=
      match invokes, supplied with
      | true, false => true
      | _, _ => false

    def dependencyExport (chain _invokes _supplied : Bool) : Bool :=
      match chain with
      | true => true
      | false => false
    "#
}

#[lean_rust::model(refines = spec::chain_invokes, check = false)]
pub fn chain_invokes(li: bool, lm: bool, ri: bool, rm: bool) -> bool {
    flow::Reachability { invokes: li, misses: lm }
        .chain(flow::Reachability { invokes: ri, misses: rm }).invokes
}

#[lean_rust::model(refines = spec::chain_misses, check = false)]
pub fn chain_misses(li: bool, lm: bool, ri: bool, rm: bool) -> bool {
    flow::Reachability { invokes: li, misses: lm }
        .chain(flow::Reachability { invokes: ri, misses: rm }).misses
}

#[lean_rust::model(refines = spec::branch_invokes, check = false)]
pub fn branch_invokes(li: bool, lm: bool, ri: bool, rm: bool) -> bool {
    flow::Reachability { invokes: li, misses: lm }
        .branch(flow::Reachability { invokes: ri, misses: rm }).invokes
}

#[lean_rust::model(refines = spec::branch_misses, check = false)]
pub fn branch_misses(li: bool, lm: bool, ri: bool, rm: bool) -> bool {
    flow::Reachability { invokes: li, misses: lm }
        .branch(flow::Reachability { invokes: ri, misses: rm }).misses
}


#[lean_rust::model(refines = spec::dependency_input, check = false)]
pub fn dependency_input(chain: bool, invokes: bool, supplied: bool) -> bool {
    let mode = if chain { effects::Composition::Chain } else { effects::Composition::Branch };
    mode.right_effects(invokes, supplied).require_input
}

#[lean_rust::model(refines = spec::dependency_export, check = false)]
pub fn dependency_export(chain: bool, invokes: bool, supplied: bool) -> bool {
    let mode = if chain { effects::Composition::Chain } else { effects::Composition::Branch };
    mode.right_effects(invokes, supplied).export_outputs
}
