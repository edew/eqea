//! The renderer as a function: a scene stream is everything the client told
//! the renderer (its [`RefExport`](q3types::RefExport) calls, as plain
//! values: registrations by name, scenes of entities, polys, lights and a
//! refdef, 2D pictures) plus the few things the renderer asked the engine
//! (the clock a 2D frame is drawn at, the collision map's debug polygons, a
//! video map's frame). Replaying the stream through a fresh renderer, with
//! the same files, draws the same frames.
//!
//! - `+set r_sceneStream FILE` records the run's stream to FILE (written
//!   when the renderer shuts down).
//! - `scenereplay FILE` (a console command) shuts the renderer down, as a
//!   map change does, and plays the stream into it: each frame's screenshot
//!   command writes the same `screenshots/shotNNNN.tga` the recording run
//!   did, so `harness/scenes.sh` compares them with the golden frames.
//!
//! The file is the 8 bytes `Q3SCENE1` and the events, each a tag byte and
//! its fields (little-endian i32 and f32, byte strings with a u32 length;
//! refEntity_t, refdef_t and polyVert_t as q3zero's `Pack` gives them).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::state::Renderer;
use q3core::cvar::CvarRef;
use q3zero::Pack;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::ffi::CString;
use std::io::Write;

pub const MAGIC: &[u8; 8] = b"Q3SCENE1";

/// A 2D picture's pixels (re.DrawStretchRaw, re.UploadCinematic)
#[derive(Clone, Debug, PartialEq)]
pub struct Raw {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub cols: i32,
    pub rows: i32,
    pub client: i32,
    pub dirty: i32,
    pub data: Vec<u8>,
}

/// One call of the client into the renderer, or one answer the engine gave it
#[derive(Clone, Debug)]
pub enum Event {
    /// cvars (name, value) the renderer reads, changed since the last event
    Cvars(Vec<(String, String)>),
    BeginRegistration,
    Shutdown(bool),
    /// 0 model, 1 skin, 2 shader, 3 shader without mipmaps; the handle it got
    Register(u8, String, i32),
    LoadWorld(String),
    EndRegistration,
    RegisterFont(String, i32),
    RemapShader(String, String, Option<String>),
    ClearScene,
    AddRefEntity(refEntity_t),
    AddPoly { shader: i32, polys: i32, verts: Vec<polyVert_t> },
    AddLight { additive: bool, org: [f32; 3], intensity: f32, rgb: [f32; 3] },
    RenderScene(refdef_t),
    SetColor(Option<[f32; 4]>),
    StretchPic { rect: [f32; 8], shader: i32 },
    StretchRaw(Raw),
    UploadCinematic(Raw),
    BeginFrame(u32),
    EndFrame,
    /// the screenshot command: its first argument, if it had any
    Screenshot(Option<String>),
    /// the engine's clock when a 2D frame was set up
    InTime(i32),
    /// the collision map's debug surface: (colour, points) polygons
    InDebugSurface(Vec<(i32, Vec<[f32; 3]>)>),
    /// the frame a video map asked the client for
    InCinematic(Option<Raw>),
}

// ---- encoding ---------------------------------------------------------------------

struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32s(&mut self, v: &[f32]) {
        for f in v {
            self.0.extend_from_slice(&f.to_bits().to_le_bytes());
        }
    }
    fn bytes(&mut self, v: &[u8]) {
        self.i32(v.len() as i32);
        self.0.extend_from_slice(v);
    }
    fn str(&mut self, v: &str) {
        self.bytes(v.as_bytes());
    }
    fn pack<T: Pack>(&mut self, v: &T) {
        let at = self.0.len();
        self.0.resize(at + T::SIZE, 0);
        v.write_le(&mut self.0[at..]);
    }
    fn raw(&mut self, r: &Raw) {
        for v in [r.x, r.y, r.w, r.h, r.cols, r.rows, r.client, r.dirty] {
            self.i32(v);
        }
        self.bytes(&r.data);
    }
}

impl Event {
    /// Appends the event to `out`
    pub fn encode(&self, out: &mut Vec<u8>) {
        let mut w = W(std::mem::take(out));
        match self {
            Event::Cvars(v) => {
                w.u8(0);
                w.i32(v.len() as i32);
                for (k, s) in v {
                    w.str(k);
                    w.str(s);
                }
            }
            Event::BeginRegistration => w.u8(1),
            Event::Shutdown(d) => {
                w.u8(2);
                w.u8(*d as u8);
            }
            Event::Register(kind, name, h) => {
                w.u8(3);
                w.u8(*kind);
                w.str(name);
                w.i32(*h);
            }
            Event::LoadWorld(n) => {
                w.u8(4);
                w.str(n);
            }
            Event::EndRegistration => w.u8(5),
            Event::RegisterFont(n, size) => {
                w.u8(6);
                w.str(n);
                w.i32(*size);
            }
            Event::RemapShader(a, b, off) => {
                w.u8(7);
                w.str(a);
                w.str(b);
                w.u8(off.is_some() as u8);
                w.str(off.as_deref().unwrap_or(""));
            }
            Event::ClearScene => w.u8(8),
            Event::AddRefEntity(e) => {
                w.u8(9);
                w.pack(e);
            }
            Event::AddPoly { shader, polys, verts } => {
                w.u8(10);
                w.i32(*shader);
                w.i32(*polys);
                w.i32(verts.len() as i32);
                for v in verts {
                    w.pack(v);
                }
            }
            Event::AddLight { additive, org, intensity, rgb } => {
                w.u8(11);
                w.u8(*additive as u8);
                w.f32s(org);
                w.f32s(&[*intensity]);
                w.f32s(rgb);
            }
            Event::RenderScene(fd) => {
                w.u8(12);
                w.pack(fd);
            }
            Event::SetColor(c) => {
                w.u8(13);
                w.u8(c.is_some() as u8);
                w.f32s(&c.unwrap_or([0.0; 4]));
            }
            Event::StretchPic { rect, shader } => {
                w.u8(14);
                w.f32s(rect);
                w.i32(*shader);
            }
            Event::StretchRaw(r) => {
                w.u8(15);
                w.raw(r);
            }
            Event::UploadCinematic(r) => {
                w.u8(16);
                w.raw(r);
            }
            Event::BeginFrame(s) => {
                w.u8(17);
                w.i32(*s as i32);
            }
            Event::EndFrame => w.u8(18),
            Event::Screenshot(a) => {
                w.u8(19);
                w.u8(a.is_some() as u8);
                w.str(a.as_deref().unwrap_or(""));
            }
            Event::InTime(t) => {
                w.u8(20);
                w.i32(*t);
            }
            Event::InDebugSurface(polys) => {
                w.u8(21);
                w.i32(polys.len() as i32);
                for (color, pts) in polys {
                    w.i32(*color);
                    w.i32(pts.len() as i32);
                    for p in pts {
                        w.f32s(p);
                    }
                }
            }
            Event::InCinematic(r) => {
                w.u8(22);
                w.u8(r.is_some() as u8);
                if let Some(r) = r {
                    w.raw(r);
                }
            }
        }
        *out = w.0;
    }
}

/// Why a stream did not decode
#[derive(Debug, PartialEq)]
pub struct DecodeError(pub String);

struct Rd<'a> {
    b: &'a [u8],
    at: usize,
}

type R<T> = Result<T, DecodeError>;

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        if self.b.len() - self.at < n {
            return Err(DecodeError(format!("truncated at byte {}", self.at)));
        }
        let s = &self.b[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }
    fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    fn i32(&mut self) -> R<i32> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    /// A count of things at least `each` bytes long, that must fit in what is left
    fn count(&mut self, each: usize) -> R<usize> {
        let n = self.i32()?;
        if n < 0 || (n as usize).saturating_mul(each) > self.b.len() - self.at {
            return Err(DecodeError(format!("bad count {n} at byte {}", self.at)));
        }
        Ok(n as usize)
    }
    fn f32s<const N: usize>(&mut self) -> R<[f32; N]> {
        let mut a = [0.0; N];
        for v in &mut a {
            *v = f32::from_bits(self.i32()? as u32);
        }
        Ok(a)
    }
    fn bytes(&mut self) -> R<Vec<u8>> {
        let n = self.count(1)?;
        Ok(self.take(n)?.to_vec())
    }
    fn str(&mut self) -> R<String> {
        String::from_utf8(self.bytes()?).map_err(|_| DecodeError("a name is not UTF-8".into()))
    }
    fn pack<T: Pack + Default>(&mut self) -> R<T> {
        let mut v = T::default();
        v.read_le(self.take(T::SIZE)?);
        Ok(v)
    }
    fn raw(&mut self) -> R<Raw> {
        let mut h = [0; 8];
        for v in &mut h {
            *v = self.i32()?;
        }
        Ok(Raw { x: h[0], y: h[1], w: h[2], h: h[3], cols: h[4], rows: h[5], client: h[6], dirty: h[7], data: self.bytes()? })
    }

    fn event(&mut self) -> R<Event> {
        Ok(match self.u8()? {
            0 => {
                let n = self.count(8)?;
                Event::Cvars((0..n).map(|_| Ok((self.str()?, self.str()?))).collect::<R<_>>()?)
            }
            1 => Event::BeginRegistration,
            2 => Event::Shutdown(self.u8()? != 0),
            3 => Event::Register(self.u8()?, self.str()?, self.i32()?),
            4 => Event::LoadWorld(self.str()?),
            5 => Event::EndRegistration,
            6 => Event::RegisterFont(self.str()?, self.i32()?),
            7 => {
                let (a, b, some, off) = (self.str()?, self.str()?, self.u8()? != 0, self.str()?);
                Event::RemapShader(a, b, some.then_some(off))
            }
            8 => Event::ClearScene,
            9 => Event::AddRefEntity(self.pack()?),
            10 => {
                let (shader, polys) = (self.i32()?, self.i32()?);
                let n = self.count(polyVert_t::SIZE)?;
                Event::AddPoly { shader, polys, verts: (0..n).map(|_| self.pack()).collect::<R<_>>()? }
            }
            11 => {
                let additive = self.u8()? != 0;
                let (org, [intensity], rgb) = (self.f32s()?, self.f32s()?, self.f32s()?);
                Event::AddLight { additive, org, intensity, rgb }
            }
            12 => Event::RenderScene(self.pack()?),
            13 => {
                let some = self.u8()? != 0;
                let c = self.f32s()?;
                Event::SetColor(some.then_some(c))
            }
            14 => Event::StretchPic { rect: self.f32s()?, shader: self.i32()? },
            15 => Event::StretchRaw(self.raw()?),
            16 => Event::UploadCinematic(self.raw()?),
            17 => Event::BeginFrame(self.i32()? as u32),
            18 => Event::EndFrame,
            19 => {
                let (some, a) = (self.u8()? != 0, self.str()?);
                Event::Screenshot(some.then_some(a))
            }
            20 => Event::InTime(self.i32()?),
            21 => {
                let n = self.count(8)?;
                let mut polys = Vec::with_capacity(n);
                for _ in 0..n {
                    let color = self.i32()?;
                    let m = self.count(12)?;
                    polys.push((color, (0..m).map(|_| self.f32s()).collect::<R<_>>()?));
                }
                Event::InDebugSurface(polys)
            }
            22 => Event::InCinematic(if self.u8()? != 0 { Some(self.raw()?) } else { None }),
            t => return Err(DecodeError(format!("unknown event {t} at byte {}", self.at - 1))),
        })
    }
}

/// The events of a stream file
pub fn decode(file: &[u8]) -> Result<Vec<Event>, DecodeError> {
    if file.len() < MAGIC.len() || &file[..MAGIC.len()] != MAGIC {
        return Err(DecodeError("not a scene stream".into()));
    }
    let mut rd = Rd { b: file, at: MAGIC.len() };
    let mut events = Vec::new();
    while rd.at < file.len() {
        events.push(rd.event()?);
    }
    Ok(events)
}

/// A stream file's bytes
pub fn encode(events: &[Event]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    for e in events {
        e.encode(&mut out);
    }
    out
}

// ---- the renderer's side -----------------------------------------------------------

/// The cvars the renderer registered, in order (R_Register): handles into
/// the engine's cvar arena, so a copy of the engine reads its own.
#[derive(Clone)]
struct Tracked(Vec<CvarRef>);

q3shared::global! {
    static TRACKED: Tracked = Tracked(Vec::new());
}

/// R_Register: `cv` is a renderer cvar, whose changes a stream records
pub(crate) fn track(cv: CvarRef) {
    TRACKED.with(|Tracked(t)| {
        if !t.contains(&cv) {
            t.push(cv);
        }
    });
}

struct Recorder {
    file: std::fs::File,
    buf: Vec<u8>,
    /// the cvar values the stream has said so far
    cvars: BTreeMap<String, String>,
}

/// What a renderer holds of scene streams: the recording, if one is on, and
/// while replaying, the engine's answers still to be given
pub struct StreamState {
    rec: Option<Recorder>,
    pub(crate) replaying: bool,
    inputs: VecDeque<Event>,
}

impl Clone for StreamState {
    /// A copy of the renderer records nothing: it has no effects of its own
    fn clone(&self) -> Self {
        StreamState { rec: None, replaying: self.replaying, inputs: self.inputs.clone() }
    }
}

impl StreamState {
    pub(crate) const fn new() -> Self {
        StreamState { rec: None, replaying: false, inputs: VecDeque::new() }
    }
}

/// The cvars that changed since the stream last said them
fn cvar_changes(rec: &mut Recorder) -> Vec<(String, String)> {
    let mut out = Vec::new();
    TRACKED.with(|Tracked(t)| {
        for cv in t.iter() {
            if cv.flags() & q3types::CVAR_ROM != 0 {
                continue;
            }
            let (name, value) = (cv.name().to_string_lossy().into_owned(), cv.string().to_string_lossy().into_owned());
            if rec.cvars.get(&name) != Some(&value) {
                rec.cvars.insert(name.clone(), value.clone());
                out.push((name, value));
            }
        }
    });
    out
}

/// Records `ev` if a stream is on. Cvar changes since the last event come
/// first, for the events that read cvars.
pub(crate) fn record(r: &mut Renderer, ev: impl FnOnce() -> Event) {
    let Some(rec) = r.stream.rec.as_mut() else { return };
    let ev = ev();
    let reads_cvars = !matches!(
        ev,
        Event::AddRefEntity(_)
            | Event::AddPoly { .. }
            | Event::AddLight { .. }
            | Event::SetColor(_)
            | Event::StretchPic { .. }
            | Event::InTime(_)
            | Event::InDebugSurface(_)
            | Event::InCinematic(_)
    );
    if reads_cvars {
        let changes = cvar_changes(rec);
        if !changes.is_empty() {
            Event::Cvars(changes).encode(&mut rec.buf);
        }
    }
    ev.encode(&mut rec.buf);
    if rec.buf.len() > 1 << 20 || matches!(ev, Event::Shutdown(_)) {
        // a failed write loses the rest of the stream, which the replay reports
        let _ = rec.file.write_all(&rec.buf);
        rec.buf.clear();
    }
}

/// RE_BeginRegistration ran: starts the recording `r_sceneStream` names, if
/// none is on, and says the cvars the renderer now has and the call
pub(crate) fn recorded_begin_registration(r: &mut Renderer) {
    if r.stream.rec.is_none() && !r.stream.replaying {
        let path = crate::tr_init::r_sceneStream.get().string();
        if path.as_bytes().is_empty() {
            return;
        }
        let path = path.to_string_lossy().into_owned();
        match std::fs::File::create(&path) {
            Ok(file) => {
                ri_printf!(PRINT_ALL, "Recording the scene stream to %s\n", CString::new(path.clone()).unwrap_or_default());
                r.stream.rec = Some(Recorder { file, buf: MAGIC.to_vec(), cvars: BTreeMap::new() });
            }
            Err(e) => {
                ri_printf!(PRINT_WARNING, "r_sceneStream: %s\n", CString::new(e.to_string()).unwrap_or_default());
                return;
            }
        }
    }
    // The cvars in force once R_Init has registered them (latched ones took
    // their new values) go before the call: a replay sets them, and the
    // call's own R_Register takes them as the latch does.
    record(r, || Event::BeginRegistration);
}

/// The stream is over: writes what is left
pub(crate) fn recorded_shutdown(r: &mut Renderer, destroy: bool) {
    record(r, || Event::Shutdown(destroy));
    if destroy {
        r.stream.rec = None;
    }
}

// ---- the engine's answers --------------------------------------------------------

/// The engine's clock at a 2D frame's start: asked of the engine, or in a
/// replay, what the recording was told
pub(crate) fn time_ms(r: &mut Renderer) -> i32 {
    // a frame a replay did not draw is drawn now (see Lookbehind): the clock it read then
    if r.lookbehind.drawing {
        return r.lookbehind.times.pop().unwrap_or(0);
    }
    if r.stream.replaying {
        if let Some(Event::InTime(t)) = r.stream.inputs.front() {
            let t = *t;
            r.stream.inputs.pop_front();
            return t;
        }
    }
    let t = ri!(Milliseconds());
    record(r, || Event::InTime(t));
    t
}

/// The collision map's debug surface polygons (r_debugSurface)
pub(crate) fn debug_surface(r: &mut Renderer) -> Vec<(i32, Vec<[f32; 3]>)> {
    if r.stream.replaying {
        if let Some(Event::InDebugSurface(_)) = r.stream.inputs.front() {
            let Some(Event::InDebugSurface(p)) = r.stream.inputs.pop_front() else { unreachable!() };
            return p;
        }
        return Vec::new();
    }
    let mut polys = Vec::new();
    ri!(CM_DrawDebugSurface(&mut |color, points| polys.push((color, points.to_vec()))));
    record(r, || Event::InDebugSurface(polys.clone()));
    polys
}

/// The frame a video map asks the client for
pub(crate) fn cinematic_upload(r: &mut Renderer, handle: i32) -> Option<Raw> {
    if r.stream.replaying {
        if let Some(Event::InCinematic(_)) = r.stream.inputs.front() {
            let Some(Event::InCinematic(u)) = r.stream.inputs.pop_front() else { unreachable!() };
            return u;
        }
        return None;
    }
    let u = ri!(CIN_UploadCinematic(handle)).map(|u| Raw {
        x: 0,
        y: 0,
        w: u.w,
        h: u.h,
        cols: u.cols,
        rows: u.rows,
        client: u.client,
        dirty: u.dirty as i32,
        data: u.data,
    });
    record(r, || Event::InCinematic(u.clone()));
    u
}

// ---- replay ----------------------------------------------------------------------

fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// Plays `events` into the renderer, which is shut down first (without
/// destroying the window) as a map change does. Returns the frames drawn.
pub(crate) fn replay(r: &mut Renderer, events: &[Event]) -> Result<usize, String> {
    use crate::tr_init::*;
    r.stream.rec = None;
    r.stream.replaying = true;
    r.stream.inputs.clear();
    RE_Shutdown(r, qfalse);
    let mut frames = 0;
    for (i, ev) in events.iter().enumerate() {
        match ev {
            Event::Cvars(v) => {
                for (k, s) in v {
                    ri!(Cvar_Set(&cstr(k), Some(&cstr(s))));
                }
            }
            Event::BeginRegistration => {
                let mut cfg = glconfig_t::default();
                crate::tr_model::RE_BeginRegistration(r, &mut cfg);
            }
            Event::Shutdown(d) => RE_Shutdown(r, *d as qboolean),
            Event::Register(kind, name, want) => {
                let name = cstr(name);
                let got = match kind {
                    0 => crate::tr_model::RE_RegisterModel(r, &name),
                    1 => crate::tr_image::RE_RegisterSkin(r, &name),
                    2 => crate::tr_shader::RE_RegisterShader(r, &name),
                    _ => crate::tr_shader::RE_RegisterShaderNoMip(r, &name),
                };
                if got != *want {
                    return Err(format!("event {i}: {name:?} registered as {got}, recorded as {want}"));
                }
            }
            Event::LoadWorld(n) => crate::tr_bsp::RE_LoadWorldMap(r, &cstr(n)),
            Event::EndRegistration => RE_EndRegistration(r),
            Event::RegisterFont(n, size) => {
                let mut font = fontInfo_t::default();
                crate::tr_font::RE_RegisterFont(r, &cstr(n), *size, &mut font);
            }
            Event::RemapShader(a, b, off) => {
                let off = off.as_deref().map(cstr);
                crate::tr_shader::R_RemapShader(r, &cstr(a), &cstr(b), off.as_deref());
            }
            Event::ClearScene => crate::tr_scene::RE_ClearScene(r),
            Event::AddRefEntity(e) => crate::tr_scene::RE_AddRefEntityToScene(r, e),
            Event::AddPoly { shader, polys, verts } => crate::tr_scene::RE_AddPolyToScene(r, *shader, verts, *polys),
            Event::AddLight { additive, org, intensity, rgb } => {
                let f = if *additive { crate::tr_scene::RE_AddAdditiveLightToScene } else { crate::tr_scene::RE_AddLightToScene };
                f(r, org, *intensity, rgb[0], rgb[1], rgb[2]);
            }
            Event::RenderScene(fd) => crate::tr_scene::RE_RenderScene(r, fd),
            Event::SetColor(c) => crate::tr_cmds::RE_SetColor(r, c.as_ref()),
            Event::StretchPic { rect: [x, y, w, h, s1, t1, s2, t2], shader } => {
                crate::tr_cmds::RE_StretchPic(r, *x, *y, *w, *h, *s1, *t1, *s2, *t2, *shader)
            }
            Event::StretchRaw(p) => {
                crate::tr_backend::RE_StretchRaw(r, p.x, p.y, p.w, p.h, p.cols, p.rows, &p.data, p.client, p.dirty as qboolean)
            }
            Event::UploadCinematic(p) => {
                crate::tr_backend::RE_UploadCinematic(r, p.w, p.h, p.cols, p.rows, &p.data, p.client, p.dirty as qboolean)
            }
            Event::BeginFrame(s) => crate::tr_cmds::RE_BeginFrame(r, *s),
            Event::EndFrame => {
                crate::tr_cmds::RE_EndFrame(r, None, None);
                frames += 1;
            }
            Event::Screenshot(a) => R_ScreenShot(r, a.as_deref().map(cstr).as_deref()),
            Event::InTime(_) | Event::InDebugSurface(_) | Event::InCinematic(_) => r.stream.inputs.push_back(ev.clone()),
        }
    }
    r.stream.replaying = false;
    r.stream.inputs.clear();
    Ok(frames)
}

/// `scenereplay FILE`
pub(crate) fn R_SceneReplay_f(r: &mut Renderer) {
    let path = ri!(Cmd_Argv(1));
    let path = path.to_string_lossy().into_owned();
    let events = match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|f| decode(&f).map_err(|e| e.0)) {
        Ok(e) => e,
        Err(e) => {
            ri_printf!(PRINT_ALL, "scenereplay: FAIL %s: %s\n", cstr(&path), cstr(&e));
            return;
        }
    };
    match replay(r, &events) {
        Ok(n) => ri_printf!(PRINT_ALL, "scenereplay: %d events, %d frames\n", events.len() as i32, n as i32),
        Err(e) => {
            r.stream.replaying = false;
            ri_printf!(PRINT_ALL, "scenereplay: FAIL %s\n", cstr(&e));
        }
    }
}

#[cfg(test)]
#[path = "scene_stream_tests.rs"]
mod tests;
