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

/// The arena and bot infos (Info strings in the pool)
pub struct GameInfo {
    ui_botInfos: Vec<*mut c_char>,
    ui_arenaInfos: Vec<*mut c_char>,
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
}

/// The infos' memory: POOLSIZE bytes, handed out in 32-byte steps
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
    fn UI_Alloc(&mut self, size: c_int) -> *mut c_char {
        if self.allocPoint.wrapping_add(size) > POOLSIZE {
            self.outOfMemory = qtrue as c_int;
            return null_mut();
        }

        let p = self.memoryPool[self.allocPoint as usize..].as_mut_ptr();

        self.allocPoint = self.allocPoint.wrapping_add(size.wrapping_add(31) & !31);

        p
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

/*
===============
UI_ParseInfos
===============
*/
/// Appends the infos in buf to `infos`, at most `max` of them; the count
unsafe fn UI_ParseInfos(pool: &mut Pool, mut buf: *mut c_char, max: c_int, infos: &mut Vec<*mut c_char>) -> c_int {
    let mut key = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    let mut count = 0;
    loop {
        let mut token = COM_Parse(&mut buf);
        if *token == 0 {
            break;
        }
        if strcmp(token, c!("{")) != 0 {
            com_printf!(c!("Missing { in info file\n"));
            break;
        }

        if count == max {
            com_printf!(c!("Max infos exceeded\n"));
            break;
        }

        info[0] = 0;
        loop {
            token = COM_ParseExt(&mut buf, qtrue);
            if *token == 0 {
                com_printf!(c!("Unexpected end of info file\n"));
                break;
            }
            if strcmp(token, c!("}")) == 0 {
                break;
            }
            Q_strncpyz(key.as_mut_ptr(), token, key.len() as c_int);

            token = COM_ParseExt(&mut buf, qfalse);
            if *token == 0 {
                strcpy(token, c!("<NULL>"));
            }
            Info_SetValueForKey(info.as_mut_ptr(), key.as_ptr(), token);
        }
        //NOTE: extra space for arena number
        let slot = pool.UI_Alloc((strlen(info.as_ptr()) + strlen(c!("\\num\\")) + strlen(va!(c!("%d"), MAX_ARENAS)) + 1) as c_int);
        if !slot.is_null() {
            strcpy(slot, info.as_ptr());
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
unsafe fn UI_LoadArenasFromFile(ui: &mut Ui, filename: *const c_char) {
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_ARENAS_TEXT as usize];

    let len = trap_FS_FOpenFile(cstr_ptr(filename), Some(&mut f), FS_READ);
    if f == 0 {
        trap_Print(cstr_ptr(va!(c!("^1file not found: %s\n"), filename)));
        return;
    }
    if len >= MAX_ARENAS_TEXT {
        trap_Print(cstr_ptr(va!(c!("^1file too large: %s is %i, max allowed is %i"), filename, len, MAX_ARENAS_TEXT)));
        trap_FS_FCloseFile(f);
        return;
    }

    trap_FS_Read(cbytes_mut(&mut buf[..len as usize]), f);
    *buf.as_mut_ptr().offset(len as isize) = 0;
    trap_FS_FCloseFile(f);

    let gi = &mut ui.gi;
    UI_ParseInfos(&mut gi.pool, buf.as_mut_ptr(), MAX_ARENAS - gi.ui_arenaInfos.len() as c_int, &mut gi.ui_arenaInfos);
}

/*
===============
UI_LoadArenas
===============
*/
unsafe fn UI_LoadArenas(ui: &mut Ui) {
    let mut arenasFile: vmCvar_t = std::mem::zeroed();
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];

    ui.gi.ui_arenaInfos.clear();

    trap_Cvar_Register(Some(&mut arenasFile), c"g_arenasFile", c"", CVAR_INIT | CVAR_ROM);
    if arenasFile.string[0] != 0 {
        UI_LoadArenasFromFile(ui, arenasFile.string.as_ptr());
    } else {
        UI_LoadArenasFromFile(ui, c!("scripts/arenas.txt"));
    }

    // get all arenas from .arena files
    let numdirs = trap_FS_GetFileList(c"scripts", c".arena", &mut dirlist[..1024]);
    let mut dirptr = dirlist.as_mut_ptr();
    for _ in 0..numdirs {
        let dirlen = strlen(dirptr);
        strcpy(filename.as_mut_ptr(), c!("scripts/"));
        strcat(filename.as_mut_ptr(), dirptr);
        UI_LoadArenasFromFile(ui, filename.as_ptr());
        dirptr = dirptr.add(dirlen + 1);
    }
    trap_Print(cstr_ptr(va!(c!("%i arenas parsed\n"), (ui.gi.ui_arenaInfos.len() as c_int))));
    if ui.gi.pool.outOfMemory != 0 {
        trap_Print(c"^3WARNING: not anough memory in pool to load all arenas\n");
    }

    // set initial numbers
    for n in 0..ui.gi.ui_arenaInfos.len() as c_int {
        Info_SetValueForKey(ui.gi.ui_arenaInfos[n as usize], c!("num"), va!(c!("%i"), n));
    }

    // go through and count single players levels
    ui.gi.ui_numSinglePlayerArenas = 0;
    ui.gi.ui_numSpecialSinglePlayerArenas = 0;
    for n in 0..ui.gi.ui_arenaInfos.len() {
        // determine type
        let type_ = Info_ValueForKey(ui.gi.ui_arenaInfos[n], c!("type"));

        // if no type specified, it will be treated as "ffa"
        if *type_ == 0 {
            continue;
        }

        if !strstr(type_, c!("single")).is_null() {
            // check for special single player arenas (training, final)
            let tag = Info_ValueForKey(ui.gi.ui_arenaInfos[n], c!("special"));
            if *tag != 0 {
                ui.gi.ui_numSpecialSinglePlayerArenas += 1;
                continue;
            }

            ui.gi.ui_numSinglePlayerArenas += 1;
        }
    }

    let n = ui.gi.ui_numSinglePlayerArenas % ARENAS_PER_TIER;
    if n != 0 {
        ui.gi.ui_numSinglePlayerArenas -= n;
        trap_Print(cstr_ptr(va!(c!("%i arenas ignored to make count divisible by %i\n"), n, ARENAS_PER_TIER)));
    }

    // go through once more and assign number to the levels
    let mut singlePlayerNum = 0;
    let mut specialNum = singlePlayerNum + ui.gi.ui_numSinglePlayerArenas;
    let mut otherNum = specialNum + ui.gi.ui_numSpecialSinglePlayerArenas;
    for n in 0..ui.gi.ui_arenaInfos.len() {
        // determine type
        let type_ = Info_ValueForKey(ui.gi.ui_arenaInfos[n], c!("type"));

        // if no type specified, it will be treated as "ffa"
        if *type_ != 0 && !strstr(type_, c!("single")).is_null() {
            // check for special single player arenas (training, final)
            let tag = Info_ValueForKey(ui.gi.ui_arenaInfos[n], c!("special"));
            if *tag != 0 {
                Info_SetValueForKey(ui.gi.ui_arenaInfos[n], c!("num"), va!(c!("%i"), specialNum));
                specialNum += 1;
                continue;
            }

            Info_SetValueForKey(ui.gi.ui_arenaInfos[n], c!("num"), va!(c!("%i"), singlePlayerNum));
            singlePlayerNum += 1;
            continue;
        }

        Info_SetValueForKey(ui.gi.ui_arenaInfos[n], c!("num"), va!(c!("%i"), otherNum));
        otherNum += 1;
    }
}

/*
===============
UI_GetArenaInfoByNumber
===============
*/
pub unsafe fn UI_GetArenaInfoByNumber(ui: &mut Ui, num: c_int) -> *const c_char {
    if num < 0 || num >= (ui.gi.ui_arenaInfos.len() as c_int) {
        trap_Print(cstr_ptr(va!(c!("^1Invalid arena number: %i\n"), num)));
        return null();
    }

    for n in 0..ui.gi.ui_arenaInfos.len() {
        let value = Info_ValueForKey(ui.gi.ui_arenaInfos[n], c!("num"));
        if *value != 0 && atoi(value) == num {
            return ui.gi.ui_arenaInfos[n];
        }
    }

    null()
}

/*
===============
UI_GetArenaInfoByNumber
===============
*/
pub unsafe fn UI_GetArenaInfoByMap(ui: &mut Ui, map: *const c_char) -> *const c_char {
    for n in 0..ui.gi.ui_arenaInfos.len() {
        if Q_stricmp(Info_ValueForKey(ui.gi.ui_arenaInfos[n], c!("map")), map) == 0 {
            return ui.gi.ui_arenaInfos[n];
        }
    }

    null()
}

/*
===============
UI_GetSpecialArenaInfo
===============
*/
pub unsafe fn UI_GetSpecialArenaInfo(ui: &mut Ui, tag: *const c_char) -> *const c_char {
    for n in 0..ui.gi.ui_arenaInfos.len() {
        if Q_stricmp(Info_ValueForKey(ui.gi.ui_arenaInfos[n], c!("special")), tag) == 0 {
            return ui.gi.ui_arenaInfos[n];
        }
    }

    null()
}

/*
===============
UI_LoadBotsFromFile
===============
*/
unsafe fn UI_LoadBotsFromFile(ui: &mut Ui, filename: *const c_char) {
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_BOTS_TEXT as usize];

    let len = trap_FS_FOpenFile(cstr_ptr(filename), Some(&mut f), FS_READ);
    if f == 0 {
        trap_Print(cstr_ptr(va!(c!("^1file not found: %s\n"), filename)));
        return;
    }
    if len >= MAX_BOTS_TEXT {
        trap_Print(cstr_ptr(va!(c!("^1file too large: %s is %i, max allowed is %i"), filename, len, MAX_BOTS_TEXT)));
        trap_FS_FCloseFile(f);
        return;
    }

    trap_FS_Read(cbytes_mut(&mut buf[..len as usize]), f);
    *buf.as_mut_ptr().offset(len as isize) = 0;
    trap_FS_FCloseFile(f);

    let gi = &mut ui.gi;
    UI_ParseInfos(&mut gi.pool, buf.as_mut_ptr(), MAX_BOTS - gi.ui_botInfos.len() as c_int, &mut gi.ui_botInfos);
    if gi.pool.outOfMemory != 0 {
        trap_Print(c"^3WARNING: not anough memory in pool to load all bots\n");
    }
}

/*
===============
UI_LoadBots
===============
*/
unsafe fn UI_LoadBots(ui: &mut Ui) {
    let mut botsFile: vmCvar_t = std::mem::zeroed();
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];

    ui.gi.ui_botInfos.clear();

    trap_Cvar_Register(Some(&mut botsFile), c"g_botsFile", c"", CVAR_INIT | CVAR_ROM);
    if botsFile.string[0] != 0 {
        UI_LoadBotsFromFile(ui, botsFile.string.as_ptr());
    } else {
        UI_LoadBotsFromFile(ui, c!("scripts/bots.txt"));
    }

    // get all bots from .bot files
    let numdirs = trap_FS_GetFileList(c"scripts", c".bot", &mut dirlist[..1024]);
    let mut dirptr = dirlist.as_mut_ptr();
    for _ in 0..numdirs {
        let dirlen = strlen(dirptr);
        strcpy(filename.as_mut_ptr(), c!("scripts/"));
        strcat(filename.as_mut_ptr(), dirptr);
        UI_LoadBotsFromFile(ui, filename.as_ptr());
        dirptr = dirptr.add(dirlen + 1);
    }
    trap_Print(cstr_ptr(va!(c!("%i bots parsed\n"), (ui.gi.ui_botInfos.len() as c_int))));
}

/*
===============
UI_GetBotInfoByNumber
===============
*/
pub unsafe fn UI_GetBotInfoByNumber(ui: &mut Ui, num: c_int) -> *mut c_char {
    ui.gi.bot_info(num)
}

impl GameInfo {
    /// UI_GetBotInfoByNumber
    pub unsafe fn bot_info(&self, num: c_int) -> *mut c_char {
        if num < 0 || num >= (self.ui_botInfos.len() as c_int) {
            trap_Print(cstr_ptr(va!(c!("^1Invalid bot number: %i\n"), num)));
            return null_mut();
        }
        self.ui_botInfos[num as usize]
    }
}

/*
===============
UI_GetBotInfoByName
===============
*/
pub unsafe fn UI_GetBotInfoByName(ui: &mut Ui, name: *const c_char) -> *mut c_char {
    for n in 0..ui.gi.ui_botInfos.len() {
        let value = Info_ValueForKey(ui.gi.ui_botInfos[n], c!("name"));
        if Q_stricmp(value, name) == 0 {
            return ui.gi.ui_botInfos[n];
        }
    }

    null_mut()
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
pub unsafe fn UI_GetBestScore(ui: &mut Ui, level: c_int, score: *mut c_int, skill: *mut c_int) {
    let mut arenaKey = [0 as c_char; 16];
    let mut scores = [0 as c_char; MAX_INFO_VALUE as usize];

    if score.is_null() || skill.is_null() {
        return;
    }

    if level < 0 || level > (ui.gi.ui_arenaInfos.len() as c_int) {
        return;
    }

    let mut bestScore = 0;
    let mut bestScoreSkill = 0;

    for n in 1..=5 {
        trap_Cvar_VariableStringBuffer(cstr_ptr(va!(c!("g_spScores%i"), n)), &mut scores[..MAX_INFO_VALUE as usize]);

        com_sprintf!(arenaKey.as_mut_ptr(), arenaKey.len() as c_int, c!("l%i"), level);
        let skillScore = atoi(Info_ValueForKey(scores.as_ptr(), arenaKey.as_ptr()));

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
pub unsafe fn UI_SetBestScore(level: c_int, score: c_int) {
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
    trap_Cvar_VariableStringBuffer(cstr_ptr(va!(c!("g_spScores%i"), skill)), &mut scores[..MAX_INFO_VALUE as usize]);

    // see if this is better
    com_sprintf!(arenaKey.as_mut_ptr(), arenaKey.len() as c_int, c!("l%i"), level);
    let oldScore = atoi(Info_ValueForKey(scores.as_ptr(), arenaKey.as_ptr()));
    if oldScore != 0 && oldScore <= score {
        return;
    }

    // update scores
    Info_SetValueForKey(scores.as_mut_ptr(), arenaKey.as_ptr(), va!(c!("%i"), score));
    trap_Cvar_Set(cstr_ptr(va!(c!("g_spScores%i"), skill)), cstr(&scores));
}

/*
===============
UI_LogAwardData
===============
*/
pub unsafe fn UI_LogAwardData(award: c_int, data: c_int) {
    let mut key = [0 as c_char; 16];
    let mut awardData = [0 as c_char; MAX_INFO_VALUE as usize];

    if data == 0 {
        return;
    }

    if award > AWARD_PERFECT as c_int {
        trap_Print(cstr_ptr(va!(c!("^1Bad award %i in UI_LogAwardData\n"), award)));
        return;
    }

    trap_Cvar_VariableStringBuffer(c"g_spAwards", &mut awardData);

    com_sprintf!(key.as_mut_ptr(), key.len() as c_int, c!("a%i"), award);
    let oldValue = atoi(Info_ValueForKey(awardData.as_ptr(), key.as_ptr()));

    Info_SetValueForKey(awardData.as_mut_ptr(), key.as_ptr(), va!(c!("%i"), oldValue.wrapping_add(data)));
    trap_Cvar_Set(c"g_spAwards", cstr(&awardData));
}

/*
===============
UI_GetAwardLevel
===============
*/
pub unsafe fn UI_GetAwardLevel(award: c_int) -> c_int {
    let mut key = [0 as c_char; 16];
    let mut awardData = [0 as c_char; MAX_INFO_VALUE as usize];

    trap_Cvar_VariableStringBuffer(c"g_spAwards", &mut awardData);

    com_sprintf!(key.as_mut_ptr(), key.len() as c_int, c!("a%i"), award);
    atoi(Info_ValueForKey(awardData.as_ptr(), key.as_ptr()))
}

/*
===============
UI_TierCompleted
===============
*/
pub unsafe fn UI_TierCompleted(ui: &mut Ui, levelWon: c_int) -> c_int {
    // the C leaves them unset when UI_GetBestScore rejects the level
    let mut score: c_int = 0;
    let mut skill: c_int = 0;

    let tier = levelWon / ARENAS_PER_TIER;
    let mut level = tier.wrapping_mul(ARENAS_PER_TIER);

    if tier == UI_GetNumSPTiers(ui) {
        let info = UI_GetSpecialArenaInfo(ui, c!("training"));
        if levelWon == atoi(Info_ValueForKey(info, c!("num"))) {
            return 0;
        }
        let info = UI_GetSpecialArenaInfo(ui, c!("final"));
        if info.is_null() || levelWon == atoi(Info_ValueForKey(info, c!("num"))) {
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
pub unsafe fn UI_ShowTierVideo(tier: c_int) -> qboolean {
    let mut key = [0 as c_char; 16];
    let mut videos = [0 as c_char; MAX_INFO_VALUE as usize];

    if tier <= 0 {
        return qfalse;
    }

    trap_Cvar_VariableStringBuffer(c"g_spVideos", &mut videos);

    com_sprintf!(key.as_mut_ptr(), key.len() as c_int, c!("tier%i"), tier);
    if atoi(Info_ValueForKey(videos.as_ptr(), key.as_ptr())) != 0 {
        return qfalse;
    }

    Info_SetValueForKey(videos.as_mut_ptr(), key.as_ptr(), va!(c!("%i"), 1));
    trap_Cvar_Set(c"g_spVideos", cstr(&videos));

    qtrue
}

/*
===============
UI_CanShowTierVideo
===============
*/
pub unsafe fn UI_CanShowTierVideo(ui: &mut Ui, tier: c_int) -> qboolean {
    let mut key = [0 as c_char; 16];
    let mut videos = [0 as c_char; MAX_INFO_VALUE as usize];

    if tier == 0 {
        return qfalse;
    }

    if ui.uis.demoversion != 0 && tier != 8 {
        return qfalse;
    }

    trap_Cvar_VariableStringBuffer(c"g_spVideos", &mut videos);

    com_sprintf!(key.as_mut_ptr(), key.len() as c_int, c!("tier%i"), tier);
    if atoi(Info_ValueForKey(videos.as_ptr(), key.as_ptr())) != 0 {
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
pub unsafe fn UI_GetCurrentGame(ui: &mut Ui) -> c_int {
    // the C leaves them unset when UI_GetBestScore rejects the level
    let mut rank: c_int = 0;
    let mut skill: c_int = 0;

    let info = UI_GetSpecialArenaInfo(ui, c!("training"));
    if !info.is_null() {
        let level = atoi(Info_ValueForKey(info, c!("num")));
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

    let info = UI_GetSpecialArenaInfo(ui, c!("final"));
    if info.is_null() {
        return -1;
    }
    atoi(Info_ValueForKey(info, c!("num")))
}

/*
===============
UI_NewGame

Clears the scores and sets the difficutly level
===============
*/
pub unsafe fn UI_NewGame() {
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
pub unsafe fn UI_GetNumArenas(ui: &mut Ui) -> c_int {
    ui.gi.ui_arenaInfos.len() as c_int
}

/*
===============
UI_GetNumSPArenas
===============
*/
pub unsafe fn UI_GetNumSPArenas(ui: &mut Ui) -> c_int {
    ui.gi.ui_numSinglePlayerArenas
}

/*
===============
UI_GetNumSPTiers
===============
*/
pub unsafe fn UI_GetNumSPTiers(ui: &mut Ui) -> c_int {
    ui.gi.ui_numSinglePlayerArenas / ARENAS_PER_TIER
}

/*
===============
UI_GetNumBots
===============
*/
pub unsafe fn UI_GetNumBots(ui: &mut Ui) -> c_int {
    ui.gi.ui_botInfos.len() as c_int
}

/*
===============
UI_SPUnlock_f
===============
*/
pub unsafe fn UI_SPUnlock_f(ui: &mut Ui) {
    let mut arenaKey = [0 as c_char; 16];
    let mut scores = [0 as c_char; MAX_INFO_VALUE as usize];

    // get scores for skill 1
    trap_Cvar_VariableStringBuffer(c"g_spScores1", &mut scores[..MAX_INFO_VALUE as usize]);

    // update scores
    for level in 0..ui.gi.ui_numSinglePlayerArenas + ui.gi.ui_numSpecialSinglePlayerArenas {
        com_sprintf!(arenaKey.as_mut_ptr(), arenaKey.len() as c_int, c!("l%i"), level);
        Info_SetValueForKey(scores.as_mut_ptr(), arenaKey.as_ptr(), c!("1"));
    }
    trap_Cvar_Set(c"g_spScores1", cstr(&scores));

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
pub unsafe fn UI_SPUnlockMedals_f() {
    let mut key = [0 as c_char; 16];
    let mut awardData = [0 as c_char; MAX_INFO_VALUE as usize];

    trap_Cvar_VariableStringBuffer(c"g_spAwards", &mut awardData[..MAX_INFO_VALUE as usize]);

    for n in 0..6 {
        com_sprintf!(key.as_mut_ptr(), key.len() as c_int, c!("a%i"), n);
        Info_SetValueForKey(awardData.as_mut_ptr(), key.as_ptr(), c!("100"));
    }

    trap_Cvar_Set(c"g_spAwards", cstr(&awardData));

    trap_Print(c"All levels unlocked at 100\n");
}

/*
===============
UI_InitGameinfo
===============
*/
pub unsafe fn UI_InitGameinfo(ui: &mut Ui) {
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
