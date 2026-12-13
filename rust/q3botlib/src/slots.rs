//! The botlib's handle tables: the C's fixed arrays of state pointers
//! (`botcharacters`, `botchatstates`, ...) indexed by the `int` handle the
//! game holds. Slot 0 is never used, so a handle of 0 means "none".
//! The callers print their own error for a bad handle.

use std::ffi::c_int;

#[derive(Clone)]
pub struct Slots<T> {
    slots: Vec<Option<T>>,
}

impl<T> Default for Slots<T> {
    /// the botlib's tables all hold MAX_CLIENTS (64) handles
    fn default() -> Self {
        Slots::new(64)
    }
}

impl<T> Slots<T> {
    /// a table of handles 1..=`max`
    pub fn new(max: usize) -> Self {
        Slots { slots: std::iter::repeat_with(|| None).take(max + 1).collect() }
    }

    /// the highest handle
    fn max(&self) -> c_int {
        self.slots.len() as c_int - 1
    }

    /// whether a handle is in 1..=max (it may still be free)
    pub fn in_range(&self, handle: c_int) -> bool {
        handle > 0 && handle <= self.max()
    }

    /// the first free handle, None if the table is full
    pub fn first_free(&self) -> Option<c_int> {
        (1..=self.max()).find(|&h| self.slots[h as usize].is_none())
    }

    /// store a value at the first free handle
    pub fn alloc(&mut self, value: T) -> Option<c_int> {
        let handle = self.first_free()?;
        self.slots[handle as usize] = Some(value);
        Some(handle)
    }

    /// store a value at a handle in range
    pub fn insert(&mut self, handle: c_int, value: T) {
        self.slots[handle as usize] = Some(value);
    }

    /// the value of a handle in range and in use
    pub fn get(&self, handle: c_int) -> Option<&T> {
        if self.in_range(handle) { self.slots[handle as usize].as_ref() } else { None }
    }

    pub fn get_mut(&mut self, handle: c_int) -> Option<&mut T> {
        if self.in_range(handle) { self.slots[handle as usize].as_mut() } else { None }
    }

    /// take the value out of its slot (to work on it beside the rest of the
    /// state); `put_back` returns it
    pub fn take(&mut self, handle: c_int) -> Option<T> {
        if self.in_range(handle) { self.slots[handle as usize].take() } else { None }
    }

    pub fn put_back(&mut self, handle: c_int, value: T) {
        self.insert(handle, value);
    }

    /// free a handle in range
    pub fn free(&mut self, handle: c_int) {
        if self.in_range(handle) {
            self.slots[handle as usize] = None;
        }
    }

    /// the handles in use, in order, with their values
    pub fn iter(&self) -> impl Iterator<Item = (c_int, &T)> {
        self.slots.iter().enumerate().filter_map(|(h, s)| s.as_ref().map(|v| (h as c_int, v)))
    }
}
