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
//!     let sv = unsafe { SV.get() };   // the one unsafe, at the entry point
//!     sv_frame(sv, msec);            // safe code from here down takes &mut
//! }
//! ```
//!
//! Why `unsafe` stays at the entry points: the engine is single-threaded
//! (apart from the sound callback, see `q3shared::cvar`), so the only way to
//! get two `&mut` to one state is re-entrancy. Calls into a game module can
//! come back into the engine (`trap_DropClient`, `trap_BotUserCommand` call
//! `vmMain` from inside a syscall). So:
//! - take the `&mut` at an entry point (a frame function, a command, a
//!   syscall handler) and pass it down; don't call `get` again below it;
//! - drop it (end its scope, or re-derive afterwards) before calling
//!   anything that can re-enter the same subsystem, such as `vm_call`.
//!
//! Errors (q3shared::error) end at Com_Init or Com_Frame, and only there
//! does the engine shut the server down or disconnect the client, once the
//! frames below have returned or unwound. So a `&mut` (or an owned local)
//! may be held across a call that can fail.

use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

/// A subsystem's state: a `static` holding `T`, borrowed through
/// [`Global::get`]. `T` is usually built by a `const fn new()`.
pub struct Global<T>(UnsafeCell<T>, AtomicBool);

// SAFETY: the engine touches each Global from its main thread only; see the
// module doc. A state the sound callback reads must not use Global.
unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
    pub const fn new(v: T) -> Self {
        Global(UnsafeCell::new(v), AtomicBool::new(false))
    }

    /// The state, mutably.
    ///
    /// # Safety
    /// No other reference from `get` (or `as_ptr`) to this state is live:
    /// the caller is an entry point (see the module doc), or the previous
    /// borrow has ended.
    #[allow(clippy::mut_from_ref)]
    #[inline(always)]
    pub unsafe fn get(&self) -> &mut T {
        &mut *self.0.get()
    }

    /// The state, mutably, through a guard: the safe entry point of a
    /// forbid(unsafe_code) module. Entering is exclusive: a second `enter`
    /// while a guard is live panics (re-entrancy the module's code must not
    /// have; a safe `&mut` threaded down never needs it). A guard dropped by
    /// an unwinding ComError releases the state.
    #[track_caller]
    pub fn enter(&self) -> Entered<'_, T> {
        if self.1.swap(true, Ordering::Acquire) {
            panic!("Global entered twice: re-entrant use of one subsystem's state");
        }
        Entered(self)
    }

    /// [`Global::enter`], or `None` if the state is already entered
    pub fn try_enter(&self) -> Option<Entered<'_, T>> {
        if self.1.swap(true, Ordering::Acquire) {
            None
        } else {
            Some(Entered(self))
        }
    }

    /// Runs `f` with the state; the borrow ends when `f` returns.
    ///
    /// # Safety
    /// As for [`Global::get`], and `f` must not re-enter code that borrows
    /// this state.
    #[inline(always)]
    pub unsafe fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        f(&mut *self.0.get())
    }

    /// The state's address: for a C-ABI boundary or a test that reads a
    /// field by layout.
    pub const fn as_ptr(&self) -> *mut T {
        self.0.get()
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

/// Memory a game module shares with the engine: the module handed the
/// engine its address (trap_LocateGameData's g_entities and g_clients), and
/// the engine reads and writes it during the module's syscalls. So unlike a
/// [`Global`] it lends no references, which a syscall's write would break
/// while they were live: code reaches it only as places through
/// [`Shared::as_ptr`] (`(*p).field`, `&raw mut (*p)[i]`), as the C (and
/// the `static mut`) did, and holds a `&`/`&mut` into it only across code
/// that makes no syscall.
#[repr(transparent)]
pub struct Shared<T>(UnsafeCell<T>);

// SAFETY: the module runs on the engine's main thread only, as does the
// engine code that touches the memory.
unsafe impl<T> Sync for Shared<T> {}

impl<T> Shared<T> {
    pub const fn new(v: T) -> Self {
        Shared(UnsafeCell::new(v))
    }

    /// The memory's address
    #[inline(always)]
    pub const fn as_ptr(&self) -> *mut T {
        self.0.get()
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
    fn get_with_as_ptr() {
        unsafe {
            let s = G.get();
            s.v.push(3);
            s.n += 1;
            assert_eq!(G.with(|s| s.v.len() as i32 + s.n), 2);
            assert_eq!((*G.as_ptr()).v, [3]);
        }
    }
}

/// Where a module keeps the imports the engine gave it: one `&'static dyn`
/// trait object, set at VM_Create, read at every call. `T` is the trait
/// (`dyn GameImports`); the engine hands over a `&'static &'static dyn`,
/// so that the slot is one atomic pointer.
pub struct Slot<T: ?Sized + 'static>(AtomicPtr<&'static T>);

impl<T: ?Sized + 'static> Slot<T> {
    pub const fn new() -> Self {
        Slot(AtomicPtr::new(std::ptr::null_mut()))
    }

    pub fn set(&self, v: &'static &'static T) {
        self.0.store(v as *const &'static T as *mut &'static T, Ordering::Release);
    }

    /// The imports. Aborts before [`Slot::set`] (the C jumped to address
    /// -1: a module calls the engine only once VM_Create has set them).
    #[inline(always)]
    pub fn get(&self) -> &'static T {
        let p = self.0.load(Ordering::Acquire);
        if p.is_null() {
            std::process::abort();
        }
        // SAFETY: only set stores, and it stores a &'static &'static T
        unsafe { *p }
    }
}

impl<T: ?Sized + 'static> Slot<T> {
    /// The value, if [`Slot::set`] has run
    #[inline(always)]
    pub fn try_get(&self) -> Option<&'static T> {
        // SAFETY: only set stores, and it stores a &'static &'static T
        unsafe { self.0.load(Ordering::Acquire).as_ref().copied() }
    }
}

impl<T: ?Sized + 'static> Default for Slot<T> {
    fn default() -> Self {
        Self::new()
    }
}

