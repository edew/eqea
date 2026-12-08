//! msg.rs against the original msg.c (crate q3ref): the same calls on the
//! same input must write the same bytes and read back the same values.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::mem::{size_of, zeroed};

use proptest::prelude::*;
use q3ref::*;
use qcommon::msg::*;
use qcommon::sys::{entityState_t, msg_t, playerState_t, usercmd_t};

/// msg.c keeps counters and its Huffman tables in statics.
static C_STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Reads past the end of a message look at bytes beyond it; keep those in
/// the allocation (a big string reads up to 8192 characters).
const SLACK: usize = 40_000;

/// The same message twice, one driven by the C and one by the Rust.
struct Pair {
    c: Box<msg_t>,
    r: Box<msg_t>,
    _cbuf: Vec<u8>,
    _rbuf: Vec<u8>,
}

impl Pair {
    fn new(maxsize: usize, oob: bool, fill: &[u8]) -> Pair {
        let mut cbuf = vec![0u8; maxsize + SLACK];
        cbuf[..fill.len()].copy_from_slice(fill);
        let mut rbuf = cbuf.clone();
        unsafe {
            let mut c: Box<msg_t> = Box::new(zeroed());
            let mut r: Box<msg_t> = Box::new(zeroed());
            if oob {
                ref_MSG_InitOOB(&mut *c as *mut msg_t as *mut c_void, cbuf.as_mut_ptr(), maxsize as c_int);
                MSG_InitOOB(&mut *r, rbuf.as_mut_ptr(), maxsize as c_int);
            } else {
                ref_MSG_Init(&mut *c as *mut msg_t as *mut c_void, cbuf.as_mut_ptr(), maxsize as c_int);
                MSG_Init(&mut *r, rbuf.as_mut_ptr(), maxsize as c_int);
            }
            Pair { c, r, _cbuf: cbuf, _rbuf: rbuf }
        }
    }

    fn c(&mut self) -> *mut c_void {
        &mut *self.c as *mut msg_t as *mut c_void
    }

    fn r(&mut self) -> *mut msg_t {
        &mut *self.r
    }

    /// Both have written the same thing.
    fn same_written(&self) -> Result<(), TestCaseError> {
        let (c, r) = (&*self.c, &*self.r);
        prop_assert_eq!(c.cursize, r.cursize, "cursize");
        prop_assert_eq!(c.bit, r.bit, "bit");
        prop_assert_eq!(c.overflowed, r.overflowed, "overflowed");
        let n = c.cursize.max(0) as usize;
        let (cd, rd) = unsafe { (std::slice::from_raw_parts(c.data, n), std::slice::from_raw_parts(r.data, n)) };
        prop_assert_eq!(cd, rd, "message bytes");
        Ok(())
    }

    fn same_position(&self) -> Result<(), TestCaseError> {
        prop_assert_eq!(self.c.readcount, self.r.readcount, "readcount");
        prop_assert_eq!(self.c.bit, self.r.bit, "bit");
        Ok(())
    }

    fn begin_reading(&mut self, oob: bool) {
        unsafe {
            if oob {
                ref_MSG_BeginReadingOOB(self.c());
                MSG_BeginReadingOOB(self.r());
            } else {
                ref_MSG_BeginReading(self.c());
                MSG_BeginReading(self.r());
            }
        }
    }
}

#[derive(Debug, Clone)]
enum Op {
    Bits(i32, i32),
    Char(i32),
    Byte(i32),
    Short(i32),
    Long(i32),
    Float(u32),
    Str(Vec<u8>),
    BigStr(Vec<u8>),
    Angle(f32),
    Angle16(f32),
    Data(Vec<u8>),
    Delta(i32, i32, i32),
    DeltaFloat(u32, u32),
    DeltaKey(i32, i32, i32, i32),
    DeltaKeyFloat(i32, u32, u32),
}

fn any_f32() -> impl Strategy<Value = u32> {
    prop_oneof![
        any::<u32>(),
        (-5000i32..5000).prop_map(|i| (i as f32).to_bits()),
        (-5000i32..5000).prop_map(|i| (i as f32 / 7.0).to_bits()),
        Just(f32::NAN.to_bits()),
        Just((-0.0f32).to_bits()),
    ]
}

fn small_bits() -> impl Strategy<Value = i32> {
    prop_oneof![1i32..=32, -31i32..=-1]
}

fn string() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        4 => proptest::collection::vec(1u8..=255, 0..60),
        1 => proptest::collection::vec(1u8..=255, 900..1100),
    ]
}

fn bitstream_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (any::<i32>(), small_bits()).prop_map(|(v, b)| Op::Bits(v, b)),
        any::<i32>().prop_map(Op::Char),
        any::<i32>().prop_map(Op::Byte),
        any::<i32>().prop_map(Op::Short),
        any::<i32>().prop_map(Op::Long),
        any_f32().prop_map(Op::Float),
        string().prop_map(Op::Str),
        string().prop_map(Op::BigStr),
        any_f32().prop_map(|f| Op::Angle(f32::from_bits(f))),
        any_f32().prop_map(|f| Op::Angle16(f32::from_bits(f))),
        proptest::collection::vec(any::<u8>(), 0..40).prop_map(Op::Data),
        (any::<i32>(), any::<i32>(), 1i32..=32).prop_map(|(o, n, b)| Op::Delta(o, n, b)),
        (any_f32(), any_f32()).prop_map(|(o, n)| Op::DeltaFloat(o, n)),
        // kbitmask has 32 entries: C reads past it for 32 bits
        (any::<i32>(), any::<i32>(), any::<i32>(), 1i32..=31).prop_map(|(k, o, n, b)| Op::DeltaKey(k, o, n, b)),
        (any::<i32>(), any_f32(), any_f32()).prop_map(|(k, o, n)| Op::DeltaKeyFloat(k, o, n)),
    ]
}

/// Out-of-band messages only take whole bytes, shorts and longs.
fn oob_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (any::<i32>(), prop_oneof![Just(8), Just(16), Just(32)]).prop_map(|(v, b)| Op::Bits(v, b)),
        any::<i32>().prop_map(Op::Char),
        any::<i32>().prop_map(Op::Byte),
        any::<i32>().prop_map(Op::Short),
        any::<i32>().prop_map(Op::Long),
        any_f32().prop_map(Op::Float),
        string().prop_map(Op::Str),
        string().prop_map(Op::BigStr),
        any_f32().prop_map(|f| Op::Angle(f32::from_bits(f))),
        any_f32().prop_map(|f| Op::Angle16(f32::from_bits(f))),
        proptest::collection::vec(any::<u8>(), 0..40).prop_map(Op::Data),
    ]
}

unsafe fn write(p: &mut Pair, op: &Op) {
    let (c, r) = (p.c(), p.r());
    match op {
        Op::Bits(v, b) => {
            ref_MSG_WriteBits(c, *v, *b);
            MSG_WriteBits(r, *v, *b);
        }
        Op::Char(v) => {
            ref_MSG_WriteChar(c, *v);
            MSG_WriteChar(r, *v);
        }
        Op::Byte(v) => {
            ref_MSG_WriteByte(c, *v);
            MSG_WriteByte(r, *v);
        }
        Op::Short(v) => {
            ref_MSG_WriteShort(c, *v);
            MSG_WriteShort(r, *v);
        }
        Op::Long(v) => {
            ref_MSG_WriteLong(c, *v);
            MSG_WriteLong(r, *v);
        }
        Op::Float(f) => {
            ref_MSG_WriteFloat(c, f32::from_bits(*f));
            MSG_WriteFloat(r, f32::from_bits(*f));
        }
        Op::Str(s) => {
            let s = CString::new(s.clone()).unwrap();
            ref_MSG_WriteString(c, s.as_ptr());
            MSG_WriteString(r, s.as_ptr());
        }
        Op::BigStr(s) => {
            let s = CString::new(s.clone()).unwrap();
            ref_MSG_WriteBigString(c, s.as_ptr());
            MSG_WriteBigString(r, s.as_ptr());
        }
        Op::Angle(f) => {
            ref_MSG_WriteAngle(c, *f);
            MSG_WriteAngle(r, *f);
        }
        Op::Angle16(f) => {
            ref_MSG_WriteAngle16(c, *f);
            MSG_WriteAngle16(r, *f);
        }
        Op::Data(d) => {
            ref_MSG_WriteData(c, d.as_ptr() as *const c_void, d.len() as c_int);
            MSG_WriteData(r, d.as_ptr() as *const c_void, d.len() as c_int);
        }
        Op::Delta(o, n, b) => {
            ref_MSG_WriteDelta(c, *o, *n, *b);
            MSG_WriteDelta(r, *o, *n, *b);
        }
        Op::DeltaFloat(o, n) => {
            ref_MSG_WriteDeltaFloat(c, f32::from_bits(*o), f32::from_bits(*n));
            MSG_WriteDeltaFloat(r, f32::from_bits(*o), f32::from_bits(*n));
        }
        Op::DeltaKey(k, o, n, b) => {
            ref_MSG_WriteDeltaKey(c, *k, *o, *n, *b);
            MSG_WriteDeltaKey(r, *k, *o, *n, *b);
        }
        Op::DeltaKeyFloat(k, o, n) => {
            ref_MSG_WriteDeltaKeyFloat(c, *k, f32::from_bits(*o), f32::from_bits(*n));
            MSG_WriteDeltaKeyFloat(r, *k, f32::from_bits(*o), f32::from_bits(*n));
        }
    }
}

unsafe fn cstr(p: *const c_char) -> Vec<u8> {
    CStr::from_ptr(p).to_bytes().to_vec()
}

/// Read what `op` wrote, from both; the values must agree.
unsafe fn read(p: &mut Pair, op: &Op) -> Result<(), TestCaseError> {
    let (c, r) = (p.c(), p.r());
    match op {
        Op::Bits(_, b) => prop_assert_eq!(ref_MSG_ReadBits(c, *b), MSG_ReadBits(r, *b)),
        Op::Char(_) => prop_assert_eq!(ref_MSG_ReadChar(c), MSG_ReadChar(r)),
        Op::Byte(_) => prop_assert_eq!(ref_MSG_ReadByte(c), MSG_ReadByte(r)),
        Op::Short(_) => prop_assert_eq!(ref_MSG_ReadShort(c), MSG_ReadShort(r)),
        Op::Long(_) => prop_assert_eq!(ref_MSG_ReadLong(c), MSG_ReadLong(r)),
        Op::Float(_) => prop_assert_eq!(ref_MSG_ReadFloat(c).to_bits(), MSG_ReadFloat(r).to_bits()),
        Op::Str(_) => prop_assert_eq!(cstr(ref_MSG_ReadString(c)), cstr(MSG_ReadString(r))),
        Op::BigStr(_) => prop_assert_eq!(cstr(ref_MSG_ReadBigString(c)), cstr(MSG_ReadBigString(r))),
        // there is no MSG_ReadAngle; an angle is a char
        Op::Angle(_) => prop_assert_eq!(ref_MSG_ReadChar(c), MSG_ReadChar(r)),
        Op::Angle16(_) => prop_assert_eq!(ref_MSG_ReadAngle16(c).to_bits(), MSG_ReadAngle16(r).to_bits()),
        Op::Data(d) => {
            let mut a = vec![0u8; d.len()];
            let mut b = vec![0u8; d.len()];
            ref_MSG_ReadData(c, a.as_mut_ptr() as *mut c_void, d.len() as c_int);
            MSG_ReadData(r, b.as_mut_ptr() as *mut c_void, d.len() as c_int);
            prop_assert_eq!(a, b);
        }
        Op::Delta(o, _, b) => prop_assert_eq!(ref_MSG_ReadDelta(c, *o, *b), MSG_ReadDelta(r, *o, *b)),
        Op::DeltaFloat(o, _) => {
            let o = f32::from_bits(*o);
            prop_assert_eq!(ref_MSG_ReadDeltaFloat(c, o).to_bits(), MSG_ReadDeltaFloat(r, o).to_bits())
        }
        Op::DeltaKey(k, o, _, b) => prop_assert_eq!(ref_MSG_ReadDeltaKey(c, *k, *o, *b), MSG_ReadDeltaKey(r, *k, *o, *b)),
        Op::DeltaKeyFloat(k, o, _) => {
            let o = f32::from_bits(*o);
            prop_assert_eq!(ref_MSG_ReadDeltaKeyFloat(c, *k, o).to_bits(), MSG_ReadDeltaKeyFloat(r, *k, o).to_bits())
        }
    }
    Ok(())
}

fn ops_roundtrip(ops: &[Op], maxsize: usize, oob: bool) -> Result<(), TestCaseError> {
    let _c = C_STATE.lock().unwrap_or_else(|e| e.into_inner());
    let mut p = Pair::new(maxsize, oob, &[]);
    for op in ops {
        unsafe { write(&mut p, op) };
        p.same_written()?;
    }
    p.begin_reading(oob);
    for op in ops {
        unsafe { read(&mut p, op)? };
        p.same_position()?;
    }
    Ok(())
}

/// A struct of 4-byte fields as words, so a strategy can build it: each
/// word of `to` is the one in `from`, a small int, a small float or noise.
fn words_like(from: Vec<u32>) -> impl Strategy<Value = (Vec<u32>, Vec<u32>)> {
    let n = from.len();
    proptest::collection::vec((0u8..5, any::<u32>()), n).prop_map(move |sel| {
        let to = sel
            .iter()
            .zip(&from)
            .map(|(&(s, v), &f)| match s {
                0 | 1 => f,
                2 => ((v % 512) as i32 - 256) as u32,
                3 => (((v % 8000) as i32 - 4000) as f32).to_bits(),
                _ => v,
            })
            .collect();
        (from.clone(), to)
    })
}

fn struct_words(n: usize) -> impl Strategy<Value = (Vec<u32>, Vec<u32>)> {
    proptest::collection::vec(
        prop_oneof![any::<u32>(), (0u32..64), ((-4000i32..4000).prop_map(|i| (i as f32).to_bits()))],
        n,
    )
    .prop_flat_map(words_like)
}

unsafe fn from_words<T>(w: &[u32]) -> T {
    assert_eq!(w.len() * 4, size_of::<T>());
    std::ptr::read_unaligned(w.as_ptr() as *const T)
}

unsafe fn bytes_of<T>(t: &T) -> &[u8] {
    std::slice::from_raw_parts(t as *const T as *const u8, size_of::<T>())
}

fn vp<T>(t: &mut T) -> *mut c_void {
    t as *mut T as *mut c_void
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn bitstream_values(ops in proptest::collection::vec(bitstream_op(), 1..40), maxsize in prop_oneof![16usize..200, Just(16384)]) {
        ops_roundtrip(&ops, maxsize, false)?;
    }

    #[test]
    fn oob_values(ops in proptest::collection::vec(oob_op(), 1..40), maxsize in prop_oneof![16usize..200, Just(16384)]) {
        ops_roundtrip(&ops, maxsize, true)?;
    }

    /// Reading noise, as a client does from a hostile server.
    #[test]
    fn read_noise(data in proptest::collection::vec(any::<u8>(), 0..300),
                  ops in proptest::collection::vec(prop_oneof![bitstream_op(), oob_op()], 1..30),
                  oob in any::<bool>()) {
        let _c = C_STATE.lock().unwrap_or_else(|e| e.into_inner());
        let mut p = Pair::new(data.len().max(1), oob, &data);
        p.c.cursize = data.len() as c_int;
        p.r.cursize = data.len() as c_int;
        p.begin_reading(oob);
        for op in &ops {
            // out of band, only whole bytes are legal
            if oob && matches!(op, Op::Bits(_, b) if ![8, 16, 32].contains(b)) {
                continue;
            }
            if oob && matches!(op, Op::Delta(..) | Op::DeltaFloat(..) | Op::DeltaKey(..) | Op::DeltaKeyFloat(..)) {
                continue;
            }
            unsafe { read(&mut p, op)? };
            p.same_position()?;
        }
    }

    #[test]
    fn usercmd_delta(from in proptest::collection::vec(any::<u8>(), 24), to in proptest::collection::vec(any::<u8>(), 24),
                     same in proptest::collection::vec(any::<bool>(), 24), key in any::<i32>(), keyed in any::<bool>()) {
        prop_assert_eq!(size_of::<usercmd_t>(), 24);
        let _c = C_STATE.lock().unwrap_or_else(|e| e.into_inner());
        let to: Vec<u8> = to.iter().zip(&from).zip(&same).map(|((&t, &f), &s)| if s { f } else { t }).collect();
        unsafe {
            let mut from: usercmd_t = std::ptr::read_unaligned(from.as_ptr() as *const usercmd_t);
            let mut to: usercmd_t = std::ptr::read_unaligned(to.as_ptr() as *const usercmd_t);
            let mut p = Pair::new(256, false, &[]);
            if keyed {
                ref_MSG_WriteDeltaUsercmdKey(p.c(), key, vp(&mut from), vp(&mut to));
                MSG_WriteDeltaUsercmdKey(p.r(), key, &mut from, &mut to);
            } else {
                ref_MSG_WriteDeltaUsercmd(p.c(), vp(&mut from), vp(&mut to));
                MSG_WriteDeltaUsercmd(p.r(), &mut from, &mut to);
            }
            p.same_written()?;
            p.begin_reading(false);
            let mut ct: usercmd_t = zeroed();
            let mut rt: usercmd_t = zeroed();
            if keyed {
                ref_MSG_ReadDeltaUsercmdKey(p.c(), key, vp(&mut from), vp(&mut ct));
                MSG_ReadDeltaUsercmdKey(p.r(), key, &mut from, &mut rt);
            } else {
                ref_MSG_ReadDeltaUsercmd(p.c(), vp(&mut from), vp(&mut ct));
                MSG_ReadDeltaUsercmd(p.r(), &mut from, &mut rt);
            }
            p.same_position()?;
            prop_assert_eq!(bytes_of(&ct), bytes_of(&rt));
        }
    }

    #[test]
    fn entity_delta((from, to) in struct_words(size_of::<entityState_t>() / 4),
                    number in 0i32..1024, force in any::<bool>(), remove in any::<bool>(), no_from in 0u8..8) {
        let _c = C_STATE.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let mut from: entityState_t = from_words(&from);
            let mut to: entityState_t = from_words(&to);
            from.number = number;
            to.number = number;
            let mut p = Pair::new(1024, false, &[]);
            // a NULL from is only legal with a NULL to: the C dereferences it
            let tp: *mut entityState_t = if remove { std::ptr::null_mut() } else { &mut to };
            let fp: *mut entityState_t = if no_from == 0 && remove { std::ptr::null_mut() } else { &mut from };
            ref_MSG_WriteDeltaEntity(p.c(), fp as *mut c_void, tp as *mut c_void, force as c_int);
            MSG_WriteDeltaEntity(p.r(), fp, tp, force as c_int);
            p.same_written()?;
            if fp.is_null() || p.c.cursize == 0 {
                return Ok(());
            }
            // MSG_ReadDeltaEntity's caller has already read the number
            p.begin_reading(false);
            prop_assert_eq!(ref_MSG_ReadBits(p.c(), 10), MSG_ReadBits(p.r(), 10));
            let mut ct: entityState_t = zeroed();
            let mut rt: entityState_t = zeroed();
            ref_MSG_ReadDeltaEntity(p.c(), vp(&mut from), vp(&mut ct), number);
            MSG_ReadDeltaEntity(p.r(), &mut from, &mut rt, number);
            p.same_position()?;
            prop_assert_eq!(bytes_of(&ct), bytes_of(&rt));
        }
    }

    #[test]
    fn player_delta((from, to) in struct_words(size_of::<playerState_t>() / 4), no_from in 0u8..8) {
        let _c = C_STATE.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let mut from: playerState_t = from_words(&from);
            let mut to: playerState_t = from_words(&to);
            let mut p = Pair::new(4096, false, &[]);
            let fp: *mut playerState_t = if no_from == 0 { std::ptr::null_mut() } else { &mut from };
            ref_MSG_WriteDeltaPlayerstate(p.c(), fp as *mut c_void, vp(&mut to));
            MSG_WriteDeltaPlayerstate(p.r(), fp, &mut to);
            p.same_written()?;
            p.begin_reading(false);
            let mut ct: playerState_t = zeroed();
            let mut rt: playerState_t = zeroed();
            ref_MSG_ReadDeltaPlayerstate(p.c(), fp as *mut c_void, vp(&mut ct));
            MSG_ReadDeltaPlayerstate(p.r(), fp, &mut rt);
            p.same_position()?;
            prop_assert_eq!(bytes_of(&ct), bytes_of(&rt));
        }
    }
}

#[test]
fn struct_sizes() {
    // the C reference and bindgen agree on the layout the tests rely on
    assert_eq!(size_of::<msg_t>(), 40);
    assert_eq!(size_of::<entityState_t>() % 4, 0);
    assert_eq!(size_of::<playerState_t>() % 4, 0);
}
