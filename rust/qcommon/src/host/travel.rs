//! Time travel requests: what the console's `seek`, `rewind`, `savestate`
//! and `loadstate` ask of the loop that runs the engine.
//!
//! A command runs inside a frame, with the engine's state lent to the thread,
//! and cannot put the engine back to an earlier copy of itself: that
//! replaces the value the frame is running in. So it leaves a [`Request`]
//! here, outside the engine (a thread's own, which a restore does not
//! touch), and the loop that owns the engine (`quake3`'s) takes it between
//! two frames. An executable whose loop does not ([`enable`] never called)
//! says so to the command.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::cell::{Cell, RefCell};
use std::ffi::c_int;

/// What a command asks for
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// go back to the journal's time `ms`
    Seek(c_int),
    /// go back `ms` from now
    Rewind(c_int),
    /// keep a copy of the engine as it is, under a name
    Save(String),
    /// go back to the copy kept under a name (or to the time a saved file
    /// of this session names)
    Load(String),
}

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static PENDING: RefCell<Option<Request>> = const { RefCell::new(None) };
}

/// The loop running this thread's engine takes requests
pub fn enable() {
    ENABLED.with(|e| e.set(true));
}

/// Whether the loop running this thread's engine takes requests
pub fn enabled() -> bool {
    ENABLED.with(|e| e.get())
}

/// Asks the loop for something, once the frame is over (the last request wins)
pub fn request(r: Request) {
    PENDING.with(|p| *p.borrow_mut() = Some(r));
}

/// The loop: what was asked in the last frame
pub fn take() -> Option<Request> {
    PENDING.with(|p| p.borrow_mut().take())
}
