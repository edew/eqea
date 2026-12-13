//! Com_InitJournaling: the `journal` cvar (0 off, 1 record, 2 replay) and
//! the two files, `journal.dat` and `journaldata.dat` in fs_homepath's game
//! directory, written and read through the filesystem as id's were. What
//! they record is q3host::journal's.
//!
//! On top of id's, for the edit-run loop (README: "The plan"):
//! - `journal_name NAME` names the files `NAME-journal.dat` and
//!   `NAME-journaldata.dat` instead (a `.dat` file is one a restricted or
//!   pure client may read from a directory).
//! - `journal_last 1` (the default of an engine that is not dedicated)
//!   records a run that is not otherwise journaled as `last`: the journal
//!   of the whole session survives the run (a crash too: each record is
//!   flushed), and the next run can play it again.
//! - `journal_seek WHEN` (`end`, or a time in the journal's clock, in ms)
//!   makes a replay go live where it says instead of quitting at the end of
//!   the recording: the files are cut there and go on recording.
//! - `+replay NAME` and `+seek WHEN` on the command line say all of that
//!   (`journal 2`, the name, the seek; `end` by default), and with no such
//!   journal, record it; `quake3 +replay last +seek end` after a rebuild is
//!   the same session, under the new code, live where it stopped.
//! - the first record of the data file is the command line's startup
//!   commands (`+map q3dm1`): a replay plays the recording's, not its own.
//! - `savestate NAME` writes `NAME-state.dat` (the journal so far, and the
//!   command line) into the home directory and `+loadstate NAME` replays
//!   it as `last` and goes live at its end. A state is a prefix of a
//!   journal, not a dump of the engine's memory: the engine is a function
//!   of its journal, and loading is the replay (which runs at CPU speed).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, CStr, CString};

use q3host::journal::{self, Io, Mode};
use q3shared::cvar::CvarCell;
use q3shared::error::ComResult;

use q3shared::{c, com_printf};

use crate::cmd::{Cmd_AddCommand, Cmd_Argc, Cmd_Argv};
use crate::common::{
    Com_FrameNumber, Com_ReplaceStartupCommands, Com_StartupCommands, Com_StartupLines, Com_StartupVariable, Com_TakeStartupCommand, com_frameTime,
};
use crate::cvar::{Cvar_Get, Cvar_Set};
use crate::files::{
    FileHandle, FS_FCloseFile, FS_FOpenFileRead, FS_FOpenFileWrite, FS_FTell, FS_ForceFlush, FS_Read, FS_ReadFile, FS_Seek,
    FS_WriteFile, FS_SEEK_SET, FS_Write,
};

const CVAR_INIT: std::ffi::c_int = 16;

pub static com_journal: CvarCell = CvarCell::new();
static journal_name: CvarCell = CvarCell::new();
static journal_last: CvarCell = CvarCell::new();
static journal_seek: CvarCell = CvarCell::new();

/// A journal file as a filesystem handle
struct FsFile {
    handle: FileHandle,
    name: CString,
}

impl FsFile {
    fn at(&self, handle: FileHandle) -> FsFile {
        FsFile { handle, name: self.name.clone() }
    }
}

impl Io for FsFile {
    fn write(&mut self, data: &[u8]) {
        if !matches!(FS_Write(data, self.handle), Ok(n) if n as usize == data.len()) {
            q3host::platform().error(c"journal: error writing to the journal file");
        }
    }
    fn read(&mut self, buf: &mut [u8]) -> bool {
        matches!(FS_Read(buf, self.handle), Ok(n) if n as usize == buf.len())
    }
    fn flush(&mut self) {
        let _ = FS_ForceFlush(self.handle);
    }
    fn position(&mut self) -> Option<u64> {
        FS_FTell(self.handle).ok().and_then(|p| u64::try_from(p).ok())
    }
    fn contents(&mut self) -> Option<Vec<u8>> {
        let at = self.position()? as usize;
        let (len, h) = FS_FOpenFileRead(&self.name, 1).ok()?;
        if h == 0 {
            return None;
        }
        let mut all = vec![0u8; (len.max(0) as usize).min(at)];
        let ok = matches!(FS_Read(&mut all, h), Ok(n) if n as usize == all.len());
        let _ = FS_FCloseFile(h);
        ok.then_some(all)
    }
    fn to_record(&mut self, keep: u64) -> bool {
        let mut prefix = vec![0u8; keep as usize];
        if !matches!(FS_Seek(self.handle, 0, FS_SEEK_SET), Ok(0)) || !self.read(&mut prefix) {
            return false;
        }
        let _ = FS_FCloseFile(self.handle);
        self.handle = 0;
        match FS_FOpenFileWrite(&self.name) {
            Ok(h) if h != 0 => {
                self.handle = h;
                self.write(&prefix);
                self.flush();
                true
            }
            _ => false,
        }
    }
    fn close(&mut self) {
        let _ = FS_FCloseFile(self.handle);
    }
    /// The handle is the engine's own (its filesystem state is copied with
    /// it): the same number is the copy's file
    fn boxed_clone(&self) -> Box<dyn Io> {
        Box::new(self.at(self.handle))
    }
}

fn file_names(name: &str) -> (CString, CString) {
    if name.is_empty() {
        (c"journal.dat".to_owned(), c"journaldata.dat".to_owned())
    } else {
        (CString::new(format!("{name}-journal.dat")).unwrap_or_default(), CString::new(format!("{name}-journaldata.dat")).unwrap_or_default())
    }
}

fn open(mode: Mode, name: &CStr) -> ComResult<Option<Box<dyn Io>>> {
    let h = if mode == Mode::Record {
        FS_FOpenFileWrite(name)?
    } else {
        FS_FOpenFileRead(name, 1)?.1
    };
    if h != 0 && mode == Mode::Record {
        FS_ForceFlush(h)?; // a killed run keeps what it recorded
    }
    Ok((h != 0).then(|| Box::new(FsFile { handle: h, name: name.to_owned() }) as Box<dyn Io>))
}

/// `journal_seek`'s value: a time in ms, or `end`
fn parse_seek(s: &str) -> Option<c_int> {
    match s.trim() {
        "" => None,
        "end" => Some(c_int::MAX),
        t => t.parse().ok(),
    }
}

/// A journal name that is a plain file name
fn plain(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.contains("..")
}

pub fn Com_InitJournaling() -> ComResult<()> {
    for v in [c"journal", c"journal_name", c"journal_last", c"journal_seek"] {
        Com_StartupVariable(Some(v))?;
    }
    com_journal.set(Some(Cvar_Get(c"journal", c"0", CVAR_INIT)?));
    journal_name.set(Some(Cvar_Get(c"journal_name", c"", CVAR_INIT)?));
    let last_default: &CStr = if crate::host::is_dedicated() { c"0" } else { c"1" };
    journal_last.set(Some(Cvar_Get(c"journal_last", last_default, CVAR_INIT)?));
    journal_seek.set(Some(Cvar_Get(c"journal_seek", c"", CVAR_INIT)?));
    Cmd_AddCommand(c"savestate", Com_SaveState_f);
    Cmd_AddCommand(c"loadstate", Com_LoadState_f);
    Cmd_AddCommand(c"seek", Com_Seek_f);
    Cmd_AddCommand(c"rewind", Com_Rewind_f);

    // the command line's way of saying it
    let mut asked = false;
    if let Some(state) = Com_TakeStartupCommand(c"loadstate") {
        if let Some(name) = state.first().and_then(|n| n.to_str().ok()).filter(|n| plain(n)) {
            if load_state(name)? {
                Cvar_Set(c"journal", c"2")?;
                Cvar_Set(c"journal_name", c"last")?;
                Cvar_Set(c"journal_seek", c"end")?;
                asked = true;
            }
        }
    }
    if let Some(args) = Com_TakeStartupCommand(c"replay") {
        if let Some(name) = args.first().and_then(|n| n.to_str().ok()).filter(|n| plain(n)) {
            Cvar_Set(c"journal", c"2")?;
            Cvar_Set(c"journal_name", &CString::new(name).unwrap_or_default())?;
            if journal_seek.get().string().is_empty() {
                Cvar_Set(c"journal_seek", c"end")?;
            }
            asked = true;
        }
    }
    if let Some(args) = Com_TakeStartupCommand(c"seek") {
        if let Some(when) = args.first() {
            Cvar_Set(c"journal_seek", when)?;
        }
    }

    let mut mode = match com_journal.get().integer() {
        1 => Mode::Record,
        2 => Mode::Replay,
        _ => Mode::Off,
    };
    let name = journal_name.get().string().to_string_lossy().into_owned();
    if mode == Mode::Off && journal_last.get().integer() != 0 {
        // a run that is not otherwise journaled is `last`
        mode = Mode::Record;
        Cvar_Set(c"journal", c"1")?;
        Cvar_Set(c"journal_name", c"last")?;
        return start_journal(mode, "last", None, false);
    }
    if mode == Mode::Off {
        return Ok(());
    }
    let seek = (mode == Mode::Replay).then(|| parse_seek(&journal_seek.get().string().to_string_lossy())).flatten();
    start_journal(mode, &name, seek, asked)
}

/// Opens the files and starts the journal. A replay that was asked for on
/// the command line (`record_if_none`) with no journal to play records one.
fn start_journal(mut mode: Mode, name: &str, seek: Option<c_int>, record_if_none: bool) -> ComResult<()> {
    let (events_name, data_name) = file_names(name);
    if mode == Mode::Replay && record_if_none && !FS_FileExists_both(&events_name, &data_name) {
        com_printf!(c!("No journal %s to replay: recording one\n"), events_name);
        mode = Mode::Record;
        Cvar_Set(c"journal", c"1")?;
    }
    if mode == Mode::Record {
        com_printf!(c!("Journaling events\n"));
    } else {
        com_printf!(c!("Replaying journaled events\n"));
    }
    let files = (open(mode, &events_name)?, open(mode, &data_name)?);
    if let (Some(events), Some(data)) = files {
        // the session's own commands (+map ...) are the journal's first record,
        // and in a replay the recording's replace the command line's
        let mine: Vec<u8> = Com_StartupCommands().iter().flat_map(|l| l.as_bytes().iter().copied().chain([b'\n'])).collect();
        if let Some(played) = journal::start(mode, events, data, seek, &mine) {
            if mode == Mode::Replay {
                Com_ReplaceStartupCommands(played.split(|&b| b == b'\n').filter(|l| !l.is_empty()).filter_map(|l| CString::new(l).ok()).collect());
            }
            return Ok(());
        }
    }
    Cvar_Set(c"journal", c"0")?;
    com_printf!(c!("Couldn't open journal files\n"));
    Ok(())
}

#[allow(non_snake_case)]
fn FS_FileExists_both(a: &CStr, b: &CStr) -> bool {
    [a, b].iter().all(|n| match FS_FOpenFileRead(n, 1) {
        Ok((_, h)) if h != 0 => {
            let _ = FS_FCloseFile(h);
            true
        }
        _ => false,
    })
}

const STATE_MAGIC: &[u8; 8] = b"Q3SAVE01";

fn put_bytes(out: &mut Vec<u8>, b: &[u8]) {
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(b);
}

/// A saved state: what `savestate` writes
struct SavedState {
    frame: c_int,
    time: c_int,
    command_line: Vec<Vec<u8>>,
    events: Vec<u8>,
    data: Vec<u8>,
}

impl SavedState {
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = STATE_MAGIC.to_vec();
        out.extend_from_slice(&self.frame.to_le_bytes());
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&(self.command_line.len() as u32).to_le_bytes());
        for l in &self.command_line {
            put_bytes(&mut out, l);
        }
        put_bytes(&mut out, &self.events);
        put_bytes(&mut out, &self.data);
        out
    }

    fn from_bytes(b: &[u8]) -> Option<SavedState> {
        let mut at = 0usize;
        let mut take = |n: usize| -> Option<&[u8]> {
            let s = b.get(at..at.checked_add(n)?)?;
            at += n;
            Some(s)
        };
        if take(8)? != STATE_MAGIC {
            return None;
        }
        let u32_of = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        let frame = u32_of(take(4)?) as c_int;
        let time = u32_of(take(4)?) as c_int;
        let lines = u32_of(take(4)?) as usize;
        let mut command_line = Vec::new();
        for _ in 0..lines.min(4096) {
            let n = u32_of(take(4)?) as usize;
            command_line.push(take(n)?.to_vec());
        }
        let n = u32_of(take(4)?) as usize;
        let events = take(n)?.to_vec();
        let n = u32_of(take(4)?) as usize;
        let data = take(n)?.to_vec();
        Some(SavedState { frame, time, command_line, events, data })
    }
}

/// savestate NAME: the journal so far, as NAME.state
fn Com_SaveState_f() -> ComResult<()> {
    let name = Cmd_Argv(1);
    if Cmd_Argc() != 2 || !name.to_str().is_ok_and(plain) {
        com_printf!(c!("usage: savestate <name>\n"));
        return Ok(());
    }
    let Some((events, data)) = journal::so_far() else {
        com_printf!(c!("savestate: no journal is running (journal 1, or journal_last 1)\n"));
        return Ok(());
    };
    let state = SavedState {
        frame: Com_FrameNumber(),
        time: com_frameTime.load(std::sync::atomic::Ordering::Relaxed),
        command_line: Com_StartupLines().iter().map(|l| l.as_bytes().to_vec()).collect(),
        events,
        data,
    };
    if q3host::travel::enabled() {
        q3host::travel::request(q3host::travel::Request::Save(name.to_string_lossy().into_owned()));
    }
    let bytes = state.to_bytes();
    let file = CString::new(format!("{}-state.dat", name.to_string_lossy())).unwrap_or_default();
    FS_WriteFile(&file, &bytes)?;
    com_printf!(c!("Saved %s: frame %i, %i ms, %i bytes of journal\n"), file, state.frame, state.time, (state.events.len() + state.data.len()) as c_int);
    Ok(())
}

/// +loadstate NAME: NAME.state becomes the `last` journal, to be replayed
/// to its end. False (and a message) if it cannot be.
fn load_state(name: &str) -> ComResult<bool> {
    let file = CString::new(format!("{name}-state.dat")).unwrap_or_default();
    let Some(bytes) = FS_ReadFile(&file)? else {
        com_printf!(c!("loadstate: no %s\n"), file);
        return Ok(false);
    };
    let Some(state) = SavedState::from_bytes(&bytes) else {
        com_printf!(c!("loadstate: %s is not a saved state\n"), file);
        return Ok(false);
    };
    let (events_name, data_name) = file_names("last");
    FS_WriteFile(&events_name, &state.events)?;
    FS_WriteFile(&data_name, &state.data)?;
    // what the state was saved under: the command line, less what loads it
    let now: Vec<Vec<u8>> = Com_StartupLines().iter().map(|l| l.as_bytes().to_vec()).filter(|l| !l.is_empty()).collect();
    let saved: Vec<&Vec<u8>> = state.command_line.iter().filter(|l| !l.is_empty()).collect();
    if saved.iter().map(|l| l.as_slice()).ne(now.iter().map(|l| l.as_slice())) {
        com_printf!(c!("loadstate: %s was saved under another command line; the replay follows the journal, not this\n"), file);
    }
    com_printf!(c!("Loading %s: frame %i, %i ms\n"), file, state.frame, state.time);
    Ok(true)
}


/// A command that goes back in time needs the loop that runs the engine
fn travel_or_say(what: &str) -> bool {
    if q3host::travel::enabled() {
        return true;
    }
    com_printf!(c!("%s: this program keeps no timeline (quake3 does); start it with +replay last +seek MS\n"), CString::new(what).unwrap_or_default());
    false
}

/// seek MS: back to the time MS of the session's journal (the `statehash`
/// lines' clock). Goes forward only to where the session is.
fn Com_Seek_f() -> ComResult<()> {
    let arg = Cmd_Argv(1);
    let Some(ms) = (Cmd_Argc() == 2).then(|| arg.to_str().ok()).flatten().and_then(|a| a.parse::<c_int>().ok()) else {
        com_printf!(c!("usage: seek <ms>   (the journal's time: now is %i)\n"), q3host::journal::time());
        return Ok(());
    };
    if travel_or_say("seek") {
        q3host::travel::request(q3host::travel::Request::Seek(ms));
    }
    Ok(())
}

/// rewind [SECONDS]: back SECONDS (10) from now
fn Com_Rewind_f() -> ComResult<()> {
    let arg = Cmd_Argv(1);
    let secs = if Cmd_Argc() < 2 { Some(10.0) } else { arg.to_str().ok().and_then(|a| a.parse::<f64>().ok()) };
    let Some(secs) = secs.filter(|s| s.is_finite() && *s >= 0.0 && *s < 1e6) else {
        com_printf!(c!("usage: rewind [seconds]\n"));
        return Ok(());
    };
    if travel_or_say("rewind") {
        q3host::travel::request(q3host::travel::Request::Rewind((secs * 1000.0) as c_int));
    }
    Ok(())
}

/// loadstate NAME in a running quake3: back to the state `savestate NAME`
/// kept in memory, or to the time a state file of this session names
fn Com_LoadState_f() -> ComResult<()> {
    let name = Cmd_Argv(1);
    if Cmd_Argc() != 2 || !name.to_str().is_ok_and(plain) {
        com_printf!(c!("usage: loadstate <name>\n"));
        return Ok(());
    }
    if !q3host::travel::enabled() {
        com_printf!(c!("loadstate: this program keeps no timeline; start it with +loadstate %s\n"), name);
        return Ok(());
    }
    q3host::travel::request(q3host::travel::Request::Load(name.to_string_lossy().into_owned()));
    Ok(())
}

/// Where a saved state file of this session is: the time it was saved at
/// and how much of the events file it held, if the file is a prefix of the
/// session's own journal. (A state saved in another session is loaded by
/// `+loadstate` on the command line, which replays it.)
pub fn Com_SavedStatePosition(name: &str) -> Result<(c_int, u64), String> {
    let file = CString::new(format!("{name}-state.dat")).unwrap_or_default();
    let bytes = FS_ReadFile(&file).ok().flatten().ok_or_else(|| format!("no {}", file.to_string_lossy()))?;
    let state = SavedState::from_bytes(&bytes).ok_or_else(|| format!("{} is not a saved state", file.to_string_lossy()))?;
    let (events, data) = journal::so_far().ok_or("no journal is running")?;
    if !events.starts_with(&state.events) || !data.starts_with(&state.data) {
        return Err(format!("{} was saved in another session: start with +loadstate {name}", file.to_string_lossy()));
    }
    Ok((state.time, state.events.len() as u64))
}

/// The journal's two files become `events` and `data`: what a state kept
/// of them, to be played again from where the state was
pub fn Com_RewriteJournal(events: &[u8], data: &[u8]) -> bool {
    let name = journal_name.get().string().to_string_lossy().into_owned();
    let (events_name, data_name) = file_names(&name);
    FS_WriteFile(&events_name, events).is_ok() && FS_WriteFile(&data_name, data).is_ok()
}

/// A copy of the engine that was recording at `mark` goes back to it: it
/// plays the recording's two files from the mark (`rewrite`: first making
/// them what a state kept of them) and goes live after the events at the
/// journal time `seek`, or with `stop_at` once that many bytes of the events
/// file are played (the mark of the state, to go live at it). False (the
/// copy is as it was) if the files cannot be opened.
pub fn Com_ResumeJournal(mark: journal::Mark, seek: c_int, stop_at: Option<u64>, rewrite: Option<(&[u8], &[u8])>) -> bool {
    let name = journal_name.get().string().to_string_lossy().into_owned();
    let (events_name, data_name) = file_names(&name);
    // the journal as it was kept with the state, if it is not what is on disk
    if let Some((events, data)) = rewrite {
        if !Com_RewriteJournal(events, data) {
            return false;
        }
    }
    let open_at = |n: &CStr, at: u64| -> Option<Box<dyn Io>> {
        let (_, h) = FS_FOpenFileRead(n, 1).ok()?;
        if h == 0 {
            return None;
        }
        if at > 0 && !matches!(FS_Seek(h, at as std::ffi::c_long, FS_SEEK_SET), Ok(0)) {
            let _ = FS_FCloseFile(h);
            return None;
        }
        Some(Box::new(FsFile { handle: h, name: n.to_owned() }))
    };
    let (Some(events), Some(data)) = (open_at(&events_name, mark.events), open_at(&data_name, mark.data)) else {
        return false;
    };
    let Some((mut a, mut b)) = journal::resume(events, data, seek) else { return false };
    a.close();
    b.close();
    if let Some(at) = stop_at {
        journal::set_seek_position(at);
    }
    true
}

/// Com_Shutdown: writes what is pending and closes the files
pub fn Com_ShutdownJournaling() {
    journal::finish();
}
