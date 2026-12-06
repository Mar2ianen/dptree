use proptest::prelude::*;

mod fork {
    use dptree_fork as engine;
    pub mod oracle {
        include!("../../tests/support/mod.rs");
    }
}
mod upstream {
    use dptree_upstream as engine;
    pub mod oracle {
        include!("../../tests/support/mod.rs");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4096, ..ProptestConfig::default() })]
    #[test]
    fn public_flow_matches_published_upstream(initial in any::<u8>(), program in prop::collection::vec(any::<u8>(), 0..97)) {
        let local = fork::oracle::check(initial, &program);
        let upstream = upstream::oracle::check(initial, &program);
        prop_assert_eq!(local, upstream);
    }
}
