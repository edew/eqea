//! unix_main.c: the entry point, the tty console (line editing and
//! history), the system error and print paths, the background file
//! streaming stubs and the event queue. (No Sys_LoadDll/Sys_UnloadDll: the
//! native game modules are linked into the executable, qcommon's VM_Create.)
//!
//! `main` is exported only with the `main` feature (the test harness has its
//! own); [`sys_main`] is its body.
//!
//! Not here: `refexport_t re`, a tentative definition the C shares with
//! cl_main.c's (-fcommon merges them); cl_main.c owns it, and q3ded never
//! uses it.
//!
//! Found in the C (undefined behaviour, stopped at the bound here):
//! - Sys_ConsoleInput (tty mode) appends typed characters to `tty_con.buffer`
//!   with no bound: the 256th character leaves the line without its NUL
//!   (the strcpy on Enter then reads past it) and the 257th writes past the
//!   buffer. Here a character is dropped (not stored, not echoed) once the
//!   line holds `MAX_EDIT_LINE - 1` characters.
//! - Sys_ConsoleInput reads `key` after a `read` that returned 0 (end of
//!   file on stdin: the terminal went away), when nothing was stored in it.
//!   Here a 0 from that first read returns NULL, as no input does.
//! - The tab completion clean-up moves `buffer[i + 1]` for `i` up to the
//!   line's length, reading `buffer[256]` when the line is 255 characters
//!   long; here the byte past the buffer reads as 0, and the line's length
//!   is taken with `strnlen(buffer, MAX_EDIT_LINE)`.
//! - Sys_Error `vsprintf`s into a 1024-byte buffer; here
//!   `snprintf` truncates at 1023 characters.
//!
//! Changed: Sys_Exit is `exit` in every build (the C `_exit`ed in release
//! builds, skipping atexit handlers). The C ignored SIGTTIN and SIGTTOU so a
//! background job reading or setting up its terminal was not stopped; here
//! a background job's terminal is not read at all (no tty console, no
//! stdin commands).

use q3shared::cvar::CvarCell;
use q3shared::global::{Entered, Global};
use std::collections::VecDeque;
use std::ffi::{c_int, CStr, CString};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;

use rustix::fs::OFlags;
use rustix::stdio::{stdin, stdout};
use rustix::termios::{InputModes, LocalModes, OptionalActions, SpecialCodeIndex, Termios};

use crate::engine::*;
use crate::sys::*;
use crate::unix_net::{NET_Init, Sys_GetPacket};
use crate::unix_shared::{Sys_GetCurrentUser, Sys_Milliseconds};

/// Set or clear O_NONBLOCK (the C's FNDELAY) on stdin
fn stdin_nonblocking(on: bool) {
    if let Ok(fl) = rustix::fs::fcntl_getfl(stdin()) {
        let fl = if on { fl | OFlags::NONBLOCK } else { fl - OFlags::NONBLOCK };
        let _ = rustix::fs::fcntl_setfl(stdin(), fl);
    }
}

/// write(2) to stdout, unbuffered (the tty line's echo)
fn write_out(bytes: &[u8]) {
    let _ = rustix::io::write(stdout(), bytes);
}

/// read(2) from stdin: the count, 0 at end of file, -1 on an error (EAGAIN:
/// stdin is non-blocking)
fn read_in(buf: &mut [u8]) -> isize {
    rustix::io::read(stdin(), buf).map_or(-1, |n| n as isize)
}

// =============================================================
// tty console variables
// =============================================================

// enable/disabled tty input mode
// NOTE TTimo this is used during startup, cannot be changed during run
pub static ttycon: CvarCell = CvarCell::new();
pub const TTY_HISTORY: usize = 32;

const FIELD0: field_t = field_t { cursor: 0, scroll: 0, widthInChars: 0, buffer: [0; MAX_EDIT_LINE as usize] };

/// unix_main.c's console state: stdin, the tty console's mode and line,
/// and its history.
pub(crate) struct Tty {
    stdin_active: bool,
    /// general flag to tell about tty console mode
    ttycon_on: bool,
    /// when printing general stuff to stdout stderr (Sys_Printf) we need
    /// to disable the tty console stuff; this increments so we can
    /// recursively disable
    ttycon_hide: c_int,
    /// some key codes that the terminal may be using
    tty_erase: c_int,
    tty_eof: c_int,
    /// the terminal's settings before the tty console changed them
    tty_tc: Option<Termios>,
    tty_con: field_t,
    /// history (a bit duplicate of the graphical console history, but
    /// safer and faster to write our own here), newest first
    edit_lines: [field_t; TTY_HISTORY],
    hist_current: c_int,
    hist_count: c_int,
}

q3shared::platform_global!(static TTY: Tty = Tty {
    stdin_active: true,
    ttycon_on: false,
    ttycon_hide: 0,
    tty_erase: 0,
    tty_eof: 0,
    tty_tc: None,
    tty_con: FIELD0,
    edit_lines: [FIELD0; TTY_HISTORY],
    hist_current: -1,
    hist_count: 0,
};);

/// The console state, entered. Printing (Sys_Print, from anywhere) hides
/// and shows the tty line, so no guard lasts across a print or a command
/// completion.
fn tty() -> Entered<'static, Tty> {
    TTY.enter()
}

/// Whether stdin may still have commands (not at its end, not a background
/// job's)
pub(crate) fn stdin_active() -> bool {
    tty().stdin_active
}

// =======================================================================
// General routines
// =======================================================================

/// Restart the input subsystem
pub fn Sys_In_Restart_f() -> q3shared::error::ComResult<()> {
    qcommon::host::devices().in_shutdown();
    qcommon::host::devices().in_init();
    Ok(())
}

// =============================================================
// tty console routines
// NOTE: if the user is editing a line when something gets printed to the early console then it won't look good
//   so we provide tty_Clear and tty_Show to be called before and after a stdout or stderr output
// =============================================================

/// flush stdin, I suspect some terminals are sending a LOT of shit
///
/// Reads until nothing is left: -1 (EAGAIN, stdin is non-blocking) or 0
/// (end of file). The C stopped only at -1, so a closed stdin looped for
/// ever.
pub fn tty_FlushIn() {
    while read_in(&mut [0]) > 0 {}
}

/// do a backspace
/// TTimo NOTE: it seems on some terminals just sending '\b' is not enough
///   so for now, in any case we send "\b \b" .. yeah well ..
pub fn tty_Back() {
    write_out(b"\x08 \x08");
}

/// `assert(e)`: on in debug builds (no NDEBUG), as in the C
#[inline]
fn c_assert(e: bool, what: &str) {
    if cfg!(debug_assertions) && !e {
        eprintln!("Assertion `{what}' failed.");
        std::process::abort();
    }
}

/// clear the display of the line currently edited
/// bring cursor back to beginning of line
fn tty_Hide(t: &mut Tty) {
    c_assert(t.ttycon_on, "ttycon_on");
    if t.ttycon_hide != 0 {
        t.ttycon_hide += 1;
        return;
    }
    for _i in 0..t.tty_con.cursor.max(0) {
        tty_Back();
    }
    t.ttycon_hide += 1;
}

/// show the current line
/// FIXME TTimo need to position the cursor if needed??
fn tty_Show(t: &mut Tty) {
    c_assert(t.ttycon_on, "ttycon_on");
    c_assert(t.ttycon_hide > 0, "ttycon_hide>0");
    t.ttycon_hide -= 1;
    if t.ttycon_hide == 0 && t.tty_con.cursor != 0 {
        let line: Vec<u8> = t.tty_con.buffer[..t.tty_con.cursor as usize].iter().map(|&c| c as u8).collect();
        write_out(&line);
    }
}

/// never exit without calling this, or your terminal will be left in a pretty bad state
pub fn Sys_ConsoleInputShutdown() {
    if tty().ttycon_on {
        com_print("Shutdown tty console\n");
        if let Some(tc) = &tty().tty_tc {
            let _ = rustix::termios::tcsetattr(stdin(), OptionalActions::Drain, tc);
        }
    }
}

fn hist_asserts(t: &Tty) {
    c_assert(t.hist_count <= TTY_HISTORY as c_int, "hist_count <= TTY_HISTORY");
    c_assert(t.hist_count >= 0, "hist_count >= 0");
    c_assert(t.hist_current >= -1, "hist_current >= -1");
    c_assert(t.hist_current <= t.hist_count, "hist_current <= hist_count");
}

fn Hist_Add(t: &mut Tty) {
    hist_asserts(t);
    // make some room
    let mut i = TTY_HISTORY - 1;
    while i > 0 {
        t.edit_lines[i] = t.edit_lines[i - 1];
        i -= 1;
    }
    t.edit_lines[0] = t.tty_con;
    if t.hist_count < TTY_HISTORY as c_int {
        t.hist_count += 1;
    }
    t.hist_current = -1; // re-init
}

fn Hist_Prev(t: &mut Tty) -> Option<field_t> {
    hist_asserts(t);
    let hist_prev = t.hist_current + 1;
    if hist_prev >= t.hist_count {
        return None;
    }
    t.hist_current += 1;
    Some(t.edit_lines[t.hist_current as usize])
}

fn Hist_Next(t: &mut Tty) -> Option<field_t> {
    hist_asserts(t);
    if t.hist_current >= 0 {
        t.hist_current -= 1;
    }
    if t.hist_current == -1 {
        return None;
    }
    Some(t.edit_lines[t.hist_current as usize])
}

// =============================================================
// general sys routines
// =============================================================

/// single exit point
pub fn Sys_Exit(ex: c_int) -> ! {
    Sys_ConsoleInputShutdown();

    // Give me a backtrace on error exits (debug builds).
    c_assert(ex == 0, "ex == 0");
    std::process::exit(ex);
}

pub fn Sys_Quit() -> ! {
    stdin_nonblocking(false);
    Sys_Exit(0);
}

pub fn Sys_Init() {
    Cmd_AddCommand(c"in_restart", Sys_In_Restart_f);

    // linux, neither i386, alpha nor sparc
    Cvar_Set(c"arch", c"linux unknown");

    Cvar_Set(c"username", Sys_GetCurrentUser());

    qcommon::host::devices().in_init();
}

/// Sys_Error: the message is cut to the C's 1024-byte buffer
pub fn Sys_Error(msg: &CStr) -> ! {
    // change stdin to non blocking
    // NOTE TTimo not sure how well that goes with tty console mode
    stdin_nonblocking(false);

    // don't bother do a show on this one heh
    {
        let mut t = tty();
        if t.ttycon_on {
            tty_Hide(&mut t);
        }
    }


    let msg = msg.to_bytes();
    let msg = &msg[..msg.len().min(1023)];
    let _ = std::io::stderr().write_all(&[b"Sys_Error: ", msg, b"\n"].concat());

    Sys_Exit(1); // bk010104 - use single exit point.
}

/// initialize the console input (tty mode if wanted and possible)
pub fn Sys_ConsoleInputInit() {
    // TTimo
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=390
    // ttycon 0 or 1, if the process is backgrounded (running non interactively)
    // then SIGTTIN or SIGTOU is emitted, if not catched, turns into a SIGSTP
    // (the C ignored both; here a background job leaves its terminal alone)
    let background = rustix::termios::isatty(stdin())
        && rustix::termios::tcgetpgrp(stdin()).ok() != Some(rustix::process::getpgrp());

    // FIXME TTimo initialize this in Sys_Init or something?
    ttycon.set(Some(Cvar_Get(c"ttycon", c"1", 0)));
    if background {
        com_print("stdin is a background job's tty, console input off\n");
        Cvar_Set(c"ttycon", c"0");
        let mut t = tty();
        t.ttycon_on = false;
        t.stdin_active = false;
        return;
    }
    if ttycon.try_get().is_some_and(|c| c.value() != 0.0) {
        let Ok(saved) = rustix::termios::tcgetattr(stdin()) else {
            com_print("stdin is not a tty, tty console mode failed\n");
            Cvar_Set(c"ttycon", c"0");
            tty().ttycon_on = false;
            return;
        };
        com_print("Started tty console (use +set ttycon 0 to disable)\n");
        let mut t = tty();
        Field_Clear(&mut t.tty_con);
        t.tty_erase = saved.special_codes[SpecialCodeIndex::VERASE] as c_int;
        t.tty_eof = saved.special_codes[SpecialCodeIndex::VEOF] as c_int;
        let mut tc = saved.clone();
        t.tty_tc = Some(saved);
        /*
         ECHO: don't echo input characters
         ICANON: enable canonical mode.  This  enables  the  special
                  characters  EOF,  EOL,  EOL2, ERASE, KILL, REPRINT,
                  STATUS, and WERASE, and buffers by lines.
         ISIG: when any of the characters  INTR,  QUIT,  SUSP,  or
                  DSUSP are received, generate the corresponding signal
        */
        tc.local_modes -= LocalModes::ECHO | LocalModes::ICANON;
        /*
        ISTRIP strip off bit 8
        INPCK enable input parity checking
        */
        tc.input_modes -= InputModes::ISTRIP | InputModes::INPCK;
        tc.special_codes[SpecialCodeIndex::VMIN] = 1;
        tc.special_codes[SpecialCodeIndex::VTIME] = 0;
        let _ = rustix::termios::tcsetattr(stdin(), OptionalActions::Drain, &tc);
        t.ttycon_on = true;
    } else {
        tty().ttycon_on = false;
    }
}

#[inline]
fn read_key(key: &mut u8) -> isize {
    let mut b = [0u8];
    let n = read_in(&mut b);
    if n > 0 {
        *key = b[0];
    }
    n
}

/// The line `buf` holds (NUL-terminated within its array)
fn line_of(buf: &[std::ffi::c_char]) -> CString {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len() - 1);
    CString::new(buf[..n].iter().map(|&c| c as u8).collect::<Vec<u8>>()).unwrap_or_default()
}

pub fn Sys_ConsoleInput() -> Option<CString> {
    let mut avail: isize;
    let mut key: u8 = 0;

    if ttycon.try_get().is_some_and(|c| c.value() != 0.0) {
        avail = read_key(&mut key);
        if avail == 0 {
            // end of file: the C would go on with key unset
            return None;
        }
        if avail != -1 {
            let mut t = tty();
            // we have something
            // backspace?
            // NOTE TTimo testing a lot of values .. seems it's the only way to get it to work everywhere
            if key as c_int == t.tty_erase || key == 127 || key == 8 {
                if t.tty_con.cursor > 0 {
                    t.tty_con.cursor -= 1;
                    let c = t.tty_con.cursor as usize;
                    t.tty_con.buffer[c] = 0;
                    tty_Back();
                }
                return None;
            }
            // check if this is a control char
            if key != 0 && key < b' ' {
                if key == b'\n' {
                    // push it in history
                    Hist_Add(&mut t);
                    let text = line_of(&t.tty_con.buffer);
                    Field_Clear(&mut t.tty_con);
                    write_out(b"\n");
                    return Some(text);
                }
                if key == b'\t' {
                    tty_Hide(&mut t);
                    // Field_CompleteCommand prints the matches: not under the guard
                    let mut line = t.tty_con;
                    drop(t);
                    Field_CompleteCommand(&mut line);
                    let mut t = tty();
                    t.tty_con = line;
                    // Field_CompleteCommand does weird things to the string, do a cleanup
                    //   it adds a '\' at the beginning of the string
                    //   cursor doesn't reflect actual length of the string that's sent back
                    let buffer = &mut t.tty_con.buffer;
                    let cursor = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len()) as c_int;
                    t.tty_con.cursor = cursor;
                    if cursor > 0 && t.tty_con.buffer[0] == b'\\' as std::ffi::c_char {
                        let mut i = 0;
                        while i <= t.tty_con.cursor {
                            // the byte past the buffer (C: undefined) reads as 0
                            t.tty_con.buffer[i as usize] = if (i + 1) < MAX_EDIT_LINE as c_int {
                                t.tty_con.buffer[i as usize + 1]
                            } else {
                                0
                            };
                            i += 1;
                        }
                        t.tty_con.cursor -= 1;
                    }
                    tty_Show(&mut t);
                    return None;
                }
                let erase = t.tty_erase;
                drop(t);
                avail = read_key(&mut key);
                if avail != -1 {
                    // VT 100 keys
                    if key == b'[' || key == b'O' {
                        avail = read_key(&mut key);
                        if avail != -1 {
                            match key {
                                b'A' => {
                                    let mut t = tty();
                                    if let Some(history) = Hist_Prev(&mut t) {
                                        tty_Hide(&mut t);
                                        t.tty_con = history;
                                        tty_Show(&mut t);
                                    }
                                    drop(t);
                                    tty_FlushIn();
                                    return None;
                                }
                                b'B' => {
                                    let mut t = tty();
                                    let history = Hist_Next(&mut t);
                                    tty_Hide(&mut t);
                                    match history {
                                        Some(h) => t.tty_con = h,
                                        None => Field_Clear(&mut t.tty_con),
                                    }
                                    tty_Show(&mut t);
                                    drop(t);
                                    tty_FlushIn();
                                    return None;
                                }
                                b'C' => return None,
                                b'D' => return None,
                                _ => {}
                            }
                        }
                    }
                }
                com_dprint(&format!("droping ISCTL sequence: {}, tty_erase: {}\n", key as std::ffi::c_char as c_int, erase));
                tty_FlushIn();
                return None;
            }
            // the line is full (C: written past the buffer)
            if t.tty_con.cursor >= MAX_EDIT_LINE as c_int - 1 {
                return None;
            }
            // push regular character
            let c = t.tty_con.cursor as usize;
            t.tty_con.buffer[c] = key as std::ffi::c_char;
            t.tty_con.cursor += 1;
            // print the current line (this is differential)
            write_out(&[key]);
        }
        None
    } else {
        if com_dedicated().try_get().is_none_or(|c| c.value() == 0.0) {
            return None;
        }

        if !tty().stdin_active {
            return None;
        }

        // ready to read, or at its end (select's "readable")
        let fd = stdin();
        let mut fds = [rustix::event::PollFd::new(&fd, rustix::event::PollFlags::IN)];
        let zero = rustix::event::Timespec { tv_sec: 0, tv_nsec: 0 };
        if rustix::event::poll(&mut fds, Some(&zero)).is_err() || fds[0].revents().is_empty() {
            return None;
        }

        let mut text = [0u8; 256];
        let len = read_in(&mut text);
        if len == 0 {
            // eof!
            tty().stdin_active = false;
            return None;
        }

        if len < 1 {
            return None;
        }
        // rip off the /n and terminate
        let text = &text[..len as usize - 1];
        let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        Some(CString::new(&text[..end]).unwrap_or_default())
    }
}

/*****************************************************************************/

/*
========================================================================

EVENT LOOP

========================================================================
*/

// bk000306: upped this from 64
pub const MAX_QUED_EVENTS: usize = 256;

/// The event queue (eventQue, oldest first).
q3shared::platform_global!(static EVENTS: VecDeque<sysEvent_t> = VecDeque::new(););

/// The packet buffer (the C's `packet_received`), held for one receive.
q3shared::platform_global!(static PACKET_RECEIVED: Vec<u8> = Vec::new(););

/// A time of 0 will get the current time
/// `ptr` is the event's data (a console line with its NUL, or a packet
/// behind its sender's address), or empty.
pub fn Sys_QueEvent(mut time: c_int, type_: sysEventType_t, value: c_int, value2: c_int, ptr: Vec<u8>) {
    // bk000305 - was missing
    // (the queue is not held across the print, which comes back here
    // only through the tty, not the queue)
    let overflow = {
        let mut q = EVENTS.enter();
        // we are discarding an event
        q.len() >= MAX_QUED_EVENTS && q.pop_front().is_some()
    };
    if overflow {
        com_print("Sys_QueEvent: overflow\n");
    }

    if time == 0 {
        time = Sys_Milliseconds();
    }

    EVENTS.enter().push_back(sysEvent_t {
        evTime: time,
        evType: type_,
        evValue: value,
        evValue2: value2,
        evPtrLength: ptr.len() as c_int,
        evPtr: ptr,
    });
}

pub fn Sys_GetEvent() -> sysEvent_t {
    // return if we have data
    if let Some(ev) = EVENTS.enter().pop_front() {
        return ev;
    }

    // pump the message loop
    // in vga this calls KBD_Update, under X, it calls GetEvent
    qcommon::host::devices().send_key_events();

    // check for console commands
    if let Some(s) = Sys_ConsoleInput() {
        Sys_QueEvent(0, SE_CONSOLE, 0, 0, s.into_bytes_with_nul());
    }

    // check for other input devices
    qcommon::host::devices().in_frame();

    // check for network packets
    let packet = {
        let mut buf = PACKET_RECEIVED.enter();
        buf.resize(MAX_MSGLEN as usize, 0);
        Sys_GetPacket(&mut buf).map(|(adr, n)| {
            // copy out to a seperate buffer for qeueing
            [&adr.to_bytes()[..], &buf[..n]].concat()
        })
    };
    if let Some(p) = packet {
        Sys_QueEvent(0, SE_PACKET, 0, 0, p);
    }

    // return if we have data
    if let Some(ev) = EVENTS.enter().pop_front() {
        return ev;
    }

    // create an empty event to return
    sysEvent_t { evTime: Sys_Milliseconds(), ..Default::default() }
}

/*****************************************************************************/

pub fn Sys_GetClipboardData() -> Option<CString> {
    None
}

pub fn Sys_Print(msg: &CStr) {
    let mut t = tty();
    if t.ttycon_on {
        tty_Hide(&mut t);
    }
    let _ = std::io::stderr().write_all(msg.to_bytes());
    if t.ttycon_on {
        tty_Show(&mut t);
    }
}

pub fn Sys_PrintBinVersion(name: &str, dedicated: bool) {
    let (date, time) = (env!("Q3_BUILD_DATE"), env!("Q3_BUILD_TIME"));
    let sep = "==============================================================";
    print!("\n\n{sep}\n");
    if dedicated {
        println!("Linux Quake3 Dedicated Server [{date} {time}]");
    } else {
        println!("Linux Quake3 Full Executable  [{date} {time}]");
    }
    println!(" local install: {name}");
    print!("{sep}\n\n");
}

pub fn Sys_ParseArgs(args: &[std::ffi::OsString], dedicated: bool) {
    if args.len() == 2 && matches!(args[1].as_bytes(), b"--version" | b"-v") {
        Sys_PrintBinVersion(&args[0].to_string_lossy(), dedicated);
        Sys_Exit(0);
    }
}

/// The command line Com_Init takes: the arguments after the program's own,
/// merged. An argument with a space in it (a path such as Steam's
/// ".../Quake 3 Arena") is quoted, so Cmd_TokenizeString keeps it whole;
/// id's joined them bare and split such paths.
pub fn merge_command_line(args: &[std::ffi::OsString]) -> CString {
    let mut line = Vec::new();
    for (n, a) in args.iter().skip(1).enumerate() {
        let a = a.as_bytes();
        if n > 0 {
            line.push(b' ');
        }
        let quote = a.contains(&b' ') && !a.contains(&b'"');
        if quote {
            line.push(b'"');
        }
        line.extend_from_slice(a);
        if quote {
            line.push(b'"');
        }
    }
    CString::new(line).unwrap_or_default()
}

/// main()'s body: the process's own arguments.
pub fn sys_main(dedicated: bool, init: impl FnOnce(&CStr), mut frame: impl FnMut()) -> ! {
    sys_start(dedicated, init);
    loop {
        frame(); // Com_Frame
    }
}

/// main()'s body up to its frame loop: Com_Init and the console. An
/// executable that owns its engine as a value (q3client) calls this in the
/// engine's run, then runs each Com_Frame in a run of its own.
pub fn sys_start(dedicated: bool, init: impl FnOnce(&CStr)) {
    // A Com_Error unwinds (q3shared::error) without the panic hook; a panic
    // is a bug, and aborts where it happened, as with panic = "abort".
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report(info);
        std::process::abort();
    }));

    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    Sys_ParseArgs(&args, dedicated); // bk010104 - added this for support

    let cmdline = merge_command_line(&args);

    // bk000306 - clear queues
    EVENTS.enter().clear();
    PACKET_RECEIVED.enter().fill(0);

    init(&cmdline); // Com_Init
    NET_Init();

    Sys_ConsoleInputInit();

    stdin_nonblocking(true);
}

// main() itself is in q3client (quake3 and q3ded's crate), so
// that no test binary linking q3platform gets a second main.
