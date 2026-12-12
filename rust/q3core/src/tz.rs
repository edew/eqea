//! glibc's `localtime`: the local time zone from `$TZ` (a TZif file name, or
//! a POSIX rule string such as `EST5EDT`) or `/etc/localtime`, UTC if there
//! is none. Reads the TZif file (RFC 8536, version 2+ data and its POSIX
//! footer) in safe Rust.

use std::sync::OnceLock;

/// A local time type of a zone
#[derive(Clone, Copy)]
struct Kind {
    /// seconds east of UTC
    off: i64,
    dst: bool,
}

/// A POSIX rule date: `Mm.w.d`, `Jn` or `n`, at `time` seconds after local midnight
#[derive(Clone, Copy)]
enum Day {
    /// month 1-12, week 1-5 (5 = last), weekday 0-6 (Sunday 0)
    Month(i64, i64, i64),
    /// 1-365, February 29th never counted
    Julian(i64),
    /// 0-365, February 29th counted
    Zero(i64),
}

#[derive(Clone, Copy)]
struct Rule {
    std: Kind,
    /// the DST type and the dates it starts and ends on (`(day, time)`)
    dst: Option<(Kind, (Day, i64), (Day, i64))>,
}

struct Zone {
    trans: Vec<i64>,
    idx: Vec<u8>,
    kinds: Vec<Kind>,
    footer: Option<Rule>,
}

fn be32(b: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize)
}

fn parse_tzif(b: &[u8]) -> Option<Zone> {
    if b.get(..4)? != b"TZif" {
        return None;
    }
    let version = *b.get(4)?;
    let counts = |h: usize| -> Option<[usize; 6]> {
        let mut c = [0usize; 6];
        for (i, v) in c.iter_mut().enumerate() {
            *v = be32(b, h + 20 + 4 * i)?;
        }
        Some(c)
    };
    // [isutcnt, isstdcnt, leapcnt, timecnt, typecnt, charcnt]
    let c1 = counts(0)?;
    let v1len = c1[3] * 5 + c1[4] * 6 + c1[5] + c1[2] * 8 + c1[1] + c1[0];
    let (h, tsize) = if version >= b'2' { (44 + v1len, 8) } else { (0, 4) };
    let c = counts(h)?;
    let [isut, isstd, leap, timecnt, typecnt, charcnt] = c;
    let mut o = h + 44;
    let mut trans = Vec::with_capacity(timecnt);
    for i in 0..timecnt {
        let x = b.get(o + i * tsize..o + (i + 1) * tsize)?;
        trans.push(if tsize == 8 {
            i64::from_be_bytes(x.try_into().ok()?)
        } else {
            i64::from(i32::from_be_bytes(x.try_into().ok()?))
        });
    }
    o += timecnt * tsize;
    let idx = b.get(o..o + timecnt)?.to_vec();
    o += timecnt;
    let mut kinds = Vec::with_capacity(typecnt);
    for i in 0..typecnt {
        let x = b.get(o + i * 6..o + i * 6 + 6)?;
        kinds.push(Kind { off: i64::from(i32::from_be_bytes(x[..4].try_into().ok()?)), dst: x[4] != 0 });
    }
    o += typecnt * 6 + charcnt + leap * (tsize + 4) + isstd + isut;
    let footer = if version >= b'2' && b.get(o) == Some(&b'\n') {
        let rest = &b[o + 1..];
        let end = rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
        parse_posix(&rest[..end])
    } else {
        None
    };
    if kinds.is_empty() || idx.iter().any(|&i| i as usize >= kinds.len()) {
        return None;
    }
    Some(Zone { trans, idx, kinds, footer })
}

/// A POSIX TZ string: `std offset [dst [offset] [,start[/time],end[/time]]]`
fn parse_posix(s: &[u8]) -> Option<Rule> {
    let mut p = 0usize;
    fn name(s: &[u8], p: &mut usize) -> Option<()> {
        if s.get(*p) == Some(&b'<') {
            while *s.get(*p)? != b'>' {
                *p += 1;
            }
            *p += 1;
        } else {
            let st = *p;
            while s.get(*p).is_some_and(|c| c.is_ascii_alphabetic()) {
                *p += 1;
            }
            if *p - st < 3 {
                return None;
            }
        }
        Some(())
    }
    fn num(s: &[u8], p: &mut usize) -> Option<i64> {
        let st = *p;
        let mut v = 0i64;
        while let Some(c) = s.get(*p).filter(|c| c.is_ascii_digit()) {
            v = v * 10 + i64::from(c - b'0');
            *p += 1;
        }
        (*p > st).then_some(v)
    }
    /// `[+-]hh[:mm[:ss]]` in seconds
    fn hms(s: &[u8], p: &mut usize) -> Option<i64> {
        let sign = match s.get(*p) {
            Some(b'-') => {
                *p += 1;
                -1
            }
            Some(b'+') => {
                *p += 1;
                1
            }
            _ => 1,
        };
        let mut t = num(s, p)? * 3600;
        if s.get(*p) == Some(&b':') {
            *p += 1;
            t += num(s, p)? * 60;
            if s.get(*p) == Some(&b':') {
                *p += 1;
                t += num(s, p)?;
            }
        }
        Some(sign * t)
    }
    name(s, &mut p)?;
    let std = Kind { off: -hms(s, &mut p)?, dst: false };
    if p >= s.len() {
        return Some(Rule { std, dst: None });
    }
    name(s, &mut p)?;
    let mut dst = Kind { off: std.off + 3600, dst: true };
    if s.get(p).is_some_and(|&c| c != b',') {
        dst.off = -hms(s, &mut p)?;
    }
    let date = |p: &mut usize| -> Option<(Day, i64)> {
        if s.get(*p) != Some(&b',') {
            return None;
        }
        *p += 1;
        let d = match s.get(*p)? {
            b'M' => {
                *p += 1;
                let m = num(s, p)?;
                *p += 1;
                let w = num(s, p)?;
                *p += 1;
                let d = num(s, p)?;
                Day::Month(m, w, d)
            }
            b'J' => {
                *p += 1;
                Day::Julian(num(s, p)?)
            }
            _ => Day::Zero(num(s, p)?),
        };
        let mut t = 7200;
        if s.get(*p) == Some(&b'/') {
            *p += 1;
            t = hms(s, p)?;
        }
        Some((d, t))
    };
    // no rule: the US rule (glibc's default varies with the year)
    let (a, b) = match date(&mut p) {
        Some(a) => (a, date(&mut p)?),
        None => ((Day::Month(3, 2, 0), 7200), (Day::Month(11, 1, 0), 7200)),
    };
    Some(Rule { std, dst: Some((dst, a, b)) })
}

fn is_leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

/// Days from 1970-01-01 to y-m-d (m 1-12)
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// (year, month 1-12, day) of a day count since 1970-01-01
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Seconds since the epoch of local midnight (as if UTC) of rule day `d` in year `y`, plus `t`
fn rule_secs(y: i64, d: Day, t: i64) -> i64 {
    let day = match d {
        Day::Month(m, w, wd) => {
            let first = days_from_civil(y, m, 1);
            let first_wd = (first + 4).rem_euclid(7);
            let mut day = first + (wd - first_wd).rem_euclid(7) + (w - 1) * 7;
            let mdays = days_from_civil(if m == 12 { y + 1 } else { y }, if m == 12 { 1 } else { m + 1 }, 1) - first;
            while day - first >= mdays {
                day -= 7;
            }
            day
        }
        Day::Julian(n) => days_from_civil(y, 1, 1) + n - 1 + i64::from(is_leap(y) && n >= 60),
        Day::Zero(n) => days_from_civil(y, 1, 1) + n,
    };
    day * 86400 + t
}

impl Rule {
    fn at(&self, t: i64) -> Kind {
        let Some((dst, (sd, st), (ed, et))) = self.dst else { return self.std };
        let (y, _, _) = civil_from_days((t + self.std.off).div_euclid(86400));
        let start = rule_secs(y, sd, st) - self.std.off;
        let end = rule_secs(y, ed, et) - dst.off;
        let in_dst = if start < end { t >= start && t < end } else { !(t >= end && t < start) };
        if in_dst {
            dst
        } else {
            self.std
        }
    }
}

impl Zone {
    fn at(&self, t: i64) -> Kind {
        if let (Some(last), Some(f)) = (self.trans.last(), &self.footer) {
            if t >= *last {
                return f.at(t);
            }
        }
        if self.trans.is_empty() {
            // a rule string alone has no history before 1970 (as in glibc)
            return self.footer.as_ref().filter(|_| t >= 0).map_or(self.kinds[0], |f| f.at(t));
        }
        match self.trans.partition_point(|&x| x <= t) {
            0 => self.kinds.iter().copied().find(|k| !k.dst).unwrap_or(self.kinds[0]),
            n => self.kinds[self.idx[n - 1] as usize],
        }
    }
}

const UTC: Kind = Kind { off: 0, dst: false };

fn load() -> Option<Zone> {
    let rule_zone = |r: Rule| Zone { trans: vec![], idx: vec![], kinds: vec![r.std], footer: Some(r) };
    match std::env::var_os("TZ") {
        None => parse_tzif(&std::fs::read("/etc/localtime").ok()?),
        Some(tz) => {
            let tz = tz.to_string_lossy().into_owned();
            let name = tz.strip_prefix(':').unwrap_or(&tz);
            if name.is_empty() {
                return None;
            }
            let path = if name.starts_with('/') { name.to_string() } else { format!("/usr/share/zoneinfo/{name}") };
            match std::fs::read(&path).ok().and_then(|b| parse_tzif(&b)) {
                Some(z) => Some(z),
                None => parse_posix(name.as_bytes()).map(rule_zone),
            }
        }
    }
}

/// `[tm_sec, tm_min, tm_hour, tm_mday, tm_mon, tm_year, tm_wday, tm_yday,
/// tm_isdst]` of the local time at `t` seconds since the epoch
pub fn localtime(t: i64) -> [i32; 9] {
    static ZONE: OnceLock<Option<Zone>> = OnceLock::new();
    let k = ZONE.get_or_init(load).as_ref().map_or(UTC, |z| z.at(t));
    let l = t + k.off;
    let days = l.div_euclid(86400);
    let secs = l.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let yday = days - days_from_civil(y, 1, 1);
    [
        (secs % 60) as i32,
        (secs / 60 % 60) as i32,
        (secs / 3600) as i32,
        d as i32,
        m as i32 - 1,
        (y - 1900) as i32,
        (days + 4).rem_euclid(7) as i32,
        yday as i32,
        i32::from(k.dst),
    ]
}
