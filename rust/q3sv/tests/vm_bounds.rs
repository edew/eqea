//! The game's system calls on a bytecode VM's real data segment, with a
//! canary after it: a (pointer, length) that runs past the segment's end
//! no longer touches what follows. TRAP_MEMSET/MEMCPY/STRNCPY, G_FS_READ/
//! WRITE, the fixed-size writes (G_REAL_TIME's qtime_t ...) and
//! G_LOCATE_GAME_DATA's arrays end in ERR_DROP; the (buffer, size) outputs
//! (G_ARGV, G_CVAR_VARIABLE_STRING_BUFFER ...) write what fits, cut and
//! terminated at the end. The same calls inside the segment, up to its
//! last byte, are as before.
//!
//! Port only: the differential tests (compare_server) run the game as a
//! native module, whose pointers are the tests' own and unchecked.
#![allow(static_mut_refs)]

mod common;

use std::ffi::c_char;
use std::mem::size_of;

use common::*;
use q3sv::sv_game::SV_GameSystemCalls;
use qcommon::vm::{Syscalls, Vm};

const SEG: usize = 1 << 20;
const CANARY: usize = 4096;

/// A bytecode VM as currentVM, its data segment the first SEG bytes of
/// `mem`, the CANARY bytes after it 0xcc.
struct Seg {
    mem: Vec<u8>,
    vm: Box<Vm>,
    old: *mut Vm,
}

impl Seg {
    fn new() -> Seg {
        let mut mem = vec![0u8; SEG + CANARY];
        mem[SEG..].fill(0xcc);
        let image = std::ptr::slice_from_raw_parts_mut(mem.as_mut_ptr(), SEG);
        let vm = Box::new(unsafe { Vm::interpreted(c"qagame", Syscalls::Rust(SV_GameSystemCalls), image, &[]) });
        let old = unsafe { qcommon::vm::currentVM };
        let mut s = Seg { mem, vm, old };
        unsafe { qcommon::vm::currentVM = &mut *s.vm };
        s
    }
    fn put(&mut self, off: usize, b: &[u8]) {
        self.mem[off..off + b.len()].copy_from_slice(b);
    }
    fn canary_intact(&self) -> bool {
        self.mem[SEG..].iter().all(|&b| b == 0xcc)
    }
}

impl Drop for Seg {
    fn drop(&mut self) {
        unsafe { qcommon::vm::currentVM = self.old };
    }
}

/// Runs a system call; whether it ended in Com_Error, and what it returned.
fn call(args: &[isize]) -> (bool, isize) {
    let mut a = [0isize; 16];
    a[..args.len()].copy_from_slice(args);
    let mut r = 0;
    unsafe { sup_msec = next_clock() };
    let e = guarded(|| r = unsafe { SV_GameSystemCalls(&*qcommon::vm::currentVM, &a) });
    take_output();
    (e, r)
}

const END: isize = (SEG - 8) as isize;

#[test]
fn block_copies_stop_with_an_error() {
    let _g = setup();
    let mut s = Seg::new();
    s.put(0x100, b"a string\0");
    for (what, args) in [
        ("TRAP_MEMSET", vec![TRAP_MEMSET as isize, END, 0x55, 64]),
        ("TRAP_MEMCPY", vec![TRAP_MEMCPY as isize, END, 0x200, 64]),
        // the source read past the end
        ("TRAP_MEMCPY source", vec![TRAP_MEMCPY as isize, 0x200, END, 64]),
        ("TRAP_STRNCPY", vec![TRAP_STRNCPY as isize, END, 0x100, 64]),
        ("G_REAL_TIME", vec![G_REAL_TIME as isize, END]),
        ("TRAP_ANGLEVECTORS", vec![TRAP_ANGLEVECTORS as isize, 0x300, 0x400, 0x500, END]),
        ("G_LOCATE_GAME_DATA", vec![G_LOCATE_GAME_DATA as isize, END - 0xf000, 64, size_of::<sharedEntity_t>() as isize * 2, 0x200, size_of::<playerState_t>() as isize]),
    ] {
        let before = s.mem[0x200..0x240].to_vec();
        let (e, _) = call(&args);
        assert!(e, "{what}: no error");
        assert!(s.canary_intact(), "{what}: wrote past the segment");
        assert_eq!(s.mem[0x200..0x240], before[..], "{what}");
    }
    // up to the last byte: as before
    let (e, _) = call(&[TRAP_MEMSET as isize, END, 0x55, 8]);
    assert!(!e);
    assert_eq!(s.mem[SEG - 8..SEG], [0x55; 8]);
    let (e, r) = call(&[TRAP_STRNCPY as isize, END, 0x100, 8]);
    assert!(!e);
    assert_eq!(r, END);
    assert_eq!(&s.mem[SEG - 8..SEG], b"a string");
    // a source string ending before the end, copied into a buffer that fits
    s.put(SEG - 4, b"end\0");
    let (e, _) = call(&[TRAP_STRNCPY as isize, 0x600, END + 4, 64]);
    assert!(!e);
    assert_eq!(&s.mem[0x600..0x608], b"end\0\0\0\0\0");
    assert!(s.canary_intact());
}

#[test]
fn fixed_size_inputs_stop_with_an_error() {
    let _g = setup();
    let mut s = Seg::new();
    let one = 1.0f32.to_le_bytes();
    // a vec3 read: 8 bytes left is too few, 12 are enough
    let (e, _) = call(&[TRAP_PERPENDICULARVECTOR as isize, 0x300, END]);
    assert!(e, "PerpendicularVector's source read past the end");
    s.put(SEG - 12, &[one, [0; 4], [0; 4]].concat());
    let (e, _) = call(&[TRAP_PERPENDICULARVECTOR as isize, 0x300, (SEG - 12) as isize]);
    assert!(!e);
    // MatrixMultiply reads two 3x3 matrices (36 bytes each)
    let (e, _) = call(&[TRAP_MATRIXMULTIPLY as isize, 0x100, (SEG - 32) as isize, 0x400]);
    assert!(e, "MatrixMultiply's second matrix read past the end");
    let (e, _) = call(&[TRAP_MATRIXMULTIPLY as isize, 0x100, (SEG - 36) as isize, 0x400]);
    assert!(!e);
    assert!(s.canary_intact());
}

#[test]
fn output_buffers_are_cut_at_the_end() {
    let _g = setup();
    let mut s = Seg::new();
    let t = cs("averyveryverylongargument second");
    unsafe { qcommon::cmd::Cmd_TokenizeString(t.as_ptr()) };
    let (e, _) = call(&[G_ARGV as isize, 0, END, 64]);
    assert!(!e);
    assert_eq!(&s.mem[SEG - 8..SEG], b"averyve\0");
    assert!(s.canary_intact());
    // inside the segment: the whole argument
    let (e, _) = call(&[G_ARGV as isize, 0, 0x100, 64]);
    assert!(!e);
    assert_eq!(&s.mem[0x100..0x11a], b"averyveryverylongargument\0");

    set_cvar("vmb_long", "a long cvar value, longer than eight");
    s.put(0x200, b"vmb_long\0");
    let (e, _) = call(&[G_CVAR_VARIABLE_STRING_BUFFER as isize, 0x200, END, 1024]);
    assert!(!e);
    assert_eq!(&s.mem[SEG - 8..SEG], b"a long \0");
    assert!(s.canary_intact());

    let (e, _) = call(&[G_GET_SERVERINFO as isize, END, 1024]);
    assert!(!e);
    assert_eq!(s.mem[SEG - 1], 0);
    assert!(s.canary_intact());
}

/// A botlib stand-in for BotReplaceSynonyms that lengthens the string as
/// far as the botlib may (MAX_MESSAGE_SIZE with its terminator).
unsafe extern "C" fn grow_synonyms(s: *mut c_char, _context: std::ffi::c_ulong) {
    let mut n = q3shared::libc::strlen(s);
    while n < 255 {
        *s.add(n) = b'x' as c_char;
        n += 1;
    }
    *s.add(n) = 0;
}

#[test]
fn replace_synonyms_is_cut_at_the_end() {
    let _g = setup();
    let mut s = Seg::new();
    let mut export: Box<botlib_export_t> = Box::new(unsafe { std::mem::zeroed() });
    export.ai.BotReplaceSynonyms = Some(grow_synonyms);
    let old = unsafe { *q3sv::sv_game::BOTLIB.get() };
    let export: &'static q3botlib::c_abi::CBotLib = Box::leak(Box::new(q3botlib::c_abi::CBotLib(Box::leak(export))));
    unsafe { *q3sv::sv_game::BOTLIB.get() = Some(export) };
    s.put(SEG - 8, b"hi\0");
    let (e, _) = call(&[BOTLIB_AI_REPLACE_SYNONYMS as isize, END, 1]);
    assert!(!e);
    assert_eq!(&s.mem[SEG - 8..SEG], b"hixxxxx\0");
    assert!(s.canary_intact());
    // with room for the whole message: as before
    s.put(0x100, b"hi\0");
    let (e, _) = call(&[BOTLIB_AI_REPLACE_SYNONYMS as isize, 0x100, 1]);
    assert!(!e);
    assert_eq!(s.mem[0x100..].iter().position(|&b| b == 0), Some(255));
    unsafe { *q3sv::sv_game::BOTLIB.get() = old };
}

/// G_LOCATE_GAME_DATA: the server reaches any entity number below
/// MAX_GENTITIES through the array (a trace's pass entity, a client's), so
/// all of them must lie in the segment, not only numGEntities of them.
#[test]
fn game_data_holds_every_entity() {
    let _g = setup();
    let _s = Seg::new();
    let old = unsafe {
        let sv = &q3sv::state::state().sv;
        (sv.gentities, sv.gentitySize, sv.num_entities, sv.gameClients, sv.gameClientSize)
    };
    let esize = size_of::<sharedEntity_t>() as isize + 64;
    let csize = size_of::<playerState_t>() as isize;
    // 64 entities fit before the end, MAX_GENTITIES do not
    let at = SEG as isize - 100 * esize;
    let (e, _) = call(&[G_LOCATE_GAME_DATA as isize, at, 64, esize, 0x100, csize]);
    assert!(e, "a short entity array");
    let (e, _) = call(&[G_LOCATE_GAME_DATA as isize, 0x10000, 64, esize, 0x100, csize]);
    assert!(!e);
    unsafe {
        let sv = &mut q3sv::state::state().sv;
        (sv.gentities, sv.gentitySize, sv.num_entities, sv.gameClients, sv.gameClientSize) = old;
    }
}
