//! sdl_snd.c: sound output through an SDL3 audio stream.
//!
//! Replaces linux_snd.c (OSS, which mapped the card's DMA buffer). The mixer
//! paints into dma.buffer as a ring; SDL asks for data from its own thread,
//! and we hand over the ring from the play position onwards. The play
//! position is what SNDDMA_GetDMAPos reports, as the DMA pointer was.
//!
//! Found in the C (undefined behaviour, stopped at the bound here): none.
//! (SNDDMA_GetDMAPos, BeginPainting and Submit lock a NULL stream when
//! SNDDMA_Init failed; SDL checks its argument and does nothing, which this
//! keeps.)

use std::ffi::{c_int, c_void};
use std::ptr::{addr_of_mut, null_mut};

use sdl3_sys::everything::*;

use crate::engine::*;

pub static sndbits: CvarCell = CvarCell::new();
pub static sndspeed: CvarCell = CvarCell::new();
pub static sndchannels: CvarCell = CvarCell::new();
pub static sndsamples: CvarCell = CvarCell::new();

// These three and `dma` stay C-style globals: SDL's audio thread reads
// them in SNDDMA_Callback while the main thread mixes, under the stream's
// lock (SNDDMA_GetDMAPos, BeginPainting/Submit), not a Rust borrow.
pub static mut stream: *mut SDL_AudioStream = null_mut();
pub static mut dmapos: c_int = 0; // play position in the ring, in mono samples
pub static mut dmasize: c_int = 0; // ring size in bytes

pub unsafe extern "C" fn Snd_Memset(dest: *mut c_void, val: c_int, count: usize) {
    Com_Memset(dest, val, count);
}

/// SNDDMA_Callback: SDL wants at least additional bytes more; give it them
/// from the ring, wrapping at the end.
pub unsafe extern "C" fn SNDDMA_Callback(
    _userdata: *mut c_void,
    s: *mut SDL_AudioStream,
    mut additional: c_int,
    _total: c_int,
) {
    let bytesPerSample = dma.samplebits / 8;
    let mut pos: c_int;

    // whole sample frames, as SDL asks
    additional -= additional % (bytesPerSample * dma.channels);
    pos = dmapos * bytesPerSample;
    while additional > 0 {
        let mut n = dmasize - pos;

        if n > additional {
            n = additional;
        }
        SDL_PutAudioStreamData(s, dma.buffer.offset(pos as isize) as *const c_void, n);
        additional -= n;
        pos += n;
        if pos >= dmasize {
            pos = 0;
        }
    }
    dmapos = pos / bytesPerSample;
}

pub unsafe extern "C" fn SNDDMA_Init() -> c_int {
    let mut spec: SDL_AudioSpec;
    let mut samples: c_int;

    sndbits.set(CvarRef::from_ptr(Cvar_Get(c"sndbits".as_ptr(), c"16".as_ptr(), CVAR_ARCHIVE as c_int)));
    sndspeed.set(CvarRef::from_ptr(Cvar_Get(c"sndspeed".as_ptr(), c"0".as_ptr(), CVAR_ARCHIVE as c_int)));
    sndchannels.set(CvarRef::from_ptr(Cvar_Get(c"sndchannels".as_ptr(), c"2".as_ptr(), CVAR_ARCHIVE as c_int)));
    sndsamples.set(CvarRef::from_ptr(Cvar_Get(c"sndsamples".as_ptr(), c"0".as_ptr(), CVAR_ARCHIVE as c_int)));

    if !(SDL_WasInit(SDL_INIT_AUDIO).0 != 0) && !SDL_InitSubSystem(SDL_INIT_AUDIO) {
        com_printf!(c"SDL_Init(SDL_INIT_AUDIO) failed: %s\n".as_ptr(), SDL_GetError());
        return qfalse;
    }

    spec = std::mem::zeroed();
    spec.format = if sndbits.get().integer() == 8 { SDL_AUDIO_U8 } else { SDL_AUDIO_S16 };
    // 22050 Hz, as linux_snd.c tried first
    spec.freq = if sndspeed.get().integer() != 0 { sndspeed.get().integer() } else { 22050 };
    spec.channels = if sndchannels.get().integer() == 1 { 1 } else { 2 };

    stream = SDL_OpenAudioDeviceStream(SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK, &spec, Some(SNDDMA_Callback), null_mut());
    if stream.is_null() {
        com_printf!(c"Couldn't open an audio device: %s\n".as_ptr(), SDL_GetError());
        SDL_QuitSubSystem(SDL_INIT_AUDIO);
        return qfalse;
    }

    dma.samplebits = (spec.format.0 & 0xFF) as c_int; // SDL_AUDIO_BITSIZE
    dma.speed = spec.freq;
    dma.channels = spec.channels;
    // The mixer masks ring positions, so the size is a power of two: about
    // half a second, or sndsamples.
    samples = sndsamples.get().integer();
    if samples <= 0 {
        samples = 1;
        while samples < dma.speed * dma.channels / 2 {
            samples <<= 1;
        }
    }
    dma.samples = samples;
    dma.submission_chunk = 1;
    dmasize = dma.samples * dma.samplebits / 8;
    dma.buffer = libc::calloc(1, dmasize as usize) as *mut u8;
    if dma.samplebits == 8 {
        libc::memset(dma.buffer as *mut c_void, 0x80, dmasize as usize);
    }
    dmapos = 0;

    com_printf!(
        c"SDL audio driver %s, device \"%s\": %d Hz, %d bits, %d channels, %d samples\n".as_ptr(),
        SDL_GetCurrentAudioDriver(),
        SDL_GetAudioDeviceName(SDL_GetAudioStreamDevice(stream)),
        dma.speed,
        dma.samplebits,
        dma.channels,
        dma.samples,
    );

    SDL_ResumeAudioStreamDevice(stream);
    qtrue
}

pub unsafe extern "C" fn SNDDMA_GetDMAPos() -> c_int {
    let pos: c_int;

    SDL_LockAudioStream(stream);
    pos = *addr_of_mut!(dmapos);
    SDL_UnlockAudioStream(stream);
    pos
}

pub unsafe extern "C" fn SNDDMA_Shutdown() {
    if !stream.is_null() {
        SDL_DestroyAudioStream(stream);
        stream = null_mut();
    }
    if SDL_WasInit(SDL_INIT_AUDIO).0 != 0 {
        SDL_QuitSubSystem(SDL_INIT_AUDIO);
    }
    libc::free(dma.buffer as *mut c_void);
    dma.buffer = null_mut();
    dmasize = 0;
    dmapos = dmasize;
}

/// SNDDMA_BeginPainting / SNDDMA_Submit bracket the mixer writing the ring;
/// hold the stream lock so the callback doesn't read a half-painted chunk.
pub unsafe extern "C" fn SNDDMA_BeginPainting() {
    SDL_LockAudioStream(stream);
}

pub unsafe extern "C" fn SNDDMA_Submit() {
    SDL_UnlockAudioStream(stream);
}
