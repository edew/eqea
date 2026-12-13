//! ui_gameinfo.c: arena and bot info, and the single player game's
//! progress (scores, awards, tier videos) in cvars.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

//
// arena and bot info
//

const POOLSIZE: c_int = 128 * 1024;

/// The arena and bot infos (Info strings in the pool, by their offset in it)
#[derive(Clone)]
pub struct GameInfo {
    ui_botInfos: Vec<usize>,
    ui_arenaInfos: Vec<usize>,
    ui_numSinglePlayerArenas: c_int,
    ui_numSpecialSinglePlayerArenas: c_int,
    pool: Pool,
}

impl GameInfo {
    pub const fn new() -> GameInfo {
        GameInfo {
            ui_botInfos: Vec::new(),
            ui_arenaInfos: Vec::new(),
            ui_numSinglePlayerArenas: 0,
            ui_numSpecialSinglePlayerArenas: 0,
            pool: Pool { memoryPool: Vec::new(), allocPoint: 0, outOfMemory: 0 },
        }
    }

    /// The info string at `off` of the pool
    fn at(&self, off: usize) -> CString {
        cstr(&self.pool.memoryPool[off..])
    }

    /// The info string at `off` of the pool, to edit in place (the C wrote
    /// the "num" key into the extra space UI_ParseInfos allocated)
    fn at_mut(&mut self, off: usize) -> &mut [c_char] {
        &mut self.pool.memoryPool[off..]
    }
}

/// The infos' memory: POOLSIZE bytes, handed out in 32-byte steps
#[derive(Clone)]
pub struct Pool {
    memoryPool: Vec<c_char>,
    allocPoint: c_int,
    outOfMemory: c_int,
}

impl Pool {
    /*
    ===============
    UI_Alloc
    ===============
    */
    /// the offset of the `size` bytes in memoryPool; None: the C's NULL
    fn UI_Alloc(&mut self, size: c_int) -> Option<usize> {
        if self.allocPoint.wrapping_add(size) > POOLSIZE {
            self.outOfMemory = qtrue as c_int;
            return None;
        }

        let p = self.allocPoint as usize;

        self.allocPoint = self.allocPoint.wrapping_add(size.wrapping_add(31) & !31);

        Some(p)
    }

    /*
    ===============
    UI_InitMemory
    ===============
    */
    fn UI_InitMemory(&mut self) {
        if self.memoryPool.is_empty() {
            self.memoryPool = vec![0; POOLSIZE as usize];
        }
        self.allocPoint = 0;
        self.outOfMemory = qfalse as c_int;
    }
}

/// strstr(h, n) != NULL
fn contains(h: &CStr, n: &[u8]) -> bool {
    h.to_bytes().windows(n.len()).any(|w| w == n)
}

/*
===============
UI_ParseInfos
===============
*/
/// Appends the infos in buf to `infos`, at most `max` of them; the count
/// `buf`: the text, parsed with COM_Parse (its end ends the text)
fn UI_ParseInfos(pool: &mut Pool, buf: &[c_char], max: c_int, infos: &mut Vec<usize>) -> c_int {
    let mut key = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let mut buf = Some(buf);

    let mut count = 0;
    loop {
        let mut token = COM_Parse(&mut buf);
        if token.as_bytes().is_empty() {
            break;
        }
        if token.as_bytes() != b"{" {
            com_printf!(c"Missing { in info file\n");
            break;
        }

        if count == max {
            com_printf!(c"Max infos exceeded\n");
            break;
        }

        info[0] = 0;
        loop {
            token = COM_ParseExt(&mut buf, true);
            if token.as_bytes().is_empty() {
                com_printf!(c"Unexpected end of info file\n");
                break;
            }
            if token.as_bytes() == b"}" {
                break;
            }
            Q_strncpyz(&mut key, &token);

            token = COM_ParseExt(&mut buf, false);
            if token.as_bytes().is_empty() {
                token = CString::from(c"<NULL>");
            }
            Info_SetValueForKey(&mut info, &cstr(&key), &token);
        }
        //NOTE: extra space for arena number
        let len = cstr(&info).to_bytes().len();
        let slot =
            pool.UI_Alloc((len + c"\\num\\".to_bytes().len() + va!(c"%d", MAX_ARENAS).as_bytes().len() + 1) as c_int);
        if let Some(slot) = slot {
            pool.memoryPool[slot..slot + len + 1].copy_from_slice(&info[..len + 1]);
            infos.push(slot);
            count += 1;
        }
    }
    count
}

/*
===============
UI_LoadArenasFromFile
===============
*/
fn UI_LoadArenasFromFile(ui: &mut Ui, filename: &CStr) {
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_ARENAS_TEXT as usize];

    let len = trap_FS_FOpenFile(filename, Some(&mut f), FS_READ);
    if f == 0 {
        trap_Print(&va!(c"^1file not found: %s\n", filename));
        return;
    }
    if len >= MAX_ARENAS_TEXT {
        trap_Print(&va!(c"^1file too large: %s is %i, max allowed is %i", filename, len, MAX_ARENAS_TEXT));
        trap_FS_FCloseFile(f);
        return;
    }

    cwith_bytes_mut(&mut buf[..len as usize], |b| trap_FS_Read(b, f));
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);

    let gi = &mut ui.gi;
    UI_ParseInfos(&mut gi.pool, &chars(&cstr(&buf)), MAX_ARENAS - gi.ui_arenaInfos.len() as c_int, &mut gi.ui_arenaInfos);
}

/*
===============
UI_LoadArenas
===============
*/
fn UI_LoadArenas(ui: &mut Ui) {
    let mut arenasFile: vmCvar_t = q3zero::zeroed();
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];

    ui.gi.ui_arenaInfos.clear();

    trap_Cvar_Register(Some(&mut arenasFile), c"g_arenasFile", c"", CVAR_INIT | CVAR_ROM);
    if arenasFile.string[0] != 0 {
        UI_LoadArenasFromFile(ui, &cstr(&arenasFile.string));
    } else {
        UI_LoadArenasFromFile(ui, c"scripts/arenas.txt");
    }

    // get all arenas from .arena files
    let numdirs = trap_FS_GetFileList(c"scripts", c".arena", &mut dirlist);
    let mut dirptr = 0;
    for _ in 0..numdirs {
        let dir = cstr(&dirlist[dirptr..]);
        let dirlen = dir.to_bytes().len();
        Q_strncpyz(&mut filename, c"scripts/");
        Q_strcat(&mut filename, &dir);
        UI_LoadArenasFromFile(ui, &cstr(&filename));
        dirptr += dirlen + 1;
    }
    trap_Print(&va!(c"%i arenas parsed\n", (ui.gi.ui_arenaInfos.len() as c_int)));
    if ui.gi.pool.outOfMemory != 0 {
        trap_Print(c"^3WARNING: not anough memory in pool to load all arenas\n");
    }

    // set initial numbers
    for n in 0..ui.gi.ui_arenaInfos.len() as c_int {
        let off = ui.gi.ui_arenaInfos[n as usize];
        Info_SetValueForKey(ui.gi.at_mut(off), c"num", &va!(c"%i", n));
    }

    // go through and count single players levels
    ui.gi.ui_numSinglePlayerArenas = 0;
    ui.gi.ui_numSpecialSinglePlayerArenas = 0;
    for n in 0..ui.gi.ui_arenaInfos.len() {
        let info = ui.gi.at(ui.gi.ui_arenaInfos[n]);
        // determine type
        let type_ = Info_ValueForKey(&info, c"type");

        // if no type specified, it will be treated as "ffa"
        if type_.as_bytes().is_empty() {
            continue;
        }

        if contains(&type_, b"single") {
            // check for special single player arenas (training, final)
            let tag = Info_ValueForKey(&info, c"special");
            if !tag.as_bytes().is_empty() {
                ui.gi.ui_numSpecialSinglePlayerArenas += 1;
                continue;
            }

            ui.gi.ui_numSinglePlayerArenas += 1;
        }
    }

    let n = ui.gi.ui_numSinglePlayerArenas % ARENAS_PER_TIER;
    if n != 0 {
        ui.gi.ui_numSinglePlayerArenas -= n;
        trap_Print(&va!(c"%i arenas ignored to make count divisible by %i\n", n, ARENAS_PER_TIER));
    }

    // go through once more and assign number to the levels
    let mut singlePlayerNum = 0;
    let mut specialNum = singlePlayerNum + ui.gi.ui_numSinglePlayerArenas;
    let mut otherNum = specialNum + ui.gi.ui_numSpecialSinglePlayerArenas;
    for n in 0..ui.gi.ui_arenaInfos.len() {
        let off = ui.gi.ui_arenaInfos[n];
        // determine type
        let type_ = Info_ValueForKey(&ui.gi.at(off), c"type");

        // if no type specified, it will be treated as "ffa"
        if !type_.as_bytes().is_empty() && contains(&type_, b"single") {
            // check for special single player arenas (training, final)
            let tag = Info_ValueForKey(&ui.gi.at(off), c"special");
            if !tag.as_bytes().is_empty() {
                Info_SetValueForKey(ui.gi.at_mut(off), c"num", &va!(c"%i", specialNum));
                specialNum += 1;
                continue;
            }

            Info_SetValueForKey(ui.gi.at_mut(off), c"num", &va!(c"%i", singlePlayerNum));
            singlePlayerNum += 1;
            continue;
        }

        Info_SetValueForKey(ui.gi.at_mut(off), c"num", &va!(c"%i", otherNum));
        otherNum += 1;
    }
}

/*
===============
UI_GetArenaInfoByNumber
===============
*/
/// None: the C's NULL
pub fn UI_GetArenaInfoByNumber(ui: &Ui, num: c_int) -> Option<CString> {
    if num < 0 || num >= (ui.gi.ui_arenaInfos.len() as c_int) {
        trap_Print(&va!(c"^1Invalid arena number: %i\n", num));
        return None;
    }

    for n in 0..ui.gi.ui_arenaInfos.len() {
        let info = ui.gi.at(ui.gi.ui_arenaInfos[n]);
        let value = Info_ValueForKey(&info, c"num");
        if !value.as_bytes().is_empty() && atoi(&value) == num {
            return Some(info);
        }
    }

    None
}

/*
===============
UI_GetArenaInfoByNumber
===============
*/
pub fn UI_GetArenaInfoByMap(ui: &Ui, map: &CStr) -> Option<CString> {
    for n in 0..ui.gi.ui_arenaInfos.len() {
        let info = ui.gi.at(ui.gi.ui_arenaInfos[n]);
        if Q_stricmp(&Info_ValueForKey(&info, c"map"), map) == 0 {
            return Some(info);
        }
    }

    None
}

/*
===============
UI_GetSpecialArenaInfo
===============
*/
pub fn UI_GetSpecialArenaInfo(ui: &Ui, tag: &CStr) -> Option<CString> {
    for n in 0..ui.gi.ui_arenaInfos.len() {
        let info = ui.gi.at(ui.gi.ui_arenaInfos[n]);
        if Q_stricmp(&Info_ValueForKey(&info, c"special"), tag) == 0 {
            return Some(info);
        }
    }

    None
}

/*
===============
UI_LoadBotsFromFile
===============
*/
fn UI_LoadBotsFromFile(ui: &mut Ui, filename: &CStr) {
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_BOTS_TEXT as usize];

    let len = trap_FS_FOpenFile(filename, Some(&mut f), FS_READ);
    if f == 0 {
        trap_Print(&va!(c"^1file not found: %s\n", filename));
        return;
    }
    if len >= MAX_BOTS_TEXT {
        trap_Print(&va!(c"^1file too large: %s is %i, max allowed is %i", filename, len, MAX_BOTS_TEXT));
        trap_FS_FCloseFile(f);
        return;
    }

    cwith_bytes_mut(&mut buf[..len as usize], |b| trap_FS_Read(b, f));
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);

    let gi = &mut ui.gi;
    UI_ParseInfos(&mut gi.pool, &chars(&cstr(&buf)), MAX_BOTS - gi.ui_botInfos.len() as c_int, &mut gi.ui_botInfos);
    if gi.pool.outOfMemory != 0 {
        trap_Print(c"^3WARNING: not anough memory in pool to load all bots\n");
    }
}

/*
===============
UI_LoadBots
===============
*/
fn UI_LoadBots(ui: &mut Ui) {
    let mut botsFile: vmCvar_t = q3zero::zeroed();
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];

    ui.gi.ui_botInfos.clear();

    trap_Cvar_Register(Some(&mut botsFile), c"g_botsFile", c"", CVAR_INIT | CVAR_ROM);
    if botsFile.string[0] != 0 {
        UI_LoadBotsFromFile(ui, &cstr(&botsFile.string));
    } else {
        UI_LoadBotsFromFile(ui, c"scripts/bots.txt");
    }

    // get all bots from .bot files
    let numdirs = trap_FS_GetFileList(c"scripts", c".bot", &mut dirlist);
    let mut dirptr = 0;
    for _ in 0..numdirs {
        let dir = cstr(&dirlist[dirptr..]);
        let dirlen = dir.to_bytes().len();
        Q_strncpyz(&mut filename, c"scripts/");
        Q_strcat(&mut filename, &dir);
        UI_LoadBotsFromFile(ui, &cstr(&filename));
        dirptr += dirlen + 1;
    }
    trap_Print(&va!(c"%i bots parsed\n", (ui.gi.ui_botInfos.len() as c_int)));
}

/*
===============
UI_GetBotInfoByNumber
===============
*/
pub fn UI_GetBotInfoByNumber(ui: &Ui, num: c_int) -> Option<CString> {
    ui.gi.bot_info(num)
}

impl GameInfo {
    /// UI_GetBotInfoByNumber
    pub fn bot_info(&self, num: c_int) -> Option<CString> {
        if num < 0 || num >= (self.ui_botInfos.len() as c_int) {
            trap_Print(&va!(c"^1Invalid bot number: %i\n", num));
            return None;
        }
        Some(self.at(self.ui_botInfos[num as usize]))
    }
}

/*
===============
UI_GetBotInfoByName
===============
*/
pub fn UI_GetBotInfoByName(ui: &Ui, name: &CStr) -> Option<CString> {
    for n in 0..ui.gi.ui_botInfos.len() {
        let info = ui.gi.at(ui.gi.ui_botInfos[n]);
        let value = Info_ValueForKey(&info, c"name");
        if Q_stricmp(&value, name) == 0 {
            return Some(info);
        }
    }

    None
}

//
// single player game info
//

/*
===============
UI_GetBestScore

Returns the player's best finish on a given level, 0 if the have not played the level
===============
*/
pub fn UI_GetBestScore(ui: &mut Ui, level: c_int, score: &mut c_int, skill: &mut c_int) {
    let mut arenaKey = [0 as c_char; 16];
    let mut scores = [0 as c_char; MAX_INFO_VALUE as usize];

    if level < 0 || level > (ui.gi.ui_arenaInfos.len() as c_int) {
        return;
    }

    let mut bestScore = 0;
    let mut bestScoreSkill = 0;

    for n in 1..=5 {
        trap_Cvar_VariableStringBuffer(&va!(c"g_spScores%i", n), &mut scores);

        com_sprintf!(&mut arenaKey, c"l%i", level);
        let skillScore = atoi(&Info_ValueForKey(&cstr(&scores), &cstr(&arenaKey)));

        if !(1..=8).contains(&skillScore) {
            continue;
        }

        if bestScore == 0 || skillScore <= bestScore {
            bestScore = skillScore;
            bestScoreSkill = n;
        }
    }

    *score = bestScore;
    *skill = bestScoreSkill;
}

/*
===============
UI_SetBestScore

Set the player's best finish for a level
===============
*/
pub fn UI_SetBestScore(level: c_int, score: c_int) {
    let mut arenaKey = [0 as c_char; 16];
    let mut scores = [0 as c_char; MAX_INFO_VALUE as usize];

    // validate score
    if !(1..=8).contains(&score) {
        return;
    }

    // validate skill
    let skill = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill"));
    if !(1..=5).contains(&skill) {
        return;
    }

    // get scores
    trap_Cvar_VariableStringBuffer(&va!(c"g_spScores%i", skill), &mut scores);

    // see if this is better
    com_sprintf!(&mut arenaKey, c"l%i", level);
    let oldScore = atoi(&Info_ValueForKey(&cstr(&scores), &cstr(&arenaKey)));
    if oldScore != 0 && oldScore <= score {
        return;
    }

    // update scores
    Info_SetValueForKey(&mut scores, &cstr(&arenaKey), &va!(c"%i", score));
    trap_Cvar_Set(&va!(c"g_spScores%i", skill), &cstr(&scores));
}

/*
===============
UI_LogAwardData
===============
*/
pub fn UI_LogAwardData(award: c_int, data: c_int) {
    let mut key = [0 as c_char; 16];
    let mut awardData = [0 as c_char; MAX_INFO_VALUE as usize];

    if data == 0 {
        return;
    }

    if award > AWARD_PERFECT as c_int {
        trap_Print(&va!(c"^1Bad award %i in UI_LogAwardData\n", award));
        return;
    }

    trap_Cvar_VariableStringBuffer(c"g_spAwards", &mut awardData);

    com_sprintf!(&mut key, c"a%i", award);
    let oldValue = atoi(&Info_ValueForKey(&cstr(&awardData), &cstr(&key)));

    Info_SetValueForKey(&mut awardData, &cstr(&key), &va!(c"%i", oldValue.wrapping_add(data)));
    trap_Cvar_Set(c"g_spAwards", &cstr(&awardData));
}

/*
===============
UI_GetAwardLevel
===============
*/
pub fn UI_GetAwardLevel(award: c_int) -> c_int {
    let mut key = [0 as c_char; 16];
    let mut awardData = [0 as c_char; MAX_INFO_VALUE as usize];

    trap_Cvar_VariableStringBuffer(c"g_spAwards", &mut awardData);

    com_sprintf!(&mut key, c"a%i", award);
    atoi(&Info_ValueForKey(&cstr(&awardData), &cstr(&key)))
}

/// The "num" of an arena info
fn arena_num(info: &CStr) -> c_int {
    atoi(&Info_ValueForKey(&info, c"num"))
}

/*
===============
UI_TierCompleted
===============
*/
pub fn UI_TierCompleted(ui: &mut Ui, levelWon: c_int) -> c_int {
    // the C leaves them unset when UI_GetBestScore rejects the level
    let mut score: c_int = 0;
    let mut skill: c_int = 0;

    let tier = levelWon / ARENAS_PER_TIER;
    let mut level = tier.wrapping_mul(ARENAS_PER_TIER);

    if tier == UI_GetNumSPTiers(ui) {
        // (the C reads the info of a missing training arena: NULL)
        if UI_GetSpecialArenaInfo(ui, c"training").map(|a| arena_num(&a)) == Some(levelWon) {
            return 0;
        }
        let final_ = UI_GetSpecialArenaInfo(ui, c"final").map(|a| arena_num(&a));
        if final_.is_none() || final_ == Some(levelWon) {
            return tier.wrapping_add(1);
        }
        return -1;
    }

    for _ in 0..ARENAS_PER_TIER {
        UI_GetBestScore(ui, level, &mut score, &mut skill);
        if score != 1 {
            return -1;
        }
        level = level.wrapping_add(1);
    }
    tier.wrapping_add(1)
}

/*
===============
UI_ShowTierVideo
===============
*/
pub fn UI_ShowTierVideo(tier: c_int) -> qboolean {
    let mut key = [0 as c_char; 16];
    let mut videos = [0 as c_char; MAX_INFO_VALUE as usize];

    if tier <= 0 {
        return qfalse;
    }

    trap_Cvar_VariableStringBuffer(c"g_spVideos", &mut videos);

    com_sprintf!(&mut key, c"tier%i", tier);
    if atoi(&Info_ValueForKey(&cstr(&videos), &cstr(&key))) != 0 {
        return qfalse;
    }

    Info_SetValueForKey(&mut videos, &cstr(&key), &va!(c"%i", 1));
    trap_Cvar_Set(c"g_spVideos", &cstr(&videos));

    qtrue
}

/*
===============
UI_CanShowTierVideo
===============
*/
pub fn UI_CanShowTierVideo(ui: &mut Ui, tier: c_int) -> qboolean {
    let mut key = [0 as c_char; 16];
    let mut videos = [0 as c_char; MAX_INFO_VALUE as usize];

    if tier == 0 {
        return qfalse;
    }

    if ui.uis.demoversion != 0 && tier != 8 {
        return qfalse;
    }

    trap_Cvar_VariableStringBuffer(c"g_spVideos", &mut videos);

    com_sprintf!(&mut key, c"tier%i", tier);
    if atoi(&Info_ValueForKey(&cstr(&videos), &cstr(&key))) != 0 {
        return qtrue;
    }

    qfalse
}

/*
===============
UI_GetCurrentGame

Returns the next level the player has not won
===============
*/
pub fn UI_GetCurrentGame(ui: &mut Ui) -> c_int {
    // the C leaves them unset when UI_GetBestScore rejects the level
    let mut rank: c_int = 0;
    let mut skill: c_int = 0;

    if let Some(level) = UI_GetSpecialArenaInfo(ui, c"training").map(|a| arena_num(&a)) {
        UI_GetBestScore(ui, level, &mut rank, &mut skill);
        if rank == 0 || rank > 1 {
            return level;
        }
    }

    for level in 0..ui.gi.ui_numSinglePlayerArenas {
        UI_GetBestScore(ui, level, &mut rank, &mut skill);
        if rank == 0 || rank > 1 {
            return level;
        }
    }

    match UI_GetSpecialArenaInfo(ui, c"final") {
        None => -1,
        Some(info) => arena_num(&info),
    }
}

/*
===============
UI_NewGame

Clears the scores and sets the difficutly level
===============
*/
pub fn UI_NewGame() {
    trap_Cvar_Set(c"g_spScores1", c"");
    trap_Cvar_Set(c"g_spScores2", c"");
    trap_Cvar_Set(c"g_spScores3", c"");
    trap_Cvar_Set(c"g_spScores4", c"");
    trap_Cvar_Set(c"g_spScores5", c"");
    trap_Cvar_Set(c"g_spAwards", c"");
    trap_Cvar_Set(c"g_spVideos", c"");
}

/*
===============
UI_GetNumArenas
===============
*/
pub fn UI_GetNumArenas(ui: &mut Ui) -> c_int {
    ui.gi.ui_arenaInfos.len() as c_int
}

/*
===============
UI_GetNumSPArenas
===============
*/
pub fn UI_GetNumSPArenas(ui: &mut Ui) -> c_int {
    ui.gi.ui_numSinglePlayerArenas
}

/*
===============
UI_GetNumSPTiers
===============
*/
pub fn UI_GetNumSPTiers(ui: &mut Ui) -> c_int {
    ui.gi.ui_numSinglePlayerArenas / ARENAS_PER_TIER
}

/*
===============
UI_GetNumBots
===============
*/
pub fn UI_GetNumBots(ui: &mut Ui) -> c_int {
    ui.gi.ui_botInfos.len() as c_int
}

/*
===============
UI_SPUnlock_f
===============
*/
pub fn UI_SPUnlock_f(ui: &mut Ui) {
    let mut arenaKey = [0 as c_char; 16];
    let mut scores = [0 as c_char; MAX_INFO_VALUE as usize];

    // get scores for skill 1
    trap_Cvar_VariableStringBuffer(c"g_spScores1", &mut scores);

    // update scores
    for level in 0..ui.gi.ui_numSinglePlayerArenas + ui.gi.ui_numSpecialSinglePlayerArenas {
        com_sprintf!(&mut arenaKey, c"l%i", level);
        Info_SetValueForKey(&mut scores, &cstr(&arenaKey), c"1");
    }
    trap_Cvar_Set(c"g_spScores1", &cstr(&scores));

    // unlock cinematics
    for tier in 1..=8 {
        UI_ShowTierVideo(tier);
    }

    trap_Print(c"All levels unlocked at skill level 1\n");

    UI_SPLevelMenu_ReInit(ui);
}

/*
===============
UI_SPUnlockMedals_f
===============
*/
pub fn UI_SPUnlockMedals_f() {
    let mut key = [0 as c_char; 16];
    let mut awardData = [0 as c_char; MAX_INFO_VALUE as usize];

    trap_Cvar_VariableStringBuffer(c"g_spAwards", &mut awardData);

    for n in 0..6 {
        com_sprintf!(&mut key, c"a%i", n);
        Info_SetValueForKey(&mut awardData, &cstr(&key), c"100");
    }

    trap_Cvar_Set(c"g_spAwards", &cstr(&awardData));

    trap_Print(c"All levels unlocked at 100\n");
}

/*
===============
UI_InitGameinfo
===============
*/
pub fn UI_InitGameinfo(ui: &mut Ui) {
    ui.gi.pool.UI_InitMemory();
    UI_LoadArenas(ui);
    UI_LoadBots(ui);

    if trap_Cvar_VariableValue(c"fs_restrict") != 0.0
        || (ui.gi.ui_numSpecialSinglePlayerArenas == 0 && ui.gi.ui_numSinglePlayerArenas == 4)
    {
        ui.uis.demoversion = qtrue;
    } else {
        ui.uis.demoversion = qfalse;
    }
}
