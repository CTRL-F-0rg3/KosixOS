use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::ptr::null_mut;

use crate::sys;

const PAGE: usize = 4096;
const CHUNK: usize = 256 * 1024;
const MIN_SHIFT: usize = 4;
const CLASSES: usize = 9;
const MAP_RW: usize = 0b011;

struct FreeBlock {
    next: *mut FreeBlock,
}

struct State {
    free: [*mut FreeBlock; CLASSES],
    cur: usize,
    end: usize,
}

pub struct Heap(UnsafeCell<State>);

unsafe impl Sync for Heap {}

impl Heap {
    pub const fn new() -> Self {
        Heap(UnsafeCell::new(State { free: [null_mut(); CLASSES], cur: 0, end: 0 }))
    }
}

impl Default for Heap {
    fn default() -> Self {
        Self::new()
    }
}

fn class_of(layout: &Layout) -> Option<usize> {
    let size = layout.size().max(layout.align()).max(1 << MIN_SHIFT);
    let class = size.next_power_of_two().trailing_zeros() as usize - MIN_SHIFT;
    (class < CLASSES).then_some(class)
}

fn large_len(layout: &Layout) -> usize {
    (layout.size() + PAGE - 1) & !(PAGE - 1)
}

impl State {
    fn carve(&mut self, size: usize) -> *mut u8 {
        let align = size.min(PAGE);
        self.cur = (self.cur + align - 1) & !(align - 1);
        if self.cur + size > self.end {
            let r = sys::vm_map(CHUNK, MAP_RW);
            if r < 0 {
                return null_mut();
            }
            self.cur = r as usize;
            self.end = self.cur + CHUNK;
        }
        let p = self.cur;
        self.cur += size;
        p as *mut u8
    }
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let s = unsafe { &mut *self.0.get() };
        match class_of(&layout) {
            Some(class) => {
                let head = s.free[class];
                if head.is_null() {
                    s.carve(1 << (class + MIN_SHIFT))
                } else {
                    s.free[class] = unsafe { (*head).next };
                    head as *mut u8
                }
            }
            None => {
                let r = sys::vm_map(large_len(&layout), MAP_RW);
                if r < 0 { null_mut() } else { r as *mut u8 }
            }
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let s = unsafe { &mut *self.0.get() };
        match class_of(&layout) {
            Some(class) => {
                let block = ptr as *mut FreeBlock;
                unsafe { (*block).next = s.free[class] };
                s.free[class] = block;
            }
            None => {
                sys::vm_unmap(ptr as usize, large_len(&layout));
            }
        }
    }
}
