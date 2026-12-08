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

/// list with library variables
#[no_mangle]
pub static mut libvarlist: *mut libvar_t = null_mut();

#[no_mangle]
pub unsafe extern "C" fn LibVarStringValue(mut string: *mut c_char) -> f32 {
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

#[no_mangle]
pub unsafe extern "C" fn LibVarAlloc(var_name: *mut c_char) -> *mut libvar_t {
    let v = GetMemory((std::mem::size_of::<libvar_t>() + strlen(var_name) + 1) as _) as *mut libvar_t;
    memzero(v);
    (*v).name = (v as *mut c_char).add(std::mem::size_of::<libvar_t>());
    strcpy((*v).name, var_name);
    //add the variable in the list
    (*v).next = libvarlist;
    libvarlist = v;
    v
}

#[no_mangle]
pub unsafe extern "C" fn LibVarDeAlloc(v: *mut libvar_t) {
    if !(*v).string.is_null() {
        FreeMemory((*v).string as _);
    }
    FreeMemory(v as _);
}

#[no_mangle]
pub unsafe extern "C" fn LibVarDeAllocAll() {
    let mut v = libvarlist;
    while !v.is_null() {
        libvarlist = (*libvarlist).next;
        LibVarDeAlloc(v);
        v = libvarlist;
    }
    libvarlist = null_mut();
}

#[no_mangle]
pub unsafe extern "C" fn LibVarGet(var_name: *mut c_char) -> *mut libvar_t {
    let mut v = libvarlist;
    while !v.is_null() {
        if Q_stricmp((*v).name, var_name) == 0 {
            return v;
        }
        v = (*v).next;
    }
    null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn LibVarGetString(var_name: *mut c_char) -> *mut c_char {
    let v = LibVarGet(var_name);
    if !v.is_null() {
        (*v).string
    } else {
        cs!("")
    }
}

#[no_mangle]
pub unsafe extern "C" fn LibVarGetValue(var_name: *mut c_char) -> f32 {
    let v = LibVarGet(var_name);
    if !v.is_null() {
        (*v).value
    } else {
        0.0
    }
}

#[no_mangle]
pub unsafe extern "C" fn LibVar(var_name: *mut c_char, value: *mut c_char) -> *mut libvar_t {
    let mut v = LibVarGet(var_name);
    if !v.is_null() {
        return v;
    }
    //create new variable
    v = LibVarAlloc(var_name);
    //variable string
    (*v).string = GetMemory((strlen(value) + 1) as _) as *mut c_char;
    strcpy((*v).string, value);
    //the value
    (*v).value = LibVarStringValue((*v).string);
    //variable is modified
    (*v).modified = qtrue as qboolean;
    v
}

#[no_mangle]
pub unsafe extern "C" fn LibVarString(var_name: *mut c_char, value: *mut c_char) -> *mut c_char {
    let v = LibVar(var_name, value);
    (*v).string
}

#[no_mangle]
pub unsafe extern "C" fn LibVarValue(var_name: *mut c_char, value: *mut c_char) -> f32 {
    let v = LibVar(var_name, value);
    (*v).value
}

#[no_mangle]
pub unsafe extern "C" fn LibVarSet(var_name: *mut c_char, value: *mut c_char) {
    let mut v = LibVarGet(var_name);
    if !v.is_null() {
        FreeMemory((*v).string as _);
    } else {
        v = LibVarAlloc(var_name);
    }
    //variable string
    (*v).string = GetMemory((strlen(value) + 1) as _) as *mut c_char;
    strcpy((*v).string, value);
    //the value
    (*v).value = LibVarStringValue((*v).string);
    //variable is modified
    (*v).modified = qtrue as qboolean;
}

#[no_mangle]
pub unsafe extern "C" fn LibVarChanged(var_name: *mut c_char) -> qboolean {
    let v = LibVarGet(var_name);
    if !v.is_null() {
        (*v).modified
    } else {
        qfalse as qboolean
    }
}

#[no_mangle]
pub unsafe extern "C" fn LibVarSetNotModified(var_name: *mut c_char) {
    let v = LibVarGet(var_name);
    if !v.is_null() {
        (*v).modified = qfalse as qboolean;
    }
}
