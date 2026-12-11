#[path = "support/binary.rs"]
mod oracle;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig { cases: 4096, ..ProptestConfig::default() })]
    #[test]
    fn binary_tree_runtime_matches_independent_cps(data in prop::collection::vec(any::<u8>(), 0..129)) {
        oracle::check(&data, false);
    }
    #[test]
    fn binary_tree_static_requirements_match_all_concrete_paths(data in prop::collection::vec(any::<u8>(), 0..25)) {
        oracle::check(&data, true);
    }
}
