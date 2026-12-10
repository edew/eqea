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
//! different: `Cvar_Set` frees and reallocates it, so [`CvarRef::string`]
//! copies it out, and [`CvarRef::string_ptr`] (no copy) is `unsafe`: valid
//! only until the cvar is next set.
//!
//! The engine is single-threaded apart from the sound callback, which reads
//! a few `s_*` cvars as id's C did (an unsynchronised read of an int).

use core::ffi::{c_char, c_int, CStr};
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

    pub fn modification_count(self) -> c_int {
        self.get().modificationCount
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

    /// The latched string, if a latched set is pending (same lifetime rule as
    /// [`string_ptr`](Self::string_ptr)).
    ///
    /// # Safety
    /// Valid only until the cvar is next set.
    pub unsafe fn latched_string_ptr(self) -> *const c_char {
        self.get().latchedString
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
