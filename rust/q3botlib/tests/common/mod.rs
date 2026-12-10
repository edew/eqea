//! What the botlib comparison tests share: one test import table for both libraries (the port's through
//! q3botlib's C-table adapter), the output log, a lock (the
//! botlibs are global state), and the files of pak0.pk3.
#![allow(dead_code, non_upper_case_globals)]

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::{Mutex, MutexGuard, Once};

use q3ref_botlib as cref;


static LOCK: Mutex<()> = Mutex::new(());
static INIT: Once = Once::new();

/// Takes the lock and sets both import tables up (once).
pub fn lock() -> MutexGuard<'static, ()> {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    INIT.call_once(|| unsafe {
        let mut imp: q3botlib::types::botlib_import_t = std::mem::zeroed();
        cref::bt_default_import(&mut imp as *mut _ as *mut c_void);
        let imp: &'static q3botlib::c_abi::CImport = Box::leak(Box::new(q3botlib::c_abi::CImport(imp)));
        q3botlib::be_interface::GetBotLibAPI(q3botlib::types::BOTLIB_API_VERSION, imp).expect("GetBotLibAPI");
        cref::bt_default_import(std::ptr::addr_of_mut!(cref::ref_botimport) as *mut c_void);
    });
    unsafe {
        take_output();
    }
    g
}

/// Everything printed, allocated and opened since the last call.
pub unsafe fn take_output() -> String {
    let n = cref::bt_output_length();
    let mut buf = vec![0 as c_char; n as usize + 1];
    let got = cref::bt_take_output(buf.as_mut_ptr(), n + 1);
    let bytes: Vec<u8> = buf[..got as usize].iter().map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Internal-state comparison (`Q3H_STATE=1`, q3testkit::state): the
/// allocation log, blocks left allocated, a script's read position, the
/// AAS world's counts and caches. Off by default: they are not outputs.
pub fn state() -> bool {
    q3testkit::state::enabled()
}

pub fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', " ")).unwrap()
}

pub unsafe fn from_c(p: *const c_char) -> String {
    if p.is_null() {
        return "(null)".into();
    }
    CStr::from_ptr(p).to_string_lossy().into_owned()
}

pub fn carray(a: &[c_char]) -> String {
    let n = a.iter().position(|&c| c == 0).unwrap_or(a.len());
    let b: Vec<u8> = a[..n].iter().map(|&c| c as u8).collect();
    String::from_utf8_lossy(&b).into_owned()
}

pub unsafe fn vfs_add(name: &str, data: &[u8]) {
    let n = cstr(name);
    cref::bt_vfs_add(n.as_ptr(), data.as_ptr() as *const c_void, data.len() as c_int);
}

// ---------------------------------------------------------------------------
// pak0.pk3, read at test time (never copied)

pub use q3testkit::paks::pak0;

fn u16le(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}
fn u32le(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize
}

/// The files of pak0.pk3 whose names `want` accepts, by a small zip
/// reader (stored and deflated entries). None without pak0.
pub fn pak_files(want: impl Fn(&str) -> bool) -> Option<Vec<(String, Vec<u8>)>> {
    let pak = pak0()?;
    let z = std::fs::read(&pak).ok()?;
    let mut eocd = z.len().checked_sub(22)?;
    while u32le(&z, eocd) != 0x0605_4b50 {
        eocd = eocd.checked_sub(1)?;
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
    out.sort();
    Some(out)
}

/// The bot files of pak0 (botfiles/...), added to the test file system.
/// None without pak0.
pub unsafe fn load_botfiles() -> Option<Vec<String>> {
    let files = pak_files(|n| n.starts_with("botfiles/") && !n.ends_with('/'))?;
    let mut names = Vec::new();
    for (n, d) in files {
        vfs_add(&n, &d);
        names.push(n);
    }
    Some(names)
}
