//! A tiny deterministic PRNG for the property and fuzz tests (no fuzz
//! framework: they are ordinary `#[test]`s). splitmix64: the same seed gives
//! the same stream everywhere, so a failure that prints its seed and
//! iteration is reproducible.
//!
//! The long run is behind an environment variable:
//! `Q3_FUZZ_ITERS=1000000 cargo test --release -p qcommon --test fuzz_msg`
//! (see [`iterations`]).

/// splitmix64.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// A value in `0..n` (0 when `n` is 0).
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as usize
        }
    }

    /// A value in `lo..=hi`.
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        if hi <= lo {
            return lo;
        }
        let span = (hi as i128 - lo as i128 + 1) as u128;
        (lo as i128 + (self.next_u64() as u128 % span) as i128) as i64
    }

    pub fn bool(&mut self) -> bool {
        self.next_u64() & 1 != 0
    }

    /// A float from random bits: any pattern, NaNs and infinities included.
    pub fn f32_bits(&mut self) -> f32 {
        f32::from_bits(self.next_u32())
    }

    /// `n` random bytes.
    pub fn bytes(&mut self, n: usize) -> Vec<u8> {
        let mut v = vec![0u8; n];
        self.fill(&mut v);
        v
    }

    pub fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let b = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&b[..chunk.len()]);
        }
    }

    /// One of `items`.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    /// `data` with a few random bit flips, byte changes, truncation or
    /// extension: the mutations the robustness tests feed to parsers.
    pub fn mutate(&mut self, data: &[u8]) -> Vec<u8> {
        let mut v = data.to_vec();
        for _ in 0..1 + self.below(4) {
            match self.below(6) {
                0 if !v.is_empty() => {
                    let i = self.below(v.len());
                    v[i] ^= 1 << self.below(8);
                }
                1 if !v.is_empty() => {
                    let i = self.below(v.len());
                    v[i] = self.next_u64() as u8;
                }
                2 if !v.is_empty() => {
                    // a boundary value, as lengths and counts often are
                    let i = self.below(v.len());
                    v[i] = *self.pick(&[0u8, 1, 0x7f, 0x80, 0xff]);
                }
                3 => {
                    let n = self.below(v.len() + 1);
                    v.truncate(n);
                }
                4 => {
                    let n = self.below(64);
                    let extra = self.bytes(n);
                    v.extend(extra);
                }
                _ if !v.is_empty() => {
                    // delete or duplicate a run
                    let i = self.below(v.len());
                    let n = 1 + self.below(8.min(v.len() - i));
                    if self.bool() {
                        v.drain(i..i + n);
                    } else {
                        let run = v[i..i + n].to_vec();
                        v.splice(i..i, run);
                    }
                }
                _ => {}
            }
        }
        v
    }
}

/// How many iterations a fuzz test runs: `default`, or `Q3_FUZZ_ITERS`
/// when that is set (the long run).
pub fn iterations(default: usize) -> usize {
    match std::env::var("Q3_FUZZ_ITERS") {
        Ok(s) => s.trim().parse().unwrap_or(default),
        Err(_) => default,
    }
}

/// Seed for iteration `i` of a test whose base seed is `base`: every failing
/// assertion prints it, and `Rng::new(seed(base, i))` replays that one
/// iteration.
pub fn seed(base: u64, i: usize) -> u64 {
    base ^ (i as u64).wrapping_mul(0x2545_f491_4f6c_dd1d)
}

/// Runs one fuzz iteration; if it panics, says which seed and iteration did
/// (the panic then goes on). `Rng::new(seed)` replays it.
pub fn guarded<R>(seed: u64, iter: usize, f: impl FnOnce() -> R) -> R {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(p) => {
            eprintln!("FUZZ FAILURE: seed={seed:#x} iter={iter}");
            std::panic::resume_unwind(p)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_bounded() {
        let (mut a, mut b) = (Rng::new(7), Rng::new(7));
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        let mut r = Rng::new(1);
        for _ in 0..1000 {
            assert!(r.below(5) < 5);
            assert!((-3..=3).contains(&r.range(-3, 3)));
        }
        r.range(i64::MIN, i64::MAX);
        assert_eq!(r.below(0), 0);
        assert_eq!(r.bytes(13).len(), 13);
    }
}
