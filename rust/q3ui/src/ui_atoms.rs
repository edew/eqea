//! ui_atoms.c: user interface building blocks and support functions.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

#[no_mangle]
pub static mut uis: uiStatic_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut m_entersound: qboolean = 0; // after a frame, so caching won't disrupt the sound

// these are here so the functions in q_shared.c can link
// (#ifndef UI_HARD_LINKED; Rust calls them as ui_local_h's Com_Error ...)
mod variadics {
    use super::*;

    unsafe extern "C" fn com_error(_level: c_int, error: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), error, argptr);

        trap_Error(va(c!("%s"), text.as_ptr()));
    }
    q3shared::variadic!(Com_Error / 2 => com_error);

    unsafe extern "C" fn com_printf(msg: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), msg, argptr);

        trap_Print(va(c!("%s"), text.as_ptr()));
    }
    q3shared::variadic!(Com_Printf / 1 => com_printf);
}

/*
=================
UI_ClampCvar
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_ClampCvar(min: f32, max: f32, value: f32) -> f32 {
    if value < min {
        return min;
    }
    if value > max {
        return max;
    }
    value
}

/*
=================
UI_StartDemoLoop
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_StartDemoLoop() {
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("d1\n"));
}

/*
=================
UI_PushMenu
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_PushMenu(menu: *mut menuframework_s) {
    let mut i: c_int;
    let mut item: *mut menucommon_s;

    // avoid stacking menus invoked by hotkeys
    i = 0;
    while i < uis.menusp {
        if uis.stack[i as usize] == menu {
            uis.menusp = i;
            break;
        }
        i += 1;
    }

    if i == uis.menusp {
        if uis.menusp >= MAX_MENUDEPTH {
            trap_Error(c!("UI_PushMenu: menu stack overflow"));
        }

        uis.stack[uis.menusp as usize] = menu;
        uis.menusp += 1;
    }

    uis.activemenu = menu;

    // default cursor position
    (*menu).cursor = 0;
    (*menu).cursor_prev = 0;

    m_entersound = qtrue;

    trap_Key_SetCatcher(KEYCATCH_UI);

    // force first available item to have focus
    i = 0;
    while i < (*menu).nitems {
        item = (*menu).items[i as usize] as *mut menucommon_s;
        if (*item).flags & (QMF_GRAYED | QMF_MOUSEONLY | QMF_INACTIVE) == 0 {
            (*menu).cursor_prev = -1;
            Menu_SetCursor(menu, i);
            break;
        }
        i += 1;
    }

    uis.firstdraw = qtrue;
}

/*
=================
UI_PopMenu
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_PopMenu() {
    trap_S_StartLocalSound(menu_out_sound, CHAN_LOCAL_SOUND as c_int);

    uis.menusp -= 1;

    if uis.menusp < 0 {
        trap_Error(c!("UI_PopMenu: menu stack underflow"));
    }

    if uis.menusp != 0 {
        uis.activemenu = uis.stack[(uis.menusp - 1) as usize];
        uis.firstdraw = qtrue;
    } else {
        UI_ForceMenuOff();
    }
}

#[no_mangle]
pub unsafe extern "C" fn UI_ForceMenuOff() {
    uis.menusp = 0;
    uis.activemenu = null_mut();

    trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
    trap_Key_ClearStates();
    trap_Cvar_Set(c!("cl_paused"), c!("0"));
}

/*
=================
UI_LerpColor
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_LerpColor(a: *mut vec_t, b: *mut vec_t, c: *mut vec_t, t: f32) {
    // lerp and clamp each component
    for i in 0..4 {
        *c.add(i) = *a.add(i) + t * (*b.add(i) - *a.add(i));
        if *c.add(i) < 0.0 {
            *c.add(i) = 0.0;
        } else if *c.add(i) > 1.0 {
            *c.add(i) = 1.0;
        }
    }
}

/*
=================
UI_DrawProportionalString2
=================
*/
#[rustfmt::skip]
static mut propMap: [[c_int; 3]; 128] = [
[0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],
[0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],

[0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],
[0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],

[0, 0, PROP_SPACE_WIDTH],		// SPACE
[11, 122, 7],	// !
[154, 181, 14],	// "
[55, 122, 17],	// #
[79, 122, 18],	// $
[101, 122, 23],	// %
[153, 122, 18],	// &
[9, 93, 7],		// '
[207, 122, 8],	// (
[230, 122, 9],	// )
[177, 122, 18],	// *
[30, 152, 18],	// +
[85, 181, 7],	// ,
[34, 93, 11],	// -
[110, 181, 6],	// .
[130, 152, 14],	// /

[22, 64, 17],	// 0
[41, 64, 12],	// 1
[58, 64, 17],	// 2
[78, 64, 18],	// 3
[98, 64, 19],	// 4
[120, 64, 18],	// 5
[141, 64, 18],	// 6
[204, 64, 16],	// 7
[162, 64, 17],	// 8
[182, 64, 18],	// 9
[59, 181, 7],	// :
[35,181, 7],	// ;
[203, 152, 14],	// <
[56, 93, 14],	// =
[228, 152, 14],	// >
[177, 181, 18],	// ?

[28, 122, 22],	// @
[5, 4, 18],		// A
[27, 4, 18],	// B
[48, 4, 18],	// C
[69, 4, 17],	// D
[90, 4, 13],	// E
[106, 4, 13],	// F
[121, 4, 18],	// G
[143, 4, 17],	// H
[164, 4, 8],	// I
[175, 4, 16],	// J
[195, 4, 18],	// K
[216, 4, 12],	// L
[230, 4, 23],	// M
[6, 34, 18],	// N
[27, 34, 18],	// O

[48, 34, 18],	// P
[68, 34, 18],	// Q
[90, 34, 17],	// R
[110, 34, 18],	// S
[130, 34, 14],	// T
[146, 34, 18],	// U
[166, 34, 19],	// V
[185, 34, 29],	// W
[215, 34, 18],	// X
[234, 34, 18],	// Y
[5, 64, 14],	// Z
[60, 152, 7],	// [
[106, 151, 13],	// '\'
[83, 152, 7],	// ]
[128, 122, 17],	// ^
[4, 152, 21],	// _

[134, 181, 5],	// '
[5, 4, 18],		// A
[27, 4, 18],	// B
[48, 4, 18],	// C
[69, 4, 17],	// D
[90, 4, 13],	// E
[106, 4, 13],	// F
[121, 4, 18],	// G
[143, 4, 17],	// H
[164, 4, 8],	// I
[175, 4, 16],	// J
[195, 4, 18],	// K
[216, 4, 12],	// L
[230, 4, 23],	// M
[6, 34, 18],	// N
[27, 34, 18],	// O

[48, 34, 18],	// P
[68, 34, 18],	// Q
[90, 34, 17],	// R
[110, 34, 18],	// S
[130, 34, 14],	// T
[146, 34, 18],	// U
[166, 34, 19],	// V
[185, 34, 29],	// W
[215, 34, 18],	// X
[234, 34, 18],	// Y
[5, 64, 14],	// Z
[153, 152, 13],	// {
[11, 181, 5],	// |
[180, 152, 13],	// }
[79, 93, 17],	// ~
[0, 0, -1]		// DEL
];

#[rustfmt::skip]
static mut propMapB: [[c_int; 3]; 26] = [
[11, 12, 33],
[49, 12, 31],
[85, 12, 31],
[120, 12, 30],
[156, 12, 21],
[183, 12, 21],
[207, 12, 32],

[13, 55, 30],
[49, 55, 13],
[66, 55, 29],
[101, 55, 31],
[135, 55, 21],
[158, 55, 40],
[204, 55, 32],

[12, 97, 31],
[48, 97, 31],
[82, 97, 30],
[118, 97, 30],
[153, 97, 30],
[185, 97, 25],
[213, 97, 30],

[11, 139, 32],
[42, 139, 51],
[93, 139, 32],
[126, 139, 31],
[158, 139, 25],
];

const PROPB_GAP_WIDTH: c_int = 4;
const PROPB_SPACE_WIDTH: c_int = 12;
const PROPB_HEIGHT: c_int = 36;

// bk001205 - code below duplicated in cgame/cg_drawtools.c
// bk001205 - FIXME: does this belong in ui_shared.c?
/*
=================
UI_DrawBannerString
=================
*/
unsafe fn UI_DrawBannerString2(x: c_int, y: c_int, str_: *const c_char, color: *mut vec_t) {
    let mut s: *const c_char;
    let mut ch: c_uchar; // bk001204 - unsigned
    let mut ax: f32;
    let ay: f32;
    let mut aw: f32;
    let mut ah: f32;
    let mut frow: f32;
    let mut fcol: f32;
    let mut fwidth: f32;
    let mut fheight: f32;

    // draw the colored text
    trap_R_SetColor(color);

    ax = x as f32 * uis.scale + uis.bias;
    ay = y as f32 * uis.scale;

    s = str_;
    while *s != 0 {
        ch = (*s as c_int & 127) as c_uchar;
        if ch == b' ' {
            ax += (PROPB_SPACE_WIDTH as f32 + PROPB_GAP_WIDTH as f32) * uis.scale;
        } else if ch >= b'A' && ch <= b'Z' {
            ch -= b'A';
            fcol = propMapB[ch as usize][0] as f32 / 256.0f32;
            frow = propMapB[ch as usize][1] as f32 / 256.0f32;
            fwidth = propMapB[ch as usize][2] as f32 / 256.0f32;
            fheight = PROPB_HEIGHT as f32 / 256.0f32;
            aw = propMapB[ch as usize][2] as f32 * uis.scale;
            ah = PROPB_HEIGHT as f32 * uis.scale;
            trap_R_DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + fwidth, frow + fheight, uis.charsetPropB);
            ax += aw + PROPB_GAP_WIDTH as f32 * uis.scale;
        }
        s = s.add(1);
    }

    trap_R_SetColor(null());
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawBannerString(mut x: c_int, y: c_int, str_: *const c_char, style: c_int, color: *mut vec_t) {
    let mut s: *const c_char;
    let mut ch: c_int;
    let mut width: c_int;
    let mut drawcolor: vec4_t = [0.0; 4];

    // find the width of the drawn text
    s = str_;
    width = 0;
    while *s != 0 {
        ch = *s as c_int;
        if ch == b' ' as c_int {
            width += PROPB_SPACE_WIDTH;
        } else if ch >= b'A' as c_int && ch <= b'Z' as c_int {
            width += propMapB[(ch - b'A' as c_int) as usize][2] + PROPB_GAP_WIDTH;
        }
        s = s.add(1);
    }
    width -= PROPB_GAP_WIDTH;

    match style & UI_FORMATMASK {
        UI_CENTER => x -= width / 2,

        UI_RIGHT => x -= width,

        _ => {}
    }

    if style & UI_DROPSHADOW != 0 {
        drawcolor[0] = 0.0;
        drawcolor[1] = 0.0;
        drawcolor[2] = 0.0;
        drawcolor[3] = *color.add(3);
        UI_DrawBannerString2(x + 2, y + 2, str_, drawcolor.as_mut_ptr());
    }

    UI_DrawBannerString2(x, y, str_, color);
}

#[no_mangle]
pub unsafe extern "C" fn UI_ProportionalStringWidth(str_: *const c_char) -> c_int {
    let mut s: *const c_char;
    let mut ch: c_int;
    let mut charWidth: c_int;
    let mut width: c_int;

    s = str_;
    width = 0;
    while *s != 0 {
        ch = *s as c_int & 127;
        charWidth = propMap[ch as usize][2];
        if charWidth != -1 {
            width += charWidth;
            width += PROP_GAP_WIDTH;
        }
        s = s.add(1);
    }

    width -= PROP_GAP_WIDTH;
    width
}

unsafe fn UI_DrawProportionalString2(
    x: c_int,
    y: c_int,
    str_: *const c_char,
    color: *mut vec_t,
    sizeScale: f32,
    charset: qhandle_t,
) {
    let mut s: *const c_char;
    let mut ch: c_uchar; // bk001204 - unsigned
    let mut ax: f32;
    let ay: f32;
    let mut aw: f32 = 0.0; // bk001204 - init
    let mut ah: f32;
    let mut frow: f32;
    let mut fcol: f32;
    let mut fwidth: f32;
    let mut fheight: f32;

    // draw the colored text
    trap_R_SetColor(color);

    ax = x as f32 * uis.scale + uis.bias;
    ay = y as f32 * uis.scale;

    s = str_;
    while *s != 0 {
        ch = (*s as c_int & 127) as c_uchar;
        if ch == b' ' {
            aw = PROP_SPACE_WIDTH as f32 * uis.scale * sizeScale;
        } else if propMap[ch as usize][2] != -1 {
            fcol = propMap[ch as usize][0] as f32 / 256.0f32;
            frow = propMap[ch as usize][1] as f32 / 256.0f32;
            fwidth = propMap[ch as usize][2] as f32 / 256.0f32;
            fheight = PROP_HEIGHT as f32 / 256.0f32;
            aw = propMap[ch as usize][2] as f32 * uis.scale * sizeScale;
            ah = PROP_HEIGHT as f32 * uis.scale * sizeScale;
            trap_R_DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + fwidth, frow + fheight, charset);
        }

        ax += aw + PROP_GAP_WIDTH as f32 * uis.scale * sizeScale;
        s = s.add(1);
    }

    trap_R_SetColor(null());
}

/*
=================
UI_ProportionalSizeScale
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_ProportionalSizeScale(style: c_int) -> f32 {
    if style & UI_SMALLFONT != 0 {
        return PROP_SMALL_SIZE_SCALE as f32;
    }

    1.00
}

/*
=================
UI_DrawProportionalString
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_DrawProportionalString(mut x: c_int, y: c_int, str_: *const c_char, style: c_int, color: *mut vec_t) {
    let mut drawcolor: vec4_t = [0.0; 4];
    let width: c_int;
    let sizeScale: f32;

    sizeScale = UI_ProportionalSizeScale(style);

    match style & UI_FORMATMASK {
        UI_CENTER => {
            width = c_ftoi(UI_ProportionalStringWidth(str_) as f32 * sizeScale);
            x -= width / 2;
        }

        UI_RIGHT => {
            width = c_ftoi(UI_ProportionalStringWidth(str_) as f32 * sizeScale);
            x -= width;
        }

        _ => {}
    }

    if style & UI_DROPSHADOW != 0 {
        drawcolor[0] = 0.0;
        drawcolor[1] = 0.0;
        drawcolor[2] = 0.0;
        drawcolor[3] = *color.add(3);
        UI_DrawProportionalString2(x + 2, y + 2, str_, drawcolor.as_mut_ptr(), sizeScale, uis.charsetProp);
    }

    if style & UI_INVERSE != 0 {
        drawcolor[0] = (*color.add(0) as f64 * 0.7) as f32;
        drawcolor[1] = (*color.add(1) as f64 * 0.7) as f32;
        drawcolor[2] = (*color.add(2) as f64 * 0.7) as f32;
        drawcolor[3] = *color.add(3);
        UI_DrawProportionalString2(x, y, str_, drawcolor.as_mut_ptr(), sizeScale, uis.charsetProp);
        return;
    }

    if style & UI_PULSE != 0 {
        drawcolor[0] = (*color.add(0) as f64 * 0.7) as f32;
        drawcolor[1] = (*color.add(1) as f64 * 0.7) as f32;
        drawcolor[2] = (*color.add(2) as f64 * 0.7) as f32;
        drawcolor[3] = *color.add(3);
        UI_DrawProportionalString2(x, y, str_, color, sizeScale, uis.charsetProp);

        drawcolor[0] = *color.add(0);
        drawcolor[1] = *color.add(1);
        drawcolor[2] = *color.add(2);
        drawcolor[3] = (0.5 + 0.5 * ((uis.realtime / PULSE_DIVISOR) as f64).sin()) as f32;
        UI_DrawProportionalString2(x, y, str_, drawcolor.as_mut_ptr(), sizeScale, uis.charsetPropGlow);
        return;
    }

    UI_DrawProportionalString2(x, y, str_, color, sizeScale, uis.charsetProp);
}

/*
=================
UI_DrawProportionalString_Wrapped
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_DrawProportionalString_AutoWrapped(
    x: c_int,
    mut y: c_int,
    xmax: c_int,
    ystep: c_int,
    str_: *const c_char,
    style: c_int,
    color: *mut vec_t,
) {
    let mut width: c_int;
    let mut s1: *mut c_char;
    let mut s2: *mut c_char;
    let mut s3: *mut c_char;
    let mut c_bcp: c_char;
    let mut buf = [0 as c_char; 1024];
    let sizeScale: f32;

    if str_.is_null() || *str_ == 0 {
        return;
    }

    sizeScale = UI_ProportionalSizeScale(style);

    Q_strncpyz(buf.as_mut_ptr(), str_, buf.len() as c_int);
    s1 = buf.as_mut_ptr();
    s2 = s1;
    s3 = s1;

    loop {
        loop {
            s3 = s3.add(1);
            if !(*s3 != b' ' as c_char && *s3 != 0) {
                break;
            }
        }
        c_bcp = *s3;
        *s3 = 0;
        width = c_ftoi(UI_ProportionalStringWidth(s1) as f32 * sizeScale);
        *s3 = c_bcp;
        if width > xmax {
            if s1 == s2 {
                // fuck, don't have a clean cut, we'll overflow
                s2 = s3;
            }
            *s2 = 0;
            UI_DrawProportionalString(x, y, s1, style, color);
            y += ystep;
            if c_bcp == 0 {
                // that was the last word
                // we could start a new loop, but that wouldn't be much use
                // even if the word is too long, we would overflow it (see above)
                // so just print it now if needed
                s2 = s2.add(1);
                if *s2 != 0 {
                    // if we are printing an overflowing line we have s2 == s3
                    UI_DrawProportionalString(x, y, s2, style, color);
                }
                break;
            }
            s2 = s2.add(1);
            s1 = s2;
            s3 = s2;
        } else {
            s2 = s3;
            if c_bcp == 0 {
                // we reached the end
                UI_DrawProportionalString(x, y, s1, style, color);
                break;
            }
        }
    }
}

/*
=================
UI_DrawString2
=================
*/
unsafe fn UI_DrawString2(x: c_int, y: c_int, str_: *const c_char, color: *mut vec_t, charw: c_int, charh: c_int) {
    let mut s: *const c_char;
    let mut ch: c_char;
    let forceColor: c_int = qfalse; //APSFIXME;
    let mut tempcolor: vec4_t = [0.0; 4];
    let mut ax: f32;
    let ay: f32;
    let aw: f32;
    let ah: f32;
    let mut frow: f32;
    let mut fcol: f32;

    if y < -charh {
        // offscreen
        return;
    }

    // draw the colored text
    trap_R_SetColor(color);

    ax = x as f32 * uis.scale + uis.bias;
    ay = y as f32 * uis.scale;
    aw = charw as f32 * uis.scale;
    ah = charh as f32 * uis.scale;

    s = str_;
    while *s != 0 {
        if Q_IsColorString(s) {
            if forceColor == 0 {
                tempcolor = g_color_table[ColorIndex(*s.add(1) as c_int) as usize];
                tempcolor[3] = *color.add(3);
                trap_R_SetColor(tempcolor.as_ptr());
            }
            s = s.add(2);
            continue;
        }

        ch = (*s as c_int & 255) as c_char;
        if ch != b' ' as c_char {
            frow = ((ch as c_int >> 4) as f64 * 0.0625) as f32;
            fcol = ((ch as c_int & 15) as f64 * 0.0625) as f32;
            trap_R_DrawStretchPic(
                ax,
                ay,
                aw,
                ah,
                fcol,
                frow,
                (fcol as f64 + 0.0625) as f32,
                (frow as f64 + 0.0625) as f32,
                uis.charset,
            );
        }

        ax += aw;
        s = s.add(1);
    }

    trap_R_SetColor(null());
}

/*
=================
UI_DrawString
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_DrawString(mut x: c_int, y: c_int, str_: *const c_char, style: c_int, color: *mut vec_t) {
    let len: c_int;
    let charw: c_int;
    let charh: c_int;
    let mut newcolor: vec4_t = [0.0; 4];
    let mut lowlight: vec4_t = [0.0; 4];
    let drawcolor: *mut f32;
    let mut dropcolor: vec4_t = [0.0; 4];

    if str_.is_null() {
        return;
    }

    if (style & UI_BLINK) != 0 && ((uis.realtime / BLINK_DIVISOR) & 1) != 0 {
        return;
    }

    if style & UI_SMALLFONT != 0 {
        charw = SMALLCHAR_WIDTH;
        charh = SMALLCHAR_HEIGHT;
    } else if style & UI_GIANTFONT != 0 {
        charw = GIANTCHAR_WIDTH;
        charh = GIANTCHAR_HEIGHT;
    } else {
        charw = BIGCHAR_WIDTH;
        charh = BIGCHAR_HEIGHT;
    }

    if style & UI_PULSE != 0 {
        lowlight[0] = (0.8 * *color.add(0) as f64) as f32;
        lowlight[1] = (0.8 * *color.add(1) as f64) as f32;
        lowlight[2] = (0.8 * *color.add(2) as f64) as f32;
        lowlight[3] = (0.8 * *color.add(3) as f64) as f32;
        UI_LerpColor(
            color,
            lowlight.as_mut_ptr(),
            newcolor.as_mut_ptr(),
            (0.5 + 0.5 * ((uis.realtime / PULSE_DIVISOR) as f64).sin()) as f32,
        );
        drawcolor = newcolor.as_mut_ptr();
    } else {
        drawcolor = color;
    }

    match style & UI_FORMATMASK {
        UI_CENTER => {
            // center justify at x
            len = strlen(str_) as c_int;
            x = x - len * charw / 2;
        }

        UI_RIGHT => {
            // right justify at x
            len = strlen(str_) as c_int;
            x = x - len * charw;
        }

        _ => {
            // left justify at x
        }
    }

    if style & UI_DROPSHADOW != 0 {
        dropcolor[0] = 0.0;
        dropcolor[1] = 0.0;
        dropcolor[2] = 0.0;
        dropcolor[3] = *drawcolor.add(3);
        UI_DrawString2(x + 2, y + 2, str_, dropcolor.as_mut_ptr(), charw, charh);
    }

    UI_DrawString2(x, y, str_, drawcolor, charw, charh);
}

/*
=================
UI_DrawChar
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_DrawChar(x: c_int, y: c_int, ch: c_int, style: c_int, color: *mut vec_t) {
    let mut buff = [0 as c_char; 2];

    buff[0] = ch as c_char;
    buff[1] = 0;

    UI_DrawString(x, y, buff.as_ptr(), style, color);
}

#[no_mangle]
pub unsafe extern "C" fn UI_IsFullscreen() -> qboolean {
    if !uis.activemenu.is_null() && (trap_Key_GetCatcher() & KEYCATCH_UI) != 0 {
        return (*uis.activemenu).fullscreen;
    }

    qfalse
}

unsafe extern "C" fn NeedCDAction(result: qboolean) {
    if result == 0 {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("quit\n"));
    }
}

unsafe extern "C" fn NeedCDKeyAction(result: qboolean) {
    if result == 0 {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("quit\n"));
    }
}

#[no_mangle]
pub unsafe extern "C" fn UI_SetActiveMenu(menu: uiMenuCommand_t) {
    // this should be the ONLY way the menu system is brought up
    // enusure minumum menu data is cached
    Menu_Cache();

    match menu {
        UIMENU_NONE => {
            UI_ForceMenuOff();
        }
        UIMENU_MAIN => {
            UI_MainMenu();
        }
        UIMENU_NEED_CD => {
            UI_ConfirmMenu(c!("Insert the CD"), None, Some(NeedCDAction));
        }
        UIMENU_BAD_CD_KEY => {
            UI_ConfirmMenu(c!("Bad CD Key"), None, Some(NeedCDKeyAction));
        }
        UIMENU_INGAME => {
            /*
            //GRank
            UI_RankingsMenu();
            return;
            */
            trap_Cvar_Set(c!("cl_paused"), c!("1"));
            UI_InGameMenu();
        }

        // bk001204
        // case UIMENU_TEAM: case UIMENU_POSTGAME: default: (a debug-only
        // Com_Printf, compiled out with NDEBUG)
        _ => {}
    }
}

/*
=================
UI_KeyEvent
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_KeyEvent(key: c_int, down: c_int) {
    let s: sfxHandle_t;

    if uis.activemenu.is_null() {
        return;
    }

    if down == 0 {
        return;
    }

    if let Some(k) = (*uis.activemenu).key {
        s = k(key);
    } else {
        s = Menu_DefaultKey(uis.activemenu, key);
    }

    if (s > 0) && (s != menu_null_sound) {
        trap_S_StartLocalSound(s, CHAN_LOCAL_SOUND as c_int);
    }
}

/*
=================
UI_MouseEvent
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_MouseEvent(dx: c_int, dy: c_int) {
    let mut m: *mut menucommon_s;

    if uis.activemenu.is_null() {
        return;
    }

    // update mouse screen position
    uis.cursorx += dx;
    if uis.cursorx < 0 {
        uis.cursorx = 0;
    } else if uis.cursorx > SCREEN_WIDTH {
        uis.cursorx = SCREEN_WIDTH;
    }

    uis.cursory += dy;
    if uis.cursory < 0 {
        uis.cursory = 0;
    } else if uis.cursory > SCREEN_HEIGHT {
        uis.cursory = SCREEN_HEIGHT;
    }

    let menu = uis.activemenu;
    let item = |n: c_int| (*menu).items[n as usize] as *mut menucommon_s;

    // region test the active menu items
    let mut i: c_int = 0;
    while i < (*uis.activemenu).nitems {
        m = (*uis.activemenu).items[i as usize] as *mut menucommon_s;

        if (*m).flags & (QMF_GRAYED | QMF_INACTIVE) != 0 {
            i += 1;
            continue;
        }

        if (uis.cursorx < (*m).left) || (uis.cursorx > (*m).right) || (uis.cursory < (*m).top) || (uis.cursory > (*m).bottom) {
            // cursor out of item bounds
            i += 1;
            continue;
        }

        // set focus to item at cursor
        if (*uis.activemenu).cursor != i {
            Menu_SetCursor(uis.activemenu, i);
            (*item((*uis.activemenu).cursor_prev)).flags &= !QMF_HASMOUSEFOCUS;

            if (*item((*uis.activemenu).cursor)).flags & QMF_SILENT == 0 {
                trap_S_StartLocalSound(menu_move_sound, CHAN_LOCAL_SOUND as c_int);
            }
        }

        (*item((*uis.activemenu).cursor)).flags |= QMF_HASMOUSEFOCUS;
        return;
    }

    if (*uis.activemenu).nitems > 0 {
        // out of any region
        (*item((*uis.activemenu).cursor)).flags &= !QMF_HASMOUSEFOCUS;
    }
}

#[no_mangle]
pub unsafe extern "C" fn UI_Argv(arg: c_int) -> *mut c_char {
    static mut buffer: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

    trap_Argv(arg, buffer.as_mut_ptr(), buffer.len() as c_int);

    buffer.as_mut_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn UI_Cvar_VariableString(var_name: *const c_char) -> *mut c_char {
    static mut buffer: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

    trap_Cvar_VariableStringBuffer(var_name, buffer.as_mut_ptr(), buffer.len() as c_int);

    buffer.as_mut_ptr()
}

/*
=================
UI_Cache
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_Cache_f() {
    MainMenu_Cache();
    InGame_Cache();
    ConfirmMenu_Cache();
    PlayerModel_Cache();
    PlayerSettings_Cache();
    Controls_Cache();
    Demos_Cache();
    UI_CinematicsMenu_Cache();
    Preferences_Cache();
    ServerInfo_Cache();
    SpecifyServer_Cache();
    ArenaServers_Cache();
    StartServer_Cache();
    ServerOptions_Cache();
    DriverInfo_Cache();
    GraphicsOptions_Cache();
    UI_DisplayOptionsMenu_Cache();
    UI_SoundOptionsMenu_Cache();
    UI_NetworkOptionsMenu_Cache();
    UI_SPLevelMenu_Cache();
    UI_SPSkillMenu_Cache();
    UI_SPPostgameMenu_Cache();
    TeamMain_Cache();
    UI_AddBots_Cache();
    UI_RemoveBots_Cache();
    UI_SetupMenu_Cache();
    //	UI_LoadConfig_Cache();
    //	UI_SaveConfigMenu_Cache();
    UI_BotSelectMenu_Cache();
    UI_CDKeyMenu_Cache();
    UI_ModsMenu_Cache();
}

/*
=================
UI_ConsoleCommand
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_ConsoleCommand(_realTime: c_int) -> qboolean {
    let cmd: *mut c_char;

    cmd = UI_Argv(0);

    // ensure minimum menu data is available
    Menu_Cache();

    if Q_stricmp(cmd, c!("levelselect")) == 0 {
        UI_SPLevelMenu_f();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("postgame")) == 0 {
        UI_SPPostgameMenu_f();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_cache")) == 0 {
        UI_Cache_f();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_cinematics")) == 0 {
        UI_CinematicsMenu_f();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_teamOrders")) == 0 {
        UI_TeamOrdersMenu_f();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("iamacheater")) == 0 {
        UI_SPUnlock_f();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("iamamonkey")) == 0 {
        UI_SPUnlockMedals_f();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_cdkey")) == 0 {
        UI_CDKeyMenu_f();
        return qtrue;
    }

    qfalse
}

/*
=================
UI_Shutdown
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_Shutdown() {}

/*
=================
UI_Init
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_Init() {
    UI_RegisterCvars();

    UI_InitGameinfo();

    // cache redundant calulations
    trap_GetGlconfig(addr_of_mut!(uis.glconfig));

    // for 640x480 virtualized screen
    uis.scale = (uis.glconfig.vidHeight as f64 * (1.0 / 480.0)) as f32;
    if uis.glconfig.vidWidth * 480 > uis.glconfig.vidHeight * 640 {
        // wide screen
        uis.bias = (0.5 * (uis.glconfig.vidWidth as f64 - (uis.glconfig.vidHeight as f64 * (640.0 / 480.0)))) as f32;
    } else {
        // no wide screen
        uis.bias = 0.0;
    }

    // initialize the menu system
    Menu_Cache();

    uis.activemenu = null_mut();
    uis.menusp = 0;
}

/*
================
UI_AdjustFrom640

Adjusted for resolution and screen aspect ratio
================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_AdjustFrom640(x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32) {
    // expect valid pointers
    *x = *x * uis.scale + uis.bias;
    *y *= uis.scale;
    *w *= uis.scale;
    *h *= uis.scale;
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawNamedPic(mut x: f32, mut y: f32, mut width: f32, mut height: f32, picname: *const c_char) {
    let hShader: qhandle_t;

    hShader = trap_R_RegisterShaderNoMip(picname);
    UI_AdjustFrom640(&mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawHandlePic(mut x: f32, mut y: f32, mut w: f32, mut h: f32, hShader: qhandle_t) {
    let s0: f32;
    let s1: f32;
    let t0: f32;
    let t1: f32;

    if w < 0.0 {
        // flip about vertical
        w = -w;
        s0 = 1.0;
        s1 = 0.0;
    } else {
        s0 = 0.0;
        s1 = 1.0;
    }

    if h < 0.0 {
        // flip about horizontal
        h = -h;
        t0 = 1.0;
        t1 = 0.0;
    } else {
        t0 = 0.0;
        t1 = 1.0;
    }

    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    trap_R_DrawStretchPic(x, y, w, h, s0, t0, s1, t1, hShader);
}

/*
================
UI_FillRect

Coordinates are 640*480 virtual values
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_FillRect(mut x: f32, mut y: f32, mut width: f32, mut height: f32, color: *const f32) {
    trap_R_SetColor(color);

    UI_AdjustFrom640(&mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 0.0, 0.0, uis.whiteShader);

    trap_R_SetColor(null());
}

/*
================
UI_DrawRect

Coordinates are 640*480 virtual values
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_DrawRect(mut x: f32, mut y: f32, mut width: f32, mut height: f32, color: *const f32) {
    trap_R_SetColor(color);

    UI_AdjustFrom640(&mut x, &mut y, &mut width, &mut height);

    trap_R_DrawStretchPic(x, y, width, 1.0, 0.0, 0.0, 0.0, 0.0, uis.whiteShader);
    trap_R_DrawStretchPic(x, y, 1.0, height, 0.0, 0.0, 0.0, 0.0, uis.whiteShader);
    trap_R_DrawStretchPic(x, y + height - 1.0, width, 1.0, 0.0, 0.0, 0.0, 0.0, uis.whiteShader);
    trap_R_DrawStretchPic(x + width - 1.0, y, 1.0, height, 0.0, 0.0, 0.0, 0.0, uis.whiteShader);

    trap_R_SetColor(null());
}

#[no_mangle]
pub unsafe extern "C" fn UI_SetColor(rgba: *const f32) {
    trap_R_SetColor(rgba);
}

#[no_mangle]
pub unsafe extern "C" fn UI_UpdateScreen() {
    trap_UpdateScreen();
}

/*
=================
UI_Refresh
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_Refresh(realtime: c_int) {
    uis.frametime = realtime.wrapping_sub(uis.realtime);
    uis.realtime = realtime;

    if trap_Key_GetCatcher() & KEYCATCH_UI == 0 {
        return;
    }

    UI_UpdateCvars();

    if !uis.activemenu.is_null() {
        if (*uis.activemenu).fullscreen != 0 {
            // draw the background
            if (*uis.activemenu).showlogo != 0 {
                UI_DrawHandlePic(0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, uis.menuBackShader);
            } else {
                UI_DrawHandlePic(0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, uis.menuBackNoLogoShader);
            }
        }

        if let Some(draw) = (*uis.activemenu).draw {
            draw();
        } else {
            Menu_Draw(uis.activemenu);
        }

        if uis.firstdraw != 0 {
            UI_MouseEvent(0, 0);
            uis.firstdraw = qfalse;
        }
    }

    // draw cursor
    UI_SetColor(null());
    UI_DrawHandlePic((uis.cursorx - 16) as f32, (uis.cursory - 16) as f32, 32.0, 32.0, uis.cursor);

    // (#ifndef NDEBUG: the cursor coordinates when uis.debug)

    // delay playing the enter sound until after the
    // menu has been drawn, to avoid delay while
    // caching images
    if m_entersound != 0 {
        trap_S_StartLocalSound(menu_in_sound, CHAN_LOCAL_SOUND as c_int);
        m_entersound = qfalse;
    }
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawTextBox(x: c_int, y: c_int, width: c_int, lines: c_int) {
    UI_FillRect(
        (x + BIGCHAR_WIDTH / 2) as f32,
        (y + BIGCHAR_HEIGHT / 2) as f32,
        ((width + 1) * BIGCHAR_WIDTH) as f32,
        ((lines + 1) * BIGCHAR_HEIGHT) as f32,
        colorBlack.as_ptr(),
    );
    UI_DrawRect(
        (x + BIGCHAR_WIDTH / 2) as f32,
        (y + BIGCHAR_HEIGHT / 2) as f32,
        ((width + 1) * BIGCHAR_WIDTH) as f32,
        ((lines + 1) * BIGCHAR_HEIGHT) as f32,
        colorWhite.as_ptr(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn UI_CursorInRect(x: c_int, y: c_int, width: c_int, height: c_int) -> qboolean {
    if uis.cursorx < x || uis.cursory < y || uis.cursorx > x + width || uis.cursory > y + height {
        return qfalse;
    }

    qtrue
}
