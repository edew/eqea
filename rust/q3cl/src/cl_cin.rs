//! cl_cin.c: video and cinematic playback. This reads a RoQ file's chunks
//! and keeps the video handles; [`crate::roq`] decodes the frames and the
//! sound.
//!
//! The C's statics are one [`Cinematics`] in [`CIN`]. As in the C, every
//! video shares one decoder (s.cin): running a different handle restarts
//! that video from its beginning.
//!
//! Found in the C (undefined there; the port stops at the bound):
//! - RoQInterrupt reads `RoQFrameSize + 8` bytes into the 64 KB `s.cin.file`;
//!   RoQFrameSize may be 65536 (the check is `> 65536`), and RoQ_init does
//!   not stop on a larger first chunk, so the read overruns into
//!   `sqrTable` and beyond. The port reads at most 64 KB. Reading the next
//!   chunk header (8 bytes at `framedata + RoQFrameSize`, also inside
//!   ROQ_PACKET chains) or a QUAD_INFO's 8 bytes past `s.cin.file`'s end:
//!   the port ends the video (FMV_EOF) / skips the chunk.
//! - Sound chunks decode into `short sbuf[32768]`: RllDecodeMonoToStereo
//!   writes 2 shorts per input byte (overrun above 16384 bytes) and
//!   RllDecodeStereoToStereo 1 per byte (above 32768); both read the chunk
//!   with no check against `s.cin.file`'s end. The port shortens the chunk
//!   so neither buffer is overrun.
//! - CIN_DrawCinematic and CIN_UploadCinematic hand the renderer more than
//!   linbuf holds for a picture larger than 512x512: the port draws nothing.
//! - When a video ends, CIN_RunCinematic calls RoQShutdown, which sets
//!   `s.currentHandle = -1`, then returns `s.cinTable[s.currentHandle].status`,
//!   i.e. `s.cinTable[-1]`. The port returns the handle's own status
//!   (FMV_IDLE after the shutdown). CL_PlayCinematic_f's wait loop reads
//!   `s.cinTable[s.currentHandle]` the same way: the port ends the loop.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later; the C is
//! Copyright (C) 1999-2005 Id Software, Inc.

use q3shared::com_err;
use q3shared::error::{ComResult, OrRaise};
use q3shared::modules::CinUpload;
use q3shared::q_shared::cstr;
use std::ffi::{c_char, c_int, c_long, c_uint, CStr};

use crate::cl_console::Con_Close;
use crate::cl_main::{cl_avidemo, cl_inGameVideo, CL_ScaledMilliseconds};
use crate::cl_scrn::SCR_AdjustFrom640;
use crate::roq::{rll_mono, rll_stereo, Roq};
use crate::shared::*;
use crate::snd_dma::{S_RawSamples, S_RawSamplesStartNow, S_StopAllSounds, S_Update};

const DEFAULT_CIN_WIDTH: c_int = 512;
const DEFAULT_CIN_HEIGHT: c_int = 512;

const ROQ_QUAD_INFO: c_uint = 0x1001;
const ROQ_CODEBOOK: c_uint = 0x1002;
const ROQ_QUAD_VQ: c_uint = 0x1011;
const ROQ_QUAD_JPEG: c_uint = 0x1012;
const ROQ_QUAD_HANG: c_uint = 0x1013;
const ROQ_PACKET: c_uint = 0x1030;
const ZA_SOUND_MONO: c_uint = 0x1020;
const ZA_SOUND_STEREO: c_uint = 0x1021;

const MAX_VIDEO_HANDLES: c_int = 16;

/// sizeof(s.cin.file): a chunk and the next one's header
const FILE_SIZE: usize = 65536;

/// What a cinematic reads and writes of the client's state: the state
/// itself when the caller holds it, None for the renderer's callbacks
/// (which only play and run a shader's video: never a system cinematic, the
/// only kind that touches `cls`).
type Cl<'a, 'b> = &'b mut Option<&'a mut ClState>;
/// A video handle (the C's cin_cache)
pub struct cin_cache {
    pub fileName: [c_char; MAX_OSPATH as usize],
    pub CIN_WIDTH: c_int,
    pub CIN_HEIGHT: c_int,
    pub xpos: c_int,
    pub ypos: c_int,
    pub width: c_int,
    pub height: c_int,
    pub looping: qboolean,
    pub holdAtEnd: qboolean,
    pub dirty: qboolean,
    pub alterGameState: qboolean,
    pub silent: qboolean,
    pub shader: qboolean,
    pub iFile: fileHandle_t,
    pub status: e_status,
    pub startTime: c_uint,
    pub lastTime: c_uint,
    pub tfps: c_long,
    pub RoQPlayed: c_long,
    pub ROQSize: c_long,
    pub RoQFrameSize: c_uint,
    pub numQuads: c_long,
    pub roq_id: c_uint,
    pub inMemory: qboolean,
    pub roq_flags: c_long,
    pub roqF0: c_long,
    pub roqF1: c_long,
    pub roqFPS: c_long,
    pub playonwalls: c_int,
    /// the offset in the decoder's frames of the frame to draw: None until
    /// one is decoded
    pub buf: Option<usize>,
}

const NO_VIDEO: cin_cache = cin_cache {
    fileName: [0; MAX_OSPATH as usize],
    CIN_WIDTH: 0,
    CIN_HEIGHT: 0,
    xpos: 0,
    ypos: 0,
    width: 0,
    height: 0,
    looping: 0,
    holdAtEnd: 0,
    dirty: 0,
    alterGameState: 0,
    silent: 0,
    shader: 0,
    iFile: 0,
    status: FMV_IDLE,
    startTime: 0,
    lastTime: 0,
    tfps: 0,
    RoQPlayed: 0,
    ROQSize: 0,
    RoQFrameSize: 0,
    numQuads: 0,
    roq_id: 0,
    inMemory: 0,
    roq_flags: 0,
    roqF0: 0,
    roqF1: 0,
    roqFPS: 0,
    playonwalls: 0,
    buf: None,
};

/// cl_cin.c's statics: the decoder (s.cin), the video handles and the one
/// being decoded, and the console's cinematic
pub struct Cinematics {
    pub roq: Roq,
    /// s.cin.file: the chunk being decoded and the next one's header
    pub file: [u8; FILE_SIZE],
    /// s.cin.currentHandle: the video the decoder is playing
    pub decoding: c_int,
    pub cinTable: [cin_cache; MAX_VIDEO_HANDLES as usize],
    pub currentHandle: c_int,
    pub CL_handle: c_int,
    /// the renderer's entry points, as the client last gave them (the
    /// renderer's own callbacks have no client state to read them from)
    pub re: Option<&'static dyn RefExport>,
}

pub static CIN: Global<Cinematics> = Global::new(Cinematics {
    roq: Roq::new(),
    file: [0; FILE_SIZE],
    decoding: 0,
    cinTable: [NO_VIDEO; MAX_VIDEO_HANDLES as usize],
    currentHandle: -1,
    CL_handle: -1,
    re: None,
});


/// The video the decoder is playing (`s.currentHandle`), as an index.
/// Panics when none is, as the C reads `s.cinTable[-1]` (undefined).
#[inline]
fn cur(s: &Cinematics) -> usize {
    usize::try_from(s.currentHandle).expect("no current video")
}

/// `(long)f` as x86-64 does it (64-bit cvttss2si): NaN and out-of-range
/// values give LONG_MIN.
#[inline]
pub fn c_ftol(f: f32) -> c_long {
    if f.is_nan() || f >= 9.223_372_036_854_775_808e18_f32 || f < -9.223_372_036_854_775_808e18_f32 {
        c_long::MIN
    } else {
        f as c_long
    }
}

/// `cls.state`: the caller's, or what the last mirror says
#[inline]
fn cls_state(cl: &Option<&mut ClState>) -> connstate_t {
    match cl {
        Some(cl) => cl.cls.state,
        None => mirror_state() as connstate_t,
    }
}

/// `CL_ScaledMilliseconds()*com_timescale->value`, the float the C stores
/// into its time fields. While cl_avidemo records, the clock is the client's
/// own (cls.realtime, which cl_avidemo steps by a fixed amount a frame)
/// instead of the wall clock, so a recording has every frame of the video,
/// the same ones every run (harness/golden.sh's cinematic scene).
#[inline]
fn scaled_time() -> f32 {
    let ms = if cl_avidemo.get().integer() != 0 { mirror_realtime() } else { CL_ScaledMilliseconds() };
    ms as f32 * com_timescale.get().value()
}

/// Gives the renderer's entry points to the cinematics, for the video
/// shaders the renderer itself uploads ([`CIN_UploadCinematic`]); the
/// client's own entry points refresh them from `cl.re`.
pub fn CIN_SetRenderer(re: Option<&'static dyn RefExport>) {
    CIN.enter().re = re;
}

pub fn CIN_CloseAllVideos() -> ComResult<()> {
    let mut g = enter();
    let mut s = CIN.enter();
    for i in 0..MAX_VIDEO_HANDLES {
        if s.cinTable[i as usize].fileName[0] != 0 {
            stop_cinematic(&mut s, &mut Some(&mut *g), i)?;
        }
    }
    Ok(())
}

pub fn CIN_HandleForVideo(s: &mut Cinematics) -> ComResult<c_int> {
    for i in 0..MAX_VIDEO_HANDLES {
        if s.cinTable[i as usize].fileName[0] == 0 {
            return Ok(i);
        }
    }
    com_err!(ERR_DROP as c_int, c"CIN_HandleForVideo: none free".as_ptr())
}

/// readQuadInfo: the picture's size
fn readQuadInfo(s: &mut Cinematics, fo: usize) {
    if s.currentHandle < 0 {
        return;
    }
    let mut info = [0u8; 8];
    info.copy_from_slice(&s.file[fo..fo + 8]);
    s.roq.quad_info(&info);
    let h = cur(s);
    s.cinTable[h].CIN_WIDTH = s.roq.xsize as c_int;
    s.cinTable[h].CIN_HEIGHT = s.roq.ysize as c_int;
}

pub fn RoQReset(s: &mut Cinematics) -> ComResult<()> {
    if s.currentHandle < 0 {
        return Ok(());
    }
    let h = cur(s);

    FS_FCloseFile(s.cinTable[h].iFile)?;
    let (_, f) = FS_FOpenFileRead(cstr(&s.cinTable[h].fileName), QTRUE)?;
    s.cinTable[h].iFile = f;
    // (id's Sys_StreamedRead, which on Unix is this FS_Read)
    FS_Read(&mut s.file[..16], f)?;
    RoQ_init(s);
    s.cinTable[h].status = FMV_LOOPED;
    Ok(())
}

/// The end-of-file check RoQInterrupt makes twice: true when the video
/// has been read to its end (and has been reset, ended or held).
fn RoQ_atEnd(s: &mut Cinematics) -> ComResult<bool> {
    let h = cur(s);
    if s.cinTable[h].RoQPlayed >= s.cinTable[h].ROQSize {
        if s.cinTable[h].holdAtEnd == QFALSE as qboolean {
            if s.cinTable[h].looping != 0 {
                RoQReset(s)?;
            } else {
                s.cinTable[h].status = FMV_EOF;
            }
        } else {
            s.cinTable[h].status = FMV_IDLE;
        }
        return Ok(true);
    }
    Ok(false)
}

/// The samples as the bytes the sound mixer takes
fn sample_bytes(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

pub fn RoQInterrupt(s: &mut Cinematics) -> ComResult<()> {
    if s.currentHandle < 0 {
        return Ok(());
    }
    let h = cur(s);

    // the frame and the next chunk's header, at most sizeof(s.cin.file)
    let want = (s.cinTable[h].RoQFrameSize as usize + 8).min(FILE_SIZE);
    FS_Read(&mut s.file[..want], s.cinTable[h].iFile)?;
    if RoQ_atEnd(s)? {
        return Ok(());
    }

    // the chunk's data: s.file[fo..]
    let mut fo: usize = 0;
    //
    // new frame is ready
    //
    loop {
        // redump:
        let data = &s.file[fo.min(FILE_SIZE)..];
        let c = &mut s.cinTable[h];
        match c.roq_id {
            ROQ_QUAD_VQ => {
                let odd = c.numQuads & 1 != 0;
                s.roq.frame(data, odd, c.roqF0, c.roqF1);
                c.buf = Some(if odd { s.roq.delta as usize } else { 0 });
                if c.numQuads == 0 {
                    // first frame
                    s.roq.copy_first();
                }
                c.numQuads += 1;
                c.dirty = QTRUE as qboolean;
            }
            ROQ_CODEBOOK => {
                s.roq.codebook(data, c.roq_flags as u16);
            }
            ZA_SOUND_MONO => {
                if c.silent == 0 {
                    // 2 shorts out per byte in: at most 16384 bytes for sbuf
                    let n = (c.RoQFrameSize as usize).min(data.len()).min(16384);
                    let samples = rll_mono(&data[..n], c.roq_flags as u16);
                    // the C passes the stereo buffer as n mono samples
                    S_RawSamples(n as c_int, 22050, 2, 1, &sample_bytes(&samples), 1.0f32);
                }
            }
            ZA_SOUND_STEREO => {
                if c.silent == 0 {
                    if c.numQuads == -1 {
                        S_Update()?;
                        S_RawSamplesStartNow();
                    }
                    let n = (c.RoQFrameSize as usize).min(data.len()).min(32768);
                    let samples = rll_stereo(&data[..n], c.roq_flags as u16);
                    S_RawSamples((n / 2) as c_int, 22050, 2, 2, &sample_bytes(&samples), 1.0f32);
                }
            }
            ROQ_QUAD_INFO => {
                if c.numQuads == -1 {
                    if data.len() >= 8 {
                        readQuadInfo(s, fo);
                    }
                    let c = &mut s.cinTable[h];
                    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
                    c.lastTime = c_ftou(scaled_time());
                    c.startTime = c.lastTime;
                }
                let c = &mut s.cinTable[h];
                if c.numQuads != 1 {
                    c.numQuads = 0;
                }
            }
            ROQ_PACKET => {
                c.inMemory = c.roq_flags as qboolean;
                c.RoQFrameSize = 0; // for header
            }
            ROQ_QUAD_HANG => {
                c.RoQFrameSize = 0;
            }
            ROQ_QUAD_JPEG => {}
            _ => {
                c.status = FMV_EOF;
            }
        }
        //
        // read in next frame data
        //
        if RoQ_atEnd(s)? {
            return Ok(());
        }

        fo = fo.wrapping_add(s.cinTable[h].RoQFrameSize as usize);
        if fo > FILE_SIZE || FILE_SIZE - fo < 8 {
            // the header is past s.cin.file's end
            s.cinTable[h].status = FMV_EOF;
            return Ok(());
        }
        let f = |i: usize| s.file[fo + i] as c_int;
        let (id, size, flags) = (f(0) + f(1) * 256, f(2) + f(3) * 256 + f(4) * 65536, f(6) + f(7) * 256);
        let (f0, f1) = (s.file[fo + 7] as c_char as c_long, s.file[fo + 6] as c_char as c_long);
        let c = &mut s.cinTable[h];
        c.roq_id = id as c_uint;
        c.RoQFrameSize = size as c_uint;
        c.roq_flags = flags as c_long;
        c.roqF0 = f0;
        c.roqF1 = f1;

        if c.RoQFrameSize > 65536 || c.roq_id == 0x1084 {
            com_dprintf!(c"roq_size>65536||roq_id==0x1084\n".as_ptr());
            c.status = FMV_EOF;
            if c.looping != 0 {
                RoQReset(s)?;
            }
            return Ok(());
        }
        if c.inMemory != 0 && c.status != FMV_EOF {
            c.inMemory -= 1;
            fo += 8;
            continue; // goto redump
        }
        break;
    }
    //
    // one more frame hits the dust
    //
    let c = &mut s.cinTable[h];
    c.RoQPlayed = c.RoQPlayed.wrapping_add(c.RoQFrameSize.wrapping_add(8) as c_long);
    Ok(())
}

pub fn RoQ_init(s: &mut Cinematics) {
    let h = cur(s);
    let file = &s.file;
    let c = &mut s.cinTable[h];
    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
    c.lastTime = c_ftou(scaled_time());
    c.startTime = c.lastTime;

    c.RoQPlayed = 24;

    /*	get frame rate */
    c.roqFPS = file[6] as c_long + file[7] as c_long * 256;

    if c.roqFPS == 0 {
        c.roqFPS = 30;
    }

    c.numQuads = -1;

    c.roq_id = file[8] as c_uint + file[9] as c_uint * 256;
    c.RoQFrameSize = file[10] as c_uint + file[11] as c_uint * 256 + file[12] as c_uint * 65536;
    c.roq_flags = file[14] as c_long + file[15] as c_long * 256;

    // the C returns here when RoQFrameSize > 65536 || !RoQFrameSize: the
    // end of the function anyway
}

pub fn RoQShutdown(s: &mut Cinematics, cl: Cl) -> ComResult<()> {
    let h = cur(s);

    if s.cinTable[h].buf.is_none() {
        return Ok(());
    }

    if s.cinTable[h].status == FMV_IDLE {
        return Ok(());
    }
    com_dprintf!(c"finished cinematic\n".as_ptr());
    s.cinTable[h].status = FMV_IDLE;

    if s.cinTable[h].iFile != 0 {
        FS_FCloseFile(s.cinTable[h].iFile)?;
        s.cinTable[h].iFile = 0;
    }

    if s.cinTable[h].alterGameState != 0 {
        if let Some(cl) = cl.as_deref_mut() {
            cl.cls.state = CA_DISCONNECTED;
        }
        // we can't just do a vstr nextmap, because
        // if we are aborting the intro cinematic with
        // a devmap command, nextmap would be valid by
        // the time it was referenced
        let nextmap = Cvar_VariableString(c"nextmap");
        if !nextmap.is_empty() {
            Cbuf_ExecuteText(EXEC_APPEND as c_int, &va!(c"%s\n", nextmap))?;
            Cvar_Set(c"nextmap", c"")?;
        }
        s.CL_handle = -1;
    }
    s.cinTable[h].fileName[0] = 0;
    s.currentHandle = -1;
    Ok(())
}

/// SCR_StopCinematic
pub fn CIN_StopCinematic(cl: &mut ClState, handle: c_int) -> ComResult<e_status> {
    let mut s = CIN.enter();
    s.re = cl.re;
    stop_cinematic(&mut s, &mut Some(cl), handle)
}

fn stop_cinematic(s: &mut Cinematics, cl: Cl, handle: c_int) -> ComResult<e_status> {
    if !(0..MAX_VIDEO_HANDLES).contains(&handle) || s.cinTable[handle as usize].status == FMV_EOF {
        return Ok(FMV_EOF);
    }
    s.currentHandle = handle;
    let h = cur(s);

    com_dprintf!(c"trFMV::stop(), closing %s\n".as_ptr(), s.cinTable[h].fileName.as_ptr());

    if s.cinTable[h].buf.is_none() {
        return Ok(FMV_EOF);
    }

    if s.cinTable[h].alterGameState != 0 && cls_state(cl) != CA_CINEMATIC {
        return Ok(s.cinTable[h].status);
    }
    s.cinTable[h].status = FMV_EOF;
    RoQShutdown(s, cl)?;

    Ok(FMV_EOF)
}

/// SCR_RunCinematic: fetch and decompress the pending frame
pub fn CIN_RunCinematic(cl: &mut ClState, handle: c_int) -> ComResult<e_status> {
    let mut s = CIN.enter();
    s.re = cl.re;
    run_cinematic(&mut s, &mut Some(cl), handle)
}

fn run_cinematic(s: &mut Cinematics, cl: Cl, handle: c_int) -> ComResult<e_status> {
    // bk001204 - init
    let mut start: c_int;
    let thisTime: c_int;

    if !(0..MAX_VIDEO_HANDLES).contains(&handle) || s.cinTable[handle as usize].status == FMV_EOF {
        return Ok(FMV_EOF);
    }

    if s.decoding != handle {
        s.currentHandle = handle;
        s.decoding = s.currentHandle;
        s.cinTable[s.currentHandle as usize].status = FMV_EOF;
        RoQReset(s)?;
    }

    if s.cinTable[handle as usize].playonwalls < -1 {
        return Ok(s.cinTable[handle as usize].status);
    }

    s.currentHandle = handle;
    let h = handle as usize;

    if s.cinTable[h].alterGameState != 0 && cls_state(cl) != CA_CINEMATIC {
        return Ok(s.cinTable[h].status);
    }

    if s.cinTable[h].status == FMV_IDLE {
        return Ok(s.cinTable[h].status);
    }

    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
    thisTime = c_ftoi(scaled_time());
    {
        let c = &mut s.cinTable[h];
        if c.shader != 0 && ((thisTime as c_uint).wrapping_sub(c.lastTime) as c_int).wrapping_abs() > 100 {
            c.startTime = c.startTime.wrapping_add((thisTime as c_uint).wrapping_sub(c.lastTime));
        }
        // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
        c.tfps = c_ftol(((scaled_time() - c.startTime as f32) * 3.0f32) / 100.0f32);

        start = c.startTime as c_int;
    }
    while s.cinTable[h].tfps != s.cinTable[h].numQuads && s.cinTable[h].status == FMV_PLAY {
        RoQInterrupt(s)?;
        let c = &mut s.cinTable[h];
        if start as c_uint != c.startTime {
            // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
            c.tfps = c_ftol(((scaled_time() - c.startTime as f32) * 3.0f32) / 100.0f32);
            start = c.startTime as c_int;
        }
    }

    s.cinTable[h].lastTime = thisTime as c_uint;

    if s.cinTable[h].status == FMV_LOOPED {
        s.cinTable[h].status = FMV_PLAY;
    }

    if s.cinTable[h].status == FMV_EOF {
        if s.cinTable[h].looping != 0 {
            RoQReset(s)?;
        } else {
            RoQShutdown(s, cl)?;
        }
    }

    if s.currentHandle < 0 {
        // RoQShutdown ended it: the C reads s.cinTable[-1] (module doc)
        return Ok(s.cinTable[h].status);
    }
    Ok(s.cinTable[cur(s)].status)
}

/// CIN_RunCinematic for refimport_t (the renderer holds no client state):
/// its error is raised
pub fn CIN_RunCinematic_ri(handle: c_int) -> e_status {
    run_cinematic(&mut CIN.enter(), &mut None, handle).or_raise()
}

/// CIN_PlayCinematic for refimport_t: its error is raised. The C also
/// closes the console when a video starts (Con_Close), which needs the
/// client's state: not done for the renderer's videos.
pub fn CIN_PlayCinematic_ri(arg: &CStr, x: c_int, y: c_int, w: c_int, h: c_int, systemBits: c_int) -> c_int {
    play_cinematic(None, arg, x, y, w, h, systemBits).or_raise()
}

/// CL_PlayCinematic: `g` is the client's state (let go of for the call
/// into the UI)
pub fn CIN_PlayCinematic(
    g: &mut ClGuard,
    arg: &CStr,
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
    systemBits: c_int,
) -> ComResult<c_int> {
    play_cinematic(Some(g), arg, x, y, w, h, systemBits)
}

fn play_cinematic(
    mut g: Option<&mut ClGuard>,
    arg: &CStr,
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
    systemBits: c_int,
) -> ComResult<c_int> {
    let mut s = CIN.enter();
    let RoQID: u16;
    let mut name = [0 as c_char; MAX_OSPATH as usize];

    if let Some(g) = &g {
        s.re = g.re;
    }

    if !arg.to_bytes().contains(&b'/') && !arg.to_bytes().contains(&b'\\') {
        com_sprintf!(&mut name, c"video/%s", arg);
    } else {
        com_sprintf!(&mut name, c"%s", arg);
    }

    if systemBits & CIN_system == 0 {
        for i in 0..MAX_VIDEO_HANDLES {
            if cstr(&s.cinTable[i as usize].fileName) == cstr(&name) {
                return Ok(i);
            }
        }
    }

    com_dprintf!(c"SCR_PlayCinematic( %s )\n".as_ptr(), arg.as_ptr());

    s.roq.reset();
    s.file = [0; FILE_SIZE];
    s.currentHandle = CIN_HandleForVideo(&mut s)?;
    let hd = cur(&s);

    s.decoding = s.currentHandle;

    Q_strncpyz(&mut s.cinTable[hd].fileName, cstr(&name));

    s.cinTable[hd].ROQSize = 0;
    let (size, f) = FS_FOpenFileRead(cstr(&name), QTRUE)?;
    s.cinTable[hd].ROQSize = size as c_long;
    s.cinTable[hd].iFile = f;

    if s.cinTable[hd].ROQSize <= 0 {
        com_dprintf!(c"play(%s), ROQSize<=0\n".as_ptr(), arg.as_ptr());
        s.cinTable[hd].fileName[0] = 0;
        return Ok(-1);
    }

    let handle = s.currentHandle;
    set_extents(&mut s, handle, x, y, w, h);
    set_looping(&mut s, handle, (systemBits & CIN_loop != 0) as qboolean);

    {
        let c = &mut s.cinTable[hd];
        c.CIN_HEIGHT = DEFAULT_CIN_HEIGHT;
        c.CIN_WIDTH = DEFAULT_CIN_WIDTH;
        c.holdAtEnd = (systemBits & CIN_hold != 0) as qboolean;
        c.alterGameState = (systemBits & CIN_system != 0) as qboolean;
        c.playonwalls = 1;
        c.silent = (systemBits & CIN_silent != 0) as qboolean;
        c.shader = (systemBits & CIN_shader != 0) as qboolean;
    }

    if s.cinTable[hd].alterGameState != 0 {
        // close the menu: the UI can call back into the cinematics, so the
        // decoder's state is let go of
        drop(s);
        if uivm().is_some() {
            if let Some(g) = g.as_deref_mut() {
                crate::cl_ui::ui_set_active_menu(g, UIMENU_NONE)?;
            }
        }
        s = CIN.enter();
    } else {
        s.cinTable[hd].playonwalls = cl_inGameVideo.get().integer();
    }

    let file = s.cinTable[hd].iFile;
    FS_Read(&mut s.file[..16], file)?;

    RoQID = (s.file[0] as c_int + s.file[1] as c_int * 256) as u16;
    if RoQID == 0x1084 {
        RoQ_init(&mut s);

        s.cinTable[hd].status = FMV_PLAY;
        com_dprintf!(c"trFMV::play(), playing %s\n".as_ptr(), arg.as_ptr());

        if s.cinTable[hd].alterGameState != 0 {
            if let Some(g) = g.as_deref_mut() {
                g.cls.state = CA_CINEMATIC;
            }
        }

        if let Some(g) = g.as_deref_mut() {
            Con_Close(g);
        }

        S_RawSamplesStartNow();

        return Ok(s.currentHandle);
    }
    com_dprintf!(c"trFMV::play(), invalid RoQ ID\n".as_ptr());

    let mut cl = g.as_deref_mut().map(|g| &mut **g);
    RoQShutdown(&mut s, &mut cl)?;
    Ok(-1)
}

pub fn CIN_SetExtents(handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    set_extents(&mut CIN.enter(), handle, x, y, w, h)
}

fn set_extents(s: &mut Cinematics, handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    if !(0..MAX_VIDEO_HANDLES).contains(&handle) || s.cinTable[handle as usize].status == FMV_EOF {
        return;
    }
    let c = &mut s.cinTable[handle as usize];
    c.xpos = x;
    c.ypos = y;
    c.width = w;
    c.height = h;
    c.dirty = QTRUE as qboolean;
}

fn set_looping(s: &mut Cinematics, handle: c_int, loop_: qboolean) {
    if !(0..MAX_VIDEO_HANDLES).contains(&handle) || s.cinTable[handle as usize].status == FMV_EOF {
        return;
    }
    s.cinTable[handle as usize].looping = loop_;
}

/// The `len` bytes of the decoder's frames at `off`, if it holds them
fn frame_bytes(roq: &Roq, off: usize, len: usize) -> Option<&[u8]> {
    roq.frames.get(off..off.checked_add(len)?)
}

/// SCR_DrawCinematic
pub fn CIN_DrawCinematic(cl: &mut ClState, handle: c_int) {
    let mut s = CIN.enter();
    s.re = cl.re;
    draw_cinematic(&mut s, cl, handle)
}

fn draw_cinematic(s: &mut Cinematics, cl: &mut ClState, handle: c_int) {
    if !(0..MAX_VIDEO_HANDLES).contains(&handle) || s.cinTable[handle as usize].status == FMV_EOF {
        return;
    }
    let c = &mut s.cinTable[handle as usize];

    let Some(buf) = c.buf else { return };

    let mut x = c.xpos as f32;
    let mut y = c.ypos as f32;
    let mut w = c.width as f32;
    let mut h = c.height as f32;
    SCR_AdjustFrom640(cl, Some(&mut x), Some(&mut y), Some(&mut w), Some(&mut h));

    let len = (c.CIN_WIDTH as usize).wrapping_mul(c.CIN_HEIGHT as usize).wrapping_mul(4);
    if let (Some(f), Some(pixels)) = (cl.re, frame_bytes(&s.roq, buf, len)) {
        f.DrawStretchRaw(
            c_ftoi(x),
            c_ftoi(y),
            c_ftoi(w),
            c_ftoi(h),
            c.CIN_WIDTH,
            c.CIN_HEIGHT,
            pixels,
            handle,
            c.dirty,
        );
    }
    c.dirty = QFALSE as qboolean;
}

pub fn CL_PlayCinematic_f() -> ComResult<()> {
    let mut g = enter();
    let mut bits: c_int = CIN_system;

    com_dprintf!(c"CL_PlayCinematic_f\n".as_ptr());
    if g.cls.state == CA_CINEMATIC {
        SCR_StopCinematic(&mut g)?;
    }

    let arg = Cmd_Argv(1);
    let arg2 = Cmd_Argv(2);

    if arg2.to_bytes().first() == Some(&b'1')
        || Q_stricmp(&arg, c"demoend.roq") == 0
        || Q_stricmp(&arg, c"end.roq") == 0
    {
        bits |= CIN_hold;
    }
    if arg2.to_bytes().first() == Some(&b'2') {
        bits |= CIN_loop;
    }

    S_StopAllSounds()?;

    let handle = play_cinematic(Some(&mut g), &arg, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT, bits)?;
    let mut s = CIN.enter();
    s.CL_handle = handle;
    if s.CL_handle >= 0 {
        loop {
            scr_run_cinematic(&mut s, &mut Some(&mut *g))?;
            // the avidemo clock (scaled_time) stands still until the next
            // frame: the first frame comes then
            if cl_avidemo.get().integer() != 0 {
                break;
            }
            // wait for first frame (load codebook and sound); the C reads
            // s.cinTable[-1] once the video has ended (module doc)
            if !(0..MAX_VIDEO_HANDLES).contains(&s.currentHandle) {
                break;
            }
            let c = &s.cinTable[cur(&s)];
            if !(c.buf.is_none() && c.status == FMV_PLAY) {
                break;
            }
        }
    }
    Ok(())
}

pub fn SCR_DrawCinematic(cl: &mut ClState) {
    let mut s = CIN.enter();
    s.re = cl.re;
    if s.CL_handle >= 0 && s.CL_handle < MAX_VIDEO_HANDLES {
        let handle = s.CL_handle;
        draw_cinematic(&mut s, cl, handle);
    }
}

pub fn SCR_RunCinematic(cl: &mut ClState) -> ComResult<()> {
    let mut s = CIN.enter();
    s.re = cl.re;
    scr_run_cinematic(&mut s, &mut Some(cl))
}

fn scr_run_cinematic(s: &mut Cinematics, cl: Cl) -> ComResult<()> {
    if s.CL_handle >= 0 && s.CL_handle < MAX_VIDEO_HANDLES {
        let handle = s.CL_handle;
        run_cinematic(s, cl, handle)?;
    }
    Ok(())
}

pub fn SCR_StopCinematic(cl: &mut ClState) -> ComResult<()> {
    let mut s = CIN.enter();
    s.re = cl.re;
    if s.CL_handle >= 0 && s.CL_handle < MAX_VIDEO_HANDLES {
        let handle = s.CL_handle;
        stop_cinematic(&mut s, &mut Some(cl), handle)?;
        S_StopAllSounds()?;
        s.CL_handle = -1;
    }
    Ok(())
}

/// CIN_UploadCinematic, for the renderer (which holds no client state): the
/// frame to upload (the renderer calls its own UploadCinematic with it)
pub fn CIN_UploadCinematic(handle: c_int) -> Option<CinUpload> {
    let mut guard = CIN.enter();
    let s = &mut *guard;
    if !(0..MAX_VIDEO_HANDLES).contains(&handle) {
        return None;
    }
    let c = &mut s.cinTable[handle as usize];
    let buf = c.buf?;
    if c.playonwalls <= 0 && c.dirty != 0 {
        if c.playonwalls == 0 {
            c.playonwalls = -1;
        } else if c.playonwalls == -1 {
            c.playonwalls = -2;
        } else {
            c.dirty = QFALSE as qboolean;
        }
    }
    let up = frame_bytes(&s.roq, buf, 256 * 256 * 4).map(|pixels| CinUpload {
        w: 256,
        h: 256,
        cols: 256,
        rows: 256,
        data: pixels.to_vec(),
        client: handle,
        dirty: c.dirty,
    });
    if cl_inGameVideo.get().integer() == 0 && c.playonwalls == 1 {
        c.playonwalls -= 1;
    }
    up
}
