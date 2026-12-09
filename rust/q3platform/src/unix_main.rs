//! unix_main.c: the entry point, the tty console (line editing and
//! history), the system error and print paths, native module loading
//! (Sys_LoadDll), the background file streaming stubs and the event queue.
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
//! - Sys_Error and Sys_Warn `vsprintf` into a 1024-byte buffer; here
//!   `vsnprintf` truncates at 1023 characters.

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::ptr::{addr_of, addr_of_mut, null, null_mut};

use q3shared::variadic::VaList;

use crate::engine::*;
use crate::linux_signals::InitSig;
use crate::sys::*;
use crate::unix_net::{NET_Init, Sys_GetPacket};
use crate::unix_shared::{Sys_Cwd, Sys_GetCurrentUser, Sys_Milliseconds, Sys_SetDefaultCDPath};

/// `FNDELAY` (O_NDELAY, which is O_NONBLOCK on Linux)
const FNDELAY: c_int = libc::O_NDELAY;

#[no_mangle]
pub static mut sys_frame_time: c_uint = 0;

#[no_mangle]
pub static mut saved_euid: libc::uid_t = 0;
#[no_mangle]
pub static mut stdin_active: c_int = 1;

// =============================================================
// tty console variables
// =============================================================

// enable/disabled tty input mode
// NOTE TTimo this is used during startup, cannot be changed during run
pub static mut ttycon: *mut cvar_t = null_mut();
// general flag to tell about tty console mode
pub static mut ttycon_on: c_int = 0;
// when printing general stuff to stdout stderr (Sys_Printf)
//   we need to disable the tty console stuff
// this increments so we can recursively disable
pub static mut ttycon_hide: c_int = 0;
// some key codes that the terminal may be using
// TTimo NOTE: I'm not sure how relevant this is
pub static mut tty_erase: c_int = 0;
pub static mut tty_eof: c_int = 0;

pub static mut tty_tc: libc::termios = unsafe { std::mem::zeroed() };

pub static mut tty_con: field_t = unsafe { std::mem::zeroed() };

// history
// NOTE TTimo this is a bit duplicate of the graphical console history
//   but it's safer and faster to write our own here
pub const TTY_HISTORY: usize = 32;
pub static mut ttyEditLines: [field_t; TTY_HISTORY] = unsafe { std::mem::zeroed() };
pub static mut hist_current: c_int = -1;
pub static mut hist_count: c_int = 0;

// =======================================================================
// General routines
// =======================================================================

/// Sys_LowPhysicalMemory()
#[no_mangle]
pub extern "C" fn Sys_LowPhysicalMemory() -> c_int {
    0 // bk001207 - FIXME
}

#[no_mangle]
pub extern "C" fn Sys_FunctionCmp(_f1: *mut c_void, _f2: *mut c_void) -> c_int {
    1
}

#[no_mangle]
pub extern "C" fn Sys_FunctionCheckSum(_f1: *mut c_void) -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn Sys_MonkeyShouldBeSpanked() -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn Sys_BeginProfiling() {}

/// Restart the input subsystem
#[no_mangle]
pub unsafe extern "C" fn Sys_In_Restart_f() {
    IN_Shutdown();
    IN_Init();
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
/// ever (upstream-patches/platform/01 gives the C reference the same fix).
#[no_mangle]
pub unsafe extern "C" fn tty_FlushIn() {
    let mut key: c_char = 0;
    while libc::read(0, addr_of_mut!(key) as *mut c_void, 1) > 0 {}
}

/// do a backspace
/// TTimo NOTE: it seems on some terminals just sending '\b' is not enough
///   so for now, in any case we send "\b \b" .. yeah well ..
#[no_mangle]
pub unsafe extern "C" fn tty_Back() {
    let mut key: c_char;
    key = b'\x08' as c_char;
    libc::write(1, addr_of!(key) as *const c_void, 1);
    key = b' ' as c_char;
    libc::write(1, addr_of!(key) as *const c_void, 1);
    key = b'\x08' as c_char;
    libc::write(1, addr_of!(key) as *const c_void, 1);
}

/// `assert(e)`: on in debug builds (no NDEBUG), as in the C
#[inline]
fn c_assert(e: bool, what: &str) {
    if cfg!(debug_assertions) && !e {
        eprintln!("Assertion `{what}' failed.");
        unsafe { libc::abort() };
    }
}

/// clear the display of the line currently edited
/// bring cursor back to beginning of line
#[no_mangle]
pub unsafe extern "C" fn tty_Hide() {
    c_assert(ttycon_on != 0, "ttycon_on");
    if ttycon_hide != 0 {
        ttycon_hide += 1;
        return;
    }
    if tty_con.cursor > 0 {
        for _i in 0..tty_con.cursor {
            tty_Back();
        }
    }
    ttycon_hide += 1;
}

/// show the current line
/// FIXME TTimo need to position the cursor if needed??
#[no_mangle]
pub unsafe extern "C" fn tty_Show() {
    c_assert(ttycon_on != 0, "ttycon_on");
    c_assert(ttycon_hide > 0, "ttycon_hide>0");
    ttycon_hide -= 1;
    if ttycon_hide == 0 && tty_con.cursor != 0 {
        for i in 0..tty_con.cursor {
            libc::write(1, (addr_of!(tty_con.buffer) as *const c_char).offset(i as isize) as *const c_void, 1);
        }
    }
}

/// never exit without calling this, or your terminal will be left in a pretty bad state
#[no_mangle]
pub unsafe extern "C" fn Sys_ConsoleInputShutdown() {
    if ttycon_on != 0 {
        Com_Printf(c"Shutdown tty console\n".as_ptr());
        libc::tcsetattr(0, libc::TCSADRAIN, addr_of!(tty_tc));
    }
}

/// Sys_ConsoleInputShutdown without the print, for the crash-signal handler:
/// tcsetattr is async-signal-safe, Com_Printf is not.
pub unsafe fn Sys_ConsoleInputRestore() {
    if ttycon_on != 0 {
        libc::tcsetattr(0, libc::TCSADRAIN, addr_of!(tty_tc));
    }
}

unsafe fn hist_asserts() {
    c_assert(hist_count <= TTY_HISTORY as c_int, "hist_count <= TTY_HISTORY");
    c_assert(hist_count >= 0, "hist_count >= 0");
    c_assert(hist_current >= -1, "hist_current >= -1");
    c_assert(hist_current <= hist_count, "hist_current <= hist_count");
}

#[no_mangle]
pub unsafe extern "C" fn Hist_Add(field: *mut field_t) {
    hist_asserts();
    // make some room
    let mut i = TTY_HISTORY - 1;
    while i > 0 {
        ttyEditLines[i] = ttyEditLines[i - 1];
        i -= 1;
    }
    ttyEditLines[0] = *field;
    if hist_count < TTY_HISTORY as c_int {
        hist_count += 1;
    }
    hist_current = -1; // re-init
}

#[no_mangle]
pub unsafe extern "C" fn Hist_Prev() -> *mut field_t {
    hist_asserts();
    let hist_prev = hist_current + 1;
    if hist_prev >= hist_count {
        return null_mut();
    }
    hist_current += 1;
    addr_of_mut!(ttyEditLines[hist_current as usize])
}

#[no_mangle]
pub unsafe extern "C" fn Hist_Next() -> *mut field_t {
    hist_asserts();
    if hist_current >= 0 {
        hist_current -= 1;
    }
    if hist_current == -1 {
        return null_mut();
    }
    addr_of_mut!(ttyEditLines[hist_current as usize])
}

// =============================================================
// general sys routines
// =============================================================

/// single exit point (regular exit or in case of signal fault)
#[no_mangle]
pub unsafe extern "C" fn Sys_Exit(ex: c_int) -> ! {
    Sys_ConsoleInputShutdown();

    if !cfg!(debug_assertions) {
        // regular behavior

        // We can't do this
        //  as long as GL DLL's keep installing with atexit...
        //exit(ex);
        libc::_exit(ex);
    } else {
        // Give me a backtrace on error exits.
        c_assert(ex == 0, "ex == 0");
        libc::exit(ex);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Sys_Quit() -> ! {
    CL_Shutdown();
    libc::fcntl(0, libc::F_SETFL, libc::fcntl(0, libc::F_GETFL, 0) & !FNDELAY);
    Sys_Exit(0);
}

#[no_mangle]
pub unsafe extern "C" fn Sys_Init() {
    Cmd_AddCommand(c"in_restart".as_ptr(), Some(Sys_In_Restart_f));

    // linux, neither i386, alpha nor sparc
    Cvar_Set(c"arch".as_ptr(), c"linux unknown".as_ptr());

    Cvar_Set(c"username".as_ptr(), Sys_GetCurrentUser());

    IN_Init();
}

unsafe extern "C" fn sys_error_v(error: *const c_char, ap: VaList) -> ! {
    let mut string = [0 as c_char; 1024];

    // change stdin to non blocking
    // NOTE TTimo not sure how well that goes with tty console mode
    libc::fcntl(0, libc::F_SETFL, libc::fcntl(0, libc::F_GETFL, 0) & !FNDELAY);

    // don't bother do a show on this one heh
    if ttycon_on != 0 {
        tty_Hide();
    }

    CL_Shutdown();

    q3shared::libc::vsnprintf(string.as_mut_ptr(), string.len(), error, ap);
    libc::fprintf(stderr, c"Sys_Error: %s\n".as_ptr(), string.as_ptr());

    Sys_Exit(1); // bk010104 - use single exit point.
}
q3shared::variadic!(Sys_Error / 1 => sys_error_v);

unsafe extern "C" fn sys_warn_v(warning: *const c_char, ap: VaList) {
    let mut string = [0 as c_char; 1024];

    q3shared::libc::vsnprintf(string.as_mut_ptr(), string.len(), warning, ap);

    if ttycon_on != 0 {
        tty_Hide();
    }

    libc::fprintf(stderr, c"Warning: %s".as_ptr(), string.as_ptr());

    if ttycon_on != 0 {
        tty_Show();
    }
}
q3shared::variadic!(Sys_Warn / 1 => sys_warn_v);

/// returns -1 if not present
#[no_mangle]
pub unsafe extern "C" fn Sys_FileTime(path: *mut c_char) -> c_int {
    let mut buf: libc::stat = std::mem::zeroed();

    if libc::stat(path, &mut buf) == -1 {
        return -1;
    }

    buf.st_mtime as c_int
}

#[no_mangle]
pub unsafe extern "C" fn floating_point_exception_handler(_whatever: c_int) {
    libc::signal(libc::SIGFPE, floating_point_exception_handler as *const () as libc::sighandler_t);
}

/// initialize the console input (tty mode if wanted and possible)
#[no_mangle]
pub unsafe extern "C" fn Sys_ConsoleInputInit() {
    let mut tc: libc::termios;

    // TTimo
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=390
    // ttycon 0 or 1, if the process is backgrounded (running non interactively)
    // then SIGTTIN or SIGTOU is emitted, if not catched, turns into a SIGSTP
    libc::signal(libc::SIGTTIN, libc::SIG_IGN);
    libc::signal(libc::SIGTTOU, libc::SIG_IGN);

    // FIXME TTimo initialize this in Sys_Init or something?
    ttycon = Cvar_Get(c"ttycon".as_ptr(), c"1".as_ptr(), 0);
    if !ttycon.is_null() && (*ttycon).value != 0.0 {
        if libc::isatty(libc::STDIN_FILENO) != 1 {
            Com_Printf(c"stdin is not a tty, tty console mode failed\n".as_ptr());
            Cvar_Set(c"ttycon".as_ptr(), c"0".as_ptr());
            ttycon_on = 0;
            return;
        }
        Com_Printf(c"Started tty console (use +set ttycon 0 to disable)\n".as_ptr());
        Field_Clear(addr_of_mut!(tty_con));
        libc::tcgetattr(0, addr_of_mut!(tty_tc));
        tty_erase = tty_tc.c_cc[libc::VERASE] as c_int;
        tty_eof = tty_tc.c_cc[libc::VEOF] as c_int;
        tc = tty_tc;
        /*
         ECHO: don't echo input characters
         ICANON: enable canonical mode.  This  enables  the  special
                  characters  EOF,  EOL,  EOL2, ERASE, KILL, REPRINT,
                  STATUS, and WERASE, and buffers by lines.
         ISIG: when any of the characters  INTR,  QUIT,  SUSP,  or
                  DSUSP are received, generate the corresponding signal
        */
        tc.c_lflag &= !(libc::ECHO | libc::ICANON);
        /*
         ISTRIP strip off bit 8
         INPCK enable input parity checking
         */
        tc.c_iflag &= !(libc::ISTRIP | libc::INPCK);
        tc.c_cc[libc::VMIN] = 1;
        tc.c_cc[libc::VTIME] = 0;
        libc::tcsetattr(0, libc::TCSADRAIN, &tc);
        ttycon_on = 1;
    } else {
        ttycon_on = 0;
    }
}

/// Sys_ConsoleInput's `static char text[256]`: we use this when sending back commands
pub static mut console_text: [c_char; 256] = [0; 256];

#[inline]
unsafe fn read_key(key: &mut c_char) -> isize {
    libc::read(0, key as *mut c_char as *mut c_void, 1)
}

#[no_mangle]
pub unsafe extern "C" fn Sys_ConsoleInput() -> *mut c_char {
    // we use this when sending back commands
    let text = addr_of_mut!(console_text) as *mut c_char;
    let mut avail: isize;
    let mut key: c_char = 0;
    let history: *mut field_t;

    if !ttycon.is_null() && (*ttycon).value != 0.0 {
        avail = read_key(&mut key);
        if avail == 0 {
            // end of file: the C would go on with key unset
            return null_mut();
        }
        if avail != -1 {
            let buffer = addr_of_mut!(tty_con.buffer) as *mut c_char;
            // we have something
            // backspace?
            // NOTE TTimo testing a lot of values .. seems it's the only way to get it to work everywhere
            if key as c_int == tty_erase || key == 127 || key == 8 {
                if tty_con.cursor > 0 {
                    tty_con.cursor -= 1;
                    *buffer.offset(tty_con.cursor as isize) = 0;
                    tty_Back();
                }
                return null_mut();
            }
            // check if this is a control char
            if key != 0 && (key as c_int) < b' ' as c_int {
                if key == b'\n' as c_char {
                    // push it in history
                    Hist_Add(addr_of_mut!(tty_con));
                    libc::strcpy(text, buffer);
                    Field_Clear(addr_of_mut!(tty_con));
                    key = b'\n' as c_char;
                    libc::write(1, addr_of!(key) as *const c_void, 1);
                    return text;
                }
                if key == b'\t' as c_char {
                    tty_Hide();
                    Field_CompleteCommand(addr_of_mut!(tty_con));
                    // Field_CompleteCommand does weird things to the string, do a cleanup
                    //   it adds a '\' at the beginning of the string
                    //   cursor doesn't reflect actual length of the string that's sent back
                    tty_con.cursor = libc::strnlen(buffer, MAX_EDIT_LINE as usize) as c_int;
                    if tty_con.cursor > 0 && *buffer == b'\\' as c_char {
                        let mut i = 0;
                        while i <= tty_con.cursor {
                            // the byte past the buffer (C: undefined) reads as 0
                            *buffer.offset(i as isize) = if (i + 1) < MAX_EDIT_LINE as c_int {
                                *buffer.offset(i as isize + 1)
                            } else {
                                0
                            };
                            i += 1;
                        }
                        tty_con.cursor -= 1;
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
                                        tty_con = *history;
                                        tty_Show();
                                    }
                                    tty_FlushIn();
                                    return null_mut();
                                }
                                b'B' => {
                                    let history = Hist_Next();
                                    tty_Hide();
                                    if !history.is_null() {
                                        tty_con = *history;
                                    } else {
                                        Field_Clear(addr_of_mut!(tty_con));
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
                Com_DPrintf(c"droping ISCTL sequence: %d, tty_erase: %d\n".as_ptr(), key as c_int, tty_erase);
                tty_FlushIn();
                return null_mut();
            }
            // the line is full (C: written past the buffer)
            if tty_con.cursor >= MAX_EDIT_LINE as c_int - 1 {
                return null_mut();
            }
            // push regular character
            *buffer.offset(tty_con.cursor as isize) = key;
            tty_con.cursor += 1;
            // print the current line (this is differential)
            libc::write(1, addr_of!(key) as *const c_void, 1);
        }
        null_mut()
    } else {
        let len: isize;
        let mut fdset: libc::fd_set = std::mem::zeroed();
        let mut timeout: libc::timeval = std::mem::zeroed();

        if com_dedicated.is_null() || (*com_dedicated).value == 0.0 {
            return null_mut();
        }

        if stdin_active == 0 {
            return null_mut();
        }

        libc::FD_ZERO(&mut fdset);
        libc::FD_SET(0, &mut fdset); // stdin
        timeout.tv_sec = 0;
        timeout.tv_usec = 0;
        if libc::select(1, &mut fdset, null_mut(), null_mut(), &mut timeout) == -1 || !libc::FD_ISSET(0, &fdset) {
            return null_mut();
        }

        len = libc::read(0, text as *mut c_void, 256);
        if len == 0 {
            // eof!
            stdin_active = 0;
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

#[no_mangle]
pub unsafe extern "C" fn Sys_UnloadDll(dllHandle: *mut c_void) {
    // bk001206 - verbose error reporting
    if dllHandle.is_null() {
        Com_Printf(c"Sys_UnloadDll(NULL)\n".as_ptr());
        return;
    }
    libc::dlclose(dllHandle);
    let err = libc::dlerror();
    if !err.is_null() {
        Com_Printf(c"Sys_UnloadGame failed on dlclose: \"%s\"!\n".as_ptr(), err);
    }
}

/// The game modules' entry point, `intptr_t vmMain(int, ...)`
pub type VmMainFn = Option<unsafe extern "C" fn(c_int, ...) -> isize>;
/// The engine's system call dispatcher, `intptr_t syscall(intptr_t, ...)`
pub type SyscallFn = Option<unsafe extern "C" fn(isize, ...) -> isize>;

/// Used to load a development dll instead of a virtual machine
/// TTimo:
/// changed the load procedure to match VFS logic, and allow developer use
/// #1 look down current path
/// #2 look in fs_homepath
/// #3 look in fs_basepath
#[no_mangle]
pub unsafe extern "C" fn Sys_LoadDll(
    name: *const c_char,
    fqpath: *mut c_char,
    entryPoint: *mut VmMainFn,
    systemcalls: SyscallFn,
) -> *mut c_void {
    let mut libHandle: *mut c_void;
    let dllEntry: Option<unsafe extern "C" fn(SyscallFn)>;
    let mut curpath = [0 as c_char; MAX_OSPATH];
    let mut fname = [0 as c_char; MAX_OSPATH];
    let mut fn_: *mut c_char;
    let err: *const c_char;

    *fqpath = 0;

    // bk001206 - let's have some paranoia
    c_assert(!name.is_null(), "name");

    libc::getcwd(curpath.as_mut_ptr(), curpath.len());
    libc::snprintf(fname.as_mut_ptr(), fname.len(), c"%sx86_64.so".as_ptr(), name);

    // bk001129 - was RTLD_LAZY
    const Q_RTLD: c_int = libc::RTLD_NOW;

    let pwdpath = Sys_Cwd();
    let basepath = Cvar_VariableString(c"fs_basepath".as_ptr());
    let homepath = Cvar_VariableString(c"fs_homepath".as_ptr());
    let gamedir = Cvar_VariableString(c"fs_game".as_ptr());

    // pwdpath
    fn_ = FS_BuildOSPath(pwdpath, gamedir, fname.as_ptr());
    Com_Printf(c"Sys_LoadDll(%s)... \n".as_ptr(), fn_);
    libHandle = libc::dlopen(fn_, Q_RTLD);

    if libHandle.is_null() {
        Com_Printf(c"Sys_LoadDll(%s) failed:\n\"%s\"\n".as_ptr(), fn_, libc::dlerror());
        // fs_homepath
        fn_ = FS_BuildOSPath(homepath, gamedir, fname.as_ptr());
        Com_Printf(c"Sys_LoadDll(%s)... \n".as_ptr(), fn_);
        libHandle = libc::dlopen(fn_, Q_RTLD);

        if libHandle.is_null() {
            Com_Printf(c"Sys_LoadDll(%s) failed:\n\"%s\"\n".as_ptr(), fn_, libc::dlerror());
            // fs_basepath
            fn_ = FS_BuildOSPath(basepath, gamedir, fname.as_ptr());
            Com_Printf(c"Sys_LoadDll(%s)... \n".as_ptr(), fn_);
            libHandle = libc::dlopen(fn_, Q_RTLD);

            if libHandle.is_null() {
                if cfg!(debug_assertions) {
                    // bk001206 - in debug abort on failure
                    Com_Error(ERR_FATAL, c"Sys_LoadDll(%s) failed dlopen() completely!\n".as_ptr(), name);
                } else {
                    Com_Printf(c"Sys_LoadDll(%s) failed dlopen() completely!\n".as_ptr(), name);
                }
                return null_mut();
            } else {
                Com_Printf(c"Sys_LoadDll(%s): succeeded ...\n".as_ptr(), fn_);
            }
        } else {
            Com_Printf(c"Sys_LoadDll(%s): succeeded ...\n".as_ptr(), fn_);
        }
    } else {
        Com_Printf(c"Sys_LoadDll(%s): succeeded ...\n".as_ptr(), fn_);
    }

    dllEntry = std::mem::transmute::<*mut c_void, Option<unsafe extern "C" fn(SyscallFn)>>(libc::dlsym(
        libHandle,
        c"dllEntry".as_ptr(),
    ));
    *entryPoint = std::mem::transmute::<*mut c_void, VmMainFn>(libc::dlsym(libHandle, c"vmMain".as_ptr()));
    if (*entryPoint).is_none() || dllEntry.is_none() {
        let err0 = libc::dlerror();
        if cfg!(debug_assertions) {
            // bk001206 - in debug abort on failure
            Com_Error(ERR_FATAL, c"Sys_LoadDll(%s) failed dlsym(vmMain):\n\"%s\" !\n".as_ptr(), name, err0);
        } else {
            Com_Printf(c"Sys_LoadDll(%s) failed dlsym(vmMain):\n\"%s\" !\n".as_ptr(), name, err0);
        }
        libc::dlclose(libHandle);
        err = libc::dlerror();
        if !err.is_null() {
            Com_Printf(c"Sys_LoadDll(%s) failed dlcose:\n\"%s\"\n".as_ptr(), name, err);
        }
        return null_mut();
    }
    Com_Printf(
        c"Sys_LoadDll(%s) found **vmMain** at  %p  \n".as_ptr(),
        name,
        (*entryPoint).map_or(null(), |f| f as *const c_void),
    ); // bk001212
    (dllEntry.unwrap())(systemcalls);
    Com_Printf(c"Sys_LoadDll(%s) succeeded!\n".as_ptr(), name);
    if !libHandle.is_null() {
        Q_strncpyz(fqpath, fn_, MAX_QPATH as c_int); // added 7/20/02 by T.Ray
    }
    libHandle
}

/*
========================================================================

BACKGROUND FILE STREAMING

========================================================================
*/

#[no_mangle]
pub extern "C" fn Sys_InitStreamThread() {}

#[no_mangle]
pub extern "C" fn Sys_ShutdownStreamThread() {}

#[no_mangle]
pub extern "C" fn Sys_BeginStreamedFile(_f: c_int, _readAhead: c_int) {}

#[no_mangle]
pub extern "C" fn Sys_EndStreamedFile(_f: c_int) {}

#[no_mangle]
pub unsafe extern "C" fn Sys_StreamedRead(buffer: *mut c_void, size: c_int, count: c_int, f: c_int) -> c_int {
    FS_Read(buffer, size.wrapping_mul(count), f)
}

#[no_mangle]
pub unsafe extern "C" fn Sys_StreamSeek(f: c_int, offset: c_int, origin: c_int) {
    FS_Seek(f, offset as libc::c_long, origin);
}

/*
========================================================================

EVENT LOOP

========================================================================
*/

// bk000306: upped this from 64
pub const MAX_QUED_EVENTS: usize = 256;
pub const MASK_QUED_EVENTS: c_int = MAX_QUED_EVENTS as c_int - 1;

#[no_mangle]
pub static mut eventQue: [sysEvent_t; MAX_QUED_EVENTS] = unsafe { std::mem::zeroed() };
// bk000306: initialize
#[no_mangle]
pub static mut eventHead: c_int = 0;
#[no_mangle]
pub static mut eventTail: c_int = 0;
#[no_mangle]
pub static mut sys_packetReceived: [u8; MAX_MSGLEN as usize] = [0; MAX_MSGLEN as usize];

/// A time of 0 will get the current time
/// Ptr should either be null, or point to a block of data that can
/// be freed by the game later.
#[no_mangle]
pub unsafe extern "C" fn Sys_QueEvent(
    mut time: c_int,
    type_: sysEventType_t,
    value: c_int,
    value2: c_int,
    ptrLength: c_int,
    ptr: *mut c_void,
) {
    let ev = addr_of_mut!(eventQue[(eventHead & MASK_QUED_EVENTS) as usize]);

    // bk000305 - was missing
    if eventHead.wrapping_sub(eventTail) >= MAX_QUED_EVENTS as c_int {
        Com_Printf(c"Sys_QueEvent: overflow\n".as_ptr());
        // we are discarding an event, but don't leak memory
        if !(*ev).evPtr.is_null() {
            Z_Free((*ev).evPtr);
        }
        eventTail = eventTail.wrapping_add(1);
    }

    eventHead = eventHead.wrapping_add(1);

    if time == 0 {
        time = Sys_Milliseconds();
    }

    (*ev).evTime = time;
    (*ev).evType = type_;
    (*ev).evValue = value;
    (*ev).evValue2 = value2;
    (*ev).evPtrLength = ptrLength;
    (*ev).evPtr = ptr;
}

#[no_mangle]
pub unsafe extern "C" fn Sys_GetEvent() -> sysEvent_t {
    let mut ev: sysEvent_t;
    let mut netmsg: msg_t = std::mem::zeroed();
    let mut adr: netadr_t = std::mem::zeroed();

    // return if we have data
    if eventHead > eventTail {
        eventTail = eventTail.wrapping_add(1);
        return eventQue[(eventTail.wrapping_sub(1) & MASK_QUED_EVENTS) as usize];
    }

    // pump the message loop
    // in vga this calls KBD_Update, under X, it calls GetEvent
    Sys_SendKeyEvents();

    // check for console commands
    let s = Sys_ConsoleInput();
    if !s.is_null() {
        let len = libc::strlen(s) as c_int + 1;
        let b = Z_Malloc(len) as *mut c_char;
        libc::strcpy(b, s);
        Sys_QueEvent(0, sysEventType_t_SE_CONSOLE, 0, 0, len, b as *mut c_void);
    }

    // check for other input devices
    IN_Frame();

    // check for network packets
    MSG_Init(
        &mut netmsg,
        addr_of_mut!(sys_packetReceived) as *mut u8,
        std::mem::size_of_val(&*addr_of!(sys_packetReceived)) as c_int,
    );
    if Sys_GetPacket(&mut adr, &mut netmsg) != 0 {
        // copy out to a seperate buffer for qeueing
        let len = std::mem::size_of::<netadr_t>() as c_int + netmsg.cursize;
        let buf = Z_Malloc(len) as *mut netadr_t;
        *buf = adr;
        libc::memcpy(buf.add(1) as *mut c_void, netmsg.data as *const c_void, netmsg.cursize as usize);
        Sys_QueEvent(0, sysEventType_t_SE_PACKET, 0, 0, len, buf as *mut c_void);
    }

    // return if we have data
    if eventHead > eventTail {
        eventTail = eventTail.wrapping_add(1);
        return eventQue[(eventTail.wrapping_sub(1) & MASK_QUED_EVENTS) as usize];
    }

    // create an empty event to return

    ev = std::mem::zeroed();
    ev.evTime = Sys_Milliseconds();

    ev
}

/*****************************************************************************/

#[no_mangle]
pub extern "C" fn Sys_CheckCD() -> c_int {
    1
}

#[no_mangle]
pub extern "C" fn Sys_AppActivate() {}

#[no_mangle]
pub extern "C" fn Sys_GetClipboardData() -> *mut c_char {
    null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn Sys_Print(msg: *const c_char) {
    if ttycon_on != 0 {
        tty_Hide();
    }
    libc::fputs(msg, stderr);
    if ttycon_on != 0 {
        tty_Show();
    }
}

/// bk001213 - divide by zero: the C sets the x87 control word on i386 only
#[no_mangle]
pub extern "C" fn Sys_ConfigureFPU() {}

#[no_mangle]
pub unsafe extern "C" fn Sys_PrintBinVersion(name: *const c_char) {
    let date = concat!(env!("Q3_BUILD_DATE"), "\0").as_ptr() as *const c_char;
    let time = concat!(env!("Q3_BUILD_TIME"), "\0").as_ptr() as *const c_char;
    let sep = c"==============================================================".as_ptr();
    libc::fprintf(stdout, c"\n\n%s\n".as_ptr(), sep);
    if Q3_DEDICATED_BUILD != 0 {
        libc::fprintf(stdout, c"Linux Quake3 Dedicated Server [%s %s]\n".as_ptr(), date, time);
    } else {
        libc::fprintf(stdout, c"Linux Quake3 Full Executable  [%s %s]\n".as_ptr(), date, time);
    }
    libc::fprintf(stdout, c" local install: %s\n".as_ptr(), name);
    libc::fprintf(stdout, c"%s\n\n".as_ptr(), sep);
}

#[no_mangle]
pub unsafe extern "C" fn Sys_ParseArgs(argc: c_int, argv: *mut *mut c_char) {
    if argc == 2
        && (libc::strcmp(*argv.add(1), c"--version".as_ptr()) == 0 || libc::strcmp(*argv.add(1), c"-v".as_ptr()) == 0)
    {
        Sys_PrintBinVersion(*argv);
        Sys_Exit(0);
    }
}

/// main()'s body.
pub unsafe fn sys_main(argc: c_int, argv: *mut *mut c_char) -> ! {
    let mut len: usize;
    let mut i: c_int;

    // go back to real user for config loads
    saved_euid = libc::geteuid();
    libc::seteuid(libc::getuid());

    Sys_ParseArgs(argc, argv); // bk010104 - added this for support

    Sys_SetDefaultCDPath(*argv);

    // merge the command line, this is kinda silly
    len = 1;
    i = 1;
    while i < argc {
        len += libc::strlen(*argv.offset(i as isize)) + 1;
        i += 1;
    }
    let cmdline = libc::malloc(len) as *mut c_char;
    *cmdline = 0;
    i = 1;
    while i < argc {
        if i > 1 {
            libc::strcat(cmdline, c" ".as_ptr());
        }
        libc::strcat(cmdline, *argv.offset(i as isize));
        i += 1;
    }

    // bk000306 - clear queues
    libc::memset(addr_of_mut!(eventQue) as *mut c_void, 0, MAX_QUED_EVENTS * std::mem::size_of::<sysEvent_t>());
    libc::memset(addr_of_mut!(sys_packetReceived) as *mut c_void, 0, MAX_MSGLEN as usize);

    Com_Init(cmdline);
    NET_Init();

    Sys_ConsoleInputInit();

    libc::fcntl(0, libc::F_SETFL, libc::fcntl(0, libc::F_GETFL, 0) | FNDELAY);

    if Q3_DEDICATED_BUILD != 0 {
        // init here for dedicated, as we don't have GLimp_Init
        InitSig();
    }

    loop {
        Sys_ConfigureFPU();
        Com_Frame();
    }
}

// main() itself is in q3client and q3server (the executables' crates), so
// that no test binary linking q3platform gets a second main.
