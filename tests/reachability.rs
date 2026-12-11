#![cfg(not(target_arch = "wasm32"))]

use dptree::{deps, Handler, HandlerSignature};
use std::ops::ControlFlow;

#[derive(Clone, Debug)]
enum Node {
    Pass,
    Guard,
    Stop,
    Chain(Box<Node>, Box<Node>),
    Branch(Box<Node>, Box<Node>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Outcome {
    Invoke,
    Miss,
    Stop,
}

fn shapes(leaves: usize) -> Vec<Node> {
    if leaves == 1 { return vec![Node::Pass, Node::Guard, Node::Stop]; }
    let mut result = Vec::new();
    for split in 1..leaves {
        for left in shapes(split) {
            for right in shapes(leaves - split) {
                let l = Box::new(left.clone());
                let r = Box::new(right.clone());
                result.push(Node::Branch(l.clone(), r.clone()));
                if can_invoke(&left) {
                    result.push(Node::Chain(l, r));
                }
            }
        }
    }
    result
}

fn guard_count(node: &Node) -> usize {
    match node {
        Node::Guard => 1,
        Node::Chain(l, r) | Node::Branch(l, r) => guard_count(l) + guard_count(r),
        _ => 0,
    }
}

// Exhaustive reference interpretation over independent predicate outcomes.
// Unlike the production analyzer it evaluates concrete paths, not summaries.
fn evaluate(node: &Node, bits: usize, offset: usize) -> Outcome {
    match node {
        Node::Pass => Outcome::Invoke,
        Node::Stop => Outcome::Stop,
        Node::Guard => if bits & (1 << offset) != 0 { Outcome::Invoke } else { Outcome::Miss },
        Node::Chain(l, r) => match evaluate(l, bits, offset) {
            Outcome::Invoke => evaluate(r, bits, offset + guard_count(l)),
            other => other,
        },
        Node::Branch(l, r) => match evaluate(l, bits, offset) {
            Outcome::Invoke => match evaluate(r, bits, offset + guard_count(l)) {
                Outcome::Stop => Outcome::Stop,
                _ => Outcome::Invoke,
            },
            other => other,
        },
    }
}

fn can_invoke(node: &Node) -> bool {
    (0..1 << guard_count(node)).any(|bits| evaluate(node, bits, 0) == Outcome::Invoke)
}

fn compile(node: &Node, bits: usize, offset: usize) -> Handler<'static, Outcome> {
    match node {
        Node::Pass => dptree::inspect(|| ()),
        Node::Stop => dptree::endpoint(|| async { Outcome::Stop }),
        Node::Guard => dptree::filter(move || bits & (1 << offset) != 0),
        Node::Chain(l, r) => compile(l, bits, offset).chain(compile(r, bits, offset + guard_count(l))),
        Node::Branch(l, r) => compile(l, bits, offset).branch(compile(r, bits, offset + guard_count(l))),
    }
}

#[test]
fn semantic_reachability_exhaustive_compositions() {
    for leaves in 1..=4 {
        for node in shapes(leaves) {
            let expected = can_invoke(&node);
            for bits in 0..1 << guard_count(&node) {
                let handler = compile(&node, bits, 0);
                assert!(matches!(handler.sig(), HandlerSignature::Other { continues, .. } if *continues == expected),
                    "{:?}", node);
                let result = futures::executor::block_on(handler.execute(deps![], |_| async {
                    ControlFlow::Break(Outcome::Invoke)
                }));
                let actual = match result {
                    ControlFlow::Break(outcome) => outcome,
                    ControlFlow::Continue(_) => Outcome::Miss,
                };
                assert_eq!(actual, evaluate(&node, bits, 0), "{node:?}, mask={bits}");
            }
        }
    }
}
