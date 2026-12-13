//! [`SimPlatform`]: a `Platform` (qcommon::host's) with no effects. Its clock is
//! virtual (it advances by one `step` each time the engine drains its
//! events, and by the length of a `net_sleep`, which returns at once), its
//! events come from a script, and its network is in memory: what the engine
//! sends is logged, and packets (or a [`Peer`]'s replies) arrive as events.
//! Nothing sleeps, nothing reads the wall clock, the sockets or the tty, so
//! a headless run goes as fast as the CPU allows and is a function of its
//! script. Filesystem calls (listing, mkdir, paths) are the Unix platform's.
//!
//! Journal it like any platform: `journal 1` records a sim run, and
//! `journal 2` replays it on this or on the real platform.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::ffi::{c_int, CStr, CString};
use std::sync::Mutex;

use qcommon::host::Platform;
use q3shared::modules::RefImport;
use q3types::{netadr_t, qtime_t, sysEvent_t, vec3_t, RefExport, NA_IP, SE_CONSOLE, SE_PACKET};

/// A renderer's GetRefAPI, as [`SimPlatform::set_renderer`] takes it
pub type RendererFn = fn(c_int, &'static &'static dyn RefImport) -> Option<&'static dyn RefExport>;

/// What answers the engine's packets: called with the virtual time, the
/// address the engine sent to and the packet; returns the packets that come
/// back (from that address) on the next poll.
pub type Peer = Box<dyn FnMut(c_int, &netadr_t, &[u8]) -> Vec<Vec<u8>> + Send>;

/// Takes what the engine prints, in place of the platform keeping it
pub type Sink = Box<dyn FnMut(&str) + Send>;

/// What a [`SimPlatform`] holds of the world, apart from the closures
/// (the peer and the sink are not part of a copy): [`SimPlatform::save`]
/// and [`SimPlatform::load`] move it, so that a copy of an engine runs on
/// a platform in the same state
#[derive(Clone)]
pub struct SimState {
    clock: c_int,
    step: c_int,
    script: VecDeque<(c_int, sysEvent_t)>,
    inbox: VecDeque<sysEvent_t>,
    sent: Vec<(netadr_t, Vec<u8>)>,
    epoch: c_int,
}

pub mod engine;

struct Sim {
    clock: c_int,
    step: c_int,
    /// scheduled events, by time (ties in the order given)
    script: VecDeque<(c_int, sysEvent_t)>,
    /// packets that have arrived
    inbox: VecDeque<sysEvent_t>,
    sent: Vec<(netadr_t, Vec<u8>)>,
    peer: Option<Peer>,
    output: String,
    /// where the output goes instead of `output`, if anywhere
    sink: Option<Sink>,
    echo: bool,
    /// virtual time(NULL) at clock 0
    epoch: c_int,
    /// the renderer's GetRefAPI, if this is a client's platform
    renderer: Option<RendererFn>,
}

/// The virtual platform: a `static` of this is what [`qcommon::host::install`]
/// takes as the platform.
pub struct SimPlatform {
    sim: Mutex<Sim>,
}

impl SimPlatform {
    /// A clock at 0 that advances 1 ms per frame, real time 0
    pub const fn new() -> SimPlatform {
        SimPlatform {
            sim: Mutex::new(Sim {
                clock: 0,
                step: 1,
                script: VecDeque::new(),
                inbox: VecDeque::new(),
                sent: Vec::new(),
                peer: None,
                output: String::new(),
                sink: None,
                echo: false,
                epoch: 0,
                renderer: None,
            }),
        }
    }

    /// The clock advances `step` ms per frame; `epoch` is the real time at
    /// clock 0 (seconds since 1970)
    pub fn configure(&self, step: c_int, epoch: c_int) {
        let mut s = self.sim();
        s.step = step.max(1);
        s.epoch = epoch;
    }

    fn sim(&self) -> std::sync::MutexGuard<'_, Sim> {
        self.sim.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Print what the engine prints to stderr too
    pub fn echo(&self, on: bool) {
        self.sim().echo = on;
    }

    /// Hands everything the engine prints to `sink` from now on, and keeps
    /// none of it (a long run's output would not fit)
    pub fn set_sink(&self, sink: Sink) {
        self.sim().sink = Some(sink);
    }

    /// Everything the engine printed
    pub fn output(&self) -> String {
        self.sim().output.clone()
    }

    /// The virtual time
    pub fn now(&self) -> c_int {
        self.sim().clock
    }

    /// A console line (as typed at the tty) delivered at `ms`
    pub fn console_at(&self, ms: c_int, line: &str) {
        let mut b = line.as_bytes().to_vec();
        b.push(0);
        self.event_at(ms, sysEvent_t { evType: SE_CONSOLE, evPtrLength: b.len() as c_int, evPtr: b, ..Default::default() });
    }

    /// A packet from `from` delivered at `ms`
    pub fn packet_at(&self, ms: c_int, from: netadr_t, data: &[u8]) {
        self.event_at(ms, packet_event(&from, data));
    }

    /// Any event at `ms` (its time becomes the clock's when it is delivered)
    pub fn event_at(&self, ms: c_int, ev: sysEvent_t) {
        let mut s = self.sim();
        let at = s.script.iter().position(|(t, _)| *t > ms).unwrap_or(s.script.len());
        s.script.insert(at, (ms, ev));
    }

    /// Sets the renderer's GetRefAPI (a client's; none by default, as on a
    /// dedicated server)
    pub fn set_renderer(&self, f: RendererFn) {
        self.sim().renderer = Some(f);
    }

    /// Sets what answers the engine's packets
    pub fn set_peer(&self, peer: Peer) {
        self.sim().peer = Some(peer);
    }

    /// The clock, the scheduled events, the packets waiting and the packets
    /// sent since the last [`SimPlatform::take_sent`]
    pub fn save(&self) -> SimState {
        let s = self.sim();
        SimState {
            clock: s.clock,
            step: s.step,
            script: s.script.clone(),
            inbox: s.inbox.clone(),
            sent: s.sent.clone(),
            epoch: s.epoch,
        }
    }

    /// Puts the platform back to a saved state. The peer, the sink and
    /// what was printed stay.
    pub fn load(&self, st: &SimState) {
        let mut s = self.sim();
        s.clock = st.clock;
        s.step = st.step;
        s.script = st.script.clone();
        s.inbox = st.inbox.clone();
        s.sent = st.sent.clone();
        s.epoch = st.epoch;
    }

    /// The packets the engine sent since the last call
    pub fn take_sent(&self) -> Vec<(netadr_t, Vec<u8>)> {
        std::mem::take(&mut self.sim().sent)
    }
}

/// An SE_PACKET event: the sender's wire address, then the packet
pub fn packet_event(from: &netadr_t, data: &[u8]) -> sysEvent_t {
    let p = [&from.to_bytes()[..], data].concat();
    sysEvent_t { evType: SE_PACKET, evPtrLength: p.len() as c_int, evPtr: p, ..Default::default() }
}

/// `civil_from_days` (Howard Hinnant): the UTC calendar date of a day count
fn utc(t: i64) -> qtime_t {
    let (days, secs) = (t.div_euclid(86400), t.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    const CUM: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let yday = CUM[(m - 1) as usize] + d - 1 + (leap && m > 2) as i64;
    qtime_t {
        tm_sec: (secs % 60) as c_int,
        tm_min: (secs / 60 % 60) as c_int,
        tm_hour: (secs / 3600) as c_int,
        tm_mday: d as c_int,
        tm_mon: (m - 1) as c_int,
        tm_year: (y - 1900) as c_int,
        tm_wday: (days + 4).rem_euclid(7) as c_int,
        tm_yday: yday as c_int,
        tm_isdst: 0,
    }
}

impl Platform for SimPlatform {
    fn print(&self, msg: &CStr) {
        let mut s = self.sim();
        let text = msg.to_string_lossy();
        if s.echo {
            eprint!("{text}");
        }
        match s.sink.as_mut() {
            Some(sink) => sink(&text),
            None => s.output.push_str(&text),
        }
    }
    fn error(&self, msg: &CStr) -> ! {
        panic!("Sys_Error: {}", msg.to_string_lossy())
    }
    fn quit(&self) -> ! {
        std::process::exit(0)
    }
    fn milliseconds(&self) -> c_int {
        self.sim().clock
    }
    fn real_time(&self) -> (c_int, qtime_t) {
        let t = {
            let s = self.sim();
            s.epoch.wrapping_add(s.clock / 1000)
        };
        (t, utc(t as i64))
    }
    fn get_event(&self) -> sysEvent_t {
        let mut s = self.sim();
        // the peer's replies first, then what is scheduled
        if let Some(ev) = s.inbox.pop_front() {
            return ev;
        }
        if s.script.front().is_some_and(|(t, _)| *t <= s.clock) {
            if let Some((_, mut ev)) = s.script.pop_front() {
                ev.evTime = s.clock;
                return ev;
            }
        }
        // nothing more this frame: the time, and the next frame is later
        let ev = sysEvent_t { evTime: s.clock, ..Default::default() };
        s.clock = s.clock.wrapping_add(s.step);
        ev
    }
    fn init(&self) {}
    fn default_install_path(&self) -> CString {
        q3platform::host::PLATFORM.default_install_path()
    }
    fn default_home_path(&self) -> CString {
        q3platform::host::PLATFORM.default_home_path()
    }
    fn list_files(&self, d: &CStr, e: Option<&CStr>, f: Option<&CStr>, wantsubs: bool) -> Vec<CString> {
        q3platform::host::PLATFORM.list_files(d, e, f, wantsubs)
    }
    fn send_packet(&self, data: &[u8], to: netadr_t) {
        let mut s = self.sim();
        s.sent.push((to, data.to_vec()));
        let now = s.clock;
        if let Some(peer) = s.peer.as_mut() {
            let replies = peer(now, &to, data);
            for r in replies {
                let mut ev = packet_event(&to, &r);
                ev.evTime = now;
                s.inbox.push_back(ev);
            }
        }
    }
    fn string_to_adr(&self, s: &CStr) -> Option<netadr_t> {
        // no resolver: localhost and dotted quads
        let s = s.to_str().ok()?;
        let ip: std::net::Ipv4Addr = if s == "localhost" { [127, 0, 0, 1].into() } else { s.parse().ok()? };
        Some(netadr_t { type_: NA_IP, ip: ip.octets(), ..Default::default() })
    }
    fn is_lan_address(&self, _adr: netadr_t) -> bool {
        true
    }
    fn show_ip(&self) {}
    fn net_sleep(&self, msec: c_int) {
        // the sleep happens at once: the clock jumps over it
        let mut s = self.sim();
        s.clock = s.clock.wrapping_add(msec.max(0));
    }
    fn snap_vector(&self, v: &mut vec3_t) {
        q3platform::host::PLATFORM.snap_vector(v)
    }
    fn get_clipboard_data(&self) -> Option<CString> {
        None
    }
    fn get_ref_api(&self, api_version: c_int, rimp: &'static &'static dyn RefImport) -> Option<&'static dyn RefExport> {
        // not called under the lock: the renderer may print
        let f = self.sim().renderer;
        f.and_then(|f| f(api_version, rimp))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_advances_per_frame_and_script_is_ordered() {
        let p = SimPlatform::new();
        p.configure(10, 0);
        p.console_at(25, "b");
        p.console_at(5, "a");
        let mut seen = Vec::new();
        for _ in 0..6 {
            loop {
                let ev = p.get_event();
                if ev.evType == 0 {
                    seen.push((ev.evTime, "-".to_string()));
                    break;
                }
                seen.push((ev.evTime, String::from_utf8_lossy(&ev.evPtr[..1]).into_owned()));
            }
        }
        let want = [(0, "-"), (10, "a"), (10, "-"), (20, "-"), (30, "b"), (30, "-"), (40, "-"), (50, "-")];
        let got: Vec<_> = seen.iter().map(|(t, s)| (*t, s.as_str())).collect();
        assert_eq!(got, want);
        assert_eq!(p.now(), 60);
    }

    #[test]
    fn sleep_jumps_the_clock_and_time_is_utc() {
        let p = SimPlatform::new();
        p.configure(1, 951_782_400 + 3600); // 2000-02-29 01:00:00 UTC
        p.net_sleep(2500);
        assert_eq!(p.milliseconds(), 2500);
        let (t, q) = p.real_time();
        assert_eq!(t, 951_782_400 + 3602);
        assert_eq!((q.tm_year, q.tm_mon, q.tm_mday, q.tm_hour, q.tm_sec, q.tm_yday, q.tm_wday), (100, 1, 29, 1, 2, 59, 2));
    }

    #[test]
    fn the_peer_answers_in_memory() {
        let p = SimPlatform::new();
        p.set_peer(Box::new(|_, _, data| vec![data.iter().rev().copied().collect()]));
        let to = p.string_to_adr(c"127.0.0.1").unwrap();
        p.send_packet(b"abc", to);
        assert_eq!(p.take_sent().len(), 1);
        let ev = p.get_event();
        assert_eq!(ev.evType, SE_PACKET);
        assert_eq!(&ev.evPtr[netadr_t::WIRE_SIZE..], b"cba");
    }
}
