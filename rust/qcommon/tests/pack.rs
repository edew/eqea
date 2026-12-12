//! The VM marshalling: old `words_mut()` loop against safe `Pack::load/store`
//! (`cargo test --release --test pack -- --include-ignored --nocapture`).
use q3types::*;
use q3zero::{Pack, PackExt};
use std::hint::black_box;
use std::time::Instant;

fn old_load<T: Default>(rec: &[u8]) -> T {
    let mut t = T::default();
    let w = unsafe { std::slice::from_raw_parts_mut(&mut t as *mut T as *mut i32, std::mem::size_of::<T>() / 4) };
    for (d, c) in w.iter_mut().zip(rec.chunks_exact(4)) {
        *d = i32::from_le_bytes([c[0], c[1], c[2], c[3]]);
    }
    t
}
fn old_store<T>(t: &T, out: &mut [u8]) {
    let w = unsafe { std::slice::from_raw_parts(t as *const T as *const i32, std::mem::size_of::<T>() / 4) };
    for (d, w) in out.chunks_exact_mut(4).zip(w) {
        d.copy_from_slice(&w.to_le_bytes());
    }
}
fn new_load<T: Default + Pack>(rec: &[u8]) -> T {
    let mut t = T::default();
    t.load(rec);
    t
}
fn new_store<T: Pack>(t: &T, out: &mut [u8]) {
    t.store(out)
}

fn best(f: &mut dyn FnMut()) -> f64 {
    let n = 100_000u32;
    let mut b = f64::MAX;
    for _ in 0..7 {
        let t0 = Instant::now();
        for _ in 0..n {
            f();
        }
        b = b.min(t0.elapsed().as_secs_f64() * 1e9 / n as f64);
    }
    b
}

macro_rules! cmp {
    ($t:ty, $padfree:expr) => {{
        let n = std::mem::size_of::<$t>();
        let mut seed = 0x9e3779b97f4a7c15u64;
        let bytes: Vec<u8> = (0..n)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed as u8
            })
            .collect();
        if $padfree {
            let (a, b): ($t, $t) = (old_load(&bytes), new_load(&bytes));
            let (mut x, mut y) = (vec![0u8; n], vec![0u8; n]);
            old_store(&a, &mut x);
            new_store(&b, &mut y);
            assert_eq!(x, y, "{}", stringify!($t));
            assert_eq!(x, bytes);
        }
        let mut out = vec![0u8; n];
        let o_l = best(&mut || {
            let t: $t = old_load(black_box(&bytes));
            black_box(&t);
        });
        let n_l = best(&mut || {
            let t: $t = new_load(black_box(&bytes));
            black_box(&t);
        });
        let t: $t = new_load(&bytes);
        let o_s = best(&mut || {
            old_store(black_box(&t), &mut out);
            black_box(&out);
        });
        let n_s = best(&mut || {
            new_store(black_box(&t), &mut out);
            black_box(&out);
        });
        println!(
            "  {:<16} {:>4} B  load old {:>6.1} new {:>6.1} ({:.2}x)   store old {:>6.1} new {:>6.1} ({:.2}x)  ns",
            stringify!($t),
            n,
            o_l,
            n_l,
            n_l / o_l,
            o_s,
            n_s,
            n_s / o_s
        );
    }};
}

#[test]
fn pack_bench() {
    cmp!(sharedEntity_t, true);
    cmp!(playerState_t, true);
    cmp!(trace_t, true);
    cmp!(vmCvar_t, true);
    cmp!(glconfig_t, true);
    cmp!(refEntity_t, true);
    cmp!(snapshot_t, true);
    cmp!(bot_input_t, true);
    cmp!(usercmd_t, false);
    cmp!(bot_match_t, false);
}
