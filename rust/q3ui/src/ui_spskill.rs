//! ui_spskill.c: the single player skill (difficulty) menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_FRAME: *const c_char = c!("menu/art/cut_frame");
const ART_BACK: *const c_char = c!("menu/art/back_0.tga");
const ART_BACK_FOCUS: *const c_char = c!("menu/art/back_1.tga");
const ART_FIGHT: *const c_char = c!("menu/art/fight_0");
const ART_FIGHT_FOCUS: *const c_char = c!("menu/art/fight_1");
const ART_MAP_COMPLETE1: *const c_char = c!("menu/art/level_complete1");
const ART_MAP_COMPLETE2: *const c_char = c!("menu/art/level_complete2");
const ART_MAP_COMPLETE3: *const c_char = c!("menu/art/level_complete3");
const ART_MAP_COMPLETE4: *const c_char = c!("menu/art/level_complete4");
const ART_MAP_COMPLETE5: *const c_char = c!("menu/art/level_complete5");

const ID_BABY: c_int = 10;
const ID_EASY: c_int = 11;
const ID_MEDIUM: c_int = 12;
const ID_HARD: c_int = 13;
const ID_NIGHTMARE: c_int = 14;
const ID_BACK: c_int = 15;
const ID_FIGHT: c_int = 16;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct skillMenuInfo_t {
    pub menu: menuframework_s,
    art_frame: menubitmap_s,
    art_banner: menutext_s,
    item_baby: menutext_s,
    item_easy: menutext_s,
    item_medium: menutext_s,
    item_hard: menutext_s,
    item_nightmare: menutext_s,
    art_skillPic: menubitmap_s,
    item_back: menubitmap_s,
    item_fight: menubitmap_s,
    arenaInfo: *const c_char,
    skillpics: [qhandle_t; 5],
    nightmareSound: sfxHandle_t,
    silenceSound: sfxHandle_t,
}

unsafe fn SetSkillColor(skillMenuInfo: *mut skillMenuInfo_t, skill: c_int, color: *mut f32) {
    match skill {
        1 => (*skillMenuInfo).item_baby.color = color,
        2 => (*skillMenuInfo).item_easy.color = color,
        3 => (*skillMenuInfo).item_medium.color = color,
        4 => (*skillMenuInfo).item_hard.color = color,
        5 => (*skillMenuInfo).item_nightmare.color = color,
        _ => {}
    }
}

/*
=================
UI_SPSkillMenu_SkillEvent
=================
*/
unsafe fn UI_SPSkillMenu_SkillEvent(ui: &mut Ui, ptr: *mut c_void, notification: c_int) {
    let skillMenuInfo: *mut skillMenuInfo_t = ui.menu::<skillMenuInfo_t>();
    if notification != QM_ACTIVATED {
        return;
    }

    SetSkillColor(skillMenuInfo, c_ftoi(trap_Cvar_VariableValue(c"g_spSkill")), color_red.as_ptr().cast_mut());

    let id = (*(ptr as *mut menucommon_s)).id;
    let skill = id - ID_BABY + 1;
    trap_Cvar_SetValue(c"g_spSkill", skill as f32);

    SetSkillColor(skillMenuInfo, skill, color_white.as_ptr().cast_mut());
    (*skillMenuInfo).art_skillPic.shader = (*skillMenuInfo).skillpics[(skill - 1) as usize];

    if id == ID_NIGHTMARE {
        trap_S_StartLocalSound((*skillMenuInfo).nightmareSound, CHAN_ANNOUNCER as c_int);
    } else {
        trap_S_StartLocalSound((*skillMenuInfo).silenceSound, CHAN_ANNOUNCER as c_int);
    }
}

/*
=================
UI_SPSkillMenu_FightEvent
=================
*/
unsafe fn UI_SPSkillMenu_FightEvent(ui: &mut Ui, _ptr: *mut c_void, notification: c_int) {
    let skillMenuInfo: *mut skillMenuInfo_t = ui.menu::<skillMenuInfo_t>();
    if notification != QM_ACTIVATED {
        return;
    }

    UI_SPArena_Start(ui, (*skillMenuInfo).arenaInfo);
}

/*
=================
UI_SPSkillMenu_BackEvent
=================
*/
unsafe fn UI_SPSkillMenu_BackEvent(ui: &mut Ui, _ptr: *mut c_void, notification: c_int) {
    let skillMenuInfo: *mut skillMenuInfo_t = ui.menu::<skillMenuInfo_t>();
    if notification != QM_ACTIVATED {
        return;
    }

    trap_S_StartLocalSound((*skillMenuInfo).silenceSound, CHAN_ANNOUNCER as c_int);
    UI_PopMenu(ui);
}

/*
=================
UI_SPSkillMenu_Key
=================
*/
unsafe fn UI_SPSkillMenu_Key(ui: &mut Ui, key: c_int) -> sfxHandle_t {
    let skillMenuInfo: *mut skillMenuInfo_t = ui.menu::<skillMenuInfo_t>();
    if key == K_MOUSE2 as c_int || key == K_ESCAPE as c_int {
        trap_S_StartLocalSound((*skillMenuInfo).silenceSound, CHAN_ANNOUNCER as c_int);
    }
    Menu_DefaultKey(ui, addr_of_mut!((*skillMenuInfo).menu), key)
}

/*
=================
UI_SPSkillMenu_Cache
=================
*/
pub unsafe fn UI_SPSkillMenu_Cache(skillMenuInfo: *mut skillMenuInfo_t) {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAME));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK_FOCUS));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FIGHT));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FIGHT_FOCUS));
    (*skillMenuInfo).skillpics[0] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE1));
    (*skillMenuInfo).skillpics[1] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE2));
    (*skillMenuInfo).skillpics[2] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE3));
    (*skillMenuInfo).skillpics[3] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE4));
    (*skillMenuInfo).skillpics[4] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE5));

    (*skillMenuInfo).nightmareSound = trap_S_RegisterSound(c"sound/misc/nightmare.wav", false);
    (*skillMenuInfo).silenceSound = trap_S_RegisterSound(c"sound/misc/silence.wav", false);
}

/// A difficulty entry.
unsafe fn SkillItem(t: *mut menutext_s, y: c_int, id: c_int, string: *const c_char) {
    (*t).generic.type_ = MTYPE_PTEXT;
    (*t).generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    (*t).generic.x = 320;
    (*t).generic.y = y;
    (*t).generic.callback = Some(UI_SPSkillMenu_SkillEvent);
    (*t).generic.id = id;
    (*t).string = string as *mut c_char;
    (*t).color = color_red.as_ptr().cast_mut();
    (*t).style = UI_CENTER;
}

/*
=================
UI_SPSkillMenu_Init
=================
*/
unsafe fn UI_SPSkillMenu_Init() -> Box<skillMenuInfo_t> {
    let mut skillMenuInfo_box: Box<skillMenuInfo_t> = Box::<skillMenuInfo_t>::new_zeroed().assume_init();
    let skillMenuInfo: *mut skillMenuInfo_t = &mut *skillMenuInfo_box;
    let m = &mut *addr_of_mut!((*skillMenuInfo));
    m.menu.fullscreen = qtrue;
    m.menu.key = Some(UI_SPSkillMenu_Key);

    UI_SPSkillMenu_Cache(skillMenuInfo);

    m.art_frame.generic.type_ = MTYPE_BITMAP;
    m.art_frame.generic.name = ART_FRAME as *mut c_char;
    m.art_frame.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    m.art_frame.generic.x = 142;
    m.art_frame.generic.y = 118;
    m.art_frame.width = 359;
    m.art_frame.height = 256;

    m.art_banner.generic.type_ = MTYPE_BTEXT;
    m.art_banner.generic.flags = QMF_CENTER_JUSTIFY;
    m.art_banner.generic.x = 320;
    m.art_banner.generic.y = 16;
    m.art_banner.string = c!("DIFFICULTY") as *mut c_char;
    m.art_banner.color = color_white.as_ptr().cast_mut();
    m.art_banner.style = UI_CENTER;

    SkillItem(&mut m.item_baby, 170, ID_BABY, c!("I Can Win"));
    SkillItem(&mut m.item_easy, 198, ID_EASY, c!("Bring It On"));
    SkillItem(&mut m.item_medium, 227, ID_MEDIUM, c!("Hurt Me Plenty"));
    SkillItem(&mut m.item_hard, 255, ID_HARD, c!("Hardcore"));
    SkillItem(&mut m.item_nightmare, 283, ID_NIGHTMARE, c!("NIGHTMARE!"));

    m.item_back.generic.type_ = MTYPE_BITMAP;
    m.item_back.generic.name = ART_BACK as *mut c_char;
    m.item_back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.item_back.generic.x = 0;
    m.item_back.generic.y = 480 - 64;
    m.item_back.generic.callback = Some(UI_SPSkillMenu_BackEvent);
    m.item_back.generic.id = ID_BACK;
    m.item_back.width = 128;
    m.item_back.height = 64;
    m.item_back.focuspic = ART_BACK_FOCUS as *mut c_char;

    m.art_skillPic.generic.type_ = MTYPE_BITMAP;
    m.art_skillPic.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    m.art_skillPic.generic.x = 320 - 64;
    m.art_skillPic.generic.y = 368;
    m.art_skillPic.width = 128;
    m.art_skillPic.height = 96;

    m.item_fight.generic.type_ = MTYPE_BITMAP;
    m.item_fight.generic.name = ART_FIGHT as *mut c_char;
    m.item_fight.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.item_fight.generic.callback = Some(UI_SPSkillMenu_FightEvent);
    m.item_fight.generic.id = ID_FIGHT;
    m.item_fight.generic.x = 640;
    m.item_fight.generic.y = 480 - 64;
    m.item_fight.width = 128;
    m.item_fight.height = 64;
    m.item_fight.focuspic = ART_FIGHT_FOCUS as *mut c_char;

    Menu_AddItem(&mut m.menu, addr_of_mut!(m.art_frame) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.art_banner) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.item_baby) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.item_easy) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.item_medium) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.item_hard) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.item_nightmare) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.art_skillPic) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.item_back) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.item_fight) as *mut c_void);

    let skill = c_ftoi(Com_Clamp(1.0, 5.0, trap_Cvar_VariableValue(c"g_spSkill")));
    SetSkillColor(skillMenuInfo, skill, color_white.as_ptr().cast_mut());
    // g_spSkill "nan" passes Com_Clamp; C reads out of bounds then.
    m.art_skillPic.shader = *m.skillpics.as_ptr().offset(skill.wrapping_sub(1) as isize);
    if skill == 5 {
        trap_S_StartLocalSound(m.nightmareSound, CHAN_ANNOUNCER as c_int);
    }

    skillMenuInfo_box
}

pub unsafe fn UI_SPSkillMenu(ui: &mut Ui, arenaInfo: *const c_char) {
    let mut skillMenuInfo_box = UI_SPSkillMenu_Init();
    let skillMenuInfo: *mut skillMenuInfo_t = &raw mut *skillMenuInfo_box;
    (*skillMenuInfo).arenaInfo = arenaInfo;
    UI_PushMenu(ui, Menu::from(skillMenuInfo_box));
    Menu_SetCursorToItem(
        ui,
        addr_of_mut!((*skillMenuInfo).menu),
        addr_of_mut!((*skillMenuInfo).item_fight) as *mut c_void,
    );
}
