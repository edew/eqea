//! ui_mods.c: the mods menu.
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

const MAX_MODS: c_int = 64;
const NAMEBUFSIZE: c_int = MAX_MODS * 48;
const GAMEBUFSIZE: c_int = MAX_MODS * 16;

const ID_BACK: c_int = 10;
const ID_GO: c_int = 11;
const ID_LIST: c_int = 12;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct mods_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,

    list: menulist_s,

    back: menubitmap_s,
    go: menubitmap_s,

    description: [c_char; NAMEBUFSIZE as usize],
    fs_game: [c_char; GAMEBUFSIZE as usize],

    descriptionPtr: *mut c_char,
    fs_gamePtr: *mut c_char,

    descriptionList: [*mut c_char; MAX_MODS as usize],
    fs_gameList: [*mut c_char; MAX_MODS as usize],
}

/*
===============
UI_Mods_MenuEvent
===============
*/
unsafe fn UI_Mods_MenuEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_mods: *mut mods_t = ui.menu::<mods_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
        ID_GO => {
            trap_Cvar_Set(
                c"fs_game",
                cstr_ptr(*(*s_mods).fs_gameList.as_ptr().offset((*s_mods).list.curvalue as isize)),
            );
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"vid_restart;");
            UI_PopMenu(ui);
        }

        ID_BACK => UI_PopMenu(ui),
        _ => {}
    }
}

/*
===============
UI_Mods_ParseInfos
===============
*/
unsafe fn UI_Mods_ParseInfos(s_mods: *mut mods_t, modDir: *const c_char, modDesc: *const c_char) {
    // unchecked, as in C: more than MAX_MODS mods run over the lists
    let m = addr_of_mut!((*s_mods));
    let n = (*m).list.numitems as isize;
    *(*m).fs_gameList.as_mut_ptr().offset(n) = (*m).fs_gamePtr;
    Q_strncpyz((*m).fs_gamePtr, modDir, 16);

    *(*m).descriptionList.as_mut_ptr().offset(n) = (*m).descriptionPtr;
    Q_strncpyz((*m).descriptionPtr, modDesc, 48);

    *(*m).list.itemnames.offset(n) = (*m).descriptionPtr;
    (*m).descriptionPtr = (*m).descriptionPtr.add(strlen((*m).descriptionPtr) + 1);
    (*m).fs_gamePtr = (*m).fs_gamePtr.add(strlen((*m).fs_gamePtr) + 1);
    (*m).list.numitems += 1;
}

// (#if 0 bk001204 - unused: UI_Mods_LoadModsFromFile)

/*
===============
UI_Mods_LoadMods
===============
*/
unsafe fn UI_Mods_LoadMods(s_mods: *mut mods_t) {
    let numdirs: c_int;
    let mut dirlist = [0 as c_char; 2048];
    let mut dirptr: *mut c_char;
    let mut descptr: *mut c_char;
    let mut dirlen: c_int;

    (*s_mods).list.itemnames = (*s_mods).descriptionList.as_mut_ptr() as *mut *const c_char;
    (*s_mods).descriptionPtr = (*s_mods).description.as_mut_ptr();
    (*s_mods).fs_gamePtr = (*s_mods).fs_game.as_mut_ptr();

    // always start off with baseq3
    (*s_mods).list.numitems = 1;
    (*s_mods).descriptionList[0] = c!("Quake III Arena") as *mut c_char;
    *(*s_mods).list.itemnames = (*s_mods).descriptionList[0];
    (*s_mods).fs_gameList[0] = c!("") as *mut c_char;

    numdirs = trap_FS_GetFileList(c"$modlist", c"", &mut dirlist);
    dirptr = dirlist.as_mut_ptr();
    for _ in 0..numdirs {
        dirlen = strlen(dirptr) as c_int + 1;
        descptr = dirptr.offset(dirlen as isize);
        UI_Mods_ParseInfos(s_mods, dirptr, descptr);
        dirptr = dirptr.offset((dirlen + strlen(descptr) as c_int + 1) as isize);
    }

    trap_Print(cstr_ptr(va!(c!("%i mods parsed\n"), (*s_mods).list.numitems)));
    if (*s_mods).list.numitems > MAX_MODS {
        (*s_mods).list.numitems = MAX_MODS;
    }
}

/*
===============
UI_Mods_MenuInit
===============
*/
unsafe fn UI_Mods_MenuInit() -> Box<mods_t> {
    UI_ModsMenu_Cache();

    let mut s_mods_box: Box<mods_t> = Box::<mods_t>::new_zeroed().assume_init();
    let s_mods: *mut mods_t = &mut *s_mods_box;
    let m = &mut (*s_mods);
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = c!("MODS") as *mut c_char;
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

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ART_BACK0;
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.id = ID_BACK;
    m.back.generic.callback = Some(UI_Mods_MenuEvent);
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = ART_BACK1 as *mut c_char;

    m.go.generic.type_ = MTYPE_BITMAP;
    m.go.generic.name = ART_FIGHT0;
    m.go.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.go.generic.id = ID_GO;
    m.go.generic.callback = Some(UI_Mods_MenuEvent);
    m.go.generic.x = 640;
    m.go.generic.y = 480 - 64;
    m.go.width = 128;
    m.go.height = 64;
    m.go.focuspic = ART_FIGHT1 as *mut c_char;

    // scan for mods
    m.list.generic.type_ = MTYPE_SCROLLLIST;
    m.list.generic.flags = QMF_PULSEIFFOCUS | QMF_CENTER_JUSTIFY;
    m.list.generic.callback = Some(UI_Mods_MenuEvent);
    m.list.generic.id = ID_LIST;
    m.list.generic.x = 320;
    m.list.generic.y = 130;
    m.list.width = 48;
    m.list.height = 14;

    UI_Mods_LoadMods(s_mods);

    let m = &mut (*s_mods);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.banner) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framel) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framer) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.list) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.back) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.go) as *mut c_void);

    s_mods_box
}

/*
=================
UI_Mods_Cache
=================
*/
pub unsafe fn UI_ModsMenu_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FIGHT0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FIGHT1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMEL));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMER));
}

/*
===============
UI_ModsMenu
===============
*/
pub unsafe fn UI_ModsMenu(ui: &mut Ui) {
    let s_mods_box = UI_Mods_MenuInit();
    UI_PushMenu(ui, Menu::from(s_mods_box));
}
