use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use crate::sys;

const CHUNK: usize = 1 << 20;
const MAP_RW: usize = 0b011;

struct State {
    cur: usize,
    end: usize,
}

pub struct Bump(UnsafeCell<State>);

unsafe impl Sync for Bump {}

impl Bump {
    pub const fn new() -> Self {
        Bump(UnsafeCell::new(State { cur: 0, end: 0 }))
    }
}

unsafe impl GlobalAlloc for Bump {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { unsafe {
        let s = &mut *self.0.get();
        let start = (s.cur + l.align() - 1) & !(l.align() - 1);
        if start + l.size() > s.end {
            let want = l.size().max(CHUNK);
            let r = sys::vm_map(want, MAP_RW);
            if r < 0 {
                return core::ptr::null_mut();
            }
            s.cur = r as usize;
            s.end = s.cur + want;
            return self.alloc(l);
        }
        s.cur = start + l.size();
        start as *mut u8
    }}

    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}
