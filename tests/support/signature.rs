// Multi-type scope oracle, shared by proptest and libFuzzer.
use dptree::{di::DependencyMap, Handler, HandlerSignature, Type};

#[derive(Clone, Debug)]
struct A;
#[derive(Clone, Debug)]
struct B;

#[derive(Clone, Debug)]
enum Op {
    Add(u8),
    Need(u8),
    Guard(bool),
    Maybe(u8, bool),
    Branch(Vec<Op>),
    StopIf(bool),
}

fn decode(mut data: &[u8], depth: u8) -> Vec<Op> {
    let mut ops = Vec::new();
    while let Some((&byte, rest)) = data.split_first() {
        data = rest;
        let arg = byte >> 3;
        let op = match byte & 7 {
            0 => Op::Add(arg & 1),
            1 => Op::Need(arg & 1),
            2 => Op::Guard(arg & 1 != 0),
            3 => Op::Maybe(arg & 1, arg & 2 != 0),
            4 | 5 if depth != 0 => {
                let (child, rest) = data.split_at(usize::from(arg).min(data.len()));
                data = rest;
                Op::Branch(decode(child, depth - 1))
            }
            6 => Op::StopIf(arg & 1 != 0),
            _ => Op::Need(arg & 1),
        };
        ops.push(op);
    }
    ops
}

// Abstract reference interpreter: filters may pass; a branch never exports
// its locally introduced types. Requirements are accumulated across all
// potentially reachable paths, regardless of the concrete predicate result.
fn missing_requirements(ops: &[Op], mut present: u8) -> u8 {
    let mut missing = 0;
    for op in ops {
        match op {
            Op::Add(slot) | Op::Maybe(slot, _) => present |= 1 << slot,
            Op::Need(slot) => missing |= (1 << slot) & !present,
            Op::Branch(child) => missing |= missing_requirements(child, present),
            Op::Guard(_) | Op::StopIf(_) => {}
        }
    }
    missing
}

fn evaluate(ops: &[Op]) -> bool {
    for op in ops {
        match op {
            Op::Guard(false) | Op::Maybe(_, false) => return false,
            Op::StopIf(true) => return true,
            Op::Branch(child) if evaluate(child) => return true,
            _ => {}
        }
    }
    false
}

fn compile(ops: &[Op]) -> Handler<'static, ()> {
    let mut h: Handler<()> = dptree::entry();
    if ops.is_empty() {
        return h.inspect(|| ());
    }
    for op in ops {
        h = match op {
            Op::Add(0) => h.map(|| A),
            Op::Add(_) => h.map(|| B),
            Op::Need(0) => h.inspect(|_: A| ()),
            Op::Need(_) => h.inspect(|_: B| ()),
            Op::Guard(pass) => { let pass = *pass; h.filter(move || pass) }
            Op::Maybe(0, pass) => { let pass = *pass; h.filter_map(move || pass.then_some(A)) }
            Op::Maybe(_, pass) => { let pass = *pass; h.filter_map(move || pass.then_some(B)) }
            Op::Branch(child) => h.branch(compile(child)),
            Op::StopIf(pass) => {
                let pass = *pass;
                h.branch(dptree::filter(move || pass).endpoint(|| async {}))
            }
        };
    }
    h
}

pub fn check(data: &[u8]) {
    let ops = decode(&data[..data.len().min(96)], 4);
    let handler = compile(&ops);
    let required = match handler.sig() {
        HandlerSignature::Entry => 0,
        HandlerSignature::Other { obligations, continues, .. } => {
            assert!(*continues, "all nodes in this grammar can potentially continue");
            let mut bits = 0;
            for ty in obligations.keys() {
                if *ty == Type::of::<A>() { bits |= 1; }
                else if *ty == Type::of::<B>() { bits |= 2; }
                else { panic!("unexpected obligation {:?}", ty); }
            }
            bits
        }
    };
    assert_eq!(required, missing_requirements(&ops, 0), "{ops:?}");
    // Invalid input is tested via signature introspection: libFuzzer treats
    // even caught panics as failures. Never intentionally panic in the harness.
    for provided in 0..4 {
        if required & !provided != 0 { continue; }
        let mut env = DependencyMap::new();
        if provided & 1 != 0 { env.insert(A); }
        if provided & 2 != 0 { env.insert(B); }
        dptree::type_check(handler.sig(), &env, &[]);
        let result = futures::executor::block_on(handler.dispatch(env));
        assert_eq!(result.is_break(), evaluate(&ops), "{ops:?}");
        if let std::ops::ControlFlow::Continue(env) = result {
            assert_eq!(env.try_get::<A>().is_some(), provided & 1 != 0);
            assert_eq!(env.try_get::<B>().is_some(), provided & 2 != 0);
        }
    }
}
