//! code/ui/ui_main.c (missionpack): the Team Arena ui's main file: vmMain,
//! the host of the shared menu code (ui_shared.c, `impl UiHost for
//! UiState`: the C's uiInfo.uiDC callbacks), the owner-draw items, the menu
//! scripts' commands, the server browser, the feeders, the game info
//! parsers, the cvars.
//!
//! The module's state is one `UiState`, entered once per call into the
//! module (`enter`); the functions take it as `ui`. What the file holds:
//! the tables at the top,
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
//! (`at`): handicapValues[20 - h / 5] (a NaN "handicap" makes h INT_MIN);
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
//! (NUM_CROSSHAIRS is ui_shared.h's; not in ui_shared_h.rs, which the
//! cgame shares and whose cg_local.h defines it too.)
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
//! negative) go through `at` / `at_mut`: a read outside the list sees an
//! empty entry, a write is dropped.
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
//! use a string from a menu file as the format; UI_BuildQ3Model_List
//! compares each name with q3HeadNames[q3HeadCount] (the slot being
//! filled), not [k]. (Its Com_sprintf of a directory name as the format is
//! "%s" here.)
//! - UI_GetServerStatusInfo: the status lines are owned strings, so the
//! player number buffer (192 bytes, and the C's Com_Error once it is full)
//! is gone.
//! - UI_GetBotNameByNumber and the other strings the C returns as pointers
//! into a shared buffer (UI_Argv, UI_Cvar_VariableString, the feeder
//! text) are owned strings.
//! - UI_OwnerDraw_Width and ArenaServers_MaxPing are #ifndef MISSIONPACK and
//! not compiled; not ported.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3shared::global::Global;
use q3shared::modules::{ModuleEntry, UiExports};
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
/// functions' statics, and ui_shared.c's (`sh`, with the display
/// context's data: the C's uiInfo.uiDC). It is the host of ui_shared
/// ([`UiHost`], below): ui_shared's functions take it as their `dc`.
pub struct UiState {
    /// ui_shared.c's statics and the display context's data (uiInfo.uiDC)
    pub sh: UiShared,
    pub uiInfo: uiInfo_t,
    pub cv: UiCvars,
    // _UI_Refresh's
    refreshIndex: c_int,
    previousTimes: [c_int; UI_FPS_FRAMES as usize],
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
    feederLastColumn: c_int,
    feederLastTime: c_int,
    /// UI_FeederSelection's
    selectionInfo: [c_char; MAX_STRING_CHARS as usize],
    lastConnState: connstate_t,
    lastLoadingText: [c_char; MAX_INFO_VALUE as usize],
    // ui_gameinfo.c: the info strings (their count is the C's ui_numBots
    // and ui_numArenas)
    pub(crate) ui_botInfos: Vec<CString>,
    pub(crate) ui_arenaInfos: Vec<CString>,
    // ui_players.c
    pub(crate) dp_realtime: c_int,
    pub(crate) jumpHeight: f32,
    pub(crate) weaponChangeSound: sfxHandle_t,
}

impl UiState {
    fn new() -> UiState {
        UiState {
            sh: UiShared::new(),
            uiInfo: uiInfo_t::new(),
            cv: UiCvars::new(),
            refreshIndex: 0,
            previousTimes: [0; UI_FPS_FRAMES as usize],
            updateModel: qtrue,
            q3Model: qfalse,
            playerModelInfo: q3zero::zeroed(),
            updateOpponentModel: qtrue,
            opponentInfo: q3zero::zeroed(),
            headCountInit: 0,
            numinvisible: 0,
            findNumFound: 0,
            findNumTimeOuts: 0,
            feederInfo: [0; MAX_STRING_CHARS as usize],
            feederLastColumn: -1,
            feederLastTime: 0,
            selectionInfo: [0; MAX_STRING_CHARS as usize],
            lastConnState: 0,
            lastLoadingText: [0; MAX_INFO_VALUE as usize],
            ui_botInfos: Vec::new(),
            ui_arenaInfos: Vec::new(),
            dp_realtime: 0,
            jumpHeight: 0.0,
            weaponChangeSound: 0,
        }
    }

    /// The pool string `p` names (String_Alloc's result); "" for NULL (the
    /// C's NULL would crash where this is used)
    pub fn ps(&self, p: Option<PStr>) -> &CStr {
        p.map_or(c"", |p| self.sh.str(p))
    }

    /// The pool string `p` names, None for NULL
    pub fn pstr(&self, p: Option<PStr>) -> Option<&CStr> {
        p.map(|p| self.sh.str(p))
    }

    /// The pool string `p` names, as printf's %s prints a NULL: "(null)"
    pub fn pn(&self, p: Option<PStr>) -> &CStr {
        p.map_or(c"(null)", |p| self.sh.str(p))
    }
}

// The module's state, created at the first entry (ui_shared's state is not
// a constant). Each UiExports method enters it once ([`enter`]); the
// engine does not call into the module while the module calls it (the
// ui calls no trap that draws a frame), so a second entry panics.
q3shared::global!(static UI: Option<Box<UiState>> = None;);

/// What an engine entry holds: the module's state, exclusive until dropped.
pub struct Entry(q3core::global::Entered<'static, Option<Box<UiState>>>);

impl std::ops::Deref for Entry {
    type Target = UiState;
    fn deref(&self) -> &UiState {
        self.0.as_deref().expect("entered")
    }
}
impl std::ops::DerefMut for Entry {
    fn deref_mut(&mut self) -> &mut UiState {
        self.0.as_deref_mut().expect("entered")
    }
}

/// The state at an entry point (an engine call into the module).
#[track_caller]
pub fn enter() -> Entry {
    let mut g = UI.enter();
    if g.is_none() {
        *g = Some(Box::new(UiState::new()));
    }
    Entry(g)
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
/// outside it, where [`at`] gives a zeroed entry.
fn table_at<T: Copy>(a: &[T], i: c_int) -> Option<T> {
    usize::try_from(i).ok().and_then(|i| a.get(i)).copied()
}

/// A string of a constant table by an unchecked index: None (NULL) outside it.
fn str_at<'a>(a: &[&'a CStr], i: c_int) -> Option<&'a CStr> {
    table_at(a, i)
}

/// `a[i]` where the C indexes without a bound: an index outside the array
/// (undefined in the C), or past the end of a list (an entry the C has not
/// filled, or one left from a longer list before), gives a zeroed entry,
/// so a read sees an empty entry (NULL strings, 0 handles) (see the module
/// doc).
fn at<T: Copy + Default>(a: &[T], i: c_int) -> T {
    usize::try_from(i).ok().and_then(|i| a.get(i)).copied().unwrap_or_default()
}

/// `a[i]` as a place for an index the C does not check: None outside the
/// array, where a write is dropped (see the module doc).
fn at_mut<T>(a: &mut [T], i: c_int) -> Option<&mut T> {
    usize::try_from(i).ok().and_then(|i| a.get_mut(i))
}

/// vmMain: the client's calls into the module (q3shared's UiExports).
struct UiModule;

impl UiExports for UiModule {
    fn GetApiVersion(&self) -> c_int {
        UI_API_VERSION
    }
    fn Init(&self, inGameLoad: bool) {
        _UI_Init(&mut enter(), inGameLoad as qboolean)
    }
    fn Shutdown(&self) {
        _UI_Shutdown(&mut enter())
    }
    fn KeyEvent(&self, key: c_int, down: bool) {
        _UI_KeyEvent(&mut enter(), key, down as qboolean)
    }
    fn MouseEvent(&self, dx: c_int, dy: c_int) {
        _UI_MouseEvent(&mut enter(), dx, dy)
    }
    fn Refresh(&self, realtime: c_int) {
        _UI_Refresh(&mut enter(), realtime)
    }
    fn IsFullscreen(&self) -> bool {
        _UI_IsFullscreen(&mut enter()) != 0
    }
    fn SetActiveMenu(&self, menu: uiMenuCommand_t) {
        _UI_SetActiveMenu(&mut enter(), menu)
    }
    fn ConsoleCommand(&self, realTime: c_int) -> bool {
        UI_ConsoleCommand(&mut enter(), realTime) != 0
    }
    fn DrawConnectScreen(&self, overlay: bool) {
        UI_DrawConnectScreen(&mut enter(), overlay as qboolean)
    }
    fn HasUniqueCDKey(&self) -> bool {
        // mod authors need to observe this
        true // bk010117 - change this to qfalse for mods!
    }
}

/// How the engine enters the module (q3platform's native_module!)
pub const ENTRY: ModuleEntry = ModuleEntry::Ui { set_imports: super::ui_syscalls::set_imports, exports: &UiModule };

// ui_shared.h's (not in ui_shared_h.rs, which the cgame shares: cg_local.h
// defines it too)
const NUM_CROSSHAIRS: c_int = 10;

pub fn AssetCache(ui: &mut UiState) {
    //if (Assets.textFont == NULL) {
    //}
    //Assets.background = trap_R_RegisterShaderNoMip( ASSET_BACKGROUND );
    //Com_Printf("Menu Size: %i bytes\n", sizeof(Menus));
    let a = &mut ui.sh.DC.Assets;
    a.gradientBar = trap_R_RegisterShaderNoMip(cstr_lit(ASSET_GRADIENTBAR));
    a.fxBasePic = trap_R_RegisterShaderNoMip(cstr_lit(ART_FX_BASE));
    a.fxPic[0] = trap_R_RegisterShaderNoMip(cstr_lit(ART_FX_RED));
    a.fxPic[1] = trap_R_RegisterShaderNoMip(cstr_lit(ART_FX_YELLOW));
    a.fxPic[2] = trap_R_RegisterShaderNoMip(cstr_lit(ART_FX_GREEN));
    a.fxPic[3] = trap_R_RegisterShaderNoMip(cstr_lit(ART_FX_TEAL));
    a.fxPic[4] = trap_R_RegisterShaderNoMip(cstr_lit(ART_FX_BLUE));
    a.fxPic[5] = trap_R_RegisterShaderNoMip(cstr_lit(ART_FX_CYAN));
    a.fxPic[6] = trap_R_RegisterShaderNoMip(cstr_lit(ART_FX_WHITE));
    a.scrollBar = trap_R_RegisterShaderNoMip(cstr_lit(ASSET_SCROLLBAR));
    a.scrollBarArrowDown = trap_R_RegisterShaderNoMip(cstr_lit(ASSET_SCROLLBAR_ARROWDOWN));
    a.scrollBarArrowUp = trap_R_RegisterShaderNoMip(cstr_lit(ASSET_SCROLLBAR_ARROWUP));
    a.scrollBarArrowLeft = trap_R_RegisterShaderNoMip(cstr_lit(ASSET_SCROLLBAR_ARROWLEFT));
    a.scrollBarArrowRight = trap_R_RegisterShaderNoMip(cstr_lit(ASSET_SCROLLBAR_ARROWRIGHT));
    a.scrollBarThumb = trap_R_RegisterShaderNoMip(cstr_lit(ASSET_SCROLL_THUMB));
    a.sliderBar = trap_R_RegisterShaderNoMip(cstr_lit(ASSET_SLIDER_BAR));
    a.sliderThumb = trap_R_RegisterShaderNoMip(cstr_lit(ASSET_SLIDER_THUMB));

    let mut n = 0;
    while n < NUM_CROSSHAIRS {
        a.crosshairShader[n as usize] = trap_R_RegisterShaderNoMip(&va!(c"gfx/2d/crosshair%c", b'a' as c_int + n));
        n += 1;
    }

    ui.uiInfo.newHighScoreSound = trap_S_RegisterSound(c"sound/feedback/voc_newhighscore.wav", false);
}

/// ui_shared.h's asset names are NUL-terminated byte strings
fn cstr_lit(b: &'static [u8]) -> &'static CStr {
    CStr::from_bytes_with_nul(b).expect("a NUL-terminated name")
}

pub fn _UI_DrawSides(ui: &UiState, mut x: f32, mut y: f32, mut w: f32, mut h: f32, mut size: f32) {
    UI_AdjustFrom640(ui, &mut x, &mut y, &mut w, &mut h);
    size *= ui.sh.DC.xscale;
    trap_R_DrawStretchPic(x, y, size, h, 0.0, 0.0, 0.0, 0.0, ui.sh.DC.whiteShader);
    trap_R_DrawStretchPic(x + w - size, y, size, h, 0.0, 0.0, 0.0, 0.0, ui.sh.DC.whiteShader);
}

pub fn _UI_DrawTopBottom(ui: &UiState, mut x: f32, mut y: f32, mut w: f32, mut h: f32, mut size: f32) {
    UI_AdjustFrom640(ui, &mut x, &mut y, &mut w, &mut h);
    size *= ui.sh.DC.yscale;
    trap_R_DrawStretchPic(x, y, w, size, 0.0, 0.0, 0.0, 0.0, ui.sh.DC.whiteShader);
    trap_R_DrawStretchPic(x, y + h - size, w, size, 0.0, 0.0, 0.0, 0.0, ui.sh.DC.whiteShader);
}
/*
================
UI_DrawRect

Coordinates are 640*480 virtual values
=================
*/
pub fn _UI_DrawRect(ui: &UiState, x: f32, y: f32, width: f32, height: f32, size: f32, color: &vec4_t) {
    trap_R_SetColor(Some(color));

    _UI_DrawTopBottom(ui, x, y, width, height, size);
    _UI_DrawSides(ui, x, y, width, height, size);

    trap_R_SetColor(None);
}

/// `font->glyphs[(int)c]`; a negative index (a byte from 0x80 up, read
/// before the array in the C) gives an all-zero glyph (see the module doc).
#[inline]
fn UI_GlyphFor(font: &fontInfo_t, c: c_char) -> glyphInfo_t {
    if (c as c_int) < 0 {
        return glyphInfo_t::default();
    }
    font.glyphs[c as c_int as usize]
}

/// The font the scale picks (the text painters' choice)
fn UI_FontFor(ui: &UiState, scale: f32, big_strict: bool) -> &fontInfo_t {
    if scale <= ui.cv.ui_smallFont.value {
        &ui.sh.DC.Assets.smallFont
    } else if (big_strict && scale > ui.cv.ui_bigFont.value) || (!big_strict && scale >= ui.cv.ui_bigFont.value) {
        &ui.sh.DC.Assets.bigFont
    } else {
        &ui.sh.DC.Assets.textFont
    }
}

/// `text[i]`: the character, 0 at the end
#[inline]
fn ch(text: &[c_char], i: usize) -> c_char {
    text.get(i).copied().unwrap_or(0)
}

pub fn Text_Width(ui: &UiState, text: Option<&CStr>, scale: f32, limit: c_int) -> c_int {
    Text_WidthC(ui, text.map(chars).as_deref(), scale, limit)
}

/// Text_Width of the text's characters (up to the first NUL)
fn Text_WidthC(ui: &UiState, text: Option<&[c_char]>, scale: f32, limit: c_int) -> c_int {
    let font = UI_FontFor(ui, scale, false);
    let useScale = scale * font.glyphScale;
    let mut out: f32 = 0.0;
    if let Some(text) = text {
        let text = &text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())];
        let mut len = text.len() as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        let mut s = 0usize;
        let mut count: c_int = 0;
        while ch(text, s) != 0 && count < len {
            if Q_IsColorString(&text[s..]) {
                s += 2;
                continue;
            } else {
                let glyph = UI_GlyphFor(font, text[s]);
                out += glyph.xSkip as f32;
                s += 1;
                count += 1;
            }
        }
    }
    c_ftoi(out * useScale)
}

pub fn Text_Height(ui: &UiState, text: Option<&CStr>, scale: f32, limit: c_int) -> c_int {
    let font = UI_FontFor(ui, scale, false);
    let useScale = scale * font.glyphScale;
    let mut max: f32 = 0.0;
    if let Some(text) = text {
        let text = &chars(text);
        let mut len = text.len() as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        let mut s = 0usize;
        let mut count: c_int = 0;
        while ch(text, s) != 0 && count < len {
            if Q_IsColorString(&text[s..]) {
                s += 2;
                continue;
            } else {
                let glyph = UI_GlyphFor(font, text[s]); // TTimo: FIXME: getting nasty warnings without the cast, hopefully this doesn't break the VM build
                if max < glyph.height as f32 {
                    max = glyph.height as f32;
                }
                s += 1;
                count += 1;
            }
        }
    }
    c_ftoi(max * useScale)
}

pub fn Text_PaintChar(
    ui: &UiState,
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
    UI_AdjustFrom640(ui, &mut x, &mut y, &mut w, &mut h);
    trap_R_DrawStretchPic(x, y, w, h, s, t, s2, t2, hShader);
}

/// The glyph's picture at x, y
fn Text_PaintGlyph(ui: &UiState, x: f32, y: f32, useScale: f32, glyph: &glyphInfo_t) {
    Text_PaintChar(
        ui,
        x,
        y,
        glyph.imageWidth as f32,
        glyph.imageHeight as f32,
        useScale,
        glyph.s,
        glyph.t,
        glyph.s2,
        glyph.t2,
        glyph.glyph,
    );
}

pub fn Text_Paint(
    ui: &UiState,
    mut x: f32,
    y: f32,
    scale: f32,
    color: &vec4_t,
    text: Option<&CStr>,
    adjust: f32,
    limit: c_int,
    style: c_int,
) {
    let mut newColor: vec4_t;
    let font = UI_FontFor(ui, scale, false);
    let useScale = scale * font.glyphScale;
    if let Some(text) = text {
        let text = &chars(text);
        let mut s = 0usize;
        trap_R_SetColor(Some(color));
        newColor = *color;
        let mut len = text.len() as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        let mut count: c_int = 0;
        while ch(text, s) != 0 && count < len {
            let glyph = UI_GlyphFor(font, text[s]); // TTimo: FIXME: getting nasty warnings without the cast, hopefully this doesn't break the VM build
                                                    //int yadj = Assets.textFont.glyphs[text[i]].bottom + Assets.textFont.glyphs[text[i]].top;
                                                    //float yadj = scale * (Assets.textFont.glyphs[text[i]].imageHeight - Assets.textFont.glyphs[text[i]].height);
            if Q_IsColorString(&text[s..]) {
                newColor = g_color_table[ColorIndex(ch(text, s + 1) as c_int) as usize];
                newColor[3] = color[3];
                trap_R_SetColor(Some(&newColor));
                s += 2;
                continue;
            } else {
                let yadj: f32 = useScale * glyph.top as f32;
                if style == ITEM_TEXTSTYLE_SHADOWED || style == ITEM_TEXTSTYLE_SHADOWEDMORE {
                    let ofs: c_int = if style == ITEM_TEXTSTYLE_SHADOWED { 1 } else { 2 };
                    // colorBlack with newColor's alpha (the C set colorBlack[3], then reset it)
                    let mut black = colorBlack;
                    black[3] = newColor[3];
                    trap_R_SetColor(Some(&black));
                    Text_PaintGlyph(ui, x + ofs as f32, y - yadj + ofs as f32, useScale, &glyph);
                    trap_R_SetColor(Some(&newColor));
                }
                Text_PaintGlyph(ui, x, y - yadj, useScale, &glyph);

                x += (glyph.xSkip as f32 * useScale) + adjust;
                s += 1;
                count += 1;
            }
        }
        trap_R_SetColor(None);
    }
}

pub fn Text_PaintWithCursor(
    ui: &UiState,
    mut x: f32,
    y: f32,
    scale: f32,
    color: &vec4_t,
    text: Option<&CStr>,
    cursorPos: c_int,
    cursor: c_char,
    limit: c_int,
    style: c_int,
) {
    let mut newColor: vec4_t;
    let mut yadj: f32;
    let font = UI_FontFor(ui, scale, false);
    let useScale = scale * font.glyphScale;
    if let Some(text) = text {
        let text = &chars(text);
        let mut s = 0usize;
        trap_R_SetColor(Some(color));
        newColor = *color;
        let mut len = text.len() as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        let mut count: c_int = 0;
        let glyph2 = UI_GlyphFor(font, cursor); // bk001206 - possible signed char
        while ch(text, s) != 0 && count < len {
            let glyph = UI_GlyphFor(font, text[s]); // TTimo: FIXME: getting nasty warnings without the cast, hopefully this doesn't break the VM build
                                                    //int yadj = Assets.textFont.glyphs[text[i]].bottom + Assets.textFont.glyphs[text[i]].top;
                                                    //float yadj = scale * (Assets.textFont.glyphs[text[i]].imageHeight - Assets.textFont.glyphs[text[i]].height);
            if Q_IsColorString(&text[s..]) {
                newColor = g_color_table[ColorIndex(ch(text, s + 1) as c_int) as usize];
                newColor[3] = color[3];
                trap_R_SetColor(Some(&newColor));
                s += 2;
                continue;
            } else {
                yadj = useScale * glyph.top as f32;
                if style == ITEM_TEXTSTYLE_SHADOWED || style == ITEM_TEXTSTYLE_SHADOWEDMORE {
                    let ofs: c_int = if style == ITEM_TEXTSTYLE_SHADOWED { 1 } else { 2 };
                    // colorBlack with newColor's alpha (the C set colorBlack[3], then reset it)
                    let mut black = colorBlack;
                    black[3] = newColor[3];
                    trap_R_SetColor(Some(&black));
                    Text_PaintGlyph(ui, x + ofs as f32, y - yadj + ofs as f32, useScale, &glyph);
                    trap_R_SetColor(Some(&newColor));
                }
                Text_PaintGlyph(ui, x, y - yadj, useScale, &glyph);

                yadj = useScale * glyph2.top as f32;
                if count == cursorPos && ((ui.sh.DC.realTime / BLINK_DIVISOR) & 1) == 0 {
                    Text_PaintGlyph(ui, x, y - yadj, useScale, &glyph2);
                }

                x += glyph.xSkip as f32 * useScale;
                s += 1;
                count += 1;
            }
        }
        // need to paint cursor at end of text
        if cursorPos == len && ((ui.sh.DC.realTime / BLINK_DIVISOR) & 1) == 0 {
            yadj = useScale * glyph2.top as f32;
            Text_PaintGlyph(ui, x, y - yadj, useScale, &glyph2);
        }

        trap_R_SetColor(None);
    }
}

fn Text_Paint_Limit(
    ui: &UiState,
    maxX: &mut f32,
    mut x: f32,
    y: f32,
    scale: f32,
    color: &vec4_t,
    text: Option<&[c_char]>,
    adjust: f32,
    limit: c_int,
) {
    let mut newColor: vec4_t;
    if let Some(text) = text {
        // (the string in the buffer)
        let text = &text[..strlen_c(text)];
        let mut s = 0usize;
        let max: f32 = *maxX;
        let font = UI_FontFor(ui, scale, true);
        let useScale = scale * font.glyphScale;
        trap_R_SetColor(Some(color));
        let mut len = text.len() as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        let mut count: c_int = 0;
        while ch(text, s) != 0 && count < len {
            let glyph = UI_GlyphFor(font, text[s]); // TTimo: FIXME: getting nasty warnings without the cast, hopefully this doesn't break the VM build
            if Q_IsColorString(&text[s..]) {
                newColor = g_color_table[ColorIndex(ch(text, s + 1) as c_int) as usize];
                newColor[3] = color[3];
                trap_R_SetColor(Some(&newColor));
                s += 2;
                continue;
            } else {
                let yadj: f32 = useScale * glyph.top as f32;
                if Text_WidthC(ui, Some(&text[s..]), useScale, 1) as f32 + x > max {
                    *maxX = 0.0;
                    break;
                }
                Text_PaintGlyph(ui, x, y - yadj, useScale, &glyph);
                x += (glyph.xSkip as f32 * useScale) + adjust;
                *maxX = x;
                count += 1;
                s += 1;
            }
        }
        trap_R_SetColor(None);
    }
}

pub fn UI_ShowPostGame(ui: &mut UiState, newHigh: qboolean) {
    trap_Cvar_Set(c"cg_cameraOrbit", c"0");
    trap_Cvar_Set(c"cg_thirdPerson", c"0");
    trap_Cvar_Set(c"sv_killserver", c"1");
    ui.uiInfo.soundHighScore = newHigh;
    _UI_SetActiveMenu(ui, UIMENU_POSTGAME);
}
/*
=================
_UI_Refresh
=================
*/

const UI_FPS_FRAMES: c_int = 4;
pub fn _UI_Refresh(ui: &mut UiState, realtime: c_int) {
    //if ( !( trap_Key_GetCatcher() & KEYCATCH_UI ) ) {
    //	return;
    //}

    ui.sh.DC.frameTime = realtime.wrapping_sub(ui.sh.DC.realTime);
    ui.sh.DC.realTime = realtime;

    let frameTime = ui.sh.DC.frameTime;
    if let Some(t) = at_mut(&mut ui.previousTimes, ui.refreshIndex % UI_FPS_FRAMES) {
        *t = frameTime;
    }
    ui.refreshIndex = ui.refreshIndex.wrapping_add(1);
    if ui.refreshIndex > UI_FPS_FRAMES {
        let mut i: c_int;
        let mut total: c_int;
        // average multiple frames together to smooth changes out a bit
        total = 0;
        i = 0;
        while i < UI_FPS_FRAMES {
            total = total.wrapping_add(ui.previousTimes[i as usize]);
            i += 1;
        }
        if total == 0 {
            total = 1;
        }
        ui.sh.DC.FPS = c_div(1000 * UI_FPS_FRAMES, total) as f32;
    }

    UI_UpdateCvars(ui);

    if Menu_Count(ui) > 0 {
        // paint all the menus
        Menu_PaintAll(ui);
        // refresh server browser list
        UI_DoServerRefresh(ui);
        // refresh server status
        UI_BuildServerStatus(ui, qfalse);
        // refresh find player list
        UI_BuildFindPlayerList(ui, qfalse);
    }

    // draw cursor
    UI_SetColor(None);
    if Menu_Count(ui) > 0 {
        UI_DrawHandlePic(
            ui,
            (ui.sh.DC.cursorx - 16) as f32,
            (ui.sh.DC.cursory - 16) as f32,
            32.0,
            32.0,
            ui.sh.DC.Assets.cursor,
        );
    }

    // (the #ifndef NDEBUG debug block: the module is built with NDEBUG)
}

/*
=================
_UI_Shutdown
=================
*/
pub fn _UI_Shutdown(_ui: &mut UiState) {
    trap_LAN_SaveCachedServers();
}

/// The menu file's text, NUL-terminated (the C's static buffer); None if
/// it is not there or too large.
pub fn GetMenuBuffer(filename: &CStr) -> Option<Vec<c_char>> {
    let len: c_int;
    let mut f: fileHandle_t = 0;

    len = trap_FS_FOpenFile(filename, Some(&mut f), FS_READ);
    if f == 0 {
        trap_Print(&va!(c"^1menu file not found: %s, using default\n", filename));
        return None;
    }
    if len >= MAX_MENUFILE {
        trap_Print(&va!(c"^1menu file too large: %s is %i, max allowed is %i", filename, len, MAX_MENUFILE));
        trap_FS_FCloseFile(f);
        return None;
    }

    let mut buf: Vec<c_char> = vec![0; len as usize + 1];
    with_bytes_mut(&mut buf[..len as usize], |b| trap_FS_Read(b, f));
    trap_FS_FCloseFile(f);
    //COM_Compress(buf);
    Some(buf)
}

pub fn Asset_Parse(ui: &mut UiState, handle: c_int) -> qboolean {
    let mut token: pc_token_t = q3zero::zeroed();
    let mut tempStr: Option<PStr> = None;

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if Q_stricmp(&cstr(&token.string), c"{") != 0 {
        return qfalse;
    }

    loop {
        token = q3zero::zeroed();

        if trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }

        if Q_stricmp(&cstr(&token.string), c"}") == 0 {
            return qtrue;
        }

        // font
        if Q_stricmp(&cstr(&token.string), c"font") == 0 {
            let mut pointSize: c_int = 0;
            if PC_String_Parse(ui, handle, &mut tempStr) == 0 || PC_Int_Parse(ui, handle, &mut pointSize) == 0 {
                return qfalse;
            }
            let name = ui.ps(tempStr).to_owned();
            trap_R_RegisterFont(&name, pointSize, &mut ui.sh.DC.Assets.textFont);
            ui.sh.DC.Assets.fontRegistered = qtrue;
            continue;
        }

        if Q_stricmp(&cstr(&token.string), c"smallFont") == 0 {
            let mut pointSize: c_int = 0;
            if PC_String_Parse(ui, handle, &mut tempStr) == 0 || PC_Int_Parse(ui, handle, &mut pointSize) == 0 {
                return qfalse;
            }
            let name = ui.ps(tempStr).to_owned();
            trap_R_RegisterFont(&name, pointSize, &mut ui.sh.DC.Assets.smallFont);
            continue;
        }

        if Q_stricmp(&cstr(&token.string), c"bigFont") == 0 {
            let mut pointSize: c_int = 0;
            if PC_String_Parse(ui, handle, &mut tempStr) == 0 || PC_Int_Parse(ui, handle, &mut pointSize) == 0 {
                return qfalse;
            }
            let name = ui.ps(tempStr).to_owned();
            trap_R_RegisterFont(&name, pointSize, &mut ui.sh.DC.Assets.bigFont);
            continue;
        }

        // gradientbar
        if Q_stricmp(&cstr(&token.string), c"gradientbar") == 0 {
            if PC_String_Parse(ui, handle, &mut tempStr) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.gradientBar = trap_R_RegisterShaderNoMip(ui.ps(tempStr));
            continue;
        }

        // enterMenuSound
        if Q_stricmp(&cstr(&token.string), c"menuEnterSound") == 0 {
            if PC_String_Parse(ui, handle, &mut tempStr) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.menuEnterSound = trap_S_RegisterSound(ui.ps(tempStr), false);
            continue;
        }

        // exitMenuSound
        if Q_stricmp(&cstr(&token.string), c"menuExitSound") == 0 {
            if PC_String_Parse(ui, handle, &mut tempStr) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.menuExitSound = trap_S_RegisterSound(ui.ps(tempStr), false);
            continue;
        }

        // itemFocusSound
        if Q_stricmp(&cstr(&token.string), c"itemFocusSound") == 0 {
            if PC_String_Parse(ui, handle, &mut tempStr) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.itemFocusSound = trap_S_RegisterSound(ui.ps(tempStr), false);
            continue;
        }

        // menuBuzzSound
        if Q_stricmp(&cstr(&token.string), c"menuBuzzSound") == 0 {
            if PC_String_Parse(ui, handle, &mut tempStr) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.menuBuzzSound = trap_S_RegisterSound(ui.ps(tempStr), false);
            continue;
        }

        if Q_stricmp(&cstr(&token.string), c"cursor") == 0 {
            let mut cursorStr = ui.sh.DC.Assets.cursorStr;
            if PC_String_Parse(ui, handle, &mut cursorStr) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.cursorStr = cursorStr;
            ui.sh.DC.Assets.cursor = trap_R_RegisterShaderNoMip(ui.ps(cursorStr));
            continue;
        }

        if Q_stricmp(&cstr(&token.string), c"fadeClamp") == 0 {
            let mut v = ui.sh.DC.Assets.fadeClamp;
            if PC_Float_Parse(ui, handle, &mut v) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.fadeClamp = v;
            continue;
        }

        if Q_stricmp(&cstr(&token.string), c"fadeCycle") == 0 {
            let mut v = ui.sh.DC.Assets.fadeCycle;
            if PC_Int_Parse(ui, handle, &mut v) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.fadeCycle = v;
            continue;
        }

        if Q_stricmp(&cstr(&token.string), c"fadeAmount") == 0 {
            let mut v = ui.sh.DC.Assets.fadeAmount;
            if PC_Float_Parse(ui, handle, &mut v) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.fadeAmount = v;
            continue;
        }

        if Q_stricmp(&cstr(&token.string), c"shadowX") == 0 {
            let mut v = ui.sh.DC.Assets.shadowX;
            if PC_Float_Parse(ui, handle, &mut v) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.shadowX = v;
            continue;
        }

        if Q_stricmp(&cstr(&token.string), c"shadowY") == 0 {
            let mut v = ui.sh.DC.Assets.shadowY;
            if PC_Float_Parse(ui, handle, &mut v) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.shadowY = v;
            continue;
        }

        if Q_stricmp(&cstr(&token.string), c"shadowColor") == 0 {
            let mut v = ui.sh.DC.Assets.shadowColor;
            if PC_Color_Parse(ui, handle, &mut v) == 0 {
                return qfalse;
            }
            ui.sh.DC.Assets.shadowColor = v;
            ui.sh.DC.Assets.shadowFadeClamp = ui.sh.DC.Assets.shadowColor[3];
            continue;
        }
    }
}

pub fn UI_Report(ui: &mut UiState) {
    String_Report(ui);
    //Font_Report();
}

pub fn UI_ParseMenu(ui: &mut UiState, menuFile: &CStr) {
    let handle: c_int;
    let mut token: pc_token_t;

    com_printf!(c"Parsing menu file:%s\n", menuFile);

    handle = trap_PC_LoadSource(menuFile);
    if handle == 0 {
        return;
    }

    loop {
        token = q3zero::zeroed();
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

        if Q_stricmp(&cstr(&token.string), c"assetGlobalDef") == 0 {
            if Asset_Parse(ui, handle) != 0 {
                continue;
            } else {
                break;
            }
        }

        if Q_stricmp(&cstr(&token.string), c"menudef") == 0 {
            // start a new menu
            Menu_New(ui, handle);
        }
    }
    trap_PC_FreeSource(handle);
}

pub fn Load_Menu(ui: &mut UiState, handle: c_int) -> qboolean {
    let mut token: pc_token_t = q3zero::zeroed();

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

        UI_ParseMenu(ui, &cstr(&token.string));
    }
}

pub fn UI_LoadMenus(ui: &mut UiState, menuFile: &CStr, reset: qboolean) {
    let mut token: pc_token_t = q3zero::zeroed();
    let mut handle: c_int;
    let start: c_int;

    start = trap_Milliseconds();

    handle = trap_PC_LoadSource(menuFile);
    if handle == 0 {
        trap_Error(&va!(c"^3menu file not found: %s, using default\n", menuFile));
        handle = trap_PC_LoadSource(c"ui/menus.txt");
        if handle == 0 {
            trap_Error(&va!(c"^1default menu file not found: ui/menus.txt, unable to continue!\n", menuFile));
        }
    }

    ui.cv.ui_new.integer = 1;

    if reset != 0 {
        Menu_Reset(ui);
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

        if Q_stricmp(&cstr(&token.string), c"loadmenu") == 0 {
            if Load_Menu(ui, handle) != 0 {
                continue;
            } else {
                break;
            }
        }
    }

    com_printf!(c"UI menu load time = %d milli seconds\n", trap_Milliseconds().wrapping_sub(start));

    trap_PC_FreeSource(handle);
}

pub fn UI_Load(ui: &mut UiState) {
    // zeroed: the C leaves it uninitialised when no menu has the focus (see
    // the module doc)
    let mut lastName = CString::default();
    let menu = Menu_GetFocused(ui);
    let mut menuSet = UI_Cvar_VariableString(c"ui_menuFiles");
    if let Some(menu) = menu {
        if let Some(name) = ui.sh.menu(menu).window.name {
            lastName = ui.sh.str(name).to_owned();
        }
    }
    if menuSet.is_empty() {
        menuSet = CString::from(c"ui/menus.txt");
    }

    String_Init(ui);

    // (PRE_RELEASE_TADEMO is not defined)
    UI_ParseGameInfo(ui, c"gameinfo.txt");
    UI_LoadArenas(ui);

    UI_LoadMenus(ui, &menuSet, qtrue);
    Menus_CloseAll(ui);
    Menus_ActivateByName(ui, &lastName);
}

/// the C's handicapValues (without its NULL end)
static HANDICAP_VALUES: [&CStr; 20] = [
    c"None", c"95", c"90", c"85", c"80", c"75", c"70", c"65", c"60", c"55", c"50", c"45", c"40", c"35", c"30", c"25",
    c"20", c"15", c"10", c"5",
];
// (numHandicaps is #ifndef MISSIONPACK: not in this module)

fn UI_DrawHandicap(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let i: c_int;
    let h: c_int;

    h = c_ftoi(Com_Clamp(5.0, 100.0, trap_Cvar_VariableValue(c"handicap")));
    i = 20i32.wrapping_sub(h / 5);

    Text_Paint(ui, rect.x, rect.y, scale, color, str_at(&HANDICAP_VALUES, i), 0.0, 0, textStyle);
}

fn UI_DrawClanName(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    Text_Paint(ui, rect.x, rect.y, scale, color, Some(&UI_Cvar_VariableString(c"ui_teamName")), 0.0, 0, textStyle);
}

fn UI_SetCapFragLimits(ui: &mut UiState, uiVars: qboolean) {
    let mut cap: c_int = 5;
    let frag: c_int = 10;
    if at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum == GT_OBELISK {
        cap = 4;
    } else if at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum == GT_HARVESTER {
        cap = 15;
    }
    if uiVars != 0 {
        trap_Cvar_Set(c"ui_captureLimit", &va!(c"%d", cap));
        trap_Cvar_Set(c"ui_fragLimit", &va!(c"%d", frag));
    } else {
        trap_Cvar_Set(c"capturelimit", &va!(c"%d", cap));
        trap_Cvar_Set(c"fraglimit", &va!(c"%d", frag));
    }
}
// ui_gameType assumes gametype 0 is -1 ALL and will not show
fn UI_DrawGameType(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let gt = at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gameType;
    Text_Paint(ui, rect.x, rect.y, scale, color, ui.pstr(gt), 0.0, 0, textStyle);
}

fn UI_DrawNetGameType(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if ui.cv.ui_netGameType.integer < 0 || ui.cv.ui_netGameType.integer > (ui.uiInfo.gameTypes.len() as c_int) {
        trap_Cvar_Set(c"ui_netGameType", c"0");
        trap_Cvar_Set(c"ui_actualNetGameType", c"0");
    }
    let gt = at(&ui.uiInfo.gameTypes, ui.cv.ui_netGameType.integer).gameType;
    Text_Paint(ui, rect.x, rect.y, scale, color, ui.pstr(gt), 0.0, 0, textStyle);
}

fn UI_DrawJoinGameType(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if ui.cv.ui_joinGameType.integer < 0 || ui.cv.ui_joinGameType.integer > (ui.uiInfo.joinGameTypes.len() as c_int) {
        trap_Cvar_Set(c"ui_joinGameType", c"0");
    }
    let gt = at(&ui.uiInfo.joinGameTypes, ui.cv.ui_joinGameType.integer).gameType;
    Text_Paint(ui, rect.x, rect.y, scale, color, ui.pstr(gt), 0.0, 0, textStyle);
}

fn UI_TeamIndexFromName(ui: &UiState, name: &CStr) -> c_int {
    let mut i: c_int;

    if !name.is_empty() {
        i = 0;
        while i < (ui.uiInfo.teamList.len() as c_int) {
            if Q_stricmp(name, ui.pn(ui.uiInfo.teamList[i as usize].teamName)) == 0 {
                return i;
            }
            i += 1;
        }
    }

    0
}

fn UI_DrawClanLogo(ui: &mut UiState, rect: &rectDef_t, _scale: f32, color: &vec4_t) {
    let i: c_int;
    i = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));
    if i >= 0 && i < (ui.uiInfo.teamList.len() as c_int) {
        let mut t = ui.uiInfo.teamList[i as usize];
        trap_R_SetColor(Some(color));

        if t.teamIcon == -1 {
            let imageName = ui.pn(t.imageName).to_owned();
            t.teamIcon = trap_R_RegisterShaderNoMip(&imageName);
            t.teamIcon_Metal = trap_R_RegisterShaderNoMip(&va!(c"%s_metal", &imageName));
            t.teamIcon_Name = trap_R_RegisterShaderNoMip(&va!(c"%s_name", &imageName));
            ui.uiInfo.teamList[i as usize] = t;
        }

        UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, t.teamIcon);
        trap_R_SetColor(None);
    }
}

fn UI_DrawClanCinematic(ui: &mut UiState, rect: &rectDef_t, _scale: f32, color: &vec4_t) {
    let i: c_int;
    i = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));
    if i >= 0 && i < (ui.uiInfo.teamList.len() as c_int) {
        let mut t = ui.uiInfo.teamList[i as usize];

        if t.cinematic >= -2 {
            if t.cinematic == -1 {
                t.cinematic = trap_CIN_PlayCinematic(
                    &va!(c"%s.roq", ui.pn(t.imageName)),
                    0,
                    0,
                    0,
                    0,
                    CIN_loop | CIN_silent,
                );
            }
            if t.cinematic >= 0 {
                trap_CIN_RunCinematic(t.cinematic);
                trap_CIN_SetExtents(t.cinematic, c_ftoi(rect.x), c_ftoi(rect.y), c_ftoi(rect.w), c_ftoi(rect.h));
                trap_CIN_DrawCinematic(t.cinematic);
            } else {
                trap_R_SetColor(Some(color));
                UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, t.teamIcon_Metal);
                trap_R_SetColor(None);
                t.cinematic = -2;
            }
        } else {
            trap_R_SetColor(Some(color));
            UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, t.teamIcon);
            trap_R_SetColor(None);
        }
        ui.uiInfo.teamList[i as usize] = t;
    }
}

fn UI_DrawPreviewCinematic(ui: &mut UiState, rect: &rectDef_t, _scale: f32, _color: &vec4_t) {
    if ui.uiInfo.previewMovie > -2 {
        let movie = at(&ui.uiInfo.movieList, ui.uiInfo.movieIndex);
        ui.uiInfo.previewMovie =
            trap_CIN_PlayCinematic(&va!(c"%s.roq", ui.pn(movie)), 0, 0, 0, 0, CIN_loop | CIN_silent);
        if ui.uiInfo.previewMovie >= 0 {
            trap_CIN_RunCinematic(ui.uiInfo.previewMovie);
            trap_CIN_SetExtents(
                ui.uiInfo.previewMovie,
                c_ftoi(rect.x),
                c_ftoi(rect.y),
                c_ftoi(rect.w),
                c_ftoi(rect.h),
            );
            trap_CIN_DrawCinematic(ui.uiInfo.previewMovie);
        } else {
            ui.uiInfo.previewMovie = -2;
        }
    }
}

fn UI_DrawSkill(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let mut i: c_int;
    i = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill"));
    if i < 1 || i > numSkillLevels {
        i = 1;
    }
    Text_Paint(ui, rect.x, rect.y, scale, color, Some(SKILL_LEVELS[(i - 1) as usize]), 0.0, 0, textStyle);
}

fn UI_DrawTeamName(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, blue: qboolean, textStyle: c_int) {
    let i: c_int;
    i = UI_TeamIndexFromName(
        ui,
        &UI_Cvar_VariableString(if blue != 0 { c"ui_blueTeam" } else { c"ui_redTeam" }),
    );
    if i >= 0 && i < (ui.uiInfo.teamList.len() as c_int) {
        let text = va!(
            c"%s: %s",
            if blue != 0 { c"Blue" } else { c"Red" },
            ui.pn(ui.uiInfo.teamList[i as usize].teamName),
        );
        Text_Paint(ui, rect.x, rect.y, scale, color, Some(&text), 0.0, 0, textStyle);
    }
}

fn UI_DrawTeamMember(
    ui: &mut UiState,
    rect: &rectDef_t,
    scale: f32,
    color: &vec4_t,
    blue: qboolean,
    num: c_int,
    textStyle: c_int,
) {
    // 0 - None
    // 1 - Human
    // 2..NumCharacters - Bot
    let mut value: c_int = c_ftoi(trap_Cvar_VariableValue(&va!(
        if blue != 0 { c"ui_blueteam%i" } else { c"ui_redteam%i" },
        num,
    )));
    let text: Option<CString>;
    if value <= 0 {
        text = Some(CString::from(c"Closed"));
    } else if value == 1 {
        text = Some(CString::from(c"Human"));
    } else {
        value -= 2;

        if ui.cv.ui_actualNetGameType.integer >= GT_TEAM {
            if value >= ui.uiInfo.characterCount {
                value = 0;
            }
            text = ui.pstr(at(&ui.uiInfo.characterList, value).name).map(|s| s.to_owned());
        } else {
            if value >= UI_GetNumBots(ui) {
                value = 0;
            }
            text = Some(UI_GetBotNameByNumber(ui, value));
        }
    }
    Text_Paint(ui, rect.x, rect.y, scale, color, text.as_deref(), 0.0, 0, textStyle);
}

fn UI_DrawEffects(ui: &mut UiState, rect: &rectDef_t, _scale: f32, _color: &vec4_t) {
    UI_DrawHandlePic(ui, rect.x, rect.y - 14.0, 128.0, 8.0, ui.sh.DC.Assets.fxBasePic);
    UI_DrawHandlePic(
        ui,
        rect.x + ui.uiInfo.effectsColor.wrapping_mul(16) as f32 + 8.0,
        rect.y - 16.0,
        16.0,
        12.0,
        at(&ui.sh.DC.Assets.fxPic, ui.uiInfo.effectsColor),
    );
}

fn UI_DrawMapPreview(ui: &mut UiState, rect: &rectDef_t, _scale: f32, _color: &vec4_t, net: qboolean) {
    let mut map: c_int = if net != 0 { ui.cv.ui_currentNetMap.integer } else { ui.cv.ui_currentMap.integer };
    if map < 0 || map > ui.uiInfo.mapCount {
        if net != 0 {
            ui.cv.ui_currentNetMap.integer = 0;
            trap_Cvar_Set(c"ui_currentNetMap", c"0");
        } else {
            ui.cv.ui_currentMap.integer = 0;
            trap_Cvar_Set(c"ui_currentMap", c"0");
        }
        map = 0;
    }
    let mut m = at(&ui.uiInfo.mapList, map);

    if m.levelShot == -1 {
        m.levelShot = trap_R_RegisterShaderNoMip(ui.pn(m.imageName));
        if let Some(e) = at_mut(&mut ui.uiInfo.mapList, map) {
            e.levelShot = m.levelShot;
        }
    }

    if m.levelShot > 0 {
        UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, m.levelShot);
    } else {
        UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, trap_R_RegisterShaderNoMip(c"menu/art/unknownmap"));
    }
}

fn UI_DrawMapTimeToBeat(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let minutes: c_int;
    let seconds: c_int;
    let time: c_int;
    if ui.cv.ui_currentMap.integer < 0 || ui.cv.ui_currentMap.integer > ui.uiInfo.mapCount {
        ui.cv.ui_currentMap.integer = 0;
        trap_Cvar_Set(c"ui_currentMap", c"0");
    }

    time = at(
        &at(&ui.uiInfo.mapList, ui.cv.ui_currentMap.integer).timeToBeat,
        at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum,
    );

    minutes = time / 60;
    seconds = time % 60;

    Text_Paint(ui, rect.x, rect.y, scale, color, Some(&va!(c"%02i:%02i", minutes, seconds)), 0.0, 0, textStyle);
}

fn UI_DrawMapCinematic(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, net: qboolean) {
    let mut map: c_int = if net != 0 { ui.cv.ui_currentNetMap.integer } else { ui.cv.ui_currentMap.integer };
    if map < 0 || map > ui.uiInfo.mapCount {
        if net != 0 {
            ui.cv.ui_currentNetMap.integer = 0;
            trap_Cvar_Set(c"ui_currentNetMap", c"0");
        } else {
            ui.cv.ui_currentMap.integer = 0;
            trap_Cvar_Set(c"ui_currentMap", c"0");
        }
        map = 0;
    }
    let mut m = at(&ui.uiInfo.mapList, map);

    if m.cinematic >= -1 {
        if m.cinematic == -1 {
            m.cinematic = trap_CIN_PlayCinematic(&va!(c"%s.roq", ui.pn(m.mapLoadName)), 0, 0, 0, 0, CIN_loop | CIN_silent);
        }
        if m.cinematic >= 0 {
            trap_CIN_RunCinematic(m.cinematic);
            trap_CIN_SetExtents(m.cinematic, c_ftoi(rect.x), c_ftoi(rect.y), c_ftoi(rect.w), c_ftoi(rect.h));
            trap_CIN_DrawCinematic(m.cinematic);
        } else {
            m.cinematic = -2;
        }
        if let Some(e) = at_mut(&mut ui.uiInfo.mapList, map) {
            e.cinematic = m.cinematic;
        }
    } else {
        UI_DrawMapPreview(ui, rect, scale, color, net);
    }
}

fn UI_DrawPlayerModel(ui: &mut UiState, rect: &rectDef_t) {
    // (strcpy in the C: Q_strncpyz here, see the module doc)
    let mut model: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut team: [c_char; 256] = [0; 256];
    let mut head: [c_char; 256] = [0; 256];
    let mut viewangles: vec3_t = [0.0; 3];

    if trap_Cvar_VariableValue(c"ui_Q3Model") != 0.0 {
        Q_strncpyz(&mut model, &UI_Cvar_VariableString(c"model"));
        Q_strncpyz(&mut head, &UI_Cvar_VariableString(c"headmodel"));
        if ui.q3Model == 0 {
            ui.q3Model = qtrue;
            ui.updateModel = qtrue;
        }
        team[0] = 0;
    } else {
        Q_strncpyz(&mut team, &UI_Cvar_VariableString(c"ui_teamName"));
        Q_strncpyz(&mut model, &UI_Cvar_VariableString(c"team_model"));
        Q_strncpyz(&mut head, &UI_Cvar_VariableString(c"team_headmodel"));
        if ui.q3Model != 0 {
            ui.q3Model = qfalse;
            ui.updateModel = qtrue;
        }
    }
    let mut pi = ui.playerModelInfo;
    if ui.updateModel != 0 {
        pi = q3zero::zeroed();
        viewangles[YAW] = (180 - 10) as f32;
        viewangles[PITCH] = 0.0;
        viewangles[ROLL] = 0.0;
        UI_PlayerInfo_SetModel(&mut pi, &cstr(&model), &cstr(&head), &cstr(&team));
        UI_PlayerInfo_SetInfo(
            ui,
            &mut pi,
            LEGS_IDLE,
            TORSO_STAND,
            &viewangles,
            &vec3_origin,
            WP_MACHINEGUN,
            qfalse,
        );
        //		UI_RegisterClientModelname( &info, model, head, team);
        ui.updateModel = qfalse;
    }

    UI_DrawPlayer(ui, rect.x, rect.y, rect.w, rect.h, &mut pi, ui.sh.DC.realTime / 2);
    ui.playerModelInfo = pi;
}

fn UI_DrawNetSource(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if ui.cv.ui_netSource.integer < 0 || ui.cv.ui_netSource.integer > numNetSources {
        ui.cv.ui_netSource.integer = 0;
    }
    let text = va!(c"Source: %s", str_at(&NET_SOURCES, ui.cv.ui_netSource.integer).unwrap_or(c"(null)"));
    Text_Paint(ui, rect.x, rect.y, scale, color, Some(&text), 0.0, 0, textStyle);
}

fn UI_DrawNetMapPreview(ui: &mut UiState, rect: &rectDef_t, _scale: f32, _color: &vec4_t) {
    if ui.uiInfo.serverStatus.currentServerPreview > 0 {
        UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, ui.uiInfo.serverStatus.currentServerPreview);
    } else {
        UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, trap_R_RegisterShaderNoMip(c"menu/art/unknownmap"));
    }
}

fn UI_DrawNetMapCinematic(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t) {
    if ui.cv.ui_currentNetMap.integer < 0 || ui.cv.ui_currentNetMap.integer > ui.uiInfo.mapCount {
        ui.cv.ui_currentNetMap.integer = 0;
        trap_Cvar_Set(c"ui_currentNetMap", c"0");
    }

    if ui.uiInfo.serverStatus.currentServerCinematic >= 0 {
        trap_CIN_RunCinematic(ui.uiInfo.serverStatus.currentServerCinematic);
        trap_CIN_SetExtents(
            ui.uiInfo.serverStatus.currentServerCinematic,
            c_ftoi(rect.x),
            c_ftoi(rect.y),
            c_ftoi(rect.w),
            c_ftoi(rect.h),
        );
        trap_CIN_DrawCinematic(ui.uiInfo.serverStatus.currentServerCinematic);
    } else {
        UI_DrawNetMapPreview(ui, rect, scale, color);
    }
}

fn UI_DrawNetFilter(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if ui.cv.ui_serverFilterType.integer < 0 || ui.cv.ui_serverFilterType.integer > numServerFilters {
        ui.cv.ui_serverFilterType.integer = 0;
    }
    let text = va!(
        c"Filter: %s",
        table_at(&SERVER_FILTERS, ui.cv.ui_serverFilterType.integer).map_or(c"(null)", |f| f.0),
    );
    Text_Paint(ui, rect.x, rect.y, scale, color, Some(&text), 0.0, 0, textStyle);
}

fn UI_DrawTier(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let mut i: c_int;
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier"));
    if i < 0 || i >= (ui.uiInfo.tierList.len() as c_int) {
        i = 0;
    }
    let text = va!(c"Tier: %s", ui.pn(at(&ui.uiInfo.tierList, i).tierName));
    Text_Paint(ui, rect.x, rect.y, scale, color, Some(&text), 0.0, 0, textStyle);
}

fn UI_DrawTierMap(ui: &mut UiState, rect: &rectDef_t, index: c_int) {
    let mut i: c_int;
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier"));
    if i < 0 || i >= (ui.uiInfo.tierList.len() as c_int) {
        i = 0;
    }
    let mut t = at(&ui.uiInfo.tierList, i);

    if at(&t.mapHandles, index) == -1 {
        let h = trap_R_RegisterShaderNoMip(&va!(c"levelshots/%s", ui.pn(at(&t.maps, index))));
        if let Some(e) = at_mut(&mut t.mapHandles, index) {
            *e = h;
        }
        if let Some(e) = at_mut(&mut ui.uiInfo.tierList, i) {
            e.mapHandles = t.mapHandles;
        }
    }

    UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, at(&t.mapHandles, index));
}

fn UI_EnglishMapName(ui: &UiState, map: &CStr) -> CString {
    let mut i: c_int;
    i = 0;
    while i < ui.uiInfo.mapCount {
        if Q_stricmp(map, ui.pn(ui.uiInfo.mapList[i as usize].mapLoadName)) == 0 {
            return ui.ps(ui.uiInfo.mapList[i as usize].mapName).to_owned();
        }
        i += 1;
    }
    CString::default()
}

fn UI_DrawTierMapName(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let mut i: c_int;
    let mut j: c_int;
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier"));
    if i < 0 || i >= (ui.uiInfo.tierList.len() as c_int) {
        i = 0;
    }
    j = c_ftoi(trap_Cvar_VariableValue(c"ui_currentMap"));
    if j < 0 || j > MAPS_PER_TIER {
        j = 0;
    }

    // (a NULL map name: UI_EnglishMapName's Q_stricmp(NULL, ..) is a crash in
    // the C; the name "(null)" here)
    let map = ui.pn(at(&at(&ui.uiInfo.tierList, i).maps, j)).to_owned();
    let name = UI_EnglishMapName(ui, &map);
    Text_Paint(ui, rect.x, rect.y, scale, color, Some(&name), 0.0, 0, textStyle);
}

fn UI_DrawTierGameType(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let mut i: c_int;
    let mut j: c_int;
    i = c_ftoi(trap_Cvar_VariableValue(c"ui_currentTier"));
    if i < 0 || i >= (ui.uiInfo.tierList.len() as c_int) {
        i = 0;
    }
    j = c_ftoi(trap_Cvar_VariableValue(c"ui_currentMap"));
    if j < 0 || j > MAPS_PER_TIER {
        j = 0;
    }

    let gt: c_int = at(&at(&ui.uiInfo.tierList, i).gameTypes, j);
    let name = at(&ui.uiInfo.gameTypes, gt).gameType;
    Text_Paint(ui, rect.x, rect.y, scale, color, ui.pstr(name), 0.0, 0, textStyle);
}

// (UI_OpponentLeaderName is #ifndef MISSIONPACK: not in this module)

fn UI_AIFromName(ui: &UiState, name: &CStr) -> CString {
    let mut j: c_int;
    j = 0;
    while j < (ui.uiInfo.aliasList.len() as c_int) {
        if Q_stricmp(ui.pn(ui.uiInfo.aliasList[j as usize].name), name) == 0 {
            return ui.ps(ui.uiInfo.aliasList[j as usize].ai).to_owned();
        }
        j += 1;
    }
    CString::from(c"James")
}

// (UI_AIIndex, UI_AIIndexFromName, UI_OpponentLeaderHead and
// UI_OpponentLeaderModel are #ifndef MISSIONPACK: not in this module)

fn UI_DrawOpponent(ui: &mut UiState, rect: &rectDef_t) {
    // (strcpy in the C: Q_strncpyz here, see the module doc)
    let mut model: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut headmodel: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut team: [c_char; 256] = [0; 256];
    let mut viewangles: vec3_t = [0.0; 3];

    let mut pi = ui.opponentInfo;
    if ui.updateOpponentModel != 0 {
        Q_strncpyz(&mut model, &UI_Cvar_VariableString(c"ui_opponentModel"));
        Q_strncpyz(&mut headmodel, &UI_Cvar_VariableString(c"ui_opponentModel"));
        team[0] = 0;

        pi = q3zero::zeroed();
        viewangles[YAW] = (180 - 10) as f32;
        viewangles[PITCH] = 0.0;
        viewangles[ROLL] = 0.0;
        UI_PlayerInfo_SetModel(&mut pi, &cstr(&model), &cstr(&headmodel), c"");
        UI_PlayerInfo_SetInfo(
            ui,
            &mut pi,
            LEGS_IDLE,
            TORSO_STAND,
            &viewangles,
            &vec3_origin,
            WP_MACHINEGUN,
            qfalse,
        );
        UI_RegisterClientModelname(&mut pi, &cstr(&model), &cstr(&headmodel), &cstr(&team));
        ui.updateOpponentModel = qfalse;
    }

    UI_DrawPlayer(ui, rect.x, rect.y, rect.w, rect.h, &mut pi, ui.sh.DC.realTime / 2);
    ui.opponentInfo = pi;
}

fn UI_NextOpponent(ui: &mut UiState) {
    let mut i: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_opponentName"));
    let j: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));
    i += 1;
    if i >= (ui.uiInfo.teamList.len() as c_int) {
        i = 0;
    }
    if i == j {
        i += 1;
        if i >= (ui.uiInfo.teamList.len() as c_int) {
            i = 0;
        }
    }
    trap_Cvar_Set(c"ui_opponentName", ui.ps(at(&ui.uiInfo.teamList, i).teamName));
}

fn UI_PriorOpponent(ui: &mut UiState) {
    let mut i: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_opponentName"));
    let j: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));
    i -= 1;
    if i < 0 {
        i = (ui.uiInfo.teamList.len() as c_int) - 1;
    }
    if i == j {
        i -= 1;
        if i < 0 {
            i = (ui.uiInfo.teamList.len() as c_int) - 1;
        }
    }
    trap_Cvar_Set(c"ui_opponentName", ui.ps(at(&ui.uiInfo.teamList, i).teamName));
}

/// The team icons of UI_DrawPlayerLogo* / UI_DrawOpponentLogo*: the C
/// repeats this block in each of the six. Returns the team's entry as it is
/// after.
fn UI_RegisterTeamIcons(ui: &mut UiState, i: c_int) -> teamInfo {
    let mut t = at(&ui.uiInfo.teamList, i);
    if t.teamIcon == -1 {
        let imageName = ui.pn(t.imageName).to_owned();
        t.teamIcon = trap_R_RegisterShaderNoMip(&imageName);
        t.teamIcon_Metal = trap_R_RegisterShaderNoMip(&va!(c"%s_metal", &imageName));
        t.teamIcon_Name = trap_R_RegisterShaderNoMip(&va!(c"%s_name", &imageName));
        if let Some(e) = at_mut(&mut ui.uiInfo.teamList, i) {
            *e = t;
        }
    }
    t
}

fn UI_DrawPlayerLogo(ui: &mut UiState, rect: &rectDef_t, color: &vec4_t) {
    let i: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));

    let t = UI_RegisterTeamIcons(ui, i);

    trap_R_SetColor(Some(color));
    UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, t.teamIcon);
    trap_R_SetColor(None);
}

fn UI_DrawPlayerLogoMetal(ui: &mut UiState, rect: &rectDef_t, color: &vec4_t) {
    let i: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));
    let t = UI_RegisterTeamIcons(ui, i);

    trap_R_SetColor(Some(color));
    UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, t.teamIcon_Metal);
    trap_R_SetColor(None);
}

fn UI_DrawPlayerLogoName(ui: &mut UiState, rect: &rectDef_t, color: &vec4_t) {
    let i: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));
    let t = UI_RegisterTeamIcons(ui, i);

    trap_R_SetColor(Some(color));
    UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, t.teamIcon_Name);
    trap_R_SetColor(None);
}

fn UI_DrawOpponentLogo(ui: &mut UiState, rect: &rectDef_t, color: &vec4_t) {
    let i: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_opponentName"));
    let t = UI_RegisterTeamIcons(ui, i);

    trap_R_SetColor(Some(color));
    UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, t.teamIcon);
    trap_R_SetColor(None);
}

fn UI_DrawOpponentLogoMetal(ui: &mut UiState, rect: &rectDef_t, color: &vec4_t) {
    let i: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_opponentName"));
    let t = UI_RegisterTeamIcons(ui, i);

    trap_R_SetColor(Some(color));
    UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, t.teamIcon_Metal);
    trap_R_SetColor(None);
}

fn UI_DrawOpponentLogoName(ui: &mut UiState, rect: &rectDef_t, color: &vec4_t) {
    let i: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_opponentName"));
    let t = UI_RegisterTeamIcons(ui, i);

    trap_R_SetColor(Some(color));
    UI_DrawHandlePic(ui, rect.x, rect.y, rect.w, rect.h, t.teamIcon_Name);
    trap_R_SetColor(None);
}

fn UI_DrawAllMapsSelection(
    ui: &mut UiState,
    rect: &rectDef_t,
    scale: f32,
    color: &vec4_t,
    textStyle: c_int,
    net: qboolean,
) {
    let map: c_int = if net != 0 { ui.cv.ui_currentNetMap.integer } else { ui.cv.ui_currentMap.integer };
    if map >= 0 && map < ui.uiInfo.mapCount {
        Text_Paint(ui, rect.x, rect.y, scale, color, ui.pstr(ui.uiInfo.mapList[map as usize].mapName), 0.0, 0, textStyle);
    }
}

fn UI_DrawOpponentName(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    Text_Paint(
        ui,
        rect.x,
        rect.y,
        scale,
        color,
        Some(&UI_Cvar_VariableString(c"ui_opponentName")),
        0.0,
        0,
        textStyle,
    );
}

fn UI_OwnerDrawWidth(ui: &mut UiState, ownerDraw: c_int, scale: f32) -> c_int {
    let mut i: c_int;
    let h: c_int;
    let mut value: c_int;
    let text: CString;
    let mut s: Option<CString> = None;

    match ownerDraw {
        UI_HANDICAP => {
            h = c_ftoi(Com_Clamp(5.0, 100.0, trap_Cvar_VariableValue(c"handicap")));
            i = 20i32.wrapping_sub(h / 5);
            s = str_at(&HANDICAP_VALUES, i).map(CString::from);
        }
        UI_CLANNAME => {
            s = Some(UI_Cvar_VariableString(c"ui_teamName"));
        }
        UI_GAMETYPE => {
            s = ui.pstr(at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gameType).map(CString::from);
        }
        UI_SKILL => {
            i = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill"));
            if i < 1 || i > numSkillLevels {
                i = 1;
            }
            s = Some(CString::from(SKILL_LEVELS[(i - 1) as usize]));
        }
        UI_BLUETEAMNAME => {
            i = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_blueTeam"));
            if i >= 0 && i < (ui.uiInfo.teamList.len() as c_int) {
                s = Some(va!(c"%s: %s", c"Blue", ui.pn(ui.uiInfo.teamList[i as usize].teamName)));
            }
        }
        UI_REDTEAMNAME => {
            i = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_redTeam"));
            if i >= 0 && i < (ui.uiInfo.teamList.len() as c_int) {
                s = Some(va!(c"%s: %s", c"Red", ui.pn(ui.uiInfo.teamList[i as usize].teamName)));
            }
        }
        UI_BLUETEAM1 | UI_BLUETEAM2 | UI_BLUETEAM3 | UI_BLUETEAM4 | UI_BLUETEAM5 => {
            value = c_ftoi(trap_Cvar_VariableValue(&va!(c"ui_blueteam%i", ownerDraw - UI_BLUETEAM1 + 1)));
            if value <= 0 {
                text = CString::from(c"Closed");
            } else if value == 1 {
                text = CString::from(c"Human");
            } else {
                value -= 2;
                if value >= (ui.uiInfo.aliasList.len() as c_int) {
                    value = 0;
                }
                text = ui.pn(at(&ui.uiInfo.aliasList, value).name).to_owned();
            }
            s = Some(va!(c"%i. %s", ownerDraw - UI_BLUETEAM1 + 1, &text));
        }
        UI_REDTEAM1 | UI_REDTEAM2 | UI_REDTEAM3 | UI_REDTEAM4 | UI_REDTEAM5 => {
            value = c_ftoi(trap_Cvar_VariableValue(&va!(c"ui_redteam%i", ownerDraw - UI_REDTEAM1 + 1)));
            if value <= 0 {
                text = CString::from(c"Closed");
            } else if value == 1 {
                text = CString::from(c"Human");
            } else {
                value -= 2;
                if value >= (ui.uiInfo.aliasList.len() as c_int) {
                    value = 0;
                }
                text = ui.pn(at(&ui.uiInfo.aliasList, value).name).to_owned();
            }
            s = Some(va!(c"%i. %s", ownerDraw - UI_REDTEAM1 + 1, &text));
        }
        UI_NETSOURCE => {
            if ui.cv.ui_netSource.integer < 0 || ui.cv.ui_netSource.integer > (ui.uiInfo.joinGameTypes.len() as c_int) {
                ui.cv.ui_netSource.integer = 0;
            }
            s = Some(va!(c"Source: %s", str_at(&NET_SOURCES, ui.cv.ui_netSource.integer).unwrap_or(c"(null)")));
        }
        UI_NETFILTER => {
            if ui.cv.ui_serverFilterType.integer < 0 || ui.cv.ui_serverFilterType.integer > numServerFilters {
                ui.cv.ui_serverFilterType.integer = 0;
            }
            s = Some(va!(
                c"Filter: %s",
                table_at(&SERVER_FILTERS, ui.cv.ui_serverFilterType.integer).map_or(c"(null)", |f| f.0),
            ));
        }
        UI_TIER => {}
        UI_TIER_MAPNAME => {}
        UI_TIER_GAMETYPE => {}
        UI_ALLMAPS_SELECTION => {}
        UI_OPPONENT_NAME => {}
        UI_KEYBINDSTATUS => {
            if Display_KeyBindPending(ui) != 0 {
                s = Some(CString::from(c"Waiting for new key... Press ESCAPE to cancel"));
            } else {
                s = Some(CString::from(c"Press ENTER or CLICK to change, Press BACKSPACE to clear"));
            }
        }
        UI_SERVERREFRESHDATE => {
            s = Some(UI_Cvar_VariableString(&va!(c"ui_lastServerRefresh_%i", ui.cv.ui_netSource.integer)));
        }
        _ => {}
    }

    if let Some(s) = s {
        return Text_Width(ui, Some(&s), scale, 0);
    }
    0
}

#[allow(unused_assignments)]
fn UI_DrawBotName(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let mut value: c_int = ui.uiInfo.botIndex;
    let game: c_int = c_ftoi(trap_Cvar_VariableValue(c"g_gametype"));
    let text: Option<CString>;
    if game >= GT_TEAM {
        if value >= ui.uiInfo.characterCount {
            value = 0;
        }
        text = ui.pstr(at(&ui.uiInfo.characterList, value).name).map(CString::from);
    } else {
        if value >= UI_GetNumBots(ui) {
            value = 0;
        }
        text = Some(UI_GetBotNameByNumber(ui, value));
    }
    Text_Paint(ui, rect.x, rect.y, scale, color, text.as_deref(), 0.0, 0, textStyle);
}

fn UI_DrawBotSkill(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if ui.uiInfo.skillIndex >= 0 && ui.uiInfo.skillIndex < numSkillLevels {
        Text_Paint(
            ui,
            rect.x,
            rect.y,
            scale,
            color,
            Some(SKILL_LEVELS[ui.uiInfo.skillIndex as usize]),
            0.0,
            0,
            textStyle,
        );
    }
}

fn UI_DrawRedBlue(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    Text_Paint(
        ui,
        rect.x,
        rect.y,
        scale,
        color,
        Some(if ui.uiInfo.redBlue == 0 { c"Red" } else { c"Blue" }),
        0.0,
        0,
        textStyle,
    );
}

fn UI_DrawCrosshair(ui: &mut UiState, rect: &rectDef_t, _scale: f32, color: &vec4_t) {
    trap_R_SetColor(Some(color));
    if ui.uiInfo.currentCrosshair < 0 || ui.uiInfo.currentCrosshair >= NUM_CROSSHAIRS {
        ui.uiInfo.currentCrosshair = 0;
    }
    UI_DrawHandlePic(
        ui,
        rect.x,
        rect.y - rect.h,
        rect.w,
        rect.h,
        ui.sh.DC.Assets.crosshairShader[ui.uiInfo.currentCrosshair as usize],
    );
    trap_R_SetColor(None);
}

/*
===============
UI_BuildPlayerList
===============
*/
fn UI_BuildPlayerList(ui: &mut UiState) {
    let mut cs: uiClientState_t = q3zero::zeroed();
    let mut n: c_int;
    let count: c_int;
    let team: c_int;
    let mut team2: c_int;
    let mut playerTeamNumber: c_int;
    let mut info: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    trap_GetClientState(&mut cs);
    trap_GetConfigString(CS_PLAYERS + cs.clientNum, &mut info);
    ui.uiInfo.playerNumber = cs.clientNum;
    ui.uiInfo.teamLeader = atoi(&Info_ValueForKey(&cstr(&info), c"tl")) as qboolean;
    team = atoi(&Info_ValueForKey(&cstr(&info), c"t"));
    trap_GetConfigString(CS_SERVERINFO, &mut info);
    count = atoi(&Info_ValueForKey(&cstr(&info), c"sv_maxclients"));
    ui.uiInfo.playerCount = 0;
    ui.uiInfo.myTeamCount = 0;
    playerTeamNumber = 0;
    n = 0;
    while n < count {
        trap_GetConfigString(CS_PLAYERS + n, &mut info);

        if info[0] != 0 {
            let pc = ui.uiInfo.playerCount;
            if let Some(name) = at_mut(&mut ui.uiInfo.playerNames, pc) {
                Q_strncpyz(&mut name[..MAX_NAME_LENGTH as usize], &Info_ValueForKey(&cstr(&info), c"n"));
                Q_CleanStr(name);
            }
            ui.uiInfo.playerCount += 1;
            team2 = atoi(&Info_ValueForKey(&cstr(&info), c"t"));
            if team2 == team {
                let mc = ui.uiInfo.myTeamCount;
                if let Some(name) = at_mut(&mut ui.uiInfo.teamNames, mc) {
                    Q_strncpyz(&mut name[..MAX_NAME_LENGTH as usize], &Info_ValueForKey(&cstr(&info), c"n"));
                    Q_CleanStr(name);
                }
                if let Some(e) = at_mut(&mut ui.uiInfo.teamClientNums, mc) {
                    *e = n;
                }
                if ui.uiInfo.playerNumber == n {
                    playerTeamNumber = ui.uiInfo.myTeamCount;
                }
                ui.uiInfo.myTeamCount += 1;
            }
        }
        n += 1;
    }

    if ui.uiInfo.teamLeader == 0 {
        trap_Cvar_Set(c"cg_selectedPlayer", &va!(c"%d", playerTeamNumber));
    }

    n = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer"));
    if n < 0 || n > ui.uiInfo.myTeamCount {
        n = 0;
    }
    if n < ui.uiInfo.myTeamCount {
        // (a zeroed name outside teamNames, see the module doc)
        let name = at(&ui.uiInfo.teamNames, n);
        trap_Cvar_Set(c"cg_selectedPlayerName", &cstr(&name));
    }
}

fn UI_DrawSelectedPlayer(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if ui.sh.DC.realTime > ui.uiInfo.playerRefresh {
        ui.uiInfo.playerRefresh = ui.sh.DC.realTime.wrapping_add(3000);
        UI_BuildPlayerList(ui);
    }
    let text = if ui.uiInfo.teamLeader != 0 {
        UI_Cvar_VariableString(c"cg_selectedPlayerName")
    } else {
        UI_Cvar_VariableString(c"name")
    };
    Text_Paint(ui, rect.x, rect.y, scale, color, Some(&text), 0.0, 0, textStyle);
}

fn UI_DrawServerRefreshDate(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if ui.uiInfo.serverStatus.refreshActive != 0 {
        let mut lowLight: vec4_t = [0.0; 4];
        let mut newColor: vec4_t = [0.0; 4];
        lowLight[0] = 0.8 * color[0];
        lowLight[1] = 0.8 * color[1];
        lowLight[2] = 0.8 * color[2];
        lowLight[3] = 0.8 * color[3];
        LerpColor(color, &lowLight, &mut newColor, 0.5 + 0.5 * sin((ui.sh.DC.realTime / PULSE_DIVISOR) as f32));
        let text = va!(c"Getting info for %d servers (ESC to cancel)", trap_LAN_GetServerCount(ui.cv.ui_netSource.integer));
        Text_Paint(ui, rect.x, rect.y, scale, &newColor, Some(&text), 0.0, 0, textStyle);
    } else {
        let mut buff: [c_char; 64] = [0; 64];
        Q_strncpyz(&mut buff, &UI_Cvar_VariableString(&va!(c"ui_lastServerRefresh_%i", ui.cv.ui_netSource.integer)));
        let text = va!(c"Refresh Time: %s", &buff);
        Text_Paint(ui, rect.x, rect.y, scale, color, Some(&text), 0.0, 0, textStyle);
    }
}

fn UI_DrawServerMOTD(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t) {
    if ui.uiInfo.serverStatus.motdLen != 0 {
        let mut maxX: f32;

        if ui.uiInfo.serverStatus.motdWidth == -1 {
            ui.uiInfo.serverStatus.motdWidth = 0;
            ui.uiInfo.serverStatus.motdPaintX = c_ftoi(rect.x + 1.0);
            ui.uiInfo.serverStatus.motdPaintX2 = -1;
        }

        if ui.uiInfo.serverStatus.motdOffset > ui.uiInfo.serverStatus.motdLen {
            ui.uiInfo.serverStatus.motdOffset = 0;
            ui.uiInfo.serverStatus.motdPaintX = c_ftoi(rect.x + 1.0);
            ui.uiInfo.serverStatus.motdPaintX2 = -1;
        }

        if ui.sh.DC.realTime > ui.uiInfo.serverStatus.motdTime {
            ui.uiInfo.serverStatus.motdTime = ui.sh.DC.realTime.wrapping_add(10);
            if ui.uiInfo.serverStatus.motdPaintX as f32 <= rect.x + 2.0 {
                if ui.uiInfo.serverStatus.motdOffset < ui.uiInfo.serverStatus.motdLen {
                    let w = Text_WidthC(
                        ui,
                        Some(&ui.uiInfo.serverStatus.motd[ui.uiInfo.serverStatus.motdOffset as usize..]),
                        scale,
                        1,
                    );
                    ui.uiInfo.serverStatus.motdPaintX = ui.uiInfo.serverStatus.motdPaintX.wrapping_add(w - 1);
                    ui.uiInfo.serverStatus.motdOffset += 1;
                } else {
                    ui.uiInfo.serverStatus.motdOffset = 0;
                    if ui.uiInfo.serverStatus.motdPaintX2 >= 0 {
                        ui.uiInfo.serverStatus.motdPaintX = ui.uiInfo.serverStatus.motdPaintX2;
                    } else {
                        ui.uiInfo.serverStatus.motdPaintX = c_ftoi(rect.x + rect.w - 2.0);
                    }
                    ui.uiInfo.serverStatus.motdPaintX2 = -1;
                }
            } else {
                //serverStatus.motdPaintX--;
                ui.uiInfo.serverStatus.motdPaintX = ui.uiInfo.serverStatus.motdPaintX.wrapping_sub(2);
                if ui.uiInfo.serverStatus.motdPaintX2 >= 0 {
                    //serverStatus.motdPaintX2--;
                    ui.uiInfo.serverStatus.motdPaintX2 -= 2;
                }
            }
        }

        maxX = rect.x + rect.w - 2.0;
        Text_Paint_Limit(
            ui,
            &mut maxX,
            ui.uiInfo.serverStatus.motdPaintX as f32,
            rect.y + rect.h - 3.0,
            scale,
            color,
            Some(&ui.uiInfo.serverStatus.motd[ui.uiInfo.serverStatus.motdOffset as usize..]),
            0.0,
            0,
        );
        if ui.uiInfo.serverStatus.motdPaintX2 >= 0 {
            let mut maxX2: f32 = rect.x + rect.w - 2.0;
            Text_Paint_Limit(
                ui,
                &mut maxX2,
                ui.uiInfo.serverStatus.motdPaintX2 as f32,
                rect.y + rect.h - 3.0,
                scale,
                color,
                Some(&ui.uiInfo.serverStatus.motd[..]),
                0.0,
                ui.uiInfo.serverStatus.motdOffset,
            );
        }
        if ui.uiInfo.serverStatus.motdOffset != 0 && maxX > 0.0 {
            // if we have an offset ( we are skipping the first part of the string ) and we fit the string
            if ui.uiInfo.serverStatus.motdPaintX2 == -1 {
                ui.uiInfo.serverStatus.motdPaintX2 = c_ftoi(rect.x + rect.w - 2.0);
            }
        } else {
            ui.uiInfo.serverStatus.motdPaintX2 = -1;
        }
    }
}

fn UI_DrawKeyBindStatus(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    //	int ofs = 0; TTimo: unused
    if Display_KeyBindPending(ui) != 0 {
        Text_Paint(
            ui,
            rect.x,
            rect.y,
            scale,
            color,
            Some(c"Waiting for new key... Press ESCAPE to cancel"),
            0.0,
            0,
            textStyle,
        );
    } else {
        Text_Paint(
            ui,
            rect.x,
            rect.y,
            scale,
            color,
            Some(c"Press ENTER or CLICK to change, Press BACKSPACE to clear"),
            0.0,
            0,
            textStyle,
        );
    }
}

fn UI_DrawGLInfo(ui: &mut UiState, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let mut buff: [c_char; 1024] = [0; 1024];
    let mut y: c_int;
    let mut i: c_int;

    let gl = ui.sh.DC.glconfig;
    Text_Paint(
        ui,
        rect.x + 2.0,
        rect.y,
        scale,
        color,
        Some(&va!(c"VENDOR: %s", &gl.vendor_string)),
        0.0,
        30,
        textStyle,
    );
    Text_Paint(
        ui,
        rect.x + 2.0,
        rect.y + 15.0,
        scale,
        color,
        Some(&va!(c"VERSION: %s: %s", &gl.version_string, &gl.renderer_string)),
        0.0,
        30,
        textStyle,
    );
    Text_Paint(
        ui,
        rect.x + 2.0,
        rect.y + 30.0,
        scale,
        color,
        Some(&va!(c"PIXELFORMAT: color(%d-bits) Z(%d-bits) stencil(%d-bits)", gl.colorBits, gl.depthBits, gl.stencilBits)),
        0.0,
        30,
        textStyle,
    );

    // build null terminated extension strings
    // TTimo: https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=399
    // in TA this was not directly crashing, but displaying a nasty broken shader right in the middle
    // brought down the string size to 1024, there's not much that can be shown on the screen anyway
    Q_strncpyz(&mut buff, &cstr(&gl.extensions_string));
    // the words of the string, as the C's loop (which never advances y in
    // it) splits it: at most 64 are kept (see the module doc)
    y = c_ftoi(rect.y + 45.0);
    let mut lines: Vec<CString> = Vec::new();
    if (y as f32) < rect.y + rect.h {
        for word in bytes(&buff[..strlen_c(&buff)]).split(|&c| c == b' ').filter(|w| !w.is_empty()) {
            if lines.len() < 64 {
                lines.push(CString::new(word).unwrap_or_default());
            }
        }
    }
    let numLines = lines.len() as c_int;

    i = 0;
    while i < numLines {
        Text_Paint(ui, rect.x + 2.0, y as f32, scale, color, Some(&lines[i as usize]), 0.0, 20, textStyle);
        i += 1;
        if i < numLines {
            Text_Paint(ui, rect.x + rect.w / 2.0, y as f32, scale, color, Some(&lines[i as usize]), 0.0, 20, textStyle);
            i += 1;
        }
        y = y.wrapping_add(10);
        if y as f32 > rect.y + rect.h - 11.0 {
            break;
        }
    }
}

/// strlen of a char buffer (its length if there is no NUL)
pub fn strlen_c(b: &[c_char]) -> usize {
    b.iter().position(|&c| c == 0).unwrap_or(b.len())
}

// FIXME: table drive
//
#[allow(unused_variables)]

fn UI_OwnerDraw(
    ui: &mut UiState,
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
    color: &vec4_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    let rect = rectDef_t { x: x + text_x, y: y + text_y, w, h };

    match ownerDraw {
        UI_HANDICAP => {
            UI_DrawHandicap(ui, &rect, scale, color, textStyle);
        }
        UI_EFFECTS => {
            UI_DrawEffects(ui, &rect, scale, color);
        }
        UI_PLAYERMODEL => {
            UI_DrawPlayerModel(ui, &rect);
        }
        UI_CLANNAME => {
            UI_DrawClanName(ui, &rect, scale, color, textStyle);
        }
        UI_CLANLOGO => {
            UI_DrawClanLogo(ui, &rect, scale, color);
        }
        UI_CLANCINEMATIC => {
            UI_DrawClanCinematic(ui, &rect, scale, color);
        }
        UI_PREVIEWCINEMATIC => {
            UI_DrawPreviewCinematic(ui, &rect, scale, color);
        }
        UI_GAMETYPE => {
            UI_DrawGameType(ui, &rect, scale, color, textStyle);
        }
        UI_NETGAMETYPE => {
            UI_DrawNetGameType(ui, &rect, scale, color, textStyle);
        }
        UI_JOINGAMETYPE => {
            UI_DrawJoinGameType(ui, &rect, scale, color, textStyle);
        }
        UI_MAPPREVIEW => {
            UI_DrawMapPreview(ui, &rect, scale, color, qtrue);
        }
        UI_MAP_TIMETOBEAT => {
            UI_DrawMapTimeToBeat(ui, &rect, scale, color, textStyle);
        }
        UI_MAPCINEMATIC => {
            UI_DrawMapCinematic(ui, &rect, scale, color, qfalse);
        }
        UI_STARTMAPCINEMATIC => {
            UI_DrawMapCinematic(ui, &rect, scale, color, qtrue);
        }
        UI_SKILL => {
            UI_DrawSkill(ui, &rect, scale, color, textStyle);
        }
        UI_BLUETEAMNAME => {
            UI_DrawTeamName(ui, &rect, scale, color, qtrue, textStyle);
        }
        UI_REDTEAMNAME => {
            UI_DrawTeamName(ui, &rect, scale, color, qfalse, textStyle);
        }
        UI_BLUETEAM1 | UI_BLUETEAM2 | UI_BLUETEAM3 | UI_BLUETEAM4 | UI_BLUETEAM5 => {
            UI_DrawTeamMember(ui, &rect, scale, color, qtrue, ownerDraw - UI_BLUETEAM1 + 1, textStyle);
        }
        UI_REDTEAM1 | UI_REDTEAM2 | UI_REDTEAM3 | UI_REDTEAM4 | UI_REDTEAM5 => {
            UI_DrawTeamMember(ui, &rect, scale, color, qfalse, ownerDraw - UI_REDTEAM1 + 1, textStyle);
        }
        UI_NETSOURCE => {
            UI_DrawNetSource(ui, &rect, scale, color, textStyle);
        }
        UI_NETMAPPREVIEW => {
            UI_DrawNetMapPreview(ui, &rect, scale, color);
        }
        UI_NETMAPCINEMATIC => {
            UI_DrawNetMapCinematic(ui, &rect, scale, color);
        }
        UI_NETFILTER => {
            UI_DrawNetFilter(ui, &rect, scale, color, textStyle);
        }
        UI_TIER => {
            UI_DrawTier(ui, &rect, scale, color, textStyle);
        }
        UI_OPPONENTMODEL => {
            UI_DrawOpponent(ui, &rect);
        }
        UI_TIERMAP1 => {
            UI_DrawTierMap(ui, &rect, 0);
        }
        UI_TIERMAP2 => {
            UI_DrawTierMap(ui, &rect, 1);
        }
        UI_TIERMAP3 => {
            UI_DrawTierMap(ui, &rect, 2);
        }
        UI_PLAYERLOGO => {
            UI_DrawPlayerLogo(ui, &rect, color);
        }
        UI_PLAYERLOGO_METAL => {
            UI_DrawPlayerLogoMetal(ui, &rect, color);
        }
        UI_PLAYERLOGO_NAME => {
            UI_DrawPlayerLogoName(ui, &rect, color);
        }
        UI_OPPONENTLOGO => {
            UI_DrawOpponentLogo(ui, &rect, color);
        }
        UI_OPPONENTLOGO_METAL => {
            UI_DrawOpponentLogoMetal(ui, &rect, color);
        }
        UI_OPPONENTLOGO_NAME => {
            UI_DrawOpponentLogoName(ui, &rect, color);
        }
        UI_TIER_MAPNAME => {
            UI_DrawTierMapName(ui, &rect, scale, color, textStyle);
        }
        UI_TIER_GAMETYPE => {
            UI_DrawTierGameType(ui, &rect, scale, color, textStyle);
        }
        UI_ALLMAPS_SELECTION => {
            UI_DrawAllMapsSelection(ui, &rect, scale, color, textStyle, qtrue);
        }
        UI_MAPS_SELECTION => {
            UI_DrawAllMapsSelection(ui, &rect, scale, color, textStyle, qfalse);
        }
        UI_OPPONENT_NAME => {
            UI_DrawOpponentName(ui, &rect, scale, color, textStyle);
        }
        UI_BOTNAME => {
            UI_DrawBotName(ui, &rect, scale, color, textStyle);
        }
        UI_BOTSKILL => {
            UI_DrawBotSkill(ui, &rect, scale, color, textStyle);
        }
        UI_REDBLUE => {
            UI_DrawRedBlue(ui, &rect, scale, color, textStyle);
        }
        UI_CROSSHAIR => {
            UI_DrawCrosshair(ui, &rect, scale, color);
        }
        UI_SELECTEDPLAYER => {
            UI_DrawSelectedPlayer(ui, &rect, scale, color, textStyle);
        }
        UI_SERVERREFRESHDATE => {
            UI_DrawServerRefreshDate(ui, &rect, scale, color, textStyle);
        }
        UI_SERVERMOTD => {
            UI_DrawServerMOTD(ui, &rect, scale, color);
        }
        UI_GLINFO => {
            UI_DrawGLInfo(ui, &rect, scale, color, textStyle);
        }
        UI_KEYBINDSTATUS => {
            UI_DrawKeyBindStatus(ui, &rect, scale, color, textStyle);
        }
        _ => {}
    }
}

fn UI_OwnerDrawVisible(ui: &mut UiState, mut flags: c_int) -> qboolean {
    let mut vis: qboolean = qtrue;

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
            if ui.uiInfo.teamLeader == 0 {
                vis = qfalse;
            } else {
                // if showing yourself
                if ui.cv.ui_selectedPlayer.integer < ui.uiInfo.myTeamCount
                    && at(&ui.uiInfo.teamClientNums, ui.cv.ui_selectedPlayer.integer)
                        == ui.uiInfo.playerNumber
                {
                    vis = qfalse;
                }
            }
            flags &= !UI_SHOW_LEADER;
        }
        if flags & UI_SHOW_NOTLEADER != 0 {
            // these need to show when this client is assigning their own status or they are NOT the leader
            if ui.uiInfo.teamLeader != 0 {
                // if not showing yourself
                if !(ui.cv.ui_selectedPlayer.integer < ui.uiInfo.myTeamCount
                    && at(&ui.uiInfo.teamClientNums, ui.cv.ui_selectedPlayer.integer) == ui.uiInfo.playerNumber)
                {
                    vis = qfalse;
                }
                // these need to show when this client can give orders to a player or a group
            }
            flags &= !UI_SHOW_NOTLEADER;
        }
        if flags & UI_SHOW_FAVORITESERVERS != 0 {
            // this assumes you only put this type of display flag on something showing in the proper context
            if ui.cv.ui_netSource.integer != AS_FAVORITES {
                vis = qfalse;
            }
            flags &= !UI_SHOW_FAVORITESERVERS;
        }
        if flags & UI_SHOW_NOTFAVORITESERVERS != 0 {
            // this assumes you only put this type of display flag on something showing in the proper context
            if ui.cv.ui_netSource.integer == AS_FAVORITES {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NOTFAVORITESERVERS;
        }
        if flags & UI_SHOW_ANYTEAMGAME != 0 {
            if at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum
                <= GT_TEAM
            {
                vis = qfalse;
            }
            flags &= !UI_SHOW_ANYTEAMGAME;
        }
        if flags & UI_SHOW_ANYNONTEAMGAME != 0 {
            if at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum > GT_TEAM
            {
                vis = qfalse;
            }
            flags &= !UI_SHOW_ANYNONTEAMGAME;
        }
        if flags & UI_SHOW_NETANYTEAMGAME != 0 {
            if at(&ui.uiInfo.gameTypes, ui.cv.ui_netGameType.integer).gtEnum
                <= GT_TEAM
            {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NETANYTEAMGAME;
        }
        if flags & UI_SHOW_NETANYNONTEAMGAME != 0 {
            if at(&ui.uiInfo.gameTypes, ui.cv.ui_netGameType.integer).gtEnum
                > GT_TEAM
            {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NETANYNONTEAMGAME;
        }
        if flags & UI_SHOW_NEWHIGHSCORE != 0 {
            if ui.uiInfo.newHighScoreTime < ui.sh.DC.realTime {
                vis = qfalse;
            } else {
                if ui.uiInfo.soundHighScore != 0 {
                    if trap_Cvar_VariableValue(c"sv_killserver") == 0.0 {
                        // wait on server to go down before playing sound
                        trap_S_StartLocalSound(ui.uiInfo.newHighScoreSound, CHAN_ANNOUNCER as c_int);
                        ui.uiInfo.soundHighScore = qfalse;
                    }
                }
            }
            flags &= !UI_SHOW_NEWHIGHSCORE;
        }
        if flags & UI_SHOW_NEWBESTTIME != 0 {
            if ui.uiInfo.newBestTime < ui.sh.DC.realTime {
                vis = qfalse;
            }
            flags &= !UI_SHOW_NEWBESTTIME;
        }
        if flags & UI_SHOW_DEMOAVAILABLE != 0 {
            if ui.uiInfo.demoAvailable == 0 {
                vis = qfalse;
            }
            flags &= !UI_SHOW_DEMOAVAILABLE;
        } else {
            flags = 0;
        }
    }
    vis
}

fn UI_Handicap_HandleKey(_ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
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
        trap_Cvar_Set(c"handicap", &va!(c"%i", h));
        return qtrue;
    }
    qfalse
}

fn UI_Effects_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui.uiInfo.effectsColor = ui.uiInfo.effectsColor.wrapping_sub(1);
        } else {
            ui.uiInfo.effectsColor = ui.uiInfo.effectsColor.wrapping_add(1);
        }

        if ui.uiInfo.effectsColor > 6 {
            ui.uiInfo.effectsColor = 0;
        } else if ui.uiInfo.effectsColor < 0 {
            ui.uiInfo.effectsColor = 6;
        }

        trap_Cvar_SetValue(c"color1", UI_TO_GAMECODE[ui.uiInfo.effectsColor as usize] as f32);
        return qtrue;
    }
    qfalse
}

fn UI_ClanName_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut i: c_int;
        i = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));
        if at(&ui.uiInfo.teamList, i).cinematic >= 0 {
            trap_CIN_StopCinematic(at(&ui.uiInfo.teamList, i).cinematic);
            if let Some(t) = at_mut(&mut ui.uiInfo.teamList, i) {
                t.cinematic = -1;
            }
        }
        if key == K_MOUSE2 as c_int {
            i -= 1;
        } else {
            i += 1;
        }
        if i >= (ui.uiInfo.teamList.len() as c_int) {
            i = 0;
        } else if i < 0 {
            i = (ui.uiInfo.teamList.len() as c_int) - 1;
        }
        trap_Cvar_Set(c"ui_teamName", ui.ps(at(&ui.uiInfo.teamList, i).teamName));
        UI_HeadCountByTeam(ui);
        UI_FeederSelection(ui, FEEDER_HEADS as f32, 0);
        ui.updateModel = qtrue;
        return qtrue;
    }
    qfalse
}

fn UI_GameType_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int, resetMap: qboolean) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let oldCount: c_int = UI_MapCountByGameType(ui, qtrue);
    
        // hard coded mess here
        if key == K_MOUSE2 as c_int {
            ui.cv.ui_gameType.integer = ui.cv.ui_gameType.integer.wrapping_sub(1);
            if ui.cv.ui_gameType.integer == 2 {
                ui.cv.ui_gameType.integer = 1;
            } else if ui.cv.ui_gameType.integer < 2 {
                ui.cv.ui_gameType.integer = (ui.uiInfo.gameTypes.len() as c_int) - 1;
            }
        } else {
            ui.cv.ui_gameType.integer = ui.cv.ui_gameType.integer.wrapping_add(1);
            if ui.cv.ui_gameType.integer >= (ui.uiInfo.gameTypes.len() as c_int) {
                ui.cv.ui_gameType.integer = 1;
            } else if ui.cv.ui_gameType.integer == 2 {
                ui.cv.ui_gameType.integer = 3;
            }
        }

        if at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum
            == GT_TOURNAMENT
        {
            trap_Cvar_Set(c"ui_Q3Model", c"1");
        } else {
            trap_Cvar_Set(c"ui_Q3Model", c"0");
        }

        trap_Cvar_Set(c"ui_gameType", &va!(c"%d", ui.cv.ui_gameType.integer));
        UI_SetCapFragLimits(ui, qtrue);
        UI_LoadBestScores(ui, 
            at(&ui.uiInfo.mapList, ui.cv.ui_currentMap.integer).mapLoadName,
            at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum,
        );
        if resetMap != 0 && oldCount != UI_MapCountByGameType(ui, qtrue) {
            trap_Cvar_Set(c"ui_currentMap", c"0");
            Menu_SetFeederSelection(ui, None, FEEDER_MAPS, 0, None);
        }
        return qtrue;
    }
    qfalse
}

fn UI_NetGameType_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
            if key == K_MOUSE2 as c_int {
            ui.cv.ui_netGameType.integer = ui.cv.ui_netGameType.integer.wrapping_sub(1);
        } else {
            ui.cv.ui_netGameType.integer = ui.cv.ui_netGameType.integer.wrapping_add(1);
        }

        if ui.cv.ui_netGameType.integer < 0 {
            ui.cv.ui_netGameType.integer = (ui.uiInfo.gameTypes.len() as c_int) - 1;
        } else if ui.cv.ui_netGameType.integer >= (ui.uiInfo.gameTypes.len() as c_int) {
            ui.cv.ui_netGameType.integer = 0;
        }

        trap_Cvar_Set(c"ui_netGameType", &va!(c"%d", ui.cv.ui_netGameType.integer));
        trap_Cvar_Set(
            c"ui_actualnetGameType",
            &va!(
                c"%d",
                at(&ui.uiInfo.gameTypes, ui.cv.ui_netGameType.integer).gtEnum
            ),
        );
        trap_Cvar_Set(c"ui_currentNetMap", c"0");
        UI_MapCountByGameType(ui, qfalse);
        Menu_SetFeederSelection(ui, None, FEEDER_ALLMAPS, 0, None);
        return qtrue;
    }
    qfalse
}

fn UI_JoinGameType_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui.cv.ui_joinGameType.integer = ui.cv.ui_joinGameType.integer.wrapping_sub(1);
        } else {
            ui.cv.ui_joinGameType.integer = ui.cv.ui_joinGameType.integer.wrapping_add(1);
        }

        if ui.cv.ui_joinGameType.integer < 0 {
            ui.cv.ui_joinGameType.integer = (ui.uiInfo.joinGameTypes.len() as c_int) - 1;
        } else if ui.cv.ui_joinGameType.integer >= (ui.uiInfo.joinGameTypes.len() as c_int) {
            ui.cv.ui_joinGameType.integer = 0;
        }

        trap_Cvar_Set(c"ui_joinGameType", &va!(c"%d", ui.cv.ui_joinGameType.integer));
        UI_BuildServerDisplayList(ui, qtrue);
        return qtrue;
    }
    qfalse
}

fn UI_Skill_HandleKey(_ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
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

        trap_Cvar_Set(c"g_spSkill", &va!(c"%i", i));
        return qtrue;
    }
    qfalse
}

fn UI_TeamName_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int, blue: qboolean) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut i: c_int;
        i = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(if blue != 0 { c"ui_blueTeam" } else { c"ui_redTeam" }));

        if key == K_MOUSE2 as c_int {
            i -= 1;
        } else {
            i += 1;
        }

        if i >= (ui.uiInfo.teamList.len() as c_int) {
            i = 0;
        } else if i < 0 {
            i = (ui.uiInfo.teamList.len() as c_int) - 1;
        }

        trap_Cvar_Set(if blue != 0 { c"ui_blueTeam" } else { c"ui_redTeam" }, ui.ps(at(&ui.uiInfo.teamList, i).teamName));

        return qtrue;
    }
    qfalse
}

fn UI_TeamMember_HandleKey(ui: &mut UiState, _flags: c_int,
    _special: &mut f32,
    key: c_int,
    blue: qboolean,
    num: c_int,
) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        // 0 - None
        // 1 - Human
        // 2..NumCharacters - Bot
        let cvar = va!(if blue != 0 { c"ui_blueteam%i" } else { c"ui_redteam%i" }, num);
        let mut value: c_int = c_ftoi(trap_Cvar_VariableValue(&cvar));

        if key == K_MOUSE2 as c_int {
            value = value.wrapping_sub(1);
        } else {
            value = value.wrapping_add(1);
        }

        if ui.cv.ui_actualNetGameType.integer >= GT_TEAM {
            if value >= ui.uiInfo.characterCount + 2 {
                value = 0;
            } else if value < 0 {
                value = ui.uiInfo.characterCount + 2 - 1;
            }
        } else {
            if value >= UI_GetNumBots(ui) + 2 {
                value = 0;
            } else if value < 0 {
                value = UI_GetNumBots(ui) + 2 - 1;
            }
        }

        trap_Cvar_Set(&cvar, &va!(c"%i", value));
        return qtrue;
    }
    qfalse
}

fn UI_NetSource_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui.cv.ui_netSource.integer = ui.cv.ui_netSource.integer.wrapping_sub(1);
            if ui.cv.ui_netSource.integer == AS_MPLAYER {
                ui.cv.ui_netSource.integer -= 1;
            }
        } else {
            ui.cv.ui_netSource.integer = ui.cv.ui_netSource.integer.wrapping_add(1);
            if ui.cv.ui_netSource.integer == AS_MPLAYER {
                ui.cv.ui_netSource.integer += 1;
            }
        }

        if ui.cv.ui_netSource.integer >= numNetSources {
            ui.cv.ui_netSource.integer = 0;
        } else if ui.cv.ui_netSource.integer < 0 {
            ui.cv.ui_netSource.integer = numNetSources - 1;
        }

        UI_BuildServerDisplayList(ui, qtrue);
        if ui.cv.ui_netSource.integer != AS_GLOBAL {
            UI_StartServerRefresh(ui, qtrue);
        }
        trap_Cvar_Set(c"ui_netSource", &va!(c"%d", ui.cv.ui_netSource.integer));
        return qtrue;
    }
    qfalse
}

fn UI_NetFilter_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui.cv.ui_serverFilterType.integer = ui.cv.ui_serverFilterType.integer.wrapping_sub(1);
        } else {
            ui.cv.ui_serverFilterType.integer = ui.cv.ui_serverFilterType.integer.wrapping_add(1);
        }

        if ui.cv.ui_serverFilterType.integer >= numServerFilters {
            ui.cv.ui_serverFilterType.integer = 0;
        } else if ui.cv.ui_serverFilterType.integer < 0 {
            ui.cv.ui_serverFilterType.integer = numServerFilters - 1;
        }
        UI_BuildServerDisplayList(ui, qtrue);
        return qtrue;
    }
    qfalse
}

fn UI_OpponentName_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            UI_PriorOpponent(ui);
        } else {
            UI_NextOpponent(ui);
        }
        return qtrue;
    }
    qfalse
}

fn UI_BotName_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let game: c_int = c_ftoi(trap_Cvar_VariableValue(c"g_gametype"));
        let mut value: c_int = ui.uiInfo.botIndex;

        if key == K_MOUSE2 as c_int {
            value = value.wrapping_sub(1);
        } else {
            value = value.wrapping_add(1);
        }

        if game >= GT_TEAM {
            if value >= ui.uiInfo.characterCount + 2 {
                value = 0;
            } else if value < 0 {
                value = ui.uiInfo.characterCount + 2 - 1;
            }
        } else {
            if value >= UI_GetNumBots(ui) + 2 {
                value = 0;
            } else if value < 0 {
                value = UI_GetNumBots(ui) + 2 - 1;
            }
        }
        ui.uiInfo.botIndex = value;
        return qtrue;
    }
    qfalse
}

fn UI_BotSkill_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui.uiInfo.skillIndex = ui.uiInfo.skillIndex.wrapping_sub(1);
        } else {
            ui.uiInfo.skillIndex = ui.uiInfo.skillIndex.wrapping_add(1);
        }
        if ui.uiInfo.skillIndex >= numSkillLevels {
            ui.uiInfo.skillIndex = 0;
        } else if ui.uiInfo.skillIndex < 0 {
            ui.uiInfo.skillIndex = numSkillLevels - 1;
        }
        return qtrue;
    }
    qfalse
}

fn UI_RedBlue_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        ui.uiInfo.redBlue ^= 1;
        return qtrue;
    }
    qfalse
}

fn UI_Crosshair_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if key == K_MOUSE2 as c_int {
            ui.uiInfo.currentCrosshair = ui.uiInfo.currentCrosshair.wrapping_sub(1);
        } else {
            ui.uiInfo.currentCrosshair = ui.uiInfo.currentCrosshair.wrapping_add(1);
        }

        if ui.uiInfo.currentCrosshair >= NUM_CROSSHAIRS {
            ui.uiInfo.currentCrosshair = 0;
        } else if ui.uiInfo.currentCrosshair < 0 {
            ui.uiInfo.currentCrosshair = NUM_CROSSHAIRS - 1;
        }
        trap_Cvar_Set(c"cg_drawCrosshair", &va!(c"%d", ui.uiInfo.currentCrosshair));
        return qtrue;
    }
    qfalse
}

fn UI_SelectedPlayer_HandleKey(ui: &mut UiState, _flags: c_int, _special: &mut f32, key: c_int) -> qboolean {
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        let mut selected: c_int;

        UI_BuildPlayerList(ui);
        if ui.uiInfo.teamLeader == 0 {
            return qfalse;
        }
        selected = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer"));

        if key == K_MOUSE2 as c_int {
            selected = selected.wrapping_sub(1);
        } else {
            selected = selected.wrapping_add(1);
        }

        if selected > ui.uiInfo.myTeamCount {
            selected = 0;
        } else if selected < 0 {
            selected = ui.uiInfo.myTeamCount;
        }

        if selected == ui.uiInfo.myTeamCount {
            trap_Cvar_Set(c"cg_selectedPlayerName", c"Everyone");
        } else {
            trap_Cvar_Set(
c"cg_selectedPlayerName", &cstr(&at(&ui.uiInfo.teamNames, selected)));
        }
        trap_Cvar_Set(c"cg_selectedPlayer", &va!(c"%d", selected));
    }
    qfalse
}

fn UI_OwnerDrawHandleKey(ui: &mut UiState, ownerDraw: c_int, flags: c_int, special: &mut f32, key: c_int) -> qboolean {
    match ownerDraw {
        UI_HANDICAP => {
            return UI_Handicap_HandleKey(ui, flags, special, key);
        }
        UI_EFFECTS => {
            return UI_Effects_HandleKey(ui, flags, special, key);
        }
        UI_CLANNAME => {
            return UI_ClanName_HandleKey(ui, flags, special, key);
        }
        UI_GAMETYPE => {
            return UI_GameType_HandleKey(ui, flags, special, key, qtrue);
        }
        UI_NETGAMETYPE => {
            return UI_NetGameType_HandleKey(ui, flags, special, key);
        }
        UI_JOINGAMETYPE => {
            return UI_JoinGameType_HandleKey(ui, flags, special, key);
        }
        UI_SKILL => {
            return UI_Skill_HandleKey(ui, flags, special, key);
        }
        UI_BLUETEAMNAME => {
            return UI_TeamName_HandleKey(ui, flags, special, key, qtrue);
        }
        UI_REDTEAMNAME => {
            return UI_TeamName_HandleKey(ui, flags, special, key, qfalse);
        }
        UI_BLUETEAM1 | UI_BLUETEAM2 | UI_BLUETEAM3 | UI_BLUETEAM4 | UI_BLUETEAM5 => {
            UI_TeamMember_HandleKey(ui, flags, special, key, qtrue, ownerDraw - UI_BLUETEAM1 + 1);
        }
        UI_REDTEAM1 | UI_REDTEAM2 | UI_REDTEAM3 | UI_REDTEAM4 | UI_REDTEAM5 => {
            UI_TeamMember_HandleKey(ui, flags, special, key, qfalse, ownerDraw - UI_REDTEAM1 + 1);
        }
        UI_NETSOURCE => {
            UI_NetSource_HandleKey(ui, flags, special, key);
        }
        UI_NETFILTER => {
            UI_NetFilter_HandleKey(ui, flags, special, key);
        }
        UI_OPPONENT_NAME => {
            UI_OpponentName_HandleKey(ui, flags, special, key);
        }
        UI_BOTNAME => {
            return UI_BotName_HandleKey(ui, flags, special, key);
        }
        UI_BOTSKILL => {
            return UI_BotSkill_HandleKey(ui, flags, special, key);
        }
        UI_REDBLUE => {
            UI_RedBlue_HandleKey(ui, flags, special, key);
        }
        UI_CROSSHAIR => {
            UI_Crosshair_HandleKey(ui, flags, special, key);
        }
        UI_SELECTEDPLAYER => {
            UI_SelectedPlayer_HandleKey(ui, flags, special, key);
        }
        _ => {}
    }

    qfalse
}

fn UI_GetValue(_ui: &mut UiState, _ownerDraw: c_int) -> f32 {
    0.0
}

/*
=================
UI_ServersSort
=================
*/
pub fn UI_ServersSort(ui: &mut UiState, column: c_int, force: qboolean) {
    if force == 0 {
        if ui.uiInfo.serverStatus.sortKey == column {
            return;
        }
    }

    ui.uiInfo.serverStatus.sortKey = column;
    // qsort of the display list with UI_ServersQsortCompare (the engine's
    // comparison of two servers); stable
    let source = ui.cv.ui_netSource.integer;
    let sortKey = ui.uiInfo.serverStatus.sortKey;
    let sortDir = ui.uiInfo.serverStatus.sortDir;
    let n = (ui.uiInfo.serverStatus.numDisplayServers.max(0) as usize).min(ui.uiInfo.serverStatus.displayServers.len());
    ui.uiInfo.serverStatus.displayServers[..n]
        .sort_by(|a, b| trap_LAN_CompareServers(source, sortKey, sortDir, *a, *b).cmp(&0));
}

// (UI_StartSinglePlayer is commented out in the C)

/*
===============
UI_LoadMods
===============
*/
fn UI_LoadMods(ui: &mut UiState) {
    let numdirs: c_int;
    let mut dirlist: [c_char; 2048] = [0; 2048];
    let mut p: usize;
    let mut i: c_int;

    ui.uiInfo.modList.clear();
    numdirs = trap_FS_GetFileList(c"$modlist", c"", &mut dirlist);
    p = 0;
    i = 0;
    while i < numdirs {
        if p >= dirlist.len() {
            break;
        }
        let dir = cstr(&dirlist[p..]);
        let dirlen = dir.to_bytes().len() + 1;
        let descr = cstr(&dirlist[(p + dirlen).min(dirlist.len())..]);
        let modName = String_Alloc(ui, Some(&dir));
        let modDescr = String_Alloc(ui, Some(&descr));
        ui.uiInfo.modList.push(modInfo_t { modName, modDescr });
        p += dirlen + descr.to_bytes().len() + 1;
        if ui.uiInfo.modList.len() >= MAX_MODS as usize {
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
fn UI_LoadTeams(ui: &mut UiState) {
    let mut teamList: [c_char; 4096] = [0; 4096];
    let mut i: c_int;
    let count: c_int;

    count = trap_FS_GetFileList(c"", c"team", &mut teamList);

    if count != 0 {
        let mut p = 0usize;
        i = 0;
        while i < count {
            if p >= teamList.len() {
                break;
            }
            let teamName = cstr(&teamList[p..]);
            let len = teamName.to_bytes().len();
            UI_ParseTeamInfo(ui, &teamName);
            p += len + 1;
            i += 1;
        }
    }
}

/*
===============
UI_LoadMovies
===============
*/
fn UI_LoadMovies(ui: &mut UiState) {
    let mut movielist: [c_char; 4096] = [0; 4096];
    let mut i: c_int;

    let mut count = trap_FS_GetFileList(c"video", c"roq", &mut movielist);
    ui.uiInfo.movieList.clear();

    if count != 0 {
        if count > MAX_MOVIES {
            count = MAX_MOVIES;
        }
        let mut p = 0usize;
        i = 0;
        while i < count {
            if p >= movielist.len() {
                break;
            }
            let len = strlen_c(&movielist[p..]);
            // (a name shorter than 4: the C compares from before the name,
            // see the module doc)
            if len >= 4 && Q_stricmp(&cstr(&movielist[p + len - 4..]), c".roq") == 0 {
                movielist[p + len - 4] = 0;
            }
            Q_strupr(&mut movielist[p..]);
            let name = String_Alloc(ui, Some(&cstr(&movielist[p..])));
            ui.uiInfo.movieList.push(name);
            p += len + 1;
            i += 1;
        }
    }
}

/*
===============
UI_LoadDemos
===============
*/
fn UI_LoadDemos(ui: &mut UiState) {
    let mut demolist: [c_char; 4096] = [0; 4096];
    let mut demoExt: [c_char; 32] = [0; 32];
    let mut i: c_int;

    com_sprintf!(&mut demoExt, c"dm_%d", c_ftoi(trap_Cvar_VariableValue(c"protocol")));

    let mut count = trap_FS_GetFileList(c"demos", &cstr(&demoExt), &mut demolist);
    ui.uiInfo.demoList.clear();

    com_sprintf!(&mut demoExt, c".dm_%d", c_ftoi(trap_Cvar_VariableValue(c"protocol")));

    if count != 0 {
        if count > MAX_DEMOS {
            count = MAX_DEMOS;
        }
        let mut p = 0usize;
        i = 0;
        while i < count {
            if p >= demolist.len() {
                break;
            }
            let len = strlen_c(&demolist[p..]);
            let extLen: usize = strlen_c(&demoExt);
            // (a name shorter than the extension: the C compares from before
            // the name, see the module doc)
            if len >= extLen && Q_stricmp(&cstr(&demolist[p + len - extLen..]), &cstr(&demoExt)) == 0 {
                demolist[p + len - extLen] = 0;
            }
            Q_strupr(&mut demolist[p..]);
            let name = String_Alloc(ui, Some(&cstr(&demolist[p..])));
            ui.uiInfo.demoList.push(name);
            p += len + 1;
            i += 1;
        }
    }
}

fn UI_SetNextMap(ui: &mut UiState, actual: c_int, index: c_int) -> qboolean {
    let mut i: c_int;
    i = actual + 1;
    while i < ui.uiInfo.mapCount {
        if ui.uiInfo.mapList[i as usize].active != 0 {
            Menu_SetFeederSelection(ui, None, FEEDER_MAPS, index + 1, Some(c"skirmish"));
            return qtrue;
        }
        i += 1;
    }
    qfalse
}

fn UI_StartSkirmish(ui: &mut UiState, next: qboolean) {
    let mut i: c_int;
    let mut k: c_int;
    let g: c_int;
    let mut delay: c_int;
    let mut temp: c_int;
    let skill: f32;
    let mut buff: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

    if next != 0 {
        let mut actual: c_int = 0;
        let index: c_int = c_ftoi(trap_Cvar_VariableValue(c"ui_mapIndex"));
        UI_MapCountByGameType(ui, qtrue);
        UI_SelectedMap(ui, index, &mut actual);
        if UI_SetNextMap(ui, actual, index) != 0 {
        } else {
            UI_GameType_HandleKey(ui, 0, &mut 0.0, K_MOUSE1 as c_int, qfalse);
            UI_MapCountByGameType(ui, qtrue);
            Menu_SetFeederSelection(ui, None, FEEDER_MAPS, 0, Some(c"skirmish"));
        }
    }

    g = at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum;
    trap_Cvar_SetValue(c"g_gametype", g as f32);
    let map = at(&ui.uiInfo.mapList, ui.cv.ui_currentMap.integer);
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &va!(c"wait ; wait ; map %s\n", ui.pn(map.mapLoadName)));
    skill = trap_Cvar_VariableValue(c"g_spSkill");
    trap_Cvar_Set(c"ui_scoreMap", ui.ps(map.mapName));

    k = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_opponentName"));

    trap_Cvar_Set(c"ui_singlePlayerActive", c"1");

    // set up sp overrides, will be replaced on postgame
    temp = c_ftoi(trap_Cvar_VariableValue(c"capturelimit"));
    trap_Cvar_Set(c"ui_saveCaptureLimit", &va!(c"%i", temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"fraglimit"));
    trap_Cvar_Set(c"ui_saveFragLimit", &va!(c"%i", temp));

    UI_SetCapFragLimits(ui, qfalse);

    temp = c_ftoi(trap_Cvar_VariableValue(c"cg_drawTimer"));
    trap_Cvar_Set(c"ui_drawTimer", &va!(c"%i", temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"g_doWarmup"));
    trap_Cvar_Set(c"ui_doWarmup", &va!(c"%i", temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"g_friendlyFire"));
    trap_Cvar_Set(c"ui_friendlyFire", &va!(c"%i", temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"sv_maxClients"));
    trap_Cvar_Set(c"ui_maxClients", &va!(c"%i", temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"g_warmup"));
    trap_Cvar_Set(c"ui_Warmup", &va!(c"%i", temp));
    temp = c_ftoi(trap_Cvar_VariableValue(c"sv_pure"));
    trap_Cvar_Set(c"ui_pure", &va!(c"%i", temp));

    trap_Cvar_Set(c"cg_cameraOrbit", c"0");
    trap_Cvar_Set(c"cg_thirdPerson", c"0");
    trap_Cvar_Set(c"cg_drawTimer", c"1");
    trap_Cvar_Set(c"g_doWarmup", c"1");
    trap_Cvar_Set(c"g_warmup", c"15");
    trap_Cvar_Set(c"sv_pure", c"0");
    trap_Cvar_Set(c"g_friendlyFire", c"0");
    trap_Cvar_Set(c"g_redTeam", &UI_Cvar_VariableString(c"ui_teamName"));
    trap_Cvar_Set(c"g_blueTeam", &UI_Cvar_VariableString(c"ui_opponentName"));

    if trap_Cvar_VariableValue(c"ui_recordSPDemo") != 0.0 {
        com_sprintf!(&mut buff, c"%s_%i", ui.pn(map.mapLoadName), g);
        trap_Cvar_Set(c"ui_recordSPDemoName", &cstr(&buff));
    }

    delay = 500;

    if g == GT_TOURNAMENT {
        trap_Cvar_Set(c"sv_maxClients", c"2");
        // ("wait ; addbot %s %f "", %i \n": the "" ends and restarts the literal)
        com_sprintf!(&mut buff, c"wait ; addbot %s %f , %i \n", ui.pn(map.opponentName), skill as f64, delay);
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &cstr(&buff));
    } else {
        temp = map.teamMembers.wrapping_mul(2);
        trap_Cvar_Set(c"sv_maxClients", &va!(c"%d", temp));
        i = 0;
        while i < map.teamMembers {
            let member = at(&at(&ui.uiInfo.teamList, k).teamMembers, i);
            let ai = UI_AIFromName(ui, ui.pn(member));
            com_sprintf!(
                &mut buff,
                c"addbot %s %f %s %i %s\n",
                &ai,
                skill as f64,
                if g == GT_FFA { c"" } else { c"Blue" },
                delay,
                ui.pn(member),
            );
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &cstr(&buff));
            delay = delay.wrapping_add(500);
            i += 1;
        }
        k = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));
        i = 0;
        while i < map.teamMembers.wrapping_sub(1) {
            let member = at(&at(&ui.uiInfo.teamList, k).teamMembers, i);
            let ai = UI_AIFromName(ui, ui.pn(member));
            com_sprintf!(
                &mut buff,
                c"addbot %s %f %s %i %s\n",
                &ai,
                skill as f64,
                if g == GT_FFA { c"" } else { c"Red" },
                delay,
                ui.pn(member),
            );
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &cstr(&buff));
            delay = delay.wrapping_add(500);
            i += 1;
        }
    }
    if g >= GT_TEAM {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"wait 5; team Red\n");
    }
}

fn UI_Update(_ui: &mut UiState, name: &CStr) {
    let val: c_int = c_ftoi(trap_Cvar_VariableValue(name));

    if Q_stricmp(name, c"ui_SetName") == 0 {
        trap_Cvar_Set(c"name", &UI_Cvar_VariableString(c"ui_Name"));
    } else if Q_stricmp(name, c"ui_setRate") == 0 {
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
    } else if Q_stricmp(name, c"ui_GetName") == 0 {
        trap_Cvar_Set(c"ui_Name", &UI_Cvar_VariableString(c"name"));
    } else if Q_stricmp(name, c"r_colorbits") == 0 {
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
    } else if Q_stricmp(name, c"r_lodbias") == 0 {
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
    } else if Q_stricmp(name, c"ui_glCustom") == 0 {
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
    } else if Q_stricmp(name, c"ui_mousePitch") == 0 {
        if val == 0 {
            trap_Cvar_SetValue(c"m_pitch", 0.022f32);
        } else {
            trap_Cvar_SetValue(c"m_pitch", -0.022f32);
        }
    }
}

/// The menu script's command (ui_shared's runScript): `args` is the script
/// after the command's name.
fn UI_RunMenuScript(ui: &mut UiState, args: &mut Option<&[c_char]>) {
    let mut name_p: Option<PStr> = None;
    let mut name2_p: Option<PStr> = None;
    let mut buff = [0 as c_char; 1024];

    if String_Parse(ui, args, &mut name_p) != 0 {
        let name = ui.ps(name_p).to_owned();
        let name = &*name;
        if Q_stricmp(name, c"StartServer") == 0 {
            let mut i: c_int;
            let mut clients: c_int;
            let oldclients: c_int;
            let skill: f32;
            trap_Cvar_Set(c"cg_thirdPerson", c"0");
            trap_Cvar_Set(c"cg_cameraOrbit", c"0");
            trap_Cvar_Set(c"ui_singlePlayerActive", c"0");
            trap_Cvar_SetValue(c"dedicated", Com_Clamp(0.0, 2.0, ui.cv.ui_dedicated.integer as f32));
            trap_Cvar_SetValue(
                c"g_gametype",
                Com_Clamp(0.0, 8.0, at(&ui.uiInfo.gameTypes, ui.cv.ui_netGameType.integer).gtEnum as f32),
            );
            trap_Cvar_Set(c"g_redTeam", &UI_Cvar_VariableString(c"ui_teamName"));
            trap_Cvar_Set(c"g_blueTeam", &UI_Cvar_VariableString(c"ui_opponentName"));
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                &va!(
                    c"wait ; wait ; map %s\n",
                    ui.pn(at(&ui.uiInfo.mapList, ui.cv.ui_currentNetMap.integer).mapLoadName)
                ),
            );
            skill = trap_Cvar_VariableValue(c"g_spSkill");
            // set max clients based on spots
            oldclients = c_ftoi(trap_Cvar_VariableValue(c"sv_maxClients"));
            clients = 0;
            i = 0;
            while i < PLAYERS_PER_TEAM {
                let mut bot: c_int = c_ftoi(trap_Cvar_VariableValue(&va!(c"ui_blueteam%i", i + 1)));
                if bot >= 0 {
                    clients += 1;
                }
                bot = c_ftoi(trap_Cvar_VariableValue(&va!(c"ui_redteam%i", i + 1)));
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

            trap_Cvar_Set(c"sv_maxClients", &va!(c"%d", clients));

            i = 0;
            while i < PLAYERS_PER_TEAM {
                let mut bot: c_int = c_ftoi(trap_Cvar_VariableValue(&va!(c"ui_blueteam%i", i + 1)));
                if bot > 1 {
                    if ui.cv.ui_actualNetGameType.integer >= GT_TEAM {
                        com_sprintf!(
                            &mut buff,
                            c"addbot %s %f %s\n",
                            ui.pn(at(&ui.uiInfo.characterList, bot - 2).name),
                            skill as f64,
                            c"Blue",
                        );
                    } else {
                        com_sprintf!(&mut buff, c"addbot %s %f \n", &UI_GetBotNameByNumber(ui, bot - 2), skill as f64);
                    }
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &cstr(&buff));
                }
                bot = c_ftoi(trap_Cvar_VariableValue(&va!(c"ui_redteam%i", i + 1)));
                if bot > 1 {
                    if ui.cv.ui_actualNetGameType.integer >= GT_TEAM {
                        com_sprintf!(
                            &mut buff,
                            c"addbot %s %f %s\n",
                            ui.pn(at(&ui.uiInfo.characterList, bot - 2).name),
                            skill as f64,
                            c"Red",
                        );
                    } else {
                        com_sprintf!(&mut buff, c"addbot %s %f \n", &UI_GetBotNameByNumber(ui, bot - 2), skill as f64);
                    }
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &cstr(&buff));
                }
                i += 1;
            }
        } else if Q_stricmp(name, c"updateSPMenu") == 0 {
            UI_SetCapFragLimits(ui, qtrue);
            UI_MapCountByGameType(ui, qtrue);
            let cur = ui.cv.ui_currentMap.integer;
            ui.cv.ui_mapIndex.integer = UI_GetIndexFromSelection(ui, cur);
            let mapIndex = ui.cv.ui_mapIndex.integer;
            trap_Cvar_Set(c"ui_mapIndex", &va!(c"%d", mapIndex));
            Menu_SetFeederSelection(ui, None, FEEDER_MAPS, mapIndex, Some(c"skirmish"));
            UI_GameType_HandleKey(ui, 0, &mut 0.0, K_MOUSE1 as c_int, qfalse);
            UI_GameType_HandleKey(ui, 0, &mut 0.0, K_MOUSE2 as c_int, qfalse);
        } else if Q_stricmp(name, c"resetDefaults") == 0 {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"exec default.cfg\n");
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"cvar_restart\n");
            Controls_SetDefaults(ui);
            trap_Cvar_Set(c"com_introPlayed", c"1");
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"vid_restart\n");
        } else if Q_stricmp(name, c"getCDKey") == 0 {
            let mut out = [0 as c_char; 17];
            trap_GetCDKey(&mut buff[..17]);
            trap_Cvar_Set(c"cdkey1", c"");
            trap_Cvar_Set(c"cdkey2", c"");
            trap_Cvar_Set(c"cdkey3", c"");
            trap_Cvar_Set(c"cdkey4", c"");
            if strlen_c(&buff) == CDKEY_LEN as usize {
                Q_strncpyz(&mut out[..5], &cstr(&buff));
                trap_Cvar_Set(c"cdkey1", &cstr(&out));
                Q_strncpyz(&mut out[..5], &cstr(&buff[4..]));
                trap_Cvar_Set(c"cdkey2", &cstr(&out));
                Q_strncpyz(&mut out[..5], &cstr(&buff[8..]));
                trap_Cvar_Set(c"cdkey3", &cstr(&out));
                Q_strncpyz(&mut out[..5], &cstr(&buff[12..]));
                trap_Cvar_Set(c"cdkey4", &cstr(&out));
            }
        } else if Q_stricmp(name, c"verifyCDKey") == 0 {
            buff[0] = 0;
            Q_strcat(&mut buff, &UI_Cvar_VariableString(c"cdkey1"));
            Q_strcat(&mut buff, &UI_Cvar_VariableString(c"cdkey2"));
            Q_strcat(&mut buff, &UI_Cvar_VariableString(c"cdkey3"));
            Q_strcat(&mut buff, &UI_Cvar_VariableString(c"cdkey4"));
            trap_Cvar_Set(c"cdkey", &cstr(&buff));
            if trap_VerifyCDKey(&cstr(&buff), Some(&UI_Cvar_VariableString(c"cdkeychecksum"))) {
                trap_Cvar_Set(c"ui_cdkeyvalid", c"CD Key Appears to be valid.");
                trap_SetCDKey(&cstr(&buff));
            } else {
                trap_Cvar_Set(c"ui_cdkeyvalid", c"CD Key does not appear to be valid.");
            }
        } else if Q_stricmp(name, c"loadArenas") == 0 {
            UI_LoadArenas(ui);
            UI_MapCountByGameType(ui, qfalse);
            Menu_SetFeederSelection(ui, None, FEEDER_ALLMAPS, 0, Some(c"createserver"));
        } else if Q_stricmp(name, c"saveControls") == 0 {
            Controls_SetConfig(ui, qtrue);
        } else if Q_stricmp(name, c"loadControls") == 0 {
            Controls_GetConfig(ui);
        } else if Q_stricmp(name, c"clearError") == 0 {
            trap_Cvar_Set(c"com_errorMessage", c"");
        } else if Q_stricmp(name, c"loadGameInfo") == 0 {
            // (#ifdef PRE_RELEASE_TADEMO: demogameinfo.txt)
            UI_ParseGameInfo(ui, c"gameinfo.txt");
            UI_LoadBestScores(
                ui,
                at(&ui.uiInfo.mapList, ui.cv.ui_currentMap.integer).mapLoadName,
                at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum,
            );
        } else if Q_stricmp(name, c"resetScores") == 0 {
            UI_ClearScores();
        } else if Q_stricmp(name, c"RefreshServers") == 0 {
            UI_StartServerRefresh(ui, qtrue);
            UI_BuildServerDisplayList(ui, qtrue);
        } else if Q_stricmp(name, c"RefreshFilter") == 0 {
            UI_StartServerRefresh(ui, qfalse);
            UI_BuildServerDisplayList(ui, qtrue);
        } else if Q_stricmp(name, c"RunSPDemo") == 0 {
            if ui.uiInfo.demoAvailable != 0 {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    &va!(
                        c"demo %s_%i\n",
                        ui.pn(at(&ui.uiInfo.mapList, ui.cv.ui_currentMap.integer).mapLoadName),
                        at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum,
                    ),
                );
            }
        } else if Q_stricmp(name, c"LoadDemos") == 0 {
            UI_LoadDemos(ui);
        } else if Q_stricmp(name, c"LoadMovies") == 0 {
            UI_LoadMovies(ui);
        } else if Q_stricmp(name, c"LoadMods") == 0 {
            UI_LoadMods(ui);
        } else if Q_stricmp(name, c"playMovie") == 0 {
            if ui.uiInfo.previewMovie >= 0 {
                trap_CIN_StopCinematic(ui.uiInfo.previewMovie);
            }
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                &va!(c"cinematic %s.roq 2\n", ui.pn(at(&ui.uiInfo.movieList, ui.uiInfo.movieIndex))),
            );
        } else if Q_stricmp(name, c"RunMod") == 0 {
            trap_Cvar_Set(c"fs_game", ui.ps(at(&ui.uiInfo.modList, ui.uiInfo.modIndex).modName));
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"vid_restart;");
        } else if Q_stricmp(name, c"RunDemo") == 0 {
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                &va!(c"demo %s\n", ui.pn(at(&ui.uiInfo.demoList, ui.uiInfo.demoIndex))),
            );
        } else if Q_stricmp(name, c"Quake3") == 0 {
            trap_Cvar_Set(c"fs_game", c"");
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"vid_restart;");
        } else if Q_stricmp(name, c"closeJoin") == 0 {
            if ui.uiInfo.serverStatus.refreshActive != 0 {
                UI_StopServerRefresh(ui);
                ui.uiInfo.serverStatus.nextDisplayRefresh = 0;
                ui.uiInfo.nextServerStatusRefresh = 0;
                ui.uiInfo.nextFindPlayerRefresh = 0;
                UI_BuildServerDisplayList(ui, qtrue);
            } else {
                Menus_CloseByName(ui, c"joinserver");
                Menus_OpenByName(ui, c"main");
            }
        } else if Q_stricmp(name, c"StopRefresh") == 0 {
            UI_StopServerRefresh(ui);
            ui.uiInfo.serverStatus.nextDisplayRefresh = 0;
            ui.uiInfo.nextServerStatusRefresh = 0;
            ui.uiInfo.nextFindPlayerRefresh = 0;
        } else if Q_stricmp(name, c"UpdateFilter") == 0 {
            if ui.cv.ui_netSource.integer == AS_LOCAL {
                UI_StartServerRefresh(ui, qtrue);
            }
            UI_BuildServerDisplayList(ui, qtrue);
            UI_FeederSelection(ui, FEEDER_SERVERS as f32, 0);
        } else if Q_stricmp(name, c"ServerStatus") == 0 {
            trap_LAN_GetServerAddressString(
                ui.cv.ui_netSource.integer,
                at(&ui.uiInfo.serverStatus.displayServers, ui.uiInfo.serverStatus.currentServer),
                &mut ui.uiInfo.serverStatusAddress,
            );
            UI_BuildServerStatus(ui, qtrue);
        } else if Q_stricmp(name, c"FoundPlayerServerStatus") == 0 {
            let addr = at_or(&ui.uiInfo.foundPlayerServerAddresses, ui.uiInfo.currentFoundPlayerServer, [0; 64]);
            Q_strncpyz(&mut ui.uiInfo.serverStatusAddress, &cstr(&addr));
            UI_BuildServerStatus(ui, qtrue);
            Menu_SetFeederSelection(ui, None, FEEDER_FINDPLAYER, 0, None);
        } else if Q_stricmp(name, c"FindPlayer") == 0 {
            UI_BuildFindPlayerList(ui, qtrue);
            // clear the displayed server status info
            ui.uiInfo.serverStatusInfo.lines.clear();
            Menu_SetFeederSelection(ui, None, FEEDER_FINDPLAYER, 0, None);
        } else if Q_stricmp(name, c"JoinServer") == 0 {
            trap_Cvar_Set(c"cg_thirdPerson", c"0");
            trap_Cvar_Set(c"cg_cameraOrbit", c"0");
            trap_Cvar_Set(c"ui_singlePlayerActive", c"0");
            if ui.uiInfo.serverStatus.currentServer >= 0
                && ui.uiInfo.serverStatus.currentServer < ui.uiInfo.serverStatus.numDisplayServers
            {
                trap_LAN_GetServerAddressString(
                    ui.cv.ui_netSource.integer,
                    at(&ui.uiInfo.serverStatus.displayServers, ui.uiInfo.serverStatus.currentServer),
                    &mut buff,
                );
                trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &va!(c"connect %s\n", &buff));
            }
        } else if Q_stricmp(name, c"FoundPlayerJoinServer") == 0 {
            trap_Cvar_Set(c"ui_singlePlayerActive", c"0");
            if ui.uiInfo.currentFoundPlayerServer >= 0
                && ui.uiInfo.currentFoundPlayerServer < ui.uiInfo.numFoundPlayerServers
            {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    &va!(
                        c"connect %s\n",
                        &at_or(&ui.uiInfo.foundPlayerServerAddresses, ui.uiInfo.currentFoundPlayerServer, [0; 64]),
                    ),
                );
            }
        } else if Q_stricmp(name, c"Quit") == 0 {
            trap_Cvar_Set(c"ui_singlePlayerActive", c"0");
            trap_Cmd_ExecuteText(EXEC_NOW as c_int, c"quit");
        } else if Q_stricmp(name, c"Controls") == 0 {
            trap_Cvar_Set(c"cl_paused", c"1");
            trap_Key_SetCatcher(KEYCATCH_UI);
            Menus_CloseAll(ui);
            Menus_ActivateByName(ui, c"setup_menu2");
        } else if Q_stricmp(name, c"Leave") == 0 {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"disconnect\n");
            trap_Key_SetCatcher(KEYCATCH_UI);
            Menus_CloseAll(ui);
            Menus_ActivateByName(ui, c"main");
        } else if Q_stricmp(name, c"ServerSort") == 0 {
            let mut sortColumn: c_int = 0;
            if Int_Parse(args, &mut sortColumn) != 0 {
                // if same column we're already sorting on then flip the direction
                if sortColumn == ui.uiInfo.serverStatus.sortKey {
                    ui.uiInfo.serverStatus.sortDir = (ui.uiInfo.serverStatus.sortDir == 0) as c_int;
                }
                // make sure we sort again
                UI_ServersSort(ui, sortColumn, qtrue);
            }
        } else if Q_stricmp(name, c"nextSkirmish") == 0 {
            UI_StartSkirmish(ui, qtrue);
        } else if Q_stricmp(name, c"SkirmishStart") == 0 {
            UI_StartSkirmish(ui, qfalse);
        } else if Q_stricmp(name, c"closeingame") == 0 {
            trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
            trap_Key_ClearStates();
            trap_Cvar_Set(c"cl_paused", c"0");
            Menus_CloseAll(ui);
        } else if Q_stricmp(name, c"voteMap") == 0 {
            if ui.cv.ui_currentNetMap.integer >= 0 && ui.cv.ui_currentNetMap.integer < ui.uiInfo.mapCount {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    &va!(
                        c"callvote map %s\n",
                        ui.pn(at(&ui.uiInfo.mapList, ui.cv.ui_currentNetMap.integer).mapLoadName)
                    ),
                );
            }
        } else if Q_stricmp(name, c"voteKick") == 0 {
            if ui.uiInfo.playerIndex >= 0 && ui.uiInfo.playerIndex < ui.uiInfo.playerCount {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    &va!(c"callvote kick %s\n", &at(&ui.uiInfo.playerNames, ui.uiInfo.playerIndex)),
                );
            }
        } else if Q_stricmp(name, c"voteGame") == 0 {
            if ui.cv.ui_netGameType.integer >= 0 && ui.cv.ui_netGameType.integer < (ui.uiInfo.gameTypes.len() as c_int) {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    &va!(c"callvote g_gametype %i\n", at(&ui.uiInfo.gameTypes, ui.cv.ui_netGameType.integer).gtEnum),
                );
            }
        } else if Q_stricmp(name, c"voteLeader") == 0 {
            if ui.uiInfo.teamIndex >= 0 && ui.uiInfo.teamIndex < ui.uiInfo.myTeamCount {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    &va!(c"callteamvote leader %s\n", &at(&ui.uiInfo.teamNames, ui.uiInfo.teamIndex)),
                );
            }
        } else if Q_stricmp(name, c"addBot") == 0 {
            if trap_Cvar_VariableValue(c"g_gametype") >= GT_TEAM as f32 {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    &va!(
                        c"addbot %s %i %s\n",
                        ui.pn(at(&ui.uiInfo.characterList, ui.uiInfo.botIndex).name),
                        ui.uiInfo.skillIndex.wrapping_add(1),
                        if ui.uiInfo.redBlue == 0 { c"Red" } else { c"Blue" },
                    ),
                );
            } else {
                trap_Cmd_ExecuteText(
                    EXEC_APPEND as c_int,
                    &va!(
                        c"addbot %s %i %s\n",
                        &UI_GetBotNameByNumber(ui, ui.uiInfo.botIndex),
                        ui.uiInfo.skillIndex.wrapping_add(1),
                        if ui.uiInfo.redBlue == 0 { c"Red" } else { c"Blue" },
                    ),
                );
            }
        } else if Q_stricmp(name, c"addFavorite") == 0 {
            if ui.cv.ui_netSource.integer != AS_FAVORITES {
                let mut hostname = [0 as c_char; MAX_NAME_LENGTH as usize];
                let mut addr = [0 as c_char; MAX_NAME_LENGTH as usize];
                let res: c_int;

                trap_LAN_GetServerInfo(
                    ui.cv.ui_netSource.integer,
                    at(&ui.uiInfo.serverStatus.displayServers, ui.uiInfo.serverStatus.currentServer),
                    &mut buff[..MAX_STRING_CHARS as usize],
                );
                addr[0] = 0;
                hostname[0] = addr[0];
                Q_strncpyz(&mut hostname, &Info_ValueForKey(&cstr(&buff), c"hostname"));
                Q_strncpyz(&mut addr, &Info_ValueForKey(&cstr(&buff), c"addr"));
                if strlen_c(&hostname) > 0 && strlen_c(&addr) > 0 {
                    res = trap_LAN_AddServer(AS_FAVORITES, &cstr(&hostname), &cstr(&addr));
                    if res == 0 {
                        // server already in the list
                        com_printf!(c"Favorite already in list\n");
                    } else if res == -1 {
                        // list full
                        com_printf!(c"Favorite list full\n");
                    } else {
                        // successfully added
                        com_printf!(c"Added favorite server %s\n", &addr);
                    }
                }
            }
        } else if Q_stricmp(name, c"deleteFavorite") == 0 {
            if ui.cv.ui_netSource.integer == AS_FAVORITES {
                let mut addr = [0 as c_char; MAX_NAME_LENGTH as usize];
                trap_LAN_GetServerInfo(
                    ui.cv.ui_netSource.integer,
                    at(&ui.uiInfo.serverStatus.displayServers, ui.uiInfo.serverStatus.currentServer),
                    &mut buff[..MAX_STRING_CHARS as usize],
                );
                addr[0] = 0;
                Q_strncpyz(&mut addr, &Info_ValueForKey(&cstr(&buff), c"addr"));
                if strlen_c(&addr) > 0 {
                    trap_LAN_RemoveServer(AS_FAVORITES, &cstr(&addr));
                }
            }
        } else if Q_stricmp(name, c"createFavorite") == 0 {
            if ui.cv.ui_netSource.integer == AS_FAVORITES {
                let mut hostname = [0 as c_char; MAX_NAME_LENGTH as usize];
                let mut addr = [0 as c_char; MAX_NAME_LENGTH as usize];
                let res: c_int;

                addr[0] = 0;
                hostname[0] = addr[0];
                Q_strncpyz(&mut hostname, &UI_Cvar_VariableString(c"ui_favoriteName"));
                Q_strncpyz(&mut addr, &UI_Cvar_VariableString(c"ui_favoriteAddress"));
                if strlen_c(&hostname) > 0 && strlen_c(&addr) > 0 {
                    res = trap_LAN_AddServer(AS_FAVORITES, &cstr(&hostname), &cstr(&addr));
                    if res == 0 {
                        // server already in the list
                        com_printf!(c"Favorite already in list\n");
                    } else if res == -1 {
                        // list full
                        com_printf!(c"Favorite list full\n");
                    } else {
                        // successfully added
                        com_printf!(c"Added favorite server %s\n", &addr);
                    }
                }
            }
        } else if Q_stricmp(name, c"orders") == 0 {
            let mut orders_p: Option<PStr> = None;
            if String_Parse(ui, args, &mut orders_p) != 0 {
                // (the orders from the menu file are a format for the
                // player's number or name, as in the C)
                let orders = ui.ps(orders_p).to_owned();
                let selectedPlayer: c_int = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer"));
                if selectedPlayer < ui.uiInfo.myTeamCount {
                    trap_Cmd_ExecuteText(
                        EXEC_APPEND as c_int,
                        &va!(&*orders, at(&ui.uiInfo.teamClientNums, selectedPlayer)),
                    );
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"\n");
                } else {
                    let mut i: c_int = 0;
                    while i < ui.uiInfo.myTeamCount {
                        if Q_stricmp(&UI_Cvar_VariableString(c"name"), &cstr(&at(&ui.uiInfo.teamNames, i))) == 0 {
                            i += 1;
                            continue;
                        }
                        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &va!(&*orders, &at(&ui.uiInfo.teamNames, i)));
                        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"\n");
                        i += 1;
                    }
                }
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c"cl_paused", c"0");
                Menus_CloseAll(ui);
            }
        } else if Q_stricmp(name, c"voiceOrdersTeam") == 0 {
            let mut orders_p: Option<PStr> = None;
            if String_Parse(ui, args, &mut orders_p) != 0 {
                let orders = ui.ps(orders_p).to_owned();
                let selectedPlayer: c_int = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer"));
                if selectedPlayer == ui.uiInfo.myTeamCount {
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &orders);
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"\n");
                }
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c"cl_paused", c"0");
                Menus_CloseAll(ui);
            }
        } else if Q_stricmp(name, c"voiceOrders") == 0 {
            let mut orders_p: Option<PStr> = None;
            if String_Parse(ui, args, &mut orders_p) != 0 {
                let orders = ui.ps(orders_p).to_owned();
                let selectedPlayer: c_int = c_ftoi(trap_Cvar_VariableValue(c"cg_selectedPlayer"));
                if selectedPlayer < ui.uiInfo.myTeamCount {
                    trap_Cmd_ExecuteText(
                        EXEC_APPEND as c_int,
                        &va!(&*orders, at(&ui.uiInfo.teamClientNums, selectedPlayer)),
                    );
                    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"\n");
                }
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c"cl_paused", c"0");
                Menus_CloseAll(ui);
            }
        } else if Q_stricmp(name, c"glCustom") == 0 {
            trap_Cvar_Set(c"ui_glCustom", c"4");
        } else if Q_stricmp(name, c"update") == 0 {
            if String_Parse(ui, args, &mut name2_p) != 0 {
                let name2 = ui.ps(name2_p).to_owned();
                UI_Update(ui, &name2);
            }
        } else if Q_stricmp(name, c"setPbClStatus") == 0 {
            let mut stat: c_int = 0;
            if Int_Parse(args, &mut stat) != 0 {
                trap_SetPbClStatus(stat);
            }
        } else {
            com_printf!(c"unknown UI script %s\n", name);
        }
    }
}

fn UI_GetTeamColor(_ui: &mut UiState, color: &mut vec4_t) {
    // empty in the C: ui_shared's Script_SetTeamColor then copies its
    // uninitialised vec4_t (see the module doc); zeros here
    *color = [0.0; 4];
}

/// `a[i]` with the entry a read sees outside the array given (see `at`)
fn at_or<T: Copy>(a: &[T], i: c_int, dflt: T) -> T {
    usize::try_from(i).ok().and_then(|i| a.get(i)).copied().unwrap_or(dflt)
}

/*
==================
UI_MapCountByGameType
==================
*/
fn UI_MapCountByGameType(ui: &mut UiState, singlePlayer: qboolean) -> c_int {
    let mut i: c_int;
    let mut c: c_int;
    let mut game: c_int;
    c = 0;
    game = if singlePlayer != 0 {
        at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum
    } else {
        at(&ui.uiInfo.gameTypes, ui.cv.ui_netGameType.integer).gtEnum
    };
    if game == GT_SINGLE_PLAYER {
        game += 1;
    }
    if game == GT_TEAM {
        game = GT_FFA;
    }

    i = 0;
    while i < ui.uiInfo.mapCount {
        if let Some(m) = at_mut(&mut ui.uiInfo.mapList, i) {
            m.active = qfalse;
            if m.typeBits & 1i32.wrapping_shl(game as u32) != 0 {
                if singlePlayer != 0 {
                    if m.typeBits & (1 << GT_SINGLE_PLAYER) == 0 {
                        i += 1;
                        continue;
                    }
                }
                c += 1;
                m.active = qtrue;
            }
        }
        i += 1;
    }
    c
}

pub fn UI_hasSkinForBase(base: &CStr, team: &CStr) -> qboolean {
    let mut test = [0 as c_char; 1024];

    com_sprintf!(&mut test, c"models/players/%s/%s/lower_default.skin", base, team);

    if trap_FS_FOpenFile(&cstr(&test), None, FS_READ) != 0 {
        return qtrue;
    }
    com_sprintf!(&mut test, c"models/players/characters/%s/%s/lower_default.skin", base, team);

    if trap_FS_FOpenFile(&cstr(&test), None, FS_READ) != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
UI_MapCountByTeam
==================
*/
fn UI_HeadCountByTeam(ui: &mut UiState) -> c_int {
    let mut i: c_int;
    let mut j: c_int;
    let mut k: c_int;
    let mut c: c_int;
    let tIndex: c_int;

    c = 0;
    if ui.headCountInit == 0 {
        i = 0;
        while i < ui.uiInfo.characterCount {
            if let Some(ch) = at_mut(&mut ui.uiInfo.characterList, i) {
                ch.reference = 0;
            }
            j = 0;
            while j < (ui.uiInfo.teamList.len() as c_int) {
                let base = ui.pn(at(&ui.uiInfo.characterList, i).base).to_owned();
                let team = ui.pn(at(&ui.uiInfo.teamList, j).teamName).to_owned();
                if UI_hasSkinForBase(&base, &team) != 0 {
                    if let Some(ch) = at_mut(&mut ui.uiInfo.characterList, i) {
                        ch.reference |= 1i32.wrapping_shl(j as u32);
                    }
                }
                j += 1;
            }
            i += 1;
        }
        ui.headCountInit = 1;
    }

    tIndex = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));

    // do names
    i = 0;
    while i < ui.uiInfo.characterCount {
        let reference = at(&ui.uiInfo.characterList, i).reference;
        if let Some(ch) = at_mut(&mut ui.uiInfo.characterList, i) {
            ch.active = qfalse;
        }
        j = 0;
        while j < TEAM_MEMBERS {
            if at(&at(&ui.uiInfo.teamList, tIndex).teamMembers, j).is_some() {
                if reference & 1i32.wrapping_shl(tIndex as u32) != 0 {
                    // && Q_stricmp(uiInfo.teamList[tIndex].teamMembers[j], uiInfo.characterList[i].name)==0) {
                    if let Some(ch) = at_mut(&mut ui.uiInfo.characterList, i) {
                        ch.active = qtrue;
                    }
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
        while k < (ui.uiInfo.aliasList.len() as c_int) {
            let alias = at(&ui.uiInfo.aliasList, k);
            if alias.name.is_some() {
                let member = at(&at(&ui.uiInfo.teamList, tIndex).teamMembers, j);
                if Q_stricmp(ui.pn(member), ui.pn(alias.name)) == 0 {
                    i = 0;
                    while i < ui.uiInfo.characterCount {
                        let ch = at(&ui.uiInfo.characterList, i);
                        if ch.headImage != -1
                            && ch.reference & 1i32.wrapping_shl(tIndex as u32) != 0
                            && Q_stricmp(ui.pn(alias.ai), ui.pn(ch.name)) == 0
                        {
                            if ch.active == qfalse {
                                if let Some(ch) = at_mut(&mut ui.uiInfo.characterList, i) {
                                    ch.active = qtrue;
                                }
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
fn UI_InsertServerIntoDisplayList(ui: &mut UiState, num: c_int, position: c_int) {
    let mut i: c_int;

    if position < 0 || position > ui.uiInfo.serverStatus.numDisplayServers {
        return;
    }
    // (the C overruns displayServers when the list is full: stop there)
    if ui.uiInfo.serverStatus.numDisplayServers >= MAX_DISPLAY_SERVERS {
        return;
    }
    //
    ui.uiInfo.serverStatus.numDisplayServers += 1;
    i = ui.uiInfo.serverStatus.numDisplayServers;
    while i > position {
        // (the first copy, to [numDisplayServers], is past the array when
        // the list has just become full)
        if i < MAX_DISPLAY_SERVERS {
            ui.uiInfo.serverStatus.displayServers[i as usize] = ui.uiInfo.serverStatus.displayServers[(i - 1) as usize];
        }
        i -= 1;
    }
    ui.uiInfo.serverStatus.displayServers[position as usize] = num;
}

/*
==================
UI_RemoveServerFromDisplayList
==================
*/
fn UI_RemoveServerFromDisplayList(ui: &mut UiState, num: c_int) {
    let mut i: c_int;
    let mut j: c_int;

    i = 0;
    while i < ui.uiInfo.serverStatus.numDisplayServers {
        if ui.uiInfo.serverStatus.displayServers[i as usize] == num {
            ui.uiInfo.serverStatus.numDisplayServers -= 1;
            j = i;
            while j < ui.uiInfo.serverStatus.numDisplayServers {
                ui.uiInfo.serverStatus.displayServers[j as usize] = ui.uiInfo.serverStatus.displayServers[(j + 1) as usize];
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
fn UI_BinaryServerInsertion(ui: &mut UiState, num: c_int) {
    let mut mid: c_int;
    let mut offset: c_int;
    let mut res: c_int;
    let mut len: c_int;

    // use binary search to insert server
    len = ui.uiInfo.serverStatus.numDisplayServers;
    mid = len;
    offset = 0;
    res = 0;
    while mid > 0 {
        mid = len >> 1;
        //
        res = trap_LAN_CompareServers(
            ui.cv.ui_netSource.integer,
            ui.uiInfo.serverStatus.sortKey,
            ui.uiInfo.serverStatus.sortDir,
            num,
            ui.uiInfo.serverStatus.displayServers[(offset + mid) as usize],
        );
        // if equal
        if res == 0 {
            UI_InsertServerIntoDisplayList(ui, num, offset + mid);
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
    UI_InsertServerIntoDisplayList(ui, num, offset);
}

/*
==================
UI_BuildServerDisplayList
==================
*/
fn UI_BuildServerDisplayList(ui: &mut UiState, mut force: qboolean) {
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

    if !(force != 0 || ui.sh.DC.realTime > ui.uiInfo.serverStatus.nextDisplayRefresh) {
        return;
    }
    // if we shouldn't reset
    if force == 2 {
        force = 0;
    }

    // do motd updates here too
    trap_Cvar_VariableStringBuffer(c"cl_motdString", &mut ui.uiInfo.serverStatus.motd);
    len = strlen_c(&ui.uiInfo.serverStatus.motd) as c_int;
    if len == 0 {
        Q_strncpyz(&mut ui.uiInfo.serverStatus.motd, c"Welcome to Team Arena!");
        len = strlen_c(&ui.uiInfo.serverStatus.motd) as c_int;
    }
    if len != ui.uiInfo.serverStatus.motdLen {
        ui.uiInfo.serverStatus.motdLen = len;
        ui.uiInfo.serverStatus.motdWidth = -1;
    }

    if force != 0 {
        ui.numinvisible = 0;
        // clear number of displayed servers
        ui.uiInfo.serverStatus.numDisplayServers = 0;
        ui.uiInfo.serverStatus.numPlayersOnServers = 0;
        // set list box index to zero
        Menu_SetFeederSelection(ui, None, FEEDER_SERVERS, 0, None);
        // mark all servers as visible so we store ping updates for them
        trap_LAN_MarkServerVisible(ui.cv.ui_netSource.integer, -1, true);
    }

    // get the server count (comes from the master)
    count = trap_LAN_GetServerCount(ui.cv.ui_netSource.integer);
    if count == -1 || (ui.cv.ui_netSource.integer == AS_LOCAL && count == 0) {
        // still waiting on a response from the master
        ui.uiInfo.serverStatus.numDisplayServers = 0;
        ui.uiInfo.serverStatus.numPlayersOnServers = 0;
        ui.uiInfo.serverStatus.nextDisplayRefresh = ui.sh.DC.realTime.wrapping_add(500);
        return;
    }

    visible = qfalse as c_int;
    i = 0;
    while i < count {
        // if we already got info for this server
        if trap_LAN_ServerIsVisible(ui.cv.ui_netSource.integer, i) == 0 {
            i += 1;
            continue;
        }
        visible = qtrue as c_int;
        // get the ping for this server
        ping = trap_LAN_GetServerPing(ui.cv.ui_netSource.integer, i);
        if ping > 0 || ui.cv.ui_netSource.integer == AS_FAVORITES {
            trap_LAN_GetServerInfo(ui.cv.ui_netSource.integer, i, &mut info[..MAX_STRING_CHARS as usize]);

            clients = atoi(&Info_ValueForKey(&cstr(&info), c"clients"));
            ui.uiInfo.serverStatus.numPlayersOnServers = ui.uiInfo.serverStatus.numPlayersOnServers.wrapping_add(clients);

            if ui.cv.ui_browserShowEmpty.integer == 0 {
                if clients == 0 {
                    trap_LAN_MarkServerVisible(ui.cv.ui_netSource.integer, i, false);
                    i += 1;
                    continue;
                }
            }

            if ui.cv.ui_browserShowFull.integer == 0 {
                maxClients = atoi(&Info_ValueForKey(&cstr(&info), c"sv_maxclients"));
                if clients == maxClients {
                    trap_LAN_MarkServerVisible(ui.cv.ui_netSource.integer, i, false);
                    i += 1;
                    continue;
                }
            }

            if at(&ui.uiInfo.joinGameTypes, ui.cv.ui_joinGameType.integer).gtEnum != -1 {
                game = atoi(&Info_ValueForKey(&cstr(&info), c"gametype"));
                if game != at(&ui.uiInfo.joinGameTypes, ui.cv.ui_joinGameType.integer).gtEnum {
                    trap_LAN_MarkServerVisible(ui.cv.ui_netSource.integer, i, false);
                    i += 1;
                    continue;
                }
            }

            if ui.cv.ui_serverFilterType.integer > 0 {
                // (a NULL name is not equal to any game)
                let differs = match table_at(&SERVER_FILTERS, ui.cv.ui_serverFilterType.integer) {
                    Some(f) => Q_stricmp(&Info_ValueForKey(&cstr(&info), c"game"), f.1) != 0,
                    None => true,
                };
                if differs {
                    trap_LAN_MarkServerVisible(ui.cv.ui_netSource.integer, i, false);
                    i += 1;
                    continue;
                }
            }
            // make sure we never add a favorite server twice
            if ui.cv.ui_netSource.integer == AS_FAVORITES {
                UI_RemoveServerFromDisplayList(ui, i);
            }
            // insert the server into the list
            UI_BinaryServerInsertion(ui, i);
            // done with this server
            if ping > 0 {
                trap_LAN_MarkServerVisible(ui.cv.ui_netSource.integer, i, false);
                ui.numinvisible = ui.numinvisible.wrapping_add(1);
            }
        }
        i += 1;
    }

    ui.uiInfo.serverStatus.refreshtime = ui.sh.DC.realTime;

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
fn UI_SortServerStatusInfo(info: &mut serverStatusInfo_t) {
    let mut j: usize;
    let mut index: usize;

    // FIXME: if "gamename" == "baseq3" or "missionpack" then
    // replace the gametype number by FFA, CTF etc.
    //
    index = 0;
    for (name, altName) in &SERVER_STATUS_CVARS {
        j = 0;
        while j < info.lines.len() {
            if !info.lines[j][1].as_bytes().is_empty() {
                j += 1;
                continue;
            }
            if Q_stricmp(name, &info.lines[j][0]) == 0 {
                // swap lines
                let tmp1 = info.lines[index][0].clone();
                let tmp2 = info.lines[index][3].clone();
                info.lines[index][0] = info.lines[j][0].clone();
                info.lines[index][3] = info.lines[j][3].clone();
                info.lines[j][0] = tmp1;
                info.lines[j][3] = tmp2;
                //
                if !altName.is_empty() {
                    info.lines[index][0] = (*altName).to_owned();
                }
                index += 1;
            }
            j += 1;
        }
    }
}

/// The offset of the first `ch` in the string at `p` of `t`
fn strchr_at(t: &[c_char], mut p: usize, ch: u8) -> Option<usize> {
    while let Some(&c) = t.get(p) {
        if c == 0 {
            return None;
        }
        if c as u8 == ch {
            return Some(p);
        }
        p += 1;
    }
    None
}

/*
==================
UI_GetServerStatusInfo
==================
*/
fn UI_GetServerStatusInfo(serverAddress: &CStr, info: Option<&mut serverStatusInfo_t>) -> c_int {
    // where a line's field comes from: a constant, or the status text
    enum Src {
        Lit(&'static CStr),
        Off(usize),
    }
    let mut text = [0 as c_char; 1024];
    let mut p: usize;
    let mut i: c_int;

    let Some(info) = info else {
        trap_LAN_ServerStatus(Some(serverAddress), None);
        return qfalse as c_int;
    };
    info.address = [0; 64];
    info.lines.clear();
    if trap_LAN_ServerStatus(Some(serverAddress), Some(&mut text)) != 0 {
        use Src::*;
        let mut lines: Vec<[Src; 4]> = Vec::new();
        Q_strncpyz(&mut info.address, serverAddress);
        p = 0;
        // (the address is the C's info->address)
        lines.push([Lit(c"Address"), Lit(c""), Lit(c""), Lit(c"")]);
        // get the cvars
        while text[p] != 0 {
            let Some(q) = strchr_at(&text, p, b'\\') else { break };
            text[q] = 0;
            p = q + 1;
            if text[p] == b'\\' as c_char {
                break;
            }
            let name = p;
            let mut line = [Off(name), Lit(c""), Lit(c""), Lit(c"")];
            let Some(q) = strchr_at(&text, p, b'\\') else {
                // (the C has set the line's name only, its value is NULL)
                lines.push(line);
                break;
            };
            text[q] = 0;
            p = q + 1;
            line[3] = Off(p);
            lines.push(line);

            if lines.len() as c_int >= MAX_SERVERSTATUS_LINES {
                break;
            }
        }
        // get the player list
        if (lines.len() as c_int) < MAX_SERVERSTATUS_LINES - 3 {
            // empty line
            lines.push([Lit(c""), Lit(c""), Lit(c""), Lit(c"")]);
            // header
            lines.push([Lit(c"num"), Lit(c"score"), Lit(c"ping"), Lit(c"name")]);
            // parse players
            i = 0;
            while text[p] != 0 {
                if text[p] == b'\\' as c_char {
                    text[p] = 0;
                    p += 1;
                }
                let score = p;
                let Some(q) = strchr_at(&text, p, b' ') else { break };
                text[q] = 0;
                p = q + 1;
                let ping = p;
                let Some(q) = strchr_at(&text, p, b' ') else { break };
                text[q] = 0;
                p = q + 1;
                let name = p;
                // (the player's number: the C formats it into info->pings,
                // 192 bytes, and its Com_Error on a longer list is not kept)
                lines.push([Off(usize::MAX - i as usize), Off(score), Off(ping), Off(name)]);
                if lines.len() as c_int >= MAX_SERVERSTATUS_LINES {
                    break;
                }
                let Some(q) = strchr_at(&text, p, b'\\') else { break };
                text[q] = 0;
                p = q + 1;
                //
                i += 1;
            }
        }
        // the strings end where the C wrote its terminators
        info.lines = lines
            .iter()
            .map(|l| {
                std::array::from_fn(|k| match l[k] {
                    Lit(s) => s.to_owned(),
                    // the player's number
                    Off(o) if o > text.len() => CString::new((usize::MAX - o).to_string()).unwrap_or_default(),
                    Off(o) => cstr(&text[o..]).to_owned(),
                })
            })
            .collect();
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
fn stristr(s: &[c_char], charset: &[c_char]) -> bool {
    let mut start = 0;
    let at = |a: &[c_char], i: usize| -> u8 { a.get(i).map_or(0, |&c| (c as u8).to_ascii_uppercase()) };

    while at(s, start) != 0 {
        let mut i = 0;
        while at(charset, i) != 0 && at(s, start + i) != 0 {
            if at(charset, i) != at(s, start + i) {
                break;
            }
            i += 1;
        }
        if at(charset, i) == 0 {
            return true;
        }
        start += 1;
    }
    false
}

/*
==================
UI_BuildFindPlayerList
==================
*/
fn UI_BuildFindPlayerList(ui: &mut UiState, force: qboolean) {
    let mut i: c_int;
    let mut j: usize;
    let mut resend: c_int;
    let mut info = serverStatusInfo_t::default();
    let mut name = [0 as c_char; MAX_NAME_LENGTH as usize + 2];
    let mut infoString = [0 as c_char; MAX_STRING_CHARS as usize];

    if force == 0 {
        if ui.uiInfo.nextFindPlayerRefresh == 0 || ui.uiInfo.nextFindPlayerRefresh > ui.sh.DC.realTime {
            return;
        }
    } else {
        ui.uiInfo.pendingServerStatus = q3zero::zeroed();
        ui.uiInfo.numFoundPlayerServers = 0;
        ui.uiInfo.currentFoundPlayerServer = 0;
        trap_Cvar_VariableStringBuffer(c"ui_findPlayer", &mut ui.uiInfo.findPlayerName);
        Q_CleanStr(&mut ui.uiInfo.findPlayerName);
        // should have a string of some length
        if strlen_c(&ui.uiInfo.findPlayerName) == 0 {
            ui.uiInfo.nextFindPlayerRefresh = 0;
            return;
        }
        // set resend time
        resend = ui.cv.ui_serverStatusTimeOut.integer / 2 - 10;
        if resend < 50 {
            resend = 50;
        }
        trap_Cvar_Set(c"cl_serverStatusResendTime", &va!(c"%d", resend));
        // reset all server status requests
        trap_LAN_ServerStatus(None, None);
        //
        ui.uiInfo.numFoundPlayerServers = 1;
        let num = ui.uiInfo.pendingServerStatus.num;
        if let Some(b) = at_mut(&mut ui.uiInfo.foundPlayerServerNames, ui.uiInfo.numFoundPlayerServers - 1) {
            com_sprintf!(b, c"searching %d...", num);
        }
        ui.findNumFound = 0;
        ui.findNumTimeOuts = ui.findNumTimeOuts.wrapping_add(1);
    }
    i = 0;
    while i < MAX_SERVERSTATUSREQUESTS {
        // if this pending server is valid
        if ui.uiInfo.pendingServerStatus.server[i as usize].valid != 0 {
            // try to get the server status for this server
            let adrstr = cstr(&ui.uiInfo.pendingServerStatus.server[i as usize].adrstr).to_owned();
            if UI_GetServerStatusInfo(&adrstr, Some(&mut info)) != 0 {
                //
                ui.findNumFound = ui.findNumFound.wrapping_add(1);
                // parse through the server status lines
                j = 0;
                while j < info.lines.len() {
                    // should have ping info
                    if info.lines[j][2].as_bytes().is_empty() {
                        j += 1;
                        continue;
                    }
                    // clean string first
                    Q_strncpyz(&mut name, &info.lines[j][3]);
                    Q_CleanStr(&mut name);
                    // if the player name is a substring
                    if stristr(&name, &ui.uiInfo.findPlayerName) {
                        // add to found server list if we have space (always leave space for a line with the number found)
                        if ui.uiInfo.numFoundPlayerServers < MAX_FOUNDPLAYER_SERVERS - 1 {
                            //
                            if let Some(b) =
                                at_mut(&mut ui.uiInfo.foundPlayerServerAddresses, ui.uiInfo.numFoundPlayerServers - 1)
                            {
                                Q_strncpyz(b, &adrstr);
                            }
                            let srvname = cstr(&ui.uiInfo.pendingServerStatus.server[i as usize].name).to_owned();
                            if let Some(b) =
                                at_mut(&mut ui.uiInfo.foundPlayerServerNames, ui.uiInfo.numFoundPlayerServers - 1)
                            {
                                Q_strncpyz(b, &srvname);
                            }
                            ui.uiInfo.numFoundPlayerServers += 1;
                        } else {
                            // can't add any more so we're done
                            ui.uiInfo.pendingServerStatus.num = ui.uiInfo.serverStatus.numDisplayServers;
                        }
                    }
                    j += 1;
                }
                let (num, found) = (ui.uiInfo.pendingServerStatus.num, ui.findNumFound);
                if let Some(b) = at_mut(&mut ui.uiInfo.foundPlayerServerNames, ui.uiInfo.numFoundPlayerServers - 1) {
                    com_sprintf!(b, c"searching %d/%d...", num, found);
                }
                // retrieved the server status so reuse this spot
                ui.uiInfo.pendingServerStatus.server[i as usize].valid = qfalse;
            }
        }
        // if empty pending slot or timed out
        if ui.uiInfo.pendingServerStatus.server[i as usize].valid == 0
            || ui.uiInfo.pendingServerStatus.server[i as usize].startTime
                < ui.sh.DC.realTime.wrapping_sub(ui.cv.ui_serverStatusTimeOut.integer)
        {
            if ui.uiInfo.pendingServerStatus.server[i as usize].valid != 0 {
                ui.findNumTimeOuts = ui.findNumTimeOuts.wrapping_add(1);
            }
            // reset server status request for this address
            let adrstr = cstr(&ui.uiInfo.pendingServerStatus.server[i as usize].adrstr).to_owned();
            UI_GetServerStatusInfo(&adrstr, None);
            // reuse pending slot
            ui.uiInfo.pendingServerStatus.server[i as usize].valid = qfalse;
            // if we didn't try to get the status of all servers in the main browser yet
            if ui.uiInfo.pendingServerStatus.num < ui.uiInfo.serverStatus.numDisplayServers {
                ui.uiInfo.pendingServerStatus.server[i as usize].startTime = ui.sh.DC.realTime;
                trap_LAN_GetServerAddressString(
                    ui.cv.ui_netSource.integer,
                    at(&ui.uiInfo.serverStatus.displayServers, ui.uiInfo.pendingServerStatus.num),
                    &mut ui.uiInfo.pendingServerStatus.server[i as usize].adrstr,
                );
                trap_LAN_GetServerInfo(
                    ui.cv.ui_netSource.integer,
                    at(&ui.uiInfo.serverStatus.displayServers, ui.uiInfo.pendingServerStatus.num),
                    &mut infoString,
                );
                Q_strncpyz(
                    &mut ui.uiInfo.pendingServerStatus.server[i as usize].name,
                    &Info_ValueForKey(&cstr(&infoString), c"hostname"),
                );
                ui.uiInfo.pendingServerStatus.server[i as usize].valid = qtrue;
                ui.uiInfo.pendingServerStatus.num += 1;
                let (num, found) = (ui.uiInfo.pendingServerStatus.num, ui.findNumFound);
                if let Some(b) = at_mut(&mut ui.uiInfo.foundPlayerServerNames, ui.uiInfo.numFoundPlayerServers - 1) {
                    com_sprintf!(b, c"searching %d/%d...", num, found);
                }
            }
        }
        i += 1;
    }
    i = 0;
    while i < MAX_SERVERSTATUSREQUESTS {
        if ui.uiInfo.pendingServerStatus.server[i as usize].valid != 0 {
            break;
        }
        i += 1;
    }
    // if still trying to retrieve server status info
    if i < MAX_SERVERSTATUSREQUESTS {
        ui.uiInfo.nextFindPlayerRefresh = ui.sh.DC.realTime.wrapping_add(25);
    } else {
        // add a line that shows the number of servers found
        if ui.uiInfo.numFoundPlayerServers == 0 {
            // (the C writes this to foundPlayerServerNames[-1]: not written)
        } else {
            let n = ui.uiInfo.numFoundPlayerServers;
            let player = cstr(&ui.uiInfo.findPlayerName).to_owned();
            if let Some(b) = at_mut(&mut ui.uiInfo.foundPlayerServerNames, n - 1) {
                com_sprintf!(b, c"%d server%s found with player %s", n - 1, if n == 2 { c"" } else { c"s" }, &player);
            }
        }
        ui.uiInfo.nextFindPlayerRefresh = 0;
        // show the server status info for the selected server
        UI_FeederSelection(ui, FEEDER_FINDPLAYER as f32, ui.uiInfo.currentFoundPlayerServer);
    }
}

/*
==================
UI_BuildServerStatus
==================
*/
fn UI_BuildServerStatus(ui: &mut UiState, force: qboolean) {
    if ui.uiInfo.nextFindPlayerRefresh != 0 {
        return;
    }
    if force == 0 {
        if ui.uiInfo.nextServerStatusRefresh == 0 || ui.uiInfo.nextServerStatusRefresh > ui.sh.DC.realTime {
            return;
        }
    } else {
        Menu_SetFeederSelection(ui, None, FEEDER_SERVERSTATUS, 0, None);
        ui.uiInfo.serverStatusInfo.lines.clear();
        // reset all server status requests
        trap_LAN_ServerStatus(None, None);
    }
    if ui.uiInfo.serverStatus.currentServer < 0
        || ui.uiInfo.serverStatus.currentServer > ui.uiInfo.serverStatus.numDisplayServers
        || ui.uiInfo.serverStatus.numDisplayServers == 0
    {
        return;
    }
    let addr = cstr(&ui.uiInfo.serverStatusAddress).to_owned();
    if UI_GetServerStatusInfo(&addr, Some(&mut ui.uiInfo.serverStatusInfo)) != 0 {
        ui.uiInfo.nextServerStatusRefresh = 0;
        UI_GetServerStatusInfo(&addr, None);
    } else {
        ui.uiInfo.nextServerStatusRefresh = ui.sh.DC.realTime.wrapping_add(500);
    }
}

/*
==================
UI_FeederCount
==================
*/
fn UI_FeederCount(ui: &mut UiState, feederID: f32) -> c_int {
    if feederID == FEEDER_HEADS as f32 {
        return UI_HeadCountByTeam(ui);
    } else if feederID == FEEDER_Q3HEADS as f32 {
        return ui.uiInfo.q3HeadCount;
    } else if feederID == FEEDER_CINEMATICS as f32 {
        return ui.uiInfo.movieList.len() as c_int;
    } else if feederID == FEEDER_MAPS as f32 || feederID == FEEDER_ALLMAPS as f32 {
        return UI_MapCountByGameType(ui, if feederID == FEEDER_MAPS as f32 { qtrue } else { qfalse });
    } else if feederID == FEEDER_SERVERS as f32 {
        return ui.uiInfo.serverStatus.numDisplayServers;
    } else if feederID == FEEDER_SERVERSTATUS as f32 {
        return ui.uiInfo.serverStatusInfo.lines.len() as c_int;
    } else if feederID == FEEDER_FINDPLAYER as f32 {
        return ui.uiInfo.numFoundPlayerServers;
    } else if feederID == FEEDER_PLAYER_LIST as f32 {
        if ui.sh.DC.realTime > ui.uiInfo.playerRefresh {
            ui.uiInfo.playerRefresh = ui.sh.DC.realTime.wrapping_add(3000);
            UI_BuildPlayerList(ui);
        }
        return ui.uiInfo.playerCount;
    } else if feederID == FEEDER_TEAM_LIST as f32 {
        if ui.sh.DC.realTime > ui.uiInfo.playerRefresh {
            ui.uiInfo.playerRefresh = ui.sh.DC.realTime.wrapping_add(3000);
            UI_BuildPlayerList(ui);
        }
        return ui.uiInfo.myTeamCount;
    } else if feederID == FEEDER_MODS as f32 {
        return ui.uiInfo.modList.len() as c_int;
    } else if feederID == FEEDER_DEMOS as f32 {
        return ui.uiInfo.demoList.len() as c_int;
    }
    0
}

fn UI_SelectedMap(ui: &UiState, index: c_int, actual: &mut c_int) -> CString {
    let mut i: c_int;
    let mut c: c_int;
    c = 0;
    *actual = 0;
    i = 0;
    while i < ui.uiInfo.mapCount {
        let m = at(&ui.uiInfo.mapList, i);
        if m.active != 0 {
            if c == index {
                *actual = i;
                return ui.ps(m.mapName).to_owned();
            } else {
                c += 1;
            }
        }
        i += 1;
    }
    CString::default()
}

fn UI_SelectedHead(ui: &UiState, index: c_int, actual: &mut c_int) -> CString {
    let mut i: c_int;
    let mut c: c_int;
    c = 0;
    *actual = 0;
    i = 0;
    while i < ui.uiInfo.characterCount {
        let ch = at(&ui.uiInfo.characterList, i);
        if ch.active != 0 {
            if c == index {
                *actual = i;
                return ui.ps(ch.name).to_owned();
            } else {
                c += 1;
            }
        }
        i += 1;
    }
    CString::default()
}

fn UI_GetIndexFromSelection(ui: &UiState, actual: c_int) -> c_int {
    let mut i: c_int;
    let mut c: c_int;
    c = 0;
    i = 0;
    while i < ui.uiInfo.mapCount {
        if at(&ui.uiInfo.mapList, i).active != 0 {
            if i == actual {
                return c;
            }
            c += 1;
        }
        i += 1;
    }
    0
}

#[allow(dead_code)]
fn UI_UpdatePendingPings(ui: &mut UiState) {
    trap_LAN_ResetPings(ui.cv.ui_netSource.integer);
    ui.uiInfo.serverStatus.refreshActive = qtrue;
    ui.uiInfo.serverStatus.refreshtime = ui.sh.DC.realTime.wrapping_add(1000);
}

fn UI_FeederItemText(ui: &mut UiState, feederID: f32, index: c_int, column: c_int, handle: &mut qhandle_t) -> CString {
    *handle = -1;
    if feederID == FEEDER_HEADS as f32 {
        let mut actual: c_int = 0;
        return UI_SelectedHead(ui, index, &mut actual);
    } else if feederID == FEEDER_Q3HEADS as f32 {
        if index >= 0 && index < ui.uiInfo.q3HeadCount {
            return cstr(&ui.uiInfo.q3HeadNames[index as usize]).to_owned();
        }
    } else if feederID == FEEDER_MAPS as f32 || feederID == FEEDER_ALLMAPS as f32 {
        let mut actual: c_int = 0;
        return UI_SelectedMap(ui, index, &mut actual);
    } else if feederID == FEEDER_SERVERS as f32 {
        if index >= 0 && index < ui.uiInfo.serverStatus.numDisplayServers {
            let ping: c_int;
            let game: c_int;
            let punkbuster: c_int;
            if ui.feederLastColumn != column || ui.feederLastTime > ui.sh.DC.realTime.wrapping_add(5000) {
                trap_LAN_GetServerInfo(
                    ui.cv.ui_netSource.integer,
                    ui.uiInfo.serverStatus.displayServers[index as usize],
                    &mut ui.feederInfo[..MAX_STRING_CHARS as usize],
                );
                ui.feederLastColumn = column;
                ui.feederLastTime = ui.sh.DC.realTime;
            }
            ping = atoi(&Info_ValueForKey(&cstr(&ui.feederInfo), c"ping"));
            if ping == -1 {
                // if we ever see a ping that is out of date, do a server refresh
                // UI_UpdatePendingPings();
            }
            match column {
                SORT_HOST => {
                    if ping <= 0 {
                        return Info_ValueForKey(&cstr(&ui.feederInfo), c"addr");
                    } else {
                        if ui.cv.ui_netSource.integer == AS_LOCAL {
                            // (the C does not check the nettype index; a
                            // LAN server's is NA_IP, past the table)
                            let nettype: c_int = atoi(&Info_ValueForKey(&cstr(&ui.feederInfo), c"nettype"));
                            let netname: &CStr = if nettype >= 0 && nettype < NETNAMES.len() as c_int {
                                NETNAMES[nettype as usize].unwrap_or(c"(null)")
                            } else {
                                c"???"
                            };
                            return va!(c"%s [%s]", &Info_ValueForKey(&cstr(&ui.feederInfo), c"hostname"), netname);
                        } else {
                            return va!(c"%s", &Info_ValueForKey(&cstr(&ui.feederInfo), c"hostname"));
                        }
                    }
                }
                SORT_MAP => return Info_ValueForKey(&cstr(&ui.feederInfo), c"mapname"),
                SORT_CLIENTS => {
                    return va!(
                        c"%s (%s)",
                        &Info_ValueForKey(&cstr(&ui.feederInfo), c"clients"),
                        &Info_ValueForKey(&cstr(&ui.feederInfo), c"sv_maxclients"),
                    );
                }
                SORT_GAME => {
                    game = atoi(&Info_ValueForKey(&cstr(&ui.feederInfo), c"gametype"));
                    if game >= 0 && game < numTeamArenaGameTypes {
                        return TEAM_ARENA_GAME_TYPES[game as usize].to_owned();
                    } else {
                        return c"Unknown".to_owned();
                    }
                }
                SORT_PING => {
                    if ping <= 0 {
                        return c"...".to_owned();
                    } else {
                        return Info_ValueForKey(&cstr(&ui.feederInfo), c"ping");
                    }
                }
                SORT_PUNKBUSTER => {
                    punkbuster = atoi(&Info_ValueForKey(&cstr(&ui.feederInfo), c"punkbuster"));
                    if punkbuster != 0 {
                        return c"Yes".to_owned();
                    } else {
                        return c"No".to_owned();
                    }
                }
                _ => {}
            }
        }
    } else if feederID == FEEDER_SERVERSTATUS as f32 {
        if index >= 0 && index < ui.uiInfo.serverStatusInfo.lines.len() as c_int {
            if column >= 0 && column < 4 {
                return ui.uiInfo.serverStatusInfo.lines[index as usize][column as usize].clone();
            }
        }
    } else if feederID == FEEDER_FINDPLAYER as f32 {
        if index >= 0 && index < ui.uiInfo.numFoundPlayerServers {
            //return uiInfo.foundPlayerServerAddresses[index];
            return cstr(&ui.uiInfo.foundPlayerServerNames[index as usize]).to_owned();
        }
    } else if feederID == FEEDER_PLAYER_LIST as f32 {
        if index >= 0 && index < ui.uiInfo.playerCount {
            return cstr(&ui.uiInfo.playerNames[index as usize]).to_owned();
        }
    } else if feederID == FEEDER_TEAM_LIST as f32 {
        if index >= 0 && index < ui.uiInfo.myTeamCount {
            return cstr(&ui.uiInfo.teamNames[index as usize]).to_owned();
        }
    } else if feederID == FEEDER_MODS as f32 {
        if index >= 0 && index < (ui.uiInfo.modList.len() as c_int) {
            let m = ui.uiInfo.modList[index as usize];
            if !ui.ps(m.modDescr).is_empty() {
                return ui.ps(m.modDescr).to_owned();
            } else {
                return ui.ps(m.modName).to_owned();
            }
        }
    } else if feederID == FEEDER_CINEMATICS as f32 {
        if index >= 0 && index < (ui.uiInfo.movieList.len() as c_int) {
            return ui.ps(ui.uiInfo.movieList[index as usize]).to_owned();
        }
    } else if feederID == FEEDER_DEMOS as f32 {
        if index >= 0 && index < (ui.uiInfo.demoList.len() as c_int) {
            return ui.ps(ui.uiInfo.demoList[index as usize]).to_owned();
        }
    }
    CString::default()
}

fn UI_FeederItemImage(ui: &mut UiState, feederID: f32, mut index: c_int) -> qhandle_t {
    if feederID == FEEDER_HEADS as f32 {
        let mut actual: c_int = 0;
        UI_SelectedHead(ui, index, &mut actual);
        index = actual;
        if index >= 0 && index < ui.uiInfo.characterCount {
            if ui.uiInfo.characterList[index as usize].headImage == -1 {
                let image = ui.ps(ui.uiInfo.characterList[index as usize].imageName).to_owned();
                ui.uiInfo.characterList[index as usize].headImage = trap_R_RegisterShaderNoMip(&image);
            }
            return ui.uiInfo.characterList[index as usize].headImage;
        }
    } else if feederID == FEEDER_Q3HEADS as f32 {
        if index >= 0 && index < ui.uiInfo.q3HeadCount {
            return ui.uiInfo.q3HeadIcons[index as usize];
        }
    } else if feederID == FEEDER_ALLMAPS as f32 || feederID == FEEDER_MAPS as f32 {
        let mut actual: c_int = 0;
        UI_SelectedMap(ui, index, &mut actual);
        index = actual;
        if index >= 0 && index < ui.uiInfo.mapCount {
            if ui.uiInfo.mapList[index as usize].levelShot == -1 {
                let image = ui.ps(ui.uiInfo.mapList[index as usize].imageName).to_owned();
                ui.uiInfo.mapList[index as usize].levelShot = trap_R_RegisterShaderNoMip(&image);
            }
            return ui.uiInfo.mapList[index as usize].levelShot;
        }
    }
    0
}

#[allow(unused_variables, unused_assignments)]
fn UI_FeederSelection(ui: &mut UiState, feederID: f32, mut index: c_int) {
    if feederID == FEEDER_HEADS as f32 {
        let mut actual: c_int = 0;
        UI_SelectedHead(ui, index, &mut actual);
        index = actual;
        if index >= 0 && index < ui.uiInfo.characterCount {
            let ch = ui.uiInfo.characterList[index as usize];
            trap_Cvar_Set(c"team_model", &va!(c"%s", ui.pn(ch.base)));
            trap_Cvar_Set(c"team_headmodel", &va!(c"*%s", ui.pn(ch.name)));
            ui.updateModel = qtrue;
        }
    } else if feederID == FEEDER_Q3HEADS as f32 {
        if index >= 0 && index < ui.uiInfo.q3HeadCount {
            trap_Cvar_Set(c"model", &cstr(&ui.uiInfo.q3HeadNames[index as usize]));
            trap_Cvar_Set(c"headmodel", &cstr(&ui.uiInfo.q3HeadNames[index as usize]));
            ui.updateModel = qtrue;
        }
    } else if feederID == FEEDER_MAPS as f32 || feederID == FEEDER_ALLMAPS as f32 {
        let mut actual: c_int = 0;
        let map: c_int;
        map = if feederID == FEEDER_ALLMAPS as f32 {
            ui.cv.ui_currentNetMap.integer
        } else {
            ui.cv.ui_currentMap.integer
        };
        if let Some(m) = at_mut(&mut ui.uiInfo.mapList, map) {
            if m.cinematic >= 0 {
                trap_CIN_StopCinematic(m.cinematic);
                m.cinematic = -1;
            }
        }
        UI_SelectedMap(ui, index, &mut actual);
        trap_Cvar_Set(c"ui_mapIndex", &va!(c"%d", index));
        ui.cv.ui_mapIndex.integer = index;

        if feederID == FEEDER_MAPS as f32 {
            ui.cv.ui_currentMap.integer = actual;
            trap_Cvar_Set(c"ui_currentMap", &va!(c"%d", actual));
            let cur = at(&ui.uiInfo.mapList, ui.cv.ui_currentMap.integer);
            let cin = trap_CIN_PlayCinematic(&va!(c"%s.roq", ui.pn(cur.mapLoadName)), 0, 0, 0, 0, CIN_loop | CIN_silent);
            if let Some(m) = at_mut(&mut ui.uiInfo.mapList, ui.cv.ui_currentMap.integer) {
                m.cinematic = cin;
            }
            UI_LoadBestScores(ui, cur.mapLoadName, at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum);
            trap_Cvar_Set(c"ui_opponentModel", ui.ps(cur.opponentName));
            ui.updateOpponentModel = qtrue;
        } else {
            ui.cv.ui_currentNetMap.integer = actual;
            trap_Cvar_Set(c"ui_currentNetMap", &va!(c"%d", actual));
            let cur = at(&ui.uiInfo.mapList, ui.cv.ui_currentNetMap.integer);
            let cin = trap_CIN_PlayCinematic(&va!(c"%s.roq", ui.pn(cur.mapLoadName)), 0, 0, 0, 0, CIN_loop | CIN_silent);
            if let Some(m) = at_mut(&mut ui.uiInfo.mapList, ui.cv.ui_currentNetMap.integer) {
                m.cinematic = cin;
            }
        }
    } else if feederID == FEEDER_SERVERS as f32 {
        ui.uiInfo.serverStatus.currentServer = index;
        trap_LAN_GetServerInfo(
            ui.cv.ui_netSource.integer,
            at(&ui.uiInfo.serverStatus.displayServers, index),
            &mut ui.selectionInfo[..MAX_STRING_CHARS as usize],
        );
        ui.uiInfo.serverStatus.currentServerPreview = trap_R_RegisterShaderNoMip(&va!(
            c"levelshots/%s",
            &Info_ValueForKey(&cstr(&ui.selectionInfo), c"mapname")
        ));
        if ui.uiInfo.serverStatus.currentServerCinematic >= 0 {
            trap_CIN_StopCinematic(ui.uiInfo.serverStatus.currentServerCinematic);
            ui.uiInfo.serverStatus.currentServerCinematic = -1;
        }
        let mapName = Info_ValueForKey(&cstr(&ui.selectionInfo), c"mapname");
        if !mapName.as_bytes().is_empty() {
            ui.uiInfo.serverStatus.currentServerCinematic =
                trap_CIN_PlayCinematic(&va!(c"%s.roq", &mapName), 0, 0, 0, 0, CIN_loop | CIN_silent);
        }
    } else if feederID == FEEDER_SERVERSTATUS as f32 {
        //
    } else if feederID == FEEDER_FINDPLAYER as f32 {
        ui.uiInfo.currentFoundPlayerServer = index;
        //
        if index < ui.uiInfo.numFoundPlayerServers - 1 {
            // build a new server status for this server
            let addr = at_or(&ui.uiInfo.foundPlayerServerAddresses, ui.uiInfo.currentFoundPlayerServer, [0; 64]);
            Q_strncpyz(&mut ui.uiInfo.serverStatusAddress, &cstr(&addr));
            Menu_SetFeederSelection(ui, None, FEEDER_SERVERSTATUS, 0, None);
            UI_BuildServerStatus(ui, qtrue);
        }
    } else if feederID == FEEDER_PLAYER_LIST as f32 {
        ui.uiInfo.playerIndex = index;
    } else if feederID == FEEDER_TEAM_LIST as f32 {
        ui.uiInfo.teamIndex = index;
    } else if feederID == FEEDER_MODS as f32 {
        ui.uiInfo.modIndex = index;
    } else if feederID == FEEDER_CINEMATICS as f32 {
        ui.uiInfo.movieIndex = index;
        if ui.uiInfo.previewMovie >= 0 {
            trap_CIN_StopCinematic(ui.uiInfo.previewMovie);
        }
        ui.uiInfo.previewMovie = -1;
    } else if feederID == FEEDER_DEMOS as f32 {
        ui.uiInfo.demoIndex = index;
    }
}

/// The first character of a token (0 for an empty one)
fn first(t: &CStr) -> u8 {
    t.to_bytes().first().copied().unwrap_or(0)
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

fn Team_Parse(ui: &mut UiState, p: &mut Option<&[c_char]>) -> qboolean {
    let mut token: CString;
    let mut tempStr: Option<PStr> = None;
    let mut i: c_int;

    token = COM_ParseExt(p, true);

    if first(&token) != b'{' {
        return qfalse;
    }

    loop {
        token = COM_ParseExt(p, true);

        if Q_stricmp(&token, c"}") == 0 {
            return qtrue;
        }

        if token.as_bytes().is_empty() {
            return qfalse;
        }

        if first(&token) == b'{' {
            let mut t = teamInfo::default();
            // seven tokens per line, team name and icon, and 5 team member names
            if String_Parse(ui, p, &mut t.teamName) == 0 || String_Parse(ui, p, &mut tempStr) == 0 {
                return qfalse;
            }

            t.imageName = tempStr;
            let image = ui.ps(t.imageName).to_owned();
            t.teamIcon = trap_R_RegisterShaderNoMip(&image);
            t.teamIcon_Metal = trap_R_RegisterShaderNoMip(&va!(c"%s_metal", &image));
            t.teamIcon_Name = trap_R_RegisterShaderNoMip(&va!(c"%s_name", &image));

            t.cinematic = -1;

            i = 0;
            while i < TEAM_MEMBERS {
                if String_Parse(ui, p, &mut t.teamMembers[i as usize]) == 0 {
                    return qfalse;
                }
                i += 1;
            }

            com_printf!(c"Loaded team %s with team icon %s.\n", ui.pn(t.teamName), ui.pn(tempStr));
            if !UI_ParseAdd(&mut ui.uiInfo.teamList, MAX_TEAMS, t) {
                com_printf!(c"Too many teams, last team replaced!\n");
            }
            token = COM_ParseExt(p, true);
            if first(&token) != b'}' {
                return qfalse;
            }
        }
    }
}

fn Character_Parse(ui: &mut UiState, p: &mut Option<&[c_char]>) -> qboolean {
    let mut token: CString;
    let mut tempStr: Option<PStr> = None;

    token = COM_ParseExt(p, true);

    if first(&token) != b'{' {
        return qfalse;
    }

    loop {
        token = COM_ParseExt(p, true);

        if Q_stricmp(&token, c"}") == 0 {
            return qtrue;
        }

        if token.as_bytes().is_empty() {
            return qfalse;
        }

        if first(&token) == b'{' {
            let n = UI_ParseSlot(ui.uiInfo.characterCount, MAX_HEADS) as usize;
            // two tokens per line, character name and sex
            let mut name = ui.uiInfo.characterList[n].name;
            let ok = String_Parse(ui, p, &mut name) != 0;
            ui.uiInfo.characterList[n].name = name;
            if !ok || String_Parse(ui, p, &mut tempStr) == 0 {
                return qfalse;
            }

            ui.uiInfo.characterList[n].headImage = -1;
            let path = va!(c"models/players/heads/%s/icon_default.tga", ui.pn(name));
            let image = String_Alloc(ui, Some(&path));
            ui.uiInfo.characterList[n].imageName = image;

            let sex = ui.pstr(tempStr).map(|s| s.to_owned());
            let base = if sex.as_deref().is_some_and(|s| Q_stricmp(s, c"female") == 0) {
                String_Alloc(ui, Some(c"Janet"))
            } else if sex.as_deref().is_some_and(|s| Q_stricmp(s, c"male") == 0) {
                String_Alloc(ui, Some(c"James"))
            } else {
                let s = va!(c"%s", ui.pn(tempStr));
                String_Alloc(ui, Some(&s))
            };
            ui.uiInfo.characterList[n].base = base;

            com_printf!(c"Loaded %s character %s.\n", ui.pn(base), ui.pn(name));
            if ui.uiInfo.characterCount < MAX_HEADS {
                ui.uiInfo.characterCount += 1;
            } else {
                com_printf!(c"Too many characters, last character replaced!\n");
            }

            token = COM_ParseExt(p, true);
            if first(&token) != b'}' {
                return qfalse;
            }
        }
    }
}

fn Alias_Parse(ui: &mut UiState, p: &mut Option<&[c_char]>) -> qboolean {
    let mut token: CString;

    token = COM_ParseExt(p, true);

    if first(&token) != b'{' {
        return qfalse;
    }

    loop {
        token = COM_ParseExt(p, true);

        if Q_stricmp(&token, c"}") == 0 {
            return qtrue;
        }

        if token.as_bytes().is_empty() {
            return qfalse;
        }

        if first(&token) == b'{' {
            let mut a = aliasInfo::default();
            // three tokens per line, character name, bot alias, and preferred action a - all purpose, d - defense, o - offense
            if String_Parse(ui, p, &mut a.name) == 0
                || String_Parse(ui, p, &mut a.ai) == 0
                || String_Parse(ui, p, &mut a.action) == 0
            {
                return qfalse;
            }

            com_printf!(c"Loaded character alias %s using character ai %s.\n", ui.pn(a.name), ui.pn(a.ai));
            if !UI_ParseAdd(&mut ui.uiInfo.aliasList, MAX_ALIASES, a) {
                com_printf!(c"Too many aliases, last alias replaced!\n");
            }

            token = COM_ParseExt(p, true);
            if first(&token) != b'}' {
                return qfalse;
            }
        }
    }
}

// mode
// 0 - high level parsing
// 1 - team parsing
// 2 - character parsing
fn UI_ParseTeamInfo(ui: &mut UiState, teamFile: &CStr) {
    let mut token: CString;
    //static int mode = 0; TTimo: unused

    let Some(buff) = GetMenuBuffer(teamFile) else { return };

    let mut p: Option<&[c_char]> = Some(&buff);

    loop {
        token = COM_ParseExt(&mut p, true);
        if token.as_bytes().is_empty() || first(&token) == b'}' {
            break;
        }

        if Q_stricmp(&token, c"}") == 0 {
            break;
        }

        if Q_stricmp(&token, c"teams") == 0 {
            if Team_Parse(ui, &mut p) != 0 {
                continue;
            } else {
                break;
            }
        }

        if Q_stricmp(&token, c"characters") == 0 {
            Character_Parse(ui, &mut p);
        }

        if Q_stricmp(&token, c"aliases") == 0 {
            Alias_Parse(ui, &mut p);
        }
    }
}

fn GameType_Parse(ui: &mut UiState, p: &mut Option<&[c_char]>, join: qboolean) -> qboolean {
    let mut token: CString;

    token = COM_ParseExt(p, true);

    if first(&token) != b'{' {
        return qfalse;
    }

    if join != 0 {
        ui.uiInfo.joinGameTypes.clear();
    } else {
        ui.uiInfo.gameTypes.clear();
    }

    loop {
        token = COM_ParseExt(p, true);

        if Q_stricmp(&token, c"}") == 0 {
            return qtrue;
        }

        if token.as_bytes().is_empty() {
            return qfalse;
        }

        if first(&token) == b'{' {
            // two tokens per line, character name and sex
            let mut g = gameTypeInfo::default();
            if String_Parse(ui, p, &mut g.gameType) == 0 || Int_Parse(p, &mut g.gtEnum) == 0 {
                return qfalse;
            }

            if join != 0 {
                if !UI_ParseAdd(&mut ui.uiInfo.joinGameTypes, MAX_GAMETYPES, g) {
                    com_printf!(c"Too many net game types, last one replace!\n");
                }
            } else {
                if !UI_ParseAdd(&mut ui.uiInfo.gameTypes, MAX_GAMETYPES, g) {
                    com_printf!(c"Too many game types, last one replace!\n");
                }
            }

            token = COM_ParseExt(p, true);
            if first(&token) != b'}' {
                return qfalse;
            }
        }
    }
}

fn MapList_Parse(ui: &mut UiState, p: &mut Option<&[c_char]>) -> qboolean {
    let mut token: CString;

    token = COM_ParseExt(p, true);

    if first(&token) != b'{' {
        return qfalse;
    }

    ui.uiInfo.mapCount = 0;

    loop {
        token = COM_ParseExt(p, true);

        if Q_stricmp(&token, c"}") == 0 {
            return qtrue;
        }

        if token.as_bytes().is_empty() {
            return qfalse;
        }

        if first(&token) == b'{' {
            let n = UI_ParseSlot(ui.uiInfo.mapCount, MAX_MAPS) as usize;
            let (mut mapName, mut mapLoadName, mut opponentName) = (None, None, None);
            let ok = String_Parse(ui, p, &mut mapName) != 0 && {
                ui.uiInfo.mapList[n].mapName = mapName;
                String_Parse(ui, p, &mut mapLoadName) != 0
            } && {
                ui.uiInfo.mapList[n].mapLoadName = mapLoadName;
                Int_Parse(p, &mut ui.uiInfo.mapList[n].teamMembers) != 0
            };
            if !ok {
                return qfalse;
            }

            let ok = String_Parse(ui, p, &mut opponentName) != 0;
            ui.uiInfo.mapList[n].opponentName = opponentName;
            if !ok {
                return qfalse;
            }

            ui.uiInfo.mapList[n].typeBits = 0;

            loop {
                token = COM_ParseExt(p, true);
                let c = first(&token);
                if c >= b'0' && c <= b'9' {
                    ui.uiInfo.mapList[n].typeBits |= 1 << (c as c_int - 0x030);
                    if Int_Parse(p, &mut ui.uiInfo.mapList[n].timeToBeat[(c as c_int - 0x30) as usize]) == 0 {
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
            ui.uiInfo.mapList[n].cinematic = -1;
            let shot = trap_R_RegisterShaderNoMip(&va!(c"levelshots/%s_small", ui.pn(ui.uiInfo.mapList[n].mapLoadName)));
            ui.uiInfo.mapList[n].levelShot = shot;

            if ui.uiInfo.mapCount < MAX_MAPS {
                ui.uiInfo.mapCount += 1;
            } else {
                com_printf!(c"Too many maps, last one replaced!\n");
            }
        }
    }
}

fn UI_ParseGameInfo(ui: &mut UiState, teamFile: &CStr) {
    let mut token: CString;
    //int mode = 0; TTimo: unused

    let Some(buff) = GetMenuBuffer(teamFile) else { return };

    let mut p: Option<&[c_char]> = Some(&buff);

    loop {
        token = COM_ParseExt(&mut p, true);
        if token.as_bytes().is_empty() || first(&token) == b'}' {
            break;
        }

        if Q_stricmp(&token, c"}") == 0 {
            break;
        }

        if Q_stricmp(&token, c"gametypes") == 0 {
            if GameType_Parse(ui, &mut p, qfalse) != 0 {
                continue;
            } else {
                break;
            }
        }

        if Q_stricmp(&token, c"joingametypes") == 0 {
            if GameType_Parse(ui, &mut p, qtrue) != 0 {
                continue;
            } else {
                break;
            }
        }

        if Q_stricmp(&token, c"maps") == 0 {
            // start a new menu
            MapList_Parse(ui, &mut p);
        }
    }
}

fn UI_Pause(_ui: &mut UiState, b: qboolean) {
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

fn UI_PlayCinematic(name: &CStr, x: f32, y: f32, w: f32, h: f32) -> c_int {
    trap_CIN_PlayCinematic(name, c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h), CIN_loop | CIN_silent)
}

fn UI_StopCinematic(ui: &mut UiState, mut handle: c_int) {
    if handle >= 0 {
        trap_CIN_StopCinematic(handle);
    } else {
        handle = handle.wrapping_abs();
        if handle == UI_MAPCINEMATIC {
            if let Some(m) = at_mut(&mut ui.uiInfo.mapList, ui.cv.ui_currentMap.integer) {
                if m.cinematic >= 0 {
                    trap_CIN_StopCinematic(m.cinematic);
                    m.cinematic = -1;
                }
            }
        } else if handle == UI_NETMAPCINEMATIC {
            if ui.uiInfo.serverStatus.currentServerCinematic >= 0 {
                trap_CIN_StopCinematic(ui.uiInfo.serverStatus.currentServerCinematic);
                ui.uiInfo.serverStatus.currentServerCinematic = -1;
            }
        } else if handle == UI_CLANCINEMATIC {
            let i: c_int = UI_TeamIndexFromName(ui, &UI_Cvar_VariableString(c"ui_teamName"));
            if i >= 0 && i < (ui.uiInfo.teamList.len() as c_int) {
                if ui.uiInfo.teamList[i as usize].cinematic >= 0 {
                    trap_CIN_StopCinematic(ui.uiInfo.teamList[i as usize].cinematic);
                    ui.uiInfo.teamList[i as usize].cinematic = -1;
                }
            }
        }
    }
}

fn UI_DrawCinematic(handle: c_int, x: f32, y: f32, w: f32, h: f32) {
    trap_CIN_SetExtents(handle, c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h));
    trap_CIN_DrawCinematic(handle);
}

fn UI_RunCinematicFrame(handle: c_int) {
    trap_CIN_RunCinematic(handle);
}

/*
=================
PlayerModel_BuildList
=================
*/
fn UI_BuildQ3Model_List(ui: &mut UiState) {
    let numdirs: c_int;
    let mut numfiles: c_int;
    let mut dirlist = [0 as c_char; 2048];
    let mut filelist = [0 as c_char; 2048];
    let mut skinname = [0 as c_char; 64];
    let mut scratch = [0 as c_char; 256];
    let mut dirptr: usize;
    let mut fileptr: usize;
    let mut i: c_int;
    let mut j: c_int;
    let mut k: c_int;
    let mut dirty: c_int;
    let mut dirlen: usize;
    let mut filelen: usize;

    ui.uiInfo.q3HeadCount = 0;

    // iterate directory of all player models
    numdirs = trap_FS_GetFileList(c"models/players", c"/", &mut dirlist[..2048]);
    dirptr = 0;
    i = 0;
    while i < numdirs && ui.uiInfo.q3HeadCount < MAX_PLAYERMODELS && dirptr < dirlist.len() {
        dirlen = strlen_c(&dirlist[dirptr..]);

        if dirlen != 0 && dirlist[dirptr + dirlen - 1] == b'/' as c_char {
            dirlist[dirptr + dirlen - 1] = 0;
        }

        let dir = cstr(&dirlist[dirptr..]).to_owned();
        if !(dir.as_bytes() == b"." || dir.as_bytes() == b"..") {
            // iterate all skin files in directory
            numfiles = trap_FS_GetFileList(&va!(c"models/players/%s", &dir), c"tga", &mut filelist[..2048]);
            fileptr = 0;
            j = 0;
            while j < numfiles && ui.uiInfo.q3HeadCount < MAX_PLAYERMODELS && fileptr < filelist.len() {
                filelen = strlen_c(&filelist[fileptr..]);

                // (COM_StripExtension does not bound its copy: a name of 64
                // characters or more before the dot overruns skinname; the
                // name is cut to fit here)
                COM_StripExtension(&cstr(&filelist[fileptr..]), &mut skinname);

                // look for icon_????
                if Q_stricmpn(&cstr(&skinname), c"icon_", 5) == 0
                    && !(Q_stricmp(&cstr(&skinname), c"icon_blue") == 0 || Q_stricmp(&cstr(&skinname), c"icon_red") == 0)
                {
                    if Q_stricmp(&cstr(&skinname), c"icon_default") == 0 {
                        // (the C's format is the directory itself)
                        com_sprintf!(&mut scratch, c"%s", &dir);
                    } else {
                        com_sprintf!(&mut scratch, c"%s/%s", &dir, cstr(&skinname[5..]));
                    }
                    dirty = 0;
                    k = 0;
                    while k < ui.uiInfo.q3HeadCount {
                        // (the C compares with the entry after the last, not [k])
                        if Q_stricmp(&cstr(&scratch), &cstr(&ui.uiInfo.q3HeadNames[ui.uiInfo.q3HeadCount as usize])) == 0 {
                            dirty = 1;
                            break;
                        }
                        k += 1;
                    }
                    if dirty == 0 {
                        let n = ui.uiInfo.q3HeadCount as usize;
                        com_sprintf!(&mut ui.uiInfo.q3HeadNames[n], c"%s", cstr(&scratch));
                        let h = trap_R_RegisterShaderNoMip(&va!(c"models/players/%s/%s", &dir, cstr(&skinname)));
                        ui.uiInfo.q3HeadIcons[n] = h;
                        ui.uiInfo.q3HeadCount += 1;
                    }
                }

                j += 1;
                fileptr += filelen + 1;
            }
        }
        i += 1;
        dirptr += dirlen + 1;
    }
}

/*
=================
UI_Init
=================
*/
pub fn _UI_Init(ui: &mut UiState, _inGameLoad: qboolean) {
    let menuSet: CString;

    //uiInfo.inGameLoad = inGameLoad;

    // not in id's C: the QVM's rand() seed is 0 whenever the engine loads
    // it; a native module may stay loaded, so start the sequence again
    // (q3bg's bg_lib.rs)
    srand(0);

    UI_RegisterCvars(ui);
    UI_InitMemory(ui);

    // cache redundant calulations
    trap_GetGlconfig(&mut ui.sh.DC.glconfig);

    // for 640x480 virtualized screen
    // 1.0 / 480.0, 1.0 / 640.0 and 640.0 / 480.0 folded
    ui.sh.DC.yscale = ui.sh.DC.glconfig.vidHeight as f32 * (1.0f64 / 480.0) as f32;
    ui.sh.DC.xscale = ui.sh.DC.glconfig.vidWidth as f32 * (1.0f64 / 640.0) as f32;
    if ui.sh.DC.glconfig.vidWidth.wrapping_mul(480) > ui.sh.DC.glconfig.vidHeight.wrapping_mul(640) {
        // wide screen
        ui.sh.DC.bias =
            0.5 * (ui.sh.DC.glconfig.vidWidth as f32 - ui.sh.DC.glconfig.vidHeight as f32 * (640.0f64 / 480.0) as f32);
    } else {
        // no wide screen
        ui.sh.DC.bias = 0.0;
    }

    //UI_Load();
    // (the callbacks of uiInfo.uiDC are the UiHost methods)
    // (Init_Display: the display context is ui.sh.DC)

    String_Init(ui);

    ui.sh.DC.cursor = trap_R_RegisterShaderNoMip(c"menu/art/3_cursor2");
    ui.sh.DC.whiteShader = trap_R_RegisterShaderNoMip(c"white");

    AssetCache(ui);

    ui.uiInfo.teamList.clear();
    ui.uiInfo.characterCount = 0;
    ui.uiInfo.aliasList.clear();

    // (#ifdef PRE_RELEASE_TADEMO: demoteaminfo.txt, demogameinfo.txt)
    UI_ParseTeamInfo(ui, c"teaminfo.txt");
    UI_LoadTeams(ui);
    UI_ParseGameInfo(ui, c"gameinfo.txt");

    let mut set = UI_Cvar_VariableString(c"ui_menuFiles");
    if set.as_bytes().is_empty() {
        set = c"ui/menus.txt".to_owned();
    }
    menuSet = set;

    // (#if 0: ui/ingame.txt alone when uiInfo.inGameLoad)
    UI_LoadMenus(ui, &menuSet, qtrue);
    UI_LoadMenus(ui, c"ui/ingame.txt", qfalse);

    Menus_CloseAll(ui);

    trap_LAN_LoadCachedServers();
    UI_LoadBestScores(
        ui,
        at(&ui.uiInfo.mapList, ui.cv.ui_currentMap.integer).mapLoadName,
        at(&ui.uiInfo.gameTypes, ui.cv.ui_gameType.integer).gtEnum,
    );

    UI_BuildQ3Model_List(ui);
    UI_LoadBots(ui);

    // sets defaults for ui temp cvars
    ui.uiInfo.effectsColor =
        table_at(&GAMECODE_TO_UI, c_ftoi(trap_Cvar_VariableValue(c"color1")).wrapping_sub(1)).unwrap_or(0);
    ui.uiInfo.currentCrosshair = c_ftoi(trap_Cvar_VariableValue(c"cg_drawCrosshair"));
    trap_Cvar_Set(c"ui_mousePitch", if trap_Cvar_VariableValue(c"m_pitch") >= 0.0 { c"0" } else { c"1" });

    ui.uiInfo.serverStatus.currentServerCinematic = -1;
    ui.uiInfo.previewMovie = -1;

    if trap_Cvar_VariableValue(c"ui_TeamArenaFirstRun") == 0.0 {
        trap_Cvar_Set(c"s_volume", c"0.8");
        trap_Cvar_Set(c"s_musicvolume", c"0.5");
        trap_Cvar_Set(c"ui_TeamArenaFirstRun", c"1");
    }

    trap_Cvar_Register(None, c"debug_protocol", c"", 0);

    trap_Cvar_Set(c"ui_actualNetGameType", &va!(c"%d", ui.cv.ui_netGameType.integer));
}

/*
=================
UI_KeyEvent
=================
*/
pub fn _UI_KeyEvent(ui: &mut UiState, key: c_int, down: qboolean) {
    if Menu_Count(ui) > 0 {
        if let Some(menu) = Menu_GetFocused(ui) {
            if key == K_ESCAPE as c_int && down != 0 && Menus_AnyFullScreenVisible(ui) == 0 {
                Menus_CloseAll(ui);
            } else {
                Menu_HandleKey(ui, menu, key, down);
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
pub fn _UI_MouseEvent(ui: &mut UiState, dx: c_int, dy: c_int) {
    // update mouse screen position
    ui.sh.DC.cursorx = ui.sh.DC.cursorx.wrapping_add(dx);
    if ui.sh.DC.cursorx < 0 {
        ui.sh.DC.cursorx = 0;
    } else if ui.sh.DC.cursorx > SCREEN_WIDTH {
        ui.sh.DC.cursorx = SCREEN_WIDTH;
    }

    ui.sh.DC.cursory = ui.sh.DC.cursory.wrapping_add(dy);
    if ui.sh.DC.cursory < 0 {
        ui.sh.DC.cursory = 0;
    } else if ui.sh.DC.cursory > SCREEN_HEIGHT {
        ui.sh.DC.cursory = SCREEN_HEIGHT;
    }

    if Menu_Count(ui) > 0 {
        //menuDef_t *menu = Menu_GetFocused();
        //Menu_HandleMouseMove(menu, uiInfo.uiDC.cursorx, uiInfo.uiDC.cursory);
        let (x, y) = (ui.sh.DC.cursorx, ui.sh.DC.cursory);
        Display_MouseMove(ui, Idx::NONE, x, y);
    }
}

pub fn UI_LoadNonIngame(ui: &mut UiState) {
    let mut menuSet = UI_Cvar_VariableString(c"ui_menuFiles");
    if menuSet.as_bytes().is_empty() {
        menuSet = c"ui/menus.txt".to_owned();
    }
    UI_LoadMenus(ui, &menuSet, qfalse);
    ui.uiInfo.inGameLoad = qfalse;
}

pub fn _UI_SetActiveMenu(ui: &mut UiState, menu: uiMenuCommand_t) {
    let mut buf = [0 as c_char; 256];

    // this should be the ONLY way the menu system is brought up
    // enusure minumum menu data is cached
    if Menu_Count(ui) > 0 {
        match menu {
            UIMENU_NONE => {
                trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
                trap_Key_ClearStates();
                trap_Cvar_Set(c"cl_paused", c"0");
                Menus_CloseAll(ui);

                return;
            }
            UIMENU_MAIN => {
                //trap_Cvar_Set( "sv_killserver", "1" );
                trap_Key_SetCatcher(KEYCATCH_UI);
                //trap_S_StartLocalSound( trap_S_RegisterSound("sound/misc/menu_background.wav", qfalse) , CHAN_LOCAL_SOUND );
                //trap_S_StartBackgroundTrack("sound/misc/menu_background.wav", NULL);
                if ui.uiInfo.inGameLoad != 0 {
                    UI_LoadNonIngame(ui);
                }
                Menus_CloseAll(ui);
                Menus_ActivateByName(ui, c"main");
                trap_Cvar_VariableStringBuffer(c"com_errorMessage", &mut buf);
                if strlen_c(&buf) != 0 {
                    if ui.cv.ui_singlePlayerActive.integer == 0 {
                        Menus_ActivateByName(ui, c"error_popmenu");
                    } else {
                        trap_Cvar_Set(c"com_errorMessage", c"");
                    }
                }
                return;
            }
            UIMENU_TEAM => {
                trap_Key_SetCatcher(KEYCATCH_UI);
                Menus_ActivateByName(ui, c"team");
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
                if ui.uiInfo.inGameLoad != 0 {
                    UI_LoadNonIngame(ui);
                }
                Menus_CloseAll(ui);
                Menus_ActivateByName(ui, c"endofgame");
                //UI_ConfirmMenu( "Bad CD Key", NULL, NeedCDKeyAction );
                return;
            }
            UIMENU_INGAME => {
                trap_Cvar_Set(c"cl_paused", c"1");
                trap_Key_SetCatcher(KEYCATCH_UI);
                UI_BuildPlayerList(ui);
                Menus_CloseAll(ui);
                Menus_ActivateByName(ui, c"ingame");
                return;
            }
            _ => {}
        }
    }
}

pub fn _UI_IsFullscreen(ui: &mut UiState) -> qboolean {
    Menus_AnyFullScreenVisible(ui)
}

fn UI_ReadableSize(value: c_int) -> CString {
    if value > 1024 * 1024 * 1024 {
        // gigs
        va!(
            c"%d.%02d GB",
            value / (1024 * 1024 * 1024),
            (value % (1024 * 1024 * 1024)).wrapping_mul(100) / (1024 * 1024 * 1024),
        )
    } else if value > 1024 * 1024 {
        // megs
        va!(c"%d.%02d MB", value / (1024 * 1024), (value % (1024 * 1024)).wrapping_mul(100) / (1024 * 1024))
    } else if value > 1024 {
        // kilos
        va!(c"%d KB", value / 1024)
    } else {
        // bytes
        va!(c"%d bytes", value)
    }
}

// Assumes time is in msec
fn UI_PrintTime(mut time: c_int) -> CString {
    time /= 1000; // change to seconds

    if time > 3600 {
        // in the hours range
        va!(c"%d hr %d min", time / 3600, (time % 3600) / 60)
    } else if time > 60 {
        // mins
        va!(c"%d min %d sec", time / 60, time % 60)
    } else {
        // secs
        va!(c"%d sec", time)
    }
}

pub fn Text_PaintCenter(ui: &UiState, x: f32, y: f32, scale: f32, color: &vec4_t, text: &CStr, _adjust: f32) {
    let len: c_int = Text_Width(ui, Some(text), scale, 0);
    Text_Paint(ui, x - (len / 2) as f32, y, scale, color, Some(text), 0.0, 0, ITEM_TEXTSTYLE_SHADOWEDMORE);
}

pub fn Text_PaintCenter_AutoWrapped(
    ui: &UiState,
    x: f32,
    mut y: f32,
    xmax: f32,
    ystep: f32,
    scale: f32,
    color: &vec4_t,
    str: &CStr,
    adjust: f32,
) {
    let mut width: c_int;
    let mut s1: usize;
    let mut s2: usize;
    let mut s3: usize;
    let mut c_bcp: c_char;
    let mut buf = [0 as c_char; 1024];

    if str.to_bytes().is_empty() {
        return;
    }

    Q_strncpyz(&mut buf, str);
    s3 = 0;
    s2 = s3;
    s1 = s2;

    loop {
        loop {
            s3 += 1;
            if !(buf[s3] != b' ' as c_char && buf[s3] != 0) {
                break;
            }
        }
        c_bcp = buf[s3];
        buf[s3] = 0;
        width = Text_Width(ui, Some(&cstr(&buf[s1..])), scale, 0);
        buf[s3] = c_bcp;
        if width as f32 > xmax {
            if s1 == s2 {
                // fuck, don't have a clean cut, we'll overflow
                s2 = s3;
            }
            buf[s2] = 0;
            Text_PaintCenter(ui, x, y, scale, color, &cstr(&buf[s1..]), adjust);
            y += ystep;
            if c_bcp == 0 {
                // that was the last word
                // we could start a new loop, but that wouldn't be much use
                // even if the word is too long, we would overflow it (see above)
                // so just print it now if needed
                s2 += 1;
                if buf.get(s2).is_some_and(|&c| c != 0) {
                    // if we are printing an overflowing line we have s2 == s3
                    Text_PaintCenter(ui, x, y, scale, color, &cstr(&buf[s2..]), adjust);
                }
                break;
            }
            s2 += 1;
            s1 = s2;
            s3 = s2;
        } else {
            s2 = s3;
            if c_bcp == 0 {
                // we reached the end
                Text_PaintCenter(ui, x, y, scale, color, &cstr(&buf[s1..]), adjust);
                break;
            }
        }
    }
}

fn UI_DisplayDownloadInfo(ui: &UiState, downloadName: &CStr, centerPoint: f32, yStart: f32, scale: f32) {
    let downloadSize: c_int;
    let downloadCount: c_int;
    let downloadTime: c_int;
    let xferRate: c_int;
    let leftWidth: c_int;
    let s: CString;

    downloadSize = c_ftoi(trap_Cvar_VariableValue(c"cl_downloadSize"));
    downloadCount = c_ftoi(trap_Cvar_VariableValue(c"cl_downloadCount"));
    downloadTime = c_ftoi(trap_Cvar_VariableValue(c"cl_downloadTime"));

    leftWidth = 320;

    UI_SetColor(Some(&colorWhite));
    Text_PaintCenter(ui, centerPoint, yStart + 112.0, scale, &colorWhite, c"Downloading:", 0.0);
    Text_PaintCenter(ui, centerPoint, yStart + 192.0, scale, &colorWhite, c"Estimated time left:", 0.0);
    Text_PaintCenter(ui, centerPoint, yStart + 248.0, scale, &colorWhite, c"Transfer rate:", 0.0);

    if downloadSize > 0 {
        s = va!(c"%s (%d%%)", downloadName, c_div(downloadCount.wrapping_mul(100), downloadSize));
    } else {
        s = downloadName.to_owned();
    }

    Text_PaintCenter(ui, centerPoint, yStart + 136.0, scale, &colorWhite, &s, 0.0);

    let dlSizeBuf = UI_ReadableSize(downloadCount);
    let totalSizeBuf = UI_ReadableSize(downloadSize);

    if downloadCount < 4096 || downloadTime == 0 {
        Text_PaintCenter(ui, leftWidth as f32, yStart + 216.0, scale, &colorWhite, c"estimating", 0.0);
        Text_PaintCenter(
            ui,
            leftWidth as f32,
            yStart + 160.0,
            scale,
            &colorWhite,
            &va!(c"(%s of %s copied)", &dlSizeBuf, &totalSizeBuf),
            0.0,
        );
    } else {
        if ui.sh.DC.realTime.wrapping_sub(downloadTime) / 1000 != 0 {
            xferRate = c_div(downloadCount, ui.sh.DC.realTime.wrapping_sub(downloadTime) / 1000);
        } else {
            xferRate = 0;
        }
        let xferRateBuf = UI_ReadableSize(xferRate);

        // Extrapolate estimated completion time
        if downloadSize != 0 && xferRate != 0 {
            let n: c_int = c_div(downloadSize, xferRate); // estimated time for entire d/l in secs

            // We do it in K (/1024) because we'd overflow around 4MB
            let dlTimeBuf =
                UI_PrintTime(n.wrapping_sub(c_div((downloadCount / 1024).wrapping_mul(n), downloadSize / 1024)).wrapping_mul(1000));

            Text_PaintCenter(ui, leftWidth as f32, yStart + 216.0, scale, &colorWhite, &dlTimeBuf, 0.0);
            Text_PaintCenter(
                ui,
                leftWidth as f32,
                yStart + 160.0,
                scale,
                &colorWhite,
                &va!(c"(%s of %s copied)", &dlSizeBuf, &totalSizeBuf),
                0.0,
            );
        } else {
            Text_PaintCenter(ui, leftWidth as f32, yStart + 216.0, scale, &colorWhite, c"estimating", 0.0);
            if downloadSize != 0 {
                Text_PaintCenter(
                    ui,
                    leftWidth as f32,
                    yStart + 160.0,
                    scale,
                    &colorWhite,
                    &va!(c"(%s of %s copied)", &dlSizeBuf, &totalSizeBuf),
                    0.0,
                );
            } else {
                Text_PaintCenter(
                    ui,
                    leftWidth as f32,
                    yStart + 160.0,
                    scale,
                    &colorWhite,
                    &va!(c"(%s copied)", &dlSizeBuf),
                    0.0,
                );
            }
        }

        if xferRate != 0 {
            Text_PaintCenter(
                ui,
                leftWidth as f32,
                yStart + 272.0,
                scale,
                &colorWhite,
                &va!(c"%s/Sec", &xferRateBuf),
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
pub fn UI_DrawConnectScreen(ui: &mut UiState, overlay: qboolean) {
    let s: CString;
    let mut cstate: uiClientState_t = q3zero::zeroed();
    let mut info = [0 as c_char; MAX_INFO_VALUE as usize];
    let mut text = [0 as c_char; 256];
    let centerPoint: f32;
    let yStart: f32;
    let scale: f32;

    let menu = Menus_FindByName(ui, c"Connect");

    if overlay == 0 {
        if let Some(menu) = menu {
            Menu_Paint(ui, menu, qtrue);
        }
    }

    if overlay == 0 {
        centerPoint = 320.0;
        yStart = 130.0;
        scale = 0.5;
    } else {
        return;
    }

    // see what information we should display
    trap_GetClientState(&mut cstate);

    info[0] = 0;
    if trap_GetConfigString(CS_SERVERINFO as c_int, &mut info) != 0 {
        Text_PaintCenter(
            ui,
            centerPoint,
            yStart,
            scale,
            &colorWhite,
            &va!(c"Loading %s", &Info_ValueForKey(&cstr(&info), c"mapname")),
            0.0,
        );
    }

    if Q_stricmp(&cstr(&cstate.servername), c"localhost") == 0 {
        Text_PaintCenter(
            ui,
            centerPoint,
            yStart + 48.0,
            scale,
            &colorWhite,
            c"Starting up...",
            ITEM_TEXTSTYLE_SHADOWEDMORE as f32,
        );
    } else {
        // (strcpy in the C, which overruns text with a long servername:
        // at most 255 characters here)
        Q_strncpyz(&mut text, &va!(c"Connecting to %s", cstr(&cstate.servername)));
        Text_PaintCenter(ui, centerPoint, yStart + 48.0, scale, &colorWhite, &cstr(&text), ITEM_TEXTSTYLE_SHADOWEDMORE as f32);
    }

    // display global MOTD at bottom
    Text_PaintCenter(
        ui,
        centerPoint,
        600.0,
        scale,
        &colorWhite,
        &Info_ValueForKey(&cstr(&cstate.updateInfoString), c"motd"),
        0.0,
    );
    // print any server info (server full, bad version, etc)
    // ordered comparisons of connstate_t as ints, as the port had them
    // (q3types' enum is unsigned)
    if (cstate.connState as c_int) < CA_CONNECTED as c_int {
        Text_PaintCenter_AutoWrapped(
            ui,
            centerPoint,
            yStart + 176.0,
            630.0,
            20.0,
            scale,
            &colorWhite,
            &cstr(&cstate.messageString),
            0.0,
        );
    }

    if ui.lastConnState as c_int > cstate.connState as c_int {
        ui.lastLoadingText[0] = 0;
    }
    ui.lastConnState = cstate.connState;

    match cstate.connState {
        CA_CONNECTING => {
            s = va!(c"Awaiting connection...%i", cstate.connectPacketCount);
        }
        CA_CHALLENGING => {
            s = va!(c"Awaiting challenge...%i", cstate.connectPacketCount);
        }
        CA_CONNECTED => {
            let mut downloadName = [0 as c_char; MAX_INFO_VALUE as usize];

            trap_Cvar_VariableStringBuffer(c"cl_downloadName", &mut downloadName);
            if downloadName[0] != 0 {
                UI_DisplayDownloadInfo(ui, &cstr(&downloadName), centerPoint, yStart, scale);
                return;
            }
            s = c"Awaiting gamestate...".to_owned();
        }
        CA_LOADING => return,
        CA_PRIMED => return,
        _ => return,
    }

    if Q_stricmp(&cstr(&cstate.servername), c"localhost") != 0 {
        Text_PaintCenter(ui, centerPoint, yStart + 80.0, scale, &colorWhite, &s, 0.0);
    }

    // password required / connection rejected information goes here
}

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

q3zero::zeroable!(UiCvars);

impl UiCvars {
    fn new() -> UiCvars {
        // vmCvar_t is plain data; all zeros is the C's initial value
        q3zero::zeroed()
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
pub fn UI_RegisterCvars(ui: &mut UiState) {
    let cv = &mut ui.cv;
    for (field, name, default, flags) in &CVAR_TABLE {
        trap_Cvar_Register(Some(field(cv)), name, default, *flags);
    }
}

/*
=================
UI_UpdateCvars
=================
*/
pub fn UI_UpdateCvars(ui: &mut UiState) {
    let cv = &mut ui.cv;
    for (field, ..) in &CVAR_TABLE {
        trap_Cvar_Update(field(cv));
    }
}

/*
=================
ArenaServers_StopRefresh
=================
*/
fn UI_StopServerRefresh(ui: &mut UiState) {
    let count: c_int;

    if ui.uiInfo.serverStatus.refreshActive == 0 {
        // not currently refreshing
        return;
    }
    ui.uiInfo.serverStatus.refreshActive = qfalse;
    com_printf!(
        c"%d servers listed in browser with %d players.\n",
        ui.uiInfo.serverStatus.numDisplayServers,
        ui.uiInfo.serverStatus.numPlayersOnServers,
    );
    count = trap_LAN_GetServerCount(ui.cv.ui_netSource.integer);
    if count.wrapping_sub(ui.uiInfo.serverStatus.numDisplayServers) > 0 {
        com_printf!(
            c"%d servers not listed due to packet loss or pings higher than %d\n",
            count.wrapping_sub(ui.uiInfo.serverStatus.numDisplayServers),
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
fn UI_DoServerRefresh(ui: &mut UiState) {
    let mut wait: qboolean = qfalse;

    if ui.uiInfo.serverStatus.refreshActive == 0 {
        return;
    }
    if ui.cv.ui_netSource.integer != AS_FAVORITES {
        if ui.cv.ui_netSource.integer == AS_LOCAL {
            if trap_LAN_GetServerCount(ui.cv.ui_netSource.integer) == 0 {
                wait = qtrue;
            }
        } else {
            if trap_LAN_GetServerCount(ui.cv.ui_netSource.integer) < 0 {
                wait = qtrue;
            }
        }
    }

    if ui.sh.DC.realTime < ui.uiInfo.serverStatus.refreshtime {
        if wait != 0 {
            return;
        }
    }

    // if still trying to retrieve pings
    if trap_LAN_UpdateVisiblePings(ui.cv.ui_netSource.integer) {
        ui.uiInfo.serverStatus.refreshtime = ui.sh.DC.realTime.wrapping_add(1000);
    } else if wait == 0 {
        // get the last servers in the list
        UI_BuildServerDisplayList(ui, 2);
        // stop the refresh
        UI_StopServerRefresh(ui);
    }
    //
    UI_BuildServerDisplayList(ui, qfalse);
}

/*
=================
UI_StartServerRefresh
=================
*/
fn UI_StartServerRefresh(ui: &mut UiState, full: qboolean) {
    let i: c_int;

    let mut q = qtime_t::default();
    trap_RealTime(&mut q);
    trap_Cvar_Set(
        &va!(c"ui_lastServerRefresh_%i", ui.cv.ui_netSource.integer),
        &va!(
            c"%s-%i, %i at %i:%i",
            str_at(&MONTH_ABBREV, q.tm_mon).unwrap_or(c"(null)"),
            q.tm_mday,
            1900i32.wrapping_add(q.tm_year),
            q.tm_hour,
            q.tm_min,
        ),
    );

    if full == 0 {
        UI_UpdatePendingPings(ui);
        return;
    }

    ui.uiInfo.serverStatus.refreshActive = qtrue;
    ui.uiInfo.serverStatus.nextDisplayRefresh = ui.sh.DC.realTime.wrapping_add(1000);
    // clear number of displayed servers
    ui.uiInfo.serverStatus.numDisplayServers = 0;
    ui.uiInfo.serverStatus.numPlayersOnServers = 0;
    // mark all servers as visible so we store ping updates for them
    trap_LAN_MarkServerVisible(ui.cv.ui_netSource.integer, -1, true);
    // reset all the pings
    trap_LAN_ResetPings(ui.cv.ui_netSource.integer);
    //
    if ui.cv.ui_netSource.integer == AS_LOCAL {
        trap_Cmd_ExecuteText(EXEC_NOW as c_int, c"localservers\n");
        ui.uiInfo.serverStatus.refreshtime = ui.sh.DC.realTime.wrapping_add(1000);
        return;
    }

    ui.uiInfo.serverStatus.refreshtime = ui.sh.DC.realTime.wrapping_add(5000);
    if ui.cv.ui_netSource.integer == AS_GLOBAL || ui.cv.ui_netSource.integer == AS_MPLAYER {
        if ui.cv.ui_netSource.integer == AS_GLOBAL {
            i = 0;
        } else {
            i = 1;
        }

        let ptr = UI_Cvar_VariableString(c"debug_protocol");
        if !ptr.as_bytes().is_empty() {
            trap_Cmd_ExecuteText(EXEC_NOW as c_int, &va!(c"globalservers %d %s full empty\n", i, &ptr));
        } else {
            trap_Cmd_ExecuteText(
                EXEC_NOW as c_int,
                &va!(c"globalservers %d %d full empty\n", i, c_ftoi(trap_Cvar_VariableValue(c"protocol"))),
            );
        }
    }
}

/// The host of ui_shared: the C's uiInfo.uiDC callbacks (set in _UI_Init)
/// are these methods, and the traps ui_shared.c calls.
impl UiHost for UiState {
    fn sh(&mut self) -> &mut UiShared {
        &mut self.sh
    }

    fn registerShaderNoMip(&mut self, p: &CStr) -> qhandle_t {
        trap_R_RegisterShaderNoMip(p)
    }
    fn setColor(&mut self, v: Option<&vec4_t>) {
        UI_SetColor(v)
    }
    fn drawHandlePic(&mut self, x: f32, y: f32, w: f32, h: f32, asset: qhandle_t) {
        UI_DrawHandlePic(self, x, y, w, h, asset)
    }
    fn drawStretchPic(&mut self, x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t) {
        trap_R_DrawStretchPic(x, y, w, h, s1, t1, s2, t2, hShader)
    }
    fn drawText(
        &mut self,
        x: f32,
        y: f32,
        scale: f32,
        color: &vec4_t,
        text: &CStr,
        adjust: f32,
        limit: c_int,
        style: c_int,
    ) {
        Text_Paint(self, x, y, scale, color, Some(text), adjust, limit, style)
    }
    fn textWidth(&mut self, text: &CStr, scale: f32, limit: c_int) -> c_int {
        Text_Width(self, Some(text), scale, limit)
    }
    fn textHeight(&mut self, text: &CStr, scale: f32, limit: c_int) -> c_int {
        Text_Height(self, Some(text), scale, limit)
    }
    fn registerModel(&mut self, p: &CStr) -> qhandle_t {
        trap_R_RegisterModel(p)
    }
    fn modelBounds(&mut self, model: qhandle_t, min: &mut vec3_t, max: &mut vec3_t) {
        trap_R_ModelBounds(model, min, max)
    }
    fn fillRect(&mut self, x: f32, y: f32, w: f32, h: f32, color: &vec4_t) {
        UI_FillRect(self, x, y, w, h, color)
    }
    fn drawRect(&mut self, x: f32, y: f32, w: f32, h: f32, size: f32, color: &vec4_t) {
        _UI_DrawRect(self, x, y, w, h, size, color)
    }
    fn drawSides(&mut self, x: f32, y: f32, w: f32, h: f32, size: f32) {
        _UI_DrawSides(self, x, y, w, h, size)
    }
    fn drawTopBottom(&mut self, x: f32, y: f32, w: f32, h: f32, size: f32) {
        _UI_DrawTopBottom(self, x, y, w, h, size)
    }
    fn clearScene(&mut self) {
        trap_R_ClearScene()
    }
    fn addRefEntityToScene(&mut self, re: &refEntity_t) {
        trap_R_AddRefEntityToScene(re)
    }
    fn renderScene(&mut self, fd: &refdef_t) {
        trap_R_RenderScene(fd)
    }
    fn registerFont(&mut self, pFontname: &CStr, pointSize: c_int, font: &mut fontInfo_t) {
        trap_R_RegisterFont(pFontname, pointSize, font)
    }
    fn ownerDrawItem(
        &mut self,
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
        color: &vec4_t,
        shader: qhandle_t,
        textStyle: c_int,
    ) {
        UI_OwnerDraw(
            self,
            x,
            y,
            w,
            h,
            text_x,
            text_y,
            ownerDraw,
            ownerDrawFlags,
            align,
            special,
            scale,
            color,
            shader,
            textStyle,
        )
    }
    fn getValue(&mut self, ownerDraw: c_int) -> f32 {
        UI_GetValue(self, ownerDraw)
    }
    fn ownerDrawVisible(&mut self, flags: c_int) -> qboolean {
        UI_OwnerDrawVisible(self, flags)
    }
    fn runScript(&mut self, p: &mut Option<&[c_char]>) {
        UI_RunMenuScript(self, p)
    }
    fn getTeamColor(&mut self, color: &mut vec4_t) {
        UI_GetTeamColor(self, color)
    }
    fn getCVarString(&mut self, cvar: &CStr, buffer: &mut [c_char]) {
        trap_Cvar_VariableStringBuffer(cvar, buffer)
    }
    fn getCVarValue(&mut self, cvar: &CStr) -> f32 {
        trap_Cvar_VariableValue(cvar)
    }
    fn setCVar(&mut self, cvar: &CStr, value: &CStr) {
        trap_Cvar_Set(cvar, value)
    }
    fn drawTextWithCursor(
        &mut self,
        x: f32,
        y: f32,
        scale: f32,
        color: &vec4_t,
        text: &CStr,
        cursorPos: c_int,
        cursor: c_char,
        limit: c_int,
        style: c_int,
    ) {
        Text_PaintWithCursor(self, x, y, scale, color, Some(text), cursorPos, cursor, limit, style)
    }
    fn setOverstrikeMode(&mut self, b: qboolean) {
        trap_Key_SetOverstrikeMode(b != 0)
    }
    fn getOverstrikeMode(&mut self) -> qboolean {
        trap_Key_GetOverstrikeMode() as qboolean
    }
    fn startLocalSound(&mut self, sfx: sfxHandle_t, channelNum: c_int) {
        trap_S_StartLocalSound(sfx, channelNum)
    }
    fn ownerDrawHandleKey(&mut self, ownerDraw: c_int, flags: c_int, special: &mut f32, key: c_int) -> qboolean {
        UI_OwnerDrawHandleKey(self, ownerDraw, flags, special, key)
    }
    fn feederCount(&mut self, feederID: f32) -> c_int {
        UI_FeederCount(self, feederID)
    }
    fn feederItemText(&mut self, feederID: f32, index: c_int, column: c_int, handle: &mut qhandle_t) -> CString {
        UI_FeederItemText(self, feederID, index, column, handle)
    }
    fn feederItemImage(&mut self, feederID: f32, index: c_int) -> qhandle_t {
        UI_FeederItemImage(self, feederID, index)
    }
    fn feederSelection(&mut self, feederID: f32, index: c_int) {
        UI_FeederSelection(self, feederID, index)
    }
    fn keynumToStringBuf(&mut self, keynum: c_int, buf: &mut [c_char]) {
        trap_Key_KeynumToStringBuf(keynum, buf)
    }
    fn getBindingBuf(&mut self, keynum: c_int, buf: &mut [c_char]) {
        trap_Key_GetBindingBuf(keynum, buf)
    }
    fn setBinding(&mut self, keynum: c_int, binding: &CStr) {
        trap_Key_SetBinding(keynum, binding)
    }
    fn executeText(&mut self, exec_when: c_int, text: &CStr) {
        trap_Cmd_ExecuteText(exec_when, text)
    }
    fn Error(&mut self, level: c_int, error: &CStr) -> ! {
        Com_Error(level, error)
    }
    fn Print(&mut self, msg: &CStr) {
        Com_Printf(msg)
    }
    fn Pause(&mut self, b: qboolean) {
        UI_Pause(self, b)
    }
    fn ownerDrawWidth(&mut self, ownerDraw: c_int, scale: f32) -> c_int {
        UI_OwnerDrawWidth(self, ownerDraw, scale)
    }
    fn registerSound(&mut self, name: &CStr, compressed: qboolean) -> sfxHandle_t {
        trap_S_RegisterSound(name, compressed != 0)
    }
    fn startBackgroundTrack(&mut self, intro: &CStr, loop_: &CStr) {
        trap_S_StartBackgroundTrack(intro, loop_)
    }
    fn stopBackgroundTrack(&mut self) {
        trap_S_StopBackgroundTrack()
    }
    fn playCinematic(&mut self, name: &CStr, x: f32, y: f32, w: f32, h: f32) -> c_int {
        UI_PlayCinematic(name, x, y, w, h)
    }
    fn stopCinematic(&mut self, handle: c_int) {
        UI_StopCinematic(self, handle)
    }
    fn drawCinematic(&mut self, handle: c_int, x: f32, y: f32, w: f32, h: f32) {
        UI_DrawCinematic(handle, x, y, w, h)
    }
    fn runCinematicFrame(&mut self, handle: c_int) {
        UI_RunCinematicFrame(handle)
    }

    fn trap_PC_ReadToken(&mut self, handle: c_int, pc_token: &mut pc_token_t) -> c_int {
        trap_PC_ReadToken(handle, pc_token)
    }
    fn trap_PC_SourceFileAndLine(&mut self, handle: c_int, filename: &mut [c_char], line: &mut c_int) -> c_int {
        trap_PC_SourceFileAndLine(handle, filename, line)
    }
}

/// Puts the module's globals back to their startup values, as id's dlclose
/// and the next dlopen did (VM_Create calls this before `set_imports`).
pub fn reset() {
    UI.reset();
}
