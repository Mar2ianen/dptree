//! Native side of the executable Lean differential. These links resolve to
//! the production modules; there is no second Rust implementation here.
#[path = "src/effects.rs"]
mod effects;
#[path = "src/flow.rs"]
mod flow;

fn main() {
    for branch in [false, true] {
        let op = if branch { "branch" } else { "chain" };
        for li in [false, true] {
            for lm in [false, true] {
                for ri in [false, true] {
                    for rm in [false, true] {
                        let lhs = flow::Reachability { invokes: li, misses: lm };
                        let rhs = flow::Reachability { invokes: ri, misses: rm };
                        let out = if branch { lhs.branch(rhs) } else { lhs.chain(rhs) };
                        println!("{op} {li} {lm} {ri} {rm} {} {}", out.invokes, out.misses);
                    }
                }
            }
        }
    }

    for chain in [false, true] {
        let mode = if chain { effects::Composition::Chain } else { effects::Composition::Branch };
        for invokes in [false, true] {
            for supplied in [false, true] {
                let out = mode.right_effects(invokes, supplied);
                println!(
                    "effects {chain} {invokes} {supplied} {} {}",
                    out.require_input, out.export_outputs
                );
            }
        }
    }
}
