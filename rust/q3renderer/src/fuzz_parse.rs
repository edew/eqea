//! Fuzzing the renderer's pure file parsers: the MD3 parser (`parse_md3`) and
//! the TGA, BMP and PCX decoders (`imagefile`) on random bytes and on mutated
//! valid files. The result is a model or picture, or an error string, never
//! a panic, a hang or a huge allocation. (A child of tr_model, in the crate,
//! because the parser is private.) Every failing assertion prints its seed
//! and iteration; `Rng::new(seed)` replays it. Run the long version with
//!
//!     Q3_FUZZ_ITERS=200000 cargo test --release -p q3renderer --lib fuzz_parse
//!
//! Not covered: the shader script parser and the BSP loader, which need a
//! whole `Renderer`.

use super::*;
use crate::imagefile::{load_bmp, load_pcx, load_tga};
use q3core::prng::{guarded, iterations, seed, Rng};

fn put(d: &mut [u8], at: usize, v: i32) {
    d[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// A valid MD3 of `frames` frames and `surfaces` surfaces of one triangle.
fn md3(frames: usize, surfaces: usize) -> Vec<u8> {
    let (hdr, frame, surf) = (size_of::<md3Header_t>(), size_of::<md3Frame_t>(), size_of::<md3Surface_t>());
    let (shader, tri, st, xyz) = (surf, surf + 68, surf + 80, surf + 104);
    let surf_size = xyz + 8 * 3 * frames;
    let first = hdr + frame * frames;
    let end = first + surf_size * surfaces;
    let mut d = vec![0u8; end];
    for (field, v) in [
        (offset_of!(md3Header_t, ident), MD3_IDENT),
        (offset_of!(md3Header_t, version), MD3_VERSION),
        (offset_of!(md3Header_t, numFrames), frames as i32),
        (offset_of!(md3Header_t, numSurfaces), surfaces as i32),
        (offset_of!(md3Header_t, ofsFrames), hdr as i32),
        (offset_of!(md3Header_t, ofsTags), first as i32),
        (offset_of!(md3Header_t, ofsSurfaces), first as i32),
        (offset_of!(md3Header_t, ofsEnd), end as i32),
    ] {
        put(&mut d, field, v);
    }
    for k in 0..surfaces {
        let s = first + k * surf_size;
        for (field, v) in [
            (offset_of!(md3Surface_t, numFrames), frames as i32),
            (offset_of!(md3Surface_t, numShaders), 1),
            (offset_of!(md3Surface_t, numVerts), 3),
            (offset_of!(md3Surface_t, numTriangles), 1),
            (offset_of!(md3Surface_t, ofsShaders), shader as i32),
            (offset_of!(md3Surface_t, ofsTriangles), tri as i32),
            (offset_of!(md3Surface_t, ofsSt), st as i32),
            (offset_of!(md3Surface_t, ofsXyzNormals), xyz as i32),
            (offset_of!(md3Surface_t, ofsEnd), surf_size as i32),
        ] {
            put(&mut d, s + field, v);
        }
        for (i, v) in [0, 1, 2].into_iter().enumerate() {
            put(&mut d, s + tri + 4 * i, v);
        }
    }
    d
}

#[test]
fn md3_valid_files_parse() {
    let n = iterations(50);
    for i in 0..n {
        let mut r = Rng::new(i as u64);
        let (f, s) = (1 + r.below(5), 1 + r.below(4));
        let d = md3(f, s);
        let (m, len) = parse_md3(&d).unwrap_or_else(|e| panic!("{f} frames {s} surfaces: {e}"));
        assert_eq!((m.frames.len(), m.surfaces.len(), len), (f, s, d.len()));
    }
}

#[test]
fn md3_mutated_files() {
    let n = iterations(20000);
    let mut ok = 0;
    for i in 0..n {
        let s = seed(0x3d3, i);
        let mut r = Rng::new(s);
        let base = md3(1 + r.below(3), 1 + r.below(3));
        let mut d = base;
        if r.bool() {
            d = r.mutate(&d);
        } else {
            // hostile ints in the header and the first surface
            for _ in 0..1 + r.below(4) {
                let at = 4 * r.below((d.len() / 4).min(60));
                let v = *r.pick(&[-1, 0, 1, 2, 3, 100, i32::MAX, i32::MIN, 1 << 30, d.len() as i32, d.len() as i32 + 1]);
                put(&mut d, at, v);
            }
        }
        guarded(s, i, || {
            if parse_md3(&d).is_ok() {
                ok += 1;
            }
        });
    }
    eprintln!("{ok} of {n} mutated MD3s still parse");
}

#[test]
fn md3_random_bytes() {
    let n = iterations(5000);
    for i in 0..n {
        let s = seed(0x3d4, i);
        let mut r = Rng::new(s);
        let len = r.below(400);
        let mut d = r.bytes(len);
        if len >= size_of::<md3Header_t>() && r.bool() {
            put(&mut d, 0, MD3_IDENT);
            put(&mut d, 4, MD3_VERSION);
            let end = (len as i32).min(d.len() as i32);
            put(&mut d, offset_of!(md3Header_t, ofsEnd), end);
        }
        guarded(s, i, || {
            let _ = parse_md3(&d);
        });
    }
}

// ---- images ----------------------------------------------------------------------

fn tga(r: &mut Rng, w: usize, h: usize, bpp: u8) -> Vec<u8> {
    let rle = r.bool();
    let mut d = vec![0u8; 18];
    d[2] = if rle { 10 } else { 2 };
    d[12..14].copy_from_slice(&(w as u16).to_le_bytes());
    d[14..16].copy_from_slice(&(h as u16).to_le_bytes());
    d[16] = bpp;
    let px = (bpp / 8) as usize;
    if rle {
        for _ in 0..h {
            let mut left = w;
            while left > 0 {
                let run = 1 + r.below(left.min(128));
                if r.bool() {
                    d.push(0x80 | (run - 1) as u8);
                    d.extend(r.bytes(px));
                } else {
                    d.push((run - 1) as u8);
                    d.extend(r.bytes(px * run));
                }
                left -= run;
            }
        }
    } else {
        d.extend(r.bytes(w * h * px));
    }
    d
}

fn bmp(r: &mut Rng, w: usize, h: usize) -> Vec<u8> {
    let mut d = vec![0u8; 54];
    d[..2].copy_from_slice(b"BM");
    d[10..14].copy_from_slice(&(54 + 1024u32).to_le_bytes());
    d[14..18].copy_from_slice(&40u32.to_le_bytes());
    d[18..22].copy_from_slice(&(w as u32).to_le_bytes());
    d[22..26].copy_from_slice(&(h as u32).to_le_bytes());
    d[26..28].copy_from_slice(&1u16.to_le_bytes());
    d[28..30].copy_from_slice(&8u16.to_le_bytes());
    d[46..50].copy_from_slice(&256u32.to_le_bytes());
    d.extend(r.bytes(1024));
    d.extend(r.bytes(w * h));
    let total = d.len() as u32;
    d[2..6].copy_from_slice(&total.to_le_bytes());
    d
}

fn pcx(r: &mut Rng, w: usize, h: usize) -> Vec<u8> {
    let mut d = vec![0u8; 128];
    d[0] = 0x0a;
    d[1] = 5;
    d[2] = 1;
    d[3] = 8;
    d[8..10].copy_from_slice(&((w - 1) as u16).to_le_bytes());
    d[10..12].copy_from_slice(&((h - 1) as u16).to_le_bytes());
    for _ in 0..h {
        let mut left = w;
        while left > 0 {
            let run = 1 + r.below(left.min(60));
            if run > 1 || r.bool() {
                d.push(0xc0 | run as u8);
                d.push(r.below(256) as u8);
            } else {
                d.push(r.below(0xc0) as u8);
            }
            left -= run;
        }
    }
    d.push(0x0c);
    d.extend(r.bytes(768));
    d
}

#[test]
fn valid_images_decode_to_their_size() {
    let n = iterations(300);
    for i in 0..n {
        let s = seed(0x1a6, i);
        let mut r = Rng::new(s);
        let (w, h) = (1 + r.below(40), 1 + r.below(40));
        let bpp = *r.pick(&[24u8, 32]);
        let file = tga(&mut r, w, h, bpp);
        let (p, _) = load_tga(&file, "t.tga").unwrap_or_else(|e| panic!("seed={s:#x}: {e}"));
        assert_eq!((p.width as usize, p.height as usize, p.rgba.len()), (w, h, w * h * 4), "seed={s:#x} tga");
        let p = load_bmp(&bmp(&mut r, w, h), "t.bmp").unwrap_or_else(|e| panic!("seed={s:#x}: {e}"));
        assert_eq!((p.width as usize, p.height as usize, p.rgba.len()), (w, h, w * h * 4), "seed={s:#x} bmp");
        match load_pcx(&pcx(&mut r, w, h), "t.pcx") {
            Ok(p) => assert_eq!((p.width as usize, p.height as usize, p.rgba.len()), (w, h, w * h * 4), "seed={s:#x} pcx"),
            Err(_) => panic!("seed={s:#x}: a valid pcx was refused"),
        }
    }
}

#[test]
fn image_decoders_on_mutated_and_random_files() {
    let n = iterations(10000);
    for i in 0..n {
        let s = seed(0x1a7, i);
        let mut r = Rng::new(s);
        let (w, h) = (1 + r.below(30), 1 + r.below(30));
        let which = r.below(3);
        let base = match which {
            0 => {
                let bpp = *r.pick(&[8u8, 16, 24, 32]);
                tga(&mut r, w, h, bpp)
            }
            1 => bmp(&mut r, w, h),
            _ => pcx(&mut r, w, h),
        };
        let d = match r.below(4) {
            0 => {
                let k = r.below(300);
                r.bytes(k)
            }
            1 => {
                // hostile numbers in the header
                let mut d = base.clone();
                for _ in 0..1 + r.below(3) {
                    let at = r.below(d.len().min(60));
                    d[at] = *r.pick(&[0, 1, 2, 3, 8, 0x7f, 0x80, 0xff]);
                }
                d
            }
            _ => r.mutate(&base),
        };
        guarded(s, i, || {
            // a picture must be as big as it says; an error is fine
            if let Ok((p, _)) = load_tga(&d, "t.tga") {
                assert_eq!(p.rgba.len(), (p.width.max(0) as usize) * (p.height.max(0) as usize) * 4);
            }
            if let Ok(p) = load_bmp(&d, "t.bmp") {
                assert_eq!(p.rgba.len(), (p.width.max(0) as usize) * (p.height.max(0) as usize) * 4);
            }
            if let Ok(p) = load_pcx(&d, "t.pcx") {
                assert_eq!(p.rgba.len(), (p.width.max(0) as usize) * (p.height.max(0) as usize) * 4);
            }
        });
    }
}
