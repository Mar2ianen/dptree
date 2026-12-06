#![no_main]
use libfuzzer_sys::fuzz_target;
#[path = "../../tests/support/signature.rs"]
mod oracle;

fuzz_target!(|data: &[u8]| {
    oracle::check(data);
});
