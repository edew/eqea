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

use crate::cl_main::{client, Client, CLIENT};
use q3shared::com_err;
use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, CStr};
use std::sync::atomic::Ordering::Relaxed;

use crate::cl_main::{
    cl_debugMove, cl_freelook, cl_maxpackets, cl_mouseAccel, cl_nodelta, cl_packetdup, cl_sensitivity,
    cl_showMouseRate, cl_showSend, m_filter, m_forward, m_pitch, m_side, m_yaw,
};
use crate::cl_net_chan::{CL_Netchan_Transmit, CL_Netchan_TransmitNextFragment};
use crate::cl_scrn::SCR_DebugGraph;
use crate::shared::*;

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

/// cl_input.c's globals: the frame time the button fractions are taken
/// of, and the buttons
pub struct Input {
    pub frame_msec: u32,
    pub old_com_frameTime: c_int,
    pub in_left: kbutton_t,
    pub in_right: kbutton_t,
    pub in_forward: kbutton_t,
    pub in_back: kbutton_t,
    pub in_lookup: kbutton_t,
    pub in_lookdown: kbutton_t,
    pub in_moveleft: kbutton_t,
    pub in_moveright: kbutton_t,
    pub in_strafe: kbutton_t,
    pub in_speed: kbutton_t,
    pub in_up: kbutton_t,
    pub in_down: kbutton_t,
    pub in_buttons: [kbutton_t; 16],
    pub in_mlooking: qboolean,
}

pub static INPUT: Global<Input> = Global::new(Input {
    frame_msec: 0,
    old_com_frameTime: 0,
    in_left: ZERO_KBUTTON,
    in_right: ZERO_KBUTTON,
    in_forward: ZERO_KBUTTON,
    in_back: ZERO_KBUTTON,
    in_lookup: ZERO_KBUTTON,
    in_lookdown: ZERO_KBUTTON,
    in_moveleft: ZERO_KBUTTON,
    in_moveright: ZERO_KBUTTON,
    in_strafe: ZERO_KBUTTON,
    in_speed: ZERO_KBUTTON,
    in_up: ZERO_KBUTTON,
    in_down: ZERO_KBUTTON,
    in_buttons: [ZERO_KBUTTON; 16],
    in_mlooking: 0,
});

pub unsafe fn IN_MLookDown() -> ComResult<()> {
    INPUT.get().in_mlooking = 1;
    Ok(())
}

pub unsafe fn IN_MLookUp() -> ComResult<()> {
    in_mlook_up(CLIENT.get());
    Ok(())
}

pub unsafe fn in_mlook_up(ctx: &mut Client) {
    INPUT.get().in_mlooking = 0;
    if cl_freelook.get().integer() == 0 {
        in_center_view(ctx);
    }
}

pub unsafe fn IN_KeyDown(b: &mut kbutton_t) {
    let k: c_int;
    let mut c: *mut c_char;

    c = Cmd_Argv(1);
    if *c != 0 {
        k = atoi(c);
    } else {
        k = -1; // typed manually at the console for continuous down
    }

    if k == b.down[0] || k == b.down[1] {
        return; // repeating key
    }

    if b.down[0] == 0 {
        b.down[0] = k;
    } else if b.down[1] == 0 {
        b.down[1] = k;
    } else {
        com_printf!(c!("Three keys down for a button!\n"));
        return;
    }

    if b.active != 0 {
        return; // still down
    }

    // save timestamp for partial frame summing
    c = Cmd_Argv(2);
    b.downtime = atoi(c) as u32;

    b.active = 1;
    b.wasPressed = 1;
}

pub unsafe fn IN_KeyUp(b: &mut kbutton_t, frame_msec: u32) {
    let k: c_int;
    let mut c: *mut c_char;
    let uptime: u32;

    c = Cmd_Argv(1);
    if *c != 0 {
        k = atoi(c);
    } else {
        // typed manually at the console, assume for unsticking, so clear all
        b.down[1] = 0;
        b.down[0] = 0;
        b.active = 0;
        return;
    }

    if b.down[0] == k {
        b.down[0] = 0;
    } else if b.down[1] == k {
        b.down[1] = 0;
    } else {
        return; // key up without coresponding down (menu pass through)
    }
    if b.down[0] != 0 || b.down[1] != 0 {
        return; // some other key is still holding it down
    }

    b.active = 0;

    // save timestamp for partial frame summing
    c = Cmd_Argv(2);
    uptime = atoi(c) as u32;
    if uptime != 0 {
        b.msec = b.msec.wrapping_add(uptime.wrapping_sub(b.downtime));
    } else {
        b.msec = b.msec.wrapping_add(frame_msec / 2);
    }

    b.active = 0;
}

/*
===============
CL_KeyState

Returns the fraction of the frame that the key was down
===============
*/
pub unsafe fn CL_KeyState(key: &mut kbutton_t, frame_msec: u32) -> f32 {
    let mut val: f32;
    let mut msec: c_int;

    msec = key.msec as c_int;
    key.msec = 0;

    if key.active != 0 {
        // still down
        if key.downtime == 0 {
            msec = com_frameTime.load(Relaxed);
        } else {
            msec = (msec as u32).wrapping_add((com_frameTime.load(Relaxed) as u32).wrapping_sub(key.downtime)) as c_int;
        }
        key.downtime = com_frameTime.load(Relaxed) as u32;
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
    ($($down:ident $up:ident => $button:ident $([$i:literal])?;)*) => {$(
        pub unsafe fn $down() -> ComResult<()> {
            IN_KeyDown(&mut INPUT.get().$button $([$i])?);
            Ok(())
        }
        pub unsafe fn $up() -> ComResult<()> {
            let i = INPUT.get();
            IN_KeyUp(&mut i.$button $([$i])?, i.frame_msec);
            Ok(())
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

}

pub unsafe fn IN_CenterView() -> ComResult<()> {
    in_center_view(CLIENT.get());
    Ok(())
}

pub unsafe fn in_center_view(ctx: &mut Client) {
    ctx.cl.viewangles[PITCH as usize] =
        -(ctx.cl.snap.ps.delta_angles[PITCH as usize] as f64 * (360.0 / 65536.0)) as f32;
}

//==========================================================================

pub static cl_yawspeed: CvarCell = CvarCell::new();
pub static cl_pitchspeed: CvarCell = CvarCell::new();

pub static cl_run: CvarCell = CvarCell::new();

pub static cl_anglespeedkey: CvarCell = CvarCell::new();

/*
================
CL_AdjustAngles

Moves the local angle positions
================
*/
pub unsafe fn CL_AdjustAngles(inp: &mut Input) {
    adjust_angles(CLIENT.get(), inp)
}

pub unsafe fn adjust_angles(ctx: &mut Client, inp: &mut Input) {
    let speed: f32;

    if inp.in_speed.active != 0 {
        speed = (0.001 * ctx.cls.frametime as f64 * cl_anglespeedkey.get().value() as f64) as f32;
    } else {
        speed = (0.001 * ctx.cls.frametime as f64) as f32;
    }

    if inp.in_strafe.active == 0 {
        let ks = CL_KeyState(&mut inp.in_right, inp.frame_msec);
        ctx.cl.viewangles[YAW as usize] -= speed * cl_yawspeed.get().value() * ks;
        let ks = CL_KeyState(&mut inp.in_left, inp.frame_msec);
        ctx.cl.viewangles[YAW as usize] += speed * cl_yawspeed.get().value() * ks;
    }

    let ks = CL_KeyState(&mut inp.in_lookup, inp.frame_msec);
    ctx.cl.viewangles[PITCH as usize] -= speed * cl_pitchspeed.get().value() * ks;
    let ks = CL_KeyState(&mut inp.in_lookdown, inp.frame_msec);
    ctx.cl.viewangles[PITCH as usize] += speed * cl_pitchspeed.get().value() * ks;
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
pub unsafe fn CL_KeyMove(inp: &mut Input, cmd: &mut usercmd_t) {
    let movespeed: c_int;
    let mut forward: c_int;
    let mut side: c_int;
    let mut up: c_int;

    //
    // adjust for speed key / running
    // the walking flag is to keep animations consistant
    // even during acceleration and develeration
    //
    if (inp.in_speed.active ^ cl_run.get().integer() as u32) != 0 {
        movespeed = 127;
        cmd.buttons &= !BUTTON_WALKING;
    } else {
        cmd.buttons |= BUTTON_WALKING;
        movespeed = 64;
    }

    forward = 0;
    side = 0;
    up = 0;
    if inp.in_strafe.active != 0 {
        side = add_key(side, movespeed, CL_KeyState(&mut inp.in_right, inp.frame_msec));
        side = sub_key(side, movespeed, CL_KeyState(&mut inp.in_left, inp.frame_msec));
    }

    side = add_key(side, movespeed, CL_KeyState(&mut inp.in_moveright, inp.frame_msec));
    side = sub_key(side, movespeed, CL_KeyState(&mut inp.in_moveleft, inp.frame_msec));

    up = add_key(up, movespeed, CL_KeyState(&mut inp.in_up, inp.frame_msec));
    up = sub_key(up, movespeed, CL_KeyState(&mut inp.in_down, inp.frame_msec));

    forward = add_key(forward, movespeed, CL_KeyState(&mut inp.in_forward, inp.frame_msec));
    forward = sub_key(forward, movespeed, CL_KeyState(&mut inp.in_back, inp.frame_msec));

    cmd.forwardmove = ClampChar(forward);
    cmd.rightmove = ClampChar(side);
    cmd.upmove = ClampChar(up);
}

/*
=================
CL_MouseEvent
=================
*/
pub unsafe fn CL_MouseEvent(dx: c_int, dy: c_int, _time: c_int) -> ComResult<()> {
    if client!().cls.keyCatchers & KEYCATCH_UI != 0 {
        vm_call(client!().uivm, UI_MOUSE_EVENT as c_int, &[dx, dy])?;
    } else if client!().cls.keyCatchers & KEYCATCH_CGAME != 0 {
        vm_call(client!().cgvm, CG_MOUSE_EVENT as c_int, &[dx, dy])?;
    } else {
        let mi = client!().cl.mouseIndex as usize;
        client!().cl.mouseDx[mi] = client!().cl.mouseDx[mi].wrapping_add(dx);
        client!().cl.mouseDy[mi] = client!().cl.mouseDy[mi].wrapping_add(dy);
    }
    Ok(())
}

/*
=================
CL_JoystickEvent

Joystick values stay set until changed
=================
*/
pub unsafe fn CL_JoystickEvent(axis: c_int, value: c_int, _time: c_int) -> ComResult<()> {
    if axis < 0 || axis >= MAX_JOYSTICK_AXIS as c_int {
        return com_err!(ERR_DROP as c_int, c!("CL_JoystickEvent: bad axis %i"), axis);
    }
    client!().cl.joystickAxis[axis as usize] = value;
    Ok(())
}

/*
=================
CL_JoystickMove
=================
*/
pub unsafe fn CL_JoystickMove(inp: &mut Input, cmd: &mut usercmd_t) {
    joystick_move(CLIENT.get(), inp, cmd)
}

pub unsafe fn joystick_move(ctx: &mut Client, inp: &mut Input, cmd: &mut usercmd_t) {
    let _movespeed: c_int;
    let anglespeed: f32;

    if (inp.in_speed.active ^ cl_run.get().integer() as u32) != 0 {
        _movespeed = 2;
    } else {
        _movespeed = 1;
        cmd.buttons |= BUTTON_WALKING;
    }

    if inp.in_speed.active != 0 {
        anglespeed = (0.001 * ctx.cls.frametime as f64 * cl_anglespeedkey.get().value() as f64) as f32;
    } else {
        anglespeed = (0.001 * ctx.cls.frametime as f64) as f32;
    }

    if inp.in_strafe.active == 0 {
        ctx.cl.viewangles[YAW as usize] +=
            anglespeed * cl_yawspeed.get().value() * ctx.cl.joystickAxis[AXIS_SIDE as usize] as f32;
    } else {
        cmd.rightmove = ClampChar((cmd.rightmove as c_int).wrapping_add(ctx.cl.joystickAxis[AXIS_SIDE as usize]));
    }

    if inp.in_mlooking != 0 {
        ctx.cl.viewangles[PITCH as usize] +=
            anglespeed * cl_pitchspeed.get().value() * ctx.cl.joystickAxis[AXIS_FORWARD as usize] as f32;
    } else {
        cmd.forwardmove =
            ClampChar((cmd.forwardmove as c_int).wrapping_add(ctx.cl.joystickAxis[AXIS_FORWARD as usize]));
    }

    cmd.upmove = ClampChar((cmd.upmove as c_int).wrapping_add(ctx.cl.joystickAxis[AXIS_UP as usize]));
}

/*
=================
CL_MouseMove
=================
*/
pub unsafe fn CL_MouseMove(inp: &mut Input, cmd: &mut usercmd_t) {
    let mut mx: f32;
    let mut my: f32;
    let mut accelSensitivity: f32;
    let rate: f32;

    // allow mouse smoothing
    if m_filter.get().integer() != 0 {
        mx = (client!().cl.mouseDx[0].wrapping_add(client!().cl.mouseDx[1]) as f64 * 0.5) as f32;
        my = (client!().cl.mouseDy[0].wrapping_add(client!().cl.mouseDy[1]) as f64 * 0.5) as f32;
    } else {
        mx = client!().cl.mouseDx[client!().cl.mouseIndex as usize] as f32;
        my = client!().cl.mouseDy[client!().cl.mouseIndex as usize] as f32;
    }
    client!().cl.mouseIndex ^= 1;
    client!().cl.mouseDx[client!().cl.mouseIndex as usize] = 0;
    client!().cl.mouseDy[client!().cl.mouseIndex as usize] = 0;

    rate = (((mx * mx + my * my) as f64).sqrt() / inp.frame_msec as f32 as f64) as f32;
    accelSensitivity = cl_sensitivity.get().value() + rate * cl_mouseAccel.get().value();

    // scale by FOV
    accelSensitivity *= client!().cl.cgameSensitivity;

    if rate != 0.0 && cl_showMouseRate.get().integer() != 0 {
        com_printf!(c!("%f : %f\n"), rate as f64, accelSensitivity as f64);
    }

    mx *= accelSensitivity;
    my *= accelSensitivity;

    if mx == 0.0 && my == 0.0 {
        return;
    }

    // add mouse X/Y movement to cmd
    if inp.in_strafe.active != 0 {
        cmd.rightmove = ClampChar(c_ftoi(cmd.rightmove as f32 + m_side.get().value() * mx));
    } else {
        client!().cl.viewangles[YAW as usize] -= m_yaw.get().value() * mx;
    }

    if (inp.in_mlooking != 0 || cl_freelook.get().integer() != 0) && inp.in_strafe.active == 0 {
        client!().cl.viewangles[PITCH as usize] += m_pitch.get().value() * my;
    } else {
        cmd.forwardmove = ClampChar(c_ftoi(cmd.forwardmove as f32 - m_forward.get().value() * my));
    }
}

/*
==============
CL_CmdButtons
==============
*/
pub unsafe fn CL_CmdButtons(inp: &mut Input, cmd: &mut usercmd_t) {
    cmd_buttons(CLIENT.get(), inp, cmd)
}

pub unsafe fn cmd_buttons(ctx: &mut Client, inp: &mut Input, cmd: &mut usercmd_t) {
    //
    // figure button bits
    // send a button bit even if the key was pressed and released in
    // less than a frame
    //
    for i in 0..15 {
        if inp.in_buttons[i].active != 0 || inp.in_buttons[i].wasPressed != 0 {
            cmd.buttons |= 1 << i;
        }
        inp.in_buttons[i].wasPressed = 0;
    }

    if ctx.cls.keyCatchers != 0 {
        cmd.buttons |= BUTTON_TALK;
    }

    // allow the game to know if any key at all is
    // currently pressed, even if it isn't bound to anything
    if crate::cl_keys::KEYS.get().anykeydown != 0 && ctx.cls.keyCatchers == 0 {
        cmd.buttons |= BUTTON_ANY;
    }
}

/*
==============
CL_FinishMove
==============
*/
pub unsafe fn CL_FinishMove(cmd: &mut usercmd_t) {
    finish_move(CLIENT.get(), cmd)
}

pub unsafe fn finish_move(ctx: &mut Client, cmd: &mut usercmd_t) {
    // copy the state that the cgame is currently sending
    cmd.weapon = ctx.cl.cgameUserCmdValue as u8;

    // send the current server time so the amount of movement
    // can be determined without allowing cheating
    cmd.serverTime = ctx.cl.serverTime;

    for i in 0..3 {
        // ANGLE2SHORT
        cmd.angles[i] = c_ftoi(ctx.cl.viewangles[i] * 65536.0 / 360.0) & 65535;
    }
}

/*
=================
CL_CreateCmd
=================
*/
pub unsafe fn CL_CreateCmd(inp: &mut Input) -> usercmd_t {
    let mut cmd: usercmd_t = std::mem::zeroed();
    let mut oldAngles: vec3_t = [0.0; 3];

    VectorCopy(&client!().cl.viewangles, &mut oldAngles);

    // keyboard angle adjustment
    CL_AdjustAngles(inp);

    Com_Memset(addr_of_mut!(cmd) as *mut _, 0, std::mem::size_of::<usercmd_t>());

    CL_CmdButtons(inp, &mut cmd);

    // get basic movement from keyboard
    CL_KeyMove(inp, &mut cmd);

    // get basic movement from mouse
    CL_MouseMove(inp, &mut cmd);

    // get basic movement from joystick
    CL_JoystickMove(inp, &mut cmd);

    // check to make sure the angles haven't wrapped
    let p = PITCH as usize;
    if client!().cl.viewangles[p] - oldAngles[p] > 90.0 {
        client!().cl.viewangles[p] = oldAngles[p] + 90.0;
    } else if oldAngles[p] - client!().cl.viewangles[p] > 90.0 {
        client!().cl.viewangles[p] = oldAngles[p] - 90.0;
    }

    // store out the final values
    CL_FinishMove(&mut cmd);

    // draw debug graphs of turning for mouse testing
    if cl_debugMove.get().integer() != 0 {
        if cl_debugMove.get().integer() == 1 {
            let y = YAW as usize;
            SCR_DebugGraph(c_ftoi(client!().cl.viewangles[y] - oldAngles[y]).wrapping_abs() as f32, 0);
        }
        if cl_debugMove.get().integer() == 2 {
            SCR_DebugGraph(c_ftoi(client!().cl.viewangles[p] - oldAngles[p]).wrapping_abs() as f32, 0);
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
pub unsafe fn CL_CreateNewCommands(inp: &mut Input) {
    let cmdNum: c_int;

    // no need to create usercmds until we have a gamestate
    if client!().cls.state < CA_PRIMED {
        return;
    }

    inp.frame_msec = com_frameTime.load(Relaxed).wrapping_sub(inp.old_com_frameTime) as u32;

    // if running less than 5fps, truncate the extra time to prevent
    // unexpected moves after a hitch
    if inp.frame_msec > 200 {
        inp.frame_msec = 200;
    }
    inp.old_com_frameTime = com_frameTime.load(Relaxed);

    // generate a command for this frame
    client!().cl.cmdNumber = client!().cl.cmdNumber.wrapping_add(1);
    cmdNum = client!().cl.cmdNumber & CMD_MASK;
    client!().cl.cmds[cmdNum as usize] = CL_CreateCmd(inp);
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
pub unsafe fn CL_ReadyToSendPacket() -> ComResult<c_int> {
    let oldPacketNum: c_int;
    let delta: c_int;

    // don't send anything if playing back a demo
    if client!().clc.demoplaying != 0 || client!().cls.state == CA_CINEMATIC {
        return Ok(QFALSE);
    }

    // If we are downloading, we send no less than 50ms between packets
    if client!().clc.downloadTempName[0] != 0
        && client!().cls.realtime.wrapping_sub(client!().clc.lastPacketSentTime) < 50
    {
        return Ok(QFALSE);
    }

    // if we don't have a valid gamestate yet, only send
    // one packet a second
    if client!().cls.state != CA_ACTIVE
        && client!().cls.state != CA_PRIMED
        && client!().clc.downloadTempName[0] == 0
        && client!().cls.realtime.wrapping_sub(client!().clc.lastPacketSentTime) < 1000
    {
        return Ok(QFALSE);
    }

    // send every frame for loopbacks
    if client!().clc.netchan.remoteAddress.type_ == NA_LOOPBACK {
        return Ok(QTRUE);
    }

    // send every frame for LAN
    if Sys_IsLANAddress(client!().clc.netchan.remoteAddress) != 0 {
        return Ok(QTRUE);
    }

    // check for exceeding cl_maxpackets
    if cl_maxpackets.get().integer() < 15 {
        Cvar_Set(c!("cl_maxpackets"), c!("15"))?;
    } else if cl_maxpackets.get().integer() > 125 {
        Cvar_Set(c!("cl_maxpackets"), c!("125"))?;
    }
    oldPacketNum = client!().clc.netchan.outgoingSequence.wrapping_sub(1) & PACKET_MASK;
    delta = client!().cls.realtime.wrapping_sub(client!().cl.outPackets[oldPacketNum as usize].p_realtime);
    if delta < 1000 / cl_maxpackets.get().integer() {
        // the accumulated commands will go out in the next packet
        return Ok(QFALSE);
    }

    Ok(QTRUE)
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
pub unsafe fn CL_WritePacket() -> ComResult<()> {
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
    if client!().clc.demoplaying != 0 || client!().cls.state == CA_CINEMATIC {
        return Ok(());
    }

    Com_Memset(addr_of_mut!(nullcmd) as *mut _, 0, std::mem::size_of::<usercmd_t>());
    oldcmd = addr_of_mut!(nullcmd);

    MSG_Init(&mut buf, data.as_mut_ptr(), data.len() as c_int);

    MSG_Bitstream(&mut buf);
    // write the current serverId so the server
    // can tell if this is from the current gameState
    MSG_WriteLong(&mut buf, client!().cl.serverId)?;

    // write the last message we received, which can
    // be used for delta compression, and is also used
    // to tell if we dropped a gamestate
    MSG_WriteLong(&mut buf, client!().clc.serverMessageSequence)?;

    // write the last reliable message we received
    MSG_WriteLong(&mut buf, client!().clc.serverCommandSequence)?;

    // write any unacknowledged clientCommands
    i = client!().clc.reliableAcknowledge.wrapping_add(1);
    while i <= client!().clc.reliableSequence {
        MSG_WriteByte(&mut buf, clc_clientCommand as c_int)?;
        MSG_WriteLong(&mut buf, i)?;
        MSG_WriteString(
            &mut buf,
            CStr::from_ptr(client!().clc.reliableCommands[(i & (MAX_RELIABLE_COMMANDS - 1)) as usize].as_ptr()),
        )?;
        i += 1;
    }

    // we want to send all the usercmds that were generated in the last
    // few packet, so even if a couple packets are dropped in a row,
    // all the cmds will make it to the server
    if cl_packetdup.get().integer() < 0 {
        Cvar_Set(c!("cl_packetdup"), c!("0"))?;
    } else if cl_packetdup.get().integer() > 5 {
        Cvar_Set(c!("cl_packetdup"), c!("5"))?;
    }
    oldPacketNum =
        client!().clc.netchan.outgoingSequence.wrapping_sub(1).wrapping_sub(cl_packetdup.get().integer()) & PACKET_MASK;
    count = client!().cl.cmdNumber.wrapping_sub(client!().cl.outPackets[oldPacketNum as usize].p_cmdNumber);
    if count > MAX_PACKET_USERCMDS {
        count = MAX_PACKET_USERCMDS;
        com_printf!(c!("MAX_PACKET_USERCMDS\n"));
    }
    if count >= 1 {
        if cl_showSend.get().integer() != 0 {
            com_printf!(c!("(%i)"), count);
        }

        // begin a client move command
        if cl_nodelta.get().integer() != 0
            || client!().cl.snap.valid == 0
            || client!().clc.demowaiting != 0
            || client!().clc.serverMessageSequence != client!().cl.snap.messageNum
        {
            MSG_WriteByte(&mut buf, clc_moveNoDelta as c_int)?;
        } else {
            MSG_WriteByte(&mut buf, clc_move as c_int)?;
        }

        // write the command count
        MSG_WriteByte(&mut buf, count)?;

        // use the checksum feed in the key
        key = client!().clc.checksumFeed;
        // also use the message acknowledge
        key ^= client!().clc.serverMessageSequence;
        // also use the last acknowledged server command in the key
        key ^= Com_HashKey(
            client!().clc.serverCommands[(client!().clc.serverCommandSequence & (MAX_RELIABLE_COMMANDS - 1)) as usize]
                .as_mut_ptr(),
            32,
        );

        // write all the commands, including the predicted command
        i = 0;
        while i < count {
            j = client!().cl.cmdNumber.wrapping_sub(count).wrapping_add(i).wrapping_add(1) & CMD_MASK;
            cmd = addr_of_mut!(client!().cl.cmds[j as usize]);
            MSG_WriteDeltaUsercmdKey(&mut buf, key, &*oldcmd, &*cmd)?;
            oldcmd = cmd;
            i += 1;
        }
    }

    //
    // deliver the message
    //
    packetNum = client!().clc.netchan.outgoingSequence & PACKET_MASK;
    client!().cl.outPackets[packetNum as usize].p_realtime = client!().cls.realtime;
    client!().cl.outPackets[packetNum as usize].p_serverTime = (*oldcmd).serverTime;
    client!().cl.outPackets[packetNum as usize].p_cmdNumber = client!().cl.cmdNumber;
    client!().clc.lastPacketSentTime = client!().cls.realtime;

    if cl_showSend.get().integer() != 0 {
        com_printf!(c!("%i "), buf.cursize);
    }

    CL_Netchan_Transmit(addr_of_mut!(client!().clc.netchan), &mut buf)?;

    // clients never really should have messages large enough
    // to fragment, but in case they do, fire them all off
    // at once
    // TTimo: this causes a packet burst, which is bad karma for winsock
    // added a WARNING message, we'll see if there are legit situations where this happens
    while client!().clc.netchan.unsentFragments != 0 {
        com_dprintf!(c!("WARNING: #462 unsent fragments (not supposed to happen!)\n"));
        CL_Netchan_TransmitNextFragment(addr_of_mut!(client!().clc.netchan))?;
    }
    Ok(())
}

/*
=================
CL_SendCmd

Called every frame to builds and sends a command packet to the server.
=================
*/
pub unsafe fn CL_SendCmd() -> ComResult<()> {
    // don't send any message if not connected
    if client!().cls.state < CA_CONNECTED {
        return Ok(());
    }

    // don't send commands if paused
    if com_sv_running.get().integer() != 0 && sv_paused.get().integer() != 0 && cl_paused.get().integer() != 0 {
        return Ok(());
    }

    // we create commands even if a demo is playing,
    CL_CreateNewCommands(INPUT.get());

    // don't send a packet if the last packet was sent too recently
    if CL_ReadyToSendPacket()? == 0 {
        if cl_showSend.get().integer() != 0 {
            com_printf!(c!(". "));
        }
        return Ok(());
    }

    CL_WritePacket()?;
    Ok(())
}

/*
============
CL_InitInput
============
*/
pub unsafe fn CL_InitInput() -> ComResult<()> {
    cmd_add_command(c!("centerview"), Some(IN_CenterView));

    cmd_add_command(c!("+moveup"), Some(IN_UpDown));
    cmd_add_command(c!("-moveup"), Some(IN_UpUp));
    cmd_add_command(c!("+movedown"), Some(IN_DownDown));
    cmd_add_command(c!("-movedown"), Some(IN_DownUp));
    cmd_add_command(c!("+left"), Some(IN_LeftDown));
    cmd_add_command(c!("-left"), Some(IN_LeftUp));
    cmd_add_command(c!("+right"), Some(IN_RightDown));
    cmd_add_command(c!("-right"), Some(IN_RightUp));
    cmd_add_command(c!("+forward"), Some(IN_ForwardDown));
    cmd_add_command(c!("-forward"), Some(IN_ForwardUp));
    cmd_add_command(c!("+back"), Some(IN_BackDown));
    cmd_add_command(c!("-back"), Some(IN_BackUp));
    cmd_add_command(c!("+lookup"), Some(IN_LookupDown));
    cmd_add_command(c!("-lookup"), Some(IN_LookupUp));
    cmd_add_command(c!("+lookdown"), Some(IN_LookdownDown));
    cmd_add_command(c!("-lookdown"), Some(IN_LookdownUp));
    cmd_add_command(c!("+strafe"), Some(IN_StrafeDown));
    cmd_add_command(c!("-strafe"), Some(IN_StrafeUp));
    cmd_add_command(c!("+moveleft"), Some(IN_MoveleftDown));
    cmd_add_command(c!("-moveleft"), Some(IN_MoveleftUp));
    cmd_add_command(c!("+moveright"), Some(IN_MoverightDown));
    cmd_add_command(c!("-moveright"), Some(IN_MoverightUp));
    cmd_add_command(c!("+speed"), Some(IN_SpeedDown));
    cmd_add_command(c!("-speed"), Some(IN_SpeedUp));
    cmd_add_command(c!("+attack"), Some(IN_Button0Down));
    cmd_add_command(c!("-attack"), Some(IN_Button0Up));
    cmd_add_command(c!("+button0"), Some(IN_Button0Down));
    cmd_add_command(c!("-button0"), Some(IN_Button0Up));
    cmd_add_command(c!("+button1"), Some(IN_Button1Down));
    cmd_add_command(c!("-button1"), Some(IN_Button1Up));
    cmd_add_command(c!("+button2"), Some(IN_Button2Down));
    cmd_add_command(c!("-button2"), Some(IN_Button2Up));
    cmd_add_command(c!("+button3"), Some(IN_Button3Down));
    cmd_add_command(c!("-button3"), Some(IN_Button3Up));
    cmd_add_command(c!("+button4"), Some(IN_Button4Down));
    cmd_add_command(c!("-button4"), Some(IN_Button4Up));
    cmd_add_command(c!("+button5"), Some(IN_Button5Down));
    cmd_add_command(c!("-button5"), Some(IN_Button5Up));
    cmd_add_command(c!("+button6"), Some(IN_Button6Down));
    cmd_add_command(c!("-button6"), Some(IN_Button6Up));
    cmd_add_command(c!("+button7"), Some(IN_Button7Down));
    cmd_add_command(c!("-button7"), Some(IN_Button7Up));
    cmd_add_command(c!("+button8"), Some(IN_Button8Down));
    cmd_add_command(c!("-button8"), Some(IN_Button8Up));
    cmd_add_command(c!("+button9"), Some(IN_Button9Down));
    cmd_add_command(c!("-button9"), Some(IN_Button9Up));
    cmd_add_command(c!("+button10"), Some(IN_Button10Down));
    cmd_add_command(c!("-button10"), Some(IN_Button10Up));
    cmd_add_command(c!("+button11"), Some(IN_Button11Down));
    cmd_add_command(c!("-button11"), Some(IN_Button11Up));
    cmd_add_command(c!("+button12"), Some(IN_Button12Down));
    cmd_add_command(c!("-button12"), Some(IN_Button12Up));
    cmd_add_command(c!("+button13"), Some(IN_Button13Down));
    cmd_add_command(c!("-button13"), Some(IN_Button13Up));
    cmd_add_command(c!("+button14"), Some(IN_Button14Down));
    cmd_add_command(c!("-button14"), Some(IN_Button14Up));
    cmd_add_command(c!("+mlook"), Some(IN_MLookDown));
    cmd_add_command(c!("-mlook"), Some(IN_MLookUp));

    cl_nodelta.set(CvarRef::from_ptr(Cvar_Get(c!("cl_nodelta"), c!("0"), 0)?));
    cl_debugMove.set(CvarRef::from_ptr(Cvar_Get(c!("cl_debugMove"), c!("0"), 0)?));
    Ok(())
}
