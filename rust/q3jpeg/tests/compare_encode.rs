//! Encoding against the original jpeg-6: tr_image.c's SaveJPG (RGBX input,
//! bottom-up rows) at every quality on generated and real images, and the
//! options SaveJPG leaves alone (grayscale and 3-component input, other
//! JPEG colour spaces, 16-bit quantization tables, optimized and
//! progressive Huffman coding, input smoothing, restarts, sampling factors,
//! markers, tables-only and abbreviated output, stdio output, transcoding
//! from coefficients). The output bytes, messages, allocations and cinfo
//! fields must be identical; then each output is decoded by both, which
//! covers the decoder's upsamplers and colour converters for every
//! sampling and colour space. PROPTEST_RNG_SEED fixes the seed.

mod common;
use common::*;
use proptest::prelude::*;
use q3ref_jpeg::{jt_cparams, jt_dparams};

fn out_size(w: i32, h: i32, comps: i32) -> i32 {
    w * h * comps * 6 + 64 * 1024
}

/// Encodes through both, then decodes the result through both
fn check(p: &jt_cparams, img: &[u8]) -> Result<(), String> {
    let a = compare_encode(p, img)?;
    if a.error == 0 && !a.out.is_empty() && p.tables_only == 0 && p.suppress_tables == 0 {
        for d in [
            jt_dparams::default(),
            jt_dparams { do_fancy_upsampling: 0, ..Default::default() },
            jt_dparams { out_color_space: 1, ..Default::default() },
        ] {
            compare_decode(&a.out, &d).map_err(|e| format!("decoding the output: {e}"))?;
        }
    }
    Ok(())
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
    for (i, (name, data)) in files.iter().enumerate() {
        let dec = decode(Side::Ref, data, &jt_dparams::default());
        if dec.error != 0 || dec.dims.2 != 4 {
            continue;
        }
        let (w, h, _) = dec.dims;
        for q in [10, 50, 75, 90, 95, 100] {
            let p = jt_cparams {
                width: w,
                height: h,
                quality: q,
                optimize_coding: (i % 3 == 0) as i32,
                out_size: out_size(w, h, 4),
                ..Default::default()
            };
            if let Err(e) = compare_encode(&p, &dec.pic) {
                bad.push(format!("{name} q{q}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// in colour space, components, JPEG colour space (-1: default)
const SPACES: &[(i32, i32, i32)] = &[
    (2, 4, -1), // RGB (RGBX), SaveJPG's
    (2, 4, 3),
    (2, 4, 1),  // RGB to grayscale
    (2, 4, 2),  // RGB kept as RGB
    (1, 1, -1), // grayscale
    (3, 3, -1), // YCbCr in
    (3, 3, 1),
    (4, 4, -1), // CMYK
    (4, 4, 5),  // CMYK to YCCK
    (5, 4, -1), // YCCK
    (0, 3, -1), // unknown
    (0, 2, -1),
    (2, 4, 4),  // RGB to CMYK: not supported
    (1, 1, 3),  // gray to YCbCr: not supported
];

fn params() -> impl Strategy<Value = jt_cparams> {
    (
        (1i32..70, 1i32..70, 0usize..SPACES.len(), -1i32..=100, 0i32..2, -1i32..400),
        (0i32..2, 0i32..2, prop_oneof![Just(-1), 0i32..101], prop_oneof![Just(-1), 0i32..5], prop_oneof![Just(-1), 0i32..3]),
        (prop::array::uniform4(0i32..5), prop::array::uniform4(0i32..5), prop_oneof![Just(-1), 0i32..3]),
        (-1i32..2, -1i32..2, 0i32..3, 1i32..20, 0i32..2, 0i32..2),
    )
        .prop_map(|(a, b, c, d)| {
            let (w, h, sp, quality, force_baseline, linear) = a;
            let (optimize, progressive, smoothing, restart_rows, restart_interval) = b;
            let (hs, vs, dct) = c;
            let (jfif, adobe, density, lines, bottom_up, ccir) = d;
            let (in_cs, comps, jcs) = SPACES[sp];
            jt_cparams {
                width: w,
                height: h,
                input_components: comps,
                in_color_space: in_cs,
                quality,
                force_baseline,
                linear_scale: if linear < 0 || linear > 300 { -1 } else { linear },
                jpeg_color_space: jcs,
                optimize_coding: optimize,
                smoothing_factor: smoothing,
                restart_interval: if restart_interval < 0 { -1 } else { restart_interval * 3 },
                restart_in_rows: restart_rows,
                progressive,
                // mostly the float DCT; sometimes the ones not built
                dct_method: if dct == 2 { -1 } else { dct },
                // sampling factors 0 (default) .. 4, sometimes invalid
                h_samp: if w % 3 == 0 { hs } else { [0; 4] },
                v_samp: if h % 3 == 0 { vs } else { [0; 4] },
                write_JFIF_header: jfif,
                write_Adobe_marker: adobe,
                density_unit: density,
                X_density: if density > 0 { 72 } else { -1 },
                Y_density: if density > 0 { 96 } else { -1 },
                CCIR601_sampling: if ccir == 1 { 1 } else { -1 },
                lines_per_call: lines,
                bottom_up,
                out_size: out_size(w, h, comps),
                ..Default::default()
            }
        })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: std::env::var("PROPTEST_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(400), max_shrink_iters: 200, ..ProptestConfig::default() })]

    #[test]
    fn encode_options(p in params(), kind in 0u32..4, seed in any::<u64>()) {
        let img = image(p.width as usize, p.height as usize, p.input_components as usize, kind, seed);
        if let Err(e) = check(&p, &img) {
            prop_assert!(false, "{e}\n{p:?}");
        }
    }
}

/// Markers, tables-only and abbreviated datastreams, stdio output
#[test]
fn markers_tables_stdio() {
    let (w, h) = (40, 24);
    let img = image(w, h, 4, 3, 99);
    let base = jt_cparams { width: w as i32, height: h as i32, out_size: out_size(w as i32, h as i32, 4), ..Default::default() };
    let comment = b"Quake III Arena screenshot".to_vec();
    let long = vec![0x5Au8; 70000];
    let cases = vec![
        ("comment", jt_cparams { comment: comment.as_ptr(), comment_len: comment.len() as i32, ..base }),
        ("too long marker", jt_cparams { comment: long.as_ptr(), comment_len: long.len() as i32, ..base }),
        ("tables only", jt_cparams { tables_only: 1, ..base }),
        ("abbreviated", jt_cparams { suppress_tables: 1, ..base }),
        ("stdio", jt_cparams { stdio_dest: 1, ..base }),
        ("stdio progressive", jt_cparams { stdio_dest: 1, progressive: 1, ..base }),
        ("zero size", jt_cparams { width: 0, ..base }),
        ("huge", jt_cparams { width: 70000, ..base }),
        ("bad components", jt_cparams { input_components: 0, ..base }),
        ("bad colour space", jt_cparams { in_color_space: 9, ..base }),
    ];
    for (n, p) in cases {
        if let Err(e) = compare_encode(&p, &img) {
            panic!("{n}: {e}");
        }
    }
    // a tables-only stream, decoded with require_image FALSE
    let t = compare_encode(&jt_cparams { tables_only: 1, ..base }, &img).unwrap();
    compare_decode(&t.out, &jt_dparams { require_image: 0, ..Default::default() }).unwrap();
    compare_decode(&t.out, &jt_dparams::default()).unwrap();
}

/// jpeg_copy_critical_parameters and jpeg_write_coefficients (jctrans.c)
/// with the parameters of game JPEGs; jpeg_read_coefficients (jdtrans.c),
/// which this build cannot do
#[test]
fn transcode_game_headers() {
    let Some(files) = game_jpegs() else { return };
    let mut files: Vec<_> = files.into_iter().step_by(53).collect();
    files.sort_by_key(|(_, d)| d.len());
    files.truncate(16);
    for (i, (name, data)) in files.iter().enumerate() {
        for (mode, opt, prog) in [(0, 0, 0), (0, 1, 0), (0, 0, 1), (0, 1, 1), (1, 0, 0)] {
            let a = transcode(false, data, mode, opt, prog, i as u32 * 31 + 7, 4 << 20);
            let b = transcode(true, data, mode, opt, prog, i as u32 * 31 + 7, 4 << 20);
            if let Some(d) = diff_c(&a, &b) {
                panic!("{name} mode {mode} opt {opt} prog {prog}: {d}");
            }
            if mode == 0 && a.error == 0 {
                compare_decode(&a.out, &jt_dparams::default()).unwrap_or_else(|e| panic!("{name}: decoding: {e}"));
            }
        }
    }
}
