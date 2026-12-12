//! ui_cdkey.c: the CD key menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_FRAME: &CStr = c"menu/art/cut_frame";
const ART_ACCEPT0: &CStr = c"menu/art/accept_0";
const ART_ACCEPT1: &CStr = c"menu/art/accept_1";
const ART_BACK0: &CStr = c"menu/art/back_0";
const ART_BACK1: &CStr = c"menu/art/back_1";

const ID_ACCEPT: c_int = 11;
const ID_BACK: c_int = 12;

#[derive(Copy, Clone)]
pub struct cdkeyMenuInfo_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    frame: menubitmap_s,

    cdkey: menufield_s,

    accept: menubitmap_s,
    back: menubitmap_s,
}
q3zero::zeroable!(cdkeyMenuInfo_t);
menu_items! { cdkeyMenuInfo_t { banner: Text, frame: Bitmap, cdkey: Field, accept: Bitmap, back: Bitmap } }

/*
===============
UI_CDKeyMenu_Event
===============
*/
fn UI_CDKeyMenu_Event(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    let cdkeyMenuInfo = m.state::<cdkeyMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match cdkeyMenuInfo.item(id).common().id {
        ID_ACCEPT => {
            if cdkeyMenuInfo.cdkey.field.buffer[0] != 0 {
                trap_SetCDKey(&cstr(&cdkeyMenuInfo.cdkey.field.buffer));
            }
            UI_PopMenu(ui);
        }

        ID_BACK => UI_PopMenu(ui),
        _ => {}
    }
}

/*
=================
UI_CDKeyMenu_PreValidateKey
=================
*/
fn UI_CDKeyMenu_PreValidateKey(key: &CStr) -> c_int {
    let key = key.to_bytes();

    if key.len() != 16 {
        return 1;
    }

    for &ch in key {
        match ch {
            b'2' | b'3' | b'7' | b'a' | b'b' | b'c' | b'd' | b'g' | b'h' | b'j' | b'l' | b'p' | b'r' | b's' | b't'
            | b'w' => continue,
            _ => return -1,
        }
    }

    0
}

/*
=================
UI_CDKeyMenu_DrawKey
=================
*/
fn UI_CDKeyMenu_DrawKey(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId) {
    let focus: bool;
    let mut style: c_int;
    let c: c_char;
    let color: &vec4_t;
    let x: c_int;
    let y: c_int;
    let val: c_int;

    let cursor = m.frame().cursor;
    let f = m.item(id).field();

    focus = cursor == f.generic.menuPosition;

    style = UI_LEFT;
    if focus {
        color = &color_yellow;
    } else {
        color = &color_orange;
    }

    x = 320 - 8 * BIGCHAR_WIDTH;
    y = 240 - BIGCHAR_HEIGHT / 2;
    UI_FillRect(ui, x as f32, y as f32, (16 * BIGCHAR_WIDTH) as f32, BIGCHAR_HEIGHT as f32, &listbar_color);
    UI_DrawString(ui, x, y, &cstr(&f.field.buffer), style, color);

    // draw cursor if we have focus
    if focus {
        if trap_Key_GetOverstrikeMode() {
            c = 11;
        } else {
            c = 10;
        }

        style &= !UI_PULSE;
        style |= UI_BLINK;

        UI_DrawChar(ui, x + f.field.cursor * BIGCHAR_WIDTH, y, c as c_int, style, &color_white);
    }

    val = UI_CDKeyMenu_PreValidateKey(&cstr(&f.field.buffer));
    if val == 1 {
        UI_DrawProportionalString(ui, 320, 376, c"Please enter your CD Key", UI_CENTER | UI_SMALLFONT, &color_yellow);
    } else if val == 0 {
        UI_DrawProportionalString(
            ui,
            320,
            376,
            c"The CD Key appears to be valid, thank you",
            UI_CENTER | UI_SMALLFONT,
            &color_white,
        );
    } else {
        UI_DrawProportionalString(ui, 320, 376, c"The CD Key is not valid", UI_CENTER | UI_SMALLFONT, &color_red);
    }
}

/*
===============
UI_CDKeyMenu_Init
===============
*/
fn UI_CDKeyMenu_Init(ui: &mut Ui) -> Box<cdkeyMenuInfo_t> {
    trap_Cvar_Set(c"ui_cdkeychecked", c"1");

    UI_CDKeyMenu_Cache(ui);

    let mut cdkeyMenuInfo: Box<cdkeyMenuInfo_t> = Box::new(q3zero::zeroed());
    let m = &mut *cdkeyMenuInfo;
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = ItemStr::Static(c"CD KEY");
    m.banner.color = Some(&color_white);
    m.banner.style = UI_CENTER;

    m.frame.generic.type_ = MTYPE_BITMAP;
    m.frame.generic.name = ItemStr::Static(ART_FRAME);
    m.frame.generic.flags = QMF_INACTIVE;
    m.frame.generic.x = 142;
    m.frame.generic.y = 118;
    m.frame.width = 359;
    m.frame.height = 256;

    m.cdkey.generic.type_ = MTYPE_FIELD;
    m.cdkey.generic.name = ItemStr::Static(c"CD Key:");
    m.cdkey.generic.flags = QMF_LOWERCASE;
    m.cdkey.generic.x = c_dtoi(320.0 - BIGCHAR_WIDTH as f64 * 2.5);
    m.cdkey.generic.y = 240 - BIGCHAR_HEIGHT / 2;
    m.cdkey.field.widthInChars = 16;
    m.cdkey.field.maxchars = 16;
    m.cdkey.generic.ownerdraw = Some(UI_CDKeyMenu_DrawKey);

    m.accept.generic.type_ = MTYPE_BITMAP;
    m.accept.generic.name = ItemStr::Static(ART_ACCEPT0);
    m.accept.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.accept.generic.id = ID_ACCEPT;
    m.accept.generic.callback = Some(UI_CDKeyMenu_Event);
    m.accept.generic.x = 640;
    m.accept.generic.y = 480 - 64;
    m.accept.width = 128;
    m.accept.height = 64;
    m.accept.focuspic = Some(ART_ACCEPT1);

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ItemStr::Static(ART_BACK0);
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.id = ID_BACK;
    m.back.generic.callback = Some(UI_CDKeyMenu_Event);
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = Some(ART_BACK1);

    Menu_AddItem(m, cdkeyMenuInfo_t::banner);
    Menu_AddItem(m, cdkeyMenuInfo_t::frame);
    Menu_AddItem(m, cdkeyMenuInfo_t::cdkey);
    Menu_AddItem(m, cdkeyMenuInfo_t::accept);
    if !ui.menus.is_empty() {
        Menu_AddItem(m, cdkeyMenuInfo_t::back);
    }

    trap_GetCDKey(&mut m.cdkey.field.buffer[..(m.cdkey.field.maxchars + 1) as usize]);
    if !trap_VerifyCDKey(&cstr(&m.cdkey.field.buffer), None) {
        m.cdkey.field.buffer[0] = 0;
    }

    cdkeyMenuInfo
}

/*
=================
UI_CDKeyMenu_Cache
=================
*/
pub fn UI_CDKeyMenu_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(ART_ACCEPT0);
    trap_R_RegisterShaderNoMip(ART_ACCEPT1);
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
    trap_R_RegisterShaderNoMip(ART_FRAME);
}

/*
===============
UI_CDKeyMenu
===============
*/
pub fn UI_CDKeyMenu(ui: &mut Ui) {
    let cdkeyMenuInfo = UI_CDKeyMenu_Init(ui);
    UI_PushMenu(ui, Menu::from(cdkeyMenuInfo));
}

/*
===============
UI_CDKeyMenu_f
===============
*/
pub fn UI_CDKeyMenu_f(ui: &mut Ui) {
    UI_CDKeyMenu(ui);
}
