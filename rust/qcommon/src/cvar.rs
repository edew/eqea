//! cvar.c: console variables. A fixed array of cvar_t (the VMs hold indexes
//! into it), a list in creation order (newest first) and a 256-bucket hash
//! on the lowercased name. Strings live in the zone (CopyString / Z_Free)
//! as in the C, so zone accounting is unchanged.
//!
//! The C's quirks are kept: cvar_restart clears only the first pointer of
//! a user-created cvar (`sizeof(var)`, not `sizeof(*var)`), leaving it in
//! the hash chain; `set` measures each argument from its second character.

#![allow(clippy::missing_safety_doc)] // the C callers' pointers, as in cvar.c
#![allow(static_mut_refs)]

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{addr_of_mut, null_mut};

use q3shared::{c, c_ftoi};
use q3shared::libc::*;
use q3shared::q_shared::{com_sprintf as Com_sprintf, va_ as va, Info_SetValueForKey, Info_SetValueForKey_Big, Q_stricmp, Q_strncpyz};
use crate::common::{Com_DPrintf, Com_Error, Com_Filter, Com_Printf, CopyString, Z_Free, ERR_DROP, ERR_FATAL};
use crate::cmd::{Cmd_AddCommand, Cmd_Argc, Cmd_Argv};
use crate::files::fs_printf as FS_Printf;
use crate::sys::{cvar_t, vmCvar_t};

const MAX_CVARS: usize = 1024;
const FILE_HASH_SIZE: c_int = 256;
const MAX_STRING_TOKENS: usize = 1024;
const MAX_INFO_STRING: usize = 1024;
const BIG_INFO_STRING: usize = 8192;
const MAX_CVAR_VALUE_STRING: usize = 256;

const CVAR_ARCHIVE: c_int = 1;
const CVAR_USERINFO: c_int = 2;
const CVAR_SERVERINFO: c_int = 4;
const CVAR_SYSTEMINFO: c_int = 8;
const CVAR_INIT: c_int = 16;
const CVAR_LATCH: c_int = 32;
const CVAR_ROM: c_int = 64;
const CVAR_USER_CREATED: c_int = 128;
const CVAR_CHEAT: c_int = 512;
const CVAR_NORESTART: c_int = 1024;

const QTRUE: u32 = 1;

#[no_mangle]
pub static mut cvar_vars: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut cvar_cheats: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut cvar_modifiedFlags: c_int = 0;
#[no_mangle]
pub static mut cvar_indexes: [cvar_t; MAX_CVARS] = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut cvar_numIndexes: c_int = 0;

static mut HASH_TABLE: [*mut cvar_t; FILE_HASH_SIZE as usize] = [null_mut(); FILE_HASH_SIZE as usize];

/// Forget every cvar, for tests that need a fresh table. The strings go
/// back to the small zone: thousands of resets would exhaust it otherwise.
#[cfg(any(test, feature = "test-hooks"))]
pub unsafe fn reset_for_tests() {
    let mut v = cvar_vars;
    while !v.is_null() {
        for s in [(*v).name, (*v).string, (*v).resetString, (*v).latchedString] {
            if !s.is_null() {
                Z_Free(s as *mut c_void);
            }
        }
        v = (*v).next;
    }
    cvar_vars = null_mut();
    cvar_cheats = null_mut();
    cvar_modifiedFlags = 0;
    cvar_numIndexes = 0;
    std::ptr::write_bytes(addr_of_mut!(cvar_indexes), 0, 1);
    HASH_TABLE = [null_mut(); FILE_HASH_SIZE as usize];
}

unsafe fn generate_hash_value(fname: *const c_char) -> c_int {
    let mut hash: c_int = 0;
    let mut i: c_int = 0;
    loop {
        let ch = *fname.offset(i as isize);
        if ch == 0 {
            break;
        }
        let letter = tolower(ch as c_int) as c_char;
        hash = hash.wrapping_add((letter as c_int).wrapping_mul(i + 119));
        i += 1;
    }
    hash & (FILE_HASH_SIZE - 1)
}

unsafe fn validate_string(s: *const c_char) -> bool {
    !s.is_null()
        && strchr(s, b'\\' as c_int).is_null()
        && strchr(s, b'"' as c_int).is_null()
        && strchr(s, b';' as c_int).is_null()
}

unsafe fn find_var(var_name: *const c_char) -> *mut cvar_t {
    let mut var = HASH_TABLE[generate_hash_value(var_name) as usize];
    while !var.is_null() {
        if Q_stricmp(var_name, (*var).name) == 0 {
            return var;
        }
        var = (*var).hashNext;
    }
    null_mut()
}

/// The string, value and integer of a cvar after its string changes.
unsafe fn set_string(var: *mut cvar_t, value: *const c_char) {
    (*var).string = CopyString(value);
    (*var).value = atof((*var).string) as f32;
    (*var).integer = atoi((*var).string);
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_VariableValue(var_name: *const c_char) -> f32 {
    let var = find_var(var_name);
    if var.is_null() {
        0.0
    } else {
        (*var).value
    }
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_VariableIntegerValue(var_name: *const c_char) -> c_int {
    let var = find_var(var_name);
    if var.is_null() {
        0
    } else {
        (*var).integer
    }
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_VariableString(var_name: *const c_char) -> *mut c_char {
    let var = find_var(var_name);
    if var.is_null() {
        c!("") as *mut c_char
    } else {
        (*var).string
    }
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_VariableStringBuffer(var_name: *const c_char, buffer: *mut c_char, bufsize: c_int) {
    let var = find_var(var_name);
    if var.is_null() {
        *buffer = 0;
    } else {
        Q_strncpyz(buffer, (*var).string, bufsize);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_CommandCompletion(callback: Option<unsafe extern "C" fn(*const c_char)>) {
    let mut cvar = cvar_vars;
    while !cvar.is_null() {
        if let Some(f) = callback {
            f((*cvar).name);
        }
        cvar = (*cvar).next;
    }
}

/// If the variable already exists, the value is not set; the flags are
/// or'ed in.
#[no_mangle]
pub unsafe extern "C" fn Cvar_Get(mut var_name: *const c_char, var_value: *const c_char, flags: c_int) -> *mut cvar_t {
    if var_name.is_null() || var_value.is_null() {
        Com_Error(ERR_FATAL, c!("Cvar_Get: NULL parameter"));
    }
    if !validate_string(var_name) {
        Com_Printf(c!("invalid cvar name string: %s\n"), var_name);
        var_name = c!("BADNAME");
    }

    let var = find_var(var_name);
    if !var.is_null() {
        // if the C code is now specifying a variable that the user already
        // set a value for, take the new value as the reset value
        if (*var).flags & CVAR_USER_CREATED != 0 && flags & CVAR_USER_CREATED == 0 && *var_value != 0 {
            (*var).flags &= !CVAR_USER_CREATED;
            Z_Free((*var).resetString as *mut c_void);
            (*var).resetString = CopyString(var_value);
            // so that cvars the game sets as SERVERINFO get sent to clients
            cvar_modifiedFlags |= flags;
        }
        (*var).flags |= flags;
        // only allow one non-empty reset string without a warning
        if *(*var).resetString == 0 {
            Z_Free((*var).resetString as *mut c_void);
            (*var).resetString = CopyString(var_value);
        } else if *var_value != 0 && strcmp((*var).resetString, var_value) != 0 {
            Com_DPrintf(
                c!("Warning: cvar \"%s\" given initial values: \"%s\" and \"%s\"\n"),
                var_name,
                (*var).resetString,
                var_value,
            );
        }
        // if we have a latched string, take that value now
        if !(*var).latchedString.is_null() {
            let s = (*var).latchedString;
            (*var).latchedString = null_mut(); // otherwise Cvar_Set2 would free it
            Cvar_Set2(var_name, s, QTRUE);
            Z_Free(s as *mut c_void);
        }
        return var;
    }

    // allocate a new cvar
    if cvar_numIndexes as usize >= MAX_CVARS {
        Com_Error(ERR_FATAL, c!("MAX_CVARS"));
    }
    let var = addr_of_mut!(cvar_indexes[cvar_numIndexes as usize]);
    cvar_numIndexes += 1;
    (*var).name = CopyString(var_name);
    set_string(var, var_value);
    (*var).modified = QTRUE;
    (*var).modificationCount = 1;
    (*var).resetString = CopyString(var_value);

    (*var).next = cvar_vars;
    cvar_vars = var;

    (*var).flags = flags;

    let hash = generate_hash_value(var_name) as usize;
    (*var).hashNext = HASH_TABLE[hash];
    HASH_TABLE[hash] = var;

    var
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_Set2(mut var_name: *const c_char, mut value: *const c_char, force: u32) -> *mut cvar_t {
    Com_DPrintf(c!("Cvar_Set2: %s %s\n"), var_name, value);

    if !validate_string(var_name) {
        Com_Printf(c!("invalid cvar name string: %s\n"), var_name);
        var_name = c!("BADNAME");
    }

    let var = find_var(var_name);
    if var.is_null() {
        if value.is_null() {
            return null_mut();
        }
        return if force == 0 {
            Cvar_Get(var_name, value, CVAR_USER_CREATED)
        } else {
            Cvar_Get(var_name, value, 0)
        };
    }

    if value.is_null() {
        value = (*var).resetString;
    }
    if strcmp(value, (*var).string) == 0 {
        return var;
    }
    // note what types of cvars have been modified (userinfo, archive,
    // serverinfo, systeminfo)
    cvar_modifiedFlags |= (*var).flags;

    if force == 0 {
        if (*var).flags & CVAR_ROM != 0 {
            Com_Printf(c!("%s is read only.\n"), var_name);
            return var;
        }
        if (*var).flags & CVAR_INIT != 0 {
            Com_Printf(c!("%s is write protected.\n"), var_name);
            return var;
        }
        if (*var).flags & CVAR_LATCH != 0 {
            if !(*var).latchedString.is_null() {
                if strcmp(value, (*var).latchedString) == 0 {
                    return var;
                }
                Z_Free((*var).latchedString as *mut c_void);
            } else if strcmp(value, (*var).string) == 0 {
                return var;
            }
            Com_Printf(c!("%s will be changed upon restarting.\n"), var_name);
            (*var).latchedString = CopyString(value);
            (*var).modified = QTRUE;
            (*var).modificationCount = (*var).modificationCount.wrapping_add(1);
            return var;
        }
        if (*var).flags & CVAR_CHEAT != 0 && (*cvar_cheats).integer == 0 {
            Com_Printf(c!("%s is cheat protected.\n"), var_name);
            return var;
        }
    } else if !(*var).latchedString.is_null() {
        Z_Free((*var).latchedString as *mut c_void);
        (*var).latchedString = null_mut();
    }

    if strcmp(value, (*var).string) == 0 {
        return var; // not changed
    }

    (*var).modified = QTRUE;
    (*var).modificationCount = (*var).modificationCount.wrapping_add(1);
    Z_Free((*var).string as *mut c_void);
    set_string(var, value);
    var
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_Set(var_name: *const c_char, value: *const c_char) {
    Cvar_Set2(var_name, value, QTRUE);
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_SetLatched(var_name: *const c_char, value: *const c_char) {
    Cvar_Set2(var_name, value, 0);
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_SetValue(var_name: *const c_char, value: f32) {
    let mut val = [0 as c_char; 32];
    let i = c_ftoi(value);
    if value == i as f32 {
        Com_sprintf(val.as_mut_ptr(), 32, c!("%i"), i);
    } else {
        Com_sprintf(val.as_mut_ptr(), 32, c!("%f"), value as f64);
    }
    Cvar_Set(var_name, val.as_ptr());
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_Reset(var_name: *const c_char) {
    Cvar_Set2(var_name, std::ptr::null(), 0);
}

/// Any testing variables are reset to the safe values.
#[no_mangle]
pub unsafe extern "C" fn Cvar_SetCheatState() {
    let mut var = cvar_vars;
    while !var.is_null() {
        if (*var).flags & CVAR_CHEAT != 0 {
            // the CVAR_LATCHED|CVAR_CHEAT vars might escape the reset here
            // because of a different latchedString
            if !(*var).latchedString.is_null() {
                Z_Free((*var).latchedString as *mut c_void);
                (*var).latchedString = null_mut();
            }
            if strcmp((*var).resetString, (*var).string) != 0 {
                Cvar_Set((*var).name, (*var).resetString);
            }
        }
        var = (*var).next;
    }
}

/// Variable inspection and changing from the console.
#[no_mangle]
pub unsafe extern "C" fn Cvar_Command() -> u32 {
    let v = find_var(Cmd_Argv(0));
    if v.is_null() {
        return 0;
    }
    if Cmd_Argc() == 1 {
        Com_Printf(c!("\"%s\" is:\"%s^7\" default:\"%s^7\"\n"), (*v).name, (*v).string, (*v).resetString);
        if !(*v).latchedString.is_null() {
            Com_Printf(c!("latched: \"%s\"\n"), (*v).latchedString);
        }
        return QTRUE;
    }
    // set the value if forcing isn't required
    Cvar_Set2((*v).name, Cmd_Argv(1), 0);
    QTRUE
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_Toggle_f() {
    if Cmd_Argc() != 2 {
        Com_Printf(c!("usage: toggle <variable>\n"));
        return;
    }
    let v = c_ftoi(Cvar_VariableValue(Cmd_Argv(1)));
    let v = (v == 0) as c_int;
    Cvar_Set2(Cmd_Argv(1), va(c!("%i") as *mut c_char, v), 0);
}

/// Set and define arbitrary cvars from the console.
#[no_mangle]
pub unsafe extern "C" fn Cvar_Set_f() {
    let c = Cmd_Argc();
    if c < 3 {
        Com_Printf(c!("usage: set <variable> <value>\n"));
        return;
    }
    // The C's check counts each argument one short and leaves out the
    // spaces, so it can write 2 bytes per argument past its 1024-byte
    // buffer (unreachable from a 1023-character command line). The room
    // for that keeps the C's result without writing past the end.
    let mut combined = [0 as c_char; MAX_STRING_TOKENS * 3];
    let mut l = 0usize;
    for i in 2..c {
        // the C measures from the argument's second character
        let len = strlen(Cmd_Argv(i).add(1));
        if l + len >= MAX_STRING_TOKENS - 2 {
            break;
        }
        strcat(combined.as_mut_ptr(), Cmd_Argv(i));
        if i != c - 1 {
            strcat(combined.as_mut_ptr(), c!(" "));
        }
        l += len;
    }
    Cvar_Set2(Cmd_Argv(1), combined.as_ptr(), 0);
}

unsafe fn set_with_flag(usage: *const c_char, flag: c_int) {
    if Cmd_Argc() != 3 {
        Com_Printf(usage);
        return;
    }
    Cvar_Set_f();
    let v = find_var(Cmd_Argv(1));
    if v.is_null() {
        return;
    }
    (*v).flags |= flag;
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_SetU_f() {
    set_with_flag(c!("usage: setu <variable> <value>\n"), CVAR_USERINFO);
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_SetS_f() {
    set_with_flag(c!("usage: sets <variable> <value>\n"), CVAR_SERVERINFO);
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_SetA_f() {
    set_with_flag(c!("usage: seta <variable> <value>\n"), CVAR_ARCHIVE);
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_Reset_f() {
    if Cmd_Argc() != 2 {
        Com_Printf(c!("usage: reset <variable>\n"));
        return;
    }
    Cvar_Reset(Cmd_Argv(1));
}

/// Appends "seta variable value" lines for every archived variable.
#[no_mangle]
pub unsafe extern "C" fn Cvar_WriteVariables(f: c_int) {
    let mut buffer = [0 as c_char; 1024];
    let mut var = cvar_vars;
    while !var.is_null() {
        if Q_stricmp((*var).name, c!("cl_cdkey")) != 0 && (*var).flags & CVAR_ARCHIVE != 0 {
            // write the latched value, even if it hasn't taken effect yet
            let s = if !(*var).latchedString.is_null() { (*var).latchedString } else { (*var).string };
            Com_sprintf(buffer.as_mut_ptr(), 1024, c!("seta %s \"%s\"\n"), (*var).name, s);
            FS_Printf(f, c!("%s"), buffer.as_ptr());
        }
        var = (*var).next;
    }
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_List_f() {
    let match_ = if Cmd_Argc() > 1 { Cmd_Argv(1) } else { null_mut() };
    let flags: [(c_int, *const c_char); 7] = [
        (CVAR_SERVERINFO, c!("S")),
        (CVAR_USERINFO, c!("U")),
        (CVAR_ROM, c!("R")),
        (CVAR_INIT, c!("I")),
        (CVAR_ARCHIVE, c!("A")),
        (CVAR_LATCH, c!("L")),
        (CVAR_CHEAT, c!("C")),
    ];
    let mut i: c_int = 0;
    let mut var = cvar_vars;
    while !var.is_null() {
        if match_.is_null() || Com_Filter(match_, (*var).name, 0) != 0 {
            for (flag, letter) in flags {
                Com_Printf(if (*var).flags & flag != 0 { letter } else { c!(" ") });
            }
            Com_Printf(c!(" %s \"%s\"\n"), (*var).name, (*var).string);
        }
        var = (*var).next;
        i += 1;
    }
    Com_Printf(c!("\n%i total cvars\n"), i);
    Com_Printf(c!("%i cvar indexes\n"), cvar_numIndexes);
}

/// Resets all cvars to their hardcoded values.
#[no_mangle]
pub unsafe extern "C" fn Cvar_Restart_f() {
    let mut prev: *mut *mut cvar_t = addr_of_mut!(cvar_vars);
    loop {
        let var = *prev;
        if var.is_null() {
            break;
        }
        // don't mess with rom values, or some inter-module communication
        // will get broken (com_cl_running, etc)
        if (*var).flags & (CVAR_ROM | CVAR_INIT | CVAR_NORESTART) != 0 {
            prev = addr_of_mut!((*var).next);
            continue;
        }
        // throw out any variables the user created
        if (*var).flags & CVAR_USER_CREATED != 0 {
            *prev = (*var).next;
            for s in [(*var).name, (*var).string, (*var).latchedString, (*var).resetString] {
                if !s.is_null() {
                    Z_Free(s as *mut c_void);
                }
            }
            // the C clears sizeof(var) bytes: the pointer's size, so only
            // the name; the cvar stays in its hash chain
            std::ptr::write_bytes(var as *mut u8, 0, std::mem::size_of::<*mut cvar_t>());
            continue;
        }
        Cvar_Set((*var).name, (*var).resetString);
        prev = addr_of_mut!((*var).next);
    }
}

static mut INFO: [c_char; MAX_INFO_STRING] = [0; MAX_INFO_STRING];
static mut INFO_BIG: [c_char; BIG_INFO_STRING] = [0; BIG_INFO_STRING];

#[no_mangle]
pub unsafe extern "C" fn Cvar_InfoString(bit: c_int) -> *mut c_char {
    INFO[0] = 0;
    let mut var = cvar_vars;
    while !var.is_null() {
        if (*var).flags & bit != 0 {
            Info_SetValueForKey(INFO.as_mut_ptr(), (*var).name, (*var).string);
        }
        var = (*var).next;
    }
    INFO.as_mut_ptr()
}

/// For large info strings (CS_SYSTEMINFO).
#[no_mangle]
pub unsafe extern "C" fn Cvar_InfoString_Big(bit: c_int) -> *mut c_char {
    INFO_BIG[0] = 0;
    let mut var = cvar_vars;
    while !var.is_null() {
        if (*var).flags & bit != 0 {
            Info_SetValueForKey_Big(INFO_BIG.as_mut_ptr(), (*var).name, (*var).string);
        }
        var = (*var).next;
    }
    INFO_BIG.as_mut_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_InfoStringBuffer(bit: c_int, buff: *mut c_char, buffsize: c_int) {
    Q_strncpyz(buff, Cvar_InfoString(bit), buffsize);
}

/// Cvar_Get for the VMs, which hold an index and a copy of the value.
#[no_mangle]
pub unsafe extern "C" fn Cvar_Register(vm_cvar: *mut vmCvar_t, var_name: *const c_char, default_value: *const c_char, flags: c_int) {
    let cv = Cvar_Get(var_name, default_value, flags);
    if vm_cvar.is_null() {
        return;
    }
    (*vm_cvar).handle = cv.offset_from(addr_of_mut!(cvar_indexes) as *mut cvar_t) as c_int;
    (*vm_cvar).modificationCount = -1;
    Cvar_Update(vm_cvar);
}

/// Updates a VM's copy of a cvar.
#[no_mangle]
pub unsafe extern "C" fn Cvar_Update(vm_cvar: *mut vmCvar_t) {
    if (*vm_cvar).handle as u32 >= cvar_numIndexes as u32 {
        Com_Error(ERR_DROP, c!("Cvar_Update: handle out of range"));
    }
    let cv = addr_of_mut!(cvar_indexes[(*vm_cvar).handle as usize]);
    if (*cv).modificationCount == (*vm_cvar).modificationCount {
        return;
    }
    if (*cv).string.is_null() {
        return; // variable might have been cleared by a cvar_restart
    }
    (*vm_cvar).modificationCount = (*cv).modificationCount;
    let len = strlen((*cv).string);
    if len + 1 > MAX_CVAR_VALUE_STRING {
        Com_Error(
            ERR_DROP,
            c!("Cvar_Update: src %s length %d exceeds MAX_CVAR_VALUE_STRING"),
            (*cv).string,
            len,
            MAX_CVAR_VALUE_STRING,
        );
    }
    Q_strncpyz((*vm_cvar).string.as_mut_ptr(), (*cv).string, MAX_CVAR_VALUE_STRING as c_int);
    (*vm_cvar).value = (*cv).value;
    (*vm_cvar).integer = (*cv).integer;
}

#[no_mangle]
pub unsafe extern "C" fn Cvar_Init() {
    cvar_cheats = Cvar_Get(c!("sv_cheats"), c!("1"), CVAR_ROM | CVAR_SYSTEMINFO);
    Cmd_AddCommand(c!("toggle"), Some(Cvar_Toggle_f));
    Cmd_AddCommand(c!("set"), Some(Cvar_Set_f));
    Cmd_AddCommand(c!("sets"), Some(Cvar_SetS_f));
    Cmd_AddCommand(c!("setu"), Some(Cvar_SetU_f));
    Cmd_AddCommand(c!("seta"), Some(Cvar_SetA_f));
    Cmd_AddCommand(c!("reset"), Some(Cvar_Reset_f));
    Cmd_AddCommand(c!("cvarlist"), Some(Cvar_List_f));
    Cmd_AddCommand(c!("cvar_restart"), Some(Cvar_Restart_f));
}
