//! ui_addbots.c: the add bots menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_FIGHT0: *const c_char = c!("menu/art/accept_0");
const ART_FIGHT1: *const c_char = c!("menu/art/accept_1");
const ART_BACKGROUND: *const c_char = c!("menu/art/addbotframe");
const ART_ARROWS: *const c_char = c!("menu/art/arrows_vert_0");
const ART_ARROWUP: *const c_char = c!("menu/art/arrows_vert_top");
const ART_ARROWDOWN: *const c_char = c!("menu/art/arrows_vert_bot");

const ID_BACK: c_int = 10;
const ID_GO: c_int = 11;
const ID_UP: c_int = 13;
const ID_DOWN: c_int = 14;
const ID_SKILL: c_int = 15;
const ID_TEAM: c_int = 16;
const ID_BOTNAME0: c_int = 20;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct addBotsMenuInfo_t {
    pub menu: menuframework_s,
    arrows: menubitmap_s,
    up: menubitmap_s,
    down: menubitmap_s,
    bots: [menutext_s; 7],
    skill: menulist_s,
    team: menulist_s,
    go: menubitmap_s,
    back: menubitmap_s,

    numBots: c_int,
    delay: c_int,
    baseBotNum: c_int,
    selectedBotNum: c_int,
    sortedBotNums: [c_int; MAX_BOTS as usize],
    botnames: [[c_char; 32]; 7],
}

/*
=================
UI_AddBotsMenu_FightEvent
=================
*/
unsafe fn UI_AddBotsMenu_FightEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let addBotsMenuInfo: *mut addBotsMenuInfo_t = ui.menu::<addBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    let a = &mut *addr_of_mut!((*addBotsMenuInfo));
    let team = *a.team.itemnames.offset(a.team.curvalue as isize);
    let skill = a.skill.curvalue.wrapping_add(1);

    trap_Cmd_ExecuteText(
        EXEC_APPEND as c_int,
        cstr_ptr(va!(
            c!("addbot %s %i %s %i\n"),
            a.botnames.as_ptr().offset(a.selectedBotNum as isize) as *const c_char,
            skill,
            team,
            a.delay,
        )),
    );

    a.delay = a.delay.wrapping_add(1500);
}

/*
=================
UI_AddBotsMenu_BotEvent
=================
*/
unsafe fn UI_AddBotsMenu_BotEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let addBotsMenuInfo: *mut addBotsMenuInfo_t = ui.menu::<addBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    let a = &mut *addr_of_mut!((*addBotsMenuInfo));
    a.bots[a.selectedBotNum as usize].color = color_orange.as_ptr().cast_mut();
    a.selectedBotNum = (*(ptr as *mut menucommon_s)).id - ID_BOTNAME0;
    a.bots[a.selectedBotNum as usize].color = color_white.as_ptr().cast_mut();
}

/*
=================
UI_AddBotsMenu_BackEvent
=================
*/
fn UI_AddBotsMenu_BackEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu(ui);
}

/*
=================
UI_AddBotsMenu_SetBotNames
=================
*/
unsafe fn UI_AddBotsMenu_SetBotNames(ui: &mut Ui, addBotsMenuInfo: *mut addBotsMenuInfo_t) {
    let a = &mut *addr_of_mut!((*addBotsMenuInfo));
    for n in 0..7 {
        // Past numBots this reads the zeroed tail (bot 0), as the C does.
        let info = UI_GetBotInfoByNumber(ui, *a.sortedBotNums.as_ptr().offset((a.baseBotNum + n) as isize));
        Q_strncpyz(a.botnames[n as usize].as_mut_ptr(), Info_ValueForKey(info, c!("name")), 32);
    }
}

/*
=================
UI_AddBotsMenu_UpEvent
=================
*/
unsafe fn UI_AddBotsMenu_UpEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let addBotsMenuInfo: *mut addBotsMenuInfo_t = ui.menu::<addBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    if (*addBotsMenuInfo).baseBotNum > 0 {
        (*addBotsMenuInfo).baseBotNum -= 1;
        UI_AddBotsMenu_SetBotNames(ui, addBotsMenuInfo);
    }
}

/*
=================
UI_AddBotsMenu_DownEvent
=================
*/
unsafe fn UI_AddBotsMenu_DownEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let addBotsMenuInfo: *mut addBotsMenuInfo_t = ui.menu::<addBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    if (*addBotsMenuInfo).baseBotNum + 7 < (*addBotsMenuInfo).numBots {
        (*addBotsMenuInfo).baseBotNum += 1;
        UI_AddBotsMenu_SetBotNames(ui, addBotsMenuInfo);
    }
}

/*
=================
UI_AddBotsMenu_GetSortedBotNums
=================
*/
/// `gi`: the GameInfo
unsafe extern "C-unwind" fn UI_AddBotsMenu_SortCompare(
    arg1: *const c_void,
    arg2: *const c_void,
    gi: *mut c_void,
) -> c_int {
    let gi = &*(gi as *const GameInfo);
    let num1 = *(arg1 as *const c_int);
    let num2 = *(arg2 as *const c_int);

    let info1 = gi.bot_info(num1);
    let info2 = gi.bot_info(num2);

    let name1 = Info_ValueForKey(info1, c!("name"));
    let name2 = Info_ValueForKey(info2, c!("name"));

    Q_stricmp(name1, name2)
}

unsafe fn UI_AddBotsMenu_GetSortedBotNums(ui: &mut Ui, addBotsMenuInfo: *mut addBotsMenuInfo_t) {
    let a = &mut *addr_of_mut!((*addBotsMenuInfo));

    // initialize the array
    for n in 0..a.numBots {
        *a.sortedBotNums.as_mut_ptr().offset(n as isize) = n;
    }

    qsort_r(
        a.sortedBotNums.as_mut_ptr() as *mut c_void,
        a.numBots as usize,
        size_of::<c_int>(),
        Some(UI_AddBotsMenu_SortCompare),
        &raw const ui.gi as *mut c_void,
    );
}

/*
=================
UI_AddBotsMenu_Draw
=================
*/
unsafe fn UI_AddBotsMenu_Draw(ui: &mut Ui) {
    let addBotsMenuInfo: *mut addBotsMenuInfo_t = ui.menu::<addBotsMenuInfo_t>();
    UI_DrawBannerString(ui, 320, 16, c!("ADD BOTS"), UI_CENTER, color_white.as_ptr().cast_mut());
    UI_DrawNamedPic(ui, (320 - 233) as f32, (240 - 166) as f32, 466.0, 332.0, ART_BACKGROUND);

    // standard menu drawing
    Menu_Draw(ui, addr_of_mut!((*addBotsMenuInfo).menu));
}

/*
=================
UI_AddBotsMenu_Init
=================
*/
#[used]
static skillNames: Table<[*const c_char; 6]> =
    Table([c!("I Can Win"), c!("Bring It On"), c!("Hurt Me Plenty"), c!("Hardcore"), c!("Nightmare!"), null()]);

#[used]
static teamNames1: Table<[*const c_char; 2]> = Table([c!("Free"), null()]);

#[used]
static teamNames2: Table<[*const c_char; 3]> = Table([c!("Red"), c!("Blue"), null()]);

unsafe fn UI_AddBotsMenu_Init(ui: &mut Ui) -> Box<addBotsMenuInfo_t> {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    trap_GetConfigString(CS_SERVERINFO, &mut info[..MAX_INFO_STRING as usize]);
    let gametype = atoi(Info_ValueForKey(info.as_ptr(), c!("g_gametype")));

    let mut addBotsMenuInfo_box: Box<addBotsMenuInfo_t> = Box::<addBotsMenuInfo_t>::new_zeroed().assume_init();
    let addBotsMenuInfo: *mut addBotsMenuInfo_t = &mut *addBotsMenuInfo_box;
    let a = &mut *addr_of_mut!((*addBotsMenuInfo));
    a.menu.draw = Some(UI_AddBotsMenu_Draw);
    a.menu.fullscreen = qfalse;
    a.menu.wrapAround = qtrue;
    a.delay = 1000;

    UI_AddBots_Cache();

    a.numBots = UI_GetNumBots(ui);
    let count = if a.numBots < 7 { a.numBots } else { 7 };

    a.arrows.generic.type_ = MTYPE_BITMAP;
    a.arrows.generic.name = ART_ARROWS as *mut c_char;
    a.arrows.generic.flags = QMF_INACTIVE;
    a.arrows.generic.x = 200;
    a.arrows.generic.y = 128;
    a.arrows.width = 64;
    a.arrows.height = 128;

    a.up.generic.type_ = MTYPE_BITMAP;
    a.up.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    a.up.generic.x = 200;
    a.up.generic.y = 128;
    a.up.generic.id = ID_UP;
    a.up.generic.callback = Some(UI_AddBotsMenu_UpEvent);
    a.up.width = 64;
    a.up.height = 64;
    a.up.focuspic = ART_ARROWUP as *mut c_char;

    a.down.generic.type_ = MTYPE_BITMAP;
    a.down.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    a.down.generic.x = 200;
    a.down.generic.y = 128 + 64;
    a.down.generic.id = ID_DOWN;
    a.down.generic.callback = Some(UI_AddBotsMenu_DownEvent);
    a.down.width = 64;
    a.down.height = 64;
    a.down.focuspic = ART_ARROWDOWN as *mut c_char;

    let mut y = 120;
    for n in 0..count {
        let b = &mut a.bots[n as usize];
        b.generic.type_ = MTYPE_PTEXT;
        b.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
        b.generic.id = ID_BOTNAME0 + n;
        b.generic.x = 320 - 56;
        b.generic.y = y;
        b.generic.callback = Some(UI_AddBotsMenu_BotEvent);
        b.string = a.botnames[n as usize].as_mut_ptr();
        b.color = color_orange.as_ptr().cast_mut();
        b.style = UI_LEFT | UI_SMALLFONT;
        y += 20;
    }

    y += 12;
    a.skill.generic.type_ = MTYPE_SPINCONTROL;
    a.skill.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    a.skill.generic.x = 320;
    a.skill.generic.y = y;
    a.skill.generic.name = c!("Skill:") as *mut c_char;
    a.skill.generic.id = ID_SKILL;
    a.skill.itemnames = skillNames.as_ptr().cast_mut();
    a.skill.curvalue =
        c_ftoi(Com_Clamp(0.0, 4.0, c_ftoi(trap_Cvar_VariableValue(c"g_spSkill")).wrapping_sub(1) as f32));

    y += SMALLCHAR_HEIGHT;
    a.team.generic.type_ = MTYPE_SPINCONTROL;
    a.team.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    a.team.generic.x = 320;
    a.team.generic.y = y;
    a.team.generic.name = c!("Team: ") as *mut c_char;
    a.team.generic.id = ID_TEAM;
    if gametype >= GT_TEAM as c_int {
        a.team.itemnames = teamNames2.as_ptr().cast_mut();
    } else {
        a.team.itemnames = teamNames1.as_ptr().cast_mut();
        a.team.generic.flags = QMF_GRAYED;
    }

    a.go.generic.type_ = MTYPE_BITMAP;
    a.go.generic.name = ART_FIGHT0 as *mut c_char;
    a.go.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    a.go.generic.id = ID_GO;
    a.go.generic.callback = Some(UI_AddBotsMenu_FightEvent);
    a.go.generic.x = 320 + 128 - 128;
    a.go.generic.y = 256 + 128 - 64;
    a.go.width = 128;
    a.go.height = 64;
    a.go.focuspic = ART_FIGHT1 as *mut c_char;

    a.back.generic.type_ = MTYPE_BITMAP;
    a.back.generic.name = ART_BACK0 as *mut c_char;
    a.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    a.back.generic.id = ID_BACK;
    a.back.generic.callback = Some(UI_AddBotsMenu_BackEvent);
    a.back.generic.x = 320 - 128;
    a.back.generic.y = 256 + 128 - 64;
    a.back.width = 128;
    a.back.height = 64;
    a.back.focuspic = ART_BACK1 as *mut c_char;

    a.baseBotNum = 0;
    a.selectedBotNum = 0;
    a.bots[0].color = color_white.as_ptr().cast_mut();

    UI_AddBotsMenu_GetSortedBotNums(ui, addBotsMenuInfo);
    UI_AddBotsMenu_SetBotNames(ui, addBotsMenuInfo);

    Menu_AddItem(&mut a.menu, addr_of_mut!(a.arrows) as *mut c_void);
    Menu_AddItem(&mut a.menu, addr_of_mut!(a.up) as *mut c_void);
    Menu_AddItem(&mut a.menu, addr_of_mut!(a.down) as *mut c_void);
    for n in 0..count {
        Menu_AddItem(&mut a.menu, addr_of_mut!(a.bots[n as usize]) as *mut c_void);
    }
    Menu_AddItem(&mut a.menu, addr_of_mut!(a.skill) as *mut c_void);
    Menu_AddItem(&mut a.menu, addr_of_mut!(a.team) as *mut c_void);
    Menu_AddItem(&mut a.menu, addr_of_mut!(a.go) as *mut c_void);
    Menu_AddItem(&mut a.menu, addr_of_mut!(a.back) as *mut c_void);

    addBotsMenuInfo_box
}

/*
=================
UI_AddBots_Cache
=================
*/
pub unsafe fn UI_AddBots_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FIGHT0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FIGHT1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACKGROUND));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROWS));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROWUP));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROWDOWN));
}

/*
=================
UI_AddBotsMenu
=================
*/
pub unsafe fn UI_AddBotsMenu(ui: &mut Ui) {
    let addBotsMenuInfo_box = UI_AddBotsMenu_Init(ui);
    UI_PushMenu(ui, Menu::from(addBotsMenuInfo_box));
}
