//! tr_image.c against the port, on synthetic files added in front of the
//! paks (pak::overlay_add): the TGA loader (types 2, 3 and 10, 8/24/32
//! bits, run-length packets across rows, comments, top-down headers,
//! truncated files and the types it refuses), BMP (8, 24, 32 bits,
//! negative heights, bad headers), PCX (runs, bad headers, malformed
//! data), JPG (the paks', through the JPEG library
//! both sides share), the .tga -> .jpg and upper-case fallbacks, missing
//! images; R_CreateImage at many sizes with mipmaps, picmip,
//! r_roundImagesDown, r_texturebits, r_colorMipLevels, r_simpleMipMaps,
//! small maxTextureSize, S3TC; R_LightScaleTexture and R_SetColorMappings
//! (r_gamma, r_intensity, r_overBrightBits, hardware gamma); the image
//! hash (names that collide, mixed parameters); GL_TextureMode; skins
//! (every .skin of the paks and synthetic ones); SaveJPG. Each loader's
//! output is compared directly (size and pixels), every upload through
//! the GL log, and the whole state (common::state) after each group.
//!
//! JPEG decoding goes through code/jpeg-6 (C) on both sides: the oracle
//! links it unprefixed, so rust/q3jpeg cannot be linked into the same
//! binary; q3jpeg is checked against jpeg-6 by its own tests.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;

use common::state::{self, *};
use common::*;
use std::ffi::{c_int, c_void};

/// A small deterministic generator (xorshift).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

fn start(cvars: &[(&str, &str)], gl: impl FnOnce(&mut oracle::TestGlConfig)) -> Option<Renderers> {
    let r = Renderers::init(cvars, gl)?;
    oracle::pak::overlay_clear();
    state::compare_state("init");
    Some(r)
}

fn free(p: *mut u8) {
    unsafe {
        let imp = &*(std::ptr::addr_of!(oracle::test_import) as *const refimport_t);
        imp.Free.unwrap()(p as *mut c_void);
    }
}

/// R_LoadImage on both sides: the size and the pixels must be equal.
/// Returns (width, height, whether there was a picture, whether it ended
/// in an error).
fn load(r: &Renderers, name: &str) -> (c_int, c_int, bool, bool) {
    let n = cstr(name);
    let mut out: [(c_int, c_int, Option<Vec<u8>>); 2] = [(0, 0, None), (0, 0, None)];
    let err = r.each(&format!("R_LoadImage {name}"), |s| unsafe {
        let (mut pic, mut w, mut h) = (std::ptr::null_mut(), -7, -7);
        // what the outputs are if the loader ends in an error
        out[s as usize] = (w, h, None);
        if s == SIDE_RUST {
            R_LoadImage(n.as_ptr(), &mut pic, &mut w, &mut h);
        } else {
            ref_R_LoadImage(n.as_ptr(), &mut pic, &mut w, &mut h);
        }
        let data = (!pic.is_null()).then(|| {
            let v = std::slice::from_raw_parts(pic, (w.max(0) * h.max(0) * 4) as usize).to_vec();
            free(pic);
            v
        });
        out[s as usize] = (w, h, data);
    });
    assert_eq!(out[0].0, out[1].0, "{name}: width");
    assert_eq!(out[0].1, out[1].1, "{name}: height");
    assert!(out[0].2 == out[1].2, "{name}: the pixels differ");
    (out[0].0, out[0].1, out[0].2.is_some(), err)
}

/// R_FindImageFile on both sides; the image's index (or -1).
fn find(r: &Renderers, name: &str, mip: bool, picmip: bool, wrap: u32) -> c_int {
    let n = cstr(name);
    let mut idx = [0; 2];
    r.each(&format!("R_FindImageFile {name} {mip} {picmip} {wrap:x}"), |s| unsafe {
        let im = if s == SIDE_RUST {
            R_FindImageFile(n.as_ptr(), mip as qboolean, picmip as qboolean, wrap as c_int)
        } else {
            ref_R_FindImageFile(n.as_ptr(), mip as qboolean, picmip as qboolean, wrap as c_int)
        };
        idx[s as usize] = if im.is_null() { -1 } else { (*im).texnum as c_int };
    });
    assert_eq!(idx[0], idx[1], "R_FindImageFile {name}");
    idx[0]
}

// ---------------------------------------------------------------- TGA

struct Tga {
    ty: u8,
    bits: u8,
    w: u16,
    h: u16,
    attrs: u8,
    id: Vec<u8>,
    colormap: u8,
}

impl Tga {
    fn new(ty: u8, bits: u8, w: u16, h: u16) -> Tga {
        Tga { ty, bits, w, h, attrs: 0, id: Vec::new(), colormap: 0 }
    }
    fn header(&self) -> Vec<u8> {
        let mut b = vec![self.id.len() as u8, self.colormap, self.ty, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        b.extend_from_slice(&self.w.to_le_bytes());
        b.extend_from_slice(&self.h.to_le_bytes());
        b.push(self.bits);
        b.push(self.attrs);
        b.extend_from_slice(&self.id);
        b
    }
    /// Uncompressed: random pixels.
    fn raw(&self, rng: &mut Rng) -> Vec<u8> {
        let mut b = self.header();
        let n = self.w as usize * self.h as usize * (self.bits as usize / 8).max(1);
        b.extend(rng.bytes(n));
        b
    }
    /// Run-length packets of random kinds and lengths (crossing rows),
    /// `extra` pixels more than the image has.
    fn rle(&self, rng: &mut Rng, extra: usize) -> Vec<u8> {
        let mut b = self.header();
        let px = (self.bits / 8) as usize;
        let mut left = self.w as usize * self.h as usize + extra;
        while left > 0 {
            let n = (1 + rng.below(128) as usize).min(left);
            if rng.below(2) == 0 {
                b.push(0x80 | (n - 1) as u8);
                b.extend(rng.bytes(px));
            } else {
                b.push((n - 1) as u8);
                b.extend(rng.bytes(px * n));
            }
            left -= n;
        }
        b
    }
}

#[test]
fn tga() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}) else { return };
    let mut rng = Rng(0x1234_5678_9abc);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let sizes = [(1u16, 1u16), (2, 3), (16, 16), (37, 5), (64, 128), (128, 1), (1, 77), (300, 200)];
    for (k, &(w, h)) in sizes.iter().enumerate() {
        for (ty, bits) in [(2u8, 24u8), (2, 32), (3, 8), (3, 24), (3, 32), (10, 24), (10, 32)] {
            let mut t = Tga::new(ty, bits, w, h);
            if k % 3 == 1 {
                t.id = rng.bytes(1 + k * 7);
            }
            if k % 4 == 2 {
                t.attrs = 0x20 | 8;
            }
            let data = if ty == 10 { t.rle(&mut rng, k * 3) } else { t.raw(&mut rng) };
            files.push((format!("synth/tga/{ty}_{bits}_{w}x{h}.tga"), data));
        }
    }
    // only whole packets, ending exactly at the last pixel
    files.push(("synth/tga/rle_exact.tga".into(), Tga::new(10, 32, 9, 9).rle(&mut rng, 0)));
    // truncated: the reads past the end get the zeros after the file
    let full = Tga::new(2, 32, 32, 32).raw(&mut rng);
    files.push(("synth/tga/short.tga".into(), full[..full.len() / 2].to_vec()));
    let full = Tga::new(10, 24, 32, 32).rle(&mut rng, 0);
    files.push(("synth/tga/short_rle.tga".into(), full[..full.len() / 3].to_vec()));
    files.push(("synth/tga/header_only.tga".into(), Tga::new(2, 24, 4, 4).header()));
    files.push(("synth/tga/empty_0x0.tga".into(), Tga::new(2, 24, 0, 0).header()));
    files.push(("synth/tga/wide_0x7.tga".into(), Tga::new(3, 8, 0, 7).raw(&mut rng)));
    for (name, data) in &files {
        oracle::pak::overlay_add(name, data.clone());
    }
    for (name, _) in &files {
        let (w, h, pic, err) = load(&r, name);
        assert!(!err && pic, "{name}: {w}x{h}");
    }
    // the types and sizes it refuses (ri.Error)
    let mut bad = |name: &str, t: Tga| {
        oracle::pak::overlay_add(name, t.raw(&mut Rng(7)));
        let (.., err) = load(&r, name);
        assert!(err, "{name} loaded");
    };
    bad("synth/tga/bad_type1.tga", Tga::new(1, 8, 4, 4));
    bad("synth/tga/bad_type9.tga", Tga::new(9, 8, 4, 4));
    bad("synth/tga/bad_type11.tga", Tga::new(11, 8, 4, 4));
    bad("synth/tga/bad_bits16.tga", Tga::new(2, 16, 4, 4));
    bad("synth/tga/bad_bits8.tga", Tga::new(2, 8, 4, 4));
    bad("synth/tga/bad_gray16.tga", Tga::new(3, 16, 4, 4));
    let mut cm = Tga::new(2, 24, 4, 4);
    cm.colormap = 1;
    bad("synth/tga/bad_colormap.tga", cm);
    // a run-length file with 16-bit pixels gets past the header checks only
    // as type 3, so the RLE pixel-size errors need type 10 with 24/32 bits
    // (no error path left); the uncompressed default is 3 with 16 bits above
    state::compare_state("tga loads");

    // the same files uploaded, as images
    for (k, (name, _)) in files.iter().enumerate() {
        if name.contains("0x") {
            continue; // R_CreateImage of a 0-sized picture divides by 0
        }
        find(&r, name, k % 2 == 0, k % 3 == 0, if k % 5 == 0 { GL_CLAMP } else { GL_REPEAT });
    }
    state::compare_state("tga images");
    r.cmd("imagelist");
    r.shutdown(true);
}

// ---------------------------------------------------------------- BMP

fn bmp(rng: &mut Rng, bits: u16, w: i32, h: i32, compression: u32) -> Vec<u8> {
    let rows = h.unsigned_abs() as usize;
    let pal = if bits == 8 { 1024 } else { 0 };
    let data = w as usize * rows * (bits as usize / 8);
    let size = 54 + pal + data;
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&((54 + pal) as u32).to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&w.to_le_bytes());
    b.extend_from_slice(&h.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&bits.to_le_bytes());
    b.extend_from_slice(&compression.to_le_bytes());
    b.extend_from_slice(&(data as u32).to_le_bytes());
    b.extend_from_slice(&[0; 16]);
    b.extend(rng.bytes(pal + data));
    b
}

#[test]
fn bmp_files() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}) else { return };
    let mut rng = Rng(0xb3b3_0101);
    let mut good = Vec::new();
    for &(w, h) in &[(1, 1), (3, 2), (16, 16), (33, 7), (64, -32), (5, -1), (200, 100)] {
        for bits in [8u16, 24, 32] {
            let name = format!("synth/bmp/{bits}_{w}x{h}.bmp");
            oracle::pak::overlay_add(&name, bmp(&mut rng, bits, w, h, 0));
            good.push(name);
        }
    }
    for name in &good {
        let (w, h, pic, err) = load(&r, name);
        assert!(!err && pic, "{name}: {w}x{h}");
    }
    // the C checks `id[0] != 'B' && id[1] != 'M'`: one right letter passes
    let mut b = bmp(&mut rng, 24, 4, 4, 0);
    b[0] = b'X';
    oracle::pak::overlay_add("synth/bmp/xm.bmp", b.clone());
    assert!(!load(&r, "synth/bmp/xm.bmp").3);
    b[1] = b'Y';
    oracle::pak::overlay_add("synth/bmp/xy.bmp", b);
    assert!(load(&r, "synth/bmp/xy.bmp").3);
    // size mismatch, compression, 1/4 bits, bad bits
    let mut b = bmp(&mut rng, 24, 4, 4, 0);
    b.push(0);
    oracle::pak::overlay_add("synth/bmp/size.bmp", b);
    assert!(load(&r, "synth/bmp/size.bmp").3);
    oracle::pak::overlay_add("synth/bmp/rle.bmp", bmp(&mut rng, 8, 4, 4, 1));
    assert!(load(&r, "synth/bmp/rle.bmp").3);
    oracle::pak::overlay_add("synth/bmp/4bit.bmp", bmp(&mut rng, 4, 8, 4, 0));
    assert!(load(&r, "synth/bmp/4bit.bmp").3);
    oracle::pak::overlay_add("synth/bmp/12bit.bmp", bmp(&mut rng, 12, 8, 4, 0));
    assert!(load(&r, "synth/bmp/12bit.bmp").3);
    // (16 bits: the C writes 6 bytes per 4-byte pixel past the end of the
    // picture, a heap overrun; the port stops at the bound, so it is not
    // compared)
    for (k, name) in good.iter().enumerate() {
        find(&r, name, k % 2 == 1, true, GL_REPEAT);
    }
    state::compare_state("bmp");
    r.shutdown(true);
}

// ---------------------------------------------------------------- PCX

/// A PCX file: header, run-length data for (xmax+1) x (ymax+1) bytes
/// (runs inside each row), the 768-byte palette at the end.
fn pcx(rng: &mut Rng, xmax: u16, ymax: u16, hdr: [u8; 4]) -> Vec<u8> {
    let mut b = vec![0u8; 128];
    b[0] = hdr[0];
    b[1] = hdr[1];
    b[2] = hdr[2];
    b[3] = hdr[3];
    b[8..10].copy_from_slice(&xmax.to_le_bytes());
    b[10..12].copy_from_slice(&ymax.to_le_bytes());
    for _ in 0..=ymax {
        let mut x = 0usize;
        while x <= xmax as usize {
            let left = xmax as usize + 1 - x;
            let v = rng.next() as u8;
            if v >= 0xc0 || rng.below(3) == 0 {
                let n = (1 + rng.below(63) as usize).min(left);
                b.push(0xc0 | n as u8);
                b.push(v);
                x += n;
            } else {
                b.push(v);
                x += 1;
            }
        }
    }
    b.extend(rng.bytes(768));
    b
}

#[test]
fn pcx_files() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}) else { return };
    let mut rng = Rng(0x9c9c_7777);
    let ok = [0x0a, 5, 1, 8];
    let mut good = Vec::new();
    for &(x, y) in &[(0u16, 0u16), (1, 2), (15, 15), (63, 31), (100, 3), (1023 - 1, 1)] {
        let name = format!("synth/pcx/{x}x{y}.pcx");
        oracle::pak::overlay_add(&name, pcx(&mut rng, x, y, ok));
        good.push(name);
    }
    for name in &good {
        let (w, h, pic, err) = load(&r, name);
        assert!(!err && pic, "{name}: {w}x{h}");
    }
    // bad headers: printed, no picture
    for (k, hdr) in [[0x0b, 5, 1, 8], [0x0a, 4, 1, 8], [0x0a, 5, 0, 8], [0x0a, 5, 1, 4]].iter().enumerate() {
        let name = format!("synth/pcx/bad{k}.pcx");
        oracle::pak::overlay_add(&name, pcx(&mut rng, 3, 3, *hdr));
        assert!(!load(&r, &name).2);
    }
    for (k, (x, y)) in [(1024u16, 3u16), (3, 1024)].iter().enumerate() {
        let name = format!("synth/pcx/big{k}.pcx");
        let mut b = pcx(&mut rng, 0, 0, ok);
        b[8..10].copy_from_slice(&x.to_le_bytes());
        b[10..12].copy_from_slice(&y.to_le_bytes());
        oracle::pak::overlay_add(&name, b);
        assert!(!load(&r, &name).2);
    }
    // the data runs past the end of the file: "malformed", no picture
    let mut b = pcx(&mut rng, 40, 40, ok);
    b.truncate(128 + 100);
    oracle::pak::overlay_add("synth/pcx/short.pcx", b);
    assert!(!load(&r, "synth/pcx/short.pcx").2);
    for name in &good {
        find(&r, name, true, false, GL_CLAMP);
    }
    state::compare_state("pcx");
    r.shutdown(true);
}

// ---------------------------------------------------------------- JPG

#[test]
fn jpg_and_fallbacks() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}) else { return };
    let p = paks().unwrap();
    let jpgs = p.names(|n| n.ends_with(".jpg"));
    // the paks' JPEGs, a sample of each directory
    for n in jpgs.iter().step_by(7) {
        let (w, h, pic, err) = load(&r, n);
        assert!(!err && pic, "{n}: {w}x{h}");
    }
    // a .tga name for a .jpg file: the fallback
    let t = jpgs[3].replace(".jpg", ".tga");
    assert!(load(&r, &t).2);
    // (No truncated JPEGs: the memory source, jdatasrc.c's jpeg_stdio_src,
    // has no length, so the library reads on past the file's end, past the
    // zeros after it, into whatever the heap holds, looking for markers.)
    // not a JPEG: the library's error (ri.Error)
    oracle::pak::overlay_add("synth/jpg/garbage.jpg", Rng(3).bytes(500));
    assert!(load(&r, "synth/jpg/garbage.jpg").3);
    // missing, short names, other extensions, upper-case fallbacks
    oracle::pak::overlay_add("synth/up/pic.TGA", Tga::new(2, 24, 8, 8).raw(&mut Rng(5)));
    for n in ["no/such.tga", "no/such.jpg", "no/such.png", "a.tg", ".tga", "x", "", "synth/up/pic.tga"] {
        load(&r, n);
    }
    for n in ["synth/up/pic.tga", "no/such.tga", "no/such", "gfx/2d/bigchars.tga", "gfx/2d/bigchars"] {
        find(&r, n, true, true, GL_REPEAT);
    }
    state::compare_state("jpg");
    r.shutdown(true);
}

// ------------------------------------------------- R_CreateImage, upload

fn create(r: &Renderers, name: &str, pic: &[u8], w: c_int, h: c_int, mip: bool, picmip: bool, wrap: u32) {
    let n = cstr(name);
    let mut idx = [0; 2];
    r.each(&format!("R_CreateImage {name} {w}x{h} {mip} {picmip} {wrap:x}"), |s| unsafe {
        // Upload32 resamples, mipmaps and light-scales the picture in place
        let mut p = pic.to_vec();
        let im = if s == SIDE_RUST {
            R_CreateImage(n.as_ptr(), p.as_mut_ptr(), w, h, mip as qboolean, picmip as qboolean, wrap as c_int)
        } else {
            ref_R_CreateImage(n.as_ptr(), p.as_ptr(), w, h, mip as qboolean, picmip as qboolean, wrap as c_int)
        };
        idx[s as usize] = if im.is_null() { -1 } else { (*im).texnum as c_int };
    });
    assert_eq!(idx[0], idx[1], "R_CreateImage {name}");
}

/// Pictures of many sizes (powers of two and not, thin, over
/// maxTextureSize), with and without alpha, gray, lightmaps, through
/// R_CreateImage under one configuration.
fn upload_set(label: &str, cvars: &[(&str, &str)], gl: impl FnOnce(&mut oracle::TestGlConfig)) {
    let _g = lock();
    let Some(r) = start(cvars, gl) else { return };
    let mut rng = Rng(0x5eed ^ label.len() as u64);
    let sizes = [
        (1, 1), (2, 2), (3, 5), (8, 1), (1, 64), (16, 16), (17, 300), (31, 33), (64, 64), (100, 60),
        (128, 128), (255, 257), (512, 8), (640, 480), (1024, 4), (2048, 2), (3000, 7),
    ];
    let max = unsafe { (*std::ptr::addr_of!(oracle::test_gl_cfg)).maxTextureSize };
    for (k, &(w, h)) in sizes.iter().enumerate() {
        // sides that differ by the texture size limit or more hang the C
        // (Upload32, see tr_image.rs)
        if w.max(h) / w.min(h) >= max / 2 {
            continue;
        }
        let n = (w * h * 4) as usize;
        let mut pics: Vec<(&str, Vec<u8>)> = Vec::new();
        pics.push(("rgba", rng.bytes(n)));
        let mut opaque = rng.bytes(n);
        opaque.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        pics.push(("rgb", opaque.clone()));
        let gray: Vec<u8> = opaque.chunks(4).flat_map(|p| [p[0], p[0], p[0], 255]).collect();
        pics.push(("gray", gray));
        let bright: Vec<u8> = opaque.iter().map(|&v| v | 0xc0).collect();
        pics.push(("bright", bright));
        for (j, (kind, pic)) in pics.iter().enumerate() {
            let mip = (k + j) % 3 != 0;
            let picmip = (k + j) % 2 == 0;
            let wrap = if (k + j) % 4 == 1 { GL_CLAMP } else { GL_REPEAT };
            create(&r, &format!("synth/create/{kind}_{w}x{h}"), pic, w, h, mip, picmip, wrap);
        }
        create(&r, &format!("*lightmap{k}"), &pics[1].1, w, h, false, false, GL_CLAMP);
    }
    // name of MAX_QPATH or more: ri.Error
    let long = "q".repeat(64);
    assert!(r.each("R_CreateImage long name", |s| unsafe {
        let n = cstr(&long);
        let px = [0u8; 4];
        if s == SIDE_RUST {
            R_CreateImage(n.as_ptr(), px.as_ptr() as *mut u8, 1, 1, 0, 0, GL_REPEAT as c_int);
        } else {
            ref_R_CreateImage(n.as_ptr(), px.as_ptr(), 1, 1, 0, 0, GL_REPEAT as c_int);
        }
    }));
    state::compare_state(label);
    let mut s = [0; 2];
    r.each("R_SumOfUsedImages", |side| unsafe {
        s[side as usize] = if side == SIDE_RUST { R_SumOfUsedImages() } else { ref_R_SumOfUsedImages() };
    });
    assert_eq!(s[0], s[1]);
    r.cmd("imagelist");
    r.shutdown(true);
}

#[test]
fn upload_default() {
    upload_set("default", &[], |_| {});
}

#[test]
fn upload_picmip_round_down() {
    upload_set("picmip 2, round down", &[("r_picmip", "2"), ("r_roundImagesDown", "1")], |_| {});
}

#[test]
fn upload_picmip_big_round_up() {
    upload_set("picmip 9, round up", &[("r_picmip", "9"), ("r_roundImagesDown", "0")], |_| {});
}

#[test]
fn upload_texturebits_16_colormips() {
    upload_set("texturebits 16, colorMipLevels", &[("r_texturebits", "16"), ("r_colorMipLevels", "1")], |_| {});
}

#[test]
fn upload_texturebits_32_simple_mips() {
    upload_set("texturebits 32, simpleMipMaps 0", &[("r_texturebits", "32"), ("r_simpleMipMaps", "0")], |_| {});
}

#[test]
fn upload_small_max_s3tc() {
    upload_set("maxTextureSize 64, S3TC", &[("r_ext_compressed_textures", "1")], |g| {
        g.maxTextureSize = 64;
        g.textureCompression = TC_S3TC as i32;
    });
}

#[test]
fn upload_s3tc_ragepro_16bit() {
    upload_set("S3TC, Rage Pro, 16-bit color", &[("r_ext_compressed_textures", "1"), ("r_texturebits", "0")], |g| {
        g.textureCompression = TC_S3TC as i32;
        g.hardwareType = GLHW_RAGEPRO as i32;
        g.colorBits = 16;
    });
}

#[test]
fn upload_overbright_intensity() {
    upload_set(
        "overbright, intensity, gamma",
        &[("r_overBrightBits", "2"), ("r_intensity", "1.7"), ("r_gamma", "1.6"), ("r_fullscreen", "1")],
        |g| {
            g.deviceSupportsGamma = 1;
            g.fullscreen = 1;
        },
    );
}

// ------------------------------------------- light scale, gamma, modes

#[test]
fn color_mappings_and_light_scale() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}) else { return };
    let mut rng = Rng(0x6a33a);
    let pic = rng.bytes(64 * 64 * 4);
    for (gamma, intensity, ob, hw, full) in [
        ("1", "1", "0", 0, 0),
        ("0.3", "0.5", "1", 0, 0),
        ("1.3", "1.5", "1", 1, 1),
        ("2.9", "3", "2", 1, 1),
        ("3.5", "1", "1", 1, 0),
        ("1.8", "2.2", "3", 1, 1),
        ("0.5", "0", "-1", 1, 1),
    ] {
        cvar_set("r_gamma", gamma);
        cvar_set("r_intensity", intensity);
        cvar_set("r_overBrightBits", ob);
        unsafe {
            for g in [std::ptr::addr_of_mut!(oracle::ref_glConfig) as *mut glconfig_t, std::ptr::addr_of_mut!(q3renderer::tr_init::glConfig)] {
                (*g).deviceSupportsGamma = hw;
                (*g).isFullscreen = full;
            }
        }
        r.each(&format!("R_SetColorMappings {gamma} {intensity} {ob} {hw} {full}"), |s| unsafe {
            if s == SIDE_RUST {
                R_SetColorMappings();
            } else {
                ref_R_SetColorMappings();
            }
        });
        for only_gamma in [0, 1] {
            let mut res: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
            r.each("R_LightScaleTexture", |s| unsafe {
                let mut p = pic.clone();
                if s == SIDE_RUST {
                    R_LightScaleTexture(p.as_mut_ptr() as *mut u32, 64, 64, only_gamma);
                } else {
                    ref_R_LightScaleTexture(p.as_mut_ptr() as *mut u32, 64, 64, only_gamma);
                }
                res[s as usize] = p;
            });
            assert!(res[0] == res[1], "R_LightScaleTexture {gamma} {intensity} {ob} {only_gamma}");
        }
        create(&r, &format!("synth/gamma{gamma}"), &pic, 64, 64, true, true, GL_REPEAT);
        state::compare_state(&format!("gamma {gamma}"));
    }
    for m in [
        "GL_NEAREST", "GL_LINEAR", "GL_NEAREST_MIPMAP_NEAREST", "GL_LINEAR_MIPMAP_NEAREST",
        "GL_NEAREST_MIPMAP_LINEAR", "gl_linear_mipmap_linear", "bogus", "",
    ] {
        let c = cstr(m);
        r.each(&format!("GL_TextureMode {m}"), |s| unsafe {
            if s == SIDE_RUST {
                GL_TextureMode(c.as_ptr());
            } else {
                ref_GL_TextureMode(c.as_ptr());
            }
        });
    }
    state::compare_state("texture modes");
    r.shutdown(true);
}

/// id's fullscreen defaults with a hardware gamma ramp (what q3vk gives:
/// r_overBrightBits 1, r_gamma 1): one overbright bit, so R_SetColorMappings'
/// ramp doubles and clamps, identityLight is 1/2, and GLimp_SetGamma (which
/// q3vk applies at swap) gets the same ramp from both sides. In a window
/// the ramp is the identity, so q3vk shows the frame as drawn.
#[test]
fn hardware_gamma_ramp() {
    let _g = lock();
    let cases: [(c_int, c_int, fn(usize) -> u8); 2] = [(1, 1, |i| (2 * i).min(255) as u8), (0, 0, |i| i as u8)];
    for (full, ob, want) in cases {
        let fs = full.to_string();
        let Some(r) = start(&[("r_fullscreen", &fs)], |g| {
            g.deviceSupportsGamma = 1;
            g.fullscreen = full;
        }) else {
            return;
        };
        r.each("R_SetColorMappings", |s| unsafe {
            if s == SIDE_RUST {
                R_SetColorMappings();
            } else {
                ref_R_SetColorMappings();
            }
        });
        let tr = unsafe { &*std::ptr::addr_of!(q3renderer::tr_main::tr) };
        assert_eq!((tr.overbrightBits, tr.identityLight), (ob, 1.0 / (1 << ob) as f32), "fullscreen {full}");
        // the ramp, through R_GammaCorrect, which maps bytes with it
        let want: Vec<u8> = (0..256).map(want).collect();
        let mut ramps: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
        r.each("R_GammaCorrect", |s| unsafe {
            let mut b: Vec<u8> = (0..=255).collect();
            if s == SIDE_RUST {
                R_GammaCorrect(b.as_mut_ptr(), 256);
            } else {
                ref_R_GammaCorrect(b.as_mut_ptr(), 256);
            }
            ramps[s as usize] = b;
        });
        assert_eq!(ramps[0], want, "Rust ramp, fullscreen {full}");
        assert_eq!(ramps[1], want, "C ramp, fullscreen {full}");
        r.shutdown(true);
    }
}

// ---------------------------------------------------------------- hash

/// Names that fall in one hash chain (generateHashValue stops at the '.',
/// folds case and '\'), the same image with other parameters.
#[test]
fn image_hash() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}) else { return };
    let mut rng = Rng(0x4a54);
    for n in ["synth/h/a.tga", "synth/h/A.tga", "synth/h/a.jpg.tga", "synth/H/a.tga", "synth\\h\\b.tga"] {
        oracle::pak::overlay_add(n, Tga::new(2, 32, 4, 4).raw(&mut rng));
    }
    for n in ["synth/h/a.tga", "synth/h/A.tga", "synth/h/a.jpg.tga", "synth/H/a.tga", "synth\\h\\b.tga", "synth/h/b.tga"] {
        find(&r, n, true, true, GL_REPEAT);
    }
    // again with other parameters: the same image, warnings
    find(&r, "synth/h/a.tga", false, true, GL_REPEAT);
    find(&r, "synth/h/a.tga", true, false, GL_REPEAT);
    find(&r, "synth/h/a.tga", true, true, GL_CLAMP);
    find(&r, "*white", false, false, GL_CLAMP);
    // many names: every chain gets long
    for k in 0..1500 {
        create(&r, &format!("synth/many/{k:x}"), &[k as u8, 1, 2, 3], 1, 1, k % 2 == 0, false, GL_REPEAT);
    }
    for k in (0..1500).step_by(13) {
        find(&r, &format!("synth/many/{k:x}"), k % 2 == 0, false, GL_REPEAT);
    }
    state::compare_state("hash");
    // MAX_DRAWIMAGES
    let err = (0..600).any(|k| {
        let n = cstr(&format!("synth/more/{k}"));
        let px = [9u8; 4];
        r.each(&format!("R_CreateImage more {k}"), |s| unsafe {
            if s == SIDE_RUST {
                R_CreateImage(n.as_ptr(), px.as_ptr() as *mut u8, 1, 1, 0, 0, GL_REPEAT as c_int);
            } else {
                ref_R_CreateImage(n.as_ptr(), px.as_ptr(), 1, 1, 0, 0, GL_REPEAT as c_int);
            }
        })
    });
    assert!(err, "MAX_DRAWIMAGES never hit");
    state::compare_state("MAX_DRAWIMAGES");
    r.shutdown(true);
}

// ---------------------------------------------------------------- skins

#[test]
fn skins() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}) else { return };
    let mut names = paks().unwrap().names(|n| n.ends_with(".skin"));
    // MD3_MAX_SURFACES exactly (the C writes past skin->surfaces[] for more;
    // the port stops there)
    let many: String = (0..32).map(|i| format!("surf{i},models/players/sarge/band.tga\n")).collect();
    for (n, text) in [
        ("synth/skin/plain.skin", "h_head,models/players/sarge/cigar.tga\nu_torso,models/players/sarge/band\n"),
        ("synth/skin/tags.skin", "tag_head,\ntag_weapon,\nl_legs,models/players/sarge/band.tga\n"),
        ("synth/skin/quoted.skin", "\"h_head\" , \"models/players/sarge/cigar.tga\"\n// comment\nU_TORSO,no/such/shader\n"),
        ("synth/skin/empty.skin", ""),
        ("synth/skin/only_tags.skin", "tag_head,\ntag_torso,\n"),
        ("synth/skin/no_newline.skin", "a,b"),
        ("synth/skin/commas.skin", ",,,\n,x\ny,\n"),
        ("synth/skin/many.skin", many.as_str()),
    ] {
        oracle::pak::overlay_add(n, text.as_bytes().to_vec());
        names.push(n.to_string());
    }
    let skin_files = names.len();
    for n in [
        "synth/skin/missing.skin", "models/players/sarge/band.tga", "textures/sfx/flame1", "", "ab", ".skin",
        "abcd", "models/players/sarge/default.skin",
    ] {
        names.push(n.to_string());
    }
    names.push("s".repeat(70));
    names.push("synth/skin/plain.skin".into());
    let mut k = 0;
    for n in &names {
        r.register_skin(n);
        k += 1;
        if k == skin_files {
            // (not after a skin that is not a .skin file: its surface's
            // shader pointer is read from the next hunk block, see
            // tr_image.rs, garbage for skinlist to print)
            r.cmd("skinlist");
        }
        if k % 120 == 0 {
            state::compare_state(&format!("skins {k}"));
        }
    }
    let mut h = [0; 2];
    for hs in [-1, 0, 1, 5, 1023, 1024] {
        r.each(&format!("R_GetSkinByHandle {hs}"), |s| unsafe {
            let sk = if s == SIDE_RUST { R_GetSkinByHandle(hs) } else { ref_R_GetSkinByHandle(hs) };
            h[s as usize] = std::ffi::CStr::from_ptr((*sk).name.as_ptr()).to_bytes().len();
        });
        assert_eq!(h[0], h[1]);
    }
    state::compare_state("skins");
    r.shutdown(true);
}

// ---------------------------------------------------------------- SaveJPG

#[test]
fn save_jpg() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}) else { return };
    let mut rng = Rng(0x1a9);
    // (Pictures whose JPEG fits in width*height*4 bytes: the C writes a
    // bigger one past its buffer, see tr_image.rs.)
    for &(w, h, q) in &[(64, 48, 10), (40, 40, 75), (128, 96, 100), (640, 480, 90), (300, 20, 50)] {
        let pic: Vec<u8> = (0..w * h * 4).map(|i| ((i % (w * 4)) / 5 + (i / (w * 4)) * 3) as u8 ^ (rng.next() as u8 & 7)).collect();
        let mut n = format!("shots/test{w}x{h}q{q}.jpg\0").into_bytes();
        r.each(&format!("SaveJPG {w}x{h} {q}"), |s| unsafe {
            let mut p = pic.clone();
            if s == SIDE_RUST {
                SaveJPG(n.as_mut_ptr() as *mut _, q, w, h, p.as_mut_ptr());
            } else {
                ref_SaveJPG(n.as_mut_ptr() as *mut _, q, w, h, p.as_mut_ptr());
            }
        });
    }
    state::compare_state("SaveJPG");
    r.shutdown(true);
}
