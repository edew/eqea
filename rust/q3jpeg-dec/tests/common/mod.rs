//! What the comparison tests share: the game's JPEGs (read from the paks
//! at test time, never copied), jpeg-6 (crate q3ref-jpeg: the C library and
//! tr_image.c's LoadJPG and SaveJPG around it), and comparing a decode by
//! the C with one by q3jpeg-dec.
#![allow(dead_code)]

use q3ref_jpeg as cref;
use q3ref_jpeg::{jt_cparams, jt_cresult, jt_dparams, jt_dresult};
use std::path::{Path, PathBuf};
use std::sync::Once;

/// The most LoadJPG's output may take in the test support's ri.Malloc
/// (support.c's JT_MAX_ALLOC refuses bigger blocks with ri.Error)
pub const C_MAX_ALLOC: usize = 64 << 20;

pub fn init() {
    static INIT: Once = Once::new();
    INIT.call_once(|| unsafe { cref::jt_init() });
}

// ---------------------------------------------------------------------------
// the game's JPEGs

fn paks_dir() -> PathBuf {
    let paks = std::env::var("Q3H_PAKS").unwrap_or_else(|_| {
        let steam = std::env::var("Q3H_STEAM").unwrap_or_else(|_| {
            format!(
                "{}/snap/steam/common/.local/share/Steam/steamapps/common",
                std::env::var("HOME").unwrap_or_default()
            )
        });
        format!("{steam}/Quake 3 Arena/baseq3")
    });
    PathBuf::from(paks)
}

/// baseq3/pak0..8.pk3 and missionpack/pak0..3.pk3 that exist
pub fn paks() -> Vec<PathBuf> {
    let base = paks_dir();
    let mp = base.parent().map(|p| p.join("missionpack")).unwrap_or_default();
    let mut v: Vec<PathBuf> = (0..=8).map(|i| base.join(format!("pak{i}.pk3"))).collect();
    v.extend((0..=3).map(|i| mp.join(format!("pak{i}.pk3"))));
    v.retain(|p| p.exists());
    v
}

fn u16le(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}
fn u32le(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize
}

/// The files of a pk3 whose names `want` accepts, by a small zip reader
/// (stored and deflated entries)
pub fn pak_files(pak: &Path, want: &dyn Fn(&str) -> bool) -> Vec<(String, Vec<u8>)> {
    let z = std::fs::read(pak).unwrap_or_else(|e| panic!("{}: {e}", pak.display()));
    let mut eocd = z.len() - 22;
    while u32le(&z, eocd) != 0x0605_4b50 {
        eocd -= 1;
    }
    let count = u16le(&z, eocd + 10);
    let mut p = u32le(&z, eocd + 16);
    let mut out = Vec::new();
    for _ in 0..count {
        assert_eq!(u32le(&z, p), 0x0201_4b50, "bad central directory");
        let method = u16le(&z, p + 10);
        let csize = u32le(&z, p + 20);
        let usize_ = u32le(&z, p + 24);
        let nlen = u16le(&z, p + 28);
        let elen = u16le(&z, p + 30);
        let clen = u16le(&z, p + 32);
        let local = u32le(&z, p + 42);
        let name = String::from_utf8_lossy(&z[p + 46..p + 46 + nlen]).into_owned();
        p += 46 + nlen + elen + clen;
        if !want(&name) {
            continue;
        }
        let data_at = local + 30 + u16le(&z, local + 26) + u16le(&z, local + 28);
        let raw = &z[data_at..data_at + csize];
        let data = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec(raw).expect("inflate"),
            m => panic!("{name}: zip method {m}"),
        };
        assert_eq!(data.len(), usize_, "{name}");
        out.push((name, data));
    }
    out
}

/// Every JPEG the game ships, as "dir/pak:name"; None without the paks
pub fn game_jpegs() -> Option<Vec<(String, Vec<u8>)>> {
    let paks = paks();
    if paks.is_empty() {
        eprintln!("no paks (set Q3H_PAKS to the baseq3 directory): skipped");
        return None;
    }
    let mut v = Vec::new();
    for pak in &paks {
        let tag = format!(
            "{}/{}",
            pak.parent().unwrap().file_name().unwrap().to_string_lossy(),
            pak.file_name().unwrap().to_string_lossy()
        );
        for (n, d) in pak_files(pak, &|n| {
            let l = n.to_ascii_lowercase();
            l.ends_with(".jpg") || l.ends_with(".jpeg")
        }) {
            v.push((format!("{tag}:{n}"), d));
        }
    }
    Some(v)
}

// ---------------------------------------------------------------------------
// decoding by both

/// What the C reads past the end of the file in the tests: EOI markers, far
/// enough for any skip (64K) plus a 4K buffer fill. q3jpeg-dec reads the
/// same past the end.
pub const PAD: usize = 160 * 1024;

pub fn padded(data: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(data.len() + PAD);
    v.extend_from_slice(data);
    v.extend((0..PAD).map(|i| if i % 2 == 0 { 0xFF } else { 0xD9 }));
    v
}

/// A decode's outcome, either side: the picture as RGBA (a grayscale C
/// result widened to gray, gray, gray, 255) and the first warning, or the
/// error's message
#[derive(Debug, PartialEq, Eq)]
pub enum Out {
    Image { w: i32, h: i32, rgba: Vec<u8>, warning: Option<String> },
    Error(String),
}

impl Out {
    pub fn is_error(&self) -> bool {
        matches!(self, Out::Error(_))
    }
}

/// tr_image.c's LoadJPG over jpeg-6 (q3ref-jpeg's driver)
pub fn c_decode(data: &[u8]) -> Out {
    init();
    let mut buf = padded(data);
    unsafe {
        cref::jt_reset(0xa5, 0);
        let mut r: Box<jt_dresult> = Box::new(std::mem::zeroed());
        cref::ref_jt_load(buf.as_mut_ptr(), &jt_dparams::default(), &mut *r);
        let log = cref::take_output();
        let line = |tag: &str| {
            log.lines().find_map(|l| l.strip_prefix(tag)).map(|s| s.to_string())
        };
        let out = if r.error != 0 {
            Out::Error(line("[error 0] ").unwrap_or_else(|| format!("(no message) {log}")))
        } else {
            let pic = std::slice::from_raw_parts(r.pic, r.pic_size as usize);
            let rgba = match r.components {
                4 => pic.to_vec(),
                1 => pic.iter().flat_map(|&g| [g, g, g, 255]).collect(),
                n => pic.chunks(n.max(1) as usize).flat_map(|p| [p[0], p[1 % p.len()], 0, n as u8]).collect(),
            };
            Out::Image { w: r.width, h: r.height, rgba, warning: line("[print 0] ") }
        };
        cref::jt_reset(0xa5, 0);
        out
    }
}

/// q3jpeg-dec, refusing what the C test support refuses
pub fn rust_decode(data: &[u8]) -> Out {
    match q3jpeg_dec::decode_with_limit(data, C_MAX_ALLOC) {
        Ok(i) => Out::Image { w: i.width as i32, h: i.height as i32, rgba: i.rgba, warning: i.warning },
        Err(e) => Out::Error(e.0),
    }
}

/// The first difference between the C's outcome and q3jpeg-dec's
pub fn diff(c: &Out, r: &Out) -> Option<String> {
    match (c, r) {
        (Out::Error(a), Out::Error(b)) if a == b => None,
        (Out::Error(a), Out::Error(b)) => Some(format!("both fail, with different messages: C {a:?}, Rust {b:?}")),
        (Out::Error(a), Out::Image { w, h, .. }) => Some(format!("the C fails ({a:?}), Rust decodes {w}x{h}")),
        (Out::Image { w, h, .. }, Out::Error(b)) => Some(format!("the C decodes {w}x{h}, Rust fails ({b:?})")),
        (Out::Image { w: w1, h: h1, rgba: p1, warning: x1 }, Out::Image { w: w2, h: h2, rgba: p2, warning: x2 }) => {
            if (w1, h1) != (w2, h2) {
                return Some(format!("sizes: C {w1}x{h1}, Rust {w2}x{h2}"));
            }
            if p1 != p2 {
                let n = p1.iter().zip(p2).filter(|(a, b)| a != b).count();
                let i = p1.iter().zip(p2).position(|(a, b)| a != b).unwrap_or(0);
                return Some(format!(
                    "{n} bytes differ, the first at pixel {} channel {} (C {} Rust {})",
                    i / 4,
                    i % 4,
                    p1.get(i).copied().unwrap_or(0),
                    p2.get(i).copied().unwrap_or(0)
                ));
            }
            if x1 != x2 {
                return Some(format!("warnings: C {x1:?}, Rust {x2:?}"));
            }
            None
        }
    }
}

/// Decodes by both; the C's outcome, or the first difference
pub fn compare(data: &[u8]) -> Result<Out, String> {
    let c = c_decode(data);
    let r = rust_decode(data);
    match diff(&c, &r) {
        None => Ok(c),
        Some(d) => Err(d),
    }
}

// ---------------------------------------------------------------------------
// encoding by the C, for test images

/// jpeg-6 compressing `image` with `p` (SaveJPG's driver, into memory):
/// the JPEG, or None if the encoder refused the parameters
pub fn c_encode(p: &jt_cparams, image: &[u8]) -> Option<Vec<u8>> {
    init();
    let p = jt_cparams { stdio_dest: 1, ..*p };
    unsafe {
        cref::jt_reset(0xa5, 0);
        let mut r: Box<jt_cresult> = Box::new(std::mem::zeroed());
        cref::ref_jt_save(&p, image.as_ptr(), &mut *r);
        let _ = cref::take_output();
        let out = (r.error == 0 && !r.out.is_null() && r.out_len > 0)
            .then(|| std::slice::from_raw_parts(r.out, r.out_len as usize).to_vec());
        if !r.out.is_null() {
            free(r.out as *mut std::ffi::c_void);
        }
        cref::jt_reset(0xa5, 0);
        out
    }
}

extern "C" {
    fn free(p: *mut std::ffi::c_void);
}

/// A small deterministic generator (xorshift)
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A w x h image of `comps` bytes per pixel: kind 0 noise, 1 gradients,
/// 2 flat blocks with edges, 3 mixed
pub fn image(w: usize, h: usize, comps: usize, kind: u32, seed: u64) -> Vec<u8> {
    let mut r = Rng(seed | 1);
    let mut v = vec![0u8; w * h * comps];
    let block = 1 + (seed % 13) as usize;
    let mut cols: Vec<u8> = (0..64 * comps).map(|_| r.below(256) as u8).collect();
    for y in 0..h {
        for x in 0..w {
            for c in 0..comps {
                let i = (y * w + x) * comps + c;
                v[i] = match kind {
                    0 => r.below(256) as u8,
                    1 => ((x * 255 / w.max(1)) as u8).wrapping_mul(c as u8 + 1).wrapping_add((y * 3) as u8),
                    2 => cols[((x / block + y / block * 7) % 64) * comps + c],
                    _ => {
                        if (x + y) % 17 < 3 {
                            r.below(256) as u8
                        } else {
                            ((x ^ y) as u8).wrapping_mul(c as u8 + 3)
                        }
                    }
                };
            }
        }
        if kind == 2 && y % 5 == 4 {
            cols.rotate_left(comps);
        }
    }
    v
}
