#![cfg(not(target_arch = "wasm32"))]

use dptree::di::DependencyMap;
use proptest::prelude::*;

#[derive(Clone, Debug)]
struct Slot<const N: usize>(u8);

type State = [Option<u8>; 3];

fn value<const N: usize>(env: &DependencyMap) -> Option<u8> {
    env.try_get::<Slot<N>>().map(|value| value.0)
}

fn check(env: &DependencyMap, expected: State) {
    assert_eq!([value::<0>(env), value::<1>(env), value::<2>(env)], expected);
}

fn update<const N: usize>(env: &mut DependencyMap, model: &mut State, op: u8, v: u8) {
    match op {
        0 => assert_eq!(env.insert(Slot::<N>(v)).map(|old| old.0), model[N].replace(v)),
        1 => assert_eq!(env.remove::<Slot<N>>().map(|old| old.0), model[N].take()),
        _ => assert_eq!(value::<N>(env), model[N]),
    }
}

fn merge(env: &mut DependencyMap, model: &mut State, mask: u8, v: u8) {
    let mut other = DependencyMap::new();
    if mask & 1 != 0 {
        other.insert(Slot::<0>(v));
        model[0] = Some(v);
    }
    if mask & 2 != 0 {
        other.insert(Slot::<1>(v.wrapping_add(1)));
        model[1] = Some(v.wrapping_add(1));
    }
    if mask & 4 != 0 {
        other.insert(Slot::<2>(v.wrapping_add(2)));
        model[2] = Some(v.wrapping_add(2));
    }
    env.insert_container(other);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4096, ..ProptestConfig::default() })]
    #[test]
    fn semantic_di_state_machine(ops in prop::collection::vec((0u8..5, 0u8..8, any::<u8>()), 0..129)) {
        let mut env = DependencyMap::new();
        let mut model = [None; 3];
        let mut snapshots = Vec::new();
        for (op, slot, v) in ops {
            match op {
                3 => snapshots.push((env.clone(), model)),
                4 => merge(&mut env, &mut model, slot, v),
                _ => match slot % 3 {
                    0 => update::<0>(&mut env, &mut model, op, v),
                    1 => update::<1>(&mut env, &mut model, op, v),
                    _ => update::<2>(&mut env, &mut model, op, v),
                },
            }
            check(&env, model);
        }
        for (snapshot, expected) in snapshots {
            check(&snapshot, expected);
        }
    }
}

#[test]
fn semantic_di_snapshot_identity() {
    use std::sync::Arc;
    let mut env = DependencyMap::new();
    env.insert(Slot::<0>(7));
    let before = env.get::<Slot<0>>();
    let snapshot = env.clone();
    assert!(Arc::ptr_eq(&before, &snapshot.get::<Slot<0>>()));
    let old = env.insert(Slot::<0>(7)).unwrap();
    assert!(Arc::ptr_eq(&before, &old));
    assert!(!Arc::ptr_eq(&old, &env.get::<Slot<0>>()));
    assert!(Arc::ptr_eq(&old, &snapshot.get::<Slot<0>>()));
}
