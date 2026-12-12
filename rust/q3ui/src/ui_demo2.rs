//! ui_demo2.c: the demos menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_BACK0: &CStr = c"menu/art/back_0";
const ART_BACK1: &CStr = c"menu/art/back_1";
const ART_GO0: &CStr = c"menu/art/play_0";
const ART_GO1: &CStr = c"menu/art/play_1";
const ART_FRAMEL: &CStr = c"menu/art/frame2_l";
const ART_FRAMER: &CStr = c"menu/art/frame1_r";
const ART_ARROWS: &CStr = c"menu/art/arrows_horz_0";
const ART_ARROWLEFT: &CStr = c"menu/art/arrows_horz_left";
const ART_ARROWRIGHT: &CStr = c"menu/art/arrows_horz_right";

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
    /// the start of each name in `names`
    demolist: [u16; MAX_DEMOS as usize],
}
q3zero::zeroable!(demos_t);
menu_items! { demos_t { banner: Text, framel: Bitmap, framer: Bitmap, list: List, arrows: Bitmap, left: Bitmap, right: Bitmap, back: Bitmap, go: Bitmap }
    fn name(&self, _a: u16, i: usize) -> CString {
        cstr(&self.names[self.demolist[i] as usize..])
    }
}

/*
===============
Demos_MenuEvent
===============
*/
fn Demos_MenuEvent(ui: &mut Ui, m: &mut dyn MenuItems, ptr: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    match m.common(ptr).id {
        ID_GO => {
            UI_ForceMenuOff(ui);
            let s_demos = m.state::<demos_t>();
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                &va!(c"demo %s\n", s_demos.name(0, s_demos.list.curvalue as usize)),
            );
        }

        ID_BACK => UI_PopMenu(ui),

        ID_LEFT => {
            ScrollList_Key(ui, m, demos_t::list, K_LEFTARROW as c_int);
        }

        ID_RIGHT => {
            ScrollList_Key(ui, m, demos_t::list, K_RIGHTARROW as c_int);
        }
        _ => {}
    }
}

/*
=================
UI_DemosMenu_Key
=================
*/
fn UI_DemosMenu_Key(ui: &mut Ui, m: &mut dyn MenuItems, key: c_int) -> sfxHandle_t {
    Menu_DefaultKey(ui, m, key)
}

/*
===============
Demos_MenuInit
===============
*/
fn Demos_MenuInit() -> Box<demos_t> {
    let mut extension = [0 as c_char; 32];

    let mut s_demos_box: Box<demos_t> = Box::new(q3zero::zeroed());
    let m = &mut *s_demos_box;
    m.menu.key = Some(UI_DemosMenu_Key);

    Demos_Cache();

    m.menu.fullscreen = qtrue;
    m.menu.wrapAround = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = ItemStr::Static(c"DEMOS");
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

    m.arrows.generic.type_ = MTYPE_BITMAP;
    m.arrows.generic.name = ItemStr::Static(ART_ARROWS);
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
    m.left.focuspic = Some(ART_ARROWLEFT);

    m.right.generic.type_ = MTYPE_BITMAP;
    m.right.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_MOUSEONLY;
    m.right.generic.x = 320;
    m.right.generic.y = 400;
    m.right.generic.id = ID_RIGHT;
    m.right.generic.callback = Some(Demos_MenuEvent);
    m.right.width = ARROWS_WIDTH / 2;
    m.right.height = ARROWS_HEIGHT;
    m.right.focuspic = Some(ART_ARROWRIGHT);

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ItemStr::Static(ART_BACK0);
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.id = ID_BACK;
    m.back.generic.callback = Some(Demos_MenuEvent);
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = Some(ART_BACK1);

    m.go.generic.type_ = MTYPE_BITMAP;
    m.go.generic.name = ItemStr::Static(ART_GO0);
    m.go.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.go.generic.id = ID_GO;
    m.go.generic.callback = Some(Demos_MenuEvent);
    m.go.generic.x = 640;
    m.go.generic.y = 480 - 64;
    m.go.width = 128;
    m.go.height = 64;
    m.go.focuspic = Some(ART_GO1);

    m.list.generic.type_ = MTYPE_SCROLLLIST;
    m.list.generic.flags = QMF_PULSEIFFOCUS;
    m.list.generic.callback = Some(Demos_MenuEvent);
    m.list.generic.id = ID_LIST;
    m.list.generic.x = 118;
    m.list.generic.y = 130;
    m.list.width = 16;
    m.list.height = 14;
    com_sprintf!(&mut extension, c"dm_%d", c_ftoi(trap_Cvar_VariableValue(c"protocol")));
    m.list.numitems = trap_FS_GetFileList(c"demos", &cstr(&extension), &mut m.names[..NAMEBUFSIZE as usize]);
    m.list.itemnames = ItemNames::Buf(0);
    m.list.columns = 3;

    if m.list.numitems == 0 {
        Q_strncpyz(&mut m.names, c"No Demos Found.");
        m.list.numitems = 1;

        //degenerate case, not selectable
        m.go.generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
    } else if m.list.numitems > MAX_DEMOS {
        m.list.numitems = MAX_DEMOS;
    }

    let mut demoname: usize = 0;
    for i in 0..m.list.numitems as usize {
        m.demolist[i] = demoname as u16;

        // strip extension
        let len = cstr(&m.names[demoname..]).to_bytes().len();
        // (the C reads before the name when it is shorter than the extension)
        if len >= 4 && Q_stricmp(&cstr(&m.names[demoname + len - 4..]), c".dm3") == 0 {
            m.names[demoname + len - 4] = 0;
        }

        Q_strupr(&mut m.names[demoname..]);

        demoname += len + 1;
    }

    Menu_AddItem(m, demos_t::banner);
    Menu_AddItem(m, demos_t::framel);
    Menu_AddItem(m, demos_t::framer);
    Menu_AddItem(m, demos_t::list);
    Menu_AddItem(m, demos_t::arrows);
    Menu_AddItem(m, demos_t::left);
    Menu_AddItem(m, demos_t::right);
    Menu_AddItem(m, demos_t::back);
    Menu_AddItem(m, demos_t::go);

    s_demos_box
}

/*
=================
Demos_Cache
=================
*/
pub fn Demos_Cache() {
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
    trap_R_RegisterShaderNoMip(ART_GO0);
    trap_R_RegisterShaderNoMip(ART_GO1);
    trap_R_RegisterShaderNoMip(ART_FRAMEL);
    trap_R_RegisterShaderNoMip(ART_FRAMER);
    trap_R_RegisterShaderNoMip(ART_ARROWS);
    trap_R_RegisterShaderNoMip(ART_ARROWLEFT);
    trap_R_RegisterShaderNoMip(ART_ARROWRIGHT);
}

/*
===============
UI_DemosMenu
===============
*/
pub fn UI_DemosMenu(ui: &mut Ui) {
    let s_demos_box = Demos_MenuInit();
    UI_PushMenu(ui, Menu::from(s_demos_box));
}
