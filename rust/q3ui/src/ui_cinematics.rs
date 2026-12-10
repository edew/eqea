//! ui_cinematics.c: the cinematics menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const ART_FRAMER: *const c_char = c!("menu/art/frame1_r");

const VERTICAL_SPACING: c_int = 30;

const ID_BACK: c_int = 10;
const ID_CIN_IDLOGO: c_int = 11;
const ID_CIN_INTRO: c_int = 12;
const ID_CIN_TIER1: c_int = 13;
const ID_CIN_TIER2: c_int = 14;
const ID_CIN_TIER3: c_int = 15;
const ID_CIN_TIER4: c_int = 16;
const ID_CIN_TIER5: c_int = 17;
const ID_CIN_TIER6: c_int = 18;
const ID_CIN_TIER7: c_int = 19;
const ID_CIN_END: c_int = 20;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct cinematicsMenuInfo_t {
    pub menu: menuframework_s,
    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,
    cin_idlogo: menutext_s,
    cin_intro: menutext_s,
    cin_tier1: menutext_s,
    cin_tier2: menutext_s,
    cin_tier3: menutext_s,
    cin_tier4: menutext_s,
    cin_tier5: menutext_s,
    cin_tier6: menutext_s,
    cin_tier7: menutext_s,
    cin_end: menutext_s,
    back: menubitmap_s,
}

#[used] // else LLVM makes it a relative lookup table and the C's array is gone
static cinematics: Table<[*const c_char; 10]> = Table([
    c!("idlogo"),
    c!("intro"),
    c!("tier1"),
    c!("tier2"),
    c!("tier3"),
    c!("tier4"),
    c!("tier5"),
    c!("tier6"),
    c!("tier7"),
    c!("end"),
]);

/*
===============
UI_CinematicsMenu_BackEvent
===============
*/
fn UI_CinematicsMenu_BackEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu(ui);
}

/*
===============
UI_CinematicsMenu_Event
===============
*/
unsafe fn UI_CinematicsMenu_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let n: c_int;

    if event != QM_ACTIVATED {
        return;
    }

    n = (*(ptr as *mut menucommon_s)).id - ID_CIN_IDLOGO;
    trap_Cvar_Set(c"nextmap", cstr_ptr(va!(c!("ui_cinematics %i"), n)));
    if ui.uis.demoversion != 0 && (*(ptr as *mut menucommon_s)).id == ID_CIN_END {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"disconnect; cinematic demoEnd.RoQ 1\n");
    } else {
        trap_Cmd_ExecuteText(
            EXEC_APPEND as c_int,
            cstr_ptr(va!(c!("disconnect; cinematic %s.RoQ\n"), cinematics[n as usize])),
        );
    }
}

/// One of the cinematics, grayed when it isn't to be shown.
unsafe fn UI_CinematicsMenu_Item(t: *mut menutext_s, y: c_int, id: c_int, string: *const c_char, grayed: bool) {
    (*t).generic.type_ = MTYPE_PTEXT;
    (*t).generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    (*t).generic.x = 320;
    (*t).generic.y = y;
    (*t).generic.id = id;
    (*t).generic.callback = Some(UI_CinematicsMenu_Event);
    (*t).string = string as *mut c_char;
    (*t).color = color_red.as_ptr().cast_mut();
    (*t).style = UI_CENTER;
    if grayed {
        (*t).generic.flags |= QMF_GRAYED;
    }
}

/*
===============
UI_CinematicsMenu_Init
===============
*/
unsafe fn UI_CinematicsMenu_Init(ui: &mut Ui) -> Box<cinematicsMenuInfo_t> {
    let mut y: c_int;

    UI_CinematicsMenu_Cache();

    let mut cinematicsMenuInfo_box: Box<cinematicsMenuInfo_t> = Box::<cinematicsMenuInfo_t>::new_zeroed().assume_init();
    let cinematicsMenuInfo: *mut cinematicsMenuInfo_t = &mut *cinematicsMenuInfo_box;
    let m = &mut (*cinematicsMenuInfo);
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = c!("CINEMATICS") as *mut c_char;
    m.banner.color = color_white.as_ptr().cast_mut();
    m.banner.style = UI_CENTER;

    m.framel.generic.type_ = MTYPE_BITMAP;
    m.framel.generic.name = ART_FRAMEL;
    m.framel.generic.flags = QMF_INACTIVE;
    m.framel.generic.x = 0;
    m.framel.generic.y = 78;
    m.framel.width = 256;
    m.framel.height = 329;

    m.framer.generic.type_ = MTYPE_BITMAP;
    m.framer.generic.name = ART_FRAMER;
    m.framer.generic.flags = QMF_INACTIVE;
    m.framer.generic.x = 376;
    m.framer.generic.y = 76;
    m.framer.width = 256;
    m.framer.height = 334;

    y = 100;
    UI_CinematicsMenu_Item(&mut m.cin_idlogo, y, ID_CIN_IDLOGO, c!("ID LOGO"), false);

    y += VERTICAL_SPACING;
    UI_CinematicsMenu_Item(&mut m.cin_intro, y, ID_CIN_INTRO, c!("INTRO"), ui.uis.demoversion != 0);

    y += VERTICAL_SPACING;
    UI_CinematicsMenu_Item(&mut m.cin_tier1, y, ID_CIN_TIER1, c!("Tier 1"), UI_CanShowTierVideo(ui, 1) == 0);

    y += VERTICAL_SPACING;
    UI_CinematicsMenu_Item(&mut m.cin_tier2, y, ID_CIN_TIER2, c!("Tier 2"), UI_CanShowTierVideo(ui, 2) == 0);

    y += VERTICAL_SPACING;
    UI_CinematicsMenu_Item(&mut m.cin_tier3, y, ID_CIN_TIER3, c!("Tier 3"), UI_CanShowTierVideo(ui, 3) == 0);

    y += VERTICAL_SPACING;
    UI_CinematicsMenu_Item(&mut m.cin_tier4, y, ID_CIN_TIER4, c!("Tier 4"), UI_CanShowTierVideo(ui, 4) == 0);

    y += VERTICAL_SPACING;
    UI_CinematicsMenu_Item(&mut m.cin_tier5, y, ID_CIN_TIER5, c!("Tier 5"), UI_CanShowTierVideo(ui, 5) == 0);

    y += VERTICAL_SPACING;
    UI_CinematicsMenu_Item(&mut m.cin_tier6, y, ID_CIN_TIER6, c!("Tier 6"), UI_CanShowTierVideo(ui, 6) == 0);

    y += VERTICAL_SPACING;
    UI_CinematicsMenu_Item(&mut m.cin_tier7, y, ID_CIN_TIER7, c!("Tier 7"), UI_CanShowTierVideo(ui, 7) == 0);

    y += VERTICAL_SPACING;
    UI_CinematicsMenu_Item(&mut m.cin_end, y, ID_CIN_END, c!("END"), UI_CanShowTierVideo(ui, 8) == 0);

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ART_BACK0;
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.id = ID_BACK;
    m.back.generic.callback = Some(UI_CinematicsMenu_BackEvent);
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = ART_BACK1 as *mut c_char;

    Menu_AddItem(&mut m.menu, addr_of_mut!(m.banner) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framel) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framer) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cin_idlogo) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cin_intro) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cin_tier1) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cin_tier2) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cin_tier3) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cin_tier4) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cin_tier5) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cin_tier6) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cin_tier7) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cin_end) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.back) as *mut c_void);

    cinematicsMenuInfo_box
}

/*
=================
UI_CinematicsMenu_Cache
=================
*/
pub unsafe fn UI_CinematicsMenu_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMEL));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMER));
}

/*
===============
UI_CinematicsMenu
===============
*/
pub unsafe fn UI_CinematicsMenu(ui: &mut Ui) {
    let cinematicsMenuInfo_box = UI_CinematicsMenu_Init(ui);
    UI_PushMenu(ui, Menu::from(cinematicsMenuInfo_box));
}

/*
===============
UI_CinematicsMenu_f
===============
*/
pub unsafe fn UI_CinematicsMenu_f(ui: &mut Ui) {
    let n: c_int;

    n = atoi(UI_Argv(1));
    UI_CinematicsMenu(ui);
    let cinematicsMenuInfo: *mut cinematicsMenuInfo_t = ui.menu::<cinematicsMenuInfo_t>();
    // unchecked, as in C: n comes from the command line
    let item = *(*cinematicsMenuInfo).menu.items.as_ptr().offset(n as isize + 3);
    Menu_SetCursorToItem(ui, &mut (*cinematicsMenuInfo).menu, item);
}
