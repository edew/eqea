//! unzip.rs against the original unzip.c (crate q3ref) on zip files built
//! here: random entries, stored and deflated, with names, extra fields and
//! comments, sometimes behind a prefix (a self-extractor) and sometimes
//! with bytes changed. Both must find the same entries, report the same
//! info and positions, and read the same bytes.

use std::ffi::{c_char, c_int, c_ulong, c_void, CString};
use std::io::Write;
use std::mem::zeroed;

use proptest::prelude::*;
use q3ref::*;
use qcommon::sys::{file_in_zip_read_info_s, unz_file_info, unz_global_info, unz_s};
use qcommon::unzip::*;

/// zlib's Z_MEM_ERROR, as unzReadCurrentFile passes it on
const Z_MEM_ERROR: c_int = -4;

#[derive(Debug, Clone)]
struct Entry {
    name: Vec<u8>,
    data: Vec<u8>,
    deflate: bool,
    level: u8,
    extra: Vec<u8>,
    comment: Vec<u8>,
    flags: u16,
    dos_time: u32,
    // bytes taken off the stored compressed size, so a read runs out of
    // input before the stream ends
    short: u32,
    // where the deflated data gets a sync flush, which ends a block that
    // is not the last mid-stream (each a fraction of the data in 1/65536)
    splits: Vec<u16>,
    // bytes after the deflated stream, counted in the compressed size
    trailing: Vec<u8>,
    // (near the start, position, xor) applied to the deflated stream: the
    // first 8 bytes hold a stored block's lengths or a dynamic header
    corrupt: Vec<(bool, u16, u8)>,
}

#[derive(Debug, Clone)]
struct Zip {
    entries: Vec<Entry>,
    prefix: Vec<u8>,
    comment: Vec<u8>,
    // (position, xor) pairs applied to the finished file
    damage: Vec<(usize, u8)>,
}

fn entry() -> impl Strategy<Value = Entry> {
    (
        proptest::collection::vec(prop_oneof![b'a'..=b'z', b'A'..=b'Z', Just(b'/'), Just(b'.'), Just(b'_')], 1..40),
        prop_oneof![
            3 => proptest::collection::vec(any::<u8>(), 0..2000),
            // a, b and space, from small values: each element keeps its
            // shrinking state, which a prop_oneof makes large
            2 => proptest::collection::vec(0u8..3, 0..100_000).prop_map(|v| v.into_iter().map(|x| b"ab "[x as usize]).collect()),
            1 => proptest::collection::vec(any::<u8>(), 60_000..140_000),
        ],
        any::<bool>(),
        // 10 to 15: a HANDMADE stream in place of the data; 21 to 29:
        // levels 1 to 9 in fixed Huffman blocks only
        prop_oneof![7 => 0u8..10, 2 => 21u8..30, 1 => 10u8..16],
        prop_oneof![3 => Just(vec![]), 1 => proptest::collection::vec(any::<u8>(), 1..40)],
        prop_oneof![3 => Just(vec![]), 1 => proptest::collection::vec(1u8..=255, 1..40)],
        prop_oneof![Just(0u16), Just(8u16), any::<u16>()],
        any::<u32>(),
        prop_oneof![4 => Just(0u32), 1 => 1u32..64],
        prop_oneof![2 => Just(vec![]), 1 => proptest::collection::vec(any::<u16>(), 1..4)],
        prop_oneof![3 => Just(vec![]), 1 => proptest::collection::vec(any::<u8>(), 1..40)],
        prop_oneof![2 => Just(vec![]), 1 => proptest::collection::vec((any::<bool>(), any::<u16>(), 1u8..=255), 1..3)],
    )
        .prop_map(|(name, data, deflate, level, extra, comment, flags, dos_time, short, splits, trailing, corrupt)| Entry {
            name,
            data,
            deflate,
            level,
            extra,
            comment,
            flags,
            dos_time,
            short,
            splits,
            trailing,
            corrupt,
        })
}

fn zip() -> impl Strategy<Value = Zip> {
    (
        proptest::collection::vec(entry(), 0..8),
        prop_oneof![3 => Just(vec![]), 1 => proptest::collection::vec(any::<u8>(), 1..300)],
        prop_oneof![3 => Just(vec![]), 1 => proptest::collection::vec(any::<u8>(), 1..2000)],
        prop_oneof![2 => Just(vec![]), 1 => proptest::collection::vec((any::<usize>(), 1u8..=255), 1..4)],
    )
        .prop_map(|(entries, prefix, comment, damage)| Zip { entries, prefix, comment, damage })
}

/// Raw deflate streams no encoder here writes, with what they inflate to
/// (made by a small encoder, checked against zlib): a distance tree of one
/// 1-bit code, which is complete enough; HLIT 30, which is too many length
/// codes; a stored block whose length and complement disagree; a
/// literal/length tree of one 1-bit code (end of block) followed by the
/// code it does not have; length codes with an empty distance tree, which
/// zlib 1.1.3 refuses (later zlibs inflate it to "aa"); a fixed block
/// whose five 9-bit literals leave the end of block byte-aligned, with a
/// byte after it, so inflate loads 16 bits for it and hands one byte back.
const HANDMADE: [(&[u8], &[u8]); 6] = [
    (&[13, 193, 1, 8, 0, 0, 0, 64, 160, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 168, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 138, 198, 5], b"ababa"),
    (&[245, 192, 1, 4, 0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 0, 0, 0, 64, 2], b"aa"),
    (&[1, 3, 0, 0, 0, 97, 98, 99], b"abc"),
    (&[5, 192, 1, 4, 0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 3], b"x"),
    (&[13, 192, 1, 4, 0, 0, 0, 128, 32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 143, 0], b"aa"),
    (&[251, 255, 255, 255, 255, 255, 0, 85], b"\xff\xff\xff\xff\xff"),
];

/// Raw deflate of data, with a sync flush at each split.
fn deflate(data: &[u8], level: u8, splits: &[u16]) -> Vec<u8> {
    use miniz_oxide::deflate::core::{create_comp_flags_from_zip_params, CompressorOxide};
    use miniz_oxide::{MZFlush, MZStatus};
    let mut cuts: Vec<usize> = splits.iter().map(|&f| data.len() * f as usize / 65536).collect();
    cuts.sort();
    cuts.push(data.len());
    // 21 to 29: fixed Huffman codes (miniz's strategy 4, Z_FIXED)
    let (level, strategy) = if level > 20 { (level - 20, 4) } else { (level, 0) };
    let mut c = CompressorOxide::new(create_comp_flags_from_zip_params(level as i32, -15, strategy));
    let mut out = Vec::new();
    let mut at = 0;
    for (i, &cut) in cuts.iter().enumerate() {
        let last = i + 1 == cuts.len();
        let flush = if last { MZFlush::Finish } else { MZFlush::Sync };
        let mut input = &data[at..cut];
        loop {
            let mut buf = vec![0u8; 1 << 16];
            let r = miniz_oxide::deflate::stream::deflate(&mut c, input, &mut buf, flush);
            input = &input[r.bytes_consumed..];
            out.extend_from_slice(&buf[..r.bytes_written]);
            let done = match r.status {
                Ok(MZStatus::StreamEnd) => true,
                Ok(_) => !last && input.is_empty() && r.bytes_written < buf.len(),
                Err(e) => panic!("deflate: {e:?}"),
            };
            if done {
                break;
            }
        }
        at = cut;
    }
    out
}

fn build(z: &Zip) -> Vec<u8> {
    let mut out = z.prefix.clone();
    let mut central = Vec::new();
    let le16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    let le32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    for e in &z.entries {
        let handmade = if e.deflate && (10..16).contains(&e.level) { Some(HANDMADE[e.level as usize - 10]) } else { None };
        let data = match handmade {
            Some((_, d)) => d,
            None => &e.data[..],
        };
        let packed = if e.deflate {
            let mut p = match handmade {
                Some((p, _)) => p.to_vec(),
                None => deflate(&e.data, e.level, &e.splits),
            };
            for &(near, at, x) in &e.corrupt {
                if !p.is_empty() {
                    let i = if near { at as usize % 8 } else { p.len() * at as usize / 65536 };
                    let i = i.min(p.len() - 1);
                    p[i] ^= x;
                }
            }
            p.extend_from_slice(&e.trailing);
            p
        } else {
            e.data.clone()
        };
        let crc = crc32(data);
        let method = if e.deflate { 8 } else { 0 };
        let offset = (out.len() - z.prefix.len()) as u32;
        // only deflated: a short stored entry sends the C's copy loop round
        // forever (the port stops)
        let short = if e.deflate { e.short } else { 0 };
        let csize = (packed.len() as u32).saturating_sub(short);
        // local header
        le32(&mut out, 0x04034b50);
        le16(&mut out, 20);
        le16(&mut out, e.flags);
        le16(&mut out, method);
        le32(&mut out, e.dos_time);
        le32(&mut out, crc);
        le32(&mut out, csize);
        le32(&mut out, data.len() as u32);
        le16(&mut out, e.name.len() as u16);
        le16(&mut out, e.extra.len() as u16);
        out.extend_from_slice(&e.name);
        out.extend_from_slice(&e.extra);
        out.extend_from_slice(&packed);
        // central directory entry
        le32(&mut central, 0x02014b50);
        le16(&mut central, 20);
        le16(&mut central, 20);
        le16(&mut central, e.flags);
        le16(&mut central, method);
        le32(&mut central, e.dos_time);
        le32(&mut central, crc);
        le32(&mut central, csize);
        le32(&mut central, data.len() as u32);
        le16(&mut central, e.name.len() as u16);
        le16(&mut central, e.extra.len() as u16);
        le16(&mut central, e.comment.len() as u16);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le32(&mut central, 0x81a40000);
        le32(&mut central, offset);
        central.extend_from_slice(&e.name);
        central.extend_from_slice(&e.extra);
        central.extend_from_slice(&e.comment);
    }
    let cd_offset = (out.len() - z.prefix.len()) as u32;
    out.extend_from_slice(&central);
    le32(&mut out, 0x06054b50);
    le16(&mut out, 0);
    le16(&mut out, 0);
    le16(&mut out, z.entries.len() as u16);
    le16(&mut out, z.entries.len() as u16);
    le32(&mut out, central.len() as u32);
    le32(&mut out, cd_offset);
    le16(&mut out, z.comment.len() as u16);
    out.extend_from_slice(&z.comment);
    let n = out.len();
    for &(pos, x) in &z.damage {
        out[pos % n] ^= x;
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// unz_s without its two pointers, which are per-implementation.
fn state(s: &unz_s) -> String {
    format!(
        "gi {} {} before {} num {} pos {} ok {} central {} size {} offset {} info {:?} internal {}",
        s.gi.number_entry,
        s.gi.size_comment,
        s.byte_before_the_zipfile,
        s.num_file,
        s.pos_in_central_dir,
        s.current_file_ok,
        s.central_pos,
        s.size_central_dir,
        s.offset_central_dir,
        info_str(&s.cur_file_info),
        s.cur_file_info_internal.offset_curfile,
    )
}

fn info_str(i: &unz_file_info) -> String {
    format!(
        "{} {} {} {} {} {} {} {} {} {} {} {} {} {} [{} {} {} {} {} {}]",
        i.version,
        i.version_needed,
        i.flag,
        i.compression_method,
        i.dosDate,
        i.crc,
        i.compressed_size,
        i.uncompressed_size,
        i.size_filename,
        i.size_file_extra,
        i.size_file_comment,
        i.disk_num_start,
        i.internal_fa,
        i.external_fa,
        i.tmu_date.tm_sec,
        i.tmu_date.tm_min,
        i.tmu_date.tm_hour,
        i.tmu_date.tm_mday,
        i.tmu_date.tm_mon,
        i.tmu_date.tm_year,
    )
}

/// Both sides' handles and a log of what each call gave.
struct Pair {
    c: *mut c_void,
    r: *mut c_void,
}

macro_rules! same {
    ($what:expr, $c:expr, $r:expr) => {{
        let (c, r) = ($c, $r);
        prop_assert_eq!(&c, &r, "{}", $what);
        c
    }};
}

unsafe fn compare_info(p: &Pair, sizes: (c_ulong, c_ulong, c_ulong)) -> Result<(), TestCaseError> {
    let (ns, es, cs) = sizes;
    let mut ci: unz_file_info = zeroed();
    let mut ri: unz_file_info = zeroed();
    let mut cn = vec![0x55 as c_char; 300];
    let mut rn = vec![0x55 as c_char; 300];
    let mut ce = vec![0x55u8; 300];
    let mut re = vec![0x55u8; 300];
    let mut cc = vec![0x55 as c_char; 300];
    let mut rc = vec![0x55 as c_char; 300];
    let a = ref_unzGetCurrentFileInfo(
        p.c,
        &mut ci as *mut _ as *mut c_void,
        cn.as_mut_ptr(),
        ns,
        ce.as_mut_ptr() as *mut c_void,
        es,
        cc.as_mut_ptr(),
        cs,
    );
    let b = unzGetCurrentFileInfo(p.r, &mut ri, rn.as_mut_ptr(), ns, re.as_mut_ptr() as *mut c_void, es, rc.as_mut_ptr(), cs);
    same!("GetCurrentFileInfo", a, b);
    same!("info", info_str(&ci), info_str(&ri));
    same!("name", cn, rn);
    same!("extra", ce, re);
    same!("comment", cc, rc);
    Ok(())
}

/// The open file's state: where the stream stands in the read buffer and
/// the file, which the unzip calls never return (a byte left in inflate's
/// bit buffer rather than handed back shows only here).
unsafe fn read_state(s: *mut c_void) -> String {
    let f = (*(s as *const unz_s)).pfile_in_zip_read as *const file_in_zip_read_info_s;
    if f.is_null() {
        return "closed".into();
    }
    let f = &*f;
    let z = &f.stream;
    format!(
        "in {} +{} ({}) out {} ({}) pos {} init {} extra {} {} {} crc {} rest {} {} method {} before {}",
        if z.next_in.is_null() { "null".into() } else { (z.next_in as isize).wrapping_sub(f.read_buffer as isize).to_string() },
        z.avail_in,
        z.total_in,
        z.avail_out,
        z.total_out,
        f.pos_in_zipfile,
        f.stream_initialised,
        f.offset_local_extrafield,
        f.size_local_extrafield,
        f.pos_local_extrafield,
        f.crc32_wait,
        f.rest_read_compressed,
        f.rest_read_uncompressed,
        f.compression_method,
        f.byte_before_the_zipfile,
    )
}

unsafe fn compare_state(p: &Pair) -> Result<(), TestCaseError> {
    same!("state", state(&*(p.c as *const unz_s)), state(&*(p.r as *const unz_s)));
    Ok(())
}

/// Read the current file in chunks of the given sizes from both.
unsafe fn compare_read(p: &Pair, chunks: &[u32]) -> Result<(), TestCaseError> {
    let a = ref_unzOpenCurrentFile(p.c);
    let b = unzOpenCurrentFile(p.r);
    same!("OpenCurrentFile", a, b);
    if a != 0 {
        return Ok(());
    }
    same!("read state", read_state(p.c), read_state(p.r));
    // the C freads the whole rest of the field, whatever len is: past len
    // that overflows the caller's buffer (the port reads len). The length
    // is read as a signed short, so damage can make it nearly 4 GB. Run the
    // C only where the field fits.
    let f = (*(p.c as *const unz_s)).pfile_in_zip_read as *const file_in_zip_read_info_s;
    let rest = ((*f).size_local_extrafield as c_ulong).wrapping_sub((*f).pos_local_extrafield);
    for len in [0u32, 1, 3, 100] {
        let mut x = vec![0x55u8; 100];
        let mut y = vec![0x55u8; 100];
        let b = unzGetLocalExtrafield(p.r, y.as_mut_ptr() as *mut c_void, len);
        if len as c_ulong >= rest {
            let a = ref_unzGetLocalExtrafield(p.c, x.as_mut_ptr() as *mut c_void, len);
            same!("GetLocalExtrafield", a, b);
            if a > 0 {
                same!("local extra", &x[..a as usize], &y[..a as usize]);
            }
        }
    }
    // damage can leave a stored file claiming more data than it holds,
    // which sends the C's copy loop round forever (the port stops)
    let info = &(*(p.c as *const unz_s)).cur_file_info;
    if info.compression_method == 0 && info.uncompressed_size > info.compressed_size {
        same!("CloseCurrentFile", ref_unzCloseCurrentFile(p.c), unzCloseCurrentFile(p.r));
        return Ok(());
    }
    for &n in chunks.iter().cycle().take(200) {
        let mut x = vec![0u8; n as usize];
        let mut y = vec![0u8; n as usize];
        let a = ref_unzReadCurrentFile(p.c, x.as_mut_ptr() as *mut c_void, n);
        let b = unzReadCurrentFile(p.r, y.as_mut_ptr() as *mut c_void, n);
        same!("ReadCurrentFile", a, b);
        if a > 0 {
            same!("data", &x[..a as usize], &y[..a as usize]);
        }
        same!("tell", ref_unztell(p.c), unztell(p.r));
        same!("eof", ref_unzeof(p.c), unzeof(p.r));
        same!("read state", read_state(p.c), read_state(p.r));
        if a == Z_MEM_ERROR {
            // the huft space ran out building the dynamic trees: zlib
            // 1.1.3 frees the lengths but stays in DTREE, so the C's
            // close would free them again (the port goes to BAD, see
            // inflate.rs). Leak the C's open file instead of closing it.
            (*(p.c as *mut unz_s)).pfile_in_zip_read = std::ptr::null_mut();
            unzCloseCurrentFile(p.r);
            return Ok(());
        }
        if a <= 0 {
            break;
        }
    }
    same!("CloseCurrentFile", ref_unzCloseCurrentFile(p.c), unzCloseCurrentFile(p.r));
    Ok(())
}

fn check(z: &Zip, chunks: &[u32], sizes: (c_ulong, c_ulong, c_ulong), locate: &[u8]) -> Result<(), TestCaseError> {
    // a hang or crash in either side gives proptest nothing to report:
    // with UNZIP_TRACE set, every case is written there first
    if let Ok(p) = std::env::var("UNZIP_TRACE") {
        std::fs::write(p, format!("{z:#?}\n{chunks:?} {sizes:?} {locate:?}")).unwrap();
    }
    let bytes = build(z);
    let dir = std::env::temp_dir().join(format!("q3unzip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{:?}.zip", std::thread::current().id()).replace(['(', ')'], ""));
    std::fs::File::create(&path).unwrap().write_all(&bytes).unwrap();
    let cpath = CString::new(path.to_str().unwrap()).unwrap();
    unsafe {
        let c = ref_unzOpen(cpath.as_ptr());
        let r = unzOpen(cpath.as_ptr());
        same!("open", c.is_null(), r.is_null());
        if c.is_null() {
            return Ok(());
        }
        let p = Pair { c, r };
        compare_state(&p)?;
        let mut cg: unz_global_info = zeroed();
        let mut rg: unz_global_info = zeroed();
        same!(
            "GetGlobalInfo",
            ref_unzGetGlobalInfo(c, &mut cg as *mut _ as *mut c_void),
            unzGetGlobalInfo(r, &mut rg)
        );
        same!("global", (cg.number_entry, cg.size_comment), (rg.number_entry, rg.size_comment));
        let mut ccom = vec![0x55 as c_char; 2100];
        let mut rcom = vec![0x55 as c_char; 2100];
        let gsize = sizes.2 * 8;
        same!(
            "GetGlobalComment",
            ref_unzGetGlobalComment(c, ccom.as_mut_ptr(), gsize),
            unzGetGlobalComment(r, rcom.as_mut_ptr(), gsize)
        );
        same!("global comment", ccom, rcom);

        // walk every entry, reading each
        let mut err = same!("GoToFirstFile", ref_unzGoToFirstFile(c), unzGoToFirstFile(r));
        let mut positions = vec![];
        let mut n = 0;
        while err == 0 && n < 20 {
            compare_state(&p)?;
            compare_info(&p, sizes)?;
            let (mut cp, mut rp): (c_ulong, c_ulong) = (0, 0);
            same!(
                "GetCurrentFileInfoPosition",
                ref_unzGetCurrentFileInfoPosition(c, &mut cp),
                unzGetCurrentFileInfoPosition(r, &mut rp)
            );
            same!("position", cp, rp);
            positions.push(cp);
            compare_read(&p, chunks)?;
            err = same!("GoToNextFile", ref_unzGoToNextFile(c), unzGoToNextFile(r));
            n += 1;
        }
        compare_state(&p)?;

        // back to each by position, through a second handle as
        // FS_FOpenFileRead does: position the pak's handle, copy it over
        // the reopened one keeping its FILE, open the file there
        for &pos in positions.iter().rev() {
            let c2 = ref_unzReOpen(cpath.as_ptr(), c);
            let r2 = unzReOpen(cpath.as_ptr(), r);
            same!("ReOpen", c2.is_null(), r2.is_null());
            if c2.is_null() {
                continue;
            }
            same!(
                "SetCurrentFileInfoPosition",
                ref_unzSetCurrentFileInfoPosition(c, pos),
                unzSetCurrentFileInfoPosition(r, pos)
            );
            for (from, to) in [(c, c2), (r, r2)] {
                let to = to as *mut unz_s;
                let file = (*to).file;
                std::ptr::copy_nonoverlapping(from as *const unz_s, to, 1);
                (*to).file = file;
            }
            let p2 = Pair { c: c2, r: r2 };
            compare_state(&p2)?;
            compare_read(&p2, &[chunks[0].max(1), 7, 65536])?;
            same!("close 2", ref_unzClose(c2), unzClose(r2));
        }

        let name = CString::new(locate.to_vec()).unwrap();
        for case in 0..3 {
            // from the first file, so a miss has a position to restore
            same!("GoToFirstFile", ref_unzGoToFirstFile(c), unzGoToFirstFile(r));
            same!("LocateFile", ref_unzLocateFile(c, name.as_ptr(), case), unzLocateFile(r, name.as_ptr(), case));
            compare_state(&p)?;
        }
        same!("close", ref_unzClose(c), unzClose(r));
    }
    let _ = std::fs::remove_file(&path);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn zips(z in zip(),
            chunks in proptest::collection::vec(prop_oneof![1u32..20, 1u32..70_000, Just(65536u32)], 1..4),
            sizes in (0 as c_ulong..60, 0 as c_ulong..60, 0 as c_ulong..60),
            pick in any::<prop::sample::Index>(),
            other in proptest::collection::vec(prop_oneof![b'a'..=b'z', b'A'..=b'Z', Just(b'/')], 0..20)) {
        // a name that is in the zip, in another case, or not there
        let locate = if z.entries.is_empty() || other.len() % 3 == 0 {
            other
        } else {
            let mut n = z.entries[pick.index(z.entries.len())].name.clone();
            if other.len() % 3 == 1 {
                n.make_ascii_uppercase();
            }
            n
        };
        check(&z, &chunks, sizes, &locate)?;
    }

    #[test]
    fn names(a in proptest::collection::vec(1u8..=255, 0..20), b in proptest::collection::vec(1u8..=255, 0..20), case in 0 as c_int..3) {
        let (a, b) = (CString::new(a).unwrap(), CString::new(b).unwrap());
        unsafe {
            let x = ref_unzStringFileNameCompare(a.as_ptr(), b.as_ptr(), case);
            let y = unzStringFileNameCompare(a.as_ptr(), b.as_ptr(), case);
            // strcmp's magnitude is libc's own; only the sign is defined
            prop_assert_eq!(x.signum(), y.signum());
        }
    }
}

