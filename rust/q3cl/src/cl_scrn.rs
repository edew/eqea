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

use std::ffi::{c_char, c_int};

use q3shared::q_math::g_color_table;
use q3shared::q_shared::Q_IsColorString;

use crate::cl_cgame::CL_CGameRendering;
use crate::cl_cin::SCR_DrawCinematic;
use crate::cl_console::Con_DrawConsole;
use crate::cl_main::{cl_debugMove, clc, cls, re};
use crate::cl_ui::uivm;
use crate::shared::*;
use crate::snd_dma::S_StopAllSounds;

/// ready to draw
#[no_mangle]
pub static mut scr_initialized: qboolean = 0;

#[no_mangle]
pub static mut cl_timegraph: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut cl_debuggraph: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut cl_graphheight: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut cl_graphscale: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut cl_graphshift: *mut cvar_t = null_mut();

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
#[no_mangle]
pub unsafe extern "C" fn SCR_DrawNamedPic(
    mut x: f32,
    mut y: f32,
    mut width: f32,
    mut height: f32,
    picname: *const c_char,
) {
    let hShader: qhandle_t;

    // assert( width != 0 ); (compiled out)

    hShader = (re.RegisterShader.unwrap())(picname);
    SCR_AdjustFrom640(&mut x, &mut y, &mut width, &mut height);
    (re.DrawStretchPic.unwrap())(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

/*
================
SCR_AdjustFrom640

Adjusted for resolution and screen aspect ratio
================
*/
#[no_mangle]
pub unsafe extern "C" fn SCR_AdjustFrom640(x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32) {
    let xscale: f32;
    let yscale: f32;

    // (#if 0: adjust for wide screens)

    // scale for screen sizes
    xscale = (cls.glconfig.vidWidth as f64 / 640.0) as f32;
    yscale = (cls.glconfig.vidHeight as f64 / 480.0) as f32;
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
#[no_mangle]
pub unsafe extern "C" fn SCR_FillRect(mut x: f32, mut y: f32, mut width: f32, mut height: f32, color: *const f32) {
    (re.SetColor.unwrap())(color);

    SCR_AdjustFrom640(&mut x, &mut y, &mut width, &mut height);
    (re.DrawStretchPic.unwrap())(x, y, width, height, 0.0, 0.0, 0.0, 0.0, cls.whiteShader);

    (re.SetColor.unwrap())(null());
}

/*
================
SCR_DrawPic

Coordinates are 640*480 virtual values
=================
*/
#[no_mangle]
pub unsafe extern "C" fn SCR_DrawPic(mut x: f32, mut y: f32, mut width: f32, mut height: f32, hShader: qhandle_t) {
    SCR_AdjustFrom640(&mut x, &mut y, &mut width, &mut height);
    (re.DrawStretchPic.unwrap())(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

/*
** SCR_DrawChar
** chars are drawn at 640*480 virtual screen size
*/
pub unsafe fn SCR_DrawChar(x: c_int, y: c_int, mut size: f32, mut ch: c_int) {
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
    SCR_AdjustFrom640(&mut ax, &mut ay, &mut aw, &mut ah);

    row = ch >> 4;
    col = ch & 15;

    frow = (row as f64 * 0.0625) as f32;
    fcol = (col as f64 * 0.0625) as f32;
    size = 0.0625;

    (re.DrawStretchPic.unwrap())(ax, ay, aw, ah, fcol, frow, fcol + size, frow + size, cls.charSetShader);
}

/*
** SCR_DrawSmallChar
** small chars are drawn at native screen resolution
*/
#[no_mangle]
pub unsafe extern "C" fn SCR_DrawSmallChar(x: c_int, y: c_int, mut ch: c_int) {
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

    (re.DrawStretchPic.unwrap())(
        x as f32,
        y as f32,
        SMALLCHAR_WIDTH as f32,
        SMALLCHAR_HEIGHT as f32,
        fcol,
        frow,
        fcol + size,
        frow + size,
        cls.charSetShader,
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
#[no_mangle]
pub unsafe extern "C" fn SCR_DrawStringExt(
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
    (re.SetColor.unwrap())(color.as_ptr());
    s = string;
    xx = x;
    while *s != 0 {
        if Q_IsColorString(s) {
            s = s.add(2);
            continue;
        }
        SCR_DrawChar(xx.wrapping_add(2), y.wrapping_add(2), size, *s as c_int);
        xx = c_ftoi(xx as f32 + size);
        s = s.add(1);
    }

    // draw the colored text
    s = string;
    xx = x;
    (re.SetColor.unwrap())(setColor);
    while *s != 0 {
        if Q_IsColorString(s) {
            if forceColor == 0 {
                Com_Memcpy(
                    color.as_mut_ptr() as *mut _,
                    color_table(ColorIndex(*s.add(1))) as *const _,
                    std::mem::size_of::<vec4_t>(),
                );
                color[3] = *setColor.add(3);
                (re.SetColor.unwrap())(color.as_ptr());
            }
            s = s.add(2);
            continue;
        }
        SCR_DrawChar(xx, y, size, *s as c_int);
        xx = c_ftoi(xx as f32 + size);
        s = s.add(1);
    }
    (re.SetColor.unwrap())(null());
}

#[no_mangle]
pub unsafe extern "C" fn SCR_DrawBigString(x: c_int, y: c_int, s: *const c_char, alpha: f32) {
    let mut color: [f32; 4] = [0.0; 4];

    color[2] = 1.0;
    color[1] = color[2];
    color[0] = color[1];
    color[3] = alpha;
    SCR_DrawStringExt(x, y, BIGCHAR_WIDTH as f32, s, color.as_mut_ptr(), QFALSE);
}

#[no_mangle]
pub unsafe extern "C" fn SCR_DrawBigStringColor(x: c_int, y: c_int, s: *const c_char, color: *mut f32) {
    SCR_DrawStringExt(x, y, BIGCHAR_WIDTH as f32, s, color, QTRUE);
}

/*
==================
SCR_DrawSmallString[Color]

Draws a multi-colored string with a drop shadow, optionally forcing
to a fixed color.

Coordinates are at 640 by 480 virtual resolution
==================
*/
#[no_mangle]
pub unsafe extern "C" fn SCR_DrawSmallStringExt(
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
    (re.SetColor.unwrap())(setColor);
    while *s != 0 {
        if Q_IsColorString(s) {
            if forceColor == 0 {
                Com_Memcpy(
                    color.as_mut_ptr() as *mut _,
                    color_table(ColorIndex(*s.add(1))) as *const _,
                    std::mem::size_of::<vec4_t>(),
                );
                color[3] = *setColor.add(3);
                (re.SetColor.unwrap())(color.as_ptr());
            }
            s = s.add(2);
            continue;
        }
        SCR_DrawSmallChar(xx, y, *s as c_int);
        xx = xx.wrapping_add(SMALLCHAR_WIDTH);
        s = s.add(1);
    }
    (re.SetColor.unwrap())(null());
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

/*
** SCR_GetBigStringWidth
*/
#[no_mangle]
pub unsafe extern "C" fn SCR_GetBigStringWidth(str: *const c_char) -> c_int {
    SCR_Strlen(str).wrapping_mul(16)
}

//===============================================================================

/*
=================
SCR_DrawDemoRecording
=================
*/
#[no_mangle]
pub unsafe extern "C" fn SCR_DrawDemoRecording() {
    let mut string: [c_char; 1024] = [0; 1024];
    let pos: c_int;

    if clc.demorecording == 0 {
        return;
    }
    if clc.spDemoRecording != 0 {
        return;
    }

    pos = FS_FTell(clc.demofile);
    // demoName is MAX_QPATH: the text fits in string[1024]
    sprintf(string.as_mut_ptr(), c!("RECORDING %s: %ik"), clc.demoName.as_ptr(), pos / 1024);

    // 320 - strlen( string ) * 4: size_t arithmetic, then cut to the int
    SCR_DrawStringExt(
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

pub static mut current: c_int = 0;
pub static mut values: [graphsamp_t; 1024] = [graphsamp_t { value: 0.0, color: 0 }; 1024];

/*
==============
SCR_DebugGraph
==============
*/
#[no_mangle]
pub unsafe extern "C" fn SCR_DebugGraph(value: f32, color: c_int) {
    values[(current & 1023) as usize].value = value;
    values[(current & 1023) as usize].color = color;
    current = current.wrapping_add(1);
}

/*
==============
SCR_DrawDebugGraph
==============
*/
#[no_mangle]
pub unsafe extern "C" fn SCR_DrawDebugGraph() {
    let mut a: c_int;
    let x: c_int;
    let y: c_int;
    let w: c_int;
    let mut i: c_int;
    let mut h: c_int;
    let mut v: f32;
    let mut _color: c_int;
    let height = cv(cl_graphheight).integer;

    //
    // draw the graph
    //
    w = cls.glconfig.vidWidth;
    x = 0;
    y = cls.glconfig.vidHeight;
    (re.SetColor.unwrap())(color_table(0));
    (re.DrawStretchPic.unwrap())(
        x as f32,
        y.wrapping_sub(height) as f32,
        w as f32,
        height as f32,
        0.0,
        0.0,
        0.0,
        0.0,
        cls.whiteShader,
    );
    (re.SetColor.unwrap())(null());

    a = 0;
    while a < w {
        i = current.wrapping_sub(1).wrapping_sub(a).wrapping_add(1024) & 1023;
        v = values[i as usize].value;
        _color = values[i as usize].color;
        v = v * cv(cl_graphscale).integer as f32 + cv(cl_graphshift).integer as f32;

        if v < 0.0 {
            v += height.wrapping_mul(1i32.wrapping_add(c_ftoi(-v / height as f32))) as f32;
        }
        // the C divides by zero for graphheight 0 (and traps on INT_MIN % -1)
        h = if height == 0 { 0 } else { c_ftoi(v).wrapping_rem(height) };
        (re.DrawStretchPic.unwrap())(
            x.wrapping_add(w).wrapping_sub(1).wrapping_sub(a) as f32,
            y.wrapping_sub(h) as f32,
            1.0,
            h as f32,
            0.0,
            0.0,
            0.0,
            0.0,
            cls.whiteShader,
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
#[no_mangle]
pub unsafe extern "C" fn SCR_Init() {
    cl_timegraph = Cvar_Get(c!("timegraph"), c!("0"), CVAR_CHEAT);
    cl_debuggraph = Cvar_Get(c!("debuggraph"), c!("0"), CVAR_CHEAT);
    cl_graphheight = Cvar_Get(c!("graphheight"), c!("32"), CVAR_CHEAT);
    cl_graphscale = Cvar_Get(c!("graphscale"), c!("1"), CVAR_CHEAT);
    cl_graphshift = Cvar_Get(c!("graphshift"), c!("0"), CVAR_CHEAT);

    scr_initialized = QTRUE as qboolean;
}

//=======================================================

/*
==================
SCR_DrawScreenField

This will be called twice if rendering in stereo mode
==================
*/
#[no_mangle]
pub unsafe extern "C" fn SCR_DrawScreenField(stereoFrame: stereoFrame_t) {
    (re.BeginFrame.unwrap())(stereoFrame);

    // wide aspect ratio screens need to have the sides cleared
    // unless they are displaying game renderings
    if cls.state != CA_ACTIVE {
        if cls.glconfig.vidWidth.wrapping_mul(480) > cls.glconfig.vidHeight.wrapping_mul(640) {
            (re.SetColor.unwrap())(color_table(0));
            (re.DrawStretchPic.unwrap())(
                0.0,
                0.0,
                cls.glconfig.vidWidth as f32,
                cls.glconfig.vidHeight as f32,
                0.0,
                0.0,
                0.0,
                0.0,
                cls.whiteShader,
            );
            (re.SetColor.unwrap())(null());
        }
    }

    if uivm.is_null() {
        Com_DPrintf(c!("draw screen without UI loaded\n"));
        return;
    }

    // if the menu is going to cover the entire screen, we
    // don't need to render anything under it
    if VM_Call(uivm, UI_IS_FULLSCREEN as c_int) == 0 {
        match cls.state {
            CA_CINEMATIC => {
                SCR_DrawCinematic();
            }
            CA_DISCONNECTED => {
                // force menu up
                S_StopAllSounds();
                VM_Call(uivm, UI_SET_ACTIVE_MENU as c_int, UIMENU_MAIN as c_int);
            }
            CA_CONNECTING | CA_CHALLENGING | CA_CONNECTED => {
                // connecting clients will only show the connection dialog
                // refresh to update the time
                VM_Call(uivm, UI_REFRESH as c_int, cls.realtime);
                VM_Call(uivm, UI_DRAW_CONNECT_SCREEN as c_int, QFALSE);
            }
            CA_LOADING | CA_PRIMED => {
                // draw the game information screen and loading progress
                CL_CGameRendering(stereoFrame);

                // also draw the connection information, so it doesn't
                // flash away too briefly on local or lan games
                // refresh to update the time
                VM_Call(uivm, UI_REFRESH as c_int, cls.realtime);
                VM_Call(uivm, UI_DRAW_CONNECT_SCREEN as c_int, QTRUE);
            }
            CA_ACTIVE => {
                CL_CGameRendering(stereoFrame);
                SCR_DrawDemoRecording();
            }
            _ => {
                Com_Error(ERR_FATAL as c_int, c!("SCR_DrawScreenField: bad cls.state"));
            }
        }
    }

    // the menu draws next
    if (cls.keyCatchers & KEYCATCH_UI) != 0 && !uivm.is_null() {
        VM_Call(uivm, UI_REFRESH as c_int, cls.realtime);
    }

    // console draws next
    Con_DrawConsole();

    // debug graph can be drawn on top of anything
    if cv(cl_debuggraph).integer != 0 || cv(cl_timegraph).integer != 0 || cv(cl_debugMove).integer != 0 {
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
#[no_mangle]
pub unsafe extern "C" fn SCR_UpdateScreen() {
    static mut recursive: c_int = 0;

    if scr_initialized == 0 {
        return; // not initialized yet
    }

    recursive = recursive.wrapping_add(1);
    if recursive > 2 {
        Com_Error(ERR_FATAL as c_int, c!("SCR_UpdateScreen: recursively called"));
    }
    recursive = 1;

    // if running in stereo, we need to draw the frame twice
    if cls.glconfig.stereoEnabled != 0 {
        SCR_DrawScreenField(STEREO_LEFT);
        SCR_DrawScreenField(STEREO_RIGHT);
    } else {
        SCR_DrawScreenField(STEREO_CENTER);
    }

    if cv(com_speeds).integer != 0 {
        (re.EndFrame.unwrap())(addr_of_mut!(time_frontend), addr_of_mut!(time_backend));
    } else {
        (re.EndFrame.unwrap())(null_mut(), null_mut());
    }

    recursive = 0;
}
