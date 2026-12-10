//! snd_mem.c: the sound chunk allocator and WAV loading.
//!
//! Ported line for line. Found in the C (bounds the port stops at):
//! - GetWavinfo and its chunk walk read the file's bytes with no check
//!   against the end of the file (a chunk header or "WAVE" tag cut short,
//!   a data chunk longer than the file). The port reads 0 for any byte at
//!   or past the end of the file, and ResampleSfx reads 0 for samples
//!   past it.
//! - GetWavinfo divides by the width (bits / 8): a width of 0 (fewer than
//!   8 bits) is a division by zero, -1 with a length of INT_MIN an
//!   overflow; both crash the C. The port gives 0 samples, and so does the
//!   C oracle (q3ref-client's ub-patch).
//!
//! Not ported: the ADPCM path of S_LoadSound (ResampleSfxRaw, a temporary
//! buffer, S_AdpcmEncodeSound) and the scratch buffer the compressed
//! painters decoded into. S_RegisterSound always clears `compressed`, so
//! every sound is 16-bit.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_void};
use std::mem::size_of;

use crate::shared::*;
use crate::snd_dma::{dma, Sound, S_FreeOldestSound};

const DEF_COMSOUNDMEGS: *const c_char = c!("8");

/*
===============================================================================

memory management

===============================================================================
*/

/// The chunk pool: `com_soundMegs`*1536 chunks, allocated once by
/// SND_setup (the C's malloc'd `buffer`), and the free ones as a stack of
/// indices (the C's `freelist`, chained through the free chunks): the
/// same chunks come out in the same order.
pub struct SndMem {
    pub buffer: Vec<sndBuffer>,
    pub free: Vec<u32>,
    pub inUse: c_int,
    pub totalInUse: c_int,
}

impl SndMem {
    pub const fn new() -> Self {
        SndMem { buffer: Vec::new(), free: Vec::new(), inUse: 0, totalInUse: 0 }
    }
}

pub fn SND_free(m: &mut SndMem, v: *mut sndBuffer) {
    let i = (v as usize - m.buffer.as_ptr() as usize) / size_of::<sndBuffer>();
    m.free.push(i as u32);
    m.inUse = m.inUse.wrapping_add(size_of::<sndBuffer>() as c_int);
}

pub unsafe fn SND_malloc(snd: &mut Sound) -> *mut sndBuffer {
    while snd.mem.free.is_empty() {
        S_FreeOldestSound(snd);
    }
    let m = &mut snd.mem;

    m.inUse = m.inUse.wrapping_sub(size_of::<sndBuffer>() as c_int);
    m.totalInUse = m.totalInUse.wrapping_add(size_of::<sndBuffer>() as c_int);

    let i = m.free.pop().unwrap_or_default() as usize;
    let v = &mut m.buffer[i];
    v.next = null_mut();
    v
}

pub unsafe fn SND_setup(m: &mut SndMem) {
    let cv = Cvar_Get(c!("com_soundMegs"), DEF_COMSOUNDMEGS, (CVAR_LATCH | CVAR_ARCHIVE) as c_int);

    let scs: c_int = (*cv).integer.wrapping_mul(1536);
    let n = scs.max(0) as usize;

    // SAFETY: sndBuffer is integers and a pointer (null)
    m.buffer = (0..n).map(|_| std::mem::zeroed()).collect();
    m.inUse = (scs as usize).wrapping_mul(size_of::<sndBuffer>()) as c_int;
    // the C's chain hands out the last chunk first
    m.free = (0..n as u32).collect();

    com_printf!(c!("Sound memory manager started\n"));
}

/*
===============================================================================

WAV loading

===============================================================================
*/

/// The C's parse statics (data_p, iff_end, last_chunk, iff_data,
/// iff_chunk_len), for one file, with its start for the bound (see the
/// module doc)
pub struct Iff {
    pub start: *mut u8,
    pub end: *mut u8,
    data_p: *mut u8,
    last_chunk: *mut u8,
    iff_data: *mut u8,
    iff_chunk_len: c_int,
}

impl Iff {
    pub fn new(wav: *mut u8, wavlength: c_int) -> Self {
        Iff {
            start: wav,
            end: wav.wrapping_offset(wavlength as isize),
            data_p: null_mut(),
            last_chunk: null_mut(),
            iff_data: wav,
            iff_chunk_len: 0,
        }
    }

    /// A byte of the WAV file, 0 outside it (the C reads on).
    #[inline]
    unsafe fn byte(&self, p: *const u8) -> u8 {
        if p >= self.start as *const u8 && p < self.end as *const u8 {
            *p
        } else {
            0
        }
    }

    unsafe fn GetLittleShort(&mut self) -> i16 {
        let mut val: i16;
        val = self.byte(self.data_p) as i16;
        val = (val as c_int + ((self.byte(self.data_p.wrapping_add(1)) as c_int) << 8)) as i16;
        self.data_p = self.data_p.wrapping_add(2);
        val
    }

    unsafe fn GetLittleLong(&mut self) -> c_int {
        let mut val: c_int;
        let d = self.data_p;
        val = self.byte(d) as c_int;
        val = val.wrapping_add((self.byte(d.wrapping_add(1)) as c_int) << 8);
        val = val.wrapping_add((self.byte(d.wrapping_add(2)) as c_int) << 16);
        val = val.wrapping_add((self.byte(d.wrapping_add(3)) as c_int) << 24);
        self.data_p = d.wrapping_add(4);
        val
    }

    /// strncmp(p, name, 4) on the file's bytes
    unsafe fn tag_is(&self, p: *const u8, name: &[u8; 4]) -> bool {
        for (k, &c) in name.iter().enumerate() {
            let b = self.byte(p.wrapping_add(k));
            if b != c {
                return false;
            }
            if b == 0 {
                return true;
            }
        }
        true
    }

    unsafe fn FindNextChunk(&mut self, name: &[u8; 4]) {
        loop {
            self.data_p = self.last_chunk;

            if self.data_p >= self.end {
                // didn't find the chunk
                self.data_p = null_mut();
                return;
            }

            self.data_p = self.data_p.wrapping_add(4);
            self.iff_chunk_len = self.GetLittleLong();
            if self.iff_chunk_len < 0 {
                self.data_p = null_mut();
                return;
            }
            self.data_p = self.data_p.wrapping_sub(8);
            self.last_chunk =
                self.data_p.wrapping_add(8).wrapping_add(((self.iff_chunk_len.wrapping_add(1)) & !1) as usize);
            if self.tag_is(self.data_p, name) {
                return;
            }
        }
    }

    unsafe fn FindChunk(&mut self, name: &[u8; 4]) {
        self.last_chunk = self.iff_data;
        self.FindNextChunk(name);
    }
}

pub unsafe fn GetWavinfo(_name: *mut c_char, wav: *mut u8, wavlength: c_int) -> wavinfo_t {
    let mut info: wavinfo_t = std::mem::zeroed();

    if wav.is_null() {
        return info;
    }

    let mut f = Iff::new(wav, wavlength);

    // find "RIFF" chunk
    f.FindChunk(b"RIFF");
    if !(!f.data_p.is_null() && f.tag_is(f.data_p.wrapping_add(8), b"WAVE")) {
        com_printf!(c!("Missing RIFF/WAVE chunks\n"));
        return info;
    }

    // get "fmt " chunk
    f.iff_data = f.data_p.wrapping_add(12);
    // DumpChunks ();

    f.FindChunk(b"fmt ");
    if f.data_p.is_null() {
        com_printf!(c!("Missing fmt chunk\n"));
        return info;
    }
    f.data_p = f.data_p.wrapping_add(8);
    info.format = f.GetLittleShort() as c_int;
    info.channels = f.GetLittleShort() as c_int;
    info.rate = f.GetLittleLong();
    f.data_p = f.data_p.wrapping_add(4 + 2);
    info.width = f.GetLittleShort() as c_int / 8;

    if info.format != 1 {
        com_printf!(c!("Microsoft PCM format only\n"));
        return info;
    }

    // find data chunk
    f.FindChunk(b"data");
    if f.data_p.is_null() {
        com_printf!(c!("Missing data chunk\n"));
        return info;
    }

    f.data_p = f.data_p.wrapping_add(4);
    let len = f.GetLittleLong();
    // the C divides by zero (or overflows) here (see the module doc)
    info.samples = if info.width == 0 || (info.width == -1 && len == c_int::MIN) { 0 } else { len / info.width };
    info.dataofs = (f.data_p as isize).wrapping_sub(wav as isize) as c_int;

    info
}

/// A source sample of ResampleSfx: 16-bit little-endian or 8-bit unsigned,
/// 0 past the end of the file (the C reads on).
#[inline]
unsafe fn source_sample(file: &Iff, data: *mut u8, inwidth: c_int, srcsample: c_int) -> c_int {
    if inwidth == 2 {
        let p = data.wrapping_offset(srcsample as isize * 2);
        let lo = file.byte(p) as u16;
        let hi = file.byte(p.wrapping_add(1)) as u16;
        LittleShort((lo | (hi << 8)) as i16) as c_int
    } else {
        ((file.byte(data.wrapping_offset(srcsample as isize)) as c_int) - 128) << 8
    }
}

/// resample / decimate to the current source rate; `data` is in `file`
pub unsafe fn ResampleSfx(snd: &mut Sound, file: &Iff, sfx: *mut sfx_t, inrate: c_int, inwidth: c_int, data: *mut u8) {
    let stepscale: f32 = inrate as f32 / dma.speed as f32; // this is usually 0.5, 1, or 2

    let outcount: c_int = c_ftoi((*sfx).soundLength as f32 / stepscale);
    (*sfx).soundLength = outcount;

    let mut samplefrac: c_int = 0;
    let fracstep: c_int = c_ftoi(stepscale * 256.0);
    let mut chunk: *mut sndBuffer = (*sfx).soundData;

    for i in 0..outcount.max(0) {
        let srcsample = samplefrac >> 8;
        samplefrac = samplefrac.wrapping_add(fracstep);
        let sample = source_sample(file, data, inwidth, srcsample);
        let part = i & (SND_CHUNK_SIZE - 1);
        if part == 0 {
            let newchunk = SND_malloc(snd);
            if chunk.is_null() {
                (*sfx).soundData = newchunk;
            } else {
                (*chunk).next = newchunk;
            }
            chunk = newchunk;
        }

        (*chunk).sndChunk[part as usize] = sample as i16;
    }
}

//=============================================================================

/// The filename may be different than sfx->name in the case of a forced
/// fallback of a player specific sound
pub unsafe fn S_LoadSound(snd: &mut Sound, sfx: *mut sfx_t) -> c_int {
    let mut data: *mut u8 = null_mut();

    // player specific sounds are never directly loaded
    if (*sfx).soundName[0] == b'*' as c_char {
        return QFALSE;
    }

    // load it in
    let size = FS_ReadFile((*sfx).soundName.as_ptr(), addr_of_mut!(data) as *mut *mut c_void);
    if data.is_null() {
        return QFALSE;
    }

    let info = GetWavinfo((*sfx).soundName.as_mut_ptr(), data, size);
    if info.channels != 1 {
        com_printf!(c!("%s is a stereo wav file\n"), (*sfx).soundName.as_ptr());
        FS_FreeFile(data as *mut c_void);
        return QFALSE;
    }

    if info.width == 1 {
        com_dprintf!(c!("^3WARNING: %s is a 8 bit wav file\n"), (*sfx).soundName.as_ptr());
    }

    if info.rate != 22050 {
        com_dprintf!(c!("^3WARNING: %s is not a 22kHz wav file\n"), (*sfx).soundName.as_ptr());
    }

    (*sfx).lastTimeUsed = Com_Milliseconds().wrapping_add(1);

    // 16-bit always (S_RegisterSound clears `compressed`: see the module doc)
    let src = data.wrapping_offset(info.dataofs as isize);
    (*sfx).soundCompressionMethod = 0;
    (*sfx).soundLength = info.samples;
    (*sfx).soundData = null_mut();
    ResampleSfx(snd, &Iff::new(data, size), sfx, info.rate, info.width, src);

    FS_FreeFile(data as *mut c_void);

    QTRUE
}

pub unsafe fn S_DisplayFreeMemory(m: &SndMem) {
    com_printf!(c!("%d bytes free sound buffer memory, %d total used\n"), m.inUse, m.totalInUse);
}
