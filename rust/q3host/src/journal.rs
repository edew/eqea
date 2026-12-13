//! id's `com_journal`, at the platform seam. [`platform()`](crate::platform)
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
//! CPU allows. When the events run out the replay quits.
//!
//! The files are written through [`Io`], which qcommon backs with the
//! filesystem. Both start with an 8-byte magic. Integers are little-endian.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, CStr, CString};
use std::sync::atomic::Ordering::Relaxed;

use q3types::{netadr_t, qtime_t, sysEvent_t, vec3_t, SE_CONSOLE, SE_NONE};

use crate::{host, Platform};

pub const MAGIC_EVENTS: &[u8; 8] = b"Q3JEVT01";
pub const MAGIC_DATA: &[u8; 8] = b"Q3JDAT01";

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
}

// The journal is the engine's (each thread's, with its own engine's):
static MODE: q3shared::local::LocalI32 = q3shared::local_i32!(0);

q3shared::global!(static STATE: Option<State> = None;);

/// The journal's state, for as long as the guard lives (a leaf: nothing
/// below it calls the journal)
fn state() -> q3shared::global::Entered<'static, Option<State>> {
    STATE.enter()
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
pub fn start(mode: Mode, mut events: Box<dyn Io>, mut data: Box<dyn Io>) -> bool {
    match mode {
        Mode::Off => return true,
        Mode::Record => {
            events.write(MAGIC_EVENTS);
            data.write(MAGIC_DATA);
        }
        Mode::Replay => {
            let (mut a, mut b) = ([0u8; 8], [0u8; 8]);
            if !events.read(&mut a) || !data.read(&mut b) || &a != MAGIC_EVENTS || &b != MAGIC_DATA {
                events.close();
                data.close();
                return false;
            }
        }
    }
    *state() = Some(State { events: Some(events), data: Some(data), ..State::default() });
    MODE.store(mode as i32, Relaxed);
    true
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
    host().platform.error(&m)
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
    let ev = host().platform.get_event();
    if mode() == Mode::Record {
        let mut g = state();
        if let Some(s) = g.as_mut() {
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
    let mut h = [0u8; 24];
    let ok = s.events.as_mut().is_some_and(|io| io.read(&mut h));
    if !ok {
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
    if ev.evType == SE_NONE && n > 1 {
        s.repeat = Some((ev.clone(), n - 1));
    }
    ev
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
                let mut b = vec![tag];
                put_i32(&mut b, v.len() as c_int);
                b.extend_from_slice(&v);
                io.write(&b);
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
                drop(g);
                fatal(&format!("data file diverged: expected record '{}', found '{}'", tag as char, h[0] as char));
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
        host().platform.print(msg)
    }
    fn error(&self, msg: &CStr) -> ! {
        host().platform.error(msg)
    }
    fn quit(&self) -> ! {
        host().platform.quit()
    }
    fn milliseconds(&self) -> c_int {
        if mode() == Mode::Off {
            return host().platform.milliseconds();
        }
        let v = data_read(b'M', || host().platform.milliseconds().to_le_bytes().to_vec());
        if v.is_empty() {
            return state().as_ref().map_or(0, |s| s.last_time);
        }
        i32_of(&v)
    }
    fn real_time(&self) -> (c_int, qtime_t) {
        if mode() == Mode::Off {
            return host().platform.real_time();
        }
        let v = data_read(b'T', || {
            let (t, q) = host().platform.real_time();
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
            return host().platform.get_event();
        }
        get_event()
    }
    fn init(&self) {
        host().platform.init()
    }
    fn default_install_path(&self) -> CString {
        host().platform.default_install_path()
    }
    fn default_home_path(&self) -> CString {
        host().platform.default_home_path()
    }
    fn list_files(
        &self,
        directory: &CStr,
        extension: Option<&CStr>,
        filter: Option<&CStr>,
        wantsubs: bool,
    ) -> Vec<CString> {
        host().platform.list_files(directory, extension, filter, wantsubs)
    }
    fn send_packet(&self, data: &[u8], to: netadr_t) {
        // a replay has no peer to hear it
        if mode() != Mode::Replay {
            host().platform.send_packet(data, to)
        }
    }
    fn string_to_adr(&self, s: &CStr) -> Option<netadr_t> {
        if mode() == Mode::Off {
            return host().platform.string_to_adr(s);
        }
        let v = data_read(b'A', || match host().platform.string_to_adr(s) {
            Some(a) => [&[1u8][..], &a.to_bytes()[..]].concat(),
            None => vec![0],
        });
        (v.first() == Some(&1) && v.len() > netadr_t::WIRE_SIZE).then(|| netadr_t::from_bytes(&v[1..]))
    }
    fn is_lan_address(&self, adr: netadr_t) -> bool {
        if mode() == Mode::Off {
            return host().platform.is_lan_address(adr);
        }
        data_read(b'L', || vec![host().platform.is_lan_address(adr) as u8]).first() == Some(&1)
    }
    fn show_ip(&self) {
        host().platform.show_ip()
    }
    fn net_sleep(&self, msec: c_int) {
        // a replay's clock is the journal's: no waiting
        if mode() != Mode::Replay {
            host().platform.net_sleep(msec)
        }
    }
    fn snap_vector(&self, v: &mut vec3_t) {
        host().platform.snap_vector(v)
    }
    fn get_clipboard_data(&self) -> Option<CString> {
        host().platform.get_clipboard_data()
    }
}
