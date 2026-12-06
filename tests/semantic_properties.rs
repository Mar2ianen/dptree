#![cfg(not(target_arch = "wasm32"))]

use dptree as engine;
mod support;

use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig { cases: 4096, ..ProptestConfig::default() })]
    #[test]
    fn semantic_matches_reference(initial in any::<u8>(), program in prop::collection::vec(any::<u8>(), 0..97)) {
        support::check(initial, &program);
    }
}

#[test]
fn semantic_exhaustive_two_instructions() {
    // Exhaustively enumerate tags and representative arguments, plus all
    // four guard classes. The larger byte domain is explored by proptest.
    for initial in 0..4 {
        for first in 0..32 {
            for second in 0..32 {
                support::check(initial, &[first, second]);
            }
        }
    }
}

#[test]
fn semantic_explicit_scope_and_stop() {
    // Write inside branch, read inside and outside, reject branch, then stop.
    support::check(3, &[28, 8, 2 | 24, 6, 6, 27]);
    support::check(3, &[6, 27, 6]);
}

#[test]
fn semantic_replay_rss_limit_input() {
    // libFuzzer reported this input when its cumulative RSS reached 2 GiB.
    // The test checks behavior under repeated construction and dispatch; it
    // does not claim that allocator RSS and live allocations are equivalent.
    for _ in 0..10_000 {
        support::check(0xe3, &[0xa2, 0xff, 0xff]);
    }
}
