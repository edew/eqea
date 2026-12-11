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
use std::ptr::null_mut;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicI32, AtomicPtr};

use sdl3_sys::everything::*;

use crate::engine::*;

pub static sndbits: CvarCell = CvarCell::new();
pub static sndspeed: CvarCell = CvarCell::new();
pub static sndchannels: CvarCell = CvarCell::new();
pub static sndsamples: CvarCell = CvarCell::new();

/// What SNDDMA_Callback reads on SDL's audio thread: the ring as
/// SNDDMA_Init set it up (the client's `dma` has the same), and the play
/// position. Atomics, because two threads touch them; relaxed, because
/// SDL orders the accesses: SNDDMA_Init sets the ring before it starts the
/// stream and SNDDMA_Shutdown clears it after destroying the stream, and
/// the callback runs with the stream locked, as SNDDMA_GetDMAPos reads the
/// position and the mixer (BeginPainting to Submit) writes the ring.
struct Ring {
    buffer: AtomicPtr<u8>,
    /// in bytes
    size: AtomicI32,
    bytes_per_sample: AtomicI32,
    channels: AtomicI32,
    /// the play position, in mono samples
    pos: AtomicI32,
}

static RING: Ring = Ring {
    buffer: AtomicPtr::new(null_mut()),
    size: AtomicI32::new(0),
    bytes_per_sample: AtomicI32::new(0),
    channels: AtomicI32::new(0),
    pos: AtomicI32::new(0),
};

/// The stream (main thread only: the callback is handed it)
static STREAM: AtomicPtr<SDL_AudioStream> = AtomicPtr::new(null_mut());

fn stream() -> *mut SDL_AudioStream {
    STREAM.load(Relaxed)
}

/// SNDDMA_Callback: SDL wants at least additional bytes more; give it them
/// from the ring, wrapping at the end.
pub unsafe extern "C" fn SNDDMA_Callback(
    _userdata: *mut c_void,
    s: *mut SDL_AudioStream,
    mut additional: c_int,
    _total: c_int,
) {
    let bytesPerSample = RING.bytes_per_sample.load(Relaxed);
    let buffer = RING.buffer.load(Relaxed);
    let dmasize = RING.size.load(Relaxed);
    let mut pos: c_int;

    // whole sample frames, as SDL asks
    additional -= additional % (bytesPerSample * RING.channels.load(Relaxed));
    pos = RING.pos.load(Relaxed) * bytesPerSample;
    while additional > 0 {
        let mut n = dmasize - pos;

        if n > additional {
            n = additional;
        }
        SDL_PutAudioStreamData(s, buffer.offset(pos as isize) as *const c_void, n);
        additional -= n;
        pos += n;
        if pos >= dmasize {
            pos = 0;
        }
    }
    RING.pos.store(pos / bytesPerSample, Relaxed);
}

pub unsafe extern "C-unwind" fn SNDDMA_Init(dma: &mut dma_t) -> c_int {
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

    let stream = SDL_OpenAudioDeviceStream(SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK, &spec, Some(SNDDMA_Callback), null_mut());
    STREAM.store(stream, Relaxed);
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
    let dmasize = dma.samples * dma.samplebits / 8;
    // silence: 0x80 for unsigned 8-bit samples (freed by SNDDMA_Shutdown)
    let silence = if dma.samplebits == 8 { 0x80 } else { 0 };
    dma.buffer = Box::into_raw(vec![silence; dmasize as usize].into_boxed_slice()) as *mut u8;
    RING.buffer.store(dma.buffer, Relaxed);
    RING.size.store(dmasize, Relaxed);
    RING.bytes_per_sample.store(dma.samplebits / 8, Relaxed);
    RING.channels.store(dma.channels, Relaxed);
    RING.pos.store(0, Relaxed);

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

pub unsafe extern "C-unwind" fn SNDDMA_GetDMAPos() -> c_int {
    let pos: c_int;

    SDL_LockAudioStream(stream());
    pos = RING.pos.load(Relaxed);
    SDL_UnlockAudioStream(stream());
    pos
}

pub unsafe extern "C-unwind" fn SNDDMA_Shutdown(dma: &mut dma_t) {
    let stream = STREAM.swap(null_mut(), Relaxed);
    if !stream.is_null() {
        SDL_DestroyAudioStream(stream);
    }
    if SDL_WasInit(SDL_INIT_AUDIO).0 != 0 {
        SDL_QuitSubSystem(SDL_INIT_AUDIO);
    }
    if !dma.buffer.is_null() {
        // SAFETY: SNDDMA_Init's box, RING.size bytes
        let size = RING.size.load(Relaxed) as usize;
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(dma.buffer, size)));
    }
    dma.buffer = null_mut();
    RING.buffer.store(null_mut(), Relaxed);
    RING.size.store(0, Relaxed);
    RING.pos.store(0, Relaxed);
}

/// SNDDMA_BeginPainting / SNDDMA_Submit bracket the mixer writing the ring;
/// hold the stream lock so the callback doesn't read a half-painted chunk.
pub unsafe extern "C-unwind" fn SNDDMA_BeginPainting() {
    SDL_LockAudioStream(stream());
}

pub unsafe extern "C-unwind" fn SNDDMA_Submit() {
    SDL_UnlockAudioStream(stream());
}
