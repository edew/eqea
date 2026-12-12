//! One subsystem's state in a `static`, without `static mut`.
//!
//! Phase 5 moves each crate's `static mut` globals into a few owned state
//! structs (`ServerState`, `Renderer`, ...) whose fields are Rust types:
//! `Vec` for `Z_Malloc`'d arrays, `VecDeque` for queues, indices instead of
//! pointers. Each struct lives in one [`Global`]:
//!
//! ```ignore
//! static SV: Global<ServerState> = Global::new(ServerState::new());
//!
//! pub fn SV_Frame(msec: c_int) {
//!     let mut sv = SV.enter();       // the entry point
//!     sv_frame(&mut sv, msec);       // safe code from here down takes &mut
//! }
//! ```
//!
//! The engine is single-threaded (apart from the sound callback), so the
//! only way to get two `&mut` to one state is re-entrancy, which `enter`
//! turns into a panic. Calls into a game module can come back into the
//! engine (`trap_DropClient`, `trap_BotUserCommand` call `vmMain` from
//! inside a syscall). So:
//! - enter at an entry point (a frame function, a command, a syscall
//!   handler) and pass the `&mut` down; don't enter again below it;
//! - drop it (end its scope) before calling anything that can re-enter
//!   the same subsystem, such as `vm_call`.
//!
//! Errors (q3shared::error) end at Com_Init or Com_Frame, and only there
//! does the engine shut the server down or disconnect the client, once the
//! frames below have returned or unwound. So a `&mut` (or an owned local)
//! may be held across a call that can fail.

use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// A subsystem's state: a `static` holding `T`, borrowed through
/// [`Global::enter`]. `T` is usually built by a `const fn new()`.
///
/// This is a `Mutex` that is never waited for (entering twice is a bug, so
/// it panics), except that `T` need not be `Send`: the states hold `Rc`s
/// and raw `cvar_t` pointers, and are only ever touched from the engine's
/// main thread. That one claim is the `unsafe impl Sync` below.
pub struct Global<T>(UnsafeCell<T>, AtomicBool);

// SAFETY: the engine touches each Global from its main thread only; see the
// module doc. A state the sound callback reads must not use Global.
unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
    pub const fn new(v: T) -> Self {
        Global(UnsafeCell::new(v), AtomicBool::new(false))
    }

    /// The state, mutably, through a guard. Entering is exclusive: a second
    /// `enter` while a guard is live panics (re-entrancy the module's code
    /// must not have; a safe `&mut` threaded down never needs it). A guard
    /// dropped by an unwinding ComError releases the state.
    #[track_caller]
    pub fn enter(&self) -> Entered<'_, T> {
        self.try_enter().expect("Global entered twice: re-entrant use of one subsystem's state")
    }

    /// [`Global::enter`], or `None` if the state is already entered
    pub fn try_enter(&self) -> Option<Entered<'_, T>> {
        if self.1.swap(true, Ordering::Acquire) {
            None
        } else {
            Some(Entered(self))
        }
    }
}

/// A live borrow of a [`Global`], from [`Global::enter`]
pub struct Entered<'a, T>(&'a Global<T>);

impl<T> Deref for Entered<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: the flag makes this the only live access
        unsafe { &*(self.0).0.get() }
    }
}

impl<T> DerefMut for Entered<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as for deref
        unsafe { &mut *(self.0).0.get() }
    }
}

impl<T> Drop for Entered<'_, T> {
    fn drop(&mut self) {
        (self.0).1.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct S {
        v: Vec<i32>,
        n: i32,
    }
    static G: Global<S> = Global::new(S { v: Vec::new(), n: 0 });

    #[test]
    fn enter_is_exclusive() {
        let mut s = G.enter();
        s.v.push(3);
        s.n += 1;
        assert!(G.try_enter().is_none());
        drop(s);
        assert_eq!(G.enter().v, [3]);
    }
}

/// Where a module keeps the imports the engine gave it: one `&'static dyn`
/// trait object, set at VM_Create, read at every call. `T` is the trait
/// (`dyn GameImports`, which is `Sync`).
pub struct Slot<T: ?Sized + Sync + 'static>(Mutex<Option<&'static T>>);

impl<T: ?Sized + Sync + 'static> Slot<T> {
    pub const fn new() -> Self {
        Slot(Mutex::new(None))
    }

    pub fn set(&self, v: &'static &'static T) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(*v);
    }

    /// The imports. Aborts before [`Slot::set`] (the C jumped to address
    /// -1: a module calls the engine only once VM_Create has set them).
    #[inline(always)]
    pub fn get(&self) -> &'static T {
        self.try_get().unwrap_or_else(|| std::process::abort())
    }

    /// The value, if [`Slot::set`] has run
    #[inline(always)]
    pub fn try_get(&self) -> Option<&'static T> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl<T: ?Sized + Sync + 'static> Default for Slot<T> {
    fn default() -> Self {
        Self::new()
    }
}
