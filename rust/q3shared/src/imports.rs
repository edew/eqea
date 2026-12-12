//! The module boundary as data: one table per module (`game_imports!`,
//! `cgame_imports!`, `ui_imports!`, in `tables`) lists each system call
//! with the type of every argument. Generators read the table and write
//! everything that has to agree:
//! - the imports trait ([`gen_imports_trait!`], here), which the engine
//!   implements and a module linked into the executable calls;
//! - the module's `trap_` functions ([`gen_traps!`], here), which call it;
//! - the QVM system call dispatch (qcommon's `gen_syscalls!`), which
//!   decodes the module's integers and calls the same trait;
//! - the botlib pass-through methods of the server's implementation
//!   (`gen_bot_imports!`).
//!
//! An entry reads
//!
//! ```text
//! G_TRACE => trap_Trace(start: v3 @2, mins: ov3 @3, ...) -> out(trace_t) @1 [lent];
//! ```
//!
//! `G_TRACE` is the call number, `trap_Trace` the trait method and the
//! module's function, `name: kind @N` an argument: its kind says how the
//! QVM's integer at `args[N]` stands for it (see [`qk_ty!`]: `v3` is a
//! `&vec3_t` read from the module's memory, `cbuf @2 / 3` a `&mut [c_char]`
//! at `args[2]` whose element count is `args[3]`) and the type it has in
//! Rust. `-> kind` is what the call returns; `out(T) @N` has the QVM's
//! result written to `args[N]`. The words in `[...]` after it say how the call
//! differs from the rest: `lent` and `park` (the module's function takes
//! its `Game`, and lends the entities to the server around the call or
//! parks the `Game` for a nested entry), `noshim` (the module has its own
//! function), and `qvm(path)` (the call's QVM argument handling is the
//! function `path`, for the few calls the kinds cannot express). `name /
//! botname` is a method whose server implementation is a call to the
//! botlib's `botname` with the same arguments.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

/// The Rust type of an argument of kind `k` (the kinds of the tables).
#[doc(hidden)]
#[macro_export]
macro_rules! qk_ty {
    (int) => { ::std::ffi::c_int };
    (num($t:ty)) => { $t };
    (flo) => { f32 };
    (flag) => { bool };
    (str) => { &::std::ffi::CStr };
    (ostr) => { Option<&::std::ffi::CStr> };
    (ostr8) => { [Option<&::std::ffi::CStr>; 8] };
    (v3) => { &$crate::__q3types::vec3_t };
    (ov3) => { Option<&$crate::__q3types::vec3_t> };
    (v3io) => { &mut $crate::__q3types::vec3_t };
    (v4o) => { Option<&$crate::__q3types::vec4_t> };
    (axis) => { &[$crate::__q3types::vec3_t; 3] };
    (st($t:ty)) => { &$t };
    (ost($t:ty)) => { Option<&$t> };
    (io($t:ty)) => { &mut $t };
    (oio($t:ty)) => { Option<&mut $t> };
    (iok($t:ty)) => { &mut $t };
    (iint) => { &mut ::std::ffi::c_int };
    (obuf) => { Option<&mut [::std::ffi::c_char]> };
    (oint) => { Option<&mut ::std::ffi::c_int> };
    (iflo) => { &mut f32 };
    (cbuf) => { &mut [::std::ffi::c_char] };
    (cblk) => { &mut [::std::ffi::c_char] };
    (cin) => { &[::std::ffi::c_char] };
    (bblk) => { &mut [u8] };
    (bin) => { &[u8] };
    (ibuf) => { &mut [::std::ffi::c_int] };
    (ivec) => { &[::std::ffi::c_int] };
    (ranks) => { &mut [f32] };
    (sbuf) => { &mut [::std::ffi::c_char] };
    (ov3s) => { Option<&mut [$crate::__q3types::vec3_t]> };
    (sts($t:ty)) => { &[$t] };
    (ios($t:ty)) => { &mut [$t] };
}

/// The Rust type a call returns (inside the `ComResult`)
#[doc(hidden)]
#[macro_export]
macro_rules! qk_rty {
    () => { () };
    (int) => { ::std::ffi::c_int };
    (num($t:ty)) => { $t };
    (flo) => { f32 };
    (bool) => { bool };
    (out($t:ty)) => { $t };
    (unit($v:expr)) => { () };
}

/// The trait of a module's imports: `trap_` methods, each returning a
/// `ComResult` (an import that fails is raised by the module, as
/// [`crate::error::OrRaise`]).
#[macro_export]
macro_rules! gen_imports_trait {
    (
        $(#[$tm:meta])* $vis:vis trait $Trait:ident;
        [ $( $(#[$em:meta])* $num:ident => $m:ident $(/ $bot:ident)?
            ( $( $p:ident : $k:ident $(($($kt:tt)*))? @ $pos:literal $(/ $cnt:literal)? ),* $(,)? )
            $(-> $rk:ident $(($($rt:tt)*))? $(@ $rpos:literal)?)?
            $([ $($opt:tt)* ])? ; )* ]
        [ $($vmonly:tt)* ]
    ) => {
        $(#[$tm])*
        $vis trait $Trait: Sync {
            $(
                $(#[$em])*
                fn $m(&self $(, $p: $crate::qk_ty!($k $(($($kt)*))?))*)
                    -> $crate::error::ComResult<$crate::qk_rty!($($rk $(($($rt)*))?)?)>;
            )*
        }
    };
}

/// The module's side of the boundary: a `trap_` function for each method
/// (but the `noshim` ones) that calls the module's imports and raises its
/// error. `$imports` is the module's function that returns them; `$lent`
/// and `$park` its functions of that name, which take the `$Game`.
#[macro_export]
macro_rules! gen_traps {
    (
        imports = $imports:ident, game = $Game:ty, lent = $lent:ident, park = $park:ident;
        [ $( $(#[$em:meta])* $num:ident => $m:ident $(/ $bot:ident)?
            ( $( $p:ident : $k:ident $(($($kt:tt)*))? @ $pos:literal $(/ $cnt:literal)? ),* $(,)? )
            $(-> $rk:ident $(($($rt:tt)*))? $(@ $rpos:literal)?)?
            $([ $($opt:tt)* ])? ; )* ]
        [ $($vmonly:tt)* ]
    ) => {
        $(
            $crate::qk_trap! {
                [$($($opt)*)?] plain $imports, $Game, $lent, $park
                { $(#[$em])* $m ( $( $p: $k $(($($kt)*))? ),* ) $(-> $rk $(($($rt)*))?)? }
            }
        )*
    };
}

/// One `trap_` function of [`gen_traps!`]: finds the shim mode among the
/// options (`noshim`, `lent`, `park`) and writes the function.
#[doc(hidden)]
#[macro_export]
macro_rules! qk_trap {
    ([] $mode:tt $($rest:tt)*) => { $crate::qk_trap!(@emit $mode $($rest)*); };
    ([noshim $($o:tt)*] $mode:tt $($rest:tt)*) => { $crate::qk_trap!([$($o)*] noshim $($rest)*); };
    ([lent $($o:tt)*] $mode:tt $($rest:tt)*) => { $crate::qk_trap!([$($o)*] lent $($rest)*); };
    ([park $($o:tt)*] $mode:tt $($rest:tt)*) => { $crate::qk_trap!([$($o)*] park $($rest)*); };
    ([$_o:tt $($o:tt)*] $mode:tt $($rest:tt)*) => { $crate::qk_trap!([$($o)*] $mode $($rest)*); };

    (@emit noshim $($rest:tt)*) => {};
    (@emit plain $imports:ident, $Game:ty, $lent:ident, $park:ident
        { $(#[$em:meta])* $m:ident ( $( $p:ident : $k:ident $(($($kt:tt)*))? ),* ) $(-> $rk:ident $(($($rt:tt)*))?)? }
    ) => {
        $(#[$em])*
        #[allow(dead_code)]
        pub fn $m($($p: $crate::qk_ty!($k $(($($kt)*))?)),*) $(-> $crate::qk_rty!($rk $(($($rt)*))?))? {
            $crate::error::OrRaise::or_raise($imports().$m($($p),*))
        }
    };
    (@emit lent $imports:ident, $Game:ty, $lent:ident, $park:ident
        { $(#[$em:meta])* $m:ident ( $( $p:ident : $k:ident $(($($kt:tt)*))? ),* ) $(-> $rk:ident $(($($rt:tt)*))?)? }
    ) => {
        $(#[$em])*
        #[allow(dead_code)]
        pub fn $m($($p: $crate::qk_ty!($k $(($($kt)*))?),)* g: &mut $Game) $(-> $crate::qk_rty!($rk $(($($rt)*))?))? {
            $lent(g, || $crate::error::OrRaise::or_raise($imports().$m($($p),*)))
        }
    };
    (@emit park $imports:ident, $Game:ty, $lent:ident, $park:ident
        { $(#[$em:meta])* $m:ident ( $( $p:ident : $k:ident $(($($kt:tt)*))? ),* ) $(-> $rk:ident $(($($rt:tt)*))?)? }
    ) => {
        $(#[$em])*
        #[allow(dead_code)]
        pub fn $m($($p: $crate::qk_ty!($k $(($($kt)*))?),)* g: &mut $Game) $(-> $crate::qk_rty!($rk $(($($rt)*))?))? {
            $crate::error::OrRaise::or_raise($park(g, || $imports().$m($($p),*)))
        }
    };
}

/// The server's side of the botlib's calls: the methods of the table that
/// have `/ botname` are a call of the botlib's `botname` through the macro
/// `$bl`, with the same arguments.
#[macro_export]
macro_rules! gen_bot_imports {
    (
        bot = $bl:ident;
        [ $( $(#[$em:meta])* $num:ident => $m:ident $(/ $bot:ident)?
            ( $( $p:ident : $k:ident $(($($kt:tt)*))? @ $pos:literal $(/ $cnt:literal)? ),* $(,)? )
            $(-> $rk:ident $(($($rt:tt)*))? $(@ $rpos:literal)?)?
            $([ $($opt:tt)* ])? ; )* ]
        [ $($vmonly:tt)* ]
    ) => {
        $(
            $crate::qk_bot_impl! {
                ($($bot)?) $bl
                { $m ( $( $p: $k $(($($kt)*))? ),* ) $(-> $rk $(($($rt)*))?)? }
            }
        )*
    };
}

/// One method of [`gen_bot_imports!`] (nothing, if it is not a botlib call)
#[doc(hidden)]
#[macro_export]
macro_rules! qk_bot_impl {
    (() $($rest:tt)*) => {};
    (($bot:ident) $bl:ident
        { $m:ident ( $( $p:ident : $k:ident $(($($kt:tt)*))? ),* ) $(-> $rk:ident $(($($rt:tt)*))?)? }
    ) => {
        fn $m(&self $(, $p: $crate::qk_ty!($k $(($($kt)*))?))*)
            -> $crate::error::ComResult<$crate::qk_rty!($($rk $(($($rt)*))?)?)> {
            Ok($bl!($bot $(, $p)*))
        }
    };
}
