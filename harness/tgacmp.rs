// tgacmp: compare two directories of Quake III screenshots (shotNNNN.tga)
// frame by frame.
//
// Copyright (C) 2026 the Quake III Arena port contributors.
// Licensed under the GNU General Public License, version 2 or later.
//
// Neither NVIDIA FLIP nor ImageMagick is installed on the build host, so this
// computes the same PSNR as ImageMagick's "compare -metric PSNR": the mean
// squared error over all R, G and B samples, each normalised to [0,1], and
// PSNR = 10 * log10(1 / MSE). Identical frames give "inf".
//
// usage: tgacmp [-t threshold_db] [-v] refdir testdir
//   Prints one line per frame that is below the threshold (every frame with
//   -v), then a summary. Exit status 0 if every reference frame exists in
//   testdir with the same size and PSNR >= threshold, 1 otherwise.
//
// Std only, built by common.sh with `rustc -O` (it was tgacmp.c, built with
// cc; the output is the same, line for line).

use std::io::Read;
use std::process::exit;

struct Image {
    w: usize,
    h: usize,
    rgb: Vec<u8>, // w*h*3, top-down, RGB
}

fn load_tga(path: &str) -> Option<Image> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut hdr = [0u8; 18];
    f.read_exact(&mut hdr).ok()?;
    if hdr[2] != 2 || (hdr[16] != 24 && hdr[16] != 32) {
        eprintln!("{path}: only uncompressed 24/32-bit TGA supported");
        return None;
    }
    let mut id = vec![0u8; hdr[0] as usize]; // image ID
    if f.read_exact(&mut id).is_err() {
        eprintln!("{path}: truncated");
        return None;
    }
    let w = (hdr[12] as usize) | (hdr[13] as usize) << 8;
    let h = (hdr[14] as usize) | (hdr[15] as usize) << 8;
    let bpp = (hdr[16] / 8) as usize;
    let mut rgb = vec![0u8; w * h * 3];
    let mut row = vec![0u8; w * bpp];
    for y in 0..h {
        // bit 5 of the descriptor set means top-down; Q3 writes bottom-up
        let dy = if hdr[17] & 0x20 != 0 { y } else { h - 1 - y };
        if f.read_exact(&mut row).is_err() {
            eprintln!("{path}: truncated");
            return None;
        }
        let d = &mut rgb[dy * w * 3..(dy + 1) * w * 3];
        for x in 0..w {
            d[x * 3] = row[x * bpp + 2];
            d[x * 3 + 1] = row[x * bpp + 1];
            d[x * 3 + 2] = row[x * bpp];
        }
    }
    Some(Image { w, h, rgb })
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let mut thresh = 0.0f64;
    let mut verbose = false;
    while args.len() > 1 && args[1].starts_with('-') {
        if args[1] == "-t" && args.len() > 2 {
            thresh = args[2].trim().parse().unwrap_or(0.0); // atof
            args.drain(1..3);
        } else if args[1] == "-v" {
            verbose = true;
            args.remove(1);
        } else {
            break;
        }
    }
    if args.len() != 3 {
        eprintln!("usage: tgacmp [-t threshold_db] [-v] refdir testdir");
        exit(2);
    }
    let (refdir, testdir) = (&args[1], &args[2]);

    let (mut minpsnr, mut sumpsnr) = (f64::INFINITY, 0.0f64);
    let (mut n, mut nfail, mut nident, mut nmissing, mut worst, mut finite) = (0, 0, 0, 0, -1i32, 0);
    for i in 0..=9999 {
        let Some(a) = load_tga(&format!("{refdir}/shot{i:04}.tga")) else { break };
        n += 1;
        let Some(b) = load_tga(&format!("{testdir}/shot{i:04}.tga")) else {
            println!("frame {i:04} MISSING");
            nmissing += 1;
            nfail += 1;
            continue;
        };
        if a.w != b.w || a.h != b.h {
            println!("frame {i:04} SIZE {}x{} vs {}x{}", a.w, a.h, b.w, b.h);
            nfail += 1;
            continue;
        }
        let (mut sse, mut ndiff, mut maxd) = (0.0f64, 0i64, 0i32);
        for (pa, pb) in a.rgb.chunks_exact(3).zip(b.rgb.chunks_exact(3)) {
            let mut px = 0;
            for c in 0..3 {
                let d = (pa[c] as i32 - pb[c] as i32).abs();
                sse += d as f64 * d as f64;
                maxd = maxd.max(d);
                px |= d;
            }
            if px != 0 {
                ndiff += 1;
            }
        }
        let mse = sse / ((a.w * a.h) as f64 * 3.0 * 255.0 * 255.0);
        let psnr = if mse == 0.0 { f64::INFINITY } else { 10.0 * (1.0 / mse).log10() };
        if psnr == f64::INFINITY {
            nident += 1;
        } else {
            sumpsnr += psnr;
            finite += 1;
        }
        if worst < 0 || psnr < minpsnr {
            minpsnr = psnr;
            worst = i;
        }
        if psnr < thresh {
            nfail += 1;
        }
        if verbose || psnr < thresh {
            let fail = if psnr < thresh { " FAIL" } else { "" };
            println!("frame {i:04} psnr {psnr:8.3} maxdiff {maxd:3} diffpx {ndiff:7}{fail}");
        }
    }
    if n == 0 {
        println!("no reference frames in {refdir}");
        exit(2);
    }
    // frames the test produced beyond the reference count are also a failure
    if std::path::Path::new(&format!("{testdir}/shot{n:04}.tga")).exists() {
        println!("test has more frames than the reference ({n})");
        nfail += 1;
    }
    let mean = if finite > 0 { sumpsnr / finite as f64 } else { f64::INFINITY };
    println!(
        "summary: frames {n} identical {nident} missing {nmissing} below {thresh:.2} dB: {}; \
         min psnr {minpsnr:.3} (frame {worst:04}); mean finite psnr {mean:.3}",
        nfail - nmissing
    );
    println!("result: {}", if nfail != 0 { "FAIL" } else { "PASS" });
    exit(if nfail != 0 { 1 } else { 0 });
}
