//! Standalone dispatch microbenchmark. Run in release mode, one process at a time.
use dptree::{deps, di::DependencyMap, Handler};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::Instant,
};

struct CountingAllocator;
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn allocated(size: usize) {
    CALLS.fetch_add(1, Relaxed);
    BYTES.fetch_add(size, Relaxed);
    let live = LIVE.fetch_add(size, Relaxed) + size;
    PEAK.fetch_max(live, Relaxed);
}

// SAFETY: all allocation operations delegate to System with the original
// pointer/layout; accounting does not affect allocator ownership.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() { allocated(layout.size()); }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() { allocated(layout.size()); }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let new = unsafe { System.realloc(ptr, layout, size) };
        if !new.is_null() {
            LIVE.fetch_sub(layout.size(), Relaxed);
            allocated(size);
        }
        new
    }
}

#[global_allocator]
static ALLOC: CountingAllocator = CountingAllocator;

#[derive(Clone)]
struct Slot<const N: usize>(u64);

fn environment(wide: bool) -> DependencyMap {
    if wide {
        deps![7_u64, Slot::<0>(0), Slot::<1>(1), Slot::<2>(2), Slot::<3>(3),
            Slot::<4>(4), Slot::<5>(5), Slot::<6>(6), Slot::<7>(7),
            Slot::<8>(8), Slot::<9>(9), Slot::<10>(10), Slot::<11>(11),
            Slot::<12>(12), Slot::<13>(13), Slot::<14>(14), Slot::<15>(15)]
    } else {
        deps![7_u64]
    }
}

fn measure(name: &str, h: &Handler<'static, u64>, env: &DependencyMap, iterations: usize) {
    dptree::type_check(h.sig(), env, &[]);
    for _ in 0..256 {
        let _ = black_box(futures::executor::block_on(h.dispatch(env.clone())));
    }
    for sample in 0..5 {
        let calls = CALLS.load(Relaxed);
        let bytes = BYTES.load(Relaxed);
        let live = LIVE.load(Relaxed);
        PEAK.store(live, Relaxed);
        let start = Instant::now();
        for _ in 0..iterations {
            let _ = black_box(futures::executor::block_on(h.dispatch(black_box(env.clone()))));
        }
        let elapsed = start.elapsed();
        let delta_calls = CALLS.load(Relaxed) - calls;
        let delta_bytes = BYTES.load(Relaxed) - bytes;
        let retained = LIVE.load(Relaxed) as i128 - live as i128;
        let peak = PEAK.load(Relaxed).saturating_sub(live);
        println!("{name},{sample},{iterations},{},{delta_calls},{delta_bytes},{peak},{retained}", elapsed.as_nanos());
    }
}

fn main() {
    let n: usize = std::env::args().nth(1).map(|s| s.parse().expect("iterations")).unwrap_or(10000);
    assert!(n > 0);
    println!("case,sample,iterations,ns,alloc_calls,alloc_bytes,peak_extra_live_bytes,retained_bytes");
    let small = environment(false);
    let wide = environment(true);
    let direct: Handler<u64> = dptree::endpoint(|v: u64| async move { v });
    let _ = wide.get::<Slot<0>>().0;
    measure("endpoint_small", &direct, &small, n);
    measure("endpoint_wide", &direct, &wide, n);
    let scoped: Handler<u64> = dptree::entry()
        .branch(dptree::map(|v: u64| v + 1).filter(|_: u64| false))
        .endpoint(|v: u64| async move { v });
    measure("scoped_small", &scoped, &small, n);
    measure("scoped_wide", &scoped, &wide, n);
    let mut deep: Handler<u64> = dptree::entry();
    for _ in 0..32 { deep = deep.map(|v: u64| v.wrapping_add(1)); }
    let deep = deep.endpoint(|v: u64| async move { v });
    measure("32_projections_wide", &deep, &wide, n);
    let mut branches: Handler<u64> = dptree::entry();
    for _ in 0..32 { branches = branches.branch(dptree::filter(|_: u64| false)); }
    let branches = branches.endpoint(|v: u64| async move { v });
    measure("32_misses_wide", &branches, &wide, n);
}
