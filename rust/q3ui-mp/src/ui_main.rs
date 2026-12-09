//! code/ui/ui_main.c (missionpack): the Team Arena ui's main file: vmMain,
//! the display context (uiInfo.uiDC) the shared menu code (ui_shared.c)
//! draws and asks through, the owner-draw items, the menu scripts' commands,
//! the server browser, the feeders, the game info parsers, the cvars.
//!
//! Ported in two halves; what each holds:
//!
//! ui_main.c lines 1-3156: the tables at the top,
//! vmMain, AssetCache, the text painters (Text_Width ... Text_Paint_Limit),
//! _UI_Refresh, the menu file loading (GetMenuBuffer, Asset_Parse,
//! UI_ParseMenu, Load_Menu, UI_LoadMenus, UI_Load), the owner-draw painters
//! (UI_OwnerDraw and its UI_Draw* helpers, UI_OwnerDrawWidth,
//! UI_OwnerDrawVisible), the owner-draw key handlers (UI_OwnerDrawHandleKey
//! and its *_HandleKey helpers), UI_ServersSort, UI_LoadMods/Teams/Movies/
//! Demos, UI_StartSkirmish and UI_Update.
//!
//! Built as the native C module was, with MISSIONPACK and NDEBUG: the
//! #ifndef MISSIONPACK items (quake3worldMessage, numHandicaps,
//! UI_OpponentLeaderName, UI_AIIndex, UI_AIIndexFromName,
//! UI_OpponentLeaderHead, UI_OpponentLeaderModel) and _UI_Refresh's #ifndef
//! NDEBUG block are not here; UI_StartSinglePlayer is commented out in the
//! C. The six team-logo painters' common icon registration is one helper,
//! UI_RegisterTeamIcons, called where each repeats it.
//!
//! Found in the C (part a):
//! - Text_Width, Text_Height, Text_Paint, Text_PaintWithCursor and
//! Text_Paint_Limit index `font->glyphs[(int)*s]` with a signed char: a
//! byte from 0x80 up is a negative index, read before the glyph array
//! (the previous font, or the asset name pointers). Here such a byte uses
//! an all-zero glyph (no width or height, a 0x0 picture of shader 0); so
//! does a negative `cursor` in Text_PaintWithCursor (UI_GlyphFor).
//! - Array indexes taken from cvars, engine data or counts without a bound
//! (UI_At): handicapValues[20 - h / 5] (a NaN "handicap" makes h INT_MIN);
//! uiInfo.gameTypes[ui_gameType / ui_netGameType] and
//! joinGameTypes[ui_joinGameType] (the painters' range checks reset the
//! cvar but index with the old value, and `> numGameTypes` lets the count
//! through); mapList[map] (`map > mapCount` lets mapCount, MAX_MAPS, in)
//! and its timeToBeat[gtEnum]; netSources[4] and serverFilters[7] (`>`
//! checks; UI_OwnerDrawWidth's UI_NETSOURCE checks against
//! numJoinGameTypes); tierList[].maps[3] / gameTypes[3] (`j >
//! MAPS_PER_TIER`); movieList[movieIndex]; fxPic[effectsColor];
//! gamecodetoui[color1 - 1] in _UI_Init (color1 outside 1..7);
//! displayServers[index] in UI_FeederSelection's FEEDER_SERVERS (-1 from
//! an empty list: gcc reads currentServer, the word before, ahead of the
//! store to it);
//! teamList[-1] with no teams (UI_PriorOpponent, the team key handlers);
//! teamMembers[i] past TEAM_MEMBERS in UI_StartSkirmish (an arena's
//! teamMembers count is not bounded); playerNames / teamNames /
//! teamClientNums past 64 entries in UI_BuildPlayerList (sv_maxclients >
//! 64) and the reads of them (UI_OwnerDrawVisible,
//! UI_SelectedPlayer_HandleKey); _UI_Refresh's previousTimes[index % 4]
//! once index wraps negative. Outside the array a read here sees an
//! all-zero entry (a NULL string, which Text_Paint skips and va prints as
//! "(null)"; handle 0; count 0) and a write is dropped. The oracle
//! (rust/q3ref-ui/ub-patches/02-ui-ui_main.c.patch, UI_AT) does the same at
//! the ones the lockstep reaches.
//! - UI_DrawPlayerModel and UI_DrawOpponent strcpy cvar strings (up to 1023
//! chars from UI_Cvar_VariableString) into 64- and 256-byte buffers:
//! Q_strncpyz here, truncating.
//! - UI_Load passes lastName to Menus_ActivateByName uninitialised when no
//! menu has the focus (or it has no name): zeroed here, so "" is looked
//! up.
//! - UI_GetTeamColor is empty, so ui_shared's Script_SetTeamColor
//! ("setteamcolor") copies its uninitialised vec4_t into the item's
//! backColor: here it writes zeros (ub-patch 02 too).
//! - UI_DrawGLInfo's splitting loop never advances y, so it stores every
//! extension word in lines[64] and overruns it past 64 words: words past
//! 64 are not stored here.
//! - UI_LoadMovies / UI_LoadDemos compare the name's last 4 /
//! strlen(demoExt) chars with the extension even when the name is
//! shorter, reading before it (before the buffer for the first name):
//! such a name does not match here, as in the C for every later name
//! (the window then ends at the previous name's NUL).
//!
//! Notes for the merge: NUM_CROSSHAIRS (ui_shared.h's; not in
//! ui_shared_h.rs, which the cgame shares and whose cg_local.h defines it
//! too) and qsort (not in q3shared::libc) are declared in part a.
//!
//! ui_main.c from UI_RunMenuScript to the end: the
//! menu script commands, the server browser (display list, server status,
//! find player), the feeders, the teaminfo/gameinfo parsers, _UI_Init,
//! _UI_KeyEvent, _UI_MouseEvent, _UI_SetActiveMenu, the connect screen and
//! the cvars.
//!
//! Indexes the C takes from a cvar, a menu file or the list box without
//! checking them (ui_currentMap, ui_netGameType, ui_gameType, ui_joinGameType,
//! ui_serverFilterType, ui_currentNetMap, uiInfo.movieIndex / modIndex /
//! demoIndex / botIndex / currentServer / currentFoundPlayerServer, color1,
//! a bot number from ui_blueteam<n> / ui_redteam<n>, cg_selectedPlayer when
//! negative) are read through raw pointers at the address the C reads
//! (`ixb!`), as rust/q3ui does with its unchecked indexes.
//!
//! Found in the C (part b):
//! - UI_InsertServerIntoDisplayList: the shift loop starts at the new count,
//! so inserting into a list of MAX_DISPLAY_SERVERS-1 writes
//! displayServers[MAX_DISPLAY_SERVERS] (over numDisplayServers), and a full
//! list writes further past it. The port does not insert into a full list
//! and skips the shift's write past the array (it copies the stale entry
//! past the end of the list, which nothing reads).
//! - Team_Parse, Character_Parse, Alias_Parse, GameType_Parse, MapList_Parse:
//! the count stops at MAX_* (`count < MAX ? count++ : "last one replaced"`),
//! so the entry after the MAX-th is parsed into element [MAX], past the
//! array. The port parses it into [MAX-1], the "last one" the message
//! says is replaced.
//! - UI_FeederItemText: `netnames[atoi(nettype)]` is not checked, and the
//! engine's nettype for a LAN server is NA_IP (4), one past the 4-entry
//! table. The port uses "???" (the table's unknown entry) for an index
//! outside it.
//! - UI_DrawConnectScreen: `strcpy(text, va("Connecting to %s", servername))`
//! into 256 bytes with a servername of up to 1023 characters. The port
//! copies at most 255 characters.
//! - UI_BuildFindPlayerList: with numFoundPlayerServers 0 the "no servers
//! found" line goes to foundPlayerServerNames[-1]. The port does not write
//! it (no path leaves the count 0 with a search running).
//! - UI_BuildQ3Model_List: COM_StripExtension copies a file name up to its
//! dot into skinname[64] without a bound. The port copies at most 63
//! characters of a longer name.
//! - UI_HeadCountByTeam, UI_MapCountByGameType: `1 << j` / `1 << tIndex` /
//! `1 << game` with a count of 32 or more (more than 32 teams, a game type
//! number from gameinfo.txt). The port shifts by the count mod 32, as
//! x86's shl does.
//! - Kept as the C does them: UI_RunMenuScript's "orders" / "voiceOrders"
//! and UI_BuildQ3Model_List's Com_sprintf use a string from a menu file /
//! a directory name as the format; UI_BuildQ3Model_List compares each name
//! with q3HeadNames[q3HeadCount] (the slot being filled), not [k];
//! UI_GetServerStatusInfo's player number buffer (192 bytes) is passed a
//! negative size once it is full, which ends in Q_strncpyz's Com_Error.
//! - UI_OwnerDraw_Width and ArenaServers_MaxPing are #ifndef MISSIONPACK and
//! not compiled; not ported.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*
=======================================================================

USER INTERFACE MAIN

=======================================================================
*/

// use this to get a demo build without an explicit demo build, i.e. to get the demo ui files to build
//#define PRE_RELEASE_TADEMO

#[no_mangle]
pub static mut uiInfo: uiInfo_t = unsafe { std::mem::zeroed() };

#[used] // else LLVM makes it a relative lookup table and the C's array is gone
static mut MonthAbbrev: [*const c_char; 12] = [
    c!("Jan"),
    c!("Feb"),
    c!("Mar"),
    c!("Apr"),
    c!("May"),
    c!("Jun"),
    c!("Jul"),
    c!("Aug"),
    c!("Sep"),
    c!("Oct"),
    c!("Nov"),
    c!("Dec"),
];

#[used]
static mut skillLevels: [*const c_char; 5] =
    [c!("I Can Win"), c!("Bring It On"), c!("Hurt Me Plenty"), c!("Hardcore"), c!("Nightmare")];

const numSkillLevels: c_int = 5;

#[used]
static mut netSources: [*const c_char; 4] = [c!("Local"), c!("Mplayer"), c!("Internet"), c!("Favorites")];
const numNetSources: c_int = 4;

#[used]
static mut serverFilters: [serverFilter_t; 7] = [
    serverFilter_t { description: c!("All"), basedir: c!("") },
    serverFilter_t { description: c!("Quake 3 Arena"), basedir: c!("") },
    serverFilter_t { description: c!("Team Arena"), basedir: c!("missionpack") },
    serverFilter_t { description: c!("Rocket Arena"), basedir: c!("arena") },
    serverFilter_t { description: c!("Alliance"), basedir: c!("alliance20") },
    serverFilter_t { description: c!("Weapons Factory Arena"), basedir: c!("wfa") },
    serverFilter_t { description: c!("OSP"), basedir: c!("osp") },
];

#[used]
static mut teamArenaGameTypes: [*const c_char; 9] = [
    c!("FFA"),
    c!("TOURNAMENT"),
    c!("SP"),
    c!("TEAM DM"),
    c!("CTF"),
    c!("1FCTF"),
    c!("OVERLOAD"),
    c!("HARVESTER"),
    c!("TEAMTOURNAMENT"),
];

const numTeamArenaGameTypes: c_int = 9;

#[used]
static mut teamArenaGameNames: [*const c_char; 9] = [
    c!("Free For All"),
    c!("Tournament"),
    c!("Single Player"),
    c!("Team Deathmatch"),
    c!("Capture the Flag"),
    c!("One Flag CTF"),
    c!("Overload"),
    c!("Harvester"),
    c!("Team Tournament"),
];

const numServerFilters: c_int = 7;

#[used]
static mut sortKeys: [*const c_char; 5] =
    [c!("Server Name"), c!("Map Name"), c!("Open Player Spots"), c!("Game Type"), c!("Ping Time")];

#[used]
static mut netnames: [*mut c_char; 4] =
    [c!("???") as *mut c_char, c!("UDP") as *mut c_char, c!("IPX") as *mut c_char, null_mut()];

// (quake3worldMessage is #ifndef MISSIONPACK: not in this module)

#[used]
static mut gamecodetoui: [c_int; 7] = [4, 2, 3, 0, 5, 1, 6];
#[used]
static mut uitogamecode: [c_int; 7] = [4, 6, 2, 3, 1, 5, 7];

/*
================
vmMain

This is the only way control passes into the module.
This must be the very first function compiled into the .qvm file
================
*/
#[no_mangle]
pub static mut ui_new: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_debug: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_initialized: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_teamArenaFirstRun: vmCvar_t = unsafe { std::mem::zeroed() };

#[no_mangle]
#[allow(unused_variables)]
pub unsafe extern "C" fn vmMain(
    command: c_int,
    arg0: c_int,
    arg1: c_int,
    arg2: c_int,
    arg3: c_int,
    arg4: c_int,
    arg5: c_int,
    arg6: c_int,
    arg7: c_int,
    arg8: c_int,
    arg9: c_int,
    arg10: c_int,
    arg11: c_int,
) -> isize {
    match command as uiExport_t {
        UI_GETAPIVERSION => return UI_API_VERSION as isize,

        UI_INIT => {
            _UI_Init(arg0 as qboolean);
            return 0;
        }

        UI_SHUTDOWN => {
            _UI_Shutdown();
            return 0;
        }

        UI_KEY_EVENT => {
            _UI_KeyEvent(arg0, arg1 as qboolean);
            return 0;
        }

        UI_MOUSE_EVENT => {
            _UI_MouseEvent(arg0, arg1);
            return 0;
        }

        UI_REFRESH => {
            _UI_Refresh(arg0);
            return 0;
        }

        UI_IS_FULLSCREEN => return _UI_IsFullscreen() as isize,

        UI_SET_ACTIVE_MENU => {
            _UI_SetActiveMenu(arg0 as uiMenuCommand_t);
            return 0;
        }

        UI_CONSOLE_COMMAND => return UI_ConsoleCommand(arg0) as isize,

        UI_DRAW_CONNECT_SCREEN => {
            UI_DrawConnectScreen(arg0 as qboolean);
            return 0;
        }
        // mod authors need to observe this
        UI_HASUNIQUECDKEY => return qtrue as isize, // bk010117 - change this to qfalse for mods!
        _ => {}
    }

    -1
}

// ui_shared.h's (not in ui_shared_h.rs, which the cgame shares: cg_local.h
// defines it too)
const NUM_CROSSHAIRS: c_int = 10;

pub unsafe extern "C" fn AssetCache() {
    let mut n: c_int;
    //if (Assets.textFont == NULL) {
    //}
    //Assets.background = trap_R_RegisterShaderNoMip( ASSET_BACKGROUND );
    //Com_Printf("Menu Size: %i bytes\n", sizeof(Menus));
    uiInfo.uiDC.Assets.gradientBar = trap_R_RegisterShaderNoMip(ASSET_GRADIENTBAR.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.fxBasePic = trap_R_RegisterShaderNoMip(ART_FX_BASE.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.fxPic[0] = trap_R_RegisterShaderNoMip(ART_FX_RED.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.fxPic[1] = trap_R_RegisterShaderNoMip(ART_FX_YELLOW.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.fxPic[2] = trap_R_RegisterShaderNoMip(ART_FX_GREEN.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.fxPic[3] = trap_R_RegisterShaderNoMip(ART_FX_TEAL.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.fxPic[4] = trap_R_RegisterShaderNoMip(ART_FX_BLUE.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.fxPic[5] = trap_R_RegisterShaderNoMip(ART_FX_CYAN.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.fxPic[6] = trap_R_RegisterShaderNoMip(ART_FX_WHITE.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.scrollBar = trap_R_RegisterShaderNoMip(ASSET_SCROLLBAR.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.scrollBarArrowDown =
        trap_R_RegisterShaderNoMip(ASSET_SCROLLBAR_ARROWDOWN.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.scrollBarArrowUp = trap_R_RegisterShaderNoMip(ASSET_SCROLLBAR_ARROWUP.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.scrollBarArrowLeft =
        trap_R_RegisterShaderNoMip(ASSET_SCROLLBAR_ARROWLEFT.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.scrollBarArrowRight =
        trap_R_RegisterShaderNoMip(ASSET_SCROLLBAR_ARROWRIGHT.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.scrollBarThumb = trap_R_RegisterShaderNoMip(ASSET_SCROLL_THUMB.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.sliderBar = trap_R_RegisterShaderNoMip(ASSET_SLIDER_BAR.as_ptr() as *const c_char);
    uiInfo.uiDC.Assets.sliderThumb = trap_R_RegisterShaderNoMip(ASSET_SLIDER_THUMB.as_ptr() as *const c_char);

    n = 0;
    while n < NUM_CROSSHAIRS {
        uiInfo.uiDC.Assets.crosshairShader[n as usize] =
            trap_R_RegisterShaderNoMip(va(c"gfx/2d/crosshair%c".as_ptr(), b'a' as c_int + n));
        n += 1;
    }

    uiInfo.newHighScoreSound = trap_S_RegisterSound(c"sound/feedback/voc_newhighscore.wav".as_ptr(), qfalse);
}

pub unsafe extern "C" fn _UI_DrawSides(mut x: f32, mut y: f32, mut w: f32, mut h: f32, mut size: f32) {
    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    size *= uiInfo.uiDC.xscale;
    trap_R_DrawStretchPic(x, y, size, h, 0.0, 0.0, 0.0, 0.0, uiInfo.uiDC.whiteShader);
    trap_R_DrawStretchPic(x + w - size, y, size, h, 0.0, 0.0, 0.0, 0.0, uiInfo.uiDC.whiteShader);
}

pub unsafe extern "C" fn _UI_DrawTopBottom(mut x: f32, mut y: f32, mut w: f32, mut h: f32, mut size: f32) {
    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    size *= uiInfo.uiDC.yscale;
    trap_R_DrawStretchPic(x, y, w, size, 0.0, 0.0, 0.0, 0.0, uiInfo.uiDC.whiteShader);
    trap_R_DrawStretchPic(x, y + h - size, w, size, 0.0, 0.0, 0.0, 0.0, uiInfo.uiDC.whiteShader);
}
/*
================
UI_DrawRect

Coordinates are 640*480 virtual values
=================
*/
pub unsafe extern "C" fn _UI_DrawRect(x: f32, y: f32, width: f32, height: f32, size: f32, color: *const f32) {
    trap_R_SetColor(color);

    _UI_DrawTopBottom(x, y, width, height, size);
    _UI_DrawSides(x, y, width, height, size);

    trap_R_SetColor(null());
}

/// `&font->glyphs[(int)c]`; a negative index (a byte from 0x80 up, read
/// before the array in the C) gives `noGlyph`, all zero (see the module doc).
#[inline]
unsafe fn UI_GlyphFor(font: *mut fontInfo_t, c: c_char, noGlyph: *mut glyphInfo_t) -> *mut glyphInfo_t {
    if (c as c_int) < 0 {
        *noGlyph = std::mem::zeroed();
        return noGlyph;
    }
    addr_of_mut!((*font).glyphs[c as c_int as usize])
}

pub unsafe extern "C" fn Text_Width(text: *const c_char, scale: f32, limit: c_int) -> c_int {
    let mut count: c_int;
    let mut len: c_int;
    let mut out: f32;
    let mut glyph: *mut glyphInfo_t;
    let mut noGlyph: glyphInfo_t = std::mem::zeroed();
    let useScale: f32;
    let mut s: *const c_char = text;
    let mut font: *mut fontInfo_t = addr_of_mut!(uiInfo.uiDC.Assets.textFont);
    if scale <= ui_smallFont.value {
        font = addr_of_mut!(uiInfo.uiDC.Assets.smallFont);
    } else if scale >= ui_bigFont.value {
        font = addr_of_mut!(uiInfo.uiDC.Assets.bigFont);
    }
    useScale = scale * (*font).glyphScale;
    out = 0.0;
    if !text.is_null() {
        len = strlen(text) as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        count = 0;
        while !s.is_null() && *s != 0 && count < len {
            if Q_IsColorString(s) {
                s = s.add(2);
                continue;
            } else {
                glyph = UI_GlyphFor(font, *s, &mut noGlyph);
                out += (*glyph).xSkip as f32;
                s = s.add(1);
                count += 1;
            }
        }
    }
    c_ftoi(out * useScale)
}

pub unsafe extern "C" fn Text_Height(text: *const c_char, scale: f32, limit: c_int) -> c_int {
    let mut len: c_int;
    let mut count: c_int;
    let mut max: f32;
    let mut glyph: *mut glyphInfo_t;
    let mut noGlyph: glyphInfo_t = std::mem::zeroed();
    let useScale: f32;
    let mut s: *const c_char = text; // bk001206 - unsigned
    let mut font: *mut fontInfo_t = addr_of_mut!(uiInfo.uiDC.Assets.textFont);
    if scale <= ui_smallFont.value {
        font = addr_of_mut!(uiInfo.uiDC.Assets.smallFont);
    } else if scale >= ui_bigFont.value {
        font = addr_of_mut!(uiInfo.uiDC.Assets.bigFont);
    }
    useScale = scale * (*font).glyphScale;
    max = 0.0;
    if !text.is_null() {
        len = strlen(text) as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        count = 0;
        while !s.is_null() && *s != 0 && count < len {
            if Q_IsColorString(s) {
                s = s.add(2);
                continue;
            } else {
                glyph = UI_GlyphFor(font, *s, &mut noGlyph); // TTimo: FIXME: getting nasty warnings without the cast, hopefully this doesn't break the VM build
                if max < (*glyph).height as f32 {
                    max = (*glyph).height as f32;
                }
                s = s.add(1);
                count += 1;
            }
        }
    }
    c_ftoi(max * useScale)
}

pub unsafe extern "C" fn Text_PaintChar(
    mut x: f32,
    mut y: f32,
    width: f32,
    height: f32,
    scale: f32,
    s: f32,
    t: f32,
    s2: f32,
    t2: f32,
    hShader: qhandle_t,
) {
    let mut w: f32;
    let mut h: f32;
    w = width * scale;
    h = height * scale;
    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    trap_R_DrawStretchPic(x, y, w, h, s, t, s2, t2, hShader);
}

pub unsafe extern "C" fn Text_Paint(
    mut x: f32,
    y: f32,
    scale: f32,
    color: *mut vec_t,
    text: *const c_char,
    adjust: f32,
    limit: c_int,
    style: c_int,
) {
    let mut len: c_int;
    let mut count: c_int;
    let mut newColor: vec4_t = [0.0; 4];
    let mut glyph: *mut glyphInfo_t;
    let mut noGlyph: glyphInfo_t = std::mem::zeroed();
    let useScale: f32;
    let mut font: *mut fontInfo_t = addr_of_mut!(uiInfo.uiDC.Assets.textFont);
    if scale <= ui_smallFont.value {
        font = addr_of_mut!(uiInfo.uiDC.Assets.smallFont);
    } else if scale >= ui_bigFont.value {
        font = addr_of_mut!(uiInfo.uiDC.Assets.bigFont);
    }
    useScale = scale * (*font).glyphScale;
    if !text.is_null() {
        let mut s: *const c_char = text; // bk001206 - unsigned
        trap_R_SetColor(color);
        memcpy(newColor.as_mut_ptr() as *mut c_void, color as *const c_void, size_of::<vec4_t>());
        len = strlen(text) as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        count = 0;
        while !s.is_null() && *s != 0 && count < len {
            glyph = UI_GlyphFor(font, *s, &mut noGlyph); // TTimo: FIXME: getting nasty warnings without the cast, hopefully this doesn't break the VM build
            //int yadj = Assets.textFont.glyphs[text[i]].bottom + Assets.textFont.glyphs[text[i]].top;
            //float yadj = scale * (Assets.textFont.glyphs[text[i]].imageHeight - Assets.textFont.glyphs[text[i]].height);
            if Q_IsColorString(s) {
                memcpy(
                    newColor.as_mut_ptr() as *mut c_void,
                    g_color_table[ColorIndex(*s.add(1) as c_int) as usize].as_ptr() as *const c_void,
                    size_of::<vec4_t>(),
                );
                newColor[3] = *color.add(3);
                trap_R_SetColor(newColor.as_ptr());
                s = s.add(2);
                continue;
            } else {
                let yadj: f32 = useScale * (*glyph).top as f32;
                if style == ITEM_TEXTSTYLE_SHADOWED || style == ITEM_TEXTSTYLE_SHADOWEDMORE {
                    let ofs: c_int = if style == ITEM_TEXTSTYLE_SHADOWED { 1 } else { 2 };
                    colorBlack[3] = newColor[3];
                    trap_R_SetColor(colorBlack.as_ptr());
                    Text_PaintChar(
                        x + ofs as f32,
                        y - yadj + ofs as f32,
                        (*glyph).imageWidth as f32,
                        (*glyph).imageHeight as f32,
                        useScale,
                        (*glyph).s,
                        (*glyph).t,
                        (*glyph).s2,
                        (*glyph).t2,
                        (*glyph).glyph,
                    );
                    trap_R_SetColor(newColor.as_ptr());
                    colorBlack[3] = 1.0;
                }
                Text_PaintChar(
                    x,
                    y - yadj,
                    (*glyph).imageWidth as f32,
                    (*glyph).imageHeight as f32,
                    useScale,
                    (*glyph).s,
                    (*glyph).t,
                    (*glyph).s2,
                    (*glyph).t2,
                    (*glyph).glyph,
                );

                x += ((*glyph).xSkip as f32 * useScale) + adjust;
                s = s.add(1);
                count += 1;
            }
        }
        trap_R_SetColor(null());
    }
}

pub unsafe extern "C" fn Text_PaintWithCursor(
    mut x: f32,
    y: f32,
    scale: f32,
    color: *mut vec_t,
    text: *const c_char,
    cursorPos: c_int,
    cursor: c_char,
    limit: c_int,
    style: c_int,
) {
    let mut len: c_int;
    let mut count: c_int;
    let mut newColor: vec4_t = [0.0; 4];
    let mut glyph: *mut glyphInfo_t;
    let glyph2: *mut glyphInfo_t;
    let mut noGlyph: glyphInfo_t = std::mem::zeroed();
    let mut noGlyph2: glyphInfo_t = std::mem::zeroed();
    let mut yadj: f32;
    let useScale: f32;
    let mut font: *mut fontInfo_t = addr_of_mut!(uiInfo.uiDC.Assets.textFont);
    if scale <= ui_smallFont.value {
        font = addr_of_mut!(uiInfo.uiDC.Assets.smallFont);
    } else if scale >= ui_bigFont.value {
        font = addr_of_mut!(uiInfo.uiDC.Assets.bigFont);
    }
    useScale = scale * (*font).glyphScale;
    if !text.is_null() {
        let mut s: *const c_char = text; // bk001206 - unsigned
        trap_R_SetColor(color);
        memcpy(newColor.as_mut_ptr() as *mut c_void, color as *const c_void, size_of::<vec4_t>());
        len = strlen(text) as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        count = 0;
        glyph2 = UI_GlyphFor(font, cursor, &mut noGlyph2); // bk001206 - possible signed char
        while !s.is_null() && *s != 0 && count < len {
            glyph = UI_GlyphFor(font, *s, &mut noGlyph); // TTimo: FIXME: getting nasty warnings without the cast, hopefully this doesn't break the VM build
            //int yadj = Assets.textFont.glyphs[text[i]].bottom + Assets.textFont.glyphs[text[i]].top;
            //float yadj = scale * (Assets.textFont.glyphs[text[i]].imageHeight - Assets.textFont.glyphs[text[i]].height);
            if Q_IsColorString(s) {
                memcpy(
                    newColor.as_mut_ptr() as *mut c_void,
                    g_color_table[ColorIndex(*s.add(1) as c_int) as usize].as_ptr() as *const c_void,
                    size_of::<vec4_t>(),
                );
                newColor[3] = *color.add(3);
                trap_R_SetColor(newColor.as_ptr());
                s = s.add(2);
                continue;
            } else {
                yadj = useScale * (*glyph).top as f32;
                if style == ITEM_TEXTSTYLE_SHADOWED || style == ITEM_TEXTSTYLE_SHADOWEDMORE {
                    let ofs: c_int = if style == ITEM_TEXTSTYLE_SHADOWED { 1 } else { 2 };
                    colorBlack[3] = newColor[3];
                    trap_R_SetColor(colorBlack.as_ptr());
                    Text_PaintChar(
                        x + ofs as f32,
                        y - yadj + ofs as f32,
                        (*glyph).imageWidth as f32,
                        (*glyph).imageHeight as f32,
                        useScale,
                        (*glyph).s,
                        (*glyph).t,
                        (*glyph).s2,
                        (*glyph).t2,
                        (*glyph).glyph,
                    );
                    colorBlack[3] = 1.0;
                    trap_R_SetColor(newColor.as_ptr());
                }
                Text_PaintChar(
                    x,
                    y - yadj,
                    (*glyph).imageWidth as f32,
                    (*glyph).imageHeight as f32,
                    useScale,
                    (*glyph).s,
                    (*glyph).t,
                    (*glyph).s2,
                    (*glyph).t2,
                    (*glyph).glyph,
                );

                yadj = useScale * (*glyph2).top as f32;
                if count == cursorPos && ((uiInfo.uiDC.realTime / BLINK_DIVISOR) & 1) == 0 {
                    Text_PaintChar(
                        x,
                        y - yadj,
                        (*glyph2).imageWidth as f32,
                        (*glyph2).imageHeight as f32,
                        useScale,
                        (*glyph2).s,
                        (*glyph2).t,
                        (*glyph2).s2,
                        (*glyph2).t2,
                        (*glyph2).glyph,
                    );
                }

                x += (*glyph).xSkip as f32 * useScale;
                s = s.add(1);
                count += 1;
            }
        }
        // need to paint cursor at end of text
        if cursorPos == len && ((uiInfo.uiDC.realTime / BLINK_DIVISOR) & 1) == 0 {
            yadj = useScale * (*glyph2).top as f32;
            Text_PaintChar(
                x,
                y - yadj,
                (*glyph2).imageWidth as f32,
                (*glyph2).imageHeight as f32,
                useScale,
                (*glyph2).s,
                (*glyph2).t,
                (*glyph2).s2,
                (*glyph2).t2,
                (*glyph2).glyph,
            );
        }

        trap_R_SetColor(null());
    }
}

unsafe fn Text_Paint_Limit(
    maxX: *mut f32,
    mut x: f32,
    y: f32,
    scale: f32,
    color: *mut vec_t,
    text: *const c_char,
    adjust: f32,
    limit: c_int,
) {
    let mut len: c_int;
    let mut count: c_int;
    let mut newColor: vec4_t = [0.0; 4];
    let mut glyph: *mut glyphInfo_t;
    let mut noGlyph: glyphInfo_t = std::mem::zeroed();
    if !text.is_null() {
        let mut s: *const c_char = text; // bk001206 - unsigned
        let max: f32 = *maxX;
        let useScale: f32;
        let mut font: *mut fontInfo_t = addr_of_mut!(uiInfo.uiDC.Assets.textFont);
        if scale <= ui_smallFont.value {
            font = addr_of_mut!(uiInfo.uiDC.Assets.smallFont);
        } else if scale > ui_bigFont.value {
            font = addr_of_mut!(uiInfo.uiDC.Assets.bigFont);
        }
        useScale = scale * (*font).glyphScale;
        trap_R_SetColor(color);
        len = strlen(text) as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        count = 0;
        while !s.is_null() && *s != 0 && count < len {
            glyph = UI_GlyphFor(font, *s, &mut noGlyph); // TTimo: FIXME: getting nasty warnings without the cast, hopefully this doesn't break the VM build
            if Q_IsColorString(s) {
                memcpy(
                    newColor.as_mut_ptr() as *mut c_void,
                    g_color_table[ColorIndex(*s.add(1) as c_int) as usize].as_ptr() as *const c_void,
                    size_of::<vec4_t>(),
                );
                newColor[3] = *color.add(3);
                trap_R_SetColor(newColor.as_ptr());
                s = s.add(2);
                continue;
            } else {
                let yadj: f32 = useScale * (*glyph).top as f32;
                if Text_Width(s, useScale, 1) as f32 + x > max {
                    *maxX = 0.0;
                    break;
                }
                Text_PaintChar(
                    x,
                    y - yadj,
                    (*glyph).imageWidth as f32,
                    (*glyph).imageHeight as f32,
                    useScale,
                    (*glyph).s,
                    (*glyph).t,
                    (*glyph).s2,
                    (*glyph).t2,
                    (*glyph).glyph,
                );
                x += ((*glyph).xSkip as f32 * useScale) + adjust;
                *maxX = x;
                count += 1;
                s = s.add(1);
            }
        }
        trap_R_SetColor(null());
    }
}

pub unsafe extern "C" fn UI_ShowPostGame(newHigh: qboolean) {
    trap_Cvar_Set(c"cg_cameraOrbit".as_ptr(), c"0".as_ptr());
    trap_Cvar_Set(c"cg_thirdPerson".as_ptr(), c"0".as_ptr());
    trap_Cvar_Set(c"sv_killserver".as_ptr(), c"1".as_ptr());
    uiInfo.soundHighScore = newHigh;
    _UI_SetActiveMenu(UIMENU_POSTGAME);
}
/*
=================
_UI_Refresh
=================
*/

#[no_mangle]
pub static mut frameCount: c_int = 0;
#[no_mangle]
pub static mut startTime: c_int = 0;

const UI_FPS_FRAMES: c_int = 4;
pub unsafe extern "C" fn _UI_Refresh(realtime: c_int) {
    static mut index: c_int = 0;
    static mut previousTimes: [c_int; UI_FPS_FRAMES as usize] = [0; UI_FPS_FRAMES as usize];

    //if ( !( trap_Key_GetCatcher() & KEYCATCH_UI ) ) {
    //	return;
    //}

    uiInfo.uiDC.frameTime = realtime.wrapping_sub(uiInfo.uiDC.realTime);
    uiInfo.uiDC.realTime = realtime;

    let mut noneTime: c_int = 0;
    *UI_At(addr_of_mut!(previousTimes), index % UI_FPS_FRAMES, &mut noneTime) = uiInfo.uiDC.frameTime;
    index = index.wrapping_add(1);
    if index > UI_FPS_FRAMES {
        let mut i: c_int;
        let mut total: c_int;
        // average multiple frames together to smooth changes out a bit
        total = 0;
        i = 0;
        while i < UI_FPS_FRAMES {
            total = total.wrapping_add(previousTimes[i as usize]);
            i += 1;
        }
        if total == 0 {
            total = 1;
        }
        uiInfo.uiDC.FPS = c_div(1000 * UI_FPS_FRAMES, total) as f32;
    }

    UI_UpdateCvars();

    if Menu_Count() > 0 {
        // paint all the menus
        Menu_PaintAll();
        // refresh server browser list
        UI_DoServerRefresh();
        // refresh server status
        UI_BuildServerStatus(qfalse);
        // refresh find player list
        UI_BuildFindPlayerList(qfalse);
    }

    // draw cursor
    UI_SetColor(null());
    if Menu_Count() > 0 {
        UI_DrawHandlePic(
            (uiInfo.uiDC.cursorx - 16) as f32,
            (uiInfo.uiDC.cursory - 16) as f32,
            32.0,
            32.0,
            uiInfo.uiDC.Assets.cursor,
        );
    }

    // (the #ifndef NDEBUG debug block: the module is built with NDEBUG)
}

/*
=================
_UI_Shutdown
=================
*/
pub unsafe extern "C" fn _UI_Shutdown() {
    trap_LAN_SaveCachedServers();
}

#[no_mangle]
pub static mut defaultMenu: *mut c_char = null_mut();

pub unsafe extern "C" fn GetMenuBuffer(filename: *const c_char) -> *mut c_char {
    let len: c_int;
    let mut f: fileHandle_t = 0;
    static mut buf: [c_char; MAX_MENUFILE as usize] = [0; MAX_MENUFILE as usize];

    len = trap_FS_FOpenFile(filename, &mut f, FS_READ);
    if f == 0 {
        trap_Print(va(c"^1menu file not found: %s, using default\n".as_ptr(), filename));
        return defaultMenu;
    }
    if len >= MAX_MENUFILE {
        trap_Print(va(c"^1menu file too large: %s is %i, max allowed is %i".as_ptr(), filename, len, MAX_MENUFILE));
        trap_FS_FCloseFile(f);
        return defaultMenu;
    }

    trap_FS_Read(buf.as_mut_ptr() as *mut c_void, len, f);
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);
    //COM_Compress(buf);
    buf.as_mut_ptr()
}

pub unsafe extern "C" fn Asset_Parse(handle: c_int) -> qboolean {
    let mut token: pc_token_t = std::mem::zeroed();
    let mut tempStr: *const c_char = null();

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if Q_stricmp(token.string.as_ptr(), c"{".as_ptr()) != 0 {
        return qfalse;
    }

    loop {
        memset(addr_of_mut!(token) as *mut c_void, 0, size_of::<pc_token_t>());

        if trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }

        if Q_stricmp(token.string.as_ptr(), c"}".as_ptr()) == 0 {
            return qtrue;
        }

        // font
        if Q_stricmp(token.string.as_ptr(), c"font".as_ptr()) == 0 {
            let mut pointSize: c_int = 0;
            if PC_String_Parse(handle, &mut tempStr) == 0 || PC_Int_Parse(handle, &mut pointSize) == 0 {
                return qfalse;
            }
            trap_R_RegisterFont(tempStr, pointSize, addr_of_mut!(uiInfo.uiDC.Assets.textFont));
            uiInfo.uiDC.Assets.fontRegistered = qtrue;
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"smallFont".as_ptr()) == 0 {
            let mut pointSize: c_int = 0;
            if PC_String_Parse(handle, &mut tempStr) == 0 || PC_Int_Parse(handle, &mut pointSize) == 0 {
                return qfalse;
            }
            trap_R_RegisterFont(tempStr, pointSize, addr_of_mut!(uiInfo.uiDC.Assets.smallFont));
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"bigFont".as_ptr()) == 0 {
            let mut pointSize: c_int = 0;
            if PC_String_Parse(handle, &mut tempStr) == 0 || PC_Int_Parse(handle, &mut pointSize) == 0 {
                return qfalse;
            }
            trap_R_RegisterFont(tempStr, pointSize, addr_of_mut!(uiInfo.uiDC.Assets.bigFont));
            continue;
        }

        // gradientbar
        if Q_stricmp(token.string.as_ptr(), c"gradientbar".as_ptr()) == 0 {
            if PC_String_Parse(handle, &mut tempStr) == 0 {
                return qfalse;
            }
            uiInfo.uiDC.Assets.gradientBar = trap_R_RegisterShaderNoMip(tempStr);
            continue;
        }

        // enterMenuSound
        if Q_stricmp(token.string.as_ptr(), c"menuEnterSound".as_ptr()) == 0 {
            if PC_String_Parse(handle, &mut tempStr) == 0 {
                return qfalse;
            }
            uiInfo.uiDC.Assets.menuEnterSound = trap_S_RegisterSound(tempStr, qfalse);
            continue;
        }

        // exitMenuSound
        if Q_stricmp(token.string.as_ptr(), c"menuExitSound".as_ptr()) == 0 {
            if PC_String_Parse(handle, &mut tempStr) == 0 {
                return qfalse;
            }
            uiInfo.uiDC.Assets.menuExitSound = trap_S_RegisterSound(tempStr, qfalse);
            continue;
        }

        // itemFocusSound
        if Q_stricmp(token.string.as_ptr(), c"itemFocusSound".as_ptr()) == 0 {
            if PC_String_Parse(handle, &mut tempStr) == 0 {
                return qfalse;
            }
            uiInfo.uiDC.Assets.itemFocusSound = trap_S_RegisterSound(tempStr, qfalse);
            continue;
        }

        // menuBuzzSound
        if Q_stricmp(token.string.as_ptr(), c"menuBuzzSound".as_ptr()) == 0 {
            if PC_String_Parse(handle, &mut tempStr) == 0 {
                return qfalse;
            }
            uiInfo.uiDC.Assets.menuBuzzSound = trap_S_RegisterSound(tempStr, qfalse);
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"cursor".as_ptr()) == 0 {
            if PC_String_Parse(handle, addr_of_mut!(uiInfo.uiDC.Assets.cursorStr)) == 0 {
                return qfalse;
            }
            uiInfo.uiDC.Assets.cursor = trap_R_RegisterShaderNoMip(uiInfo.uiDC.Assets.cursorStr);
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"fadeClamp".as_ptr()) == 0 {
            if PC_Float_Parse(handle, addr_of_mut!(uiInfo.uiDC.Assets.fadeClamp)) == 0 {
                return qfalse;
            }
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"fadeCycle".as_ptr()) == 0 {
            if PC_Int_Parse(handle, addr_of_mut!(uiInfo.uiDC.Assets.fadeCycle)) == 0 {
                return qfalse;
            }
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"fadeAmount".as_ptr()) == 0 {
            if PC_Float_Parse(handle, addr_of_mut!(uiInfo.uiDC.Assets.fadeAmount)) == 0 {
                return qfalse;
            }
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"shadowX".as_ptr()) == 0 {
            if PC_Float_Parse(handle, addr_of_mut!(uiInfo.uiDC.Assets.shadowX)) == 0 {
                return qfalse;
            }
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"shadowY".as_ptr()) == 0 {
            if PC_Float_Parse(handle, addr_of_mut!(uiInfo.uiDC.Assets.shadowY)) == 0 {
                return qfalse;
            }
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"shadowColor".as_ptr()) == 0 {
            if PC_Color_Parse(handle, addr_of_mut!(uiInfo.uiDC.Assets.shadowColor)) == 0 {
                return qfalse;
            }
            uiInfo.uiDC.Assets.shadowFadeClamp = uiInfo.uiDC.Assets.shadowColor[3];
            continue;
        }
    }
}

pub unsafe extern "C" fn UI_Report() {
    String_Report();
    //Font_Report();
}

pub unsafe extern "C" fn UI_ParseMenu(menuFile: *const c_char) {
    let handle: c_int;
    let mut token: pc_token_t = std::mem::zeroed();

    Com_Printf(c"Parsing menu file:%s\n".as_ptr(), menuFile);

    handle = trap_PC_LoadSource(menuFile);
    if handle == 0 {
        return;
    }

    loop {
        memset(addr_of_mut!(token) as *mut c_void, 0, size_of::<pc_token_t>());
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            break;
        }

        //if ( Q_stricmp( token, "{" ) ) {
        //	Com_Printf( "Missing { in menu file\n" );
        //	break;
        //}

        //if ( menuCount == MAX_MENUS ) {
        //	Com_Printf( "Too many menus!\n" );
        //	break;
        //}

        if token.string[0] == b'}' as c_char {
            break;
        }

        if Q_stricmp(token.string.as_ptr(), c"assetGlobalDef".as_ptr()) == 0 {
            if Asset_Parse(handle) != 0 {
                continue;
            } else {
                break;
            }
        }

        if Q_stricmp(token.string.as_ptr(), c"menudef".as_ptr()) == 0 {
            // start a new menu
            Menu_New(handle);
        }
    }
    trap_PC_FreeSource(handle);
}

pub unsafe extern "C" fn Load_Menu(handle: c_int) -> qboolean {
    let mut token: pc_token_t = std::mem::zeroed();

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }

    loop {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }

        if token.string[0] == 0 {
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        UI_ParseMenu(token.string.as_ptr());
    }
}

pub unsafe extern "C" fn UI_LoadMenus(menuFile: *const c_char, reset: qboolean) {
    let mut token: pc_token_t = std::mem::zeroed();
    let mut handle: c_int;
    let start: c_int;

    start = trap_Milliseconds();

    handle = trap_PC_LoadSource(menuFile);
    if handle == 0 {
        trap_Error(va(c"^3menu file not found: %s, using default\n".as_ptr(), menuFile));
        handle = trap_PC_LoadSource(c"ui/menus.txt".as_ptr());
        if handle == 0 {
            trap_Error(va(c"^1default menu file not found: ui/menus.txt, unable to continue!\n".as_ptr(), menuFile));
        }
    }

    ui_new.integer = 1;

    if reset != 0 {
        Menu_Reset();
    }

    loop {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            break;
        }
        if token.string[0] == 0 || token.string[0] == b'}' as c_char {
            break;
        }

        if token.string[0] == b'}' as c_char {
            break;
        }

        if Q_stricmp(token.string.as_ptr(), c"loadmenu".as_ptr()) == 0 {
            if Load_Menu(handle) != 0 {
                continue;
            } else {
                break;
            }
        }
    }

    Com_Printf(c"UI menu load time = %d milli seconds\n".as_ptr(), trap_Milliseconds().wrapping_sub(start));

    trap_PC_FreeSource(handle);
}

pub unsafe extern "C" fn UI_Load() {
    // zeroed: the C leaves it uninitialised when no menu has the focus (see
    // the module doc)
    let mut lastName: [c_char; 1024] = [0; 1024];
    let menu: *mut menuDef_t = Menu_GetFocused();
    let mut menuSet: *mut c_char = UI_Cvar_VariableString(c"ui_menuFiles".as_ptr());
    if !menu.is_null() && !(*menu).window.name.is_null() {
        strcpy(lastName.as_mut_ptr(), (*menu).window.name);
    }
    if menuSet.is_null() || *menuSet == 0 {
        menuSet = c"ui/menus.txt".as_ptr() as *mut c_char;
    }

    String_Init();

    // (PRE_RELEASE_TADEMO is not defined)
    UI_ParseGameInfo(c"gameinfo.txt".as_ptr());
    UI_LoadArenas();

    UI_LoadMenus(menuSet, qtrue);
    Menus_CloseAll();
    Menus_ActivateByName(lastName.as_ptr());
}

#[used]
static mut handicapValues: [*const c_char; 21] = [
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
];
// (numHandicaps is #ifndef MISSIONPACK: not in this module)

/// `&a[i]` where the C indexes without a bound: an index outside the array
/// (undefined in the C) gives `scratch`, zeroed, so a read sees an empty
/// entry (NULL strings, 0 handles) and a write is dropped (see the module
/// doc).
#[inline]
unsafe fn UI_At<T, const N: usize>(a: *mut [T; N], i: c_int, scratch: *mut T) -> *mut T {
    if i >= 0 && (i as usize) < N {
        (a as *mut T).add(i as usize)
    } else {
        std::ptr::write_bytes(scratch, 0, 1);
        scratch
    }
}

unsafe fn UI_DrawHandicap(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let i: c_int;
    let h: c_int;
    let mut none: *const c_char = null();

    h = c_ftoi(Com_Clamp(5.0, 100.0, trap_Cvar_VariableValue(c"handicap".as_ptr())));
    i = 20i32.wrapping_sub(h / 5);

    Text_Paint((*rect).x, (*rect).y, scale, color, *UI_At(addr_of_mut!(handicapValues), i, &mut none), 0.0, 0, textStyle);
}

unsafe fn UI_DrawClanName(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    Text_Paint((*rect).x, (*rect).y, scale, color, UI_Cvar_VariableString(c"ui_teamName".as_ptr()), 0.0, 0, textStyle);
}

unsafe fn UI_SetCapFragLimits(uiVars: qboolean) {
    let mut cap: c_int = 5;
    let frag: c_int = 10;
    let mut gt: gameTypeInfo = std::mem::zeroed();
    if (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_gameType.integer, &mut gt)).gtEnum == GT_OBELISK {
        cap = 4;
    } else if (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_gameType.integer, &mut gt)).gtEnum == GT_HARVESTER {
        cap = 15;
    }
    if uiVars != 0 {
        trap_Cvar_Set(c"ui_captureLimit".as_ptr(), va(c"%d".as_ptr(), cap));
        trap_Cvar_Set(c"ui_fragLimit".as_ptr(), va(c"%d".as_ptr(), frag));
    } else {
        trap_Cvar_Set(c"capturelimit".as_ptr(), va(c"%d".as_ptr(), cap));
        trap_Cvar_Set(c"fraglimit".as_ptr(), va(c"%d".as_ptr(), frag));
    }
}
// ui_gameType assumes gametype 0 is -1 ALL and will not show
unsafe fn UI_DrawGameType(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut gt: gameTypeInfo = std::mem::zeroed();
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_gameType.integer, &mut gt)).gameType,
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawNetGameType(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut gt: gameTypeInfo = std::mem::zeroed();
    if ui_netGameType.integer < 0 || ui_netGameType.integer > uiInfo.numGameTypes {
        trap_Cvar_Set(c"ui_netGameType".as_ptr(), c"0".as_ptr());
        trap_Cvar_Set(c"ui_actualNetGameType".as_ptr(), c"0".as_ptr());
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_netGameType.integer, &mut gt)).gameType,
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawJoinGameType(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut gt: gameTypeInfo = std::mem::zeroed();
    if ui_joinGameType.integer < 0 || ui_joinGameType.integer > uiInfo.numJoinGameTypes {
        trap_Cvar_Set(c"ui_joinGameType".as_ptr(), c"0".as_ptr());
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        (*UI_At(addr_of_mut!(uiInfo.joinGameTypes), ui_joinGameType.integer, &mut gt)).gameType,
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_TeamIndexFromName(name: *const c_char) -> c_int {
    let mut i: c_int;

    if !name.is_null() && *name != 0 {
        i = 0;
        while i < uiInfo.teamCount {
            if Q_stricmp(name, uiInfo.teamList[i as usize].teamName) == 0 {
                return i;
            }
            i += 1;
        }
    }

    0
}

unsafe fn UI_DrawClanLogo(rect: *mut rectDef_t, _scale: f32, color: *mut vec_t) {
    let i: c_int;
    i = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    if i >= 0 && i < uiInfo.teamCount {
        let t: *mut teamInfo = addr_of_mut!(uiInfo.teamList[i as usize]);
        trap_R_SetColor(color);

        if (*t).teamIcon == -1 {
            (*t).teamIcon = trap_R_RegisterShaderNoMip((*t).imageName);
            (*t).teamIcon_Metal = trap_R_RegisterShaderNoMip(va(c"%s_metal".as_ptr(), (*t).imageName));
            (*t).teamIcon_Name = trap_R_RegisterShaderNoMip(va(c"%s_name".as_ptr(), (*t).imageName));
        }

        UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, (*t).teamIcon);
        trap_R_SetColor(null());
    }
}

unsafe fn UI_DrawClanCinematic(rect: *mut rectDef_t, _scale: f32, color: *mut vec_t) {
    let i: c_int;
    i = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    if i >= 0 && i < uiInfo.teamCount {
        let t: *mut teamInfo = addr_of_mut!(uiInfo.teamList[i as usize]);

        if (*t).cinematic >= -2 {
            if (*t).cinematic == -1 {
                (*t).cinematic =
                    trap_CIN_PlayCinematic(va(c"%s.roq".as_ptr(), (*t).imageName), 0, 0, 0, 0, CIN_loop | CIN_silent);
            }
            if (*t).cinematic >= 0 {
                trap_CIN_RunCinematic((*t).cinematic);
                trap_CIN_SetExtents(
                    (*t).cinematic,
                    c_ftoi((*rect).x),
                    c_ftoi((*rect).y),
                    c_ftoi((*rect).w),
                    c_ftoi((*rect).h),
                );
                trap_CIN_DrawCinematic((*t).cinematic);
            } else {
                trap_R_SetColor(color);
                UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, (*t).teamIcon_Metal);
                trap_R_SetColor(null());
                (*t).cinematic = -2;
            }
        } else {
            trap_R_SetColor(color);
            UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, (*t).teamIcon);
            trap_R_SetColor(null());
        }
    }
}

unsafe fn UI_DrawPreviewCinematic(rect: *mut rectDef_t, _scale: f32, _color: *mut vec_t) {
    let mut none: *const c_char = null();
    if uiInfo.previewMovie > -2 {
        uiInfo.previewMovie = trap_CIN_PlayCinematic(
            va(c"%s.roq".as_ptr(), *UI_At(addr_of_mut!(uiInfo.movieList), uiInfo.movieIndex, &mut none)),
            0,
            0,
            0,
            0,
            CIN_loop | CIN_silent,
        );
        if uiInfo.previewMovie >= 0 {
            trap_CIN_RunCinematic(uiInfo.previewMovie);
            trap_CIN_SetExtents(
                uiInfo.previewMovie,
                c_ftoi((*rect).x),
                c_ftoi((*rect).y),
                c_ftoi((*rect).w),
                c_ftoi((*rect).h),
            );
            trap_CIN_DrawCinematic(uiInfo.previewMovie);
        } else {
            uiInfo.previewMovie = -2;
        }
    }
}

unsafe fn UI_DrawSkill(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut i: c_int;
    i = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill".as_ptr()));
    if i < 1 || i > numSkillLevels {
        i = 1;
    }
    Text_Paint((*rect).x, (*rect).y, scale, color, skillLevels[(i - 1) as usize], 0.0, 0, textStyle);
}

unsafe fn UI_DrawTeamName(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, blue: qboolean, textStyle: c_int) {
    let i: c_int;
    i = UI_TeamIndexFromName(UI_Cvar_VariableString(if blue != 0 {
        c"ui_blueTeam".as_ptr()
    } else {
        c"ui_redTeam".as_ptr()
    }));
    if i >= 0 && i < uiInfo.teamCount {
        Text_Paint(
            (*rect).x,
            (*rect).y,
            scale,
            color,
            va(
                c"%s: %s".as_ptr(),
                if blue != 0 { c"Blue".as_ptr() } else { c"Red".as_ptr() },
                uiInfo.teamList[i as usize].teamName,
            ),
            0.0,
            0,
            textStyle,
        );
    }
}

unsafe fn UI_DrawTeamMember(
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    blue: qboolean,
    num: c_int,
    textStyle: c_int,
) {
    // 0 - None
    // 1 - Human
    // 2..NumCharacters - Bot
    let mut value: c_int = c_ftoi(trap_Cvar_VariableValue(va(
        if blue != 0 { c"ui_blueteam%i".as_ptr() } else { c"ui_redteam%i".as_ptr() },
        num,
    )));
    let text: *const c_char;
    if value <= 0 {
        text = c"Closed".as_ptr();
    } else if value == 1 {
        text = c"Human".as_ptr();
    } else {
        value -= 2;

        if ui_actualNetGameType.integer >= GT_TEAM {
            if value >= uiInfo.characterCount {
                value = 0;
            }
            let mut ch: characterInfo = std::mem::zeroed();
            text = (*UI_At(addr_of_mut!(uiInfo.characterList), value, &mut ch)).name;
        } else {
            if value >= UI_GetNumBots() {
                value = 0;
            }
            text = UI_GetBotNameByNumber(value);
        }
    }
    Text_Paint((*rect).x, (*rect).y, scale, color, text, 0.0, 0, textStyle);
}

unsafe fn UI_DrawEffects(rect: *mut rectDef_t, _scale: f32, _color: *mut vec_t) {
    let mut none: qhandle_t = 0;
    UI_DrawHandlePic((*rect).x, (*rect).y - 14.0, 128.0, 8.0, uiInfo.uiDC.Assets.fxBasePic);
    UI_DrawHandlePic(
        (*rect).x + uiInfo.effectsColor.wrapping_mul(16) as f32 + 8.0,
        (*rect).y - 16.0,
        16.0,
        12.0,
        *UI_At(addr_of_mut!(uiInfo.uiDC.Assets.fxPic), uiInfo.effectsColor, &mut none),
    );
}

unsafe fn UI_DrawMapPreview(rect: *mut rectDef_t, _scale: f32, _color: *mut vec_t, net: qboolean) {
    let mut map: c_int = if net != 0 { ui_currentNetMap.integer } else { ui_currentMap.integer };
    let mut none: mapInfo = std::mem::zeroed();
    if map < 0 || map > uiInfo.mapCount {
        if net != 0 {
            ui_currentNetMap.integer = 0;
            trap_Cvar_Set(c"ui_currentNetMap".as_ptr(), c"0".as_ptr());
        } else {
            ui_currentMap.integer = 0;
            trap_Cvar_Set(c"ui_currentMap".as_ptr(), c"0".as_ptr());
        }
        map = 0;
    }
    let m: *mut mapInfo = UI_At(addr_of_mut!(uiInfo.mapList), map, &mut none);

    if (*m).levelShot == -1 {
        (*m).levelShot = trap_R_RegisterShaderNoMip((*m).imageName);
    }

    if (*m).levelShot > 0 {
        UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, (*m).levelShot);
    } else {
        UI_DrawHandlePic(
            (*rect).x,
            (*rect).y,
            (*rect).w,
            (*rect).h,
            trap_R_RegisterShaderNoMip(c"menu/art/unknownmap".as_ptr()),
        );
    }
}

unsafe fn UI_DrawMapTimeToBeat(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let minutes: c_int;
    let seconds: c_int;
    let time: c_int;
    let mut noneMap: mapInfo = std::mem::zeroed();
    let mut noneGt: gameTypeInfo = std::mem::zeroed();
    let mut noneTime: c_int = 0;
    if ui_currentMap.integer < 0 || ui_currentMap.integer > uiInfo.mapCount {
        ui_currentMap.integer = 0;
        trap_Cvar_Set(c"ui_currentMap".as_ptr(), c"0".as_ptr());
    }

    time = *UI_At(
        addr_of_mut!((*UI_At(addr_of_mut!(uiInfo.mapList), ui_currentMap.integer, &mut noneMap)).timeToBeat),
        (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_gameType.integer, &mut noneGt)).gtEnum,
        &mut noneTime,
    );

    minutes = time / 60;
    seconds = time % 60;

    Text_Paint((*rect).x, (*rect).y, scale, color, va(c"%02i:%02i".as_ptr(), minutes, seconds), 0.0, 0, textStyle);
}

unsafe fn UI_DrawMapCinematic(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, net: qboolean) {
    let mut map: c_int = if net != 0 { ui_currentNetMap.integer } else { ui_currentMap.integer };
    let mut none: mapInfo = std::mem::zeroed();
    if map < 0 || map > uiInfo.mapCount {
        if net != 0 {
            ui_currentNetMap.integer = 0;
            trap_Cvar_Set(c"ui_currentNetMap".as_ptr(), c"0".as_ptr());
        } else {
            ui_currentMap.integer = 0;
            trap_Cvar_Set(c"ui_currentMap".as_ptr(), c"0".as_ptr());
        }
        map = 0;
    }
    let m: *mut mapInfo = UI_At(addr_of_mut!(uiInfo.mapList), map, &mut none);

    if (*m).cinematic >= -1 {
        if (*m).cinematic == -1 {
            (*m).cinematic =
                trap_CIN_PlayCinematic(va(c"%s.roq".as_ptr(), (*m).mapLoadName), 0, 0, 0, 0, CIN_loop | CIN_silent);
        }
        if (*m).cinematic >= 0 {
            trap_CIN_RunCinematic((*m).cinematic);
            trap_CIN_SetExtents(
                (*m).cinematic,
                c_ftoi((*rect).x),
                c_ftoi((*rect).y),
                c_ftoi((*rect).w),
                c_ftoi((*rect).h),
            );
            trap_CIN_DrawCinematic((*m).cinematic);
        } else {
            (*m).cinematic = -2;
        }
    } else {
        UI_DrawMapPreview(rect, scale, color, net);
    }
}

#[used] // else LLVM shrinks it to a bool and the C's int is gone
static mut updateModel: qboolean = qtrue;
#[used]
static mut q3Model: qboolean = qfalse;

unsafe fn UI_DrawPlayerModel(rect: *mut rectDef_t) {
    static mut info: playerInfo_t = unsafe { std::mem::zeroed() };
    // (strcpy in the C: Q_strncpyz here, see the module doc)
    let mut model: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut team: [c_char; 256] = [0; 256];
    let mut head: [c_char; 256] = [0; 256];
    let mut viewangles: vec3_t = [0.0; 3];
    let mut moveangles: vec3_t = [0.0; 3];

    if trap_Cvar_VariableValue(c"ui_Q3Model".as_ptr()) != 0.0 {
        Q_strncpyz(model.as_mut_ptr(), UI_Cvar_VariableString(c"model".as_ptr()), model.len() as c_int);
        Q_strncpyz(head.as_mut_ptr(), UI_Cvar_VariableString(c"headmodel".as_ptr()), head.len() as c_int);
        if q3Model == 0 {
            q3Model = qtrue;
            updateModel = qtrue;
        }
        team[0] = 0;
    } else {
        Q_strncpyz(team.as_mut_ptr(), UI_Cvar_VariableString(c"ui_teamName".as_ptr()), team.len() as c_int);
        Q_strncpyz(model.as_mut_ptr(), UI_Cvar_VariableString(c"team_model".as_ptr()), model.len() as c_int);
        Q_strncpyz(head.as_mut_ptr(), UI_Cvar_VariableString(c"team_headmodel".as_ptr()), head.len() as c_int);
        if q3Model != 0 {
            q3Model = qfalse;
            updateModel = qtrue;
        }
    }
    if updateModel != 0 {
        memset(addr_of_mut!(info) as *mut c_void, 0, size_of::<playerInfo_t>());
        viewangles[YAW] = (180 - 10) as f32;
        viewangles[PITCH] = 0.0;
        viewangles[ROLL] = 0.0;
        VectorClear(moveangles.as_mut_ptr());
        UI_PlayerInfo_SetModel(addr_of_mut!(info), model.as_ptr(), head.as_ptr(), team.as_mut_ptr());
        UI_PlayerInfo_SetInfo(
            addr_of_mut!(info),
            LEGS_IDLE,
            TORSO_STAND,
            viewangles.as_mut_ptr(),
            addr_of_mut!(vec3_origin) as *mut vec_t,
            WP_MACHINEGUN,
            qfalse,
        );
        //		UI_RegisterClientModelname( &info, model, head, team);
        updateModel = qfalse;
    }

    UI_DrawPlayer((*rect).x, (*rect).y, (*rect).w, (*rect).h, addr_of_mut!(info), uiInfo.uiDC.realTime / 2);
}

unsafe fn UI_DrawNetSource(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut none: *const c_char = null();
    if ui_netSource.integer < 0 || ui_netSource.integer > numNetSources {
        ui_netSource.integer = 0;
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        va(c"Source: %s".as_ptr(), *UI_At(addr_of_mut!(netSources), ui_netSource.integer, &mut none)),
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawNetMapPreview(rect: *mut rectDef_t, _scale: f32, _color: *mut vec_t) {
    if uiInfo.serverStatus.currentServerPreview > 0 {
        UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, uiInfo.serverStatus.currentServerPreview);
    } else {
        UI_DrawHandlePic(
            (*rect).x,
            (*rect).y,
            (*rect).w,
            (*rect).h,
            trap_R_RegisterShaderNoMip(c"menu/art/unknownmap".as_ptr()),
        );
    }
}

unsafe fn UI_DrawNetMapCinematic(rect: *mut rectDef_t, scale: f32, color: *mut vec_t) {
    if ui_currentNetMap.integer < 0 || ui_currentNetMap.integer > uiInfo.mapCount {
        ui_currentNetMap.integer = 0;
        trap_Cvar_Set(c"ui_currentNetMap".as_ptr(), c"0".as_ptr());
    }

    if uiInfo.serverStatus.currentServerCinematic >= 0 {
        trap_CIN_RunCinematic(uiInfo.serverStatus.currentServerCinematic);
        trap_CIN_SetExtents(
            uiInfo.serverStatus.currentServerCinematic,
            c_ftoi((*rect).x),
            c_ftoi((*rect).y),
            c_ftoi((*rect).w),
            c_ftoi((*rect).h),
        );
        trap_CIN_DrawCinematic(uiInfo.serverStatus.currentServerCinematic);
    } else {
        UI_DrawNetMapPreview(rect, scale, color);
    }
}

unsafe fn UI_DrawNetFilter(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut none: serverFilter_t = std::mem::zeroed();
    if ui_serverFilterType.integer < 0 || ui_serverFilterType.integer > numServerFilters {
        ui_serverFilterType.integer = 0;
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        va(
            c"Filter: %s".as_ptr(),
            (*UI_At(addr_of_mut!(serverFilters), ui_serverFilterType.integer, &mut none)).description,
        ),
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawTier(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut i: c_int;
    let mut none: tierInfo = std::mem::zeroed();
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier".as_ptr()));
    if i < 0 || i >= uiInfo.tierCount {
        i = 0;
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        va(c"Tier: %s".as_ptr(), (*UI_At(addr_of_mut!(uiInfo.tierList), i, &mut none)).tierName),
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawTierMap(rect: *mut rectDef_t, index: c_int) {
    let mut i: c_int;
    let mut none: tierInfo = std::mem::zeroed();
    let mut noneHandle: qhandle_t = 0;
    let mut noneMap: *const c_char = null();
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier".as_ptr()));
    if i < 0 || i >= uiInfo.tierCount {
        i = 0;
    }
    let t: *mut tierInfo = UI_At(addr_of_mut!(uiInfo.tierList), i, &mut none);

    if *UI_At(addr_of_mut!((*t).mapHandles), index, &mut noneHandle) == -1 {
        *UI_At(addr_of_mut!((*t).mapHandles), index, &mut noneHandle) = trap_R_RegisterShaderNoMip(va(
            c"levelshots/%s".as_ptr(),
            *UI_At(addr_of_mut!((*t).maps), index, &mut noneMap),
        ));
    }

    UI_DrawHandlePic(
        (*rect).x,
        (*rect).y,
        (*rect).w,
        (*rect).h,
        *UI_At(addr_of_mut!((*t).mapHandles), index, &mut noneHandle),
    );
}

unsafe fn UI_EnglishMapName(map: *const c_char) -> *const c_char {
    let mut i: c_int;
    i = 0;
    while i < uiInfo.mapCount {
        if Q_stricmp(map, uiInfo.mapList[i as usize].mapLoadName) == 0 {
            return uiInfo.mapList[i as usize].mapName;
        }
        i += 1;
    }
    c"".as_ptr()
}

unsafe fn UI_DrawTierMapName(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut i: c_int;
    let mut j: c_int;
    let mut none: tierInfo = std::mem::zeroed();
    let mut noneMap: *const c_char = null();
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier".as_ptr()));
    if i < 0 || i >= uiInfo.tierCount {
        i = 0;
    }
    j = c_ftoi(trap_Cvar_VariableValue(c"ui_currentMap".as_ptr()));
    if j < 0 || j > MAPS_PER_TIER {
        j = 0;
    }

    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        UI_EnglishMapName(*UI_At(addr_of_mut!((*UI_At(addr_of_mut!(uiInfo.tierList), i, &mut none)).maps), j, &mut noneMap)),
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawTierGameType(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut i: c_int;
    let mut j: c_int;
    let mut none: tierInfo = std::mem::zeroed();
    let mut noneGt: c_int = 0;
    let mut noneInfo: gameTypeInfo = std::mem::zeroed();
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier".as_ptr()));
    if i < 0 || i >= uiInfo.tierCount {
        i = 0;
    }
    j = c_ftoi(trap_Cvar_VariableValue(c"ui_currentMap".as_ptr()));
    if j < 0 || j > MAPS_PER_TIER {
        j = 0;
    }

    let gt: c_int =
        *UI_At(addr_of_mut!((*UI_At(addr_of_mut!(uiInfo.tierList), i, &mut none)).gameTypes), j, &mut noneGt);
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        (*UI_At(addr_of_mut!(uiInfo.gameTypes), gt, &mut noneInfo)).gameType,
        0.0,
        0,
        textStyle,
    );
}

// (UI_OpponentLeaderName is #ifndef MISSIONPACK: not in this module)

unsafe fn UI_AIFromName(name: *const c_char) -> *const c_char {
    let mut j: c_int;
    j = 0;
    while j < uiInfo.aliasCount {
        if Q_stricmp(uiInfo.aliasList[j as usize].name, name) == 0 {
            return uiInfo.aliasList[j as usize].ai;
        }
        j += 1;
    }
    c"James".as_ptr()
}

// (UI_AIIndex, UI_AIIndexFromName, UI_OpponentLeaderHead and
// UI_OpponentLeaderModel are #ifndef MISSIONPACK: not in this module)

#[used]
static mut updateOpponentModel: qboolean = qtrue;
unsafe fn UI_DrawOpponent(rect: *mut rectDef_t) {
    static mut info2: playerInfo_t = unsafe { std::mem::zeroed() };
    // (strcpy in the C: Q_strncpyz here, see the module doc)
    let mut model: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut headmodel: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut team: [c_char; 256] = [0; 256];
    let mut viewangles: vec3_t = [0.0; 3];
    let mut moveangles: vec3_t = [0.0; 3];

    if updateOpponentModel != 0 {
        Q_strncpyz(model.as_mut_ptr(), UI_Cvar_VariableString(c"ui_opponentModel".as_ptr()), model.len() as c_int);
        Q_strncpyz(
            headmodel.as_mut_ptr(),
            UI_Cvar_VariableString(c"ui_opponentModel".as_ptr()),
            headmodel.len() as c_int,
        );
        team[0] = 0;

        memset(addr_of_mut!(info2) as *mut c_void, 0, size_of::<playerInfo_t>());
        viewangles[YAW] = (180 - 10) as f32;
        viewangles[PITCH] = 0.0;
        viewangles[ROLL] = 0.0;
        VectorClear(moveangles.as_mut_ptr());
        UI_PlayerInfo_SetModel(addr_of_mut!(info2), model.as_ptr(), headmodel.as_ptr(), c"".as_ptr() as *mut c_char);
        UI_PlayerInfo_SetInfo(
            addr_of_mut!(info2),
            LEGS_IDLE,
            TORSO_STAND,
            viewangles.as_mut_ptr(),
            addr_of_mut!(vec3_origin) as *mut vec_t,
            WP_MACHINEGUN,
            qfalse,
        );
        UI_RegisterClientModelname(addr_of_mut!(info2), model.as_ptr(), headmodel.as_ptr(), team.as_ptr());
        updateOpponentModel = qfalse;
    }

    UI_DrawPlayer((*rect).x, (*rect).y, (*rect).w, (*rect).h, addr_of_mut!(info2), uiInfo.uiDC.realTime / 2);
}

unsafe fn UI_NextOpponent() {
    let mut i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));
    let j: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    let mut none: teamInfo = std::mem::zeroed();
    i += 1;
    if i >= uiInfo.teamCount {
        i = 0;
    }
    if i == j {
        i += 1;
        if i >= uiInfo.teamCount {
            i = 0;
        }
    }
    trap_Cvar_Set(c"ui_opponentName".as_ptr(), (*UI_At(addr_of_mut!(uiInfo.teamList), i, &mut none)).teamName);
}

unsafe fn UI_PriorOpponent() {
    let mut i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));
    let j: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    let mut none: teamInfo = std::mem::zeroed();
    i -= 1;
    if i < 0 {
        i = uiInfo.teamCount - 1;
    }
    if i == j {
        i -= 1;
        if i < 0 {
            i = uiInfo.teamCount - 1;
        }
    }
    trap_Cvar_Set(c"ui_opponentName".as_ptr(), (*UI_At(addr_of_mut!(uiInfo.teamList), i, &mut none)).teamName);
}

/// The team icons of UI_DrawPlayerLogo* / UI_DrawOpponentLogo*: the C
/// repeats this block in each of the six.
#[inline]
unsafe fn UI_RegisterTeamIcons(i: c_int) {
    if uiInfo.teamList[i as usize].teamIcon == -1 {
        uiInfo.teamList[i as usize].teamIcon = trap_R_RegisterShaderNoMip(uiInfo.teamList[i as usize].imageName);
        uiInfo.teamList[i as usize].teamIcon_Metal =
            trap_R_RegisterShaderNoMip(va(c"%s_metal".as_ptr(), uiInfo.teamList[i as usize].imageName));
        uiInfo.teamList[i as usize].teamIcon_Name =
            trap_R_RegisterShaderNoMip(va(c"%s_name".as_ptr(), uiInfo.teamList[i as usize].imageName));
    }
}

unsafe fn UI_DrawPlayerLogo(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));

    UI_RegisterTeamIcons(i);

    trap_R_SetColor(color);
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, uiInfo.teamList[i as usize].teamIcon);
    trap_R_SetColor(null());
}

unsafe fn UI_DrawPlayerLogoMetal(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    UI_RegisterTeamIcons(i);

    trap_R_SetColor(color);
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, uiInfo.teamList[i as usize].teamIcon_Metal);
    trap_R_SetColor(null());
}

unsafe fn UI_DrawPlayerLogoName(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    UI_RegisterTeamIcons(i);

    trap_R_SetColor(color);
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, uiInfo.teamList[i as usize].teamIcon_Name);
    trap_R_SetColor(null());
}

unsafe fn UI_DrawOpponentLogo(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));
    UI_RegisterTeamIcons(i);

    trap_R_SetColor(color);
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, uiInfo.teamList[i as usize].teamIcon);
    trap_R_SetColor(null());
}

unsafe fn UI_DrawOpponentLogoMetal(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));
    UI_RegisterTeamIcons(i);

    trap_R_SetColor(color);
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, uiInfo.teamList[i as usize].teamIcon_Metal);
    trap_R_SetColor(null());
}

unsafe fn UI_DrawOpponentLogoName(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));
    UI_RegisterTeamIcons(i);

    trap_R_SetColor(color);
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, uiInfo.teamList[i as usize].teamIcon_Name);
    trap_R_SetColor(null());
}

unsafe fn UI_DrawAllMapsSelection(
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    textStyle: c_int,
    net: qboolean,
) {
    let map: c_int = if net != 0 { ui_currentNetMap.integer } else { ui_currentMap.integer };
    if map >= 0 && map < uiInfo.mapCount {
        Text_Paint((*rect).x, (*rect).y, scale, color, uiInfo.mapList[map as usize].mapName, 0.0, 0, textStyle);
    }
}

unsafe fn UI_DrawOpponentName(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    Text_Paint((*rect).x, (*rect).y, scale, color, UI_Cvar_VariableString(c"ui_opponentName".as_ptr()), 0.0, 0, textStyle);
}

unsafe extern "C" fn UI_OwnerDrawWidth(ownerDraw: c_int, scale: f32) -> c_int {
    let mut i: c_int;
    let h: c_int;
    let mut value: c_int;
    let text: *const c_char;
    let mut s: *const c_char = null();
    let mut noneStr: *const c_char = null();
    let mut noneGt: gameTypeInfo = std::mem::zeroed();
    let mut noneAlias: aliasInfo = std::mem::zeroed();
    let mut noneFilter: serverFilter_t = std::mem::zeroed();

    match ownerDraw {
        UI_HANDICAP => {
            h = c_ftoi(Com_Clamp(5.0, 100.0, trap_Cvar_VariableValue(c"handicap".as_ptr())));
            i = 20i32.wrapping_sub(h / 5);
            s = *UI_At(addr_of_mut!(handicapValues), i, &mut noneStr);
        }
        UI_CLANNAME => {
            s = UI_Cvar_VariableString(c"ui_teamName".as_ptr());
        }
        UI_GAMETYPE => {
            s = (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_gameType.integer, &mut noneGt)).gameType;
        }
        UI_SKILL => {
            i = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill".as_ptr()));
            if i < 1 || i > numSkillLevels {
                i = 1;
            }
            s = skillLevels[(i - 1) as usize];
        }
        UI_BLUETEAMNAME => {
            i = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_blueTeam".as_ptr()));
            if i >= 0 && i < uiInfo.teamCount {
                s = va(c"%s: %s".as_ptr(), c"Blue".as_ptr(), uiInfo.teamList[i as usize].teamName);
            }
        }
        UI_REDTEAMNAME => {
            i = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_redTeam".as_ptr()));
            if i >= 0 && i < uiInfo.teamCount {
                s = va(c"%s: %s".as_ptr(), c"Red".as_ptr(), uiInfo.teamList[i as usize].teamName);
            }
        }
        UI_BLUETEAM1 | UI_BLUETEAM2 | UI_BLUETEAM3 | UI_BLUETEAM4 | UI_BLUETEAM5 => {
            value = c_ftoi(trap_Cvar_VariableValue(va(c"ui_blueteam%i".as_ptr(), ownerDraw - UI_BLUETEAM1 + 1)));
            if value <= 0 {
                text = c"Closed".as_ptr();
            } else if value == 1 {
                text = c"Human".as_ptr();
            } else {
                value -= 2;
                if value >= uiInfo.aliasCount {
                    value = 0;
                }
                text = (*UI_At(addr_of_mut!(uiInfo.aliasList), value, &mut noneAlias)).name;
            }
            s = va(c"%i. %s".as_ptr(), ownerDraw - UI_BLUETEAM1 + 1, text);
        }
        UI_REDTEAM1 | UI_REDTEAM2 | UI_REDTEAM3 | UI_REDTEAM4 | UI_REDTEAM5 => {
            value = c_ftoi(trap_Cvar_VariableValue(va(c"ui_redteam%i".as_ptr(), ownerDraw - UI_REDTEAM1 + 1)));
            if value <= 0 {
                text = c"Closed".as_ptr();
            } else if value == 1 {
                text = c"Human".as_ptr();
            } else {
                value -= 2;
                if value >= uiInfo.aliasCount {
                    value = 0;
                }
                text = (*UI_At(addr_of_mut!(uiInfo.aliasList), value, &mut noneAlias)).name;
            }
            s = va(c"%i. %s".as_ptr(), ownerDraw - UI_REDTEAM1 + 1, text);
        }
        UI_NETSOURCE => {
            if ui_netSource.integer < 0 || ui_netSource.integer > uiInfo.numJoinGameTypes {
                ui_netSource.integer = 0;
            }
            s = va(c"Source: %s".as_ptr(), *UI_At(addr_of_mut!(netSources), ui_netSource.integer, &mut noneStr));
        }
        UI_NETFILTER => {
            if ui_serverFilterType.integer < 0 || ui_serverFilterType.integer > numServerFilters {
                ui_serverFilterType.integer = 0;
            }
            s = va(
                c"Filter: %s".as_ptr(),
                (*UI_At(addr_of_mut!(serverFilters), ui_serverFilterType.integer, &mut noneFilter)).description,
            );
        }
        UI_TIER => {}
        UI_TIER_MAPNAME => {}
        UI_TIER_GAMETYPE => {}
        UI_ALLMAPS_SELECTION => {}
        UI_OPPONENT_NAME => {}
        UI_KEYBINDSTATUS => {
            if Display_KeyBindPending() != 0 {
                s = c"Waiting for new key... Press ESCAPE to cancel".as_ptr();
            } else {
                s = c"Press ENTER or CLICK to change, Press BACKSPACE to clear".as_ptr();
            }
        }
        UI_SERVERREFRESHDATE => {
            s = UI_Cvar_VariableString(va(c"ui_lastServerRefresh_%i".as_ptr(), ui_netSource.integer));
        }
        _ => {}
    }

    if !s.is_null() {
        return Text_Width(s, scale, 0);
    }
    0
}

#[allow(unused_assignments)]
unsafe fn UI_DrawBotName(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut value: c_int = uiInfo.botIndex;
    let game: c_int = c_ftoi(trap_Cvar_VariableValue(c"g_gametype".as_ptr()));
    let mut text: *const c_char = c"".as_ptr();
    let mut none: characterInfo = std::mem::zeroed();
    if game >= GT_TEAM {
        if value >= uiInfo.characterCount {
            value = 0;
        }
        text = (*UI_At(addr_of_mut!(uiInfo.characterList), value, &mut none)).name;
    } else {
        if value >= UI_GetNumBots() {
            value = 0;
        }
        text = UI_GetBotNameByNumber(value);
    }
    Text_Paint((*rect).x, (*rect).y, scale, color, text, 0.0, 0, textStyle);
}

unsafe fn UI_DrawBotSkill(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    if uiInfo.skillIndex >= 0 && uiInfo.skillIndex < numSkillLevels {
        Text_Paint((*rect).x, (*rect).y, scale, color, skillLevels[uiInfo.skillIndex as usize], 0.0, 0, textStyle);
    }
}

unsafe fn UI_DrawRedBlue(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        if uiInfo.redBlue == 0 { c"Red".as_ptr() } else { c"Blue".as_ptr() },
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawCrosshair(rect: *mut rectDef_t, _scale: f32, color: *mut vec_t) {
    trap_R_SetColor(color);
    if uiInfo.currentCrosshair < 0 || uiInfo.currentCrosshair >= NUM_CROSSHAIRS {
        uiInfo.currentCrosshair = 0;
    }
    UI_DrawHandlePic(
        (*rect).x,
        (*rect).y - (*rect).h,
        (*rect).w,
        (*rect).h,
        uiInfo.uiDC.Assets.crosshairShader[uiInfo.currentCrosshair as usize],
    );
    trap_R_SetColor(null());
}

/*
===============
UI_BuildPlayerList
===============
*/
unsafe fn UI_BuildPlayerList() {
    let mut cs: uiClientState_t = std::mem::zeroed();
    let mut n: c_int;
    let count: c_int;
    let team: c_int;
    let mut team2: c_int;
    let mut playerTeamNumber: c_int;
    let mut info: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut noneName: [c_char; 32] = [0; 32];
    let mut noneNum: c_int = 0;

    trap_GetClientState(&mut cs);
    trap_GetConfigString(CS_PLAYERS + cs.clientNum, info.as_mut_ptr(), MAX_INFO_STRING as c_int);
    uiInfo.playerNumber = cs.clientNum;
    uiInfo.teamLeader = atoi(Info_ValueForKey(info.as_ptr(), c"tl".as_ptr())) as qboolean;
    team = atoi(Info_ValueForKey(info.as_ptr(), c"t".as_ptr()));
    trap_GetConfigString(CS_SERVERINFO, info.as_mut_ptr(), info.len() as c_int);
    count = atoi(Info_ValueForKey(info.as_ptr(), c"sv_maxclients".as_ptr()));
    uiInfo.playerCount = 0;
    uiInfo.myTeamCount = 0;
    playerTeamNumber = 0;
    n = 0;
    while n < count {
        trap_GetConfigString(CS_PLAYERS + n, info.as_mut_ptr(), MAX_INFO_STRING as c_int);

        if info[0] != 0 {
            let name: *mut c_char =
                (*UI_At(addr_of_mut!(uiInfo.playerNames), uiInfo.playerCount, &mut noneName)).as_mut_ptr();
            Q_strncpyz(name, Info_ValueForKey(info.as_ptr(), c"n".as_ptr()), MAX_NAME_LENGTH as c_int);
            Q_CleanStr(name);
            uiInfo.playerCount += 1;
            team2 = atoi(Info_ValueForKey(info.as_ptr(), c"t".as_ptr()));
            if team2 == team {
                let name: *mut c_char =
                    (*UI_At(addr_of_mut!(uiInfo.teamNames), uiInfo.myTeamCount, &mut noneName)).as_mut_ptr();
                Q_strncpyz(name, Info_ValueForKey(info.as_ptr(), c"n".as_ptr()), MAX_NAME_LENGTH as c_int);
                Q_CleanStr(name);
                *UI_At(addr_of_mut!(uiInfo.teamClientNums), uiInfo.myTeamCount, &mut noneNum) = n;
                if uiInfo.playerNumber == n {
                    playerTeamNumber = uiInfo.myTeamCount;
                }
                uiInfo.myTeamCount += 1;
            }
        }
        n += 1;
    }

    if uiInfo.teamLeader == 0 {
        trap_Cvar_Set(c"cg_selectedPlayer".as_ptr(), va(c"%d".as_ptr(), playerTeamNumber));
    }

    n = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer".as_ptr()));
    if n < 0 || n > uiInfo.myTeamCount {
        n = 0;
    }
    if n < uiInfo.myTeamCount {
        trap_Cvar_Set(
            c"cg_selectedPlayerName".as_ptr(),
            (*UI_At(addr_of_mut!(uiInfo.teamNames), n, &mut noneName)).as_ptr(),
        );
    }
}

unsafe fn UI_DrawSelectedPlayer(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    if uiInfo.uiDC.realTime > uiInfo.playerRefresh {
        uiInfo.playerRefresh = uiInfo.uiDC.realTime.wrapping_add(3000);
        UI_BuildPlayerList();
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        if uiInfo.teamLeader != 0 {
            UI_Cvar_VariableString(c"cg_selectedPlayerName".as_ptr())
        } else {
            UI_Cvar_VariableString(c"name".as_ptr())
        },
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawServerRefreshDate(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    if uiInfo.serverStatus.refreshActive != 0 {
        let mut lowLight: vec4_t = [0.0; 4];
        let mut newColor: vec4_t = [0.0; 4];
        lowLight[0] = (0.8 * *color.add(0) as f64) as f32;
        lowLight[1] = (0.8 * *color.add(1) as f64) as f32;
        lowLight[2] = (0.8 * *color.add(2) as f64) as f32;
        lowLight[3] = (0.8 * *color.add(3) as f64) as f32;
        LerpColor(
            color,
            lowLight.as_mut_ptr(),
            newColor.as_mut_ptr(),
            (0.5 + 0.5 * ((uiInfo.uiDC.realTime / PULSE_DIVISOR) as f64).sin()) as f32,
        );
        Text_Paint(
            (*rect).x,
            (*rect).y,
            scale,
            newColor.as_mut_ptr(),
            va(
                c"Getting info for %d servers (ESC to cancel)".as_ptr(),
                trap_LAN_GetServerCount(ui_netSource.integer),
            ),
            0.0,
            0,
            textStyle,
        );
    } else {
        let mut buff: [c_char; 64] = [0; 64];
        Q_strncpyz(
            buff.as_mut_ptr(),
            UI_Cvar_VariableString(va(c"ui_lastServerRefresh_%i".as_ptr(), ui_netSource.integer)),
            64,
        );
        Text_Paint((*rect).x, (*rect).y, scale, color, va(c"Refresh Time: %s".as_ptr(), buff.as_ptr()), 0.0, 0, textStyle);
    }
}

unsafe fn UI_DrawServerMOTD(rect: *mut rectDef_t, scale: f32, color: *mut vec_t) {
    if uiInfo.serverStatus.motdLen != 0 {
        let mut maxX: f32;

        if uiInfo.serverStatus.motdWidth == -1 {
            uiInfo.serverStatus.motdWidth = 0;
            uiInfo.serverStatus.motdPaintX = c_ftoi((*rect).x + 1.0);
            uiInfo.serverStatus.motdPaintX2 = -1;
        }

        if uiInfo.serverStatus.motdOffset > uiInfo.serverStatus.motdLen {
            uiInfo.serverStatus.motdOffset = 0;
            uiInfo.serverStatus.motdPaintX = c_ftoi((*rect).x + 1.0);
            uiInfo.serverStatus.motdPaintX2 = -1;
        }

        if uiInfo.uiDC.realTime > uiInfo.serverStatus.motdTime {
            uiInfo.serverStatus.motdTime = uiInfo.uiDC.realTime.wrapping_add(10);
            if uiInfo.serverStatus.motdPaintX as f32 <= (*rect).x + 2.0 {
                if uiInfo.serverStatus.motdOffset < uiInfo.serverStatus.motdLen {
                    uiInfo.serverStatus.motdPaintX = uiInfo.serverStatus.motdPaintX.wrapping_add(
                        Text_Width(
                            uiInfo.serverStatus.motd.as_ptr().add(uiInfo.serverStatus.motdOffset as usize),
                            scale,
                            1,
                        ) - 1,
                    );
                    uiInfo.serverStatus.motdOffset += 1;
                } else {
                    uiInfo.serverStatus.motdOffset = 0;
                    if uiInfo.serverStatus.motdPaintX2 >= 0 {
                        uiInfo.serverStatus.motdPaintX = uiInfo.serverStatus.motdPaintX2;
                    } else {
                        uiInfo.serverStatus.motdPaintX = c_ftoi((*rect).x + (*rect).w - 2.0);
                    }
                    uiInfo.serverStatus.motdPaintX2 = -1;
                }
            } else {
                //serverStatus.motdPaintX--;
                uiInfo.serverStatus.motdPaintX = uiInfo.serverStatus.motdPaintX.wrapping_sub(2);
                if uiInfo.serverStatus.motdPaintX2 >= 0 {
                    //serverStatus.motdPaintX2--;
                    uiInfo.serverStatus.motdPaintX2 -= 2;
                }
            }
        }

        maxX = (*rect).x + (*rect).w - 2.0;
        Text_Paint_Limit(
            &mut maxX,
            uiInfo.serverStatus.motdPaintX as f32,
            (*rect).y + (*rect).h - 3.0,
            scale,
            color,
            uiInfo.serverStatus.motd.as_ptr().add(uiInfo.serverStatus.motdOffset as usize),
            0.0,
            0,
        );
        if uiInfo.serverStatus.motdPaintX2 >= 0 {
            let mut maxX2: f32 = (*rect).x + (*rect).w - 2.0;
            Text_Paint_Limit(
                &mut maxX2,
                uiInfo.serverStatus.motdPaintX2 as f32,
                (*rect).y + (*rect).h - 3.0,
                scale,
                color,
                uiInfo.serverStatus.motd.as_ptr(),
                0.0,
                uiInfo.serverStatus.motdOffset,
            );
        }
        if uiInfo.serverStatus.motdOffset != 0 && maxX > 0.0 {
            // if we have an offset ( we are skipping the first part of the string ) and we fit the string
            if uiInfo.serverStatus.motdPaintX2 == -1 {
                uiInfo.serverStatus.motdPaintX2 = c_ftoi((*rect).x + (*rect).w - 2.0);
            }
        } else {
            uiInfo.serverStatus.motdPaintX2 = -1;
        }
    }
}

unsafe fn UI_DrawKeyBindStatus(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    //	int ofs = 0; TTimo: unused
    if Display_KeyBindPending() != 0 {
        Text_Paint(
            (*rect).x,
            (*rect).y,
            scale,
            color,
            c"Waiting for new key... Press ESCAPE to cancel".as_ptr(),
            0.0,
            0,
            textStyle,
        );
    } else {
        Text_Paint(
            (*rect).x,
            (*rect).y,
            scale,
            color,
            c"Press ENTER or CLICK to change, Press BACKSPACE to clear".as_ptr(),
            0.0,
            0,
            textStyle,
        );
    }
}

unsafe fn UI_DrawGLInfo(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut eptr: *mut c_char;
    let mut buff: [c_char; 1024] = [0; 1024];
    let mut lines: [*const c_char; 64] = [null(); 64];
    let mut y: c_int;
    let mut numLines: c_int;
    let mut i: c_int;

    Text_Paint(
        (*rect).x + 2.0,
        (*rect).y,
        scale,
        color,
        va(c"VENDOR: %s".as_ptr(), uiInfo.uiDC.glconfig.vendor_string.as_ptr()),
        0.0,
        30,
        textStyle,
    );
    Text_Paint(
        (*rect).x + 2.0,
        (*rect).y + 15.0,
        scale,
        color,
        va(
            c"VERSION: %s: %s".as_ptr(),
            uiInfo.uiDC.glconfig.version_string.as_ptr(),
            uiInfo.uiDC.glconfig.renderer_string.as_ptr(),
        ),
        0.0,
        30,
        textStyle,
    );
    Text_Paint(
        (*rect).x + 2.0,
        (*rect).y + 30.0,
        scale,
        color,
        va(
            c"PIXELFORMAT: color(%d-bits) Z(%d-bits) stencil(%d-bits)".as_ptr(),
            uiInfo.uiDC.glconfig.colorBits,
            uiInfo.uiDC.glconfig.depthBits,
            uiInfo.uiDC.glconfig.stencilBits,
        ),
        0.0,
        30,
        textStyle,
    );

    // build null terminated extension strings
    // TTimo: https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=399
    // in TA this was not directly crashing, but displaying a nasty broken shader right in the middle
    // brought down the string size to 1024, there's not much that can be shown on the screen anyway
    Q_strncpyz(buff.as_mut_ptr(), uiInfo.uiDC.glconfig.extensions_string.as_ptr(), 1024);
    eptr = buff.as_mut_ptr();
    y = c_ftoi((*rect).y + 45.0);
    numLines = 0;
    while (y as f32) < (*rect).y + (*rect).h && *eptr != 0 {
        while *eptr != 0 && *eptr == b' ' as c_char {
            *eptr = 0;
            eptr = eptr.add(1);
        }

        // track start of valid string
        if *eptr != 0 && *eptr != b' ' as c_char {
            // (lines[64] overflows in the C past 64 words: not stored here,
            // see the module doc)
            if numLines < 64 {
                lines[numLines as usize] = eptr;
                numLines += 1;
            }
        }

        while *eptr != 0 && *eptr != b' ' as c_char {
            eptr = eptr.add(1);
        }
    }

    i = 0;
    while i < numLines {
        Text_Paint((*rect).x + 2.0, y as f32, scale, color, lines[i as usize], 0.0, 20, textStyle);
        i += 1;
        if i < numLines {
            Text_Paint((*rect).x + (*rect).w / 2.0, y as f32, scale, color, lines[i as usize], 0.0, 20, textStyle);
            i += 1;
        }
        y = y.wrapping_add(10);
        if y as f32 > (*rect).y + (*rect).h - 11.0 {
            break;
        }
    }
}

// FIXME: table drive
//
#[allow(unused_variables)]
unsafe extern "C" fn UI_OwnerDraw(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    text_x: f32,
    text_y: f32,
    ownerDraw: c_int,
    ownerDrawFlags: c_int,
    align: c_int,
    special: f32,
    scale: f32,
    color: *mut vec_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    let mut rect: rectDef_t = std::mem::zeroed();

    rect.x = x + text_x;
    rect.y = y + text_y;
    rect.w = w;
    rect.h = h;

    match ownerDraw {
        UI_HANDICAP => {
            UI_DrawHandicap(&mut rect, scale, color, textStyle);
        }
        UI_EFFECTS => {
            UI_DrawEffects(&mut rect, scale, color);
        }
        UI_PLAYERMODEL => {
            UI_DrawPlayerModel(&mut rect);
        }
        UI_CLANNAME => {
            UI_DrawClanName(&mut rect, scale, color, textStyle);
        }
        UI_CLANLOGO => {
            UI_DrawClanLogo(&mut rect, scale, color);
        }
        UI_CLANCINEMATIC => {
            UI_DrawClanCinematic(&mut rect, scale, color);
        }
        UI_PREVIEWCINEMATIC => {
            UI_DrawPreviewCinematic(&mut rect, scale, color);
        }
        UI_GAMETYPE => {
            UI_DrawGameType(&mut rect, scale, color, textStyle);
        }
        UI_NETGAMETYPE => {
            UI_DrawNetGameType(&mut rect, scale, color, textStyle);
        }
        UI_JOINGAMETYPE => {
            UI_DrawJoinGameType(&mut rect, scale, color, textStyle);
        }
        UI_MAPPREVIEW => {
            UI_DrawMapPreview(&mut rect, scale, color, qtrue);
        }
        UI_MAP_TIMETOBEAT => {
            UI_DrawMapTimeToBeat(&mut rect, scale, color, textStyle);
        }
        UI_MAPCINEMATIC => {
            UI_DrawMapCinematic(&mut rect, scale, color, qfalse);
        }
        UI_STARTMAPCINEMATIC => {
            UI_DrawMapCinematic(&mut rect, scale, color, qtrue);
        }
        UI_SKILL => {
            UI_DrawSkill(&mut rect, scale, color, textStyle);
        }
        UI_BLUETEAMNAME => {
            UI_DrawTeamName(&mut rect, scale, color, qtrue, textStyle);
        }
        UI_REDTEAMNAME => {
            UI_DrawTeamName(&mut rect, scale, color, qfalse, textStyle);
        }
        UI_BLUETEAM1 | UI_BLUETEAM2 | UI_BLUETEAM3 | UI_BLUETEAM4 | UI_BLUETEAM5 => {
            UI_DrawTeamMember(&mut rect, scale, color, qtrue, ownerDraw - UI_BLUETEAM1 + 1, textStyle);
        }
        UI_REDTEAM1 | UI_REDTEAM2 | UI_REDTEAM3 | UI_REDTEAM4 | UI_REDTEAM5 => {
            UI_DrawTeamMember(&mut rect, scale, color, qfalse, ownerDraw - UI_REDTEAM1 + 1, textStyle);
        }
        UI_NETSOURCE => {
            UI_DrawNetSource(&mut rect, scale, color, textStyle);
        }
        UI_NETMAPPREVIEW => {
            UI_DrawNetMapPreview(&mut rect, scale, color);
        }
        UI_NETMAPCINEMATIC => {
            UI_DrawNetMapCinematic(&mut rect, scale, color);
        }
        UI_NETFILTER => {
            UI_DrawNetFilter(&mut rect, scale, color, textStyle);
        }
        UI_TIER => {
            UI_DrawTier(&mut rect, scale, color, textStyle);
        }
        UI_OPPONENTMODEL => {
            UI_DrawOpponent(&mut rect);
        }
        UI_TIERMAP1 => {
            UI_DrawTierMap(&mut rect, 0);
        }
        UI_TIERMAP2 => {
            UI_DrawTierMap(&mut rect, 1);
        }
        UI_TIERMAP3 => {
            UI_DrawTierMap(&mut rect, 2);
        }
        UI_PLAYERLOGO => {
            UI_DrawPlayerLogo(&mut rect, color);
        }
        UI_PLAYERLOGO_METAL => {
            UI_DrawPlayerLogoMetal(&mut rect, color);
        }
        UI_PLAYERLOGO_NAME => {
            UI_DrawPlayerLogoName(&mut rect, color);
        }
        UI_OPPONENTLOGO => {
            UI_DrawOpponentLogo(&mut rect, color);
        }
        UI_OPPONENTLOGO_METAL => {
            UI_DrawOpponentLogoMetal(&mut rect, color);
        }
        UI_OPPONENTLOGO_NAME => {
            UI_DrawOpponentLogoName(&mut rect, color);
        }
        UI_TIER_MAPNAME => {
            UI_DrawTierMapName(&mut rect, scale, color, textStyle);
        }
        UI_TIER_GAMETYPE => {
            UI_DrawTierGameType(&mut rect, scale, color, textStyle);
        }
        UI_ALLMAPS_SELECTION => {
            UI_DrawAllMapsSelection(&mut rect, scale, color, textStyle, qtrue);
        }
        UI_MAPS_SELECTION => {
            UI_DrawAllMapsSelection(&mut rect, scale, color, textStyle, qfalse);
        }
        UI_OPPONENT_NAME => {
            UI_DrawOpponentName(&mut rect, scale, color, textStyle);
        }
        UI_BOTNAME => {
            UI_DrawBotName(&mut rect, scale, color, textStyle);
        }
        UI_BOTSKILL => {
            UI_DrawBotSkill(&mut rect, scale, color, textStyle);
        }
        UI_REDBLUE => {
            UI_DrawRedBlue(&mut rect, scale, color, textStyle);
        }
        UI_CROSSHAIR => {
            UI_DrawCrosshair(&mut rect, scale, color);
        }
        UI_SELECTEDPLAYER => {
            UI_DrawSelectedPlayer(&mut rect, scale, color, textStyle);
        }
        UI_SERVERREFRESHDATE => {
            UI_DrawServerRefreshDate(&mut rect, scale, color, textStyle);
        }
        UI_SERVERMOTD => {
            UI_DrawServerMOTD(&mut rect, scale, color);
        }
        UI_GLINFO => {
            UI_DrawGLInfo(&mut rect, scale, color, textStyle);
        }
        UI_KEYBINDSTATUS => {
            UI_DrawKeyBindStatus(&mut rect, scale, color, textStyle);
        }
        _ => {}
    }
}

unsafe extern "C" fn UI_OwnerDrawVisible(mut flags: c_int) -> qboolean {
    let mut vis: qboolean = qtrue;
    let mut noneNum: c_int = 0;
    let mut noneGt: gameTypeInfo = std::mem::zeroed();

    while flags != 0 {
        if flags & UI_SHOW_FFA != 0 {
            if trap_Cvar_VariableValue(c"g_gametype".as_ptr()) != GT_FFA as f32 {
                vis = qfalse;
            }
            flags &= !UI_SHOW_FFA;
        }

        if flags & UI_SHOW_NOTFFA != 0 {
            if trap_Cvar_VariableValue(c"g_gametype".as_ptr()) == GT_FFA as f32 {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NOTFFA;
        }

        if flags & UI_SHOW_LEADER != 0 {
            // these need to show when this client can give orders to a player or a group
            if uiInfo.teamLeader == 0 {
                vis = qfalse;
            } else {
                // if showing yourself
                if ui_selectedPlayer.integer < uiInfo.myTeamCount
                    && *UI_At(addr_of_mut!(uiInfo.teamClientNums), ui_selectedPlayer.integer, &mut noneNum)
                        == uiInfo.playerNumber
                {
                    vis = qfalse;
                }
            }
            flags &= !UI_SHOW_LEADER;
        }
        if flags & UI_SHOW_NOTLEADER != 0 {
            // these need to show when this client is assigning their own status or they are NOT the leader
            if uiInfo.teamLeader != 0 {
                // if not showing yourself
                if !(ui_selectedPlayer.integer < uiInfo.myTeamCount
                    && *UI_At(addr_of_mut!(uiInfo.teamClientNums), ui_selectedPlayer.integer, &mut noneNum)
                        == uiInfo.playerNumber)
                {
                    vis = qfalse;
                }
                // these need to show when this client can give orders to a player or a group
            }
            flags &= !UI_SHOW_NOTLEADER;
        }
        if flags & UI_SHOW_FAVORITESERVERS != 0 {
            // this assumes you only put this type of display flag on something showing in the proper context
            if ui_netSource.integer != AS_FAVORITES {
                vis = qfalse;
            }
            flags &= !UI_SHOW_FAVORITESERVERS;
        }
        if flags & UI_SHOW_NOTFAVORITESERVERS != 0 {
            // this assumes you only put this type of display flag on something showing in the proper context
            if ui_netSource.integer == AS_FAVORITES {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NOTFAVORITESERVERS;
        }
        if flags & UI_SHOW_ANYTEAMGAME != 0 {
            if (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_gameType.integer, &mut noneGt)).gtEnum <= GT_TEAM {
                vis = qfalse;
            }
            flags &= !UI_SHOW_ANYTEAMGAME;
        }
        if flags & UI_SHOW_ANYNONTEAMGAME != 0 {
            if (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_gameType.integer, &mut noneGt)).gtEnum > GT_TEAM {
                vis = qfalse;
            }
            flags &= !UI_SHOW_ANYNONTEAMGAME;
        }
        if flags & UI_SHOW_NETANYTEAMGAME != 0 {
            if (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_netGameType.integer, &mut noneGt)).gtEnum <= GT_TEAM {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NETANYTEAMGAME;
        }
        if flags & UI_SHOW_NETANYNONTEAMGAME != 0 {
            if (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_netGameType.integer, &mut noneGt)).gtEnum > GT_TEAM {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NETANYNONTEAMGAME;
        }
        if flags & UI_SHOW_NEWHIGHSCORE != 0 {
            if uiInfo.newHighScoreTime < uiInfo.uiDC.realTime {
                vis = qfalse;
            } else {
                if uiInfo.soundHighScore != 0 {
                    if trap_Cvar_VariableValue(c"sv_killserver".as_ptr()) == 0.0 {
                        // wait on server to go down before playing sound
                        trap_S_StartLocalSound(uiInfo.newHighScoreSound, CHAN_ANNOUNCER as c_int);
                        uiInfo.soundHighScore = qfalse;
                    }
                }
            }
            flags &= !UI_SHOW_NEWHIGHSCORE;
        }
        if flags & UI_SHOW_NEWBESTTIME != 0 {
            if uiInfo.newBestTime < uiInfo.uiDC.realTime {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NEWBESTTIME;
        }
        if flags & UI_SHOW_DEMOAVAILABLE != 0 {
            if uiInfo.demoAvailable == 0 {
                vis = qfalse;
            }
            flags &= !UI_SHOW_DEMOAVAILABLE;
        } else {
            flags = 0;
        }
    }
    vis
}

unsafe fn UI_Handicap_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut h: c_int;
        h = c_ftoi(Com_Clamp(5.0, 100.0, trap_Cvar_VariableValue(c"handicap".as_ptr())));
        if key == K_MOUSE2 as c_int {
            h = h.wrapping_sub(5);
        } else {
            h = h.wrapping_add(5);
        }
        if h > 100 {
            h = 5;
        } else if h < 0 {
            h = 100;
        }
        trap_Cvar_Set(c"handicap".as_ptr(), va(c"%i".as_ptr(), h));
        return qtrue;
    }
    qfalse
}

unsafe fn UI_Effects_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            uiInfo.effectsColor = uiInfo.effectsColor.wrapping_sub(1);
        } else {
            uiInfo.effectsColor = uiInfo.effectsColor.wrapping_add(1);
        }

        if uiInfo.effectsColor > 6 {
            uiInfo.effectsColor = 0;
        } else if uiInfo.effectsColor < 0 {
            uiInfo.effectsColor = 6;
        }

        trap_Cvar_SetValue(c"color1".as_ptr(), uitogamecode[uiInfo.effectsColor as usize] as f32);
        return qtrue;
    }
    qfalse
}

unsafe fn UI_ClanName_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut i: c_int;
        let mut none: teamInfo = std::mem::zeroed();
        i = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
        if uiInfo.teamList[i as usize].cinematic >= 0 {
            trap_CIN_StopCinematic(uiInfo.teamList[i as usize].cinematic);
            uiInfo.teamList[i as usize].cinematic = -1;
        }
        if key == K_MOUSE2 as c_int {
            i -= 1;
        } else {
            i += 1;
        }
        if i >= uiInfo.teamCount {
            i = 0;
        } else if i < 0 {
            i = uiInfo.teamCount - 1;
        }
        trap_Cvar_Set(c"ui_teamName".as_ptr(), (*UI_At(addr_of_mut!(uiInfo.teamList), i, &mut none)).teamName);
        UI_HeadCountByTeam();
        UI_FeederSelection(FEEDER_HEADS as f32, 0);
        updateModel = qtrue;
        return qtrue;
    }
    qfalse
}

unsafe fn UI_GameType_HandleKey(_flags: c_int, _special: *mut f32, key: c_int, resetMap: qboolean) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let oldCount: c_int = UI_MapCountByGameType(qtrue);
        let mut noneGt: gameTypeInfo = std::mem::zeroed();
        let mut noneMap: mapInfo = std::mem::zeroed();

        // hard coded mess here
        if key == K_MOUSE2 as c_int {
            ui_gameType.integer = ui_gameType.integer.wrapping_sub(1);
            if ui_gameType.integer == 2 {
                ui_gameType.integer = 1;
            } else if ui_gameType.integer < 2 {
                ui_gameType.integer = uiInfo.numGameTypes - 1;
            }
        } else {
            ui_gameType.integer = ui_gameType.integer.wrapping_add(1);
            if ui_gameType.integer >= uiInfo.numGameTypes {
                ui_gameType.integer = 1;
            } else if ui_gameType.integer == 2 {
                ui_gameType.integer = 3;
            }
        }

        if (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_gameType.integer, &mut noneGt)).gtEnum == GT_TOURNAMENT {
            trap_Cvar_Set(c"ui_Q3Model".as_ptr(), c"1".as_ptr());
        } else {
            trap_Cvar_Set(c"ui_Q3Model".as_ptr(), c"0".as_ptr());
        }

        trap_Cvar_Set(c"ui_gameType".as_ptr(), va(c"%d".as_ptr(), ui_gameType.integer));
        UI_SetCapFragLimits(qtrue);
        UI_LoadBestScores(
            (*UI_At(addr_of_mut!(uiInfo.mapList), ui_currentMap.integer, &mut noneMap)).mapLoadName,
            (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_gameType.integer, &mut noneGt)).gtEnum,
        );
        if resetMap != 0 && oldCount != UI_MapCountByGameType(qtrue) {
            trap_Cvar_Set(c"ui_currentMap".as_ptr(), c"0".as_ptr());
            Menu_SetFeederSelection(null_mut(), FEEDER_MAPS, 0, null());
        }
        return qtrue;
    }
    qfalse
}

unsafe fn UI_NetGameType_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut noneGt: gameTypeInfo = std::mem::zeroed();
        if key == K_MOUSE2 as c_int {
            ui_netGameType.integer = ui_netGameType.integer.wrapping_sub(1);
        } else {
            ui_netGameType.integer = ui_netGameType.integer.wrapping_add(1);
        }

        if ui_netGameType.integer < 0 {
            ui_netGameType.integer = uiInfo.numGameTypes - 1;
        } else if ui_netGameType.integer >= uiInfo.numGameTypes {
            ui_netGameType.integer = 0;
        }

        trap_Cvar_Set(c"ui_netGameType".as_ptr(), va(c"%d".as_ptr(), ui_netGameType.integer));
        trap_Cvar_Set(
            c"ui_actualnetGameType".as_ptr(),
            va(c"%d".as_ptr(), (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_netGameType.integer, &mut noneGt)).gtEnum),
        );
        trap_Cvar_Set(c"ui_currentNetMap".as_ptr(), c"0".as_ptr());
        UI_MapCountByGameType(qfalse);
        Menu_SetFeederSelection(null_mut(), FEEDER_ALLMAPS, 0, null());
        return qtrue;
    }
    qfalse
}

unsafe fn UI_JoinGameType_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui_joinGameType.integer = ui_joinGameType.integer.wrapping_sub(1);
        } else {
            ui_joinGameType.integer = ui_joinGameType.integer.wrapping_add(1);
        }

        if ui_joinGameType.integer < 0 {
            ui_joinGameType.integer = uiInfo.numJoinGameTypes - 1;
        } else if ui_joinGameType.integer >= uiInfo.numJoinGameTypes {
            ui_joinGameType.integer = 0;
        }

        trap_Cvar_Set(c"ui_joinGameType".as_ptr(), va(c"%d".as_ptr(), ui_joinGameType.integer));
        UI_BuildServerDisplayList(qtrue);
        return qtrue;
    }
    qfalse
}

unsafe fn UI_Skill_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut i: c_int = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill".as_ptr()));

        if key == K_MOUSE2 as c_int {
            i = i.wrapping_sub(1);
        } else {
            i = i.wrapping_add(1);
        }

        if i < 1 {
            i = numSkillLevels;
        } else if i > numSkillLevels {
            i = 1;
        }

        trap_Cvar_Set(c"g_spSkill".as_ptr(), va(c"%i".as_ptr(), i));
        return qtrue;
    }
    qfalse
}

unsafe fn UI_TeamName_HandleKey(_flags: c_int, _special: *mut f32, key: c_int, blue: qboolean) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut i: c_int;
        let mut none: teamInfo = std::mem::zeroed();
        i = UI_TeamIndexFromName(UI_Cvar_VariableString(if blue != 0 {
            c"ui_blueTeam".as_ptr()
        } else {
            c"ui_redTeam".as_ptr()
        }));

        if key == K_MOUSE2 as c_int {
            i -= 1;
        } else {
            i += 1;
        }

        if i >= uiInfo.teamCount {
            i = 0;
        } else if i < 0 {
            i = uiInfo.teamCount - 1;
        }

        trap_Cvar_Set(
            if blue != 0 { c"ui_blueTeam".as_ptr() } else { c"ui_redTeam".as_ptr() },
            (*UI_At(addr_of_mut!(uiInfo.teamList), i, &mut none)).teamName,
        );

        return qtrue;
    }
    qfalse
}

unsafe fn UI_TeamMember_HandleKey(
    _flags: c_int,
    _special: *mut f32,
    key: c_int,
    blue: qboolean,
    num: c_int,
) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        // 0 - None
        // 1 - Human
        // 2..NumCharacters - Bot
        let cvar: *mut c_char =
            va(if blue != 0 { c"ui_blueteam%i".as_ptr() } else { c"ui_redteam%i".as_ptr() }, num);
        let mut value: c_int = c_ftoi(trap_Cvar_VariableValue(cvar));

        if key == K_MOUSE2 as c_int {
            value = value.wrapping_sub(1);
        } else {
            value = value.wrapping_add(1);
        }

        if ui_actualNetGameType.integer >= GT_TEAM {
            if value >= uiInfo.characterCount + 2 {
                value = 0;
            } else if value < 0 {
                value = uiInfo.characterCount + 2 - 1;
            }
        } else {
            if value >= UI_GetNumBots() + 2 {
                value = 0;
            } else if value < 0 {
                value = UI_GetNumBots() + 2 - 1;
            }
        }

        trap_Cvar_Set(cvar, va(c"%i".as_ptr(), value));
        return qtrue;
    }
    qfalse
}

unsafe fn UI_NetSource_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui_netSource.integer = ui_netSource.integer.wrapping_sub(1);
            if ui_netSource.integer == AS_MPLAYER {
                ui_netSource.integer -= 1;
            }
        } else {
            ui_netSource.integer = ui_netSource.integer.wrapping_add(1);
            if ui_netSource.integer == AS_MPLAYER {
                ui_netSource.integer += 1;
            }
        }

        if ui_netSource.integer >= numNetSources {
            ui_netSource.integer = 0;
        } else if ui_netSource.integer < 0 {
            ui_netSource.integer = numNetSources - 1;
        }

        UI_BuildServerDisplayList(qtrue);
        if ui_netSource.integer != AS_GLOBAL {
            UI_StartServerRefresh(qtrue);
        }
        trap_Cvar_Set(c"ui_netSource".as_ptr(), va(c"%d".as_ptr(), ui_netSource.integer));
        return qtrue;
    }
    qfalse
}

unsafe fn UI_NetFilter_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui_serverFilterType.integer = ui_serverFilterType.integer.wrapping_sub(1);
        } else {
            ui_serverFilterType.integer = ui_serverFilterType.integer.wrapping_add(1);
        }

        if ui_serverFilterType.integer >= numServerFilters {
            ui_serverFilterType.integer = 0;
        } else if ui_serverFilterType.integer < 0 {
            ui_serverFilterType.integer = numServerFilters - 1;
        }
        UI_BuildServerDisplayList(qtrue);
        return qtrue;
    }
    qfalse
}

unsafe fn UI_OpponentName_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            UI_PriorOpponent();
        } else {
            UI_NextOpponent();
        }
        return qtrue;
    }
    qfalse
}

unsafe fn UI_BotName_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let game: c_int = c_ftoi(trap_Cvar_VariableValue(c"g_gametype".as_ptr()));
        let mut value: c_int = uiInfo.botIndex;

        if key == K_MOUSE2 as c_int {
            value = value.wrapping_sub(1);
        } else {
            value = value.wrapping_add(1);
        }

        if game >= GT_TEAM {
            if value >= uiInfo.characterCount + 2 {
                value = 0;
            } else if value < 0 {
                value = uiInfo.characterCount + 2 - 1;
            }
        } else {
            if value >= UI_GetNumBots() + 2 {
                value = 0;
            } else if value < 0 {
                value = UI_GetNumBots() + 2 - 1;
            }
        }
        uiInfo.botIndex = value;
        return qtrue;
    }
    qfalse
}

unsafe fn UI_BotSkill_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            uiInfo.skillIndex = uiInfo.skillIndex.wrapping_sub(1);
        } else {
            uiInfo.skillIndex = uiInfo.skillIndex.wrapping_add(1);
        }
        if uiInfo.skillIndex >= numSkillLevels {
            uiInfo.skillIndex = 0;
        } else if uiInfo.skillIndex < 0 {
            uiInfo.skillIndex = numSkillLevels - 1;
        }
        return qtrue;
    }
    qfalse
}

unsafe fn UI_RedBlue_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        uiInfo.redBlue ^= 1;
        return qtrue;
    }
    qfalse
}

unsafe fn UI_Crosshair_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            uiInfo.currentCrosshair = uiInfo.currentCrosshair.wrapping_sub(1);
        } else {
            uiInfo.currentCrosshair = uiInfo.currentCrosshair.wrapping_add(1);
        }

        if uiInfo.currentCrosshair >= NUM_CROSSHAIRS {
            uiInfo.currentCrosshair = 0;
        } else if uiInfo.currentCrosshair < 0 {
            uiInfo.currentCrosshair = NUM_CROSSHAIRS - 1;
        }
        trap_Cvar_Set(c"cg_drawCrosshair".as_ptr(), va(c"%d".as_ptr(), uiInfo.currentCrosshair));
        return qtrue;
    }
    qfalse
}

unsafe fn UI_SelectedPlayer_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut selected: c_int;
        let mut noneName: [c_char; 32] = [0; 32];

        UI_BuildPlayerList();
        if uiInfo.teamLeader == 0 {
            return qfalse;
        }
        selected = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer".as_ptr()));

        if key == K_MOUSE2 as c_int {
            selected = selected.wrapping_sub(1);
        } else {
            selected = selected.wrapping_add(1);
        }

        if selected > uiInfo.myTeamCount {
            selected = 0;
        } else if selected < 0 {
            selected = uiInfo.myTeamCount;
        }

        if selected == uiInfo.myTeamCount {
            trap_Cvar_Set(c"cg_selectedPlayerName".as_ptr(), c"Everyone".as_ptr());
        } else {
            trap_Cvar_Set(
                c"cg_selectedPlayerName".as_ptr(),
                (*UI_At(addr_of_mut!(uiInfo.teamNames), selected, &mut noneName)).as_ptr(),
            );
        }
        trap_Cvar_Set(c"cg_selectedPlayer".as_ptr(), va(c"%d".as_ptr(), selected));
    }
    qfalse
}

unsafe extern "C" fn UI_OwnerDrawHandleKey(ownerDraw: c_int, flags: c_int, special: *mut f32, key: c_int) -> qboolean {
    match ownerDraw {
        UI_HANDICAP => {
            return UI_Handicap_HandleKey(flags, special, key);
        }
        UI_EFFECTS => {
            return UI_Effects_HandleKey(flags, special, key);
        }
        UI_CLANNAME => {
            return UI_ClanName_HandleKey(flags, special, key);
        }
        UI_GAMETYPE => {
            return UI_GameType_HandleKey(flags, special, key, qtrue);
        }
        UI_NETGAMETYPE => {
            return UI_NetGameType_HandleKey(flags, special, key);
        }
        UI_JOINGAMETYPE => {
            return UI_JoinGameType_HandleKey(flags, special, key);
        }
        UI_SKILL => {
            return UI_Skill_HandleKey(flags, special, key);
        }
        UI_BLUETEAMNAME => {
            return UI_TeamName_HandleKey(flags, special, key, qtrue);
        }
        UI_REDTEAMNAME => {
            return UI_TeamName_HandleKey(flags, special, key, qfalse);
        }
        UI_BLUETEAM1 | UI_BLUETEAM2 | UI_BLUETEAM3 | UI_BLUETEAM4 | UI_BLUETEAM5 => {
            UI_TeamMember_HandleKey(flags, special, key, qtrue, ownerDraw - UI_BLUETEAM1 + 1);
        }
        UI_REDTEAM1 | UI_REDTEAM2 | UI_REDTEAM3 | UI_REDTEAM4 | UI_REDTEAM5 => {
            UI_TeamMember_HandleKey(flags, special, key, qfalse, ownerDraw - UI_REDTEAM1 + 1);
        }
        UI_NETSOURCE => {
            UI_NetSource_HandleKey(flags, special, key);
        }
        UI_NETFILTER => {
            UI_NetFilter_HandleKey(flags, special, key);
        }
        UI_OPPONENT_NAME => {
            UI_OpponentName_HandleKey(flags, special, key);
        }
        UI_BOTNAME => {
            return UI_BotName_HandleKey(flags, special, key);
        }
        UI_BOTSKILL => {
            return UI_BotSkill_HandleKey(flags, special, key);
        }
        UI_REDBLUE => {
            UI_RedBlue_HandleKey(flags, special, key);
        }
        UI_CROSSHAIR => {
            UI_Crosshair_HandleKey(flags, special, key);
        }
        UI_SELECTEDPLAYER => {
            UI_SelectedPlayer_HandleKey(flags, special, key);
        }
        _ => {}
    }

    qfalse
}

unsafe extern "C" fn UI_GetValue(_ownerDraw: c_int) -> f32 {
    0.0
}

extern "C" {
    // libc's (not in q3shared::libc)
    fn qsort(
        base: *mut c_void,
        nmemb: usize,
        size: usize,
        compar: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> c_int>,
    );
}

/*
=================
UI_ServersQsortCompare
=================
*/
unsafe extern "C" fn UI_ServersQsortCompare(arg1: *const c_void, arg2: *const c_void) -> c_int {
    trap_LAN_CompareServers(
        ui_netSource.integer,
        uiInfo.serverStatus.sortKey,
        uiInfo.serverStatus.sortDir,
        *(arg1 as *const c_int),
        *(arg2 as *const c_int),
    )
}

/*
=================
UI_ServersSort
=================
*/
pub unsafe extern "C" fn UI_ServersSort(column: c_int, force: qboolean) {
    if force == 0 {
        if uiInfo.serverStatus.sortKey == column {
            return;
        }
    }

    uiInfo.serverStatus.sortKey = column;
    qsort(
        uiInfo.serverStatus.displayServers.as_mut_ptr() as *mut c_void,
        uiInfo.serverStatus.numDisplayServers as usize,
        size_of::<c_int>(),
        Some(UI_ServersQsortCompare),
    );
}

// (UI_StartSinglePlayer is commented out in the C)

/*
===============
UI_LoadMods
===============
*/
unsafe fn UI_LoadMods() {
    let numdirs: c_int;
    let mut dirlist: [c_char; 2048] = [0; 2048];
    let mut dirptr: *mut c_char;
    let mut descptr: *mut c_char;
    let mut i: c_int;
    let mut dirlen: c_int;

    uiInfo.modCount = 0;
    numdirs = trap_FS_GetFileList(c"$modlist".as_ptr(), c"".as_ptr(), dirlist.as_mut_ptr(), dirlist.len() as c_int);
    dirptr = dirlist.as_mut_ptr();
    i = 0;
    while i < numdirs {
        dirlen = strlen(dirptr) as c_int + 1;
        descptr = dirptr.offset(dirlen as isize);
        uiInfo.modList[uiInfo.modCount as usize].modName = String_Alloc(dirptr);
        uiInfo.modList[uiInfo.modCount as usize].modDescr = String_Alloc(descptr);
        dirptr = dirptr.offset(dirlen as isize + strlen(descptr) as isize + 1);
        uiInfo.modCount += 1;
        if uiInfo.modCount >= MAX_MODS {
            break;
        }
        i += 1;
    }
}

/*
===============
UI_LoadTeams
===============
*/
unsafe fn UI_LoadTeams() {
    let mut teamList: [c_char; 4096] = [0; 4096];
    let mut teamName: *mut c_char;
    let mut i: c_int;
    let mut len: c_int;
    let count: c_int;

    count = trap_FS_GetFileList(c"".as_ptr(), c"team".as_ptr(), teamList.as_mut_ptr(), 4096);

    if count != 0 {
        teamName = teamList.as_mut_ptr();
        i = 0;
        while i < count {
            len = strlen(teamName) as c_int;
            UI_ParseTeamInfo(teamName);
            teamName = teamName.offset(len as isize + 1);
            i += 1;
        }
    }
}

/*
===============
UI_LoadMovies
===============
*/
unsafe fn UI_LoadMovies() {
    let mut movielist: [c_char; 4096] = [0; 4096];
    let mut moviename: *mut c_char;
    let mut i: c_int;
    let mut len: c_int;

    uiInfo.movieCount = trap_FS_GetFileList(c"video".as_ptr(), c"roq".as_ptr(), movielist.as_mut_ptr(), 4096);

    if uiInfo.movieCount != 0 {
        if uiInfo.movieCount > MAX_MOVIES {
            uiInfo.movieCount = MAX_MOVIES;
        }
        moviename = movielist.as_mut_ptr();
        i = 0;
        while i < uiInfo.movieCount {
            len = strlen(moviename) as c_int;
            // (a name shorter than 4: the C compares from before the name,
            // see the module doc)
            if len >= 4 && Q_stricmp(moviename.offset(len as isize - 4), c".roq".as_ptr()) == 0 {
                *moviename.offset(len as isize - 4) = 0;
            }
            Q_strupr(moviename);
            uiInfo.movieList[i as usize] = String_Alloc(moviename);
            moviename = moviename.offset(len as isize + 1);
            i += 1;
        }
    }
}

/*
===============
UI_LoadDemos
===============
*/
unsafe fn UI_LoadDemos() {
    let mut demolist: [c_char; 4096] = [0; 4096];
    let mut demoExt: [c_char; 32] = [0; 32];
    let mut demoname: *mut c_char;
    let mut i: c_int;
    let mut len: c_int;

    Com_sprintf(
        demoExt.as_mut_ptr(),
        demoExt.len() as c_int,
        c"dm_%d".as_ptr(),
        c_ftoi(trap_Cvar_VariableValue(c"protocol".as_ptr())),
    );

    uiInfo.demoCount = trap_FS_GetFileList(c"demos".as_ptr(), demoExt.as_ptr(), demolist.as_mut_ptr(), 4096);

    Com_sprintf(
        demoExt.as_mut_ptr(),
        demoExt.len() as c_int,
        c".dm_%d".as_ptr(),
        c_ftoi(trap_Cvar_VariableValue(c"protocol".as_ptr())),
    );

    if uiInfo.demoCount != 0 {
        if uiInfo.demoCount > MAX_DEMOS {
            uiInfo.demoCount = MAX_DEMOS;
        }
        demoname = demolist.as_mut_ptr();
        i = 0;
        while i < uiInfo.demoCount {
            len = strlen(demoname) as c_int;
            let extLen: usize = strlen(demoExt.as_ptr());
            // (a name shorter than the extension: the C compares from before
            // the name, see the module doc)
            if len as usize >= extLen
                && Q_stricmp(demoname.add(len as usize - extLen), demoExt.as_ptr()) == 0
            {
                *demoname.add(len as usize - strlen(demoExt.as_ptr())) = 0;
            }
            Q_strupr(demoname);
            uiInfo.demoList[i as usize] = String_Alloc(demoname);
            demoname = demoname.offset(len as isize + 1);
            i += 1;
        }
    }
}

unsafe fn UI_SetNextMap(actual: c_int, index: c_int) -> qboolean {
    let mut i: c_int;
    i = actual + 1;
    while i < uiInfo.mapCount {
        if uiInfo.mapList[i as usize].active != 0 {
            Menu_SetFeederSelection(null_mut(), FEEDER_MAPS, index + 1, c"skirmish".as_ptr());
            return qtrue;
        }
        i += 1;
    }
    qfalse
}

unsafe fn UI_StartSkirmish(next: qboolean) {
    let mut i: c_int;
    let mut k: c_int;
    let g: c_int;
    let mut delay: c_int;
    let mut temp: c_int;
    let skill: f32;
    let mut buff: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    let mut noneGt: gameTypeInfo = std::mem::zeroed();
    let mut noneMap: mapInfo = std::mem::zeroed();
    let mut noneMember: *const c_char = null();

    if next != 0 {
        let mut actual: c_int = 0;
        let index: c_int = c_ftoi(trap_Cvar_VariableValue(c"ui_mapIndex".as_ptr()));
        UI_MapCountByGameType(qtrue);
        UI_SelectedMap(index, &mut actual);
        if UI_SetNextMap(actual, index) != 0 {
        } else {
            UI_GameType_HandleKey(0, null_mut(), K_MOUSE1 as c_int, qfalse);
            UI_MapCountByGameType(qtrue);
            Menu_SetFeederSelection(null_mut(), FEEDER_MAPS, 0, c"skirmish".as_ptr());
        }
    }

    g = (*UI_At(addr_of_mut!(uiInfo.gameTypes), ui_gameType.integer, &mut noneGt)).gtEnum;
    trap_Cvar_SetValue(c"g_gametype".as_ptr(), g as f32);
    trap_Cmd_ExecuteText(
        EXEC_APPEND as c_int,
        va(
            c"wait ; wait ; map %s\n".as_ptr(),
            (*UI_At(addr_of_mut!(uiInfo.mapList), ui_currentMap.integer, &mut noneMap)).mapLoadName,
        ),
    );
    skill = trap_Cvar_VariableValue(c"g_spSkill".as_ptr());
    trap_Cvar_Set(
        c"ui_scoreMap".as_ptr(),
        (*UI_At(addr_of_mut!(uiInfo.mapList), ui_currentMap.integer, &mut noneMap)).mapName,
    );

    k = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));

    trap_Cvar_Set(c"ui_singlePlayerActive".as_ptr(), c"1".as_ptr());

    // set up sp overrides, will be replaced on postgame
    temp = c_ftoi(trap_Cvar_VariableValue(c"capturelimit".as_ptr()));
    trap_Cvar_Set(c"ui_saveCaptureLimit".as_ptr(), va(c"%i".as_ptr(), temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"fraglimit".as_ptr()));
    trap_Cvar_Set(c"ui_saveFragLimit".as_ptr(), va(c"%i".as_ptr(), temp));

    UI_SetCapFragLimits(qfalse);

    temp = c_ftoi(trap_Cvar_VariableValue(c"cg_drawTimer".as_ptr()));
    trap_Cvar_Set(c"ui_drawTimer".as_ptr(), va(c"%i".as_ptr(), temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"g_doWarmup".as_ptr()));
    trap_Cvar_Set(c"ui_doWarmup".as_ptr(), va(c"%i".as_ptr(), temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"g_friendlyFire".as_ptr()));
    trap_Cvar_Set(c"ui_friendlyFire".as_ptr(), va(c"%i".as_ptr(), temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"sv_maxClients".as_ptr()));
    trap_Cvar_Set(c"ui_maxClients".as_ptr(), va(c"%i".as_ptr(), temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"g_warmup".as_ptr()));
    trap_Cvar_Set(c"ui_Warmup".as_ptr(), va(c"%i".as_ptr(), temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"sv_pure".as_ptr()));
    trap_Cvar_Set(c"ui_pure".as_ptr(), va(c"%i".as_ptr(), temp));

    trap_Cvar_Set(c"cg_cameraOrbit".as_ptr(), c"0".as_ptr());
    trap_Cvar_Set(c"cg_thirdPerson".as_ptr(), c"0".as_ptr());
    trap_Cvar_Set(c"cg_drawTimer".as_ptr(), c"1".as_ptr());
    trap_Cvar_Set(c"g_doWarmup".as_ptr(), c"1".as_ptr());
    trap_Cvar_Set(c"g_warmup".as_ptr(), c"15".as_ptr());
    trap_Cvar_Set(c"sv_pure".as_ptr(), c"0".as_ptr());
    trap_Cvar_Set(c"g_friendlyFire".as_ptr(), c"0".as_ptr());
    trap_Cvar_Set(c"g_redTeam".as_ptr(), UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    trap_Cvar_Set(c"g_blueTeam".as_ptr(), UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));

    if trap_Cvar_VariableValue(c"ui_recordSPDemo".as_ptr()) != 0.0 {
        Com_sprintf(
            buff.as_mut_ptr(),
            MAX_STRING_CHARS as c_int,
            c"%s_%i".as_ptr(),
            (*UI_At(addr_of_mut!(uiInfo.mapList), ui_currentMap.integer, &mut noneMap)).mapLoadName,
            g,
        );
        trap_Cvar_Set(c"ui_recordSPDemoName".as_ptr(), buff.as_ptr());
    }

    delay = 500;

    let map: *mut mapInfo = UI_At(addr_of_mut!(uiInfo.mapList), ui_currentMap.integer, &mut noneMap);
    if g == GT_TOURNAMENT {
        trap_Cvar_Set(c"sv_maxClients".as_ptr(), c"2".as_ptr());
        // ("wait ; addbot %s %f "", %i \n": the "" ends and restarts the literal)
        Com_sprintf(
            buff.as_mut_ptr(),
            buff.len() as c_int,
            c"wait ; addbot %s %f , %i \n".as_ptr(),
            (*map).opponentName,
            skill as f64,
            delay,
        );
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, buff.as_ptr());
    } else {
        temp = (*map).teamMembers.wrapping_mul(2);
        trap_Cvar_Set(c"sv_maxClients".as_ptr(), va(c"%d".as_ptr(), temp));
        i = 0;
        while i < (*map).teamMembers {
            let member: *const c_char =
                *UI_At(addr_of_mut!(uiInfo.teamList[k as usize].teamMembers), i, &mut noneMember);
            Com_sprintf(
                buff.as_mut_ptr(),
                buff.len() as c_int,
                c"addbot %s %f %s %i %s\n".as_ptr(),
                UI_AIFromName(member),
                skill as f64,
                if g == GT_FFA { c"".as_ptr() } else { c"Blue".as_ptr() },
                delay,
                member,
            );
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, buff.as_ptr());
            delay = delay.wrapping_add(500);
            i += 1;
        }
        k = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
        i = 0;
        while i < (*map).teamMembers.wrapping_sub(1) {
            let member: *const c_char =
                *UI_At(addr_of_mut!(uiInfo.teamList[k as usize].teamMembers), i, &mut noneMember);
            Com_sprintf(
                buff.as_mut_ptr(),
                buff.len() as c_int,
                c"addbot %s %f %s %i %s\n".as_ptr(),
                UI_AIFromName(member),
                skill as f64,
                if g == GT_FFA { c"".as_ptr() } else { c"Red".as_ptr() },
                delay,
                member,
            );
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, buff.as_ptr());
            delay = delay.wrapping_add(500);
            i += 1;
        }
    }
    if g >= GT_TEAM {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"wait 5; team Red\n".as_ptr());
    }
}

unsafe fn UI_Update(name: *const c_char) {
    let val: c_int = c_ftoi(trap_Cvar_VariableValue(name));

    if Q_stricmp(name, c"ui_SetName".as_ptr()) == 0 {
        trap_Cvar_Set(c"name".as_ptr(), UI_Cvar_VariableString(c"ui_Name".as_ptr()));
    } else if Q_stricmp(name, c"ui_setRate".as_ptr()) == 0 {
        let rate: f32 = trap_Cvar_VariableValue(c"rate".as_ptr());
        if rate >= 5000.0 {
            trap_Cvar_Set(c"cl_maxpackets".as_ptr(), c"30".as_ptr());
            trap_Cvar_Set(c"cl_packetdup".as_ptr(), c"1".as_ptr());
        } else if rate >= 4000.0 {
            trap_Cvar_Set(c"cl_maxpackets".as_ptr(), c"15".as_ptr());
            trap_Cvar_Set(c"cl_packetdup".as_ptr(), c"2".as_ptr()); // favor less prediction errors when there's packet loss
        } else {
            trap_Cvar_Set(c"cl_maxpackets".as_ptr(), c"15".as_ptr());
            trap_Cvar_Set(c"cl_packetdup".as_ptr(), c"1".as_ptr()); // favor lower bandwidth
        }
    } else if Q_stricmp(name, c"ui_GetName".as_ptr()) == 0 {
        trap_Cvar_Set(c"ui_Name".as_ptr(), UI_Cvar_VariableString(c"name".as_ptr()));
    } else if Q_stricmp(name, c"r_colorbits".as_ptr()) == 0 {
        match val {
            0 => {
                trap_Cvar_SetValue(c"r_depthbits".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_stencilbits".as_ptr(), 0.0);
            }
            16 => {
                trap_Cvar_SetValue(c"r_depthbits".as_ptr(), 16.0);
                trap_Cvar_SetValue(c"r_stencilbits".as_ptr(), 0.0);
            }
            32 => {
                trap_Cvar_SetValue(c"r_depthbits".as_ptr(), 24.0);
            }
            _ => {}
        }
    } else if Q_stricmp(name, c"r_lodbias".as_ptr()) == 0 {
        match val {
            0 => {
                trap_Cvar_SetValue(c"r_subdivisions".as_ptr(), 4.0);
            }
            1 => {
                trap_Cvar_SetValue(c"r_subdivisions".as_ptr(), 12.0);
            }
            2 => {
                trap_Cvar_SetValue(c"r_subdivisions".as_ptr(), 20.0);
            }
            _ => {}
        }
    } else if Q_stricmp(name, c"ui_glCustom".as_ptr()) == 0 {
        match val {
            0 => {
                // high quality
                trap_Cvar_SetValue(c"r_fullScreen".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"r_subdivisions".as_ptr(), 4.0);
                trap_Cvar_SetValue(c"r_vertexlight".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_lodbias".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_colorbits".as_ptr(), 32.0);
                trap_Cvar_SetValue(c"r_depthbits".as_ptr(), 24.0);
                trap_Cvar_SetValue(c"r_picmip".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_mode".as_ptr(), 4.0);
                trap_Cvar_SetValue(c"r_texturebits".as_ptr(), 32.0);
                trap_Cvar_SetValue(c"r_fastSky".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_inGameVideo".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"cg_shadows".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"cg_brassTime".as_ptr(), 2500.0);
                trap_Cvar_Set(c"r_texturemode".as_ptr(), c"GL_LINEAR_MIPMAP_LINEAR".as_ptr());
            }
            1 => {
                // normal
                trap_Cvar_SetValue(c"r_fullScreen".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"r_subdivisions".as_ptr(), 12.0);
                trap_Cvar_SetValue(c"r_vertexlight".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_lodbias".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_colorbits".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_depthbits".as_ptr(), 24.0);
                trap_Cvar_SetValue(c"r_picmip".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"r_mode".as_ptr(), 3.0);
                trap_Cvar_SetValue(c"r_texturebits".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_fastSky".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_inGameVideo".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"cg_brassTime".as_ptr(), 2500.0);
                trap_Cvar_Set(c"r_texturemode".as_ptr(), c"GL_LINEAR_MIPMAP_LINEAR".as_ptr());
                trap_Cvar_SetValue(c"cg_shadows".as_ptr(), 0.0);
            }
            2 => {
                // fast
                trap_Cvar_SetValue(c"r_fullScreen".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"r_subdivisions".as_ptr(), 8.0);
                trap_Cvar_SetValue(c"r_vertexlight".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_lodbias".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"r_colorbits".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_depthbits".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_picmip".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"r_mode".as_ptr(), 3.0);
                trap_Cvar_SetValue(c"r_texturebits".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"cg_shadows".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_fastSky".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"r_inGameVideo".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"cg_brassTime".as_ptr(), 0.0);
                trap_Cvar_Set(c"r_texturemode".as_ptr(), c"GL_LINEAR_MIPMAP_NEAREST".as_ptr());
            }
            3 => {
                // fastest
                trap_Cvar_SetValue(c"r_fullScreen".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"r_subdivisions".as_ptr(), 20.0);
                trap_Cvar_SetValue(c"r_vertexlight".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"r_lodbias".as_ptr(), 2.0);
                trap_Cvar_SetValue(c"r_colorbits".as_ptr(), 16.0);
                trap_Cvar_SetValue(c"r_depthbits".as_ptr(), 16.0);
                trap_Cvar_SetValue(c"r_mode".as_ptr(), 3.0);
                trap_Cvar_SetValue(c"r_picmip".as_ptr(), 2.0);
                trap_Cvar_SetValue(c"r_texturebits".as_ptr(), 16.0);
                trap_Cvar_SetValue(c"cg_shadows".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"cg_brassTime".as_ptr(), 0.0);
                trap_Cvar_SetValue(c"r_fastSky".as_ptr(), 1.0);
                trap_Cvar_SetValue(c"r_inGameVideo".as_ptr(), 0.0);
                trap_Cvar_Set(c"r_texturemode".as_ptr(), c"GL_LINEAR_MIPMAP_NEAREST".as_ptr());
            }
            _ => {}
        }
    } else if Q_stricmp(name, c"ui_mousePitch".as_ptr()) == 0 {
        if val == 0 {
            trap_Cvar_SetValue(c"m_pitch".as_ptr(), 0.022f32);
        } else {
            trap_Cvar_SetValue(c"m_pitch".as_ptr(), -0.022f32);
        }
    }
}



/// `arr[i]` for an index the C does not check: the element at the address
/// the C uses, through a raw pointer.
macro_rules! ixb {
    ($a:expr, $i:expr) => {
        (*($a).as_mut_ptr().offset(($i) as isize))
    };
}

unsafe extern "C" fn UI_RunMenuScript(args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    let mut name2: *const c_char = null();
    let mut buff = [0 as c_char; 1024];

    if String_Parse(args, &mut name) != 0 {
        if Q_stricmp(name, c!("StartServer")) == 0 {
            let mut i: c_int;
            let mut clients: c_int;
            let oldclients: c_int;
            let skill: f32;
            trap_Cvar_Set(c!("cg_thirdPerson"), c!("0"));
            trap_Cvar_Set(c!("cg_cameraOrbit"), c!("0"));
            trap_Cvar_Set(c!("ui_singlePlayerActive"), c!("0"));
            trap_Cvar_SetValue(c!("dedicated"), Com_Clamp(0.0, 2.0, ui_dedicated.integer as f32));
            trap_Cvar_SetValue(
                c!("g_gametype"),
                Com_Clamp(0.0, 8.0, ixb!(uiInfo.gameTypes, ui_netGameType.integer).gtEnum as f32),
            );
            trap_Cvar_Set(c!("g_redTeam"), UI_Cvar_VariableString(c!("ui_teamName")));
            trap_Cvar_Set(c!("g_blueTeam"), UI_Cvar_VariableString(c!("ui_opponentName")));
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                va(c!("wait ; wait ; map %s\n"), ixb!(uiInfo.mapList, ui_currentNetMap.integer).mapLoadName),
            );
            skill = trap_Cvar_VariableValue(c!("g_spSkill"));
            // set max clients based on spots
            oldclients = c_ftoi(trap_Cvar_VariableValue(c!("sv_maxClients")));
            clients = 0;
            i = 0;
            while i < PLAYERS_PER_TEAM {
                let mut bot: c_int = c_ftoi(trap_Cvar_VariableValue(va(c!("ui_blueteam%i"), i + 1)));
                if bot >= 0 {
                    clients += 1;
                }
                bot = c_ftoi(trap_Cvar_VariableValue(va(c!("ui_redteam%i"), i + 1)));
                if bot >= 0 {
                    clients += 1;
                }
                i += 1;
            }
            if clients == 0 {
                clients = 8;
            }

            if oldclients > clients {
                clients = oldclients;
            }

            trap_Cvar_Set(c!("sv_maxClients"), va(c!("%d"), clients));

            i = 0;
            while i < PLAYERS_PER_TEAM {
                let mut bot: c_int = c_ftoi(trap_Cvar_VariableValue(va(c!("ui_blueteam%i"), i + 1)));
                if bot > 1 {
                    if ui_actualNetGameType.integer >= GT_TEAM {
                        Com_sprintf(
                            buff.as_mut_ptr(),
                            buff.len() as c_int,
                            c!("addbot %s %f %s\n"),
                            ixb!(uiInfo.characterList, bot - 2).name,
                            skill as f64,
                            c!("Blue"),
                        );
                    } else {
                        Com_sprintf(
                            buff.as_mut_ptr(),
                            buff.len() as c_int,
                            c!("addbot %s %f \n"),
                            UI_GetBotNameByNumber(bot - 2),
                            skill as f64,
                        );
                    }
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, buff.as_ptr());
                }
                bot = c_ftoi(trap_Cvar_VariableValue(va(c!("ui_redteam%i"), i + 1)));
                if bot > 1 {
                    if ui_actualNetGameType.integer >= GT_TEAM {
                        Com_sprintf(
                            buff.as_mut_ptr(),
                            buff.len() as c_int,
                            c!("addbot %s %f %s\n"),
                            ixb!(uiInfo.characterList, bot - 2).name,
                            skill as f64,
                            c!("Red"),
                        );
                    } else {
                        Com_sprintf(
                            buff.as_mut_ptr(),
                            buff.len() as c_int,
                            c!("addbot %s %f \n"),
                            UI_GetBotNameByNumber(bot - 2),
                            skill as f64,
                        );
                    }
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, buff.as_ptr());
                }
                i += 1;
            }
        } else if Q_stricmp(name, c!("updateSPMenu")) == 0 {
            UI_SetCapFragLimits(qtrue);
            UI_MapCountByGameType(qtrue);
            ui_mapIndex.integer = UI_GetIndexFromSelection(ui_currentMap.integer);
            trap_Cvar_Set(c!("ui_mapIndex"), va(c!("%d"), ui_mapIndex.integer));
            Menu_SetFeederSelection(null_mut(), FEEDER_MAPS, ui_mapIndex.integer, c!("skirmish"));
            UI_GameType_HandleKey(0, null_mut(), K_MOUSE1 as c_int, qfalse);
            UI_GameType_HandleKey(0, null_mut(), K_MOUSE2 as c_int, qfalse);
        } else if Q_stricmp(name, c!("resetDefaults")) == 0 {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("exec default.cfg\n"));
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("cvar_restart\n"));
            Controls_SetDefaults();
            trap_Cvar_Set(c!("com_introPlayed"), c!("1"));
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("vid_restart\n"));
        } else if Q_stricmp(name, c!("getCDKey")) == 0 {
            let mut out = [0 as c_char; 17];
            trap_GetCDKey(buff.as_mut_ptr(), 17);
            trap_Cvar_Set(c!("cdkey1"), c!(""));
            trap_Cvar_Set(c!("cdkey2"), c!(""));
            trap_Cvar_Set(c!("cdkey3"), c!(""));
            trap_Cvar_Set(c!("cdkey4"), c!(""));
            if strlen(buff.as_ptr()) == CDKEY_LEN as usize {
                Q_strncpyz(out.as_mut_ptr(), buff.as_ptr(), 5);
                trap_Cvar_Set(c!("cdkey1"), out.as_ptr());
                Q_strncpyz(out.as_mut_ptr(), buff.as_ptr().add(4), 5);
                trap_Cvar_Set(c!("cdkey2"), out.as_ptr());
                Q_strncpyz(out.as_mut_ptr(), buff.as_ptr().add(8), 5);
                trap_Cvar_Set(c!("cdkey3"), out.as_ptr());
                Q_strncpyz(out.as_mut_ptr(), buff.as_ptr().add(12), 5);
                trap_Cvar_Set(c!("cdkey4"), out.as_ptr());
            }
        } else if Q_stricmp(name, c!("verifyCDKey")) == 0 {
            buff[0] = 0;
            Q_strcat(buff.as_mut_ptr(), 1024, UI_Cvar_VariableString(c!("cdkey1")));
            Q_strcat(buff.as_mut_ptr(), 1024, UI_Cvar_VariableString(c!("cdkey2")));
            Q_strcat(buff.as_mut_ptr(), 1024, UI_Cvar_VariableString(c!("cdkey3")));
            Q_strcat(buff.as_mut_ptr(), 1024, UI_Cvar_VariableString(c!("cdkey4")));
            trap_Cvar_Set(c!("cdkey"), buff.as_ptr());
            if trap_VerifyCDKey(buff.as_ptr(), UI_Cvar_VariableString(c!("cdkeychecksum"))) != 0 {
                trap_Cvar_Set(c!("ui_cdkeyvalid"), c!("CD Key Appears to be valid."));
                trap_SetCDKey(buff.as_mut_ptr());
            } else {
                trap_Cvar_Set(c!("ui_cdkeyvalid"), c!("CD Key does not appear to be valid."));
            }
        } else if Q_stricmp(name, c!("loadArenas")) == 0 {
            UI_LoadArenas();
            UI_MapCountByGameType(qfalse);
            Menu_SetFeederSelection(null_mut(), FEEDER_ALLMAPS, 0, c!("createserver"));
        } else if Q_stricmp(name, c!("saveControls")) == 0 {
            Controls_SetConfig(qtrue);
        } else if Q_stricmp(name, c!("loadControls")) == 0 {
            Controls_GetConfig();
        } else if Q_stricmp(name, c!("clearError")) == 0 {
            trap_Cvar_Set(c!("com_errorMessage"), c!(""));
        } else if Q_stricmp(name, c!("loadGameInfo")) == 0 {
            // (#ifdef PRE_RELEASE_TADEMO: demogameinfo.txt)
            UI_ParseGameInfo(c!("gameinfo.txt"));
            UI_LoadBestScores(
                ixb!(uiInfo.mapList, ui_currentMap.integer).mapLoadName,
                ixb!(uiInfo.gameTypes, ui_gameType.integer).gtEnum,
            );
        } else if Q_stricmp(name, c!("resetScores")) == 0 {
            UI_ClearScores();
        } else if Q_stricmp(name, c!("RefreshServers")) == 0 {
            UI_StartServerRefresh(qtrue);
            UI_BuildServerDisplayList(qtrue);
        } else if Q_stricmp(name, c!("RefreshFilter")) == 0 {
            UI_StartServerRefresh(qfalse);
            UI_BuildServerDisplayList(qtrue);
        } else if Q_stricmp(name, c!("RunSPDemo")) == 0 {
            if uiInfo.demoAvailable != 0 {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    va(
                        c!("demo %s_%i\n"),
                        ixb!(uiInfo.mapList, ui_currentMap.integer).mapLoadName,
                        ixb!(uiInfo.gameTypes, ui_gameType.integer).gtEnum,
                    ),
                );
            }
        } else if Q_stricmp(name, c!("LoadDemos")) == 0 {
            UI_LoadDemos();
        } else if Q_stricmp(name, c!("LoadMovies")) == 0 {
            UI_LoadMovies();
        } else if Q_stricmp(name, c!("LoadMods")) == 0 {
            UI_LoadMods();
        } else if Q_stricmp(name, c!("playMovie")) == 0 {
            if uiInfo.previewMovie >= 0 {
                trap_CIN_StopCinematic(uiInfo.previewMovie);
            }
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                va(c!("cinematic %s.roq 2\n"), ixb!(uiInfo.movieList, uiInfo.movieIndex)),
            );
        } else if Q_stricmp(name, c!("RunMod")) == 0 {
            trap_Cvar_Set(c!("fs_game"), ixb!(uiInfo.modList, uiInfo.modIndex).modName);
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("vid_restart;"));
        } else if Q_stricmp(name, c!("RunDemo")) == 0 {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, va(c!("demo %s\n"), ixb!(uiInfo.demoList, uiInfo.demoIndex)));
        } else if Q_stricmp(name, c!("Quake3")) == 0 {
            trap_Cvar_Set(c!("fs_game"), c!(""));
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("vid_restart;"));
        } else if Q_stricmp(name, c!("closeJoin")) == 0 {
            if uiInfo.serverStatus.refreshActive != 0 {
                UI_StopServerRefresh();
                uiInfo.serverStatus.nextDisplayRefresh = 0;
                uiInfo.nextServerStatusRefresh = 0;
                uiInfo.nextFindPlayerRefresh = 0;
                UI_BuildServerDisplayList(qtrue);
            } else {
                Menus_CloseByName(c!("joinserver"));
                Menus_OpenByName(c!("main"));
            }
        } else if Q_stricmp(name, c!("StopRefresh")) == 0 {
            UI_StopServerRefresh();
            uiInfo.serverStatus.nextDisplayRefresh = 0;
            uiInfo.nextServerStatusRefresh = 0;
            uiInfo.nextFindPlayerRefresh = 0;
        } else if Q_stricmp(name, c!("UpdateFilter")) == 0 {
            if ui_netSource.integer == AS_LOCAL {
                UI_StartServerRefresh(qtrue);
            }
            UI_BuildServerDisplayList(qtrue);
            UI_FeederSelection(FEEDER_SERVERS as f32, 0);
        } else if Q_stricmp(name, c!("ServerStatus")) == 0 {
            trap_LAN_GetServerAddressString(
                ui_netSource.integer,
                ixb!(uiInfo.serverStatus.displayServers, uiInfo.serverStatus.currentServer),
                uiInfo.serverStatusAddress.as_mut_ptr(),
                uiInfo.serverStatusAddress.len() as c_int,
            );
            UI_BuildServerStatus(qtrue);
        } else if Q_stricmp(name, c!("FoundPlayerServerStatus")) == 0 {
            Q_strncpyz(
                uiInfo.serverStatusAddress.as_mut_ptr(),
                ixb!(uiInfo.foundPlayerServerAddresses, uiInfo.currentFoundPlayerServer).as_ptr(),
                uiInfo.serverStatusAddress.len() as c_int,
            );
            UI_BuildServerStatus(qtrue);
            Menu_SetFeederSelection(null_mut(), FEEDER_FINDPLAYER, 0, null());
        } else if Q_stricmp(name, c!("FindPlayer")) == 0 {
            UI_BuildFindPlayerList(qtrue);
            // clear the displayed server status info
            uiInfo.serverStatusInfo.numLines = 0;
            Menu_SetFeederSelection(null_mut(), FEEDER_FINDPLAYER, 0, null());
        } else if Q_stricmp(name, c!("JoinServer")) == 0 {
            trap_Cvar_Set(c!("cg_thirdPerson"), c!("0"));
            trap_Cvar_Set(c!("cg_cameraOrbit"), c!("0"));
            trap_Cvar_Set(c!("ui_singlePlayerActive"), c!("0"));
            if uiInfo.serverStatus.currentServer >= 0
                && uiInfo.serverStatus.currentServer < uiInfo.serverStatus.numDisplayServers
            {
                trap_LAN_GetServerAddressString(
                    ui_netSource.integer,
                    ixb!(uiInfo.serverStatus.displayServers, uiInfo.serverStatus.currentServer),
                    buff.as_mut_ptr(),
                    1024,
                );
                trap_Cmd_ExecuteText(EXEC_APPEND as c_int, va(c!("connect %s\n"), buff.as_ptr()));
            }
        } else if Q_stricmp(name, c!("FoundPlayerJoinServer")) == 0 {
            trap_Cvar_Set(c!("ui_singlePlayerActive"), c!("0"));
            if uiInfo.currentFoundPlayerServer >= 0 && uiInfo.currentFoundPlayerServer < uiInfo.numFoundPlayerServers {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    va(
                        c!("connect %s\n"),
                        ixb!(uiInfo.foundPlayerServerAddresses, uiInfo.currentFoundPlayerServer).as_ptr(),
                    ),
                );
            }
        } else if Q_stricmp(name, c!("Quit")) == 0 {
            trap_Cvar_Set(c!("ui_singlePlayerActive"), c!("0"));
            trap_Cmd_ExecuteText(EXEC_NOW as c_int, c!("quit"));
        } else if Q_stricmp(name, c!("Controls")) == 0 {
            trap_Cvar_Set(c!("cl_paused"), c!("1"));
            trap_Key_SetCatcher(KEYCATCH_UI);
            Menus_CloseAll();
            Menus_ActivateByName(c!("setup_menu2"));
        } else if Q_stricmp(name, c!("Leave")) == 0 {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("disconnect\n"));
            trap_Key_SetCatcher(KEYCATCH_UI);
            Menus_CloseAll();
            Menus_ActivateByName(c!("main"));
        } else if Q_stricmp(name, c!("ServerSort")) == 0 {
            let mut sortColumn: c_int = 0;
            if Int_Parse(args, &mut sortColumn) != 0 {
                // if same column we're already sorting on then flip the direction
                if sortColumn == uiInfo.serverStatus.sortKey {
                    uiInfo.serverStatus.sortDir = (uiInfo.serverStatus.sortDir == 0) as c_int;
                }
                // make sure we sort again
                UI_ServersSort(sortColumn, qtrue);
            }
        } else if Q_stricmp(name, c!("nextSkirmish")) == 0 {
            UI_StartSkirmish(qtrue);
        } else if Q_stricmp(name, c!("SkirmishStart")) == 0 {
            UI_StartSkirmish(qfalse);
        } else if Q_stricmp(name, c!("closeingame")) == 0 {
            trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
            trap_Key_ClearStates();
            trap_Cvar_Set(c!("cl_paused"), c!("0"));
            Menus_CloseAll();
        } else if Q_stricmp(name, c!("voteMap")) == 0 {
            if ui_currentNetMap.integer >= 0 && ui_currentNetMap.integer < uiInfo.mapCount {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    va(c!("callvote map %s\n"), ixb!(uiInfo.mapList, ui_currentNetMap.integer).mapLoadName),
                );
            }
        } else if Q_stricmp(name, c!("voteKick")) == 0 {
            if uiInfo.playerIndex >= 0 && uiInfo.playerIndex < uiInfo.playerCount {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    va(c!("callvote kick %s\n"), ixb!(uiInfo.playerNames, uiInfo.playerIndex).as_ptr()),
                );
            }
        } else if Q_stricmp(name, c!("voteGame")) == 0 {
            if ui_netGameType.integer >= 0 && ui_netGameType.integer < uiInfo.numGameTypes {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    va(c!("callvote g_gametype %i\n"), ixb!(uiInfo.gameTypes, ui_netGameType.integer).gtEnum),
                );
            }
        } else if Q_stricmp(name, c!("voteLeader")) == 0 {
            if uiInfo.teamIndex >= 0 && uiInfo.teamIndex < uiInfo.myTeamCount {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    va(c!("callteamvote leader %s\n"), ixb!(uiInfo.teamNames, uiInfo.teamIndex).as_ptr()),
                );
            }
        } else if Q_stricmp(name, c!("addBot")) == 0 {
            if trap_Cvar_VariableValue(c!("g_gametype")) >= GT_TEAM as f32 {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    va(
                        c!("addbot %s %i %s\n"),
                        ixb!(uiInfo.characterList, uiInfo.botIndex).name,
                        uiInfo.skillIndex.wrapping_add(1),
                        if uiInfo.redBlue == 0 { c!("Red") } else { c!("Blue") },
                    ),
                );
            } else {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    va(
                        c!("addbot %s %i %s\n"),
                        UI_GetBotNameByNumber(uiInfo.botIndex),
                        uiInfo.skillIndex.wrapping_add(1),
                        if uiInfo.redBlue == 0 { c!("Red") } else { c!("Blue") },
                    ),
                );
            }
        } else if Q_stricmp(name, c!("addFavorite")) == 0 {
            if ui_netSource.integer != AS_FAVORITES {
                let mut name = [0 as c_char; MAX_NAME_LENGTH as usize];
                let mut addr = [0 as c_char; MAX_NAME_LENGTH as usize];
                let res: c_int;

                trap_LAN_GetServerInfo(
                    ui_netSource.integer,
                    ixb!(uiInfo.serverStatus.displayServers, uiInfo.serverStatus.currentServer),
                    buff.as_mut_ptr(),
                    MAX_STRING_CHARS as c_int,
                );
                addr[0] = 0;
                name[0] = addr[0];
                Q_strncpyz(name.as_mut_ptr(), Info_ValueForKey(buff.as_ptr(), c!("hostname")), MAX_NAME_LENGTH as c_int);
                Q_strncpyz(addr.as_mut_ptr(), Info_ValueForKey(buff.as_ptr(), c!("addr")), MAX_NAME_LENGTH as c_int);
                if strlen(name.as_ptr()) > 0 && strlen(addr.as_ptr()) > 0 {
                    res = trap_LAN_AddServer(AS_FAVORITES, name.as_ptr(), addr.as_ptr());
                    if res == 0 {
                        // server already in the list
                        Com_Printf(c!("Favorite already in list\n"));
                    } else if res == -1 {
                        // list full
                        Com_Printf(c!("Favorite list full\n"));
                    } else {
                        // successfully added
                        Com_Printf(c!("Added favorite server %s\n"), addr.as_ptr());
                    }
                }
            }
        } else if Q_stricmp(name, c!("deleteFavorite")) == 0 {
            if ui_netSource.integer == AS_FAVORITES {
                let mut addr = [0 as c_char; MAX_NAME_LENGTH as usize];
                trap_LAN_GetServerInfo(
                    ui_netSource.integer,
                    ixb!(uiInfo.serverStatus.displayServers, uiInfo.serverStatus.currentServer),
                    buff.as_mut_ptr(),
                    MAX_STRING_CHARS as c_int,
                );
                addr[0] = 0;
                Q_strncpyz(addr.as_mut_ptr(), Info_ValueForKey(buff.as_ptr(), c!("addr")), MAX_NAME_LENGTH as c_int);
                if strlen(addr.as_ptr()) > 0 {
                    trap_LAN_RemoveServer(AS_FAVORITES, addr.as_ptr());
                }
            }
        } else if Q_stricmp(name, c!("createFavorite")) == 0 {
            if ui_netSource.integer == AS_FAVORITES {
                let mut name = [0 as c_char; MAX_NAME_LENGTH as usize];
                let mut addr = [0 as c_char; MAX_NAME_LENGTH as usize];
                let res: c_int;

                addr[0] = 0;
                name[0] = addr[0];
                Q_strncpyz(name.as_mut_ptr(), UI_Cvar_VariableString(c!("ui_favoriteName")), MAX_NAME_LENGTH as c_int);
                Q_strncpyz(addr.as_mut_ptr(), UI_Cvar_VariableString(c!("ui_favoriteAddress")), MAX_NAME_LENGTH as c_int);
                if strlen(name.as_ptr()) > 0 && strlen(addr.as_ptr()) > 0 {
                    res = trap_LAN_AddServer(AS_FAVORITES, name.as_ptr(), addr.as_ptr());
                    if res == 0 {
                        // server already in the list
                        Com_Printf(c!("Favorite already in list\n"));
                    } else if res == -1 {
                        // list full
                        Com_Printf(c!("Favorite list full\n"));
                    } else {
                        // successfully added
                        Com_Printf(c!("Added favorite server %s\n"), addr.as_ptr());
                    }
                }
            }
        } else if Q_stricmp(name, c!("orders")) == 0 {
            let mut orders: *const c_char = null();
            if String_Parse(args, &mut orders) != 0 {
                let selectedPlayer: c_int = c_ftoi(trap_Cvar_VariableValue(c!("cg_selectedPlayer")));
                if selectedPlayer < uiInfo.myTeamCount {
                    strcpy(buff.as_mut_ptr(), orders);
                    trap_Cmd_ExecuteText(
                        EXEC_APPEND as c_int,
                        va(buff.as_ptr(), ixb!(uiInfo.teamClientNums, selectedPlayer)),
                    );
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("\n"));
                } else {
                    let mut i: c_int = 0;
                    while i < uiInfo.myTeamCount {
                        if Q_stricmp(UI_Cvar_VariableString(c!("name")), ixb!(uiInfo.teamNames, i).as_ptr()) == 0 {
                            i += 1;
                            continue;
                        }
                        strcpy(buff.as_mut_ptr(), orders);
                        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, va(buff.as_ptr(), ixb!(uiInfo.teamNames, i).as_ptr()));
                        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("\n"));
                        i += 1;
                    }
                }
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c!("cl_paused"), c!("0"));
                Menus_CloseAll();
            }
        } else if Q_stricmp(name, c!("voiceOrdersTeam")) == 0 {
            let mut orders: *const c_char = null();
            if String_Parse(args, &mut orders) != 0 {
                let selectedPlayer: c_int = c_ftoi(trap_Cvar_VariableValue(c!("cg_selectedPlayer")));
                if selectedPlayer == uiInfo.myTeamCount {
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, orders);
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("\n"));
                }
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c!("cl_paused"), c!("0"));
                Menus_CloseAll();
            }
        } else if Q_stricmp(name, c!("voiceOrders")) == 0 {
            let mut orders: *const c_char = null();
            if String_Parse(args, &mut orders) != 0 {
                let selectedPlayer: c_int = c_ftoi(trap_Cvar_VariableValue(c!("cg_selectedPlayer")));
                if selectedPlayer < uiInfo.myTeamCount {
                    strcpy(buff.as_mut_ptr(), orders);
                    trap_Cmd_ExecuteText(
                        EXEC_APPEND as c_int,
                        va(buff.as_ptr(), ixb!(uiInfo.teamClientNums, selectedPlayer)),
                    );
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("\n"));
                }
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c!("cl_paused"), c!("0"));
                Menus_CloseAll();
            }
        } else if Q_stricmp(name, c!("glCustom")) == 0 {
            trap_Cvar_Set(c!("ui_glCustom"), c!("4"));
        } else if Q_stricmp(name, c!("update")) == 0 {
            if String_Parse(args, &mut name2) != 0 {
                UI_Update(name2);
            }
        } else if Q_stricmp(name, c!("setPbClStatus")) == 0 {
            let mut stat: c_int = 0;
            if Int_Parse(args, &mut stat) != 0 {
                trap_SetPbClStatus(stat);
            }
        } else {
            Com_Printf(c!("unknown UI script %s\n"), name);
        }
    }
}

#[allow(unused_variables, unused_assignments)]
unsafe extern "C" fn UI_GetTeamColor(color: *mut vec4_t) {
    // empty in the C: ui_shared's Script_SetTeamColor then copies its
    // uninitialised vec4_t (see the module doc); zeros here
    *color = [0.0; 4];
}

/*
==================
UI_MapCountByGameType
==================
*/
unsafe fn UI_MapCountByGameType(singlePlayer: qboolean) -> c_int {
    let mut i: c_int;
    let mut c: c_int;
    let mut game: c_int;
    c = 0;
    game = if singlePlayer != 0 {
        ixb!(uiInfo.gameTypes, ui_gameType.integer).gtEnum
    } else {
        ixb!(uiInfo.gameTypes, ui_netGameType.integer).gtEnum
    };
    if game == GT_SINGLE_PLAYER {
        game += 1;
    }
    if game == GT_TEAM {
        game = GT_FFA;
    }

    i = 0;
    while i < uiInfo.mapCount {
        ixb!(uiInfo.mapList, i).active = qfalse;
        if ixb!(uiInfo.mapList, i).typeBits & 1i32.wrapping_shl(game as u32) != 0 {
            if singlePlayer != 0 {
                if ixb!(uiInfo.mapList, i).typeBits & (1 << GT_SINGLE_PLAYER) == 0 {
                    i += 1;
                    continue;
                }
            }
            c += 1;
            ixb!(uiInfo.mapList, i).active = qtrue;
        }
        i += 1;
    }
    c
}

pub unsafe extern "C" fn UI_hasSkinForBase(base: *const c_char, team: *const c_char) -> qboolean {
    let mut test = [0 as c_char; 1024];

    Com_sprintf(test.as_mut_ptr(), test.len() as c_int, c!("models/players/%s/%s/lower_default.skin"), base, team);

    if trap_FS_FOpenFile(test.as_ptr(), null_mut(), FS_READ) != 0 {
        return qtrue;
    }
    Com_sprintf(
        test.as_mut_ptr(),
        test.len() as c_int,
        c!("models/players/characters/%s/%s/lower_default.skin"),
        base,
        team,
    );

    if trap_FS_FOpenFile(test.as_ptr(), null_mut(), FS_READ) != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
UI_MapCountByTeam
==================
*/
unsafe fn UI_HeadCountByTeam() -> c_int {
    #[used]
    static mut init: c_int = 0;
    let mut i: c_int;
    let mut j: c_int;
    let mut k: c_int;
    let mut c: c_int;
    let tIndex: c_int;

    c = 0;
    if init == 0 {
        i = 0;
        while i < uiInfo.characterCount {
            ixb!(uiInfo.characterList, i).reference = 0;
            j = 0;
            while j < uiInfo.teamCount {
                if UI_hasSkinForBase(ixb!(uiInfo.characterList, i).base, ixb!(uiInfo.teamList, j).teamName) != 0 {
                    ixb!(uiInfo.characterList, i).reference |= 1i32.wrapping_shl(j as u32);
                }
                j += 1;
            }
            i += 1;
        }
        init = 1;
    }

    tIndex = UI_TeamIndexFromName(UI_Cvar_VariableString(c!("ui_teamName")));

    // do names
    i = 0;
    while i < uiInfo.characterCount {
        ixb!(uiInfo.characterList, i).active = qfalse;
        j = 0;
        while j < TEAM_MEMBERS {
            if !ixb!(uiInfo.teamList, tIndex).teamMembers[j as usize].is_null() {
                if ixb!(uiInfo.characterList, i).reference & 1i32.wrapping_shl(tIndex as u32) != 0 {
                    // && Q_stricmp(uiInfo.teamList[tIndex].teamMembers[j], uiInfo.characterList[i].name)==0) {
                    ixb!(uiInfo.characterList, i).active = qtrue;
                    c += 1;
                    break;
                }
            }
            j += 1;
        }
        i += 1;
    }

    // and then aliases
    j = 0;
    while j < TEAM_MEMBERS {
        k = 0;
        while k < uiInfo.aliasCount {
            if !ixb!(uiInfo.aliasList, k).name.is_null() {
                if Q_stricmp(ixb!(uiInfo.teamList, tIndex).teamMembers[j as usize], ixb!(uiInfo.aliasList, k).name) == 0 {
                    i = 0;
                    while i < uiInfo.characterCount {
                        if ixb!(uiInfo.characterList, i).headImage != -1
                            && ixb!(uiInfo.characterList, i).reference & 1i32.wrapping_shl(tIndex as u32) != 0
                            && Q_stricmp(ixb!(uiInfo.aliasList, k).ai, ixb!(uiInfo.characterList, i).name) == 0
                        {
                            if ixb!(uiInfo.characterList, i).active == qfalse {
                                ixb!(uiInfo.characterList, i).active = qtrue;
                                c += 1;
                            }
                            break;
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
        j += 1;
    }
    c
}

/*
==================
UI_InsertServerIntoDisplayList
==================
*/
unsafe fn UI_InsertServerIntoDisplayList(num: c_int, position: c_int) {
    let mut i: c_int;

    if position < 0 || position > uiInfo.serverStatus.numDisplayServers {
        return;
    }
    // (the C overruns displayServers when the list is full: stop there)
    if uiInfo.serverStatus.numDisplayServers >= MAX_DISPLAY_SERVERS {
        return;
    }
    //
    uiInfo.serverStatus.numDisplayServers += 1;
    i = uiInfo.serverStatus.numDisplayServers;
    while i > position {
        // (the first copy, to [numDisplayServers], is past the array when
        // the list has just become full)
        if i < MAX_DISPLAY_SERVERS {
            uiInfo.serverStatus.displayServers[i as usize] = uiInfo.serverStatus.displayServers[(i - 1) as usize];
        }
        i -= 1;
    }
    uiInfo.serverStatus.displayServers[position as usize] = num;
}

/*
==================
UI_RemoveServerFromDisplayList
==================
*/
unsafe fn UI_RemoveServerFromDisplayList(num: c_int) {
    let mut i: c_int;
    let mut j: c_int;

    i = 0;
    while i < uiInfo.serverStatus.numDisplayServers {
        if uiInfo.serverStatus.displayServers[i as usize] == num {
            uiInfo.serverStatus.numDisplayServers -= 1;
            j = i;
            while j < uiInfo.serverStatus.numDisplayServers {
                uiInfo.serverStatus.displayServers[j as usize] = uiInfo.serverStatus.displayServers[(j + 1) as usize];
                j += 1;
            }
            return;
        }
        i += 1;
    }
}

/*
==================
UI_BinaryServerInsertion
==================
*/
unsafe fn UI_BinaryServerInsertion(num: c_int) {
    let mut mid: c_int;
    let mut offset: c_int;
    let mut res: c_int;
    let mut len: c_int;

    // use binary search to insert server
    len = uiInfo.serverStatus.numDisplayServers;
    mid = len;
    offset = 0;
    res = 0;
    while mid > 0 {
        mid = len >> 1;
        //
        res = trap_LAN_CompareServers(
            ui_netSource.integer,
            uiInfo.serverStatus.sortKey,
            uiInfo.serverStatus.sortDir,
            num,
            uiInfo.serverStatus.displayServers[(offset + mid) as usize],
        );
        // if equal
        if res == 0 {
            UI_InsertServerIntoDisplayList(num, offset + mid);
            return;
        }
        // if larger
        else if res == 1 {
            offset += mid;
            len -= mid;
        }
        // if smaller
        else {
            len -= mid;
        }
    }
    if res == 1 {
        offset += 1;
    }
    UI_InsertServerIntoDisplayList(num, offset);
}

/*
==================
UI_BuildServerDisplayList
==================
*/
unsafe fn UI_BuildServerDisplayList(mut force: qboolean) {
    let mut i: c_int;
    let count: c_int;
    let mut clients: c_int;
    let mut maxClients: c_int;
    let mut ping: c_int;
    let mut game: c_int;
    let mut len: c_int;
    let mut visible: c_int;
    let mut info = [0 as c_char; MAX_STRING_CHARS as usize];
    //	qboolean startRefresh = qtrue; TTimo: unused
    static mut numinvisible: c_int = 0;

    if !(force != 0 || uiInfo.uiDC.realTime > uiInfo.serverStatus.nextDisplayRefresh) {
        return;
    }
    // if we shouldn't reset
    if force == 2 {
        force = 0;
    }

    // do motd updates here too
    trap_Cvar_VariableStringBuffer(
        c!("cl_motdString"),
        uiInfo.serverStatus.motd.as_mut_ptr(),
        uiInfo.serverStatus.motd.len() as c_int,
    );
    len = strlen(uiInfo.serverStatus.motd.as_ptr()) as c_int;
    if len == 0 {
        strcpy(uiInfo.serverStatus.motd.as_mut_ptr(), c!("Welcome to Team Arena!"));
        len = strlen(uiInfo.serverStatus.motd.as_ptr()) as c_int;
    }
    if len != uiInfo.serverStatus.motdLen {
        uiInfo.serverStatus.motdLen = len;
        uiInfo.serverStatus.motdWidth = -1;
    }

    if force != 0 {
        numinvisible = 0;
        // clear number of displayed servers
        uiInfo.serverStatus.numDisplayServers = 0;
        uiInfo.serverStatus.numPlayersOnServers = 0;
        // set list box index to zero
        Menu_SetFeederSelection(null_mut(), FEEDER_SERVERS, 0, null());
        // mark all servers as visible so we store ping updates for them
        trap_LAN_MarkServerVisible(ui_netSource.integer, -1, qtrue);
    }

    // get the server count (comes from the master)
    count = trap_LAN_GetServerCount(ui_netSource.integer);
    if count == -1 || (ui_netSource.integer == AS_LOCAL && count == 0) {
        // still waiting on a response from the master
        uiInfo.serverStatus.numDisplayServers = 0;
        uiInfo.serverStatus.numPlayersOnServers = 0;
        uiInfo.serverStatus.nextDisplayRefresh = uiInfo.uiDC.realTime.wrapping_add(500);
        return;
    }

    visible = qfalse as c_int;
    i = 0;
    while i < count {
        // if we already got info for this server
        if trap_LAN_ServerIsVisible(ui_netSource.integer, i) == 0 {
            i += 1;
            continue;
        }
        visible = qtrue as c_int;
        // get the ping for this server
        ping = trap_LAN_GetServerPing(ui_netSource.integer, i);
        if ping > 0 || ui_netSource.integer == AS_FAVORITES {
            trap_LAN_GetServerInfo(ui_netSource.integer, i, info.as_mut_ptr(), MAX_STRING_CHARS as c_int);

            clients = atoi(Info_ValueForKey(info.as_ptr(), c!("clients")));
            uiInfo.serverStatus.numPlayersOnServers = uiInfo.serverStatus.numPlayersOnServers.wrapping_add(clients);

            if ui_browserShowEmpty.integer == 0 {
                if clients == 0 {
                    trap_LAN_MarkServerVisible(ui_netSource.integer, i, qfalse);
                    i += 1;
                    continue;
                }
            }

            if ui_browserShowFull.integer == 0 {
                maxClients = atoi(Info_ValueForKey(info.as_ptr(), c!("sv_maxclients")));
                if clients == maxClients {
                    trap_LAN_MarkServerVisible(ui_netSource.integer, i, qfalse);
                    i += 1;
                    continue;
                }
            }

            if ixb!(uiInfo.joinGameTypes, ui_joinGameType.integer).gtEnum != -1 {
                game = atoi(Info_ValueForKey(info.as_ptr(), c!("gametype")));
                if game != ixb!(uiInfo.joinGameTypes, ui_joinGameType.integer).gtEnum {
                    trap_LAN_MarkServerVisible(ui_netSource.integer, i, qfalse);
                    i += 1;
                    continue;
                }
            }

            if ui_serverFilterType.integer > 0 {
                if Q_stricmp(
                    Info_ValueForKey(info.as_ptr(), c!("game")),
                    (*serverFilters.as_ptr().offset(ui_serverFilterType.integer as isize)).basedir,
                ) != 0
                {
                    trap_LAN_MarkServerVisible(ui_netSource.integer, i, qfalse);
                    i += 1;
                    continue;
                }
            }
            // make sure we never add a favorite server twice
            if ui_netSource.integer == AS_FAVORITES {
                UI_RemoveServerFromDisplayList(i);
            }
            // insert the server into the list
            UI_BinaryServerInsertion(i);
            // done with this server
            if ping > 0 {
                trap_LAN_MarkServerVisible(ui_netSource.integer, i, qfalse);
                numinvisible = numinvisible.wrapping_add(1);
            }
        }
        i += 1;
    }

    uiInfo.serverStatus.refreshtime = uiInfo.uiDC.realTime;

    // if there were no servers visible for ping updates
    if visible == 0 {
        //		UI_StopServerRefresh();
        //		uiInfo.serverStatus.nextDisplayRefresh = 0;
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct serverStatusCvar_t {
    pub name: *mut c_char,
    pub altName: *mut c_char,
}

#[no_mangle]
pub static mut serverStatusCvars: [serverStatusCvar_t; 10] = [
    serverStatusCvar_t { name: c!("sv_hostname") as *mut c_char, altName: c!("Name") as *mut c_char },
    serverStatusCvar_t { name: c!("Address") as *mut c_char, altName: c!("") as *mut c_char },
    serverStatusCvar_t { name: c!("gamename") as *mut c_char, altName: c!("Game name") as *mut c_char },
    serverStatusCvar_t { name: c!("g_gametype") as *mut c_char, altName: c!("Game type") as *mut c_char },
    serverStatusCvar_t { name: c!("mapname") as *mut c_char, altName: c!("Map") as *mut c_char },
    serverStatusCvar_t { name: c!("version") as *mut c_char, altName: c!("") as *mut c_char },
    serverStatusCvar_t { name: c!("protocol") as *mut c_char, altName: c!("") as *mut c_char },
    serverStatusCvar_t { name: c!("timelimit") as *mut c_char, altName: c!("") as *mut c_char },
    serverStatusCvar_t { name: c!("fraglimit") as *mut c_char, altName: c!("") as *mut c_char },
    serverStatusCvar_t { name: null_mut(), altName: null_mut() },
];

/*
==================
UI_SortServerStatusInfo
==================
*/
unsafe fn UI_SortServerStatusInfo(info: *mut serverStatusInfo_t) {
    let mut i: c_int;
    let mut j: c_int;
    let mut index: c_int;
    let mut tmp1: *mut c_char;
    let mut tmp2: *mut c_char;

    // FIXME: if "gamename" == "baseq3" or "missionpack" then
    // replace the gametype number by FFA, CTF etc.
    //
    index = 0;
    i = 0;
    while !serverStatusCvars[i as usize].name.is_null() {
        j = 0;
        while j < (*info).numLines {
            if (*info).lines[j as usize][1].is_null() || *(*info).lines[j as usize][1] != 0 {
                j += 1;
                continue;
            }
            if Q_stricmp(serverStatusCvars[i as usize].name, (*info).lines[j as usize][0]) == 0 {
                // swap lines
                tmp1 = (*info).lines[index as usize][0];
                tmp2 = (*info).lines[index as usize][3];
                (*info).lines[index as usize][0] = (*info).lines[j as usize][0];
                (*info).lines[index as usize][3] = (*info).lines[j as usize][3];
                (*info).lines[j as usize][0] = tmp1;
                (*info).lines[j as usize][3] = tmp2;
                //
                if strlen(serverStatusCvars[i as usize].altName) != 0 {
                    (*info).lines[index as usize][0] = serverStatusCvars[i as usize].altName;
                }
                index += 1;
            }
            j += 1;
        }
        i += 1;
    }
}

/*
==================
UI_GetServerStatusInfo
==================
*/
unsafe fn UI_GetServerStatusInfo(serverAddress: *const c_char, info: *mut serverStatusInfo_t) -> c_int {
    let mut p: *mut c_char;
    let mut score: *mut c_char;
    let mut ping: *mut c_char;
    let mut name: *mut c_char;
    let mut i: c_int;
    let mut len: c_int;

    if info.is_null() {
        trap_LAN_ServerStatus(serverAddress, null_mut(), 0);
        return qfalse as c_int;
    }
    memset(info as *mut c_void, 0, size_of::<serverStatusInfo_t>());
    if trap_LAN_ServerStatus(serverAddress, (*info).text.as_mut_ptr(), (*info).text.len() as c_int) != 0 {
        Q_strncpyz((*info).address.as_mut_ptr(), serverAddress, (*info).address.len() as c_int);
        p = (*info).text.as_mut_ptr();
        (*info).numLines = 0;
        (*info).lines[(*info).numLines as usize][0] = c!("Address") as *mut c_char;
        (*info).lines[(*info).numLines as usize][1] = c!("") as *mut c_char;
        (*info).lines[(*info).numLines as usize][2] = c!("") as *mut c_char;
        (*info).lines[(*info).numLines as usize][3] = (*info).address.as_mut_ptr();
        (*info).numLines += 1;
        // get the cvars
        while !p.is_null() && *p != 0 {
            p = strchr(p, b'\\' as c_int);
            if p.is_null() {
                break;
            }
            *p = 0;
            p = p.add(1);
            if *p == b'\\' as c_char {
                break;
            }
            (*info).lines[(*info).numLines as usize][0] = p;
            (*info).lines[(*info).numLines as usize][1] = c!("") as *mut c_char;
            (*info).lines[(*info).numLines as usize][2] = c!("") as *mut c_char;
            p = strchr(p, b'\\' as c_int);
            if p.is_null() {
                break;
            }
            *p = 0;
            p = p.add(1);
            (*info).lines[(*info).numLines as usize][3] = p;

            (*info).numLines += 1;
            if (*info).numLines >= MAX_SERVERSTATUS_LINES {
                break;
            }
        }
        // get the player list
        if (*info).numLines < MAX_SERVERSTATUS_LINES - 3 {
            // empty line
            (*info).lines[(*info).numLines as usize][0] = c!("") as *mut c_char;
            (*info).lines[(*info).numLines as usize][1] = c!("") as *mut c_char;
            (*info).lines[(*info).numLines as usize][2] = c!("") as *mut c_char;
            (*info).lines[(*info).numLines as usize][3] = c!("") as *mut c_char;
            (*info).numLines += 1;
            // header
            (*info).lines[(*info).numLines as usize][0] = c!("num") as *mut c_char;
            (*info).lines[(*info).numLines as usize][1] = c!("score") as *mut c_char;
            (*info).lines[(*info).numLines as usize][2] = c!("ping") as *mut c_char;
            (*info).lines[(*info).numLines as usize][3] = c!("name") as *mut c_char;
            (*info).numLines += 1;
            // parse players
            i = 0;
            len = 0;
            while !p.is_null() && *p != 0 {
                if *p == b'\\' as c_char {
                    *p = 0;
                    p = p.add(1);
                }
                if p.is_null() {
                    break;
                }
                score = p;
                p = strchr(p, b' ' as c_int);
                if p.is_null() {
                    break;
                }
                *p = 0;
                p = p.add(1);
                ping = p;
                p = strchr(p, b' ' as c_int);
                if p.is_null() {
                    break;
                }
                *p = 0;
                p = p.add(1);
                name = p;
                // (sizeof(info->pings)-len is a size_t, passed to an int:
                // negative once the buffer is full, and Q_strncpyz's
                // Com_Error ends it there)
                Com_sprintf(
                    (*info).pings.as_mut_ptr().wrapping_offset(len as isize),
                    (*info).pings.len().wrapping_sub(len as usize) as c_int,
                    c!("%d"),
                    i,
                );
                (*info).lines[(*info).numLines as usize][0] = (*info).pings.as_mut_ptr().wrapping_offset(len as isize);
                len = (len as usize)
                    .wrapping_add(strlen((*info).pings.as_ptr().wrapping_offset(len as isize)))
                    .wrapping_add(1) as c_int;
                (*info).lines[(*info).numLines as usize][1] = score;
                (*info).lines[(*info).numLines as usize][2] = ping;
                (*info).lines[(*info).numLines as usize][3] = name;
                (*info).numLines += 1;
                if (*info).numLines >= MAX_SERVERSTATUS_LINES {
                    break;
                }
                p = strchr(p, b'\\' as c_int);
                if p.is_null() {
                    break;
                }
                *p = 0;
                p = p.add(1);
                //
                i += 1;
            }
        }
        UI_SortServerStatusInfo(info);
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
==================
stristr
==================
*/
unsafe fn stristr(mut str: *mut c_char, charset: *mut c_char) -> *mut c_char {
    let mut i: c_int;

    while *str != 0 {
        i = 0;
        while *charset.offset(i as isize) != 0 && *str.offset(i as isize) != 0 {
            if toupper(*charset.offset(i as isize) as c_int) != toupper(*str.offset(i as isize) as c_int) {
                break;
            }
            i += 1;
        }
        if *charset.offset(i as isize) == 0 {
            return str;
        }
        str = str.add(1);
    }
    null_mut()
}

/*
==================
UI_BuildFindPlayerList
==================
*/
unsafe fn UI_BuildFindPlayerList(force: qboolean) {
    static mut numFound: c_int = 0;
    static mut numTimeOuts: c_int = 0;
    let mut i: c_int;
    let mut j: c_int;
    let mut resend: c_int;
    let mut info: serverStatusInfo_t = std::mem::zeroed();
    let mut name = [0 as c_char; MAX_NAME_LENGTH as usize + 2];
    let mut infoString = [0 as c_char; MAX_STRING_CHARS as usize];

    if force == 0 {
        if uiInfo.nextFindPlayerRefresh == 0 || uiInfo.nextFindPlayerRefresh > uiInfo.uiDC.realTime {
            return;
        }
    } else {
        memset(
            addr_of_mut!(uiInfo.pendingServerStatus) as *mut c_void,
            0,
            std::mem::size_of::<pendingServerStatus_t>(),
        );
        uiInfo.numFoundPlayerServers = 0;
        uiInfo.currentFoundPlayerServer = 0;
        trap_Cvar_VariableStringBuffer(
            c!("ui_findPlayer"),
            uiInfo.findPlayerName.as_mut_ptr(),
            uiInfo.findPlayerName.len() as c_int,
        );
        Q_CleanStr(uiInfo.findPlayerName.as_mut_ptr());
        // should have a string of some length
        if strlen(uiInfo.findPlayerName.as_ptr()) == 0 {
            uiInfo.nextFindPlayerRefresh = 0;
            return;
        }
        // set resend time
        resend = ui_serverStatusTimeOut.integer / 2 - 10;
        if resend < 50 {
            resend = 50;
        }
        trap_Cvar_Set(c!("cl_serverStatusResendTime"), va(c!("%d"), resend));
        // reset all server status requests
        trap_LAN_ServerStatus(null(), null_mut(), 0);
        //
        uiInfo.numFoundPlayerServers = 1;
        Com_sprintf(
            uiInfo.foundPlayerServerNames[(uiInfo.numFoundPlayerServers - 1) as usize].as_mut_ptr(),
            uiInfo.foundPlayerServerNames[(uiInfo.numFoundPlayerServers - 1) as usize].len() as c_int,
            c!("searching %d..."),
            uiInfo.pendingServerStatus.num,
        );
        numFound = 0;
        numTimeOuts = numTimeOuts.wrapping_add(1);
    }
    i = 0;
    while i < MAX_SERVERSTATUSREQUESTS {
        // if this pending server is valid
        if uiInfo.pendingServerStatus.server[i as usize].valid != 0 {
            // try to get the server status for this server
            if UI_GetServerStatusInfo(uiInfo.pendingServerStatus.server[i as usize].adrstr.as_ptr(), &mut info) != 0 {
                //
                numFound = numFound.wrapping_add(1);
                // parse through the server status lines
                j = 0;
                while j < info.numLines {
                    // should have ping info
                    if info.lines[j as usize][2].is_null() || *info.lines[j as usize][2] == 0 {
                        j += 1;
                        continue;
                    }
                    // clean string first
                    Q_strncpyz(name.as_mut_ptr(), info.lines[j as usize][3], name.len() as c_int);
                    Q_CleanStr(name.as_mut_ptr());
                    // if the player name is a substring
                    if !stristr(name.as_mut_ptr(), uiInfo.findPlayerName.as_mut_ptr()).is_null() {
                        // add to found server list if we have space (always leave space for a line with the number found)
                        if uiInfo.numFoundPlayerServers < MAX_FOUNDPLAYER_SERVERS - 1 {
                            //
                            Q_strncpyz(
                                ixb!(uiInfo.foundPlayerServerAddresses, uiInfo.numFoundPlayerServers - 1).as_mut_ptr(),
                                uiInfo.pendingServerStatus.server[i as usize].adrstr.as_ptr(),
                                uiInfo.foundPlayerServerAddresses[0].len() as c_int,
                            );
                            Q_strncpyz(
                                ixb!(uiInfo.foundPlayerServerNames, uiInfo.numFoundPlayerServers - 1).as_mut_ptr(),
                                uiInfo.pendingServerStatus.server[i as usize].name.as_ptr(),
                                uiInfo.foundPlayerServerNames[0].len() as c_int,
                            );
                            uiInfo.numFoundPlayerServers += 1;
                        } else {
                            // can't add any more so we're done
                            uiInfo.pendingServerStatus.num = uiInfo.serverStatus.numDisplayServers;
                        }
                    }
                    j += 1;
                }
                Com_sprintf(
                    ixb!(uiInfo.foundPlayerServerNames, uiInfo.numFoundPlayerServers - 1).as_mut_ptr(),
                    uiInfo.foundPlayerServerNames[0].len() as c_int,
                    c!("searching %d/%d..."),
                    uiInfo.pendingServerStatus.num,
                    numFound,
                );
                // retrieved the server status so reuse this spot
                uiInfo.pendingServerStatus.server[i as usize].valid = qfalse;
            }
        }
        // if empty pending slot or timed out
        if uiInfo.pendingServerStatus.server[i as usize].valid == 0
            || uiInfo.pendingServerStatus.server[i as usize].startTime
                < uiInfo.uiDC.realTime.wrapping_sub(ui_serverStatusTimeOut.integer)
        {
            if uiInfo.pendingServerStatus.server[i as usize].valid != 0 {
                numTimeOuts = numTimeOuts.wrapping_add(1);
            }
            // reset server status request for this address
            UI_GetServerStatusInfo(uiInfo.pendingServerStatus.server[i as usize].adrstr.as_ptr(), null_mut());
            // reuse pending slot
            uiInfo.pendingServerStatus.server[i as usize].valid = qfalse;
            // if we didn't try to get the status of all servers in the main browser yet
            if uiInfo.pendingServerStatus.num < uiInfo.serverStatus.numDisplayServers {
                uiInfo.pendingServerStatus.server[i as usize].startTime = uiInfo.uiDC.realTime;
                trap_LAN_GetServerAddressString(
                    ui_netSource.integer,
                    ixb!(uiInfo.serverStatus.displayServers, uiInfo.pendingServerStatus.num),
                    uiInfo.pendingServerStatus.server[i as usize].adrstr.as_mut_ptr(),
                    uiInfo.pendingServerStatus.server[i as usize].adrstr.len() as c_int,
                );
                trap_LAN_GetServerInfo(
                    ui_netSource.integer,
                    ixb!(uiInfo.serverStatus.displayServers, uiInfo.pendingServerStatus.num),
                    infoString.as_mut_ptr(),
                    infoString.len() as c_int,
                );
                Q_strncpyz(
                    uiInfo.pendingServerStatus.server[i as usize].name.as_mut_ptr(),
                    Info_ValueForKey(infoString.as_ptr(), c!("hostname")),
                    uiInfo.pendingServerStatus.server[0].name.len() as c_int,
                );
                uiInfo.pendingServerStatus.server[i as usize].valid = qtrue;
                uiInfo.pendingServerStatus.num += 1;
                Com_sprintf(
                    ixb!(uiInfo.foundPlayerServerNames, uiInfo.numFoundPlayerServers - 1).as_mut_ptr(),
                    uiInfo.foundPlayerServerNames[0].len() as c_int,
                    c!("searching %d/%d..."),
                    uiInfo.pendingServerStatus.num,
                    numFound,
                );
            }
        }
        i += 1;
    }
    i = 0;
    while i < MAX_SERVERSTATUSREQUESTS {
        if uiInfo.pendingServerStatus.server[i as usize].valid != 0 {
            break;
        }
        i += 1;
    }
    // if still trying to retrieve server status info
    if i < MAX_SERVERSTATUSREQUESTS {
        uiInfo.nextFindPlayerRefresh = uiInfo.uiDC.realTime.wrapping_add(25);
    } else {
        // add a line that shows the number of servers found
        if uiInfo.numFoundPlayerServers == 0 {
            // (the C writes this to foundPlayerServerNames[-1]: not written)
        } else {
            Com_sprintf(
                ixb!(uiInfo.foundPlayerServerNames, uiInfo.numFoundPlayerServers - 1).as_mut_ptr(),
                uiInfo.foundPlayerServerAddresses[0].len() as c_int,
                c!("%d server%s found with player %s"),
                uiInfo.numFoundPlayerServers - 1,
                if uiInfo.numFoundPlayerServers == 2 { c!("") } else { c!("s") },
                uiInfo.findPlayerName.as_ptr(),
            );
        }
        uiInfo.nextFindPlayerRefresh = 0;
        // show the server status info for the selected server
        UI_FeederSelection(FEEDER_FINDPLAYER as f32, uiInfo.currentFoundPlayerServer);
    }
}

/*
==================
UI_BuildServerStatus
==================
*/
unsafe fn UI_BuildServerStatus(force: qboolean) {
    if uiInfo.nextFindPlayerRefresh != 0 {
        return;
    }
    if force == 0 {
        if uiInfo.nextServerStatusRefresh == 0 || uiInfo.nextServerStatusRefresh > uiInfo.uiDC.realTime {
            return;
        }
    } else {
        Menu_SetFeederSelection(null_mut(), FEEDER_SERVERSTATUS, 0, null());
        uiInfo.serverStatusInfo.numLines = 0;
        // reset all server status requests
        trap_LAN_ServerStatus(null(), null_mut(), 0);
    }
    if uiInfo.serverStatus.currentServer < 0
        || uiInfo.serverStatus.currentServer > uiInfo.serverStatus.numDisplayServers
        || uiInfo.serverStatus.numDisplayServers == 0
    {
        return;
    }
    if UI_GetServerStatusInfo(uiInfo.serverStatusAddress.as_ptr(), addr_of_mut!(uiInfo.serverStatusInfo)) != 0 {
        uiInfo.nextServerStatusRefresh = 0;
        UI_GetServerStatusInfo(uiInfo.serverStatusAddress.as_ptr(), null_mut());
    } else {
        uiInfo.nextServerStatusRefresh = uiInfo.uiDC.realTime.wrapping_add(500);
    }
}

/*
==================
UI_FeederCount
==================
*/
unsafe extern "C" fn UI_FeederCount(feederID: f32) -> c_int {
    if feederID == FEEDER_HEADS as f32 {
        return UI_HeadCountByTeam();
    } else if feederID == FEEDER_Q3HEADS as f32 {
        return uiInfo.q3HeadCount;
    } else if feederID == FEEDER_CINEMATICS as f32 {
        return uiInfo.movieCount;
    } else if feederID == FEEDER_MAPS as f32 || feederID == FEEDER_ALLMAPS as f32 {
        return UI_MapCountByGameType(if feederID == FEEDER_MAPS as f32 { qtrue } else { qfalse });
    } else if feederID == FEEDER_SERVERS as f32 {
        return uiInfo.serverStatus.numDisplayServers;
    } else if feederID == FEEDER_SERVERSTATUS as f32 {
        return uiInfo.serverStatusInfo.numLines;
    } else if feederID == FEEDER_FINDPLAYER as f32 {
        return uiInfo.numFoundPlayerServers;
    } else if feederID == FEEDER_PLAYER_LIST as f32 {
        if uiInfo.uiDC.realTime > uiInfo.playerRefresh {
            uiInfo.playerRefresh = uiInfo.uiDC.realTime.wrapping_add(3000);
            UI_BuildPlayerList();
        }
        return uiInfo.playerCount;
    } else if feederID == FEEDER_TEAM_LIST as f32 {
        if uiInfo.uiDC.realTime > uiInfo.playerRefresh {
            uiInfo.playerRefresh = uiInfo.uiDC.realTime.wrapping_add(3000);
            UI_BuildPlayerList();
        }
        return uiInfo.myTeamCount;
    } else if feederID == FEEDER_MODS as f32 {
        return uiInfo.modCount;
    } else if feederID == FEEDER_DEMOS as f32 {
        return uiInfo.demoCount;
    }
    0
}

unsafe fn UI_SelectedMap(index: c_int, actual: *mut c_int) -> *const c_char {
    let mut i: c_int;
    let mut c: c_int;
    c = 0;
    *actual = 0;
    i = 0;
    while i < uiInfo.mapCount {
        if ixb!(uiInfo.mapList, i).active != 0 {
            if c == index {
                *actual = i;
                return ixb!(uiInfo.mapList, i).mapName;
            } else {
                c += 1;
            }
        }
        i += 1;
    }
    c!("")
}

unsafe fn UI_SelectedHead(index: c_int, actual: *mut c_int) -> *const c_char {
    let mut i: c_int;
    let mut c: c_int;
    c = 0;
    *actual = 0;
    i = 0;
    while i < uiInfo.characterCount {
        if ixb!(uiInfo.characterList, i).active != 0 {
            if c == index {
                *actual = i;
                return ixb!(uiInfo.characterList, i).name;
            } else {
                c += 1;
            }
        }
        i += 1;
    }
    c!("")
}

unsafe fn UI_GetIndexFromSelection(actual: c_int) -> c_int {
    let mut i: c_int;
    let mut c: c_int;
    c = 0;
    i = 0;
    while i < uiInfo.mapCount {
        if ixb!(uiInfo.mapList, i).active != 0 {
            if i == actual {
                return c;
            }
            c += 1;
        }
        i += 1;
    }
    0
}

unsafe fn UI_UpdatePendingPings() {
    trap_LAN_ResetPings(ui_netSource.integer);
    uiInfo.serverStatus.refreshActive = qtrue;
    uiInfo.serverStatus.refreshtime = uiInfo.uiDC.realTime.wrapping_add(1000);
}

unsafe extern "C" fn UI_FeederItemText(feederID: f32, index: c_int, column: c_int, handle: *mut qhandle_t) -> *const c_char {
    static mut info: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    static mut hostname: [c_char; 1024] = [0; 1024];
    static mut clientBuff: [c_char; 32] = [0; 32];
    static mut lastColumn: c_int = -1;
    static mut lastTime: c_int = 0;
    *handle = -1;
    if feederID == FEEDER_HEADS as f32 {
        let mut actual: c_int = 0;
        return UI_SelectedHead(index, &mut actual);
    } else if feederID == FEEDER_Q3HEADS as f32 {
        if index >= 0 && index < uiInfo.q3HeadCount {
            return uiInfo.q3HeadNames[index as usize].as_ptr();
        }
    } else if feederID == FEEDER_MAPS as f32 || feederID == FEEDER_ALLMAPS as f32 {
        let mut actual: c_int = 0;
        return UI_SelectedMap(index, &mut actual);
    } else if feederID == FEEDER_SERVERS as f32 {
        if index >= 0 && index < uiInfo.serverStatus.numDisplayServers {
            let ping: c_int;
            let game: c_int;
            let punkbuster: c_int;
            if lastColumn != column || lastTime > uiInfo.uiDC.realTime.wrapping_add(5000) {
                trap_LAN_GetServerInfo(
                    ui_netSource.integer,
                    uiInfo.serverStatus.displayServers[index as usize],
                    info.as_mut_ptr(),
                    MAX_STRING_CHARS as c_int,
                );
                lastColumn = column;
                lastTime = uiInfo.uiDC.realTime;
            }
            ping = atoi(Info_ValueForKey(info.as_ptr(), c!("ping")));
            if ping == -1 {
                // if we ever see a ping that is out of date, do a server refresh
                // UI_UpdatePendingPings();
            }
            match column {
                SORT_HOST => {
                    if ping <= 0 {
                        return Info_ValueForKey(info.as_ptr(), c!("addr"));
                    } else {
                        if ui_netSource.integer == AS_LOCAL {
                            // (the C does not check the nettype index; a
                            // LAN server's is NA_IP, past the table)
                            let nettype: c_int = atoi(Info_ValueForKey(info.as_ptr(), c!("nettype")));
                            let netname: *const c_char = if nettype >= 0 && nettype < netnames.len() as c_int {
                                *netnames.as_ptr().offset(nettype as isize)
                            } else {
                                c!("???")
                            };
                            Com_sprintf(
                                hostname.as_mut_ptr(),
                                hostname.len() as c_int,
                                c!("%s [%s]"),
                                Info_ValueForKey(info.as_ptr(), c!("hostname")),
                                netname,
                            );
                            return hostname.as_ptr();
                        } else {
                            Com_sprintf(
                                hostname.as_mut_ptr(),
                                hostname.len() as c_int,
                                c!("%s"),
                                Info_ValueForKey(info.as_ptr(), c!("hostname")),
                            );
                            return hostname.as_ptr();
                        }
                    }
                }
                SORT_MAP => return Info_ValueForKey(info.as_ptr(), c!("mapname")),
                SORT_CLIENTS => {
                    Com_sprintf(
                        clientBuff.as_mut_ptr(),
                        clientBuff.len() as c_int,
                        c!("%s (%s)"),
                        Info_ValueForKey(info.as_ptr(), c!("clients")),
                        Info_ValueForKey(info.as_ptr(), c!("sv_maxclients")),
                    );
                    return clientBuff.as_ptr();
                }
                SORT_GAME => {
                    game = atoi(Info_ValueForKey(info.as_ptr(), c!("gametype")));
                    if game >= 0 && game < numTeamArenaGameTypes {
                        return *teamArenaGameTypes.as_ptr().offset(game as isize);
                    } else {
                        return c!("Unknown");
                    }
                }
                SORT_PING => {
                    if ping <= 0 {
                        return c!("...");
                    } else {
                        return Info_ValueForKey(info.as_ptr(), c!("ping"));
                    }
                }
                SORT_PUNKBUSTER => {
                    punkbuster = atoi(Info_ValueForKey(info.as_ptr(), c!("punkbuster")));
                    if punkbuster != 0 {
                        return c!("Yes");
                    } else {
                        return c!("No");
                    }
                }
                _ => {}
            }
        }
    } else if feederID == FEEDER_SERVERSTATUS as f32 {
        if index >= 0 && index < uiInfo.serverStatusInfo.numLines {
            if column >= 0 && column < 4 {
                return uiInfo.serverStatusInfo.lines[index as usize][column as usize];
            }
        }
    } else if feederID == FEEDER_FINDPLAYER as f32 {
        if index >= 0 && index < uiInfo.numFoundPlayerServers {
            //return uiInfo.foundPlayerServerAddresses[index];
            return uiInfo.foundPlayerServerNames[index as usize].as_ptr();
        }
    } else if feederID == FEEDER_PLAYER_LIST as f32 {
        if index >= 0 && index < uiInfo.playerCount {
            return uiInfo.playerNames[index as usize].as_ptr();
        }
    } else if feederID == FEEDER_TEAM_LIST as f32 {
        if index >= 0 && index < uiInfo.myTeamCount {
            return uiInfo.teamNames[index as usize].as_ptr();
        }
    } else if feederID == FEEDER_MODS as f32 {
        if index >= 0 && index < uiInfo.modCount {
            if !uiInfo.modList[index as usize].modDescr.is_null() && *uiInfo.modList[index as usize].modDescr != 0 {
                return uiInfo.modList[index as usize].modDescr;
            } else {
                return uiInfo.modList[index as usize].modName;
            }
        }
    } else if feederID == FEEDER_CINEMATICS as f32 {
        if index >= 0 && index < uiInfo.movieCount {
            return uiInfo.movieList[index as usize];
        }
    } else if feederID == FEEDER_DEMOS as f32 {
        if index >= 0 && index < uiInfo.demoCount {
            return uiInfo.demoList[index as usize];
        }
    }
    c!("")
}

unsafe extern "C" fn UI_FeederItemImage(feederID: f32, mut index: c_int) -> qhandle_t {
    if feederID == FEEDER_HEADS as f32 {
        let mut actual: c_int = 0;
        UI_SelectedHead(index, &mut actual);
        index = actual;
        if index >= 0 && index < uiInfo.characterCount {
            if uiInfo.characterList[index as usize].headImage == -1 {
                uiInfo.characterList[index as usize].headImage =
                    trap_R_RegisterShaderNoMip(uiInfo.characterList[index as usize].imageName);
            }
            return uiInfo.characterList[index as usize].headImage;
        }
    } else if feederID == FEEDER_Q3HEADS as f32 {
        if index >= 0 && index < uiInfo.q3HeadCount {
            return uiInfo.q3HeadIcons[index as usize];
        }
    } else if feederID == FEEDER_ALLMAPS as f32 || feederID == FEEDER_MAPS as f32 {
        let mut actual: c_int = 0;
        UI_SelectedMap(index, &mut actual);
        index = actual;
        if index >= 0 && index < uiInfo.mapCount {
            if uiInfo.mapList[index as usize].levelShot == -1 {
                uiInfo.mapList[index as usize].levelShot =
                    trap_R_RegisterShaderNoMip(uiInfo.mapList[index as usize].imageName);
            }
            return uiInfo.mapList[index as usize].levelShot;
        }
    }
    0
}

#[allow(unused_variables, unused_assignments)]
unsafe extern "C" fn UI_FeederSelection(feederID: f32, mut index: c_int) {
    static mut info: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    if feederID == FEEDER_HEADS as f32 {
        let mut actual: c_int = 0;
        UI_SelectedHead(index, &mut actual);
        index = actual;
        if index >= 0 && index < uiInfo.characterCount {
            trap_Cvar_Set(c!("team_model"), va(c!("%s"), uiInfo.characterList[index as usize].base));
            trap_Cvar_Set(c!("team_headmodel"), va(c!("*%s"), uiInfo.characterList[index as usize].name));
            updateModel = qtrue;
        }
    } else if feederID == FEEDER_Q3HEADS as f32 {
        if index >= 0 && index < uiInfo.q3HeadCount {
            trap_Cvar_Set(c!("model"), uiInfo.q3HeadNames[index as usize].as_ptr());
            trap_Cvar_Set(c!("headmodel"), uiInfo.q3HeadNames[index as usize].as_ptr());
            updateModel = qtrue;
        }
    } else if feederID == FEEDER_MAPS as f32 || feederID == FEEDER_ALLMAPS as f32 {
        let mut actual: c_int = 0;
        let map: c_int;
        map = if feederID == FEEDER_ALLMAPS as f32 { ui_currentNetMap.integer } else { ui_currentMap.integer };
        if ixb!(uiInfo.mapList, map).cinematic >= 0 {
            trap_CIN_StopCinematic(ixb!(uiInfo.mapList, map).cinematic);
            ixb!(uiInfo.mapList, map).cinematic = -1;
        }
        UI_SelectedMap(index, &mut actual);
        trap_Cvar_Set(c!("ui_mapIndex"), va(c!("%d"), index));
        ui_mapIndex.integer = index;

        if feederID == FEEDER_MAPS as f32 {
            ui_currentMap.integer = actual;
            trap_Cvar_Set(c!("ui_currentMap"), va(c!("%d"), actual));
            ixb!(uiInfo.mapList, ui_currentMap.integer).cinematic = trap_CIN_PlayCinematic(
                va(c!("%s.roq"), ixb!(uiInfo.mapList, ui_currentMap.integer).mapLoadName),
                0,
                0,
                0,
                0,
                CIN_loop | CIN_silent,
            );
            UI_LoadBestScores(
                ixb!(uiInfo.mapList, ui_currentMap.integer).mapLoadName,
                ixb!(uiInfo.gameTypes, ui_gameType.integer).gtEnum,
            );
            trap_Cvar_Set(c!("ui_opponentModel"), ixb!(uiInfo.mapList, ui_currentMap.integer).opponentName);
            updateOpponentModel = qtrue;
        } else {
            ui_currentNetMap.integer = actual;
            trap_Cvar_Set(c!("ui_currentNetMap"), va(c!("%d"), actual));
            ixb!(uiInfo.mapList, ui_currentNetMap.integer).cinematic = trap_CIN_PlayCinematic(
                va(c!("%s.roq"), ixb!(uiInfo.mapList, ui_currentNetMap.integer).mapLoadName),
                0,
                0,
                0,
                0,
                CIN_loop | CIN_silent,
            );
        }
    } else if feederID == FEEDER_SERVERS as f32 {
        let mut mapName: *const c_char = null();
        let mut none: c_int = 0;
        uiInfo.serverStatus.currentServer = index;
        trap_LAN_GetServerInfo(
            ui_netSource.integer,
            *UI_At(addr_of_mut!(uiInfo.serverStatus.displayServers), index, &mut none),
            info.as_mut_ptr(),
            MAX_STRING_CHARS as c_int,
        );
        uiInfo.serverStatus.currentServerPreview =
            trap_R_RegisterShaderNoMip(va(c!("levelshots/%s"), Info_ValueForKey(info.as_ptr(), c!("mapname"))));
        if uiInfo.serverStatus.currentServerCinematic >= 0 {
            trap_CIN_StopCinematic(uiInfo.serverStatus.currentServerCinematic);
            uiInfo.serverStatus.currentServerCinematic = -1;
        }
        mapName = Info_ValueForKey(info.as_ptr(), c!("mapname"));
        if !mapName.is_null() && *mapName != 0 {
            uiInfo.serverStatus.currentServerCinematic =
                trap_CIN_PlayCinematic(va(c!("%s.roq"), mapName), 0, 0, 0, 0, CIN_loop | CIN_silent);
        }
    } else if feederID == FEEDER_SERVERSTATUS as f32 {
        //
    } else if feederID == FEEDER_FINDPLAYER as f32 {
        uiInfo.currentFoundPlayerServer = index;
        //
        if index < uiInfo.numFoundPlayerServers - 1 {
            // build a new server status for this server
            Q_strncpyz(
                uiInfo.serverStatusAddress.as_mut_ptr(),
                ixb!(uiInfo.foundPlayerServerAddresses, uiInfo.currentFoundPlayerServer).as_ptr(),
                uiInfo.serverStatusAddress.len() as c_int,
            );
            Menu_SetFeederSelection(null_mut(), FEEDER_SERVERSTATUS, 0, null());
            UI_BuildServerStatus(qtrue);
        }
    } else if feederID == FEEDER_PLAYER_LIST as f32 {
        uiInfo.playerIndex = index;
    } else if feederID == FEEDER_TEAM_LIST as f32 {
        uiInfo.teamIndex = index;
    } else if feederID == FEEDER_MODS as f32 {
        uiInfo.modIndex = index;
    } else if feederID == FEEDER_CINEMATICS as f32 {
        uiInfo.movieIndex = index;
        if uiInfo.previewMovie >= 0 {
            trap_CIN_StopCinematic(uiInfo.previewMovie);
        }
        uiInfo.previewMovie = -1;
    } else if feederID == FEEDER_DEMOS as f32 {
        uiInfo.demoIndex = index;
    }
}

/// The slot a parser fills: `count`, or the last one once the table is full
/// (the C's count stops at `max` and it writes one past the array).
fn UI_ParseSlot(count: c_int, max: c_int) -> c_int {
    if count < max {
        count
    } else {
        max - 1
    }
}

unsafe fn Team_Parse(p: *mut *mut c_char) -> qboolean {
    let mut token: *mut c_char;
    let mut tempStr: *const c_char = null();
    let mut i: c_int;

    token = COM_ParseExt(p, qtrue as c_int);

    if *token != b'{' as c_char {
        return qfalse;
    }

    loop {
        token = COM_ParseExt(p, qtrue as c_int);

        if Q_stricmp(token, c!("}")) == 0 {
            return qtrue;
        }

        if token.is_null() || *token == 0 {
            return qfalse;
        }

        if *token == b'{' as c_char {
            let n = UI_ParseSlot(uiInfo.teamCount, MAX_TEAMS) as usize;
            // seven tokens per line, team name and icon, and 5 team member names
            if String_Parse(p, &mut uiInfo.teamList[n].teamName) == 0 || String_Parse(p, &mut tempStr) == 0 {
                return qfalse;
            }

            uiInfo.teamList[n].imageName = tempStr;
            uiInfo.teamList[n].teamIcon = trap_R_RegisterShaderNoMip(uiInfo.teamList[n].imageName);
            uiInfo.teamList[n].teamIcon_Metal =
                trap_R_RegisterShaderNoMip(va(c!("%s_metal"), uiInfo.teamList[n].imageName));
            uiInfo.teamList[n].teamIcon_Name = trap_R_RegisterShaderNoMip(va(c!("%s_name"), uiInfo.teamList[n].imageName));

            uiInfo.teamList[n].cinematic = -1;

            i = 0;
            while i < TEAM_MEMBERS {
                uiInfo.teamList[n].teamMembers[i as usize] = null();
                if String_Parse(p, &mut uiInfo.teamList[n].teamMembers[i as usize]) == 0 {
                    return qfalse;
                }
                i += 1;
            }

            Com_Printf(c!("Loaded team %s with team icon %s.\n"), uiInfo.teamList[n].teamName, tempStr);
            if uiInfo.teamCount < MAX_TEAMS {
                uiInfo.teamCount += 1;
            } else {
                Com_Printf(c!("Too many teams, last team replaced!\n"));
            }
            token = COM_ParseExt(p, qtrue as c_int);
            if *token != b'}' as c_char {
                return qfalse;
            }
        }
    }
}

unsafe fn Character_Parse(p: *mut *mut c_char) -> qboolean {
    let mut token: *mut c_char;
    let mut tempStr: *const c_char = null();

    token = COM_ParseExt(p, qtrue as c_int);

    if *token != b'{' as c_char {
        return qfalse;
    }

    loop {
        token = COM_ParseExt(p, qtrue as c_int);

        if Q_stricmp(token, c!("}")) == 0 {
            return qtrue;
        }

        if token.is_null() || *token == 0 {
            return qfalse;
        }

        if *token == b'{' as c_char {
            let n = UI_ParseSlot(uiInfo.characterCount, MAX_HEADS) as usize;
            // two tokens per line, character name and sex
            if String_Parse(p, &mut uiInfo.characterList[n].name) == 0 || String_Parse(p, &mut tempStr) == 0 {
                return qfalse;
            }

            uiInfo.characterList[n].headImage = -1;
            uiInfo.characterList[n].imageName =
                String_Alloc(va(c!("models/players/heads/%s/icon_default.tga"), uiInfo.characterList[n].name));

            if !tempStr.is_null() && Q_stricmp(tempStr, c!("female")) == 0 {
                uiInfo.characterList[n].base = String_Alloc(va(c!("Janet")));
            } else if !tempStr.is_null() && Q_stricmp(tempStr, c!("male")) == 0 {
                uiInfo.characterList[n].base = String_Alloc(va(c!("James")));
            } else {
                uiInfo.characterList[n].base = String_Alloc(va(c!("%s"), tempStr));
            }

            Com_Printf(
                c!("Loaded %s character %s.\n"),
                uiInfo.characterList[n].base,
                uiInfo.characterList[n].name,
            );
            if uiInfo.characterCount < MAX_HEADS {
                uiInfo.characterCount += 1;
            } else {
                Com_Printf(c!("Too many characters, last character replaced!\n"));
            }

            token = COM_ParseExt(p, qtrue as c_int);
            if *token != b'}' as c_char {
                return qfalse;
            }
        }
    }
}

unsafe fn Alias_Parse(p: *mut *mut c_char) -> qboolean {
    let mut token: *mut c_char;

    token = COM_ParseExt(p, qtrue as c_int);

    if *token != b'{' as c_char {
        return qfalse;
    }

    loop {
        token = COM_ParseExt(p, qtrue as c_int);

        if Q_stricmp(token, c!("}")) == 0 {
            return qtrue;
        }

        if token.is_null() || *token == 0 {
            return qfalse;
        }

        if *token == b'{' as c_char {
            let n = UI_ParseSlot(uiInfo.aliasCount, MAX_ALIASES) as usize;
            // three tokens per line, character name, bot alias, and preferred action a - all purpose, d - defense, o - offense
            if String_Parse(p, &mut uiInfo.aliasList[n].name) == 0
                || String_Parse(p, &mut uiInfo.aliasList[n].ai) == 0
                || String_Parse(p, &mut uiInfo.aliasList[n].action) == 0
            {
                return qfalse;
            }

            Com_Printf(
                c!("Loaded character alias %s using character ai %s.\n"),
                uiInfo.aliasList[n].name,
                uiInfo.aliasList[n].ai,
            );
            if uiInfo.aliasCount < MAX_ALIASES {
                uiInfo.aliasCount += 1;
            } else {
                Com_Printf(c!("Too many aliases, last alias replaced!\n"));
            }

            token = COM_ParseExt(p, qtrue as c_int);
            if *token != b'}' as c_char {
                return qfalse;
            }
        }
    }
}

// mode
// 0 - high level parsing
// 1 - team parsing
// 2 - character parsing
#[allow(unused_variables, unused_assignments)]
unsafe fn UI_ParseTeamInfo(teamFile: *const c_char) {
    let mut token: *mut c_char;
    let mut p: *mut c_char;
    let mut buff: *mut c_char = null_mut();
    //static int mode = 0; TTimo: unused

    buff = GetMenuBuffer(teamFile);
    if buff.is_null() {
        return;
    }

    p = buff;

    loop {
        token = COM_ParseExt(&mut p, qtrue as c_int);
        if token.is_null() || *token == 0 || *token == b'}' as c_char {
            break;
        }

        if Q_stricmp(token, c!("}")) == 0 {
            break;
        }

        if Q_stricmp(token, c!("teams")) == 0 {
            if Team_Parse(&mut p) != 0 {
                continue;
            } else {
                break;
            }
        }

        if Q_stricmp(token, c!("characters")) == 0 {
            Character_Parse(&mut p);
        }

        if Q_stricmp(token, c!("aliases")) == 0 {
            Alias_Parse(&mut p);
        }
    }
}

unsafe fn GameType_Parse(p: *mut *mut c_char, join: qboolean) -> qboolean {
    let mut token: *mut c_char;

    token = COM_ParseExt(p, qtrue as c_int);

    if *token != b'{' as c_char {
        return qfalse;
    }

    if join != 0 {
        uiInfo.numJoinGameTypes = 0;
    } else {
        uiInfo.numGameTypes = 0;
    }

    loop {
        token = COM_ParseExt(p, qtrue as c_int);

        if Q_stricmp(token, c!("}")) == 0 {
            return qtrue;
        }

        if token.is_null() || *token == 0 {
            return qfalse;
        }

        if *token == b'{' as c_char {
            // two tokens per line, character name and sex
            if join != 0 {
                let n = UI_ParseSlot(uiInfo.numJoinGameTypes, MAX_GAMETYPES) as usize;
                if String_Parse(p, &mut uiInfo.joinGameTypes[n].gameType) == 0
                    || Int_Parse(p, &mut uiInfo.joinGameTypes[n].gtEnum) == 0
                {
                    return qfalse;
                }
            } else {
                let n = UI_ParseSlot(uiInfo.numGameTypes, MAX_GAMETYPES) as usize;
                if String_Parse(p, &mut uiInfo.gameTypes[n].gameType) == 0
                    || Int_Parse(p, &mut uiInfo.gameTypes[n].gtEnum) == 0
                {
                    return qfalse;
                }
            }

            if join != 0 {
                if uiInfo.numJoinGameTypes < MAX_GAMETYPES {
                    uiInfo.numJoinGameTypes += 1;
                } else {
                    Com_Printf(c!("Too many net game types, last one replace!\n"));
                }
            } else {
                if uiInfo.numGameTypes < MAX_GAMETYPES {
                    uiInfo.numGameTypes += 1;
                } else {
                    Com_Printf(c!("Too many game types, last one replace!\n"));
                }
            }

            token = COM_ParseExt(p, qtrue as c_int);
            if *token != b'}' as c_char {
                return qfalse;
            }
        }
    }
}

unsafe fn MapList_Parse(p: *mut *mut c_char) -> qboolean {
    let mut token: *mut c_char;

    token = COM_ParseExt(p, qtrue as c_int);

    if *token != b'{' as c_char {
        return qfalse;
    }

    uiInfo.mapCount = 0;

    loop {
        token = COM_ParseExt(p, qtrue as c_int);

        if Q_stricmp(token, c!("}")) == 0 {
            return qtrue;
        }

        if token.is_null() || *token == 0 {
            return qfalse;
        }

        if *token == b'{' as c_char {
            let n = UI_ParseSlot(uiInfo.mapCount, MAX_MAPS) as usize;
            if String_Parse(p, &mut uiInfo.mapList[n].mapName) == 0
                || String_Parse(p, &mut uiInfo.mapList[n].mapLoadName) == 0
                || Int_Parse(p, &mut uiInfo.mapList[n].teamMembers) == 0
            {
                return qfalse;
            }

            if String_Parse(p, &mut uiInfo.mapList[n].opponentName) == 0 {
                return qfalse;
            }

            uiInfo.mapList[n].typeBits = 0;

            loop {
                token = COM_ParseExt(p, qtrue as c_int);
                if *token >= b'0' as c_char && *token <= b'9' as c_char {
                    uiInfo.mapList[n].typeBits |= 1 << (*token as c_int - 0x030);
                    if Int_Parse(p, &mut uiInfo.mapList[n].timeToBeat[(*token as c_int - 0x30) as usize]) == 0 {
                        return qfalse;
                    }
                } else {
                    break;
                }
            }

            //mapList[mapCount].imageName = String_Alloc(va("levelshots/%s", mapList[mapCount].mapLoadName));
            //if (uiInfo.mapCount == 0) {
            // only load the first cinematic, selection loads the others
            //  uiInfo.mapList[uiInfo.mapCount].cinematic = trap_CIN_PlayCinematic(va("%s.roq",uiInfo.mapList[uiInfo.mapCount].mapLoadName), qfalse, qfalse, qtrue, 0, 0, 0, 0);
            //}
            uiInfo.mapList[n].cinematic = -1;
            uiInfo.mapList[n].levelShot =
                trap_R_RegisterShaderNoMip(va(c!("levelshots/%s_small"), uiInfo.mapList[n].mapLoadName));

            if uiInfo.mapCount < MAX_MAPS {
                uiInfo.mapCount += 1;
            } else {
                Com_Printf(c!("Too many maps, last one replaced!\n"));
            }
        }
    }
}

#[allow(unused_variables, unused_assignments)]
unsafe fn UI_ParseGameInfo(teamFile: *const c_char) {
    let mut token: *mut c_char;
    let mut p: *mut c_char;
    let mut buff: *mut c_char = null_mut();
    //int mode = 0; TTimo: unused

    buff = GetMenuBuffer(teamFile);
    if buff.is_null() {
        return;
    }

    p = buff;

    loop {
        token = COM_ParseExt(&mut p, qtrue as c_int);
        if token.is_null() || *token == 0 || *token == b'}' as c_char {
            break;
        }

        if Q_stricmp(token, c!("}")) == 0 {
            break;
        }

        if Q_stricmp(token, c!("gametypes")) == 0 {
            if GameType_Parse(&mut p, qfalse) != 0 {
                continue;
            } else {
                break;
            }
        }

        if Q_stricmp(token, c!("joingametypes")) == 0 {
            if GameType_Parse(&mut p, qtrue) != 0 {
                continue;
            } else {
                break;
            }
        }

        if Q_stricmp(token, c!("maps")) == 0 {
            // start a new menu
            MapList_Parse(&mut p);
        }
    }
}

unsafe extern "C" fn UI_Pause(b: qboolean) {
    if b != 0 {
        // pause the game and set the ui keycatcher
        trap_Cvar_Set(c!("cl_paused"), c!("1"));
        trap_Key_SetCatcher(KEYCATCH_UI);
    } else {
        // unpause the game and clear the ui keycatcher
        trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
        trap_Key_ClearStates();
        trap_Cvar_Set(c!("cl_paused"), c!("0"));
    }
}

// (UI_OwnerDraw_Width: #ifndef MISSIONPACK, not compiled)

unsafe extern "C" fn UI_PlayCinematic(name: *const c_char, x: f32, y: f32, w: f32, h: f32) -> c_int {
    trap_CIN_PlayCinematic(name, c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h), CIN_loop | CIN_silent)
}

unsafe extern "C" fn UI_StopCinematic(mut handle: c_int) {
    if handle >= 0 {
        trap_CIN_StopCinematic(handle);
    } else {
        handle = handle.wrapping_abs();
        if handle == UI_MAPCINEMATIC {
            if ixb!(uiInfo.mapList, ui_currentMap.integer).cinematic >= 0 {
                trap_CIN_StopCinematic(ixb!(uiInfo.mapList, ui_currentMap.integer).cinematic);
                ixb!(uiInfo.mapList, ui_currentMap.integer).cinematic = -1;
            }
        } else if handle == UI_NETMAPCINEMATIC {
            if uiInfo.serverStatus.currentServerCinematic >= 0 {
                trap_CIN_StopCinematic(uiInfo.serverStatus.currentServerCinematic);
                uiInfo.serverStatus.currentServerCinematic = -1;
            }
        } else if handle == UI_CLANCINEMATIC {
            let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c!("ui_teamName")));
            if i >= 0 && i < uiInfo.teamCount {
                if uiInfo.teamList[i as usize].cinematic >= 0 {
                    trap_CIN_StopCinematic(uiInfo.teamList[i as usize].cinematic);
                    uiInfo.teamList[i as usize].cinematic = -1;
                }
            }
        }
    }
}

unsafe extern "C" fn UI_DrawCinematic(handle: c_int, x: f32, y: f32, w: f32, h: f32) {
    trap_CIN_SetExtents(handle, c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h));
    trap_CIN_DrawCinematic(handle);
}

unsafe extern "C" fn UI_RunCinematicFrame(handle: c_int) {
    trap_CIN_RunCinematic(handle);
}

/*
=================
PlayerModel_BuildList
=================
*/
unsafe fn UI_BuildQ3Model_List() {
    let numdirs: c_int;
    let mut numfiles: c_int;
    let mut dirlist = [0 as c_char; 2048];
    let mut filelist = [0 as c_char; 2048];
    let mut skinname = [0 as c_char; 64];
    let mut scratch = [0 as c_char; 256];
    let mut dirptr: *mut c_char;
    let mut fileptr: *mut c_char;
    let mut i: c_int;
    let mut j: c_int;
    let mut k: c_int;
    let mut dirty: c_int;
    let mut dirlen: c_int;
    let mut filelen: c_int;

    uiInfo.q3HeadCount = 0;

    // iterate directory of all player models
    numdirs = trap_FS_GetFileList(c!("models/players"), c!("/"), dirlist.as_mut_ptr(), 2048);
    dirptr = dirlist.as_mut_ptr();
    i = 0;
    while i < numdirs && uiInfo.q3HeadCount < MAX_PLAYERMODELS {
        dirlen = strlen(dirptr) as c_int;

        if dirlen != 0 && *dirptr.offset((dirlen - 1) as isize) == b'/' as c_char {
            *dirptr.offset((dirlen - 1) as isize) = 0;
        }

        if !(strcmp(dirptr, c!(".")) == 0 || strcmp(dirptr, c!("..")) == 0) {
            // iterate all skin files in directory
            numfiles = trap_FS_GetFileList(va(c!("models/players/%s"), dirptr), c!("tga"), filelist.as_mut_ptr(), 2048);
            fileptr = filelist.as_mut_ptr();
            j = 0;
            while j < numfiles && uiInfo.q3HeadCount < MAX_PLAYERMODELS {
                filelen = strlen(fileptr) as c_int;

                // (COM_StripExtension does not bound its copy: a name of 64
                // characters or more before the dot overruns skinname)
                let mut stemlen: usize = 0;
                while *fileptr.add(stemlen) != 0 && *fileptr.add(stemlen) != b'.' as c_char {
                    stemlen += 1;
                }
                if stemlen < skinname.len() {
                    COM_StripExtension(fileptr, skinname.as_mut_ptr());
                } else {
                    memcpy(skinname.as_mut_ptr() as *mut c_void, fileptr as *const c_void, skinname.len() - 1);
                    skinname[skinname.len() - 1] = 0;
                }

                // look for icon_????
                if Q_stricmpn(skinname.as_ptr(), c!("icon_"), 5) == 0
                    && !(Q_stricmp(skinname.as_ptr(), c!("icon_blue")) == 0
                        || Q_stricmp(skinname.as_ptr(), c!("icon_red")) == 0)
                {
                    if Q_stricmp(skinname.as_ptr(), c!("icon_default")) == 0 {
                        Com_sprintf(scratch.as_mut_ptr(), scratch.len() as c_int, dirptr);
                    } else {
                        Com_sprintf(scratch.as_mut_ptr(), scratch.len() as c_int, c!("%s/%s"), dirptr, skinname.as_ptr().add(5));
                    }
                    dirty = 0;
                    k = 0;
                    while k < uiInfo.q3HeadCount {
                        if Q_stricmp(scratch.as_ptr(), uiInfo.q3HeadNames[uiInfo.q3HeadCount as usize].as_ptr()) == 0 {
                            dirty = 1;
                            break;
                        }
                        k += 1;
                    }
                    if dirty == 0 {
                        Com_sprintf(
                            uiInfo.q3HeadNames[uiInfo.q3HeadCount as usize].as_mut_ptr(),
                            uiInfo.q3HeadNames[uiInfo.q3HeadCount as usize].len() as c_int,
                            scratch.as_ptr(),
                        );
                        let h = trap_R_RegisterShaderNoMip(va(c!("models/players/%s/%s"), dirptr, skinname.as_ptr()));
                        uiInfo.q3HeadIcons[uiInfo.q3HeadCount as usize] = h;
                        uiInfo.q3HeadCount += 1;
                    }
                }

                j += 1;
                fileptr = fileptr.offset((filelen + 1) as isize);
            }
        }
        i += 1;
        dirptr = dirptr.offset((dirlen + 1) as isize);
    }
}

/*
=================
UI_Init
=================
*/
#[allow(unused_variables, unused_assignments)]
pub unsafe extern "C" fn _UI_Init(inGameLoad: qboolean) {
    let mut menuSet: *const c_char;
    let start: c_int;

    //uiInfo.inGameLoad = inGameLoad;

    UI_RegisterCvars();
    UI_InitMemory();

    // cache redundant calulations
    trap_GetGlconfig(addr_of_mut!(uiInfo.uiDC.glconfig));

    // for 640x480 virtualized screen
    uiInfo.uiDC.yscale = (uiInfo.uiDC.glconfig.vidHeight as f64 * (1.0 / 480.0)) as f32;
    uiInfo.uiDC.xscale = (uiInfo.uiDC.glconfig.vidWidth as f64 * (1.0 / 640.0)) as f32;
    if uiInfo.uiDC.glconfig.vidWidth.wrapping_mul(480) > uiInfo.uiDC.glconfig.vidHeight.wrapping_mul(640) {
        // wide screen
        uiInfo.uiDC.bias = (0.5
            * (uiInfo.uiDC.glconfig.vidWidth as f64 - (uiInfo.uiDC.glconfig.vidHeight as f64 * (640.0 / 480.0))))
            as f32;
    } else {
        // no wide screen
        uiInfo.uiDC.bias = 0.0;
    }

    //UI_Load();
    uiInfo.uiDC.registerShaderNoMip = Some(trap_R_RegisterShaderNoMip);
    uiInfo.uiDC.setColor = Some(UI_SetColor);
    uiInfo.uiDC.drawHandlePic = Some(UI_DrawHandlePic);
    uiInfo.uiDC.drawStretchPic = Some(trap_R_DrawStretchPic);
    uiInfo.uiDC.drawText = Some(Text_Paint);
    uiInfo.uiDC.textWidth = Some(Text_Width);
    uiInfo.uiDC.textHeight = Some(Text_Height);
    uiInfo.uiDC.registerModel = Some(trap_R_RegisterModel);
    uiInfo.uiDC.modelBounds = Some(trap_R_ModelBounds);
    uiInfo.uiDC.fillRect = Some(UI_FillRect);
    uiInfo.uiDC.drawRect = Some(_UI_DrawRect);
    uiInfo.uiDC.drawSides = Some(_UI_DrawSides);
    uiInfo.uiDC.drawTopBottom = Some(_UI_DrawTopBottom);
    uiInfo.uiDC.clearScene = Some(trap_R_ClearScene);
    uiInfo.uiDC.drawSides = Some(_UI_DrawSides);
    uiInfo.uiDC.addRefEntityToScene = Some(trap_R_AddRefEntityToScene);
    uiInfo.uiDC.renderScene = Some(trap_R_RenderScene);
    uiInfo.uiDC.registerFont = Some(trap_R_RegisterFont);
    uiInfo.uiDC.ownerDrawItem = Some(UI_OwnerDraw);
    uiInfo.uiDC.getValue = Some(UI_GetValue);
    uiInfo.uiDC.ownerDrawVisible = Some(UI_OwnerDrawVisible);
    uiInfo.uiDC.runScript = Some(UI_RunMenuScript);
    uiInfo.uiDC.getTeamColor = Some(UI_GetTeamColor);
    uiInfo.uiDC.setCVar = Some(trap_Cvar_Set);
    uiInfo.uiDC.getCVarString = Some(trap_Cvar_VariableStringBuffer);
    uiInfo.uiDC.getCVarValue = Some(trap_Cvar_VariableValue);
    uiInfo.uiDC.drawTextWithCursor = Some(Text_PaintWithCursor);
    uiInfo.uiDC.setOverstrikeMode = Some(trap_Key_SetOverstrikeMode);
    uiInfo.uiDC.getOverstrikeMode = Some(trap_Key_GetOverstrikeMode);
    uiInfo.uiDC.startLocalSound = Some(trap_S_StartLocalSound);
    uiInfo.uiDC.ownerDrawHandleKey = Some(UI_OwnerDrawHandleKey);
    uiInfo.uiDC.feederCount = Some(UI_FeederCount);
    uiInfo.uiDC.feederItemImage = Some(UI_FeederItemImage);
    uiInfo.uiDC.feederItemText = Some(UI_FeederItemText);
    uiInfo.uiDC.feederSelection = Some(UI_FeederSelection);
    uiInfo.uiDC.setBinding = Some(trap_Key_SetBinding);
    uiInfo.uiDC.getBindingBuf = Some(trap_Key_GetBindingBuf);
    uiInfo.uiDC.keynumToStringBuf = Some(trap_Key_KeynumToStringBuf);
    uiInfo.uiDC.executeText = Some(trap_Cmd_ExecuteText);
    // Com_Error doesn't return; the table's type says void
    uiInfo.uiDC.Error = Some(std::mem::transmute::<
        unsafe extern "C" fn(c_int, *const c_char, ...) -> !,
        unsafe extern "C" fn(c_int, *const c_char, ...),
    >(Com_Error));
    uiInfo.uiDC.Print = Some(Com_Printf);
    uiInfo.uiDC.Pause = Some(UI_Pause);
    uiInfo.uiDC.ownerDrawWidth = Some(UI_OwnerDrawWidth);
    uiInfo.uiDC.registerSound = Some(trap_S_RegisterSound);
    uiInfo.uiDC.startBackgroundTrack = Some(trap_S_StartBackgroundTrack);
    uiInfo.uiDC.stopBackgroundTrack = Some(trap_S_StopBackgroundTrack);
    uiInfo.uiDC.playCinematic = Some(UI_PlayCinematic);
    uiInfo.uiDC.stopCinematic = Some(UI_StopCinematic);
    uiInfo.uiDC.drawCinematic = Some(UI_DrawCinematic);
    uiInfo.uiDC.runCinematicFrame = Some(UI_RunCinematicFrame);

    Init_Display(addr_of_mut!(uiInfo.uiDC));

    String_Init();

    uiInfo.uiDC.cursor = trap_R_RegisterShaderNoMip(c!("menu/art/3_cursor2"));
    uiInfo.uiDC.whiteShader = trap_R_RegisterShaderNoMip(c!("white"));

    AssetCache();

    start = trap_Milliseconds();

    uiInfo.teamCount = 0;
    uiInfo.characterCount = 0;
    uiInfo.aliasCount = 0;

    // (#ifdef PRE_RELEASE_TADEMO: demoteaminfo.txt, demogameinfo.txt)
    UI_ParseTeamInfo(c!("teaminfo.txt"));
    UI_LoadTeams();
    UI_ParseGameInfo(c!("gameinfo.txt"));

    menuSet = UI_Cvar_VariableString(c!("ui_menuFiles"));
    if menuSet.is_null() || *menuSet == 0 {
        menuSet = c!("ui/menus.txt");
    }

    // (#if 0: ui/ingame.txt alone when uiInfo.inGameLoad)
    UI_LoadMenus(menuSet, qtrue);
    UI_LoadMenus(c!("ui/ingame.txt"), qfalse);

    Menus_CloseAll();

    trap_LAN_LoadCachedServers();
    UI_LoadBestScores(
        ixb!(uiInfo.mapList, ui_currentMap.integer).mapLoadName,
        ixb!(uiInfo.gameTypes, ui_gameType.integer).gtEnum,
    );

    UI_BuildQ3Model_List();
    UI_LoadBots();

    // sets defaults for ui temp cvars
    let mut none: c_int = 0;
    uiInfo.effectsColor = *UI_At(addr_of_mut!(gamecodetoui), c_ftoi(trap_Cvar_VariableValue(c!("color1"))).wrapping_sub(1), &mut none);
    uiInfo.currentCrosshair = c_ftoi(trap_Cvar_VariableValue(c!("cg_drawCrosshair")));
    trap_Cvar_Set(
        c!("ui_mousePitch"),
        if trap_Cvar_VariableValue(c!("m_pitch")) >= 0.0 { c!("0") } else { c!("1") },
    );

    uiInfo.serverStatus.currentServerCinematic = -1;
    uiInfo.previewMovie = -1;

    if trap_Cvar_VariableValue(c!("ui_TeamArenaFirstRun")) == 0.0 {
        trap_Cvar_Set(c!("s_volume"), c!("0.8"));
        trap_Cvar_Set(c!("s_musicvolume"), c!("0.5"));
        trap_Cvar_Set(c!("ui_TeamArenaFirstRun"), c!("1"));
    }

    trap_Cvar_Register(null_mut(), c!("debug_protocol"), c!(""), 0);

    trap_Cvar_Set(c!("ui_actualNetGameType"), va(c!("%d"), ui_netGameType.integer));
}

/*
=================
UI_KeyEvent
=================
*/
pub unsafe extern "C" fn _UI_KeyEvent(key: c_int, down: qboolean) {
    if Menu_Count() > 0 {
        let menu: *mut menuDef_t = Menu_GetFocused();
        if !menu.is_null() {
            if key == K_ESCAPE as c_int && down != 0 && Menus_AnyFullScreenVisible() == 0 {
                Menus_CloseAll();
            } else {
                Menu_HandleKey(menu, key, down);
            }
        } else {
            trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
            trap_Key_ClearStates();
            trap_Cvar_Set(c!("cl_paused"), c!("0"));
        }
    }

    //if ((s > 0) && (s != menu_null_sound)) {
    //  trap_S_StartLocalSound( s, CHAN_LOCAL_SOUND );
    //}
}

/*
=================
UI_MouseEvent
=================
*/
pub unsafe extern "C" fn _UI_MouseEvent(dx: c_int, dy: c_int) {
    // update mouse screen position
    uiInfo.uiDC.cursorx = uiInfo.uiDC.cursorx.wrapping_add(dx);
    if uiInfo.uiDC.cursorx < 0 {
        uiInfo.uiDC.cursorx = 0;
    } else if uiInfo.uiDC.cursorx > SCREEN_WIDTH {
        uiInfo.uiDC.cursorx = SCREEN_WIDTH;
    }

    uiInfo.uiDC.cursory = uiInfo.uiDC.cursory.wrapping_add(dy);
    if uiInfo.uiDC.cursory < 0 {
        uiInfo.uiDC.cursory = 0;
    } else if uiInfo.uiDC.cursory > SCREEN_HEIGHT {
        uiInfo.uiDC.cursory = SCREEN_HEIGHT;
    }

    if Menu_Count() > 0 {
        //menuDef_t *menu = Menu_GetFocused();
        //Menu_HandleMouseMove(menu, uiInfo.uiDC.cursorx, uiInfo.uiDC.cursory);
        Display_MouseMove(null_mut(), uiInfo.uiDC.cursorx, uiInfo.uiDC.cursory);
    }
}

pub unsafe extern "C" fn UI_LoadNonIngame() {
    let mut menuSet: *const c_char = UI_Cvar_VariableString(c!("ui_menuFiles"));
    if menuSet.is_null() || *menuSet == 0 {
        menuSet = c!("ui/menus.txt");
    }
    UI_LoadMenus(menuSet, qfalse);
    uiInfo.inGameLoad = qfalse;
}

pub unsafe extern "C" fn _UI_SetActiveMenu(menu: uiMenuCommand_t) {
    let mut buf = [0 as c_char; 256];

    // this should be the ONLY way the menu system is brought up
    // enusure minumum menu data is cached
    if Menu_Count() > 0 {
        let mut v: vec3_t = [0.0; 3];
        v[2] = 0.0;
        v[1] = v[2];
        v[0] = v[1];
        let _ = v;
        match menu {
            UIMENU_NONE => {
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c!("cl_paused"), c!("0"));
                Menus_CloseAll();

                return;
            }
            UIMENU_MAIN => {
                //trap_Cvar_Set( "sv_killserver", "1" );
                trap_Key_SetCatcher(KEYCATCH_UI);
                //trap_S_StartLocalSound( trap_S_RegisterSound("sound/misc/menu_background.wav", qfalse) , CHAN_LOCAL_SOUND );
                //trap_S_StartBackgroundTrack("sound/misc/menu_background.wav", NULL);
                if uiInfo.inGameLoad != 0 {
                    UI_LoadNonIngame();
                }
                Menus_CloseAll();
                Menus_ActivateByName(c!("main"));
                trap_Cvar_VariableStringBuffer(c!("com_errorMessage"), buf.as_mut_ptr(), buf.len() as c_int);
                if strlen(buf.as_ptr()) != 0 {
                    if ui_singlePlayerActive.integer == 0 {
                        Menus_ActivateByName(c!("error_popmenu"));
                    } else {
                        trap_Cvar_Set(c!("com_errorMessage"), c!(""));
                    }
                }
                return;
            }
            UIMENU_TEAM => {
                trap_Key_SetCatcher(KEYCATCH_UI);
                Menus_ActivateByName(c!("team"));
                return;
            }
            UIMENU_NEED_CD => {
                // no cd check in TA
                //trap_Key_SetCatcher( KEYCATCH_UI );
                //Menus_ActivateByName("needcd");
                //UI_ConfirmMenu( "Insert the CD", NULL, NeedCDAction );
                return;
            }
            UIMENU_BAD_CD_KEY => {
                // no cd check in TA
                //trap_Key_SetCatcher( KEYCATCH_UI );
                //Menus_ActivateByName("badcd");
                //UI_ConfirmMenu( "Bad CD Key", NULL, NeedCDKeyAction );
                return;
            }
            UIMENU_POSTGAME => {
                //trap_Cvar_Set( "sv_killserver", "1" );
                trap_Key_SetCatcher(KEYCATCH_UI);
                if uiInfo.inGameLoad != 0 {
                    UI_LoadNonIngame();
                }
                Menus_CloseAll();
                Menus_ActivateByName(c!("endofgame"));
                //UI_ConfirmMenu( "Bad CD Key", NULL, NeedCDKeyAction );
                return;
            }
            UIMENU_INGAME => {
                trap_Cvar_Set(c!("cl_paused"), c!("1"));
                trap_Key_SetCatcher(KEYCATCH_UI);
                UI_BuildPlayerList();
                Menus_CloseAll();
                Menus_ActivateByName(c!("ingame"));
                return;
            }
            _ => {}
        }
    }
}

pub unsafe extern "C" fn _UI_IsFullscreen() -> qboolean {
    Menus_AnyFullScreenVisible()
}

#[used] // else LLVM shrinks it (it is only compared)
static mut lastConnState: connstate_t = 0;
static mut lastLoadingText: [c_char; MAX_INFO_VALUE as usize] = [0; MAX_INFO_VALUE as usize];

unsafe fn UI_ReadableSize(buf: *mut c_char, bufsize: c_int, value: c_int) {
    if value > 1024 * 1024 * 1024 {
        // gigs
        Com_sprintf(buf, bufsize, c!("%d"), value / (1024 * 1024 * 1024));
        Com_sprintf(
            buf.add(strlen(buf)),
            bufsize.wrapping_sub(strlen(buf) as c_int),
            c!(".%02d GB"),
            (value % (1024 * 1024 * 1024)).wrapping_mul(100) / (1024 * 1024 * 1024),
        );
    } else if value > 1024 * 1024 {
        // megs
        Com_sprintf(buf, bufsize, c!("%d"), value / (1024 * 1024));
        Com_sprintf(
            buf.add(strlen(buf)),
            bufsize.wrapping_sub(strlen(buf) as c_int),
            c!(".%02d MB"),
            (value % (1024 * 1024)).wrapping_mul(100) / (1024 * 1024),
        );
    } else if value > 1024 {
        // kilos
        Com_sprintf(buf, bufsize, c!("%d KB"), value / 1024);
    } else {
        // bytes
        Com_sprintf(buf, bufsize, c!("%d bytes"), value);
    }
}

// Assumes time is in msec
unsafe fn UI_PrintTime(buf: *mut c_char, bufsize: c_int, mut time: c_int) {
    time /= 1000; // change to seconds

    if time > 3600 {
        // in the hours range
        Com_sprintf(buf, bufsize, c!("%d hr %d min"), time / 3600, (time % 3600) / 60);
    } else if time > 60 {
        // mins
        Com_sprintf(buf, bufsize, c!("%d min %d sec"), time / 60, time % 60);
    } else {
        // secs
        Com_sprintf(buf, bufsize, c!("%d sec"), time);
    }
}

#[allow(unused_variables, unused_assignments)]
pub unsafe extern "C" fn Text_PaintCenter(x: f32, y: f32, scale: f32, color: *mut vec_t, text: *const c_char, adjust: f32) {
    let len: c_int = Text_Width(text, scale, 0);
    Text_Paint(x - (len / 2) as f32, y, scale, color, text, 0.0, 0, ITEM_TEXTSTYLE_SHADOWEDMORE);
}

pub unsafe extern "C" fn Text_PaintCenter_AutoWrapped(
    x: f32,
    mut y: f32,
    xmax: f32,
    ystep: f32,
    scale: f32,
    color: *mut vec_t,
    str: *const c_char,
    adjust: f32,
) {
    let mut width: c_int;
    let mut s1: *mut c_char;
    let mut s2: *mut c_char;
    let mut s3: *mut c_char;
    let mut c_bcp: c_char;
    let mut buf = [0 as c_char; 1024];

    if str.is_null() || *str == 0 {
        return;
    }

    Q_strncpyz(buf.as_mut_ptr(), str, buf.len() as c_int);
    s3 = buf.as_mut_ptr();
    s2 = s3;
    s1 = s2;

    loop {
        loop {
            s3 = s3.add(1);
            if !(*s3 != b' ' as c_char && *s3 != 0) {
                break;
            }
        }
        c_bcp = *s3;
        *s3 = 0;
        width = Text_Width(s1, scale, 0);
        *s3 = c_bcp;
        if width as f32 > xmax {
            if s1 == s2 {
                // fuck, don't have a clean cut, we'll overflow
                s2 = s3;
            }
            *s2 = 0;
            Text_PaintCenter(x, y, scale, color, s1, adjust);
            y += ystep;
            if c_bcp == 0 {
                // that was the last word
                // we could start a new loop, but that wouldn't be much use
                // even if the word is too long, we would overflow it (see above)
                // so just print it now if needed
                s2 = s2.add(1);
                if *s2 != 0 {
                    // if we are printing an overflowing line we have s2 == s3
                    Text_PaintCenter(x, y, scale, color, s2, adjust);
                }
                break;
            }
            s2 = s2.add(1);
            s1 = s2;
            s3 = s2;
        } else {
            s2 = s3;
            if c_bcp == 0 {
                // we reached the end
                Text_PaintCenter(x, y, scale, color, s1, adjust);
                break;
            }
        }
    }
}

unsafe fn UI_DisplayDownloadInfo(downloadName: *const c_char, centerPoint: f32, yStart: f32, scale: f32) {
    static mut dlText: [u8; 13] = *b"Downloading:\0";
    static mut etaText: [u8; 21] = *b"Estimated time left:\0";
    static mut xferText: [u8; 15] = *b"Transfer rate:\0";

    let downloadSize: c_int;
    let downloadCount: c_int;
    let downloadTime: c_int;
    let mut dlSizeBuf = [0 as c_char; 64];
    let mut totalSizeBuf = [0 as c_char; 64];
    let mut xferRateBuf = [0 as c_char; 64];
    let mut dlTimeBuf = [0 as c_char; 64];
    let xferRate: c_int;
    let leftWidth: c_int;
    let s: *const c_char;

    downloadSize = c_ftoi(trap_Cvar_VariableValue(c!("cl_downloadSize")));
    downloadCount = c_ftoi(trap_Cvar_VariableValue(c!("cl_downloadCount")));
    downloadTime = c_ftoi(trap_Cvar_VariableValue(c!("cl_downloadTime")));

    leftWidth = 320;

    UI_SetColor(colorWhite.as_ptr());
    Text_PaintCenter(centerPoint, yStart + 112.0, scale, colorWhite.as_mut_ptr(), dlText.as_ptr() as *const c_char, 0.0);
    Text_PaintCenter(centerPoint, yStart + 192.0, scale, colorWhite.as_mut_ptr(), etaText.as_ptr() as *const c_char, 0.0);
    Text_PaintCenter(centerPoint, yStart + 248.0, scale, colorWhite.as_mut_ptr(), xferText.as_ptr() as *const c_char, 0.0);

    if downloadSize > 0 {
        s = va(c!("%s (%d%%)"), downloadName, c_div(downloadCount.wrapping_mul(100), downloadSize));
    } else {
        s = downloadName;
    }

    Text_PaintCenter(centerPoint, yStart + 136.0, scale, colorWhite.as_mut_ptr(), s, 0.0);

    UI_ReadableSize(dlSizeBuf.as_mut_ptr(), dlSizeBuf.len() as c_int, downloadCount);
    UI_ReadableSize(totalSizeBuf.as_mut_ptr(), totalSizeBuf.len() as c_int, downloadSize);

    if downloadCount < 4096 || downloadTime == 0 {
        Text_PaintCenter(leftWidth as f32, yStart + 216.0, scale, colorWhite.as_mut_ptr(), c!("estimating"), 0.0);
        Text_PaintCenter(
            leftWidth as f32,
            yStart + 160.0,
            scale,
            colorWhite.as_mut_ptr(),
            va(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
            0.0,
        );
    } else {
        if uiInfo.uiDC.realTime.wrapping_sub(downloadTime) / 1000 != 0 {
            xferRate = c_div(downloadCount, uiInfo.uiDC.realTime.wrapping_sub(downloadTime) / 1000);
        } else {
            xferRate = 0;
        }
        UI_ReadableSize(xferRateBuf.as_mut_ptr(), xferRateBuf.len() as c_int, xferRate);

        // Extrapolate estimated completion time
        if downloadSize != 0 && xferRate != 0 {
            let n: c_int = c_div(downloadSize, xferRate); // estimated time for entire d/l in secs

            // We do it in K (/1024) because we'd overflow around 4MB
            UI_PrintTime(
                dlTimeBuf.as_mut_ptr(),
                dlTimeBuf.len() as c_int,
                n.wrapping_sub(c_div((downloadCount / 1024).wrapping_mul(n), downloadSize / 1024))
                    .wrapping_mul(1000),
            );

            Text_PaintCenter(leftWidth as f32, yStart + 216.0, scale, colorWhite.as_mut_ptr(), dlTimeBuf.as_ptr(), 0.0);
            Text_PaintCenter(
                leftWidth as f32,
                yStart + 160.0,
                scale,
                colorWhite.as_mut_ptr(),
                va(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
                0.0,
            );
        } else {
            Text_PaintCenter(leftWidth as f32, yStart + 216.0, scale, colorWhite.as_mut_ptr(), c!("estimating"), 0.0);
            if downloadSize != 0 {
                Text_PaintCenter(
                    leftWidth as f32,
                    yStart + 160.0,
                    scale,
                    colorWhite.as_mut_ptr(),
                    va(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
                    0.0,
                );
            } else {
                Text_PaintCenter(
                    leftWidth as f32,
                    yStart + 160.0,
                    scale,
                    colorWhite.as_mut_ptr(),
                    va(c!("(%s copied)"), dlSizeBuf.as_ptr()),
                    0.0,
                );
            }
        }

        if xferRate != 0 {
            Text_PaintCenter(
                leftWidth as f32,
                yStart + 272.0,
                scale,
                colorWhite.as_mut_ptr(),
                va(c!("%s/Sec"), xferRateBuf.as_ptr()),
                0.0,
            );
        }
    }
}

/*
========================
UI_DrawConnectScreen

This will also be overlaid on the cgame info screen during loading
to prevent it from blinking away too rapidly on local or lan games.
========================
*/
pub unsafe extern "C" fn UI_DrawConnectScreen(overlay: qboolean) {
    let s: *const c_char;
    let mut cstate: uiClientState_t = std::mem::zeroed();
    let mut info = [0 as c_char; MAX_INFO_VALUE as usize];
    let mut text = [0 as c_char; 256];
    let centerPoint: f32;
    let yStart: f32;
    let scale: f32;

    let menu: *mut menuDef_t = Menus_FindByName(c!("Connect"));

    if overlay == 0 && !menu.is_null() {
        Menu_Paint(menu, qtrue);
    }

    if overlay == 0 {
        centerPoint = 320.0;
        yStart = 130.0;
        scale = 0.5;
    } else {
        centerPoint = 320.0;
        yStart = 32.0;
        scale = 0.6;
        let _ = (centerPoint, yStart, scale);
        return;
    }

    // see what information we should display
    trap_GetClientState(&mut cstate);

    info[0] = 0;
    if trap_GetConfigString(CS_SERVERINFO as c_int, info.as_mut_ptr(), info.len() as c_int) != 0 {
        Text_PaintCenter(
            centerPoint,
            yStart,
            scale,
            colorWhite.as_mut_ptr(),
            va(c!("Loading %s"), Info_ValueForKey(info.as_ptr(), c!("mapname"))),
            0.0,
        );
    }

    if Q_stricmp(cstate.servername.as_ptr(), c!("localhost")) == 0 {
        Text_PaintCenter(
            centerPoint,
            yStart + 48.0,
            scale,
            colorWhite.as_mut_ptr(),
            va(c!("Starting up...")),
            ITEM_TEXTSTYLE_SHADOWEDMORE as f32,
        );
    } else {
        // (strcpy in the C, which overruns text with a long servername:
        // at most 255 characters here)
        let connecting: *const c_char = va(c!("Connecting to %s"), cstate.servername.as_ptr());
        if strlen(connecting) < text.len() {
            strcpy(text.as_mut_ptr(), connecting);
        } else {
            memcpy(text.as_mut_ptr() as *mut c_void, connecting as *const c_void, text.len() - 1);
            text[text.len() - 1] = 0;
        }
        Text_PaintCenter(
            centerPoint,
            yStart + 48.0,
            scale,
            colorWhite.as_mut_ptr(),
            text.as_ptr(),
            ITEM_TEXTSTYLE_SHADOWEDMORE as f32,
        );
    }

    // display global MOTD at bottom
    Text_PaintCenter(
        centerPoint,
        600.0,
        scale,
        colorWhite.as_mut_ptr(),
        Info_ValueForKey(cstate.updateInfoString.as_ptr(), c!("motd")),
        0.0,
    );
    // print any server info (server full, bad version, etc)
    // ordered comparisons of connstate_t as ints, as the port had them
    // (q3types' enum is unsigned)
    if (cstate.connState as c_int) < CA_CONNECTED as c_int {
        Text_PaintCenter_AutoWrapped(
            centerPoint,
            yStart + 176.0,
            630.0,
            20.0,
            scale,
            colorWhite.as_mut_ptr(),
            cstate.messageString.as_ptr(),
            0.0,
        );
    }

    if lastConnState as c_int > cstate.connState as c_int {
        lastLoadingText[0] = 0;
    }
    lastConnState = cstate.connState;

    match cstate.connState {
        CA_CONNECTING => {
            s = va(c!("Awaiting connection...%i"), cstate.connectPacketCount);
        }
        CA_CHALLENGING => {
            s = va(c!("Awaiting challenge...%i"), cstate.connectPacketCount);
        }
        CA_CONNECTED => {
            let mut downloadName = [0 as c_char; MAX_INFO_VALUE as usize];

            trap_Cvar_VariableStringBuffer(c!("cl_downloadName"), downloadName.as_mut_ptr(), downloadName.len() as c_int);
            if downloadName[0] != 0 {
                UI_DisplayDownloadInfo(downloadName.as_ptr(), centerPoint, yStart, scale);
                return;
            }
            s = c!("Awaiting gamestate...");
        }
        CA_LOADING => return,
        CA_PRIMED => return,
        _ => return,
    }

    if Q_stricmp(cstate.servername.as_ptr(), c!("localhost")) != 0 {
        Text_PaintCenter(centerPoint, yStart + 80.0, scale, colorWhite.as_mut_ptr(), s, 0.0);
    }

    // password required / connection rejected information goes here
}

/*
================
cvars
================
*/

#[repr(C)]
struct cvarTable_t {
    vmCvar: *mut vmCvar_t,
    cvarName: *mut c_char,
    defaultString: *mut c_char,
    cvarFlags: c_int,
}

#[no_mangle]
pub static mut ui_ffa_fraglimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_ffa_timelimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_tourney_fraglimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_tourney_timelimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_team_fraglimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_team_timelimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_team_friendly: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_ctf_capturelimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_ctf_timelimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_ctf_friendly: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_arenasFile: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_botsFile: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spScores1: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spScores2: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spScores3: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spScores4: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spScores5: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spAwards: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spVideos: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spSkill: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spSelection: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_browserMaster: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_browserGameType: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_browserSortKey: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_browserShowFull: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_browserShowEmpty: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_brassTime: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_drawCrosshair: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_drawCrosshairNames: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_marks: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server1: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server2: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server3: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server4: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server5: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server6: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server7: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server8: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server9: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server10: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server11: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server12: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server13: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server14: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server15: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server16: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_cdkeychecked: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_redteam: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_redteam1: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_redteam2: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_redteam3: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_redteam4: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_redteam5: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_blueteam: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_blueteam1: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_blueteam2: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_blueteam3: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_blueteam4: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_blueteam5: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_teamName: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_dedicated: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_gameType: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_netGameType: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_actualNetGameType: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_joinGameType: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_netSource: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_serverFilterType: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_opponentName: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_menuFiles: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_currentTier: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_currentMap: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_currentNetMap: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_mapIndex: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_currentOpponent: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_selectedPlayer: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_selectedPlayerName: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_lastServerRefresh_0: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_lastServerRefresh_1: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_lastServerRefresh_2: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_lastServerRefresh_3: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_singlePlayerActive: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreAccuracy: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreImpressives: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreExcellents: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreCaptures: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreDefends: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreAssists: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreGauntlets: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreScore: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scorePerfect: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreTeam: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreBase: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreTimeBonus: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreSkillBonus: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreShutoutBonus: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_scoreTime: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_captureLimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_fragLimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_smallFont: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_bigFont: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_findPlayer: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_Q3Model: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_hudFiles: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_recordSPDemo: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_realCaptureLimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_realWarmUp: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_serverStatusTimeOut: vmCvar_t = unsafe { std::mem::zeroed() };

/// `{ &cvar, "name", "default", flags }`
macro_rules! cv {
    ($v:ident, $name:literal, $def:literal, $flags:expr) => {
        cvarTable_t {
            vmCvar: addr_of_mut!($v),
            cvarName: c!($name) as *mut c_char,
            defaultString: c!($def) as *mut c_char,
            cvarFlags: $flags,
        }
    };
}

// bk001129 - made static to avoid aliasing
static mut cvarTable: [cvarTable_t; 110] = [
    cv!(ui_ffa_fraglimit, "ui_ffa_fraglimit", "20", CVAR_ARCHIVE),
    cv!(ui_ffa_timelimit, "ui_ffa_timelimit", "0", CVAR_ARCHIVE),
    cv!(ui_tourney_fraglimit, "ui_tourney_fraglimit", "0", CVAR_ARCHIVE),
    cv!(ui_tourney_timelimit, "ui_tourney_timelimit", "15", CVAR_ARCHIVE),
    cv!(ui_team_fraglimit, "ui_team_fraglimit", "0", CVAR_ARCHIVE),
    cv!(ui_team_timelimit, "ui_team_timelimit", "20", CVAR_ARCHIVE),
    cv!(ui_team_friendly, "ui_team_friendly", "1", CVAR_ARCHIVE),
    cv!(ui_ctf_capturelimit, "ui_ctf_capturelimit", "8", CVAR_ARCHIVE),
    cv!(ui_ctf_timelimit, "ui_ctf_timelimit", "30", CVAR_ARCHIVE),
    cv!(ui_ctf_friendly, "ui_ctf_friendly", "0", CVAR_ARCHIVE),
    cv!(ui_arenasFile, "g_arenasFile", "", CVAR_INIT | CVAR_ROM),
    cv!(ui_botsFile, "g_botsFile", "", CVAR_INIT | CVAR_ROM),
    cv!(ui_spScores1, "g_spScores1", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spScores2, "g_spScores2", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spScores3, "g_spScores3", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spScores4, "g_spScores4", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spScores5, "g_spScores5", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spAwards, "g_spAwards", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spVideos, "g_spVideos", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spSkill, "g_spSkill", "2", CVAR_ARCHIVE),
    cv!(ui_spSelection, "ui_spSelection", "", CVAR_ROM),
    cv!(ui_browserMaster, "ui_browserMaster", "0", CVAR_ARCHIVE),
    cv!(ui_browserGameType, "ui_browserGameType", "0", CVAR_ARCHIVE),
    cv!(ui_browserSortKey, "ui_browserSortKey", "4", CVAR_ARCHIVE),
    cv!(ui_browserShowFull, "ui_browserShowFull", "1", CVAR_ARCHIVE),
    cv!(ui_browserShowEmpty, "ui_browserShowEmpty", "1", CVAR_ARCHIVE),
    cv!(ui_brassTime, "cg_brassTime", "2500", CVAR_ARCHIVE),
    cv!(ui_drawCrosshair, "cg_drawCrosshair", "4", CVAR_ARCHIVE),
    cv!(ui_drawCrosshairNames, "cg_drawCrosshairNames", "1", CVAR_ARCHIVE),
    cv!(ui_marks, "cg_marks", "1", CVAR_ARCHIVE),
    cv!(ui_server1, "server1", "", CVAR_ARCHIVE),
    cv!(ui_server2, "server2", "", CVAR_ARCHIVE),
    cv!(ui_server3, "server3", "", CVAR_ARCHIVE),
    cv!(ui_server4, "server4", "", CVAR_ARCHIVE),
    cv!(ui_server5, "server5", "", CVAR_ARCHIVE),
    cv!(ui_server6, "server6", "", CVAR_ARCHIVE),
    cv!(ui_server7, "server7", "", CVAR_ARCHIVE),
    cv!(ui_server8, "server8", "", CVAR_ARCHIVE),
    cv!(ui_server9, "server9", "", CVAR_ARCHIVE),
    cv!(ui_server10, "server10", "", CVAR_ARCHIVE),
    cv!(ui_server11, "server11", "", CVAR_ARCHIVE),
    cv!(ui_server12, "server12", "", CVAR_ARCHIVE),
    cv!(ui_server13, "server13", "", CVAR_ARCHIVE),
    cv!(ui_server14, "server14", "", CVAR_ARCHIVE),
    cv!(ui_server15, "server15", "", CVAR_ARCHIVE),
    cv!(ui_server16, "server16", "", CVAR_ARCHIVE),
    cv!(ui_cdkeychecked, "ui_cdkeychecked", "0", CVAR_ROM),
    cv!(ui_new, "ui_new", "0", CVAR_TEMP),
    cv!(ui_debug, "ui_debug", "0", CVAR_TEMP),
    cv!(ui_initialized, "ui_initialized", "0", CVAR_TEMP),
    cv!(ui_teamName, "ui_teamName", "Pagans", CVAR_ARCHIVE),
    cv!(ui_opponentName, "ui_opponentName", "Stroggs", CVAR_ARCHIVE),
    cv!(ui_redteam, "ui_redteam", "Pagans", CVAR_ARCHIVE),
    cv!(ui_blueteam, "ui_blueteam", "Stroggs", CVAR_ARCHIVE),
    cv!(ui_dedicated, "ui_dedicated", "0", CVAR_ARCHIVE),
    cv!(ui_gameType, "ui_gametype", "3", CVAR_ARCHIVE),
    cv!(ui_joinGameType, "ui_joinGametype", "0", CVAR_ARCHIVE),
    cv!(ui_netGameType, "ui_netGametype", "3", CVAR_ARCHIVE),
    cv!(ui_actualNetGameType, "ui_actualNetGametype", "3", CVAR_ARCHIVE),
    cv!(ui_redteam1, "ui_redteam1", "0", CVAR_ARCHIVE),
    cv!(ui_redteam2, "ui_redteam2", "0", CVAR_ARCHIVE),
    cv!(ui_redteam3, "ui_redteam3", "0", CVAR_ARCHIVE),
    cv!(ui_redteam4, "ui_redteam4", "0", CVAR_ARCHIVE),
    cv!(ui_redteam5, "ui_redteam5", "0", CVAR_ARCHIVE),
    cv!(ui_blueteam1, "ui_blueteam1", "0", CVAR_ARCHIVE),
    cv!(ui_blueteam2, "ui_blueteam2", "0", CVAR_ARCHIVE),
    cv!(ui_blueteam3, "ui_blueteam3", "0", CVAR_ARCHIVE),
    cv!(ui_blueteam4, "ui_blueteam4", "0", CVAR_ARCHIVE),
    cv!(ui_blueteam5, "ui_blueteam5", "0", CVAR_ARCHIVE),
    cv!(ui_netSource, "ui_netSource", "0", CVAR_ARCHIVE),
    cv!(ui_menuFiles, "ui_menuFiles", "ui/menus.txt", CVAR_ARCHIVE),
    cv!(ui_currentTier, "ui_currentTier", "0", CVAR_ARCHIVE),
    cv!(ui_currentMap, "ui_currentMap", "0", CVAR_ARCHIVE),
    cv!(ui_currentNetMap, "ui_currentNetMap", "0", CVAR_ARCHIVE),
    cv!(ui_mapIndex, "ui_mapIndex", "0", CVAR_ARCHIVE),
    cv!(ui_currentOpponent, "ui_currentOpponent", "0", CVAR_ARCHIVE),
    cv!(ui_selectedPlayer, "cg_selectedPlayer", "0", CVAR_ARCHIVE),
    cv!(ui_selectedPlayerName, "cg_selectedPlayerName", "", CVAR_ARCHIVE),
    cv!(ui_lastServerRefresh_0, "ui_lastServerRefresh_0", "", CVAR_ARCHIVE),
    cv!(ui_lastServerRefresh_1, "ui_lastServerRefresh_1", "", CVAR_ARCHIVE),
    cv!(ui_lastServerRefresh_2, "ui_lastServerRefresh_2", "", CVAR_ARCHIVE),
    cv!(ui_lastServerRefresh_3, "ui_lastServerRefresh_3", "", CVAR_ARCHIVE),
    cv!(ui_singlePlayerActive, "ui_singlePlayerActive", "0", 0),
    cv!(ui_scoreAccuracy, "ui_scoreAccuracy", "0", CVAR_ARCHIVE),
    cv!(ui_scoreImpressives, "ui_scoreImpressives", "0", CVAR_ARCHIVE),
    cv!(ui_scoreExcellents, "ui_scoreExcellents", "0", CVAR_ARCHIVE),
    cv!(ui_scoreCaptures, "ui_scoreCaptures", "0", CVAR_ARCHIVE),
    cv!(ui_scoreDefends, "ui_scoreDefends", "0", CVAR_ARCHIVE),
    cv!(ui_scoreAssists, "ui_scoreAssists", "0", CVAR_ARCHIVE),
    cv!(ui_scoreGauntlets, "ui_scoreGauntlets", "0", CVAR_ARCHIVE),
    cv!(ui_scoreScore, "ui_scoreScore", "0", CVAR_ARCHIVE),
    cv!(ui_scorePerfect, "ui_scorePerfect", "0", CVAR_ARCHIVE),
    cv!(ui_scoreTeam, "ui_scoreTeam", "0 to 0", CVAR_ARCHIVE),
    cv!(ui_scoreBase, "ui_scoreBase", "0", CVAR_ARCHIVE),
    cv!(ui_scoreTime, "ui_scoreTime", "00:00", CVAR_ARCHIVE),
    cv!(ui_scoreTimeBonus, "ui_scoreTimeBonus", "0", CVAR_ARCHIVE),
    cv!(ui_scoreSkillBonus, "ui_scoreSkillBonus", "0", CVAR_ARCHIVE),
    cv!(ui_scoreShutoutBonus, "ui_scoreShutoutBonus", "0", CVAR_ARCHIVE),
    cv!(ui_fragLimit, "ui_fragLimit", "10", 0),
    cv!(ui_captureLimit, "ui_captureLimit", "5", 0),
    cv!(ui_smallFont, "ui_smallFont", "0.25", CVAR_ARCHIVE),
    cv!(ui_bigFont, "ui_bigFont", "0.4", CVAR_ARCHIVE),
    cv!(ui_findPlayer, "ui_findPlayer", "Sarge", CVAR_ARCHIVE),
    cv!(ui_Q3Model, "ui_q3model", "0", CVAR_ARCHIVE),
    cv!(ui_hudFiles, "cg_hudFiles", "ui/hud.txt", CVAR_ARCHIVE),
    cv!(ui_recordSPDemo, "ui_recordSPDemo", "0", CVAR_ARCHIVE),
    cv!(ui_teamArenaFirstRun, "ui_teamArenaFirstRun", "0", CVAR_ARCHIVE),
    cv!(ui_realWarmUp, "g_warmup", "20", CVAR_ARCHIVE),
    cv!(ui_realCaptureLimit, "capturelimit", "8", CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART),
    cv!(ui_serverStatusTimeOut, "ui_serverStatusTimeOut", "7000", CVAR_ARCHIVE),
];

// bk001129 - made static to avoid aliasing
static mut cvarTableSize: c_int = (std::mem::size_of::<[cvarTable_t; 110]>() / std::mem::size_of::<cvarTable_t>()) as c_int;

/*
=================
UI_RegisterCvars
=================
*/
pub unsafe extern "C" fn UI_RegisterCvars() {
    let mut i: c_int = 0;
    let mut cv: *mut cvarTable_t = addr_of_mut!(cvarTable) as *mut cvarTable_t;
    while i < cvarTableSize {
        trap_Cvar_Register((*cv).vmCvar, (*cv).cvarName, (*cv).defaultString, (*cv).cvarFlags);
        i += 1;
        cv = cv.add(1);
    }
}

/*
=================
UI_UpdateCvars
=================
*/
pub unsafe extern "C" fn UI_UpdateCvars() {
    let mut i: c_int = 0;
    let mut cv: *mut cvarTable_t = addr_of_mut!(cvarTable) as *mut cvarTable_t;
    while i < cvarTableSize {
        trap_Cvar_Update((*cv).vmCvar);
        i += 1;
        cv = cv.add(1);
    }
}

/*
=================
ArenaServers_StopRefresh
=================
*/
unsafe fn UI_StopServerRefresh() {
    let count: c_int;

    if uiInfo.serverStatus.refreshActive == 0 {
        // not currently refreshing
        return;
    }
    uiInfo.serverStatus.refreshActive = qfalse;
    Com_Printf(
        c!("%d servers listed in browser with %d players.\n"),
        uiInfo.serverStatus.numDisplayServers,
        uiInfo.serverStatus.numPlayersOnServers,
    );
    count = trap_LAN_GetServerCount(ui_netSource.integer);
    if count.wrapping_sub(uiInfo.serverStatus.numDisplayServers) > 0 {
        Com_Printf(
            c!("%d servers not listed due to packet loss or pings higher than %d\n"),
            count.wrapping_sub(uiInfo.serverStatus.numDisplayServers),
            c_ftoi(trap_Cvar_VariableValue(c!("cl_maxPing"))),
        );
    }
}

// (ArenaServers_MaxPing: #ifndef MISSIONPACK, not compiled)

/*
=================
UI_DoServerRefresh
=================
*/
unsafe fn UI_DoServerRefresh() {
    let mut wait: qboolean = qfalse;

    if uiInfo.serverStatus.refreshActive == 0 {
        return;
    }
    if ui_netSource.integer != AS_FAVORITES {
        if ui_netSource.integer == AS_LOCAL {
            if trap_LAN_GetServerCount(ui_netSource.integer) == 0 {
                wait = qtrue;
            }
        } else {
            if trap_LAN_GetServerCount(ui_netSource.integer) < 0 {
                wait = qtrue;
            }
        }
    }

    if uiInfo.uiDC.realTime < uiInfo.serverStatus.refreshtime {
        if wait != 0 {
            return;
        }
    }

    // if still trying to retrieve pings
    if trap_LAN_UpdateVisiblePings(ui_netSource.integer) != 0 {
        uiInfo.serverStatus.refreshtime = uiInfo.uiDC.realTime.wrapping_add(1000);
    } else if wait == 0 {
        // get the last servers in the list
        UI_BuildServerDisplayList(2);
        // stop the refresh
        UI_StopServerRefresh();
    }
    //
    UI_BuildServerDisplayList(qfalse);
}

/*
=================
UI_StartServerRefresh
=================
*/
unsafe fn UI_StartServerRefresh(full: qboolean) {
    let i: c_int;
    let ptr: *mut c_char;

    let mut q: qtime_t = std::mem::zeroed();
    trap_RealTime(&mut q);
    trap_Cvar_Set(
        va(c!("ui_lastServerRefresh_%i"), ui_netSource.integer),
        va(
            c!("%s-%i, %i at %i:%i"),
            ixb!(MonthAbbrev, q.tm_mon),
            q.tm_mday,
            1900i32.wrapping_add(q.tm_year),
            q.tm_hour,
            q.tm_min,
        ),
    );

    if full == 0 {
        UI_UpdatePendingPings();
        return;
    }

    uiInfo.serverStatus.refreshActive = qtrue;
    uiInfo.serverStatus.nextDisplayRefresh = uiInfo.uiDC.realTime.wrapping_add(1000);
    // clear number of displayed servers
    uiInfo.serverStatus.numDisplayServers = 0;
    uiInfo.serverStatus.numPlayersOnServers = 0;
    // mark all servers as visible so we store ping updates for them
    trap_LAN_MarkServerVisible(ui_netSource.integer, -1, qtrue);
    // reset all the pings
    trap_LAN_ResetPings(ui_netSource.integer);
    //
    if ui_netSource.integer == AS_LOCAL {
        trap_Cmd_ExecuteText(EXEC_NOW as c_int, c!("localservers\n"));
        uiInfo.serverStatus.refreshtime = uiInfo.uiDC.realTime.wrapping_add(1000);
        return;
    }

    uiInfo.serverStatus.refreshtime = uiInfo.uiDC.realTime.wrapping_add(5000);
    if ui_netSource.integer == AS_GLOBAL || ui_netSource.integer == AS_MPLAYER {
        if ui_netSource.integer == AS_GLOBAL {
            i = 0;
        } else {
            i = 1;
        }

        ptr = UI_Cvar_VariableString(c!("debug_protocol"));
        if strlen(ptr) != 0 {
            trap_Cmd_ExecuteText(EXEC_NOW as c_int, va(c!("globalservers %d %s full empty\n"), i, ptr));
        } else {
            trap_Cmd_ExecuteText(
                EXEC_NOW as c_int,
                va(
                    c!("globalservers %d %d full empty\n"),
                    i,
                    c_ftoi(trap_Cvar_VariableValue(c!("protocol"))),
                ),
            );
        }
    }
}
