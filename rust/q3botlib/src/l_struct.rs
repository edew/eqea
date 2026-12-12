//! l_struct.c: reads a C structure from a precompiled source by a table
//! of field definitions, as the botlib reads its weapon, projectile and item
//! configurations. The C stored each value at the field's offset in the raw
//! structure; here a field's `set` stores it (types.rs `fielddef_t`), and a
//! read value is a `FieldValue`. (WriteStructure, unused, is gone.)
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long};

use crate::l_precomp::*;
use crate::l_script::*;
use crate::shared::*;

const MAX_STRINGFIELD_U: usize = MAX_STRINGFIELD as usize;

pub(crate) fn FindField<T>(defs: &'static [fielddef_t<T>], name: &[c_char]) -> Option<&'static fielddef_t<T>> {
    let name = cstr(name);
    defs.iter().find(|d| *d.name == *name)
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

/// the number read for the field (stored as the field's type: FT_CHAR,
/// FT_INT (FT_UNSIGNED: the unsigned's bits), FT_FLOAT), None for the C's 0
pub(crate) fn ReadNumber<T>(source: &mut source_t, fd: &fielddef_t<T>) -> Option<FieldValue> {
    let mut token = token_t::default();
    let mut negative = false;
    let mut intmin: c_long = 0;
    let mut intmax: c_long = 0;

    if PC_ExpectAnyToken(source, &mut token) == 0 {
        return None;
    }
    //check for minus sign
    if token.type_ == TT_PUNCTUATION {
        if fd.type_ & FT_UNSIGNED != 0 {
            SourceError!(source, c"expected unsigned value, found %s", token.string);
            return None;
        }
        //if not a minus sign
        if cstr(&token.string) != c"-" {
            SourceError!(source, c"unexpected punctuation %s", token.string);
            return None;
        }
        negative = true;
        //read the number
        if PC_ExpectAnyToken(source, &mut token) == 0 {
            return None;
        }
    }
    //check if it is a number
    if token.type_ != TT_NUMBER {
        SourceError!(source, c"expected number, found %s", token.string);
        return None;
    }
    //check for a float value
    if token.subtype & TT_FLOAT != 0 {
        if (fd.type_ & FT_TYPE) != FT_FLOAT {
            SourceError!(source, c"unexpected float");
            return None;
        }
        let mut floatval: f64 = token.floatvalue.to_f64();
        if negative {
            floatval = -floatval;
        }
        if fd.type_ & FT_BOUNDED != 0 && (floatval < fd.floatmin as f64 || floatval > fd.floatmax as f64) {
            SourceError!(source, c"float out of range [%f, %f]", fd.floatmin, fd.floatmax);
            return None;
        }
        return Some(FieldValue::Float(floatval as f32));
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
            // the C passes longs to "%d": the low 32 bits
            SourceError!(source, c"value %d out of range [%d, %d]", intval as c_int, intmin as c_int, intmax as c_int);
            return None;
        }
    } else if (fd.type_ & FT_TYPE) == FT_FLOAT
        && fd.type_ & FT_BOUNDED != 0
        && ((intval as f32) < fd.floatmin || intval as f32 > fd.floatmax)
    {
        SourceError!(source, c"value %d out of range [%f, %f]", intval as c_int, fd.floatmin, fd.floatmax);
        return None;
    }
    //store the value
    if (fd.type_ & FT_TYPE) == FT_CHAR {
        Some(FieldValue::Char(intval as c_char))
    } else if (fd.type_ & FT_TYPE) == FT_INT {
        Some(FieldValue::Int(intval as c_int))
    } else if (fd.type_ & FT_TYPE) == FT_FLOAT {
        Some(FieldValue::Float(intval as f32))
    } else {
        // a type the C stores nothing for
        Some(FieldValue::Int(0))
    }
}

pub(crate) fn ReadChar<T>(source: &mut source_t, fd: &fielddef_t<T>) -> Option<FieldValue> {
    let mut token = token_t::default();

    if PC_ExpectAnyToken(source, &mut token) == 0 {
        return None;
    }
    //take literals into account
    if token.type_ == TT_LITERAL {
        StripSingleQuotes(&mut token.string);
        Some(FieldValue::Char(token.string[0]))
    } else {
        PC_UnreadLastToken(source);
        ReadNumber(source, fd)
    }
}

/// FieldValue::String: the C's strncpy of MAX_STRINGFIELD bytes, the last set to 0
pub(crate) fn ReadString<T>(source: &mut source_t, _fd: &fielddef_t<T>) -> Option<FieldValue> {
    let mut token = token_t::default();

    if PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0 {
        return None;
    }
    //remove the double quotes
    StripDoubleQuotes(&mut token.string);
    //copy the string
    let mut s = [0 as c_char; MAX_STRINGFIELD_U];
    let n = cstr(&token.string).to_bytes().len().min(MAX_STRINGFIELD_U);
    s[..n].copy_from_slice(&token.string[..n]);
    //make sure the string is closed with a zero
    s[MAX_STRINGFIELD_U - 1] = 0;
    Some(FieldValue::String(s))
}

/// reads `{ field value ... }` into `structure` through `def`'s setters
/// (array element i: `set(structure, i, value)`)
pub fn ReadStructure<T>(source: &mut source_t, def: &structdef_t<T>, structure: &mut T) -> c_int {
    let mut token = token_t::default();

    if PC_ExpectTokenString(source, c"{") == 0 {
        return 0;
    }
    loop {
        if PC_ExpectAnyToken(source, &mut token) == 0 {
            return qfalse;
        }
        //if end of structure
        if cstr(&token.string) == c"}" {
            break;
        }
        //find the field with the name
        let Some(fd) = FindField(def.fields, &token.string) else {
            SourceError!(source, c"unknown structure field %s", token.string);
            return qfalse;
        };
        let mut num;
        if fd.type_ & FT_ARRAY != 0 {
            num = fd.maxarray;
            if PC_ExpectTokenString(source, c"{") == 0 {
                return qfalse;
            }
        } else {
            num = 1;
        }
        let mut idx = 0usize;
        while num > 0 {
            num -= 1;
            if fd.type_ & FT_ARRAY != 0 && PC_CheckTokenString(source, c"}") != 0 {
                break;
            }
            let value = match fd.type_ & FT_TYPE {
                FT_CHAR => ReadChar(source, fd),
                FT_INT | FT_FLOAT => ReadNumber(source, fd),
                FT_STRING => ReadString(source, fd),
                _ => None,
            };
            match (fd.type_ & FT_TYPE, value) {
                (FT_CHAR | FT_INT | FT_FLOAT | FT_STRING, None) => return qfalse,
                (_, Some(v)) if matches!(fd.type_ & FT_TYPE, FT_CHAR | FT_INT | FT_FLOAT | FT_STRING) => {
                    (fd.set)(structure, idx, v);
                    idx += 1;
                }
                _ => {}
            }
            if fd.type_ & FT_ARRAY != 0 {
                if PC_ExpectAnyToken(source, &mut token) == 0 {
                    return qfalse;
                }
                if cstr(&token.string) == c"}" {
                    break;
                }
                if cstr(&token.string) != c"," {
                    SourceError!(source, c"expected a comma, found %s", token.string);
                    return qfalse;
                }
            }
        }
    }
    qtrue
}
