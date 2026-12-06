#![no_main]
use libfuzzer_sys::fuzz_target;
#[path = "../../tests/support/mod.rs"]
mod support;

fuzz_target!(|data: &[u8]| {
    if let Some((&initial, program)) = data.split_first() {
        support::check(initial, program);
    }
});
