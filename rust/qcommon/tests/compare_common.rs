//! common.rs, net_chan.rs and vm.rs against the original common.c,
//! net_chan.c and vm.c (crate q3ref, renamed cref_*).
//!
//! - The zone: each side's mainzone and smallzone pointed at a fresh
//!   buffer of the same size, the same random sequence of allocations and
//!   frees on both, compared as available memory, printed text and the
//!   contents of every live allocation (each written by the caller).
//! - The hunk: both initialised by Com_InitHunkMemory with com_hunkMegs on
//!   each side's own cvars (as a dedicated server, so it can be small);
//!   each case clears both and runs the same allocations, temp
//!   allocations, frees, marks and clears, compared as remaining memory,
//!   Hunk_Alloc's zero fill and the contents of the live allocations.
//! - Com_Filter, Com_FilterPath, Com_StringContains, Com_HashKey,
//!   Info_Print, the command line (Com_ParseCommandLine, Com_SafeMode,
//!   Com_StartupVariable, Com_AddStartupCommands), Field_CompleteCommand.
//! - net_chan: the address routines, and a client and a server channel
//!   on each side exchanging generated messages over loopback with the
//!   packets dropped, duplicated and reordered; the channels, the
//!   msg_t, the packets sent (printed and delivered) and the channel
//!   fields the client and server read (sequences, dropped, unsent
//!   fragments) compared.
//! - vm: ParseHex, the symbol lookups on generated symbol lists, and
//!   VM_Create of a generated .qvm and .map in a test file system, then
//!   VM_Call, VM_Restart, VM_VmInfo_f, VM_VmProfile_f, VM_Free; returns,
//!   syscalls, output and the module memory the programs use compared.
//!
//! With `Q3H_STATE=1` (q3testkit::state) the internal state is compared as
//! well: where each zone and hunk allocation is (offsets), the zones' and
//! the hunk's bytes, temp block headers, the whole netchan_t and loopback
//! buffers, and the vm_t, its whole data image, code and jump table.
//!
//! Inputs where the C overruns a buffer (and the port stops at the bound
//! by design, see the modules' doc comments) are kept out, each where it
//! is generated.

#![allow(static_mut_refs, clippy::missing_safety_doc)]

use q3shared::cvar::CvarRef;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::mem::{size_of, zeroed};
use std::ptr::{addr_of_mut, null, null_mut};

use proptest::prelude::*;
use q3ref::*;
use qcommon::common as com;
use qcommon::net_chan as net;
use qcommon::sys::{cvar_t, field_t, msg_t, netadr_t, netchan_t, vmHeader_t, vmSymbol_s, vm_t};
use qcommon::vm;

mod common;

static STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    let g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    unsafe { setup() };
    g
}

fn take_output() -> Vec<u8> {
    let mut buf = vec![0u8; 1 << 20];
    let n = unsafe { ref_shim_take_output(buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    buf.truncate(n.max(0) as usize);
    buf
}

fn z(v: &[u8]) -> Vec<u8> {
    let mut b = v.to_vec();
    b.push(0);
    b
}

fn p(b: &mut [u8]) -> *mut c_char {
    b.as_mut_ptr() as *mut c_char
}

unsafe fn cstr(p: *const c_char) -> Vec<u8> {
    CStr::from_ptr(p).to_bytes().to_vec()
}

fn lossy(v: &[u8]) -> String {
    String::from_utf8_lossy(v).to_string()
}

macro_rules! same {
    ($what:expr, $a:expr, $b:expr) => {{
        let (a, b) = ($a, $b);
        prop_assert_eq!(&a, &b, "{}", $what);
        a
    }};
}

/// Runs the C, then the port; both outputs and both results must match.
macro_rules! both {
    ($what:expr, $c:expr, $r:expr) => {{
        let _ = take_output();
        let c = $c;
        let oc = take_output();
        let r = $r;
        let or = take_output();
        prop_assert_eq!(lossy(&oc), lossy(&or), "{} output", $what);
        prop_assert_eq!(&c, &r, "{}", $what);
        c
    }};
}

/// cvar_t with only integer set, for the cvar pointers the code reads
fn cvar(i: c_int) -> *mut cvar_t {
    let mut c: Box<cvar_t> = Box::new(unsafe { zeroed() });
    c.integer = i;
    c.value = i as f32;
    Box::into_raw(c)
}

const HUNK_MEGS: c_int = 2;
const C_ZONE: usize = 1 << 20;

static mut DONE: bool = false;
static mut C_DEV: *mut cvar_t = null_mut();
static mut C_DEDICATED: *mut cvar_t = null_mut();

/// Both cvar and command systems back to nothing and initialised.
unsafe fn reset_cvars() {
    ref_cvar_reset();
    ref_cmd_reset();
    qcommon::cvar::reset_for_tests();
    qcommon::cmd::reset_for_tests();
    qcommon::cmd::Cbuf_Init(); // as ref_cmd_reset does
    ref_Cmd_Init();
    ref_Cvar_Init();
    qcommon::cmd::Cmd_Init();
    qcommon::cvar::Cvar_Init();
}

/// Once: the file systems, the C's developer cvar (the port's is set up
/// by q3ref) and zones, and both hunks.
unsafe fn setup() {
    if DONE {
        return;
    }
    DONE = true;
    common::fs_reset();
    reset_cvars();
    common::fs_start("common", &[]);

    // the C's zones, as the port's are set up before main
    C_DEV = cvar(1);
    cref_com_developer = C_DEV as *mut c_void;
    let main = Box::leak(vec![0u64; C_ZONE / 8].into_boxed_slice());
    let small = Box::leak(vec![0u64; C_ZONE / 8].into_boxed_slice());
    cref_mainzone = main.as_mut_ptr() as *mut c_void;
    cref_smallzone = small.as_mut_ptr() as *mut c_void;
    cref_Z_ClearZone(cref_mainzone, C_ZONE as c_int);
    cref_Z_ClearZone(cref_smallzone, C_ZONE as c_int);

    // both hunks: as a dedicated server, first below the minimum (which
    // prints), then HUNK_MEGS
    let _ = take_output();
    C_DEDICATED = cvar(1);
    cref_com_dedicated = C_DEDICATED as *mut c_void;
    com::com_dedicated.set(CvarRef::from_ptr(C_DEDICATED));
    for megs in [c"0", c"2"] {
        assert_eq!(HUNK_MEGS, 2);
        common::set(true, "com_hunkMegs", megs.to_bytes());
        common::set(false, "com_hunkMegs", megs.to_bytes());
        let _ = take_output();
        cref_Com_InitHunkMemory();
        let c = take_output();
        com::Com_InitHunkMemory();
        let r = take_output();
        assert_eq!(lossy(&c), lossy(&r), "Com_InitHunkMemory with com_hunkMegs {megs:?}");
    }
    cref_com_dedicated = null_mut();
    com::com_dedicated.set(None);
    assert_eq!(cref_Hunk_MemoryRemaining(), HUNK_MEGS << 20);
    assert_eq!(com::Hunk_MemoryRemaining(), HUNK_MEGS << 20);
    let _ = take_output();
}

/// pad as common.c's PAD
fn pad(v: i64, a: i64) -> i64 {
    (v + a - 1) & !(a - 1)
}

// ===========================================================================
// the zone

const TAG_GENERAL: c_int = 1;
const TAG_SMALL: c_int = 4;
const TAG_STATIC: c_int = 5;
const MEMBLOCK: i64 = size_of::<com::memblock_t>() as i64;

#[derive(Debug, Clone)]
enum ZOp {
    Tag(c_int, c_int),
    Malloc(c_int),
    SMalloc(c_int),
    Free(usize),
    Copy(Vec<u8>),
    Avail,
    Check,
}

fn zsize() -> impl Strategy<Value = c_int> {
    prop_oneof![6 => 0..200, 3 => 200..3000, 1 => 3000..40000, 1 => prop::sample::select(vec![0, 1, 12, 27, 28, 29, 60, 64, 65])]
}

fn zop() -> impl Strategy<Value = ZOp> {
    prop_oneof![
        3 => (zsize(), prop::sample::select(vec![1, 2, 3, 4, 5, 6, 77])).prop_map(|(s, t)| ZOp::Tag(s, t)),
        3 => zsize().prop_map(ZOp::Malloc),
        2 => zsize().prop_map(ZOp::SMalloc),
        5 => any::<usize>().prop_map(ZOp::Free),
        2 => prop_oneof![
            Just(vec![]),
            (b'0'..=b'9').prop_map(|c| vec![c]),
            proptest::collection::vec(1u8..=255, 1..300),
        ].prop_map(ZOp::Copy),
        1 => Just(ZOp::Avail),
        1 => Just(ZOp::Check),
    ]
}

/// A zone's bytes, with the bytes nothing defines zeroed, then every
/// 8-byte word that points into the zone made an offset from it. Undefined: a block
/// header's padding, a free block's payload and the slack after what was
/// asked for of a block in use. Those hold whatever was there before,
/// such as an old header's pointer with its top half overwritten by a
/// ZONEID trailer, which differs between the two sides' buffers.
/// `live` is (pointer, bytes asked for and written) of this side's blocks.
unsafe fn zone_image(base: *const u8, size: usize, live: &[(*mut c_void, usize)]) -> Vec<u8> {
    let mut v = std::slice::from_raw_parts(base, size).to_vec();
    // the undefined bytes first: one byte asked for next to seven stale
    // ones can read as a pointer
    let int = |v: &[u8], at: usize| i32::from_le_bytes(v[at..at + 4].try_into().unwrap());
    let head = size_of::<com::memblock_t>();
    let mut b = size_of::<com::memzone_t>();
    while b + head <= size {
        let (bsize, tag) = (int(&v, b) as usize, int(&v, b + 4));
        if bsize < head || b + bsize > size {
            break; // a broken chain: leave the rest for the compare
        }
        v[b + 28..b + head].fill(0);
        let data = b + head;
        if tag == 0 {
            v[data..b + bsize].fill(0);
        } else if let Some(&(_, asked)) = live.iter().find(|e| e.0 as usize == base as usize + data) {
            if data + asked < b + bsize - 4 {
                v[data + asked..b + bsize - 4].fill(0);
            }
        }
        b += bsize;
    }
    let lo = base as u64;
    for i in (0..size - 7).step_by(8) {
        let w = u64::from_le_bytes(v[i..i + 8].try_into().unwrap());
        if w >= lo && w <= lo + size as u64 {
            v[i..i + 8].copy_from_slice(&(w - lo + 0x0a00_0000_0000_0000).to_le_bytes());
        }
    }
    v
}

/// Whether Z_TagMalloc(size) finds a free block in zone (else it stops
/// with ERR_FATAL)
unsafe fn zone_fits(zone: *mut com::memzone_t, size: c_int) -> bool {
    let need = pad(size as i64 + MEMBLOCK + 4, 16);
    let head = addr_of_mut!((*zone).blocklist);
    let mut b = (*head).next;
    while b != head {
        if (*b).tag == 0 && (*b).size as i64 >= need {
            return true;
        }
        b = (*b).next;
    }
    false
}

/// Puts each side's zones back as they were, however the case ends.
struct ZoneSwap {
    c: (*mut c_void, *mut c_void),
    r: (*mut com::memzone_t, *mut com::memzone_t),
}

impl Drop for ZoneSwap {
    fn drop(&mut self) {
        unsafe {
            cref_mainzone = self.c.0;
            cref_smallzone = self.c.1;
            com::mainzone = self.r.0;
            com::smallzone = self.r.1;
        }
    }
}

/// Where an allocation is: (in the small zone, offset), or a static
/// string's contents (CopyString of "" or one digit).
#[derive(Debug, PartialEq)]
enum At {
    Zone(bool, isize),
    Static(Vec<u8>),
}

fn at(ptr: *mut c_void, main: *const u8, small: *const u8, msize: usize, ssize: usize) -> At {
    let a = ptr as usize;
    if a >= main as usize && a < main as usize + msize {
        At::Zone(false, (a - main as usize) as isize)
    } else if a >= small as usize && a < small as usize + ssize {
        At::Zone(true, (a - small as usize) as isize)
    } else {
        At::Static(unsafe { cstr(ptr as *const c_char) })
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn zone(msize in prop::sample::select(vec![4096usize, 32 << 10, 256 << 10]), ssize in prop::sample::select(vec![2048usize, 16 << 10]),
            ops in proptest::collection::vec(zop(), 1..120)) {
        let _g = lock();
        unsafe {
            let _swap = ZoneSwap { c: (cref_mainzone, cref_smallzone), r: (com::mainzone, com::smallzone) };
            let mut cm = vec![0u64; msize / 8];
            let mut cs = vec![0u64; ssize / 8];
            let mut rm = vec![0u64; msize / 8];
            let mut rs = vec![0u64; ssize / 8];
            let (cmp, csp) = (cm.as_mut_ptr() as *mut u8, cs.as_mut_ptr() as *mut u8);
            let (rmp, rsp) = (rm.as_mut_ptr() as *mut u8, rs.as_mut_ptr() as *mut u8);
            cref_Z_ClearZone(cmp as *mut c_void, msize as c_int);
            cref_Z_ClearZone(csp as *mut c_void, ssize as c_int);
            com::Z_ClearZone(rmp as *mut com::memzone_t, msize as c_int);
            com::Z_ClearZone(rsp as *mut com::memzone_t, ssize as c_int);
            cref_mainzone = cmp as *mut c_void;
            cref_smallzone = csp as *mut c_void;
            com::mainzone = rmp as *mut com::memzone_t;
            com::smallzone = rsp as *mut com::memzone_t;

            // (C pointer, port pointer, tag, requested size)
            let mut live: Vec<(*mut c_void, *mut c_void, c_int, usize)> = vec![];
            for (i, op) in ops.iter().enumerate() {
                let _ = take_output();
                let mut new: Option<(*mut c_void, *mut c_void, c_int, usize)> = None;
                match op {
                    ZOp::Tag(size, tag) => {
                        let zone = if *tag == TAG_SMALL { com::smallzone } else { com::mainzone };
                        if !zone_fits(zone, *size) { continue; }
                        let c = cref_Z_TagMalloc(*size, *tag);
                        let r = com::Z_TagMalloc(*size, *tag);
                        new = Some((c, r, *tag, *size as usize));
                    }
                    ZOp::Malloc(size) => {
                        if !zone_fits(com::mainzone, *size) { continue; }
                        let c = cref_Z_Malloc(*size);
                        let r = com::Z_Malloc(*size);
                        same!("Z_Malloc zero-filled", std::slice::from_raw_parts(c as *const u8, *size as usize).to_vec(),
                            std::slice::from_raw_parts(r as *const u8, *size as usize).to_vec());
                        new = Some((c, r, TAG_GENERAL, *size as usize));
                    }
                    ZOp::SMalloc(size) => {
                        if !zone_fits(com::smallzone, *size) { continue; }
                        let c = cref_S_Malloc(*size);
                        let r = com::S_Malloc(*size);
                        new = Some((c, r, TAG_SMALL, *size as usize));
                    }
                    ZOp::Free(k) => {
                        if live.is_empty() { continue; }
                        let k = k % live.len();
                        let (c, r, tag, _) = live[k];
                        cref_Z_Free(c);
                        com::Z_Free(r);
                        if tag != TAG_STATIC { live.remove(k); }
                    }
                    ZOp::Copy(s) => {
                        let s = z(s);
                        let n = s.len() as c_int;
                        let is_static = s.len() == 1 || (s.len() == 2 && s[0].is_ascii_digit());
                        if !is_static && !zone_fits(com::smallzone, n) { continue; }
                        let c = cref_CopyString(s.as_ptr() as *const c_char) as *mut c_void;
                        let r = com::CopyString(s.as_ptr() as *const c_char) as *mut c_void;
                        same!("CopyString", cstr(c as *const c_char), cstr(r as *const c_char));
                        let tag = if is_static { TAG_STATIC } else { TAG_SMALL };
                        // the static ones are not to be written
                        new = Some((c, r, tag, if is_static { 0 } else { s.len() }));
                    }
                    ZOp::Avail => {
                        same!("Z_AvailableMemory", cref_Z_AvailableMemory(), com::Z_AvailableMemory());
                        same!("Z_AvailableZoneMemory small", cref_Z_AvailableZoneMemory(csp as *mut c_void),
                            com::Z_AvailableZoneMemory(rsp as *mut com::memzone_t));
                    }
                    ZOp::Check => {
                        cref_Z_CheckHeap();
                        com::Z_CheckHeap();
                    }
                }
                if let Some((c, r, tag, size)) = new {
                    if q3testkit::state::enabled() {
                        same!(format!("op {i} {op:?} where"), at(c, cmp, csp, msize, ssize), at(r, rmp, rsp, msize, ssize));
                    }
                    // the same contents on both, written by the caller
                    for j in 0..size {
                        let b = (i * 7 + j * 13) as u8;
                        *(c as *mut u8).add(j) = b;
                        *(r as *mut u8).add(j) = b;
                    }
                    live.push((c, r, tag, size));
                }
                let oc = take_output();
                same!(format!("op {i} output"), lossy(&oc), String::new());
                // what the callers wrote is still there
                for (k, &(c, r, _, size)) in live.iter().enumerate() {
                    if std::slice::from_raw_parts(c as *const u8, size) != std::slice::from_raw_parts(r as *const u8, size) {
                        prop_assert!(false, "op {} {:?}: live allocation {} ({} bytes) differs", i, op, k, size);
                    }
                }
                if q3testkit::state::enabled() {
                    let lc: Vec<_> = live.iter().map(|e| (e.0, e.3)).collect();
                    let lr: Vec<_> = live.iter().map(|e| (e.1, e.3)).collect();
                    same!(format!("op {i} {op:?} main zone"), zone_image(cmp, msize, &lc), zone_image(rmp, msize, &lr));
                    same!(format!("op {i} {op:?} small zone"), zone_image(csp, ssize, &lc), zone_image(rsp, ssize, &lr));
                }
            }

            // meminfo over these zones, the hunk cleared so both hunks
            // print the same; the total zone line is each side's own
            // setup (the port's test zone, the C's none)
            let _ = take_output();
            cref_Hunk_Clear();
            com::Hunk_Clear();
            ref_Cmd_TokenizeString(c"meminfo".as_ptr());
            qcommon::cmd::Cmd_TokenizeString(c"meminfo".as_ptr());
            let _ = take_output();
            cref_Com_Meminfo_f();
            let oc = take_output();
            com::Com_Meminfo_f();
            let or = take_output();
            let strip = |o: &[u8]| lossy(o).lines().filter(|l| !l.contains("bytes total zone")).collect::<Vec<_>>().join("\n");
            same!("Com_Meminfo_f", strip(&oc), strip(&or));
        }
    }
}

// ===========================================================================
// the hunk

// ha_pref: h_high, h_low, h_dontcare
const H_HIGH: c_int = 0;
const H_LOW: c_int = 1;
const H_DONTCARE: c_int = 2;

#[derive(Debug, Clone)]
enum HOp {
    Alloc(c_int, c_int),
    Temp(c_int),
    FreeTemp(usize),
    ClearTemp,
    SetMark,
    ClearToMark,
    CheckMark,
    Remaining,
}

fn hsize() -> impl Strategy<Value = c_int> {
    prop_oneof![
        4 => 0..300,
        3 => 300..20000,
        2 => 20000..600000,
        1 => prop::sample::select(vec![1, 7, 8, 9, 31, 32, 33, 1 << 20, (2 << 20) - 64, 2 << 20]),
    ]
}

fn hop() -> impl Strategy<Value = HOp> {
    prop_oneof![
        5 => (hsize(), prop::sample::select(vec![H_DONTCARE, H_LOW, H_HIGH])).prop_map(|(s, p)| HOp::Alloc(s, p)),
        4 => hsize().prop_map(HOp::Temp),
        4 => any::<usize>().prop_map(HOp::FreeTemp),
        1 => Just(HOp::ClearTemp),
        1 => Just(HOp::SetMark),
        1 => Just(HOp::ClearToMark),
        1 => Just(HOp::CheckMark),
        1 => Just(HOp::Remaining),
    ]
}

/// Each side's s_hunkData: after a clear the first low allocation is at it.
unsafe fn hunk_bases() -> (*mut u8, *mut u8) {
    cref_Hunk_Clear();
    com::Hunk_Clear();
    let c = cref_Hunk_Alloc(32, H_LOW) as *mut u8;
    let r = com::Hunk_Alloc(32, H_LOW as qcommon::sys::ha_pref) as *mut u8;
    cref_Hunk_Clear();
    com::Hunk_Clear();
    (c, r)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn hunk(ops in proptest::collection::vec(hop(), 1..80)) {
        let _g = lock();
        unsafe {
            let total = (HUNK_MEGS << 20) as usize;
            let (cb, rb) = hunk_bases();
            both!("Hunk_Clear", cref_Hunk_Clear(), com::Hunk_Clear());
            // the bytes no allocation writes are left from earlier cases
            // (or from a failing one's half run): the same start each time
            std::ptr::write_bytes(cb, 0, total);
            std::ptr::write_bytes(rb, 0, total);
            // (C, port, requested size) of the temp blocks still in use
            let mut temps: Vec<(*mut u8, *mut u8, usize)> = vec![];
            // (C, port, size, allocated after the mark) of the live
            // Hunk_Allocs: ClearToMark frees those after the mark
            let mut perm: Vec<(*mut u8, *mut u8, usize, bool)> = vec![];
            let state = q3testkit::state::enabled();
            for (i, op) in ops.iter().enumerate() {
                let remaining = com::Hunk_MemoryRemaining() as i64;
                let what = format!("op {i} {op:?}");
                match op {
                    HOp::Alloc(size, pref) => {
                        // past the end is ERR_DROP
                        if pad(*size as i64, 32) > remaining { continue; }
                        let _ = take_output();
                        let c = cref_Hunk_Alloc(*size, *pref) as *mut u8;
                        let oc = take_output();
                        let r = com::Hunk_Alloc(*size, *pref as qcommon::sys::ha_pref) as *mut u8;
                        let or = take_output();
                        same!(format!("{what} output"), lossy(&oc), lossy(&or));
                        if state {
                            same!(format!("{what} offset"), c.offset_from(cb), r.offset_from(rb));
                        }
                        let n = *size as usize;
                        prop_assert!(std::slice::from_raw_parts(c, n).iter().all(|&b| b == 0), "{} C not zero-filled", what);
                        prop_assert!(std::slice::from_raw_parts(r, n).iter().all(|&b| b == 0), "{} not zero-filled", what);
                        std::ptr::write_bytes(c, (i * 11) as u8 ^ 0xa3, n);
                        std::ptr::write_bytes(r, (i * 11) as u8 ^ 0xa3, n);
                        perm.push((c, r, n, true));
                    }
                    HOp::Temp(size) => {
                        if pad(*size as i64, 8) + 8 > remaining { continue; }
                        let _ = take_output();
                        let c = cref_Hunk_AllocateTempMemory(*size) as *mut u8;
                        let r = com::Hunk_AllocateTempMemory(*size) as *mut u8;
                        if state {
                            same!(format!("{what} offset"), c.offset_from(cb), r.offset_from(rb));
                            same!(format!("{what} header"), std::slice::from_raw_parts(c.sub(8), 8).to_vec(), std::slice::from_raw_parts(r.sub(8), 8).to_vec());
                        }
                        std::ptr::write_bytes(c, (i * 5) as u8 ^ 0x5c, *size as usize);
                        std::ptr::write_bytes(r, (i * 5) as u8 ^ 0x5c, *size as usize);
                        temps.push((c, r, *size as usize));
                    }
                    HOp::FreeTemp(k) => {
                        if temps.is_empty() { continue; }
                        let (c, r, _) = temps.remove(k % temps.len());
                        both!(&what, cref_Hunk_FreeTempMemory(c as *mut c_void), com::Hunk_FreeTempMemory(r as *mut c_void));
                    }
                    HOp::ClearTemp => {
                        both!(&what, cref_Hunk_ClearTempMemory(), com::Hunk_ClearTempMemory());
                        temps.clear();
                    }
                    HOp::SetMark => {
                        both!(&what, cref_Hunk_SetMark(), com::Hunk_SetMark());
                        for p in perm.iter_mut() { p.3 = false; }
                    }
                    HOp::ClearToMark => {
                        both!(&what, cref_Hunk_ClearToMark(), com::Hunk_ClearToMark());
                        temps.clear();
                        perm.retain(|p| !p.3);
                    }
                    HOp::CheckMark => { both!(&what, cref_Hunk_CheckMark(), com::Hunk_CheckMark()); }
                    HOp::Remaining => {}
                }
                same!(format!("{what} Hunk_MemoryRemaining"), cref_Hunk_MemoryRemaining(), com::Hunk_MemoryRemaining());
            }
            // what the callers wrote is still there
            for (k, &(c, r, n, _)) in perm.iter().enumerate() {
                prop_assert!(std::slice::from_raw_parts(c, n) == std::slice::from_raw_parts(r, n), "Hunk_Alloc {} ({} bytes) differs", k, n);
            }
            for (k, &(c, r, n)) in temps.iter().enumerate() {
                prop_assert!(std::slice::from_raw_parts(c, n) == std::slice::from_raw_parts(r, n), "temp block {} ({} bytes) differs", k, n);
            }
            if state {
                same!("the hunk", std::slice::from_raw_parts(cb, total).to_vec(), std::slice::from_raw_parts(rb, total).to_vec());
            }
            both!("Hunk_Clear", cref_Hunk_Clear(), com::Hunk_Clear());
        }
    }
}

// ===========================================================================
// strings

fn fbyte() -> impl Strategy<Value = u8> {
    prop_oneof![
        5 => b'a'..=b'd',
        2 => b'A'..=b'D',
        3 => prop::sample::select(b"*?[]-/\\:.".to_vec()),
        1 => 0x80u8..=0xff,
        1 => 1u8..=0xff,
    ]
}

/// A string at the start of a zero-filled buffer: Com_Filter steps past
/// the end of the name (a '?' at its end) and of the filter (a '[' class
/// left open) and reads on; zeros there keep it defined.
/// Zeroes the stack below the caller's frame, where the next call's frame
/// goes.
#[inline(never)]
fn zero_stack() {
    let mut a = [0u8; 16384];
    std::hint::black_box(&mut a);
}

fn padded(v: &[u8]) -> Vec<u8> {
    let mut b = v.to_vec();
    b.resize(v.len() + 2048, 0);
    b
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    #[test]
    fn filters(filter in proptest::collection::vec(fbyte(), 0..20), name in proptest::collection::vec(fbyte(), 0..20),
               cs in any::<bool>(), maxlen in -2i32..30, long in 0usize..100) {
        let _g = lock();
        let mut name = name;
        // paths longer than MAX_QPATH, for Com_FilterPath's copy
        name.extend(std::iter::repeat_n(b'b', long));
        let (mut f, mut n) = (padded(&filter), padded(&name));
        let (mut f2, mut n2) = (f.clone(), n.clone());
        unsafe {
            same!("Com_Filter", cref_Com_Filter(p(&mut f), p(&mut n), cs as c_int), com::Com_Filter(p(&mut f2), p(&mut n2), cs as c_int));
            // Com_Filter can step past the filter's or the name's end (an
            // unclosed [ set that matched, a ? at the name's end); in
            // Com_FilterPath those are its uninitialised stack copies,
            // which the port zero-fills. Zero the C's stack to match.
            let (pf, pn) = (p(&mut f), p(&mut n));
            zero_stack();
            let c = cref_Com_FilterPath(pf, pn, cs as c_int);
            same!("Com_FilterPath", c, com::Com_FilterPath(p(&mut f2), p(&mut n2), cs as c_int));
            let (pc, pr) = (cref_Com_StringContains(p(&mut n), p(&mut f), cs as c_int), com::Com_StringContains(p(&mut n2), p(&mut f2), cs as c_int));
            same!("Com_StringContains", (!pc.is_null()).then(|| pc.offset_from(p(&mut n))), (!pr.is_null()).then(|| pr.offset_from(p(&mut n2))));
            same!("Com_HashKey", cref_Com_HashKey(p(&mut n), maxlen), com::Com_HashKey(p(&mut n2), maxlen));
        }
        same!("buffers", (f, n), (f2, n2));
    }

    #[test]
    fn info_print(pairs in proptest::collection::vec((proptest::collection::vec(1u8..=255, 0..40), proptest::collection::vec(1u8..=255, 0..40), any::<bool>()), 0..8),
                  long in prop_oneof![3 => Just(0usize), 1 => 400usize..511], lead in any::<bool>(), cut in any::<bool>()) {
        let _g = lock();
        // keys and values under 512 (the C copies them into 512 bytes)
        let mut s = vec![];
        if lead { s.push(b'\\'); }
        for (k, v, sep) in &pairs {
            s.extend(k.iter().map(|&b| if b == b'\\' { b'x' } else { b }));
            s.push(b'\\');
            s.extend(v.iter().map(|&b| if b == b'\\' { b'y' } else { b }));
            if *sep { s.push(b'\\'); }
        }
        // the L's go on the last key or value: keep it to 511
        let last = s.iter().rev().take_while(|&&b| b != b'\\').count();
        s.extend(std::iter::repeat_n(b'L', long.min(511 - last)));
        if cut && !s.is_empty() { s.pop(); }
        let s = z(&s);
        both!("Info_Print", unsafe { cref_Info_Print(s.as_ptr() as *const c_char) }, unsafe { com::Info_Print(s.as_ptr() as *const c_char) });
    }
}

// ===========================================================================
// the command line

fn cmdline() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(
        prop::sample::select(vec![
            "+", "+set ", "set ", "+seta ", "+safe", "safe", "+cvar_restart", "+echo ", "echo ", "a", "b", "c", "A",
            " ", "1", "\"x y\"", "\"", "\n", "\r", "+toggle ", "+reset ", "+set a ", "+set b 2", "+set c \"3 4\"",
            "+sets a 5", "\u{80}", "+setz",
        ]),
        0..50,
    )
    .prop_map(|v| v.concat().into_bytes())
}

/// Each side's cvars, as cvarlist prints them
unsafe fn cvar_list(c_side: bool) -> Vec<u8> {
    let _ = take_output();
    if c_side {
        ref_Cmd_TokenizeString(c"cvarlist".as_ptr());
        ref_Cvar_List_f();
    } else {
        qcommon::cmd::Cmd_TokenizeString(c"cvarlist".as_ptr());
        qcommon::cvar::Cvar_List_f();
    }
    take_output()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn command_line(line in cmdline(), m in prop::sample::select(vec![None, Some("a"), Some("b"), Some("c"), Some("x")])) {
        let _g = lock();
        unsafe {
            reset_cvars();
            let _ = take_output();
            let base = z(&line);
            let (mut cb, mut rb) = (base.clone(), base);
            let (cp, rp) = (p(&mut cb), p(&mut rb));
            cref_Com_ParseCommandLine(cp);
            com::Com_ParseCommandLine(rp);
            let lines = |c: bool| -> Vec<isize> {
                if c {
                    (0..cref_com_numConsoleLines as usize).map(|i| cref_com_consoleLines[i].offset_from(cp)).collect()
                } else {
                    (0..com::com_numConsoleLines as usize).map(|i| com::com_consoleLines[i].offset_from(rp)).collect()
                }
            };
            same!("console lines", lines(true), lines(false));
            same!("command line", &cb, &rb);

            both!("Com_SafeMode", cref_Com_SafeMode(), com::Com_SafeMode());
            same!("command line after Com_SafeMode", &cb, &rb);

            let mc = m.map(|s| z(s.as_bytes()));
            let mp = mc.as_ref().map_or(null(), |v| v.as_ptr() as *const c_char);
            both!("Com_StartupVariable", cref_Com_StartupVariable(mp), com::Com_StartupVariable(mp));
            same!("cvars", lossy(&cvar_list(true)), lossy(&cvar_list(false)));

            both!("Com_AddStartupCommands", cref_Com_AddStartupCommands(), com::Com_AddStartupCommands());
            both!("Cbuf_Execute", ref_Cbuf_Execute(), qcommon::cmd::Cbuf_Execute());
            same!("cvars after the commands", lossy(&cvar_list(true)), lossy(&cvar_list(false)));
        }
    }
}

// ===========================================================================
// Field_CompleteCommand

const NAMES: &[&str] = &[
    "map", "map_restart", "maxclients", "Mapname", "sv_hostname", "sv_maxclients", "snd_restart", "s_volume", "s_",
    "m", "MAP", "devmap", "vid_restart", "name", "names",
];

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    #[test]
    fn complete(cmds in proptest::collection::vec(prop::sample::select(NAMES), 0..8),
                cvars in proptest::collection::vec(prop::sample::select(NAMES), 0..8),
                lead in prop::sample::select(vec!["", "\\", "/", " ", "\\\\"]),
                word in prop_oneof![prop::sample::select(NAMES).prop_map(|s| s[..s.len().min(3)].to_string()), "[a-zA-Z_]{0,6}"],
                rest in prop::sample::select(vec!["", " ", " q3dm1", " \"a b\" c", " x;y", " 1 2 3 4"]),
                long in prop_oneof![3 => Just(0usize), 1 => 200usize..260]) {
        let _g = lock();
        unsafe {
            reset_cvars();
            for c in &cmds {
                let n = z(c.as_bytes());
                ref_Cmd_AddCommand(n.as_ptr() as *const c_char, None);
                qcommon::cmd::Cmd_AddCommand(n.as_ptr() as *const c_char, None);
            }
            for c in &cvars {
                let n = z(c.as_bytes());
                ref_Cvar_Get(n.as_ptr() as *const c_char, c"v".as_ptr(), 0);
                qcommon::cvar::Cvar_Get(n.as_ptr() as *const c_char, c"v".as_ptr(), 0);
            }
            let mut text = format!("{lead}{word}{rest}").into_bytes();
            text.extend(std::iter::repeat_n(b'z', long));
            text.truncate(255);
            let mut f: field_t = zeroed();
            f.widthInChars = 40;
            f.scroll = 3;
            for (d, s) in f.buffer.iter_mut().zip(&text) { *d = *s as c_char; }
            let mut g = f;
            both!("Field_CompleteCommand",
                cref_Field_CompleteCommand(&mut f as *mut field_t as *mut c_void),
                com::Field_CompleteCommand(&mut g));
            let bytes = |f: &field_t| std::slice::from_raw_parts(f as *const field_t as *const u8, size_of::<field_t>()).to_vec();
            same!("field", bytes(&f), bytes(&g));
            cref_Field_Clear(&mut f as *mut field_t as *mut c_void);
            com::Field_Clear(&mut g);
            same!("Field_Clear", bytes(&f), bytes(&g));
        }
    }
}

// ===========================================================================
// net_chan: addresses

fn ra(a: &netadr_t) -> RefNetadr {
    unsafe { std::mem::transmute_copy(a) }
}

fn adr() -> impl Strategy<Value = netadr_t> {
    // no IPX (types 5 and 6): the port has none
    (prop_oneof![4 => 0u32..5, 1 => any::<u32>().prop_filter("IPX", |t| !(5..=6).contains(t))], prop_oneof![any::<[u8; 4]>(), Just([127, 0, 0, 1])], any::<[u8; 10]>(), prop_oneof![any::<u16>(), Just(0x386d)])
        .prop_map(|(t, ip, ipx, port)| netadr_t { type_: t, ip, ipx, port })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    #[test]
    fn addresses(a in adr(), b in adr(), same_base in any::<bool>(), same_port in any::<bool>()) {
        let _g = lock();
        let mut b = b;
        if same_base { b.type_ = a.type_; b.ip = a.ip; b.ipx = a.ipx; }
        if same_port { b.port = a.port; }
        unsafe {
            both!("NET_AdrToString", cstr(cref_NET_AdrToString(ra(&a))), cstr(net::NET_AdrToString(a)));
            both!("NET_CompareAdr", cref_NET_CompareAdr(ra(&a), ra(&b)), net::NET_CompareAdr(a, b));
            both!("NET_CompareBaseAdr", cref_NET_CompareBaseAdr(ra(&a), ra(&b)), net::NET_CompareBaseAdr(a, b));
            both!("NET_IsLocalAddress", cref_NET_IsLocalAddress(ra(&a)), net::NET_IsLocalAddress(a));
        }
    }

    #[test]
    fn string_to_adr(s in prop_oneof![
        prop::sample::select(vec!["localhost", "LOCALHOST", "1.2.3.4", "1.2.3.4:27960", "255.255.255.255", "255.255.255.255:1",
            "x", "1.2.3", "10.0.0.1:-5", ":", "1.2.3.4:99999", "", "0x7f.1", "1.2.3.4:", "1.2.3.4:12:13", "127.1:80x"]).prop_map(str::to_string),
        "[0-9.:x]{0,20}",
        (any::<[u8; 4]>(), any::<i32>()).prop_map(|(ip, port)| format!("{}.{}.{}.{}:{}", ip[0], ip[1], ip[2], ip[3], port)),
    ], junk in any::<[u8; 20]>()) {
        let _g = lock();
        let s = z(s.as_bytes());
        let mut c: RefNetadr = unsafe { std::mem::transmute(junk) };
        let mut r: netadr_t = unsafe { std::mem::transmute(junk) };
        unsafe {
            both!("NET_StringToAdr", cref_NET_StringToAdr(s.as_ptr() as *const c_char, &mut c), net::NET_StringToAdr(s.as_ptr() as *const c_char, &mut r));
        }
        same!("address", c, ra(&r));
    }
}

// ===========================================================================
// net_chan: channels

const MAX_MSGLEN: usize = 16384;
const NS_CLIENT: u32 = 0;
const NS_SERVER: u32 = 1;

#[derive(Debug, Clone)]
enum NOp {
    /// from the client (false) or server, the length, a seed for the data
    Transmit(bool, usize, u8),
    NextFragment(bool),
    /// to the client or server: which queued packet, and whether to keep
    /// it queued (a duplicate), with msg_t's maxsize
    Deliver(bool, usize, bool, c_int),
    Drop(bool, usize),
    OobPrint(bool, bool, usize, u8),
    OobData(bool, bool, usize, u8),
    Show(c_int, c_int),
}

fn msglen() -> impl Strategy<Value = usize> {
    prop_oneof![
        4 => 0usize..1400,
        2 => 1290usize..1310,
        1 => prop::sample::select(vec![1299usize, 1300, 1301, 2599, 2600, 2601, 3900, 16379, 16380, 16383, 16384]),
        1 => 1400usize..16385,
    ]
}

fn nop() -> impl Strategy<Value = NOp> {
    prop_oneof![
        4 => (any::<bool>(), msglen(), any::<u8>()).prop_map(|(s, l, d)| NOp::Transmit(s, l, d)),
        3 => any::<bool>().prop_map(NOp::NextFragment),
        8 => (any::<bool>(), prop_oneof![4 => Just(0usize), 1 => any::<usize>()], prop_oneof![5 => Just(false), 1 => Just(true)],
              prop_oneof![5 => Just(MAX_MSGLEN as c_int), 1 => Just(MAX_MSGLEN as c_int + 4), 1 => 1300 as c_int..9000])
            .prop_map(|(s, k, d, m)| NOp::Deliver(s, k, d, m)),
        1 => (any::<bool>(), any::<usize>()).prop_map(|(s, k)| NOp::Drop(s, k)),
        1 => (any::<bool>(), any::<bool>(), prop_oneof![0usize..1390, 1390usize..16000], any::<u8>()).prop_map(|(s, l, n, d)| NOp::OobPrint(s, l, n, d)),
        1 => (any::<bool>(), any::<bool>(), 0usize..3000, any::<u8>()).prop_map(|(s, l, n, d)| NOp::OobData(s, l, n, d)),
        1 => (0..2, 0..2).prop_map(|(a, b)| NOp::Show(a, b)),
    ]
}

fn data_for(len: usize, seed: u8) -> Vec<u8> {
    let mut x = seed as u32 | 0x100;
    (0..len)
        .map(|i| {
            if seed & 1 == 0 {
                // compressible: few symbols
                (i as u8 / 7) & 3
            } else {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            }
        })
        .collect()
}

/// One side's two channels, show cvars and packet queues.
struct NetSide {
    chans: [Box<netchan_t>; 2],
    queues: [Vec<Vec<u8>>; 2],
}

unsafe fn chan_bytes(c: &netchan_t) -> Vec<u8> {
    std::slice::from_raw_parts(c as *const netchan_t as *const u8, size_of::<netchan_t>()).to_vec()
}

/// What the client and server read of a channel.
fn chan_seen(c: &netchan_t) -> String {
    format!(
        "sock {} dropped {} remote {:?} qport {} in {} out {} unsent {}",
        c.sock, c.dropped, c.remoteAddress, c.qport, c.incomingSequence, c.outgoingSequence, c.unsentFragments
    )
}

unsafe fn loop_bytes(c_side: bool) -> Vec<u8> {
    if c_side {
        cref_loopbacks.to_vec()
    } else {
        std::slice::from_raw_parts(addr_of_mut!(net::loopbacks) as *const u8, size_of::<[net::loopback_t; 2]>()).to_vec()
    }
}

/// Moves every loopback packet for sock into the side's queue.
unsafe fn drain(c_side: bool, side: &mut NetSide, sock: u32) {
    let mut buf = vec![0u8; MAX_MSGLEN];
    loop {
        let mut m: msg_t = zeroed();
        m.data = buf.as_mut_ptr();
        m.maxsize = MAX_MSGLEN as c_int;
        let mut from: netadr_t = zeroed();
        let got = if c_side {
            cref_NET_GetLoopPacket(sock, &mut from as *mut netadr_t as *mut RefNetadr, &mut m as *mut msg_t as *mut c_void)
        } else {
            net::NET_GetLoopPacket(sock, &mut from, &mut m)
        };
        if got == 0 {
            break;
        }
        side.queues[sock as usize].push(buf[..m.cursize as usize].to_vec());
    }
}

static mut SHOW: [*mut cvar_t; 3] = [null_mut(); 3];

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn netchan(client_ip in any::<bool>(), qport in any::<u16>(), ops in proptest::collection::vec(nop(), 1..60)) {
        let _g = lock();
        unsafe {
            if SHOW[0].is_null() {
                SHOW = [cvar(0), cvar(0), cvar(0)];
            }
            (*SHOW[0]).integer = 0;
            (*SHOW[1]).integer = 0;
            (*SHOW[2]).integer = qport as i16 as c_int;
            cref_showpackets = SHOW[0] as *mut c_void;
            cref_showdrop = SHOW[1] as *mut c_void;
            cref_qport = SHOW[2] as *mut c_void;
            net::showpackets.set(CvarRef::from_ptr(SHOW[0]));
            net::showdrop.set(CvarRef::from_ptr(SHOW[1]));
            net::qport.set(CvarRef::from_ptr(SHOW[2]));
            std::ptr::write_bytes(addr_of_mut!(cref_loopbacks) as *mut u8, 0, size_of::<[net::loopback_t; 2]>());
            std::ptr::write_bytes(addr_of_mut!(net::loopbacks) as *mut u8, 0, size_of::<[net::loopback_t; 2]>());
            prop_assert_eq!(size_of::<[net::loopback_t; 2]>(), 44944);

            let loopback = netadr_t { type_: net::NA_LOOPBACK, ip: [0; 4], ipx: [0; 10], port: 0 };
            let ip = netadr_t { type_: net::NA_IP, ip: [10, 1, 2, 3], ipx: [0; 10], port: 0x386d };
            let mut c = NetSide { chans: [Box::new(zeroed()), Box::new(zeroed())], queues: [vec![], vec![]] };
            let mut r = NetSide { chans: [Box::new(zeroed()), Box::new(zeroed())], queues: [vec![], vec![]] };
            for (sock, remote) in [(NS_CLIENT, if client_ip { ip } else { loopback }), (NS_SERVER, loopback)] {
                cref_Netchan_Setup(sock, &mut *c.chans[sock as usize] as *mut netchan_t as *mut c_void, ra(&remote), qport as c_int);
                net::Netchan_Setup(sock, &mut *r.chans[sock as usize], remote, qport as c_int);
            }
            let _ = take_output();
            for (i, op) in ops.iter().enumerate() {
                let what = format!("op {i} {op:?}");
                let mut msgs: Option<(Vec<u8>, Vec<u8>, c_int)> = None;
                let _ = take_output();
                match op {
                    NOp::Transmit(from_server, len, seed) => {
                        let d = data_for(*len, *seed);
                        let s = *from_server as usize;
                        both!(&what,
                            cref_Netchan_Transmit(&mut *c.chans[s] as *mut netchan_t as *mut c_void, *len as c_int, d.as_ptr()),
                            net::Netchan_Transmit(&mut *r.chans[s], *len as c_int, d.as_ptr()));
                    }
                    NOp::NextFragment(from_server) => {
                        let s = *from_server as usize;
                        if r.chans[s].unsentFragments == 0 { continue; }
                        both!(&what,
                            cref_Netchan_TransmitNextFragment(&mut *c.chans[s] as *mut netchan_t as *mut c_void),
                            net::Netchan_TransmitNextFragment(&mut *r.chans[s]));
                    }
                    NOp::Deliver(to_server, k, keep, maxsize) => {
                        let s = *to_server as u32;
                        drain(true, &mut c, s);
                        drain(false, &mut r, s);
                        same!(format!("{what} queue"), &c.queues[s as usize], &r.queues[s as usize]);
                        let q = &r.queues[s as usize];
                        if q.is_empty() { continue; }
                        let k = k % q.len();
                        let pkt = q[k].clone();
                        // a packet longer than the message: the C copies
                        // it all (NET_GetLoopPacket's caller checks)
                        if pkt.len() > *maxsize as usize { continue; }
                        if !*keep {
                            c.queues[s as usize].remove(k);
                            r.queues[s as usize].remove(k);
                        }
                        let mut bc = vec![0xeeu8; MAX_MSGLEN + 8];
                        bc[..pkt.len()].copy_from_slice(&pkt);
                        let mut br = bc.clone();
                        let mut mc: msg_t = zeroed();
                        mc.data = bc.as_mut_ptr();
                        mc.maxsize = *maxsize;
                        mc.cursize = pkt.len() as c_int;
                        let mut mr = mc;
                        mr.data = br.as_mut_ptr();
                        let ret = both!(&what,
                            cref_Netchan_Process(&mut *c.chans[s as usize] as *mut netchan_t as *mut c_void, &mut mc as *mut msg_t as *mut c_void),
                            net::Netchan_Process(&mut *r.chans[s as usize], &mut mr));
                        same!(format!("{what} msg"), (mc.cursize, mc.readcount, mc.bit, mc.oob, mc.overflowed), (mr.cursize, mr.readcount, mr.bit, mr.oob, mr.overflowed));
                        // the C copies a reassembled message up to 4 bytes
                        // past maxsize, the port to maxsize: compare to it
                        let n = *maxsize as usize;
                        msgs = Some((bc[..n].to_vec(), br[..n].to_vec(), ret));
                    }
                    NOp::Drop(to_server, k) => {
                        let s = *to_server as usize;
                        drain(true, &mut c, s as u32);
                        drain(false, &mut r, s as u32);
                        if r.queues[s].is_empty() { continue; }
                        let k = k % r.queues[s].len();
                        c.queues[s].remove(k);
                        r.queues[s].remove(k);
                    }
                    NOp::OobPrint(from_server, to_ip, len, seed) => {
                        // to loopback, no more than a loopback message
                        // holds (the C copies past it)
                        let len = if *to_ip { *len } else { (*len).min(1395) };
                        let text: Vec<u8> = data_for(len, *seed).iter().map(|b| b % 94 + 33).collect();
                        let text = z(&text);
                        let to = if *to_ip { ip } else { loopback };
                        let sock = *from_server as u32;
                        both!(&what,
                            cref_NET_OutOfBandPrint(sock, ra(&to), c"%s".as_ptr(), text.as_ptr()),
                            qcommon::net_out_of_band_print!(sock, to, c"%s".as_ptr(), text.as_ptr()));
                    }
                    NOp::OobData(from_server, to_ip, len, seed) => {
                        // compressed, to loopback only what fits
                        let len = if *to_ip { *len } else { (*len).min(600) };
                        let mut d = data_for(len, *seed);
                        let mut d2 = d.clone();
                        let to = if *to_ip { ip } else { loopback };
                        let sock = *from_server as u32;
                        both!(&what,
                            cref_NET_OutOfBandData(sock, ra(&to), d.as_mut_ptr(), len as c_int),
                            net::NET_OutOfBandData(sock, to, d2.as_mut_ptr(), len as c_int));
                        same!("OOB data", d, d2);
                    }
                    NOp::Show(a, b) => {
                        (*SHOW[0]).integer = *a;
                        (*SHOW[1]).integer = *b;
                    }
                }
                if let Some((a, b, _)) = msgs {
                    same!(format!("{what} message"), a, b);
                }
                for s in 0..2 {
                    same!(format!("{what} chan {s} fields"), chan_seen(&c.chans[s]), chan_seen(&r.chans[s]));
                    if q3testkit::state::enabled() {
                        same!(format!("{what} chan {s}"), chan_bytes(&c.chans[s]), chan_bytes(&r.chans[s]));
                    }
                }
                if q3testkit::state::enabled() {
                    same!(format!("{what} loopbacks"), loop_bytes(true), loop_bytes(false));
                }
            }
            // the packets still in the loopbacks
            for s in [NS_CLIENT, NS_SERVER] {
                drain(true, &mut c, s);
                drain(false, &mut r, s);
                same!(format!("queue {s} at the end"), &c.queues[s as usize], &r.queues[s as usize]);
            }
        }
    }
}

// ===========================================================================
// vm.c: symbols

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    #[test]
    fn parse_hex(s in prop_oneof!["[0-9a-fA-F]{0,12}", "[0-9a-zA-Z_ -]{0,12}"], raw in proptest::collection::vec(1u8..=255, 0..12)) {
        let _g = lock();
        for t in [z(s.as_bytes()), z(&raw)] {
            unsafe { same!("ParseHex", cref_ParseHex(t.as_ptr() as *const c_char), vm::ParseHex(t.as_ptr() as *const c_char)); }
        }
    }
}

/// A symbol list built by hand, each symbol in its own buffer.
struct Syms {
    _bufs: Vec<Vec<u64>>,
}

unsafe fn build_symbols(list: &[(c_int, Vec<u8>)]) -> (Syms, *mut vmSymbol_s) {
    let mut bufs: Vec<Vec<u64>> = list
        .iter()
        .map(|(_, n)| vec![0u64; (size_of::<vmSymbol_s>() + n.len() + 8) / 8 + 1])
        .collect();
    let mut head: *mut vmSymbol_s = null_mut();
    for i in (0..list.len()).rev() {
        let s = bufs[i].as_mut_ptr() as *mut vmSymbol_s;
        (*s).next = head;
        (*s).symValue = list[i].0;
        (*s).profileCount = i as c_int;
        let name = (*s).symName.as_mut_ptr();
        for (j, &b) in list[i].1.iter().enumerate() {
            *name.add(j) = b as c_char;
        }
        *name.add(list[i].1.len()) = 0;
        head = s;
    }
    (Syms { _bufs: std::mem::take(&mut bufs) }, head)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, ..ProptestConfig::default() })]

    #[test]
    fn symbols(mut list in proptest::collection::vec((prop_oneof![-100 as c_int..2000, any::<c_int>()], "[a-zA-Z_]{1,12}".prop_map(|s| s.into_bytes())), 0..12),
               sorted in any::<bool>(), probes in proptest::collection::vec(prop_oneof![-100 as c_int..2100, any::<c_int>()], 1..20)) {
        let _g = lock();
        if sorted { list.sort_by_key(|e| e.0); }
        unsafe {
            let (_keep, head) = build_symbols(&list);
            let mut v: vm_t = zeroed();
            v.symbols = head;
            let vp = &mut v as *mut vm_t;
            let names: Vec<CString> = list.iter().map(|(_, n)| CString::new(n.clone()).unwrap()).collect();
            let mut r = vm::Vm::EMPTY;
            r.set_symbols(&list.iter().zip(&names).map(|((v, _), n)| (*v, n.as_c_str())).collect::<Vec<_>>());
            for &x in &probes {
                same!(format!("VM_ValueToSymbol {x}"), cstr(cref_VM_ValueToSymbol(vp as *mut c_void, x)), cstr(r.value_to_symbol(x)));
            }
        }
    }
}

// ===========================================================================
// vm.c: a generated .qvm

const OP_ENTER: u8 = 3;
const OP_LEAVE: u8 = 4;
const OP_CALL: u8 = 5;
const OP_CONST: u8 = 8;
const OP_LOCAL: u8 = 9;
const OP_LOAD4: u8 = 29;
const OP_STORE4: u8 = 32;
const OP_ARG: u8 = 33;
const BINOPS: [u8; 6] = [38, 39, 44, 46, 47, 48]; // ADD SUB MULI BAND BOR BXOR
const FRAME: i32 = 64;

#[derive(Debug, Clone)]
struct Stmt {
    kind: u8,
    addr: u32,
    addr2: u32,
    c: i32,
    k: u8,
    op: u8,
    syscall: u8,
    args: Vec<i32>,
}

fn stmt() -> impl Strategy<Value = Stmt> {
    (0u8..3, 0u32..0x4000, 0u32..0x4000, any::<i32>(), 0u8..12, 0u8..6, 0u8..8, proptest::collection::vec(any::<i32>(), 0..12))
        .prop_map(|(kind, addr, addr2, c, k, op, syscall, args)| Stmt { kind, addr: addr & !3, addr2: addr2 & !3, c, k, op, syscall, args })
}

struct Prog {
    code: Vec<u8>,
    ninstr: i32,
}

impl Prog {
    fn op(&mut self, o: u8) {
        self.code.push(o);
        self.ninstr += 1;
    }
    fn op4(&mut self, o: u8, v: i32) {
        self.op(o);
        self.code.extend_from_slice(&v.to_le_bytes());
    }
    fn op1(&mut self, o: u8, v: u8) {
        self.op(o);
        self.code.push(v);
    }
}

/// vmMain: the statements, then callnum (or an argument) op a constant.
fn assemble(stmts: &[Stmt], ret: &Stmt) -> Prog {
    let mut p = Prog { code: vec![], ninstr: 0 };
    p.op4(OP_ENTER, FRAME);
    for s in stmts {
        p.op4(OP_CONST, s.addr as i32);
        match s.kind {
            0 => {
                p.op4(OP_LOCAL, FRAME + 8 + 4 * s.k as i32);
                p.op(OP_LOAD4);
                p.op4(OP_CONST, s.c);
                p.op(BINOPS[s.op as usize]);
            }
            1 => {
                for (j, a) in s.args.iter().enumerate() {
                    p.op4(OP_CONST, *a);
                    p.op1(OP_ARG, 8 + 4 * j as u8);
                }
                p.op4(OP_CONST, -1 - s.syscall as i32);
                p.op(OP_CALL);
            }
            _ => {
                p.op4(OP_CONST, s.addr2 as i32);
                p.op(OP_LOAD4);
                p.op4(OP_LOCAL, FRAME + 8 + 4 * s.k as i32);
                p.op(OP_LOAD4);
                p.op(BINOPS[s.op as usize]);
            }
        }
        p.op(OP_STORE4);
    }
    p.op4(OP_LOCAL, FRAME + 8 + 4 * (ret.k % 4) as i32);
    p.op(OP_LOAD4);
    p.op4(OP_CONST, ret.c);
    p.op(BINOPS[ret.op as usize]);
    p.op4(OP_LEAVE, FRAME);
    p
}

fn qvm_file(p: &Prog, data: &[u8], lit: &[u8], total: i32) -> Vec<u8> {
    let hs = size_of::<vmHeader_t>() as i32;
    let h = vmHeader_t {
        vmMagic: 0x12721444,
        instructionCount: p.ninstr,
        codeOffset: hs,
        codeLength: p.code.len() as i32,
        dataOffset: hs + p.code.len() as i32,
        dataLength: data.len() as i32,
        litLength: lit.len() as i32,
        bssLength: total - data.len() as i32 - lit.len() as i32,
    };
    let mut out = vec![0u8; hs as usize];
    unsafe { std::ptr::write_unaligned(out.as_mut_ptr() as *mut vmHeader_t, h) };
    out.extend_from_slice(&p.code);
    out.extend_from_slice(data);
    out.extend_from_slice(lit);
    out
}

static mut SYSCALLS: Vec<(Vec<isize>, isize)> = Vec::new();

unsafe extern "C" fn syscall(args: *mut isize) -> isize {
    let a: Vec<isize> = (0..13).map(|i| *args.add(i)).collect();
    let ret = a.iter().fold(0x9e37_79b9isize, |h, &v| h.wrapping_mul(31).wrapping_add(v)) as i32 as isize;
    SYSCALLS.push((a, ret));
    ret
}

#[derive(Debug, Clone)]
struct Module {
    stmts: Vec<Stmt>,
    ret: Stmt,
    data: Vec<u8>,
    lit: Vec<u8>,
    total: i32,
    map: Option<Vec<(u8, i64, String)>>,
    map_tail: u8,
}

fn module() -> impl Strategy<Value = Module> {
    (
        proptest::collection::vec(stmt(), 0..20),
        stmt(),
        proptest::collection::vec(any::<[u8; 4]>(), 0..64).prop_map(|v| v.concat()),
        proptest::collection::vec(any::<u8>(), 0..40),
        prop::sample::select(vec![0x30000, 0x40000, 0x40001, 0x7ffff]),
        prop_oneof![
            1 => Just(None),
            3 => proptest::collection::vec((prop_oneof![5 => Just(0u8), 1 => 1u8..4], -5i64..200, "[a-zA-Z_][a-zA-Z_0-9]{0,10}"), 0..20).prop_map(Some),
        ],
        0u8..3,
    )
        .prop_map(|(stmts, ret, data, lit, total, map, map_tail)| Module { stmts, ret, data, lit, total, map, map_tail })
}

impl Module {
    fn files(&self) -> (Vec<u8>, Option<Vec<u8>>, i32) {
        let p = assemble(&self.stmts, &self.ret);
        let q = qvm_file(&p, &self.data, &self.lit, self.total);
        let map = self.map.as_ref().map(|m| {
            let mut t = String::new();
            for (seg, v, name) in m {
                t.push_str(&format!("{seg} {:08x} {name}\n", *v as i32 as u32));
            }
            match self.map_tail {
                1 => t.push_str("0 1f"),
                2 => t.push_str("0"),
                _ => {}
            }
            t.into_bytes()
        });
        (q, map, p.code.len() as i32)
    }
}

unsafe fn vm_state(v: *mut vm_t) -> String {
    let v = &*v;
    let mut syms = vec![];
    let mut s = v.symbols;
    while !s.is_null() {
        syms.push(format!("{}:{}:{}", (*s).symValue, (*s).profileCount, lossy(&cstr((*s).symName.as_ptr()))));
        s = (*s).next;
    }
    format!(
        "name {:?} programStack {} codeLength {} ipl {} dataMask {} stackBottom {} numSymbols {} compiled {} interp {} callLevel {} dll {} entry {} syms {:?}",
        lossy(&cstr(v.name.as_ptr())), v.programStack, v.codeLength, v.instructionPointersLength, v.dataMask, v.stackBottom,
        v.numSymbols, v.compiled, v.currentlyInterpreting, v.callLevel, !v.dllHandle.is_null(), v.entryPoint.is_some(), syms
    )
}

/// vm_state of the port's Vm.
unsafe fn vm_state_port(v: *mut vm::Vm) -> String {
    let v = &*v;
    let (ipl, mask) = match (v.prepared_code(), v.image()) {
        (Some((_, t)), Some(i)) => (t.len() as c_int * 4, i.len() as c_int - 1),
        _ => (0, 0),
    };
    let syms = v.symbols_state();
    format!(
        "name {:?} programStack {} codeLength {} ipl {} dataMask {} stackBottom {} numSymbols {} compiled {} interp {} callLevel {} dll {} entry {} syms {:?}",
        lossy(&cstr(v.name())), v.program_stack, v.code_length(), ipl, mask, v.stack_bottom,
        syms.len(), 0, v.currently_interpreting as c_int, v.call_level, v.is_native(), v.is_native(), syms
    )
}

/// The port's image, its first `n` bytes at most.
unsafe fn vm_image_port(v: *mut vm::Vm, n: usize) -> Vec<u8> {
    match (*v).image() {
        Some(i) => (&*i)[..i.len().min(n)].to_vec(),
        None => vec![],
    }
}

unsafe fn vm_code_port(v: *mut vm::Vm) -> (Vec<c_int>, Vec<c_int>) {
    match (*v).prepared_code() {
        Some((c, t)) => (c.to_vec(), t.to_vec()),
        None => (vec![], vec![]),
    }
}

/// The port's image base (NULL for none).
unsafe fn vm_base_port(v: *mut vm::Vm) -> *mut u8 {
    (*v).image().map_or(null_mut(), |i| i as *mut u8)
}

/// The module memory the programs load and store (statements' addresses
/// are below 0x4000) and the data segment, as the engine reads it.
unsafe fn vm_memory(v: *mut vm_t) -> Vec<u8> {
    let v = &*v;
    if v.dataBase.is_null() {
        return vec![];
    }
    std::slice::from_raw_parts(v.dataBase, (v.dataMask as usize + 1).min(0x4004)).to_vec()
}

unsafe fn vm_image(v: *mut vm_t) -> Vec<u8> {
    let v = &*v;
    if v.dataBase.is_null() {
        return vec![];
    }
    std::slice::from_raw_parts(v.dataBase, v.dataMask as usize + 1).to_vec()
}

unsafe fn vm_code(v: *mut vm_t) -> (Vec<c_int>, Vec<c_int>) {
    let v = &*v;
    if v.codeBase.is_null() {
        return (vec![], vec![]);
    }
    (
        std::slice::from_raw_parts(v.codeBase as *const c_int, v.codeLength as usize).to_vec(),
        std::slice::from_raw_parts(v.instructionPointers, (v.instructionPointersLength / 4) as usize).to_vec(),
    )
}

/// The C's interpreter takes its code from the reference shim's hunk, not
/// vm.c's: what VM_Create reports on the hunk is short by that block.
fn fix_loaded(out: &[u8], code_len: i32) -> String {
    let s = lossy(out);
    s.split('\n')
        .map(|l| {
            if let Some(i) = l.find(" loaded in ") {
                let rest = &l[i + 11..];
                if let Some(j) = rest.find(" bytes on the hunk") {
                    if let Ok(n) = rest[..j].parse::<i64>() {
                        return format!("{} loaded in {} bytes on the hunk", &l[..i], n + pad(code_len as i64 * 4, 32));
                    }
                }
            }
            l.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Debug, Clone)]
enum VOp {
    Create(usize, c_int),
    Call(usize, [i32; 13]),
    Restart(usize, bool),
    Free(usize),
    Info,
    Profile,
    Symbol(usize, i32),
    ArgPtr(usize, i32),
}

fn vop() -> impl Strategy<Value = VOp> {
    prop_oneof![
        2 => (0usize..3, 0 as c_int..3).prop_map(|(m, i)| VOp::Create(m, i)),
        4 => (0usize..3, any::<[i32; 13]>()).prop_map(|(m, a)| VOp::Call(m, a)),
        1 => (0usize..3, any::<bool>()).prop_map(|(m, c)| VOp::Restart(m, c)),
        1 => (0usize..3).prop_map(VOp::Free),
        1 => Just(VOp::Info),
        1 => Just(VOp::Profile),
        2 => (0usize..3, -10i32..300).prop_map(|(m, v)| VOp::Symbol(m, v)),
        1 => (0usize..3, any::<i32>()).prop_map(|(m, v)| VOp::ArgPtr(m, v)),
    ]
}

/// the image size VM_Create makes of total bytes of data
fn pow2(total: i32) -> i64 {
    let mut i = 0;
    while total as i64 > 1i64 << i {
        i += 1;
    }
    1 << i
}

const VM_NAMES: [&str; 3] = ["qvmone", "qvmtwo", "qvmmissing"];

proptest! {
    #![proptest_config(ProptestConfig { cases: 120, ..ProptestConfig::default() })]

    #[test]
    fn qvm(mods in [module(), module()], ops in proptest::collection::vec(vop(), 1..25)) {
        let _g = lock();
        unsafe {
            let root = common::root("common");
            let mut code_lens = [0i32; 3];
            for (i, m) in mods.iter().enumerate() {
                let (q, map, cl) = m.files();
                code_lens[i] = cl;
                common::put(&root, &format!("baseq3/vm/{}.qvm", VM_NAMES[i]), &q);
                let mp = root.join(format!("baseq3/vm/{}.map", VM_NAMES[i]));
                match map {
                    Some(t) => common::put(&root, &format!("baseq3/vm/{}.map", VM_NAMES[i]), &t),
                    None => { let _ = std::fs::remove_file(mp); }
                }
            }
            let _ = std::fs::remove_file(root.join("baseq3/vm/qvmmissing.qvm"));
            ref_shim_hunk_clear();
            both!("Hunk_Clear", cref_Hunk_Clear(), com::Hunk_Clear());
            let mut vms: [(*mut vm_t, *mut vm::Vm); 3] = [(null_mut(), null_mut()); 3];
            for (i, op) in ops.iter().enumerate() {
                let what = format!("op {i} {op:?}");
                let _ = take_output();
                match op {
                    VOp::Create(m, interp) => {
                        let name = z(VM_NAMES[*m].as_bytes());
                        // the hunk must hold it (else ERR_DROP); VM_Free
                        // gives nothing back
                        if *m < 2 && vms[*m].0.is_null() {
                            let need = pow2(mods[*m].total) + pad(code_lens[*m] as i64 * 8 + 32, 32) + 64 * 64 + 4096;
                            if need > cref_Hunk_MemoryRemaining().min(com::Hunk_MemoryRemaining()) as i64 { continue; }
                        }
                        // three is all vmTable has (a fourth is ERR_FATAL)
                        let c = cref_VM_Create(name.as_ptr() as *const c_char, Some(syscall), *interp) as *mut vm_t;
                        let oc = take_output();
                        let r = vm::VM_Create(name.as_ptr() as *const c_char, syscall, *interp as vm::vmInterpret_t);
                        let or = take_output();
                        same!(format!("{what} output"), fix_loaded(&oc, code_lens[*m]), lossy(&or));
                        same!(format!("{what} created"), c.is_null(), r.is_null());
                        if !c.is_null() {
                            vms[*m] = (c, r);
                        }
                    }
                    VOp::Call(m, a) => {
                        let (c, r) = vms[*m];
                        if c.is_null() { continue; }
                        SYSCALLS.clear();
                        let rc = cref_VM_Call(c as *mut c_void, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12]);
                        let lc = std::mem::take(&mut SYSCALLS);
                        let oc = take_output();
                        let rr = vm::vm_call(r, a[0], &a[1..]);
                        let lr = std::mem::take(&mut SYSCALLS);
                        let or = take_output();
                        same!(format!("{what} output"), lossy(&oc), lossy(&or));
                        same!(format!("{what} return"), rc, rr);
                        same!(format!("{what} syscalls"), lc, lr);
                        same!(format!("{what} currentVM/lastVM"),
                            (cref_currentVM == c as *mut c_void, cref_lastVM == c as *mut c_void),
                            (vm::currentVM == r, vm::lastVM == r));
                    }
                    VOp::Restart(m, change) => {
                        let (c, r) = vms[*m];
                        if c.is_null() { continue; }
                        if *change {
                            // the same sizes, other data
                            let mut md = mods[*m].clone();
                            for b in md.data.iter_mut().chain(md.lit.iter_mut()) { *b = b.wrapping_add(1); }
                            common::put(&root, &format!("baseq3/vm/{}.qvm", VM_NAMES[*m]), &md.files().0);
                        }
                        let rc = both!(&what, cref_VM_Restart(c as *mut c_void) as *mut vm_t == c, vm::VM_Restart(r) == r);
                        prop_assert!(rc);
                    }
                    VOp::Free(m) => {
                        let (c, r) = vms[*m];
                        if c.is_null() { continue; }
                        both!(&what, cref_VM_Free(c as *mut c_void), vm::VM_Free(r));
                        vms[*m] = (null_mut(), null_mut());
                        same!(format!("{what} currentVM/lastVM"), (cref_currentVM.is_null(), cref_lastVM.is_null()), (vm::currentVM.is_null(), vm::lastVM.is_null()));
                    }
                    VOp::Info => { both!(&what, cref_VM_VmInfo_f(), vm::VM_VmInfo_f()); }
                    VOp::Profile => {
                        // the C's lastVM and the port's are each side's own
                        both!(&what, cref_VM_VmProfile_f(), vm::VM_VmProfile_f());
                    }
                    VOp::Symbol(m, v) => {
                        let (c, r) = vms[*m];
                        if c.is_null() { continue; }
                        // values in the code's range, as offsets do
                        let x = if (*r).code_length() > 0 { v.rem_euclid((*r).code_length() + 10) - 5 } else { *v };
                        same!(format!("{what} VM_ValueToSymbol"), cstr(cref_VM_ValueToSymbol(c as *mut c_void, x)), cstr((*r).value_to_symbol(x)));
                    }
                    VOp::ArgPtr(m, v) => {
                        let (c, r) = vms[*m];
                        if c.is_null() { continue; }
                        let rel = |q: *mut c_void, base: *mut u8| if q.is_null() { None } else { Some(q as isize - base as isize) };
                        same!(format!("{what} VM_ExplicitArgPtr"),
                            rel(cref_VM_ExplicitArgPtr(c as *mut c_void, *v as isize), (*c).dataBase),
                            rel(vm::VM_ExplicitArgPtr(r, *v as isize), vm_base_port(r)));
                        let cc = cref_currentVM as *mut vm_t;
                        let rcur = vm::currentVM;
                        if !cc.is_null() && !rcur.is_null() {
                            same!(format!("{what} VM_ArgPtr"), rel(cref_VM_ArgPtr(*v as isize), (*cc).dataBase), rel(vm::VM_ArgPtr(*v as isize), vm_base_port(rcur)));
                        } else {
                            same!(format!("{what} VM_ArgPtr NULL"), cref_VM_ArgPtr(*v as isize).is_null(), vm::VM_ArgPtr(*v as isize).is_null());
                        }
                    }
                }
                for (m, &(c, r)) in vms.iter().enumerate() {
                    if c.is_null() { continue; }
                    same!(format!("{what} vm {m} memory"), vm_memory(c), vm_image_port(r, 0x4004));
                    if q3testkit::state::enabled() {
                        same!(format!("{what} vm {m} state"), vm_state(c), vm_state_port(r));
                        same!(format!("{what} vm {m} image"), vm_image(c), vm_image_port(r, usize::MAX));
                        same!(format!("{what} vm {m} code"), vm_code(c), vm_code_port(r));
                    }
                }
            }
            both!("Hunk_Clear", cref_Hunk_Clear(), com::Hunk_Clear());
        }
    }
}
