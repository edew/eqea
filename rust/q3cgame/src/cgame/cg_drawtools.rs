//! cg_drawtools.c: helper functions called by cg_draw, cg_scoreboard,
//! cg_info, etc.: 640x480 virtual coordinates, filled and outlined
//! rectangles, pictures, the console font's characters and strings (with
//! colour escapes and drop shadows), tile clearing around a sized-down
//! view, fading, team and health colours, and the proportional and banner
//! fonts (duplicated in q3_ui/ui_atoms.c).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/// CG_AdjustFrom640: adjusted for resolution and screen aspect ratio
pub unsafe extern "C-unwind" fn CG_AdjustFrom640(cx: Cx, x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32) {
    // scale for screen sizes
    *x *= cx.cgs.screenXScale;
    *y *= cx.cgs.screenYScale;
    *w *= cx.cgs.screenXScale;
    *h *= cx.cgs.screenYScale;
}

/// CG_FillRect: coordinates are 640*480 virtual values
pub unsafe extern "C-unwind" fn CG_FillRect(
    cx: Cx,
    mut x: f32,
    mut y: f32,
    mut width: f32,
    mut height: f32,
    color: *const f32,
) {
    trap_R_SetColor(vec4_opt(color));

    CG_AdjustFrom640(cx, &mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 0.0, 0.0, cx.cgs.media.whiteShader);

    trap_R_SetColor(None);
}

/// CG_FillRect as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
#[cfg(missionpack)]
pub unsafe extern "C-unwind" fn CG_FillRect_cb(x: f32, y: f32, width: f32, height: f32, color: *const f32) {
    CG_FillRect(Cx::entry(), x, y, width, height, color)
}

#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
/// CG_DrawSides: coords are virtual 640x480
pub unsafe extern "C-unwind" fn CG_DrawSides(cx: Cx, mut x: f32, mut y: f32, mut w: f32, mut h: f32, mut size: f32) {
    CG_AdjustFrom640(cx, &mut x, &mut y, &mut w, &mut h);
    size *= cx.cgs.screenXScale;
    trap_R_DrawStretchPic(x, y, size, h, 0.0, 0.0, 0.0, 0.0, cx.cgs.media.whiteShader);
    trap_R_DrawStretchPic(x + w - size, y, size, h, 0.0, 0.0, 0.0, 0.0, cx.cgs.media.whiteShader);
}

/// CG_DrawSides as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub unsafe extern "C-unwind" fn CG_DrawSides_cb(x: f32, y: f32, w: f32, h: f32, size: f32) {
    CG_DrawSides(Cx::entry(), x, y, w, h, size)
}

#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub unsafe extern "C-unwind" fn CG_DrawTopBottom(
    cx: Cx,
    mut x: f32,
    mut y: f32,
    mut w: f32,
    mut h: f32,
    mut size: f32,
) {
    CG_AdjustFrom640(cx, &mut x, &mut y, &mut w, &mut h);
    size *= cx.cgs.screenYScale;
    trap_R_DrawStretchPic(x, y, w, size, 0.0, 0.0, 0.0, 0.0, cx.cgs.media.whiteShader);
    trap_R_DrawStretchPic(x, y + h - size, w, size, 0.0, 0.0, 0.0, 0.0, cx.cgs.media.whiteShader);
}

/// CG_DrawTopBottom as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub unsafe extern "C-unwind" fn CG_DrawTopBottom_cb(x: f32, y: f32, w: f32, h: f32, size: f32) {
    CG_DrawTopBottom(Cx::entry(), x, y, w, h, size)
}

#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
/// CG_DrawRect: coordinates are 640*480 virtual values
pub unsafe extern "C-unwind" fn CG_DrawRect(
    cx: Cx,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    size: f32,
    color: *const f32,
) {
    trap_R_SetColor(vec4_opt(color));

    CG_DrawTopBottom(cx, x, y, width, height, size);
    CG_DrawSides(cx, x, y, width, height, size);

    trap_R_SetColor(None);
}

/// CG_DrawRect as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub unsafe extern "C-unwind" fn CG_DrawRect_cb(x: f32, y: f32, width: f32, height: f32, size: f32, color: *const f32) {
    CG_DrawRect(Cx::entry(), x, y, width, height, size, color)
}

/// CG_DrawPic: coordinates are 640*480 virtual values
pub unsafe extern "C-unwind" fn CG_DrawPic(
    cx: Cx,
    mut x: f32,
    mut y: f32,
    mut width: f32,
    mut height: f32,
    hShader: qhandle_t,
) {
    CG_AdjustFrom640(cx, &mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

/// CG_DrawPic as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
#[cfg(missionpack)]
pub unsafe extern "C-unwind" fn CG_DrawPic_cb(x: f32, y: f32, width: f32, height: f32, hShader: qhandle_t) {
    CG_DrawPic(Cx::entry(), x, y, width, height, hShader)
}

/// CG_DrawChar: coordinates and size in 640*480 virtual screen size
pub unsafe extern "C-unwind" fn CG_DrawChar(cx: Cx, x: c_int, y: c_int, width: c_int, height: c_int, mut ch: c_int) {
    ch &= 255;

    if ch == b' ' as c_int {
        return;
    }

    let mut ax = x as f32;
    let mut ay = y as f32;
    let mut aw = width as f32;
    let mut ah = height as f32;
    CG_AdjustFrom640(cx, &mut ax, &mut ay, &mut aw, &mut ah);

    let row = ch >> 4;
    let col = ch & 15;

    let frow = (row as f64 * 0.0625) as f32;
    let fcol = (col as f64 * 0.0625) as f32;
    let size: f32 = 0.0625;

    trap_R_DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + size, frow + size, cx.cgs.media.charsetShader);
}

/// CG_DrawStringExt: draws a multi-colored string with a drop shadow,
/// optionally forcing to a fixed color. Coordinates are at 640 by 480
/// virtual resolution.
pub unsafe extern "C-unwind" fn CG_DrawStringExt(
    cx: Cx,
    x: c_int,
    y: c_int,
    string: *const c_char,
    setColor: *const f32,
    forceColor: qboolean,
    shadow: qboolean,
    charWidth: c_int,
    charHeight: c_int,
    mut maxChars: c_int,
) {
    let mut color: vec4_t = [0.0; 4];
    let mut s: *const c_char;
    let mut xx: c_int;
    let mut cnt: c_int;

    if maxChars <= 0 {
        maxChars = 32767; // do them all!
    }

    // draw the drop shadow
    if shadow != 0 {
        color[0] = 0.0;
        color[1] = 0.0;
        color[2] = 0.0;
        color[3] = *setColor.add(3);
        trap_R_SetColor(Some(&color));
        s = string;
        xx = x;
        cnt = 0;
        while *s != 0 && cnt < maxChars {
            if Q_IsColorString(s) {
                s = s.add(2);
                continue;
            }
            CG_DrawChar(cx, xx + 2, y + 2, charWidth, charHeight, *s as c_int);
            cnt += 1;
            xx += charWidth;
            s = s.add(1);
        }
    }

    // draw the colored text
    s = string;
    xx = x;
    cnt = 0;
    trap_R_SetColor(vec4_opt(setColor));
    while *s != 0 && cnt < maxChars {
        if Q_IsColorString(s) {
            if forceColor == 0 {
                let t = &*addr_of!(g_color_table);
                color = t[ColorIndex(*s.add(1) as c_int) as usize];
                color[3] = *setColor.add(3);
                trap_R_SetColor(Some(&color));
            }
            s = s.add(2);
            continue;
        }
        CG_DrawChar(cx, xx, y, charWidth, charHeight, *s as c_int);
        xx += charWidth;
        cnt += 1;
        s = s.add(1);
    }
    trap_R_SetColor(None);
}

pub unsafe extern "C-unwind" fn CG_DrawBigString(cx: Cx, x: c_int, y: c_int, s: *const c_char, alpha: f32) {
    let color: [f32; 4] = [1.0, 1.0, 1.0, alpha];
    CG_DrawStringExt(cx, x, y, s, color.as_ptr(), qfalse, qtrue, BIGCHAR_WIDTH, BIGCHAR_HEIGHT, 0);
}

pub unsafe extern "C-unwind" fn CG_DrawBigStringColor(cx: Cx, x: c_int, y: c_int, s: *const c_char, color: *mut vec_t) {
    CG_DrawStringExt(cx, x, y, s, color, qtrue, qtrue, BIGCHAR_WIDTH, BIGCHAR_HEIGHT, 0);
}

pub unsafe extern "C-unwind" fn CG_DrawSmallString(cx: Cx, x: c_int, y: c_int, s: *const c_char, alpha: f32) {
    let color: [f32; 4] = [1.0, 1.0, 1.0, alpha];
    CG_DrawStringExt(cx, x, y, s, color.as_ptr(), qfalse, qfalse, SMALLCHAR_WIDTH, SMALLCHAR_HEIGHT, 0);
}

#[cfg_attr(missionpack, allow(dead_code))] // !MISSIONPACK code uses it
pub unsafe extern "C-unwind" fn CG_DrawSmallStringColor(
    cx: Cx,
    x: c_int,
    y: c_int,
    s: *const c_char,
    color: *mut vec_t,
) {
    CG_DrawStringExt(cx, x, y, s, color, qtrue, qfalse, SMALLCHAR_WIDTH, SMALLCHAR_HEIGHT, 0);
}

/// CG_DrawStrlen: returns character count, skiping color escape codes
pub unsafe extern "C-unwind" fn CG_DrawStrlen(str_: *const c_char) -> c_int {
    let mut s = str_;
    let mut count: c_int = 0;

    while *s != 0 {
        if Q_IsColorString(s) {
            s = s.add(2);
        } else {
            count += 1;
            s = s.add(1);
        }
    }

    count
}

/// CG_TileClearBox: this repeats a 64*64 tile graphic to fill the screen
/// around a sized down refresh window.
unsafe fn CG_TileClearBox(x: c_int, y: c_int, w: c_int, h: c_int, hShader: qhandle_t) {
    let s1 = (x as f64 / 64.0) as f32;
    let t1 = (y as f64 / 64.0) as f32;
    let s2 = ((x + w) as f64 / 64.0) as f32;
    let t2 = ((y + h) as f64 / 64.0) as f32;
    trap_R_DrawStretchPic(x as f32, y as f32, w as f32, h as f32, s1, t1, s2, t2, hShader);
}

/// CG_TileClear: clear around a sized down screen
pub unsafe extern "C-unwind" fn CG_TileClear(cx: Cx) {
    let w = cx.cgs.glconfig.vidWidth;
    let h = cx.cgs.glconfig.vidHeight;

    if cx.cg.refdef.x == 0 && cx.cg.refdef.y == 0 && cx.cg.refdef.width == w && cx.cg.refdef.height == h {
        return; // full screen rendering
    }

    let top = cx.cg.refdef.y;
    let bottom = top + cx.cg.refdef.height - 1;
    let left = cx.cg.refdef.x;
    let right = left + cx.cg.refdef.width - 1;

    // clear above view screen
    CG_TileClearBox(0, 0, w, top, cx.cgs.media.backTileShader);

    // clear below view screen
    CG_TileClearBox(0, bottom, w, h - bottom, cx.cgs.media.backTileShader);

    // clear left of view screen
    CG_TileClearBox(0, top, left, bottom - top + 1, cx.cgs.media.backTileShader);

    // clear right of view screen
    CG_TileClearBox(right, top, w - right, bottom - top + 1, cx.cgs.media.backTileShader);
}

pub unsafe extern "C-unwind" fn CG_FadeColor(mut cx: Cx, startMsec: c_int, totalMsec: c_int) -> *mut f32 {
    let color = &mut *addr_of_mut!(cx.CG_FadeColor_color);

    if startMsec == 0 {
        return null_mut();
    }

    let t = cx.cg.time - startMsec;

    if t >= totalMsec {
        return null_mut();
    }

    // fade out
    if totalMsec - t < FADE_TIME {
        color[3] = ((totalMsec - t) as f64 * 1.0 / FADE_TIME as f64) as f32;
    } else {
        color[3] = 1.0;
    }
    color[0] = 1.0;
    color[1] = 1.0;
    color[2] = 1.0;

    color.as_mut_ptr()
}

pub unsafe extern "C-unwind" fn CG_GetColorForHealth(mut health: c_int, armor: c_int, hcolor: *mut vec_t) {
    // calculate the total points of damage that can
    // be sustained at the current health / armor level
    if health <= 0 {
        VectorClear(hcolor); // black
        *hcolor.add(3) = 1.0;
        return;
    }
    let mut count = armor;
    let max = c_dtoi(health as f64 * ARMOR_PROTECTION / (1.0 - ARMOR_PROTECTION));
    if max < count {
        count = max;
    }
    health += count;

    // set the color based on health
    *hcolor.add(0) = 1.0;
    *hcolor.add(3) = 1.0;
    if health >= 100 {
        *hcolor.add(2) = 1.0;
    } else if health < 66 {
        *hcolor.add(2) = 0.0;
    } else {
        *hcolor.add(2) = ((health - 66) as f64 / 33.0) as f32;
    }

    if health > 60 {
        *hcolor.add(1) = 1.0;
    } else if health < 30 {
        *hcolor.add(1) = 0.0;
    } else {
        *hcolor.add(1) = ((health - 30) as f64 / 30.0) as f32;
    }
}

pub unsafe extern "C-unwind" fn CG_ColorForHealth(cx: Cx, hcolor: *mut vec_t) {
    CG_GetColorForHealth(
        (*cx.cg.snap).ps.stats[STAT_HEALTH as usize],
        (*cx.cg.snap).ps.stats[STAT_ARMOR as usize],
        hcolor,
    );
}

// bk001205 - code below duplicated in q3_ui/ui-atoms.c

/// UI_DrawProportionalString2's font: x, y, width (-1: not drawn)
static propMap: [[c_int; 3]; 128] = [
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, -1],
    [0, 0, PROP_SPACE_WIDTH], // SPACE
    [11, 122, 7],             // !
    [154, 181, 14],           // "
    [55, 122, 17],            // #
    [79, 122, 18],            // $
    [101, 122, 23],           // %
    [153, 122, 18],           // &
    [9, 93, 7],               // '
    [207, 122, 8],            // (
    [230, 122, 9],            // )
    [177, 122, 18],           // *
    [30, 152, 18],            // +
    [85, 181, 7],             // ,
    [34, 93, 11],             // -
    [110, 181, 6],            // .
    [130, 152, 14],           // /
    [22, 64, 17],             // 0
    [41, 64, 12],             // 1
    [58, 64, 17],             // 2
    [78, 64, 18],             // 3
    [98, 64, 19],             // 4
    [120, 64, 18],            // 5
    [141, 64, 18],            // 6
    [204, 64, 16],            // 7
    [162, 64, 17],            // 8
    [182, 64, 18],            // 9
    [59, 181, 7],             // :
    [35, 181, 7],             // ;
    [203, 152, 14],           // <
    [56, 93, 14],             // =
    [228, 152, 14],           // >
    [177, 181, 18],           // ?
    [28, 122, 22],            // @
    [5, 4, 18],               // A
    [27, 4, 18],              // B
    [48, 4, 18],              // C
    [69, 4, 17],              // D
    [90, 4, 13],              // E
    [106, 4, 13],             // F
    [121, 4, 18],             // G
    [143, 4, 17],             // H
    [164, 4, 8],              // I
    [175, 4, 16],             // J
    [195, 4, 18],             // K
    [216, 4, 12],             // L
    [230, 4, 23],             // M
    [6, 34, 18],              // N
    [27, 34, 18],             // O
    [48, 34, 18],             // P
    [68, 34, 18],             // Q
    [90, 34, 17],             // R
    [110, 34, 18],            // S
    [130, 34, 14],            // T
    [146, 34, 18],            // U
    [166, 34, 19],            // V
    [185, 34, 29],            // W
    [215, 34, 18],            // X
    [234, 34, 18],            // Y
    [5, 64, 14],              // Z
    [60, 152, 7],             // [
    [106, 151, 13],           // '\'
    [83, 152, 7],             // ]
    [128, 122, 17],           // ^
    [4, 152, 21],             // _
    [134, 181, 5],            // '
    [5, 4, 18],               // A
    [27, 4, 18],              // B
    [48, 4, 18],              // C
    [69, 4, 17],              // D
    [90, 4, 13],              // E
    [106, 4, 13],             // F
    [121, 4, 18],             // G
    [143, 4, 17],             // H
    [164, 4, 8],              // I
    [175, 4, 16],             // J
    [195, 4, 18],             // K
    [216, 4, 12],             // L
    [230, 4, 23],             // M
    [6, 34, 18],              // N
    [27, 34, 18],             // O
    [48, 34, 18],             // P
    [68, 34, 18],             // Q
    [90, 34, 17],             // R
    [110, 34, 18],            // S
    [130, 34, 14],            // T
    [146, 34, 18],            // U
    [166, 34, 19],            // V
    [185, 34, 29],            // W
    [215, 34, 18],            // X
    [234, 34, 18],            // Y
    [5, 64, 14],              // Z
    [153, 152, 13],           // {
    [11, 181, 5],             // |
    [180, 152, 13],           // }
    [79, 93, 17],             // ~
    [0, 0, -1],               // DEL
];

pub unsafe extern "C-unwind" fn UI_ProportionalStringWidth(str_: *const c_char) -> c_int {
    let mut s = str_;
    let mut width: c_int = 0;
    while *s != 0 {
        let ch = *s as c_int & 127;
        let charWidth = propMap[ch as usize][2];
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
    cx: Cx,
    x: c_int,
    y: c_int,
    str_: *const c_char,
    color: *mut vec_t,
    sizeScale: f32,
    charset: qhandle_t,
) {
    // draw the colored text
    trap_R_SetColor(vec4_opt(color));

    let mut ax = x as f32 * cx.cgs.screenXScale + cx.cgs.screenXBias;
    let ay = y as f32 * cx.cgs.screenXScale;

    let mut s = str_;
    while *s != 0 {
        let ch = (*s as c_int & 127) as usize;
        let aw: f32;
        if ch == b' ' as usize {
            aw = PROP_SPACE_WIDTH as f32 * cx.cgs.screenXScale * sizeScale;
        } else if propMap[ch][2] != -1 {
            let fcol = propMap[ch][0] as f32 / 256.0f32;
            let frow = propMap[ch][1] as f32 / 256.0f32;
            let fwidth = propMap[ch][2] as f32 / 256.0f32;
            let fheight = PROP_HEIGHT as f32 / 256.0f32;
            aw = propMap[ch][2] as f32 * cx.cgs.screenXScale * sizeScale;
            let ah = PROP_HEIGHT as f32 * cx.cgs.screenXScale * sizeScale;
            trap_R_DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + fwidth, frow + fheight, charset);
        } else {
            aw = 0.0;
        }

        ax += aw + PROP_GAP_WIDTH as f32 * cx.cgs.screenXScale * sizeScale;
        s = s.add(1);
    }

    trap_R_SetColor(None);
}

pub unsafe extern "C-unwind" fn UI_ProportionalSizeScale(style: c_int) -> f32 {
    if style & UI_SMALLFONT != 0 {
        return 0.75;
    }

    1.00
}

pub unsafe extern "C-unwind" fn UI_DrawProportionalString(
    cx: Cx,
    mut x: c_int,
    y: c_int,
    str_: *const c_char,
    style: c_int,
    color: *mut vec_t,
) {
    let mut drawcolor: vec4_t = [0.0; 4];
    let width: c_int;

    let sizeScale = UI_ProportionalSizeScale(style);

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

    let c = |i: usize| *color.add(i);

    if style & UI_DROPSHADOW != 0 {
        drawcolor[0] = 0.0;
        drawcolor[1] = 0.0;
        drawcolor[2] = 0.0;
        drawcolor[3] = c(3);
        UI_DrawProportionalString2(cx, x + 2, y + 2, str_, drawcolor.as_mut_ptr(), sizeScale, cx.cgs.media.charsetProp);
    }

    if style & UI_INVERSE != 0 {
        drawcolor[0] = (c(0) as f64 * 0.8) as f32;
        drawcolor[1] = (c(1) as f64 * 0.8) as f32;
        drawcolor[2] = (c(2) as f64 * 0.8) as f32;
        drawcolor[3] = c(3);
        UI_DrawProportionalString2(cx, x, y, str_, drawcolor.as_mut_ptr(), sizeScale, cx.cgs.media.charsetProp);
        return;
    }

    if style & UI_PULSE != 0 {
        drawcolor[0] = (c(0) as f64 * 0.8) as f32;
        drawcolor[1] = (c(1) as f64 * 0.8) as f32;
        drawcolor[2] = (c(2) as f64 * 0.8) as f32;
        drawcolor[3] = c(3);
        UI_DrawProportionalString2(cx, x, y, str_, color, sizeScale, cx.cgs.media.charsetProp);

        drawcolor[0] = c(0);
        drawcolor[1] = c(1);
        drawcolor[2] = c(2);
        drawcolor[3] = (0.5 + 0.5 * ((cx.cg.time / PULSE_DIVISOR) as f64).sin()) as f32;
        UI_DrawProportionalString2(cx, x, y, str_, drawcolor.as_mut_ptr(), sizeScale, cx.cgs.media.charsetPropGlow);
        return;
    }

    UI_DrawProportionalString2(cx, x, y, str_, color, sizeScale, cx.cgs.media.charsetProp);
}
