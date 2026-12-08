//! l_struct.c: reads a C structure from a precompiled source by a table
//! of field definitions (name, offset, type), as the botlib reads its
//! weapon, projectile and item configurations; and writes one back.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long, c_uint};

use crate::l_precomp::*;
use crate::l_script::*;
use crate::shared::*;

const MAX_STRINGFIELD: usize = 80;

#[no_mangle]
pub unsafe extern "C" fn FindField(defs: *mut fielddef_t, name: *mut c_char) -> *mut fielddef_t {
    let mut i = 0usize;
    while !(*defs.add(i)).name.is_null() {
        if strcmp((*defs.add(i)).name, name) == 0 {
            return defs.add(i);
        }
        i += 1;
    }
    null_mut()
}

/// `Maximum(x, y)` / `Minimum(x, y)` of a long and a float: the ?: makes
/// both floats, and the result is stored back into a long.
fn maximum_lf(x: c_long, y: f32) -> c_long {
    let xf = x as f32;
    c_ftol(if xf > y { xf } else { y })
}
fn minimum_lf(x: c_long, y: f32) -> c_long {
    let xf = x as f32;
    c_ftol(if xf < y { xf } else { y })
}

#[no_mangle]
pub unsafe extern "C" fn ReadNumber(source: *mut source_t, fd: *mut fielddef_t, p: *mut std::ffi::c_void) -> qboolean {
    let mut token: token_t = std::mem::zeroed();
    let mut negative = false;
    let mut intmin: c_long = 0;
    let mut intmax: c_long = 0;
    let fd = &*fd;

    if PC_ExpectAnyToken(source, &mut token) == 0 {
        return 0;
    }
    //check for minus sign
    if token.type_ == TT_PUNCTUATION {
        if fd.type_ & FT_UNSIGNED != 0 {
            source_error(source, c"expected unsigned value, found %s".as_ptr(), token.string.as_ptr());
            return 0;
        }
        //if not a minus sign
        if strcmp(token.string.as_ptr(), c"-".as_ptr()) != 0 {
            source_error(source, c"unexpected punctuation %s".as_ptr(), token.string.as_ptr());
            return 0;
        }
        negative = true;
        //read the number
        if PC_ExpectAnyToken(source, &mut token) == 0 {
            return 0;
        }
    }
    //check if it is a number
    if token.type_ != TT_NUMBER {
        source_error(source, c"expected number, found %s".as_ptr(), token.string.as_ptr());
        return 0;
    }
    //check for a float value
    if token.subtype & TT_FLOAT != 0 {
        if (fd.type_ & FT_TYPE) != FT_FLOAT {
            source_error(source, c"unexpected float".as_ptr());
            return 0;
        }
        let mut floatval: f64 = token.floatvalue.to_f64();
        if negative {
            floatval = -floatval;
        }
        if fd.type_ & FT_BOUNDED != 0 && (floatval < fd.floatmin as f64 || floatval > fd.floatmax as f64) {
            source_error(source, c"float out of range [%f, %f]".as_ptr(), fd.floatmin as f64, fd.floatmax as f64);
            return 0;
        }
        *(p as *mut f32) = floatval as f32;
        return 1;
    }
    let mut intval = token.intvalue as c_long;
    if negative {
        intval = intval.wrapping_neg();
    }
    //check bounds
    if (fd.type_ & FT_TYPE) == FT_CHAR {
        if fd.type_ & FT_UNSIGNED != 0 {
            intmin = 0;
            intmax = 255;
        } else {
            intmin = -128;
            intmax = 127;
        }
    }
    if (fd.type_ & FT_TYPE) == FT_INT {
        if fd.type_ & FT_UNSIGNED != 0 {
            intmin = 0;
            intmax = 65535;
        } else {
            intmin = -32768;
            intmax = 32767;
        }
    }
    if (fd.type_ & FT_TYPE) == FT_CHAR || (fd.type_ & FT_TYPE) == FT_INT {
        if fd.type_ & FT_BOUNDED != 0 {
            intmin = maximum_lf(intmin, fd.floatmin);
            intmax = minimum_lf(intmax, fd.floatmax);
        }
        if intval < intmin || intval > intmax {
            source_error(source, c"value %d out of range [%d, %d]".as_ptr(), intval, intmin, intmax);
            return 0;
        }
    } else if (fd.type_ & FT_TYPE) == FT_FLOAT
        && fd.type_ & FT_BOUNDED != 0
        && ((intval as f32) < fd.floatmin || intval as f32 > fd.floatmax)
    {
        source_error(source, c"value %d out of range [%f, %f]".as_ptr(), intval, fd.floatmin as f64, fd.floatmax as f64);
        return 0;
    }
    //store the value
    if (fd.type_ & FT_TYPE) == FT_CHAR {
        if fd.type_ & FT_UNSIGNED != 0 {
            *(p as *mut u8) = intval as u8;
        } else {
            *(p as *mut c_char) = intval as c_char;
        }
    } else if (fd.type_ & FT_TYPE) == FT_INT {
        if fd.type_ & FT_UNSIGNED != 0 {
            *(p as *mut c_uint) = intval as c_uint;
        } else {
            *(p as *mut c_int) = intval as c_int;
        }
    } else if (fd.type_ & FT_TYPE) == FT_FLOAT {
        *(p as *mut f32) = intval as f32;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn ReadChar(source: *mut source_t, fd: *mut fielddef_t, p: *mut std::ffi::c_void) -> qboolean {
    let mut token: token_t = std::mem::zeroed();

    if PC_ExpectAnyToken(source, &mut token) == 0 {
        return 0;
    }
    //take literals into account
    if token.type_ == TT_LITERAL {
        StripSingleQuotes(token.string.as_mut_ptr());
        *(p as *mut c_char) = token.string[0];
    } else {
        PC_UnreadLastToken(source);
        if ReadNumber(source, fd, p) == 0 {
            return 0;
        }
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn ReadString(source: *mut source_t, _fd: *mut fielddef_t, p: *mut std::ffi::c_void) -> c_int {
    let mut token: token_t = std::mem::zeroed();

    if PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0 {
        return 0;
    }
    //remove the double quotes
    StripDoubleQuotes(token.string.as_mut_ptr());
    //copy the string
    strncpy(p as *mut c_char, token.string.as_ptr(), MAX_STRINGFIELD);
    //make sure the string is closed with a zero
    *(p as *mut c_char).add(MAX_STRINGFIELD - 1) = 0;
    1
}

#[no_mangle]
pub unsafe extern "C" fn ReadStructure(source: *mut source_t, def: *mut structdef_t, structure: *mut c_char) -> c_int {
    let mut token: token_t = std::mem::zeroed();

    if PC_ExpectTokenString(source, cs!("{")) == 0 {
        return 0;
    }
    loop {
        if PC_ExpectAnyToken(source, &mut token) == 0 {
            return qfalse;
        }
        //if end of structure
        if strcmp(token.string.as_ptr(), c"}".as_ptr()) == 0 {
            break;
        }
        //find the field with the name
        let fd = FindField((*def).fields, token.string.as_mut_ptr());
        if fd.is_null() {
            source_error(source, c"unknown structure field %s".as_ptr(), token.string.as_ptr());
            return qfalse;
        }
        let mut num;
        if (*fd).type_ & FT_ARRAY != 0 {
            num = (*fd).maxarray;
            if PC_ExpectTokenString(source, cs!("{")) == 0 {
                return qfalse;
            }
        } else {
            num = 1;
        }
        let mut p = structure.offset((*fd).offset as isize) as *mut std::ffi::c_void;
        while num > 0 {
            num -= 1;
            if (*fd).type_ & FT_ARRAY != 0 && PC_CheckTokenString(source, cs!("}")) != 0 {
                break;
            }
            match (*fd).type_ & FT_TYPE {
                FT_CHAR => {
                    if ReadChar(source, fd, p) == 0 {
                        return qfalse;
                    }
                    p = (p as *mut c_char).add(1) as _;
                }
                FT_INT => {
                    if ReadNumber(source, fd, p) == 0 {
                        return qfalse;
                    }
                    p = (p as *mut c_char).add(std::mem::size_of::<c_int>()) as _;
                }
                FT_FLOAT => {
                    if ReadNumber(source, fd, p) == 0 {
                        return qfalse;
                    }
                    p = (p as *mut c_char).add(std::mem::size_of::<f32>()) as _;
                }
                FT_STRING => {
                    if ReadString(source, fd, p) == 0 {
                        return qfalse;
                    }
                    p = (p as *mut c_char).add(MAX_STRINGFIELD) as _;
                }
                FT_STRUCT => {
                    if (*fd).substruct.is_null() {
                        source_error(source, c"BUG: no sub structure defined".as_ptr());
                        return qfalse;
                    }
                    ReadStructure(source, (*fd).substruct, p as *mut c_char);
                    p = (p as *mut c_char).offset((*(*fd).substruct).size as isize) as _;
                }
                _ => {}
            }
            if (*fd).type_ & FT_ARRAY != 0 {
                if PC_ExpectAnyToken(source, &mut token) == 0 {
                    return qfalse;
                }
                if strcmp(token.string.as_ptr(), c"}".as_ptr()) == 0 {
                    break;
                }
                if strcmp(token.string.as_ptr(), c",".as_ptr()) != 0 {
                    source_error(source, c"expected a comma, found %s".as_ptr(), token.string.as_ptr());
                    return qfalse;
                }
            }
        }
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn WriteIndent(fp: *mut FILE, mut indent: c_int) -> c_int {
    while indent > 0 {
        indent -= 1;
        if fprintf(fp, c"\t".as_ptr()) < 0 {
            return qfalse;
        }
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn WriteFloat(fp: *mut FILE, value: f32) -> c_int {
    let mut buf = [0 as c_char; 128];

    snprintf(buf.as_mut_ptr(), buf.len(), c"%f".as_ptr(), value as f64);
    let mut l = strlen(buf.as_ptr()) as c_int;
    //strip any trailing zeros
    while l > 1 {
        l -= 1;
        let c = buf[l as usize];
        if c != ch(b'0') && c != ch(b'.') {
            break;
        }
        if c == ch(b'.') {
            buf[l as usize] = 0;
            break;
        }
        buf[l as usize] = 0;
    }
    //write the float to file
    if fprintf(fp, c"%s".as_ptr(), buf.as_ptr()) < 0 {
        return 0;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn WriteStructWithIndent(fp: *mut FILE, def: *mut structdef_t, structure: *mut c_char, mut indent: c_int) -> c_int {
    if WriteIndent(fp, indent) == 0 {
        return qfalse;
    }
    if fprintf(fp, c"{\r\n".as_ptr()) < 0 {
        return qfalse;
    }
    indent += 1;
    let mut i = 0usize;
    while !(*(*def).fields.add(i)).name.is_null() {
        let fd = (*def).fields.add(i);
        i += 1;
        if WriteIndent(fp, indent) == 0 {
            return qfalse;
        }
        if fprintf(fp, c"%s\t".as_ptr(), (*fd).name) < 0 {
            return qfalse;
        }
        let mut p = structure.offset((*fd).offset as isize);
        let mut num;
        if (*fd).type_ & FT_ARRAY != 0 {
            num = (*fd).maxarray;
            if fprintf(fp, c"{".as_ptr()) < 0 {
                return qfalse;
            }
        } else {
            num = 1;
        }
        while num > 0 {
            num -= 1;
            match (*fd).type_ & FT_TYPE {
                FT_CHAR => {
                    if fprintf(fp, c"%d".as_ptr(), *p as c_int) < 0 {
                        return qfalse;
                    }
                    p = p.add(1);
                }
                FT_INT => {
                    if fprintf(fp, c"%d".as_ptr(), *(p as *mut c_int)) < 0 {
                        return qfalse;
                    }
                    p = p.add(std::mem::size_of::<c_int>());
                }
                FT_FLOAT => {
                    if WriteFloat(fp, *(p as *mut f32)) == 0 {
                        return qfalse;
                    }
                    p = p.add(std::mem::size_of::<f32>());
                }
                FT_STRING => {
                    if fprintf(fp, c"\"%s\"".as_ptr(), p) < 0 {
                        return qfalse;
                    }
                    p = p.add(MAX_STRINGFIELD);
                }
                FT_STRUCT => {
                    // the C writes the whole structure here, not the field
                    if WriteStructWithIndent(fp, (*fd).substruct, structure, indent) == 0 {
                        return qfalse;
                    }
                    p = p.offset((*(*fd).substruct).size as isize);
                }
                _ => {}
            }
            if (*fd).type_ & FT_ARRAY != 0 {
                if num > 0 {
                    if fprintf(fp, c",".as_ptr()) < 0 {
                        return qfalse;
                    }
                } else if fprintf(fp, c"}".as_ptr()) < 0 {
                    return qfalse;
                }
            }
        }
        if fprintf(fp, c"\r\n".as_ptr()) < 0 {
            return qfalse;
        }
    }
    indent -= 1;
    if WriteIndent(fp, indent) == 0 {
        return qfalse;
    }
    if fprintf(fp, c"}\r\n".as_ptr()) < 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn WriteStructure(fp: *mut FILE, def: *mut structdef_t, structure: *mut c_char) -> c_int {
    WriteStructWithIndent(fp, def, structure, 0)
}
