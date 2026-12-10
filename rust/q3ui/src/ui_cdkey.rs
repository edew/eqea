//! ui_cdkey.c: the CD key menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_FRAME: *const c_char = c!("menu/art/cut_frame");
const ART_ACCEPT0: *const c_char = c!("menu/art/accept_0");
const ART_ACCEPT1: *const c_char = c!("menu/art/accept_1");
const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");

const ID_ACCEPT: c_int = 11;
const ID_BACK: c_int = 12;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct cdkeyMenuInfo_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    frame: menubitmap_s,

    cdkey: menufield_s,

    accept: menubitmap_s,
    back: menubitmap_s,
}

/*
===============
UI_CDKeyMenu_Event
===============
*/
unsafe fn UI_CDKeyMenu_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let cdkeyMenuInfo: *mut cdkeyMenuInfo_t = ui.menu::<cdkeyMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
        ID_ACCEPT => {
            if (*cdkeyMenuInfo).cdkey.field.buffer[0] != 0 {
                trap_SetCDKey(cstr(&(*cdkeyMenuInfo).cdkey.field.buffer));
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
unsafe fn UI_CDKeyMenu_PreValidateKey(mut key: *const c_char) -> c_int {
    let mut ch: c_char;

    if strlen(key) != 16 {
        return 1;
    }

    loop {
        ch = *key;
        key = key.add(1);
        if ch == 0 {
            break;
        }
        match ch as u8 {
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
unsafe fn UI_CDKeyMenu_DrawKey(ui: &mut Ui, self_: *mut c_void) {
    let f: *mut menufield_s;
    let focus: bool;
    let mut style: c_int;
    let c: c_char;
    let color: *mut f32;
    let x: c_int;
    let y: c_int;
    let val: c_int;

    f = self_ as *mut menufield_s;

    focus = (*(*f).generic.parent).cursor == (*f).generic.menuPosition;

    style = UI_LEFT;
    if focus {
        color = color_yellow.as_ptr().cast_mut();
    } else {
        color = color_orange.as_ptr().cast_mut();
    }

    x = 320 - 8 * BIGCHAR_WIDTH;
    y = 240 - BIGCHAR_HEIGHT / 2;
    UI_FillRect(ui, x as f32, y as f32, (16 * BIGCHAR_WIDTH) as f32, BIGCHAR_HEIGHT as f32, listbar_color.as_ptr());
    UI_DrawString(ui, x, y, (*f).field.buffer.as_ptr(), style, color);

    // draw cursor if we have focus
    if focus {
        if trap_Key_GetOverstrikeMode() {
            c = 11;
        } else {
            c = 10;
        }

        style &= !UI_PULSE;
        style |= UI_BLINK;

        UI_DrawChar(ui, x + (*f).field.cursor * BIGCHAR_WIDTH, y, c as c_int, style, color_white.as_ptr().cast_mut());
    }

    val = UI_CDKeyMenu_PreValidateKey((*f).field.buffer.as_ptr());
    if val == 1 {
        UI_DrawProportionalString(
            ui,
            320,
            376,
            c!("Please enter your CD Key"),
            UI_CENTER | UI_SMALLFONT,
            color_yellow.as_ptr().cast_mut(),
        );
    } else if val == 0 {
        UI_DrawProportionalString(
            ui,
            320,
            376,
            c!("The CD Key appears to be valid, thank you"),
            UI_CENTER | UI_SMALLFONT,
            color_white.as_ptr().cast_mut(),
        );
    } else {
        UI_DrawProportionalString(
            ui,
            320,
            376,
            c!("The CD Key is not valid"),
            UI_CENTER | UI_SMALLFONT,
            color_red.as_ptr().cast_mut(),
        );
    }
}

/*
===============
UI_CDKeyMenu_Init
===============
*/
unsafe fn UI_CDKeyMenu_Init(ui: &mut Ui) -> Box<cdkeyMenuInfo_t> {
    trap_Cvar_Set(c"ui_cdkeychecked", c"1");

    UI_CDKeyMenu_Cache();

    let mut cdkeyMenuInfo_box: Box<cdkeyMenuInfo_t> = Box::<cdkeyMenuInfo_t>::new_zeroed().assume_init();
    let cdkeyMenuInfo: *mut cdkeyMenuInfo_t = &mut *cdkeyMenuInfo_box;
    let m = &mut (*cdkeyMenuInfo);
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = c!("CD KEY") as *mut c_char;
    m.banner.color = color_white.as_ptr().cast_mut();
    m.banner.style = UI_CENTER;

    m.frame.generic.type_ = MTYPE_BITMAP;
    m.frame.generic.name = ART_FRAME;
    m.frame.generic.flags = QMF_INACTIVE;
    m.frame.generic.x = 142;
    m.frame.generic.y = 118;
    m.frame.width = 359;
    m.frame.height = 256;

    m.cdkey.generic.type_ = MTYPE_FIELD;
    m.cdkey.generic.name = c!("CD Key:");
    m.cdkey.generic.flags = QMF_LOWERCASE;
    m.cdkey.generic.x = c_dtoi(320.0 - BIGCHAR_WIDTH as f64 * 2.5);
    m.cdkey.generic.y = 240 - BIGCHAR_HEIGHT / 2;
    m.cdkey.field.widthInChars = 16;
    m.cdkey.field.maxchars = 16;
    m.cdkey.generic.ownerdraw = Some(UI_CDKeyMenu_DrawKey);

    m.accept.generic.type_ = MTYPE_BITMAP;
    m.accept.generic.name = ART_ACCEPT0;
    m.accept.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.accept.generic.id = ID_ACCEPT;
    m.accept.generic.callback = Some(UI_CDKeyMenu_Event);
    m.accept.generic.x = 640;
    m.accept.generic.y = 480 - 64;
    m.accept.width = 128;
    m.accept.height = 64;
    m.accept.focuspic = ART_ACCEPT1 as *mut c_char;

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ART_BACK0;
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.id = ID_BACK;
    m.back.generic.callback = Some(UI_CDKeyMenu_Event);
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = ART_BACK1 as *mut c_char;

    Menu_AddItem(&mut m.menu, addr_of_mut!(m.banner) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.frame) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cdkey) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.accept) as *mut c_void);
    if !ui.menus.is_empty() {
        Menu_AddItem(&mut m.menu, addr_of_mut!(m.back) as *mut c_void);
    }

    trap_GetCDKey(&mut m.cdkey.field.buffer[..(m.cdkey.field.maxchars + 1) as usize]);
    if !trap_VerifyCDKey(cstr(&m.cdkey.field.buffer), None) {
        m.cdkey.field.buffer[0] = 0;
    }

    cdkeyMenuInfo_box
}

/*
=================
UI_CDKeyMenu_Cache
=================
*/
pub unsafe fn UI_CDKeyMenu_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ACCEPT0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ACCEPT1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAME));
}

/*
===============
UI_CDKeyMenu
===============
*/
pub unsafe fn UI_CDKeyMenu(ui: &mut Ui) {
    let cdkeyMenuInfo_box = UI_CDKeyMenu_Init(ui);
    UI_PushMenu(ui, Menu::from(cdkeyMenuInfo_box));
}

/*
===============
UI_CDKeyMenu_f
===============
*/
pub unsafe fn UI_CDKeyMenu_f(ui: &mut Ui) {
    UI_CDKeyMenu(ui);
}
