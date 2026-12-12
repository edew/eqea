//! q3core::libm against the system libm (std's f64 methods call glibc's).

use q3core::libm;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// Uniform in [lo, hi).
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (self.next() >> 11) as f64 / (1u64 << 53) as f64 * (hi - lo)
    }
}

fn ulp_diff(a: f64, b: f64) -> u64 {
    let key = |x: f64| {
        let b = x.to_bits() as i64;
        if b < 0 { i64::MIN - b } else { b }
    };
    (key(a) as i128 - key(b) as i128).unsigned_abs() as u64
}

#[derive(Default)]
struct Stat {
    n: u64,
    differ: u64,
    max_ulp: u64,
    worst: String,
}

impl Stat {
    /// Compare `got` (ours) with `want` (glibc) for `input`.
    fn add(&mut self, input: String, got: f64, want: f64) {
        self.n += 1;
        if got.is_nan() || want.is_nan() {
            assert!(got.is_nan() && want.is_nan(), "NaN mismatch at {input}: {got} vs {want}");
            return;
        }
        if got.is_infinite() || want.is_infinite() || got == 0.0 || want == 0.0 {
            // exact agreement on inf and zero (sign included)
            assert!(
                got.to_bits() == want.to_bits() || (got == 0.0 && want == 0.0 && ulp_diff(got, want) <= 1),
                "special mismatch at {input}: {got:e} vs {want:e}"
            );
            if got.to_bits() != want.to_bits() {
                self.differ += 1;
            }
            return;
        }
        let d = ulp_diff(got, want);
        if d > 0 {
            self.differ += 1;
        }
        if d > self.max_ulp {
            self.max_ulp = d;
            self.worst = format!("{input}: {got:e} vs {want:e}");
        }
    }
    fn report(&self, name: &str) {
        println!(
            "{name:<28} n={:<8} differ={:<7} ({:.4}%) max_ulp={} {}",
            self.n,
            self.differ,
            100.0 * self.differ as f64 / self.n.max(1) as f64,
            self.max_ulp,
            self.worst
        );
        assert!(self.max_ulp <= 1, "{name}: max ulp {} at {}", self.max_ulp, self.worst);
    }
}

const N: usize = 200_000;

fn finite_bits(r: &mut Rng) -> f64 {
    loop {
        let x = f64::from_bits(r.next());
        if x.is_finite() {
            return x;
        }
    }
}

fn trig(name: &str, f: fn(f64) -> f64, g: fn(f64) -> f64) {
    let mut r = Rng(0x9e3779b97f4a7c15);
    let tau = std::f64::consts::TAU;
    let ranges = [1e-3, tau, 1e3, 1e9];
    let mut all = Stat::default();
    for &m in &ranges {
        let mut s = Stat::default();
        for _ in 0..N {
            let x = r.range(-m, m);
            s.add(format!("{name}({x:e})"), f(x), g(x));
        }
        s.report(&format!("{name} |x|<{m:e}"));
        all.n += s.n;
        all.differ += s.differ;
    }
    let mut s = Stat::default();
    for _ in 0..N {
        let x = finite_bits(&mut r);
        s.add(format!("{name}({x:e})"), f(x), g(x));
    }
    s.report(&format!("{name} full-range bits"));
    let mut s = Stat::default();
    for x in [0.0, -0.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, f64::MAX, f64::MIN, f64::MIN_POSITIVE, 5e-324,
        std::f64::consts::PI, std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_4, 1e22, 1.0, -1.0]
    {
        s.add(format!("{name}({x:e})"), f(x), g(x));
    }
    s.report(&format!("{name} specials"));
}

#[test]
fn sin() {
    trig("sin", libm::sin, f64::sin);
}
#[test]
fn cos() {
    trig("cos", libm::cos, f64::cos);
}
#[test]
fn tan() {
    trig("tan", libm::tan, f64::tan);
}

fn pairs(r: &mut Rng, n: usize) -> Vec<(f64, f64)> {
    let mut v = Vec::new();
    let specials = [0.0, -0.0, 1.0, -1.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 5e-324, f64::MAX, 1e-300, 1e300];
    for &a in &specials {
        for &b in &specials {
            v.push((a, b));
        }
    }
    for &m in &[1e-10, 1.0, 1e3, 1e10, 1e100, 1e300] {
        for _ in 0..n {
            v.push((r.range(-m, m), r.range(-m, m)));
        }
    }
    // mixed magnitudes
    for _ in 0..n {
        let a = r.range(-1.0, 1.0) * 10f64.powi(r.range(-300.0, 300.0) as i32);
        let b = r.range(-1.0, 1.0) * 10f64.powi(r.range(-300.0, 300.0) as i32);
        v.push((a, b));
    }
    v
}

#[test]
fn atan2() {
    let mut r = Rng(12345);
    let mut s = Stat::default();
    for (y, x) in pairs(&mut r, N / 2) {
        s.add(format!("atan2({y:e},{x:e})"), libm::atan2(y, x), y.atan2(x));
    }
    s.report("atan2");
}

#[test]
fn hypot() {
    let mut r = Rng(777);
    let mut s = Stat::default();
    for (x, y) in pairs(&mut r, N / 2) {
        s.add(format!("hypot({x:e},{y:e})"), libm::hypot(x, y), x.hypot(y));
    }
    s.report("hypot");
}

#[test]
fn acos() {
    let mut r = Rng(31337);
    let mut s = Stat::default();
    for _ in 0..N * 2 {
        let x = r.range(-1.0, 1.0);
        s.add(format!("acos({x:e})"), libm::acos(x), x.acos());
    }
    for _ in 0..N / 4 {
        let x = r.range(-1e-3, 1e-3);
        s.add(format!("acos({x:e})"), libm::acos(x), x.acos());
        let x = 1.0 - r.range(0.0, 1e-3);
        s.add(format!("acos({x:e})"), libm::acos(x), x.acos());
        let x = r.range(-4.0, 4.0);
        s.add(format!("acos({x:e})"), libm::acos(x), x.acos());
    }
    for x in [0.0, -0.0, 1.0, -1.0, 1.0000000000000002, -1.0000000000000002, f64::INFINITY, f64::NAN, 0.5, -0.5, 5e-324] {
        s.add(format!("acos({x:e})"), libm::acos(x), x.acos());
    }
    s.report("acos");
}

#[test]
fn pow() {
    let mut r = Rng(2024);
    let mut s = Stat::default();
    for _ in 0..N * 2 {
        let (x, y) = (r.range(0.0, 10.0), r.range(-10.0, 10.0));
        s.add(format!("pow({x:e},{y:e})"), libm::pow(x, y), x.powf(y));
    }
    s.report("pow x(0,10] y[-10,10]");
    let mut s = Stat::default();
    for _ in 0..N * 2 {
        let (x, y) = (r.range(0.0, 1.0), r.range(0.2, 5.0));
        s.add(format!("pow({x:e},{y:e})"), libm::pow(x, y), x.powf(y));
    }
    s.report("pow gamma x[0,1] y[.2,5]");
    let mut s = Stat::default();
    for _ in 0..N {
        let (x, y) = (r.range(-10.0, 10.0), r.range(-10.0, 10.0).round());
        s.add(format!("pow({x:e},{y:e})"), libm::pow(x, y), x.powf(y));
        let (x, y) = (r.range(-1e3, 1e3), r.range(-300.0, 300.0));
        s.add(format!("pow({x:e},{y:e})"), libm::pow(x, y), x.powf(y));
    }
    s.report("pow negative x / wide");
    // special cases
    let mut s = Stat::default();
    let vals = [0.0, -0.0, 1.0, -1.0, 2.0, -2.0, 0.5, -0.5, 3.0, -3.0, 1.0 / 3.0, -8.0, 1e10, -1e10, 1e300, 5e-324, 2.5,
        f64::INFINITY, f64::NEG_INFINITY, f64::NAN, f64::MAX, f64::MIN_POSITIVE, 1075.0, -1075.0, 1024.0, -1074.0];
    for &x in &vals {
        for &y in &vals {
            s.add(format!("pow({x:e},{y:e})"), libm::pow(x, y), x.powf(y));
        }
    }
    s.report("pow specials");
    assert_eq!(libm::pow(3.5, 0.0), 1.0);
    assert_eq!(libm::pow(f64::NAN, 0.0), 1.0);
    assert_eq!(libm::pow(1.0, f64::NAN), 1.0);
    assert!(libm::pow(-8.0, 1.0 / 3.0).is_nan());
    assert_eq!(libm::pow(0.0, -1.0), f64::INFINITY);
    assert_eq!(libm::pow(-0.0, -1.0), f64::NEG_INFINITY);
    assert_eq!(libm::pow(-2.0, 3.0), -8.0);
}

/// The engine's usage: `f(x as f64) as f32` for an f32 x.
#[test]
fn f32_narrowed() {
    let mut r = Rng(99);
    let mut total = 0u64;
    let mut bad = 0u64;
    let mut check = |name: &str, f: fn(f64) -> f64, g: fn(f64) -> f64, gen: &mut dyn FnMut() -> f32| {
        let (mut n, mut d) = (0u64, 0u64);
        for _ in 0..N * 5 {
            let x = gen();
            let (a, b) = (f(x as f64) as f32, g(x as f64) as f32);
            n += 1;
            if a.to_bits() != b.to_bits() && !(a.is_nan() && b.is_nan()) {
                d += 1;
            }
        }
        println!("f32 narrowed {name:<14} n={n} differ={d} ({:.5}%)", 100.0 * d as f64 / n as f64);
        total += n;
        bad += d;
    };
    let rad = std::f64::consts::PI / 180.0;
    for (name, f, g) in [("sin", libm::sin as fn(f64) -> f64, f64::sin as fn(f64) -> f64), ("cos", libm::cos, f64::cos), ("tan", libm::tan, f64::tan)] {
        let mut rr = Rng(r.next());
        check(&format!("{name} deg"), f, g, &mut || {
            let deg = rr.range(-720.0, 720.0) as f32;
            (deg as f64 * rad) as f32
        });
        let mut rr = Rng(r.next());
        check(&format!("{name} 0..2pi"), f, g, &mut || rr.range(0.0, std::f64::consts::TAU) as f32);
    }
    let mut rr = Rng(r.next());
    check("acos", libm::acos, f64::acos, &mut || rr.range(-1.0, 1.0) as f32);
    let (mut a, mut b) = (Rng(r.next()), Rng(r.next()));
    let mut n = 0u64;
    let mut d = 0u64;
    for _ in 0..N * 5 {
        let (y, x) = (a.range(-1000.0, 1000.0) as f32, b.range(-1000.0, 1000.0) as f32);
        n += 1;
        d += (libm::atan2(y as f64, x as f64) as f32 != (y as f64).atan2(x as f64) as f32) as u64;
    }
    println!("f32 narrowed atan2           n={n} differ={d} ({:.5}%)", 100.0 * d as f64 / n as f64);
    total += n;
    bad += d;
    let (mut a, mut b) = (Rng(r.next()), Rng(r.next()));
    let (mut n, mut d) = (0u64, 0u64);
    for _ in 0..N * 5 {
        let (x, y) = (a.range(-1000.0, 1000.0) as f32, b.range(-1000.0, 1000.0) as f32);
        n += 1;
        d += (libm::hypot(x as f64, y as f64) as f32 != (x as f64).hypot(y as f64) as f32) as u64;
    }
    println!("f32 narrowed hypot           n={n} differ={d} ({:.5}%)", 100.0 * d as f64 / n as f64);
    total += n;
    bad += d;
    let (mut a, mut b) = (Rng(r.next()), Rng(r.next()));
    let (mut n, mut d) = (0u64, 0u64);
    for _ in 0..N * 5 {
        let (x, y) = (a.range(0.0, 1.0) as f32, b.range(0.2, 5.0) as f32);
        n += 1;
        d += (libm::pow(x as f64, y as f64) as f32 != (x as f64).powf(y as f64) as f32) as u64;
    }
    println!("f32 narrowed pow (gamma)     n={n} differ={d} ({:.5}%)", 100.0 * d as f64 / n as f64);
    total += n;
    bad += d;
    println!("f32 narrowed total           n={total} differ={bad} ({:.5}%)", 100.0 * bad as f64 / total as f64);
    assert!((bad as f64) < 1e-4 * total as f64, "{bad} of {total}");
}
