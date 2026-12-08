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
#[no_mangle]
pub unsafe extern "C" fn CG_AdjustFrom640(x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32) {
    // scale for screen sizes
    *x *= cgs.screenXScale;
    *y *= cgs.screenYScale;
    *w *= cgs.screenXScale;
    *h *= cgs.screenYScale;
}

/// CG_FillRect: coordinates are 640*480 virtual values
#[no_mangle]
pub unsafe extern "C" fn CG_FillRect(mut x: f32, mut y: f32, mut width: f32, mut height: f32, color: *const f32) {
    trap_R_SetColor(color);

    CG_AdjustFrom640(&mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 0.0, 0.0, cgs.media.whiteShader);

    trap_R_SetColor(null());
}

/// CG_DrawSides: coords are virtual 640x480
#[no_mangle]
pub unsafe extern "C" fn CG_DrawSides(mut x: f32, mut y: f32, mut w: f32, mut h: f32, mut size: f32) {
    CG_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    size *= cgs.screenXScale;
    trap_R_DrawStretchPic(x, y, size, h, 0.0, 0.0, 0.0, 0.0, cgs.media.whiteShader);
    trap_R_DrawStretchPic(x + w - size, y, size, h, 0.0, 0.0, 0.0, 0.0, cgs.media.whiteShader);
}

#[no_mangle]
pub unsafe extern "C" fn CG_DrawTopBottom(mut x: f32, mut y: f32, mut w: f32, mut h: f32, mut size: f32) {
    CG_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    size *= cgs.screenYScale;
    trap_R_DrawStretchPic(x, y, w, size, 0.0, 0.0, 0.0, 0.0, cgs.media.whiteShader);
    trap_R_DrawStretchPic(x, y + h - size, w, size, 0.0, 0.0, 0.0, 0.0, cgs.media.whiteShader);
}

/// CG_DrawRect: coordinates are 640*480 virtual values
#[no_mangle]
pub unsafe extern "C" fn CG_DrawRect(x: f32, y: f32, width: f32, height: f32, size: f32, color: *const f32) {
    trap_R_SetColor(color);

    CG_DrawTopBottom(x, y, width, height, size);
    CG_DrawSides(x, y, width, height, size);

    trap_R_SetColor(null());
}

/// CG_DrawPic: coordinates are 640*480 virtual values
#[no_mangle]
pub unsafe extern "C" fn CG_DrawPic(mut x: f32, mut y: f32, mut width: f32, mut height: f32, hShader: qhandle_t) {
    CG_AdjustFrom640(&mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

/// CG_DrawChar: coordinates and size in 640*480 virtual screen size
#[no_mangle]
pub unsafe extern "C" fn CG_DrawChar(x: c_int, y: c_int, width: c_int, height: c_int, mut ch: c_int) {
    ch &= 255;

    if ch == b' ' as c_int {
        return;
    }

    let mut ax = x as f32;
    let mut ay = y as f32;
    let mut aw = width as f32;
    let mut ah = height as f32;
    CG_AdjustFrom640(&mut ax, &mut ay, &mut aw, &mut ah);

    let row = ch >> 4;
    let col = ch & 15;

    let frow = (row as f64 * 0.0625) as f32;
    let fcol = (col as f64 * 0.0625) as f32;
    let size: f32 = 0.0625;

    trap_R_DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + size, frow + size, cgs.media.charsetShader);
}

/// CG_DrawStringExt: draws a multi-colored string with a drop shadow,
/// optionally forcing to a fixed color. Coordinates are at 640 by 480
/// virtual resolution.
#[no_mangle]
pub unsafe extern "C" fn CG_DrawStringExt(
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
        trap_R_SetColor(color.as_ptr());
        s = string;
        xx = x;
        cnt = 0;
        while *s != 0 && cnt < maxChars {
            if Q_IsColorString(s) {
                s = s.add(2);
                continue;
            }
            CG_DrawChar(xx + 2, y + 2, charWidth, charHeight, *s as c_int);
            cnt += 1;
            xx += charWidth;
            s = s.add(1);
        }
    }

    // draw the colored text
    s = string;
    xx = x;
    cnt = 0;
    trap_R_SetColor(setColor);
    while *s != 0 && cnt < maxChars {
        if Q_IsColorString(s) {
            if forceColor == 0 {
                let t = &*addr_of!(g_color_table);
                color = t[ColorIndex(*s.add(1) as c_int) as usize];
                color[3] = *setColor.add(3);
                trap_R_SetColor(color.as_ptr());
            }
            s = s.add(2);
            continue;
        }
        CG_DrawChar(xx, y, charWidth, charHeight, *s as c_int);
        xx += charWidth;
        cnt += 1;
        s = s.add(1);
    }
    trap_R_SetColor(null());
}

#[no_mangle]
pub unsafe extern "C" fn CG_DrawBigString(x: c_int, y: c_int, s: *const c_char, alpha: f32) {
    let color: [f32; 4] = [1.0, 1.0, 1.0, alpha];
    CG_DrawStringExt(x, y, s, color.as_ptr(), qfalse, qtrue, BIGCHAR_WIDTH, BIGCHAR_HEIGHT, 0);
}

#[no_mangle]
pub unsafe extern "C" fn CG_DrawBigStringColor(x: c_int, y: c_int, s: *const c_char, color: *mut vec_t) {
    CG_DrawStringExt(x, y, s, color, qtrue, qtrue, BIGCHAR_WIDTH, BIGCHAR_HEIGHT, 0);
}

#[no_mangle]
pub unsafe extern "C" fn CG_DrawSmallString(x: c_int, y: c_int, s: *const c_char, alpha: f32) {
    let color: [f32; 4] = [1.0, 1.0, 1.0, alpha];
    CG_DrawStringExt(x, y, s, color.as_ptr(), qfalse, qfalse, SMALLCHAR_WIDTH, SMALLCHAR_HEIGHT, 0);
}

#[no_mangle]
pub unsafe extern "C" fn CG_DrawSmallStringColor(x: c_int, y: c_int, s: *const c_char, color: *mut vec_t) {
    CG_DrawStringExt(x, y, s, color, qtrue, qfalse, SMALLCHAR_WIDTH, SMALLCHAR_HEIGHT, 0);
}

/// CG_DrawStrlen: returns character count, skiping color escape codes
#[no_mangle]
pub unsafe extern "C" fn CG_DrawStrlen(str_: *const c_char) -> c_int {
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
#[no_mangle]
pub unsafe extern "C" fn CG_TileClear() {
    let w = cgs.glconfig.vidWidth;
    let h = cgs.glconfig.vidHeight;

    if cg.refdef.x == 0 && cg.refdef.y == 0 && cg.refdef.width == w && cg.refdef.height == h {
        return; // full screen rendering
    }

    let top = cg.refdef.y;
    let bottom = top + cg.refdef.height - 1;
    let left = cg.refdef.x;
    let right = left + cg.refdef.width - 1;

    // clear above view screen
    CG_TileClearBox(0, 0, w, top, cgs.media.backTileShader);

    // clear below view screen
    CG_TileClearBox(0, bottom, w, h - bottom, cgs.media.backTileShader);

    // clear left of view screen
    CG_TileClearBox(0, top, left, bottom - top + 1, cgs.media.backTileShader);

    // clear right of view screen
    CG_TileClearBox(right, top, w - right, bottom - top + 1, cgs.media.backTileShader);
}

static mut CG_FadeColor_color: vec4_t = [0.0; 4];

#[no_mangle]
pub unsafe extern "C" fn CG_FadeColor(startMsec: c_int, totalMsec: c_int) -> *mut f32 {
    let color = &mut *addr_of_mut!(CG_FadeColor_color);

    if startMsec == 0 {
        return null_mut();
    }

    let t = cg.time - startMsec;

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

static mut CG_TeamColor_red: vec4_t = [1.0, 0.2, 0.2, 1.0];
static mut CG_TeamColor_blue: vec4_t = [0.2, 0.2, 1.0, 1.0];
static mut CG_TeamColor_other: vec4_t = [1.0, 1.0, 1.0, 1.0];
static mut CG_TeamColor_spectator: vec4_t = [0.7, 0.7, 0.7, 1.0];

#[no_mangle]
pub unsafe extern "C" fn CG_TeamColor(team: c_int) -> *mut f32 {
    match team as team_t {
        TEAM_RED => addr_of_mut!(CG_TeamColor_red) as *mut f32,
        TEAM_BLUE => addr_of_mut!(CG_TeamColor_blue) as *mut f32,
        TEAM_SPECTATOR => addr_of_mut!(CG_TeamColor_spectator) as *mut f32,
        _ => addr_of_mut!(CG_TeamColor_other) as *mut f32,
    }
}

#[no_mangle]
pub unsafe extern "C" fn CG_GetColorForHealth(mut health: c_int, armor: c_int, hcolor: *mut vec_t) {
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

#[no_mangle]
pub unsafe extern "C" fn CG_ColorForHealth(hcolor: *mut vec_t) {
    CG_GetColorForHealth((*cg.snap).ps.stats[STAT_HEALTH as usize], (*cg.snap).ps.stats[STAT_ARMOR as usize], hcolor);
}

// bk001205 - code below duplicated in q3_ui/ui-atoms.c

/// UI_DrawProportionalString2's font: x, y, width (-1: not drawn)
static propMap: [[c_int; 3]; 128] = [
    [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],
    [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],
    [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],
    [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],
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

/// The banner font's capitals: x, y, width
static propMapB: [[c_int; 3]; 26] = [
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

/// UI_DrawBannerString2
unsafe fn UI_DrawBannerString2(x: c_int, y: c_int, str_: *const c_char, color: *mut vec_t) {
    // draw the colored text
    trap_R_SetColor(color);

    let mut ax = x as f32 * cgs.screenXScale + cgs.screenXBias;
    let ay = y as f32 * cgs.screenXScale;

    let mut s = str_;
    while *s != 0 {
        let mut ch = (*s as c_int & 127) as u8;
        if ch == b' ' {
            ax += (PROPB_SPACE_WIDTH as f32 + PROPB_GAP_WIDTH as f32) * cgs.screenXScale;
        } else if ch.is_ascii_uppercase() {
            ch -= b'A';
            let m = propMapB[ch as usize];
            let fcol = m[0] as f32 / 256.0f32;
            let frow = m[1] as f32 / 256.0f32;
            let fwidth = m[2] as f32 / 256.0f32;
            let fheight = PROPB_HEIGHT as f32 / 256.0f32;
            let aw = m[2] as f32 * cgs.screenXScale;
            let ah = PROPB_HEIGHT as f32 * cgs.screenXScale;
            trap_R_DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + fwidth, frow + fheight, cgs.media.charsetPropB);
            ax += aw + PROPB_GAP_WIDTH as f32 * cgs.screenXScale;
        }
        s = s.add(1);
    }

    trap_R_SetColor(null());
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawBannerString(mut x: c_int, y: c_int, str_: *const c_char, style: c_int, color: *mut vec_t) {
    let mut drawcolor: vec4_t = [0.0; 4];

    // find the width of the drawn text
    let mut s = str_;
    let mut width: c_int = 0;
    while *s != 0 {
        let ch = *s as c_int;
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

unsafe fn UI_DrawProportionalString2(x: c_int, y: c_int, str_: *const c_char, color: *mut vec_t, sizeScale: f32, charset: qhandle_t) {
    // draw the colored text
    trap_R_SetColor(color);

    let mut ax = x as f32 * cgs.screenXScale + cgs.screenXBias;
    let ay = y as f32 * cgs.screenXScale;

    let mut s = str_;
    while *s != 0 {
        let ch = (*s as c_int & 127) as usize;
        let aw: f32;
        if ch == b' ' as usize {
            aw = PROP_SPACE_WIDTH as f32 * cgs.screenXScale * sizeScale;
        } else if propMap[ch][2] != -1 {
            let fcol = propMap[ch][0] as f32 / 256.0f32;
            let frow = propMap[ch][1] as f32 / 256.0f32;
            let fwidth = propMap[ch][2] as f32 / 256.0f32;
            let fheight = PROP_HEIGHT as f32 / 256.0f32;
            aw = propMap[ch][2] as f32 * cgs.screenXScale * sizeScale;
            let ah = PROP_HEIGHT as f32 * cgs.screenXScale * sizeScale;
            trap_R_DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + fwidth, frow + fheight, charset);
        } else {
            aw = 0.0;
        }

        ax += aw + PROP_GAP_WIDTH as f32 * cgs.screenXScale * sizeScale;
        s = s.add(1);
    }

    trap_R_SetColor(null());
}

#[no_mangle]
pub unsafe extern "C" fn UI_ProportionalSizeScale(style: c_int) -> f32 {
    if style & UI_SMALLFONT != 0 {
        return 0.75;
    }

    1.00
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawProportionalString(mut x: c_int, y: c_int, str_: *const c_char, style: c_int, color: *mut vec_t) {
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
        UI_DrawProportionalString2(x + 2, y + 2, str_, drawcolor.as_mut_ptr(), sizeScale, cgs.media.charsetProp);
    }

    if style & UI_INVERSE != 0 {
        drawcolor[0] = (c(0) as f64 * 0.8) as f32;
        drawcolor[1] = (c(1) as f64 * 0.8) as f32;
        drawcolor[2] = (c(2) as f64 * 0.8) as f32;
        drawcolor[3] = c(3);
        UI_DrawProportionalString2(x, y, str_, drawcolor.as_mut_ptr(), sizeScale, cgs.media.charsetProp);
        return;
    }

    if style & UI_PULSE != 0 {
        drawcolor[0] = (c(0) as f64 * 0.8) as f32;
        drawcolor[1] = (c(1) as f64 * 0.8) as f32;
        drawcolor[2] = (c(2) as f64 * 0.8) as f32;
        drawcolor[3] = c(3);
        UI_DrawProportionalString2(x, y, str_, color, sizeScale, cgs.media.charsetProp);

        drawcolor[0] = c(0);
        drawcolor[1] = c(1);
        drawcolor[2] = c(2);
        drawcolor[3] = (0.5 + 0.5 * ((cg.time / PULSE_DIVISOR) as f64).sin()) as f32;
        UI_DrawProportionalString2(x, y, str_, drawcolor.as_mut_ptr(), sizeScale, cgs.media.charsetPropGlow);
        return;
    }

    UI_DrawProportionalString2(x, y, str_, color, sizeScale, cgs.media.charsetProp);
}
