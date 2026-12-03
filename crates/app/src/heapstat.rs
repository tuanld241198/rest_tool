//! Đếm heap của app (chỉ khi build với feature `heap-stats`, bản phát hành không có).
//!
//! Dùng để đo phần RAM do code app (và egui) cấp phát, tách khỏi RAM của driver OpenGL —
//! thứ chiếm phần lớn Private Bytes nhưng không phụ thuộc code app (xem report 010).
//! Khi tự đóng (RT_GUI_AUTOQUIT_MS), ghi `cur_bytes peak_bytes allocs` vào file `RT_HEAP_STATS`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub struct Counting;

static CUR: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static COUNT: AtomicUsize = AtomicUsize::new(0);

fn grow(n: usize) {
    let c = CUR.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(c, Relaxed);
}

// SAFETY: chỉ chuyển tiếp cho `System`, cộng/trừ bộ đếm.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            grow(l.size());
            COUNT.fetch_add(1, Relaxed);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            grow(l.size());
            COUNT.fetch_add(1, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        CUR.fetch_sub(l.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            CUR.fetch_sub(l.size(), Relaxed);
            grow(new);
        }
        q
    }
}

/// Ghi số đo vào file `RT_HEAP_STATS` (nếu có biến).
pub fn dump() {
    if let Ok(path) = std::env::var("RT_HEAP_STATS") {
        let line = format!(
            "{} {} {}\n",
            CUR.load(Relaxed),
            PEAK.load(Relaxed),
            COUNT.load(Relaxed)
        );
        let _ = std::fs::write(path, line);
    }
}
