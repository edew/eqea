//! Property and fuzz tests of the JPEG codec (plain `#[test]`s on q3core's
//! PRNG, no fuzz framework):
//!
//! - round trip: random smooth images, encoded at random sizes (1x1 to 70x70,
//!   all sides odd and even) and qualities, decode to the same size with a
//!   bounded mean error and alpha 255;
//! - robustness: random bytes, random bytes behind a JPEG header, and valid
//!   JPEGs with random bit and byte flips, truncation and extension decode to
//!   `Ok` or `Err`, never panic, within a size limit (`decode_with_limit`).
//!
//! Every failing assertion prints its seed and iteration; `Rng::new(seed)`
//! replays it. Run the long version with
//!
//!     Q3_FUZZ_ITERS=200000 cargo test --release -p q3jpeg --test fuzz_jpeg

use q3core::prng::{guarded, iterations, seed, Rng};
use q3jpeg::{decode_with_limit, encode};

const LIMIT: usize = 1 << 24;

/// A smooth RGBA image: gradients and a few blocks of flat colour.
fn image(r: &mut Rng, w: usize, h: usize) -> Vec<u8> {
    let (fx, fy, fz) = (r.below(6), r.below(6), r.below(6));
    let base = [r.below(256), r.below(256), r.below(256)];
    let mut px = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 4;
            px[o] = ((base[0] + fx * x + fy * y) % 256) as u8;
            px[o + 1] = ((base[1] + fy * x + fz * y) % 256) as u8;
            px[o + 2] = ((base[2] + fz * x + fx * y) % 256) as u8;
        }
    }
    px
}

#[test]
fn encode_decode_roundtrip() {
    let n = iterations(300);
    for i in 0..n {
        let s = seed(0x19e6, i);
        let mut r = Rng::new(s);
        let (w, h) = (1 + r.below(70), 1 + r.below(70));
        let quality = 50 + r.below(51) as i32;
        let px = image(&mut r, w, h);
        let jpg = encode(&px, w as u32, h as u32, quality);
        let img = decode_with_limit(&jpg, LIMIT).unwrap_or_else(|e| panic!("seed={s:#x} iter={i}: {e} ({w}x{h})"));
        assert_eq!((img.width as usize, img.height as usize), (w, h), "seed={s:#x} iter={i}");
        assert_eq!(img.rgba.len(), w * h * 4, "seed={s:#x} iter={i}");
        assert!(img.rgba.chunks_exact(4).all(|p| p[3] == 255), "seed={s:#x} iter={i}: alpha");
        // lossy: the mean error stays small on smooth images (wraparound
        // edges of the gradients are hard, so allow some)
        let err: usize = px
            .chunks_exact(4)
            .zip(img.rgba.chunks_exact(4))
            .map(|(a, b)| (0..3).map(|k| (a[k] as i32 - b[k] as i32).unsigned_abs() as usize).sum::<usize>())
            .sum();
        let mean = err as f64 / (w * h * 3) as f64;
        let bound = if w * h >= 400 { 40.0 } else { 100.0 }; // tiny images are all edge
        assert!(mean < bound, "seed={s:#x} iter={i}: mean error {mean} ({w}x{h} q{quality})");
    }
}

#[test]
fn flat_images_roundtrip_closely() {
    let n = iterations(100);
    for i in 0..n {
        let s = seed(0x19e7, i);
        let mut r = Rng::new(s);
        let (w, h) = (1 + r.below(40), 1 + r.below(40));
        let c = [r.below(256) as u8, r.below(256) as u8, r.below(256) as u8, 255];
        let px: Vec<u8> = (0..w * h).flat_map(|_| c).collect();
        let jpg = encode(&px, w as u32, h as u32, 95);
        let img = decode_with_limit(&jpg, LIMIT).unwrap();
        for p in img.rgba.chunks_exact(4) {
            for k in 0..3 {
                assert!((p[k] as i32 - c[k] as i32).abs() <= 6, "seed={s:#x} iter={i}: {p:?} vs {c:?}");
            }
        }
    }
}

fn sample_jpegs() -> Vec<Vec<u8>> {
    let mut r = Rng::new(99);
    [(1, 1), (8, 8), (17, 9), (40, 33), (64, 64)]
        .iter()
        .map(|&(w, h)| {
            let px = image(&mut r, w, h);
            encode(&px, w as u32, h as u32, 75)
        })
        .collect()
}

#[test]
fn decode_random_bytes() {
    let n = iterations(5000);
    for i in 0..n {
        let s = seed(0x19e8, i);
        let mut r = Rng::new(s);
        let len = r.below(300);
        let mut data = r.bytes(len);
        match r.below(3) {
            0 => {}
            1 if len >= 2 => data[..2].copy_from_slice(&[0xff, 0xd8]),
            _ => {
                // behind a plausible start of image
                let mut v = vec![0xff, 0xd8];
                v.extend(data);
                data = v;
            }
        }
        guarded(s, i, || {
            let _ = decode_with_limit(&data, LIMIT);
        });
    }
}

#[test]
fn decode_mutated_jpegs() {
    let samples = sample_jpegs();
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0x19e9, i);
        let mut r = Rng::new(s);
        let k = r.below(samples.len());
        let bad = r.mutate(&samples[k]);
        guarded(s, i, || {
            if let Ok(img) = decode_with_limit(&bad, LIMIT) {
                assert_eq!(img.rgba.len(), img.width as usize * img.height as usize * 4);
                assert!(img.rgba.len() <= LIMIT);
            }
        });
    }
}

/// Mutations of the header's numbers (sizes, sampling factors, table
/// selectors, counts), where the interesting failures are.
#[test]
fn decode_jpegs_with_hostile_header_bytes() {
    let samples = sample_jpegs();
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0x19ea, i);
        let mut r = Rng::new(s);
        let mut bad = samples[r.below(samples.len())].clone();
        let head = bad.len().min(700);
        for _ in 0..1 + r.below(3) {
            let at = r.below(head);
            bad[at] = *r.pick(&[0, 1, 2, 3, 4, 0x0f, 0x10, 0x11, 0x12, 0x21, 0x22, 0x41, 0x7f, 0x80, 0xff, 0xfe]);
        }
        guarded(s, i, || {
            let _ = decode_with_limit(&bad, LIMIT);
        });
    }
}

#[test]
fn size_limit_is_respected() {
    let mut r = Rng::new(1);
    let px = image(&mut r, 64, 64);
    let jpg = encode(&px, 64, 64, 80);
    assert!(decode_with_limit(&jpg, 64 * 64 * 4 - 1).is_err());
    assert!(decode_with_limit(&jpg, 64 * 64 * 4).is_ok());
    // a header claiming 65535x65535 is refused before any allocation
    let mut huge = jpg.clone();
    if let Some(p) = huge.windows(2).position(|w| w == [0xff, 0xc0]) {
        huge[p + 5..p + 9].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
    }
    assert!(decode_with_limit(&huge, LIMIT).is_err());
}
