//! q3jpeg-dec against the original jpeg-6 (crate q3ref-jpeg, through
//! tr_image.c's LoadJPG): every JPEG the game ships must decode to the same
//! pixels with the same warnings, and so must JPEGs jpeg-6's own encoder
//! makes with every option a sequential JPEG can carry (sampling factors,
//! restart intervals, 16-bit quantization tables, optimized Huffman tables,
//! grayscale, odd sizes); where jpeg-6 fails, q3jpeg-dec fails with its
//! message. PROPTEST_RNG_SEED fixes the seed.

mod common;
use common::*;
use proptest::prelude::*;
use q3ref_jpeg::jt_cparams;

#[test]
fn every_game_jpeg() {
    let Some(files) = game_jpegs() else { return };
    let bad = std::sync::Mutex::new(Vec::new());
    let n = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for t in 0..4 {
            let (files, bad, n) = (&files, &bad, &n);
            sc.spawn(move || {
                for (name, data) in files.iter().skip(t).step_by(4) {
                    match compare(data) {
                        Ok(Out::Image { warning: None, .. }) => {
                            n.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                        Ok(o) => bad.lock().unwrap().push(format!("{name}: not a clean decode: {o:?}")),
                        Err(e) => bad.lock().unwrap().push(format!("{name}: {e}")),
                    }
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    let n = n.into_inner();
    eprintln!("{n} of {} game JPEGs identical", files.len());
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
    if q3testkit::paks::missionpack().is_some() {
        assert!(n >= 1132, "expected the 1132 JPEGs of baseq3 and missionpack, found {n}");
    }
}

/// The cases that are not JPEG at all, or stop early
#[test]
fn not_jpeg() {
    let cases: Vec<Vec<u8>> = vec![
        vec![],
        vec![0xFF],
        vec![0xFF, 0xD8],
        vec![0xFF, 0xD8, 0xFF, 0xD9],
        b"GIF89a....".to_vec(),
        vec![0xFF, 0xD8, 0xFF, 0xFE, 0x00, 0x04, b'h', b'i', 0xFF, 0xD9],
        vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0xFF, 0xD9],
        vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 8, 0, 0, 0, 0, 1, 1, 0x11, 0],
        vec![0xFF, 0xD8, 0xFF, 0xC2, 0x00, 0x0B, 8, 0, 8, 0, 8, 1, 1, 0x11, 0],
        vec![0xFF, 0xD8, 0xFF, 0xC9, 0x00, 0x0B, 8, 0, 8, 0, 8, 1, 1, 0x11, 0],
        vec![0xFF, 0xD8, 0xFF, 0xC3, 0x00, 0x0B, 8, 0, 8, 0, 8, 1, 1, 0x11, 0],
        vec![0xFF, 0xD8, 0xFF, 0xDD, 0x00, 0x04, 0x00, 0x10, 0xFF, 0xD9],
        vec![0xFF, 0xD8, 0xFF, 0xF0, 0x00, 0x04, 0x00, 0x10, 0xFF, 0xD9],
        vec![0xFF, 0xD8, 0xFF, 0xD8],
        vec![0xFF, 0xD8, 0xFF, 0xDA, 0x00, 0x08, 1, 1, 0, 0, 63, 0],
    ];
    for (i, c) in cases.iter().enumerate() {
        match compare(c) {
            Ok(Out::Error(_)) => {}
            Ok(o) => panic!("case {i}: decoded: {o:?}"),
            Err(e) => panic!("case {i}: {e}"),
        }
    }
}

/// One encoder parameter set: (in colour space, components, JPEG colour
/// space); -1 is the default
const SPACES: &[(i32, i32, i32)] = &[
    (2, 4, -1), // RGB (RGBX) to YCbCr, SaveJPG's
    (2, 4, 1),  // RGB to grayscale
    (1, 1, -1), // grayscale
    (3, 3, -1), // YCbCr
    (2, 4, 2),  // kept as RGB: jpeg-6 cannot decode it to RGB
    (4, 4, -1), // CMYK: jpeg-6 decodes it, q3jpeg-dec does not (see below)
];

/// What jpeg-6 decodes and q3jpeg-dec refuses on purpose (lib.rs): CMYK
/// and YCCK, and 2-component JPEGs
fn documented(c: &Out, r: &Out) -> bool {
    matches!((c, r), (Out::Image { .. }, Out::Error(m)) if m.starts_with("Unsupported JPEG: CMYK") || m.starts_with("Unsupported JPEG: 2 color"))
}

fn params() -> impl Strategy<Value = (jt_cparams, u32, u64)> {
    (
        (1i32..80, 1i32..80, 0usize..SPACES.len(), 0i32..=100, 0i32..2, 0i32..4),
        (0i32..2, 0i32..2, prop_oneof![Just(-1), 0i32..60], prop_oneof![3 => Just(-1), 1 => 0i32..4]),
        (prop::array::uniform4(1i32..5), prop::array::uniform4(1i32..5), 0i32..4, 0i32..3, 0i32..4),
        (0u32..4, any::<u64>()),
    )
        .prop_map(|(a, b, c, (kind, seed))| {
            let (w, h, sp, quality, force_baseline, big) = a;
            let (optimize, progressive, smoothing, restart) = b;
            let (hs, vs, samp, markers, size) = c;
            let (in_cs, comps, jcs) = SPACES[sp];
            // now and then a bigger picture, or a thin one
            let (w, h) = match size {
                0 => (w * 5, h * 3),
                1 => (w, 1 + h % 3),
                _ => (w, h),
            };
            let p = jt_cparams {
                width: w,
                height: h,
                input_components: comps,
                in_color_space: in_cs,
                // quality and big: 16-bit quantization tables (SOF1) when
                // not limited to baseline
                quality: if big == 0 { quality / 20 } else { quality },
                force_baseline,
                jpeg_color_space: jcs,
                optimize_coding: optimize,
                smoothing_factor: smoothing,
                // a restart interval in MCUs or in MCU rows
                restart_interval: if restart > 0 { restart } else { -1 },
                restart_in_rows: if restart == 0 { 1 } else { -1 },
                progressive: (progressive == 1 && sp == 0) as i32,
                // the encoder's default (2x2, 1x1, 1x1) half the time,
                // otherwise any factors 1..4 (some the decoder refuses)
                h_samp: if samp < 2 { [0; 4] } else { hs },
                v_samp: if samp < 2 { [0; 4] } else { vs },
                write_JFIF_header: if markers == 1 { 0 } else { -1 },
                write_Adobe_marker: if markers == 2 { 1 } else { -1 },
                ..Default::default()
            };
            (p, kind, seed)
        })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: std::env::var("PROPTEST_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(1000), max_shrink_iters: 200, ..ProptestConfig::default() })]

    #[test]
    fn encoded_by_jpeg6((p, kind, seed) in params()) {
        let img = image(p.width as usize, p.height as usize, p.input_components as usize, kind, seed);
        let Some(jpeg) = c_encode(&p, &img) else { return Ok(()) };
        let c = c_decode(&jpeg);
        let r = rust_decode(&jpeg);
        if let Some(d) = diff(&c, &r) {
            prop_assert!(documented(&c, &r), "{d}\n{p:?}");
        }
    }
}

/// Every sampling factor combination for three components on a few sizes
/// (the upsamplers: fancy h2v1 and h2v2 and their plain forms for narrow
/// components, integral factors; the encoder refuses fractional ones)
#[test]
fn sampling_factors() {
    let mut n = [0usize; 2];
    let mut bad = Vec::new();
    for (w, h) in [(1, 1), (3, 2), (17, 9), (33, 47), (64, 16)] {
        for f in 0..16 * 16 * 16 {
            let (a, b, c) = (f % 16, f / 16 % 16, f / 256);
            let hs = [1 + a % 4, 1 + b % 4, 1 + c % 4, 0];
            let vs = [1 + a / 4, 1 + b / 4, 1 + c / 4, 0];
            let p = jt_cparams { width: w, height: h, h_samp: hs, v_samp: vs, quality: 75, ..Default::default() };
            let img = image(w as usize, h as usize, 4, f as u32 % 4, f as u64);
            let Some(jpeg) = c_encode(&p, &img) else { continue };
            match compare(&jpeg) {
                Ok(o) => n[o.is_error() as usize] += 1,
                Err(e) => bad.push(format!("{w}x{h} {hs:?} {vs:?}: {e}")),
            }
        }
    }
    eprintln!("{} decoded, {} refused by both", n[0], n[1]);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
    assert!(n[0] > 1000);
}

/// The documented difference, pinned: jpeg-6 decodes a CMYK JPEG (LoadJPG
/// then shows C, M and Y as red, green and blue), q3jpeg-dec refuses it
#[test]
fn cmyk_refused() {
    let p = jt_cparams { width: 16, height: 8, input_components: 4, in_color_space: 4, ..Default::default() };
    let jpeg = c_encode(&p, &image(16, 8, 4, 1, 5)).unwrap();
    assert!(matches!(c_decode(&jpeg), Out::Image { .. }));
    assert_eq!(rust_decode(&jpeg), Out::Error("Unsupported JPEG: CMYK or YCCK color space".into()));
}
