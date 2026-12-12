//! l_script.c: the lexical parser the precompiler (l_precomp.c) and the
//! BSP entity parser read tokens with: strings, literals, numbers (with
//! their value in an x87 long double, see `ldouble`), names and
//! punctuations, as the C reads them with BOTLIB, PUNCTABLE, NUMBERVALUE,
//! BINARYNUMBERS and DOLLAR defined.
//!
//! Found in the C, and what the port does instead:
//! - `ScriptError`/`ScriptWarning` format into a 1024-byte buffer with
//!   `vsprintf`; the port uses `snprintf`, cutting a longer message.
//! - `PS_ExpectTokenType` prints its `str` buffer without having written
//!   it when the expected type or number subtype is none of the ones it
//!   names; the port starts it empty. For a punctuation it passes a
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
//! - With SCFL_PRIMITIVE, `PS_ReadPrimitive` at a ';' returns an empty
//!   token without moving on, so a loop of reads to the end never ends.
//!   The port does the same.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long, c_ulong, CStr};

use crate::ldouble::LongDouble;
use crate::shared::*;

macro_rules! punc {
    ($($s:literal => $n:expr),* $(,)?) => {
        [$(punctuation_t { p: cs!($s), n: $n },)*]
    };
}

/// l_script.c's `default_punctuations`, longer punctuations first. The C
/// linked them into each script's table through their `next` fields; the
/// tables are the scripts' own now (`script_t::punctuationtable`), so this
/// is a constant.
pub(crate) static DEFAULT_PUNCTUATIONS: [punctuation_t; 52] = punc![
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

const MAX_TOKEN_U: usize = MAX_TOKEN as usize;

/// The script's character at the read position
#[inline]
fn cur(script: &script_t) -> c_char {
    script.buffer[script.script_p]
}

/// The script's character `off` past the read position
#[inline]
fn at(script: &script_t, off: usize) -> c_char {
    script.buffer[script.script_p + off]
}

/// The length of the C string in a buffer
#[inline]
fn strlen(s: &[c_char]) -> usize {
    s.iter().position(|&c| c == 0).unwrap_or(s.len())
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

/// Builds `script.punctuationtable` for `punctuations`: per first
/// character the indices of the punctuations, longer ones first (a new one
/// goes before the first shorter one, else last).
pub(crate) fn PS_CreatePunctuationTable(script: &mut script_t, punctuations: &'static [punctuation_t]) {
    //the table
    script.punctuationtable = vec![Vec::new(); 256];
    //add the punctuations in the list to the punctuation table
    for (i, newp) in punctuations.iter().enumerate() {
        let Some(s) = newp.p.to_bytes().first().and_then(|&c| slot(c as c_char)) else { continue };
        let newlen = newp.p.to_bytes().len();
        //sort the punctuations in this table entry on length (longer punctuations first)
        let list = &mut script.punctuationtable[s];
        let at = list
            .iter()
            .position(|&j| punctuations[j as usize].p.to_bytes().len() < newlen)
            .unwrap_or(list.len());
        list.insert(at, i as u8);
    }
}

/// `ScriptError`'s print, of the text `ScriptError!` formatted
pub(crate) fn script_error(script: &script_t, text: &CStr) {
    if script.flags & SCFL_NOERRORS != 0 {
        return;
    }
    bprint!(PRT_ERROR, "file %s, line %d: %s\n", script.filename, script.line, text);
}

/// `ScriptWarning`'s print, of the text `ScriptWarning!` formatted
pub(crate) fn script_warning(script: &script_t, text: &CStr) {
    if script.flags & SCFL_NOWARNINGS != 0 {
        return;
    }
    bprint!(PRT_WARNING, "file %s, line %d: %s\n", script.filename, script.line, text);
}

/// `p` None: the default punctuations
pub(crate) fn SetScriptPunctuations(script: &mut script_t, p: Option<&'static [punctuation_t]>) {
    let p: &'static [punctuation_t] = p.unwrap_or(&DEFAULT_PUNCTUATIONS);
    PS_CreatePunctuationTable(script, p);
    script.punctuations = p;
}

/// Reads spaces, tabs, C-like comments etc. When a newline character is
/// found the scripts line counter is increased.
pub(crate) fn PS_ReadWhiteSpace(script: &mut script_t) -> c_int {
    loop {
        //skip white space
        while cur(script) <= ch(b' ') {
            if cur(script) == 0 {
                return 0;
            }
            if cur(script) == ch(b'\n') {
                script.line += 1;
            }
            script.script_p += 1;
        }
        //skip comments
        if cur(script) == ch(b'/') {
            //comments //
            if at(script, 1) == ch(b'/') {
                script.script_p += 1;
                loop {
                    script.script_p += 1;
                    if cur(script) == 0 {
                        return 0;
                    }
                    if cur(script) == ch(b'\n') {
                        break;
                    }
                }
                script.line += 1;
                script.script_p += 1;
                if cur(script) == 0 {
                    return 0;
                }
                continue;
            }
            //comments /* */
            else if at(script, 1) == ch(b'*') {
                script.script_p += 1;
                loop {
                    script.script_p += 1;
                    if cur(script) == 0 {
                        return 0;
                    }
                    if cur(script) == ch(b'\n') {
                        script.line += 1;
                    }
                    if cur(script) == ch(b'*') && at(script, 1) == ch(b'/') {
                        break;
                    }
                }
                script.script_p += 1;
                if cur(script) == 0 {
                    return 0;
                }
                script.script_p += 1;
                if cur(script) == 0 {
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
pub(crate) fn PS_ReadEscapeCharacter(script: &mut script_t, chp: &mut c_char) -> c_int {
    let mut c: c_int;
    //step over the leading '\\'
    script.script_p += 1;
    //determine the escape character
    match cur(script) as u8 {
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
            script.script_p += 1;
            let mut val: c_int = 0;
            loop {
                c = cur(script) as c_int;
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
                script.script_p += 1;
            }
            script.script_p -= 1;
            if val > 0xFF {
                ScriptWarning!(script, c"too large value in escape character");
                val = 0xFF;
            }
            c = val;
        }
        _ => {
            //NOTE: decimal ASCII code, NOT octal
            if cur(script) < ch(b'0') || cur(script) > ch(b'9') {
                ScriptError!(script, c"unknown escape char");
            }
            let mut val: c_int = 0;
            loop {
                c = cur(script) as c_int;
                if c >= b'0' as c_int && c <= b'9' as c_int {
                    c -= b'0' as c_int;
                } else {
                    break;
                }
                val = val.wrapping_mul(10).wrapping_add(c);
                script.script_p += 1;
            }
            script.script_p -= 1;
            if val > 0xFF {
                ScriptWarning!(script, c"too large value in escape character");
                val = 0xFF;
            }
            c = val;
        }
    }
    //step over the escape character or the last digit of the number
    script.script_p += 1;
    //store the escape character
    *chp = c as c_char;
    //succesfully read escape character
    1
}

/// Reads C-like string. Escape characters are interpretted. Quotes are
/// included with the string. Reads two strings with a white space between
/// them as one string.
pub(crate) fn PS_ReadString(script: &mut script_t, token: &mut token_t, quote: c_int) -> c_int {
    let t = token;
    if quote == b'"' as c_int {
        t.type_ = TT_STRING;
    } else {
        t.type_ = TT_LITERAL;
    }

    let mut len: usize = 0;
    //leading quote
    t.string[len] = cur(script);
    len += 1;
    script.script_p += 1;
    loop {
        //minus 2 because trailing double quote and zero have to be appended
        if len >= MAX_TOKEN_U - 2 {
            ScriptError!(script, c"string longer than MAX_TOKEN = %d", MAX_TOKEN);
            return 0;
        }
        //if there is an escape character and
        //if escape characters inside a string are allowed
        if cur(script) == ch(b'\\') && script.flags & SCFL_NOSTRINGESCAPECHARS == 0 {
            if PS_ReadEscapeCharacter(script, &mut t.string[len]) == 0 {
                t.string[len] = 0;
                return 0;
            }
            len += 1;
        }
        //if a trailing quote
        else if cur(script) as c_int == quote {
            //step over the double quote
            script.script_p += 1;
            //if white spaces in a string are not allowed
            if script.flags & SCFL_NOSTRINGWHITESPACES != 0 {
                break;
            }
            let tmpscript_p = script.script_p;
            let tmpline = script.line;
            //read unusefull stuff between possible two following strings
            if PS_ReadWhiteSpace(script) == 0 {
                script.script_p = tmpscript_p;
                script.line = tmpline;
                break;
            }
            //if there's no leading double qoute
            if cur(script) as c_int != quote {
                script.script_p = tmpscript_p;
                script.line = tmpline;
                break;
            }
            //step over the new leading double quote
            script.script_p += 1;
        } else {
            if cur(script) == 0 {
                t.string[len] = 0;
                ScriptError!(script, c"missing trailing quote");
                return 0;
            }
            if cur(script) == ch(b'\n') {
                t.string[len] = 0;
                ScriptError!(script, c"newline inside string %s", t.string);
                return 0;
            }
            t.string[len] = cur(script);
            len += 1;
            script.script_p += 1;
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

pub(crate) fn PS_ReadName(script: &mut script_t, token: &mut token_t) -> c_int {
    let t = token;
    let mut len: usize = 0;
    t.type_ = TT_NAME;
    loop {
        t.string[len] = cur(script);
        len += 1;
        script.script_p += 1;
        if len >= MAX_TOKEN_U {
            ScriptError!(script, c"name longer than MAX_TOKEN = %d", MAX_TOKEN);
            return 0;
        }
        let c = cur(script) as u8;
        if !(c.is_ascii_lowercase() || c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_') {
            break;
        }
    }
    t.string[len] = 0;
    //the sub type is the length of the name
    t.subtype = len as c_int;
    1
}

/// The value of the number token `string` (NUL-terminated) of `subtype`
pub(crate) fn NumberValue(string: &[c_char], subtype: c_int, intvalue: &mut c_ulong, floatvalue: &mut LongDouble) {
    let mut dotfound: c_ulong = 0;
    // the C reads on past the terminator of a token's zeroed buffer
    let g = |i: usize| string.get(i).copied().unwrap_or(0);
    let mut i = 0usize;

    *intvalue = 0;
    *floatvalue = LongDouble::ZERO;
    let ten = LongDouble::from_f64(10.0);
    let digit = |c: c_char| LongDouble::from_i64((c as c_int - b'0' as c_int) as i64);
    //floating point number
    if subtype & TT_FLOAT != 0 {
        while g(i) != 0 {
            if g(i) == ch(b'.') {
                if dotfound != 0 {
                    return;
                }
                dotfound = 10;
                i += 1;
            }
            if dotfound != 0 {
                *floatvalue = (*floatvalue).add(digit(g(i)).div(LongDouble::from_u64(dotfound)));
                dotfound = dotfound.wrapping_mul(10);
            } else {
                *floatvalue = (*floatvalue).mul(ten).add(digit(g(i)));
            }
            // the C steps on past a terminator right after a dot, into the
            // rest of the token's zeroed buffer
            i += 1;
        }
        *intvalue = (*floatvalue).to_u64();
    } else if subtype & TT_DECIMAL != 0 {
        while g(i) != 0 {
            *intvalue = (*intvalue).wrapping_mul(10).wrapping_add((g(i) as c_int - b'0' as c_int) as c_long as c_ulong);
            i += 1;
        }
        *floatvalue = LongDouble::from_u64(*intvalue);
    } else if subtype & TT_HEX != 0 {
        //step over the leading 0x or 0X
        i += 2;
        while g(i) != 0 {
            *intvalue <<= 4;
            let c = g(i);
            let d = if c >= ch(b'a') && c <= ch(b'f') {
                c as c_int - b'a' as c_int + 10
            } else if c >= ch(b'A') && c <= ch(b'F') {
                c as c_int - b'A' as c_int + 10
            } else {
                c as c_int - b'0' as c_int
            };
            *intvalue = (*intvalue).wrapping_add(d as c_long as c_ulong);
            i += 1;
        }
        *floatvalue = LongDouble::from_u64(*intvalue);
    } else if subtype & TT_OCTAL != 0 {
        //step over the first zero
        i += 1;
        while g(i) != 0 {
            *intvalue = (*intvalue << 3).wrapping_add((g(i) as c_int - b'0' as c_int) as c_long as c_ulong);
            i += 1;
        }
        *floatvalue = LongDouble::from_u64(*intvalue);
    } else if subtype & TT_BINARY != 0 {
        //step over the leading 0b or 0B
        i += 2;
        while g(i) != 0 {
            *intvalue = (*intvalue << 1).wrapping_add((g(i) as c_int - b'0' as c_int) as c_long as c_ulong);
            i += 1;
        }
        *floatvalue = LongDouble::from_u64(*intvalue);
    }
}

pub(crate) fn PS_ReadNumber(script: &mut script_t, token: &mut token_t) -> c_int {
    let t = token;
    let mut len: usize = 0;
    let mut c: c_char;

    macro_rules! take {
        () => {{
            t.string[len] = cur(script);
            len += 1;
            script.script_p += 1;
        }};
    }

    t.type_ = TT_NUMBER;
    //check for a hexadecimal number
    if cur(script) == ch(b'0') && (at(script, 1) == ch(b'x') || at(script, 1) == ch(b'X')) {
        take!();
        take!();
        c = cur(script);
        //hexadecimal
        while (c >= ch(b'0') && c <= ch(b'9')) || (c >= ch(b'a') && c <= ch(b'f')) || (c >= ch(b'A') && c <= ch(b'A')) {
            take!();
            if len >= MAX_TOKEN_U {
                ScriptError!(script, c"hexadecimal number longer than MAX_TOKEN = %d", MAX_TOKEN);
                return 0;
            }
            c = cur(script);
        }
        t.subtype |= TT_HEX;
    }
    //check for a binary number
    else if cur(script) == ch(b'0') && (at(script, 1) == ch(b'b') || at(script, 1) == ch(b'B')) {
        take!();
        take!();
        c = cur(script);
        //binary
        while c == ch(b'0') || c == ch(b'1') {
            take!();
            if len >= MAX_TOKEN_U {
                ScriptError!(script, c"binary number longer than MAX_TOKEN = %d", MAX_TOKEN);
                return 0;
            }
            c = cur(script);
        }
        t.subtype |= TT_BINARY;
    } else {
        //decimal or octal integer or floating point number
        let mut octal = false;
        let mut dot = false;
        if cur(script) == ch(b'0') {
            octal = true;
        }
        loop {
            c = cur(script);
            if c == ch(b'.') {
                dot = true;
            } else if c == ch(b'8') || c == ch(b'9') {
                octal = false;
            } else if c < ch(b'0') || c > ch(b'9') {
                break;
            }
            take!();
            if len >= MAX_TOKEN_U - 1 {
                ScriptError!(script, c"number longer than MAX_TOKEN = %d", MAX_TOKEN);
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
        c = cur(script);
        //check for a LONG number
        if (c == ch(b'l') || c == ch(b'L')) && t.subtype & TT_LONG == 0 {
            script.script_p += 1;
            t.subtype |= TT_LONG;
        }
        //check for an UNSIGNED number
        else if (c == ch(b'u') || c == ch(b'U')) && t.subtype & (TT_UNSIGNED | TT_FLOAT) == 0 {
            script.script_p += 1;
            t.subtype |= TT_UNSIGNED;
        }
    }
    t.string[len] = 0;
    NumberValue(&t.string, t.subtype, &mut t.intvalue, &mut t.floatvalue);
    if t.subtype & TT_FLOAT == 0 {
        t.subtype |= TT_INTEGER;
    }
    1
}

pub(crate) fn PS_ReadPunctuation(script: &mut script_t, token: &mut token_t) -> c_int {
    let Some(s) = slot(cur(script)) else { return 0 };
    let punctuations = script.punctuations;
    for k in 0..script.punctuationtable[s].len() {
        let punc = &punctuations[script.punctuationtable[s][k] as usize];
        let p = chars(punc.p);
        let len = p.len();
        //if the script contains at least as much characters as the punctuation
        if script.script_p + len <= script.end_p {
            //if the script contains the punctuation
            if script.buffer[script.script_p..script.script_p + len] == *p {
                token.string = [0; MAX_TOKEN_U];
                token.string[..len].copy_from_slice(&p);
                script.script_p += len;
                token.type_ = TT_PUNCTUATION;
                //sub type is the number of the punctuation
                token.subtype = punc.n;
                return 1;
            }
        }
    }
    0
}

pub(crate) fn PS_ReadPrimitive(script: &mut script_t, token: &mut token_t) -> c_int {
    let mut len: usize = 0;
    while cur(script) > ch(b' ') && cur(script) != ch(b';') {
        if len >= MAX_TOKEN_U {
            ScriptError!(script, c"primitive token longer than MAX_TOKEN = %d", MAX_TOKEN);
            return 0;
        }
        token.string[len] = cur(script);
        len += 1;
        script.script_p += 1;
    }
    if len < MAX_TOKEN_U {
        token.string[len] = 0;
    }
    //copy the token into the script structure
    script.token = *token;
    //primitive reading successfull
    1
}

pub fn PS_ReadToken(script: &mut script_t, token: &mut token_t) -> c_int {
    //if there is a token available (from UnreadToken)
    if script.tokenavailable != 0 {
        script.tokenavailable = 0;
        *token = script.token;
        return 1;
    }
    //save script pointer
    script.lastscript_p = script.script_p;
    //save line counter
    script.lastline = script.line;
    //clear the token stuff
    *token = token_t::default();
    //start of the white space
    script.whitespace_p = script.script_p;
    token.whitespace_p = script.script_p;
    //read unusefull stuff
    if PS_ReadWhiteSpace(script) == 0 {
        return 0;
    }
    //end of the white space
    script.endwhitespace_p = script.script_p;
    token.endwhitespace_p = script.script_p;
    //line the token is on
    token.line = script.line;
    //number of lines crossed before token
    token.linescrossed = script.line.wrapping_sub(script.lastline);
    let c = cur(script);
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
    else if (c >= ch(b'0') && c <= ch(b'9')) || (c == ch(b'.') && at(script, 1) >= ch(b'0') && at(script, 1) <= ch(b'9')) {
        if PS_ReadNumber(script, token) == 0 {
            return 0;
        }
    }
    //if this is a primitive script
    else if script.flags & SCFL_PRIMITIVE != 0 {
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
        ScriptError!(script, c"can't read token");
        return 0;
    }
    //copy the token into the script structure
    script.token = *token;
    //succesfully read a token
    1
}

pub fn PS_ExpectTokenType(script: &mut script_t, type_: c_int, subtype: c_int, token: &mut token_t) -> c_int {
    // the C's `str` buffer, which it leaves unwritten for a type it names none of
    let mut s = String::new();

    if PS_ReadToken(script, token) == 0 {
        ScriptError!(script, c"couldn't read expected token");
        return 0;
    }
    if token.type_ != type_ {
        if type_ == TT_STRING {
            s = "string".into();
        }
        if type_ == TT_LITERAL {
            s = "literal".into();
        }
        if type_ == TT_NUMBER {
            s = "number".into();
        }
        if type_ == TT_NAME {
            s = "name".into();
        }
        if type_ == TT_PUNCTUATION {
            s = "punctuation".into();
        }
        ScriptError!(script, c"expected a %s, found %s", cstring(&s), token.string);
        return 0;
    }
    if token.type_ == TT_NUMBER {
        if (token.subtype & subtype) != subtype {
            if subtype & TT_DECIMAL != 0 {
                s = "decimal".into();
            }
            if subtype & TT_HEX != 0 {
                s = "hex".into();
            }
            if subtype & TT_OCTAL != 0 {
                s = "octal".into();
            }
            if subtype & TT_BINARY != 0 {
                s = "binary".into();
            }
            if subtype & TT_LONG != 0 {
                s.push_str(" long");
            }
            if subtype & TT_UNSIGNED != 0 {
                s.push_str(" unsigned");
            }
            if subtype & TT_FLOAT != 0 {
                s.push_str(" float");
            }
            if subtype & TT_INTEGER != 0 {
                s.push_str(" integer");
            }
            ScriptError!(script, c"expected %s, found %s", cstring(&s), token.string);
            return 0;
        }
    } else if token.type_ == TT_PUNCTUATION {
        if subtype < 0 {
            ScriptError!(script, c"BUG: wrong punctuation subtype");
            return 0;
        }
        if token.subtype != subtype {
            // the C reads the table at `subtype`, whatever it is
            let p = script.punctuations.get(subtype as usize).map_or(c"", |p| p.p);
            ScriptError!(script, c"expected %s, found %s", p, token.string);
            return 0;
        }
    }
    1
}

fn cstring(s: &str) -> std::ffi::CString {
    std::ffi::CString::new(s).unwrap()
}

/// in place, in a NUL-terminated buffer
pub(crate) fn StripDoubleQuotes(string: &mut [c_char]) {
    strip_quotes(string, ch(b'"'));
}

/// in place, in a NUL-terminated buffer
pub(crate) fn StripSingleQuotes(string: &mut [c_char]) {
    strip_quotes(string, ch(b'\''));
}

fn strip_quotes(string: &mut [c_char], quote: c_char) {
    if string[0] == quote {
        let n = strlen(string);
        string.copy_within(1..=n.min(string.len() - 1), 0);
    }
    // an empty string: the C reads the byte before it
    let n = strlen(string);
    if n > 0 && string[n - 1] == quote {
        string[n - 1] = 0;
    }
}

pub fn SetScriptFlags(script: &mut script_t, flags: c_int) {
    script.flags = flags;
}

/// returns true if at the end of the script
pub fn EndOfScript(script: &script_t) -> c_int {
    (script.script_p >= script.end_p) as c_int
}

/// A new script named `name` over `text` (its NUL-terminated copy)
fn new_script(name: &CStr, text: &[c_char]) -> Box<script_t> {
    let length = text.len();
    let mut buffer = text.to_vec();
    buffer.push(0);
    let mut script = Box::new(script_t {
        filename: [0; 1024],
        buffer,
        //pointer in script buffer
        script_p: 0,
        //pointer to end of script buffer
        end_p: length,
        //pointer in script buffer before reading token
        lastscript_p: 0,
        whitespace_p: 0,
        endwhitespace_p: 0,
        length: length as c_int,
        line: 1,
        lastline: 1,
        //set if there's a token available in script->token
        tokenavailable: 0,
        flags: 0,
        punctuations: &DEFAULT_PUNCTUATIONS,
        punctuationtable: Vec::new(),
        token: token_t::default(),
    });
    strcpy_bounded(&mut script.filename, &chars(name));
    SetScriptPunctuations(&mut script, None);
    script
}

/// `LoadScriptFile(filename)` with l_script's base folder (`basefolder`,
/// NUL-terminated; empty for none): the script, None if the file can't be opened
pub fn LoadScriptFile(filename: &CStr, basefolder: &[c_char]) -> Option<Box<script_t>> {
    let mut fp: fileHandle_t = 0;

    //the path, cut to MAX_QPATH - 1 as Com_sprintf does
    let mut path: Vec<u8> = Vec::new();
    if strlen(basefolder) != 0 {
        path.extend_from_slice(&bytes(basefolder)[..strlen(basefolder)]);
        path.push(b'/');
    }
    path.extend_from_slice(filename.to_bytes());
    path.truncate(MAX_QPATH - 1);
    let pathname = std::ffi::CString::new(path).unwrap();
    let length = botimport().FS_FOpenFile(&pathname, &mut fp, FS_READ);
    if fp == 0 {
        return None;
    }

    let mut text = vec![0 as c_char; length.max(0) as usize + 1];
    let n = text.len() - 1;
    with_bytes_mut(&mut text[..n], |b| botimport().FS_Read(b, fp));
    botimport().FS_FCloseFile(fp);
    // the script keeps the length of the file as its end, the compressed
    // text's length as its length
    let mut script = new_script(filename, &text[..n]);
    script.length = COM_Compress(&mut script.buffer);
    Some(script)
}

/// `LoadScriptMemory(ptr, length, name)`: a script over a copy of `text`
/// (to its first NUL, as the C's callers pass `strlen`)
pub fn LoadScriptMemory(text: &[c_char], name: &CStr) -> Box<script_t> {
    new_script(name, &text[..strlen(text)])
}

// FreeScript: dropping the Box. PS_SetBaseFolder: the base folder is
// Precomp's (PC_SetBaseFolder) and LoadScriptFile's parameter.
