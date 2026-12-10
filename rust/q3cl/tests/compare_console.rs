//! cl_console.c, cl_keys.c and cl_scrn.c, port against the C (q3ref-client,
//! `ref_*`): the console text buffer (CL_ConsolePrint, line feeds, resize,
//! scrolling, the commands), its drawing (solid console, notify lines,
//! chat line, input line), the edit fields, key names and bindings, the
//! console's line editing and history, key and char event dispatch, and
//! the screen helpers (640x480 scaling, strings, the debug graph,
//! SCR_UpdateScreen without a UI).
//!
//! Both sides run on the same generated state; afterwards the shim's log
//! (renderer calls, printed text) and qcommon's command buffer (shared,
//! emptied between sides) must be the same, and so must what the console
//! and the edit fields show when drawn (con_view, field_view), the
//! bindings (Key_GetBinding) and the keys down (Key_IsDown). With
//! `Q3H_STATE=1` (q3testkit::state) the globals are compared byte for byte
//! too (con, the fields, the history lines, keys[]).
//!
//! Kept away from (Com_Error or VM_Call on a NULL vm, which only exist with
//! a running engine): escape without message mode, the UI key catcher,
//! messagemode3/4, a field drawn from before its buffer (the bound in
//! cl_keys.rs's doc), graphheight 0.
#![allow(static_mut_refs, non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

mod common;

use q3shared::cvar::CvarRef;
use std::ffi::{c_char, c_int, c_uint, c_void, CString};
use std::ptr::{addr_of, addr_of_mut, null_mut};
use std::sync::{MutexGuard, Once};

use common::*;
use proptest::prelude::*;
use q3cl::cl_console::{
    con_conspeed as p_con_conspeed, con_notifytime as p_con_notifytime, CL_ConsolePrint, Con_Bottom,
    Con_CheckResize, Con_ClearNotify, Con_Clear_f, Con_DrawConsole, Con_Linefeed, Con_MessageMode2_f,
    Con_MessageMode_f, Con_PageDown, Con_PageUp, Con_RunConsole, Con_ToggleConsole_f, Con_Top,
};
use q3cl::cl_keys::{
    keynames as p_keynames, CL_CharEvent, CL_KeyEvent, Console_Key, Field_BigDraw, Field_CharEvent,
    Field_Draw, Field_KeyDownEvent, Key_Bind_f, Key_Bindlist_f, Key_ClearStates, Key_GetBinding, Key_GetKey,
    Key_IsDown, Key_KeynumToString, Key_SetBinding, Key_StringToKeynum, Key_Unbind_f, Key_Unbindall_f, Message_Key,
};
use q3cl::cl_main::cl_conXOffset as p_cl_conXOffset;
use q3cl::cl_scrn::{
    cl_graphheight as p_cl_graphheight, SCR_AdjustFrom640,
    SCR_DebugGraph, SCR_DrawBigString, SCR_DrawDebugGraph, SCR_DrawNamedPic, SCR_DrawPic,
    SCR_DrawSmallChar, SCR_DrawSmallStringExt, SCR_DrawStringExt, SCR_FillRect, SCR_Init,
    SCR_UpdateScreen,
};
use q3ref_client::qcommon::cmd::{clear_text_for_tests, text_for_tests};

extern "C" {
    static mut ref_con: console_t;
    static mut ref_cls: clientStatic_t;
    static mut ref_cl: clientActive_t;
    static mut ref_clc: clientConnection_t;
    static mut ref_cl_conXOffset: *mut cvar_t;
    static mut ref_con_notifytime: *mut cvar_t;
    static mut ref_con_conspeed: *mut cvar_t;
    static mut ref_g_consoleField: field_t;
    static mut ref_chatField: field_t;
    static mut ref_chat_team: qboolean;
    static mut ref_chat_playerNum: c_int;
    static mut ref_key_overstrikeMode: qboolean;
    static mut ref_anykeydown: qboolean;
    static mut ref_keys: [qkey_t; 256];
    static mut ref_keynames: [keyname_t; 108];
    static mut ref_historyEditLines: [field_t; 32];
    static mut ref_nextHistoryLine: c_int;
    static mut ref_historyLine: c_int;
    static mut ref_cl_graphheight: *mut cvar_t;

    fn ref_CL_ConsolePrint(txt: *mut c_char);
    fn ref_Con_CheckResize();
    fn ref_Con_Linefeed(skipnotify: c_int);
    fn ref_Con_DrawConsole();
    fn ref_Con_RunConsole();
    fn ref_Con_PageUp();
    fn ref_Con_PageDown();
    fn ref_Con_Top();
    fn ref_Con_Bottom();
    fn ref_Con_Clear_f();
    fn ref_Con_ClearNotify();
    fn ref_Con_ToggleConsole_f();
    fn ref_Con_MessageMode_f();
    fn ref_Con_MessageMode2_f();
    fn ref_con_textsize() -> c_int;

    fn ref_Field_KeyDownEvent(edit: *mut field_t, key: c_int);
    fn ref_Field_CharEvent(edit: *mut field_t, ch: c_int);
    fn ref_Field_Draw(edit: *mut field_t, x: c_int, y: c_int, width: c_int, showCursor: c_int);
    fn ref_Field_BigDraw(edit: *mut field_t, x: c_int, y: c_int, width: c_int, showCursor: c_int);
    fn ref_Key_KeynumToString(keynum: c_int) -> *mut c_char;
    fn ref_Key_StringToKeynum(str: *mut c_char) -> c_int;
    fn ref_Key_SetBinding(keynum: c_int, binding: *const c_char);
    fn ref_Key_GetBinding(keynum: c_int) -> *mut c_char;
    fn ref_Key_GetKey(binding: *const c_char) -> c_int;
    fn ref_Key_IsDown(keynum: c_int) -> c_int;
    fn ref_Key_Bind_f();
    fn ref_Key_Unbind_f();
    fn ref_Key_Unbindall_f();
    fn ref_Key_Bindlist_f();
    fn ref_Console_Key(key: c_int);
    fn ref_Message_Key(key: c_int);
    fn ref_CL_KeyEvent(key: c_int, down: c_int, time: c_uint);
    fn ref_CL_CharEvent(key: c_int);
    fn ref_Key_ClearStates();

    fn ref_SCR_AdjustFrom640(x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32);
    fn ref_SCR_DrawSmallChar(x: c_int, y: c_int, ch: c_int);
    fn ref_SCR_DrawStringExt(x: c_int, y: c_int, size: f32, s: *const c_char, setColor: *mut f32, forceColor: c_int);
    fn ref_SCR_DrawSmallStringExt(x: c_int, y: c_int, s: *const c_char, setColor: *mut f32, forceColor: c_int);
    fn ref_SCR_DrawBigString(x: c_int, y: c_int, s: *const c_char, alpha: f32);
    fn ref_SCR_FillRect(x: f32, y: f32, w: f32, h: f32, color: *const f32);
    fn ref_SCR_DrawPic(x: f32, y: f32, w: f32, h: f32, hShader: qhandle_t);
    fn ref_SCR_DrawNamedPic(x: f32, y: f32, w: f32, h: f32, name: *const c_char);
    fn ref_SCR_DebugGraph(value: f32, color: c_int);
    fn ref_SCR_DrawDebugGraph();
    fn ref_SCR_Init();
    fn ref_SCR_UpdateScreen();
    fn ref_scr_graph_current() -> *mut c_int;
    fn ref_scr_graph_values() -> *mut graphsamp_t;

    fn Cbuf_Init();
    fn Cmd_TokenizeString(text: *const c_char);
    fn Z_Free(p: *mut c_void);
    static mut com_cl_running: *mut cvar_t;
    static mut com_speeds: *mut cvar_t;
}


/// The port's state, as places: the C global each stands for
macro_rules! p_con { () => { (*q3cl::cl_console::CON.as_ptr()).con } }
macro_rules! p_keys { () => { (*q3cl::cl_keys::KEYS.as_ptr()).keys } }
macro_rules! p_anykeydown { () => { (*q3cl::cl_keys::KEYS.as_ptr()).anykeydown } }
macro_rules! p_key_overstrikeMode { () => { (*q3cl::cl_keys::KEYS.as_ptr()).key_overstrikeMode } }
macro_rules! p_g_consoleField { () => { (*q3cl::cl_keys::KEYS.as_ptr()).g_consoleField } }
macro_rules! p_chatField { () => { (*q3cl::cl_keys::KEYS.as_ptr()).chatField } }
macro_rules! p_chat_team { () => { (*q3cl::cl_keys::KEYS.as_ptr()).chat_team } }
macro_rules! p_chat_playerNum { () => { (*q3cl::cl_keys::KEYS.as_ptr()).chat_playerNum } }
macro_rules! p_historyEditLines { () => { (*q3cl::cl_keys::KEYS.as_ptr()).historyEditLines } }
macro_rules! p_historyLine { () => { (*q3cl::cl_keys::KEYS.as_ptr()).historyLine } }
macro_rules! p_nextHistoryLine { () => { (*q3cl::cl_keys::KEYS.as_ptr()).nextHistoryLine } }
macro_rules! p_cls { () => { (*q3cl::cl_main::CLIENT.as_ptr()).cls } }
macro_rules! p_cl { () => { (*q3cl::cl_main::CLIENT.as_ptr()).cl } }
macro_rules! p_clc { () => { (*q3cl::cl_main::CLIENT.as_ptr()).clc } }

fn cfg(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

/// Sets the same field (or element) on the port's global and the C's.
macro_rules! both {
    ($p:ident, $r:ident [$i:expr] $(. $f:ident)* = $v:expr) => {{
        let v = $v;
        let i = $i;
        $p!()[i] $(. $f)* = v;
        $r[i] $(. $f)* = v;
    }};
    ($p:ident, $r:ident $(. $f:ident)* = $v:expr) => {{
        let v = $v;
        $p!() $(. $f)* = v;
        $r $(. $f)* = v;
    }};
}

static INIT: Once = Once::new();

/// setup() plus what these files need on both sides: the command buffer,
/// the cvars they read (shared cvar_t pointers), SCR_Init.
fn init() -> MutexGuard<'static, ()> {
    let g = setup();
    INIT.call_once(|| unsafe {
        Cbuf_Init();
        com_cl_running = Cvar_Get(c"cl_running".as_ptr(), c"1".as_ptr(), 0);
        com_speeds = Cvar_Get(c"com_speeds".as_ptr(), c"0".as_ptr(), 0);
        let x = Cvar_Get(c"cl_conXOffset".as_ptr(), c"0".as_ptr(), 0);
        p_cl_conXOffset.set(CvarRef::from_ptr(x));
        ref_cl_conXOffset = x;
        let n = Cvar_Get(c"con_notifytime".as_ptr(), c"3".as_ptr(), 0);
        p_con_notifytime.set(CvarRef::from_ptr(n));
        ref_con_notifytime = n;
        let s = Cvar_Get(c"scr_conspeed".as_ptr(), c"3".as_ptr(), 0);
        p_con_conspeed.set(CvarRef::from_ptr(s));
        ref_con_conspeed = s;
        SCR_Init();
        ref_SCR_Init();
        set_port_re();
    });
    take_log();
    clear_text_for_tests();
    g
}

/// What one side left: the shim's log and the command buffer.
#[derive(Debug, PartialEq)]
struct Out {
    log: String,
    cbuf: String,
}

unsafe fn take_cbuf() -> String {
    let s = String::from_utf8_lossy(&text_for_tests()).into_owned();
    clear_text_for_tests();
    s
}

/// Runs one side from the same shared state: empty log and command buffer,
/// the shader handle counter, r_fullscreen (alt-enter toggles it).
unsafe fn side(f: impl FnOnce()) -> Out {
    take_log();
    clear_text_for_tests();
    q3ref_client::shim_register_next = 1;
    set_cvar("r_fullscreen", "0");
    f();
    Out { log: take_log(), cbuf: take_cbuf() }
}

fn same_out(what: &str, p: &Out, c: &Out) {
    assert_eq!(p.log, c.log, "{what}: log (port left, C right)");
    assert_eq!(p.cbuf, c.cbuf, "{what}: command buffer (port left, C right)");
}

/// A NUL-terminated copy for the `char *` parameters.
fn cbytes(v: &[u8]) -> Vec<u8> {
    let mut b: Vec<u8> = v.iter().map(|&c| if c == 0 { 1 } else { c }).collect();
    b.push(0);
    b
}

// ---------------------------------------------------------------------------
// the console buffer

unsafe fn reset_console() {
    std::ptr::write_bytes(addr_of_mut!(p_con!()), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(ref_con), 0, 1);
}

/// What the console shows (con_view); con byte for byte in state mode.
unsafe fn same_con(what: &str) {
    con_view(what);
    assert_state(&format!("{what}: con"), &p_con!(), &ref_con);
}

/// What the console shows, both sides: drawn at 640x480 down to the
/// bottom of the screen (the text from the line on display up, the
/// scroll-back arrows, the version), then the notify lines as in game.
/// The state is put back after (the drawing resizes the console to the
/// screen).
unsafe fn con_view(what: &str) {
    let saved = (std::ptr::read(addr_of!(p_con!())), std::ptr::read(addr_of!(ref_con)));
    let cls_saved = (std::ptr::read(addr_of!(p_cls!())), std::ptr::read(addr_of!(ref_cls)));
    both!(p_cls, ref_cls.glconfig.vidWidth = 640);
    both!(p_cls, ref_cls.glconfig.vidHeight = 480);
    both!(p_cls, ref_cls.charSetShader = 7);
    both!(p_cls, ref_cls.whiteShader = 8);
    both!(p_cls, ref_cls.consoleShader = 9);
    both!(p_cls, ref_cls.keyCatchers = 0);
    both!(p_cls, ref_cls.state = CA_ACTIVE);
    for frac in [1.0f32, 0.0] {
        both!(p_con, ref_con.displayFrac = frac);
        let p = side(|| Con_DrawConsole());
        let c = side(|| ref_Con_DrawConsole());
        same_out(&format!("{what}: console drawn at {frac}"), &p, &c);
    }
    std::ptr::write(addr_of_mut!(p_con!()), saved.0);
    std::ptr::write(addr_of_mut!(ref_con), saved.1);
    std::ptr::write(addr_of_mut!(p_cls!()), cls_saved.0);
    std::ptr::write(addr_of_mut!(ref_cls), cls_saved.1);
}

/// What the console's input line and the chat line show, drawn (the
/// fields byte for byte in state mode).
unsafe fn field_view(what: &str) {
    let fields = [
        ("g_consoleField", addr_of_mut!(p_g_consoleField!()), addr_of_mut!(ref_g_consoleField)),
        ("chatField", addr_of_mut!(p_chatField!()), addr_of_mut!(ref_chatField)),
    ];
    for (name, pf, rf) in fields {
        assert_state(&format!("{what}: {name}"), &*pf, &*rf);
        let (dp, dr) = (field_drawable(&*pf), field_drawable(&*rf));
        assert_eq!(dp, dr, "{what}: {name} drawable");
        if dp {
            let p = side(|| Field_Draw(&mut *pf, p_key_overstrikeMode!(), 8, 400, 600, 1));
            let c = side(|| ref_Field_Draw(rf, 8, 400, 600, 1));
            same_out(&format!("{what}: {name} drawn"), &p, &c);
        }
    }
}

/// console text: words (short and longer than a line), blanks, line ends,
/// color codes (any second byte), bytes from 0x80 up, any byte
fn console_text() -> impl Strategy<Value = Vec<u8>> {
    let tok = prop_oneof![
        4 => "[a-z]{1,12}".prop_map(|s| s.into_bytes()),
        1 => "[a-z]{60,100}".prop_map(|s| s.into_bytes()),
        3 => Just(b" ".to_vec()),
        2 => Just(b"\n".to_vec()),
        1 => Just(b"\r".to_vec()),
        1 => Just(b"\t".to_vec()),
        2 => (1u8..=255).prop_map(|c| vec![b'^', c]),
        1 => (0x80u8..=0xff).prop_map(|b| vec![b]),
        1 => (1u8..=255).prop_map(|b| vec![b]),
    ];
    (prop::bool::weighted(0.2), prop::collection::vec(tok, 0..30)).prop_map(|(skip, toks)| {
        let mut v = if skip { b"[skipnotify]".to_vec() } else { Vec::new() };
        for t in toks {
            v.extend(t);
        }
        v
    })
}

#[derive(Debug, Clone)]
enum ConOp {
    Print(Vec<u8>),
    /// many short lines, to wrap the scrollback
    Lines(u16),
    Time(c_int),
    PageUp,
    PageDown,
    Top,
    Bottom,
    Clear,
    ClearNotify,
    Linefeed(bool),
}

fn con_op() -> impl Strategy<Value = ConOp> {
    prop_oneof![
        8 => console_text().prop_map(ConOp::Print),
        1 => (1u16..600).prop_map(ConOp::Lines),
        2 => (0..100_000).prop_map(ConOp::Time),
        1 => Just(ConOp::PageUp),
        1 => Just(ConOp::PageDown),
        1 => Just(ConOp::Top),
        1 => Just(ConOp::Bottom),
        1 => Just(ConOp::Clear),
        1 => Just(ConOp::ClearNotify),
        1 => any::<bool>().prop_map(ConOp::Linefeed),
    ]
}

unsafe fn print_both(what: &str, text: &[u8]) {
    let mut a = cbytes(text);
    let mut b = a.clone();
    let p = side(|| CL_ConsolePrint(a.as_mut_ptr() as *mut c_char));
    let c = side(|| ref_CL_ConsolePrint(b.as_mut_ptr() as *mut c_char));
    same_out(what, &p, &c);
    same_con(what);
}

unsafe fn run_con_op(i: usize, op: &ConOp) {
    let what = format!("op {i} {op:?}");
    match op {
        ConOp::Print(t) => print_both(&what, t),
        ConOp::Lines(n) => {
            let mut s = Vec::new();
            for k in 0..*n {
                s.extend(format!("line {k} ^{}x\n", k % 10).into_bytes());
            }
            print_both(&what, &s);
        }
        ConOp::Time(t) => both!(p_cls, ref_cls.realtime = *t),
        ConOp::PageUp => {
            Con_PageUp(&mut p_con!());
            ref_Con_PageUp();
        }
        ConOp::PageDown => {
            Con_PageDown(&mut p_con!());
            ref_Con_PageDown();
        }
        ConOp::Top => {
            Con_Top(&mut p_con!());
            ref_Con_Top();
        }
        ConOp::Bottom => {
            Con_Bottom(&mut p_con!());
            ref_Con_Bottom();
        }
        ConOp::Clear => {
            Con_Clear_f();
            ref_Con_Clear_f();
        }
        ConOp::ClearNotify => {
            Con_ClearNotify(&mut p_con!());
            ref_Con_ClearNotify();
        }
        ConOp::Linefeed(skip) => {
            Con_Linefeed(&mut p_con!(), *skip as c_int, p_cls!().realtime);
            ref_Con_Linefeed(*skip as c_int);
        }
    }
    same_con(&what);
}

#[test]
fn console_textsize() {
    let _g = init();
    assert_eq!(q3cl::cl_console::CON_TEXTSIZE, unsafe { ref_con_textsize() });
}

proptest! {
    #![proptest_config(cfg(256))]

    /// CL_ConsolePrint and the scrollback operations, con compared after
    /// each step (the first print initialises the console).
    #[test]
    fn console_print(ops in prop::collection::vec(con_op(), 0..25)) {
        let _g = init();
        unsafe {
            reset_console();
            both!(p_cls, ref_cls.realtime = 0);
            print_both("first print", b"init\n");
            for (i, op) in ops.iter().enumerate() {
                run_con_op(i, op);
            }
        }
    }

    /// Con_CheckResize reflowing a console of another line width (the
    /// width is fixed at 78, so a reflow happens from a hand-set width).
    #[test]
    fn console_resize(width in 1..200i32, extra in 0..2000i32, x in 0..200i32, seed in any::<u32>(),
                      times in prop::array::uniform4(any::<i32>())) {
        let _g = init();
        prop_assume!(width != 78);
        unsafe {
            reset_console();
            let total = 32768 / width;
            let mut r = seed;
            for i in 0..32768 {
                r = r.wrapping_mul(1664525).wrapping_add(1013904223);
                let v = (r >> 16) as i16;
                p_con!().text[i] = v;
                ref_con.text[i] = v;
            }
            both!(p_con, ref_con.initialized = 1);
            both!(p_con, ref_con.linewidth = width);
            both!(p_con, ref_con.totallines = total);
            both!(p_con, ref_con.current = total - 1 + extra);
            both!(p_con, ref_con.display = total - 1 + extra / 2);
            both!(p_con, ref_con.x = x);
            both!(p_con, ref_con.times = times);
            Con_CheckResize(&mut p_con!());
            ref_Con_CheckResize();
            same_con("Con_CheckResize");
        }
    }

    /// Con_RunConsole sliding the console in and out.
    #[test]
    fn console_run(steps in prop::collection::vec((0..16i32, 0..250i32, 0.0f32..1.5, prop::bool::ANY), 1..20),
                   speed in prop_oneof![Just("3".to_string()), "[0-9]{1,2}(\\.[0-9]{1,3})?"]) {
        let _g = init();
        unsafe {
            reset_console();
            set_cvar("scr_conspeed", &speed);
            for (i, (catchers, frametime, frac, set_frac)) in steps.iter().enumerate() {
                both!(p_cls, ref_cls.keyCatchers = *catchers);
                both!(p_cls, ref_cls.realFrametime = *frametime);
                if *set_frac {
                    both!(p_con, ref_con.displayFrac = *frac);
                }
                Con_RunConsole();
                ref_Con_RunConsole();
                same_con(&format!("Con_RunConsole step {i}"));
            }
            set_cvar("scr_conspeed", "3");
        }
    }
}

// ---------------------------------------------------------------------------
// drawing the console

/// a field's state: text, cursor and scroll inside it, width
fn field_state() -> impl Strategy<Value = (Vec<u8>, usize, usize, c_int)> {
    (
        prop_oneof![3 => "[ -~]{0,40}".prop_map(|s| s.into_bytes()), 1 => "[ -~]{0,255}".prop_map(|s| s.into_bytes())],
        any::<prop::sample::Index>(),
        any::<prop::sample::Index>(),
        1..100i32,
    )
        .prop_map(|(text, c, s, w)| {
            let len = text.len();
            let cursor = c.index(len + 1);
            let scroll = s.index(cursor + 1);
            (text, cursor, scroll, w)
        })
}

fn make_field((text, cursor, scroll, width): &(Vec<u8>, usize, usize, c_int)) -> field_t {
    let mut f = field_t { cursor: *cursor as c_int, scroll: *scroll as c_int, widthInChars: *width, buffer: [0; 256] };
    for (i, &b) in text.iter().enumerate() {
        f.buffer[i] = b as c_char;
    }
    f
}

#[derive(Debug, Clone)]
struct DrawState {
    state: connstate_t,
    catchers: c_int,
    vid: (c_int, c_int),
    frac: f32,
    pages: i8,
    pm_type: c_int,
    xoffset: c_int,
    notify: String,
    later: c_int,
    chat_team: bool,
    chat: (Vec<u8>, usize, usize, c_int),
    input: (Vec<u8>, usize, usize, c_int),
    overstrike: bool,
}

fn draw_state() -> impl Strategy<Value = DrawState> {
    (
        (
            prop_oneof![Just(CA_DISCONNECTED), Just(CA_CONNECTED), Just(CA_ACTIVE)],
            0..16i32,
            (prop_oneof![Just(640), 1..2600i32], prop_oneof![Just(480), 1..1700i32]),
            // -0.2 to 1.3, shifted from a range symmetric about 0 (proptest
            // 1.12 trips its own debug assertion on `-0.2f32..1.3`: see
            // qcommon's compare_cm, frac())
            prop_oneof![Just(0.0f32), Just(0.5f32), (-0.75f32..0.75).prop_map(|x| x + 0.55)],
            -3i8..4,
            0..7i32,
            -20..20i32,
        ),
        (
            prop_oneof![Just("3".to_string()), "[0-9]{1,2}(\\.[0-9])?"],
            0..15_000i32,
            any::<bool>(),
            field_state(),
            field_state(),
            any::<bool>(),
        ),
    )
        .prop_map(
            |(
                (state, catchers, vid, frac, pages, pm_type, xoffset),
                (notify, later, chat_team, chat, input, overstrike),
            )| {
                DrawState {
                    state,
                    catchers,
                    vid,
                    frac,
                    pages,
                    pm_type,
                    xoffset,
                    notify,
                    later,
                    chat_team,
                    chat,
                    input,
                    overstrike,
                }
            },
        )
}

unsafe fn apply_draw_state(d: &DrawState) {
    both!(p_cls, ref_cls.state = d.state);
    both!(p_cls, ref_cls.keyCatchers = d.catchers);
    both!(p_cls, ref_cls.glconfig.vidWidth = d.vid.0);
    both!(p_cls, ref_cls.glconfig.vidHeight = d.vid.1);
    both!(p_cls, ref_cls.charSetShader = 7);
    both!(p_cls, ref_cls.whiteShader = 8);
    both!(p_cls, ref_cls.consoleShader = 9);
    both!(p_cls, ref_cls.realtime = p_cls!().realtime.wrapping_add(d.later));
    both!(p_cl, ref_cl.snap.ps.pm_type = d.pm_type);
    both!(p_con, ref_con.displayFrac = d.frac);
    for _ in 0..d.pages.max(0) {
        Con_PageUp(&mut p_con!());
        ref_Con_PageUp();
    }
    for _ in 0..(-d.pages).max(0) {
        Con_PageDown(&mut p_con!());
        ref_Con_PageDown();
    }
    set_cvar("cl_conXOffset", &d.xoffset.to_string());
    set_cvar("con_notifytime", &d.notify);
    both!(p_chat_team, ref_chat_team = d.chat_team as qboolean);
    let chat = make_field(&d.chat);
    both!(p_chatField, ref_chatField = chat);
    let input = make_field(&d.input);
    both!(p_g_consoleField, ref_g_consoleField = input);
    both!(p_key_overstrikeMode, ref_key_overstrikeMode = d.overstrike as qboolean);
}

/// Whether drawing this field stays inside its buffer on the C's side
/// (see cl_keys.rs: a negative scroll on a line longer than the field).
fn field_drawable(f: &field_t) -> bool {
    let len = f.buffer.iter().position(|&b| b == 0).unwrap_or(256) as c_int;
    f.scroll >= 0 || len + 1 <= f.widthInChars
}

proptest! {
    #![proptest_config(cfg(256))]

    /// Con_DrawConsole (solid console, backscroll arrows, version, input
    /// line; or the notify lines and chat line) after generated prints.
    #[test]
    fn console_draw(prints in prop::collection::vec(console_text(), 0..12), lines in 0u16..500,
                    times in prop::collection::vec(0..5000i32, 12), d in draw_state()) {
        let _g = init();
        unsafe {
            reset_console();
            both!(p_cls, ref_cls.realtime = 1000);
            print_both("first print", b"init\n");
            for (i, t) in prints.iter().enumerate() {
                both!(p_cls, ref_cls.realtime = p_cls!().realtime.wrapping_add(times[i]));
                print_both(&format!("print {i}"), t);
            }
            if lines > 0 {
                let mut s = Vec::new();
                for k in 0..lines {
                    s.extend(format!("^{}l{k}\n", k % 8).into_bytes());
                }
                print_both("lines", &s);
            }
            apply_draw_state(&d);
            prop_assume!(field_drawable(&p_g_consoleField!()) && field_drawable(&p_chatField!()));
            let p = side(|| Con_DrawConsole());
            let c = side(|| ref_Con_DrawConsole());
            same_out("Con_DrawConsole", &p, &c);
            same_con("Con_DrawConsole");
            field_view("Con_DrawConsole");
            set_cvar("cl_conXOffset", "0");
            set_cvar("con_notifytime", "3");
        }
    }

    /// toggleconsole, messagemode, messagemode2
    #[test]
    fn console_commands(ops in prop::collection::vec((0..3u8, prop_oneof![Just(CA_DISCONNECTED), Just(CA_CONNECTED), Just(CA_ACTIVE)], 0..16i32), 1..10),
                        input in field_state()) {
        let _g = init();
        unsafe {
            reset_console();
            let f = make_field(&input);
            both!(p_g_consoleField, ref_g_consoleField = f);
            both!(p_chatField, ref_chatField = f);
            for (i, (cmd, state, catchers)) in ops.iter().enumerate() {
                both!(p_cls, ref_cls.state = *state);
                both!(p_cls, ref_cls.keyCatchers = *catchers);
                let (p, c) = match cmd {
                    0 => (side(|| Con_ToggleConsole_f()), side(|| ref_Con_ToggleConsole_f())),
                    1 => (side(|| Con_MessageMode_f()), side(|| ref_Con_MessageMode_f())),
                    _ => (side(|| Con_MessageMode2_f()), side(|| ref_Con_MessageMode2_f())),
                };
                let what = format!("command {i} ({cmd})");
                same_out(&what, &p, &c);
                same_con(&what);
                assert_eq!(p_cls!().keyCatchers, ref_cls.keyCatchers, "{what}: keyCatchers");
                assert_eq!(p_cls!().state, ref_cls.state, "{what}: state");
                field_view(&what);
                assert_eq!(p_chat_team!(), ref_chat_team, "{what}: chat_team");
                assert_eq!(p_chat_playerNum!(), ref_chat_playerNum, "{what}: chat_playerNum");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// edit fields

#[derive(Debug, Clone)]
enum FieldOp {
    Key(c_int),
    Char(c_int),
    Mods { shift: bool, ctrl: bool },
    Overstrike(bool),
    Draw { big: bool, x: c_int, y: c_int, cursor: bool, realtime: c_int },
}

fn field_key() -> impl Strategy<Value = c_int> {
    prop_oneof![
        Just(K_DEL as c_int),
        Just(K_RIGHTARROW as c_int),
        Just(K_LEFTARROW as c_int),
        Just(K_HOME as c_int),
        Just(K_END as c_int),
        Just(K_INS as c_int),
        Just(K_KP_INS as c_int),
        Just(b'a' as c_int),
        Just(b'e' as c_int),
        Just(b'A' as c_int),
        Just(b'E' as c_int),
        -5..300i32,
    ]
}

/// chars 0..=255 (a char >= 256 in overstrike mode leaves the cursor past
/// the text: the bound in cl_keys.rs's doc)
fn field_char() -> impl Strategy<Value = c_int> {
    prop_oneof![6 => 32..127i32, 2 => 0..32i32, 1 => 127..256i32]
}

fn field_op() -> impl Strategy<Value = FieldOp> {
    prop_oneof![
        4 => field_key().prop_map(FieldOp::Key),
        8 => field_char().prop_map(FieldOp::Char),
        1 => (any::<bool>(), any::<bool>()).prop_map(|(shift, ctrl)| FieldOp::Mods { shift, ctrl }),
        1 => any::<bool>().prop_map(FieldOp::Overstrike),
        2 => (any::<bool>(), -50..700i32, -50..500i32, any::<bool>(), any::<i32>())
            .prop_map(|(big, x, y, cursor, realtime)| FieldOp::Draw { big, x, y, cursor, realtime }),
    ]
}

unsafe fn set_mods(shift: bool, ctrl: bool) {
    both!(p_keys, ref_keys[K_SHIFT as usize].down = shift as qboolean);
    both!(p_keys, ref_keys[K_CTRL as usize].down = ctrl as qboolean);
}

proptest! {
    #![proptest_config(cfg(512))]

    /// Field_KeyDownEvent, Field_CharEvent (paste included) and
    /// Field_Draw / Field_BigDraw on one field, compared after each step.
    #[test]
    fn field_edit(start in field_state(), ops in prop::collection::vec(field_op(), 0..40),
                  clip in "[ -~]{0,60}", overstrike in any::<bool>()) {
        let _g = init();
        unsafe {
            let mut pf = make_field(&start);
            let mut rf = pf;
            set_mods(false, false);
            both!(p_key_overstrikeMode, ref_key_overstrikeMode = overstrike as qboolean);
            let c = CString::new(clip).unwrap();
            let cb = c.as_bytes_with_nul();
            for (i, &b) in cb.iter().enumerate() {
                q3ref_client::shim_clipboard[i] = b as c_char;
            }
            for (i, op) in ops.iter().enumerate() {
                let what = format!("op {i} {op:?}");
                let (p, r) = match *op {
                    FieldOp::Key(k) => (side(|| Field_KeyDownEvent(&mut pf, &p_keys!(), &mut p_key_overstrikeMode!(), k)), side(|| ref_Field_KeyDownEvent(&mut rf, k))),
                    FieldOp::Char(ch) => (side(|| Field_CharEvent(&mut pf, p_key_overstrikeMode!(), ch)), side(|| ref_Field_CharEvent(&mut rf, ch))),
                    FieldOp::Mods { shift, ctrl } => {
                        set_mods(shift, ctrl);
                        continue;
                    }
                    FieldOp::Overstrike(o) => {
                        both!(p_key_overstrikeMode, ref_key_overstrikeMode = o as qboolean);
                        continue;
                    }
                    FieldOp::Draw { big, x, y, cursor, realtime } => {
                        if !field_drawable(&pf) {
                            continue;
                        }
                        both!(p_cls, ref_cls.realtime = realtime);
                        both!(p_cls, ref_cls.glconfig.vidWidth = 1024);
                        both!(p_cls, ref_cls.glconfig.vidHeight = 768);
                        if big {
                            (side(|| Field_BigDraw(&mut pf, p_key_overstrikeMode!(), x, y, 0, cursor as c_int)),
                             side(|| ref_Field_BigDraw(&mut rf, x, y, 0, cursor as c_int)))
                        } else {
                            (side(|| Field_Draw(&mut pf, p_key_overstrikeMode!(), x, y, 0, cursor as c_int)),
                             side(|| ref_Field_Draw(&mut rf, x, y, 0, cursor as c_int)))
                        }
                    }
                };
                same_out(&what, &p, &r);
                assert_same(&format!("{what}: field"), &pf, &rf);
                assert_eq!(p_key_overstrikeMode!(), ref_key_overstrikeMode, "{what}: key_overstrikeMode");
            }
            q3ref_client::shim_clipboard[0] = 0;
            set_mods(false, false);
        }
    }
}

// ---------------------------------------------------------------------------
// key names and bindings

unsafe fn str_of(p: *const c_char) -> String {
    cstr(p)
}

#[test]
fn keynames_table() {
    let _g = init();
    unsafe {
        for i in 0..107 {
            assert_eq!(str_of(p_keynames[i].0.as_ptr()), str_of(ref_keynames[i].name), "keynames[{i}].name");
            assert!(!ref_keynames[i].name.is_null(), "keynames[{i}] NULL");
            assert_eq!(p_keynames[i].1, ref_keynames[i].keynum, "keynames[{i}].keynum");
        }
        assert!(ref_keynames[107].name.is_null(), "keynames[107] not NULL");
    }
}

#[test]
fn keynum_to_string() {
    let _g = init();
    unsafe {
        for k in -300..600 {
            assert_eq!(str_of(Key_KeynumToString(k)), str_of(ref_Key_KeynumToString(k)), "Key_KeynumToString({k})");
        }
        for k in [i32::MIN, i32::MAX, -1, 256] {
            assert_eq!(str_of(Key_KeynumToString(k)), str_of(ref_Key_KeynumToString(k)), "Key_KeynumToString({k})");
        }
    }
}

/// a key name: one character (any byte), hex, a table name in any case,
/// or other text
fn key_name(any_byte: bool) -> impl Strategy<Value = Vec<u8>> {
    let names: Vec<String> = unsafe { (0..107).map(|i| str_of(ref_keynames[i].name)).collect() };
    let single = if any_byte { (1u8..=255).boxed() } else { (33u8..127).prop_filter("quote", |&c| c != b'"').boxed() };
    prop_oneof![
        3 => single.prop_map(|c| vec![c]),
        2 => "0x[0-9a-gA-Z]{2}".prop_map(|s| s.into_bytes()),
        1 => "0x[0-9a-f]{1,3}".prop_map(|s| s.into_bytes()),
        3 => (prop::sample::select(names), prop::collection::vec(any::<bool>(), 16)).prop_map(|(n, up)| {
            n.bytes().enumerate().map(|(i, b)| if up[i % 16] { b.to_ascii_lowercase() } else { b }).collect()
        }),
        1 => "[a-zA-Z0-9_]{0,12}".prop_map(|s| s.into_bytes()),
    ]
}

proptest! {
    #![proptest_config(cfg(1024))]

    #[test]
    fn string_to_keynum(name in key_name(true)) {
        let _g = init();
        unsafe {
            let mut a = cbytes(&name);
            let mut b = a.clone();
            prop_assert_eq!(Key_StringToKeynum(a.as_mut_ptr() as *mut c_char),
                            ref_Key_StringToKeynum(b.as_mut_ptr() as *mut c_char));
        }
        // NULL
        unsafe {
            prop_assert_eq!(Key_StringToKeynum(null_mut()), ref_Key_StringToKeynum(null_mut()));
        }
    }
}

unsafe fn clear_bindings() {
    for k in 0..256 {
        for b in [addr_of_mut!(p_keys!()[k].binding), addr_of_mut!(ref_keys[k].binding)] {
            if !(*b).is_null() {
                Z_Free(*b as *mut c_void);
                *b = null_mut();
            }
        }
    }
}

unsafe fn same_bindings(what: &str) {
    for k in 0..256 {
        let (p, r) = (Key_GetBinding(k), ref_Key_GetBinding(k));
        assert_eq!(p.is_null(), r.is_null(), "{what}: key {k} bound");
        assert_eq!(str_of(p), str_of(r), "{what}: binding of key {k}");
    }
}

#[derive(Debug, Clone)]
enum BindOp {
    Set(c_int, String),
    Bind(Vec<u8>, Vec<String>),
    Unbind(Vec<u8>),
    Unbindall,
    Bindlist,
    GetKey(String),
    GetBinding(c_int),
    IsDown(c_int, bool),
}

fn binding_text() -> impl Strategy<Value = String> {
    prop_oneof!["[ -~]{0,40}", "\\+[a-z]{1,8}(;[ +a-z]{1,10}){0,3}", Just(String::new())]
}

fn bind_op() -> impl Strategy<Value = BindOp> {
    prop_oneof![
        3 => (-1..256i32, binding_text()).prop_map(|(k, b)| BindOp::Set(k, b)),
        3 => (key_name(false), prop::collection::vec("[a-z+;0-9]{1,10}", 0..5)).prop_map(|(k, a)| BindOp::Bind(k, a)),
        1 => key_name(false).prop_map(BindOp::Unbind),
        1 => Just(BindOp::Unbindall),
        1 => Just(BindOp::Bindlist),
        1 => binding_text().prop_map(BindOp::GetKey),
        1 => (-1..256i32).prop_map(BindOp::GetBinding),
        1 => (-1..256i32, any::<bool>()).prop_map(|(k, d)| BindOp::IsDown(k, d)),
    ]
}

/// tokenizes `line` (shared by both sides) and runs a command on each side
unsafe fn command_both(line: &[u8], port: unsafe extern "C" fn(), oracle: unsafe extern "C" fn()) -> (Out, Out) {
    let l = cbytes(line);
    Cmd_TokenizeString(l.as_ptr() as *const c_char);
    (side(|| port()), side(|| oracle()))
}

proptest! {
    #![proptest_config(cfg(256))]

    /// Key_SetBinding, bind / unbind / unbindall / bindlist, Key_GetKey,
    /// Key_GetBinding, Key_IsDown: every binding compared after each step.
    #[test]
    fn bindings(ops in prop::collection::vec(bind_op(), 0..30)) {
        let _g = init();
        unsafe {
            clear_bindings();
            for (i, op) in ops.iter().enumerate() {
                let what = format!("op {i} {op:?}");
                match op {
                    BindOp::Set(k, b) => {
                        let c = CString::new(b.as_str()).unwrap();
                        let (p, r) = (side(|| Key_SetBinding(*k, c.as_ptr())), side(|| ref_Key_SetBinding(*k, c.as_ptr())));
                        same_out(&what, &p, &r);
                    }
                    BindOp::Bind(k, args) => {
                        let mut line = b"bind ".to_vec();
                        line.extend(k);
                        for a in args {
                            line.push(b' ');
                            line.extend(a.as_bytes());
                        }
                        let (p, r) = command_both(&line, Key_Bind_f, ref_Key_Bind_f);
                        same_out(&what, &p, &r);
                    }
                    BindOp::Unbind(k) => {
                        let mut line = b"unbind ".to_vec();
                        line.extend(k);
                        let (p, r) = command_both(&line, Key_Unbind_f, ref_Key_Unbind_f);
                        same_out(&what, &p, &r);
                    }
                    BindOp::Unbindall => {
                        let (p, r) = command_both(b"unbindall", Key_Unbindall_f, ref_Key_Unbindall_f);
                        same_out(&what, &p, &r);
                    }
                    BindOp::Bindlist => {
                        let (p, r) = command_both(b"bindlist", Key_Bindlist_f, ref_Key_Bindlist_f);
                        same_out(&what, &p, &r);
                    }
                    BindOp::GetKey(b) => {
                        let c = CString::new(b.as_str()).unwrap();
                        prop_assert_eq!(Key_GetKey(c.as_ptr()), ref_Key_GetKey(c.as_ptr()), "{}", what);
                        prop_assert_eq!(Key_GetKey(std::ptr::null()), ref_Key_GetKey(std::ptr::null()), "{}", what);
                    }
                    BindOp::GetBinding(k) => {
                        let (p, r) = (Key_GetBinding(*k), ref_Key_GetBinding(*k));
                        prop_assert_eq!(p.is_null(), r.is_null(), "{}", what);
                        prop_assert_eq!(str_of(p), str_of(r), "{}", what);
                    }
                    BindOp::IsDown(k, d) => {
                        if (0..256).contains(k) {
                            both!(p_keys, ref_keys[*k as usize].down = *d as qboolean);
                        }
                        prop_assert_eq!(Key_IsDown(*k), ref_Key_IsDown(*k), "{}", what);
                    }
                }
                same_bindings(&what);
            }
            clear_bindings();
            for k in 0..256 {
                both!(p_keys, ref_keys[k].down = 0);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// console line editing and key / char dispatch

unsafe fn reset_keys_and_fields() {
    for k in 0..256 {
        both!(p_keys, ref_keys[k].down = 0);
        both!(p_keys, ref_keys[k].repeats = 0);
    }
    both!(p_anykeydown, ref_anykeydown = 0);
    let mut f = field_t { cursor: 0, scroll: 0, widthInChars: 78, buffer: [0; 256] };
    both!(p_g_consoleField, ref_g_consoleField = f);
    f.widthInChars = 30;
    both!(p_chatField, ref_chatField = f);
    let z = field_t { cursor: 0, scroll: 0, widthInChars: 78, buffer: [0; 256] };
    for i in 0..32 {
        both!(p_historyEditLines, ref_historyEditLines[i] = z);
    }
    both!(p_nextHistoryLine, ref_nextHistoryLine = 0);
    both!(p_historyLine, ref_historyLine = 0);
    both!(p_key_overstrikeMode, ref_key_overstrikeMode = 0);
    both!(p_clc, ref_clc.reliableSequence = 0);
    both!(p_clc, ref_clc.reliableAcknowledge = 0);
    both!(p_clc, ref_clc.demoplaying = 0);
}

unsafe fn same_key_state(what: &str) {
    for k in 0..256 {
        assert_eq!(Key_IsDown(k), ref_Key_IsDown(k), "{what}: Key_IsDown({k})");
    }
    if state() {
        for k in 0..256 {
            assert_eq!(p_keys!()[k].repeats, ref_keys[k].repeats, "{what}: keys[{k}].repeats");
        }
        assert_eq!(p_anykeydown!(), ref_anykeydown, "{what}: anykeydown");
        assert_same(&format!("{what}: historyEditLines"), &p_historyEditLines!(), &ref_historyEditLines);
        assert_eq!(p_nextHistoryLine!(), ref_nextHistoryLine, "{what}: nextHistoryLine");
        assert_eq!(p_historyLine!(), ref_historyLine, "{what}: historyLine");
    }
    assert_eq!(p_cls!().keyCatchers, ref_cls.keyCatchers, "{what}: keyCatchers");
    assert_eq!(p_cls!().state, ref_cls.state, "{what}: state");
    field_view(what);
    assert_eq!(p_key_overstrikeMode!(), ref_key_overstrikeMode, "{what}: key_overstrikeMode");
    assert_eq!(p_chat_team!(), ref_chat_team, "{what}: chat_team");
    assert_eq!(p_chat_playerNum!(), ref_chat_playerNum, "{what}: chat_playerNum");
    assert_eq!(p_clc!().reliableSequence, ref_clc.reliableSequence, "{what}: reliableSequence");
    let i = (p_clc!().reliableSequence & 63) as usize;
    assert_eq!(
        str_of(p_clc!().reliableCommands[i].as_ptr()),
        str_of(ref_clc.reliableCommands[i].as_ptr()),
        "{what}: reliableCommands[{i}]"
    );
    same_con(what);
}

#[derive(Debug, Clone)]
enum ConsoleKeyOp {
    Type(c_int),
    Key(c_int),
    Mods { shift: bool, ctrl: bool },
}

fn console_key() -> impl Strategy<Value = c_int> {
    prop_oneof![
        Just(K_ENTER as c_int),
        Just(K_KP_ENTER as c_int),
        Just(K_TAB as c_int),
        Just(K_UPARROW as c_int),
        Just(K_DOWNARROW as c_int),
        Just(K_KP_UPARROW as c_int),
        Just(K_KP_DOWNARROW as c_int),
        Just(K_MWHEELUP as c_int),
        Just(K_MWHEELDOWN as c_int),
        Just(K_PGUP as c_int),
        Just(K_PGDN as c_int),
        Just(K_HOME as c_int),
        Just(K_END as c_int),
        Just(b'l' as c_int),
        Just(b'p' as c_int),
        Just(b'n' as c_int),
        Just(b'P' as c_int),
        field_key(),
    ]
}

proptest! {
    #![proptest_config(cfg(256))]

    /// Console_Key: enter (the slash, history, the command buffer, "]%s"),
    /// completion, history, scrolling and editing, with typed text between.
    #[test]
    fn console_keys(ops in prop::collection::vec(prop_oneof![
                        5 => prop_oneof![8 => 32..127i32, 1 => 0..32i32].prop_map(ConsoleKeyOp::Type),
                        4 => console_key().prop_map(ConsoleKeyOp::Key),
                        1 => (any::<bool>(), any::<bool>()).prop_map(|(shift, ctrl)| ConsoleKeyOp::Mods { shift, ctrl }),
                    ], 0..60),
                    state in prop_oneof![Just(CA_DISCONNECTED), Just(CA_CONNECTED), Just(CA_ACTIVE)],
                    lines in 0u16..500) {
        let _g = init();
        unsafe {
            reset_console();
            reset_keys_and_fields();
            both!(p_cls, ref_cls.state = state);
            both!(p_cls, ref_cls.keyCatchers = KEYCATCH_CONSOLE);
            print_both("first print", b"init\n");
            if lines > 0 {
                let s: Vec<u8> = (0..lines).flat_map(|k| format!("l{k}\n").into_bytes()).collect();
                print_both("lines", &s);
            }
            for (i, op) in ops.iter().enumerate() {
                let what = format!("op {i} {op:?}");
                let (p, r) = match *op {
                    ConsoleKeyOp::Type(ch) => (
                        side(|| Field_CharEvent(&mut p_g_consoleField!(), p_key_overstrikeMode!(), ch)),
                        side(|| ref_Field_CharEvent(addr_of_mut!(ref_g_consoleField), ch)),
                    ),
                    ConsoleKeyOp::Key(k) => (side(|| Console_Key(k)), side(|| ref_Console_Key(k))),
                    ConsoleKeyOp::Mods { shift, ctrl } => {
                        set_mods(shift, ctrl);
                        continue;
                    }
                };
                same_out(&what, &p, &r);
                same_key_state(&what);
            }
            reset_keys_and_fields();
        }
    }
}

#[derive(Debug, Clone)]
enum EventOp {
    Key(c_int, bool, u32),
    Char(c_int),
    Clear,
}

fn event_key() -> impl Strategy<Value = c_int> {
    prop_oneof![
        3 => 32..127i32,
        2 => 128..234i32,
        1 => 234..256i32,
        1 => Just(b'`' as c_int),
        1 => Just(b'~' as c_int),
        1 => Just(K_ENTER as c_int),
        1 => Just(K_ALT as c_int),
        1 => Just(K_ESCAPE as c_int),
        2 => console_key().prop_filter("inside keys[]", |k| (0..256).contains(k)),
    ]
}

fn event_op() -> impl Strategy<Value = EventOp> {
    prop_oneof![
        6 => (event_key(), any::<bool>(), any::<u32>()).prop_map(|(k, d, t)| EventOp::Key(k, d, t)),
        3 => prop_oneof![8 => 32..127i32, 1 => 0..32i32, 1 => 127..256i32].prop_map(EventOp::Char),
        1 => Just(EventOp::Clear),
    ]
}

proptest! {
    #![proptest_config(cfg(256))]

    /// CL_KeyEvent / CL_CharEvent / Key_ClearStates: repeats and
    /// anykeydown, the console key, alt-enter, message mode (escape,
    /// enter: the reliable command), the console, bound commands (down and
    /// key-up "+" commands), the unbound message.
    #[test]
    fn key_events(ops in prop::collection::vec(event_op(), 0..40),
                  binds in prop::collection::vec((0..256i32, binding_text()), 0..40),
                  state in prop_oneof![Just(CA_DISCONNECTED), Just(CA_CONNECTED), Just(CA_ACTIVE)],
                  catchers in prop_oneof![Just(0), Just(KEYCATCH_CONSOLE), Just(KEYCATCH_MESSAGE), Just(KEYCATCH_CONSOLE | KEYCATCH_MESSAGE)],
                  chat_team in any::<bool>(), player in prop_oneof![Just(-1), 0..64i32]) {
        let _g = init();
        unsafe {
            reset_console();
            reset_keys_and_fields();
            clear_bindings();
            for (k, b) in &binds {
                let c = CString::new(b.as_str()).unwrap();
                Key_SetBinding(*k, c.as_ptr());
                ref_Key_SetBinding(*k, c.as_ptr());
            }
            both!(p_cls, ref_cls.state = state);
            both!(p_cls, ref_cls.keyCatchers = catchers);
            both!(p_chat_team, ref_chat_team = chat_team as qboolean);
            both!(p_chat_playerNum, ref_chat_playerNum = player);
            print_both("first print", b"init\n");
            for (i, op) in ops.iter().enumerate() {
                let what = format!("op {i} {op:?}");
                let (p, r) = match *op {
                    EventOp::Key(k, down, time) => {
                        // escape outside message mode goes to the UI/cgame VMs
                        if k == K_ESCAPE as c_int && down && (p_cls!().keyCatchers & KEYCATCH_MESSAGE) == 0 {
                            continue;
                        }
                        (side(|| CL_KeyEvent(k, down as c_int, time)), side(|| ref_CL_KeyEvent(k, down as c_int, time)))
                    }
                    EventOp::Char(ch) => (side(|| CL_CharEvent(ch)), side(|| ref_CL_CharEvent(ch))),
                    EventOp::Clear => (side(|| Key_ClearStates()), side(|| ref_Key_ClearStates())),
                };
                assert_eq!(p.log, r.log, "{what}: log (port left, C right)");
                assert_eq!(p.cbuf, r.cbuf, "{what}: command buffer (port left, C right)");
                same_key_state(&what);
            }
            clear_bindings();
            reset_keys_and_fields();
        }
    }
}

/// A "+" binding's key-up commands carry the key event's time, as the
/// key-down ones do (the C passed the address of libc's time(): both sides
/// have the fix). A command after them runs again on the key up (id's).
#[test]
fn key_up_time() {
    let _g = init();
    unsafe {
        reset_console();
        reset_keys_and_fields();
        clear_bindings();
        let k = b'w' as c_int;
        Key_SetBinding(k, c"+forward;+moveup;echo x".as_ptr());
        ref_Key_SetBinding(k, c"+forward;+moveup;echo x".as_ptr());
        both!(p_cls, ref_cls.state = CA_ACTIVE);
        both!(p_cls, ref_cls.keyCatchers = 0);
        for (down, time, want) in [
            (1, 1234u32, "+forward 119 1234\n+moveup 119 1234\necho x\n"),
            (0, 4321u32, "-forward 119 4321\n-moveup 119 4321\necho x\n"),
            (1, 7, "+forward 119 7\n+moveup 119 7\necho x\n"),
            (0, u32::MAX, "-forward 119 -1\n-moveup 119 -1\necho x\n"),
        ] {
            let p = side(|| CL_KeyEvent(k, down, time));
            let r = side(|| ref_CL_KeyEvent(k, down, time));
            assert_eq!(p.cbuf, want, "down {down} time {time} (port)");
            assert_eq!(r.cbuf, want, "down {down} time {time} (C)");
        }
        clear_bindings();
        reset_keys_and_fields();
    }
}

/// The unbound-key message around its bound (key >= 200), every key
/// pressed and released once with no binding, in game with no catcher.
#[test]
fn unbound_keys() {
    let _g = init();
    unsafe {
        reset_console();
        reset_keys_and_fields();
        clear_bindings();
        both!(p_cls, ref_cls.state = CA_ACTIVE);
        both!(p_cls, ref_cls.keyCatchers = 0);
        print_both("first print", b"init\n");
        for k in 128..256 {
            for down in [1, 0] {
                let what = format!("key {k} down {down}");
                let p = side(|| CL_KeyEvent(k, down, 1234));
                let r = side(|| ref_CL_KeyEvent(k, down, 1234));
                same_out(&what, &p, &r);
                same_key_state(&what);
            }
        }
        reset_keys_and_fields();
    }
}

#[derive(Debug, Clone)]
enum MessageOp {
    Type(c_int),
    Key(c_int),
    /// messagemode / messagemode2 (opens the chat line again)
    Mode(bool),
}

proptest! {
    #![proptest_config(cfg(256))]

    /// Message_Key: escape, enter (tell / say_team / say as a reliable
    /// command, only when active and the line is not empty) and editing.
    #[test]
    fn message_key(ops in prop::collection::vec(prop_oneof![
                       5 => prop_oneof![8 => 32..127i32, 1 => 0..32i32].prop_map(MessageOp::Type),
                       3 => prop_oneof![Just(K_ENTER as c_int), Just(K_KP_ENTER as c_int), Just(K_ESCAPE as c_int),
                                        field_key()].prop_map(MessageOp::Key),
                       1 => any::<bool>().prop_map(MessageOp::Mode),
                   ], 0..40),
                   state in prop_oneof![Just(CA_CONNECTED), Just(CA_ACTIVE)],
                   chat_team in any::<bool>(), player in prop_oneof![Just(-1), 0..64i32]) {
        let _g = init();
        unsafe {
            reset_console();
            reset_keys_and_fields();
            both!(p_cls, ref_cls.state = state);
            both!(p_cls, ref_cls.keyCatchers = KEYCATCH_MESSAGE);
            both!(p_chat_team, ref_chat_team = chat_team as qboolean);
            both!(p_chat_playerNum, ref_chat_playerNum = player);
            print_both("first print", b"init\n");
            for (i, op) in ops.iter().enumerate() {
                let what = format!("op {i} {op:?}");
                let (p, r) = match *op {
                    MessageOp::Type(ch) => (
                        side(|| Field_CharEvent(&mut p_chatField!(), p_key_overstrikeMode!(), ch)),
                        side(|| ref_Field_CharEvent(addr_of_mut!(ref_chatField), ch)),
                    ),
                    MessageOp::Key(k) => (side(|| Message_Key(k)), side(|| ref_Message_Key(k))),
                    MessageOp::Mode(team) => {
                        both!(p_cls, ref_cls.keyCatchers = 0);
                        if team {
                            (side(|| Con_MessageMode2_f()), side(|| ref_Con_MessageMode2_f()))
                        } else {
                            (side(|| Con_MessageMode_f()), side(|| ref_Con_MessageMode_f()))
                        }
                    }
                };
                same_out(&what, &p, &r);
                same_key_state(&what);
            }
            reset_keys_and_fields();
        }
    }
}

// ---------------------------------------------------------------------------
// the screen helpers

fn finite() -> impl Strategy<Value = f32> {
    prop_oneof![-2000.0f32..2000.0, Just(0.0f32), any::<f32>()]
}

proptest! {
    #![proptest_config(cfg(1024))]

    #[test]
    fn adjust_from_640(w in -10..4000i32, h in -10..3000i32, v in prop::array::uniform4(finite()),
                       which in prop::array::uniform4(any::<bool>())) {
        let _g = init();
        unsafe {
            both!(p_cls, ref_cls.glconfig.vidWidth = w);
            both!(p_cls, ref_cls.glconfig.vidHeight = h);
            let mut a = v;
            let mut b = v;
            let pa: Vec<*mut f32> = (0..4).map(|i| if which[i] { addr_of_mut!(a[i]) } else { null_mut() }).collect();
            let pb: Vec<*mut f32> = (0..4).map(|i| if which[i] { addr_of_mut!(b[i]) } else { null_mut() }).collect();
            SCR_AdjustFrom640(pa[0], pa[1], pa[2], pa[3]);
            ref_SCR_AdjustFrom640(pb[0], pb[1], pb[2], pb[3]);
            for i in 0..4 {
                prop_assert_eq!(a[i].to_bits(), b[i].to_bits(), "component {}", i);
            }
        }
    }
}

/// strings with color codes, high bytes, blanks
fn draw_text() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(
        prop_oneof![
            6 => (33u8..127).prop_map(|c| vec![c]),
            2 => Just(b" ".to_vec()),
            2 => (1u8..=255).prop_map(|c| vec![b'^', c]),
            1 => Just(b"^^".to_vec()),
            1 => (1u8..=255).prop_map(|c| vec![c]),
        ],
        0..40,
    )
    .prop_map(|v| v.concat())
}

proptest! {
    #![proptest_config(cfg(512))]

    /// the string and character drawing, filled rects, pictures
    #[test]
    fn draw_strings(text in draw_text(), x in -100..800i32, y in -100..600i32, size in prop_oneof![Just(8.0f32), Just(16.0f32), 0.5f32..40.0],
                    color in prop::array::uniform4(0.0f32..1.0), force in any::<bool>(), ch in any::<i32>(),
                    vid in (1..2600i32, 1..1700i32), rect in prop::array::uniform4(finite()), shader in any::<i32>(),
                    name in "[a-z/]{1,20}") {
        let _g = init();
        unsafe {
            both!(p_cls, ref_cls.glconfig.vidWidth = vid.0);
            both!(p_cls, ref_cls.glconfig.vidHeight = vid.1);
            both!(p_cls, ref_cls.charSetShader = shader);
            both!(p_cls, ref_cls.whiteShader = shader ^ 1);
            let t = cbytes(&text);
            let s = t.as_ptr() as *const c_char;
            let mut ca = color;
            let mut cb = color;
            let n = CString::new(name).unwrap();
            let p = side(|| {
                SCR_DrawSmallStringExt(x, y, s, ca.as_mut_ptr(), force as c_int);
                SCR_DrawStringExt(q3cl::cl_main::CLIENT.get(), x, y, size, s, ca.as_mut_ptr(), force as c_int);
                SCR_DrawBigString(x, y, s, color[3]);
                SCR_DrawSmallChar(x, y, ch);
                SCR_FillRect(rect[0], rect[1], rect[2], rect[3], color.as_ptr());
                SCR_DrawPic(rect[0], rect[1], rect[2], rect[3], shader);
                SCR_DrawNamedPic(q3cl::cl_main::CLIENT.get(), rect[0], rect[1], rect[2], rect[3], n.as_ptr());
            });
            let r = side(|| {
                ref_SCR_DrawSmallStringExt(x, y, s, cb.as_mut_ptr(), force as c_int);
                ref_SCR_DrawStringExt(x, y, size, s, cb.as_mut_ptr(), force as c_int);
                ref_SCR_DrawBigString(x, y, s, color[3]);
                ref_SCR_DrawSmallChar(x, y, ch);
                ref_SCR_FillRect(rect[0], rect[1], rect[2], rect[3], color.as_ptr());
                ref_SCR_DrawPic(rect[0], rect[1], rect[2], rect[3], shader);
                ref_SCR_DrawNamedPic(rect[0], rect[1], rect[2], rect[3], n.as_ptr());
            });
            same_out("drawing", &p, &r);
        }
    }

    /// SCR_DebugGraph's samples and SCR_DrawDebugGraph
    #[test]
    fn debug_graph(samples in prop::collection::vec((prop_oneof![-1000.0f32..1000.0, any::<f32>()], any::<i32>()), 0..1500),
                   height in 1..100i32, scale in -5..6i32, shift in -50..50i32, vid in (1..1300i32, 1..1000i32)) {
        let _g = init();
        unsafe {
            for (v, c) in &samples {
                SCR_DebugGraph(*v, *c);
                ref_SCR_DebugGraph(*v, *c);
            }
            prop_assert_eq!((*q3cl::cl_main::CLIENT.as_ptr()).graphCurrent, *ref_scr_graph_current());
            let rv = std::slice::from_raw_parts(ref_scr_graph_values(), 1024);
            for i in 0..1024 {
                prop_assert_eq!((*q3cl::cl_main::CLIENT.as_ptr()).graphValues[i].value.to_bits(), rv[i].value.to_bits(), "values[{}].value", i);
                prop_assert_eq!((*q3cl::cl_main::CLIENT.as_ptr()).graphValues[i].color, rv[i].color, "values[{}].color", i);
            }
            prop_assert!(p_cl_graphheight.as_ptr() == ref_cl_graphheight);
            set_cvar("graphheight", &height.to_string());
            set_cvar("graphscale", &scale.to_string());
            set_cvar("graphshift", &shift.to_string());
            both!(p_cls, ref_cls.glconfig.vidWidth = vid.0);
            both!(p_cls, ref_cls.glconfig.vidHeight = vid.1);
            let p = side(|| SCR_DrawDebugGraph());
            let r = side(|| ref_SCR_DrawDebugGraph());
            same_out("SCR_DrawDebugGraph", &p, &r);
            set_cvar("graphheight", "32");
            set_cvar("graphscale", "1");
            set_cvar("graphshift", "0");
        }
    }

    /// SCR_UpdateScreen with no UI loaded: the frame, the wide-screen
    /// clear, the developer message
    #[test]
    fn update_screen(state in prop_oneof![Just(CA_DISCONNECTED), Just(CA_CONNECTED), Just(CA_LOADING), Just(CA_ACTIVE)],
                     stereo in any::<bool>(), speeds in any::<bool>(), vid in (1..2600i32, 1..1700i32)) {
        let _g = init();
        unsafe {
            both!(p_cls, ref_cls.state = state);
            both!(p_cls, ref_cls.glconfig.stereoEnabled = stereo as qboolean);
            both!(p_cls, ref_cls.glconfig.vidWidth = vid.0);
            both!(p_cls, ref_cls.glconfig.vidHeight = vid.1);
            set_cvar("com_speeds", if speeds { "1" } else { "0" });
            let p = side(|| SCR_UpdateScreen());
            let r = side(|| ref_SCR_UpdateScreen());
            same_out("SCR_UpdateScreen", &p, &r);
            set_cvar("com_speeds", "0");
        }
    }
}

#[test]
fn graph_accessors_reach_the_c() {
    let _g = init();
    unsafe {
        let before = *ref_scr_graph_current();
        ref_SCR_DebugGraph(1.5, 3);
        assert_eq!(*ref_scr_graph_current(), before.wrapping_add(1));
        SCR_DebugGraph(1.5, 3);
        assert_eq!((*q3cl::cl_main::CLIENT.as_ptr()).graphCurrent, *ref_scr_graph_current());
        let _ = addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).graphValues);
    }
}
