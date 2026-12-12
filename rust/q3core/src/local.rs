//! Per-thread scalars with `Atomic*`'s method names: the engine's counters
//! and flags that were process-wide statics (`AtomicI32`), so that two
//! engines on two threads of one process each have their own. `static
//! X: LocalI32 = local_i32!(0);`, then `X.load(Relaxed)`.
//!
//! The ordering arguments are ignored: a value is only ever read by the
//! thread that owns it.

use core::cell::Cell;
use std::sync::atomic::Ordering;
use std::thread::LocalKey;

/// An `i32` each thread has its own copy of, from [`local_i32!`]
pub struct LocalI32(&'static LocalKey<Cell<i32>>);

impl LocalI32 {
    #[doc(hidden)]
    pub const fn new(cell: &'static LocalKey<Cell<i32>>) -> Self {
        LocalI32(cell)
    }

    pub fn load(&self, _: Ordering) -> i32 {
        self.0.get()
    }

    pub fn store(&self, v: i32, _: Ordering) {
        self.0.set(v)
    }

    pub fn swap(&self, v: i32, _: Ordering) -> i32 {
        self.0.replace(v)
    }

    pub fn fetch_add(&self, v: i32, _: Ordering) -> i32 {
        self.0.replace(self.0.get().wrapping_add(v))
    }

    pub fn fetch_and(&self, v: i32, _: Ordering) -> i32 {
        self.0.replace(self.0.get() & v)
    }

    pub fn fetch_or(&self, v: i32, _: Ordering) -> i32 {
        self.0.replace(self.0.get() | v)
    }
}

/// A `bool` each thread has its own copy of, from [`local_bool!`]
pub struct LocalBool(&'static LocalKey<Cell<bool>>);

impl LocalBool {
    #[doc(hidden)]
    pub const fn new(cell: &'static LocalKey<Cell<bool>>) -> Self {
        LocalBool(cell)
    }

    pub fn load(&self, _: Ordering) -> bool {
        self.0.get()
    }

    pub fn store(&self, v: bool, _: Ordering) {
        self.0.set(v)
    }
}

/// `static X: LocalI32 = local_i32!(0);`
#[macro_export]
macro_rules! local_i32 {
    ($init:expr) => {{
        ::std::thread_local! {
            static CELL: ::core::cell::Cell<i32> = const { ::core::cell::Cell::new($init) };
        }
        $crate::local::LocalI32::new(&CELL)
    }};
}

/// `static X: LocalBool = local_bool!(false);`
#[macro_export]
macro_rules! local_bool {
    ($init:expr) => {{
        ::std::thread_local! {
            static CELL: ::core::cell::Cell<bool> = const { ::core::cell::Cell::new($init) };
        }
        $crate::local::LocalBool::new(&CELL)
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;

    static N: LocalI32 = local_i32!(5);

    #[test]
    fn each_thread_has_its_own() {
        assert_eq!(N.fetch_add(2, Relaxed), 5);
        std::thread::spawn(|| assert_eq!(N.load(Relaxed), 5)).join().unwrap();
        assert_eq!(N.load(Relaxed), 7);
    }
}
