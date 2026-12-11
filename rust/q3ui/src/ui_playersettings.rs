//! ui_playersettings.c: the player settings menu (name, handicap, effects
//! color, the model on show).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const ART_FRAMER: *const c_char = c!("menu/art/frame1_r");
const ART_MODEL0: *const c_char = c!("menu/art/model_0");
const ART_MODEL1: *const c_char = c!("menu/art/model_1");
const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_FX_BASE: *const c_char = c!("menu/art/fx_base");
const ART_FX_BLUE: *const c_char = c!("menu/art/fx_blue");
const ART_FX_CYAN: *const c_char = c!("menu/art/fx_cyan");
const ART_FX_GREEN: *const c_char = c!("menu/art/fx_grn");
const ART_FX_RED: *const c_char = c!("menu/art/fx_red");
const ART_FX_TEAL: *const c_char = c!("menu/art/fx_teal");
const ART_FX_WHITE: *const c_char = c!("menu/art/fx_white");
const ART_FX_YELLOW: *const c_char = c!("menu/art/fx_yel");

const ID_HANDICAP: c_int = 11;
const ID_EFFECTS: c_int = 12;
const ID_BACK: c_int = 13;
const ID_MODEL: c_int = 14;

const MAX_NAMELENGTH: c_int = 20;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct playersettings_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,
    player: menubitmap_s,

    name: menufield_s,
    handicap: menulist_s,
    effects: menulist_s,

    back: menubitmap_s,
    model: menubitmap_s,
    item_null: menubitmap_s,

    fxBasePic: qhandle_t,
    fxPic: [qhandle_t; 7],
    playerinfo: playerInfo_t,
    current_fx: c_int,
    playerModel: [c_char; MAX_QPATH as usize],
}

#[used]
static gamecodetoui: [c_int; 7] = [4, 2, 3, 0, 5, 1, 6];
#[used]
static uitogamecode: [c_int; 7] = [4, 6, 2, 3, 1, 5, 7];

#[used]
static handicap_items: Table<[*const c_char; 21]> = Table([
    c!("None"),
    c!("95"),
    c!("90"),
    c!("85"),
    c!("80"),
    c!("75"),
    c!("70"),
    c!("65"),
    c!("60"),
    c!("55"),
    c!("50"),
    c!("45"),
    c!("40"),
    c!("35"),
    c!("30"),
    c!("25"),
    c!("20"),
    c!("15"),
    c!("10"),
    c!("5"),
    null(),
]);

/*
=================
PlayerSettings_DrawName
=================
*/
unsafe fn PlayerSettings_DrawName(ui: &mut Ui, self_: *mut c_void) {
    let mut name = [0 as c_char; 32];

    let f = &mut *(self_ as *mut menufield_s);
    let mut basex = f.generic.x;
    let mut y = f.generic.y;
    let focus = (*f.generic.parent).cursor == f.generic.menuPosition;

    let mut style = UI_LEFT | UI_SMALLFONT;
    let mut color: *mut f32 = text_color_normal.as_ptr().cast_mut();
    if focus {
        style |= UI_PULSE;
        color = text_color_highlight.as_ptr().cast_mut();
    }

    UI_DrawProportionalString(ui, basex, y, c!("Name"), style, color);

    // draw the actual name
    basex += 64;
    y += PROP_HEIGHT;
    let mut txt: *const c_char = f.field.buffer.as_ptr();
    color = g_color_table[ColorIndex(COLOR_WHITE as c_int) as usize].as_ptr().cast_mut();
    let mut x = basex;
    loop {
        let c = *txt;
        if c == 0 {
            break;
        }
        if !focus && Q_IsColorString(txt) {
            let mut n = ColorIndex(*txt.add(1) as c_int);
            if n == 0 {
                n = 7;
            }
            color = g_color_table[n as usize].as_ptr().cast_mut();
            txt = txt.add(2);
            continue;
        }
        UI_DrawChar(ui, x, y, c as c_int, style, color);
        txt = txt.add(1);
        x += SMALLCHAR_WIDTH;
    }

    // draw cursor if we have focus
    if focus {
        let c: c_char = if trap_Key_GetOverstrikeMode() { 11 } else { 10 };

        style &= !UI_PULSE;
        style |= UI_BLINK;

        UI_DrawChar(
            ui,
            basex + f.field.cursor * SMALLCHAR_WIDTH,
            y,
            c as c_int,
            style,
            color_white.as_ptr().cast_mut(),
        );
    }

    // draw at bottom also using proportional font
    Q_strncpyz(name.as_mut_ptr(), f.field.buffer.as_ptr(), name.len() as c_int);
    Q_CleanStr(name.as_mut_ptr());
    UI_DrawProportionalString(
        ui,
        320,
        440,
        name.as_ptr(),
        UI_CENTER | UI_BIGFONT,
        text_color_normal.as_ptr().cast_mut(),
    );
}

/*
=================
PlayerSettings_DrawHandicap
=================
*/
unsafe fn PlayerSettings_DrawHandicap(ui: &mut Ui, self_: *mut c_void) {
    let item = &mut *(self_ as *mut menulist_s);
    let focus = (*item.generic.parent).cursor == item.generic.menuPosition;

    let mut style = UI_LEFT | UI_SMALLFONT;
    let mut color: *mut f32 = text_color_normal.as_ptr().cast_mut();
    if focus {
        style |= UI_PULSE;
        color = text_color_highlight.as_ptr().cast_mut();
    }

    UI_DrawProportionalString(ui, item.generic.x, item.generic.y, c!("Handicap"), style, color);
    UI_DrawProportionalString(
        ui,
        item.generic.x + 64,
        item.generic.y + PROP_HEIGHT,
        *handicap_items.as_ptr().offset(item.curvalue as isize),
        style,
        color,
    );
}

/*
=================
PlayerSettings_DrawEffects
=================
*/
unsafe fn PlayerSettings_DrawEffects(ui: &mut Ui, self_: *mut c_void) {
    let s_playersettings: *mut playersettings_t = ui.menu::<playersettings_t>();
    let item = &mut *(self_ as *mut menulist_s);
    let focus = (*item.generic.parent).cursor == item.generic.menuPosition;

    let mut style = UI_LEFT | UI_SMALLFONT;
    let mut color: *mut f32 = text_color_normal.as_ptr().cast_mut();
    if focus {
        style |= UI_PULSE;
        color = text_color_highlight.as_ptr().cast_mut();
    }

    UI_DrawProportionalString(ui, item.generic.x, item.generic.y, c!("Effects"), style, color);

    UI_DrawHandlePic(
        ui,
        (item.generic.x + 64) as f32,
        (item.generic.y + PROP_HEIGHT + 8) as f32,
        128.0,
        8.0,
        (*s_playersettings).fxBasePic,
    );
    UI_DrawHandlePic(
        ui,
        item.generic.x.wrapping_add(64).wrapping_add(item.curvalue.wrapping_mul(16)).wrapping_add(8) as f32,
        (item.generic.y + PROP_HEIGHT + 6) as f32,
        16.0,
        12.0,
        *(*s_playersettings).fxPic.as_ptr().offset(item.curvalue as isize),
    );
}

/*
=================
PlayerSettings_DrawPlayer
=================
*/
unsafe fn PlayerSettings_DrawPlayer(ui: &mut Ui, self_: *mut c_void) {
    let s_playersettings: *mut playersettings_t = ui.menu::<playersettings_t>();
    let mut viewangles: vec3_t = [0.0; 3];
    let mut buf = [0 as c_char; MAX_QPATH as usize];
    let s = &mut *addr_of_mut!((*s_playersettings));

    trap_Cvar_VariableStringBuffer(c"model", &mut buf);
    if strcmp(buf.as_ptr(), s.playerModel.as_ptr()) != 0 {
        UI_PlayerInfo_SetModel(&mut s.playerinfo, buf.as_ptr());
        strcpy(s.playerModel.as_mut_ptr(), buf.as_ptr());

        viewangles[YAW] = (180 - 30) as f32;
        viewangles[PITCH] = 0.0;
        viewangles[ROLL] = 0.0;
        UI_PlayerInfo_SetInfo(
            ui,
            &mut s.playerinfo,
            LEGS_IDLE as c_int,
            TORSO_STAND as c_int,
            viewangles.as_mut_ptr(),
            vec3_origin.as_ptr().cast_mut(),
            WP_MACHINEGUN,
            qfalse,
        );
    }

    let b = &mut *(self_ as *mut menubitmap_s);
    UI_DrawPlayer(
        ui,
        b.generic.x as f32,
        b.generic.y as f32,
        b.width as f32,
        b.height as f32,
        &mut s.playerinfo,
        ui.uis.realtime / 2,
    );
}

/*
=================
PlayerSettings_SaveChanges
=================
*/
unsafe fn PlayerSettings_SaveChanges(s_playersettings: *mut playersettings_t) {
    let s = &mut *addr_of_mut!((*s_playersettings));

    // name
    trap_Cvar_Set(c"name", cstr(&s.name.field.buffer));

    // handicap
    trap_Cvar_SetValue(c"handicap", 100i32.wrapping_sub(s.handicap.curvalue.wrapping_mul(5)) as f32);

    // effects color
    trap_Cvar_SetValue(c"color1", *uitogamecode.as_ptr().offset(s.effects.curvalue as isize) as f32);
}

/*
=================
PlayerSettings_MenuKey
=================
*/
unsafe fn PlayerSettings_MenuKey(ui: &mut Ui, key: c_int) -> sfxHandle_t {
    let s_playersettings: *mut playersettings_t = ui.menu::<playersettings_t>();
    if key == K_MOUSE2 as c_int || key == K_ESCAPE as c_int {
        PlayerSettings_SaveChanges(s_playersettings);
    }
    Menu_DefaultKey(ui, addr_of_mut!((*s_playersettings).menu), key)
}

/*
=================
PlayerSettings_SetMenuItems
=================
*/
unsafe fn PlayerSettings_SetMenuItems(ui: &mut Ui, s_playersettings: *mut playersettings_t) {
    let mut viewangles: vec3_t = [0.0; 3];
    let s = &mut *addr_of_mut!((*s_playersettings));

    // name
    Q_strncpyz(
        s.name.field.buffer.as_mut_ptr(),
        UI_Cvar_VariableString(c!("name")),
        s.name.field.buffer.len() as c_int,
    );

    // effects color
    let mut c = c_ftoi(trap_Cvar_VariableValue(c"color1") - 1.0);
    if !(0..=6).contains(&c) {
        c = 6;
    }
    s.effects.curvalue = gamecodetoui[c as usize];

    // model/skin
    s.playerinfo = std::mem::zeroed();

    viewangles[YAW] = (180 - 30) as f32;
    viewangles[PITCH] = 0.0;
    viewangles[ROLL] = 0.0;

    UI_PlayerInfo_SetModel(&mut s.playerinfo, UI_Cvar_VariableString(c!("model")));
    UI_PlayerInfo_SetInfo(
        ui,
        &mut s.playerinfo,
        LEGS_IDLE as c_int,
        TORSO_STAND as c_int,
        viewangles.as_mut_ptr(),
        vec3_origin.as_ptr().cast_mut(),
        WP_MACHINEGUN,
        qfalse,
    );

    // handicap
    let h = c_ftoi(Com_Clamp(5.0, 100.0, trap_Cvar_VariableValue(c"handicap")));
    s.handicap.curvalue = 20i32.wrapping_sub(h / 5);
}

/*
=================
PlayerSettings_MenuEvent
=================
*/
unsafe fn PlayerSettings_MenuEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_playersettings: *mut playersettings_t = ui.menu::<playersettings_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
        ID_HANDICAP => {
            trap_Cvar_Set(
                c"handicap",
                cstr_ptr(va!(c!("%i"), 100i32.wrapping_sub(25i32.wrapping_mul((*s_playersettings).handicap.curvalue)))),
            );
        }

        ID_MODEL => {
            PlayerSettings_SaveChanges(s_playersettings);
            UI_PlayerModelMenu(ui);
        }

        ID_BACK => {
            PlayerSettings_SaveChanges(s_playersettings);
            UI_PopMenu(ui);
        }
        _ => {}
    }
}

/*
=================
PlayerSettings_MenuInit
=================
*/
unsafe fn PlayerSettings_MenuInit(ui: &mut Ui) -> Box<playersettings_t> {
    let mut s_playersettings_box: Box<playersettings_t> = Box::<playersettings_t>::new_zeroed().assume_init();
    let s_playersettings: *mut playersettings_t = &mut *s_playersettings_box;
    let s = &mut *addr_of_mut!((*s_playersettings));

    PlayerSettings_Cache(s_playersettings);

    s.menu.key = Some(PlayerSettings_MenuKey);
    s.menu.wrapAround = qtrue;
    s.menu.fullscreen = qtrue;

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = c!("PLAYER SETTINGS") as *mut c_char;
    s.banner.color = color_white.as_ptr().cast_mut();
    s.banner.style = UI_CENTER;

    s.framel.generic.type_ = MTYPE_BITMAP;
    s.framel.generic.name = ART_FRAMEL as *mut c_char;
    s.framel.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.framel.generic.x = 0;
    s.framel.generic.y = 78;
    s.framel.width = 256;
    s.framel.height = 329;

    s.framer.generic.type_ = MTYPE_BITMAP;
    s.framer.generic.name = ART_FRAMER as *mut c_char;
    s.framer.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.framer.generic.x = 376;
    s.framer.generic.y = 76;
    s.framer.width = 256;
    s.framer.height = 334;

    let mut y = 144;
    s.name.generic.type_ = MTYPE_FIELD;
    s.name.generic.flags = QMF_NODEFAULTINIT;
    s.name.generic.ownerdraw = Some(PlayerSettings_DrawName);
    s.name.field.widthInChars = MAX_NAMELENGTH;
    s.name.field.maxchars = MAX_NAMELENGTH;
    s.name.generic.x = 192;
    s.name.generic.y = y;
    s.name.generic.left = 192 - 8;
    s.name.generic.top = y - 8;
    s.name.generic.right = 192 + 200;
    s.name.generic.bottom = y + 2 * PROP_HEIGHT;

    y += 3 * PROP_HEIGHT;
    s.handicap.generic.type_ = MTYPE_SPINCONTROL;
    s.handicap.generic.flags = QMF_NODEFAULTINIT;
    s.handicap.generic.id = ID_HANDICAP;
    s.handicap.generic.ownerdraw = Some(PlayerSettings_DrawHandicap);
    s.handicap.generic.x = 192;
    s.handicap.generic.y = y;
    s.handicap.generic.left = 192 - 8;
    s.handicap.generic.top = y - 8;
    s.handicap.generic.right = 192 + 200;
    s.handicap.generic.bottom = y + 2 * PROP_HEIGHT;
    s.handicap.numitems = 20;

    y += 3 * PROP_HEIGHT;
    s.effects.generic.type_ = MTYPE_SPINCONTROL;
    s.effects.generic.flags = QMF_NODEFAULTINIT;
    s.effects.generic.id = ID_EFFECTS;
    s.effects.generic.ownerdraw = Some(PlayerSettings_DrawEffects);
    s.effects.generic.x = 192;
    s.effects.generic.y = y;
    s.effects.generic.left = 192 - 8;
    s.effects.generic.top = y - 8;
    s.effects.generic.right = 192 + 200;
    s.effects.generic.bottom = y + 2 * PROP_HEIGHT;
    s.effects.numitems = 7;

    s.model.generic.type_ = MTYPE_BITMAP;
    s.model.generic.name = ART_MODEL0 as *mut c_char;
    s.model.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.model.generic.id = ID_MODEL;
    s.model.generic.callback = Some(PlayerSettings_MenuEvent);
    s.model.generic.x = 640;
    s.model.generic.y = 480 - 64;
    s.model.width = 128;
    s.model.height = 64;
    s.model.focuspic = ART_MODEL1 as *mut c_char;

    s.player.generic.type_ = MTYPE_BITMAP;
    s.player.generic.flags = QMF_INACTIVE;
    s.player.generic.ownerdraw = Some(PlayerSettings_DrawPlayer);
    s.player.generic.x = 400;
    s.player.generic.y = -40;
    s.player.width = 32 * 10;
    s.player.height = 56 * 10;

    s.back.generic.type_ = MTYPE_BITMAP;
    s.back.generic.name = ART_BACK0 as *mut c_char;
    s.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.back.generic.id = ID_BACK;
    s.back.generic.callback = Some(PlayerSettings_MenuEvent);
    s.back.generic.x = 0;
    s.back.generic.y = 480 - 64;
    s.back.width = 128;
    s.back.height = 64;
    s.back.focuspic = ART_BACK1 as *mut c_char;

    s.item_null.generic.type_ = MTYPE_BITMAP;
    s.item_null.generic.flags = QMF_LEFT_JUSTIFY | QMF_MOUSEONLY | QMF_SILENT;
    s.item_null.generic.x = 0;
    s.item_null.generic.y = 0;
    s.item_null.width = 640;
    s.item_null.height = 480;

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.banner) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.framel) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.framer) as *mut c_void);

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.name) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.handicap) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.effects) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.model) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.back) as *mut c_void);

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.player) as *mut c_void);

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.item_null) as *mut c_void);

    PlayerSettings_SetMenuItems(ui, s_playersettings);

    s_playersettings_box
}

/*
=================
PlayerSettings_Cache
=================
*/
pub unsafe fn PlayerSettings_Cache(s_playersettings: *mut playersettings_t) {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMEL));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMER));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_MODEL0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_MODEL1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));

    (*s_playersettings).fxBasePic = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_BASE));
    (*s_playersettings).fxPic[0] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_RED));
    (*s_playersettings).fxPic[1] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_YELLOW));
    (*s_playersettings).fxPic[2] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_GREEN));
    (*s_playersettings).fxPic[3] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_TEAL));
    (*s_playersettings).fxPic[4] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_BLUE));
    (*s_playersettings).fxPic[5] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_CYAN));
    (*s_playersettings).fxPic[6] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_WHITE));
}

/*
=================
UI_PlayerSettingsMenu
=================
*/
pub unsafe fn UI_PlayerSettingsMenu(ui: &mut Ui) {
    let s_playersettings_box = PlayerSettings_MenuInit(ui);
    UI_PushMenu(ui, Menu::from(s_playersettings_box));
}
