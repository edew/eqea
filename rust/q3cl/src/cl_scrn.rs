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
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use crate::types::{ClGuard, ClState};
use q3shared::com_err;
use q3shared::cvar::CvarCell;
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, CStr};
use std::sync::atomic::Ordering::Relaxed;

use q3shared::q_math::g_color_table;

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

/// q_shared.h's ColorIndex
#[inline]
fn ColorIndex(c: c_char) -> usize {
    ((c as c_int).wrapping_sub(b'0' as c_int) & 7) as usize
}

/// q_shared.h's Q_IsColorString on the text `b` (which the C ends with a
/// NUL) at `i`
#[inline]
pub(crate) fn is_color_string(b: &[u8], i: usize) -> bool {
    let at = |j: usize| b.get(j).copied().unwrap_or(0);
    at(i) == b'^' && at(i + 1) != 0 && at(i + 1) != b'^'
}

/*
================
SCR_AdjustFrom640

Adjusted for resolution and screen aspect ratio
================
*/
pub fn SCR_AdjustFrom640(
    cl: &ClState,
    x: Option<&mut f32>,
    y: Option<&mut f32>,
    w: Option<&mut f32>,
    h: Option<&mut f32>,
) {
    let xscale: f32;
    let yscale: f32;

    // (#if 0: adjust for wide screens)

    // scale for screen sizes
    xscale = (cl.cls.glconfig.vidWidth as f64 / 640.0) as f32;
    yscale = (cl.cls.glconfig.vidHeight as f64 / 480.0) as f32;
    if let Some(x) = x {
        *x *= xscale;
    }
    if let Some(y) = y {
        *y *= yscale;
    }
    if let Some(w) = w {
        *w *= xscale;
    }
    if let Some(h) = h {
        *h *= yscale;
    }
}

/*
================
SCR_FillRect

Coordinates are 640*480 virtual values
=================
*/
pub fn SCR_FillRect(cl: &ClState, mut x: f32, mut y: f32, mut width: f32, mut height: f32, color: &vec4_t) {
    let re = cl.re.unwrap();
    re.SetColor(Some(color));

    SCR_AdjustFrom640(cl, Some(&mut x), Some(&mut y), Some(&mut width), Some(&mut height));
    re.DrawStretchPic(x, y, width, height, 0.0, 0.0, 0.0, 0.0, cl.cls.whiteShader);

    re.SetColor(None);
}

/*
================
SCR_DrawPic

Coordinates are 640*480 virtual values
=================
*/
pub fn SCR_DrawPic(cl: &ClState, mut x: f32, mut y: f32, mut width: f32, mut height: f32, hShader: qhandle_t) {
    SCR_AdjustFrom640(cl, Some(&mut x), Some(&mut y), Some(&mut width), Some(&mut height));
    cl.re.unwrap().DrawStretchPic(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

/*
** SCR_DrawChar
** chars are drawn at 640*480 virtual screen size
*/
pub fn SCR_DrawChar(cl: &ClState, x: c_int, y: c_int, mut size: f32, mut ch: c_int) {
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
    SCR_AdjustFrom640(cl, Some(&mut ax), Some(&mut ay), Some(&mut aw), Some(&mut ah));

    row = ch >> 4;
    col = ch & 15;

    frow = (row as f64 * 0.0625) as f32;
    fcol = (col as f64 * 0.0625) as f32;
    size = 0.0625;

    cl.re.unwrap().DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + size, frow + size, cl.cls.charSetShader);
}

/*
** SCR_DrawSmallChar
** small chars are drawn at native screen resolution
*/
pub fn SCR_DrawSmallChar(cl: &ClState, x: c_int, y: c_int, mut ch: c_int) {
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

    cl.re.unwrap().DrawStretchPic(
        x as f32,
        y as f32,
        SMALLCHAR_WIDTH as f32,
        SMALLCHAR_HEIGHT as f32,
        fcol,
        frow,
        fcol + size,
        frow + size,
        cl.cls.charSetShader,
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
pub fn SCR_DrawStringExt(
    cl: &ClState,
    x: c_int,
    y: c_int,
    size: f32,
    string: &CStr,
    setColor: &vec4_t,
    forceColor: c_int,
) {
    let re = cl.re.unwrap();
    let mut color: vec4_t = [0.0; 4];
    let s = string.to_bytes();
    let mut i: usize;
    let mut xx: c_int;

    // draw the drop shadow
    color[2] = 0.0;
    color[1] = color[2];
    color[0] = color[1];
    color[3] = setColor[3];
    re.SetColor(Some(&color));
    i = 0;
    xx = x;
    while i < s.len() {
        if is_color_string(s, i) {
            i += 2;
            continue;
        }
        SCR_DrawChar(cl, xx.wrapping_add(2), y.wrapping_add(2), size, s[i] as c_char as c_int);
        xx = c_ftoi(xx as f32 + size);
        i += 1;
    }

    // draw the colored text
    i = 0;
    xx = x;
    re.SetColor(Some(setColor));
    while i < s.len() {
        if is_color_string(s, i) {
            if forceColor == 0 {
                color = g_color_table[ColorIndex(s[i + 1] as c_char)];
                color[3] = setColor[3];
                re.SetColor(Some(&color));
            }
            i += 2;
            continue;
        }
        SCR_DrawChar(cl, xx, y, size, s[i] as c_char as c_int);
        xx = c_ftoi(xx as f32 + size);
        i += 1;
    }
    re.SetColor(None);
}

pub fn SCR_DrawBigString(cl: &ClState, x: c_int, y: c_int, s: &CStr, alpha: f32) {
    let mut color: [f32; 4] = [0.0; 4];

    color[2] = 1.0;
    color[1] = color[2];
    color[0] = color[1];
    color[3] = alpha;
    SCR_DrawStringExt(cl, x, y, BIGCHAR_WIDTH as f32, s, &color, QFALSE);
}

/*
==================
SCR_DrawSmallString[Color]

Draws a multi-colored string with a drop shadow, optionally forcing
to a fixed color.

Coordinates are at 640 by 480 virtual resolution
==================
*/
pub fn SCR_DrawSmallStringExt(cl: &ClState, x: c_int, y: c_int, string: &CStr, setColor: &vec4_t, forceColor: c_int) {
    let re = cl.re.unwrap();
    let mut color: vec4_t;
    let s = string.to_bytes();
    let mut i: usize = 0;
    let mut xx: c_int;

    // draw the colored text
    xx = x;
    re.SetColor(Some(setColor));
    while i < s.len() {
        if is_color_string(s, i) {
            if forceColor == 0 {
                color = g_color_table[ColorIndex(s[i + 1] as c_char)];
                color[3] = setColor[3];
                re.SetColor(Some(&color));
            }
            i += 2;
            continue;
        }
        SCR_DrawSmallChar(cl, xx, y, s[i] as c_char as c_int);
        xx = xx.wrapping_add(SMALLCHAR_WIDTH);
        i += 1;
    }
    re.SetColor(None);
}

//===============================================================================

/*
=================
SCR_DrawDemoRecording
=================
*/
pub fn SCR_DrawDemoRecording(cl: &ClState) -> ComResult<()> {
    if cl.clc.demorecording == 0 {
        return Ok(());
    }
    if cl.clc.spDemoRecording != 0 {
        return Ok(());
    }

    let pos: c_int = FS_FTell(cl.clc.demofile)?;
    // demoName is MAX_QPATH: the text fits in string[1024]
    let mut string: [c_char; 1024] = [0; 1024];
    com_sprintf!(&mut string, c"RECORDING %s: %ik", &cl.clc.demoName, pos / 1024);
    let string = q3shared::q_shared::cstr(&string);

    // 320 - strlen( string ) * 4: size_t arithmetic, then cut to the int
    SCR_DrawStringExt(
        cl,
        320usize.wrapping_sub(string.to_bytes().len().wrapping_mul(4)) as c_int,
        20,
        8.0,
        &string,
        &g_color_table[7],
        QTRUE,
    );
    Ok(())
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
pub fn SCR_DebugGraph(cl: &mut ClState, value: f32, color: c_int) {
    cl.graphValues[(cl.graphCurrent & 1023) as usize].value = value;
    cl.graphValues[(cl.graphCurrent & 1023) as usize].color = color;
    cl.graphCurrent = cl.graphCurrent.wrapping_add(1);
}

/*
==============
SCR_DrawDebugGraph
==============
*/
pub fn SCR_DrawDebugGraph(cl: &ClState) {
    let re = cl.re.unwrap();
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
    w = cl.cls.glconfig.vidWidth;
    x = 0;
    y = cl.cls.glconfig.vidHeight;
    re.SetColor(Some(&g_color_table[0]));
    re.DrawStretchPic(
        x as f32,
        y.wrapping_sub(height) as f32,
        w as f32,
        height as f32,
        0.0,
        0.0,
        0.0,
        0.0,
        cl.cls.whiteShader,
    );
    re.SetColor(None);

    a = 0;
    while a < w {
        i = cl.graphCurrent.wrapping_sub(1).wrapping_sub(a).wrapping_add(1024) & 1023;
        v = cl.graphValues[i as usize].value;
        _color = cl.graphValues[i as usize].color;
        v = v * cl_graphscale.get().integer() as f32 + cl_graphshift.get().integer() as f32;

        if v < 0.0 {
            v += height.wrapping_mul(1i32.wrapping_add(c_ftoi(-v / height as f32))) as f32;
        }
        // the C divides by zero for graphheight 0 (and traps on INT_MIN % -1)
        h = if height == 0 { 0 } else { c_ftoi(v).wrapping_rem(height) };
        re.DrawStretchPic(
            x.wrapping_add(w).wrapping_sub(1).wrapping_sub(a) as f32,
            y.wrapping_sub(h) as f32,
            1.0,
            h as f32,
            0.0,
            0.0,
            0.0,
            0.0,
            cl.cls.whiteShader,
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
pub fn SCR_Init(cl: &mut ClState) -> ComResult<()> {
    cl_timegraph.set(Some(Cvar_Get(c"timegraph", c"0", CVAR_CHEAT)?));
    cl_debuggraph.set(Some(Cvar_Get(c"debuggraph", c"0", CVAR_CHEAT)?));
    cl_graphheight.set(Some(Cvar_Get(c"graphheight", c"32", CVAR_CHEAT)?));
    cl_graphscale.set(Some(Cvar_Get(c"graphscale", c"1", CVAR_CHEAT)?));
    cl_graphshift.set(Some(Cvar_Get(c"graphshift", c"0", CVAR_CHEAT)?));

    cl.scr_initialized = QTRUE as qboolean;
    Ok(())
}

//=======================================================

/*
==================
SCR_DrawScreenField
==================
*/
pub fn SCR_DrawScreenField(g: &mut ClGuard, stereoFrame: stereoFrame_t) -> ComResult<()> {
    let re = g.re.unwrap();
    re.BeginFrame(stereoFrame);

    // wide aspect ratio screens need to have the sides cleared
    // unless they are displaying game renderings
    if g.cls.state != CA_ACTIVE {
        if g.cls.glconfig.vidWidth.wrapping_mul(480) > g.cls.glconfig.vidHeight.wrapping_mul(640) {
            re.SetColor(Some(&g_color_table[0]));
            re.DrawStretchPic(
                0.0,
                0.0,
                g.cls.glconfig.vidWidth as f32,
                g.cls.glconfig.vidHeight as f32,
                0.0,
                0.0,
                0.0,
                0.0,
                g.cls.whiteShader,
            );
            re.SetColor(None);
        }
    }

    if crate::types::uivm().is_none() {
        com_dprintf!(c!("draw screen without UI loaded\n"));
        return Ok(());
    }

    // if the menu is going to cover the entire screen, we
    // don't need to render anything under it
    if !crate::cl_ui::ui_is_fullscreen(g)? {
        let state = g.cls.state;
        match state {
            CA_CINEMATIC => {
                SCR_DrawCinematic(g);
            }
            CA_DISCONNECTED => {
                // force menu up
                S_StopAllSounds()?;
                crate::cl_ui::ui_set_active_menu(g, UIMENU_MAIN)?;
            }
            CA_CONNECTING | CA_CHALLENGING | CA_CONNECTED => {
                // connecting clients will only show the connection dialog
                // refresh to update the time
                let realtime = g.cls.realtime;
                crate::cl_ui::ui_refresh(g, realtime)?;
                crate::cl_ui::ui_draw_connect_screen(g, false)?;
            }
            CA_LOADING | CA_PRIMED => {
                // draw the game information screen and loading progress
                CL_CGameRendering(g, stereoFrame)?;

                // also draw the connection information, so it doesn't
                // flash away too briefly on local or lan games
                // refresh to update the time
                let realtime = g.cls.realtime;
                crate::cl_ui::ui_refresh(g, realtime)?;
                crate::cl_ui::ui_draw_connect_screen(g, true)?;
            }
            CA_ACTIVE => {
                CL_CGameRendering(g, stereoFrame)?;
                SCR_DrawDemoRecording(g)?;
            }
            _ => {
                return com_err!(ERR_FATAL as c_int, c!("SCR_DrawScreenField: bad cls.state"));
            }
        }
    }

    // the menu draws next
    if (g.cls.keyCatchers & KEYCATCH_UI) != 0 && crate::types::uivm().is_some() {
        let realtime = g.cls.realtime;
        crate::cl_ui::ui_refresh(g, realtime)?;
    }

    // console draws next
    Con_DrawConsole(g)?;

    // debug graph can be drawn on top of anything
    if cl_debuggraph.get().integer() != 0 || cl_timegraph.get().integer() != 0 || cl_debugMove.get().integer() != 0 {
        SCR_DrawDebugGraph(g);
    }
    Ok(())
}

/*
==================
SCR_UpdateScreen

This is called every frame, and can also be called explicitly to flush
text to the screen.
==================
*/
pub fn SCR_UpdateScreen(g: &mut ClGuard) -> ComResult<()> {
    if g.scr_initialized == 0 {
        return Ok(()); // not initialized yet
    }

    g.scrRecursive = g.scrRecursive.wrapping_add(1);
    if g.scrRecursive > 2 {
        return com_err!(ERR_FATAL as c_int, c!("SCR_UpdateScreen: recursively called"));
    }
    g.scrRecursive = 1;

    // the renderer never sets glconfig.stereoEnabled
    SCR_DrawScreenField(g, STEREO_CENTER)?;

    let re = g.re.unwrap();
    if com_speeds.get().integer() != 0 {
        let mut frontend = time_frontend.load(Relaxed);
        let mut backend = time_backend.load(Relaxed);
        re.EndFrame(Some(&mut frontend), Some(&mut backend));
        time_frontend.store(frontend, Relaxed);
        time_backend.store(backend, Relaxed);
    } else {
        re.EndFrame(None, None);
    }

    g.scrRecursive = 0;
    Ok(())
}
