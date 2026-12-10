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

use std::ffi::{c_char, c_int};

use crate::l_memory::{FreeMemory, GetMemory};
use crate::shared::*;

/// l_libvar.c's globals: the subsystem's state, taken from
/// [`LIBVARS`] by its entry points and passed down as the last parameter.
pub struct LibVars {
    /// list with library variables
    pub libvarlist: *mut libvar_t,
}

impl LibVars {
    pub const fn new() -> Self {
        LibVars {
            libvarlist: null_mut(),
        }
    }
}

pub static LIBVARS: q3shared::global::Global<LibVars> = q3shared::global::Global::new(LibVars::new());


pub unsafe fn LibVarStringValue(mut string: *mut c_char) -> f32 {
    let mut dotfound: c_int = 0;
    let mut value: f32 = 0.0;

    while *string != 0 {
        if *string < ch(b'0') || *string > ch(b'9') {
            if dotfound != 0 || *string != ch(b'.') {
                return 0.0;
            } else {
                dotfound = 10;
                string = string.add(1);
                // a dot at the end: the C reads past the terminator
                if *string == 0 {
                    return 0.0;
                }
            }
        }
        if dotfound != 0 {
            value += (*string as c_int - b'0' as c_int) as f32 / dotfound as f32;
            dotfound = dotfound.wrapping_mul(10);
        } else {
            value = (value as f64 * 10.0 + (*string as c_int - b'0' as c_int) as f32 as f64) as f32;
        }
        string = string.add(1);
    }
    value
}

pub(crate) unsafe fn LibVarAlloc(var_name: *mut c_char, libvars: &mut LibVars) -> *mut libvar_t {
    let v = GetMemory((std::mem::size_of::<libvar_t>() + strlen(var_name) + 1) as _) as *mut libvar_t;
    memzero(v);
    (*v).name = (v as *mut c_char).add(std::mem::size_of::<libvar_t>());
    strcpy((*v).name, var_name);
    //add the variable in the list
    (*v).next = libvars.libvarlist;
    libvars.libvarlist = v;
    v
}

pub(crate) unsafe fn LibVarDeAlloc(v: *mut libvar_t) {
    if !(*v).string.is_null() {
        FreeMemory((*v).string as _);
    }
    FreeMemory(v as _);
}

pub(crate) unsafe fn lib_var_de_alloc_all(libvars: &mut LibVars) {
    let mut v = libvars.libvarlist;
    while !v.is_null() {
        libvars.libvarlist = (*libvars.libvarlist).next;
        LibVarDeAlloc(v);
        v = libvars.libvarlist;
    }
    libvars.libvarlist = null_mut();
}

/// `lib_var_de_alloc_all` with the state from the Global: an entry to the subsystem
pub unsafe fn LibVarDeAllocAll() {
    lib_var_de_alloc_all(unsafe { crate::l_libvar::LIBVARS.get() })
}

pub(crate) unsafe fn lib_var_get(var_name: *mut c_char, libvars: &mut LibVars) -> *mut libvar_t {
    let mut v = libvars.libvarlist;
    while !v.is_null() {
        if Q_stricmp((*v).name, var_name) == 0 {
            return v;
        }
        v = (*v).next;
    }
    null_mut()
}

/// `lib_var_get` with the state from the Global: an entry to the subsystem
pub unsafe fn LibVarGet(var_name: *mut c_char) -> *mut libvar_t {
    lib_var_get(var_name, unsafe { crate::l_libvar::LIBVARS.get() })
}

pub(crate) unsafe fn lib_var_get_string(var_name: *mut c_char, libvars: &mut LibVars) -> *mut c_char {
    let v = lib_var_get(var_name, libvars);
    if !v.is_null() {
        (*v).string
    } else {
        cs!("")
    }
}

/// `lib_var_get_string` with the state from the Global: an entry to the subsystem
pub unsafe fn LibVarGetString(var_name: *mut c_char) -> *mut c_char {
    lib_var_get_string(var_name, unsafe { crate::l_libvar::LIBVARS.get() })
}

pub(crate) unsafe fn lib_var_get_value(var_name: *mut c_char, libvars: &mut LibVars) -> f32 {
    let v = lib_var_get(var_name, libvars);
    if !v.is_null() {
        (*v).value
    } else {
        0.0
    }
}

/// `lib_var_get_value` with the state from the Global: an entry to the subsystem
pub unsafe fn LibVarGetValue(var_name: *mut c_char) -> f32 {
    lib_var_get_value(var_name, unsafe { crate::l_libvar::LIBVARS.get() })
}

pub(crate) unsafe fn lib_var(var_name: *mut c_char, value: *mut c_char, libvars: &mut LibVars) -> *mut libvar_t {
    let mut v = lib_var_get(var_name, libvars);
    if !v.is_null() {
        return v;
    }
    //create new variable
    v = LibVarAlloc(var_name, libvars);
    //variable string
    (*v).string = GetMemory((strlen(value) + 1) as _) as *mut c_char;
    strcpy((*v).string, value);
    //the value
    (*v).value = LibVarStringValue((*v).string);
    //variable is modified
    (*v).modified = qtrue as qboolean;
    v
}

/// `lib_var` with the state from the Global: an entry to the subsystem
pub unsafe fn LibVar(var_name: *mut c_char, value: *mut c_char) -> *mut libvar_t {
    lib_var(var_name, value, unsafe { crate::l_libvar::LIBVARS.get() })
}

pub(crate) unsafe fn lib_var_string(var_name: *mut c_char, value: *mut c_char, libvars: &mut LibVars) -> *mut c_char {
    let v = lib_var(var_name, value, libvars);
    (*v).string
}

/// `lib_var_string` with the state from the Global: an entry to the subsystem
pub unsafe fn LibVarString(var_name: *mut c_char, value: *mut c_char) -> *mut c_char {
    lib_var_string(var_name, value, unsafe { crate::l_libvar::LIBVARS.get() })
}

pub(crate) unsafe fn lib_var_value(var_name: *mut c_char, value: *mut c_char, libvars: &mut LibVars) -> f32 {
    let v = lib_var(var_name, value, libvars);
    (*v).value
}

/// `lib_var_value` with the state from the Global: an entry to the subsystem
pub unsafe fn LibVarValue(var_name: *mut c_char, value: *mut c_char) -> f32 {
    lib_var_value(var_name, value, unsafe { crate::l_libvar::LIBVARS.get() })
}

pub(crate) unsafe fn lib_var_set(var_name: *mut c_char, value: *mut c_char, libvars: &mut LibVars) {
    let mut v = lib_var_get(var_name, libvars);
    if !v.is_null() {
        FreeMemory((*v).string as _);
    } else {
        v = LibVarAlloc(var_name, libvars);
    }
    //variable string
    (*v).string = GetMemory((strlen(value) + 1) as _) as *mut c_char;
    strcpy((*v).string, value);
    //the value
    (*v).value = LibVarStringValue((*v).string);
    //variable is modified
    (*v).modified = qtrue as qboolean;
}

/// `lib_var_set` with the state from the Global: an entry to the subsystem
pub unsafe fn LibVarSet(var_name: *mut c_char, value: *mut c_char) {
    lib_var_set(var_name, value, unsafe { crate::l_libvar::LIBVARS.get() })
}
