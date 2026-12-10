#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, clippy::missing_safety_doc)]
//! common.c: console output and errors, the command line, the zone and
//! hunk allocators, events, Com_Init and Com_Frame.
//!
//! Ported line for line. Differences from the C, all at bounds the C
//! overruns:
//! - Com_Error formats into com_errorMessage with vsnprintf (the C uses
//!   vsprintf into the same 4096 bytes).
//! - Com_ReadCDKey, Com_AppendCDKey and Com_WriteCDKey build "<dir>/q3key"
//!   with snprintf into the C's MAX_OSPATH buffer (the C uses sprintf).
//! - Com_Crash_f raises SIGSEGV instead of writing through NULL.
//! - Info_Print copies at most 511 characters of a key or value into its
//!   512-byte buffers (the C copies unbounded).
//! - Com_FilterPath's copies of the filter and name are zero-filled. The C
//!   leaves them uninitialised, and Com_Filter steps past a terminator after
//!   an unclosed [ set that matched or a ? at the name's end, so the C then
//!   reads stack garbage; the port reads zeros.
//!
//! What differs between the client and the dedicated server (`DEDICATED` in
//! the C) is decided at run time by which client the executable installed
//! (q3host's `Client::is_dedicated`), as is `cl_cdkey`'s initial value.
//!
//! The platform, the client and the server are called through q3host's
//! traits (crate::host), not by name.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::cvar::{CvarCell, CvarRef};
use std::ffi::{c_char, c_int, c_long, c_void};
use std::collections::VecDeque;
use std::ptr::{addr_of, addr_of_mut, null, null_mut};

use q3shared::global::Global;

use q3shared::libc::*;
use q3shared::q_shared::{
    Q_stricmp, Q_stricmpn, Q_strcat, Q_strncpyz, COM_DefaultExtension,
};
use q3shared::{c, c_ftoi};

use crate::abortframe::{call_with_abortframe, longjmp_abortframe, JmpBuf};
use crate::cmd::*;
use crate::cvar::*;
use crate::files::*;
use crate::host::{self, client, platform, server};
use crate::msg::MSG_Init;
use crate::sys::{field_t, h_dontcare, h_high, h_low, ha_pref, msg_t, netadr_t, qtime_t, sysEvent_t};
use crate::msg::{MSG_ReportChangeVectors_f};
use crate::net_chan::{NET_GetLoopPacket, Netchan_Init, NS_CLIENT, NS_SERVER};
use crate::vm::{VM_Clear, VM_Init};

type FileHandle = c_int;

pub const ERR_FATAL: c_int = 0;
pub const ERR_DROP: c_int = 1;
pub const ERR_SERVERDISCONNECT: c_int = 2;
pub const ERR_DISCONNECT: c_int = 3;

const CVAR_ARCHIVE: c_int = 1;
const CVAR_SERVERINFO: c_int = 4;
const CVAR_SYSTEMINFO: c_int = 8;
const CVAR_INIT: c_int = 16;
const CVAR_LATCH: c_int = 32;
const CVAR_ROM: c_int = 64;
const CVAR_USER_CREATED: c_int = 128;
const CVAR_TEMP: c_int = 256;
const CVAR_CHEAT: c_int = 512;

pub const TAG_FREE: c_int = 0;
pub const TAG_GENERAL: c_int = 1;
pub const TAG_BOTLIB: c_int = 2;
pub const TAG_RENDERER: c_int = 3;
pub const TAG_SMALL: c_int = 4;
pub const TAG_STATIC: c_int = 5;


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

const Q3_VERSION: &str = "Q3 1.32b";
const CPUSTRING: &str = "linux-x86_64";
/// `"Q3_VERSION CPUSTRING __DATE__"`, NUL-terminated
const VERSION_LINE: &str =
    concat!("Q3 1.32b", " ", "linux-x86_64", " ", env!("Q3_BUILD_DATE"), "\0");

const MIN_DEDICATED_COMHUNKMEGS: c_int = 1;
const MIN_COMHUNKMEGS: c_int = 56;
/// 128, not the C's 56: on 64-bit every module's pointers make it use more
/// hunk (ui 3.42 vs 3.07 MB, cgame 10.75 vs 10.15 MB), and Team Arena's
/// mpteam5 then fails Hunk_Alloc at 56 where 1.32c loads it. ioq3 uses 128
/// for the same reason. The minimum stays 56; an archived com_hunkMegs wins.
const DEF_COMHUNKMEGS: *const c_char = c!("128");
const DEF_COMZONEMEGS: *const c_char = c!("16");

/// The CD key: 32 spaces in quake3, "123456789" in q3ded (Com_Init sets
/// that, the C's `#ifdef DEDICATED` initialiser). `#[no_mangle]`: the
/// client's C oracle (q3ref-client) reads and writes it by name.
#[no_mangle]
pub static mut cl_cdkey: [c_char; 34] = {
    let mut k = [b' ' as c_char; 34];
    k[32] = 0;
    k[33] = 0;
    k
};

/// q3ded's initial CD key
const DEDICATED_CDKEY: [c_char; 34] = {
    let mut k = [0 as c_char; 34];
    let s = b"123456789";
    let mut i = 0;
    while i < s.len() {
        k[i] = s[i] as c_char;
        i += 1;
    }
    k
};

extern "C" {
    // libc
    fn time(t: *mut c_long) -> c_long;
    fn localtime(t: *const c_long) -> *mut Tm;
    fn asctime(tm: *const Tm) -> *mut c_char;
    fn raise(sig: c_int) -> c_int;
}

/// glibc's struct tm
#[repr(C)]
struct Tm {
    tm_sec: c_int,
    tm_min: c_int,
    tm_hour: c_int,
    tm_mday: c_int,
    tm_mon: c_int,
    tm_year: c_int,
    tm_wday: c_int,
    tm_yday: c_int,
    tm_isdst: c_int,
    tm_gmtoff: c_long,
    tm_zone: *const c_char,
}

#[inline]
fn dedicated_build() -> bool {
    host::is_dedicated()
}

#[no_mangle]
pub static mut demo_protocols: [c_int; 4] = [66, 67, 68, 0];

/// an ERR_DROP occured, exit the entire frame
static mut abortframe: JmpBuf = JmpBuf::new();

/// common.c's own state. The zone and the hunk keep theirs in their
/// statics: they are the allocator.
struct CommonState {
    /// qconsole.log, once opened
    logfile: FileHandle,
    /// opening qconsole.log (so its own prints don't open it again)
    opening_qconsole: bool,
    /// Com_BeginRedirect's buffer (the caller's), its size and flush
    rd_buffer: *mut c_char,
    rd_buffersize: c_int,
    rd_flush: Option<unsafe extern "C" fn(*mut c_char)>,
    /// for turning a stream of ERR_DROPs into an ERR_FATAL
    last_error_time: c_int,
    error_count: c_int,
    /// com_consoleLines: the command line split at '+', pointers into it
    console_lines: Vec<*mut c_char>,
    /// com_pushedEvents, oldest first
    pushed_events: VecDeque<sysEvent_t>,
    printed_warning: bool,
    dropsim_seed: c_int,
    frame_last_time: c_int,
    /// com_frameNumber
    frame_number: c_int,
    /// Field_CompleteCommand's: the start of the word being completed (in
    /// cmd's argv), the longest common start of the matches, their count
    /// and the field
    completion_string: *const c_char,
    shortest_match: [c_char; MAX_TOKEN_CHARS],
    match_count: c_int,
    completion_field: *mut field_t,
}

static COM: Global<CommonState> = Global::new(CommonState {
    logfile: 0,
    opening_qconsole: false,
    rd_buffer: null_mut(),
    rd_buffersize: 0,
    rd_flush: None,
    last_error_time: 0,
    error_count: 0,
    console_lines: Vec::new(),
    pushed_events: VecDeque::new(),
    printed_warning: false,
    dropsim_seed: 0,
    frame_last_time: 0,
    frame_number: 0,
    completion_string: null(),
    shortest_match: [0; MAX_TOKEN_CHARS],
    match_count: 0,
    completion_field: null_mut(),
});

/// The state, for one step that calls nothing that comes back here.
#[inline(always)]
fn st() -> &'static mut CommonState {
    // SAFETY: each use is a short borrow that ends before anything that
    // can come back into common.c (Com_Printf from anywhere, the commands)
    unsafe { COM.get() }
}

#[no_mangle]
pub static com_viewlog: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_speeds: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_developer: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_dedicated: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_timescale: CvarCell = CvarCell::new();
pub static com_fixedtime: CvarCell = CvarCell::new();
/// 0.0 to 1.0, simulated packet drops
#[no_mangle]
pub static com_dropsim: CvarCell = CvarCell::new();
pub static com_maxfps: CvarCell = CvarCell::new();
pub static com_timedemo: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_sv_running: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_cl_running: CvarCell = CvarCell::new();
/// 1 = buffer log, 2 = flush after each print
pub static com_logfile: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_showtrace: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_version: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_blood: CvarCell = CvarCell::new();
/// for automated data building scripts
#[no_mangle]
pub static com_buildScript: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_introPlayed: CvarCell = CvarCell::new();
#[no_mangle]
pub static cl_paused: CvarCell = CvarCell::new();
#[no_mangle]
pub static sv_paused: CvarCell = CvarCell::new();
#[no_mangle]
pub static com_cameraMode: CvarCell = CvarCell::new();

// com_speeds times
#[no_mangle]
pub static mut time_game: c_int = 0;
/// renderer frontend time
#[no_mangle]
pub static mut time_frontend: c_int = 0;
/// renderer backend time
#[no_mangle]
pub static mut time_backend: c_int = 0;

#[no_mangle]
pub static mut com_frameTime: c_int = 0;
#[no_mangle]
pub static mut com_frameMsec: c_int = 0;

#[no_mangle]
pub static mut com_errorEntered: c_int = 0;
#[no_mangle]
pub static mut com_fullyInitialized: c_int = 0;

#[no_mangle]
pub static mut com_errorMessage: [c_char; MAXPRINTMSG] = [0; MAXPRINTMSG];

//============================================================================


#[no_mangle]
pub unsafe extern "C" fn Com_BeginRedirect(
    buffer: *mut c_char,
    buffersize: c_int,
    flush: Option<unsafe extern "C" fn(*mut c_char)>,
) {
    if buffer.is_null() || buffersize == 0 || flush.is_none() {
        return;
    }
    let c = st();
    c.rd_buffer = buffer;
    c.rd_buffersize = buffersize;
    c.rd_flush = flush;

    *buffer = 0;
}

#[no_mangle]
pub unsafe extern "C" fn Com_EndRedirect() {
    let c = st();
    if let Some(f) = c.rd_flush {
        f(c.rd_buffer);
    }
    let c = st();
    c.rd_buffer = null_mut();
    c.rd_buffersize = 0;
    c.rd_flush = None;
}

/// Com_Printf (com_printf!, q3shared's) after the formatting. Both client
/// and server can use this, and it will output to the apropriate place.
/// C-ABI for the crates below qcommon (q3shared, the platform layer, the
/// renderer), which link to it by name.
#[no_mangle]
pub unsafe extern "C" fn Com_PrintString(msg: *const c_char) {
    let c = st();
    let (rd_buffer, rd_buffersize, rd_flush) = (c.rd_buffer, c.rd_buffersize, c.rd_flush);
    if !rd_buffer.is_null() {
        if (strlen(msg) + strlen(rd_buffer)) > (rd_buffersize - 1) as usize {
            if let Some(f) = rd_flush {
                f(rd_buffer);
            }
            *rd_buffer = 0;
        }
        Q_strcat(rd_buffer, rd_buffersize, msg);
        return;
    }

    // echo to console if we're not a dedicated server
    if com_dedicated.try_get().is_some_and(|c| c.integer() == 0) {
        client().console_print(msg as *mut c_char); // only read
    }

    // echo to dedicated console and early console
    platform().print(msg);

    // logfile
    if com_logfile.try_get().is_some_and(|c| c.integer() != 0) {
        // only open the qconsole.log if the filesystem is in an initialized
        // state; also, avoid recursing in the qconsole.log opening (i.e. if
        // fs_debug is on)
        if st().logfile == 0 && FS_Initialized() != 0 && !st().opening_qconsole {
            st().opening_qconsole = true;

            let mut aclock: c_long = 0;
            time(&mut aclock);
            let newtime = localtime(&aclock);

            let logfile = FS_FOpenFileWrite(c!("qconsole.log"));
            st().logfile = logfile;
            com_printf!(c!("logfile opened on %s\n"), asctime(newtime));
            if com_logfile.get().integer() > 1 {
                // force it to not buffer so we get valid data even if we
                // are crashing
                FS_ForceFlush(logfile);
            }

            st().opening_qconsole = false;
        }
        let logfile = st().logfile;
        if logfile != 0 && FS_Initialized() != 0 {
            FS_Write(msg as *const c_void, strlen(msg) as c_int, logfile);
        }
    }
}

/// Com_DPrintf (com_dprintf!) after the formatting: a Com_Printf that
/// only shows up if the "developer" cvar is set
#[no_mangle]
pub unsafe extern "C" fn Com_DPrintString(msg: *const c_char) {
    if com_developer.try_get().is_none_or(|c| c.integer() == 0) {
        return; // don't confuse non-developers with techie stuff...
    }
    Com_PrintString(msg);
}

/// Com_Error (com_error!) after the formatting: both client and server
/// can use this, and it will do the apropriate things.
#[no_mangle]
pub unsafe extern "C" fn Com_ErrorString(mut code: c_int, msg: *const c_char) -> ! {
    // when we are running automated scripts, make sure we know if anything
    // failed
    if com_buildScript.try_get().is_some_and(|c| c.integer() != 0) {
        code = ERR_FATAL;
    }

    // make sure we can get at our local stuff
    FS_PureServerSetLoadedPaks(c!(""), c!(""));

    // if we are getting a solid stream of ERR_DROP, do an ERR_FATAL
    let current_time = platform().milliseconds();
    let c = st();
    if current_time.wrapping_sub(c.last_error_time) < 100 {
        c.error_count += 1;
        if c.error_count > 3 {
            code = ERR_FATAL;
        }
    } else {
        c.error_count = 0;
    }
    c.last_error_time = current_time;

    let message = addr_of_mut!(com_errorMessage) as *mut c_char;
    if com_errorEntered != 0 {
        platform().error(va!(c!("recursive error after: %s"), message));
    }
    com_errorEntered = 1;

    // the C's vsnprintf into com_errorMessage: msg was formatted into a
    // buffer of the same size
    Q_strncpyz(message, msg, MAXPRINTMSG as c_int);

    if code != ERR_DISCONNECT {
        Cvar_Set(c!("com_errorMessage"), message);
    }

    if code == ERR_SERVERDISCONNECT {
        client().disconnect(true);
        client().flush_memory();
        com_errorEntered = 0;
        longjmp_abortframe(addr_of!(abortframe));
    } else if code == ERR_DROP || code == ERR_DISCONNECT {
        com_printf!(c!("********************\nERROR: %s\n********************\n"), message);
        server().shutdown(va!(c!("Server crashed: %s\n"), message));
        client().disconnect(true);
        client().flush_memory();
        com_errorEntered = 0;
        longjmp_abortframe(addr_of!(abortframe));
    } else {
        client().shutdown();
        server().shutdown(va!(c!("Server fatal crashed: %s\n"), message));
    }

    Com_Shutdown();

    platform().error(message);
}

/// The C variadic entry points Com_Printf, Com_DPrintf and Com_Error, for
/// the C oracles the tests link (feature c-variadics): Rust formats at the
/// call site (q3shared's com_printf! ...) and calls the functions above.
#[cfg(feature = "c-variadics")]
mod entry {
    use super::*;
    use q3shared::{variadic, VaList};

    unsafe extern "C" fn com_printf_v(fmt: *const c_char, ap: VaList) {
        let mut msg = [0 as c_char; MAXPRINTMSG];
        vsnprintf(msg.as_mut_ptr(), MAXPRINTMSG, fmt, ap);
        Com_PrintString(msg.as_ptr());
    }
    unsafe extern "C" fn com_dprintf_v(fmt: *const c_char, ap: VaList) {
        let mut msg = [0 as c_char; MAXPRINTMSG];
        vsnprintf(msg.as_mut_ptr(), MAXPRINTMSG, fmt, ap);
        Com_DPrintString(msg.as_ptr());
    }
    unsafe extern "C" fn com_error_v(code: c_int, fmt: *const c_char, ap: VaList) -> ! {
        let mut msg = [0 as c_char; MAXPRINTMSG];
        vsnprintf(msg.as_mut_ptr(), MAXPRINTMSG, fmt, ap);
        Com_ErrorString(code, msg.as_ptr());
    }
    variadic!(Com_Printf / 1 => com_printf_v);
    variadic!(Com_DPrintf / 1 => com_dprintf_v);
    variadic!(Com_Error / 2 => com_error_v);
}

/// Both client and server can use this, and it will do the apropriate
/// things.
#[no_mangle]
pub unsafe extern "C" fn Com_Quit_f() {
    // don't try to shutdown if we are in a recursive error
    if com_errorEntered == 0 {
        server().shutdown(c!("Server quit\n"));
        client().shutdown();
        Com_Shutdown();
        FS_Shutdown(1);
    }
    platform().quit();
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

/// The command line's lines (Com_ParseCommandLine's), for tests.
#[cfg(any(test, feature = "test-hooks"))]
pub fn console_lines_for_tests() -> Vec<*mut c_char> {
    st().console_lines.clone()
}

/// Break it up into multiple console lines
pub unsafe fn Com_ParseCommandLine(mut command_line: *mut c_char) {
    let mut inq = false;
    let lines = &mut st().console_lines;
    lines.clear();
    lines.push(command_line);

    while *command_line != 0 {
        if *command_line == b'"' as c_char {
            inq = !inq;
        }
        // look for a + seperating character; if commandLine came from a
        // file, we might have real line seperators
        if (*command_line == b'+' as c_char && !inq)
            || *command_line == b'\n' as c_char
            || *command_line == b'\r' as c_char
        {
            if lines.len() == MAX_CONSOLE_LINES {
                return;
            }
            lines.push(command_line.add(1));
            *command_line = 0;
        }
        command_line = command_line.add(1);
    }
}

/// Check for "safe" on the command line, which will skip loading of
/// q3config.cfg
#[no_mangle]
pub unsafe extern "C" fn Com_SafeMode() -> c_int {
    for i in 0..st().console_lines.len() {
        let line = st().console_lines[i];
        Cmd_TokenizeString(line);
        if Q_stricmp(Cmd_Argv(0), c!("safe")) == 0 || Q_stricmp(Cmd_Argv(0), c!("cvar_restart")) == 0 {
            *line = 0;
            return 1;
        }
    }
    0
}

/// Searches for command line parameters that are set commands. If match is
/// not NULL, only that cvar will be looked for. That is necessary because
/// cddir and basedir need to be set before the filesystem is started, but
/// all other sets shouls be after execing the config and default.
#[no_mangle]
pub unsafe extern "C" fn Com_StartupVariable(match_: *const c_char) {
    for i in 0..st().console_lines.len() {
        Cmd_TokenizeString(st().console_lines[i]);
        if strcmp(Cmd_Argv(0), c!("set")) != 0 {
            continue;
        }

        let s = Cmd_Argv(1);
        if match_.is_null() || strcmp(s, match_) == 0 {
            Cvar_Set(s, Cmd_Argv(2));
            let cvar = Cvar_Get(s, c!(""), 0);
            (*cvar).flags |= CVAR_USER_CREATED;
        }
    }
}

/// Adds command line parameters as script statements. Commands are
/// seperated by + signs. Returns qtrue if any late commands were added,
/// which will keep the demoloop from immediately starting
#[no_mangle]
pub unsafe extern "C" fn Com_AddStartupCommands() -> c_int {
    let mut added = 0;
    // quote every token, so args with semicolons can work
    for i in 0..st().console_lines.len() {
        let line = st().console_lines[i];
        if line.is_null() || *line == 0 {
            continue;
        }

        // set commands won't override menu startup
        if Q_stricmpn(line, c!("set"), 3) != 0 {
            added = 1;
        }
        Cbuf_AddText(line);
        Cbuf_AddText(c!("\n"));
    }
    added
}

//============================================================================

#[no_mangle]
pub unsafe extern "C" fn Info_Print(mut s: *const c_char) {
    let mut key = [0 as c_char; 512];
    let mut value = [0 as c_char; 512];

    if *s == b'\\' as c_char {
        s = s.add(1);
    }
    while *s != 0 {
        // the C copies into key and value unbounded; an info string is
        // shorter than either
        let mut o = key.as_mut_ptr();
        while *s != 0 && *s != b'\\' as c_char && o < key.as_mut_ptr().add(511) {
            *o = *s;
            o = o.add(1);
            s = s.add(1);
        }

        let l = o.offset_from(key.as_ptr());
        if l < 20 {
            memset(o as *mut c_void, b' ' as c_int, (20 - l) as usize);
            key[20] = 0;
        } else {
            *o = 0;
        }
        com_printf!(c!("%s"), key.as_ptr());

        if *s == 0 {
            com_printf!(c!("MISSING VALUE\n"));
            return;
        }

        o = value.as_mut_ptr();
        s = s.add(1);
        while *s != 0 && *s != b'\\' as c_char && o < value.as_mut_ptr().add(511) {
            *o = *s;
            o = o.add(1);
            s = s.add(1);
        }
        *o = 0;

        if *s != 0 {
            s = s.add(1);
        }
        com_printf!(c!("%s\n"), value.as_ptr());
    }
}

#[no_mangle]
pub unsafe extern "C" fn Com_StringContains(mut str1: *mut c_char, str2: *mut c_char, casesensitive: c_int) -> *mut c_char {
    let len = strlen(str1) as c_int - strlen(str2) as c_int;
    let mut i = 0;
    while i <= len {
        let mut j = 0usize;
        while *str2.add(j) != 0 {
            if casesensitive != 0 {
                if *str1.add(j) != *str2.add(j) {
                    break;
                }
            } else if toupper(*str1.add(j) as c_int) != toupper(*str2.add(j) as c_int) {
                break;
            }
            j += 1;
        }
        if *str2.add(j) == 0 {
            return str1;
        }
        i += 1;
        str1 = str1.add(1);
    }
    null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn Com_Filter(mut filter: *mut c_char, mut name: *mut c_char, casesensitive: c_int) -> c_int {
    let mut buf = [0 as c_char; MAX_TOKEN_CHARS];

    let up = |c: c_char| toupper(c as c_int);
    while *filter != 0 {
        if *filter == b'*' as c_char {
            filter = filter.add(1);
            let mut i = 0;
            // the C copies unbounded; a filter is a token
            while *filter != 0 && i < MAX_TOKEN_CHARS - 1 {
                if *filter == b'*' as c_char || *filter == b'?' as c_char {
                    break;
                }
                buf[i] = *filter;
                filter = filter.add(1);
                i += 1;
            }
            buf[i] = 0;
            if strlen(buf.as_ptr()) != 0 {
                let ptr = Com_StringContains(name, buf.as_mut_ptr(), casesensitive);
                if ptr.is_null() {
                    return 0;
                }
                name = ptr.add(strlen(buf.as_ptr()));
            }
        } else if *filter == b'?' as c_char {
            filter = filter.add(1);
            name = name.add(1);
        } else if *filter == b'[' as c_char && *filter.add(1) == b'[' as c_char {
            filter = filter.add(1);
        } else if *filter == b'[' as c_char {
            filter = filter.add(1);
            let mut found = false;
            while *filter != 0 && !found {
                if *filter == b']' as c_char && *filter.add(1) != b']' as c_char {
                    break;
                }
                if *filter.add(1) == b'-' as c_char
                    && *filter.add(2) != 0
                    && (*filter.add(2) != b']' as c_char || *filter.add(3) == b']' as c_char)
                {
                    if casesensitive != 0 {
                        if *name >= *filter && *name <= *filter.add(2) {
                            found = true;
                        }
                    } else if up(*name) >= up(*filter) && up(*name) <= up(*filter.add(2)) {
                        found = true;
                    }
                    filter = filter.add(3);
                } else {
                    if casesensitive != 0 {
                        if *filter == *name {
                            found = true;
                        }
                    } else if up(*filter) == up(*name) {
                        found = true;
                    }
                    filter = filter.add(1);
                }
            }
            if !found {
                return 0;
            }
            while *filter != 0 {
                if *filter == b']' as c_char && *filter.add(1) != b']' as c_char {
                    break;
                }
                filter = filter.add(1);
            }
            filter = filter.add(1);
            name = name.add(1);
        } else {
            if casesensitive != 0 {
                if *filter != *name {
                    return 0;
                }
            } else if up(*filter) != up(*name) {
                return 0;
            }
            filter = filter.add(1);
            name = name.add(1);
        }
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn Com_FilterPath(filter: *mut c_char, name: *mut c_char, casesensitive: c_int) -> c_int {
    let mut new_filter = [0 as c_char; MAX_QPATH];
    let mut new_name = [0 as c_char; MAX_QPATH];

    let mut i = 0;
    while i < MAX_QPATH - 1 && *filter.add(i) != 0 {
        let c = *filter.add(i);
        new_filter[i] = if c == b'\\' as c_char || c == b':' as c_char { b'/' as c_char } else { c };
        i += 1;
    }
    new_filter[i] = 0;
    i = 0;
    while i < MAX_QPATH - 1 && *name.add(i) != 0 {
        let c = *name.add(i);
        new_name[i] = if c == b'\\' as c_char || c == b':' as c_char { b'/' as c_char } else { c };
        i += 1;
    }
    new_name[i] = 0;
    Com_Filter(new_filter.as_mut_ptr(), new_name.as_mut_ptr(), casesensitive)
}

#[no_mangle]
pub unsafe extern "C" fn Com_HashKey(string: *mut c_char, maxlen: c_int) -> c_int {
    let mut hash: c_int = 0;
    let mut i: c_int = 0;
    while i < maxlen && *string.add(i as usize) != 0 {
        hash = hash.wrapping_add((*string.add(i as usize) as c_int).wrapping_mul(119 + i));
        i += 1;
    }
    hash ^ (hash >> 10) ^ (hash >> 20)
}

#[no_mangle]
pub unsafe extern "C" fn Com_RealTime(qtime: *mut qtime_t) -> c_int {
    let t = time(null_mut());
    if qtime.is_null() {
        return t as c_int;
    }
    let tms = localtime(&t);
    if !tms.is_null() {
        let q = &mut *qtime;
        let tm = &*tms;
        q.tm_sec = tm.tm_sec;
        q.tm_min = tm.tm_min;
        q.tm_hour = tm.tm_hour;
        q.tm_mday = tm.tm_mday;
        q.tm_mon = tm.tm_mon;
        q.tm_year = tm.tm_year;
        q.tm_wday = tm.tm_wday;
        q.tm_yday = tm.tm_yday;
        q.tm_isdst = tm.tm_isdst;
    }
    t as c_int
}

/*
==============================================================================

						ZONE MEMORY ALLOCATION

There is never any space between memblocks, and there will never be two
contiguous free memblocks.

The rover can be left pointing at a non-empty block

The zone calls are pretty much only used for small strings and structures,
all big things are allocated on the hunk.
==============================================================================
*/

const ZONEID: c_int = 0x1d4a11;
/// Zone blocks are aligned for any type the engine allocates: pointers,
/// and on x64 the botlib's long double (16 bytes).
const ZONE_ALIGN: c_int = 16;
const MINFRAGMENT: c_int = 64;

#[repr(C)]
pub struct memblock_t {
    /// including the header and possibly tiny fragments
    pub size: c_int,
    /// a tag of 0 is a free block
    pub tag: c_int,
    pub next: *mut memblock_t,
    pub prev: *mut memblock_t,
    /// should be ZONEID
    pub id: c_int,
}

#[repr(C)]
pub struct memzone_t {
    /// total bytes malloced, including header
    pub size: c_int,
    /// total bytes used
    pub used: c_int,
    /// start / end cap for linked list
    pub blocklist: memblock_t,
    pub rover: *mut memblock_t,
}

const MEMBLOCK: usize = std::mem::size_of::<memblock_t>();

#[inline]
const fn pad(base: c_int, alignment: c_int) -> c_int {
    (base + alignment - 1) & !(alignment - 1)
}

/// main zone for all "dynamic" memory allocation
pub static mut mainzone: *mut memzone_t = null_mut();
/// we also have a small zone for small allocations that would only
/// fragment the main zone (think of cvar and cmd strings)
pub static mut smallzone: *mut memzone_t = null_mut();

pub unsafe fn Z_ClearZone(zone: *mut memzone_t, size: c_int) {
    // set the entire zone to one free block
    let block = (zone as *mut u8).add(std::mem::size_of::<memzone_t>()) as *mut memblock_t;
    let z = &mut *zone;
    z.blocklist.next = block;
    z.blocklist.prev = block;
    z.blocklist.tag = 1; // in use block
    z.blocklist.id = 0;
    z.blocklist.size = 0;
    z.rover = block;
    z.size = size;
    z.used = 0;

    (*block).prev = addr_of_mut!(z.blocklist);
    (*block).next = addr_of_mut!(z.blocklist);
    (*block).tag = 0; // free block
    (*block).id = ZONEID;
    (*block).size = size - std::mem::size_of::<memzone_t>() as c_int;
}

pub unsafe fn Z_AvailableZoneMemory(zone: *mut memzone_t) -> c_int {
    (*zone).size - (*zone).used
}

#[no_mangle]
pub unsafe extern "C" fn Z_AvailableMemory() -> c_int {
    Z_AvailableZoneMemory(mainzone)
}

#[no_mangle]
pub unsafe extern "C" fn Z_Free(ptr: *mut c_void) {
    if ptr.is_null() {
        com_error!(ERR_DROP, c!("Z_Free: NULL pointer"));
    }

    let mut block = (ptr as *mut u8).sub(MEMBLOCK) as *mut memblock_t;
    if (*block).id != ZONEID {
        com_error!(ERR_FATAL, c!("Z_Free: freed a pointer without ZONEID"));
    }
    if (*block).tag == 0 {
        com_error!(ERR_FATAL, c!("Z_Free: freed a freed pointer"));
    }
    // if static memory
    if (*block).tag == TAG_STATIC {
        return;
    }

    // check the memory trash tester
    if ((block as *mut u8).add((*block).size as usize - 4) as *const c_int).read_unaligned() != ZONEID {
        com_error!(ERR_FATAL, c!("Z_Free: memory block wrote past end"));
    }

    let zone = if (*block).tag == TAG_SMALL { smallzone } else { mainzone };

    (*zone).used -= (*block).size;
    // set the block to something that should cause problems if it is
    // referenced...
    memset(ptr, 0xaa, (*block).size as usize - MEMBLOCK);

    (*block).tag = 0; // mark as free

    let mut other = (*block).prev;
    if (*other).tag == 0 {
        // merge with previous free block
        (*other).size += (*block).size;
        (*other).next = (*block).next;
        (*(*other).next).prev = other;
        if block == (*zone).rover {
            (*zone).rover = other;
        }
        block = other;
    }

    (*zone).rover = block;

    other = (*block).next;
    if (*other).tag == 0 {
        // merge the next free block onto the end
        (*block).size += (*other).size;
        (*block).next = (*other).next;
        (*(*block).next).prev = block;
        if other == (*zone).rover {
            (*zone).rover = block;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Z_TagMalloc(mut size: c_int, tag: c_int) -> *mut c_void {
    if tag == 0 {
        com_error!(ERR_FATAL, c!("Z_TagMalloc: tried to use a 0 tag"));
    }

    let zone = if tag == TAG_SMALL { smallzone } else { mainzone };

    // scan through the block list looking for the first free block of
    // sufficient size
    size += MEMBLOCK as c_int; // account for size of block header
    size += 4; // space for memory trash tester
    size = pad(size, ZONE_ALIGN);

    let mut rover = (*zone).rover;
    let mut base = rover;
    let start = (*base).prev;

    loop {
        if rover == start {
            // scaned all the way around the list
            com_error!(
                ERR_FATAL,
                c!("Z_Malloc: failed on allocation of %i bytes from the %s zone"),
                size,
                if zone == smallzone { c!("small") } else { c!("main") },
            );
        }
        if (*rover).tag != 0 {
            rover = (*rover).next;
            base = rover;
        } else {
            rover = (*rover).next;
        }
        if !((*base).tag != 0 || (*base).size < size) {
            break;
        }
    }

    // found a block big enough
    let extra = (*base).size - size;
    if extra > MINFRAGMENT {
        // there will be a free fragment after the allocated block
        let new = (base as *mut u8).add(size as usize) as *mut memblock_t;
        (*new).size = extra;
        (*new).tag = 0; // free block
        (*new).prev = base;
        (*new).id = ZONEID;
        (*new).next = (*base).next;
        (*(*new).next).prev = new;
        (*base).next = new;
        (*base).size = size;
    }

    (*base).tag = tag; // no longer a free block

    (*zone).rover = (*base).next; // next allocation will start looking here
    (*zone).used += (*base).size;

    (*base).id = ZONEID;

    // marker for memory trash testing
    ((base as *mut u8).add((*base).size as usize - 4) as *mut c_int).write_unaligned(ZONEID);

    (base as *mut u8).add(MEMBLOCK) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn Z_Malloc(size: c_int) -> *mut c_void {
    let buf = Z_TagMalloc(size, TAG_GENERAL);
    memset(buf, 0, size as usize);
    buf
}

#[no_mangle]
pub unsafe extern "C" fn S_Malloc(size: c_int) -> *mut c_void {
    Z_TagMalloc(size, TAG_SMALL)
}

pub unsafe fn Z_CheckHeap() {
    let mut block = (*mainzone).blocklist.next;
    loop {
        if (*block).next == addr_of_mut!((*mainzone).blocklist) {
            break; // all blocks have been hit
        }
        if (block as *mut u8).add((*block).size as usize) != (*block).next as *mut u8 {
            com_error!(ERR_FATAL, c!("Z_CheckHeap: block size does not touch the next block\n"));
        }
        if (*(*block).next).prev != block {
            com_error!(ERR_FATAL, c!("Z_CheckHeap: next block doesn't have proper back link\n"));
        }
        if (*block).tag == 0 && (*(*block).next).tag == 0 {
            com_error!(ERR_FATAL, c!("Z_CheckHeap: two consecutive free blocks\n"));
        }
        block = (*block).next;
    }
}

pub unsafe fn Z_LogZoneHeap(zone: *mut memzone_t, name: *mut c_char) {
    let mut buf = [0 as c_char; 4096];
    let logfile = st().logfile;
    if logfile == 0 || FS_Initialized() == 0 {
        return;
    }
    let mut size = 0;
    let mut num_blocks = 0;
    let write = |buf: &[c_char; 4096]| {
        FS_Write(buf.as_ptr() as *const c_void, strlen(buf.as_ptr()) as c_int, logfile);
    };
    com_sprintf!(
        buf.as_mut_ptr(),
        4096,
        c!("\r\n================\r\n%s log\r\n================\r\n"),
        name,
    );
    write(&buf);
    let mut block = (*zone).blocklist.next;
    while (*block).next != addr_of_mut!((*zone).blocklist) {
        if (*block).tag != 0 {
            size += (*block).size;
            num_blocks += 1;
        }
        block = (*block).next;
    }
    let alloc_size = num_blocks * MEMBLOCK as c_int; // + 32 bit alignment
    com_sprintf!(buf.as_mut_ptr(), 4096, c!("%d %s memory in %d blocks\r\n"), size, name, num_blocks);
    write(&buf);
    com_sprintf!(buf.as_mut_ptr(), 4096, c!("%d %s memory overhead\r\n"), size - alloc_size, name);
    write(&buf);
}

/// static mem blocks to reduce a lot of small zone overhead
#[repr(C)]
pub struct memstatic_t {
    b: memblock_t,
    mem: [u8; 2],
}

const MEMSTATIC_SIZE: c_int = pad(std::mem::size_of::<memstatic_t>() as c_int, 8);

const fn memstatic(size: c_int, c: u8) -> memstatic_t {
    memstatic_t {
        b: memblock_t { size, tag: TAG_STATIC, next: null_mut(), prev: null_mut(), id: ZONEID },
        mem: [c, 0],
    }
}

pub static mut emptystring: memstatic_t = memstatic(pad(MEMBLOCK as c_int + 2, 8), 0);
pub static mut numberstring: [memstatic_t; 10] = [
    memstatic(MEMSTATIC_SIZE, b'0'),
    memstatic(MEMSTATIC_SIZE, b'1'),
    memstatic(MEMSTATIC_SIZE, b'2'),
    memstatic(MEMSTATIC_SIZE, b'3'),
    memstatic(MEMSTATIC_SIZE, b'4'),
    memstatic(MEMSTATIC_SIZE, b'5'),
    memstatic(MEMSTATIC_SIZE, b'6'),
    memstatic(MEMSTATIC_SIZE, b'7'),
    memstatic(MEMSTATIC_SIZE, b'8'),
    memstatic(MEMSTATIC_SIZE, b'9'),
];

/// NOTE: never write over the memory CopyString returns because memory
/// from a memstatic_t might be returned
#[no_mangle]
pub unsafe extern "C" fn CopyString(in_: *const c_char) -> *mut c_char {
    if *in_ == 0 {
        return addr_of_mut!(emptystring.mem) as *mut c_char;
    } else if *in_.add(1) == 0 && *in_ >= b'0' as c_char && *in_ <= b'9' as c_char {
        let n = (*in_ as u8 - b'0') as usize;
        return addr_of_mut!(numberstring[n].mem) as *mut c_char;
    }
    let out = S_Malloc(strlen(in_) as c_int + 1) as *mut c_char;
    strcpy(out, in_);
    out
}

/*
==============================================================================

Goals:
	reproducable without history effects -- no out of memory errors on weird map to map changes
	allow restarting of the client without fragmentation
	minimize total pages in use at run time
	minimize total pages needed during load time

  Single block of memory with stack allocators coming from both ends towards the middle.

  One side is designated the temporary memory allocator.

  Temporary memory can be allocated and freed in any order.

  A highwater mark is kept of the most in use at any time.

  When there is no temporary memory allocated, the permanent and temp sides
  can be switched, allowing the already touched temp memory to be used for
  permanent storage.

  Temp memory must never be allocated on two ends at once, or fragmentation
  could occur.

  If we have any in-use temp memory, additional temp allocations must come from
  that side.

  If not, we can choose to make either side the new temp side and push future
  permanent allocations to the other side.  Permanent allocations should be
  kept on the side that has the current greatest wasted highwater mark.

==============================================================================
*/

const HUNK_MAGIC: c_int = 0x89537892u32 as c_int;
const HUNK_FREE_MAGIC: c_int = 0x89537893u32 as c_int;

#[repr(C)]
struct hunkHeader_t {
    magic: c_int,
    size: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct hunkUsed_t {
    pub mark: c_int,
    pub permanent: c_int,
    pub temp: c_int,
    pub tempHighwater: c_int,
}

const HUNK_USED_ZERO: hunkUsed_t = hunkUsed_t { mark: 0, permanent: 0, temp: 0, tempHighwater: 0 };

static mut hunk_low: hunkUsed_t = HUNK_USED_ZERO;
static mut hunk_high: hunkUsed_t = HUNK_USED_ZERO;
static mut hunk_permanent: *mut hunkUsed_t = null_mut();
static mut hunk_temp: *mut hunkUsed_t = null_mut();

static mut s_hunkData: *mut u8 = null_mut();
static mut s_hunkTotal: c_int = 0;

static mut s_zoneTotal: c_int = 0;
static mut s_smallZoneTotal: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn Com_Meminfo_f() {
    let mut zone_bytes = 0;
    let mut botlib_bytes = 0;
    let mut renderer_bytes = 0;
    let mut zone_blocks = 0;
    let mut block = (*mainzone).blocklist.next;
    loop {
        if Cmd_Argc() != 1 {
            com_printf!(c!("block:%p    size:%7i    tag:%3i\n"), block, (*block).size, (*block).tag);
        }
        if (*block).tag != 0 {
            zone_bytes += (*block).size;
            zone_blocks += 1;
            if (*block).tag == TAG_BOTLIB {
                botlib_bytes += (*block).size;
            } else if (*block).tag == TAG_RENDERER {
                renderer_bytes += (*block).size;
            }
        }

        if (*block).next == addr_of_mut!((*mainzone).blocklist) {
            break; // all blocks have been hit
        }
        if (block as *mut u8).add((*block).size as usize) != (*block).next as *mut u8 {
            com_printf!(c!("ERROR: block size does not touch the next block\n"));
        }
        if (*(*block).next).prev != block {
            com_printf!(c!("ERROR: next block doesn't have proper back link\n"));
        }
        if (*block).tag == 0 && (*(*block).next).tag == 0 {
            com_printf!(c!("ERROR: two consecutive free blocks\n"));
        }
        block = (*block).next;
    }

    let mut small_zone_bytes = 0;
    let mut small_zone_blocks = 0;
    block = (*smallzone).blocklist.next;
    loop {
        if (*block).tag != 0 {
            small_zone_bytes += (*block).size;
            small_zone_blocks += 1;
        }
        if (*block).next == addr_of_mut!((*smallzone).blocklist) {
            break; // all blocks have been hit
        }
        block = (*block).next;
    }
    let _ = small_zone_blocks;

    com_printf!(c!("%8i bytes total hunk\n"), s_hunkTotal);
    com_printf!(c!("%8i bytes total zone\n"), s_zoneTotal);
    com_printf!(c!("\n"));
    com_printf!(c!("%8i low mark\n"), hunk_low.mark);
    com_printf!(c!("%8i low permanent\n"), hunk_low.permanent);
    if hunk_low.temp != hunk_low.permanent {
        com_printf!(c!("%8i low temp\n"), hunk_low.temp);
    }
    com_printf!(c!("%8i low tempHighwater\n"), hunk_low.tempHighwater);
    com_printf!(c!("\n"));
    com_printf!(c!("%8i high mark\n"), hunk_high.mark);
    com_printf!(c!("%8i high permanent\n"), hunk_high.permanent);
    if hunk_high.temp != hunk_high.permanent {
        com_printf!(c!("%8i high temp\n"), hunk_high.temp);
    }
    com_printf!(c!("%8i high tempHighwater\n"), hunk_high.tempHighwater);
    com_printf!(c!("\n"));
    com_printf!(c!("%8i total hunk in use\n"), hunk_low.permanent + hunk_high.permanent);
    let mut unused = 0;
    if hunk_low.tempHighwater > hunk_low.permanent {
        unused += hunk_low.tempHighwater - hunk_low.permanent;
    }
    if hunk_high.tempHighwater > hunk_high.permanent {
        unused += hunk_high.tempHighwater - hunk_high.permanent;
    }
    com_printf!(c!("%8i unused highwater\n"), unused);
    com_printf!(c!("\n"));
    com_printf!(c!("%8i bytes in %i zone blocks\n"), zone_bytes, zone_blocks);
    com_printf!(c!("        %8i bytes in dynamic botlib\n"), botlib_bytes);
    com_printf!(c!("        %8i bytes in dynamic renderer\n"), renderer_bytes);
    com_printf!(c!("        %8i bytes in dynamic other\n"), zone_bytes - (botlib_bytes + renderer_bytes));
    com_printf!(c!("        %8i bytes in small Zone memory\n"), small_zone_bytes);
}

pub unsafe fn Com_InitSmallZoneMemory() {
    s_smallZoneTotal = 512 * 1024;
    smallzone = calloc(s_smallZoneTotal as usize, 1) as *mut memzone_t;
    if smallzone.is_null() {
        com_error!(
            ERR_FATAL,
            c!("Small zone data failed to allocate %1.1f megs"),
            (s_smallZoneTotal as f32 / (1024 * 1024) as f32) as f64,
        );
    }
    Z_ClearZone(smallzone, s_smallZoneTotal);
}

pub unsafe fn Com_InitZoneMemory() {
    // allocate the random block zone
    let cvar = CvarRef::from_ptr(Cvar_Get(c!("com_zoneMegs"), DEF_COMZONEMEGS, CVAR_LATCH | CVAR_ARCHIVE)).unwrap();

    if cvar.integer() < 20 {
        s_zoneTotal = 1024 * 1024 * 16;
    } else {
        s_zoneTotal = cvar.integer().wrapping_mul(1024 * 1024);
    }

    mainzone = calloc(s_zoneTotal as usize, 1) as *mut memzone_t;
    if mainzone.is_null() {
        com_error!(ERR_FATAL, c!("Zone data failed to allocate %i megs"), s_zoneTotal / (1024 * 1024));
    }
    Z_ClearZone(mainzone, s_zoneTotal);
}

/// Hunk_Log and Hunk_SmallLog list the hunk blocks HUNK_DEBUG records;
/// without it (as id built the game) there are none, so they write totals
/// of zero.
#[no_mangle]
pub unsafe extern "C" fn Hunk_Log() {
    hunk_log(c!("\r\n================\r\nHunk log\r\n================\r\n"));
}

pub unsafe fn Hunk_SmallLog() {
    hunk_log(c!("\r\n================\r\nHunk Small log\r\n================\r\n"));
}

unsafe fn hunk_log(title: *const c_char) {
    let mut buf = [0 as c_char; 4096];
    let logfile = st().logfile;
    if logfile == 0 || FS_Initialized() == 0 {
        return;
    }
    for s in [title] {
        com_sprintf!(buf.as_mut_ptr(), 4096, c!("%s"), s);
        FS_Write(buf.as_ptr() as *const c_void, strlen(buf.as_ptr()) as c_int, logfile);
    }
    com_sprintf!(buf.as_mut_ptr(), 4096, c!("%d Hunk memory\r\n"), 0 as c_int);
    FS_Write(buf.as_ptr() as *const c_void, strlen(buf.as_ptr()) as c_int, logfile);
    com_sprintf!(buf.as_mut_ptr(), 4096, c!("%d hunk blocks\r\n"), 0 as c_int);
    FS_Write(buf.as_ptr() as *const c_void, strlen(buf.as_ptr()) as c_int, logfile);
}

pub unsafe fn Com_InitHunkMemory() {
    // make sure the file system has allocated and "not" freed any temp
    // blocks; this allows the config and product id files to be loaded by
    // the file system without redunant routines in the file system
    // utilizing different memory systems
    if FS_LoadStack() != 0 {
        com_error!(ERR_FATAL, c!("Hunk initialization failed. File system load stack not zero"));
    }

    // allocate the stack based hunk allocator
    let cvar = CvarRef::from_ptr(Cvar_Get(c!("com_hunkMegs"), DEF_COMHUNKMEGS, CVAR_LATCH | CVAR_ARCHIVE)).unwrap();

    // if we are not dedicated min allocation is 56, otherwise min is 1
    let (n_min_alloc, p_msg) = if com_dedicated.try_get().is_some_and(|c| c.integer() != 0) {
        (MIN_DEDICATED_COMHUNKMEGS, c!("Minimum com_hunkMegs for a dedicated server is %i, allocating %i megs.\n"))
    } else {
        (MIN_COMHUNKMEGS, c!("Minimum com_hunkMegs is %i, allocating %i megs.\n"))
    };

    if cvar.integer() < n_min_alloc {
        s_hunkTotal = 1024 * 1024 * n_min_alloc;
        com_printf!(p_msg, n_min_alloc, s_hunkTotal / (1024 * 1024));
    } else {
        s_hunkTotal = cvar.integer().wrapping_mul(1024 * 1024);
    }

    s_hunkData = calloc((s_hunkTotal + 31) as usize, 1) as *mut u8;
    if s_hunkData.is_null() {
        com_error!(ERR_FATAL, c!("Hunk data failed to allocate %i megs"), s_hunkTotal / (1024 * 1024));
    }
    // cacheline align
    s_hunkData = ((s_hunkData as usize + 31) & !31) as *mut u8;
    Hunk_Clear();

    Cmd_AddCommand(c!("meminfo"), Some(Com_Meminfo_f));
}

#[no_mangle]
pub unsafe extern "C" fn Hunk_MemoryRemaining() -> c_int {
    let low = if hunk_low.permanent > hunk_low.temp { hunk_low.permanent } else { hunk_low.temp };
    let high = if hunk_high.permanent > hunk_high.temp { hunk_high.permanent } else { hunk_high.temp };
    s_hunkTotal - (low + high)
}

/// The server calls this after the level and game VM have been loaded
#[no_mangle]
pub unsafe extern "C" fn Hunk_SetMark() {
    hunk_low.mark = hunk_low.permanent;
    hunk_high.mark = hunk_high.permanent;
}

/// The client calls this before starting a vid_restart or snd_restart
#[no_mangle]
pub unsafe extern "C" fn Hunk_ClearToMark() {
    hunk_low.permanent = hunk_low.mark;
    hunk_low.temp = hunk_low.mark;
    hunk_high.permanent = hunk_high.mark;
    hunk_high.temp = hunk_high.mark;
}

#[no_mangle]
pub unsafe extern "C" fn Hunk_CheckMark() -> c_int {
    (hunk_low.mark != 0 || hunk_high.mark != 0) as c_int
}

/// The server calls this before shutting down or loading a new map
#[no_mangle]
pub unsafe extern "C" fn Hunk_Clear() {
    if !dedicated_build() {
        client().shutdown_cgame();
        client().shutdown_ui();
    }
    server().shutdown_game_progs();
    if !dedicated_build() {
        client().cin_close_all_videos();
    }
    hunk_low = HUNK_USED_ZERO;
    hunk_high = HUNK_USED_ZERO;

    hunk_permanent = addr_of_mut!(hunk_low);
    hunk_temp = addr_of_mut!(hunk_high);

    com_printf!(c!("Hunk_Clear: reset the hunk ok\n"));
    VM_Clear();
}

unsafe fn hunk_swap_banks() {
    // can't swap banks if there is any temp already allocated
    if (*hunk_temp).temp != (*hunk_temp).permanent {
        return;
    }

    // if we have a larger highwater mark on this side, start making our
    // permanent allocations here and use the other side for temp
    if (*hunk_temp).tempHighwater - (*hunk_temp).permanent
        > (*hunk_permanent).tempHighwater - (*hunk_permanent).permanent
    {
        std::mem::swap(&mut *addr_of_mut!(hunk_temp), &mut *addr_of_mut!(hunk_permanent));
    }
}

/// Allocate permanent (until the hunk is cleared) memory
#[no_mangle]
pub unsafe extern "C" fn Hunk_Alloc(mut size: c_int, preference: ha_pref) -> *mut c_void {
    if s_hunkData.is_null() {
        com_error!(ERR_FATAL, c!("Hunk_Alloc: Hunk memory system not initialized"));
    }

    // can't do preference if there is any temp allocated
    if preference == h_dontcare || (*hunk_temp).temp != (*hunk_temp).permanent {
        hunk_swap_banks();
    } else if (preference == h_low && hunk_permanent != addr_of_mut!(hunk_low))
        || (preference == h_high && hunk_permanent != addr_of_mut!(hunk_high))
    {
        hunk_swap_banks();
    }

    // round to cacheline
    size = (size + 31) & !31;

    if hunk_low.temp + hunk_high.temp + size > s_hunkTotal {
        com_error!(ERR_DROP, c!("Hunk_Alloc failed on %i"), size);
    }

    let buf;
    if hunk_permanent == addr_of_mut!(hunk_low) {
        buf = s_hunkData.add((*hunk_permanent).permanent as usize);
        (*hunk_permanent).permanent += size;
    } else {
        (*hunk_permanent).permanent += size;
        buf = s_hunkData.add((s_hunkTotal - (*hunk_permanent).permanent) as usize);
    }

    (*hunk_permanent).temp = (*hunk_permanent).permanent;

    memset(buf as *mut c_void, 0, size as usize);
    buf as *mut c_void
}

/// This is used by the file loading system. Multiple files can be loaded
/// in temporary memory. When the files-in-use count reaches zero, all temp
/// memory will be deleted
#[no_mangle]
pub unsafe extern "C" fn Hunk_AllocateTempMemory(mut size: c_int) -> *mut c_void {
    // return a Z_Malloc'd block if the hunk has not been initialized; this
    // allows the config and product id files to be loaded by the file
    // system without redunant routines in the file system utilizing
    // different memory systems
    if s_hunkData.is_null() {
        return Z_Malloc(size);
    }

    hunk_swap_banks();

    size = pad(size, 8) + std::mem::size_of::<hunkHeader_t>() as c_int;

    if (*hunk_temp).temp + (*hunk_permanent).permanent + size > s_hunkTotal {
        com_error!(ERR_DROP, c!("Hunk_AllocateTempMemory: failed on %i"), size);
    }

    let buf;
    if hunk_temp == addr_of_mut!(hunk_low) {
        buf = s_hunkData.add((*hunk_temp).temp as usize);
        (*hunk_temp).temp += size;
    } else {
        (*hunk_temp).temp += size;
        buf = s_hunkData.add((s_hunkTotal - (*hunk_temp).temp) as usize);
    }

    if (*hunk_temp).temp > (*hunk_temp).tempHighwater {
        (*hunk_temp).tempHighwater = (*hunk_temp).temp;
    }

    let hdr = buf as *mut hunkHeader_t;
    (*hdr).magic = HUNK_MAGIC;
    (*hdr).size = size;

    // don't bother clearing, because we are going to load a file over it
    hdr.add(1) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn Hunk_FreeTempMemory(buf: *mut c_void) {
    // free with Z_Free if the hunk has not been initialized; this allows
    // the config and product id files to be loaded by the file system
    // without redunant routines in the file system utilizing different
    // memory systems
    if s_hunkData.is_null() {
        Z_Free(buf);
        return;
    }

    let hdr = (buf as *mut hunkHeader_t).sub(1);
    if (*hdr).magic != HUNK_MAGIC {
        com_error!(ERR_FATAL, c!("Hunk_FreeTempMemory: bad magic"));
    }

    (*hdr).magic = HUNK_FREE_MAGIC;

    // this only works if the files are freed in stack order, otherwise the
    // memory will stay around until Hunk_ClearTempMemory
    let at = if hunk_temp == addr_of_mut!(hunk_low) {
        s_hunkData.wrapping_offset(((*hunk_temp).temp - (*hdr).size) as isize)
    } else {
        s_hunkData.wrapping_offset((s_hunkTotal - (*hunk_temp).temp) as isize)
    };
    if hdr as *mut u8 == at {
        (*hunk_temp).temp -= (*hdr).size;
    } else {
        com_printf!(c!("Hunk_FreeTempMemory: not the final block\n"));
    }
}

/// The temp space is no longer needed. If we have left more touched but
/// unused memory on this side, have future permanent allocs use this side.
#[no_mangle]
pub unsafe extern "C" fn Hunk_ClearTempMemory() {
    if !s_hunkData.is_null() {
        (*hunk_temp).temp = (*hunk_temp).permanent;
    }
}

/*
===================================================================

EVENTS
===================================================================
*/

const MAX_PUSHED_EVENTS: usize = 1024;
pub unsafe fn Com_GetRealEvent() -> sysEvent_t {
    platform().get_event()
}

pub fn Com_InitPushEvent() {
    // the C clears its buffer and counters (it doesn't free what was left)
    st().pushed_events.clear();
}

pub unsafe fn Com_PushEvent(event: *mut sysEvent_t) {
    if st().pushed_events.len() >= MAX_PUSHED_EVENTS {
        // don't print the warning constantly, or it can give time for
        // more...
        if !st().printed_warning {
            st().printed_warning = true;
            com_printf!(c!("WARNING: Com_PushEvent overflow\n"));
        }

        // the oldest event goes
        if let Some(ev) = st().pushed_events.pop_front() {
            if !ev.evPtr.is_null() {
                Z_Free(ev.evPtr);
            }
        }
    } else {
        st().printed_warning = false;
    }

    st().pushed_events.push_back(*event);
}

pub unsafe fn Com_GetEvent() -> sysEvent_t {
    if let Some(ev) = st().pushed_events.pop_front() {
        return ev;
    }
    Com_GetRealEvent()
}

pub unsafe fn Com_RunAndTimeServerPacket(ev_from: *mut netadr_t, buf: *mut msg_t) {
    let mut t1 = 0;

    if com_speeds.get().integer() != 0 {
        t1 = platform().milliseconds();
    }

    server().packet_event(*ev_from, buf);

    if com_speeds.get().integer() != 0 {
        let t2 = platform().milliseconds();
        let msec = t2 - t1;
        if com_speeds.get().integer() == 3 {
            com_printf!(c!("SV_PacketEvent time: %i\n"), msec);
        }
    }
}

/// Returns last event time
#[no_mangle]
pub unsafe extern "C" fn Com_EventLoop() -> c_int {
    let mut ev_from: netadr_t = std::mem::zeroed();
    let mut buf_data = [0u8; MAX_MSGLEN];
    let mut buf: msg_t = std::mem::zeroed();

    MSG_Init(&mut buf, buf_data.as_mut_ptr(), MAX_MSGLEN as c_int);

    loop {
        let ev = Com_GetEvent();

        // if no more events are available
        if ev.evType as c_int == SE_NONE {
            // manually send packet events for the loopback channel
            while NET_GetLoopPacket(NS_CLIENT, &mut ev_from, &mut buf) != 0 {
                client().packet_event(ev_from, &mut buf);
            }

            while NET_GetLoopPacket(NS_SERVER, &mut ev_from, &mut buf) != 0 {
                // if the server just shut down, flush the events
                if com_sv_running.get().integer() != 0 {
                    Com_RunAndTimeServerPacket(&mut ev_from, &mut buf);
                }
            }

            return ev.evTime;
        }

        match ev.evType as c_int {
            SE_NONE => {}
            SE_KEY => client().key_event(ev.evValue, ev.evValue2 != 0, ev.evTime as u32),
            SE_CHAR => client().char_event(ev.evValue),
            SE_MOUSE => client().mouse_event(ev.evValue, ev.evValue2, ev.evTime),
            SE_JOYSTICK_AXIS => client().joystick_event(ev.evValue, ev.evValue2, ev.evTime),
            SE_CONSOLE => {
                Cbuf_AddText(ev.evPtr as *const c_char);
                Cbuf_AddText(c!("\n"));
            }
            SE_PACKET => {
                // this cvar allows simulation of connections that drop a
                // lot of packets. Note that loopback connections don't go
                // through here at all.
                let dropped = com_dropsim.get().value() > 0.0
                    && q3shared::q_math::Q_random(&mut st().dropsim_seed) < com_dropsim.get().value();
                if !dropped {
                    ev_from = *(ev.evPtr as *const netadr_t);
                    buf.cursize = ev.evPtrLength - std::mem::size_of::<netadr_t>() as c_int;

                    // we must copy the contents of the message out, because
                    // the event buffers are only large enough to hold the
                    // exact payload, but channel messages need to be large
                    // enough to hold fragment reassembly
                    if buf.cursize as u32 > buf.maxsize as u32 {
                        com_printf!(c!("Com_EventLoop: oversize packet\n"));
                        // the C continues here, leaking the event's data
                        continue;
                    }
                    memcpy(
                        buf.data as *mut c_void,
                        (ev.evPtr as *const netadr_t).add(1) as *const c_void,
                        buf.cursize as usize,
                    );
                    if com_sv_running.get().integer() != 0 {
                        Com_RunAndTimeServerPacket(&mut ev_from, &mut buf);
                    } else {
                        client().packet_event(ev_from, &mut buf);
                    }
                }
            }
            t => com_error!(ERR_FATAL, c!("Com_EventLoop: bad event type %i"), t),
        }

        // free any block data
        if !ev.evPtr.is_null() {
            Z_Free(ev.evPtr);
        }
    }
}

/// Can be used for profiling
#[no_mangle]
pub unsafe extern "C" fn Com_Milliseconds() -> c_int {
    // get events and push them until we get a null event with the current
    // time
    loop {
        let mut ev = Com_GetRealEvent();
        if ev.evType as c_int != SE_NONE {
            Com_PushEvent(&mut ev);
        } else {
            return ev.evTime;
        }
    }
}

//============================================================================

/// Just throw a fatal error to test error shutdown procedures
unsafe extern "C" fn Com_Error_f() {
    if Cmd_Argc() > 1 {
        com_error!(ERR_DROP, c!("Testing drop error"));
    } else {
        com_error!(ERR_FATAL, c!("Testing fatal error"));
    }
}

/// Just freeze in place for a given number of seconds to test error
/// recovery
unsafe extern "C" fn Com_Freeze_f() {
    if Cmd_Argc() != 2 {
        com_printf!(c!("freeze <seconds>\n"));
        return;
    }
    let s = atof(Cmd_Argv(1)) as f32;

    let start = Com_Milliseconds();

    loop {
        let now = Com_Milliseconds();
        if (now - start) as f64 * 0.001 > s as f64 {
            break;
        }
    }
}

/// A way to force a bus error for development reasons (the C writes
/// through NULL)
unsafe extern "C" fn Com_Crash_f() {
    raise(11); // SIGSEGV
}

/// "<dir>/q3key" into fbuffer (sprintf in the C)
unsafe fn q3key_path(fbuffer: &mut [c_char; MAX_OSPATH], filename: *const c_char) {
    snprintf(fbuffer.as_mut_ptr(), MAX_OSPATH, c!("%s/q3key"), filename);
}

#[no_mangle]
pub unsafe extern "C" fn Com_ReadCDKey(filename: *const c_char) {
    let mut f: FileHandle = 0;
    let mut buffer = [0 as c_char; 33];
    let mut fbuffer = [0 as c_char; MAX_OSPATH];
    let key = addr_of_mut!(cl_cdkey) as *mut c_char;

    q3key_path(&mut fbuffer, filename);

    FS_SV_FOpenFileRead(fbuffer.as_ptr(), &mut f);
    if f == 0 {
        Q_strncpyz(key, c!("                "), 17);
        return;
    }

    FS_Read(buffer.as_mut_ptr() as *mut c_void, 16, f);
    FS_FCloseFile(f);

    if client().cd_key_validate(buffer.as_ptr(), null()) {
        Q_strncpyz(key, buffer.as_ptr(), 17);
    } else {
        Q_strncpyz(key, c!("                "), 17);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Com_AppendCDKey(filename: *const c_char) {
    let mut f: FileHandle = 0;
    let mut buffer = [0 as c_char; 33];
    let mut fbuffer = [0 as c_char; MAX_OSPATH];
    let key = (addr_of_mut!(cl_cdkey) as *mut c_char).add(16);

    q3key_path(&mut fbuffer, filename);

    FS_SV_FOpenFileRead(fbuffer.as_ptr(), &mut f);
    if f == 0 {
        Q_strncpyz(key, c!("                "), 17);
        return;
    }

    FS_Read(buffer.as_mut_ptr() as *mut c_void, 16, f);
    FS_FCloseFile(f);

    if client().cd_key_validate(buffer.as_ptr(), null()) {
        strcat(key, buffer.as_ptr());
    } else {
        Q_strncpyz(key, c!("                "), 17);
    }
}

unsafe fn com_write_cdkey(filename: *const c_char, ikey: *const c_char) {
    let mut fbuffer = [0 as c_char; MAX_OSPATH];
    let mut key = [0 as c_char; 17];

    q3key_path(&mut fbuffer, filename);

    Q_strncpyz(key.as_mut_ptr(), ikey, 17);

    if !client().cd_key_validate(key.as_ptr(), null()) {
        return;
    }

    let f = FS_SV_FOpenFileWrite(fbuffer.as_ptr());
    if f == 0 {
        com_printf!(c!("Couldn't write %s.\n"), filename);
        return;
    }

    FS_Write(key.as_ptr() as *const c_void, 16, f);

    fs_printf!(f, c!("%s"), c!("\n// generated by quake, do not modify\r\n"));
    fs_printf!(f, c!("%s"), c!("// Do not give this file to ANYONE.\r\n"));
    fs_printf!(
        f,
        c!("%s"),
        c!("// id Software and Activision will NOT ask you to send this file to them.\r\n"),
    );

    FS_FCloseFile(f);
}

unsafe extern "C" fn com_init_frame(command_line: *mut c_void) {
    com_init_body(command_line as *mut c_char);
}

#[no_mangle]
pub unsafe extern "C" fn Com_Init(command_line: *mut c_char) {
    if dedicated_build() {
        cl_cdkey = DEDICATED_CDKEY;
    }
    com_printf!(c!("%s %s %s\n"), c!("Q3 1.32b"), c!("linux-x86_64"), concat!(env!("Q3_BUILD_DATE"), "\0").as_ptr());

    if call_with_abortframe(addr_of_mut!(abortframe), com_init_frame, command_line as *mut c_void) != 0 {
        platform().error(c!("Error during initialization"));
    }
}

unsafe fn com_init_body(command_line: *mut c_char) {
    // do this before anything else decides to push events
    Com_InitPushEvent();

    Com_InitSmallZoneMemory();
    Cvar_Init();

    // prepare enough of the subsystems to handle cvar and command buffer
    // management
    Com_ParseCommandLine(command_line);

    Cbuf_Init();

    Com_InitZoneMemory();
    Cmd_Init();

    // override anything from the config files with command line args
    Com_StartupVariable(null());

    // get the developer cvar set as early as possible
    Com_StartupVariable(c!("developer"));

    // done early so bind command exists
    client().init_key_commands();

    FS_InitFilesystem();

    Cbuf_AddText(c!("exec default.cfg\n"));

    // skip the q3config.cfg if "safe" is on the command line
    if Com_SafeMode() == 0 {
        Cbuf_AddText(c!("exec q3config.cfg\n"));
    }

    Cbuf_AddText(c!("exec autoexec.cfg\n"));

    Cbuf_Execute();

    // override anything from the config files with command line args
    Com_StartupVariable(null());

    // get dedicated here for proper hunk megs initialization
    if dedicated_build() {
        com_dedicated.set(CvarRef::from_ptr(Cvar_Get(c!("dedicated"), c!("1"), CVAR_ROM)));
    } else {
        com_dedicated.set(CvarRef::from_ptr(Cvar_Get(c!("dedicated"), c!("0"), CVAR_LATCH)));
    }
    // allocate the stack based hunk allocator
    Com_InitHunkMemory();

    // if any archived cvars are modified after this, we will trigger a
    // writing of the config file
    cvar_modifiedFlags &= !CVAR_ARCHIVE;

    //
    // init commands and vars
    //
    com_maxfps.set(CvarRef::from_ptr(Cvar_Get(c!("com_maxfps"), c!("85"), CVAR_ARCHIVE)));
    com_blood.set(CvarRef::from_ptr(Cvar_Get(c!("com_blood"), c!("1"), CVAR_ARCHIVE)));

    com_developer.set(CvarRef::from_ptr(Cvar_Get(c!("developer"), c!("0"), CVAR_TEMP)));
    com_logfile.set(CvarRef::from_ptr(Cvar_Get(c!("logfile"), c!("0"), CVAR_TEMP)));

    com_timescale.set(CvarRef::from_ptr(Cvar_Get(c!("timescale"), c!("1"), CVAR_CHEAT | CVAR_SYSTEMINFO)));
    com_fixedtime.set(CvarRef::from_ptr(Cvar_Get(c!("fixedtime"), c!("0"), CVAR_CHEAT)));
    com_showtrace.set(CvarRef::from_ptr(Cvar_Get(c!("com_showtrace"), c!("0"), CVAR_CHEAT)));
    com_dropsim.set(CvarRef::from_ptr(Cvar_Get(c!("com_dropsim"), c!("0"), CVAR_CHEAT)));
    com_viewlog.set(CvarRef::from_ptr(Cvar_Get(c!("viewlog"), c!("0"), CVAR_CHEAT)));
    com_speeds.set(CvarRef::from_ptr(Cvar_Get(c!("com_speeds"), c!("0"), 0)));
    com_timedemo.set(CvarRef::from_ptr(Cvar_Get(c!("timedemo"), c!("0"), CVAR_CHEAT)));
    com_cameraMode.set(CvarRef::from_ptr(Cvar_Get(c!("com_cameraMode"), c!("0"), CVAR_CHEAT)));

    cl_paused.set(CvarRef::from_ptr(Cvar_Get(c!("cl_paused"), c!("0"), CVAR_ROM)));
    sv_paused.set(CvarRef::from_ptr(Cvar_Get(c!("sv_paused"), c!("0"), CVAR_ROM)));
    com_sv_running.set(CvarRef::from_ptr(Cvar_Get(c!("sv_running"), c!("0"), CVAR_ROM)));
    com_cl_running.set(CvarRef::from_ptr(Cvar_Get(c!("cl_running"), c!("0"), CVAR_ROM)));
    com_buildScript.set(CvarRef::from_ptr(Cvar_Get(c!("com_buildScript"), c!("0"), 0)));

    com_introPlayed.set(CvarRef::from_ptr(Cvar_Get(c!("com_introplayed"), c!("0"), CVAR_ARCHIVE)));

    if com_dedicated.get().integer() != 0 && com_viewlog.get().integer() == 0 {
        Cvar_Set(c!("viewlog"), c!("1"));
    }

    if com_developer.try_get().is_some_and(|c| c.integer() != 0) {
        Cmd_AddCommand(c!("error"), Some(Com_Error_f));
        Cmd_AddCommand(c!("crash"), Some(Com_Crash_f));
        Cmd_AddCommand(c!("freeze"), Some(Com_Freeze_f));
    }
    Cmd_AddCommand(c!("quit"), Some(Com_Quit_f));
    Cmd_AddCommand(c!("changeVectors"), Some(MSG_ReportChangeVectors_f));
    Cmd_AddCommand(c!("writeconfig"), Some(Com_WriteConfig_f));

    let s = va!(c!("%s"), VERSION_LINE.as_ptr() as *const c_char);
    com_version.set(CvarRef::from_ptr(Cvar_Get(c!("version"), s, CVAR_ROM | CVAR_SERVERINFO)));

    platform().init();
    Netchan_Init(Com_Milliseconds() & 0xffff); // pick a port value that should be nice and random
    VM_Init();
    server().init();

    com_dedicated.get().set_modified(false);
    if com_dedicated.get().integer() == 0 {
        client().init();
        platform().show_console(com_viewlog.get().integer(), false);
    }

    // set com_frameTime so that if a map is started on the command line it
    // will still be able to count on com_frameTime being random enough for
    // a serverid
    com_frameTime = Com_Milliseconds();

    // add + commands from command line
    if Com_AddStartupCommands() == 0 {
        // if the user didn't give any commands, run default action
        if com_dedicated.get().integer() == 0 {
            Cbuf_AddText(c!("cinematic idlogo.RoQ\n"));
            if com_introPlayed.get().integer() == 0 {
                Cvar_Set(com_introPlayed.get().name().as_ptr(), c!("1"));
                Cvar_Set(c!("nextmap"), c!("cinematic intro.RoQ"));
            }
        }
    }

    // start in full screen ui mode
    Cvar_Set(c!("r_uiFullScreen"), c!("1"));

    client().start_hunk_users();

    // make sure single player is off by default
    Cvar_Set(c!("ui_singlePlayerActive"), c!("0"));

    com_fullyInitialized = 1;
    com_printf!(c!("--- Common Initialization Complete ---\n"));
}

//==================================================================

pub unsafe fn Com_WriteConfigToFile(filename: *const c_char) {
    let f = FS_FOpenFileWrite(filename);
    if f == 0 {
        com_printf!(c!("Couldn't write %s.\n"), filename);
        return;
    }

    fs_printf!(f, c!("%s"), c!("// generated by quake, do not modify\n"));
    client().key_write_bindings(f);
    Cvar_WriteVariables(f);
    FS_FCloseFile(f);
}

/// Writes key bindings and archived cvars to config file if modified
pub unsafe fn Com_WriteConfiguration() {
    // if we are quiting without fully initializing, make sure we don't
    // write out anything
    if com_fullyInitialized == 0 {
        return;
    }

    if cvar_modifiedFlags & CVAR_ARCHIVE == 0 {
        return;
    }
    cvar_modifiedFlags &= !CVAR_ARCHIVE;

    Com_WriteConfigToFile(c!("q3config.cfg"));

    if !dedicated_build() {
        let fs = CvarRef::from_ptr(Cvar_Get(c!("fs_game"), c!(""), CVAR_INIT | CVAR_SYSTEMINFO));
        let key = addr_of!(cl_cdkey) as *const c_char;
        if let Some(fs) = fs.filter(|fs| client().ui_uses_unique_cd_key() && *fs.string_ptr() != 0) {
            com_write_cdkey(fs.string_ptr(), key.add(16));
        } else {
            com_write_cdkey(c!("baseq3"), key);
        }
    }
}

/// Write the config file to a specific name
pub unsafe extern "C" fn Com_WriteConfig_f() {
    let mut filename = [0 as c_char; MAX_QPATH];

    if Cmd_Argc() != 2 {
        com_printf!(c!("Usage: writeconfig <filename>\n"));
        return;
    }

    Q_strncpyz(filename.as_mut_ptr(), Cmd_Argv(1), MAX_QPATH as c_int);
    COM_DefaultExtension(filename.as_mut_ptr(), MAX_QPATH as c_int, c!(".cfg"));
    com_printf!(c!("Writing %s.\n"), filename.as_ptr());
    Com_WriteConfigToFile(filename.as_ptr());
}

pub unsafe fn Com_ModifyMsec(mut msec: c_int) -> c_int {
    // modify time for debugging values
    if com_fixedtime.get().integer() != 0 {
        msec = com_fixedtime.get().integer();
    } else if com_timescale.get().value() != 0.0 || com_cameraMode.get().integer() != 0 {
        msec = c_ftoi(msec as f32 * com_timescale.get().value());
    }

    // don't let it scale below 1 msec
    if msec < 1 && com_timescale.get().value() != 0.0 {
        msec = 1;
    }

    let clamp_time = if com_dedicated.get().integer() != 0 {
        // dedicated servers don't want to clamp for a much longer period,
        // because it would mess up all the client's views of time.
        if msec > 500 {
            com_printf!(c!("Hitch warning: %i msec frame time\n"), msec);
        }
        5000
    } else if com_sv_running.get().integer() == 0 {
        // clients of remote servers do not want to clamp time, because it
        // would skew their view of the server's time temporarily
        5000
    } else {
        // for local single player gaming we may want to clamp the time to
        // prevent players from flying off edges when something hitches.
        200
    };

    if msec > clamp_time {
        msec = clamp_time;
    }

    msec
}

unsafe extern "C" fn com_frame_frame(_: *mut c_void) {
    com_frame_body();
}

#[no_mangle]
pub unsafe extern "C" fn Com_Frame() {
    // returns 1 when an ERR_DROP was thrown
    call_with_abortframe(addr_of_mut!(abortframe), com_frame_frame, null_mut());
}

unsafe fn com_frame_body() {
    let mut time_before_first_events = 0;
    let mut time_before_server = 0;
    let mut time_before_events = 0;
    let mut time_before_client = 0;
    let mut time_after = 0;

    // write config file if anything changed
    Com_WriteConfiguration();

    // if "viewlog" has been modified, show or hide the log console
    if com_viewlog.get().modified() {
        if com_dedicated.get().value() == 0.0 {
            platform().show_console(com_viewlog.get().integer(), false);
        }
        com_viewlog.get().set_modified(false);
    }

    //
    // main event loop
    //
    if com_speeds.get().integer() != 0 {
        time_before_first_events = platform().milliseconds();
    }

    // we may want to spin here if things are going too fast
    let min_msec = if com_dedicated.get().integer() == 0 && com_maxfps.get().integer() > 0 && com_timedemo.get().integer() == 0 {
        1000 / com_maxfps.get().integer()
    } else {
        1
    };
    let mut msec;
    loop {
        com_frameTime = Com_EventLoop();
        let c = st();
        if c.frame_last_time > com_frameTime {
            c.frame_last_time = com_frameTime; // possible on first frame
        }
        msec = com_frameTime - c.frame_last_time;
        if msec >= min_msec {
            break;
        }
    }
    Cbuf_Execute();

    st().frame_last_time = com_frameTime;

    // mess with msec if needed
    com_frameMsec = msec;
    msec = Com_ModifyMsec(msec);

    //
    // server side
    //
    if com_speeds.get().integer() != 0 {
        time_before_server = platform().milliseconds();
    }

    server().frame(msec);

    // if "dedicated" has been modified, start up or shut down the client
    // system. Do this after the server may have started, but before the
    // client tries to auto-connect
    if com_dedicated.get().modified() {
        // get the latched value
        Cvar_Get(c!("dedicated"), c!("0"), 0);
        com_dedicated.get().set_modified(false);
        if com_dedicated.get().integer() == 0 {
            client().init();
            platform().show_console(com_viewlog.get().integer(), false);
        } else {
            client().shutdown();
            platform().show_console(1, true);
        }
    }

    //
    // client system
    //
    if com_dedicated.get().integer() == 0 {
        // run event loop a second time to get server to client packets
        // without a frame of latency
        if com_speeds.get().integer() != 0 {
            time_before_events = platform().milliseconds();
        }
        Com_EventLoop();
        Cbuf_Execute();

        // client side
        if com_speeds.get().integer() != 0 {
            time_before_client = platform().milliseconds();
        }

        client().frame(msec);

        if com_speeds.get().integer() != 0 {
            time_after = platform().milliseconds();
        }
    }

    //
    // report timing information
    //
    if com_speeds.get().integer() != 0 {
        let all = time_after - time_before_server;
        let mut sv = time_before_events - time_before_server;
        let ev = time_before_server - time_before_first_events + time_before_client - time_before_events;
        let mut cl = time_after - time_before_client;
        sv -= time_game;
        cl -= time_frontend + time_backend;

        com_printf!(
            c!("frame:%i all:%3i sv:%3i ev:%3i cl:%3i gm:%3i rf:%3i bk:%3i\n"),
            st().frame_number,
            all,
            sv,
            ev,
            cl,
            time_game,
            time_frontend,
            time_backend,
        );
    }

    //
    // trace optimization tracking
    //
    if com_showtrace.get().integer() != 0 {
        use crate::cm::load::{c_brush_traces, c_patch_traces, c_pointcontents, c_traces};
        com_printf!(
            c!("%4i traces  (%ib %ip) %4i points\n"),
            c_traces,
            c_brush_traces,
            c_patch_traces,
            c_pointcontents,
        );
        c_traces = 0;
        c_brush_traces = 0;
        c_patch_traces = 0;
        c_pointcontents = 0;
    }

    st().frame_number += 1;
}

#[no_mangle]
pub unsafe extern "C" fn Com_Shutdown() {
    let logfile = st().logfile;
    if logfile != 0 {
        FS_FCloseFile(logfile);
        st().logfile = 0;
    }
}

/*
===========================================
command line completion
===========================================
*/

#[no_mangle]
pub unsafe extern "C" fn Field_Clear(edit: *mut field_t) {
    memset((*edit).buffer.as_mut_ptr() as *mut c_void, 0, MAX_EDIT_LINE);
    (*edit).cursor = 0;
    (*edit).scroll = 0;
}

unsafe extern "C" fn find_matches(s: *const c_char) {
    let c = st();
    if Q_stricmpn(s, c.completion_string, strlen(c.completion_string) as c_int) != 0 {
        return;
    }
    c.match_count += 1;
    let shortest = c.shortest_match.as_mut_ptr();
    if c.match_count == 1 {
        Q_strncpyz(shortest, s, MAX_TOKEN_CHARS as c_int);
        return;
    }

    // cut shortestMatch to the amount common with s
    let mut i = 0;
    while *s.add(i) != 0 {
        if tolower(*shortest.add(i) as c_int) != tolower(*s.add(i) as c_int) {
            *shortest.add(i) = 0;
        }
        i += 1;
    }
}

unsafe extern "C" fn print_matches(s: *const c_char) {
    let shortest = st().shortest_match.as_ptr();
    if Q_stricmpn(s, shortest, strlen(shortest) as c_int) == 0 {
        com_printf!(c!("    %s\n"), s);
    }
}

unsafe fn key_concat_args() {
    let buf = (*st().completion_field).buffer.as_mut_ptr();
    let size = MAX_EDIT_LINE as c_int;
    for i in 1..Cmd_Argc() {
        Q_strcat(buf, size, c!(" "));
        let mut arg = Cmd_Argv(i);
        while *arg != 0 {
            if *arg == b' ' as c_char {
                Q_strcat(buf, size, c!("\""));
                break;
            }
            arg = arg.add(1);
        }
        Q_strcat(buf, size, Cmd_Argv(i));
        if *arg == b' ' as c_char {
            Q_strcat(buf, size, c!("\""));
        }
    }
}

unsafe fn concat_remaining(src: *const c_char, start: *const c_char) {
    let mut str_ = strstr(src, start);
    if str_.is_null() {
        key_concat_args();
        return;
    }

    str_ = str_.add(strlen(start));
    Q_strcat((*st().completion_field).buffer.as_mut_ptr(), MAX_EDIT_LINE as c_int, str_);
}

/// perform Tab expansion
#[no_mangle]
pub unsafe extern "C" fn Field_CompleteCommand(field: *mut field_t) {
    st().completion_field = field;
    let buf = (*field).buffer.as_mut_ptr();
    let shortest = st().shortest_match.as_ptr();

    // only look at the first token for completion purposes
    Cmd_TokenizeString(buf);

    let mut completion_string: *const c_char = Cmd_Argv(0);
    if *completion_string == b'\\' as c_char || *completion_string == b'/' as c_char {
        completion_string = completion_string.add(1);
    }
    let c = st();
    c.completion_string = completion_string;
    c.match_count = 0;
    c.shortest_match[0] = 0;

    if strlen(completion_string) == 0 {
        return;
    }

    Cmd_CommandCompletion(Some(find_matches));
    Cvar_CommandCompletion(Some(find_matches));

    let match_count = st().match_count;
    if match_count == 0 {
        return; // no matches
    }

    let temp: field_t = *field;

    if match_count == 1 {
        com_sprintf!(buf, MAX_EDIT_LINE as c_int, c!("\\%s"), shortest);
        if Cmd_Argc() == 1 {
            Q_strcat(buf, MAX_EDIT_LINE as c_int, c!(" "));
        } else {
            concat_remaining(temp.buffer.as_ptr(), completion_string);
        }
        (*field).cursor = strlen(buf) as c_int;
        return;
    }

    // multiple matches, complete to shortest
    com_sprintf!(buf, MAX_EDIT_LINE as c_int, c!("\\%s"), shortest);
    (*field).cursor = strlen(buf) as c_int;
    concat_remaining(temp.buffer.as_ptr(), completion_string);

    com_printf!(c!("]%s\n"), buf);

    // run through again, printing matches
    Cmd_CommandCompletion(Some(print_matches));
    Cvar_CommandCompletion(Some(print_matches));
}

#[allow(dead_code)]
const _: (&str, &str) = (Q3_VERSION, CPUSTRING);

//==============================================================================
// For the differential tests (q3ref's shim_rust.c calls these; built with
// the test-hooks feature): the zones and the hunk without the cvars and commands Com_Init* register, so the
// tests' cvar and command lists stay as the C reference's.

/// Allocates the main and small zones and a hunk of the given sizes, once.
#[cfg(any(test, feature = "test-hooks"))]
#[no_mangle]
pub unsafe extern "C" fn Com_InitMemoryForTests(zone_bytes: c_int, small_zone_bytes: c_int, hunk_bytes: c_int) {
    if !mainzone.is_null() {
        return;
    }
    s_smallZoneTotal = small_zone_bytes;
    smallzone = calloc(s_smallZoneTotal as usize, 1) as *mut memzone_t;
    Z_ClearZone(smallzone, s_smallZoneTotal);
    s_zoneTotal = zone_bytes;
    mainzone = calloc(s_zoneTotal as usize, 1) as *mut memzone_t;
    Z_ClearZone(mainzone, s_zoneTotal);
    s_hunkTotal = hunk_bytes;
    s_hunkData = calloc((s_hunkTotal + 31) as usize, 1) as *mut u8;
    s_hunkData = ((s_hunkData as usize + 31) & !31) as *mut u8;
    Hunk_ClearForTests();
}

/// Hunk_Clear without the module shutdowns and the message, and with the
/// high bank permanent (as after a bank swap), so h_high allocations come
/// from the top down as in the C reference's test hunk.
#[cfg(any(test, feature = "test-hooks"))]
#[no_mangle]
pub unsafe extern "C" fn Hunk_ClearForTests() {
    hunk_low = HUNK_USED_ZERO;
    hunk_high = HUNK_USED_ZERO;
    hunk_permanent = addr_of_mut!(hunk_high);
    hunk_temp = addr_of_mut!(hunk_low);
}
