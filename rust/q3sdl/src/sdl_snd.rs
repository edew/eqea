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

use crate::audio;
use crate::engine::*;

pub static sndbits: CvarCell = CvarCell::new();
pub static sndspeed: CvarCell = CvarCell::new();
pub static sndchannels: CvarCell = CvarCell::new();
pub static sndsamples: CvarCell = CvarCell::new();

pub fn SNDDMA_Init(dma: &mut dma_t) -> bool {
    sndbits.set(Some(Cvar_Get(c"sndbits", c"16", CVAR_ARCHIVE as c_int)));
    sndspeed.set(Some(Cvar_Get(c"sndspeed", c"0", CVAR_ARCHIVE as c_int)));
    sndchannels.set(Some(Cvar_Get(c"sndchannels", c"2", CVAR_ARCHIVE as c_int)));
    sndsamples.set(Some(Cvar_Get(c"sndsamples", c"0", CVAR_ARCHIVE as c_int)));

    let spec = match audio::init(
        sndbits.get().integer(),
        sndspeed.get().integer(),
        sndchannels.get().integer(),
        sndsamples.get().integer(),
    ) {
        Ok(s) => s,
        Err(e) => {
            com_print(&format!("Couldn't open an audio device: {e}\n"));
            return false;
        }
    };
    dma.samplebits = spec.bits;
    dma.speed = spec.rate;
    dma.channels = spec.channels;
    dma.samples = spec.samples;
    dma.submission_chunk = 1;
    let dmasize = dma.samples * dma.samplebits / 8;
    // silence: 0x80 for unsigned 8-bit samples
    let silence = if dma.samplebits == 8 { 0x80 } else { 0 };
    dma.buffer = vec![silence; dmasize as usize];

    com_print(&format!(
        "{}: {} Hz, {} bits, {} channels, {} samples\n",
        audio::describe(),
        dma.speed,
        dma.samplebits,
        dma.channels,
        dma.samples
    ));
    true
}

pub fn SNDDMA_GetDMAPos() -> c_int {
    audio::play_pos()
}

pub fn SNDDMA_Shutdown(dma: &mut dma_t) {
    audio::shutdown();
    dma.buffer = Vec::new();
}

/// SNDDMA_BeginPainting / SNDDMA_Submit bracket the mixer writing the ring;
/// the card plays its own copy, which Submit replaces whole.
pub fn SNDDMA_BeginPainting() {}

pub fn SNDDMA_Submit(dma: &dma_t) {
    if !dma.buffer.is_empty() {
        audio::submit(&dma.buffer);
    }
}
