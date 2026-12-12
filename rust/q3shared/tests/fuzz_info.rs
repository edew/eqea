//! Property and fuzz tests of q_shared's info strings, `COM_Parse` and the
//! C formatter (plain `#[test]`s on q3core's PRNG, no fuzz framework).
//!
//! - Info_SetValueForKey / Info_ValueForKey / Info_RemoveKey / Info_NextPair
//!   against a model (a list of pairs): what was set is found, what was
//!   removed is gone, the others stay, and the iteration lists the pairs.
//! - the same functions on random and mutated info strings: a value, an
//!   unchanged buffer, or a raised ComError (oversize string), never a
//!   panic of another kind.
//! - `c_snprintf` on random format strings and arguments.
//!
//! Every failing assertion prints its seed and iteration; `Rng::new(seed)`
//! replays it. Run the long version with
//!
//!     Q3_FUZZ_ITERS=500000 cargo test --release -p q3shared --test fuzz_info

use q3core::prng::{guarded, iterations, seed, Rng};
use q3shared::error::catch;
use q3shared::q_shared::*;
use q3shared::qvm_fmt::{c_snprintf, QvmArg};
use std::ffi::{c_char, CStr, CString};

const MAX_INFO_STRING: usize = 1024;

fn buf_of(s: &[u8], size: usize) -> Vec<c_char> {
    let mut v = vec![0 as c_char; size];
    for (d, &b) in v.iter_mut().zip(s) {
        *d = b as c_char;
    }
    v
}

fn string_of(buf: &[c_char]) -> Vec<u8> {
    buf.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect()
}

/// A key or value without the characters Info_SetValueForKey refuses.
fn word(r: &mut Rng, max: usize) -> CString {
    let alphabet = b"abcXYZ019_-. /:!@#$%^&*()[]{}<>?~`',";
    let n = r.below(max);
    CString::new((0..n).map(|_| alphabet[r.below(alphabet.len())]).collect::<Vec<u8>>()).unwrap()
}

fn lower(b: &[u8]) -> Vec<u8> {
    b.to_ascii_lowercase()
}

#[test]
fn info_set_get_remove_match_a_model() {
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0x1f0, i);
        let mut r = Rng::new(s);
        let mut buf = vec![0 as c_char; MAX_INFO_STRING];
        // the model: pairs in the order the string holds them (a new key goes first)
        let mut model: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
        for step in 0..1 + r.below(30) {
            let key = if r.below(3) == 0 && !model.is_empty() {
                CString::new(model[r.below(model.len())].0.clone()).unwrap()
            } else {
                word(&mut r, 12)
            };
            let ctx = format!("seed={s:#x} iter={i} step={step} key={key:?}");
            if key.as_bytes().is_empty() {
                continue;
            }
            match r.below(3) {
                0 | 1 => {
                    let value = word(&mut r, 20);
                    Info_SetValueForKey(&mut buf, &key, &value);
                    // the old pair goes first; the new one is added unless it is empty or
                    // would not fit (then the string is what the removal left)
                    model.retain(|(k, _)| k != key.as_bytes());
                    let kept: usize = model.iter().map(|(k, v)| 2 + k.len() + v.len()).sum();
                    let pair_len = 2 + key.as_bytes().len() + value.as_bytes().len();
                    if !value.as_bytes().is_empty() && pair_len + kept < MAX_INFO_STRING {
                        model.insert(0, (key.as_bytes().to_vec(), value.as_bytes().to_vec()));
                    }
                }
                _ => {
                    Info_RemoveKey(&mut buf, &key);
                    model.retain(|(k, _)| k != key.as_bytes());
                }
            }
            // the string is the model's pairs, and every value reads back
            let now = string_of(&buf);
            let expect: Vec<u8> = model.iter().flat_map(|(k, v)| [&b"\\"[..], k, b"\\", v].concat()).collect();
            assert_eq!(now, expect, "{ctx}");
            assert!(now.len() < MAX_INFO_STRING, "{ctx}");
            let cs = CString::new(now.clone()).unwrap();
            for (k, v) in &model {
                let got = Info_ValueForKey(&cs, &CString::new(k.clone()).unwrap());
                // the lookup is case-insensitive: the first pair with an equal lowercase key wins
                let first = model.iter().find(|(k2, _)| lower(k2) == lower(k)).unwrap();
                assert_eq!(got.as_bytes(), &first.1[..], "{ctx} k={k:?} v={v:?}");
            }
            // iteration lists the pairs in order
            let mut head: &CStr = &cs;
            for (k, v) in &model {
                let (nk, nv) = Info_NextPair(&mut head);
                assert_eq!((nk.as_bytes(), nv.as_bytes()), (&k[..], &v[..]), "{ctx}");
            }
            let (nk, _) = Info_NextPair(&mut head);
            assert!(nk.as_bytes().is_empty(), "{ctx}: more pairs than the model");
        }
    }
}

#[test]
fn info_refuses_what_it_cannot_hold() {
    let mut buf = vec![0 as c_char; MAX_INFO_STRING];
    for bad in [c"a\\b", c"a;b", c"a\"b"] {
        Info_SetValueForKey(&mut buf, c"key", bad);
        Info_SetValueForKey(&mut buf, bad, c"value");
        assert_eq!(string_of(&buf), b"", "{bad:?}");
    }
    // a pair too long for the string is refused, the string stays valid
    Info_SetValueForKey(&mut buf, c"name", c"x");
    let long = CString::new(vec![b'v'; 1100]).unwrap();
    Info_SetValueForKey(&mut buf, c"big", &long);
    assert_eq!(string_of(&buf), b"\\name\\x");
    // exactly full and one over
    for len in 1015..1022 {
        let mut b = vec![0 as c_char; MAX_INFO_STRING];
        let v = CString::new(vec![b'v'; len]).unwrap();
        Info_SetValueForKey(&mut b, c"k", &v);
        assert!(string_of(&b).len() < MAX_INFO_STRING, "len {len}");
    }
    // a buffer shorter than the pair
    let mut small = vec![0 as c_char; 8];
    Info_SetValueForKey(&mut small, c"longkey", c"longvalue");
    assert_eq!(string_of(&small), b"");
}

fn garbage_info(r: &mut Rng) -> Vec<u8> {
    let alphabet = b"\\\\\\ab;\"\x7f\xff 01";
    let n = r.below(120);
    (0..n).map(|_| alphabet[r.below(alphabet.len())]).collect()
}

#[test]
fn info_functions_on_garbage() {
    let n = iterations(5000);
    for i in 0..n {
        let s = seed(0x1f1, i);
        let mut r = Rng::new(s);
        let bytes: Vec<u8> = if r.below(4) == 0 {
            // may be oversize: that raises ERR_DROP, which is allowed
            (0..900 + r.below(500)).map(|_| *r.pick(&[b'\\', b'a', b'b'])).collect()
        } else {
            garbage_info(&mut r)
        };
        let cs = CString::new(bytes.iter().copied().filter(|&b| b != 0).collect::<Vec<u8>>()).unwrap();
        let key = word(&mut r, 5);
        guarded(s, i, || {
            // a raised ComError is the only exception allowed
            let _ = catch(|| Info_ValueForKey(&cs, &key));
            let _ = Info_Validate(&cs);
            let mut head: &CStr = &cs;
            for _ in 0..cs.as_bytes().len() + 2 {
                let (k, _) = Info_NextPair(&mut head);
                if k.as_bytes().is_empty() {
                    break;
                }
            }
            let mut buf = buf_of(cs.as_bytes(), [MAX_INFO_STRING, 2000, cs.as_bytes().len() + 1][r.below(3)]);
            let _ = catch(|| Info_RemoveKey(&mut buf, &key));
            let _ = catch(|| Info_SetValueForKey(&mut buf, &key, &word(&mut Rng::new(s), 10)));
            let mut big = buf_of(cs.as_bytes(), 8192 + 8);
            let _ = catch(|| Info_RemoveKey_Big(&mut big, &key));
            let _ = catch(|| Info_SetValueForKey_Big(&mut big, &key, c"v"));
        });
    }
}

/// The pairs of an info string, parsed by `Info_NextPair`, set one by one
/// into a fresh buffer, give the same lookups.
#[test]
fn info_roundtrip_through_next_pair() {
    let n = iterations(2000);
    for i in 0..n {
        let s = seed(0x1f2, i);
        let mut r = Rng::new(s);
        let mut a = vec![0 as c_char; MAX_INFO_STRING];
        for _ in 0..r.below(15) {
            // (an empty key would end the iteration)
            let key = CString::new([b"k".as_slice(), word(&mut r, 8).as_bytes()].concat()).unwrap();
            Info_SetValueForKey(&mut a, &key, &word(&mut r, 12));
        }
        let ca = CString::new(string_of(&a)).unwrap();
        let mut b = vec![0 as c_char; MAX_INFO_STRING];
        let mut head: &CStr = &ca;
        let mut pairs = Vec::new();
        loop {
            let (k, v) = Info_NextPair(&mut head);
            if k.as_bytes().is_empty() {
                break;
            }
            pairs.push((k, v));
        }
        for (k, v) in pairs.iter().rev() {
            Info_SetValueForKey(&mut b, k, v);
        }
        assert_eq!(string_of(&a), string_of(&b), "seed={s:#x} iter={i}");
    }
}

// ---- COM_Parse ------------------------------------------------------------------

#[test]
fn com_compress_and_parse1d_matrix_on_garbage() {
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0x1f3, i);
        let mut r = Rng::new(s);
        let len = r.below(200);
        let mut text: Vec<u8> = (0..len).map(|_| *r.pick(b"ab /*\n\t\"{}()0.5-e")).collect();
        text.push(0);
        guarded(s, i, || {
            let mut data = buf_of(&text, text.len());
            let out_len = COM_Compress(&mut data);
            assert!(out_len >= 0 && out_len as usize <= text.len(), "compressed longer than its input");
            let chars = buf_of(&text, text.len());
            let mut cursor = Some(&chars[..]);
            let mut m = [0f32; 6];
            let _ = catch(|| Parse1DMatrix(&mut cursor, 1 + r.below(5) as i32, &mut m));
        });
    }
}

// ---- the C formatter ---------------------------------------------------------------

#[test]
fn c_snprintf_on_random_formats() {
    let n = iterations(5000);
    let pieces: &[&str] = &[
        "%", "%%", "%d", "%i", "%u", "%x", "%X", "%o", "%c", "%s", "%f", "%e", "%g", "%p", "%5d", "%-5d", "%05d", "%+d",
        "%.3f", "%10.2f", "%*d", "%.*s", "%ld", "%lld", "%hd", "%hhd", "%n", "%z", "%5", "%.", "%-", "abc", " ", "\n",
        "%#x", "% d", "%08.3e", "%lu", "%Lf", "%%%", "%1$d", "%9999d", "%.2000f", "%s%s%s",
    ];
    for i in 0..n {
        let s = seed(0x1f4, i);
        let mut r = Rng::new(s);
        let mut fmt = String::new();
        for _ in 0..1 + r.below(8) {
            fmt.push_str(r.pick(pieces));
        }
        let fmt = CString::new(fmt).unwrap();
        let text = CString::new(word(&mut r, 20)).unwrap();
        // (a `*` takes an argument as the width: a huge one would allocate gigabytes, as glibc would try to)
        let (a, b, c) = (r.below(3000) as i32 - 100, r.f32_bits() as f64, r.below(3000) as u64);
        // more arguments than the format can take (a formatter panics on too few)
        let args: Vec<&dyn QvmArg> = (0..30).map(|k| [&a as &dyn QvmArg, &b, &text, &c][k % 4]).collect();
        let take = 30;
        let size = [0usize, 1, 5, 64, 1024][r.below(5)];
        guarded(s, i, || {
            let mut out = vec![0 as c_char; size];
            let _ = c_snprintf(&mut out, &fmt, &args[..take]);
            if size > 0 {
                assert!(out.contains(&0), "no terminator");
            }
        });
    }
}

/// Rust's own formatter panics for a precision above 65535; glibc prints the
/// zeros (found by `c_snprintf_on_random_formats` once, then fixed in cfloat).
#[test]
fn c_snprintf_huge_precision() {
    let mut out = vec![0 as c_char; 100];
    for fmt in [c"%.70000f", c"%.70000e", c"%.70000g", c"%#.70000g"] {
        for v in [0.0f64, 1.5, -1e300, 5e-324, f64::NAN, f64::INFINITY] {
            // cut at 99 bytes; the length returned is the whole output's
            let n = c_snprintf(&mut out, fmt, &[&v]);
            assert!(n >= 1, "{fmt:?} {v}");
            if fmt == c"%.70000f" && v == 1.5 {
                assert_eq!(n, 70002);
                assert!(string_of(&out).starts_with(b"1.5000"));
            }
        }
    }
}
