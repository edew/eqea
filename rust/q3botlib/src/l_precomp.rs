//! l_precomp.c: the C-like precompiler the bot files are read with
//! (#include, #define with parameters, # and ##, #if/#ifdef/#elif/#else,
//! #eval, $evalint/$evalfloat, string concatenation), over l_script's
//! tokens. Built as the botlib builds it: BOTLIB, DEFINEHASHING, NUMBERVALUE.
//! Also the source handles the cgame and ui read menu files through
//! (PC_LoadSourceHandle and friends).
//!
//! Found in the C, and what the port does instead:
//! - `SourceError`/`SourceWarning` format with `vsprintf` into 1024 bytes;
//!   the port uses `snprintf`, cutting a longer message.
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
//!   that they do not set uninitialised; the port zeroes them.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

// assignments the C makes and never reads, kept
#![allow(unused_assignments)]

use std::ffi::{c_char, c_int, c_long, c_ulong, CStr};

use crate::l_script::*;
use crate::ldouble::LongDouble;
use crate::shared::*;

const MAX_DEFINEPARMS: usize = 128;
pub(crate) const DEFINEHASHSIZE: usize = 1024;
const MAX_PATH: usize = MAX_QPATH;
const MAX_TOKEN_U: usize = MAX_TOKEN as usize;
const PATHSEPERATOR_CHAR: c_char = b'/' as c_char;
pub(crate) const MAX_SOURCEFILES: usize = 64;

/// l_precomp.c's globals (`BotLibState::precomp`), with l_script.c's
/// `basefolder` (set by PC_SetBaseFolder before each LoadSourceFile; a
/// source keeps the one it was loaded with for its #includes).
pub struct Precomp {
    /// global defines added to every source loaded, in the C's list order
    pub globaldefines: Vec<define_t>,
    /// the handles' sources (PC_LoadSourceHandle): slot = handle (0 unused)
    pub sourceFiles: [Option<Box<source_t>>; MAX_SOURCEFILES],
    pub basefolder: [c_char; MAX_QPATH],
}

impl Precomp {
    pub const fn new() -> Self {
        Precomp { globaldefines: Vec::new(), sourceFiles: [const { None }; MAX_SOURCEFILES], basefolder: [0; MAX_QPATH] }
    }
}

// __DATE__/__TIME__: shared::c_ctime_now (time + ctime)

/// `SourceError`'s print, of the text `SourceError!` formatted
pub(crate) fn source_error(source: &source_t, text: &CStr) {
    let (filename, line) = file_and_line(source);
    bprint!(PRT_ERROR, "file %s, line %d: %s\n", filename, line, text);
}

/// `SourceWarning`'s print, of the text `SourceWarning!` formatted
pub(crate) fn source_warning(source: &source_t, text: &CStr) {
    let (filename, line) = file_and_line(source);
    bprint!(PRT_WARNING, "file %s, line %d: %s\n", filename, line, text);
}

/// the name and line of the script a source reads from now
fn file_and_line(source: &source_t) -> ([c_char; 1024], c_int) {
    match source.scriptstack.last() {
        Some(s) => (s.filename, s.line),
        None => ([0; 1024], 0),
    }
}

/// strlen of a buffer: up to its first NUL, or all of it
fn strlen(s: &[c_char]) -> usize {
    s.iter().position(|&c| c == 0).unwrap_or(s.len())
}

/// the character at `i`, 0 past the end of the buffer
fn at(s: &[c_char], i: usize) -> c_char {
    s.get(i).copied().unwrap_or(0)
}

/// strcmp(a, b) == 0 of a NUL-terminated buffer
fn streq(a: &[c_char], b: &CStr) -> bool {
    cstr(a) == b
}

/// strcpy of `text` into a buffer (cut at its end)
fn set_bytes(dest: &mut [c_char], text: &[u8]) {
    let n = text.len().min(dest.len() - 1);
    for i in 0..n {
        dest[i] = text[i] as c_char;
    }
    dest[n] = 0;
}

/// strcat into a NUL-terminated buffer, cut at its end
fn strcat_bounded(dest: &mut [c_char], src: &[c_char]) {
    let len = strlen(dest);
    if len + 1 < dest.len() {
        strcpy_bounded(&mut dest[len..], src);
    }
}

pub(crate) fn PC_PushIndent(source: &mut source_t, type_: c_int, skip: c_int) {
    let indent = indent_t { type_, script: source.scriptstack.len(), skip: (skip != 0) as c_int };
    source.skip += indent.skip;
    source.indentstack.push(indent);
}

pub(crate) fn PC_PopIndent(source: &mut source_t, type_: &mut c_int, skip: &mut c_int) {
    *type_ = 0;
    *skip = 0;

    let Some(indent) = source.indentstack.last().copied() else {
        return;
    };
    //must be an indent from the current script
    if indent.script != source.scriptstack.len() {
        return;
    }
    *type_ = indent.type_;
    *skip = indent.skip;
    source.indentstack.pop();
    source.skip -= indent.skip;
}

pub(crate) fn PC_PushScript(source: &mut source_t, script: Box<script_t>) {
    for s in source.scriptstack.iter() {
        if Q_stricmp(&cstr(&s.filename), &cstr(&script.filename)) == 0 {
            SourceError!(source, c"%s recursively included", cstr(&script.filename));
            return;
        }
    }
    //push the script on the script stack
    source.scriptstack.push(*script);
}

// PC_CopyToken: tokens are Copy
// PC_FreeToken: dropping it
pub(crate) fn PC_ReadSourceToken(source: &mut source_t, token: &mut token_t) -> c_int {
    let mut type_: c_int = 0;
    let mut skip: c_int = 0;

    //if there's no token already available
    while source.tokens.is_empty() {
        let Some(script) = source.scriptstack.last_mut() else {
            return qfalse;
        };
        //if there's a token to read from the script
        if PS_ReadToken(script, token) != 0 {
            return qtrue;
        }
        //if at the end of the script
        if EndOfScript(script) != 0 {
            //remove all indents of the script
            while source.indentstack.last().is_some_and(|i| i.script == source.scriptstack.len()) {
                SourceWarning!(source, c"missing #endif");
                PC_PopIndent(source, &mut type_, &mut skip);
            }
        }
        //if this was the initial script
        if source.scriptstack.len() <= 1 {
            return qfalse;
        }
        //remove the script and return to the last one
        source.scriptstack.pop();
    }
    //copy the already available token and remove it from the list
    if let Some(t) = source.tokens.pop() {
        *token = t;
    }
    qtrue
}

pub(crate) fn PC_UnreadSourceToken(source: &mut source_t, token: &token_t) -> c_int {
    source.tokens.push(*token);
    qtrue
}

/// reads the define's arguments into `parms` (maxparms = its len), each a token list
pub(crate) fn PC_ReadDefineParms(source: &mut source_t, define: &define_t, parms: &mut [Vec<token_t>]) -> c_int {
    let maxparms = parms.len() as c_int;
    let mut token = token_t::default();

    if PC_ReadSourceToken(source, &mut token) == 0 {
        SourceError!(source, c"define %s missing parms", define.name);
        return qfalse;
    }
    if define.numparms > maxparms {
        SourceError!(source, c"define with more than %d parameters", maxparms);
        return qfalse;
    }
    for i in 0..define.numparms.max(0) as usize {
        parms[i].clear();
    }
    //if no leading "("
    if !streq(&token.string, c"(") {
        PC_UnreadSourceToken(source, &token);
        SourceError!(source, c"define %s missing parms", define.name);
        return qfalse;
    }
    //read the define parameters
    let mut done = 0;
    let mut numparms: c_int = 0;
    let mut indent: c_int = 0;
    while done == 0 {
        if numparms >= maxparms {
            SourceError!(source, c"define %s with too many parms", define.name);
            return qfalse;
        }
        if numparms >= define.numparms {
            SourceWarning!(source, c"define %s has too many parms", define.name);
            return qfalse;
        }
        parms[numparms as usize].clear();
        let mut lastcomma = 1;
        while done == 0 {
            if PC_ReadSourceToken(source, &mut token) == 0 {
                SourceError!(source, c"define %s incomplete", define.name);
                return qfalse;
            }
            if streq(&token.string, c",") && indent <= 0 {
                if lastcomma != 0 {
                    SourceWarning!(source, c"too many comma's");
                }
                lastcomma = 1;
                break;
            }
            lastcomma = 0;
            if streq(&token.string, c"(") {
                indent += 1;
                continue;
            } else if streq(&token.string, c")") {
                indent -= 1;
                if indent <= 0 {
                    if parms[(define.numparms - 1) as usize].is_empty() {
                        SourceWarning!(source, c"too few define parms");
                    }
                    done = 1;
                    break;
                }
            }
            if numparms < define.numparms {
                parms[numparms as usize].push(token);
            }
        }
        numparms += 1;
    }
    qtrue
}

pub(crate) fn PC_StringizeTokens(tokens: &[token_t], token: &mut token_t) -> c_int {
    token.type_ = TT_STRING;
    token.whitespace_p = 0;
    token.endwhitespace_p = 0;
    token.string[0] = 0;
    strcat_bounded(&mut token.string, &chars(c"\""));
    for t in tokens {
        strcat_bounded(&mut token.string, &t.string);
    }
    strcat_bounded(&mut token.string, &chars(c"\""));
    qtrue
}

pub(crate) fn PC_MergeTokens(t1: &mut token_t, t2: &token_t) -> c_int {
    //merging of a name with a name or number
    if t1.type_ == TT_NAME && (t2.type_ == TT_NAME || t2.type_ == TT_NUMBER) {
        strcat_bounded(&mut t1.string, &t2.string);
        return qtrue;
    }
    //merging of two strings
    if t1.type_ == TT_STRING && t2.type_ == TT_STRING {
        //remove trailing double quote
        let n = strlen(&t1.string);
        if n > 0 {
            t1.string[n - 1] = 0;
        }
        //concat without leading double quote
        strcat_bounded(&mut t1.string, &t2.string[1..]);
        return qtrue;
    }
    //FIXME: merging of two number of the same sub type
    qfalse
}

pub(crate) fn PC_NameHash(name: &[c_char]) -> c_int {
    let mut hash: c_int = 0;
    let mut i: c_int = 0;
    while at(name, i as usize) != 0 {
        hash = hash.wrapping_add((at(name, i as usize) as c_int).wrapping_mul(119 + i));
        i += 1;
    }
    (hash ^ (hash >> 10) ^ (hash >> 20)) & (DEFINEHASHSIZE as c_int - 1)
}

/// puts the define at the head of its chain (last in the bucket's Vec)
pub(crate) fn PC_AddDefineToHash(define: define_t, definehash: &mut [Vec<define_t>]) {
    let hash = PC_NameHash(&chars(&define.name)) as usize;
    definehash[hash].push(define);
}

/// the newest define of that name: (bucket, index in it)
pub(crate) fn PC_FindHashedDefine(definehash: &[Vec<define_t>], name: &[c_char]) -> Option<(usize, usize)> {
    let hash = PC_NameHash(name) as usize;
    let name = cstr(name);
    definehash[hash].iter().rposition(|d| *d.name.as_c_str() == *name).map(|i| (hash, i))
}

/// if no parm found with the given name -1 is returned
pub(crate) fn PC_FindDefineParm(define: &define_t, name: &[c_char]) -> c_int {
    let name = cstr(name);
    match define.parms.iter().position(|p| cstr(&p.string) == name) {
        Some(i) => i as c_int,
        None => -1,
    }
}

// PC_FreeDefine: dropping it
/// A new empty define of that name
fn alloc_define(name: &[c_char]) -> define_t {
    define_t {
        name: cstr(name).to_owned(),
        flags: 0,
        builtin: 0,
        numparms: 0,
        parms: Vec::new(),
        tokens: Vec::new(),
    }
}

/// the expansion (the C's firsttoken..lasttoken list), None for the C's 0
pub(crate) fn PC_ExpandBuiltinDefine(source: &mut source_t, deftoken: &token_t, define: &define_t) -> Option<Vec<token_t>> {
    let mut token = *deftoken;
    match define.builtin {
        BUILTIN_LINE => {
            set_bytes(&mut token.string, deftoken.line.to_string().as_bytes());
            token.intvalue = deftoken.line as c_long as c_ulong;
            token.floatvalue = LongDouble::from_i64(deftoken.line as i64);
            token.type_ = TT_NUMBER;
            token.subtype = TT_DECIMAL | TT_INTEGER;
            Some(vec![token])
        }
        BUILTIN_FILE => {
            let name = source.scriptstack.last().map(|s| s.filename).unwrap_or([0; 1024]);
            token.string = name;
            token.type_ = TT_NAME;
            token.subtype = strlen(&token.string) as c_int;
            Some(vec![token])
        }
        BUILTIN_DATE => {
            let ct = c_ctime_now();
            let b = ct.to_bytes();
            let mut text = vec![b'"'];
            text.extend(b.iter().skip(4).take(7));
            text.extend(b.iter().skip(20).take(4));
            text.push(b'"');
            set_bytes(&mut token.string, &text);
            token.type_ = TT_NAME;
            token.subtype = strlen(&token.string) as c_int;
            Some(vec![token])
        }
        BUILTIN_TIME => {
            let ct = c_ctime_now();
            let b = ct.to_bytes();
            let mut text = vec![b'"'];
            text.extend(b.iter().skip(11).take(8));
            text.push(b'"');
            set_bytes(&mut token.string, &text);
            token.type_ = TT_NAME;
            token.subtype = strlen(&token.string) as c_int;
            Some(vec![token])
        }
        _ => Some(Vec::new()),
    }
}

/// the expansion (the C's firsttoken..lasttoken list), None for the C's 0
pub(crate) fn PC_ExpandDefine(source: &mut source_t, deftoken: &token_t, define: &define_t) -> Option<Vec<token_t>> {
    let mut parms: [Vec<token_t>; MAX_DEFINEPARMS] = [const { Vec::new() }; MAX_DEFINEPARMS];
    let mut token = token_t::default();

    //if it is a builtin define
    if define.builtin != 0 {
        return PC_ExpandBuiltinDefine(source, deftoken, define);
    }
    //if the define has parameters
    if define.numparms != 0 && PC_ReadDefineParms(source, define, &mut parms) == 0 {
        return None;
    }
    //create a list with tokens of the expanded define
    let mut list: Vec<token_t> = Vec::new();
    let mut i = 0;
    while i < define.tokens.len() {
        let dt = &define.tokens[i];
        let mut parmnum: c_int = -1;
        //if the token is a name, it could be a define parameter
        if dt.type_ == TT_NAME {
            parmnum = PC_FindDefineParm(define, &dt.string);
        }
        //if it is a define parameter
        if parmnum >= 0 {
            list.extend_from_slice(&parms[parmnum as usize]);
        } else {
            //if stringizing operator
            if dt.string[0] == ch(b'#') && dt.string[1] == 0 {
                //the stringizing operator must be followed by a define parameter
                parmnum = match define.tokens.get(i + 1) {
                    Some(next) => PC_FindDefineParm(define, &next.string),
                    None => -1,
                };
                if parmnum >= 0 {
                    //step over the stringizing operator
                    i += 1;
                    //stringize the define parameter tokens
                    if PC_StringizeTokens(&parms[parmnum as usize], &mut token) == 0 {
                        SourceError!(source, c"can't stringize tokens");
                        return None;
                    }
                    list.push(token);
                } else {
                    SourceWarning!(source, c"stringizing operator without define parameter");
                    i += 1;
                    continue;
                }
            } else {
                list.push(*dt);
            }
        }
        i += 1;
    }
    //check for the merging operator
    let mut i = 0;
    while i < list.len() {
        if let Some(next) = list.get(i + 1) {
            //if the merging operator
            if next.string[0] == ch(b'#') && next.string[1] == ch(b'#') {
                if let Some(t2) = list.get(i + 2).copied() {
                    if PC_MergeTokens(&mut list[i], &t2) == 0 {
                        SourceError!(source, c"can't merge %s with %s", list[i].string, t2.string);
                        return None;
                    }
                    list.remove(i + 1);
                    list.remove(i + 1);
                    continue;
                }
            }
        }
        i += 1;
    }
    Some(list)
}

pub(crate) fn PC_ExpandDefineIntoSource(source: &mut source_t, deftoken: &token_t, define: &define_t) -> c_int {
    match PC_ExpandDefine(source, deftoken, define) {
        Some(list) if !list.is_empty() => {
            //the first token of the expansion is read next
            source.tokens.extend(list.into_iter().rev());
            qtrue
        }
        _ => qfalse,
    }
}

/// PC_ExpandDefineIntoSource of the define at `loc` in the source's own hash
fn expand_found(source: &mut source_t, deftoken: &token_t, loc: (usize, usize)) -> c_int {
    // the expansion reads the source's tokens, never its defines
    let hash = std::mem::take(&mut source.definehash);
    let r = PC_ExpandDefineIntoSource(source, deftoken, &hash[loc.0][loc.1]);
    source.definehash = hash;
    r
}

pub(crate) fn PC_ConvertPath(path: &mut [c_char]) {
    let sep = |c: c_char| c == ch(b'\\') || c == ch(b'/');
    //remove double path seperators
    let mut i = 0;
    while at(path, i) != 0 {
        if sep(path[i]) && sep(at(path, i + 1)) {
            let n = strlen(&path[i..]);
            let end = (i + 1 + n).min(path.len());
            path.copy_within(i + 1..end, i);
        } else {
            i += 1;
        }
    }
    //set OS dependent path seperators
    for c in path.iter_mut() {
        if *c == 0 {
            break;
        }
        if sep(*c) {
            *c = PATHSEPERATOR_CHAR;
        }
    }
}

pub(crate) fn PC_Directive_include(source: &mut source_t) -> c_int {
    let mut token = token_t::default();
    let mut path = [0 as c_char; MAX_PATH];
    let script;

    if source.skip > 0 {
        return qtrue;
    }
    if PC_ReadSourceToken(source, &mut token) == 0 {
        SourceError!(source, c"#include without file name");
        return qfalse;
    }
    if token.linescrossed > 0 {
        SourceError!(source, c"#include without file name");
        return qfalse;
    }
    if token.type_ == TT_STRING {
        StripDoubleQuotes(&mut token.string);
        PC_ConvertPath(&mut token.string);
        let mut s = LoadScriptFile(&cstr(&token.string), &source.basefolder);
        if s.is_none() {
            strcpy_bounded(&mut path, &source.includepath);
            strcat_bounded(&mut path, &token.string);
            s = LoadScriptFile(&cstr(&path), &source.basefolder);
        }
        script = s;
    } else if token.type_ == TT_PUNCTUATION && token.string[0] == ch(b'<') {
        strcpy_bounded(&mut path, &source.includepath);
        while PC_ReadSourceToken(source, &mut token) != 0 {
            if token.linescrossed > 0 {
                PC_UnreadSourceToken(source, &token);
                break;
            }
            if token.type_ == TT_PUNCTUATION && token.string[0] == ch(b'>') {
                break;
            }
            strcat_bounded(&mut path, &token.string);
        }
        if token.string[0] != ch(b'>') {
            SourceWarning!(source, c"#include missing trailing >");
        }
        if strlen(&path) == 0 {
            SourceError!(source, c"#include without file name between < >");
            return qfalse;
        }
        PC_ConvertPath(&mut path);
        script = LoadScriptFile(&cstr(&path), &source.basefolder);
    } else {
        SourceError!(source, c"#include without file name");
        return qfalse;
    }
    let Some(script) = script else {
        SourceError!(source, c"file %s not found", path);
        return qfalse;
    };
    PC_PushScript(source, script);
    qtrue
}

/// reads a token from the current line, continues reading on the next
/// line only if a backslash '\' is encountered.
pub(crate) fn PC_ReadLine(source: &mut source_t, token: &mut token_t) -> c_int {
    let mut crossline = 0;
    loop {
        if PC_ReadSourceToken(source, token) == 0 {
            return qfalse;
        }
        if token.linescrossed > crossline {
            PC_UnreadSourceToken(source, token);
            return qfalse;
        }
        crossline = 1;
        if !streq(&token.string, c"\\") {
            break;
        }
    }
    qtrue
}

pub(crate) fn PC_WhiteSpaceBeforeToken(token: &token_t) -> c_int {
    (token.endwhitespace_p > token.whitespace_p) as c_int
}

pub(crate) fn PC_ClearTokenWhiteSpace(token: &mut token_t) {
    token.whitespace_p = 0;
    token.endwhitespace_p = 0;
    token.linescrossed = 0;
}

pub(crate) fn PC_Directive_undef(source: &mut source_t) -> c_int {
    let mut token = token_t::default();

    if source.skip > 0 {
        return qtrue;
    }
    if PC_ReadLine(source, &mut token) == 0 {
        SourceError!(source, c"undef without name");
        return qfalse;
    }
    if token.type_ != TT_NAME {
        PC_UnreadSourceToken(source, &token);
        SourceError!(source, c"expected name, found %s", token.string);
        return qfalse;
    }
    if let Some((hash, i)) = PC_FindHashedDefine(&source.definehash, &token.string) {
        if source.definehash[hash][i].flags & DEFINE_FIXED != 0 {
            SourceWarning!(source, c"can't undef %s", token.string);
        } else {
            source.definehash[hash].remove(i);
        }
    }
    qtrue
}

pub(crate) fn PC_Directive_define(source: &mut source_t) -> c_int {
    let mut token = token_t::default();

    if source.skip > 0 {
        return qtrue;
    }
    if PC_ReadLine(source, &mut token) == 0 {
        SourceError!(source, c"#define without name");
        return qfalse;
    }
    if token.type_ != TT_NAME {
        PC_UnreadSourceToken(source, &token);
        SourceError!(source, c"expected name after #define, found %s", token.string);
        return qfalse;
    }
    //check if the define already exists
    if let Some((hash, i)) = PC_FindHashedDefine(&source.definehash, &token.string) {
        if source.definehash[hash][i].flags & DEFINE_FIXED != 0 {
            SourceError!(source, c"can't redefine %s", token.string);
            return qfalse;
        }
        SourceWarning!(source, c"redefinition of %s", token.string);
        //unread the define name before executing the #undef directive
        PC_UnreadSourceToken(source, &token);
        if PC_Directive_undef(source) == 0 {
            return qfalse;
        }
    }
    //allocate define; it is in the source's hash from here on (also when
    //the directive fails further down, as in the C)
    let mut define = alloc_define(&token.string);
    let r = define_body(source, &mut define, &mut token);
    PC_AddDefineToHash(define, &mut source.definehash);
    r
}

/// PC_Directive_define after the define is allocated and added to the source
fn define_body(source: &mut source_t, define: &mut define_t, token: &mut token_t) -> c_int {
    //if nothing is defined, just return
    if PC_ReadLine(source, token) == 0 {
        return qtrue;
    }
    //if it is a define with parameters
    if PC_WhiteSpaceBeforeToken(token) == 0 && streq(&token.string, c"(") {
        //read the define parameters
        if PC_CheckTokenString(source, c")") == 0 {
            loop {
                if PC_ReadLine(source, token) == 0 {
                    SourceError!(source, c"expected define parameter");
                    return qfalse;
                }
                //if it isn't a name
                if token.type_ != TT_NAME {
                    SourceError!(source, c"invalid define parameter");
                    return qfalse;
                }
                if PC_FindDefineParm(define, &token.string) >= 0 {
                    SourceError!(source, c"two the same define parameters");
                    return qfalse;
                }
                //add the define parm
                let mut t = *token;
                PC_ClearTokenWhiteSpace(&mut t);
                define.parms.push(t);
                define.numparms += 1;
                //read next token
                if PC_ReadLine(source, token) == 0 {
                    SourceError!(source, c"define parameters not terminated");
                    return qfalse;
                }
                if streq(&token.string, c")") {
                    break;
                }
                //then it must be a comma
                if !streq(&token.string, c",") {
                    SourceError!(source, c"define not terminated");
                    return qfalse;
                }
            }
        }
        if PC_ReadLine(source, token) == 0 {
            return qtrue;
        }
    }
    //read the defined stuff
    loop {
        let mut t = *token;
        if t.type_ == TT_NAME && cstr(&t.string) == define.name.as_c_str() {
            SourceError!(source, c"recursive define (removed recursion)");
        } else {
            PC_ClearTokenWhiteSpace(&mut t);
            define.tokens.push(t);
        }
        if PC_ReadLine(source, token) == 0 {
            break;
        }
    }
    if let (Some(first), Some(last)) = (define.tokens.first(), define.tokens.last()) {
        //check for merge operators at the beginning or end
        if streq(&first.string, c"##") || streq(&last.string, c"##") {
            SourceError!(source, c"define with misplaced ##");
            return qfalse;
        }
    }
    qtrue
}

/// a source with nothing read yet over `script`
fn empty_source(script: script_t, name: &CStr, basefolder: &[c_char; MAX_QPATH]) -> source_t {
    let mut filename = [0 as c_char; 1024];
    // strncpy(.., MAX_PATH) into the zeroed buffer
    let n = chars(name).len().min(MAX_PATH);
    filename[..n].copy_from_slice(&chars(name)[..n]);
    source_t {
        filename,
        includepath: [0; 1024],
        basefolder: *basefolder,
        punctuations: &[],
        scriptstack: vec![script],
        tokens: Vec::new(),
        definehash: std::iter::repeat_with(Vec::new).take(DEFINEHASHSIZE).collect(),
        indentstack: Vec::new(),
        skip: 0,
        token: token_t::default(),
    }
}

pub(crate) fn PC_DefineFromString(string: &CStr) -> Option<define_t> {
    let script = LoadScriptMemory(&chars(string), c"*extern");
    //create a new source
    let mut src = empty_source(*script, c"*extern", &[0; MAX_QPATH]);
    //create a define from the source
    let res = PC_Directive_define(&mut src);
    //the define the source got (the newest of the first chain with one)
    let def = src.definehash.into_iter().find_map(|mut bucket| bucket.pop());
    //if the define was created succesfully
    if res > 0 {
        return def;
    }
    None
}

/// add a globals define that will be added to all opened sources
pub fn PC_AddGlobalDefine(string: &CStr, precomp: &mut Precomp) -> c_int {
    let Some(define) = PC_DefineFromString(string) else {
        return qfalse;
    };
    precomp.globaldefines.insert(0, define);
    qtrue
}

/// remove all globals defines
pub fn PC_RemoveAllGlobalDefines(precomp: &mut Precomp) {
    precomp.globaldefines.clear();
}

// PC_CopyDefine: define_t::clone
pub(crate) fn PC_AddGlobalDefinesToSource(source: &mut source_t, precomp: &Precomp) {
    for define in precomp.globaldefines.iter() {
        PC_AddDefineToHash(define.clone(), &mut source.definehash);
    }
}

pub(crate) fn PC_Directive_if_def(source: &mut source_t, type_: c_int) -> c_int {
    let mut token = token_t::default();

    if PC_ReadLine(source, &mut token) == 0 {
        SourceError!(source, c"#ifdef without name");
        return qfalse;
    }
    if token.type_ != TT_NAME {
        PC_UnreadSourceToken(source, &token);
        SourceError!(source, c"expected name after #ifdef, found %s", token.string);
        return qfalse;
    }
    let d = PC_FindHashedDefine(&source.definehash, &token.string);
    let skip = ((type_ == INDENT_IFDEF) == d.is_none()) as c_int;
    PC_PushIndent(source, type_, skip);
    qtrue
}

pub(crate) fn PC_Directive_ifdef(source: &mut source_t) -> c_int {
    PC_Directive_if_def(source, INDENT_IFDEF)
}

pub(crate) fn PC_Directive_ifndef(source: &mut source_t) -> c_int {
    PC_Directive_if_def(source, INDENT_IFNDEF)
}

pub(crate) fn PC_Directive_else(source: &mut source_t) -> c_int {
    let mut type_: c_int = 0;
    let mut skip: c_int = 0;

    PC_PopIndent(source, &mut type_, &mut skip);
    if type_ == 0 {
        SourceError!(source, c"misplaced #else");
        return qfalse;
    }
    if type_ == INDENT_ELSE {
        SourceError!(source, c"#else after #else");
        return qfalse;
    }
    PC_PushIndent(source, INDENT_ELSE, (skip == 0) as c_int);
    qtrue
}

pub(crate) fn PC_Directive_endif(source: &mut source_t) -> c_int {
    let mut type_: c_int = 0;
    let mut skip: c_int = 0;

    PC_PopIndent(source, &mut type_, &mut skip);
    if type_ == 0 {
        SourceError!(source, c"misplaced #endif");
        return qfalse;
    }
    qtrue
}

pub(crate) fn PC_OperatorPriority(op: c_int) -> c_int {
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

pub(crate) fn PC_EvaluateTokens(
    source: &mut source_t,
    tokens: &[token_t],
    mut intvalue: Option<&mut c_long>,
    mut floatvalue: Option<&mut f64>,
    integer: c_int,
) -> c_int {
    // the C's lists live in these heaps, linked by index
    let mut firstoperator: Option<usize> = None;
    let mut lastoperator: Option<usize> = None;
    let mut firstvalue: Option<usize> = None;
    let mut lastvalue: Option<usize> = None;
    let mut brace = 0;
    let mut parentheses: c_int = 0;
    let mut error = 0;
    let mut lastwasvalue = 0;
    let mut negativevalue = 0;
    let mut questmarkintvalue: c_int;
    let mut questmarkfloatvalue: f64;
    let mut gotquestmarkvalue;

    let mut operator_heap = [operator_t::default(); MAX_OPERATORS];
    let mut numoperators: usize = 0;
    let mut value_heap = [value_t::default(); MAX_VALUES];
    let mut numvalues: usize = 0;

    if let Some(i) = intvalue.as_deref_mut() {
        *i = 0;
    }
    if let Some(f) = floatvalue.as_deref_mut() {
        *f = 0.0;
    }
    // AllocValue: the C's macro breaks out of the enclosing switch
    macro_rules! alloc_value {
        () => {
            if numvalues >= MAX_VALUES {
                SourceError!(source, c"out of value space\n");
                error = 1;
                None
            } else {
                numvalues += 1;
                Some(numvalues - 1)
            }
        };
    }
    // links a new value at the end of the value list
    macro_rules! link_value {
        ($v:expr, $int:expr, $float:expr) => {{
            let v: usize = $v;
            value_heap[v] = value_t {
                intvalue: $int,
                floatvalue: $float,
                parentheses,
                next: None,
                prev: lastvalue,
            };
            if let Some(lv) = lastvalue {
                value_heap[lv].next = Some(v);
            } else {
                firstvalue = Some(v);
            }
            lastvalue = Some(v);
        }};
    }
    let mut ti = 0;
    while ti < tokens.len() {
        let t = &tokens[ti];
        'sw: {
            match t.type_ {
                TT_NAME => {
                    if lastwasvalue != 0 || negativevalue != 0 {
                        SourceError!(source, c"syntax error in #if/#elif");
                        error = 1;
                        break 'sw;
                    }
                    if !streq(&t.string, c"defined") {
                        SourceError!(source, c"undefined name %s in #if/#elif", t.string);
                        error = 1;
                        break 'sw;
                    }
                    ti += 1;
                    // a trailing "defined": the C reads through NULL here
                    if tokens.get(ti).is_some_and(|n| streq(&n.string, c"(")) {
                        brace = qtrue;
                        ti += 1;
                    }
                    let Some(name) = tokens.get(ti).filter(|n| n.type_ == TT_NAME) else {
                        SourceError!(source, c"defined without name in #if/#elif");
                        error = 1;
                        break 'sw;
                    };
                    let Some(v) = alloc_value!() else { break 'sw };
                    if PC_FindHashedDefine(&source.definehash, &name.string).is_some() {
                        link_value!(v, 1, 1.0);
                    } else {
                        link_value!(v, 0, 0.0);
                    }
                    if brace != 0 {
                        ti += 1;
                        if !tokens.get(ti).is_some_and(|n| streq(&n.string, c")")) {
                            SourceError!(source, c"defined without ) in #if/#elif");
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
                        SourceError!(source, c"syntax error in #if/#elif");
                        error = 1;
                        break 'sw;
                    }
                    let Some(v) = alloc_value!() else { break 'sw };
                    if negativevalue != 0 {
                        link_value!(v, (t.intvalue as c_int).wrapping_neg() as c_long, -t.floatvalue.to_f64());
                    } else {
                        link_value!(v, t.intvalue as c_long, t.floatvalue.to_f64());
                    }
                    //last token was a value
                    lastwasvalue = 1;
                    negativevalue = 0;
                }
                TT_PUNCTUATION => {
                    if negativevalue != 0 {
                        SourceError!(source, c"misplaced minus sign in #if/#elif");
                        error = 1;
                        break 'sw;
                    }
                    if t.subtype == P_PARENTHESESOPEN {
                        parentheses += 1;
                        break 'sw;
                    } else if t.subtype == P_PARENTHESESCLOSE {
                        parentheses -= 1;
                        if parentheses < 0 {
                            SourceError!(source, c"too many ) in #if/#elsif");
                            error = 1;
                        }
                        break 'sw;
                    }
                    //check for invalid operators on floating point values
                    if integer == 0 {
                        let s = t.subtype;
                        if s == P_BIN_NOT
                            || s == P_MOD
                            || s == P_RSHIFT
                            || s == P_LSHIFT
                            || s == P_BIN_AND
                            || s == P_BIN_OR
                            || s == P_BIN_XOR
                        {
                            SourceError!(source, c"illigal operator %s on floating point operands\n", t.string);
                            error = 1;
                            break 'sw;
                        }
                    }
                    match t.subtype {
                        P_LOGIC_NOT | P_BIN_NOT => {
                            if lastwasvalue != 0 {
                                SourceError!(source, c"! or ~ after value in #if/#elif");
                                error = 1;
                            }
                        }
                        P_INC | P_DEC => {
                            SourceError!(source, c"++ or -- used in #if/#elif");
                        }
                        P_SUB if lastwasvalue == 0 => {
                            negativevalue = 1;
                        }
                        P_SUB | P_MUL | P_DIV | P_MOD | P_ADD | P_LOGIC_AND | P_LOGIC_OR | P_LOGIC_GEQ
                        | P_LOGIC_LEQ | P_LOGIC_EQ | P_LOGIC_UNEQ | P_LOGIC_GREATER | P_LOGIC_LESS | P_RSHIFT
                        | P_LSHIFT | P_BIN_AND | P_BIN_OR | P_BIN_XOR | P_COLON | P_QUESTIONMARK => {
                            if lastwasvalue == 0 {
                                SourceError!(source, c"operator %s after operator in #if/#elif", t.string);
                                error = 1;
                            }
                        }
                        _ => {
                            SourceError!(source, c"invalid operator %s in #if/#elif", t.string);
                            error = 1;
                        }
                    }
                    if error == 0 && negativevalue == 0 {
                        if numoperators >= MAX_OPERATORS {
                            SourceError!(source, c"out of operator space\n");
                            error = 1;
                            break 'sw;
                        }
                        let o = numoperators;
                        numoperators += 1;
                        operator_heap[o] = operator_t {
                            operator: t.subtype,
                            priority: PC_OperatorPriority(t.subtype),
                            parentheses,
                            next: None,
                            prev: lastoperator,
                        };
                        if let Some(lo) = lastoperator {
                            operator_heap[lo].next = Some(o);
                        } else {
                            firstoperator = Some(o);
                        }
                        lastoperator = Some(o);
                        lastwasvalue = 0;
                    }
                }
                _ => {
                    SourceError!(source, c"unknown %s in #if/#elif", t.string);
                    error = 1;
                }
            }
        }
        if error != 0 {
            break;
        }
        ti += 1;
    }
    if error == 0 {
        if lastwasvalue == 0 {
            SourceError!(source, c"trailing operator in #if/#elif");
            error = 1;
        } else if parentheses != 0 {
            SourceError!(source, c"too many ( in #if/#elif");
            error = 1;
        }
    }
    gotquestmarkvalue = qfalse;
    questmarkintvalue = 0;
    questmarkfloatvalue = 0.0;
    //while there are operators
    while error == 0 {
        let Some(mut o) = firstoperator else { break };
        let mut v = firstvalue;
        while let Some(on) = operator_heap[o].next {
            //if the current operator is nested deeper in parentheses
            //than the next operator
            if operator_heap[o].parentheses > operator_heap[on].parentheses {
                break;
            }
            //if the current and next operator are nested equally deep in parentheses
            if operator_heap[o].parentheses == operator_heap[on].parentheses {
                //if the priority of the current operator is equal or higher
                //than the priority of the next operator
                if operator_heap[o].priority >= operator_heap[on].priority {
                    break;
                }
            }
            //if the arity of the operator isn't equal to 1
            if operator_heap[o].operator != P_LOGIC_NOT && operator_heap[o].operator != P_BIN_NOT {
                v = v.and_then(|i| value_heap[i].next);
            }
            //if there's no value or no next value
            if v.is_none() {
                SourceError!(source, c"mising values in #if/#elif");
                error = 1;
                break;
            }
            o = on;
        }
        if error != 0 {
            break;
        }
        let Some(v1) = v else {
            SourceError!(source, c"mising values in #if/#elif");
            error = 1;
            break;
        };
        let v2 = value_heap[v1].next;
        let op = operator_heap[o].operator;
        let unary = op == P_LOGIC_NOT || op == P_BIN_NOT;
        // a binary operator without a second value: NULL in the C
        if !unary && v2.is_none() {
            SourceError!(source, c"mising values in #if/#elif");
            error = 1;
            break;
        }
        let mut a = value_heap[v1];
        let b2 = v2.map(|i| value_heap[i]).unwrap_or_default();
        let b = |x: bool| x as c_long;
        let bf = |x: bool| x as c_int as f64;
        match op {
            P_LOGIC_NOT => {
                a.intvalue = b(a.intvalue == 0);
                a.floatvalue = bf(a.floatvalue == 0.0);
            }
            P_BIN_NOT => {
                a.intvalue = !a.intvalue;
            }
            P_MUL => {
                a.intvalue = a.intvalue.wrapping_mul(b2.intvalue);
                a.floatvalue *= b2.floatvalue;
            }
            P_DIV => {
                if b2.intvalue == 0 || b2.floatvalue == 0.0 {
                    SourceError!(source, c"divide by zero in #if/#elif\n");
                    error = 1;
                } else {
                    a.intvalue = a.intvalue.wrapping_div(b2.intvalue);
                    a.floatvalue /= b2.floatvalue;
                }
            }
            P_MOD => {
                if b2.intvalue == 0 {
                    SourceError!(source, c"divide by zero in #if/#elif\n");
                    error = 1;
                } else {
                    a.intvalue = a.intvalue.wrapping_rem(b2.intvalue);
                }
            }
            P_ADD => {
                a.intvalue = a.intvalue.wrapping_add(b2.intvalue);
                a.floatvalue += b2.floatvalue;
            }
            P_SUB => {
                a.intvalue = a.intvalue.wrapping_sub(b2.intvalue);
                a.floatvalue -= b2.floatvalue;
            }
            P_LOGIC_AND => {
                a.intvalue = b(a.intvalue != 0 && b2.intvalue != 0);
                a.floatvalue = bf(a.floatvalue != 0.0 && b2.floatvalue != 0.0);
            }
            P_LOGIC_OR => {
                a.intvalue = b(a.intvalue != 0 || b2.intvalue != 0);
                a.floatvalue = bf(a.floatvalue != 0.0 || b2.floatvalue != 0.0);
            }
            P_LOGIC_GEQ => {
                a.intvalue = b(a.intvalue >= b2.intvalue);
                a.floatvalue = bf(a.floatvalue >= b2.floatvalue);
            }
            P_LOGIC_LEQ => {
                a.intvalue = b(a.intvalue <= b2.intvalue);
                a.floatvalue = bf(a.floatvalue <= b2.floatvalue);
            }
            P_LOGIC_EQ => {
                a.intvalue = b(a.intvalue == b2.intvalue);
                a.floatvalue = bf(a.floatvalue == b2.floatvalue);
            }
            P_LOGIC_UNEQ => {
                a.intvalue = b(a.intvalue != b2.intvalue);
                a.floatvalue = bf(a.floatvalue != b2.floatvalue);
            }
            P_LOGIC_GREATER => {
                a.intvalue = b(a.intvalue > b2.intvalue);
                a.floatvalue = bf(a.floatvalue > b2.floatvalue);
            }
            P_LOGIC_LESS => {
                a.intvalue = b(a.intvalue < b2.intvalue);
                a.floatvalue = bf(a.floatvalue < b2.floatvalue);
            }
            P_RSHIFT => {
                a.intvalue = a.intvalue.wrapping_shr(b2.intvalue as u32);
            }
            P_LSHIFT => {
                a.intvalue = a.intvalue.wrapping_shl(b2.intvalue as u32);
            }
            P_BIN_AND => {
                a.intvalue &= b2.intvalue;
            }
            P_BIN_OR => {
                a.intvalue |= b2.intvalue;
            }
            P_BIN_XOR => {
                a.intvalue ^= b2.intvalue;
            }
            P_COLON => {
                if gotquestmarkvalue == 0 {
                    SourceError!(source, c": without ? in #if/#elif");
                    error = 1;
                } else {
                    if integer != 0 {
                        if questmarkintvalue == 0 {
                            a.intvalue = b2.intvalue;
                        }
                    } else if questmarkfloatvalue == 0.0 {
                        a.floatvalue = b2.floatvalue;
                    }
                    gotquestmarkvalue = qfalse;
                }
            }
            P_QUESTIONMARK => {
                if gotquestmarkvalue != 0 {
                    SourceError!(source, c"? after ? in #if/#elif");
                    error = 1;
                } else {
                    questmarkintvalue = a.intvalue as c_int;
                    questmarkfloatvalue = a.floatvalue;
                    gotquestmarkvalue = qtrue;
                }
            }
            _ => {}
        }
        value_heap[v1] = a;
        if error != 0 {
            break;
        }
        //if not an operator with arity 1
        if !unary {
            //remove the second value if not question mark operator
            let rm = if op != P_QUESTIONMARK { v2.unwrap_or(v1) } else { v1 };
            let (prev, next) = (value_heap[rm].prev, value_heap[rm].next);
            if let Some(p) = prev {
                value_heap[p].next = next;
            } else {
                firstvalue = next;
            }
            if let Some(n) = next {
                value_heap[n].prev = prev;
            } else {
                lastvalue = prev;
            }
        }
        //remove the operator
        let (prev, next) = (operator_heap[o].prev, operator_heap[o].next);
        if let Some(p) = prev {
            operator_heap[p].next = next;
        } else {
            firstoperator = next;
        }
        if let Some(n) = next {
            operator_heap[n].prev = prev;
        } else {
            lastoperator = prev;
        }
    }
    if let Some(fv) = firstvalue {
        if let Some(i) = intvalue.as_deref_mut() {
            *i = value_heap[fv].intvalue;
        }
        if let Some(f) = floatvalue.as_deref_mut() {
            *f = value_heap[fv].floatvalue;
        }
    }
    if error == 0 {
        return qtrue;
    }
    if let Some(i) = intvalue.as_deref_mut() {
        *i = 0;
    }
    if let Some(f) = floatvalue.as_deref_mut() {
        *f = 0.0;
    }
    qfalse
}

pub(crate) fn PC_Evaluate(
    source: &mut source_t,
    mut intvalue: Option<&mut c_long>,
    mut floatvalue: Option<&mut f64>,
    integer: c_int,
) -> c_int {
    let mut token = token_t::default();
    let mut defined = qfalse;

    if let Some(i) = intvalue.as_deref_mut() {
        *i = 0;
    }
    if let Some(f) = floatvalue.as_deref_mut() {
        *f = 0.0;
    }
    if PC_ReadLine(source, &mut token) == 0 {
        SourceError!(source, c"no value after #if/#elif");
        return qfalse;
    }
    let mut list: Vec<token_t> = Vec::new();
    loop {
        //if the token is a name
        if token.type_ == TT_NAME {
            if defined != 0 {
                defined = qfalse;
                list.push(token);
            } else if streq(&token.string, c"defined") {
                defined = qtrue;
                list.push(token);
            } else {
                //then it must be a define
                let Some(loc) = PC_FindHashedDefine(&source.definehash, &token.string) else {
                    SourceError!(source, c"can't evaluate %s, not defined", token.string);
                    return qfalse;
                };
                if expand_found(source, &token, loc) == 0 {
                    return qfalse;
                }
            }
        }
        //if the token is a number or a punctuation
        else if token.type_ == TT_NUMBER || token.type_ == TT_PUNCTUATION {
            list.push(token);
        } else {
            //can't evaluate the token
            SourceError!(source, c"can't evaluate %s", token.string);
            return qfalse;
        }
        if PC_ReadLine(source, &mut token) == 0 {
            break;
        }
    }
    if PC_EvaluateTokens(source, &list, intvalue, floatvalue, integer) == 0 {
        return qfalse;
    }
    qtrue
}

pub(crate) fn PC_DollarEvaluate(
    source: &mut source_t,
    mut intvalue: Option<&mut c_long>,
    mut floatvalue: Option<&mut f64>,
    integer: c_int,
) -> c_int {
    let mut defined = qfalse;
    let mut token = token_t::default();

    if let Some(i) = intvalue.as_deref_mut() {
        *i = 0;
    }
    if let Some(f) = floatvalue.as_deref_mut() {
        *f = 0.0;
    }
    if PC_ReadSourceToken(source, &mut token) == 0 {
        SourceError!(source, c"no leading ( after $evalint/$evalfloat");
        return qfalse;
    }
    if PC_ReadSourceToken(source, &mut token) == 0 {
        SourceError!(source, c"nothing to evaluate");
        return qfalse;
    }
    let mut indent = 1;
    let mut list: Vec<token_t> = Vec::new();
    loop {
        //if the token is a name
        if token.type_ == TT_NAME {
            if defined != 0 {
                defined = qfalse;
                list.push(token);
            } else if streq(&token.string, c"defined") {
                defined = qtrue;
                list.push(token);
            } else {
                //then it must be a define
                let Some(loc) = PC_FindHashedDefine(&source.definehash, &token.string) else {
                    SourceError!(source, c"can't evaluate %s, not defined", token.string);
                    return qfalse;
                };
                if expand_found(source, &token, loc) == 0 {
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
            list.push(token);
        } else {
            //can't evaluate the token
            SourceError!(source, c"can't evaluate %s", token.string);
            return qfalse;
        }
        if PC_ReadSourceToken(source, &mut token) == 0 {
            break;
        }
    }
    if PC_EvaluateTokens(source, &list, intvalue, floatvalue, integer) == 0 {
        return qfalse;
    }
    qtrue
}

pub(crate) fn PC_Directive_elif(source: &mut source_t) -> c_int {
    let mut value: c_long = 0;
    let mut type_: c_int = 0;
    let mut skip: c_int = 0;

    PC_PopIndent(source, &mut type_, &mut skip);
    if type_ == 0 || type_ == INDENT_ELSE {
        SourceError!(source, c"misplaced #elif");
        return qfalse;
    }
    if PC_Evaluate(source, Some(&mut value), None, qtrue) == 0 {
        return qfalse;
    }
    skip = (value == 0) as c_int;
    PC_PushIndent(source, INDENT_ELIF, skip);
    qtrue
}

pub(crate) fn PC_Directive_if(source: &mut source_t) -> c_int {
    let mut value: c_long = 0;

    if PC_Evaluate(source, Some(&mut value), None, qtrue) == 0 {
        return qfalse;
    }
    let skip = (value == 0) as c_int;
    PC_PushIndent(source, INDENT_IF, skip);
    qtrue
}

pub(crate) fn PC_Directive_line(source: &mut source_t) -> c_int {
    SourceError!(source, c"#line directive not supported");
    qfalse
}

pub(crate) fn PC_Directive_error(source: &mut source_t) -> c_int {
    let mut token = token_t::default();

    token.string[0] = 0;
    PC_ReadSourceToken(source, &mut token);
    SourceError!(source, c"#error directive: %s", token.string);
    qfalse
}

pub(crate) fn PC_Directive_pragma(source: &mut source_t) -> c_int {
    let mut token = token_t::default();

    SourceWarning!(source, c"#pragma directive not supported");
    while PC_ReadLine(source, &mut token) != 0 {}
    qtrue
}

pub(crate) fn UnreadSignToken(source: &mut source_t) {
    let mut token = result_token(source);
    set_bytes(&mut token.string, b"-");
    token.type_ = TT_PUNCTUATION;
    token.subtype = P_SUB;
    PC_UnreadSourceToken(source, &token);
}

/// A token at the current script position, as #eval and $evalint
/// unread their result.
fn result_token(source: &source_t) -> token_t {
    let mut token = token_t::default();
    if let Some(s) = source.scriptstack.last() {
        token.line = s.line;
        token.whitespace_p = s.script_p;
        token.endwhitespace_p = s.script_p;
    }
    token.linescrossed = 0;
    token
}

pub(crate) fn PC_Directive_eval(source: &mut source_t) -> c_int {
    let mut value: c_long = 0;

    if PC_Evaluate(source, Some(&mut value), None, qtrue) == 0 {
        return qfalse;
    }
    let mut token = result_token(source);
    set_bytes(&mut token.string, (value as c_int).wrapping_abs().to_string().as_bytes());
    token.type_ = TT_NUMBER;
    token.subtype = TT_INTEGER | TT_LONG | TT_DECIMAL;
    PC_UnreadSourceToken(source, &token);
    if value < 0 {
        UnreadSignToken(source);
    }
    qtrue
}

pub(crate) fn PC_Directive_evalfloat(source: &mut source_t) -> c_int {
    let mut value: f64 = 0.0;

    if PC_Evaluate(source, None, Some(&mut value), qfalse) == 0 {
        return qfalse;
    }
    let mut token = result_token(source);
    set_bytes(&mut token.string, format!("{:.2}", value.abs()).as_bytes());
    token.type_ = TT_NUMBER;
    token.subtype = TT_FLOAT | TT_LONG | TT_DECIMAL;
    PC_UnreadSourceToken(source, &token);
    if value < 0.0 {
        UnreadSignToken(source);
    }
    qtrue
}

type Directive = fn(&mut source_t) -> c_int;

static DIRECTIVES: [(&CStr, Directive); 14] = [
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

pub(crate) fn PC_ReadDirective(source: &mut source_t) -> c_int {
    let mut token = token_t::default();

    //read the directive name
    if PC_ReadSourceToken(source, &mut token) == 0 {
        SourceError!(source, c"found # without name");
        return qfalse;
    }
    //directive name must be on the same line
    if token.linescrossed > 0 {
        PC_UnreadSourceToken(source, &token);
        SourceError!(source, c"found # at end of line");
        return qfalse;
    }
    //if if is a name
    if token.type_ == TT_NAME {
        //find the precompiler directive
        for (name, func) in DIRECTIVES.iter() {
            if streq(&token.string, name) {
                return func(source);
            }
        }
    }
    SourceError!(source, c"unknown precompiler directive %s", token.string);
    qfalse
}

pub(crate) fn PC_DollarDirective_evalint(source: &mut source_t) -> c_int {
    let mut value: c_long = 0;

    if PC_DollarEvaluate(source, Some(&mut value), None, qtrue) == 0 {
        return qfalse;
    }
    let mut token = result_token(source);
    set_bytes(&mut token.string, (value as c_int).wrapping_abs().to_string().as_bytes());
    token.type_ = TT_NUMBER;
    token.subtype = TT_INTEGER | TT_LONG | TT_DECIMAL;
    token.intvalue = value as c_ulong;
    token.floatvalue = LongDouble::from_i64(value);
    PC_UnreadSourceToken(source, &token);
    if value < 0 {
        UnreadSignToken(source);
    }
    qtrue
}

pub(crate) fn PC_DollarDirective_evalfloat(source: &mut source_t) -> c_int {
    let mut value: f64 = 0.0;

    if PC_DollarEvaluate(source, None, Some(&mut value), qfalse) == 0 {
        return qfalse;
    }
    let mut token = result_token(source);
    set_bytes(&mut token.string, format!("{:.2}", value.abs()).as_bytes());
    token.type_ = TT_NUMBER;
    token.subtype = TT_FLOAT | TT_LONG | TT_DECIMAL;
    token.intvalue = c_dtoul(value);
    token.floatvalue = LongDouble::from_f64(value);
    PC_UnreadSourceToken(source, &token);
    if value < 0.0 {
        UnreadSignToken(source);
    }
    qtrue
}

static DOLLARDIRECTIVES: [(&CStr, Directive); 2] =
    [(c"evalint", PC_DollarDirective_evalint), (c"evalfloat", PC_DollarDirective_evalfloat)];

pub(crate) fn PC_ReadDollarDirective(source: &mut source_t) -> c_int {
    let mut token = token_t::default();

    //read the directive name
    if PC_ReadSourceToken(source, &mut token) == 0 {
        SourceError!(source, c"found $ without name");
        return qfalse;
    }
    //directive name must be on the same line
    if token.linescrossed > 0 {
        PC_UnreadSourceToken(source, &token);
        SourceError!(source, c"found $ at end of line");
        return qfalse;
    }
    //if if is a name
    if token.type_ == TT_NAME {
        //find the precompiler directive
        for (name, func) in DOLLARDIRECTIVES.iter() {
            if streq(&token.string, name) {
                return func(source);
            }
        }
    }
    PC_UnreadSourceToken(source, &token);
    SourceError!(source, c"unknown precompiler directive %s", token.string);
    qfalse
}

pub fn PC_ReadToken(source: &mut source_t, token: &mut token_t) -> c_int {
    loop {
        if PC_ReadSourceToken(source, token) == 0 {
            return qfalse;
        }
        //check for precompiler directives
        if token.type_ == TT_PUNCTUATION && token.string[0] == ch(b'#') {
            //read the precompiler directive
            if PC_ReadDirective(source) == 0 {
                return qfalse;
            }
            continue;
        }
        if token.type_ == TT_PUNCTUATION && token.string[0] == ch(b'$') {
            //read the precompiler directive
            if PC_ReadDollarDirective(source) == 0 {
                return qfalse;
            }
            continue;
        }
        // recursively concatenate strings that are behind each other still resolving defines
        if token.type_ == TT_STRING {
            let mut newtoken = token_t::default();
            if PC_ReadToken(source, &mut newtoken) != 0 {
                if newtoken.type_ == TT_STRING {
                    let n = strlen(&token.string);
                    if n > 0 {
                        token.string[n - 1] = 0;
                    }
                    if strlen(&token.string) + strlen(&newtoken.string[1..]) + 1 >= MAX_TOKEN_U {
                        SourceError!(source, c"string longer than MAX_TOKEN %d\n", MAX_TOKEN);
                        return qfalse;
                    }
                    strcat_bounded(&mut token.string, &newtoken.string[1..]);
                } else {
                    PC_UnreadToken(source, &newtoken);
                }
            }
        }
        //if skipping source because of conditional compilation
        if source.skip != 0 {
            continue;
        }
        //if the token is a name
        if token.type_ == TT_NAME {
            //check if the name is a define macro
            if let Some(loc) = PC_FindHashedDefine(&source.definehash, &token.string) {
                //expand the defined macro
                if expand_found(source, token, loc) == 0 {
                    return qfalse;
                }
                continue;
            }
        }
        //copy token for unreading
        source.token = *token;
        //found a token
        return qtrue;
    }
}

pub fn PC_ExpectTokenString(source: &mut source_t, string: &CStr) -> c_int {
    let mut token = token_t::default();

    if PC_ReadToken(source, &mut token) == 0 {
        SourceError!(source, c"couldn't find expected %s", string);
        return qfalse;
    }
    if !streq(&token.string, string) {
        SourceError!(source, c"expected %s, found %s", string, token.string);
        return qfalse;
    }
    qtrue
}

pub fn PC_ExpectTokenType(source: &mut source_t, type_: c_int, subtype: c_int, token: &mut token_t) -> c_int {
    let mut str_ = String::new();

    if PC_ReadToken(source, token) == 0 {
        SourceError!(source, c"couldn't read expected token");
        return qfalse;
    }
    if token.type_ != type_ {
        if type_ == TT_STRING {
            str_ = "string".to_string();
        }
        if type_ == TT_LITERAL {
            str_ = "literal".to_string();
        }
        if type_ == TT_NUMBER {
            str_ = "number".to_string();
        }
        if type_ == TT_NAME {
            str_ = "name".to_string();
        }
        if type_ == TT_PUNCTUATION {
            str_ = "punctuation".to_string();
        }
        SourceError!(source, c"expected a %s, found %s", str_.as_str(), token.string);
        return qfalse;
    }
    if token.type_ == TT_NUMBER {
        if (token.subtype & subtype) != subtype {
            if subtype & TT_DECIMAL != 0 {
                str_ = "decimal".to_string();
            }
            if subtype & TT_HEX != 0 {
                str_ = "hex".to_string();
            }
            if subtype & TT_OCTAL != 0 {
                str_ = "octal".to_string();
            }
            if subtype & TT_BINARY != 0 {
                str_ = "binary".to_string();
            }
            if subtype & TT_LONG != 0 {
                str_.push_str(" long");
            }
            if subtype & TT_UNSIGNED != 0 {
                str_.push_str(" unsigned");
            }
            if subtype & TT_FLOAT != 0 {
                str_.push_str(" float");
            }
            if subtype & TT_INTEGER != 0 {
                str_.push_str(" integer");
            }
            SourceError!(source, c"expected %s, found %s", str_.as_str(), token.string);
            return qfalse;
        }
    } else if token.type_ == TT_PUNCTUATION && token.subtype != subtype {
        SourceError!(source, c"found %s", token.string);
        return qfalse;
    }
    qtrue
}

pub fn PC_ExpectAnyToken(source: &mut source_t, token: &mut token_t) -> c_int {
    if PC_ReadToken(source, token) == 0 {
        SourceError!(source, c"couldn't read expected token");
        qfalse
    } else {
        qtrue
    }
}

pub fn PC_CheckTokenString(source: &mut source_t, string: &CStr) -> c_int {
    let mut tok = token_t::default();

    if PC_ReadToken(source, &mut tok) == 0 {
        return qfalse;
    }
    //if the token is available
    if streq(&tok.string, string) {
        return qtrue;
    }
    PC_UnreadSourceToken(source, &tok);
    qfalse
}

pub fn PC_UnreadLastToken(source: &mut source_t) {
    let token = source.token;
    PC_UnreadSourceToken(source, &token);
}

pub(crate) fn PC_UnreadToken(source: &mut source_t, token: &token_t) {
    PC_UnreadSourceToken(source, token);
}

/// A source over `script`, as LoadSourceFile makes it
fn new_source(script: Box<script_t>, name: &CStr, precomp: &Precomp) -> Box<source_t> {
    let mut source = Box::new(empty_source(*script, name, &precomp.basefolder));
    PC_AddGlobalDefinesToSource(&mut source, precomp);
    source
}

/// `LoadSourceFile(filename)` with the global defines and base folder of `precomp`
pub fn LoadSourceFile(filename: &CStr, precomp: &Precomp) -> Option<Box<source_t>> {
    let script = LoadScriptFile(filename, &precomp.basefolder)?;
    Some(new_source(script, filename, precomp))
}

// FreeSource: dropping the Box
pub fn PC_LoadSourceHandle(filename: &CStr, precomp: &mut Precomp) -> c_int {
    let mut i = 1;
    while i < MAX_SOURCEFILES {
        if precomp.sourceFiles[i].is_none() {
            break;
        }
        i += 1;
    }
    if i >= MAX_SOURCEFILES {
        return 0;
    }
    PC_SetBaseFolder(c"", precomp);
    let Some(source) = LoadSourceFile(filename, precomp) else {
        return 0;
    };
    precomp.sourceFiles[i] = Some(source);
    i as c_int
}

pub fn PC_FreeSourceHandle(handle: c_int, precomp: &mut Precomp) -> c_int {
    if handle < 1 || handle >= MAX_SOURCEFILES as c_int {
        return qfalse;
    }
    if precomp.sourceFiles[handle as usize].is_none() {
        return qfalse;
    }
    precomp.sourceFiles[handle as usize] = None;
    qtrue
}

pub fn PC_ReadTokenHandle(handle: c_int, pc_token: &mut pc_token_t, precomp: &mut Precomp) -> c_int {
    let mut token = token_t::default();

    if handle < 1 || handle >= MAX_SOURCEFILES as c_int {
        return 0;
    }
    let Some(source) = precomp.sourceFiles[handle as usize].as_mut() else {
        return 0;
    };
    let ret = PC_ReadToken(source, &mut token);
    strcpy_bounded(&mut pc_token.string, &token.string);
    pc_token.type_ = token.type_;
    pc_token.subtype = token.subtype;
    pc_token.intvalue = token.intvalue as c_int;
    pc_token.floatvalue = token.floatvalue.to_f32();
    if pc_token.type_ == TT_STRING {
        StripDoubleQuotes(&mut pc_token.string);
    }
    ret
}

/// the C strcpy's the name into `filename` (MAX_QPATH in the callers): cut to its len
pub fn PC_SourceFileAndLine(handle: c_int, filename: &mut [c_char], line: &mut c_int, precomp: &mut Precomp) -> c_int {
    if handle < 1 || handle >= MAX_SOURCEFILES as c_int {
        return qfalse;
    }
    let Some(source) = precomp.sourceFiles[handle as usize].as_ref() else {
        return qfalse;
    };
    strcpy_bounded(filename, &source.filename);
    *line = source.scriptstack.last().map_or(0, |s| s.line);
    qtrue
}

pub fn PC_SetBaseFolder(path: &CStr, precomp: &mut Precomp) {
    strcpy_bounded(&mut precomp.basefolder, &chars(path));
}

pub fn PC_CheckOpenSourceHandles(precomp: &Precomp) {
    for i in 1..MAX_SOURCEFILES {
        if let Some(source) = precomp.sourceFiles[i].as_ref() {
            let (filename, _) = file_and_line(source);
            bprint!(PRT_ERROR, "file %s still open in precompiler\n", filename);
        }
    }
}
