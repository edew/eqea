//! q_shared.c: string, parsing, byte-order and info-string routines.
//!
//! Written against the C line for line, on the C's own NUL-terminated
//! buffers, so the engine and the game modules keep calling it unchanged.
//! `char` is signed, as the engine is built (`-fsigned-char`): bytes from
//! 0x80 up compare below `' '`, so the tokenizer treats them as whitespace,
//! exactly as the C does.
//!
//! Where the C writes past a buffer, the port stops at the bound instead:
//! - `Com_sprintf`, `va` and `COM_ParseError`/`COM_ParseWarning` format
//!   with `snprintf` into the C's buffers (the C uses `vsprintf`), so an
//!   over-long result is cut at the buffer instead of overrunning it.
//!   `Com_sprintf` still stops with the C's ERR_FATAL when it would have
//!   overflowed its 32000-byte buffer.
//! - `Info_SetValueForKey` and `Info_SetValueForKey_Big` refuse a result
//!   of exactly MAX_INFO_STRING (BIG_INFO_STRING) characters, which the C
//!   accepts and writes one byte past its buffer (and the caller's).
//! - `Info_RemoveKey`'s overlapping `strcpy` is a `memmove`.
//! - `COM_ParseExt` ends a quoted token of MAX_TOKEN_CHARS or more
//!   characters (kept to its first MAX_TOKEN_CHARS) with a terminator at
//!   com_token[MAX_TOKEN_CHARS], one past the C's array, which the C
//!   writes into whatever follows it; the port's com_token has that byte.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use crate::libc::*;
use crate::{c, Fmt};
use q3types::{qboolean, qfalse, qtrue};
use std::ffi::{c_char, c_int, c_void};
use std::ptr::{addr_of, addr_of_mut, null_mut};

// q_shared.h's values (q3types), typed for array lengths and as the ints
// Com_Error takes
pub const MAX_TOKEN_CHARS: usize = q3types::MAX_TOKEN_CHARS as usize;
pub const MAX_INFO_STRING: usize = q3types::MAX_INFO_STRING as usize;
pub const MAX_INFO_KEY: usize = q3types::MAX_INFO_KEY as usize;
pub const MAX_INFO_VALUE: usize = q3types::MAX_INFO_VALUE as usize;
pub const BIG_INFO_STRING: usize = q3types::BIG_INFO_STRING as usize;
pub const BIG_INFO_KEY: usize = q3types::BIG_INFO_KEY as usize;
pub const BIG_INFO_VALUE: usize = q3types::BIG_INFO_VALUE as usize;
pub const MAX_QPATH: usize = q3types::MAX_QPATH as usize;
pub const Q_COLOR_ESCAPE: c_char = q3types::Q_COLOR_ESCAPE as c_char;

pub const ERR_FATAL: c_int = q3types::ERR_FATAL as c_int;
pub const ERR_DROP: c_int = q3types::ERR_DROP as c_int;

/// common.c's MAXPRINTMSG: the buffer Com_Printf, Com_DPrintf and
/// Com_Error format into
pub const MAXPRINTMSG: usize = 4096;

extern "C" {
    // The engine's (qcommon's common.rs) Com_Printf, Com_DPrintf and
    // Com_Error after their vsnprintf, with the message formatted (a test
    // links its own). Upward calls: resolved by the linker.
    fn Com_PrintString(msg: *const c_char);
    fn Com_DPrintString(msg: *const c_char);
    fn Com_ErrorString(level: c_int, msg: *const c_char) -> !;
}

/// `Com_Printf`'s formatting (com_printf!): into a MAXPRINTMSG buffer,
/// then to the engine
pub unsafe fn com_printf_fmt(f: Fmt) {
    let mut msg = [0 as c_char; MAXPRINTMSG];
    f(msg.as_mut_ptr(), MAXPRINTMSG);
    Com_PrintString(msg.as_ptr());
}

/// `Com_DPrintf`'s formatting (com_dprintf!). The arguments are evaluated
/// whether or not developer is set, as the C's are.
pub unsafe fn com_dprintf_fmt(f: Fmt) {
    let mut msg = [0 as c_char; MAXPRINTMSG];
    f(msg.as_mut_ptr(), MAXPRINTMSG);
    Com_DPrintString(msg.as_ptr());
}

/// `Com_Error`'s formatting (com_error!)
pub unsafe fn com_error_fmt(level: c_int, f: Fmt) -> ! {
    let mut msg = [0 as c_char; MAXPRINTMSG];
    f(msg.as_mut_ptr(), MAXPRINTMSG);
    Com_ErrorString(level, msg.as_ptr());
}

#[inline]
unsafe fn at(p: *const c_char) -> c_int {
    *p as c_int
}

/// `Q_IsColorString(p)`
#[inline]
pub unsafe fn Q_IsColorString(p: *const c_char) -> bool {
    !p.is_null() && *p == Q_COLOR_ESCAPE && *p.add(1) != 0 && *p.add(1) != Q_COLOR_ESCAPE
}

pub extern "C" fn Com_Clamp(min: f32, max: f32, value: f32) -> f32 {
    if value < min {
        return min;
    }
    if value > max {
        return max;
    }
    value
}

#[no_mangle]
pub unsafe extern "C" fn COM_SkipPath(mut pathname: *mut c_char) -> *mut c_char {
    let mut last = pathname;
    while *pathname != 0 {
        if *pathname == b'/' as c_char {
            last = pathname.add(1);
        }
        pathname = pathname.add(1);
    }
    last
}

#[no_mangle]
pub unsafe extern "C" fn COM_StripExtension(mut in_: *const c_char, mut out: *mut c_char) {
    while *in_ != 0 && *in_ != b'.' as c_char {
        *out = *in_;
        out = out.add(1);
        in_ = in_.add(1);
    }
    *out = 0;
}

#[no_mangle]
pub unsafe extern "C" fn COM_DefaultExtension(path: *mut c_char, maxSize: c_int, extension: *const c_char) {
    let mut old_path = [0 as c_char; MAX_QPATH];
    // if path doesn't have a .EXT, append extension (extension should
    // include the .). The C starts at path[-1] for an empty path and reads
    // below it; the port starts at path itself.
    let len = strlen(path);
    let mut src = if len == 0 { path } else { path.add(len - 1) };
    while *src != b'/' as c_char && src != path {
        if *src == b'.' as c_char {
            return; // it has an extension
        }
        src = src.sub(1);
    }
    Q_strncpyz(old_path.as_mut_ptr(), path, MAX_QPATH as c_int);
    com_sprintf!(path, maxSize, c!("%s%s"), old_path.as_ptr(), extension);
}

// ---- byte order ----------------------------------------------------------

#[no_mangle]
pub extern "C" fn ShortSwap(l: i16) -> i16 {
    let b1 = (l & 255) as u8 as c_int;
    let b2 = ((l >> 8) & 255) as u8 as c_int;
    ((b1 << 8) + b2) as i16
}

pub extern "C" fn LongSwap(l: c_int) -> c_int {
    let b1 = (l & 255) as u8 as c_int;
    let b2 = ((l >> 8) & 255) as u8 as c_int;
    let b3 = ((l >> 16) & 255) as u8 as c_int;
    let b4 = ((l >> 24) & 255) as u8 as c_int;
    (b1 << 24).wrapping_add(b2 << 16).wrapping_add(b3 << 8).wrapping_add(b4)
}

// ---- parsing -------------------------------------------------------------

/// q_shared.c's statics whose results a caller holds (com_token, va's and
/// Info_ValueForKey's buffers) and com_lines. Each of id's module .so files
/// had its own copy; the modules are linked into the executable here, so
/// the engine's copy is ENGINE and every module crate keeps its own
/// ([`module_statics!`](crate::module_statics)), which a syscall into the
/// engine leaves alone.
pub struct SharedStatics {
    /// One byte longer than the C's: a quoted token of MAX_TOKEN_CHARS or
    /// more characters ends with com_token[MAX_TOKEN_CHARS] = 0 (see the
    /// module doc)
    com_token: [c_char; MAX_TOKEN_CHARS + 1],
    com_lines: c_int,
    va_string: [[c_char; SPRINTF_BIG]; 2],
    va_index: c_int,
    va_scratch: [c_char; SPRINTF_BIG],
    info_value: [[c_char; BIG_INFO_VALUE]; 2],
    info_valueindex: c_int,
}

impl SharedStatics {
    /// All zero, as the C's statics start
    pub const fn new() -> SharedStatics {
        SharedStatics {
            com_token: [0; MAX_TOKEN_CHARS + 1],
            com_lines: 0,
            va_string: [[0; SPRINTF_BIG]; 2],
            va_index: 0,
            va_scratch: [0; SPRINTF_BIG],
            info_value: [[0; BIG_INFO_VALUE]; 2],
            info_valueindex: 0,
        }
    }
}

impl Default for SharedStatics {
    fn default() -> SharedStatics {
        SharedStatics::new()
    }
}

/// The engine's (and the tests') copy
static mut ENGINE: SharedStatics = SharedStatics::new();
static mut com_parsename: [c_char; MAX_TOKEN_CHARS] = [0; MAX_TOKEN_CHARS];

#[inline]
fn engine() -> *mut SharedStatics {
    &raw mut ENGINE
}

/// Starts the parse session the tests compare from: line 0, and the name
/// COM_ParseError and COM_ParseWarning print. The engine never starts one.
/// Not behind a feature: one on q3shared would change the hash of every
/// crate built on it in a test run that enables it (the module lockstep
/// tests read the modules' symbol names).
#[doc(hidden)]
pub unsafe fn COM_BeginParseSession(name: *const c_char) {
    (*engine()).com_lines = 0;
    com_sprintf!(addr_of_mut!(com_parsename) as *mut c_char, MAX_TOKEN_CHARS as c_int, c!("%s"), name);
}

/// The parse session's line, for the tests.
#[doc(hidden)]
pub unsafe fn COM_GetCurrentParseLine() -> c_int {
    (*engine()).com_lines
}

#[no_mangle]
pub unsafe extern "C" fn COM_Parse(data_p: *mut *mut c_char) -> *mut c_char {
    com_parse_in(engine(), data_p)
}

/// COM_Parse on `st`'s statics
pub unsafe fn com_parse_in(st: *mut SharedStatics, data_p: *mut *mut c_char) -> *mut c_char {
    com_parse_ext_in(st, data_p, qtrue)
}

static mut parse_error_string: [c_char; 4096] = [0; 4096];

/// COM_ParseError (com_parse_error!)
pub unsafe fn com_parse_error_fmt(f: Fmt) {
    let s = addr_of_mut!(parse_error_string) as *mut c_char;
    f(s, 4096);
    com_printf!(c!("ERROR: %s, line %d: %s\n"), addr_of!(com_parsename) as *const c_char, (*engine()).com_lines, s);
}

static mut parse_warning_string: [c_char; 4096] = [0; 4096];

/// COM_ParseWarning (com_parse_warning!)
pub unsafe fn com_parse_warning_fmt(f: Fmt) {
    let s = addr_of_mut!(parse_warning_string) as *mut c_char;
    f(s, 4096);
    com_printf!(c!("WARNING: %s, line %d: %s\n"), addr_of!(com_parsename) as *const c_char, (*engine()).com_lines, s);
}

unsafe fn skip_whitespace(st: *mut SharedStatics, mut data: *mut c_char, has_new_lines: &mut bool) -> *mut c_char {
    loop {
        let c = at(data);
        if c > b' ' as c_int {
            break;
        }
        if c == 0 {
            return null_mut();
        }
        if c == b'\n' as c_int {
            (*st).com_lines += 1;
            *has_new_lines = true;
        }
        data = data.add(1);
    }
    data
}

#[no_mangle]
pub unsafe extern "C" fn COM_Compress(data_p: *mut c_char) -> c_int {
    let mut in_ = data_p;
    let mut out = data_p;
    let mut newline = false;
    let mut whitespace = false;
    if !in_.is_null() {
        loop {
            let mut c = at(in_);
            if c == 0 {
                break;
            }
            if c == b'/' as c_int && at(in_.add(1)) == b'/' as c_int {
                // skip double slash comments
                while *in_ != 0 && *in_ != b'\n' as c_char {
                    in_ = in_.add(1);
                }
            } else if c == b'/' as c_int && at(in_.add(1)) == b'*' as c_int {
                // skip /* */ comments
                while *in_ != 0 && (*in_ != b'*' as c_char || *in_.add(1) != b'/' as c_char) {
                    in_ = in_.add(1);
                }
                if *in_ != 0 {
                    in_ = in_.add(2);
                }
            } else if c == b'\n' as c_int || c == b'\r' as c_int {
                newline = true;
                in_ = in_.add(1);
            } else if c == b' ' as c_int || c == b'\t' as c_int {
                whitespace = true;
                in_ = in_.add(1);
            } else {
                // an actual token: a pending newline counts as whitespace
                if newline {
                    *out = b'\n' as c_char;
                    out = out.add(1);
                    newline = false;
                    whitespace = false;
                }
                if whitespace {
                    *out = b' ' as c_char;
                    out = out.add(1);
                    whitespace = false;
                }
                if c == b'"' as c_int {
                    // copy quoted strings unmolested
                    *out = c as c_char;
                    out = out.add(1);
                    in_ = in_.add(1);
                    loop {
                        c = at(in_);
                        if c != 0 && c != b'"' as c_int {
                            *out = c as c_char;
                            out = out.add(1);
                            in_ = in_.add(1);
                        } else {
                            break;
                        }
                    }
                    if c == b'"' as c_int {
                        *out = c as c_char;
                        out = out.add(1);
                        in_ = in_.add(1);
                    }
                } else {
                    *out = c as c_char;
                    out = out.add(1);
                    in_ = in_.add(1);
                }
            }
        }
    }
    // the C writes the terminator through a NULL data_p too
    if out.is_null() {
        return 0;
    }
    *out = 0;
    out.offset_from(data_p) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn COM_ParseExt(data_p: *mut *mut c_char, allowLineBreaks: qboolean) -> *mut c_char {
    com_parse_ext_in(engine(), data_p, allowLineBreaks)
}

/// COM_ParseExt on `st`'s statics
pub unsafe fn com_parse_ext_in(st: *mut SharedStatics, data_p: *mut *mut c_char, allowLineBreaks: qboolean) -> *mut c_char {
    let mut c: c_int;
    let mut len: usize = 0;
    let mut has_new_lines = false;
    let tok = addr_of_mut!((*st).com_token) as *mut c_char;

    let mut data = *data_p;
    *tok = 0;

    // make sure incoming data is valid
    if data.is_null() {
        *data_p = null_mut();
        return tok;
    }

    loop {
        // skip whitespace
        data = skip_whitespace(st, data, &mut has_new_lines);
        if data.is_null() {
            *data_p = null_mut();
            return tok;
        }
        if has_new_lines && allowLineBreaks == 0 {
            *data_p = data;
            return tok;
        }

        c = at(data);

        if c == b'/' as c_int && at(data.add(1)) == b'/' as c_int {
            // skip double slash comments
            data = data.add(2);
            while *data != 0 && *data != b'\n' as c_char {
                data = data.add(1);
            }
        } else if c == b'/' as c_int && at(data.add(1)) == b'*' as c_int {
            // skip /* */ comments
            data = data.add(2);
            while *data != 0 && (*data != b'*' as c_char || *data.add(1) != b'/' as c_char) {
                data = data.add(1);
            }
            if *data != 0 {
                data = data.add(2);
            }
        } else {
            break;
        }
    }

    // handle quoted strings
    if c == b'"' as c_int {
        data = data.add(1);
        loop {
            c = at(data);
            data = data.add(1);
            if c == b'"' as c_int || c == 0 {
                *tok.add(len) = 0;
                *data_p = data;
                return tok;
            }
            if len < MAX_TOKEN_CHARS {
                *tok.add(len) = c as c_char;
                len += 1;
            }
        }
    }

    // parse a regular word
    loop {
        if len < MAX_TOKEN_CHARS {
            *tok.add(len) = c as c_char;
            len += 1;
        }
        data = data.add(1);
        c = at(data);
        if c == b'\n' as c_int {
            (*st).com_lines += 1;
        }
        if c <= 32 {
            break;
        }
    }

    if len == MAX_TOKEN_CHARS {
        len = 0;
    }
    *tok.add(len) = 0;

    *data_p = data;
    tok
}

pub unsafe extern "C" fn COM_MatchToken(buf_p: *mut *mut c_char, match_: *mut c_char) {
    com_match_token_in(engine(), buf_p, match_)
}

/// COM_MatchToken on `st`'s statics
pub unsafe fn com_match_token_in(st: *mut SharedStatics, buf_p: *mut *mut c_char, match_: *mut c_char) {
    let token = com_parse_in(st, buf_p);
    if strcmp(token, match_) != 0 {
        com_error!(ERR_DROP, c!("MatchToken: %s != %s"), token, match_);
    }
}

#[no_mangle]
pub unsafe extern "C" fn SkipBracedSection(program: *mut *mut c_char) {
    skip_braced_section_in(engine(), program)
}

/// SkipBracedSection on `st`'s statics
pub unsafe fn skip_braced_section_in(st: *mut SharedStatics, program: *mut *mut c_char) {
    let mut depth = 0;
    loop {
        let token = com_parse_ext_in(st, program, qtrue);
        if *token.add(1) == 0 {
            if *token == b'{' as c_char {
                depth += 1;
            } else if *token == b'}' as c_char {
                depth -= 1;
            }
        }
        if !(depth != 0 && !(*program).is_null()) {
            break;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn SkipRestOfLine(data: *mut *mut c_char) {
    skip_rest_of_line_in(engine(), data)
}

/// SkipRestOfLine on `st`'s statics
pub unsafe fn skip_rest_of_line_in(st: *mut SharedStatics, data: *mut *mut c_char) {
    let mut p = *data;
    loop {
        let c = at(p);
        p = p.add(1);
        if c == 0 {
            break;
        }
        if c == b'\n' as c_int {
            (*st).com_lines += 1;
            break;
        }
    }
    *data = p;
}

pub unsafe extern "C" fn Parse1DMatrix(buf_p: *mut *mut c_char, x: c_int, m: *mut f32) {
    parse_1d_matrix_in(engine(), buf_p, x, m)
}

/// Parse1DMatrix on `st`'s statics
pub unsafe fn parse_1d_matrix_in(st: *mut SharedStatics, buf_p: *mut *mut c_char, x: c_int, m: *mut f32) {
    com_match_token_in(st, buf_p, c!("(") as *mut c_char);
    for i in 0..x.max(0) as usize {
        let token = com_parse_in(st, buf_p);
        *m.add(i) = atof(token) as f32;
    }
    com_match_token_in(st, buf_p, c!(")") as *mut c_char);
}

pub unsafe extern "C" fn Parse2DMatrix(buf_p: *mut *mut c_char, y: c_int, x: c_int, m: *mut f32) {
    parse_2d_matrix_in(engine(), buf_p, y, x, m)
}

/// Parse2DMatrix on `st`'s statics
pub unsafe fn parse_2d_matrix_in(st: *mut SharedStatics, buf_p: *mut *mut c_char, y: c_int, x: c_int, m: *mut f32) {
    com_match_token_in(st, buf_p, c!("(") as *mut c_char);
    for i in 0..y.max(0) {
        parse_1d_matrix_in(st, buf_p, x, m.offset((i * x) as isize));
    }
    com_match_token_in(st, buf_p, c!(")") as *mut c_char);
}

// ---- library replacement functions ---------------------------------------

pub extern "C" fn Q_isprint(c: c_int) -> c_int {
    (0x20..=0x7E).contains(&c) as c_int
}

pub extern "C" fn Q_islower(c: c_int) -> c_int {
    (b'a' as c_int..=b'z' as c_int).contains(&c) as c_int
}

pub extern "C" fn Q_isupper(c: c_int) -> c_int {
    (b'A' as c_int..=b'Z' as c_int).contains(&c) as c_int
}

pub extern "C" fn Q_isalpha(c: c_int) -> c_int {
    (Q_islower(c) != 0 || Q_isupper(c) != 0) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn Q_strrchr(string: *const c_char, c: c_int) -> *mut c_char {
    let cc = c as c_char;
    let mut s = string as *mut c_char;
    let mut sp: *mut c_char = null_mut();
    while *s != 0 {
        if *s == cc {
            sp = s;
        }
        s = s.add(1);
    }
    if cc == 0 {
        sp = s;
    }
    sp
}

/// Safe strncpy that ensures a trailing zero. Like the C it zero-fills the
/// rest of dest (strncpy).
#[no_mangle]
pub unsafe extern "C" fn Q_strncpyz(dest: *mut c_char, src: *const c_char, destsize: c_int) {
    if dest.is_null() {
        com_error!(ERR_FATAL, c!("Q_strncpyz: NULL dest"));
    }
    if src.is_null() {
        com_error!(ERR_FATAL, c!("Q_strncpyz: NULL src"));
    }
    if destsize < 1 {
        com_error!(ERR_FATAL, c!("Q_strncpyz: destsize < 1"));
    }
    strncpy(dest, src, (destsize - 1) as usize);
    *dest.add((destsize - 1) as usize) = 0;
}

#[no_mangle]
pub unsafe extern "C" fn Q_stricmpn(mut s1: *const c_char, mut s2: *const c_char, mut n: c_int) -> c_int {
    if s1.is_null() {
        return if s2.is_null() { 0 } else { -1 };
    } else if s2.is_null() {
        return 1;
    }
    loop {
        let mut c1 = at(s1);
        let mut c2 = at(s2);
        s1 = s1.add(1);
        s2 = s2.add(1);

        let was = n;
        n = n.wrapping_sub(1);
        if was == 0 {
            return 0; // strings are equal until end point
        }

        if c1 != c2 {
            if (b'a' as c_int..=b'z' as c_int).contains(&c1) {
                c1 -= (b'a' - b'A') as c_int;
            }
            if (b'a' as c_int..=b'z' as c_int).contains(&c2) {
                c2 -= (b'a' - b'A') as c_int;
            }
            if c1 != c2 {
                return if c1 < c2 { -1 } else { 1 };
            }
        }
        if c1 == 0 {
            break;
        }
    }
    0 // strings are equal
}

#[no_mangle]
pub unsafe extern "C" fn Q_strncmp(mut s1: *const c_char, mut s2: *const c_char, mut n: c_int) -> c_int {
    loop {
        let c1 = at(s1);
        let c2 = at(s2);
        s1 = s1.add(1);
        s2 = s2.add(1);

        let was = n;
        n = n.wrapping_sub(1);
        if was == 0 {
            return 0; // strings are equal until end point
        }

        if c1 != c2 {
            return if c1 < c2 { -1 } else { 1 };
        }
        if c1 == 0 {
            break;
        }
    }
    0 // strings are equal
}

#[no_mangle]
pub unsafe extern "C" fn Q_stricmp(s1: *const c_char, s2: *const c_char) -> c_int {
    if !s1.is_null() && !s2.is_null() {
        Q_stricmpn(s1, s2, 99999)
    } else {
        -1
    }
}

#[no_mangle]
pub unsafe extern "C" fn Q_strlwr(s1: *mut c_char) -> *mut c_char {
    let mut s = s1;
    while *s != 0 {
        *s = tolower(at(s)) as c_char;
        s = s.add(1);
    }
    s1
}

pub unsafe extern "C" fn Q_strupr(s1: *mut c_char) -> *mut c_char {
    let mut s = s1;
    while *s != 0 {
        *s = toupper(at(s)) as c_char;
        s = s.add(1);
    }
    s1
}

/// never goes past bounds or leaves without a terminating 0
#[no_mangle]
pub unsafe extern "C" fn Q_strcat(dest: *mut c_char, size: c_int, src: *const c_char) {
    let l1 = strlen(dest) as c_int;
    if l1 >= size {
        com_error!(ERR_FATAL, c!("Q_strcat: already overflowed"));
    }
    Q_strncpyz(dest.add(l1 as usize), src, size - l1);
}

#[no_mangle]
pub unsafe extern "C" fn Q_PrintStrlen(string: *const c_char) -> c_int {
    if string.is_null() {
        return 0;
    }
    let mut len = 0;
    let mut p = string;
    while *p != 0 {
        if Q_IsColorString(p) {
            p = p.add(2);
            continue;
        }
        p = p.add(1);
        len += 1;
    }
    len
}

#[no_mangle]
pub unsafe extern "C" fn Q_CleanStr(string: *mut c_char) -> *mut c_char {
    let mut s = string;
    let mut d = string;
    loop {
        let c = at(s);
        if c == 0 {
            break;
        }
        if Q_IsColorString(s) {
            s = s.add(1);
        } else if (0x20..=0x7E).contains(&c) {
            *d = c as c_char;
            d = d.add(1);
        }
        s = s.add(1);
    }
    *d = 0;
    string
}

const SPRINTF_BIG: usize = 32000;

/// Com_sprintf (com_sprintf!): formatted into a 32000-byte buffer of its
/// own (the arguments may be `dest`), then copied
pub unsafe fn com_sprintf_fmt(dest: *mut c_char, size: c_int, f: Fmt) {
    let mut bigbuffer = [0 as c_char; SPRINTF_BIG];
    let len = f(bigbuffer.as_mut_ptr(), SPRINTF_BIG);
    if len as usize >= SPRINTF_BIG {
        com_error!(ERR_FATAL, c!("Com_sprintf: overflowed bigbuffer"));
    }
    if len >= size {
        com_printf!(c!("Com_sprintf: overflow of %i in %i\n"), len, size);
    }
    Q_strncpyz(dest, bigbuffer.as_ptr(), size);
}

/// va (va!): does a varargs printf into a temp buffer; two buffers in
/// turn so it can be nested once. The C evaluates the arguments (a nested
/// va among them) before it takes its buffer: here they are evaluated as
/// the format runs, so it formats into a scratch buffer first and takes
/// the next buffer after, which gives each call the buffer the C's would.
pub unsafe fn va_fmt(f: Fmt) -> *mut c_char {
    va_fmt_in(engine(), f)
}

/// va on `st`'s statics
pub unsafe fn va_fmt_in(st: *mut SharedStatics, f: Fmt) -> *mut c_char {
    let scratch = addr_of_mut!((*st).va_scratch) as *mut c_char;
    f(scratch, SPRINTF_BIG);
    let buf = (addr_of_mut!((*st).va_string) as *mut c_char).add(((*st).va_index & 1) as usize * SPRINTF_BIG);
    (*st).va_index = (*st).va_index.wrapping_add(1);
    strcpy(buf, scratch);
    buf
}

// ---- info strings --------------------------------------------------------

/// Searches the string for the given key and returns the associated value,
/// or an empty string.
#[no_mangle]
pub unsafe extern "C" fn Info_ValueForKey(s: *const c_char, key: *const c_char) -> *mut c_char {
    info_value_for_key_in(engine(), s, key)
}

/// Info_ValueForKey on `st`'s statics
pub unsafe fn info_value_for_key_in(st: *mut SharedStatics, mut s: *const c_char, key: *const c_char) -> *mut c_char {
    let mut pkey = [0 as c_char; BIG_INFO_KEY];
    if s.is_null() || key.is_null() {
        return c!("") as *mut c_char;
    }
    if strlen(s) >= BIG_INFO_STRING {
        com_error!(ERR_DROP, c!("Info_ValueForKey: oversize infostring"));
    }
    (*st).info_valueindex ^= 1;
    let value = (addr_of_mut!((*st).info_value) as *mut c_char).add((*st).info_valueindex as usize * BIG_INFO_VALUE);
    if *s == b'\\' as c_char {
        s = s.add(1);
    }
    loop {
        let mut o = pkey.as_mut_ptr();
        while *s != b'\\' as c_char {
            if *s == 0 {
                return c!("") as *mut c_char;
            }
            *o = *s;
            o = o.add(1);
            s = s.add(1);
        }
        *o = 0;
        s = s.add(1);

        o = value;
        while *s != b'\\' as c_char && *s != 0 {
            *o = *s;
            o = o.add(1);
            s = s.add(1);
        }
        *o = 0;

        if Q_stricmp(key, pkey.as_ptr()) == 0 {
            return value;
        }
        if *s == 0 {
            break;
        }
        s = s.add(1);
    }
    c!("") as *mut c_char
}

/// Used to iterate through all the key/value pairs in an info string
#[no_mangle]
pub unsafe extern "C" fn Info_NextPair(head: *mut *const c_char, key: *mut c_char, value: *mut c_char) {
    let mut s = *head;
    if *s == b'\\' as c_char {
        s = s.add(1);
    }
    *key = 0;
    *value = 0;

    let mut o = key;
    while *s != b'\\' as c_char {
        if *s == 0 {
            *o = 0;
            *head = s;
            return;
        }
        *o = *s;
        o = o.add(1);
        s = s.add(1);
    }
    *o = 0;
    s = s.add(1);

    o = value;
    while *s != b'\\' as c_char && *s != 0 {
        *o = *s;
        o = o.add(1);
        s = s.add(1);
    }
    *o = 0;
    *head = s;
}

unsafe fn info_remove_key(mut s: *mut c_char, key: *const c_char, max: usize, name: *const c_char) {
    if strlen(s) >= max {
        com_error!(ERR_DROP, c!("%s: oversize infostring"), name);
    }
    // pkey and value are MAX_INFO_KEY/VALUE (BIG_...) in the C: the length
    // check above keeps both inside them
    let mut pkey = [0 as c_char; BIG_INFO_KEY];
    let mut value = [0 as c_char; BIG_INFO_VALUE];
    if !strchr(key, b'\\' as c_int).is_null() {
        return;
    }
    loop {
        let start = s;
        if *s == b'\\' as c_char {
            s = s.add(1);
        }
        let mut o = pkey.as_mut_ptr();
        while *s != b'\\' as c_char {
            if *s == 0 {
                return;
            }
            *o = *s;
            o = o.add(1);
            s = s.add(1);
        }
        *o = 0;
        s = s.add(1);

        o = value.as_mut_ptr();
        while *s != b'\\' as c_char && *s != 0 {
            *o = *s;
            o = o.add(1);
            s = s.add(1);
        }
        *o = 0;

        if strcmp(key, pkey.as_ptr()) == 0 {
            // remove this part (strcpy in the C, which overlaps)
            memmove(start as *mut c_void, s as *const c_void, strlen(s) + 1);
            return;
        }
        if *s == 0 {
            return;
        }
    }
}

pub unsafe extern "C" fn Info_RemoveKey(s: *mut c_char, key: *const c_char) {
    info_remove_key(s, key, MAX_INFO_STRING, c!("Info_RemoveKey"));
}

pub unsafe extern "C" fn Info_RemoveKey_Big(s: *mut c_char, key: *const c_char) {
    info_remove_key(s, key, BIG_INFO_STRING, c!("Info_RemoveKey_Big"));
}

/// Some characters are illegal in info strings because they can mess up
/// the server's parsing
pub unsafe extern "C" fn Info_Validate(s: *const c_char) -> qboolean {
    if !strchr(s, b'"' as c_int).is_null() {
        return qfalse;
    }
    if !strchr(s, b';' as c_int).is_null() {
        return qfalse;
    }
    qtrue
}

/// The checks Info_SetValueForKey and _Big share; false if refused.
unsafe fn info_check(key: *const c_char, value: *const c_char) -> bool {
    if !strchr(key, b'\\' as c_int).is_null() || !strchr(value, b'\\' as c_int).is_null() {
        com_printf!(c!("Can't use keys or values with a \\\n"));
        return false;
    }
    if !strchr(key, b';' as c_int).is_null() || !strchr(value, b';' as c_int).is_null() {
        com_printf!(c!("Can't use keys or values with a semicolon\n"));
        return false;
    }
    if !strchr(key, b'"' as c_int).is_null() || !strchr(value, b'"' as c_int).is_null() {
        com_printf!(c!("Can't use keys or values with a \"\n"));
        return false;
    }
    true
}

/// Changes or adds a key/value pair
#[no_mangle]
pub unsafe extern "C" fn Info_SetValueForKey(s: *mut c_char, key: *const c_char, value: *const c_char) {
    let mut newi = [0 as c_char; MAX_INFO_STRING];
    if strlen(s) >= MAX_INFO_STRING {
        com_error!(ERR_DROP, c!("Info_SetValueForKey: oversize infostring"));
    }
    if !info_check(key, value) {
        return;
    }
    Info_RemoveKey(s, key);
    if value.is_null() || strlen(value) == 0 {
        return;
    }
    com_sprintf!(newi.as_mut_ptr(), MAX_INFO_STRING as c_int, c!("\\%s\\%s"), key, value);
    // the C refuses only > MAX_INFO_STRING, and at exactly that length
    // writes the terminator past newi and s
    if strlen(newi.as_ptr()) + strlen(s) >= MAX_INFO_STRING {
        com_printf!(c!("Info string length exceeded\n"));
        return;
    }
    let n = strlen(newi.as_ptr());
    let m = strlen(s);
    memcpy(newi.as_mut_ptr().add(n) as *mut c_void, s as *const c_void, m + 1);
    memcpy(s as *mut c_void, newi.as_ptr() as *const c_void, n + m + 1);
}

/// Changes or adds a key/value pair
pub unsafe extern "C" fn Info_SetValueForKey_Big(s: *mut c_char, key: *const c_char, value: *const c_char) {
    let mut newi = [0 as c_char; BIG_INFO_STRING];
    if strlen(s) >= BIG_INFO_STRING {
        com_error!(ERR_DROP, c!("Info_SetValueForKey: oversize infostring"));
    }
    if !info_check(key, value) {
        return;
    }
    Info_RemoveKey_Big(s, key);
    if value.is_null() || strlen(value) == 0 {
        return;
    }
    com_sprintf!(newi.as_mut_ptr(), BIG_INFO_STRING as c_int, c!("\\%s\\%s"), key, value);
    // as Info_SetValueForKey: the C writes one byte past s at exactly
    // BIG_INFO_STRING
    if strlen(newi.as_ptr()) + strlen(s) >= BIG_INFO_STRING {
        com_printf!(c!("BIG Info string length exceeded\n"));
        return;
    }
    strcat(s, newi.as_ptr());
}

/// The C variadic entry points of this file, for the C oracles the tests
/// link (feature c-variadics), which call them by name: Rust code uses
/// va!, com_sprintf!, com_parse_error! and com_parse_warning!.
#[cfg(feature = "c-variadics")]
mod entry {
    use super::*;
    use crate::VaList;

    unsafe extern "C" fn va_v(format: *const c_char, ap: VaList) -> *mut c_char {
        va_fmt(&mut |b, n| vsnprintf(b, n, format, ap))
    }
    unsafe extern "C" fn com_sprintf_v(dest: *mut c_char, size: c_int, fmt: *const c_char, ap: VaList) {
        com_sprintf_fmt(dest, size, &mut |b, n| vsnprintf(b, n, fmt, ap))
    }
    unsafe extern "C" fn com_parse_error_v(format: *const c_char, ap: VaList) {
        com_parse_error_fmt(&mut |b, n| vsnprintf(b, n, format, ap))
    }
    unsafe extern "C" fn com_parse_warning_v(format: *const c_char, ap: VaList) {
        com_parse_warning_fmt(&mut |b, n| vsnprintf(b, n, format, ap))
    }
    crate::variadic!(va / 1 => va_v);
    crate::variadic!(Com_sprintf / 3 => com_sprintf_v);
    crate::variadic!(COM_ParseError / 1 => com_parse_error_v);
    crate::variadic!(COM_ParseWarning / 1 => com_parse_warning_v);
}
