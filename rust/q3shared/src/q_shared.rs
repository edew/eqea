//! q_shared.c: string, parsing, byte-order and info-string routines, with
//! safe signatures, and q_shared.h's constants that they and the modules
//! share.
//!
//! Strings in are `&CStr`; a buffer out (or edited in place) is a
//! `&mut [c_char]` whose length is the C's size argument; a string the C
//! returned in a static buffer is an owned `CString`; a pointer into the
//! argument is an offset or a suffix. A text being parsed is a cursor:
//! `&mut Option<&[c_char]>`, None being the C's NULL (the end of the text),
//! and the slice's end ending the text as a NUL byte does. `char` is
//! signed, as the engine is built (`-fsigned-char`): bytes from 0x80 up
//! compare below `' '`, so the tokenizer treats them as whitespace,
//! exactly as the C does.
//!
//! Where the C writes past a buffer, the port stops at the bound instead:
//! - `Com_sprintf` cuts an over-long result at the buffer (and ignores the
//!   C's overflow warning); it still stops with the C's ERR_FATAL when it
//!   would have overflowed its 32000-byte buffer.
//! - `Info_SetValueForKey` and `Info_SetValueForKey_Big` refuse a result
//!   of exactly MAX_INFO_STRING (BIG_INFO_STRING) characters, which the C
//!   accepts and writes one byte past its buffer (and the caller's).
//! - `COM_ParseExt` keeps a quoted token of MAX_TOKEN_CHARS or more
//!   characters to its first MAX_TOKEN_CHARS.
//!
//! The routines hold no state: a token, `va`'s string and Info_ValueForKey's
//! value are returned (the C's `com_lines` is not kept; nothing reads it).
//! `Com_Error` raises a [`ComError`](crate::error::ComError).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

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

pub use q3core::cstr_raw::{bytes, chars, cstr, with_bytes_mut};

use crate::error::{raise, ComError};
use crate::qvm_fmt::to_cstring;
use std::ffi::{c_char, c_int, CStr, CString};

/// The engine's console (qcommon's Com_Printf and Com_DPrintf after
/// their vsnprintf): where the routines' own messages go. Set once at
/// start; until then, and in a test that sets none, printing goes nowhere.
pub trait Console: Sync {
    fn print(&self, msg: &CStr);
    fn dprint(&self, msg: &CStr);
}

static CONSOLE: q3core::global::Slot<dyn Console> = q3core::global::Slot::new();

/// Sets where the routines' messages print
pub fn set_console(console: &'static dyn Console) {
    CONSOLE.set(Box::leak(Box::new(console)));
}

/// `Com_Printf` of an already formatted message
pub fn com_printf(msg: &CStr) {
    if let Some(c) = CONSOLE.try_get() {
        c.print(msg)
    }
}

/// `Com_DPrintf` of an already formatted message
pub fn com_dprintf(msg: &CStr) {
    if let Some(c) = CONSOLE.try_get() {
        c.dprint(msg)
    }
}

/// `Com_Printf`'s formatting for `com_printf!` (a [`crate::Fmt`])
pub fn com_printf_fmt(f: crate::Fmt) {
    let mut msg = [0 as c_char; MAXPRINTMSG];
    f(&mut msg[..MAXPRINTMSG - 1]);
    com_printf(&cstr(&msg));
}

/// `Com_DPrintf`'s formatting for `com_dprintf!`
pub fn com_dprintf_fmt(f: crate::Fmt) {
    let mut msg = [0 as c_char; MAXPRINTMSG];
    f(&mut msg[..MAXPRINTMSG - 1]);
    com_dprintf(&cstr(&msg));
}

/// `Com_Error`'s formatting for `com_error!`
pub fn com_error_fmt(level: c_int, f: crate::Fmt) -> ! {
    let mut msg = [0 as c_char; MAXPRINTMSG];
    f(&mut msg[..MAXPRINTMSG - 1]);
    com_error(level, cstr(&msg).to_bytes())
}

/// `Com_Error(level, "%s", msg)`: formatted into a MAXPRINTMSG buffer,
/// then raised
pub fn com_error(level: c_int, msg: &[u8]) -> ! {
    let n = msg.len().min(MAXPRINTMSG - 1);
    raise(ComError { code: level, message: to_cstring(msg[..n].to_vec()) })
}

/// The character at `i`, or the terminator past the end, as the signed
/// `char` the C reads
#[inline]
fn at(s: &[c_char], i: usize) -> c_int {
    s.get(i).map_or(0, |&c| c as c_int)
}

#[inline]
fn atb(s: &[u8], i: usize) -> c_int {
    s.get(i).map_or(0, |&c| c as c_char as c_int)
}

/// strlen of a buffer: up to its first NUL, or all of it
fn strlen(s: &[c_char]) -> usize {
    s.iter().position(|&c| c == 0).unwrap_or(s.len())
}

/// `Q_IsColorString(p)`: `p` is the rest of the string from the character
#[inline]
pub fn Q_IsColorString(p: &[c_char]) -> bool {
    at(p, 0) == Q_COLOR_ESCAPE as c_int && at(p, 1) != 0 && at(p, 1) != Q_COLOR_ESCAPE as c_int
}

pub fn Com_Clamp(min: f32, max: f32, value: f32) -> f32 {
    if value < min {
        return min;
    }
    if value > max {
        return max;
    }
    value
}

/// The file name after the last `/`
pub fn COM_SkipPath(pathname: &CStr) -> &CStr {
    let b = pathname.to_bytes_with_nul();
    let mut last = 0;
    for (i, &c) in pathname.to_bytes().iter().enumerate() {
        if c == b'/' {
            last = i + 1;
        }
    }
    CStr::from_bytes_with_nul(&b[last..]).unwrap_or(c"")
}

/// `in_` up to its first `.`, into `out` (stopping at `out`'s end)
pub fn COM_StripExtension(in_: &CStr, out: &mut [c_char]) {
    let mut n = 0;
    for c in chars(in_) {
        if c == b'.' as c_char || n + 1 >= out.len() {
            break;
        }
        out[n] = c;
        n += 1;
    }
    if n < out.len() {
        out[n] = 0;
    }
}

/// `COM_StripExtension(path, path)`
pub fn COM_StripExtension_in_place(path: &mut [c_char]) {
    let n = strlen(path);
    if let Some(dot) = path[..n].iter().position(|&c| c == b'.' as c_char) {
        path[dot] = 0;
    }
}

/// if path doesn't have a .EXT, append extension (extension should
/// include the .). `path.len()` is the C's maxSize. The C starts at
/// path[-1] for an empty path and reads below it; the port starts at path
/// itself.
pub fn COM_DefaultExtension(path: &mut [c_char], extension: &CStr) {
    let len = strlen(path);
    let mut src = if len == 0 { 0 } else { len - 1 };
    while at(path, src) != b'/' as c_int && src != 0 {
        if at(path, src) == b'.' as c_int {
            return; // it has an extension
        }
        src -= 1;
    }
    let mut old_path = [0 as c_char; MAX_QPATH];
    Q_strncpyz(&mut old_path, &cstr(path));
    let mut s = cstr(&old_path).to_bytes().to_vec();
    s.extend_from_slice(extension.to_bytes());
    Com_sprintf(path, &to_cstring(s));
}

// ---- byte order ----------------------------------------------------------

pub fn ShortSwap(l: i16) -> i16 {
    let b1 = (l & 255) as u8 as c_int;
    let b2 = ((l >> 8) & 255) as u8 as c_int;
    ((b1 << 8) + b2) as i16
}

pub fn LongSwap(l: i32) -> i32 {
    let b1 = (l & 255) as u8 as c_int;
    let b2 = ((l >> 8) & 255) as u8 as c_int;
    let b3 = ((l >> 16) & 255) as u8 as c_int;
    let b4 = ((l >> 24) & 255) as u8 as c_int;
    (b1 << 24).wrapping_add(b2 << 16).wrapping_add(b3 << 8).wrapping_add(b4)
}

// ---- parsing -------------------------------------------------------------

/// The text up to its first NUL
fn text<'a>(d: &'a [c_char]) -> &'a [c_char] {
    &d[..strlen(d)]
}

/// The cursor at `i` in `data` (past the end: the end)
fn at_cursor<'a>(data: &'a [c_char], i: usize) -> Option<&'a [c_char]> {
    Some(&data[i.min(data.len())..])
}

/// `COM_Parse`: the next token, with line breaks allowed
pub fn COM_Parse(data_p: &mut Option<&[c_char]>) -> CString {
    COM_ParseExt(data_p, true)
}

/// Parse a token out of a string. The cursor moves past the token, or
/// becomes None at the end of the text. The token is empty at the end of
/// the text, and, with `allow_line_breaks` false, at a line break.
pub fn COM_ParseExt<'a>(data_p: &mut Option<&'a [c_char]>, allow_line_breaks: bool) -> CString {
    let mut tok: Vec<u8> = Vec::new();
    let mut has_new_lines = false;

    // make sure incoming data is valid
    let Some(d) = *data_p else {
        return CString::default();
    };
    // (not `text(d)`: its strlen of the whole rest made every token O(n))
    let data = d;
    let mut i = 0;
    let mut c: c_int;

    loop {
        // skip whitespace
        loop {
            c = at(data, i);
            if c > b' ' as c_int {
                break;
            }
            if c == 0 {
                *data_p = None;
                return CString::default();
            }
            if c == b'\n' as c_int {
                has_new_lines = true;
            }
            i += 1;
        }
        if has_new_lines && !allow_line_breaks {
            *data_p = at_cursor(data, i);
            return CString::default();
        }

        c = at(data, i);

        if c == b'/' as c_int && at(data, i + 1) == b'/' as c_int {
            // skip double slash comments
            i += 2;
            while at(data, i) != 0 && at(data, i) != b'\n' as c_int {
                i += 1;
            }
        } else if c == b'/' as c_int && at(data, i + 1) == b'*' as c_int {
            // skip /* */ comments
            i += 2;
            while at(data, i) != 0 && (at(data, i) != b'*' as c_int || at(data, i + 1) != b'/' as c_int) {
                i += 1;
            }
            if at(data, i) != 0 {
                i += 2;
            }
        } else {
            break;
        }
    }

    // handle quoted strings
    if c == b'"' as c_int {
        i += 1;
        loop {
            c = at(data, i);
            i += 1;
            if c == b'"' as c_int || c == 0 {
                if c == 0 {
                    i -= 1; // stay on the terminator
                }
                *data_p = at_cursor(data, i);
                return to_cstring(tok);
            }
            if tok.len() < MAX_TOKEN_CHARS {
                tok.push(c as u8);
            }
        }
    }

    // parse a regular word
    loop {
        if tok.len() < MAX_TOKEN_CHARS {
            tok.push(c as u8);
        }
        i += 1;
        c = at(data, i);
        if c <= 32 {
            break;
        }
    }

    if tok.len() == MAX_TOKEN_CHARS {
        tok.clear();
    }

    *data_p = at_cursor(data, i);
    to_cstring(tok)
}

/// Strips comments and runs of white space from `data` in place, returning
/// the new length. The C writes the terminator after the text.
pub fn COM_Compress(data: &mut [c_char]) -> c_int {
    let n = strlen(data);
    let mut i = 0;
    let mut out = 0;
    let mut newline = false;
    let mut whitespace = false;
    while i < n {
        let mut c = at(data, i);
        if c == b'/' as c_int && at(data, i + 1) == b'/' as c_int {
            // skip double slash comments
            while at(data, i) != 0 && at(data, i) != b'\n' as c_int {
                i += 1;
            }
        } else if c == b'/' as c_int && at(data, i + 1) == b'*' as c_int {
            // skip /* */ comments
            while at(data, i) != 0 && (at(data, i) != b'*' as c_int || at(data, i + 1) != b'/' as c_int) {
                i += 1;
            }
            if at(data, i) != 0 {
                i += 2;
            }
        } else if c == b'\n' as c_int || c == b'\r' as c_int {
            newline = true;
            i += 1;
        } else if c == b' ' as c_int || c == b'\t' as c_int {
            whitespace = true;
            i += 1;
        } else {
            // an actual token: a pending newline counts as whitespace
            if newline {
                data[out] = b'\n' as c_char;
                out += 1;
                newline = false;
                whitespace = false;
            }
            if whitespace {
                data[out] = b' ' as c_char;
                out += 1;
                whitespace = false;
            }
            if c == b'"' as c_int {
                // copy quoted strings unmolested
                data[out] = c as c_char;
                out += 1;
                i += 1;
                loop {
                    c = at(data, i);
                    if c != 0 && c != b'"' as c_int {
                        data[out] = c as c_char;
                        out += 1;
                        i += 1;
                    } else {
                        break;
                    }
                }
                if c == b'"' as c_int {
                    data[out] = c as c_char;
                    out += 1;
                    i += 1;
                }
            } else {
                data[out] = c as c_char;
                out += 1;
                i += 1;
            }
        }
    }
    if out < data.len() {
        data[out] = 0;
    }
    out as c_int
}

/// Fails with ERR_DROP unless the next token is `match_`
pub fn COM_MatchToken(buf_p: &mut Option<&[c_char]>, match_: &CStr) {
    let token = COM_Parse(buf_p);
    if token.as_c_str() != match_ {
        let mut m = b"MatchToken: ".to_vec();
        m.extend_from_slice(token.to_bytes());
        m.extend_from_slice(b" != ");
        m.extend_from_slice(match_.to_bytes());
        com_error(ERR_DROP, &m);
    }
}

pub fn SkipBracedSection(program: &mut Option<&[c_char]>) {
    let mut depth = 0;
    loop {
        let token = COM_ParseExt(program, true);
        if token.to_bytes() == b"{" {
            depth += 1;
        } else if token.to_bytes() == b"}" {
            depth -= 1;
        }
        if !(depth != 0 && program.is_some()) {
            break;
        }
    }
}

pub fn SkipRestOfLine(data: &mut Option<&[c_char]>) {
    let Some(d) = *data else {
        return;
    };
    let mut i = 0;
    loop {
        let c = at(d, i);
        i += 1;
        if c == 0 || c == b'\n' as c_int {
            break;
        }
    }
    if i > 0 && at(d, i - 1) == 0 {
        i -= 1; // stay on the terminator
    }
    *data = at_cursor(d, i);
}

/// atof: the longest float prefix of `s` after white space, 0 if none
fn atof(s: &[u8]) -> f64 {
    let mut i = 0;
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        i += 1;
    }
    let start = i;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        i += 1;
    }
    let lower: Vec<u8> = s[i..].iter().take(8).map(|c| c.to_ascii_lowercase()).collect();
    if lower.starts_with(b"infinity") || lower.starts_with(b"inf") || lower.starts_with(b"nan") {
        let word: &[u8] = if lower.starts_with(b"infinity") {
            b"infinity"
        } else if lower.starts_with(b"inf") {
            b"inf"
        } else {
            b"nan"
        };
        let t = std::str::from_utf8(&s[start..i]).unwrap_or("");
        return format!("{}{}", t, String::from_utf8_lossy(word)).parse().unwrap_or(0.0);
    }
    let mut digits = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < s.len() && s[i] == b'.' {
        i += 1;
        while i < s.len() && s[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return 0.0;
    }
    if i < s.len() && (s[i] == b'e' || s[i] == b'E') {
        let mut j = i + 1;
        if j < s.len() && (s[j] == b'+' || s[j] == b'-') {
            j += 1;
        }
        if j < s.len() && s[j].is_ascii_digit() {
            while j < s.len() && s[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    std::str::from_utf8(&s[start..i]).ok().and_then(|t| t.parse().ok()).unwrap_or(0.0)
}

/// `( x x x )`: `x` floats into `m`
pub fn Parse1DMatrix(buf_p: &mut Option<&[c_char]>, x: c_int, m: &mut [f32]) {
    COM_MatchToken(buf_p, c"(");
    for i in 0..x.max(0) as usize {
        let token = COM_Parse(buf_p);
        m[i] = atof(token.to_bytes()) as f32;
    }
    COM_MatchToken(buf_p, c")");
}

/// `( (x x) (x x) )`: `y` rows of `x` floats into `m`
pub fn Parse2DMatrix(buf_p: &mut Option<&[c_char]>, y: c_int, x: c_int, m: &mut [f32]) {
    COM_MatchToken(buf_p, c"(");
    for i in 0..y.max(0) {
        Parse1DMatrix(buf_p, x, &mut m[(i * x) as usize..]);
    }
    COM_MatchToken(buf_p, c")");
}

// ---- library replacement functions ---------------------------------------

pub fn Q_isprint(c: c_int) -> c_int {
    (0x20..=0x7E).contains(&c) as c_int
}

pub fn Q_islower(c: c_int) -> c_int {
    (b'a' as c_int..=b'z' as c_int).contains(&c) as c_int
}

pub fn Q_isupper(c: c_int) -> c_int {
    (b'A' as c_int..=b'Z' as c_int).contains(&c) as c_int
}

pub fn Q_isalpha(c: c_int) -> c_int {
    (Q_islower(c) != 0 || Q_isupper(c) != 0) as c_int
}

/// The offset of the last `c` in `string` (of the terminator, for 0)
pub fn Q_strrchr(string: &CStr, c: c_int) -> Option<usize> {
    let cc = c as c_char;
    let s = chars(string);
    let mut sp = None;
    for (i, &x) in s.iter().enumerate() {
        if x == cc {
            sp = Some(i);
        }
    }
    if cc == 0 {
        sp = Some(s.len());
    }
    sp
}

/// Safe strncpy that ensures a trailing zero. Like the C it zero-fills the
/// rest of dest (strncpy). `dest.len()` is the C's destsize.
pub fn Q_strncpyz(dest: &mut [c_char], src: &CStr) {
    if dest.is_empty() {
        com_error(ERR_FATAL, b"Q_strncpyz: destsize < 1");
    }
    let s = chars(src);
    let n = s.len().min(dest.len() - 1);
    dest[..n].copy_from_slice(&s[..n]);
    dest[n..].fill(0);
}

pub fn Q_stricmpn(s1: &CStr, s2: &CStr, n: c_int) -> c_int {
    stricmpn(s1.to_bytes(), s2.to_bytes(), n)
}

fn stricmpn(s1: &[u8], s2: &[u8], mut n: c_int) -> c_int {
    let (mut i1, mut i2) = (0, 0);
    loop {
        let mut c1 = atb(s1, i1);
        let mut c2 = atb(s2, i2);
        i1 += 1;
        i2 += 1;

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

pub fn Q_strncmp(s1: &CStr, s2: &CStr, mut n: c_int) -> c_int {
    let (s1, s2) = (s1.to_bytes(), s2.to_bytes());
    let mut i = 0;
    loop {
        let c1 = atb(s1, i);
        let c2 = atb(s2, i);
        i += 1;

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

pub fn Q_stricmp(s1: &CStr, s2: &CStr) -> c_int {
    stricmpn(s1.to_bytes(), s2.to_bytes(), 99999)
}

/// Lower-cases the string in place
pub fn Q_strlwr(s1: &mut [c_char]) {
    let n = strlen(s1);
    with_bytes_mut(&mut s1[..n], |b| b.make_ascii_lowercase());
}

/// Upper-cases the string in place
pub fn Q_strupr(s1: &mut [c_char]) {
    let n = strlen(s1);
    with_bytes_mut(&mut s1[..n], |b| b.make_ascii_uppercase());
}

/// never goes past bounds or leaves without a terminating 0
pub fn Q_strcat(dest: &mut [c_char], src: &CStr) {
    let l1 = strlen(dest);
    if l1 >= dest.len() {
        com_error(ERR_FATAL, b"Q_strcat: already overflowed");
    }
    Q_strncpyz(&mut dest[l1..], src);
}

/// The length of a string without its colour codes
pub fn Q_PrintStrlen(string: &CStr) -> c_int {
    let s = chars(string);
    let mut len = 0;
    let mut p = 0;
    while p < s.len() {
        if Q_IsColorString(&s[p..]) {
            p += 2;
            continue;
        }
        p += 1;
        len += 1;
    }
    len
}

/// Removes colour codes and non-printable characters in place
pub fn Q_CleanStr(string: &mut [c_char]) {
    let n = strlen(string);
    let mut s = 0;
    let mut d = 0;
    while s < n {
        let c = at(string, s);
        if Q_IsColorString(&string[s..n]) {
            s += 1;
        } else if (0x20..=0x7E).contains(&c) {
            string[d] = c as c_char;
            d += 1;
        }
        s += 1;
    }
    string[d] = 0;
}

const SPRINTF_BIG: usize = 32000;

/// Com_sprintf: `text` (the formatted string, see
/// [`com_sprintf!`](crate::com_sprintf)) copied into `dest`, cut to
/// `dest.len()` - 1 characters. The C's overflow warning is not printed.
pub fn Com_sprintf(dest: &mut [c_char], text: &CStr) {
    if text.to_bytes().len() >= SPRINTF_BIG {
        com_error(ERR_FATAL, b"Com_sprintf: overflowed bigbuffer");
    }
    Q_strncpyz(dest, text);
}

// ---- info strings --------------------------------------------------------

/// Searches the string for the given key and returns the associated value,
/// or an empty string.
pub fn Info_ValueForKey(s: &CStr, key: &CStr) -> CString {
    let sb = s.to_bytes();
    if sb.len() >= BIG_INFO_STRING {
        com_error(ERR_DROP, b"Info_ValueForKey: oversize infostring");
    }
    let mut i = 0;
    if atb(sb, i) == b'\\' as c_int {
        i += 1;
    }
    loop {
        let k0 = i;
        while atb(sb, i) != b'\\' as c_int {
            if atb(sb, i) == 0 {
                return CString::default();
            }
            i += 1;
        }
        let pkey = &sb[k0..i];
        i += 1;

        let v0 = i;
        while atb(sb, i) != b'\\' as c_int && atb(sb, i) != 0 {
            i += 1;
        }
        let value = &sb[v0..i];

        if stricmpn(key.to_bytes(), pkey, 99999) == 0 {
            return to_cstring(value.to_vec());
        }
        if atb(sb, i) == 0 {
            break;
        }
        i += 1;
    }
    CString::default()
}

/// Used to iterate through all the key/value pairs in an info string:
/// returns the next (key, value), the key empty at the end, and moves
/// `head` past them
pub fn Info_NextPair<'a>(head: &mut &'a CStr) -> (CString, CString) {
    let h: &'a CStr = *head;
    let full = h.to_bytes_with_nul();
    let sb = h.to_bytes();
    let mut i = 0;
    if atb(sb, i) == b'\\' as c_int {
        i += 1;
    }
    let k0 = i;
    while atb(sb, i) != b'\\' as c_int {
        if atb(sb, i) == 0 {
            *head = CStr::from_bytes_with_nul(&full[i..]).unwrap_or(c"");
            return (CString::default(), CString::default());
        }
        i += 1;
    }
    let key = to_cstring(sb[k0..i].to_vec());
    i += 1;

    let v0 = i;
    while atb(sb, i) != b'\\' as c_int && atb(sb, i) != 0 {
        i += 1;
    }
    let value = to_cstring(sb[v0..i].to_vec());
    *head = CStr::from_bytes_with_nul(&full[i..]).unwrap_or(c"");
    (key, value)
}

fn info_remove_key(s: &mut [c_char], key: &CStr, max: usize, name: &str) {
    let n = strlen(s);
    if n >= max {
        com_error(ERR_DROP, format!("{}: oversize infostring", name).as_bytes());
    }
    if key.to_bytes().contains(&b'\\') {
        return;
    }
    let mut i = 0;
    loop {
        let start = i;
        if at(s, i) == b'\\' as c_int {
            i += 1;
        }
        let k0 = i;
        while at(s, i) != b'\\' as c_int {
            if at(s, i) == 0 {
                return;
            }
            i += 1;
        }
        let k1 = i;
        i += 1;

        while at(s, i) != b'\\' as c_int && at(s, i) != 0 {
            i += 1;
        }

        if bytes(&s[k0..k1]) == key.to_bytes() {
            // remove this part (strcpy in the C, which overlaps)
            let end = (n + 1).min(s.len());
            s.copy_within(i..end, start);
            return;
        }
        if at(s, i) == 0 {
            return;
        }
    }
}

pub fn Info_RemoveKey(s: &mut [c_char], key: &CStr) {
    info_remove_key(s, key, MAX_INFO_STRING, "Info_RemoveKey");
}

pub fn Info_RemoveKey_Big(s: &mut [c_char], key: &CStr) {
    info_remove_key(s, key, BIG_INFO_STRING, "Info_RemoveKey_Big");
}

/// Some characters are illegal in info strings because they can mess up
/// the server's parsing
pub fn Info_Validate(s: &CStr) -> bool {
    !s.to_bytes().contains(&b'"') && !s.to_bytes().contains(&b';')
}

/// The checks Info_SetValueForKey and _Big share; false if refused.
fn info_check(key: &CStr, value: &CStr) -> bool {
    let has = |c: u8| key.to_bytes().contains(&c) || value.to_bytes().contains(&c);
    if has(b'\\') {
        com_printf(c"Can't use keys or values with a \\\n");
        return false;
    }
    if has(b';') {
        com_printf(c"Can't use keys or values with a semicolon\n");
        return false;
    }
    if has(b'"') {
        com_printf(c"Can't use keys or values with a \"\n");
        return false;
    }
    true
}

/// `\key\value`, as Com_sprintf cuts it to `size`
fn info_pair(key: &CStr, value: &CStr, size: usize) -> Vec<u8> {
    let mut newi = vec![0 as c_char; size];
    let mut t = b"\\".to_vec();
    t.extend_from_slice(key.to_bytes());
    t.push(b'\\');
    t.extend_from_slice(value.to_bytes());
    Com_sprintf(&mut newi, &to_cstring(t));
    bytes(&newi[..strlen(&newi)]).to_vec()
}

/// Changes or adds a key/value pair
pub fn Info_SetValueForKey(s: &mut [c_char], key: &CStr, value: &CStr) {
    if strlen(s) >= MAX_INFO_STRING {
        com_error(ERR_DROP, b"Info_SetValueForKey: oversize infostring");
    }
    if !info_check(key, value) {
        return;
    }
    Info_RemoveKey(s, key);
    if value.to_bytes().is_empty() {
        return;
    }
    let mut newi = info_pair(key, value, MAX_INFO_STRING);
    let m = strlen(s);
    // the C refuses only > MAX_INFO_STRING, and at exactly that length
    // writes the terminator past newi and s
    if newi.len() + m >= MAX_INFO_STRING || newi.len() + m >= s.len() {
        com_printf(c"Info string length exceeded\n");
        return;
    }
    newi.extend_from_slice(&bytes(&s[..m]));
    newi.push(0);
    with_bytes_mut(&mut s[..newi.len()], |b| b.copy_from_slice(&newi));
}

/// Changes or adds a key/value pair
pub fn Info_SetValueForKey_Big(s: &mut [c_char], key: &CStr, value: &CStr) {
    if strlen(s) >= BIG_INFO_STRING {
        com_error(ERR_DROP, b"Info_SetValueForKey: oversize infostring");
    }
    if !info_check(key, value) {
        return;
    }
    Info_RemoveKey_Big(s, key);
    if value.to_bytes().is_empty() {
        return;
    }
    let newi = info_pair(key, value, BIG_INFO_STRING);
    let m = strlen(s);
    // as Info_SetValueForKey: the C writes one byte past s at exactly
    // BIG_INFO_STRING
    if newi.len() + m >= BIG_INFO_STRING || newi.len() + m >= s.len() {
        com_printf(c"BIG Info string length exceeded\n");
        return;
    }
    let mut t = newi;
    t.push(0);
    with_bytes_mut(&mut s[m..m + t.len()], |b| b.copy_from_slice(&t));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buf(s: &str) -> Vec<c_char> {
        let mut v: Vec<c_char> = s.bytes().map(|b| b as c_char).collect();
        v.push(0);
        v
    }

    fn s(b: &[c_char]) -> String {
        cstr(b).to_string_lossy().into_owned()
    }

    #[test]
    fn com_parse_tokens() {
        let text = buf("  foo \"bar baz\" // c\n qux /* x */ 12\n");
        let mut p = Some(&text[..]);
        assert_eq!(COM_Parse(&mut p).to_bytes(), b"foo");
        assert_eq!(COM_Parse(&mut p).to_bytes(), b"bar baz");
        assert_eq!(COM_Parse(&mut p).to_bytes(), b"qux");
        assert_eq!(COM_Parse(&mut p).to_bytes(), b"12");
        assert!(p.is_some());
        assert_eq!(COM_Parse(&mut p).to_bytes(), b"");
        assert!(p.is_none());
    }

    #[test]
    fn com_parse_ext_stops_at_line_break() {
        let text = buf("a b\nc");
        let mut p = Some(&text[..]);
        assert_eq!(COM_ParseExt(&mut p, false).to_bytes(), b"a");
        assert_eq!(COM_ParseExt(&mut p, false).to_bytes(), b"b");
        assert_eq!(COM_ParseExt(&mut p, false).to_bytes(), b"");
        assert!(p.is_some());
        assert_eq!(COM_ParseExt(&mut p, true).to_bytes(), b"c");
    }

    #[test]
    fn matrix_and_braces() {
        let text = buf("( 1 2.5 -3e1 ) { a { b } } z");
        let mut p = Some(&text[..]);
        let mut m = [0.0f32; 3];
        Parse1DMatrix(&mut p, 3, &mut m);
        assert_eq!(m, [1.0, 2.5, -30.0]);
        SkipBracedSection(&mut p);
        assert_eq!(COM_Parse(&mut p).to_bytes(), b"z");
        let text = buf("a\nb");
        let mut p = Some(&text[..]);
        SkipRestOfLine(&mut p);
        assert_eq!(COM_Parse(&mut p).to_bytes(), b"b");
    }

    #[test]
    fn strings() {
        assert_eq!(Q_stricmp(c"Hello", c"hELLO"), 0);
        assert_eq!(Q_stricmp(c"a", c"b"), -1);
        assert_eq!(Q_stricmpn(c"abcd", c"ABCE", 3), 0);
        assert_eq!(Q_strncmp(c"abcd", c"abce", 3), 0);
        let mut d = [1 as c_char; 6];
        Q_strncpyz(&mut d, c"abcdefgh");
        assert_eq!(s(&d), "abcde");
        let mut d = [0 as c_char; 6];
        Q_strncpyz(&mut d, c"ab");
        Q_strcat(&mut d, c"cdefg");
        assert_eq!(s(&d), "abcde");
        let mut l = buf("MiXed");
        Q_strlwr(&mut l);
        assert_eq!(s(&l), "mixed");
        Q_strupr(&mut l);
        assert_eq!(s(&l), "MIXED");
        let mut c = buf("^1red^7 text\u{1}");
        Q_CleanStr(&mut c);
        assert_eq!(s(&c), "red text");
        assert_eq!(Q_PrintStrlen(c"^1ab^^c"), 3);
        assert_eq!(Q_strrchr(c"a/b/c", b'/' as c_int), Some(3));
        assert_eq!(COM_SkipPath(c"models/a/b.md3"), c"b.md3");
        let mut p = buf("models/x.md3");
        COM_StripExtension_in_place(&mut p);
        assert_eq!(s(&p), "models/x");
        let mut p = [0 as c_char; 32];
        Q_strncpyz(&mut p, c"a/b");
        COM_DefaultExtension(&mut p, c".tga");
        assert_eq!(s(&p), "a/b.tga");
        COM_DefaultExtension(&mut p, c".jpg");
        assert_eq!(s(&p), "a/b.tga");
        let mut cm = buf("a  b // c\n\n  d");
        let n = COM_Compress(&mut cm);
        assert_eq!(s(&cm), "a b\nd");
        assert_eq!(n, 5);
        assert_eq!(ShortSwap(0x0102), 0x0201);
        assert_eq!(LongSwap(0x01020304), 0x04030201);
    }

    #[test]
    fn info_strings() {
        let mut info = [0 as c_char; MAX_INFO_STRING];
        Info_SetValueForKey(&mut info, c"name", c"Bob");
        Info_SetValueForKey(&mut info, c"skill", c"3");
        assert_eq!(s(&info), "\\skill\\3\\name\\Bob");
        assert_eq!(Info_ValueForKey(&cstr(&info), c"NAME").to_bytes(), b"Bob");
        assert_eq!(Info_ValueForKey(&cstr(&info), c"none").to_bytes(), b"");
        Info_SetValueForKey(&mut info, c"name", c"Al");
        assert_eq!(s(&info), "\\name\\Al\\skill\\3");
        Info_RemoveKey(&mut info, c"name");
        assert_eq!(s(&info), "\\skill\\3");
        let mut h = c"\\a\\1\\b\\2";
        assert_eq!(Info_NextPair(&mut h), (c"a".to_owned(), c"1".to_owned()));
        assert_eq!(Info_NextPair(&mut h), (c"b".to_owned(), c"2".to_owned()));
        assert_eq!(Info_NextPair(&mut h).0.to_bytes(), b"");
        assert!(Info_Validate(c"\\a\\1"));
        assert!(!Info_Validate(c"a;b"));
    }

    #[test]
    fn sprintf_cuts() {
        let mut d = [0 as c_char; 5];
        crate::com_sprintf!(&mut d, c"%s-%i", c"abc", 12);
        assert_eq!(s(&d), "abc-");
        assert_eq!(crate::va!(c"%i:%s", 3, c"x").to_bytes(), b"3:x");
    }
}
