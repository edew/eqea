//! cl_input.c: builds an intended movement command to send to the server
//! (the +/- button commands, keyboard, mouse and joystick movement), and
//! writes and sends the client's packets.
//!
//! Ported line for line; the C's float and integer conversions are kept
//! (float arithmetic in f32, `0.001 * ...` and SHORT2ANGLE in f64,
//! float-to-int casts through c_ftoi, the unsigned key timing wrapping).
//!
//! Found in the C (bounds the port stops at):
//! - CL_CreateCmd passes `abs()` of the angle change, converted to int, to
//!   SCR_DebugGraph: a change of 2^31 or more (or NaN) converts to
//!   INT_MIN and `abs(INT_MIN)` overflows. The port uses wrapping_abs,
//!   which gives INT_MIN back, as the x86 code does.
//! - CL_JoystickMove and CL_MouseMove add the joystick axis (any int) to
//!   the movement byte in int arithmetic: the port wraps where the C
//!   would overflow.
//! - The IN_*Down/IN_*Up commands are registered for buttons 0 to 14
//!   only ("+button15" has no command), and CL_CmdButtons reads buttons 0
//!   to 14: in_buttons[15] is never set or sent. Kept as is.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C is
//! Copyright (C) 1999-2005 Id Software, Inc.

use std::ffi::{c_char, c_int};

use crate::cl_main::{
    cgvm, cl, cl_debugMove, cl_freelook, cl_maxpackets, cl_mouseAccel, cl_nodelta, cl_packetdup, cl_sensitivity,
    cl_showMouseRate, cl_showSend, clc, cls, m_filter, m_forward, m_pitch, m_side, m_yaw,
};
use crate::cl_net_chan::{CL_Netchan_Transmit, CL_Netchan_TransmitNextFragment};
use crate::cl_scrn::SCR_DebugGraph;
use crate::cl_ui::uivm;
use crate::shared::*;

#[no_mangle]
pub static mut frame_msec: u32 = 0;
#[no_mangle]
pub static mut old_com_frameTime: c_int = 0;

/*
===============================================================================

KEY BUTTONS

Continuous button event tracking is complicated by the fact that two different
input sources (say, mouse button 1 and the control key) can both press the
same button, but the button should only be released when both of the
pressing key have been released.

When a key event issues a button command (+forward, +attack, etc), it appends
its key number as argv(1) so it can be matched up with the release.

argv(2) will be set to the time the event happened, which allows exact
control even at low framerates when the down and up events may both get qued
at the same time.

===============================================================================
*/

const ZERO_KBUTTON: kbutton_t = kbutton_t { down: [0; 2], downtime: 0, msec: 0, active: 0, wasPressed: 0 };

#[no_mangle]
pub static mut in_left: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_right: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_forward: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_back: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_lookup: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_lookdown: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_moveleft: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_moveright: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_strafe: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_speed: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_up: kbutton_t = ZERO_KBUTTON;
#[no_mangle]
pub static mut in_down: kbutton_t = ZERO_KBUTTON;

#[no_mangle]
pub static mut in_buttons: [kbutton_t; 16] = [ZERO_KBUTTON; 16];

#[no_mangle]
pub static mut in_mlooking: qboolean = 0;

#[no_mangle]
pub unsafe extern "C" fn IN_MLookDown() {
    in_mlooking = 1;
}

#[no_mangle]
pub unsafe extern "C" fn IN_MLookUp() {
    in_mlooking = 0;
    if cv(cl_freelook).integer == 0 {
        IN_CenterView();
    }
}

#[no_mangle]
pub unsafe extern "C" fn IN_KeyDown(b: *mut kbutton_t) {
    let k: c_int;
    let mut c: *mut c_char;

    c = Cmd_Argv(1);
    if *c != 0 {
        k = atoi(c);
    } else {
        k = -1; // typed manually at the console for continuous down
    }

    if k == (*b).down[0] || k == (*b).down[1] {
        return; // repeating key
    }

    if (*b).down[0] == 0 {
        (*b).down[0] = k;
    } else if (*b).down[1] == 0 {
        (*b).down[1] = k;
    } else {
        Com_Printf(c!("Three keys down for a button!\n"));
        return;
    }

    if (*b).active != 0 {
        return; // still down
    }

    // save timestamp for partial frame summing
    c = Cmd_Argv(2);
    (*b).downtime = atoi(c) as u32;

    (*b).active = 1;
    (*b).wasPressed = 1;
}

#[no_mangle]
pub unsafe extern "C" fn IN_KeyUp(b: *mut kbutton_t) {
    let k: c_int;
    let mut c: *mut c_char;
    let uptime: u32;

    c = Cmd_Argv(1);
    if *c != 0 {
        k = atoi(c);
    } else {
        // typed manually at the console, assume for unsticking, so clear all
        (*b).down[1] = 0;
        (*b).down[0] = 0;
        (*b).active = 0;
        return;
    }

    if (*b).down[0] == k {
        (*b).down[0] = 0;
    } else if (*b).down[1] == k {
        (*b).down[1] = 0;
    } else {
        return; // key up without coresponding down (menu pass through)
    }
    if (*b).down[0] != 0 || (*b).down[1] != 0 {
        return; // some other key is still holding it down
    }

    (*b).active = 0;

    // save timestamp for partial frame summing
    c = Cmd_Argv(2);
    uptime = atoi(c) as u32;
    if uptime != 0 {
        (*b).msec = (*b).msec.wrapping_add(uptime.wrapping_sub((*b).downtime));
    } else {
        (*b).msec = (*b).msec.wrapping_add(frame_msec / 2);
    }

    (*b).active = 0;
}

/*
===============
CL_KeyState

Returns the fraction of the frame that the key was down
===============
*/
#[no_mangle]
pub unsafe extern "C" fn CL_KeyState(key: *mut kbutton_t) -> f32 {
    let mut val: f32;
    let mut msec: c_int;

    msec = (*key).msec as c_int;
    (*key).msec = 0;

    if (*key).active != 0 {
        // still down
        if (*key).downtime == 0 {
            msec = com_frameTime;
        } else {
            msec = (msec as u32).wrapping_add((com_frameTime as u32).wrapping_sub((*key).downtime)) as c_int;
        }
        (*key).downtime = com_frameTime as u32;
    }

    val = msec as f32 / frame_msec as f32;
    if val < 0.0 {
        val = 0.0;
    }
    if val > 1.0 {
        val = 1.0;
    }

    val
}

/// The C's one-line IN_<name>Down / IN_<name>Up command pairs, each
/// calling IN_KeyDown / IN_KeyUp on its button.
macro_rules! button_commands {
    ($($down:ident $up:ident => $button:expr;)*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $down() {
            IN_KeyDown(addr_of_mut!($button));
        }
        #[no_mangle]
        pub unsafe extern "C" fn $up() {
            IN_KeyUp(addr_of_mut!($button));
        }
    )*};
}

button_commands! {
    IN_UpDown IN_UpUp => in_up;
    IN_DownDown IN_DownUp => in_down;
    IN_LeftDown IN_LeftUp => in_left;
    IN_RightDown IN_RightUp => in_right;
    IN_ForwardDown IN_ForwardUp => in_forward;
    IN_BackDown IN_BackUp => in_back;
    IN_LookupDown IN_LookupUp => in_lookup;
    IN_LookdownDown IN_LookdownUp => in_lookdown;
    IN_MoveleftDown IN_MoveleftUp => in_moveleft;
    IN_MoverightDown IN_MoverightUp => in_moveright;

    IN_SpeedDown IN_SpeedUp => in_speed;
    IN_StrafeDown IN_StrafeUp => in_strafe;

    IN_Button0Down IN_Button0Up => in_buttons[0];
    IN_Button1Down IN_Button1Up => in_buttons[1];
    IN_Button2Down IN_Button2Up => in_buttons[2];
    IN_Button3Down IN_Button3Up => in_buttons[3];
    IN_Button4Down IN_Button4Up => in_buttons[4];
    IN_Button5Down IN_Button5Up => in_buttons[5];
    IN_Button6Down IN_Button6Up => in_buttons[6];
    IN_Button7Down IN_Button7Up => in_buttons[7];
    IN_Button8Down IN_Button8Up => in_buttons[8];
    IN_Button9Down IN_Button9Up => in_buttons[9];
    IN_Button10Down IN_Button10Up => in_buttons[10];
    IN_Button11Down IN_Button11Up => in_buttons[11];
    IN_Button12Down IN_Button12Up => in_buttons[12];
    IN_Button13Down IN_Button13Up => in_buttons[13];
    IN_Button14Down IN_Button14Up => in_buttons[14];
    IN_Button15Down IN_Button15Up => in_buttons[15];

    IN_ButtonDown IN_ButtonUp => in_buttons[1];
}

#[no_mangle]
pub unsafe extern "C" fn IN_CenterView() {
    cl.viewangles[PITCH as usize] = -(cl.snap.ps.delta_angles[PITCH as usize] as f64 * (360.0 / 65536.0)) as f32;
}

//==========================================================================

#[no_mangle]
pub static mut cl_upspeed: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut cl_forwardspeed: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut cl_sidespeed: *mut cvar_t = null_mut();

#[no_mangle]
pub static mut cl_yawspeed: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut cl_pitchspeed: *mut cvar_t = null_mut();

#[no_mangle]
pub static mut cl_run: *mut cvar_t = null_mut();

#[no_mangle]
pub static mut cl_anglespeedkey: *mut cvar_t = null_mut();

/*
================
CL_AdjustAngles

Moves the local angle positions
================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_AdjustAngles() {
    let speed: f32;

    if in_speed.active != 0 {
        speed = (0.001 * cls.frametime as f64 * cv(cl_anglespeedkey).value as f64) as f32;
    } else {
        speed = (0.001 * cls.frametime as f64) as f32;
    }

    if in_strafe.active == 0 {
        let ks = CL_KeyState(addr_of_mut!(in_right));
        cl.viewangles[YAW as usize] -= speed * cv(cl_yawspeed).value * ks;
        let ks = CL_KeyState(addr_of_mut!(in_left));
        cl.viewangles[YAW as usize] += speed * cv(cl_yawspeed).value * ks;
    }

    let ks = CL_KeyState(addr_of_mut!(in_lookup));
    cl.viewangles[PITCH as usize] -= speed * cv(cl_pitchspeed).value * ks;
    let ks = CL_KeyState(addr_of_mut!(in_lookdown));
    cl.viewangles[PITCH as usize] += speed * cv(cl_pitchspeed).value * ks;
}

/// `n += movespeed * CL_KeyState(b)` / `n -= ...`: int plus float in
/// float, converted back to int.
#[inline]
fn add_key(n: c_int, movespeed: c_int, ks: f32) -> c_int {
    c_ftoi(n as f32 + movespeed as f32 * ks)
}
#[inline]
fn sub_key(n: c_int, movespeed: c_int, ks: f32) -> c_int {
    c_ftoi(n as f32 - movespeed as f32 * ks)
}

/*
================
CL_KeyMove

Sets the usercmd_t based on key states
================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_KeyMove(cmd: *mut usercmd_t) {
    let movespeed: c_int;
    let mut forward: c_int;
    let mut side: c_int;
    let mut up: c_int;

    //
    // adjust for speed key / running
    // the walking flag is to keep animations consistant
    // even during acceleration and develeration
    //
    if (in_speed.active ^ cv(cl_run).integer as u32) != 0 {
        movespeed = 127;
        (*cmd).buttons &= !BUTTON_WALKING;
    } else {
        (*cmd).buttons |= BUTTON_WALKING;
        movespeed = 64;
    }

    forward = 0;
    side = 0;
    up = 0;
    if in_strafe.active != 0 {
        side = add_key(side, movespeed, CL_KeyState(addr_of_mut!(in_right)));
        side = sub_key(side, movespeed, CL_KeyState(addr_of_mut!(in_left)));
    }

    side = add_key(side, movespeed, CL_KeyState(addr_of_mut!(in_moveright)));
    side = sub_key(side, movespeed, CL_KeyState(addr_of_mut!(in_moveleft)));

    up = add_key(up, movespeed, CL_KeyState(addr_of_mut!(in_up)));
    up = sub_key(up, movespeed, CL_KeyState(addr_of_mut!(in_down)));

    forward = add_key(forward, movespeed, CL_KeyState(addr_of_mut!(in_forward)));
    forward = sub_key(forward, movespeed, CL_KeyState(addr_of_mut!(in_back)));

    (*cmd).forwardmove = ClampChar(forward);
    (*cmd).rightmove = ClampChar(side);
    (*cmd).upmove = ClampChar(up);
}

/*
=================
CL_MouseEvent
=================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_MouseEvent(dx: c_int, dy: c_int, _time: c_int) {
    if cls.keyCatchers & KEYCATCH_UI != 0 {
        VM_Call(uivm, UI_MOUSE_EVENT as c_int, dx, dy);
    } else if cls.keyCatchers & KEYCATCH_CGAME != 0 {
        VM_Call(cgvm, CG_MOUSE_EVENT as c_int, dx, dy);
    } else {
        let mi = cl.mouseIndex as usize;
        cl.mouseDx[mi] = cl.mouseDx[mi].wrapping_add(dx);
        cl.mouseDy[mi] = cl.mouseDy[mi].wrapping_add(dy);
    }
}

/*
=================
CL_JoystickEvent

Joystick values stay set until changed
=================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_JoystickEvent(axis: c_int, value: c_int, _time: c_int) {
    if axis < 0 || axis >= MAX_JOYSTICK_AXIS as c_int {
        Com_Error(ERR_DROP as c_int, c!("CL_JoystickEvent: bad axis %i"), axis);
    }
    cl.joystickAxis[axis as usize] = value;
}

/*
=================
CL_JoystickMove
=================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_JoystickMove(cmd: *mut usercmd_t) {
    let _movespeed: c_int;
    let anglespeed: f32;

    if (in_speed.active ^ cv(cl_run).integer as u32) != 0 {
        _movespeed = 2;
    } else {
        _movespeed = 1;
        (*cmd).buttons |= BUTTON_WALKING;
    }

    if in_speed.active != 0 {
        anglespeed = (0.001 * cls.frametime as f64 * cv(cl_anglespeedkey).value as f64) as f32;
    } else {
        anglespeed = (0.001 * cls.frametime as f64) as f32;
    }

    if in_strafe.active == 0 {
        cl.viewangles[YAW as usize] +=
            anglespeed * cv(cl_yawspeed).value * cl.joystickAxis[AXIS_SIDE as usize] as f32;
    } else {
        (*cmd).rightmove = ClampChar(((*cmd).rightmove as c_int).wrapping_add(cl.joystickAxis[AXIS_SIDE as usize]));
    }

    if in_mlooking != 0 {
        cl.viewangles[PITCH as usize] +=
            anglespeed * cv(cl_pitchspeed).value * cl.joystickAxis[AXIS_FORWARD as usize] as f32;
    } else {
        (*cmd).forwardmove =
            ClampChar(((*cmd).forwardmove as c_int).wrapping_add(cl.joystickAxis[AXIS_FORWARD as usize]));
    }

    (*cmd).upmove = ClampChar(((*cmd).upmove as c_int).wrapping_add(cl.joystickAxis[AXIS_UP as usize]));
}

/*
=================
CL_MouseMove
=================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_MouseMove(cmd: *mut usercmd_t) {
    let mut mx: f32;
    let mut my: f32;
    let mut accelSensitivity: f32;
    let rate: f32;

    // allow mouse smoothing
    if cv(m_filter).integer != 0 {
        mx = (cl.mouseDx[0].wrapping_add(cl.mouseDx[1]) as f64 * 0.5) as f32;
        my = (cl.mouseDy[0].wrapping_add(cl.mouseDy[1]) as f64 * 0.5) as f32;
    } else {
        mx = cl.mouseDx[cl.mouseIndex as usize] as f32;
        my = cl.mouseDy[cl.mouseIndex as usize] as f32;
    }
    cl.mouseIndex ^= 1;
    cl.mouseDx[cl.mouseIndex as usize] = 0;
    cl.mouseDy[cl.mouseIndex as usize] = 0;

    rate = (((mx * mx + my * my) as f64).sqrt() / frame_msec as f32 as f64) as f32;
    accelSensitivity = cv(cl_sensitivity).value + rate * cv(cl_mouseAccel).value;

    // scale by FOV
    accelSensitivity *= cl.cgameSensitivity;

    if rate != 0.0 && cv(cl_showMouseRate).integer != 0 {
        Com_Printf(c!("%f : %f\n"), rate as f64, accelSensitivity as f64);
    }

    mx *= accelSensitivity;
    my *= accelSensitivity;

    if mx == 0.0 && my == 0.0 {
        return;
    }

    // add mouse X/Y movement to cmd
    if in_strafe.active != 0 {
        (*cmd).rightmove = ClampChar(c_ftoi((*cmd).rightmove as f32 + cv(m_side).value * mx));
    } else {
        cl.viewangles[YAW as usize] -= cv(m_yaw).value * mx;
    }

    if (in_mlooking != 0 || cv(cl_freelook).integer != 0) && in_strafe.active == 0 {
        cl.viewangles[PITCH as usize] += cv(m_pitch).value * my;
    } else {
        (*cmd).forwardmove = ClampChar(c_ftoi((*cmd).forwardmove as f32 - cv(m_forward).value * my));
    }
}

/*
==============
CL_CmdButtons
==============
*/
#[no_mangle]
pub unsafe extern "C" fn CL_CmdButtons(cmd: *mut usercmd_t) {
    //
    // figure button bits
    // send a button bit even if the key was pressed and released in
    // less than a frame
    //
    for i in 0..15 {
        if in_buttons[i].active != 0 || in_buttons[i].wasPressed != 0 {
            (*cmd).buttons |= 1 << i;
        }
        in_buttons[i].wasPressed = 0;
    }

    if cls.keyCatchers != 0 {
        (*cmd).buttons |= BUTTON_TALK;
    }

    // allow the game to know if any key at all is
    // currently pressed, even if it isn't bound to anything
    if crate::cl_keys::anykeydown != 0 && cls.keyCatchers == 0 {
        (*cmd).buttons |= BUTTON_ANY;
    }
}

/*
==============
CL_FinishMove
==============
*/
#[no_mangle]
pub unsafe extern "C" fn CL_FinishMove(cmd: *mut usercmd_t) {
    // copy the state that the cgame is currently sending
    (*cmd).weapon = cl.cgameUserCmdValue as u8;

    // send the current server time so the amount of movement
    // can be determined without allowing cheating
    (*cmd).serverTime = cl.serverTime;

    for i in 0..3 {
        // ANGLE2SHORT
        (*cmd).angles[i] = c_ftoi(cl.viewangles[i] * 65536.0 / 360.0) & 65535;
    }
}

/*
=================
CL_CreateCmd
=================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_CreateCmd() -> usercmd_t {
    let mut cmd: usercmd_t = std::mem::zeroed();
    let mut oldAngles: vec3_t = [0.0; 3];

    VectorCopy(&cl.viewangles, &mut oldAngles);

    // keyboard angle adjustment
    CL_AdjustAngles();

    Com_Memset(addr_of_mut!(cmd) as *mut _, 0, std::mem::size_of::<usercmd_t>());

    CL_CmdButtons(&mut cmd);

    // get basic movement from keyboard
    CL_KeyMove(&mut cmd);

    // get basic movement from mouse
    CL_MouseMove(&mut cmd);

    // get basic movement from joystick
    CL_JoystickMove(&mut cmd);

    // check to make sure the angles haven't wrapped
    let p = PITCH as usize;
    if cl.viewangles[p] - oldAngles[p] > 90.0 {
        cl.viewangles[p] = oldAngles[p] + 90.0;
    } else if oldAngles[p] - cl.viewangles[p] > 90.0 {
        cl.viewangles[p] = oldAngles[p] - 90.0;
    }

    // store out the final values
    CL_FinishMove(&mut cmd);

    // draw debug graphs of turning for mouse testing
    if cv(cl_debugMove).integer != 0 {
        if cv(cl_debugMove).integer == 1 {
            let y = YAW as usize;
            SCR_DebugGraph(c_ftoi(cl.viewangles[y] - oldAngles[y]).wrapping_abs() as f32, 0);
        }
        if cv(cl_debugMove).integer == 2 {
            SCR_DebugGraph(c_ftoi(cl.viewangles[p] - oldAngles[p]).wrapping_abs() as f32, 0);
        }
    }

    cmd
}

/*
=================
CL_CreateNewCommands

Create a new usercmd_t structure for this frame
=================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_CreateNewCommands() {
    let cmdNum: c_int;

    // no need to create usercmds until we have a gamestate
    if cls.state < CA_PRIMED {
        return;
    }

    frame_msec = com_frameTime.wrapping_sub(old_com_frameTime) as u32;

    // if running less than 5fps, truncate the extra time to prevent
    // unexpected moves after a hitch
    if frame_msec > 200 {
        frame_msec = 200;
    }
    old_com_frameTime = com_frameTime;

    // generate a command for this frame
    cl.cmdNumber = cl.cmdNumber.wrapping_add(1);
    cmdNum = cl.cmdNumber & CMD_MASK;
    cl.cmds[cmdNum as usize] = CL_CreateCmd();
}

/*
=================
CL_ReadyToSendPacket

Returns qfalse if we are over the maxpackets limit
and should choke back the bandwidth a bit by not sending
a packet this frame.  All the commands will still get
delivered in the next packet, but saving a header and
getting more delta compression will reduce total bandwidth.
=================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_ReadyToSendPacket() -> c_int {
    let oldPacketNum: c_int;
    let delta: c_int;

    // don't send anything if playing back a demo
    if clc.demoplaying != 0 || cls.state == CA_CINEMATIC {
        return QFALSE;
    }

    // If we are downloading, we send no less than 50ms between packets
    if clc.downloadTempName[0] != 0 && cls.realtime.wrapping_sub(clc.lastPacketSentTime) < 50 {
        return QFALSE;
    }

    // if we don't have a valid gamestate yet, only send
    // one packet a second
    if cls.state != CA_ACTIVE
        && cls.state != CA_PRIMED
        && clc.downloadTempName[0] == 0
        && cls.realtime.wrapping_sub(clc.lastPacketSentTime) < 1000
    {
        return QFALSE;
    }

    // send every frame for loopbacks
    if clc.netchan.remoteAddress.type_ == NA_LOOPBACK {
        return QTRUE;
    }

    // send every frame for LAN
    if Sys_IsLANAddress(clc.netchan.remoteAddress) != 0 {
        return QTRUE;
    }

    // check for exceeding cl_maxpackets
    if cv(cl_maxpackets).integer < 15 {
        Cvar_Set(c!("cl_maxpackets"), c!("15"));
    } else if cv(cl_maxpackets).integer > 125 {
        Cvar_Set(c!("cl_maxpackets"), c!("125"));
    }
    oldPacketNum = clc.netchan.outgoingSequence.wrapping_sub(1) & PACKET_MASK;
    delta = cls.realtime.wrapping_sub(cl.outPackets[oldPacketNum as usize].p_realtime);
    if delta < 1000 / cv(cl_maxpackets).integer {
        // the accumulated commands will go out in the next packet
        return QFALSE;
    }

    QTRUE
}

/*
===================
CL_WritePacket

Create and send the command packet to the server
Including both the reliable commands and the usercmds

During normal gameplay, a client packet will contain something like:

4	sequence number
2	qport
4	serverid
4	acknowledged sequence number
4	clc.serverCommandSequence
<optional reliable commands>
1	clc_move or clc_moveNoDelta
1	command count
<count * usercmds>

===================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_WritePacket() {
    let mut buf: msg_t = std::mem::zeroed();
    let mut data = [0u8; MAX_MSGLEN as usize];
    let mut i: c_int;
    let mut j: c_int;
    let mut cmd: *mut usercmd_t;
    let mut oldcmd: *mut usercmd_t;
    let mut nullcmd: usercmd_t = std::mem::zeroed();
    let packetNum: c_int;
    let oldPacketNum: c_int;
    let mut count: c_int;
    let mut key: c_int;

    // don't send anything if playing back a demo
    if clc.demoplaying != 0 || cls.state == CA_CINEMATIC {
        return;
    }

    Com_Memset(addr_of_mut!(nullcmd) as *mut _, 0, std::mem::size_of::<usercmd_t>());
    oldcmd = addr_of_mut!(nullcmd);

    MSG_Init(&mut buf, data.as_mut_ptr(), data.len() as c_int);

    MSG_Bitstream(&mut buf);
    // write the current serverId so the server
    // can tell if this is from the current gameState
    MSG_WriteLong(&mut buf, cl.serverId);

    // write the last message we received, which can
    // be used for delta compression, and is also used
    // to tell if we dropped a gamestate
    MSG_WriteLong(&mut buf, clc.serverMessageSequence);

    // write the last reliable message we received
    MSG_WriteLong(&mut buf, clc.serverCommandSequence);

    // write any unacknowledged clientCommands
    i = clc.reliableAcknowledge.wrapping_add(1);
    while i <= clc.reliableSequence {
        MSG_WriteByte(&mut buf, clc_clientCommand as c_int);
        MSG_WriteLong(&mut buf, i);
        MSG_WriteString(&mut buf, clc.reliableCommands[(i & (MAX_RELIABLE_COMMANDS - 1)) as usize].as_ptr());
        i += 1;
    }

    // we want to send all the usercmds that were generated in the last
    // few packet, so even if a couple packets are dropped in a row,
    // all the cmds will make it to the server
    if cv(cl_packetdup).integer < 0 {
        Cvar_Set(c!("cl_packetdup"), c!("0"));
    } else if cv(cl_packetdup).integer > 5 {
        Cvar_Set(c!("cl_packetdup"), c!("5"));
    }
    oldPacketNum = clc.netchan.outgoingSequence.wrapping_sub(1).wrapping_sub(cv(cl_packetdup).integer) & PACKET_MASK;
    count = cl.cmdNumber.wrapping_sub(cl.outPackets[oldPacketNum as usize].p_cmdNumber);
    if count > MAX_PACKET_USERCMDS {
        count = MAX_PACKET_USERCMDS;
        Com_Printf(c!("MAX_PACKET_USERCMDS\n"));
    }
    if count >= 1 {
        if cv(cl_showSend).integer != 0 {
            Com_Printf(c!("(%i)"), count);
        }

        // begin a client move command
        if cv(cl_nodelta).integer != 0
            || cl.snap.valid == 0
            || clc.demowaiting != 0
            || clc.serverMessageSequence != cl.snap.messageNum
        {
            MSG_WriteByte(&mut buf, clc_moveNoDelta as c_int);
        } else {
            MSG_WriteByte(&mut buf, clc_move as c_int);
        }

        // write the command count
        MSG_WriteByte(&mut buf, count);

        // use the checksum feed in the key
        key = clc.checksumFeed;
        // also use the message acknowledge
        key ^= clc.serverMessageSequence;
        // also use the last acknowledged server command in the key
        key ^= Com_HashKey(
            clc.serverCommands[(clc.serverCommandSequence & (MAX_RELIABLE_COMMANDS - 1)) as usize].as_mut_ptr(),
            32,
        );

        // write all the commands, including the predicted command
        i = 0;
        while i < count {
            j = cl.cmdNumber.wrapping_sub(count).wrapping_add(i).wrapping_add(1) & CMD_MASK;
            cmd = addr_of_mut!(cl.cmds[j as usize]);
            MSG_WriteDeltaUsercmdKey(&mut buf, key, oldcmd, cmd);
            oldcmd = cmd;
            i += 1;
        }
    }

    //
    // deliver the message
    //
    packetNum = clc.netchan.outgoingSequence & PACKET_MASK;
    cl.outPackets[packetNum as usize].p_realtime = cls.realtime;
    cl.outPackets[packetNum as usize].p_serverTime = (*oldcmd).serverTime;
    cl.outPackets[packetNum as usize].p_cmdNumber = cl.cmdNumber;
    clc.lastPacketSentTime = cls.realtime;

    if cv(cl_showSend).integer != 0 {
        Com_Printf(c!("%i "), buf.cursize);
    }

    CL_Netchan_Transmit(addr_of_mut!(clc.netchan), &mut buf);

    // clients never really should have messages large enough
    // to fragment, but in case they do, fire them all off
    // at once
    // TTimo: this causes a packet burst, which is bad karma for winsock
    // added a WARNING message, we'll see if there are legit situations where this happens
    while clc.netchan.unsentFragments != 0 {
        Com_DPrintf(c!("WARNING: #462 unsent fragments (not supposed to happen!)\n"));
        CL_Netchan_TransmitNextFragment(addr_of_mut!(clc.netchan));
    }
}

/*
=================
CL_SendCmd

Called every frame to builds and sends a command packet to the server.
=================
*/
#[no_mangle]
pub unsafe extern "C" fn CL_SendCmd() {
    // don't send any message if not connected
    if cls.state < CA_CONNECTED {
        return;
    }

    // don't send commands if paused
    if cv(com_sv_running).integer != 0 && cv(sv_paused).integer != 0 && cv(cl_paused).integer != 0 {
        return;
    }

    // we create commands even if a demo is playing,
    CL_CreateNewCommands();

    // don't send a packet if the last packet was sent too recently
    if CL_ReadyToSendPacket() == 0 {
        if cv(cl_showSend).integer != 0 {
            Com_Printf(c!(". "));
        }
        return;
    }

    CL_WritePacket();
}

/*
============
CL_InitInput
============
*/
#[no_mangle]
pub unsafe extern "C" fn CL_InitInput() {
    Cmd_AddCommand(c!("centerview"), Some(IN_CenterView));

    Cmd_AddCommand(c!("+moveup"), Some(IN_UpDown));
    Cmd_AddCommand(c!("-moveup"), Some(IN_UpUp));
    Cmd_AddCommand(c!("+movedown"), Some(IN_DownDown));
    Cmd_AddCommand(c!("-movedown"), Some(IN_DownUp));
    Cmd_AddCommand(c!("+left"), Some(IN_LeftDown));
    Cmd_AddCommand(c!("-left"), Some(IN_LeftUp));
    Cmd_AddCommand(c!("+right"), Some(IN_RightDown));
    Cmd_AddCommand(c!("-right"), Some(IN_RightUp));
    Cmd_AddCommand(c!("+forward"), Some(IN_ForwardDown));
    Cmd_AddCommand(c!("-forward"), Some(IN_ForwardUp));
    Cmd_AddCommand(c!("+back"), Some(IN_BackDown));
    Cmd_AddCommand(c!("-back"), Some(IN_BackUp));
    Cmd_AddCommand(c!("+lookup"), Some(IN_LookupDown));
    Cmd_AddCommand(c!("-lookup"), Some(IN_LookupUp));
    Cmd_AddCommand(c!("+lookdown"), Some(IN_LookdownDown));
    Cmd_AddCommand(c!("-lookdown"), Some(IN_LookdownUp));
    Cmd_AddCommand(c!("+strafe"), Some(IN_StrafeDown));
    Cmd_AddCommand(c!("-strafe"), Some(IN_StrafeUp));
    Cmd_AddCommand(c!("+moveleft"), Some(IN_MoveleftDown));
    Cmd_AddCommand(c!("-moveleft"), Some(IN_MoveleftUp));
    Cmd_AddCommand(c!("+moveright"), Some(IN_MoverightDown));
    Cmd_AddCommand(c!("-moveright"), Some(IN_MoverightUp));
    Cmd_AddCommand(c!("+speed"), Some(IN_SpeedDown));
    Cmd_AddCommand(c!("-speed"), Some(IN_SpeedUp));
    Cmd_AddCommand(c!("+attack"), Some(IN_Button0Down));
    Cmd_AddCommand(c!("-attack"), Some(IN_Button0Up));
    Cmd_AddCommand(c!("+button0"), Some(IN_Button0Down));
    Cmd_AddCommand(c!("-button0"), Some(IN_Button0Up));
    Cmd_AddCommand(c!("+button1"), Some(IN_Button1Down));
    Cmd_AddCommand(c!("-button1"), Some(IN_Button1Up));
    Cmd_AddCommand(c!("+button2"), Some(IN_Button2Down));
    Cmd_AddCommand(c!("-button2"), Some(IN_Button2Up));
    Cmd_AddCommand(c!("+button3"), Some(IN_Button3Down));
    Cmd_AddCommand(c!("-button3"), Some(IN_Button3Up));
    Cmd_AddCommand(c!("+button4"), Some(IN_Button4Down));
    Cmd_AddCommand(c!("-button4"), Some(IN_Button4Up));
    Cmd_AddCommand(c!("+button5"), Some(IN_Button5Down));
    Cmd_AddCommand(c!("-button5"), Some(IN_Button5Up));
    Cmd_AddCommand(c!("+button6"), Some(IN_Button6Down));
    Cmd_AddCommand(c!("-button6"), Some(IN_Button6Up));
    Cmd_AddCommand(c!("+button7"), Some(IN_Button7Down));
    Cmd_AddCommand(c!("-button7"), Some(IN_Button7Up));
    Cmd_AddCommand(c!("+button8"), Some(IN_Button8Down));
    Cmd_AddCommand(c!("-button8"), Some(IN_Button8Up));
    Cmd_AddCommand(c!("+button9"), Some(IN_Button9Down));
    Cmd_AddCommand(c!("-button9"), Some(IN_Button9Up));
    Cmd_AddCommand(c!("+button10"), Some(IN_Button10Down));
    Cmd_AddCommand(c!("-button10"), Some(IN_Button10Up));
    Cmd_AddCommand(c!("+button11"), Some(IN_Button11Down));
    Cmd_AddCommand(c!("-button11"), Some(IN_Button11Up));
    Cmd_AddCommand(c!("+button12"), Some(IN_Button12Down));
    Cmd_AddCommand(c!("-button12"), Some(IN_Button12Up));
    Cmd_AddCommand(c!("+button13"), Some(IN_Button13Down));
    Cmd_AddCommand(c!("-button13"), Some(IN_Button13Up));
    Cmd_AddCommand(c!("+button14"), Some(IN_Button14Down));
    Cmd_AddCommand(c!("-button14"), Some(IN_Button14Up));
    Cmd_AddCommand(c!("+mlook"), Some(IN_MLookDown));
    Cmd_AddCommand(c!("-mlook"), Some(IN_MLookUp));

    cl_nodelta = Cvar_Get(c!("cl_nodelta"), c!("0"), 0);
    cl_debugMove = Cvar_Get(c!("cl_debugMove"), c!("0"), 0);
}
