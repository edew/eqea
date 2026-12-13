//! Reading pk3 (zip) files: the central directory once, at load, and an
//! entry's data, stored or deflated (miniz_oxide). It replaces unzip.c
//! (minizip 0.15 as id modified it) and the zlib 1.1.3 inflate in it.
//!
//! Every reader has its own position and inflate state, and reads the
//! shared file with pread, so open entries of one pk3 do not disturb each
//! other. In the C a non-unique open shared the pak's current file and
//! FILE position, so a second open cut the first one's reads over to the
//! second file.
//!
//! What files.c sees is otherwise unzip.c's: the same entries, in the
//! same order, stopping at the first one the central directory cannot
//! read; names cut to 256 bytes; the same read results, with the C's codes
//! for errors; an entry whose local header disagrees with its central
//! directory entry opens to reads that fail with UNZ_PARAMERROR.
//! On a broken deflate stream the bytes read before the error may differ.

use std::ffi::CStr;
use std::fs::File;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileExt;
use std::rc::Rc;

use miniz_oxide::inflate::stream::{inflate, InflateState};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

pub const UNZ_ERRNO: i32 = -1;
pub const UNZ_PARAMERROR: i32 = -102;
pub const UNZ_BADZIPFILE: i32 = -103;
const Z_STREAM_ERROR: i32 = -2;
const Z_DATA_ERROR: i32 = -3;
const Z_BUF_ERROR: i32 = -5;

/// The longest name kept, as files.c's MAX_ZPATH.
const MAX_NAME: usize = 256;
/// unzip.c searches this far back from the end for the central directory.
const MAX_BACK: u64 = 0xffff;
const READ_BUF: usize = 65536;

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// An entry of the central directory.
#[derive(Clone)]
pub struct Entry {
    /// the name as stored, cut to 256 bytes
    pub name: Vec<u8>,
    pub crc: u32,
    pub uncompressed_size: u32,
    compressed_size: u32,
    method: u16,
    /// the name's stored length, before the cut
    name_len: u16,
    /// where its local header starts in the file
    local_header: u64,
}

/// An open pk3.
#[derive(Clone)]
pub struct Zip {
    file: Rc<File>,
    /// the count the end record gives, which can be more than `entries`
    pub number_entry: usize,
    pub entries: q3shared::Shared<Entry>,
}

impl Zip {
    /// Opens a zip and reads its central directory; None if it can't be
    /// opened or isn't a zip.
    pub fn open(path: &CStr) -> Option<Zip> {
        let file = File::open(std::ffi::OsStr::from_bytes(path.to_bytes())).ok()?;
        let size = file.metadata().ok()?.len();

        // the end record: the last signature in the last 64 KB, all four
        // bytes inside it, and not at the start of the file
        let back = size.min(MAX_BACK);
        let mut tail = vec![0u8; back as usize];
        file.read_exact_at(&mut tail, size - back).ok()?;
        let at = tail.windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let central_pos = size - back + at as u64;
        if central_pos == 0 {
            return None;
        }
        // the fields past the end of the file read as 0
        let mut end = [0u8; 22];
        let have = (tail.len() - at).min(22);
        end[..have].copy_from_slice(&tail[at..at + have]);

        let number_disk = u16_at(&end, 4);
        let number_disk_with_cd = u16_at(&end, 6);
        let number_entry = u16_at(&end, 8);
        let number_entry_cd = u16_at(&end, 10);
        let size_cd = u32_at(&end, 12) as u64;
        let offset_cd = u32_at(&end, 16) as u64;
        if number_entry != number_entry_cd || number_disk != 0 || number_disk_with_cd != 0 {
            return None;
        }
        if central_pos < offset_cd + size_cd {
            return None;
        }
        // bytes before the zip, as in a self-extracting archive
        let before = central_pos - (offset_cd + size_cd);

        let mut cd = vec![0u8; size_cd as usize];
        file.read_exact_at(&mut cd, offset_cd + before).ok()?;
        let mut entries = Vec::with_capacity(number_entry as usize);
        let mut p = 0;
        for _ in 0..number_entry {
            if p + 46 > cd.len() || u32_at(&cd, p) != 0x02014b50 {
                break;
            }
            let name_len = u16_at(&cd, p + 28) as usize;
            let extra_len = u16_at(&cd, p + 30) as usize;
            let comment_len = u16_at(&cd, p + 32) as usize;
            if p + 46 + name_len > cd.len() {
                break;
            }
            entries.push(Entry {
                name: cd[p + 46..p + 46 + name_len.min(MAX_NAME)].to_vec(),
                name_len: name_len as u16,
                method: u16_at(&cd, p + 10),
                crc: u32_at(&cd, p + 16),
                compressed_size: u32_at(&cd, p + 20),
                uncompressed_size: u32_at(&cd, p + 24),
                local_header: u32_at(&cd, p + 42) as u64 + before,
            });
            p += 46 + name_len + extra_len + comment_len;
        }
        Some(Zip { file: Rc::new(file), number_entry: number_entry as usize, entries: entries.into() })
    }

    /// A reader of entry `i`, at its start.
    pub fn open_entry(&self, i: usize) -> Reader {
        let e = &self.entries[i];
        let mut r = Reader {
            file: self.file.clone(),
            method: e.method,
            crc: e.crc,
            compressed_size: e.compressed_size,
            uncompressed_size: e.uncompressed_size,
            name_len: e.name_len,
            local_header: e.local_header,
            stream: None,
        };
        r.rewind();
        r
    }
}

/// An entry being read.
#[derive(Clone)]
pub struct Reader {
    file: Rc<File>,
    method: u16,
    crc: u32,
    compressed_size: u32,
    uncompressed_size: u32,
    name_len: u16,
    local_header: u64,
    /// None when the local header did not check out
    stream: Option<Stream>,
}

#[derive(Clone)]
struct Stream {
    /// the next compressed byte in the file
    pos: u64,
    rest_compressed: u32,
    rest_uncompressed: u32,
    total_out: u32,
    inflate: Option<Box<InflateState>>,
    buf: Vec<u8>,
    start: usize,
    end: usize,
}

impl Reader {
    /// Back to the start of the entry: 0, or UNZ_BADZIPFILE if its local
    /// header does not match its central directory entry.
    pub fn rewind(&mut self) -> i32 {
        self.stream = None;
        let mut h = [0u8; 30];
        if self.file.read_exact_at(&mut h, self.local_header).is_err() {
            // unzip.c reads 0 past the end, so the magic fails
            return UNZ_BADZIPFILE;
        }
        let flags = u16_at(&h, 6);
        let sizes_follow = flags & 8 != 0;
        let ok = u32_at(&h, 0) == 0x04034b50
            && u16_at(&h, 8) == self.method
            && (self.method == 0 || self.method == 8)
            && (sizes_follow
                || (u32_at(&h, 14) == self.crc
                    && u32_at(&h, 18) == self.compressed_size
                    && u32_at(&h, 22) == self.uncompressed_size))
            && u16_at(&h, 26) == self.name_len;
        if !ok {
            return UNZ_BADZIPFILE;
        }
        let name_len = u16_at(&h, 26) as u64;
        let extra_len = u16_at(&h, 28) as u64;
        self.stream = Some(Stream {
            pos: self.local_header + 30 + name_len + extra_len,
            rest_compressed: self.compressed_size,
            rest_uncompressed: self.uncompressed_size,
            total_out: 0,
            inflate: (self.method != 0).then(|| InflateState::new_boxed(DataFormat::Raw)),
            buf: vec![0; READ_BUF],
            start: 0,
            end: 0,
        });
        0
    }

    /// unzReadCurrentFile: the count read into `out`, 0 at the end, or a
    /// negative error.
    pub fn read(&mut self, out: &mut [u8]) -> i32 {
        let Some(s) = self.stream.as_mut() else {
            return UNZ_PARAMERROR;
        };
        if out.is_empty() {
            return 0;
        }
        let want = out.len().min(s.rest_uncompressed as usize);
        let mut done = 0;
        let mut err = 0;
        while done < want {
            if s.start == s.end && s.rest_compressed > 0 {
                let n = (s.rest_compressed as usize).min(READ_BUF);
                if self.file.read_exact_at(&mut s.buf[..n], s.pos).is_err() {
                    return UNZ_ERRNO;
                }
                s.pos += n as u64;
                s.rest_compressed -= n as u32;
                s.start = 0;
                s.end = n;
            }
            let input = &s.buf[s.start..s.end];
            let output = &mut out[done..want];
            let (used, made) = match &mut s.inflate {
                None => {
                    let n = input.len().min(output.len());
                    if n == 0 {
                        // stored data shorter than its sizes say
                        break;
                    }
                    output[..n].copy_from_slice(&input[..n]);
                    (n, n)
                }
                Some(st) => {
                    let r = inflate(st, input, output, MZFlush::Sync);
                    err = match r.status {
                        Ok(MZStatus::Ok) => 0,
                        Ok(MZStatus::StreamEnd) => 1,
                        Ok(MZStatus::NeedDict) | Err(MZError::Data) => Z_DATA_ERROR,
                        Err(MZError::Buf) => Z_BUF_ERROR,
                        Err(_) => Z_STREAM_ERROR,
                    };
                    (r.bytes_consumed, r.bytes_written)
                }
            };
            s.start += used;
            s.rest_uncompressed -= made as u32;
            s.total_out = s.total_out.wrapping_add(made as u32);
            done += made;
            if err == 1 {
                return done as i32;
            }
            if err != 0 {
                return err;
            }
        }
        done as i32
    }

    /// unztell: the position in the uncompressed data.
    pub fn tell(&self) -> i32 {
        match &self.stream {
            Some(s) => s.total_out as i32,
            None => UNZ_PARAMERROR,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zip of stored and deflated entries, after `junk` bytes.
    fn build(junk: usize, files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut z = vec![0xaa; junk];
        let mut cd = Vec::new();
        for (name, data, deflate) in files {
            let packed = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
            let method: u16 = if *deflate { 8 } else { 0 };
            let crc = data.iter().fold(0u32, |a, &b| a.rotate_left(5) ^ b as u32);
            let offset = (z.len() - junk) as u32;
            let mut head = Vec::new();
            head.extend(0x04034b50u32.to_le_bytes());
            head.extend([20, 0, 0, 0]);
            head.extend(method.to_le_bytes());
            head.extend([0; 4]);
            head.extend(crc.to_le_bytes());
            head.extend((packed.len() as u32).to_le_bytes());
            head.extend((data.len() as u32).to_le_bytes());
            head.extend((name.len() as u16).to_le_bytes());
            head.extend(0u16.to_le_bytes());
            z.extend(&head);
            z.extend(name.as_bytes());
            z.extend(&packed);
            cd.extend(0x02014b50u32.to_le_bytes());
            cd.extend([20, 0]);
            cd.extend(&head[4..]);
            cd.extend([0; 10]); // comment length, disk, attributes
            cd.extend(offset.to_le_bytes());
            cd.extend(name.as_bytes());
        }
        let cd_offset = (z.len() - junk) as u32;
        z.extend(&cd);
        z.extend(0x06054b50u32.to_le_bytes());
        z.extend([0; 4]);
        z.extend((files.len() as u16).to_le_bytes());
        z.extend((files.len() as u16).to_le_bytes());
        z.extend((cd.len() as u32).to_le_bytes());
        z.extend(cd_offset.to_le_bytes());
        z.extend([0; 2]);
        z
    }

    fn open(bytes: &[u8], tag: &str) -> Zip {
        let path = std::env::temp_dir().join(format!("q3zip-{}-{tag}.pk3", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let c = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        let zip = Zip::open(&c).unwrap();
        std::fs::remove_file(&path).unwrap();
        zip
    }

    #[test]
    fn reads_stored_and_deflated_entries() {
        let big: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let bytes = build(5, &[("a.txt", b"hello", false), ("maps/big.bsp", &big, true), ("empty", b"", false)]);
        let zip = open(&bytes, "read");
        assert_eq!(zip.number_entry, 3);
        let names: Vec<&[u8]> = zip.entries.iter().map(|e| &e.name[..]).collect();
        assert_eq!(names, [&b"a.txt"[..], b"maps/big.bsp", b"empty"]);

        let mut r = zip.open_entry(0);
        let mut buf = [0u8; 16];
        assert_eq!(r.read(&mut buf), 5);
        assert_eq!(&buf[..5], b"hello");
        assert_eq!(r.read(&mut buf), 0);

        // two readers of one pk3 at once, in odd-sized pieces
        let mut a = zip.open_entry(1);
        let mut b = zip.open_entry(1);
        let (mut got_a, mut got_b) = (Vec::<u8>::new(), Vec::<u8>::new());
        let mut piece = vec![0u8; 7777];
        loop {
            let n = a.read(&mut piece);
            assert!(n >= 0);
            got_a.extend(&piece[..n as usize]);
            let m = b.read(&mut piece[..1000]);
            got_b.extend(&piece[..m as usize]);
            if n == 0 {
                break;
            }
        }
        while let n @ 1.. = b.read(&mut piece) {
            got_b.extend(&piece[..n as usize]);
        }
        assert_eq!(got_a, big);
        assert_eq!(got_b, big);
        assert_eq!(a.tell(), big.len() as i32);

        assert_eq!(a.rewind(), 0);
        assert_eq!(a.tell(), 0);
        assert_eq!(a.read(&mut buf), 16);
        assert_eq!(&buf[..], &big[..16]);

        assert_eq!(zip.open_entry(2).read(&mut buf), 0);
    }

    #[test]
    fn a_bad_local_header_fails_reads() {
        let mut bytes = build(0, &[("a", b"abc", false)]);
        bytes[0] = b'X';
        let zip = open(&bytes, "bad");
        let mut r = zip.open_entry(0);
        assert_eq!(r.read(&mut [0u8; 4]), UNZ_PARAMERROR);
        assert_eq!(r.tell(), UNZ_PARAMERROR);
    }
}
