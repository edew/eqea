//! q3shared's q_shared.rs and q_math.rs against the original q_shared.c
//! and q_math.c (crate q3ref, renamed ref_*), and Q_acos against
//! common.c's (cref_Q_acos).
//!
//! Every function gets the same generated input on both sides; return
//! values, whole output buffers (bytes past the terminator included, from
//! buffers pre-filled with the same pattern), the offsets of returned
//! pointers, global state (com_lines, the va and Info_ValueForKey
//! buffers) and printed text must be the same, and floats the same bits.
//!
//! Inputs where either side would call Com_Error (which aborts the test
//! process) run in a child process instead (`errors`): both must abort
//! with the same message. Inputs where the C is undefined, and the port
//! clamps by design, are kept out (and listed where generated):
//! - COM_DefaultExtension of "" (the C reads path[-1] and before);
//! - quoted COM_Parse tokens of MAX_TOKEN_CHARS or more (the C writes
//!   com_token[MAX_TOKEN_CHARS]);
//! - Com_sprintf/va results of 32000 characters or more (vsprintf past the
//!   C's buffer);
//! - Info_SetValueForKey(_Big) whose result is exactly MAX_INFO_STRING
//!   (BIG_INFO_STRING) long (the C writes one past its buffers);
//! - AngleSubtract/AnglesSubtract of infinities or values over 1e7 (the C
//!   loops for ever, or for a very long time).

#![allow(static_mut_refs, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr::{null, null_mut};

use proptest::prelude::*;
// the engine the port prints and stops through (Com_Printf, Com_Error)
extern crate qcommon;
use q3ref::*;
use q3shared::q_math::{self as m, CPlane, Vec3};
use q3shared::q_shared::{self as s, QInt64};

static STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn take_output() -> Vec<u8> {
    let mut buf = vec![0u8; 1 << 20];
    let n = unsafe { ref_shim_take_output(buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    buf.truncate(n.max(0) as usize);
    buf
}

/// v with a terminator, in a buffer of `size` bytes filled with 0x5a, and
/// one more terminator after it: the code may step past v's terminator
/// (SkipRestOfLine does) and must then read the 0x5a's and stop, not
/// run off the end into bytes that differ between the two sides' copies
fn buf(v: &[u8], size: usize) -> Vec<u8> {
    let mut b = vec![0x5au8; size.max(v.len() + 1)];
    b[..v.len()].copy_from_slice(v);
    b[v.len()] = 0;
    b.push(0);
    b
}

fn z(v: &[u8]) -> Vec<u8> {
    let mut b = v.to_vec();
    b.push(0);
    b
}

fn p(b: &mut [u8]) -> *mut c_char {
    b.as_mut_ptr() as *mut c_char
}

unsafe fn cstr(p: *const c_char) -> Vec<u8> {
    CStr::from_ptr(p).to_bytes().to_vec()
}

/// a pointer's offset from base, or None for NULL
fn off(p: *const c_char, base: *const c_char) -> Option<isize> {
    (!p.is_null()).then(|| unsafe { p.offset_from(base) })
}

/// A float's bits, any NaN as one: when an operation has two NaN operands
/// the x86 result is the first operand's, and which one that is is the
/// compiler's choice of operand order, which C leaves open.
trait Fb {
    fn fb(self) -> u32;
}

impl Fb for f32 {
    fn fb(self) -> u32 {
        if self.is_nan() { 0x7fc0_0000 } else { self.to_bits() }
    }
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|f| f.fb()).collect()
}

/// q_shared.c's Info_RemoveKey(_Big) strcpy over the string they are
/// shortening, which overlaps (undefined in C: glibc's vectorised strcpy
/// can garble the end of a long string). Here strcpy copies a byte at a
/// time from the front, as the C was written for and as the port's
/// memmove does; for strings that do not overlap it is strcpy.
#[no_mangle]
pub unsafe extern "C" fn strcpy(dest: *mut c_char, src: *const c_char) -> *mut c_char {
    let mut i = 0;
    loop {
        let c = *src.add(i);
        *dest.add(i) = c;
        if c == 0 {
            return dest;
        }
        i += 1;
    }
}

macro_rules! same {
    ($what:expr, $a:expr, $b:expr) => {{
        let (a, b) = ($a, $b);
        prop_assert_eq!(&a, &b, "{}", $what);
        a
    }};
}

/// Runs the C, takes its output, runs the port, takes its output; both
/// outputs and both results must be the same.
macro_rules! both {
    ($what:expr, $c:expr, $r:expr) => {{
        let _ = take_output();
        let c = $c;
        let oc = take_output();
        let r = $r;
        let or = take_output();
        prop_assert_eq!(String::from_utf8_lossy(&oc), String::from_utf8_lossy(&or), "{} output", $what);
        prop_assert_eq!(&c, &r, "{}", $what);
        c
    }};
}

// ---------------------------------------------------------------------------
// strings

/// Bytes the string routines treat specially, any byte from 0x80 up, and
/// letters in both cases.
fn sbyte() -> impl Strategy<Value = u8> {
    prop_oneof![
        4 => b'a'..=b'f',
        2 => b'A'..=b'F',
        2 => prop::sample::select(b"/\\.^\"';:*?[]-_ \t\n\r{}()+0123456789".to_vec()),
        2 => 0x80u8..=0xff,
        1 => 1u8..=0x1f,
        1 => 1u8..=0xff,
    ]
}

fn sbytes(max: usize) -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(sbyte(), 0..max)
}

fn nonzero(max: usize) -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(1u8..=255, 0..max)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn strncpyz(src in sbytes(40), size in 1usize..48) {
        let _g = lock();
        let src = z(&src);
        let mut c = vec![0x77u8; 48];
        let mut r = c.clone();
        unsafe {
            ref_Q_strncpyz(p(&mut c), src.as_ptr() as *const c_char, size as c_int);
            s::Q_strncpyz(p(&mut r), src.as_ptr() as *const c_char, size as c_int);
        }
        same!("Q_strncpyz buffer", c, r);
    }

    #[test]
    fn compares(a in sbytes(12), b in sbytes(12), n in -3i32..16, nulls in 0u8..4) {
        let _g = lock();
        let (a, b) = (z(&a), z(&b));
        let pa = if nulls & 1 != 0 { null() } else { a.as_ptr() as *const c_char };
        let pb = if nulls & 2 != 0 { null() } else { b.as_ptr() as *const c_char };
        unsafe {
            same!("Q_stricmpn", ref_Q_stricmpn(pa, pb, n), s::Q_stricmpn(pa, pb, n));
            same!("Q_stricmp", ref_Q_stricmp(pa, pb), s::Q_stricmp(pa, pb));
            if nulls == 0 {
                same!("Q_strncmp", ref_Q_strncmp(pa, pb, n), s::Q_strncmp(pa, pb, n));
            }
        }
    }

    #[test]
    fn case_and_clean(v in sbytes(40), extra in 0usize..8) {
        let _g = lock();
        let base = buf(&v, v.len() + 1 + extra);
        unsafe {
            for f in 0..3 {
                let (mut c, mut r) = (base.clone(), base.clone());
                let (pc, pr) = (p(&mut c), p(&mut r));
                let (oc, or) = match f {
                    0 => (ref_Q_strlwr(pc), s::Q_strlwr(pr)),
                    1 => (ref_Q_strupr(pc), s::Q_strupr(pr)),
                    _ => (ref_Q_CleanStr(pc), s::Q_CleanStr(pr)),
                };
                same!(format!("case/clean {f} return"), off(oc, pc), off(or, pr));
                same!(format!("case/clean {f} buffer"), c, r);
            }
            let pv = base.as_ptr() as *const c_char;
            same!("Q_PrintStrlen", ref_Q_PrintStrlen(pv), s::Q_PrintStrlen(pv));
            same!("Q_PrintStrlen NULL", ref_Q_PrintStrlen(null()), s::Q_PrintStrlen(null()));
            same!("Info_Validate", ref_Info_Validate(pv), s::Info_Validate(pv));
        }
    }

    #[test]
    fn strrchr_and_paths(v in sbytes(40), ch in -300i32..300, extra in 0usize..4) {
        let _g = lock();
        let mut base = buf(&v, v.len() + 1 + extra);
        let pv = p(&mut base);
        unsafe {
            same!("Q_strrchr", off(ref_Q_strrchr(pv, ch), pv), off(s::Q_strrchr(pv, ch), pv));
            same!("COM_SkipPath", off(ref_COM_SkipPath(pv), pv), off(s::COM_SkipPath(pv), pv));
            let mut c = vec![0x33u8; v.len() + 4];
            let mut r = c.clone();
            ref_COM_StripExtension(pv, p(&mut c));
            s::COM_StripExtension(pv, p(&mut r));
            same!("COM_StripExtension", c, r);
        }
    }

    #[test]
    fn strcat(dest in sbytes(30), src in sbytes(30), size_over in 1usize..40) {
        let _g = lock();
        // size > strlen(dest): Q_strcat stops with Com_Error otherwise
        let size = dest.len() + size_over;
        let base = buf(&dest, size + 8);
        let src = z(&src);
        let (mut c, mut r) = (base.clone(), base);
        both!(
            "Q_strcat",
            unsafe { ref_Q_strcat(p(&mut c), size as c_int, src.as_ptr() as *const c_char) },
            unsafe { s::Q_strcat(p(&mut r), size as c_int, src.as_ptr() as *const c_char) }
        );
        same!("Q_strcat buffer", c, r);
    }

    #[test]
    fn default_extension(path in sbytes(80), ext in sbytes(10), max in 1usize..140) {
        // "" is left out: the C reads before the path
        prop_assume!(!path.is_empty());
        let _g = lock();
        let base = buf(&path, 160);
        let ext = z(&ext);
        let (mut c, mut r) = (base.clone(), base);
        both!(
            "COM_DefaultExtension",
            unsafe { ref_COM_DefaultExtension(p(&mut c), max as c_int, ext.as_ptr() as *const c_char) },
            unsafe { s::COM_DefaultExtension(p(&mut r), max as c_int, ext.as_ptr() as *const c_char) }
        );
        same!("COM_DefaultExtension buffer", c, r);
    }

    #[test]
    fn swaps(sh in any::<i16>(), l in any::<i32>(), ll in any::<[u8; 8]>(), f in any::<u32>()) {
        let _g = lock();
        unsafe {
            same!("ShortSwap", ref_ShortSwap(sh), s::ShortSwap(sh));
            same!("ShortNoSwap", ref_ShortNoSwap(sh), s::ShortNoSwap(sh));
            same!("LongSwap", ref_LongSwap(l), s::LongSwap(l));
            same!("LongNoSwap", ref_LongNoSwap(l), s::LongNoSwap(l));
            same!("Long64Swap", ref_Long64Swap(RefQint64 { b: ll }).b, s::Long64Swap(QInt64 { b: ll }).b);
            same!("Long64NoSwap", ref_Long64NoSwap(RefQint64 { b: ll }).b, s::Long64NoSwap(QInt64 { b: ll }).b);
            let fl = f32::from_bits(f);
            same!("FloatSwap", ref_FloatSwap(&fl).to_bits(), s::FloatSwap(&fl).to_bits());
            same!("FloatNoSwap", ref_FloatNoSwap(&fl).to_bits(), s::FloatNoSwap(&fl).to_bits());
        }
    }

    #[test]
    fn clamp(a in fl(), b in fl(), v in fl()) {
        let _g = lock();
        same!("Com_Clamp", unsafe { ref_Com_Clamp(a, b, v) }.to_bits(), s::Com_Clamp(a, b, v).to_bits());
    }
}

#[test]
fn char_classes() {
    let _g = lock();
    for c in -1000..1000 {
        unsafe {
            assert_eq!(ref_Q_isprint(c), s::Q_isprint(c), "Q_isprint {c}");
            assert_eq!(ref_Q_islower(c), s::Q_islower(c), "Q_islower {c}");
            assert_eq!(ref_Q_isupper(c), s::Q_isupper(c), "Q_isupper {c}");
            assert_eq!(ref_Q_isalpha(c), s::Q_isalpha(c), "Q_isalpha {c}");
        }
    }
    for c in [i32::MIN, i32::MAX, 0x120, 0x161, -0x9f] {
        unsafe {
            assert_eq!(ref_Q_isprint(c), s::Q_isprint(c));
            assert_eq!(ref_Q_isalpha(c), s::Q_isalpha(c));
        }
    }
}

// ---------------------------------------------------------------------------
// parsing

/// Text pieces the tokenizer treats specially: comments (closed and not),
/// quotes (closed and not), newlines, bytes from 0x80 up (whitespace to
/// it), braces, long words around MAX_TOKEN_CHARS and NULs.
fn piece() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        6 => proptest::collection::vec(prop_oneof![b'a'..=b'z', b'0'..=b'9', Just(b'.'), Just(b'-')], 1..8),
        3 => prop::sample::select(vec![
            " ", "  ", "\t", "\n", "\r\n", "\n\n", "//", "// c\n", "/*", "*/", "/* x\n y */", "/", "*",
            "\"", "\"q w\"", "\"\n\"", "{", "}", "(", ")", "\"\"", "/\"", "a//b", "a/*b*/c", "\x01", "\x1f", "\x7f",
        ]).prop_map(|s| s.as_bytes().to_vec()),
        2 => proptest::collection::vec(0x80u8..=0xff, 1..4),
        1 => Just(vec![0u8]),
        // words around MAX_TOKEN_CHARS
        1 => (1018usize..1030, any::<u8>()).prop_map(|(n, c)| vec![b'a' + c % 26; n]),
        // quoted, around MAX_TOKEN_CHARS (from 1024 the C writes past
        // com_token, see parse)
        1 => (1015usize..1030, any::<bool>()).prop_map(|(n, close)| {
            let mut v = vec![b'"'];
            v.extend(std::iter::repeat_n(b'q', n));
            if close { v.push(b'"') }
            v
        }),
    ]
}

fn text() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(piece(), 0..30).prop_map(|v| v.concat())
}

#[derive(Debug, Clone)]
enum ParseOp {
    Parse,
    ParseExt(bool),
    SkipRestOfLine,
    SkipBraced,
    Error(Vec<u8>),
    Warning(Vec<u8>),
}

fn parse_op() -> impl Strategy<Value = ParseOp> {
    prop_oneof![
        6 => Just(ParseOp::Parse),
        6 => any::<bool>().prop_map(ParseOp::ParseExt),
        1 => Just(ParseOp::SkipRestOfLine),
        1 => Just(ParseOp::SkipBraced),
        1 => nonzero(40).prop_map(ParseOp::Error),
        1 => nonzero(40).prop_map(ParseOp::Warning),
    ]
}

/// One step on one side; returns what it can be compared on.
unsafe fn parse_step(c_side: bool, op: &ParseOp, data: &mut *mut c_char) -> (Vec<u8>, i32) {
    let tok = match op {
        ParseOp::Parse => {
            if c_side { ref_COM_Parse(data) } else { s::COM_Parse(data) }
        }
        ParseOp::ParseExt(lb) => {
            if c_side { ref_COM_ParseExt(data, *lb as c_int) } else { s::COM_ParseExt(data, *lb as c_int) }
        }
        ParseOp::SkipRestOfLine => {
            if data.is_null() {
                return (vec![], -1);
            }
            if c_side { ref_SkipRestOfLine(data) } else { s::SkipRestOfLine(data) }
            null_mut()
        }
        ParseOp::SkipBraced => {
            if c_side { ref_SkipBracedSection(data) } else { s::SkipBracedSection(data) }
            null_mut()
        }
        ParseOp::Error(m) | ParseOp::Warning(m) => {
            let m = z(m);
            let e = matches!(op, ParseOp::Error(_));
            match (c_side, e) {
                (true, true) => ref_COM_ParseError(c"%s".as_ptr(), m.as_ptr()),
                (true, false) => ref_COM_ParseWarning(c"%s".as_ptr(), m.as_ptr()),
                (false, true) => port_parse_error(c"%s".as_ptr(), m.as_ptr()),
                (false, false) => port_parse_warning(c"%s".as_ptr(), m.as_ptr()),
            }
            null_mut()
        }
    };
    let line = if c_side { ref_COM_GetCurrentParseLine() } else { s::COM_GetCurrentParseLine() };
    (if tok.is_null() { vec![] } else { cstr(tok) }, line)
}

extern "C" {
    // q_shared.rs's variadic entry points
    #[link_name = "COM_ParseError"]
    fn port_parse_error(format: *const c_char, ...);
    #[link_name = "COM_ParseWarning"]
    fn port_parse_warning(format: *const c_char, ...);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    #[test]
    fn parse(t in text(), ops in proptest::collection::vec(parse_op(), 1..60), name in nonzero(20)) {
        let _g = lock();
        let base = buf(&t, t.len() + 64);
        let name = z(&name);
        let (mut cb, mut rb) = (base.clone(), base);
        unsafe {
            both!("COM_BeginParseSession",
                ref_COM_BeginParseSession(name.as_ptr() as *const c_char),
                s::COM_BeginParseSession(name.as_ptr() as *const c_char));
            let (mut dc, mut dr) = (p(&mut cb), p(&mut rb));
            let (c0, r0) = (dc, dr);
            for (i, op) in ops.iter().enumerate() {
                // SkipRestOfLine steps past the terminator it stops at; past
                // the text's, it would walk the 0x5a's and step past the
                // buffer's end too, then the next read is off the buffer
                if matches!(op, ParseOp::SkipRestOfLine) && off(dc, c0).is_some_and(|o| o as usize > t.len()) {
                    break;
                }
                let _ = take_output();
                let a = parse_step(true, op, &mut dc);
                let oc = take_output();
                let b = parse_step(false, op, &mut dr);
                let or = take_output();
                same!(format!("step {i} {op:?} output"), String::from_utf8_lossy(&oc), String::from_utf8_lossy(&or));
                same!(format!("step {i} {op:?} token and line"), a, b);
                same!(format!("step {i} {op:?} data_p"), off(dc, c0), off(dr, r0));
                // A quoted token of MAX_TOKEN_CHARS or more characters ends
                // with com_token[MAX_TOKEN_CHARS] = 0: one past the C's array,
                // which in this build is com_parsename[0], so the C's parse
                // name is gone from then on (the port's com_token has the
                // byte). Stop comparing once the C's name is clobbered.
                ref_COM_ParseWarning(c"".as_ptr());
                let probe = take_output();
                let mut want = b"WARNING: ".to_vec();
                want.extend_from_slice(&name[..name.len() - 1]);
                want.extend_from_slice(b", line");
                if !probe.starts_with(&want) {
                    break;
                }
                if dc.is_null() && dr.is_null() && !matches!(op, ParseOp::Error(_) | ParseOp::Warning(_)) {
                    // once more at the end, then stop
                    let a = parse_step(true, &ParseOp::Parse, &mut dc);
                    let b = parse_step(false, &ParseOp::Parse, &mut dr);
                    same!("parse past the end", a, b);
                    break;
                }
            }
        }
        same!("text after parsing", cb, rb);
    }

    #[test]
    fn compress(t in text(), extra in 0usize..8) {
        let _g = lock();
        let base = buf(&t, t.len() + 1 + extra);
        let (mut c, mut r) = (base.clone(), base);
        let (nc, nr) = unsafe { (ref_COM_Compress(p(&mut c)), s::COM_Compress(p(&mut r))) };
        same!("COM_Compress length", nc, nr);
        same!("COM_Compress buffer", c, r);
    }

    #[test]
    fn matrices(vals in proptest::collection::vec(prop_oneof![
        Just("1".to_string()), Just("-2.5".to_string()), Just("1e10".to_string()), Just("x".to_string()),
        Just("nan".to_string()), Just("0x10".to_string()), (-1e6f64..1e6).prop_map(|f| format!("{f}")),
    ], 24), dims in (1i32..3, 1i32..3, 1i32..4), kind in 0u8..3) {
        let _g = lock();
        let (zd, y, x) = dims;
        let mut text = String::new();
        let mut k = 0;
        let n1 = |text: &mut String, k: &mut usize| {
            text.push_str("( ");
            for _ in 0..x { text.push_str(&vals[*k % 24]); text.push(' '); *k += 1; }
            text.push_str(") ");
        };
        match kind {
            0 => n1(&mut text, &mut k),
            1 => { text.push_str("( "); for _ in 0..y { n1(&mut text, &mut k) } text.push_str(") "); }
            _ => {
                text.push_str("( ");
                for _ in 0..zd { text.push_str("( "); for _ in 0..y { n1(&mut text, &mut k) } text.push_str(") "); }
                text.push_str(") ");
            }
        }
        text.push_str("tail");
        let base = z(text.as_bytes());
        let (mut cb, mut rb) = (base.clone(), base);
        let (mut mc, mut mr) = ([0x7fu32; 40].map(f32::from_bits), [0x7fu32; 40].map(f32::from_bits));
        unsafe {
            let (mut dc, mut dr) = (p(&mut cb), p(&mut rb));
            let (c0, r0) = (dc, dr);
            match kind {
                0 => { ref_Parse1DMatrix(&mut dc, x, mc.as_mut_ptr()); s::Parse1DMatrix(&mut dr, x, mr.as_mut_ptr()); }
                1 => { ref_Parse2DMatrix(&mut dc, y, x, mc.as_mut_ptr()); s::Parse2DMatrix(&mut dr, y, x, mr.as_mut_ptr()); }
                _ => { ref_Parse3DMatrix(&mut dc, zd, y, x, mc.as_mut_ptr()); s::Parse3DMatrix(&mut dr, zd, y, x, mr.as_mut_ptr()); }
            }
            same!("matrix", bits(&mc), bits(&mr));
            same!("matrix data_p", off(dc, c0), off(dr, r0));
        }
    }
}

/// Directed COM_Parse cases: comment and quote ends, token lengths at the
/// bound, line counting, NULs inside the text.
#[test]
fn parse_edges() {
    let _g = lock();
    let mut cases: Vec<Vec<u8>> = [
        &b"/* never closed"[..],
        b"// to the end",
        b"\"never closed",
        b"\"closed\"x",
        b"a\nb\n\nc /* \n\n */ d // x\n e",
        b"\"a\nb\" c",
        b"x\x00y z",
        b"\x00",
        b"",
        b"/",
        b"/*",
        b"*/",
        b"\"",
        b"a\"b\"c",
        b"\xff\xfe a \x80b",
        b"{ a { b } c } d",
        b"{ { }",
        b"}",
    ]
    .iter()
    .map(|s| s.to_vec())
    .collect();
    for n in [1022usize, 1023, 1024, 1025, 2047, 2048, 2049] {
        let mut v = vec![b'w'; n];
        v.extend_from_slice(b" next\nline");
        cases.push(v);
        let mut v = vec![b'"'];
        // 1024 and up: the C writes com_token[1024], its com_parsename[0];
        // each case begins a new parse session, so only the token is compared
        v.extend(std::iter::repeat_n(b'q', n));
        v.extend_from_slice(b"\" after");
        cases.push(v);
    }
    for t in &cases {
        for lb in [0, 1, 2] {
            let base = buf(t, t.len() + 8);
            let (mut cb, mut rb) = (base.clone(), base);
            unsafe {
                ref_COM_BeginParseSession(c"edges".as_ptr());
                s::COM_BeginParseSession(c"edges".as_ptr());
                let (mut dc, mut dr) = (p(&mut cb), p(&mut rb));
                let (c0, r0) = (dc, dr);
                for step in 0..12 {
                    let (tc, tr) = match lb {
                        2 => (ref_COM_Parse(&mut dc), s::COM_Parse(&mut dr)),
                        _ => (ref_COM_ParseExt(&mut dc, lb), s::COM_ParseExt(&mut dr, lb)),
                    };
                    assert_eq!(cstr(tc), cstr(tr), "{:?} lb {lb} step {step} token", String::from_utf8_lossy(t));
                    assert_eq!(off(dc, c0), off(dr, r0), "{:?} lb {lb} step {step} data_p", String::from_utf8_lossy(t));
                    assert_eq!(ref_COM_GetCurrentParseLine(), s::COM_GetCurrentParseLine(), "lines");
                    if dc.is_null() {
                        break;
                    }
                }
                let (mut dc, mut dr) = (p(&mut cb), p(&mut rb));
                ref_SkipBracedSection(&mut dc);
                s::SkipBracedSection(&mut dr);
                assert_eq!(off(dc, c0), off(dr, r0), "SkipBracedSection {:?}", String::from_utf8_lossy(t));
                assert_eq!(ref_COM_GetCurrentParseLine(), s::COM_GetCurrentParseLine(), "lines");
            }
            assert_eq!(cb, rb);
        }
        let _ = take_output();
    }
    // a NULL data pointer
    unsafe {
        let (mut dc, mut dr): (*mut c_char, *mut c_char) = (null_mut(), null_mut());
        assert_eq!(cstr(ref_COM_Parse(&mut dc)), cstr(s::COM_Parse(&mut dr)));
        assert!(dc.is_null() && dr.is_null());
        ref_COM_BeginParseSession(c"edges".as_ptr());
        s::COM_BeginParseSession(c"edges".as_ptr());
        port_parse_error(c"x %d".as_ptr(), 3);
        let a = take_output();
        ref_COM_ParseError(c"x %d".as_ptr(), 3);
        assert_eq!(take_output(), a);
    }
}

// ---------------------------------------------------------------------------
// Com_sprintf and va

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    #[test]
    fn sprintf(len in prop_oneof![0usize..100, 900usize..1100, 31900usize..32000], fill in 1u8..=255,
               size in prop_oneof![1usize..64, 900usize..1100, 31990usize..32100], n in any::<i32>(), f in fl(), fmt in 0u8..4,
               near in prop_oneof![2 => Just(None), 1 => (-2i32..=2).prop_map(Some)]) {
        let _g = lock();
        let arg = z(&vec![fill; len]);
        // keep the whole result under 32000 (the C overruns its buffer at that)
        let fmts: [&CStr; 4] = [c"%s", c"%s%i", c"%i:%s", c"%.2f%s"];
        let extra = match fmt { 0 => 0, 1 | 2 => format!("{n}").len() + (fmt as usize - 1), _ => 1000 };
        prop_assume!(len + extra < 31990 && (fmt != 3 || (f.is_finite() && f.abs() < 1e30) || !f.is_finite()));
        // or a size around the result's length, where the overflow message
        // starts (the result's length is known but for %.2f)
        let size = match near {
            Some(d) if fmt != 3 => (len as i32 + extra as i32 + d).max(1) as usize,
            _ => size,
        };
        let mut c = vec![0x11u8; size + 16];
        let mut r = c.clone();
        let a = arg.as_ptr() as *const c_char;
        unsafe {
            match fmt {
                0 => { both!("Com_sprintf", ref_Com_sprintf(p(&mut c), size as c_int, fmts[0].as_ptr(), a),
                                            s::com_sprintf(p(&mut r), size as c_int, fmts[0].as_ptr(), a)); }
                1 => { both!("Com_sprintf", ref_Com_sprintf(p(&mut c), size as c_int, fmts[1].as_ptr(), a, n),
                                            s::com_sprintf(p(&mut r), size as c_int, fmts[1].as_ptr(), a, n)); }
                2 => { both!("Com_sprintf", ref_Com_sprintf(p(&mut c), size as c_int, fmts[2].as_ptr(), n, a),
                                            s::com_sprintf(p(&mut r), size as c_int, fmts[2].as_ptr(), n, a)); }
                _ => {
                    let a = if len > 30000 { c"".as_ptr() } else { a };
                    both!("Com_sprintf", ref_Com_sprintf(p(&mut c), size as c_int, fmts[3].as_ptr(), f as f64, a),
                                         s::com_sprintf(p(&mut r), size as c_int, fmts[3].as_ptr(), f as f64, a));
                }
            }
        }
        same!("Com_sprintf buffer", c, r);
    }

    #[test]
    fn va(a in prop_oneof![0usize..64, 31900usize..31999], b in 0usize..64, n in any::<i32>(), fill in 1u8..=255) {
        let _g = lock();
        let (sa, sb) = (z(&vec![fill; a]), z(&vec![b'x'; b]));
        unsafe {
            // two calls in a row: each side's two buffers in turn
            let c1 = ref_va(c"%s".as_ptr(), sa.as_ptr());
            let c2 = ref_va(c"%i%s".as_ptr(), n, sb.as_ptr());
            let r1 = s::va_(c"%s".as_ptr(), sa.as_ptr());
            let r2 = s::va_(c"%i%s".as_ptr(), n, sb.as_ptr());
            same!("va 1", cstr(c1), cstr(r1));
            same!("va 2", cstr(c2), cstr(r2));
            let c3 = ref_va(c"%s".as_ptr(), sb.as_ptr());
            let r3 = s::va_(c"%s".as_ptr(), sb.as_ptr());
            same!("va 3 reuses the first buffer", c3 == c1, r3 == r1);
            same!("va 3", cstr(c3), cstr(r3));
        }
    }
}

// ---------------------------------------------------------------------------
// info strings

/// Keys and values: short ones from a small alphabet (so keys repeat, in
/// both cases), ones with \ ; and ", bytes from 0x80 up, and long ones to
/// bring the string near its bound.
fn info_word() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        6 => proptest::collection::vec(prop_oneof![b'a'..=b'c', b'A'..=b'C'], 1..3),
        2 => proptest::collection::vec(prop_oneof![b'a'..=b'z', b'0'..=b'9', 0x80u8..=0xff, Just(b' ')], 0..12),
        1 => proptest::collection::vec(prop_oneof![b'a'..=b'b', Just(b'\\'), Just(b';'), Just(b'"')], 1..4),
        1 => (100usize..1100, any::<u8>()).prop_map(|(n, c)| vec![b'k' + c % 8; n]),
        1 => (6000usize..8200, any::<u8>()).prop_map(|(n, c)| vec![b'k' + c % 8; n]),
    ]
}

#[derive(Debug, Clone)]
enum InfoOp {
    Value(Vec<u8>),
    Remove(Vec<u8>),
    Set(Vec<u8>, Vec<u8>),
    Pairs,
    Validate,
}

fn info_op() -> impl Strategy<Value = InfoOp> {
    prop_oneof![
        2 => info_word().prop_map(InfoOp::Value),
        1 => info_word().prop_map(InfoOp::Remove),
        5 => (info_word(), info_word()).prop_map(|(k, v)| InfoOp::Set(k, v)),
        1 => Just(InfoOp::Pairs),
        1 => Just(InfoOp::Validate),
    ]
}

/// The length an info string would have after Info_SetValueForKey(_Big),
/// as the port computes it; None when it refuses before that.
unsafe fn set_result_len(s: &[u8], key: &[u8], value: &[u8], max: usize) -> Option<usize> {
    let bad = |v: &[u8]| v.iter().any(|&b| b == b'\\' || b == b';' || b == b'"');
    if bad(key) || bad(value) || value.is_empty() {
        return None;
    }
    let mut copy = s.to_vec();
    let k = z(key);
    if max == 1024 {
        s::Info_RemoveKey(p(&mut copy), k.as_ptr() as *const c_char);
    } else {
        s::Info_RemoveKey_Big(p(&mut copy), k.as_ptr() as *const c_char);
    }
    let left = CStr::from_ptr(copy.as_ptr() as *const c_char).to_bytes().len();
    let newi = (key.len() + value.len() + 2).min(max - 1);
    Some(newi + left)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn info(big in any::<bool>(), init in proptest::collection::vec((info_word(), info_word()), 0..6),
            ops in proptest::collection::vec(info_op(), 1..30)) {
        let _g = lock();
        let max = if big { 8192 } else { 1024 };
        // a starting string as a server would build it, cut below the bound
        let mut start = Vec::new();
        for (k, v) in &init {
            start.push(b'\\');
            start.extend_from_slice(k);
            start.push(b'\\');
            start.extend_from_slice(v);
        }
        start.truncate(max - 1);
        let base = buf(&start, max + 16);
        let (mut c, mut r) = (base.clone(), base);
        unsafe {
            for (i, op) in ops.iter().enumerate() {
                match op {
                    InfoOp::Value(k) => {
                        let k = z(k);
                        both!("Info_ValueForKey",
                            cstr(ref_Info_ValueForKey(p(&mut c), k.as_ptr() as *const c_char)),
                            cstr(s::Info_ValueForKey(p(&mut r), k.as_ptr() as *const c_char)));
                    }
                    InfoOp::Remove(k) => {
                        let k = z(k);
                        both!("Info_RemoveKey",
                            if big { ref_Info_RemoveKey_Big(p(&mut c), k.as_ptr() as *const c_char) }
                            else { ref_Info_RemoveKey(p(&mut c), k.as_ptr() as *const c_char) },
                            if big { s::Info_RemoveKey_Big(p(&mut r), k.as_ptr() as *const c_char) }
                            else { s::Info_RemoveKey(p(&mut r), k.as_ptr() as *const c_char) });
                    }
                    InfoOp::Set(k, v) => {
                        // exactly at the bound the C writes past its buffers
                        if set_result_len(&r, k, v, max) == Some(max) {
                            continue;
                        }
                        let (k, v) = (z(k), z(v));
                        both!(format!("op {i} Info_SetValueForKey"),
                            if big { ref_Info_SetValueForKey_Big(p(&mut c), k.as_ptr() as *const c_char, v.as_ptr() as *const c_char) }
                            else { ref_Info_SetValueForKey(p(&mut c), k.as_ptr() as *const c_char, v.as_ptr() as *const c_char) },
                            if big { s::Info_SetValueForKey_Big(p(&mut r), k.as_ptr() as *const c_char, v.as_ptr() as *const c_char) }
                            else { s::Info_SetValueForKey(p(&mut r), k.as_ptr() as *const c_char, v.as_ptr() as *const c_char) });
                    }
                    InfoOp::Pairs => {
                        let mut hc = c.as_ptr() as *const c_char;
                        let mut hr = r.as_ptr() as *const c_char;
                        for _ in 0..64 {
                            let mut kc = vec![0x22u8; 8200];
                            let mut vc = kc.clone();
                            let (mut kr, mut vr) = (kc.clone(), vc.clone());
                            ref_Info_NextPair(&mut hc, p(&mut kc), p(&mut vc));
                            s::Info_NextPair(&mut hr, p(&mut kr), p(&mut vr));
                            same!("Info_NextPair key", &kc[..], &kr[..]);
                            same!("Info_NextPair value", &vc[..], &vr[..]);
                            same!("Info_NextPair head", hc.offset_from(c.as_ptr() as *const c_char), hr.offset_from(r.as_ptr() as *const c_char));
                            if *hc == 0 { break; }
                        }
                    }
                    InfoOp::Validate => {
                        same!("Info_Validate", ref_Info_Validate(p(&mut c)), s::Info_Validate(p(&mut r)));
                    }
                }
                same!(format!("op {i} {op:?} buffer"), &c[..], &r[..]);
            }
        }
    }
}

/// Info_ValueForKey keeps two buffers in turn: a value stays good across
/// one more call.
#[test]
fn info_value_buffers() {
    let _g = lock();
    let s = z(b"\\a\\1\\b\\22\\c\\333");
    unsafe {
        let sp = s.as_ptr() as *const c_char;
        let c1 = ref_Info_ValueForKey(sp, c"a".as_ptr());
        let c2 = ref_Info_ValueForKey(sp, c"B".as_ptr());
        let r1 = s::Info_ValueForKey(sp, c"a".as_ptr());
        let r2 = s::Info_ValueForKey(sp, c"B".as_ptr());
        assert_eq!((cstr(c1), cstr(c2)), (cstr(r1), cstr(r2)));
        assert_eq!(cstr(ref_Info_ValueForKey(null(), c"a".as_ptr())), cstr(s::Info_ValueForKey(null(), c"a".as_ptr())));
        assert_eq!(cstr(ref_Info_ValueForKey(sp, null())), cstr(s::Info_ValueForKey(sp, null())));
    }
}

// ---------------------------------------------------------------------------
// errors: each in a child process

/// The calls that end in Com_Error, by number.
unsafe fn error_case(n: usize, c_side: bool) {
    let mut b = vec![b'x'; 9000];
    b[8999] = 0;
    let mut small = z(b"abc");
    let ps = p(&mut small);
    match (n, c_side) {
        (0, true) => ref_Q_strncpyz(ps, c"q".as_ptr(), 0),
        (0, false) => s::Q_strncpyz(ps, c"q".as_ptr(), 0),
        (1, true) => ref_Q_strcat(ps, 3, c"q".as_ptr()),
        (1, false) => s::Q_strcat(ps, 3, c"q".as_ptr()),
        (2, true) => drop(ref_Info_ValueForKey(p(&mut b), c"a".as_ptr())),
        (2, false) => drop(s::Info_ValueForKey(p(&mut b), c"a".as_ptr())),
        (3, true) => ref_Info_RemoveKey(p(&mut b), c"a".as_ptr()),
        (3, false) => s::Info_RemoveKey(p(&mut b), c"a".as_ptr()),
        (4, true) => ref_Info_SetValueForKey_Big(p(&mut b), c"a".as_ptr(), c"b".as_ptr()),
        (4, false) => s::Info_SetValueForKey_Big(p(&mut b), c"a".as_ptr(), c"b".as_ptr()),
        (5, true) => {
            let mut d = ps;
            ref_COM_MatchToken(&mut d, c"(".as_ptr() as *mut c_char)
        }
        (5, false) => {
            let mut d = ps;
            s::COM_MatchToken(&mut d, c"(".as_ptr() as *mut c_char)
        }
        (6, true) => {
            let mut d = ps;
            ref_Parse1DMatrix(&mut d, 2, [0f32; 2].as_mut_ptr())
        }
        (6, false) => {
            let mut d = ps;
            s::Parse1DMatrix(&mut d, 2, [0f32; 2].as_mut_ptr())
        }
        (7, true) => {
            b[1100] = 0;
            ref_Info_SetValueForKey(p(&mut b), c"a".as_ptr(), c"b".as_ptr())
        }
        (7, false) => {
            b[1100] = 0;
            s::Info_SetValueForKey(p(&mut b), c"a".as_ptr(), c"b".as_ptr())
        }
        (8, true) => {
            b[1100] = 0;
            ref_Info_RemoveKey_Big(p(&mut b), c"a".as_ptr());
            ref_Info_RemoveKey(p(&mut b), c"a".as_ptr())
        }
        (8, false) => {
            b[1100] = 0;
            s::Info_RemoveKey_Big(p(&mut b), c"a".as_ptr());
            s::Info_RemoveKey(p(&mut b), c"a".as_ptr())
        }
        _ => return,
    }
    eprintln!("returned");
}
const ERROR_CASES: usize = 9;

#[test]
#[ignore]
fn error_child() {
    let Ok(v) = std::env::var("QS_ERROR_CASE") else { return };
    extern "C" {
        fn signal(sig: c_int, handler: extern "C" fn(c_int)) -> usize;
        fn _exit(status: c_int) -> !;
    }
    extern "C" fn aborted(_: c_int) {
        unsafe { _exit(86) }
    }
    unsafe { signal(6, aborted) };
    let (n, side) = v.split_once(',').unwrap();
    unsafe { error_case(n.parse().unwrap(), side == "c") };
    unsafe { _exit(0) };
}

/// The message on stderr (the C's Com_Error prints the formatted message;
/// the port's Com_Error the same, from com_errorMessage) and the exit code.
fn run_error(n: usize, side: &str) -> (String, Option<i32>) {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["error_child", "--exact", "--ignored", "--nocapture", "--test-threads=1"])
        .env("QS_ERROR_CASE", format!("{n},{side}"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    // the test harness's own lines aside
    let msg = err.lines().filter(|l| !l.starts_with("running") && !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
    (msg, out.status.code())
}

#[test]
fn errors() {
    for n in 0..ERROR_CASES {
        let c = run_error(n, "c");
        let r = run_error(n, "r");
        assert_eq!(c.1, Some(86), "case {n}: the C did not abort: {c:?}");
        assert_eq!(c, r, "case {n}");
    }
}

// ---------------------------------------------------------------------------
// q_math

/// Floats: ordinary values, any bit pattern, and the special ones.
fn fl() -> impl Strategy<Value = f32> {
    prop_oneof![
        4 => -1000.0f32..1000.0,
        2 => any::<u32>().prop_map(f32::from_bits),
        2 => prop::sample::select(vec![
            0.0f32, -0.0, 1.0, -1.0, 0.5, 2.0, 90.0, 180.0, -180.0, 270.0, 360.0, -360.0, 720.0, 1e-45, -1e-45,
            1e-40, f32::MIN_POSITIVE, f32::MAX, -f32::MAX, f32::INFINITY, f32::NEG_INFINITY, f32::NAN,
            f32::from_bits(0xffc0_0001), 65536.0, 1e9, -1e9, 0.70710677,
        ]),
        1 => (-16i32..16).prop_map(|i| i as f32 * 22.5),
    ]
}

/// Finite, not too big: the angle routines that loop
fn angle() -> impl Strategy<Value = f32> {
    prop_oneof![
        4 => -2000.0f32..2000.0,
        1 => -1e7f32..1e7,
        1 => prop::sample::select(vec![0.0f32, -0.0, 180.0, -180.0, 360.0, 540.0, -540.0, 179.99998, f32::NAN, 1e-45]),
    ]
}

fn v3() -> impl Strategy<Value = Vec3> {
    prop_oneof![
        3 => [fl(), fl(), fl()],
        1 => [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
        1 => prop::sample::select(vec![
            [0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0],
            [-0.0, 0.0, 5.0], [0.0, -3.0, 0.0], [1e-45, 0.0, 0.0], [f32::NAN, 1.0, 0.0],
        ]),
    ]
}

fn axis_bits(a: &[Vec3; 3]) -> Vec<u32> {
    a.iter().flat_map(|v| bits(v)).collect()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, ..ProptestConfig::default() })]

    #[test]
    fn rsqrt_fabs_acos(f in fl()) {
        let _g = lock();
        unsafe {
            same!("Q_rsqrt", ref_Q_rsqrt(f).to_bits(), m::Q_rsqrt(f).to_bits());
            same!("Q_fabs", ref_Q_fabs(f).to_bits(), m::Q_fabs(f).to_bits());
            same!("Q_acos", cref_Q_acos(f).fb(), m::Q_acos(f).fb());
            same!("AngleMod", ref_AngleMod(f).fb(), m::AngleMod(f).fb());
            same!("AngleNormalize360", ref_AngleNormalize360(f).fb(), m::AngleNormalize360(f).fb());
            same!("AngleNormalize180", ref_AngleNormalize180(f).fb(), m::AngleNormalize180(f).fb());
        }
    }

    #[test]
    fn angles(a in angle(), b in angle(), t in fl(), x in fl(), y in fl()) {
        let _g = lock();
        unsafe {
            same!("AngleSubtract", ref_AngleSubtract(a, b).fb(), m::AngleSubtract(a, b).fb());
            same!("AngleDelta", ref_AngleDelta(x, y).fb(), m::AngleDelta(x, y).fb());
            same!("LerpAngle", ref_LerpAngle(x, y, t).fb(), m::LerpAngle(x, y, t).fb());
            let (v1, v2) = ([a, b, a - b], [b, a, 1.0]);
            let (mut oc, mut or) = ([7.0f32; 3], [7.0f32; 3]);
            ref_AnglesSubtract(v1.as_ptr(), v2.as_ptr(), oc.as_mut_ptr());
            m::AnglesSubtract(v1.as_ptr(), v2.as_ptr(), or.as_mut_ptr());
            same!("AnglesSubtract", bits(&oc), bits(&or));
        }
    }

    #[test]
    fn ints(i in any::<i32>(), seed in any::<i32>(), small in -400i32..70000) {
        let _g = lock();
        unsafe {
            same!("ClampChar", ref_ClampChar(i), m::ClampChar(i));
            same!("ClampChar small", ref_ClampChar(small), m::ClampChar(small));
            same!("ClampShort", ref_ClampShort(i), m::ClampShort(i));
            same!("ClampShort small", ref_ClampShort(small - 35000), m::ClampShort(small - 35000));
            // a negative value shifts to -1 and loops for ever in both
            let pos = i & i32::MAX;
            same!("Q_log2", ref_Q_log2(pos), m::Q_log2(pos));
            same!("Q_log2 small", ref_Q_log2(small.max(0)), m::Q_log2(small.max(0)));
            let (mut sc, mut sr) = (seed, seed);
            same!("Q_rand", ref_Q_rand(&mut sc), m::Q_rand(&mut sr));
            same!("Q_random", ref_Q_random(&mut sc).fb(), m::Q_random(&mut sr).fb());
            same!("Q_crandom", ref_Q_crandom(&mut sc).fb(), m::Q_crandom(&mut sr).fb());
            same!("seed", sc, sr);
        }
    }

    #[test]
    fn colors(c in v3(), a in fl(), b in -300i32..300) {
        let _g = lock();
        unsafe {
            same!("ColorBytes3", ref_ColorBytes3(c[0], c[1], c[2]), m::ColorBytes3(c[0], c[1], c[2]));
            same!("ColorBytes4", ref_ColorBytes4(c[0], c[1], c[2], a), m::ColorBytes4(c[0], c[1], c[2], a));
            let (mut oc, mut or) = ([3.0f32; 3], [3.0f32; 3]);
            same!("NormalizeColor", ref_NormalizeColor(c.as_ptr(), oc.as_mut_ptr()).fb(), m::NormalizeColor(c.as_ptr(), or.as_mut_ptr()).fb());
            same!("NormalizeColor out", bits(&oc), bits(&or));
            let mut d = c;
            let mut e = c;
            same!("DirToByte", ref_DirToByte(d.as_mut_ptr()), m::DirToByte(e.as_mut_ptr()));
            same!("DirToByte NULL", ref_DirToByte(null_mut()), m::DirToByte(null_mut()));
            let (mut oc, mut or) = ([3.0f32; 3], [3.0f32; 3]);
            ref_ByteToDir(b, oc.as_mut_ptr());
            m::ByteToDir(b, or.as_mut_ptr());
            same!("ByteToDir", bits(&oc), bits(&or));
        }
    }

    #[test]
    fn vectors(a in v3(), b in v3(), c in v3(), s in fl()) {
        let _g = lock();
        unsafe {
            let (mut x, mut y) = (a, a);
            same!("VectorNormalize", ref_VectorNormalize(x.as_mut_ptr()).fb(), m::VectorNormalize(y.as_mut_ptr()).fb());
            same!("VectorNormalize v", bits(&x), bits(&y));
            let (mut x, mut y) = ([9.0f32; 3], [9.0f32; 3]);
            same!("VectorNormalize2", ref_VectorNormalize2(a.as_ptr(), x.as_mut_ptr()).fb(), m::VectorNormalize2(a.as_ptr(), y.as_mut_ptr()).fb());
            same!("VectorNormalize2 out", bits(&x), bits(&y));
            let (mut x, mut y) = ([9.0f32; 3], [9.0f32; 3]);
            ref__VectorMA(a.as_ptr(), s, b.as_ptr(), x.as_mut_ptr());
            m::_VectorMA(a.as_ptr(), s, b.as_ptr(), y.as_mut_ptr());
            same!("_VectorMA", bits(&x), bits(&y));
            same!("_DotProduct", ref__DotProduct(a.as_ptr(), b.as_ptr()).fb(), m::_DotProduct(a.as_ptr(), b.as_ptr()).fb());
            ref__VectorSubtract(a.as_ptr(), b.as_ptr(), x.as_mut_ptr());
            m::_VectorSubtract(a.as_ptr(), b.as_ptr(), y.as_mut_ptr());
            same!("_VectorSubtract", bits(&x), bits(&y));
            ref__VectorAdd(a.as_ptr(), b.as_ptr(), x.as_mut_ptr());
            m::_VectorAdd(a.as_ptr(), b.as_ptr(), y.as_mut_ptr());
            same!("_VectorAdd", bits(&x), bits(&y));
            ref__VectorScale(a.as_ptr(), s, x.as_mut_ptr());
            m::_VectorScale(a.as_ptr(), s, y.as_mut_ptr());
            same!("_VectorScale", bits(&x), bits(&y));
            ref__VectorCopy(b.as_ptr(), x.as_mut_ptr());
            m::_VectorCopy(b.as_ptr(), y.as_mut_ptr());
            same!("_VectorCopy", bits(&x), bits(&y));
            let a4 = [a[0], a[1], a[2], s];
            let (mut x4, mut y4) = ([9.0f32; 4], [9.0f32; 4]);
            ref_Vector4Scale(a4.as_ptr(), b[0], x4.as_mut_ptr());
            m::Vector4Scale(a4.as_ptr(), b[0], y4.as_mut_ptr());
            same!("Vector4Scale", bits(&x4), bits(&y4));

            let (mut x4, mut y4) = ([9.0f32; 4], [9.0f32; 4]);
            same!("PlaneFromPoints", ref_PlaneFromPoints(x4.as_mut_ptr(), a.as_ptr(), b.as_ptr(), c.as_ptr()),
                m::PlaneFromPoints(y4.as_mut_ptr(), a.as_ptr(), b.as_ptr(), c.as_ptr()));
            same!("PlaneFromPoints plane", bits(&x4), bits(&y4));

            ref_ProjectPointOnPlane(x.as_mut_ptr(), a.as_ptr(), b.as_ptr());
            m::ProjectPointOnPlane(y.as_mut_ptr(), a.as_ptr(), b.as_ptr());
            same!("ProjectPointOnPlane", bits(&x), bits(&y));
            ref_PerpendicularVector(x.as_mut_ptr(), a.as_ptr());
            m::PerpendicularVector(y.as_mut_ptr(), a.as_ptr());
            same!("PerpendicularVector", bits(&x), bits(&y));
            let (mut x2, mut y2) = ([9.0f32; 3], [9.0f32; 3]);
            ref_MakeNormalVectors(a.as_ptr(), x.as_mut_ptr(), x2.as_mut_ptr());
            m::MakeNormalVectors(a.as_ptr(), y.as_mut_ptr(), y2.as_mut_ptr());
            same!("MakeNormalVectors", (bits(&x), bits(&x2)), (bits(&y), bits(&y2)));

            same!("RadiusFromBounds", ref_RadiusFromBounds(a.as_ptr(), b.as_ptr()).fb(), m::RadiusFromBounds(a.as_ptr(), b.as_ptr()).fb());
            let (mut mc, mut xc, mut mr, mut xr) = ([1.0f32; 3], [2.0f32; 3], [1.0f32; 3], [2.0f32; 3]);
            ref_ClearBounds(mc.as_mut_ptr(), xc.as_mut_ptr());
            m::ClearBounds(mr.as_mut_ptr(), xr.as_mut_ptr());
            for pt in [&a, &b, &c] {
                ref_AddPointToBounds(pt.as_ptr(), mc.as_mut_ptr(), xc.as_mut_ptr());
                m::AddPointToBounds(pt.as_ptr(), mr.as_mut_ptr(), xr.as_mut_ptr());
                same!("AddPointToBounds", (bits(&mc), bits(&xc)), (bits(&mr), bits(&xr)));
            }
        }
    }

    #[test]
    fn rotations(ang in v3(), dir in v3(), pt in v3(), deg in fl(), mats in [v3(), v3(), v3(), v3(), v3(), v3()], nulls in 0u8..8) {
        let _g = lock();
        unsafe {
            // AngleVectors, any of the outputs NULL
            let mut oc = [[5.0f32; 3]; 3];
            let mut or = oc;
            let ptr = |o: &mut [Vec3; 3], i: usize| if nulls & (1 << i) != 0 { null_mut() } else { o[i].as_mut_ptr() };
            ref_AngleVectors(ang.as_ptr(), ptr(&mut oc, 0), ptr(&mut oc, 1), ptr(&mut oc, 2));
            m::AngleVectors(ang.as_ptr(), ptr(&mut or, 0), ptr(&mut or, 1), ptr(&mut or, 2));
            same!("AngleVectors", axis_bits(&oc), axis_bits(&or));

            let mut oc = [[5.0f32; 3]; 3];
            let mut or = oc;
            ref_AnglesToAxis(ang.as_ptr(), oc.as_mut_ptr() as *mut f32);
            m::AnglesToAxis(ang.as_ptr(), or.as_mut_ptr());
            same!("AnglesToAxis", axis_bits(&oc), axis_bits(&or));

            let (mut x, mut y) = ([4.0f32; 3], [4.0f32; 3]);
            ref_vectoangles(dir.as_ptr(), x.as_mut_ptr());
            m::vectoangles(dir.as_ptr(), y.as_mut_ptr());
            same!("vectoangles", bits(&x), bits(&y));

            ref_RotatePointAroundVector(x.as_mut_ptr(), dir.as_ptr(), pt.as_ptr(), deg);
            m::RotatePointAroundVector(y.as_mut_ptr(), dir.as_ptr(), pt.as_ptr(), deg);
            same!("RotatePointAroundVector", bits(&x), bits(&y));

            let (a, b) = ([mats[0], mats[1], mats[2]], [mats[3], mats[4], mats[5]]);
            let mut oc = [[5.0f32; 3]; 3];
            let mut or = oc;
            ref_MatrixMultiply(a.as_ptr() as *const f32, b.as_ptr() as *const f32, oc.as_mut_ptr() as *mut f32);
            m::MatrixMultiply(a.as_ptr(), b.as_ptr(), or.as_mut_ptr());
            same!("MatrixMultiply", axis_bits(&oc), axis_bits(&or));

            ref_VectorRotate(pt.as_ptr(), a.as_ptr() as *const f32, x.as_mut_ptr());
            m::VectorRotate(pt.as_ptr(), a.as_ptr(), y.as_mut_ptr());
            same!("VectorRotate", bits(&x), bits(&y));

            let (mut ac, mut ar) = (a, a);
            ref_RotateAroundDirection(ac.as_mut_ptr() as *mut f32, deg);
            m::RotateAroundDirection(ar.as_mut_ptr(), deg);
            same!("RotateAroundDirection", axis_bits(&ac), axis_bits(&ar));

            let (mut ac, mut ar) = ([[5.0f32; 3]; 3], [[5.0f32; 3]; 3]);
            ref_AxisCopy(a.as_ptr() as *const f32, ac.as_mut_ptr() as *mut f32);
            m::AxisCopy(a.as_ptr(), ar.as_mut_ptr());
            same!("AxisCopy", axis_bits(&ac), axis_bits(&ar));
            ref_AxisClear(ac.as_mut_ptr() as *mut f32);
            m::AxisClear(ar.as_mut_ptr());
            same!("AxisClear", axis_bits(&ac), axis_bits(&ar));
        }
    }
}

/// A box and a plane: the plane through a point near the box, so boxes
/// straddle it, lie on either side or touch it; any type and signbits.
fn box_plane() -> impl Strategy<Value = (Vec3, Vec3, CPlane)> {
    (
        v3(),
        [0.0f32..50.0, 0.0f32..50.0, 0.0f32..50.0],
        prop_oneof![3 => [-50.0f32..50.0, -50.0f32..50.0, -50.0f32..50.0], 1 => v3()],
        v3(),
        prop_oneof![4 => 0u8..8, 1 => any::<u8>()],
        prop_oneof![3 => 0u8..3, 3 => Just(3u8), 1 => any::<u8>().prop_filter("axial", |t| *t >= 3)],
        prop_oneof![3 => Just(None), 1 => fl().prop_map(Some)],
        any::<bool>(),
    )
        .prop_map(|(centre, half, at, normal, signbits, type_, dist, own_signbits)| {
            let mins = [centre[0] - half[0], centre[1] - half[1], centre[2] - half[2]];
            let maxs = [centre[0] + half[0], centre[1] + half[1], centre[2] + half[2]];
            let through = [centre[0] + at[0], centre[1] + at[1], centre[2] + at[2]];
            let d = dist.unwrap_or(normal[0] * through[0] + normal[1] * through[1] + normal[2] * through[2]);
            let mut p = CPlane { normal, dist: d, type_, signbits, pad: [0; 2] };
            if own_signbits {
                // as the engine sets them
                unsafe { m::SetPlaneSignbits(&mut p) };
            }
            (mins, maxs, p)
        })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 3000, ..ProptestConfig::default() })]

    #[test]
    fn box_on_plane_side((mins, maxs, plane) in box_plane()) {
        let _g = lock();
        unsafe {
            same!("BoxOnPlaneSide",
                ref_BoxOnPlaneSide(mins.as_ptr(), maxs.as_ptr(), &plane as *const CPlane as *const c_void),
                m::BoxOnPlaneSide(mins.as_ptr(), maxs.as_ptr(), &plane));
            let (mut pc, mut pr) = (plane, plane);
            ref_SetPlaneSignbits(&mut pc as *mut CPlane as *mut c_void);
            m::SetPlaneSignbits(&mut pr);
            same!("SetPlaneSignbits", std::mem::transmute::<CPlane, [u8; 20]>(pc), std::mem::transmute::<CPlane, [u8; 20]>(pr));
        }
    }
}

/// Every signbits and plane type on boxes that straddle, touch and clear
/// the plane, exhaustively over a small grid.
/// ClampChar and ClampShort on and around their bounds
#[test]
fn clamp_bounds() {
    let _g = lock();
    for i in (-300..=300).chain(-32800..=-32700).chain(32700..=32800).chain([i32::MIN, i32::MAX]) {
        unsafe {
            assert_eq!(ref_ClampChar(i), m::ClampChar(i), "ClampChar({i})");
            assert_eq!(ref_ClampShort(i), m::ClampShort(i), "ClampShort({i})");
        }
    }
}

#[test]
fn box_on_plane_side_grid() {
    let _g = lock();
    let mut n = 0;
    for signbits in 0u8..9 {
        for type_ in 0u8..5 {
            for normal in [[1.0f32, 0.0, 0.0], [0.0, -1.0, 0.0], [0.6, -0.8, 0.0], [-0.5, 0.5, -0.70710677], [0.0, 0.0, 0.0]] {
                for dist in [-2.0f32, -1.0, 0.0, 0.5, 1.0, 3.0] {
                    for (mins, maxs) in [([-1.0f32; 3], [1.0f32; 3]), ([0.0; 3], [2.0; 3]), ([-3.0, 0.5, -1.0], [-1.0, 1.0, 0.0]), ([1.0; 3], [1.0; 3])] {
                        let plane = CPlane { normal, dist, type_, signbits, pad: [0; 2] };
                        unsafe {
                            assert_eq!(
                                ref_BoxOnPlaneSide(mins.as_ptr(), maxs.as_ptr(), &plane as *const CPlane as *const c_void),
                                m::BoxOnPlaneSide(mins.as_ptr(), maxs.as_ptr(), &plane),
                                "{plane:?} {mins:?} {maxs:?}"
                            );
                        }
                        n += 1;
                    }
                }
            }
        }
    }
    assert_eq!(n, 9 * 5 * 5 * 6 * 4);
}

/// Q_rsqrt over every exponent, with denormals, zeros, negatives,
/// infinities and NaNs.
#[test]
fn rsqrt_sweep() {
    let _g = lock();
    let mut x: u32 = 0x1234_5679;
    for e in 0u32..256 {
        for sign in [0u32, 1] {
            for k in 0..64 {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                let mant = match k {
                    0 => 0,
                    1 => 1,
                    2 => 0x7f_ffff,
                    3 => 0x40_0000,
                    _ => x & 0x7f_ffff,
                };
                let f = f32::from_bits(sign << 31 | e << 23 | mant);
                unsafe { assert_eq!(ref_Q_rsqrt(f).to_bits(), m::Q_rsqrt(f).to_bits(), "Q_rsqrt({f:e}) bits {:#x}", f.to_bits()) };
            }
        }
    }
}

/// The tables: vec3_origin, axisDefault, bytedirs, g_color_table.
#[test]
fn tables() {
    let _g = lock();
    unsafe {
        assert_eq!(bits(&ref_vec3_origin), bits(&m::vec3_origin));
        assert_eq!(axis_bits(&ref_axisDefault), axis_bits(&m::axisDefault));
        for i in 0..162 {
            assert_eq!(bits(&ref_bytedirs[i]), bits(&m::bytedirs[i]), "bytedirs[{i}]");
            // every direction back to its own byte
            let mut d = ref_bytedirs[i];
            let mut e = d;
            assert_eq!(ref_DirToByte(d.as_mut_ptr()), m::DirToByte(e.as_mut_ptr()));
        }
        for i in 0..8 {
            assert_eq!(bits(&ref_g_color_table[i]), bits(&m::g_color_table[i]), "g_color_table[{i}]");
        }
    }
}
