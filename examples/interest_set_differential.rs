//! Executable differential for the public InterestSet adapter.
use dptree::{
    HandlerDescription,
    description::{EventKind, InterestSet},
};
use std::{
    collections::HashSet,
    hash::{BuildHasherDefault, Hasher},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Left,
    Right,
}

// Deliberately collide these two different Eq keys. The model assumes
// lawful Eq/Hash; it does not verify the HashSet implementation.
#[derive(Default)]
struct Collision;
impl Hasher for Collision {
    fn finish(&self) -> u64 {
        0
    }

    fn write(&mut self, _bytes: &[u8]) {}
}

type Builder = BuildHasherDefault<Collision>;
impl EventKind<Builder> for Kind {
    fn full_set() -> HashSet<Kind, Builder> {
        [Kind::Left, Kind::Right].into_iter().collect()
    }

    fn empty_set() -> HashSet<Kind, Builder> {
        HashSet::default()
    }
}

fn member(primary: Kind, other: Kind, bits: u8) -> InterestSet<Kind, Builder> {
    // Retain the other key in both sets so confusing colliding Eq keys is
    // observable for every mask, including an empty membership bit.
    let set = |bit| {
        let mut values = Kind::empty_set();
        values.insert(other);
        if bits & bit != 0 {
            values.insert(primary);
        }
        values
    };
    InterestSet { observed: set(2), filtered: set(1) }
}

fn bits(s: &InterestSet<Kind, Builder>, k: Kind) -> u8 {
    2 * u8::from(s.observed.contains(&k)) + u8::from(s.filtered.contains(&k))
}

fn main() {
    for branch in [false, true] {
        for a in 0..4 {
            for b in 0..4 {
                let run = |k, other| {
                    let a = member(k, other, a);
                    let b = member(k, other, b);
                    let result = if branch { a.merge_branch(&b) } else { a.merge_chain(&b) };
                    assert_eq!(bits(&result, other), 3, "lost the other colliding Eq key");
                    bits(&result, k)
                };
                let left = run(Kind::Left, Kind::Right);
                assert_eq!(left, run(Kind::Right, Kind::Left));
                let label = if branch { "branch" } else { "chain" };
                println!("{label} {a} {b} {left}");
            }
        }
    }
}
