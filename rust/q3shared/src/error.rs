//! `Com_Error` as a value: [`ComError`] and [`ComResult`].
//!
//! A function that can fail returns `ComResult<T>`, and its callers pass
//! the error up with `?`. Com_Init and Com_Frame are where errors end:
//! there the engine drops the server, disconnects the client or quits, as
//! common.c's Com_Error did, but only after every frame below has returned
//! and released what it borrowed.
//!
//! The engine (qcommon, the server, the client, q3host's Server and Client)
//! returns `ComResult` from the leaves (the VM's argument checks and
//! interpreter, CM_LoadMap, VM_Create) up through the frame, the events and
//! command execution. Code that cannot return one raises the error instead
//! ([`raise`], or [`OrRaise::or_raise`] on a `ComResult`): `com_error!`
//! itself, the game modules, botlib and the renderer, console command
//! handlers, and the C-ABI entries other crates call by name. A raise
//! unwinds to the nearest [`catch`] (vm_call around a native module,
//! Com_Init, Com_Frame), running destructors on the way; the C longjmp'd
//! and skipped them. So a `&mut` to a subsystem's state, a guard or an
//! owned local can live across any call that may fail.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, CStr, CString};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

/// One `Com_Error(code, message)`: `code` is ERR_FATAL, ERR_DROP,
/// ERR_SERVERDISCONNECT or ERR_DISCONNECT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComError {
    pub code: c_int,
    pub message: CString,
}

pub type ComResult<T> = Result<T, ComError>;

impl ComError {
    pub fn new(code: c_int, message: &CStr) -> ComError {
        ComError { code, message: message.to_owned() }
    }

    /// From a NUL-terminated C string.
    ///
    /// # Safety
    /// `message` points at a NUL-terminated string.
    pub unsafe fn from_ptr(code: c_int, message: *const c_char) -> ComError {
        ComError::new(code, CStr::from_ptr(message))
    }

    pub fn message_ptr(&self) -> *const c_char {
        self.message.as_ptr()
    }
}

/// Raises `e`: unwinds to the nearest [`catch`]. For code that cannot
/// return a [`ComResult`].
pub fn raise(e: ComError) -> ! {
    // resume_unwind, not panic!: no panic hook, no message, no backtrace
    resume_unwind(Box::new(e))
}

/// Runs `f`; a [`ComError`] raised inside it comes back as `Err`. Any other
/// panic goes on unwinding.
pub fn catch<R>(f: impl FnOnce() -> R) -> ComResult<R> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => Ok(r),
        Err(payload) => match payload.downcast::<ComError>() {
            Ok(e) => Err(*e),
            Err(other) => resume_unwind(other),
        },
    }
}

/// [`catch`] around a function that returns a [`ComResult`] itself.
pub fn catch_result<R>(f: impl FnOnce() -> ComResult<R>) -> ComResult<R> {
    catch(f).and_then(|r| r)
}

/// For a `ComResult` that reaches code that cannot return one: the value,
/// or the error raised.
pub trait OrRaise<T> {
    fn or_raise(self) -> T;
}

impl<T> OrRaise<T> for ComResult<T> {
    #[inline]
    fn or_raise(self) -> T {
        match self {
            Ok(v) => v,
            Err(e) => raise(e),
        }
    }
}

/// `Err(ComError)` from a code and a C format: `com_err!(ERR_DROP, c!("bad %s"), name)`.
/// The `?`-returning counterpart of `com_error!`.
#[macro_export]
macro_rules! com_err {
    ($level:expr, $($t:tt)*) => {
        ::core::result::Result::Err($crate::error::com_error_value($level, $crate::cfmt!($($t)*)))
    };
}

/// The [`ComError`] of a code and a formatted message (com_err!), formatted
/// as Com_Error formats: into a MAXPRINTMSG buffer.
pub fn com_error_value(level: c_int, f: crate::Fmt) -> ComError {
    let mut msg = [0 as c_char; crate::q_shared::MAXPRINTMSG];
    f(msg.as_mut_ptr(), msg.len());
    // SAFETY: snprintf NUL-terminates within the buffer
    unsafe { ComError::from_ptr(level, msg.as_ptr()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catch_returns_a_raised_error_and_runs_destructors() {
        struct D<'a>(&'a mut bool);
        impl Drop for D<'_> {
            fn drop(&mut self) {
                *self.0 = true;
            }
        }
        let mut dropped = false;
        let r: ComResult<()> = catch(|| {
            let _d = D(&mut dropped);
            raise(ComError::new(1, c"boom"))
        });
        assert_eq!(r, Err(ComError::new(1, c"boom")));
        assert!(dropped);
        assert_eq!(catch(|| 3), Ok(3));
        assert_eq!(catch_result(|| -> ComResult<i32> { Err(ComError::new(0, c"x")) }).unwrap_err().code, 0);
    }

    #[test]
    fn other_panics_go_through() {
        let r = catch_unwind(|| catch(|| panic!("bug")));
        assert!(r.is_err());
    }
}
