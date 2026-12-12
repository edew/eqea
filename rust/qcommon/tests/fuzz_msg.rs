//! Property and fuzz tests of msg.c and huffman.c (no fuzz framework: plain
//! `#[test]`s on q3core's deterministic PRNG).
//!
//! Round trips: `MSG_WriteBits`/`MSG_ReadBits` of random widths, the typed
//! writers and readers (bitstream and OOB), `Huff_Compress`/`Huff_Decompress`,
//! delta entity and player states (including removal and unchanged
//! entities), and a random walk of usercmds with and without keys.
//! Robustness: the readers on random bytes and on mutated valid messages
//! must return a value or a `ComError`, never panic or hang.
//!
//! Every failing assertion prints its seed and iteration; `Rng::new(seed)`
//! replays it. Run the long version with
//!
//!     Q3_FUZZ_ITERS=1000000 cargo test --release -p qcommon --test fuzz_msg

use q3core::prng::{guarded, iterations, seed, Rng};
use q3types::*;
use q3zero::{Pack, PackExt};
use qcommon::huffman::{Huff_Compress, Huff_Decompress};
use qcommon::msg::*;
use std::ffi::{c_int, CString};

const ES: usize = std::mem::size_of::<entityState_t>();
const PS: usize = std::mem::size_of::<playerState_t>();

fn msg(size: c_int) -> msg_t {
    let mut m = msg_t::with_capacity(0);
    MSG_Init(&mut m, size);
    m
}

fn rewind(m: &mut msg_t) {
    m.readcount = 0;
    m.bit = 0;
}

/// A value with `bits` significant bits, sometimes at an extreme.
fn value_of_width(r: &mut Rng, bits: u32) -> u32 {
    let mask = if bits >= 32 { u32::MAX } else { (1u32 << bits) - 1 };
    match r.below(6) {
        0 => 0,
        1 => mask,
        2 => 1,
        _ => r.next_u32() & mask,
    }
}

#[test]
fn bits_roundtrip() {
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0xb175, i);
        let mut r = Rng::new(s);
        let mut m = msg(1 << 16);
        let mut written = Vec::new();
        for _ in 0..1 + r.below(100) {
            // widths 1..=32, and negative ones for signed values
            let bits = 1 + r.below(32) as i32;
            let signed = bits <= 31 && r.below(4) == 0;
            let v = value_of_width(&mut r, bits as u32);
            let (arg, expect) = if signed {
                // the C sign-extends from the last whole byte of the width
                // (`bits -= nbits` before the test), so only widths of whole
                // bytes round trip; others must just not panic
                let sext = if bits % 8 == 0 {
                    let sh = 32 - bits;
                    Some(((v << sh) as i32) >> sh)
                } else {
                    None
                };
                (-bits, sext)
            } else {
                (bits, Some(v as i32))
            };
            let input = if signed && bits % 8 == 0 { expect.unwrap() } else { v as i32 };
            MSG_WriteBits(&mut m, input, arg).unwrap();
            written.push((arg, expect));
        }
        assert_eq!(m.overflowed, 0, "seed={s:#x} iter={i}");
        rewind(&mut m);
        for (k, (arg, expect)) in written.iter().enumerate() {
            let got = MSG_ReadBits(&mut m, *arg).unwrap();
            if let Some(e) = expect {
                assert_eq!(got, *e, "seed={s:#x} iter={i} field={k} bits={arg}");
            }
        }
    }
}

#[test]
fn bad_bit_widths_are_errors() {
    let mut m = msg(64);
    for bits in [0, -32, 33, -33, 100, i32::MIN, i32::MAX] {
        assert!(MSG_WriteBits(&mut m, 5, bits).is_err(), "write {bits}");
    }
    let mut o = msg(64);
    o.oob = 1;
    for bits in [1, 7, 9, 12, 24, -8 + 100] {
        assert!(MSG_WriteBits(&mut o, 5, bits).is_err(), "oob write {bits}");
    }
    MSG_BeginReadingOOB(&mut o);
    assert!(MSG_ReadBits(&mut o, 5).is_err());
}

#[derive(Debug, Clone, PartialEq)]
enum Op {
    Byte(i32),
    Short(i32),
    Long(i32),
    Str(Vec<u8>),
    Big(Vec<u8>),
    Data(Vec<u8>),
}

fn text(r: &mut Rng, max: usize) -> Vec<u8> {
    let n = r.below(max);
    (0..n)
        .map(|_| loop {
            let c = 1 + r.below(126) as u8;
            if c != b'%' && c != b'\n' {
                return c;
            }
        })
        .collect()
}

fn gen_op(r: &mut Rng) -> Op {
    match r.below(6) {
        0 => Op::Byte(r.below(256) as i32),
        1 => Op::Short(r.next_u32() as u16 as i16 as i32),
        2 => Op::Long(r.next_u32() as i32),
        3 => Op::Str(text(r, 1000)),
        4 => Op::Big(text(r, 3000)),
        _ => {
            let n = r.below(300);
            Op::Data(r.bytes(n))
        }
    }
}

#[test]
fn typed_roundtrip_bitstream_and_oob() {
    let n = iterations(2000);
    for i in 0..n {
        let s = seed(0x7e57, i);
        let mut r = Rng::new(s);
        let oob = r.bool();
        let mut m = msg(1 << 16);
        m.oob = oob as u32;
        let ops: Vec<Op> = (0..1 + r.below(40)).map(|_| gen_op(&mut r)).collect();
        for op in &ops {
            match op {
                Op::Byte(v) => MSG_WriteByte(&mut m, *v).unwrap(),
                Op::Short(v) => MSG_WriteShort(&mut m, *v).unwrap(),
                Op::Long(v) => MSG_WriteLong(&mut m, *v).unwrap(),
                Op::Str(b) => MSG_WriteString(&mut m, &CString::new(b.clone()).unwrap()).unwrap(),
                Op::Big(b) => MSG_WriteBigString(&mut m, &CString::new(b.clone()).unwrap()).unwrap(),
                Op::Data(b) => MSG_WriteData(&mut m, b).unwrap(),
            }
        }
        assert_eq!(m.overflowed, 0, "seed={s:#x} iter={i}");
        if oob {
            MSG_BeginReadingOOB(&mut m);
        } else {
            rewind(&mut m);
        }
        for (k, op) in ops.iter().enumerate() {
            let ctx = format!("seed={s:#x} iter={i} op={k} {op:?} oob={oob}");
            match op {
                Op::Byte(v) => assert_eq!(MSG_ReadByte(&mut m).unwrap(), *v, "{ctx}"),
                Op::Short(v) => assert_eq!(MSG_ReadShort(&mut m).unwrap(), *v, "{ctx}"),
                Op::Long(v) => assert_eq!(MSG_ReadLong(&mut m).unwrap(), *v, "{ctx}"),
                // ReadString stops at MAX_STRING_CHARS - 1; ours are shorter
                Op::Str(b) => assert_eq!(MSG_ReadString(&mut m).unwrap().as_bytes(), &b[..], "{ctx}"),
                Op::Big(b) => assert_eq!(MSG_ReadBigString(&mut m).unwrap().as_bytes(), &b[..], "{ctx}"),
                Op::Data(b) => {
                    let mut got = vec![0u8; b.len()];
                    MSG_ReadData(&mut m, &mut got).unwrap();
                    assert_eq!(&got, b, "{ctx}");
                }
            }
        }
    }
}

#[test]
fn string_edge_cases() {
    // too long: written as "" (with a message to the console)
    let mut m = msg(1 << 14);
    MSG_WriteString(&mut m, &CString::new(vec![b'a'; 1024]).unwrap()).unwrap();
    MSG_WriteBigString(&mut m, &CString::new(vec![b'a'; 8192]).unwrap()).unwrap();
    // high bytes become '.'; '%' becomes '.' on reading
    MSG_WriteString(&mut m, &CString::new(vec![0xe9, b'%', b'x']).unwrap()).unwrap();
    // a line ends at '\n'
    MSG_WriteString(&mut m, &CString::new("one\ntwo").unwrap()).unwrap();
    rewind(&mut m);
    assert_eq!(MSG_ReadString(&mut m).unwrap().as_bytes(), b"");
    assert_eq!(MSG_ReadBigString(&mut m).unwrap().as_bytes(), b"");
    assert_eq!(MSG_ReadString(&mut m).unwrap().as_bytes(), b"..x");
    assert_eq!(MSG_ReadStringLine(&mut m).unwrap().as_bytes(), b"one");
    // reading a string without a NUL ends at the message's end, capped
    let mut m = msg(1 << 14);
    for _ in 0..3000 {
        MSG_WriteByte(&mut m, b'z' as i32).unwrap();
    }
    rewind(&mut m);
    assert_eq!(MSG_ReadString(&mut m).unwrap().as_bytes().len(), 1023);
    rewind(&mut m);
    assert_eq!(MSG_ReadBigString(&mut m).unwrap().as_bytes().len(), 3000);
}

#[test]
fn overflow_is_flagged_not_a_panic() {
    let mut r = Rng::new(5);
    for size in [0, 1, 4, 5, 8, 64] {
        let mut m = msg(size);
        for _ in 0..200 {
            MSG_WriteLong(&mut m, r.next_u32() as i32).unwrap();
            MSG_WriteString(&mut m, c"hello").unwrap();
        }
        assert!(m.cursize <= m.maxsize.max(0) + 8 || m.overflowed != 0, "size {size}");
        let mut o = msg(size);
        o.oob = 1;
        for _ in 0..200 {
            MSG_WriteShort(&mut o, 7).unwrap();
        }
    }
}

// ---- huffman ---------------------------------------------------------------

#[test]
fn huffman_roundtrip() {
    let n = iterations(2000);
    for i in 0..n {
        let s = seed(0x4ff, i);
        let mut r = Rng::new(s);
        let offset = r.below(20) as c_int;
        let len = match r.below(4) {
            0 => r.below(8),
            1 => r.below(64),
            2 => r.below(1400),
            _ => r.below(16000),
        };
        // skewed or uniform bytes: skew compresses, uniform expands
        let data: Vec<u8> = if r.bool() {
            r.bytes(len)
        } else {
            (0..len).map(|_| (r.below(8) * r.below(8)) as u8).collect()
        };
        let mut m = msg_t::with_capacity(offset + (len as c_int) * 2 + 1024);
        m.data[..offset as usize].fill(0xee);
        m.data[offset as usize..offset as usize + len].copy_from_slice(&data);
        m.cursize = offset + len as c_int;
        Huff_Compress(&mut m, offset);
        assert!(m.data[..offset as usize].iter().all(|&b| b == 0xee), "seed={s:#x} iter={i}: header touched");
        if len > 0 {
            assert!(m.cursize > offset, "seed={s:#x} iter={i}");
        }
        Huff_Decompress(&mut m, offset);
        assert_eq!(m.cursize, offset + len as c_int, "seed={s:#x} iter={i}: length");
        assert_eq!(&m.data[offset as usize..offset as usize + len], &data[..], "seed={s:#x} iter={i}");
    }
}

#[test]
fn huffman_garbage_decompress_does_not_panic() {
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0x4ff2, i);
        let mut r = Rng::new(s);
        let len = r.below(2000);
        let maxsize = [0, 1, 10, len as c_int, 16384, 70000][r.below(6)];
        let mut m = msg_t::with_capacity(maxsize.max(len as c_int).max(2));
        m.maxsize = maxsize;
        let bytes = if r.below(3) == 0 {
            // a claimed length that is far too big for the data
            let mut b = r.bytes(len.max(2));
            b[0] = 0xff;
            b[1] = r.below(256) as u8;
            b
        } else {
            r.bytes(len)
        };
        m.data[..bytes.len()].copy_from_slice(&bytes);
        m.cursize = [bytes.len() as c_int, -5, 0, 1, 3, 100000][r.below(6)];
        let offset = [0, 1, 4, 12, -1, 5000, c_int::MAX][r.below(7)];
        guarded(s, i, || Huff_Decompress(&mut m, offset));
        let mut m2 = msg_t::with_capacity(len as c_int + 8);
        m2.cursize = [len as c_int, -3, 0, 70000][r.below(4)];
        Huff_Compress(&mut m2, [0, 3, -2, 100][r.below(4)]);
    }
}

#[test]
fn huffman_mutated_compressed_stream_does_not_panic() {
    let n = iterations(2000);
    for i in 0..n {
        let s = seed(0x4ff3, i);
        let mut r = Rng::new(s);
        let len = 1 + r.below(2000);
        let data = r.bytes(len);
        let mut m = msg_t::with_capacity(len as c_int * 2 + 1024);
        m.data[..len].copy_from_slice(&data);
        m.cursize = len as c_int;
        Huff_Compress(&mut m, 0);
        let packed = r.mutate(m.bytes());
        let mut m2 = msg_t::with_capacity(packed.len().max(1) as c_int + 64);
        m2.data[..packed.len()].copy_from_slice(&packed);
        m2.cursize = packed.len() as c_int;
        guarded(s, i, || Huff_Decompress(&mut m2, 0));
    }
}

// ---- readers on garbage -------------------------------------------------------

/// Run every reader over `bytes` as a bitstream and as an OOB message.
fn read_everything(r: &mut Rng, bytes: &[u8], cursize: c_int) {
    for oob in [false, true] {
        let mut m = msg_t::with_capacity(bytes.len() as c_int);
        m.data.copy_from_slice(bytes);
        m.cursize = cursize;
        m.oob = oob as u32;
        for _ in 0..200 {
            let _ = match r.below(14) {
                0 => MSG_ReadByte(&mut m).map(|_| ()),
                1 => MSG_ReadShort(&mut m).map(|_| ()),
                2 => MSG_ReadLong(&mut m).map(|_| ()),
                3 => MSG_ReadString(&mut m).map(|_| ()),
                4 => MSG_ReadBigString(&mut m).map(|_| ()),
                5 => MSG_ReadStringLine(&mut m).map(|_| ()),
                6 => {
                    let mut b = vec![0u8; r.below(40)];
                    MSG_ReadData(&mut m, &mut b)
                }
                7 => MSG_ReadBits(&mut m, r.range(-40, 40) as c_int).map(|_| ()),
                8 => MSG_ReadDeltaKey(&mut m, r.next_u32() as c_int, r.next_u32() as c_int, r.range(-5, 40) as c_int)
                    .map(|_| ()),
                9 => {
                    let n = r.below(1024) as c_int;
                    let from = entityState_t::default();
                    let mut to = entityState_t::default();
                    MSG_ReadDeltaEntity(&mut m, &from, &mut to, n)
                }
                10 => {
                    let mut to = playerState_t::default();
                    let from = r.bool().then(playerState_t::default);
                    MSG_ReadDeltaPlayerstate(&mut m, from.as_ref(), &mut to)
                }
                11 => {
                    let f = usercmd_t::default();
                    let mut t = usercmd_t::default();
                    MSG_ReadDeltaUsercmdKey(&mut m, r.next_u32() as c_int, &f, &mut t)
                }
                12 => {
                    // seek anywhere, as a corrupt length field would
                    m.readcount = r.range(-10, bytes.len() as i64 + 100) as c_int;
                    m.bit = r.range(0, 8 * bytes.len() as i64 + 100) as c_int;
                    Ok(())
                }
                _ => {
                    MSG_BeginReadingOOB(&mut m);
                    m.oob = oob as u32;
                    Ok(())
                }
            };
        }
    }
}

#[test]
fn readers_on_random_bytes() {
    let n = iterations(2000);
    for i in 0..n {
        let s = seed(0x6a6b, i);
        let mut r = Rng::new(s);
        let len = r.below(600);
        let bytes = r.bytes(len);
        let cursize = [len as c_int, len as c_int, 0, len as c_int + 50, -1][r.below(5)];
        guarded(s, i, || read_everything(&mut r, &bytes, cursize));
    }
}

/// A valid delta stream with entity and player updates, to mutate.
fn valid_stream(r: &mut Rng) -> Vec<u8> {
    let mut m = msg(1 << 15);
    let mut from = entityState_t::default();
    for _ in 0..1 + r.below(6) {
        let to = mutated_entity(r, &from, 8);
        MSG_WriteDeltaEntity(&mut m, Some(&from), Some(&to), true).unwrap();
        from = to;
    }
    let pf = playerState_t::default();
    let pt = mutated_player(r, &pf, 10);
    MSG_WriteDeltaPlayerstate(&mut m, Some(&pf), &pt).unwrap();
    let mut cmd = usercmd_t::default();
    for _ in 0..4 {
        let next = step_cmd(r, &cmd);
        MSG_WriteDeltaUsercmdKey(&mut m, 77, &cmd, &next).unwrap();
        cmd = next;
    }
    MSG_WriteString(&mut m, c"cs 5 \"hello\"").unwrap();
    m.bytes().to_vec()
}

#[test]
fn readers_on_mutated_valid_streams() {
    let n = iterations(2000);
    for i in 0..n {
        let s = seed(0x6a6c, i);
        let mut r = Rng::new(s);
        let good = valid_stream(&mut r);
        let bad = r.mutate(&good);
        let cursize = bad.len() as c_int;
        guarded(s, i, || read_everything(&mut r, &bad, cursize));
    }
}

// ---- usercmds ------------------------------------------------------------------

fn step_cmd(r: &mut Rng, prev: &usercmd_t) -> usercmd_t {
    let mut c = *prev;
    match r.below(5) {
        0 => {}
        1 => c.serverTime = prev.serverTime.wrapping_add(r.below(256) as i32),
        // (a time that goes back is cut to 8 bits on the wire, as in the C)
        2 => c.serverTime = prev.serverTime.wrapping_add(r.range(0, 100000) as i32),
        3 => c.serverTime = prev.serverTime.wrapping_add((r.next_u32() >> 2) as i32),
        _ => c.serverTime = prev.serverTime.wrapping_add(8),
    }
    for _ in 0..r.below(5) {
        match r.below(6) {
            0 => c.angles[r.below(3)] = r.below(65536) as i32,
            1 => c.forwardmove = r.next_u32() as i8,
            2 => c.rightmove = r.next_u32() as i8,
            3 => c.upmove = r.next_u32() as i8,
            4 => c.buttons = r.below(65536) as i32,
            _ => c.weapon = r.next_u32() as u8,
        }
    }
    c
}

/// What the wire carries of a usercmd: the readers keep the key's extra
/// bit in the 16-bit fields (kbitmask is one bit wider than the value).
fn wire(c: &usercmd_t) -> (i32, [i32; 3], i32, u8, i8, i8, i8) {
    (c.serverTime, c.angles.map(|a| a & 0xffff), c.buttons & 0xffff, c.weapon, c.forwardmove, c.rightmove, c.upmove)
}

#[test]
fn usercmd_walk_roundtrip() {
    let n = iterations(1500);
    for i in 0..n {
        let s = seed(0xc3d, i);
        let mut r = Rng::new(s);
        let key = if r.bool() { 0 } else { r.next_u32() as c_int };
        let mut m = msg(1 << 16);
        let mut cmds = vec![usercmd_t::default()];
        for _ in 0..1 + r.below(60) {
            let next = step_cmd(&mut r, cmds.last().unwrap());
            cmds.push(next);
        }
        for w in cmds.windows(2) {
            MSG_WriteDeltaUsercmdKey(&mut m, key, &w[0], &w[1]).unwrap();
        }
        assert_eq!(m.overflowed, 0);
        rewind(&mut m);
        let mut prev = usercmd_t::default();
        for (k, c) in cmds.iter().skip(1).enumerate() {
            let mut got = usercmd_t::default();
            MSG_ReadDeltaUsercmdKey(&mut m, key, &prev, &mut got).unwrap();
            assert_eq!(wire(&got), wire(c), "seed={s:#x} iter={i} cmd={k} key={key:#x}");
            // the next delta is against what the reader got, as the server does
            prev = got;
        }
    }
}

#[test]
fn delta_key_roundtrip() {
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0xde17, i);
        let mut r = Rng::new(s);
        let bits = *r.pick(&[8, 16, 4, 12, 20]) as c_int;
        let key = r.next_u32() as c_int;
        let old = value_of_width(&mut r, bits as u32) as c_int;
        let new = if r.bool() { old } else { value_of_width(&mut r, bits as u32) as c_int };
        let mut m = msg(256);
        MSG_WriteDeltaKey(&mut m, key, old, new, bits).unwrap();
        rewind(&mut m);
        let got = MSG_ReadDeltaKey(&mut m, key, old, bits).unwrap();
        // the extra bit of the mask can leak in above the value's width
        let mask = (1i64 << bits) - 1;
        assert_eq!(got as i64 & mask, new as i64 & mask, "seed={s:#x} iter={i} bits={bits}");
    }
}

// ---- entity and player states ----------------------------------------------------

fn word(r: &mut Rng) -> i32 {
    match r.below(6) {
        0 => 0,
        1 => r.range(-100, 100) as i32,
        2 => (r.range(-5000, 5000) as f32).to_bits() as i32,
        3 => (r.next_u32() as f32 / 7.0).to_bits() as i32,
        4 => r.next_u32() as i32,
        _ => r.range(0, 15) as i32,
    }
}

fn fill<T: Pack + Default, const N: usize>(r: &mut Rng, f: impl Fn(&mut Rng) -> i32) -> T {
    let mut b = [0u8; N];
    for c in b.chunks_exact_mut(4) {
        c.copy_from_slice(&f(r).to_le_bytes());
    }
    let mut t = T::default();
    t.load(&b);
    t
}

fn mutate_words<T: Pack + Default, const N: usize>(
    r: &mut Rng,
    from: &T,
    k: usize,
    f: impl Fn(&mut Rng) -> i32,
) -> T {
    let mut b: [u8; N] = from.to_bytes();
    for _ in 0..r.below(k + 1) {
        let at = r.below(N / 4) * 4;
        b[at..at + 4].copy_from_slice(&f(r).to_le_bytes());
    }
    let mut t = T::default();
    t.load(&b);
    t
}

fn mutated_entity(r: &mut Rng, from: &entityState_t, k: usize) -> entityState_t {
    let mut t = mutate_words::<_, ES>(r, from, k, word);
    t.number = from.number;
    t
}

fn mutated_player(r: &mut Rng, from: &playerState_t, k: usize) -> playerState_t {
    mutate_words::<_, PS>(r, from, k, word)
}

fn words<T: Pack, const N: usize>(t: &T) -> [u8; N] {
    let mut b = [0u8; N];
    t.store(&mut b);
    b
}

/// The writer, then the reader, of one entity: what the wire gives back.
fn entity_through(from: &entityState_t, to: &entityState_t, force: bool) -> Option<entityState_t> {
    let mut m = msg(1 << 14);
    MSG_WriteDeltaEntity(&mut m, Some(from), Some(to), force).unwrap();
    if m.cursize == 0 {
        return None;
    }
    rewind(&mut m);
    let number = MSG_ReadBits(&mut m, 10).unwrap();
    assert_eq!(number, to.number);
    let mut out = *from;
    MSG_ReadDeltaEntity(&mut m, from, &mut out, number).unwrap();
    Some(out)
}

fn player_through(from: Option<&playerState_t>, to: &playerState_t) -> playerState_t {
    let mut m = msg(1 << 14);
    MSG_WriteDeltaPlayerstate(&mut m, from, to).unwrap();
    rewind(&mut m);
    let mut out = playerState_t::default();
    MSG_ReadDeltaPlayerstate(&mut m, from, &mut out).unwrap();
    out
}

/// Words small enough for every field of the tables: the round trip is exact.
fn small(r: &mut Rng) -> i32 {
    r.range(0, 15) as i32
}

#[test]
fn entity_small_values_roundtrip_exactly() {
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0xe771, i);
        let mut r = Rng::new(s);
        let mut f: entityState_t = fill::<_, ES>(&mut r, small);
        f.number = r.below(1024) as i32;
        let mut t = mutate_words::<_, ES>(&mut r, &f, 6, small);
        t.number = f.number;
        let force = r.bool();
        match entity_through(&f, &t, force) {
            // nothing written: only an unforced write of unchanged fields
            None => assert!(!force, "seed={s:#x} iter={i}"),
            Some(got) => {
                // fields outside the table are not sent, so compare what
                // changed through a second pass: the stream is a fixed point
                let again = entity_through(&f, &got, true).unwrap();
                assert_eq!(words::<_, ES>(&again), words::<_, ES>(&got), "seed={s:#x} iter={i}: not stable");
                if words::<_, ES>(&f) != words::<_, ES>(&t) {
                    // every word the reader changed is one `t` has
                    let (gb, tb, fb) = (words::<_, ES>(&got), words::<_, ES>(&t), words::<_, ES>(&f));
                    for w in 0..ES / 4 {
                        let (g, tw, fw) = (&gb[4 * w..4 * w + 4], &tb[4 * w..4 * w + 4], &fb[4 * w..4 * w + 4]);
                        assert!(g == tw || g == fw, "seed={s:#x} iter={i}: word {w} is neither from nor to");
                    }
                }
            }
        }
    }
}

#[test]
fn entity_any_values_are_stable() {
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0xe772, i);
        let mut r = Rng::new(s);
        let mut f: entityState_t = fill::<_, ES>(&mut r, word);
        f.number = r.below(1024) as i32;
        let t = mutated_entity(&mut r, &f, 8);
        let Some(got) = entity_through(&f, &t, true) else { panic!("seed={s:#x} iter={i}: forced write is empty") };
        assert_eq!(got.number, t.number, "seed={s:#x} iter={i}");
        // what the wire cannot carry (a field's width) is cut once and then stays put
        let again = entity_through(&f, &got, true).unwrap();
        assert_eq!(words::<_, ES>(&again), words::<_, ES>(&got), "seed={s:#x} iter={i}: not stable");
        // a state against itself writes nothing unless forced
        assert!(entity_through(&f, &f, false).is_none(), "seed={s:#x} iter={i}");
        let same = entity_through(&f, &f, true).unwrap();
        assert_eq!(words::<_, ES>(&same), words::<_, ES>(&f), "seed={s:#x} iter={i}: unchanged entity");
    }
}

#[test]
fn entity_removal() {
    let n = iterations(500);
    for i in 0..n {
        let s = seed(0xe773, i);
        let mut r = Rng::new(s);
        let mut f: entityState_t = fill::<_, ES>(&mut r, word);
        f.number = r.below(1023) as i32;
        let mut m = msg(256);
        MSG_WriteDeltaEntity(&mut m, Some(&f), None, false).unwrap();
        rewind(&mut m);
        let number = MSG_ReadBits(&mut m, 10).unwrap();
        assert_eq!(number, f.number, "seed={s:#x} iter={i}");
        let mut out = f;
        MSG_ReadDeltaEntity(&mut m, &f, &mut out, number).unwrap();
        assert_eq!(out.number, 1023, "seed={s:#x} iter={i}: removed entity number");
        assert_eq!(words::<_, ES>(&out)[4..], [0u8; ES][4..], "seed={s:#x} iter={i}: removed entity not zeroed");
    }
    // nothing to remove writes nothing
    let mut m = msg(16);
    MSG_WriteDeltaEntity(&mut m, None, None, true).unwrap();
    assert_eq!(m.cursize, 0);
}

#[test]
fn entity_bad_numbers() {
    let mut m = msg(256);
    let mut f = entityState_t::default();
    for n in [-1, 1024, i32::MAX, i32::MIN] {
        f.number = n;
        assert!(MSG_WriteDeltaEntity(&mut m, Some(&f), Some(&f), true).is_err(), "write {n}");
        let mut out = f;
        assert!(MSG_ReadDeltaEntity(&mut m, &f, &mut out, n).is_err(), "read {n}");
    }
}

#[test]
fn player_small_values_roundtrip_exactly() {
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0x9a51, i);
        let mut r = Rng::new(s);
        let f: playerState_t = fill::<_, PS>(&mut r, small);
        let t = mutate_words::<_, PS>(&mut r, &f, 10, small);
        let got = player_through(Some(&f), &t);
        let again = player_through(Some(&f), &got);
        assert_eq!(words::<_, PS>(&again), words::<_, PS>(&got), "seed={s:#x} iter={i}: not stable");
        let (gb, tb, fb) = (words::<_, PS>(&got), words::<_, PS>(&t), words::<_, PS>(&f));
        for w in 0..PS / 4 {
            let (g, tw, fw) = (&gb[4 * w..4 * w + 4], &tb[4 * w..4 * w + 4], &fb[4 * w..4 * w + 4]);
            assert!(g == tw || g == fw, "seed={s:#x} iter={i}: word {w} is neither from nor to");
        }
        // the arrays are always carried
        assert_eq!(got.stats, t.stats, "seed={s:#x} iter={i}");
        assert_eq!(got.persistant, t.persistant, "seed={s:#x} iter={i}");
        assert_eq!(got.ammo, t.ammo, "seed={s:#x} iter={i}");
        assert_eq!(got.powerups, t.powerups, "seed={s:#x} iter={i}");
    }
}

#[test]
fn player_arrays_roundtrip() {
    // stats, persistant and ammo carry 16 bits (signed), powerups 32
    let n = iterations(2000);
    for i in 0..n {
        let s = seed(0x9a52, i);
        let mut r = Rng::new(s);
        let from = r.bool().then(|| {
            let mut p = playerState_t::default();
            for k in 0..16 {
                p.stats[k] = r.next_u32() as i16 as i32;
                p.ammo[k] = r.next_u32() as i16 as i32;
            }
            p
        });
        let mut t = from.unwrap_or_default();
        for _ in 0..r.below(12) {
            let k = r.below(16);
            match r.below(4) {
                0 => t.stats[k] = r.next_u32() as i16 as i32,
                1 => t.persistant[k] = r.next_u32() as i16 as i32,
                2 => t.ammo[k] = r.next_u32() as i16 as i32,
                _ => t.powerups[k] = r.next_u32() as i32,
            }
        }
        let got = player_through(from.as_ref(), &t);
        assert_eq!(got.stats, t.stats, "seed={s:#x} iter={i}");
        assert_eq!(got.persistant, t.persistant, "seed={s:#x} iter={i}");
        assert_eq!(got.ammo, t.ammo, "seed={s:#x} iter={i}");
        assert_eq!(got.powerups, t.powerups, "seed={s:#x} iter={i}");
    }
}

#[test]
fn player_any_values_are_stable() {
    let n = iterations(2000);
    for i in 0..n {
        let s = seed(0x9a53, i);
        let mut r = Rng::new(s);
        let f: playerState_t = fill::<_, PS>(&mut r, word);
        let t = mutated_player(&mut r, &f, 12);
        let from = r.bool().then_some(&f);
        let got = player_through(from, &t);
        let again = player_through(from, &got);
        assert_eq!(words::<_, PS>(&again), words::<_, PS>(&got), "seed={s:#x} iter={i}: not stable");
    }
}

/// Which words of a state are fields the tables carry whole (floats and
/// 32-bit ints), found by probing, then random float patterns on them.
#[test]
fn float_fields_roundtrip_bitwise() {
    let probes: [f32; 9] = [5.0, -300.5, 1e30, 4095.0, -4096.0, 4096.0, 1234.0, 0.25, -1.0];
    let n = iterations(300);

    // entity
    let carried: Vec<usize> = (1..ES / 4)
        .filter(|&w| {
            probes.iter().all(|p| {
                let mut t = entityState_t::default();
                let mut b: [u8; ES] = t.to_bytes();
                b[4 * w..4 * w + 4].copy_from_slice(&p.to_le_bytes());
                t.load(&b);
                entity_through(&entityState_t::default(), &t, true).is_some_and(|g| words::<_, ES>(&g) == b)
            })
        })
        .collect();
    assert!(carried.len() >= 8, "entity probe found {carried:?}");
    for i in 0..n {
        let s = seed(0xf107, i);
        let mut r = Rng::new(s);
        let mut b = [0u8; ES];
        let mut f = entityState_t::default();
        f.number = 3;
        for _ in 0..1 + r.below(4) {
            let w = *r.pick(&carried);
            let v: f32 = match r.below(4) {
                0 => r.range(-6000, 6000) as f32,
                1 => r.range(-4100, 4100) as f32,
                2 => r.f32_bits(),
                _ => r.range(-100000, 100000) as f32 / 8.0,
            };
            if v.to_bits() == (-0.0f32).to_bits() || v.is_nan() {
                continue; // -0 is sent as 0, a NaN may differ in its payload
            }
            b[4 * w..4 * w + 4].copy_from_slice(&v.to_le_bytes());
        }
        let mut t = entityState_t::default();
        t.load(&b);
        t.number = 3;
        let got = entity_through(&f, &t, true).unwrap();
        assert_eq!(words::<_, ES>(&got)[4..], words::<_, ES>(&t)[4..], "seed={s:#x} iter={i}");
    }

    // player
    let carried: Vec<usize> = (0..PS / 4)
        .filter(|&w| {
            probes.iter().all(|p| {
                let mut t = playerState_t::default();
                let mut b: [u8; PS] = t.to_bytes();
                b[4 * w..4 * w + 4].copy_from_slice(&p.to_le_bytes());
                t.load(&b);
                words::<_, PS>(&player_through(None, &t)) == b
            })
        })
        .collect();
    assert!(carried.len() >= 8, "player probe found {carried:?}");
    for i in 0..n {
        let s = seed(0xf108, i);
        let mut r = Rng::new(s);
        let mut b = [0u8; PS];
        for _ in 0..1 + r.below(6) {
            let w = *r.pick(&carried);
            let v: f32 = if r.bool() { r.range(-6000, 6000) as f32 } else { r.range(-100000, 100000) as f32 / 16.0 };
            b[4 * w..4 * w + 4].copy_from_slice(&v.to_le_bytes());
        }
        let mut t = playerState_t::default();
        t.load(&b);
        let got = player_through(None, &t);
        assert_eq!(words::<_, PS>(&got), b, "seed={s:#x} iter={i}");
    }
}
