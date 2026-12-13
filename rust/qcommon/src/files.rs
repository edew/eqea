//! files.c: the search path of directories and pk3 files, file handles for
//! the engine and the virtual machines, and the pure-server checksums.
//!
//! Ported as written, quirks included: a streamed handle (one opened for
//! reading by FS_FOpenFileByMode) seeks twice (Unix's Sys_StreamSeek called
//! FS_Seek, then FS_Seek seeked again), and every match on a dir that is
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
//! - FS_Read and FS_Write take slices, so a negative length cannot arise.
//! - Every open of a pk3 entry reads on its own (zip.rs); in the C the
//!   opens that were not unique shared the pak's state, so one cut
//!   another's reads over to its own entry.
//! - FS_Seek on a zip file reads at most 64 KB to skip an offset that is
//!   negative as an int (the C's skip buffer is 64 KB).
//! - A handle outside 0..64 is an ERR_DROP (the C indexes past fsh); 64
//!   itself passes FS_FileForHandle's check as in the C and is empty.
//! - FS_ReferencedPakPureChecksums' "@ " has room past a full string.
//!
//! Safe Rust: a file handle is an index into a table of owned files
//! (a buffered std File, or a zip entry's reader); packs are shared (Rc)
//! with the search path, which an operation copies out so it never holds
//! the state across a call that can print (Com_Printf writes qconsole.log
//! through FS_Write). FS_ReadFile returns exactly the file's bytes, with no
//! NUL after them; FS_FreeFile, the load stack, FS_Read2 and the NULL-handle
//! form of FS_FOpenFileRead are gone.
//!
//! This file is part of Quake III Arena source code, GPL version 2 or later.

#![allow(non_snake_case, non_upper_case_globals)]

use q3shared::com_err;
use q3shared::cvar::CvarCell;
use q3shared::error::ComResult;
use q3shared::global::{Entered, Global};
use q3shared::libc::{c_atoi, c_rand};
use q3shared::q_shared::Q_stricmpn;
use std::cell::Cell;
use std::ffi::{c_char, c_int, c_long, c_uint, CStr, CString, OsStr};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;

use crate::cmd::{Cbuf_AddText, Cmd_AddCommand, Cmd_Argc, Cmd_Argv, Cmd_RemoveCommand, Cmd_TokenizeString};
use crate::common::{
    com_fullyInitialized, Com_AppendCDKey, Com_FilterPath, Com_ReadCDKey, Com_SafeMode, Com_StartupVariable,
};
use crate::common::{ERR_DROP, ERR_FATAL};
use crate::cvar::{Cvar_Get, Cvar_Set};
use crate::md4::block_checksum;
use crate::sys::{fsMode_t, FS_APPEND, FS_APPEND_SYNC, FS_READ, FS_WRITE};
use crate::zip::{Reader, Zip};
use q3shared::c;
use q3shared::q_shared::{com_dprintf, com_printf};

pub type FileHandle = c_int;

const MAX_OSPATH: usize = 4096; // PATH_MAX
const MAX_ZPATH: usize = 256;
const MAX_SEARCH_PATHS: usize = 4096;
const MAX_FILEHASH_SIZE: c_int = 1024;
const MAX_FILE_HANDLES: usize = 64;
const MAX_FOUND_FILES: usize = 0x1000;
const MAX_PAKFILES: usize = 1024;
const BIG_INFO_STRING: usize = 8192;
const NUM_ID_PAKS: c_int = 9;
const PROTOCOL_VERSION: c_int = 68;

const FS_GENERAL_REF: c_int = 0x01;
const FS_UI_REF: c_int = 0x02;
const FS_CGAME_REF: c_int = 0x04;
const FS_QAGAME_REF: c_int = 0x08;

const FS_SEEK_CUR: c_int = 0;
const FS_SEEK_END: c_int = 1;
pub(crate) const FS_SEEK_SET: c_int = 2;

const CVAR_SYSTEMINFO: c_int = 8;
const CVAR_INIT: c_int = 16;

const BASEGAME: &CStr = c"baseq3";
const DEMOGAME: &CStr = c"demota";
const DEMO_PAK_CHECKSUM: c_uint = 437558517;

/// A pk3 entry: its name (lowercased) and its index in the zip.
#[derive(Clone)]
struct FileInPack {
    name: CString,
    index: usize,
}

/// pack_t, shared by the search path and the operation walking it.
#[derive(Clone)]
struct Pack {
    pak_filename: CString,
    pak_basename: CString,
    pak_gamename: CString,
    zip: Zip,
    checksum: c_int,
    pure_checksum: c_int,
    numfiles: c_int,
    referenced: Cell<c_int>,
    hash_size: c_int,
    /// the entries the central directory could read, in the zip's order
    /// (the C's buildBuffer)
    files: Vec<FileInPack>,
    /// the hash chains, indexes into `files`, oldest first (the C's chains
    /// run newest first)
    hash_table: Vec<Vec<usize>>,
}

impl Pack {
    /// The zip index of the entry named `filename` in bucket `hash`, the
    /// first match as the C walks the chain (newest first).
    fn find(&self, hash: usize, filename: &[u8]) -> Option<usize> {
        self.hash_table[hash]
            .iter()
            .rev()
            .map(|&i| &self.files[i])
            .find(|f| filename_compare(f.name.to_bytes(), filename) == 0)
            .map(|f| f.index)
    }

    fn bucket_empty(&self, hash: usize) -> bool {
        self.hash_table[hash].is_empty()
    }
}

/// directory_t
struct Directory {
    path: CString,
    gamedir: CString,
}

/// searchpath_t: a pk3 or a directory
#[derive(Clone)]
enum SearchPath {
    Pack(Rc<Pack>),
    Dir(Rc<Directory>),
}

/// What a handle holds: nothing (free), a buffered file open for reading or
/// for writing, or a pk3 entry's reader.
/// A read handle remembers its OS path, to be reopened by a copy of the engine.
enum Backing {
    None,
    Read(BufReader<File>, Vec<u8>),
    Write(BufWriter<File>),
    /// what a copy of the engine has of a write handle: it takes what is
    /// written and discards it (a copy has no effects of its own)
    Discard(u64),
    Zip(Reader),
}

/// fileHandleData_t
#[derive(Clone)]
struct FileHandleData {
    file: Backing,
    handle_sync: bool,
    /// FS_ForceFlush: every write goes straight to the file
    unbuffered: bool,
    file_size: c_int,
    streamed: bool,
    name: Vec<u8>,
}

const EMPTY_HANDLE: FileHandleData = FileHandleData {
    file: Backing::None,
    handle_sync: false,
    unbuffered: false,
    file_size: 0,
    streamed: false,
    name: Vec::new(),
};

static fs_debug: CvarCell = CvarCell::new();
static fs_homepath: CvarCell = CvarCell::new();
static fs_basepath: CvarCell = CvarCell::new();
static fs_basegame: CvarCell = CvarCell::new();
static fs_gamedirvar: CvarCell = CvarCell::new();
static fs_restrict: CvarCell = CvarCell::new();

/// files.c's state.
struct FsState {
    /// fs_gamedir: the game directory written to (fs_game's, else the base
    /// game's)
    gamedir: Vec<u8>,
    /// fs_searchpaths, the first searched first; empty until FS_Startup
    searchpaths: Vec<SearchPath>,
    pack_files: c_int,
    fake_chksum: c_int,
    checksum_feed: c_int,
    /// one past MAX_FILE_HANDLES: FS_FileForHandle lets 64 through
    fsh: [FileHandleData; MAX_FILE_HANDLES + 1],
    reordered: bool,
    /// the pure server's pak checksums (fs_serverPaks; the names the C
    /// keeps with them are never read)
    server_paks: Vec<c_int>,
    /// the paks the server references, and their names (a checksum
    /// without a name has none)
    server_referenced_paks: Vec<c_int>,
    server_referenced_pak_names: Vec<CString>,
    /// lastValidBase, lastValidGame
    last_valid_base: Vec<u8>,
    last_valid_game: Vec<u8>,
}

impl Clone for Backing {
    /// A read handle is reopened at the same place; a write handle's copy
    /// discards what it is given; a zip entry's reader is its own state
    /// over the shared, positionally read pk3. A file that cannot be
    /// reopened is a free handle in the copy.
    fn clone(&self) -> Backing {
        match self {
            Backing::None => Backing::None,
            Backing::Zip(r) => Backing::Zip(r.clone()),
            Backing::Discard(n) => Backing::Discard(*n),
            Backing::Write(w) => {
                let mut f = w.get_ref();
                Backing::Discard(f.stream_position().unwrap_or(0) + w.buffer().len() as u64)
            }
            Backing::Read(r, path) => {
                let Ok(mut f) = File::open(os(path)) else { return Backing::None };
                let mut at = r.get_ref();
                let pos = at.stream_position().unwrap_or(0).saturating_sub(r.buffer().len() as u64);
                let _ = f.seek(SeekFrom::Start(pos));
                Backing::Read(BufReader::new(f), path.clone())
            }
        }
    }
}

impl Clone for FsState {
    /// Every field a copy; the packs too, because each keeps what it has
    /// referenced (their zips, which are read by position, stay shared)
    fn clone(&self) -> FsState {
        FsState {
            gamedir: self.gamedir.clone(),
            searchpaths: self
                .searchpaths
                .iter()
                .map(|s| match s {
                    SearchPath::Pack(p) => SearchPath::Pack(Rc::new(Pack::clone(p))),
                    SearchPath::Dir(d) => SearchPath::Dir(d.clone()),
                })
                .collect(),
            pack_files: self.pack_files,
            fake_chksum: self.fake_chksum,
            checksum_feed: self.checksum_feed,
            fsh: self.fsh.clone(),
            reordered: self.reordered,
            server_paks: self.server_paks.clone(),
            server_referenced_paks: self.server_referenced_paks.clone(),
            server_referenced_pak_names: self.server_referenced_pak_names.clone(),
            last_valid_base: self.last_valid_base.clone(),
            last_valid_game: self.last_valid_game.clone(),
        }
    }
}

q3shared::global!(static FS: FsState = FsState {
    gamedir: Vec::new(),
    searchpaths: Vec::new(),
    pack_files: 0,
    fake_chksum: 0,
    checksum_feed: 0,
    fsh: [EMPTY_HANDLE; MAX_FILE_HANDLES + 1],
    reordered: false,
    server_paks: Vec::new(),
    server_referenced_paks: Vec::new(),
    server_referenced_pak_names: Vec::new(),
    last_valid_base: Vec::new(),
    last_valid_game: Vec::new(),
};);

/// The state, for one step. Nearly everything here can print, and
/// Com_Printf writes qconsole.log through FS_Write, so a guard is a
/// temporary or a short local, never held across a print or a call out
/// (and never in an `if let` / `match` scrutinee).
fn st() -> Entered<'static, FsState> {
    FS.enter()
}

/// fs_gamedir: the game directory written to, which VM_Create picks a
/// native module by as id's Sys_LoadDll did through FS_BuildOSPath
pub(crate) fn game_dir() -> CString {
    CString::new(st().gamedir.clone()).unwrap_or_default()
}

// productId: This file is copyright 1999 Id Software, and may not be
// duplicated except during a licensed installation of the full commercial
// version of Quake 3:Arena
static fs_scrambledProductId: [u8; 152] = [
    220, 129, 255, 108, 244, 163, 171, 55, 133, 65, 199, 36, 140, 222, 53, 99, 65, 171, 175, 232, 236, 193, 210, 250,
    169, 104, 231, 231, 21, 201, 170, 208, 135, 175, 130, 136, 85, 215, 71, 23, 96, 32, 96, 83, 44, 240, 219, 138, 184,
    215, 73, 27, 196, 247, 55, 139, 148, 68, 78, 203, 213, 238, 139, 23, 45, 205, 118, 186, 236, 230, 231, 107, 212, 1,
    10, 98, 30, 20, 116, 180, 216, 248, 166, 35, 45, 22, 215, 229, 35, 116, 250, 167, 117, 3, 57, 55, 201, 229, 218,
    222, 128, 12, 141, 149, 32, 110, 168, 215, 184, 53, 31, 147, 62, 12, 138, 67, 132, 54, 125, 6, 221, 148, 140, 4,
    21, 44, 198, 3, 126, 12, 100, 236, 61, 42, 44, 251, 15, 135, 14, 134, 89, 92, 177, 246, 152, 106, 124, 78, 118, 80,
    28, 42,
];

// ---- what the platform and the engine provide ----

fn sys_list_files(dir: &CStr, ext: &CStr, filter: Option<&CStr>, wantsubs: bool) -> Vec<CString> {
    crate::host::platform().list_files(dir, Some(ext), filter, wantsubs)
}

fn clear_sound() {
    (crate::host::hooks().clear_sound_buffer)()
}

fn filter_path(filter: &CStr, name: &CStr) -> bool {
    Com_FilterPath(filter, name, 0) != 0
}

// ---- small helpers ----

fn pr(msg: &str) {
    com_printf(&CString::new(msg.replace('\0', "")).unwrap_or_default());
}

fn dpr(msg: &str) {
    com_dprintf(&CString::new(msg.replace('\0', "")).unwrap_or_default());
}

fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn cstring(b: &[u8]) -> CString {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    CString::new(&b[..end]).unwrap_or_default()
}

fn os(b: &[u8]) -> &Path {
    Path::new(OsStr::from_bytes(b))
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || hay.windows(needle.len()).any(|w| w == needle)
}

/// Q_stricmp( s + l - strlen(ext), ext ) == 0, where a name shorter than
/// the extension never matches.
fn ends_with_ci(s: &[u8], ext: &[u8]) -> bool {
    s.len() >= ext.len() && s[s.len() - ext.len()..].eq_ignore_ascii_case(ext)
}

/// Q_strcat into a buffer of `size` bytes: never past size - 1 characters.
fn q_strcat(buf: &mut Vec<u8>, s: &[u8], size: usize) {
    let room = (size - 1).saturating_sub(buf.len());
    buf.extend_from_slice(&s[..s.len().min(room)]);
}

fn check_init() -> ComResult<()> {
    let empty = st().searchpaths.is_empty();
    if empty {
        return com_err!(ERR_FATAL, c!("Filesystem call made without initialization\n"));
    }
    Ok(())
}

/// fsh's index for a handle, or an ERR_DROP for one the C would index past
/// the array.
fn fh_index(f: FileHandle) -> ComResult<usize> {
    if f < 0 || f as usize > MAX_FILE_HANDLES {
        return com_err!(ERR_DROP, c!("FS: bad file handle %d\n"), f);
    }
    Ok(f as usize)
}

/// FS_FileForHandle: the handle's file, not a zip entry's.
fn file_for_handle(fs: &mut FsState, f: FileHandle) -> ComResult<&mut Backing> {
    if f < 0 || f > MAX_FILE_HANDLES as c_int {
        return com_err!(ERR_DROP, c!("FS_FileForHandle: out of reange"));
    }
    let h = &mut fs.fsh[f as usize];
    match &mut h.file {
        Backing::Zip(_) => com_err!(ERR_DROP, c!("FS_FileForHandle: can't get FILE on zip file")),
        Backing::None => com_err!(ERR_DROP, c!("FS_FileForHandle: NULL")),
        b => Ok(b),
    }
}

pub fn FS_Initialized() -> bool {
    !st().searchpaths.is_empty()
}

fn pak_is_pure(pack: &Pack) -> bool {
    let fs = st();
    if !fs.server_paks.is_empty() {
        return fs.server_paks.contains(&pack.checksum);
    }
    true
}

fn hash_file_name(fname: &[u8], hash_size: c_int) -> usize {
    let mut hash: c_long = 0;
    for (i, &b) in fname.iter().enumerate() {
        let mut letter = b.to_ascii_lowercase() as c_char;
        if letter == b'.' as c_char {
            break;
        }
        if letter == b'\\' as c_char {
            letter = b'/' as c_char;
        }
        hash = hash.wrapping_add((letter as c_long).wrapping_mul(i as c_long + 119));
    }
    hash = hash ^ (hash >> 10) ^ (hash >> 20);
    (hash & (hash_size as c_long - 1)) as usize
}

/// The first free handle (0 is never one), or an ERR_DROP.
fn handle_for_file() -> ComResult<usize> {
    let slot = st().fsh[1..MAX_FILE_HANDLES].iter().position(|h| matches!(h.file, Backing::None));
    match slot {
        Some(i) => Ok(i + 1),
        None => com_err!(ERR_DROP, c!("FS_HandleForFile: none free")),
    }
}

/// Puts an opened file into a free handle and returns it.
fn install(file: Backing, name: &[u8]) -> ComResult<FileHandle> {
    let slot = handle_for_file()?;
    let mut fs = st();
    fs.fsh[slot] = FileHandleData {
        file,
        handle_sync: false,
        unbuffered: false,
        file_size: 0,
        streamed: false,
        name: name[..name.len().min(MAX_ZPATH - 1)].to_vec(),
    };
    Ok(slot as FileHandle)
}

/// The length of a file, leaving its position where it was.
fn stream_len<S: Seek>(s: &mut S) -> c_int {
    let pos = s.stream_position().unwrap_or(0);
    let end = s.seek(SeekFrom::End(0)).unwrap_or(0);
    let _ = s.seek(SeekFrom::Start(pos));
    end as c_int
}


pub fn FS_ForceFlush(f: FileHandle) -> ComResult<()> {
    let mut fs = st();
    file_for_handle(&mut fs, f)?;
    let h = &mut fs.fsh[f as usize];
    h.unbuffered = true;
    if let Backing::Write(w) = &mut h.file {
        let _ = w.flush();
    }
    Ok(())
}


/// FS_BuildOSPath: base + "/" + game + "/" + qpath with the separators
/// made /, each part cut as Com_sprintf cuts at MAX_OSPATH. An empty `game`
/// is the game directory.
pub fn FS_BuildOSPath(base: &CStr, game: &CStr, qpath: &CStr) -> CString {
    build_ospath(base.to_bytes(), game.to_bytes(), qpath.to_bytes())
}

fn build_ospath(base: &[u8], game: &[u8], qpath: &[u8]) -> CString {
    let gamedir;
    let game = if game.is_empty() {
        gamedir = st().gamedir.clone();
        &gamedir[..]
    } else {
        game
    };
    let mut temp = Vec::with_capacity(game.len() + qpath.len() + 2);
    temp.push(b'/');
    temp.extend_from_slice(game);
    temp.push(b'/');
    temp.extend_from_slice(qpath);
    temp.truncate(MAX_OSPATH - 1);
    for b in temp.iter_mut() {
        if *b == b'\\' {
            *b = b'/';
        }
    }
    let mut out = base.to_vec();
    out.extend_from_slice(&temp);
    out.truncate(MAX_OSPATH - 1);
    cstring(&out)
}

/// Creates the directories above a file; true if the path was refused.
fn create_path(os_path: &[u8]) -> bool {
    if contains(os_path, b"..") || contains(os_path, b"::") {
        pr(&format!("WARNING: refusing to create relative path \"{}\"\n", lossy(os_path)));
        return true;
    }
    for (i, &b) in os_path.iter().enumerate().skip(1) {
        if b == b'/' {
            let _ = std::fs::create_dir(os(&os_path[..i]));
        }
    }
    false
}

fn copy_file(from: &[u8], to: &[u8]) -> ComResult<()> {
    pr(&format!("copy {} to {}\n", lossy(from), lossy(to)));
    let Ok(buf) = std::fs::read(os(from)) else {
        return Ok(());
    };
    if create_path(to) {
        return Ok(());
    }
    let Ok(mut f) = File::create(os(to)) else {
        return Ok(());
    };
    if f.write_all(&buf).is_err() {
        return com_err!(ERR_FATAL, c!("Short write in FS_Copyfiles()\n"));
    }
    Ok(())
}

fn rename_or_copy(from: &[u8], to: &[u8]) -> ComResult<()> {
    if std::fs::rename(os(from), os(to)).is_err() {
        copy_file(from, to)?;
        let _ = std::fs::remove_file(os(from));
    }
    Ok(())
}

fn homepath() -> CString {
    fs_homepath.get().string()
}

fn basepath() -> CString {
    fs_basepath.get().string()
}

pub fn FS_FileExists(file: &CStr) -> bool {
    let testpath = FS_BuildOSPath(&homepath(), c"", file);
    File::open(os(testpath.to_bytes())).is_ok()
}

/// The OS path of a file under a base path, with no trailing slash.
fn sv_path(base: &CStr, file: &CStr) -> Vec<u8> {
    let mut p = FS_BuildOSPath(base, file, c"").into_bytes();
    p.pop();
    p
}

pub fn FS_SV_FileExists(file: &CStr) -> bool {
    File::open(os(&sv_path(&homepath(), file))).is_ok()
}

/// A new file for writing at `os_path` in a handle; 0 if it can't be made.
fn open_for_write(os_path: &[u8], name: &[u8], append: bool) -> ComResult<FileHandle> {
    let f = if append {
        std::fs::OpenOptions::new().append(true).create(true).open(os(os_path))
    } else {
        File::create(os(os_path))
    };
    match f {
        Ok(f) => install(Backing::Write(BufWriter::new(f)), name),
        Err(_) => Ok(0),
    }
}

pub fn FS_SV_FOpenFileWrite(filename: &CStr) -> ComResult<FileHandle> {
    check_init()?;
    let os_path = sv_path(&homepath(), filename);
    if fs_debug.get().integer() != 0 {
        pr(&format!("FS_SV_FOpenFileWrite: {}\n", lossy(&os_path)));
    }
    if create_path(&os_path) {
        return Ok(0);
    }
    dpr(&format!("writing to: {}\n", lossy(&os_path)));
    open_for_write(&os_path, filename.to_bytes(), false)
}

/// The file length and its handle (0 and 0 if there is none).
pub fn FS_SV_FOpenFileRead(filename: &CStr) -> ComResult<(c_int, FileHandle)> {
    check_init()?;
    handle_for_file()?;
    clear_sound();

    let mut os_path = sv_path(&homepath(), filename);
    if fs_debug.get().integer() != 0 {
        pr(&format!("FS_SV_FOpenFileRead (fs_homepath): {}\n", lossy(&os_path)));
    }
    let mut file = File::open(os(&os_path)).ok();
    if file.is_none() && !homepath().to_bytes().eq_ignore_ascii_case(basepath().to_bytes()) {
        os_path = sv_path(&basepath(), filename);
        if fs_debug.get().integer() != 0 {
            pr(&format!("FS_SV_FOpenFileRead (fs_basepath): {}\n", lossy(&os_path)));
        }
        file = File::open(os(&os_path)).ok();
    }
    let Some(mut file) = file else {
        return Ok((0, 0));
    };
    let len = stream_len(&mut file);
    let f = install(Backing::Read(BufReader::new(file), os_path.clone()), filename.to_bytes())?;
    Ok((len, f))
}

pub fn FS_SV_Rename(from: &CStr, to: &CStr) -> ComResult<()> {
    check_init()?;
    clear_sound();
    let from_os = sv_path(&homepath(), from);
    let to_os = sv_path(&homepath(), to);
    if fs_debug.get().integer() != 0 {
        pr(&format!("FS_SV_Rename: {} --> {}\n", lossy(&from_os), lossy(&to_os)));
    }
    rename_or_copy(&from_os, &to_os)
}


pub fn FS_FCloseFile(f: FileHandle) -> ComResult<()> {
    check_init()?;
    let i = fh_index(f)?;
    let old = std::mem::replace(&mut st().fsh[i], EMPTY_HANDLE);
    drop(old);
    Ok(())
}

/// The files an engine has open for writing (the log, a demo being
/// recorded, the journal), by handle: what a copy of the engine does not
/// hold (its handles discard), and what the engine put back to a copy
/// takes over with [`FS_GiveWriters`].
pub struct Writers(Vec<(usize, FileHandleData)>);

/// Takes the open write handles out of this engine (flushing them): it is
/// about to be replaced by an earlier copy of itself.
pub fn FS_TakeWriters() -> Writers {
    let mut fs = st();
    let mut out = Vec::new();
    for (i, h) in fs.fsh.iter_mut().enumerate() {
        if let Backing::Write(w) = &mut h.file {
            let _ = w.flush();
            let pos = w.get_mut().stream_position().unwrap_or(0);
            let data = std::mem::replace(h, FileHandleData { file: Backing::Discard(pos), ..EMPTY_HANDLE });
            out.push((i, data));
        }
    }
    Writers(out)
}

/// Gives the write handles of the engine that was replaced to this copy of
/// an earlier state, to the handles it holds as discards of the same names:
/// its log goes on where it was. The rest are dropped (closed).
pub fn FS_GiveWriters(w: Writers) {
    let mut fs = st();
    for (i, data) in w.0 {
        let same = matches!(fs.fsh[i].file, Backing::Discard(_)) && fs.fsh[i].name == data.name;
        if same {
            fs.fsh[i].file = data.file;
            fs.fsh[i].unbuffered = data.unbuffered;
            fs.fsh[i].handle_sync = data.handle_sync;
        }
    }
}

pub fn FS_FOpenFileWrite(filename: &CStr) -> ComResult<FileHandle> {
    check_init()?;
    let os_path = FS_BuildOSPath(&homepath(), c"", filename);
    if fs_debug.get().integer() != 0 {
        pr(&format!("FS_FOpenFileWrite: {}\n", lossy(os_path.to_bytes())));
    }
    if create_path(os_path.to_bytes()) {
        return Ok(0);
    }
    open_for_write(os_path.to_bytes(), filename.to_bytes(), false)
}

pub fn FS_FOpenFileAppend(filename: &CStr) -> ComResult<FileHandle> {
    check_init()?;
    clear_sound();
    let os_path = FS_BuildOSPath(&homepath(), c"", filename);
    if fs_debug.get().integer() != 0 {
        pr(&format!("FS_FOpenFileAppend: {}\n", lossy(os_path.to_bytes())));
    }
    if create_path(os_path.to_bytes()) {
        return Ok(0);
    }
    open_for_write(os_path.to_bytes(), filename.to_bytes(), true)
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

/// A name's characters as the C reads them (char is signed), then its NUL.
fn chars_nul(s: &[u8], i: usize) -> c_int {
    s.get(i).map_or(0, |&b| b as c_char as c_int)
}

fn filename_compare(s1: &[u8], s2: &[u8]) -> c_int {
    let mut i = 0;
    loop {
        let c1 = fold(chars_nul(s1, i));
        let c2 = fold(chars_nul(s2, i));
        i += 1;
        if c1 != c2 {
            return -1;
        }
        if c1 == 0 {
            return 0;
        }
    }
}

pub fn FS_FilenameCompare(s1: &CStr, s2: &CStr) -> c_int {
    filename_compare(s1.to_bytes(), s2.to_bytes())
}

fn path_cmp(s1: &[u8], s2: &[u8]) -> c_int {
    let mut i = 0;
    loop {
        let c1 = fold(chars_nul(s1, i));
        let c2 = fold(chars_nul(s2, i));
        i += 1;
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

pub fn FS_PathCmp(s1: &CStr, s2: &CStr) -> c_int {
    path_cmp(s1.to_bytes(), s2.to_bytes())
}

/// Whether `string` holds `substring` with every character shifted.
fn shifted_str_str(string: &[u8], substring: &[u8], shift: u8) -> bool {
    let shifted: Vec<u8> = substring.iter().map(|&b| b.wrapping_add(shift)).collect();
    contains(string, &shifted)
}

/// The suffixes a pak hit can have without making the pak referenced.
fn general_ref(filename: &[u8]) -> bool {
    [&b".shader"[..], b".txt", b".cfg", b".config"].iter().all(|e| !ends_with_ci(filename, e))
        && !contains(filename, b"levelshots")
        && [&b".bot"[..], b".arena", b".menu"].iter().all(|e| !ends_with_ci(filename, e))
}

/// Not a file a restricted or pure client may take from a directory.
fn not_dir_allowed(filename: &[u8], demo_ext: &[u8]) -> bool {
    [&b".cfg"[..], b".menu", b".game", demo_ext, b".dat"].iter().all(|e| !ends_with_ci(filename, e))
}

/// Opens a file for reading from the search path: its length (-1 if there
/// is none) and its handle (0 if there is none).
pub fn FS_FOpenFileRead(filename: &CStr, unique_file: c_int) -> ComResult<(c_int, FileHandle)> {
    check_init()?;
    // every pk3 read is unique now
    let _ = unique_file;

    let mut name = filename.to_bytes();
    let demo_ext = format!(".dm_{}", PROTOCOL_VERSION).into_bytes();
    if name.first().is_some_and(|&b| b == b'/' || b == b'\\') {
        name = &name[1..];
    }
    if contains(name, b"..") || contains(name, b"::") {
        return Ok((-1, 0));
    }
    if com_fullyInitialized.load(Relaxed) && contains(name, b"q3key") {
        return Ok((-1, 0));
    }
    handle_for_file()?;

    let paths = st().searchpaths.clone();
    for sp in &paths {
        match sp {
            SearchPath::Pack(pak) => {
                let hash = hash_file_name(name, pak.hash_size);
                if pak.bucket_empty(hash) {
                    continue;
                }
                if !pak_is_pure(pak) {
                    continue;
                }
                let Some(index) = pak.find(hash, name) else {
                    continue;
                };
                let mut referenced = pak.referenced.get();
                if referenced & FS_GENERAL_REF == 0 && general_ref(name) {
                    referenced |= FS_GENERAL_REF;
                }
                // qagame.qvm, cgame.qvm and ui.qvm, shifted
                if referenced & FS_QAGAME_REF == 0 && shifted_str_str(name, b"dTZT`X!di`", 13) {
                    referenced |= FS_QAGAME_REF;
                }
                if referenced & FS_CGAME_REF == 0 && shifted_str_str(name, b"\\`Zf^'jof", 7) {
                    referenced |= FS_CGAME_REF;
                }
                if referenced & FS_UI_REF == 0 && shifted_str_str(name, b"pd)lqh", 5) {
                    referenced |= FS_UI_REF;
                }
                pak.referenced.set(referenced);

                let f = install(Backing::Zip(pak.zip.open_entry(index)), name)?;
                if fs_debug.get().integer() != 0 {
                    pr(&format!(
                        "FS_FOpenFileRead: {} (found in '{}')\n",
                        lossy(name),
                        lossy(pak.pak_filename.to_bytes())
                    ));
                }
                return Ok((pak.zip.entries[index].uncompressed_size as c_int, f));
            }
            SearchPath::Dir(dir) => {
                let restricted = fs_restrict.get().integer() != 0 || !st().server_paks.is_empty();
                if restricted && not_dir_allowed(name, &demo_ext) {
                    continue;
                }
                let netpath = build_ospath(dir.path.to_bytes(), dir.gamedir.to_bytes(), name);
                let Ok(mut file) = File::open(os(netpath.to_bytes())) else {
                    continue;
                };
                if not_dir_allowed(name, &demo_ext) {
                    // q_shared.h's random() macro, truncated to int
                    let r = ((c_rand() & 0x7fff) as f32 / 0x7fff as f32) as c_int;
                    st().fake_chksum = r;
                }
                let len = stream_len(&mut file);
                let f = install(Backing::Read(BufReader::new(file), netpath.to_bytes().to_vec()), name)?;
                if fs_debug.get().integer() != 0 {
                    pr(&format!(
                        "FS_FOpenFileRead: {} (found in '{}/{}')\n",
                        lossy(name),
                        lossy(dir.path.to_bytes()),
                        lossy(dir.gamedir.to_bytes())
                    ));
                }
                return Ok((len, f));
            }
        }
    }

    dpr(&format!("Can't find {}\n", lossy(name)));
    Ok((-1, 0))
}

/// A read of a handle's file: until the buffer is full, or the file gives
/// nothing twice. A file open for writing gives nothing.
fn read_backing(b: &mut Backing, buf: &mut [u8]) -> c_int {
    match b {
        Backing::Zip(r) => r.read(buf),
        Backing::Read(r, _) => {
            let len = buf.len();
            let mut done = 0;
            let mut tries = 0;
            while done != len {
                let n = match r.read(&mut buf[done..]) {
                    Ok(n) => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => 0,
                };
                if n == 0 {
                    if tries == 0 {
                        tries = 1;
                    } else {
                        return done as c_int;
                    }
                }
                done += n;
            }
            len as c_int
        }
        _ => 0,
    }
}

pub fn FS_Read(buffer: &mut [u8], f: FileHandle) -> ComResult<c_int> {
    check_init()?;
    if f == 0 {
        return Ok(0);
    }
    let i = fh_index(f)?;
    let mut fs = st();
    Ok(read_backing(&mut fs.fsh[i].file, buffer))
}

pub fn FS_Write(buffer: &[u8], hnd: FileHandle) -> ComResult<c_int> {
    check_init()?;
    if hnd == 0 {
        return Ok(0);
    }
    let failed = {
        let mut fs = st();
        file_for_handle(&mut fs, hnd)?;
        let h = &mut fs.fsh[hnd as usize];
        let flush = h.handle_sync || h.unbuffered;
        let mut failed = false;
        if let Backing::Write(w) = &mut h.file {
            let mut done = 0;
            let mut tries = 0;
            while done != buffer.len() {
                let n = match w.write(&buffer[done..]) {
                    Ok(n) => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => 0,
                };
                if n == 0 {
                    if tries == 0 {
                        tries = 1;
                    } else {
                        failed = true;
                        break;
                    }
                }
                done += n;
            }
            if !failed && flush {
                let _ = w.flush();
            }
        } else if let Backing::Discard(n) = &mut h.file {
            *n += buffer.len() as u64;
        } else {
            failed = !buffer.is_empty();
        }
        failed
    };
    if failed {
        pr("FS_Write: 0 bytes written\n");
        return Ok(0);
    }
    Ok(buffer.len() as c_int)
}

/// FS_Seek on one handle's data (the streamed handle's extra seek aside).
fn seek_backing(h: &mut FileHandleData, offset: c_long, origin: c_int) -> ComResult<c_int> {
    match &mut h.file {
        Backing::Zip(r) => {
            if offset == 0 && origin == FS_SEEK_SET {
                Ok(r.rewind())
            } else if offset < 65536 {
                let mut foo = [0u8; 65536];
                r.rewind();
                let len = offset as c_int;
                if (0..65536).contains(&len) {
                    Ok(r.read(&mut foo[..len as usize]))
                } else {
                    // a huge length to the C's FS_Read, past foo: read what fits
                    Ok(r.read(&mut foo))
                }
            } else {
                com_err!(ERR_FATAL, c!("ZIP FILE FSEEK NOT YET IMPLEMENTED\n"))
            }
        }
        Backing::None => com_err!(ERR_DROP, c!("FS_FileForHandle: NULL")),
        file => {
            let pos = match origin {
                FS_SEEK_CUR => SeekFrom::Current(offset),
                FS_SEEK_END => SeekFrom::End(offset),
                FS_SEEK_SET => {
                    if offset < 0 {
                        return Ok(-1);
                    }
                    SeekFrom::Start(offset as u64)
                }
                _ => return com_err!(ERR_FATAL, c!("Bad origin in FS_Seek\n")),
            };
            let r = match file {
                Backing::Read(r, _) => r.seek(pos),
                Backing::Write(w) => w.seek(pos),
                Backing::Discard(n) => {
                    *n = match pos {
                        SeekFrom::Start(p) => p,
                        SeekFrom::Current(d) => n.saturating_add_signed(d),
                        SeekFrom::End(_) => *n,
                    };
                    Ok(*n)
                }
                _ => unreachable!(),
            };
            Ok(if r.is_ok() { 0 } else { -1 })
        }
    }
}

pub fn FS_Seek(f: FileHandle, offset: c_long, origin: c_int) -> ComResult<c_int> {
    check_init()?;
    let i = fh_index(f)?;
    let mut fs = st();
    let h = &mut fs.fsh[i];
    if h.streamed {
        // Unix's stream seek was FS_Seek itself (with an int offset), so the
        // seek below is a second one
        h.streamed = false;
        let r = seek_backing(h, offset as c_int as c_long, origin);
        h.streamed = true;
        r?;
    }
    seek_backing(h, offset, origin)
}

/// The pure checksum of the pak a file is in, if it is in one.
pub fn FS_FileIsInPAK(filename: &CStr) -> ComResult<Option<c_int>> {
    check_init()?;
    let mut name = filename.to_bytes();
    if name.first().is_some_and(|&b| b == b'/' || b == b'\\') {
        name = &name[1..];
    }
    if contains(name, b"..") || contains(name, b"::") {
        return Ok(None);
    }
    let paths = st().searchpaths.clone();
    for sp in &paths {
        if let SearchPath::Pack(pak) = sp {
            let hash = hash_file_name(name, pak.hash_size);
            if pak.bucket_empty(hash) {
                continue;
            }
            if !pak_is_pure(pak) {
                continue;
            }
            if pak.find(hash, name).is_some() {
                return Ok(Some(pak.pure_checksum));
            }
        }
    }
    Ok(None)
}

fn empty_name_check(qpath: &CStr) -> ComResult<()> {
    if qpath.to_bytes().is_empty() {
        return com_err!(ERR_FATAL, c!("FS_ReadFile with empty name\n"));
    }
    Ok(())
}

/// The whole file, or None if there is none: exactly its bytes.
pub fn FS_ReadFile(qpath: &CStr) -> ComResult<Option<Vec<u8>>> {
    check_init()?;
    empty_name_check(qpath)?;
    // a .cfg file is journaled: a replay reads it from the journal, not the
    // disk, which the recorded run may have changed since (q3config.cfg)
    if memfind(qpath.to_bytes(), b".cfg") {
        let mut err = None;
        let r = q3host::journal::config_file(qpath.to_bytes(), || match read_file_uncached(qpath) {
            Ok(r) => r,
            Err(e) => {
                err = Some(e);
                None
            }
        });
        return match err {
            Some(e) => Err(e),
            None => Ok(r),
        };
    }
    read_file_uncached(qpath)
}

fn memfind(h: &[u8], n: &[u8]) -> bool {
    h.windows(n.len()).any(|w| w == n)
}

fn read_file_uncached(qpath: &CStr) -> ComResult<Option<Vec<u8>>> {
    let (len, h) = FS_FOpenFileRead(qpath, 0)?;
    if h == 0 {
        return Ok(None);
    }
    let mut buf = vec![0u8; len.max(0) as usize];
    let n = FS_Read(&mut buf, h)?;
    buf.truncate(n.max(0) as usize);
    FS_FCloseFile(h)?;
    Ok(Some(buf))
}

/// A file's length without reading it, or -1 if there is none (the C's
/// FS_ReadFile with no buffer).
pub fn FS_FileSize(qpath: &CStr) -> ComResult<c_int> {
    check_init()?;
    empty_name_check(qpath)?;
    let (len, h) = FS_FOpenFileRead(qpath, 0)?;
    if h == 0 {
        return Ok(-1);
    }
    FS_FCloseFile(h)?;
    Ok(len)
}

pub fn FS_WriteFile(qpath: &CStr, buffer: &[u8]) -> ComResult<()> {
    check_init()?;
    let f = FS_FOpenFileWrite(qpath)?;
    if f == 0 {
        pr(&format!("Failed to open {}\n", lossy(qpath.to_bytes())));
        return Ok(());
    }
    FS_Write(buffer, f)?;
    FS_FCloseFile(f)?;
    Ok(())
}

fn load_zip_file(zipfile: &CStr, basename: &CStr, gamename: &CStr) -> Option<Rc<Pack>> {
    let zip = Zip::open(zipfile)?;
    let number_entry = zip.number_entry;
    {
        let mut fs = st();
        fs.pack_files = fs.pack_files.wrapping_add(number_entry as c_int);
    }

    let mut i: c_int = 1;
    while i <= MAX_FILEHASH_SIZE {
        if i as usize > number_entry {
            break;
        }
        i <<= 1;
    }

    // the CRCs of the entries with data, for the checksums
    let crcs: Vec<u8> =
        zip.entries.iter().filter(|e| e.uncompressed_size > 0).flat_map(|e| e.crc.to_le_bytes()).collect();
    let checksum_feed = st().checksum_feed;

    let mut basename = basename.to_bytes()[..basename.to_bytes().len().min(MAX_OSPATH - 1)].to_vec();
    let bl = basename.len();
    if bl > 4 && basename[bl - 4..].eq_ignore_ascii_case(b".pk3") {
        basename.truncate(bl - 4);
    }
    let zb = zipfile.to_bytes();
    let mut pack = Pack {
        pak_filename: cstring(&zb[..zb.len().min(MAX_OSPATH - 1)]),
        pak_basename: cstring(&basename),
        pak_gamename: gamename.to_owned(),
        zip,
        checksum: block_checksum(&[&crcs]) as c_int,
        pure_checksum: block_checksum(&[&checksum_feed.to_le_bytes(), &crcs]) as c_int,
        numfiles: number_entry as c_int,
        referenced: Cell::new(0),
        hash_size: i,
        files: Vec::with_capacity(number_entry),
        hash_table: vec![Vec::new(); i as usize],
    };

    for index in 0..pack.zip.entries.len() {
        // a C string: up to a NUL, lowercased as Q_strlwr does
        let stored = &pack.zip.entries[index].name;
        let mut name: Vec<u8> = stored.iter().copied().take_while(|&b| b != 0).collect();
        name.make_ascii_lowercase();
        let name = CString::new(name).unwrap_or_default();
        let hash = hash_file_name(name.to_bytes(), pack.hash_size);
        pack.hash_table[hash].push(pack.files.len());
        pack.files.push(FileInPack { name, index });
    }
    Some(Rc::new(pack))
}

/// FS_ReturnPath: the length of a name up to its last separator, and the
/// number of separators.
fn return_path(zname: &[u8]) -> (c_int, c_int) {
    let mut newdep = 0;
    let mut len = 0;
    for (at, &b) in zname.iter().enumerate() {
        if b == b'/' || b == b'\\' {
            len = at;
            newdep += 1;
        }
    }
    (len as c_int, newdep)
}

fn add_file_to_list(list: &mut Vec<CString>, name: &[u8]) {
    if list.len() == MAX_FOUND_FILES - 1 {
        return;
    }
    if list.iter().any(|l| l.to_bytes().eq_ignore_ascii_case(name)) {
        return;
    }
    list.push(cstring(name));
}

pub fn FS_ListFilteredFiles(path: &CStr, extension: &CStr, filter: Option<&CStr>) -> ComResult<Vec<CString>> {
    check_init()?;
    let pathb = path.to_bytes();
    let mut path_length = pathb.len();
    if path_length > 0 && (pathb[path_length - 1] == b'\\' || pathb[path_length - 1] == b'/') {
        path_length -= 1;
    }
    let ext = extension.to_bytes();
    // FS_ReturnPath's depth, without its copy into a 256-byte buffer
    // (which a path of MAX_ZPATH characters or more overflows in the C)
    let path_depth = pathb.iter().filter(|&&b| b == b'/' || b == b'\\').count() as c_int;

    let mut list: Vec<CString> = Vec::new();
    let paths = st().searchpaths.clone();
    for sp in &paths {
        match sp {
            SearchPath::Pack(pak) => {
                if !pak_is_pure(pak) {
                    continue;
                }
                // the entries the central directory could read
                for f in &pak.files {
                    let name = f.name.to_bytes();
                    if let Some(filter) = filter {
                        if !filter_path(filter, &f.name) {
                            continue;
                        }
                        add_file_to_list(&mut list, name);
                    } else {
                        let (zpath_len, depth) = return_path(name);
                        if depth - path_depth > 2
                            || path_length as c_int > zpath_len
                            || Q_stricmpn(&f.name, path, path_length as c_int) != 0
                        {
                            continue;
                        }
                        if name.len() < ext.len() || !name[name.len() - ext.len()..].eq_ignore_ascii_case(ext) {
                            continue;
                        }
                        let mut temp = path_length;
                        if path_length != 0 {
                            temp += 1;
                        }
                        add_file_to_list(&mut list, name.get(temp..).unwrap_or(&[]));
                    }
                }
            }
            SearchPath::Dir(dir) => {
                let restricted = fs_restrict.get().integer() != 0 || !st().server_paks.is_empty();
                if restricted {
                    continue;
                }
                let netpath = FS_BuildOSPath(&dir.path, &dir.gamedir, path);
                for name in sys_list_files(&netpath, extension, filter, false) {
                    add_file_to_list(&mut list, name.to_bytes());
                }
            }
        }
    }
    Ok(list)
}

pub fn FS_ListFiles(path: &CStr, extension: &CStr) -> ComResult<Vec<CString>> {
    FS_ListFilteredFiles(path, extension, None)
}

/// Writes a name and its NUL at `at` in a list buffer.
fn put_string(buf: &mut [c_char], at: usize, s: &[u8]) {
    for (d, &b) in buf[at..at + s.len()].iter_mut().zip(s) {
        *d = b as c_char;
    }
    buf[at + s.len()] = 0;
}

/// The names in `listbuf`, each with its NUL; the count that fit.
pub fn FS_GetFileList(path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> ComResult<c_int> {
    if let Some(b) = listbuf.first_mut() {
        *b = 0;
    }
    if path.to_bytes().eq_ignore_ascii_case(b"$modlist") {
        return FS_GetModList(listbuf);
    }
    let files = FS_ListFiles(path, extension)?;
    let bufsize = listbuf.len() as c_int;
    let mut n_files = files.len() as c_int;
    let mut n_total: c_int = 0;
    let mut at = 0usize;
    for (i, name) in files.iter().enumerate() {
        let n_len = name.to_bytes().len() as c_int + 1;
        if n_total + n_len + 1 < bufsize {
            put_string(listbuf, at, name.to_bytes());
            at += n_len as usize;
            n_total += n_len;
        } else {
            n_files = i as c_int;
            break;
        }
    }
    Ok(n_files)
}

/// Whether a directory under the base or home path holds a .pk3.
fn has_paks(base: &CStr, name: &CStr) -> bool {
    let path = FS_BuildOSPath(base, name, c"");
    !sys_list_files(&path, c".pk3", None, false).is_empty()
}

/// The mods: each directory name and its description, in `listbuf`.
pub fn FS_GetModList(listbuf: &mut [c_char]) -> ComResult<c_int> {
    let bufsize = listbuf.len() as c_int;
    let mut n_mods = 0;
    let mut n_total: c_int = 0;
    let mut at = 0usize;
    if let Some(b) = listbuf.first_mut() {
        *b = 0;
    }

    let mut p_files = sys_list_files(&homepath(), c"", None, true);
    p_files.extend(sys_list_files(&basepath(), c"", None, true));

    for i in 0..p_files.len() {
        let name = &p_files[i];
        if p_files[..i].iter().any(|p| p.to_bytes().eq_ignore_ascii_case(name.to_bytes())) {
            continue;
        }
        let nb = name.to_bytes();
        if nb.eq_ignore_ascii_case(b"baseq3") || nb.first() == Some(&b'.') {
            continue;
        }
        if !(has_paks(&basepath(), name) || has_paks(&homepath(), name)) {
            continue;
        }
        let n_len = nb.len() as c_int + 1;
        let desc_path = cstring(&[nb, b"/description.txt"].concat());
        let (n_desc_len, desc_handle) = FS_SV_FOpenFileRead(&desc_path)?;
        let mut desc: Vec<u8> = nb.to_vec();
        if desc_handle != 0 {
            if n_desc_len > 0 {
                let mut text = [0u8; 48];
                let n = FS_Read(&mut text, desc_handle)?;
                let text = &text[..n.max(0) as usize];
                desc = text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())].to_vec();
            }
            FS_FCloseFile(desc_handle)?;
        }
        let n_desc_len = desc.len() as c_int + 1;
        if n_total + n_len + 1 + n_desc_len + 1 < bufsize {
            put_string(listbuf, at, nb);
            at += n_len as usize;
            put_string(listbuf, at, &desc);
            at += n_desc_len as usize;
            n_total += n_len + n_desc_len;
            n_mods += 1;
        } else {
            break;
        }
    }
    Ok(n_mods)
}

fn FS_Dir_f() -> ComResult<()> {
    let argc = Cmd_Argc();
    if !(2..=3).contains(&argc) {
        pr("usage: dir <directory> [extension]\n");
        return Ok(());
    }
    let path = Cmd_Argv(1);
    let extension = if argc == 2 { CString::default() } else { Cmd_Argv(2) };
    pr(&format!("Directory of {} {}\n", lossy(path.to_bytes()), lossy(extension.to_bytes())));
    pr("---------------\n");
    for name in FS_ListFiles(&path, &extension)? {
        pr(&format!("{}\n", lossy(name.to_bytes())));
    }
    Ok(())
}

/// \ and : become /, up to the string's NUL.
pub fn FS_ConvertPath(s: &mut [c_char]) {
    for c in s.iter_mut().take_while(|c| **c != 0) {
        if *c == b'\\' as c_char || *c == b':' as c_char {
            *c = b'/' as c_char;
        }
    }
}

/// The stable sort the C's insertion made: FS_PathCmp order.
pub fn FS_SortFileList(filelist: &mut [CString]) {
    filelist.sort_by(|a, b| path_cmp(a.to_bytes(), b.to_bytes()).cmp(&0));
}

fn FS_NewDir_f() -> ComResult<()> {
    if Cmd_Argc() < 2 {
        pr("usage: fdir <filter>\n");
        pr("example: fdir *q3dm*.bsp\n");
        return Ok(());
    }
    let filter = Cmd_Argv(1);
    pr("---------------\n");
    let mut dirnames = FS_ListFilteredFiles(c"", c"", Some(&filter))?;
    FS_SortFileList(&mut dirnames);
    for name in &dirnames {
        let mut b = name.as_bytes_with_nul().iter().map(|&c| c as c_char).collect::<Vec<_>>();
        FS_ConvertPath(&mut b);
        let b: Vec<u8> = b.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
        pr(&format!("{}\n", lossy(&b)));
    }
    pr(&format!("{} files listed\n", dirnames.len()));
    Ok(())
}

fn FS_Path_f() -> ComResult<()> {
    pr("Current search path:\n");
    let paths = st().searchpaths.clone();
    let pure_list = !st().server_paks.is_empty();
    for sp in &paths {
        match sp {
            SearchPath::Pack(p) => {
                pr(&format!("{} ({} files)\n", lossy(p.pak_filename.to_bytes()), p.numfiles));
                if pure_list {
                    if !pak_is_pure(p) {
                        pr("    not on the pure list\n");
                    } else {
                        pr("    on the pure list\n");
                    }
                }
            }
            SearchPath::Dir(d) => {
                pr(&format!("{}/{}\n", lossy(d.path.to_bytes()), lossy(d.gamedir.to_bytes())));
            }
        }
    }
    pr("\n");
    let open: Vec<(usize, Vec<u8>)> = {
        let fs = st();
        (1..MAX_FILE_HANDLES)
            .filter(|&i| !matches!(fs.fsh[i].file, Backing::None))
            .map(|i| (i, fs.fsh[i].name.clone()))
            .collect()
    };
    for (i, name) in open {
        pr(&format!("handle {}: {}\n", i, lossy(&name)));
    }
    Ok(())
}

fn FS_TouchFile_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        pr("Usage: touchFile <file>\n");
        return Ok(());
    }
    let (_, f) = FS_FOpenFileRead(&Cmd_Argv(1), 0)?;
    if f != 0 {
        FS_FCloseFile(f)?;
    }
    Ok(())
}

fn add_game_directory(path: &CStr, dir: &CStr) {
    {
        let fs = st();
        for sp in &fs.searchpaths {
            if let SearchPath::Dir(d) = sp {
                if d.path.to_bytes().eq_ignore_ascii_case(path.to_bytes())
                    && d.gamedir.to_bytes().eq_ignore_ascii_case(dir.to_bytes())
                {
                    return;
                }
            }
        }
    }

    {
        let mut fs = st();
        fs.gamedir = dir.to_bytes()[..dir.to_bytes().len().min(MAX_OSPATH - 1)].to_vec();
        let d = Directory { path: path.to_owned(), gamedir: dir.to_owned() };
        fs.searchpaths.insert(0, SearchPath::Dir(Rc::new(d)));
    }

    let mut pakfile = FS_BuildOSPath(path, dir, c"").into_bytes();
    pakfile.pop();
    let pakfile = cstring(&pakfile);
    let mut sorted = sys_list_files(&pakfile, c".pk3", None, false);
    sorted.truncate(MAX_PAKFILES);
    FS_SortFileList(&mut sorted);

    for name in &sorted {
        let pakfile = FS_BuildOSPath(path, dir, name);
        let Some(pak) = load_zip_file(&pakfile, name, dir) else {
            continue;
        };
        st().searchpaths.insert(0, SearchPath::Pack(pak));
    }
}

pub fn FS_idPak(pak: &CStr, base: &CStr) -> bool {
    (0..NUM_ID_PAKS).any(|i| {
        let id = format!("{}/pak{}", lossy(base.to_bytes()), i);
        filename_compare(pak.to_bytes(), id.as_bytes()) == 0
    })
}

/// The referenced paks the client lacks: their names in a download string
/// ("@name.pk3@name.pk3" with the checksum in the local name if a file by
/// that name exists) or a list of lines, cut to `len` bytes; None if it
/// needs none.
pub fn FS_ComparePaks(len: usize, dlstring: bool) -> Option<CString> {
    let (sums, names) = {
        let fs = st();
        (fs.server_referenced_paks.clone(), fs.server_referenced_pak_names.clone())
    };
    if sums.is_empty() {
        return None;
    }
    let paks: Vec<c_int> = st()
        .searchpaths
        .iter()
        .filter_map(|sp| if let SearchPath::Pack(p) = sp { Some(p.checksum) } else { None })
        .collect();
    let mut needed: Vec<u8> = Vec::new();
    for (i, &sum) in sums.iter().enumerate() {
        // more checksums than names leaves a NULL name, which the C passes
        // to FS_idPak and crashes on; here it is skipped as the C meant to
        let Some(name) = names.get(i) else {
            continue;
        };
        if FS_idPak(name, BASEGAME) || FS_idPak(name, c"missionpack") {
            continue;
        }
        let havepak = paks.contains(&sum);
        let nb = name.to_bytes();
        if !havepak && !nb.is_empty() {
            let local = FS_SV_FileExists(&cstring(&[nb, b".pk3"].concat()));
            if dlstring {
                q_strcat(&mut needed, b"@", len);
                q_strcat(&mut needed, nb, len);
                q_strcat(&mut needed, b".pk3", len);
                q_strcat(&mut needed, b"@", len);
                if local {
                    q_strcat(&mut needed, format!("{}.{:08x}.pk3", lossy(nb), sum as u32).as_bytes(), len);
                } else {
                    q_strcat(&mut needed, nb, len);
                    q_strcat(&mut needed, b".pk3", len);
                }
            } else {
                q_strcat(&mut needed, nb, len);
                q_strcat(&mut needed, b".pk3", len);
                if local {
                    q_strcat(&mut needed, b" (local file exists with wrong checksum)", len);
                }
                q_strcat(&mut needed, b"\n", len);
            }
        }
    }
    if needed.is_empty() {
        None
    } else {
        Some(cstring(&needed))
    }
}

pub fn FS_Shutdown(_closemfp: bool) -> ComResult<()> {
    for i in 0..MAX_FILE_HANDLES {
        let open = st().fsh[i].file_size != 0;
        if open {
            FS_FCloseFile(i as FileHandle)?;
        }
    }
    // dropping a pack closes its file
    let old = std::mem::take(&mut st().searchpaths);
    drop(old);
    Cmd_RemoveCommand(c"path");
    Cmd_RemoveCommand(c"dir");
    Cmd_RemoveCommand(c"fdir");
    Cmd_RemoveCommand(c"touchFile");
    Ok(())
}

fn reorder_pure_paks() {
    let mut fs = st();
    if fs.server_paks.is_empty() {
        return;
    }
    fs.reordered = false;
    // each pure pak in turn moves to the front, after the ones moved before
    let mut insert = 0;
    let server_paks = fs.server_paks.clone();
    for sum in server_paks {
        let found = fs.searchpaths[insert..]
            .iter()
            .position(|s| matches!(s, SearchPath::Pack(p) if p.checksum == sum));
        if let Some(k) = found {
            fs.reordered = true;
            let s = fs.searchpaths.remove(insert + k);
            fs.searchpaths.insert(insert, s);
            insert += 1;
        }
    }
}

fn add_three(game: &CStr) {
    let base = basepath();
    let home = homepath();
    if !base.to_bytes().is_empty() {
        add_game_directory(&base, game);
    }
    if !home.to_bytes().is_empty() && !home.to_bytes().eq_ignore_ascii_case(base.to_bytes()) {
        add_game_directory(&home, game);
    }
}

fn startup(game_name: &CStr) -> ComResult<()> {
    pr("----- FS_Startup -----\n");

    fs_debug.set(Some(Cvar_Get(c"fs_debug", c"0", 0)?));
    fs_basepath.set(Some(Cvar_Get(c"fs_basepath", &crate::host::platform().default_install_path(), CVAR_INIT)?));
    fs_basegame.set(Some(Cvar_Get(c"fs_basegame", c"", CVAR_INIT)?));
    let mut home_path = crate::host::platform().default_home_path();
    if home_path.to_bytes().is_empty() {
        home_path = basepath();
    }
    fs_homepath.set(Some(Cvar_Get(c"fs_homepath", &home_path, CVAR_INIT)?));
    fs_gamedirvar.set(Some(Cvar_Get(c"fs_game", c"", CVAR_INIT | CVAR_SYSTEMINFO)?));
    fs_restrict.set(Some(Cvar_Get(c"fs_restrict", c"", CVAR_INIT)?));

    // the base path as add_three adds it, then home only if it differs from
    // a non-empty base path
    let base = basepath();
    let home = homepath();
    if !base.to_bytes().is_empty() {
        add_game_directory(&base, game_name);
    }
    if !base.to_bytes().is_empty() && !home.to_bytes().eq_ignore_ascii_case(base.to_bytes()) {
        add_game_directory(&home, game_name);
    }

    let basegame = fs_basegame.get().string();
    if !basegame.to_bytes().is_empty()
        && game_name.to_bytes().eq_ignore_ascii_case(BASEGAME.to_bytes())
        && !basegame.to_bytes().eq_ignore_ascii_case(game_name.to_bytes())
    {
        add_three(&basegame);
    }
    let gamedir = fs_gamedirvar.get().string();
    if !gamedir.to_bytes().is_empty()
        && game_name.to_bytes().eq_ignore_ascii_case(BASEGAME.to_bytes())
        && !gamedir.to_bytes().eq_ignore_ascii_case(game_name.to_bytes())
    {
        add_three(&gamedir);
    }

    Com_ReadCDKey(c"baseq3")?;
    let fs_game = Cvar_Get(c"fs_game", c"", CVAR_INIT | CVAR_SYSTEMINFO)?.string();
    if !fs_game.to_bytes().is_empty() {
        Com_AppendCDKey(&fs_game)?;
    }

    Cmd_AddCommand(c"path", FS_Path_f);
    Cmd_AddCommand(c"dir", FS_Dir_f);
    Cmd_AddCommand(c"fdir", FS_NewDir_f);
    Cmd_AddCommand(c"touchFile", FS_TouchFile_f);

    reorder_pure_paks();
    FS_Path_f()?;
    fs_gamedirvar.get().set_modified(false);
    pr("----------------------\n");
    let pack_files = st().pack_files;
    pr(&format!("{} files in pk3 files\n", pack_files));
    Ok(())
}

fn set_restrictions() -> ComResult<()> {
    if fs_restrict.get().integer() == 0 {
        if let Some(product_id) = FS_ReadFile(c"productid.txt")? {
            let mut seed: c_int = 5000;
            let mut i = 0;
            // the C reads on past a shorter file's terminator while it
            // matches; the terminator never matches a scrambled byte here
            while i < fs_scrambledProductId.len() {
                match product_id.get(i) {
                    Some(&b) if (fs_scrambledProductId[i] as c_int ^ (seed & 255)) == b as c_char as c_int => {}
                    _ => break,
                }
                seed = seed.wrapping_mul(69069).wrapping_add(1);
                i += 1;
            }
            if i == fs_scrambledProductId.len() {
                return Ok(());
            }
            return com_err!(ERR_FATAL, c!("Invalid product identification"));
        }
    }
    Cvar_Set(c"fs_restrict", c"1")?;
    pr("\nRunning in restricted demo mode.\n\n");
    FS_Shutdown(false)?;
    startup(DEMOGAME)?;
    let paths = st().searchpaths.clone();
    for sp in &paths {
        if let SearchPath::Pack(p) = sp {
            if (p.checksum as c_uint ^ 0x02261994) != (DEMO_PAK_CHECKSUM ^ 0x02261994) {
                return com_err!(ERR_FATAL, c!("Corrupted pak0.pk3: %u"), p.checksum as c_uint);
            }
        }
    }
    Ok(())
}

/// The packs of the search path, in order.
fn packs() -> Vec<Rc<Pack>> {
    st().searchpaths.iter().filter_map(|sp| if let SearchPath::Pack(p) = sp { Some(p.clone()) } else { None }).collect()
}

/// "%i " of each pack's value, for the checksum lists.
fn pak_sums(take: impl Fn(&Pack) -> Option<c_int>) -> CString {
    let mut info = Vec::new();
    for p in packs() {
        if let Some(v) = take(&p) {
            q_strcat(&mut info, format!("{} ", v).as_bytes(), BIG_INFO_STRING);
        }
    }
    cstring(&info)
}

pub fn FS_LoadedPakChecksums() -> CString {
    pak_sums(|p| Some(p.checksum))
}

pub fn FS_LoadedPakNames() -> CString {
    let mut info = Vec::new();
    for p in packs() {
        if !info.is_empty() {
            q_strcat(&mut info, b" ", BIG_INFO_STRING);
        }
        q_strcat(&mut info, p.pak_basename.to_bytes(), BIG_INFO_STRING);
    }
    cstring(&info)
}

pub fn FS_LoadedPakPureChecksums() -> CString {
    pak_sums(|p| Some(p.pure_checksum))
}

fn not_basegame(p: &Pack) -> bool {
    Q_stricmpn(&p.pak_gamename, BASEGAME, BASEGAME.to_bytes().len() as c_int) != 0
}

pub fn FS_ReferencedPakChecksums() -> CString {
    pak_sums(|p| (p.referenced.get() != 0 || not_basegame(p)).then_some(p.checksum))
}

pub fn FS_ReferencedPakPureChecksums() -> CString {
    let mut info: Vec<u8> = Vec::new();
    let mut checksum = st().checksum_feed;
    let fake_chksum = st().fake_chksum;
    let mut num_paks: c_int = 0;
    let mut n_flags = FS_CGAME_REF;
    let packs = packs();
    while n_flags != 0 {
        if n_flags & FS_GENERAL_REF != 0 {
            // add a delimiter between must haves and general refs; it has
            // room past a full string
            info.extend_from_slice(b"@ ");
        }
        for p in &packs {
            if p.referenced.get() & n_flags != 0 {
                q_strcat(&mut info, format!("{} ", p.pure_checksum).as_bytes(), BIG_INFO_STRING);
                if n_flags & (FS_CGAME_REF | FS_UI_REF) != 0 {
                    break;
                }
                checksum ^= p.pure_checksum;
                num_paks += 1;
            }
        }
        if fake_chksum != 0 {
            q_strcat(&mut info, format!("{} ", fake_chksum).as_bytes(), BIG_INFO_STRING);
        }
        n_flags >>= 1;
    }
    checksum ^= num_paks;
    q_strcat(&mut info, format!("{} ", checksum).as_bytes(), BIG_INFO_STRING);
    cstring(&info)
}

pub fn FS_ReferencedPakNames() -> CString {
    let mut info = Vec::new();
    for p in packs() {
        if !info.is_empty() {
            q_strcat(&mut info, b" ", BIG_INFO_STRING);
        }
        if p.referenced.get() != 0 || not_basegame(&p) {
            q_strcat(&mut info, p.pak_gamename.to_bytes(), BIG_INFO_STRING);
            q_strcat(&mut info, b"/", BIG_INFO_STRING);
            q_strcat(&mut info, p.pak_basename.to_bytes(), BIG_INFO_STRING);
        }
    }
    cstring(&info)
}

pub fn FS_ClearPakReferences(mut flags: c_int) {
    if flags == 0 {
        flags = -1;
    }
    for p in packs() {
        p.referenced.set(p.referenced.get() & !flags);
    }
}

/// The checksums a server sent, tokenized.
fn tokenize_sums(pak_sums: &CStr) -> Vec<c_int> {
    Cmd_TokenizeString(pak_sums);
    let c = (Cmd_Argc().max(0) as usize).min(MAX_SEARCH_PATHS);
    (0..c).map(|i| c_atoi(&Cmd_Argv(i as c_int))).collect()
}

pub fn FS_PureServerSetLoadedPaks(pak_sums: &CStr, _pak_names: &CStr) -> ComResult<()> {
    let sums = tokenize_sums(pak_sums);
    let pure = !sums.is_empty();
    st().server_paks = sums;
    if pure {
        dpr("Connected to a pure server.\n");
    } else {
        let (reordered, feed) = {
            let fs = st();
            (fs.reordered, fs.checksum_feed)
        };
        if reordered {
            dpr("FS search reorder is required\n");
            FS_Restart(feed)?;
        }
    }
    // the C keeps the names too, and never reads them
    Ok(())
}

pub fn FS_PureServerSetReferencedPaks(pak_sums: &CStr, pak_names: &CStr) {
    let sums = tokenize_sums(pak_sums);
    st().server_referenced_paks = sums;
    let mut names = Vec::new();
    if !pak_names.to_bytes().is_empty() {
        Cmd_TokenizeString(pak_names);
        let d = (Cmd_Argc().max(0) as usize).min(MAX_SEARCH_PATHS);
        names = (0..d).map(|i| Cmd_Argv(i as c_int)).collect();
    }
    st().server_referenced_pak_names = names;
}

pub fn FS_InitFilesystem() -> ComResult<()> {
    Com_StartupVariable(Some(c"fs_basepath"))?;
    Com_StartupVariable(Some(c"fs_homepath"))?;
    Com_StartupVariable(Some(c"fs_game"))?;
    Com_StartupVariable(Some(c"fs_restrict"))?;

    startup(BASEGAME)?;
    set_restrictions()?;
    if FS_FileSize(c"default.cfg")? <= 0 {
        return com_err!(ERR_FATAL, c!("Couldn't load default.cfg"));
    }
    let base = basepath().into_bytes();
    let game = fs_gamedirvar.get().string().into_bytes();
    let mut fs = st();
    fs.last_valid_base = base;
    fs.last_valid_game = game;
    Ok(())
}

pub fn FS_Restart(checksum_feed: c_int) -> ComResult<()> {
    FS_Shutdown(false)?;
    st().checksum_feed = checksum_feed;
    FS_ClearPakReferences(0);
    startup(BASEGAME)?;
    set_restrictions()?;

    if FS_FileSize(c"default.cfg")? <= 0 {
        let (last_base, last_game) = {
            let fs = st();
            (fs.last_valid_base.clone(), fs.last_valid_game.clone())
        };
        if !last_base.is_empty() {
            FS_PureServerSetLoadedPaks(c"", c"")?;
            Cvar_Set(c"fs_basepath", &cstring(&last_base))?;
            Cvar_Set(c"fs_gamedirvar", &cstring(&last_game))?;
            {
                let mut fs = st();
                fs.last_valid_base.clear();
                fs.last_valid_game.clear();
            }
            Cvar_Set(c"fs_restrict", c"0")?;
            FS_Restart(checksum_feed)?;
            return com_err!(ERR_DROP, c!("Invalid game folder\n"));
        }
        return com_err!(ERR_FATAL, c!("Couldn't load default.cfg"));
    }

    let last_game = st().last_valid_game.clone();
    let game = fs_gamedirvar.get().string();
    if !game.to_bytes().eq_ignore_ascii_case(&last_game) && Com_SafeMode() == 0 {
        Cbuf_AddText(c"exec q3config.cfg\n");
    }
    let base = basepath().into_bytes();
    let mut fs = st();
    fs.last_valid_base = base;
    fs.last_valid_game = game.into_bytes();
    Ok(())
}

pub fn FS_ConditionalRestart(checksum_feed: c_int) -> ComResult<bool> {
    let feed = st().checksum_feed;
    if fs_gamedirvar.get().modified() || checksum_feed != feed {
        FS_Restart(checksum_feed)?;
        return Ok(true);
    }
    Ok(false)
}

/// Opens a file by mode: its length (-1 if a read finds none; 0 for a file
/// opened for writing, -1 if that fails) and its handle.
pub fn FS_FOpenFileByMode(qpath: &CStr, mode: fsMode_t) -> ComResult<(c_int, FileHandle)> {
    let mut sync = false;
    let (r, f) = match mode {
        FS_READ => FS_FOpenFileRead(qpath, 1)?,
        FS_WRITE => {
            let f = FS_FOpenFileWrite(qpath)?;
            (if f == 0 { -1 } else { 0 }, f)
        }
        FS_APPEND_SYNC | FS_APPEND => {
            sync = mode == FS_APPEND_SYNC;
            let f = FS_FOpenFileAppend(qpath)?;
            (if f == 0 { -1 } else { 0 }, f)
        }
        _ => return com_err!(ERR_FATAL, c!("FSH_FOpenFile: bad mode")),
    };
    if f != 0 {
        let mut fs = st();
        let h = &mut fs.fsh[fh_index(f)?];
        h.file_size = r;
        h.streamed = mode == FS_READ;
        h.handle_sync = sync;
    }
    Ok((r, f))
}

pub fn FS_FTell(f: FileHandle) -> ComResult<c_int> {
    let i = fh_index(f)?;
    let mut fs = st();
    Ok(match &mut fs.fsh[i].file {
        Backing::Zip(r) => r.tell(),
        Backing::Read(r, _) => r.stream_position().unwrap_or(u64::MAX) as c_int,
        Backing::Write(w) => w.stream_position().unwrap_or(u64::MAX) as c_int,
        Backing::Discard(n) => *n as c_int,
        Backing::None => -1,
    })
}

/// Back to nothing loaded and no handles, for the differential tests.
#[cfg(test)]
pub fn reset_for_tests() -> ComResult<()> {
    if FS_Initialized() {
        FS_Shutdown(false)?;
    }
    let old: Vec<FileHandleData> = {
        let mut fs = st();
        let old = fs.fsh.iter_mut().map(|h| std::mem::replace(h, EMPTY_HANDLE)).collect();
        fs.server_paks = Vec::new();
        fs.server_referenced_paks = Vec::new();
        fs.server_referenced_pak_names = Vec::new();
        fs.reordered = false;
        fs.gamedir.clear();
        fs.pack_files = 0;
        fs.fake_chksum = 0;
        fs.checksum_feed = 0;
        fs.last_valid_base.clear();
        fs.last_valid_game.clear();
        old
    };
    drop(old);
    fs_debug.set(None);
    fs_homepath.set(None);
    fs_basepath.set(None);
    fs_basegame.set(None);
    fs_gamedirvar.set(None);
    fs_restrict.set(None);
    Ok(())
}

/// FS_Printf (fs_printf!; was fs_printf.c, a C variadic): formats into a
/// MAXPRINTMSG buffer and writes the string to the file.
pub fn fs_printf_fmt(h: FileHandle, f: q3shared::Fmt) -> ComResult<()> {
    let mut msg = [0 as c_char; 4096];
    f(&mut msg);
    let bytes: Vec<u8> = msg.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    FS_Write(&bytes, h)?;
    Ok(())
}
