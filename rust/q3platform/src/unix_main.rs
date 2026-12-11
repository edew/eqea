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

use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::error::OrRaise;
use q3shared::global::Global;
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::io::Write;
use std::ptr::null_mut;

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

/// unix_main.c's console state: stdin, the tty console's mode and line,
/// and its history.
pub(crate) struct Tty {
    pub(crate) stdin_active: c_int,
    /// general flag to tell about tty console mode
    ttycon_on: c_int,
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
    /// Sys_ConsoleInput's `static char text[256]`: we use this when
    /// sending back commands
    console_text: [c_char; 256],
}

static TTY: Global<Tty> = Global::new(Tty {
    stdin_active: 1,
    ttycon_on: 0,
    ttycon_hide: 0,
    tty_erase: 0,
    tty_eof: 0,
    tty_tc: None,
    // SAFETY: C structs of ints and chars
    tty_con: unsafe { std::mem::zeroed() },
    edit_lines: unsafe { std::mem::zeroed() },
    hist_current: -1,
    hist_count: 0,
    console_text: [0; 256],
});

/// The console state, for one step: printing (Sys_Print, from anywhere)
/// hides and shows the tty line, so no borrow lasts across a print or a
/// command completion.
#[inline(always)]
pub(crate) fn tty() -> &'static mut Tty {
    // SAFETY: see above
    unsafe { TTY.get() }
}

// =======================================================================
// General routines
// =======================================================================

/// Restart the input subsystem
pub unsafe extern "C-unwind" fn Sys_In_Restart_f() {
    q3host::devices().in_shutdown();
    q3host::devices().in_init();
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
pub unsafe fn tty_Hide() {
    c_assert(tty().ttycon_on != 0, "ttycon_on");
    if tty().ttycon_hide != 0 {
        tty().ttycon_hide += 1;
        return;
    }
    if tty().tty_con.cursor > 0 {
        for _i in 0..tty().tty_con.cursor {
            tty_Back();
        }
    }
    tty().ttycon_hide += 1;
}

/// show the current line
/// FIXME TTimo need to position the cursor if needed??
pub unsafe fn tty_Show() {
    c_assert(tty().ttycon_on != 0, "ttycon_on");
    c_assert(tty().ttycon_hide > 0, "ttycon_hide>0");
    tty().ttycon_hide -= 1;
    if tty().ttycon_hide == 0 && tty().tty_con.cursor != 0 {
        let line = &tty().tty_con.buffer[..tty().tty_con.cursor as usize];
        // SAFETY: c_char and u8 have one layout
        write_out(unsafe { &*(line as *const [c_char] as *const [u8]) });
    }
}

/// never exit without calling this, or your terminal will be left in a pretty bad state
pub unsafe fn Sys_ConsoleInputShutdown() {
    if tty().ttycon_on != 0 {
        com_printf!(c"Shutdown tty console\n".as_ptr());
        if let Some(tc) = &tty().tty_tc {
            let _ = rustix::termios::tcsetattr(stdin(), OptionalActions::Drain, tc);
        }
    }
}

unsafe fn hist_asserts() {
    c_assert(tty().hist_count <= TTY_HISTORY as c_int, "hist_count <= TTY_HISTORY");
    c_assert(tty().hist_count >= 0, "hist_count >= 0");
    c_assert(tty().hist_current >= -1, "hist_current >= -1");
    c_assert(tty().hist_current <= tty().hist_count, "hist_current <= hist_count");
}

pub unsafe fn Hist_Add(field: *mut field_t) {
    hist_asserts();
    // make some room
    let mut i = TTY_HISTORY - 1;
    while i > 0 {
        tty().edit_lines[i] = tty().edit_lines[i - 1];
        i -= 1;
    }
    tty().edit_lines[0] = *field;
    if tty().hist_count < TTY_HISTORY as c_int {
        tty().hist_count += 1;
    }
    tty().hist_current = -1; // re-init
}

pub unsafe fn Hist_Prev() -> *mut field_t {
    hist_asserts();
    let hist_prev = tty().hist_current + 1;
    if hist_prev >= tty().hist_count {
        return null_mut();
    }
    tty().hist_current += 1;
    tty().edit_lines.as_mut_ptr().wrapping_add(tty().hist_current as usize)
}

pub unsafe fn Hist_Next() -> *mut field_t {
    hist_asserts();
    if tty().hist_current >= 0 {
        tty().hist_current -= 1;
    }
    if tty().hist_current == -1 {
        return null_mut();
    }
    tty().edit_lines.as_mut_ptr().wrapping_add(tty().hist_current as usize)
}

// =============================================================
// general sys routines
// =============================================================

/// single exit point
pub unsafe fn Sys_Exit(ex: c_int) -> ! {
    Sys_ConsoleInputShutdown();

    // Give me a backtrace on error exits (debug builds).
    c_assert(ex == 0, "ex == 0");
    std::process::exit(ex);
}

pub unsafe extern "C-unwind" fn Sys_Quit() -> ! {
    q3host::client().shutdown().or_raise();
    stdin_nonblocking(false);
    Sys_Exit(0);
}

pub unsafe extern "C-unwind" fn Sys_Init() {
    Cmd_AddCommand(c"in_restart".as_ptr(), Some(Sys_In_Restart_f));

    // linux, neither i386, alpha nor sparc
    Cvar_Set(c"arch".as_ptr(), c"linux unknown".as_ptr());

    Cvar_Set(c"username".as_ptr(), Sys_GetCurrentUser());

    q3host::devices().in_init();
}

/// Sys_Error, the format given as a [`q3shared::Fmt`] (formatted after the
/// shutdown below, where the C's vsnprintf is)
pub unsafe fn sys_error_fmt(f: q3shared::Fmt) -> ! {
    let mut string = [0 as c_char; 1024];

    // change stdin to non blocking
    // NOTE TTimo not sure how well that goes with tty console mode
    stdin_nonblocking(false);

    // don't bother do a show on this one heh
    if tty().ttycon_on != 0 {
        tty_Hide();
    }

    q3host::client().shutdown().or_raise();

    f(string.as_mut_ptr(), string.len());
    let msg = CStr::from_ptr(string.as_ptr()).to_bytes();
    let _ = std::io::stderr().write_all(&[b"Sys_Error: ", msg, b"\n"].concat());

    Sys_Exit(1); // bk010104 - use single exit point.
}

/// initialize the console input (tty mode if wanted and possible)
pub unsafe fn Sys_ConsoleInputInit() {
    // TTimo
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=390
    // ttycon 0 or 1, if the process is backgrounded (running non interactively)
    // then SIGTTIN or SIGTOU is emitted, if not catched, turns into a SIGSTP
    // (the C ignored both; here a background job leaves its terminal alone)
    let background = rustix::termios::isatty(stdin())
        && rustix::termios::tcgetpgrp(stdin()).ok() != Some(rustix::process::getpgrp());

    // FIXME TTimo initialize this in Sys_Init or something?
    ttycon.set(CvarRef::from_ptr(Cvar_Get(c"ttycon".as_ptr(), c"1".as_ptr(), 0)));
    if background {
        com_printf!(c"stdin is a background job's tty, console input off\n".as_ptr());
        Cvar_Set(c"ttycon".as_ptr(), c"0".as_ptr());
        tty().ttycon_on = 0;
        tty().stdin_active = 0;
        return;
    }
    if ttycon.try_get().is_some_and(|c| c.value() != 0.0) {
        let Ok(saved) = rustix::termios::tcgetattr(stdin()) else {
            com_printf!(c"stdin is not a tty, tty console mode failed\n".as_ptr());
            Cvar_Set(c"ttycon".as_ptr(), c"0".as_ptr());
            tty().ttycon_on = 0;
            return;
        };
        com_printf!(c"Started tty console (use +set ttycon 0 to disable)\n".as_ptr());
        Field_Clear(&mut tty().tty_con);
        tty().tty_erase = saved.special_codes[SpecialCodeIndex::VERASE] as c_int;
        tty().tty_eof = saved.special_codes[SpecialCodeIndex::VEOF] as c_int;
        let mut tc = saved.clone();
        tty().tty_tc = Some(saved);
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
        tty().ttycon_on = 1;
    } else {
        tty().ttycon_on = 0;
    }
}

#[inline]
fn read_key(key: &mut c_char) -> isize {
    let mut b = [0u8];
    let n = read_in(&mut b);
    if n > 0 {
        *key = b[0] as c_char;
    }
    n
}

/// strcpy of the line `src` (NUL-terminated within its array) into `dst`
unsafe fn copy_line(dst: *mut c_char, src: &[c_char]) {
    let n = src.iter().position(|&c| c == 0).unwrap_or(src.len() - 1);
    std::ptr::copy_nonoverlapping(src.as_ptr(), dst, n);
    *dst.add(n) = 0;
}

pub unsafe fn Sys_ConsoleInput() -> *mut c_char {
    // we use this when sending back commands
    let text = tty().console_text.as_mut_ptr();
    let mut avail: isize;
    let mut key: c_char = 0;
    let history: *mut field_t;

    if ttycon.try_get().is_some_and(|c| c.value() != 0.0) {
        avail = read_key(&mut key);
        if avail == 0 {
            // end of file: the C would go on with key unset
            return null_mut();
        }
        if avail != -1 {
            let buffer = tty().tty_con.buffer.as_mut_ptr();
            // we have something
            // backspace?
            // NOTE TTimo testing a lot of values .. seems it's the only way to get it to work everywhere
            if key as c_int == tty().tty_erase || key == 127 || key == 8 {
                if tty().tty_con.cursor > 0 {
                    tty().tty_con.cursor -= 1;
                    *buffer.offset(tty().tty_con.cursor as isize) = 0;
                    tty_Back();
                }
                return null_mut();
            }
            // check if this is a control char
            if key != 0 && (key as c_int) < b' ' as c_int {
                if key == b'\n' as c_char {
                    // push it in history
                    Hist_Add(&mut tty().tty_con);
                    copy_line(text, &tty().tty_con.buffer);
                    Field_Clear(&mut tty().tty_con);
                    write_out(b"\n");
                    return text;
                }
                if key == b'\t' as c_char {
                    tty_Hide();
                    Field_CompleteCommand(&mut tty().tty_con);
                    // Field_CompleteCommand does weird things to the string, do a cleanup
                    //   it adds a '\' at the beginning of the string
                    //   cursor doesn't reflect actual length of the string that's sent back
                    let line = &tty().tty_con.buffer;
                    tty().tty_con.cursor = line.iter().position(|&c| c == 0).unwrap_or(line.len()) as c_int;
                    if tty().tty_con.cursor > 0 && *buffer == b'\\' as c_char {
                        let mut i = 0;
                        while i <= tty().tty_con.cursor {
                            // the byte past the buffer (C: undefined) reads as 0
                            *buffer.offset(i as isize) =
                                if (i + 1) < MAX_EDIT_LINE as c_int { *buffer.offset(i as isize + 1) } else { 0 };
                            i += 1;
                        }
                        tty().tty_con.cursor -= 1;
                    }
                    tty_Show();
                    return null_mut();
                }
                avail = read_key(&mut key);
                if avail != -1 {
                    // VT 100 keys
                    if key == b'[' as c_char || key == b'O' as c_char {
                        avail = read_key(&mut key);
                        if avail != -1 {
                            match key as u8 {
                                b'A' => {
                                    history = Hist_Prev();
                                    if !history.is_null() {
                                        tty_Hide();
                                        tty().tty_con = *history;
                                        tty_Show();
                                    }
                                    tty_FlushIn();
                                    return null_mut();
                                }
                                b'B' => {
                                    let history = Hist_Next();
                                    tty_Hide();
                                    if !history.is_null() {
                                        tty().tty_con = *history;
                                    } else {
                                        Field_Clear(&mut tty().tty_con);
                                    }
                                    tty_Show();
                                    tty_FlushIn();
                                    return null_mut();
                                }
                                b'C' => return null_mut(),
                                b'D' => return null_mut(),
                                _ => {}
                            }
                        }
                    }
                }
                com_dprintf!(c"droping ISCTL sequence: %d, tty_erase: %d\n".as_ptr(), key as c_int, tty().tty_erase);
                tty_FlushIn();
                return null_mut();
            }
            // the line is full (C: written past the buffer)
            if tty().tty_con.cursor >= MAX_EDIT_LINE as c_int - 1 {
                return null_mut();
            }
            // push regular character
            *buffer.offset(tty().tty_con.cursor as isize) = key;
            tty().tty_con.cursor += 1;
            // print the current line (this is differential)
            write_out(&[key as u8]);
        }
        null_mut()
    } else {
        if com_dedicated().try_get().is_none_or(|c| c.value() == 0.0) {
            return null_mut();
        }

        if tty().stdin_active == 0 {
            return null_mut();
        }

        // ready to read, or at its end (select's "readable")
        let fd = stdin();
        let mut fds = [rustix::event::PollFd::new(&fd, rustix::event::PollFlags::IN)];
        let zero = rustix::event::Timespec { tv_sec: 0, tv_nsec: 0 };
        if rustix::event::poll(&mut fds, Some(&zero)).is_err() || fds[0].revents().is_empty() {
            return null_mut();
        }

        let len = read_in(&mut *(text as *mut [u8; 256]));
        if len == 0 {
            // eof!
            tty().stdin_active = 0;
            return null_mut();
        }

        if len < 1 {
            return null_mut();
        }
        *text.offset(len - 1) = 0; // rip off the /n and terminate

        text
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

/// The event queue (eventQue, oldest first) and the packet buffer.
struct Events {
    queue: VecDeque<sysEvent_t>,
    packet_received: [u8; MAX_MSGLEN as usize],
}

static EVENTS: Global<Events> =
    Global::new(Events { queue: VecDeque::new(), packet_received: [0; MAX_MSGLEN as usize] });

/// The queue, for one step (queueing prints on overflow, which comes back
/// here only through the tty, not the queue).
#[inline(always)]
fn events() -> &'static mut Events {
    // SAFETY: the engine's thread only, short borrows
    unsafe { EVENTS.get() }
}

/// A time of 0 will get the current time
/// Ptr should either be null, or point to a block of data that can
/// be freed by the game later.
pub unsafe fn Sys_QueEvent(
    mut time: c_int,
    type_: sysEventType_t,
    value: c_int,
    value2: c_int,
    ptrLength: c_int,
    ptr: *mut c_void,
) {
    // bk000305 - was missing
    if events().queue.len() >= MAX_QUED_EVENTS {
        com_printf!(c"Sys_QueEvent: overflow\n".as_ptr());
        // we are discarding an event, but don't leak memory
        if let Some(old) = events().queue.pop_front() {
            if !old.evPtr.is_null() {
                Z_Free(old.evPtr);
            }
        }
    }

    if time == 0 {
        time = Sys_Milliseconds();
    }

    events().queue.push_back(sysEvent_t {
        evTime: time,
        evType: type_,
        evValue: value,
        evValue2: value2,
        evPtrLength: ptrLength,
        evPtr: ptr,
    });
}

pub unsafe extern "C-unwind" fn Sys_GetEvent() -> sysEvent_t {
    let mut ev: sysEvent_t;
    let mut netmsg: msg_t = std::mem::zeroed();
    let mut adr: netadr_t = std::mem::zeroed();

    // return if we have data
    if let Some(ev) = events().queue.pop_front() {
        return ev;
    }

    // pump the message loop
    // in vga this calls KBD_Update, under X, it calls GetEvent
    q3host::devices().send_key_events();

    // check for console commands
    let s = Sys_ConsoleInput();
    if !s.is_null() {
        let line = CStr::from_ptr(s).to_bytes_with_nul();
        let len = line.len() as c_int;
        let b = Z_Malloc(len) as *mut c_char;
        std::ptr::copy_nonoverlapping(line.as_ptr() as *const c_char, b, line.len());
        Sys_QueEvent(0, SE_CONSOLE, 0, 0, len, b as *mut c_void);
    }

    // check for other input devices
    q3host::devices().in_frame();

    // check for network packets
    MSG_Init(&mut netmsg, events().packet_received.as_mut_ptr(), MAX_MSGLEN as c_int);
    if Sys_GetPacket(&mut adr, &mut netmsg) != 0 {
        // copy out to a seperate buffer for qeueing
        let len = std::mem::size_of::<netadr_t>() as c_int + netmsg.cursize;
        let buf = Z_Malloc(len) as *mut netadr_t;
        *buf = adr;
        std::ptr::copy_nonoverlapping(netmsg.data, buf.add(1) as *mut u8, netmsg.cursize as usize);
        Sys_QueEvent(0, SE_PACKET, 0, 0, len, buf as *mut c_void);
    }

    // return if we have data
    if let Some(ev) = events().queue.pop_front() {
        return ev;
    }

    // create an empty event to return

    ev = std::mem::zeroed();
    ev.evTime = Sys_Milliseconds();

    ev
}

/*****************************************************************************/

pub extern "C-unwind" fn Sys_GetClipboardData() -> *mut c_char {
    null_mut()
}

pub unsafe extern "C-unwind" fn Sys_Print(msg: *const c_char) {
    if tty().ttycon_on != 0 {
        tty_Hide();
    }
    let _ = std::io::stderr().write_all(CStr::from_ptr(msg).to_bytes());
    if tty().ttycon_on != 0 {
        tty_Show();
    }
}

pub unsafe fn Sys_PrintBinVersion(name: *const c_char) {
    let (date, time) = (env!("Q3_BUILD_DATE"), env!("Q3_BUILD_TIME"));
    let sep = "==============================================================";
    let name = CStr::from_ptr(name).to_string_lossy();
    print!("\n\n{sep}\n");
    if q3host::is_dedicated() {
        println!("Linux Quake3 Dedicated Server [{date} {time}]");
    } else {
        println!("Linux Quake3 Full Executable  [{date} {time}]");
    }
    println!(" local install: {name}");
    print!("{sep}\n\n");
}

pub unsafe fn Sys_ParseArgs(argc: c_int, argv: *mut *mut c_char) {
    if argc == 2 && matches!(CStr::from_ptr(*argv.add(1)).to_bytes(), b"--version" | b"-v") {
        Sys_PrintBinVersion(*argv);
        Sys_Exit(0);
    }
}

/// main()'s body.
pub unsafe fn sys_main(argc: c_int, argv: *mut *mut c_char) -> ! {
    // A Com_Error unwinds (q3shared::error) without the panic hook; a panic
    // is a bug, and aborts where it happened, as with panic = "abort".
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report(info);
        std::process::abort();
    }));

    Sys_ParseArgs(argc, argv); // bk010104 - added this for support

    // merge the command line. An argument with a space in it (a path such
    // as Steam's ".../Quake 3 Arena") is quoted, so Cmd_TokenizeString
    // keeps it whole; id's joined them bare and split such paths.
    let args = (1..argc as isize).map(|i| CStr::from_ptr(*argv.offset(i)).to_bytes());
    let mut line = Vec::new();
    for (n, a) in args.enumerate() {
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
    let cmdline = std::ffi::CString::new(line).unwrap().into_raw();

    // bk000306 - clear queues
    events().queue.clear();
    events().packet_received.fill(0);

    Com_Init(cmdline);
    NET_Init();

    Sys_ConsoleInputInit();

    stdin_nonblocking(true);

    loop {
        Com_Frame();
    }
}

// main() itself is in q3client and q3server (the executables' crates), so
// that no test binary linking q3platform gets a second main.
