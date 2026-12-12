//! ui_preferences.c: the game options menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use std::borrow::Cow;
use super::*;

const ART_FRAMEL: &CStr = c"menu/art/frame2_l";
const ART_FRAMER: &CStr = c"menu/art/frame1_r";
const ART_BACK0: &CStr = c"menu/art/back_0";
const ART_BACK1: &CStr = c"menu/art/back_1";

const PREFERENCES_X_POS: c_int = 360;

const ID_CROSSHAIR: c_int = 127;
const ID_SIMPLEITEMS: c_int = 128;
const ID_HIGHQUALITYSKY: c_int = 129;
const ID_EJECTINGBRASS: c_int = 130;
const ID_WALLMARKS: c_int = 131;
const ID_DYNAMICLIGHTS: c_int = 132;
const ID_IDENTIFYTARGET: c_int = 133;
const ID_SYNCEVERYFRAME: c_int = 134;
const ID_FORCEMODEL: c_int = 135;
const ID_DRAWTEAMOVERLAY: c_int = 136;
const ID_ALLOWDOWNLOAD: c_int = 137;
const ID_BACK: c_int = 138;

const NUM_CROSSHAIRS: c_int = 10;

#[derive(Copy, Clone)]
pub struct preferences_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,

    crosshair: menulist_s,
    simpleitems: menuradiobutton_s,
    brass: menuradiobutton_s,
    wallmarks: menuradiobutton_s,
    dynamiclights: menuradiobutton_s,
    identifytarget: menuradiobutton_s,
    highqualitysky: menuradiobutton_s,
    synceveryframe: menuradiobutton_s,
    forcemodel: menuradiobutton_s,
    drawteamoverlay: menulist_s,
    allowdownload: menuradiobutton_s,
    back: menubitmap_s,

    crosshairShader: [qhandle_t; NUM_CROSSHAIRS as usize],
}
q3zero::zeroable!(preferences_t);
menu_items! { preferences_t { banner: Text, framel: Bitmap, framer: Bitmap, crosshair: List, simpleitems: RadioButton, brass: RadioButton, wallmarks: RadioButton, dynamiclights: RadioButton, identifytarget: RadioButton, highqualitysky: RadioButton, synceveryframe: RadioButton, forcemodel: RadioButton, drawteamoverlay: List, allowdownload: RadioButton, back: Bitmap } }

static teamoverlay_names: &[&CStr] = &[c"off", c"upper right", c"lower right", c"lower left"];

fn Preferences_SetMenuItems(p: &mut preferences_t) {
    let on = |name: &CStr| (trap_Cvar_VariableValue(name) != 0.0) as c_int;
    p.crosshair.curvalue = c_ftoi(trap_Cvar_VariableValue(c"cg_drawCrosshair")) % NUM_CROSSHAIRS;
    p.simpleitems.curvalue = on(c"cg_simpleItems");
    p.brass.curvalue = on(c"cg_brassTime");
    p.wallmarks.curvalue = on(c"cg_marks");
    p.identifytarget.curvalue = on(c"cg_drawCrosshairNames");
    p.dynamiclights.curvalue = on(c"r_dynamiclight");
    p.highqualitysky.curvalue = (trap_Cvar_VariableValue(c"r_fastsky") == 0.0) as c_int;
    p.synceveryframe.curvalue = on(c"r_finish");
    p.forcemodel.curvalue = on(c"cg_forcemodel");
    p.drawteamoverlay.curvalue = c_ftoi(Com_Clamp(0.0, 3.0, trap_Cvar_VariableValue(c"cg_drawTeamOverlay")));
    p.allowdownload.curvalue = on(c"cl_allowDownload");
}

fn Preferences_Event(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, notification: c_int) {
    let p = m.state::<preferences_t>();
    if notification != QM_ACTIVATED {
        return;
    }

    match p.item(id).common().id {
        ID_CROSSHAIR => {
            p.crosshair.curvalue += 1;
            if p.crosshair.curvalue == NUM_CROSSHAIRS {
                p.crosshair.curvalue = 0;
            }
            trap_Cvar_SetValue(c"cg_drawCrosshair", p.crosshair.curvalue as f32);
        }

        ID_SIMPLEITEMS => trap_Cvar_SetValue(c"cg_simpleItems", p.simpleitems.curvalue as f32),

        ID_HIGHQUALITYSKY => trap_Cvar_SetValue(c"r_fastsky", (p.highqualitysky.curvalue == 0) as c_int as f32),

        ID_EJECTINGBRASS => {
            if p.brass.curvalue != 0 {
                trap_Cvar_Reset(c"cg_brassTime");
            } else {
                trap_Cvar_SetValue(c"cg_brassTime", 0.0);
            }
        }

        ID_WALLMARKS => trap_Cvar_SetValue(c"cg_marks", p.wallmarks.curvalue as f32),

        ID_DYNAMICLIGHTS => trap_Cvar_SetValue(c"r_dynamiclight", p.dynamiclights.curvalue as f32),

        ID_IDENTIFYTARGET => trap_Cvar_SetValue(c"cg_drawCrosshairNames", p.identifytarget.curvalue as f32),

        ID_SYNCEVERYFRAME => trap_Cvar_SetValue(c"r_finish", p.synceveryframe.curvalue as f32),

        ID_FORCEMODEL => trap_Cvar_SetValue(c"cg_forcemodel", p.forcemodel.curvalue as f32),

        ID_DRAWTEAMOVERLAY => trap_Cvar_SetValue(c"cg_drawTeamOverlay", p.drawteamoverlay.curvalue as f32),

        ID_ALLOWDOWNLOAD => {
            trap_Cvar_SetValue(c"cl_allowDownload", p.allowdownload.curvalue as f32);
            trap_Cvar_SetValue(c"sv_allowDownload", p.allowdownload.curvalue as f32);
        }

        ID_BACK => UI_PopMenu(ui),
        _ => {}
    }
}

/*
=================
Crosshair_Draw
=================
*/
fn Crosshair_Draw(ui: &mut Ui, m: &mut dyn MenuItems, self_: ItemId) {
    let s: menulist_s;
    let color: &vec4_t;
    let x: c_int;
    let y: c_int;
    let mut style: c_int;
    let focus: bool;

    s = *m.item(self_).list();
    x = s.generic.x;
    y = s.generic.y;

    style = UI_SMALLFONT;
    focus = m.frame().cursor == s.generic.menuPosition;

    if s.generic.flags & QMF_GRAYED != 0 {
        color = &text_color_disabled;
    } else if focus {
        color = &text_color_highlight;
        style |= UI_PULSE;
    } else if s.generic.flags & QMF_BLINK != 0 {
        color = &text_color_highlight;
        style |= UI_BLINK;
    } else {
        color = &text_color_normal;
    }

    if focus {
        // draw cursor
        UI_FillRect(
            ui,
            s.generic.left as f32,
            s.generic.top as f32,
            (s.generic.right - s.generic.left + 1) as f32,
            (s.generic.bottom - s.generic.top + 1) as f32,
            &listbar_color,
        );
        UI_DrawChar(ui, x, y, 13, UI_CENTER | UI_BLINK | UI_SMALLFONT, color);
    }

    UI_DrawString(ui, x - SMALLCHAR_WIDTH, y, &m.str(s.generic.name).unwrap_or(Cow::Borrowed(c"")), style | UI_RIGHT, color);
    if s.curvalue == 0 {
        return;
    }
    // unchecked in the C: cg_drawCrosshair can be negative (a negative index here is shader 0)
    UI_DrawHandlePic(
        ui,
        (x + SMALLCHAR_WIDTH) as f32,
        (y - 4) as f32,
        24.0,
        24.0,
        m.state::<preferences_t>().crosshairShader.get(s.curvalue as usize).copied().unwrap_or(0),
    );
}

/// One of the radio buttons.
fn Preferences_Radio(r: &mut menuradiobutton_s, name: &'static CStr, id: c_int, y: c_int) {
    r.generic.type_ = MTYPE_RADIOBUTTON;
    r.generic.name = ItemStr::Static(name);
    r.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    r.generic.callback = Some(Preferences_Event);
    r.generic.id = id;
    r.generic.x = PREFERENCES_X_POS;
    r.generic.y = y;
}

fn Preferences_MenuInit() -> Box<preferences_t> {
    let mut y: c_int;

    let mut s_preferences: Box<preferences_t> = Box::new(q3zero::zeroed());

    let m = &mut *s_preferences;

    Preferences_Cache(m);
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = ItemStr::Static(c"GAME OPTIONS");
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

    y = 144;
    m.crosshair.generic.type_ = MTYPE_TEXT;
    m.crosshair.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT | QMF_NODEFAULTINIT | QMF_OWNERDRAW;
    m.crosshair.generic.x = PREFERENCES_X_POS;
    m.crosshair.generic.y = y;
    m.crosshair.generic.name = ItemStr::Static(c"Crosshair:");
    m.crosshair.generic.callback = Some(Preferences_Event);
    m.crosshair.generic.ownerdraw = Some(Crosshair_Draw);
    m.crosshair.generic.id = ID_CROSSHAIR;
    m.crosshair.generic.top = y - 4;
    m.crosshair.generic.bottom = y + 20;
    m.crosshair.generic.left = PREFERENCES_X_POS - ((c"Crosshair:".count_bytes() as c_int + 1) * SMALLCHAR_WIDTH);
    m.crosshair.generic.right = PREFERENCES_X_POS + 48;

    y += BIGCHAR_HEIGHT + 2 + 4;
    Preferences_Radio(&mut m.simpleitems, c"Simple Items:", ID_SIMPLEITEMS, y);

    y += BIGCHAR_HEIGHT;
    Preferences_Radio(&mut m.wallmarks, c"Marks on Walls:", ID_WALLMARKS, y);

    y += BIGCHAR_HEIGHT + 2;
    Preferences_Radio(&mut m.brass, c"Ejecting Brass:", ID_EJECTINGBRASS, y);

    y += BIGCHAR_HEIGHT + 2;
    Preferences_Radio(&mut m.dynamiclights, c"Dynamic Lights:", ID_DYNAMICLIGHTS, y);

    y += BIGCHAR_HEIGHT + 2;
    Preferences_Radio(&mut m.identifytarget, c"Identify Target:", ID_IDENTIFYTARGET, y);

    y += BIGCHAR_HEIGHT + 2;
    Preferences_Radio(&mut m.highqualitysky, c"High Quality Sky:", ID_HIGHQUALITYSKY, y);

    y += BIGCHAR_HEIGHT + 2;
    Preferences_Radio(&mut m.synceveryframe, c"Sync Every Frame:", ID_SYNCEVERYFRAME, y);

    y += BIGCHAR_HEIGHT + 2;
    Preferences_Radio(&mut m.forcemodel, c"Force Player Models:", ID_FORCEMODEL, y);

    y += BIGCHAR_HEIGHT + 2;
    m.drawteamoverlay.generic.type_ = MTYPE_SPINCONTROL;
    m.drawteamoverlay.generic.name = ItemStr::Static(c"Draw Team Overlay:");
    m.drawteamoverlay.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.drawteamoverlay.generic.callback = Some(Preferences_Event);
    m.drawteamoverlay.generic.id = ID_DRAWTEAMOVERLAY;
    m.drawteamoverlay.generic.x = PREFERENCES_X_POS;
    m.drawteamoverlay.generic.y = y;
    m.drawteamoverlay.itemnames = ItemNames::Static(teamoverlay_names);

    y += BIGCHAR_HEIGHT + 2;
    Preferences_Radio(&mut m.allowdownload, c"Automatic Downloading:", ID_ALLOWDOWNLOAD, y);

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ItemStr::Static(ART_BACK0);
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.callback = Some(Preferences_Event);
    m.back.generic.id = ID_BACK;
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = Some(ART_BACK1);

    Menu_AddItem(m, preferences_t::banner);
    Menu_AddItem(m, preferences_t::framel);
    Menu_AddItem(m, preferences_t::framer);
    Menu_AddItem(m, preferences_t::crosshair);
    Menu_AddItem(m, preferences_t::simpleitems);
    Menu_AddItem(m, preferences_t::wallmarks);
    Menu_AddItem(m, preferences_t::brass);
    Menu_AddItem(m, preferences_t::dynamiclights);
    Menu_AddItem(m, preferences_t::identifytarget);
    Menu_AddItem(m, preferences_t::highqualitysky);
    Menu_AddItem(m, preferences_t::synceveryframe);
    Menu_AddItem(m, preferences_t::forcemodel);
    Menu_AddItem(m, preferences_t::drawteamoverlay);
    Menu_AddItem(m, preferences_t::allowdownload);
    Menu_AddItem(m, preferences_t::back);

    Preferences_SetMenuItems(m);

    s_preferences
}

/*
===============
Preferences_Cache
===============
*/
pub fn Preferences_Cache(s_preferences: &mut preferences_t) {
    trap_R_RegisterShaderNoMip(ART_FRAMEL);
    trap_R_RegisterShaderNoMip(ART_FRAMER);
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
    for n in 0..NUM_CROSSHAIRS {
        s_preferences.crosshairShader[n as usize] =
            trap_R_RegisterShaderNoMip(&va!(c"gfx/2d/crosshair%c", b'a' as c_int + n));
    }
}

/*
===============
UI_PreferencesMenu
===============
*/
pub fn UI_PreferencesMenu(ui: &mut Ui) {
    let s_preferences = Preferences_MenuInit();
    UI_PushMenu(ui, Menu::from(s_preferences));
}
