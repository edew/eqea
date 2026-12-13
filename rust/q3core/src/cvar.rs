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
use std::collections::HashSet;
use std::ffi::CString;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// What readers see of a cvar
#[derive(Clone)]
struct CvarData {
    /// interned: a name never changes, and is shared by every engine
    name: &'static CStr,
    /// `cvar_restart` threw the user-created cvar out: it reads as unnamed
    cleared: bool,
    string: CString,
    flags: c_int,
    modified: bool,
    modification_count: c_int,
    value: f32,
    integer: c_int,
}

/// Every cvar's readable storage, by [`CvarRef`]. It is the engine's, like
/// any state: a copy of the engine has a copy of each cvar, and the same
/// handles read it.
#[derive(Clone, Default)]
struct CvarArena(Vec<CvarData>);

crate::global! {
    static ARENA: CvarArena = CvarArena::default();
}

/// The one copy of each cvar name (names are immutable, so a copy of an
/// engine shares them)
fn intern(name: &CStr) -> &'static CStr {
    static NAMES: Mutex<Option<HashSet<&'static CStr>>> = Mutex::new(None);
    let mut g = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    let set = g.get_or_insert_with(HashSet::new);
    if let Some(n) = set.get(name) {
        return n;
    }
    let n: &'static CStr = Box::leak(name.to_owned().into_boxed_c_str());
    set.insert(n);
    n
}

/// A registered cvar: what `Cvar_Get` returned. Copy, and safe to read: a
/// handle into the running engine's cvars, not a pointer, so it means the
/// same cvar in a copy of the engine.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CvarRef(u32);

impl std::fmt::Debug for CvarRef {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "CvarRef({:?})", self.name())
    }
}

impl CvarRef {
    fn read<R>(self, f: impl FnOnce(&CvarData) -> R) -> R {
        ARENA.with(|a| f(&a.0[self.0 as usize]))
    }

    fn write<R>(self, f: impl FnOnce(&mut CvarData) -> R) -> R {
        ARENA.with(|a| f(&mut a.0[self.0 as usize]))
    }

    pub fn integer(self) -> c_int {
        self.read(|d| d.integer)
    }

    pub fn value(self) -> f32 {
        self.read(|d| d.value)
    }

    pub fn flags(self) -> c_int {
        self.read(|d| d.flags)
    }

    pub fn modified(self) -> bool {
        self.read(|d| d.modified)
    }

    /// Clears or sets the `modified` flag, as the C's `x->modified = qfalse`.
    pub fn set_modified(self, m: bool) {
        self.write(|d| d.modified = m)
    }

    /// The cvar's name (empty once `cvar_restart` threw it out).
    pub fn name(self) -> &'static CStr {
        self.read(|d| if d.cleared { c"" } else { d.name })
    }

    /// A copy of the current string value.
    pub fn string(self) -> CString {
        self.read(|d| d.string.clone())
    }

    /// Whether the string value equals `s` (no copy).
    pub fn string_eq(self, s: &CStr) -> bool {
        self.read(|d| *d.string == *s)
    }
}

/// The owner of one registered cvar's storage: its strings, which it
/// replaces without leaking, and the registered [`CvarData`] the
/// [`CvarRef`]s read. cvar.c's table (qcommon) is the only user.
#[derive(Clone)]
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
            name: intern(name),
            cleared: false,
            string: value.to_owned(),
            flags,
            modified: true,
            modification_count: 1,
            value: 0.0,
            integer: 0,
        };
        let id = ARENA.with(|a| {
            a.0.push(data);
            a.0.len() - 1
        });
        let mut slot = CvarSlot {
            var: CvarRef(id as u32),
            name: Some(name.to_owned()),
            string: CString::default(),
            reset: value.to_owned(),
            latched: None,
        };
        slot.set_string(value);
        slot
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
        self.var.write(|d| d.flags = flags);
    }

    pub fn modification_count(&self) -> c_int {
        self.var.read(|d| d.modification_count)
    }

    /// `modified = qtrue; modificationCount++` (wrapping)
    pub fn mark_modified(&mut self) {
        self.var.write(|d| {
            d.modified = true;
            d.modification_count = d.modification_count.wrapping_add(1);
        });
    }

    /// Replaces the string and sets `value` and `integer` from it (atof,
    /// atoi); the old string is freed.
    pub fn set_string(&mut self, s: &CStr) {
        self.string = s.to_owned();
        self.var.write(|d| {
            d.string = s.to_owned();
            d.value = crate::libc::c_atof(s) as f32;
            d.integer = crate::libc::c_atoi(s);
        });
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
        self.string = CString::default();
        self.var.write(|d| {
            d.cleared = true;
            d.string = CString::default();
            d.value = 0.0;
            d.integer = 0;
        });
    }
}

/// A `static` holding a [`CvarRef`], set once at registration:
/// `static R_FOO: CvarCell = CvarCell::new();` then
/// `R_FOO.set(ri.Cvar_Get(..))` and `R_FOO.get().integer()`. What it holds
/// is per thread.
pub struct CvarCell(AtomicUsize);

/// The next cell's number: a cell takes one at its first use
static NEXT_CELL: AtomicUsize = AtomicUsize::new(1);

/// This engine's cvar of each cell, by the cell's number
#[derive(Clone)]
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
