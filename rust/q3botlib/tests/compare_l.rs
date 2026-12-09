//! The botlib's l_*.c layer, port against the C (q3ref-botlib, `ref_*`):
//! CRC, libvars, memory, the log, the script tokenizer, the precompiler and
//! the structure reader/writer; on generated inputs and on the bot files of
//! pak0.pk3 (read at test time from $Q3H_PAKS or the Steam install; those
//! cases are skipped without it). Every print, allocation and file access
//! both make goes to one log (q3ref-botlib's import.c), compared too.

mod common;

use std::ffi::{c_char, c_int, c_long, c_ulong, c_ushort, c_void};
use std::ptr::null_mut;

use common::*;
use proptest::prelude::*;
use q3botlib::l_crc::*;
use q3botlib::l_libvar::*;
use q3botlib::l_log::{Log_Close, Log_FilePointer, Log_Flush, Log_Open, Log_Shutdown};
use q3botlib::l_memory::*;
use q3botlib::l_precomp::*;
use q3botlib::l_script::*;
use q3botlib::l_struct::*;
use q3botlib::types::*;
use q3ref_botlib as cref;

fn cfg(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

/// The first difference between the port's events and the C's.
fn same(what: &str, port: &[String], c: &[String]) {
    for (i, (p, r)) in port.iter().zip(c.iter()).enumerate() {
        assert_eq!(p, r, "{what}: event {i} differs (port left, C right)");
    }
    assert_eq!(port.len(), c.len(), "{what}: event count (port {}, C {})", port.len(), c.len());
}

// ---------------------------------------------------------------------------
// layouts: q3botlib::types against the C compiler's sizes

macro_rules! sizes {
    ($($t:ident),* $(,)?) => {
        &[$((stringify!($t), std::mem::size_of::<$t>())),*]
    };
}

#[test]
fn layouts() {
    let ours: &[(&str, usize)] = sizes!(
        aas_altroutegoal_t, aas_areainfo_t, aas_areasettings_t, aas_area_t, aas_bbox_t,
        aas_clientmove_t, aas_cluster_t, aas_edge_t, aas_entityinfo_t, aas_entity_t,
        aas_export_t, aas_face_t, aas_header_t, aas_link_t, aas_node_t, aas_plane_t,
        aas_portal_t, aas_predictroute_t, aas_reachabilityareas_t, aas_reachability_t,
        aas_reversedlink_t, aas_reversedreachability_t, aas_routingcache_t,
        aas_routingupdate_t, aas_settings_t, aas_stringindex_t, aas_t, aas_trace_t,
        ai_export_t, bot_avoidspot_t, bot_consolemessage_t, bot_entitystate_t, bot_goal_t,
        bot_initmove_t, bot_input_t, botlib_export_t, botlib_globals_t, botlib_import_t,
        bot_match_t, bot_matchvariable_t, bot_moveresult_t, bsp_entdata_t, bsp_link_t,
        bsp_surface_t, bsp_trace_t, cplane_t, define_t, ea_export_t, fielddef_t,
        fuzzyseperator_t, indent_t, libvar_t, pc_token_t, projectileinfo_t, punctuation_t,
        script_t, source_t, structdef_t, token_t, weight_t, weightconfig_t, weaponinfo_t,
    );
    let mut checked = 0;
    unsafe {
        let mut l = cref::bt_layout.as_ptr();
        while !(*l).name.is_null() {
            let name = from_c((*l).name);
            if let Some((_, size)) = ours.iter().find(|(n, _)| *n == name) {
                assert_eq!(*size, (*l).size, "sizeof {name}");
                checked += 1;
            } else {
                panic!("{name}: not in the test's list");
            }
            l = l.add(1);
        }
    }
    assert_eq!(checked, ours.len(), "types the C layout table lacks");
}

// ---------------------------------------------------------------------------
// l_crc.c

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn crc(data in prop::collection::vec(any::<u8>(), 0..300), start in any::<u16>(), len in -2i32..310) {
        let _g = lock();
        unsafe {
            let mut d1 = data.clone();
            let mut d2 = data.clone();
            let n = d1.len() as c_int;
            prop_assert_eq!(CRC_ProcessString(d1.as_mut_ptr(), n), cref::ref_CRC_ProcessString(d2.as_mut_ptr(), n));
            let len = len.min(n);
            // bytes from 0x80 index before the C's table (signed char): the
            // port reads entry 0 there, so only ASCII is compared
            let mut d1: Vec<u8> = data.iter().map(|b| b & 0x7f).collect();
            let mut d2 = d1.clone();
            let (mut a, mut b): (c_ushort, c_ushort) = (start, start);
            CRC_ContinueProcessString(&mut a, d1.as_mut_ptr() as *mut c_char, len);
            cref::ref_CRC_ContinueProcessString(&mut b, d2.as_mut_ptr() as *mut c_char, len);
            prop_assert_eq!(a, b);
            let (mut a, mut b): (c_ushort, c_ushort) = (0, 0);
            CRC_Init(&mut a);
            cref::ref_CRC_Init(&mut b);
            for &x in &data {
                CRC_ProcessByte(&mut a, x);
                cref::ref_CRC_ProcessByte(&mut b, x);
            }
            prop_assert_eq!(CRC_Value(a), cref::ref_CRC_Value(b));
        }
    }
}

// ---------------------------------------------------------------------------
// l_libvar.c

/// Strings for libvars. Not one that ends in a dot: the C reads past its
/// terminator (see l_libvar.rs), so its result depends on the allocator.
fn libvar_string() -> impl Strategy<Value = String> {
    libvar_string_any().prop_filter("trailing dot", |s| !s.ends_with('.'))
}

fn libvar_string_any() -> impl Strategy<Value = String> {
    prop_oneof![
        "-?[0-9]{0,6}(\\.[0-9]{0,6})?",
        "[0-9.]{0,8}",
        "[a-z0-9 .-]{0,8}",
        Just(String::new()),
        Just(".5".to_string()),
        Just("12.5.".to_string()),
        Just("1e5".to_string()),
    ]
}

/// The port's answer for a trailing dot: 0, as the C gives when the byte
/// after the string is the allocator's.
#[test]
fn libvar_trailing_dot() {
    unsafe {
        for s in [c".", c"12.", c"0."] {
            assert_eq!(LibVarStringValue(s.as_ptr() as _), 0.0);
        }
    }
}

#[derive(Debug, Clone)]
enum LvOp {
    Var(usize, String),
    Value(usize, String),
    Str(usize, String),
    Set(usize, String),
    Get(usize),
    GetString(usize),
    GetValue(usize),
    Changed(usize),
    NotModified(usize),
    StringValue(String),
}

fn lv_op() -> impl Strategy<Value = LvOp> {
    let n = 0usize..5;
    prop_oneof![
        (n.clone(), libvar_string()).prop_map(|(a, b)| LvOp::Var(a, b)),
        (n.clone(), libvar_string()).prop_map(|(a, b)| LvOp::Value(a, b)),
        (n.clone(), libvar_string()).prop_map(|(a, b)| LvOp::Str(a, b)),
        (n.clone(), libvar_string()).prop_map(|(a, b)| LvOp::Set(a, b)),
        n.clone().prop_map(LvOp::Get),
        n.clone().prop_map(LvOp::GetString),
        n.clone().prop_map(LvOp::GetValue),
        n.clone().prop_map(LvOp::Changed),
        n.prop_map(LvOp::NotModified),
        libvar_string().prop_map(LvOp::StringValue),
    ]
}

const LV_NAMES: [&str; 5] = ["log", "maxclients", "Log", "weapon", "x"];

unsafe fn libvar_desc(v: *mut libvar_t) -> String {
    if v.is_null() {
        return "null".into();
    }
    format!(
        "{} {:?} flags {} mod {} value {:08x}",
        from_c((*v).name),
        from_c((*v).string),
        (*v).flags,
        (*v).modified,
        (*v).value.to_bits()
    )
}

unsafe fn run_libvar(port: bool, ops: &[LvOp]) -> Vec<String> {
    let mut ev = Vec::new();
    for op in ops {
        let r = match op {
            LvOp::Var(i, s) => {
                let (n, s) = (cstr(LV_NAMES[*i]), cstr(s));
                let v = if port {
                    LibVar(n.as_ptr() as _, s.as_ptr() as _)
                } else {
                    cref::ref_LibVar(n.as_ptr() as _, s.as_ptr() as _) as *mut libvar_t
                };
                libvar_desc(v)
            }
            LvOp::Value(i, s) => {
                let (n, s) = (cstr(LV_NAMES[*i]), cstr(s));
                let v = if port {
                    LibVarValue(n.as_ptr() as _, s.as_ptr() as _)
                } else {
                    cref::ref_LibVarValue(n.as_ptr() as _, s.as_ptr() as _)
                };
                format!("{:08x}", v.to_bits())
            }
            LvOp::Str(i, s) => {
                let (n, s) = (cstr(LV_NAMES[*i]), cstr(s));
                from_c(if port {
                    LibVarString(n.as_ptr() as _, s.as_ptr() as _)
                } else {
                    cref::ref_LibVarString(n.as_ptr() as _, s.as_ptr() as _)
                })
            }
            LvOp::Set(i, s) => {
                let (n, s) = (cstr(LV_NAMES[*i]), cstr(s));
                if port {
                    LibVarSet(n.as_ptr() as _, s.as_ptr() as _)
                } else {
                    cref::ref_LibVarSet(n.as_ptr() as _, s.as_ptr() as _)
                }
                String::new()
            }
            LvOp::Get(i) => {
                let n = cstr(LV_NAMES[*i]);
                libvar_desc(if port {
                    LibVarGet(n.as_ptr() as _)
                } else {
                    cref::ref_LibVarGet(n.as_ptr() as _) as *mut libvar_t
                })
            }
            LvOp::GetString(i) => {
                let n = cstr(LV_NAMES[*i]);
                from_c(if port {
                    LibVarGetString(n.as_ptr() as _)
                } else {
                    cref::ref_LibVarGetString(n.as_ptr() as _)
                })
            }
            LvOp::GetValue(i) => {
                let n = cstr(LV_NAMES[*i]);
                let v = if port {
                    LibVarGetValue(n.as_ptr() as _)
                } else {
                    cref::ref_LibVarGetValue(n.as_ptr() as _)
                };
                format!("{:08x}", v.to_bits())
            }
            LvOp::Changed(i) => {
                let n = cstr(LV_NAMES[*i]);
                let v = if port {
                    LibVarChanged(n.as_ptr() as _)
                } else {
                    cref::ref_LibVarChanged(n.as_ptr() as _) as _
                };
                format!("{v}")
            }
            LvOp::NotModified(i) => {
                let n = cstr(LV_NAMES[*i]);
                if port {
                    LibVarSetNotModified(n.as_ptr() as _)
                } else {
                    cref::ref_LibVarSetNotModified(n.as_ptr() as _)
                }
                String::new()
            }
            LvOp::StringValue(s) => {
                let s = cstr(s);
                let v = if port {
                    LibVarStringValue(s.as_ptr() as _)
                } else {
                    cref::ref_LibVarStringValue(s.as_ptr() as _)
                };
                format!("{:08x}", v.to_bits())
            }
        };
        ev.push(format!("{op:?} -> {r}"));
        ev.push(take_output());
    }
    if port {
        LibVarDeAllocAll();
    } else {
        cref::ref_LibVarDeAllocAll();
    }
    ev.push(take_output());
    ev
}

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn libvar(ops in prop::collection::vec(lv_op(), 0..24)) {
        let _g = lock();
        unsafe {
            let live = cref::bt_live_blocks();
            cref::bt_log_allocs(1);
            let p = run_libvar(true, &ops);
            let c = run_libvar(false, &ops);
            cref::bt_log_allocs(0);
            same("libvar", &p, &c);
            prop_assert_eq!(cref::bt_live_blocks(), live);
        }
    }
}

// ---------------------------------------------------------------------------
// l_memory.c

unsafe fn run_memory(port: bool, ops: &[(u8, u16)]) -> Vec<String> {
    let mut ev = Vec::new();
    let mut live: Vec<*mut c_void> = Vec::new();
    for &(kind, size) in ops {
        let size = size as c_ulong;
        let p = match kind % 5 {
            0 => if port { GetMemory(size) } else { cref::ref_GetMemory(size) },
            1 => if port { GetClearedMemory(size) } else { cref::ref_GetClearedMemory(size) },
            2 => if port { GetHunkMemory(size) } else { cref::ref_GetHunkMemory(size) },
            3 => if port { GetClearedHunkMemory(size) } else { cref::ref_GetClearedHunkMemory(size) },
            _ => {
                if let Some(p) = live.pop() {
                    if port { FreeMemory(p) } else { cref::ref_FreeMemory(p) }
                }
                ev.push(format!("free -> {}", take_output()));
                continue;
            }
        };
        // the header (an id and the size) and the block's contents
        let h = std::slice::from_raw_parts((p as *const u8).sub(16), 16 + size as usize);
        ev.push(format!("{kind} {size} align {} {:02x?} {}", p as usize % 16, h, take_output()));
        if kind % 5 < 2 {
            live.push(p);
        }
    }
    for p in live {
        if port { FreeMemory(p) } else { cref::ref_FreeMemory(p) }
    }
    ev.push(format!("available {}", if port { AvailableMemory() } else { cref::ref_AvailableMemory() }));
    ev.push(take_output());
    ev
}

proptest! {
    #![proptest_config(cfg(128))]
    #[test]
    fn memory(ops in prop::collection::vec((any::<u8>(), 0u16..200), 0..30)) {
        let _g = lock();
        unsafe {
            let live = cref::bt_live_blocks();
            cref::bt_log_allocs(1);
            let p = run_memory(true, &ops);
            let c = run_memory(false, &ops);
            cref::bt_log_allocs(0);
            cref::bt_hunk_clear();
            same("memory", &p, &c);
            prop_assert_eq!(cref::bt_live_blocks(), live);
        }
    }
}

/// FreeMemory of a block not from GetMemory (the id does not match): the
/// C leaves it alone.
#[test]
fn memory_bad_free() {
    let _g = lock();
    unsafe {
        let mut b = [0x5au8; 64];
        FreeMemory(b.as_mut_ptr().add(32) as *mut c_void);
        let p = take_output();
        cref::ref_FreeMemory(b.as_mut_ptr().add(32) as *mut c_void);
        assert_eq!(p, take_output());
    }
}

// ---------------------------------------------------------------------------
// l_log.c

extern "C" {
    #[link_name = "Log_Write"]
    fn port_Log_Write(fmt: *const c_char, ...);
    #[link_name = "Log_WriteTimeStamped"]
    fn port_Log_WriteTimeStamped(fmt: *const c_char, ...);
    fn ref_Log_Open(filename: *mut c_char);
    fn ref_Log_Close();
    fn ref_Log_Shutdown();
    fn ref_Log_Write(fmt: *const c_char, ...);
    fn ref_Log_WriteTimeStamped(fmt: *const c_char, ...);
    fn ref_Log_FilePointer() -> *mut c_void;
    fn ref_Log_Flush();
}

unsafe fn run_log(port: bool, path: &std::path::Path) -> (String, Vec<u8>) {
    let cpath = cstr(path.to_str().unwrap());
    let cp = cpath.as_ptr() as *mut c_char;
    let log = c"log".as_ptr() as *mut c_char;
    let one = c"1".as_ptr() as *mut c_char;
    let empty = c"".as_ptr() as *mut c_char;
    let mut out = String::new();
    // "log" off: Log_Open does nothing
    if port { Log_Open(cp) } else { ref_Log_Open(cp) }
    let fp = if port { Log_FilePointer() } else { ref_Log_FilePointer() as _ };
    out += &format!("open with log off: {}\n", fp.is_null());
    if port { LibVarSet(log, one) } else { cref::ref_LibVarSet(log, one) }
    if port { Log_Open(empty) } else { ref_Log_Open(empty) }
    if port { Log_Open(cp) } else { ref_Log_Open(cp) }
    if port { Log_Open(cp) } else { ref_Log_Open(cp) }
    let fp = if port { Log_FilePointer() } else { ref_Log_FilePointer() as _ };
    out += &format!("open: {}\n", fp.is_null());
    for t in [0.0f32, 59.99, 3600.5, 12345.678, -1.5, 1e9] {
        q3botlib::be_interface::botlibglobals.time = t;
        *(std::ptr::addr_of_mut!(cref::ref_botlibglobals) as *mut botlib_globals_t) = q3botlib::be_interface::botlibglobals;
        if port {
            port_Log_Write(c"plain %d %s|".as_ptr(), 7, c"x".as_ptr());
            port_Log_WriteTimeStamped(c"stamped %s %f".as_ptr(), c"y".as_ptr(), 0.5f64);
        } else {
            ref_Log_Write(c"plain %d %s|".as_ptr(), 7, c"x".as_ptr());
            ref_Log_WriteTimeStamped(c"stamped %s %f".as_ptr(), c"y".as_ptr(), 0.5f64);
        }
    }
    if port { Log_Flush() } else { ref_Log_Flush() }
    if port { Log_Shutdown() } else { ref_Log_Shutdown() }
    if port { Log_Close() } else { ref_Log_Close() }
    if port { port_Log_Write(c"after close".as_ptr()) } else { ref_Log_Write(c"after close".as_ptr()) }
    if port { LibVarDeAllocAll() } else { cref::ref_LibVarDeAllocAll() }
    out += &take_output();
    let file = std::fs::read(path).unwrap();
    std::fs::remove_file(path).unwrap();
    (out.replace(path.to_str().unwrap(), "PATH"), file)
}

#[test]
fn log_file() {
    let _g = lock();
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("q3botlib-log");
    std::fs::create_dir_all(&dir).unwrap();
    unsafe {
        let p = run_log(true, &dir.join("port.log"));
        let c = run_log(false, &dir.join("c.log"));
        assert_eq!(p.0, c.0);
        assert_eq!(String::from_utf8_lossy(&p.1), String::from_utf8_lossy(&c.1));
        assert!(!p.1.is_empty());
        q3botlib::be_interface::botlibglobals.time = 0.0;
        *(std::ptr::addr_of_mut!(cref::ref_botlibglobals) as *mut botlib_globals_t) = q3botlib::be_interface::botlibglobals;
    }
}

// ---------------------------------------------------------------------------
// l_script.c

fn bstr(a: &[c_char]) -> String {
    let n = a.iter().position(|&c| c == 0).unwrap_or(a.len());
    let b: Vec<u8> = a[..n].iter().map(|&c| c as u8).collect();
    b.escape_ascii().to_string()
}

/// A token, with its white space as offsets into `base` (when given).
unsafe fn tok_desc(t: &token_t, base: Option<*const c_char>) -> String {
    let off = |p: *mut c_char| match base {
        Some(b) if !p.is_null() => p.offset_from(b),
        _ => -1,
    };
    format!(
        "{:?} t{} s{} i{} f{:02x?} ws{} ews{} l{} lc{}",
        bstr(&t.string),
        t.type_,
        t.subtype,
        t.intvalue,
        &t.floatvalue.0[..10],
        off(t.whitespace_p),
        off(t.endwhitespace_p),
        t.line,
        t.linescrossed
    )
}

/// Pieces of a script: everything l_script reads, well and badly formed.
fn piece() -> BoxedStrategy<Vec<u8>> {
    let s = |r: &'static str| r.prop_map(|s: String| s.into_bytes()).boxed();
    prop_oneof![
        4 => s("[A-Za-z_][A-Za-z0-9_]{0,8}"),
        3 => s("[0-9]{1,10}"),
        1 => s("[0-9]{18,22}"),
        2 => s("0[xX][0-9a-fA-F]{0,10}"),
        1 => s("0[xX][g-zG-Z]"),
        1 => s("0[0-9]{1,5}"),
        1 => s("0[bB][0-2]{0,10}"),
        2 => s("[0-9]{0,5}\\.[0-9]{0,6}"),
        1 => s("[0-9]{1,3}\\.[0-9]{1,3}[eE][+-]?[0-9]{1,2}"),
        1 => s("[0-9]{1,3}[lLuUfF.]{1,2}"),
        3 => s("\"([a-z ]|\\\\[ntvbfr\\\\'\"?a0]|\\\\x[0-9a-fA-F]{0,3}|\\\\[0-9]{1,3}|\\\\[g-z])*\"?"),
        1 => s("\"[a-z]{0,3}\n[a-z]{0,3}\""),
        2 => s("'([a-z]|\\\\[nt'x0]|\\\\x4[0-9]|\\\\[0-7]{1,3}|)'?"),
        4 => s("[-+*/%&|^~!<>=,;:?(){}\\[\\].\\\\#$@`]{1,3}"),
        1 => s("//[ -~]{0,10}\n"),
        1 => s("/\\*[ -~\n]{0,10}\\*/"),
        1 => s("/\\*[ a-z]{0,5}"),
        4 => s("[ \t\n\r]{1,3}"),
        1 => prop::collection::vec(any::<u8>(), 1..3).boxed(),
    ]
    .boxed()
}

fn script_text() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(piece(), 0..40).prop_map(|v| v.concat())
}

#[derive(Debug, Clone)]
enum SOp {
    Read,
    ExpectAny,
    ExpectType(c_int, c_int),
    ExpectString(&'static str),
    CheckString(&'static str),
    CheckType(c_int, c_int),
    SkipUntil(&'static str),
    Unread,
    SignedInt,
    SignedFloat,
    SkipTo(&'static str),
    Reset,
    Flags(c_int),
    NextWhite,
}

const WORDS: [&str; 10] = ["{", "}", "a", "1", "(", ",", "=", "-", "\"s\"", ""];

fn s_op() -> impl Strategy<Value = SOp> {
    let w = prop::sample::select(&WORDS[..]);
    let ty = 0..7;
    let sub = prop_oneof![Just(0), Just(TT_DECIMAL | TT_INTEGER), Just(TT_HEX), Just(TT_FLOAT), Just(TT_OCTAL), 0..60];
    prop_oneof![
        8 => Just(SOp::Read),
        2 => Just(SOp::ExpectAny),
        // a punctuation's subtype indexes the punctuation table (53 entries)
        1 => (ty.clone(), sub.clone()).prop_map(|(a, b)| SOp::ExpectType(a, if a == TT_PUNCTUATION { b % 53 } else { b })),
        1 => w.clone().prop_map(SOp::ExpectString),
        1 => w.clone().prop_map(SOp::CheckString),
        1 => (ty, sub).prop_map(|(a, b)| SOp::CheckType(a, b)),
        1 => w.clone().prop_map(SOp::SkipUntil),
        2 => Just(SOp::Unread),
        1 => Just(SOp::SignedInt),
        1 => Just(SOp::SignedFloat),
        1 => w.prop_map(SOp::SkipTo),
        1 => Just(SOp::Reset),
        1 => (0..0x80).prop_map(SOp::Flags),
        1 => Just(SOp::NextWhite),
    ]
}

/// PS_ExpectTokenType's "expected %s, found %s" for a punctuation passes a
/// struct to the first "%s" in the C (undefined): the struct goes on the
/// stack, so the first "%s" prints the token and the second whatever the
/// next argument register holds. Neither part is compared.
fn unexpected(out: &str) -> String {
    match (out.find("expected "), out.find(", found ")) {
        // the garbage may hold newlines: the message is the last thing the
        // operation prints, so everything after "expected " goes
        (Some(a), Some(b)) if a < b => format!("{}expected ?, found ?\n", &out[..a]),
        _ => out.to_string(),
    }
}

/// SCFL_PRIMITIVE reads an empty token at a ';' without moving on (in the
/// C too), so a loop of reads never ends there: with that flag possible,
/// the scripts have no ';'.
fn no_semicolons(text: &[u8], flags: c_int, ops: &[SOp]) -> Vec<u8> {
    if flags & SCFL_PRIMITIVE != 0 || ops.iter().any(|o| matches!(o, SOp::Flags(f) if f & SCFL_PRIMITIVE != 0)) {
        text.iter().map(|&b| if b == b';' { b',' } else { b }).collect()
    } else {
        text.to_vec()
    }
}

unsafe fn run_script(port: bool, text: &[u8], flags: c_int, ops: &[SOp]) -> Vec<String> {
    let text = &no_semicolons(text, flags, ops)[..];
    let name = c"gen.c".as_ptr() as *mut c_char;
    let script: *mut script_t = if port {
        LoadScriptMemory(text.as_ptr() as *mut c_char, text.len() as c_int, name)
    } else {
        cref::ref_LoadScriptMemory(text.as_ptr() as *mut c_char, text.len() as c_int, name) as _
    };
    let base = (*script).buffer as *const c_char;
    let mut ev = vec![take_output()];
    if port { SetScriptFlags(script, flags) } else { cref::ref_SetScriptFlags(script as _, flags) }
    let all_reads = ops.is_empty();
    let mut i = 0;
    loop {
        let op = if all_reads { SOp::Read } else if i < ops.len() { ops[i].clone() } else { break };
        i += 1;
        if std::env::var_os("BT_TRACE").is_some() {
            eprintln!("{} {op:?} on {:?} at {}", if port { "port" } else { "C" }, text.escape_ascii().to_string(), (*script).script_p.offset_from(base));
        }
        let mut t: token_t = std::mem::zeroed();
        let tp = &mut t as *mut token_t;
        let r: String = match &op {
            SOp::Read => format!("{}", if port { PS_ReadToken(script, tp) } else { cref::ref_PS_ReadToken(script as _, tp as _) }),
            SOp::ExpectAny => format!("{}", if port { PS_ExpectAnyToken(script, tp) } else { cref::ref_PS_ExpectAnyToken(script as _, tp as _) }),
            SOp::ExpectType(a, b) => format!("{}", if port { PS_ExpectTokenType(script, *a, *b, tp) } else { cref::ref_PS_ExpectTokenType(script as _, *a, *b, tp as _) }),
            SOp::CheckType(a, b) => format!("{}", if port { PS_CheckTokenType(script, *a, *b, tp) } else { cref::ref_PS_CheckTokenType(script as _, *a, *b, tp as _) }),
            SOp::ExpectString(w) | SOp::CheckString(w) | SOp::SkipUntil(w) | SOp::SkipTo(w) => {
                let c = cstr(w);
                let c = c.as_ptr() as *mut c_char;
                format!("{}", match (&op, port) {
                    (SOp::ExpectString(_), true) => PS_ExpectTokenString(script, c),
                    (SOp::ExpectString(_), false) => cref::ref_PS_ExpectTokenString(script as _, c),
                    (SOp::CheckString(_), true) => PS_CheckTokenString(script, c),
                    (SOp::CheckString(_), false) => cref::ref_PS_CheckTokenString(script as _, c),
                    (SOp::SkipUntil(_), true) => PS_SkipUntilString(script, c),
                    (SOp::SkipUntil(_), false) => cref::ref_PS_SkipUntilString(script as _, c),
                    (_, true) => ScriptSkipTo(script, c),
                    (_, false) => cref::ref_ScriptSkipTo(script as _, c),
                })
            }
            SOp::Unread => {
                if port { PS_UnreadLastToken(script) } else { cref::ref_PS_UnreadLastToken(script as _) }
                String::new()
            }
            SOp::SignedInt => format!("{}", if port { ReadSignedInt(script) } else { cref::ref_ReadSignedInt(script as _) as c_long }),
            SOp::SignedFloat => {
                let mut b = [0u8; 16];
                if port {
                    b = ReadSignedFloat(script).0;
                } else {
                    cref::bt_ref_ReadSignedFloat(script as _, b.as_mut_ptr());
                }
                format!("{:02x?}", &b[..10])
            }
            SOp::Reset => {
                if port { ResetScript(script) } else { cref::ref_ResetScript(script as _) }
                String::new()
            }
            SOp::Flags(f) => {
                if port { SetScriptFlags(script, *f) } else { cref::ref_SetScriptFlags(script as _, *f) }
                format!("{}", if port { GetScriptFlags(script) } else { cref::ref_GetScriptFlags(script as _) })
            }
            // the C reads past the buffer unless whitespace_p is before
            // endwhitespace_p (see l_script.rs)
            SOp::NextWhite if (*script).whitespace_p.is_null() || (*script).whitespace_p >= (*script).endwhitespace_p => "skipped".into(),
            SOp::NextWhite => format!("{}", if port { PS_NextWhiteSpaceChar(script) } else { cref::ref_PS_NextWhiteSpaceChar(script as _) }),
        };
        let mut out = take_output();
        if matches!(op, SOp::ExpectType(TT_PUNCTUATION, _)) {
            out = unexpected(&out);
        }
        let eos = if port { EndOfScript(script) } else { cref::ref_EndOfScript(script as _) };
        let lines = if port { NumLinesCrossed(script) } else { cref::ref_NumLinesCrossed(script as _) };
        ev.push(format!(
            "{op:?} -> {r} | {} | eos {eos} lines {lines} at {} line {} avail {} | {}",
            tok_desc(&t, Some(base)),
            (*script).script_p.offset_from(base),
            (*script).line,
            (*script).tokenavailable,
            out
        ));
        if all_reads && r == "0" {
            break;
        }
        assert!(i < 1_000_000, "runaway script");
    }
    if port { FreeScript(script) } else { cref::ref_FreeScript(script as _) }
    ev.push(take_output());
    ev
}

proptest! {
    #![proptest_config(cfg(384))]
    #[test]
    fn script_tokens(text in script_text(), flags in prop_oneof![Just(0), 0..0x80]) {
        let _g = lock();
        unsafe {
            let p = run_script(true, &text, flags, &[]);
            let c = run_script(false, &text, flags, &[]);
            same(&format!("script {:?}", text.escape_ascii().to_string()), &p, &c);
        }
    }

    #[test]
    fn script_ops(text in script_text(), flags in prop_oneof![Just(0), 0..0x80], ops in prop::collection::vec(s_op(), 1..40)) {
        let _g = lock();
        unsafe {
            let p = run_script(true, &text, flags, &ops);
            let c = run_script(false, &text, flags, &ops);
            same(&format!("script {:?}", text.escape_ascii().to_string()), &p, &c);
        }
    }
}

/// Tokens longer than MAX_TOKEN, numbers that overflow, a script that ends
/// in the middle of everything.
#[test]
fn script_edges() {
    let _g = lock();
    let mut cases: Vec<Vec<u8>> = vec![
        format!("{} x", "a".repeat(1100)).into_bytes(),
        format!("\"{}\" x", "b".repeat(1100)).into_bytes(),
        format!("{} x", "7".repeat(1100)).into_bytes(),
        format!("0x{} x", "f".repeat(1100)).into_bytes(),
        format!("{}.{} x", "1".repeat(600), "2".repeat(600)).into_bytes(),
        format!("\"{}\" x", "c".repeat(1023)).into_bytes(),
        format!("\"{}\" x", "c".repeat(1022)).into_bytes(),
        format!("{} x", "d".repeat(1023)).into_bytes(),
        b"18446744073709551615 18446744073709551616 99999999999999999999999".to_vec(),
        b"1.7976931348623157e308 1e4932 .5 5. 0.0000000000000000000000000001".to_vec(),
        b"\"abc".to_vec(),
        b"'a".to_vec(),
        b"'".to_vec(),
        b"\"".to_vec(),
        b"/*".to_vec(),
        b"0x".to_vec(),
        b"\"\\".to_vec(),
        b"\"\\x".to_vec(),
        b"\"a\"   \"b\" \n\n \"c\"".to_vec(),
        b"\xff\xfe abc \x80".to_vec(),
        b"a\0b c".to_vec(),
        Vec::new(),
    ];
    for flags in [0, 0x7f, SCFL_NOSTRINGWHITESPACES, SCFL_NOSTRINGESCAPECHARS, SCFL_PRIMITIVE, SCFL_NOBINARYNUMBERS, SCFL_NONUMBERVALUES, SCFL_NOERRORS | SCFL_NOWARNINGS] {
        for text in cases.iter_mut() {
            unsafe {
                let p = run_script(true, text, flags, &[]);
                let c = run_script(false, text, flags, &[]);
                same(&format!("script edge {:.60?} flags {flags}", text.escape_ascii().to_string()), &p, &c);
            }
        }
    }
}

/// The bot files of pak0, read by the tokenizer alone (LoadScriptFile,
/// through the import table's file system and the base folder).
#[test]
fn script_botfiles() {
    let _g = lock();
    unsafe {
        let Some(names) = load_botfiles() else {
            eprintln!("pak0.pk3 not found (set Q3H_PAKS); skipping the bot files");
            return;
        };
        let folder = c"botfiles".as_ptr() as *mut c_char;
        PS_SetBaseFolder(folder);
        cref::ref_PS_SetBaseFolder(folder);
        let mut tokens = 0;
        for name in &names {
            let rel = cstr(name.strip_prefix("botfiles/").unwrap());
            let mut evs = Vec::new();
            for port in [true, false] {
                let script: *mut script_t = if port { LoadScriptFile(rel.as_ptr()) } else { cref::ref_LoadScriptFile(rel.as_ptr()) as _ };
                let mut ev = vec![take_output()];
                assert!(!script.is_null(), "{name}");
                let base = (*script).buffer as *const c_char;
                loop {
                    let mut t: token_t = std::mem::zeroed();
                    let r = if port { PS_ReadToken(script, &mut t) } else { cref::ref_PS_ReadToken(script as _, &mut t as *mut _ as _) };
                    ev.push(format!("{r} {} {}", tok_desc(&t, Some(base)), take_output()));
                    if r == 0 {
                        break;
                    }
                }
                if port { FreeScript(script) } else { cref::ref_FreeScript(script as _) }
                ev.push(take_output());
                evs.push(ev);
            }
            tokens += evs[0].len();
            same(name, &evs[0], &evs[1]);
        }
        PS_SetBaseFolder(c"".as_ptr() as _);
        cref::ref_PS_SetBaseFolder(c"".as_ptr() as _);
        eprintln!("{} bot files, {tokens} tokens", names.len());
        assert!(tokens > 10000);
        // a file that is not there
        let none = c"nosuchfile.c".as_ptr();
        assert!(LoadScriptFile(none).is_null());
        let p = take_output();
        assert!(cref::ref_LoadScriptFile(none).is_null());
        assert_eq!(p, take_output());
        assert_eq!(cref::bt_open_handles(), 0);
    }
}

// ---------------------------------------------------------------------------
// l_precomp.c

/// The tokens of the source `load` gives, and the blocks it leaves allocated.
unsafe fn run_source(port: bool, load: impl FnOnce() -> *mut source_t, with_ops: Option<&[SOp]>) -> Vec<String> {
    let live = cref::bt_live_blocks();
    let source = load();
    let mut ev = vec![take_output()];
    if source.is_null() {
        return ev;
    }
    let mut i = 0;
    loop {
        let mut t: token_t = std::mem::zeroed();
        let tp = &mut t as *mut token_t;
        let op = match with_ops {
            None => SOp::Read,
            Some(ops) if i < ops.len() => ops[i].clone(),
            Some(_) => break,
        };
        i += 1;
        let r: String = match &op {
            SOp::Read | SOp::SignedInt | SOp::SignedFloat | SOp::Reset | SOp::Flags(_) | SOp::NextWhite => {
                format!("{}", if port { PC_ReadToken(source, tp) } else { cref::ref_PC_ReadToken(source as _, tp as _) })
            }
            SOp::ExpectAny => format!("{}", if port { PC_ExpectAnyToken(source, tp) } else { cref::ref_PC_ExpectAnyToken(source as _, tp as _) }),
            SOp::ExpectType(a, b) => format!("{}", if port { PC_ExpectTokenType(source, *a, *b, tp) } else { cref::ref_PC_ExpectTokenType(source as _, *a, *b, tp as _) }),
            SOp::CheckType(a, b) => format!("{}", if port { PC_CheckTokenType(source, *a, *b, tp) } else { cref::ref_PC_CheckTokenType(source as _, *a, *b, tp as _) }),
            SOp::ExpectString(w) | SOp::CheckString(w) | SOp::SkipUntil(w) | SOp::SkipTo(w) => {
                let c = cstr(w);
                let c = c.as_ptr() as *mut c_char;
                format!("{}", match (&op, port) {
                    (SOp::ExpectString(_), true) => PC_ExpectTokenString(source, c),
                    (SOp::ExpectString(_), false) => cref::ref_PC_ExpectTokenString(source as _, c),
                    (SOp::CheckString(_), true) => PC_CheckTokenString(source, c),
                    (SOp::CheckString(_), false) => cref::ref_PC_CheckTokenString(source as _, c),
                    (_, true) => PC_SkipUntilString(source, c),
                    (_, false) => cref::ref_PC_SkipUntilString(source as _, c),
                })
            }
            SOp::Unread => {
                if port { PC_UnreadLastToken(source) } else { cref::ref_PC_UnreadLastToken(source as _) }
                String::new()
            }
        };
        let mut out = take_output();
        if matches!(op, SOp::ExpectType(TT_PUNCTUATION, _)) {
            out = unexpected(&out);
        }
        ev.push(format!("{op:?} -> {r} | {} | {}", tok_desc(&t, None), out));
        if with_ops.is_none() && r == "0" {
            break;
        }
        assert!(i < 1_000_000, "runaway source");
    }
    if port { FreeSource(source) } else { cref::ref_FreeSource(source as _) }
    ev.push(take_output());
    ev.push(format!("blocks left {}", cref::bt_live_blocks() - live));
    ev
}

unsafe fn source_memory(port: bool, text: &[u8]) -> *mut source_t {
    let name = c"gen.c".as_ptr() as *mut c_char;
    if port {
        LoadSourceMemory(text.as_ptr() as *mut c_char, text.len() as c_int, name)
    } else {
        cref::ref_LoadSourceMemory(text.as_ptr() as *mut c_char, text.len() as c_int, name) as _
    }
}

fn expr() -> impl Strategy<Value = String> {
    let leaf = prop_oneof![
        (0i64..1000).prop_map(|n| n.to_string()),
        "[0-9]{1,2}\\.[0-9]{1,2}",
        Just("X".to_string()),
        Just("F2".to_string()),
        Just("defined(X)".to_string()),
        Just("defined Y".to_string()),
        Just("defined ( NOPE )".to_string()),
        Just("0x1f".to_string()),
        Just("017".to_string()),
        Just("NOPE".to_string()),
        Just("GLOBAL".to_string()),
        Just("'a'".to_string()),
        Just("\"s\"".to_string()),
        Just("__LINE__".to_string()),
    ];
    leaf.prop_recursive(3, 16, 3, |inner| {
        let bin = prop::sample::select(vec!["+", "-", "*", "/", "%", "&", "|", "^", "&&", "||", "<", ">", "<=", ">=", "==", "!=", "+ -", "- -", "* -", "/ -"]);
        prop_oneof![
            4 => (inner.clone(), bin, inner.clone()).prop_map(|(a, o, b)| format!("{a} {o} {b}")),
            1 => (inner.clone(), prop::sample::select(vec!["<<", ">>"]), 0..9).prop_map(|(a, o, b)| format!("({a}) {o} {b}")),
            1 => (prop::sample::select(vec!["-", "!", "~", "- -"]), inner.clone()).prop_map(|(o, a)| format!("{o}{a}")),
            2 => inner.clone().prop_map(|a| format!("({a})")),
            1 => (inner.clone(), inner.clone(), inner.clone()).prop_map(|(a, b, c)| format!("{a} ? {b} : {c}")),
            1 => (inner.clone(), inner).prop_map(|(a, b)| format!("{a} {b}")),
        ]
    })
}

fn pc_line() -> impl Strategy<Value = String> {
    let tok = prop_oneof![
        Just("F(1, 2)".to_string()),
        Just("F((1, 2), (3))".to_string()),
        Just("F(1)".to_string()),
        Just("F".to_string()),
        Just("CAT(x, y)".to_string()),
        Just("CAT(F, 2)".to_string()),
        Just("CAT(1, x)".to_string()),
        Just("CAT(+, =)".to_string()),
        Just("STR(hello \"world\" 1.5)".to_string()),
        Just("STR()".to_string()),
        Just("X".to_string()),
        Just("Y".to_string()),
        Just("GLOBAL".to_string()),
        Just("__LINE__".to_string()),
        Just("__FILE__".to_string()),
        Just("\"a\" \"b\"".to_string()),
        Just("\"a\"\n\"b\"".to_string()),
        Just("- 5".to_string()),
        Just("-5.5".to_string()),
        "[a-z]{1,4}",
        "[0-9]{1,4}",
        "[-+*/;,(){}]",
    ];
    prop_oneof![
        2 => (0i64..100).prop_map(|n| format!("#define X {n}")),
        1 => Just("#define Y".to_string()),
        1 => Just("#define F(a, b) a + b * F2".to_string()),
        1 => Just("#define F(a,a) a".to_string()),
        1 => Just("#define F2 7".to_string()),
        1 => Just("#define CAT(a, b) a##b".to_string()),
        1 => Just("#define STR(a) #a".to_string()),
        1 => Just("#define X".to_string()),
        1 => Just("#define".to_string()),
        1 => Just("#define 5".to_string()),
        1 => Just("#define G(a, b".to_string()),
        1 => Just("#define __LINE__ 3".to_string()),
        2 => prop::sample::select(vec!["#undef X", "#undef Y", "#undef F", "#undef NOPE", "#undef GLOBAL", "#undef"]).prop_map(String::from),
        3 => expr().prop_map(|e| format!("#if {e}")),
        2 => expr().prop_map(|e| format!("#elif {e}")),
        2 => Just("#else".to_string()),
        3 => Just("#endif".to_string()),
        1 => prop::sample::select(vec!["#ifdef X", "#ifndef X", "#ifdef GLOBAL", "#ifndef NOPE", "#ifdef", "#ifdef 5"]).prop_map(String::from),
        2 => expr().prop_map(|e| format!("#eval {e}")),
        2 => expr().prop_map(|e| format!("#evalfloat {e}")),
        2 => expr().prop_map(|e| format!("$evalint({e})")),
        2 => expr().prop_map(|e| format!("$evalfloat({e})")),
        1 => Just("$evalint".to_string()),
        1 => Just("$nothing".to_string()),
        1 => prop::sample::select(vec!["#include \"inc0.h\"", "#include \"inc1.h\"", "#include <inc1.h>", "#include \"missing.h\"", "#include", "#include 5", "#include <inc1"]).prop_map(String::from),
        1 => prop::sample::select(vec!["#error stop here", "#pragma once", "#line 5", "#foo", "#", "# 5"]).prop_map(String::from),
        8 => prop::collection::vec(tok, 1..5).prop_map(|v| v.join(" ")),
    ]
}

fn pc_program() -> impl Strategy<Value = String> {
    prop::collection::vec(pc_line(), 0..20).prop_map(|v| v.join("\n"))
}

unsafe fn pc_setup() {
    vfs_add("inc0.h", b"#define INC0 1\n#include \"inc1.h\"\ninc0token\n");
    vfs_add("inc1.h", b"#ifndef INC1\n#define INC1 2\n#endif\ninc1token INC1\n");
    let g = c"GLOBAL 5".as_ptr() as *mut c_char;
    PC_AddGlobalDefine(g);
    cref::ref_PC_AddGlobalDefine(g);
    take_output();
}

unsafe fn pc_teardown() {
    PC_RemoveAllGlobalDefines();
    cref::ref_PC_RemoveAllGlobalDefines();
    take_output();
}

proptest! {
    #![proptest_config(cfg(384))]
    #[test]
    fn precomp(text in pc_program()) {
        let _g = lock();
        unsafe {
            pc_setup();
            cref::bt_log_allocs(1);
            let p = run_source(true, || source_memory(true, text.as_bytes()), None);
            let c = run_source(false, || source_memory(false, text.as_bytes()), None);
            cref::bt_log_allocs(0);
            pc_teardown();
            same(&format!("precomp {text:?}"), &p, &c);
            prop_assert_eq!(cref::bt_open_handles(), 0);
        }
    }

    #[test]
    fn precomp_ops(text in pc_program(), ops in prop::collection::vec(s_op(), 1..30)) {
        let _g = lock();
        unsafe {
            pc_setup();
            let p = run_source(true, || source_memory(true, text.as_bytes()), Some(&ops));
            let c = run_source(false, || source_memory(false, text.as_bytes()), Some(&ops));
            pc_teardown();
            same(&format!("precomp {text:?}"), &p, &c);
        }
    }
}

/// Every pair of binary operators, in both orders, with small and large
/// operands, through $evalint, #eval and #evalfloat; stringizing, token
/// pasting and missing operands. The generated programs reach these too,
/// but rarely with every operand defined.
#[test]
fn precomp_fixed() {
    let _g = lock();
    let ops = ["*", "/", "%", "+", "-", "<<", ">>", "<", ">", "<=", ">=", "==", "!=", "&", "^", "|", "&&", "||"];
    // each its own source: an error stops the reading
    let mut texts = vec![
        "#define STR(a) #a\nSTR(hello \"world\" 1.5) STR(x) STR()\n".to_string(),
        "#define CAT(a, b) a##b\nCAT(x, y) CAT(x, 2) CAT(<, =)\n".to_string(),
        "$evalint(1 ? 2 : 3 + 4) $evalint(0 ? 2 : 3 * 4) $evalint(-(3 - 5) * ~1 + !0)\n".to_string(),
        // ++ and -- count as operators but take no value, leaving a binary
        // operator without its second one (NULL in the C, see l_precomp.rs;
        // the oracle's ub-patches/01)
        "$evalint(--821)\n".to_string(),
        "$evalint(1 - --2)\n".to_string(),
        "#eval ++7\n".to_string(),
        "#if 3 ++ 4\nyes\n#endif\n".to_string(),
    ];
    for (i, a) in ops.iter().enumerate() {
        for b in &ops {
            let (x, y, z) = if i % 2 == 0 { (7, 3, 2) } else { (700, 300, 501) };
            texts.push(format!("$evalint({x} {a} {y} {b} {z}) $evalint({z} {a} {x} {b} {y})\n"));
            texts.push(format!("$evalfloat({x}.5 {a} {y} {b} {z})\n"));
            texts.push(format!("#eval -{x} {a} {y} {b} {z}\n#evalfloat {y} {a} {z} {b} {x}.25\n"));
            texts.push(format!("#if {x} {a} {y} {b} {z}\nyes\n#else\nno\n#endif\n"));
        }
    }
    unsafe {
        pc_setup();
        for text in &texts {
            let p = run_source(true, || source_memory(true, text.as_bytes()), None);
            let c = run_source(false, || source_memory(false, text.as_bytes()), None);
            same(&format!("precomp {text:?}"), &p, &c);
        }
        pc_teardown();
    }
}

/// Every bot file of pak0 through the precompiler, as the botlib reads
/// them (base folder "botfiles", includes and all).
#[test]
fn precomp_botfiles() {
    let _g = lock();
    unsafe {
        let Some(names) = load_botfiles() else {
            eprintln!("pak0.pk3 not found (set Q3H_PAKS); skipping the bot files");
            return;
        };
        let folder = c"botfiles".as_ptr() as *mut c_char;
        PC_SetBaseFolder(folder);
        cref::ref_PC_SetBaseFolder(folder);
        let mut tokens = 0;
        for name in &names {
            let rel = cstr(name.strip_prefix("botfiles/").unwrap());
            cref::bt_log_allocs(1);
            let p = run_source(true, || LoadSourceFile(rel.as_ptr()), None);
            let c = run_source(false, || cref::ref_LoadSourceFile(rel.as_ptr()) as _, None);
            cref::bt_log_allocs(0);
            tokens += p.len();
            same(name, &p, &c);
        }
        eprintln!("{} bot files, {tokens} precompiled tokens", names.len());
        assert!(tokens > 10000);

        // the same through source handles, as the cgame and ui read menus
        for name in names.iter().take(40) {
            let rel = cstr(name.strip_prefix("botfiles/").unwrap());
            let mut evs = Vec::new();
            for port in [true, false] {
                let h = if port { PC_LoadSourceHandle(rel.as_ptr()) } else { cref::ref_PC_LoadSourceHandle(rel.as_ptr()) };
                let mut ev = vec![format!("handle {h} {}", take_output())];
                loop {
                    let mut t: pc_token_t = std::mem::zeroed();
                    let r = if port { PC_ReadTokenHandle(h, &mut t) } else { cref::ref_PC_ReadTokenHandle(h, &mut t as *mut _ as _) };
                    let mut file = [0 as c_char; 128];
                    let mut line = 0;
                    let r2 = if port {
                        PC_SourceFileAndLine(h, file.as_mut_ptr(), &mut line)
                    } else {
                        cref::ref_PC_SourceFileAndLine(h, file.as_mut_ptr(), &mut line)
                    };
                    ev.push(format!(
                        "{r} {:?} t{} s{} i{} f{:08x} | {r2} {} {line} | {}",
                        bstr(&t.string), t.type_, t.subtype, t.intvalue, t.floatvalue.to_bits(), bstr(&file), take_output()
                    ));
                    if r == 0 {
                        break;
                    }
                }
                let r = if port { PC_FreeSourceHandle(h) } else { cref::ref_PC_FreeSourceHandle(h) };
                let r2 = if port { PC_FreeSourceHandle(h) } else { cref::ref_PC_FreeSourceHandle(h) };
                ev.push(format!("free {r} {r2} {}", take_output()));
                evs.push(ev);
            }
            same(name, &evs[0], &evs[1]);
        }
        // bad handles, a missing file, open handles reported
        let mut evs = Vec::new();
        for port in [true, false] {
            let mut t: pc_token_t = std::mem::zeroed();
            let mut ev = Vec::new();
            for h in [-1, 0, 1, 63, 64, 1000] {
                let r = if port { PC_ReadTokenHandle(h, &mut t) } else { cref::ref_PC_ReadTokenHandle(h, &mut t as *mut _ as _) };
                let f = if port { PC_FreeSourceHandle(h) } else { cref::ref_PC_FreeSourceHandle(h) };
                ev.push(format!("{h}: {r} {f}"));
            }
            let missing = c"missing.c".as_ptr();
            ev.push(format!("{}", if port { PC_LoadSourceHandle(missing) } else { cref::ref_PC_LoadSourceHandle(missing) }));
            let rel = cstr(names[0].strip_prefix("botfiles/").unwrap());
            let h = if port { PC_LoadSourceHandle(rel.as_ptr()) } else { cref::ref_PC_LoadSourceHandle(rel.as_ptr()) };
            if port { PC_CheckOpenSourceHandles() } else { cref::ref_PC_CheckOpenSourceHandles() }
            if port { PC_FreeSourceHandle(h) } else { cref::ref_PC_FreeSourceHandle(h) };
            ev.push(format!("{h} {}", take_output()));
            evs.push(ev);
        }
        same("handles", &evs[0], &evs[1]);
        PC_SetBaseFolder(c"".as_ptr() as _);
        cref::ref_PC_SetBaseFolder(c"".as_ptr() as _);
    }
}

// ---------------------------------------------------------------------------
// l_struct.c

#[repr(C)]
#[derive(Clone, Copy)]
struct Sub {
    a: c_int,
    f: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Rec {
    c: c_char,
    uc: u8,
    i: c_int,
    ui: u32,
    f: f32,
    s: [c_char; 80],
    fa: [f32; 4],
    ia: [c_int; 3],
    sub: Sub,
    suba: [Sub; 2],
    bc: c_char,
    bf: f32,
    bi: c_int,
    sa: [c_char; 160],
    ca: [c_char; 3],
}

macro_rules! field {
    ($s:ty, $f:ident, $t:expr) => {
        field!($s, $f, $t, 0, 0.0, 0.0, null_mut())
    };
    ($s:ty, $f:ident, $t:expr, $n:expr, $min:expr, $max:expr, $sub:expr) => {
        fielddef_t {
            name: concat!(stringify!($f), "\0").as_ptr() as *mut c_char,
            offset: std::mem::offset_of!($s, $f) as c_int,
            type_: $t,
            maxarray: $n,
            floatmin: $min,
            floatmax: $max,
            substruct: $sub,
        }
    };
}

unsafe fn rec_def() -> *mut structdef_t {
    static mut SUB_FIELDS: [fielddef_t; 3] = unsafe { std::mem::zeroed() };
    static mut SUB_DEF: structdef_t = unsafe { std::mem::zeroed() };
    static mut REC_FIELDS: [fielddef_t; 16] = unsafe { std::mem::zeroed() };
    static mut REC_DEF: structdef_t = unsafe { std::mem::zeroed() };
    SUB_FIELDS = [field!(Sub, a, FT_INT), field!(Sub, f, FT_FLOAT), std::mem::zeroed()];
    SUB_DEF = structdef_t { size: std::mem::size_of::<Sub>() as c_int, fields: std::ptr::addr_of_mut!(SUB_FIELDS) as _ };
    let sub = std::ptr::addr_of_mut!(SUB_DEF);
    REC_FIELDS = [
        field!(Rec, c, FT_CHAR),
        field!(Rec, uc, FT_CHAR | FT_UNSIGNED),
        field!(Rec, i, FT_INT),
        field!(Rec, ui, FT_INT | FT_UNSIGNED),
        field!(Rec, f, FT_FLOAT),
        field!(Rec, s, FT_STRING),
        field!(Rec, fa, FT_FLOAT | FT_ARRAY, 4, 0.0, 0.0, null_mut()),
        field!(Rec, ia, FT_INT | FT_ARRAY, 3, 0.0, 0.0, null_mut()),
        field!(Rec, sub, FT_STRUCT, 0, 0.0, 0.0, sub),
        field!(Rec, suba, FT_STRUCT | FT_ARRAY, 2, 0.0, 0.0, sub),
        field!(Rec, bc, FT_CHAR | FT_BOUNDED, 0, -10.5, 20.7, null_mut()),
        field!(Rec, bf, FT_FLOAT | FT_BOUNDED, 0, 0.0, 1.0, null_mut()),
        field!(Rec, bi, FT_INT | FT_BOUNDED | FT_UNSIGNED, 0, 5.0, 1e6, null_mut()),
        field!(Rec, sa, FT_STRING | FT_ARRAY, 2, 0.0, 0.0, null_mut()),
        field!(Rec, ca, FT_CHAR | FT_ARRAY, 3, 0.0, 0.0, null_mut()),
        std::mem::zeroed(),
    ];
    REC_DEF = structdef_t { size: std::mem::size_of::<Rec>() as c_int, fields: std::ptr::addr_of_mut!(REC_FIELDS) as _ };
    std::ptr::addr_of_mut!(REC_DEF)
}

fn st_value() -> BoxedStrategy<String> {
    let leaf = prop_oneof![
        "-?[0-9]{1,7}",
        "-?[0-9]{1,3}\\.[0-9]{1,3}",
        "'[a-z0-9]'",
        "\"[a-z ]{0,90}\"",
        Just("0x7fffffff".to_string()),
        Just("- -1".to_string()),
        Just("+".to_string()),
        Just("name".to_string()),
        Just("-name".to_string()),
    ];
    prop_oneof![
        4 => leaf.clone(),
        1 => prop::collection::vec(leaf.clone(), 0..6).prop_map(|v| format!("{{ {} }}", v.join(", "))),
        1 => prop::collection::vec(leaf.clone(), 0..4).prop_map(|v| format!("{{ {} }}", v.join(" "))),
        1 => (leaf.clone(), leaf).prop_map(|(a, b)| format!("{{ a {a} f {b} }}")),
        1 => Just("{ { a 1 f 2 }, { f 3.5 } }".to_string()),
        1 => Just("{ { a 1 }, { a 2 }, { a 3 } }".to_string()),
    ]
    .boxed()
}

fn st_text() -> impl Strategy<Value = String> {
    let field = prop::sample::select(vec!["c", "uc", "i", "ui", "f", "s", "fa", "ia", "sub", "suba", "bc", "bf", "bi", "sa", "ca", "bogus"]);
    (prop::collection::vec((field, st_value()), 0..10), any::<bool>(), any::<bool>()).prop_map(|(v, open, close)| {
        let body: Vec<String> = v.into_iter().map(|(f, x)| format!("{f} {x}")).collect();
        format!("{}{}{}", if open { "{ " } else { "" }, body.join("\n"), if close { " }" } else { "" })
    })
}

extern "C" {
    fn tmpfile() -> *mut c_void;
    fn rewind(f: *mut c_void);
    fn fread(p: *mut c_void, size: usize, n: usize, f: *mut c_void) -> usize;
    fn fclose(f: *mut c_void) -> c_int;
}

unsafe fn run_struct(port: bool, text: &str) -> Vec<String> {
    let def = rec_def();
    let mut rec: Rec = std::mem::zeroed();
    std::ptr::write_bytes(&mut rec as *mut Rec as *mut u8, 0x41, std::mem::size_of::<Rec>());
    let source = source_memory(port, text.as_bytes());
    let mut ev = vec![take_output()];
    let recp = &mut rec as *mut Rec as *mut c_char;
    let r = if port { ReadStructure(source, def, recp) } else { cref::ref_ReadStructure(source as _, def as _, recp) };
    let bytes = std::slice::from_raw_parts(recp as *const u8, std::mem::size_of::<Rec>());
    ev.push(format!("read {r} {:02x?} {}", bytes, take_output()));
    if port { FreeSource(source) } else { cref::ref_FreeSource(source as _) }
    // and written back
    *recp.add(std::mem::offset_of!(Rec, s) + 79) = 0;
    *recp.add(std::mem::offset_of!(Rec, sa) + 79) = 0;
    *recp.add(std::mem::offset_of!(Rec, sa) + 159) = 0;
    let f = tmpfile();
    assert!(!f.is_null());
    let w = if port { WriteStructure(f as _, def, recp) } else { cref::ref_WriteStructure(f, def as _, recp) };
    rewind(f);
    let mut buf = vec![0u8; 1 << 16];
    let n = fread(buf.as_mut_ptr() as _, 1, buf.len(), f);
    fclose(f);
    ev.push(format!("write {w} {}", String::from_utf8_lossy(&buf[..n])));
    ev.push(take_output());
    ev
}

proptest! {
    #![proptest_config(cfg(384))]
    #[test]
    fn structure(text in st_text()) {
        let _g = lock();
        unsafe {
            let p = run_struct(true, &text);
            let c = run_struct(false, &text);
            same(&format!("struct {text:?}"), &p, &c);
        }
    }
}

#[test]
fn structure_fixed() {
    let _g = lock();
    let cases = [
        "{ c 'x' uc 255 i -32768 ui 65535 f 1.5 s \"hello\" fa { 1, 2.5, -3 } ia { 1, 2, 3 } sub { a 4 f 5 } suba { { a 1 }, { f 2 } } bc 20 bf 0.5 bi 1000 sa { \"a\", \"b\" } ca { 'a', 1, -1 } }",
        "{ uc -1 }",
        "{ uc 256 }",
        "{ c 128 }",
        "{ c -129 }",
        "{ i 32768 }",
        "{ ui 65536 }",
        "{ bc 21 }",
        "{ bc -11 }",
        "{ bc -10 }",
        "{ bf 1.5 }",
        "{ bf 2 }",
        "{ bi 4 }",
        "{ i 1.5 }",
        "{ f -name }",
        "{ s name }",
        "{ fa { 1, 2, 3, 4, 5 } }",
        "{ fa { 1 2 } }",
        "{ fa { } }",
        "{ sub { bogus 1 } }",
        "{ sub 5 }",
        "{ c 'ab' }",
        "",
        "{",
        "}",
    ];
    for text in cases {
        unsafe {
            let p = run_struct(true, text);
            let c = run_struct(false, text);
            same(&format!("struct {text:?}"), &p, &c);
        }
    }
}

