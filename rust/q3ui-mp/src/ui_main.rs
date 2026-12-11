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
//! "(null)"; handle 0; count 0) and a write is dropped.
//! - UI_DrawPlayerModel and UI_DrawOpponent strcpy cvar strings (up to 1023
//! chars from UI_Cvar_VariableString) into 64- and 256-byte buffers:
//! Q_strncpyz here, truncating.
//! - UI_Load passes lastName to Menus_ActivateByName uninitialised when no
//! menu has the focus (or it has no name): zeroed here, so "" is looked
//! up.
//! - UI_GetTeamColor is empty, so ui_shared's Script_SetTeamColor
//! ("setteamcolor") copies its uninitialised vec4_t into the item's
//! backColor: here it writes zeros.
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
//! says is replaced (Team_Parse, Alias_Parse and GameType_Parse replace
//! it once the entry has parsed; one that fails to parse is dropped, where
//! the C leaves it past the count or half over the last).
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
use q3shared::global::Global;
use std::ffi::CStr;

/*
=======================================================================

USER INTERFACE MAIN

=======================================================================
*/

// use this to get a demo build without an explicit demo build, i.e. to get the demo ui files to build
//#define PRE_RELEASE_TADEMO

/// The module's state: the C's uiInfo, its cvars, the file-scope statics
/// of ui_main.c, ui_atoms.c, ui_gameinfo.c and ui_players.c, and the
/// functions' statics.
pub struct UiState {
    pub uiInfo: uiInfo_t,
    pub cv: UiCvars,
    // _UI_Refresh's
    refreshIndex: c_int,
    previousTimes: [c_int; UI_FPS_FRAMES as usize],
    /// GetMenuBuffer's
    menuBuffer: [c_char; MAX_MENUFILE as usize],
    updateModel: qboolean,
    q3Model: qboolean,
    /// UI_DrawPlayerModel's
    playerModelInfo: playerInfo_t,
    updateOpponentModel: qboolean,
    /// UI_DrawOpponent's
    opponentInfo: playerInfo_t,
    /// UI_HeadCountByTeam's
    headCountInit: c_int,
    /// UI_BuildServerDisplayList's
    numinvisible: c_int,
    // UI_BuildFindPlayerList's
    findNumFound: c_int,
    findNumTimeOuts: c_int,
    // UI_FeederItemText's
    feederInfo: [c_char; MAX_STRING_CHARS as usize],
    feederHostname: [c_char; 1024],
    feederClientBuff: [c_char; 32],
    feederLastColumn: c_int,
    feederLastTime: c_int,
    /// UI_FeederSelection's
    selectionInfo: [c_char; MAX_STRING_CHARS as usize],
    lastConnState: connstate_t,
    lastLoadingText: [c_char; MAX_INFO_VALUE as usize],
    // ui_atoms.c: UI_Argv's and UI_Cvar_VariableString's buffers
    pub(crate) argvBuffer: [c_char; MAX_STRING_CHARS as usize],
    pub(crate) cvarBuffer: [c_char; MAX_STRING_CHARS as usize],
    // ui_gameinfo.c
    pub(crate) ui_numBots: c_int,
    pub(crate) ui_botInfos: [*mut c_char; MAX_BOTS as usize],
    pub(crate) ui_numArenas: c_int,
    pub(crate) ui_arenaInfos: [*mut c_char; MAX_ARENAS as usize],
    // ui_players.c
    pub(crate) dp_realtime: c_int,
    pub(crate) jumpHeight: f32,
    pub(crate) weaponChangeSound: sfxHandle_t,
}

impl UiState {
    const fn new() -> UiState {
        UiState {
            uiInfo: uiInfo_t::new(),
            // SAFETY: playerInfo_t is plain C data (numbers, arrays,
            // nullable pointers and Option<fn>): all zeros is the C's
            // initial value
            cv: UiCvars::new(),
            refreshIndex: 0,
            previousTimes: [0; UI_FPS_FRAMES as usize],
            menuBuffer: [0; MAX_MENUFILE as usize],
            updateModel: qtrue,
            q3Model: qfalse,
            playerModelInfo: unsafe { std::mem::zeroed() },
            updateOpponentModel: qtrue,
            opponentInfo: unsafe { std::mem::zeroed() },
            headCountInit: 0,
            numinvisible: 0,
            findNumFound: 0,
            findNumTimeOuts: 0,
            feederInfo: [0; MAX_STRING_CHARS as usize],
            feederHostname: [0; 1024],
            feederClientBuff: [0; 32],
            feederLastColumn: -1,
            feederLastTime: 0,
            selectionInfo: [0; MAX_STRING_CHARS as usize],
            lastConnState: 0,
            lastLoadingText: [0; MAX_INFO_VALUE as usize],
            argvBuffer: [0; MAX_STRING_CHARS as usize],
            cvarBuffer: [0; MAX_STRING_CHARS as usize],
            ui_numBots: 0,
            ui_botInfos: [null_mut(); MAX_BOTS as usize],
            ui_numArenas: 0,
            ui_arenaInfos: [null_mut(); MAX_ARENAS as usize],
            dp_realtime: 0,
            jumpHeight: 0.0,
            weaponChangeSound: 0,
        }
    }
}

static UI: Global<UiState> = Global::new(UiState::new());

/// The module's state. The engine's calls (vmMain) and ui_shared.c's
/// callbacks through the display context (uiInfo.uiDC) re-enter one
/// another at any depth (a menu script runs UI_RunMenuScript, which opens
/// menus, which run scripts ...), so the state is borrowed afresh at each
/// use and no borrow is held across a call (see q3shared::global).
#[inline(always)]
pub(crate) unsafe fn ui() -> &'static mut UiState {
    UI.get()
}

/// the C's MonthAbbrev
static MONTH_ABBREV: [&CStr; 12] =
    [c"Jan", c"Feb", c"Mar", c"Apr", c"May", c"Jun", c"Jul", c"Aug", c"Sep", c"Oct", c"Nov", c"Dec"];

/// the C's skillLevels
static SKILL_LEVELS: [&CStr; 5] = [c"I Can Win", c"Bring It On", c"Hurt Me Plenty", c"Hardcore", c"Nightmare"];

const numSkillLevels: c_int = 5;

/// the C's netSources
static NET_SOURCES: [&CStr; 4] = [c"Local", c"Mplayer", c"Internet", c"Favorites"];
const numNetSources: c_int = 4;

/// the C's serverFilters: (description, basedir)
static SERVER_FILTERS: [(&CStr, &CStr); 7] = [
    (c"All", c""),
    (c"Quake 3 Arena", c""),
    (c"Team Arena", c"missionpack"),
    (c"Rocket Arena", c"arena"),
    (c"Alliance", c"alliance20"),
    (c"Weapons Factory Arena", c"wfa"),
    (c"OSP", c"osp"),
];

/// the C's teamArenaGameTypes
static TEAM_ARENA_GAME_TYPES: [&CStr; 9] =
    [c"FFA", c"TOURNAMENT", c"SP", c"TEAM DM", c"CTF", c"1FCTF", c"OVERLOAD", c"HARVESTER", c"TEAMTOURNAMENT"];

const numTeamArenaGameTypes: c_int = 9;

const numServerFilters: c_int = 7;

/// the C's netnames (its NULL end is None)
static NETNAMES: [Option<&CStr>; 4] = [Some(c"???"), Some(c"UDP"), Some(c"IPX"), None];

// (quake3worldMessage is #ifndef MISSIONPACK: not in this module)

static GAMECODE_TO_UI: [c_int; 7] = [4, 2, 3, 0, 5, 1, 6];
static UI_TO_GAMECODE: [c_int; 7] = [4, 6, 2, 3, 1, 5, 7];

/// `a[i]` where the C indexes a constant table without a bound: None
/// outside it, where UI_At gives a zeroed entry.
fn table_at<T: Copy>(a: &[T], i: c_int) -> Option<T> {
    usize::try_from(i).ok().and_then(|i| a.get(i)).copied()
}

/// A string of a constant table by an unchecked index: NULL outside it.
fn str_at(a: &[&CStr], i: c_int) -> *const c_char {
    table_at(a, i).map_or(null(), CStr::as_ptr)
}

/*
================
vmMain

This is the only way control passes into the module.
This must be the very first function compiled into the .qvm file
================
*/

// the engine reaches it through the crate root (VM_Create's static modules)
#[allow(unused_variables)]
pub unsafe extern "C-unwind" fn vmMain(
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

pub unsafe extern "C-unwind" fn AssetCache() {
    let mut n: c_int;
    //if (Assets.textFont == NULL) {
    //}
    //Assets.background = trap_R_RegisterShaderNoMip( ASSET_BACKGROUND );
    //Com_Printf("Menu Size: %i bytes\n", sizeof(Menus));
    ui().uiInfo.uiDC.Assets.gradientBar =
        trap_R_RegisterShaderNoMip(cstr_ptr(ASSET_GRADIENTBAR.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.fxBasePic = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_BASE.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.fxPic[0] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_RED.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.fxPic[1] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_YELLOW.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.fxPic[2] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_GREEN.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.fxPic[3] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_TEAL.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.fxPic[4] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_BLUE.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.fxPic[5] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_CYAN.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.fxPic[6] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_FX_WHITE.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.scrollBar = trap_R_RegisterShaderNoMip(cstr_ptr(ASSET_SCROLLBAR.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.scrollBarArrowDown =
        trap_R_RegisterShaderNoMip(cstr_ptr(ASSET_SCROLLBAR_ARROWDOWN.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.scrollBarArrowUp =
        trap_R_RegisterShaderNoMip(cstr_ptr(ASSET_SCROLLBAR_ARROWUP.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.scrollBarArrowLeft =
        trap_R_RegisterShaderNoMip(cstr_ptr(ASSET_SCROLLBAR_ARROWLEFT.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.scrollBarArrowRight =
        trap_R_RegisterShaderNoMip(cstr_ptr(ASSET_SCROLLBAR_ARROWRIGHT.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.scrollBarThumb =
        trap_R_RegisterShaderNoMip(cstr_ptr(ASSET_SCROLL_THUMB.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.sliderBar =
        trap_R_RegisterShaderNoMip(cstr_ptr(ASSET_SLIDER_BAR.as_ptr() as *const c_char));
    ui().uiInfo.uiDC.Assets.sliderThumb =
        trap_R_RegisterShaderNoMip(cstr_ptr(ASSET_SLIDER_THUMB.as_ptr() as *const c_char));

    n = 0;
    while n < NUM_CROSSHAIRS {
        ui().uiInfo.uiDC.Assets.crosshairShader[n as usize] =
            trap_R_RegisterShaderNoMip(cstr_ptr(va!(c"gfx/2d/crosshair%c".as_ptr(), b'a' as c_int + n)));
        n += 1;
    }

    ui().uiInfo.newHighScoreSound = trap_S_RegisterSound(c"sound/feedback/voc_newhighscore.wav", false);
}

pub unsafe extern "C-unwind" fn _UI_DrawSides(mut x: f32, mut y: f32, mut w: f32, mut h: f32, mut size: f32) {
    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    size *= ui().uiInfo.uiDC.xscale;
    trap_R_DrawStretchPic(x, y, size, h, 0.0, 0.0, 0.0, 0.0, ui().uiInfo.uiDC.whiteShader);
    trap_R_DrawStretchPic(x + w - size, y, size, h, 0.0, 0.0, 0.0, 0.0, ui().uiInfo.uiDC.whiteShader);
}

pub unsafe extern "C-unwind" fn _UI_DrawTopBottom(mut x: f32, mut y: f32, mut w: f32, mut h: f32, mut size: f32) {
    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    size *= ui().uiInfo.uiDC.yscale;
    trap_R_DrawStretchPic(x, y, w, size, 0.0, 0.0, 0.0, 0.0, ui().uiInfo.uiDC.whiteShader);
    trap_R_DrawStretchPic(x, y + h - size, w, size, 0.0, 0.0, 0.0, 0.0, ui().uiInfo.uiDC.whiteShader);
}
/*
================
UI_DrawRect

Coordinates are 640*480 virtual values
=================
*/
pub unsafe extern "C-unwind" fn _UI_DrawRect(x: f32, y: f32, width: f32, height: f32, size: f32, color: *const f32) {
    trap_R_SetColor(v4(color));

    _UI_DrawTopBottom(x, y, width, height, size);
    _UI_DrawSides(x, y, width, height, size);

    trap_R_SetColor(None);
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

pub unsafe extern "C-unwind" fn Text_Width(text: *const c_char, scale: f32, limit: c_int) -> c_int {
    let mut count: c_int;
    let mut len: c_int;
    let mut out: f32;
    let mut glyph: *mut glyphInfo_t;
    let mut noGlyph: glyphInfo_t = std::mem::zeroed();
    let useScale: f32;
    let mut s: *const c_char = text;
    let mut font: *mut fontInfo_t = addr_of_mut!(ui().uiInfo.uiDC.Assets.textFont);
    if scale <= ui().cv.ui_smallFont.value {
        font = addr_of_mut!(ui().uiInfo.uiDC.Assets.smallFont);
    } else if scale >= ui().cv.ui_bigFont.value {
        font = addr_of_mut!(ui().uiInfo.uiDC.Assets.bigFont);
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

pub unsafe extern "C-unwind" fn Text_Height(text: *const c_char, scale: f32, limit: c_int) -> c_int {
    let mut len: c_int;
    let mut count: c_int;
    let mut max: f32;
    let mut glyph: *mut glyphInfo_t;
    let mut noGlyph: glyphInfo_t = std::mem::zeroed();
    let useScale: f32;
    let mut s: *const c_char = text; // bk001206 - unsigned
    let mut font: *mut fontInfo_t = addr_of_mut!(ui().uiInfo.uiDC.Assets.textFont);
    if scale <= ui().cv.ui_smallFont.value {
        font = addr_of_mut!(ui().uiInfo.uiDC.Assets.smallFont);
    } else if scale >= ui().cv.ui_bigFont.value {
        font = addr_of_mut!(ui().uiInfo.uiDC.Assets.bigFont);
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

pub unsafe extern "C-unwind" fn Text_PaintChar(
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

pub unsafe extern "C-unwind" fn Text_Paint(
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
    let mut font: *mut fontInfo_t = addr_of_mut!(ui().uiInfo.uiDC.Assets.textFont);
    if scale <= ui().cv.ui_smallFont.value {
        font = addr_of_mut!(ui().uiInfo.uiDC.Assets.smallFont);
    } else if scale >= ui().cv.ui_bigFont.value {
        font = addr_of_mut!(ui().uiInfo.uiDC.Assets.bigFont);
    }
    useScale = scale * (*font).glyphScale;
    if !text.is_null() {
        let mut s: *const c_char = text; // bk001206 - unsigned
        trap_R_SetColor(v4(color));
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
                trap_R_SetColor(Some(&newColor));
                s = s.add(2);
                continue;
            } else {
                let yadj: f32 = useScale * (*glyph).top as f32;
                if style == ITEM_TEXTSTYLE_SHADOWED || style == ITEM_TEXTSTYLE_SHADOWEDMORE {
                    let ofs: c_int = if style == ITEM_TEXTSTYLE_SHADOWED { 1 } else { 2 };
                    // colorBlack with newColor's alpha (the C set colorBlack[3], then reset it)
                    let mut black = colorBlack;
                    black[3] = newColor[3];
                    trap_R_SetColor(Some(&black));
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
                    trap_R_SetColor(Some(&newColor));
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
        trap_R_SetColor(None);
    }
}

pub unsafe extern "C-unwind" fn Text_PaintWithCursor(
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
    let mut font: *mut fontInfo_t = addr_of_mut!(ui().uiInfo.uiDC.Assets.textFont);
    if scale <= ui().cv.ui_smallFont.value {
        font = addr_of_mut!(ui().uiInfo.uiDC.Assets.smallFont);
    } else if scale >= ui().cv.ui_bigFont.value {
        font = addr_of_mut!(ui().uiInfo.uiDC.Assets.bigFont);
    }
    useScale = scale * (*font).glyphScale;
    if !text.is_null() {
        let mut s: *const c_char = text; // bk001206 - unsigned
        trap_R_SetColor(v4(color));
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
                trap_R_SetColor(Some(&newColor));
                s = s.add(2);
                continue;
            } else {
                yadj = useScale * (*glyph).top as f32;
                if style == ITEM_TEXTSTYLE_SHADOWED || style == ITEM_TEXTSTYLE_SHADOWEDMORE {
                    let ofs: c_int = if style == ITEM_TEXTSTYLE_SHADOWED { 1 } else { 2 };
                    // colorBlack with newColor's alpha (the C set colorBlack[3], then reset it)
                    let mut black = colorBlack;
                    black[3] = newColor[3];
                    trap_R_SetColor(Some(&black));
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
                    trap_R_SetColor(Some(&newColor));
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
                if count == cursorPos && ((ui().uiInfo.uiDC.realTime / BLINK_DIVISOR) & 1) == 0 {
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
        if cursorPos == len && ((ui().uiInfo.uiDC.realTime / BLINK_DIVISOR) & 1) == 0 {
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

        trap_R_SetColor(None);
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
        let mut font: *mut fontInfo_t = addr_of_mut!(ui().uiInfo.uiDC.Assets.textFont);
        if scale <= ui().cv.ui_smallFont.value {
            font = addr_of_mut!(ui().uiInfo.uiDC.Assets.smallFont);
        } else if scale > ui().cv.ui_bigFont.value {
            font = addr_of_mut!(ui().uiInfo.uiDC.Assets.bigFont);
        }
        useScale = scale * (*font).glyphScale;
        trap_R_SetColor(v4(color));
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
                trap_R_SetColor(Some(&newColor));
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
        trap_R_SetColor(None);
    }
}

pub unsafe extern "C-unwind" fn UI_ShowPostGame(newHigh: qboolean) {
    trap_Cvar_Set(c"cg_cameraOrbit", c"0");
    trap_Cvar_Set(c"cg_thirdPerson", c"0");
    trap_Cvar_Set(c"sv_killserver", c"1");
    ui().uiInfo.soundHighScore = newHigh;
    _UI_SetActiveMenu(UIMENU_POSTGAME);
}
/*
=================
_UI_Refresh
=================
*/

const UI_FPS_FRAMES: c_int = 4;
pub unsafe extern "C-unwind" fn _UI_Refresh(realtime: c_int) {
    //if ( !( trap_Key_GetCatcher() & KEYCATCH_UI ) ) {
    //	return;
    //}

    ui().uiInfo.uiDC.frameTime = realtime.wrapping_sub(ui().uiInfo.uiDC.realTime);
    ui().uiInfo.uiDC.realTime = realtime;

    let mut noneTime: c_int = 0;
    *UI_At(addr_of_mut!(ui().previousTimes), ui().refreshIndex % UI_FPS_FRAMES, &mut noneTime) =
        ui().uiInfo.uiDC.frameTime;
    ui().refreshIndex = ui().refreshIndex.wrapping_add(1);
    if ui().refreshIndex > UI_FPS_FRAMES {
        let mut i: c_int;
        let mut total: c_int;
        // average multiple frames together to smooth changes out a bit
        total = 0;
        i = 0;
        while i < UI_FPS_FRAMES {
            total = total.wrapping_add(ui().previousTimes[i as usize]);
            i += 1;
        }
        if total == 0 {
            total = 1;
        }
        ui().uiInfo.uiDC.FPS = c_div(1000 * UI_FPS_FRAMES, total) as f32;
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
            (ui().uiInfo.uiDC.cursorx - 16) as f32,
            (ui().uiInfo.uiDC.cursory - 16) as f32,
            32.0,
            32.0,
            ui().uiInfo.uiDC.Assets.cursor,
        );
    }

    // (the #ifndef NDEBUG debug block: the module is built with NDEBUG)
}

/*
=================
_UI_Shutdown
=================
*/
pub unsafe extern "C-unwind" fn _UI_Shutdown() {
    trap_LAN_SaveCachedServers();
}

pub unsafe extern "C-unwind" fn GetMenuBuffer(filename: *const c_char) -> *mut c_char {
    let len: c_int;
    let mut f: fileHandle_t = 0;

    len = trap_FS_FOpenFile(cstr_ptr(filename), Some(&mut f), FS_READ);
    if f == 0 {
        trap_Print(cstr_ptr(va!(c"^1menu file not found: %s, using default\n".as_ptr(), filename)));
        return null_mut();
    }
    if len >= MAX_MENUFILE {
        trap_Print(cstr_ptr(va!(
            c"^1menu file too large: %s is %i, max allowed is %i".as_ptr(),
            filename,
            len,
            MAX_MENUFILE
        )));
        trap_FS_FCloseFile(f);
        return null_mut();
    }

    trap_FS_Read(cbytes_mut(&mut ui().menuBuffer[..len as usize]), f);
    ui().menuBuffer[len as usize] = 0;
    trap_FS_FCloseFile(f);
    //COM_Compress(buf);
    ui().menuBuffer.as_mut_ptr()
}

pub unsafe extern "C-unwind" fn Asset_Parse(handle: c_int) -> qboolean {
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
            trap_R_RegisterFont(cstr_ptr(tempStr), pointSize, &mut ui().uiInfo.uiDC.Assets.textFont);
            ui().uiInfo.uiDC.Assets.fontRegistered = qtrue;
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"smallFont".as_ptr()) == 0 {
            let mut pointSize: c_int = 0;
            if PC_String_Parse(handle, &mut tempStr) == 0 || PC_Int_Parse(handle, &mut pointSize) == 0 {
                return qfalse;
            }
            trap_R_RegisterFont(cstr_ptr(tempStr), pointSize, &mut ui().uiInfo.uiDC.Assets.smallFont);
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"bigFont".as_ptr()) == 0 {
            let mut pointSize: c_int = 0;
            if PC_String_Parse(handle, &mut tempStr) == 0 || PC_Int_Parse(handle, &mut pointSize) == 0 {
                return qfalse;
            }
            trap_R_RegisterFont(cstr_ptr(tempStr), pointSize, &mut ui().uiInfo.uiDC.Assets.bigFont);
            continue;
        }

        // gradientbar
        if Q_stricmp(token.string.as_ptr(), c"gradientbar".as_ptr()) == 0 {
            if PC_String_Parse(handle, &mut tempStr) == 0 {
                return qfalse;
            }
            ui().uiInfo.uiDC.Assets.gradientBar = trap_R_RegisterShaderNoMip(cstr_ptr(tempStr));
            continue;
        }

        // enterMenuSound
        if Q_stricmp(token.string.as_ptr(), c"menuEnterSound".as_ptr()) == 0 {
            if PC_String_Parse(handle, &mut tempStr) == 0 {
                return qfalse;
            }
            ui().uiInfo.uiDC.Assets.menuEnterSound = trap_S_RegisterSound(cstr_ptr(tempStr), false);
            continue;
        }

        // exitMenuSound
        if Q_stricmp(token.string.as_ptr(), c"menuExitSound".as_ptr()) == 0 {
            if PC_String_Parse(handle, &mut tempStr) == 0 {
                return qfalse;
            }
            ui().uiInfo.uiDC.Assets.menuExitSound = trap_S_RegisterSound(cstr_ptr(tempStr), false);
            continue;
        }

        // itemFocusSound
        if Q_stricmp(token.string.as_ptr(), c"itemFocusSound".as_ptr()) == 0 {
            if PC_String_Parse(handle, &mut tempStr) == 0 {
                return qfalse;
            }
            ui().uiInfo.uiDC.Assets.itemFocusSound = trap_S_RegisterSound(cstr_ptr(tempStr), false);
            continue;
        }

        // menuBuzzSound
        if Q_stricmp(token.string.as_ptr(), c"menuBuzzSound".as_ptr()) == 0 {
            if PC_String_Parse(handle, &mut tempStr) == 0 {
                return qfalse;
            }
            ui().uiInfo.uiDC.Assets.menuBuzzSound = trap_S_RegisterSound(cstr_ptr(tempStr), false);
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"cursor".as_ptr()) == 0 {
            if PC_String_Parse(handle, addr_of_mut!(ui().uiInfo.uiDC.Assets.cursorStr)) == 0 {
                return qfalse;
            }
            ui().uiInfo.uiDC.Assets.cursor = trap_R_RegisterShaderNoMip(cstr_ptr(ui().uiInfo.uiDC.Assets.cursorStr));
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"fadeClamp".as_ptr()) == 0 {
            if PC_Float_Parse(handle, addr_of_mut!(ui().uiInfo.uiDC.Assets.fadeClamp)) == 0 {
                return qfalse;
            }
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"fadeCycle".as_ptr()) == 0 {
            if PC_Int_Parse(handle, addr_of_mut!(ui().uiInfo.uiDC.Assets.fadeCycle)) == 0 {
                return qfalse;
            }
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"fadeAmount".as_ptr()) == 0 {
            if PC_Float_Parse(handle, addr_of_mut!(ui().uiInfo.uiDC.Assets.fadeAmount)) == 0 {
                return qfalse;
            }
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"shadowX".as_ptr()) == 0 {
            if PC_Float_Parse(handle, addr_of_mut!(ui().uiInfo.uiDC.Assets.shadowX)) == 0 {
                return qfalse;
            }
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"shadowY".as_ptr()) == 0 {
            if PC_Float_Parse(handle, addr_of_mut!(ui().uiInfo.uiDC.Assets.shadowY)) == 0 {
                return qfalse;
            }
            continue;
        }

        if Q_stricmp(token.string.as_ptr(), c"shadowColor".as_ptr()) == 0 {
            if PC_Color_Parse(handle, addr_of_mut!(ui().uiInfo.uiDC.Assets.shadowColor)) == 0 {
                return qfalse;
            }
            ui().uiInfo.uiDC.Assets.shadowFadeClamp = ui().uiInfo.uiDC.Assets.shadowColor[3];
            continue;
        }
    }
}

pub unsafe extern "C-unwind" fn UI_Report() {
    String_Report();
    //Font_Report();
}

pub unsafe extern "C-unwind" fn UI_ParseMenu(menuFile: *const c_char) {
    let handle: c_int;
    let mut token: pc_token_t = std::mem::zeroed();

    com_printf!(c"Parsing menu file:%s\n".as_ptr(), menuFile);

    handle = trap_PC_LoadSource(cstr_ptr(menuFile));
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

pub unsafe extern "C-unwind" fn Load_Menu(handle: c_int) -> qboolean {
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

pub unsafe extern "C-unwind" fn UI_LoadMenus(menuFile: *const c_char, reset: qboolean) {
    let mut token: pc_token_t = std::mem::zeroed();
    let mut handle: c_int;
    let start: c_int;

    start = trap_Milliseconds();

    handle = trap_PC_LoadSource(cstr_ptr(menuFile));
    if handle == 0 {
        trap_Error(cstr_ptr(va!(c"^3menu file not found: %s, using default\n".as_ptr(), menuFile)));
        handle = trap_PC_LoadSource(c"ui/menus.txt");
        if handle == 0 {
            trap_Error(cstr_ptr(va!(
                c"^1default menu file not found: ui/menus.txt, unable to continue!\n".as_ptr(),
                menuFile
            )));
        }
    }

    ui().cv.ui_new.integer = 1;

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

    com_printf!(c"UI menu load time = %d milli seconds\n".as_ptr(), trap_Milliseconds().wrapping_sub(start));

    trap_PC_FreeSource(handle);
}

pub unsafe extern "C-unwind" fn UI_Load() {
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

/// the C's handicapValues (without its NULL end)
static HANDICAP_VALUES: [&CStr; 20] = [
    c"None", c"95", c"90", c"85", c"80", c"75", c"70", c"65", c"60", c"55", c"50", c"45", c"40", c"35", c"30", c"25",
    c"20", c"15", c"10", c"5",
];
// (numHandicaps is #ifndef MISSIONPACK: not in this module)

/// `&a[i]` where the C indexes without a bound: an index outside the array
/// (undefined in the C), or past the end of a list (an entry the C has not
/// filled, or one left from a longer list before), gives `scratch`,
/// zeroed, so a read sees an empty entry (NULL strings, 0 handles) and a
/// write is dropped (see the module doc).
#[inline]
unsafe fn UI_At<T>(a: *mut [T], i: c_int, scratch: *mut T) -> *mut T {
    if i >= 0 && (i as usize) < a.len() {
        (a as *mut T).add(i as usize)
    } else {
        std::ptr::write_bytes(scratch, 0, 1);
        scratch
    }
}

/// `list[i]` (a place) for an index the C does not check, through UI_At
/// with a scratch entry for the statement.
macro_rules! ixv {
    ($l:expr, $i:expr) => {
        (*UI_At(($l).as_mut_slice(), ($i) as c_int, &mut std::mem::zeroed()))
    };
}

unsafe fn UI_DrawHandicap(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let i: c_int;
    let h: c_int;

    h = c_ftoi(Com_Clamp(5.0, 100.0, trap_Cvar_VariableValue(c"handicap")));
    i = 20i32.wrapping_sub(h / 5);

    Text_Paint((*rect).x, (*rect).y, scale, color, str_at(&HANDICAP_VALUES, i), 0.0, 0, textStyle);
}

unsafe fn UI_DrawClanName(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    Text_Paint((*rect).x, (*rect).y, scale, color, UI_Cvar_VariableString(c"ui_teamName".as_ptr()), 0.0, 0, textStyle);
}

unsafe fn UI_SetCapFragLimits(uiVars: qboolean) {
    let mut cap: c_int = 5;
    let frag: c_int = 10;
    let mut gt: gameTypeInfo = std::mem::zeroed();
    if (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_gameType.integer, &mut gt)).gtEnum == GT_OBELISK {
        cap = 4;
    } else if (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_gameType.integer, &mut gt)).gtEnum
        == GT_HARVESTER
    {
        cap = 15;
    }
    if uiVars != 0 {
        trap_Cvar_Set(c"ui_captureLimit", cstr_ptr(va!(c"%d".as_ptr(), cap)));
        trap_Cvar_Set(c"ui_fragLimit", cstr_ptr(va!(c"%d".as_ptr(), frag)));
    } else {
        trap_Cvar_Set(c"capturelimit", cstr_ptr(va!(c"%d".as_ptr(), cap)));
        trap_Cvar_Set(c"fraglimit", cstr_ptr(va!(c"%d".as_ptr(), frag)));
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
        (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_gameType.integer, &mut gt)).gameType,
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawNetGameType(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut gt: gameTypeInfo = std::mem::zeroed();
    if ui().cv.ui_netGameType.integer < 0 || ui().cv.ui_netGameType.integer > (ui().uiInfo.gameTypes.len() as c_int) {
        trap_Cvar_Set(c"ui_netGameType", c"0");
        trap_Cvar_Set(c"ui_actualNetGameType", c"0");
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_netGameType.integer, &mut gt)).gameType,
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawJoinGameType(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut gt: gameTypeInfo = std::mem::zeroed();
    if ui().cv.ui_joinGameType.integer < 0
        || ui().cv.ui_joinGameType.integer > (ui().uiInfo.joinGameTypes.len() as c_int)
    {
        trap_Cvar_Set(c"ui_joinGameType", c"0");
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        (*UI_At(ui().uiInfo.joinGameTypes.as_mut_slice(), ui().cv.ui_joinGameType.integer, &mut gt)).gameType,
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_TeamIndexFromName(name: *const c_char) -> c_int {
    let mut i: c_int;

    if !name.is_null() && *name != 0 {
        i = 0;
        while i < (ui().uiInfo.teamList.len() as c_int) {
            if Q_stricmp(name, ui().uiInfo.teamList[i as usize].teamName) == 0 {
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
    if i >= 0 && i < (ui().uiInfo.teamList.len() as c_int) {
        let t: *mut teamInfo = addr_of_mut!(ui().uiInfo.teamList[i as usize]);
        trap_R_SetColor(v4(color));

        if (*t).teamIcon == -1 {
            (*t).teamIcon = trap_R_RegisterShaderNoMip(cstr_ptr((*t).imageName));
            (*t).teamIcon_Metal = trap_R_RegisterShaderNoMip(cstr_ptr(va!(c"%s_metal".as_ptr(), (*t).imageName)));
            (*t).teamIcon_Name = trap_R_RegisterShaderNoMip(cstr_ptr(va!(c"%s_name".as_ptr(), (*t).imageName)));
        }

        UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, (*t).teamIcon);
        trap_R_SetColor(None);
    }
}

unsafe fn UI_DrawClanCinematic(rect: *mut rectDef_t, _scale: f32, color: *mut vec_t) {
    let i: c_int;
    i = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    if i >= 0 && i < (ui().uiInfo.teamList.len() as c_int) {
        let t: *mut teamInfo = addr_of_mut!(ui().uiInfo.teamList[i as usize]);

        if (*t).cinematic >= -2 {
            if (*t).cinematic == -1 {
                (*t).cinematic = trap_CIN_PlayCinematic(
                    cstr_ptr(va!(c"%s.roq".as_ptr(), (*t).imageName)),
                    0,
                    0,
                    0,
                    0,
                    CIN_loop | CIN_silent,
                );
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
                trap_R_SetColor(v4(color));
                UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, (*t).teamIcon_Metal);
                trap_R_SetColor(None);
                (*t).cinematic = -2;
            }
        } else {
            trap_R_SetColor(v4(color));
            UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, (*t).teamIcon);
            trap_R_SetColor(None);
        }
    }
}

unsafe fn UI_DrawPreviewCinematic(rect: *mut rectDef_t, _scale: f32, _color: *mut vec_t) {
    let mut none: *const c_char = null();
    if ui().uiInfo.previewMovie > -2 {
        ui().uiInfo.previewMovie = trap_CIN_PlayCinematic(
            cstr_ptr(va!(
                c"%s.roq".as_ptr(),
                *UI_At(ui().uiInfo.movieList.as_mut_slice(), ui().uiInfo.movieIndex, &mut none)
            )),
            0,
            0,
            0,
            0,
            CIN_loop | CIN_silent,
        );
        if ui().uiInfo.previewMovie >= 0 {
            trap_CIN_RunCinematic(ui().uiInfo.previewMovie);
            trap_CIN_SetExtents(
                ui().uiInfo.previewMovie,
                c_ftoi((*rect).x),
                c_ftoi((*rect).y),
                c_ftoi((*rect).w),
                c_ftoi((*rect).h),
            );
            trap_CIN_DrawCinematic(ui().uiInfo.previewMovie);
        } else {
            ui().uiInfo.previewMovie = -2;
        }
    }
}

unsafe fn UI_DrawSkill(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut i: c_int;
    i = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill"));
    if i < 1 || i > numSkillLevels {
        i = 1;
    }
    Text_Paint((*rect).x, (*rect).y, scale, color, SKILL_LEVELS[(i - 1) as usize].as_ptr(), 0.0, 0, textStyle);
}

unsafe fn UI_DrawTeamName(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, blue: qboolean, textStyle: c_int) {
    let i: c_int;
    i = UI_TeamIndexFromName(UI_Cvar_VariableString(if blue != 0 {
        c"ui_blueTeam".as_ptr()
    } else {
        c"ui_redTeam".as_ptr()
    }));
    if i >= 0 && i < (ui().uiInfo.teamList.len() as c_int) {
        Text_Paint(
            (*rect).x,
            (*rect).y,
            scale,
            color,
            va!(
                c"%s: %s".as_ptr(),
                if blue != 0 { c"Blue".as_ptr() } else { c"Red".as_ptr() },
                ui().uiInfo.teamList[i as usize].teamName,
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
    let mut value: c_int = c_ftoi(trap_Cvar_VariableValue(cstr_ptr(va!(
        if blue != 0 { c"ui_blueteam%i".as_ptr() } else { c"ui_redteam%i".as_ptr() },
        num,
    ))));
    let text: *const c_char;
    if value <= 0 {
        text = c"Closed".as_ptr();
    } else if value == 1 {
        text = c"Human".as_ptr();
    } else {
        value -= 2;

        if ui().cv.ui_actualNetGameType.integer >= GT_TEAM {
            if value >= ui().uiInfo.characterCount {
                value = 0;
            }
            let mut ch: characterInfo = std::mem::zeroed();
            text = (*UI_At(addr_of_mut!(ui().uiInfo.characterList), value, &mut ch)).name;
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
    UI_DrawHandlePic((*rect).x, (*rect).y - 14.0, 128.0, 8.0, ui().uiInfo.uiDC.Assets.fxBasePic);
    UI_DrawHandlePic(
        (*rect).x + ui().uiInfo.effectsColor.wrapping_mul(16) as f32 + 8.0,
        (*rect).y - 16.0,
        16.0,
        12.0,
        *UI_At(addr_of_mut!(ui().uiInfo.uiDC.Assets.fxPic), ui().uiInfo.effectsColor, &mut none),
    );
}

unsafe fn UI_DrawMapPreview(rect: *mut rectDef_t, _scale: f32, _color: *mut vec_t, net: qboolean) {
    let mut map: c_int = if net != 0 { ui().cv.ui_currentNetMap.integer } else { ui().cv.ui_currentMap.integer };
    let mut none: mapInfo = std::mem::zeroed();
    if map < 0 || map > ui().uiInfo.mapCount {
        if net != 0 {
            ui().cv.ui_currentNetMap.integer = 0;
            trap_Cvar_Set(c"ui_currentNetMap", c"0");
        } else {
            ui().cv.ui_currentMap.integer = 0;
            trap_Cvar_Set(c"ui_currentMap", c"0");
        }
        map = 0;
    }
    let m: *mut mapInfo = UI_At(addr_of_mut!(ui().uiInfo.mapList), map, &mut none);

    if (*m).levelShot == -1 {
        (*m).levelShot = trap_R_RegisterShaderNoMip(cstr_ptr((*m).imageName));
    }

    if (*m).levelShot > 0 {
        UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, (*m).levelShot);
    } else {
        UI_DrawHandlePic(
            (*rect).x,
            (*rect).y,
            (*rect).w,
            (*rect).h,
            trap_R_RegisterShaderNoMip(c"menu/art/unknownmap"),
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
    if ui().cv.ui_currentMap.integer < 0 || ui().cv.ui_currentMap.integer > ui().uiInfo.mapCount {
        ui().cv.ui_currentMap.integer = 0;
        trap_Cvar_Set(c"ui_currentMap", c"0");
    }

    time = *UI_At(
        addr_of_mut!(
            (*UI_At(addr_of_mut!(ui().uiInfo.mapList), ui().cv.ui_currentMap.integer, &mut noneMap)).timeToBeat
        ),
        (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_gameType.integer, &mut noneGt)).gtEnum,
        &mut noneTime,
    );

    minutes = time / 60;
    seconds = time % 60;

    Text_Paint((*rect).x, (*rect).y, scale, color, va!(c"%02i:%02i".as_ptr(), minutes, seconds), 0.0, 0, textStyle);
}

unsafe fn UI_DrawMapCinematic(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, net: qboolean) {
    let mut map: c_int = if net != 0 { ui().cv.ui_currentNetMap.integer } else { ui().cv.ui_currentMap.integer };
    let mut none: mapInfo = std::mem::zeroed();
    if map < 0 || map > ui().uiInfo.mapCount {
        if net != 0 {
            ui().cv.ui_currentNetMap.integer = 0;
            trap_Cvar_Set(c"ui_currentNetMap", c"0");
        } else {
            ui().cv.ui_currentMap.integer = 0;
            trap_Cvar_Set(c"ui_currentMap", c"0");
        }
        map = 0;
    }
    let m: *mut mapInfo = UI_At(addr_of_mut!(ui().uiInfo.mapList), map, &mut none);

    if (*m).cinematic >= -1 {
        if (*m).cinematic == -1 {
            (*m).cinematic = trap_CIN_PlayCinematic(
                cstr_ptr(va!(c"%s.roq".as_ptr(), (*m).mapLoadName)),
                0,
                0,
                0,
                0,
                CIN_loop | CIN_silent,
            );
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

unsafe fn UI_DrawPlayerModel(rect: *mut rectDef_t) {
    // (strcpy in the C: Q_strncpyz here, see the module doc)
    let mut model: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut team: [c_char; 256] = [0; 256];
    let mut head: [c_char; 256] = [0; 256];
    let mut viewangles: vec3_t = [0.0; 3];
    let mut moveangles: vec3_t = [0.0; 3];

    if trap_Cvar_VariableValue(c"ui_Q3Model") != 0.0 {
        Q_strncpyz(model.as_mut_ptr(), UI_Cvar_VariableString(c"model".as_ptr()), model.len() as c_int);
        Q_strncpyz(head.as_mut_ptr(), UI_Cvar_VariableString(c"headmodel".as_ptr()), head.len() as c_int);
        if ui().q3Model == 0 {
            ui().q3Model = qtrue;
            ui().updateModel = qtrue;
        }
        team[0] = 0;
    } else {
        Q_strncpyz(team.as_mut_ptr(), UI_Cvar_VariableString(c"ui_teamName".as_ptr()), team.len() as c_int);
        Q_strncpyz(model.as_mut_ptr(), UI_Cvar_VariableString(c"team_model".as_ptr()), model.len() as c_int);
        Q_strncpyz(head.as_mut_ptr(), UI_Cvar_VariableString(c"team_headmodel".as_ptr()), head.len() as c_int);
        if ui().q3Model != 0 {
            ui().q3Model = qfalse;
            ui().updateModel = qtrue;
        }
    }
    if ui().updateModel != 0 {
        memset(addr_of_mut!(ui().playerModelInfo) as *mut c_void, 0, size_of::<playerInfo_t>());
        viewangles[YAW] = (180 - 10) as f32;
        viewangles[PITCH] = 0.0;
        viewangles[ROLL] = 0.0;
        VectorClear(moveangles.as_mut_ptr());
        UI_PlayerInfo_SetModel(addr_of_mut!(ui().playerModelInfo), model.as_ptr(), head.as_ptr(), team.as_mut_ptr());
        UI_PlayerInfo_SetInfo(
            addr_of_mut!(ui().playerModelInfo),
            LEGS_IDLE,
            TORSO_STAND,
            viewangles.as_mut_ptr(),
            vec3_origin.as_ptr().cast_mut(),
            WP_MACHINEGUN,
            qfalse,
        );
        //		UI_RegisterClientModelname( &info, model, head, team);
        ui().updateModel = qfalse;
    }

    UI_DrawPlayer(
        (*rect).x,
        (*rect).y,
        (*rect).w,
        (*rect).h,
        addr_of_mut!(ui().playerModelInfo),
        ui().uiInfo.uiDC.realTime / 2,
    );
}

unsafe fn UI_DrawNetSource(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    if ui().cv.ui_netSource.integer < 0 || ui().cv.ui_netSource.integer > numNetSources {
        ui().cv.ui_netSource.integer = 0;
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        va!(c"Source: %s".as_ptr(), str_at(&NET_SOURCES, ui().cv.ui_netSource.integer)),
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawNetMapPreview(rect: *mut rectDef_t, _scale: f32, _color: *mut vec_t) {
    if ui().uiInfo.serverStatus.currentServerPreview > 0 {
        UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, ui().uiInfo.serverStatus.currentServerPreview);
    } else {
        UI_DrawHandlePic(
            (*rect).x,
            (*rect).y,
            (*rect).w,
            (*rect).h,
            trap_R_RegisterShaderNoMip(c"menu/art/unknownmap"),
        );
    }
}

unsafe fn UI_DrawNetMapCinematic(rect: *mut rectDef_t, scale: f32, color: *mut vec_t) {
    if ui().cv.ui_currentNetMap.integer < 0 || ui().cv.ui_currentNetMap.integer > ui().uiInfo.mapCount {
        ui().cv.ui_currentNetMap.integer = 0;
        trap_Cvar_Set(c"ui_currentNetMap", c"0");
    }

    if ui().uiInfo.serverStatus.currentServerCinematic >= 0 {
        trap_CIN_RunCinematic(ui().uiInfo.serverStatus.currentServerCinematic);
        trap_CIN_SetExtents(
            ui().uiInfo.serverStatus.currentServerCinematic,
            c_ftoi((*rect).x),
            c_ftoi((*rect).y),
            c_ftoi((*rect).w),
            c_ftoi((*rect).h),
        );
        trap_CIN_DrawCinematic(ui().uiInfo.serverStatus.currentServerCinematic);
    } else {
        UI_DrawNetMapPreview(rect, scale, color);
    }
}

unsafe fn UI_DrawNetFilter(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    if ui().cv.ui_serverFilterType.integer < 0 || ui().cv.ui_serverFilterType.integer > numServerFilters {
        ui().cv.ui_serverFilterType.integer = 0;
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        va!(
            c"Filter: %s".as_ptr(),
            table_at(&SERVER_FILTERS, ui().cv.ui_serverFilterType.integer).map_or(null(), |f| f.0.as_ptr()),
        ),
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawTier(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut i: c_int;
    let mut none: tierInfo = std::mem::zeroed();
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier"));
    if i < 0 || i >= (ui().uiInfo.tierList.len() as c_int) {
        i = 0;
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        va!(c"Tier: %s".as_ptr(), (*UI_At(ui().uiInfo.tierList.as_mut_slice(), i, &mut none)).tierName),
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
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier"));
    if i < 0 || i >= (ui().uiInfo.tierList.len() as c_int) {
        i = 0;
    }
    let t: *mut tierInfo = UI_At(ui().uiInfo.tierList.as_mut_slice(), i, &mut none);

    if *UI_At(addr_of_mut!((*t).mapHandles), index, &mut noneHandle) == -1 {
        *UI_At(addr_of_mut!((*t).mapHandles), index, &mut noneHandle) = trap_R_RegisterShaderNoMip(cstr_ptr(va!(
            c"levelshots/%s".as_ptr(),
            *UI_At(addr_of_mut!((*t).maps), index, &mut noneMap),
        )));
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
    while i < ui().uiInfo.mapCount {
        if Q_stricmp(map, ui().uiInfo.mapList[i as usize].mapLoadName) == 0 {
            return ui().uiInfo.mapList[i as usize].mapName;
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
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier"));
    if i < 0 || i >= (ui().uiInfo.tierList.len() as c_int) {
        i = 0;
    }
    j = c_ftoi(trap_Cvar_VariableValue(c"ui_currentMap"));
    if j < 0 || j > MAPS_PER_TIER {
        j = 0;
    }

    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        UI_EnglishMapName(*UI_At(
            addr_of_mut!((*UI_At(ui().uiInfo.tierList.as_mut_slice(), i, &mut none)).maps),
            j,
            &mut noneMap,
        )),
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
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier"));
    if i < 0 || i >= (ui().uiInfo.tierList.len() as c_int) {
        i = 0;
    }
    j = c_ftoi(trap_Cvar_VariableValue(c"ui_currentMap"));
    if j < 0 || j > MAPS_PER_TIER {
        j = 0;
    }

    let gt: c_int =
        *UI_At(addr_of_mut!((*UI_At(ui().uiInfo.tierList.as_mut_slice(), i, &mut none)).gameTypes), j, &mut noneGt);
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), gt, &mut noneInfo)).gameType,
        0.0,
        0,
        textStyle,
    );
}

// (UI_OpponentLeaderName is #ifndef MISSIONPACK: not in this module)

unsafe fn UI_AIFromName(name: *const c_char) -> *const c_char {
    let mut j: c_int;
    j = 0;
    while j < (ui().uiInfo.aliasList.len() as c_int) {
        if Q_stricmp(ui().uiInfo.aliasList[j as usize].name, name) == 0 {
            return ui().uiInfo.aliasList[j as usize].ai;
        }
        j += 1;
    }
    c"James".as_ptr()
}

// (UI_AIIndex, UI_AIIndexFromName, UI_OpponentLeaderHead and
// UI_OpponentLeaderModel are #ifndef MISSIONPACK: not in this module)

unsafe fn UI_DrawOpponent(rect: *mut rectDef_t) {
    // (strcpy in the C: Q_strncpyz here, see the module doc)
    let mut model: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut headmodel: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut team: [c_char; 256] = [0; 256];
    let mut viewangles: vec3_t = [0.0; 3];
    let mut moveangles: vec3_t = [0.0; 3];

    if ui().updateOpponentModel != 0 {
        Q_strncpyz(model.as_mut_ptr(), UI_Cvar_VariableString(c"ui_opponentModel".as_ptr()), model.len() as c_int);
        Q_strncpyz(
            headmodel.as_mut_ptr(),
            UI_Cvar_VariableString(c"ui_opponentModel".as_ptr()),
            headmodel.len() as c_int,
        );
        team[0] = 0;

        memset(addr_of_mut!(ui().opponentInfo) as *mut c_void, 0, size_of::<playerInfo_t>());
        viewangles[YAW] = (180 - 10) as f32;
        viewangles[PITCH] = 0.0;
        viewangles[ROLL] = 0.0;
        VectorClear(moveangles.as_mut_ptr());
        UI_PlayerInfo_SetModel(
            addr_of_mut!(ui().opponentInfo),
            model.as_ptr(),
            headmodel.as_ptr(),
            c"".as_ptr() as *mut c_char,
        );
        UI_PlayerInfo_SetInfo(
            addr_of_mut!(ui().opponentInfo),
            LEGS_IDLE,
            TORSO_STAND,
            viewangles.as_mut_ptr(),
            vec3_origin.as_ptr().cast_mut(),
            WP_MACHINEGUN,
            qfalse,
        );
        UI_RegisterClientModelname(addr_of_mut!(ui().opponentInfo), model.as_ptr(), headmodel.as_ptr(), team.as_ptr());
        ui().updateOpponentModel = qfalse;
    }

    UI_DrawPlayer(
        (*rect).x,
        (*rect).y,
        (*rect).w,
        (*rect).h,
        addr_of_mut!(ui().opponentInfo),
        ui().uiInfo.uiDC.realTime / 2,
    );
}

unsafe fn UI_NextOpponent() {
    let mut i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));
    let j: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    let mut none: teamInfo = std::mem::zeroed();
    i += 1;
    if i >= (ui().uiInfo.teamList.len() as c_int) {
        i = 0;
    }
    if i == j {
        i += 1;
        if i >= (ui().uiInfo.teamList.len() as c_int) {
            i = 0;
        }
    }
    trap_Cvar_Set(c"ui_opponentName", cstr_ptr((*UI_At(ui().uiInfo.teamList.as_mut_slice(), i, &mut none)).teamName));
}

unsafe fn UI_PriorOpponent() {
    let mut i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));
    let j: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    let mut none: teamInfo = std::mem::zeroed();
    i -= 1;
    if i < 0 {
        i = (ui().uiInfo.teamList.len() as c_int) - 1;
    }
    if i == j {
        i -= 1;
        if i < 0 {
            i = (ui().uiInfo.teamList.len() as c_int) - 1;
        }
    }
    trap_Cvar_Set(c"ui_opponentName", cstr_ptr((*UI_At(ui().uiInfo.teamList.as_mut_slice(), i, &mut none)).teamName));
}

/// The team icons of UI_DrawPlayerLogo* / UI_DrawOpponentLogo*: the C
/// repeats this block in each of the six.
#[inline]
unsafe fn UI_RegisterTeamIcons(i: c_int) {
    if ixv!(ui().uiInfo.teamList, i).teamIcon == -1 {
        ixv!(ui().uiInfo.teamList, i).teamIcon =
            trap_R_RegisterShaderNoMip(cstr_ptr(ixv!(ui().uiInfo.teamList, i).imageName));
        ixv!(ui().uiInfo.teamList, i).teamIcon_Metal =
            trap_R_RegisterShaderNoMip(cstr_ptr(va!(c"%s_metal".as_ptr(), ixv!(ui().uiInfo.teamList, i).imageName)));
        ixv!(ui().uiInfo.teamList, i).teamIcon_Name =
            trap_R_RegisterShaderNoMip(cstr_ptr(va!(c"%s_name".as_ptr(), ixv!(ui().uiInfo.teamList, i).imageName)));
    }
}

unsafe fn UI_DrawPlayerLogo(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));

    UI_RegisterTeamIcons(i);

    trap_R_SetColor(v4(color));
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, ixv!(ui().uiInfo.teamList, i).teamIcon);
    trap_R_SetColor(None);
}

unsafe fn UI_DrawPlayerLogoMetal(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    UI_RegisterTeamIcons(i);

    trap_R_SetColor(v4(color));
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, ixv!(ui().uiInfo.teamList, i).teamIcon_Metal);
    trap_R_SetColor(None);
}

unsafe fn UI_DrawPlayerLogoName(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
    UI_RegisterTeamIcons(i);

    trap_R_SetColor(v4(color));
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, ixv!(ui().uiInfo.teamList, i).teamIcon_Name);
    trap_R_SetColor(None);
}

unsafe fn UI_DrawOpponentLogo(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));
    UI_RegisterTeamIcons(i);

    trap_R_SetColor(v4(color));
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, ixv!(ui().uiInfo.teamList, i).teamIcon);
    trap_R_SetColor(None);
}

unsafe fn UI_DrawOpponentLogoMetal(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));
    UI_RegisterTeamIcons(i);

    trap_R_SetColor(v4(color));
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, ixv!(ui().uiInfo.teamList, i).teamIcon_Metal);
    trap_R_SetColor(None);
}

unsafe fn UI_DrawOpponentLogoName(rect: *mut rectDef_t, color: *mut vec_t) {
    let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));
    UI_RegisterTeamIcons(i);

    trap_R_SetColor(v4(color));
    UI_DrawHandlePic((*rect).x, (*rect).y, (*rect).w, (*rect).h, ixv!(ui().uiInfo.teamList, i).teamIcon_Name);
    trap_R_SetColor(None);
}

unsafe fn UI_DrawAllMapsSelection(
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    textStyle: c_int,
    net: qboolean,
) {
    let map: c_int = if net != 0 { ui().cv.ui_currentNetMap.integer } else { ui().cv.ui_currentMap.integer };
    if map >= 0 && map < ui().uiInfo.mapCount {
        Text_Paint((*rect).x, (*rect).y, scale, color, ui().uiInfo.mapList[map as usize].mapName, 0.0, 0, textStyle);
    }
}

unsafe fn UI_DrawOpponentName(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        UI_Cvar_VariableString(c"ui_opponentName".as_ptr()),
        0.0,
        0,
        textStyle,
    );
}

unsafe extern "C-unwind" fn UI_OwnerDrawWidth(ownerDraw: c_int, scale: f32) -> c_int {
    let mut i: c_int;
    let h: c_int;
    let mut value: c_int;
    let text: *const c_char;
    let mut s: *const c_char = null();
    let mut noneGt: gameTypeInfo = std::mem::zeroed();
    let mut noneAlias: aliasInfo = std::mem::zeroed();

    match ownerDraw {
        UI_HANDICAP => {
            h = c_ftoi(Com_Clamp(5.0, 100.0, trap_Cvar_VariableValue(c"handicap")));
            i = 20i32.wrapping_sub(h / 5);
            s = str_at(&HANDICAP_VALUES, i);
        }
        UI_CLANNAME => {
            s = UI_Cvar_VariableString(c"ui_teamName".as_ptr());
        }
        UI_GAMETYPE => {
            s = (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_gameType.integer, &mut noneGt)).gameType;
        }
        UI_SKILL => {
            i = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill"));
            if i < 1 || i > numSkillLevels {
                i = 1;
            }
            s = SKILL_LEVELS[(i - 1) as usize].as_ptr();
        }
        UI_BLUETEAMNAME => {
            i = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_blueTeam".as_ptr()));
            if i >= 0 && i < (ui().uiInfo.teamList.len() as c_int) {
                s = va!(c"%s: %s".as_ptr(), c"Blue".as_ptr(), ui().uiInfo.teamList[i as usize].teamName);
            }
        }
        UI_REDTEAMNAME => {
            i = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_redTeam".as_ptr()));
            if i >= 0 && i < (ui().uiInfo.teamList.len() as c_int) {
                s = va!(c"%s: %s".as_ptr(), c"Red".as_ptr(), ui().uiInfo.teamList[i as usize].teamName);
            }
        }
        UI_BLUETEAM1 | UI_BLUETEAM2 | UI_BLUETEAM3 | UI_BLUETEAM4 | UI_BLUETEAM5 => {
            value =
                c_ftoi(trap_Cvar_VariableValue(cstr_ptr(va!(c"ui_blueteam%i".as_ptr(), ownerDraw - UI_BLUETEAM1 + 1))));
            if value <= 0 {
                text = c"Closed".as_ptr();
            } else if value == 1 {
                text = c"Human".as_ptr();
            } else {
                value -= 2;
                if value >= (ui().uiInfo.aliasList.len() as c_int) {
                    value = 0;
                }
                text = (*UI_At(ui().uiInfo.aliasList.as_mut_slice(), value, &mut noneAlias)).name;
            }
            s = va!(c"%i. %s".as_ptr(), ownerDraw - UI_BLUETEAM1 + 1, text);
        }
        UI_REDTEAM1 | UI_REDTEAM2 | UI_REDTEAM3 | UI_REDTEAM4 | UI_REDTEAM5 => {
            value =
                c_ftoi(trap_Cvar_VariableValue(cstr_ptr(va!(c"ui_redteam%i".as_ptr(), ownerDraw - UI_REDTEAM1 + 1))));
            if value <= 0 {
                text = c"Closed".as_ptr();
            } else if value == 1 {
                text = c"Human".as_ptr();
            } else {
                value -= 2;
                if value >= (ui().uiInfo.aliasList.len() as c_int) {
                    value = 0;
                }
                text = (*UI_At(ui().uiInfo.aliasList.as_mut_slice(), value, &mut noneAlias)).name;
            }
            s = va!(c"%i. %s".as_ptr(), ownerDraw - UI_REDTEAM1 + 1, text);
        }
        UI_NETSOURCE => {
            if ui().cv.ui_netSource.integer < 0
                || ui().cv.ui_netSource.integer > (ui().uiInfo.joinGameTypes.len() as c_int)
            {
                ui().cv.ui_netSource.integer = 0;
            }
            s = va!(c"Source: %s".as_ptr(), str_at(&NET_SOURCES, ui().cv.ui_netSource.integer));
        }
        UI_NETFILTER => {
            if ui().cv.ui_serverFilterType.integer < 0 || ui().cv.ui_serverFilterType.integer > numServerFilters {
                ui().cv.ui_serverFilterType.integer = 0;
            }
            s = va!(
                c"Filter: %s".as_ptr(),
                table_at(&SERVER_FILTERS, ui().cv.ui_serverFilterType.integer).map_or(null(), |f| f.0.as_ptr()),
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
            s = UI_Cvar_VariableString(va!(c"ui_lastServerRefresh_%i".as_ptr(), ui().cv.ui_netSource.integer));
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
    let mut value: c_int = ui().uiInfo.botIndex;
    let game: c_int = c_ftoi(trap_Cvar_VariableValue(c"g_gametype"));
    let mut text: *const c_char = c"".as_ptr();
    let mut none: characterInfo = std::mem::zeroed();
    if game >= GT_TEAM {
        if value >= ui().uiInfo.characterCount {
            value = 0;
        }
        text = (*UI_At(addr_of_mut!(ui().uiInfo.characterList), value, &mut none)).name;
    } else {
        if value >= UI_GetNumBots() {
            value = 0;
        }
        text = UI_GetBotNameByNumber(value);
    }
    Text_Paint((*rect).x, (*rect).y, scale, color, text, 0.0, 0, textStyle);
}

unsafe fn UI_DrawBotSkill(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    if ui().uiInfo.skillIndex >= 0 && ui().uiInfo.skillIndex < numSkillLevels {
        Text_Paint(
            (*rect).x,
            (*rect).y,
            scale,
            color,
            SKILL_LEVELS[ui().uiInfo.skillIndex as usize].as_ptr(),
            0.0,
            0,
            textStyle,
        );
    }
}

unsafe fn UI_DrawRedBlue(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        if ui().uiInfo.redBlue == 0 { c"Red".as_ptr() } else { c"Blue".as_ptr() },
        0.0,
        0,
        textStyle,
    );
}

unsafe fn UI_DrawCrosshair(rect: *mut rectDef_t, _scale: f32, color: *mut vec_t) {
    trap_R_SetColor(v4(color));
    if ui().uiInfo.currentCrosshair < 0 || ui().uiInfo.currentCrosshair >= NUM_CROSSHAIRS {
        ui().uiInfo.currentCrosshair = 0;
    }
    UI_DrawHandlePic(
        (*rect).x,
        (*rect).y - (*rect).h,
        (*rect).w,
        (*rect).h,
        ui().uiInfo.uiDC.Assets.crosshairShader[ui().uiInfo.currentCrosshair as usize],
    );
    trap_R_SetColor(None);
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
    trap_GetConfigString(CS_PLAYERS + cs.clientNum, &mut info[..MAX_INFO_STRING as usize]);
    ui().uiInfo.playerNumber = cs.clientNum;
    ui().uiInfo.teamLeader = atoi(Info_ValueForKey(info.as_ptr(), c"tl".as_ptr())) as qboolean;
    team = atoi(Info_ValueForKey(info.as_ptr(), c"t".as_ptr()));
    trap_GetConfigString(CS_SERVERINFO, &mut info);
    count = atoi(Info_ValueForKey(info.as_ptr(), c"sv_maxclients".as_ptr()));
    ui().uiInfo.playerCount = 0;
    ui().uiInfo.myTeamCount = 0;
    playerTeamNumber = 0;
    n = 0;
    while n < count {
        trap_GetConfigString(CS_PLAYERS + n, &mut info[..MAX_INFO_STRING as usize]);

        if info[0] != 0 {
            let name: *mut c_char =
                (*UI_At(addr_of_mut!(ui().uiInfo.playerNames), ui().uiInfo.playerCount, &mut noneName)).as_mut_ptr();
            Q_strncpyz(name, Info_ValueForKey(info.as_ptr(), c"n".as_ptr()), MAX_NAME_LENGTH as c_int);
            Q_CleanStr(name);
            ui().uiInfo.playerCount += 1;
            team2 = atoi(Info_ValueForKey(info.as_ptr(), c"t".as_ptr()));
            if team2 == team {
                let name: *mut c_char =
                    (*UI_At(addr_of_mut!(ui().uiInfo.teamNames), ui().uiInfo.myTeamCount, &mut noneName)).as_mut_ptr();
                Q_strncpyz(name, Info_ValueForKey(info.as_ptr(), c"n".as_ptr()), MAX_NAME_LENGTH as c_int);
                Q_CleanStr(name);
                *UI_At(addr_of_mut!(ui().uiInfo.teamClientNums), ui().uiInfo.myTeamCount, &mut noneNum) = n;
                if ui().uiInfo.playerNumber == n {
                    playerTeamNumber = ui().uiInfo.myTeamCount;
                }
                ui().uiInfo.myTeamCount += 1;
            }
        }
        n += 1;
    }

    if ui().uiInfo.teamLeader == 0 {
        trap_Cvar_Set(c"cg_selectedPlayer", cstr_ptr(va!(c"%d".as_ptr(), playerTeamNumber)));
    }

    n = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer"));
    if n < 0 || n > ui().uiInfo.myTeamCount {
        n = 0;
    }
    if n < ui().uiInfo.myTeamCount {
        trap_Cvar_Set(
            c"cg_selectedPlayerName",
            cstr_ptr((*UI_At(addr_of_mut!(ui().uiInfo.teamNames), n, &mut noneName)).as_ptr()),
        );
    }
}

unsafe fn UI_DrawSelectedPlayer(rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    if ui().uiInfo.uiDC.realTime > ui().uiInfo.playerRefresh {
        ui().uiInfo.playerRefresh = ui().uiInfo.uiDC.realTime.wrapping_add(3000);
        UI_BuildPlayerList();
    }
    Text_Paint(
        (*rect).x,
        (*rect).y,
        scale,
        color,
        if ui().uiInfo.teamLeader != 0 {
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
    if ui().uiInfo.serverStatus.refreshActive != 0 {
        let mut lowLight: vec4_t = [0.0; 4];
        let mut newColor: vec4_t = [0.0; 4];
        lowLight[0] = 0.8 * *color.add(0);
        lowLight[1] = 0.8 * *color.add(1);
        lowLight[2] = 0.8 * *color.add(2);
        lowLight[3] = 0.8 * *color.add(3);
        LerpColor(
            color,
            lowLight.as_mut_ptr(),
            newColor.as_mut_ptr(),
            0.5 + 0.5 * sin((ui().uiInfo.uiDC.realTime / PULSE_DIVISOR) as f32),
        );
        Text_Paint(
            (*rect).x,
            (*rect).y,
            scale,
            newColor.as_mut_ptr(),
            va!(
                c"Getting info for %d servers (ESC to cancel)".as_ptr(),
                trap_LAN_GetServerCount(ui().cv.ui_netSource.integer),
            ),
            0.0,
            0,
            textStyle,
        );
    } else {
        let mut buff: [c_char; 64] = [0; 64];
        Q_strncpyz(
            buff.as_mut_ptr(),
            UI_Cvar_VariableString(va!(c"ui_lastServerRefresh_%i".as_ptr(), ui().cv.ui_netSource.integer)),
            64,
        );
        Text_Paint(
            (*rect).x,
            (*rect).y,
            scale,
            color,
            va!(c"Refresh Time: %s".as_ptr(), buff.as_ptr()),
            0.0,
            0,
            textStyle,
        );
    }
}

unsafe fn UI_DrawServerMOTD(rect: *mut rectDef_t, scale: f32, color: *mut vec_t) {
    if ui().uiInfo.serverStatus.motdLen != 0 {
        let mut maxX: f32;

        if ui().uiInfo.serverStatus.motdWidth == -1 {
            ui().uiInfo.serverStatus.motdWidth = 0;
            ui().uiInfo.serverStatus.motdPaintX = c_ftoi((*rect).x + 1.0);
            ui().uiInfo.serverStatus.motdPaintX2 = -1;
        }

        if ui().uiInfo.serverStatus.motdOffset > ui().uiInfo.serverStatus.motdLen {
            ui().uiInfo.serverStatus.motdOffset = 0;
            ui().uiInfo.serverStatus.motdPaintX = c_ftoi((*rect).x + 1.0);
            ui().uiInfo.serverStatus.motdPaintX2 = -1;
        }

        if ui().uiInfo.uiDC.realTime > ui().uiInfo.serverStatus.motdTime {
            ui().uiInfo.serverStatus.motdTime = ui().uiInfo.uiDC.realTime.wrapping_add(10);
            if ui().uiInfo.serverStatus.motdPaintX as f32 <= (*rect).x + 2.0 {
                if ui().uiInfo.serverStatus.motdOffset < ui().uiInfo.serverStatus.motdLen {
                    ui().uiInfo.serverStatus.motdPaintX = ui().uiInfo.serverStatus.motdPaintX.wrapping_add(
                        Text_Width(
                            ui().uiInfo.serverStatus.motd.as_ptr().add(ui().uiInfo.serverStatus.motdOffset as usize),
                            scale,
                            1,
                        ) - 1,
                    );
                    ui().uiInfo.serverStatus.motdOffset += 1;
                } else {
                    ui().uiInfo.serverStatus.motdOffset = 0;
                    if ui().uiInfo.serverStatus.motdPaintX2 >= 0 {
                        ui().uiInfo.serverStatus.motdPaintX = ui().uiInfo.serverStatus.motdPaintX2;
                    } else {
                        ui().uiInfo.serverStatus.motdPaintX = c_ftoi((*rect).x + (*rect).w - 2.0);
                    }
                    ui().uiInfo.serverStatus.motdPaintX2 = -1;
                }
            } else {
                //serverStatus.motdPaintX--;
                ui().uiInfo.serverStatus.motdPaintX = ui().uiInfo.serverStatus.motdPaintX.wrapping_sub(2);
                if ui().uiInfo.serverStatus.motdPaintX2 >= 0 {
                    //serverStatus.motdPaintX2--;
                    ui().uiInfo.serverStatus.motdPaintX2 -= 2;
                }
            }
        }

        maxX = (*rect).x + (*rect).w - 2.0;
        Text_Paint_Limit(
            &mut maxX,
            ui().uiInfo.serverStatus.motdPaintX as f32,
            (*rect).y + (*rect).h - 3.0,
            scale,
            color,
            ui().uiInfo.serverStatus.motd.as_ptr().add(ui().uiInfo.serverStatus.motdOffset as usize),
            0.0,
            0,
        );
        if ui().uiInfo.serverStatus.motdPaintX2 >= 0 {
            let mut maxX2: f32 = (*rect).x + (*rect).w - 2.0;
            Text_Paint_Limit(
                &mut maxX2,
                ui().uiInfo.serverStatus.motdPaintX2 as f32,
                (*rect).y + (*rect).h - 3.0,
                scale,
                color,
                ui().uiInfo.serverStatus.motd.as_ptr(),
                0.0,
                ui().uiInfo.serverStatus.motdOffset,
            );
        }
        if ui().uiInfo.serverStatus.motdOffset != 0 && maxX > 0.0 {
            // if we have an offset ( we are skipping the first part of the string ) and we fit the string
            if ui().uiInfo.serverStatus.motdPaintX2 == -1 {
                ui().uiInfo.serverStatus.motdPaintX2 = c_ftoi((*rect).x + (*rect).w - 2.0);
            }
        } else {
            ui().uiInfo.serverStatus.motdPaintX2 = -1;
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
        va!(c"VENDOR: %s".as_ptr(), ui().uiInfo.uiDC.glconfig.vendor_string.as_ptr()),
        0.0,
        30,
        textStyle,
    );
    Text_Paint(
        (*rect).x + 2.0,
        (*rect).y + 15.0,
        scale,
        color,
        va!(
            c"VERSION: %s: %s".as_ptr(),
            ui().uiInfo.uiDC.glconfig.version_string.as_ptr(),
            ui().uiInfo.uiDC.glconfig.renderer_string.as_ptr(),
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
        va!(
            c"PIXELFORMAT: color(%d-bits) Z(%d-bits) stencil(%d-bits)".as_ptr(),
            ui().uiInfo.uiDC.glconfig.colorBits,
            ui().uiInfo.uiDC.glconfig.depthBits,
            ui().uiInfo.uiDC.glconfig.stencilBits,
        ),
        0.0,
        30,
        textStyle,
    );

    // build null terminated extension strings
    // TTimo: https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=399
    // in TA this was not directly crashing, but displaying a nasty broken shader right in the middle
    // brought down the string size to 1024, there's not much that can be shown on the screen anyway
    Q_strncpyz(buff.as_mut_ptr(), ui().uiInfo.uiDC.glconfig.extensions_string.as_ptr(), 1024);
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
unsafe extern "C-unwind" fn UI_OwnerDraw(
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

unsafe extern "C-unwind" fn UI_OwnerDrawVisible(mut flags: c_int) -> qboolean {
    let mut vis: qboolean = qtrue;
    let mut noneNum: c_int = 0;
    let mut noneGt: gameTypeInfo = std::mem::zeroed();

    while flags != 0 {
        if flags & UI_SHOW_FFA != 0 {
            if trap_Cvar_VariableValue(c"g_gametype") != GT_FFA as f32 {
                vis = qfalse;
            }
            flags &= !UI_SHOW_FFA;
        }

        if flags & UI_SHOW_NOTFFA != 0 {
            if trap_Cvar_VariableValue(c"g_gametype") == GT_FFA as f32 {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NOTFFA;
        }

        if flags & UI_SHOW_LEADER != 0 {
            // these need to show when this client can give orders to a player or a group
            if ui().uiInfo.teamLeader == 0 {
                vis = qfalse;
            } else {
                // if showing yourself
                if ui().cv.ui_selectedPlayer.integer < ui().uiInfo.myTeamCount
                    && *UI_At(addr_of_mut!(ui().uiInfo.teamClientNums), ui().cv.ui_selectedPlayer.integer, &mut noneNum)
                        == ui().uiInfo.playerNumber
                {
                    vis = qfalse;
                }
            }
            flags &= !UI_SHOW_LEADER;
        }
        if flags & UI_SHOW_NOTLEADER != 0 {
            // these need to show when this client is assigning their own status or they are NOT the leader
            if ui().uiInfo.teamLeader != 0 {
                // if not showing yourself
                if !(ui().cv.ui_selectedPlayer.integer < ui().uiInfo.myTeamCount
                    && *UI_At(
                        addr_of_mut!(ui().uiInfo.teamClientNums),
                        ui().cv.ui_selectedPlayer.integer,
                        &mut noneNum,
                    ) == ui().uiInfo.playerNumber)
                {
                    vis = qfalse;
                }
                // these need to show when this client can give orders to a player or a group
            }
            flags &= !UI_SHOW_NOTLEADER;
        }
        if flags & UI_SHOW_FAVORITESERVERS != 0 {
            // this assumes you only put this type of display flag on something showing in the proper context
            if ui().cv.ui_netSource.integer != AS_FAVORITES {
                vis = qfalse;
            }
            flags &= !UI_SHOW_FAVORITESERVERS;
        }
        if flags & UI_SHOW_NOTFAVORITESERVERS != 0 {
            // this assumes you only put this type of display flag on something showing in the proper context
            if ui().cv.ui_netSource.integer == AS_FAVORITES {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NOTFAVORITESERVERS;
        }
        if flags & UI_SHOW_ANYTEAMGAME != 0 {
            if (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_gameType.integer, &mut noneGt)).gtEnum
                <= GT_TEAM
            {
                vis = qfalse;
            }
            flags &= !UI_SHOW_ANYTEAMGAME;
        }
        if flags & UI_SHOW_ANYNONTEAMGAME != 0 {
            if (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_gameType.integer, &mut noneGt)).gtEnum > GT_TEAM
            {
                vis = qfalse;
            }
            flags &= !UI_SHOW_ANYNONTEAMGAME;
        }
        if flags & UI_SHOW_NETANYTEAMGAME != 0 {
            if (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_netGameType.integer, &mut noneGt)).gtEnum
                <= GT_TEAM
            {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NETANYTEAMGAME;
        }
        if flags & UI_SHOW_NETANYNONTEAMGAME != 0 {
            if (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_netGameType.integer, &mut noneGt)).gtEnum
                > GT_TEAM
            {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NETANYNONTEAMGAME;
        }
        if flags & UI_SHOW_NEWHIGHSCORE != 0 {
            if ui().uiInfo.newHighScoreTime < ui().uiInfo.uiDC.realTime {
                vis = qfalse;
            } else {
                if ui().uiInfo.soundHighScore != 0 {
                    if trap_Cvar_VariableValue(c"sv_killserver") == 0.0 {
                        // wait on server to go down before playing sound
                        trap_S_StartLocalSound(ui().uiInfo.newHighScoreSound, CHAN_ANNOUNCER as c_int);
                        ui().uiInfo.soundHighScore = qfalse;
                    }
                }
            }
            flags &= !UI_SHOW_NEWHIGHSCORE;
        }
        if flags & UI_SHOW_NEWBESTTIME != 0 {
            if ui().uiInfo.newBestTime < ui().uiInfo.uiDC.realTime {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NEWBESTTIME;
        }
        if flags & UI_SHOW_DEMOAVAILABLE != 0 {
            if ui().uiInfo.demoAvailable == 0 {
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
        h = c_ftoi(Com_Clamp(5.0, 100.0, trap_Cvar_VariableValue(c"handicap")));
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
        trap_Cvar_Set(c"handicap", cstr_ptr(va!(c"%i".as_ptr(), h)));
        return qtrue;
    }
    qfalse
}

unsafe fn UI_Effects_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui().uiInfo.effectsColor = ui().uiInfo.effectsColor.wrapping_sub(1);
        } else {
            ui().uiInfo.effectsColor = ui().uiInfo.effectsColor.wrapping_add(1);
        }

        if ui().uiInfo.effectsColor > 6 {
            ui().uiInfo.effectsColor = 0;
        } else if ui().uiInfo.effectsColor < 0 {
            ui().uiInfo.effectsColor = 6;
        }

        trap_Cvar_SetValue(c"color1", UI_TO_GAMECODE[ui().uiInfo.effectsColor as usize] as f32);
        return qtrue;
    }
    qfalse
}

unsafe fn UI_ClanName_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut i: c_int;
        let mut none: teamInfo = std::mem::zeroed();
        i = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
        if ixv!(ui().uiInfo.teamList, i).cinematic >= 0 {
            trap_CIN_StopCinematic(ixv!(ui().uiInfo.teamList, i).cinematic);
            ixv!(ui().uiInfo.teamList, i).cinematic = -1;
        }
        if key == K_MOUSE2 as c_int {
            i -= 1;
        } else {
            i += 1;
        }
        if i >= (ui().uiInfo.teamList.len() as c_int) {
            i = 0;
        } else if i < 0 {
            i = (ui().uiInfo.teamList.len() as c_int) - 1;
        }
        trap_Cvar_Set(c"ui_teamName", cstr_ptr((*UI_At(ui().uiInfo.teamList.as_mut_slice(), i, &mut none)).teamName));
        UI_HeadCountByTeam();
        UI_FeederSelection(FEEDER_HEADS as f32, 0);
        ui().updateModel = qtrue;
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
            ui().cv.ui_gameType.integer = ui().cv.ui_gameType.integer.wrapping_sub(1);
            if ui().cv.ui_gameType.integer == 2 {
                ui().cv.ui_gameType.integer = 1;
            } else if ui().cv.ui_gameType.integer < 2 {
                ui().cv.ui_gameType.integer = (ui().uiInfo.gameTypes.len() as c_int) - 1;
            }
        } else {
            ui().cv.ui_gameType.integer = ui().cv.ui_gameType.integer.wrapping_add(1);
            if ui().cv.ui_gameType.integer >= (ui().uiInfo.gameTypes.len() as c_int) {
                ui().cv.ui_gameType.integer = 1;
            } else if ui().cv.ui_gameType.integer == 2 {
                ui().cv.ui_gameType.integer = 3;
            }
        }

        if (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_gameType.integer, &mut noneGt)).gtEnum
            == GT_TOURNAMENT
        {
            trap_Cvar_Set(c"ui_Q3Model", c"1");
        } else {
            trap_Cvar_Set(c"ui_Q3Model", c"0");
        }

        trap_Cvar_Set(c"ui_gameType", cstr_ptr(va!(c"%d".as_ptr(), ui().cv.ui_gameType.integer)));
        UI_SetCapFragLimits(qtrue);
        UI_LoadBestScores(
            (*UI_At(addr_of_mut!(ui().uiInfo.mapList), ui().cv.ui_currentMap.integer, &mut noneMap)).mapLoadName,
            (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_gameType.integer, &mut noneGt)).gtEnum,
        );
        if resetMap != 0 && oldCount != UI_MapCountByGameType(qtrue) {
            trap_Cvar_Set(c"ui_currentMap", c"0");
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
            ui().cv.ui_netGameType.integer = ui().cv.ui_netGameType.integer.wrapping_sub(1);
        } else {
            ui().cv.ui_netGameType.integer = ui().cv.ui_netGameType.integer.wrapping_add(1);
        }

        if ui().cv.ui_netGameType.integer < 0 {
            ui().cv.ui_netGameType.integer = (ui().uiInfo.gameTypes.len() as c_int) - 1;
        } else if ui().cv.ui_netGameType.integer >= (ui().uiInfo.gameTypes.len() as c_int) {
            ui().cv.ui_netGameType.integer = 0;
        }

        trap_Cvar_Set(c"ui_netGameType", cstr_ptr(va!(c"%d".as_ptr(), ui().cv.ui_netGameType.integer)));
        trap_Cvar_Set(
            c"ui_actualnetGameType",
            cstr_ptr(va!(
                c"%d".as_ptr(),
                (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_netGameType.integer, &mut noneGt)).gtEnum
            )),
        );
        trap_Cvar_Set(c"ui_currentNetMap", c"0");
        UI_MapCountByGameType(qfalse);
        Menu_SetFeederSelection(null_mut(), FEEDER_ALLMAPS, 0, null());
        return qtrue;
    }
    qfalse
}

unsafe fn UI_JoinGameType_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui().cv.ui_joinGameType.integer = ui().cv.ui_joinGameType.integer.wrapping_sub(1);
        } else {
            ui().cv.ui_joinGameType.integer = ui().cv.ui_joinGameType.integer.wrapping_add(1);
        }

        if ui().cv.ui_joinGameType.integer < 0 {
            ui().cv.ui_joinGameType.integer = (ui().uiInfo.joinGameTypes.len() as c_int) - 1;
        } else if ui().cv.ui_joinGameType.integer >= (ui().uiInfo.joinGameTypes.len() as c_int) {
            ui().cv.ui_joinGameType.integer = 0;
        }

        trap_Cvar_Set(c"ui_joinGameType", cstr_ptr(va!(c"%d".as_ptr(), ui().cv.ui_joinGameType.integer)));
        UI_BuildServerDisplayList(qtrue);
        return qtrue;
    }
    qfalse
}

unsafe fn UI_Skill_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut i: c_int = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill"));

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

        trap_Cvar_Set(c"g_spSkill", cstr_ptr(va!(c"%i".as_ptr(), i)));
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

        if i >= (ui().uiInfo.teamList.len() as c_int) {
            i = 0;
        } else if i < 0 {
            i = (ui().uiInfo.teamList.len() as c_int) - 1;
        }

        trap_Cvar_Set(
            cstr_ptr(if blue != 0 { c"ui_blueTeam".as_ptr() } else { c"ui_redTeam".as_ptr() }),
            cstr_ptr((*UI_At(ui().uiInfo.teamList.as_mut_slice(), i, &mut none)).teamName),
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
        let cvar: *mut c_char = va!(if blue != 0 { c"ui_blueteam%i".as_ptr() } else { c"ui_redteam%i".as_ptr() }, num);
        let mut value: c_int = c_ftoi(trap_Cvar_VariableValue(cstr_ptr(cvar)));

        if key == K_MOUSE2 as c_int {
            value = value.wrapping_sub(1);
        } else {
            value = value.wrapping_add(1);
        }

        if ui().cv.ui_actualNetGameType.integer >= GT_TEAM {
            if value >= ui().uiInfo.characterCount + 2 {
                value = 0;
            } else if value < 0 {
                value = ui().uiInfo.characterCount + 2 - 1;
            }
        } else {
            if value >= UI_GetNumBots() + 2 {
                value = 0;
            } else if value < 0 {
                value = UI_GetNumBots() + 2 - 1;
            }
        }

        trap_Cvar_Set(cstr_ptr(cvar), cstr_ptr(va!(c"%i".as_ptr(), value)));
        return qtrue;
    }
    qfalse
}

unsafe fn UI_NetSource_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui().cv.ui_netSource.integer = ui().cv.ui_netSource.integer.wrapping_sub(1);
            if ui().cv.ui_netSource.integer == AS_MPLAYER {
                ui().cv.ui_netSource.integer -= 1;
            }
        } else {
            ui().cv.ui_netSource.integer = ui().cv.ui_netSource.integer.wrapping_add(1);
            if ui().cv.ui_netSource.integer == AS_MPLAYER {
                ui().cv.ui_netSource.integer += 1;
            }
        }

        if ui().cv.ui_netSource.integer >= numNetSources {
            ui().cv.ui_netSource.integer = 0;
        } else if ui().cv.ui_netSource.integer < 0 {
            ui().cv.ui_netSource.integer = numNetSources - 1;
        }

        UI_BuildServerDisplayList(qtrue);
        if ui().cv.ui_netSource.integer != AS_GLOBAL {
            UI_StartServerRefresh(qtrue);
        }
        trap_Cvar_Set(c"ui_netSource", cstr_ptr(va!(c"%d".as_ptr(), ui().cv.ui_netSource.integer)));
        return qtrue;
    }
    qfalse
}

unsafe fn UI_NetFilter_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui().cv.ui_serverFilterType.integer = ui().cv.ui_serverFilterType.integer.wrapping_sub(1);
        } else {
            ui().cv.ui_serverFilterType.integer = ui().cv.ui_serverFilterType.integer.wrapping_add(1);
        }

        if ui().cv.ui_serverFilterType.integer >= numServerFilters {
            ui().cv.ui_serverFilterType.integer = 0;
        } else if ui().cv.ui_serverFilterType.integer < 0 {
            ui().cv.ui_serverFilterType.integer = numServerFilters - 1;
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
        let game: c_int = c_ftoi(trap_Cvar_VariableValue(c"g_gametype"));
        let mut value: c_int = ui().uiInfo.botIndex;

        if key == K_MOUSE2 as c_int {
            value = value.wrapping_sub(1);
        } else {
            value = value.wrapping_add(1);
        }

        if game >= GT_TEAM {
            if value >= ui().uiInfo.characterCount + 2 {
                value = 0;
            } else if value < 0 {
                value = ui().uiInfo.characterCount + 2 - 1;
            }
        } else {
            if value >= UI_GetNumBots() + 2 {
                value = 0;
            } else if value < 0 {
                value = UI_GetNumBots() + 2 - 1;
            }
        }
        ui().uiInfo.botIndex = value;
        return qtrue;
    }
    qfalse
}

unsafe fn UI_BotSkill_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui().uiInfo.skillIndex = ui().uiInfo.skillIndex.wrapping_sub(1);
        } else {
            ui().uiInfo.skillIndex = ui().uiInfo.skillIndex.wrapping_add(1);
        }
        if ui().uiInfo.skillIndex >= numSkillLevels {
            ui().uiInfo.skillIndex = 0;
        } else if ui().uiInfo.skillIndex < 0 {
            ui().uiInfo.skillIndex = numSkillLevels - 1;
        }
        return qtrue;
    }
    qfalse
}

unsafe fn UI_RedBlue_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        ui().uiInfo.redBlue ^= 1;
        return qtrue;
    }
    qfalse
}

unsafe fn UI_Crosshair_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui().uiInfo.currentCrosshair = ui().uiInfo.currentCrosshair.wrapping_sub(1);
        } else {
            ui().uiInfo.currentCrosshair = ui().uiInfo.currentCrosshair.wrapping_add(1);
        }

        if ui().uiInfo.currentCrosshair >= NUM_CROSSHAIRS {
            ui().uiInfo.currentCrosshair = 0;
        } else if ui().uiInfo.currentCrosshair < 0 {
            ui().uiInfo.currentCrosshair = NUM_CROSSHAIRS - 1;
        }
        trap_Cvar_Set(c"cg_drawCrosshair", cstr_ptr(va!(c"%d".as_ptr(), ui().uiInfo.currentCrosshair)));
        return qtrue;
    }
    qfalse
}

unsafe fn UI_SelectedPlayer_HandleKey(_flags: c_int, _special: *mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut selected: c_int;
        let mut noneName: [c_char; 32] = [0; 32];

        UI_BuildPlayerList();
        if ui().uiInfo.teamLeader == 0 {
            return qfalse;
        }
        selected = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer"));

        if key == K_MOUSE2 as c_int {
            selected = selected.wrapping_sub(1);
        } else {
            selected = selected.wrapping_add(1);
        }

        if selected > ui().uiInfo.myTeamCount {
            selected = 0;
        } else if selected < 0 {
            selected = ui().uiInfo.myTeamCount;
        }

        if selected == ui().uiInfo.myTeamCount {
            trap_Cvar_Set(c"cg_selectedPlayerName", c"Everyone");
        } else {
            trap_Cvar_Set(
                c"cg_selectedPlayerName",
                cstr_ptr((*UI_At(addr_of_mut!(ui().uiInfo.teamNames), selected, &mut noneName)).as_ptr()),
            );
        }
        trap_Cvar_Set(c"cg_selectedPlayer", cstr_ptr(va!(c"%d".as_ptr(), selected)));
    }
    qfalse
}

unsafe extern "C-unwind" fn UI_OwnerDrawHandleKey(
    ownerDraw: c_int,
    flags: c_int,
    special: *mut f32,
    key: c_int,
) -> qboolean {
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

unsafe extern "C-unwind" fn UI_GetValue(_ownerDraw: c_int) -> f32 {
    0.0
}

extern "C-unwind" {
    // libc's (not in q3shared::libc)
    fn qsort(
        base: *mut c_void,
        nmemb: usize,
        size: usize,
        compar: Option<unsafe extern "C-unwind" fn(*const c_void, *const c_void) -> c_int>,
    );
}

/*
=================
UI_ServersQsortCompare
=================
*/
unsafe extern "C-unwind" fn UI_ServersQsortCompare(arg1: *const c_void, arg2: *const c_void) -> c_int {
    trap_LAN_CompareServers(
        ui().cv.ui_netSource.integer,
        ui().uiInfo.serverStatus.sortKey,
        ui().uiInfo.serverStatus.sortDir,
        *(arg1 as *const c_int),
        *(arg2 as *const c_int),
    )
}

/*
=================
UI_ServersSort
=================
*/
pub unsafe extern "C-unwind" fn UI_ServersSort(column: c_int, force: qboolean) {
    if force == 0 {
        if ui().uiInfo.serverStatus.sortKey == column {
            return;
        }
    }

    ui().uiInfo.serverStatus.sortKey = column;
    qsort(
        ui().uiInfo.serverStatus.displayServers.as_mut_ptr() as *mut c_void,
        ui().uiInfo.serverStatus.numDisplayServers as usize,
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

    ui().uiInfo.modList.clear();
    numdirs = trap_FS_GetFileList(c"$modlist", c"", &mut dirlist);
    dirptr = dirlist.as_mut_ptr();
    i = 0;
    while i < numdirs {
        dirlen = strlen(dirptr) as c_int + 1;
        descptr = dirptr.offset(dirlen as isize);
        let modName = String_Alloc(dirptr);
        let modDescr = String_Alloc(descptr);
        ui().uiInfo.modList.push(modInfo_t { modName, modDescr });
        dirptr = dirptr.offset(dirlen as isize + strlen(descptr) as isize + 1);
        if ui().uiInfo.modList.len() >= MAX_MODS as usize {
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

    count = trap_FS_GetFileList(c"", c"team", &mut teamList[..4096]);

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

    let mut count = trap_FS_GetFileList(c"video", c"roq", &mut movielist[..4096]);
    ui().uiInfo.movieList.clear();

    if count != 0 {
        if count > MAX_MOVIES {
            count = MAX_MOVIES;
        }
        moviename = movielist.as_mut_ptr();
        i = 0;
        while i < count {
            len = strlen(moviename) as c_int;
            // (a name shorter than 4: the C compares from before the name,
            // see the module doc)
            if len >= 4 && Q_stricmp(moviename.offset(len as isize - 4), c".roq".as_ptr()) == 0 {
                *moviename.offset(len as isize - 4) = 0;
            }
            Q_strupr(moviename);
            ui().uiInfo.movieList.push(String_Alloc(moviename));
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

    com_sprintf!(
        demoExt.as_mut_ptr(),
        demoExt.len() as c_int,
        c"dm_%d".as_ptr(),
        c_ftoi(trap_Cvar_VariableValue(c"protocol")),
    );

    let mut count = trap_FS_GetFileList(c"demos", cstr(&demoExt), &mut demolist[..4096]);
    ui().uiInfo.demoList.clear();

    com_sprintf!(
        demoExt.as_mut_ptr(),
        demoExt.len() as c_int,
        c".dm_%d".as_ptr(),
        c_ftoi(trap_Cvar_VariableValue(c"protocol")),
    );

    if count != 0 {
        if count > MAX_DEMOS {
            count = MAX_DEMOS;
        }
        demoname = demolist.as_mut_ptr();
        i = 0;
        while i < count {
            len = strlen(demoname) as c_int;
            let extLen: usize = strlen(demoExt.as_ptr());
            // (a name shorter than the extension: the C compares from before
            // the name, see the module doc)
            if len as usize >= extLen && Q_stricmp(demoname.add(len as usize - extLen), demoExt.as_ptr()) == 0 {
                *demoname.add(len as usize - strlen(demoExt.as_ptr())) = 0;
            }
            Q_strupr(demoname);
            ui().uiInfo.demoList.push(String_Alloc(demoname));
            demoname = demoname.offset(len as isize + 1);
            i += 1;
        }
    }
}

unsafe fn UI_SetNextMap(actual: c_int, index: c_int) -> qboolean {
    let mut i: c_int;
    i = actual + 1;
    while i < ui().uiInfo.mapCount {
        if ui().uiInfo.mapList[i as usize].active != 0 {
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
        let index: c_int = c_ftoi(trap_Cvar_VariableValue(c"ui_mapIndex"));
        UI_MapCountByGameType(qtrue);
        UI_SelectedMap(index, &mut actual);
        if UI_SetNextMap(actual, index) != 0 {
        } else {
            UI_GameType_HandleKey(0, null_mut(), K_MOUSE1 as c_int, qfalse);
            UI_MapCountByGameType(qtrue);
            Menu_SetFeederSelection(null_mut(), FEEDER_MAPS, 0, c"skirmish".as_ptr());
        }
    }

    g = (*UI_At(ui().uiInfo.gameTypes.as_mut_slice(), ui().cv.ui_gameType.integer, &mut noneGt)).gtEnum;
    trap_Cvar_SetValue(c"g_gametype", g as f32);
    trap_Cmd_ExecuteText(
        EXEC_APPEND as c_int,
        cstr_ptr(va!(
            c"wait ; wait ; map %s\n".as_ptr(),
            (*UI_At(addr_of_mut!(ui().uiInfo.mapList), ui().cv.ui_currentMap.integer, &mut noneMap)).mapLoadName,
        )),
    );
    skill = trap_Cvar_VariableValue(c"g_spSkill");
    trap_Cvar_Set(
        c"ui_scoreMap",
        cstr_ptr((*UI_At(addr_of_mut!(ui().uiInfo.mapList), ui().cv.ui_currentMap.integer, &mut noneMap)).mapName),
    );

    k = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_opponentName".as_ptr()));

    trap_Cvar_Set(c"ui_singlePlayerActive", c"1");

    // set up sp overrides, will be replaced on postgame
    temp = c_ftoi(trap_Cvar_VariableValue(c"capturelimit"));
    trap_Cvar_Set(c"ui_saveCaptureLimit", cstr_ptr(va!(c"%i".as_ptr(), temp)));
    temp = c_ftoi(trap_Cvar_VariableValue(c"fraglimit"));
    trap_Cvar_Set(c"ui_saveFragLimit", cstr_ptr(va!(c"%i".as_ptr(), temp)));

    UI_SetCapFragLimits(qfalse);

    temp = c_ftoi(trap_Cvar_VariableValue(c"cg_drawTimer"));
    trap_Cvar_Set(c"ui_drawTimer", cstr_ptr(va!(c"%i".as_ptr(), temp)));
    temp = c_ftoi(trap_Cvar_VariableValue(c"g_doWarmup"));
    trap_Cvar_Set(c"ui_doWarmup", cstr_ptr(va!(c"%i".as_ptr(), temp)));
    temp = c_ftoi(trap_Cvar_VariableValue(c"g_friendlyFire"));
    trap_Cvar_Set(c"ui_friendlyFire", cstr_ptr(va!(c"%i".as_ptr(), temp)));
    temp = c_ftoi(trap_Cvar_VariableValue(c"sv_maxClients"));
    trap_Cvar_Set(c"ui_maxClients", cstr_ptr(va!(c"%i".as_ptr(), temp)));
    temp = c_ftoi(trap_Cvar_VariableValue(c"g_warmup"));
    trap_Cvar_Set(c"ui_Warmup", cstr_ptr(va!(c"%i".as_ptr(), temp)));
    temp = c_ftoi(trap_Cvar_VariableValue(c"sv_pure"));
    trap_Cvar_Set(c"ui_pure", cstr_ptr(va!(c"%i".as_ptr(), temp)));

    trap_Cvar_Set(c"cg_cameraOrbit", c"0");
    trap_Cvar_Set(c"cg_thirdPerson", c"0");
    trap_Cvar_Set(c"cg_drawTimer", c"1");
    trap_Cvar_Set(c"g_doWarmup", c"1");
    trap_Cvar_Set(c"g_warmup", c"15");
    trap_Cvar_Set(c"sv_pure", c"0");
    trap_Cvar_Set(c"g_friendlyFire", c"0");
    trap_Cvar_Set(c"g_redTeam", cstr_ptr(UI_Cvar_VariableString(c"ui_teamName".as_ptr())));
    trap_Cvar_Set(c"g_blueTeam", cstr_ptr(UI_Cvar_VariableString(c"ui_opponentName".as_ptr())));

    if trap_Cvar_VariableValue(c"ui_recordSPDemo") != 0.0 {
        com_sprintf!(
            buff.as_mut_ptr(),
            MAX_STRING_CHARS as c_int,
            c"%s_%i".as_ptr(),
            (*UI_At(addr_of_mut!(ui().uiInfo.mapList), ui().cv.ui_currentMap.integer, &mut noneMap)).mapLoadName,
            g,
        );
        trap_Cvar_Set(c"ui_recordSPDemoName", cstr(&buff));
    }

    delay = 500;

    let map: *mut mapInfo = UI_At(addr_of_mut!(ui().uiInfo.mapList), ui().cv.ui_currentMap.integer, &mut noneMap);
    if g == GT_TOURNAMENT {
        trap_Cvar_Set(c"sv_maxClients", c"2");
        // ("wait ; addbot %s %f "", %i \n": the "" ends and restarts the literal)
        com_sprintf!(
            buff.as_mut_ptr(),
            buff.len() as c_int,
            c"wait ; addbot %s %f , %i \n".as_ptr(),
            (*map).opponentName,
            skill as f64,
            delay,
        );
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr(&buff));
    } else {
        temp = (*map).teamMembers.wrapping_mul(2);
        trap_Cvar_Set(c"sv_maxClients", cstr_ptr(va!(c"%d".as_ptr(), temp)));
        i = 0;
        while i < (*map).teamMembers {
            let member: *const c_char =
                *UI_At(addr_of_mut!(ixv!(ui().uiInfo.teamList, k).teamMembers), i, &mut noneMember);
            com_sprintf!(
                buff.as_mut_ptr(),
                buff.len() as c_int,
                c"addbot %s %f %s %i %s\n".as_ptr(),
                UI_AIFromName(member),
                skill as f64,
                if g == GT_FFA { c"".as_ptr() } else { c"Blue".as_ptr() },
                delay,
                member,
            );
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr(&buff));
            delay = delay.wrapping_add(500);
            i += 1;
        }
        k = UI_TeamIndexFromName(UI_Cvar_VariableString(c"ui_teamName".as_ptr()));
        i = 0;
        while i < (*map).teamMembers.wrapping_sub(1) {
            let member: *const c_char =
                *UI_At(addr_of_mut!(ixv!(ui().uiInfo.teamList, k).teamMembers), i, &mut noneMember);
            com_sprintf!(
                buff.as_mut_ptr(),
                buff.len() as c_int,
                c"addbot %s %f %s %i %s\n".as_ptr(),
                UI_AIFromName(member),
                skill as f64,
                if g == GT_FFA { c"".as_ptr() } else { c"Red".as_ptr() },
                delay,
                member,
            );
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr(&buff));
            delay = delay.wrapping_add(500);
            i += 1;
        }
    }
    if g >= GT_TEAM {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"wait 5; team Red\n");
    }
}

unsafe fn UI_Update(name: *const c_char) {
    let val: c_int = c_ftoi(trap_Cvar_VariableValue(cstr_ptr(name)));

    if Q_stricmp(name, c"ui_SetName".as_ptr()) == 0 {
        trap_Cvar_Set(c"name", cstr_ptr(UI_Cvar_VariableString(c"ui_Name".as_ptr())));
    } else if Q_stricmp(name, c"ui_setRate".as_ptr()) == 0 {
        let rate: f32 = trap_Cvar_VariableValue(c"rate");
        if rate >= 5000.0 {
            trap_Cvar_Set(c"cl_maxpackets", c"30");
            trap_Cvar_Set(c"cl_packetdup", c"1");
        } else if rate >= 4000.0 {
            trap_Cvar_Set(c"cl_maxpackets", c"15");
            trap_Cvar_Set(c"cl_packetdup", c"2"); // favor less prediction errors when there's packet loss
        } else {
            trap_Cvar_Set(c"cl_maxpackets", c"15");
            trap_Cvar_Set(c"cl_packetdup", c"1"); // favor lower bandwidth
        }
    } else if Q_stricmp(name, c"ui_GetName".as_ptr()) == 0 {
        trap_Cvar_Set(c"ui_Name", cstr_ptr(UI_Cvar_VariableString(c"name".as_ptr())));
    } else if Q_stricmp(name, c"r_colorbits".as_ptr()) == 0 {
        match val {
            0 => {
                trap_Cvar_SetValue(c"r_depthbits", 0.0);
                trap_Cvar_SetValue(c"r_stencilbits", 0.0);
            }
            16 => {
                trap_Cvar_SetValue(c"r_depthbits", 16.0);
                trap_Cvar_SetValue(c"r_stencilbits", 0.0);
            }
            32 => {
                trap_Cvar_SetValue(c"r_depthbits", 24.0);
            }
            _ => {}
        }
    } else if Q_stricmp(name, c"r_lodbias".as_ptr()) == 0 {
        match val {
            0 => {
                trap_Cvar_SetValue(c"r_subdivisions", 4.0);
            }
            1 => {
                trap_Cvar_SetValue(c"r_subdivisions", 12.0);
            }
            2 => {
                trap_Cvar_SetValue(c"r_subdivisions", 20.0);
            }
            _ => {}
        }
    } else if Q_stricmp(name, c"ui_glCustom".as_ptr()) == 0 {
        match val {
            0 => {
                // high quality
                trap_Cvar_SetValue(c"r_fullScreen", 1.0);
                trap_Cvar_SetValue(c"r_subdivisions", 4.0);
                trap_Cvar_SetValue(c"r_vertexlight", 0.0);
                trap_Cvar_SetValue(c"r_lodbias", 0.0);
                trap_Cvar_SetValue(c"r_colorbits", 32.0);
                trap_Cvar_SetValue(c"r_depthbits", 24.0);
                trap_Cvar_SetValue(c"r_picmip", 0.0);
                trap_Cvar_SetValue(c"r_mode", 4.0);
                trap_Cvar_SetValue(c"r_texturebits", 32.0);
                trap_Cvar_SetValue(c"r_fastSky", 0.0);
                trap_Cvar_SetValue(c"r_inGameVideo", 1.0);
                trap_Cvar_SetValue(c"cg_shadows", 1.0);
                trap_Cvar_SetValue(c"cg_brassTime", 2500.0);
                trap_Cvar_Set(c"r_texturemode", c"GL_LINEAR_MIPMAP_LINEAR");
            }
            1 => {
                // normal
                trap_Cvar_SetValue(c"r_fullScreen", 1.0);
                trap_Cvar_SetValue(c"r_subdivisions", 12.0);
                trap_Cvar_SetValue(c"r_vertexlight", 0.0);
                trap_Cvar_SetValue(c"r_lodbias", 0.0);
                trap_Cvar_SetValue(c"r_colorbits", 0.0);
                trap_Cvar_SetValue(c"r_depthbits", 24.0);
                trap_Cvar_SetValue(c"r_picmip", 1.0);
                trap_Cvar_SetValue(c"r_mode", 3.0);
                trap_Cvar_SetValue(c"r_texturebits", 0.0);
                trap_Cvar_SetValue(c"r_fastSky", 0.0);
                trap_Cvar_SetValue(c"r_inGameVideo", 1.0);
                trap_Cvar_SetValue(c"cg_brassTime", 2500.0);
                trap_Cvar_Set(c"r_texturemode", c"GL_LINEAR_MIPMAP_LINEAR");
                trap_Cvar_SetValue(c"cg_shadows", 0.0);
            }
            2 => {
                // fast
                trap_Cvar_SetValue(c"r_fullScreen", 1.0);
                trap_Cvar_SetValue(c"r_subdivisions", 8.0);
                trap_Cvar_SetValue(c"r_vertexlight", 0.0);
                trap_Cvar_SetValue(c"r_lodbias", 1.0);
                trap_Cvar_SetValue(c"r_colorbits", 0.0);
                trap_Cvar_SetValue(c"r_depthbits", 0.0);
                trap_Cvar_SetValue(c"r_picmip", 1.0);
                trap_Cvar_SetValue(c"r_mode", 3.0);
                trap_Cvar_SetValue(c"r_texturebits", 0.0);
                trap_Cvar_SetValue(c"cg_shadows", 0.0);
                trap_Cvar_SetValue(c"r_fastSky", 1.0);
                trap_Cvar_SetValue(c"r_inGameVideo", 0.0);
                trap_Cvar_SetValue(c"cg_brassTime", 0.0);
                trap_Cvar_Set(c"r_texturemode", c"GL_LINEAR_MIPMAP_NEAREST");
            }
            3 => {
                // fastest
                trap_Cvar_SetValue(c"r_fullScreen", 1.0);
                trap_Cvar_SetValue(c"r_subdivisions", 20.0);
                trap_Cvar_SetValue(c"r_vertexlight", 1.0);
                trap_Cvar_SetValue(c"r_lodbias", 2.0);
                trap_Cvar_SetValue(c"r_colorbits", 16.0);
                trap_Cvar_SetValue(c"r_depthbits", 16.0);
                trap_Cvar_SetValue(c"r_mode", 3.0);
                trap_Cvar_SetValue(c"r_picmip", 2.0);
                trap_Cvar_SetValue(c"r_texturebits", 16.0);
                trap_Cvar_SetValue(c"cg_shadows", 0.0);
                trap_Cvar_SetValue(c"cg_brassTime", 0.0);
                trap_Cvar_SetValue(c"r_fastSky", 1.0);
                trap_Cvar_SetValue(c"r_inGameVideo", 0.0);
                trap_Cvar_Set(c"r_texturemode", c"GL_LINEAR_MIPMAP_NEAREST");
            }
            _ => {}
        }
    } else if Q_stricmp(name, c"ui_mousePitch".as_ptr()) == 0 {
        if val == 0 {
            trap_Cvar_SetValue(c"m_pitch", 0.022f32);
        } else {
            trap_Cvar_SetValue(c"m_pitch", -0.022f32);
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

unsafe extern "C-unwind" fn UI_RunMenuScript(args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    let mut name2: *const c_char = null();
    let mut buff = [0 as c_char; 1024];

    if String_Parse(args, &mut name) != 0 {
        if Q_stricmp(name, c!("StartServer")) == 0 {
            let mut i: c_int;
            let mut clients: c_int;
            let oldclients: c_int;
            let skill: f32;
            trap_Cvar_Set(c"cg_thirdPerson", c"0");
            trap_Cvar_Set(c"cg_cameraOrbit", c"0");
            trap_Cvar_Set(c"ui_singlePlayerActive", c"0");
            trap_Cvar_SetValue(c"dedicated", Com_Clamp(0.0, 2.0, ui().cv.ui_dedicated.integer as f32));
            trap_Cvar_SetValue(
                c"g_gametype",
                Com_Clamp(0.0, 8.0, ixv!(ui().uiInfo.gameTypes, ui().cv.ui_netGameType.integer).gtEnum as f32),
            );
            trap_Cvar_Set(c"g_redTeam", cstr_ptr(UI_Cvar_VariableString(c!("ui_teamName"))));
            trap_Cvar_Set(c"g_blueTeam", cstr_ptr(UI_Cvar_VariableString(c!("ui_opponentName"))));
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                cstr_ptr(va!(
                    c!("wait ; wait ; map %s\n"),
                    ixb!(ui().uiInfo.mapList, ui().cv.ui_currentNetMap.integer).mapLoadName
                )),
            );
            skill = trap_Cvar_VariableValue(c"g_spSkill");
            // set max clients based on spots
            oldclients = c_ftoi(trap_Cvar_VariableValue(c"sv_maxClients"));
            clients = 0;
            i = 0;
            while i < PLAYERS_PER_TEAM {
                let mut bot: c_int = c_ftoi(trap_Cvar_VariableValue(cstr_ptr(va!(c!("ui_blueteam%i"), i + 1))));
                if bot >= 0 {
                    clients += 1;
                }
                bot = c_ftoi(trap_Cvar_VariableValue(cstr_ptr(va!(c!("ui_redteam%i"), i + 1))));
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

            trap_Cvar_Set(c"sv_maxClients", cstr_ptr(va!(c!("%d"), clients)));

            i = 0;
            while i < PLAYERS_PER_TEAM {
                let mut bot: c_int = c_ftoi(trap_Cvar_VariableValue(cstr_ptr(va!(c!("ui_blueteam%i"), i + 1))));
                if bot > 1 {
                    if ui().cv.ui_actualNetGameType.integer >= GT_TEAM {
                        com_sprintf!(
                            buff.as_mut_ptr(),
                            buff.len() as c_int,
                            c!("addbot %s %f %s\n"),
                            ixb!(ui().uiInfo.characterList, bot - 2).name,
                            skill as f64,
                            c!("Blue"),
                        );
                    } else {
                        com_sprintf!(
                            buff.as_mut_ptr(),
                            buff.len() as c_int,
                            c!("addbot %s %f \n"),
                            UI_GetBotNameByNumber(bot - 2),
                            skill as f64,
                        );
                    }
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr(&buff));
                }
                bot = c_ftoi(trap_Cvar_VariableValue(cstr_ptr(va!(c!("ui_redteam%i"), i + 1))));
                if bot > 1 {
                    if ui().cv.ui_actualNetGameType.integer >= GT_TEAM {
                        com_sprintf!(
                            buff.as_mut_ptr(),
                            buff.len() as c_int,
                            c!("addbot %s %f %s\n"),
                            ixb!(ui().uiInfo.characterList, bot - 2).name,
                            skill as f64,
                            c!("Red"),
                        );
                    } else {
                        com_sprintf!(
                            buff.as_mut_ptr(),
                            buff.len() as c_int,
                            c!("addbot %s %f \n"),
                            UI_GetBotNameByNumber(bot - 2),
                            skill as f64,
                        );
                    }
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr(&buff));
                }
                i += 1;
            }
        } else if Q_stricmp(name, c!("updateSPMenu")) == 0 {
            UI_SetCapFragLimits(qtrue);
            UI_MapCountByGameType(qtrue);
            ui().cv.ui_mapIndex.integer = UI_GetIndexFromSelection(ui().cv.ui_currentMap.integer);
            trap_Cvar_Set(c"ui_mapIndex", cstr_ptr(va!(c!("%d"), ui().cv.ui_mapIndex.integer)));
            Menu_SetFeederSelection(null_mut(), FEEDER_MAPS, ui().cv.ui_mapIndex.integer, c!("skirmish"));
            UI_GameType_HandleKey(0, null_mut(), K_MOUSE1 as c_int, qfalse);
            UI_GameType_HandleKey(0, null_mut(), K_MOUSE2 as c_int, qfalse);
        } else if Q_stricmp(name, c!("resetDefaults")) == 0 {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"exec default.cfg\n");
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"cvar_restart\n");
            Controls_SetDefaults();
            trap_Cvar_Set(c"com_introPlayed", c"1");
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"vid_restart\n");
        } else if Q_stricmp(name, c!("getCDKey")) == 0 {
            let mut out = [0 as c_char; 17];
            trap_GetCDKey(&mut buff[..17]);
            trap_Cvar_Set(c"cdkey1", c"");
            trap_Cvar_Set(c"cdkey2", c"");
            trap_Cvar_Set(c"cdkey3", c"");
            trap_Cvar_Set(c"cdkey4", c"");
            if strlen(buff.as_ptr()) == CDKEY_LEN as usize {
                Q_strncpyz(out.as_mut_ptr(), buff.as_ptr(), 5);
                trap_Cvar_Set(c"cdkey1", cstr(&out));
                Q_strncpyz(out.as_mut_ptr(), buff.as_ptr().add(4), 5);
                trap_Cvar_Set(c"cdkey2", cstr(&out));
                Q_strncpyz(out.as_mut_ptr(), buff.as_ptr().add(8), 5);
                trap_Cvar_Set(c"cdkey3", cstr(&out));
                Q_strncpyz(out.as_mut_ptr(), buff.as_ptr().add(12), 5);
                trap_Cvar_Set(c"cdkey4", cstr(&out));
            }
        } else if Q_stricmp(name, c!("verifyCDKey")) == 0 {
            buff[0] = 0;
            Q_strcat(buff.as_mut_ptr(), 1024, UI_Cvar_VariableString(c!("cdkey1")));
            Q_strcat(buff.as_mut_ptr(), 1024, UI_Cvar_VariableString(c!("cdkey2")));
            Q_strcat(buff.as_mut_ptr(), 1024, UI_Cvar_VariableString(c!("cdkey3")));
            Q_strcat(buff.as_mut_ptr(), 1024, UI_Cvar_VariableString(c!("cdkey4")));
            trap_Cvar_Set(c"cdkey", cstr(&buff));
            if trap_VerifyCDKey(cstr(&buff), Some(cstr_ptr(UI_Cvar_VariableString(c!("cdkeychecksum"))))) {
                trap_Cvar_Set(c"ui_cdkeyvalid", c"CD Key Appears to be valid.");
                trap_SetCDKey(cstr(&buff));
            } else {
                trap_Cvar_Set(c"ui_cdkeyvalid", c"CD Key does not appear to be valid.");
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
            trap_Cvar_Set(c"com_errorMessage", c"");
        } else if Q_stricmp(name, c!("loadGameInfo")) == 0 {
            // (#ifdef PRE_RELEASE_TADEMO: demogameinfo.txt)
            UI_ParseGameInfo(c!("gameinfo.txt"));
            UI_LoadBestScores(
                ixb!(ui().uiInfo.mapList, ui().cv.ui_currentMap.integer).mapLoadName,
                ixv!(ui().uiInfo.gameTypes, ui().cv.ui_gameType.integer).gtEnum,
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
            if ui().uiInfo.demoAvailable != 0 {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    cstr_ptr(va!(
                        c!("demo %s_%i\n"),
                        ixb!(ui().uiInfo.mapList, ui().cv.ui_currentMap.integer).mapLoadName,
                        ixv!(ui().uiInfo.gameTypes, ui().cv.ui_gameType.integer).gtEnum,
                    )),
                );
            }
        } else if Q_stricmp(name, c!("LoadDemos")) == 0 {
            UI_LoadDemos();
        } else if Q_stricmp(name, c!("LoadMovies")) == 0 {
            UI_LoadMovies();
        } else if Q_stricmp(name, c!("LoadMods")) == 0 {
            UI_LoadMods();
        } else if Q_stricmp(name, c!("playMovie")) == 0 {
            if ui().uiInfo.previewMovie >= 0 {
                trap_CIN_StopCinematic(ui().uiInfo.previewMovie);
            }
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                cstr_ptr(va!(c!("cinematic %s.roq 2\n"), ixv!(ui().uiInfo.movieList, ui().uiInfo.movieIndex))),
            );
        } else if Q_stricmp(name, c!("RunMod")) == 0 {
            trap_Cvar_Set(c"fs_game", cstr_ptr(ixv!(ui().uiInfo.modList, ui().uiInfo.modIndex).modName));
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"vid_restart;");
        } else if Q_stricmp(name, c!("RunDemo")) == 0 {
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                cstr_ptr(va!(c!("demo %s\n"), ixv!(ui().uiInfo.demoList, ui().uiInfo.demoIndex))),
            );
        } else if Q_stricmp(name, c!("Quake3")) == 0 {
            trap_Cvar_Set(c"fs_game", c"");
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"vid_restart;");
        } else if Q_stricmp(name, c!("closeJoin")) == 0 {
            if ui().uiInfo.serverStatus.refreshActive != 0 {
                UI_StopServerRefresh();
                ui().uiInfo.serverStatus.nextDisplayRefresh = 0;
                ui().uiInfo.nextServerStatusRefresh = 0;
                ui().uiInfo.nextFindPlayerRefresh = 0;
                UI_BuildServerDisplayList(qtrue);
            } else {
                Menus_CloseByName(c!("joinserver"));
                Menus_OpenByName(c!("main"));
            }
        } else if Q_stricmp(name, c!("StopRefresh")) == 0 {
            UI_StopServerRefresh();
            ui().uiInfo.serverStatus.nextDisplayRefresh = 0;
            ui().uiInfo.nextServerStatusRefresh = 0;
            ui().uiInfo.nextFindPlayerRefresh = 0;
        } else if Q_stricmp(name, c!("UpdateFilter")) == 0 {
            if ui().cv.ui_netSource.integer == AS_LOCAL {
                UI_StartServerRefresh(qtrue);
            }
            UI_BuildServerDisplayList(qtrue);
            UI_FeederSelection(FEEDER_SERVERS as f32, 0);
        } else if Q_stricmp(name, c!("ServerStatus")) == 0 {
            trap_LAN_GetServerAddressString(
                ui().cv.ui_netSource.integer,
                ixb!(ui().uiInfo.serverStatus.displayServers, ui().uiInfo.serverStatus.currentServer),
                &mut ui().uiInfo.serverStatusAddress,
            );
            UI_BuildServerStatus(qtrue);
        } else if Q_stricmp(name, c!("FoundPlayerServerStatus")) == 0 {
            Q_strncpyz(
                ui().uiInfo.serverStatusAddress.as_mut_ptr(),
                ixb!(ui().uiInfo.foundPlayerServerAddresses, ui().uiInfo.currentFoundPlayerServer).as_ptr(),
                ui().uiInfo.serverStatusAddress.len() as c_int,
            );
            UI_BuildServerStatus(qtrue);
            Menu_SetFeederSelection(null_mut(), FEEDER_FINDPLAYER, 0, null());
        } else if Q_stricmp(name, c!("FindPlayer")) == 0 {
            UI_BuildFindPlayerList(qtrue);
            // clear the displayed server status info
            ui().uiInfo.serverStatusInfo.numLines = 0;
            Menu_SetFeederSelection(null_mut(), FEEDER_FINDPLAYER, 0, null());
        } else if Q_stricmp(name, c!("JoinServer")) == 0 {
            trap_Cvar_Set(c"cg_thirdPerson", c"0");
            trap_Cvar_Set(c"cg_cameraOrbit", c"0");
            trap_Cvar_Set(c"ui_singlePlayerActive", c"0");
            if ui().uiInfo.serverStatus.currentServer >= 0
                && ui().uiInfo.serverStatus.currentServer < ui().uiInfo.serverStatus.numDisplayServers
            {
                trap_LAN_GetServerAddressString(
                    ui().cv.ui_netSource.integer,
                    ixb!(ui().uiInfo.serverStatus.displayServers, ui().uiInfo.serverStatus.currentServer),
                    &mut buff[..1024],
                );
                trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr_ptr(va!(c!("connect %s\n"), buff.as_ptr())));
            }
        } else if Q_stricmp(name, c!("FoundPlayerJoinServer")) == 0 {
            trap_Cvar_Set(c"ui_singlePlayerActive", c"0");
            if ui().uiInfo.currentFoundPlayerServer >= 0
                && ui().uiInfo.currentFoundPlayerServer < ui().uiInfo.numFoundPlayerServers
            {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    cstr_ptr(va!(
                        c!("connect %s\n"),
                        ixb!(ui().uiInfo.foundPlayerServerAddresses, ui().uiInfo.currentFoundPlayerServer).as_ptr(),
                    )),
                );
            }
        } else if Q_stricmp(name, c!("Quit")) == 0 {
            trap_Cvar_Set(c"ui_singlePlayerActive", c"0");
            trap_Cmd_ExecuteText(EXEC_NOW as c_int, c"quit");
        } else if Q_stricmp(name, c!("Controls")) == 0 {
            trap_Cvar_Set(c"cl_paused", c"1");
            trap_Key_SetCatcher(KEYCATCH_UI);
            Menus_CloseAll();
            Menus_ActivateByName(c!("setup_menu2"));
        } else if Q_stricmp(name, c!("Leave")) == 0 {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"disconnect\n");
            trap_Key_SetCatcher(KEYCATCH_UI);
            Menus_CloseAll();
            Menus_ActivateByName(c!("main"));
        } else if Q_stricmp(name, c!("ServerSort")) == 0 {
            let mut sortColumn: c_int = 0;
            if Int_Parse(args, &mut sortColumn) != 0 {
                // if same column we're already sorting on then flip the direction
                if sortColumn == ui().uiInfo.serverStatus.sortKey {
                    ui().uiInfo.serverStatus.sortDir = (ui().uiInfo.serverStatus.sortDir == 0) as c_int;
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
            trap_Cvar_Set(c"cl_paused", c"0");
            Menus_CloseAll();
        } else if Q_stricmp(name, c!("voteMap")) == 0 {
            if ui().cv.ui_currentNetMap.integer >= 0 && ui().cv.ui_currentNetMap.integer < ui().uiInfo.mapCount {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    cstr_ptr(va!(
                        c!("callvote map %s\n"),
                        ixb!(ui().uiInfo.mapList, ui().cv.ui_currentNetMap.integer).mapLoadName
                    )),
                );
            }
        } else if Q_stricmp(name, c!("voteKick")) == 0 {
            if ui().uiInfo.playerIndex >= 0 && ui().uiInfo.playerIndex < ui().uiInfo.playerCount {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    cstr_ptr(va!(
                        c!("callvote kick %s\n"),
                        ixb!(ui().uiInfo.playerNames, ui().uiInfo.playerIndex).as_ptr()
                    )),
                );
            }
        } else if Q_stricmp(name, c!("voteGame")) == 0 {
            if ui().cv.ui_netGameType.integer >= 0
                && ui().cv.ui_netGameType.integer < (ui().uiInfo.gameTypes.len() as c_int)
            {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    cstr_ptr(va!(
                        c!("callvote g_gametype %i\n"),
                        ixv!(ui().uiInfo.gameTypes, ui().cv.ui_netGameType.integer).gtEnum
                    )),
                );
            }
        } else if Q_stricmp(name, c!("voteLeader")) == 0 {
            if ui().uiInfo.teamIndex >= 0 && ui().uiInfo.teamIndex < ui().uiInfo.myTeamCount {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    cstr_ptr(va!(
                        c!("callteamvote leader %s\n"),
                        ixb!(ui().uiInfo.teamNames, ui().uiInfo.teamIndex).as_ptr()
                    )),
                );
            }
        } else if Q_stricmp(name, c!("addBot")) == 0 {
            if trap_Cvar_VariableValue(c"g_gametype") >= GT_TEAM as f32 {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    cstr_ptr(va!(
                        c!("addbot %s %i %s\n"),
                        ixb!(ui().uiInfo.characterList, ui().uiInfo.botIndex).name,
                        ui().uiInfo.skillIndex.wrapping_add(1),
                        if ui().uiInfo.redBlue == 0 { c!("Red") } else { c!("Blue") },
                    )),
                );
            } else {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    cstr_ptr(va!(
                        c!("addbot %s %i %s\n"),
                        UI_GetBotNameByNumber(ui().uiInfo.botIndex),
                        ui().uiInfo.skillIndex.wrapping_add(1),
                        if ui().uiInfo.redBlue == 0 { c!("Red") } else { c!("Blue") },
                    )),
                );
            }
        } else if Q_stricmp(name, c!("addFavorite")) == 0 {
            if ui().cv.ui_netSource.integer != AS_FAVORITES {
                let mut name = [0 as c_char; MAX_NAME_LENGTH as usize];
                let mut addr = [0 as c_char; MAX_NAME_LENGTH as usize];
                let res: c_int;

                trap_LAN_GetServerInfo(
                    ui().cv.ui_netSource.integer,
                    ixb!(ui().uiInfo.serverStatus.displayServers, ui().uiInfo.serverStatus.currentServer),
                    &mut buff[..MAX_STRING_CHARS as usize],
                );
                addr[0] = 0;
                name[0] = addr[0];
                Q_strncpyz(
                    name.as_mut_ptr(),
                    Info_ValueForKey(buff.as_ptr(), c!("hostname")),
                    MAX_NAME_LENGTH as c_int,
                );
                Q_strncpyz(addr.as_mut_ptr(), Info_ValueForKey(buff.as_ptr(), c!("addr")), MAX_NAME_LENGTH as c_int);
                if strlen(name.as_ptr()) > 0 && strlen(addr.as_ptr()) > 0 {
                    res = trap_LAN_AddServer(AS_FAVORITES, cstr(&name), cstr(&addr));
                    if res == 0 {
                        // server already in the list
                        com_printf!(c!("Favorite already in list\n"));
                    } else if res == -1 {
                        // list full
                        com_printf!(c!("Favorite list full\n"));
                    } else {
                        // successfully added
                        com_printf!(c!("Added favorite server %s\n"), addr.as_ptr());
                    }
                }
            }
        } else if Q_stricmp(name, c!("deleteFavorite")) == 0 {
            if ui().cv.ui_netSource.integer == AS_FAVORITES {
                let mut addr = [0 as c_char; MAX_NAME_LENGTH as usize];
                trap_LAN_GetServerInfo(
                    ui().cv.ui_netSource.integer,
                    ixb!(ui().uiInfo.serverStatus.displayServers, ui().uiInfo.serverStatus.currentServer),
                    &mut buff[..MAX_STRING_CHARS as usize],
                );
                addr[0] = 0;
                Q_strncpyz(addr.as_mut_ptr(), Info_ValueForKey(buff.as_ptr(), c!("addr")), MAX_NAME_LENGTH as c_int);
                if strlen(addr.as_ptr()) > 0 {
                    trap_LAN_RemoveServer(AS_FAVORITES, cstr(&addr));
                }
            }
        } else if Q_stricmp(name, c!("createFavorite")) == 0 {
            if ui().cv.ui_netSource.integer == AS_FAVORITES {
                let mut name = [0 as c_char; MAX_NAME_LENGTH as usize];
                let mut addr = [0 as c_char; MAX_NAME_LENGTH as usize];
                let res: c_int;

                addr[0] = 0;
                name[0] = addr[0];
                Q_strncpyz(name.as_mut_ptr(), UI_Cvar_VariableString(c!("ui_favoriteName")), MAX_NAME_LENGTH as c_int);
                Q_strncpyz(
                    addr.as_mut_ptr(),
                    UI_Cvar_VariableString(c!("ui_favoriteAddress")),
                    MAX_NAME_LENGTH as c_int,
                );
                if strlen(name.as_ptr()) > 0 && strlen(addr.as_ptr()) > 0 {
                    res = trap_LAN_AddServer(AS_FAVORITES, cstr(&name), cstr(&addr));
                    if res == 0 {
                        // server already in the list
                        com_printf!(c!("Favorite already in list\n"));
                    } else if res == -1 {
                        // list full
                        com_printf!(c!("Favorite list full\n"));
                    } else {
                        // successfully added
                        com_printf!(c!("Added favorite server %s\n"), addr.as_ptr());
                    }
                }
            }
        } else if Q_stricmp(name, c!("orders")) == 0 {
            let mut orders: *const c_char = null();
            if String_Parse(args, &mut orders) != 0 {
                let selectedPlayer: c_int = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer"));
                if selectedPlayer < ui().uiInfo.myTeamCount {
                    strcpy(buff.as_mut_ptr(), orders);
                    trap_Cmd_ExecuteText(
                        EXEC_APPEND as c_int,
                        cstr_ptr(va!(buff.as_ptr(), ixb!(ui().uiInfo.teamClientNums, selectedPlayer))),
                    );
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"\n");
                } else {
                    let mut i: c_int = 0;
                    while i < ui().uiInfo.myTeamCount {
                        if Q_stricmp(UI_Cvar_VariableString(c!("name")), ixb!(ui().uiInfo.teamNames, i).as_ptr()) == 0 {
                            i += 1;
                            continue;
                        }
                        strcpy(buff.as_mut_ptr(), orders);
                        trap_Cmd_ExecuteText(
                            EXEC_APPEND as c_int,
                            cstr_ptr(va!(buff.as_ptr(), ixb!(ui().uiInfo.teamNames, i).as_ptr())),
                        );
                        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"\n");
                        i += 1;
                    }
                }
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c"cl_paused", c"0");
                Menus_CloseAll();
            }
        } else if Q_stricmp(name, c!("voiceOrdersTeam")) == 0 {
            let mut orders: *const c_char = null();
            if String_Parse(args, &mut orders) != 0 {
                let selectedPlayer: c_int = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer"));
                if selectedPlayer == ui().uiInfo.myTeamCount {
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr_ptr(orders));
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"\n");
                }
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c"cl_paused", c"0");
                Menus_CloseAll();
            }
        } else if Q_stricmp(name, c!("voiceOrders")) == 0 {
            let mut orders: *const c_char = null();
            if String_Parse(args, &mut orders) != 0 {
                let selectedPlayer: c_int = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer"));
                if selectedPlayer < ui().uiInfo.myTeamCount {
                    strcpy(buff.as_mut_ptr(), orders);
                    trap_Cmd_ExecuteText(
                        EXEC_APPEND as c_int,
                        cstr_ptr(va!(buff.as_ptr(), ixb!(ui().uiInfo.teamClientNums, selectedPlayer))),
                    );
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"\n");
                }
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c"cl_paused", c"0");
                Menus_CloseAll();
            }
        } else if Q_stricmp(name, c!("glCustom")) == 0 {
            trap_Cvar_Set(c"ui_glCustom", c"4");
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
            com_printf!(c!("unknown UI script %s\n"), name);
        }
    }
}

#[allow(unused_variables, unused_assignments)]
unsafe extern "C-unwind" fn UI_GetTeamColor(color: *mut vec4_t) {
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
        ixv!(ui().uiInfo.gameTypes, ui().cv.ui_gameType.integer).gtEnum
    } else {
        ixv!(ui().uiInfo.gameTypes, ui().cv.ui_netGameType.integer).gtEnum
    };
    if game == GT_SINGLE_PLAYER {
        game += 1;
    }
    if game == GT_TEAM {
        game = GT_FFA;
    }

    i = 0;
    while i < ui().uiInfo.mapCount {
        ixb!(ui().uiInfo.mapList, i).active = qfalse;
        if ixb!(ui().uiInfo.mapList, i).typeBits & 1i32.wrapping_shl(game as u32) != 0 {
            if singlePlayer != 0 {
                if ixb!(ui().uiInfo.mapList, i).typeBits & (1 << GT_SINGLE_PLAYER) == 0 {
                    i += 1;
                    continue;
                }
            }
            c += 1;
            ixb!(ui().uiInfo.mapList, i).active = qtrue;
        }
        i += 1;
    }
    c
}

pub unsafe extern "C-unwind" fn UI_hasSkinForBase(base: *const c_char, team: *const c_char) -> qboolean {
    let mut test = [0 as c_char; 1024];

    com_sprintf!(test.as_mut_ptr(), test.len() as c_int, c!("models/players/%s/%s/lower_default.skin"), base, team);

    if trap_FS_FOpenFile(cstr(&test), None, FS_READ) != 0 {
        return qtrue;
    }
    com_sprintf!(
        test.as_mut_ptr(),
        test.len() as c_int,
        c!("models/players/characters/%s/%s/lower_default.skin"),
        base,
        team,
    );

    if trap_FS_FOpenFile(cstr(&test), None, FS_READ) != 0 {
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
    let mut i: c_int;
    let mut j: c_int;
    let mut k: c_int;
    let mut c: c_int;
    let tIndex: c_int;

    c = 0;
    if ui().headCountInit == 0 {
        i = 0;
        while i < ui().uiInfo.characterCount {
            ixb!(ui().uiInfo.characterList, i).reference = 0;
            j = 0;
            while j < (ui().uiInfo.teamList.len() as c_int) {
                if UI_hasSkinForBase(ixb!(ui().uiInfo.characterList, i).base, ixv!(ui().uiInfo.teamList, j).teamName)
                    != 0
                {
                    ixb!(ui().uiInfo.characterList, i).reference |= 1i32.wrapping_shl(j as u32);
                }
                j += 1;
            }
            i += 1;
        }
        ui().headCountInit = 1;
    }

    tIndex = UI_TeamIndexFromName(UI_Cvar_VariableString(c!("ui_teamName")));

    // do names
    i = 0;
    while i < ui().uiInfo.characterCount {
        ixb!(ui().uiInfo.characterList, i).active = qfalse;
        j = 0;
        while j < TEAM_MEMBERS {
            if !ixv!(ui().uiInfo.teamList, tIndex).teamMembers[j as usize].is_null() {
                if ixb!(ui().uiInfo.characterList, i).reference & 1i32.wrapping_shl(tIndex as u32) != 0 {
                    // && Q_stricmp(uiInfo.teamList[tIndex].teamMembers[j], uiInfo.characterList[i].name)==0) {
                    ixb!(ui().uiInfo.characterList, i).active = qtrue;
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
        while k < (ui().uiInfo.aliasList.len() as c_int) {
            if !ixv!(ui().uiInfo.aliasList, k).name.is_null() {
                if Q_stricmp(
                    ixv!(ui().uiInfo.teamList, tIndex).teamMembers[j as usize],
                    ixv!(ui().uiInfo.aliasList, k).name,
                ) == 0
                {
                    i = 0;
                    while i < ui().uiInfo.characterCount {
                        if ixb!(ui().uiInfo.characterList, i).headImage != -1
                            && ixb!(ui().uiInfo.characterList, i).reference & 1i32.wrapping_shl(tIndex as u32) != 0
                            && Q_stricmp(ixv!(ui().uiInfo.aliasList, k).ai, ixb!(ui().uiInfo.characterList, i).name)
                                == 0
                        {
                            if ixb!(ui().uiInfo.characterList, i).active == qfalse {
                                ixb!(ui().uiInfo.characterList, i).active = qtrue;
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

    if position < 0 || position > ui().uiInfo.serverStatus.numDisplayServers {
        return;
    }
    // (the C overruns displayServers when the list is full: stop there)
    if ui().uiInfo.serverStatus.numDisplayServers >= MAX_DISPLAY_SERVERS {
        return;
    }
    //
    ui().uiInfo.serverStatus.numDisplayServers += 1;
    i = ui().uiInfo.serverStatus.numDisplayServers;
    while i > position {
        // (the first copy, to [numDisplayServers], is past the array when
        // the list has just become full)
        if i < MAX_DISPLAY_SERVERS {
            ui().uiInfo.serverStatus.displayServers[i as usize] =
                ui().uiInfo.serverStatus.displayServers[(i - 1) as usize];
        }
        i -= 1;
    }
    ui().uiInfo.serverStatus.displayServers[position as usize] = num;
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
    while i < ui().uiInfo.serverStatus.numDisplayServers {
        if ui().uiInfo.serverStatus.displayServers[i as usize] == num {
            ui().uiInfo.serverStatus.numDisplayServers -= 1;
            j = i;
            while j < ui().uiInfo.serverStatus.numDisplayServers {
                ui().uiInfo.serverStatus.displayServers[j as usize] =
                    ui().uiInfo.serverStatus.displayServers[(j + 1) as usize];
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
    len = ui().uiInfo.serverStatus.numDisplayServers;
    mid = len;
    offset = 0;
    res = 0;
    while mid > 0 {
        mid = len >> 1;
        //
        res = trap_LAN_CompareServers(
            ui().cv.ui_netSource.integer,
            ui().uiInfo.serverStatus.sortKey,
            ui().uiInfo.serverStatus.sortDir,
            num,
            ui().uiInfo.serverStatus.displayServers[(offset + mid) as usize],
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

    if !(force != 0 || ui().uiInfo.uiDC.realTime > ui().uiInfo.serverStatus.nextDisplayRefresh) {
        return;
    }
    // if we shouldn't reset
    if force == 2 {
        force = 0;
    }

    // do motd updates here too
    trap_Cvar_VariableStringBuffer(c"cl_motdString", &mut ui().uiInfo.serverStatus.motd);
    len = strlen(ui().uiInfo.serverStatus.motd.as_ptr()) as c_int;
    if len == 0 {
        strcpy(ui().uiInfo.serverStatus.motd.as_mut_ptr(), c!("Welcome to Team Arena!"));
        len = strlen(ui().uiInfo.serverStatus.motd.as_ptr()) as c_int;
    }
    if len != ui().uiInfo.serverStatus.motdLen {
        ui().uiInfo.serverStatus.motdLen = len;
        ui().uiInfo.serverStatus.motdWidth = -1;
    }

    if force != 0 {
        ui().numinvisible = 0;
        // clear number of displayed servers
        ui().uiInfo.serverStatus.numDisplayServers = 0;
        ui().uiInfo.serverStatus.numPlayersOnServers = 0;
        // set list box index to zero
        Menu_SetFeederSelection(null_mut(), FEEDER_SERVERS, 0, null());
        // mark all servers as visible so we store ping updates for them
        trap_LAN_MarkServerVisible(ui().cv.ui_netSource.integer, -1, true);
    }

    // get the server count (comes from the master)
    count = trap_LAN_GetServerCount(ui().cv.ui_netSource.integer);
    if count == -1 || (ui().cv.ui_netSource.integer == AS_LOCAL && count == 0) {
        // still waiting on a response from the master
        ui().uiInfo.serverStatus.numDisplayServers = 0;
        ui().uiInfo.serverStatus.numPlayersOnServers = 0;
        ui().uiInfo.serverStatus.nextDisplayRefresh = ui().uiInfo.uiDC.realTime.wrapping_add(500);
        return;
    }

    visible = qfalse as c_int;
    i = 0;
    while i < count {
        // if we already got info for this server
        if trap_LAN_ServerIsVisible(ui().cv.ui_netSource.integer, i) == 0 {
            i += 1;
            continue;
        }
        visible = qtrue as c_int;
        // get the ping for this server
        ping = trap_LAN_GetServerPing(ui().cv.ui_netSource.integer, i);
        if ping > 0 || ui().cv.ui_netSource.integer == AS_FAVORITES {
            trap_LAN_GetServerInfo(ui().cv.ui_netSource.integer, i, &mut info[..MAX_STRING_CHARS as usize]);

            clients = atoi(Info_ValueForKey(info.as_ptr(), c!("clients")));
            ui().uiInfo.serverStatus.numPlayersOnServers =
                ui().uiInfo.serverStatus.numPlayersOnServers.wrapping_add(clients);

            if ui().cv.ui_browserShowEmpty.integer == 0 {
                if clients == 0 {
                    trap_LAN_MarkServerVisible(ui().cv.ui_netSource.integer, i, false);
                    i += 1;
                    continue;
                }
            }

            if ui().cv.ui_browserShowFull.integer == 0 {
                maxClients = atoi(Info_ValueForKey(info.as_ptr(), c!("sv_maxclients")));
                if clients == maxClients {
                    trap_LAN_MarkServerVisible(ui().cv.ui_netSource.integer, i, false);
                    i += 1;
                    continue;
                }
            }

            if ixv!(ui().uiInfo.joinGameTypes, ui().cv.ui_joinGameType.integer).gtEnum != -1 {
                game = atoi(Info_ValueForKey(info.as_ptr(), c!("gametype")));
                if game != ixv!(ui().uiInfo.joinGameTypes, ui().cv.ui_joinGameType.integer).gtEnum {
                    trap_LAN_MarkServerVisible(ui().cv.ui_netSource.integer, i, false);
                    i += 1;
                    continue;
                }
            }

            if ui().cv.ui_serverFilterType.integer > 0 {
                if Q_stricmp(
                    Info_ValueForKey(info.as_ptr(), c!("game")),
                    table_at(&SERVER_FILTERS, ui().cv.ui_serverFilterType.integer).map_or(null(), |f| f.1.as_ptr()),
                ) != 0
                {
                    trap_LAN_MarkServerVisible(ui().cv.ui_netSource.integer, i, false);
                    i += 1;
                    continue;
                }
            }
            // make sure we never add a favorite server twice
            if ui().cv.ui_netSource.integer == AS_FAVORITES {
                UI_RemoveServerFromDisplayList(i);
            }
            // insert the server into the list
            UI_BinaryServerInsertion(i);
            // done with this server
            if ping > 0 {
                trap_LAN_MarkServerVisible(ui().cv.ui_netSource.integer, i, false);
                ui().numinvisible = ui().numinvisible.wrapping_add(1);
            }
        }
        i += 1;
    }

    ui().uiInfo.serverStatus.refreshtime = ui().uiInfo.uiDC.realTime;

    // if there were no servers visible for ping updates
    if visible == 0 {
        //		UI_StopServerRefresh();
        //		uiInfo.serverStatus.nextDisplayRefresh = 0;
    }
}

/// the C's serverStatusCvars: (name, altName), without its NULL end
static SERVER_STATUS_CVARS: [(&CStr, &CStr); 9] = [
    (c"sv_hostname", c"Name"),
    (c"Address", c""),
    (c"gamename", c"Game name"),
    (c"g_gametype", c"Game type"),
    (c"mapname", c"Map"),
    (c"version", c""),
    (c"protocol", c""),
    (c"timelimit", c""),
    (c"fraglimit", c""),
];

/*
==================
UI_SortServerStatusInfo
==================
*/
unsafe fn UI_SortServerStatusInfo(info: *mut serverStatusInfo_t) {
    let mut j: c_int;
    let mut index: c_int;
    let mut tmp1: *mut c_char;
    let mut tmp2: *mut c_char;

    // FIXME: if "gamename" == "baseq3" or "missionpack" then
    // replace the gametype number by FFA, CTF etc.
    //
    index = 0;
    for (name, altName) in &SERVER_STATUS_CVARS {
        j = 0;
        while j < (*info).numLines {
            if (*info).lines[j as usize][1].is_null() || *(*info).lines[j as usize][1] != 0 {
                j += 1;
                continue;
            }
            if Q_stricmp(name.as_ptr(), (*info).lines[j as usize][0]) == 0 {
                // swap lines
                tmp1 = (*info).lines[index as usize][0];
                tmp2 = (*info).lines[index as usize][3];
                (*info).lines[index as usize][0] = (*info).lines[j as usize][0];
                (*info).lines[index as usize][3] = (*info).lines[j as usize][3];
                (*info).lines[j as usize][0] = tmp1;
                (*info).lines[j as usize][3] = tmp2;
                //
                if !altName.is_empty() {
                    (*info).lines[index as usize][0] = altName.as_ptr() as *mut c_char;
                }
                index += 1;
            }
            j += 1;
        }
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
        trap_LAN_ServerStatus(Some(cstr_ptr(serverAddress)), None);
        return qfalse as c_int;
    }
    memset(info as *mut c_void, 0, size_of::<serverStatusInfo_t>());
    if trap_LAN_ServerStatus(Some(cstr_ptr(serverAddress)), Some(&mut (*info).text)) != 0 {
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
                com_sprintf!(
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
    let mut i: c_int;
    let mut j: c_int;
    let mut resend: c_int;
    let mut info: serverStatusInfo_t = std::mem::zeroed();
    let mut name = [0 as c_char; MAX_NAME_LENGTH as usize + 2];
    let mut infoString = [0 as c_char; MAX_STRING_CHARS as usize];

    if force == 0 {
        if ui().uiInfo.nextFindPlayerRefresh == 0 || ui().uiInfo.nextFindPlayerRefresh > ui().uiInfo.uiDC.realTime {
            return;
        }
    } else {
        memset(
            addr_of_mut!(ui().uiInfo.pendingServerStatus) as *mut c_void,
            0,
            std::mem::size_of::<pendingServerStatus_t>(),
        );
        ui().uiInfo.numFoundPlayerServers = 0;
        ui().uiInfo.currentFoundPlayerServer = 0;
        trap_Cvar_VariableStringBuffer(c"ui_findPlayer", &mut ui().uiInfo.findPlayerName);
        Q_CleanStr(ui().uiInfo.findPlayerName.as_mut_ptr());
        // should have a string of some length
        if strlen(ui().uiInfo.findPlayerName.as_ptr()) == 0 {
            ui().uiInfo.nextFindPlayerRefresh = 0;
            return;
        }
        // set resend time
        resend = ui().cv.ui_serverStatusTimeOut.integer / 2 - 10;
        if resend < 50 {
            resend = 50;
        }
        trap_Cvar_Set(c"cl_serverStatusResendTime", cstr_ptr(va!(c!("%d"), resend)));
        // reset all server status requests
        trap_LAN_ServerStatus(None, None);
        //
        ui().uiInfo.numFoundPlayerServers = 1;
        com_sprintf!(
            ui().uiInfo.foundPlayerServerNames[(ui().uiInfo.numFoundPlayerServers - 1) as usize].as_mut_ptr(),
            ui().uiInfo.foundPlayerServerNames[(ui().uiInfo.numFoundPlayerServers - 1) as usize].len() as c_int,
            c!("searching %d..."),
            ui().uiInfo.pendingServerStatus.num,
        );
        ui().findNumFound = 0;
        ui().findNumTimeOuts = ui().findNumTimeOuts.wrapping_add(1);
    }
    i = 0;
    while i < MAX_SERVERSTATUSREQUESTS {
        // if this pending server is valid
        if ui().uiInfo.pendingServerStatus.server[i as usize].valid != 0 {
            // try to get the server status for this server
            if UI_GetServerStatusInfo(ui().uiInfo.pendingServerStatus.server[i as usize].adrstr.as_ptr(), &mut info)
                != 0
            {
                //
                ui().findNumFound = ui().findNumFound.wrapping_add(1);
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
                    if !stristr(name.as_mut_ptr(), ui().uiInfo.findPlayerName.as_mut_ptr()).is_null() {
                        // add to found server list if we have space (always leave space for a line with the number found)
                        if ui().uiInfo.numFoundPlayerServers < MAX_FOUNDPLAYER_SERVERS - 1 {
                            //
                            Q_strncpyz(
                                ixb!(ui().uiInfo.foundPlayerServerAddresses, ui().uiInfo.numFoundPlayerServers - 1)
                                    .as_mut_ptr(),
                                ui().uiInfo.pendingServerStatus.server[i as usize].adrstr.as_ptr(),
                                ui().uiInfo.foundPlayerServerAddresses[0].len() as c_int,
                            );
                            Q_strncpyz(
                                ixb!(ui().uiInfo.foundPlayerServerNames, ui().uiInfo.numFoundPlayerServers - 1)
                                    .as_mut_ptr(),
                                ui().uiInfo.pendingServerStatus.server[i as usize].name.as_ptr(),
                                ui().uiInfo.foundPlayerServerNames[0].len() as c_int,
                            );
                            ui().uiInfo.numFoundPlayerServers += 1;
                        } else {
                            // can't add any more so we're done
                            ui().uiInfo.pendingServerStatus.num = ui().uiInfo.serverStatus.numDisplayServers;
                        }
                    }
                    j += 1;
                }
                com_sprintf!(
                    ixb!(ui().uiInfo.foundPlayerServerNames, ui().uiInfo.numFoundPlayerServers - 1).as_mut_ptr(),
                    ui().uiInfo.foundPlayerServerNames[0].len() as c_int,
                    c!("searching %d/%d..."),
                    ui().uiInfo.pendingServerStatus.num,
                    ui().findNumFound,
                );
                // retrieved the server status so reuse this spot
                ui().uiInfo.pendingServerStatus.server[i as usize].valid = qfalse;
            }
        }
        // if empty pending slot or timed out
        if ui().uiInfo.pendingServerStatus.server[i as usize].valid == 0
            || ui().uiInfo.pendingServerStatus.server[i as usize].startTime
                < ui().uiInfo.uiDC.realTime.wrapping_sub(ui().cv.ui_serverStatusTimeOut.integer)
        {
            if ui().uiInfo.pendingServerStatus.server[i as usize].valid != 0 {
                ui().findNumTimeOuts = ui().findNumTimeOuts.wrapping_add(1);
            }
            // reset server status request for this address
            UI_GetServerStatusInfo(ui().uiInfo.pendingServerStatus.server[i as usize].adrstr.as_ptr(), null_mut());
            // reuse pending slot
            ui().uiInfo.pendingServerStatus.server[i as usize].valid = qfalse;
            // if we didn't try to get the status of all servers in the main browser yet
            if ui().uiInfo.pendingServerStatus.num < ui().uiInfo.serverStatus.numDisplayServers {
                ui().uiInfo.pendingServerStatus.server[i as usize].startTime = ui().uiInfo.uiDC.realTime;
                trap_LAN_GetServerAddressString(
                    ui().cv.ui_netSource.integer,
                    ixb!(ui().uiInfo.serverStatus.displayServers, ui().uiInfo.pendingServerStatus.num),
                    cbuf(
                        ui().uiInfo.pendingServerStatus.server[i as usize].adrstr.as_mut_ptr(),
                        ui().uiInfo.pendingServerStatus.server[i as usize].adrstr.len() as c_int,
                    ),
                );
                trap_LAN_GetServerInfo(
                    ui().cv.ui_netSource.integer,
                    ixb!(ui().uiInfo.serverStatus.displayServers, ui().uiInfo.pendingServerStatus.num),
                    &mut infoString,
                );
                Q_strncpyz(
                    ui().uiInfo.pendingServerStatus.server[i as usize].name.as_mut_ptr(),
                    Info_ValueForKey(infoString.as_ptr(), c!("hostname")),
                    ui().uiInfo.pendingServerStatus.server[0].name.len() as c_int,
                );
                ui().uiInfo.pendingServerStatus.server[i as usize].valid = qtrue;
                ui().uiInfo.pendingServerStatus.num += 1;
                com_sprintf!(
                    ixb!(ui().uiInfo.foundPlayerServerNames, ui().uiInfo.numFoundPlayerServers - 1).as_mut_ptr(),
                    ui().uiInfo.foundPlayerServerNames[0].len() as c_int,
                    c!("searching %d/%d..."),
                    ui().uiInfo.pendingServerStatus.num,
                    ui().findNumFound,
                );
            }
        }
        i += 1;
    }
    i = 0;
    while i < MAX_SERVERSTATUSREQUESTS {
        if ui().uiInfo.pendingServerStatus.server[i as usize].valid != 0 {
            break;
        }
        i += 1;
    }
    // if still trying to retrieve server status info
    if i < MAX_SERVERSTATUSREQUESTS {
        ui().uiInfo.nextFindPlayerRefresh = ui().uiInfo.uiDC.realTime.wrapping_add(25);
    } else {
        // add a line that shows the number of servers found
        if ui().uiInfo.numFoundPlayerServers == 0 {
            // (the C writes this to foundPlayerServerNames[-1]: not written)
        } else {
            com_sprintf!(
                ixb!(ui().uiInfo.foundPlayerServerNames, ui().uiInfo.numFoundPlayerServers - 1).as_mut_ptr(),
                ui().uiInfo.foundPlayerServerAddresses[0].len() as c_int,
                c!("%d server%s found with player %s"),
                ui().uiInfo.numFoundPlayerServers - 1,
                if ui().uiInfo.numFoundPlayerServers == 2 { c!("") } else { c!("s") },
                ui().uiInfo.findPlayerName.as_ptr(),
            );
        }
        ui().uiInfo.nextFindPlayerRefresh = 0;
        // show the server status info for the selected server
        UI_FeederSelection(FEEDER_FINDPLAYER as f32, ui().uiInfo.currentFoundPlayerServer);
    }
}

/*
==================
UI_BuildServerStatus
==================
*/
unsafe fn UI_BuildServerStatus(force: qboolean) {
    if ui().uiInfo.nextFindPlayerRefresh != 0 {
        return;
    }
    if force == 0 {
        if ui().uiInfo.nextServerStatusRefresh == 0 || ui().uiInfo.nextServerStatusRefresh > ui().uiInfo.uiDC.realTime {
            return;
        }
    } else {
        Menu_SetFeederSelection(null_mut(), FEEDER_SERVERSTATUS, 0, null());
        ui().uiInfo.serverStatusInfo.numLines = 0;
        // reset all server status requests
        trap_LAN_ServerStatus(None, None);
    }
    if ui().uiInfo.serverStatus.currentServer < 0
        || ui().uiInfo.serverStatus.currentServer > ui().uiInfo.serverStatus.numDisplayServers
        || ui().uiInfo.serverStatus.numDisplayServers == 0
    {
        return;
    }
    if UI_GetServerStatusInfo(ui().uiInfo.serverStatusAddress.as_ptr(), addr_of_mut!(ui().uiInfo.serverStatusInfo)) != 0
    {
        ui().uiInfo.nextServerStatusRefresh = 0;
        UI_GetServerStatusInfo(ui().uiInfo.serverStatusAddress.as_ptr(), null_mut());
    } else {
        ui().uiInfo.nextServerStatusRefresh = ui().uiInfo.uiDC.realTime.wrapping_add(500);
    }
}

/*
==================
UI_FeederCount
==================
*/
unsafe extern "C-unwind" fn UI_FeederCount(feederID: f32) -> c_int {
    if feederID == FEEDER_HEADS as f32 {
        return UI_HeadCountByTeam();
    } else if feederID == FEEDER_Q3HEADS as f32 {
        return ui().uiInfo.q3HeadCount;
    } else if feederID == FEEDER_CINEMATICS as f32 {
        return ui().uiInfo.movieList.len() as c_int;
    } else if feederID == FEEDER_MAPS as f32 || feederID == FEEDER_ALLMAPS as f32 {
        return UI_MapCountByGameType(if feederID == FEEDER_MAPS as f32 { qtrue } else { qfalse });
    } else if feederID == FEEDER_SERVERS as f32 {
        return ui().uiInfo.serverStatus.numDisplayServers;
    } else if feederID == FEEDER_SERVERSTATUS as f32 {
        return ui().uiInfo.serverStatusInfo.numLines;
    } else if feederID == FEEDER_FINDPLAYER as f32 {
        return ui().uiInfo.numFoundPlayerServers;
    } else if feederID == FEEDER_PLAYER_LIST as f32 {
        if ui().uiInfo.uiDC.realTime > ui().uiInfo.playerRefresh {
            ui().uiInfo.playerRefresh = ui().uiInfo.uiDC.realTime.wrapping_add(3000);
            UI_BuildPlayerList();
        }
        return ui().uiInfo.playerCount;
    } else if feederID == FEEDER_TEAM_LIST as f32 {
        if ui().uiInfo.uiDC.realTime > ui().uiInfo.playerRefresh {
            ui().uiInfo.playerRefresh = ui().uiInfo.uiDC.realTime.wrapping_add(3000);
            UI_BuildPlayerList();
        }
        return ui().uiInfo.myTeamCount;
    } else if feederID == FEEDER_MODS as f32 {
        return ui().uiInfo.modList.len() as c_int;
    } else if feederID == FEEDER_DEMOS as f32 {
        return ui().uiInfo.demoList.len() as c_int;
    }
    0
}

unsafe fn UI_SelectedMap(index: c_int, actual: *mut c_int) -> *const c_char {
    let mut i: c_int;
    let mut c: c_int;
    c = 0;
    *actual = 0;
    i = 0;
    while i < ui().uiInfo.mapCount {
        if ixb!(ui().uiInfo.mapList, i).active != 0 {
            if c == index {
                *actual = i;
                return ixb!(ui().uiInfo.mapList, i).mapName;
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
    while i < ui().uiInfo.characterCount {
        if ixb!(ui().uiInfo.characterList, i).active != 0 {
            if c == index {
                *actual = i;
                return ixb!(ui().uiInfo.characterList, i).name;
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
    while i < ui().uiInfo.mapCount {
        if ixb!(ui().uiInfo.mapList, i).active != 0 {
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
    trap_LAN_ResetPings(ui().cv.ui_netSource.integer);
    ui().uiInfo.serverStatus.refreshActive = qtrue;
    ui().uiInfo.serverStatus.refreshtime = ui().uiInfo.uiDC.realTime.wrapping_add(1000);
}

unsafe extern "C-unwind" fn UI_FeederItemText(
    feederID: f32,
    index: c_int,
    column: c_int,
    handle: *mut qhandle_t,
) -> *const c_char {
    *handle = -1;
    if feederID == FEEDER_HEADS as f32 {
        let mut actual: c_int = 0;
        return UI_SelectedHead(index, &mut actual);
    } else if feederID == FEEDER_Q3HEADS as f32 {
        if index >= 0 && index < ui().uiInfo.q3HeadCount {
            return ui().uiInfo.q3HeadNames[index as usize].as_ptr();
        }
    } else if feederID == FEEDER_MAPS as f32 || feederID == FEEDER_ALLMAPS as f32 {
        let mut actual: c_int = 0;
        return UI_SelectedMap(index, &mut actual);
    } else if feederID == FEEDER_SERVERS as f32 {
        if index >= 0 && index < ui().uiInfo.serverStatus.numDisplayServers {
            let ping: c_int;
            let game: c_int;
            let punkbuster: c_int;
            if ui().feederLastColumn != column || ui().feederLastTime > ui().uiInfo.uiDC.realTime.wrapping_add(5000) {
                trap_LAN_GetServerInfo(
                    ui().cv.ui_netSource.integer,
                    ui().uiInfo.serverStatus.displayServers[index as usize],
                    &mut ui().feederInfo[..MAX_STRING_CHARS as usize],
                );
                ui().feederLastColumn = column;
                ui().feederLastTime = ui().uiInfo.uiDC.realTime;
            }
            ping = atoi(Info_ValueForKey(ui().feederInfo.as_ptr(), c!("ping")));
            if ping == -1 {
                // if we ever see a ping that is out of date, do a server refresh
                // UI_UpdatePendingPings();
            }
            match column {
                SORT_HOST => {
                    if ping <= 0 {
                        return Info_ValueForKey(ui().feederInfo.as_ptr(), c!("addr"));
                    } else {
                        if ui().cv.ui_netSource.integer == AS_LOCAL {
                            // (the C does not check the nettype index; a
                            // LAN server's is NA_IP, past the table)
                            let nettype: c_int = atoi(Info_ValueForKey(ui().feederInfo.as_ptr(), c!("nettype")));
                            let netname: *const c_char = if nettype >= 0 && nettype < NETNAMES.len() as c_int {
                                NETNAMES[nettype as usize].map_or(null(), CStr::as_ptr)
                            } else {
                                c!("???")
                            };
                            com_sprintf!(
                                ui().feederHostname.as_mut_ptr(),
                                ui().feederHostname.len() as c_int,
                                c!("%s [%s]"),
                                Info_ValueForKey(ui().feederInfo.as_ptr(), c!("hostname")),
                                netname,
                            );
                            return ui().feederHostname.as_ptr();
                        } else {
                            com_sprintf!(
                                ui().feederHostname.as_mut_ptr(),
                                ui().feederHostname.len() as c_int,
                                c!("%s"),
                                Info_ValueForKey(ui().feederInfo.as_ptr(), c!("hostname")),
                            );
                            return ui().feederHostname.as_ptr();
                        }
                    }
                }
                SORT_MAP => return Info_ValueForKey(ui().feederInfo.as_ptr(), c!("mapname")),
                SORT_CLIENTS => {
                    com_sprintf!(
                        ui().feederClientBuff.as_mut_ptr(),
                        ui().feederClientBuff.len() as c_int,
                        c!("%s (%s)"),
                        Info_ValueForKey(ui().feederInfo.as_ptr(), c!("clients")),
                        Info_ValueForKey(ui().feederInfo.as_ptr(), c!("sv_maxclients")),
                    );
                    return ui().feederClientBuff.as_ptr();
                }
                SORT_GAME => {
                    game = atoi(Info_ValueForKey(ui().feederInfo.as_ptr(), c!("gametype")));
                    if game >= 0 && game < numTeamArenaGameTypes {
                        return TEAM_ARENA_GAME_TYPES[game as usize].as_ptr();
                    } else {
                        return c!("Unknown");
                    }
                }
                SORT_PING => {
                    if ping <= 0 {
                        return c!("...");
                    } else {
                        return Info_ValueForKey(ui().feederInfo.as_ptr(), c!("ping"));
                    }
                }
                SORT_PUNKBUSTER => {
                    punkbuster = atoi(Info_ValueForKey(ui().feederInfo.as_ptr(), c!("punkbuster")));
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
        if index >= 0 && index < ui().uiInfo.serverStatusInfo.numLines {
            if column >= 0 && column < 4 {
                return ui().uiInfo.serverStatusInfo.lines[index as usize][column as usize];
            }
        }
    } else if feederID == FEEDER_FINDPLAYER as f32 {
        if index >= 0 && index < ui().uiInfo.numFoundPlayerServers {
            //return uiInfo.foundPlayerServerAddresses[index];
            return ui().uiInfo.foundPlayerServerNames[index as usize].as_ptr();
        }
    } else if feederID == FEEDER_PLAYER_LIST as f32 {
        if index >= 0 && index < ui().uiInfo.playerCount {
            return ui().uiInfo.playerNames[index as usize].as_ptr();
        }
    } else if feederID == FEEDER_TEAM_LIST as f32 {
        if index >= 0 && index < ui().uiInfo.myTeamCount {
            return ui().uiInfo.teamNames[index as usize].as_ptr();
        }
    } else if feederID == FEEDER_MODS as f32 {
        if index >= 0 && index < (ui().uiInfo.modList.len() as c_int) {
            if !ui().uiInfo.modList[index as usize].modDescr.is_null()
                && *ui().uiInfo.modList[index as usize].modDescr != 0
            {
                return ui().uiInfo.modList[index as usize].modDescr;
            } else {
                return ui().uiInfo.modList[index as usize].modName;
            }
        }
    } else if feederID == FEEDER_CINEMATICS as f32 {
        if index >= 0 && index < (ui().uiInfo.movieList.len() as c_int) {
            return ui().uiInfo.movieList[index as usize];
        }
    } else if feederID == FEEDER_DEMOS as f32 {
        if index >= 0 && index < (ui().uiInfo.demoList.len() as c_int) {
            return ui().uiInfo.demoList[index as usize];
        }
    }
    c!("")
}

unsafe extern "C-unwind" fn UI_FeederItemImage(feederID: f32, mut index: c_int) -> qhandle_t {
    if feederID == FEEDER_HEADS as f32 {
        let mut actual: c_int = 0;
        UI_SelectedHead(index, &mut actual);
        index = actual;
        if index >= 0 && index < ui().uiInfo.characterCount {
            if ui().uiInfo.characterList[index as usize].headImage == -1 {
                ui().uiInfo.characterList[index as usize].headImage =
                    trap_R_RegisterShaderNoMip(cstr_ptr(ui().uiInfo.characterList[index as usize].imageName));
            }
            return ui().uiInfo.characterList[index as usize].headImage;
        }
    } else if feederID == FEEDER_Q3HEADS as f32 {
        if index >= 0 && index < ui().uiInfo.q3HeadCount {
            return ui().uiInfo.q3HeadIcons[index as usize];
        }
    } else if feederID == FEEDER_ALLMAPS as f32 || feederID == FEEDER_MAPS as f32 {
        let mut actual: c_int = 0;
        UI_SelectedMap(index, &mut actual);
        index = actual;
        if index >= 0 && index < ui().uiInfo.mapCount {
            if ui().uiInfo.mapList[index as usize].levelShot == -1 {
                ui().uiInfo.mapList[index as usize].levelShot =
                    trap_R_RegisterShaderNoMip(cstr_ptr(ui().uiInfo.mapList[index as usize].imageName));
            }
            return ui().uiInfo.mapList[index as usize].levelShot;
        }
    }
    0
}

#[allow(unused_variables, unused_assignments)]
unsafe extern "C-unwind" fn UI_FeederSelection(feederID: f32, mut index: c_int) {
    if feederID == FEEDER_HEADS as f32 {
        let mut actual: c_int = 0;
        UI_SelectedHead(index, &mut actual);
        index = actual;
        if index >= 0 && index < ui().uiInfo.characterCount {
            trap_Cvar_Set(c"team_model", cstr_ptr(va!(c!("%s"), ui().uiInfo.characterList[index as usize].base)));
            trap_Cvar_Set(c"team_headmodel", cstr_ptr(va!(c!("*%s"), ui().uiInfo.characterList[index as usize].name)));
            ui().updateModel = qtrue;
        }
    } else if feederID == FEEDER_Q3HEADS as f32 {
        if index >= 0 && index < ui().uiInfo.q3HeadCount {
            trap_Cvar_Set(c"model", cstr_ptr(ui().uiInfo.q3HeadNames[index as usize].as_ptr()));
            trap_Cvar_Set(c"headmodel", cstr_ptr(ui().uiInfo.q3HeadNames[index as usize].as_ptr()));
            ui().updateModel = qtrue;
        }
    } else if feederID == FEEDER_MAPS as f32 || feederID == FEEDER_ALLMAPS as f32 {
        let mut actual: c_int = 0;
        let map: c_int;
        map = if feederID == FEEDER_ALLMAPS as f32 {
            ui().cv.ui_currentNetMap.integer
        } else {
            ui().cv.ui_currentMap.integer
        };
        if ixb!(ui().uiInfo.mapList, map).cinematic >= 0 {
            trap_CIN_StopCinematic(ixb!(ui().uiInfo.mapList, map).cinematic);
            ixb!(ui().uiInfo.mapList, map).cinematic = -1;
        }
        UI_SelectedMap(index, &mut actual);
        trap_Cvar_Set(c"ui_mapIndex", cstr_ptr(va!(c!("%d"), index)));
        ui().cv.ui_mapIndex.integer = index;

        if feederID == FEEDER_MAPS as f32 {
            ui().cv.ui_currentMap.integer = actual;
            trap_Cvar_Set(c"ui_currentMap", cstr_ptr(va!(c!("%d"), actual)));
            ixb!(ui().uiInfo.mapList, ui().cv.ui_currentMap.integer).cinematic = trap_CIN_PlayCinematic(
                cstr_ptr(va!(c!("%s.roq"), ixb!(ui().uiInfo.mapList, ui().cv.ui_currentMap.integer).mapLoadName)),
                0,
                0,
                0,
                0,
                CIN_loop | CIN_silent,
            );
            UI_LoadBestScores(
                ixb!(ui().uiInfo.mapList, ui().cv.ui_currentMap.integer).mapLoadName,
                ixv!(ui().uiInfo.gameTypes, ui().cv.ui_gameType.integer).gtEnum,
            );
            trap_Cvar_Set(
                c"ui_opponentModel",
                cstr_ptr(ixb!(ui().uiInfo.mapList, ui().cv.ui_currentMap.integer).opponentName),
            );
            ui().updateOpponentModel = qtrue;
        } else {
            ui().cv.ui_currentNetMap.integer = actual;
            trap_Cvar_Set(c"ui_currentNetMap", cstr_ptr(va!(c!("%d"), actual)));
            ixb!(ui().uiInfo.mapList, ui().cv.ui_currentNetMap.integer).cinematic = trap_CIN_PlayCinematic(
                cstr_ptr(va!(c!("%s.roq"), ixb!(ui().uiInfo.mapList, ui().cv.ui_currentNetMap.integer).mapLoadName)),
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
        ui().uiInfo.serverStatus.currentServer = index;
        trap_LAN_GetServerInfo(
            ui().cv.ui_netSource.integer,
            *UI_At(addr_of_mut!(ui().uiInfo.serverStatus.displayServers), index, &mut none),
            &mut ui().selectionInfo[..MAX_STRING_CHARS as usize],
        );
        ui().uiInfo.serverStatus.currentServerPreview = trap_R_RegisterShaderNoMip(cstr_ptr(va!(
            c!("levelshots/%s"),
            Info_ValueForKey(ui().selectionInfo.as_ptr(), c!("mapname"))
        )));
        if ui().uiInfo.serverStatus.currentServerCinematic >= 0 {
            trap_CIN_StopCinematic(ui().uiInfo.serverStatus.currentServerCinematic);
            ui().uiInfo.serverStatus.currentServerCinematic = -1;
        }
        mapName = Info_ValueForKey(ui().selectionInfo.as_ptr(), c!("mapname"));
        if !mapName.is_null() && *mapName != 0 {
            ui().uiInfo.serverStatus.currentServerCinematic =
                trap_CIN_PlayCinematic(cstr_ptr(va!(c!("%s.roq"), mapName)), 0, 0, 0, 0, CIN_loop | CIN_silent);
        }
    } else if feederID == FEEDER_SERVERSTATUS as f32 {
        //
    } else if feederID == FEEDER_FINDPLAYER as f32 {
        ui().uiInfo.currentFoundPlayerServer = index;
        //
        if index < ui().uiInfo.numFoundPlayerServers - 1 {
            // build a new server status for this server
            Q_strncpyz(
                ui().uiInfo.serverStatusAddress.as_mut_ptr(),
                ixb!(ui().uiInfo.foundPlayerServerAddresses, ui().uiInfo.currentFoundPlayerServer).as_ptr(),
                ui().uiInfo.serverStatusAddress.len() as c_int,
            );
            Menu_SetFeederSelection(null_mut(), FEEDER_SERVERSTATUS, 0, null());
            UI_BuildServerStatus(qtrue);
        }
    } else if feederID == FEEDER_PLAYER_LIST as f32 {
        ui().uiInfo.playerIndex = index;
    } else if feederID == FEEDER_TEAM_LIST as f32 {
        ui().uiInfo.teamIndex = index;
    } else if feederID == FEEDER_MODS as f32 {
        ui().uiInfo.modIndex = index;
    } else if feederID == FEEDER_CINEMATICS as f32 {
        ui().uiInfo.movieIndex = index;
        if ui().uiInfo.previewMovie >= 0 {
            trap_CIN_StopCinematic(ui().uiInfo.previewMovie);
        }
        ui().uiInfo.previewMovie = -1;
    } else if feederID == FEEDER_DEMOS as f32 {
        ui().uiInfo.demoIndex = index;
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

/// Adds a parsed entry to a list, or once the list holds `max` replaces its
/// last entry (the C's count stops at `max` and it writes the entry one
/// past the array). False when it replaced.
fn UI_ParseAdd<T>(list: &mut Vec<T>, max: c_int, e: T) -> bool {
    if list.len() < max as usize {
        list.push(e);
        true
    } else {
        *list.last_mut().unwrap() = e;
        false
    }
}

unsafe fn Team_Parse(p: *mut *mut c_char) -> qboolean {
    let mut token: *mut c_char;
    let mut tempStr: *const c_char = null();
    let mut i: c_int;

    token = COM_ParseExt(p, qtrue);

    if *token != b'{' as c_char {
        return qfalse;
    }

    loop {
        token = COM_ParseExt(p, qtrue);

        if Q_stricmp(token, c!("}")) == 0 {
            return qtrue;
        }

        if token.is_null() || *token == 0 {
            return qfalse;
        }

        if *token == b'{' as c_char {
            let mut t: teamInfo = std::mem::zeroed();
            // seven tokens per line, team name and icon, and 5 team member names
            if String_Parse(p, &mut t.teamName) == 0 || String_Parse(p, &mut tempStr) == 0 {
                return qfalse;
            }

            t.imageName = tempStr;
            t.teamIcon = trap_R_RegisterShaderNoMip(cstr_ptr(t.imageName));
            t.teamIcon_Metal = trap_R_RegisterShaderNoMip(cstr_ptr(va!(c!("%s_metal"), t.imageName)));
            t.teamIcon_Name = trap_R_RegisterShaderNoMip(cstr_ptr(va!(c!("%s_name"), t.imageName)));

            t.cinematic = -1;

            i = 0;
            while i < TEAM_MEMBERS {
                if String_Parse(p, &mut t.teamMembers[i as usize]) == 0 {
                    return qfalse;
                }
                i += 1;
            }

            com_printf!(c!("Loaded team %s with team icon %s.\n"), t.teamName, tempStr);
            if !UI_ParseAdd(&mut ui().uiInfo.teamList, MAX_TEAMS, t) {
                com_printf!(c!("Too many teams, last team replaced!\n"));
            }
            token = COM_ParseExt(p, qtrue);
            if *token != b'}' as c_char {
                return qfalse;
            }
        }
    }
}

unsafe fn Character_Parse(p: *mut *mut c_char) -> qboolean {
    let mut token: *mut c_char;
    let mut tempStr: *const c_char = null();

    token = COM_ParseExt(p, qtrue);

    if *token != b'{' as c_char {
        return qfalse;
    }

    loop {
        token = COM_ParseExt(p, qtrue);

        if Q_stricmp(token, c!("}")) == 0 {
            return qtrue;
        }

        if token.is_null() || *token == 0 {
            return qfalse;
        }

        if *token == b'{' as c_char {
            let n = UI_ParseSlot(ui().uiInfo.characterCount, MAX_HEADS) as usize;
            // two tokens per line, character name and sex
            if String_Parse(p, &mut ui().uiInfo.characterList[n].name) == 0 || String_Parse(p, &mut tempStr) == 0 {
                return qfalse;
            }

            ui().uiInfo.characterList[n].headImage = -1;
            ui().uiInfo.characterList[n].imageName =
                String_Alloc(va!(c!("models/players/heads/%s/icon_default.tga"), ui().uiInfo.characterList[n].name));

            if !tempStr.is_null() && Q_stricmp(tempStr, c!("female")) == 0 {
                ui().uiInfo.characterList[n].base = String_Alloc(va!(c!("Janet")));
            } else if !tempStr.is_null() && Q_stricmp(tempStr, c!("male")) == 0 {
                ui().uiInfo.characterList[n].base = String_Alloc(va!(c!("James")));
            } else {
                ui().uiInfo.characterList[n].base = String_Alloc(va!(c!("%s"), tempStr));
            }

            com_printf!(
                c!("Loaded %s character %s.\n"),
                ui().uiInfo.characterList[n].base,
                ui().uiInfo.characterList[n].name,
            );
            if ui().uiInfo.characterCount < MAX_HEADS {
                ui().uiInfo.characterCount += 1;
            } else {
                com_printf!(c!("Too many characters, last character replaced!\n"));
            }

            token = COM_ParseExt(p, qtrue);
            if *token != b'}' as c_char {
                return qfalse;
            }
        }
    }
}

unsafe fn Alias_Parse(p: *mut *mut c_char) -> qboolean {
    let mut token: *mut c_char;

    token = COM_ParseExt(p, qtrue);

    if *token != b'{' as c_char {
        return qfalse;
    }

    loop {
        token = COM_ParseExt(p, qtrue);

        if Q_stricmp(token, c!("}")) == 0 {
            return qtrue;
        }

        if token.is_null() || *token == 0 {
            return qfalse;
        }

        if *token == b'{' as c_char {
            let mut a: aliasInfo = std::mem::zeroed();
            // three tokens per line, character name, bot alias, and preferred action a - all purpose, d - defense, o - offense
            if String_Parse(p, &mut a.name) == 0
                || String_Parse(p, &mut a.ai) == 0
                || String_Parse(p, &mut a.action) == 0
            {
                return qfalse;
            }

            com_printf!(c!("Loaded character alias %s using character ai %s.\n"), a.name, a.ai);
            if !UI_ParseAdd(&mut ui().uiInfo.aliasList, MAX_ALIASES, a) {
                com_printf!(c!("Too many aliases, last alias replaced!\n"));
            }

            token = COM_ParseExt(p, qtrue);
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
        token = COM_ParseExt(&mut p, qtrue);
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

    token = COM_ParseExt(p, qtrue);

    if *token != b'{' as c_char {
        return qfalse;
    }

    if join != 0 {
        ui().uiInfo.joinGameTypes.clear();
    } else {
        ui().uiInfo.gameTypes.clear();
    }

    loop {
        token = COM_ParseExt(p, qtrue);

        if Q_stricmp(token, c!("}")) == 0 {
            return qtrue;
        }

        if token.is_null() || *token == 0 {
            return qfalse;
        }

        if *token == b'{' as c_char {
            // two tokens per line, character name and sex
            let mut g: gameTypeInfo = std::mem::zeroed();
            if String_Parse(p, &mut g.gameType) == 0 || Int_Parse(p, &mut g.gtEnum) == 0 {
                return qfalse;
            }

            if join != 0 {
                if !UI_ParseAdd(&mut ui().uiInfo.joinGameTypes, MAX_GAMETYPES, g) {
                    com_printf!(c!("Too many net game types, last one replace!\n"));
                }
            } else {
                if !UI_ParseAdd(&mut ui().uiInfo.gameTypes, MAX_GAMETYPES, g) {
                    com_printf!(c!("Too many game types, last one replace!\n"));
                }
            }

            token = COM_ParseExt(p, qtrue);
            if *token != b'}' as c_char {
                return qfalse;
            }
        }
    }
}

unsafe fn MapList_Parse(p: *mut *mut c_char) -> qboolean {
    let mut token: *mut c_char;

    token = COM_ParseExt(p, qtrue);

    if *token != b'{' as c_char {
        return qfalse;
    }

    ui().uiInfo.mapCount = 0;

    loop {
        token = COM_ParseExt(p, qtrue);

        if Q_stricmp(token, c!("}")) == 0 {
            return qtrue;
        }

        if token.is_null() || *token == 0 {
            return qfalse;
        }

        if *token == b'{' as c_char {
            let n = UI_ParseSlot(ui().uiInfo.mapCount, MAX_MAPS) as usize;
            if String_Parse(p, &mut ui().uiInfo.mapList[n].mapName) == 0
                || String_Parse(p, &mut ui().uiInfo.mapList[n].mapLoadName) == 0
                || Int_Parse(p, &mut ui().uiInfo.mapList[n].teamMembers) == 0
            {
                return qfalse;
            }

            if String_Parse(p, &mut ui().uiInfo.mapList[n].opponentName) == 0 {
                return qfalse;
            }

            ui().uiInfo.mapList[n].typeBits = 0;

            loop {
                token = COM_ParseExt(p, qtrue);
                if *token >= b'0' as c_char && *token <= b'9' as c_char {
                    ui().uiInfo.mapList[n].typeBits |= 1 << (*token as c_int - 0x030);
                    if Int_Parse(p, &mut ui().uiInfo.mapList[n].timeToBeat[(*token as c_int - 0x30) as usize]) == 0 {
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
            ui().uiInfo.mapList[n].cinematic = -1;
            ui().uiInfo.mapList[n].levelShot = trap_R_RegisterShaderNoMip(cstr_ptr(va!(
                c!("levelshots/%s_small"),
                ui().uiInfo.mapList[n].mapLoadName
            )));

            if ui().uiInfo.mapCount < MAX_MAPS {
                ui().uiInfo.mapCount += 1;
            } else {
                com_printf!(c!("Too many maps, last one replaced!\n"));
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
        token = COM_ParseExt(&mut p, qtrue);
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

unsafe extern "C-unwind" fn UI_Pause(b: qboolean) {
    if b != 0 {
        // pause the game and set the ui keycatcher
        trap_Cvar_Set(c"cl_paused", c"1");
        trap_Key_SetCatcher(KEYCATCH_UI);
    } else {
        // unpause the game and clear the ui keycatcher
        trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
        trap_Key_ClearStates();
        trap_Cvar_Set(c"cl_paused", c"0");
    }
}

// (UI_OwnerDraw_Width: #ifndef MISSIONPACK, not compiled)

unsafe extern "C-unwind" fn UI_PlayCinematic(name: *const c_char, x: f32, y: f32, w: f32, h: f32) -> c_int {
    trap_CIN_PlayCinematic(cstr_ptr(name), c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h), CIN_loop | CIN_silent)
}

unsafe extern "C-unwind" fn UI_StopCinematic(mut handle: c_int) {
    if handle >= 0 {
        trap_CIN_StopCinematic(handle);
    } else {
        handle = handle.wrapping_abs();
        if handle == UI_MAPCINEMATIC {
            if ixb!(ui().uiInfo.mapList, ui().cv.ui_currentMap.integer).cinematic >= 0 {
                trap_CIN_StopCinematic(ixb!(ui().uiInfo.mapList, ui().cv.ui_currentMap.integer).cinematic);
                ixb!(ui().uiInfo.mapList, ui().cv.ui_currentMap.integer).cinematic = -1;
            }
        } else if handle == UI_NETMAPCINEMATIC {
            if ui().uiInfo.serverStatus.currentServerCinematic >= 0 {
                trap_CIN_StopCinematic(ui().uiInfo.serverStatus.currentServerCinematic);
                ui().uiInfo.serverStatus.currentServerCinematic = -1;
            }
        } else if handle == UI_CLANCINEMATIC {
            let i: c_int = UI_TeamIndexFromName(UI_Cvar_VariableString(c!("ui_teamName")));
            if i >= 0 && i < (ui().uiInfo.teamList.len() as c_int) {
                if ui().uiInfo.teamList[i as usize].cinematic >= 0 {
                    trap_CIN_StopCinematic(ui().uiInfo.teamList[i as usize].cinematic);
                    ui().uiInfo.teamList[i as usize].cinematic = -1;
                }
            }
        }
    }
}

unsafe extern "C-unwind" fn UI_DrawCinematic(handle: c_int, x: f32, y: f32, w: f32, h: f32) {
    trap_CIN_SetExtents(handle, c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h));
    trap_CIN_DrawCinematic(handle);
}

unsafe extern "C-unwind" fn UI_RunCinematicFrame(handle: c_int) {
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

    ui().uiInfo.q3HeadCount = 0;

    // iterate directory of all player models
    numdirs = trap_FS_GetFileList(c"models/players", c"/", &mut dirlist[..2048]);
    dirptr = dirlist.as_mut_ptr();
    i = 0;
    while i < numdirs && ui().uiInfo.q3HeadCount < MAX_PLAYERMODELS {
        dirlen = strlen(dirptr) as c_int;

        if dirlen != 0 && *dirptr.offset((dirlen - 1) as isize) == b'/' as c_char {
            *dirptr.offset((dirlen - 1) as isize) = 0;
        }

        if !(strcmp(dirptr, c!(".")) == 0 || strcmp(dirptr, c!("..")) == 0) {
            // iterate all skin files in directory
            numfiles =
                trap_FS_GetFileList(cstr_ptr(va!(c!("models/players/%s"), dirptr)), c"tga", &mut filelist[..2048]);
            fileptr = filelist.as_mut_ptr();
            j = 0;
            while j < numfiles && ui().uiInfo.q3HeadCount < MAX_PLAYERMODELS {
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
                        com_sprintf!(scratch.as_mut_ptr(), scratch.len() as c_int, dirptr);
                    } else {
                        com_sprintf!(
                            scratch.as_mut_ptr(),
                            scratch.len() as c_int,
                            c!("%s/%s"),
                            dirptr,
                            skinname.as_ptr().add(5)
                        );
                    }
                    dirty = 0;
                    k = 0;
                    while k < ui().uiInfo.q3HeadCount {
                        if Q_stricmp(
                            scratch.as_ptr(),
                            ui().uiInfo.q3HeadNames[ui().uiInfo.q3HeadCount as usize].as_ptr(),
                        ) == 0
                        {
                            dirty = 1;
                            break;
                        }
                        k += 1;
                    }
                    if dirty == 0 {
                        com_sprintf!(
                            ui().uiInfo.q3HeadNames[ui().uiInfo.q3HeadCount as usize].as_mut_ptr(),
                            ui().uiInfo.q3HeadNames[ui().uiInfo.q3HeadCount as usize].len() as c_int,
                            scratch.as_ptr(),
                        );
                        let h = trap_R_RegisterShaderNoMip(cstr_ptr(va!(
                            c!("models/players/%s/%s"),
                            dirptr,
                            skinname.as_ptr()
                        )));
                        ui().uiInfo.q3HeadIcons[ui().uiInfo.q3HeadCount as usize] = h;
                        ui().uiInfo.q3HeadCount += 1;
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
pub unsafe extern "C-unwind" fn _UI_Init(inGameLoad: qboolean) {
    let mut menuSet: *const c_char;
    let start: c_int;

    //uiInfo.inGameLoad = inGameLoad;

    // not in id's C: the QVM's rand() seed is 0 whenever the engine loads
    // it; a native module may stay loaded, so start the sequence again
    // (q3bg's bg_lib.rs)
    srand(0);

    UI_RegisterCvars();
    UI_InitMemory();

    // cache redundant calulations
    trap_GetGlconfig(&mut ui().uiInfo.uiDC.glconfig);

    // for 640x480 virtualized screen
    // 1.0 / 480.0, 1.0 / 640.0 and 640.0 / 480.0 folded
    ui().uiInfo.uiDC.yscale = ui().uiInfo.uiDC.glconfig.vidHeight as f32 * (1.0f64 / 480.0) as f32;
    ui().uiInfo.uiDC.xscale = ui().uiInfo.uiDC.glconfig.vidWidth as f32 * (1.0f64 / 640.0) as f32;
    if ui().uiInfo.uiDC.glconfig.vidWidth.wrapping_mul(480) > ui().uiInfo.uiDC.glconfig.vidHeight.wrapping_mul(640) {
        // wide screen
        ui().uiInfo.uiDC.bias = 0.5
            * (ui().uiInfo.uiDC.glconfig.vidWidth as f32
                - ui().uiInfo.uiDC.glconfig.vidHeight as f32 * (640.0f64 / 480.0) as f32);
    } else {
        // no wide screen
        ui().uiInfo.uiDC.bias = 0.0;
    }

    //UI_Load();
    ui().uiInfo.uiDC.registerShaderNoMip = Some(dc::trap_R_RegisterShaderNoMip);
    ui().uiInfo.uiDC.setColor = Some(UI_SetColor);
    ui().uiInfo.uiDC.drawHandlePic = Some(UI_DrawHandlePic);
    ui().uiInfo.uiDC.drawStretchPic = Some(trap_R_DrawStretchPic);
    ui().uiInfo.uiDC.drawText = Some(Text_Paint);
    ui().uiInfo.uiDC.textWidth = Some(Text_Width);
    ui().uiInfo.uiDC.textHeight = Some(Text_Height);
    ui().uiInfo.uiDC.registerModel = Some(dc::trap_R_RegisterModel);
    ui().uiInfo.uiDC.modelBounds = Some(dc::trap_R_ModelBounds);
    ui().uiInfo.uiDC.fillRect = Some(UI_FillRect);
    ui().uiInfo.uiDC.drawRect = Some(_UI_DrawRect);
    ui().uiInfo.uiDC.drawSides = Some(_UI_DrawSides);
    ui().uiInfo.uiDC.drawTopBottom = Some(_UI_DrawTopBottom);
    ui().uiInfo.uiDC.clearScene = Some(trap_R_ClearScene);
    ui().uiInfo.uiDC.drawSides = Some(_UI_DrawSides);
    ui().uiInfo.uiDC.addRefEntityToScene = Some(dc::trap_R_AddRefEntityToScene);
    ui().uiInfo.uiDC.renderScene = Some(dc::trap_R_RenderScene);
    ui().uiInfo.uiDC.registerFont = Some(dc::trap_R_RegisterFont);
    ui().uiInfo.uiDC.ownerDrawItem = Some(UI_OwnerDraw);
    ui().uiInfo.uiDC.getValue = Some(UI_GetValue);
    ui().uiInfo.uiDC.ownerDrawVisible = Some(UI_OwnerDrawVisible);
    ui().uiInfo.uiDC.runScript = Some(UI_RunMenuScript);
    ui().uiInfo.uiDC.getTeamColor = Some(UI_GetTeamColor);
    ui().uiInfo.uiDC.setCVar = Some(dc::trap_Cvar_Set);
    ui().uiInfo.uiDC.getCVarString = Some(dc::trap_Cvar_VariableStringBuffer);
    ui().uiInfo.uiDC.getCVarValue = Some(dc::trap_Cvar_VariableValue);
    ui().uiInfo.uiDC.drawTextWithCursor = Some(Text_PaintWithCursor);
    ui().uiInfo.uiDC.setOverstrikeMode = Some(dc::trap_Key_SetOverstrikeMode);
    ui().uiInfo.uiDC.getOverstrikeMode = Some(dc::trap_Key_GetOverstrikeMode);
    ui().uiInfo.uiDC.startLocalSound = Some(trap_S_StartLocalSound);
    ui().uiInfo.uiDC.ownerDrawHandleKey = Some(UI_OwnerDrawHandleKey);
    ui().uiInfo.uiDC.feederCount = Some(UI_FeederCount);
    ui().uiInfo.uiDC.feederItemImage = Some(UI_FeederItemImage);
    ui().uiInfo.uiDC.feederItemText = Some(UI_FeederItemText);
    ui().uiInfo.uiDC.feederSelection = Some(UI_FeederSelection);
    ui().uiInfo.uiDC.setBinding = Some(dc::trap_Key_SetBinding);
    ui().uiInfo.uiDC.getBindingBuf = Some(dc::trap_Key_GetBindingBuf);
    ui().uiInfo.uiDC.keynumToStringBuf = Some(dc::trap_Key_KeynumToStringBuf);
    ui().uiInfo.uiDC.executeText = Some(dc::trap_Cmd_ExecuteText);
    ui().uiInfo.uiDC.Error = Some(Com_Error);
    ui().uiInfo.uiDC.Print = Some(Com_Printf);
    ui().uiInfo.uiDC.Pause = Some(UI_Pause);
    ui().uiInfo.uiDC.ownerDrawWidth = Some(UI_OwnerDrawWidth);
    ui().uiInfo.uiDC.registerSound = Some(dc::trap_S_RegisterSound);
    ui().uiInfo.uiDC.startBackgroundTrack = Some(dc::trap_S_StartBackgroundTrack);
    ui().uiInfo.uiDC.stopBackgroundTrack = Some(trap_S_StopBackgroundTrack);
    ui().uiInfo.uiDC.playCinematic = Some(UI_PlayCinematic);
    ui().uiInfo.uiDC.stopCinematic = Some(UI_StopCinematic);
    ui().uiInfo.uiDC.drawCinematic = Some(UI_DrawCinematic);
    ui().uiInfo.uiDC.runCinematicFrame = Some(UI_RunCinematicFrame);

    Init_Display(addr_of_mut!(ui().uiInfo.uiDC));

    String_Init();

    ui().uiInfo.uiDC.cursor = trap_R_RegisterShaderNoMip(c"menu/art/3_cursor2");
    ui().uiInfo.uiDC.whiteShader = trap_R_RegisterShaderNoMip(c"white");

    AssetCache();

    start = trap_Milliseconds();

    ui().uiInfo.teamList.clear();
    ui().uiInfo.characterCount = 0;
    ui().uiInfo.aliasList.clear();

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
        ixb!(ui().uiInfo.mapList, ui().cv.ui_currentMap.integer).mapLoadName,
        ixv!(ui().uiInfo.gameTypes, ui().cv.ui_gameType.integer).gtEnum,
    );

    UI_BuildQ3Model_List();
    UI_LoadBots();

    // sets defaults for ui temp cvars
    ui().uiInfo.effectsColor =
        table_at(&GAMECODE_TO_UI, c_ftoi(trap_Cvar_VariableValue(c"color1")).wrapping_sub(1)).unwrap_or(0);
    ui().uiInfo.currentCrosshair = c_ftoi(trap_Cvar_VariableValue(c"cg_drawCrosshair"));
    trap_Cvar_Set(c"ui_mousePitch", if trap_Cvar_VariableValue(c"m_pitch") >= 0.0 { c"0" } else { c"1" });

    ui().uiInfo.serverStatus.currentServerCinematic = -1;
    ui().uiInfo.previewMovie = -1;

    if trap_Cvar_VariableValue(c"ui_TeamArenaFirstRun") == 0.0 {
        trap_Cvar_Set(c"s_volume", c"0.8");
        trap_Cvar_Set(c"s_musicvolume", c"0.5");
        trap_Cvar_Set(c"ui_TeamArenaFirstRun", c"1");
    }

    trap_Cvar_Register(None, c"debug_protocol", c"", 0);

    trap_Cvar_Set(c"ui_actualNetGameType", cstr_ptr(va!(c!("%d"), ui().cv.ui_netGameType.integer)));
}

/*
=================
UI_KeyEvent
=================
*/
pub unsafe extern "C-unwind" fn _UI_KeyEvent(key: c_int, down: qboolean) {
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
            trap_Cvar_Set(c"cl_paused", c"0");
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
pub unsafe extern "C-unwind" fn _UI_MouseEvent(dx: c_int, dy: c_int) {
    // update mouse screen position
    ui().uiInfo.uiDC.cursorx = ui().uiInfo.uiDC.cursorx.wrapping_add(dx);
    if ui().uiInfo.uiDC.cursorx < 0 {
        ui().uiInfo.uiDC.cursorx = 0;
    } else if ui().uiInfo.uiDC.cursorx > SCREEN_WIDTH {
        ui().uiInfo.uiDC.cursorx = SCREEN_WIDTH;
    }

    ui().uiInfo.uiDC.cursory = ui().uiInfo.uiDC.cursory.wrapping_add(dy);
    if ui().uiInfo.uiDC.cursory < 0 {
        ui().uiInfo.uiDC.cursory = 0;
    } else if ui().uiInfo.uiDC.cursory > SCREEN_HEIGHT {
        ui().uiInfo.uiDC.cursory = SCREEN_HEIGHT;
    }

    if Menu_Count() > 0 {
        //menuDef_t *menu = Menu_GetFocused();
        //Menu_HandleMouseMove(menu, uiInfo.uiDC.cursorx, uiInfo.uiDC.cursory);
        Display_MouseMove(Idx::NONE, ui().uiInfo.uiDC.cursorx, ui().uiInfo.uiDC.cursory);
    }
}

pub unsafe extern "C-unwind" fn UI_LoadNonIngame() {
    let mut menuSet: *const c_char = UI_Cvar_VariableString(c!("ui_menuFiles"));
    if menuSet.is_null() || *menuSet == 0 {
        menuSet = c!("ui/menus.txt");
    }
    UI_LoadMenus(menuSet, qfalse);
    ui().uiInfo.inGameLoad = qfalse;
}

pub unsafe extern "C-unwind" fn _UI_SetActiveMenu(menu: uiMenuCommand_t) {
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
                trap_Cvar_Set(c"cl_paused", c"0");
                Menus_CloseAll();

                return;
            }
            UIMENU_MAIN => {
                //trap_Cvar_Set( "sv_killserver", "1" );
                trap_Key_SetCatcher(KEYCATCH_UI);
                //trap_S_StartLocalSound( trap_S_RegisterSound("sound/misc/menu_background.wav", qfalse) , CHAN_LOCAL_SOUND );
                //trap_S_StartBackgroundTrack("sound/misc/menu_background.wav", NULL);
                if ui().uiInfo.inGameLoad != 0 {
                    UI_LoadNonIngame();
                }
                Menus_CloseAll();
                Menus_ActivateByName(c!("main"));
                trap_Cvar_VariableStringBuffer(c"com_errorMessage", &mut buf);
                if strlen(buf.as_ptr()) != 0 {
                    if ui().cv.ui_singlePlayerActive.integer == 0 {
                        Menus_ActivateByName(c!("error_popmenu"));
                    } else {
                        trap_Cvar_Set(c"com_errorMessage", c"");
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
                if ui().uiInfo.inGameLoad != 0 {
                    UI_LoadNonIngame();
                }
                Menus_CloseAll();
                Menus_ActivateByName(c!("endofgame"));
                //UI_ConfirmMenu( "Bad CD Key", NULL, NeedCDKeyAction );
                return;
            }
            UIMENU_INGAME => {
                trap_Cvar_Set(c"cl_paused", c"1");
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

pub unsafe extern "C-unwind" fn _UI_IsFullscreen() -> qboolean {
    Menus_AnyFullScreenVisible()
}

unsafe fn UI_ReadableSize(buf: *mut c_char, bufsize: c_int, value: c_int) {
    if value > 1024 * 1024 * 1024 {
        // gigs
        com_sprintf!(buf, bufsize, c!("%d"), value / (1024 * 1024 * 1024));
        com_sprintf!(
            buf.add(strlen(buf)),
            bufsize.wrapping_sub(strlen(buf) as c_int),
            c!(".%02d GB"),
            (value % (1024 * 1024 * 1024)).wrapping_mul(100) / (1024 * 1024 * 1024),
        );
    } else if value > 1024 * 1024 {
        // megs
        com_sprintf!(buf, bufsize, c!("%d"), value / (1024 * 1024));
        com_sprintf!(
            buf.add(strlen(buf)),
            bufsize.wrapping_sub(strlen(buf) as c_int),
            c!(".%02d MB"),
            (value % (1024 * 1024)).wrapping_mul(100) / (1024 * 1024),
        );
    } else if value > 1024 {
        // kilos
        com_sprintf!(buf, bufsize, c!("%d KB"), value / 1024);
    } else {
        // bytes
        com_sprintf!(buf, bufsize, c!("%d bytes"), value);
    }
}

// Assumes time is in msec
unsafe fn UI_PrintTime(buf: *mut c_char, bufsize: c_int, mut time: c_int) {
    time /= 1000; // change to seconds

    if time > 3600 {
        // in the hours range
        com_sprintf!(buf, bufsize, c!("%d hr %d min"), time / 3600, (time % 3600) / 60);
    } else if time > 60 {
        // mins
        com_sprintf!(buf, bufsize, c!("%d min %d sec"), time / 60, time % 60);
    } else {
        // secs
        com_sprintf!(buf, bufsize, c!("%d sec"), time);
    }
}

#[allow(unused_variables, unused_assignments)]
pub unsafe extern "C-unwind" fn Text_PaintCenter(
    x: f32,
    y: f32,
    scale: f32,
    color: *mut vec_t,
    text: *const c_char,
    adjust: f32,
) {
    let len: c_int = Text_Width(text, scale, 0);
    Text_Paint(x - (len / 2) as f32, y, scale, color, text, 0.0, 0, ITEM_TEXTSTYLE_SHADOWEDMORE);
}

pub unsafe extern "C-unwind" fn Text_PaintCenter_AutoWrapped(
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

    downloadSize = c_ftoi(trap_Cvar_VariableValue(c"cl_downloadSize"));
    downloadCount = c_ftoi(trap_Cvar_VariableValue(c"cl_downloadCount"));
    downloadTime = c_ftoi(trap_Cvar_VariableValue(c"cl_downloadTime"));

    leftWidth = 320;

    UI_SetColor(colorWhite.as_ptr());
    Text_PaintCenter(centerPoint, yStart + 112.0, scale, colorWhite.as_ptr().cast_mut(), c"Downloading:".as_ptr(), 0.0);
    Text_PaintCenter(
        centerPoint,
        yStart + 192.0,
        scale,
        colorWhite.as_ptr().cast_mut(),
        c"Estimated time left:".as_ptr(),
        0.0,
    );
    Text_PaintCenter(
        centerPoint,
        yStart + 248.0,
        scale,
        colorWhite.as_ptr().cast_mut(),
        c"Transfer rate:".as_ptr(),
        0.0,
    );

    if downloadSize > 0 {
        s = va!(c!("%s (%d%%)"), downloadName, c_div(downloadCount.wrapping_mul(100), downloadSize));
    } else {
        s = downloadName;
    }

    Text_PaintCenter(centerPoint, yStart + 136.0, scale, colorWhite.as_ptr().cast_mut(), s, 0.0);

    UI_ReadableSize(dlSizeBuf.as_mut_ptr(), dlSizeBuf.len() as c_int, downloadCount);
    UI_ReadableSize(totalSizeBuf.as_mut_ptr(), totalSizeBuf.len() as c_int, downloadSize);

    if downloadCount < 4096 || downloadTime == 0 {
        Text_PaintCenter(
            leftWidth as f32,
            yStart + 216.0,
            scale,
            colorWhite.as_ptr().cast_mut(),
            c!("estimating"),
            0.0,
        );
        Text_PaintCenter(
            leftWidth as f32,
            yStart + 160.0,
            scale,
            colorWhite.as_ptr().cast_mut(),
            va!(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
            0.0,
        );
    } else {
        if ui().uiInfo.uiDC.realTime.wrapping_sub(downloadTime) / 1000 != 0 {
            xferRate = c_div(downloadCount, ui().uiInfo.uiDC.realTime.wrapping_sub(downloadTime) / 1000);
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
                n.wrapping_sub(c_div((downloadCount / 1024).wrapping_mul(n), downloadSize / 1024)).wrapping_mul(1000),
            );

            Text_PaintCenter(
                leftWidth as f32,
                yStart + 216.0,
                scale,
                colorWhite.as_ptr().cast_mut(),
                dlTimeBuf.as_ptr(),
                0.0,
            );
            Text_PaintCenter(
                leftWidth as f32,
                yStart + 160.0,
                scale,
                colorWhite.as_ptr().cast_mut(),
                va!(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
                0.0,
            );
        } else {
            Text_PaintCenter(
                leftWidth as f32,
                yStart + 216.0,
                scale,
                colorWhite.as_ptr().cast_mut(),
                c!("estimating"),
                0.0,
            );
            if downloadSize != 0 {
                Text_PaintCenter(
                    leftWidth as f32,
                    yStart + 160.0,
                    scale,
                    colorWhite.as_ptr().cast_mut(),
                    va!(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
                    0.0,
                );
            } else {
                Text_PaintCenter(
                    leftWidth as f32,
                    yStart + 160.0,
                    scale,
                    colorWhite.as_ptr().cast_mut(),
                    va!(c!("(%s copied)"), dlSizeBuf.as_ptr()),
                    0.0,
                );
            }
        }

        if xferRate != 0 {
            Text_PaintCenter(
                leftWidth as f32,
                yStart + 272.0,
                scale,
                colorWhite.as_ptr().cast_mut(),
                va!(c!("%s/Sec"), xferRateBuf.as_ptr()),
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
pub unsafe extern "C-unwind" fn UI_DrawConnectScreen(overlay: qboolean) {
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
    if trap_GetConfigString(CS_SERVERINFO as c_int, &mut info) != 0 {
        Text_PaintCenter(
            centerPoint,
            yStart,
            scale,
            colorWhite.as_ptr().cast_mut(),
            va!(c!("Loading %s"), Info_ValueForKey(info.as_ptr(), c!("mapname"))),
            0.0,
        );
    }

    if Q_stricmp(cstate.servername.as_ptr(), c!("localhost")) == 0 {
        Text_PaintCenter(
            centerPoint,
            yStart + 48.0,
            scale,
            colorWhite.as_ptr().cast_mut(),
            va!(c!("Starting up...")),
            ITEM_TEXTSTYLE_SHADOWEDMORE as f32,
        );
    } else {
        // (strcpy in the C, which overruns text with a long servername:
        // at most 255 characters here)
        let connecting: *const c_char = va!(c!("Connecting to %s"), cstate.servername.as_ptr());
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
            colorWhite.as_ptr().cast_mut(),
            text.as_ptr(),
            ITEM_TEXTSTYLE_SHADOWEDMORE as f32,
        );
    }

    // display global MOTD at bottom
    Text_PaintCenter(
        centerPoint,
        600.0,
        scale,
        colorWhite.as_ptr().cast_mut(),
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
            colorWhite.as_ptr().cast_mut(),
            cstate.messageString.as_ptr(),
            0.0,
        );
    }

    if ui().lastConnState as c_int > cstate.connState as c_int {
        ui().lastLoadingText[0] = 0;
    }
    ui().lastConnState = cstate.connState;

    match cstate.connState {
        CA_CONNECTING => {
            s = va!(c!("Awaiting connection...%i"), cstate.connectPacketCount);
        }
        CA_CHALLENGING => {
            s = va!(c!("Awaiting challenge...%i"), cstate.connectPacketCount);
        }
        CA_CONNECTED => {
            let mut downloadName = [0 as c_char; MAX_INFO_VALUE as usize];

            trap_Cvar_VariableStringBuffer(c"cl_downloadName", &mut downloadName);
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
        Text_PaintCenter(centerPoint, yStart + 80.0, scale, colorWhite.as_ptr().cast_mut(), s, 0.0);
    }

    // password required / connection rejected information goes here
}

/*
================
cvars
================
*/

/// The module's cvars (the C's ui_* vmCvar_t globals), in owned state
/// (UiState::cv).
pub struct UiCvars {
    pub ui_new: vmCvar_t,
    pub ui_debug: vmCvar_t,
    pub ui_initialized: vmCvar_t,
    pub ui_teamArenaFirstRun: vmCvar_t,
    pub ui_ffa_fraglimit: vmCvar_t,
    pub ui_ffa_timelimit: vmCvar_t,
    pub ui_tourney_fraglimit: vmCvar_t,
    pub ui_tourney_timelimit: vmCvar_t,
    pub ui_team_fraglimit: vmCvar_t,
    pub ui_team_timelimit: vmCvar_t,
    pub ui_team_friendly: vmCvar_t,
    pub ui_ctf_capturelimit: vmCvar_t,
    pub ui_ctf_timelimit: vmCvar_t,
    pub ui_ctf_friendly: vmCvar_t,
    pub ui_arenasFile: vmCvar_t,
    pub ui_botsFile: vmCvar_t,
    pub ui_spScores1: vmCvar_t,
    pub ui_spScores2: vmCvar_t,
    pub ui_spScores3: vmCvar_t,
    pub ui_spScores4: vmCvar_t,
    pub ui_spScores5: vmCvar_t,
    pub ui_spAwards: vmCvar_t,
    pub ui_spVideos: vmCvar_t,
    pub ui_spSkill: vmCvar_t,
    pub ui_spSelection: vmCvar_t,
    pub ui_browserMaster: vmCvar_t,
    pub ui_browserGameType: vmCvar_t,
    pub ui_browserSortKey: vmCvar_t,
    pub ui_browserShowFull: vmCvar_t,
    pub ui_browserShowEmpty: vmCvar_t,
    pub ui_brassTime: vmCvar_t,
    pub ui_drawCrosshair: vmCvar_t,
    pub ui_drawCrosshairNames: vmCvar_t,
    pub ui_marks: vmCvar_t,
    pub ui_server1: vmCvar_t,
    pub ui_server2: vmCvar_t,
    pub ui_server3: vmCvar_t,
    pub ui_server4: vmCvar_t,
    pub ui_server5: vmCvar_t,
    pub ui_server6: vmCvar_t,
    pub ui_server7: vmCvar_t,
    pub ui_server8: vmCvar_t,
    pub ui_server9: vmCvar_t,
    pub ui_server10: vmCvar_t,
    pub ui_server11: vmCvar_t,
    pub ui_server12: vmCvar_t,
    pub ui_server13: vmCvar_t,
    pub ui_server14: vmCvar_t,
    pub ui_server15: vmCvar_t,
    pub ui_server16: vmCvar_t,
    pub ui_cdkeychecked: vmCvar_t,
    pub ui_redteam: vmCvar_t,
    pub ui_redteam1: vmCvar_t,
    pub ui_redteam2: vmCvar_t,
    pub ui_redteam3: vmCvar_t,
    pub ui_redteam4: vmCvar_t,
    pub ui_redteam5: vmCvar_t,
    pub ui_blueteam: vmCvar_t,
    pub ui_blueteam1: vmCvar_t,
    pub ui_blueteam2: vmCvar_t,
    pub ui_blueteam3: vmCvar_t,
    pub ui_blueteam4: vmCvar_t,
    pub ui_blueteam5: vmCvar_t,
    pub ui_teamName: vmCvar_t,
    pub ui_dedicated: vmCvar_t,
    pub ui_gameType: vmCvar_t,
    pub ui_netGameType: vmCvar_t,
    pub ui_actualNetGameType: vmCvar_t,
    pub ui_joinGameType: vmCvar_t,
    pub ui_netSource: vmCvar_t,
    pub ui_serverFilterType: vmCvar_t,
    pub ui_opponentName: vmCvar_t,
    pub ui_menuFiles: vmCvar_t,
    pub ui_currentTier: vmCvar_t,
    pub ui_currentMap: vmCvar_t,
    pub ui_currentNetMap: vmCvar_t,
    pub ui_mapIndex: vmCvar_t,
    pub ui_currentOpponent: vmCvar_t,
    pub ui_selectedPlayer: vmCvar_t,
    pub ui_selectedPlayerName: vmCvar_t,
    pub ui_lastServerRefresh_0: vmCvar_t,
    pub ui_lastServerRefresh_1: vmCvar_t,
    pub ui_lastServerRefresh_2: vmCvar_t,
    pub ui_lastServerRefresh_3: vmCvar_t,
    pub ui_singlePlayerActive: vmCvar_t,
    pub ui_scoreAccuracy: vmCvar_t,
    pub ui_scoreImpressives: vmCvar_t,
    pub ui_scoreExcellents: vmCvar_t,
    pub ui_scoreCaptures: vmCvar_t,
    pub ui_scoreDefends: vmCvar_t,
    pub ui_scoreAssists: vmCvar_t,
    pub ui_scoreGauntlets: vmCvar_t,
    pub ui_scoreScore: vmCvar_t,
    pub ui_scorePerfect: vmCvar_t,
    pub ui_scoreTeam: vmCvar_t,
    pub ui_scoreBase: vmCvar_t,
    pub ui_scoreTimeBonus: vmCvar_t,
    pub ui_scoreSkillBonus: vmCvar_t,
    pub ui_scoreShutoutBonus: vmCvar_t,
    pub ui_scoreTime: vmCvar_t,
    pub ui_captureLimit: vmCvar_t,
    pub ui_fragLimit: vmCvar_t,
    pub ui_smallFont: vmCvar_t,
    pub ui_bigFont: vmCvar_t,
    pub ui_findPlayer: vmCvar_t,
    pub ui_Q3Model: vmCvar_t,
    pub ui_hudFiles: vmCvar_t,
    pub ui_recordSPDemo: vmCvar_t,
    pub ui_realCaptureLimit: vmCvar_t,
    pub ui_realWarmUp: vmCvar_t,
    pub ui_serverStatusTimeOut: vmCvar_t,
}

impl UiCvars {
    const fn new() -> UiCvars {
        // SAFETY: vmCvar_t is plain data; all zeros is the C's initial value
        unsafe { std::mem::zeroed() }
    }
}

/// The C's cvarTable: `{ &cvar, "name", "default", flags }`, the cvar by
/// its field of UiCvars.
type CvarField = fn(&mut UiCvars) -> &mut vmCvar_t;

static CVAR_TABLE: [(CvarField, &CStr, &CStr, c_int); 110] = [
    (|c| &mut c.ui_ffa_fraglimit, c"ui_ffa_fraglimit", c"20", CVAR_ARCHIVE),
    (|c| &mut c.ui_ffa_timelimit, c"ui_ffa_timelimit", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_tourney_fraglimit, c"ui_tourney_fraglimit", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_tourney_timelimit, c"ui_tourney_timelimit", c"15", CVAR_ARCHIVE),
    (|c| &mut c.ui_team_fraglimit, c"ui_team_fraglimit", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_team_timelimit, c"ui_team_timelimit", c"20", CVAR_ARCHIVE),
    (|c| &mut c.ui_team_friendly, c"ui_team_friendly", c"1", CVAR_ARCHIVE),
    (|c| &mut c.ui_ctf_capturelimit, c"ui_ctf_capturelimit", c"8", CVAR_ARCHIVE),
    (|c| &mut c.ui_ctf_timelimit, c"ui_ctf_timelimit", c"30", CVAR_ARCHIVE),
    (|c| &mut c.ui_ctf_friendly, c"ui_ctf_friendly", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_arenasFile, c"g_arenasFile", c"", CVAR_INIT | CVAR_ROM),
    (|c| &mut c.ui_botsFile, c"g_botsFile", c"", CVAR_INIT | CVAR_ROM),
    (|c| &mut c.ui_spScores1, c"g_spScores1", c"", CVAR_ARCHIVE | CVAR_ROM),
    (|c| &mut c.ui_spScores2, c"g_spScores2", c"", CVAR_ARCHIVE | CVAR_ROM),
    (|c| &mut c.ui_spScores3, c"g_spScores3", c"", CVAR_ARCHIVE | CVAR_ROM),
    (|c| &mut c.ui_spScores4, c"g_spScores4", c"", CVAR_ARCHIVE | CVAR_ROM),
    (|c| &mut c.ui_spScores5, c"g_spScores5", c"", CVAR_ARCHIVE | CVAR_ROM),
    (|c| &mut c.ui_spAwards, c"g_spAwards", c"", CVAR_ARCHIVE | CVAR_ROM),
    (|c| &mut c.ui_spVideos, c"g_spVideos", c"", CVAR_ARCHIVE | CVAR_ROM),
    (|c| &mut c.ui_spSkill, c"g_spSkill", c"2", CVAR_ARCHIVE),
    (|c| &mut c.ui_spSelection, c"ui_spSelection", c"", CVAR_ROM),
    (|c| &mut c.ui_browserMaster, c"ui_browserMaster", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_browserGameType, c"ui_browserGameType", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_browserSortKey, c"ui_browserSortKey", c"4", CVAR_ARCHIVE),
    (|c| &mut c.ui_browserShowFull, c"ui_browserShowFull", c"1", CVAR_ARCHIVE),
    (|c| &mut c.ui_browserShowEmpty, c"ui_browserShowEmpty", c"1", CVAR_ARCHIVE),
    (|c| &mut c.ui_brassTime, c"cg_brassTime", c"2500", CVAR_ARCHIVE),
    (|c| &mut c.ui_drawCrosshair, c"cg_drawCrosshair", c"4", CVAR_ARCHIVE),
    (|c| &mut c.ui_drawCrosshairNames, c"cg_drawCrosshairNames", c"1", CVAR_ARCHIVE),
    (|c| &mut c.ui_marks, c"cg_marks", c"1", CVAR_ARCHIVE),
    (|c| &mut c.ui_server1, c"server1", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server2, c"server2", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server3, c"server3", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server4, c"server4", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server5, c"server5", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server6, c"server6", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server7, c"server7", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server8, c"server8", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server9, c"server9", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server10, c"server10", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server11, c"server11", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server12, c"server12", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server13, c"server13", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server14, c"server14", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server15, c"server15", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_server16, c"server16", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_cdkeychecked, c"ui_cdkeychecked", c"0", CVAR_ROM),
    (|c| &mut c.ui_new, c"ui_new", c"0", CVAR_TEMP),
    (|c| &mut c.ui_debug, c"ui_debug", c"0", CVAR_TEMP),
    (|c| &mut c.ui_initialized, c"ui_initialized", c"0", CVAR_TEMP),
    (|c| &mut c.ui_teamName, c"ui_teamName", c"Pagans", CVAR_ARCHIVE),
    (|c| &mut c.ui_opponentName, c"ui_opponentName", c"Stroggs", CVAR_ARCHIVE),
    (|c| &mut c.ui_redteam, c"ui_redteam", c"Pagans", CVAR_ARCHIVE),
    (|c| &mut c.ui_blueteam, c"ui_blueteam", c"Stroggs", CVAR_ARCHIVE),
    (|c| &mut c.ui_dedicated, c"ui_dedicated", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_gameType, c"ui_gametype", c"3", CVAR_ARCHIVE),
    (|c| &mut c.ui_joinGameType, c"ui_joinGametype", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_netGameType, c"ui_netGametype", c"3", CVAR_ARCHIVE),
    (|c| &mut c.ui_actualNetGameType, c"ui_actualNetGametype", c"3", CVAR_ARCHIVE),
    (|c| &mut c.ui_redteam1, c"ui_redteam1", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_redteam2, c"ui_redteam2", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_redteam3, c"ui_redteam3", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_redteam4, c"ui_redteam4", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_redteam5, c"ui_redteam5", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_blueteam1, c"ui_blueteam1", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_blueteam2, c"ui_blueteam2", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_blueteam3, c"ui_blueteam3", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_blueteam4, c"ui_blueteam4", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_blueteam5, c"ui_blueteam5", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_netSource, c"ui_netSource", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_menuFiles, c"ui_menuFiles", c"ui/menus.txt", CVAR_ARCHIVE),
    (|c| &mut c.ui_currentTier, c"ui_currentTier", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_currentMap, c"ui_currentMap", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_currentNetMap, c"ui_currentNetMap", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_mapIndex, c"ui_mapIndex", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_currentOpponent, c"ui_currentOpponent", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_selectedPlayer, c"cg_selectedPlayer", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_selectedPlayerName, c"cg_selectedPlayerName", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_lastServerRefresh_0, c"ui_lastServerRefresh_0", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_lastServerRefresh_1, c"ui_lastServerRefresh_1", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_lastServerRefresh_2, c"ui_lastServerRefresh_2", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_lastServerRefresh_3, c"ui_lastServerRefresh_3", c"", CVAR_ARCHIVE),
    (|c| &mut c.ui_singlePlayerActive, c"ui_singlePlayerActive", c"0", 0),
    (|c| &mut c.ui_scoreAccuracy, c"ui_scoreAccuracy", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreImpressives, c"ui_scoreImpressives", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreExcellents, c"ui_scoreExcellents", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreCaptures, c"ui_scoreCaptures", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreDefends, c"ui_scoreDefends", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreAssists, c"ui_scoreAssists", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreGauntlets, c"ui_scoreGauntlets", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreScore, c"ui_scoreScore", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scorePerfect, c"ui_scorePerfect", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreTeam, c"ui_scoreTeam", c"0 to 0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreBase, c"ui_scoreBase", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreTime, c"ui_scoreTime", c"00:00", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreTimeBonus, c"ui_scoreTimeBonus", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreSkillBonus, c"ui_scoreSkillBonus", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_scoreShutoutBonus, c"ui_scoreShutoutBonus", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_fragLimit, c"ui_fragLimit", c"10", 0),
    (|c| &mut c.ui_captureLimit, c"ui_captureLimit", c"5", 0),
    (|c| &mut c.ui_smallFont, c"ui_smallFont", c"0.25", CVAR_ARCHIVE),
    (|c| &mut c.ui_bigFont, c"ui_bigFont", c"0.4", CVAR_ARCHIVE),
    (|c| &mut c.ui_findPlayer, c"ui_findPlayer", c"Sarge", CVAR_ARCHIVE),
    (|c| &mut c.ui_Q3Model, c"ui_q3model", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_hudFiles, c"cg_hudFiles", c"ui/hud.txt", CVAR_ARCHIVE),
    (|c| &mut c.ui_recordSPDemo, c"ui_recordSPDemo", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_teamArenaFirstRun, c"ui_teamArenaFirstRun", c"0", CVAR_ARCHIVE),
    (|c| &mut c.ui_realWarmUp, c"g_warmup", c"20", CVAR_ARCHIVE),
    (|c| &mut c.ui_realCaptureLimit, c"capturelimit", c"8", CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART),
    (|c| &mut c.ui_serverStatusTimeOut, c"ui_serverStatusTimeOut", c"7000", CVAR_ARCHIVE),
];

/*
=================
UI_RegisterCvars
=================
*/
pub unsafe extern "C-unwind" fn UI_RegisterCvars() {
    let cv = &mut ui().cv;
    for (field, name, default, flags) in &CVAR_TABLE {
        trap_Cvar_Register(Some(field(cv)), name, default, *flags);
    }
}

/*
=================
UI_UpdateCvars
=================
*/
pub unsafe extern "C-unwind" fn UI_UpdateCvars() {
    let cv = &mut ui().cv;
    for (field, ..) in &CVAR_TABLE {
        trap_Cvar_Update(field(cv));
    }
}

/*
=================
ArenaServers_StopRefresh
=================
*/
unsafe fn UI_StopServerRefresh() {
    let count: c_int;

    if ui().uiInfo.serverStatus.refreshActive == 0 {
        // not currently refreshing
        return;
    }
    ui().uiInfo.serverStatus.refreshActive = qfalse;
    com_printf!(
        c!("%d servers listed in browser with %d players.\n"),
        ui().uiInfo.serverStatus.numDisplayServers,
        ui().uiInfo.serverStatus.numPlayersOnServers,
    );
    count = trap_LAN_GetServerCount(ui().cv.ui_netSource.integer);
    if count.wrapping_sub(ui().uiInfo.serverStatus.numDisplayServers) > 0 {
        com_printf!(
            c!("%d servers not listed due to packet loss or pings higher than %d\n"),
            count.wrapping_sub(ui().uiInfo.serverStatus.numDisplayServers),
            c_ftoi(trap_Cvar_VariableValue(c"cl_maxPing")),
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

    if ui().uiInfo.serverStatus.refreshActive == 0 {
        return;
    }
    if ui().cv.ui_netSource.integer != AS_FAVORITES {
        if ui().cv.ui_netSource.integer == AS_LOCAL {
            if trap_LAN_GetServerCount(ui().cv.ui_netSource.integer) == 0 {
                wait = qtrue;
            }
        } else {
            if trap_LAN_GetServerCount(ui().cv.ui_netSource.integer) < 0 {
                wait = qtrue;
            }
        }
    }

    if ui().uiInfo.uiDC.realTime < ui().uiInfo.serverStatus.refreshtime {
        if wait != 0 {
            return;
        }
    }

    // if still trying to retrieve pings
    if trap_LAN_UpdateVisiblePings(ui().cv.ui_netSource.integer) {
        ui().uiInfo.serverStatus.refreshtime = ui().uiInfo.uiDC.realTime.wrapping_add(1000);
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
        cstr_ptr(va!(c!("ui_lastServerRefresh_%i"), ui().cv.ui_netSource.integer)),
        cstr_ptr(va!(
            c!("%s-%i, %i at %i:%i"),
            MONTH_ABBREV[q.tm_mon as usize].as_ptr(),
            q.tm_mday,
            1900i32.wrapping_add(q.tm_year),
            q.tm_hour,
            q.tm_min,
        )),
    );

    if full == 0 {
        UI_UpdatePendingPings();
        return;
    }

    ui().uiInfo.serverStatus.refreshActive = qtrue;
    ui().uiInfo.serverStatus.nextDisplayRefresh = ui().uiInfo.uiDC.realTime.wrapping_add(1000);
    // clear number of displayed servers
    ui().uiInfo.serverStatus.numDisplayServers = 0;
    ui().uiInfo.serverStatus.numPlayersOnServers = 0;
    // mark all servers as visible so we store ping updates for them
    trap_LAN_MarkServerVisible(ui().cv.ui_netSource.integer, -1, true);
    // reset all the pings
    trap_LAN_ResetPings(ui().cv.ui_netSource.integer);
    //
    if ui().cv.ui_netSource.integer == AS_LOCAL {
        trap_Cmd_ExecuteText(EXEC_NOW as c_int, c"localservers\n");
        ui().uiInfo.serverStatus.refreshtime = ui().uiInfo.uiDC.realTime.wrapping_add(1000);
        return;
    }

    ui().uiInfo.serverStatus.refreshtime = ui().uiInfo.uiDC.realTime.wrapping_add(5000);
    if ui().cv.ui_netSource.integer == AS_GLOBAL || ui().cv.ui_netSource.integer == AS_MPLAYER {
        if ui().cv.ui_netSource.integer == AS_GLOBAL {
            i = 0;
        } else {
            i = 1;
        }

        ptr = UI_Cvar_VariableString(c!("debug_protocol"));
        if strlen(ptr) != 0 {
            trap_Cmd_ExecuteText(EXEC_NOW as c_int, cstr_ptr(va!(c!("globalservers %d %s full empty\n"), i, ptr)));
        } else {
            trap_Cmd_ExecuteText(
                EXEC_NOW as c_int,
                cstr_ptr(va!(c!("globalservers %d %d full empty\n"), i, c_ftoi(trap_Cvar_VariableValue(c"protocol")),)),
            );
        }
    }
}
