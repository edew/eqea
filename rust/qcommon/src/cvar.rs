//! cvar.c: console variables. The table of cvars (the VMs hold indexes
//! into it), a list in creation order (newest first in the C, oldest first
//! here) and a 256-bucket hash on the lowercased name. Each cvar's storage
//! is a q3core `CvarSlot`, which owns its strings and replaces them
//! without leaking.
//!
//! The C's quirks are kept: cvar_restart throws a user-created cvar out of
//! the list but leaves it in its hash chain (it can no longer be found);
//! `set` measures each argument from its second character.
//!
//! The table's guard is never held across a call that can come back here
//! (printing, Cvar_Set2, command execution).

use q3shared::cvar::{CvarCell, CvarRef, CvarSlot};
use q3shared::error::ComResult;
use q3shared::global::{Entered, Global};
use q3shared::q_shared::{com_printf, Info_SetValueForKey, Info_SetValueForKey_Big, Q_stricmp, Q_strncpyz};
use q3shared::{c, c_ftoi};
use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::atomic::AtomicI32;
use std::sync::atomic::Ordering::Relaxed;

use crate::cmd::{Cmd_AddCommand, Cmd_Argc, Cmd_Argv};
use crate::common::{Com_Filter, ERR_DROP, ERR_FATAL};
use crate::sys::vmCvar_t;

const MAX_CVARS: usize = 1024;
const FILE_HASH_SIZE: usize = 256;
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

pub static cvar_cheats: CvarCell = CvarCell::new();
/// What kinds of cvars changed (CVAR_USERINFO, ...); the client and the
/// server read and clear it
pub static cvar_modifiedFlags: AtomicI32 = AtomicI32::new(0);

/// cvar.c's table.
pub struct CvarState {
    /// cvar_indexes: every cvar made, in order; the VMs' handles index it
    slots: Vec<CvarSlot>,
    /// cvar_vars, the list the C keeps newest first, oldest first here:
    /// indexes into `slots`
    list: Vec<usize>,
    /// the hash chains, oldest first; a cvar_restart'ed user cvar stays in
    /// its chain with its name cleared, as in the C
    hash: [Vec<usize>; FILE_HASH_SIZE],
}

static CVARS: Global<CvarState> =
    Global::new(CvarState { slots: Vec::new(), list: Vec::new(), hash: [const { Vec::new() }; FILE_HASH_SIZE] });

/// The table, for one step that runs nothing that comes back here.
fn st() -> Entered<'static, CvarState> {
    CVARS.enter()
}

impl CvarState {
    /// cvar_vars in the C's order, newest first.
    fn vars(&self) -> impl Iterator<Item = usize> + '_ {
        self.list.iter().rev().copied()
    }

    /// FindVar
    fn find(&self, var_name: &CStr) -> Option<usize> {
        let chain = &self.hash[generate_hash_value(var_name)];
        chain.iter().rev().copied().find(|&i| self.slots[i].name().is_some_and(|n| Q_stricmp(var_name, n) == 0))
    }
}

/// Forget every cvar, for tests that need a fresh table.
#[cfg(test)]
pub fn reset_for_tests() {
    let mut c = st();
    c.list.clear();
    c.slots.clear();
    cvar_cheats.set(None);
    cvar_modifiedFlags.store(0, Relaxed);
    c.hash.iter_mut().for_each(Vec::clear);
}

fn generate_hash_value(fname: &CStr) -> usize {
    let mut hash: c_int = 0;
    for (i, &b) in fname.to_bytes().iter().enumerate() {
        let letter = b.to_ascii_lowercase() as c_char;
        hash = hash.wrapping_add((letter as c_int).wrapping_mul(i as c_int + 119));
    }
    (hash & (FILE_HASH_SIZE as c_int - 1)) as usize
}

fn validate_string(s: &CStr) -> bool {
    !s.to_bytes().iter().any(|&b| b == b'\\' || b == b'"' || b == b';')
}

/// The pieces joined into one C string
fn cat(parts: &[&[u8]]) -> CString {
    CString::new(parts.concat()).unwrap_or_default()
}

/// The cvar called `var_name`, if any
pub fn Cvar_Find(var_name: &CStr) -> Option<CvarRef> {
    let c = st();
    c.find(var_name).map(|i| c.slots[i].var())
}

pub fn Cvar_VariableValue(var_name: &CStr) -> f32 {
    Cvar_Find(var_name).map_or(0.0, |v| v.value())
}

pub fn Cvar_VariableIntegerValue(var_name: &CStr) -> c_int {
    Cvar_Find(var_name).map_or(0, |v| v.integer())
}

pub fn Cvar_VariableString(var_name: &CStr) -> CString {
    Cvar_Find(var_name).map_or_else(CString::default, |v| v.string())
}

pub fn Cvar_VariableStringBuffer(var_name: &CStr, buffer: &mut [c_char]) {
    match Cvar_Find(var_name) {
        None => {
            if let Some(b) = buffer.first_mut() {
                *b = 0
            }
        }
        Some(v) => Q_strncpyz(buffer, &v.string()),
    }
}

/// Calls `callback` with every cvar's name, newest first.
pub fn Cvar_CommandCompletion(callback: &mut dyn FnMut(&CStr)) {
    let names: Vec<CString> = {
        let c = st();
        c.vars().filter_map(|i| c.slots[i].name().map(CStr::to_owned)).collect()
    };
    for n in &names {
        callback(n);
    }
}

/// If the variable already exists, the value is not set; the flags are
/// or'ed in.
pub fn Cvar_Get(var_name: &CStr, var_value: &CStr, flags: c_int) -> ComResult<CvarRef> {
    let mut var_name = var_name;
    if !validate_string(var_name) {
        com_printf(&cat(&[b"invalid cvar name string: ", var_name.to_bytes(), b"\n"]));
        var_name = c"BADNAME";
    }

    let found = st().find(var_name);
    if let Some(i) = found {
        let mut warn = None;
        let (var, latched) = {
            let mut c = st();
            let slot = &mut c.slots[i];
            // if the C code is now specifying a variable that the user
            // already set a value for, take the new value as the reset value
            if slot.flags() & CVAR_USER_CREATED != 0 && flags & CVAR_USER_CREATED == 0 && !var_value.is_empty() {
                slot.set_flags(slot.flags() & !CVAR_USER_CREATED);
                slot.set_reset_string(var_value);
                // so that cvars the game sets as SERVERINFO get sent to clients
                cvar_modifiedFlags.fetch_or(flags, Relaxed);
            }
            slot.set_flags(slot.flags() | flags);
            // only allow one non-empty reset string without a warning
            if slot.reset_string().is_empty() {
                slot.set_reset_string(var_value);
            } else if !var_value.is_empty() && slot.reset_string() != var_value {
                warn = Some(slot.reset_string().to_owned());
            }
            // if we have a latched string, take that value now
            (slot.var(), slot.take_latched_string())
        };
        if let Some(reset) = warn {
            q3shared::com_dprintf!(
                c!("Warning: cvar \"%s\" given initial values: \"%s\" and \"%s\"\n"),
                var_name.as_ptr(),
                reset.as_ptr(),
                var_value.as_ptr(),
            );
        }
        if let Some(s) = latched {
            // taken out above, so that Cvar_Set2 doesn't free it
            Cvar_Set2(var_name, Some(&s), true)?;
        }
        return Ok(var);
    }

    // allocate a new cvar
    let mut c = st();
    if c.slots.len() >= MAX_CVARS {
        drop(c);
        return q3shared::com_err!(ERR_FATAL, c!("MAX_CVARS"));
    }
    let index = c.slots.len();
    let slot = CvarSlot::new(var_name, var_value, flags);
    let var = slot.var();
    c.slots.push(slot);
    c.list.push(index);
    c.hash[generate_hash_value(var_name)].push(index);
    Ok(var)
}

/// Cvar_Set2's decision on an existing cvar, made while it holds the table:
/// the cvar, and what to print once the table is released.
fn set2_locked(slot: &mut CvarSlot, var_name: &CStr, value: Option<&CStr>, force: bool) -> (CvarRef, Option<CString>) {
    let var = slot.var();
    let value = value.unwrap_or(slot.reset_string()).to_owned();
    let value = value.as_c_str();
    if value == slot.string() {
        return (var, None);
    }
    // note what types of cvars have been modified (userinfo, archive,
    // serverinfo, systeminfo)
    cvar_modifiedFlags.fetch_or(slot.flags(), Relaxed);

    let flags = slot.flags();
    if !force {
        if flags & CVAR_ROM != 0 {
            return (var, Some(cat(&[var_name.to_bytes(), b" is read only.\n"])));
        }
        if flags & CVAR_INIT != 0 {
            return (var, Some(cat(&[var_name.to_bytes(), b" is write protected.\n"])));
        }
        if flags & CVAR_LATCH != 0 {
            if let Some(l) = slot.latched_string() {
                if value == l {
                    return (var, None);
                }
            } else if value == slot.string() {
                return (var, None);
            }
            slot.set_latched_string(Some(value));
            slot.mark_modified();
            return (var, Some(cat(&[var_name.to_bytes(), b" will be changed upon restarting.\n"])));
        }
        if flags & CVAR_CHEAT != 0 && cvar_cheats.get().integer() == 0 {
            return (var, Some(cat(&[var_name.to_bytes(), b" is cheat protected.\n"])));
        }
    } else {
        slot.set_latched_string(None);
    }

    if value == slot.string() {
        return (var, None); // not changed
    }
    slot.mark_modified();
    slot.set_string(value);
    (var, None)
}

/// Cvar_Set2: `None` as the value resets the cvar; a cvar that doesn't
/// exist is made (`None` when there is no value). `force` skips the ROM,
/// INIT, LATCH and CHEAT protections.
pub fn Cvar_Set2(var_name: &CStr, value: Option<&CStr>, force: bool) -> ComResult<Option<CvarRef>> {
    q3shared::com_dprintf!(c!("Cvar_Set2: %s %s\n"), var_name.as_ptr(), value.map_or(c!("(null)"), |v| v.as_ptr()));

    let mut var_name = var_name;
    if !validate_string(var_name) {
        com_printf(&cat(&[b"invalid cvar name string: ", var_name.to_bytes(), b"\n"]));
        var_name = c"BADNAME";
    }

    let found = st().find(var_name);
    let Some(i) = found else {
        let Some(value) = value else { return Ok(None) };
        return Ok(Some(Cvar_Get(var_name, value, if force { 0 } else { CVAR_USER_CREATED })?));
    };

    let (var, say) = set2_locked(&mut st().slots[i], var_name, value, force);
    if let Some(m) = say {
        com_printf(&m);
    }
    Ok(Some(var))
}

pub fn Cvar_Set(var_name: &CStr, value: &CStr) -> ComResult<()> {
    Cvar_Set2(var_name, Some(value), true)?;
    Ok(())
}

pub fn Cvar_SetLatched(var_name: &CStr, value: &CStr) -> ComResult<()> {
    Cvar_Set2(var_name, Some(value), false)?;
    Ok(())
}

pub fn Cvar_SetValue(var_name: &CStr, value: f32) -> ComResult<()> {
    let mut val = [0 as c_char; 32];
    let i = c_ftoi(value);
    // glibc's %i and %f, as the C's Com_sprintf formats them
    let n = if value == i as f32 {
        (q3shared::cfmt!(c!("%i"), i))(val.as_mut_ptr(), 31)
    } else {
        (q3shared::cfmt!(c!("%f"), value as f64))(val.as_mut_ptr(), 31)
    };
    debug_assert!(n >= 0);
    Cvar_Set(var_name, q3core::cstr_raw::cstr(&val))
}

pub fn Cvar_Reset(var_name: &CStr) -> ComResult<()> {
    Cvar_Set2(var_name, None, false)?;
    Ok(())
}

/// Any testing variables are reset to the safe values.
pub fn Cvar_SetCheatState() -> ComResult<()> {
    let indexes: Vec<usize> = st().vars().collect();
    for i in indexes {
        let reset = {
            let mut c = st();
            let slot = &mut c.slots[i];
            if slot.flags() & CVAR_CHEAT == 0 {
                continue;
            }
            // the CVAR_LATCHED|CVAR_CHEAT vars might escape the reset here
            // because of a different latchedString
            slot.set_latched_string(None);
            if slot.reset_string() == slot.string() {
                continue;
            }
            slot.name().map(|n| (n.to_owned(), slot.reset_string().to_owned()))
        };
        if let Some((name, reset)) = reset {
            Cvar_Set(&name, &reset)?;
        }
    }
    Ok(())
}

/// Variable inspection and changing from the console.
pub fn Cvar_Command() -> ComResult<bool> {
    let arg0 = Cmd_Argv(0);
    let Some(v) = Cvar_Find(&arg0) else { return Ok(false) };
    if Cmd_Argc() == 1 {
        let (name, string, reset, latched) = {
            let c = st();
            let slot = &c.slots[c.find(&arg0).unwrap_or_default()];
            (
                slot.name().unwrap_or_default().to_owned(),
                slot.string().to_owned(),
                slot.reset_string().to_owned(),
                slot.latched_string().map(CStr::to_owned),
            )
        };
        com_printf(&cat(&[b"\"", name.to_bytes(), b"\" is:\"", string.to_bytes(), b"^7\" default:\"", reset.to_bytes(), b"^7\"\n"]));
        if let Some(l) = latched {
            com_printf(&cat(&[b"latched: \"", l.to_bytes(), b"\"\n"]));
        }
        return Ok(true);
    }
    // set the value if forcing isn't required
    Cvar_Set2(v.name(), Some(&Cmd_Argv(1)), false)?;
    Ok(true)
}

pub fn Cvar_Toggle_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf(c"usage: toggle <variable>\n");
        return Ok(());
    }
    let arg1 = Cmd_Argv(1);
    let v = c_ftoi(Cvar_VariableValue(&arg1));
    let v = (v == 0) as c_int;
    Cvar_Set2(&arg1, Some(&CString::new(v.to_string()).unwrap_or_default()), false)?;
    Ok(())
}

/// Set and define arbitrary cvars from the console.
pub fn Cvar_Set_f() -> ComResult<()> {
    let argc = Cmd_Argc();
    if argc < 3 {
        com_printf(c"usage: set <variable> <value>\n");
        return Ok(());
    }
    // The C's check counts each argument one short and leaves out the
    // spaces, so it can write 2 bytes per argument past its 1024-byte
    // buffer (unreachable from a 1023-character command line). Here the
    // buffer grows to the C's result.
    let mut combined: Vec<u8> = Vec::new();
    let mut l = 0usize;
    for i in 2..argc {
        let arg = Cmd_Argv(i);
        // the C measures from the argument's second character
        let len = arg.to_bytes().len().saturating_sub(1);
        if l + len >= MAX_STRING_TOKENS - 2 {
            break;
        }
        combined.extend_from_slice(arg.to_bytes());
        if i != argc - 1 {
            combined.push(b' ');
        }
        l += len;
    }
    let combined = CString::new(combined).unwrap_or_default();
    Cvar_Set2(&Cmd_Argv(1), Some(&combined), false)?;
    Ok(())
}

fn set_with_flag(usage: &CStr, flag: c_int) -> ComResult<()> {
    if Cmd_Argc() != 3 {
        com_printf(usage);
        return Ok(());
    }
    Cvar_Set_f()?;
    let mut c = st();
    if let Some(i) = c.find(&Cmd_Argv(1)) {
        let slot = &mut c.slots[i];
        slot.set_flags(slot.flags() | flag);
    }
    Ok(())
}

pub fn Cvar_SetU_f() -> ComResult<()> {
    set_with_flag(c"usage: setu <variable> <value>\n", CVAR_USERINFO)
}

pub fn Cvar_SetS_f() -> ComResult<()> {
    set_with_flag(c"usage: sets <variable> <value>\n", CVAR_SERVERINFO)
}

pub fn Cvar_SetA_f() -> ComResult<()> {
    set_with_flag(c"usage: seta <variable> <value>\n", CVAR_ARCHIVE)
}

pub fn Cvar_Reset_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf(c"usage: reset <variable>\n");
        return Ok(());
    }
    Cvar_Reset(&Cmd_Argv(1))
}

/// Appends "seta variable value" lines for every archived variable.
pub fn Cvar_WriteVariables(f: c_int) -> ComResult<()> {
    let lines: Vec<(CString, CString)> = {
        let c = st();
        c.vars()
            .map(|i| &c.slots[i])
            .filter(|s| s.flags() & CVAR_ARCHIVE != 0)
            .filter_map(|s| {
                let name = s.name()?;
                // write the latched value, even if it hasn't taken effect yet
                (Q_stricmp(name, c"cl_cdkey") != 0)
                    .then(|| (name.to_owned(), s.latched_string().unwrap_or(s.string()).to_owned()))
            })
            .collect()
    };
    for (name, value) in lines {
        // Com_sprintf's 1024-byte buffer
        let mut line = [b"seta ".as_slice(), name.to_bytes(), b" \"", value.to_bytes(), b"\"\n"].concat();
        line.truncate(1023);
        let line = CString::new(line).unwrap_or_default();
        fs_printf!(f, c!("%s"), line.as_ptr())?;
    }
    Ok(())
}

pub fn Cvar_List_f() -> ComResult<()> {
    let match_ = (Cmd_Argc() > 1).then(|| Cmd_Argv(1));
    let flags: [(c_int, &[u8]); 7] = [
        (CVAR_SERVERINFO, b"S"),
        (CVAR_USERINFO, b"U"),
        (CVAR_ROM, b"R"),
        (CVAR_INIT, b"I"),
        (CVAR_ARCHIVE, b"A"),
        (CVAR_LATCH, b"L"),
        (CVAR_CHEAT, b"C"),
    ];
    let (rows, num) = {
        let c = st();
        let rows: Vec<(c_int, CString, CString)> = c
            .vars()
            .filter_map(|i| {
                let s = &c.slots[i];
                Some((s.flags(), s.name()?.to_owned(), s.string().to_owned()))
            })
            .collect();
        (rows, c.slots.len())
    };
    let mut i: c_int = 0;
    for (vflags, name, string) in &rows {
        if match_.as_ref().is_none_or(|m| Com_Filter(m, name, 0) != 0) {
            let mut line = Vec::new();
            for (flag, letter) in flags {
                line.extend_from_slice(if vflags & flag != 0 { letter } else { b" " });
            }
            com_printf(&cat(&[&line, b" ", name.to_bytes(), b" \"", string.to_bytes(), b"\"\n"]));
        }
        i += 1;
    }
    com_printf(&cat(&[b"\n", i.to_string().as_bytes(), b" total cvars\n"]));
    com_printf(&cat(&[num.to_string().as_bytes(), b" cvar indexes\n"]));
    Ok(())
}

/// Resets all cvars to their hardcoded values.
pub fn Cvar_Restart_f() -> ComResult<()> {
    // newest first, as the C walks its list; Cvar_Set can only add (a
    // BADNAME cvar) after the ones still to visit
    let mut k = st().list.len();
    while k > 0 {
        k -= 1;
        let reset = {
            let mut guard = st();
            let c: &mut CvarState = &mut guard;
            let i = c.list[k];
            let slot = &mut c.slots[i];
            // don't mess with rom values, or some inter-module communication
            // will get broken (com_cl_running, etc)
            if slot.flags() & (CVAR_ROM | CVAR_INIT | CVAR_NORESTART) != 0 {
                continue;
            }
            // throw out any variables the user created
            if slot.flags() & CVAR_USER_CREATED != 0 {
                slot.clear();
                c.list.remove(k);
                continue;
            }
            slot.name().map(|n| (n.to_owned(), slot.reset_string().to_owned()))
        };
        if let Some((name, reset)) = reset {
            Cvar_Set(&name, &reset)?;
        }
    }
    Ok(())
}

/// The info string of the cvars with `bit`, cut to `size` as the C's
/// Info_SetValueForKey buffers are.
fn info_string(bit: c_int, size: usize, set: fn(&mut [c_char], &CStr, &CStr)) -> CString {
    let pairs: Vec<(CString, CString)> = {
        let c = st();
        c.vars()
            .map(|i| &c.slots[i])
            .filter(|s| s.flags() & bit != 0)
            .filter_map(|s| Some((s.name()?.to_owned(), s.string().to_owned())))
            .collect()
    };
    let mut info = vec![0 as c_char; size];
    for (name, value) in &pairs {
        set(&mut info, name, value);
    }
    q3core::cstr_raw::cstr(&info).to_owned()
}

pub fn Cvar_InfoString(bit: c_int) -> CString {
    info_string(bit, MAX_INFO_STRING, Info_SetValueForKey)
}

/// For large info strings (CS_SYSTEMINFO).
pub fn Cvar_InfoString_Big(bit: c_int) -> CString {
    info_string(bit, BIG_INFO_STRING, Info_SetValueForKey_Big)
}

pub fn Cvar_InfoStringBuffer(bit: c_int, buff: &mut [c_char]) {
    Q_strncpyz(buff, &Cvar_InfoString(bit));
}

/// Cvar_Get for the VMs, which hold an index and a copy of the value.
pub fn Cvar_Register(vm_cvar: Option<&mut vmCvar_t>, var_name: &CStr, default_value: &CStr, flags: c_int) -> ComResult<()> {
    let cv = Cvar_Get(var_name, default_value, flags)?;
    let Some(vm_cvar) = vm_cvar else { return Ok(()) };
    let handle = st().slots.iter().position(|s| s.var() == cv).unwrap_or_default();
    vm_cvar.handle = handle as c_int;
    vm_cvar.modificationCount = -1;
    Cvar_Update(vm_cvar)
}

/// Updates a VM's copy of a cvar.
pub fn Cvar_Update(vm_cvar: &mut vmCvar_t) -> ComResult<()> {
    let (modification_count, string, value, integer) = {
        let c = st();
        let Some(slot) = c.slots.get(vm_cvar.handle as u32 as usize).filter(|_| vm_cvar.handle >= 0) else {
            drop(c);
            return q3shared::com_err!(ERR_DROP, c!("Cvar_Update: handle out of range"));
        };
        if slot.modification_count() == vm_cvar.modificationCount {
            return Ok(());
        }
        (slot.modification_count(), slot.string().to_owned(), slot.var().value(), slot.var().integer())
    };
    vm_cvar.modificationCount = modification_count;
    let len = string.to_bytes().len();
    if len + 1 > MAX_CVAR_VALUE_STRING {
        return q3shared::com_err!(
            ERR_DROP,
            c!("Cvar_Update: src %s length %d exceeds MAX_CVAR_VALUE_STRING"),
            string.as_ptr(),
            len as c_int,
        );
    }
    Q_strncpyz(&mut vm_cvar.string, &string);
    vm_cvar.value = value;
    vm_cvar.integer = integer;
    Ok(())
}

pub fn Cvar_Init() -> ComResult<()> {
    cvar_cheats.set(Some(Cvar_Get(c"sv_cheats", c"1", CVAR_ROM | CVAR_SYSTEMINFO)?));
    Cmd_AddCommand(c"toggle", Cvar_Toggle_f);
    Cmd_AddCommand(c"set", Cvar_Set_f);
    Cmd_AddCommand(c"sets", Cvar_SetS_f);
    Cmd_AddCommand(c"setu", Cvar_SetU_f);
    Cmd_AddCommand(c"seta", Cvar_SetA_f);
    Cmd_AddCommand(c"reset", Cvar_Reset_f);
    Cmd_AddCommand(c"cvarlist", Cvar_List_f);
    Cmd_AddCommand(c"cvar_restart", Cvar_Restart_f);
    Ok(())
}
