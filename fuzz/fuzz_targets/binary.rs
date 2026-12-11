#![no_main]
use libfuzzer_sys::fuzz_target;
#[path = "../../tests/support/binary.rs"]
mod oracle;
fuzz_target!(|data: &[u8]| { oracle::check(data, false); oracle::check(&data[..data.len().min(24)], true); });
