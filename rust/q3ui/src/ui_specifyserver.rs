//! ui_specifyserver.c: the specify server menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*********************************************************************************
    SPECIFY SERVER
*********************************************************************************/

const SPECIFYSERVER_FRAMEL: &CStr = c"menu/art/frame2_l";
const SPECIFYSERVER_FRAMER: &CStr = c"menu/art/frame1_r";
const SPECIFYSERVER_BACK0: &CStr = c"menu/art/back_0";
const SPECIFYSERVER_BACK1: &CStr = c"menu/art/back_1";
const SPECIFYSERVER_FIGHT0: &CStr = c"menu/art/fight_0";
const SPECIFYSERVER_FIGHT1: &CStr = c"menu/art/fight_1";

const ID_SPECIFYSERVERBACK: c_int = 102;
const ID_SPECIFYSERVERGO: c_int = 103;

static specifyserver_artlist: [&CStr; 6] = [
    SPECIFYSERVER_FRAMEL,
    SPECIFYSERVER_FRAMER,
    SPECIFYSERVER_BACK0,
    SPECIFYSERVER_BACK1,
    SPECIFYSERVER_FIGHT0,
    SPECIFYSERVER_FIGHT1,
];

#[derive(Copy, Clone)]
pub struct specifyserver_t {
    pub menu: menuframework_s,
    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,
    domain: menufield_s,
    port: menufield_s,
    go: menubitmap_s,
    back: menubitmap_s,
}
q3zero::zeroable!(specifyserver_t);
menu_items! { specifyserver_t { banner: Text, framel: Bitmap, framer: Bitmap, domain: Field, port: Field, go: Bitmap, back: Bitmap } }

/*
=================
SpecifyServer_Event
=================
*/
fn SpecifyServer_Event(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    let s_specifyserver = m.state::<specifyserver_t>();
    let mut buff = [0 as c_char; 256];

    match s_specifyserver.item(id).common().id {
        ID_SPECIFYSERVERGO => {
            if event != QM_ACTIVATED {
                return;
            }

            if s_specifyserver.domain.field.buffer[0] != 0 {
                Q_strncpyz(&mut buff, &cstr(&s_specifyserver.domain.field.buffer));
                if s_specifyserver.port.field.buffer[0] != 0 {
                    let l = cstr(&buff).count_bytes();
                    com_sprintf!(&mut buff[l..l + 128], c":%s", s_specifyserver.port.field.buffer);
                }
                trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &va!(c"connect %s\n", buff));
            }
        }

        ID_SPECIFYSERVERBACK => {
            if event != QM_ACTIVATED {
                return;
            }

            UI_PopMenu(ui);
        }
        _ => {}
    }
}

/*
=================
SpecifyServer_MenuInit
=================
*/
pub fn SpecifyServer_MenuInit(ui: &mut Ui) -> Box<specifyserver_t> {
    // zero set all our globals
    let mut s_specifyserver: Box<specifyserver_t> = Box::new(q3zero::zeroed());

    SpecifyServer_Cache(ui);

    let m = &mut *s_specifyserver;
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = ItemStr::Static(c"SPECIFY SERVER");
    m.banner.color = Some(&color_white);
    m.banner.style = UI_CENTER;

    m.framel.generic.type_ = MTYPE_BITMAP;
    m.framel.generic.name = ItemStr::Static(SPECIFYSERVER_FRAMEL);
    m.framel.generic.flags = QMF_INACTIVE;
    m.framel.generic.x = 0;
    m.framel.generic.y = 78;
    m.framel.width = 256;
    m.framel.height = 329;

    m.framer.generic.type_ = MTYPE_BITMAP;
    m.framer.generic.name = ItemStr::Static(SPECIFYSERVER_FRAMER);
    m.framer.generic.flags = QMF_INACTIVE;
    m.framer.generic.x = 376;
    m.framer.generic.y = 76;
    m.framer.width = 256;
    m.framer.height = 334;

    m.domain.generic.type_ = MTYPE_FIELD;
    m.domain.generic.name = ItemStr::Static(c"Address:");
    m.domain.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.domain.generic.x = 206;
    m.domain.generic.y = 220;
    m.domain.field.widthInChars = 38;
    m.domain.field.maxchars = 80;

    m.port.generic.type_ = MTYPE_FIELD;
    m.port.generic.name = ItemStr::Static(c"Port:");
    m.port.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT | QMF_NUMBERSONLY;
    m.port.generic.x = 206;
    m.port.generic.y = 250;
    m.port.field.widthInChars = 6;
    m.port.field.maxchars = 5;

    m.go.generic.type_ = MTYPE_BITMAP;
    m.go.generic.name = ItemStr::Static(SPECIFYSERVER_FIGHT0);
    m.go.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.go.generic.callback = Some(SpecifyServer_Event);
    m.go.generic.id = ID_SPECIFYSERVERGO;
    m.go.generic.x = 640;
    m.go.generic.y = 480 - 64;
    m.go.width = 128;
    m.go.height = 64;
    m.go.focuspic = Some(SPECIFYSERVER_FIGHT1);

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ItemStr::Static(SPECIFYSERVER_BACK0);
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.callback = Some(SpecifyServer_Event);
    m.back.generic.id = ID_SPECIFYSERVERBACK;
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = Some(SPECIFYSERVER_BACK1);

    Menu_AddItem(m, specifyserver_t::banner);
    Menu_AddItem(m, specifyserver_t::framel);
    Menu_AddItem(m, specifyserver_t::framer);
    Menu_AddItem(m, specifyserver_t::domain);
    Menu_AddItem(m, specifyserver_t::port);
    Menu_AddItem(m, specifyserver_t::go);
    Menu_AddItem(m, specifyserver_t::back);

    com_sprintf!(&mut m.port.field.buffer[..6], c"%i", 27960);

    s_specifyserver
}

/*
=================
SpecifyServer_Cache
=================
*/
pub fn SpecifyServer_Cache(_ui: &mut Ui) {
    // touch all our pics
    for art in &specifyserver_artlist {
        trap_R_RegisterShaderNoMip(art);
    }
}

/*
=================
UI_SpecifyServerMenu
=================
*/
pub fn UI_SpecifyServerMenu(ui: &mut Ui) {
    let s_specifyserver = SpecifyServer_MenuInit(ui);
    UI_PushMenu(ui, Menu::from(s_specifyserver));
}
