//! cmd.rs against the original cmd.c (crate q3ref). Each side has its own
//! command buffer, command table and cvars (the C reference's cmd.c calls
//! the C reference's cvar.c); the same calls must leave the same argv and
//! print the same output, and what is left in the buffer must run the same
//! (a few Cbuf_Executes at the end of each sequence).
//!
//! With `Q3H_STATE=1` (q3testkit::state) the command buffer's bytes and
//! cmd_wait are compared after every op as well.


#[macro_use]
extern crate q3shared;
use std::ffi::{c_char, c_int, CStr, CString};
use std::ptr::addr_of;

use proptest::prelude::*;
use q3ref::*;
use qcommon::cmd::{self, *};
use qcommon::cvar;

mod common;

static STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

const EXEC_NOW: c_int = 0;

/// Cbuf_Executes at the end of a sequence: past the waits the ops leave
/// (at most "wait 2" a few times over)
const DRAIN: usize = 8;

#[derive(Debug, Clone)]
enum Op {
    AddText(Vec<u8>),
    InsertText(Vec<u8>),
    ExecText(c_int, Vec<u8>),
    Execute,
    ExecString(Vec<u8>),
    Tokenize(Vec<u8>),
    AddCommand(Vec<u8>, Option<usize>),
    RemoveCommand(Vec<u8>),
    Completion,
    Running(bool, bool),
    Args(c_int, c_int),
    Vstr,
}

fn piece() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        6 => prop::sample::select(vec![
            "echo", "set", "seta", "sets", "setu", "reset", "toggle", "cvarlist", "cmdlist",
            "wait", "wait 2", "x", "y", "fa", "sv_cheats", "1", "0", "hello", "cb0", "cb1",
            "cb2", "CB0", "say", "exec a", "exec nested", "exec wait", "exec quotes",
            // "exec;", not "exec": a quote after it makes `exec ""`, where
            // COM_DefaultExtension scans below the empty name (undefined)
            // and FS_ReadFile("") is a fatal error
            "exec long", "exec missing", "exec;", "cvar_restart",
        ])
        .prop_map(|s| s.as_bytes().to_vec()),
        6 => prop::sample::select(vec![" ", " ", ";", "\n", "\"", "\t", "\r", "//", "/*", "*/", "/"])
            .prop_map(|s| s.as_bytes().to_vec()),
        1 => prop::sample::select(vec![vec![0x80u8], vec![0xc3, 0xa9], vec![0xff], vec![0x1f]]),
        1 => proptest::collection::vec(1u8..=255, 1..20),
    ]
}

fn text(max_pieces: usize) -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(piece(), 0..max_pieces).prop_map(|p| p.concat())
}

/// A command line as the engine runs one: at most 1023 characters (longer
/// ones overflow cvar.c's `set`; Cbuf_Execute never passes them).
fn line() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        4 => text(30),
        1 => (text(6), proptest::collection::vec(prop_oneof![Just(b'x'), Just(b' ')], 900..1100))
            .prop_map(|(a, b)| [a, b].concat()),
    ]
    .prop_map(|mut v| {
        v.truncate(1023);
        v
    })
}

fn op() -> impl Strategy<Value = Op> {
    // not "wait" or "inserted_cmd": a callback inserts those, and one bound
    // to them would run forever
    let name = prop::sample::select(vec!["cb0", "cb1", "cb2", "CB0", "echo", "x", ""])
        .prop_map(|s| s.as_bytes().to_vec());
    prop_oneof![
        3 => text(30).prop_map(Op::AddText),
        2 => text(30).prop_map(Op::InsertText),
        1 => proptest::collection::vec(prop_oneof![Just(b'x'), Just(b';')], 5000..9000).prop_map(Op::AddText),
        2 => (1 as c_int..3, text(20)).prop_map(|(w, t)| Op::ExecText(w, t)),
        1 => line().prop_map(|t| Op::ExecText(EXEC_NOW, t)),
        3 => Just(Op::Execute),
        3 => line().prop_map(Op::ExecString),
        2 => prop_oneof![
            4 => text(40),
            1 => proptest::collection::vec(prop_oneof![Just(b'y'), Just(b' '), Just(b'"')], 1000..8192),
        ]
        .prop_map(Op::Tokenize),
        2 => (name.clone(), proptest::option::of(0usize..3)).prop_map(|(n, c)| Op::AddCommand(n, c)),
        1 => name.prop_map(Op::RemoveCommand),
        1 => Just(Op::Completion),
        1 => (any::<bool>(), any::<bool>()).prop_map(|(c, s)| Op::Running(c, s)),
        2 => (-2 as c_int..6, 1 as c_int..40).prop_map(|(a, s)| Op::Args(a, s)),
        1 => Just(Op::Vstr),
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

unsafe fn s(p: *const c_char) -> Vec<u8> {
    CStr::from_ptr(p).to_bytes().to_vec()
}

/// Registered commands print their argv; cb1 also inserts a command and
/// cb2 a wait.
unsafe fn report(tag: &CStr, argc: c_int, argv: unsafe extern "C" fn(c_int) -> *mut c_char) {
    com_printf!(c"[%s".as_ptr(), tag.as_ptr());
    for i in 0..argc {
        com_printf!(c" <%s>".as_ptr(), argv(i));
    }
    com_printf!(c"]\n".as_ptr());
}

unsafe extern "C" fn c_cb0() {
    report(c"cb0", ref_Cmd_Argc(), ref_Cmd_Argv);
}
unsafe extern "C" fn c_cb1() {
    report(c"cb1", ref_Cmd_Argc(), ref_Cmd_Argv);
    ref_Cbuf_InsertText(c"inserted_cmd x".as_ptr());
}
unsafe extern "C" fn c_cb2() {
    report(c"cb2", ref_Cmd_Argc(), ref_Cmd_Argv);
    ref_Cbuf_InsertText(c"wait".as_ptr());
}
unsafe extern "C" fn r_cb0() {
    report(c"cb0", Cmd_Argc(), Cmd_Argv);
}
unsafe extern "C" fn r_cb1() {
    report(c"cb1", Cmd_Argc(), Cmd_Argv);
    Cbuf_InsertText(c"inserted_cmd x".as_ptr());
}
unsafe extern "C" fn r_cb2() {
    report(c"cb2", Cmd_Argc(), Cmd_Argv);
    Cbuf_InsertText(c"wait".as_ptr());
}

unsafe extern "C" fn completion_cb(name: *const c_char) {
    com_printf!(c"<%s>".as_ptr(), name);
}

#[derive(Debug, PartialEq)]
struct World {
    out: String,
    argv: Vec<Vec<u8>>,
    extra: Vec<Vec<u8>>,
    /// the buffer's bytes and cmd_wait, with Q3H_STATE only
    state: Option<(Vec<u8>, c_int)>,
}

unsafe fn c_world(out: Vec<u8>, extra: Vec<Vec<u8>>) -> World {
    let t = &*addr_of!(ref_cmd_text);
    World {
        out: String::from_utf8_lossy(&out).into_owned(),
        argv: (0..ref_Cmd_Argc()).map(|i| s(ref_Cmd_Argv(i))).collect(),
        extra,
        state: q3testkit::state::enabled()
            .then(|| (std::slice::from_raw_parts(t.data, t.cursize as usize).to_vec(), ref_cmd_wait)),
    }
}

unsafe fn r_world(out: Vec<u8>, extra: Vec<Vec<u8>>) -> World {
    World {
        out: String::from_utf8_lossy(&out).into_owned(),
        argv: (0..Cmd_Argc()).map(|i| s(Cmd_Argv(i))).collect(),
        extra,
        state: q3testkit::state::enabled().then(|| {
            let t = &*addr_of!(cmd::cmd_text);
            (std::slice::from_raw_parts(t.data, t.cursize as usize).to_vec(), cmd::cmd_wait)
        }),
    }
}

unsafe fn run(op: &Op) -> (World, World) {
    // (C call, Rust call), each returning extra values to compare
    macro_rules! both {
        ($c:expr, $r:expr) => {{
            let ce: Vec<Vec<u8>> = $c;
            let co = take_output();
            let cw = c_world(co, ce);
            let re: Vec<Vec<u8>> = $r;
            let ro = take_output();
            (cw, r_world(ro, re))
        }};
    }
    match op {
        Op::AddText(t) => {
            let t = cs(t);
            both!({ ref_Cbuf_AddText(t.as_ptr()); vec![] }, { Cbuf_AddText(t.as_ptr()); vec![] })
        }
        Op::InsertText(t) => {
            let t = cs(t);
            both!({ ref_Cbuf_InsertText(t.as_ptr()); vec![] }, { Cbuf_InsertText(t.as_ptr()); vec![] })
        }
        Op::ExecText(w, t) => {
            let t = cs(t);
            both!({ ref_Cbuf_ExecuteText(*w, t.as_ptr()); vec![] }, { Cbuf_ExecuteText(*w, t.as_ptr()); vec![] })
        }
        Op::Execute => both!({ ref_Cbuf_Execute(); vec![] }, { Cbuf_Execute(); vec![] }),
        Op::ExecString(t) => {
            let t = cs(t);
            both!({ ref_Cmd_ExecuteString(t.as_ptr()); vec![] }, { Cmd_ExecuteString(t.as_ptr()); vec![] })
        }
        Op::Tokenize(t) => {
            let t = cs(t);
            both!(
                {
                    ref_Cmd_TokenizeString(t.as_ptr());
                    vec![s(ref_Cmd_Cmd())]
                },
                {
                    Cmd_TokenizeString(t.as_ptr());
                    vec![s(Cmd_Cmd())]
                }
            )
        }
        Op::AddCommand(n, cb) => {
            let n = cs(n);
            let cf: [unsafe extern "C" fn(); 3] = [c_cb0, c_cb1, c_cb2];
            let rf: [unsafe extern "C" fn(); 3] = [r_cb0, r_cb1, r_cb2];
            both!(
                {
                    ref_Cmd_AddCommand(n.as_ptr(), cb.map(|i| cf[i]));
                    vec![]
                },
                {
                    Cmd_AddCommand(n.as_ptr(), cb.map(|i| rf[i]));
                    vec![]
                }
            )
        }
        Op::RemoveCommand(n) => {
            let n = cs(n);
            both!({ ref_Cmd_RemoveCommand(n.as_ptr()); vec![] }, { Cmd_RemoveCommand(n.as_ptr()); vec![] })
        }
        Op::Completion => both!(
            {
                ref_Cmd_CommandCompletion(Some(completion_cb));
                vec![]
            },
            {
                Cmd_CommandCompletion(Some(completion_cb));
                vec![]
            }
        ),
        Op::Running(cl, sv) => {
            ref_shim_set_running(*cl as c_int, *sv as c_int);
            both!(vec![], vec![])
        }
        Op::Args(from, size) => {
            let mut a = vec![0 as c_char; *size as usize];
            let mut b = vec![0 as c_char; *size as usize];
            let mut x = vec![0 as c_char; *size as usize];
            let mut y = vec![0 as c_char; *size as usize];
            // the C's Cmd_Args writes past its 1024 bytes on longer lines
            let fits = s(ref_Cmd_ArgsFrom(1)).len() < 1024;
            both!(
                {
                    let mut v = vec![s(ref_Cmd_ArgsFrom(*from))];
                    ref_Cmd_ArgvBuffer(*from, a.as_mut_ptr(), *size);
                    v.push(s(a.as_ptr()));
                    if fits {
                        v.push(s(ref_Cmd_Args()));
                        ref_Cmd_ArgsBuffer(x.as_mut_ptr(), *size);
                        v.push(s(x.as_ptr()));
                    }
                    v
                },
                {
                    let mut v = vec![s(Cmd_ArgsFrom(*from))];
                    Cmd_ArgvBuffer(*from, b.as_mut_ptr(), *size);
                    v.push(s(b.as_ptr()));
                    if fits {
                        v.push(s(Cmd_Args()));
                        Cmd_ArgsBuffer(y.as_mut_ptr(), *size);
                        v.push(s(y.as_ptr()));
                    }
                    v
                }
            )
        }
        Op::Vstr => {
            // vstr of a variable that holds commands but no vstr (a vstr
            // of itself would loop forever, in both)
            let set = c"set vv echo from_vstr ; echo z";
            let run = c"vstr vv";
            both!(
                {
                    ref_Cmd_ExecuteString(set.as_ptr());
                    ref_Cmd_ExecuteString(run.as_ptr());
                    ref_Cbuf_Execute();
                    vec![]
                },
                {
                    Cmd_ExecuteString(set.as_ptr());
                    Cmd_ExecuteString(run.as_ptr());
                    Cbuf_Execute();
                    vec![]
                }
            )
        }
    }
}

/// Both sides from nothing, with the files exec reads.
unsafe fn setup() {
    common::fs_reset();
    ref_cvar_reset();
    ref_cmd_reset();
    cvar::reset_for_tests();
    cmd::reset_for_tests();
    Cbuf_Init();
    ref_shim_set_running(0, 0);
    ref_Cmd_Init();
    ref_Cvar_Init();
    Cmd_Init();
    qcommon::cvar::Cvar_Init();
    common::fs_start("cmd", &common::config_files());
    take_output();
}

fn check(ops: &[Op]) -> Result<(), TestCaseError> {
    let _g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(p) = std::env::var("CMD_TRACE") {
        std::fs::write(p, format!("{ops:#?}")).unwrap();
    }
    unsafe {
        setup();
        for (i, op) in ops.iter().enumerate() {
            let (c, r) = run(op);
            prop_assert_eq!(c, r, "op {} {:?}", i, op);
        }
        // what is left in the buffer, run (each wait holds it one call)
        for k in 0..DRAIN {
            let (c, r) = run(&Op::Execute);
            prop_assert_eq!(c, r, "Cbuf_Execute {} after the ops", k);
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn cmd_sequences(ops in proptest::collection::vec(op(), 1..40)) {
        check(&ops)?;
    }
}

/// Edges random sequences rarely reach exactly.
#[test]
fn edges() {
    let l = |s: &str| s.as_bytes().to_vec();
    // a line longer than MAX_CMD_LINE from a file, cut at 1023
    check(&[Op::ExecString(l("exec long")), Op::Execute]).unwrap();
    check(&[Op::AddText(l("exec long")), Op::Execute]).unwrap();
    // fill the 16384-byte buffer to each side of full
    for fill in [16382usize, 16383, 16384] {
        for extra in ["", "a", "ab"] {
            check(&[Op::AddText(vec![b'x'; fill - 1]), Op::InsertText(l(extra)), Op::AddText(l(extra)), Op::Execute])
                .unwrap();
        }
    }
    // the matched command moves to the head of the list
    check(&[Op::ExecString(l("wait")), Op::Completion, Op::ExecString(l("echo hi")), Op::Completion]).unwrap();
}

/// exec reads the files from disk on both sides.
#[test]
fn exec_reads_files() {
    let _g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        setup();
        ref_Cmd_ExecuteString(c"exec nested".as_ptr());
        ref_Cbuf_Execute();
        let c = String::from_utf8_lossy(&take_output()).into_owned();
        Cmd_ExecuteString(c"exec nested".as_ptr());
        Cbuf_Execute();
        let r = String::from_utf8_lossy(&take_output()).into_owned();
        assert!(c.contains("from a") && c.contains("nested done"), "{c}");
        assert_eq!(c, r);
    }
}
