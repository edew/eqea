//! cl_scrn.c: master for refresh, status bar, console, chat, notify, etc:
//! the 640x480 virtual-screen drawing helpers (pictures, filled rects,
//! characters and colored strings), the debug graph, and the per-frame
//! SCR_UpdateScreen / SCR_DrawScreenField.
//!
//! Ported line for line. Where the C mixes in a double (`vidWidth /
//! 640.0`, `row*0.0625`) the port widens at the same point and narrows
//! where the C stores to a float; `xx += size` (an int plus a float) goes
//! through the float, as in the C.
//!
//! Found in the C (bounds the port stops at):
//! - SCR_DrawDebugGraph takes `(int)v % cl_graphheight->integer`: with
//!   graphheight 0 that divides by zero (SIGFPE in the C), and
//!   INT_MIN % -1 traps on x86. The port uses a height of 0 for a sample
//!   when graphheight is 0, and a wrapping remainder (0) for the other.
//! - SCR_DrawNamedPic's `assert( width != 0 )` is compiled out (NDEBUG) in
//!   the builds the port replaces; the port leaves it out.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use crate::cl_main::{client, Client, CLIENT};
use q3shared::cvar::{CvarCell, CvarRef};
use std::ffi::{c_char, c_int};

use q3shared::q_math::g_color_table;
use q3shared::q_shared::Q_IsColorString;

use crate::cl_cgame::CL_CGameRendering;
use crate::cl_cin::SCR_DrawCinematic;
use crate::cl_console::Con_DrawConsole;
use crate::cl_main::cl_debugMove;
use crate::shared::*;
use crate::snd_dma::S_StopAllSounds;

/// ready to draw

pub static cl_timegraph: CvarCell = CvarCell::new();
pub static cl_debuggraph: CvarCell = CvarCell::new();
pub static cl_graphheight: CvarCell = CvarCell::new();
pub static cl_graphscale: CvarCell = CvarCell::new();
pub static cl_graphshift: CvarCell = CvarCell::new();

/// `g_color_table[i]` as the C's `float *`
#[inline]
unsafe fn color_table(i: usize) -> *mut f32 {
    addr_of_mut!(g_color_table[i]) as *mut f32
}

/// q_shared.h's ColorIndex
#[inline]
fn ColorIndex(c: c_char) -> usize {
    ((c as c_int).wrapping_sub(b'0' as c_int) & 7) as usize
}

/*
================
SCR_DrawNamedPic

Coordinates are 640*480 virtual values
=================
*/
pub unsafe fn SCR_DrawNamedPic(
    ctx: &mut Client,
    mut x: f32,
    mut y: f32,
    mut width: f32,
    mut height: f32,
    picname: *const c_char,
) {
    let hShader: qhandle_t;

    // assert( width != 0 ); (compiled out)

    hShader = (ctx.re.RegisterShader.unwrap())(picname);
    scr_adjust_from640(ctx, &mut x, &mut y, &mut width, &mut height);
    (ctx.re.DrawStretchPic.unwrap())(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

/*
================
SCR_AdjustFrom640

Adjusted for resolution and screen aspect ratio
================
*/
pub unsafe fn SCR_AdjustFrom640(x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32) {
    scr_adjust_from640(CLIENT.get(), x, y, w, h)
}

pub unsafe fn scr_adjust_from640(ctx: &mut Client, x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32) {
    let xscale: f32;
    let yscale: f32;

    // (#if 0: adjust for wide screens)

    // scale for screen sizes
    xscale = (ctx.cls.glconfig.vidWidth as f64 / 640.0) as f32;
    yscale = (ctx.cls.glconfig.vidHeight as f64 / 480.0) as f32;
    if !x.is_null() {
        *x *= xscale;
    }
    if !y.is_null() {
        *y *= yscale;
    }
    if !w.is_null() {
        *w *= xscale;
    }
    if !h.is_null() {
        *h *= yscale;
    }
}

/*
================
SCR_FillRect

Coordinates are 640*480 virtual values
=================
*/
pub unsafe fn SCR_FillRect(x: f32, y: f32, width: f32, height: f32, color: *const f32) {
    scr_fill_rect(CLIENT.get(), x, y, width, height, color)
}

pub unsafe fn scr_fill_rect(
    ctx: &mut Client,
    mut x: f32,
    mut y: f32,
    mut width: f32,
    mut height: f32,
    color: *const f32,
) {
    (ctx.re.SetColor.unwrap())(color);

    scr_adjust_from640(ctx, &mut x, &mut y, &mut width, &mut height);
    (ctx.re.DrawStretchPic.unwrap())(x, y, width, height, 0.0, 0.0, 0.0, 0.0, ctx.cls.whiteShader);

    (ctx.re.SetColor.unwrap())(null());
}

/*
================
SCR_DrawPic

Coordinates are 640*480 virtual values
=================
*/
pub unsafe fn SCR_DrawPic(x: f32, y: f32, width: f32, height: f32, hShader: qhandle_t) {
    scr_draw_pic(CLIENT.get(), x, y, width, height, hShader)
}

pub unsafe fn scr_draw_pic(
    ctx: &mut Client,
    mut x: f32,
    mut y: f32,
    mut width: f32,
    mut height: f32,
    hShader: qhandle_t,
) {
    scr_adjust_from640(ctx, &mut x, &mut y, &mut width, &mut height);
    (ctx.re.DrawStretchPic.unwrap())(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

/*
** SCR_DrawChar
** chars are drawn at 640*480 virtual screen size
*/
pub unsafe fn SCR_DrawChar(ctx: &mut Client, x: c_int, y: c_int, mut size: f32, mut ch: c_int) {
    let row: c_int;
    let col: c_int;
    let frow: f32;
    let fcol: f32;
    let mut ax: f32;
    let mut ay: f32;
    let mut aw: f32;
    let mut ah: f32;

    ch &= 255;

    if ch == b' ' as c_int {
        return;
    }

    if (y as f32) < -size {
        return;
    }

    ax = x as f32;
    ay = y as f32;
    aw = size;
    ah = size;
    scr_adjust_from640(ctx, &mut ax, &mut ay, &mut aw, &mut ah);

    row = ch >> 4;
    col = ch & 15;

    frow = (row as f64 * 0.0625) as f32;
    fcol = (col as f64 * 0.0625) as f32;
    size = 0.0625;

    (ctx.re.DrawStretchPic.unwrap())(ax, ay, aw, ah, fcol, frow, fcol + size, frow + size, ctx.cls.charSetShader);
}

/*
** SCR_DrawSmallChar
** small chars are drawn at native screen resolution
*/
pub unsafe fn SCR_DrawSmallChar(x: c_int, y: c_int, ch: c_int) {
    scr_draw_small_char(CLIENT.get(), x, y, ch)
}

pub unsafe fn scr_draw_small_char(ctx: &mut Client, x: c_int, y: c_int, mut ch: c_int) {
    let row: c_int;
    let col: c_int;
    let frow: f32;
    let fcol: f32;
    let size: f32;

    ch &= 255;

    if ch == b' ' as c_int {
        return;
    }

    if y < -SMALLCHAR_HEIGHT {
        return;
    }

    row = ch >> 4;
    col = ch & 15;

    frow = (row as f64 * 0.0625) as f32;
    fcol = (col as f64 * 0.0625) as f32;
    size = 0.0625;

    (ctx.re.DrawStretchPic.unwrap())(
        x as f32,
        y as f32,
        SMALLCHAR_WIDTH as f32,
        SMALLCHAR_HEIGHT as f32,
        fcol,
        frow,
        fcol + size,
        frow + size,
        ctx.cls.charSetShader,
    );
}

/*
==================
SCR_DrawBigString[Color]

Draws a multi-colored string with a drop shadow, optionally forcing
to a fixed color.

Coordinates are at 640 by 480 virtual resolution
==================
*/
pub unsafe fn SCR_DrawStringExt(
    ctx: &mut Client,
    x: c_int,
    y: c_int,
    size: f32,
    string: *const c_char,
    setColor: *mut f32,
    forceColor: c_int,
) {
    let mut color: vec4_t = [0.0; 4];
    let mut s: *const c_char;
    let mut xx: c_int;

    // draw the drop shadow
    color[2] = 0.0;
    color[1] = color[2];
    color[0] = color[1];
    color[3] = *setColor.add(3);
    (ctx.re.SetColor.unwrap())(color.as_ptr());
    s = string;
    xx = x;
    while *s != 0 {
        if Q_IsColorString(s) {
            s = s.add(2);
            continue;
        }
        SCR_DrawChar(ctx, xx.wrapping_add(2), y.wrapping_add(2), size, *s as c_int);
        xx = c_ftoi(xx as f32 + size);
        s = s.add(1);
    }

    // draw the colored text
    s = string;
    xx = x;
    (ctx.re.SetColor.unwrap())(setColor);
    while *s != 0 {
        if Q_IsColorString(s) {
            if forceColor == 0 {
                Com_Memcpy(
                    color.as_mut_ptr() as *mut _,
                    color_table(ColorIndex(*s.add(1))) as *const _,
                    std::mem::size_of::<vec4_t>(),
                );
                color[3] = *setColor.add(3);
                (ctx.re.SetColor.unwrap())(color.as_ptr());
            }
            s = s.add(2);
            continue;
        }
        SCR_DrawChar(ctx, xx, y, size, *s as c_int);
        xx = c_ftoi(xx as f32 + size);
        s = s.add(1);
    }
    (ctx.re.SetColor.unwrap())(null());
}

pub unsafe fn SCR_DrawBigString(x: c_int, y: c_int, s: *const c_char, alpha: f32) {
    scr_draw_big_string(CLIENT.get(), x, y, s, alpha)
}

pub unsafe fn scr_draw_big_string(ctx: &mut Client, x: c_int, y: c_int, s: *const c_char, alpha: f32) {
    let mut color: [f32; 4] = [0.0; 4];

    color[2] = 1.0;
    color[1] = color[2];
    color[0] = color[1];
    color[3] = alpha;
    SCR_DrawStringExt(ctx, x, y, BIGCHAR_WIDTH as f32, s, color.as_mut_ptr(), QFALSE);
}

/*
==================
SCR_DrawSmallString[Color]

Draws a multi-colored string with a drop shadow, optionally forcing
to a fixed color.

Coordinates are at 640 by 480 virtual resolution
==================
*/
pub unsafe fn SCR_DrawSmallStringExt(x: c_int, y: c_int, string: *const c_char, setColor: *mut f32, forceColor: c_int) {
    scr_draw_small_string_ext(CLIENT.get(), x, y, string, setColor, forceColor)
}

pub unsafe fn scr_draw_small_string_ext(
    ctx: &mut Client,
    x: c_int,
    y: c_int,
    string: *const c_char,
    setColor: *mut f32,
    forceColor: c_int,
) {
    let mut color: vec4_t = [0.0; 4];
    let mut s: *const c_char;
    let mut xx: c_int;

    // draw the colored text
    s = string;
    xx = x;
    (ctx.re.SetColor.unwrap())(setColor);
    while *s != 0 {
        if Q_IsColorString(s) {
            if forceColor == 0 {
                Com_Memcpy(
                    color.as_mut_ptr() as *mut _,
                    color_table(ColorIndex(*s.add(1))) as *const _,
                    std::mem::size_of::<vec4_t>(),
                );
                color[3] = *setColor.add(3);
                (ctx.re.SetColor.unwrap())(color.as_ptr());
            }
            s = s.add(2);
            continue;
        }
        scr_draw_small_char(ctx, xx, y, *s as c_int);
        xx = xx.wrapping_add(SMALLCHAR_WIDTH);
        s = s.add(1);
    }
    (ctx.re.SetColor.unwrap())(null());
}

/*
** SCR_Strlen -- skips color escape codes
*/
pub unsafe fn SCR_Strlen(str: *const c_char) -> c_int {
    let mut s = str;
    let mut count: c_int = 0;

    while *s != 0 {
        if Q_IsColorString(s) {
            s = s.add(2);
        } else {
            count = count.wrapping_add(1);
            s = s.add(1);
        }
    }

    count
}

//===============================================================================

/*
=================
SCR_DrawDemoRecording
=================
*/
pub unsafe fn SCR_DrawDemoRecording() {
    scr_draw_demo_recording(CLIENT.get())
}

pub unsafe fn scr_draw_demo_recording(ctx: &mut Client) {
    let mut string: [c_char; 1024] = [0; 1024];
    let pos: c_int;

    if ctx.clc.demorecording == 0 {
        return;
    }
    if ctx.clc.spDemoRecording != 0 {
        return;
    }

    pos = FS_FTell(ctx.clc.demofile);
    // demoName is MAX_QPATH: the text fits in string[1024]
    sprintf(string.as_mut_ptr(), c!("RECORDING %s: %ik"), ctx.clc.demoName.as_ptr(), pos / 1024);

    // 320 - strlen( string ) * 4: size_t arithmetic, then cut to the int
    SCR_DrawStringExt(
        ctx,
        320usize.wrapping_sub(strlen(string.as_ptr()).wrapping_mul(4)) as c_int,
        20,
        8.0,
        string.as_ptr(),
        color_table(7),
        QTRUE,
    );
}

/*
===============================================================================

DEBUG GRAPH

===============================================================================
*/

/*
==============
SCR_DebugGraph
==============
*/
pub unsafe extern "C" fn SCR_DebugGraph(value: f32, color: c_int) {
    scr_debug_graph(CLIENT.get(), value, color)
}

pub unsafe fn scr_debug_graph(ctx: &mut Client, value: f32, color: c_int) {
    ctx.graphValues[(ctx.graphCurrent & 1023) as usize].value = value;
    ctx.graphValues[(ctx.graphCurrent & 1023) as usize].color = color;
    ctx.graphCurrent = ctx.graphCurrent.wrapping_add(1);
}

/*
==============
SCR_DrawDebugGraph
==============
*/
pub unsafe extern "C" fn SCR_DrawDebugGraph() {
    scr_draw_debug_graph(CLIENT.get())
}

pub unsafe fn scr_draw_debug_graph(ctx: &mut Client) {
    let mut a: c_int;
    let x: c_int;
    let y: c_int;
    let w: c_int;
    let mut i: c_int;
    let mut h: c_int;
    let mut v: f32;
    let mut _color: c_int;
    let height = cl_graphheight.get().integer();

    //
    // draw the graph
    //
    w = ctx.cls.glconfig.vidWidth;
    x = 0;
    y = ctx.cls.glconfig.vidHeight;
    (ctx.re.SetColor.unwrap())(color_table(0));
    (ctx.re.DrawStretchPic.unwrap())(
        x as f32,
        y.wrapping_sub(height) as f32,
        w as f32,
        height as f32,
        0.0,
        0.0,
        0.0,
        0.0,
        ctx.cls.whiteShader,
    );
    (ctx.re.SetColor.unwrap())(null());

    a = 0;
    while a < w {
        i = ctx.graphCurrent.wrapping_sub(1).wrapping_sub(a).wrapping_add(1024) & 1023;
        v = ctx.graphValues[i as usize].value;
        _color = ctx.graphValues[i as usize].color;
        v = v * cl_graphscale.get().integer() as f32 + cl_graphshift.get().integer() as f32;

        if v < 0.0 {
            v += height.wrapping_mul(1i32.wrapping_add(c_ftoi(-v / height as f32))) as f32;
        }
        // the C divides by zero for graphheight 0 (and traps on INT_MIN % -1)
        h = if height == 0 { 0 } else { c_ftoi(v).wrapping_rem(height) };
        (ctx.re.DrawStretchPic.unwrap())(
            x.wrapping_add(w).wrapping_sub(1).wrapping_sub(a) as f32,
            y.wrapping_sub(h) as f32,
            1.0,
            h as f32,
            0.0,
            0.0,
            0.0,
            0.0,
            ctx.cls.whiteShader,
        );
        a += 1;
    }
}

//=============================================================================

/*
==================
SCR_Init
==================
*/
pub unsafe fn SCR_Init() {
    cl_timegraph.set(CvarRef::from_ptr(Cvar_Get(c!("timegraph"), c!("0"), CVAR_CHEAT)));
    cl_debuggraph.set(CvarRef::from_ptr(Cvar_Get(c!("debuggraph"), c!("0"), CVAR_CHEAT)));
    cl_graphheight.set(CvarRef::from_ptr(Cvar_Get(c!("graphheight"), c!("32"), CVAR_CHEAT)));
    cl_graphscale.set(CvarRef::from_ptr(Cvar_Get(c!("graphscale"), c!("1"), CVAR_CHEAT)));
    cl_graphshift.set(CvarRef::from_ptr(Cvar_Get(c!("graphshift"), c!("0"), CVAR_CHEAT)));

    client!().scr_initialized = QTRUE as qboolean;
}

//=======================================================

/*
==================
SCR_DrawScreenField

This will be called twice if rendering in stereo mode
==================
*/
pub unsafe fn SCR_DrawScreenField(stereoFrame: stereoFrame_t) {
    (client!().re.BeginFrame.unwrap())(stereoFrame);

    // wide aspect ratio screens need to have the sides cleared
    // unless they are displaying game renderings
    if client!().cls.state != CA_ACTIVE {
        if client!().cls.glconfig.vidWidth.wrapping_mul(480) > client!().cls.glconfig.vidHeight.wrapping_mul(640) {
            (client!().re.SetColor.unwrap())(color_table(0));
            (client!().re.DrawStretchPic.unwrap())(
                0.0,
                0.0,
                client!().cls.glconfig.vidWidth as f32,
                client!().cls.glconfig.vidHeight as f32,
                0.0,
                0.0,
                0.0,
                0.0,
                client!().cls.whiteShader,
            );
            (client!().re.SetColor.unwrap())(null());
        }
    }

    if client!().uivm.is_null() {
        com_dprintf!(c!("draw screen without UI loaded\n"));
        return;
    }

    // if the menu is going to cover the entire screen, we
    // don't need to render anything under it
    if vm_call(client!().uivm, UI_IS_FULLSCREEN as c_int, &[]) == 0 {
        match client!().cls.state {
            CA_CINEMATIC => {
                SCR_DrawCinematic();
            }
            CA_DISCONNECTED => {
                // force menu up
                S_StopAllSounds();
                vm_call(client!().uivm, UI_SET_ACTIVE_MENU as c_int, &[UIMENU_MAIN as c_int]);
            }
            CA_CONNECTING | CA_CHALLENGING | CA_CONNECTED => {
                // connecting clients will only show the connection dialog
                // refresh to update the time
                vm_call(client!().uivm, UI_REFRESH as c_int, &[client!().cls.realtime]);
                vm_call(client!().uivm, UI_DRAW_CONNECT_SCREEN as c_int, &[QFALSE]);
            }
            CA_LOADING | CA_PRIMED => {
                // draw the game information screen and loading progress
                CL_CGameRendering(stereoFrame);

                // also draw the connection information, so it doesn't
                // flash away too briefly on local or lan games
                // refresh to update the time
                vm_call(client!().uivm, UI_REFRESH as c_int, &[client!().cls.realtime]);
                vm_call(client!().uivm, UI_DRAW_CONNECT_SCREEN as c_int, &[QTRUE]);
            }
            CA_ACTIVE => {
                CL_CGameRendering(stereoFrame);
                SCR_DrawDemoRecording();
            }
            _ => {
                com_error!(ERR_FATAL as c_int, c!("SCR_DrawScreenField: bad cls.state"));
            }
        }
    }

    // the menu draws next
    if (client!().cls.keyCatchers & KEYCATCH_UI) != 0 && !client!().uivm.is_null() {
        vm_call(client!().uivm, UI_REFRESH as c_int, &[client!().cls.realtime]);
    }

    // console draws next
    Con_DrawConsole();

    // debug graph can be drawn on top of anything
    if cl_debuggraph.get().integer() != 0 || cl_timegraph.get().integer() != 0 || cl_debugMove.get().integer() != 0 {
        SCR_DrawDebugGraph();
    }
}

/*
==================
SCR_UpdateScreen

This is called every frame, and can also be called explicitly to flush
text to the screen.
==================
*/
pub unsafe fn SCR_UpdateScreen() {
    if client!().scr_initialized == 0 {
        return; // not initialized yet
    }

    client!().scrRecursive = client!().scrRecursive.wrapping_add(1);
    if client!().scrRecursive > 2 {
        com_error!(ERR_FATAL as c_int, c!("SCR_UpdateScreen: recursively called"));
    }
    client!().scrRecursive = 1;

    // if running in stereo, we need to draw the frame twice
    if client!().cls.glconfig.stereoEnabled != 0 {
        SCR_DrawScreenField(STEREO_LEFT);
        SCR_DrawScreenField(STEREO_RIGHT);
    } else {
        SCR_DrawScreenField(STEREO_CENTER);
    }

    if com_speeds.get().integer() != 0 {
        (client!().re.EndFrame.unwrap())(addr_of_mut!(time_frontend), addr_of_mut!(time_backend));
    } else {
        (client!().re.EndFrame.unwrap())(null_mut(), null_mut());
    }

    client!().scrRecursive = 0;
}
