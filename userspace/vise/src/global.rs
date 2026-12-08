use core::cell::UnsafeCell;

pub struct Global<T>(UnsafeCell<Option<T>>);

unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
    pub const fn new() -> Self {
        Global(UnsafeCell::new(None))
    }

    pub fn set(&self, value: T) {
        unsafe { *self.0.get() = Some(value) };
    }

    #[allow(clippy::mut_from_ref)]
    pub fn get_or_init(&self, init: impl FnOnce() -> T) -> &mut T {
        let slot = unsafe { &mut *self.0.get() };
        slot.get_or_insert_with(init)
    }

    #[allow(clippy::mut_from_ref)]
    pub fn get(&self) -> Option<&mut T> {
        unsafe { (*self.0.get()).as_mut() }
    }
}

impl<T> Default for Global<T> {
    fn default() -> Self {
        Self::new()
    }
}
