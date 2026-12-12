//! ui_addbots.c: the add bots menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_BACK0: &CStr = c"menu/art/back_0";
const ART_BACK1: &CStr = c"menu/art/back_1";
const ART_FIGHT0: &CStr = c"menu/art/accept_0";
const ART_FIGHT1: &CStr = c"menu/art/accept_1";
const ART_BACKGROUND: &CStr = c"menu/art/addbotframe";
const ART_ARROWS: &CStr = c"menu/art/arrows_vert_0";
const ART_ARROWUP: &CStr = c"menu/art/arrows_vert_top";
const ART_ARROWDOWN: &CStr = c"menu/art/arrows_vert_bot";

const ID_BACK: c_int = 10;
const ID_GO: c_int = 11;
const ID_UP: c_int = 13;
const ID_DOWN: c_int = 14;
const ID_SKILL: c_int = 15;
const ID_TEAM: c_int = 16;
const ID_BOTNAME0: c_int = 20;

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
q3zero::zeroable!(addBotsMenuInfo_t);
menu_items! { addBotsMenuInfo_t { arrows: Bitmap, up: Bitmap, down: Bitmap, bots: [Text], skill: List, team: List, go: Bitmap, back: Bitmap }
    /// ItemStr::Buf(0, n): the name of bot n
    fn buf(&self, _a: u16, b: u16) -> CString {
        cstr(&self.botnames[b as usize])
    }
}

/*
=================
UI_AddBotsMenu_FightEvent
=================
*/
fn UI_AddBotsMenu_FightEvent(_ui: &mut Ui, m: &mut dyn MenuItems, _id: ItemId, event: c_int) {
    let a = m.state::<addBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    let team = match a.team.itemnames {
        ItemNames::Static(t) => t[a.team.curvalue as usize],
        _ => unreachable!(),
    };
    let skill = a.skill.curvalue.wrapping_add(1);

    trap_Cmd_ExecuteText(
        EXEC_APPEND as c_int,
        &va!(c"addbot %s %i %s %i\n", a.botnames[a.selectedBotNum as usize], skill, team, a.delay,),
    );

    a.delay = a.delay.wrapping_add(1500);
}

/*
=================
UI_AddBotsMenu_BotEvent
=================
*/
fn UI_AddBotsMenu_BotEvent(_ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    let a = m.state::<addBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    a.bots[a.selectedBotNum as usize].color = Some(&color_orange);
    a.selectedBotNum = a.item(id).common().id - ID_BOTNAME0;
    a.bots[a.selectedBotNum as usize].color = Some(&color_white);
}

/*
=================
UI_AddBotsMenu_BackEvent
=================
*/
fn UI_AddBotsMenu_BackEvent(ui: &mut Ui, _m: &mut dyn MenuItems, _id: ItemId, event: c_int) {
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
fn UI_AddBotsMenu_SetBotNames(ui: &Ui, a: &mut addBotsMenuInfo_t) {
    for n in 0..7 {
        // Past numBots this reads the zeroed tail (bot 0), as the C does.
        let info = UI_GetBotInfoByNumber(ui, a.sortedBotNums[(a.baseBotNum + n) as usize]);
        Q_strncpyz(&mut a.botnames[n as usize], &Info_ValueForKey(&info.unwrap_or_default(), c"name"));
    }
}

/*
=================
UI_AddBotsMenu_UpEvent
=================
*/
fn UI_AddBotsMenu_UpEvent(ui: &mut Ui, m: &mut dyn MenuItems, _id: ItemId, event: c_int) {
    let addBotsMenuInfo = m.state::<addBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    if addBotsMenuInfo.baseBotNum > 0 {
        addBotsMenuInfo.baseBotNum -= 1;
        UI_AddBotsMenu_SetBotNames(ui, addBotsMenuInfo);
    }
}

/*
=================
UI_AddBotsMenu_DownEvent
=================
*/
fn UI_AddBotsMenu_DownEvent(ui: &mut Ui, m: &mut dyn MenuItems, _id: ItemId, event: c_int) {
    let addBotsMenuInfo = m.state::<addBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    if addBotsMenuInfo.baseBotNum + 7 < addBotsMenuInfo.numBots {
        addBotsMenuInfo.baseBotNum += 1;
        UI_AddBotsMenu_SetBotNames(ui, addBotsMenuInfo);
    }
}

/*
=================
UI_AddBotsMenu_GetSortedBotNums
=================
*/
fn UI_AddBotsMenu_GetSortedBotNums(ui: &Ui, a: &mut addBotsMenuInfo_t) {
    // initialize the array
    for n in 0..a.numBots {
        a.sortedBotNums[n as usize] = n;
    }

    a.sortedBotNums[..a.numBots as usize].sort_by(|&num1, &num2| {
        let info1 = ui.gi.bot_info(num1);
        let info2 = ui.gi.bot_info(num2);

        let name1 = Info_ValueForKey(&info1.unwrap_or_default(), c"name");
        let name2 = Info_ValueForKey(&info2.unwrap_or_default(), c"name");

        Q_stricmp(&name1, &name2).cmp(&0)
    });
}

/*
=================
UI_AddBotsMenu_Draw
=================
*/
fn UI_AddBotsMenu_Draw(ui: &mut Ui, m: &mut dyn MenuItems) {
    UI_DrawBannerString(ui, 320, 16, c"ADD BOTS", UI_CENTER, &color_white);
    UI_DrawNamedPic(ui, (320 - 233) as f32, (240 - 166) as f32, 466.0, 332.0, ART_BACKGROUND);

    // standard menu drawing
    Menu_Draw(ui, m);
}

/*
=================
UI_AddBotsMenu_Init
=================
*/
static skillNames: &[&CStr] = &[c"I Can Win", c"Bring It On", c"Hurt Me Plenty", c"Hardcore", c"Nightmare!"];

static teamNames1: &[&CStr] = &[c"Free"];

static teamNames2: &[&CStr] = &[c"Red", c"Blue"];

fn UI_AddBotsMenu_Init(ui: &mut Ui) -> Box<addBotsMenuInfo_t> {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    trap_GetConfigString(CS_SERVERINFO as c_int, &mut info[..MAX_INFO_STRING as usize]);
    let gametype = atoi(&Info_ValueForKey(&cstr(&info), c"g_gametype"));

    let mut addBotsMenuInfo: Box<addBotsMenuInfo_t> = Box::new(q3zero::zeroed());
    let a = &mut *addBotsMenuInfo;
    a.menu.draw = Some(UI_AddBotsMenu_Draw);
    a.menu.fullscreen = qfalse;
    a.menu.wrapAround = qtrue;
    a.delay = 1000;

    UI_AddBots_Cache(ui);

    a.numBots = UI_GetNumBots(ui);
    let count = if a.numBots < 7 { a.numBots } else { 7 };

    a.arrows.generic.type_ = MTYPE_BITMAP;
    a.arrows.generic.name = ItemStr::Static(ART_ARROWS);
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
    a.up.focuspic = Some(ART_ARROWUP);

    a.down.generic.type_ = MTYPE_BITMAP;
    a.down.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    a.down.generic.x = 200;
    a.down.generic.y = 128 + 64;
    a.down.generic.id = ID_DOWN;
    a.down.generic.callback = Some(UI_AddBotsMenu_DownEvent);
    a.down.width = 64;
    a.down.height = 64;
    a.down.focuspic = Some(ART_ARROWDOWN);

    let mut y = 120;
    for n in 0..count {
        let b = &mut a.bots[n as usize];
        b.generic.type_ = MTYPE_PTEXT;
        b.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
        b.generic.id = ID_BOTNAME0 + n;
        b.generic.x = 320 - 56;
        b.generic.y = y;
        b.generic.callback = Some(UI_AddBotsMenu_BotEvent);
        b.string = ItemStr::Buf(0, n as u16);
        b.color = Some(&color_orange);
        b.style = UI_LEFT | UI_SMALLFONT;
        y += 20;
    }

    y += 12;
    a.skill.generic.type_ = MTYPE_SPINCONTROL;
    a.skill.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    a.skill.generic.x = 320;
    a.skill.generic.y = y;
    a.skill.generic.name = ItemStr::Static(c"Skill:");
    a.skill.generic.id = ID_SKILL;
    a.skill.itemnames = ItemNames::Static(skillNames);
    a.skill.curvalue =
        c_ftoi(Com_Clamp(0.0, 4.0, c_ftoi(trap_Cvar_VariableValue(c"g_spSkill")).wrapping_sub(1) as f32));

    y += SMALLCHAR_HEIGHT;
    a.team.generic.type_ = MTYPE_SPINCONTROL;
    a.team.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    a.team.generic.x = 320;
    a.team.generic.y = y;
    a.team.generic.name = ItemStr::Static(c"Team: ");
    a.team.generic.id = ID_TEAM;
    if gametype >= GT_TEAM as c_int {
        a.team.itemnames = ItemNames::Static(teamNames2);
    } else {
        a.team.itemnames = ItemNames::Static(teamNames1);
        a.team.generic.flags = QMF_GRAYED;
    }

    a.go.generic.type_ = MTYPE_BITMAP;
    a.go.generic.name = ItemStr::Static(ART_FIGHT0);
    a.go.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    a.go.generic.id = ID_GO;
    a.go.generic.callback = Some(UI_AddBotsMenu_FightEvent);
    a.go.generic.x = 320 + 128 - 128;
    a.go.generic.y = 256 + 128 - 64;
    a.go.width = 128;
    a.go.height = 64;
    a.go.focuspic = Some(ART_FIGHT1);

    a.back.generic.type_ = MTYPE_BITMAP;
    a.back.generic.name = ItemStr::Static(ART_BACK0);
    a.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    a.back.generic.id = ID_BACK;
    a.back.generic.callback = Some(UI_AddBotsMenu_BackEvent);
    a.back.generic.x = 320 - 128;
    a.back.generic.y = 256 + 128 - 64;
    a.back.width = 128;
    a.back.height = 64;
    a.back.focuspic = Some(ART_BACK1);

    a.baseBotNum = 0;
    a.selectedBotNum = 0;
    a.bots[0].color = Some(&color_white);

    UI_AddBotsMenu_GetSortedBotNums(ui, a);
    UI_AddBotsMenu_SetBotNames(ui, a);

    Menu_AddItem(a, addBotsMenuInfo_t::arrows);
    Menu_AddItem(a, addBotsMenuInfo_t::up);
    Menu_AddItem(a, addBotsMenuInfo_t::down);
    for n in 0..count {
        Menu_AddItem(a, addBotsMenuInfo_t::bots.at(n as usize));
    }
    Menu_AddItem(a, addBotsMenuInfo_t::skill);
    Menu_AddItem(a, addBotsMenuInfo_t::team);
    Menu_AddItem(a, addBotsMenuInfo_t::go);
    Menu_AddItem(a, addBotsMenuInfo_t::back);

    addBotsMenuInfo
}

/*
=================
UI_AddBots_Cache
=================
*/
pub fn UI_AddBots_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
    trap_R_RegisterShaderNoMip(ART_FIGHT0);
    trap_R_RegisterShaderNoMip(ART_FIGHT1);
    trap_R_RegisterShaderNoMip(ART_BACKGROUND);
    trap_R_RegisterShaderNoMip(ART_ARROWS);
    trap_R_RegisterShaderNoMip(ART_ARROWUP);
    trap_R_RegisterShaderNoMip(ART_ARROWDOWN);
}

/*
=================
UI_AddBotsMenu
=================
*/
pub fn UI_AddBotsMenu(ui: &mut Ui) {
    let addBotsMenuInfo = UI_AddBotsMenu_Init(ui);
    UI_PushMenu(ui, Menu::from(addBotsMenuInfo));
}
