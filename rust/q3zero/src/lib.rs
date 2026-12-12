//! All-zero values and little-endian packing of plain-data types, in safe
//! Rust (no `unsafe` anywhere in this file or the macros it exports).
//!
//! - [`Zeroed`]: `const ZERO`, built field by field by `zeroed_default!` /
//!   `zeroable!`, which wrap the struct definition so the field list is
//!   written once.
//! - [`Pack`]: the struct as little-endian bytes (the QVM's view of it, and
//!   the words msg.c's delta tables index), generated the same way when the
//!   struct definition is wrapped with the `pack` keyword.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

/// A type with an all-zero value, as a constant.
pub trait Zeroed: Sized {
    const ZERO: Self;
}

macro_rules! zero_scalar {
    ($($t:ty => $z:expr),* $(,)?) => { $( impl Zeroed for $t { const ZERO: Self = $z; } )* };
}
zero_scalar!(i8 => 0, i16 => 0, i32 => 0, i64 => 0, isize => 0, u8 => 0, u16 => 0, u32 => 0, u64 => 0,
    usize => 0, f32 => 0.0, f64 => 0.0, bool => false, () => ());
impl<T> Zeroed for *mut T {
    const ZERO: Self = ::core::ptr::null_mut();
}
impl<T> Zeroed for *const T {
    const ZERO: Self = ::core::ptr::null();
}
impl<T> Zeroed for Option<T> {
    const ZERO: Self = None;
}
impl<T> Zeroed for alloc::vec::Vec<T> {
    const ZERO: Self = alloc::vec::Vec::new();
}
impl<T: Zeroed, const N: usize> Zeroed for [T; N] {
    const ZERO: Self = [const { T::ZERO }; N];
}

/// The all-zero value, as a `const`
pub const fn zeroed<T: Zeroed>() -> T {
    T::ZERO
}

/// A type that is little-endian bytes in a fixed number of bytes: integers
/// and floats, and arrays and structs of them with no padding.
pub trait Pack: Sized {
    /// The size of the type in memory, which is that of its bytes (padding
    /// between fields is written as zeros and ignored)
    const SIZE: usize;
    /// Writes the value to `out[..SIZE]`.
    fn write_le(&self, out: &mut [u8]);
    /// Reads the value from `b[..SIZE]`.
    fn read_le(&mut self, b: &[u8]);
}

macro_rules! pack_int {
    ($($t:ty),*) => { $(
        impl Pack for $t {
            const SIZE: usize = ::core::mem::size_of::<$t>();
            #[inline(always)]
            fn write_le(&self, out: &mut [u8]) {
                out[..Self::SIZE].copy_from_slice(&self.to_le_bytes());
            }
            #[inline(always)]
            fn read_le(&mut self, b: &[u8]) {
                *self = <$t>::from_le_bytes(b[..Self::SIZE].try_into().unwrap());
            }
        }
    )* };
}
pack_int!(i8, u8, i16, u16, i32, u32, i64, u64);

impl Pack for f32 {
    const SIZE: usize = 4;
    #[inline(always)]
    fn write_le(&self, out: &mut [u8]) {
        self.to_bits().write_le(out)
    }
    #[inline(always)]
    fn read_le(&mut self, b: &[u8]) {
        let mut u = 0u32;
        u.read_le(b);
        *self = f32::from_bits(u);
    }
}

impl<T: Pack, const N: usize> Pack for [T; N] {
    const SIZE: usize = T::SIZE * N;
    #[inline(always)]
    fn write_le(&self, out: &mut [u8]) {
        for (x, o) in self.iter().zip(out[..Self::SIZE].chunks_exact_mut(T::SIZE)) {
            x.write_le(o);
        }
    }
    #[inline(always)]
    fn read_le(&mut self, b: &[u8]) {
        for (x, i) in self.iter_mut().zip(b[..Self::SIZE].chunks_exact(T::SIZE)) {
            x.read_le(i);
        }
    }
}

/// Helpers for the use sites.
pub trait PackExt: Pack {
    /// The bytes, `out.len()` exactly `SIZE`.
    #[inline(always)]
    fn store(&self, out: &mut [u8]) {
        assert_eq!(out.len(), Self::SIZE);
        self.write_le(out);
    }
    /// Overwrites the value from `b`, `b.len()` exactly `SIZE`.
    #[inline(always)]
    fn load(&mut self, b: &[u8]) {
        assert_eq!(b.len(), Self::SIZE);
        self.read_le(b);
    }
    /// The value, as `N` bytes (`N` is checked against `SIZE`).
    #[inline(always)]
    fn to_bytes<const N: usize>(&self) -> [u8; N] {
        const { assert!(N == Self::SIZE) };
        let mut a = [0u8; N];
        self.write_le(&mut a);
        a
    }
}
impl<T: Pack> PackExt for T {}

/// `impl Default` as all-zero
#[doc(hidden)]
#[macro_export]
macro_rules! __default_impl {
    ($n:ident) => {
        impl ::core::default::Default for $n {
            fn default() -> Self {
                <$n as $crate::Zeroed>::ZERO
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __zeroed_impl {
    ($n:ident; $($(#[$fm:meta])* $f:ident : $ft:ty),*) => {
        impl $crate::Zeroed for $n {
            #[allow(unused_doc_comments)]
            const ZERO: Self = Self { $($(#[$fm])* $f: <$ft as $crate::Zeroed>::ZERO),* };
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __pack_impl {
    ($n:ident; $($f:ident : $ft:ty),*) => {
        impl $crate::Pack for $n {
            const SIZE: usize = ::core::mem::size_of::<$n>();
            #[inline(always)]
            fn write_le(&self, out: &mut [u8]) {
                $( $crate::Pack::write_le(&self.$f, &mut out[::core::mem::offset_of!($n, $f)..]); )*
            }
            #[inline(always)]
            fn read_le(&mut self, b: &[u8]) {
                $( $crate::Pack::read_le(&mut self.$f, &b[::core::mem::offset_of!($n, $f)..]); )*
            }
        }
        // the fields fit (the gaps, if any, are padding: written as zeros, ignored)
        const _: () = assert!(0 $(+ <$ft as $crate::Pack>::SIZE)* <= ::core::mem::size_of::<$n>());
    };
}

/// Defines the struct, and `impl Zeroed` and `impl Default` (as all-zero)
/// for it. With a leading `pack`, also `impl Pack`.
#[macro_export]
macro_rules! zeroed_default {
    ($(#[$m:meta])* $v:vis struct $n:ident { $($(#[$fm:meta])* $fv:vis $f:ident : $ft:ty),* $(,)? }) => {
        $(#[$m])* $v struct $n { $($(#[$fm])* $fv $f: $ft),* }
        $crate::__zeroed_impl!($n; $($(#[$fm])* $f: $ft),*);
        $crate::__default_impl!($n);
    };
    (pack $(#[$m:meta])* $v:vis struct $n:ident { $($(#[$fm:meta])* $fv:vis $f:ident : $ft:ty),* $(,)? }) => {
        $crate::zeroed_default! { $(#[$m])* $v struct $n { $($(#[$fm])* $fv $f: $ft),* } }
        $crate::__pack_impl!($n; $($f: $ft),*);
    };
}

/// Defines the struct and `impl Zeroed` (`Default` stays the caller's).
/// With a leading `pack`, also `impl Pack`.
#[macro_export]
macro_rules! zeroable {
    ($(#[$m:meta])* $v:vis struct $n:ident { $($(#[$fm:meta])* $fv:vis $f:ident : $ft:ty),* $(,)? }) => {
        $(#[$m])* $v struct $n { $($(#[$fm])* $fv $f: $ft),* }
        $crate::__zeroed_impl!($n; $($(#[$fm])* $f: $ft),*);
    };
    (pack $(#[$m:meta])* $v:vis struct $n:ident { $($(#[$fm:meta])* $fv:vis $f:ident : $ft:ty),* $(,)? }) => {
        $crate::zeroable! { $(#[$m])* $v struct $n { $($(#[$fm])* $fv $f: $ft),* } }
        $crate::__pack_impl!($n; $($f: $ft),*);
    };
}
