#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
//! common.c: console output and errors, the command line, events,
//! Com_Init and Com_Frame.
//!
//! The zone and hunk allocators are gone: what the C allocated from them
//! is owned by whatever used it (`Vec`, `Box`, `CString`), and the
//! `meminfo`/`zonestats` commands and the `com_hunkMegs`/`com_zoneMegs`
//! cvars with them.
//!
//! Differences from the C, all at bounds the C overruns:
//! - Com_Error formats into a MAXPRINTMSG buffer with vsnprintf (the C
//!   uses vsprintf into the same 4096 bytes).
//! - Com_ReadCDKey, Com_AppendCDKey and Com_WriteCDKey build "<dir>/q3key"
//!   with snprintf into the C's MAX_OSPATH buffer (the C uses sprintf).
//! - Com_Crash_f raises SIGSEGV instead of writing through NULL.
//! - Info_Print copies at most 511 characters of a key or value into its
//!   512-byte buffers (the C copies unbounded).
//! - Com_Filter reads zeros past the end of the filter or the name, where
//!   the C steps past a terminator after an unclosed [ set that matched or a
//!   ? at the name's end and reads stack garbage.
//! - Com_AppendCDKey stops at the end of the 34-byte key where the C's
//!   strcat could write past it.
//!
//! What differs between the client and the dedicated server (`DEDICATED` in
//! the C) is decided at run time by which client the executable installed
//! (q3host's `Client::is_dedicated`), as is `cl_cdkey`'s initial value.
//!
//! The platform, the client and the server are called through q3host's
//! traits (crate::host), not by name.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::com_err;
use q3shared::cvar::CvarCell;
use q3shared::error::{catch_result, ComError, ComResult, OrRaise};
use q3shared::global::{Entered, Global};
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::atomic::Ordering::Relaxed;
use q3shared::local::{LocalBool, LocalI32};

use q3shared::libc::{c_atof, c_ctime_now, c_raise};
use q3shared::q_shared::{
    bytes, cstr, COM_DefaultExtension, Q_stricmp, Q_stricmpn, Q_strcat, Q_strncpyz,
};
use q3shared::{c, c_ftoi};

use crate::cmd::*;
use crate::cvar::*;
use crate::files::*;
use crate::host::platform;
use crate::net_chan::{NET_GetLoopPacket, Netchan_Init, NS_CLIENT, NS_SERVER};
use crate::sys::{field_t, msg_t, netadr_t, qtime_t, sysEvent_t};
use crate::vm::VM_Init;

type FileHandle = c_int;

pub const ERR_FATAL: c_int = 0;
pub const ERR_DROP: c_int = 1;
pub const ERR_SERVERDISCONNECT: c_int = 2;
pub const ERR_DISCONNECT: c_int = 3;

pub const CVAR_ARCHIVE: c_int = 1;
pub const CVAR_SERVERINFO: c_int = 4;
pub const CVAR_SYSTEMINFO: c_int = 8;
pub const CVAR_INIT: c_int = 16;
pub const CVAR_LATCH: c_int = 32;
pub const CVAR_ROM: c_int = 64;
pub const CVAR_USER_CREATED: c_int = 128;
pub const CVAR_TEMP: c_int = 256;
pub const CVAR_CHEAT: c_int = 512;

const SE_NONE: c_int = 0;
const SE_KEY: c_int = 1;
const SE_CHAR: c_int = 2;
const SE_MOUSE: c_int = 3;
const SE_JOYSTICK_AXIS: c_int = 4;
const SE_CONSOLE: c_int = 5;
const SE_PACKET: c_int = 6;

pub const MAXPRINTMSG: usize = 4096;
const MAX_MSGLEN: usize = 16384;
const MAX_OSPATH: usize = 256;
const MAX_QPATH: usize = 64;
const MAX_TOKEN_CHARS: usize = 1024;
const MAX_EDIT_LINE: usize = 256;

/// `"Q3_VERSION CPUSTRING __DATE__"`
pub const VERSION_LINE: &CStr = match CStr::from_bytes_with_nul(
    concat!("Q3 1.32b", " ", "linux-x86_64", " ", env!("Q3_BUILD_DATE"), "\0").as_bytes(),
) {
    Ok(s) => s,
    Err(_) => panic!("VERSION_LINE"),
};

/// q3ded's initial CD key
pub const DEDICATED_CDKEY: [c_char; 34] = {
    let mut k = [0 as c_char; 34];
    let s = b"123456789";
    let mut i = 0;
    while i < s.len() {
        k[i] = s[i] as c_char;
        i += 1;
    }
    k
};

/// The CD key: 32 spaces in quake3, "123456789" in q3ded (Com_Init sets
/// that, the C's `#ifdef DEDICATED` initialiser)
const INITIAL_CDKEY: [c_char; 34] = {
    let mut k = [b' ' as c_char; 34];
    k[32] = 0;
    k[33] = 0;
    k
};

/// This engine has no client (q3ded, q3sim, a fleet's server): the cdkey is
/// the dedicated server's, and `DEDICATED` (host::is_dedicated) is true.
/// q3engine's Com_Init calls this first.
pub fn Com_SetDedicated(dedicated: bool) {
    crate::host::set_dedicated(dedicated);
    if dedicated {
        st().cl_cdkey = DEDICATED_CDKEY;
    }
}

/// Whether a dropsim'd packet is lost: com_dropsim's chance. Only the
/// event loop asks.
pub fn Com_PacketDropped() -> bool {
    com_dropsim.get().value() > 0.0
        && q3shared::q_math::Q_random(&mut st().dropsim_seed) < com_dropsim.get().value()
}

/// CL_CDKeyValidate (cl_main.c): whether `key` (with `checksum`, if there is
/// one) is a well-formed CD key. A dedicated server's null client accepts
/// every key.
pub fn CL_CDKeyValidate(key: &CStr, checksum: Option<&CStr>) -> bool {
    const CDKEY_LEN: c_int = 16;
    const CDCHKSUM_LEN: c_int = 2;
    if crate::host::is_dedicated() {
        return true;
    }
    let checksum = checksum.filter(|c| !c.to_bytes().is_empty()); // "" is none
    let key = key.to_bytes();
    if key.len() as c_int != CDKEY_LEN {
        return false;
    }

    if checksum.is_some_and(|c| c.to_bytes().len() as c_int != CDCHKSUM_LEN) {
        return false;
    }

    let mut sum: u8 = 0;
    // for loop gets rid of conditional assignment warning
    for &k in key {
        let mut ch = k;
        if ch.is_ascii_lowercase() {
            ch -= 32;
        }
        match ch {
            b'2' | b'3' | b'7' | b'A' | b'B' | b'C' | b'D' | b'G' | b'H' | b'J' | b'L' | b'P' | b'R' | b'S' | b'T'
            | b'W' => {
                sum = sum.wrapping_add(ch);
                continue;
            }
            _ => {
                return false;
            }
        }
    }

    let chs = CString::new(format!("{:02x}", sum)).unwrap_or_default();

    match checksum {
        Some(checksum) => Q_stricmp(&chs, checksum) == 0,
        None => true,
    }
}

pub static demo_protocols: [c_int; 4] = [66, 67, 68, 0];

/// Com_BeginRedirect's buffer (its text so far and its size) and flush
#[derive(Clone)]
struct Redirect {
    text: Vec<u8>,
    size: usize,
    flush: fn(&CStr),
}

/// common.c's own state.
#[derive(Clone)]
pub struct CommonState {
    /// qconsole.log, once opened
    pub logfile: FileHandle,
    /// opening qconsole.log (so its own prints don't open it again)
    pub opening_qconsole: bool,
    pub redirect: Option<Redirect>,
    /// for turning a stream of ERR_DROPs into an ERR_FATAL
    pub last_error_time: c_int,
    pub error_count: c_int,
    /// the error being handled (com_errorMessage): a recursive error prints it
    pub error_message: Option<CString>,
    /// com_consoleLines: the command line split at '+'
    pub console_lines: Vec<CString>,
    /// com_pushedEvents, oldest first
    pub pushed_events: VecDeque<sysEvent_t>,
    pub printed_warning: bool,
    pub dropsim_seed: c_int,
    pub frame_last_time: c_int,
    /// com_frameNumber
    pub frame_number: c_int,
    /// cl_cdkey
    pub cl_cdkey: [c_char; 34],
}

q3shared::global!(static COM: CommonState = CommonState {
    logfile: 0,
    opening_qconsole: false,
    redirect: None,
    last_error_time: 0,
    error_count: 0,
    error_message: None,
    console_lines: Vec::new(),
    pushed_events: VecDeque::new(),
    printed_warning: false,
    dropsim_seed: 0,
    frame_last_time: 0,
    frame_number: 0,
    cl_cdkey: INITIAL_CDKEY,
};);

/// The state, for one step that calls nothing that comes back here: a
/// temporary or a short local, never held across Com_Printf or a command.
#[inline(always)]
pub fn st() -> Entered<'static, CommonState> {
    COM.enter()
}

pub static com_speeds: CvarCell = CvarCell::new();
pub static com_developer: CvarCell = CvarCell::new();
pub static com_dedicated: CvarCell = CvarCell::new();
pub static com_timescale: CvarCell = CvarCell::new();
pub static com_fixedtime: CvarCell = CvarCell::new();
/// 0.0 to 1.0, simulated packet drops
pub static com_dropsim: CvarCell = CvarCell::new();
pub static com_maxfps: CvarCell = CvarCell::new();
pub static com_timedemo: CvarCell = CvarCell::new();
pub static com_sv_running: CvarCell = CvarCell::new();
pub static com_cl_running: CvarCell = CvarCell::new();
/// 1 = buffer log, 2 = flush after each print
pub static com_logfile: CvarCell = CvarCell::new();
pub static com_showtrace: CvarCell = CvarCell::new();
pub static com_version: CvarCell = CvarCell::new();
pub static com_blood: CvarCell = CvarCell::new();
/// for automated data building scripts
pub static com_buildScript: CvarCell = CvarCell::new();
pub static com_introPlayed: CvarCell = CvarCell::new();
pub static cl_paused: CvarCell = CvarCell::new();
pub static sv_paused: CvarCell = CvarCell::new();
pub static com_cameraMode: CvarCell = CvarCell::new();
/// `com_statehash 1`: every frame prints "statehash FRAME TIME SERVER CLIENT"
/// (the hashes of the server's and the client's state, in hex). 2: also
/// "statedelta FRAME server|client PATH = VALUE" for each field that
/// changed since the last frame (what `harness/lockstep.sh` compares); 3:
/// also a "statetrace" line for each trace the server does.
pub static com_statehash: CvarCell = CvarCell::new();

/// `com_statehash 3`: the server also prints "statetrace ..." lines, one
/// per call it makes for the game (and the bots): see [`Com_StateTrace`]
pub fn Com_StateTraceOn() -> bool {
    com_statehash.get().integer() >= 3
}

/// An argument for a "statetrace" line: its `Debug`, but an array of more than four
/// or a struct (usually a buffer the callee fills, whose old contents and
/// length are nobody's business) only as `[buf]` or `_`
pub fn Com_StateArg(a: &dyn std::fmt::Debug) -> String {
    let s = format!("{a:?}");
    if s.contains('{') {
        return "_".to_owned();
    }
    if s.starts_with('[') && s.matches(',').count() > 3 {
        return "[buf]".to_owned();
    }
    // a QVM's untouched out-parameters hold whatever its memory did: small
    // integers read as denormal floats or NaNs, which count as zero
    let tiny = |t: &str| t.parse::<f32>().is_ok_and(|f| f.is_nan() || (f != 0.0 && f.abs() < 1e-30));
    if s.split(['[', ']', ',', ' ']).any(tiny) {
        return s.split_inclusive(['[', ']', ',', ' ']).map(|t| {
            let w = t.trim_end_matches(['[', ']', ',', ' ']);
            if tiny(w) { t.replacen(w, "0.0", 1) } else { t.to_owned() }
        }).collect();
    }
    s
}

/// One "statetrace" line (the trap calls' inputs and results, to find the
/// first call at which a QVM and a native game differ)
pub fn Com_StateTrace(line: &str) {
    let l = CString::new(format!("statetrace {line}\n")).unwrap_or_default();
    platform().print(&l);
}

// com_speeds times (atomics for a `static` without `static mut`; the
// engine's thread alone uses them, as it does the rest here)
pub static time_game: LocalI32 = q3shared::local_i32!(0);
/// renderer frontend time
pub static time_frontend: LocalI32 = q3shared::local_i32!(0);
/// renderer backend time
pub static time_backend: LocalI32 = q3shared::local_i32!(0);

pub static com_frameTime: LocalI32 = q3shared::local_i32!(0);

pub static com_errorEntered: LocalBool = q3shared::local_bool!(false);
pub static com_fullyInitialized: LocalBool = q3shared::local_bool!(false);

/// `s` up to its first NUL, as a CString (a C string read from bytes)
fn cstring_of(mut v: Vec<u8>) -> CString {
    if let Some(n) = v.iter().position(|&b| b == 0) {
        v.truncate(n);
    }
    // no NUL left
    CString::new(v).unwrap_or_default()
}

//============================================================================

/// Sends what is printed to `flush` instead of the console, `buffersize`
/// bytes (less one) at a time, until Com_EndRedirect (the C's caller-owned
/// buffer is the redirect's own).
pub fn Com_BeginRedirect(buffersize: usize, flush: fn(&CStr)) {
    if buffersize == 0 {
        return;
    }
    st().redirect = Some(Redirect { text: Vec::new(), size: buffersize, flush });
}

pub fn Com_EndRedirect() {
    let pending = st().redirect.as_ref().map(|r| (r.flush, CString::new(r.text.clone()).unwrap_or_default()));
    if let Some((flush, text)) = pending {
        flush(&text);
    }
    st().redirect = None;
}

/// Com_Printf (com_printf!, q3shared's) after the formatting. Both client
/// and server can use this, and it will output to the apropriate place.
/// The crates below qcommon reach it through q3shared's Console
/// (host::ENGINE).
pub fn Com_PrintString(msg: &CStr) {
    let len = msg.to_bytes().len();
    // redirected: Q_strcat into the redirect's buffer, flushing it first
    // if the message won't fit
    let redirected = st().redirect.as_ref().map(|rd| {
        let full = len + rd.text.len() > rd.size - 1;
        full.then(|| (rd.flush, CString::new(rd.text.clone()).unwrap_or_default()))
    });
    if let Some(flush) = redirected {
        if let Some((f, text)) = flush {
            f(&text);
            if let Some(rd) = st().redirect.as_mut() {
                rd.text.clear();
            }
        }
        if let Some(rd) = st().redirect.as_mut() {
            let room = (rd.size - 1).saturating_sub(rd.text.len());
            rd.text.extend_from_slice(&msg.to_bytes()[..len.min(room)]);
        }
        return;
    }

    // echo to console if we're not a dedicated server
    if com_dedicated.try_get().is_some_and(|c| c.integer() == 0) {
        (crate::host::hooks().console_print)(msg); // only read
    }

    // echo to dedicated console and early console
    platform().print(msg);

    // logfile: printing can't fail, so a filesystem error here is raised
    if com_logfile.try_get().is_some_and(|c| c.integer() != 0) {
        // only open the qconsole.log if the filesystem is in an initialized
        // state; also, avoid recursing in the qconsole.log opening (i.e. if
        // fs_debug is on)
        let open = {
            let c = st();
            c.logfile == 0 && !c.opening_qconsole
        };
        if open && fs_initialized() {
            st().opening_qconsole = true;

            let aclock = c_ctime_now();
            let logfile = FS_FOpenFileWrite(c"qconsole.log").or_raise();
            st().logfile = logfile;
            com_printf!(c!("logfile opened on %s\n"), aclock);
            if com_logfile.get().integer() > 1 {
                // force it to not buffer so we get valid data even if we
                // are crashing
                FS_ForceFlush(logfile).or_raise();
            }

            st().opening_qconsole = false;
        }
        let logfile = st().logfile;
        if logfile != 0 && fs_initialized() {
            FS_Write(msg.to_bytes(), logfile).or_raise();
        }
    }
}

/// Com_DPrintf (com_dprintf!) after the formatting: a Com_Printf that
/// only shows up if the "developer" cvar is set
pub fn Com_DPrintString(msg: &CStr) {
    if com_developer.try_get().is_none_or(|c| c.integer() == 0) {
        return; // don't confuse non-developers with techie stuff...
    }
    Com_PrintString(msg);
}

/*
============================================================================

COMMAND LINE FUNCTIONS

+ characters seperate the commandLine string into multiple console
command lines.

All of these are valid:

quake3 +set test blah +map test
quake3 set test blah+map test
quake3 set test blah + map test

============================================================================
*/

const MAX_CONSOLE_LINES: usize = 32;

/// Break it up into multiple console lines
pub fn Com_ParseCommandLine(command_line: &CStr) {
    let b = command_line.to_bytes();
    let mut inq = false;
    let mut lines: Vec<CString> = Vec::new();
    let mut start = 0;
    for (i, &ch) in b.iter().enumerate() {
        if ch == b'"' {
            inq = !inq;
        }
        // look for a + seperating character; if commandLine came from a
        // file, we might have real line seperators
        if (ch == b'+' && !inq) || ch == b'\n' || ch == b'\r' {
            if lines.len() + 1 == MAX_CONSOLE_LINES {
                // the last line takes the rest of the command line
                break;
            }
            lines.push(cstring_of(b[start..i].to_vec()));
            start = i + 1;
        }
    }
    lines.push(cstring_of(b[start..].to_vec()));
    st().console_lines = lines;
}

/// Check for "safe" on the command line, which will skip loading of
/// q3config.cfg
pub fn Com_SafeMode() -> c_int {
    let n = st().console_lines.len();
    for i in 0..n {
        let line = st().console_lines[i].clone();
        Cmd_TokenizeString(&line);
        let arg0 = Cmd_Argv(0);
        if Q_stricmp(&arg0, c"safe") == 0 || Q_stricmp(&arg0, c"cvar_restart") == 0 {
            st().console_lines[i] = CString::default();
            return 1;
        }
    }
    0
}

/// The command line's `+NAME args...` (the first one), taken off it so that
/// it does not run as a command later: the arguments after NAME. For what
/// is decided before the filesystem starts (`+replay`, `+seek`).
pub fn Com_TakeStartupCommand(name: &CStr) -> Option<Vec<CString>> {
    let n = st().console_lines.len();
    for i in 0..n {
        let line = st().console_lines[i].clone();
        Cmd_TokenizeString(&line);
        if Q_stricmp(&Cmd_Argv(0), name) == 0 {
            st().console_lines[i] = CString::default();
            return Some((1..Cmd_Argc()).map(Cmd_Argv).collect());
        }
    }
    None
}

/// Whether a command line's line is a `set` (which runs before the
/// session starts, wherever it is)
fn is_set_line(l: &CStr) -> bool {
    let word = l.to_bytes().split(|b| b.is_ascii_whitespace()).next().unwrap_or(&[]).to_ascii_lowercase();
    matches!(word.as_slice(), b"set" | b"seta" | b"sets" | b"setu")
}

/// The startup commands that are not `set`s: what the session is told to do
pub fn Com_StartupCommands() -> Vec<CString> {
    st().console_lines.iter().filter(|l| !l.as_bytes().is_empty() && !is_set_line(l)).cloned().collect()
}

/// Replaces the startup commands that are not `set`s (a replay plays the
/// recorded session's)
pub fn Com_ReplaceStartupCommands(lines: Vec<CString>) {
    let mut c = st();
    c.console_lines.retain(|l| is_set_line(l));
    c.console_lines.extend(lines);
}

/// The command line's lines (what follows each `+`), as they were given
pub fn Com_StartupLines() -> Vec<CString> {
    st().console_lines.clone()
}

/// Searches for command line parameters that are set commands. If match is
/// not NULL, only that cvar will be looked for. That is necessary because
/// cddir and basedir need to be set before the filesystem is started, but
/// all other sets shouls be after execing the config and default.
pub fn Com_StartupVariable(match_: Option<&CStr>) -> ComResult<()> {
    let n = st().console_lines.len();
    for i in 0..n {
        let line = st().console_lines[i].clone();
        Cmd_TokenizeString(&line);
        if Cmd_Argv(0).as_c_str() != c"set" {
            continue;
        }

        let s = Cmd_Argv(1);
        if match_.is_none_or(|m| s.as_c_str() == m) {
            Cvar_Set(&s, &Cmd_Argv(2))?;
            // Cvar_Get of an existing cvar ors the flags in
            Cvar_Get(&s, c"", CVAR_USER_CREATED)?;
        }
    }
    Ok(())
}

/// Adds command line parameters as script statements. Commands are
/// seperated by + signs. Returns qtrue if any late commands were added,
/// which will keep the demoloop from immediately starting
pub fn Com_AddStartupCommands() -> c_int {
    let mut added = 0;
    // quote every token, so args with semicolons can work
    let lines = st().console_lines.clone();
    for line in &lines {
        if line.as_bytes().is_empty() {
            continue;
        }

        // set commands won't override menu startup
        if Q_stricmpn(line, c"set", 3) != 0 {
            added = 1;
        }
        Cbuf_AddText(line);
        Cbuf_AddText(c"\n");
    }
    added
}

//============================================================================

pub fn Info_Print(s: &CStr) {
    let b = s.to_bytes();
    let mut i = 0;
    if b.first() == Some(&b'\\') {
        i = 1;
    }
    while i < b.len() {
        // the C copies into key and value unbounded; an info string is
        // shorter than either
        let start = i;
        while i < b.len() && b[i] != b'\\' && i - start < 511 {
            i += 1;
        }

        let mut key = b[start..i].to_vec();
        if key.len() < 20 {
            key.resize(20, b' ');
        }
        let key = cstring_of(key);
        com_printf!(c!("%s"), key);

        if i >= b.len() {
            com_printf!(c!("MISSING VALUE\n"));
            return;
        }

        i += 1;
        let start = i;
        while i < b.len() && b[i] != b'\\' && i - start < 511 {
            i += 1;
        }
        let value = cstring_of(b[start..i].to_vec());

        if i < b.len() {
            i += 1;
        }
        com_printf!(c!("%s\n"), value);
    }
}

/// A character of a string being matched: the terminator past its end
#[inline]
fn at(s: &[u8], i: usize) -> c_char {
    s.get(i).map_or(0, |&b| b as c_char)
}

/// toupper, in the C locale
#[inline]
fn up(c: c_char) -> c_int {
    (c as u8).to_ascii_uppercase() as c_char as c_int
}

/// Where `str2` starts in `str1`, if it does
fn string_contains(str1: &[u8], str2: &[u8], casesensitive: bool) -> Option<usize> {
    let len = str1.len() as c_int - str2.len() as c_int;
    let mut i = 0;
    while i <= len {
        let s1 = &str1[i as usize..];
        let mut j = 0usize;
        while at(str2, j) != 0 {
            if casesensitive {
                if at(s1, j) != at(str2, j) {
                    break;
                }
            } else if up(at(s1, j)) != up(at(str2, j)) {
                break;
            }
            j += 1;
        }
        if at(str2, j) == 0 {
            return Some(i as usize);
        }
        i += 1;
    }
    None
}


fn filter_match(filter: &[u8], name: &[u8], casesensitive: bool) -> bool {
    let mut fi = 0usize;
    let mut ni = 0usize;
    let f = |i: usize| at(filter, i);
    let n = |i: usize| at(name, i);

    while f(fi) != 0 {
        if f(fi) == b'*' as c_char {
            fi += 1;
            // the C copies unbounded; a filter is a token
            let mut buf: Vec<u8> = Vec::new();
            while f(fi) != 0 && buf.len() < MAX_TOKEN_CHARS - 1 {
                if f(fi) == b'*' as c_char || f(fi) == b'?' as c_char {
                    break;
                }
                buf.push(f(fi) as u8);
                fi += 1;
            }
            if !buf.is_empty() {
                let rest = name.get(ni..).unwrap_or(&[]);
                match string_contains(rest, &buf, casesensitive) {
                    None => return false,
                    Some(k) => ni += k + buf.len(),
                }
            }
        } else if f(fi) == b'?' as c_char {
            fi += 1;
            ni += 1;
        } else if f(fi) == b'[' as c_char && f(fi + 1) == b'[' as c_char {
            fi += 1;
        } else if f(fi) == b'[' as c_char {
            fi += 1;
            let mut found = false;
            while f(fi) != 0 && !found {
                if f(fi) == b']' as c_char && f(fi + 1) != b']' as c_char {
                    break;
                }
                if f(fi + 1) == b'-' as c_char
                    && f(fi + 2) != 0
                    && (f(fi + 2) != b']' as c_char || f(fi + 3) == b']' as c_char)
                {
                    if casesensitive {
                        if n(ni) >= f(fi) && n(ni) <= f(fi + 2) {
                            found = true;
                        }
                    } else if up(n(ni)) >= up(f(fi)) && up(n(ni)) <= up(f(fi + 2)) {
                        found = true;
                    }
                    fi += 3;
                } else {
                    if casesensitive {
                        if f(fi) == n(ni) {
                            found = true;
                        }
                    } else if up(f(fi)) == up(n(ni)) {
                        found = true;
                    }
                    fi += 1;
                }
            }
            if !found {
                return false;
            }
            while f(fi) != 0 {
                if f(fi) == b']' as c_char && f(fi + 1) != b']' as c_char {
                    break;
                }
                fi += 1;
            }
            fi += 1;
            ni += 1;
        } else {
            if casesensitive {
                if f(fi) != n(ni) {
                    return false;
                }
            } else if up(f(fi)) != up(n(ni)) {
                return false;
            }
            fi += 1;
            ni += 1;
        }
    }
    true
}

/// Whether `name` matches `filter` (`*`, `?`, `[a-z]` sets)
pub fn Com_Filter(filter: &CStr, name: &CStr, casesensitive: c_int) -> c_int {
    filter_match(filter.to_bytes(), name.to_bytes(), casesensitive != 0) as c_int
}

pub fn Com_FilterPath(filter: &CStr, name: &CStr, casesensitive: c_int) -> c_int {
    let conv = |s: &CStr| -> Vec<u8> {
        s.to_bytes()
            .iter()
            .take(MAX_QPATH - 1)
            .map(|&c| if c == b'\\' || c == b':' { b'/' } else { c })
            .collect()
    };
    filter_match(&conv(filter), &conv(name), casesensitive != 0) as c_int
}

pub fn Com_HashKey(string: &[c_char], maxlen: c_int) -> c_int {
    let mut hash: c_int = 0;
    let mut i: c_int = 0;
    while i < maxlen && at_c(string, i as usize) != 0 {
        hash = hash.wrapping_add((at_c(string, i as usize) as c_int).wrapping_mul(119 + i));
        i += 1;
    }
    hash ^ (hash >> 10) ^ (hash >> 20)
}

#[inline]
fn at_c(s: &[c_char], i: usize) -> c_char {
    s.get(i).copied().unwrap_or(0)
}

/// time(NULL), and the local time (zero if there is none), through the
/// journal
pub fn Com_RealTime() -> (c_int, qtime_t) {
    platform().real_time()
}

/*
===================================================================

EVENTS
===================================================================
*/

const MAX_PUSHED_EVENTS: usize = 1024;
pub fn Com_GetRealEvent() -> sysEvent_t {
    platform().get_event()
}

pub fn Com_InitPushEvent() {
    // the C clears its buffer and counters
    st().pushed_events.clear();
}

pub fn Com_PushEvent(event: sysEvent_t) {
    let full = st().pushed_events.len() >= MAX_PUSHED_EVENTS;
    if full {
        // don't print the warning constantly, or it can give time for
        // more...
        let warn = {
            let mut c = st();
            let w = !c.printed_warning;
            c.printed_warning = true;
            w
        };
        if warn {
            com_printf!(c!("WARNING: Com_PushEvent overflow\n"));
        }

        // the oldest event goes
        st().pushed_events.pop_front();
    } else {
        st().printed_warning = false;
    }

    st().pushed_events.push_back(event);
}

pub fn Com_GetEvent() -> sysEvent_t {
    let pushed = st().pushed_events.pop_front();
    match pushed {
        Some(ev) => ev,
        None => Com_GetRealEvent(),
    }
}

/// Can be used for profiling
pub fn Com_Milliseconds() -> c_int {
    // get events and push them until we get a null event with the current
    // time
    loop {
        let ev = Com_GetRealEvent();
        if ev.evType as c_int != SE_NONE {
            Com_PushEvent(ev);
        } else {
            return ev.evTime;
        }
    }
}

//============================================================================

/// Just throw a fatal error to test error shutdown procedures
pub fn Com_Error_f() -> ComResult<()> {
    if Cmd_Argc() > 1 {
        com_err!(ERR_DROP, c!("Testing drop error"))
    } else {
        com_err!(ERR_FATAL, c!("Testing fatal error"))
    }
}

/// Just freeze in place for a given number of seconds to test error
/// recovery
pub fn Com_Freeze_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf!(c!("freeze <seconds>\n"));
        return Ok(());
    }
    let s = c_atof(&Cmd_Argv(1)) as f32;

    let start = Com_Milliseconds();

    loop {
        let now = Com_Milliseconds();
        if (now - start) as f64 * 0.001 > s as f64 {
            break;
        }
    }
    Ok(())
}

/// A way to force a bus error for development reasons (the C writes
/// through NULL)
pub fn Com_Crash_f() -> ComResult<()> {
    c_raise(11); // SIGSEGV;
    Ok(())
}

/// "<dir>/q3key" (sprintf in the C)
pub fn q3key_path(filename: &CStr) -> CString {
    let mut fbuffer = [0 as c_char; MAX_OSPATH];
    com_sprintf!(&mut fbuffer, c"%s/q3key", filename);
    cstr(&fbuffer).to_owned()
}

/// The key file's 16 bytes, if there is one: a C string of them
fn read_q3key(filename: &CStr) -> ComResult<Option<CString>> {
    let Some(f) = fs_sv_open_read(&q3key_path(filename))? else {
        return Ok(None);
    };
    let mut buffer = [0u8; 16];
    FS_Read(&mut buffer, f)?;
    FS_FCloseFile(f)?;
    Ok(Some(cstring_of(buffer.to_vec())))
}

/// Q_strncpyz(&cl_cdkey[at], s, 17)
fn cdkey_set(at: usize, s: &CStr) {
    Q_strncpyz(&mut st().cl_cdkey[at..at + 17], s);
}

const BLANK_KEY: &CStr = c"                ";

pub fn Com_ReadCDKey(filename: &CStr) -> ComResult<()> {
    let Some(buffer) = read_q3key(filename)? else {
        cdkey_set(0, BLANK_KEY);
        return Ok(());
    };

    if CL_CDKeyValidate(&buffer, None) {
        cdkey_set(0, &buffer);
    } else {
        cdkey_set(0, BLANK_KEY);
    }
    Ok(())
}

pub fn Com_AppendCDKey(filename: &CStr) -> ComResult<()> {
    let Some(buffer) = read_q3key(filename)? else {
        cdkey_set(16, BLANK_KEY);
        return Ok(());
    };

    if CL_CDKeyValidate(&buffer, None) {
        // strcat( &cl_cdkey[16], buffer ), stopped at the key's end
        let mut c = st();
        let key = &mut c.cl_cdkey;
        let mut o = 16 + bytes(&key[16..]).iter().position(|&b| b == 0).unwrap_or(key.len() - 16);
        for &b in buffer.to_bytes() {
            if o >= key.len() - 1 {
                break;
            }
            key[o] = b as c_char;
            o += 1;
        }
        key[o] = 0;
    } else {
        cdkey_set(16, BLANK_KEY);
    }
    Ok(())
}

/// The key, all 34 bytes of it: the first 16 characters, then (for a game
/// with its own key) the next 16, then NULs
pub fn cl_cdkey() -> [c_char; 34] {
    st().cl_cdkey
}

/// Edits the key in place
pub fn cl_cdkey_edit<R>(f: impl FnOnce(&mut [c_char; 34]) -> R) -> R {
    f(&mut st().cl_cdkey)
}

//==================================================================

/// What a frame produced that a test can compare: the state hashes of
/// server and client (0 when there is none), set each frame while
/// `com_statehash` is on
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outputs {
    pub frame: c_int,
    pub time: c_int,
    pub server_hash: u64,
    pub client_hash: u64,
}

q3shared::global! {
    static OUTPUTS: Outputs = Outputs { frame: 0, time: 0, server_hash: 0, client_hash: 0 };
}

/// The last frame's [`Outputs`] (the engine runs on one thread)
pub fn Com_Outputs() -> Outputs {
    OUTPUTS.with(|o| *o)
}

/// Com_Frame's: this frame's [`Outputs`]
pub fn Com_SetOutputs(out: Outputs) {
    OUTPUTS.with(|o| *o = out);
}

/// com_showtrace: reports the collision map's trace counts of the frame
/// and clears them
pub fn Com_ShowTrace() {
    if com_showtrace.get().integer() != 0 {
        let counts = {
            let c = crate::cm::load::cms();
            (c.c_traces, c.c_brush_traces, c.c_patch_traces, c.c_pointcontents)
        };
        com_printf!(c!("%4i traces  (%ib %ip) %4i points\n"), counts.0, counts.1, counts.2, counts.3);
        let mut c = crate::cm::load::cms();
        c.c_traces = 0;
        c.c_brush_traces = 0;
        c.c_patch_traces = 0;
        c.c_pointcontents = 0;
    }

}

/// com_frameNumber: the frames run since Com_Init
pub fn Com_FrameNumber() -> c_int {
    st().frame_number
}

pub fn Com_Shutdown() -> ComResult<()> {
    crate::journal::Com_ShutdownJournaling();
    let logfile = st().logfile;
    if logfile != 0 {
        FS_FCloseFile(logfile)?;
        st().logfile = 0;
    }
    Ok(())
}

// the filesystem's answers in the shapes common.c uses them

pub fn fs_initialized() -> bool {
    FS_Initialized()
}

/// FS_SV_FOpenFileRead: the handle, or None if there is no such file
fn fs_sv_open_read(path: &CStr) -> ComResult<Option<FileHandle>> {
    let (_, f) = FS_SV_FOpenFileRead(path)?;
    Ok((f != 0).then_some(f))
}

/*
===========================================
command line completion
===========================================
*/

pub fn Field_Clear(edit: &mut field_t) {
    edit.buffer[..MAX_EDIT_LINE].fill(0);
    edit.cursor = 0;
    edit.scroll = 0;
}

/// Field_CompleteCommand's matches so far: how many, and the longest start
/// they share (the C's shortestMatch, cut to the common part as s goes by)
struct Matches {
    completion: CString,
    shortest: [c_char; MAX_TOKEN_CHARS],
    count: c_int,
}

fn find_matches(m: &mut Matches, s: &CStr) {
    if Q_stricmpn(s, &m.completion, m.completion.as_bytes().len() as c_int) != 0 {
        return;
    }
    m.count += 1;
    if m.count == 1 {
        Q_strncpyz(&mut m.shortest, s);
        return;
    }

    // cut shortestMatch to the amount common with s
    for (i, &sc) in s.to_bytes().iter().enumerate() {
        if let Some(shortest) = m.shortest.get_mut(i) {
            if (*shortest as u8).to_ascii_lowercase() != sc.to_ascii_lowercase() {
                *shortest = 0;
            }
        }
    }
}

fn print_matches(shortest: &CStr, s: &CStr) {
    if Q_stricmpn(s, shortest, shortest.to_bytes().len() as c_int) == 0 {
        com_printf!(c!("    %s\n"), s);
    }
}

fn key_concat_args(buf: &mut [c_char]) {
    for i in 1..Cmd_Argc() {
        Q_strcat(buf, c" ");
        let arg = Cmd_Argv(i);
        let quote = arg.as_bytes().contains(&b' ');
        if quote {
            Q_strcat(buf, c"\"");
        }
        Q_strcat(buf, &arg);
        if quote {
            Q_strcat(buf, c"\"");
        }
    }
}

fn concat_remaining(buf: &mut [c_char], src: &CStr, start: &CStr) {
    let hay = src.to_bytes();
    let needle = start.to_bytes();
    // strstr
    let found = if needle.is_empty() { Some(0) } else { hay.windows(needle.len()).position(|w| w == needle) };
    let Some(at) = found else {
        key_concat_args(buf);
        return;
    };

    let rest = cstring_of(hay[at + needle.len()..].to_vec());
    Q_strcat(buf, &rest);
}

/// perform Tab expansion
pub fn Field_CompleteCommand(field: &mut field_t) {
    // only look at the first token for completion purposes
    let temp = *field;
    Cmd_TokenizeString(&cstr(&field.buffer));

    let arg0 = Cmd_Argv(0);
    let mut completion_string = arg0.as_bytes();
    if completion_string.first().is_some_and(|&c| c == b'\\' || c == b'/') {
        completion_string = &completion_string[1..];
    }
    let completion_string = cstring_of(completion_string.to_vec());

    if completion_string.as_bytes().is_empty() {
        return;
    }

    let mut m = Matches { completion: completion_string.clone(), shortest: [0; MAX_TOKEN_CHARS], count: 0 };
    Cmd_CommandCompletion(&mut |s| find_matches(&mut m, s));
    Cvar_CommandCompletion(&mut |s| find_matches(&mut m, s));

    if m.count == 0 {
        return; // no matches
    }
    let shortest = cstr(&m.shortest);
    let buf = &mut field.buffer;

    if m.count == 1 {
        com_sprintf!(buf, c"\\%s", shortest);
        if Cmd_Argc() == 1 {
            Q_strcat(buf, c" ");
        } else {
            concat_remaining(buf, &cstr(&temp.buffer), &completion_string);
        }
        field.cursor = cstr(buf).to_bytes().len() as c_int;
        return;
    }

    // multiple matches, complete to shortest
    com_sprintf!(buf, c"\\%s", shortest);
    field.cursor = cstr(buf).to_bytes().len() as c_int;
    concat_remaining(buf, &cstr(&temp.buffer), &completion_string);

    com_printf!(c!("]%s\n"), cstr(buf));

    // run through again, printing matches
    Cmd_CommandCompletion(&mut |s| print_matches(&shortest, s));
    Cvar_CommandCompletion(&mut |s| print_matches(&shortest, s));
}
