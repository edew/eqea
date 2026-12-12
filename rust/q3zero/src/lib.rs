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

/// `impl Default` for a plain-data type with some owning fields (a `Vec`
/// inside `netchan_t`...): all-zero but for the named fields, which take
/// their own `Default`. No `Zeroed` impl (the zero value is not a const).
#[macro_export]
macro_rules! zeroed_default_but {
    ($t:ty, $($f:ident),+ $(,)?) => {
        impl ::core::default::Default for $t {
            fn default() -> Self {
                let mut v = ::core::mem::MaybeUninit::<$t>::zeroed();
                let p = v.as_mut_ptr();
                // SAFETY: the caller names a type that is all-zero valid
                // but for the named fields, which are written whole
                // before the value is assumed initialised (the zeroed
                // owners hold nothing, so overwriting leaks nothing)
                unsafe {
                    $( ::core::ptr::addr_of_mut!((*p).$f).write(::core::default::Default::default()); )+
                    v.assume_init()
                }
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

/// Types for which any bytes written over a value (its padding included)
/// give a value: plain integers and floats, and arrays and `repr(C)`
/// structs of them (a file's records, such as the AAS file's lumps).
///
/// # Safety
/// Only implement (through [`any_bytes!`]) for such types.
pub unsafe trait AnyBytes: Copy {}

/// `impl AnyBytes` for plain-data types.
#[macro_export]
macro_rules! any_bytes {
    ($($t:ty),* $(,)?) => {
        $(
            // SAFETY: the caller names plain-data types
            unsafe impl $crate::AnyBytes for $t {}
        )*
    };
}

any_bytes!(u8, i8, u16, i16, u32, i32, u64, i64, f32, f64);
// SAFETY: an array of such values is such a value
unsafe impl<T: AnyBytes, const N: usize> AnyBytes for [T; N] {}

/// Copies `src` over the start of `dst`'s bytes (as the C's `memcpy` of a
/// file's bytes into records); `src` longer than `dst`'s bytes is cut.
pub fn copy_into<T: AnyBytes>(dst: &mut [T], src: &[u8]) {
    let n = core::mem::size_of_val(dst).min(src.len());
    // SAFETY: any bytes written over a T give a T; n is within both
    unsafe { core::ptr::copy_nonoverlapping(src.as_ptr(), dst.as_mut_ptr() as *mut u8, n) };
}

/// A `repr(C)` struct made only of 4-byte integers and floats (and arrays
/// and structs of them), viewed as its words: how msg.c's delta tables
/// address the fields of entityState_t and playerState_t by offset.
///
/// # Safety
/// Only implement (through [`words!`]) for such types: no padding, no
/// field with a restricted bit pattern.
pub unsafe trait Words: Sized {
    fn words(&self) -> &[i32];
    fn words_mut(&mut self) -> &mut [i32];
}

/// `impl Words` for plain 4-byte-field structs; checks size and alignment.
#[macro_export]
macro_rules! words {
    ($($t:ty),* $(,)?) => {
        $(
            const _: () = assert!(
                ::core::mem::size_of::<$t>() % 4 == 0 && ::core::mem::align_of::<$t>() == 4
            );
            // SAFETY: the caller names plain 4-byte-field structs
            unsafe impl $crate::Words for $t {
                fn words(&self) -> &[i32] {
                    unsafe {
                        ::core::slice::from_raw_parts(
                            self as *const Self as *const i32,
                            ::core::mem::size_of::<Self>() / 4,
                        )
                    }
                }
                fn words_mut(&mut self) -> &mut [i32] {
                    unsafe {
                        ::core::slice::from_raw_parts_mut(
                            self as *mut Self as *mut i32,
                            ::core::mem::size_of::<Self>() / 4,
                        )
                    }
                }
            }
        )*
    };
}
