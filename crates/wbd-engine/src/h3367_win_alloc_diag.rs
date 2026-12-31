//! H3367 Windows diagnostic-only allocator accounting. No production feature.
//! Counts successful Rust allocation requests (not native heap committed bytes).
//! Does not instrument foreign C/Go/driver allocations. Snapshots are sampled
//! concurrently and may differ by a few in-flight operations.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

struct Accounting;
#[global_allocator]
static ALLOCATOR: Accounting = Accounting;
static LIVE: AtomicU64 = AtomicU64::new(0);
static PEAK: AtomicU64 = AtomicU64::new(0);
static LIVE_BLOCKS: AtomicU64 = AtomicU64::new(0);
static ALLOC_CALLS: AtomicU64 = AtomicU64::new(0);
static FREE_CALLS: AtomicU64 = AtomicU64::new(0);
static REALLOC_CALLS: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static FREE_BYTES: AtomicU64 = AtomicU64::new(0);
static REALLOC_OLD_BYTES: AtomicU64 = AtomicU64::new(0);
static REALLOC_NEW_BYTES: AtomicU64 = AtomicU64::new(0);
fn increase(bytes: u64) {
    let n = LIVE.fetch_add(bytes, Relaxed).wrapping_add(bytes);
    PEAK.fetch_max(n, Relaxed);
}
fn allocated(p: *mut u8, size: usize) {
    if p.is_null() { FAILED.fetch_add(1, Relaxed); return; }
    ALLOC_CALLS.fetch_add(1, Relaxed);
    ALLOC_BYTES.fetch_add(size as u64, Relaxed);
    LIVE_BLOCKS.fetch_add(1, Relaxed);
    increase(size as u64);
}
// SAFETY: all pointer/layout operations delegate unchanged to System.
// Counter updates never allocate, lock, panic or change pointer ownership.
unsafe impl GlobalAlloc for Accounting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        allocated(p, layout.size());
        p
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        allocated(p, layout.size());
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // Subtract before the backend frees, avoiding transient double
        // attribution if another thread is handed the same address.
        LIVE.fetch_sub(layout.size() as u64, Relaxed);
        LIVE_BLOCKS.fetch_sub(1, Relaxed);
        FREE_BYTES.fetch_add(layout.size() as u64, Relaxed);
        FREE_CALLS.fetch_add(1, Relaxed);
        unsafe { System.dealloc(ptr, layout) };
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if p.is_null() { FAILED.fetch_add(1, Relaxed); return p; }
        REALLOC_CALLS.fetch_add(1, Relaxed);
        REALLOC_OLD_BYTES.fetch_add(layout.size() as u64, Relaxed);
        REALLOC_NEW_BYTES.fetch_add(new_size as u64, Relaxed);
        if new_size >= layout.size() { increase((new_size - layout.size()) as u64); }
        else { LIVE.fetch_sub((layout.size() - new_size) as u64, Relaxed); }
        p
    }
}
pub(crate) fn report(stage: &str, owner: u64, registry_entries: usize, owner_refs: usize) {
    // Load counters before the logger; do not measure logging while inside
    // GlobalAlloc. Scope is all Rust requests served by this global allocator.
    let live = LIVE.load(Relaxed);
    let peak = PEAK.load(Relaxed);
    let blocks = LIVE_BLOCKS.load(Relaxed);
    let allocs = ALLOC_CALLS.load(Relaxed);
    let frees = FREE_CALLS.load(Relaxed);
    let reallocs = REALLOC_CALLS.load(Relaxed);
    let alloc_bytes = ALLOC_BYTES.load(Relaxed);
    let free_bytes = FREE_BYTES.load(Relaxed);
    let realloc_old = REALLOC_OLD_BYTES.load(Relaxed);
    let realloc_new = REALLOC_NEW_BYTES.load(Relaxed);
    let failed = FAILED.load(Relaxed);
    eprintln!("H3367_RUST_HEAP stage={stage} owner={owner} registry_entries={registry_entries} owner_refs={owner_refs} live_requested_bytes={live} peak_requested_bytes={peak} live_blocks={blocks} alloc_calls={allocs} free_calls={frees} realloc_calls={reallocs} alloc_bytes={alloc_bytes} free_bytes={free_bytes} realloc_old_bytes={realloc_old} realloc_new_bytes={realloc_new} failed={failed}");
}
