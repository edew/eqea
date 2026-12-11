//! cvar.c: console variables. A fixed array of cvar_t (the VMs hold indexes
//! into it), a list in creation order (newest first) and a 256-bucket hash
//! on the lowercased name. Strings live in the zone (CopyString / Z_Free)
//! as in the C, so zone accounting is unchanged.
//!
//! The C's quirks are kept: cvar_restart clears only the first pointer of
//! a user-created cvar (`sizeof(var)`, not `sizeof(*var)`), leaving it in
//! the hash chain; `set` measures each argument from its second character.

#![allow(clippy::missing_safety_doc)] // the C callers' pointers, as in cvar.c

use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::atomic::AtomicI32;
use std::sync::atomic::Ordering::Relaxed;

use q3shared::global::Global;

use crate::cmd::{cmd_add_command, Cmd_Argc, Cmd_Argv};
use crate::common::{Com_Filter, CopyString, Z_Free, ERR_DROP, ERR_FATAL};
use crate::sys::{cvar_t, vmCvar_t};
use q3shared::libc::*;
use q3shared::q_shared::{Info_SetValueForKey, Info_SetValueForKey_Big, Q_stricmp, Q_strncpyz};
use q3shared::{c, c_ftoi};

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

pub static cvar_cheats: CvarCell = CvarCell::new();
/// What kinds of cvars changed (CVAR_USERINFO, ...); the client and the
/// server read and clear it
pub static cvar_modifiedFlags: AtomicI32 = AtomicI32::new(0);

/// cvar.c's table.
pub struct CvarState {
    /// cvar_indexes: every cvar made, in order; the VMs' handles index it
    /// and the engine's CvarRefs point into it (never moved or freed)
    indexes: [cvar_t; MAX_CVARS],
    /// cvar_numIndexes
    num: usize,
    /// cvar_vars, the list the C keeps newest first, oldest first here:
    /// indexes into `indexes`
    list: Vec<usize>,
    /// the hash chains, oldest first; a cvar_restart'ed user cvar stays in
    /// its chain with its name cleared, as in the C
    hash: [Vec<usize>; FILE_HASH_SIZE as usize],
    info: [c_char; MAX_INFO_STRING],
    info_big: [c_char; BIG_INFO_STRING],
}

static CVARS: Global<CvarState> = Global::new(CvarState {
    // SAFETY: cvar_t is a C struct of ints, floats and pointers
    indexes: unsafe { std::mem::zeroed() },
    num: 0,
    list: Vec::new(),
    hash: [const { Vec::new() }; FILE_HASH_SIZE as usize],
    info: [0; MAX_INFO_STRING],
    info_big: [0; BIG_INFO_STRING],
});

/// The table, for one step that runs nothing that comes back here.
#[inline(always)]
fn st() -> &'static mut CvarState {
    // SAFETY: each use is a short borrow inside a cvar.c entry point,
    // ended before anything that can come back in (Com_Printf, Cvar_Set2)
    unsafe { CVARS.get() }
}

impl CvarState {
    fn var(&mut self, i: usize) -> *mut cvar_t {
        &mut self.indexes[i]
    }

    /// cvar_vars in the C's order, newest first.
    fn vars(&mut self) -> Vec<*mut cvar_t> {
        let base = self.indexes.as_mut_ptr();
        // SAFETY: the list's indexes are below num
        self.list.iter().rev().map(|&i| unsafe { base.add(i) }).collect()
    }
}

/// Forget every cvar, for tests that need a fresh table. The strings go
/// back to the small zone: thousands of resets would exhaust it otherwise.
#[cfg(test)]
pub unsafe fn reset_for_tests() {
    for v in st().vars() {
        for s in [(*v).name, (*v).string, (*v).resetString, (*v).latchedString] {
            if !s.is_null() {
                Z_Free(s as *mut c_void);
            }
        }
    }
    let c = st();
    c.list.clear();
    cvar_cheats.set(None);
    cvar_modifiedFlags.store(0, Relaxed);
    c.num = 0;
    c.indexes = std::mem::zeroed();
    c.hash.iter_mut().for_each(Vec::clear);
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
    let c = st();
    let chain = &c.hash[generate_hash_value(var_name) as usize];
    match chain.iter().rev().find(|&&i| Q_stricmp(var_name, c.indexes[i].name) == 0) {
        Some(&i) => c.var(i),
        None => null_mut(),
    }
}

/// The string, value and integer of a cvar after its string changes.
unsafe fn set_string(var: *mut cvar_t, value: *const c_char) -> ComResult<()> {
    (*var).string = CopyString(value)?;
    (*var).value = atof((*var).string) as f32;
    (*var).integer = atoi((*var).string);
    Ok(())
}

#[no_mangle]
pub unsafe extern "C-unwind" fn Cvar_VariableValue(var_name: *const c_char) -> f32 {
    let var = find_var(var_name);
    if var.is_null() {
        0.0
    } else {
        (*var).value
    }
}

pub unsafe extern "C-unwind" fn Cvar_VariableIntegerValue(var_name: *const c_char) -> c_int {
    let var = find_var(var_name);
    if var.is_null() {
        0
    } else {
        (*var).integer
    }
}

pub unsafe extern "C-unwind" fn Cvar_VariableString(var_name: *const c_char) -> *mut c_char {
    let var = find_var(var_name);
    if var.is_null() {
        c!("") as *mut c_char
    } else {
        (*var).string
    }
}

pub unsafe extern "C-unwind" fn Cvar_VariableStringBuffer(
    var_name: *const c_char,
    buffer: *mut c_char,
    bufsize: c_int,
) {
    let var = find_var(var_name);
    if var.is_null() {
        *buffer = 0;
    } else {
        Q_strncpyz(buffer, (*var).string, bufsize);
    }
}

pub unsafe extern "C-unwind" fn Cvar_CommandCompletion(callback: Option<unsafe extern "C-unwind" fn(*const c_char)>) {
    let Some(f) = callback else { return };
    for cvar in st().vars() {
        f((*cvar).name);
    }
}

/// If the variable already exists, the value is not set; the flags are
/// or'ed in.
pub unsafe fn Cvar_Get(mut var_name: *const c_char, var_value: *const c_char, flags: c_int) -> ComResult<*mut cvar_t> {
    if var_name.is_null() || var_value.is_null() {
        return com_err!(ERR_FATAL, c!("Cvar_Get: NULL parameter"));
    }
    if !validate_string(var_name) {
        com_printf!(c!("invalid cvar name string: %s\n"), var_name);
        var_name = c!("BADNAME");
    }

    let var = find_var(var_name);
    if !var.is_null() {
        // if the C code is now specifying a variable that the user already
        // set a value for, take the new value as the reset value
        if (*var).flags & CVAR_USER_CREATED != 0 && flags & CVAR_USER_CREATED == 0 && *var_value != 0 {
            (*var).flags &= !CVAR_USER_CREATED;
            Z_Free((*var).resetString as *mut c_void);
            (*var).resetString = CopyString(var_value)?;
            // so that cvars the game sets as SERVERINFO get sent to clients
            cvar_modifiedFlags.fetch_or(flags, Relaxed);
        }
        (*var).flags |= flags;
        // only allow one non-empty reset string without a warning
        if *(*var).resetString == 0 {
            Z_Free((*var).resetString as *mut c_void);
            (*var).resetString = CopyString(var_value)?;
        } else if *var_value != 0 && strcmp((*var).resetString, var_value) != 0 {
            com_dprintf!(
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
            Cvar_Set2(var_name, s, QTRUE)?;
            Z_Free(s as *mut c_void);
        }
        return Ok(var);
    }

    // allocate a new cvar
    let c = st();
    if c.num >= MAX_CVARS {
        return com_err!(ERR_FATAL, c!("MAX_CVARS"));
    }
    let index = c.num;
    let var = c.var(index);
    c.num += 1;
    (*var).name = CopyString(var_name)?;
    set_string(var, var_value)?;
    (*var).modified = QTRUE;
    (*var).modificationCount = 1;
    (*var).resetString = CopyString(var_value)?;

    let c = st();
    c.list.push(index);

    (*var).flags = flags;

    c.hash[generate_hash_value(var_name) as usize].push(index);

    Ok(var)
}

pub unsafe fn Cvar_Set2(mut var_name: *const c_char, mut value: *const c_char, force: u32) -> ComResult<*mut cvar_t> {
    com_dprintf!(c!("Cvar_Set2: %s %s\n"), var_name, value);

    if !validate_string(var_name) {
        com_printf!(c!("invalid cvar name string: %s\n"), var_name);
        var_name = c!("BADNAME");
    }

    let var = find_var(var_name);
    if var.is_null() {
        if value.is_null() {
            return Ok(null_mut());
        }
        return Ok(if force == 0 {
            Cvar_Get(var_name, value, CVAR_USER_CREATED)?
        } else {
            Cvar_Get(var_name, value, 0)?
        });
    }

    if value.is_null() {
        value = (*var).resetString;
    }
    if strcmp(value, (*var).string) == 0 {
        return Ok(var);
    }
    // note what types of cvars have been modified (userinfo, archive,
    // serverinfo, systeminfo)
    cvar_modifiedFlags.fetch_or((*var).flags, Relaxed);

    if force == 0 {
        if (*var).flags & CVAR_ROM != 0 {
            com_printf!(c!("%s is read only.\n"), var_name);
            return Ok(var);
        }
        if (*var).flags & CVAR_INIT != 0 {
            com_printf!(c!("%s is write protected.\n"), var_name);
            return Ok(var);
        }
        if (*var).flags & CVAR_LATCH != 0 {
            if !(*var).latchedString.is_null() {
                if strcmp(value, (*var).latchedString) == 0 {
                    return Ok(var);
                }
                Z_Free((*var).latchedString as *mut c_void);
            } else if strcmp(value, (*var).string) == 0 {
                return Ok(var);
            }
            com_printf!(c!("%s will be changed upon restarting.\n"), var_name);
            (*var).latchedString = CopyString(value)?;
            (*var).modified = QTRUE;
            (*var).modificationCount = (*var).modificationCount.wrapping_add(1);
            return Ok(var);
        }
        if (*var).flags & CVAR_CHEAT != 0 && cvar_cheats.get().integer() == 0 {
            com_printf!(c!("%s is cheat protected.\n"), var_name);
            return Ok(var);
        }
    } else if !(*var).latchedString.is_null() {
        Z_Free((*var).latchedString as *mut c_void);
        (*var).latchedString = null_mut();
    }

    if strcmp(value, (*var).string) == 0 {
        return Ok(var); // not changed
    }

    (*var).modified = QTRUE;
    (*var).modificationCount = (*var).modificationCount.wrapping_add(1);
    Z_Free((*var).string as *mut c_void);
    set_string(var, value)?;
    Ok(var)
}

pub unsafe fn Cvar_Set(var_name: *const c_char, value: *const c_char) -> ComResult<()> {
    Cvar_Set2(var_name, value, QTRUE)?;
    Ok(())
}

pub unsafe fn Cvar_SetLatched(var_name: *const c_char, value: *const c_char) -> ComResult<()> {
    Cvar_Set2(var_name, value, 0)?;
    Ok(())
}

pub unsafe fn Cvar_SetValue(var_name: *const c_char, value: f32) -> ComResult<()> {
    let mut val = [0 as c_char; 32];
    let i = c_ftoi(value);
    if value == i as f32 {
        com_sprintf!(val.as_mut_ptr(), 32, c!("%i"), i);
    } else {
        com_sprintf!(val.as_mut_ptr(), 32, c!("%f"), value as f64);
    }
    Cvar_Set(var_name, val.as_ptr())?;
    Ok(())
}

pub unsafe fn Cvar_Reset(var_name: *const c_char) -> ComResult<()> {
    Cvar_Set2(var_name, std::ptr::null(), 0)?;
    Ok(())
}

/// Any testing variables are reset to the safe values.
pub unsafe fn Cvar_SetCheatState() -> ComResult<()> {
    for var in st().vars() {
        if (*var).flags & CVAR_CHEAT != 0 {
            // the CVAR_LATCHED|CVAR_CHEAT vars might escape the reset here
            // because of a different latchedString
            if !(*var).latchedString.is_null() {
                Z_Free((*var).latchedString as *mut c_void);
                (*var).latchedString = null_mut();
            }
            if strcmp((*var).resetString, (*var).string) != 0 {
                Cvar_Set((*var).name, (*var).resetString)?;
            }
        }
    }
    Ok(())
}

/// Variable inspection and changing from the console.
pub unsafe fn Cvar_Command() -> ComResult<u32> {
    let v = find_var(Cmd_Argv(0));
    if v.is_null() {
        return Ok(0);
    }
    if Cmd_Argc() == 1 {
        com_printf!(c!("\"%s\" is:\"%s^7\" default:\"%s^7\"\n"), (*v).name, (*v).string, (*v).resetString);
        if !(*v).latchedString.is_null() {
            com_printf!(c!("latched: \"%s\"\n"), (*v).latchedString);
        }
        return Ok(QTRUE);
    }
    // set the value if forcing isn't required
    Cvar_Set2((*v).name, Cmd_Argv(1), 0)?;
    Ok(QTRUE)
}

pub unsafe fn Cvar_Toggle_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf!(c!("usage: toggle <variable>\n"));
        return Ok(());
    }
    let v = c_ftoi(Cvar_VariableValue(Cmd_Argv(1)));
    let v = (v == 0) as c_int;
    Cvar_Set2(Cmd_Argv(1), va!(c!("%i") as *mut c_char, v), 0)?;
    Ok(())
}

/// Set and define arbitrary cvars from the console.
pub unsafe fn Cvar_Set_f() -> ComResult<()> {
    let c = Cmd_Argc();
    if c < 3 {
        com_printf!(c!("usage: set <variable> <value>\n"));
        return Ok(());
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
    Cvar_Set2(Cmd_Argv(1), combined.as_ptr(), 0)?;
    Ok(())
}

unsafe fn set_with_flag(usage: *const c_char, flag: c_int) -> ComResult<()> {
    if Cmd_Argc() != 3 {
        com_printf!(usage);
        return Ok(());
    }
    Cvar_Set_f()?;
    let v = find_var(Cmd_Argv(1));
    if v.is_null() {
        return Ok(());
    }
    (*v).flags |= flag;
    Ok(())
}

pub unsafe fn Cvar_SetU_f() -> ComResult<()> {
    set_with_flag(c!("usage: setu <variable> <value>\n"), CVAR_USERINFO)?;
    Ok(())
}

pub unsafe fn Cvar_SetS_f() -> ComResult<()> {
    set_with_flag(c!("usage: sets <variable> <value>\n"), CVAR_SERVERINFO)?;
    Ok(())
}

pub unsafe fn Cvar_SetA_f() -> ComResult<()> {
    set_with_flag(c!("usage: seta <variable> <value>\n"), CVAR_ARCHIVE)?;
    Ok(())
}

pub unsafe fn Cvar_Reset_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf!(c!("usage: reset <variable>\n"));
        return Ok(());
    }
    Cvar_Reset(Cmd_Argv(1))?;
    Ok(())
}

/// Appends "seta variable value" lines for every archived variable.
pub unsafe fn Cvar_WriteVariables(f: c_int) -> ComResult<()> {
    let mut buffer = [0 as c_char; 1024];
    for var in st().vars() {
        if Q_stricmp((*var).name, c!("cl_cdkey")) != 0 && (*var).flags & CVAR_ARCHIVE != 0 {
            // write the latched value, even if it hasn't taken effect yet
            let s = if !(*var).latchedString.is_null() { (*var).latchedString } else { (*var).string };
            com_sprintf!(buffer.as_mut_ptr(), 1024, c!("seta %s \"%s\"\n"), (*var).name, s);
            fs_printf!(f, c!("%s"), buffer.as_ptr())?;
        }
    }
    Ok(())
}

pub unsafe fn Cvar_List_f() -> ComResult<()> {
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
    for var in st().vars() {
        if match_.is_null() || Com_Filter(match_, (*var).name, 0) != 0 {
            for (flag, letter) in flags {
                com_printf!(if (*var).flags & flag != 0 { letter } else { c!(" ") });
            }
            com_printf!(c!(" %s \"%s\"\n"), (*var).name, (*var).string);
        }
        i += 1;
    }
    com_printf!(c!("\n%i total cvars\n"), i);
    com_printf!(c!("%i cvar indexes\n"), st().num as c_int);
    Ok(())
}

/// Resets all cvars to their hardcoded values.
pub unsafe fn Cvar_Restart_f() -> ComResult<()> {
    // newest first, as the C walks its list; Cvar_Set can only add (a
    // BADNAME cvar) after the ones still to visit
    let mut k = st().list.len();
    while k > 0 {
        k -= 1;
        let var = st().var(st().list[k]);
        // don't mess with rom values, or some inter-module communication
        // will get broken (com_cl_running, etc)
        if (*var).flags & (CVAR_ROM | CVAR_INIT | CVAR_NORESTART) != 0 {
            continue;
        }
        // throw out any variables the user created
        if (*var).flags & CVAR_USER_CREATED != 0 {
            st().list.remove(k);
            for s in [(*var).name, (*var).string, (*var).latchedString, (*var).resetString] {
                if !s.is_null() {
                    Z_Free(s as *mut c_void);
                }
            }
            // the C clears sizeof(var) bytes: the pointer's size, so only
            // the name; the cvar stays in its hash chain
            (*var).name = null_mut();
            continue;
        }
        Cvar_Set((*var).name, (*var).resetString)?;
    }
    Ok(())
}

pub unsafe extern "C-unwind" fn Cvar_InfoString(bit: c_int) -> *mut c_char {
    let c = st();
    let info = c.info.as_mut_ptr();
    *info = 0;
    for var in c.vars() {
        if (*var).flags & bit != 0 {
            Info_SetValueForKey(info, (*var).name, (*var).string);
        }
    }
    info
}

/// For large info strings (CS_SYSTEMINFO).
pub unsafe extern "C-unwind" fn Cvar_InfoString_Big(bit: c_int) -> *mut c_char {
    let c = st();
    let info = c.info_big.as_mut_ptr();
    *info = 0;
    for var in c.vars() {
        if (*var).flags & bit != 0 {
            Info_SetValueForKey_Big(info, (*var).name, (*var).string);
        }
    }
    info
}

pub unsafe extern "C-unwind" fn Cvar_InfoStringBuffer(bit: c_int, buff: *mut c_char, buffsize: c_int) {
    Q_strncpyz(buff, Cvar_InfoString(bit), buffsize);
}

/// Cvar_Get for the VMs, which hold an index and a copy of the value.
pub unsafe fn Cvar_Register(
    vm_cvar: *mut vmCvar_t,
    var_name: *const c_char,
    default_value: *const c_char,
    flags: c_int,
) -> ComResult<()> {
    let cv = Cvar_Get(var_name, default_value, flags)?;
    if vm_cvar.is_null() {
        return Ok(());
    }
    (*vm_cvar).handle = cv.offset_from(st().indexes.as_ptr()) as c_int;
    (*vm_cvar).modificationCount = -1;
    Cvar_Update(vm_cvar)?;
    Ok(())
}

/// Updates a VM's copy of a cvar.
pub unsafe fn Cvar_Update(vm_cvar: *mut vmCvar_t) -> ComResult<()> {
    if (*vm_cvar).handle as u32 >= st().num as u32 {
        return com_err!(ERR_DROP, c!("Cvar_Update: handle out of range"));
    }
    let cv = st().var((*vm_cvar).handle as usize);
    if (*cv).modificationCount == (*vm_cvar).modificationCount {
        return Ok(());
    }
    if (*cv).string.is_null() {
        return Ok(()); // variable might have been cleared by a cvar_restart
    }
    (*vm_cvar).modificationCount = (*cv).modificationCount;
    let len = strlen((*cv).string);
    if len + 1 > MAX_CVAR_VALUE_STRING {
        return com_err!(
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
    Ok(())
}

pub unsafe fn Cvar_Init() -> ComResult<()> {
    cvar_cheats.set(CvarRef::from_ptr(Cvar_Get(c!("sv_cheats"), c!("1"), CVAR_ROM | CVAR_SYSTEMINFO)?));
    cmd_add_command(c!("toggle"), Some(Cvar_Toggle_f));
    cmd_add_command(c!("set"), Some(Cvar_Set_f));
    cmd_add_command(c!("sets"), Some(Cvar_SetS_f));
    cmd_add_command(c!("setu"), Some(Cvar_SetU_f));
    cmd_add_command(c!("seta"), Some(Cvar_SetA_f));
    cmd_add_command(c!("reset"), Some(Cvar_Reset_f));
    cmd_add_command(c!("cvarlist"), Some(Cvar_List_f));
    cmd_add_command(c!("cvar_restart"), Some(Cvar_Restart_f));
    Ok(())
}
