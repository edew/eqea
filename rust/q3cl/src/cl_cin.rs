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
//! - CIN_DrawCinematic's downsampling (Rage Pro / maxTextureSize <= 256)
//!   reads fixed 512x512 or 512x256 strides from `buf`, past linbuf for
//!   other sizes: the port reads 0 outside linbuf. Its other path, and
//!   CIN_UploadCinematic, hand the renderer more than linbuf holds for a
//!   picture larger than 512x512: the port draws nothing.
//! - When a video ends, CIN_RunCinematic calls RoQShutdown, which sets
//!   `s.currentHandle = -1`, then returns `s.cinTable[s.currentHandle].status`,
//!   i.e. `s.cinTable[-1]`. The port returns the handle's own status
//!   (FMV_IDLE after the shutdown). CL_PlayCinematic_f's wait loop reads
//!   `s.cinTable[s.currentHandle]` the same way: the port ends the loop.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later; the C is
//! Copyright (C) 1999-2005 Id Software, Inc.

use crate::cl_main::client;
use std::ffi::{c_char, c_int, c_long, c_uint, c_void};

use crate::cl_console::Con_Close;
use crate::cl_main::{cl_inGameVideo, CL_ScaledMilliseconds};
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
    pub drawX: c_long,
    pub drawY: c_long,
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
    drawX: 0,
    drawY: 0,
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
}

pub static CIN: Global<Cinematics> = Global::new(Cinematics {
    roq: Roq::new(),
    file: [0; FILE_SIZE],
    decoding: 0,
    cinTable: [NO_VIDEO; MAX_VIDEO_HANDLES as usize],
    currentHandle: -1,
    CL_handle: -1,
});

/// `s.cinTable[s.currentHandle]`
#[inline]
unsafe fn cur(s: &mut Cinematics) -> *mut cin_cache {
    addr_of_mut!(s.cinTable[s.currentHandle as usize])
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

/// `CL_ScaledMilliseconds()*com_timescale->value`, the float the C stores
/// into its time fields
#[inline]
unsafe fn scaled_time() -> f32 {
    CL_ScaledMilliseconds() as f32 * com_timescale.get().value()
}

pub unsafe extern "C" fn CIN_CloseAllVideos() {
    let s = CIN.get();
    for i in 0..MAX_VIDEO_HANDLES {
        if s.cinTable[i as usize].fileName[0] != 0 {
            stop_cinematic(s, i);
        }
    }
}

pub unsafe fn CIN_HandleForVideo(s: &mut Cinematics) -> c_int {
    for i in 0..MAX_VIDEO_HANDLES {
        if s.cinTable[i as usize].fileName[0] == 0 {
            return i;
        }
    }
    com_error!(ERR_DROP as c_int, c!("CIN_HandleForVideo: none free"));
}

/// readQuadInfo: the picture's size, and the size drawn
unsafe fn readQuadInfo(s: &mut Cinematics, fo: usize) {
    if s.currentHandle < 0 {
        return;
    }
    let mut info = [0u8; 8];
    info.copy_from_slice(&s.file[fo..fo + 8]);
    s.roq.quad_info(&info);
    let c = &mut *cur(s);

    c.CIN_WIDTH = s.roq.xsize as c_int;
    c.CIN_HEIGHT = s.roq.ysize as c_int;
    c.drawX = c.CIN_WIDTH as c_long;
    c.drawY = c.CIN_HEIGHT as c_long;

    // rage pro is very slow at 512 wide textures, voodoo can't do it at all
    if (*glConfig()).hardwareType == GLHW_RAGEPRO || (*glConfig()).maxTextureSize <= 256 {
        c.drawX = c.drawX.min(256);
        c.drawY = c.drawY.min(256);
        if c.CIN_WIDTH != 256 || c.CIN_HEIGHT != 256 {
            com_printf!(c!("HACK: approxmimating cinematic for Rage Pro or Voodoo\n"));
        }
    }
}

pub unsafe fn RoQReset(s: &mut Cinematics) {
    if s.currentHandle < 0 {
        return;
    }
    let c = cur(s);

    FS_FCloseFile((*c).iFile);
    FS_FOpenFileRead((*c).fileName.as_ptr(), addr_of_mut!((*c).iFile), QTRUE);
    // (id's Sys_StreamedRead, which on Unix is this FS_Read)
    FS_Read(s.file.as_mut_ptr() as *mut c_void, 16, (*c).iFile);
    RoQ_init(s);
    (*c).status = FMV_LOOPED;
}

/// The end-of-file check RoQInterrupt makes twice: true when the video
/// has been read to its end (and has been reset, ended or held).
unsafe fn RoQ_atEnd(s: &mut Cinematics, c: *mut cin_cache) -> bool {
    if (*c).RoQPlayed >= (*c).ROQSize {
        if (*c).holdAtEnd == QFALSE as qboolean {
            if (*c).looping != 0 {
                RoQReset(s);
            } else {
                (*c).status = FMV_EOF;
            }
        } else {
            (*c).status = FMV_IDLE;
        }
        return true;
    }
    false
}

pub unsafe fn RoQInterrupt(s: &mut Cinematics) {
    if s.currentHandle < 0 {
        return;
    }
    let c = cur(s);

    // the frame and the next chunk's header, at most sizeof(s.cin.file)
    let want = ((*c).RoQFrameSize as usize + 8).min(FILE_SIZE);
    FS_Read(s.file.as_mut_ptr() as *mut c_void, want as c_int, (*c).iFile);
    if RoQ_atEnd(s, c) {
        return;
    }

    // the chunk's data: s.file[fo..]
    let mut fo: usize = 0;
    //
    // new frame is ready
    //
    loop {
        // redump:
        let data = &s.file[fo.min(FILE_SIZE)..];
        match (*c).roq_id {
            ROQ_QUAD_VQ => {
                let odd = (*c).numQuads & 1 != 0;
                s.roq.frame(data, odd, (*c).roqF0, (*c).roqF1);
                (*c).buf = Some(if odd { s.roq.delta as usize } else { 0 });
                if (*c).numQuads == 0 {
                    // first frame
                    s.roq.copy_first();
                }
                (*c).numQuads += 1;
                (*c).dirty = QTRUE as qboolean;
            }
            ROQ_CODEBOOK => {
                s.roq.codebook(data, (*c).roq_flags as u16);
            }
            ZA_SOUND_MONO => {
                if (*c).silent == 0 {
                    // 2 shorts out per byte in: at most 16384 bytes for sbuf
                    let n = ((*c).RoQFrameSize as usize).min(data.len()).min(16384);
                    let samples = rll_mono(&data[..n], (*c).roq_flags as u16);
                    // the C passes the stereo buffer as n mono samples
                    S_RawSamples(n as c_int, 22050, 2, 1, samples.as_ptr() as *const byte, 1.0f32);
                }
            }
            ZA_SOUND_STEREO => {
                if (*c).silent == 0 {
                    if (*c).numQuads == -1 {
                        S_Update();
                        S_RawSamplesStartNow();
                    }
                    let n = ((*c).RoQFrameSize as usize).min(data.len()).min(32768);
                    let samples = rll_stereo(&data[..n], (*c).roq_flags as u16);
                    S_RawSamples((n / 2) as c_int, 22050, 2, 2, samples.as_ptr() as *const byte, 1.0f32);
                }
            }
            ROQ_QUAD_INFO => {
                if (*c).numQuads == -1 {
                    if data.len() >= 8 {
                        readQuadInfo(s, fo);
                    }
                    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
                    (*c).lastTime = c_ftou(scaled_time());
                    (*c).startTime = (*c).lastTime;
                }
                if (*c).numQuads != 1 {
                    (*c).numQuads = 0;
                }
            }
            ROQ_PACKET => {
                (*c).inMemory = (*c).roq_flags as qboolean;
                (*c).RoQFrameSize = 0; // for header
            }
            ROQ_QUAD_HANG => {
                (*c).RoQFrameSize = 0;
            }
            ROQ_QUAD_JPEG => {}
            _ => {
                (*c).status = FMV_EOF;
            }
        }
        //
        // read in next frame data
        //
        if RoQ_atEnd(s, c) {
            return;
        }

        fo = fo.wrapping_add((*c).RoQFrameSize as usize);
        if fo > FILE_SIZE || FILE_SIZE - fo < 8 {
            // the header is past s.cin.file's end
            (*c).status = FMV_EOF;
            return;
        }
        let f = |i: usize| s.file[fo + i] as c_int;
        (*c).roq_id = (f(0) + f(1) * 256) as c_uint;
        (*c).RoQFrameSize = (f(2) + f(3) * 256 + f(4) * 65536) as c_uint;
        (*c).roq_flags = (f(6) + f(7) * 256) as c_long;
        (*c).roqF0 = s.file[fo + 7] as c_char as c_long;
        (*c).roqF1 = s.file[fo + 6] as c_char as c_long;

        if (*c).RoQFrameSize > 65536 || (*c).roq_id == 0x1084 {
            com_dprintf!(c!("roq_size>65536||roq_id==0x1084\n"));
            (*c).status = FMV_EOF;
            if (*c).looping != 0 {
                RoQReset(s);
            }
            return;
        }
        if (*c).inMemory != 0 && (*c).status != FMV_EOF {
            (*c).inMemory -= 1;
            fo += 8;
            continue; // goto redump
        }
        break;
    }
    //
    // one more frame hits the dust
    //
    (*c).RoQPlayed = (*c).RoQPlayed.wrapping_add((*c).RoQFrameSize.wrapping_add(8) as c_long);
}

pub unsafe fn RoQ_init(s: &mut Cinematics) {
    let c = cur(s);
    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
    (*c).lastTime = c_ftou(scaled_time());
    (*c).startTime = (*c).lastTime;

    (*c).RoQPlayed = 24;

    /*	get frame rate */
    (*c).roqFPS = s.file[6] as c_long + s.file[7] as c_long * 256;

    if (*c).roqFPS == 0 {
        (*c).roqFPS = 30;
    }

    (*c).numQuads = -1;

    (*c).roq_id = s.file[8] as c_uint + s.file[9] as c_uint * 256;
    (*c).RoQFrameSize = s.file[10] as c_uint + s.file[11] as c_uint * 256 + s.file[12] as c_uint * 65536;
    (*c).roq_flags = s.file[14] as c_long + s.file[15] as c_long * 256;

    // the C returns here when RoQFrameSize > 65536 || !RoQFrameSize: the
    // end of the function anyway
}

pub unsafe fn RoQShutdown(s: &mut Cinematics) {
    let c = cur(s);

    if (*c).buf.is_none() {
        return;
    }

    if (*c).status == FMV_IDLE {
        return;
    }
    com_dprintf!(c!("finished cinematic\n"));
    (*c).status = FMV_IDLE;

    if (*c).iFile != 0 {
        FS_FCloseFile((*c).iFile);
        (*c).iFile = 0;
    }

    if (*c).alterGameState != 0 {
        client!().cls.state = CA_DISCONNECTED;
        // we can't just do a vstr nextmap, because
        // if we are aborting the intro cinematic with
        // a devmap command, nextmap would be valid by
        // the time it was referenced
        let nextmap = Cvar_VariableString(c!("nextmap"));
        if *nextmap != 0 {
            Cbuf_ExecuteText(EXEC_APPEND as c_int, va!(c!("%s\n"), nextmap));
            Cvar_Set(c!("nextmap"), c!(""));
        }
        s.CL_handle = -1;
    }
    (*c).fileName[0] = 0;
    s.currentHandle = -1;
}

/// SCR_StopCinematic
pub unsafe fn CIN_StopCinematic(handle: c_int) -> e_status {
    stop_cinematic(CIN.get(), handle)
}

unsafe fn stop_cinematic(s: &mut Cinematics, handle: c_int) -> e_status {
    if handle < 0 || handle >= MAX_VIDEO_HANDLES || s.cinTable[handle as usize].status == FMV_EOF {
        return FMV_EOF;
    }
    s.currentHandle = handle;
    let c = cur(s);

    com_dprintf!(c!("trFMV::stop(), closing %s\n"), (*c).fileName.as_ptr());

    if (*c).buf.is_none() {
        return FMV_EOF;
    }

    if (*c).alterGameState != 0 && client!().cls.state != CA_CINEMATIC {
        return (*c).status;
    }
    (*c).status = FMV_EOF;
    RoQShutdown(s);

    FMV_EOF
}

/// SCR_RunCinematic: fetch and decompress the pending frame
pub unsafe extern "C" fn CIN_RunCinematic(handle: c_int) -> e_status {
    run_cinematic(CIN.get(), handle)
}

unsafe fn run_cinematic(s: &mut Cinematics, handle: c_int) -> e_status {
    // bk001204 - init
    let mut start: c_int;
    let thisTime: c_int;

    if handle < 0 || handle >= MAX_VIDEO_HANDLES || s.cinTable[handle as usize].status == FMV_EOF {
        return FMV_EOF;
    }

    if s.decoding != handle {
        s.currentHandle = handle;
        s.decoding = s.currentHandle;
        s.cinTable[s.currentHandle as usize].status = FMV_EOF;
        RoQReset(s);
    }

    if s.cinTable[handle as usize].playonwalls < -1 {
        return s.cinTable[handle as usize].status;
    }

    s.currentHandle = handle;
    let c = cur(s);

    if (*c).alterGameState != 0 && client!().cls.state != CA_CINEMATIC {
        return (*c).status;
    }

    if (*c).status == FMV_IDLE {
        return (*c).status;
    }

    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
    thisTime = c_ftoi(scaled_time());
    if (*c).shader != 0 && ((thisTime as c_uint).wrapping_sub((*c).lastTime) as c_int).wrapping_abs() > 100 {
        (*c).startTime = (*c).startTime.wrapping_add((thisTime as c_uint).wrapping_sub((*c).lastTime));
    }
    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
    (*c).tfps = c_ftol(((scaled_time() - (*c).startTime as f32) * 3.0f32) / 100.0f32);

    start = (*c).startTime as c_int;
    while (*c).tfps != (*c).numQuads && (*c).status == FMV_PLAY {
        RoQInterrupt(s);
        if start as c_uint != (*c).startTime {
            // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
            (*c).tfps = c_ftol(((scaled_time() - (*c).startTime as f32) * 3.0f32) / 100.0f32);
            start = (*c).startTime as c_int;
        }
    }

    (*c).lastTime = thisTime as c_uint;

    if (*c).status == FMV_LOOPED {
        (*c).status = FMV_PLAY;
    }

    if (*c).status == FMV_EOF {
        if (*c).looping != 0 {
            RoQReset(s);
        } else {
            RoQShutdown(s);
        }
    }

    if s.currentHandle < 0 {
        // RoQShutdown ended it: the C reads s.cinTable[-1] (module doc)
        return s.cinTable[handle as usize].status;
    }
    (*cur(s)).status
}

/// CL_PlayCinematic
pub unsafe extern "C" fn CIN_PlayCinematic(
    arg: *const c_char,
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
    systemBits: c_int,
) -> c_int {
    let mut s = CIN.get();
    let RoQID: u16;
    let mut name = [0 as c_char; MAX_OSPATH as usize];

    if strstr(arg, c!("/")).is_null() && strstr(arg, c!("\\")).is_null() {
        com_sprintf!(name.as_mut_ptr(), name.len() as c_int, c!("video/%s"), arg);
    } else {
        com_sprintf!(name.as_mut_ptr(), name.len() as c_int, c!("%s"), arg);
    }

    if systemBits & CIN_system == 0 {
        for i in 0..MAX_VIDEO_HANDLES {
            if strcmp(s.cinTable[i as usize].fileName.as_ptr(), name.as_ptr()) == 0 {
                return i;
            }
        }
    }

    com_dprintf!(c!("SCR_PlayCinematic( %s )\n"), arg);

    s.roq.reset();
    s.file = [0; FILE_SIZE];
    s.currentHandle = CIN_HandleForVideo(s);
    let mut c = cur(s);

    s.decoding = s.currentHandle;

    strcpy_bounded((*c).fileName.as_mut_ptr(), name.as_ptr(), MAX_OSPATH as usize);

    (*c).ROQSize = 0;
    (*c).ROQSize = FS_FOpenFileRead((*c).fileName.as_ptr(), addr_of_mut!((*c).iFile), QTRUE) as c_long;

    if (*c).ROQSize <= 0 {
        com_dprintf!(c!("play(%s), ROQSize<=0\n"), arg);
        (*c).fileName[0] = 0;
        return -1;
    }

    set_extents(s, s.currentHandle, x, y, w, h);
    set_looping(s, s.currentHandle, (systemBits & CIN_loop != 0) as qboolean);

    (*c).CIN_HEIGHT = DEFAULT_CIN_HEIGHT;
    (*c).CIN_WIDTH = DEFAULT_CIN_WIDTH;
    (*c).holdAtEnd = (systemBits & CIN_hold != 0) as qboolean;
    (*c).alterGameState = (systemBits & CIN_system != 0) as qboolean;
    (*c).playonwalls = 1;
    (*c).silent = (systemBits & CIN_silent != 0) as qboolean;
    (*c).shader = (systemBits & CIN_shader != 0) as qboolean;

    if (*c).alterGameState != 0 {
        // close the menu: the UI can call back into the cinematics
        if !client!().uivm.is_null() {
            vm_call(client!().uivm, UI_SET_ACTIVE_MENU as c_int, &[UIMENU_NONE as c_int]);
        }
        s = CIN.get();
        c = cur(s);
    } else {
        (*c).playonwalls = cl_inGameVideo.get().integer();
    }

    FS_Read(s.file.as_mut_ptr() as *mut c_void, 16, (*c).iFile);

    RoQID = (s.file[0] as c_int + s.file[1] as c_int * 256) as u16;
    if RoQID == 0x1084 {
        RoQ_init(s);

        (*c).status = FMV_PLAY;
        com_dprintf!(c!("trFMV::play(), playing %s\n"), arg);

        if (*c).alterGameState != 0 {
            client!().cls.state = CA_CINEMATIC;
        }

        Con_Close();

        S_RawSamplesStartNow();

        return s.currentHandle;
    }
    com_dprintf!(c!("trFMV::play(), invalid RoQ ID\n"));

    RoQShutdown(s);
    -1
}

pub unsafe fn CIN_SetExtents(handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    set_extents(CIN.get(), handle, x, y, w, h)
}

fn set_extents(s: &mut Cinematics, handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    if handle < 0 || handle >= MAX_VIDEO_HANDLES || s.cinTable[handle as usize].status == FMV_EOF {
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
    if handle < 0 || handle >= MAX_VIDEO_HANDLES || s.cinTable[handle as usize].status == FMV_EOF {
        return;
    }
    s.cinTable[handle as usize].looping = loop_;
}

/// The `len` bytes of the decoder's frames at `off`, if it holds them
fn frame_bytes(s: &Cinematics, off: usize, len: usize) -> Option<&[u8]> {
    s.roq.frames.get(off..off.checked_add(len)?)
}

/// SCR_DrawCinematic
pub unsafe fn CIN_DrawCinematic(handle: c_int) {
    draw_cinematic(CIN.get(), handle)
}

unsafe fn draw_cinematic(s: &mut Cinematics, handle: c_int) {
    if handle < 0 || handle >= MAX_VIDEO_HANDLES || s.cinTable[handle as usize].status == FMV_EOF {
        return;
    }
    let c = addr_of_mut!(s.cinTable[handle as usize]);

    let Some(buf) = (*c).buf else { return };

    let mut x = (*c).xpos as f32;
    let mut y = (*c).ypos as f32;
    let mut w = (*c).width as f32;
    let mut h = (*c).height as f32;
    SCR_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);

    if (*c).dirty != 0 && ((*c).CIN_WIDTH as c_long != (*c).drawX || (*c).CIN_HEIGHT as c_long != (*c).drawY) {
        let xm: c_int = (*c).CIN_WIDTH / 256;
        let ym: c_int = (*c).CIN_HEIGHT / 256;
        let mut ll: c_int = 8;
        if (*c).CIN_WIDTH == 512 {
            ll = 9;
        }

        // buf3 = (int *)buf: a byte of the frames, 0 outside them
        let at = |o: c_int| s.roq.frames.get(buf.wrapping_add(o as usize)).map_or(0, |&b| b as c_int);
        let buf2 = Hunk_AllocateTempMemory(256 * 256 * 4) as *mut c_int;
        if xm == 2 && ym == 2 {
            let mut bc2 = buf2 as *mut byte;
            for iy in 0..256 {
                let iiy: c_int = iy << 12;
                let mut ix: c_int = 0;
                while ix < 2048 {
                    for ic in ix..(ix + 4) {
                        *bc2 = ((at(iiy + ic) + at(iiy + 4 + ic) + at(iiy + 2048 + ic) + at(iiy + 2048 + 4 + ic)) >> 2)
                            as byte;
                        bc2 = bc2.add(1);
                    }
                    ix += 8;
                }
            }
        } else if xm == 2 && ym == 1 {
            let mut bc2 = buf2 as *mut byte;
            for iy in 0..256 {
                let iiy: c_int = iy << 11;
                let mut ix: c_int = 0;
                while ix < 2048 {
                    for ic in ix..(ix + 4) {
                        *bc2 = ((at(iiy + ic) + at(iiy + 4 + ic)) >> 1) as byte;
                        bc2 = bc2.add(1);
                    }
                    ix += 8;
                }
            }
        } else {
            for iy in 0..256 as c_int {
                for ix in 0..256 as c_int {
                    let k = (iy.wrapping_mul(ym) << ll).wrapping_add(ix.wrapping_mul(xm)) as isize * 4;
                    let mut v = [0u8; 4];
                    for (n, b) in v.iter_mut().enumerate() {
                        *b = at(k as c_int + n as c_int) as u8;
                    }
                    *buf2.add(((iy << 8) + ix) as usize) = c_int::from_ne_bytes(v);
                }
            }
        }
        if let Some(f) = client!().re.DrawStretchRaw {
            f(c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h), 256, 256, buf2 as *const byte, handle, QTRUE as qboolean);
        }
        (*c).dirty = QFALSE as qboolean;
        Hunk_FreeTempMemory(buf2 as *mut c_void);
        return;
    }

    let len = ((*c).drawX as usize).wrapping_mul((*c).drawY as usize).wrapping_mul(4);
    if let (Some(f), Some(pixels)) = (client!().re.DrawStretchRaw, frame_bytes(s, buf, len)) {
        f(
            c_ftoi(x),
            c_ftoi(y),
            c_ftoi(w),
            c_ftoi(h),
            (*c).drawX as c_int,
            (*c).drawY as c_int,
            pixels.as_ptr(),
            handle,
            (*c).dirty,
        );
    }
    (*c).dirty = QFALSE as qboolean;
}

pub unsafe extern "C" fn CL_PlayCinematic_f() {
    let mut bits: c_int = CIN_system;

    com_dprintf!(c!("CL_PlayCinematic_f\n"));
    if client!().cls.state == CA_CINEMATIC {
        SCR_StopCinematic();
    }

    let arg = Cmd_Argv(1);
    let s = Cmd_Argv(2);

    if (!s.is_null() && *s == b'1' as c_char)
        || Q_stricmp(arg, c!("demoend.roq")) == 0
        || Q_stricmp(arg, c!("end.roq")) == 0
    {
        bits |= CIN_hold;
    }
    if !s.is_null() && *s == b'2' as c_char {
        bits |= CIN_loop;
    }

    S_StopAllSounds();

    let handle = CIN_PlayCinematic(arg, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT, bits);
    let s = CIN.get();
    s.CL_handle = handle;
    if s.CL_handle >= 0 {
        loop {
            scr_run_cinematic(s);
            // wait for first frame (load codebook and sound); the C reads
            // s.cinTable[-1] once the video has ended (module doc)
            if !(0..MAX_VIDEO_HANDLES).contains(&s.currentHandle) {
                break;
            }
            let c = cur(s);
            if !((*c).buf.is_none() && (*c).status == FMV_PLAY) {
                break;
            }
        }
    }
}

pub unsafe fn SCR_DrawCinematic() {
    let s = CIN.get();
    if s.CL_handle >= 0 && s.CL_handle < MAX_VIDEO_HANDLES {
        draw_cinematic(s, s.CL_handle);
    }
}

pub unsafe fn SCR_RunCinematic() {
    scr_run_cinematic(CIN.get())
}

unsafe fn scr_run_cinematic(s: &mut Cinematics) {
    if s.CL_handle >= 0 && s.CL_handle < MAX_VIDEO_HANDLES {
        run_cinematic(s, s.CL_handle);
    }
}

pub unsafe fn SCR_StopCinematic() {
    let s = CIN.get();
    if s.CL_handle >= 0 && s.CL_handle < MAX_VIDEO_HANDLES {
        stop_cinematic(s, s.CL_handle);
        S_StopAllSounds();
        s.CL_handle = -1;
    }
}

pub unsafe extern "C" fn CIN_UploadCinematic(handle: c_int) {
    let s = CIN.get();
    if handle >= 0 && handle < MAX_VIDEO_HANDLES {
        let c = addr_of_mut!(s.cinTable[handle as usize]);
        let Some(buf) = (*c).buf else { return };
        if (*c).playonwalls <= 0 && (*c).dirty != 0 {
            if (*c).playonwalls == 0 {
                (*c).playonwalls = -1;
            } else if (*c).playonwalls == -1 {
                (*c).playonwalls = -2;
            } else {
                (*c).dirty = QFALSE as qboolean;
            }
        }
        if let (Some(f), Some(pixels)) = (client!().re.UploadCinematic, frame_bytes(s, buf, 256 * 256 * 4)) {
            f(256, 256, 256, 256, pixels.as_ptr(), handle, (*c).dirty);
        }
        if cl_inGameVideo.get().integer() == 0 && (*c).playonwalls == 1 {
            (*c).playonwalls -= 1;
        }
    }
}

