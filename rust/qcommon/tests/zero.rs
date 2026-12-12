//! Zero-value construction: safe `T::ZERO` against `mem::zeroed()`
//! (`cargo test --release --test zero -- --ignored --nocapture`).
use q3types::*;
use q3zero::Zeroed;
use std::hint::black_box;
use std::time::Instant;

fn time<T>(name: &str, f: impl Fn() -> T) -> f64 {
    let n = 200_000u32;
    let mut best = f64::MAX;
    for _ in 0..7 {
        let t0 = Instant::now();
        for _ in 0..n {
            black_box(f());
        }
        best = best.min(t0.elapsed().as_secs_f64() * 1e9 / n as f64);
    }
    println!("    {:<8} {:>10.1} ns", name, best);
    best
}

macro_rules! cmp {
    ($t:ty) => {
        println!("  {} ({} bytes)", stringify!($t), std::mem::size_of::<$t>());
        let a = time("zeroed()", || unsafe_zero::<$t>());
        let b = time("ZERO", || <$t as Zeroed>::ZERO);
        println!("    new/old {:.2}", b / a);
    };
}

fn unsafe_zero<T>() -> T {
    unsafe { std::mem::zeroed::<T>() }
}

#[test]
#[ignore]
fn zero_bench() {
    cmp!(entityState_t);
    cmp!(playerState_t);
    cmp!(sharedEntity_t);
    cmp!(refdef_t);
    cmp!(fontInfo_t);
    cmp!(clientActive_t);
    cmp!(clientStatic_t);
}

#[test]
fn zero_is_all_zero_bytes() {
    use q3zero::{Pack, PackExt};
    let e = entityState_t::ZERO;
    let b: [u8; std::mem::size_of::<entityState_t>()] = e.to_bytes();
    assert!(b.iter().all(|&x| x == 0));
    let p = playerState_t::ZERO;
    let b: [u8; std::mem::size_of::<playerState_t>()] = p.to_bytes();
    assert!(b.iter().all(|&x| x == 0));
    // the raw bytes of the big ones, with padding: ZERO is a zeroed value
    fn raw_all_zero<T>(t: &T) -> bool {
        unsafe { std::slice::from_raw_parts(t as *const T as *const u8, std::mem::size_of::<T>()) }.iter().all(|&x| x == 0)
    }
    assert!(raw_all_zero(&fontInfo_t::ZERO));
    assert!(raw_all_zero(&clientStatic_t::ZERO));
    assert!(raw_all_zero(&clientActive_t::ZERO));
    assert!(raw_all_zero(&refdef_t::ZERO));
    let _ = (e, p);
}
