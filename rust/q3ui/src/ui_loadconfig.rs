//! ui_loadconfig.c: the load config menu. Nothing in q3_ui brings it up.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_FIGHT0: *const c_char = c!("menu/art/load_0");
const ART_FIGHT1: *const c_char = c!("menu/art/load_1");
const ART_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const ART_FRAMER: *const c_char = c!("menu/art/frame1_r");
const ART_ARROWS: *const c_char = c!("menu/art/arrows_horz_0");
const ART_ARROWLEFT: *const c_char = c!("menu/art/arrows_horz_left");
const ART_ARROWRIGHT: *const c_char = c!("menu/art/arrows_horz_right");

const MAX_CONFIGS: c_int = 128;
const NAMEBUFSIZE: c_int = MAX_CONFIGS * 16;

const ID_BACK: c_int = 10;
const ID_GO: c_int = 11;
const ID_LIST: c_int = 12;
const ID_LEFT: c_int = 13;
const ID_RIGHT: c_int = 14;

const ARROWS_WIDTH: c_int = 128;
const ARROWS_HEIGHT: c_int = 48;

#[repr(C)]
#[derive(Copy, Clone)]
struct configs_t {
    menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,

    list: menulist_s,

    arrows: menubitmap_s,
    left: menubitmap_s,
    right: menubitmap_s,
    back: menubitmap_s,
    go: menubitmap_s,

    names: [c_char; NAMEBUFSIZE as usize],
    configlist: [*mut c_char; MAX_CONFIGS as usize],
}

static mut s_configs: configs_t = unsafe { std::mem::zeroed() };

/*
===============
LoadConfig_MenuEvent
===============
*/
unsafe extern "C" fn LoadConfig_MenuEvent(ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    let s = &mut *addr_of_mut!(s_configs);
    match (*(ptr as *mut menucommon_s)).id {
        ID_GO => {
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                va(c!("exec %s\n"), *s.list.itemnames.offset(s.list.curvalue as isize)),
            );
            UI_PopMenu();
        }

        ID_BACK => {
            UI_PopMenu();
        }

        ID_LEFT => {
            ScrollList_Key(&mut s.list, K_LEFTARROW as c_int);
        }

        ID_RIGHT => {
            ScrollList_Key(&mut s.list, K_RIGHTARROW as c_int);
        }
        _ => {}
    }
}

/*
===============
LoadConfig_MenuInit
===============
*/
unsafe fn LoadConfig_MenuInit() {
    UI_LoadConfig_Cache();

    s_configs = std::mem::zeroed();
    let s = &mut *addr_of_mut!(s_configs);
    s.menu.wrapAround = qtrue;
    s.menu.fullscreen = qtrue;

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = c!("LOAD CONFIG") as *mut c_char;
    s.banner.color = color_white.as_mut_ptr();
    s.banner.style = UI_CENTER;

    s.framel.generic.type_ = MTYPE_BITMAP;
    s.framel.generic.name = ART_FRAMEL as *mut c_char;
    s.framel.generic.flags = QMF_INACTIVE;
    s.framel.generic.x = 0;
    s.framel.generic.y = 78;
    s.framel.width = 256;
    s.framel.height = 329;

    s.framer.generic.type_ = MTYPE_BITMAP;
    s.framer.generic.name = ART_FRAMER as *mut c_char;
    s.framer.generic.flags = QMF_INACTIVE;
    s.framer.generic.x = 376;
    s.framer.generic.y = 76;
    s.framer.width = 256;
    s.framer.height = 334;

    s.arrows.generic.type_ = MTYPE_BITMAP;
    s.arrows.generic.name = ART_ARROWS as *mut c_char;
    s.arrows.generic.flags = QMF_INACTIVE;
    s.arrows.generic.x = 320 - ARROWS_WIDTH / 2;
    s.arrows.generic.y = 400;
    s.arrows.width = ARROWS_WIDTH;
    s.arrows.height = ARROWS_HEIGHT;

    s.left.generic.type_ = MTYPE_BITMAP;
    s.left.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_MOUSEONLY;
    s.left.generic.x = 320 - ARROWS_WIDTH / 2;
    s.left.generic.y = 400;
    s.left.generic.id = ID_LEFT;
    s.left.generic.callback = Some(LoadConfig_MenuEvent);
    s.left.width = ARROWS_WIDTH / 2;
    s.left.height = ARROWS_HEIGHT;
    s.left.focuspic = ART_ARROWLEFT as *mut c_char;

    s.right.generic.type_ = MTYPE_BITMAP;
    s.right.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_MOUSEONLY;
    s.right.generic.x = 320;
    s.right.generic.y = 400;
    s.right.generic.id = ID_RIGHT;
    s.right.generic.callback = Some(LoadConfig_MenuEvent);
    s.right.width = ARROWS_WIDTH / 2;
    s.right.height = ARROWS_HEIGHT;
    s.right.focuspic = ART_ARROWRIGHT as *mut c_char;

    s.back.generic.type_ = MTYPE_BITMAP;
    s.back.generic.name = ART_BACK0 as *mut c_char;
    s.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.back.generic.id = ID_BACK;
    s.back.generic.callback = Some(LoadConfig_MenuEvent);
    s.back.generic.x = 0;
    s.back.generic.y = 480 - 64;
    s.back.width = 128;
    s.back.height = 64;
    s.back.focuspic = ART_BACK1 as *mut c_char;

    s.go.generic.type_ = MTYPE_BITMAP;
    s.go.generic.name = ART_FIGHT0 as *mut c_char;
    s.go.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.go.generic.id = ID_GO;
    s.go.generic.callback = Some(LoadConfig_MenuEvent);
    s.go.generic.x = 640;
    s.go.generic.y = 480 - 64;
    s.go.width = 128;
    s.go.height = 64;
    s.go.focuspic = ART_FIGHT1 as *mut c_char;

    // scan for configs
    s.list.generic.type_ = MTYPE_SCROLLLIST;
    s.list.generic.flags = QMF_PULSEIFFOCUS;
    s.list.generic.callback = Some(LoadConfig_MenuEvent);
    s.list.generic.id = ID_LIST;
    s.list.generic.x = 118;
    s.list.generic.y = 130;
    s.list.width = 16;
    s.list.height = 14;
    s.list.numitems = trap_FS_GetFileList(c!(""), c!("cfg"), s.names.as_mut_ptr(), NAMEBUFSIZE);
    s.list.itemnames = s.configlist.as_mut_ptr() as *mut *const c_char;
    s.list.columns = 3;

    if s.list.numitems == 0 {
        strcpy(s.names.as_mut_ptr(), c!("No Files Found."));
        s.list.numitems = 1;

        //degenerate case, not selectable
        s.go.generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
    } else if s.list.numitems > MAX_CONFIGS {
        s.list.numitems = MAX_CONFIGS;
    }

    let mut configname = s.names.as_mut_ptr();
    for i in 0..s.list.numitems {
        *s.list.itemnames.offset(i as isize) = configname;

        // strip extension
        let len = strlen(configname) as c_int;
        if Q_stricmp(configname.offset(len as isize - 4), c!(".cfg")) == 0 {
            *configname.offset(len as isize - 4) = 0;
        }

        Q_strupr(configname);

        configname = configname.offset(len as isize + 1);
    }

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.banner) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.framel) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.framer) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.list) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.arrows) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.left) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.right) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.back) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.go) as *mut c_void);
}

/*
=================
UI_LoadConfig_Cache
=================
*/
pub unsafe extern "C" fn UI_LoadConfig_Cache() {
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
    trap_R_RegisterShaderNoMip(ART_FIGHT0);
    trap_R_RegisterShaderNoMip(ART_FIGHT1);
    trap_R_RegisterShaderNoMip(ART_FRAMEL);
    trap_R_RegisterShaderNoMip(ART_FRAMER);
    trap_R_RegisterShaderNoMip(ART_ARROWS);
    trap_R_RegisterShaderNoMip(ART_ARROWLEFT);
    trap_R_RegisterShaderNoMip(ART_ARROWRIGHT);
}

/*
===============
UI_LoadConfigMenu
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_LoadConfigMenu() {
    LoadConfig_MenuInit();
    UI_PushMenu(addr_of_mut!(s_configs.menu));
}
