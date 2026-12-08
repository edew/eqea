//! Decoding against the original jpeg-6 (crate q3ref-jpeg): every JPEG the
//! game ships, through tr_image.c's LoadJPG, must give the same pixels, the
//! same messages, the same allocations and frees (sizes and order), the
//! same cinfo fields at each stage; and the same again with the options
//! LoadJPG leaves alone (output colour space, plain upsampling, several
//! lines per call, raw data, and those this build leaves out, which must
//! fail the same way), and through the port's bounded source.

mod common;
use common::*;
use q3ref_jpeg::jt_dparams;

/// One option set per test
fn variants() -> Vec<(&'static str, jt_dparams)> {
    let d = jt_dparams::default();
    vec![
        ("gray out", jt_dparams { out_color_space: 1, ..d }),
        ("ycc out", jt_dparams { out_color_space: 3, ..d }),
        ("cmyk out", jt_dparams { out_color_space: 4, ..d }),
        ("plain upsampling", jt_dparams { do_fancy_upsampling: 0, ..d }),
        ("8 lines per call", jt_dparams { lines_per_call: 8, ..d }),
        ("3 lines per call", jt_dparams { lines_per_call: 3, ..d }),
        ("raw data", jt_dparams { raw_data_out: 1, load_jpg: 0, ..d }),
        ("islow dct", jt_dparams { dct_method: 0, ..d }),
        ("ifast dct", jt_dparams { dct_method: 1, ..d }),
        ("scale 1/2", jt_dparams { scale_num: 1, scale_denom: 2, ..d }),
        ("quantize", jt_dparams { quantize_colors: 1, ..d }),
        ("buffered", jt_dparams { buffered_image: 1, ..d }),
        ("trace 3", jt_dparams { trace_level: 3, ..d }),
        ("tables-only ok", jt_dparams { require_image: 0, ..d }),
    ]
}

#[test]
fn game_jpegs_load_jpg() {
    let Some(files) = game_jpegs() else { return };
    // four threads: the debug build of the port is slow
    let bad = std::sync::Mutex::new(Vec::new());
    let n = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for t in 0..4 {
            let (files, bad, n) = (&files, &bad, &n);
            sc.spawn(move || {
                for (name, data) in files.iter().skip(t).step_by(4) {
                    match compare_decode(data, &jt_dparams::default()) {
                        Ok(a) => {
                            if a.error != 0 {
                                bad.lock().unwrap().push(format!("{name}: the oracle failed: {}", a.log));
                            }
                            n.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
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
    assert!(n >= 1132, "expected the 1132 JPEGs of baseq3 pak0 and pak6, found {n}");
}

#[test]
fn game_jpegs_options() {
    let Some(files) = game_jpegs() else { return };
    let mut bad = Vec::new();
    let mut n = 0;
    // every 8th file, smallest first so the debug build stays quick
    let mut files: Vec<_> = files.into_iter().step_by(8).collect();
    files.sort_by_key(|(_, d)| d.len());
    files.truncate(60);
    for (name, data) in &files {
        for (vname, p) in variants() {
            n += 1;
            if let Err(e) = compare_decode(data, &p) {
                bad.push(format!("{name} [{vname}]: {e}"));
            }
        }
    }
    eprintln!("{n} decodes with options");
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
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
        vec![0xFF, 0xD8, 0xFF, 0xDD, 0x00, 0x04, 0x00, 0x10, 0xFF, 0xD9],
    ];
    for (i, c) in cases.iter().enumerate() {
        for p in [jt_dparams::default(), jt_dparams { require_image: 0, ..Default::default() }] {
            if let Err(e) = compare_decode(c, &p) {
                panic!("case {i}: {e}");
            }
        }
    }
}
