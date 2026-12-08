//! The sound code (snd_adpcm, snd_wavelet, snd_mem, snd_mix, snd_dma)
//! against the C oracle on generated input: ADPCM and wavelet/mu-law
//! coding, WAV parsing and resampling, the mixer (S_PaintChannels into the
//! paint buffer and the DMA buffer, every DMA format), spatialization,
//! looping sounds, raw samples and S_Update end to end. Buffers are
//! compared byte for byte.
//!
//! Sound data the mixer only reads (sfx_t and their chunks) is built once
//! and shared by both sides; each side has its own globals (dma, channels,
//! paint buffer, scratch buffer, chunk allocator).
#![allow(non_snake_case, non_upper_case_globals, static_mut_refs, clippy::missing_safety_doc)]

mod common;

use std::ffi::{c_char, c_int, c_ulong, c_void, CString};
use std::ptr::{addr_of, addr_of_mut, null_mut};
use std::sync::Once;

use common::*;
use proptest::prelude::*;
use q3cl::{snd_adpcm as pa, snd_dma as pd, snd_mem as pm, snd_mix as px, snd_wavelet as pw};

extern "C" {
    fn ref_S_AdpcmEncode(indata: *mut i16, outdata: *mut c_char, len: c_int, state: *mut adpcm_state);
    fn ref_S_AdpcmDecode(indata: *const c_char, outdata: *mut i16, len: c_int, state: *mut adpcm_state);
    fn ref_S_AdpcmMemoryNeeded(info: *const wavinfo_t) -> c_int;
    fn ref_S_AdpcmGetSamples(chunk: *mut sndBuffer, to: *mut i16);
    fn ref_S_AdpcmEncodeSound(sfx: *mut sfx_t, samples: *mut i16);

    fn ref_MuLawEncode(s: i16) -> u8;
    fn ref_MuLawDecode(u: u8) -> i16;
    fn ref_daub4(b: *mut f32, n: c_ulong, isign: c_int);
    fn ref_wt1(a: *mut f32, n: c_ulong, isign: c_int);
    fn ref_encodeWavelet(sfx: *mut sfx_t, packets: *mut i16);
    fn ref_decodeWavelet(chunk: *mut sndBuffer, to: *mut i16);
    fn ref_encodeMuLaw(sfx: *mut sfx_t, packets: *mut i16);
    fn ref_decodeMuLaw(chunk: *mut sndBuffer, to: *mut i16);
    static mut ref_mulawToShort: [i16; 256];

    fn ref_SND_setup();
    fn ref_SND_free(v: *mut sndBuffer);
    fn ref_snd_mem_buffer() -> *mut *mut sndBuffer;
    fn ref_snd_mem_inUse() -> *mut c_int;
    fn ref_snd_mem_totalInUse() -> *mut c_int;
    fn ref_snd_GetWavinfo(name: *mut c_char, wav: *mut u8, wavlength: c_int) -> wavinfo_t;
    fn ref_snd_ResampleSfx(sfx: *mut sfx_t, inrate: c_int, inwidth: c_int, data: *mut u8, compressed: c_int);
    fn ref_snd_ResampleSfxRaw(sfx: *mut i16, inrate: c_int, inwidth: c_int, samples: c_int, data: *mut u8) -> c_int;
    static mut ref_sfxScratchBuffer: *mut i16;
    static mut ref_sfxScratchPointer: *mut sfx_t;
    static mut ref_sfxScratchIndex: c_int;

    fn ref_S_PaintChannels(endtime: c_int);
    fn ref_snd_paintbuffer() -> *mut portable_samplepair_t;
    fn ref_snd_vol() -> *mut c_int;

    static mut ref_dma: dma_t;
    static mut ref_s_channels: [channel_t; 96];
    static mut ref_loop_channels: [channel_t; 96];
    static mut ref_numLoopChannels: c_int;
    static mut ref_s_paintedtime: c_int;
    static mut ref_s_soundtime: c_int;
    static mut ref_s_rawend: c_int;
    static mut ref_s_rawsamples: [portable_samplepair_t; 16384];
    static mut ref_s_knownSfx: [sfx_t; 4096];
    static mut ref_s_numSfx: c_int;
    static mut ref_s_volume: *mut cvar_t;
    static mut ref_s_testsound: *mut cvar_t;
    static mut ref_s_show: *mut cvar_t;
    static mut ref_s_mixahead: *mut cvar_t;
    static mut ref_s_mixPreStep: *mut cvar_t;
    static mut ref_s_musicVolume: *mut cvar_t;
    static mut ref_s_doppler: *mut cvar_t;
    static mut ref_cls: clientStatic_t;

    fn ref_snd_started() -> *mut c_int;
    fn ref_snd_muted() -> *mut c_int;
    fn ref_snd_listener_origin() -> *mut f32;
    fn ref_snd_listener_axis() -> *mut f32;
    fn ref_snd_loopSounds() -> *mut loopSound_t;
    fn ref_snd_channel_freelist() -> *mut *mut channel_t;
    fn ref_snd_HashSFXName(name: *const c_char) -> c_int;

    fn ref_S_SpatializeOrigin(origin: *mut f32, master_vol: c_int, left: *mut c_int, right: *mut c_int);
    fn ref_S_Respatialize(entityNum: c_int, head: *const f32, axis: *mut [f32; 3], inwater: c_int);
    fn ref_S_RawSamples(samples: c_int, rate: c_int, width: c_int, channels: c_int, data: *const u8, volume: f32);
    fn ref_S_StartSound(origin: *mut f32, entityNum: c_int, entchannel: c_int, sfx: c_int);
    fn ref_S_ChannelSetup();
    fn ref_S_Update();
    fn ref_S_AddLoopingSound(entityNum: c_int, origin: *const f32, velocity: *const f32, sfx: c_int);
    fn ref_S_AddRealLoopingSound(entityNum: c_int, origin: *const f32, velocity: *const f32, sfx: c_int);
    fn ref_S_ClearLoopingSounds(killall: c_int);
    fn ref_S_StopLoopingSound(entityNum: c_int);
    fn ref_S_UpdateEntityPosition(entityNum: c_int, origin: *const f32);
    fn ref_S_SoundInfo_f();
    fn ref_S_SoundList_f();
}

/// A small deterministic generator for bulk data (the proptest values pick
/// seeds and shapes; the bytes come from here).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn short(&mut self) -> i16 {
        // mostly smooth signals with occasional jumps, so the coders see both
        self.next() as i16
    }
}

fn samples(seed: u64, n: usize, smooth: bool) -> Vec<i16> {
    let mut r = Rng(seed);
    let mut v = Vec::with_capacity(n);
    let mut x: i32 = 0;
    for _ in 0..n {
        if smooth {
            x = (x + (r.next() % 2001) as i32 - 1000).clamp(-32768, 32767);
            v.push(x as i16);
        } else {
            v.push(r.short());
        }
    }
    v
}

static SND_INIT: Once = Once::new();

/// Both sides' chunk allocators (SND_setup, 8 MB each) and mu-law tables.
fn snd_setup() {
    SND_INIT.call_once(|| unsafe {
        pm::SND_setup();
        ref_SND_setup();
        // make each side's mulawToShort table
        let mut s: sfx_t = std::mem::zeroed();
        let mut d = [0i16; 16];
        s.soundLength = 16;
        pw::encodeMuLaw(&mut s, d.as_mut_ptr());
        let mut s2: sfx_t = std::mem::zeroed();
        s2.soundLength = 16;
        ref_encodeMuLaw(&mut s2, d.as_mut_ptr());
        free_chain_port(s.soundData);
        free_chain_ref(s2.soundData);
    });
    take_log();
}

unsafe fn free_chain_port(mut c: *mut sndBuffer) {
    while !c.is_null() {
        let n = (*c).next;
        pm::SND_free(c);
        c = n;
    }
}
unsafe fn free_chain_ref(mut c: *mut sndBuffer) {
    while !c.is_null() {
        let n = (*c).next;
        ref_SND_free(c);
        c = n;
    }
}

/// The chunks of a sound: (sndChunk bytes, size, adpcm state, offset of
/// the chunk in its side's allocator). Only the first `used(k)` bytes of
/// chunk k: past what the coder wrote, a chunk still holds what its last
/// user left (the first 8 bytes are the allocator's free-list pointer,
/// which differs between the sides).
unsafe fn chain(mut c: *mut sndBuffer, base: *mut sndBuffer, used: impl Fn(usize) -> usize) -> Vec<(Vec<u8>, c_int, i16, i8, isize)> {
    let mut v = vec![];
    while !c.is_null() {
        let n = used(v.len()).min(2048);
        let b = std::slice::from_raw_parts((*c).sndChunk.as_ptr() as *const u8, n).to_vec();
        v.push((b, (*c).size, (*c).adpcm.sample, (*c).adpcm.index, c.offset_from(base)));
        c = (*c).next;
    }
    v
}

// ---------------------------------------------------------------- coders

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    #[test]
    fn adpcm_encode_decode(seed in any::<u64>(), len in 0usize..2100, smooth in any::<bool>(),
                           sample in any::<i16>(), index in 0i8..=88) {
        let _g = setup();
        let mut input = samples(seed, len, smooth);
        let mut out_p = vec![0x55u8; len / 2 + 2];
        let mut out_c = out_p.clone();
        let mut sp = adpcm_state { sample, index };
        let mut sc = sp;
        unsafe {
            pa::S_AdpcmEncode(input.as_mut_ptr(), out_p.as_mut_ptr() as *mut c_char, len as c_int, &mut sp);
            ref_S_AdpcmEncode(input.as_mut_ptr(), out_c.as_mut_ptr() as *mut c_char, len as c_int, &mut sc);
        }
        prop_assert_eq!(&out_p, &out_c);
        prop_assert_eq!((sp.sample, sp.index), (sc.sample, sc.index));

        // decode generated (not only encoded) nibbles
        let mut r = Rng(seed ^ 0x9e37);
        let bytes: Vec<u8> = (0..len / 2 + 1).map(|_| r.next() as u8).collect();
        let mut dp = vec![0i16; len];
        let mut dc = vec![0i16; len];
        let mut sp = adpcm_state { sample, index };
        let mut sc = sp;
        unsafe {
            pa::S_AdpcmDecode(bytes.as_ptr() as *const c_char, dp.as_mut_ptr(), len as c_int, &mut sp);
            ref_S_AdpcmDecode(bytes.as_ptr() as *const c_char, dc.as_mut_ptr(), len as c_int, &mut sc);
        }
        prop_assert_eq!(&dp, &dc);
        prop_assert_eq!((sp.sample, sp.index), (sc.sample, sc.index));
    }

    #[test]
    fn adpcm_memory_needed(rate in prop_oneof![Just(11025), Just(22050), Just(44100), 1..100000i32],
                           samples in -10i32..2_000_000, speed in prop_oneof![Just(22050), Just(44100), 1..100000i32]) {
        let _g = setup();
        let info = wavinfo_t { format: 1, rate, width: 2, channels: 1, samples, dataofs: 44 };
        unsafe {
            pd::dma.speed = speed;
            ref_dma.speed = speed;
            prop_assert_eq!(pa::S_AdpcmMemoryNeeded(&info), ref_S_AdpcmMemoryNeeded(&info));
        }
    }

    #[test]
    fn adpcm_sound_chunks(seed in any::<u64>(), len in 1i32..9000, smooth in any::<bool>()) {
        let _g = setup();
        snd_setup();
        let mut input = samples(seed, len as usize, smooth);
        unsafe {
            let mut a: sfx_t = std::mem::zeroed();
            let mut b: sfx_t = std::mem::zeroed();
            a.soundLength = len;
            b.soundLength = len;
            pa::S_AdpcmEncodeSound(&mut a, input.as_mut_ptr());
            ref_S_AdpcmEncodeSound(&mut b, input.as_mut_ptr());
            let used = |k: usize| ((len as usize - 4096 * k).min(4096) + 1) / 2;
            let ca = chain(a.soundData, pm::buffer, used);
            let cb = chain(b.soundData, *ref_snd_mem_buffer(), used);
            prop_assert_eq!(ca.len(), cb.len());
            for (x, y) in ca.iter().zip(cb.iter()) {
                // size is not set by the ADPCM coder: compare the rest
                prop_assert_eq!((&x.0, x.2, x.3, x.4), (&y.0, y.2, y.3, y.4));
            }
            // and decode each chunk
            let (mut c1, mut c2) = (a.soundData, b.soundData);
            let mut k = 0;
            while !c1.is_null() {
                let mut o1 = vec![0i16; 4096];
                let mut o2 = vec![0i16; 4096];
                pa::S_AdpcmGetSamples(c1, o1.as_mut_ptr());
                ref_S_AdpcmGetSamples(c2, o2.as_mut_ptr());
                // the samples the encoder wrote (the rest decodes stale bytes)
                let n = (len as usize - 4096 * k).min(4096);
                k += 1;
                prop_assert_eq!(&o1[..n], &o2[..n]);
                c1 = (*c1).next;
                c2 = (*c2).next;
            }
            prop_assert_eq!(pm::inUse, *ref_snd_mem_inUse());
            prop_assert_eq!(pm::totalInUse, *ref_snd_mem_totalInUse());
            free_chain_port(a.soundData);
            free_chain_ref(b.soundData);
        }
    }

    #[test]
    fn wavelet_and_mulaw(seed in any::<u64>(), len8 in 1i32..750, smooth in any::<bool>()) {
        // multiples of 8 only: wt1 on a chunk of n samples runs daub4 on
        // n, n/2 and n/4, and daub4 on an odd length reads an element of
        // wksp it never wrote (stack garbage in the C; see snd_wavelet.rs)
        let len = len8 * 8;
        let _g = setup();
        snd_setup();
        // encodeWavelet pads a short last chunk to 4 by reading on
        let mut input = samples(seed, len as usize + 4, smooth);
        unsafe {
            for (wavelet, enc_p, enc_c) in [
                (true, pw::encodeWavelet as unsafe extern "C" fn(*mut sfx_t, *mut i16), ref_encodeWavelet as unsafe extern "C" fn(*mut sfx_t, *mut i16)),
                (false, pw::encodeMuLaw, ref_encodeMuLaw),
            ] {
                let mut a: sfx_t = std::mem::zeroed();
                let mut b: sfx_t = std::mem::zeroed();
                a.soundLength = len;
                b.soundLength = len;
                enc_p(&mut a, input.as_mut_ptr());
                enc_c(&mut b, input.as_mut_ptr());
                let used = |k: usize| (len as usize - 2048 * k).min(2048).max(4);
                let ca = chain(a.soundData, pm::buffer, used);
                let cb = chain(b.soundData, *ref_snd_mem_buffer(), used);
                prop_assert_eq!(&ca, &cb);
                let (mut c1, mut c2) = (a.soundData, b.soundData);
                while !c1.is_null() {
                    let mut o1 = vec![0x1234i16; 2048];
                    let mut o2 = vec![0x1234i16; 2048];
                    if wavelet {
                        pw::decodeWavelet(c1, o1.as_mut_ptr());
                        ref_decodeWavelet(c2, o2.as_mut_ptr());
                    } else {
                        pw::decodeMuLaw(c1, o1.as_mut_ptr());
                        ref_decodeMuLaw(c2, o2.as_mut_ptr());
                    }
                    prop_assert_eq!(&o1, &o2);
                    c1 = (*c1).next;
                    c2 = (*c2).next;
                }
                free_chain_port(a.soundData);
                free_chain_ref(b.soundData);
            }
        }
    }

    #[test]
    fn daub4_wt1(seed in any::<u64>(), n8 in 1u64..257, isign in prop_oneof![Just(1), Just(-1), Just(0)]) {
        // even lengths for daub4, multiples of 8 for wt1 (an odd length
        // leaves an element of wksp unwritten: see snd_wavelet.rs)
        let n = n8 * 8;
        let _g = setup();
        let mut r = Rng(seed);
        let v: Vec<f32> = (0..n).map(|_| (r.next() as i32 >> 12) as f32 * 0.37).collect();
        let mut a = v.clone();
        let mut b = v.clone();
        unsafe {
            pw::daub4(a.as_mut_ptr(), n as c_ulong, isign);
            ref_daub4(b.as_mut_ptr(), n as c_ulong, isign);
        }
        prop_assert_eq!(a.iter().map(|f| f.to_bits()).collect::<Vec<_>>(), b.iter().map(|f| f.to_bits()).collect::<Vec<_>>());
        let mut a = v.clone();
        let mut b = v;
        unsafe {
            pw::wt1(a.as_mut_ptr(), n as c_ulong, isign);
            ref_wt1(b.as_mut_ptr(), n as c_ulong, isign);
        }
        prop_assert_eq!(a.iter().map(|f| f.to_bits()).collect::<Vec<_>>(), b.iter().map(|f| f.to_bits()).collect::<Vec<_>>());
    }
}

#[test]
fn mulaw_all_values() {
    let _g = setup();
    snd_setup();
    for s in i16::MIN..=i16::MAX {
        assert_eq!(pw::MuLawEncode(s), unsafe { ref_MuLawEncode(s) }, "MuLawEncode({s})");
    }
    for u in 0..=255u8 {
        assert_eq!(pw::MuLawDecode(u), unsafe { ref_MuLawDecode(u) }, "MuLawDecode({u})");
    }
    unsafe {
        assert_eq!(pw::mulawToShort, ref_mulawToShort);
    }
}

// ---------------------------------------------------------------- WAV loading

/// A WAV file: the RIFF and fmt chunks, an optional junk chunk, the data.
fn wav(format: i16, channels: i16, rate: i32, bits: i16, data: &[u8], junk: usize, declared: Option<i32>) -> Vec<u8> {
    let mut v = vec![];
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data.len() as i32).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    if junk > 0 {
        v.extend_from_slice(b"LIST");
        v.extend_from_slice(&(junk as i32).to_le_bytes());
        v.extend(std::iter::repeat(b'j').take(junk + (junk & 1)));
    }
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16i32.to_le_bytes());
    v.extend_from_slice(&format.to_le_bytes());
    v.extend_from_slice(&channels.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * channels as i32 * bits as i32 / 8).to_le_bytes());
    v.extend_from_slice(&(channels * bits / 8).to_le_bytes());
    v.extend_from_slice(&bits.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&declared.unwrap_or(data.len() as i32).to_le_bytes());
    v.extend_from_slice(data);
    v
}

fn info_tuple(i: &wavinfo_t) -> (i32, i32, i32, i32, i32, i32) {
    (i.format, i.rate, i.width, i.channels, i.samples, i.dataofs)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn wav_parse(seed in any::<u64>(), nbytes in 0usize..3000, format in prop_oneof![Just(1i16), Just(1), Just(3)],
                 channels in prop_oneof![Just(1i16), Just(1), Just(2)], rate in prop_oneof![Just(22050), Just(11025), Just(44100), Just(8000)],
                 bits in prop_oneof![Just(16i16), Just(8), Just(16)], junk in prop_oneof![Just(0usize), 1usize..40],
                 cut in prop_oneof![Just(None), (0usize..60).prop_map(Some)], mangle in prop_oneof![Just(None), (0usize..48, any::<u8>()).prop_map(Some)]) {
        let _g = setup();
        let mut r = Rng(seed);
        let data: Vec<u8> = (0..nbytes).map(|_| r.next() as u8).collect();
        let mut f = wav(format, channels, rate, bits, &data, junk, None);
        if let Some((at, b)) = mangle {
            if at < f.len() { f[at] = b; }
        }
        // a truncated header: only the in-bounds cases are defined in the
        // C (it reads on past the end); cut only past the data chunk header
        if let Some(c) = cut {
            let keep = f.len().saturating_sub(c).max(44 + junk + (junk & 1) + if junk > 0 { 8 } else { 0 });
            f.truncate(keep.min(f.len()));
        }
        // padding so the C's reads past a mangled length stay in this buffer
        let len = f.len() as c_int;
        f.extend(std::iter::repeat(0).take(64));
        let name = CString::new("sound/x.wav").unwrap();
        unsafe {
            let a = pm::GetWavinfo(name.as_ptr() as *mut c_char, f.as_mut_ptr(), len);
            let la = take_log();
            let b = ref_snd_GetWavinfo(name.as_ptr() as *mut c_char, f.as_mut_ptr(), len);
            let lb = take_log();
            // the port reads 0 past the end where the C reads the padding
            // (zeros here too), so they agree
            prop_assert_eq!(info_tuple(&a), info_tuple(&b));
            prop_assert_eq!(la, lb);
        }
    }

    #[test]
    fn resample(seed in any::<u64>(), nsamples in 0i32..5000, inrate in prop_oneof![Just(22050), Just(11025), Just(44100), 8000i32..48000],
                speed in prop_oneof![Just(22050), Just(44100), Just(11025)], width in prop_oneof![Just(1), Just(2)]) {
        let _g = setup();
        snd_setup();
        let mut r = Rng(seed);
        // enough source data for every srcsample the C reads (the float
        // step can reach a sample past the count)
        let mut data: Vec<u8> = (0..(nsamples as usize + 8) * 2).map(|_| r.next() as u8).collect();
        unsafe {
            pd::dma.speed = speed;
            ref_dma.speed = speed;
            pm::iff_start = data.as_mut_ptr();
            pm::iff_end = data.as_mut_ptr().add(data.len());
            let mut a: sfx_t = std::mem::zeroed();
            let mut b: sfx_t = std::mem::zeroed();
            a.soundLength = nsamples;
            b.soundLength = nsamples;
            pm::ResampleSfx(&mut a, inrate, width, data.as_mut_ptr(), 0);
            ref_snd_ResampleSfx(&mut b, inrate, width, data.as_mut_ptr(), 0);
            prop_assert_eq!(a.soundLength, b.soundLength);
            let out = a.soundLength.max(0) as usize;
            let used = |k: usize| (out - 1024 * k).min(1024) * 2;
            let ca = chain(a.soundData, pm::buffer, used);
            let cb = chain(b.soundData, *ref_snd_mem_buffer(), used);
            prop_assert_eq!(ca.len(), cb.len());
            for (x, y) in ca.iter().zip(cb.iter()) {
                prop_assert_eq!((&x.0, x.4), (&y.0, y.4));
            }
            free_chain_port(a.soundData);
            free_chain_ref(b.soundData);

            // the raw resampler, where the output fits (inrate >= speed/2)
            if (inrate as f32 / speed as f32) >= 0.5 {
                let cap = nsamples * 2;
                let mut oa = vec![0i16; cap as usize + 1];
                let mut ob = vec![0i16; cap as usize + 1];
                let na = pm::ResampleSfxRaw(oa.as_mut_ptr(), inrate, width, nsamples, data.as_mut_ptr(), cap);
                let nb = ref_snd_ResampleSfxRaw(ob.as_mut_ptr(), inrate, width, nsamples, data.as_mut_ptr());
                prop_assert_eq!(na, nb);
                prop_assert_eq!(&oa, &ob);
            }
        }
    }
}

/// Every value of every byte of the fmt chunk's fields and of the data
/// chunk's length (GetLittleShort/GetLittleLong on bytes >= 128: the reads
/// are unsigned).
#[test]
fn wav_header_bytes() {
    let _g = setup();
    let base = wav(1, 2, 22050, 16, &[1, 2, 3, 4, 5, 6, 7, 8], 0, None);
    let name = CString::new("sound/x.wav").unwrap();
    // format, channels, rate, byte rate, block align, bits, data length
    for at in (20..36).chain(40..44) {
        for b in 0..=255u8 {
            // bits 0..7 make the width 0: the C divides by zero
            if at == 34 && b < 8 {
                continue;
            }
            let mut f = base.clone();
            f[at] = b;
            let len = f.len() as c_int;
            f.extend(std::iter::repeat(0).take(64));
            unsafe {
                let a = pm::GetWavinfo(name.as_ptr() as *mut c_char, f.as_mut_ptr(), len);
                let la = take_log();
                let c = ref_snd_GetWavinfo(name.as_ptr() as *mut c_char, f.as_mut_ptr(), len);
                let lc = take_log();
                assert_eq!(info_tuple(&a), info_tuple(&c), "byte {at} = {b}");
                assert_eq!(la, lc, "byte {at} = {b}");
            }
        }
    }
}

// ---------------------------------------------------------------- the mixer

/// A sound for the mixer, shared by both sides (read only).
struct Sound {
    sfx: Box<sfx_t>,
    _chunks: Vec<Box<sndBuffer>>,
}

/// A sound of `len` samples in `method` (0 16-bit, 1 ADPCM, 2 wavelet, 3
/// mu-law), encoded with the port's coders into chunks it owns.
unsafe fn make_sound(seed: u64, len: i32, method: i32) -> Sound {
    let mut sfx: Box<sfx_t> = Box::new(std::mem::zeroed());
    sfx.soundLength = len;
    sfx.soundCompressionMethod = method;
    sfx.inMemory = 1;
    let mut chunks: Vec<Box<sndBuffer>> = vec![];
    let mut input = samples(seed, len as usize + 8, seed & 1 == 0);
    let per = match method {
        0 => 1024,
        1 => 4096,
        _ => 2048,
    };
    let n = (len as usize).div_ceil(per).max(1);
    for k in 0..n {
        let mut c: Box<sndBuffer> = Box::new(std::mem::zeroed());
        // stale bytes past the sound, which the doppler paths read
        let mut r = Rng(seed ^ (k as u64 * 77));
        for s in c.sndChunk.iter_mut() {
            *s = r.next() as i16;
        }
        chunks.push(c);
    }
    match method {
        0 => {
            for (k, c) in chunks.iter_mut().enumerate() {
                for i in 0..1024 {
                    if k * 1024 + i < len as usize {
                        c.sndChunk[i] = input[k * 1024 + i];
                    }
                }
            }
        }
        _ => {
            // encode with the port into allocator chunks, then copy out
            let mut tmp: sfx_t = std::mem::zeroed();
            tmp.soundLength = len;
            match method {
                1 => pa::S_AdpcmEncodeSound(&mut tmp, input.as_mut_ptr()),
                2 => pw::encodeWavelet(&mut tmp, input.as_mut_ptr()),
                _ => pw::encodeMuLaw(&mut tmp, input.as_mut_ptr()),
            }
            let mut c = tmp.soundData;
            let mut k = 0;
            while !c.is_null() && k < chunks.len() {
                let next = (*c).next;
                let keep = std::ptr::read(c);
                *chunks[k] = keep;
                k += 1;
                c = next;
            }
            free_chain_port(tmp.soundData);
            // the same on the C side, so both allocators stay in step
            let mut tmp2: sfx_t = std::mem::zeroed();
            tmp2.soundLength = len;
            match method {
                1 => ref_S_AdpcmEncodeSound(&mut tmp2, input.as_mut_ptr()),
                2 => ref_encodeWavelet(&mut tmp2, input.as_mut_ptr()),
                _ => ref_encodeMuLaw(&mut tmp2, input.as_mut_ptr()),
            }
            free_chain_ref(tmp2.soundData);
        }
    }
    for k in 0..chunks.len() {
        let next = if k + 1 < chunks.len() { &mut *chunks[k + 1] as *mut sndBuffer } else { null_mut() };
        chunks[k].next = next;
    }
    sfx.soundData = &mut *chunks[0];
    Sound { sfx, _chunks: chunks }
}

#[derive(Debug, Clone)]
struct Chan {
    slot: usize,
    sound: usize,
    left: i32,
    right: i32,
    back: i32,
    doppler: bool,
    scale: f32,
    oldscale: f32,
}

fn chan() -> impl Strategy<Value = Chan> {
    (0usize..96, 0usize..8, -2i32..300, -2i32..300, 0i32..9000, any::<bool>(), 0.3f32..2.5, 0.3f32..1.0).prop_map(
        |(slot, sound, left, right, back, doppler, scale, oldscale)| Chan {
            slot,
            sound,
            left,
            right,
            back,
            doppler,
            scale,
            oldscale,
        },
    )
}

#[derive(Debug, Clone)]
struct Mix {
    seed: u64,
    lens: Vec<(i32, i32)>,
    chans: Vec<Chan>,
    loops: Vec<Chan>,
    painted: i32,
    span: i32,
    raw: i32,
    channels: i32,
    bits: i32,
    log2samples: u32,
    volume: f32,
    testsound: bool,
}

fn mix() -> impl Strategy<Value = Mix> {
    (
        any::<u64>(),
        prop::collection::vec((1i32..9000, prop_oneof![4 => Just(0), 1 => Just(1), 1 => Just(2), 1 => Just(3)]), 8),
        prop::collection::vec(chan(), 0..8),
        prop::collection::vec(chan(), 0..4),
        0i32..200_000,
        1i32..9000,
        -5000i32..9000,
        (prop_oneof![Just(2), Just(1)], prop_oneof![3 => Just(16), 1 => Just(8)], 10u32..15),
        prop_oneof![Just(0.8f32), Just(1.0), Just(0.0), Just(0.33), 0.0f32..2.0],
        prop::bool::weighted(0.1),
    )
        .prop_map(|(seed, lens, chans, loops, painted, span, raw, (channels, bits, log2samples), volume, testsound)| Mix {
            seed,
            lens,
            chans,
            loops,
            painted,
            span,
            raw,
            channels,
            bits,
            log2samples,
            volume,
            testsound,
        })
}

/// The channel as the mixer sees it, with thesfx pointing at the shared
/// sound.
unsafe fn fill_channel(ch: &mut channel_t, c: &Chan, sounds: &[Sound], painted: i32, looping: bool) {
    let s = &sounds[c.sound];
    *ch = std::mem::zeroed();
    ch.thesfx = &*s.sfx as *const sfx_t as *mut sfx_t;
    ch.leftvol = c.left;
    ch.rightvol = c.right;
    ch.master_vol = 127;
    ch.startSample = painted.wrapping_sub(c.back);
    let method = s.sfx.soundCompressionMethod;
    // the C dereferences NULL for an ADPCM doppler channel past its chunks
    ch.doppler = (c.doppler && method != 1) as qboolean;
    ch.dopplerScale = if c.doppler { c.scale } else { 1.0 };
    ch.oldDopplerScale = c.oldscale;
    if looping {
        ch.startSample = 0;
    }
}

unsafe fn run_mix(m: &Mix) -> Result<(), TestCaseError> {
    let sounds: Vec<Sound> = m
        .lens
        .iter()
        .enumerate()
        .map(|(k, &(len, method))| {
            // the C reads through NULL when a compressed sound plays to the
            // end of a full last chunk (see snd_mix.rs): keep clear of that
            let mut len = len;
            if method == 1 && len % 4096 == 0 {
                len += 1;
            }
            if method == 2 {
                // multiples of 8 (see wavelet_and_mulaw), not a full last chunk
                len = (len + 7) / 8 * 8;
                if len % 2048 == 0 {
                    len += 8;
                }
            }
            make_sound(m.seed ^ (k as u64) << 8, len, method)
        })
        .collect();
    let mut r = Rng(m.seed);
    let raw: Vec<portable_samplepair_t> = (0..16384)
        .map(|_| portable_samplepair_t { left: (r.next() as i32) >> 7, right: (r.next() as i32) >> 7 })
        .collect();
    let dsamples = 1i32 << m.log2samples;
    let dbytes = (dsamples * m.bits / 8) as usize;
    let init: Vec<u8> = (0..dbytes).map(|_| r.next() as u8).collect();
    let mut buf_p = init.clone();
    let mut buf_c = init;

    set_cvar("s_volume", &format!("{}", m.volume));
    set_cvar("s_testsound", if m.testsound { "1" } else { "0" });
    let vol = Cvar_Get(c"s_volume".as_ptr(), c"0.8".as_ptr(), 0);
    let ts = Cvar_Get(c"s_testsound".as_ptr(), c"0".as_ptr(), 0);
    pd::s_volume = vol;
    ref_s_volume = vol;
    pd::s_testsound = ts;
    ref_s_testsound = ts;

    let d = |buf: &mut Vec<u8>| dma_t {
        channels: m.channels,
        samples: dsamples,
        submission_chunk: 1,
        samplebits: m.bits,
        speed: 22050,
        buffer: buf.as_mut_ptr(),
    };
    pd::dma = d(&mut buf_p);
    ref_dma = d(&mut buf_c);

    for (chs, loops, nloop) in [
        (addr_of_mut!(pd::s_channels), addr_of_mut!(pd::loop_channels), addr_of_mut!(pd::numLoopChannels)),
        (addr_of_mut!(ref_s_channels), addr_of_mut!(ref_loop_channels), addr_of_mut!(ref_numLoopChannels)),
    ] {
        for ch in (*chs).iter_mut() {
            *ch = std::mem::zeroed();
        }
        for c in &m.chans {
            fill_channel(&mut (*chs)[c.slot], c, &sounds, m.painted, false);
        }
        for (k, c) in m.loops.iter().enumerate() {
            fill_channel(&mut (*loops)[k], c, &sounds, m.painted, true);
        }
        *nloop = m.loops.len() as c_int;
    }
    pd::s_rawsamples.copy_from_slice(&raw);
    ref_s_rawsamples.copy_from_slice(&raw);
    pd::s_rawend = m.painted.wrapping_add(m.raw).max(0);
    ref_s_rawend = pd::s_rawend;
    pd::s_paintedtime = m.painted;
    ref_s_paintedtime = m.painted;
    let pb = std::slice::from_raw_parts_mut(ref_snd_paintbuffer(), 4096);
    for (i, p) in px::paintbuffer.iter_mut().enumerate() {
        *p = portable_samplepair_t { left: i as i32, right: -(i as i32) };
        pb[i] = *p;
    }
    pm::sfxScratchIndex = -1;
    ref_sfxScratchIndex = -1;
    // SND_setup mallocs the scratch buffer without clearing it, and only
    // the ADPCM and wavelet paths write it: start both sides equal
    std::ptr::write_bytes(pm::sfxScratchBuffer, 0, 4096);
    std::ptr::write_bytes(ref_sfxScratchBuffer, 0, 4096);
    pm::sfxScratchPointer = null_mut();
    ref_sfxScratchPointer = null_mut();

    let endtime = m.painted + m.span;
    px::S_PaintChannels(endtime);
    ref_S_PaintChannels(endtime);

    prop_assert_eq!(pd::s_paintedtime, ref_s_paintedtime);
    prop_assert_eq!(px::snd_vol, *ref_snd_vol());
    for i in 0..4096 {
        prop_assert_eq!(
            (px::paintbuffer[i].left, px::paintbuffer[i].right),
            (pb[i].left, pb[i].right),
            "paintbuffer[{}]",
            i
        );
    }
    if let Some(i) = (0..buf_p.len()).find(|&i| buf_p[i] != buf_c[i]) {
        prop_assert!(false, "dma buffer differs at byte {} of {}", i, buf_p.len());
    }
    prop_assert_eq!(pm::sfxScratchIndex, ref_sfxScratchIndex);
    prop_assert_eq!(pm::sfxScratchPointer, ref_sfxScratchPointer);
    let sa = std::slice::from_raw_parts(pm::sfxScratchBuffer, 4096);
    let sb = std::slice::from_raw_parts(ref_sfxScratchBuffer, 4096);
    prop_assert_eq!(sa, sb);
    pd::dma.buffer = null_mut();
    ref_dma.buffer = null_mut();
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn paint_channels(m in mix()) {
        let _g = setup();
        snd_setup();
        unsafe { run_mix(&m)?; }
    }
}

// ---------------------------------------------------------------- spatialization

fn vec3() -> impl Strategy<Value = [f32; 3]> {
    prop::array::uniform3(prop_oneof![-5000.0f32..5000.0, Just(0.0), -100.0f32..100.0])
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, ..ProptestConfig::default() })]

    #[test]
    fn spatialize(origin in vec3(), listener in vec3(), angles in vec3(), master in 0i32..256, channels in 1i32..3) {
        let _g = setup();
        unsafe {
            let mut axis = [[0f32; 3]; 3];
            q3shared::q_math::AnglesToAxis(angles.as_ptr(), axis.as_mut_ptr());
            pd::listener_origin = listener;
            pd::listener_axis = axis;
            std::ptr::copy_nonoverlapping(listener.as_ptr(), ref_snd_listener_origin(), 3);
            std::ptr::copy_nonoverlapping(axis.as_ptr() as *const f32, ref_snd_listener_axis(), 9);
            pd::dma.channels = channels;
            ref_dma.channels = channels;
            let (mut l1, mut r1, mut l2, mut r2) = (0, 0, 0, 0);
            let mut o1 = origin;
            let mut o2 = origin;
            pd::S_SpatializeOrigin(o1.as_mut_ptr(), master, &mut l1, &mut r1);
            ref_S_SpatializeOrigin(o2.as_mut_ptr(), master, &mut l2, &mut r2);
            prop_assert_eq!((l1, r1), (l2, r2));
        }
    }
}

// ---------------------------------------------------------------- the sound system

/// Both sides started (as after S_Init with a device) with `n` known sounds
/// whose data is shared; the channels set up.
unsafe fn start_both(sounds: &[Sound], show: &str) {
    set_cvar("s_show", show);
    set_cvar("s_doppler", "1");
    set_cvar("s_mixahead", "0.2");
    set_cvar("s_mixPreStep", "0.05");
    set_cvar("s_musicvolume", "0.25");
    let get = |n: &std::ffi::CStr| Cvar_Get(n.as_ptr(), c"0".as_ptr(), 0);
    pd::s_show = get(c"s_show");
    ref_s_show = pd::s_show;
    pd::s_doppler = get(c"s_doppler");
    ref_s_doppler = pd::s_doppler;
    pd::s_mixahead = get(c"s_mixahead");
    ref_s_mixahead = pd::s_mixahead;
    pd::s_mixPreStep = get(c"s_mixPreStep");
    ref_s_mixPreStep = pd::s_mixPreStep;
    pd::s_musicVolume = get(c"s_musicvolume");
    ref_s_musicVolume = pd::s_musicVolume;
    pd::s_volume = get(c"s_volume");
    ref_s_volume = pd::s_volume;
    pd::s_testsound = get(c"s_testsound");
    ref_s_testsound = pd::s_testsound;
    pd::s_soundStarted = 1;
    *ref_snd_started() = 1;
    pd::s_soundMuted = 0;
    *ref_snd_muted() = 0;
    pd::S_ChannelSetup();
    ref_S_ChannelSetup();
    for (known, num) in [
        (addr_of_mut!(pd::s_knownSfx) as *mut sfx_t, addr_of_mut!(pd::s_numSfx)),
        (addr_of_mut!(ref_s_knownSfx) as *mut sfx_t, addr_of_mut!(ref_s_numSfx)),
    ] {
        for (k, s) in sounds.iter().enumerate() {
            *known.add(k) = *s.sfx;
            let name = format!("sound/s{k}.wav\0");
            std::ptr::copy_nonoverlapping(name.as_ptr() as *const c_char, (*known.add(k)).soundName.as_mut_ptr(), name.len());
        }
        *num = sounds.len() as c_int;
    }
    let ls = std::slice::from_raw_parts_mut(ref_snd_loopSounds(), 1024);
    for (a, b) in pd::loopSounds.iter_mut().zip(ls.iter_mut()) {
        *a = std::mem::zeroed();
        *b = std::mem::zeroed();
    }
    pd::numLoopChannels = 0;
    ref_numLoopChannels = 0;
    pd::s_rawend = 0;
    ref_s_rawend = 0;
    take_log();
}

/// The channels with thesfx made an index into each side's s_knownSfx,
/// and, for a free channel (thesfx NULL), the free list's next pointer
/// kept in its first 8 bytes made an index into its side's s_channels.
unsafe fn channels_of(chs: &[channel_t], known: *const sfx_t, base: *const channel_t) -> Vec<Vec<u8>> {
    chs.iter()
        .map(|c| {
            let mut c = *c;
            if !c.thesfx.is_null() {
                c.thesfx = c.thesfx.offset_from(known) as usize as *mut sfx_t;
            } else {
                let p = *(&c as *const channel_t as *const *const channel_t);
                let i: i64 = if p.is_null() { -1 } else { p.offset_from(base) as i64 };
                *(&mut c as *mut channel_t as *mut i64) = i;
            }
            bytes_of(&c).to_vec()
        })
        .collect()
}

#[derive(Debug, Clone)]
enum Op {
    Start(Option<[f32; 3]>, i32, i32, i32),
    Loop(i32, [f32; 3], [f32; 3], i32, bool),
    StopLoop(i32),
    ClearLoops(bool),
    EntityPos(i32, [f32; 3]),
    Respatialize(i32, [f32; 3], [f32; 3]),
    Raw(i32, i32, i32, i32, u64, f32),
    Update(i32, i32),
    Frame,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (prop::option::of(vec3()), 0i32..20, 0i32..8, -1i32..10).prop_map(|(o, e, c, s)| Op::Start(o, e, c, s)),
        2 => (0i32..20, vec3(), vec3(), 0i32..9, any::<bool>()).prop_map(|(e, o, v, s, r)| Op::Loop(e, o, v, s, r)),
        1 => (0i32..20).prop_map(Op::StopLoop),
        1 => any::<bool>().prop_map(Op::ClearLoops),
        1 => (0i32..20, vec3()).prop_map(|(e, o)| Op::EntityPos(e, o)),
        2 => (0i32..20, vec3(), vec3()).prop_map(|(e, h, a)| Op::Respatialize(e, h, a)),
        1 => (0i32..3000, prop_oneof![Just(22050), Just(11025), Just(44100)], 1i32..3, 1i32..3, any::<u64>(), 0.0f32..2.0)
            .prop_map(|(n, r, w, c, s, v)| Op::Raw(n, r, w, c, s, v)),
        3 => (0i32..400, 1i32..2000).prop_map(|(ms, pos)| Op::Update(ms, pos)),
        1 => Just(Op::Frame),
    ]
}

unsafe fn compare_system(sounds_len: usize) -> Result<(), TestCaseError> {
    let (pb_, cb_) = (addr_of!(pd::s_channels) as *const channel_t, addr_of!(ref_s_channels) as *const channel_t);
    prop_assert_eq!(
        channels_of(&pd::s_channels, addr_of!(pd::s_knownSfx) as *const sfx_t, pb_),
        channels_of(&ref_s_channels, addr_of!(ref_s_knownSfx) as *const sfx_t, cb_)
    );
    let fl = |p: *const channel_t, b: *const channel_t| if p.is_null() { -1 } else { p.offset_from(b) };
    prop_assert_eq!(fl(pd::freelist, pb_), fl(*ref_snd_channel_freelist(), cb_));
    prop_assert_eq!(pd::numLoopChannels, ref_numLoopChannels);
    let (pl_, cl_) = (addr_of!(pd::loop_channels) as *const channel_t, addr_of!(ref_loop_channels) as *const channel_t);
    prop_assert_eq!(
        channels_of(&pd::loop_channels[..pd::numLoopChannels as usize], addr_of!(pd::s_knownSfx) as *const sfx_t, pl_),
        channels_of(&ref_loop_channels[..ref_numLoopChannels as usize], addr_of!(ref_s_knownSfx) as *const sfx_t, cl_)
    );
    let ls = std::slice::from_raw_parts(ref_snd_loopSounds(), 1024);
    for i in 0..1024 {
        let mut a = pd::loopSounds[i];
        let mut b = ls[i];
        if !a.sfx.is_null() {
            a.sfx = a.sfx.offset_from(addr_of!(pd::s_knownSfx) as *const sfx_t) as usize as *mut sfx_t;
        }
        if !b.sfx.is_null() {
            b.sfx = b.sfx.offset_from(addr_of!(ref_s_knownSfx) as *const sfx_t) as usize as *mut sfx_t;
        }
        prop_assert_eq!(bytes_of(&a), bytes_of(&b), "loopSounds[{}]", i);
    }
    prop_assert_eq!(
        (pd::s_paintedtime, pd::s_soundtime, pd::s_rawend),
        (ref_s_paintedtime, ref_s_soundtime, ref_s_rawend)
    );
    prop_assert_eq!(bytes_of(&pd::s_rawsamples), bytes_of(&ref_s_rawsamples));
    for k in 0..sounds_len {
        prop_assert_eq!(pd::s_knownSfx[k].lastTimeUsed, ref_s_knownSfx[k].lastTimeUsed);
    }
    let pb = std::slice::from_raw_parts(ref_snd_paintbuffer(), 4096);
    prop_assert_eq!(bytes_of(&px::paintbuffer), bytes_of(&*(pb.as_ptr() as *const [portable_samplepair_t; 4096])));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 120, ..ProptestConfig::default() })]

    #[test]
    fn sound_system(seed in any::<u64>(), lens in prop::collection::vec(1i32..6000, 1..9),
                    ops in prop::collection::vec(op(), 1..30), stereo in any::<bool>(), show in prop_oneof![Just("0"), Just("1")]) {
        let _g = setup();
        snd_setup();
        unsafe {
            let sounds: Vec<Sound> = lens.iter().enumerate().map(|(k, &l)| make_sound(seed ^ k as u64, l, 0)).collect();
            start_both(&sounds, show);
            let dsamples = 16384;
            let mut buf_p = vec![0u8; dsamples * 2];
            let mut buf_c = vec![0u8; dsamples * 2];
            let ch = if stereo { 2 } else { 1 };
            pd::dma = dma_t { channels: ch, samples: dsamples as i32, submission_chunk: 1, samplebits: 16, speed: 22050, buffer: buf_p.as_mut_ptr() };
            ref_dma = dma_t { channels: ch, samples: dsamples as i32, submission_chunk: 1, samplebits: 16, speed: 22050, buffer: buf_c.as_mut_ptr() };
            pd::s_paintedtime = 0;
            ref_s_paintedtime = 0;
            pd::s_soundtime = 0;
            ref_s_soundtime = 0;
            let mut msec = 1000;
            let mut dmapos = 0;
            let n = sounds.len() as i32;
            for o in &ops {
                set_msec(msec);
                match o {
                    Op::Start(origin, e, c, s) => {
                        let s = if *s >= n { n - 1 } else { *s };
                        let mut o1 = origin.unwrap_or([0.0; 3]);
                        let mut o2 = o1;
                        let p1 = if origin.is_some() { o1.as_mut_ptr() } else { null_mut() };
                        let p2 = if origin.is_some() { o2.as_mut_ptr() } else { null_mut() };
                        pd::S_StartSound(p1, *e, *c, s);
                        let la = take_log();
                        ref_S_StartSound(p2, *e, *c, s);
                        prop_assert_eq!(la, take_log());
                    }
                    Op::Loop(e, origin, vel, s, real) => {
                        let s = s % n;
                        if *real {
                            pd::S_AddRealLoopingSound(*e, origin.as_ptr(), vel.as_ptr(), s);
                            ref_S_AddRealLoopingSound(*e, origin.as_ptr(), vel.as_ptr(), s);
                        } else {
                            pd::S_AddLoopingSound(*e, origin.as_ptr(), vel.as_ptr(), s);
                            ref_S_AddLoopingSound(*e, origin.as_ptr(), vel.as_ptr(), s);
                        }
                    }
                    Op::StopLoop(e) => {
                        pd::S_StopLoopingSound(*e);
                        ref_S_StopLoopingSound(*e);
                    }
                    Op::ClearLoops(k) => {
                        pd::S_ClearLoopingSounds(*k as c_int);
                        ref_S_ClearLoopingSounds(*k as c_int);
                    }
                    Op::EntityPos(e, origin) => {
                        pd::S_UpdateEntityPosition(*e, origin.as_ptr());
                        ref_S_UpdateEntityPosition(*e, origin.as_ptr());
                    }
                    Op::Respatialize(e, head, angles) => {
                        let mut axis = [[0f32; 3]; 3];
                        q3shared::q_math::AnglesToAxis(angles.as_ptr(), axis.as_mut_ptr());
                        let mut axis2 = axis;
                        pd::S_Respatialize(*e, head.as_ptr(), axis.as_mut_ptr(), 0);
                        ref_S_Respatialize(*e, head.as_ptr(), axis2.as_mut_ptr(), 0);
                    }
                    Op::Raw(nsamp, rate, width, chans, s, vol) => {
                        let mut r = Rng(*s);
                        let data: Vec<u8> = (0..(*nsamp * width * chans) as usize + 8).map(|_| r.next() as u8).collect();
                        pd::S_RawSamples(*nsamp, *rate, *width, *chans, data.as_ptr(), *vol);
                        let la = take_log();
                        ref_S_RawSamples(*nsamp, *rate, *width, *chans, data.as_ptr(), *vol);
                        prop_assert_eq!(la, take_log());
                    }
                    Op::Update(ms, pos) => {
                        msec += ms;
                        dmapos = (dmapos + pos * ch) % dsamples as i32;
                        set_msec(msec);
                        q3ref_client::shim_dma_pos = dmapos;
                        pd::S_Update();
                        let la = take_log();
                        ref_S_Update();
                        prop_assert_eq!(la, take_log());
                    }
                    Op::Frame => {
                        q3cl::cl_main::cls.framecount += 1;
                        ref_cls.framecount += 1;
                    }
                }
                compare_system(sounds.len())?;
            }
            prop_assert_eq!(&buf_p, &buf_c);
            pd::dma.buffer = null_mut();
            ref_dma.buffer = null_mut();
            pd::s_soundStarted = 0;
            *ref_snd_started() = 0;
        }
    }
}

#[test]
fn hash_names() {
    let _g = setup();
    let names = ["sound/feedback/hit.wav", "SOUND\\Weapons\\rocket.WAV", "a.b.c", "\u{e9}t\u{e9}", "x", "*falling1.wav"];
    for n in names {
        let c = CString::new(n).unwrap();
        unsafe {
            assert_eq!(pd::S_HashSFXName(c.as_ptr()), ref_snd_HashSFXName(c.as_ptr()), "{n}");
        }
    }
    let mut r = Rng(7);
    for _ in 0..2000 {
        let len = (r.next() % 63) as usize + 1;
        let s: Vec<u8> = (0..len).map(|_| (r.next() % 255 + 1) as u8).collect();
        let c = CString::new(s).unwrap();
        unsafe {
            assert_eq!(pd::S_HashSFXName(c.as_ptr()), ref_snd_HashSFXName(c.as_ptr()));
        }
    }
}

#[test]
fn info_and_list() {
    let _g = setup();
    snd_setup();
    unsafe {
        let sounds: Vec<Sound> = (0..3).map(|k| make_sound(k, 100 + k as i32 * 1000, 0)).collect();
        start_both(&sounds, "0");
        pd::dma = dma_t { channels: 2, samples: 16384, submission_chunk: 1, samplebits: 16, speed: 22050, buffer: 0x1234_5678_9abc as *mut u8 };
        ref_dma = pd::dma;
        pd::S_SoundInfo_f();
        pd::S_SoundList_f();
        let a = take_log();
        ref_S_SoundInfo_f();
        ref_S_SoundList_f();
        let b = take_log();
        assert_eq!(a, b);
        pd::s_soundStarted = 0;
        *ref_snd_started() = 0;
        pd::dma.buffer = null_mut();
        ref_dma.buffer = null_mut();
    }
}

#[test]
fn _keep_linked() {
    // the shim's object is pulled in by this reference
    let _ = q3ref_client::take_log as fn() -> String;
    let _ = c_void::from;
}
