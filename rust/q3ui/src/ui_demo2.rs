//! ui_demo2.c: the demos menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_GO0: *const c_char = c!("menu/art/play_0");
const ART_GO1: *const c_char = c!("menu/art/play_1");
const ART_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const ART_FRAMER: *const c_char = c!("menu/art/frame1_r");
const ART_ARROWS: *const c_char = c!("menu/art/arrows_horz_0");
const ART_ARROWLEFT: *const c_char = c!("menu/art/arrows_horz_left");
const ART_ARROWRIGHT: *const c_char = c!("menu/art/arrows_horz_right");

const MAX_DEMOS: c_int = 128;
const NAMEBUFSIZE: c_int = MAX_DEMOS * 16;

const ID_BACK: c_int = 10;
const ID_GO: c_int = 11;
const ID_LIST: c_int = 12;
const ID_RIGHT: c_int = 13;
const ID_LEFT: c_int = 14;

const ARROWS_WIDTH: c_int = 128;
const ARROWS_HEIGHT: c_int = 48;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct demos_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,

    list: menulist_s,

    arrows: menubitmap_s,
    left: menubitmap_s,
    right: menubitmap_s,
    back: menubitmap_s,
    go: menubitmap_s,

    numDemos: c_int,
    names: [c_char; NAMEBUFSIZE as usize],
    demolist: [*mut c_char; MAX_DEMOS as usize],
}

/*
===============
Demos_MenuEvent
===============
*/
unsafe fn Demos_MenuEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_demos: *mut demos_t = ui.menu::<demos_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
        ID_GO => {
            UI_ForceMenuOff(ui);
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                cstr_ptr(va!(c!("demo %s\n"), *(*s_demos).list.itemnames.offset((*s_demos).list.curvalue as isize))),
            );
        }

        ID_BACK => UI_PopMenu(ui),

        ID_LEFT => {
            ScrollList_Key(ui, &mut (*s_demos).list, K_LEFTARROW as c_int);
        }

        ID_RIGHT => {
            ScrollList_Key(ui, &mut (*s_demos).list, K_RIGHTARROW as c_int);
        }
        _ => {}
    }
}

/*
=================
UI_DemosMenu_Key
=================
*/
unsafe fn UI_DemosMenu_Key(ui: &mut Ui, key: c_int) -> sfxHandle_t {
    let s_demos: *mut demos_t = ui.menu::<demos_t>();
    let _item = Menu_ItemAtCursor(&mut (*s_demos).menu) as *mut menucommon_s;

    Menu_DefaultKey(ui, &mut (*s_demos).menu, key)
}

/*
===============
Demos_MenuInit
===============
*/
unsafe fn Demos_MenuInit() -> Box<demos_t> {
    let mut len: c_int;
    let mut demoname: *mut c_char;
    let mut extension = [0 as c_char; 32];

    let mut s_demos_box: Box<demos_t> = Box::<demos_t>::new_zeroed().assume_init();
    let s_demos: *mut demos_t = &mut *s_demos_box;
    let m = &mut (*s_demos);
    m.menu.key = Some(UI_DemosMenu_Key);

    Demos_Cache();

    m.menu.fullscreen = qtrue;
    m.menu.wrapAround = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = c!("DEMOS") as *mut c_char;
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

    m.arrows.generic.type_ = MTYPE_BITMAP;
    m.arrows.generic.name = ART_ARROWS;
    m.arrows.generic.flags = QMF_INACTIVE;
    m.arrows.generic.x = 320 - ARROWS_WIDTH / 2;
    m.arrows.generic.y = 400;
    m.arrows.width = ARROWS_WIDTH;
    m.arrows.height = ARROWS_HEIGHT;

    m.left.generic.type_ = MTYPE_BITMAP;
    m.left.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_MOUSEONLY;
    m.left.generic.x = 320 - ARROWS_WIDTH / 2;
    m.left.generic.y = 400;
    m.left.generic.id = ID_LEFT;
    m.left.generic.callback = Some(Demos_MenuEvent);
    m.left.width = ARROWS_WIDTH / 2;
    m.left.height = ARROWS_HEIGHT;
    m.left.focuspic = ART_ARROWLEFT as *mut c_char;

    m.right.generic.type_ = MTYPE_BITMAP;
    m.right.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_MOUSEONLY;
    m.right.generic.x = 320;
    m.right.generic.y = 400;
    m.right.generic.id = ID_RIGHT;
    m.right.generic.callback = Some(Demos_MenuEvent);
    m.right.width = ARROWS_WIDTH / 2;
    m.right.height = ARROWS_HEIGHT;
    m.right.focuspic = ART_ARROWRIGHT as *mut c_char;

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ART_BACK0;
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.id = ID_BACK;
    m.back.generic.callback = Some(Demos_MenuEvent);
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = ART_BACK1 as *mut c_char;

    m.go.generic.type_ = MTYPE_BITMAP;
    m.go.generic.name = ART_GO0;
    m.go.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.go.generic.id = ID_GO;
    m.go.generic.callback = Some(Demos_MenuEvent);
    m.go.generic.x = 640;
    m.go.generic.y = 480 - 64;
    m.go.width = 128;
    m.go.height = 64;
    m.go.focuspic = ART_GO1 as *mut c_char;

    m.list.generic.type_ = MTYPE_SCROLLLIST;
    m.list.generic.flags = QMF_PULSEIFFOCUS;
    m.list.generic.callback = Some(Demos_MenuEvent);
    m.list.generic.id = ID_LIST;
    m.list.generic.x = 118;
    m.list.generic.y = 130;
    m.list.width = 16;
    m.list.height = 14;
    com_sprintf!(
        extension.as_mut_ptr(),
        extension.len() as c_int,
        c!("dm_%d"),
        c_ftoi(trap_Cvar_VariableValue(c"protocol")),
    );
    m.list.numitems = trap_FS_GetFileList(c"demos", cstr(&extension), &mut m.names[..NAMEBUFSIZE as usize]);
    m.list.itemnames = m.demolist.as_mut_ptr() as *mut *const c_char;
    m.list.columns = 3;

    if m.list.numitems == 0 {
        strcpy(m.names.as_mut_ptr(), c!("No Demos Found."));
        m.list.numitems = 1;

        //degenerate case, not selectable
        m.go.generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
    } else if m.list.numitems > MAX_DEMOS {
        m.list.numitems = MAX_DEMOS;
    }

    demoname = m.names.as_mut_ptr();
    for i in 0..m.list.numitems {
        *m.list.itemnames.offset(i as isize) = demoname;

        // strip extension
        len = strlen(demoname) as c_int;
        if Q_stricmp(demoname.offset(len as isize - 4), c!(".dm3")) == 0 {
            *demoname.offset(len as isize - 4) = 0;
        }

        Q_strupr(demoname);

        demoname = demoname.offset(len as isize + 1);
    }

    Menu_AddItem(&mut m.menu, addr_of_mut!(m.banner) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framel) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framer) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.list) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.arrows) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.left) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.right) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.back) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.go) as *mut c_void);

    s_demos_box
}

/*
=================
Demos_Cache
=================
*/
pub unsafe fn Demos_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_GO0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_GO1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMEL));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMER));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROWS));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROWLEFT));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROWRIGHT));
}

/*
===============
UI_DemosMenu
===============
*/
pub unsafe fn UI_DemosMenu(ui: &mut Ui) {
    let s_demos_box = Demos_MenuInit();
    UI_PushMenu(ui, Menu::from(s_demos_box));
}
