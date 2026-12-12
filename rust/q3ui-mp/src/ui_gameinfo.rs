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

// ui_numSinglePlayerArenas, ui_numSpecialSinglePlayerArenas: #ifndef MISSIONPACK

/// The offset of the first `pat` in `s`
fn has(s: &CStr, pat: &[u8]) -> bool {
    s.to_bytes().windows(pat.len()).any(|w| w == pat)
}

/*
===============
UI_ParseInfos
===============
*/
/// Parses the infos in `buf` into `infos`, up to `max`; the count it
/// adds.
pub fn UI_ParseInfos(ui: &mut UiState, buf: &[c_char], max: c_int, infos: &mut Vec<CString>) -> c_int {
    let mut count: c_int;
    let mut key = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let mut buf = Some(buf);

    count = 0;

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
        if UI_Alloc(ui, (len + c"\\num\\".to_bytes().len() + va!(c"%d", MAX_ARENAS).as_bytes().len() + 1) as c_int) {
            infos.push(cstr(&info).to_owned());
            count += 1;
        }
    }
    count
}

/// The file `filename`'s contents as a text buffer (NUL-terminated), or
/// None after the C's message
fn UI_ReadInfoFile(filename: &CStr, max: c_int, buf: &mut [c_char]) -> bool {
    let mut f: fileHandle_t = 0;

    let len = trap_FS_FOpenFile(filename, Some(&mut f), FS_READ);
    if f == 0 {
        trap_Print(&va!(c"^1file not found: %s\n", filename));
        return false;
    }
    if len >= max {
        trap_Print(&va!(c"^1file too large: %s is %i, max allowed is %i", filename, len, max));
        trap_FS_FCloseFile(f);
        return false;
    }

    with_bytes_mut(&mut buf[..len as usize], |b| trap_FS_Read(b, f));
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);
    true
}

/*
===============
UI_LoadArenasFromFile
===============
*/
fn UI_LoadArenasFromFile(ui: &mut UiState, filename: &CStr) {
    let mut buf = [0 as c_char; MAX_ARENAS_TEXT as usize];

    if !UI_ReadInfoFile(filename, MAX_ARENAS_TEXT, &mut buf) {
        return;
    }

    let mut infos = std::mem::take(&mut ui.ui_arenaInfos);
    UI_ParseInfos(ui, &cstr_chars(&buf), MAX_ARENAS - infos.len() as c_int, &mut infos);
    ui.ui_arenaInfos = infos;
}

/// The characters of the string in a buffer (without the terminator)
fn cstr_chars(buf: &[c_char]) -> Vec<c_char> {
    chars(&cstr(buf))
}

/*
===============
UI_LoadArenas
===============
*/
pub fn UI_LoadArenas(ui: &mut UiState) {
    let numdirs: c_int;
    let mut arenasFile: vmCvar_t = q3zero::zeroed();
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];
    let mut dirptr: usize;
    let mut i: c_int;
    let mut n: usize;
    let mut dirlen: usize;

    ui.ui_arenaInfos.clear();
    ui.uiInfo.mapCount = 0;

    trap_Cvar_Register(Some(&mut arenasFile), c"g_arenasFile", c"", CVAR_INIT | CVAR_ROM);
    if arenasFile.string[0] != 0 {
        UI_LoadArenasFromFile(ui, &cstr(&arenasFile.string));
    } else {
        UI_LoadArenasFromFile(ui, c"scripts/arenas.txt");
    }

    // get all arenas from .arena files
    numdirs = trap_FS_GetFileList(c"scripts", c".arena", &mut dirlist[..1024]);
    dirptr = 0;
    i = 0;
    while i < numdirs {
        // the C walks on past the list's end (see the module doc)
        if dirptr >= dirlist.len() {
            break;
        }
        dirlen = strlen_c(&dirlist[dirptr..]);
        Q_strncpyz(&mut filename, c"scripts/");
        // strcat in the C (see the module doc)
        Q_strcat(&mut filename, &cstr(&dirlist[dirptr..]));
        UI_LoadArenasFromFile(ui, &cstr(&filename));
        i += 1;
        dirptr += dirlen + 1;
    }
    trap_Print(&va!(c"%i arenas parsed\n", ui.ui_arenaInfos.len() as c_int));
    if UI_OutOfMemory(ui) != 0 {
        trap_Print(c"^3WARNING: not anough memory in pool to load all arenas\n");
    }

    n = 0;
    while n < ui.ui_arenaInfos.len() {
        // determine type
        let arena = ui.ui_arenaInfos[n].clone();
        let mapLoadName = String_Alloc(ui, Some(&Info_ValueForKey(&arena, c"map")));
        let mapName = String_Alloc(ui, Some(&Info_ValueForKey(&arena, c"longname")));
        let shot = va!(c"levelshots/%s", ui.pn(mapLoadName));
        let imageName = String_Alloc(ui, Some(&shot));
        let m = &mut ui.uiInfo.mapList[ui.uiInfo.mapCount as usize];

        m.cinematic = -1;
        m.mapLoadName = mapLoadName;
        m.mapName = mapName;
        m.levelShot = -1;
        m.imageName = imageName;
        m.typeBits = 0;

        let type_ = Info_ValueForKey(&arena, c"type");
        // if no type specified, it will be treated as "ffa"
        if !type_.as_bytes().is_empty() {
            if has(&type_, b"ffa") {
                m.typeBits |= 1 << GT_FFA;
            }
            if has(&type_, b"tourney") {
                m.typeBits |= 1 << GT_TOURNAMENT;
            }
            if has(&type_, b"ctf") {
                m.typeBits |= 1 << GT_CTF;
            }
            if has(&type_, b"oneflag") {
                m.typeBits |= 1 << GT_1FCTF;
            }
            if has(&type_, b"overload") {
                m.typeBits |= 1 << GT_OBELISK;
            }
            if has(&type_, b"harvester") {
                m.typeBits |= 1 << GT_HARVESTER;
            }
        } else {
            m.typeBits |= 1 << GT_FFA;
        }

        ui.uiInfo.mapCount += 1;
        if ui.uiInfo.mapCount >= MAX_MAPS {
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
fn UI_LoadBotsFromFile(ui: &mut UiState, filename: &CStr) {
    let mut buf = [0 as c_char; MAX_BOTS_TEXT as usize];

    if !UI_ReadInfoFile(filename, MAX_BOTS_TEXT, &mut buf) {
        return;
    }

    COM_Compress(&mut buf);

    let mut infos = std::mem::take(&mut ui.ui_botInfos);
    UI_ParseInfos(ui, &cstr_chars(&buf), MAX_BOTS - infos.len() as c_int, &mut infos);
    ui.ui_botInfos = infos;
}

/*
===============
UI_LoadBots
===============
*/
pub fn UI_LoadBots(ui: &mut UiState) {
    let mut botsFile: vmCvar_t = q3zero::zeroed();
    let numdirs: c_int;
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];
    let mut dirptr: usize;
    let mut i: c_int;
    let mut dirlen: usize;

    ui.ui_botInfos.clear();

    trap_Cvar_Register(Some(&mut botsFile), c"g_botsFile", c"", CVAR_INIT | CVAR_ROM);
    if botsFile.string[0] != 0 {
        UI_LoadBotsFromFile(ui, &cstr(&botsFile.string));
    } else {
        UI_LoadBotsFromFile(ui, c"scripts/bots.txt");
    }

    // get all bots from .bot files
    numdirs = trap_FS_GetFileList(c"scripts", c".bot", &mut dirlist[..1024]);
    dirptr = 0;
    i = 0;
    while i < numdirs {
        // the C walks on past the list's end (see the module doc)
        if dirptr >= dirlist.len() {
            break;
        }
        dirlen = strlen_c(&dirlist[dirptr..]);
        Q_strncpyz(&mut filename, c"scripts/");
        // strcat in the C (see the module doc)
        Q_strcat(&mut filename, &cstr(&dirlist[dirptr..]));
        UI_LoadBotsFromFile(ui, &cstr(&filename));
        i += 1;
        dirptr += dirlen + 1;
    }
    trap_Print(&va!(c"%i bots parsed\n", ui.ui_botInfos.len() as c_int));
}

/*
===============
UI_GetBotInfoByNumber
===============
*/
pub fn UI_GetBotInfoByNumber(ui: &UiState, num: c_int) -> Option<&CStr> {
    if num < 0 || num >= ui.ui_botInfos.len() as c_int {
        trap_Print(&va!(c"^1Invalid bot number: %i\n", num));
        return None;
    }
    Some(&ui.ui_botInfos[num as usize])
}

pub fn UI_GetNumBots(ui: &UiState) -> c_int {
    ui.ui_botInfos.len() as c_int
}

pub fn UI_GetBotNameByNumber(ui: &UiState, num: c_int) -> CString {
    if let Some(info) = UI_GetBotInfoByNumber(ui, num) {
        return Info_ValueForKey(info, c"name");
    }
    c"Sarge".to_owned()
}
