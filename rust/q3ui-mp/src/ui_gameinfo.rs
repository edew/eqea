//! ui_gameinfo.c (missionpack): arena and bot info: the arena scripts
//! (scripts/arenas.txt and *.arena) read into uiInfo.mapList, and the bot
//! scripts (scripts/bots.txt and *.bot), parsed into info strings.
//!
//! Found in the C:
//! - UI_LoadArenas and UI_LoadBots build "scripts/" + a name of the
//!   engine's file list in a 128-byte buffer with strcat: a name of 120
//!   bytes or more overruns it. Here the name is cut at the buffer
//!   (Q_strcat).
//! - They walk the file list `numdirs` names on without looking at the end
//!   of its 1024-byte buffer: here the walk stops there.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

//
// arena and bot info
//

#[no_mangle]
pub static mut ui_numBots: c_int = 0;
static mut ui_botInfos: [*mut c_char; MAX_BOTS as usize] = [null_mut(); MAX_BOTS as usize];

static mut ui_numArenas: c_int = 0;
static mut ui_arenaInfos: [*mut c_char; MAX_ARENAS as usize] = [null_mut(); MAX_ARENAS as usize];

// ui_numSinglePlayerArenas, ui_numSpecialSinglePlayerArenas: #ifndef MISSIONPACK

/*
===============
UI_ParseInfos
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_ParseInfos(mut buf: *mut c_char, max: c_int, infos: *mut *mut c_char) -> c_int {
    let mut token: *mut c_char;
    let mut count: c_int;
    let mut key = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    count = 0;

    loop {
        token = COM_Parse(&mut buf);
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
            token = COM_ParseExt(&mut buf, qtrue);
            if *token == 0 {
                Com_Printf(c!("Unexpected end of info file\n"));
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
        *infos.offset(count as isize) = UI_Alloc(
            (strlen(info.as_ptr()) + strlen(c!("\\num\\")) + strlen(va(c!("%d"), MAX_ARENAS)) + 1) as c_int,
        ) as *mut c_char;
        if !(*infos.offset(count as isize)).is_null() {
            strcpy(*infos.offset(count as isize), info.as_ptr());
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
    let len: c_int;
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_ARENAS_TEXT as usize];

    len = trap_FS_FOpenFile(filename, &mut f, FS_READ);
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
#[no_mangle]
pub unsafe extern "C" fn UI_LoadArenas() {
    let numdirs: c_int;
    let mut arenasFile: vmCvar_t = std::mem::zeroed();
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];
    let mut dirptr: *mut c_char;
    let mut i: c_int;
    let mut n: c_int;
    let mut dirlen: c_int;
    let mut type_: *mut c_char;

    ui_numArenas = 0;
    uiInfo.mapCount = 0;

    trap_Cvar_Register(&mut arenasFile, c!("g_arenasFile"), c!(""), CVAR_INIT | CVAR_ROM);
    if arenasFile.string[0] != 0 {
        UI_LoadArenasFromFile(arenasFile.string.as_ptr());
    } else {
        UI_LoadArenasFromFile(c!("scripts/arenas.txt"));
    }

    // get all arenas from .arena files
    numdirs = trap_FS_GetFileList(c!("scripts"), c!(".arena"), dirlist.as_mut_ptr(), 1024);
    dirptr = dirlist.as_mut_ptr();
    i = 0;
    while i < numdirs {
        // the C walks on past the list's end (see the module doc)
        if dirptr >= dirlist.as_mut_ptr().add(dirlist.len()) {
            break;
        }
        dirlen = strlen(dirptr) as c_int;
        strcpy(filename.as_mut_ptr(), c!("scripts/"));
        // strcat in the C (see the module doc)
        Q_strcat(filename.as_mut_ptr(), filename.len() as c_int, dirptr);
        UI_LoadArenasFromFile(filename.as_ptr());
        i += 1;
        dirptr = dirptr.offset(dirlen as isize + 1);
    }
    trap_Print(va(c!("%i arenas parsed\n"), ui_numArenas));
    if UI_OutOfMemory() != 0 {
        trap_Print(c!("^3WARNING: not anough memory in pool to load all arenas\n"));
    }

    n = 0;
    while n < ui_numArenas {
        // determine type
        let m = &mut uiInfo.mapList[uiInfo.mapCount as usize];

        m.cinematic = -1;
        m.mapLoadName = String_Alloc(Info_ValueForKey(ui_arenaInfos[n as usize], c!("map")));
        m.mapName = String_Alloc(Info_ValueForKey(ui_arenaInfos[n as usize], c!("longname")));
        m.levelShot = -1;
        m.imageName = String_Alloc(va(c!("levelshots/%s"), m.mapLoadName));
        m.typeBits = 0;

        type_ = Info_ValueForKey(ui_arenaInfos[n as usize], c!("type"));
        // if no type specified, it will be treated as "ffa"
        if *type_ != 0 {
            if !strstr(type_, c!("ffa")).is_null() {
                m.typeBits |= 1 << GT_FFA;
            }
            if !strstr(type_, c!("tourney")).is_null() {
                m.typeBits |= 1 << GT_TOURNAMENT;
            }
            if !strstr(type_, c!("ctf")).is_null() {
                m.typeBits |= 1 << GT_CTF;
            }
            if !strstr(type_, c!("oneflag")).is_null() {
                m.typeBits |= 1 << GT_1FCTF;
            }
            if !strstr(type_, c!("overload")).is_null() {
                m.typeBits |= 1 << GT_OBELISK;
            }
            if !strstr(type_, c!("harvester")).is_null() {
                m.typeBits |= 1 << GT_HARVESTER;
            }
        } else {
            m.typeBits |= 1 << GT_FFA;
        }

        uiInfo.mapCount += 1;
        if uiInfo.mapCount >= MAX_MAPS {
            break;
        }
        n += 1;
    }
}

/*
===============
UI_LoadBotsFromFile
===============
*/
unsafe fn UI_LoadBotsFromFile(filename: *const c_char) {
    let len: c_int;
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_BOTS_TEXT as usize];

    len = trap_FS_FOpenFile(filename, &mut f, FS_READ);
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

    COM_Compress(buf.as_mut_ptr());

    ui_numBots += UI_ParseInfos(
        buf.as_mut_ptr(),
        MAX_BOTS - ui_numBots,
        ui_botInfos.as_mut_ptr().offset(ui_numBots as isize),
    );
}

/*
===============
UI_LoadBots
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_LoadBots() {
    let mut botsFile: vmCvar_t = std::mem::zeroed();
    let numdirs: c_int;
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];
    let mut dirptr: *mut c_char;
    let mut i: c_int;
    let mut dirlen: c_int;

    ui_numBots = 0;

    trap_Cvar_Register(&mut botsFile, c!("g_botsFile"), c!(""), CVAR_INIT | CVAR_ROM);
    if botsFile.string[0] != 0 {
        UI_LoadBotsFromFile(botsFile.string.as_ptr());
    } else {
        UI_LoadBotsFromFile(c!("scripts/bots.txt"));
    }

    // get all bots from .bot files
    numdirs = trap_FS_GetFileList(c!("scripts"), c!(".bot"), dirlist.as_mut_ptr(), 1024);
    dirptr = dirlist.as_mut_ptr();
    i = 0;
    while i < numdirs {
        // the C walks on past the list's end (see the module doc)
        if dirptr >= dirlist.as_mut_ptr().add(dirlist.len()) {
            break;
        }
        dirlen = strlen(dirptr) as c_int;
        strcpy(filename.as_mut_ptr(), c!("scripts/"));
        // strcat in the C (see the module doc)
        Q_strcat(filename.as_mut_ptr(), filename.len() as c_int, dirptr);
        UI_LoadBotsFromFile(filename.as_ptr());
        i += 1;
        dirptr = dirptr.offset(dirlen as isize + 1);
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
    let mut n: c_int;
    let mut value: *mut c_char;

    n = 0;
    while n < ui_numBots {
        value = Info_ValueForKey(ui_botInfos[n as usize], c!("name"));
        if Q_stricmp(value, name) == 0 {
            return ui_botInfos[n as usize];
        }
        n += 1;
    }

    null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn UI_GetNumBots() -> c_int {
    ui_numBots
}

#[no_mangle]
pub unsafe extern "C" fn UI_GetBotNameByNumber(num: c_int) -> *mut c_char {
    let info: *mut c_char = UI_GetBotInfoByNumber(num);
    if !info.is_null() {
        return Info_ValueForKey(info, c!("name"));
    }
    c!("Sarge") as *mut c_char
}
