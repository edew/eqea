//! files.c: the search path of directories and pk3 files, file handles for
//! the engine and the virtual machines, and the pure-server checksums.
//!
//! Ported as written, quirks included: a streamed handle seeks twice (the
//! stream seek calls FS_Seek, then FS_Seek seeks again), FS_SV_FOpenFileRead
//! can leave a cd-path FILE in handle 0, and every match on a dir that is
//! not .cfg, .menu, .game, a demo or .dat draws a "random" fake checksum:
//! q_shared.h's random(), a float from 0 to 1, so the checksum is 0 but
//! once in 32768 draws, when it is 1.
//!
//! Where the C reads or writes outside an object, the port stops at the
//! bound instead:
//! - An extension test on a name shorter than the extension (the C compares
//!   from before the start of the string) does not match.
//! - FS_ListFilteredFiles with an empty path does not look at path[-1],
//!   and counts a long path's depth without copying it into a 256-byte
//!   buffer.
//! - FS_ComparePaks skips a referenced pak with no name (the C passes the
//!   NULL to FS_idPak).
//! - A pk3 entry name of 256 characters or more is cut to 256 (the C's
//!   buffer gets no terminator and strlen runs past it).
//! - Entries after one the central directory cannot read are left out of
//!   listings (the C dereferences their NULL names).
//! - FS_Read and FS_Write of a negative length read and write nothing (the
//!   C passes it to fread/fwrite/unzReadCurrentFile as a huge size).
//! - FS_Seek on a zip file reads at most 64 KB to skip an offset that is
//!   negative as an int (the C's skip buffer is 64 KB).
//! - A handle outside 0..64 is an ERR_DROP (the C indexes past fsh); 64
//!   itself passes FS_FileForHandle's check as in the C and is empty.
//! - FS_ReferencedPakPureChecksums' "@ " has room past a full string.
//! - A unique open of a pk3 entry copies the pak's unz_s, which in the C
//!   includes the shared handle's open-file state; opening the copy then
//!   frees that state while the shared handle still points to it, and the
//!   next read or close on the shared handle uses freed memory. Here the
//!   copy starts with no open file, so the shared handle's state survives.
//!
//! This file is part of Quake III Arena source code, GPL version 2 or later.

#![allow(non_snake_case, non_upper_case_globals, static_mut_refs)]

use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::ptr::{addr_of_mut, null_mut};

use crate::c;
use crate::engine::*;
use crate::sys::{cvar_t, unz_file_info, unz_global_info, unz_s};
use crate::unzip::*;

type FileHandle = c_int;
type File = c_void;

const MAX_OSPATH: usize = 4096; // PATH_MAX
const MAX_ZPATH: usize = 256;
const MAX_SEARCH_PATHS: usize = 4096;
const MAX_FILEHASH_SIZE: c_int = 1024;
const MAX_FILE_HANDLES: usize = 64;
const MAX_FOUND_FILES: usize = 0x1000;
const MAX_PAKFILES: usize = 1024;
const MAX_STRING_TOKENS: usize = 1024;
const BIG_INFO_STRING: usize = 8192;
const NUM_ID_PAKS: c_int = 9;
const PROTOCOL_VERSION: c_int = 68;
const PATH_SEP: c_char = b'/' as c_char;

const FS_GENERAL_REF: c_int = 0x01;
const FS_UI_REF: c_int = 0x02;
const FS_CGAME_REF: c_int = 0x04;
const FS_QAGAME_REF: c_int = 0x08;

const FS_READ: c_int = 0;
const FS_WRITE: c_int = 1;
const FS_APPEND: c_int = 2;
const FS_APPEND_SYNC: c_int = 3;

const FS_SEEK_CUR: c_int = 0;
const FS_SEEK_END: c_int = 1;
const FS_SEEK_SET: c_int = 2;

const SEEK_SET: c_int = 0;
const SEEK_CUR: c_int = 1;
const SEEK_END: c_int = 2;
const _IONBF: c_int = 2;

const CVAR_SYSTEMINFO: c_int = 8;
const CVAR_INIT: c_int = 16;

const BASEGAME: *const c_char = c!("baseq3");
const DEMOGAME: *const c_char = c!("demota");
const DEMO_PAK_CHECKSUM: c_uint = 437558517;

extern "C" {
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut File;
    fn fclose(f: *mut File) -> c_int;
    fn fread(buf: *mut c_void, size: usize, n: usize, f: *mut File) -> usize;
    fn fwrite(buf: *const c_void, size: usize, n: usize, f: *mut File) -> usize;
    fn fseek(f: *mut File, off: c_long, whence: c_int) -> c_int;
    fn ftell(f: *mut File) -> c_long;
    fn fflush(f: *mut File) -> c_int;
    fn setvbuf(f: *mut File, buf: *mut c_char, mode: c_int, size: usize) -> c_int;
    fn remove(path: *const c_char) -> c_int;
    fn rename(from: *const c_char, to: *const c_char) -> c_int;
    fn malloc(size: usize) -> *mut c_void;
    fn free(p: *mut c_void);
    fn strstr(s: *const c_char, sub: *const c_char) -> *mut c_char;
    fn strcpy(d: *mut c_char, s: *const c_char) -> *mut c_char;
    fn rand() -> c_int;
    fn qsort(base: *mut c_void, n: usize, size: usize, cmp: unsafe extern "C" fn(*const c_void, *const c_void) -> c_int);

    fn Q_stricmpn(s1: *const c_char, s2: *const c_char, n: c_int) -> c_int;
    fn Q_strcat(dest: *mut c_char, size: c_int, src: *const c_char);
    fn Q_strlwr(s: *mut c_char) -> *mut c_char;
    fn Com_FilterPath(filter: *mut c_char, name: *mut c_char, casesensitive: c_int) -> c_int;
    fn Com_BlockChecksum(buffer: *const c_void, length: c_int) -> c_uint;
    fn Com_BlockChecksumKey(buffer: *mut c_void, length: c_int, key: c_int) -> c_uint;
    fn Com_SafeMode() -> c_int;
    fn Com_StartupVariable(name: *const c_char);
    fn Com_ReadCDKey(filename: *const c_char);
    fn Com_AppendCDKey(filename: *const c_char);
    fn Z_Malloc(size: c_int) -> *mut c_void;
    fn Hunk_AllocateTempMemory(size: c_int) -> *mut c_void;
    fn Hunk_FreeTempMemory(buf: *mut c_void);
    fn Hunk_ClearTempMemory();
    fn S_ClearSoundBuffer();

    fn Sys_BeginStreamedFile(f: FileHandle, readahead: c_int);
    fn Sys_EndStreamedFile(f: FileHandle);
    fn Sys_StreamedRead(buffer: *mut c_void, size: c_int, count: c_int, f: FileHandle) -> c_int;
    fn Sys_StreamSeek(f: FileHandle, offset: c_int, origin: c_int);
    fn Sys_Mkdir(path: *const c_char);
    fn Sys_DefaultCDPath() -> *mut c_char;
    fn Sys_DefaultInstallPath() -> *mut c_char;
    fn Sys_DefaultHomePath() -> *mut c_char;
    fn Sys_ListFiles(dir: *const c_char, ext: *const c_char, filter: *mut c_char, n: *mut c_int, wantsubs: c_int) -> *mut *mut c_char;
    fn Sys_FreeFileList(list: *mut *mut c_char);

    fn Cvar_Get(name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
    fn Cvar_Set(name: *const c_char, value: *const c_char);
    fn Cmd_RemoveCommand(name: *const c_char);
    fn Cmd_TokenizeString(text: *const c_char);
    fn Cbuf_AddText(text: *const c_char);

    static mut com_journal: *mut cvar_t;
    static mut com_journalDataFile: FileHandle;
    static mut com_fullyInitialized: c_int;
}

#[repr(C)]
struct FileInPack {
    name: *mut c_char,
    pos: c_ulong,
    next: *mut FileInPack,
}

#[repr(C)]
struct Pack {
    pak_filename: [c_char; MAX_OSPATH],
    pak_basename: [c_char; MAX_OSPATH],
    pak_gamename: [c_char; MAX_OSPATH],
    handle: *mut c_void,
    checksum: c_int,
    pure_checksum: c_int,
    numfiles: c_int,
    referenced: c_int,
    hash_size: c_int,
    hash_table: *mut *mut FileInPack,
    build_buffer: *mut FileInPack,
}

#[repr(C)]
struct Directory {
    path: [c_char; MAX_OSPATH],
    gamedir: [c_char; MAX_OSPATH],
}

#[repr(C)]
struct SearchPath {
    next: *mut SearchPath,
    pack: *mut Pack,
    dir: *mut Directory,
}

/// fileHandleData_t; `file` is the C's union of FILE* and unzFile.
#[repr(C)]
#[derive(Clone, Copy)]
struct FileHandleData {
    file: *mut c_void,
    unique: c_int,
    handle_sync: c_int,
    base_offset: c_int,
    file_size: c_int,
    zip_file_pos: c_int,
    zip_file: c_int,
    streamed: c_int,
    name: [c_char; MAX_ZPATH],
}

const EMPTY_HANDLE: FileHandleData = FileHandleData {
    file: null_mut(),
    unique: 0,
    handle_sync: 0,
    base_offset: 0,
    file_size: 0,
    zip_file_pos: 0,
    zip_file: 0,
    streamed: 0,
    name: [0; MAX_ZPATH],
};

static mut fs_gamedir: [c_char; MAX_OSPATH] = [0; MAX_OSPATH];
static mut fs_debug: *mut cvar_t = null_mut();
static mut fs_homepath: *mut cvar_t = null_mut();
static mut fs_basepath: *mut cvar_t = null_mut();
static mut fs_basegame: *mut cvar_t = null_mut();
static mut fs_cdpath: *mut cvar_t = null_mut();
static mut fs_copyfiles: *mut cvar_t = null_mut();
static mut fs_gamedirvar: *mut cvar_t = null_mut();
static mut fs_restrict: *mut cvar_t = null_mut();
static mut fs_searchpaths: *mut SearchPath = null_mut();
static mut fs_readCount: c_int = 0;
static mut fs_loadCount: c_int = 0;
static mut fs_loadStack: c_int = 0;
static mut fs_packFiles: c_int = 0;
static mut fs_fakeChkSum: c_int = 0;
static mut fs_checksumFeed: c_int = 0;

// one past MAX_FILE_HANDLES: FS_FileForHandle lets 64 through
static mut fsh: [FileHandleData; MAX_FILE_HANDLES + 1] = [EMPTY_HANDLE; MAX_FILE_HANDLES + 1];

static mut fs_reordered: c_int = 0;
static mut fs_numServerPaks: c_int = 0;
static mut fs_serverPaks: [c_int; MAX_SEARCH_PATHS] = [0; MAX_SEARCH_PATHS];
static mut fs_serverPakNames: [*mut c_char; MAX_SEARCH_PATHS] = [null_mut(); MAX_SEARCH_PATHS];
static mut fs_numServerReferencedPaks: c_int = 0;
static mut fs_serverReferencedPaks: [c_int; MAX_SEARCH_PATHS] = [0; MAX_SEARCH_PATHS];
static mut fs_serverReferencedPakNames: [*mut c_char; MAX_SEARCH_PATHS] = [null_mut(); MAX_SEARCH_PATHS];

#[no_mangle]
pub static mut lastValidBase: [c_char; MAX_OSPATH] = [0; MAX_OSPATH];
#[no_mangle]
pub static mut lastValidGame: [c_char; MAX_OSPATH] = [0; MAX_OSPATH];

// productId: This file is copyright 1999 Id Software, and may not be
// duplicated except during a licensed installation of the full commercial
// version of Quake 3:Arena
static fs_scrambledProductId: [u8; 152] = [
    220, 129, 255, 108, 244, 163, 171, 55, 133, 65, 199, 36, 140, 222, 53, 99, 65, 171, 175, 232, 236, 193, 210,
    250, 169, 104, 231, 231, 21, 201, 170, 208, 135, 175, 130, 136, 85, 215, 71, 23, 96, 32, 96, 83, 44, 240, 219,
    138, 184, 215, 73, 27, 196, 247, 55, 139, 148, 68, 78, 203, 213, 238, 139, 23, 45, 205, 118, 186, 236, 230, 231,
    107, 212, 1, 10, 98, 30, 20, 116, 180, 216, 248, 166, 35, 45, 22, 215, 229, 35, 116, 250, 167, 117, 3, 57, 55,
    201, 229, 218, 222, 128, 12, 141, 149, 32, 110, 168, 215, 184, 53, 31, 147, 62, 12, 138, 67, 132, 54, 125, 6,
    221, 148, 140, 4, 21, 44, 198, 3, 126, 12, 100, 236, 61, 42, 44, 251, 15, 135, 14, 134, 89, 92, 177, 246, 152,
    106, 124, 78, 118, 80, 28, 42,
];

const NOT_INIT: *const c_char = c!("Filesystem call made without initialization\n");

unsafe fn check_init() {
    if fs_searchpaths.is_null() {
        Com_Error(ERR_FATAL, NOT_INIT);
    }
}

/// fsh[f], or an ERR_DROP for a handle the C would index past the array.
unsafe fn fh(f: FileHandle) -> *mut FileHandleData {
    if f < 0 || f as usize > MAX_FILE_HANDLES {
        Com_Error(ERR_DROP, c!("FS: bad file handle %d\n"), f);
    }
    addr_of_mut!(fsh[f as usize])
}

/// Q_stricmp( s + l - strlen(ext), ext ) != 0, where a name shorter than
/// the extension never matches.
unsafe fn ext_differs(s: *const c_char, l: usize, ext: *const c_char) -> bool {
    let n = strlen(ext);
    if l < n {
        return true;
    }
    Q_stricmp(s.add(l - n), ext) != 0
}

#[no_mangle]
pub unsafe extern "C" fn FS_Initialized() -> c_int {
    !fs_searchpaths.is_null() as c_int
}

unsafe fn FS_PakIsPure(pack: *mut Pack) -> c_int {
    if fs_numServerPaks != 0 {
        for i in 0..fs_numServerPaks as usize {
            if (*pack).checksum == fs_serverPaks[i] {
                return 1;
            }
        }
        return 0;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn FS_LoadStack() -> c_int {
    fs_loadStack
}

unsafe fn FS_HashFileName(fname: *const c_char, hash_size: c_int) -> c_long {
    let mut hash: c_long = 0;
    let mut i = 0usize;
    while *fname.add(i) != 0 {
        let mut letter = tolower(*fname.add(i) as c_int) as c_char;
        if letter == b'.' as c_char {
            break;
        }
        if letter == b'\\' as c_char {
            letter = b'/' as c_char;
        }
        if letter == PATH_SEP {
            letter = b'/' as c_char;
        }
        hash = hash.wrapping_add((letter as c_long).wrapping_mul(i as c_long + 119));
        i += 1;
    }
    hash = hash ^ (hash >> 10) ^ (hash >> 20);
    hash & (hash_size as c_long - 1)
}

unsafe fn FS_HandleForFile() -> FileHandle {
    for i in 1..MAX_FILE_HANDLES {
        if fsh[i].file.is_null() {
            return i as FileHandle;
        }
    }
    Com_Error(ERR_DROP, c!("FS_HandleForFile: none free"));
}

unsafe fn FS_FileForHandle(f: FileHandle) -> *mut File {
    if f < 0 || f > MAX_FILE_HANDLES as c_int {
        Com_Error(ERR_DROP, c!("FS_FileForHandle: out of reange"));
    }
    let h = fh(f);
    if (*h).zip_file == 1 {
        Com_Error(ERR_DROP, c!("FS_FileForHandle: can't get FILE on zip file"));
    }
    if (*h).file.is_null() {
        Com_Error(ERR_DROP, c!("FS_FileForHandle: NULL"));
    }
    (*h).file
}

#[no_mangle]
pub unsafe extern "C" fn FS_ForceFlush(f: FileHandle) {
    let file = FS_FileForHandle(f);
    setvbuf(file, null_mut(), _IONBF, 0);
}

#[no_mangle]
pub unsafe extern "C" fn FS_filelength(f: FileHandle) -> c_int {
    let h = FS_FileForHandle(f);
    let pos = ftell(h) as c_int;
    fseek(h, 0, SEEK_END);
    let end = ftell(h) as c_int;
    fseek(h, pos as c_long, SEEK_SET);
    end
}

unsafe fn FS_ReplaceSeparators(path: *mut c_char) {
    let mut s = path;
    while *s != 0 {
        if *s == b'/' as c_char || *s == b'\\' as c_char {
            *s = PATH_SEP;
        }
        s = s.add(1);
    }
}

static mut ospath: [[c_char; MAX_OSPATH]; 2] = [[0; MAX_OSPATH]; 2];
static mut toggle: usize = 0;

#[no_mangle]
pub unsafe extern "C" fn FS_BuildOSPath(base: *const c_char, mut game: *const c_char, qpath: *const c_char) -> *mut c_char {
    let mut temp = [0 as c_char; MAX_OSPATH];
    toggle ^= 1;
    if game.is_null() || *game == 0 {
        game = fs_gamedir.as_ptr();
    }
    Com_sprintf(temp.as_mut_ptr(), MAX_OSPATH as c_int, c!("/%s/%s"), game, qpath);
    FS_ReplaceSeparators(temp.as_mut_ptr());
    Com_sprintf(ospath[toggle].as_mut_ptr(), MAX_OSPATH as c_int, c!("%s%s"), base, temp.as_ptr());
    ospath[toggle].as_mut_ptr()
}

/// Creates the directories above a file; nonzero if the path was refused.
unsafe fn FS_CreatePath(os_path: *mut c_char) -> c_int {
    if !strstr(os_path, c!("..")).is_null() || !strstr(os_path, c!("::")).is_null() {
        Com_Printf(c!("WARNING: refusing to create relative path \"%s\"\n"), os_path);
        return 1;
    }
    let mut ofs = os_path.add(1);
    while *ofs != 0 {
        if *ofs == PATH_SEP {
            *ofs = 0;
            Sys_Mkdir(os_path);
            *ofs = PATH_SEP;
        }
        ofs = ofs.add(1);
    }
    0
}

unsafe fn FS_CopyFile(from: *mut c_char, to: *mut c_char) {
    Com_Printf(c!("copy %s to %s\n"), from as *const c_char, to as *const c_char);
    if !strstr(from, c!("journal.dat")).is_null() || !strstr(from, c!("journaldata.dat")).is_null() {
        Com_Printf(c!("Ignoring journal files\n"));
        return;
    }
    let mut f = fopen(from, c!("rb"));
    if f.is_null() {
        return;
    }
    fseek(f, 0, SEEK_END);
    let len = ftell(f) as c_int;
    fseek(f, 0, SEEK_SET);
    let buf = malloc(len as usize);
    if fread(buf, 1, len as usize, f) != len as usize {
        Com_Error(ERR_FATAL, c!("Short read in FS_Copyfiles()\n"));
    }
    fclose(f);
    if FS_CreatePath(to) != 0 {
        return;
    }
    f = fopen(to, c!("wb"));
    if f.is_null() {
        return;
    }
    if fwrite(buf, 1, len as usize, f) != len as usize {
        Com_Error(ERR_FATAL, c!("Short write in FS_Copyfiles()\n"));
    }
    fclose(f);
    free(buf);
}

unsafe fn FS_Remove(path: *const c_char) {
    remove(path);
}

#[no_mangle]
pub unsafe extern "C" fn FS_FileExists(file: *const c_char) -> c_int {
    let testpath = FS_BuildOSPath((*fs_homepath).string, fs_gamedir.as_ptr(), file);
    let f = fopen(testpath, c!("rb"));
    if !f.is_null() {
        fclose(f);
        return 1;
    }
    0
}

/// The OS path of a file under the home path, with no trailing slash.
unsafe fn sv_path(base: *const c_char, file: *const c_char) -> *mut c_char {
    let p = FS_BuildOSPath(base, file, c!(""));
    *p.add(strlen(p) - 1) = 0;
    p
}

#[no_mangle]
pub unsafe extern "C" fn FS_SV_FileExists(file: *const c_char) -> c_int {
    let testpath = sv_path((*fs_homepath).string, file);
    let f = fopen(testpath, c!("rb"));
    if !f.is_null() {
        fclose(f);
        return 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn FS_SV_FOpenFileWrite(filename: *const c_char) -> FileHandle {
    check_init();
    let os = sv_path((*fs_homepath).string, filename);
    let mut f = FS_HandleForFile();
    fsh[f as usize].zip_file = 0;
    if (*fs_debug).integer != 0 {
        Com_Printf(c!("FS_SV_FOpenFileWrite: %s\n"), os as *const c_char);
    }
    if FS_CreatePath(os) != 0 {
        return 0;
    }
    Com_DPrintf(c!("writing to: %s\n"), os as *const c_char);
    fsh[f as usize].file = fopen(os, c!("wb"));
    Q_strncpyz(fsh[f as usize].name.as_mut_ptr(), filename, MAX_ZPATH as c_int);
    fsh[f as usize].handle_sync = 0;
    if fsh[f as usize].file.is_null() {
        f = 0;
    }
    f
}

#[no_mangle]
pub unsafe extern "C" fn FS_SV_FOpenFileRead(filename: *const c_char, fp: *mut FileHandle) -> c_int {
    check_init();
    let mut f = FS_HandleForFile();
    fsh[f as usize].zip_file = 0;
    Q_strncpyz(fsh[f as usize].name.as_mut_ptr(), filename, MAX_ZPATH as c_int);
    S_ClearSoundBuffer();

    let mut os = sv_path((*fs_homepath).string, filename);
    if (*fs_debug).integer != 0 {
        Com_Printf(c!("FS_SV_FOpenFileRead (fs_homepath): %s\n"), os as *const c_char);
    }
    fsh[f as usize].file = fopen(os, c!("rb"));
    fsh[f as usize].handle_sync = 0;
    if fsh[f as usize].file.is_null() && Q_stricmp((*fs_homepath).string, (*fs_basepath).string) != 0 {
        os = sv_path((*fs_basepath).string, filename);
        if (*fs_debug).integer != 0 {
            Com_Printf(c!("FS_SV_FOpenFileRead (fs_basepath): %s\n"), os as *const c_char);
        }
        fsh[f as usize].file = fopen(os, c!("rb"));
        fsh[f as usize].handle_sync = 0;
        if fsh[f as usize].file.is_null() {
            f = 0;
        }
    }
    // with f now 0, a file found on the cd path is left in handle 0
    if fsh[f as usize].file.is_null() {
        os = sv_path((*fs_cdpath).string, filename);
        if (*fs_debug).integer != 0 {
            Com_Printf(c!("FS_SV_FOpenFileRead (fs_cdpath) : %s\n"), os as *const c_char);
        }
        fsh[f as usize].file = fopen(os, c!("rb"));
        fsh[f as usize].handle_sync = 0;
        if fsh[f as usize].file.is_null() {
            f = 0;
        }
    }
    *fp = f;
    if f != 0 {
        return FS_filelength(f);
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn FS_SV_Rename(from: *const c_char, to: *const c_char) {
    check_init();
    S_ClearSoundBuffer();
    let from_os = FS_BuildOSPath((*fs_homepath).string, from, c!(""));
    let to_os = FS_BuildOSPath((*fs_homepath).string, to, c!(""));
    *from_os.add(strlen(from_os) - 1) = 0;
    *to_os.add(strlen(to_os) - 1) = 0;
    if (*fs_debug).integer != 0 {
        Com_Printf(c!("FS_SV_Rename: %s --> %s\n"), from_os as *const c_char, to_os as *const c_char);
    }
    if rename(from_os, to_os) != 0 {
        FS_CopyFile(from_os, to_os);
        FS_Remove(from_os);
    }
}

#[no_mangle]
pub unsafe extern "C" fn FS_Rename(from: *const c_char, to: *const c_char) {
    check_init();
    S_ClearSoundBuffer();
    let from_os = FS_BuildOSPath((*fs_homepath).string, fs_gamedir.as_ptr(), from);
    let to_os = FS_BuildOSPath((*fs_homepath).string, fs_gamedir.as_ptr(), to);
    if (*fs_debug).integer != 0 {
        Com_Printf(c!("FS_Rename: %s --> %s\n"), from_os as *const c_char, to_os as *const c_char);
    }
    if rename(from_os, to_os) != 0 {
        FS_CopyFile(from_os, to_os);
        FS_Remove(from_os);
    }
}

#[no_mangle]
pub unsafe extern "C" fn FS_FCloseFile(f: FileHandle) {
    check_init();
    let h = fh(f);
    if (*h).streamed != 0 {
        Sys_EndStreamedFile(f);
    }
    if (*h).zip_file == 1 {
        unzCloseCurrentFile((*h).file);
        if (*h).unique != 0 {
            unzClose((*h).file);
        }
        *h = EMPTY_HANDLE;
        return;
    }
    if !(*h).file.is_null() {
        fclose((*h).file);
    }
    *h = EMPTY_HANDLE;
}

#[no_mangle]
pub unsafe extern "C" fn FS_FOpenFileWrite(filename: *const c_char) -> FileHandle {
    check_init();
    let mut f = FS_HandleForFile();
    fsh[f as usize].zip_file = 0;
    let os = FS_BuildOSPath((*fs_homepath).string, fs_gamedir.as_ptr(), filename);
    if (*fs_debug).integer != 0 {
        Com_Printf(c!("FS_FOpenFileWrite: %s\n"), os as *const c_char);
    }
    if FS_CreatePath(os) != 0 {
        return 0;
    }
    fsh[f as usize].file = fopen(os, c!("wb"));
    Q_strncpyz(fsh[f as usize].name.as_mut_ptr(), filename, MAX_ZPATH as c_int);
    fsh[f as usize].handle_sync = 0;
    if fsh[f as usize].file.is_null() {
        f = 0;
    }
    f
}

#[no_mangle]
pub unsafe extern "C" fn FS_FOpenFileAppend(filename: *const c_char) -> FileHandle {
    check_init();
    let mut f = FS_HandleForFile();
    fsh[f as usize].zip_file = 0;
    Q_strncpyz(fsh[f as usize].name.as_mut_ptr(), filename, MAX_ZPATH as c_int);
    S_ClearSoundBuffer();
    let os = FS_BuildOSPath((*fs_homepath).string, fs_gamedir.as_ptr(), filename);
    if (*fs_debug).integer != 0 {
        Com_Printf(c!("FS_FOpenFileAppend: %s\n"), os as *const c_char);
    }
    if FS_CreatePath(os) != 0 {
        return 0;
    }
    fsh[f as usize].file = fopen(os, c!("ab"));
    fsh[f as usize].handle_sync = 0;
    if fsh[f as usize].file.is_null() {
        f = 0;
    }
    f
}

/// Folds case and \ and : to /, as both name comparisons do.
fn fold(c: c_int) -> c_int {
    let mut c = c;
    if (b'a' as c_int..=b'z' as c_int).contains(&c) {
        c -= (b'a' - b'A') as c_int;
    }
    if c == b'\\' as c_int || c == b':' as c_int {
        c = b'/' as c_int;
    }
    c
}

#[no_mangle]
pub unsafe extern "C" fn FS_FilenameCompare(mut s1: *const c_char, mut s2: *const c_char) -> c_int {
    loop {
        let c1 = fold(*s1 as c_int);
        let c2 = fold(*s2 as c_int);
        s1 = s1.add(1);
        s2 = s2.add(1);
        if c1 != c2 {
            return -1;
        }
        if c1 == 0 {
            return 0;
        }
    }
}

unsafe fn FS_ShiftedStrStr(string: *const c_char, substring: &[u8], shift: c_int) -> *mut c_char {
    let mut buf = [0 as c_char; MAX_STRING_TOKENS];
    for (i, &b) in substring.iter().enumerate() {
        buf[i] = (b as c_char).wrapping_add(shift as c_char);
    }
    strstr(string, buf.as_ptr())
}

/// The suffixes a pak hit can have without making the pak referenced.
unsafe fn general_ref(filename: *const c_char, l: usize) -> bool {
    ext_differs(filename, l, c!(".shader"))
        && ext_differs(filename, l, c!(".txt"))
        && ext_differs(filename, l, c!(".cfg"))
        && ext_differs(filename, l, c!(".config"))
        && strstr(filename, c!("levelshots")).is_null()
        && ext_differs(filename, l, c!(".bot"))
        && ext_differs(filename, l, c!(".arena"))
        && ext_differs(filename, l, c!(".menu"))
}

/// Not a file a restricted or pure client may take from a directory.
unsafe fn not_dir_allowed(filename: *const c_char, l: usize, demo_ext: *const c_char) -> bool {
    ext_differs(filename, l, c!(".cfg"))
        && ext_differs(filename, l, c!(".menu"))
        && ext_differs(filename, l, c!(".game"))
        && ext_differs(filename, l, demo_ext)
        && ext_differs(filename, l, c!(".dat"))
}

#[no_mangle]
pub unsafe extern "C" fn FS_FOpenFileRead(mut filename: *const c_char, file: *mut FileHandle, unique_file: c_int) -> c_int {
    let mut hash: c_long = 0;
    check_init();

    if file.is_null() {
        // just wants to see if file is there
        let mut search = fs_searchpaths;
        while !search.is_null() {
            let s = &*search;
            search = s.next;
            if !s.pack.is_null() {
                hash = FS_HashFileName(filename, (*s.pack).hash_size);
            }
            if !s.pack.is_null() && !(*(*s.pack).hash_table.add(hash as usize)).is_null() {
                let mut pak_file = *(*s.pack).hash_table.add(hash as usize);
                loop {
                    if FS_FilenameCompare((*pak_file).name, filename) == 0 {
                        return 1;
                    }
                    pak_file = (*pak_file).next;
                    if pak_file.is_null() {
                        break;
                    }
                }
            } else if !s.dir.is_null() {
                let netpath = FS_BuildOSPath((*s.dir).path.as_ptr(), (*s.dir).gamedir.as_ptr(), filename);
                let temp = fopen(netpath, c!("rb"));
                if temp.is_null() {
                    continue;
                }
                fclose(temp);
                return 1;
            }
        }
        return 0;
    }

    if filename.is_null() {
        Com_Error(ERR_FATAL, c!("FS_FOpenFileRead: NULL 'filename' parameter passed\n"));
    }

    let mut demo_ext = [0 as c_char; 16];
    Com_sprintf(demo_ext.as_mut_ptr(), 16, c!(".dm_%d"), PROTOCOL_VERSION);
    if *filename == b'/' as c_char || *filename == b'\\' as c_char {
        filename = filename.add(1);
    }
    if !strstr(filename, c!("..")).is_null() || !strstr(filename, c!("::")).is_null() {
        *file = 0;
        return -1;
    }
    if com_fullyInitialized != 0 && !strstr(filename, c!("q3key")).is_null() {
        *file = 0;
        return -1;
    }

    *file = FS_HandleForFile();
    let h = addr_of_mut!(fsh[*file as usize]);
    (*h).unique = unique_file;

    let mut search = fs_searchpaths;
    while !search.is_null() {
        let s = &*search;
        search = s.next;
        if !s.pack.is_null() {
            hash = FS_HashFileName(filename, (*s.pack).hash_size);
        }
        if !s.pack.is_null() && !(*(*s.pack).hash_table.add(hash as usize)).is_null() {
            if FS_PakIsPure(s.pack) == 0 {
                continue;
            }
            let pak = s.pack;
            let mut pak_file = *(*pak).hash_table.add(hash as usize);
            loop {
                if FS_FilenameCompare((*pak_file).name, filename) == 0 {
                    let l = strlen(filename);
                    if (*pak).referenced & FS_GENERAL_REF == 0 && general_ref(filename, l) {
                        (*pak).referenced |= FS_GENERAL_REF;
                    }
                    // qagame.qvm, cgame.qvm and ui.qvm, shifted
                    if (*pak).referenced & FS_QAGAME_REF == 0 && !FS_ShiftedStrStr(filename, b"dTZT`X!di`", 13).is_null() {
                        (*pak).referenced |= FS_QAGAME_REF;
                    }
                    if (*pak).referenced & FS_CGAME_REF == 0 && !FS_ShiftedStrStr(filename, b"\\`Zf^'jof", 7).is_null() {
                        (*pak).referenced |= FS_CGAME_REF;
                    }
                    if (*pak).referenced & FS_UI_REF == 0 && !FS_ShiftedStrStr(filename, b"pd)lqh", 5).is_null() {
                        (*pak).referenced |= FS_UI_REF;
                    }

                    if unique_file != 0 {
                        (*h).file = unzReOpen((*pak).pak_filename.as_ptr(), (*pak).handle);
                        if (*h).file.is_null() {
                            Com_Error(ERR_FATAL, c!("Couldn't reopen %s"), (*pak).pak_filename.as_ptr());
                        }
                    } else {
                        (*h).file = (*pak).handle;
                    }
                    Q_strncpyz((*h).name.as_mut_ptr(), filename, MAX_ZPATH as c_int);
                    (*h).zip_file = 1;
                    let zfi = (*h).file as *mut unz_s;
                    let temp = (*zfi).file;
                    unzSetCurrentFileInfoPosition((*pak).handle, (*pak_file).pos);
                    // the same struct when the file is not unique
                    std::ptr::copy((*pak).handle as *const unz_s, zfi, 1);
                    (*zfi).file = temp;
                    if unique_file != 0 {
                        // not the shared handle's open file: see the notes
                        (*zfi).pfile_in_zip_read = null_mut();
                    }
                    unzOpenCurrentFile((*h).file);
                    (*h).zip_file_pos = (*pak_file).pos as c_int;
                    if (*fs_debug).integer != 0 {
                        Com_Printf(c!("FS_FOpenFileRead: %s (found in '%s')\n"), filename, (*pak).pak_filename.as_ptr());
                    }
                    return (*zfi).cur_file_info.uncompressed_size as c_int;
                }
                pak_file = (*pak_file).next;
                if pak_file.is_null() {
                    break;
                }
            }
        } else if !s.dir.is_null() {
            let l = strlen(filename);
            if ((*fs_restrict).integer != 0 || fs_numServerPaks != 0) && not_dir_allowed(filename, l, demo_ext.as_ptr()) {
                continue;
            }
            let dir = s.dir;
            let netpath = FS_BuildOSPath((*dir).path.as_ptr(), (*dir).gamedir.as_ptr(), filename);
            (*h).file = fopen(netpath, c!("rb"));
            if (*h).file.is_null() {
                continue;
            }
            if not_dir_allowed(filename, l, demo_ext.as_ptr()) {
                // q_shared.h's random() macro, truncated to int
                fs_fakeChkSum = ((rand() & 0x7fff) as f32 / 0x7fff as f32) as c_int;
            }
            Q_strncpyz((*h).name.as_mut_ptr(), filename, MAX_ZPATH as c_int);
            (*h).zip_file = 0;
            if (*fs_debug).integer != 0 {
                Com_Printf(
                    c!("FS_FOpenFileRead: %s (found in '%s/%s')\n"),
                    filename,
                    (*dir).path.as_ptr(),
                    (*dir).gamedir.as_ptr(),
                );
            }
            if (*fs_copyfiles).integer != 0 && Q_stricmp((*dir).path.as_ptr(), (*fs_cdpath).string) == 0 {
                let copypath = FS_BuildOSPath((*fs_basepath).string, (*dir).gamedir.as_ptr(), filename);
                FS_CopyFile(netpath, copypath);
            }
            return FS_filelength(*file);
        }
    }

    Com_DPrintf(c!("Can't find %s\n"), filename);
    *file = 0;
    -1
}

#[no_mangle]
pub unsafe extern "C" fn FS_Read2(buffer: *mut c_void, len: c_int, f: FileHandle) -> c_int {
    check_init();
    if f == 0 {
        return 0;
    }
    let h = fh(f);
    if (*h).streamed != 0 {
        (*h).streamed = 0;
        let r = Sys_StreamedRead(buffer, len, 1, f);
        (*h).streamed = 1;
        r
    } else {
        FS_Read(buffer, len, f)
    }
}

#[no_mangle]
pub unsafe extern "C" fn FS_Read(buffer: *mut c_void, len: c_int, f: FileHandle) -> c_int {
    check_init();
    if f == 0 {
        return 0;
    }
    let h = fh(f);
    let mut buf = buffer as *mut u8;
    fs_readCount = fs_readCount.wrapping_add(len);

    if len < 0 {
        return 0;
    }
    if (*h).zip_file == 0 {
        let mut remaining = len;
        let mut tries = 0;
        while remaining != 0 {
            let read = fread(buf as *mut c_void, 1, remaining as usize, (*h).file) as c_int;
            if read == 0 {
                if tries == 0 {
                    tries = 1;
                } else {
                    return len - remaining;
                }
            }
            remaining -= read;
            buf = buf.add(read as usize);
        }
        len
    } else {
        unzReadCurrentFile((*h).file, buffer, len as u32)
    }
}

#[no_mangle]
pub unsafe extern "C" fn FS_Write(buffer: *const c_void, len: c_int, hnd: FileHandle) -> c_int {
    check_init();
    if hnd == 0 {
        return 0;
    }
    let f = FS_FileForHandle(hnd);
    if len < 0 {
        return 0;
    }
    let mut buf = buffer as *const u8;
    let mut remaining = len;
    let mut tries = 0;
    while remaining != 0 {
        let written = fwrite(buf as *const c_void, 1, remaining as usize, f) as c_int;
        if written == 0 {
            if tries == 0 {
                tries = 1;
            } else {
                Com_Printf(c!("FS_Write: 0 bytes written\n"));
                return 0;
            }
        }
        remaining -= written;
        buf = buf.add(written as usize);
    }
    if fsh[hnd as usize].handle_sync != 0 {
        fflush(f);
    }
    len
}

#[no_mangle]
pub unsafe extern "C" fn FS_Seek(f: FileHandle, offset: c_long, origin: c_int) -> c_int {
    check_init();
    let h = fh(f);
    if (*h).streamed != 0 {
        // the stream seek is FS_Seek itself, so the seek below is a second one
        (*h).streamed = 0;
        Sys_StreamSeek(f, offset as c_int, origin);
        (*h).streamed = 1;
    }
    if (*h).zip_file == 1 {
        if offset == 0 && origin == FS_SEEK_SET {
            unzSetCurrentFileInfoPosition((*h).file, (*h).zip_file_pos as c_ulong);
            unzOpenCurrentFile((*h).file)
        } else if offset < 65536 {
            let mut foo = [0u8; 65536];
            unzSetCurrentFileInfoPosition((*h).file, (*h).zip_file_pos as c_ulong);
            unzOpenCurrentFile((*h).file);
            let len = offset as c_int;
            if (0..65536).contains(&len) || f == 0 {
                FS_Read(foo.as_mut_ptr() as *mut c_void, len, f)
            } else {
                // a huge length to the C's FS_Read, past foo: read what fits
                fs_readCount = fs_readCount.wrapping_add(len);
                unzReadCurrentFile((*h).file, foo.as_mut_ptr() as *mut c_void, 65536)
            }
        } else {
            Com_Error(ERR_FATAL, c!("ZIP FILE FSEEK NOT YET IMPLEMENTED\n"));
        }
    } else {
        let file = FS_FileForHandle(f);
        let o = match origin {
            FS_SEEK_CUR => SEEK_CUR,
            FS_SEEK_END => SEEK_END,
            FS_SEEK_SET => SEEK_SET,
            _ => Com_Error(ERR_FATAL, c!("Bad origin in FS_Seek\n")),
        };
        fseek(file, offset, o)
    }
}

#[no_mangle]
pub unsafe extern "C" fn FS_FileIsInPAK(mut filename: *const c_char, p_checksum: *mut c_int) -> c_int {
    let mut hash: c_long = 0;
    check_init();
    if filename.is_null() {
        Com_Error(ERR_FATAL, c!("FS_FOpenFileRead: NULL 'filename' parameter passed\n"));
    }
    if *filename == b'/' as c_char || *filename == b'\\' as c_char {
        filename = filename.add(1);
    }
    if !strstr(filename, c!("..")).is_null() || !strstr(filename, c!("::")).is_null() {
        return -1;
    }
    let mut search = fs_searchpaths;
    while !search.is_null() {
        let s = &*search;
        search = s.next;
        if !s.pack.is_null() {
            hash = FS_HashFileName(filename, (*s.pack).hash_size);
        }
        if !s.pack.is_null() && !(*(*s.pack).hash_table.add(hash as usize)).is_null() {
            if FS_PakIsPure(s.pack) == 0 {
                continue;
            }
            let pak = s.pack;
            let mut pak_file = *(*pak).hash_table.add(hash as usize);
            loop {
                if FS_FilenameCompare((*pak_file).name, filename) == 0 {
                    if !p_checksum.is_null() {
                        *p_checksum = (*pak).pure_checksum;
                    }
                    return 1;
                }
                pak_file = (*pak_file).next;
                if pak_file.is_null() {
                    break;
                }
            }
        }
    }
    -1
}

#[no_mangle]
pub unsafe extern "C" fn FS_ReadFile(qpath: *const c_char, buffer: *mut *mut c_void) -> c_int {
    check_init();
    if qpath.is_null() || *qpath == 0 {
        Com_Error(ERR_FATAL, c!("FS_ReadFile with empty name\n"));
    }
    let journal = |level: c_int| !com_journal.is_null() && (*com_journal).integer == level;
    let is_config = !strstr(qpath, c!(".cfg")).is_null();
    let mut len: c_int = 0;

    if is_config && journal(2) {
        Com_DPrintf(c!("Loading %s from journal file.\n"), qpath);
        let r = FS_Read(&mut len as *mut c_int as *mut c_void, 4, com_journalDataFile);
        if r != 4 {
            if !buffer.is_null() {
                *buffer = null_mut();
            }
            return -1;
        }
        if len == 0 {
            if buffer.is_null() {
                return 1; // hack for old journal files
            }
            *buffer = null_mut();
            return -1;
        }
        if buffer.is_null() {
            return len;
        }
        let buf = Hunk_AllocateTempMemory(len + 1) as *mut u8;
        *buffer = buf as *mut c_void;
        let r = FS_Read(buf as *mut c_void, len, com_journalDataFile);
        if r != len {
            Com_Error(ERR_FATAL, c!("Read from journalDataFile failed"));
        }
        fs_loadCount += 1;
        fs_loadStack += 1;
        *buf.add(len as usize) = 0;
        return len;
    }

    let mut h: FileHandle = 0;
    len = FS_FOpenFileRead(qpath, &mut h, 0);
    if h == 0 {
        if !buffer.is_null() {
            *buffer = null_mut();
        }
        if is_config && journal(1) {
            Com_DPrintf(c!("Writing zero for %s to journal file.\n"), qpath);
            len = 0;
            FS_Write(&len as *const c_int as *const c_void, 4, com_journalDataFile);
            FS_Flush(com_journalDataFile);
        }
        return -1;
    }

    if buffer.is_null() {
        if is_config && journal(1) {
            Com_DPrintf(c!("Writing len for %s to journal file.\n"), qpath);
            FS_Write(&len as *const c_int as *const c_void, 4, com_journalDataFile);
            FS_Flush(com_journalDataFile);
        }
        FS_FCloseFile(h);
        return len;
    }

    fs_loadCount += 1;
    fs_loadStack += 1;
    let buf = Hunk_AllocateTempMemory(len + 1) as *mut u8;
    *buffer = buf as *mut c_void;
    FS_Read(buf as *mut c_void, len, h);
    *buf.add(len as usize) = 0;
    FS_FCloseFile(h);

    if is_config && journal(1) {
        Com_DPrintf(c!("Writing %s to journal file.\n"), qpath);
        FS_Write(&len as *const c_int as *const c_void, 4, com_journalDataFile);
        FS_Write(buf as *const c_void, len, com_journalDataFile);
        FS_Flush(com_journalDataFile);
    }
    len
}

#[no_mangle]
pub unsafe extern "C" fn FS_FreeFile(buffer: *mut c_void) {
    check_init();
    if buffer.is_null() {
        Com_Error(ERR_FATAL, c!("FS_FreeFile( NULL )"));
    }
    fs_loadStack -= 1;
    Hunk_FreeTempMemory(buffer);
    if fs_loadStack == 0 {
        Hunk_ClearTempMemory();
    }
}

#[no_mangle]
pub unsafe extern "C" fn FS_WriteFile(qpath: *const c_char, buffer: *const c_void, size: c_int) {
    check_init();
    if qpath.is_null() || buffer.is_null() {
        Com_Error(ERR_FATAL, c!("FS_WriteFile: NULL parameter"));
    }
    let f = FS_FOpenFileWrite(qpath);
    if f == 0 {
        Com_Printf(c!("Failed to open %s\n"), qpath);
        return;
    }
    FS_Write(buffer, size, f);
    FS_FCloseFile(f);
}

/// unzGetCurrentFileInfo's name, always terminated: a name of MAX_ZPATH
/// characters or more is cut to MAX_ZPATH.
unsafe fn zip_name(uf: *mut c_void, info: *mut unz_file_info, name: &mut [c_char; MAX_ZPATH + 1]) -> c_int {
    let err = unzGetCurrentFileInfo(uf, info, name.as_mut_ptr(), MAX_ZPATH as c_ulong, null_mut(), 0, null_mut(), 0);
    name[MAX_ZPATH] = 0;
    err
}

unsafe fn FS_LoadZipFile(zipfile: *const c_char, basename: *const c_char) -> *mut Pack {
    let mut gi: unz_global_info = std::mem::zeroed();
    let mut file_info: unz_file_info = std::mem::zeroed();
    let mut filename_inzip = [0 as c_char; MAX_ZPATH + 1];
    let mut fs_num_header_longs: c_int = 0;

    let uf = unzOpen(zipfile);
    let err = unzGetGlobalInfo(uf, &mut gi);
    if err != UNZ_OK {
        return null_mut();
    }
    fs_packFiles = fs_packFiles.wrapping_add(gi.number_entry as c_int);

    let mut len: c_int = 0;
    unzGoToFirstFile(uf);
    for _ in 0..gi.number_entry {
        if zip_name(uf, &mut file_info, &mut filename_inzip) != UNZ_OK {
            break;
        }
        len += strlen(filename_inzip.as_ptr()) as c_int + 1;
        unzGoToNextFile(uf);
    }

    let entry = std::mem::size_of::<FileInPack>() as c_ulong;
    let build_buffer = Z_Malloc((gi.number_entry * entry).wrapping_add(len as c_ulong) as c_int) as *mut FileInPack;
    let mut name_ptr = (build_buffer as *mut c_char).add((gi.number_entry * entry) as usize);
    let fs_header_longs = Z_Malloc((gi.number_entry * 4) as c_int) as *mut c_int;

    let mut i: c_int = 1;
    while i <= MAX_FILEHASH_SIZE {
        if i as c_ulong > gi.number_entry {
            break;
        }
        i <<= 1;
    }

    let pack = Z_Malloc((std::mem::size_of::<Pack>() + i as usize * std::mem::size_of::<*mut FileInPack>()) as c_int) as *mut Pack;
    (*pack).hash_size = i;
    (*pack).hash_table = (pack as *mut u8).add(std::mem::size_of::<Pack>()) as *mut *mut FileInPack;
    for j in 0..(*pack).hash_size as usize {
        *(*pack).hash_table.add(j) = null_mut();
    }

    Q_strncpyz((*pack).pak_filename.as_mut_ptr(), zipfile, MAX_OSPATH as c_int);
    Q_strncpyz((*pack).pak_basename.as_mut_ptr(), basename, MAX_OSPATH as c_int);
    let bl = strlen((*pack).pak_basename.as_ptr());
    if bl > 4 && Q_stricmp((*pack).pak_basename.as_ptr().add(bl - 4), c!(".pk3")) == 0 {
        (*pack).pak_basename[bl - 4] = 0;
    }

    (*pack).handle = uf;
    (*pack).numfiles = gi.number_entry as c_int;
    unzGoToFirstFile(uf);

    for i in 0..gi.number_entry as usize {
        if zip_name(uf, &mut file_info, &mut filename_inzip) != UNZ_OK {
            break;
        }
        if file_info.uncompressed_size > 0 {
            *fs_header_longs.add(fs_num_header_longs as usize) = file_info.crc as c_int;
            fs_num_header_longs += 1;
        }
        Q_strlwr(filename_inzip.as_mut_ptr());
        let hash = FS_HashFileName(filename_inzip.as_ptr(), (*pack).hash_size);
        let b = build_buffer.add(i);
        (*b).name = name_ptr;
        strcpy(name_ptr, filename_inzip.as_ptr());
        name_ptr = name_ptr.add(strlen(filename_inzip.as_ptr()) + 1);
        unzGetCurrentFileInfoPosition(uf, &mut (*b).pos);
        (*b).next = *(*pack).hash_table.add(hash as usize);
        *(*pack).hash_table.add(hash as usize) = b;
        unzGoToNextFile(uf);
    }

    (*pack).checksum = Com_BlockChecksum(fs_header_longs as *const c_void, 4 * fs_num_header_longs) as c_int;
    (*pack).pure_checksum =
        Com_BlockChecksumKey(fs_header_longs as *mut c_void, 4 * fs_num_header_longs, fs_checksumFeed) as c_int;

    Z_Free(fs_header_longs as *mut c_void);
    (*pack).build_buffer = build_buffer;
    pack
}

unsafe fn FS_ReturnPath(zname: *const c_char, zpath: *mut c_char, depth: &mut c_int) -> c_int {
    let mut newdep = 0;
    let mut len = 0;
    let mut at = 0;
    *zpath = 0;
    while *zname.add(at) != 0 {
        if *zname.add(at) == b'/' as c_char || *zname.add(at) == b'\\' as c_char {
            len = at;
            newdep += 1;
        }
        at += 1;
    }
    strcpy(zpath, zname);
    *zpath.add(len) = 0;
    *depth = newdep;
    len as c_int
}

unsafe fn FS_AddFileToList(name: *const c_char, list: &mut [*mut c_char; MAX_FOUND_FILES], nfiles: usize) -> usize {
    if nfiles == MAX_FOUND_FILES - 1 {
        return nfiles;
    }
    for &l in &list[..nfiles] {
        if Q_stricmp(name, l) == 0 {
            return nfiles;
        }
    }
    list[nfiles] = CopyString(name);
    nfiles + 1
}

#[no_mangle]
pub unsafe extern "C" fn FS_ListFilteredFiles(
    path: *const c_char,
    mut extension: *const c_char,
    filter: *mut c_char,
    numfiles: *mut c_int,
) -> *mut *mut c_char {
    let mut list = [null_mut::<c_char>(); MAX_FOUND_FILES];
    // a cut pk3 name has MAX_ZPATH characters and its terminator
    let mut zpath = [0 as c_char; MAX_ZPATH + 1];
    check_init();

    if path.is_null() {
        *numfiles = 0;
        return null_mut();
    }
    if extension.is_null() {
        extension = c!("");
    }
    let mut path_length = strlen(path) as c_int;
    if path_length > 0 {
        let last = *path.add(path_length as usize - 1);
        if last == b'\\' as c_char || last == b'/' as c_char {
            path_length -= 1;
        }
    }
    let extension_length = strlen(extension);
    let mut nfiles = 0usize;
    // FS_ReturnPath's depth, without its copy into zpath (which a path
    // of MAX_ZPATH characters or more overflows in the C)
    let mut path_depth: c_int = 0;
    let mut at = path;
    while *at != 0 {
        if *at == b'/' as c_char || *at == b'\\' as c_char {
            path_depth += 1;
        }
        at = at.add(1);
    }

    let mut search = fs_searchpaths;
    while !search.is_null() {
        let s = &*search;
        search = s.next;
        if !s.pack.is_null() {
            if FS_PakIsPure(s.pack) == 0 {
                continue;
            }
            let pak = s.pack;
            let build_buffer = (*pak).build_buffer;
            for i in 0..(*pak).numfiles as usize {
                let name = (*build_buffer.add(i)).name;
                if name.is_null() {
                    continue; // an entry the central directory could not read
                }
                if !filter.is_null() {
                    if Com_FilterPath(filter, name, 0) == 0 {
                        continue;
                    }
                    nfiles = FS_AddFileToList(name, &mut list, nfiles);
                } else {
                    let mut depth = 0;
                    let zpath_len = FS_ReturnPath(name, zpath.as_mut_ptr(), &mut depth);
                    if depth - path_depth > 2 || path_length > zpath_len || Q_stricmpn(name, path, path_length) != 0 {
                        continue;
                    }
                    let length = strlen(name);
                    if length < extension_length {
                        continue;
                    }
                    if Q_stricmp(name.add(length - extension_length), extension) != 0 {
                        continue;
                    }
                    let mut temp = path_length;
                    if path_length != 0 {
                        temp += 1;
                    }
                    nfiles = FS_AddFileToList(name.add(temp as usize), &mut list, nfiles);
                }
            }
        } else if !s.dir.is_null() {
            if (*fs_restrict).integer != 0 || fs_numServerPaks != 0 {
                continue;
            }
            let netpath = FS_BuildOSPath((*s.dir).path.as_ptr(), (*s.dir).gamedir.as_ptr(), path);
            let mut num_sys_files = 0;
            let sys_files = Sys_ListFiles(netpath, extension, filter, &mut num_sys_files, 0);
            for i in 0..num_sys_files.max(0) as usize {
                nfiles = FS_AddFileToList(*sys_files.add(i), &mut list, nfiles);
            }
            Sys_FreeFileList(sys_files);
        }
    }

    *numfiles = nfiles as c_int;
    if nfiles == 0 {
        return null_mut();
    }
    let list_copy = Z_Malloc(((nfiles + 1) * std::mem::size_of::<*mut c_char>()) as c_int) as *mut *mut c_char;
    for (i, &l) in list[..nfiles].iter().enumerate() {
        *list_copy.add(i) = l;
    }
    *list_copy.add(nfiles) = null_mut();
    list_copy
}

#[no_mangle]
pub unsafe extern "C" fn FS_ListFiles(path: *const c_char, extension: *const c_char, numfiles: *mut c_int) -> *mut *mut c_char {
    FS_ListFilteredFiles(path, extension, null_mut(), numfiles)
}

#[no_mangle]
pub unsafe extern "C" fn FS_FreeFileList(list: *mut *mut c_char) {
    check_init();
    if list.is_null() {
        return;
    }
    let mut i = 0;
    while !(*list.add(i)).is_null() {
        Z_Free(*list.add(i) as *mut c_void);
        i += 1;
    }
    Z_Free(list as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn FS_GetFileList(path: *const c_char, extension: *const c_char, mut listbuf: *mut c_char, bufsize: c_int) -> c_int {
    *listbuf = 0;
    let mut n_files: c_int = 0;
    let mut n_total: c_int = 0;
    if Q_stricmp(path, c!("$modlist")) == 0 {
        return FS_GetModList(listbuf, bufsize);
    }
    let p_files = FS_ListFiles(path, extension, &mut n_files);
    for i in 0..n_files {
        let name = *p_files.add(i as usize);
        let n_len = strlen(name) as c_int + 1;
        if n_total + n_len + 1 < bufsize {
            strcpy(listbuf, name);
            listbuf = listbuf.add(n_len as usize);
            n_total += n_len;
        } else {
            n_files = i;
            break;
        }
    }
    FS_FreeFileList(p_files);
    n_files
}

unsafe fn Sys_CountFileList(mut list: *mut *mut c_char) -> usize {
    let mut i = 0;
    if !list.is_null() {
        while !(*list).is_null() {
            list = list.add(1);
            i += 1;
        }
    }
    i
}

unsafe fn Sys_ConcatenateFileLists(lists: [*mut *mut c_char; 3]) -> *mut *mut c_char {
    let total: usize = lists.iter().map(|&l| Sys_CountFileList(l)).sum();
    let cat = Z_Malloc(((total + 1) * std::mem::size_of::<*mut c_char>()) as c_int) as *mut *mut c_char;
    let mut dst = cat;
    for &l in &lists {
        if !l.is_null() {
            let mut src = l;
            while !(*src).is_null() {
                *dst = *src;
                src = src.add(1);
                dst = dst.add(1);
            }
        }
    }
    *dst = null_mut();
    for &l in &lists {
        if !l.is_null() {
            Z_Free(l as *mut c_void);
        }
    }
    cat
}

/// Whether a directory under one of the three paths holds a .pk3.
unsafe fn has_paks(base: *const c_char, name: *const c_char) -> bool {
    let path = FS_BuildOSPath(base, name, c!(""));
    let mut n_paks = 0;
    let p_paks = Sys_ListFiles(path, c!(".pk3"), null_mut(), &mut n_paks, 0);
    Sys_FreeFileList(p_paks);
    n_paks > 0
}

#[no_mangle]
pub unsafe extern "C" fn FS_GetModList(mut listbuf: *mut c_char, bufsize: c_int) -> c_int {
    let mut desc_path = [0 as c_char; MAX_OSPATH];
    let mut n_mods = 0;
    let mut n_total: c_int = 0;
    let mut dummy = 0;
    let mut b_drop = false;
    *listbuf = 0;

    let p_files0 = Sys_ListFiles((*fs_homepath).string, null_mut(), null_mut(), &mut dummy, 1);
    let p_files1 = Sys_ListFiles((*fs_basepath).string, null_mut(), null_mut(), &mut dummy, 1);
    let p_files2 = Sys_ListFiles((*fs_cdpath).string, null_mut(), null_mut(), &mut dummy, 1);
    let p_files = Sys_ConcatenateFileLists([p_files0, p_files1, p_files2]);
    let n_potential = Sys_CountFileList(p_files);

    for i in 0..n_potential {
        let name = *p_files.add(i);
        if i != 0 {
            b_drop = false;
            for j in 0..i {
                if Q_stricmp(*p_files.add(j), name) == 0 {
                    b_drop = true;
                    break;
                }
            }
        }
        if b_drop {
            continue;
        }
        if Q_stricmp(name, c!("baseq3")) != 0 && Q_stricmpn(name, c!("."), 1) != 0 {
            let found = has_paks((*fs_basepath).string, name)
                || has_paks((*fs_cdpath).string, name)
                || has_paks((*fs_homepath).string, name);
            if found {
                let n_len = strlen(name) as c_int + 1;
                // a directory name is under 256 characters, desc_path 4096
                desc_path[0] = 0;
                strcpy(desc_path.as_mut_ptr(), name);
                strcat(desc_path.as_mut_ptr(), c!("/description.txt"));
                let mut desc_handle: FileHandle = 0;
                let n_desc_len = FS_SV_FOpenFileRead(desc_path.as_ptr(), &mut desc_handle);
                if n_desc_len > 0 && desc_handle != 0 {
                    let file = FS_FileForHandle(desc_handle);
                    desc_path = [0; MAX_OSPATH];
                    let n = fread(desc_path.as_mut_ptr() as *mut c_void, 1, 48, file);
                    desc_path[n] = 0;
                    FS_FCloseFile(desc_handle);
                } else {
                    strcpy(desc_path.as_mut_ptr(), name);
                }
                let n_desc_len = strlen(desc_path.as_ptr()) as c_int + 1;
                if n_total + n_len + 1 + n_desc_len + 1 < bufsize {
                    strcpy(listbuf, name);
                    listbuf = listbuf.add(n_len as usize);
                    strcpy(listbuf, desc_path.as_ptr());
                    listbuf = listbuf.add(n_desc_len as usize);
                    n_total += n_len + n_desc_len;
                    n_mods += 1;
                } else {
                    break;
                }
            }
        }
    }
    Sys_FreeFileList(p_files);
    n_mods
}

unsafe extern "C" fn FS_Dir_f() {
    let argc = Cmd_Argc();
    if !(2..=3).contains(&argc) {
        Com_Printf(c!("usage: dir <directory> [extension]\n"));
        return;
    }
    let path = Cmd_Argv(1);
    let extension = if argc == 2 { c!("") as *mut c_char } else { Cmd_Argv(2) };
    Com_Printf(c!("Directory of %s %s\n"), path as *const c_char, extension as *const c_char);
    Com_Printf(c!("---------------\n"));
    let mut ndirs = 0;
    let dirnames = FS_ListFiles(path, extension, &mut ndirs);
    for i in 0..ndirs as usize {
        Com_Printf(c!("%s\n"), *dirnames.add(i) as *const c_char);
    }
    FS_FreeFileList(dirnames);
}

#[no_mangle]
pub unsafe extern "C" fn FS_ConvertPath(mut s: *mut c_char) {
    while *s != 0 {
        if *s == b'\\' as c_char || *s == b':' as c_char {
            *s = b'/' as c_char;
        }
        s = s.add(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn FS_PathCmp(mut s1: *const c_char, mut s2: *const c_char) -> c_int {
    loop {
        let c1 = fold(*s1 as c_int);
        let c2 = fold(*s2 as c_int);
        s1 = s1.add(1);
        s2 = s2.add(1);
        if c1 < c2 {
            return -1;
        }
        if c1 > c2 {
            return 1;
        }
        if c1 == 0 {
            return 0;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn FS_SortFileList(filelist: *mut *mut c_char, numfiles: c_int) {
    let n = numfiles.max(0) as usize;
    let sorted = Z_Malloc(((n + 1) * std::mem::size_of::<*mut c_char>()) as c_int) as *mut *mut c_char;
    *sorted = null_mut();
    let mut numsorted = 0usize;
    for i in 0..n {
        let mut j = 0;
        while j < numsorted {
            if FS_PathCmp(*filelist.add(i), *sorted.add(j)) < 0 {
                break;
            }
            j += 1;
        }
        let mut k = numsorted;
        while k > j {
            *sorted.add(k) = *sorted.add(k - 1);
            k -= 1;
        }
        *sorted.add(j) = *filelist.add(i);
        numsorted += 1;
    }
    std::ptr::copy_nonoverlapping(sorted, filelist, n);
    Z_Free(sorted as *mut c_void);
}

unsafe extern "C" fn FS_NewDir_f() {
    if Cmd_Argc() < 2 {
        Com_Printf(c!("usage: fdir <filter>\n"));
        Com_Printf(c!("example: fdir *q3dm*.bsp\n"));
        return;
    }
    let filter = Cmd_Argv(1);
    Com_Printf(c!("---------------\n"));
    let mut ndirs = 0;
    let dirnames = FS_ListFilteredFiles(c!(""), c!(""), filter, &mut ndirs);
    FS_SortFileList(dirnames, ndirs);
    for i in 0..ndirs as usize {
        FS_ConvertPath(*dirnames.add(i));
        Com_Printf(c!("%s\n"), *dirnames.add(i) as *const c_char);
    }
    Com_Printf(c!("%d files listed\n"), ndirs);
    FS_FreeFileList(dirnames);
}

unsafe extern "C" fn FS_Path_f() {
    Com_Printf(c!("Current search path:\n"));
    let mut s = fs_searchpaths;
    while !s.is_null() {
        if !(*s).pack.is_null() {
            let p = (*s).pack;
            Com_Printf(c!("%s (%i files)\n"), (*p).pak_filename.as_ptr(), (*p).numfiles);
            if fs_numServerPaks != 0 {
                if FS_PakIsPure(p) == 0 {
                    Com_Printf(c!("    not on the pure list\n"));
                } else {
                    Com_Printf(c!("    on the pure list\n"));
                }
            }
        } else {
            Com_Printf(c!("%s/%s\n"), (*(*s).dir).path.as_ptr(), (*(*s).dir).gamedir.as_ptr());
        }
        s = (*s).next;
    }
    Com_Printf(c!("\n"));
    for i in 1..MAX_FILE_HANDLES {
        if !fsh[i].file.is_null() {
            Com_Printf(c!("handle %i: %s\n"), i as c_int, fsh[i].name.as_ptr());
        }
    }
}

unsafe extern "C" fn FS_TouchFile_f() {
    if Cmd_Argc() != 2 {
        Com_Printf(c!("Usage: touchFile <file>\n"));
        return;
    }
    let mut f: FileHandle = 0;
    FS_FOpenFileRead(Cmd_Argv(1), &mut f, 0);
    if f != 0 {
        FS_FCloseFile(f);
    }
}

unsafe extern "C" fn paksort(a: *const c_void, b: *const c_void) -> c_int {
    FS_PathCmp(*(a as *const *const c_char), *(b as *const *const c_char))
}

unsafe fn FS_AddGameDirectory(path: *const c_char, dir: *const c_char) {
    let mut sp = fs_searchpaths;
    while !sp.is_null() {
        let d = (*sp).dir;
        if !d.is_null() && Q_stricmp((*d).path.as_ptr(), path) == 0 && Q_stricmp((*d).gamedir.as_ptr(), dir) == 0 {
            return;
        }
        sp = (*sp).next;
    }

    Q_strncpyz(fs_gamedir.as_mut_ptr(), dir, MAX_OSPATH as c_int);

    let search = Z_Malloc(std::mem::size_of::<SearchPath>() as c_int) as *mut SearchPath;
    (*search).dir = Z_Malloc(std::mem::size_of::<Directory>() as c_int) as *mut Directory;
    Q_strncpyz((*(*search).dir).path.as_mut_ptr(), path, MAX_OSPATH as c_int);
    Q_strncpyz((*(*search).dir).gamedir.as_mut_ptr(), dir, MAX_OSPATH as c_int);
    (*search).next = fs_searchpaths;
    fs_searchpaths = search;

    let pakfile = FS_BuildOSPath(path, dir, c!(""));
    *pakfile.add(strlen(pakfile) - 1) = 0;
    let mut numfiles = 0;
    let pakfiles = Sys_ListFiles(pakfile, c!(".pk3"), null_mut(), &mut numfiles, 0);

    let numfiles = (numfiles.max(0) as usize).min(MAX_PAKFILES);
    let mut sorted = [null_mut::<c_char>(); MAX_PAKFILES];
    for (i, s) in sorted[..numfiles].iter_mut().enumerate() {
        *s = *pakfiles.add(i);
    }
    qsort(sorted.as_mut_ptr() as *mut c_void, numfiles, std::mem::size_of::<*mut c_char>(), paksort);

    for &name in &sorted[..numfiles] {
        let pakfile = FS_BuildOSPath(path, dir, name);
        let pak = FS_LoadZipFile(pakfile, name);
        if pak.is_null() {
            continue;
        }
        strcpy((*pak).pak_gamename.as_mut_ptr(), dir);
        let search = Z_Malloc(std::mem::size_of::<SearchPath>() as c_int) as *mut SearchPath;
        (*search).pack = pak;
        (*search).next = fs_searchpaths;
        fs_searchpaths = search;
    }
    Sys_FreeFileList(pakfiles);
}

#[no_mangle]
pub unsafe extern "C" fn FS_idPak(pak: *mut c_char, base: *mut c_char) -> c_int {
    for i in 0..NUM_ID_PAKS {
        if FS_FilenameCompare(pak, va(c!("%s/pak%d") as *mut c_char, base, i)) == 0 {
            return 1;
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn FS_ComparePaks(neededpaks: *mut c_char, len: c_int, dlstring: c_int) -> c_int {
    if fs_numServerReferencedPaks == 0 {
        return 0;
    }
    *neededpaks = 0;
    for i in 0..fs_numServerReferencedPaks as usize {
        let name = fs_serverReferencedPakNames[i];
        // more checksums than names leaves a NULL name, which the C passes
        // to FS_idPak and crashes on; here it is skipped as the C meant to
        if name.is_null() {
            continue;
        }
        if FS_idPak(name, c!("baseq3") as *mut c_char) != 0 || FS_idPak(name, c!("missionpack") as *mut c_char) != 0 {
            continue;
        }
        let mut havepak = false;
        let mut sp = fs_searchpaths;
        while !sp.is_null() {
            if !(*sp).pack.is_null() && (*(*sp).pack).checksum == fs_serverReferencedPaks[i] {
                havepak = true;
                break;
            }
            sp = (*sp).next;
        }
        if !havepak && !name.is_null() && *name != 0 {
            if dlstring != 0 {
                Q_strcat(neededpaks, len, c!("@"));
                Q_strcat(neededpaks, len, name);
                Q_strcat(neededpaks, len, c!(".pk3"));
                Q_strcat(neededpaks, len, c!("@"));
                if FS_SV_FileExists(va(c!("%s.pk3") as *mut c_char, name)) != 0 {
                    let mut st = [0 as c_char; MAX_ZPATH];
                    Com_sprintf(st.as_mut_ptr(), MAX_ZPATH as c_int, c!("%s.%08x.pk3"), name, fs_serverReferencedPaks[i]);
                    Q_strcat(neededpaks, len, st.as_ptr());
                } else {
                    Q_strcat(neededpaks, len, name);
                    Q_strcat(neededpaks, len, c!(".pk3"));
                }
            } else {
                Q_strcat(neededpaks, len, name);
                Q_strcat(neededpaks, len, c!(".pk3"));
                if FS_SV_FileExists(va(c!("%s.pk3") as *mut c_char, name)) != 0 {
                    Q_strcat(neededpaks, len, c!(" (local file exists with wrong checksum)"));
                }
                Q_strcat(neededpaks, len, c!("\n"));
            }
        }
    }
    (*neededpaks != 0) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn FS_Shutdown(_closemfp: c_int) {
    for i in 0..MAX_FILE_HANDLES {
        if fsh[i].file_size != 0 {
            FS_FCloseFile(i as FileHandle);
        }
    }
    let mut p = fs_searchpaths;
    while !p.is_null() {
        let next = (*p).next;
        if !(*p).pack.is_null() {
            unzClose((*(*p).pack).handle);
            Z_Free((*(*p).pack).build_buffer as *mut c_void);
            Z_Free((*p).pack as *mut c_void);
        }
        if !(*p).dir.is_null() {
            Z_Free((*p).dir as *mut c_void);
        }
        Z_Free(p as *mut c_void);
        p = next;
    }
    fs_searchpaths = null_mut();
    Cmd_RemoveCommand(c!("path"));
    Cmd_RemoveCommand(c!("dir"));
    Cmd_RemoveCommand(c!("fdir"));
    Cmd_RemoveCommand(c!("touchFile"));
}

unsafe fn FS_ReorderPurePaks() {
    if fs_numServerPaks == 0 {
        return;
    }
    fs_reordered = 0;
    let mut p_insert_index: *mut *mut SearchPath = addr_of_mut!(fs_searchpaths);
    for i in 0..fs_numServerPaks as usize {
        let mut p_previous = p_insert_index;
        let mut s = *p_insert_index;
        while !s.is_null() {
            if !(*s).pack.is_null() && fs_serverPaks[i] == (*(*s).pack).checksum {
                fs_reordered = 1;
                *p_previous = (*s).next;
                (*s).next = *p_insert_index;
                *p_insert_index = s;
                p_insert_index = addr_of_mut!((*s).next);
                break;
            }
            p_previous = addr_of_mut!((*s).next);
            s = (*s).next;
        }
    }
}

unsafe fn add_three(game: *const c_char) {
    if *(*fs_cdpath).string != 0 {
        FS_AddGameDirectory((*fs_cdpath).string, game);
    }
    if *(*fs_basepath).string != 0 {
        FS_AddGameDirectory((*fs_basepath).string, game);
    }
    if *(*fs_homepath).string != 0 && Q_stricmp((*fs_homepath).string, (*fs_basepath).string) != 0 {
        FS_AddGameDirectory((*fs_homepath).string, game);
    }
}

unsafe fn FS_Startup(game_name: *const c_char) {
    Com_Printf(c!("----- FS_Startup -----\n"));

    fs_debug = Cvar_Get(c!("fs_debug"), c!("0"), 0);
    fs_copyfiles = Cvar_Get(c!("fs_copyfiles"), c!("0"), CVAR_INIT);
    fs_cdpath = Cvar_Get(c!("fs_cdpath"), Sys_DefaultCDPath(), CVAR_INIT);
    fs_basepath = Cvar_Get(c!("fs_basepath"), Sys_DefaultInstallPath(), CVAR_INIT);
    fs_basegame = Cvar_Get(c!("fs_basegame"), c!(""), CVAR_INIT);
    let mut home_path: *const c_char = Sys_DefaultHomePath();
    if home_path.is_null() || *home_path == 0 {
        home_path = (*fs_basepath).string;
    }
    fs_homepath = Cvar_Get(c!("fs_homepath"), home_path, CVAR_INIT);
    fs_gamedirvar = Cvar_Get(c!("fs_game"), c!(""), CVAR_INIT | CVAR_SYSTEMINFO);
    fs_restrict = Cvar_Get(c!("fs_restrict"), c!(""), CVAR_INIT);

    // the first two the same as add_three's, then home only if it differs
    // from a non-empty base path
    if *(*fs_cdpath).string != 0 {
        FS_AddGameDirectory((*fs_cdpath).string, game_name);
    }
    if *(*fs_basepath).string != 0 {
        FS_AddGameDirectory((*fs_basepath).string, game_name);
    }
    if *(*fs_basepath).string != 0 && Q_stricmp((*fs_homepath).string, (*fs_basepath).string) != 0 {
        FS_AddGameDirectory((*fs_homepath).string, game_name);
    }

    if *(*fs_basegame).string != 0 && Q_stricmp(game_name, BASEGAME) == 0 && Q_stricmp((*fs_basegame).string, game_name) != 0 {
        add_three((*fs_basegame).string);
    }
    if *(*fs_gamedirvar).string != 0
        && Q_stricmp(game_name, BASEGAME) == 0
        && Q_stricmp((*fs_gamedirvar).string, game_name) != 0
    {
        add_three((*fs_gamedirvar).string);
    }

    Com_ReadCDKey(c!("baseq3"));
    let fs = Cvar_Get(c!("fs_game"), c!(""), CVAR_INIT | CVAR_SYSTEMINFO);
    if !fs.is_null() && *(*fs).string != 0 {
        Com_AppendCDKey((*fs).string);
    }

    Cmd_AddCommand(c!("path"), Some(FS_Path_f));
    Cmd_AddCommand(c!("dir"), Some(FS_Dir_f));
    Cmd_AddCommand(c!("fdir"), Some(FS_NewDir_f));
    Cmd_AddCommand(c!("touchFile"), Some(FS_TouchFile_f));

    FS_ReorderPurePaks();
    FS_Path_f();
    (*fs_gamedirvar).modified = 0;
    Com_Printf(c!("----------------------\n"));
    Com_Printf(c!("%d files in pk3 files\n"), fs_packFiles);
}

unsafe fn FS_SetRestrictions() {
    if (*fs_restrict).integer == 0 {
        let mut product_id: *mut c_char = null_mut();
        FS_ReadFile(c!("productid.txt"), &mut product_id as *mut *mut c_char as *mut *mut c_void);
        if !product_id.is_null() {
            let mut seed: c_int = 5000;
            let mut i = 0;
            // the C reads on past a shorter file's terminator while it
            // matches; the terminator never matches a scrambled byte here
            while i < fs_scrambledProductId.len() {
                if (fs_scrambledProductId[i] as c_int ^ (seed & 255)) != *product_id.add(i) as c_int {
                    break;
                }
                seed = seed.wrapping_mul(69069).wrapping_add(1);
                i += 1;
            }
            FS_FreeFile(product_id as *mut c_void);
            if i == fs_scrambledProductId.len() {
                return;
            }
            Com_Error(ERR_FATAL, c!("Invalid product identification"));
        }
    }
    Cvar_Set(c!("fs_restrict"), c!("1"));
    Com_Printf(c!("\nRunning in restricted demo mode.\n\n"));
    FS_Shutdown(0);
    FS_Startup(DEMOGAME);
    let mut path = fs_searchpaths;
    while !path.is_null() {
        if !(*path).pack.is_null() && ((*(*path).pack).checksum as c_uint ^ 0x02261994) != (DEMO_PAK_CHECKSUM ^ 0x02261994) {
            Com_Error(ERR_FATAL, c!("Corrupted pak0.pk3: %u"), (*(*path).pack).checksum as c_uint);
        }
        path = (*path).next;
    }
}

static mut info_game_pure: [c_char; MAX_STRING_TOKENS] = [0; MAX_STRING_TOKENS];
static mut info_loaded_sums: [c_char; BIG_INFO_STRING] = [0; BIG_INFO_STRING];
static mut info_loaded_names: [c_char; BIG_INFO_STRING] = [0; BIG_INFO_STRING];
static mut info_loaded_pure: [c_char; BIG_INFO_STRING] = [0; BIG_INFO_STRING];
static mut info_ref_sums: [c_char; BIG_INFO_STRING] = [0; BIG_INFO_STRING];
// two bytes of room for the "@ " written past a full string
static mut info_ref_pure: [c_char; BIG_INFO_STRING + 2] = [0; BIG_INFO_STRING + 2];
static mut info_ref_names: [c_char; BIG_INFO_STRING] = [0; BIG_INFO_STRING];

#[no_mangle]
pub unsafe extern "C" fn FS_GamePureChecksum() -> *const c_char {
    let info = info_game_pure.as_mut_ptr();
    *info = 0;
    let mut search = fs_searchpaths;
    while !search.is_null() {
        let p = (*search).pack;
        if !p.is_null() && (*p).referenced & FS_QAGAME_REF != 0 {
            Com_sprintf(info, MAX_STRING_TOKENS as c_int, c!("%d"), (*p).checksum);
        }
        search = (*search).next;
    }
    info
}

/// Appends "%i " of each pack's value, for the four checksum lists.
unsafe fn pak_sums(info: *mut c_char, size: usize, take: impl Fn(*mut Pack) -> Option<c_int>) -> *const c_char {
    *info = 0;
    let mut search = fs_searchpaths;
    while !search.is_null() {
        let p = (*search).pack;
        if !p.is_null() {
            if let Some(v) = take(p) {
                Q_strcat(info, size as c_int, va(c!("%i ") as *mut c_char, v));
            }
        }
        search = (*search).next;
    }
    info
}

#[no_mangle]
pub unsafe extern "C" fn FS_LoadedPakChecksums() -> *const c_char {
    pak_sums(info_loaded_sums.as_mut_ptr(), BIG_INFO_STRING, |p| Some((*p).checksum))
}

#[no_mangle]
pub unsafe extern "C" fn FS_LoadedPakNames() -> *const c_char {
    let info = info_loaded_names.as_mut_ptr();
    *info = 0;
    let mut search = fs_searchpaths;
    while !search.is_null() {
        let p = (*search).pack;
        if !p.is_null() {
            if *info != 0 {
                Q_strcat(info, BIG_INFO_STRING as c_int, c!(" "));
            }
            Q_strcat(info, BIG_INFO_STRING as c_int, (*p).pak_basename.as_ptr());
        }
        search = (*search).next;
    }
    info
}

#[no_mangle]
pub unsafe extern "C" fn FS_LoadedPakPureChecksums() -> *const c_char {
    pak_sums(info_loaded_pure.as_mut_ptr(), BIG_INFO_STRING, |p| Some((*p).pure_checksum))
}

unsafe fn not_basegame(p: *mut Pack) -> bool {
    Q_stricmpn((*p).pak_gamename.as_ptr(), BASEGAME, strlen(BASEGAME) as c_int) != 0
}

#[no_mangle]
pub unsafe extern "C" fn FS_ReferencedPakChecksums() -> *const c_char {
    pak_sums(info_ref_sums.as_mut_ptr(), BIG_INFO_STRING, |p| {
        ((*p).referenced != 0 || not_basegame(p)).then_some((*p).checksum)
    })
}

#[no_mangle]
pub unsafe extern "C" fn FS_ReferencedPakPureChecksums() -> *const c_char {
    let info = info_ref_pure.as_mut_ptr();
    *info = 0;
    let mut checksum = fs_checksumFeed;
    let mut num_paks: c_int = 0;
    let mut n_flags = FS_CGAME_REF;
    while n_flags != 0 {
        if n_flags & FS_GENERAL_REF != 0 {
            // add a delimiter between must haves and general refs
            let l = strlen(info);
            *info.add(l + 1) = 0;
            *info.add(l + 2) = 0;
            *info.add(l) = b'@' as c_char;
            *info.add(l + 1) = b' ' as c_char;
        }
        let mut search = fs_searchpaths;
        while !search.is_null() {
            let p = (*search).pack;
            if !p.is_null() && (*p).referenced & n_flags != 0 {
                Q_strcat(info, BIG_INFO_STRING as c_int, va(c!("%i ") as *mut c_char, (*p).pure_checksum));
                if n_flags & (FS_CGAME_REF | FS_UI_REF) != 0 {
                    break;
                }
                checksum ^= (*p).pure_checksum;
                num_paks += 1;
            }
            search = (*search).next;
        }
        if fs_fakeChkSum != 0 {
            Q_strcat(info, BIG_INFO_STRING as c_int, va(c!("%i ") as *mut c_char, fs_fakeChkSum));
        }
        n_flags >>= 1;
    }
    checksum ^= num_paks;
    Q_strcat(info, BIG_INFO_STRING as c_int, va(c!("%i ") as *mut c_char, checksum));
    info
}

#[no_mangle]
pub unsafe extern "C" fn FS_ReferencedPakNames() -> *const c_char {
    let info = info_ref_names.as_mut_ptr();
    *info = 0;
    let mut search = fs_searchpaths;
    while !search.is_null() {
        let p = (*search).pack;
        if !p.is_null() {
            if *info != 0 {
                Q_strcat(info, BIG_INFO_STRING as c_int, c!(" "));
            }
            if (*p).referenced != 0 || not_basegame(p) {
                Q_strcat(info, BIG_INFO_STRING as c_int, (*p).pak_gamename.as_ptr());
                Q_strcat(info, BIG_INFO_STRING as c_int, c!("/"));
                Q_strcat(info, BIG_INFO_STRING as c_int, (*p).pak_basename.as_ptr());
            }
        }
        search = (*search).next;
    }
    info
}

#[no_mangle]
pub unsafe extern "C" fn FS_ClearPakReferences(mut flags: c_int) {
    if flags == 0 {
        flags = -1;
    }
    let mut search = fs_searchpaths;
    while !search.is_null() {
        if !(*search).pack.is_null() {
            (*(*search).pack).referenced &= !flags;
        }
        search = (*search).next;
    }
}

/// Tokenizes the checksums and names a server sent into a count, the
/// checksums and a name list; shared by both setters.
unsafe fn set_paks(
    pak_sums: *const c_char,
    pak_names: *const c_char,
    count: *mut c_int,
    sums: *mut [c_int; MAX_SEARCH_PATHS],
    names: *mut [*mut c_char; MAX_SEARCH_PATHS],
    loaded: bool,
) {
    Cmd_TokenizeString(pak_sums);
    let c = (Cmd_Argc() as usize).min(MAX_SEARCH_PATHS);
    *count = c as c_int;
    for i in 0..c {
        (*sums)[i] = atoi(Cmd_Argv(i as c_int));
    }
    if loaded {
        if fs_numServerPaks != 0 {
            Com_DPrintf(c!("Connected to a pure server.\n"));
        } else if fs_reordered != 0 {
            Com_DPrintf(c!("FS search reorder is required\n"));
            FS_Restart(fs_checksumFeed);
            return;
        }
    }
    for i in 0..c {
        if !(*names)[i].is_null() {
            Z_Free((*names)[i] as *mut c_void);
        }
        (*names)[i] = null_mut();
    }
    if !pak_names.is_null() && *pak_names != 0 {
        Cmd_TokenizeString(pak_names);
        let d = (Cmd_Argc() as usize).min(MAX_SEARCH_PATHS);
        for i in 0..d {
            (*names)[i] = CopyString(Cmd_Argv(i as c_int));
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn FS_PureServerSetLoadedPaks(pak_sums: *const c_char, pak_names: *const c_char) {
    set_paks(
        pak_sums,
        pak_names,
        addr_of_mut!(fs_numServerPaks),
        addr_of_mut!(fs_serverPaks),
        addr_of_mut!(fs_serverPakNames),
        true,
    );
}

#[no_mangle]
pub unsafe extern "C" fn FS_PureServerSetReferencedPaks(pak_sums: *const c_char, pak_names: *const c_char) {
    set_paks(
        pak_sums,
        pak_names,
        addr_of_mut!(fs_numServerReferencedPaks),
        addr_of_mut!(fs_serverReferencedPaks),
        addr_of_mut!(fs_serverReferencedPakNames),
        false,
    );
}

#[no_mangle]
pub unsafe extern "C" fn FS_InitFilesystem() {
    Com_StartupVariable(c!("fs_cdpath"));
    Com_StartupVariable(c!("fs_basepath"));
    Com_StartupVariable(c!("fs_homepath"));
    Com_StartupVariable(c!("fs_game"));
    Com_StartupVariable(c!("fs_copyfiles"));
    Com_StartupVariable(c!("fs_restrict"));

    FS_Startup(BASEGAME);
    FS_SetRestrictions();
    if FS_ReadFile(c!("default.cfg"), null_mut()) <= 0 {
        Com_Error(ERR_FATAL, c!("Couldn't load default.cfg"));
    }
    Q_strncpyz(lastValidBase.as_mut_ptr(), (*fs_basepath).string, MAX_OSPATH as c_int);
    Q_strncpyz(lastValidGame.as_mut_ptr(), (*fs_gamedirvar).string, MAX_OSPATH as c_int);
}

#[no_mangle]
pub unsafe extern "C" fn FS_Restart(checksum_feed: c_int) {
    FS_Shutdown(0);
    fs_checksumFeed = checksum_feed;
    FS_ClearPakReferences(0);
    FS_Startup(BASEGAME);
    FS_SetRestrictions();

    if FS_ReadFile(c!("default.cfg"), null_mut()) <= 0 {
        if lastValidBase[0] != 0 {
            FS_PureServerSetLoadedPaks(c!(""), c!(""));
            Cvar_Set(c!("fs_basepath"), lastValidBase.as_ptr());
            Cvar_Set(c!("fs_gamedirvar"), lastValidGame.as_ptr());
            lastValidBase[0] = 0;
            lastValidGame[0] = 0;
            Cvar_Set(c!("fs_restrict"), c!("0"));
            FS_Restart(checksum_feed);
            Com_Error(ERR_DROP, c!("Invalid game folder\n"));
        }
        Com_Error(ERR_FATAL, c!("Couldn't load default.cfg"));
    }

    if Q_stricmp((*fs_gamedirvar).string, lastValidGame.as_ptr()) != 0 && Com_SafeMode() == 0 {
        Cbuf_AddText(c!("exec q3config.cfg\n"));
    }
    Q_strncpyz(lastValidBase.as_mut_ptr(), (*fs_basepath).string, MAX_OSPATH as c_int);
    Q_strncpyz(lastValidGame.as_mut_ptr(), (*fs_gamedirvar).string, MAX_OSPATH as c_int);
}

#[no_mangle]
pub unsafe extern "C" fn FS_ConditionalRestart(checksum_feed: c_int) -> c_int {
    if (*fs_gamedirvar).modified != 0 || checksum_feed != fs_checksumFeed {
        FS_Restart(checksum_feed);
        return 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn FS_FOpenFileByMode(qpath: *const c_char, f: *mut FileHandle, mode: c_int) -> c_int {
    let mut sync = 0;
    let r = match mode {
        FS_READ => FS_FOpenFileRead(qpath, f, 1),
        FS_WRITE => {
            *f = FS_FOpenFileWrite(qpath);
            if *f == 0 {
                -1
            } else {
                0
            }
        }
        FS_APPEND_SYNC | FS_APPEND => {
            if mode == FS_APPEND_SYNC {
                sync = 1;
            }
            *f = FS_FOpenFileAppend(qpath);
            if *f == 0 {
                -1
            } else {
                0
            }
        }
        _ => Com_Error(ERR_FATAL, c!("FSH_FOpenFile: bad mode")),
    };
    if f.is_null() {
        return r;
    }
    if *f != 0 {
        let h = fh(*f);
        (*h).base_offset = if (*h).zip_file == 1 {
            unztell((*h).file) as c_int
        } else {
            ftell((*h).file) as c_int
        };
        (*h).file_size = r;
        (*h).streamed = 0;
        if mode == FS_READ {
            Sys_BeginStreamedFile(*f, 0x4000);
            (*h).streamed = 1;
        }
    }
    (*fh(*f)).handle_sync = sync;
    r
}

#[no_mangle]
pub unsafe extern "C" fn FS_FTell(f: FileHandle) -> c_int {
    let h = fh(f);
    if (*h).zip_file == 1 {
        unztell((*h).file) as c_int
    } else {
        ftell((*h).file) as c_int
    }
}

#[no_mangle]
pub unsafe extern "C" fn FS_Flush(f: FileHandle) {
    fflush((*fh(f)).file);
}

/// Back to nothing loaded and no handles, for the differential tests.
#[doc(hidden)]
pub unsafe fn reset_for_tests() {
    if !fs_searchpaths.is_null() {
        FS_Shutdown(0);
    }
    for h in fsh.iter() {
        if !h.file.is_null() && h.zip_file == 0 {
            fclose(h.file);
        }
    }
    fsh = [EMPTY_HANDLE; MAX_FILE_HANDLES + 1];
    for i in 0..MAX_SEARCH_PATHS {
        if !fs_serverPakNames[i].is_null() {
            Z_Free(fs_serverPakNames[i] as *mut c_void);
        }
        if !fs_serverReferencedPakNames[i].is_null() {
            Z_Free(fs_serverReferencedPakNames[i] as *mut c_void);
        }
    }
    fs_serverPakNames = [null_mut(); MAX_SEARCH_PATHS];
    fs_serverReferencedPakNames = [null_mut(); MAX_SEARCH_PATHS];
    fs_serverPaks = [0; MAX_SEARCH_PATHS];
    fs_serverReferencedPaks = [0; MAX_SEARCH_PATHS];
    fs_numServerPaks = 0;
    fs_numServerReferencedPaks = 0;
    fs_reordered = 0;
    fs_gamedir[0] = 0;
    fs_debug = null_mut();
    fs_homepath = null_mut();
    fs_basepath = null_mut();
    fs_basegame = null_mut();
    fs_cdpath = null_mut();
    fs_copyfiles = null_mut();
    fs_gamedirvar = null_mut();
    fs_restrict = null_mut();
    fs_readCount = 0;
    fs_loadCount = 0;
    fs_loadStack = 0;
    fs_packFiles = 0;
    fs_fakeChkSum = 0;
    fs_checksumFeed = 0;
    lastValidBase[0] = 0;
    lastValidGame[0] = 0;
}

/// fs_readCount, fs_loadCount, fs_loadStack, fs_packFiles, fs_fakeChkSum.
#[doc(hidden)]
pub unsafe fn counts_for_tests(which: c_int) -> c_int {
    match which {
        0 => fs_readCount,
        1 => fs_loadCount,
        2 => fs_loadStack,
        3 => fs_packFiles,
        _ => fs_fakeChkSum,
    }
}

/// fsh[h] as [zipFile, unique, handleSync, baseOffset, fileSize, streamed,
/// open, zipFilePos].
#[doc(hidden)]
pub unsafe fn handle_for_tests(h: c_int) -> [c_int; 8] {
    let f = &fsh[h as usize];
    [f.zip_file, f.unique, f.handle_sync, f.base_offset, f.file_size, f.streamed, !f.file.is_null() as c_int, f.zip_file_pos]
}

#[doc(hidden)]
pub unsafe fn handle_name_for_tests(h: c_int) -> *const c_char {
    fsh[h as usize].name.as_ptr()
}

/// FS_Printf (was fs_printf.c, a C variadic): formats into a MAXPRINTMSG
/// buffer and writes the string to the file.
unsafe extern "C" fn fs_printf_v(h: FileHandle, fmt: *const c_char, ap: q3shared::VaList) {
    let mut msg = [0 as c_char; 4096];
    q3shared::libc::vsnprintf(msg.as_mut_ptr(), msg.len(), fmt, ap);
    FS_Write(msg.as_ptr() as *const c_void, q3shared::libc::strlen(msg.as_ptr()) as c_int, h);
}

mod fs_printf_entry {
    q3shared::variadic!(FS_Printf / 2 => super::fs_printf_v);
}
