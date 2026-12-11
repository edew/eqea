//! Sound output through cpal, with no `unsafe`.
//!
//! The mixer paints into a ring (the client's `dma.buffer`) and the sound
//! card plays it from the play position onwards, as the DMA pointer did in
//! linux_snd.c. The ring the card reads is this module's own, behind a
//! mutex, because cpal calls back on its own thread; the glue copies the
//! mixer's ring into it when a frame's painting is done ([`submit`]).
//! [`play_pos`] is what SNDDMA_GetDMAPos reports.
//!
//! cpal does not convert, as SDL's audio stream did: the device is opened
//! at the sample rate and channel count asked for when it has them (22050
//! Hz stereo by default, as linux_snd.c tried first), else at its default
//! configuration, and the ring is converted to the device's sample format
//! and channel layout here. [`Spec`] says what the mixer must mix at.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig, SupportedStreamConfig};

/// What the mixer mixes at, and the ring's size
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    /// 8 or 16
    pub bits: i32,
    pub rate: i32,
    /// 1 or 2
    pub channels: i32,
    /// the ring's length in samples (all channels), a power of two
    pub samples: i32,
}

struct Ring {
    bytes: Vec<u8>,
    bits: i32,
    channels: usize,
    /// the play position, in samples (all channels), always a whole frame
    pos: usize,
}

impl Ring {
    fn samples(&self) -> usize {
        self.bytes.len() / (self.bits as usize / 8)
    }

    /// The sample at `i` as a float, -1..1
    fn get(&self, i: usize) -> f32 {
        if self.bits == 8 {
            (self.bytes[i] as f32 - 128.0) / 128.0
        } else {
            i16::from_le_bytes([self.bytes[2 * i], self.bytes[2 * i + 1]]) as f32 / 32768.0
        }
    }
}

fn lock(r: &Mutex<Ring>) -> MutexGuard<'_, Ring> {
    r.lock().unwrap_or_else(|e| e.into_inner())
}

/// The audio thread: fill `out` (`out_channels` interleaved) from the ring.
fn fill<T: SizedSample + FromSample<f32>>(ring: &Mutex<Ring>, out: &mut [T], out_channels: usize) {
    let mut r = lock(ring);
    let total = r.samples();
    let rc = r.channels;
    for frame in out.chunks_mut(out_channels) {
        for (c, s) in frame.iter_mut().enumerate() {
            let v = if c < rc {
                r.get(r.pos + c)
            } else if rc == 1 {
                r.get(r.pos)
            } else {
                0.0
            };
            *s = T::from_sample(v);
        }
        r.pos += rc;
        if r.pos >= total {
            r.pos = 0;
        }
    }
}

pub struct Audio {
    _stream: cpal::Stream,
    ring: Arc<Mutex<Ring>>,
    spec: Spec,
    device: String,
}

thread_local! {
    static AUDIO: RefCell<Option<Audio>> = const { RefCell::new(None) };
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    ring: Arc<Mutex<Ring>>,
) -> Result<cpal::Stream, String> {
    let channels = config.channels as usize;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| fill(&ring, data, channels),
            |_err| {}, // the audio thread must not call into the engine
            None,
        )
        .map_err(|e| e.to_string())
}

/// The configuration to open the device with: one with the wanted rate and
/// channels if there is one, else the device's default.
fn choose(device: &cpal::Device, rate: u32, channels: u16) -> Result<SupportedStreamConfig, String> {
    let rank = |f: SampleFormat| match f {
        SampleFormat::I16 => 0,
        SampleFormat::F32 => 1,
        SampleFormat::I32 => 2,
        SampleFormat::U16 => 3,
        SampleFormat::U8 => 4,
        _ => 9,
    };
    let mut ok: Vec<SupportedStreamConfig> = device
        .supported_output_configs()
        .map(|it| {
            it.filter(|r| r.channels() == channels && rank(r.sample_format()) < 9)
                .filter_map(|r| r.try_with_sample_rate(rate))
                .collect()
        })
        .unwrap_or_default();
    ok.sort_by_key(|c| rank(c.sample_format()));
    if let Some(c) = ok.into_iter().next() {
        return Ok(c);
    }
    device.default_output_config().map_err(|e| e.to_string())
}

/// Open the default output device and start playing silence. `bits`,
/// `rate` (0: 22050) and `channels` are sndbits, sndspeed and sndchannels;
/// `samples` is sndsamples (0: about half a second).
pub fn init(bits: i32, rate: i32, channels: i32, samples: i32) -> Result<Spec, String> {
    shutdown();
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("no audio output device")?;
    let want_ch = if channels == 1 { 1 } else { 2 };
    let want_rate = if rate != 0 { rate } else { 22050 };
    let config = choose(&device, want_rate as u32, want_ch)?;
    let bits = if bits == 8 { 8 } else { 16 };
    let rate = config.sample_rate() as i32;
    let samples = if samples > 0 {
        samples
    } else {
        let mut n = 1;
        while n < rate * want_ch as i32 / 2 {
            n <<= 1;
        }
        n
    };
    let spec = Spec { bits, rate, channels: want_ch as i32, samples };
    // silence: 0x80 for unsigned 8-bit samples
    let silence = if bits == 8 { 0x80 } else { 0 };
    let ring = Arc::new(Mutex::new(Ring {
        bytes: vec![silence; (samples * bits / 8) as usize],
        bits,
        channels: want_ch as usize,
        pos: 0,
    }));
    let format = config.sample_format();
    let sc: StreamConfig = config.into();
    let stream = match format {
        SampleFormat::I16 => build::<i16>(&device, sc, ring.clone()),
        SampleFormat::F32 => build::<f32>(&device, sc, ring.clone()),
        SampleFormat::I32 => build::<i32>(&device, sc, ring.clone()),
        SampleFormat::U16 => build::<u16>(&device, sc, ring.clone()),
        SampleFormat::U8 => build::<u8>(&device, sc, ring.clone()),
        f => Err(format!("unsupported sample format {f}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    let name = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "?".into());
    let spec = Spec { rate, ..spec };
    AUDIO.with(|a| *a.borrow_mut() = Some(Audio { _stream: stream, ring, spec, device: name }));
    Ok(spec)
}

/// The host and device in use, for the console
pub fn describe() -> String {
    AUDIO.with(|a| {
        a.borrow()
            .as_ref()
            .map(|a| format!("{} audio host, device \"{}\"", cpal::default_host().id(), a.device))
            .unwrap_or_default()
    })
}

/// SNDDMA_GetDMAPos: the play position in samples; 0 with no device
pub fn play_pos() -> i32 {
    AUDIO.with(|a| a.borrow().as_ref().map_or(0, |a| lock(&a.ring).pos as i32))
}

/// The mixer's ring, whole, for the card to play from now on
pub fn submit(mixer_ring: &[u8]) {
    AUDIO.with(|a| {
        if let Some(a) = a.borrow().as_ref() {
            let mut r = lock(&a.ring);
            let n = r.bytes.len().min(mixer_ring.len());
            r.bytes[..n].copy_from_slice(&mixer_ring[..n]);
        }
    });
}

pub fn spec() -> Option<Spec> {
    AUDIO.with(|a| a.borrow().as_ref().map(|a| a.spec))
}

pub fn shutdown() {
    AUDIO.with(|a| *a.borrow_mut() = None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(bits: i32, channels: usize, samples: &[i16]) -> Mutex<Ring> {
        let bytes = if bits == 16 {
            samples.iter().flat_map(|s| s.to_le_bytes()).collect()
        } else {
            samples.iter().map(|&s| (s + 128) as u8).collect()
        };
        Mutex::new(Ring { bytes, bits, channels, pos: 0 })
    }

    /// The card plays the ring from the play position, wraps at its end and
    /// leaves the position after what it played
    #[test]
    fn plays_ring_and_wraps() {
        let r = ring(16, 2, &[16384, -16384, 8192, -8192, 0, 0, 32767, -32768]);
        let mut out = [0f32; 10];
        fill(&r, &mut out, 2);
        assert_eq!(out, [0.5, -0.5, 0.25, -0.25, 0.0, 0.0, 32767.0 / 32768.0, -1.0, 0.5, -0.5]);
        assert_eq!(lock(&r).pos, 2);
    }

    /// A mono ring plays on both channels of a stereo card, and a stereo
    /// ring on a card with more channels leaves the others silent
    #[test]
    fn channel_layouts() {
        let r = ring(16, 1, &[16384, -16384]);
        let mut out = [0f32; 4];
        fill(&r, &mut out, 2);
        assert_eq!(out, [0.5, 0.5, -0.5, -0.5]);
        let r = ring(8, 2, &[64, -64]);
        let mut out = [1f32; 4];
        fill(&r, &mut out, 4);
        assert_eq!(out, [0.5, -0.5, 0.0, 0.0]);
        // converted to the card's sample format
        let r = ring(16, 2, &[16384, -16384]);
        let mut out = [0i16; 2];
        fill(&r, &mut out, 2);
        assert_eq!(out, [16384, -16384]);
    }
}
