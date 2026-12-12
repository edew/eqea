//! l_libvar.c: the botlib's own variables ("libvars"), a linked list of
//! name/string/value set by the game through BotLibVarSet.
//!
//! Found in the C: `LibVarStringValue` on a string that ends in a dot
//! ("1.") adds the terminator as a digit (-48 / 10) and then steps past it,
//! reading the bytes after the string's allocation. Those are the
//! allocator's (not a digit, as a rule), which makes the C return 0; the
//! port returns 0 for a trailing dot.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::{Mutex, MutexGuard};

use crate::shared::*;

/// l_libvar.c's list (`libvarlist`), newest last (the C put it at the head;
/// names are unique, so only the lookup's result matters). A leaf of the
/// botlib, which calls nothing while it holds the lock, so a safe static
/// any code reaches; [`LibVarRef`] is an index into it.
thread_local! {
    static LIBVARS: &'static Mutex<Vec<libvar_t>> = Box::leak(Box::new(Mutex::new(Vec::new())));
}

fn libvars() -> MutexGuard<'static, Vec<libvar_t>> {
    LIBVARS.with(|l| *l).lock().unwrap_or_else(|e| e.into_inner())
}

pub fn LibVarStringValue(string: &CStr) -> f32 {
    let string = chars(string);
    let mut i = 0usize;
    let at = |i: usize| -> c_char { if i < string.len() { string[i] } else { 0 } };
    let mut dotfound: c_int = 0;
    let mut value: f32 = 0.0;

    while at(i) != 0 {
        if at(i) < ch(b'0') || at(i) > ch(b'9') {
            if dotfound != 0 || at(i) != ch(b'.') {
                return 0.0;
            } else {
                dotfound = 10;
                i += 1;
                // a dot at the end: the C reads past the terminator
                if at(i) == 0 {
                    return 0.0;
                }
            }
        }
        if dotfound != 0 {
            value += (at(i) as c_int - b'0' as c_int) as f32 / dotfound as f32;
            dotfound = dotfound.wrapping_mul(10);
        } else {
            value = (value as f64 * 10.0 + (at(i) as c_int - b'0' as c_int) as f32 as f64) as f32;
        }
        i += 1;
    }
    value
}

fn lib_var_get(var_name: &CStr, list: &[libvar_t]) -> Option<usize> {
    list.iter().rposition(|v| Q_stricmp(&v.name, var_name) == 0)
}

fn new_var(var_name: &CStr, value: &CStr) -> libvar_t {
    libvar_t {
        name: var_name.to_owned(),
        string: value.to_owned(),
        //variable is modified
        modified: qtrue as qboolean,
        value: LibVarStringValue(value),
    }
}

pub fn LibVarDeAllocAll() {
    libvars().clear();
}

pub fn LibVarGetString(var_name: &CStr) -> CString {
    let list = libvars();
    match lib_var_get(var_name, &list) {
        Some(i) => list[i].string.clone(),
        None => CString::default(),
    }
}

pub fn LibVarGetValue(var_name: &CStr) -> f32 {
    let list = libvars();
    match lib_var_get(var_name, &list) {
        Some(i) => list[i].value,
        None => 0.0,
    }
}

/// `LibVar(name, value)`: the variable, created with `value` if new
pub fn LibVar(var_name: &CStr, value: &CStr) -> LibVarRef {
    let mut list = libvars();
    if let Some(i) = lib_var_get(var_name, &list) {
        return LibVarRef(i);
    }
    list.push(new_var(var_name, value));
    LibVarRef(list.len() - 1)
}

pub fn LibVarString(var_name: &CStr, value: &CStr) -> CString {
    LibVar(var_name, value).string()
}

pub fn LibVarValue(var_name: &CStr, value: &CStr) -> f32 {
    LibVar(var_name, value).value()
}

pub fn LibVarSet(var_name: &CStr, value: &CStr) {
    let mut list = libvars();
    match lib_var_get(var_name, &list) {
        Some(i) => {
            let v = &mut list[i];
            v.string = value.to_owned();
            v.value = LibVarStringValue(value);
            v.modified = qtrue as qboolean;
        }
        None => list.push(new_var(var_name, value)),
    }
}

/// The C's `libvar_t *` a module keeps: read through the list each time,
/// as the C read through the pointer
impl LibVarRef {
    pub fn value(self) -> f32 {
        libvars()[self.0].value
    }
    pub fn string(self) -> CString {
        libvars()[self.0].string.clone()
    }
    pub fn modified(self) -> qboolean {
        libvars()[self.0].modified
    }
    pub fn set_modified(self, m: qboolean) {
        libvars()[self.0].modified = m;
    }
}
