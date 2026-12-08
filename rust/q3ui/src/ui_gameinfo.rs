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

#[no_mangle]
pub static mut ui_numBots: c_int = 0;
static mut ui_botInfos: [*mut c_char; MAX_BOTS as usize] = [null_mut(); MAX_BOTS as usize];

static mut ui_numArenas: c_int = 0;
static mut ui_arenaInfos: [*mut c_char; MAX_ARENAS as usize] = [null_mut(); MAX_ARENAS as usize];

static mut ui_numSinglePlayerArenas: c_int = 0;
static mut ui_numSpecialSinglePlayerArenas: c_int = 0;

static mut memoryPool: [c_char; POOLSIZE as usize] = [0; POOLSIZE as usize];
static mut allocPoint: c_int = 0;
#[used] // else LLVM shrinks it to a bool (it only holds 0 and 1)
static mut outOfMemory: c_int = 0;

/*
===============
UI_Alloc
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_Alloc(size: c_int) -> *mut c_void {
    if allocPoint.wrapping_add(size) > POOLSIZE {
        outOfMemory = qtrue;
        return null_mut();
    }

    let p = memoryPool.as_mut_ptr().offset(allocPoint as isize);

    allocPoint = allocPoint.wrapping_add(size.wrapping_add(31) & !31);

    p as *mut c_void
}

/*
===============
UI_InitMemory
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_InitMemory() {
    allocPoint = 0;
    outOfMemory = qfalse;
}

/*
===============
UI_ParseInfos
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_ParseInfos(mut buf: *mut c_char, max: c_int, infos: *mut *mut c_char) -> c_int {
    let mut key = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    let mut count = 0;
    loop {
        let mut token = COM_Parse(&mut buf);
        if *token == 0 {
            break;
        }
        if strcmp(token, c!("{")) != 0 {
            Com_Printf(c!("Missing { in info file\n"));
            break;
        }

        if count == max {
            Com_Printf(c!("Max infos exceeded\n"));
            break;
        }

        info[0] = 0;
        loop {
            token = COM_ParseExt(&mut buf, qtrue as _);
            if *token == 0 {
                Com_Printf(c!("Unexpected end of info file\n"));
                break;
            }
            if strcmp(token, c!("}")) == 0 {
                break;
            }
            Q_strncpyz(key.as_mut_ptr(), token, key.len() as c_int);

            token = COM_ParseExt(&mut buf, qfalse as _);
            if *token == 0 {
                strcpy(token, c!("<NULL>"));
            }
            Info_SetValueForKey(info.as_mut_ptr(), key.as_ptr(), token);
        }
        //NOTE: extra space for arena number
        let slot = infos.offset(count as isize);
        *slot = UI_Alloc(
            (strlen(info.as_ptr()) + strlen(c!("\\num\\")) + strlen(va(c!("%d"), MAX_ARENAS)) + 1) as c_int,
        ) as *mut c_char;
        if !(*slot).is_null() {
            strcpy(*slot, info.as_ptr());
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
unsafe fn UI_LoadArenasFromFile(filename: *const c_char) {
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_ARENAS_TEXT as usize];

    let len = trap_FS_FOpenFile(filename, &mut f, FS_READ);
    if f == 0 {
        trap_Print(va(c!("^1file not found: %s\n"), filename));
        return;
    }
    if len >= MAX_ARENAS_TEXT {
        trap_Print(va(c!("^1file too large: %s is %i, max allowed is %i"), filename, len, MAX_ARENAS_TEXT));
        trap_FS_FCloseFile(f);
        return;
    }

    trap_FS_Read(buf.as_mut_ptr() as *mut c_void, len, f);
    *buf.as_mut_ptr().offset(len as isize) = 0;
    trap_FS_FCloseFile(f);

    ui_numArenas += UI_ParseInfos(
        buf.as_mut_ptr(),
        MAX_ARENAS - ui_numArenas,
        ui_arenaInfos.as_mut_ptr().offset(ui_numArenas as isize),
    );
}

/*
===============
UI_LoadArenas
===============
*/
unsafe fn UI_LoadArenas() {
    let mut arenasFile: vmCvar_t = std::mem::zeroed();
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];

    ui_numArenas = 0;

    trap_Cvar_Register(&mut arenasFile, c!("g_arenasFile"), c!(""), CVAR_INIT | CVAR_ROM);
    if arenasFile.string[0] != 0 {
        UI_LoadArenasFromFile(arenasFile.string.as_ptr());
    } else {
        UI_LoadArenasFromFile(c!("scripts/arenas.txt"));
    }

    // get all arenas from .arena files
    let numdirs = trap_FS_GetFileList(c!("scripts"), c!(".arena"), dirlist.as_mut_ptr(), 1024);
    let mut dirptr = dirlist.as_mut_ptr();
    for _ in 0..numdirs {
        let dirlen = strlen(dirptr);
        strcpy(filename.as_mut_ptr(), c!("scripts/"));
        strcat(filename.as_mut_ptr(), dirptr);
        UI_LoadArenasFromFile(filename.as_ptr());
        dirptr = dirptr.add(dirlen + 1);
    }
    trap_Print(va(c!("%i arenas parsed\n"), ui_numArenas));
    if outOfMemory != 0 {
        trap_Print(c!("^3WARNING: not anough memory in pool to load all arenas\n"));
    }

    // set initial numbers
    for n in 0..ui_numArenas {
        Info_SetValueForKey(ui_arenaInfos[n as usize], c!("num"), va(c!("%i"), n));
    }

    // go through and count single players levels
    ui_numSinglePlayerArenas = 0;
    ui_numSpecialSinglePlayerArenas = 0;
    for n in 0..ui_numArenas as usize {
        // determine type
        let type_ = Info_ValueForKey(ui_arenaInfos[n], c!("type"));

        // if no type specified, it will be treated as "ffa"
        if *type_ == 0 {
            continue;
        }

        if !strstr(type_, c!("single")).is_null() {
            // check for special single player arenas (training, final)
            let tag = Info_ValueForKey(ui_arenaInfos[n], c!("special"));
            if *tag != 0 {
                ui_numSpecialSinglePlayerArenas += 1;
                continue;
            }

            ui_numSinglePlayerArenas += 1;
        }
    }

    let n = ui_numSinglePlayerArenas % ARENAS_PER_TIER;
    if n != 0 {
        ui_numSinglePlayerArenas -= n;
        trap_Print(va(c!("%i arenas ignored to make count divisible by %i\n"), n, ARENAS_PER_TIER));
    }

    // go through once more and assign number to the levels
    let mut singlePlayerNum = 0;
    let mut specialNum = singlePlayerNum + ui_numSinglePlayerArenas;
    let mut otherNum = specialNum + ui_numSpecialSinglePlayerArenas;
    for n in 0..ui_numArenas as usize {
        // determine type
        let type_ = Info_ValueForKey(ui_arenaInfos[n], c!("type"));

        // if no type specified, it will be treated as "ffa"
        if *type_ != 0 && !strstr(type_, c!("single")).is_null() {
            // check for special single player arenas (training, final)
            let tag = Info_ValueForKey(ui_arenaInfos[n], c!("special"));
            if *tag != 0 {
                Info_SetValueForKey(ui_arenaInfos[n], c!("num"), va(c!("%i"), specialNum));
                specialNum += 1;
                continue;
            }

            Info_SetValueForKey(ui_arenaInfos[n], c!("num"), va(c!("%i"), singlePlayerNum));
            singlePlayerNum += 1;
            continue;
        }

        Info_SetValueForKey(ui_arenaInfos[n], c!("num"), va(c!("%i"), otherNum));
        otherNum += 1;
    }
}

/*
===============
UI_GetArenaInfoByNumber
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_GetArenaInfoByNumber(num: c_int) -> *const c_char {
    if num < 0 || num >= ui_numArenas {
        trap_Print(va(c!("^1Invalid arena number: %i\n"), num));
        return null();
    }

    for n in 0..ui_numArenas as usize {
        let value = Info_ValueForKey(ui_arenaInfos[n], c!("num"));
        if *value != 0 && atoi(value) == num {
            return ui_arenaInfos[n];
        }
    }

    null()
}

/*
===============
UI_GetArenaInfoByNumber
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_GetArenaInfoByMap(map: *const c_char) -> *const c_char {
    for n in 0..ui_numArenas as usize {
        if Q_stricmp(Info_ValueForKey(ui_arenaInfos[n], c!("map")), map) == 0 {
            return ui_arenaInfos[n];
        }
    }

    null()
}

/*
===============
UI_GetSpecialArenaInfo
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_GetSpecialArenaInfo(tag: *const c_char) -> *const c_char {
    for n in 0..ui_numArenas as usize {
        if Q_stricmp(Info_ValueForKey(ui_arenaInfos[n], c!("special")), tag) == 0 {
            return ui_arenaInfos[n];
        }
    }

    null()
}

/*
===============
UI_LoadBotsFromFile
===============
*/
unsafe fn UI_LoadBotsFromFile(filename: *const c_char) {
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_BOTS_TEXT as usize];

    let len = trap_FS_FOpenFile(filename, &mut f, FS_READ);
    if f == 0 {
        trap_Print(va(c!("^1file not found: %s\n"), filename));
        return;
    }
    if len >= MAX_BOTS_TEXT {
        trap_Print(va(c!("^1file too large: %s is %i, max allowed is %i"), filename, len, MAX_BOTS_TEXT));
        trap_FS_FCloseFile(f);
        return;
    }

    trap_FS_Read(buf.as_mut_ptr() as *mut c_void, len, f);
    *buf.as_mut_ptr().offset(len as isize) = 0;
    trap_FS_FCloseFile(f);

    ui_numBots += UI_ParseInfos(buf.as_mut_ptr(), MAX_BOTS - ui_numBots, ui_botInfos.as_mut_ptr().offset(ui_numBots as isize));
    if outOfMemory != 0 {
        trap_Print(c!("^3WARNING: not anough memory in pool to load all bots\n"));
    }
}

/*
===============
UI_LoadBots
===============
*/
unsafe fn UI_LoadBots() {
    let mut botsFile: vmCvar_t = std::mem::zeroed();
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];

    ui_numBots = 0;

    trap_Cvar_Register(&mut botsFile, c!("g_botsFile"), c!(""), CVAR_INIT | CVAR_ROM);
    if botsFile.string[0] != 0 {
        UI_LoadBotsFromFile(botsFile.string.as_ptr());
    } else {
        UI_LoadBotsFromFile(c!("scripts/bots.txt"));
    }

    // get all bots from .bot files
    let numdirs = trap_FS_GetFileList(c!("scripts"), c!(".bot"), dirlist.as_mut_ptr(), 1024);
    let mut dirptr = dirlist.as_mut_ptr();
    for _ in 0..numdirs {
        let dirlen = strlen(dirptr);
        strcpy(filename.as_mut_ptr(), c!("scripts/"));
        strcat(filename.as_mut_ptr(), dirptr);
        UI_LoadBotsFromFile(filename.as_ptr());
        dirptr = dirptr.add(dirlen + 1);
    }
    trap_Print(va(c!("%i bots parsed\n"), ui_numBots));
}

/*
===============
UI_GetBotInfoByNumber
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_GetBotInfoByNumber(num: c_int) -> *mut c_char {
    if num < 0 || num >= ui_numBots {
        trap_Print(va(c!("^1Invalid bot number: %i\n"), num));
        return null_mut();
    }
    ui_botInfos[num as usize]
}

/*
===============
UI_GetBotInfoByName
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_GetBotInfoByName(name: *const c_char) -> *mut c_char {
    for n in 0..ui_numBots as usize {
        let value = Info_ValueForKey(ui_botInfos[n], c!("name"));
        if Q_stricmp(value, name) == 0 {
            return ui_botInfos[n];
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
#[no_mangle]
pub unsafe extern "C" fn UI_GetBestScore(level: c_int, score: *mut c_int, skill: *mut c_int) {
    let mut arenaKey = [0 as c_char; 16];
    let mut scores = [0 as c_char; MAX_INFO_VALUE as usize];

    if score.is_null() || skill.is_null() {
        return;
    }

    if level < 0 || level > ui_numArenas {
        return;
    }

    let mut bestScore = 0;
    let mut bestScoreSkill = 0;

    for n in 1..=5 {
        trap_Cvar_VariableStringBuffer(va(c!("g_spScores%i"), n), scores.as_mut_ptr(), MAX_INFO_VALUE as c_int);

        Com_sprintf(arenaKey.as_mut_ptr(), arenaKey.len() as c_int, c!("l%i"), level);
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
#[no_mangle]
pub unsafe extern "C" fn UI_SetBestScore(level: c_int, score: c_int) {
    let mut arenaKey = [0 as c_char; 16];
    let mut scores = [0 as c_char; MAX_INFO_VALUE as usize];

    // validate score
    if !(1..=8).contains(&score) {
        return;
    }

    // validate skill
    let skill = c_ftoi(trap_Cvar_VariableValue(c!("g_spSkill")));
    if !(1..=5).contains(&skill) {
        return;
    }

    // get scores
    trap_Cvar_VariableStringBuffer(va(c!("g_spScores%i"), skill), scores.as_mut_ptr(), MAX_INFO_VALUE as c_int);

    // see if this is better
    Com_sprintf(arenaKey.as_mut_ptr(), arenaKey.len() as c_int, c!("l%i"), level);
    let oldScore = atoi(Info_ValueForKey(scores.as_ptr(), arenaKey.as_ptr()));
    if oldScore != 0 && oldScore <= score {
        return;
    }

    // update scores
    Info_SetValueForKey(scores.as_mut_ptr(), arenaKey.as_ptr(), va(c!("%i"), score));
    trap_Cvar_Set(va(c!("g_spScores%i"), skill), scores.as_ptr());
}

/*
===============
UI_LogAwardData
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_LogAwardData(award: c_int, data: c_int) {
    let mut key = [0 as c_char; 16];
    let mut awardData = [0 as c_char; MAX_INFO_VALUE as usize];

    if data == 0 {
        return;
    }

    if award > AWARD_PERFECT as c_int {
        trap_Print(va(c!("^1Bad award %i in UI_LogAwardData\n"), award));
        return;
    }

    trap_Cvar_VariableStringBuffer(c!("g_spAwards"), awardData.as_mut_ptr(), awardData.len() as c_int);

    Com_sprintf(key.as_mut_ptr(), key.len() as c_int, c!("a%i"), award);
    let oldValue = atoi(Info_ValueForKey(awardData.as_ptr(), key.as_ptr()));

    Info_SetValueForKey(awardData.as_mut_ptr(), key.as_ptr(), va(c!("%i"), oldValue.wrapping_add(data)));
    trap_Cvar_Set(c!("g_spAwards"), awardData.as_ptr());
}

/*
===============
UI_GetAwardLevel
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_GetAwardLevel(award: c_int) -> c_int {
    let mut key = [0 as c_char; 16];
    let mut awardData = [0 as c_char; MAX_INFO_VALUE as usize];

    trap_Cvar_VariableStringBuffer(c!("g_spAwards"), awardData.as_mut_ptr(), awardData.len() as c_int);

    Com_sprintf(key.as_mut_ptr(), key.len() as c_int, c!("a%i"), award);
    atoi(Info_ValueForKey(awardData.as_ptr(), key.as_ptr()))
}

/*
===============
UI_TierCompleted
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_TierCompleted(levelWon: c_int) -> c_int {
    // the C leaves them unset when UI_GetBestScore rejects the level
    let mut score: c_int = 0;
    let mut skill: c_int = 0;

    let tier = levelWon / ARENAS_PER_TIER;
    let mut level = tier.wrapping_mul(ARENAS_PER_TIER);

    if tier == UI_GetNumSPTiers() {
        let info = UI_GetSpecialArenaInfo(c!("training"));
        if levelWon == atoi(Info_ValueForKey(info, c!("num"))) {
            return 0;
        }
        let info = UI_GetSpecialArenaInfo(c!("final"));
        if info.is_null() || levelWon == atoi(Info_ValueForKey(info, c!("num"))) {
            return tier.wrapping_add(1);
        }
        return -1;
    }

    for _ in 0..ARENAS_PER_TIER {
        UI_GetBestScore(level, &mut score, &mut skill);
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
#[no_mangle]
pub unsafe extern "C" fn UI_ShowTierVideo(tier: c_int) -> qboolean {
    let mut key = [0 as c_char; 16];
    let mut videos = [0 as c_char; MAX_INFO_VALUE as usize];

    if tier <= 0 {
        return qfalse;
    }

    trap_Cvar_VariableStringBuffer(c!("g_spVideos"), videos.as_mut_ptr(), videos.len() as c_int);

    Com_sprintf(key.as_mut_ptr(), key.len() as c_int, c!("tier%i"), tier);
    if atoi(Info_ValueForKey(videos.as_ptr(), key.as_ptr())) != 0 {
        return qfalse;
    }

    Info_SetValueForKey(videos.as_mut_ptr(), key.as_ptr(), va(c!("%i"), 1));
    trap_Cvar_Set(c!("g_spVideos"), videos.as_ptr());

    qtrue
}

/*
===============
UI_CanShowTierVideo
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_CanShowTierVideo(tier: c_int) -> qboolean {
    let mut key = [0 as c_char; 16];
    let mut videos = [0 as c_char; MAX_INFO_VALUE as usize];

    if tier == 0 {
        return qfalse;
    }

    if uis.demoversion != 0 && tier != 8 {
        return qfalse;
    }

    trap_Cvar_VariableStringBuffer(c!("g_spVideos"), videos.as_mut_ptr(), videos.len() as c_int);

    Com_sprintf(key.as_mut_ptr(), key.len() as c_int, c!("tier%i"), tier);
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
#[no_mangle]
pub unsafe extern "C" fn UI_GetCurrentGame() -> c_int {
    // the C leaves them unset when UI_GetBestScore rejects the level
    let mut rank: c_int = 0;
    let mut skill: c_int = 0;

    let info = UI_GetSpecialArenaInfo(c!("training"));
    if !info.is_null() {
        let level = atoi(Info_ValueForKey(info, c!("num")));
        UI_GetBestScore(level, &mut rank, &mut skill);
        if rank == 0 || rank > 1 {
            return level;
        }
    }

    for level in 0..ui_numSinglePlayerArenas {
        UI_GetBestScore(level, &mut rank, &mut skill);
        if rank == 0 || rank > 1 {
            return level;
        }
    }

    let info = UI_GetSpecialArenaInfo(c!("final"));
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
#[no_mangle]
pub unsafe extern "C" fn UI_NewGame() {
    trap_Cvar_Set(c!("g_spScores1"), c!(""));
    trap_Cvar_Set(c!("g_spScores2"), c!(""));
    trap_Cvar_Set(c!("g_spScores3"), c!(""));
    trap_Cvar_Set(c!("g_spScores4"), c!(""));
    trap_Cvar_Set(c!("g_spScores5"), c!(""));
    trap_Cvar_Set(c!("g_spAwards"), c!(""));
    trap_Cvar_Set(c!("g_spVideos"), c!(""));
}

/*
===============
UI_GetNumArenas
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_GetNumArenas() -> c_int {
    ui_numArenas
}

/*
===============
UI_GetNumSPArenas
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_GetNumSPArenas() -> c_int {
    ui_numSinglePlayerArenas
}

/*
===============
UI_GetNumSPTiers
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_GetNumSPTiers() -> c_int {
    ui_numSinglePlayerArenas / ARENAS_PER_TIER
}

/*
===============
UI_GetNumBots
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_GetNumBots() -> c_int {
    ui_numBots
}

/*
===============
UI_SPUnlock_f
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_SPUnlock_f() {
    let mut arenaKey = [0 as c_char; 16];
    let mut scores = [0 as c_char; MAX_INFO_VALUE as usize];

    // get scores for skill 1
    trap_Cvar_VariableStringBuffer(c!("g_spScores1"), scores.as_mut_ptr(), MAX_INFO_VALUE as c_int);

    // update scores
    for level in 0..ui_numSinglePlayerArenas + ui_numSpecialSinglePlayerArenas {
        Com_sprintf(arenaKey.as_mut_ptr(), arenaKey.len() as c_int, c!("l%i"), level);
        Info_SetValueForKey(scores.as_mut_ptr(), arenaKey.as_ptr(), c!("1"));
    }
    trap_Cvar_Set(c!("g_spScores1"), scores.as_ptr());

    // unlock cinematics
    for tier in 1..=8 {
        UI_ShowTierVideo(tier);
    }

    trap_Print(c!("All levels unlocked at skill level 1\n"));

    UI_SPLevelMenu_ReInit();
}

/*
===============
UI_SPUnlockMedals_f
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_SPUnlockMedals_f() {
    let mut key = [0 as c_char; 16];
    let mut awardData = [0 as c_char; MAX_INFO_VALUE as usize];

    trap_Cvar_VariableStringBuffer(c!("g_spAwards"), awardData.as_mut_ptr(), MAX_INFO_VALUE as c_int);

    for n in 0..6 {
        Com_sprintf(key.as_mut_ptr(), key.len() as c_int, c!("a%i"), n);
        Info_SetValueForKey(awardData.as_mut_ptr(), key.as_ptr(), c!("100"));
    }

    trap_Cvar_Set(c!("g_spAwards"), awardData.as_ptr());

    trap_Print(c!("All levels unlocked at 100\n"));
}

/*
===============
UI_InitGameinfo
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_InitGameinfo() {
    UI_InitMemory();
    UI_LoadArenas();
    UI_LoadBots();

    if trap_Cvar_VariableValue(c!("fs_restrict")) != 0.0
        || (ui_numSpecialSinglePlayerArenas == 0 && ui_numSinglePlayerArenas == 4)
    {
        uis.demoversion = qtrue;
    } else {
        uis.demoversion = qfalse;
    }
}
