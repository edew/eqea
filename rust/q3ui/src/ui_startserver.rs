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

const GAMESERVER_BACK0: *const c_char = c!("menu/art/back_0");
const GAMESERVER_BACK1: *const c_char = c!("menu/art/back_1");
const GAMESERVER_NEXT0: *const c_char = c!("menu/art/next_0");
const GAMESERVER_NEXT1: *const c_char = c!("menu/art/next_1");
const GAMESERVER_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const GAMESERVER_FRAMER: *const c_char = c!("menu/art/frame1_r");
const GAMESERVER_SELECT: *const c_char = c!("menu/art/maps_select");
const GAMESERVER_SELECTED: *const c_char = c!("menu/art/maps_selected");
const GAMESERVER_FIGHT0: *const c_char = c!("menu/art/fight_0");
const GAMESERVER_FIGHT1: *const c_char = c!("menu/art/fight_1");
const GAMESERVER_UNKNOWNMAP: *const c_char = c!("menu/art/unknownmap");
const GAMESERVER_ARROWS: *const c_char = c!("menu/art/gs_arrows_0");
const GAMESERVER_ARROWSL: *const c_char = c!("menu/art/gs_arrows_l");
const GAMESERVER_ARROWSR: *const c_char = c!("menu/art/gs_arrows_r");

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
    mapGamebits: [c_int; MAX_SERVERMAPS],
}

#[used]
static gametype_items: Table<[*const c_char; 5]> =
    Table([c!("Free For All"), c!("Team Deathmatch"), c!("Tournament"), c!("Capture the Flag"), null()]);

#[used]
static gametype_remap: [c_int; 4] = [GT_FFA, GT_TEAM, GT_TOURNAMENT, GT_CTF];
#[used]
static gametype_remap2: [c_int; 5] = [0, 2, 0, 1, 3];

// use ui_servers2.c definition (punkbuster_items)

/// `s_startserver.maplist[n]`, unchecked as in the C.
unsafe fn maplist(s_startserver: *mut startserver_t, n: c_int) -> *mut c_char {
    (addr_of_mut!((*s_startserver).maplist) as *mut [c_char; MAX_NAMELENGTH as usize]).offset(n as isize) as *mut c_char
}

/*
=================
GametypeBits
=================
*/
unsafe fn GametypeBits(string: *mut c_char) -> c_int {
    let mut bits: c_int = 0;
    let mut p = string;
    loop {
        let token = COM_ParseExt(&mut p, qfalse);
        if *token == 0 {
            break;
        }

        if Q_stricmp(token, c!("ffa")) == 0 {
            bits |= 1 << GT_FFA;
            continue;
        }

        if Q_stricmp(token, c!("tourney")) == 0 {
            bits |= 1 << GT_TOURNAMENT;
            continue;
        }

        if Q_stricmp(token, c!("single")) == 0 {
            bits |= 1 << GT_SINGLE_PLAYER;
            continue;
        }

        if Q_stricmp(token, c!("team")) == 0 {
            bits |= 1 << GT_TEAM;
            continue;
        }

        if Q_stricmp(token, c!("ctf")) == 0 {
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
unsafe fn StartServer_Update(_ui: &mut Ui, s_startserver: *mut startserver_t) {
    let s = &mut *addr_of_mut!((*s_startserver));

    let top = s.page.wrapping_mul(MAX_MAPSPERPAGE);

    let mut i: c_int = 0;
    while i < MAX_MAPSPERPAGE {
        if top.wrapping_add(i) >= s.nummaps {
            break;
        }

        let pn = s.picname[i as usize].as_mut_ptr();
        com_sprintf!(pn, 64, c!("levelshots/%s"), maplist(s_startserver, top + i));

        let iu = i as usize;
        s.mappics[iu].generic.flags &= !QMF_HIGHLIGHT;
        s.mappics[iu].generic.name = pn;
        s.mappics[iu].shader = 0;

        // reset
        s.mapbuttons[iu].generic.flags |= QMF_PULSEIFFOCUS;
        s.mapbuttons[iu].generic.flags &= !QMF_INACTIVE;
        i += 1;
    }

    while i < MAX_MAPSPERPAGE {
        let iu = i as usize;
        s.mappics[iu].generic.flags &= !QMF_HIGHLIGHT;
        s.mappics[iu].generic.name = null_mut();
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
        strcpy(s.mapname.string, c!("NO MAPS FOUND"));
    } else {
        // set the highlight
        s.next.generic.flags &= !QMF_INACTIVE;
        i = s.currentmap.wrapping_sub(top);
        if i >= 0 && i < MAX_MAPSPERPAGE {
            s.mappics[i as usize].generic.flags |= QMF_HIGHLIGHT;
            s.mapbuttons[i as usize].generic.flags &= !QMF_PULSEIFFOCUS;
        }

        // set the map name
        strcpy(s.mapname.string, maplist(s_startserver, s.currentmap));
    }

    Q_strupr(s.mapname.string);
}

/*
=================
StartServer_MapEvent
=================
*/
unsafe fn StartServer_MapEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_startserver: *mut startserver_t = ui.menu::<startserver_t>();
    if event != QM_ACTIVATED {
        return;
    }

    (*s_startserver).currentmap = (*s_startserver)
        .page
        .wrapping_mul(MAX_MAPSPERPAGE)
        .wrapping_add((*(ptr as *mut menucommon_s)).id - ID_PICTURES);
    StartServer_Update(ui, s_startserver);
}

/*
=================
StartServer_GametypeEvent
=================
*/
unsafe fn StartServer_GametypeEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let s_startserver: *mut startserver_t = ui.menu::<startserver_t>();
    StartServer_Gametype(ui, s_startserver, event);
}

/// StartServer_GametypeEvent on the menu's state (the init calls it before
/// the menu is up)
unsafe fn StartServer_Gametype(ui: &mut Ui, s_startserver: *mut startserver_t, event: c_int) {
    let s = &mut *addr_of_mut!((*s_startserver));

    if event != QM_ACTIVATED {
        return;
    }

    let count = UI_GetNumArenas(ui);
    s.nummaps = 0;
    let remap = *gametype_remap.as_ptr().offset(s.gametype.curvalue as isize);
    let mut matchbits: c_int = 1 << remap;
    if remap == GT_FFA {
        matchbits |= 1 << GT_SINGLE_PLAYER;
    }
    for i in 0..count {
        let info = UI_GetArenaInfoByNumber(ui, i);

        let gamebits = GametypeBits(Info_ValueForKey(info, c!("type")));
        if gamebits & matchbits == 0 {
            continue;
        }

        Q_strncpyz(maplist(s_startserver, s.nummaps), Info_ValueForKey(info, c!("map")), MAX_NAMELENGTH);
        Q_strupr(maplist(s_startserver, s.nummaps));
        *(addr_of_mut!(s.mapGamebits) as *mut c_int).offset(s.nummaps as isize) = gamebits;
        s.nummaps += 1;
    }
    s.maxpages = (s.nummaps + MAX_MAPSPERPAGE - 1) / MAX_MAPSPERPAGE;
    s.page = 0;
    s.currentmap = 0;

    StartServer_Update(ui, s_startserver);
}

/*
=================
StartServer_MenuEvent
=================
*/
unsafe fn StartServer_MenuEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_startserver: *mut startserver_t = ui.menu::<startserver_t>();
    let s = &mut *addr_of_mut!((*s_startserver));

    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
        ID_PREVPAGE => {
            if s.page > 0 {
                s.page -= 1;
                StartServer_Update(ui, s_startserver);
            }
        }

        ID_NEXTPAGE => {
            if s.page < s.maxpages - 1 {
                s.page += 1;
                StartServer_Update(ui, s_startserver);
            }
        }

        ID_STARTSERVERNEXT => {
            trap_Cvar_SetValue(c"g_gameType", *gametype_remap.as_ptr().offset(s.gametype.curvalue as isize) as f32);
            UI_ServerOptionsMenu(ui, s_startserver, s.multiplayer);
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
unsafe fn StartServer_LevelshotDraw(ui: &mut Ui, self_: *mut c_void) {
    let s_startserver: *mut startserver_t = ui.menu::<startserver_t>();
    let b = &mut *(self_ as *mut menubitmap_s);

    if b.generic.name.is_null() {
        return;
    }

    if !b.generic.name.is_null() && b.shader == 0 {
        b.shader = trap_R_RegisterShaderNoMip(cstr_ptr(b.generic.name));
        if b.shader == 0 && !b.errorpic.is_null() {
            b.shader = trap_R_RegisterShaderNoMip(cstr_ptr(b.errorpic));
        }
    }

    if !b.focuspic.is_null() && b.focusshader == 0 {
        b.focusshader = trap_R_RegisterShaderNoMip(cstr_ptr(b.focuspic));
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
    UI_FillRect(ui, x as f32, y as f32, b.width as f32, 28.0, colorBlack.as_ptr());

    x += b.width / 2;
    y += 4;
    let n = (*s_startserver).page * MAX_MAPSPERPAGE + b.generic.id - ID_PICTURES;
    UI_DrawString(ui, x, y, maplist(s_startserver, n), UI_CENTER | UI_SMALLFONT, color_orange.as_ptr().cast_mut());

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
    name: *const c_char,
    flags: c_uint,
    callback: unsafe fn(&mut Ui, *mut c_void, c_int),
    id: c_int,
    x: c_int,
    y: c_int,
    focuspic: *const c_char,
) {
    b.generic.type_ = MTYPE_BITMAP;
    b.generic.name = name as *mut c_char;
    b.generic.flags = flags;
    b.generic.callback = Some(callback);
    b.generic.id = id;
    b.generic.x = x;
    b.generic.y = y;
    b.width = 128;
    b.height = 64;
    b.focuspic = focuspic as *mut c_char;
}

/*
=================
StartServer_MenuInit
=================
*/
unsafe fn StartServer_MenuInit(ui: &mut Ui) -> Box<startserver_t> {
    // zero set all our globals
    let mut s_startserver_box: Box<startserver_t> = Box::<startserver_t>::new_zeroed().assume_init();
    let s_startserver: *mut startserver_t = &mut *s_startserver_box;
    let s = &mut *addr_of_mut!((*s_startserver));

    StartServer_Cache(s_startserver, ui);

    s.menu.wrapAround = qtrue;
    s.menu.fullscreen = qtrue;

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = c!("GAME SERVER") as *mut c_char;
    s.banner.color = color_white.as_ptr().cast_mut();
    s.banner.style = UI_CENTER;

    s.framel.generic.type_ = MTYPE_BITMAP;
    s.framel.generic.name = GAMESERVER_FRAMEL as *mut c_char;
    s.framel.generic.flags = QMF_INACTIVE;
    s.framel.generic.x = 0;
    s.framel.generic.y = 78;
    s.framel.width = 256;
    s.framel.height = 329;

    s.framer.generic.type_ = MTYPE_BITMAP;
    s.framer.generic.name = GAMESERVER_FRAMER as *mut c_char;
    s.framer.generic.flags = QMF_INACTIVE;
    s.framer.generic.x = 376;
    s.framer.generic.y = 76;
    s.framer.width = 256;
    s.framer.height = 334;

    s.gametype.generic.type_ = MTYPE_SPINCONTROL;
    s.gametype.generic.name = c!("Game Type:") as *mut c_char;
    s.gametype.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    s.gametype.generic.callback = Some(StartServer_GametypeEvent);
    s.gametype.generic.id = ID_GAMETYPE;
    s.gametype.generic.x = 320 - 24;
    s.gametype.generic.y = 368;
    s.gametype.itemnames = gametype_items.as_ptr() as *mut *const c_char;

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
        p.focuspic = GAMESERVER_SELECTED as *mut c_char;
        p.errorpic = GAMESERVER_UNKNOWNMAP as *mut c_char;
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
        b.focuspic = GAMESERVER_SELECT as *mut c_char;
    }

    s.arrows.generic.type_ = MTYPE_BITMAP;
    s.arrows.generic.name = GAMESERVER_ARROWS as *mut c_char;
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
    s.prevpage.focuspic = GAMESERVER_ARROWSL as *mut c_char;

    s.nextpage.generic.type_ = MTYPE_BITMAP;
    s.nextpage.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.nextpage.generic.callback = Some(StartServer_MenuEvent);
    s.nextpage.generic.id = ID_NEXTPAGE;
    s.nextpage.generic.x = 321;
    s.nextpage.generic.y = 400;
    s.nextpage.width = 64;
    s.nextpage.height = 32;
    s.nextpage.focuspic = GAMESERVER_ARROWSR as *mut c_char;

    s.mapname.generic.type_ = MTYPE_PTEXT;
    s.mapname.generic.flags = QMF_CENTER_JUSTIFY | QMF_INACTIVE;
    s.mapname.generic.x = 320;
    s.mapname.generic.y = 440;
    s.mapname.string = s.mapnamebuffer.as_mut_ptr();
    s.mapname.style = UI_CENTER | UI_BIGFONT;
    s.mapname.color = text_color_normal.as_ptr().cast_mut();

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

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.banner) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.framel) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.framer) as *mut c_void);

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.gametype) as *mut c_void);
    for i in 0..MAX_MAPSPERPAGE as usize {
        Menu_AddItem(&mut s.menu, addr_of_mut!(s.mappics[i]) as *mut c_void);
        Menu_AddItem(&mut s.menu, addr_of_mut!(s.mapbuttons[i]) as *mut c_void);
    }

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.arrows) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.prevpage) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.nextpage) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.back) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.next) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.mapname) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.item_null) as *mut c_void);

    StartServer_Gametype(ui, s_startserver, QM_ACTIVATED);

    s_startserver_box
}

/*
=================
StartServer_Cache
=================
*/
pub unsafe fn StartServer_Cache(s_startserver: *mut startserver_t, ui: &mut Ui) {
    let mut picname: [c_char; 64] = [0; 64];

    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_NEXT0));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_NEXT1));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_FRAMEL));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_FRAMER));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_SELECT));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_SELECTED));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_UNKNOWNMAP));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_ARROWS));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_ARROWSL));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_ARROWSR));

    let precache: qboolean = c_ftoi(trap_Cvar_VariableValue(c"com_buildscript")) as qboolean;

    (*s_startserver).nummaps = UI_GetNumArenas(ui);

    for i in 0..(*s_startserver).nummaps {
        let info = UI_GetArenaInfoByNumber(ui, i);

        Q_strncpyz(maplist(s_startserver, i), Info_ValueForKey(info, c!("map")), MAX_NAMELENGTH);
        Q_strupr(maplist(s_startserver, i));
        *(addr_of_mut!((*s_startserver).mapGamebits) as *mut c_int).offset(i as isize) =
            GametypeBits(Info_ValueForKey(info, c!("type")));

        if precache != 0 {
            com_sprintf!(picname.as_mut_ptr(), 64, c!("levelshots/%s"), maplist(s_startserver, i));
            trap_R_RegisterShaderNoMip(cstr(&picname));
        }
    }

    (*s_startserver).maxpages = ((*s_startserver).nummaps + MAX_MAPSPERPAGE - 1) / MAX_MAPSPERPAGE;
}

/*
=================
UI_StartServerMenu
=================
*/
pub unsafe fn UI_StartServerMenu(ui: &mut Ui, multiplayer: qboolean) {
    let mut s_startserver_box = StartServer_MenuInit(ui);
    let s_startserver: *mut startserver_t = &raw mut *s_startserver_box;
    (*s_startserver).multiplayer = multiplayer;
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

#[used]
static dedicated_list: Table<[*const c_char; 4]> = Table([c!("No"), c!("LAN"), c!("Internet"), null()]);

#[used]
static playerType_list: Table<[*const c_char; 4]> = Table([c!("Open"), c!("Bot"), c!("----"), null()]);

#[used]
static playerTeam_list: Table<[*const c_char; 3]> = Table([c!("Blue"), c!("Red"), null()]);

#[used]
static botSkill_list: Table<[*const c_char; 6]> =
    Table([c!("I Can Win"), c!("Bring It On"), c!("Hurt Me Plenty"), c!("Hardcore"), c!("Nightmare!"), null()]);

/// `s_serveroptions.playerNameBuffers[n]`, unchecked as in the C.
unsafe fn playerNameBuffer(s_serveroptions: *mut serveroptions_t, n: c_int) -> *mut c_char {
    (addr_of_mut!((*s_serveroptions).playerNameBuffers) as *mut [c_char; 16]).offset(n as isize) as *mut c_char
}

/*
=================
BotAlreadySelected
=================
*/
unsafe fn BotAlreadySelected(s_serveroptions: *mut serveroptions_t, checkName: *const c_char) -> qboolean {
    let s = &*addr_of!((*s_serveroptions));

    for n in 1..PLAYER_SLOTS as usize {
        if s.playerType[n].curvalue != 1 {
            continue;
        }
        if s.gametype >= GT_TEAM
            && s.playerTeam[n].curvalue != (*s.playerTeam.as_ptr().offset(s.newBotIndex as isize)).curvalue
        {
            continue;
        }
        if Q_stricmp(checkName, s.playerNameBuffers[n].as_ptr()) == 0 {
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
unsafe fn ServerOptions_Start(_ui: &mut Ui, s_serveroptions: *mut serveroptions_t, s_startserver: *mut startserver_t) {
    let s = &*addr_of!((*s_serveroptions));
    let mut buf: [c_char; 64] = [0; 64];

    let timelimit = atoi(s.timelimit.field.buffer.as_ptr());
    let fraglimit = atoi(s.fraglimit.field.buffer.as_ptr());
    let flaglimit = atoi(s.flaglimit.field.buffer.as_ptr());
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
    trap_Cvar_Set(c"sv_hostname", cstr(&s.hostname.field.buffer));

    trap_Cvar_SetValue(c"sv_punkbuster", s.punkbuster.curvalue as f32);

    // the wait commands will allow the dedicated to take effect
    trap_Cmd_ExecuteText(
        EXEC_APPEND as c_int,
        cstr_ptr(va!(c!("wait ; wait ; map %s\n"), maplist(s_startserver, (*s_startserver).currentmap))),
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
                buf.as_mut_ptr(),
                buf.len() as c_int,
                c!("addbot %s %i %s\n"),
                s.playerNameBuffers[n].as_ptr(),
                skill,
                *playerTeam_list.as_ptr().offset(s.playerTeam[n].curvalue as isize),
            );
        } else {
            com_sprintf!(
                buf.as_mut_ptr(),
                buf.len() as c_int,
                c!("addbot %s %i\n"),
                s.playerNameBuffers[n].as_ptr(),
                skill,
            );
        }
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr(&buf));
    }

    // set player's team
    if dedicated == 0 && s.gametype >= GT_TEAM {
        trap_Cmd_ExecuteText(
            EXEC_APPEND as c_int,
            cstr_ptr(
                va!(c!("wait 5; team %s\n"), *playerTeam_list.as_ptr().offset(s.playerTeam[0].curvalue as isize),),
            ),
        );
    }
}

/*
=================
ServerOptions_InitPlayerItems
=================
*/
unsafe fn ServerOptions_InitPlayerItems(s_serveroptions: *mut serveroptions_t) {
    let s = &mut *addr_of_mut!((*s_serveroptions));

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
        trap_Cvar_VariableStringBuffer(c"name", &mut s.playerNameBuffers[0][..16]);
        Q_CleanStr(s.playerNameBuffers[0].as_mut_ptr());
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
unsafe fn ServerOptions_SetPlayerItems(s_serveroptions: *mut serveroptions_t) {
    let s = &mut *addr_of_mut!((*s_serveroptions));
    let start: usize;

    // types
    //	for( n = 0; n < PLAYER_SLOTS; n++ ) {
    //		if( (!s_serveroptions.multiplayer) && (n > 0) && (s_serveroptions.playerType[n].curvalue == 0) ) {
    //			s_serveroptions.playerType[n].curvalue = 1;
    //		}
    //	}

    // names
    if s.dedicated.curvalue == 0 {
        s.player0.string = c!("Human") as *mut c_char;
        s.playerName[0].generic.flags &= !QMF_HIDDEN;

        start = 1;
    } else {
        s.player0.string = c!("Open") as *mut c_char;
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
unsafe fn ServerOptions_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_serveroptions: *mut serveroptions_t = ui.menu::<serveroptions_t>();
    let s_startserver: *mut startserver_t = ui.menu::<startserver_t>();
    match (*(ptr as *mut menucommon_s)).id {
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
                ServerOptions_Start(ui, s_serveroptions, s_startserver);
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

unsafe fn ServerOptions_PlayerNameEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_serveroptions: *mut serveroptions_t = ui.menu::<serveroptions_t>();
    if event != QM_ACTIVATED {
        return;
    }
    let n = (*(ptr as *mut menutext_s)).generic.id;
    (*s_serveroptions).newBotIndex = n;
    UI_BotSelectMenu(ui, s_serveroptions, playerNameBuffer(s_serveroptions, n));
}

/*
=================
ServerOptions_StatusBar
=================
*/
unsafe fn ServerOptions_StatusBar(ui: &mut Ui, _ptr: *mut c_void) {
    UI_DrawString(ui, 320, 440, c!("0 = NO LIMIT"), UI_CENTER | UI_SMALLFONT, colorWhite.as_ptr().cast_mut());
}

/*
===============
ServerOptions_LevelshotDraw
===============
*/
unsafe fn ServerOptions_LevelshotDraw(ui: &mut Ui, self_: *mut c_void) {
    let s_serveroptions: *mut serveroptions_t = ui.menu::<serveroptions_t>();
    let s = &mut *addr_of_mut!((*s_serveroptions));

    // strange place for this, but it works
    if s.newBot != 0 {
        Q_strncpyz(playerNameBuffer(s_serveroptions, s.newBotIndex), s.newBotName.as_ptr(), 16);
        s.newBot = qfalse;
    }

    let b = &mut *(self_ as *mut menubitmap_s);

    Bitmap_Draw(ui, b);

    let mut x = b.generic.x;
    let mut y = b.generic.y + b.height;
    UI_FillRect(ui, x as f32, y as f32, b.width as f32, 40.0, colorBlack.as_ptr());

    x += b.width / 2;
    y += 4;
    UI_DrawString(ui, x, y, s.mapnamebuffer.as_ptr(), UI_CENTER | UI_SMALLFONT, color_orange.as_ptr().cast_mut());

    y += SMALLCHAR_HEIGHT;
    UI_DrawString(
        ui,
        x,
        y,
        *gametype_items.as_ptr().offset(*gametype_remap2.as_ptr().offset(s.gametype as isize) as isize),
        UI_CENTER | UI_SMALLFONT,
        color_orange.as_ptr().cast_mut(),
    );
}

unsafe fn ServerOptions_InitBotNames(ui: &mut Ui, s_serveroptions: *mut serveroptions_t) {
    let s = &mut *addr_of_mut!((*s_serveroptions));
    let mut bots: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    if s.gametype >= GT_TEAM {
        Q_strncpyz(s.playerNameBuffers[1].as_mut_ptr(), c!("grunt"), 16);
        Q_strncpyz(s.playerNameBuffers[2].as_mut_ptr(), c!("major"), 16);
        if s.gametype == GT_TEAM {
            Q_strncpyz(s.playerNameBuffers[3].as_mut_ptr(), c!("visor"), 16);
        } else {
            s.playerType[3].curvalue = 2;
        }
        s.playerType[4].curvalue = 2;
        s.playerType[5].curvalue = 2;

        Q_strncpyz(s.playerNameBuffers[6].as_mut_ptr(), c!("sarge"), 16);
        Q_strncpyz(s.playerNameBuffers[7].as_mut_ptr(), c!("grunt"), 16);
        Q_strncpyz(s.playerNameBuffers[8].as_mut_ptr(), c!("major"), 16);
        if s.gametype == GT_TEAM {
            Q_strncpyz(s.playerNameBuffers[9].as_mut_ptr(), c!("visor"), 16);
        } else {
            s.playerType[9].curvalue = 2;
        }
        s.playerType[10].curvalue = 2;
        s.playerType[11].curvalue = 2;

        return;
    }

    let mut count: c_int = 1; // skip the first slot, reserved for a human

    // get info for this map
    let arenaInfo = UI_GetArenaInfoByMap(ui, s.mapnamebuffer.as_ptr());

    // get the bot info - we'll seed with them if any are listed
    Q_strncpyz(bots.as_mut_ptr(), Info_ValueForKey(arenaInfo, c!("bots")), bots.len() as c_int);
    let mut p = bots.as_mut_ptr();
    while *p != 0 && count < PLAYER_SLOTS {
        //skip spaces
        while *p != 0 && *p == b' ' as c_char {
            p = p.add(1);
        }
        // (the C's `if( !p ) break;` tests the pointer, never null)

        // mark start of bot name
        let mut bot = p;

        // skip until space of null
        while *p != 0 && *p != b' ' as c_char {
            p = p.add(1);
        }
        if *p != 0 {
            *p = 0;
            p = p.add(1);
        }

        let botInfo = UI_GetBotInfoByName(ui, bot);
        bot = Info_ValueForKey(botInfo, c!("name"));

        Q_strncpyz(playerNameBuffer(s_serveroptions, count), bot, 16);
        count += 1;
    }

    // set the rest of the bot slots to "---"
    for n in count..PLAYER_SLOTS {
        strcpy(playerNameBuffer(s_serveroptions, n), c!("--------"));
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
unsafe fn ServerOptions_SetMenuItems(
    ui: &mut Ui,
    s_serveroptions: *mut serveroptions_t,
    s_startserver: *mut startserver_t,
) {
    let s = &mut *addr_of_mut!((*s_serveroptions));

    unsafe fn limit(buffer: *mut c_char, max: f32, cvar: *const c_char) {
        com_sprintf!(buffer, 4, c!("%i"), c_ftoi(Com_Clamp(0.0, max, trap_Cvar_VariableValue(cstr_ptr(cvar)))));
    }

    match s.gametype {
        GT_TOURNAMENT => {
            limit(s.fraglimit.field.buffer.as_mut_ptr(), 999.0, c!("ui_tourney_fraglimit"));
            limit(s.timelimit.field.buffer.as_mut_ptr(), 999.0, c!("ui_tourney_timelimit"));
        }

        GT_TEAM => {
            limit(s.fraglimit.field.buffer.as_mut_ptr(), 999.0, c!("ui_team_fraglimit"));
            limit(s.timelimit.field.buffer.as_mut_ptr(), 999.0, c!("ui_team_timelimit"));
            s.friendlyfire.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"ui_team_friendly")));
        }

        GT_CTF => {
            limit(s.flaglimit.field.buffer.as_mut_ptr(), 100.0, c!("ui_ctf_capturelimit"));
            limit(s.timelimit.field.buffer.as_mut_ptr(), 999.0, c!("ui_ctf_timelimit"));
            s.friendlyfire.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"ui_ctf_friendly")));
        }

        // GT_FFA and default
        _ => {
            limit(s.fraglimit.field.buffer.as_mut_ptr(), 999.0, c!("ui_ffa_fraglimit"));
            limit(s.timelimit.field.buffer.as_mut_ptr(), 999.0, c!("ui_ffa_timelimit"));
        }
    }

    Q_strncpyz(
        s.hostname.field.buffer.as_mut_ptr(),
        UI_Cvar_VariableString(c!("sv_hostname")),
        s.hostname.field.buffer.len() as c_int,
    );
    s.pure.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"sv_pure")));

    // set the map pic
    com_sprintf!(s.picname.as_mut_ptr(), 64, c!("levelshots/%s"), maplist(s_startserver, (*s_startserver).currentmap),);
    s.mappic.generic.name = s.picname.as_mut_ptr();

    // set the map name
    strcpy(s.mapnamebuffer.as_mut_ptr(), (*s_startserver).mapname.string);
    Q_strupr(s.mapnamebuffer.as_mut_ptr());

    // get the player selections initialized
    ServerOptions_InitPlayerItems(s_serveroptions);
    ServerOptions_SetPlayerItems(s_serveroptions);

    // seed bot names
    ServerOptions_InitBotNames(ui, s_serveroptions);
    ServerOptions_SetPlayerItems(s_serveroptions);
}

/*
=================
PlayerName_Draw
=================
*/
unsafe fn PlayerName_Draw(ui: &mut Ui, item: *mut c_void) {
    let s = &*(item as *mut menutext_s);
    let color: *mut f32;

    let x = s.generic.x;
    let y = s.generic.y;

    let mut style = UI_SMALLFONT;
    let focus = (*s.generic.parent).cursor == s.generic.menuPosition;

    if s.generic.flags & QMF_GRAYED != 0 {
        color = text_color_disabled.as_ptr().cast_mut();
    } else if focus {
        color = text_color_highlight.as_ptr().cast_mut();
        style |= UI_PULSE;
    } else if s.generic.flags & QMF_BLINK != 0 {
        color = text_color_highlight.as_ptr().cast_mut();
        style |= UI_BLINK;
    } else {
        color = text_color_normal.as_ptr().cast_mut();
    }

    if focus {
        // draw cursor
        UI_FillRect(
            ui,
            s.generic.left as f32,
            s.generic.top as f32,
            (s.generic.right - s.generic.left + 1) as f32,
            (s.generic.bottom - s.generic.top + 1) as f32,
            listbar_color.as_ptr(),
        );
        UI_DrawChar(ui, x, y, 13, UI_CENTER | UI_BLINK | UI_SMALLFONT, color);
    }

    UI_DrawString(ui, x - SMALLCHAR_WIDTH, y, s.generic.name, style | UI_RIGHT, color);
    UI_DrawString(ui, x + SMALLCHAR_WIDTH, y, s.string, style | UI_LEFT, color);
}

/// A number field of the server options (frag, capture or time limit).
fn ServerOptions_Limit(f: &mut menufield_s, name: *const c_char, y: c_int) {
    f.generic.type_ = MTYPE_FIELD;
    f.generic.name = name as *mut c_char;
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

unsafe fn ServerOptions_MenuInit(
    ui: &mut Ui,
    s_startserver: *mut startserver_t,
    multiplayer: qboolean,
) -> Box<serveroptions_t> {
    let mut s_serveroptions_box: Box<serveroptions_t> = Box::<serveroptions_t>::new_zeroed().assume_init();
    let s_serveroptions: *mut serveroptions_t = &mut *s_serveroptions_box;
    let s = &mut *addr_of_mut!((*s_serveroptions));
    s.multiplayer = multiplayer;
    s.gametype = c_ftoi(Com_Clamp(0.0, 5.0, trap_Cvar_VariableValue(c"g_gameType")));
    s.punkbuster.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"sv_punkbuster")));

    ServerOptions_Cache();

    s.menu.wrapAround = qtrue;
    s.menu.fullscreen = qtrue;

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = c!("GAME SERVER") as *mut c_char;
    s.banner.color = color_white.as_ptr().cast_mut();
    s.banner.style = UI_CENTER;

    s.mappic.generic.type_ = MTYPE_BITMAP;
    s.mappic.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.mappic.generic.x = 352;
    s.mappic.generic.y = 80;
    s.mappic.width = 160;
    s.mappic.height = 120;
    s.mappic.errorpic = GAMESERVER_UNKNOWNMAP as *mut c_char;
    s.mappic.generic.ownerdraw = Some(ServerOptions_LevelshotDraw);

    s.picframe.generic.type_ = MTYPE_BITMAP;
    s.picframe.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE | QMF_HIGHLIGHT;
    s.picframe.generic.x = 352 - 38;
    s.picframe.generic.y = 80 - 40;
    s.picframe.width = 320;
    s.picframe.height = 320;
    s.picframe.focuspic = GAMESERVER_SELECT as *mut c_char;

    let mut y = 272;
    if s.gametype != GT_CTF {
        ServerOptions_Limit(&mut s.fraglimit, c!("Frag Limit:"), y);
    } else {
        ServerOptions_Limit(&mut s.flaglimit, c!("Capture Limit:"), y);
    }

    y += BIGCHAR_HEIGHT + 2;
    ServerOptions_Limit(&mut s.timelimit, c!("Time Limit:"), y);

    if s.gametype >= GT_TEAM {
        y += BIGCHAR_HEIGHT + 2;
        s.friendlyfire.generic.type_ = MTYPE_RADIOBUTTON;
        s.friendlyfire.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
        s.friendlyfire.generic.x = OPTIONS_X;
        s.friendlyfire.generic.y = y;
        s.friendlyfire.generic.name = c!("Friendly Fire:") as *mut c_char;
    }

    y += BIGCHAR_HEIGHT + 2;
    s.pure.generic.type_ = MTYPE_RADIOBUTTON;
    s.pure.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    s.pure.generic.x = OPTIONS_X;
    s.pure.generic.y = y;
    s.pure.generic.name = c!("Pure Server:") as *mut c_char;

    if s.multiplayer != 0 {
        y += BIGCHAR_HEIGHT + 2;
        s.dedicated.generic.type_ = MTYPE_SPINCONTROL;
        s.dedicated.generic.id = ID_DEDICATED;
        s.dedicated.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
        s.dedicated.generic.callback = Some(ServerOptions_Event);
        s.dedicated.generic.x = OPTIONS_X;
        s.dedicated.generic.y = y;
        s.dedicated.generic.name = c!("Dedicated:") as *mut c_char;
        s.dedicated.itemnames = dedicated_list.as_ptr() as *mut *const c_char;
    }

    if s.multiplayer != 0 {
        y += BIGCHAR_HEIGHT + 2;
        s.hostname.generic.type_ = MTYPE_FIELD;
        s.hostname.generic.name = c!("Hostname:") as *mut c_char;
        s.hostname.generic.flags = QMF_SMALLFONT;
        s.hostname.generic.x = OPTIONS_X;
        s.hostname.generic.y = y;
        s.hostname.field.widthInChars = 18;
        s.hostname.field.maxchars = 64;
    }

    y += BIGCHAR_HEIGHT + 2;
    s.punkbuster.generic.type_ = MTYPE_SPINCONTROL;
    s.punkbuster.generic.name = c!("Punkbuster:") as *mut c_char;
    s.punkbuster.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    s.punkbuster.generic.id = 0;
    s.punkbuster.generic.x = OPTIONS_X;
    s.punkbuster.generic.y = y;
    s.punkbuster.itemnames = punkbuster_items.as_ptr() as *mut *const c_char;

    y = 80;
    s.botSkill.generic.type_ = MTYPE_SPINCONTROL;
    s.botSkill.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    s.botSkill.generic.name = c!("Bot Skill:  ") as *mut c_char;
    s.botSkill.generic.x = (32 + (strlen(s.botSkill.generic.name) + 2).wrapping_mul(SMALLCHAR_WIDTH as usize)) as c_int;
    s.botSkill.generic.y = y;
    s.botSkill.itemnames = botSkill_list.as_ptr() as *mut *const c_char;
    s.botSkill.curvalue = 1;

    y += 2 * SMALLCHAR_HEIGHT;
    s.player0.generic.type_ = MTYPE_TEXT;
    s.player0.generic.flags = QMF_SMALLFONT;
    s.player0.generic.x = 32 + SMALLCHAR_WIDTH;
    s.player0.generic.y = y;
    s.player0.color = color_orange.as_ptr().cast_mut();
    s.player0.style = UI_LEFT | UI_SMALLFONT;

    for n in 0..PLAYER_SLOTS as usize {
        let t = &mut s.playerType[n];
        t.generic.type_ = MTYPE_SPINCONTROL;
        t.generic.flags = QMF_SMALLFONT;
        t.generic.id = ID_PLAYER_TYPE;
        t.generic.callback = Some(ServerOptions_Event);
        t.generic.x = 32;
        t.generic.y = y;
        t.itemnames = playerType_list.as_ptr() as *mut *const c_char;

        let p = &mut s.playerName[n];
        p.generic.type_ = MTYPE_TEXT;
        p.generic.flags = QMF_SMALLFONT;
        p.generic.x = 96;
        p.generic.y = y;
        p.generic.callback = Some(ServerOptions_PlayerNameEvent);
        p.generic.id = n as c_int;
        p.generic.ownerdraw = Some(PlayerName_Draw);
        p.color = color_orange.as_ptr().cast_mut();
        p.style = UI_SMALLFONT;
        p.string = s.playerNameBuffers[n].as_mut_ptr();
        p.generic.top = p.generic.y;
        p.generic.bottom = p.generic.y + SMALLCHAR_HEIGHT;
        p.generic.left = p.generic.x - SMALLCHAR_HEIGHT / 2;
        p.generic.right = p.generic.x + 16 * SMALLCHAR_WIDTH;

        let m = &mut s.playerTeam[n];
        m.generic.type_ = MTYPE_SPINCONTROL;
        m.generic.flags = QMF_SMALLFONT;
        m.generic.x = 240;
        m.generic.y = y;
        m.itemnames = playerTeam_list.as_ptr() as *mut *const c_char;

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

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.banner) as *mut c_void);

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.mappic) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.picframe) as *mut c_void);

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.botSkill) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.player0) as *mut c_void);
    for n in 0..PLAYER_SLOTS as usize {
        if n != 0 {
            Menu_AddItem(&mut s.menu, addr_of_mut!(s.playerType[n]) as *mut c_void);
        }
        Menu_AddItem(&mut s.menu, addr_of_mut!(s.playerName[n]) as *mut c_void);
        if s.gametype >= GT_TEAM {
            Menu_AddItem(&mut s.menu, addr_of_mut!(s.playerTeam[n]) as *mut c_void);
        }
    }

    if s.gametype != GT_CTF {
        Menu_AddItem(&mut s.menu, addr_of_mut!(s.fraglimit) as *mut c_void);
    } else {
        Menu_AddItem(&mut s.menu, addr_of_mut!(s.flaglimit) as *mut c_void);
    }
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.timelimit) as *mut c_void);
    if s.gametype >= GT_TEAM {
        Menu_AddItem(&mut s.menu, addr_of_mut!(s.friendlyfire) as *mut c_void);
    }
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.pure) as *mut c_void);
    if s.multiplayer != 0 {
        Menu_AddItem(&mut s.menu, addr_of_mut!(s.dedicated) as *mut c_void);
    }
    if s.multiplayer != 0 {
        Menu_AddItem(&mut s.menu, addr_of_mut!(s.hostname) as *mut c_void);
    }

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.back) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.next) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.go) as *mut c_void);

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.punkbuster) as *mut c_void);

    ServerOptions_SetMenuItems(ui, s_serveroptions, s_startserver);

    s_serveroptions_box
}

/*
=================
ServerOptions_Cache
=================
*/
pub unsafe fn ServerOptions_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_FIGHT0));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_FIGHT1));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_SELECT));
    trap_R_RegisterShaderNoMip(cstr_ptr(GAMESERVER_UNKNOWNMAP));
}

/*
=================
UI_ServerOptionsMenu
=================
*/
unsafe fn UI_ServerOptionsMenu(ui: &mut Ui, s_startserver: *mut startserver_t, multiplayer: qboolean) {
    let s_serveroptions = ServerOptions_MenuInit(ui, s_startserver, multiplayer);
    UI_PushMenu(ui, Menu::from(s_serveroptions));
}

/*
=============================================================================

BOT SELECT MENU *****

=============================================================================
*/

const BOTSELECT_BACK0: *const c_char = c!("menu/art/back_0");
const BOTSELECT_BACK1: *const c_char = c!("menu/art/back_1");
const BOTSELECT_ACCEPT0: *const c_char = c!("menu/art/accept_0");
const BOTSELECT_ACCEPT1: *const c_char = c!("menu/art/accept_1");
const BOTSELECT_SELECT: *const c_char = c!("menu/art/opponents_select");
const BOTSELECT_SELECTED: *const c_char = c!("menu/art/opponents_selected");
const BOTSELECT_ARROWS: *const c_char = c!("menu/art/gs_arrows_0");
const BOTSELECT_ARROWSL: *const c_char = c!("menu/art/gs_arrows_l");
const BOTSELECT_ARROWSR: *const c_char = c!("menu/art/gs_arrows_r");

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

/*
=================
UI_BotSelectMenu_SortCompare
=================
*/
/// `gi`: the GameInfo
unsafe extern "C-unwind" fn UI_BotSelectMenu_SortCompare(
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

/*
=================
UI_BotSelectMenu_BuildList
=================
*/
unsafe fn UI_BotSelectMenu_BuildList(ui: &mut Ui, botSelectInfo: *mut botSelectInfo_t) {
    let b = &mut *addr_of_mut!((*botSelectInfo));

    b.modelpage = 0;
    b.numBots = UI_GetNumBots(ui);
    b.numpages = b.numBots / MAX_MODELSPERPAGE;
    if b.numBots % MAX_MODELSPERPAGE != 0 {
        b.numpages += 1;
    }

    // initialize the array
    for n in 0..b.numBots {
        *b.sortedBotNums.as_mut_ptr().offset(n as isize) = n;
    }

    // now sort it
    qsort_r(
        b.sortedBotNums.as_mut_ptr() as *mut c_void,
        b.numBots as usize,
        size_of::<c_int>(),
        Some(UI_BotSelectMenu_SortCompare),
        &raw const ui.gi as *mut c_void,
    );
}

/*
=================
ServerPlayerIcon
=================
*/
unsafe fn ServerPlayerIcon(modelAndSkin: *const c_char, iconName: *mut c_char, iconNameMaxSize: c_int) {
    let mut model = [0 as c_char; MAX_QPATH as usize];

    Q_strncpyz(model.as_mut_ptr(), modelAndSkin, model.len() as c_int);
    let mut skin: *const c_char = Q_strrchr(model.as_ptr(), b'/' as c_int);
    if !skin.is_null() {
        *(skin as *mut c_char) = 0;
        skin = skin.add(1);
    } else {
        skin = c!("default");
    }

    com_sprintf!(iconName, iconNameMaxSize, c!("models/players/%s/icon_%s.tga"), model.as_ptr(), skin);

    if trap_R_RegisterShaderNoMip(cstr_ptr(iconName)) == 0 && Q_stricmp(skin, c!("default")) != 0 {
        com_sprintf!(iconName, iconNameMaxSize, c!("models/players/%s/icon_default.tga"), model.as_ptr());
    }
}

/*
=================
UI_BotSelectMenu_UpdateGrid
=================
*/
unsafe fn UI_BotSelectMenu_UpdateGrid(
    ui: &mut Ui,
    botSelectInfo: *mut botSelectInfo_t,
    s_serveroptions: *mut serveroptions_t,
) {
    let b = &mut *addr_of_mut!((*botSelectInfo));

    let mut j = b.modelpage.wrapping_mul(MAX_MODELSPERPAGE);
    for i in 0..(PLAYERGRID_ROWS * PLAYERGRID_COLS) as usize {
        if j < b.numBots {
            let info = UI_GetBotInfoByNumber(ui, *b.sortedBotNums.as_ptr().offset(j as isize));
            ServerPlayerIcon(Info_ValueForKey(info, c!("model")), b.boticons[i].as_mut_ptr(), MAX_QPATH as c_int);
            Q_strncpyz(b.botnames[i].as_mut_ptr(), Info_ValueForKey(info, c!("name")), 16);
            Q_CleanStr(b.botnames[i].as_mut_ptr());
            b.pics[i].generic.name = b.boticons[i].as_mut_ptr();
            if BotAlreadySelected(s_serveroptions, b.botnames[i].as_ptr()) != 0 {
                b.picnames[i].color = color_red.as_ptr().cast_mut();
            } else {
                b.picnames[i].color = color_orange.as_ptr().cast_mut();
            }
            b.picbuttons[i].generic.flags &= !QMF_INACTIVE;
        } else {
            // dead slot
            b.pics[i].generic.name = null_mut();
            b.picbuttons[i].generic.flags |= QMF_INACTIVE;
            b.botnames[i][0] = 0;
        }

        b.pics[i].generic.flags &= !QMF_HIGHLIGHT;
        b.pics[i].shader = 0;
        b.picbuttons[i].generic.flags |= QMF_PULSEIFFOCUS;
        j = j.wrapping_add(1);
    }

    // set selected model
    let i = (b.selectedmodel % MAX_MODELSPERPAGE) as isize;
    (*b.pics.as_mut_ptr().offset(i)).generic.flags |= QMF_HIGHLIGHT;
    (*b.picbuttons.as_mut_ptr().offset(i)).generic.flags &= !QMF_PULSEIFFOCUS;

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
unsafe fn UI_BotSelectMenu_Default(ui: &mut Ui, botSelectInfo: *mut botSelectInfo_t, bot: *mut c_char) {
    let b = &mut *addr_of_mut!((*botSelectInfo));

    let mut n: c_int = 0;
    while n < b.numBots {
        let botInfo = UI_GetBotInfoByNumber(ui, n);
        let test = Info_ValueForKey(botInfo, c!("name"));
        if Q_stricmp(bot, test) == 0 {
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
        if *b.sortedBotNums.as_ptr().offset(i as isize) == n {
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
unsafe fn UI_BotSelectMenu_LeftEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let botSelectInfo: *mut botSelectInfo_t = ui.menu::<botSelectInfo_t>();
    let s_serveroptions: *mut serveroptions_t = ui.menu::<serveroptions_t>();
    if event != QM_ACTIVATED {
        return;
    }
    if (*botSelectInfo).modelpage > 0 {
        (*botSelectInfo).modelpage -= 1;
        (*botSelectInfo).selectedmodel = (*botSelectInfo).modelpage * MAX_MODELSPERPAGE;
        UI_BotSelectMenu_UpdateGrid(ui, botSelectInfo, s_serveroptions);
    }
}

/*
=================
UI_BotSelectMenu_RightEvent
=================
*/
unsafe fn UI_BotSelectMenu_RightEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let botSelectInfo: *mut botSelectInfo_t = ui.menu::<botSelectInfo_t>();
    let s_serveroptions: *mut serveroptions_t = ui.menu::<serveroptions_t>();
    if event != QM_ACTIVATED {
        return;
    }
    if (*botSelectInfo).modelpage < (*botSelectInfo).numpages - 1 {
        (*botSelectInfo).modelpage += 1;
        (*botSelectInfo).selectedmodel = (*botSelectInfo).modelpage * MAX_MODELSPERPAGE;
        UI_BotSelectMenu_UpdateGrid(ui, botSelectInfo, s_serveroptions);
    }
}

/*
=================
UI_BotSelectMenu_BotEvent
=================
*/
unsafe fn UI_BotSelectMenu_BotEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let botSelectInfo: *mut botSelectInfo_t = ui.menu::<botSelectInfo_t>();
    let b = &mut *addr_of_mut!((*botSelectInfo));

    if event != QM_ACTIVATED {
        return;
    }

    for i in 0..(PLAYERGRID_ROWS * PLAYERGRID_COLS) as usize {
        b.pics[i].generic.flags &= !QMF_HIGHLIGHT;
        b.picbuttons[i].generic.flags |= QMF_PULSEIFFOCUS;
    }

    // set selected
    let i = (*(ptr as *mut menucommon_s)).id;
    (*b.pics.as_mut_ptr().offset(i as isize)).generic.flags |= QMF_HIGHLIGHT;
    (*b.picbuttons.as_mut_ptr().offset(i as isize)).generic.flags &= !QMF_PULSEIFFOCUS;
    b.selectedmodel = b.modelpage * MAX_MODELSPERPAGE + i;
}

/*
=================
UI_BotSelectMenu_BackEvent
=================
*/
fn UI_BotSelectMenu_BackEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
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
unsafe fn UI_BotSelectMenu_SelectEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let botSelectInfo: *mut botSelectInfo_t = ui.menu::<botSelectInfo_t>();
    let s_serveroptions: *mut serveroptions_t = ui.menu::<serveroptions_t>();
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu(ui);

    (*s_serveroptions).newBot = qtrue;
    Q_strncpyz(
        addr_of_mut!((*s_serveroptions).newBotName) as *mut c_char,
        (addr_of!((*botSelectInfo).botnames) as *const [c_char; 16])
            .offset(((*botSelectInfo).selectedmodel % MAX_MODELSPERPAGE) as isize) as *const c_char,
        16,
    );
}

/*
=================
UI_BotSelectMenu_Cache
=================
*/
pub unsafe fn UI_BotSelectMenu_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(BOTSELECT_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(BOTSELECT_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(BOTSELECT_ACCEPT0));
    trap_R_RegisterShaderNoMip(cstr_ptr(BOTSELECT_ACCEPT1));
    trap_R_RegisterShaderNoMip(cstr_ptr(BOTSELECT_SELECT));
    trap_R_RegisterShaderNoMip(cstr_ptr(BOTSELECT_SELECTED));
    trap_R_RegisterShaderNoMip(cstr_ptr(BOTSELECT_ARROWS));
    trap_R_RegisterShaderNoMip(cstr_ptr(BOTSELECT_ARROWSL));
    trap_R_RegisterShaderNoMip(cstr_ptr(BOTSELECT_ARROWSR));
}

unsafe fn UI_BotSelectMenu_Init(
    ui: &mut Ui,
    s_serveroptions: *mut serveroptions_t,
    bot: *mut c_char,
) -> Box<botSelectInfo_t> {
    let mut botSelectInfo_box: Box<botSelectInfo_t> = Box::<botSelectInfo_t>::new_zeroed().assume_init();
    let botSelectInfo: *mut botSelectInfo_t = &mut *botSelectInfo_box;
    let b = &mut *addr_of_mut!((*botSelectInfo));
    b.menu.wrapAround = qtrue;
    b.menu.fullscreen = qtrue;

    UI_BotSelectMenu_Cache();

    b.banner.generic.type_ = MTYPE_BTEXT;
    b.banner.generic.x = 320;
    b.banner.generic.y = 16;
    b.banner.string = c!("SELECT BOT") as *mut c_char;
    b.banner.color = color_white.as_ptr().cast_mut();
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
            p.generic.name = b.boticons[k].as_mut_ptr();
            p.width = 64;
            p.height = 64;
            p.focuspic = BOTSELECT_SELECTED as *mut c_char;
            p.focuscolor = colorRed.as_ptr().cast_mut();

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
            pb.focuspic = BOTSELECT_SELECT as *mut c_char;
            pb.focuscolor = colorRed.as_ptr().cast_mut();

            let pn = &mut b.picnames[k];
            pn.generic.type_ = MTYPE_TEXT;
            pn.generic.flags = QMF_SMALLFONT;
            pn.generic.x = x + 32;
            pn.generic.y = y + 64;
            pn.string = b.botnames[k].as_mut_ptr();
            pn.color = color_orange.as_ptr().cast_mut();
            pn.style = UI_CENTER | UI_SMALLFONT;

            x += 64 + 6;
            k += 1;
        }
        y += 64 + SMALLCHAR_HEIGHT + 6;
    }

    b.arrows.generic.type_ = MTYPE_BITMAP;
    b.arrows.generic.name = BOTSELECT_ARROWS as *mut c_char;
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
    b.left.focuspic = BOTSELECT_ARROWSL as *mut c_char;

    b.right.generic.type_ = MTYPE_BITMAP;
    b.right.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    b.right.generic.callback = Some(UI_BotSelectMenu_RightEvent);
    b.right.generic.x = 321;
    b.right.generic.y = 440;
    b.right.width = 64;
    b.right.height = 32;
    b.right.focuspic = BOTSELECT_ARROWSR as *mut c_char;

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

    Menu_AddItem(&mut b.menu, addr_of_mut!(b.banner) as *mut c_void);
    for i in 0..MAX_MODELSPERPAGE as usize {
        Menu_AddItem(&mut b.menu, addr_of_mut!(b.pics[i]) as *mut c_void);
        Menu_AddItem(&mut b.menu, addr_of_mut!(b.picbuttons[i]) as *mut c_void);
        Menu_AddItem(&mut b.menu, addr_of_mut!(b.picnames[i]) as *mut c_void);
    }
    Menu_AddItem(&mut b.menu, addr_of_mut!(b.arrows) as *mut c_void);
    Menu_AddItem(&mut b.menu, addr_of_mut!(b.left) as *mut c_void);
    Menu_AddItem(&mut b.menu, addr_of_mut!(b.right) as *mut c_void);
    Menu_AddItem(&mut b.menu, addr_of_mut!(b.back) as *mut c_void);
    Menu_AddItem(&mut b.menu, addr_of_mut!(b.go) as *mut c_void);

    UI_BotSelectMenu_BuildList(ui, botSelectInfo);
    UI_BotSelectMenu_Default(ui, botSelectInfo, bot);
    b.modelpage = b.selectedmodel / MAX_MODELSPERPAGE;
    UI_BotSelectMenu_UpdateGrid(ui, botSelectInfo, s_serveroptions);

    botSelectInfo_box
}

/*
=================
UI_BotSelectMenu
=================
*/
pub unsafe fn UI_BotSelectMenu(ui: &mut Ui, s_serveroptions: *mut serveroptions_t, bot: *mut c_char) {
    let botSelectInfo = UI_BotSelectMenu_Init(ui, s_serveroptions, bot);
    UI_PushMenu(ui, Menu::from(botSelectInfo));
}
