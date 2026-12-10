#[cfg(feature = "mimalloc")]
use mimalloc::MiMalloc as Backing;
#[cfg(not(feature = "mimalloc"))]
use std::alloc::System as Backing;
use std::{
    alloc::{GlobalAlloc, Layout},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};
static COUNT: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
pub struct Counted;
// SAFETY: every allocation/deallocation uses the same System allocator, with
// exactly its original layout. Accounting never allocates or changes pointers.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { Backing.alloc(l) };
        if !p.is_null() {
            COUNT.fetch_add(1, Relaxed);
            BYTES.fetch_add(l.size(), Relaxed);
            let live = LIVE.fetch_add(l.size(), Relaxed) + l.size();
            PEAK.fetch_max(live, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size(), Relaxed);
        unsafe { Backing.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = unsafe { Backing.realloc(p, l, n) };
        if !q.is_null() {
            COUNT.fetch_add(1, Relaxed);
            BYTES.fetch_add(n, Relaxed);
            let live = if n >= l.size() {
                LIVE.fetch_add(n - l.size(), Relaxed) + n - l.size()
            } else {
                LIVE.fetch_sub(l.size() - n, Relaxed) - (l.size() - n)
            };
            PEAK.fetch_max(live, Relaxed);
        }
        q
    }
}
pub fn begin() -> (usize, usize, usize) {
    let live = LIVE.load(Relaxed);
    PEAK.store(live, Relaxed);
    (COUNT.load(Relaxed), BYTES.load(Relaxed), live)
}
pub fn end(before: (usize, usize, usize)) -> (usize, usize, usize) {
    (
        COUNT.load(Relaxed) - before.0,
        BYTES.load(Relaxed) - before.1,
        PEAK.load(Relaxed).saturating_sub(before.2),
    )
}
