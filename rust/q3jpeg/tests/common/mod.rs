//! What the jpeg comparison tests share: the game's JPEGs (read from the
//! paks at test time, never copied), the port's function table for the
//! port driver, and running a decode or an encode through the oracle and
//! the port and comparing everything they did.
//!
//! Both drivers (q3ref-jpeg/src/driver.c) are the same C: tr_image.c's
//! LoadJPG and SaveJPG with options. Everything the tests compare is per
//! thread (support.c), so tests run in parallel.
#![allow(dead_code)]

use std::ffi::{c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::Once;

pub use q3ref_jpeg as cref;
use q3ref_jpeg::{jt_cparams, jt_cresult, jt_dparams, jt_dresult};

// ---------------------------------------------------------------------------
// setup

static INIT: Once = Once::new();

/// Fills ri/ref_ri and the port driver's function table, once
pub fn init() {
    INIT.call_once(|| unsafe {
        use q3jpeg::*;
        cref::jt_init();
        let f: [*const c_void; 28] = [
            jerror::jpeg_std_error as *const c_void,
            jdapimin::jpeg_create_decompress as *const c_void,
            jdatasrc::jpeg_stdio_src as *const c_void,
            jdapimin::jpeg_read_header as *const c_void,
            jdapistd::jpeg_start_decompress as *const c_void,
            jdapistd::jpeg_read_scanlines as *const c_void,
            jdapistd::jpeg_read_raw_data as *const c_void,
            jdapimin::jpeg_finish_decompress as *const c_void,
            jdapimin::jpeg_destroy_decompress as *const c_void,
            jcapimin::jpeg_create_compress as *const c_void,
            jcparam::jpeg_set_defaults as *const c_void,
            jcparam::jpeg_set_quality as *const c_void,
            jcparam::jpeg_set_linear_quality as *const c_void,
            jcparam::jpeg_set_colorspace as *const c_void,
            jcparam::jpeg_simple_progression as *const c_void,
            jcapimin::jpeg_suppress_tables as *const c_void,
            jcinit::jinit_compress_master as *const c_void,
            jcapimin::jpeg_finish_compress as *const c_void,
            jcapimin::jpeg_destroy_compress as *const c_void,
            jcapimin::jpeg_write_marker as *const c_void,
            jcapimin::jpeg_write_tables as *const c_void,
            jdtrans::jpeg_read_coefficients as *const c_void,
            jctrans::jpeg_copy_critical_parameters as *const c_void,
            jctrans::jpeg_write_coefficients as *const c_void,
            jdatadst::jpeg_stdio_dest as *const c_void,
            jdatasrc::jpeg_q3_mem_src as *const c_void,
            jdapimin::jpeg_has_multiple_scans as *const c_void,
            jdapimin::jpeg_abort_decompress as *const c_void,
        ];
        assert_eq!(cref::jt_port_count as usize, f.len());
        let t = std::ptr::addr_of_mut!(cref::jt_port) as *mut *const c_void;
        for (i, p) in f.iter().enumerate() {
            *t.add(i) = *p;
        }
    });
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
    let mut v = Vec::new();
    for i in 0..=8 {
        v.push(base.join(format!("pak{i}.pk3")));
    }
    for i in 0..=3 {
        v.push(mp.join(format!("pak{i}.pk3")));
    }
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

/// Every JPEG the game ships, as "pak/name"; None without the paks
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
// input buffers

/// What jpeg_stdio_src reads past the end of a file: EOI markers (see
/// jdatasrc.rs), far enough for any skip (64K) plus a buffer fill
pub const PAD: usize = 160 * 1024;

pub fn padded(data: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(data.len() + PAD);
    v.extend_from_slice(data);
    for i in 0..PAD {
        v.push(if i % 2 == 0 { 0xFF } else { 0xD9 });
    }
    v
}

// ---------------------------------------------------------------------------
// decoding

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct DOut {
    pub ret: c_int,
    pub stage: c_int,
    pub error: c_int,
    pub header_ret: c_int,
    pub dims: (c_int, c_int, c_int),
    pub lines: c_int,
    pub num_warnings: c_int,
    pub msg_code: c_int,
    pub msg_parm: [c_int; 8],
    pub state: Vec<c_int>,
    pub pic: Vec<u8>,
    pub log: String,
    pub leaked: c_int,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Ref,
    Port,
    /// the port through jpeg_q3_mem_src on the unpadded bytes
    PortBounded,
}

pub fn decode(side: Side, data: &[u8], p: &jt_dparams) -> DOut {
    init();
    unsafe {
        cref::jt_reset(0xa5, 1);
        let mut p = *p;
        let mut buf = match side {
            Side::PortBounded => {
                p.src_len = data.len() as c_int;
                data.to_vec()
            }
            _ => {
                p.src_len = -1;
                padded(data)
            }
        };
        let mut r: Box<jt_dresult> = Box::new(std::mem::zeroed());
        let ret = match side {
            Side::Ref => cref::ref_jt_load(buf.as_mut_ptr(), &p, &mut *r),
            _ => cref::port_jt_load(buf.as_mut_ptr(), &p, &mut *r),
        };
        let log = cref::take_output();
        let pic = if r.pic.is_null() || r.pic_size <= 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(r.pic, r.pic_size as usize).to_vec()
        };
        let n = (r.nstate as usize).min(cref::JT_STATE);
        let leaked = cref::jt_live_blocks();
        let out = DOut {
            ret,
            stage: r.stage,
            error: r.error,
            header_ret: r.header_ret,
            dims: (r.width, r.height, r.components),
            lines: r.lines,
            num_warnings: r.num_warnings,
            msg_code: r.msg_code,
            msg_parm: r.msg_parm,
            state: r.state[..n].to_vec(),
            pic,
            log,
            leaked,
        };
        cref::jt_reset(0xa5, 1);
        out
    }
}

/// The log without the allocation lines (the bounded source's object is
/// bigger, so its pools fill differently)
pub fn no_allocs(s: &str) -> String {
    s.lines()
        .filter(|l| !l.starts_with("[malloc") && !l.starts_with("[free"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first difference between two results, or None
pub fn diff_d(a: &DOut, b: &DOut, allocs: bool) -> Option<String> {
    macro_rules! f {
        ($x:ident) => {
            if a.$x != b.$x {
                return Some(format!("{}: ref {:?} port {:?}", stringify!($x), a.$x, b.$x));
            }
        };
    }
    let (la, lb) = if allocs { (a.log.clone(), b.log.clone()) } else { (no_allocs(&a.log), no_allocs(&b.log)) };
    if la != lb {
        let i = la.lines().zip(lb.lines()).position(|(x, y)| x != y).unwrap_or(la.lines().count().min(lb.lines().count()));
        return Some(format!(
            "log differs at line {i}: ref {:?} port {:?}",
            la.lines().nth(i),
            lb.lines().nth(i)
        ));
    }
    f!(ret);
    f!(stage);
    f!(error);
    f!(header_ret);
    f!(dims);
    f!(lines);
    f!(num_warnings);
    f!(msg_code);
    f!(msg_parm);
    if a.state != b.state {
        let i = a.state.iter().zip(&b.state).position(|(x, y)| x != y).unwrap_or(a.state.len().min(b.state.len()));
        return Some(format!(
            "cinfo state differs at {i} (of {}/{}): ref {:?} port {:?}",
            a.state.len(),
            b.state.len(),
            a.state.get(i),
            b.state.get(i)
        ));
    }
    if a.pic != b.pic {
        let i = a.pic.iter().zip(&b.pic).position(|(x, y)| x != y).unwrap_or(0);
        let n = a.pic.iter().zip(&b.pic).filter(|(x, y)| x != y).count();
        return Some(format!(
            "pixels differ: {n} bytes, first at {i} ({} vs {}), sizes {}/{}",
            a.pic.get(i).copied().unwrap_or(0),
            b.pic.get(i).copied().unwrap_or(0),
            a.pic.len(),
            b.pic.len()
        ));
    }
    if allocs {
        f!(leaked);
    }
    None
}

/// Decodes through the oracle and the port (and the port's bounded
/// source); the oracle's result, or the first difference
pub fn compare_decode(data: &[u8], p: &jt_dparams) -> Result<DOut, String> {
    let a = decode(Side::Ref, data, p);
    let b = decode(Side::Port, data, p);
    if let Some(d) = diff_d(&a, &b, true) {
        return Err(d);
    }
    let c = decode(Side::PortBounded, data, p);
    if let Some(d) = diff_d(&a, &c, false) {
        return Err(format!("bounded source: {d}"));
    }
    Ok(a)
}

// ---------------------------------------------------------------------------
// encoding

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct COut {
    pub ret: c_int,
    pub stage: c_int,
    pub error: c_int,
    pub lines: c_int,
    pub num_warnings: c_int,
    pub msg_code: c_int,
    pub msg_parm: [c_int; 8],
    pub state: Vec<c_int>,
    pub out: Vec<u8>,
    pub log: String,
    pub leaked: c_int,
}

extern "C" {
    fn free(p: *mut c_void);
}

unsafe fn take_c(ret: c_int, r: &jt_cresult) -> COut {
    let log = cref::take_output();
    let out = if r.out.is_null() || r.out_len <= 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts(r.out, r.out_len as usize).to_vec()
    };
    if !r.out.is_null() {
        free(r.out as *mut c_void);
    }
    let n = (r.nstate as usize).min(cref::JT_STATE);
    let leaked = cref::jt_live_blocks();
    let o = COut {
        ret,
        stage: r.stage,
        error: r.error,
        lines: r.lines,
        num_warnings: r.num_warnings,
        msg_code: r.msg_code,
        msg_parm: r.msg_parm,
        state: r.state[..n].to_vec(),
        out,
        log,
        leaked,
    };
    cref::jt_reset(0xa5, 1);
    o
}

pub fn encode(port: bool, p: &jt_cparams, image: &[u8]) -> COut {
    init();
    unsafe {
        cref::jt_reset(0xa5, 1);
        let mut r: Box<jt_cresult> = Box::new(std::mem::zeroed());
        let ret = if port {
            cref::port_jt_save(p, image.as_ptr(), &mut *r)
        } else {
            cref::ref_jt_save(p, image.as_ptr(), &mut *r)
        };
        take_c(ret, &r)
    }
}

pub fn transcode(port: bool, data: &[u8], mode: c_int, optimize: c_int, progressive: c_int, seed: u32, out_size: c_int) -> COut {
    init();
    unsafe {
        cref::jt_reset(0xa5, 1);
        let mut buf = padded(data);
        let mut r: Box<jt_cresult> = Box::new(std::mem::zeroed());
        let ret = if port {
            cref::port_jt_transcode(buf.as_mut_ptr(), mode, optimize, progressive, seed, out_size, &mut *r)
        } else {
            cref::ref_jt_transcode(buf.as_mut_ptr(), mode, optimize, progressive, seed, out_size, &mut *r)
        };
        take_c(ret, &r)
    }
}

pub fn diff_c(a: &COut, b: &COut) -> Option<String> {
    macro_rules! f {
        ($x:ident) => {
            if a.$x != b.$x {
                return Some(format!("{}: ref {:?} port {:?}", stringify!($x), a.$x, b.$x));
            }
        };
    }
    if a.log != b.log {
        let i = a.log.lines().zip(b.log.lines()).position(|(x, y)| x != y).unwrap_or(0);
        return Some(format!(
            "log differs at line {i}: ref {:?} port {:?}",
            a.log.lines().nth(i),
            b.log.lines().nth(i)
        ));
    }
    f!(ret);
    f!(stage);
    f!(error);
    f!(lines);
    f!(num_warnings);
    f!(msg_code);
    f!(msg_parm);
    if a.state != b.state {
        let i = a.state.iter().zip(&b.state).position(|(x, y)| x != y).unwrap_or(a.state.len().min(b.state.len()));
        return Some(format!(
            "cinfo state differs at {i} (of {}/{}): ref {:?} port {:?}",
            a.state.len(),
            b.state.len(),
            a.state.get(i),
            b.state.get(i)
        ));
    }
    if a.out != b.out {
        let i = a.out.iter().zip(&b.out).position(|(x, y)| x != y).unwrap_or(a.out.len().min(b.out.len()));
        return Some(format!("output differs at byte {i} of {}/{}", a.out.len(), b.out.len()));
    }
    f!(leaked);
    None
}

pub fn compare_encode(p: &jt_cparams, image: &[u8]) -> Result<COut, String> {
    let a = encode(false, p, image);
    let b = encode(true, p, image);
    match diff_c(&a, &b) {
        Some(d) => Err(d),
        None => Ok(a),
    }
}

// ---------------------------------------------------------------------------
// images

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
