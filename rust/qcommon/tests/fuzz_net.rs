//! Property and fuzz tests of the rest of qcommon's parsers (plain
//! `#[test]`s on q3core's PRNG, no fuzz framework):
//!
//! - net_chan.c: random message lengths through `Netchan_Transmit` (client to
//!   server over loopback, fragmenting at 1300 bytes) and `Netchan_Process`
//!   reassemble exactly; ordering and duplicates; garbage and mutated
//!   packets.
//! - the pk3 central directory (`Zip::open`) on mutated tiny zips built here.
//! - md4 (chunking independence, known vectors).
//! - `COM_Parse`, `Cmd_TokenizeString` and cvars on random text.
//!
//! Every failing assertion prints its seed and iteration; `Rng::new(seed)`
//! replays it. Run the long version with
//!
//!     Q3_FUZZ_ITERS=200000 cargo test --release -p qcommon --test fuzz_net

use q3core::prng::{guarded, iterations, seed, Rng};
use q3types::{msg_t, netadr_t, netchan_t};
use qcommon::cmd::{Cmd_Argc, Cmd_Argv, Cmd_TokenizeString};
use qcommon::cvar::{Cvar_Get, Cvar_Set, Cvar_VariableString};
use qcommon::md4::{block_checksum, md4};
use qcommon::msg::*;
use qcommon::net_chan::{
    NET_GetLoopPacket, Netchan_Init, Netchan_Process, Netchan_Setup, Netchan_Transmit, Netchan_TransmitNextFragment,
    NA_LOOPBACK, NS_CLIENT, NS_SERVER,
};
use qcommon::zip::Zip;
use q3shared::q_shared::COM_ParseExt;
use std::ffi::{c_char, c_int, CString};

const FRAGMENT_SIZE: usize = 1300;
const MAX_MSGLEN: usize = 16384;

fn loopback() -> netadr_t {
    netadr_t { type_: NA_LOOPBACK, ..Default::default() }
}

fn pair() -> (netchan_t, netchan_t) {
    Netchan_Init(27960).unwrap();
    let (mut c, mut s) = (netchan_t::default(), netchan_t::default());
    Netchan_Setup(NS_CLIENT, &mut c, loopback(), 1234);
    Netchan_Setup(NS_SERVER, &mut s, loopback(), 1234);
    (c, s)
}

/// Lengths that matter: around multiples of the fragment size.
fn length(r: &mut Rng, max: usize) -> usize {
    let n = match r.below(5) {
        0 => r.below(FRAGMENT_SIZE + 3),
        1 => FRAGMENT_SIZE * (1 + r.below(12)) + r.below(3) - 1,
        2 => r.below(max + 1),
        3 => r.below(4000),
        _ => max - r.below(8),
    };
    n.min(max)
}

/// Sends `data` from `c`, hands every packet to `s`; returns what `s`
/// reassembled (None if no packet completed a message).
fn send_receive(c: &mut netchan_t, s: &mut netchan_t, data: &[u8], recv_size: usize) -> Option<Vec<u8>> {
    Netchan_Transmit(c, data).unwrap();
    while c.unsentFragments != 0 {
        Netchan_TransmitNextFragment(c).unwrap();
    }
    let mut got = None;
    let mut msg = msg_t::with_capacity(recv_size as c_int);
    while let Some(_from) = NET_GetLoopPacket(NS_SERVER, &mut msg) {
        let fragmented = msg.data[3] & 0x80 != 0;
        if Netchan_Process(s, &mut msg).unwrap() != 0 {
            assert!(got.is_none(), "two messages from one send");
            let from = if fragmented { 4 } else { msg.readcount as usize };
            got = Some(msg.data[from..msg.cursize as usize].to_vec());
        }
    }
    got
}

#[test]
fn netchan_roundtrip() {
    let n = iterations(1500);
    let (mut c, mut s) = pair();
    for i in 0..n {
        let sd = seed(0x4e7, i);
        let mut r = Rng::new(sd);
        // MAX_MSGLEN - 4 is the most a MAX_MSGLEN buffer reassembles
        let len = length(&mut r, MAX_MSGLEN - 4);
        let data = r.bytes(len);
        let out_seq = c.outgoingSequence;
        let got = guarded(sd, i, || send_receive(&mut c, &mut s, &data, MAX_MSGLEN));
        assert_eq!(got.as_deref(), Some(&data[..]), "seed={sd:#x} iter={i} len={len}");
        assert_eq!(s.incomingSequence, out_seq, "seed={sd:#x} iter={i}");
        assert_eq!(c.outgoingSequence, out_seq + 1, "seed={sd:#x} iter={i}");
        assert_eq!(s.dropped, 0, "seed={sd:#x} iter={i}");
        assert_eq!(s.fragmentLength, 0, "seed={sd:#x} iter={i}");
    }
}

#[test]
fn netchan_largest_messages_with_room() {
    // up to MAX_MSGLEN with a buffer that holds it and the sequence number
    let (mut c, mut s) = pair();
    for len in [MAX_MSGLEN - 3, MAX_MSGLEN - 1, MAX_MSGLEN] {
        let data: Vec<u8> = (0..len).map(|i| (i * 7) as u8).collect();
        let got = send_receive(&mut c, &mut s, &data, MAX_MSGLEN + 16);
        assert_eq!(got.as_deref(), Some(&data[..]), "len {len}");
    }
    // too long is an error, not a panic
    assert!(Netchan_Transmit(&mut c, &vec![0u8; MAX_MSGLEN + 1]).is_err());
}

#[test]
fn netchan_duplicates_and_reordering_are_dropped() {
    let (mut c, mut s) = pair();
    let a = send_receive(&mut c, &mut s, b"first", MAX_MSGLEN).unwrap();
    assert_eq!(a, b"first");
    // replay of the same packet: out of order
    Netchan_Transmit(&mut c, b"second").unwrap();
    let mut msg = msg_t::with_capacity(MAX_MSGLEN as c_int);
    NET_GetLoopPacket(NS_SERVER, &mut msg).unwrap();
    let copy = msg.clone();
    assert_eq!(Netchan_Process(&mut s, &mut msg).unwrap(), 1);
    let mut again = copy.clone();
    assert_eq!(Netchan_Process(&mut s, &mut again).unwrap(), 0);
    // a skipped packet counts as dropped
    c.outgoingSequence += 3;
    let got = send_receive(&mut c, &mut s, b"after a gap", MAX_MSGLEN).unwrap();
    assert_eq!(got, b"after a gap");
    assert_eq!(s.dropped, 3);
}

#[test]
fn netchan_fragments_out_of_order_are_dropped_cleanly() {
    let n = iterations(500);
    let (mut c, mut s) = pair();
    for i in 0..n {
        let sd = seed(0x4e8, i);
        let mut r = Rng::new(sd);
        let len = FRAGMENT_SIZE * (2 + r.below(5)) + r.below(FRAGMENT_SIZE);
        let data = r.bytes(len);
        Netchan_Transmit(&mut c, &data).unwrap();
        while c.unsentFragments != 0 {
            Netchan_TransmitNextFragment(&mut c).unwrap();
        }
        let mut packets = Vec::new();
        let mut msg = msg_t::with_capacity(MAX_MSGLEN as c_int);
        while NET_GetLoopPacket(NS_SERVER, &mut msg).is_some() {
            packets.push(msg.bytes().to_vec());
        }
        // lose, duplicate and swap some of them
        let mut order: Vec<usize> = (0..packets.len()).collect();
        for _ in 0..r.below(4) {
            match r.below(3) {
                0 if order.len() > 1 => {
                    let k = r.below(order.len());
                    order.remove(k);
                }
                1 => {
                    let k = r.below(order.len());
                    order.insert(k, order[k]);
                }
                _ if order.len() > 1 => {
                    let (a, b) = (r.below(order.len()), r.below(order.len()));
                    order.swap(a, b);
                }
                _ => {}
            }
        }
        let intact = order == (0..packets.len()).collect::<Vec<_>>();
        let mut completed = 0;
        for &k in &order {
            let mut m = msg_t::from_bytes(&packets[k], MAX_MSGLEN as c_int);
            if guarded(sd, i, || Netchan_Process(&mut s, &mut m).unwrap()) != 0 {
                completed += 1;
                let got = &m.data[4..m.cursize as usize];
                assert_eq!(got, &data[..], "seed={sd:#x} iter={i}: a reassembled message is wrong");
            }
        }
        if intact {
            assert_eq!(completed, 1, "seed={sd:#x} iter={i}");
        } else {
            assert!(completed <= 1, "seed={sd:#x} iter={i}");
        }
        // resynchronise for the next round
        s.incomingSequence = c.outgoingSequence - 1;
        s.fragmentLength = 0;
    }
}

#[test]
fn netchan_process_on_garbage_and_mutated_packets() {
    let n = iterations(4000);
    let (mut c, mut s) = pair();
    for i in 0..n {
        let sd = seed(0x4e9, i);
        let mut r = Rng::new(sd);
        let bytes = if r.below(3) == 0 {
            let len = r.below(1500);
            r.bytes(len)
        } else {
            // a valid packet (fragment or whole), mutated
            let len = length(&mut r, 6000);
            let data = r.bytes(len);
            Netchan_Transmit(&mut c, &data).unwrap();
            while c.unsentFragments != 0 {
                Netchan_TransmitNextFragment(&mut c).unwrap();
            }
            let mut msg = msg_t::with_capacity(MAX_MSGLEN as c_int);
            let mut all = Vec::new();
            while NET_GetLoopPacket(NS_SERVER, &mut msg).is_some() {
                all.push(msg.bytes().to_vec());
            }
            let k = r.below(all.len());
            r.mutate(&all[k])
        };
        let maxsize = [MAX_MSGLEN, 1400, 64, 8][r.below(4)];
        let mut m = msg_t::with_capacity(maxsize.max(bytes.len()) as c_int);
        m.data[..bytes.len()].copy_from_slice(&bytes);
        m.cursize = bytes.len() as c_int;
        m.maxsize = maxsize as c_int;
        for chan in [&mut s, &mut c] {
            if r.below(8) == 0 {
                chan.incomingSequence = r.next_u32() as i32;
                chan.fragmentLength = r.below(MAX_MSGLEN) as c_int;
                chan.fragmentSequence = r.next_u32() as i32;
            }
            let mut mm = m.clone();
            // an Err (a ComError) is fine
            let _ = guarded(sd, i, || Netchan_Process(chan, &mut mm));
        }
        // keep the channels usable
        s.fragmentLength = 0;
        s.incomingSequence = c.outgoingSequence - 1;
        c.fragmentLength = 0;
    }
}

// ---- pk3 ----------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// A zip of stored and deflated entries, after `junk` bytes.
fn build_zip(junk: usize, files: &[(String, Vec<u8>, bool)]) -> Vec<u8> {
    let mut z = vec![0xaa; junk];
    let mut cd = Vec::new();
    for (name, data, deflate) in files {
        let packed = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.clone() };
        let method: u16 = if *deflate { 8 } else { 0 };
        let crc = crc32(data);
        let offset = (z.len() - junk) as u32;
        let mut head = Vec::new();
        head.extend(0x04034b50u32.to_le_bytes());
        head.extend([20, 0, 0, 0]);
        head.extend(method.to_le_bytes());
        head.extend([0, 0, 0, 0]);
        head.extend(crc.to_le_bytes());
        head.extend((packed.len() as u32).to_le_bytes());
        head.extend((data.len() as u32).to_le_bytes());
        head.extend((name.len() as u16).to_le_bytes());
        head.extend([0, 0]);
        head.extend(name.as_bytes());
        z.extend(&head);
        z.extend(&packed);
        cd.extend(0x02014b50u32.to_le_bytes());
        cd.extend([20, 0, 20, 0, 0, 0]);
        cd.extend(method.to_le_bytes());
        cd.extend([0, 0, 0, 0]);
        cd.extend(crc.to_le_bytes());
        cd.extend((packed.len() as u32).to_le_bytes());
        cd.extend((data.len() as u32).to_le_bytes());
        cd.extend((name.len() as u16).to_le_bytes());
        cd.extend([0u8; 12]);
        cd.extend(offset.to_le_bytes());
        cd.extend(name.as_bytes());
    }
    let cd_offset = (z.len() - junk) as u32;
    z.extend(&cd);
    z.extend(0x06054b50u32.to_le_bytes());
    z.extend([0, 0, 0, 0]);
    z.extend((files.len() as u16).to_le_bytes());
    z.extend((files.len() as u16).to_le_bytes());
    z.extend((cd.len() as u32).to_le_bytes());
    z.extend(cd_offset.to_le_bytes());
    z.extend([0, 0]);
    z
}

fn temp_file(tag: &str) -> std::path::PathBuf {
    let t = format!("{:?}", std::thread::current().id()).replace(['(', ')'], "");
    std::env::temp_dir().join(format!("q3fuzz-{}-{tag}-{t}.pk3", std::process::id()))
}

fn open_zip(path: &std::path::Path, bytes: &[u8]) -> Option<Zip> {
    std::fs::write(path, bytes).unwrap();
    Zip::open(&CString::new(path.to_str().unwrap()).unwrap())
}

/// Reads the entry to its end, with a bound on the calls.
fn read_entry(z: &Zip, i: usize) -> Vec<u8> {
    let mut rd = z.open_entry(i);
    let mut out = Vec::new();
    let mut buf = vec![0u8; 4096];
    for _ in 0..2000 {
        let n = rd.read(&mut buf);
        if n <= 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
        if out.len() > 1 << 24 {
            break;
        }
    }
    let _ = rd.tell();
    let _ = rd.rewind();
    out
}

fn random_files(r: &mut Rng) -> Vec<(String, Vec<u8>, bool)> {
    (0..1 + r.below(5))
        .map(|k| {
            let len = r.below(3000);
            // compressible and incompressible contents
            let data: Vec<u8> =
                if r.bool() { r.bytes(len) } else { (0..len).map(|_| b"abcd "[r.below(5)]).collect() };
            (format!("dir{}/file{k}.txt", r.below(3)), data, r.bool())
        })
        .collect()
}

#[test]
fn zip_roundtrip() {
    let path = temp_file("rt");
    let n = iterations(300);
    for i in 0..n {
        let sd = seed(0x21b, i);
        let mut r = Rng::new(sd);
        let files = random_files(&mut r);
        let junk = if r.below(4) == 0 { r.below(100) } else { 0 };
        let bytes = build_zip(junk, &files);
        let z = open_zip(&path, &bytes).unwrap_or_else(|| panic!("seed={sd:#x} iter={i}: not opened"));
        assert_eq!(z.entries.len(), files.len(), "seed={sd:#x} iter={i}");
        for (k, (name, data, _)) in files.iter().enumerate() {
            assert_eq!(&z.entries[k].name, name.as_bytes(), "seed={sd:#x} iter={i}");
            assert_eq!(z.entries[k].uncompressed_size as usize, data.len());
            assert_eq!(&read_entry(&z, k), data, "seed={sd:#x} iter={i} entry={k}");
        }
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn zip_mutated_central_directory_and_data() {
    let path = temp_file("mut");
    let n = iterations(1500);
    for i in 0..n {
        let sd = seed(0x21c, i);
        let mut r = Rng::new(sd);
        let files = random_files(&mut r);
        let good = build_zip(0, &files);
        let bad = if r.below(4) == 0 {
            // a mutation in the last 100 bytes: the end record and the directory
            let at = good.len().saturating_sub(100);
            let mut v = good.clone();
            let tail = r.mutate(&good[at..]);
            v.truncate(at);
            v.extend(tail);
            v
        } else {
            r.mutate(&good)
        };
        guarded(sd, i, || {
            if let Some(z) = open_zip(&path, &bad) {
                assert!(z.entries.len() <= z.number_entry);
                for k in 0..z.entries.len().min(16) {
                    let _ = read_entry(&z, k);
                }
            }
        });
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn zip_random_bytes() {
    let path = temp_file("rnd");
    let n = iterations(500);
    for i in 0..n {
        let sd = seed(0x21d, i);
        let mut r = Rng::new(sd);
        let len = r.below(400);
        let mut v = r.bytes(len);
        if len > 30 && r.bool() {
            // an end record with random fields
            let at = r.below(len - 22);
            v[at..at + 4].copy_from_slice(b"PK\x05\x06");
        }
        guarded(sd, i, || {
            let _ = open_zip(&path, &v);
        });
    }
    let _ = std::fs::remove_file(path);
}

// ---- md4 -----------------------------------------------------------------------

fn hex(d: [u8; 16]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn md4_known_vectors_and_chunking() {
    // RFC 1320
    assert_eq!(hex(md4(&[b""])), "31d6cfe0d16ae931b73c59d7e0c089c0");
    assert_eq!(hex(md4(&[b"a"])), "bde52cb31de33e46245e05fbdbd6fb24");
    assert_eq!(hex(md4(&[b"abc"])), "a448017aaf21d8525fc10ae87aa6729d");
    assert_eq!(hex(md4(&[b"message digest"])), "d9130a8164549fe818874806e1c7014b");
    let n = iterations(2000);
    for i in 0..n {
        let sd = seed(0x3d4, i);
        let mut r = Rng::new(sd);
        let len = r.below(600);
        let data = r.bytes(len);
        let whole = md4(&[&data]);
        // any split into parts gives the same digest
        let (a, rest) = data.split_at(r.below(len + 1));
        let (b, c) = rest.split_at(r.below(rest.len() + 1));
        assert_eq!(md4(&[a, b, c]), whole, "seed={sd:#x} iter={i}");
        assert_eq!(block_checksum(&[a, b, c]), block_checksum(&[&data]), "seed={sd:#x} iter={i}");
    }
}

// ---- COM_Parse, Cmd_TokenizeString, cvars -----------------------------------------

const SNIPPETS: &[&str] = &[
    "set", "seta", "bind", "\"", "\"quoted text\"", "//", "/*", "*/", "\n", "\r\n", " ", "\t", ";", "\\", "{", "}",
    "map q3dm1", "cg_fov 90", "vstr", "$", "%s", "\"unterminated", "/* unterminated", "0x", "-1", "1e999",
];

fn random_text(r: &mut Rng, snippets: &[&str]) -> Vec<u8> {
    let mut v = Vec::new();
    for _ in 0..r.below(40) {
        match r.below(4) {
            0 => {
                let k = r.below(10);
                v.extend(r.bytes(k).into_iter().filter(|&b| b != 0))
            }
            _ => v.extend_from_slice(r.pick(snippets).as_bytes()),
        }
        if r.bool() {
            v.push(b' ');
        }
    }
    v.retain(|&b| b != 0);
    v
}

#[test]
fn com_parse_terminates_and_stays_in_bounds() {
    let n = iterations(5000);
    for i in 0..n {
        let sd = seed(0xc0a, i);
        let mut r = Rng::new(sd);
        let mut text = random_text(&mut r, SNIPPETS);
        text.push(0);
        let chars: Vec<c_char> = text.iter().map(|&b| b as c_char).collect();
        guarded(sd, i, || {
            let mut cursor = Some(&chars[..]);
            let mut tokens = 0;
            while cursor.is_some() {
                let before = cursor.map_or(0, |c| c.len());
                let tok = COM_ParseExt(&mut cursor, r.bool());
                assert!(tok.as_bytes().len() <= 1024);
                tokens += 1;
                // each call consumes input or ends it
                if let Some(c) = cursor {
                    if tok.as_bytes().is_empty() && c.len() == before && c.first() != Some(&0) {
                        // an empty token that moved nowhere is only the line-break stop:
                        // the next call (with breaks allowed) must move
                        let mut c2 = cursor;
                        let t2 = COM_ParseExt(&mut c2, true);
                        assert!(t2.as_bytes().len() > 0 || c2.map_or(true, |c| c.len() < before), "stuck");
                    }
                }
                assert!(tokens <= chars.len() + 2, "no progress");
            }
        });
    }
}

#[test]
fn tokenize_string_on_random_text() {
    let n = iterations(5000);
    for i in 0..n {
        let sd = seed(0xc0b, i);
        let mut r = Rng::new(sd);
        let mut text = random_text(&mut r, SNIPPETS);
        if r.below(10) == 0 {
            // very long, to meet the token buffer limits
            let big = text.clone();
            for _ in 0..r.below(300) {
                text.extend_from_slice(&big);
                text.push(b' ');
            }
        }
        let text = CString::new(text).unwrap();
        guarded(sd, i, || {
            Cmd_TokenizeString(&text);
            let argc = Cmd_Argc();
            assert!((0..=1024).contains(&argc), "argc {argc}");
            for k in 0..argc + 2 {
                let _ = Cmd_Argv(k);
            }
        });
    }
}

#[test]
fn cvar_get_set_on_random_strings() {
    let n = iterations(3000);
    for i in 0..n {
        let sd = seed(0xc0c, i);
        let mut r = Rng::new(sd);
        let s = |r: &mut Rng, max: usize| {
            let mut v: Vec<u8> = (0..r.below(max)).map(|_| b"abc_XYZ019\\\";/ \n"[r.below(16)]).collect();
            if r.below(10) == 0 {
                v.extend(r.bytes(4).into_iter().filter(|&b| b != 0));
            }
            CString::new(v).unwrap()
        };
        let name = if r.bool() { s(&mut r, 20) } else { CString::new(format!("fuzzvar{}", r.below(50))).unwrap() };
        let value = s(&mut r, 40);
        guarded(sd, i, || {
            // an error (ComError) is fine
            if Cvar_Get(&name, &value, r.below(1 << 14) as c_int).is_ok() {
                let _ = Cvar_Set(&name, &s(&mut r, 40));
                let _ = Cvar_VariableString(&name);
            }
        });
    }
}

#[test]
fn msg_and_parse_agree_on_cstring_roundtrip() {
    // a string written to a message and read back parses to the same tokens
    let n = iterations(500);
    for i in 0..n {
        let sd = seed(0xc0d, i);
        let mut r = Rng::new(sd);
        let text: Vec<u8> = random_text(&mut r, SNIPPETS).into_iter().filter(|&b| b < 128 && b != b'%').collect();
        let c = CString::new(text.clone()).unwrap();
        if text.len() >= 1024 {
            continue;
        }
        let mut m = msg_t::with_capacity(4096);
        MSG_WriteString(&mut m, &c).unwrap();
        m.readcount = 0;
        m.bit = 0;
        assert_eq!(MSG_ReadString(&mut m).unwrap(), c, "seed={sd:#x} iter={i}");
    }
}
