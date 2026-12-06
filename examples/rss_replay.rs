//! Fixed-input native replay for comparison with the ASan fuzz process.
//! RSS is allocator/process memory, not a count of live Rust allocations.
use dptree as engine;
#[path = "../tests/support/mod.rs"]
mod support;

fn rss_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status").unwrap()
        .lines().find_map(|line| {
            line.strip_prefix("VmRSS:").map(|v| v.split_whitespace().next().unwrap().parse().unwrap())
        }).unwrap()
}

fn main() {
    let path = std::env::args().nth(1).expect("input path");
    let runs: usize = std::env::args().nth(2).expect("iterations").parse().unwrap();
    let data = std::fs::read(path).unwrap();
    let (&initial, program) = data.split_first().expect("nonempty fixture");
    for _ in 0..100 { std::hint::black_box(support::check(initial, program)); }
    println!("iterations,rss_kib");
    println!("0,{}", rss_kib());
    for i in 1..=runs {
        std::hint::black_box(support::check(initial, program));
        if i % 1000 == 0 || i == runs {
            println!("{i},{}", rss_kib());
        }
    }
}
