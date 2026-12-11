//! Independent CPS interpreter over binary trees, three typed slots and exact traces.
use dptree::{di::DependencyMap, Handler, HandlerSignature, Type};
use std::{ops::ControlFlow, sync::{Arc, Mutex}};

type Value = u16;
type Env = [Option<Value>; 3];
type Trace = Vec<(u8, Value)>;
type Shared = Arc<Mutex<Trace>>;
type H = Handler<'static, Result<Value, u8>>;

#[derive(Clone, Debug)]
enum Node {
    Leaf { op: u8, slot: u8, arg: u8, choice: u8 },
    Chain(Box<Node>, Box<Node>),
    Branch(Box<Node>, Box<Node>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Invoke(Env),
    Miss(Env),
    Done(Result<Value, u8>),
    Missing,
}

fn can_invoke(n: &Node) -> bool {
    match n {
        Node::Leaf { op, .. } => *op != 7,
        Node::Chain(a,b) => can_invoke(a) && can_invoke(b),
        Node::Branch(a,b) => can_invoke(a) && can_miss(b),
    }
}
fn can_skip(n: &Node) -> bool {
    match n {
        Node::Leaf { op, .. } => matches!(op, 2 | 4 | 6),
        Node::Chain(a,b) => can_skip(a) || (can_invoke(a) && can_skip(b)),
        Node::Branch(a,_) => can_skip(a),
    }
}
fn can_miss(n: &Node) -> bool { can_invoke(n) || can_skip(n) }

fn decode(data: &[u8], at: &mut usize, depth: u8) -> Node {
    let byte = data.get(*at).copied().unwrap_or(0);
    *at += 1;
    if depth > 0 && *at < data.len() && byte & 3 < 2 {
        let a = Box::new(decode(data, at, depth - 1));
        let b = Box::new(decode(data, at, depth - 1));
        if byte & 3 == 0 && can_invoke(&a) { Node::Chain(a,b) } else { Node::Branch(a,b) }
    } else {
        let arg = data.get(*at).copied().unwrap_or(byte);
        *at += 1;
        Node::Leaf { op: (byte >> 2) & 7, slot: (byte >> 5) % 3, arg, choice: arg % 3 }
    }
}

type K<'a> = dyn FnMut(Env, &mut Trace) -> End + 'a;

// Model continuation scope explicitly: on a miss, projections return their
// original environment; branch runs its right child with a terminal miss.
fn eval(n: &Node, env: Env, trace: &mut Trace, k: &mut K<'_>) -> End {
    match n {
        Node::Chain(a,b) => eval(a, env, trace, &mut |e,t| eval(b,e,t,k)),
        Node::Branch(a,b) => eval(a, env, trace, &mut |e,t| {
            match eval(b,e,t,&mut |e,_| End::Miss(e)) {
                End::Miss(e) => k(e,t),
                other => other,
            }
        }),
        Node::Leaf { op, slot, arg, choice } => {
            let i = usize::from(*slot);
            let value = match op {
                0 | 1 => 0,
                _ => match env[i] { Some(v) => v, None => return End::Missing }
            };
            trace.push((*op, value));
            let out = value.wrapping_add(u16::from(*arg));
            match op {
                0 | 3 => k(env,trace),
                2 if *choice == 0 => End::Miss(env),
                2 => k(env,trace),
                4 | 6 if *choice == 0 => End::Miss(env),
                5 | 6 if *choice == 1 => End::Done(Err(*arg)),
                7 => End::Done(Ok(value)),
                1 | 4 | 5 | 6 => {
                    let mut e = env;
                    e[i] = Some(out);
                    match k(e,trace) {
                        End::Miss(_) => End::Miss(env),
                        other => other,
                    }
                }
                _ => unreachable!(),
            }
        }
    }
}

#[derive(Clone)]
struct Slot<const N: usize>(Value);

fn leaf<const N: usize>(op: u8, arg: u8, choice: u8, trace: Shared) -> H {
    let log = move |v| trace.lock().unwrap().push((op,v));
    match op {
        0 => dptree::inspect(move || log(0)),
        1 => dptree::map_async(move || {
            log(0);
            async move { Slot::<N>(u16::from(arg)) }
        }),
        2 => dptree::filter_async(move |v: Slot<N>| {
            log(v.0);
            async move { choice != 0 }
        }),
        3 => dptree::inspect_async(move |v: Slot<N>| {
            log(v.0);
            async {}
        }),
        4 => dptree::filter_map(move |v: Slot<N>| {
            log(v.0);
            (choice != 0).then_some(Slot::<N>(v.0.wrapping_add(u16::from(arg))))
        }),
        5 => dptree::try_map_async(move |v: Slot<N>| {
            log(v.0);
            async move {
                if choice == 1 { Err(arg) } else { Ok(Slot::<N>(v.0.wrapping_add(u16::from(arg)))) }
            }
        }),
        6 => dptree::try_filter_map_async(move |v: Slot<N>| {
            log(v.0);
            async move {
                match choice {
                    0 => Ok(None),
                    1 => Err(arg),
                    _ => Ok(Some(Slot::<N>(v.0.wrapping_add(u16::from(arg))))),
                }
            }
        }),
        7 => dptree::endpoint(move |v: Slot<N>| {
            log(v.0);
            async move { Ok(v.0) }
        }),
        _ => unreachable!(),
    }
}

fn compile(n: &Node, trace: &Shared) -> H {
    match n {
        Node::Chain(a,b) => compile(a,trace).chain(compile(b,trace)),
        Node::Branch(a,b) => compile(a,trace).branch(compile(b,trace)),
        Node::Leaf { op, slot, arg, choice } => match slot {
            0 => leaf::<0>(*op,*arg,*choice,Arc::clone(trace)),
            1 => leaf::<1>(*op,*arg,*choice,Arc::clone(trace)),
            _ => leaf::<2>(*op,*arg,*choice,Arc::clone(trace)),
        },
    }
}

fn input(env: Env) -> DependencyMap {
    let mut m = DependencyMap::new();
    if let Some(v) = env[0] { m.insert(Slot::<0>(v)); }
    if let Some(v) = env[1] { m.insert(Slot::<1>(v)); }
    if let Some(v) = env[2] { m.insert(Slot::<2>(v)); }
    m
}
fn snapshot(m: &DependencyMap) -> Env {
    [m.try_get::<Slot<0>>().map(|v| v.0),
     m.try_get::<Slot<1>>().map(|v| v.0),
     m.try_get::<Slot<2>>().map(|v| v.0)]
}

// Enumerate concrete guard/error outcomes independently of the selected
// values. This is a brute-force oracle for the small tree static contract.
fn choices(n: &Node) -> Vec<Node> {
    match n {
        Node::Leaf { op,slot,arg,.. } => {
            let vals: &[u8] = match op { 2|4 => &[0,2], 5 => &[1,2], 6 => &[0,1,2], _ => &[2] };
            vals.iter().map(|choice| Node::Leaf { op:*op,slot:*slot,arg:*arg,choice:*choice }).collect()
        }
        Node::Chain(a,b) | Node::Branch(a,b) => {
            let mut out = Vec::new();
            for a in choices(a) {
                for b in choices(b) {
                    let pair = (Box::new(a.clone()),Box::new(b));
                    out.push(if matches!(n,Node::Chain(..)) { Node::Chain(pair.0,pair.1) } else { Node::Branch(pair.0,pair.1) });
                }
            }
            out
        }
    }
}

pub fn check(data: &[u8], exhaustive: bool) {
    let n = decode(data, &mut 0, if exhaustive { 3 } else { 6 });
    let trace = Arc::new(Mutex::new(Vec::new()));
    let h = compile(&n,&trace);
    let (required, continues) = match h.sig() {
        HandlerSignature::Entry => unreachable!(),
        HandlerSignature::Other { obligations, continues, .. } => {
            let known = [Type::of::<Slot<0>>(),Type::of::<Slot<1>>(),Type::of::<Slot<2>>()];
            let mut mask = 0u8;
            for ty in obligations.keys() {
                mask |= 1 << known.iter().position(|k| k == ty).expect("known slot");
            }
            (mask,*continues)
        }
    };
    assert_eq!(continues,can_invoke(&n),"{n:?}");
    let variants = if exhaustive { choices(&n) } else { Vec::new() };
    for mask in 0..8u8 {
        let env: Env = std::array::from_fn(|i| (mask & (1 << i) != 0).then_some(u16::from(mask)*31 + i as u16));
        let accepted = required & !mask == 0;
        if exhaustive {
            let safe = variants.iter().all(|variant| {
                eval(variant,env,&mut Vec::new(),&mut |e,_| End::Invoke(e)) != End::Missing
            });
            assert_eq!(accepted,safe,"{n:?}, mask={mask}");
        }
        if !accepted { continue; }
        let mut expected_trace = Vec::new();
        let expected = eval(&n,env,&mut expected_trace,&mut |e,_| End::Miss(e));
        let deps = input(env);
        dptree::type_check(h.sig(),&deps,&[]);
        let actual = match futures::executor::block_on(h.dispatch(deps)) {
            ControlFlow::Continue(e) => End::Miss(snapshot(&e)),
            ControlFlow::Break(v) => End::Done(v),
        };
        assert_eq!(actual,expected,"{n:?}, mask={mask}");
        assert_eq!(std::mem::take(&mut *trace.lock().unwrap()),expected_trace,"{n:?}, mask={mask}");
    }
}
