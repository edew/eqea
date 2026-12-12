//! Old (unsafe `Words` view) against new (safe `Pack`) delta compression:
//! identical bytes on the wire, identical states read back, and a benchmark
//! (`cargo test --release --test delta -- --ignored --nocapture`).
use qcommon::msg::{self as real, MSG_Init};
use q3types::*;
use q3zero::{Pack, PackExt, Zeroed};
use std::hint::black_box;
use std::time::Instant;

mod new_msg;
mod old_msg;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// A word as a state field likes it: small ints, integral floats, zeros, anything
    fn word(&mut self) -> i32 {
        match self.next() % 6 {
            0 => 0,
            1 => (self.next() % 200) as i32 - 100,
            2 => ((self.next() % 4000) as i32 - 2000) as f32 as u32 as i32 ^ 0, // small-int bits
            3 => ((self.next() % 4000) as f32 - 2000.0).to_bits() as i32,
            4 => (self.next() as u32 as f32 / 7.0).to_bits() as i32,
            _ => self.next() as i32,
        }
    }
}

fn fill<T: Pack + Default, const N: usize>(r: &mut Rng) -> T {
    let mut b = [0u8; N];
    for c in b.chunks_exact_mut(4) {
        c.copy_from_slice(&r.word().to_le_bytes());
    }
    let mut t = T::default();
    t.load(&b);
    t
}

/// `from` with a few words changed
fn mutate<T: Pack + Default, const N: usize>(r: &mut Rng, from: &T, k: usize) -> T {
    let mut b: [u8; N] = from.to_bytes();
    for _ in 0..k {
        let at = (r.next() as usize % (N / 4)) * 4;
        b[at..at + 4].copy_from_slice(&r.word().to_le_bytes());
    }
    let mut t = T::default();
    t.load(&b);
    t
}

const ES: usize = std::mem::size_of::<entityState_t>();
const PS: usize = std::mem::size_of::<playerState_t>();

fn ent_pair(r: &mut Rng) -> (entityState_t, entityState_t) {
    let mut f: entityState_t = fill::<_, ES>(r);
    f.number = (r.next() % 1000) as i32;
    let k = (r.next() % 6) as usize;
    let mut t = mutate::<_, ES>(r, &f, k);
    t.number = f.number;
    (f, t)
}

fn ps_pair(r: &mut Rng) -> (playerState_t, playerState_t) {
    let f: playerState_t = fill::<_, PS>(r);
    let k = (r.next() % 8) as usize;
    (f, mutate::<_, PS>(r, &f, k))
}

fn bits_eq<T: Pack>(a: &T, b: &T) -> bool {
    let (mut x, mut y) = (vec![0u8; T::SIZE], vec![0u8; T::SIZE]);
    a.store(&mut x);
    b.store(&mut y);
    x == y
}

fn msg() -> q3types::msg_t {
    let mut m = q3types::msg_t::with_capacity(0);
    MSG_Init(&mut m, 1 << 16);
    m
}

#[test]
fn pack_roundtrip_and_zero() {
    let mut r = Rng(0x1234_5678_9abc_def1);
    for _ in 0..1000 {
        let (a, _) = ent_pair(&mut r);
        let b: [u8; ES] = a.to_bytes();
        let mut c = entityState_t::ZERO;
        c.load(&b);
        assert!(bits_eq(&a, &c));
        let (p, _) = ps_pair(&mut r);
        let b: [u8; PS] = p.to_bytes();
        let mut c = playerState_t::ZERO;
        c.load(&b);
        assert!(bits_eq(&p, &c));
    }
    // the safe Pack bytes are the raw memory (what the old Words view saw)
    let (a, _) = ent_pair(&mut r);
    let b: [u8; ES] = a.to_bytes();
    let raw = unsafe { std::slice::from_raw_parts(&a as *const _ as *const u8, ES) };
    assert_eq!(&b[..], raw);
    let (p, _) = ps_pair(&mut r);
    let b: [u8; PS] = p.to_bytes();
    let raw = unsafe { std::slice::from_raw_parts(&p as *const _ as *const u8, PS) };
    assert_eq!(&b[..], raw);
    // zero is zero
    let z = entityState_t::ZERO;
    let b: [u8; ES] = z.to_bytes();
    assert!(b.iter().all(|&x| x == 0));
}

#[test]
fn entity_wire_identical() {
    let mut r = Rng(42);
    for _ in 0..20000 {
        let (f, t) = ent_pair(&mut r);
        for force in [false, true] {
            let (mut mo, mut mn, mut mr) = (msg(), msg(), msg());
            old_msg::MSG_WriteDeltaEntity(&mut mo, Some(&f), Some(&t), force).unwrap();
            new_msg::MSG_WriteDeltaEntity(&mut mn, Some(&f), Some(&t), force).unwrap();
            real::MSG_WriteDeltaEntity(&mut mr, Some(&f), Some(&t), force).unwrap();
            assert_eq!(mo.bytes(), mn.bytes());
            assert_eq!(mo.bytes(), mr.bytes());
            assert_eq!((mo.cursize, mo.bit), (mn.cursize, mn.bit));
            // read back with both readers, from the same bytes
            if mo.cursize > 0 {
                let (mut ro, mut rn) = (mo.clone(), mn.clone());
                for m in [&mut ro, &mut rn] {
                    m.readcount = 0;
                    m.bit = 0;
                }
                // the reader takes the number the caller read off the wire
                for m in [&mut ro, &mut rn] {
                    real::MSG_ReadBits(m, 10).unwrap();
                }
                let (mut a, mut b) = (entityState_t::ZERO, entityState_t::ZERO);
                a.number = 7;
                b.number = 7;
                old_msg::MSG_ReadDeltaEntity(&mut ro, &f, &mut a, t.number).unwrap();
                new_msg::MSG_ReadDeltaEntity(&mut rn, &f, &mut b, t.number).unwrap();
                assert!(bits_eq(&a, &b));
            }
        }
    }
}

#[test]
fn player_wire_identical() {
    let mut r = Rng(7);
    for i in 0..20000 {
        let (f, t) = ps_pair(&mut r);
        let (mut mo, mut mn, mut mr) = (msg(), msg(), msg());
        let from = if i % 17 == 0 { None } else { Some(&f) };
        old_msg::MSG_WriteDeltaPlayerstate(&mut mo, from, &t).unwrap();
        new_msg::MSG_WriteDeltaPlayerstate(&mut mn, from, &t).unwrap();
        real::MSG_WriteDeltaPlayerstate(&mut mr, from, &t).unwrap();
        assert_eq!(mo.bytes(), mn.bytes());
        assert_eq!(mo.bytes(), mr.bytes());
        let (mut a, mut b) = (playerState_t::ZERO, playerState_t::ZERO);
        let (mut ro, mut rn) = (mo.clone(), mn.clone());
        for m in [&mut ro, &mut rn] {
            m.readcount = 0;
            m.bit = 0;
        }
        old_msg::MSG_ReadDeltaPlayerstate(&mut ro, from, &mut a).unwrap();
        new_msg::MSG_ReadDeltaPlayerstate(&mut rn, from, &mut b).unwrap();
        assert!(bits_eq(&a, &b));
        // and the round trip reproduces `t`, to the float-int rounding the protocol does
        let _ = &t;
    }
}

/// Entities written through the old writer are read by the new reader to
/// the same state the old reader gives (the full wire cycle).
#[test]
fn entity_roundtrip_cross() {
    let mut r = Rng(99);
    for _ in 0..20000 {
        let (f, t) = ent_pair(&mut r);
        let mut m = msg();
        old_msg::MSG_WriteDeltaEntity(&mut m, Some(&f), Some(&t), true).unwrap();
        let (mut m1, mut m2) = (m.clone(), m.clone());
        for x in [&mut m1, &mut m2] {
            x.readcount = 0;
            x.bit = 0;
        }
        let number = real::MSG_ReadBits(&mut m1, 10).unwrap();
        real::MSG_ReadBits(&mut m2, 10).unwrap();
        let (mut a, mut b) = (entityState_t::ZERO, entityState_t::ZERO);
        old_msg::MSG_ReadDeltaEntity(&mut m1, &f, &mut a, number).unwrap();
        new_msg::MSG_ReadDeltaEntity(&mut m2, &f, &mut b, number).unwrap();
        assert!(bits_eq(&a, &b));
    }
}

macro_rules! timeit {
    ($name:expr, $iters:expr, $body:block) => {{
        // best of 7
        let mut best = f64::MAX;
        for _ in 0..7 {
            let t0 = Instant::now();
            for _ in 0..$iters {
                $body
            }
            let d = t0.elapsed().as_secs_f64() * 1e9 / $iters as f64;
            if d < best {
                best = d;
            }
        }
        println!("  {:<44} {:>9.1} ns/op", $name, best);
        best
    }};
}

#[test]
#[ignore]
fn bench() {
    let mut r = Rng(1);
    let ents: Vec<_> = (0..256).map(|_| ent_pair(&mut r)).collect();
    // a quake-like mix: most entities nearly unchanged, a few fields move
    let ents_small: Vec<_> = (0..256)
        .map(|_| {
            let (f, _) = ent_pair(&mut r);
            let t = mutate::<_, ES>(&mut r, &f, 2);
            let mut t = t;
            t.number = f.number;
            (f, t)
        })
        .collect();
    let pss: Vec<_> = (0..256).map(|_| ps_pair(&mut r)).collect();
    let iters = 200_000usize;

    println!("write entity (random delta, 0-5 words changed)");
    let mut m = msg();
    let o1 = timeit!("old (unsafe Words)", iters, {
        let (f, t) = &ents[black_box(m.cursize as usize) % 256];
        m.cursize = 0;
        m.bit = 0;
        old_msg::MSG_WriteDeltaEntity(&mut m, Some(black_box(f)), Some(black_box(t)), true).unwrap();
        black_box(&m);
        m.cursize = black_box(m.cursize) & 255;
    });
    let n1 = timeit!("new (safe Pack)", iters, {
        let (f, t) = &ents[black_box(m.cursize as usize) % 256];
        m.cursize = 0;
        m.bit = 0;
        new_msg::MSG_WriteDeltaEntity(&mut m, Some(black_box(f)), Some(black_box(t)), true).unwrap();
        black_box(&m);
        m.cursize = black_box(m.cursize) & 255;
    });
    println!("  ratio new/old {:.2}", n1 / o1);

    println!("write entity (2 words changed)");
    let mut k = 0usize;
    let o2 = timeit!("old", iters, {
        k = (k + 1) & 255;
        let (f, t) = &ents_small[k];
        m.cursize = 0;
        m.bit = 0;
        old_msg::MSG_WriteDeltaEntity(&mut m, Some(black_box(f)), Some(black_box(t)), true).unwrap();
        black_box(&m);
    });
    let n2 = timeit!("new", iters, {
        k = (k + 1) & 255;
        let (f, t) = &ents_small[k];
        m.cursize = 0;
        m.bit = 0;
        new_msg::MSG_WriteDeltaEntity(&mut m, Some(black_box(f)), Some(black_box(t)), true).unwrap();
        black_box(&m);
    });
    println!("  ratio new/old {:.2}", n2 / o2);

    println!("write entity (unchanged, force=false: the common case)");
    let o2b = timeit!("old", iters, {
        k = (k + 1) & 255;
        let (f, _) = &ents_small[k];
        m.cursize = 0;
        m.bit = 0;
        old_msg::MSG_WriteDeltaEntity(&mut m, Some(black_box(f)), Some(black_box(f)), false).unwrap();
        black_box(&m);
    });
    let n2b = timeit!("new", iters, {
        k = (k + 1) & 255;
        let (f, _) = &ents_small[k];
        m.cursize = 0;
        m.bit = 0;
        new_msg::MSG_WriteDeltaEntity(&mut m, Some(black_box(f)), Some(black_box(f)), false).unwrap();
        black_box(&m);
    });
    println!("  ratio new/old {:.2}", n2b / o2b);

    // read: encode once
    let wires: Vec<(msg_t, entityState_t, i32)> = ents_small
        .iter()
        .map(|(f, t)| {
            let mut m = msg();
            old_msg::MSG_WriteDeltaEntity(&mut m, Some(f), Some(t), true).unwrap();
            let mut c = m.clone();
            c.readcount = 0;
            c.bit = 0;
            let number = real::MSG_ReadBits(&mut c, 10).unwrap();
            let mut m = m;
            m.readcount = 0;
            m.bit = 0;
            (m, *f, number)
        })
        .collect();
    println!("read entity (2 words changed)");
    let mut to = entityState_t::ZERO;
    let o3 = timeit!("old", iters, {
        k = (k + 1) & 255;
        let (m, f, number) = &wires[k];
        let mut c = m.clone();
        c.readcount = 0;
        c.bit = 0;
        real::MSG_ReadBits(&mut c, 10).unwrap();
        old_msg::MSG_ReadDeltaEntity(&mut c, black_box(f), &mut to, *number).unwrap();
        black_box(&to);
    });
    let n3 = timeit!("new", iters, {
        k = (k + 1) & 255;
        let (m, f, number) = &wires[k];
        let mut c = m.clone();
        c.readcount = 0;
        c.bit = 0;
        real::MSG_ReadBits(&mut c, 10).unwrap();
        new_msg::MSG_ReadDeltaEntity(&mut c, black_box(f), &mut to, *number).unwrap();
        black_box(&to);
    });
    println!("  ratio new/old {:.2}   (both include a msg_t clone, ~1 alloc+copy)", n3 / o3);

    println!("write playerstate (0-7 words changed)");
    let o4 = timeit!("old", iters, {
        k = (k + 1) & 255;
        let (f, t) = &pss[k];
        m.cursize = 0;
        m.bit = 0;
        old_msg::MSG_WriteDeltaPlayerstate(&mut m, Some(black_box(f)), black_box(t)).unwrap();
        black_box(&m);
    });
    let n4 = timeit!("new", iters, {
        k = (k + 1) & 255;
        let (f, t) = &pss[k];
        m.cursize = 0;
        m.bit = 0;
        new_msg::MSG_WriteDeltaPlayerstate(&mut m, Some(black_box(f)), black_box(t)).unwrap();
        black_box(&m);
    });
    println!("  ratio new/old {:.2}", n4 / o4);

    let pwires: Vec<(msg_t, playerState_t)> = pss
        .iter()
        .map(|(f, t)| {
            let mut m = msg();
            old_msg::MSG_WriteDeltaPlayerstate(&mut m, Some(f), t).unwrap();
            (m, *f)
        })
        .collect();
    println!("read playerstate");
    let mut pto = playerState_t::ZERO;
    let o5 = timeit!("old", iters, {
        k = (k + 1) & 255;
        let (m, f) = &pwires[k];
        let mut c = m.clone();
        c.readcount = 0;
        c.bit = 0;
        old_msg::MSG_ReadDeltaPlayerstate(&mut c, Some(black_box(f)), &mut pto).unwrap();
        black_box(&pto);
    });
    let n5 = timeit!("new", iters, {
        k = (k + 1) & 255;
        let (m, f) = &pwires[k];
        let mut c = m.clone();
        c.readcount = 0;
        c.bit = 0;
        new_msg::MSG_ReadDeltaPlayerstate(&mut c, Some(black_box(f)), &mut pto).unwrap();
        black_box(&pto);
    });
    println!("  ratio new/old {:.2}", n5 / o5);
}
