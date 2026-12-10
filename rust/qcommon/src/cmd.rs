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

use q3shared::com_err;
use q3shared::cvar::CvarCell;
use q3shared::error::{ComResult, OrRaise};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::null_mut;

use crate::common::{com_cl_running, com_sv_running};
use crate::common::{Com_Filter, ERR_FATAL};
use crate::cvar::{Cvar_Command, Cvar_VariableString};
use crate::files::{FS_FreeFile, FS_ReadFile};
use q3shared::c;
use q3shared::global::Global;
use q3shared::libc::*;
use q3shared::q_shared::COM_DefaultExtension;
use q3shared::q_shared::{Q_stricmp, Q_strncpyz};

/// A console command's function (xcommand_t), as the renderer and the
/// platform register them by name: an error in one is raised.
pub type XCommand = Option<unsafe extern "C-unwind" fn()>;

/// An engine console command's function: its error is returned.
pub type CmdFn = unsafe fn() -> ComResult<()>;

/// What a command runs.
#[derive(Clone, Copy)]
enum Command {
    Engine(CmdFn),
    Raw(unsafe extern "C-unwind" fn()),
}

const MAX_CMD_BUFFER: usize = 16384;
const MAX_CMD_LINE: usize = 1024;
const MAX_STRING_TOKENS: usize = 1024;
const MAX_STRING_CHARS: usize = 1024;
const BIG_INFO_STRING: usize = 8192;
const MAX_QPATH: usize = 64;

const EXEC_NOW: c_int = 0;
const EXEC_INSERT: c_int = 1;
const EXEC_APPEND: c_int = 2;

/// cmd.c's state: the command buffer, the tokenizer's argv and the
/// command table.
pub struct CmdState {
    /// cmd_wait: frames left before the buffer runs again
    wait: c_int,
    /// cmd_text: the buffered text (its length is cmd_text.cursize)
    text: Vec<u8>,
    /// cmd_text.maxsize: 0 until Cbuf_Init, as in the C
    maxsize: usize,
    argc: usize,
    /// offsets of argv's strings in `tokenized`
    argv: [usize; MAX_STRING_TOKENS],
    /// the tokens, NUL-separated
    tokenized: [c_char; BIG_INFO_STRING + MAX_STRING_TOKENS],
    /// the original command we received (no token processing)
    cmd: [c_char; BIG_INFO_STRING],
    /// the command table, newest (or most recently matched) last: the C's
    /// list head is the end of the Vec
    functions: Vec<CmdFunction>,
    args: [c_char; MAX_STRING_CHARS],
    args_from: [c_char; BIG_INFO_STRING],
}

/// cmd_function_t in cmd.c.
struct CmdFunction {
    name: CString,
    /// None: completion only, the cgame or game handles it
    function: Option<Command>,
}

static CMD: Global<CmdState> = Global::new(CmdState {
    wait: 0,
    text: Vec::new(),
    maxsize: 0,
    argc: 0,
    argv: [0; MAX_STRING_TOKENS],
    tokenized: [0; BIG_INFO_STRING + MAX_STRING_TOKENS],
    cmd: [0; BIG_INFO_STRING],
    functions: Vec::new(),
    args: [0; MAX_STRING_CHARS],
    args_from: [0; BIG_INFO_STRING],
});

/// The state, for one call that doesn't run commands.
#[inline(always)]
fn st() -> &'static mut CmdState {
    // SAFETY: every caller is a cmd.c entry point and lets go of the
    // borrow before running a command (which can come back in here)
    unsafe { CMD.get() }
}

/// Forget every command and the buffer, for tests.
#[cfg(test)]
pub unsafe fn reset_for_tests() {
    let c = st();
    c.wait = 0;
    c.text = Vec::new();
    c.maxsize = 0;
    c.argc = 0;
    c.functions = Vec::new();
}

impl CmdState {
    fn argv(&mut self, i: usize) -> *mut c_char {
        self.tokenized[self.argv[i]..].as_mut_ptr()
    }

    /// The command table from the C list's head (the end of the Vec).
    fn find(&self, name: *const c_char) -> Option<usize> {
        // SAFETY: name is a C string from the caller
        self.functions.iter().rposition(|f| unsafe { strcmp(name, f.name.as_ptr()) } == 0)
    }
}

/// The C's `*p <= ' '` on a signed char.
fn is_space(b: c_char) -> bool {
    b <= b' ' as c_char
}

/// Execution of the rest of the buffer waits for the next frame, for
/// binds like "+attack ; wait ; -attack".
pub unsafe fn Cmd_Wait_f() -> ComResult<()> {
    let wait = if Cmd_Argc() == 2 { atoi(Cmd_Argv(1)) } else { 1 };
    st().wait = wait;
    Ok(())
}

pub unsafe extern "C-unwind" fn Cbuf_Init() {
    let c = st();
    c.text = Vec::with_capacity(MAX_CMD_BUFFER);
    c.maxsize = MAX_CMD_BUFFER;
}

/// Adds text at the end of the buffer; does not add a final \n.
pub unsafe extern "C-unwind" fn Cbuf_AddText(text: *const c_char) {
    let text = CStr::from_ptr(text).to_bytes();
    let c = st();
    if c.text.len() + text.len() >= c.maxsize {
        com_printf!(c!("Cbuf_AddText: overflow\n"));
        return;
    }
    c.text.extend_from_slice(text);
}

/// Adds text, and a \n, immediately after the current command.
pub unsafe extern "C-unwind" fn Cbuf_InsertText(text: *const c_char) {
    let text = CStr::from_ptr(text).to_bytes();
    let c = st();
    if text.len() + 1 + c.text.len() > c.maxsize {
        com_printf!(c!("Cbuf_InsertText overflowed\n"));
        return;
    }
    c.text.splice(0..0, text.iter().copied().chain([b'\n']));
}

/// Cbuf_ExecuteText for the renderer's refimport and SDL, which call it by
/// name and cannot take its error: raised.
#[no_mangle]
pub unsafe extern "C-unwind" fn Cbuf_ExecuteText(exec_when: c_int, text: *const c_char) {
    cbuf_execute_text(exec_when, text).or_raise()
}

pub unsafe fn cbuf_execute_text(exec_when: c_int, text: *const c_char) -> ComResult<()> {
    match exec_when {
        EXEC_NOW => {
            if !text.is_null() && *text != 0 {
                Cmd_ExecuteString(text)?;
            } else {
                Cbuf_Execute()?;
            }
        }
        EXEC_INSERT => Cbuf_InsertText(text),
        EXEC_APPEND => Cbuf_AddText(text),
        _ => return com_err!(ERR_FATAL, c!("Cbuf_ExecuteText: bad exec_when")),
    }
    Ok(())
}

pub unsafe fn Cbuf_Execute() -> ComResult<()> {
    let mut line = [0 as c_char; MAX_CMD_LINE];
    loop {
        let c = st();
        if c.text.is_empty() {
            break;
        }
        if c.wait != 0 {
            // skip out while text still remains in buffer, leaving it for
            // next frame
            c.wait -= 1;
            break;
        }

        // find a \n or ; line break
        let mut quotes = 0;
        let mut i = 0;
        while i < c.text.len() {
            let ch = c.text[i];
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
        if i >= MAX_CMD_LINE - 1 {
            i = MAX_CMD_LINE - 1;
        }
        for (d, &b) in line.iter_mut().zip(&c.text[..i]) {
            *d = b as c_char;
        }
        line[i] = 0;

        // delete the text from the command buffer and move remaining
        // commands down: commands (exec) can insert data at the beginning
        if i == c.text.len() {
            c.text.clear();
        } else {
            c.text.drain(..=i);
        }

        Cmd_ExecuteString(line.as_ptr())?;
    }
    Ok(())
}

pub unsafe fn Cmd_Exec_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf!(c!("exec <filename> : execute a script file\n"));
        return Ok(());
    }
    let mut filename = [0 as c_char; MAX_QPATH];
    Q_strncpyz(filename.as_mut_ptr(), Cmd_Argv(1), MAX_QPATH as c_int);
    COM_DefaultExtension(filename.as_mut_ptr(), MAX_QPATH as c_int, c!(".cfg"));
    let mut f: *mut c_void = null_mut();
    FS_ReadFile(filename.as_ptr(), &mut f)?;
    if f.is_null() {
        com_printf!(c!("couldn't exec %s\n"), Cmd_Argv(1));
        return Ok(());
    }
    com_printf!(c!("execing %s\n"), Cmd_Argv(1));
    Cbuf_InsertText(f as *const c_char);
    FS_FreeFile(f)?;
    Ok(())
}

/// Inserts the current value of a variable as command text.
pub unsafe fn Cmd_Vstr_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf!(c!("vstr <variablename> : execute a variable command\n"));
        return Ok(());
    }
    let v = Cvar_VariableString(Cmd_Argv(1));
    Cbuf_InsertText(va!(c!("%s\n") as *mut c_char, v));
    Ok(())
}

/// Prints the rest of the line to the console.
pub unsafe fn Cmd_Echo_f() -> ComResult<()> {
    for i in 1..Cmd_Argc() {
        com_printf!(c!("%s "), Cmd_Argv(i));
    }
    com_printf!(c!("\n"));
    Ok(())
}

pub extern "C-unwind" fn Cmd_Argc() -> c_int {
    st().argc as c_int
}

pub extern "C-unwind" fn Cmd_Argv(arg: c_int) -> *mut c_char {
    let c = st();
    if arg as u32 >= c.argc as u32 {
        return c!("") as *mut c_char;
    }
    c.argv(arg as usize)
}

/// For the VMs, which can't have pointers returned to them.
pub unsafe extern "C-unwind" fn Cmd_ArgvBuffer(arg: c_int, buffer: *mut c_char, buffer_length: c_int) {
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

/// argv[from..] as one string in buf.
fn join_args(buf: &mut [c_char], tokenized: &[c_char], argv: &[usize], from: usize) -> *mut c_char {
    buf[0] = 0;
    let mut len = 0;
    for i in from..argv.len() {
        // SAFETY: argv's strings are NUL-terminated in tokenized
        unsafe { cat(buf, &mut len, tokenized[argv[i]..].as_ptr()) };
        if i != argv.len() - 1 {
            unsafe { cat(buf, &mut len, c!(" ")) };
        }
    }
    buf.as_mut_ptr()
}

/// argv(1) to argv(argc()-1) as one string.
pub unsafe extern "C-unwind" fn Cmd_Args() -> *mut c_char {
    let c = st();
    join_args(&mut c.args, &c.tokenized, &c.argv[..c.argc], 1)
}

/// argv(arg) to argv(argc()-1) as one string.
pub unsafe extern "C-unwind" fn Cmd_ArgsFrom(arg: c_int) -> *mut c_char {
    let c = st();
    join_args(&mut c.args_from, &c.tokenized, &c.argv[..c.argc], arg.max(0) as usize)
}

pub unsafe extern "C-unwind" fn Cmd_ArgsBuffer(buffer: *mut c_char, buffer_length: c_int) {
    Q_strncpyz(buffer, Cmd_Args(), buffer_length);
}

/// The unmodified command string, for rcon to send without altering the
/// quoting.
pub extern "C-unwind" fn Cmd_Cmd() -> *mut c_char {
    st().cmd.as_mut_ptr()
}

/// Splits text into argv: whitespace separates tokens, "quotes" group
/// them (no \" escaping), // and /* */ are comments. The tokens are copied
/// into a buffer with NULs between them.
pub unsafe extern "C-unwind" fn Cmd_TokenizeString(text_in: *const c_char) {
    let c = st();
    // clear previous args
    c.argc = 0;
    if text_in.is_null() {
        return;
    }
    Q_strncpyz(c.cmd.as_mut_ptr(), text_in, BIG_INFO_STRING as c_int);

    let out = &mut c.tokenized;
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
        if c.argc == MAX_STRING_TOKENS {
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
            c.argv[c.argc] = o;
            c.argc += 1;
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
        c.argv[c.argc] = o;
        c.argc += 1;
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

/// Cmd_AddCommand for the renderer and the platform (by name, xcommand_t)
#[no_mangle]
pub unsafe extern "C-unwind" fn Cmd_AddCommand(cmd_name: *const c_char, function: XCommand) {
    add_command(cmd_name, function.map(Command::Raw))
}

/// Cmd_AddCommand: an engine command, or (None) a completion-only name
pub unsafe fn cmd_add_command(cmd_name: *const c_char, function: Option<CmdFn>) {
    add_command(cmd_name, function.map(Command::Engine))
}

unsafe fn add_command(cmd_name: *const c_char, function: Option<Command>) {
    let c = st();
    // fail if the command already exists
    if c.find(cmd_name).is_some() {
        // allow completion-only commands to be silently doubled
        if function.is_some() {
            com_printf!(c!("Cmd_AddCommand: %s already defined\n"), cmd_name);
        }
        return;
    }
    c.functions.push(CmdFunction { name: CStr::from_ptr(cmd_name).into(), function });
}

pub unsafe extern "C-unwind" fn Cmd_RemoveCommand(cmd_name: *const c_char) {
    let c = st();
    if let Some(i) = c.find(cmd_name) {
        c.functions.remove(i);
    }
}

pub unsafe extern "C-unwind" fn Cmd_CommandCompletion(callback: Option<unsafe extern "C-unwind" fn(*const c_char)>) {
    let Some(f) = callback else { return };
    // the callback gets the names one at a time; it doesn't touch the
    // table, but take the state again each time all the same
    let mut i = st().functions.len();
    while i > 0 {
        i -= 1;
        let Some(cmd) = st().functions.get(i) else { break };
        f(cmd.name.as_ptr());
    }
}

/// Runs one complete command line: a registered command, a cvar, a cgame,
/// game or ui command, or else it goes to the server.
pub unsafe fn Cmd_ExecuteString(text: *const c_char) -> ComResult<()> {
    Cmd_TokenizeString(text);
    let c = st();
    if c.argc == 0 {
        return Ok(()); // no tokens
    }

    // check registered command functions
    let arg0 = c.argv(0);
    if let Some(i) = c.functions.iter().rposition(|f| Q_stricmp(arg0, f.name.as_ptr()) == 0) {
        // move it to the head of the list, to be found sooner next time
        let cmd = c.functions.remove(i);
        let function = cmd.function;
        c.functions.push(cmd);
        match function {
            // let the cgame or game handle it
            None => {}
            Some(Command::Engine(f)) => return f(),
            Some(Command::Raw(f)) => {
                f();
                return Ok(());
            }
        }
    }

    if Cvar_Command()? != 0 {
        return Ok(());
    }
    let running = |c: &CvarCell| c.try_get().is_some_and(|c| c.integer() != 0);
    if running(&com_cl_running) && crate::host::client().game_command()? {
        return Ok(());
    }
    if running(&com_sv_running) && crate::host::server().game_command()? {
        return Ok(());
    }
    if running(&com_cl_running) && crate::host::client().ui_game_command()? {
        return Ok(());
    }
    // send it as a server command if we are connected; usually a chat
    // message
    crate::host::client().forward_command_to_server(text)
}

pub unsafe fn Cmd_List_f() -> ComResult<()> {
    let match_ = if Cmd_Argc() > 1 { Cmd_Argv(1) } else { null_mut() };
    let mut i: c_int = 0;
    for cmd in st().functions.iter().rev() {
        if match_.is_null() || Com_Filter(match_, cmd.name.as_ptr() as *mut c_char, 0) != 0 {
            com_printf!(c!("%s\n"), cmd.name.as_ptr());
            i += 1;
        }
    }
    com_printf!(c!("%i commands\n"), i);
    Ok(())
}

pub unsafe extern "C-unwind" fn Cmd_Init() {
    cmd_add_command(c!("cmdlist"), Some(Cmd_List_f));
    cmd_add_command(c!("exec"), Some(Cmd_Exec_f));
    cmd_add_command(c!("vstr"), Some(Cmd_Vstr_f));
    cmd_add_command(c!("echo"), Some(Cmd_Echo_f));
    cmd_add_command(c!("wait"), Some(Cmd_Wait_f));
}
