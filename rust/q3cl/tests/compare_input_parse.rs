//! cl_input.c, cl_net_chan.c and cl_parse.c, port against the C
//! (q3ref-client, `ref_*`): the button commands and CL_KeyState, building
//! the usercmds (keyboard, mouse, joystick, angles), sending the command
//! packet (CL_SendCmd down to the logged Sys_SendPacket), the netchan
//! scrambling and CL_Netchan_Process/Transmit, and parsing server messages
//! (commands, snapshots with delta entities, download blocks) built with
//! qcommon's MSG_Write*, and CL_SystemInfoChanged.
//!
//! Both sides share rust/qcommon (cvars, Cmd_Argv, MSG_*, Netchan_*): the
//! cvars each side reads are set again before each side runs, and the
//! cvar pointers of both sides point at the same cvars.
//!
//! Not covered: CL_ParseGamestate (it goes on into CL_ClearState and
//! CL_InitDownloads, which start the cgame), CL_ParseDownload with a
//! download open (it opens files), Com_Error paths.

mod common;

use q3shared::cvar::CvarRef;
use std::ffi::{c_char, c_int, CString};
use std::ptr::{addr_of, addr_of_mut, copy_nonoverlapping, write_bytes};
use std::sync::{MutexGuard, Once};

use common::*;
use proptest::collection::vec;
use proptest::prelude::*;
use q3cl::cl_input as pin;

/// The port's cl_input.c globals, as a place
macro_rules! pi {
    () => {
        (*pin::INPUT.as_ptr())
    };
}
use q3cl::cl_main as pmain;
use q3cl::cl_net_chan as pnet;
use q3cl::cl_parse as pparse;
use qcommon::msg::{
    MSG_Bitstream, MSG_WriteBits, MSG_WriteByte, MSG_WriteDeltaEntity, MSG_WriteDeltaPlayerstate, MSG_WriteLong, MSG_WriteShort,
    MSG_WriteString,
};

extern "C" {
    // rust/qcommon, shared by both sides
    static mut com_frameTime: c_int;
    static mut com_sv_running: *mut cvar_t;
    fn Netchan_Init(port: c_int);
    fn Netchan_Setup(sock: netsrc_t, chan: *mut netchan_t, adr: netadr_t, qport: c_int);
    fn Cmd_TokenizeString(text: *const c_char);
    fn Cvar_VariableString(name: *const c_char) -> *mut c_char;
    fn Cvar_VariableIntegerValue(name: *const c_char) -> c_int;
    fn MSG_Init(buf: *mut msg_t, data: *mut u8, length: c_int);

    // the oracle: cl_main.c's and cl_keys.c's state
    static mut ref_cl: clientActive_t;
    static mut ref_clc: clientConnection_t;
    static mut ref_cls: clientStatic_t;
    static mut ref_anykeydown: qboolean;
    static mut ref_cl_nodelta: *mut cvar_t;
    static mut ref_cl_debugMove: *mut cvar_t;
    static mut ref_cl_maxpackets: *mut cvar_t;
    static mut ref_cl_packetdup: *mut cvar_t;
    static mut ref_cl_showSend: *mut cvar_t;
    static mut ref_cl_sensitivity: *mut cvar_t;
    static mut ref_cl_mouseAccel: *mut cvar_t;
    static mut ref_cl_showMouseRate: *mut cvar_t;
    static mut ref_m_pitch: *mut cvar_t;
    static mut ref_m_yaw: *mut cvar_t;
    static mut ref_m_forward: *mut cvar_t;
    static mut ref_m_side: *mut cvar_t;
    static mut ref_m_filter: *mut cvar_t;
    static mut ref_cl_freelook: *mut cvar_t;
    static mut ref_cl_shownet: *mut cvar_t;

    // cl_input.c
    static mut ref_frame_msec: u32;
    static mut ref_old_com_frameTime: c_int;
    static mut ref_in_left: kbutton_t;
    static mut ref_in_right: kbutton_t;
    static mut ref_in_forward: kbutton_t;
    static mut ref_in_back: kbutton_t;
    static mut ref_in_lookup: kbutton_t;
    static mut ref_in_lookdown: kbutton_t;
    static mut ref_in_moveleft: kbutton_t;
    static mut ref_in_moveright: kbutton_t;
    static mut ref_in_strafe: kbutton_t;
    static mut ref_in_speed: kbutton_t;
    static mut ref_in_up: kbutton_t;
    static mut ref_in_down: kbutton_t;
    static mut ref_in_buttons: [kbutton_t; 16];
    static mut ref_in_mlooking: qboolean;
    static mut ref_cl_yawspeed: *mut cvar_t;
    static mut ref_cl_pitchspeed: *mut cvar_t;
    static mut ref_cl_run: *mut cvar_t;
    static mut ref_cl_anglespeedkey: *mut cvar_t;
    fn ref_IN_KeyDown(b: *mut kbutton_t);
    fn ref_IN_KeyUp(b: *mut kbutton_t);
    fn ref_CL_KeyState(key: *mut kbutton_t) -> f32;
    fn ref_CL_MouseEvent(dx: c_int, dy: c_int, time: c_int);
    fn ref_CL_JoystickEvent(axis: c_int, value: c_int, time: c_int);
    fn ref_CL_CreateNewCommands();
    fn ref_CL_CreateCmd() -> usercmd_t;
    fn ref_CL_SendCmd();

    // cl_net_chan.c (and the accessors in cl_net_chan_ref.c)
    static mut ref_newsize: c_int;
    fn ref_CL_Netchan_Encode_acc(msg: *mut msg_t);
    fn ref_CL_Netchan_Decode_acc(msg: *mut msg_t);
    fn ref_CL_Netchan_Process(chan: *mut netchan_t, msg: *mut msg_t) -> c_int;
    fn ref_CL_Netchan_Transmit(chan: *mut netchan_t, msg: *mut msg_t);

    // cl_parse.c
    static mut ref_cl_connectedToPureServer: c_int;
    fn ref_CL_ParseServerMessage(msg: *mut msg_t);
    fn ref_CL_SystemInfoChanged();
}

/// The button commands, port and C, in the C's order.
macro_rules! commands {
    ($($p:ident $r:ident),* $(,)?) => {
        extern "C" { $(fn $r();)* }
        fn command_table() -> Vec<(&'static str, unsafe extern "C" fn(), unsafe extern "C" fn())> {
            vec![$((stringify!($p), pin::$p as unsafe extern "C" fn(), $r as unsafe extern "C" fn())),*]
        }
    };
}

commands! {
    IN_UpDown ref_IN_UpDown, IN_UpUp ref_IN_UpUp, IN_DownDown ref_IN_DownDown, IN_DownUp ref_IN_DownUp,
    IN_LeftDown ref_IN_LeftDown, IN_LeftUp ref_IN_LeftUp, IN_RightDown ref_IN_RightDown, IN_RightUp ref_IN_RightUp,
    IN_ForwardDown ref_IN_ForwardDown, IN_ForwardUp ref_IN_ForwardUp, IN_BackDown ref_IN_BackDown,
    IN_BackUp ref_IN_BackUp, IN_LookupDown ref_IN_LookupDown, IN_LookupUp ref_IN_LookupUp,
    IN_LookdownDown ref_IN_LookdownDown, IN_LookdownUp ref_IN_LookdownUp, IN_MoveleftDown ref_IN_MoveleftDown,
    IN_MoveleftUp ref_IN_MoveleftUp, IN_MoverightDown ref_IN_MoverightDown, IN_MoverightUp ref_IN_MoverightUp,
    IN_SpeedDown ref_IN_SpeedDown, IN_SpeedUp ref_IN_SpeedUp, IN_StrafeDown ref_IN_StrafeDown,
    IN_StrafeUp ref_IN_StrafeUp,
    IN_Button0Down ref_IN_Button0Down, IN_Button0Up ref_IN_Button0Up, IN_Button1Down ref_IN_Button1Down,
    IN_Button1Up ref_IN_Button1Up, IN_Button2Down ref_IN_Button2Down, IN_Button2Up ref_IN_Button2Up,
    IN_Button3Down ref_IN_Button3Down, IN_Button3Up ref_IN_Button3Up, IN_Button4Down ref_IN_Button4Down,
    IN_Button4Up ref_IN_Button4Up, IN_Button5Down ref_IN_Button5Down, IN_Button5Up ref_IN_Button5Up,
    IN_Button6Down ref_IN_Button6Down, IN_Button6Up ref_IN_Button6Up, IN_Button7Down ref_IN_Button7Down,
    IN_Button7Up ref_IN_Button7Up, IN_Button8Down ref_IN_Button8Down, IN_Button8Up ref_IN_Button8Up,
    IN_Button9Down ref_IN_Button9Down, IN_Button9Up ref_IN_Button9Up, IN_Button10Down ref_IN_Button10Down,
    IN_Button10Up ref_IN_Button10Up, IN_Button11Down ref_IN_Button11Down, IN_Button11Up ref_IN_Button11Up,
    IN_Button12Down ref_IN_Button12Down, IN_Button12Up ref_IN_Button12Up, IN_Button13Down ref_IN_Button13Down,
    IN_Button13Up ref_IN_Button13Up, IN_Button14Down ref_IN_Button14Down, IN_Button14Up ref_IN_Button14Up,
    IN_Button15Down ref_IN_Button15Down, IN_Button15Up ref_IN_Button15Up,
    IN_ButtonDown ref_IN_ButtonDown, IN_ButtonUp ref_IN_ButtonUp,
    IN_MLookDown ref_IN_MLookDown, IN_MLookUp ref_IN_MLookUp, IN_CenterView ref_IN_CenterView,
}

fn cfg(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

static INIT: Once = Once::new();

/// common::setup, then (once) the netchan's cvars and the client cvars
/// both sides read, each side's pointer set to the same cvar.
fn setup() -> MutexGuard<'static, ()> {
    let g = common::setup();
    INIT.call_once(|| unsafe {
        Netchan_Init(0x1234);
        if com_sv_running.is_null() {
            com_sv_running = Cvar_Get(c"sv_running".as_ptr(), c"0".as_ptr(), 0);
        }
        macro_rules! bind {
            ($($name:literal $def:literal => $port:expr, $oracle:ident;)*) => {$(
                let v = Cvar_Get(concat!($name, "\0").as_ptr() as *const c_char,
                                 concat!($def, "\0").as_ptr() as *const c_char, 0);
                $port.set(CvarRef::from_ptr(v));
                $oracle = v;
            )*};
        }
        bind! {
            "cl_yawspeed" "140" => pin::cl_yawspeed, ref_cl_yawspeed;
            "cl_pitchspeed" "140" => pin::cl_pitchspeed, ref_cl_pitchspeed;
            "cl_run" "1" => pin::cl_run, ref_cl_run;
            "cl_anglespeedkey" "1.5" => pin::cl_anglespeedkey, ref_cl_anglespeedkey;
            "cl_nodelta" "0" => pmain::cl_nodelta, ref_cl_nodelta;
            "cl_debugMove" "0" => pmain::cl_debugMove, ref_cl_debugMove;
            "cl_maxpackets" "30" => pmain::cl_maxpackets, ref_cl_maxpackets;
            "cl_packetdup" "1" => pmain::cl_packetdup, ref_cl_packetdup;
            "cl_showSend" "0" => pmain::cl_showSend, ref_cl_showSend;
            "sensitivity" "5" => pmain::cl_sensitivity, ref_cl_sensitivity;
            "cl_mouseAccel" "0" => pmain::cl_mouseAccel, ref_cl_mouseAccel;
            "cl_showmouserate" "0" => pmain::cl_showMouseRate, ref_cl_showMouseRate;
            "m_pitch" "0.022" => pmain::m_pitch, ref_m_pitch;
            "m_yaw" "0.022" => pmain::m_yaw, ref_m_yaw;
            "m_forward" "0.25" => pmain::m_forward, ref_m_forward;
            "m_side" "0.25" => pmain::m_side, ref_m_side;
            "m_filter" "0" => pmain::m_filter, ref_m_filter;
            "cl_freelook" "1" => pmain::cl_freelook, ref_cl_freelook;
            "cl_shownet" "0" => pmain::cl_shownet, ref_cl_shownet;
        }
    });
    g
}

fn cstring(s: &str) -> CString {
    CString::new(s).unwrap()
}

/// A C string's value of a cvar ("" if there is none).
fn cvar_string(name: &str) -> String {
    let n = cstring(name);
    unsafe { cstr(Cvar_VariableString(n.as_ptr())) }
}

/// Both sides' `cl` cleared, then the port's copied to the C's after `f`
/// set it up.
unsafe fn load_cl(f: impl FnOnce(&mut clientActive_t)) {
    write_bytes(addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cl), 0, 1);
    f(&mut *addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cl));
    copy_nonoverlapping(addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl), addr_of_mut!(ref_cl), 1);
}

/// The same for `clc`.
unsafe fn load_clc(f: impl FnOnce(&mut clientConnection_t)) {
    write_bytes(addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).clc), 0, 1);
    f(&mut *addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).clc));
    copy_nonoverlapping(addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).clc), addr_of_mut!(ref_clc), 1);
}

/// What the ui and cgame see of the client (common::client_view: the
/// usercmds, snapshots, gamestate ...); cl byte for byte in state mode.
unsafe fn same_cl(what: &str) {
    same_view(what, true);
    assert_state(&format!("{what}: cl"), &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl), &*addr_of!(ref_cl));
}
/// What the next packets carry and the server commands (common::net_view);
/// clc byte for byte in state mode.
unsafe fn same_clc(what: &str) {
    same_net(what);
    assert_state(&format!("{what}: clc"), &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).clc), &*addr_of!(ref_clc));
}

/// Every kbutton_t, port and C.
unsafe fn buttons() -> Vec<(*mut kbutton_t, *mut kbutton_t)> {
    let mut v = vec![
        (addr_of_mut!(pi!().in_left), addr_of_mut!(ref_in_left)),
        (addr_of_mut!(pi!().in_right), addr_of_mut!(ref_in_right)),
        (addr_of_mut!(pi!().in_forward), addr_of_mut!(ref_in_forward)),
        (addr_of_mut!(pi!().in_back), addr_of_mut!(ref_in_back)),
        (addr_of_mut!(pi!().in_lookup), addr_of_mut!(ref_in_lookup)),
        (addr_of_mut!(pi!().in_lookdown), addr_of_mut!(ref_in_lookdown)),
        (addr_of_mut!(pi!().in_moveleft), addr_of_mut!(ref_in_moveleft)),
        (addr_of_mut!(pi!().in_moveright), addr_of_mut!(ref_in_moveright)),
        (addr_of_mut!(pi!().in_strafe), addr_of_mut!(ref_in_strafe)),
        (addr_of_mut!(pi!().in_speed), addr_of_mut!(ref_in_speed)),
        (addr_of_mut!(pi!().in_up), addr_of_mut!(ref_in_up)),
        (addr_of_mut!(pi!().in_down), addr_of_mut!(ref_in_down)),
    ];
    for i in 0..16 {
        v.push((addr_of_mut!(pi!().in_buttons[i]), addr_of_mut!(ref_in_buttons[i])));
    }
    v
}

/// The kbutton_t's and the input timing state: state mode only (what they
/// do shows in CL_KeyState, the usercmds and the view angles)
unsafe fn same_buttons(what: &str) {
    if !state() {
        return;
    }
    for (i, (p, r)) in buttons().into_iter().enumerate() {
        assert_same(&format!("{what}: button {i}"), &*p, &*r);
    }
    let (pm, rm) = (pi!().in_mlooking, ref_in_mlooking);
    assert_eq!(pm, rm, "{what}: in_mlooking");
    let (pf, rf) = (pi!().frame_msec, ref_frame_msec);
    assert_eq!(pf, rf, "{what}: frame_msec");
    let (po, ro) = (pi!().old_com_frameTime, ref_old_com_frameTime);
    assert_eq!(po, ro, "{what}: old_com_frameTime");
}

type Kb = (i32, i32, u32, u32, u32, u32);

fn kb() -> impl Strategy<Value = Kb> {
    (0..3i32, 0..3i32, prop_oneof![Just(0u32), 1..5000u32], 0..300u32, 0..2u32, 0..2u32)
}

fn to_kb(k: Kb) -> kbutton_t {
    kbutton_t { down: [k.0, k.1], downtime: k.2, msec: k.3, active: k.4, wasPressed: k.5 }
}

unsafe fn load_buttons(kbs: &[Kb]) {
    for (i, (p, r)) in buttons().into_iter().enumerate() {
        *p = to_kb(kbs.get(i).copied().unwrap_or_default());
        *r = *p;
    }
}

/// Logs of the port and of the C, each after `prep` (the shared state both
/// read: cvars, com_frameTime ...).
fn both(prep: &dyn Fn(), port: impl FnOnce(), oracle: impl FnOnce()) -> (String, String) {
    prep();
    take_log();
    port();
    let p = take_log();
    prep();
    take_log();
    oracle();
    let c = take_log();
    (p, c)
}

// ---------------------------------------------------------------------------
// the button commands and CL_KeyState

#[derive(Debug, Clone)]
enum KeyOp {
    /// command index, argv(1) (the key, none when typed at the console), argv(2) (the time)
    Command(usize, Option<i32>, i32),
    /// IN_KeyDown/IN_KeyUp on a button directly
    Direct(bool, usize, Option<i32>, i32),
    /// CL_KeyState(button) at com_frameTime with frame_msec
    State(usize, i32, u32),
}

fn key_op() -> impl Strategy<Value = KeyOp> {
    prop_oneof![
        3 => (0..61usize, prop::option::weighted(0.9, 0..4i32), 0..3000i32).prop_map(|(c, k, t)| KeyOp::Command(c, k, t)),
        1 => (any::<bool>(), 0..28usize, prop::option::weighted(0.9, 0..4i32), 0..3000i32)
            .prop_map(|(d, b, k, t)| KeyOp::Direct(d, b, k, t)),
        2 => (0..28usize, 0..4000i32, prop_oneof![Just(0u32), 1..60u32]).prop_map(|(b, f, m)| KeyOp::State(b, f, m)),
    ]
}

fn tokenize(k: Option<i32>, t: i32) {
    let s = match k {
        Some(k) => format!("+cmd {k} {t}"),
        None => "+cmd".to_string(),
    };
    let s = cstring(&s);
    unsafe { Cmd_TokenizeString(s.as_ptr()) }
}

proptest! {
    #![proptest_config(cfg(200))]

    #[test]
    fn key_buttons(start in vec(kb(), 28), delta_pitch in -70000..70000i32, freelook in 0..2i32,
                   frame in 0..60u32, ops in vec(key_op(), 1..40)) {
        let _g = setup();
        unsafe {
            load_buttons(&start);
            load_cl(|cl| cl.snap.ps.delta_angles[PITCH as usize] = delta_pitch);
            pi!().in_mlooking = 0;
            ref_in_mlooking = 0;
            pi!().frame_msec = frame;
            ref_frame_msec = frame;
            set_cvar("cl_freelook", &freelook.to_string());
            let table = command_table();
            let btn = buttons();
            for (n, op) in ops.iter().enumerate() {
                let what = format!("op {n} {op:?}");
                match *op {
                    KeyOp::Command(c, k, t) => {
                        tokenize(k, t);
                        take_log();
                        (table[c].1)();
                        let p = take_log();
                        (table[c].2)();
                        let r = take_log();
                        prop_assert_eq!(p, r, "{} ({}): log", what, table[c].0);
                    }
                    KeyOp::Direct(down, b, k, t) => {
                        tokenize(k, t);
                        take_log();
                        if down { pin::IN_KeyDown(&mut *{ btn[b].0 }) } else { pin::IN_KeyUp(&mut *{ btn[b].0 }, pi!().frame_msec) }
                        let p = take_log();
                        if down { ref_IN_KeyDown(btn[b].1) } else { ref_IN_KeyUp(btn[b].1) }
                        let r = take_log();
                        prop_assert_eq!(p, r, "{}: log", what);
                    }
                    KeyOp::State(b, f, m) => {
                        com_frameTime = f;
                        pi!().frame_msec = m;
                        ref_frame_msec = m;
                        let p = pin::CL_KeyState(&mut *{ btn[b].0 }, pi!().frame_msec);
                        let r = ref_CL_KeyState(btn[b].1);
                        prop_assert_eq!(p.to_bits(), r.to_bits(), "{}: CL_KeyState ({} / {})", what, p, r);
                    }
                }
                same_buttons(&what);
                let (pv, rv) = ((*q3cl::cl_main::CLIENT.as_ptr()).cl.viewangles, ref_cl.viewangles);
                prop_assert_eq!(pv.map(f32::to_bits), rv.map(f32::to_bits), "{}: viewangles", what);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// building the usercmd: CL_CreateNewCommands, CL_CreateCmd

#[derive(Debug, Clone)]
enum InEvent {
    Mouse(i32, i32),
    Joy(i32, i32),
    MLookDown,
    MLookUp,
    CenterView,
}

fn in_event() -> impl Strategy<Value = InEvent> {
    prop_oneof![
        3 => (-300..300i32, -300..300i32).prop_map(|(x, y)| InEvent::Mouse(x, y)),
        2 => (0..6i32, -300..300i32).prop_map(|(a, v)| InEvent::Joy(a, v)),
        1 => Just(InEvent::MLookDown),
        1 => Just(InEvent::MLookUp),
        1 => Just(InEvent::CenterView),
    ]
}

#[derive(Debug, Clone)]
struct InputCase {
    buttons: Vec<Kb>,
    /// cl_yawspeed cl_pitchspeed cl_anglespeedkey sensitivity cl_mouseAccel m_pitch m_yaw m_side m_forward
    speeds: [f32; 9],
    /// cl_run m_filter cl_showmouserate cl_freelook cl_debugMove
    flags: [i32; 5],
    viewangles: [f32; 3],
    delta_pitch: i32,
    mouse: [i32; 4],
    mouse_index: i32,
    joy: [i32; 6],
    weapon: i32,
    sens: f32,
    server_time: i32,
    frametime: i32,
    catchers: i32,
    state: u32,
    frame_time: i32,
    since: i32,
    anykey: u32,
    mlooking: u32,
    events: Vec<InEvent>,
}

fn input_case() -> impl Strategy<Value = InputCase> {
    (
        (
            vec(kb(), 28),
            prop::array::uniform9(-300.0f32..300.0),
            prop::array::uniform5(0..3i32),
            prop::array::uniform3(-200.0f32..200.0),
            -70000..70000i32,
        ),
        (
            prop::array::uniform4(-400..400i32),
            0..2i32,
            prop::array::uniform6(-200..200i32),
            0..300i32,
            0.0f32..3.0,
            -10000..100000i32,
        ),
        (
            0..300i32,
            prop::sample::select(vec![0, 1, 4, 16, 17]),
            0..10u32,
            0..200000i32,
            prop_oneof![Just(0i32), 0..400i32],
            0..2u32,
            0..2u32,
            vec(in_event(), 0..6),
        ),
    )
        .prop_map(
            |(
                (buttons, speeds, flags, viewangles, delta_pitch),
                (mouse, mouse_index, joy, weapon, sens, server_time),
                (frametime, catchers, state, frame_time, since, anykey, mlooking, events),
            )| InputCase {
                buttons,
                speeds,
                flags,
                viewangles,
                delta_pitch,
                mouse,
                mouse_index,
                joy,
                weapon,
                sens,
                server_time,
                frametime,
                catchers,
                state,
                frame_time,
                since,
                anykey,
                mlooking,
                events,
            },
        )
}

/// The input case's cvars (shared by both sides).
fn input_cvars(c: &InputCase) {
    let names = [
        "cl_yawspeed",
        "cl_pitchspeed",
        "cl_anglespeedkey",
        "sensitivity",
        "cl_mouseAccel",
        "m_pitch",
        "m_yaw",
        "m_side",
        "m_forward",
    ];
    for (n, v) in names.iter().zip(c.speeds.iter()) {
        set_cvar(n, &v.to_string());
    }
    let names = ["cl_run", "m_filter", "cl_showmouserate", "cl_freelook", "cl_debugMove"];
    for (n, v) in names.iter().zip(c.flags.iter()) {
        set_cvar(n, &v.to_string());
    }
    unsafe { com_frameTime = c.frame_time }
}

unsafe fn load_input(c: &InputCase) {
    load_cl(|cl| {
        cl.viewangles = c.viewangles;
        cl.snap.ps.delta_angles[PITCH as usize] = c.delta_pitch;
        cl.mouseDx = [c.mouse[0], c.mouse[1]];
        cl.mouseDy = [c.mouse[2], c.mouse[3]];
        cl.mouseIndex = c.mouse_index;
        cl.joystickAxis = c.joy;
        cl.cgameUserCmdValue = c.weapon;
        cl.cgameSensitivity = c.sens;
        cl.serverTime = c.server_time;
        cl.cmdNumber = c.server_time & 0xff;
    });
    load_buttons(&c.buttons);
    (*q3cl::cl_main::CLIENT.as_ptr()).cls.state = c.state;
    ref_cls.state = c.state;
    (*q3cl::cl_main::CLIENT.as_ptr()).cls.keyCatchers = c.catchers;
    ref_cls.keyCatchers = c.catchers;
    (*q3cl::cl_main::CLIENT.as_ptr()).cls.frametime = c.frametime;
    ref_cls.frametime = c.frametime;
    pi!().old_com_frameTime = c.frame_time - c.since;
    ref_old_com_frameTime = c.frame_time - c.since;
    pi!().frame_msec = c.since as u32;
    ref_frame_msec = c.since as u32;
    (*q3cl::cl_keys::KEYS.as_ptr()).anykeydown = c.anykey as _;
    ref_anykeydown = c.anykey;
    pi!().in_mlooking = c.mlooking;
    ref_in_mlooking = c.mlooking;
}

proptest! {
    #![proptest_config(cfg(300))]

    #[test]
    fn create_commands(c in input_case()) {
        let _g = setup();
        unsafe {
            load_input(&c);
            let prep = || input_cvars(&c);
            let (p, r) = both(
                &prep,
                || {
                    for e in &c.events {
                        match *e {
                            InEvent::Mouse(x, y) => pin::CL_MouseEvent(x, y, 0),
                            InEvent::Joy(a, v) => pin::CL_JoystickEvent(a, v, 0),
                            InEvent::MLookDown => pin::IN_MLookDown(),
                            InEvent::MLookUp => pin::IN_MLookUp(),
                            InEvent::CenterView => pin::IN_CenterView(),
                        }
                    }
                    pin::CL_CreateNewCommands(&mut pi!());
                },
                || {
                    let t = command_table();
                    let find = |n: &str| t.iter().find(|e| e.0 == n).unwrap().2;
                    for e in &c.events {
                        match *e {
                            InEvent::Mouse(x, y) => ref_CL_MouseEvent(x, y, 0),
                            InEvent::Joy(a, v) => ref_CL_JoystickEvent(a, v, 0),
                            InEvent::MLookDown => find("IN_MLookDown")(),
                            InEvent::MLookUp => find("IN_MLookUp")(),
                            InEvent::CenterView => find("IN_CenterView")(),
                        }
                    }
                    ref_CL_CreateNewCommands();
                },
            );
            prop_assert_eq!(p, r, "log");
            same_cl("CL_CreateNewCommands");
            same_buttons("CL_CreateNewCommands");

            // and CL_CreateCmd once more on the state both now have
            let mut pc: usercmd_t = std::mem::zeroed();
            let mut rc: usercmd_t = std::mem::zeroed();
            let (p, r) = both(&prep, || pc = pin::CL_CreateCmd(&mut pi!()), || rc = ref_CL_CreateCmd());
            prop_assert_eq!(p, r, "log (CL_CreateCmd)");
            assert_same("CL_CreateCmd: usercmd", &pc, &rc);
            same_cl("CL_CreateCmd");
            same_buttons("CL_CreateCmd");
        }
    }
}

// ---------------------------------------------------------------------------
// sending: CL_SendCmd (CL_CreateNewCommands, CL_ReadyToSendPacket,
// CL_WritePacket, CL_Netchan_Transmit, the packets in the log)

type Cmd = (i32, [i32; 3], i32, u8, i8, i8, i8);

fn usercmd() -> impl Strategy<Value = Cmd> {
    (
        0..100000i32,
        prop::array::uniform3(0..65536i32),
        0..4096i32,
        any::<u8>(),
        any::<i8>(),
        any::<i8>(),
        any::<i8>(),
    )
}

#[derive(Debug, Clone)]
struct SendCase {
    state: u32,
    realtime: i32,
    since_sent: i32,
    downloading: bool,
    demoplaying: bool,
    loopback: bool,
    lan: i32,
    /// cl_maxpackets cl_packetdup cl_nodelta cl_showSend
    cvars: (i32, i32, i32, i32),
    outgoing: i32,
    out_packets: Vec<(i32, i32, i32)>,
    cmd_number: i32,
    cmds: Vec<Cmd>,
    rel_seq: i32,
    rel_count: i32,
    rel_texts: Vec<String>,
    server_cmd_seq: i32,
    server_cmd_text: String,
    msg_seq: i32,
    snap: (bool, i32, bool),
    checksum_feed: i32,
    frame: (i32, i32),
}

fn send_case() -> impl Strategy<Value = SendCase> {
    (
        (
            prop::sample::select(vec![0u32, 4, 5, 6, 7, 8, 9]),
            0..100000i32,
            0..1500i32,
            prop::bool::weighted(0.2),
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.2),
            0..2i32,
            (0..200i32, -2..8i32, 0..2i32, 0..2i32),
        ),
        (
            1..200i32,
            vec((0..40i32, 0..300i32, 0..100000i32), 32),
            40..100000i32,
            vec(usercmd(), 64),
        ),
        (
            0..1000i32,
            0..6i32,
            vec(prop_oneof![4 => "[ -~]{0,40}", 1 => "[a-z]{600,1000}"], 6),
            0..1000i32,
            "[ -~]{0,60}",
            0..1000i32,
            (any::<bool>(), 0..2i32, prop::bool::weighted(0.2)),
            any::<i32>(),
            (0..200000i32, 0..300i32),
        ),
    )
        .prop_map(
            |(
                (state, realtime, since_sent, downloading, demoplaying, loopback, lan, cvars),
                (outgoing, out_packets, cmd_number, cmds),
                (rel_seq, rel_count, rel_texts, server_cmd_seq, server_cmd_text, msg_seq, snap, checksum_feed, frame),
            )| SendCase {
                state,
                realtime,
                since_sent,
                downloading,
                demoplaying,
                loopback,
                lan,
                cvars,
                outgoing,
                out_packets,
                cmd_number,
                cmds,
                rel_seq,
                rel_count,
                rel_texts,
                server_cmd_seq,
                server_cmd_text,
                msg_seq,
                snap,
                checksum_feed,
                frame,
            },
        )
}

/// Copies `s` into a command slot (cut to the slot, terminated).
fn put_str(slot: &mut [c_char], s: &str) {
    let b = s.as_bytes();
    let n = b.len().min(slot.len() - 1);
    for i in 0..n {
        slot[i] = b[i] as c_char;
    }
    slot[n] = 0;
}

fn server_adr(loopback: bool) -> netadr_t {
    netadr_t {
        type_: if loopback { NA_LOOPBACK } else { NA_IP },
        ip: [10, 0, 0, 2],
        ipx: [0; 10],
        port: 27960u16.to_be(),
    }
}

unsafe fn load_send(c: &SendCase) {
    load_cl(|cl| {
        for (i, &(cmd_back, real_back, server_time)) in c.out_packets.iter().enumerate() {
            cl.outPackets[i].p_cmdNumber = c.cmd_number - cmd_back;
            cl.outPackets[i].p_realtime = c.realtime - real_back;
            cl.outPackets[i].p_serverTime = server_time;
        }
        cl.cmdNumber = c.cmd_number;
        for (i, &(t, a, b, w, f, r, u)) in c.cmds.iter().enumerate() {
            cl.cmds[i] = usercmd_t {
                serverTime: t,
                angles: a,
                buttons: b,
                weapon: w,
                forwardmove: f,
                rightmove: r,
                upmove: u,
            };
        }
        cl.snap.valid = c.snap.0 as qboolean;
        cl.snap.messageNum = c.msg_seq - c.snap.1;
        cl.serverId = c.checksum_feed >> 8;
    });
    load_clc(|clc| {
        Netchan_Setup(NS_CLIENT, &mut clc.netchan, server_adr(c.loopback), 0x1234);
        clc.netchan.outgoingSequence = c.outgoing;
        clc.lastPacketSentTime = c.realtime - c.since_sent;
        if c.downloading {
            put_str(&mut clc.downloadTempName, "q3cl_test.tmp");
        }
        clc.demoplaying = c.demoplaying as qboolean;
        clc.demowaiting = c.snap.2 as qboolean;
        clc.reliableSequence = c.rel_seq;
        clc.reliableAcknowledge = c.rel_seq - c.rel_count;
        for (i, t) in c.rel_texts.iter().enumerate() {
            let slot = ((c.rel_seq - i as i32) & (MAX_RELIABLE_COMMANDS - 1)) as usize;
            put_str(&mut clc.reliableCommands[slot], t);
        }
        clc.serverCommandSequence = c.server_cmd_seq;
        put_str(&mut clc.serverCommands[(c.server_cmd_seq & (MAX_RELIABLE_COMMANDS - 1)) as usize], &c.server_cmd_text);
        clc.serverMessageSequence = c.msg_seq;
        clc.checksumFeed = c.checksum_feed;
    });
    load_buttons(&[]);
    for s in [addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cls), addr_of_mut!(ref_cls)] {
        (*s).state = c.state;
        (*s).keyCatchers = 0;
        (*s).frametime = c.frame.1;
        (*s).realtime = c.realtime;
    }
    pi!().old_com_frameTime = c.frame.0 - c.frame.1;
    ref_old_com_frameTime = c.frame.0 - c.frame.1;
    pi!().frame_msec = 0;
    ref_frame_msec = 0;
    (*q3cl::cl_keys::KEYS.as_ptr()).anykeydown = 0 as _;
    ref_anykeydown = 0;
    pi!().in_mlooking = 0;
    ref_in_mlooking = 0;
}

fn send_cvars(c: &SendCase) {
    set_cvar("cl_maxpackets", &c.cvars.0.to_string());
    set_cvar("cl_packetdup", &c.cvars.1.to_string());
    set_cvar("cl_nodelta", &c.cvars.2.to_string());
    set_cvar("cl_showSend", &c.cvars.3.to_string());
    set_cvar("cl_debugMove", "0");
    unsafe {
        com_frameTime = c.frame.0;
        q3ref_client::shim_lan_address = c.lan;
    }
}

fn clamped_cvars() -> (i32, i32) {
    unsafe { (Cvar_VariableIntegerValue(c"cl_maxpackets".as_ptr()), Cvar_VariableIntegerValue(c"cl_packetdup".as_ptr())) }
}

proptest! {
    #![proptest_config(cfg(300))]

    #[test]
    fn send_commands(c in send_case()) {
        let _g = setup();
        unsafe {
            load_send(&c);
            let prep = || send_cvars(&c);
            let mut pv = (0, 0);
            let mut rv = (0, 0);
            let (p, r) = both(
                &prep,
                || { pin::CL_SendCmd(); pv = clamped_cvars(); },
                || { ref_CL_SendCmd(); rv = clamped_cvars(); },
            );
            prop_assert_eq!(p, r, "log");
            prop_assert_eq!(pv, rv, "cl_maxpackets, cl_packetdup after");
            same_cl("CL_SendCmd");
            same_clc("CL_SendCmd");
            same_buttons("CL_SendCmd");
        }
    }
}

// ---------------------------------------------------------------------------
// cl_net_chan.c

/// A message buffer: MAX_MSGLEN bytes (and a margin, for the Huffman reads
/// past the end) on the heap and a msg_t over them.
struct Buf {
    data: Box<[u8]>,
    msg: msg_t,
}

impl Buf {
    fn new() -> Buf {
        let mut data = vec![0u8; MAX_MSGLEN as usize + 64].into_boxed_slice();
        let mut msg: msg_t = unsafe { std::mem::zeroed() };
        unsafe { MSG_Init(&mut msg, data.as_mut_ptr(), MAX_MSGLEN) };
        Buf { data, msg }
    }

    /// Raw bytes as the message (out of band position fields set by the
    /// caller).
    fn raw(bytes: &[u8]) -> Buf {
        let mut b = Buf::new();
        b.data[..bytes.len()].copy_from_slice(bytes);
        b.msg.cursize = bytes.len() as c_int;
        b
    }

    /// A copy with its own bytes, the msg_t fields kept.
    fn copy(&self) -> Buf {
        let mut data = self.data.clone();
        let mut msg = self.msg;
        msg.data = data.as_mut_ptr();
        Buf { data, msg }
    }

    /// A copy positioned for reading from the start.
    fn reader(&self) -> Buf {
        let mut b = self.copy();
        b.msg.readcount = 0;
        b.msg.bit = 0;
        b
    }
}

fn same_msg(what: &str, p: &Buf, r: &Buf) {
    assert_eq!(
        (p.msg.oob, p.msg.overflowed, p.msg.cursize, p.msg.readcount, p.msg.bit),
        (r.msg.oob, r.msg.overflowed, r.msg.cursize, r.msg.readcount, r.msg.bit),
        "{what}: msg_t (oob, overflowed, cursize, readcount, bit)"
    );
    if let Some(i) = (0..p.data.len()).find(|&i| p.data[i] != r.data[i]) {
        panic!("{what}: data differs at byte {i} (port {:#04x}, C {:#04x})", p.data[i], r.data[i]);
    }
}

/// A small generator for command slots: bytes the key walk treats
/// specially (0, '%', > 127) mixed with text, and old text after the
/// terminator.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn byte(&mut self) -> u8 {
        match self.next() % 8 {
            0 => 0,
            1 => b'%',
            2 => 128 + (self.next() % 128) as u8,
            _ => b' ' + (self.next() % 95) as u8,
        }
    }
}

/// Fills every command slot of the port's clc (some empty, some with text
/// after the terminator), the challenge too.
unsafe fn fill_slots(seed: u64, challenge: i32) {
    load_clc(|clc| {
        let mut g = Lcg(seed);
        clc.challenge = challenge;
        for slots in [&mut clc.serverCommands, &mut clc.reliableCommands] {
            for slot in slots.iter_mut() {
                let len = match g.next() % 4 {
                    0 => 0,
                    1 => (g.next() % 8) as usize,
                    _ => (g.next() % 80) as usize,
                };
                for b in slot.iter_mut().take(len) {
                    *b = g.byte() as c_char;
                }
                if g.next() % 3 == 0 {
                    // stale text after the terminator
                    for b in slot.iter_mut().skip(len + 1).take(40) {
                        *b = g.byte() as c_char;
                    }
                }
            }
        }
    });
}

proptest! {
    #![proptest_config(cfg(300))]

    #[test]
    fn netchan_encode_decode(data in vec(any::<u8>(), 0..300), seed in any::<u64>(), challenge in any::<i32>(),
                             readcount in 0..9i32, oob in 0..2u32) {
        let _g = setup();
        unsafe {
            fill_slots(seed, challenge);
            let mut src = Buf::raw(&data);
            src.msg.readcount = readcount;
            src.msg.bit = readcount * 8;
            src.msg.oob = oob;

            let mut p = src.copy();
            let mut r = src.copy();
            let (lp, lr) = both(&|| {}, || pnet::CL_Netchan_Encode(pmain::CLIENT.get(), &mut p.msg), || ref_CL_Netchan_Encode_acc(&mut r.msg));
            prop_assert_eq!(lp, lr, "log (Encode)");
            same_msg("CL_Netchan_Encode", &p, &r);

            let mut p = src.copy();
            let mut r = src.copy();
            let (lp, lr) = both(&|| {}, || pnet::CL_Netchan_Decode(pmain::CLIENT.get(), &mut p.msg), || ref_CL_Netchan_Decode_acc(&mut r.msg));
            prop_assert_eq!(lp, lr, "log (Decode)");
            same_msg("CL_Netchan_Decode", &p, &r);
            same_clc("encode/decode");
        }
    }

    #[test]
    fn netchan_process(payload in vec(any::<u8>(), 0..300), sequence in 0..60i32, incoming in 0..50i32,
                       showdrop in 0..2i32, seed in any::<u64>(), challenge in any::<i32>()) {
        let _g = setup();
        unsafe {
            fill_slots(seed, challenge);
            let mut packet = sequence.to_le_bytes().to_vec();
            packet.extend_from_slice(&payload);
            let src = Buf::raw(&packet);
            let mut pchan: Box<netchan_t> = Box::new(std::mem::zeroed());
            Netchan_Setup(NS_CLIENT, &mut *pchan, server_adr(false), 0x1234);
            pchan.incomingSequence = incoming;
            let mut rchan = pchan.clone();
            let mut p = src.copy();
            let mut r = src.copy();
            (*q3cl::cl_main::CLIENT.as_ptr()).newsize = 0;
            ref_newsize = 0;
            let mut pret = 0;
            let mut rret = 0;
            let prep = || set_cvar("showdrop", &showdrop.to_string());
            let (lp, lr) = both(
                &prep,
                || pret = pnet::CL_Netchan_Process(&mut *pchan, &mut p.msg),
                || rret = ref_CL_Netchan_Process(&mut *rchan, &mut r.msg),
            );
            prop_assert_eq!(lp, lr, "log");
            prop_assert_eq!(pret, rret, "return");
            let (pn, rn) = ((*q3cl::cl_main::CLIENT.as_ptr()).newsize, ref_newsize);
            prop_assert_eq!(pn, rn, "newsize");
            same_msg("CL_Netchan_Process", &p, &r);
            assert_state("CL_Netchan_Process: chan", &*pchan, &*rchan);
        }
    }

    #[test]
    fn netchan_transmit(payload in vec(any::<u8>(), 0..1600), outgoing in 1..100i32, seed in any::<u64>(),
                        challenge in any::<i32>()) {
        let _g = setup();
        unsafe {
            fill_slots(seed, challenge);
            let mut src = Buf::new();
            MSG_Bitstream(&mut src.msg);
            for &b in &payload {
                MSG_WriteByte(&mut src.msg, b as c_int);
            }
            let mut pchan: Box<netchan_t> = Box::new(std::mem::zeroed());
            Netchan_Setup(NS_CLIENT, &mut *pchan, server_adr(false), 0x1234);
            pchan.outgoingSequence = outgoing;
            let mut rchan = pchan.clone();
            let mut p = src.copy();
            let mut r = src.copy();
            let (lp, lr) = both(
                &|| {},
                || pnet::CL_Netchan_Transmit(&mut *pchan, &mut p.msg),
                || ref_CL_Netchan_Transmit(&mut *rchan, &mut r.msg),
            );
            prop_assert_eq!(lp, lr, "log (packets)");
            same_msg("CL_Netchan_Transmit", &p, &r);
            assert_state("CL_Netchan_Transmit: chan", &*pchan, &*rchan);
            // the fragments still to send, sent: what the channel kept
            // shows in them
            for k in 0..8 {
                if pchan.unsentFragments == 0 && rchan.unsentFragments == 0 {
                    break;
                }
                take_log();
                qcommon::net_chan::Netchan_TransmitNextFragment(&mut *pchan);
                let lp = take_log();
                qcommon::net_chan::Netchan_TransmitNextFragment(&mut *rchan);
                prop_assert_eq!(lp, take_log(), "fragment {}", k);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// cl_parse.c: CL_ParseServerMessage on built messages

#[derive(Debug, Clone)]
struct Ent {
    number: i32,
    remove: bool,
    etype: i32,
    base: [f32; 3],
    model: i32,
}

#[derive(Debug, Clone)]
enum Op {
    Nop,
    Command(i32, String),
    Snapshot {
        server_time: i32,
        delta: u8,
        flags: u8,
        area: Vec<u8>,
        ps: (i32, i32, [f32; 3], [i32; 3]),
        ents: Vec<Ent>,
    },
    Download {
        block: i32,
        size: i32,
        data: Vec<u8>,
    },
}

fn ent() -> impl Strategy<Value = Ent> {
    (0..64i32, prop::bool::weighted(0.15), 0..12i32, prop::array::uniform3(-5000.0f32..5000.0), 0..256i32)
        .prop_map(|(number, remove, etype, base, model)| Ent { number, remove, etype, base, model })
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        1 => Just(Op::Nop),
        2 => (-3..6i32, "[ -~]{0,60}").prop_map(|(s, t)| Op::Command(s, t)),
        4 => (
            any::<i32>(),
            prop_oneof![Just(0u8), 1..8u8, any::<u8>()],
            any::<u8>(),
            vec(any::<u8>(), 0..=32),
            (0..100000i32, 0..8i32, prop::array::uniform3(-5000.0f32..5000.0), prop::array::uniform3(-200..200i32)),
            vec(ent(), 0..12),
        )
            .prop_map(|(server_time, delta, flags, area, ps, ents)| Op::Snapshot {
                server_time,
                delta,
                flags,
                area,
                ps,
                ents
            }),
        1 => (0..4i32, 0..100000i32, vec(any::<u8>(), 0..60))
            .prop_map(|(block, size, data)| Op::Download { block, size, data }),
    ]
}

#[derive(Debug, Clone)]
struct OldFrame {
    back: i32,
    valid: bool,
    right_num: bool,
    numbers: Vec<i32>,
}

fn old_frame() -> impl Strategy<Value = OldFrame> {
    (1..8i32, prop::bool::weighted(0.85), prop::bool::weighted(0.85), vec(0..64i32, 0..10)).prop_map(
        |(back, valid, right_num, mut numbers)| {
            numbers.sort();
            numbers.dedup();
            OldFrame { back, valid, right_num, numbers }
        },
    )
}

#[derive(Debug, Clone)]
struct ParseCase {
    shownet: i32,
    rel_seq: i32,
    ack_off: i32,
    cmd_seq: i32,
    msg_seq: i32,
    download_block: i32,
    old_frames: Vec<OldFrame>,
    parse_num: i32,
    parse_gap: i32,
    outgoing: i32,
    out_packets: Vec<(i32, i32)>,
    realtime: i32,
    ops: Vec<Op>,
}

fn parse_case() -> impl Strategy<Value = ParseCase> {
    (
        (-2..5i32, 0..1000i32, prop_oneof![4 => -50..3i32, 1 => -80..-65i32], 0..100i32, 100..1000i32, 0..4i32),
        (vec(old_frame(), 0..4), 0..5000i32, 0..3000i32),
        (1..100i32, vec((0..100000i32, 0..100000i32), 32), 0..100000i32, vec(op(), 0..6)),
    )
        .prop_map(
            |(
                (shownet, rel_seq, ack_off, cmd_seq, msg_seq, download_block),
                (old_frames, parse_num, parse_gap),
                (outgoing, out_packets, realtime, ops),
            )| ParseCase {
                shownet,
                rel_seq,
                ack_off,
                cmd_seq,
                msg_seq,
                download_block,
                old_frames,
                parse_num,
                parse_gap,
                outgoing,
                out_packets,
                realtime,
                ops,
            },
        )
}

/// The server's side: the message the ops describe, in qcommon's encoding.
unsafe fn build_message(c: &ParseCase) -> Buf {
    let mut b = Buf::new();
    let m = &mut b.msg;
    MSG_Bitstream(m);
    MSG_WriteLong(m, c.rel_seq + c.ack_off);
    for op in &c.ops {
        match op {
            Op::Nop => MSG_WriteByte(m, svc_nop as c_int),
            Op::Command(s, t) => {
                MSG_WriteByte(m, svc_serverCommand as c_int);
                MSG_WriteLong(m, c.cmd_seq + s);
                let t = cstring(t);
                MSG_WriteString(m, &t);
            }
            Op::Snapshot { server_time, delta, flags, area, ps, ents } => {
                MSG_WriteByte(m, svc_snapshot as c_int);
                MSG_WriteLong(m, *server_time);
                MSG_WriteByte(m, *delta as c_int);
                MSG_WriteByte(m, *flags as c_int);
                MSG_WriteByte(m, area.len() as c_int);
                for &a in area {
                    MSG_WriteByte(m, a as c_int);
                }
                let mut p: playerState_t = std::mem::zeroed();
                p.commandTime = ps.0;
                p.pm_type = ps.1;
                p.origin = ps.2;
                p.stats[0] = ps.3[0];
                p.stats[1] = ps.3[1];
                p.stats[2] = ps.3[2];
                MSG_WriteDeltaPlayerstate(m, None, &p);
                for e in ents {
                    let mut from: entityState_t = std::mem::zeroed();
                    from.number = e.number;
                    if e.remove {
                        MSG_WriteDeltaEntity(m, Some(&from), None, true);
                    } else {
                        let mut to = from;
                        to.eType = e.etype;
                        to.pos.trBase = e.base;
                        to.modelindex = e.model;
                        MSG_WriteDeltaEntity(m, Some(&from), Some(&to), true);
                    }
                }
                MSG_WriteBits(m, MAX_GENTITIES - 1, GENTITYNUM_BITS);
            }
            Op::Download { block, size, data } => {
                MSG_WriteByte(m, svc_download as c_int);
                MSG_WriteShort(m, *block);
                if *block == 0 {
                    MSG_WriteLong(m, *size);
                }
                MSG_WriteShort(m, data.len() as c_int);
                for &d in data {
                    MSG_WriteByte(m, d as c_int);
                }
            }
        }
    }
    MSG_WriteByte(m, svc_EOF as c_int);
    b
}

unsafe fn load_parse(c: &ParseCase) {
    load_cl(|cl| {
        let mut next = c.parse_num;
        for f in &c.old_frames {
            let num = c.msg_seq - f.back;
            let s = &mut cl.snapshots[(num & PACKET_MASK) as usize];
            s.valid = f.valid as qboolean;
            s.messageNum = if f.right_num { num } else { num - PACKET_BACKUP };
            s.parseEntitiesNum = next;
            s.numEntities = f.numbers.len() as c_int;
            for (k, &n) in f.numbers.iter().enumerate() {
                let e = &mut cl.parseEntities[((next + k as i32) & (MAX_PARSE_ENTITIES - 1)) as usize];
                e.number = n;
                e.eType = n % 7;
                e.pos.trBase = [n as f32, 2.0 * n as f32, -1.5];
                e.modelindex = n * 3;
            }
            next += f.numbers.len() as i32;
        }
        cl.parseEntitiesNum = next + c.parse_gap;
        cl.snap.messageNum = c.msg_seq - 5;
        for (i, &(t, r)) in c.out_packets.iter().enumerate() {
            cl.outPackets[i].p_serverTime = t;
            cl.outPackets[i].p_realtime = r;
        }
        for i in 0..MAX_GENTITIES as usize {
            cl.entityBaselines[i].number = i as c_int;
            cl.entityBaselines[i].modelindex = (i % 17) as c_int;
        }
    });
    load_clc(|clc| {
        clc.reliableSequence = c.rel_seq;
        clc.reliableAcknowledge = c.rel_seq;
        clc.serverCommandSequence = c.cmd_seq;
        clc.serverMessageSequence = c.msg_seq;
        clc.downloadBlock = c.download_block;
        clc.netchan.outgoingSequence = c.outgoing;
        clc.demowaiting = 1;
    });
    (*q3cl::cl_main::CLIENT.as_ptr()).cls.realtime = c.realtime;
    ref_cls.realtime = c.realtime;
}

proptest! {
    #![proptest_config(cfg(300))]

    #[test]
    fn parse_server_message(c in parse_case()) {
        let _g = setup();
        unsafe {
            load_parse(&c);
            let src = build_message(&c);
            prop_assume!(src.msg.overflowed == 0);
            let mut p = src.reader();
            let mut r = src.reader();
            let prep = || set_cvar("cl_shownet", &c.shownet.to_string());
            let (lp, lr) = both(
                &prep,
                || pparse::CL_ParseServerMessage(&mut p.msg),
                || ref_CL_ParseServerMessage(&mut r.msg),
            );
            set_cvar("cl_shownet", "0");
            prop_assert_eq!(lp, lr, "log");
            same_msg("CL_ParseServerMessage", &p, &r);
            same_cl("CL_ParseServerMessage");
            same_clc("CL_ParseServerMessage");
        }
    }
}

extern "C" {
    static mut ref_svc_strings: [*mut c_char; 256];
}

#[test]
fn svc_names() {
    let _g = setup();
    unsafe {
        for i in 0..256 {
            assert_eq!(cstr(pparse::svc_strings[i].map_or(std::ptr::null_mut(), |s| s.as_ptr() as *mut c_char)), cstr(ref_svc_strings[i]), "svc_strings[{i}]");
        }
    }
}

// ---------------------------------------------------------------------------
// cl_parse.c: CL_SystemInfoChanged

const INFO_KEYS: [&str; 10] = [
    "sv_serverid",
    "sv_cheats",
    "sv_pure",
    "q3clt_a",
    "q3clt_b",
    "fs_game",
    "sv_paks",
    "sv_pakNames",
    "sv_referencedPaks",
    "sv_referencedPakNames",
];

proptest! {
    #![proptest_config(cfg(200))]

    #[test]
    fn system_info_changed(pairs in vec((0..INFO_KEYS.len(), "[a-z0-9 ]{0,8}"), 0..8), demoplaying in prop::bool::weighted(0.2),
                           fs_game in prop_oneof![Just(String::new()), Just("q3clmod".to_string())],
                           offset in 1..200i32) {
        let _g = setup();
        unsafe {
            let mut info = String::new();
            for (k, v) in &pairs {
                info.push('\\');
                info.push_str(INFO_KEYS[*k]);
                info.push('\\');
                info.push_str(v);
            }
            load_cl(|cl| {
                cl.gameState.stringOffsets[CS_SYSTEMINFO as usize] = offset;
                put_str(&mut cl.gameState.stringData[offset as usize..], &info);
            });
            load_clc(|clc| clc.demoplaying = demoplaying as qboolean);
            let prep = || {
                for k in INFO_KEYS {
                    set_cvar(k, "");
                }
                set_cvar("fs_game", &fs_game);
            };
            let mut pv = Vec::new();
            let mut rv = Vec::new();
            (*q3cl::cl_main::CLIENT.as_ptr()).cl_connectedToPureServer = -1;
            ref_cl_connectedToPureServer = -1;
            let (lp, lr) = both(
                &prep,
                || { pparse::CL_SystemInfoChanged(); pv = INFO_KEYS.iter().map(|k| cvar_string(k)).collect(); },
                || { ref_CL_SystemInfoChanged(); rv = INFO_KEYS.iter().map(|k| cvar_string(k)).collect(); },
            );
            prop_assert_eq!(lp, lr, "log");
            prop_assert_eq!(pv, rv, "cvars after");
            let (pc, rc) = ((*q3cl::cl_main::CLIENT.as_ptr()).cl_connectedToPureServer, ref_cl_connectedToPureServer);
            prop_assert_eq!(pc, rc, "cl_connectedToPureServer");
            same_cl("CL_SystemInfoChanged");
        }
    }
}
