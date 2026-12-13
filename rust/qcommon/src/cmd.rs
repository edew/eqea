//! cmd.c: the command buffer, the tokenizer and the command table.
//!
//! Every result the C gives on input the engine can produce is kept,
//! including its oddities: bytes 0x80 and up count as whitespace (char is
//! signed), a command line longer than 1023 characters is cut there and
//! its remainder runs as the next command, and a matched command moves to
//! the head of the list. Where the C writes past a buffer (Cmd_Args on a
//! line longer than 1023 characters, the tokenizer on more than 9216),
//! this stops at the end of the buffer instead.
//!
//! The state's guard is never held while a command runs (which can come
//! back in here).

use q3shared::com_err;
use q3shared::cvar::CvarCell;
use q3shared::error::ComResult;
use q3shared::global::{Entered, Global};
use q3shared::q_shared::{com_printf, COM_DefaultExtension, Q_stricmp, Q_strncpyz};
use q3shared::c;
use std::ffi::{c_char, c_int, CStr, CString};

use crate::common::{com_cl_running, com_sv_running};
use crate::common::{Com_Filter, ERR_FATAL};
use crate::cvar::{Cvar_Command, Cvar_VariableString};
use crate::files::FS_ReadFile;

/// An engine console command's function: its error is returned.
pub type CmdFn = fn() -> ComResult<()>;

/// What a command runs.
#[derive(Clone, Copy)]
enum Command {
    /// an engine command: its error is returned
    Engine(CmdFn),
    /// a command of the renderer or the platform, which cannot return one
    /// (it raises)
    Raw(fn()),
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
#[derive(Clone)]
pub struct CmdState {
    /// cmd_wait: frames left before the buffer runs again
    wait: c_int,
    /// cmd_text: the buffered text (its length is cmd_text.cursize)
    text: Vec<u8>,
    /// cmd_text.maxsize: 0 until Cbuf_Init, as in the C
    maxsize: usize,
    /// offsets of argv's strings in `tokenized`
    argv: Vec<usize>,
    /// the tokens, NUL-separated (at most BIG_INFO_STRING + MAX_STRING_TOKENS
    /// bytes)
    tokenized: Vec<u8>,
    /// the original command we received (no token processing)
    cmd: Vec<u8>,
    /// the command table, newest (or most recently matched) last: the C's
    /// list head is the end of the Vec
    functions: Vec<CmdFunction>,
}

/// cmd_function_t in cmd.c.
#[derive(Clone)]
struct CmdFunction {
    name: CString,
    /// None: completion only, the cgame or game handles it
    function: Option<Command>,
}

q3shared::global!(static CMD: CmdState = CmdState {
    wait: 0,
    text: Vec::new(),
    maxsize: 0,
    argv: Vec::new(),
    tokenized: Vec::new(),
    cmd: Vec::new(),
    functions: Vec::new(),
};);

/// The state, for one call that doesn't run commands.
fn st() -> Entered<'static, CmdState> {
    CMD.enter()
}

/// Forget every command and the buffer, for tests.
#[cfg(test)]
pub fn reset_for_tests() {
    let mut c = st();
    c.wait = 0;
    c.text = Vec::new();
    c.maxsize = 0;
    c.argv.clear();
    c.functions = Vec::new();
}

impl CmdState {
    /// argv(i)'s bytes (without the NUL)
    fn arg(&self, i: usize) -> &[u8] {
        let rest = &self.tokenized[self.argv[i]..];
        &rest[..rest.iter().position(|&b| b == 0).unwrap_or(rest.len())]
    }

    /// The command table from the C list's head (the end of the Vec).
    fn find(&self, name: &CStr) -> Option<usize> {
        self.functions.iter().rposition(|f| f.name.as_c_str() == name)
    }
}

/// The C's `*p <= ' '` on a signed char.
fn is_space(b: u8) -> bool {
    (b as c_char) <= b' ' as c_char
}

/// The bytes as a C string (up to the first NUL, as C reads a buffer).
fn to_cstring(mut bytes: Vec<u8>) -> CString {
    if let Some(n) = bytes.iter().position(|&b| b == 0) {
        bytes.truncate(n);
    }
    CString::new(bytes).unwrap_or_default()
}

/// Execution of the rest of the buffer waits for the next frame, for
/// binds like "+attack ; wait ; -attack".
pub fn Cmd_Wait_f() -> ComResult<()> {
    let wait = if Cmd_Argc() == 2 { q3shared::libc::c_atoi(&Cmd_Argv(1)) } else { 1 };
    st().wait = wait;
    Ok(())
}

pub fn Cbuf_Init() {
    let mut c = st();
    c.text = Vec::with_capacity(MAX_CMD_BUFFER);
    c.maxsize = MAX_CMD_BUFFER;
}

/// Adds text at the end of the buffer; does not add a final \n.
pub fn Cbuf_AddText(text: &CStr) {
    let text = text.to_bytes();
    let overflow = {
        let mut c = st();
        if c.text.len() + text.len() >= c.maxsize {
            true
        } else {
            c.text.extend_from_slice(text);
            false
        }
    };
    if overflow {
        com_printf(c"Cbuf_AddText: overflow\n");
    }
}

/// Adds text, and a \n, immediately after the current command.
pub fn Cbuf_InsertText(text: &CStr) {
    let text = text.to_bytes();
    let overflow = {
        let mut c = st();
        if text.len() + 1 + c.text.len() > c.maxsize {
            true
        } else {
            c.text.splice(0..0, text.iter().copied().chain([b'\n']));
            false
        }
    };
    if overflow {
        com_printf(c"Cbuf_InsertText overflowed\n");
    }
}

/// EXEC_NOW runs `text` (or, if it is empty, the buffer), EXEC_INSERT and
/// EXEC_APPEND add it to the buffer.
pub fn Cbuf_ExecuteText(exec_when: c_int, text: &CStr) -> ComResult<()> {
    match exec_when {
        EXEC_NOW => {
            if !text.is_empty() {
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

pub fn Cbuf_Execute() -> ComResult<()> {
    loop {
        let line = {
            let mut c = st();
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
            let line = to_cstring(c.text[..i].to_vec());

            // delete the text from the command buffer and move remaining
            // commands down: commands (exec) can insert data at the beginning
            if i == c.text.len() {
                c.text.clear();
            } else {
                c.text.drain(..=i);
            }
            line
        };

        Cmd_ExecuteString(&line)?;
    }
    Ok(())
}

pub fn Cmd_Exec_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf(c"exec <filename> : execute a script file\n");
        return Ok(());
    }
    let arg1 = Cmd_Argv(1);
    let mut filename = [0 as c_char; MAX_QPATH];
    Q_strncpyz(&mut filename, &arg1);
    COM_DefaultExtension(&mut filename, c".cfg");
    let Some(f) = FS_ReadFile(&q3core::cstr_raw::cstr(&filename))? else {
        com_printf(&cat(&[b"couldn't exec ", arg1.to_bytes(), b"\n"]));
        return Ok(());
    };
    com_printf(&cat(&[b"execing ", arg1.to_bytes(), b"\n"]));
    Cbuf_InsertText(&to_cstring(f));
    Ok(())
}

/// The pieces joined into one C string
fn cat(parts: &[&[u8]]) -> CString {
    CString::new(parts.concat()).unwrap_or_default()
}

/// Inserts the current value of a variable as command text.
pub fn Cmd_Vstr_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf(c"vstr <variablename> : execute a variable command\n");
        return Ok(());
    }
    let v = Cvar_VariableString(&Cmd_Argv(1));
    Cbuf_InsertText(&cat(&[v.to_bytes(), b"\n"]));
    Ok(())
}

/// Prints the rest of the line to the console.
pub fn Cmd_Echo_f() -> ComResult<()> {
    for i in 1..Cmd_Argc() {
        com_printf(&cat(&[Cmd_Argv(i).to_bytes(), b" "]));
    }
    com_printf(c"\n");
    Ok(())
}

pub fn Cmd_Argc() -> c_int {
    st().argv.len() as c_int
}

/// argv(arg), or "" past the end.
pub fn Cmd_Argv(arg: c_int) -> CString {
    let c = st();
    if arg as u32 >= c.argv.len() as u32 {
        return CString::default();
    }
    CString::new(c.arg(arg as usize)).unwrap_or_default()
}

/// For the VMs, which can't have pointers returned to them.
pub fn Cmd_ArgvBuffer(arg: c_int, buffer: &mut [c_char]) {
    Q_strncpyz(buffer, &Cmd_Argv(arg));
}

/// argv[from..] joined by spaces, in a buffer of `size` (the C's
/// strcat-style cat stops one short of the end).
fn join_args(c: &CmdState, from: usize, size: usize) -> CString {
    let mut out: Vec<u8> = Vec::new();
    let argc = c.argv.len();
    for i in from..argc {
        for &b in c.arg(i) {
            if out.len() >= size - 1 {
                break;
            }
            out.push(b);
        }
        if i != argc - 1 && out.len() < size - 1 {
            out.push(b' ');
        }
    }
    to_cstring(out)
}

/// argv(1) to argv(argc()-1) as one string.
pub fn Cmd_Args() -> CString {
    join_args(&st(), 1, MAX_STRING_CHARS)
}

/// argv(arg) to argv(argc()-1) as one string.
pub fn Cmd_ArgsFrom(arg: c_int) -> CString {
    join_args(&st(), arg.max(0) as usize, BIG_INFO_STRING)
}

pub fn Cmd_ArgsBuffer(buffer: &mut [c_char]) {
    Q_strncpyz(buffer, &Cmd_Args());
}

/// The unmodified command string, for rcon to send without altering the
/// quoting.
pub fn Cmd_Cmd() -> CString {
    to_cstring(st().cmd.clone())
}

/// Splits text into argv: whitespace separates tokens, "quotes" group
/// them (no \" escaping), // and /* */ are comments. The tokens are copied
/// into a buffer with NULs between them.
pub fn Cmd_TokenizeString(text_in: &CStr) {
    let mut guard = st();
    let c: &mut CmdState = &mut guard;
    // clear previous args
    c.argv.clear();
    c.tokenized.clear();

    // the original command, cut to BIG_INFO_STRING - 1
    let text = text_in.to_bytes();
    c.cmd = text[..text.len().min(BIG_INFO_STRING - 1)].to_vec();

    const END: usize = BIG_INFO_STRING + MAX_STRING_TOKENS;
    let at = |i: usize| text.get(i).copied().unwrap_or(0);
    let mut p = 0usize;
    // the C has no limit here; stop when the buffer is full
    macro_rules! put {
        ($b:expr) => {{
            if c.tokenized.len() == END {
                c.tokenized[END - 1] = 0;
                return;
            }
            c.tokenized.push($b);
        }};
    }
    loop {
        if c.argv.len() == MAX_STRING_TOKENS {
            return; // this is usually something malicious
        }
        loop {
            // skip whitespace
            while at(p) != 0 && is_space(at(p)) {
                p += 1;
            }
            if at(p) == 0 {
                return; // all tokens parsed
            }
            // skip // comments
            if at(p) == b'/' && at(p + 1) == b'/' {
                return;
            }
            // skip /* */ comments
            if at(p) == b'/' && at(p + 1) == b'*' {
                while at(p) != 0 && (at(p) != b'*' || at(p + 1) != b'/') {
                    p += 1;
                }
                if at(p) == 0 {
                    return;
                }
                p += 2;
            } else {
                break; // ready to parse a token
            }
        }

        // quoted strings
        if at(p) == b'"' {
            c.argv.push(c.tokenized.len());
            p += 1;
            while at(p) != 0 && at(p) != b'"' {
                put!(at(p));
                p += 1;
            }
            put!(0);
            if at(p) == 0 {
                return;
            }
            p += 1;
            continue;
        }

        // regular token: up to whitespace, a quote or a comment
        c.argv.push(c.tokenized.len());
        while !is_space(at(p)) {
            if at(p) == b'"' {
                break;
            }
            if at(p) == b'/' && (at(p + 1) == b'/' || at(p + 1) == b'*') {
                break;
            }
            put!(at(p));
            p += 1;
        }
        put!(0);
        if at(p) == 0 {
            return;
        }
    }
}

/// Cmd_AddCommand: an engine command
pub fn Cmd_AddCommand(cmd_name: &CStr, function: CmdFn) {
    add_command(cmd_name, Some(Command::Engine(function)))
}

/// Cmd_AddCommand for the renderer and the platform, whose commands cannot
/// return an error (it is raised)
pub fn Cmd_AddCommandRaw(cmd_name: &CStr, function: fn()) {
    add_command(cmd_name, Some(Command::Raw(function)))
}

/// Cmd_AddCommand(name, NULL): a name for completion only; the cgame or
/// game handles the command
pub fn Cmd_AddCommandCompletionOnly(cmd_name: &CStr) {
    add_command(cmd_name, None)
}

fn add_command(cmd_name: &CStr, function: Option<Command>) {
    let exists = {
        let mut c = st();
        // fail if the command already exists
        if c.find(cmd_name).is_some() {
            true
        } else {
            c.functions.push(CmdFunction { name: cmd_name.to_owned(), function });
            false
        }
    };
    // allow completion-only commands to be silently doubled
    if exists && function.is_some() {
        com_printf(&cat(&[b"Cmd_AddCommand: ", cmd_name.to_bytes(), b" already defined\n"]));
    }
}

pub fn Cmd_RemoveCommand(cmd_name: &CStr) {
    let mut c = st();
    if let Some(i) = c.find(cmd_name) {
        c.functions.remove(i);
    }
}

/// Calls `callback` with every command's name, newest first.
pub fn Cmd_CommandCompletion(callback: &mut dyn FnMut(&CStr)) {
    let names: Vec<CString> = st().functions.iter().rev().map(|f| f.name.clone()).collect();
    for n in &names {
        callback(n);
    }
}

/// Runs one complete command line: a registered command, a cvar, a cgame,
/// game or ui command, or else it goes to the server.
pub fn Cmd_ExecuteString(text: &CStr) -> ComResult<()> {
    Cmd_TokenizeString(text);
    let function = {
        let mut c = st();
        if c.argv.is_empty() {
            return Ok(()); // no tokens
        }
        // check registered command functions
        let arg0 = CString::new(c.arg(0)).unwrap_or_default();
        match c.functions.iter().rposition(|f| Q_stricmp(&arg0, &f.name) == 0) {
            Some(i) => {
                // move it to the head of the list, to be found sooner next time
                let cmd = c.functions.remove(i);
                let function = cmd.function;
                c.functions.push(cmd);
                function
            }
            None => None,
        }
    };
    match function {
        // let the cgame or game handle it
        None => {}
        Some(Command::Engine(f)) => return f(),
        Some(Command::Raw(f)) => {
            f();
            return Ok(());
        }
    }

    if Cvar_Command()? {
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

pub fn Cmd_List_f() -> ComResult<()> {
    let match_ = (Cmd_Argc() > 1).then(|| Cmd_Argv(1));
    let names: Vec<CString> = st().functions.iter().rev().map(|f| f.name.clone()).collect();
    let mut i: c_int = 0;
    for name in &names {
        if match_.as_ref().is_none_or(|m| Com_Filter(m, name, 0) != 0) {
            com_printf(&cat(&[name.to_bytes(), b"\n"]));
            i += 1;
        }
    }
    com_printf(&cat(&[i.to_string().as_bytes(), b" commands\n"]));
    Ok(())
}

pub fn Cmd_Init() {
    Cmd_AddCommand(c"cmdlist", Cmd_List_f);
    Cmd_AddCommand(c"exec", Cmd_Exec_f);
    Cmd_AddCommand(c"vstr", Cmd_Vstr_f);
    Cmd_AddCommand(c"echo", Cmd_Echo_f);
    Cmd_AddCommand(c"wait", Cmd_Wait_f);
}
