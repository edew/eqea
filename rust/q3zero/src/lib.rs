//! All-zero values of plain-data types, without `unsafe` at the use site.
//! The macros expand to `unsafe` here, in an external crate, which a
//! `forbid(unsafe_code)` crate may use: rustc does not report `unsafe_code`
//! for what a foreign macro expands to.
#![no_std]

/// Types for which the all-zero bit pattern is a valid value: integers,
/// floats, raw pointers, `Option<fn>`, unions of these, and arrays and
/// `repr(C)` structs of them.
///
/// # Safety
/// Only implement (through [`zeroed_default!`] or [`zeroable!`]) for such
/// types.
pub unsafe trait Zeroed: Sized {
    const ZERO: Self;
}

/// `impl Zeroed` and `impl Default` (as all-zero) for a plain-data type.
#[macro_export]
macro_rules! zeroed_default {
    ($t:ty) => {
        $crate::zeroable!($t);
        impl ::core::default::Default for $t {
            fn default() -> Self {
                <$t as $crate::Zeroed>::ZERO
            }
        }
    };
}

/// `impl Zeroed` for a plain-data type (`Default` stays the caller's).
#[macro_export]
macro_rules! zeroable {
    ($t:ty) => {
        // SAFETY: the caller names a plain-data type: all-zero is valid
        unsafe impl $crate::Zeroed for $t {
            const ZERO: Self = unsafe { ::core::mem::zeroed() };
        }
    };
}

/// The all-zero value, as a `const`
pub const fn zeroed<T: Zeroed>() -> T {
    T::ZERO
}
