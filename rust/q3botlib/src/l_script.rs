//! l_script.c: the lexical parser the precompiler (l_precomp.c) and the
//! BSP entity parser read tokens with: strings, literals, numbers (with
//! their value in an x87 long double, see `ldouble`), names and
//! punctuations, as the C reads them with BOTLIB, PUNCTABLE, NUMBERVALUE,
//! BINARYNUMBERS and DOLLAR defined.
//!
//! Found in the C, and what the port does instead:
//! - `ScriptError`/`ScriptWarning` format into a 1024-byte buffer with
//!   `vsprintf`; the port uses `vsnprintf`, cutting a longer message.
//! - `PS_ExpectTokenType` prints its `str` buffer without having written
//!   it when the expected type or number subtype is none of the ones it
//!   names; the port starts it empty (the oracle is built with
//!   -ftrivial-auto-var-init=zero to match). For a punctuation it passes a
//!   `punctuation_t` struct by value to "%s"; the port passes its string.
//!   Nothing in the botlib expects a punctuation this way.
//! - `PS_ReadPrimitive` writes the terminator one past `token->string`
//!   when the token is MAX_TOKEN long (into `token->type`, which is zero
//!   there); the port leaves the token unterminated at that length instead.
//! - `LoadScriptFile`/`LoadScriptMemory` `strcpy` the name into the
//!   1024-byte `filename`; the port cuts a longer name.
//! - `PS_SetBaseFolder` uses the path as a format string; the port formats
//!   it with "%s" (the botlib passes "" and "botfiles").
//! - The punctuation table is indexed with `(unsigned int)` of a signed
//!   char; a byte from 0x80 up would index far outside it. Such bytes are
//!   white space to the reader, so a token never starts with one; the port
//!   finds no punctuation for them, and skips them when building a table.
//! - `StripDoubleQuotes`/`StripSingleQuotes` read the byte before an empty
//!   string; the port leaves an empty string alone.
//!
//! - `PS_NextWhiteSpaceChar` steps while `whitespace_p != endwhitespace_p`.
//!   A read that fails at the end of the script moves `whitespace_p` there
//!   but leaves `endwhitespace_p` before it (or NULL), so the C then walks
//!   past the buffer. The port returns 0 unless `whitespace_p` is before
//!   `endwhitespace_p`.
//! - With SCFL_PRIMITIVE, `PS_ReadPrimitive` at a ';' returns an empty
//!   token without moving on, so a loop of reads (`PS_SkipUntilString`,
//!   a caller reading to the end) never ends. The port does the same.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long, c_ulong};
use std::mem::size_of;

use crate::l_memory::{FreeMemory, GetClearedMemory, GetMemory};
use crate::ldouble::LongDouble;
use crate::shared::*;
use q3shared::VaList;

macro_rules! punc {
    ($($s:literal => $n:expr),* $(,)?) => {
        [
            $(punctuation_t { p: concat!($s, "\0").as_ptr() as *mut c_char, n: $n, next: null_mut() },)*
            punctuation_t { p: null_mut(), n: 0, next: null_mut() },
        ]
    };
}

/// longer punctuations first
#[no_mangle]
pub static mut default_punctuations: [punctuation_t; 53] = punc![
    //binary operators
    ">>=" => P_RSHIFT_ASSIGN, "<<=" => P_LSHIFT_ASSIGN,
    "..." => P_PARMS,
    //define merge operator
    "##" => P_PRECOMPMERGE,
    //logic operators
    "&&" => P_LOGIC_AND, "||" => P_LOGIC_OR, ">=" => P_LOGIC_GEQ, "<=" => P_LOGIC_LEQ,
    "==" => P_LOGIC_EQ, "!=" => P_LOGIC_UNEQ,
    //arithmatic operators
    "*=" => P_MUL_ASSIGN, "/=" => P_DIV_ASSIGN, "%=" => P_MOD_ASSIGN, "+=" => P_ADD_ASSIGN,
    "-=" => P_SUB_ASSIGN, "++" => P_INC, "--" => P_DEC,
    //binary operators
    "&=" => P_BIN_AND_ASSIGN, "|=" => P_BIN_OR_ASSIGN, "^=" => P_BIN_XOR_ASSIGN,
    ">>" => P_RSHIFT, "<<" => P_LSHIFT,
    //reference operators
    "->" => P_POINTERREF,
    //C++
    "::" => P_CPP1, ".*" => P_CPP2,
    //arithmatic operators
    "*" => P_MUL, "/" => P_DIV, "%" => P_MOD, "+" => P_ADD, "-" => P_SUB, "=" => P_ASSIGN,
    //binary operators
    "&" => P_BIN_AND, "|" => P_BIN_OR, "^" => P_BIN_XOR, "~" => P_BIN_NOT,
    //logic operators
    "!" => P_LOGIC_NOT, ">" => P_LOGIC_GREATER, "<" => P_LOGIC_LESS,
    //reference operator
    "." => P_REF,
    //seperators
    "," => P_COMMA, ";" => P_SEMICOLON,
    //label indication
    ":" => P_COLON,
    //if statement
    "?" => P_QUESTIONMARK,
    //embracements
    "(" => P_PARENTHESESOPEN, ")" => P_PARENTHESESCLOSE, "{" => P_BRACEOPEN, "}" => P_BRACECLOSE,
    "[" => P_SQBRACKETOPEN, "]" => P_SQBRACKETCLOSE,
    //
    "\\" => P_BACKSLASH,
    //precompiler operator
    "#" => P_PRECOMP,
    "$" => P_DOLLAR,
];

#[no_mangle]
pub static mut basefolder: [c_char; MAX_QPATH] = [0; MAX_QPATH];

extern "C" {
    /// The variadic entry points below, for Rust callers.
    #[link_name = "ScriptError"]
    pub fn script_error(script: *mut script_t, str_: *const c_char, ...);
    #[link_name = "ScriptWarning"]
    pub fn script_warning(script: *mut script_t, str_: *const c_char, ...);
}

const MAX_TOKEN_U: usize = MAX_TOKEN as usize;

#[inline]
unsafe fn at(p: *const c_char, i: usize) -> c_char {
    *p.add(i)
}

/// The punctuation table's slot for a character, or None for a negative
/// one (see the module comment).
#[inline]
fn slot(c: c_char) -> Option<usize> {
    if c < 0 {
        None
    } else {
        Some(c as usize)
    }
}

#[no_mangle]
pub unsafe extern "C" fn PS_CreatePunctuationTable(script: *mut script_t, punctuations: *mut punctuation_t) {
    //get memory for the table
    if (*script).punctuationtable.is_null() {
        (*script).punctuationtable = GetMemory((256 * size_of::<*mut punctuation_t>()) as c_ulong) as *mut *mut punctuation_t;
    }
    std::ptr::write_bytes((*script).punctuationtable, 0, 256);
    let table = (*script).punctuationtable;
    //add the punctuations in the list to the punctuation table
    let mut i = 0usize;
    while !(*punctuations.add(i)).p.is_null() {
        let newp = punctuations.add(i);
        i += 1;
        let Some(s) = slot(*(*newp).p) else { continue };
        let mut lastp: *mut punctuation_t = null_mut();
        //sort the punctuations in this table entry on length (longer punctuations first)
        let mut p = *table.add(s);
        while !p.is_null() {
            if strlen((*p).p) < strlen((*newp).p) {
                (*newp).next = p;
                if !lastp.is_null() {
                    (*lastp).next = newp;
                } else {
                    *table.add(s) = newp;
                }
                break;
            }
            lastp = p;
            p = (*p).next;
        }
        if p.is_null() {
            (*newp).next = null_mut();
            if !lastp.is_null() {
                (*lastp).next = newp;
            } else {
                *table.add(s) = newp;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn PunctuationFromNum(script: *mut script_t, num: c_int) -> *mut c_char {
    let mut i = 0usize;
    while !(*(*script).punctuations.add(i)).p.is_null() {
        if (*(*script).punctuations.add(i)).n == num {
            return (*(*script).punctuations.add(i)).p;
        }
        i += 1;
    }
    cs!("unkown punctuation")
}

unsafe extern "C" fn script_error_v(script: *mut script_t, str_: *const c_char, ap: VaList) {
    let mut text = [0 as c_char; 1024];
    if (*script).flags & SCFL_NOERRORS != 0 {
        return;
    }
    vsnprintf(text.as_mut_ptr(), text.len(), str_, ap);
    bprint!(PRT_ERROR, "file %s, line %d: %s\n", (*script).filename.as_ptr(), (*script).line, text.as_ptr());
}
q3shared::variadic!(ScriptError / 2 => script_error_v);

unsafe extern "C" fn script_warning_v(script: *mut script_t, str_: *const c_char, ap: VaList) {
    let mut text = [0 as c_char; 1024];
    if (*script).flags & SCFL_NOWARNINGS != 0 {
        return;
    }
    vsnprintf(text.as_mut_ptr(), text.len(), str_, ap);
    bprint!(PRT_WARNING, "file %s, line %d: %s\n", (*script).filename.as_ptr(), (*script).line, text.as_ptr());
}
q3shared::variadic!(ScriptWarning / 2 => script_warning_v);

#[no_mangle]
pub unsafe extern "C" fn SetScriptPunctuations(script: *mut script_t, p: *mut punctuation_t) {
    if !p.is_null() {
        PS_CreatePunctuationTable(script, p);
    } else {
        PS_CreatePunctuationTable(script, addr_of_mut!(default_punctuations) as *mut punctuation_t);
    }
    if !p.is_null() {
        (*script).punctuations = p;
    } else {
        (*script).punctuations = addr_of_mut!(default_punctuations) as *mut punctuation_t;
    }
}

/// Reads spaces, tabs, C-like comments etc. When a newline character is
/// found the scripts line counter is increased.
#[no_mangle]
pub unsafe extern "C" fn PS_ReadWhiteSpace(script: *mut script_t) -> c_int {
    let s = &mut *script;
    loop {
        //skip white space
        while *s.script_p <= ch(b' ') {
            if *s.script_p == 0 {
                return 0;
            }
            if *s.script_p == ch(b'\n') {
                s.line += 1;
            }
            s.script_p = s.script_p.add(1);
        }
        //skip comments
        if *s.script_p == ch(b'/') {
            //comments //
            if at(s.script_p, 1) == ch(b'/') {
                s.script_p = s.script_p.add(1);
                loop {
                    s.script_p = s.script_p.add(1);
                    if *s.script_p == 0 {
                        return 0;
                    }
                    if *s.script_p == ch(b'\n') {
                        break;
                    }
                }
                s.line += 1;
                s.script_p = s.script_p.add(1);
                if *s.script_p == 0 {
                    return 0;
                }
                continue;
            }
            //comments /* */
            else if at(s.script_p, 1) == ch(b'*') {
                s.script_p = s.script_p.add(1);
                loop {
                    s.script_p = s.script_p.add(1);
                    if *s.script_p == 0 {
                        return 0;
                    }
                    if *s.script_p == ch(b'\n') {
                        s.line += 1;
                    }
                    if *s.script_p == ch(b'*') && at(s.script_p, 1) == ch(b'/') {
                        break;
                    }
                }
                s.script_p = s.script_p.add(1);
                if *s.script_p == 0 {
                    return 0;
                }
                s.script_p = s.script_p.add(1);
                if *s.script_p == 0 {
                    return 0;
                }
                continue;
            }
        }
        break;
    }
    1
}

/// Reads an escape character.
#[no_mangle]
pub unsafe extern "C" fn PS_ReadEscapeCharacter(script: *mut script_t, chp: *mut c_char) -> c_int {
    let s = &mut *script;
    let mut c: c_int;
    //step over the leading '\\'
    s.script_p = s.script_p.add(1);
    //determine the escape character
    match *s.script_p as u8 {
        b'\\' => c = b'\\' as c_int,
        b'n' => c = b'\n' as c_int,
        b'r' => c = b'\r' as c_int,
        b't' => c = b'\t' as c_int,
        b'v' => c = 0x0b,
        b'b' => c = 0x08,
        b'f' => c = 0x0c,
        b'a' => c = 0x07,
        b'\'' => c = b'\'' as c_int,
        b'"' => c = b'"' as c_int,
        b'?' => c = b'?' as c_int,
        b'x' => {
            s.script_p = s.script_p.add(1);
            let mut val: c_int = 0;
            loop {
                c = *s.script_p as c_int;
                if c >= b'0' as c_int && c <= b'9' as c_int {
                    c -= b'0' as c_int;
                } else if c >= b'A' as c_int && c <= b'Z' as c_int {
                    c = c - b'A' as c_int + 10;
                } else if c >= b'a' as c_int && c <= b'z' as c_int {
                    c = c - b'a' as c_int + 10;
                } else {
                    break;
                }
                val = (val << 4).wrapping_add(c);
                s.script_p = s.script_p.add(1);
            }
            s.script_p = s.script_p.sub(1);
            if val > 0xFF {
                script_warning(script, c"too large value in escape character".as_ptr());
                val = 0xFF;
            }
            c = val;
        }
        _ => {
            //NOTE: decimal ASCII code, NOT octal
            if *s.script_p < ch(b'0') || *s.script_p > ch(b'9') {
                script_error(script, c"unknown escape char".as_ptr());
            }
            let mut val: c_int = 0;
            loop {
                c = *s.script_p as c_int;
                if c >= b'0' as c_int && c <= b'9' as c_int {
                    c -= b'0' as c_int;
                } else {
                    break;
                }
                val = val.wrapping_mul(10).wrapping_add(c);
                s.script_p = s.script_p.add(1);
            }
            s.script_p = s.script_p.sub(1);
            if val > 0xFF {
                script_warning(script, c"too large value in escape character".as_ptr());
                val = 0xFF;
            }
            c = val;
        }
    }
    //step over the escape character or the last digit of the number
    s.script_p = s.script_p.add(1);
    //store the escape character
    *chp = c as c_char;
    //succesfully read escape character
    1
}

/// Reads C-like string. Escape characters are interpretted. Quotes are
/// included with the string. Reads two strings with a white space between
/// them as one string.
#[no_mangle]
pub unsafe extern "C" fn PS_ReadString(script: *mut script_t, token: *mut token_t, quote: c_int) -> c_int {
    let t = &mut *token;
    if quote == b'"' as c_int {
        t.type_ = TT_STRING;
    } else {
        t.type_ = TT_LITERAL;
    }

    let mut len: usize = 0;
    //leading quote
    t.string[len] = *(*script).script_p;
    len += 1;
    (*script).script_p = (*script).script_p.add(1);
    loop {
        //minus 2 because trailing double quote and zero have to be appended
        if len >= MAX_TOKEN_U - 2 {
            script_error(script, c"string longer than MAX_TOKEN = %d".as_ptr(), MAX_TOKEN);
            return 0;
        }
        //if there is an escape character and
        //if escape characters inside a string are allowed
        if *(*script).script_p == ch(b'\\') && (*script).flags & SCFL_NOSTRINGESCAPECHARS == 0 {
            if PS_ReadEscapeCharacter(script, &mut t.string[len]) == 0 {
                t.string[len] = 0;
                return 0;
            }
            len += 1;
        }
        //if a trailing quote
        else if *(*script).script_p as c_int == quote {
            //step over the double quote
            (*script).script_p = (*script).script_p.add(1);
            //if white spaces in a string are not allowed
            if (*script).flags & SCFL_NOSTRINGWHITESPACES != 0 {
                break;
            }
            let tmpscript_p = (*script).script_p;
            let tmpline = (*script).line;
            //read unusefull stuff between possible two following strings
            if PS_ReadWhiteSpace(script) == 0 {
                (*script).script_p = tmpscript_p;
                (*script).line = tmpline;
                break;
            }
            //if there's no leading double qoute
            if *(*script).script_p as c_int != quote {
                (*script).script_p = tmpscript_p;
                (*script).line = tmpline;
                break;
            }
            //step over the new leading double quote
            (*script).script_p = (*script).script_p.add(1);
        } else {
            if *(*script).script_p == 0 {
                t.string[len] = 0;
                script_error(script, c"missing trailing quote".as_ptr());
                return 0;
            }
            if *(*script).script_p == ch(b'\n') {
                t.string[len] = 0;
                script_error(script, c"newline inside string %s".as_ptr(), t.string.as_ptr());
                return 0;
            }
            t.string[len] = *(*script).script_p;
            len += 1;
            (*script).script_p = (*script).script_p.add(1);
        }
    }
    //trailing quote
    t.string[len] = quote as c_char;
    len += 1;
    //end string with a zero
    t.string[len] = 0;
    //the sub type is the length of the string
    t.subtype = len as c_int;
    1
}

#[no_mangle]
pub unsafe extern "C" fn PS_ReadName(script: *mut script_t, token: *mut token_t) -> c_int {
    let t = &mut *token;
    let mut len: usize = 0;
    t.type_ = TT_NAME;
    loop {
        t.string[len] = *(*script).script_p;
        len += 1;
        (*script).script_p = (*script).script_p.add(1);
        if len >= MAX_TOKEN_U {
            script_error(script, c"name longer than MAX_TOKEN = %d".as_ptr(), MAX_TOKEN);
            return 0;
        }
        let c = *(*script).script_p as u8;
        if !(c.is_ascii_lowercase() || c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_') {
            break;
        }
    }
    t.string[len] = 0;
    //the sub type is the length of the name
    t.subtype = len as c_int;
    1
}

#[no_mangle]
pub unsafe extern "C" fn NumberValue(
    mut string: *mut c_char,
    subtype: c_int,
    intvalue: *mut c_ulong,
    floatvalue: *mut LongDouble,
) {
    let mut dotfound: c_ulong = 0;

    *intvalue = 0;
    *floatvalue = LongDouble::ZERO;
    let ten = LongDouble::from_f64(10.0);
    let digit = |c: c_char| LongDouble::from_i64((c as c_int - b'0' as c_int) as i64);
    //floating point number
    if subtype & TT_FLOAT != 0 {
        while *string != 0 {
            if *string == ch(b'.') {
                if dotfound != 0 {
                    return;
                }
                dotfound = 10;
                string = string.add(1);
            }
            if dotfound != 0 {
                *floatvalue = (*floatvalue).add(digit(*string).div(LongDouble::from_u64(dotfound)));
                dotfound = dotfound.wrapping_mul(10);
            } else {
                *floatvalue = (*floatvalue).mul(ten).add(digit(*string));
            }
            // the C steps on past a terminator right after a dot, into the
            // rest of the token's zeroed buffer
            string = string.add(1);
        }
        *intvalue = (*floatvalue).to_u64();
    } else if subtype & TT_DECIMAL != 0 {
        while *string != 0 {
            *intvalue = (*intvalue).wrapping_mul(10).wrapping_add((*string as c_int - b'0' as c_int) as c_long as c_ulong);
            string = string.add(1);
        }
        *floatvalue = LongDouble::from_u64(*intvalue);
    } else if subtype & TT_HEX != 0 {
        //step over the leading 0x or 0X
        string = string.add(2);
        while *string != 0 {
            *intvalue <<= 4;
            let c = *string;
            let d = if c >= ch(b'a') && c <= ch(b'f') {
                c as c_int - b'a' as c_int + 10
            } else if c >= ch(b'A') && c <= ch(b'F') {
                c as c_int - b'A' as c_int + 10
            } else {
                c as c_int - b'0' as c_int
            };
            *intvalue = (*intvalue).wrapping_add(d as c_long as c_ulong);
            string = string.add(1);
        }
        *floatvalue = LongDouble::from_u64(*intvalue);
    } else if subtype & TT_OCTAL != 0 {
        //step over the first zero
        string = string.add(1);
        while *string != 0 {
            *intvalue = (*intvalue << 3).wrapping_add((*string as c_int - b'0' as c_int) as c_long as c_ulong);
            string = string.add(1);
        }
        *floatvalue = LongDouble::from_u64(*intvalue);
    } else if subtype & TT_BINARY != 0 {
        //step over the leading 0b or 0B
        string = string.add(2);
        while *string != 0 {
            *intvalue = (*intvalue << 1).wrapping_add((*string as c_int - b'0' as c_int) as c_long as c_ulong);
            string = string.add(1);
        }
        *floatvalue = LongDouble::from_u64(*intvalue);
    }
}

#[no_mangle]
pub unsafe extern "C" fn PS_ReadNumber(script: *mut script_t, token: *mut token_t) -> c_int {
    let t = &mut *token;
    let mut len: usize = 0;
    let mut c: c_char;

    macro_rules! take {
        () => {{
            t.string[len] = *(*script).script_p;
            len += 1;
            (*script).script_p = (*script).script_p.add(1);
        }};
    }

    t.type_ = TT_NUMBER;
    //check for a hexadecimal number
    if *(*script).script_p == ch(b'0') && (at((*script).script_p, 1) == ch(b'x') || at((*script).script_p, 1) == ch(b'X')) {
        take!();
        take!();
        c = *(*script).script_p;
        //hexadecimal
        while (c >= ch(b'0') && c <= ch(b'9')) || (c >= ch(b'a') && c <= ch(b'f')) || (c >= ch(b'A') && c <= ch(b'A')) {
            take!();
            if len >= MAX_TOKEN_U {
                script_error(script, c"hexadecimal number longer than MAX_TOKEN = %d".as_ptr(), MAX_TOKEN);
                return 0;
            }
            c = *(*script).script_p;
        }
        t.subtype |= TT_HEX;
    }
    //check for a binary number
    else if *(*script).script_p == ch(b'0') && (at((*script).script_p, 1) == ch(b'b') || at((*script).script_p, 1) == ch(b'B')) {
        take!();
        take!();
        c = *(*script).script_p;
        //binary
        while c == ch(b'0') || c == ch(b'1') {
            take!();
            if len >= MAX_TOKEN_U {
                script_error(script, c"binary number longer than MAX_TOKEN = %d".as_ptr(), MAX_TOKEN);
                return 0;
            }
            c = *(*script).script_p;
        }
        t.subtype |= TT_BINARY;
    } else {
        //decimal or octal integer or floating point number
        let mut octal = false;
        let mut dot = false;
        if *(*script).script_p == ch(b'0') {
            octal = true;
        }
        loop {
            c = *(*script).script_p;
            if c == ch(b'.') {
                dot = true;
            } else if c == ch(b'8') || c == ch(b'9') {
                octal = false;
            } else if c < ch(b'0') || c > ch(b'9') {
                break;
            }
            take!();
            if len >= MAX_TOKEN_U - 1 {
                script_error(script, c"number longer than MAX_TOKEN = %d".as_ptr(), MAX_TOKEN);
                return 0;
            }
        }
        if octal {
            t.subtype |= TT_OCTAL;
        } else {
            t.subtype |= TT_DECIMAL;
        }
        if dot {
            t.subtype |= TT_FLOAT;
        }
    }
    for _ in 0..2 {
        c = *(*script).script_p;
        //check for a LONG number
        if (c == ch(b'l') || c == ch(b'L')) && t.subtype & TT_LONG == 0 {
            (*script).script_p = (*script).script_p.add(1);
            t.subtype |= TT_LONG;
        }
        //check for an UNSIGNED number
        else if (c == ch(b'u') || c == ch(b'U')) && t.subtype & (TT_UNSIGNED | TT_FLOAT) == 0 {
            (*script).script_p = (*script).script_p.add(1);
            t.subtype |= TT_UNSIGNED;
        }
    }
    t.string[len] = 0;
    NumberValue(t.string.as_mut_ptr(), t.subtype, &mut t.intvalue, &mut t.floatvalue);
    if t.subtype & TT_FLOAT == 0 {
        t.subtype |= TT_INTEGER;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn PS_ReadLiteral(script: *mut script_t, token: *mut token_t) -> c_int {
    let t = &mut *token;
    t.type_ = TT_LITERAL;
    //first quote
    t.string[0] = *(*script).script_p;
    (*script).script_p = (*script).script_p.add(1);
    //check for end of file
    if *(*script).script_p == 0 {
        script_error(script, c"end of file before trailing '".as_ptr());
        return 0;
    }
    //if it is an escape character
    if *(*script).script_p == ch(b'\\') {
        if PS_ReadEscapeCharacter(script, &mut t.string[1]) == 0 {
            return 0;
        }
    } else {
        t.string[1] = *(*script).script_p;
        (*script).script_p = (*script).script_p.add(1);
    }
    //check for trailing quote
    if *(*script).script_p != ch(b'\'') {
        script_warning(script, c"too many characters in literal, ignored".as_ptr());
        while *(*script).script_p != 0 && *(*script).script_p != ch(b'\'') && *(*script).script_p != ch(b'\n') {
            (*script).script_p = (*script).script_p.add(1);
        }
        if *(*script).script_p == ch(b'\'') {
            (*script).script_p = (*script).script_p.add(1);
        }
    }
    //store the trailing quote
    t.string[2] = *(*script).script_p;
    (*script).script_p = (*script).script_p.add(1);
    //store trailing zero to end the string
    t.string[3] = 0;
    //the sub type is the integer literal value
    t.subtype = t.string[1] as c_int;
    1
}

#[no_mangle]
pub unsafe extern "C" fn PS_ReadPunctuation(script: *mut script_t, token: *mut token_t) -> c_int {
    let Some(s) = slot(*(*script).script_p) else { return 0 };
    let mut punc = *(*script).punctuationtable.add(s);
    while !punc.is_null() {
        let p = (*punc).p;
        let len = strlen(p);
        //if the script contains at least as much characters as the punctuation
        if (*script).script_p.add(len) <= (*script).end_p {
            //if the script contains the punctuation
            if strncmp((*script).script_p, p, len) == 0 {
                strncpy((*token).string.as_mut_ptr(), p, MAX_TOKEN_U);
                (*script).script_p = (*script).script_p.add(len);
                (*token).type_ = TT_PUNCTUATION;
                //sub type is the number of the punctuation
                (*token).subtype = (*punc).n;
                return 1;
            }
        }
        punc = (*punc).next;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn PS_ReadPrimitive(script: *mut script_t, token: *mut token_t) -> c_int {
    let mut len: usize = 0;
    while *(*script).script_p > ch(b' ') && *(*script).script_p != ch(b';') {
        if len >= MAX_TOKEN_U {
            script_error(script, c"primitive token longer than MAX_TOKEN = %d".as_ptr(), MAX_TOKEN);
            return 0;
        }
        (*token).string[len] = *(*script).script_p;
        len += 1;
        (*script).script_p = (*script).script_p.add(1);
    }
    if len < MAX_TOKEN_U {
        (*token).string[len] = 0;
    }
    //copy the token into the script structure
    (*script).token = *token;
    //primitive reading successfull
    1
}

#[no_mangle]
pub unsafe extern "C" fn PS_ReadToken(script: *mut script_t, token: *mut token_t) -> c_int {
    //if there is a token available (from UnreadToken)
    if (*script).tokenavailable != 0 {
        (*script).tokenavailable = 0;
        *token = (*script).token;
        return 1;
    }
    //save script pointer
    (*script).lastscript_p = (*script).script_p;
    //save line counter
    (*script).lastline = (*script).line;
    //clear the token stuff
    memzero(token);
    //start of the white space
    (*script).whitespace_p = (*script).script_p;
    (*token).whitespace_p = (*script).script_p;
    //read unusefull stuff
    if PS_ReadWhiteSpace(script) == 0 {
        return 0;
    }
    //end of the white space
    (*script).endwhitespace_p = (*script).script_p;
    (*token).endwhitespace_p = (*script).script_p;
    //line the token is on
    (*token).line = (*script).line;
    //number of lines crossed before token
    (*token).linescrossed = (*script).line.wrapping_sub((*script).lastline);
    let c = *(*script).script_p;
    //if there is a leading double quote
    if c == ch(b'"') {
        if PS_ReadString(script, token, b'"' as c_int) == 0 {
            return 0;
        }
    }
    //if an literal
    else if c == ch(b'\'') {
        if PS_ReadString(script, token, b'\'' as c_int) == 0 {
            return 0;
        }
    }
    //if there is a number
    else if (c >= ch(b'0') && c <= ch(b'9'))
        || (c == ch(b'.') && at((*script).script_p, 1) >= ch(b'0') && at((*script).script_p, 1) <= ch(b'9'))
    {
        if PS_ReadNumber(script, token) == 0 {
            return 0;
        }
    }
    //if this is a primitive script
    else if (*script).flags & SCFL_PRIMITIVE != 0 {
        return PS_ReadPrimitive(script, token);
    }
    //if there is a name
    else if (c >= ch(b'a') && c <= ch(b'z')) || (c >= ch(b'A') && c <= ch(b'Z')) || c == ch(b'_') {
        if PS_ReadName(script, token) == 0 {
            return 0;
        }
    }
    //check for punctuations
    else if PS_ReadPunctuation(script, token) == 0 {
        script_error(script, c"can't read token".as_ptr());
        return 0;
    }
    //copy the token into the script structure
    (*script).token = *token;
    //succesfully read a token
    1
}

#[no_mangle]
pub unsafe extern "C" fn PS_ExpectTokenString(script: *mut script_t, string: *mut c_char) -> c_int {
    let mut token: token_t = std::mem::zeroed();
    if PS_ReadToken(script, &mut token) == 0 {
        script_error(script, c"couldn't find expected %s".as_ptr(), string);
        return 0;
    }
    if strcmp(token.string.as_ptr(), string) != 0 {
        script_error(script, c"expected %s, found %s".as_ptr(), string, token.string.as_ptr());
        return 0;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn PS_ExpectTokenType(script: *mut script_t, type_: c_int, subtype: c_int, token: *mut token_t) -> c_int {
    let mut str_ = [0 as c_char; MAX_TOKEN_U];
    let s = str_.as_mut_ptr();

    if PS_ReadToken(script, token) == 0 {
        script_error(script, c"couldn't read expected token".as_ptr());
        return 0;
    }
    if (*token).type_ != type_ {
        if type_ == TT_STRING {
            strcpy(s, c"string".as_ptr());
        }
        if type_ == TT_LITERAL {
            strcpy(s, c"literal".as_ptr());
        }
        if type_ == TT_NUMBER {
            strcpy(s, c"number".as_ptr());
        }
        if type_ == TT_NAME {
            strcpy(s, c"name".as_ptr());
        }
        if type_ == TT_PUNCTUATION {
            strcpy(s, c"punctuation".as_ptr());
        }
        script_error(script, c"expected a %s, found %s".as_ptr(), s, (*token).string.as_ptr());
        return 0;
    }
    if (*token).type_ == TT_NUMBER {
        if ((*token).subtype & subtype) != subtype {
            if subtype & TT_DECIMAL != 0 {
                strcpy(s, c"decimal".as_ptr());
            }
            if subtype & TT_HEX != 0 {
                strcpy(s, c"hex".as_ptr());
            }
            if subtype & TT_OCTAL != 0 {
                strcpy(s, c"octal".as_ptr());
            }
            if subtype & TT_BINARY != 0 {
                strcpy(s, c"binary".as_ptr());
            }
            if subtype & TT_LONG != 0 {
                strcat(s, c" long".as_ptr());
            }
            if subtype & TT_UNSIGNED != 0 {
                strcat(s, c" unsigned".as_ptr());
            }
            if subtype & TT_FLOAT != 0 {
                strcat(s, c" float".as_ptr());
            }
            if subtype & TT_INTEGER != 0 {
                strcat(s, c" integer".as_ptr());
            }
            script_error(script, c"expected %s, found %s".as_ptr(), s, (*token).string.as_ptr());
            return 0;
        }
    } else if (*token).type_ == TT_PUNCTUATION {
        if subtype < 0 {
            script_error(script, c"BUG: wrong punctuation subtype".as_ptr());
            return 0;
        }
        if (*token).subtype != subtype {
            script_error(
                script,
                c"expected %s, found %s".as_ptr(),
                (*(*script).punctuations.add(subtype as usize)).p,
                (*token).string.as_ptr(),
            );
            return 0;
        }
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn PS_ExpectAnyToken(script: *mut script_t, token: *mut token_t) -> c_int {
    if PS_ReadToken(script, token) == 0 {
        script_error(script, c"couldn't read expected token".as_ptr());
        0
    } else {
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn PS_CheckTokenString(script: *mut script_t, string: *mut c_char) -> c_int {
    let mut tok: token_t = std::mem::zeroed();
    if PS_ReadToken(script, &mut tok) == 0 {
        return 0;
    }
    //if the token is available
    if strcmp(tok.string.as_ptr(), string) == 0 {
        return 1;
    }
    //token not available
    (*script).script_p = (*script).lastscript_p;
    0
}

#[no_mangle]
pub unsafe extern "C" fn PS_CheckTokenType(script: *mut script_t, type_: c_int, subtype: c_int, token: *mut token_t) -> c_int {
    let mut tok: token_t = std::mem::zeroed();
    if PS_ReadToken(script, &mut tok) == 0 {
        return 0;
    }
    //if the type matches
    if tok.type_ == type_ && (tok.subtype & subtype) == subtype {
        *token = tok;
        return 1;
    }
    //token is not available
    (*script).script_p = (*script).lastscript_p;
    0
}

#[no_mangle]
pub unsafe extern "C" fn PS_SkipUntilString(script: *mut script_t, string: *mut c_char) -> c_int {
    let mut token: token_t = std::mem::zeroed();
    while PS_ReadToken(script, &mut token) != 0 {
        if strcmp(token.string.as_ptr(), string) == 0 {
            return 1;
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn PS_UnreadLastToken(script: *mut script_t) {
    (*script).tokenavailable = 1;
}

#[no_mangle]
pub unsafe extern "C" fn PS_UnreadToken(script: *mut script_t, token: *mut token_t) {
    (*script).token = *token;
    (*script).tokenavailable = 1;
}

/// returns the next character of the read white space, returns NULL if none
#[no_mangle]
pub unsafe extern "C" fn PS_NextWhiteSpaceChar(script: *mut script_t) -> c_char {
    // `!=` in the C (see the module doc)
    if !(*script).whitespace_p.is_null() && (*script).whitespace_p < (*script).endwhitespace_p {
        let c = *(*script).whitespace_p;
        (*script).whitespace_p = (*script).whitespace_p.add(1);
        c
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn StripDoubleQuotes(string: *mut c_char) {
    if *string == ch(b'"') {
        std::ptr::copy(string.add(1), string, strlen(string));
    }
    // an empty string: the C reads the byte before it
    let n = strlen(string);
    if n > 0 && *string.add(n - 1) == ch(b'"') {
        *string.add(n - 1) = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn StripSingleQuotes(string: *mut c_char) {
    if *string == ch(b'\'') {
        std::ptr::copy(string.add(1), string, strlen(string));
    }
    // an empty string: the C reads the byte before it
    let n = strlen(string);
    if n > 0 && *string.add(n - 1) == ch(b'\'') {
        *string.add(n - 1) = 0;
    }
}

/// Returns a `long double`, which Rust cannot return the C way (in st0),
/// so this one is not exported: nothing outside l_script.c calls it.
pub unsafe fn ReadSignedFloat(script: *mut script_t) -> LongDouble {
    let mut token: token_t = std::mem::zeroed();
    let mut sign = LongDouble::from_i64(1);

    PS_ExpectAnyToken(script, &mut token);
    if strcmp(token.string.as_ptr(), c"-".as_ptr()) == 0 {
        sign = LongDouble::from_i64(-1);
        PS_ExpectTokenType(script, TT_NUMBER, 0, &mut token);
    } else if token.type_ != TT_NUMBER {
        script_error(script, c"expected float value, found %s\n".as_ptr(), token.string.as_ptr());
    }
    sign.mul(token.floatvalue)
}

#[no_mangle]
pub unsafe extern "C" fn ReadSignedInt(script: *mut script_t) -> c_long {
    let mut token: token_t = std::mem::zeroed();
    let mut sign: c_long = 1;

    PS_ExpectAnyToken(script, &mut token);
    if strcmp(token.string.as_ptr(), c"-".as_ptr()) == 0 {
        sign = -1;
        PS_ExpectTokenType(script, TT_NUMBER, TT_INTEGER, &mut token);
    } else if token.type_ != TT_NUMBER || token.subtype == TT_FLOAT {
        script_error(script, c"expected integer value, found %s\n".as_ptr(), token.string.as_ptr());
    }
    (sign as c_ulong).wrapping_mul(token.intvalue) as c_long
}

#[no_mangle]
pub unsafe extern "C" fn SetScriptFlags(script: *mut script_t, flags: c_int) {
    (*script).flags = flags;
}

#[no_mangle]
pub unsafe extern "C" fn GetScriptFlags(script: *mut script_t) -> c_int {
    (*script).flags
}

#[no_mangle]
pub unsafe extern "C" fn ResetScript(script: *mut script_t) {
    //pointer in script buffer
    (*script).script_p = (*script).buffer;
    //pointer in script buffer before reading token
    (*script).lastscript_p = (*script).buffer;
    //begin of white space
    (*script).whitespace_p = null_mut();
    //end of white space
    (*script).endwhitespace_p = null_mut();
    //set if there's a token available in script->token
    (*script).tokenavailable = 0;
    (*script).line = 1;
    (*script).lastline = 1;
    //clear the saved token
    memzero(addr_of_mut!((*script).token));
}

/// returns true if at the end of the script
#[no_mangle]
pub unsafe extern "C" fn EndOfScript(script: *mut script_t) -> c_int {
    ((*script).script_p >= (*script).end_p) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn NumLinesCrossed(script: *mut script_t) -> c_int {
    (*script).line.wrapping_sub((*script).lastline)
}

#[no_mangle]
pub unsafe extern "C" fn ScriptSkipTo(script: *mut script_t, value: *mut c_char) -> c_int {
    let firstchar = *value;
    let len = strlen(value);
    loop {
        if PS_ReadWhiteSpace(script) == 0 {
            return 0;
        }
        if *(*script).script_p == firstchar && strncmp((*script).script_p, value, len) == 0 {
            return 1;
        }
        (*script).script_p = (*script).script_p.add(1);
    }
}

/// A new script_t with its text after it in one cleared block.
unsafe fn new_script(name: *const c_char, length: c_int) -> *mut script_t {
    let buffer = GetClearedMemory((size_of::<script_t>() as c_long + length as c_long + 1) as c_ulong);
    let script = buffer as *mut script_t;
    memzero(script);
    strcpy_bounded((*script).filename.as_mut_ptr(), name, 1024);
    (*script).buffer = (buffer as *mut c_char).add(size_of::<script_t>());
    *(*script).buffer.offset(length as isize) = 0;
    (*script).length = length;
    //pointer in script buffer
    (*script).script_p = (*script).buffer;
    //pointer in script buffer before reading token
    (*script).lastscript_p = (*script).buffer;
    //pointer to end of script buffer
    (*script).end_p = (*script).buffer.offset(length as isize);
    //set if there's a token available in script->token
    (*script).tokenavailable = 0;
    (*script).line = 1;
    (*script).lastline = 1;
    SetScriptPunctuations(script, null_mut());
    script
}

#[no_mangle]
pub unsafe extern "C" fn LoadScriptFile(filename: *const c_char) -> *mut script_t {
    let mut fp: fileHandle_t = 0;
    let mut pathname = [0 as c_char; MAX_QPATH];

    if strlen(basefolder.as_ptr()) != 0 {
        Com_sprintf(pathname.as_mut_ptr(), MAX_QPATH as c_int, c"%s/%s".as_ptr(), basefolder.as_ptr(), filename);
    } else {
        Com_sprintf(pathname.as_mut_ptr(), MAX_QPATH as c_int, c"%s".as_ptr(), filename);
    }
    let length = (botimport.FS_FOpenFile.unwrap())(pathname.as_ptr(), &mut fp, FS_READ);
    if fp == 0 {
        return null_mut();
    }

    let script = new_script(filename, length);
    (botimport.FS_Read.unwrap())((*script).buffer as _, length, fp);
    (botimport.FS_FCloseFile.unwrap())(fp);
    (*script).length = COM_Compress((*script).buffer);
    script
}

#[no_mangle]
pub unsafe extern "C" fn LoadScriptMemory(ptr: *mut c_char, length: c_int, name: *mut c_char) -> *mut script_t {
    let script = new_script(name, length);
    std::ptr::copy_nonoverlapping(ptr, (*script).buffer, length as usize);
    script
}

#[no_mangle]
pub unsafe extern "C" fn FreeScript(script: *mut script_t) {
    if !(*script).punctuationtable.is_null() {
        FreeMemory((*script).punctuationtable as _);
    }
    FreeMemory(script as _);
}

#[no_mangle]
pub unsafe extern "C" fn PS_SetBaseFolder(path: *mut c_char) {
    Com_sprintf(basefolder.as_mut_ptr(), MAX_QPATH as c_int, c"%s".as_ptr(), path);
}
