//! sdl_snd.c: sound output through cpal (audio.rs has the device).
//!
//! Replaces linux_snd.c (OSS, which mapped the card's DMA buffer). The mixer
//! paints into dma.buffer as a ring; the card plays a copy of it, which
//! SNDDMA_Submit refreshes after each painting, from the play position
//! onwards. The play position is what SNDDMA_GetDMAPos reports, as the DMA
//! pointer was.
//!
//! Found in the C (undefined behaviour, stopped at the bound here): none.
//! (SNDDMA_GetDMAPos, BeginPainting and Submit with no device do nothing.)

use std::ffi::c_int;
use std::ptr::null_mut;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicI32, AtomicPtr};

use crate::audio;
use crate::engine::*;

pub static sndbits: CvarCell = CvarCell::new();
pub static sndspeed: CvarCell = CvarCell::new();
pub static sndchannels: CvarCell = CvarCell::new();
pub static sndsamples: CvarCell = CvarCell::new();

/// The mixer's ring as SNDDMA_Init made it (the client's `dma` has the
/// same): the bytes, and their number
static RING: AtomicPtr<u8> = AtomicPtr::new(null_mut());
static RING_SIZE: AtomicI32 = AtomicI32::new(0);

pub unsafe fn SNDDMA_Init(dma: &mut dma_t) -> c_int {
    sndbits.set(CvarRef::from_ptr(Cvar_Get(c"sndbits".as_ptr(), c"16".as_ptr(), CVAR_ARCHIVE as c_int)));
    sndspeed.set(CvarRef::from_ptr(Cvar_Get(c"sndspeed".as_ptr(), c"0".as_ptr(), CVAR_ARCHIVE as c_int)));
    sndchannels.set(CvarRef::from_ptr(Cvar_Get(c"sndchannels".as_ptr(), c"2".as_ptr(), CVAR_ARCHIVE as c_int)));
    sndsamples.set(CvarRef::from_ptr(Cvar_Get(c"sndsamples".as_ptr(), c"0".as_ptr(), CVAR_ARCHIVE as c_int)));

    let spec = match audio::init(
        sndbits.get().integer(),
        sndspeed.get().integer(),
        sndchannels.get().integer(),
        sndsamples.get().integer(),
    ) {
        Ok(s) => s,
        Err(e) => {
            let e = std::ffi::CString::new(e).unwrap_or_default();
            com_printf!(c"Couldn't open an audio device: %s\n".as_ptr(), e.as_ptr());
            return qfalse;
        }
    };
    dma.samplebits = spec.bits;
    dma.speed = spec.rate;
    dma.channels = spec.channels;
    dma.samples = spec.samples;
    dma.submission_chunk = 1;
    let dmasize = dma.samples * dma.samplebits / 8;
    // silence: 0x80 for unsigned 8-bit samples (freed by SNDDMA_Shutdown)
    let silence = if dma.samplebits == 8 { 0x80 } else { 0 };
    dma.buffer = Box::into_raw(vec![silence; dmasize as usize].into_boxed_slice()) as *mut u8;
    RING.store(dma.buffer, Relaxed);
    RING_SIZE.store(dmasize, Relaxed);

    let d = std::ffi::CString::new(audio::describe()).unwrap_or_default();
    com_printf!(
        c"%s: %d Hz, %d bits, %d channels, %d samples\n".as_ptr(),
        d.as_ptr(),
        dma.speed,
        dma.samplebits,
        dma.channels,
        dma.samples,
    );
    qtrue
}

pub unsafe fn SNDDMA_GetDMAPos() -> c_int {
    audio::play_pos()
}

pub unsafe fn SNDDMA_Shutdown(dma: &mut dma_t) {
    audio::shutdown();
    RING.store(null_mut(), Relaxed);
    if !dma.buffer.is_null() {
        // SAFETY: SNDDMA_Init's box, RING_SIZE bytes
        let size = RING_SIZE.load(Relaxed) as usize;
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(dma.buffer, size)));
    }
    dma.buffer = null_mut();
    RING_SIZE.store(0, Relaxed);
}

/// SNDDMA_BeginPainting / SNDDMA_Submit bracket the mixer writing the ring;
/// the card plays its own copy, which Submit replaces whole.
pub unsafe fn SNDDMA_BeginPainting() {}

pub unsafe fn SNDDMA_Submit() {
    let ring = RING.load(Relaxed);
    let size = RING_SIZE.load(Relaxed) as usize;
    if !ring.is_null() && size != 0 {
        // SAFETY: SNDDMA_Init's box, RING_SIZE bytes, until SNDDMA_Shutdown
        audio::submit(std::slice::from_raw_parts(ring, size));
    }
}
