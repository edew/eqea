//! Decoding a bytecode module's system calls, from the tables of
//! q3shared's `imports` module: `gen_syscalls!` writes a module's dispatch
//! (the function the VM calls for each system call) from the same table
//! that writes the imports trait, so a QVM and a native module reach the
//! same trait method with the same values.
//!
//! The kinds of an argument (see `qk_ty!`) say how the module's integer
//! `args[N]` stands for a Rust value: a pointer into the module's data
//! segment is copied in, handed to the method and, if the method may change
//! it, copied back (a (buffer, size) output is cut to what fits, a struct
//! or string that crosses the segment's end is ERR_DROP: see
//! [`Vm::arg_read`]). The functions here are the kinds' loads and stores.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, CString};
use std::mem::size_of;

use q3shared::error::ComResult;
use q3types::*;
use q3zero::{Pack, PackExt};

use crate::vm::{SyscallArgs, Vm};

/// `n` structs at argument `i` (bounds-checked: past the end of the data
/// segment is ERR_DROP)
pub fn rds<T: Default + Pack>(vm: &Vm, args: &SyscallArgs, i: usize, n: usize) -> ComResult<Vec<T>> {
    vm.with_arg_bytes(args, i, n.saturating_mul(size_of::<T>()), |b| {
        b.chunks_exact(size_of::<T>())
            .map(|rec| {
                let mut t = T::default();
                t.load(rec);
                t
            })
            .collect()
    })
}

/// The struct at argument `i`
pub fn rd<T: Default + Pack>(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<T> {
    vm.with_arg_bytes(args, i, size_of::<T>(), |b| {
        let mut t = T::default();
        t.load(b);
        t
    })
}

/// The struct at argument `i`, None if it is NULL
pub fn rd_opt<T: Default + Pack>(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<Option<T>> {
    if vm.arg_is_null(args, i) {
        return Ok(None);
    }
    rd(vm, args, i).map(Some)
}

/// Writes the structs at argument `i`
pub fn wrs<T: Pack>(vm: &Vm, args: &SyscallArgs, i: usize, v: &[T]) -> ComResult<()> {
    vm.with_arg_bytes_mut(args, i, v.len() * size_of::<T>(), |b| {
        for (rec, t) in b.chunks_exact_mut(size_of::<T>()).zip(v) {
            t.store(rec);
        }
    })
}

/// Writes the struct at argument `i`
pub fn wr<T: Pack>(vm: &Vm, args: &SyscallArgs, i: usize, v: &T) -> ComResult<()> {
    wrs(vm, args, i, std::slice::from_ref(v))
}

/// The vectors at argument `i`
pub fn rd_vecs(vm: &Vm, args: &SyscallArgs, i: usize, n: usize) -> ComResult<Vec<vec3_t>> {
    let f = vm.arg_floats(args, i, n.saturating_mul(3))?;
    Ok(f.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
}

/// Writes the vectors at argument `i`
pub fn wr_vecs(vm: &Vm, args: &SyscallArgs, i: usize, v: &[vec3_t]) -> ComResult<()> {
    let f: Vec<f32> = v.iter().flatten().copied().collect();
    vm.arg_write_floats(args, i, &f)
}

/// The vector at argument `i`
pub fn rd3(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<vec3_t> {
    let f = vm.arg_floats(args, i, 3)?;
    Ok([f[0], f[1], f[2]])
}

/// A vector that may be NULL
pub fn rd3_opt(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<Option<vec3_t>> {
    if vm.arg_is_null(args, i) {
        return Ok(None);
    }
    rd3(vm, args, i).map(Some)
}

/// A color that may be NULL
pub fn rd4_opt(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<Option<vec4_t>> {
    if vm.arg_is_null(args, i) {
        return Ok(None);
    }
    let f = vm.arg_floats(args, i, 4)?;
    Ok(Some([f[0], f[1], f[2], f[3]]))
}

/// Three vectors (an axis)
pub fn rd_axis(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<[vec3_t; 3]> {
    let f = vm.arg_floats(args, i, 9)?;
    Ok([[f[0], f[1], f[2]], [f[3], f[4], f[5]], [f[6], f[7], f[8]]])
}

/// Writes the vector at argument `i`
pub fn wr3(vm: &Vm, args: &SyscallArgs, i: usize, v: &vec3_t) -> ComResult<()> {
    vm.arg_write_floats(args, i, v)
}

/// A length argument, as the count it stands for (none if negative)
pub fn len(args: &SyscallArgs, k: usize) -> usize {
    (args[k] as c_int).max(0) as usize
}

/// The `n` bytes at argument `i` as chars
pub fn chars(vm: &Vm, args: &SyscallArgs, i: usize, n: usize) -> ComResult<Vec<c_char>> {
    Ok(vm.arg_read(args, i, n)?.iter().map(|&b| b as c_char).collect())
}

/// An output buffer at argument `i` whose element count is argument `k`, cut
/// to what fits
pub fn counted_chars(vm: &Vm, args: &SyscallArgs, i: usize, k: usize) -> ComResult<Vec<c_char>> {
    let n = vm.arg_count(args, i, args[k] as c_int, 1).max(0) as usize;
    chars(vm, args, i, n)
}

/// Writes a char buffer at argument `i`
pub fn wr_chars(vm: &Vm, args: &SyscallArgs, i: usize, b: &[c_char]) -> ComResult<()> {
    let out: Vec<u8> = b.iter().map(|&c| c as u8).collect();
    vm.arg_write(args, i, &out)
}

/// An output list of ints at argument `i` whose count is argument `k`, cut
/// to what fits
pub fn counted_ints(vm: &Vm, args: &SyscallArgs, i: usize, k: usize) -> ComResult<Vec<c_int>> {
    let n = vm.arg_count(args, i, args[k] as c_int, size_of::<c_int>()).max(0) as usize;
    vm.arg_ints(args, i, n)
}

/// An output list of structs at argument `i` whose count is argument `k`,
/// cut to what fits
pub fn counted_structs<T: Default + Pack>(vm: &Vm, args: &SyscallArgs, i: usize, k: usize) -> ComResult<Vec<T>> {
    let n = vm.arg_count(args, i, args[k] as c_int, size_of::<T>()).max(0) as usize;
    rds::<T>(vm, args, i, n)
}

/// A string argument that may be NULL
pub fn opt_string(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<Option<CString>> {
    if vm.arg_is_null(args, i) {
        Ok(None)
    } else {
        vm.arg_string(args, i, usize::MAX).map(Some)
    }
}

/// The eight strings (each possibly NULL) at arguments `i` to `i + 7`
pub fn opt_strings8(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<[Option<CString>; 8]> {
    let mut v: [Option<CString>; 8] = Default::default();
    for (j, s) in v.iter_mut().enumerate() {
        *s = opt_string(vm, args, i + j)?;
    }
    Ok(v)
}

/// The eight strings as the references the method takes
pub fn as_strs8(v: &[Option<CString>; 8]) -> [Option<&std::ffi::CStr>; 8] {
    std::array::from_fn(|j| v[j].as_deref())
}

/// The NUL-terminated string at argument `i`, with its NUL, as a buffer the
/// engine changes in place
pub fn string_chars(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<Vec<c_char>> {
    let s = vm.arg_string(args, i, usize::MAX)?;
    Ok(s.as_bytes_with_nul().iter().map(|&b| b as c_char).collect())
}

/// ERR_DROP unless `n` bytes lie inside the module's memory at argument `i`
pub fn check_block(vm: &Vm, args: &SyscallArgs, i: usize, n: usize) -> ComResult<()> {
    if n != 0 && vm.arg_room(args, i).is_none_or(|r| n > r) {
        vm.arg_read(args, i, n)?;
    }
    Ok(())
}

/// VMF: a float passed in the low 32 bits of the argument.
#[inline]
pub fn vmf(x: isize) -> f32 {
    f32::from_bits(x as c_int as u32)
}

/// A float returned to a module as its bits
#[inline]
pub fn float_as_int(f: f32) -> isize {
    q3shared::FloatAsInt(f) as isize
}

/// What a call number is: the C switches on the whole intptr_t, so a number
/// outside the 32-bit range matches no case
pub fn callnum(args: &SyscallArgs) -> u32 {
    let n = args[0];
    if n as u32 as isize == n {
        n as u32
    } else {
        u32::MAX
    }
}

/// The load of an argument of kind `k`: `let p = ...;`
#[doc(hidden)]
#[macro_export]
macro_rules! qk_load {
    ($vm:ident $args:ident $p:ident ; int ; $pos:literal $(; $c:literal)?) => { let $p = $args[$pos] as ::std::ffi::c_int; };
    ($vm:ident $args:ident $p:ident ; num($t:ty) ; $pos:literal $(; $c:literal)?) => { let $p = $args[$pos] as $t; };
    ($vm:ident $args:ident $p:ident ; flo ; $pos:literal $(; $c:literal)?) => { let $p = $crate::vm_marshal::vmf($args[$pos]); };
    ($vm:ident $args:ident $p:ident ; flag ; $pos:literal $(; $c:literal)?) => { let $p = $args[$pos] as ::std::ffi::c_int != 0; };
    ($vm:ident $args:ident $p:ident ; str ; $pos:literal $(; $c:literal)?) => { let $p = $vm.arg_string($args, $pos, usize::MAX)?; };
    ($vm:ident $args:ident $p:ident ; ostr ; $pos:literal $(; $c:literal)?) => { let $p = $crate::vm_marshal::opt_string($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; ostr8 ; $pos:literal $(; $c:literal)?) => { let $p = $crate::vm_marshal::opt_strings8($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; v3 ; $pos:literal $(; $c:literal)?) => { let $p = $crate::vm_marshal::rd3($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; ov3 ; $pos:literal $(; $c:literal)?) => { let $p = $crate::vm_marshal::rd3_opt($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; v3io ; $pos:literal $(; $c:literal)?) => { let mut $p = $crate::vm_marshal::rd3($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; v4o ; $pos:literal $(; $c:literal)?) => { let $p = $crate::vm_marshal::rd4_opt($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; axis ; $pos:literal $(; $c:literal)?) => { let $p = $crate::vm_marshal::rd_axis($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; st($t:ty) ; $pos:literal $(; $c:literal)?) => { let $p = $crate::vm_marshal::rd::<$t>($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; ost($t:ty) ; $pos:literal $(; $c:literal)?) => { let $p = $crate::vm_marshal::rd_opt::<$t>($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; io($t:ty) ; $pos:literal $(; $c:literal)?) => { let mut $p = $crate::vm_marshal::rd::<$t>($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; iok($t:ty) ; $pos:literal $(; $c:literal)?) => { let mut $p = $crate::vm_marshal::rd::<$t>($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; oio($t:ty) ; $pos:literal $(; $c:literal)?) => { let mut $p = $crate::vm_marshal::rd_opt::<$t>($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; iint ; $pos:literal $(; $c:literal)?) => { let mut $p = $vm.arg_ints($args, $pos, 1)?[0]; };
    ($vm:ident $args:ident $p:ident ; iflo ; $pos:literal $(; $c:literal)?) => { let mut $p = $vm.arg_floats($args, $pos, 1)?[0]; };
    ($vm:ident $args:ident $p:ident ; cbuf ; $pos:literal ; $c:literal) => { let mut $p = $crate::vm_marshal::counted_chars($vm, $args, $pos, $c)?; };
    ($vm:ident $args:ident $p:ident ; cblk ; $pos:literal ; $c:literal) => { let mut $p = $crate::vm_marshal::chars($vm, $args, $pos, $crate::vm_marshal::len($args, $c))?; };
    ($vm:ident $args:ident $p:ident ; cin ; $pos:literal ; $c:literal) => { let $p = $crate::vm_marshal::chars($vm, $args, $pos, $crate::vm_marshal::len($args, $c))?; };
    ($vm:ident $args:ident $p:ident ; bblk ; $pos:literal ; $c:literal) => { let mut $p = $vm.arg_read($args, $pos, $crate::vm_marshal::len($args, $c))?; };
    ($vm:ident $args:ident $p:ident ; bin ; $pos:literal ; $c:literal) => { let $p = $vm.arg_read($args, $pos, $crate::vm_marshal::len($args, $c))?; };
    ($vm:ident $args:ident $p:ident ; ibuf ; $pos:literal ; $c:literal) => { let mut $p = $crate::vm_marshal::counted_ints($vm, $args, $pos, $c)?; };
    ($vm:ident $args:ident $p:ident ; sbuf ; $pos:literal $(; $c:literal)?) => { let mut $p = $crate::vm_marshal::string_chars($vm, $args, $pos)?; };
    ($vm:ident $args:ident $p:ident ; ranks ; $pos:literal ; $c:literal) => {
        // the ranks are read only for up to 256 bots
        let mut $p = $vm.arg_floats($args, $pos, $crate::vm_marshal::len($args, $c).min(256))?;
    };
    ($vm:ident $args:ident $p:ident ; ivec ; $pos:literal $(; $c:literal)?) => { let $p = $vm.arg_ints($args, $pos, 256)?; };
    ($vm:ident $args:ident $p:ident ; sts($t:ty) ; $pos:literal ; $c:literal) => { let $p = $crate::vm_marshal::rds::<$t>($vm, $args, $pos, $crate::vm_marshal::len($args, $c))?; };
    ($vm:ident $args:ident $p:ident ; ios($t:ty) ; $pos:literal ; $c:literal) => { let mut $p = $crate::vm_marshal::counted_structs::<$t>($vm, $args, $pos, $c)?; };
}

/// The expression that hands the loaded argument `p` to the method
#[doc(hidden)]
#[macro_export]
macro_rules! qk_arg {
    ($p:ident ; int) => { $p };
    ($p:ident ; num($t:ty)) => { $p };
    ($p:ident ; flo) => { $p };
    ($p:ident ; flag) => { $p };
    ($p:ident ; str) => { &$p };
    ($p:ident ; ostr) => { $p.as_deref() };
    ($p:ident ; ostr8) => { $crate::vm_marshal::as_strs8(&$p) };
    ($p:ident ; v3) => { &$p };
    ($p:ident ; ov3) => { $p.as_ref() };
    ($p:ident ; v3io) => { &mut $p };
    ($p:ident ; v4o) => { $p.as_ref() };
    ($p:ident ; axis) => { &$p };
    ($p:ident ; st($t:ty)) => { &$p };
    ($p:ident ; ost($t:ty)) => { $p.as_ref() };
    ($p:ident ; io($t:ty)) => { &mut $p };
    ($p:ident ; iok($t:ty)) => { &mut $p };
    ($p:ident ; oio($t:ty)) => { $p.as_mut() };
    ($p:ident ; iint) => { &mut $p };
    ($p:ident ; iflo) => { &mut $p };
    ($p:ident ; cbuf) => { &mut $p[..] };
    ($p:ident ; cblk) => { &mut $p[..] };
    ($p:ident ; cin) => { &$p[..] };
    ($p:ident ; bblk) => { &mut $p[..] };
    ($p:ident ; bin) => { &$p[..] };
    ($p:ident ; ibuf) => { &mut $p[..] };
    ($p:ident ; sbuf) => { &mut $p[..] };
    ($p:ident ; ranks) => { &mut $p[..] };
    ($p:ident ; ivec) => { &$p[..] };
    ($p:ident ; sts($t:ty)) => { &$p[..] };
    ($p:ident ; ios($t:ty)) => { &mut $p[..] };
}

/// What the module's memory gets after the call, from the argument `p`
/// (`$r` is the method's result)
#[doc(hidden)]
#[macro_export]
macro_rules! qk_post {
    ($vm:ident $args:ident $p:ident $r:ident ; v3io ; $pos:literal $(; $c:literal)?) => { $crate::vm_marshal::wr3($vm, $args, $pos, &$p)?; };
    ($vm:ident $args:ident $p:ident $r:ident ; io($t:ty) ; $pos:literal $(; $c:literal)?) => { $crate::vm_marshal::wr($vm, $args, $pos, &$p)?; };
    ($vm:ident $args:ident $p:ident $r:ident ; iok($t:ty) ; $pos:literal $(; $c:literal)?) => {
        if $r as isize != 0 {
            $crate::vm_marshal::wr($vm, $args, $pos, &$p)?;
        }
    };
    ($vm:ident $args:ident $p:ident $r:ident ; oio($t:ty) ; $pos:literal $(; $c:literal)?) => {
        if let Some(v) = &$p {
            $crate::vm_marshal::wr($vm, $args, $pos, v)?;
        }
    };
    ($vm:ident $args:ident $p:ident $r:ident ; iint ; $pos:literal $(; $c:literal)?) => { $vm.arg_write_ints($args, $pos, &[$p])?; };
    ($vm:ident $args:ident $p:ident $r:ident ; iflo ; $pos:literal $(; $c:literal)?) => { $vm.arg_write_floats($args, $pos, &[$p])?; };
    ($vm:ident $args:ident $p:ident $r:ident ; cbuf ; $pos:literal ; $c:literal) => { $crate::vm_marshal::wr_chars($vm, $args, $pos, &$p)?; };
    ($vm:ident $args:ident $p:ident $r:ident ; cblk ; $pos:literal ; $c:literal) => { $crate::vm_marshal::wr_chars($vm, $args, $pos, &$p)?; };
    ($vm:ident $args:ident $p:ident $r:ident ; bblk ; $pos:literal ; $c:literal) => { $vm.arg_write($args, $pos, &$p)?; };
    ($vm:ident $args:ident $p:ident $r:ident ; sbuf ; $pos:literal $(; $c:literal)?) => { $crate::vm_marshal::wr_chars($vm, $args, $pos, &$p)?; };
    ($vm:ident $args:ident $p:ident $r:ident ; ranks ; $pos:literal ; $c:literal) => { $vm.arg_write_floats($args, $pos, &$p)?; };
    ($vm:ident $args:ident $p:ident $r:ident ; ibuf ; $pos:literal ; $c:literal) => { $vm.arg_write_ints($args, $pos, &$p)?; };
    ($vm:ident $args:ident $p:ident $r:ident ; ios($t:ty) ; $pos:literal ; $c:literal) => { $crate::vm_marshal::wrs($vm, $args, $pos, &$p)?; };
    // the kinds that are only read
    ($vm:ident $args:ident $p:ident $r:ident ; $k:ident $(($($kt:tt)*))? ; $pos:literal $(; $c:literal)?) => {};
}

/// The value a call returns to the module, from the method's result `r`
#[doc(hidden)]
#[macro_export]
macro_rules! qk_ret {
    ($vm:ident $args:ident $r:ident ;) => { { let () = $r; 0isize } };
    ($vm:ident $args:ident $r:ident ; int) => { $r as isize };
    ($vm:ident $args:ident $r:ident ; num($t:ty)) => { $r as isize };
    ($vm:ident $args:ident $r:ident ; bool) => { $r as isize };
    ($vm:ident $args:ident $r:ident ; flo) => { $crate::vm_marshal::float_as_int($r) };
    ($vm:ident $args:ident $r:ident ; unit($v:expr)) => { { let () = $r; $v } };
    ($vm:ident $args:ident $r:ident ; out($t:ty) @ $rpos:literal) => {
        { $crate::vm_marshal::wr($vm, $args, $rpos, &$r)?; 0isize }
    };
}

/// One call of the dispatch: the entry's own function if it has `qvm(path)`
/// among its options, else `$default`
#[doc(hidden)]
#[macro_export]
macro_rules! qk_qvm {
    ([] $imp:expr, $vm:ident, $args:ident ; $default:block) => { $default };
    ([qvm($path:path) $($o:tt)*] $imp:expr, $vm:ident, $args:ident ; $default:block) => { $path($imp, $vm, $args)? };
    ([$_o:tt $($o:tt)*] $imp:expr, $vm:ident, $args:ident ; $default:block) => { $crate::qk_qvm!([$($o)*] $imp, $vm, $args ; $default) };
}

/// The system call dispatch of a module, `fn $fname(vm, args)`: the first
/// list is the entries that call a method of the imports `$imp`, the second
/// (QVM-only) ones that call the botlib's method of that name through the
/// macro `$bot`. A call number in neither goes to `$other`, which has the
/// number and the module's other calls (or the "bad system call" error).
#[macro_export]
macro_rules! gen_syscalls {
    (
        $(#[$fm:meta])* fn $fname:ident($vm:ident, $args:ident);
        imports = $imp:expr, bot = $bot:ident, other = $other:path;
        [ $( $(#[$em:meta])* $num:ident => $m:ident $(/ $mbot:ident)?
            ( $( $p:ident : $k:ident $(($($kt:tt)*))? @ $pos:literal $(/ $cnt:literal)? ),* $(,)? )
            $(-> $rk:ident $(($($rt:tt)*))? $(@ $rpos:literal)?)?
            $([ $($opt:tt)* ])? ; )* ]
        [ $( $vnum:ident => $vm_name:ident
            ( $( $vp:ident : $vk:ident $(($($vkt:tt)*))? @ $vpos:literal $(/ $vcnt:literal)? ),* $(,)? )
            $(-> $vrk:ident $(($($vrt:tt)*))? $(@ $vrpos:literal)?)? ; )* ]
    ) => {
        $(#[$fm])*
        #[allow(unused_mut, unused_variables, clippy::let_unit_value)]
        pub fn $fname($vm: &$crate::vm::Vm, $args: &$crate::vm::SyscallArgs) -> q3shared::error::ComResult<isize> {
            Ok(match $crate::vm_marshal::callnum($args) {
                $(
                    $num => $crate::qk_qvm!([$($($opt)*)?] $imp, $vm, $args ; {
                        $( $crate::qk_load!($vm $args $p ; $k $(($($kt)*))? ; $pos $(; $cnt)?); )*
                        let r = ($imp).$m($( $crate::qk_arg!($p ; $k $(($($kt)*))?) ),*)?;
                        $( $crate::qk_post!($vm $args $p r ; $k $(($($kt)*))? ; $pos $(; $cnt)?); )*
                        $crate::qk_ret!($vm $args r ; $($rk $(($($rt)*))? $(@ $rpos)?)?)
                    }),
                )*
                $(
                    $vnum => {
                        $( $crate::qk_load!($vm $args $vp ; $vk $(($($vkt)*))? ; $vpos $(; $vcnt)?); )*
                        let r = $bot!($vm_name $(, $crate::qk_arg!($vp ; $vk $(($($vkt)*))?))*);
                        $( $crate::qk_post!($vm $args $vp r ; $vk $(($($vkt)*))? ; $vpos $(; $vcnt)?); )*
                        $crate::qk_ret!($vm $args r ; $($vrk $(($($vrt)*))? $(@ $vrpos)?)?)
                    }
                )*
                n => return $other($vm, $args, n),
            })
        }
    };
}
