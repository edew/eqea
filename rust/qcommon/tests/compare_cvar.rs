//! cvar.rs against the original cvar.c (crate q3ref): the same sequence of
//! calls must return the same values, print the same console output and
//! leave every cvar_t a caller holds and every vmCvar_t the same; at the end
//! the same cvars must read back the same through the API and `cvarlist`.
//!
//! With `Q3H_STATE=1` (q3testkit::state) the whole table is compared after
//! every op as well: count, list head, hash chains, as indexes.


#[macro_use]
extern crate q3shared;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::mem::{size_of, zeroed};
use std::ptr::addr_of_mut;

use proptest::prelude::*;
use q3ref::*;
use qcommon::cvar::{self, *};
use qcommon::sys::{cvar_t, vmCvar_t};

/// Both cvar tables, the shims' output buffer and argv are global.
mod common;

static STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

const SLOTS: usize = 4;

#[derive(Debug, Clone)]
enum Op {
    Get(Vec<u8>, Vec<u8>, i32),
    Set2(Vec<u8>, Option<Vec<u8>>, bool),
    Set(Vec<u8>, Option<Vec<u8>>),
    SetLatched(Vec<u8>, Vec<u8>),
    SetValue(Vec<u8>, u32),
    Reset(Vec<u8>),
    SetCheatState,
    Command(Vec<Vec<u8>>),
    Toggle(Vec<Vec<u8>>),
    SetF(Vec<Vec<u8>>),
    SetU(Vec<Vec<u8>>),
    SetS(Vec<Vec<u8>>),
    SetA(Vec<Vec<u8>>),
    ResetF(Vec<Vec<u8>>),
    List(Vec<Vec<u8>>),
    Restart,
    Write(i32),
    Info(i32),
    InfoBig(i32),
    InfoBuffer(i32, i32),
    Register(usize, Vec<u8>, Vec<u8>, i32),
    Update(usize),
    Query(Vec<u8>, i32),
    Completion,
    Cheats(bool),
}

fn name() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        3 => prop::sample::select(vec![
            "sv_cheats", "name", "Name", "NAME", "r_mode", "cl_cdkey", "g_gametype",
            "bad;name", "q\\x", "say\"x", "", "x", "fs_game",
        ])
        .prop_map(|s| s.as_bytes().to_vec()),
        1 => proptest::collection::vec(prop_oneof![b'a'..=b'f', b'A'..=b'F', Just(b'_'), 0x80u8..=0xff], 1..6),
    ]
}

fn value() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        3 => prop::sample::select(vec![
            "", "0", "1", "-1", "3.5", "1e3", "abc", "  7x", "nan", "inf", "0x10", "2147483648",
            "a b", "x;y", "q\\w", "say \"hi\"", "^1red", "-0", "1.0000001",
        ])
        .prop_map(|s| s.as_bytes().to_vec()),
        2 => proptest::collection::vec(1u8..=255, 0..80),
        // long, so `set` can reach its 1022-character limit
        1 => proptest::collection::vec(1u8..=255, 300..520),
    ]
}

fn flags() -> impl Strategy<Value = i32> {
    prop_oneof![Just(0), 0i32..0x800, Just(128), Just(64), Just(32), Just(512), Just(512), Just(16)]
}

fn args() -> impl Strategy<Value = Vec<Vec<u8>>> {
    (name(), proptest::collection::vec(value(), 0..4)).prop_map(|(n, mut v)| {
        v.insert(0, n);
        v
    })
}

/// A command's argv as the engine gives it: tokens of one command line,
/// at most 1023 characters with the spaces between them (cvar.c's `set`
/// overflows its buffer on longer ones).
fn cmd_args() -> impl Strategy<Value = Vec<Vec<u8>>> {
    (Just(b"cmd".to_vec()), args()).prop_map(|(c, mut a)| {
        a.insert(0, c);
        let mut total = 0;
        a.retain(|s| {
            total += s.len() + 1;
            total <= 1023
        });
        a
    })
}

fn f32_value() -> impl Strategy<Value = u32> {
    prop_oneof![
        any::<u32>(),
        (-1000i32..1000).prop_map(|i| (i as f32).to_bits()),
        (-1000i32..1000).prop_map(|i| (i as f32 / 3.0).to_bits()),
        Just(f32::NAN.to_bits()),
        Just((-2147483648.0f32).to_bits()),
    ]
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (name(), value(), flags()).prop_map(|(n, v, f)| Op::Get(n, v, f)),
        3 => (name(), proptest::option::of(value()), any::<bool>()).prop_map(|(n, v, f)| Op::Set2(n, v, f)),
        2 => (name(), proptest::option::of(value())).prop_map(|(n, v)| Op::Set(n, v)),
        2 => (name(), value()).prop_map(|(n, v)| Op::SetLatched(n, v)),
        2 => (name(), f32_value()).prop_map(|(n, v)| Op::SetValue(n, v)),
        1 => name().prop_map(Op::Reset),
        1 => Just(Op::SetCheatState),
        2 => args().prop_map(Op::Command),
        1 => cmd_args().prop_map(Op::Toggle),
        2 => cmd_args().prop_map(Op::SetF),
        1 => cmd_args().prop_map(Op::SetU),
        1 => cmd_args().prop_map(Op::SetS),
        1 => cmd_args().prop_map(Op::SetA),
        1 => cmd_args().prop_map(Op::ResetF),
        1 => proptest::collection::vec(prop_oneof![Just(b"cvarlist".to_vec()), name()], 1..3).prop_map(Op::List),
        1 => Just(Op::Restart),
        1 => (0i32..4).prop_map(Op::Write),
        1 => (0i32..0x800).prop_map(Op::Info),
        1 => (0i32..0x800).prop_map(Op::InfoBig),
        1 => (0i32..0x800, 1i32..64).prop_map(|(b, s)| Op::InfoBuffer(b, s)),
        2 => (0..SLOTS, name(), value(), flags()).prop_map(|(s, n, v, f)| Op::Register(s, n, v, f)),
        2 => (0..SLOTS).prop_map(Op::Update),
        2 => (name(), 1i32..40).prop_map(|(n, s)| Op::Query(n, s)),
        1 => Just(Op::Completion),
        2 => any::<bool>().prop_map(Op::Cheats),
    ]
}

fn cs(v: &[u8]) -> CString {
    CString::new(v.iter().copied().filter(|&b| b != 0).collect::<Vec<u8>>()).unwrap()
}

fn take_output() -> Vec<u8> {
    let mut buf = vec![0 as c_char; 1 << 20];
    let n = unsafe { ref_shim_take_output(buf.as_mut_ptr(), buf.len() as c_int) };
    buf[..n as usize].iter().map(|&c| c as u8).collect()
}

fn set_args(a: &[Vec<u8>]) {
    let mut packed = Vec::new();
    for s in a {
        packed.extend(s.iter().copied().filter(|&b| b != 0));
        packed.push(0);
    }
    // each side reads its own cmd.c's argv
    unsafe {
        ref_cmd_set_args(packed.as_ptr() as *const c_char, packed.len() as c_int, a.len() as c_int);
        qcommon::cmd::set_args_for_tests(&packed, a.len());
    }
}

unsafe fn opt_str(p: *const c_char) -> Option<Vec<u8>> {
    (!p.is_null()).then(|| CStr::from_ptr(p).to_bytes().to_vec())
}

/// What a call gives back, in a form both sides can be compared on.
#[derive(Debug, PartialEq)]
enum Ret {
    None,
    /// which of the cvars returned so far (a new one is the next number)
    Handle(Option<usize>),
    Int(c_int),
    Str(Option<Vec<u8>>),
}

struct Side {
    /// the table, for the state comparison (and, on the C side, to keep
    /// out inputs where the C calls Com_Error)
    base: *mut cvar_t,
    /// the distinct cvar_t pointers the API has returned, in order
    held: Vec<*const cvar_t>,
}

impl Side {
    unsafe fn index(&self, p: *const c_void) -> Option<isize> {
        (!p.is_null()).then(|| (p as *const cvar_t).offset_from(self.base))
    }

    /// Which returned cvar p is: the same number for the same cvar_t on
    /// both sides when they return the same cvars.
    fn handle(&mut self, p: *const c_void) -> Option<usize> {
        let p = p as *const cvar_t;
        if p.is_null() {
            return None;
        }
        Some(self.held.iter().position(|&h| h == p).unwrap_or_else(|| {
            self.held.push(p);
            self.held.len() - 1
        }))
    }

    /// What a caller holding each returned cvar_t reads from it.
    unsafe fn held(&self) -> Vec<Snap> {
        self.held.iter().map(|&p| snap(&*p, None)).collect()
    }
}

/// A cvar_t's fields with strings as their contents (and, in the table
/// snapshot, the links as indexes).
#[derive(Debug, PartialEq)]
struct Snap {
    name: Option<Vec<u8>>,
    string: Option<Vec<u8>>,
    reset: Option<Vec<u8>>,
    latched: Option<Vec<u8>>,
    flags: c_int,
    modified: u32,
    count: c_int,
    value: u32,
    integer: c_int,
    next: Option<isize>,
    hash_next: Option<isize>,
}

unsafe fn snap(v: &cvar_t, links: Option<&Side>) -> Snap {
    // a cvar cleared by cvar_restart has a NULL name and freed strings
    let live = !v.name.is_null();
    Snap {
        name: opt_str(v.name),
        string: if live { opt_str(v.string) } else { None },
        reset: if live { opt_str(v.resetString) } else { None },
        latched: if live { opt_str(v.latchedString) } else { None },
        flags: v.flags,
        modified: v.modified,
        count: v.modificationCount,
        value: v.value.to_bits(),
        integer: v.integer,
        next: links.and_then(|s| s.index(v.next as *const c_void)),
        hash_next: links.and_then(|s| s.index(v.hashNext as *const c_void)),
    }
}

/// The whole table, links as indexes (state comparison only).
unsafe fn snapshot(side: &Side, n: c_int) -> Vec<Snap> {
    (0..n as usize).map(|i| snap(&*side.base.add(i), Some(side))).collect()
}

unsafe extern "C" fn completion_cb(name: *const c_char) {
    com_printf!(c"<%s>".as_ptr(), name);
}

struct Vms {
    c: Vec<vmCvar_t>,
    r: Vec<vmCvar_t>,
    registered: [bool; SLOTS],
}

/// Run one op on the C, then on the Rust; returns (C result and output,
/// Rust result and output).
unsafe fn run(op: &Op, c: &mut Side, r: &mut Side, vms: &mut Vms) -> ((Ret, Vec<u8>), (Ret, Vec<u8>)) {
    macro_rules! both {
        ($cexpr:expr, $rexpr:expr) => {{
            let a = $cexpr;
            let ao = take_output();
            let b = $rexpr;
            let bo = take_output();
            ((a, ao), (b, bo))
        }};
    }
    let nul = std::ptr::null();
    match op {
        Op::Get(n, v, f) => {
            let (n, v) = (cs(n), cs(v));
            both!(
                Ret::Handle(c.handle(ref_Cvar_Get(n.as_ptr(), v.as_ptr(), *f))),
                Ret::Handle(r.handle(Cvar_Get(n.as_ptr(), v.as_ptr(), *f) as *const c_void))
            )
        }
        Op::Set2(n, v, force) => {
            let n = cs(n);
            let v = v.as_ref().map(|v| cs(v));
            let vp = v.as_ref().map_or(nul, |v| v.as_ptr());
            both!(
                Ret::Handle(c.handle(ref_Cvar_Set2(n.as_ptr(), vp, *force as c_int))),
                Ret::Handle(r.handle(Cvar_Set2(n.as_ptr(), vp, *force as u32) as *const c_void))
            )
        }
        Op::Set(n, v) => {
            let n = cs(n);
            let v = v.as_ref().map(|v| cs(v));
            let vp = v.as_ref().map_or(nul, |v| v.as_ptr());
            both!(
                {
                    ref_Cvar_Set(n.as_ptr(), vp);
                    Ret::None
                },
                {
                    Cvar_Set(n.as_ptr(), vp);
                    Ret::None
                }
            )
        }
        Op::SetLatched(n, v) => {
            let (n, v) = (cs(n), cs(v));
            both!(
                {
                    ref_Cvar_SetLatched(n.as_ptr(), v.as_ptr());
                    Ret::None
                },
                {
                    Cvar_SetLatched(n.as_ptr(), v.as_ptr());
                    Ret::None
                }
            )
        }
        Op::SetValue(n, f) => {
            let n = cs(n);
            let f = f32::from_bits(*f);
            both!(
                {
                    ref_Cvar_SetValue(n.as_ptr(), f);
                    Ret::None
                },
                {
                    Cvar_SetValue(n.as_ptr(), f);
                    Ret::None
                }
            )
        }
        Op::Reset(n) => {
            let n = cs(n);
            both!(
                {
                    ref_Cvar_Reset(n.as_ptr());
                    Ret::None
                },
                {
                    Cvar_Reset(n.as_ptr());
                    Ret::None
                }
            )
        }
        Op::SetCheatState => both!(
            {
                ref_Cvar_SetCheatState();
                Ret::None
            },
            {
                Cvar_SetCheatState();
                Ret::None
            }
        ),
        Op::Command(a) => {
            set_args(a);
            both!(Ret::Int(ref_Cvar_Command()), Ret::Int(Cvar_Command() as c_int))
        }
        Op::Toggle(a) | Op::SetF(a) | Op::SetU(a) | Op::SetS(a) | Op::SetA(a) | Op::ResetF(a) | Op::List(a) => {
            set_args(a);
            let (cf, rf): (unsafe extern "C" fn(), unsafe extern "C" fn()) = match op {
                Op::Toggle(_) => (ref_Cvar_Toggle_f, Cvar_Toggle_f),
                Op::SetF(_) => (ref_Cvar_Set_f, Cvar_Set_f),
                Op::SetU(_) => (ref_Cvar_SetU_f, Cvar_SetU_f),
                Op::SetS(_) => (ref_Cvar_SetS_f, Cvar_SetS_f),
                Op::SetA(_) => (ref_Cvar_SetA_f, Cvar_SetA_f),
                Op::ResetF(_) => (ref_Cvar_Reset_f, Cvar_Reset_f),
                _ => (ref_Cvar_List_f, Cvar_List_f),
            };
            both!(
                {
                    cf();
                    Ret::None
                },
                {
                    rf();
                    Ret::None
                }
            )
        }
        Op::Restart => both!(
            {
                ref_Cvar_Restart_f();
                Ret::None
            },
            {
                Cvar_Restart_f();
                Ret::None
            }
        ),
        Op::Write(h) => {
            // into a file each side opens; what it wrote is the return
            let name = format!("w{h}.cfg");
            let n = cs(name.as_bytes());
            let path = common::root("cvar").join("baseq3").join(&name);
            let read = || Ret::Str(std::fs::read(&path).ok());
            both!(
                {
                    let f = ref_FS_FOpenFileWrite(n.as_ptr());
                    ref_Cvar_WriteVariables(f);
                    ref_FS_FCloseFile(f);
                    read()
                },
                {
                    let f = qcommon::files::FS_FOpenFileWrite(n.as_ptr());
                    Cvar_WriteVariables(f);
                    qcommon::files::FS_FCloseFile(f);
                    read()
                }
            )
        }
        Op::Info(b) => both!(Ret::Str(opt_str(ref_Cvar_InfoString(*b))), Ret::Str(opt_str(Cvar_InfoString(*b)))),
        Op::InfoBig(b) => both!(
            Ret::Str(opt_str(ref_Cvar_InfoString_Big(*b))),
            Ret::Str(opt_str(Cvar_InfoString_Big(*b)))
        ),
        Op::InfoBuffer(b, s) => {
            let mut x = vec![0 as c_char; *s as usize];
            let mut y = vec![0 as c_char; *s as usize];
            both!(
                {
                    ref_Cvar_InfoStringBuffer(*b, x.as_mut_ptr(), *s);
                    Ret::Str(opt_str(x.as_ptr()))
                },
                {
                    Cvar_InfoStringBuffer(*b, y.as_mut_ptr(), *s);
                    Ret::Str(opt_str(y.as_ptr()))
                }
            )
        }
        Op::Register(slot, n, v, f) => {
            // Cvar_Register updates the VM copy at once: a value of
            // MAX_CVAR_VALUE_STRING or more, current or latched, is a Com_Error
            let eff: &[u8] = if n.iter().any(|b| b"\\\";".contains(b)) { b"BADNAME" } else { n };
            let long = v.len() >= 256
                || snapshot(c, ref_cvar_numIndexes).iter().any(|x| {
                    x.name.as_deref().is_some_and(|m| m.eq_ignore_ascii_case(eff))
                        && (x.string.as_ref().is_some_and(|s| s.len() >= 256)
                            || x.latched.as_ref().is_some_and(|s| s.len() >= 256))
                });
            if long {
                return ((Ret::None, vec![]), (Ret::None, vec![]));
            }
            let (n, v) = (cs(n), cs(v));
            vms.registered[*slot] = true;
            let cvm = &mut vms.c[*slot] as *mut vmCvar_t as *mut c_void;
            let rvm = &mut vms.r[*slot] as *mut vmCvar_t;
            both!(
                {
                    ref_Cvar_Register(cvm, n.as_ptr(), v.as_ptr(), *f);
                    Ret::None
                },
                {
                    Cvar_Register(rvm, n.as_ptr(), v.as_ptr(), *f);
                    Ret::None
                }
            )
        }
        Op::Update(slot) => {
            // a handle into a cvar cleared by cvar_restart reads freed
            // memory in the C: skip those
            // a value of MAX_CVAR_VALUE_STRING or more is a Com_Error
            let h = vms.c[*slot].handle;
            if !vms.registered[*slot]
                || (*c.base.add(h as usize)).name.is_null()
                || CStr::from_ptr((*c.base.add(h as usize)).string).to_bytes().len() >= 256
            {
                return ((Ret::None, vec![]), (Ret::None, vec![]));
            }
            let cvm = &mut vms.c[*slot] as *mut vmCvar_t as *mut c_void;
            let rvm = &mut vms.r[*slot] as *mut vmCvar_t;
            both!(
                {
                    ref_Cvar_Update(cvm);
                    Ret::None
                },
                {
                    Cvar_Update(rvm);
                    Ret::None
                }
            )
        }
        Op::Query(n, size) => {
            let n = cs(n);
            let mut x = vec![0 as c_char; *size as usize];
            let mut y = vec![0 as c_char; *size as usize];
            let a = (
                ref_Cvar_VariableValue(n.as_ptr()).to_bits(),
                ref_Cvar_VariableIntegerValue(n.as_ptr()),
                opt_str(ref_Cvar_VariableString(n.as_ptr())),
                {
                    ref_Cvar_VariableStringBuffer(n.as_ptr(), x.as_mut_ptr(), *size);
                    opt_str(x.as_ptr())
                },
            );
            let ao = take_output();
            let b = (
                Cvar_VariableValue(n.as_ptr()).to_bits(),
                Cvar_VariableIntegerValue(n.as_ptr()),
                opt_str(Cvar_VariableString(n.as_ptr())),
                {
                    Cvar_VariableStringBuffer(n.as_ptr(), y.as_mut_ptr(), *size);
                    opt_str(y.as_ptr())
                },
            );
            let bo = take_output();
            let fmt = |t: (u32, c_int, Option<Vec<u8>>, Option<Vec<u8>>)| Ret::Str(Some(format!("{t:?}").into_bytes()));
            ((fmt(a), ao), (fmt(b), bo))
        }
        Op::Cheats(on) => {
            let v = if *on { c"1" } else { c"0" };
            both!(
                {
                    ref_Cvar_Set(c"sv_cheats".as_ptr(), v.as_ptr());
                    Ret::None
                },
                {
                    Cvar_Set(c"sv_cheats".as_ptr(), v.as_ptr());
                    Ret::None
                }
            )
        }
        Op::Completion => both!(
            {
                ref_Cvar_CommandCompletion(Some(completion_cb));
                Ret::None
            },
            {
                Cvar_CommandCompletion(Some(completion_cb));
                Ret::None
            }
        ),
    }
}

fn check(ops: &[Op]) -> Result<(), TestCaseError> {
    let _g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    // a crash in either side ends the process before proptest can report:
    // with CVAR_TRACE set, every case is written there first
    if let Ok(p) = std::env::var("CVAR_TRACE") {
        std::fs::write(p, format!("{ops:#?}")).unwrap();
    }
    let state = q3testkit::state::enabled();
    unsafe {
        common::fs_reset();
        ref_cvar_reset();
        ref_cmd_reset();
        cvar::reset_for_tests();
        qcommon::cmd::reset_for_tests();
        let mut c = Side { base: ref_cvar_indexes_base() as *mut cvar_t, held: Vec::new() };
        let mut r = Side {
            base: if state { addr_of_mut!(cvar_indexes) as *mut cvar_t } else { std::ptr::null_mut() },
            held: Vec::new(),
        };
        ref_Cvar_Init();
        Cvar_Init();
        common::fs_start("cvar", &[]);
        take_output();
        let mut vms = Vms { c: vec![zeroed(); SLOTS], r: vec![zeroed(); SLOTS], registered: [false; SLOTS] };
        let trace = std::env::var("CVAR_TRACE").is_ok();
        for (i, op) in ops.iter().enumerate() {
            if trace {
                eprintln!("op {i}");
            }
            let ((cr, co), (rr, ro)) = run(op, &mut c, &mut r, &mut vms);
            prop_assert_eq!(&cr, &rr, "op {} {:?}: return", i, op);
            prop_assert_eq!(String::from_utf8_lossy(&co), String::from_utf8_lossy(&ro), "op {} {:?}: output", i, op);
            // what the rest of the engine reads: the cvar_t pointers it
            // holds, cvar_modifiedFlags, the VMs' vmCvar_t copies
            prop_assert_eq!(c.held(), r.held(), "op {} {:?}: the cvars returned so far", i, op);
            prop_assert_eq!(ref_cvar_modified_flags(), cvar_modifiedFlags, "op {}: modified flags", i);
            for s in 0..SLOTS {
                let a = std::slice::from_raw_parts(&vms.c[s] as *const vmCvar_t as *const u8, size_of::<vmCvar_t>());
                let b = std::slice::from_raw_parts(&vms.r[s] as *const vmCvar_t as *const u8, size_of::<vmCvar_t>());
                prop_assert_eq!(a, b, "op {}: vmCvar {}", i, s);
            }
            if state {
                prop_assert_eq!(ref_cvar_numIndexes, cvar_numIndexes, "op {}: count", i);
                prop_assert_eq!(c.index(ref_cvar_list()), r.index(cvar_vars as *const c_void), "op {}: list head", i);
                let (cs_, rs) = (snapshot(&c, ref_cvar_numIndexes), snapshot(&r, cvar_numIndexes));
                prop_assert_eq!(cs_, rs, "op {} {:?}: table", i, op);
            }
        }
        // the table through the API: every name the ops used, then cvarlist
        // (each cvar's flags and value, and the count)
        let mut names: Vec<&[u8]> = ops.iter().filter_map(op_name).collect();
        names.extend([&b"sv_cheats"[..], b"BADNAME"]);
        for n in names {
            let (cq, rq) = run(&Op::Query(n.to_vec(), 1024), &mut c, &mut r, &mut vms);
            prop_assert_eq!(cq, rq, "read back {:?}", String::from_utf8_lossy(n));
        }
        let (cl, rl) = run(&Op::List(vec![b"cvarlist".to_vec()]), &mut c, &mut r, &mut vms);
        prop_assert_eq!(String::from_utf8_lossy(&cl.1), String::from_utf8_lossy(&rl.1), "cvarlist at the end");
    }
    Ok(())
}

/// The cvar an op names, if it names one.
fn op_name(op: &Op) -> Option<&[u8]> {
    match op {
        Op::Get(n, ..) | Op::Set2(n, ..) | Op::Set(n, _) | Op::SetLatched(n, _) | Op::SetValue(n, _) => Some(n),
        Op::Reset(n) | Op::Register(_, n, ..) | Op::Query(n, _) => Some(n),
        Op::Command(a) => a.first().map(|v| &v[..]),
        Op::Toggle(a) | Op::SetF(a) | Op::SetU(a) | Op::SetS(a) | Op::SetA(a) | Op::ResetF(a) => a.get(1).map(|v| &v[..]),
        _ => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn cvar_sequences(ops in proptest::collection::vec(op(), 1..60)) {
        check(&ops)?;
    }
}
