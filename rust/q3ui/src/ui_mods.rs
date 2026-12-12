//! ui_mods.c: the mods menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_BACK0: &CStr = c"menu/art/back_0";
const ART_BACK1: &CStr = c"menu/art/back_1";
const ART_FIGHT0: &CStr = c"menu/art/load_0";
const ART_FIGHT1: &CStr = c"menu/art/load_1";
const ART_FRAMEL: &CStr = c"menu/art/frame2_l";
const ART_FRAMER: &CStr = c"menu/art/frame1_r";

const MAX_MODS: c_int = 64;
const NAMEBUFSIZE: c_int = MAX_MODS * 48;
const GAMEBUFSIZE: c_int = MAX_MODS * 16;

const ID_BACK: c_int = 10;
const ID_GO: c_int = 11;
const ID_LIST: c_int = 12;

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

    /// where the next description and fs_game go in their buffers
    descriptionPtr: usize,
    fs_gamePtr: usize,

    /// the offsets of each mod's strings in the buffers (the first mod's, baseq3's, are not in them)
    descriptionList: [usize; MAX_MODS as usize],
    fs_gameList: [usize; MAX_MODS as usize],
}
q3zero::zeroable!(mods_t);
menu_items! { mods_t { banner: Text, framel: Bitmap, framer: Bitmap, list: List, back: Bitmap, go: Bitmap }
    /// the list's names: ItemNames::Buf(0)
    fn name(&self, _a: u16, i: usize) -> CString {
        self.description_of(i)
    }
}

impl mods_t {
    /// mod i's description
    fn description_of(&self, i: usize) -> CString {
        if i == 0 {
            c"Quake III Arena".to_owned()
        } else {
            cstr(&self.description[self.descriptionList[i]..])
        }
    }

    /// mod i's fs_game
    fn fs_game_of(&self, i: usize) -> CString {
        if i == 0 {
            c"".to_owned()
        } else {
            cstr(&self.fs_game[self.fs_gameList[i]..])
        }
    }
}

/*
===============
UI_Mods_MenuEvent
===============
*/
fn UI_Mods_MenuEvent(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    let s_mods = m.state::<mods_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match s_mods.item(id).common().id {
        ID_GO => {
            trap_Cvar_Set(c"fs_game", &s_mods.fs_game_of(s_mods.list.curvalue as usize));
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
fn UI_Mods_ParseInfos(s_mods: &mut mods_t, modDir: &CStr, modDesc: &CStr) {
    // the C does not check: more than MAX_MODS mods run over the lists. Here the surplus are dropped.
    let n = s_mods.list.numitems as usize;
    if n >= MAX_MODS as usize {
        return;
    }
    s_mods.fs_gameList[n] = s_mods.fs_gamePtr;
    Q_strncpyz(&mut s_mods.fs_game[s_mods.fs_gamePtr..s_mods.fs_gamePtr + 16], modDir);

    s_mods.descriptionList[n] = s_mods.descriptionPtr;
    Q_strncpyz(&mut s_mods.description[s_mods.descriptionPtr..s_mods.descriptionPtr + 48], modDesc);

    s_mods.descriptionPtr += cstr(&s_mods.description[s_mods.descriptionPtr..]).count_bytes() + 1;
    s_mods.fs_gamePtr += cstr(&s_mods.fs_game[s_mods.fs_gamePtr..]).count_bytes() + 1;
    s_mods.list.numitems += 1;
}

// (#if 0 bk001204 - unused: UI_Mods_LoadModsFromFile)

/*
===============
UI_Mods_LoadMods
===============
*/
fn UI_Mods_LoadMods(s_mods: &mut mods_t) {
    let numdirs: c_int;
    let mut dirlist = [0 as c_char; 2048];
    let mut dirptr: usize;

    s_mods.list.itemnames = ItemNames::Buf(0);
    s_mods.descriptionPtr = 0;
    s_mods.fs_gamePtr = 0;

    // always start off with baseq3
    s_mods.list.numitems = 1;

    numdirs = trap_FS_GetFileList(c"$modlist", c"", &mut dirlist);
    dirptr = 0;
    for _ in 0..numdirs {
        let dir = cstr(dirlist.get(dirptr..).unwrap_or(&[]));
        let dirlen = dir.count_bytes() + 1;
        let desc = cstr(dirlist.get(dirptr + dirlen..).unwrap_or(&[]));
        UI_Mods_ParseInfos(s_mods, &dir, &desc);
        dirptr += dirlen + desc.count_bytes() + 1;
    }

    trap_Print(&va!(c"%i mods parsed\n", s_mods.list.numitems));
    if s_mods.list.numitems > MAX_MODS {
        s_mods.list.numitems = MAX_MODS;
    }
}

/*
===============
UI_Mods_MenuInit
===============
*/
fn UI_Mods_MenuInit(ui: &mut Ui) -> Box<mods_t> {
    UI_ModsMenu_Cache(ui);

    let mut s_mods: Box<mods_t> = Box::new(q3zero::zeroed());
    let m = &mut *s_mods;
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = ItemStr::Static(c"MODS");
    m.banner.color = Some(&color_white);
    m.banner.style = UI_CENTER;

    m.framel.generic.type_ = MTYPE_BITMAP;
    m.framel.generic.name = ItemStr::Static(ART_FRAMEL);
    m.framel.generic.flags = QMF_INACTIVE;
    m.framel.generic.x = 0;
    m.framel.generic.y = 78;
    m.framel.width = 256;
    m.framel.height = 329;

    m.framer.generic.type_ = MTYPE_BITMAP;
    m.framer.generic.name = ItemStr::Static(ART_FRAMER);
    m.framer.generic.flags = QMF_INACTIVE;
    m.framer.generic.x = 376;
    m.framer.generic.y = 76;
    m.framer.width = 256;
    m.framer.height = 334;

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ItemStr::Static(ART_BACK0);
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.id = ID_BACK;
    m.back.generic.callback = Some(UI_Mods_MenuEvent);
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = Some(ART_BACK1);

    m.go.generic.type_ = MTYPE_BITMAP;
    m.go.generic.name = ItemStr::Static(ART_FIGHT0);
    m.go.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.go.generic.id = ID_GO;
    m.go.generic.callback = Some(UI_Mods_MenuEvent);
    m.go.generic.x = 640;
    m.go.generic.y = 480 - 64;
    m.go.width = 128;
    m.go.height = 64;
    m.go.focuspic = Some(ART_FIGHT1);

    // scan for mods
    m.list.generic.type_ = MTYPE_SCROLLLIST;
    m.list.generic.flags = QMF_PULSEIFFOCUS | QMF_CENTER_JUSTIFY;
    m.list.generic.callback = Some(UI_Mods_MenuEvent);
    m.list.generic.id = ID_LIST;
    m.list.generic.x = 320;
    m.list.generic.y = 130;
    m.list.width = 48;
    m.list.height = 14;

    UI_Mods_LoadMods(m);

    Menu_AddItem(m, mods_t::banner);
    Menu_AddItem(m, mods_t::framel);
    Menu_AddItem(m, mods_t::framer);
    Menu_AddItem(m, mods_t::list);
    Menu_AddItem(m, mods_t::back);
    Menu_AddItem(m, mods_t::go);

    s_mods
}

/*
=================
UI_Mods_Cache
=================
*/
pub fn UI_ModsMenu_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
    trap_R_RegisterShaderNoMip(ART_FIGHT0);
    trap_R_RegisterShaderNoMip(ART_FIGHT1);
    trap_R_RegisterShaderNoMip(ART_FRAMEL);
    trap_R_RegisterShaderNoMip(ART_FRAMER);
}

/*
===============
UI_ModsMenu
===============
*/
pub fn UI_ModsMenu(ui: &mut Ui) {
    let s_mods = UI_Mods_MenuInit(ui);
    UI_PushMenu(ui, Menu::from(s_mods));
}
