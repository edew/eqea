//! snd_mem.c: the sound chunk allocator and WAV loading.
//!
//! Ported line for line, but for the WAV parser, which reads the file as a
//! slice instead of walking a pointer through it. Found in the C (bounds
//! the port stops at):
//! - GetWavinfo and its chunk walk read the file's bytes with no check
//!   against the end of the file (a chunk header or "WAVE" tag cut short,
//!   a data chunk longer than the file). The port reads 0 for any byte at
//!   or past the end of the file, and ResampleSfx reads 0 for samples
//!   past it.
//! - GetWavinfo divides by the width (bits / 8): a width of 0 (fewer than
//!   8 bits) is a division by zero, -1 with a length of INT_MIN an
//!   overflow; both crash the C. The port gives 0 samples.
//!
//! Not ported: the ADPCM path of S_LoadSound (ResampleSfxRaw, a temporary
//! buffer, S_AdpcmEncodeSound) and the scratch buffer the compressed
//! painters decoded into. S_RegisterSound always clears `compressed`, so
//! every sound is 16-bit.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::mem::size_of;

use crate::shared::*;
use crate::snd_dma::{dma, S_FreeOldestSound, Sound};
use q3shared::index::Idx;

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

pub fn SND_free(m: &mut SndMem, i: usize) {
    m.free.push(i as u32);
    m.inUse = m.inUse.wrapping_add(size_of::<sndBuffer>() as c_int);
}

/// A free chunk's index
pub unsafe fn SND_malloc(snd: &mut Sound) -> usize {
    while snd.mem.free.is_empty() {
        S_FreeOldestSound(snd);
    }
    let m = &mut snd.mem;

    m.inUse = m.inUse.wrapping_sub(size_of::<sndBuffer>() as c_int);
    m.totalInUse = m.totalInUse.wrapping_add(size_of::<sndBuffer>() as c_int);

    let i = m.free.pop().unwrap_or_default() as usize;
    m.buffer[i].next = Idx::NONE;
    i
}

pub unsafe fn SND_setup(m: &mut SndMem) -> ComResult<()> {
    let cv = Cvar_Get(c!("com_soundMegs"), DEF_COMSOUNDMEGS, (CVAR_LATCH | CVAR_ARCHIVE) as c_int)?;

    let scs: c_int = (*cv).integer.wrapping_mul(1536);
    let n = scs.max(0) as usize;

    // SAFETY: sndBuffer is integers and an index (none)
    m.buffer = (0..n).map(|_| std::mem::zeroed()).collect();
    m.inUse = (scs as usize).wrapping_mul(size_of::<sndBuffer>()) as c_int;
    // the C's chain hands out the last chunk first
    m.free = (0..n as u32).collect();

    com_printf!(c!("Sound memory manager started\n"));
    Ok(())
}

/*
===============================================================================

WAV loading

===============================================================================
*/

/// A byte of the file, 0 past its end (the C reads on: see the module doc)
fn byte(file: &[u8], at: usize) -> u8 {
    file.get(at).copied().unwrap_or(0)
}

fn little_short(file: &[u8], at: usize) -> i16 {
    i16::from_le_bytes([byte(file, at), byte(file, at.wrapping_add(1))])
}

fn little_long(file: &[u8], at: usize) -> c_int {
    let b = |k| byte(file, at.wrapping_add(k));
    c_int::from_le_bytes([b(0), b(1), b(2), b(3)])
}

/// The C's strncmp(p, name, 4) on the file's bytes (no name holds a 0)
fn tag_is(file: &[u8], at: usize, name: &[u8; 4]) -> bool {
    (0..4).all(|k| byte(file, at.wrapping_add(k)) == name[k])
}

/// The C's FindChunk: walks the chunks from `at` to the first named `name`
/// and gives the offset of its header. A negative length ends the walk.
fn find_chunk(file: &[u8], mut at: usize, name: &[u8; 4]) -> Option<usize> {
    while at < file.len() {
        let len = little_long(file, at.wrapping_add(4));
        if len < 0 {
            return None;
        }
        if tag_is(file, at, name) {
            return Some(at);
        }
        at = at.saturating_add(8).saturating_add((len as usize + 1) & !1);
    }
    None
}

/// The C's GetWavinfo: the format of a PCM WAV file and where its samples
/// start. A file it cannot read gives what was read before the failure,
/// and the C's message for it.
pub fn GetWavinfo(file: &[u8]) -> (wavinfo_t, Option<&'static CStr>) {
    let mut info = wavinfo_t::default();

    // find "RIFF" chunk
    let riff = match find_chunk(file, 0, b"RIFF") {
        Some(riff) if tag_is(file, riff + 8, b"WAVE") => riff,
        _ => {
            return (info, Some(c"Missing RIFF/WAVE chunks\n"));
        }
    };
    let iff_data = riff + 12;

    // get "fmt " chunk
    let Some(fmt) = find_chunk(file, iff_data, b"fmt ") else {
        return (info, Some(c"Missing fmt chunk\n"));
    };
    let fmt = fmt + 8;
    info.format = little_short(file, fmt) as c_int;
    info.channels = little_short(file, fmt + 2) as c_int;
    info.rate = little_long(file, fmt + 4);
    info.width = little_short(file, fmt + 14) as c_int / 8;

    if info.format != 1 {
        return (info, Some(c"Microsoft PCM format only\n"));
    }

    // find data chunk
    let Some(data) = find_chunk(file, iff_data, b"data") else {
        return (info, Some(c"Missing data chunk\n"));
    };
    let len = little_long(file, data + 4);
    // the C divides by zero (or overflows) here (see the module doc)
    info.samples = if info.width == 0 || (info.width == -1 && len == c_int::MIN) { 0 } else { len / info.width };
    info.dataofs = (data + 8) as c_int;

    (info, None)
}

/// A source sample of ResampleSfx: 16-bit little-endian or 8-bit unsigned,
/// 0 past the end of the file (the C reads on).
fn source_sample(data: &[u8], inwidth: c_int, srcsample: c_int) -> c_int {
    // a negative srcsample (samplefrac wrapped) lands past the end too
    let at = srcsample as usize;
    if inwidth == 2 {
        little_short(data, at.wrapping_mul(2)) as c_int
    } else {
        ((byte(data, at) as c_int) - 128) << 8
    }
}

/// resample / decimate to the current source rate; `data` is the file from
/// the first sample on
pub unsafe fn ResampleSfx(snd: &mut Sound, sfx: usize, inrate: c_int, inwidth: c_int, data: &[u8]) -> ComResult<()> {
    let stepscale: f32 = inrate as f32 / dma.speed as f32; // this is usually 0.5, 1, or 2

    let outcount: c_int = c_ftoi(snd.s_knownSfx[sfx].soundLength as f32 / stepscale);
    snd.s_knownSfx[sfx].soundLength = outcount;

    let mut samplefrac: c_int = 0;
    let fracstep: c_int = c_ftoi(stepscale * 256.0);
    let mut chunk = snd.s_knownSfx[sfx].soundData;

    for i in 0..outcount.max(0) {
        let srcsample = samplefrac >> 8;
        samplefrac = samplefrac.wrapping_add(fracstep);
        let sample = source_sample(data, inwidth, srcsample);
        let part = i & (SND_CHUNK_SIZE - 1);
        if part == 0 {
            let newchunk = SND_malloc(snd);
            match chunk.get() {
                None => snd.s_knownSfx[sfx].soundData = Idx::some(newchunk),
                Some(c) => snd.mem.buffer[c].next = Idx::some(newchunk),
            }
            chunk = Idx::some(newchunk);
        }

        if let Some(c) = chunk.get() {
            snd.mem.buffer[c].sndChunk[part as usize] = sample as i16;
        }
    }
    Ok(())
}

//=============================================================================

/// The filename may be different than sfx->name in the case of a forced
/// fallback of a player specific sound
pub unsafe fn S_LoadSound(snd: &mut Sound, sfx: usize) -> ComResult<c_int> {
    let mut data: *mut u8 = null_mut();

    // player specific sounds are never directly loaded
    if snd.s_knownSfx[sfx].soundName[0] == b'*' as c_char {
        return Ok(QFALSE);
    }

    // load it in
    let size = FS_ReadFile(snd.s_knownSfx[sfx].soundName.as_ptr(), addr_of_mut!(data) as *mut *mut c_void)?;
    if data.is_null() {
        return Ok(QFALSE);
    }
    // SAFETY: FS_ReadFile gave `size` bytes at `data`, freed below
    let file = std::slice::from_raw_parts(data, size.max(0) as usize);

    let (info, error) = GetWavinfo(file);
    if let Some(error) = error {
        com_printf!(c!("%s"), error.as_ptr());
    }
    if info.channels != 1 {
        com_printf!(c!("%s is a stereo wav file\n"), snd.s_knownSfx[sfx].soundName.as_ptr());
        FS_FreeFile(data as *mut c_void)?;
        return Ok(QFALSE);
    }

    if info.width == 1 {
        com_dprintf!(c!("^3WARNING: %s is a 8 bit wav file\n"), snd.s_knownSfx[sfx].soundName.as_ptr());
    }

    if info.rate != 22050 {
        com_dprintf!(c!("^3WARNING: %s is not a 22kHz wav file\n"), snd.s_knownSfx[sfx].soundName.as_ptr());
    }

    snd.s_knownSfx[sfx].lastTimeUsed = Com_Milliseconds().wrapping_add(1);

    // 16-bit always (S_RegisterSound clears `compressed`: see the module doc)
    let src = file.get(info.dataofs as usize..).unwrap_or_default();
    snd.s_knownSfx[sfx].soundCompressionMethod = 0;
    snd.s_knownSfx[sfx].soundLength = info.samples;
    snd.s_knownSfx[sfx].soundData = Idx::NONE;
    ResampleSfx(snd, sfx, info.rate, info.width, src)?;

    FS_FreeFile(data as *mut c_void)?;

    Ok(QTRUE)
}

pub unsafe fn S_DisplayFreeMemory(m: &SndMem) {
    com_printf!(c!("%d bytes free sound buffer memory, %d total used\n"), m.inUse, m.totalInUse);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wavinfo_of_a_mono_16_bit_file() {
        let mut wav = Vec::new();
        wav.extend(b"RIFF\x2c\0\0\0WAVE");
        // a chunk to skip, of odd length (padded to even)
        wav.extend(b"LIST\x03\0\0\0abc\0");
        wav.extend(b"fmt \x10\0\0\0\x01\0\x01\0\x22\x56\0\0\x44\xac\0\0\x02\0\x10\0");
        wav.extend(b"data\x04\0\0\0\x01\x02\x03\x04");
        let (info, error) = GetWavinfo(&wav);
        assert!(error.is_none());
        assert_eq!((info.format, info.channels, info.rate, info.width), (1, 1, 22050, 2));
        assert_eq!((info.samples, info.dataofs), (2, wav.len() as c_int - 4));
        assert_eq!(source_sample(&wav[info.dataofs as usize..], 2, 1), 0x0403);
        assert_eq!(source_sample(&wav[info.dataofs as usize..], 2, 2), 0);

        assert_eq!(GetWavinfo(&wav[..20]).1, Some(c"Missing fmt chunk\n"));
        assert_eq!(GetWavinfo(b"RIFF").1, Some(c"Missing RIFF/WAVE chunks\n"));
    }
}
