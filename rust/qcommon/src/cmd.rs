//! cmd.c: the command buffer, the tokenizer and the command table.
//!
//! Every result the C gives on input the engine can produce is kept,
//! including its oddities: bytes 0x80 and up count as whitespace (char is
//! signed), a command line longer than 1023 characters is cut there and
//! its remainder runs as the next command, and a matched command moves to
//! the head of the list. Where the C writes past a buffer (Cmd_Args on a
//! line longer than 1023 characters, the tokenizer on more than 9216),
//! this stops at the end of the buffer instead.

#![allow(clippy::missing_safety_doc)] // the C callers' pointers, as in cmd.c
#![allow(static_mut_refs)]

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{addr_of_mut, null_mut};

use q3shared::c;
use q3shared::libc::*;
use q3shared::q_shared::{va_ as va, Q_stricmp, Q_strncpyz};
use crate::common::{Com_Error, Com_Filter, Com_Printf, CopyString, Z_Free, ERR_FATAL};
use crate::sys::cvar_t;

/// A console command's function (xcommand_t).
pub type XCommand = Option<unsafe extern "C" fn()>;

const MAX_CMD_BUFFER: usize = 16384;
const MAX_CMD_LINE: usize = 1024;
const MAX_STRING_TOKENS: usize = 1024;
const MAX_STRING_CHARS: usize = 1024;
const BIG_INFO_STRING: usize = 8192;
const MAX_QPATH: usize = 64;

const EXEC_NOW: c_int = 0;
const EXEC_INSERT: c_int = 1;
const EXEC_APPEND: c_int = 2;

extern "C" {
    fn S_Malloc(size: c_int) -> *mut c_void;
    fn COM_DefaultExtension(path: *mut c_char, max_size: c_int, extension: *const c_char);
    fn FS_ReadFile(qpath: *const c_char, buffer: *mut *mut c_void) -> c_int;
    fn FS_FreeFile(buffer: *mut c_void);
    fn Cvar_Command() -> u32;
    fn Cvar_VariableString(var_name: *const c_char) -> *mut c_char;
    fn CL_GameCommand() -> u32;
    fn SV_GameCommand() -> u32;
    fn UI_GameCommand() -> u32;
    fn CL_ForwardCommandToServer(string: *const c_char);
    static mut com_cl_running: *mut cvar_t;
    static mut com_sv_running: *mut cvar_t;
}

/// cmd_t in cmd.c.
#[repr(C)]
pub struct CmdText {
    pub data: *mut u8,
    pub maxsize: c_int,
    pub cursize: c_int,
}

#[no_mangle]
pub static mut cmd_wait: c_int = 0;
#[no_mangle]
pub static mut cmd_text: CmdText = CmdText { data: null_mut(), maxsize: 0, cursize: 0 };
#[no_mangle]
pub static mut cmd_text_buf: [u8; MAX_CMD_BUFFER] = [0; MAX_CMD_BUFFER];

/// cmd_function_t in cmd.c; allocated with S_Malloc as there.
#[repr(C)]
struct CmdFunction {
    next: *mut CmdFunction,
    name: *mut c_char,
    function: XCommand,
}

static mut CMD_ARGC: c_int = 0;
static mut CMD_ARGV: [*mut c_char; MAX_STRING_TOKENS] = [null_mut(); MAX_STRING_TOKENS];
// will have 0 bytes inserted
static mut CMD_TOKENIZED: [c_char; BIG_INFO_STRING + MAX_STRING_TOKENS] = [0; BIG_INFO_STRING + MAX_STRING_TOKENS];
// the original command we received (no token processing)
static mut CMD_CMD: [c_char; BIG_INFO_STRING] = [0; BIG_INFO_STRING];
static mut CMD_FUNCTIONS: *mut CmdFunction = null_mut();
static mut CMD_ARGS: [c_char; MAX_STRING_CHARS] = [0; MAX_STRING_CHARS];
static mut CMD_ARGS_FROM: [c_char; BIG_INFO_STRING] = [0; BIG_INFO_STRING];

/// Forget every command and the buffer, for tests.
#[cfg(any(test, feature = "test-hooks"))]
pub unsafe fn reset_for_tests() {
    cmd_wait = 0;
    cmd_text = CmdText { data: null_mut(), maxsize: 0, cursize: 0 };
    CMD_ARGC = 0;
    // the commands go back to the small zone: thousands of resets would
    // exhaust it otherwise
    while !CMD_FUNCTIONS.is_null() {
        let cmd = CMD_FUNCTIONS;
        CMD_FUNCTIONS = (*cmd).next;
        Z_Free((*cmd).name as *mut c_void);
        Z_Free(cmd as *mut c_void);
    }
}

/// Set argv directly: `count` NUL-terminated strings packed one after
/// another, as the tokenizer leaves them. For tests.
#[cfg(any(test, feature = "test-hooks"))]
pub unsafe fn set_args_for_tests(packed: &[u8], count: usize) {
    let out = &mut *addr_of_mut!(CMD_TOKENIZED);
    for (d, &b) in out.iter_mut().zip(packed) {
        *d = b as c_char;
    }
    out[packed.len()] = 0;
    let mut p = 0;
    for i in 0..count {
        CMD_ARGV[i] = out.as_mut_ptr().add(p);
        p += strlen(CMD_ARGV[i]) + 1;
    }
    CMD_ARGC = count as c_int;
}

/// The C's `*p <= ' '` on a signed char.
fn is_space(b: c_char) -> bool {
    b <= b' ' as c_char
}

/// Execution of the rest of the buffer waits for the next frame, for
/// binds like "+attack ; wait ; -attack".
#[no_mangle]
pub unsafe extern "C" fn Cmd_Wait_f() {
    cmd_wait = if Cmd_Argc() == 2 { atoi(Cmd_Argv(1)) } else { 1 };
}

#[no_mangle]
pub unsafe extern "C" fn Cbuf_Init() {
    cmd_text.data = addr_of_mut!(cmd_text_buf) as *mut u8;
    cmd_text.maxsize = MAX_CMD_BUFFER as c_int;
    cmd_text.cursize = 0;
}

/// Adds text at the end of the buffer; does not add a final \n.
#[no_mangle]
pub unsafe extern "C" fn Cbuf_AddText(text: *const c_char) {
    let l = strlen(text) as c_int;
    if cmd_text.cursize + l >= cmd_text.maxsize {
        Com_Printf(c!("Cbuf_AddText: overflow\n"));
        return;
    }
    std::ptr::copy_nonoverlapping(text as *const u8, cmd_text.data.add(cmd_text.cursize as usize), l as usize);
    cmd_text.cursize += l;
}

/// Adds text, and a \n, immediately after the current command.
#[no_mangle]
pub unsafe extern "C" fn Cbuf_InsertText(text: *const c_char) {
    let len = strlen(text) as c_int + 1;
    if len + cmd_text.cursize > cmd_text.maxsize {
        Com_Printf(c!("Cbuf_InsertText overflowed\n"));
        return;
    }
    // move the existing command text
    std::ptr::copy(cmd_text.data, cmd_text.data.add(len as usize), cmd_text.cursize as usize);
    // copy the new text in
    std::ptr::copy_nonoverlapping(text as *const u8, cmd_text.data, (len - 1) as usize);
    *cmd_text.data.add((len - 1) as usize) = b'\n';
    cmd_text.cursize += len;
}

#[no_mangle]
pub unsafe extern "C" fn Cbuf_ExecuteText(exec_when: c_int, text: *const c_char) {
    match exec_when {
        EXEC_NOW => {
            if !text.is_null() && *text != 0 {
                Cmd_ExecuteString(text);
            } else {
                Cbuf_Execute();
            }
        }
        EXEC_INSERT => Cbuf_InsertText(text),
        EXEC_APPEND => Cbuf_AddText(text),
        _ => Com_Error(ERR_FATAL, c!("Cbuf_ExecuteText: bad exec_when")),
    }
}

#[no_mangle]
pub unsafe extern "C" fn Cbuf_Execute() {
    let mut line = [0 as c_char; MAX_CMD_LINE];
    while cmd_text.cursize != 0 {
        if cmd_wait != 0 {
            // skip out while text still remains in buffer, leaving it for
            // next frame
            cmd_wait -= 1;
            break;
        }

        // find a \n or ; line break
        let text = cmd_text.data;
        let mut quotes = 0;
        let mut i: c_int = 0;
        while i < cmd_text.cursize {
            let ch = *text.add(i as usize);
            if ch == b'"' {
                quotes += 1;
            }
            if quotes & 1 == 0 && ch == b';' {
                break; // don't break if inside a quoted string
            }
            if ch == b'\n' || ch == b'\r' {
                break;
            }
            i += 1;
        }
        if i >= MAX_CMD_LINE as c_int - 1 {
            i = MAX_CMD_LINE as c_int - 1;
        }
        std::ptr::copy_nonoverlapping(text, line.as_mut_ptr() as *mut u8, i as usize);
        line[i as usize] = 0;

        // delete the text from the command buffer and move remaining
        // commands down: commands (exec) can insert data at the beginning
        if i == cmd_text.cursize {
            cmd_text.cursize = 0;
        } else {
            i += 1;
            cmd_text.cursize -= i;
            std::ptr::copy(text.add(i as usize), text, cmd_text.cursize as usize);
        }

        Cmd_ExecuteString(line.as_ptr());
    }
}

#[no_mangle]
pub unsafe extern "C" fn Cmd_Exec_f() {
    if Cmd_Argc() != 2 {
        Com_Printf(c!("exec <filename> : execute a script file\n"));
        return;
    }
    let mut filename = [0 as c_char; MAX_QPATH];
    Q_strncpyz(filename.as_mut_ptr(), Cmd_Argv(1), MAX_QPATH as c_int);
    COM_DefaultExtension(filename.as_mut_ptr(), MAX_QPATH as c_int, c!(".cfg"));
    let mut f: *mut c_void = null_mut();
    FS_ReadFile(filename.as_ptr(), &mut f);
    if f.is_null() {
        Com_Printf(c!("couldn't exec %s\n"), Cmd_Argv(1));
        return;
    }
    Com_Printf(c!("execing %s\n"), Cmd_Argv(1));
    Cbuf_InsertText(f as *const c_char);
    FS_FreeFile(f);
}

/// Inserts the current value of a variable as command text.
#[no_mangle]
pub unsafe extern "C" fn Cmd_Vstr_f() {
    if Cmd_Argc() != 2 {
        Com_Printf(c!("vstr <variablename> : execute a variable command\n"));
        return;
    }
    let v = Cvar_VariableString(Cmd_Argv(1));
    Cbuf_InsertText(va(c!("%s\n") as *mut c_char, v));
}

/// Prints the rest of the line to the console.
#[no_mangle]
pub unsafe extern "C" fn Cmd_Echo_f() {
    for i in 1..Cmd_Argc() {
        Com_Printf(c!("%s "), Cmd_Argv(i));
    }
    Com_Printf(c!("\n"));
}

#[no_mangle]
pub unsafe extern "C" fn Cmd_Argc() -> c_int {
    CMD_ARGC
}

#[no_mangle]
pub unsafe extern "C" fn Cmd_Argv(arg: c_int) -> *mut c_char {
    if arg as u32 >= CMD_ARGC as u32 {
        return c!("") as *mut c_char;
    }
    CMD_ARGV[arg as usize]
}

/// For the VMs, which can't have pointers returned to them.
#[no_mangle]
pub unsafe extern "C" fn Cmd_ArgvBuffer(arg: c_int, buffer: *mut c_char, buffer_length: c_int) {
    Q_strncpyz(buffer, Cmd_Argv(arg), buffer_length);
}

/// strcat that stops at the end of `buf`.
unsafe fn cat(buf: &mut [c_char], len: &mut usize, s: *const c_char) {
    let mut p = s;
    while *p != 0 && *len < buf.len() - 1 {
        buf[*len] = *p;
        *len += 1;
        p = p.add(1);
    }
    buf[*len] = 0;
}

unsafe fn join_args(buf: &mut [c_char], from: c_int) -> *mut c_char {
    buf[0] = 0;
    let mut len = 0;
    for i in from..CMD_ARGC {
        cat(buf, &mut len, CMD_ARGV[i as usize]);
        if i != CMD_ARGC - 1 {
            cat(buf, &mut len, c!(" "));
        }
    }
    buf.as_mut_ptr()
}

/// argv(1) to argv(argc()-1) as one string.
#[no_mangle]
pub unsafe extern "C" fn Cmd_Args() -> *mut c_char {
    join_args(&mut *addr_of_mut!(CMD_ARGS), 1)
}

/// argv(arg) to argv(argc()-1) as one string.
#[no_mangle]
pub unsafe extern "C" fn Cmd_ArgsFrom(arg: c_int) -> *mut c_char {
    join_args(&mut *addr_of_mut!(CMD_ARGS_FROM), arg.max(0))
}

#[no_mangle]
pub unsafe extern "C" fn Cmd_ArgsBuffer(buffer: *mut c_char, buffer_length: c_int) {
    Q_strncpyz(buffer, Cmd_Args(), buffer_length);
}

/// The unmodified command string, for rcon to send without altering the
/// quoting.
#[no_mangle]
pub unsafe extern "C" fn Cmd_Cmd() -> *mut c_char {
    addr_of_mut!(CMD_CMD) as *mut c_char
}

/// Splits text into argv: whitespace separates tokens, "quotes" group
/// them (no \" escaping), // and /* */ are comments. The tokens are copied
/// into a buffer with NULs between them.
#[no_mangle]
pub unsafe extern "C" fn Cmd_TokenizeString(text_in: *const c_char) {
    // clear previous args
    CMD_ARGC = 0;
    if text_in.is_null() {
        return;
    }
    Q_strncpyz(addr_of_mut!(CMD_CMD) as *mut c_char, text_in, BIG_INFO_STRING as c_int);

    let out = &mut *addr_of_mut!(CMD_TOKENIZED);
    let end = out.len();
    let mut o = 0usize;
    let mut text = text_in;
    // the C has no limit here; stop when the buffer is full
    macro_rules! put {
        ($b:expr) => {{
            if o == end {
                out[end - 1] = 0;
                return;
            }
            out[o] = $b;
            o += 1;
        }};
    }
    loop {
        if CMD_ARGC as usize == MAX_STRING_TOKENS {
            return; // this is usually something malicious
        }
        loop {
            // skip whitespace
            while *text != 0 && is_space(*text) {
                text = text.add(1);
            }
            if *text == 0 {
                return; // all tokens parsed
            }
            // skip // comments
            if *text == b'/' as c_char && *text.add(1) == b'/' as c_char {
                return;
            }
            // skip /* */ comments
            if *text == b'/' as c_char && *text.add(1) == b'*' as c_char {
                while *text != 0 && (*text != b'*' as c_char || *text.add(1) != b'/' as c_char) {
                    text = text.add(1);
                }
                if *text == 0 {
                    return;
                }
                text = text.add(2);
            } else {
                break; // ready to parse a token
            }
        }

        // quoted strings
        if *text == b'"' as c_char {
            CMD_ARGV[CMD_ARGC as usize] = out.as_mut_ptr().add(o);
            CMD_ARGC += 1;
            text = text.add(1);
            while *text != 0 && *text != b'"' as c_char {
                put!(*text);
                text = text.add(1);
            }
            put!(0);
            if *text == 0 {
                return;
            }
            text = text.add(1);
            continue;
        }

        // regular token: up to whitespace, a quote or a comment
        CMD_ARGV[CMD_ARGC as usize] = out.as_mut_ptr().add(o);
        CMD_ARGC += 1;
        while !is_space(*text) {
            if *text == b'"' as c_char {
                break;
            }
            if *text == b'/' as c_char && (*text.add(1) == b'/' as c_char || *text.add(1) == b'*' as c_char) {
                break;
            }
            put!(*text);
            text = text.add(1);
        }
        put!(0);
        if *text == 0 {
            return;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Cmd_AddCommand(cmd_name: *const c_char, function: XCommand) {
    // fail if the command already exists
    let mut cmd = CMD_FUNCTIONS;
    while !cmd.is_null() {
        if strcmp(cmd_name, (*cmd).name) == 0 {
            // allow completion-only commands to be silently doubled
            if function.is_some() {
                Com_Printf(c!("Cmd_AddCommand: %s already defined\n"), cmd_name);
            }
            return;
        }
        cmd = (*cmd).next;
    }
    // a small malloc to avoid zone fragmentation
    let cmd = S_Malloc(std::mem::size_of::<CmdFunction>() as c_int) as *mut CmdFunction;
    (*cmd).name = CopyString(cmd_name);
    (*cmd).function = function;
    (*cmd).next = CMD_FUNCTIONS;
    CMD_FUNCTIONS = cmd;
}

#[no_mangle]
pub unsafe extern "C" fn Cmd_RemoveCommand(cmd_name: *const c_char) {
    let mut back: *mut *mut CmdFunction = addr_of_mut!(CMD_FUNCTIONS);
    loop {
        let cmd = *back;
        if cmd.is_null() {
            return; // command wasn't active
        }
        if strcmp(cmd_name, (*cmd).name) == 0 {
            *back = (*cmd).next;
            if !(*cmd).name.is_null() {
                Z_Free((*cmd).name as *mut c_void);
            }
            Z_Free(cmd as *mut c_void);
            return;
        }
        back = addr_of_mut!((*cmd).next);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Cmd_CommandCompletion(callback: Option<unsafe extern "C" fn(*const c_char)>) {
    let mut cmd = CMD_FUNCTIONS;
    while !cmd.is_null() {
        if let Some(f) = callback {
            f((*cmd).name);
        }
        cmd = (*cmd).next;
    }
}

/// Runs one complete command line: a registered command, a cvar, a cgame,
/// game or ui command, or else it goes to the server.
#[no_mangle]
pub unsafe extern "C" fn Cmd_ExecuteString(text: *const c_char) {
    Cmd_TokenizeString(text);
    if Cmd_Argc() == 0 {
        return; // no tokens
    }

    // check registered command functions
    let mut prev: *mut *mut CmdFunction = addr_of_mut!(CMD_FUNCTIONS);
    while !(*prev).is_null() {
        let cmd = *prev;
        if Q_stricmp(CMD_ARGV[0], (*cmd).name) == 0 {
            // move it to the head of the list, to be found sooner next time
            *prev = (*cmd).next;
            (*cmd).next = CMD_FUNCTIONS;
            CMD_FUNCTIONS = cmd;
            match (*cmd).function {
                // let the cgame or game handle it
                None => break,
                Some(f) => f(),
            }
            return;
        }
        prev = addr_of_mut!((*cmd).next);
    }

    if Cvar_Command() != 0 {
        return;
    }
    let running = |c: *mut cvar_t| !c.is_null() && (*c).integer != 0;
    if running(com_cl_running) && CL_GameCommand() != 0 {
        return;
    }
    if running(com_sv_running) && SV_GameCommand() != 0 {
        return;
    }
    if running(com_cl_running) && UI_GameCommand() != 0 {
        return;
    }
    // send it as a server command if we are connected; usually a chat
    // message
    CL_ForwardCommandToServer(text);
}

#[no_mangle]
pub unsafe extern "C" fn Cmd_List_f() {
    let match_ = if Cmd_Argc() > 1 { Cmd_Argv(1) } else { null_mut() };
    let mut i: c_int = 0;
    let mut cmd = CMD_FUNCTIONS;
    while !cmd.is_null() {
        if match_.is_null() || Com_Filter(match_, (*cmd).name, 0) != 0 {
            Com_Printf(c!("%s\n"), (*cmd).name);
            i += 1;
        }
        cmd = (*cmd).next;
    }
    Com_Printf(c!("%i commands\n"), i);
}

#[no_mangle]
pub unsafe extern "C" fn Cmd_Init() {
    Cmd_AddCommand(c!("cmdlist"), Some(Cmd_List_f));
    Cmd_AddCommand(c!("exec"), Some(Cmd_Exec_f));
    Cmd_AddCommand(c!("vstr"), Some(Cmd_Vstr_f));
    Cmd_AddCommand(c!("echo"), Some(Cmd_Echo_f));
    Cmd_AddCommand(c!("wait"), Some(Cmd_Wait_f));
}
