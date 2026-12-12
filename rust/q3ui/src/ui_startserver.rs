//! ui_startserver.c: the start server, server options and bot select menus.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*
=============================================================================

START SERVER MENU *****

=============================================================================
*/

const GAMESERVER_BACK0: &CStr = c"menu/art/back_0";
const GAMESERVER_BACK1: &CStr = c"menu/art/back_1";
const GAMESERVER_NEXT0: &CStr = c"menu/art/next_0";
const GAMESERVER_NEXT1: &CStr = c"menu/art/next_1";
const GAMESERVER_FRAMEL: &CStr = c"menu/art/frame2_l";
const GAMESERVER_FRAMER: &CStr = c"menu/art/frame1_r";
const GAMESERVER_SELECT: &CStr = c"menu/art/maps_select";
const GAMESERVER_SELECTED: &CStr = c"menu/art/maps_selected";
const GAMESERVER_FIGHT0: &CStr = c"menu/art/fight_0";
const GAMESERVER_FIGHT1: &CStr = c"menu/art/fight_1";
const GAMESERVER_UNKNOWNMAP: &CStr = c"menu/art/unknownmap";
const GAMESERVER_ARROWS: &CStr = c"menu/art/gs_arrows_0";
const GAMESERVER_ARROWSL: &CStr = c"menu/art/gs_arrows_l";
const GAMESERVER_ARROWSR: &CStr = c"menu/art/gs_arrows_r";

const MAX_MAPROWS: c_int = 2;
const MAX_MAPCOLS: c_int = 2;
const MAX_MAPSPERPAGE: c_int = 4;

const MAX_SERVERMAPS: usize = 64;
const MAX_NAMELENGTH: c_int = 16;

const ID_GAMETYPE: c_int = 10;
const ID_PICTURES: c_int = 11; // 12, 13, 14
const ID_PREVPAGE: c_int = 15;
const ID_NEXTPAGE: c_int = 16;
const ID_STARTSERVERBACK: c_int = 17;
const ID_STARTSERVERNEXT: c_int = 18;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct startserver_t {
    pub menu: menuframework_s,
    /// StartServer_MenuInit's mapnamebuffer
    mapnamebuffer: [c_char; 64],
    /// StartServer_Update's picname (the map pictures' names)
    picname: [[c_char; 64]; MAX_MAPSPERPAGE as usize],

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,

    gametype: menulist_s,
    mappics: [menubitmap_s; MAX_MAPSPERPAGE as usize],
    mapbuttons: [menubitmap_s; MAX_MAPSPERPAGE as usize],
    arrows: menubitmap_s,
    prevpage: menubitmap_s,
    nextpage: menubitmap_s,
    back: menubitmap_s,
    next: menubitmap_s,

    mapname: menutext_s,
    item_null: menubitmap_s,

    multiplayer: qboolean,
    currentmap: c_int,
    nummaps: c_int,
    page: c_int,
    maxpages: c_int,
    maplist: [[c_char; MAX_NAMELENGTH as usize]; MAX_SERVERMAPS],
}
q3zero::zeroable!(startserver_t);
menu_items! { startserver_t { banner: Text, framel: Bitmap, framer: Bitmap, gametype: List, mappics: [Bitmap], mapbuttons: [Bitmap], arrows: Bitmap, prevpage: Bitmap, nextpage: Bitmap, back: Bitmap, next: Bitmap, mapname: Text, item_null: Bitmap }
    fn buf(&self, a: u16, b: u16) -> CString {
        match a {
            0 => cstr(&self.picname[b as usize]),
            _ => cstr(&self.mapnamebuffer),
        }
    }
}

static gametype_items: [&CStr; 4] = [c"Free For All", c"Team Deathmatch", c"Tournament", c"Capture the Flag"];

static gametype_remap: [c_int; 4] = [GT_FFA, GT_TEAM, GT_TOURNAMENT, GT_CTF];
static gametype_remap2: [c_int; 5] = [0, 2, 0, 1, 3];

// use ui_servers2.c definition (punkbuster_items)

/*
=================
GametypeBits
=================
*/
fn GametypeBits(string: &CStr) -> c_int {
    let mut bits: c_int = 0;
    let mut p: Option<&[c_char]> = Some(&chars(string));
    loop {
        let token = COM_ParseExt(&mut p, false);
        if token.is_empty() {
            break;
        }

        if Q_stricmp(&token, c"ffa") == 0 {
            bits |= 1 << GT_FFA;
            continue;
        }

        if Q_stricmp(&token, c"tourney") == 0 {
            bits |= 1 << GT_TOURNAMENT;
            continue;
        }

        if Q_stricmp(&token, c"single") == 0 {
            bits |= 1 << GT_SINGLE_PLAYER;
            continue;
        }

        if Q_stricmp(&token, c"team") == 0 {
            bits |= 1 << GT_TEAM;
            continue;
        }

        if Q_stricmp(&token, c"ctf") == 0 {
            bits |= 1 << GT_CTF;
            continue;
        }
    }

    bits
}

/*
=================
StartServer_Update
=================
*/
fn StartServer_Update(s: &mut startserver_t) {
    let top = s.page.wrapping_mul(MAX_MAPSPERPAGE);

    let mut i: c_int = 0;
    while i < MAX_MAPSPERPAGE {
        if top.wrapping_add(i) >= s.nummaps {
            break;
        }

        let iu = i as usize;
        com_sprintf!(&mut s.picname[iu], c"levelshots/%s", cstr(&s.maplist[(top + i) as usize]));

        s.mappics[iu].generic.flags &= !QMF_HIGHLIGHT;
        s.mappics[iu].generic.name = ItemStr::Buf(0, iu as u16);
        s.mappics[iu].shader = 0;

        // reset
        s.mapbuttons[iu].generic.flags |= QMF_PULSEIFFOCUS;
        s.mapbuttons[iu].generic.flags &= !QMF_INACTIVE;
        i += 1;
    }

    while i < MAX_MAPSPERPAGE {
        let iu = i as usize;
        s.mappics[iu].generic.flags &= !QMF_HIGHLIGHT;
        s.mappics[iu].generic.name = ItemStr::None;
        s.mappics[iu].shader = 0;

        // disable
        s.mapbuttons[iu].generic.flags &= !QMF_PULSEIFFOCUS;
        s.mapbuttons[iu].generic.flags |= QMF_INACTIVE;
        i += 1;
    }

    // no servers to start
    if s.nummaps == 0 {
        s.next.generic.flags |= QMF_INACTIVE;

        // set the map name
        Q_strncpyz(&mut s.mapnamebuffer, c"NO MAPS FOUND");
    } else {
        // set the highlight
        s.next.generic.flags &= !QMF_INACTIVE;
        i = s.currentmap.wrapping_sub(top);
        if i >= 0 && i < MAX_MAPSPERPAGE {
            s.mappics[i as usize].generic.flags |= QMF_HIGHLIGHT;
            s.mapbuttons[i as usize].generic.flags &= !QMF_PULSEIFFOCUS;
        }

        // set the map name
        Q_strncpyz(&mut s.mapnamebuffer, &cstr(&s.maplist[s.currentmap as usize]));
    }

    Q_strupr(&mut s.mapnamebuffer);
}

/*
=================
StartServer_MapEvent
=================
*/
fn StartServer_MapEvent(_ui: &mut Ui, m: &mut dyn MenuItems, ptr: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    let id = m.common(ptr).id;
    let s_startserver = m.state::<startserver_t>();
    s_startserver.currentmap = s_startserver.page.wrapping_mul(MAX_MAPSPERPAGE).wrapping_add(id - ID_PICTURES);
    StartServer_Update(s_startserver);
}

/*
=================
StartServer_GametypeEvent
=================
*/
fn StartServer_GametypeEvent(ui: &mut Ui, m: &mut dyn MenuItems, _ptr: ItemId, event: c_int) {
    StartServer_Gametype(ui, m.state::<startserver_t>(), event);
}

/// StartServer_GametypeEvent on the menu's state (the init calls it before
/// the menu is up)
fn StartServer_Gametype(ui: &mut Ui, s: &mut startserver_t, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    let count = UI_GetNumArenas(ui);
    s.nummaps = 0;
    let remap = gametype_remap[s.gametype.curvalue as usize];
    let mut matchbits: c_int = 1 << remap;
    if remap == GT_FFA {
        matchbits |= 1 << GT_SINGLE_PLAYER;
    }
    for i in 0..count {
        // (the C reads the NULL of a missing arena; its info is empty here)
        let info = UI_GetArenaInfoByNumber(ui, i).unwrap_or_default();

        let gamebits = GametypeBits(&Info_ValueForKey(&info, c"type"));
        if gamebits & matchbits == 0 {
            continue;
        }

        // (the C writes past maplist beyond MAX_SERVERMAPS maps)
        if s.nummaps as usize >= MAX_SERVERMAPS {
            break;
        }
        Q_strncpyz(&mut s.maplist[s.nummaps as usize], &Info_ValueForKey(&info, c"map"));
        Q_strupr(&mut s.maplist[s.nummaps as usize]);
        s.nummaps += 1;
    }
    s.maxpages = (s.nummaps + MAX_MAPSPERPAGE - 1) / MAX_MAPSPERPAGE;
    s.page = 0;
    s.currentmap = 0;

    StartServer_Update(s);
}

/*
=================
StartServer_MenuEvent
=================
*/
fn StartServer_MenuEvent(ui: &mut Ui, m: &mut dyn MenuItems, ptr: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    let id = m.common(ptr).id;
    let s = m.state::<startserver_t>();
    match id {
        ID_PREVPAGE => {
            if s.page > 0 {
                s.page -= 1;
                StartServer_Update(s);
            }
        }

        ID_NEXTPAGE => {
            if s.page < s.maxpages - 1 {
                s.page += 1;
                StartServer_Update(s);
            }
        }

        ID_STARTSERVERNEXT => {
            trap_Cvar_SetValue(c"g_gameType", gametype_remap[s.gametype.curvalue as usize] as f32);
            UI_ServerOptionsMenu(ui, s, s.multiplayer);
        }

        ID_STARTSERVERBACK => UI_PopMenu(ui),
        _ => {}
    }
}

/*
===============
StartServer_LevelshotDraw
===============
*/
fn StartServer_LevelshotDraw(ui: &mut Ui, m: &mut dyn MenuItems, self_: ItemId) {
    let s_startserver = m.state::<startserver_t>();
    let page = s_startserver.page;
    let b = &mut s_startserver.mappics[self_.index as usize];

    if let ItemStr::None = b.generic.name {
        return;
    }

    if b.shader == 0 {
        b.shader = trap_R_RegisterShaderNoMip(&cstr(&s_startserver.picname[self_.index as usize]));
        if b.shader == 0 {
            if let Some(errorpic) = b.errorpic {
                b.shader = trap_R_RegisterShaderNoMip(errorpic);
            }
        }
    }

    if let Some(focuspic) = b.focuspic {
        if b.focusshader == 0 {
            b.focusshader = trap_R_RegisterShaderNoMip(focuspic);
        }
    }

    let mut x = b.generic.x;
    let mut y = b.generic.y;
    let mut w = b.width;
    let mut h = b.height;
    if b.shader != 0 {
        UI_DrawHandlePic(ui, x as f32, y as f32, w as f32, h as f32, b.shader);
    }

    x = b.generic.x;
    y = b.generic.y + b.height;
    UI_FillRect(ui, x as f32, y as f32, b.width as f32, 28.0, &colorBlack);

    x += b.width / 2;
    y += 4;
    let n = page * MAX_MAPSPERPAGE + b.generic.id - ID_PICTURES;
    UI_DrawString(ui, x, y, &cstr(&s_startserver.maplist[n as usize]), UI_CENTER | UI_SMALLFONT, &color_orange);

    x = b.generic.x;
    y = b.generic.y;
    w = b.width;
    h = b.height + 28;
    if b.generic.flags & QMF_HIGHLIGHT != 0 {
        UI_DrawHandlePic(ui, x as f32, y as f32, w as f32, h as f32, b.focusshader);
    }
}

/// A bitmap button at the bottom of the start server or server options menu.
fn GameServer_Button(
    b: &mut menubitmap_s,
    name: &'static CStr,
    flags: c_uint,
    callback: ItemCallback,
    id: c_int,
    x: c_int,
    y: c_int,
    focuspic: &'static CStr,
) {
    b.generic.type_ = MTYPE_BITMAP;
    b.generic.name = ItemStr::Static(name);
    b.generic.flags = flags;
    b.generic.callback = Some(callback);
    b.generic.id = id;
    b.generic.x = x;
    b.generic.y = y;
    b.width = 128;
    b.height = 64;
    b.focuspic = Some(focuspic);
}

/*
=================
StartServer_MenuInit
=================
*/
fn StartServer_MenuInit(ui: &mut Ui) -> Box<startserver_t> {
    // zero set all our globals
    let mut s_startserver_box: Box<startserver_t> = Box::new(q3zero::zeroed());
    let s = &mut *s_startserver_box;

    StartServer_Cache(ui, s);

    s.menu.wrapAround = qtrue;
    s.menu.fullscreen = qtrue;

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = ItemStr::Static(c"GAME SERVER");
    s.banner.color = Some(&color_white);
    s.banner.style = UI_CENTER;

    s.framel.generic.type_ = MTYPE_BITMAP;
    s.framel.generic.name = ItemStr::Static(GAMESERVER_FRAMEL);
    s.framel.generic.flags = QMF_INACTIVE;
    s.framel.generic.x = 0;
    s.framel.generic.y = 78;
    s.framel.width = 256;
    s.framel.height = 329;

    s.framer.generic.type_ = MTYPE_BITMAP;
    s.framer.generic.name = ItemStr::Static(GAMESERVER_FRAMER);
    s.framer.generic.flags = QMF_INACTIVE;
    s.framer.generic.x = 376;
    s.framer.generic.y = 76;
    s.framer.width = 256;
    s.framer.height = 334;

    s.gametype.generic.type_ = MTYPE_SPINCONTROL;
    s.gametype.generic.name = ItemStr::Static(c"Game Type:");
    s.gametype.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    s.gametype.generic.callback = Some(StartServer_GametypeEvent);
    s.gametype.generic.id = ID_GAMETYPE;
    s.gametype.generic.x = 320 - 24;
    s.gametype.generic.y = 368;
    s.gametype.itemnames = ItemNames::Static(&gametype_items);

    for i in 0..MAX_MAPSPERPAGE {
        let x = (i % MAX_MAPCOLS) * (128 + 8) + 188;
        let y = (i / MAX_MAPROWS) * (128 + 8) + 96;

        let p = &mut s.mappics[i as usize];
        p.generic.type_ = MTYPE_BITMAP;
        p.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
        p.generic.x = x;
        p.generic.y = y;
        p.generic.id = ID_PICTURES + i;
        p.width = 128;
        p.height = 96;
        p.focuspic = Some(GAMESERVER_SELECTED);
        p.errorpic = Some(GAMESERVER_UNKNOWNMAP);
        p.generic.ownerdraw = Some(StartServer_LevelshotDraw);

        let b = &mut s.mapbuttons[i as usize];
        b.generic.type_ = MTYPE_BITMAP;
        b.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_NODEFAULTINIT;
        b.generic.id = ID_PICTURES + i;
        b.generic.callback = Some(StartServer_MapEvent);
        b.generic.x = x - 30;
        b.generic.y = y - 32;
        b.width = 256;
        b.height = 248;
        b.generic.left = x;
        b.generic.top = y;
        b.generic.right = x + 128;
        b.generic.bottom = y + 128;
        b.focuspic = Some(GAMESERVER_SELECT);
    }

    s.arrows.generic.type_ = MTYPE_BITMAP;
    s.arrows.generic.name = ItemStr::Static(GAMESERVER_ARROWS);
    s.arrows.generic.flags = QMF_INACTIVE;
    s.arrows.generic.x = 260;
    s.arrows.generic.y = 400;
    s.arrows.width = 128;
    s.arrows.height = 32;

    s.prevpage.generic.type_ = MTYPE_BITMAP;
    s.prevpage.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.prevpage.generic.callback = Some(StartServer_MenuEvent);
    s.prevpage.generic.id = ID_PREVPAGE;
    s.prevpage.generic.x = 260;
    s.prevpage.generic.y = 400;
    s.prevpage.width = 64;
    s.prevpage.height = 32;
    s.prevpage.focuspic = Some(GAMESERVER_ARROWSL);

    s.nextpage.generic.type_ = MTYPE_BITMAP;
    s.nextpage.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.nextpage.generic.callback = Some(StartServer_MenuEvent);
    s.nextpage.generic.id = ID_NEXTPAGE;
    s.nextpage.generic.x = 321;
    s.nextpage.generic.y = 400;
    s.nextpage.width = 64;
    s.nextpage.height = 32;
    s.nextpage.focuspic = Some(GAMESERVER_ARROWSR);

    s.mapname.generic.type_ = MTYPE_PTEXT;
    s.mapname.generic.flags = QMF_CENTER_JUSTIFY | QMF_INACTIVE;
    s.mapname.generic.x = 320;
    s.mapname.generic.y = 440;
    s.mapname.string = ItemStr::Buf(1, 0);
    s.mapname.style = UI_CENTER | UI_BIGFONT;
    s.mapname.color = Some(&text_color_normal);

    GameServer_Button(
        &mut s.back,
        GAMESERVER_BACK0,
        QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS,
        StartServer_MenuEvent,
        ID_STARTSERVERBACK,
        0,
        480 - 64,
        GAMESERVER_BACK1,
    );

    GameServer_Button(
        &mut s.next,
        GAMESERVER_NEXT0,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        StartServer_MenuEvent,
        ID_STARTSERVERNEXT,
        640,
        480 - 64,
        GAMESERVER_NEXT1,
    );

    s.item_null.generic.type_ = MTYPE_BITMAP;
    s.item_null.generic.flags = QMF_LEFT_JUSTIFY | QMF_MOUSEONLY | QMF_SILENT;
    s.item_null.generic.x = 0;
    s.item_null.generic.y = 0;
    s.item_null.width = 640;
    s.item_null.height = 480;

    Menu_AddItem(s, startserver_t::banner);
    Menu_AddItem(s, startserver_t::framel);
    Menu_AddItem(s, startserver_t::framer);

    Menu_AddItem(s, startserver_t::gametype);
    for i in 0..MAX_MAPSPERPAGE as usize {
        Menu_AddItem(s, startserver_t::mappics.at(i));
        Menu_AddItem(s, startserver_t::mapbuttons.at(i));
    }

    Menu_AddItem(s, startserver_t::arrows);
    Menu_AddItem(s, startserver_t::prevpage);
    Menu_AddItem(s, startserver_t::nextpage);
    Menu_AddItem(s, startserver_t::back);
    Menu_AddItem(s, startserver_t::next);
    Menu_AddItem(s, startserver_t::mapname);
    Menu_AddItem(s, startserver_t::item_null);

    StartServer_Gametype(ui, s, QM_ACTIVATED);

    s_startserver_box
}

/*
=================
StartServer_Cache
=================
*/
pub fn StartServer_Cache(ui: &mut Ui, s_startserver: &mut startserver_t) {
    let mut picname: [c_char; 64] = [0; 64];

    trap_R_RegisterShaderNoMip(GAMESERVER_BACK0);
    trap_R_RegisterShaderNoMip(GAMESERVER_BACK1);
    trap_R_RegisterShaderNoMip(GAMESERVER_NEXT0);
    trap_R_RegisterShaderNoMip(GAMESERVER_NEXT1);
    trap_R_RegisterShaderNoMip(GAMESERVER_FRAMEL);
    trap_R_RegisterShaderNoMip(GAMESERVER_FRAMER);
    trap_R_RegisterShaderNoMip(GAMESERVER_SELECT);
    trap_R_RegisterShaderNoMip(GAMESERVER_SELECTED);
    trap_R_RegisterShaderNoMip(GAMESERVER_UNKNOWNMAP);
    trap_R_RegisterShaderNoMip(GAMESERVER_ARROWS);
    trap_R_RegisterShaderNoMip(GAMESERVER_ARROWSL);
    trap_R_RegisterShaderNoMip(GAMESERVER_ARROWSR);

    let precache: qboolean = c_ftoi(trap_Cvar_VariableValue(c"com_buildscript")) as qboolean;

    // (the C writes past maplist beyond MAX_SERVERMAPS maps)
    s_startserver.nummaps = UI_GetNumArenas(ui).min(MAX_SERVERMAPS as c_int);

    for i in 0..s_startserver.nummaps {
        // (the C reads the NULL of a missing arena; its info is empty here)
        let info = UI_GetArenaInfoByNumber(ui, i).unwrap_or_default();

        let iu = i as usize;
        Q_strncpyz(&mut s_startserver.maplist[iu], &Info_ValueForKey(&info, c"map"));
        Q_strupr(&mut s_startserver.maplist[iu]);
        // (the C's mapGamebits, set and never read, are gone)

        if precache != 0 {
            com_sprintf!(&mut picname, c"levelshots/%s", cstr(&s_startserver.maplist[iu]));
            trap_R_RegisterShaderNoMip(&cstr(&picname));
        }
    }

    s_startserver.maxpages = (s_startserver.nummaps + MAX_MAPSPERPAGE - 1) / MAX_MAPSPERPAGE;
}

/*
=================
UI_StartServerMenu
=================
*/
pub fn UI_StartServerMenu(ui: &mut Ui, multiplayer: qboolean) {
    let mut s_startserver_box = StartServer_MenuInit(ui);
    s_startserver_box.multiplayer = multiplayer;
    UI_PushMenu(ui, Menu::from(s_startserver_box));
}

/*
=============================================================================

SERVER OPTIONS MENU *****

=============================================================================
*/

const ID_PLAYER_TYPE: c_int = 20;
const ID_MAXCLIENTS: c_int = 21;
const ID_DEDICATED: c_int = 22;
const ID_GO: c_int = 23;
const ID_BACK: c_int = 24;

const PLAYER_SLOTS: c_int = 12;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct serveroptions_t {
    pub menu: menuframework_s,
    /// ServerOptions_SetMenuItems' picname
    picname: [c_char; 64],

    banner: menutext_s,

    mappic: menubitmap_s,
    picframe: menubitmap_s,

    dedicated: menulist_s,
    timelimit: menufield_s,
    fraglimit: menufield_s,
    flaglimit: menufield_s,
    friendlyfire: menuradiobutton_s,
    hostname: menufield_s,
    pure: menuradiobutton_s,
    botSkill: menulist_s,

    player0: menutext_s,
    playerType: [menulist_s; PLAYER_SLOTS as usize],
    playerName: [menutext_s; PLAYER_SLOTS as usize],
    playerTeam: [menulist_s; PLAYER_SLOTS as usize],

    go: menubitmap_s,
    next: menubitmap_s,
    back: menubitmap_s,

    multiplayer: qboolean,
    gametype: c_int,
    mapnamebuffer: [c_char; 32],
    playerNameBuffers: [[c_char; 16]; PLAYER_SLOTS as usize],

    newBot: qboolean,
    newBotIndex: c_int,
    newBotName: [c_char; 16],

    punkbuster: menulist_s,
}
q3zero::zeroable!(serveroptions_t);
menu_items! { serveroptions_t { banner: Text, mappic: Bitmap, picframe: Bitmap, dedicated: List, timelimit: Field, fraglimit: Field, flaglimit: Field, friendlyfire: RadioButton, hostname: Field, pure: RadioButton, botSkill: List, player0: Text, playerType: [List], playerName: [Text], playerTeam: [List], go: Bitmap, next: Bitmap, back: Bitmap, punkbuster: List }
    fn buf(&self, a: u16, b: u16) -> CString {
        match a {
            0 => cstr(&self.playerNameBuffers[b as usize]),
            _ => cstr(&self.picname),
        }
    }
}

static dedicated_list: [&CStr; 3] = [c"No", c"LAN", c"Internet"];

static playerType_list: [&CStr; 3] = [c"Open", c"Bot", c"----"];

static playerTeam_list: [&CStr; 2] = [c"Blue", c"Red"];

static botSkill_list: [&CStr; 5] = [c"I Can Win", c"Bring It On", c"Hurt Me Plenty", c"Hardcore", c"Nightmare!"];

/*
=================
BotAlreadySelected
=================
*/
fn BotAlreadySelected(s: &serveroptions_t, checkName: &CStr) -> qboolean {
    for n in 1..PLAYER_SLOTS as usize {
        if s.playerType[n].curvalue != 1 {
            continue;
        }
        if s.gametype >= GT_TEAM && s.playerTeam[n].curvalue != s.playerTeam[s.newBotIndex as usize].curvalue {
            continue;
        }
        if Q_stricmp(checkName, &cstr(&s.playerNameBuffers[n])) == 0 {
            return qtrue;
        }
    }
    qfalse
}

/*
=================
ServerOptions_Start
=================
*/
fn ServerOptions_Start(s: &serveroptions_t, s_startserver: &startserver_t) {
    let mut buf: [c_char; 64] = [0; 64];

    let timelimit = atoi(&cstr(&s.timelimit.field.buffer));
    let fraglimit = atoi(&cstr(&s.fraglimit.field.buffer));
    let flaglimit = atoi(&cstr(&s.flaglimit.field.buffer));
    let dedicated = s.dedicated.curvalue;
    let friendlyfire = s.friendlyfire.curvalue;
    let pure = s.pure.curvalue;
    let skill = s.botSkill.curvalue + 1;

    //set maxclients
    let mut maxclients: c_int = 0;
    for n in 0..PLAYER_SLOTS as usize {
        if s.playerType[n].curvalue == 2 {
            continue;
        }
        if s.playerType[n].curvalue == 1 && s.playerNameBuffers[n][0] == 0 {
            continue;
        }
        maxclients += 1;
    }

    match s.gametype {
        GT_TOURNAMENT => {
            trap_Cvar_SetValue(c"ui_tourney_fraglimit", fraglimit as f32);
            trap_Cvar_SetValue(c"ui_tourney_timelimit", timelimit as f32);
        }

        GT_TEAM => {
            trap_Cvar_SetValue(c"ui_team_fraglimit", fraglimit as f32);
            trap_Cvar_SetValue(c"ui_team_timelimit", timelimit as f32);
            trap_Cvar_SetValue(c"ui_team_friendlt", friendlyfire as f32);
        }

        GT_CTF => {
            trap_Cvar_SetValue(c"ui_ctf_fraglimit", fraglimit as f32);
            trap_Cvar_SetValue(c"ui_ctf_timelimit", timelimit as f32);
            trap_Cvar_SetValue(c"ui_ctf_friendlt", friendlyfire as f32);
        }

        // GT_FFA and default
        _ => {
            trap_Cvar_SetValue(c"ui_ffa_fraglimit", fraglimit as f32);
            trap_Cvar_SetValue(c"ui_ffa_timelimit", timelimit as f32);
        }
    }

    trap_Cvar_SetValue(c"sv_maxclients", Com_Clamp(0.0, 12.0, maxclients as f32));
    trap_Cvar_SetValue(c"dedicated", Com_Clamp(0.0, 2.0, dedicated as f32));
    trap_Cvar_SetValue(c"timelimit", Com_Clamp(0.0, timelimit as f32, timelimit as f32));
    trap_Cvar_SetValue(c"fraglimit", Com_Clamp(0.0, fraglimit as f32, fraglimit as f32));
    trap_Cvar_SetValue(c"capturelimit", Com_Clamp(0.0, flaglimit as f32, flaglimit as f32));
    trap_Cvar_SetValue(c"g_friendlyfire", friendlyfire as f32);
    trap_Cvar_SetValue(c"sv_pure", pure as f32);
    trap_Cvar_Set(c"sv_hostname", &cstr(&s.hostname.field.buffer));

    trap_Cvar_SetValue(c"sv_punkbuster", s.punkbuster.curvalue as f32);

    // the wait commands will allow the dedicated to take effect
    trap_Cmd_ExecuteText(
        EXEC_APPEND as c_int,
        &va!(c"wait ; wait ; map %s\n", cstr(&s_startserver.maplist[s_startserver.currentmap as usize])),
    );

    // add bots
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"wait 3\n");
    for n in 1..PLAYER_SLOTS as usize {
        if s.playerType[n].curvalue != 1 {
            continue;
        }
        if s.playerNameBuffers[n][0] == 0 {
            continue;
        }
        if s.playerNameBuffers[n][0] == b'-' as c_char {
            continue;
        }
        if s.gametype >= GT_TEAM {
            com_sprintf!(
                &mut buf,
                c"addbot %s %i %s\n",
                cstr(&s.playerNameBuffers[n]),
                skill,
                playerTeam_list[s.playerTeam[n].curvalue as usize],
            );
        } else {
            com_sprintf!(&mut buf, c"addbot %s %i\n", cstr(&s.playerNameBuffers[n]), skill);
        }
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &cstr(&buf));
    }

    // set player's team
    if dedicated == 0 && s.gametype >= GT_TEAM {
        trap_Cmd_ExecuteText(
            EXEC_APPEND as c_int,
            &va!(c"wait 5; team %s\n", playerTeam_list[s.playerTeam[0].curvalue as usize]),
        );
    }
}

/*
=================
ServerOptions_InitPlayerItems
=================
*/
fn ServerOptions_InitPlayerItems(s: &mut serveroptions_t) {
    // init types
    let v = if s.multiplayer != 0 {
        0 // open
    } else {
        1 // bot
    };

    for n in 0..PLAYER_SLOTS as usize {
        s.playerType[n].curvalue = v;
    }

    if s.multiplayer != 0 && s.gametype < GT_TEAM {
        for n in 8..PLAYER_SLOTS as usize {
            s.playerType[n].curvalue = 2;
        }
    }

    // if not a dedicated server, first slot is reserved for the human on the server
    if s.dedicated.curvalue == 0 {
        // human
        s.playerType[0].generic.flags |= QMF_INACTIVE;
        s.playerType[0].curvalue = 0;
        trap_Cvar_VariableStringBuffer(c"name", &mut s.playerNameBuffers[0]);
        Q_CleanStr(&mut s.playerNameBuffers[0]);
    }

    // init teams
    if s.gametype >= GT_TEAM {
        let mut n = 0;
        while n < (PLAYER_SLOTS / 2) as usize {
            s.playerTeam[n].curvalue = 0;
            n += 1;
        }
        while n < PLAYER_SLOTS as usize {
            s.playerTeam[n].curvalue = 1;
            n += 1;
        }
    } else {
        for n in 0..PLAYER_SLOTS as usize {
            s.playerTeam[n].generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
        }
    }
}

/*
=================
ServerOptions_SetPlayerItems
=================
*/
fn ServerOptions_SetPlayerItems(s: &mut serveroptions_t) {
    let start: usize;

    // types
    //	for( n = 0; n < PLAYER_SLOTS; n++ ) {
    //		if( (!s_serveroptions.multiplayer) && (n > 0) && (s_serveroptions.playerType[n].curvalue == 0) ) {
    //			s_serveroptions.playerType[n].curvalue = 1;
    //		}
    //	}

    // names
    if s.dedicated.curvalue == 0 {
        s.player0.string = ItemStr::Static(c"Human");
        s.playerName[0].generic.flags &= !QMF_HIDDEN;

        start = 1;
    } else {
        s.player0.string = ItemStr::Static(c"Open");
        start = 0;
    }
    for n in start..PLAYER_SLOTS as usize {
        if s.playerType[n].curvalue == 1 {
            s.playerName[n].generic.flags &= !(QMF_INACTIVE | QMF_HIDDEN);
        } else {
            s.playerName[n].generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
        }
    }

    // teams
    if s.gametype < GT_TEAM {
        return;
    }
    for n in start..PLAYER_SLOTS as usize {
        if s.playerType[n].curvalue == 2 {
            s.playerTeam[n].generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
        } else {
            s.playerTeam[n].generic.flags &= !(QMF_INACTIVE | QMF_HIDDEN);
        }
    }
}

/*
=================
ServerOptions_Event
=================
*/
fn ServerOptions_Event(ui: &mut Ui, m: &mut dyn MenuItems, ptr: ItemId, event: c_int) {
    let id = m.common(ptr).id;
    let s_serveroptions = m.state::<serveroptions_t>();
    match id {
        //if( event != QM_ACTIVATED && event != QM_LOSTFOCUS) {
        //	return;
        //}
        ID_PLAYER_TYPE => {
            if event == QM_ACTIVATED {
                ServerOptions_SetPlayerItems(s_serveroptions);
            }
        }

        ID_MAXCLIENTS | ID_DEDICATED => ServerOptions_SetPlayerItems(s_serveroptions),

        ID_GO => {
            if event == QM_ACTIVATED {
                ui.with_menu::<startserver_t, _>(|_, s_startserver| ServerOptions_Start(s_serveroptions, s_startserver));
            }
        }

        ID_STARTSERVERNEXT => {}

        ID_BACK => {
            if event == QM_ACTIVATED {
                UI_PopMenu(ui);
            }
        }
        _ => {}
    }
}

fn ServerOptions_PlayerNameEvent(ui: &mut Ui, m: &mut dyn MenuItems, ptr: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    let n = m.common(ptr).id;
    let s_serveroptions = m.state::<serveroptions_t>();
    s_serveroptions.newBotIndex = n;
    UI_BotSelectMenu(ui, s_serveroptions, &cstr(&s_serveroptions.playerNameBuffers[n as usize]));
}

/*
=================
ServerOptions_StatusBar
=================
*/
fn ServerOptions_StatusBar(ui: &mut Ui, _m: &mut dyn MenuItems, _ptr: ItemId) {
    UI_DrawString(ui, 320, 440, c"0 = NO LIMIT", UI_CENTER | UI_SMALLFONT, &colorWhite);
}

/*
===============
ServerOptions_LevelshotDraw
===============
*/
fn ServerOptions_LevelshotDraw(ui: &mut Ui, m: &mut dyn MenuItems, self_: ItemId) {
    let s = m.state::<serveroptions_t>();

    // strange place for this, but it works
    if s.newBot != 0 {
        let newBotName = s.newBotName;
        Q_strncpyz(&mut s.playerNameBuffers[s.newBotIndex as usize], &cstr(&newBotName));
        s.newBot = qfalse;
    }

    Bitmap_Draw(ui, m, self_);

    let s = m.state::<serveroptions_t>();
    let b = s.mappic;

    let mut x = b.generic.x;
    let mut y = b.generic.y + b.height;
    UI_FillRect(ui, x as f32, y as f32, b.width as f32, 40.0, &colorBlack);

    x += b.width / 2;
    y += 4;
    UI_DrawString(ui, x, y, &cstr(&s.mapnamebuffer), UI_CENTER | UI_SMALLFONT, &color_orange);

    y += SMALLCHAR_HEIGHT;
    // (the C reads past gametype_remap2 for the unused game type 5)
    let remap2 = gametype_remap2.get(s.gametype as usize).copied().unwrap_or(0);
    UI_DrawString(ui, x, y, gametype_items[remap2 as usize], UI_CENTER | UI_SMALLFONT, &color_orange);
}

fn ServerOptions_InitBotNames(ui: &mut Ui, s: &mut serveroptions_t) {
    let mut bots: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    if s.gametype >= GT_TEAM {
        Q_strncpyz(&mut s.playerNameBuffers[1], c"grunt");
        Q_strncpyz(&mut s.playerNameBuffers[2], c"major");
        if s.gametype == GT_TEAM {
            Q_strncpyz(&mut s.playerNameBuffers[3], c"visor");
        } else {
            s.playerType[3].curvalue = 2;
        }
        s.playerType[4].curvalue = 2;
        s.playerType[5].curvalue = 2;

        Q_strncpyz(&mut s.playerNameBuffers[6], c"sarge");
        Q_strncpyz(&mut s.playerNameBuffers[7], c"grunt");
        Q_strncpyz(&mut s.playerNameBuffers[8], c"major");
        if s.gametype == GT_TEAM {
            Q_strncpyz(&mut s.playerNameBuffers[9], c"visor");
        } else {
            s.playerType[9].curvalue = 2;
        }
        s.playerType[10].curvalue = 2;
        s.playerType[11].curvalue = 2;

        return;
    }

    let mut count: c_int = 1; // skip the first slot, reserved for a human

    // get info for this map
    // (the C reads the NULL of a missing arena; its info is empty here)
    let arenaInfo = UI_GetArenaInfoByMap(ui, &cstr(&s.mapnamebuffer)).unwrap_or_default();

    // get the bot info - we'll seed with them if any are listed
    Q_strncpyz(&mut bots, &Info_ValueForKey(&arenaInfo, c"bots"));
    let mut p = 0usize;
    while bots[p] != 0 && count < PLAYER_SLOTS {
        //skip spaces
        while bots[p] != 0 && bots[p] == b' ' as c_char {
            p += 1;
        }
        // (the C's `if( !p ) break;` tests the pointer, never null)

        // mark start of bot name
        let bot = p;

        // skip until space of null
        while bots[p] != 0 && bots[p] != b' ' as c_char {
            p += 1;
        }
        if bots[p] != 0 {
            bots[p] = 0;
            p += 1;
        }

        let botInfo = UI_GetBotInfoByName(ui, &cstr(&bots[bot..])).unwrap_or_default();
        let name = Info_ValueForKey(&botInfo, c"name");

        Q_strncpyz(&mut s.playerNameBuffers[count as usize], &name);
        count += 1;
    }

    // set the rest of the bot slots to "---"
    for n in count..PLAYER_SLOTS {
        Q_strncpyz(&mut s.playerNameBuffers[n as usize], c"--------");
    }

    // pad up to #8 as open slots
    while count < 8 {
        s.playerType[count as usize].curvalue = 0;
        count += 1;
    }

    // close off the rest by default
    while count < PLAYER_SLOTS {
        if s.playerType[count as usize].curvalue == 1 {
            s.playerType[count as usize].curvalue = 2;
        }
        count += 1;
    }
}

/*
=================
ServerOptions_SetMenuItems
=================
*/
fn ServerOptions_SetMenuItems(ui: &mut Ui, s: &mut serveroptions_t, s_startserver: &startserver_t) {
    fn limit(buffer: &mut [c_char], max: f32, cvar: &CStr) {
        com_sprintf!(&mut buffer[..4], c"%i", c_ftoi(Com_Clamp(0.0, max, trap_Cvar_VariableValue(cvar))));
    }

    match s.gametype {
        GT_TOURNAMENT => {
            limit(&mut s.fraglimit.field.buffer, 999.0, c"ui_tourney_fraglimit");
            limit(&mut s.timelimit.field.buffer, 999.0, c"ui_tourney_timelimit");
        }

        GT_TEAM => {
            limit(&mut s.fraglimit.field.buffer, 999.0, c"ui_team_fraglimit");
            limit(&mut s.timelimit.field.buffer, 999.0, c"ui_team_timelimit");
            s.friendlyfire.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"ui_team_friendly")));
        }

        GT_CTF => {
            limit(&mut s.flaglimit.field.buffer, 100.0, c"ui_ctf_capturelimit");
            limit(&mut s.timelimit.field.buffer, 999.0, c"ui_ctf_timelimit");
            s.friendlyfire.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"ui_ctf_friendly")));
        }

        // GT_FFA and default
        _ => {
            limit(&mut s.fraglimit.field.buffer, 999.0, c"ui_ffa_fraglimit");
            limit(&mut s.timelimit.field.buffer, 999.0, c"ui_ffa_timelimit");
        }
    }

    Q_strncpyz(&mut s.hostname.field.buffer, &UI_Cvar_VariableString(c"sv_hostname"));
    s.pure.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"sv_pure")));

    // set the map pic
    com_sprintf!(&mut s.picname, c"levelshots/%s", cstr(&s_startserver.maplist[s_startserver.currentmap as usize]));
    s.mappic.generic.name = ItemStr::Buf(1, 0);

    // set the map name
    // (the C's strcpy runs over a map name of 32 characters or more)
    Q_strncpyz(&mut s.mapnamebuffer, &cstr(&s_startserver.mapnamebuffer));
    Q_strupr(&mut s.mapnamebuffer);

    // get the player selections initialized
    ServerOptions_InitPlayerItems(s);
    ServerOptions_SetPlayerItems(s);

    // seed bot names
    ServerOptions_InitBotNames(ui, s);
    ServerOptions_SetPlayerItems(s);
}

/*
=================
PlayerName_Draw
=================
*/
fn PlayerName_Draw(ui: &mut Ui, m: &mut dyn MenuItems, item: ItemId) {
    let s = *m.item(item).text();
    let color: &vec4_t;

    let x = s.generic.x;
    let y = s.generic.y;

    let mut style = UI_SMALLFONT;
    let focus = m.frame().cursor == s.generic.menuPosition;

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

    // (UI_DrawString of a NULL string draws nothing)
    if let Some(name) = m.str(s.generic.name) {
        UI_DrawString(ui, x - SMALLCHAR_WIDTH, y, &name, style | UI_RIGHT, color);
    }
    if let Some(string) = m.str(s.string) {
        UI_DrawString(ui, x + SMALLCHAR_WIDTH, y, &string, style | UI_LEFT, color);
    }
}

/// A number field of the server options (frag, capture or time limit).
fn ServerOptions_Limit(f: &mut menufield_s, name: &'static CStr, y: c_int) {
    f.generic.type_ = MTYPE_FIELD;
    f.generic.name = ItemStr::Static(name);
    f.generic.flags = QMF_NUMBERSONLY | QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    f.generic.x = OPTIONS_X;
    f.generic.y = y;
    f.generic.statusbar = Some(ServerOptions_StatusBar);
    f.field.widthInChars = 3;
    f.field.maxchars = 3;
}

/*
=================
ServerOptions_MenuInit
=================
*/
const OPTIONS_X: c_int = 456;

fn ServerOptions_MenuInit(ui: &mut Ui, s_startserver: &startserver_t, multiplayer: qboolean) -> Box<serveroptions_t> {
    let mut s_serveroptions_box: Box<serveroptions_t> = Box::new(q3zero::zeroed());
    let s = &mut *s_serveroptions_box;
    s.multiplayer = multiplayer;
    s.gametype = c_ftoi(Com_Clamp(0.0, 5.0, trap_Cvar_VariableValue(c"g_gameType")));
    s.punkbuster.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"sv_punkbuster")));

    ServerOptions_Cache();

    s.menu.wrapAround = qtrue;
    s.menu.fullscreen = qtrue;

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = ItemStr::Static(c"GAME SERVER");
    s.banner.color = Some(&color_white);
    s.banner.style = UI_CENTER;

    s.mappic.generic.type_ = MTYPE_BITMAP;
    s.mappic.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.mappic.generic.x = 352;
    s.mappic.generic.y = 80;
    s.mappic.width = 160;
    s.mappic.height = 120;
    s.mappic.errorpic = Some(GAMESERVER_UNKNOWNMAP);
    s.mappic.generic.ownerdraw = Some(ServerOptions_LevelshotDraw);

    s.picframe.generic.type_ = MTYPE_BITMAP;
    s.picframe.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE | QMF_HIGHLIGHT;
    s.picframe.generic.x = 352 - 38;
    s.picframe.generic.y = 80 - 40;
    s.picframe.width = 320;
    s.picframe.height = 320;
    s.picframe.focuspic = Some(GAMESERVER_SELECT);

    let mut y = 272;
    if s.gametype != GT_CTF {
        ServerOptions_Limit(&mut s.fraglimit, c"Frag Limit:", y);
    } else {
        ServerOptions_Limit(&mut s.flaglimit, c"Capture Limit:", y);
    }

    y += BIGCHAR_HEIGHT + 2;
    ServerOptions_Limit(&mut s.timelimit, c"Time Limit:", y);

    if s.gametype >= GT_TEAM {
        y += BIGCHAR_HEIGHT + 2;
        s.friendlyfire.generic.type_ = MTYPE_RADIOBUTTON;
        s.friendlyfire.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
        s.friendlyfire.generic.x = OPTIONS_X;
        s.friendlyfire.generic.y = y;
        s.friendlyfire.generic.name = ItemStr::Static(c"Friendly Fire:");
    }

    y += BIGCHAR_HEIGHT + 2;
    s.pure.generic.type_ = MTYPE_RADIOBUTTON;
    s.pure.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    s.pure.generic.x = OPTIONS_X;
    s.pure.generic.y = y;
    s.pure.generic.name = ItemStr::Static(c"Pure Server:");

    if s.multiplayer != 0 {
        y += BIGCHAR_HEIGHT + 2;
        s.dedicated.generic.type_ = MTYPE_SPINCONTROL;
        s.dedicated.generic.id = ID_DEDICATED;
        s.dedicated.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
        s.dedicated.generic.callback = Some(ServerOptions_Event);
        s.dedicated.generic.x = OPTIONS_X;
        s.dedicated.generic.y = y;
        s.dedicated.generic.name = ItemStr::Static(c"Dedicated:");
        s.dedicated.itemnames = ItemNames::Static(&dedicated_list);
    }

    if s.multiplayer != 0 {
        y += BIGCHAR_HEIGHT + 2;
        s.hostname.generic.type_ = MTYPE_FIELD;
        s.hostname.generic.name = ItemStr::Static(c"Hostname:");
        s.hostname.generic.flags = QMF_SMALLFONT;
        s.hostname.generic.x = OPTIONS_X;
        s.hostname.generic.y = y;
        s.hostname.field.widthInChars = 18;
        s.hostname.field.maxchars = 64;
    }

    y += BIGCHAR_HEIGHT + 2;
    s.punkbuster.generic.type_ = MTYPE_SPINCONTROL;
    s.punkbuster.generic.name = ItemStr::Static(c"Punkbuster:");
    s.punkbuster.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    s.punkbuster.generic.id = 0;
    s.punkbuster.generic.x = OPTIONS_X;
    s.punkbuster.generic.y = y;
    s.punkbuster.itemnames = ItemNames::Static(&punkbuster_items);

    y = 80;
    let botSkillName = c"Bot Skill:  ";
    s.botSkill.generic.type_ = MTYPE_SPINCONTROL;
    s.botSkill.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    s.botSkill.generic.name = ItemStr::Static(botSkillName);
    s.botSkill.generic.x = (32 + (botSkillName.to_bytes().len() + 2).wrapping_mul(SMALLCHAR_WIDTH as usize)) as c_int;
    s.botSkill.generic.y = y;
    s.botSkill.itemnames = ItemNames::Static(&botSkill_list);
    s.botSkill.curvalue = 1;

    y += 2 * SMALLCHAR_HEIGHT;
    s.player0.generic.type_ = MTYPE_TEXT;
    s.player0.generic.flags = QMF_SMALLFONT;
    s.player0.generic.x = 32 + SMALLCHAR_WIDTH;
    s.player0.generic.y = y;
    s.player0.color = Some(&color_orange);
    s.player0.style = UI_LEFT | UI_SMALLFONT;

    for n in 0..PLAYER_SLOTS as usize {
        let t = &mut s.playerType[n];
        t.generic.type_ = MTYPE_SPINCONTROL;
        t.generic.flags = QMF_SMALLFONT;
        t.generic.id = ID_PLAYER_TYPE;
        t.generic.callback = Some(ServerOptions_Event);
        t.generic.x = 32;
        t.generic.y = y;
        t.itemnames = ItemNames::Static(&playerType_list);

        let p = &mut s.playerName[n];
        p.generic.type_ = MTYPE_TEXT;
        p.generic.flags = QMF_SMALLFONT;
        p.generic.x = 96;
        p.generic.y = y;
        p.generic.callback = Some(ServerOptions_PlayerNameEvent);
        p.generic.id = n as c_int;
        p.generic.ownerdraw = Some(PlayerName_Draw);
        p.color = Some(&color_orange);
        p.style = UI_SMALLFONT;
        p.string = ItemStr::Buf(0, n as u16);
        p.generic.top = p.generic.y;
        p.generic.bottom = p.generic.y + SMALLCHAR_HEIGHT;
        p.generic.left = p.generic.x - SMALLCHAR_HEIGHT / 2;
        p.generic.right = p.generic.x + 16 * SMALLCHAR_WIDTH;

        let m = &mut s.playerTeam[n];
        m.generic.type_ = MTYPE_SPINCONTROL;
        m.generic.flags = QMF_SMALLFONT;
        m.generic.x = 240;
        m.generic.y = y;
        m.itemnames = ItemNames::Static(&playerTeam_list);

        y += SMALLCHAR_HEIGHT + 4;
    }

    GameServer_Button(
        &mut s.back,
        GAMESERVER_BACK0,
        QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS,
        ServerOptions_Event,
        ID_BACK,
        0,
        480 - 64,
        GAMESERVER_BACK1,
    );

    GameServer_Button(
        &mut s.next,
        GAMESERVER_NEXT0,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_INACTIVE | QMF_GRAYED | QMF_HIDDEN,
        ServerOptions_Event,
        ID_STARTSERVERNEXT,
        640,
        480 - 64 - 72,
        GAMESERVER_NEXT1,
    );
    s.next.generic.statusbar = Some(ServerOptions_StatusBar);

    GameServer_Button(
        &mut s.go,
        GAMESERVER_FIGHT0,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ServerOptions_Event,
        ID_GO,
        640,
        480 - 64,
        GAMESERVER_FIGHT1,
    );

    Menu_AddItem(s, serveroptions_t::banner);

    Menu_AddItem(s, serveroptions_t::mappic);
    Menu_AddItem(s, serveroptions_t::picframe);

    Menu_AddItem(s, serveroptions_t::botSkill);
    Menu_AddItem(s, serveroptions_t::player0);
    for n in 0..PLAYER_SLOTS as usize {
        if n != 0 {
            Menu_AddItem(s, serveroptions_t::playerType.at(n));
        }
        Menu_AddItem(s, serveroptions_t::playerName.at(n));
        if s.gametype >= GT_TEAM {
            Menu_AddItem(s, serveroptions_t::playerTeam.at(n));
        }
    }

    if s.gametype != GT_CTF {
        Menu_AddItem(s, serveroptions_t::fraglimit);
    } else {
        Menu_AddItem(s, serveroptions_t::flaglimit);
    }
    Menu_AddItem(s, serveroptions_t::timelimit);
    if s.gametype >= GT_TEAM {
        Menu_AddItem(s, serveroptions_t::friendlyfire);
    }
    Menu_AddItem(s, serveroptions_t::pure);
    if s.multiplayer != 0 {
        Menu_AddItem(s, serveroptions_t::dedicated);
    }
    if s.multiplayer != 0 {
        Menu_AddItem(s, serveroptions_t::hostname);
    }

    Menu_AddItem(s, serveroptions_t::back);
    Menu_AddItem(s, serveroptions_t::next);
    Menu_AddItem(s, serveroptions_t::go);

    Menu_AddItem(s, serveroptions_t::punkbuster);

    ServerOptions_SetMenuItems(ui, s, s_startserver);

    s_serveroptions_box
}

/*
=================
ServerOptions_Cache
=================
*/
pub fn ServerOptions_Cache() {
    trap_R_RegisterShaderNoMip(GAMESERVER_BACK0);
    trap_R_RegisterShaderNoMip(GAMESERVER_BACK1);
    trap_R_RegisterShaderNoMip(GAMESERVER_FIGHT0);
    trap_R_RegisterShaderNoMip(GAMESERVER_FIGHT1);
    trap_R_RegisterShaderNoMip(GAMESERVER_SELECT);
    trap_R_RegisterShaderNoMip(GAMESERVER_UNKNOWNMAP);
}

/*
=================
UI_ServerOptionsMenu
=================
*/
fn UI_ServerOptionsMenu(ui: &mut Ui, s_startserver: &startserver_t, multiplayer: qboolean) {
    let s_serveroptions = ServerOptions_MenuInit(ui, s_startserver, multiplayer);
    UI_PushMenu(ui, Menu::from(s_serveroptions));
}

/*
=============================================================================

BOT SELECT MENU *****

=============================================================================
*/

const BOTSELECT_BACK0: &CStr = c"menu/art/back_0";
const BOTSELECT_BACK1: &CStr = c"menu/art/back_1";
const BOTSELECT_ACCEPT0: &CStr = c"menu/art/accept_0";
const BOTSELECT_ACCEPT1: &CStr = c"menu/art/accept_1";
const BOTSELECT_SELECT: &CStr = c"menu/art/opponents_select";
const BOTSELECT_SELECTED: &CStr = c"menu/art/opponents_selected";
const BOTSELECT_ARROWS: &CStr = c"menu/art/gs_arrows_0";
const BOTSELECT_ARROWSL: &CStr = c"menu/art/gs_arrows_l";
const BOTSELECT_ARROWSR: &CStr = c"menu/art/gs_arrows_r";

const PLAYERGRID_COLS: c_int = 4;
const PLAYERGRID_ROWS: c_int = 4;
const MAX_MODELSPERPAGE: c_int = PLAYERGRID_ROWS * PLAYERGRID_COLS;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct botSelectInfo_t {
    pub menu: menuframework_s,
    banner: menutext_s,

    pics: [menubitmap_s; MAX_MODELSPERPAGE as usize],
    picbuttons: [menubitmap_s; MAX_MODELSPERPAGE as usize],
    picnames: [menutext_s; MAX_MODELSPERPAGE as usize],

    arrows: menubitmap_s,
    left: menubitmap_s,
    right: menubitmap_s,

    go: menubitmap_s,
    back: menubitmap_s,

    numBots: c_int,
    modelpage: c_int,
    numpages: c_int,
    selectedmodel: c_int,
    sortedBotNums: [c_int; MAX_BOTS as usize],
    boticons: [[c_char; MAX_QPATH as usize]; MAX_MODELSPERPAGE as usize],
    botnames: [[c_char; 16]; MAX_MODELSPERPAGE as usize],
}
q3zero::zeroable!(botSelectInfo_t);
menu_items! { botSelectInfo_t { banner: Text, pics: [Bitmap], picbuttons: [Bitmap], picnames: [Text], arrows: Bitmap, left: Bitmap, right: Bitmap, go: Bitmap, back: Bitmap }
    fn buf(&self, a: u16, b: u16) -> CString {
        match a {
            0 => cstr(&self.boticons[b as usize]),
            _ => cstr(&self.botnames[b as usize]),
        }
    }
}

/*
=================
UI_BotSelectMenu_SortCompare
=================
*/
fn UI_BotSelectMenu_SortCompare(gi: &GameInfo, num1: c_int, num2: c_int) -> c_int {
    let info1 = gi.bot_info(num1).unwrap_or_default();
    let info2 = gi.bot_info(num2).unwrap_or_default();

    let name1 = Info_ValueForKey(&info1, c"name");
    let name2 = Info_ValueForKey(&info2, c"name");

    Q_stricmp(&name1, &name2)
}

/*
=================
UI_BotSelectMenu_BuildList
=================
*/
fn UI_BotSelectMenu_BuildList(ui: &mut Ui, b: &mut botSelectInfo_t) {
    b.modelpage = 0;
    b.numBots = UI_GetNumBots(ui);
    b.numpages = b.numBots / MAX_MODELSPERPAGE;
    if b.numBots % MAX_MODELSPERPAGE != 0 {
        b.numpages += 1;
    }

    // initialize the array
    for n in 0..b.numBots {
        b.sortedBotNums[n as usize] = n;
    }

    // now sort it (a stable sort: the C's qsort does not keep equal names in order)
    let gi = &ui.gi;
    b.sortedBotNums[..b.numBots as usize].sort_by(|a, c| UI_BotSelectMenu_SortCompare(gi, *a, *c).cmp(&0));
}

/*
=================
UI_BotSelectMenu_UpdateGrid
=================
*/
fn UI_BotSelectMenu_UpdateGrid(ui: &Ui, b: &mut botSelectInfo_t, s_serveroptions: &serveroptions_t) {
    let mut j = b.modelpage.wrapping_mul(MAX_MODELSPERPAGE);
    for i in 0..(PLAYERGRID_ROWS * PLAYERGRID_COLS) as usize {
        if j < b.numBots {
            // (the C reads the NULL of a missing bot; its info is empty here)
            let info = UI_GetBotInfoByNumber(ui, b.sortedBotNums[j as usize]).unwrap_or_default();
            PlayerIcon(&Info_ValueForKey(&info, c"model"), &mut b.boticons[i]);
            Q_strncpyz(&mut b.botnames[i], &Info_ValueForKey(&info, c"name"));
            Q_CleanStr(&mut b.botnames[i]);
            b.pics[i].generic.name = ItemStr::Buf(0, i as u16);
            if BotAlreadySelected(s_serveroptions, &cstr(&b.botnames[i])) != 0 {
                b.picnames[i].color = Some(&color_red);
            } else {
                b.picnames[i].color = Some(&color_orange);
            }
            b.picbuttons[i].generic.flags &= !QMF_INACTIVE;
        } else {
            // dead slot
            b.pics[i].generic.name = ItemStr::None;
            b.picbuttons[i].generic.flags |= QMF_INACTIVE;
            b.botnames[i][0] = 0;
        }

        b.pics[i].generic.flags &= !QMF_HIGHLIGHT;
        b.pics[i].shader = 0;
        b.picbuttons[i].generic.flags |= QMF_PULSEIFFOCUS;
        j = j.wrapping_add(1);
    }

    // set selected model
    let i = (b.selectedmodel % MAX_MODELSPERPAGE) as usize;
    b.pics[i].generic.flags |= QMF_HIGHLIGHT;
    b.picbuttons[i].generic.flags &= !QMF_PULSEIFFOCUS;

    if b.numpages > 1 {
        if b.modelpage > 0 {
            b.left.generic.flags &= !QMF_INACTIVE;
        } else {
            b.left.generic.flags |= QMF_INACTIVE;
        }

        if b.modelpage < b.numpages - 1 {
            b.right.generic.flags &= !QMF_INACTIVE;
        } else {
            b.right.generic.flags |= QMF_INACTIVE;
        }
    } else {
        // hide left/right markers
        b.left.generic.flags |= QMF_INACTIVE;
        b.right.generic.flags |= QMF_INACTIVE;
    }
}

/*
=================
UI_BotSelectMenu_Default
=================
*/
fn UI_BotSelectMenu_Default(ui: &Ui, b: &mut botSelectInfo_t, bot: &CStr) {
    let mut n: c_int = 0;
    while n < b.numBots {
        let botInfo = UI_GetBotInfoByNumber(ui, n).unwrap_or_default();
        let test = Info_ValueForKey(&botInfo, c"name");
        if Q_stricmp(bot, &test) == 0 {
            break;
        }
        n += 1;
    }
    if n == b.numBots {
        b.selectedmodel = 0;
        return;
    }

    let mut i: c_int = 0;
    while i < b.numBots {
        if b.sortedBotNums[i as usize] == n {
            break;
        }
        i += 1;
    }
    if i == b.numBots {
        b.selectedmodel = 0;
        return;
    }

    b.selectedmodel = i;
}

/*
=================
UI_BotSelectMenu_LeftEvent
=================
*/
fn UI_BotSelectMenu_LeftEvent(ui: &mut Ui, m: &mut dyn MenuItems, _ptr: ItemId, event: c_int) {
    let b = m.state::<botSelectInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }
    if b.modelpage > 0 {
        b.modelpage -= 1;
        b.selectedmodel = b.modelpage * MAX_MODELSPERPAGE;
        ui.with_menu::<serveroptions_t, _>(|ui, s_serveroptions| UI_BotSelectMenu_UpdateGrid(ui, b, s_serveroptions));
    }
}

/*
=================
UI_BotSelectMenu_RightEvent
=================
*/
fn UI_BotSelectMenu_RightEvent(ui: &mut Ui, m: &mut dyn MenuItems, _ptr: ItemId, event: c_int) {
    let b = m.state::<botSelectInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }
    if b.modelpage < b.numpages - 1 {
        b.modelpage += 1;
        b.selectedmodel = b.modelpage * MAX_MODELSPERPAGE;
        ui.with_menu::<serveroptions_t, _>(|ui, s_serveroptions| UI_BotSelectMenu_UpdateGrid(ui, b, s_serveroptions));
    }
}

/*
=================
UI_BotSelectMenu_BotEvent
=================
*/
fn UI_BotSelectMenu_BotEvent(_ui: &mut Ui, m: &mut dyn MenuItems, ptr: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    let id = m.common(ptr).id;
    let b = m.state::<botSelectInfo_t>();

    for i in 0..(PLAYERGRID_ROWS * PLAYERGRID_COLS) as usize {
        b.pics[i].generic.flags &= !QMF_HIGHLIGHT;
        b.picbuttons[i].generic.flags |= QMF_PULSEIFFOCUS;
    }

    // set selected
    let i = id;
    b.pics[i as usize].generic.flags |= QMF_HIGHLIGHT;
    b.picbuttons[i as usize].generic.flags &= !QMF_PULSEIFFOCUS;
    b.selectedmodel = b.modelpage * MAX_MODELSPERPAGE + i;
}

/*
=================
UI_BotSelectMenu_BackEvent
=================
*/
fn UI_BotSelectMenu_BackEvent(ui: &mut Ui, _m: &mut dyn MenuItems, _ptr: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu(ui);
}

/*
=================
UI_BotSelectMenu_SelectEvent
=================
*/
fn UI_BotSelectMenu_SelectEvent(ui: &mut Ui, m: &mut dyn MenuItems, _ptr: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu(ui);

    let botSelectInfo = m.state::<botSelectInfo_t>();
    let name = botSelectInfo.botnames[(botSelectInfo.selectedmodel % MAX_MODELSPERPAGE) as usize];
    ui.with_menu::<serveroptions_t, _>(|_, s_serveroptions| {
        s_serveroptions.newBot = qtrue;
        Q_strncpyz(&mut s_serveroptions.newBotName, &cstr(&name));
    });
}

/*
=================
UI_BotSelectMenu_Cache
=================
*/
pub fn UI_BotSelectMenu_Cache() {
    trap_R_RegisterShaderNoMip(BOTSELECT_BACK0);
    trap_R_RegisterShaderNoMip(BOTSELECT_BACK1);
    trap_R_RegisterShaderNoMip(BOTSELECT_ACCEPT0);
    trap_R_RegisterShaderNoMip(BOTSELECT_ACCEPT1);
    trap_R_RegisterShaderNoMip(BOTSELECT_SELECT);
    trap_R_RegisterShaderNoMip(BOTSELECT_SELECTED);
    trap_R_RegisterShaderNoMip(BOTSELECT_ARROWS);
    trap_R_RegisterShaderNoMip(BOTSELECT_ARROWSL);
    trap_R_RegisterShaderNoMip(BOTSELECT_ARROWSR);
}

fn UI_BotSelectMenu_Init(ui: &mut Ui, s_serveroptions: &serveroptions_t, bot: &CStr) -> Box<botSelectInfo_t> {
    let mut botSelectInfo_box: Box<botSelectInfo_t> = Box::new(q3zero::zeroed());
    let b = &mut *botSelectInfo_box;
    b.menu.wrapAround = qtrue;
    b.menu.fullscreen = qtrue;

    UI_BotSelectMenu_Cache();

    b.banner.generic.type_ = MTYPE_BTEXT;
    b.banner.generic.x = 320;
    b.banner.generic.y = 16;
    b.banner.string = ItemStr::Static(c"SELECT BOT");
    b.banner.color = Some(&color_white);
    b.banner.style = UI_CENTER;

    let mut y = 80;
    let mut k = 0usize;
    for _i in 0..PLAYERGRID_ROWS {
        let mut x = 180;
        for _j in 0..PLAYERGRID_COLS {
            let p = &mut b.pics[k];
            p.generic.type_ = MTYPE_BITMAP;
            p.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
            p.generic.x = x;
            p.generic.y = y;
            p.generic.name = ItemStr::Buf(0, k as u16);
            p.width = 64;
            p.height = 64;
            p.focuspic = Some(BOTSELECT_SELECTED);
            p.focuscolor = Some(&colorRed);

            let pb = &mut b.picbuttons[k];
            pb.generic.type_ = MTYPE_BITMAP;
            pb.generic.flags = QMF_LEFT_JUSTIFY | QMF_NODEFAULTINIT | QMF_PULSEIFFOCUS;
            pb.generic.callback = Some(UI_BotSelectMenu_BotEvent);
            pb.generic.id = k as c_int;
            pb.generic.x = x - 16;
            pb.generic.y = y - 16;
            pb.generic.left = x;
            pb.generic.top = y;
            pb.generic.right = x + 64;
            pb.generic.bottom = y + 64;
            pb.width = 128;
            pb.height = 128;
            pb.focuspic = Some(BOTSELECT_SELECT);
            pb.focuscolor = Some(&colorRed);

            let pn = &mut b.picnames[k];
            pn.generic.type_ = MTYPE_TEXT;
            pn.generic.flags = QMF_SMALLFONT;
            pn.generic.x = x + 32;
            pn.generic.y = y + 64;
            pn.string = ItemStr::Buf(1, k as u16);
            pn.color = Some(&color_orange);
            pn.style = UI_CENTER | UI_SMALLFONT;

            x += 64 + 6;
            k += 1;
        }
        y += 64 + SMALLCHAR_HEIGHT + 6;
    }

    b.arrows.generic.type_ = MTYPE_BITMAP;
    b.arrows.generic.name = ItemStr::Static(BOTSELECT_ARROWS);
    b.arrows.generic.flags = QMF_INACTIVE;
    b.arrows.generic.x = 260;
    b.arrows.generic.y = 440;
    b.arrows.width = 128;
    b.arrows.height = 32;

    b.left.generic.type_ = MTYPE_BITMAP;
    b.left.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    b.left.generic.callback = Some(UI_BotSelectMenu_LeftEvent);
    b.left.generic.x = 260;
    b.left.generic.y = 440;
    b.left.width = 64;
    b.left.height = 32;
    b.left.focuspic = Some(BOTSELECT_ARROWSL);

    b.right.generic.type_ = MTYPE_BITMAP;
    b.right.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    b.right.generic.callback = Some(UI_BotSelectMenu_RightEvent);
    b.right.generic.x = 321;
    b.right.generic.y = 440;
    b.right.width = 64;
    b.right.height = 32;
    b.right.focuspic = Some(BOTSELECT_ARROWSR);

    GameServer_Button(
        &mut b.back,
        BOTSELECT_BACK0,
        QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS,
        UI_BotSelectMenu_BackEvent,
        0,
        0,
        480 - 64,
        BOTSELECT_BACK1,
    );

    GameServer_Button(
        &mut b.go,
        BOTSELECT_ACCEPT0,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        UI_BotSelectMenu_SelectEvent,
        0,
        640,
        480 - 64,
        BOTSELECT_ACCEPT1,
    );

    Menu_AddItem(b, botSelectInfo_t::banner);
    for i in 0..MAX_MODELSPERPAGE as usize {
        Menu_AddItem(b, botSelectInfo_t::pics.at(i));
        Menu_AddItem(b, botSelectInfo_t::picbuttons.at(i));
        Menu_AddItem(b, botSelectInfo_t::picnames.at(i));
    }
    Menu_AddItem(b, botSelectInfo_t::arrows);
    Menu_AddItem(b, botSelectInfo_t::left);
    Menu_AddItem(b, botSelectInfo_t::right);
    Menu_AddItem(b, botSelectInfo_t::back);
    Menu_AddItem(b, botSelectInfo_t::go);

    UI_BotSelectMenu_BuildList(ui, b);
    UI_BotSelectMenu_Default(ui, b, bot);
    b.modelpage = b.selectedmodel / MAX_MODELSPERPAGE;
    UI_BotSelectMenu_UpdateGrid(ui, b, s_serveroptions);

    botSelectInfo_box
}

/*
=================
UI_BotSelectMenu
=================
*/
pub fn UI_BotSelectMenu(ui: &mut Ui, s_serveroptions: &serveroptions_t, bot: &CStr) {
    let botSelectInfo = UI_BotSelectMenu_Init(ui, s_serveroptions, bot);
    UI_PushMenu(ui, Menu::from(botSelectInfo));
}
