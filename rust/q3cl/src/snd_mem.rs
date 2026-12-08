//! snd_mem.c: the sound chunk allocator and WAV loading.
//!
//! Ported line for line. Found in the C (bounds the port stops at):
//! - GetWavinfo and its chunk walk read the file's bytes with no check
//!   against the end of the file (a chunk header or "WAVE" tag cut short,
//!   a data chunk longer than the file). The port reads 0 for any byte at
//!   or past the end of the file, and ResampleSfx/ResampleSfxRaw read 0
//!   for samples past it.
//! - GetWavinfo divides by the width (bits / 8): a width of 0 (fewer than
//!   8 bits) is a division by zero, -1 with a length of INT_MIN an
//!   overflow; both crash the C. The port gives 0 samples.
//! - S_LoadSound allocates info.samples*2 shorts for ResampleSfxRaw, which
//!   writes samples/stepscale of them: a compressed sound at less than half
//!   the mixing rate overruns the buffer. (S_RegisterSound always clears
//!   `compressed`, so the C never takes that path.) The port stops at the
//!   buffer's end: the sound's length is cut to what fits.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_void};
use std::mem::size_of;

use crate::shared::*;
use crate::snd_adpcm::S_AdpcmEncodeSound;
use crate::snd_dma::{dma, S_FreeOldestSound};

const DEF_COMSOUNDMEGS: *const c_char = c!("8");

/*
===============================================================================

memory management

===============================================================================
*/

pub static mut buffer: *mut sndBuffer = null_mut();
pub static mut freelist: *mut sndBuffer = null_mut();
pub static mut inUse: c_int = 0;
pub static mut totalInUse: c_int = 0;

#[no_mangle]
pub static mut sfxScratchBuffer: *mut i16 = null_mut();
#[no_mangle]
pub static mut sfxScratchPointer: *mut sfx_t = null_mut();
#[no_mangle]
pub static mut sfxScratchIndex: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn SND_free(v: *mut sndBuffer) {
    *(v as *mut *mut sndBuffer) = freelist;
    freelist = v;
    inUse = inUse.wrapping_add(size_of::<sndBuffer>() as c_int);
}

#[no_mangle]
pub unsafe extern "C" fn SND_malloc() -> *mut sndBuffer {
    while freelist.is_null() {
        S_FreeOldestSound();
    }

    inUse = inUse.wrapping_sub(size_of::<sndBuffer>() as c_int);
    totalInUse = totalInUse.wrapping_add(size_of::<sndBuffer>() as c_int);

    let v = freelist;
    freelist = *(freelist as *mut *mut sndBuffer);
    (*v).next = null_mut();
    v
}

#[no_mangle]
pub unsafe extern "C" fn SND_setup() {
    let cv = Cvar_Get(c!("com_soundMegs"), DEF_COMSOUNDMEGS, (CVAR_LATCH | CVAR_ARCHIVE) as c_int);

    let scs: c_int = (*cv).integer.wrapping_mul(1536);

    buffer = malloc((scs as isize as usize).wrapping_mul(size_of::<sndBuffer>())) as *mut sndBuffer;
    // allocate the stack based hunk allocator
    sfxScratchBuffer = malloc(SND_CHUNK_SIZE as usize * size_of::<i16>() * 4) as *mut i16; //Hunk_Alloc(SND_CHUNK_SIZE * sizeof(short) * 4);
    sfxScratchPointer = null_mut();

    inUse = (scs as usize).wrapping_mul(size_of::<sndBuffer>()) as c_int;
    let p = buffer;
    let mut q = p.offset(scs as isize);
    loop {
        q = q.offset(-1);
        if q <= p {
            break;
        }
        *(q as *mut *mut sndBuffer) = q.offset(-1);
    }

    *(q as *mut *mut sndBuffer) = null_mut();
    freelist = p.offset(scs as isize - 1);

    Com_Printf(c!("Sound memory manager started\n"));
}

/*
===============================================================================

WAV loading

===============================================================================
*/

pub static mut data_p: *mut u8 = null_mut();
pub static mut iff_end: *mut u8 = null_mut();
pub static mut last_chunk: *mut u8 = null_mut();
pub static mut iff_data: *mut u8 = null_mut();
pub static mut iff_chunk_len: c_int = 0;
/// the start of the file being parsed, for the bound (see the module doc)
pub static mut iff_start: *mut u8 = null_mut();

/// A byte of the WAV file, 0 outside it (the C reads on).
#[inline]
unsafe fn wav_byte(p: *const u8) -> u8 {
    if p >= iff_start as *const u8 && p < iff_end as *const u8 {
        *p
    } else {
        0
    }
}

unsafe fn GetLittleShort() -> i16 {
    let mut val: i16;
    val = wav_byte(data_p) as i16;
    val = (val as c_int + ((wav_byte(data_p.wrapping_add(1)) as c_int) << 8)) as i16;
    data_p = data_p.wrapping_add(2);
    val
}

unsafe fn GetLittleLong() -> c_int {
    let mut val: c_int;
    val = wav_byte(data_p) as c_int;
    val = val.wrapping_add((wav_byte(data_p.wrapping_add(1)) as c_int) << 8);
    val = val.wrapping_add((wav_byte(data_p.wrapping_add(2)) as c_int) << 16);
    val = val.wrapping_add((wav_byte(data_p.wrapping_add(3)) as c_int) << 24);
    data_p = data_p.wrapping_add(4);
    val
}

/// strncmp(p, name, 4) on the file's bytes
unsafe fn wav_tag_is(p: *const u8, name: &[u8; 4]) -> bool {
    for (k, &c) in name.iter().enumerate() {
        let b = wav_byte(p.wrapping_add(k));
        if b != c {
            return false;
        }
        if b == 0 {
            return true;
        }
    }
    true
}

unsafe fn FindNextChunk(name: &[u8; 4]) {
    loop {
        data_p = last_chunk;

        if data_p >= iff_end {
            // didn't find the chunk
            data_p = null_mut();
            return;
        }

        data_p = data_p.wrapping_add(4);
        iff_chunk_len = GetLittleLong();
        if iff_chunk_len < 0 {
            data_p = null_mut();
            return;
        }
        data_p = data_p.wrapping_sub(8);
        last_chunk = data_p.wrapping_add(8).wrapping_add(((iff_chunk_len.wrapping_add(1)) & !1) as usize);
        if wav_tag_is(data_p, name) {
            return;
        }
    }
}

unsafe fn FindChunk(name: &[u8; 4]) {
    last_chunk = iff_data;
    FindNextChunk(name);
}

pub unsafe fn GetWavinfo(_name: *mut c_char, wav: *mut u8, wavlength: c_int) -> wavinfo_t {
    let mut info: wavinfo_t = std::mem::zeroed();

    Com_Memset(addr_of_mut!(info) as *mut c_void, 0, size_of::<wavinfo_t>());

    if wav.is_null() {
        return info;
    }

    iff_start = wav;
    iff_data = wav;
    iff_end = wav.wrapping_offset(wavlength as isize);

    // find "RIFF" chunk
    FindChunk(b"RIFF");
    if !(!data_p.is_null() && wav_tag_is(data_p.wrapping_add(8), b"WAVE")) {
        Com_Printf(c!("Missing RIFF/WAVE chunks\n"));
        return info;
    }

    // get "fmt " chunk
    iff_data = data_p.wrapping_add(12);
    // DumpChunks ();

    FindChunk(b"fmt ");
    if data_p.is_null() {
        Com_Printf(c!("Missing fmt chunk\n"));
        return info;
    }
    data_p = data_p.wrapping_add(8);
    info.format = GetLittleShort() as c_int;
    info.channels = GetLittleShort() as c_int;
    info.rate = GetLittleLong();
    data_p = data_p.wrapping_add(4 + 2);
    info.width = GetLittleShort() as c_int / 8;

    if info.format != 1 {
        Com_Printf(c!("Microsoft PCM format only\n"));
        return info;
    }

    // find data chunk
    FindChunk(b"data");
    if data_p.is_null() {
        Com_Printf(c!("Missing data chunk\n"));
        return info;
    }

    data_p = data_p.wrapping_add(4);
    let len = GetLittleLong();
    // the C divides by zero (or overflows) here (see the module doc)
    info.samples = if info.width == 0 || (info.width == -1 && len == c_int::MIN) { 0 } else { len / info.width };
    info.dataofs = (data_p as isize).wrapping_sub(wav as isize) as c_int;

    info
}

/// A source sample of ResampleSfx: 16-bit little-endian or 8-bit unsigned,
/// 0 past the end of the file (the C reads on).
#[inline]
unsafe fn source_sample(data: *mut u8, inwidth: c_int, srcsample: c_int) -> c_int {
    if inwidth == 2 {
        let p = data.wrapping_offset(srcsample as isize * 2);
        let lo = wav_byte(p) as u16;
        let hi = wav_byte(p.wrapping_add(1)) as u16;
        LittleShort((lo | (hi << 8)) as i16) as c_int
    } else {
        ((wav_byte(data.wrapping_offset(srcsample as isize)) as c_int) - 128) << 8
    }
}

/// resample / decimate to the current source rate
pub unsafe fn ResampleSfx(sfx: *mut sfx_t, inrate: c_int, inwidth: c_int, data: *mut u8, _compressed: c_int) {
    let stepscale: f32 = inrate as f32 / dma.speed as f32; // this is usually 0.5, 1, or 2

    let outcount: c_int = c_ftoi((*sfx).soundLength as f32 / stepscale);
    (*sfx).soundLength = outcount;

    let mut samplefrac: c_int = 0;
    let fracstep: c_int = c_ftoi(stepscale * 256.0);
    let mut chunk: *mut sndBuffer = (*sfx).soundData;

    for i in 0..outcount.max(0) {
        let srcsample = samplefrac >> 8;
        samplefrac = samplefrac.wrapping_add(fracstep);
        let sample = source_sample(data, inwidth, srcsample);
        let part = i & (SND_CHUNK_SIZE - 1);
        if part == 0 {
            let newchunk = SND_malloc();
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

/// resample / decimate to the current source rate, into `sfx` (`cap`
/// shorts: see the module doc)
pub unsafe fn ResampleSfxRaw(
    sfx: *mut i16,
    inrate: c_int,
    inwidth: c_int,
    samples: c_int,
    data: *mut u8,
    cap: c_int,
) -> c_int {
    let stepscale: f32 = inrate as f32 / dma.speed as f32; // this is usually 0.5, 1, or 2

    // the C writes on past the buffer (see the module doc)
    let outcount: c_int = c_ftoi(samples as f32 / stepscale).min(cap);

    let mut samplefrac: c_int = 0;
    let fracstep: c_int = c_ftoi(stepscale * 256.0);

    for i in 0..outcount.max(0) {
        let srcsample = samplefrac >> 8;
        samplefrac = samplefrac.wrapping_add(fracstep);
        *sfx.offset(i as isize) = source_sample(data, inwidth, srcsample) as i16;
    }
    outcount
}

//=============================================================================

/// The filename may be different than sfx->name in the case of a forced
/// fallback of a player specific sound
#[no_mangle]
pub unsafe extern "C" fn S_LoadSound(sfx: *mut sfx_t) -> c_int {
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
        Com_Printf(c!("%s is a stereo wav file\n"), (*sfx).soundName.as_ptr());
        FS_FreeFile(data as *mut c_void);
        return QFALSE;
    }

    if info.width == 1 {
        Com_DPrintf(c!("^3WARNING: %s is a 8 bit wav file\n"), (*sfx).soundName.as_ptr());
    }

    if info.rate != 22050 {
        Com_DPrintf(c!("^3WARNING: %s is not a 22kHz wav file\n"), (*sfx).soundName.as_ptr());
    }

    let cap = (info.samples as usize).wrapping_mul(size_of::<i16>() * 2) as c_int;
    let samples = Hunk_AllocateTempMemory(cap) as *mut i16;

    (*sfx).lastTimeUsed = Com_Milliseconds().wrapping_add(1);

    // each of these compression schemes works just fine
    // but the 16bit quality is much nicer and with a local
    // install assured we can rely upon the sound memory
    // manager to do the right thing for us and page
    // sound in as needed

    let src = data.wrapping_offset(info.dataofs as isize);
    if (*sfx).soundCompressed == qtrue {
        (*sfx).soundCompressionMethod = 1;
        (*sfx).soundData = null_mut();
        (*sfx).soundLength = ResampleSfxRaw(samples, info.rate, info.width, info.samples, src, cap / 2);
        S_AdpcmEncodeSound(sfx, samples);
    } else {
        (*sfx).soundCompressionMethod = 0;
        (*sfx).soundLength = info.samples;
        (*sfx).soundData = null_mut();
        ResampleSfx(sfx, info.rate, info.width, src, QFALSE);
    }

    Hunk_FreeTempMemory(samples as *mut c_void);
    FS_FreeFile(data as *mut c_void);

    QTRUE
}

#[no_mangle]
pub unsafe extern "C" fn S_DisplayFreeMemory() {
    Com_Printf(c!("%d bytes free sound buffer memory, %d total used\n"), inUse, totalInUse);
}
