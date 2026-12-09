//! Encoding against the original jpeg-6: tr_image.c's SaveJPG (RGBX input,
//! bottom-up rows) at every quality on generated and real images, and the
//! options SaveJPG leaves alone (grayscale and 3-component input, other
//! JPEG colour spaces, 16-bit quantization tables, optimized and
//! progressive Huffman coding, input smoothing, restarts, sampling factors,
//! markers, tables-only and abbreviated output, stdio output). The output bytes, messages, allocations and cinfo
//! fields must be identical. PROPTEST_RNG_SEED fixes the seed.

mod common;
use common::*;
use proptest::prelude::*;
use q3ref_jpeg::jt_cparams;

fn out_size(w: i32, h: i32, comps: i32) -> i32 {
    w * h * comps * 6 + 64 * 1024
}

/// Encodes through both
fn check(p: &jt_cparams, img: &[u8]) -> Result<(), String> {
    compare_encode(p, img).map(|_| ())
}

/// SaveJPG at every quality on a few generated images
#[test]
fn save_jpg_every_quality() {
    let mut bad = Vec::new();
    for q in 0..=100 {
        let (w, h) = (17 + q % 23, 9 + q % 31);
        let img = image(w as usize, h as usize, 4, (q % 4) as u32, q as u64 * 7919 + 1);
        let p = jt_cparams { width: w, height: h, quality: q, out_size: out_size(w, h, 4), ..Default::default() };
        if let Err(e) = check(&p, &img) {
            bad.push(format!("quality {q}: {e}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// SaveJPG of real images: game JPEGs decoded by the oracle, encoded again
/// at several qualities
#[test]
fn save_jpg_game_images() {
    let Some(files) = game_jpegs() else { return };
    let mut files: Vec<_> = files.into_iter().step_by(37).collect();
    files.sort_by_key(|(_, d)| d.len());
    files.truncate(24);
    let mut bad = Vec::new();
    for (name, data) in &files {
        let Some((w, h, pic)) = ref_decode(data) else { continue };
        for q in [10, 50, 75, 90, 95, 100] {
            let p = jt_cparams {
                width: w,
                height: h,
                quality: q,
                out_size: out_size(w, h, 4),
                ..Default::default()
            };
            if let Err(e) = compare_encode(&p, &pic) {
                bad.push(format!("{name} q{q}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// SaveJPG's parameters: the size, the quality, and what only the driver
/// or the error manager sees (rows per call, row order, trace level)
fn params() -> impl Strategy<Value = jt_cparams> {
    (1i32..200, 1i32..120, 0i32..=100, 1i32..20, 0i32..2, prop_oneof![3 => Just(-1), 1 => 0i32..4]).prop_map(
        |(w, h, quality, lines, bottom_up, trace)| jt_cparams {
            width: w,
            height: h,
            quality,
            lines_per_call: lines,
            bottom_up,
            trace_level: trace,
            out_size: out_size(w, h, 4),
            ..Default::default()
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: std::env::var("PROPTEST_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(400), max_shrink_iters: 200, ..ProptestConfig::default() })]

    #[test]
    fn save_jpg_params(p in params(), kind in 0u32..4, seed in any::<u64>()) {
        let img = image(p.width as usize, p.height as usize, p.input_components as usize, kind, seed);
        if let Err(e) = check(&p, &img) {
            prop_assert!(false, "{e}\n{p:?}");
        }
    }
}

/// The sizes the encoder refuses
#[test]
fn bad_sizes() {
    let (w, h) = (40, 24);
    let img = image(w, h, 4, 3, 99);
    let base = jt_cparams { width: w as i32, height: h as i32, out_size: out_size(w as i32, h as i32, 4), ..Default::default() };
    let cases = vec![
        ("zero size", jt_cparams { width: 0, ..base }),
        ("zero height", jt_cparams { height: 0, ..base }),
        ("huge", jt_cparams { width: 70000, ..base }),
    ];
    for (n, p) in cases {
        if let Err(e) = compare_encode(&p, &img) {
            panic!("{n}: {e}");
        }
    }
}
