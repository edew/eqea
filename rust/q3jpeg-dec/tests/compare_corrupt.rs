//! Corrupt and truncated JPEGs against the original jpeg-6: game JPEGs with
//! a few random mutations (truncation, changed bytes, flipped bits, markers
//! put in, bytes cut out or repeated). Where jpeg-6 fails, q3jpeg-dec must
//! fail with the same message; where jpeg-6 decodes (recovering from the
//! damage, with a warning), q3jpeg-dec must give the same pixels and the
//! same first warning.
//!
//! Both read the mutated file followed by EOI markers (the C would read
//! whatever memory follows the buffer). Inputs that reach the places where
//! the C's behaviour is undefined (over-subscribed Huffman tables, DC
//! categories above 15, scans whose components are out of frame order: see
//! q3jpeg-dec's lib.rs) are skipped and counted. PROPTEST_RNG_SEED fixes
//! the seed.

mod common;
use common::*;
use proptest::prelude::*;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Small game JPEGs (the debug build decodes each three times per case),
/// and JPEGs with restart intervals
fn samples() -> &'static Vec<Vec<u8>> {
    static S: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    S.get_or_init(|| {
        let Some(files) = game_jpegs() else { return Vec::new() };
        let mut v: Vec<Vec<u8>> = files.into_iter().map(|(_, d)| d).filter(|d| d.len() < 12 * 1024).collect();
        v.sort_by_key(|d| d.len());
        // spread over the sizes
        let step = (v.len() / 40).max(1);
        let mut v: Vec<Vec<u8>> = v.into_iter().step_by(step).collect();
        // and a few with restart markers (no small game JPEG has them)
        v.extend([1, 2, 5].map(restarts));
        v
    })
}

#[derive(Debug, Clone)]
enum Mutation {
    Truncate(usize),
    Set(usize, u8),
    Flip(usize, u8),
    Marker(usize, u8),
    Cut(usize, usize),
    Repeat(usize, usize),
}

fn mutation() -> impl Strategy<Value = Mutation> {
    prop_oneof![
        any::<usize>().prop_map(Mutation::Truncate),
        (any::<usize>(), any::<u8>()).prop_map(|(a, b)| Mutation::Set(a, b)),
        (any::<usize>(), 0u8..8).prop_map(|(a, b)| Mutation::Flip(a, b)),
        (any::<usize>(), any::<u8>()).prop_map(|(a, b)| Mutation::Marker(a, b)),
        (any::<usize>(), 1usize..64).prop_map(|(a, b)| Mutation::Cut(a, b)),
        (any::<usize>(), 1usize..64).prop_map(|(a, b)| Mutation::Repeat(a, b)),
    ]
}

/// Headers are where most of the interesting errors are: positions are
/// biased to the first 700 bytes half the time
fn apply(d: &mut Vec<u8>, m: &Mutation) {
    if d.is_empty() {
        return;
    }
    let pos = |p: usize, len: usize| if p.is_multiple_of(2) { (p / 2) % len.min(700) } else { (p / 2) % len };
    match *m {
        Mutation::Truncate(p) => {
            let at = pos(p, d.len());
            d.truncate(at);
        }
        Mutation::Set(p, b) => {
            let at = pos(p, d.len());
            d[at] = b;
        }
        Mutation::Flip(p, bit) => {
            let at = pos(p, d.len());
            d[at] ^= 1 << bit;
        }
        Mutation::Marker(p, b) => {
            let at = pos(p, d.len());
            d.insert(at, b);
            d.insert(at, 0xFF);
        }
        Mutation::Cut(p, n) => {
            let at = pos(p, d.len());
            let end = (at + n).min(d.len());
            d.drain(at..end);
        }
        Mutation::Repeat(p, n) => {
            let at = pos(p, d.len());
            let end = (at + n).min(d.len());
            let s = d[at..end].to_vec();
            d.splice(at..at, s);
        }
    }
}

/// Whether the C's behaviour on these bytes may be undefined (see the
/// module doc). Conservative: looks at every FF C4 (DHT) and FF DA (SOS)
/// anywhere in the bytes, plus the frame header's component order.
pub fn reaches_c_ub(d: &[u8]) -> bool {
    let mut frame_ids: Vec<u8> = Vec::new();
    let mut i = 0;
    while i + 4 <= d.len() {
        if d[i] != 0xFF {
            i += 1;
            continue;
        }
        let m = d[i + 1];
        let len = u16::from_be_bytes([d[i + 2], d[i + 3]]) as usize;
        let start = (i + 4).min(d.len());
        let seg = &d[start..(i + 2 + len).clamp(start, d.len())];
        match m {
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                frame_ids.clear();
                if seg.len() >= 6 {
                    let n = seg[5] as usize;
                    for c in 0..n {
                        if let Some(&id) = seg.get(6 + 3 * c) {
                            frame_ids.push(id);
                        }
                    }
                }
            }
            0xC4 => {
                // every table in the segment (and anything the reader might
                // take for one)
                let mut s = seg;
                while s.len() >= 17 {
                    let dc = s[0] & 0x10 == 0;
                    let bits = &s[1..17];
                    let count: usize = bits.iter().map(|&b| b as usize).sum();
                    let mut code: u64 = 0;
                    for (l, &b) in bits.iter().enumerate() {
                        code += b as u64;
                        if code > (1u64 << (l + 1)) {
                            return true;
                        }
                        code <<= 1;
                    }
                    let vals = &s[17..(17 + count).min(s.len())];
                    if dc && vals.iter().any(|&v| v > 15) {
                        return true;
                    }
                    s = &s[(17 + count).min(s.len())..];
                }
            }
            0xDA => {
                if let Some(&n) = seg.first() {
                    let ids: Vec<u8> = (0..n as usize).filter_map(|c| seg.get(1 + 2 * c).copied()).collect();
                    let pos: Vec<Option<usize>> = ids.iter().map(|id| frame_ids.iter().position(|f| f == id)).collect();
                    // the decoder writes the scan's ci'th component into
                    // plane ci: any reordering or repeat is suspect
                    if pos.iter().enumerate().any(|(k, p)| *p != Some(k)) {
                        return true;
                    }
                }
            }
            _ => {}
        }
        i += 2;
    }
    false
}

/// A 128x48 picture as jpeg-6 encodes it (SaveJPG's settings) with a
/// restart marker every `interval` MCUs
fn restarts(interval: i32) -> Vec<u8> {
    let p = q3ref_jpeg::jt_cparams { width: 128, height: 48, quality: 90, restart_interval: interval, ..Default::default() };
    c_encode(&p, &image(128, 48, 4, 3, interval as u64)).expect("encode")
}

/// Every restart marker of a file changed to each other RSTn, removed,
/// doubled, and preceded by damaged data: jpeg-6's resynchronisation
/// (jpeg_resync_to_restart) and its count of extraneous bytes
#[test]
fn damaged_restart_markers() {
    let mut n = 0;
    let mut warned = 0;
    for interval in [1, 3] {
        let d = restarts(interval);
        let rst: Vec<usize> = (0..d.len() - 1).filter(|&i| d[i] == 0xFF && (0xD0..=0xD7).contains(&d[i + 1])).collect();
        assert!(rst.len() >= 5, "{} restart markers", rst.len());
        let mut cases: Vec<Vec<u8>> = Vec::new();
        for &at in &rst {
            for m in 0xD0..=0xD7u8 {
                let mut v = d.clone();
                v[at + 1] = m;
                cases.push(v);
            }
            let mut v = d.clone();
            v.drain(at..at + 2);
            cases.push(v);
            let mut v = d.clone();
            v.splice(at..at, [0xFF, d[at + 1]]);
            cases.push(v);
            for back in [1, 3, 9] {
                let mut v = d.clone();
                if at >= back {
                    v[at - back] ^= 0x5A;
                    cases.push(v);
                }
            }
        }
        // two markers swapped
        for w in rst.windows(2) {
            let mut v = d.clone();
            v.swap(w[0] + 1, w[1] + 1);
            cases.push(v);
        }
        for (i, v) in cases.iter().enumerate() {
            n += 1;
            match compare(v) {
                Ok(Out::Image { warning: Some(_), .. }) => warned += 1,
                Ok(_) => {}
                Err(e) => panic!("interval {interval}, case {i}: {e}"),
            }
        }
    }
    eprintln!("{n} cases, {warned} decoded with a warning");
    assert!(warned * 2 > n);
}

static CASES: AtomicUsize = AtomicUsize::new(0);
static SKIPPED: AtomicUsize = AtomicUsize::new(0);

proptest! {
    #![proptest_config(ProptestConfig { cases: std::env::var("PROPTEST_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(4000), max_shrink_iters: 200, ..ProptestConfig::default() })]

    #[test]
    fn mutated_game_jpegs(pick in any::<usize>(), ms in prop::collection::vec(mutation(), 1..4)) {
        let s = samples();
        if s.is_empty() {
            return Ok(());
        }
        let mut d = s[pick % s.len()].clone();
        for m in &ms {
            apply(&mut d, m);
        }
        CASES.fetch_add(1, Ordering::Relaxed);
        if reaches_c_ub(&d) {
            // the C's behaviour is undefined: q3jpeg-dec must just not panic
            SKIPPED.fetch_add(1, Ordering::Relaxed);
            let _ = rust_decode(&d);
            return Ok(());
        }
        if let Err(e) = compare(&d) {
            prop_assert!(false, "{e}");
        }
    }
}

/// Every truncation point of two small files, and every single-byte
/// change of the first 300 bytes of one to 0x00, 0xFF and 0x7F
#[test]
fn every_truncation_and_header_byte() {
    let s = samples();
    if s.is_empty() {
        return;
    }
    let mut n = 0;
    let mut skipped = 0;
    let mut warned = 0;
    for d in [&s[0], &s[s.len() / 3]] {
        for at in 0..d.len() {
            n += 1;
            match compare(&d[..at]) {
                Ok(Out::Image { warning: Some(_), .. }) => warned += 1,
                Ok(_) => {}
                Err(e) => panic!("truncated at {at} of {}: {e}", d.len()),
            }
        }
    }
    let d = &s[1];
    for at in 0..d.len().min(300) {
        for b in [0x00u8, 0xFF, 0x7F] {
            let mut m = d.clone();
            m[at] = b;
            n += 1;
            if reaches_c_ub(&m) {
                skipped += 1;
                let _ = rust_decode(&m);
                continue;
            }
            match compare(&m) {
                Ok(Out::Image { warning: Some(_), .. }) => warned += 1,
                Ok(_) => {}
                Err(e) => panic!("byte {at} = {b:#x}: {e}"),
            }
        }
    }
    eprintln!("{n} cases, {skipped} skipped (C undefined), {warned} decoded with a warning");
    assert!(skipped * 4 < n, "too many skipped: {skipped} of {n}");
    assert!(warned > 100, "expected the recovering decodes to be exercised");
}
