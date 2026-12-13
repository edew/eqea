//! One subsystem's state in a `static`, without `static mut`.
//!
//! Each crate's globals sit in a few owned state structs (`ServerState`,
//! `Renderer`, ...) whose fields are Rust types: `Vec` for `Z_Malloc`'d
//! arrays, `VecDeque` for queues, indices instead of pointers. Each struct
//! lives in one [`Global`], declared with [`global!`]:
//!
//! ```ignore
//! q3core::global!(static SV: ServerState = ServerState::new(););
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

use core::cell::Cell;
use core::ops::{Deref, DerefMut};
use std::sync::Mutex;
use crate::engine::{self, Lend, Took};
use std::thread::LocalKey;

/// Where a [`Global`]'s state is: not built yet, entered (taken out by a
/// live [`Entered`] guard), or at rest.
#[doc(hidden)]
pub enum State<T: 'static> {
    Uninit,
    Taken,
    Here(Box<T>),
}

/// A subsystem's state in a thread-local cell, borrowed through
/// [`Global::enter`]. Declared with [`global!`], which builds `T` from its
/// initializer at the first `enter`.
///
/// `enter` takes the state out of the cell into an owning guard, and the
/// guard puts it back when dropped, so entering twice finds it gone and
/// panics. The states hold `Rc`s and raw cvar pointers and are only ever
/// touched from the engine's main thread; another thread would see a state
/// of its own, so a state the sound callback reads must not use Global.
pub struct Global<T: 'static> {
    cell: &'static LocalKey<Cell<State<T>>>,
    init: fn() -> T,
    copy: fn(&T) -> Option<T>,
}

impl<T> Clone for Global<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Global<T> {}

impl<T> Global<T> {
    #[doc(hidden)]
    pub const fn new(
        cell: &'static LocalKey<Cell<State<T>>>,
        init: fn() -> T,
        copy: fn(&T) -> Option<T>,
    ) -> Self {
        Global { cell, init, copy }
    }

    /// The state, mutably, through a guard. Entering is exclusive: a second
    /// `enter` while a guard is live panics (re-entrancy the module's code
    /// must not have; a safe `&mut` threaded down never needs it). A guard
    /// dropped by an unwinding ComError puts the state back.
    #[track_caller]
    #[inline]
    pub fn enter(&self) -> Entered<'_, T> {
        self.try_enter().expect("Global entered twice: re-entrant use of one subsystem's state")
    }

    /// [`Global::enter`], or `None` if the state is already entered
    #[inline]
    pub fn try_enter(&self) -> Option<Entered<'_, T>> {
        let b = match self.cell.with(|c| c.replace(State::Taken)) {
            State::Here(b) => b,
            State::Uninit => self.build(),
            State::Taken => return None,
        };
        Some(Entered { owner: self, boxed: Some(b) })
    }

    /// Builds the state. Not inlined: the state can be megabytes, and a
    /// stack frame that big in `enter` would be probed on every call.
    #[cold]
    #[inline(never)]
    fn build(&self) -> Box<T> {
        engine::register(Box::new(*self));
        Box::new((self.init)())
    }

    /// Puts the state back to its initial value (a module's globals start
    /// over at every VM_Create). A guard that is still live (the module is
    /// reloaded from inside one of its own calls) keeps the old state, which
    /// is dropped, not put back, when the guard ends.
    pub fn reset(&self) {
        let b = Box::new((self.init)());
        // a cell that held nothing joins its thread's list; one that is
        // entered, or holds a state, is on it already
        if let State::Uninit = self.cell.with(|c| c.replace(State::Here(b))) {
            engine::register(Box::new(*self));
        }
    }

    /// `f` on the state: [`Global::enter`] for the length of the call
    #[track_caller]
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        f(&mut self.enter())
    }
}

/// `global!(static SV: ServerState = ServerState::new();)`: a [`Global`]
/// whose state is `$init`, built at the first `enter` (`$init` need not be
/// `const`).
#[macro_export]
macro_rules! global {
    ($(#[$m:meta])* $vis:vis static $name:ident: $t:ty = $init:expr;) => {
        $(#[$m])*
        $vis static $name: $crate::global::Global<$t> = {
            ::std::thread_local! {
                static CELL: ::core::cell::Cell<$crate::global::State<$t>> =
                    const { ::core::cell::Cell::new($crate::global::State::Uninit) };
            }
            $crate::global::Global::new(&CELL, || $init, |t: &$t| {
                #[allow(unused_imports)]
                use $crate::engine::{ViaClone, ViaNothing};
                (&$crate::engine::Probe::<$t>::new()).copy(t)
            })
        };
    };
}

/// A live borrow of a [`Global`], from [`Global::enter`]: the state itself,
/// out of its cell until the guard drops.
pub struct Entered<'a, T: 'static> {
    owner: &'a Global<T>,
    boxed: Option<Box<T>>,
}

impl<T> Deref for Entered<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.boxed.as_deref().expect("entered")
    }
}

impl<T> DerefMut for Entered<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.boxed.as_deref_mut().expect("entered")
    }
}

impl<T> Drop for Entered<'_, T> {
    #[inline]
    fn drop(&mut self) {
        if let Some(b) = self.boxed.take() {
            // None when the thread is already gone: the state with it
            let _ = self.owner.cell.try_with(|c| match c.replace(State::Taken) {
                // the usual case; any other state was put there by a reset
                State::Taken => c.set(State::Here(b)),
                fresh => c.set(fresh),
            });
        }
    }
}

impl<T: 'static> Lend for Global<T> {
    fn key(&self) -> usize {
        let cell: &LocalKey<_> = self.cell;
        std::ptr::from_ref(cell).addr()
    }

    fn take(&self) -> Took {
        match self.cell.with(|c| c.replace(State::Uninit)) {
            State::Here(b) => Took::State(b),
            State::Uninit => Took::Absent,
            State::Taken => {
                self.cell.with(|c| c.set(State::Taken));
                Took::Entered
            }
        }
    }

    fn put(&self, state: Box<dyn core::any::Any>) {
        let b = state.downcast::<T>().unwrap_or_else(|_| panic!("a state put into another type's cell"));
        self.cell.with(|c| c.set(State::Here(b)));
    }

    fn boxed(&self) -> Box<dyn Lend> {
        Box::new(*self)
    }

    fn name(&self) -> &'static str {
        std::any::type_name::<T>()
    }

    fn cloned(&self, state: &dyn core::any::Any) -> Option<Box<dyn core::any::Any>> {
        let t = state.downcast_ref::<T>()?;
        Some(Box::new((self.copy)(t)?))
    }
}

#[cfg(test)]
mod tests {

    struct S {
        v: Vec<i32>,
        n: i32,
    }
    global!(
        static G: S = S { v: Vec::new(), n: 0 };
    );

    #[test]
    fn enter_is_exclusive() {
        let mut s = G.enter();
        s.v.push(3);
        s.n += 1;
        assert!(G.try_enter().is_none());
        drop(s);
        assert_eq!(G.enter().v, [3]);
        G.reset();
        assert!(G.enter().v.is_empty());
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
