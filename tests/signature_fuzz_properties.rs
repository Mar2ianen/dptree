#![cfg(not(target_arch = "wasm32"))]

#[path = "support/signature.rs"]
mod oracle;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig { cases: 8192, ..ProptestConfig::default() })]
    #[test]
    fn semantic_signature_multi_type_matches_reference(data in prop::collection::vec(any::<u8>(), 0..97)) {
        oracle::check(&data);
    }
}

#[test]
fn semantic_signature_exhaustive_short_programs() {
    for a in 0..32 {
        for b in 0..32 {
            for c in 0..32 {
                oracle::check(&[a, b, c]);
            }
        }
    }
}
