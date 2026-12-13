//! id's `com_journal`, at the platform seam. [`platform()`](super::platform)
//! returns [`Journaled`], which forwards every [`Platform`] call to the
//! installed platform, and with `journal 1` records, or with `journal 2`
//! replays, each read the outside world answers:
//!
//! - `journal.dat`: every `sysEvent_t` Sys_GetEvent returned, with its time
//!   (what id's Com_GetRealEvent wrote). A run of SE_NONE events at one time
//!   (the frame limiter's spin) is one record with a repeat count.
//! - `journaldata.dat`: every other nondeterministic read, in call order, each
//!   with a tag: `Sys_Milliseconds` (the 25 or so reads outside the event
//!   loop), `time()` and the local time, host name lookups, the LAN test, and
//!   the `.cfg` files FS_ReadFile read (id's journal data file).
//!
//! In replay nothing real is asked: events and clock come from the journal,
//! packets are not sent and nothing sleeps, so a replay runs as fast as the
//! CPU allows. When the events run out the replay quits, unless it was
//! started with a seek ([`start`]'s `seek`): then it goes live where the
//! seek says (a time in the journal's clock, or its end): the files are cut
//! there and open for recording, the clock goes on from the journal's, and
//! the engine reads the machine again. So a journal of a session plus what
//! is played after replaying it is the journal of the whole.
//!
//! The files are written through [`Io`], which qcommon backs with the
//! filesystem. Both start with an 8-byte magic. Integers are little-endian.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, CStr, CString};
use std::sync::atomic::Ordering::Relaxed;

use q3types::{netadr_t, qtime_t, sysEvent_t, vec3_t, SE_CONSOLE, SE_NONE};

use super::{raw_platform as raw, Platform};

pub const MAGIC_EVENTS: &[u8; 8] = b"Q3JEVT01";
pub const MAGIC_DATA: &[u8; 8] = b"Q3JDAT02";

/// The cvar `journal`'s values
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Off = 0,
    Record = 1,
    Replay = 2,
}

/// A journal file: written or read in order
pub trait Io: Send {
    fn write(&mut self, data: &[u8]);
    /// Fills `buf`; false at the end of the file
    fn read(&mut self, buf: &mut [u8]) -> bool;
    fn flush(&mut self);
    /// How far into the file the engine is: the bytes written, or read so far
    fn position(&mut self) -> Option<u64> {
        None
    }
    /// What the file holds up to [`Io::position`]
    fn contents(&mut self) -> Option<Vec<u8>> {
        None
    }
    /// Cuts a replayed file to its first `keep` bytes and opens it for
    /// writing there (the replay goes live). False if it cannot.
    fn to_record(&mut self, _keep: u64) -> bool {
        false
    }
    /// Closes the file (Com_Shutdown: an `Io` is not closed by dropping it,
    /// so that dropping a copy of the engine closes nothing in another)
    fn close(&mut self) {}
    /// The same file at the same place, for a copy of the engine
    fn boxed_clone(&self) -> Box<dyn Io>;
}

impl Clone for Box<dyn Io> {
    fn clone(&self) -> Self {
        self.boxed_clone()
    }
}

#[derive(Default, Clone)]
struct State {
    events: Option<Box<dyn Io>>,
    data: Option<Box<dyn Io>>,
    /// recording: the SE_NONE run not yet written (time, count)
    none_run: Option<(c_int, c_int)>,
    /// replaying: the SE_NONE being repeated, and how many are left
    repeat: Option<(sysEvent_t, c_int)>,
    last_time: c_int,
    quit_sent: bool,
    /// replaying: go live after the events at this time (`c_int::MAX`: at the end)
    seek: Option<c_int>,
    /// replaying: where the last record read began, and how many events it held
    rec_start: Option<u64>,
    rec_count: c_int,
    /// recording after a replay went live: the journal's clock minus the platform's
    offset: c_int,
    /// the replay went live since [`take_went_live`] last said so
    went_live: bool,
    /// replaying: go live once this many bytes of the events file are played
    seek_at: Option<u64>,
}

// The journal is the engine's (each thread's, with its own engine's):
static MODE: q3shared::local::LocalI32 = q3shared::local_i32!(0);

q3shared::global!(static STATE: Option<State> = None;);

/// The journal's state, for as long as the guard lives (a leaf: nothing
/// below it calls the journal)
fn state() -> q3shared::global::Entered<'static, Option<State>> {
    STATE.enter()
}

/// The clock offset of a replay that went live (0 otherwise)
fn offset() -> c_int {
    state().as_ref().map_or(0, |s| s.offset)
}

pub fn mode() -> Mode {
    match MODE.load(Relaxed) {
        1 => Mode::Record,
        2 => Mode::Replay,
        _ => Mode::Off,
    }
}

/// Starts recording or replaying on the two files (their magics are written
/// or checked here). Returns false, leaving the journal off, if a replay's
/// files are not journals.
pub fn start(mode: Mode, mut events: Box<dyn Io>, mut data: Box<dyn Io>, seek: Option<c_int>, commands: &[u8]) -> Option<Vec<u8>> {
    let played = match mode {
        Mode::Off => return Some(commands.to_vec()),
        Mode::Record => {
            events.write(MAGIC_EVENTS);
            data.write(MAGIC_DATA);
            // the session's own startup commands (+map ...) are the data
            // file's first record, written before anything else can be
            write_data(data.as_mut(), b'L', commands);
            commands.to_vec()
        }
        Mode::Replay => {
            let (mut a, mut b) = ([0u8; 8], [0u8; 8]);
            let mut h = [0u8; 5];
            let ok = events.read(&mut a) && data.read(&mut b) && &a == MAGIC_EVENTS && &b == MAGIC_DATA && data.read(&mut h) && h[0] == b'L';
            let mut v = vec![0u8; if ok { c_int::from_le_bytes([h[1], h[2], h[3], h[4]]).max(0) as usize } else { 0 }];
            if !ok || (!v.is_empty() && !data.read(&mut v)) {
                events.close();
                data.close();
                return None;
            }
            v
        }
    };
    *state() = Some(State { events: Some(events), data: Some(data), seek: (mode == Mode::Replay).then_some(seek).flatten(), ..State::default() });
    MODE.store(mode as i32, Relaxed);
    Some(played)
}


/// Where a recording is, for [`resume`]: how far into each file it has
/// written (everything before is what the engine at this point has done)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub events: u64,
    pub data: u64,
}

/// Where the journal is, at a frame boundary, so that a copy of the engine
/// made now can be put back here: `Some(Mark)` of a recording (its pending
/// run of SE_NONE events is written first, so the files hold all the engine
/// has done); `None` for a replay, whose state (the files' read positions
/// and the run being repeated) a copy holds itself, and for no journal.
pub fn mark() -> Option<Mark> {
    if mode() != Mode::Record {
        return None;
    }
    flush();
    let mut g = state();
    let s = g.as_mut()?;
    Some(Mark { events: s.events.as_mut()?.position()?, data: s.data.as_mut()?.position()? })
}

/// Whether a replay is under way
pub fn replaying() -> bool {
    mode() == Mode::Replay
}

/// Whether a replay is playing up to the time it will go live at (a
/// `+replay` or `+loadstate` of a journal, or an engine put back to a
/// snapshot): the frames until then are not for anyone to see or hear. A
/// replay with no such time (`journal 2`) plays to the end of the journal.
pub fn catching_up() -> bool {
    mode() == Mode::Replay && state().as_ref().is_some_and(|s| s.seek.is_some() || s.seek_at.is_some())
}

/// A copy of the engine that was recording at `mark` is put back to it: it
/// replays the recording's files (`events` and `data`, open for reading at
/// the mark's positions) up to the events after time `seek`, then goes live
/// and records on from there (the files are cut where it goes live). The
/// files it held (the copy's, which take what is written and discard it)
/// are returned to be closed.
pub fn resume(events: Box<dyn Io>, data: Box<dyn Io>, seek: c_int) -> Option<(Box<dyn Io>, Box<dyn Io>)> {
    let mut g = state();
    let s = g.as_mut()?;
    let old = (s.events.replace(events)?, s.data.replace(data)?);
    s.none_run = None;
    s.repeat = None;
    s.quit_sent = false;
    s.rec_start = None;
    s.rec_count = 0;
    s.seek = Some(seek);
    MODE.store(Mode::Replay as i32, Relaxed);
    Some(old)
}

/// A replay that is under way goes live after the events at `seek`
/// (`c_int::MAX`: at its end)
pub fn set_seek(seek: c_int) {
    if let Some(s) = state().as_mut() {
        s.seek = Some(seek);
    }
}

/// A replay that is under way goes live once `events` bytes of its events
/// file are played (a [`Mark`]'s position)
pub fn set_seek_position(events: u64) {
    if let Some(s) = state().as_mut() {
        s.seek_at = Some(events);
    }
}

/// How far into the events file the journal is (written or read), if it is
pub fn events_position() -> Option<u64> {
    state().as_mut()?.events.as_mut()?.position()
}

/// The time of the last event the journal has seen (recorded or replayed),
/// in the journal's clock
pub fn time() -> c_int {
    state().as_ref().map_or(0, |s| s.last_time)
}

/// Whether a replay went live since this was last asked
pub fn take_went_live() -> bool {
    state().as_mut().is_some_and(|s| std::mem::take(&mut s.went_live))
}

/// Writes what is pending of a recording
pub fn flush() {
    if mode() == Mode::Record {
        let mut g = state();
        if let Some(s) = g.as_mut() {
            flush_none(s);
            for io in [s.events.as_mut(), s.data.as_mut()].into_iter().flatten() {
                io.flush();
            }
        }
    }
}

/// What the journal has recorded, or replayed so far: its two files up to
/// where they are (the events file, the data file). `None` with no journal.
pub fn so_far() -> Option<(Vec<u8>, Vec<u8>)> {
    flush();
    let mut g = state();
    let s = g.as_mut()?;
    Some((s.events.as_mut()?.contents()?, s.data.as_mut()?.contents()?))
}

/// Writes what is pending and closes the files (Com_Shutdown)
pub fn finish() {
    if mode() == Mode::Record {
        let mut g = state();
        if let Some(s) = g.as_mut() {
            flush_none(s);
            if let Some(io) = s.events.as_mut() {
                io.flush();
            }
            if let Some(io) = s.data.as_mut() {
                io.flush();
            }
        }
    }
    MODE.store(0, Relaxed);
    if let Some(mut s) = state().take() {
        for io in [s.events.as_mut(), s.data.as_mut()].into_iter().flatten() {
            io.close();
        }
    }
}

fn fatal(msg: &str) -> ! {
    let m = CString::new(format!("journal: {msg}")).unwrap_or_default();
    raw().error(&m)
}

// ---- the event file

fn put_i32(out: &mut Vec<u8>, v: c_int) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn write_event(io: &mut dyn Io, ev: &sysEvent_t, repeat: c_int) {
    let mut b = Vec::with_capacity(24 + ev.evPtr.len());
    put_i32(&mut b, ev.evTime);
    put_i32(&mut b, ev.evType as c_int);
    put_i32(&mut b, ev.evValue);
    put_i32(&mut b, ev.evValue2);
    put_i32(&mut b, ev.evPtr.len() as c_int);
    put_i32(&mut b, repeat);
    b.extend_from_slice(&ev.evPtr);
    io.write(&b);
}

fn flush_none(s: &mut State) {
    if let (Some((t, n)), Some(io)) = (s.none_run.take(), s.events.as_mut()) {
        write_event(io.as_mut(), &sysEvent_t { evTime: t, evType: SE_NONE, ..Default::default() }, n);
        io.flush();
    }
}

fn get_event() -> sysEvent_t {
    if mode() == Mode::Replay {
        return replay_event();
    }
    let mut ev = raw().get_event();
    if mode() == Mode::Record {
        let mut g = state();
        if let Some(s) = g.as_mut() {
            ev.evTime = ev.evTime.wrapping_add(s.offset);
            s.last_time = ev.evTime;
            if ev.evType == SE_NONE {
                match &mut s.none_run {
                    Some((t, n)) if *t == ev.evTime => *n += 1,
                    _ => {
                        flush_none(s);
                        s.none_run = Some((ev.evTime, 1));
                    }
                }
            } else {
                flush_none(s);
                if let Some(io) = s.events.as_mut() {
                    write_event(io.as_mut(), &ev, 1);
                }
            }
        }
    }
    ev
}

fn replay_event() -> sysEvent_t {
    let mut g = state();
    let Some(s) = g.as_mut() else { return sysEvent_t::default() };
    if let Some((ev, n)) = s.repeat.take() {
        if n > 1 {
            s.repeat = Some((ev.clone(), n - 1));
        }
        return ev;
    }
    let before = s.events.as_mut().and_then(|io| io.position());
    if let (Some(at), Some(b)) = (s.seek_at, before) {
        if b >= at {
            let data_at = s.data.as_mut().and_then(|io| io.position());
            if go_live(s, before, data_at) {
                drop(g);
                return get_event();
            }
        }
    }
    let mut h = [0u8; 24];
    let ok = s.events.as_mut().is_some_and(|io| io.read(&mut h));
    if !ok {
        let data_at = s.data.as_mut().and_then(|io| io.position());
        if s.seek.is_some() && go_live(s, before, data_at) {
            drop(g);
            return get_event();
        }
        // the recording ended: quit once, then idle at its last time
        let time = s.last_time;
        if !s.quit_sent {
            s.quit_sent = true;
            s.last_time = time.wrapping_add(1);
            return sysEvent_t {
                evTime: time,
                evType: SE_CONSOLE,
                evPtr: b"quit\0".to_vec(),
                evPtrLength: 5,
                ..Default::default()
            };
        }
        // time moves on, or the frame limiter would wait for it forever
        s.last_time = time.wrapping_add(1);
        return sysEvent_t { evTime: time, ..Default::default() };
    }
    let i = |k: usize| c_int::from_le_bytes([h[k * 4], h[k * 4 + 1], h[k * 4 + 2], h[k * 4 + 3]]);
    // the events after the seek's time are not played: the journal is cut before them
    let data_at = s.data.as_mut().and_then(|io| io.position());
    if s.seek.is_some_and(|t| i(0) > t) && go_live(s, before, data_at) {
        drop(g);
        return get_event();
    }
    let mut ptr = vec![0u8; i(4).max(0) as usize];
    if !ptr.is_empty() && !s.events.as_mut().is_some_and(|io| io.read(&mut ptr)) {
        drop(g);
        fatal("event file truncated");
    }
    let ev = sysEvent_t {
        evTime: i(0),
        evType: i(1) as u32,
        evValue: i(2),
        evValue2: i(3),
        evPtrLength: ptr.len() as c_int,
        evPtr: ptr,
    };
    s.last_time = ev.evTime;
    let n = i(5);
    s.rec_start = before;
    s.rec_count = n;
    if ev.evType == SE_NONE && n > 1 {
        s.repeat = Some((ev.clone(), n - 1));
    }
    ev
}

/// Com_Quit: whether the quit goes ahead. A recording notes it (a data
/// record), and a replay finds it there. A replay that was asked to go live
/// (a seek) and reaches the quit that ended the recording does not quit: it
/// goes live there, and the new journal says, where the quit was, that it
/// did not happen, so that replaying it later does not quit either.
pub fn quit_proceeds() -> bool {
    match mode() {
        Mode::Off => true,
        Mode::Record => {
            if let Some(io) = state().as_mut().and_then(|s| s.data.as_mut()) {
                write_data(io.as_mut(), b'Q', &[1]);
                io.flush();
            }
            true
        }
        Mode::Replay => {
            let mut g = state();
            let Some(s) = g.as_mut() else { return true };
            let data_at = s.data.as_mut().and_then(|io| io.position());
            let mut h = [0u8; 5];
            let mut said = None;
            if s.data.as_mut().is_some_and(|io| io.read(&mut h)) && h[0] == b'Q' {
                let mut v = [0u8; 1];
                if i32_of(&h[1..]) == 1 && s.data.as_mut().is_some_and(|io| io.read(&mut v)) {
                    said = Some(v[0]);
                }
            }
            // an earlier replay of this journal went live here: the quit did not happen
            if said == Some(0) {
                return false;
            }
            if s.seek.is_none() {
                return true;
            }
            let at = match s.repeat.as_ref() {
                // in the middle of a run of identical events: the file is cut
                // before the run, and what was played of it is the recording's again
                Some(_) => s.rec_start,
                None => s.events.as_mut().and_then(|io| io.position()),
            };
            if !go_live(s, at, data_at) {
                return true;
            }
            if let Some(io) = s.data.as_mut() {
                write_data(io.as_mut(), b'Q', &[0]);
                io.flush();
            }
            false
        }
    }
}

fn write_data(io: &mut dyn Io, tag: u8, payload: &[u8]) {
    let mut b = vec![tag];
    put_i32(&mut b, payload.len() as c_int);
    b.extend_from_slice(payload);
    io.write(&b);
}

/// The replay goes live: both files are cut where the replay is (the
/// events file before the record just read, at `events_at`) and open for
/// recording, and the clock goes on from the last event's. False (and
/// nothing changed) if the files cannot be.
fn go_live(s: &mut State, events_at: Option<u64>, data_at: Option<u64>) -> bool {
    let (Some(at), Some(data)) = (events_at, data_at) else { return false };
    let (Some(ev), Some(dt)) = (s.events.as_mut(), s.data.as_mut()) else { return false };
    if !ev.to_record(at) || !dt.to_record(data) {
        return false;
    }
    if let Some((ev, left)) = s.repeat.take() {
        s.none_run = Some((ev.evTime, s.rec_count - left));
    }
    s.seek = None;
    s.seek_at = None;
    s.went_live = true;
    s.offset = s.last_time.wrapping_sub(raw().milliseconds());
    MODE.store(Mode::Record as i32, Relaxed);
    let msg = format!("Journal replay done: live from {} ms\n", s.last_time);
    q3shared::q_shared::com_printf(&CString::new(msg).unwrap_or_default());
    true
}

// ---- the data file: tag, payload

/// Records `payload` under `tag` (record mode), or reads it back (replay)
/// and returns it; `read` computes it from the real world otherwise.
fn data_read(tag: u8, real: impl FnOnce() -> Vec<u8>) -> Vec<u8> {
    match mode() {
        Mode::Off => real(),
        Mode::Record => {
            let v = real();
            if let Some(io) = state().as_mut().and_then(|s| s.data.as_mut()) {
                write_data(io.as_mut(), tag, &v);
            }
            v
        }
        Mode::Replay => {
            let mut g = state();
            let io = g.as_mut().and_then(|s| s.data.as_mut());
            let mut h = [0u8; 5];
            let Some(io) = io else { return real() };
            if !io.read(&mut h) {
                // the recording read nothing more: the clock stands still
                drop(g);
                return Vec::new();
            }
            if h[0] != tag {
                let at = io.position();
                drop(g);
                fatal(&format!("data file diverged at byte {at:?}: expected record '{}', found '{}'", tag as char, h[0] as char));
            }
            let mut v = vec![0u8; c_int::from_le_bytes([h[1], h[2], h[3], h[4]]).max(0) as usize];
            if !v.is_empty() && !io.read(&mut v) {
                drop(g);
                fatal("data file truncated");
            }
            v
        }
    }
}

/// A `.cfg` file as FS_ReadFile saw it: `Some(None)` is "there was none".
/// In replay `real` is not called. Record mode writes what `real` returns.
pub fn config_file(qpath: &[u8], real: impl FnOnce() -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let v = data_read(b'C', || {
        let f = real();
        let mut b = vec![f.is_some() as u8];
        b.extend_from_slice(&(qpath.len() as u32).to_le_bytes());
        b.extend_from_slice(qpath);
        b.extend_from_slice(&f.unwrap_or_default());
        b
    });
    if v.len() < 5 {
        return None;
    }
    let n = u32::from_le_bytes([v[1], v[2], v[3], v[4]]) as usize;
    if v.get(5..5 + n) != Some(qpath) {
        fatal(&format!("config file diverged: recorded {:?}", String::from_utf8_lossy(&v[5..(5 + n).min(v.len())])));
    }
    (v[0] != 0).then(|| v[5 + n..].to_vec())
}

fn i32_of(v: &[u8]) -> c_int {
    v.get(..4).map_or(0, |b| c_int::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// What every `platform()` call goes to: the installed platform, journaled.
pub struct Journaled;

pub static JOURNALED: Journaled = Journaled;

impl Platform for Journaled {
    fn print(&self, msg: &CStr) {
        raw().print(msg)
    }
    fn error(&self, msg: &CStr) -> ! {
        raw().error(msg)
    }
    fn quit(&self) -> ! {
        raw().quit()
    }
    fn milliseconds(&self) -> c_int {
        if mode() == Mode::Off {
            return raw().milliseconds();
        }
        let v = data_read(b'M', || raw().milliseconds().wrapping_add(offset()).to_le_bytes().to_vec());
        if v.is_empty() {
            return state().as_ref().map_or(0, |s| s.last_time);
        }
        i32_of(&v)
    }
    fn real_time(&self) -> (c_int, qtime_t) {
        if mode() == Mode::Off {
            return raw().real_time();
        }
        let v = data_read(b'T', || {
            let (t, q) = raw().real_time();
            let mut b = Vec::new();
            for x in [t, q.tm_sec, q.tm_min, q.tm_hour, q.tm_mday, q.tm_mon, q.tm_year, q.tm_wday, q.tm_yday, q.tm_isdst] {
                put_i32(&mut b, x);
            }
            b
        });
        let f = |k: usize| i32_of(v.get(k * 4..).unwrap_or(&[]));
        let q = qtime_t {
            tm_sec: f(1),
            tm_min: f(2),
            tm_hour: f(3),
            tm_mday: f(4),
            tm_mon: f(5),
            tm_year: f(6),
            tm_wday: f(7),
            tm_yday: f(8),
            tm_isdst: f(9),
        };
        (f(0), q)
    }
    fn get_event(&self) -> sysEvent_t {
        if mode() == Mode::Off {
            return raw().get_event();
        }
        get_event()
    }
    fn init(&self) {
        raw().init()
    }
    fn default_install_path(&self) -> CString {
        raw().default_install_path()
    }
    fn default_home_path(&self) -> CString {
        raw().default_home_path()
    }
    fn list_files(
        &self,
        directory: &CStr,
        extension: Option<&CStr>,
        filter: Option<&CStr>,
        wantsubs: bool,
    ) -> Vec<CString> {
        raw().list_files(directory, extension, filter, wantsubs)
    }
    fn send_packet(&self, data: &[u8], to: netadr_t) {
        // a replay has no peer to hear it
        if mode() != Mode::Replay {
            raw().send_packet(data, to)
        }
    }
    fn string_to_adr(&self, s: &CStr) -> Option<netadr_t> {
        if mode() == Mode::Off {
            return raw().string_to_adr(s);
        }
        let v = data_read(b'A', || match raw().string_to_adr(s) {
            Some(a) => [&[1u8][..], &a.to_bytes()[..]].concat(),
            None => vec![0],
        });
        (v.first() == Some(&1) && v.len() > netadr_t::WIRE_SIZE).then(|| netadr_t::from_bytes(&v[1..]))
    }
    fn is_lan_address(&self, adr: netadr_t) -> bool {
        if mode() == Mode::Off {
            return raw().is_lan_address(adr);
        }
        data_read(b'L', || vec![raw().is_lan_address(adr) as u8]).first() == Some(&1)
    }
    fn show_ip(&self) {
        raw().show_ip()
    }
    fn net_sleep(&self, msec: c_int) {
        // a replay's clock is the journal's: no waiting
        if mode() != Mode::Replay {
            raw().net_sleep(msec)
        }
    }
    fn snap_vector(&self, v: &mut vec3_t) {
        raw().snap_vector(v)
    }
    fn get_clipboard_data(&self) -> Option<CString> {
        raw().get_clipboard_data()
    }
}
