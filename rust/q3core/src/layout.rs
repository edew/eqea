//! A struct that begins with another's fields, viewed as that other: the
//! game's gentity_t as the server's sharedEntity_t (g_local.h: "the
//! server looks at a sharedEntity, which is the start of the game's
//! gentity_t"). Replaced by making `P` the first field of `T`, where the
//! engine's interface allows it.

/// `T` begins with the fields of `P`, at the same offsets, and is at least
/// as large and as aligned: a `&T` is a valid `&P`.
///
/// # Safety
/// Implement only through [`prefix!`], which checks the layout.
pub unsafe trait Prefix<P> {}

/// `T`'s leading `P`
#[inline(always)]
pub fn prefix_ref<P, T: Prefix<P>>(t: &T) -> &P {
    // SAFETY: Prefix: T's first bytes are a P (prefix! checked size,
    // alignment and the fields' offsets)
    unsafe { &*(t as *const T as *const P) }
}

/// `T`'s leading `P`, mutably
#[inline(always)]
pub fn prefix_mut<P, T: Prefix<P>>(t: &mut T) -> &mut P {
    // SAFETY: as prefix_ref; the borrow of t covers the P
    unsafe { &mut *(t as *mut T as *mut P) }
}

/// `prefix!(T: P { f1, f2, ... } next)`: implements [`Prefix<P>`] for `T`,
/// both `#[repr(C)]`, where `P`'s fields are exactly `f1, f2, ...`, `T`
/// begins with fields of the same names and types, and `next` is T's field
/// after them. Checked at compile time: the fields' names, types and
/// offsets, T's size and alignment against P's, and that `next` starts at
/// or after P's end (so writing a whole P, padding included, stays in the
/// prefix).
#[macro_export]
macro_rules! prefix {
    ($t:ty : $p:path { $($f:ident),+ $(,)? } $next:ident) => {
        const _: () = {
            assert!(::core::mem::offset_of!($t, $next) >= ::core::mem::size_of::<$p>());
            assert!(::core::mem::size_of::<$t>() >= ::core::mem::size_of::<$p>());
            assert!(::core::mem::align_of::<$t>() >= ::core::mem::align_of::<$p>());
            $( assert!(::core::mem::offset_of!($t, $f) == ::core::mem::offset_of!($p, $f)); )+
        };
        // P's fields are exactly these (an exhaustive pattern), and T's of
        // the same names have the same types
        const _: fn(&$t, &$p) = |t, p| {
            let $p { $($f),+ } = p;
            $( let _: [&_; 2] = [$f, &t.$f]; )+
        };
        // SAFETY: the checks above (both #[repr(C)] is the caller's word)
        unsafe impl $crate::layout::Prefix<$p> for $t {}
    };
}
pub use prefix;
