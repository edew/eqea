//! A game module's arrays the engine reaches by address: what the C's
//! `trap_LocateGameData` passed as `g_entities` and `g_clients` pointers.
//!
//! The engine copies a record out ([`Region::read`]), changes the copy and
//! copies it back ([`Region::write`]); it never holds a reference into the
//! module's memory, which the module changes freely between its syscalls.
//! A bytecode module's memory is not a `Region`: the server reads it
//! through the VM's bounds-checked accessors.
//!
//! The one contract no check can see: a [`Region`] made by [`Region::of`]
//! stays valid while the engine holds it, because the module keeps the
//! buffer allocated and in place (a `Vec` that is never resized or
//! dropped, in a `static`), and the engine drops the `Region` when it
//! frees the module. Replaced by the module owning the buffer in an `Rc`
//! it shares with the engine.

use core::mem::size_of;

/// Plain data: any bytes make a value, and a value has no padding (so its
/// bytes are all initialised).
///
/// # Safety
/// Only for `repr(C)` types of 4-byte integers and floats and arrays and
/// structs of them with no padding (the compile-time assertion in
/// [`plain!`] checks the size and alignment).
pub unsafe trait Plain: Copy {}

/// `impl Plain` for the named types.
#[macro_export]
macro_rules! plain {
    ($($t:ty),* $(,)?) => {
        $(
            const _: () = assert!(
                ::core::mem::size_of::<$t>() % 4 == 0 && ::core::mem::align_of::<$t>() == 4
            );
            // SAFETY: the caller names plain 4-byte-field structs
            unsafe impl $crate::region::Plain for $t {}
        )*
    };
}
pub use plain;

plain!(q3types::sharedEntity_t, q3types::playerState_t, q3types::entityState_t);

/// The bytes of a plain value.
pub fn bytes_of<T: Plain>(v: &T) -> &[u8] {
    // SAFETY: Plain: no padding, so every byte is initialised
    unsafe { core::slice::from_raw_parts(v as *const T as *const u8, size_of::<T>()) }
}

/// A value from the first `size_of::<T>()` bytes of `b`; None if there are
/// fewer.
pub fn from_bytes<T: Plain>(b: &[u8]) -> Option<T> {
    if b.len() < size_of::<T>() {
        return None;
    }
    // SAFETY: Plain: any bytes are a T; b holds enough of them
    Some(unsafe { core::ptr::read_unaligned(b.as_ptr() as *const T) })
}

/// A module's array, by address and length in bytes.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    base: *mut u8,
    len: usize,
}

impl Region {
    /// Nothing
    pub const fn empty() -> Region {
        Region { base: core::ptr::null_mut(), len: 0 }
    }

    /// The memory of `s`, which must stay allocated and in place (see the
    /// module doc).
    pub fn of<T>(s: &mut [T]) -> Region {
        Region { base: s.as_mut_ptr() as *mut u8, len: core::mem::size_of_val(s) }
    }

    /// The length in bytes
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn at<T>(&self, off: usize) -> Option<*mut u8> {
        let end = off.checked_add(size_of::<T>())?;
        if end > self.len {
            return None;
        }
        // SAFETY: inside the region
        Some(unsafe { self.base.add(off) })
    }

    /// The `T` at byte offset `off`; None if it does not lie inside.
    pub fn read<T: Plain>(&self, off: usize) -> Option<T> {
        let p = self.at::<T>(off)?;
        // SAFETY: inside the region, valid by the contract; Plain
        Some(unsafe { core::ptr::read_unaligned(p as *const T) })
    }

    /// Writes `v` at byte offset `off`; false (nothing written) if it does
    /// not lie inside.
    pub fn write<T: Plain>(&self, off: usize, v: &T) -> bool {
        let Some(p) = self.at::<T>(off) else { return false };
        // SAFETY: as read
        unsafe { core::ptr::copy_nonoverlapping(v as *const T as *const u8, p, size_of::<T>()) };
        true
    }
}
