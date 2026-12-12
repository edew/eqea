//! Safe access to a registered cvar.
//!
//! Every crate kept a `static mut r_foo: *mut cvar_t` per cvar and read it
//! with `(*r_foo).integer`: 229 such globals, each read an `unsafe` raw
//! dereference. A [`CvarRef`] is that pointer with the reason it is safe to
//! read: the engine's cvars (cvar.c's `cvar_indexes`) are never freed, so
//! a pointer `Cvar_Get` (or the renderer's `ri.Cvar_Get`) returned stays
//! valid for the life of the program. A [`CvarCell`] holds one in a
//! `static` without `static mut`.
//!
//! The numeric fields are copies, safe to read at any time. The string is
//! different: `Cvar_Set` replaces it (the [`CvarSlot`] frees the old one), so [`CvarRef::string`]
//! copies it out, and [`CvarRef::string_ptr`] (no copy) is `unsafe`: valid
//! only until the cvar is next set.
//!
//! The engine is single-threaded apart from the sound callback, which reads
//! a few `s_*` cvars as id's C did (an unsynchronised read of an int).

use core::ffi::{c_char, c_int, CStr};
use std::ffi::CString;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicPtr, Ordering};
use q3types::q_shared_h::cvar_t;

/// A registered cvar: what `Cvar_Get` returned. Copy, and safe to read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CvarRef(NonNull<cvar_t>);

// SAFETY: a CvarRef only points at a never-freed cvar_t; see the module doc
// for the one cross-thread reader (the sound callback)
unsafe impl Send for CvarRef {}
unsafe impl Sync for CvarRef {}

impl CvarRef {
    /// Wraps what `Cvar_Get` / `ri.Cvar_Get` returned; `None` for NULL.
    ///
    /// # Safety
    /// `p` is NULL or a cvar the engine registered (never freed).
    pub unsafe fn from_ptr(p: *mut cvar_t) -> Option<Self> {
        NonNull::new(p).map(CvarRef)
    }

    /// The raw pointer, for an ABI that takes `cvar_t *`.
    pub fn as_ptr(self) -> *mut cvar_t {
        self.0.as_ptr()
    }

    fn get(self) -> &'static cvar_t {
        // SAFETY: never freed (from_ptr's contract); fields are plain data
        unsafe { self.0.as_ref() }
    }

    pub fn integer(self) -> c_int {
        self.get().integer
    }

    pub fn value(self) -> f32 {
        self.get().value
    }

    pub fn flags(self) -> c_int {
        self.get().flags
    }

    pub fn modified(self) -> bool {
        self.get().modified != 0
    }

    /// Clears or sets the `modified` flag, as the C's `x->modified = qfalse`.
    pub fn set_modified(self, m: bool) {
        // SAFETY: as get(); the engine writes cvars from one thread
        unsafe { (*self.0.as_ptr()).modified = m as _ }
    }

    /// The cvar's name (allocated once at registration and never freed).
    pub fn name(self) -> &'static CStr {
        // SAFETY: the name is set at registration and never reallocated
        unsafe { CStr::from_ptr(self.get().name) }
    }

    /// A copy of the current string value.
    pub fn string(self) -> std::ffi::CString {
        // SAFETY: valid now; copied before anything can set the cvar
        unsafe { CStr::from_ptr(self.string_ptr()) }.to_owned()
    }

    /// Whether the string value equals `s` (no copy).
    pub fn string_eq(self, s: &CStr) -> bool {
        // SAFETY: read and compared before anything can set the cvar
        unsafe { CStr::from_ptr(self.string_ptr()) == s }
    }

    /// The current string value, without a copy.
    ///
    /// # Safety
    /// Valid only until the cvar is next set (`Cvar_Set` frees it).
    pub unsafe fn string_ptr(self) -> *const c_char {
        self.get().string
    }
}

/// The owner of one registered cvar's storage: the `cvar_t` (leaked, so a
/// [`CvarRef`] to it stays valid for the life of the program, at most
/// MAX_CVARS of them) and its four strings, which it replaces without
/// leaking: a replaced string is freed here. This is the audited place
/// where `cvar_t`'s pointers are written; cvar.c's table (qcommon) is the
/// only user.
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
        let raw: &'static mut cvar_t = Box::leak(Box::new(cvar_t::default()));
        // SAFETY: just leaked, so valid for the program's life
        let var = CvarRef(NonNull::from(&mut *raw));
        let mut slot = CvarSlot {
            var,
            name: Some(name.to_owned()),
            string: CString::default(),
            reset: value.to_owned(),
            latched: None,
        };
        slot.sync();
        slot.set_string(value);
        let v = slot.raw();
        v.flags = flags;
        v.modified = 1;
        v.modificationCount = 1;
        slot
    }

    fn raw(&mut self) -> &mut cvar_t {
        // SAFETY: the leaked cvar_t is valid; the engine writes cvars from
        // one thread, and only through its slot
        unsafe { &mut *self.var.0.as_ptr() }
    }

    /// Points `cvar_t`'s string fields at the owned strings (the heap
    /// buffers of a CString do not move when it does).
    fn sync(&mut self) {
        let name = self.name.as_ref().map_or(c"".as_ptr(), |n| n.as_ptr()) as *mut c_char;
        let string = self.string.as_ptr() as *mut c_char;
        let reset = self.reset.as_ptr() as *mut c_char;
        let latched = self.latched.as_ref().map_or(core::ptr::null(), |n| n.as_ptr()) as *mut c_char;
        let v = self.raw();
        v.name = name;
        v.string = string;
        v.resetString = reset;
        v.latchedString = latched;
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
        self.raw().flags = flags;
    }

    pub fn modification_count(&self) -> c_int {
        self.var.get().modificationCount
    }

    /// `modified = qtrue; modificationCount++` (wrapping)
    pub fn mark_modified(&mut self) {
        let v = self.raw();
        v.modified = 1;
        v.modificationCount = v.modificationCount.wrapping_add(1);
    }

    /// Replaces the string and sets `value` and `integer` from it (atof,
    /// atoi); the old string is freed.
    pub fn set_string(&mut self, s: &CStr) {
        self.string = s.to_owned();
        self.sync();
        let (value, integer) = (crate::libc::c_atof(s) as f32, crate::libc::c_atoi(s));
        let v = self.raw();
        v.value = value;
        v.integer = integer;
    }

    pub fn set_reset_string(&mut self, s: &CStr) {
        self.reset = s.to_owned();
        self.sync();
    }

    pub fn set_latched_string(&mut self, s: Option<&CStr>) {
        self.latched = s.map(CStr::to_owned);
        self.sync();
    }

    /// Takes the latched string out (the field becomes NULL)
    pub fn take_latched_string(&mut self) -> Option<CString> {
        let l = self.latched.take();
        self.sync();
        l
    }

    /// The cvar as cvar_restart throws a user-created one out: no name, and
    /// the strings freed (they read as "" through a stale [`CvarRef`]).
    pub fn clear(&mut self) {
        self.name = None;
        self.string = CString::default();
        self.reset = CString::default();
        self.latched = None;
        self.sync();
        let v = self.raw();
        v.value = 0.0;
        v.integer = 0;
    }
}

/// A `static` holding a [`CvarRef`], set once at registration:
/// `static R_FOO: CvarCell = CvarCell::new();` then
/// `R_FOO.set(ri.Cvar_Get(..))` and `R_FOO.get().integer()`.
/// Laid out as a `cvar_t *`, so a C file or an `extern` block can name it.
#[repr(transparent)]
pub struct CvarCell(AtomicPtr<cvar_t>);

impl CvarCell {
    pub const fn new() -> Self {
        CvarCell(AtomicPtr::new(core::ptr::null_mut()))
    }

    /// Stores what `Cvar_Get` returned (`None` clears it).
    pub fn set(&self, c: Option<CvarRef>) {
        self.0.store(c.map_or(core::ptr::null_mut(), CvarRef::as_ptr), Ordering::Relaxed);
    }

    /// The cvar; panics if it was never registered (the C would have
    /// dereferenced NULL).
    #[track_caller]
    pub fn get(&self) -> CvarRef {
        self.try_get().expect("cvar read before it was registered")
    }

    /// The cvar, or `None` before registration (where the C checks for NULL).
    pub fn try_get(&self) -> Option<CvarRef> {
        NonNull::new(self.0.load(Ordering::Relaxed)).map(CvarRef)
    }

    /// The raw pointer (NULL before registration), for an ABI or a C test.
    pub fn as_ptr(&self) -> *mut cvar_t {
        self.0.load(Ordering::Relaxed)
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
    fn reads_and_writes_through_the_pointer() {
        let name = c"r_test";
        let mut s = *b"1\0";
        let c: &'static mut cvar_t = Box::leak(Box::new(cvar_t::default()));
        c.name = name.as_ptr() as *mut c_char;
        c.string = s.as_mut_ptr() as *mut c_char;
        c.integer = 1;
        c.value = 1.0;
        static CELL: CvarCell = CvarCell::new();
        assert!(CELL.try_get().is_none());
        CELL.set(unsafe { CvarRef::from_ptr(c) });
        let r = CELL.get();
        assert_eq!((r.integer(), r.value(), r.name()), (1, 1.0, name));
        assert!(r.string_eq(c"1") && r.string().as_c_str() == c"1");
        r.set_modified(true);
        assert!(r.modified());
        assert_eq!(unsafe { CvarRef::from_ptr(core::ptr::null_mut()) }, None);
    }
}
