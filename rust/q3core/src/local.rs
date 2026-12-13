//! Per-thread scalars with `Atomic*`'s method names: the engine's counters
//! and flags that were process-wide statics (`AtomicI32`), so that two
//! engines on two threads of one process each have their own. `static
//! X: LocalI32 = local_i32!(0);`, then `X.load(Relaxed)`.
//!
//! The ordering arguments are ignored: a value is only ever read by the
//! thread that owns it.

use core::any::Any;
use core::cell::Cell;
use crate::engine::{self, Lend, Took};
use std::sync::atomic::Ordering;
use std::thread::LocalKey;

/// A value of a scalar type, in a thread's cell and the engine's. `get` and
/// `set` are all a counter needs; the first `set` joins the cell to its
/// thread's list of lendable state ([`crate::engine`]).
macro_rules! local_scalar {
    ($(#[$m:meta])* $name:ident, $t:ty) => {
        $(#[$m])*
        #[derive(Clone, Copy)]
        pub struct $name {
            cell: &'static LocalKey<Cell<($t, bool)>>,
            init: $t,
        }

        impl $name {
            #[doc(hidden)]
            pub const fn new(cell: &'static LocalKey<Cell<($t, bool)>>, init: $t) -> Self {
                $name { cell, init }
            }

            pub fn load(&self, _: Ordering) -> $t {
                self.cell.with(|c| c.get().0)
            }

            pub fn store(&self, v: $t, _: Ordering) {
                self.swap(v, Ordering::Relaxed);
            }

            pub fn swap(&self, v: $t, _: Ordering) -> $t {
                self.cell.with(|c| {
                    let (old, registered) = c.get();
                    c.set((v, true));
                    if !registered {
                        engine::register(Box::new(*self));
                    }
                    old
                })
            }
        }

        impl Lend for $name {
            fn key(&self) -> usize {
                let cell: &LocalKey<_> = self.cell;
                std::ptr::from_ref(cell).addr()
            }

            fn take(&self) -> Took {
                match self.cell.with(|c| c.replace((self.init, false))) {
                    (v, true) => Took::State(Box::new(v)),
                    _ => Took::Absent,
                }
            }

            fn put(&self, state: Box<dyn Any>) {
                let v = state.downcast::<$t>().unwrap_or_else(|_| panic!("a state put into another type's cell"));
                self.cell.with(|c| c.set((*v, true)));
            }

            fn boxed(&self) -> Box<dyn Lend> {
                Box::new(*self)
            }

            fn name(&self) -> &'static str {
                std::any::type_name::<$t>()
            }

            fn cloned(&self, state: &dyn Any) -> Option<Box<dyn Any>> {
                Some(Box::new(*state.downcast_ref::<$t>()?))
            }
        }
    };
}

local_scalar!(
    /// An `i32` each thread (each engine) has its own copy of, from [`local_i32!`]
    LocalI32, i32
);
local_scalar!(
    /// A `bool` each thread (each engine) has its own copy of, from [`local_bool!`]
    LocalBool, bool
);

/// `static X: LocalI32 = local_i32!(0);`
#[macro_export]
macro_rules! local_i32 {
    ($init:expr) => {{
        ::std::thread_local! {
            static CELL: ::core::cell::Cell<(i32, bool)> = const { ::core::cell::Cell::new(($init, false)) };
        }
        $crate::local::LocalI32::new(&CELL, $init)
    }};
}

/// `static X: LocalBool = local_bool!(false);`
#[macro_export]
macro_rules! local_bool {
    ($init:expr) => {{
        ::std::thread_local! {
            static CELL: ::core::cell::Cell<(bool, bool)> = const { ::core::cell::Cell::new(($init, false)) };
        }
        $crate::local::LocalBool::new(&CELL, $init)
    }};
}

impl LocalI32 {
    pub fn fetch_add(&self, v: i32, o: Ordering) -> i32 {
        self.swap(self.load(o).wrapping_add(v), o)
    }

    pub fn fetch_and(&self, v: i32, o: Ordering) -> i32 {
        self.swap(self.load(o) & v, o)
    }

    pub fn fetch_or(&self, v: i32, o: Ordering) -> i32 {
        self.swap(self.load(o) | v, o)
    }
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
