//! l_precomp.c: the C-like precompiler the bot files are read with
//! (#include, #define with parameters, # and ##, #if/#ifdef/#elif/#else,
//! #eval, $evalint/$evalfloat, string concatenation), over l_script's
//! tokens. Built as the botlib builds it: BOTLIB, DEFINEHASHING, NUMBERVALUE.
//! Also the source handles the cgame and ui read menu files through
//! (PC_LoadSourceHandle and friends).
//!
//! Found in the C, and what the port does instead:
//! - `SourceError`/`SourceWarning` format with `vsprintf` into 1024 bytes;
//!   the port uses `vsnprintf`, cutting a longer message.
//! - `__DATE__` and `__TIME__` `free()` the string `ctime` returns (a static
//!   buffer), which aborts in glibc; the port does not free it.
//! - `PC_StringizeTokens` appends with `strncat(.., MAX_TOKEN - len)`,
//!   which writes the terminator one past the 1024-byte string when the
//!   parameters fill it; `PC_MergeTokens` `strcat`s two tokens without a
//!   bound. The port stops each at MAX_TOKEN - 1 characters.
//! - `#include` builds the path in a 64-byte buffer with `strcpy`/`strcat`
//!   (and `strncat(path, s, MAX_PATH)`), overrunning it for a longer path;
//!   the port cuts the path at 63 characters.
//! - `PC_EvaluateTokens` reads `t->next->string` after a trailing `defined`
//!   (a NULL pointer); the port reports "defined without name". A binary
//!   operator without a second value dereferences NULL; the port reports
//!   "mising values". `/` and `%` of LONG_MIN by -1 trap in the C; the port
//!   wraps. Shifts use the count modulo 64, as the x86 instruction does.
//! - `#eval` and `$evalint` print `abs(value)` of a `long` through `int`
//!   (as the C, truncating), and leave the fields of the token they unread
//!   that they do not set uninitialised; the port zeroes them (the oracle
//!   is built with -ftrivial-auto-var-init=zero to match).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

// assignments the C makes and never reads, kept
#![allow(unused_assignments)]

use std::ffi::{c_char, c_int, c_long, c_ulong};
use std::mem::{size_of, zeroed};

use crate::l_memory::{FreeMemory, GetClearedMemory, GetMemory};
use crate::l_script::*;
use crate::ldouble::LongDouble;
use crate::shared::*;
use q3shared::VaList;

const MAX_DEFINEPARMS: usize = 128;
const DEFINEHASHSIZE: usize = 1024;
const MAX_PATH: usize = MAX_QPATH;
const MAX_TOKEN_U: usize = MAX_TOKEN as usize;
const PATHSEPERATOR_CHAR: c_char = b'/' as c_char;

#[no_mangle]
pub static mut numtokens: c_int = 0;

/// list with global defines added to every source loaded
#[no_mangle]
pub static mut globaldefines: *mut define_t = null_mut();

extern "C" {
    /// The variadic entry points below, for Rust callers.
    #[link_name = "SourceError"]
    pub fn source_error(source: *mut source_t, str_: *const c_char, ...);
    #[link_name = "SourceWarning"]
    pub fn source_warning(source: *mut source_t, str_: *const c_char, ...);
    fn time(t: *mut c_long) -> c_long;
    fn ctime(t: *const c_long) -> *mut c_char;
    fn strncat(d: *mut c_char, s: *const c_char, n: usize) -> *mut c_char;
}

unsafe extern "C" fn source_error_v(source: *mut source_t, str_: *const c_char, ap: VaList) {
    let mut text = [0 as c_char; 1024];
    vsnprintf(text.as_mut_ptr(), text.len(), str_, ap);
    bprint!(
        PRT_ERROR,
        "file %s, line %d: %s\n",
        (*(*source).scriptstack).filename.as_ptr(),
        (*(*source).scriptstack).line,
        text.as_ptr()
    );
}
q3shared::variadic!(SourceError / 2 => source_error_v);

unsafe extern "C" fn source_warning_v(source: *mut source_t, str_: *const c_char, ap: VaList) {
    let mut text = [0 as c_char; 1024];
    vsnprintf(text.as_mut_ptr(), text.len(), str_, ap);
    bprint!(
        PRT_WARNING,
        "file %s, line %d: %s\n",
        (*(*source).scriptstack).filename.as_ptr(),
        (*(*source).scriptstack).line,
        text.as_ptr()
    );
}
q3shared::variadic!(SourceWarning / 2 => source_warning_v);

#[inline]
unsafe fn streq(a: *const c_char, b: &std::ffi::CStr) -> bool {
    strcmp(a, b.as_ptr()) == 0
}

/// strcat into a buffer of `size` bytes, cut at the end of the buffer
unsafe fn strcat_bounded(dest: *mut c_char, src: *const c_char, size: usize) {
    let len = strlen(dest);
    if len + 1 < size {
        strcpy_bounded(dest.add(len), src, size - len);
    }
}

#[no_mangle]
pub unsafe extern "C" fn PC_PushIndent(source: *mut source_t, type_: c_int, skip: c_int) {
    let indent = GetMemory(size_of::<indent_t>() as c_ulong) as *mut indent_t;
    (*indent).type_ = type_;
    (*indent).script = (*source).scriptstack;
    (*indent).skip = (skip != 0) as c_int;
    (*source).skip += (*indent).skip;
    (*indent).next = (*source).indentstack;
    (*source).indentstack = indent;
}

#[no_mangle]
pub unsafe extern "C" fn PC_PopIndent(source: *mut source_t, type_: *mut c_int, skip: *mut c_int) {
    *type_ = 0;
    *skip = 0;

    let indent = (*source).indentstack;
    if indent.is_null() {
        return;
    }
    //must be an indent from the current script
    if (*(*source).indentstack).script != (*source).scriptstack {
        return;
    }
    *type_ = (*indent).type_;
    *skip = (*indent).skip;
    (*source).indentstack = (*(*source).indentstack).next;
    (*source).skip -= (*indent).skip;
    FreeMemory(indent as _);
}

#[no_mangle]
pub unsafe extern "C" fn PC_PushScript(source: *mut source_t, script: *mut script_t) {
    let mut s = (*source).scriptstack;
    while !s.is_null() {
        if Q_stricmp((*s).filename.as_ptr(), (*script).filename.as_ptr()) == 0 {
            source_error(source, c"%s recursively included".as_ptr(), (*script).filename.as_ptr());
            return;
        }
        s = (*s).next;
    }
    //push the script on the script stack
    (*script).next = (*source).scriptstack;
    (*source).scriptstack = script;
}

#[no_mangle]
pub extern "C" fn PC_InitTokenHeap() {}

#[no_mangle]
pub unsafe extern "C" fn PC_CopyToken(token: *mut token_t) -> *mut token_t {
    let t = GetMemory(size_of::<token_t>() as c_ulong) as *mut token_t;
    if t.is_null() {
        crate::shared::com_error(ERR_FATAL, c"out of token space\n".as_ptr());
    }
    *t = *token;
    (*t).next = null_mut();
    numtokens = numtokens.wrapping_add(1);
    t
}

#[no_mangle]
pub unsafe extern "C" fn PC_FreeToken(token: *mut token_t) {
    FreeMemory(token as _);
    numtokens = numtokens.wrapping_sub(1);
}

#[no_mangle]
pub unsafe extern "C" fn PC_ReadSourceToken(source: *mut source_t, token: *mut token_t) -> c_int {
    let mut type_: c_int = 0;
    let mut skip: c_int = 0;

    //if there's no token already available
    while (*source).tokens.is_null() {
        //if there's a token to read from the script
        if PS_ReadToken((*source).scriptstack, token) != 0 {
            return qtrue;
        }
        //if at the end of the script
        if EndOfScript((*source).scriptstack) != 0 {
            //remove all indents of the script
            while !(*source).indentstack.is_null() && (*(*source).indentstack).script == (*source).scriptstack {
                source_warning(source, c"missing #endif".as_ptr());
                PC_PopIndent(source, &mut type_, &mut skip);
            }
        }
        //if this was the initial script
        if (*(*source).scriptstack).next.is_null() {
            return qfalse;
        }
        //remove the script and return to the last one
        let script = (*source).scriptstack;
        (*source).scriptstack = (*(*source).scriptstack).next;
        FreeScript(script);
    }
    //copy the already available token
    *token = *(*source).tokens;
    //free the read token
    let t = (*source).tokens;
    (*source).tokens = (*(*source).tokens).next;
    PC_FreeToken(t);
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_UnreadSourceToken(source: *mut source_t, token: *mut token_t) -> c_int {
    let t = PC_CopyToken(token);
    (*t).next = (*source).tokens;
    (*source).tokens = t;
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_ReadDefineParms(
    source: *mut source_t,
    define: *mut define_t,
    parms: *mut *mut token_t,
    maxparms: c_int,
) -> c_int {
    let mut token: token_t = zeroed();

    if PC_ReadSourceToken(source, &mut token) == 0 {
        source_error(source, c"define %s missing parms".as_ptr(), (*define).name);
        return qfalse;
    }
    if (*define).numparms > maxparms {
        source_error(source, c"define with more than %d parameters".as_ptr(), maxparms);
        return qfalse;
    }
    for i in 0..(*define).numparms.max(0) as usize {
        *parms.add(i) = null_mut();
    }
    //if no leading "("
    if !streq(token.string.as_ptr(), c"(") {
        PC_UnreadSourceToken(source, &mut token);
        source_error(source, c"define %s missing parms".as_ptr(), (*define).name);
        return qfalse;
    }
    //read the define parameters
    let mut done = 0;
    let mut numparms: c_int = 0;
    let mut indent: c_int = 0;
    while done == 0 {
        if numparms >= maxparms {
            source_error(source, c"define %s with too many parms".as_ptr(), (*define).name);
            return qfalse;
        }
        if numparms >= (*define).numparms {
            source_warning(source, c"define %s has too many parms".as_ptr(), (*define).name);
            return qfalse;
        }
        *parms.add(numparms as usize) = null_mut();
        let mut lastcomma = 1;
        let mut last: *mut token_t = null_mut();
        while done == 0 {
            if PC_ReadSourceToken(source, &mut token) == 0 {
                source_error(source, c"define %s incomplete".as_ptr(), (*define).name);
                return qfalse;
            }
            if streq(token.string.as_ptr(), c",") && indent <= 0 {
                if lastcomma != 0 {
                    source_warning(source, c"too many comma's".as_ptr());
                }
                lastcomma = 1;
                break;
            }
            lastcomma = 0;
            if streq(token.string.as_ptr(), c"(") {
                indent += 1;
                continue;
            } else if streq(token.string.as_ptr(), c")") {
                indent -= 1;
                if indent <= 0 {
                    if (*parms.add(((*define).numparms - 1) as usize)).is_null() {
                        source_warning(source, c"too few define parms".as_ptr());
                    }
                    done = 1;
                    break;
                }
            }
            if numparms < (*define).numparms {
                let t = PC_CopyToken(&mut token);
                (*t).next = null_mut();
                if !last.is_null() {
                    (*last).next = t;
                } else {
                    *parms.add(numparms as usize) = t;
                }
                last = t;
            }
        }
        numparms += 1;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_StringizeTokens(tokens: *mut token_t, token: *mut token_t) -> c_int {
    (*token).type_ = TT_STRING;
    (*token).whitespace_p = null_mut();
    (*token).endwhitespace_p = null_mut();
    (*token).string[0] = 0;
    let s = (*token).string.as_mut_ptr();
    strcat(s, c"\"".as_ptr());
    let mut t = tokens;
    while !t.is_null() {
        strcat_bounded(s, (*t).string.as_ptr(), MAX_TOKEN_U);
        t = (*t).next;
    }
    strcat_bounded(s, c"\"".as_ptr(), MAX_TOKEN_U);
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_MergeTokens(t1: *mut token_t, t2: *mut token_t) -> c_int {
    //merging of a name with a name or number
    if (*t1).type_ == TT_NAME && ((*t2).type_ == TT_NAME || (*t2).type_ == TT_NUMBER) {
        strcat_bounded((*t1).string.as_mut_ptr(), (*t2).string.as_ptr(), MAX_TOKEN_U);
        return qtrue;
    }
    //merging of two strings
    if (*t1).type_ == TT_STRING && (*t2).type_ == TT_STRING {
        //remove trailing double quote
        let n = strlen((*t1).string.as_ptr());
        (*t1).string[n - 1] = 0;
        //concat without leading double quote
        strcat_bounded((*t1).string.as_mut_ptr(), (*t2).string.as_ptr().add(1), MAX_TOKEN_U);
        return qtrue;
    }
    //FIXME: merging of two number of the same sub type
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn PC_PrintDefineHashTable(definehash: *mut *mut define_t) {
    use crate::l_log::log_write;
    for i in 0..DEFINEHASHSIZE {
        log_write(c"%4d:".as_ptr(), i as c_int);
        let mut d = *definehash.add(i);
        while !d.is_null() {
            log_write(c" %s".as_ptr(), (*d).name);
            d = (*d).hashnext;
        }
        log_write(c"\n".as_ptr());
    }
}

#[no_mangle]
pub unsafe extern "C" fn PC_NameHash(name: *mut c_char) -> c_int {
    let mut hash: c_int = 0;
    let mut i: c_int = 0;
    while *name.add(i as usize) != 0 {
        hash = hash.wrapping_add((*name.add(i as usize) as c_int).wrapping_mul(119 + i));
        i += 1;
    }
    (hash ^ (hash >> 10) ^ (hash >> 20)) & (DEFINEHASHSIZE as c_int - 1)
}

#[no_mangle]
pub unsafe extern "C" fn PC_AddDefineToHash(define: *mut define_t, definehash: *mut *mut define_t) {
    let hash = PC_NameHash((*define).name) as usize;
    (*define).hashnext = *definehash.add(hash);
    *definehash.add(hash) = define;
}

#[no_mangle]
pub unsafe extern "C" fn PC_FindHashedDefine(definehash: *mut *mut define_t, name: *mut c_char) -> *mut define_t {
    let hash = PC_NameHash(name) as usize;
    let mut d = *definehash.add(hash);
    while !d.is_null() {
        if strcmp((*d).name, name) == 0 {
            return d;
        }
        d = (*d).hashnext;
    }
    null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn PC_FindDefine(defines: *mut define_t, name: *mut c_char) -> *mut define_t {
    let mut d = defines;
    while !d.is_null() {
        if strcmp((*d).name, name) == 0 {
            return d;
        }
        d = (*d).next;
    }
    null_mut()
}

/// if no parm found with the given name -1 is returned
#[no_mangle]
pub unsafe extern "C" fn PC_FindDefineParm(define: *mut define_t, name: *mut c_char) -> c_int {
    let mut i = 0;
    let mut p = (*define).parms;
    while !p.is_null() {
        if strcmp((*p).string.as_ptr(), name) == 0 {
            return i;
        }
        i += 1;
        p = (*p).next;
    }
    -1
}

#[no_mangle]
pub unsafe extern "C" fn PC_FreeDefine(define: *mut define_t) {
    //free the define parameters
    let mut t = (*define).parms;
    while !t.is_null() {
        let next = (*t).next;
        PC_FreeToken(t);
        t = next;
    }
    //free the define tokens
    t = (*define).tokens;
    while !t.is_null() {
        let next = (*t).next;
        PC_FreeToken(t);
        t = next;
    }
    //free the define
    FreeMemory(define as _);
}

/// A define_t with its name after it in one block (memory from GetMemory,
/// the struct cleared).
unsafe fn alloc_define(name: *const c_char) -> *mut define_t {
    let define = GetMemory((size_of::<define_t>() + strlen(name) + 1) as c_ulong) as *mut define_t;
    memzero(define);
    (*define).name = (define as *mut c_char).add(size_of::<define_t>());
    strcpy((*define).name, name);
    define
}

#[no_mangle]
pub unsafe extern "C" fn PC_AddBuiltinDefines(source: *mut source_t) {
    let builtin: [(&std::ffi::CStr, c_int); 4] = [
        (c"__LINE__", BUILTIN_LINE),
        (c"__FILE__", BUILTIN_FILE),
        (c"__DATE__", BUILTIN_DATE),
        (c"__TIME__", BUILTIN_TIME),
    ];
    for (string, b) in builtin {
        let define = alloc_define(string.as_ptr());
        (*define).flags |= DEFINE_FIXED;
        (*define).builtin = b;
        //add the define to the source
        PC_AddDefineToHash(define, (*source).definehash);
    }
}

#[no_mangle]
pub unsafe extern "C" fn PC_ExpandBuiltinDefine(
    source: *mut source_t,
    deftoken: *mut token_t,
    define: *mut define_t,
    firsttoken: *mut *mut token_t,
    lasttoken: *mut *mut token_t,
) -> c_int {
    let token = PC_CopyToken(deftoken);
    let s = (*token).string.as_mut_ptr();
    match (*define).builtin {
        BUILTIN_LINE => {
            sprintf(s, c"%d".as_ptr(), (*deftoken).line);
            (*token).intvalue = (*deftoken).line as c_long as c_ulong;
            (*token).floatvalue = LongDouble::from_i64((*deftoken).line as i64);
            (*token).type_ = TT_NUMBER;
            (*token).subtype = TT_DECIMAL | TT_INTEGER;
            *firsttoken = token;
            *lasttoken = token;
        }
        BUILTIN_FILE => {
            strcpy(s, (*(*source).scriptstack).filename.as_ptr());
            (*token).type_ = TT_NAME;
            (*token).subtype = strlen(s) as c_int;
            *firsttoken = token;
            *lasttoken = token;
        }
        BUILTIN_DATE => {
            let t = time(null_mut());
            let curtime = ctime(&t);
            strcpy(s, c"\"".as_ptr());
            strncat(s, curtime.add(4), 7);
            strncat(s.add(7), curtime.add(20), 4);
            strcat(s, c"\"".as_ptr());
            (*token).type_ = TT_NAME;
            (*token).subtype = strlen(s) as c_int;
            *firsttoken = token;
            *lasttoken = token;
        }
        BUILTIN_TIME => {
            let t = time(null_mut());
            let curtime = ctime(&t);
            strcpy(s, c"\"".as_ptr());
            strncat(s, curtime.add(11), 8);
            strcat(s, c"\"".as_ptr());
            (*token).type_ = TT_NAME;
            (*token).subtype = strlen(s) as c_int;
            *firsttoken = token;
            *lasttoken = token;
        }
        _ => {
            *firsttoken = null_mut();
            *lasttoken = null_mut();
        }
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_ExpandDefine(
    source: *mut source_t,
    deftoken: *mut token_t,
    define: *mut define_t,
    firsttoken: *mut *mut token_t,
    lasttoken: *mut *mut token_t,
) -> c_int {
    let mut parms: [*mut token_t; MAX_DEFINEPARMS] = [null_mut(); MAX_DEFINEPARMS];
    let mut token: token_t = zeroed();

    //if it is a builtin define
    if (*define).builtin != 0 {
        return PC_ExpandBuiltinDefine(source, deftoken, define, firsttoken, lasttoken);
    }
    //if the define has parameters
    if (*define).numparms != 0 && PC_ReadDefineParms(source, define, parms.as_mut_ptr(), MAX_DEFINEPARMS as c_int) == 0 {
        return qfalse;
    }
    //empty list at first
    let mut first: *mut token_t = null_mut();
    let mut last: *mut token_t = null_mut();
    //create a list with tokens of the expanded define
    let mut dt = (*define).tokens;
    while !dt.is_null() {
        let mut parmnum: c_int = -1;
        //if the token is a name, it could be a define parameter
        if (*dt).type_ == TT_NAME {
            parmnum = PC_FindDefineParm(define, (*dt).string.as_mut_ptr());
        }
        //if it is a define parameter
        if parmnum >= 0 {
            let mut pt = parms[parmnum as usize];
            while !pt.is_null() {
                let t = PC_CopyToken(pt);
                //add the token to the list
                (*t).next = null_mut();
                if !last.is_null() {
                    (*last).next = t;
                } else {
                    first = t;
                }
                last = t;
                pt = (*pt).next;
            }
        } else {
            let t;
            //if stringizing operator
            if (*dt).string[0] == ch(b'#') && (*dt).string[1] == 0 {
                //the stringizing operator must be followed by a define parameter
                if !(*dt).next.is_null() {
                    parmnum = PC_FindDefineParm(define, (*(*dt).next).string.as_mut_ptr());
                } else {
                    parmnum = -1;
                }
                if parmnum >= 0 {
                    //step over the stringizing operator
                    dt = (*dt).next;
                    //stringize the define parameter tokens
                    if PC_StringizeTokens(parms[parmnum as usize], &mut token) == 0 {
                        source_error(source, c"can't stringize tokens".as_ptr());
                        return qfalse;
                    }
                    t = PC_CopyToken(&mut token);
                } else {
                    source_warning(source, c"stringizing operator without define parameter".as_ptr());
                    dt = (*dt).next;
                    continue;
                }
            } else {
                t = PC_CopyToken(dt);
            }
            //add the token to the list
            (*t).next = null_mut();
            if !last.is_null() {
                (*last).next = t;
            } else {
                first = t;
            }
            last = t;
        }
        dt = (*dt).next;
    }
    //check for the merging operator
    let mut t = first;
    while !t.is_null() {
        if !(*t).next.is_null() {
            //if the merging operator
            if (*(*t).next).string[0] == ch(b'#') && (*(*t).next).string[1] == ch(b'#') {
                let t1 = t;
                let t2 = (*(*t).next).next;
                if !t2.is_null() {
                    if PC_MergeTokens(t1, t2) == 0 {
                        source_error(
                            source,
                            c"can't merge %s with %s".as_ptr(),
                            (*t1).string.as_ptr(),
                            (*t2).string.as_ptr(),
                        );
                        return qfalse;
                    }
                    PC_FreeToken((*t1).next);
                    (*t1).next = (*t2).next;
                    if t2 == last {
                        last = t1;
                    }
                    PC_FreeToken(t2);
                    continue;
                }
            }
        }
        t = (*t).next;
    }
    //store the first and last token of the list
    *firsttoken = first;
    *lasttoken = last;
    //free all the parameter tokens
    for i in 0..(*define).numparms.max(0) as usize {
        let mut pt = parms[i];
        while !pt.is_null() {
            let nextpt = (*pt).next;
            PC_FreeToken(pt);
            pt = nextpt;
        }
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_ExpandDefineIntoSource(source: *mut source_t, deftoken: *mut token_t, define: *mut define_t) -> c_int {
    let mut firsttoken: *mut token_t = null_mut();
    let mut lasttoken: *mut token_t = null_mut();

    if PC_ExpandDefine(source, deftoken, define, &mut firsttoken, &mut lasttoken) == 0 {
        return qfalse;
    }
    if !firsttoken.is_null() && !lasttoken.is_null() {
        (*lasttoken).next = (*source).tokens;
        (*source).tokens = firsttoken;
        return qtrue;
    }
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn PC_ConvertPath(path: *mut c_char) {
    //remove double path seperators
    let mut ptr = path;
    while *ptr != 0 {
        if (*ptr == ch(b'\\') || *ptr == ch(b'/')) && (*ptr.add(1) == ch(b'\\') || *ptr.add(1) == ch(b'/')) {
            std::ptr::copy(ptr.add(1), ptr, strlen(ptr));
        } else {
            ptr = ptr.add(1);
        }
    }
    //set OS dependent path seperators
    ptr = path;
    while *ptr != 0 {
        if *ptr == ch(b'/') || *ptr == ch(b'\\') {
            *ptr = PATHSEPERATOR_CHAR;
        }
        ptr = ptr.add(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_include(source: *mut source_t) -> c_int {
    let mut token: token_t = zeroed();
    let mut path = [0 as c_char; MAX_PATH];
    let script;

    if (*source).skip > 0 {
        return qtrue;
    }
    if PC_ReadSourceToken(source, &mut token) == 0 {
        source_error(source, c"#include without file name".as_ptr());
        return qfalse;
    }
    if token.linescrossed > 0 {
        source_error(source, c"#include without file name".as_ptr());
        return qfalse;
    }
    if token.type_ == TT_STRING {
        StripDoubleQuotes(token.string.as_mut_ptr());
        PC_ConvertPath(token.string.as_mut_ptr());
        let mut s = LoadScriptFile(token.string.as_ptr());
        if s.is_null() {
            strcpy_bounded(path.as_mut_ptr(), (*source).includepath.as_ptr(), MAX_PATH);
            strcat_bounded(path.as_mut_ptr(), token.string.as_ptr(), MAX_PATH);
            s = LoadScriptFile(path.as_ptr());
        }
        script = s;
    } else if token.type_ == TT_PUNCTUATION && token.string[0] == ch(b'<') {
        strcpy_bounded(path.as_mut_ptr(), (*source).includepath.as_ptr(), MAX_PATH);
        while PC_ReadSourceToken(source, &mut token) != 0 {
            if token.linescrossed > 0 {
                PC_UnreadSourceToken(source, &mut token);
                break;
            }
            if token.type_ == TT_PUNCTUATION && token.string[0] == ch(b'>') {
                break;
            }
            strcat_bounded(path.as_mut_ptr(), token.string.as_ptr(), MAX_PATH);
        }
        if token.string[0] != ch(b'>') {
            source_warning(source, c"#include missing trailing >".as_ptr());
        }
        if strlen(path.as_ptr()) == 0 {
            source_error(source, c"#include without file name between < >".as_ptr());
            return qfalse;
        }
        PC_ConvertPath(path.as_mut_ptr());
        script = LoadScriptFile(path.as_ptr());
    } else {
        source_error(source, c"#include without file name".as_ptr());
        return qfalse;
    }
    if script.is_null() {
        source_error(source, c"file %s not found".as_ptr(), path.as_ptr());
        return qfalse;
    }
    PC_PushScript(source, script);
    qtrue
}

/// reads a token from the current line, continues reading on the next
/// line only if a backslash '\' is encountered.
#[no_mangle]
pub unsafe extern "C" fn PC_ReadLine(source: *mut source_t, token: *mut token_t) -> c_int {
    let mut crossline = 0;
    loop {
        if PC_ReadSourceToken(source, token) == 0 {
            return qfalse;
        }
        if (*token).linescrossed > crossline {
            PC_UnreadSourceToken(source, token);
            return qfalse;
        }
        crossline = 1;
        if !streq((*token).string.as_ptr(), c"\\") {
            break;
        }
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_WhiteSpaceBeforeToken(token: *mut token_t) -> c_int {
    ((*token).endwhitespace_p.offset_from((*token).whitespace_p) > 0) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn PC_ClearTokenWhiteSpace(token: *mut token_t) {
    (*token).whitespace_p = null_mut();
    (*token).endwhitespace_p = null_mut();
    (*token).linescrossed = 0;
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_undef(source: *mut source_t) -> c_int {
    let mut token: token_t = zeroed();

    if (*source).skip > 0 {
        return qtrue;
    }
    if PC_ReadLine(source, &mut token) == 0 {
        source_error(source, c"undef without name".as_ptr());
        return qfalse;
    }
    if token.type_ != TT_NAME {
        PC_UnreadSourceToken(source, &mut token);
        source_error(source, c"expected name, found %s".as_ptr(), token.string.as_ptr());
        return qfalse;
    }
    let hash = PC_NameHash(token.string.as_mut_ptr()) as usize;
    let mut lastdefine: *mut define_t = null_mut();
    let mut define = *(*source).definehash.add(hash);
    while !define.is_null() {
        if strcmp((*define).name, token.string.as_ptr()) == 0 {
            if (*define).flags & DEFINE_FIXED != 0 {
                source_warning(source, c"can't undef %s".as_ptr(), token.string.as_ptr());
            } else {
                if !lastdefine.is_null() {
                    (*lastdefine).hashnext = (*define).hashnext;
                } else {
                    *(*source).definehash.add(hash) = (*define).hashnext;
                }
                PC_FreeDefine(define);
            }
            break;
        }
        lastdefine = define;
        define = (*define).hashnext;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_define(source: *mut source_t) -> c_int {
    let mut token: token_t = zeroed();

    if (*source).skip > 0 {
        return qtrue;
    }
    if PC_ReadLine(source, &mut token) == 0 {
        source_error(source, c"#define without name".as_ptr());
        return qfalse;
    }
    if token.type_ != TT_NAME {
        PC_UnreadSourceToken(source, &mut token);
        source_error(source, c"expected name after #define, found %s".as_ptr(), token.string.as_ptr());
        return qfalse;
    }
    //check if the define already exists
    let define = PC_FindHashedDefine((*source).definehash, token.string.as_mut_ptr());
    if !define.is_null() {
        if (*define).flags & DEFINE_FIXED != 0 {
            source_error(source, c"can't redefine %s".as_ptr(), token.string.as_ptr());
            return qfalse;
        }
        source_warning(source, c"redefinition of %s".as_ptr(), token.string.as_ptr());
        //unread the define name before executing the #undef directive
        PC_UnreadSourceToken(source, &mut token);
        if PC_Directive_undef(source) == 0 {
            return qfalse;
        }
        //if the define was not removed (define->flags & DEFINE_FIXED)
        PC_FindHashedDefine((*source).definehash, token.string.as_mut_ptr());
    }
    //allocate define
    let define = alloc_define(token.string.as_ptr());
    //add the define to the source
    PC_AddDefineToHash(define, (*source).definehash);
    //if nothing is defined, just return
    if PC_ReadLine(source, &mut token) == 0 {
        return qtrue;
    }
    //if it is a define with parameters
    if PC_WhiteSpaceBeforeToken(&mut token) == 0 && streq(token.string.as_ptr(), c"(") {
        //read the define parameters
        let mut last: *mut token_t = null_mut();
        if PC_CheckTokenString(source, cs!(")")) == 0 {
            loop {
                if PC_ReadLine(source, &mut token) == 0 {
                    source_error(source, c"expected define parameter".as_ptr());
                    return qfalse;
                }
                //if it isn't a name
                if token.type_ != TT_NAME {
                    source_error(source, c"invalid define parameter".as_ptr());
                    return qfalse;
                }
                if PC_FindDefineParm(define, token.string.as_mut_ptr()) >= 0 {
                    source_error(source, c"two the same define parameters".as_ptr());
                    return qfalse;
                }
                //add the define parm
                let t = PC_CopyToken(&mut token);
                PC_ClearTokenWhiteSpace(t);
                (*t).next = null_mut();
                if !last.is_null() {
                    (*last).next = t;
                } else {
                    (*define).parms = t;
                }
                last = t;
                (*define).numparms += 1;
                //read next token
                if PC_ReadLine(source, &mut token) == 0 {
                    source_error(source, c"define parameters not terminated".as_ptr());
                    return qfalse;
                }
                if streq(token.string.as_ptr(), c")") {
                    break;
                }
                //then it must be a comma
                if !streq(token.string.as_ptr(), c",") {
                    source_error(source, c"define not terminated".as_ptr());
                    return qfalse;
                }
            }
        }
        if PC_ReadLine(source, &mut token) == 0 {
            return qtrue;
        }
    }
    //read the defined stuff
    let mut last: *mut token_t = null_mut();
    loop {
        let t = PC_CopyToken(&mut token);
        if (*t).type_ == TT_NAME && strcmp((*t).string.as_ptr(), (*define).name) == 0 {
            source_error(source, c"recursive define (removed recursion)".as_ptr());
        } else {
            PC_ClearTokenWhiteSpace(t);
            (*t).next = null_mut();
            if !last.is_null() {
                (*last).next = t;
            } else {
                (*define).tokens = t;
            }
            last = t;
        }
        if PC_ReadLine(source, &mut token) == 0 {
            break;
        }
    }
    if !last.is_null() {
        //check for merge operators at the beginning or end
        if streq((*(*define).tokens).string.as_ptr(), c"##") || streq((*last).string.as_ptr(), c"##") {
            source_error(source, c"define with misplaced ##".as_ptr());
            return qfalse;
        }
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_DefineFromString(string: *mut c_char) -> *mut define_t {
    let mut src: source_t = zeroed();

    PC_InitTokenHeap();

    let script = LoadScriptMemory(string, strlen(string) as c_int, cs!("*extern"));
    //create a new source
    strncpy(src.filename.as_mut_ptr(), c"*extern".as_ptr(), MAX_PATH);
    src.scriptstack = script;
    src.definehash = GetClearedMemory((DEFINEHASHSIZE * size_of::<*mut define_t>()) as c_ulong) as *mut *mut define_t;
    //create a define from the source
    let res = PC_Directive_define(&mut src);
    //free any tokens if left
    let mut t = src.tokens;
    while !t.is_null() {
        src.tokens = (*src.tokens).next;
        PC_FreeToken(t);
        t = src.tokens;
    }
    let mut def: *mut define_t = null_mut();
    for i in 0..DEFINEHASHSIZE {
        if !(*src.definehash.add(i)).is_null() {
            def = *src.definehash.add(i);
            break;
        }
    }
    FreeMemory(src.definehash as _);
    FreeScript(script);
    //if the define was created succesfully
    if res > 0 {
        return def;
    }
    //free the define is created
    if !src.defines.is_null() {
        PC_FreeDefine(def);
    }
    null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn PC_AddDefine(source: *mut source_t, string: *mut c_char) -> c_int {
    let define = PC_DefineFromString(string);
    if define.is_null() {
        return qfalse;
    }
    PC_AddDefineToHash(define, (*source).definehash);
    qtrue
}

/// add a globals define that will be added to all opened sources
#[no_mangle]
pub unsafe extern "C" fn PC_AddGlobalDefine(string: *mut c_char) -> c_int {
    let define = PC_DefineFromString(string);
    if define.is_null() {
        return qfalse;
    }
    (*define).next = globaldefines;
    globaldefines = define;
    qtrue
}

/// remove the given global define
#[no_mangle]
pub unsafe extern "C" fn PC_RemoveGlobalDefine(name: *mut c_char) -> c_int {
    let define = PC_FindDefine(globaldefines, name);
    if !define.is_null() {
        PC_FreeDefine(define);
        return qtrue;
    }
    qfalse
}

/// remove all globals defines
#[no_mangle]
pub unsafe extern "C" fn PC_RemoveAllGlobalDefines() {
    let mut define = globaldefines;
    while !define.is_null() {
        globaldefines = (*globaldefines).next;
        PC_FreeDefine(define);
        define = globaldefines;
    }
}

#[no_mangle]
pub unsafe extern "C" fn PC_CopyDefine(_source: *mut source_t, define: *mut define_t) -> *mut define_t {
    let newdefine = GetMemory((size_of::<define_t>() + strlen((*define).name) + 1) as c_ulong) as *mut define_t;
    //copy the define name
    (*newdefine).name = (newdefine as *mut c_char).add(size_of::<define_t>());
    strcpy((*newdefine).name, (*define).name);
    (*newdefine).flags = (*define).flags;
    (*newdefine).builtin = (*define).builtin;
    (*newdefine).numparms = (*define).numparms;
    //the define is not linked
    (*newdefine).next = null_mut();
    (*newdefine).hashnext = null_mut();
    //copy the define tokens
    (*newdefine).tokens = null_mut();
    let mut lasttoken: *mut token_t = null_mut();
    let mut token = (*define).tokens;
    while !token.is_null() {
        let newtoken = PC_CopyToken(token);
        (*newtoken).next = null_mut();
        if !lasttoken.is_null() {
            (*lasttoken).next = newtoken;
        } else {
            (*newdefine).tokens = newtoken;
        }
        lasttoken = newtoken;
        token = (*token).next;
    }
    //copy the define parameters
    (*newdefine).parms = null_mut();
    lasttoken = null_mut();
    token = (*define).parms;
    while !token.is_null() {
        let newtoken = PC_CopyToken(token);
        (*newtoken).next = null_mut();
        if !lasttoken.is_null() {
            (*lasttoken).next = newtoken;
        } else {
            (*newdefine).parms = newtoken;
        }
        lasttoken = newtoken;
        token = (*token).next;
    }
    newdefine
}

#[no_mangle]
pub unsafe extern "C" fn PC_AddGlobalDefinesToSource(source: *mut source_t) {
    let mut define = globaldefines;
    while !define.is_null() {
        let newdefine = PC_CopyDefine(source, define);
        PC_AddDefineToHash(newdefine, (*source).definehash);
        define = (*define).next;
    }
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_if_def(source: *mut source_t, type_: c_int) -> c_int {
    let mut token: token_t = zeroed();

    if PC_ReadLine(source, &mut token) == 0 {
        source_error(source, c"#ifdef without name".as_ptr());
        return qfalse;
    }
    if token.type_ != TT_NAME {
        PC_UnreadSourceToken(source, &mut token);
        source_error(source, c"expected name after #ifdef, found %s".as_ptr(), token.string.as_ptr());
        return qfalse;
    }
    let d = PC_FindHashedDefine((*source).definehash, token.string.as_mut_ptr());
    let skip = ((type_ == INDENT_IFDEF) == d.is_null()) as c_int;
    PC_PushIndent(source, type_, skip);
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_ifdef(source: *mut source_t) -> c_int {
    PC_Directive_if_def(source, INDENT_IFDEF)
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_ifndef(source: *mut source_t) -> c_int {
    PC_Directive_if_def(source, INDENT_IFNDEF)
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_else(source: *mut source_t) -> c_int {
    let mut type_: c_int = 0;
    let mut skip: c_int = 0;

    PC_PopIndent(source, &mut type_, &mut skip);
    if type_ == 0 {
        source_error(source, c"misplaced #else".as_ptr());
        return qfalse;
    }
    if type_ == INDENT_ELSE {
        source_error(source, c"#else after #else".as_ptr());
        return qfalse;
    }
    PC_PushIndent(source, INDENT_ELSE, (skip == 0) as c_int);
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_endif(source: *mut source_t) -> c_int {
    let mut type_: c_int = 0;
    let mut skip: c_int = 0;

    PC_PopIndent(source, &mut type_, &mut skip);
    if type_ == 0 {
        source_error(source, c"misplaced #endif".as_ptr());
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub extern "C" fn PC_OperatorPriority(op: c_int) -> c_int {
    match op {
        P_MUL => 15,
        P_DIV => 15,
        P_MOD => 15,
        P_ADD => 14,
        P_SUB => 14,
        P_LOGIC_AND => 7,
        P_LOGIC_OR => 6,
        P_LOGIC_GEQ => 12,
        P_LOGIC_LEQ => 12,
        P_LOGIC_EQ => 11,
        P_LOGIC_UNEQ => 11,
        P_LOGIC_NOT => 16,
        P_LOGIC_GREATER => 12,
        P_LOGIC_LESS => 12,
        P_RSHIFT => 13,
        P_LSHIFT => 13,
        P_BIN_AND => 10,
        P_BIN_OR => 8,
        P_BIN_XOR => 9,
        P_BIN_NOT => 16,
        P_COLON => 5,
        P_QUESTIONMARK => 5,
        _ => qfalse,
    }
}

const MAX_VALUES: usize = 64;
const MAX_OPERATORS: usize = 64;

#[no_mangle]
pub unsafe extern "C" fn PC_EvaluateTokens(
    source: *mut source_t,
    tokens: *mut token_t,
    intvalue: *mut c_long,
    floatvalue: *mut f64,
    integer: c_int,
) -> c_int {
    let mut o: *mut operator_t;
    let mut firstoperator: *mut operator_t = null_mut();
    let mut lastoperator: *mut operator_t = null_mut();
    let mut v: *mut value_t = null_mut();
    let mut firstvalue: *mut value_t = null_mut();
    let mut lastvalue: *mut value_t = null_mut();
    let mut brace = 0;
    let mut parentheses: c_int = 0;
    let mut error = 0;
    let mut lastwasvalue = 0;
    let mut negativevalue = 0;
    let mut questmarkintvalue: c_int;
    let mut questmarkfloatvalue: f64;
    let mut gotquestmarkvalue;

    let mut operator_heap: [operator_t; MAX_OPERATORS] = zeroed();
    let mut numoperators: usize = 0;
    let mut value_heap: [value_t; MAX_VALUES] = zeroed();
    let mut numvalues: usize = 0;

    if !intvalue.is_null() {
        *intvalue = 0;
    }
    if !floatvalue.is_null() {
        *floatvalue = 0.0;
    }
    // AllocValue: the C's macro breaks out of the enclosing switch
    macro_rules! alloc_value {
        () => {
            if numvalues >= MAX_VALUES {
                source_error(source, c"out of value space\n".as_ptr());
                error = 1;
                None
            } else {
                let p = value_heap.as_mut_ptr().add(numvalues);
                numvalues += 1;
                Some(p)
            }
        };
    }
    let mut t = tokens;
    while !t.is_null() {
        'sw: {
            match (*t).type_ {
                TT_NAME => {
                    if lastwasvalue != 0 || negativevalue != 0 {
                        source_error(source, c"syntax error in #if/#elif".as_ptr());
                        error = 1;
                        break 'sw;
                    }
                    if !streq((*t).string.as_ptr(), c"defined") {
                        source_error(source, c"undefined name %s in #if/#elif".as_ptr(), (*t).string.as_ptr());
                        error = 1;
                        break 'sw;
                    }
                    t = (*t).next;
                    // a trailing "defined": the C reads through NULL here
                    if !t.is_null() && streq((*t).string.as_ptr(), c"(") {
                        brace = qtrue;
                        t = (*t).next;
                    }
                    if t.is_null() || (*t).type_ != TT_NAME {
                        source_error(source, c"defined without name in #if/#elif".as_ptr());
                        error = 1;
                        break 'sw;
                    }
                    let Some(nv) = alloc_value!() else { break 'sw };
                    v = nv;
                    if !PC_FindHashedDefine((*source).definehash, (*t).string.as_mut_ptr()).is_null() {
                        (*v).intvalue = 1;
                        (*v).floatvalue = 1.0;
                    } else {
                        (*v).intvalue = 0;
                        (*v).floatvalue = 0.0;
                    }
                    (*v).parentheses = parentheses;
                    (*v).next = null_mut();
                    (*v).prev = lastvalue;
                    if !lastvalue.is_null() {
                        (*lastvalue).next = v;
                    } else {
                        firstvalue = v;
                    }
                    lastvalue = v;
                    if brace != 0 {
                        t = (*t).next;
                        if t.is_null() || !streq((*t).string.as_ptr(), c")") {
                            source_error(source, c"defined without ) in #if/#elif".as_ptr());
                            error = 1;
                            break 'sw;
                        }
                    }
                    brace = qfalse;
                    // defined() creates a value
                    lastwasvalue = 1;
                }
                TT_NUMBER => {
                    if lastwasvalue != 0 {
                        source_error(source, c"syntax error in #if/#elif".as_ptr());
                        error = 1;
                        break 'sw;
                    }
                    let Some(nv) = alloc_value!() else { break 'sw };
                    v = nv;
                    if negativevalue != 0 {
                        (*v).intvalue = ((*t).intvalue as c_int).wrapping_neg() as c_long;
                        (*v).floatvalue = -(*t).floatvalue.to_f64();
                    } else {
                        (*v).intvalue = (*t).intvalue as c_long;
                        (*v).floatvalue = (*t).floatvalue.to_f64();
                    }
                    (*v).parentheses = parentheses;
                    (*v).next = null_mut();
                    (*v).prev = lastvalue;
                    if !lastvalue.is_null() {
                        (*lastvalue).next = v;
                    } else {
                        firstvalue = v;
                    }
                    lastvalue = v;
                    //last token was a value
                    lastwasvalue = 1;
                    negativevalue = 0;
                }
                TT_PUNCTUATION => {
                    if negativevalue != 0 {
                        source_error(source, c"misplaced minus sign in #if/#elif".as_ptr());
                        error = 1;
                        break 'sw;
                    }
                    if (*t).subtype == P_PARENTHESESOPEN {
                        parentheses += 1;
                        break 'sw;
                    } else if (*t).subtype == P_PARENTHESESCLOSE {
                        parentheses -= 1;
                        if parentheses < 0 {
                            source_error(source, c"too many ) in #if/#elsif".as_ptr());
                            error = 1;
                        }
                        break 'sw;
                    }
                    //check for invalid operators on floating point values
                    if integer == 0 {
                        let s = (*t).subtype;
                        if s == P_BIN_NOT || s == P_MOD || s == P_RSHIFT || s == P_LSHIFT || s == P_BIN_AND || s == P_BIN_OR || s == P_BIN_XOR {
                            source_error(source, c"illigal operator %s on floating point operands\n".as_ptr(), (*t).string.as_ptr());
                            error = 1;
                            break 'sw;
                        }
                    }
                    match (*t).subtype {
                        P_LOGIC_NOT | P_BIN_NOT => {
                            if lastwasvalue != 0 {
                                source_error(source, c"! or ~ after value in #if/#elif".as_ptr());
                                error = 1;
                            }
                        }
                        P_INC | P_DEC => {
                            source_error(source, c"++ or -- used in #if/#elif".as_ptr());
                        }
                        P_SUB if lastwasvalue == 0 => {
                            negativevalue = 1;
                        }
                        P_SUB | P_MUL | P_DIV | P_MOD | P_ADD | P_LOGIC_AND | P_LOGIC_OR | P_LOGIC_GEQ | P_LOGIC_LEQ
                        | P_LOGIC_EQ | P_LOGIC_UNEQ | P_LOGIC_GREATER | P_LOGIC_LESS | P_RSHIFT | P_LSHIFT | P_BIN_AND
                        | P_BIN_OR | P_BIN_XOR | P_COLON | P_QUESTIONMARK => {
                            if lastwasvalue == 0 {
                                source_error(source, c"operator %s after operator in #if/#elif".as_ptr(), (*t).string.as_ptr());
                                error = 1;
                            }
                        }
                        _ => {
                            source_error(source, c"invalid operator %s in #if/#elif".as_ptr(), (*t).string.as_ptr());
                            error = 1;
                        }
                    }
                    if error == 0 && negativevalue == 0 {
                        if numoperators >= MAX_OPERATORS {
                            source_error(source, c"out of operator space\n".as_ptr());
                            error = 1;
                            break 'sw;
                        }
                        o = operator_heap.as_mut_ptr().add(numoperators);
                        numoperators += 1;
                        (*o).operator = (*t).subtype;
                        (*o).priority = PC_OperatorPriority((*t).subtype);
                        (*o).parentheses = parentheses;
                        (*o).next = null_mut();
                        (*o).prev = lastoperator;
                        if !lastoperator.is_null() {
                            (*lastoperator).next = o;
                        } else {
                            firstoperator = o;
                        }
                        lastoperator = o;
                        lastwasvalue = 0;
                    }
                }
                _ => {
                    source_error(source, c"unknown %s in #if/#elif".as_ptr(), (*t).string.as_ptr());
                    error = 1;
                }
            }
        }
        if error != 0 {
            break;
        }
        t = (*t).next;
    }
    if error == 0 {
        if lastwasvalue == 0 {
            source_error(source, c"trailing operator in #if/#elif".as_ptr());
            error = 1;
        } else if parentheses != 0 {
            source_error(source, c"too many ( in #if/#elif".as_ptr());
            error = 1;
        }
    }
    gotquestmarkvalue = qfalse;
    questmarkintvalue = 0;
    questmarkfloatvalue = 0.0;
    //while there are operators
    while error == 0 && !firstoperator.is_null() {
        v = firstvalue;
        o = firstoperator;
        while !(*o).next.is_null() {
            //if the current operator is nested deeper in parentheses
            //than the next operator
            if (*o).parentheses > (*(*o).next).parentheses {
                break;
            }
            //if the current and next operator are nested equally deep in parentheses
            if (*o).parentheses == (*(*o).next).parentheses {
                //if the priority of the current operator is equal or higher
                //than the priority of the next operator
                if (*o).priority >= (*(*o).next).priority {
                    break;
                }
            }
            //if the arity of the operator isn't equal to 1
            if (*o).operator != P_LOGIC_NOT && (*o).operator != P_BIN_NOT {
                v = (*v).next;
            }
            //if there's no value or no next value
            if v.is_null() {
                source_error(source, c"mising values in #if/#elif".as_ptr());
                error = 1;
                break;
            }
            o = (*o).next;
        }
        if error != 0 {
            break;
        }
        let v1 = v;
        let v2 = (*v).next;
        let unary = (*o).operator == P_LOGIC_NOT || (*o).operator == P_BIN_NOT;
        // a binary operator without a second value: NULL in the C
        if !unary && v2.is_null() {
            source_error(source, c"mising values in #if/#elif".as_ptr());
            error = 1;
            break;
        }
        let b = |x: bool| x as c_long;
        let bf = |x: bool| x as c_int as f64;
        match (*o).operator {
            P_LOGIC_NOT => {
                (*v1).intvalue = b((*v1).intvalue == 0);
                (*v1).floatvalue = bf((*v1).floatvalue == 0.0);
            }
            P_BIN_NOT => {
                (*v1).intvalue = !(*v1).intvalue;
            }
            P_MUL => {
                (*v1).intvalue = (*v1).intvalue.wrapping_mul((*v2).intvalue);
                (*v1).floatvalue *= (*v2).floatvalue;
            }
            P_DIV => {
                if (*v2).intvalue == 0 || (*v2).floatvalue == 0.0 {
                    source_error(source, c"divide by zero in #if/#elif\n".as_ptr());
                    error = 1;
                } else {
                    (*v1).intvalue = (*v1).intvalue.wrapping_div((*v2).intvalue);
                    (*v1).floatvalue /= (*v2).floatvalue;
                }
            }
            P_MOD => {
                if (*v2).intvalue == 0 {
                    source_error(source, c"divide by zero in #if/#elif\n".as_ptr());
                    error = 1;
                } else {
                    (*v1).intvalue = (*v1).intvalue.wrapping_rem((*v2).intvalue);
                }
            }
            P_ADD => {
                (*v1).intvalue = (*v1).intvalue.wrapping_add((*v2).intvalue);
                (*v1).floatvalue += (*v2).floatvalue;
            }
            P_SUB => {
                (*v1).intvalue = (*v1).intvalue.wrapping_sub((*v2).intvalue);
                (*v1).floatvalue -= (*v2).floatvalue;
            }
            P_LOGIC_AND => {
                (*v1).intvalue = b((*v1).intvalue != 0 && (*v2).intvalue != 0);
                (*v1).floatvalue = bf((*v1).floatvalue != 0.0 && (*v2).floatvalue != 0.0);
            }
            P_LOGIC_OR => {
                (*v1).intvalue = b((*v1).intvalue != 0 || (*v2).intvalue != 0);
                (*v1).floatvalue = bf((*v1).floatvalue != 0.0 || (*v2).floatvalue != 0.0);
            }
            P_LOGIC_GEQ => {
                (*v1).intvalue = b((*v1).intvalue >= (*v2).intvalue);
                (*v1).floatvalue = bf((*v1).floatvalue >= (*v2).floatvalue);
            }
            P_LOGIC_LEQ => {
                (*v1).intvalue = b((*v1).intvalue <= (*v2).intvalue);
                (*v1).floatvalue = bf((*v1).floatvalue <= (*v2).floatvalue);
            }
            P_LOGIC_EQ => {
                (*v1).intvalue = b((*v1).intvalue == (*v2).intvalue);
                (*v1).floatvalue = bf((*v1).floatvalue == (*v2).floatvalue);
            }
            P_LOGIC_UNEQ => {
                (*v1).intvalue = b((*v1).intvalue != (*v2).intvalue);
                (*v1).floatvalue = bf((*v1).floatvalue != (*v2).floatvalue);
            }
            P_LOGIC_GREATER => {
                (*v1).intvalue = b((*v1).intvalue > (*v2).intvalue);
                (*v1).floatvalue = bf((*v1).floatvalue > (*v2).floatvalue);
            }
            P_LOGIC_LESS => {
                (*v1).intvalue = b((*v1).intvalue < (*v2).intvalue);
                (*v1).floatvalue = bf((*v1).floatvalue < (*v2).floatvalue);
            }
            P_RSHIFT => {
                (*v1).intvalue = (*v1).intvalue.wrapping_shr((*v2).intvalue as u32);
            }
            P_LSHIFT => {
                (*v1).intvalue = (*v1).intvalue.wrapping_shl((*v2).intvalue as u32);
            }
            P_BIN_AND => {
                (*v1).intvalue &= (*v2).intvalue;
            }
            P_BIN_OR => {
                (*v1).intvalue |= (*v2).intvalue;
            }
            P_BIN_XOR => {
                (*v1).intvalue ^= (*v2).intvalue;
            }
            P_COLON => {
                if gotquestmarkvalue == 0 {
                    source_error(source, c": without ? in #if/#elif".as_ptr());
                    error = 1;
                } else {
                    if integer != 0 {
                        if questmarkintvalue == 0 {
                            (*v1).intvalue = (*v2).intvalue;
                        }
                    } else if questmarkfloatvalue == 0.0 {
                        (*v1).floatvalue = (*v2).floatvalue;
                    }
                    gotquestmarkvalue = qfalse;
                }
            }
            P_QUESTIONMARK => {
                if gotquestmarkvalue != 0 {
                    source_error(source, c"? after ? in #if/#elif".as_ptr());
                    error = 1;
                } else {
                    questmarkintvalue = (*v1).intvalue as c_int;
                    questmarkfloatvalue = (*v1).floatvalue;
                    gotquestmarkvalue = qtrue;
                }
            }
            _ => {}
        }
        if error != 0 {
            break;
        }
        //if not an operator with arity 1
        if !unary {
            //remove the second value if not question mark operator
            if (*o).operator != P_QUESTIONMARK {
                v = (*v).next;
            }
            if !(*v).prev.is_null() {
                (*(*v).prev).next = (*v).next;
            } else {
                firstvalue = (*v).next;
            }
            if !(*v).next.is_null() {
                (*(*v).next).prev = (*v).prev;
            } else {
                lastvalue = (*v).prev;
            }
        }
        //remove the operator
        if !(*o).prev.is_null() {
            (*(*o).prev).next = (*o).next;
        } else {
            firstoperator = (*o).next;
        }
        if !(*o).next.is_null() {
            (*(*o).next).prev = (*o).prev;
        } else {
            lastoperator = (*o).prev;
        }
    }
    let _ = lastoperator;
    let _ = lastvalue;
    if !firstvalue.is_null() {
        if !intvalue.is_null() {
            *intvalue = (*firstvalue).intvalue;
        }
        if !floatvalue.is_null() {
            *floatvalue = (*firstvalue).floatvalue;
        }
    }
    if error == 0 {
        return qtrue;
    }
    if !intvalue.is_null() {
        *intvalue = 0;
    }
    if !floatvalue.is_null() {
        *floatvalue = 0.0;
    }
    qfalse
}

/// Appends a copy of token to the list first..last.
unsafe fn append_copy(token: *mut token_t, first: &mut *mut token_t, last: &mut *mut token_t) {
    let t = PC_CopyToken(token);
    (*t).next = null_mut();
    if !(*last).is_null() {
        (**last).next = t;
    } else {
        *first = t;
    }
    *last = t;
}

unsafe fn free_list(mut t: *mut token_t) {
    while !t.is_null() {
        let nexttoken = (*t).next;
        PC_FreeToken(t);
        t = nexttoken;
    }
}

#[no_mangle]
pub unsafe extern "C" fn PC_Evaluate(source: *mut source_t, intvalue: *mut c_long, floatvalue: *mut f64, integer: c_int) -> c_int {
    let mut token: token_t = zeroed();
    let mut defined = qfalse;

    if !intvalue.is_null() {
        *intvalue = 0;
    }
    if !floatvalue.is_null() {
        *floatvalue = 0.0;
    }
    if PC_ReadLine(source, &mut token) == 0 {
        source_error(source, c"no value after #if/#elif".as_ptr());
        return qfalse;
    }
    let mut firsttoken: *mut token_t = null_mut();
    let mut lasttoken: *mut token_t = null_mut();
    loop {
        //if the token is a name
        if token.type_ == TT_NAME {
            if defined != 0 {
                defined = qfalse;
                append_copy(&mut token, &mut firsttoken, &mut lasttoken);
            } else if streq(token.string.as_ptr(), c"defined") {
                defined = qtrue;
                append_copy(&mut token, &mut firsttoken, &mut lasttoken);
            } else {
                //then it must be a define
                let define = PC_FindHashedDefine((*source).definehash, token.string.as_mut_ptr());
                if define.is_null() {
                    source_error(source, c"can't evaluate %s, not defined".as_ptr(), token.string.as_ptr());
                    return qfalse;
                }
                if PC_ExpandDefineIntoSource(source, &mut token, define) == 0 {
                    return qfalse;
                }
            }
        }
        //if the token is a number or a punctuation
        else if token.type_ == TT_NUMBER || token.type_ == TT_PUNCTUATION {
            append_copy(&mut token, &mut firsttoken, &mut lasttoken);
        } else {
            //can't evaluate the token
            source_error(source, c"can't evaluate %s".as_ptr(), token.string.as_ptr());
            return qfalse;
        }
        if PC_ReadLine(source, &mut token) == 0 {
            break;
        }
    }
    if PC_EvaluateTokens(source, firsttoken, intvalue, floatvalue, integer) == 0 {
        return qfalse;
    }
    free_list(firsttoken);
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_DollarEvaluate(source: *mut source_t, intvalue: *mut c_long, floatvalue: *mut f64, integer: c_int) -> c_int {
    let mut defined = qfalse;
    let mut token: token_t = zeroed();

    if !intvalue.is_null() {
        *intvalue = 0;
    }
    if !floatvalue.is_null() {
        *floatvalue = 0.0;
    }
    if PC_ReadSourceToken(source, &mut token) == 0 {
        source_error(source, c"no leading ( after $evalint/$evalfloat".as_ptr());
        return qfalse;
    }
    if PC_ReadSourceToken(source, &mut token) == 0 {
        source_error(source, c"nothing to evaluate".as_ptr());
        return qfalse;
    }
    let mut indent = 1;
    let mut firsttoken: *mut token_t = null_mut();
    let mut lasttoken: *mut token_t = null_mut();
    loop {
        //if the token is a name
        if token.type_ == TT_NAME {
            if defined != 0 {
                defined = qfalse;
                append_copy(&mut token, &mut firsttoken, &mut lasttoken);
            } else if streq(token.string.as_ptr(), c"defined") {
                defined = qtrue;
                append_copy(&mut token, &mut firsttoken, &mut lasttoken);
            } else {
                //then it must be a define
                let define = PC_FindHashedDefine((*source).definehash, token.string.as_mut_ptr());
                if define.is_null() {
                    source_error(source, c"can't evaluate %s, not defined".as_ptr(), token.string.as_ptr());
                    return qfalse;
                }
                if PC_ExpandDefineIntoSource(source, &mut token, define) == 0 {
                    return qfalse;
                }
            }
        }
        //if the token is a number or a punctuation
        else if token.type_ == TT_NUMBER || token.type_ == TT_PUNCTUATION {
            if token.string[0] == ch(b'(') {
                indent += 1;
            } else if token.string[0] == ch(b')') {
                indent -= 1;
            }
            if indent <= 0 {
                break;
            }
            append_copy(&mut token, &mut firsttoken, &mut lasttoken);
        } else {
            //can't evaluate the token
            source_error(source, c"can't evaluate %s".as_ptr(), token.string.as_ptr());
            return qfalse;
        }
        if PC_ReadSourceToken(source, &mut token) == 0 {
            break;
        }
    }
    if PC_EvaluateTokens(source, firsttoken, intvalue, floatvalue, integer) == 0 {
        return qfalse;
    }
    free_list(firsttoken);
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_elif(source: *mut source_t) -> c_int {
    let mut value: c_long = 0;
    let mut type_: c_int = 0;
    let mut skip: c_int = 0;

    PC_PopIndent(source, &mut type_, &mut skip);
    if type_ == 0 || type_ == INDENT_ELSE {
        source_error(source, c"misplaced #elif".as_ptr());
        return qfalse;
    }
    if PC_Evaluate(source, &mut value, null_mut(), qtrue) == 0 {
        return qfalse;
    }
    skip = (value == 0) as c_int;
    PC_PushIndent(source, INDENT_ELIF, skip);
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_if(source: *mut source_t) -> c_int {
    let mut value: c_long = 0;

    if PC_Evaluate(source, &mut value, null_mut(), qtrue) == 0 {
        return qfalse;
    }
    let skip = (value == 0) as c_int;
    PC_PushIndent(source, INDENT_IF, skip);
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_line(source: *mut source_t) -> c_int {
    source_error(source, c"#line directive not supported".as_ptr());
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_error(source: *mut source_t) -> c_int {
    let mut token: token_t = zeroed();

    token.string[0] = 0;
    PC_ReadSourceToken(source, &mut token);
    source_error(source, c"#error directive: %s".as_ptr(), token.string.as_ptr());
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_pragma(source: *mut source_t) -> c_int {
    let mut token: token_t = zeroed();

    source_warning(source, c"#pragma directive not supported".as_ptr());
    while PC_ReadLine(source, &mut token) != 0 {}
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn UnreadSignToken(source: *mut source_t) {
    let mut token: token_t = zeroed();

    token.line = (*(*source).scriptstack).line;
    token.whitespace_p = (*(*source).scriptstack).script_p;
    token.endwhitespace_p = (*(*source).scriptstack).script_p;
    token.linescrossed = 0;
    strcpy(token.string.as_mut_ptr(), c"-".as_ptr());
    token.type_ = TT_PUNCTUATION;
    token.subtype = P_SUB;
    PC_UnreadSourceToken(source, &mut token);
}

/// A number token at the current script position, as #eval and $evalint
/// unread their result.
unsafe fn result_token(source: *mut source_t) -> token_t {
    let mut token: token_t = zeroed();
    token.line = (*(*source).scriptstack).line;
    token.whitespace_p = (*(*source).scriptstack).script_p;
    token.endwhitespace_p = (*(*source).scriptstack).script_p;
    token.linescrossed = 0;
    token
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_eval(source: *mut source_t) -> c_int {
    let mut value: c_long = 0;

    if PC_Evaluate(source, &mut value, null_mut(), qtrue) == 0 {
        return qfalse;
    }
    let mut token = result_token(source);
    sprintf(token.string.as_mut_ptr(), c"%d".as_ptr(), (value as c_int).wrapping_abs());
    token.type_ = TT_NUMBER;
    token.subtype = TT_INTEGER | TT_LONG | TT_DECIMAL;
    PC_UnreadSourceToken(source, &mut token);
    if value < 0 {
        UnreadSignToken(source);
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_Directive_evalfloat(source: *mut source_t) -> c_int {
    let mut value: f64 = 0.0;

    if PC_Evaluate(source, null_mut(), &mut value, qfalse) == 0 {
        return qfalse;
    }
    let mut token = result_token(source);
    sprintf(token.string.as_mut_ptr(), c"%1.2f".as_ptr(), value.abs());
    token.type_ = TT_NUMBER;
    token.subtype = TT_FLOAT | TT_LONG | TT_DECIMAL;
    PC_UnreadSourceToken(source, &mut token);
    if value < 0.0 {
        UnreadSignToken(source);
    }
    qtrue
}

type Directive = unsafe extern "C" fn(*mut source_t) -> c_int;

static DIRECTIVES: [(&std::ffi::CStr, Directive); 14] = [
    (c"if", PC_Directive_if),
    (c"ifdef", PC_Directive_ifdef),
    (c"ifndef", PC_Directive_ifndef),
    (c"elif", PC_Directive_elif),
    (c"else", PC_Directive_else),
    (c"endif", PC_Directive_endif),
    (c"include", PC_Directive_include),
    (c"define", PC_Directive_define),
    (c"undef", PC_Directive_undef),
    (c"line", PC_Directive_line),
    (c"error", PC_Directive_error),
    (c"pragma", PC_Directive_pragma),
    (c"eval", PC_Directive_eval),
    (c"evalfloat", PC_Directive_evalfloat),
];

#[no_mangle]
pub unsafe extern "C" fn PC_ReadDirective(source: *mut source_t) -> c_int {
    let mut token: token_t = zeroed();

    //read the directive name
    if PC_ReadSourceToken(source, &mut token) == 0 {
        source_error(source, c"found # without name".as_ptr());
        return qfalse;
    }
    //directive name must be on the same line
    if token.linescrossed > 0 {
        PC_UnreadSourceToken(source, &mut token);
        source_error(source, c"found # at end of line".as_ptr());
        return qfalse;
    }
    //if if is a name
    if token.type_ == TT_NAME {
        //find the precompiler directive
        for (name, func) in DIRECTIVES.iter() {
            if strcmp(name.as_ptr(), token.string.as_ptr()) == 0 {
                return func(source);
            }
        }
    }
    source_error(source, c"unknown precompiler directive %s".as_ptr(), token.string.as_ptr());
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn PC_DollarDirective_evalint(source: *mut source_t) -> c_int {
    let mut value: c_long = 0;

    if PC_DollarEvaluate(source, &mut value, null_mut(), qtrue) == 0 {
        return qfalse;
    }
    let mut token = result_token(source);
    sprintf(token.string.as_mut_ptr(), c"%d".as_ptr(), (value as c_int).wrapping_abs());
    token.type_ = TT_NUMBER;
    token.subtype = TT_INTEGER | TT_LONG | TT_DECIMAL;
    token.intvalue = value as c_ulong;
    token.floatvalue = LongDouble::from_i64(value);
    PC_UnreadSourceToken(source, &mut token);
    if value < 0 {
        UnreadSignToken(source);
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_DollarDirective_evalfloat(source: *mut source_t) -> c_int {
    let mut value: f64 = 0.0;

    if PC_DollarEvaluate(source, null_mut(), &mut value, qfalse) == 0 {
        return qfalse;
    }
    let mut token = result_token(source);
    sprintf(token.string.as_mut_ptr(), c"%1.2f".as_ptr(), value.abs());
    token.type_ = TT_NUMBER;
    token.subtype = TT_FLOAT | TT_LONG | TT_DECIMAL;
    token.intvalue = c_dtoul(value);
    token.floatvalue = LongDouble::from_f64(value);
    PC_UnreadSourceToken(source, &mut token);
    if value < 0.0 {
        UnreadSignToken(source);
    }
    qtrue
}

static DOLLARDIRECTIVES: [(&std::ffi::CStr, Directive); 2] =
    [(c"evalint", PC_DollarDirective_evalint), (c"evalfloat", PC_DollarDirective_evalfloat)];

#[no_mangle]
pub unsafe extern "C" fn PC_ReadDollarDirective(source: *mut source_t) -> c_int {
    let mut token: token_t = zeroed();

    //read the directive name
    if PC_ReadSourceToken(source, &mut token) == 0 {
        source_error(source, c"found $ without name".as_ptr());
        return qfalse;
    }
    //directive name must be on the same line
    if token.linescrossed > 0 {
        PC_UnreadSourceToken(source, &mut token);
        source_error(source, c"found $ at end of line".as_ptr());
        return qfalse;
    }
    //if if is a name
    if token.type_ == TT_NAME {
        //find the precompiler directive
        for (name, func) in DOLLARDIRECTIVES.iter() {
            if strcmp(name.as_ptr(), token.string.as_ptr()) == 0 {
                return func(source);
            }
        }
    }
    PC_UnreadSourceToken(source, &mut token);
    source_error(source, c"unknown precompiler directive %s".as_ptr(), token.string.as_ptr());
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn PC_ReadToken(source: *mut source_t, token: *mut token_t) -> c_int {
    loop {
        if PC_ReadSourceToken(source, token) == 0 {
            return qfalse;
        }
        //check for precompiler directives
        if (*token).type_ == TT_PUNCTUATION && (*token).string[0] == ch(b'#') {
            //read the precompiler directive
            if PC_ReadDirective(source) == 0 {
                return qfalse;
            }
            continue;
        }
        if (*token).type_ == TT_PUNCTUATION && (*token).string[0] == ch(b'$') {
            //read the precompiler directive
            if PC_ReadDollarDirective(source) == 0 {
                return qfalse;
            }
            continue;
        }
        // recursively concatenate strings that are behind each other still resolving defines
        if (*token).type_ == TT_STRING {
            let mut newtoken: token_t = zeroed();
            if PC_ReadToken(source, &mut newtoken) != 0 {
                if newtoken.type_ == TT_STRING {
                    let s = (*token).string.as_mut_ptr();
                    *s.add(strlen(s) - 1) = 0;
                    if strlen(s) + strlen(newtoken.string.as_ptr().add(1)) + 1 >= MAX_TOKEN_U {
                        source_error(source, c"string longer than MAX_TOKEN %d\n".as_ptr(), MAX_TOKEN);
                        return qfalse;
                    }
                    strcat(s, newtoken.string.as_ptr().add(1));
                } else {
                    PC_UnreadToken(source, &mut newtoken);
                }
            }
        }
        //if skipping source because of conditional compilation
        if (*source).skip != 0 {
            continue;
        }
        //if the token is a name
        if (*token).type_ == TT_NAME {
            //check if the name is a define macro
            let define = PC_FindHashedDefine((*source).definehash, (*token).string.as_mut_ptr());
            //if it is a define macro
            if !define.is_null() {
                //expand the defined macro
                if PC_ExpandDefineIntoSource(source, token, define) == 0 {
                    return qfalse;
                }
                continue;
            }
        }
        //copy token for unreading
        (*source).token = *token;
        //found a token
        return qtrue;
    }
}

#[no_mangle]
pub unsafe extern "C" fn PC_ExpectTokenString(source: *mut source_t, string: *mut c_char) -> c_int {
    let mut token: token_t = zeroed();

    if PC_ReadToken(source, &mut token) == 0 {
        source_error(source, c"couldn't find expected %s".as_ptr(), string);
        return qfalse;
    }
    if strcmp(token.string.as_ptr(), string) != 0 {
        source_error(source, c"expected %s, found %s".as_ptr(), string, token.string.as_ptr());
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_ExpectTokenType(source: *mut source_t, type_: c_int, subtype: c_int, token: *mut token_t) -> c_int {
    let mut str_ = [0 as c_char; MAX_TOKEN_U];
    let s = str_.as_mut_ptr();

    if PC_ReadToken(source, token) == 0 {
        source_error(source, c"couldn't read expected token".as_ptr());
        return qfalse;
    }
    if (*token).type_ != type_ {
        strcpy(s, c"".as_ptr());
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
        source_error(source, c"expected a %s, found %s".as_ptr(), s, (*token).string.as_ptr());
        return qfalse;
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
            source_error(source, c"expected %s, found %s".as_ptr(), s, (*token).string.as_ptr());
            return qfalse;
        }
    } else if (*token).type_ == TT_PUNCTUATION && (*token).subtype != subtype {
        source_error(source, c"found %s".as_ptr(), (*token).string.as_ptr());
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_ExpectAnyToken(source: *mut source_t, token: *mut token_t) -> c_int {
    if PC_ReadToken(source, token) == 0 {
        source_error(source, c"couldn't read expected token".as_ptr());
        qfalse
    } else {
        qtrue
    }
}

#[no_mangle]
pub unsafe extern "C" fn PC_CheckTokenString(source: *mut source_t, string: *mut c_char) -> c_int {
    let mut tok: token_t = zeroed();

    if PC_ReadToken(source, &mut tok) == 0 {
        return qfalse;
    }
    //if the token is available
    if strcmp(tok.string.as_ptr(), string) == 0 {
        return qtrue;
    }
    PC_UnreadSourceToken(source, &mut tok);
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn PC_CheckTokenType(source: *mut source_t, type_: c_int, subtype: c_int, token: *mut token_t) -> c_int {
    let mut tok: token_t = zeroed();

    if PC_ReadToken(source, &mut tok) == 0 {
        return qfalse;
    }
    //if the type matches
    if tok.type_ == type_ && (tok.subtype & subtype) == subtype {
        *token = tok;
        return qtrue;
    }
    PC_UnreadSourceToken(source, &mut tok);
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn PC_SkipUntilString(source: *mut source_t, string: *mut c_char) -> c_int {
    let mut token: token_t = zeroed();

    while PC_ReadToken(source, &mut token) != 0 {
        if strcmp(token.string.as_ptr(), string) == 0 {
            return qtrue;
        }
    }
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn PC_UnreadLastToken(source: *mut source_t) {
    PC_UnreadSourceToken(source, addr_of_mut!((*source).token));
}

#[no_mangle]
pub unsafe extern "C" fn PC_UnreadToken(source: *mut source_t, token: *mut token_t) {
    PC_UnreadSourceToken(source, token);
}

#[no_mangle]
pub unsafe extern "C" fn PC_SetIncludePath(source: *mut source_t, path: *mut c_char) {
    let inc = (*source).includepath.as_mut_ptr();
    strncpy(inc, path, MAX_PATH);
    //add trailing path seperator; for an empty path the C reads the byte
    //before includepath, the last of filename
    let last = *inc.offset(strlen(inc) as isize - 1);
    if last != ch(b'\\') && last != ch(b'/') {
        strcat(inc, c"/".as_ptr());
    }
}

#[no_mangle]
pub unsafe extern "C" fn PC_SetPunctuations(source: *mut source_t, p: *mut punctuation_t) {
    (*source).punctuations = p;
}

/// A source over script, as LoadSourceFile and LoadSourceMemory make it.
unsafe fn new_source(script: *mut script_t, name: *const c_char) -> *mut source_t {
    (*script).next = null_mut();

    let source = GetMemory(size_of::<source_t>() as c_ulong) as *mut source_t;
    memzero(source);

    strncpy((*source).filename.as_mut_ptr(), name, MAX_PATH);
    (*source).scriptstack = script;
    (*source).tokens = null_mut();
    (*source).defines = null_mut();
    (*source).indentstack = null_mut();
    (*source).skip = 0;
    (*source).definehash = GetClearedMemory((DEFINEHASHSIZE * size_of::<*mut define_t>()) as c_ulong) as *mut *mut define_t;
    PC_AddGlobalDefinesToSource(source);
    source
}

#[no_mangle]
pub unsafe extern "C" fn LoadSourceFile(filename: *const c_char) -> *mut source_t {
    PC_InitTokenHeap();

    let script = LoadScriptFile(filename);
    if script.is_null() {
        return null_mut();
    }
    new_source(script, filename)
}

#[no_mangle]
pub unsafe extern "C" fn LoadSourceMemory(ptr: *mut c_char, length: c_int, name: *mut c_char) -> *mut source_t {
    PC_InitTokenHeap();

    let script = LoadScriptMemory(ptr, length, name);
    if script.is_null() {
        return null_mut();
    }
    new_source(script, name)
}

#[no_mangle]
pub unsafe extern "C" fn FreeSource(source: *mut source_t) {
    //free all the scripts
    while !(*source).scriptstack.is_null() {
        let script = (*source).scriptstack;
        (*source).scriptstack = (*(*source).scriptstack).next;
        FreeScript(script);
    }
    //free all the tokens
    while !(*source).tokens.is_null() {
        let token = (*source).tokens;
        (*source).tokens = (*(*source).tokens).next;
        PC_FreeToken(token);
    }
    for i in 0..DEFINEHASHSIZE {
        while !(*(*source).definehash.add(i)).is_null() {
            let define = *(*source).definehash.add(i);
            *(*source).definehash.add(i) = (*(*(*source).definehash.add(i))).hashnext;
            PC_FreeDefine(define);
        }
    }
    //free all indents
    while !(*source).indentstack.is_null() {
        let indent = (*source).indentstack;
        (*source).indentstack = (*(*source).indentstack).next;
        FreeMemory(indent as _);
    }
    if !(*source).definehash.is_null() {
        FreeMemory((*source).definehash as _);
    }
    //free the source itself
    FreeMemory(source as _);
}

const MAX_SOURCEFILES: usize = 64;

#[no_mangle]
pub static mut sourceFiles: [*mut source_t; MAX_SOURCEFILES] = [null_mut(); MAX_SOURCEFILES];

#[no_mangle]
pub unsafe extern "C" fn PC_LoadSourceHandle(filename: *const c_char) -> c_int {
    let mut i = 1;
    while i < MAX_SOURCEFILES {
        if sourceFiles[i].is_null() {
            break;
        }
        i += 1;
    }
    if i >= MAX_SOURCEFILES {
        return 0;
    }
    PS_SetBaseFolder(cs!(""));
    let source = LoadSourceFile(filename);
    if source.is_null() {
        return 0;
    }
    sourceFiles[i] = source;
    i as c_int
}

#[no_mangle]
pub unsafe extern "C" fn PC_FreeSourceHandle(handle: c_int) -> c_int {
    if handle < 1 || handle >= MAX_SOURCEFILES as c_int {
        return qfalse;
    }
    if sourceFiles[handle as usize].is_null() {
        return qfalse;
    }
    FreeSource(sourceFiles[handle as usize]);
    sourceFiles[handle as usize] = null_mut();
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_ReadTokenHandle(handle: c_int, pc_token: *mut pc_token_t) -> c_int {
    let mut token: token_t = zeroed();

    if handle < 1 || handle >= MAX_SOURCEFILES as c_int {
        return 0;
    }
    if sourceFiles[handle as usize].is_null() {
        return 0;
    }
    let ret = PC_ReadToken(sourceFiles[handle as usize], &mut token);
    strcpy((*pc_token).string.as_mut_ptr(), token.string.as_ptr());
    (*pc_token).type_ = token.type_;
    (*pc_token).subtype = token.subtype;
    (*pc_token).intvalue = token.intvalue as c_int;
    (*pc_token).floatvalue = token.floatvalue.to_f32();
    if (*pc_token).type_ == TT_STRING {
        StripDoubleQuotes((*pc_token).string.as_mut_ptr());
    }
    ret
}

#[no_mangle]
pub unsafe extern "C" fn PC_SourceFileAndLine(handle: c_int, filename: *mut c_char, line: *mut c_int) -> c_int {
    if handle < 1 || handle >= MAX_SOURCEFILES as c_int {
        return qfalse;
    }
    if sourceFiles[handle as usize].is_null() {
        return qfalse;
    }
    let source = sourceFiles[handle as usize];
    strcpy(filename, (*source).filename.as_ptr());
    if !(*source).scriptstack.is_null() {
        *line = (*(*source).scriptstack).line;
    } else {
        *line = 0;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn PC_SetBaseFolder(path: *mut c_char) {
    PS_SetBaseFolder(path);
}

#[no_mangle]
pub unsafe extern "C" fn PC_CheckOpenSourceHandles() {
    for i in 1..MAX_SOURCEFILES {
        if !sourceFiles[i].is_null() {
            bprint!(PRT_ERROR, "file %s still open in precompiler\n", (*(*sourceFiles[i]).scriptstack).filename.as_ptr());
        }
    }
}
