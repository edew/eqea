//! ui_saveconfig.c: the save config menu. Nothing in q3_ui brings it up.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_SAVE0: *const c_char = c!("menu/art/save_0");
const ART_SAVE1: *const c_char = c!("menu/art/save_1");
const ART_BACKGROUND: *const c_char = c!("menu/art/cut_frame");

const ID_BACK: c_int = 11;
const ID_SAVE: c_int = 12;

#[repr(C)]
#[derive(Copy, Clone)]
struct saveConfig_t {
    menu: menuframework_s,

    banner: menutext_s,
    background: menubitmap_s,
    savename: menufield_s,
    back: menubitmap_s,
    save: menubitmap_s,
}

static mut saveConfig: saveConfig_t = unsafe { std::mem::zeroed() };

/*
===============
UI_SaveConfigMenu_BackEvent
===============
*/
unsafe extern "C" fn UI_SaveConfigMenu_BackEvent(_ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    UI_PopMenu();
}

/*
===============
UI_SaveConfigMenu_SaveEvent
===============
*/
unsafe extern "C" fn UI_SaveConfigMenu_SaveEvent(_ptr: *mut c_void, event: c_int) {
    let mut configname = [0 as c_char; MAX_QPATH as usize];

    if event != QM_ACTIVATED {
        return;
    }

    if saveConfig.savename.field.buffer[0] == 0 {
        return;
    }

    COM_StripExtension(saveConfig.savename.field.buffer.as_ptr(), configname.as_mut_ptr());
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, va(c!("writeconfig %s.cfg\n"), configname.as_ptr()));
    UI_PopMenu();
}

/*
===============
UI_SaveConfigMenu_SavenameDraw
===============
*/
unsafe extern "C" fn UI_SaveConfigMenu_SavenameDraw(self_: *mut c_void) {
    let f = self_ as *mut menufield_s;
    let style;
    let color: *mut f32;

    if f as *mut c_void == Menu_ItemAtCursor(addr_of_mut!(saveConfig.menu)) {
        style = UI_LEFT | UI_PULSE | UI_SMALLFONT;
        color = text_color_highlight.as_mut_ptr();
    } else {
        style = UI_LEFT | UI_SMALLFONT;
        color = colorRed.as_mut_ptr();
    }

    UI_DrawProportionalString(320, 192, c!("Enter filename:"), UI_CENTER | UI_SMALLFONT, color_orange.as_mut_ptr());
    UI_FillRect(
        (*f).generic.x as f32,
        (*f).generic.y as f32,
        ((*f).field.widthInChars * SMALLCHAR_WIDTH) as f32,
        SMALLCHAR_HEIGHT as f32,
        colorBlack.as_ptr(),
    );
    MField_Draw(&mut (*f).field, (*f).generic.x, (*f).generic.y, style, color);
}

/*
=================
UI_SaveConfigMenu_Init
=================
*/
unsafe fn UI_SaveConfigMenu_Init() {
    saveConfig = std::mem::zeroed();
    let s = &mut *addr_of_mut!(saveConfig);

    UI_SaveConfigMenu_Cache();
    s.menu.wrapAround = qtrue;
    s.menu.fullscreen = qtrue;

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = c!("SAVE CONFIG") as *mut c_char;
    s.banner.color = color_white.as_mut_ptr();
    s.banner.style = UI_CENTER;

    s.background.generic.type_ = MTYPE_BITMAP;
    s.background.generic.name = ART_BACKGROUND as *mut c_char;
    s.background.generic.flags = QMF_INACTIVE;
    s.background.generic.x = 142;
    s.background.generic.y = 118;
    s.background.width = 359;
    s.background.height = 256;

    s.savename.generic.type_ = MTYPE_FIELD;
    s.savename.generic.flags = QMF_NODEFAULTINIT | QMF_UPPERCASE;
    s.savename.generic.ownerdraw = Some(UI_SaveConfigMenu_SavenameDraw);
    s.savename.field.widthInChars = 20;
    s.savename.field.maxchars = 20;
    s.savename.generic.x = 240;
    s.savename.generic.y = 155 + 72;
    s.savename.generic.left = 240;
    s.savename.generic.top = 155 + 72;
    s.savename.generic.right = 233 + 20 * SMALLCHAR_WIDTH;
    s.savename.generic.bottom = 155 + 72 + SMALLCHAR_HEIGHT + 2;

    s.back.generic.type_ = MTYPE_BITMAP;
    s.back.generic.name = ART_BACK0 as *mut c_char;
    s.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.back.generic.id = ID_BACK;
    s.back.generic.callback = Some(UI_SaveConfigMenu_BackEvent);
    s.back.generic.x = 0;
    s.back.generic.y = 480 - 64;
    s.back.width = 128;
    s.back.height = 64;
    s.back.focuspic = ART_BACK1 as *mut c_char;

    s.save.generic.type_ = MTYPE_BITMAP;
    s.save.generic.name = ART_SAVE0 as *mut c_char;
    s.save.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.save.generic.id = ID_SAVE;
    s.save.generic.callback = Some(UI_SaveConfigMenu_SaveEvent);
    s.save.generic.x = 640;
    s.save.generic.y = 480 - 64;
    s.save.width = 128;
    s.save.height = 64;
    s.save.focuspic = ART_SAVE1 as *mut c_char;

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.banner) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.background) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.savename) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.back) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.save) as *mut c_void);
}

/*
=================
UI_SaveConfigMenu_Cache
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_SaveConfigMenu_Cache() {
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
    trap_R_RegisterShaderNoMip(ART_SAVE0);
    trap_R_RegisterShaderNoMip(ART_SAVE1);
    trap_R_RegisterShaderNoMip(ART_BACKGROUND);
}

/*
===============
UI_SaveConfigMenu
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_SaveConfigMenu() {
    UI_SaveConfigMenu_Init();
    UI_PushMenu(addr_of_mut!(saveConfig.menu));
}
