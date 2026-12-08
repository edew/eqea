//! The original C botlib, built from upstream/code/botlib with this
//! branch's patches, every exported name prefixed `ref_` (src/rename.h), for
//! the q3botlib comparison tests. Not linked into the game.
//!
//! Also the test side of the botlib's interface (src/import.c): one
//! `botlib_import_t` both libraries get, logging every print, allocation
//! and file access to one output buffer, over an in-memory file system.
//! Pointers to botlib types are `*mut c_void` here; q3botlib::types has the
//! layouts.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_long, c_ulong, c_ushort, c_void};

#[repr(C)]
pub struct Layout {
    pub name: *const c_char,
    pub size: usize,
}

extern "C" {
    // import.c
    pub fn bt_default_import(import: *mut c_void);
    pub fn bt_take_output(buf: *mut c_char, size: c_int) -> c_int;
    pub fn bt_output_length() -> c_int;
    pub fn bt_out_append(s: *const c_char, n: c_int);
    pub fn bt_set_fill(byte: c_int);
    pub fn bt_log_allocs(on: c_int);
    pub fn bt_live_blocks() -> c_int;
    pub fn bt_live_bytes() -> c_int;
    pub fn bt_hunk_clear();
    pub fn bt_vfs_add(name: *const c_char, data: *const c_void, len: c_int);
    pub fn bt_vfs_get(name: *const c_char, len: *mut c_int) -> *const c_void;
    pub fn bt_vfs_remove(name: *const c_char);
    pub fn bt_open_handles() -> c_int;

    // layout.c
    pub static bt_layout: [Layout; 0];

    // be_interface.c
    pub fn ref_GetBotLibAPI(api_version: c_int, import: *mut c_void) -> *mut c_void;
    pub static mut ref_botimport: [u8; 0];
    pub static mut ref_botlibglobals: [u8; 0];
    pub static mut ref_bot_developer: c_int;

    // l_crc.c
    pub fn ref_CRC_ProcessString(data: *mut u8, length: c_int) -> c_ushort;
    pub fn ref_CRC_ContinueProcessString(crc: *mut c_ushort, data: *mut c_char, length: c_int);
    pub fn ref_CRC_Init(crc: *mut c_ushort);
    pub fn ref_CRC_ProcessByte(crc: *mut c_ushort, data: u8);
    pub fn ref_CRC_Value(crc: c_ushort) -> c_ushort;

    // l_libvar.c
    pub fn ref_LibVarStringValue(string: *mut c_char) -> f32;
    pub fn ref_LibVarDeAllocAll();
    pub fn ref_LibVarGet(name: *mut c_char) -> *mut c_void;
    pub fn ref_LibVarGetString(name: *mut c_char) -> *mut c_char;
    pub fn ref_LibVarGetValue(name: *mut c_char) -> f32;
    pub fn ref_LibVar(name: *mut c_char, value: *mut c_char) -> *mut c_void;
    pub fn ref_LibVarValue(name: *mut c_char, value: *mut c_char) -> f32;
    pub fn ref_LibVarString(name: *mut c_char, value: *mut c_char) -> *mut c_char;
    pub fn ref_LibVarSet(name: *mut c_char, value: *mut c_char);
    pub fn ref_LibVarChanged(name: *mut c_char) -> c_int;
    pub fn ref_LibVarSetNotModified(name: *mut c_char);
    pub static mut ref_libvarlist: *mut c_void;

    // l_memory.c
    pub fn ref_GetMemory(size: c_ulong) -> *mut c_void;
    pub fn ref_GetClearedMemory(size: c_ulong) -> *mut c_void;
    pub fn ref_GetHunkMemory(size: c_ulong) -> *mut c_void;
    pub fn ref_GetClearedHunkMemory(size: c_ulong) -> *mut c_void;
    pub fn ref_FreeMemory(ptr: *mut c_void);
    pub fn ref_AvailableMemory() -> c_int;

    // l_script.c
    pub fn ref_LoadScriptFile(filename: *const c_char) -> *mut c_void;
    pub fn ref_LoadScriptMemory(ptr: *mut c_char, length: c_int, name: *mut c_char) -> *mut c_void;
    pub fn ref_FreeScript(script: *mut c_void);
    pub fn ref_PS_SetBaseFolder(path: *mut c_char);
    pub fn ref_PS_ReadToken(script: *mut c_void, token: *mut c_void) -> c_int;
    pub fn ref_PS_ExpectTokenString(script: *mut c_void, string: *mut c_char) -> c_int;
    pub fn ref_PS_ExpectTokenType(script: *mut c_void, type_: c_int, subtype: c_int, token: *mut c_void) -> c_int;
    pub fn ref_PS_ExpectAnyToken(script: *mut c_void, token: *mut c_void) -> c_int;
    pub fn ref_PS_CheckTokenString(script: *mut c_void, string: *mut c_char) -> c_int;
    pub fn ref_PS_CheckTokenType(script: *mut c_void, type_: c_int, subtype: c_int, token: *mut c_void) -> c_int;
    pub fn ref_PS_SkipUntilString(script: *mut c_void, string: *mut c_char) -> c_int;
    pub fn ref_PS_UnreadLastToken(script: *mut c_void);
    pub fn ref_PS_UnreadToken(script: *mut c_void, token: *mut c_void);
    pub fn ref_PS_NextWhiteSpaceChar(script: *mut c_void) -> c_char;
    pub fn ref_PS_ReadLiteral(script: *mut c_void, token: *mut c_void) -> c_int;
    pub fn ref_StripDoubleQuotes(string: *mut c_char);
    pub fn ref_StripSingleQuotes(string: *mut c_char);
    pub fn ref_ReadSignedInt(script: *mut c_void) -> c_long;
    pub fn ref_SetScriptFlags(script: *mut c_void, flags: c_int);
    pub fn ref_GetScriptFlags(script: *mut c_void) -> c_int;
    pub fn ref_ResetScript(script: *mut c_void);
    pub fn ref_EndOfScript(script: *mut c_void) -> c_int;
    pub fn ref_NumLinesCrossed(script: *mut c_void) -> c_int;
    pub fn ref_ScriptSkipTo(script: *mut c_void, value: *mut c_char) -> c_int;
    pub fn ref_PunctuationFromNum(script: *mut c_void, num: c_int) -> *mut c_char;
    pub fn ref_SetScriptPunctuations(script: *mut c_void, p: *mut c_void);
    pub static mut ref_basefolder: [c_char; 64];
}

// ReadSignedFloat returns a long double (in st0), which Rust cannot
// declare: src/import.c's bt_ref_ReadSignedFloat stores it.
extern "C" {
    pub fn bt_ref_ReadSignedFloat(script: *mut c_void, out: *mut u8);
}

extern "C" {
    // l_precomp.c
    pub fn ref_LoadSourceFile(filename: *const c_char) -> *mut c_void;
    pub fn ref_LoadSourceMemory(ptr: *mut c_char, length: c_int, name: *mut c_char) -> *mut c_void;
    pub fn ref_FreeSource(source: *mut c_void);
    pub fn ref_PC_ReadToken(source: *mut c_void, token: *mut c_void) -> c_int;
    pub fn ref_PC_ExpectTokenString(source: *mut c_void, string: *mut c_char) -> c_int;
    pub fn ref_PC_ExpectTokenType(source: *mut c_void, type_: c_int, subtype: c_int, token: *mut c_void) -> c_int;
    pub fn ref_PC_ExpectAnyToken(source: *mut c_void, token: *mut c_void) -> c_int;
    pub fn ref_PC_CheckTokenString(source: *mut c_void, string: *mut c_char) -> c_int;
    pub fn ref_PC_CheckTokenType(source: *mut c_void, type_: c_int, subtype: c_int, token: *mut c_void) -> c_int;
    pub fn ref_PC_SkipUntilString(source: *mut c_void, string: *mut c_char) -> c_int;
    pub fn ref_PC_UnreadLastToken(source: *mut c_void);
    pub fn ref_PC_SetIncludePath(source: *mut c_void, path: *mut c_char);
    pub fn ref_PC_SetBaseFolder(path: *mut c_char);
    pub fn ref_PC_AddDefine(source: *mut c_void, string: *mut c_char) -> c_int;
    pub fn ref_PC_AddGlobalDefine(string: *mut c_char) -> c_int;
    pub fn ref_PC_RemoveGlobalDefine(name: *mut c_char) -> c_int;
    pub fn ref_PC_RemoveAllGlobalDefines();
    pub fn ref_PC_LoadSourceHandle(filename: *const c_char) -> c_int;
    pub fn ref_PC_FreeSourceHandle(handle: c_int) -> c_int;
    pub fn ref_PC_ReadTokenHandle(handle: c_int, pc_token: *mut c_void) -> c_int;
    pub fn ref_PC_SourceFileAndLine(handle: c_int, filename: *mut c_char, line: *mut c_int) -> c_int;
    pub fn ref_PC_CheckOpenSourceHandles();
    pub static mut ref_numtokens: c_int;

    // l_struct.c
    pub fn ref_ReadStructure(source: *mut c_void, def: *mut c_void, structure: *mut c_char) -> c_int;
    pub fn ref_WriteStructure(fp: *mut c_void, def: *mut c_void, structure: *mut c_char) -> c_int;
}
