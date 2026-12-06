// Shared, bounded executable oracle. No calls to dptree in the reference evaluator.
use super::engine as dptree;
use dptree::{deps, Handler};
use std::{ops::ControlFlow, sync::{Arc, Mutex}};

#[derive(Debug)]
enum Op {
    Write(u8),
    Read,
    Guard(u8),
    StopIf(u8),
    Branch(Vec<Op>),
}

fn decode(mut bytes: &[u8], depth: u8) -> Vec<Op> {
    let mut ops = Vec::new();
    while let Some((&byte, rest)) = bytes.split_first() {
        bytes = rest;
        let arg = byte >> 3;
        let op = match byte & 7 {
            0 | 1 => Op::Write(arg),
            2 => Op::Guard(arg % 4),
            3 => Op::StopIf(arg % 4),
            4 | 5 if depth > 0 => {
                let len = usize::from(arg).min(bytes.len());
                let (child, remaining) = bytes.split_at(len);
                bytes = remaining;
                Op::Branch(decode(child, depth - 1))
            }
            _ => Op::Read,
        };
        ops.push(op);
    }
    ops
}

// The state here is a plain value, not a DI map. Returning None discards
// local bindings; a child's failed route does not mutate its parent.
fn evaluate(ops: &[Op], mut current: u8, trace: &mut Vec<u8>) -> Option<u8> {
    for op in ops {
        match op {
            Op::Write(value) => current = *value,
            Op::Read => trace.push(current),
            Op::Guard(key) if current % 4 != *key => return None,
            Op::StopIf(key) if current % 4 == *key => return Some(current),
            Op::Branch(child) => {
                if let Some(output) = evaluate(child, current, trace) {
                    return Some(output);
                }
            }
            _ => {}
        }
    }
    None
}

fn compile(ops: &[Op], trace: &Arc<Mutex<Vec<u8>>>) -> Handler<'static, u8> {
    // A neutral non-Entry node allows empty branches and avoids the special
    // Entry signature case; that case is independently covered by red tests.
    let mut h: Handler<u8> = dptree::inspect(|| ());
    for op in ops {
        h = match op {
            Op::Write(value) => {
                let value = *value;
                h.map(move || value)
            }
            Op::Read => {
                let trace = Arc::clone(trace);
                h.inspect(move |value: u8| trace.lock().unwrap().push(value))
            }
            Op::Guard(key) => {
                let key = *key;
                h.filter(move |value: u8| value % 4 == key)
            }
            Op::StopIf(key) => {
                let key = *key;
                h.branch(dptree::filter(move |value: u8| value % 4 == key)
                    .endpoint(|value: u8| async move { value }))
            }
            Op::Branch(child) => h.branch(compile(child, trace)),
        };
    }
    h
}

pub fn check(initial: u8, bytes: &[u8]) -> (Option<u8>, Vec<u8>, Option<u8>) {
    let ops = decode(&bytes[..bytes.len().min(96)], 4);
    let mut expected_trace = Vec::new();
    let expected = evaluate(&ops, initial, &mut expected_trace);
    let trace = Arc::new(Mutex::new(Vec::new()));
    let handler = compile(&ops, &trace);
    let input = deps![initial];
    dptree::type_check(handler.sig(), &input, &[]);
    let result = futures::executor::block_on(handler.dispatch(input));
    let (output, restored) = match result {
        ControlFlow::Break(value) => (Some(value), None),
        ControlFlow::Continue(env) => (None, Some(*env.get::<u8>())),
    };
    assert_eq!(output, expected, "flow mismatch: {ops:?}");
    assert_eq!(restored, if expected.is_none() { Some(initial) } else { None },
        "binding leaked: {ops:?}");
    let actual_trace = trace.lock().unwrap().clone();
    assert_eq!(actual_trace, expected_trace, "trace mismatch: {ops:?}");
    (output, actual_trace, restored)
}
