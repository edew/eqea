//! Safe access to a registered cvar.
//!
//! Every crate kept a `static mut r_foo: *mut cvar_t` per cvar and read it
//! with `(*r_foo).integer`: 229 such globals, each read an `unsafe` raw
//! dereference. A [`CvarRef`] is a registered cvar's storage here: cvars are
//! never freed (cvar.c's `cvar_indexes`), so a reference stays good for the
//! life of the program, and reading one is a few atomic loads. A
//! [`CvarCell`] holds one in a `static`: a thread's own, so two engines on
//! two threads of one process register their own cvars under the same
//! statics.
//!
//! The numeric fields are atomics, safe to read at any time (the sound
//! callback reads a few `s_*` cvars, as id's C did). The string is a copy
//! under a mutex that [`CvarSlot`] replaces when the cvar is set.

use core::ffi::{c_int, CStr};
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// What readers see of a cvar
struct CvarData {
    name: CString,
    /// `cvar_restart` threw the user-created cvar out: it reads as unnamed
    cleared: AtomicBool,
    string: Mutex<CString>,
    flags: AtomicI32,
    modified: AtomicBool,
    modification_count: AtomicI32,
    value: AtomicU32,
    integer: AtomicI32,
}

/// A registered cvar: what `Cvar_Get` returned. Copy, and safe to read.
#[derive(Clone, Copy)]
pub struct CvarRef(&'static CvarData);

impl PartialEq for CvarRef {
    fn eq(&self, o: &CvarRef) -> bool {
        std::ptr::eq(self.0, o.0)
    }
}
impl Eq for CvarRef {}

impl std::fmt::Debug for CvarRef {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "CvarRef({:?})", self.name())
    }
}

impl CvarRef {
    fn get(self) -> &'static CvarData {
        self.0
    }

    pub fn integer(self) -> c_int {
        self.get().integer.load(Relaxed)
    }

    pub fn value(self) -> f32 {
        f32::from_bits(self.get().value.load(Relaxed))
    }

    pub fn flags(self) -> c_int {
        self.get().flags.load(Relaxed)
    }

    pub fn modified(self) -> bool {
        self.get().modified.load(Relaxed)
    }

    /// Clears or sets the `modified` flag, as the C's `x->modified = qfalse`.
    pub fn set_modified(self, m: bool) {
        self.get().modified.store(m, Relaxed)
    }

    /// The cvar's name (empty once `cvar_restart` threw it out).
    pub fn name(self) -> &'static CStr {
        let d = self.get();
        if d.cleared.load(Relaxed) {
            c""
        } else {
            &d.name
        }
    }

    /// A copy of the current string value.
    pub fn string(self) -> CString {
        self.get().string.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether the string value equals `s` (no copy).
    pub fn string_eq(self, s: &CStr) -> bool {
        *self.get().string.lock().unwrap_or_else(|e| e.into_inner()) == *s
    }
}

/// The owner of one registered cvar's storage: its strings, which it
/// replaces without leaking, and the registered [`CvarData`] the
/// [`CvarRef`]s read. cvar.c's table (qcommon) is the only user.
pub struct CvarSlot {
    var: CvarRef,
    name: Option<CString>,
    string: CString,
    reset: CString,
    latched: Option<CString>,
}

impl CvarSlot {
    /// A new cvar: its string and reset string are `value`, `modified` is
    /// set and the modification count is 1, as Cvar_Get makes it.
    pub fn new(name: &CStr, value: &CStr, flags: c_int) -> CvarSlot {
        let data = CvarData {
            name: name.to_owned(),
            cleared: AtomicBool::new(false),
            string: Mutex::new(value.to_owned()),
            flags: AtomicI32::new(flags),
            modified: AtomicBool::new(true),
            modification_count: AtomicI32::new(1),
            value: AtomicU32::new(0),
            integer: AtomicI32::new(0),
        };
        let mut slot = CvarSlot {
            var: CvarRef(Box::leak(Box::new(data))),
            name: Some(name.to_owned()),
            string: CString::default(),
            reset: value.to_owned(),
            latched: None,
        };
        slot.set_string(value);
        slot
    }

    fn data(&self) -> &'static CvarData {
        self.var.get()
    }

    pub fn var(&self) -> CvarRef {
        self.var
    }

    /// The name; `None` once [`CvarSlot::clear`]ed
    pub fn name(&self) -> Option<&CStr> {
        self.name.as_deref()
    }

    pub fn string(&self) -> &CStr {
        &self.string
    }

    pub fn reset_string(&self) -> &CStr {
        &self.reset
    }

    pub fn latched_string(&self) -> Option<&CStr> {
        self.latched.as_deref()
    }

    pub fn flags(&self) -> c_int {
        self.var.flags()
    }

    pub fn set_flags(&mut self, flags: c_int) {
        self.data().flags.store(flags, Relaxed);
    }

    pub fn modification_count(&self) -> c_int {
        self.data().modification_count.load(Relaxed)
    }

    /// `modified = qtrue; modificationCount++` (wrapping)
    pub fn mark_modified(&mut self) {
        let d = self.data();
        d.modified.store(true, Relaxed);
        d.modification_count.store(d.modification_count.load(Relaxed).wrapping_add(1), Relaxed);
    }

    /// Replaces the string and sets `value` and `integer` from it (atof,
    /// atoi); the old string is freed.
    pub fn set_string(&mut self, s: &CStr) {
        self.string = s.to_owned();
        let d = self.data();
        *d.string.lock().unwrap_or_else(|e| e.into_inner()) = s.to_owned();
        d.value.store((crate::libc::c_atof(s) as f32).to_bits(), Relaxed);
        d.integer.store(crate::libc::c_atoi(s), Relaxed);
    }

    pub fn set_reset_string(&mut self, s: &CStr) {
        self.reset = s.to_owned();
    }

    pub fn set_latched_string(&mut self, s: Option<&CStr>) {
        self.latched = s.map(CStr::to_owned);
    }

    /// Takes the latched string out (the field becomes NULL)
    pub fn take_latched_string(&mut self) -> Option<CString> {
        self.latched.take()
    }

    /// The cvar as cvar_restart throws a user-created one out: no name, and
    /// the strings freed (they read as "" through a stale [`CvarRef`]).
    pub fn clear(&mut self) {
        self.name = None;
        self.reset = CString::default();
        self.latched = None;
        let d = self.data();
        d.cleared.store(true, Relaxed);
        self.string = CString::default();
        *d.string.lock().unwrap_or_else(|e| e.into_inner()) = CString::default();
        d.value.store(0, Relaxed);
        d.integer.store(0, Relaxed);
    }
}

/// A `static` holding a [`CvarRef`], set once at registration:
/// `static R_FOO: CvarCell = CvarCell::new();` then
/// `R_FOO.set(ri.Cvar_Get(..))` and `R_FOO.get().integer()`. What it holds
/// is per thread.
pub struct CvarCell(AtomicUsize);

/// The next cell's number: a cell takes one at its first use
static NEXT_CELL: AtomicUsize = AtomicUsize::new(1);

/// This engine's cvar of each cell, by the cell's number. Not `Clone` on
/// purpose: a [`CvarRef`] is a handle to storage that a copy of the engine
/// would share with the original.
pub struct CvarCells(Vec<Option<CvarRef>>);

crate::global! {
    static CELLS: CvarCells = CvarCells(Vec::new());
}

impl CvarCell {
    pub const fn new() -> Self {
        CvarCell(AtomicUsize::new(0))
    }

    /// The cell's number, taken at the first use (the numbers only index
    /// the threads' tables: nothing observes their order)
    fn id(&self) -> usize {
        match self.0.load(Relaxed) {
            0 => {
                let n = NEXT_CELL.fetch_add(1, Relaxed);
                match self.0.compare_exchange(0, n, Relaxed, Relaxed) {
                    Ok(_) => n,
                    Err(won) => won,
                }
            }
            n => n,
        }
    }

    /// Stores what `Cvar_Get` returned (`None` clears it).
    pub fn set(&self, c: Option<CvarRef>) {
        let id = self.id();
        CELLS.with(|CvarCells(v)| {
            if v.len() <= id {
                v.resize(id + 1, None);
            }
            v[id] = c;
        });
    }

    /// The cvar; panics if it was never registered (the C would have
    /// dereferenced NULL).
    #[track_caller]
    pub fn get(&self) -> CvarRef {
        self.try_get().expect("cvar read before it was registered")
    }

    /// The cvar, or `None` before registration (where the C checks for NULL).
    pub fn try_get(&self) -> Option<CvarRef> {
        match self.0.load(Relaxed) {
            0 => None,
            id => CELLS.with(|CvarCells(v)| v.get(id).copied().flatten()),
        }
    }
}

impl Default for CvarCell {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_slot_writes() {
        static CELL: CvarCell = CvarCell::new();
        assert!(CELL.try_get().is_none());
        let mut slot = CvarSlot::new(c"r_test", c"1.5", 3);
        CELL.set(Some(slot.var()));
        let r = CELL.get();
        assert_eq!((r.integer(), r.value(), r.flags(), r.name()), (1, 1.5, 3, c"r_test"));
        assert!(r.string_eq(c"1.5") && r.string().as_c_str() == c"1.5");
        assert!(r.modified());
        r.set_modified(false);
        assert!(!r.modified());
        slot.set_string(c"7");
        assert_eq!((r.integer(), r.value(), slot.string()), (7, 7.0, c"7"));
        slot.clear();
        assert_eq!((r.name(), r.integer(), r.string().as_c_str()), (c"", 0, c""));
    }
}
