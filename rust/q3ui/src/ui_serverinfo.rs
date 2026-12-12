//! ui_serverinfo.c: the server info menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const SERVERINFO_FRAMEL: &CStr = c"menu/art/frame2_l";
const SERVERINFO_FRAMER: &CStr = c"menu/art/frame1_r";
const SERVERINFO_BACK0: &CStr = c"menu/art/back_0";
const SERVERINFO_BACK1: &CStr = c"menu/art/back_1";

static serverinfo_artlist: [&CStr; 4] = [SERVERINFO_FRAMEL, SERVERINFO_FRAMER, SERVERINFO_BACK0, SERVERINFO_BACK1];

const ID_ADD: c_int = 100;
const ID_BACK: c_int = 101;

#[derive(Copy, Clone)]
pub struct serverinfo_t {
    pub menu: menuframework_s,
    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,
    back: menubitmap_s,
    add: menutext_s,
    info: [c_char; MAX_INFO_STRING as usize],
    numlines: c_int,
}
q3zero::zeroable!(serverinfo_t);
menu_items! { serverinfo_t { banner: Text, framel: Bitmap, framer: Bitmap, back: Bitmap, add: Text } }

/*
=================
Favorites_Add

Add current server to favorites
=================
*/
pub fn Favorites_Add() {
    let mut adrstr = [0 as c_char; 128];
    let mut serverbuff = [0 as c_char; 128];
    let mut best: c_int;

    trap_Cvar_VariableStringBuffer(c"cl_currentServerAddress", &mut serverbuff);
    if serverbuff[0] == 0 {
        return;
    }

    best = 0;
    for i in 0..MAX_FAVORITESERVERS {
        trap_Cvar_VariableStringBuffer(&va!(c"server%d", i + 1), &mut adrstr);
        if Q_stricmp(&cstr(&serverbuff), &cstr(&adrstr)) == 0 {
            // already in list
            return;
        }

        // use first empty or non-numeric available slot
        if (adrstr[0] < b'0' as c_char || adrstr[0] > b'9' as c_char) && best == 0 {
            best = i + 1;
        }
    }

    if best != 0 {
        trap_Cvar_Set(&va!(c"server%d", best), &cstr(&serverbuff));
    }
}

/*
=================
ServerInfo_Event
=================
*/
fn ServerInfo_Event(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    match m.common(id).id {
        ID_ADD => {
            if event != QM_ACTIVATED {
                return;
            }

            Favorites_Add();
            UI_PopMenu(ui);
        }

        ID_BACK => {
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
ServerInfo_MenuDraw
=================
*/
fn ServerInfo_MenuDraw(ui: &mut Ui, m: &mut dyn MenuItems) {
    let s_serverinfo = m.state::<serverinfo_t>();
    let mut s: &CStr;
    let mut key = [0 as c_char; MAX_INFO_KEY as usize];
    let mut y: c_int;

    y = SCREEN_HEIGHT / 2 - s_serverinfo.numlines * SMALLCHAR_HEIGHT / 2 - 20;
    let owned = cstr(&s_serverinfo.info);
    s = &owned;
    loop {
        let (k, value) = Info_NextPair(&mut s);
        if k.as_bytes().is_empty() {
            break;
        }
        Q_strncpyz(&mut key, &k);

        Q_strcat(&mut key, c":");

        UI_DrawString(
            ui,
            c_dtoi(SCREEN_WIDTH as f64 * 0.50 - 8.0),
            y,
            &cstr(&key),
            UI_RIGHT | UI_SMALLFONT,
            &color_red,
        );
        UI_DrawString(
            ui,
            c_dtoi(SCREEN_WIDTH as f64 * 0.50 + 8.0),
            y,
            &value,
            UI_LEFT | UI_SMALLFONT,
            &text_color_normal,
        );

        y += SMALLCHAR_HEIGHT;
    }

    Menu_Draw(ui, m);
}

/*
=================
ServerInfo_MenuKey
=================
*/
fn ServerInfo_MenuKey(ui: &mut Ui, m: &mut dyn MenuItems, key: c_int) -> sfxHandle_t {
    Menu_DefaultKey(ui, m, key)
}

/*
=================
ServerInfo_Cache
=================
*/
pub fn ServerInfo_Cache(_ui: &mut Ui) {
    // touch all our pics
    for art in &serverinfo_artlist {
        trap_R_RegisterShaderNoMip(art);
    }
}

/*
=================
UI_ServerInfoMenu
=================
*/
pub fn UI_ServerInfoMenu(ui: &mut Ui) {
    let mut s: &CStr;

    // zero set all our globals
    let mut s_serverinfo: Box<serverinfo_t> = Box::new(q3zero::zeroed());

    ServerInfo_Cache(ui);

    let m = &mut *s_serverinfo;
    m.menu.draw = Some(ServerInfo_MenuDraw);
    m.menu.key = Some(ServerInfo_MenuKey);
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = ItemStr::Static(c"SERVER INFO");
    m.banner.color = Some(&color_white);
    m.banner.style = UI_CENTER;

    m.framel.generic.type_ = MTYPE_BITMAP;
    m.framel.generic.name = ItemStr::Static(SERVERINFO_FRAMEL);
    m.framel.generic.flags = QMF_INACTIVE;
    m.framel.generic.x = 0;
    m.framel.generic.y = 78;
    m.framel.width = 256;
    m.framel.height = 329;

    m.framer.generic.type_ = MTYPE_BITMAP;
    m.framer.generic.name = ItemStr::Static(SERVERINFO_FRAMER);
    m.framer.generic.flags = QMF_INACTIVE;
    m.framer.generic.x = 376;
    m.framer.generic.y = 76;
    m.framer.width = 256;
    m.framer.height = 334;

    m.add.generic.type_ = MTYPE_PTEXT;
    m.add.generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    m.add.generic.callback = Some(ServerInfo_Event);
    m.add.generic.id = ID_ADD;
    m.add.generic.x = 320;
    m.add.generic.y = 371;
    m.add.string = ItemStr::Static(c"ADD TO FAVORITES");
    m.add.style = UI_CENTER | UI_SMALLFONT;
    m.add.color = Some(&color_red);
    if trap_Cvar_VariableValue(c"sv_running") != 0.0 {
        m.add.generic.flags |= QMF_GRAYED;
    }

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ItemStr::Static(SERVERINFO_BACK0);
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.callback = Some(ServerInfo_Event);
    m.back.generic.id = ID_BACK;
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = Some(SERVERINFO_BACK1);

    trap_GetConfigString(CS_SERVERINFO as c_int, &mut m.info[..MAX_INFO_STRING as usize]);

    m.numlines = 0;
    let owned = cstr(&m.info);
    s = &owned;
    loop {
        let (key, _value) = Info_NextPair(&mut s);
        if key.as_bytes().is_empty() {
            break;
        }
        m.numlines += 1;
    }

    if m.numlines > 16 {
        m.numlines = 16;
    }

    Menu_AddItem(m, serverinfo_t::banner);
    Menu_AddItem(m, serverinfo_t::framel);
    Menu_AddItem(m, serverinfo_t::framer);
    Menu_AddItem(m, serverinfo_t::add);
    Menu_AddItem(m, serverinfo_t::back);

    UI_PushMenu(ui, Menu::from(s_serverinfo));
}
