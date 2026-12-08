//! msg.c: reading and writing network messages. In-band messages are a
//! bitstream whose bytes go through the adaptive Huffman coder seeded with
//! a fixed frequency table; out-of-band messages are plain little-endian
//! bytes. On top of that: strings, and delta compression of usercmd_t,
//! entityState_t and playerState_t against a previous state.
//!
//! Every quirk of the C is kept, because the other end of a connection may
//! be id's 1.32c: a signed read whose size is not a whole number of bytes
//! sign-extends from the wrong bit, a 32-bit out-of-band write advances
//! `bit` by 8, MSG_ReadDeltaKey's mask has one bit too many, and so on.
//!
//! Com_Error longjmps out of these functions, so nothing that needs
//! dropping is alive when it is called.

#![allow(clippy::missing_safety_doc)] // every function takes the C caller's pointers as msg.c does

use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};

use crate::huffman::{Huff_addRef, Huff_getBit, Huff_Init, Huff_offsetReceive, Huff_offsetTransmit, Huff_putBit, Huffman};
use crate::sys::{cvar_t, entityState_t, msg_t, playerState_t, usercmd_t};

const ERR_FATAL: c_int = 0;
const ERR_DROP: c_int = 1;
const QTRUE: u32 = 1;
const QFALSE: u32 = 0;

const GENTITYNUM_BITS: c_int = 10;
const MAX_GENTITIES: c_int = 1 << GENTITYNUM_BITS;
const MAX_STRING_CHARS: usize = 1024;
const BIG_INFO_STRING: usize = 8192;

extern "C" {
    fn Com_Printf(fmt: *const c_char, ...);
    fn Com_Error(level: c_int, fmt: *const c_char, ...) -> !;
    static mut cl_shownet: *mut cvar_t;
}

// Globals the C exports. oldsize is read by cl_net_chan.c.
#[no_mangle]
pub static mut oldsize: c_int = 0;
static mut OVERFLOWS: c_int = 0;
static mut PCOUNT: [c_int; 256] = [0; 256];

unsafe fn shownet() -> c_int {
    let c = cl_shownet;
    if c.is_null() {
        0
    } else {
        (*c).integer
    }
}

/// (int)f as x86 does it: NaN and out-of-range values give INT_MIN.
fn c_ftoi(f: f32) -> c_int {
    if f.is_nan() || f >= 2_147_483_648.0 || f < -2_147_483_648.0 {
        c_int::MIN
    } else {
        f as c_int
    }
}

// ---- the Huffman tables ---------------------------------------------------

static MSG_HUFF: AtomicPtr<Huffman> = AtomicPtr::new(null_mut());

/// The trees, seeded from msg_hData the first time they are needed.
unsafe fn huff() -> *mut Huffman {
    let h = MSG_HUFF.load(Ordering::Acquire);
    if !h.is_null() {
        return h;
    }
    let h: *mut Huffman = Box::into_raw(Box::new(std::mem::zeroed()));
    Huff_Init(h);
    for (i, &n) in MSG_HDATA.iter().enumerate() {
        for _ in 0..n {
            Huff_addRef(&mut (*h).compressor, i as u8);
            Huff_addRef(&mut (*h).decompressor, i as u8);
        }
    }
    MSG_HUFF.store(h, Ordering::Release);
    h
}

// ---- message buffers -------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn MSG_Init(buf: *mut msg_t, data: *mut u8, length: c_int) {
    huff();
    std::ptr::write_bytes(buf, 0, 1);
    (*buf).data = data;
    (*buf).maxsize = length;
}

#[no_mangle]
pub unsafe extern "C" fn MSG_InitOOB(buf: *mut msg_t, data: *mut u8, length: c_int) {
    MSG_Init(buf, data, length);
    (*buf).oob = QTRUE;
}

#[no_mangle]
pub unsafe extern "C" fn MSG_Clear(buf: *mut msg_t) {
    (*buf).cursize = 0;
    (*buf).overflowed = QFALSE;
    (*buf).bit = 0;
}

#[no_mangle]
pub unsafe extern "C" fn MSG_Bitstream(buf: *mut msg_t) {
    (*buf).oob = QFALSE;
}

#[no_mangle]
pub unsafe extern "C" fn MSG_BeginReading(msg: *mut msg_t) {
    (*msg).readcount = 0;
    (*msg).bit = 0;
    (*msg).oob = QFALSE;
}

#[no_mangle]
pub unsafe extern "C" fn MSG_BeginReadingOOB(msg: *mut msg_t) {
    (*msg).readcount = 0;
    (*msg).bit = 0;
    (*msg).oob = QTRUE;
}

#[no_mangle]
pub unsafe extern "C" fn MSG_Copy(buf: *mut msg_t, data: *mut u8, length: c_int, src: *mut msg_t) {
    if length < (*src).cursize {
        Com_Error(ERR_DROP, c"MSG_Copy: can't copy into a smaller msg_t buffer".as_ptr());
    }
    std::ptr::copy_nonoverlapping(src, buf, 1);
    (*buf).data = data;
    std::ptr::copy_nonoverlapping((*src).data, data, (*src).cursize.max(0) as usize);
}

// ---- bits -------------------------------------------------------------------

/// Write `bits` bits of `value`; negative sizes are signed values.
#[no_mangle]
pub unsafe extern "C" fn MSG_WriteBits(msg: *mut msg_t, mut value: c_int, mut bits: c_int) {
    let m = &mut *msg;
    oldsize = oldsize.wrapping_add(bits);

    // not an exact overflow check, but close enough
    if m.maxsize - m.cursize < 4 {
        m.overflowed = QTRUE;
        return;
    }
    if bits == 0 || bits < -31 || bits > 32 {
        Com_Error(ERR_DROP, c"MSG_WriteBits: bad bits %i".as_ptr(), bits);
    }
    if bits != 32 {
        if bits > 0 {
            if value > 1i32.wrapping_shl(bits as u32).wrapping_sub(1) || value < 0 {
                OVERFLOWS += 1;
            }
        } else {
            let r = 1i32 << (-bits - 1);
            if value > r - 1 || value < -r {
                OVERFLOWS += 1;
            }
        }
    }
    if bits < 0 {
        bits = -bits;
    }
    if m.oob != 0 {
        let at = m.data.add(m.cursize as usize);
        match bits {
            8 => {
                *at = value as u8;
                m.cursize += 1;
                m.bit += 8;
            }
            16 => {
                (at as *mut [u8; 2]).write_unaligned((value as u16).to_le_bytes());
                m.cursize += 2;
                m.bit += 16;
            }
            32 => {
                (at as *mut [u8; 4]).write_unaligned((value as u32).to_le_bytes());
                m.cursize += 4;
                m.bit += 8; // sic
            }
            _ => Com_Error(ERR_DROP, c"can't read %d bits\n".as_ptr(), bits),
        }
    } else {
        value &= (0xffff_ffffu32 >> (32 - bits)) as c_int;
        if bits & 7 != 0 {
            let nbits = bits & 7;
            for _ in 0..nbits {
                Huff_putBit(value & 1, m.data, &mut m.bit);
                value >>= 1;
            }
            bits -= nbits;
        }
        let h = huff();
        for _ in (0..bits).step_by(8) {
            Huff_offsetTransmit(&mut (*h).compressor, value & 0xff, m.data, &mut m.bit);
            value >>= 8;
        }
        m.cursize = (m.bit >> 3) + 1;
    }
}

/// Read `bits` bits; negative sizes are signed values.
#[no_mangle]
pub unsafe extern "C" fn MSG_ReadBits(msg: *mut msg_t, mut bits: c_int) -> c_int {
    let m = &mut *msg;
    let mut value: c_int = 0;
    let sgn = bits < 0;
    if sgn {
        bits = -bits;
    }
    if m.oob != 0 {
        let at = m.data.add(m.readcount as usize);
        match bits {
            8 => {
                value = *at as c_int;
                m.readcount += 1;
                m.bit += 8;
            }
            16 => {
                // LittleShort is a no-op macro on x86, so the unsigned short is not
                // sign-extended: 0x8000 reads as 32768
                value = u16::from_le_bytes((at as *const [u8; 2]).read_unaligned()) as c_int;
                m.readcount += 2;
                m.bit += 16;
            }
            32 => {
                value = i32::from_le_bytes((at as *const [u8; 4]).read_unaligned());
                m.readcount += 4;
                m.bit += 32;
            }
            _ => Com_Error(ERR_DROP, c"can't read %d bits\n".as_ptr(), bits),
        }
    } else {
        let mut nbits = 0;
        if bits & 7 != 0 {
            nbits = bits & 7;
            for i in 0..nbits {
                value |= Huff_getBit(m.data, &mut m.bit) << i;
            }
            bits -= nbits;
        }
        if bits != 0 {
            let tree = (*huff()).decompressor.tree;
            for i in (0..bits).step_by(8) {
                let mut get: c_int = 0;
                Huff_offsetReceive(tree, &mut get, m.data, &mut m.bit);
                value |= get.wrapping_shl((i + nbits) as u32);
            }
        }
        m.readcount = (m.bit >> 3) + 1;
    }
    // sign-extend; `bits` has lost its odd part here, as in the C
    if sgn && value & 1i32.wrapping_shl((bits - 1) as u32) != 0 {
        value |= -1 ^ 1i32.wrapping_shl(bits as u32).wrapping_sub(1);
    }
    value
}

// ---- writing ----------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteChar(sb: *mut msg_t, c: c_int) {
    MSG_WriteBits(sb, c, 8);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteByte(sb: *mut msg_t, c: c_int) {
    MSG_WriteBits(sb, c, 8);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteData(buf: *mut msg_t, data: *const c_void, length: c_int) {
    for i in 0..length.max(0) as usize {
        MSG_WriteByte(buf, *(data as *const u8).add(i) as c_int);
    }
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteShort(sb: *mut msg_t, c: c_int) {
    MSG_WriteBits(sb, c, 16);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteLong(sb: *mut msg_t, c: c_int) {
    MSG_WriteBits(sb, c, 32);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteFloat(sb: *mut msg_t, f: f32) {
    MSG_WriteBits(sb, f.to_bits() as c_int, 32);
}

/// A string and its NUL, bytes above 127 as '.'; too long ones as "".
unsafe fn write_string(sb: *mut msg_t, s: *const c_char, max: usize, too_long: &std::ffi::CStr) {
    if s.is_null() {
        MSG_WriteByte(sb, 0);
        return;
    }
    let l = libc_strlen(s);
    if l >= max {
        Com_Printf(too_long.as_ptr());
        MSG_WriteByte(sb, 0);
        return;
    }
    for i in 0..l {
        let b = *(s as *const u8).add(i);
        MSG_WriteByte(sb, if b > 127 { b'.' } else { b } as c_int);
    }
    MSG_WriteByte(sb, 0);
}

unsafe fn libc_strlen(s: *const c_char) -> usize {
    std::ffi::CStr::from_ptr(s).to_bytes().len()
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteString(sb: *mut msg_t, s: *const c_char) {
    write_string(sb, s, MAX_STRING_CHARS, c"MSG_WriteString: MAX_STRING_CHARS");
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteBigString(sb: *mut msg_t, s: *const c_char) {
    write_string(sb, s, BIG_INFO_STRING, c"MSG_WriteString: BIG_INFO_STRING");
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteAngle(sb: *mut msg_t, f: f32) {
    MSG_WriteByte(sb, c_ftoi(f * 256.0 / 360.0) & 255);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteAngle16(sb: *mut msg_t, f: f32) {
    // ANGLE2SHORT
    MSG_WriteShort(sb, c_ftoi(f * 65536.0 / 360.0) & 65535);
}

// ---- reading ----------------------------------------------------------------

/// -1 once past the end of the message.
#[no_mangle]
pub unsafe extern "C" fn MSG_ReadChar(msg: *mut msg_t) -> c_int {
    let c = MSG_ReadBits(msg, 8) as i8 as c_int;
    if (*msg).readcount > (*msg).cursize {
        -1
    } else {
        c
    }
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadByte(msg: *mut msg_t) -> c_int {
    let c = MSG_ReadBits(msg, 8) as u8 as c_int;
    if (*msg).readcount > (*msg).cursize {
        -1
    } else {
        c
    }
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadShort(msg: *mut msg_t) -> c_int {
    let c = MSG_ReadBits(msg, 16) as i16 as c_int;
    if (*msg).readcount > (*msg).cursize {
        -1
    } else {
        c
    }
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadLong(msg: *mut msg_t) -> c_int {
    let c = MSG_ReadBits(msg, 32);
    if (*msg).readcount > (*msg).cursize {
        -1
    } else {
        c
    }
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadFloat(msg: *mut msg_t) -> f32 {
    let l = MSG_ReadBits(msg, 32);
    if (*msg).readcount > (*msg).cursize {
        -1.0
    } else {
        f32::from_bits(l as u32)
    }
}

/// The C returns its strings in static buffers, valid until the next call.
static mut STRING: [u8; MAX_STRING_CHARS] = [0; MAX_STRING_CHARS];
static mut BIG_STRING: [u8; BIG_INFO_STRING] = [0; BIG_INFO_STRING];
static mut STRING_LINE: [u8; MAX_STRING_CHARS] = [0; MAX_STRING_CHARS];

/// Read up to a NUL (or newline) into `out`, with '%' and optionally bytes
/// above 127 replaced by '.'.
unsafe fn read_string(msg: *mut msg_t, out: *mut u8, size: usize, high_to_dot: bool, newline_ends: bool) -> *mut c_char {
    let mut l = 0;
    loop {
        let mut c = MSG_ReadByte(msg); // ReadByte so -1 is out of bounds
        if c == -1 || c == 0 || (newline_ends && c == b'\n' as c_int) {
            break;
        }
        // translate all fmt spec to avoid crash bugs
        if c == b'%' as c_int {
            c = b'.' as c_int;
        }
        if high_to_dot && c > 127 {
            c = b'.' as c_int;
        }
        *out.add(l) = c as u8;
        l += 1;
        if l >= size - 1 {
            break;
        }
    }
    *out.add(l) = 0;
    out as *mut c_char
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadString(msg: *mut msg_t) -> *mut c_char {
    read_string(msg, (&raw mut STRING) as *mut u8, MAX_STRING_CHARS, true, false)
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadBigString(msg: *mut msg_t) -> *mut c_char {
    read_string(msg, (&raw mut BIG_STRING) as *mut u8, BIG_INFO_STRING, false, false)
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadStringLine(msg: *mut msg_t) -> *mut c_char {
    read_string(msg, (&raw mut STRING_LINE) as *mut u8, MAX_STRING_CHARS, false, true)
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadAngle16(msg: *mut msg_t) -> f32 {
    // SHORT2ANGLE, in double as the C's 360.0 makes it
    (MSG_ReadShort(msg) as f64 * (360.0 / 65536.0)) as f32
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadData(msg: *mut msg_t, data: *mut c_void, len: c_int) {
    for i in 0..len.max(0) as usize {
        *(data as *mut u8).add(i) = MSG_ReadByte(msg) as u8;
    }
}

// ---- deltas -------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteDelta(msg: *mut msg_t, old: c_int, new: c_int, bits: c_int) {
    if old == new {
        MSG_WriteBits(msg, 0, 1);
        return;
    }
    MSG_WriteBits(msg, 1, 1);
    MSG_WriteBits(msg, new, bits);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadDelta(msg: *mut msg_t, old: c_int, bits: c_int) -> c_int {
    if MSG_ReadBits(msg, 1) != 0 {
        MSG_ReadBits(msg, bits)
    } else {
        old
    }
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteDeltaFloat(msg: *mut msg_t, old: f32, new: f32) {
    if old == new {
        MSG_WriteBits(msg, 0, 1);
        return;
    }
    MSG_WriteBits(msg, 1, 1);
    MSG_WriteBits(msg, new.to_bits() as c_int, 32);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadDeltaFloat(msg: *mut msg_t, old: f32) -> f32 {
    if MSG_ReadBits(msg, 1) != 0 {
        f32::from_bits(MSG_ReadBits(msg, 32) as u32)
    } else {
        old
    }
}

/// kbitmask[i] has i + 1 bits set: MSG_ReadDeltaKey's mask is one bit wider
/// than the value, which the other end must match.
static KBITMASK: [u32; 32] = {
    let mut t = [0u32; 32];
    let mut i = 0;
    while i < 32 {
        t[i] = if i == 31 { 0xffff_ffff } else { (1u32 << (i + 1)) - 1 };
        i += 1;
    }
    t
};

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteDeltaKey(msg: *mut msg_t, key: c_int, old: c_int, new: c_int, bits: c_int) {
    if old == new {
        MSG_WriteBits(msg, 0, 1);
        return;
    }
    MSG_WriteBits(msg, 1, 1);
    MSG_WriteBits(msg, new ^ key, bits);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadDeltaKey(msg: *mut msg_t, key: c_int, old: c_int, bits: c_int) -> c_int {
    if MSG_ReadBits(msg, 1) != 0 {
        // the engine passes at most 16; past the table C reads whatever follows it
        let mask = KBITMASK.get(bits as usize).copied().unwrap_or(u32::MAX);
        MSG_ReadBits(msg, bits) ^ (key & mask as c_int)
    } else {
        old
    }
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteDeltaKeyFloat(msg: *mut msg_t, key: c_int, old: f32, new: f32) {
    if old == new {
        MSG_WriteBits(msg, 0, 1);
        return;
    }
    MSG_WriteBits(msg, 1, 1);
    MSG_WriteBits(msg, new.to_bits() as c_int ^ key, 32);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadDeltaKeyFloat(msg: *mut msg_t, key: c_int, old: f32) -> f32 {
    if MSG_ReadBits(msg, 1) != 0 {
        f32::from_bits((MSG_ReadBits(msg, 32) ^ key) as u32)
    } else {
        old
    }
}

// ---- usercmd_t ------------------------------------------------------------------

unsafe fn write_command_time(msg: *mut msg_t, from: &usercmd_t, to: &usercmd_t) {
    if to.serverTime.wrapping_sub(from.serverTime) < 256 {
        MSG_WriteBits(msg, 1, 1);
        MSG_WriteBits(msg, to.serverTime.wrapping_sub(from.serverTime), 8);
    } else {
        MSG_WriteBits(msg, 0, 1);
        MSG_WriteBits(msg, to.serverTime, 32);
    }
}

unsafe fn read_command_time(msg: *mut msg_t, from: &usercmd_t, to: &mut usercmd_t) {
    to.serverTime = if MSG_ReadBits(msg, 1) != 0 {
        from.serverTime.wrapping_add(MSG_ReadBits(msg, 8))
    } else {
        MSG_ReadBits(msg, 32)
    };
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteDeltaUsercmd(msg: *mut msg_t, from: *mut usercmd_t, to: *mut usercmd_t) {
    let (f, t) = (&*from, &*to);
    write_command_time(msg, f, t);
    MSG_WriteDelta(msg, f.angles[0], t.angles[0], 16);
    MSG_WriteDelta(msg, f.angles[1], t.angles[1], 16);
    MSG_WriteDelta(msg, f.angles[2], t.angles[2], 16);
    MSG_WriteDelta(msg, f.forwardmove as c_int, t.forwardmove as c_int, 8);
    MSG_WriteDelta(msg, f.rightmove as c_int, t.rightmove as c_int, 8);
    MSG_WriteDelta(msg, f.upmove as c_int, t.upmove as c_int, 8);
    MSG_WriteDelta(msg, f.buttons, t.buttons, 16);
    MSG_WriteDelta(msg, f.weapon as c_int, t.weapon as c_int, 8);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadDeltaUsercmd(msg: *mut msg_t, from: *mut usercmd_t, to: *mut usercmd_t) {
    let (f, t) = (&*from, &mut *to);
    read_command_time(msg, f, t);
    t.angles[0] = MSG_ReadDelta(msg, f.angles[0], 16);
    t.angles[1] = MSG_ReadDelta(msg, f.angles[1], 16);
    t.angles[2] = MSG_ReadDelta(msg, f.angles[2], 16);
    t.forwardmove = MSG_ReadDelta(msg, f.forwardmove as c_int, 8) as _;
    t.rightmove = MSG_ReadDelta(msg, f.rightmove as c_int, 8) as _;
    t.upmove = MSG_ReadDelta(msg, f.upmove as c_int, 8) as _;
    t.buttons = MSG_ReadDelta(msg, f.buttons, 16);
    t.weapon = MSG_ReadDelta(msg, f.weapon as c_int, 8) as _;
}

#[no_mangle]
pub unsafe extern "C" fn MSG_WriteDeltaUsercmdKey(msg: *mut msg_t, mut key: c_int, from: *mut usercmd_t, to: *mut usercmd_t) {
    let (f, t) = (&*from, &*to);
    write_command_time(msg, f, t);
    if f.angles == t.angles
        && f.forwardmove == t.forwardmove
        && f.rightmove == t.rightmove
        && f.upmove == t.upmove
        && f.buttons == t.buttons
        && f.weapon == t.weapon
    {
        MSG_WriteBits(msg, 0, 1); // no change
        oldsize = oldsize.wrapping_add(7);
        return;
    }
    key ^= t.serverTime;
    MSG_WriteBits(msg, 1, 1);
    MSG_WriteDeltaKey(msg, key, f.angles[0], t.angles[0], 16);
    MSG_WriteDeltaKey(msg, key, f.angles[1], t.angles[1], 16);
    MSG_WriteDeltaKey(msg, key, f.angles[2], t.angles[2], 16);
    MSG_WriteDeltaKey(msg, key, f.forwardmove as c_int, t.forwardmove as c_int, 8);
    MSG_WriteDeltaKey(msg, key, f.rightmove as c_int, t.rightmove as c_int, 8);
    MSG_WriteDeltaKey(msg, key, f.upmove as c_int, t.upmove as c_int, 8);
    MSG_WriteDeltaKey(msg, key, f.buttons, t.buttons, 16);
    MSG_WriteDeltaKey(msg, key, f.weapon as c_int, t.weapon as c_int, 8);
}

#[no_mangle]
pub unsafe extern "C" fn MSG_ReadDeltaUsercmdKey(msg: *mut msg_t, mut key: c_int, from: *mut usercmd_t, to: *mut usercmd_t) {
    let (f, t) = (&*from, &mut *to);
    read_command_time(msg, f, t);
    if MSG_ReadBits(msg, 1) != 0 {
        key ^= t.serverTime;
        t.angles[0] = MSG_ReadDeltaKey(msg, key, f.angles[0], 16);
        t.angles[1] = MSG_ReadDeltaKey(msg, key, f.angles[1], 16);
        t.angles[2] = MSG_ReadDeltaKey(msg, key, f.angles[2], 16);
        t.forwardmove = MSG_ReadDeltaKey(msg, key, f.forwardmove as c_int, 8) as _;
        t.rightmove = MSG_ReadDeltaKey(msg, key, f.rightmove as c_int, 8) as _;
        t.upmove = MSG_ReadDeltaKey(msg, key, f.upmove as c_int, 8) as _;
        t.buttons = MSG_ReadDeltaKey(msg, key, f.buttons, 16);
        t.weapon = MSG_ReadDeltaKey(msg, key, f.weapon as c_int, 8) as _;
    } else {
        t.angles = f.angles;
        t.forwardmove = f.forwardmove;
        t.rightmove = f.rightmove;
        t.upmove = f.upmove;
        t.buttons = f.buttons;
        t.weapon = f.weapon;
    }
}

// ---- entityState_t and playerState_t ----------------------------------------------

/// A 32-bit field of a state struct; bits 0 is a float.
struct NetField {
    name: &'static std::ffi::CStr,
    offset: usize,
    bits: c_int,
}

macro_rules! fields {
    ($ty:ty; $( $field:ident $([$i:literal])? $(. $sub:ident $([$j:literal])?)? => $bits:expr ),* $(,)?) => {
        [ $( NetField {
            name: {
                const S: &str = concat!(stringify!($field) $(, "[", stringify!($i), "]")? $(, ".", stringify!($sub) $(, "[", stringify!($j), "]")?)?, "\0");
                match std::ffi::CStr::from_bytes_with_nul(S.as_bytes()) { Ok(c) => c, Err(_) => panic!() }
            },
            offset: std::mem::offset_of!($ty, $field $(. $sub)?) $(+ 4 * $i)? $($(+ 4 * $j)?)?,
            bits: $bits,
        } ),* ]
    };
}

const GBITS: c_int = GENTITYNUM_BITS;

static ENTITY_STATE_FIELDS: [NetField; 51] = fields!(entityState_t;
    pos.trTime => 32,
    pos.trBase[0] => 0,
    pos.trBase[1] => 0,
    pos.trDelta[0] => 0,
    pos.trDelta[1] => 0,
    pos.trBase[2] => 0,
    apos.trBase[1] => 0,
    pos.trDelta[2] => 0,
    apos.trBase[0] => 0,
    event => 10,
    angles2[1] => 0,
    eType => 8,
    torsoAnim => 8,
    eventParm => 8,
    legsAnim => 8,
    groundEntityNum => GBITS,
    pos.trType => 8,
    eFlags => 19,
    otherEntityNum => GBITS,
    weapon => 8,
    clientNum => 8,
    angles[1] => 0,
    pos.trDuration => 32,
    apos.trType => 8,
    origin[0] => 0,
    origin[1] => 0,
    origin[2] => 0,
    solid => 24,
    powerups => 16,
    modelindex => 8,
    otherEntityNum2 => GBITS,
    loopSound => 8,
    generic1 => 8,
    origin2[2] => 0,
    origin2[0] => 0,
    origin2[1] => 0,
    modelindex2 => 8,
    angles[0] => 0,
    time => 32,
    apos.trTime => 32,
    apos.trDuration => 32,
    apos.trBase[2] => 0,
    apos.trDelta[0] => 0,
    apos.trDelta[1] => 0,
    apos.trDelta[2] => 0,
    time2 => 32,
    angles[2] => 0,
    angles2[0] => 0,
    angles2[2] => 0,
    constantLight => 32,
    frame => 16,
);

static PLAYER_STATE_FIELDS: [NetField; 48] = fields!(playerState_t;
    commandTime => 32,
    origin[0] => 0,
    origin[1] => 0,
    bobCycle => 8,
    velocity[0] => 0,
    velocity[1] => 0,
    viewangles[1] => 0,
    viewangles[0] => 0,
    weaponTime => -16,
    origin[2] => 0,
    velocity[2] => 0,
    legsTimer => 8,
    pm_time => -16,
    eventSequence => 16,
    torsoAnim => 8,
    movementDir => 4,
    events[0] => 8,
    legsAnim => 8,
    events[1] => 8,
    pm_flags => 16,
    groundEntityNum => GBITS,
    weaponstate => 4,
    eFlags => 16,
    externalEvent => 10,
    gravity => 16,
    speed => 16,
    delta_angles[1] => 16,
    externalEventParm => 8,
    viewheight => -8,
    damageEvent => 8,
    damageYaw => 8,
    damagePitch => 8,
    damageCount => 8,
    generic1 => 8,
    pm_type => 8,
    delta_angles[0] => 16,
    delta_angles[2] => 16,
    torsoTimer => 12,
    eventParms[0] => 8,
    eventParms[1] => 8,
    clientNum => 8,
    weapon => 5,
    viewangles[2] => 0,
    grapplePoint[0] => 0,
    grapplePoint[1] => 0,
    grapplePoint[2] => 0,
    jumppad_ent => 10,
    loopSound => 16,
);

// every entityState_t field but number is in the table
const _: () = assert!(ENTITY_STATE_FIELDS_LEN + 1 == std::mem::size_of::<entityState_t>() / 4);
const ENTITY_STATE_FIELDS_LEN: usize = 51;

// a float is sent as a 13-bit integer when it is one and fits
const FLOAT_INT_BITS: c_int = 13;
const FLOAT_INT_BIAS: c_int = 1 << (FLOAT_INT_BITS - 1);

unsafe fn word(base: *const u8, f: &NetField) -> c_int {
    (base.add(f.offset) as *const c_int).read_unaligned()
}

unsafe fn set_word(base: *mut u8, f: &NetField, v: c_int) {
    (base.add(f.offset) as *mut c_int).write_unaligned(v)
}

/// The number of the last field that differs, from 1; 0 if none do.
unsafe fn last_change(fields: &[NetField], from: *const u8, to: *const u8) -> usize {
    fields.iter().rposition(|f| word(from, f) != word(to, f)).map_or(0, |i| i + 1)
}

/// The float as a small integer, if it is one that fits.
fn small_int(full: f32) -> Option<c_int> {
    let trunc = c_ftoi(full);
    let biased = trunc.wrapping_add(FLOAT_INT_BIAS);
    (trunc as f32 == full && biased >= 0 && biased < (1 << FLOAT_INT_BITS)).then_some(biased)
}

/// Write an entity's changes from `from`; a NULL `to` removes it. Without
/// `force`, an unchanged entity writes nothing.
#[no_mangle]
pub unsafe extern "C" fn MSG_WriteDeltaEntity(msg: *mut msg_t, from: *mut entityState_t, to: *mut entityState_t, force: c_int) {
    let fields = &ENTITY_STATE_FIELDS;
    if to.is_null() {
        if from.is_null() {
            return;
        }
        MSG_WriteBits(msg, (*from).number, GENTITYNUM_BITS);
        MSG_WriteBits(msg, 1, 1);
        return;
    }
    if (*to).number < 0 || (*to).number >= MAX_GENTITIES {
        Com_Error(ERR_FATAL, c"MSG_WriteDeltaEntity: Bad entity number: %i".as_ptr(), (*to).number);
    }
    let (fb, tb) = (from as *const u8, to as *const u8);
    let lc = last_change(fields, fb, tb);
    if lc == 0 {
        if force == 0 {
            return; // nothing at all
        }
        MSG_WriteBits(msg, (*to).number, GENTITYNUM_BITS);
        MSG_WriteBits(msg, 0, 1); // not removed
        MSG_WriteBits(msg, 0, 1); // no delta
        return;
    }
    MSG_WriteBits(msg, (*to).number, GENTITYNUM_BITS);
    MSG_WriteBits(msg, 0, 1); // not removed
    MSG_WriteBits(msg, 1, 1); // we have a delta
    MSG_WriteByte(msg, lc as c_int);
    oldsize = oldsize.wrapping_add(fields.len() as c_int);

    for f in &fields[..lc] {
        let to_v = word(tb, f);
        if word(fb, f) == to_v {
            MSG_WriteBits(msg, 0, 1); // no change
            continue;
        }
        MSG_WriteBits(msg, 1, 1); // changed
        if f.bits == 0 {
            let full = f32::from_bits(to_v as u32);
            if full == 0.0 {
                MSG_WriteBits(msg, 0, 1);
                oldsize = oldsize.wrapping_add(FLOAT_INT_BITS);
            } else {
                MSG_WriteBits(msg, 1, 1);
                match small_int(full) {
                    Some(biased) => {
                        MSG_WriteBits(msg, 0, 1);
                        MSG_WriteBits(msg, biased, FLOAT_INT_BITS);
                    }
                    None => {
                        MSG_WriteBits(msg, 1, 1);
                        MSG_WriteBits(msg, to_v, 32);
                    }
                }
            }
        } else if to_v == 0 {
            MSG_WriteBits(msg, 0, 1);
        } else {
            MSG_WriteBits(msg, 1, 1);
            MSG_WriteBits(msg, to_v, f.bits);
        }
    }
}

/// The bit position for cl_shownet's sizes.
unsafe fn bit_position(msg: *const msg_t) -> c_int {
    let m = &*msg;
    if m.bit == 0 {
        m.readcount * 8 - GENTITYNUM_BITS
    } else {
        (m.readcount - 1) * 8 + m.bit - GENTITYNUM_BITS
    }
}

/// Read entity `number`'s changes from `from`. A removed entity gets
/// number MAX_GENTITIES - 1.
#[no_mangle]
pub unsafe extern "C" fn MSG_ReadDeltaEntity(msg: *mut msg_t, from: *mut entityState_t, to: *mut entityState_t, number: c_int) {
    let fields = &ENTITY_STATE_FIELDS;
    if !(0..MAX_GENTITIES).contains(&number) {
        Com_Error(ERR_DROP, c"Bad delta entity number: %i".as_ptr(), number);
    }
    let start_bit = bit_position(msg);

    // a remove
    if MSG_ReadBits(msg, 1) == 1 {
        std::ptr::write_bytes(to, 0, 1);
        (*to).number = MAX_GENTITIES - 1;
        if shownet() >= 2 || shownet() == -1 {
            Com_Printf(c"%3i: #%-3i remove\n".as_ptr(), (*msg).readcount, number);
        }
        return;
    }
    // no delta
    if MSG_ReadBits(msg, 1) == 0 {
        *to = *from;
        (*to).number = number;
        return;
    }

    let lc = MSG_ReadByte(msg);
    let print = shownet() >= 2 || shownet() == -1;
    if print {
        // the C prints the number `to` had before
        Com_Printf(c"%3i: #%-3i ".as_ptr(), (*msg).readcount, (*to).number);
    }
    (*to).number = number;

    let (fb, tb) = (from as *const u8, to as *mut u8);
    // lc comes off the wire: a bad one reads past the table in the C
    let lc = (lc.max(0) as usize).min(fields.len());
    for f in &fields[..lc] {
        if MSG_ReadBits(msg, 1) == 0 {
            set_word(tb, f, word(fb, f));
        } else if f.bits == 0 {
            if MSG_ReadBits(msg, 1) == 0 {
                set_word(tb, f, 0.0f32.to_bits() as c_int);
            } else if MSG_ReadBits(msg, 1) == 0 {
                // integral float
                let trunc = MSG_ReadBits(msg, FLOAT_INT_BITS) - FLOAT_INT_BIAS;
                set_word(tb, f, (trunc as f32).to_bits() as c_int);
                if print {
                    Com_Printf(c"%s:%i ".as_ptr(), f.name.as_ptr(), trunc);
                }
            } else {
                let v = MSG_ReadBits(msg, 32);
                set_word(tb, f, v);
                if print {
                    Com_Printf(c"%s:%f ".as_ptr(), f.name.as_ptr(), f32::from_bits(v as u32) as f64);
                }
            }
        } else if MSG_ReadBits(msg, 1) == 0 {
            set_word(tb, f, 0);
        } else {
            let v = MSG_ReadBits(msg, f.bits);
            set_word(tb, f, v);
            if print {
                Com_Printf(c"%s:%i ".as_ptr(), f.name.as_ptr(), v);
            }
        }
    }
    for f in &fields[lc..] {
        set_word(tb, f, word(fb, f));
    }
    if print {
        Com_Printf(c" (%i bits)\n".as_ptr(), bit_position(msg) - start_bit);
    }
}

/// Which of 16 array entries differ, as a bit mask.
fn changed_bits(from: &[c_int], to: &[c_int]) -> c_int {
    (0..16).filter(|&i| from[i] != to[i]).fold(0, |b, i| b | 1 << i)
}

/// Write a player's changes from `from` (NULL: from all zeros).
#[no_mangle]
pub unsafe extern "C" fn MSG_WriteDeltaPlayerstate(msg: *mut msg_t, from: *mut playerState_t, to: *mut playerState_t) {
    let fields = &PLAYER_STATE_FIELDS;
    let dummy: playerState_t = std::mem::zeroed();
    let from: &playerState_t = if from.is_null() { &dummy } else { &*from };
    let to = &*to;
    let (fb, tb) = (from as *const _ as *const u8, to as *const _ as *const u8);

    let lc = last_change(fields, fb, tb);
    MSG_WriteByte(msg, lc as c_int);
    oldsize = oldsize.wrapping_add((fields.len() - lc) as c_int);

    for f in &fields[..lc] {
        let to_v = word(tb, f);
        if word(fb, f) == to_v {
            MSG_WriteBits(msg, 0, 1); // no change
            continue;
        }
        MSG_WriteBits(msg, 1, 1); // changed
        if f.bits == 0 {
            match small_int(f32::from_bits(to_v as u32)) {
                Some(biased) => {
                    MSG_WriteBits(msg, 0, 1);
                    MSG_WriteBits(msg, biased, FLOAT_INT_BITS);
                }
                None => {
                    MSG_WriteBits(msg, 1, 1);
                    MSG_WriteBits(msg, to_v, 32);
                }
            }
        } else {
            MSG_WriteBits(msg, to_v, f.bits);
        }
    }

    // the arrays
    let statsbits = changed_bits(&from.stats, &to.stats);
    let persistantbits = changed_bits(&from.persistant, &to.persistant);
    let ammobits = changed_bits(&from.ammo, &to.ammo);
    let powerupbits = changed_bits(&from.powerups, &to.powerups);
    if statsbits == 0 && persistantbits == 0 && ammobits == 0 && powerupbits == 0 {
        MSG_WriteBits(msg, 0, 1); // no change
        oldsize = oldsize.wrapping_add(4);
        return;
    }
    MSG_WriteBits(msg, 1, 1); // changed
    for (bits, values, long) in [
        (statsbits, &to.stats, false),
        (persistantbits, &to.persistant, false),
        (ammobits, &to.ammo, false),
        (powerupbits, &to.powerups, true),
    ] {
        if bits == 0 {
            MSG_WriteBits(msg, 0, 1); // no change
            continue;
        }
        MSG_WriteBits(msg, 1, 1); // changed
        MSG_WriteShort(msg, bits);
        for (i, &v) in values.iter().enumerate().take(16) {
            if bits & (1 << i) != 0 {
                if long {
                    MSG_WriteLong(msg, v);
                } else {
                    MSG_WriteShort(msg, v);
                }
            }
        }
    }
}

/// Read a player's changes from `from` (NULL: from all zeros).
#[no_mangle]
pub unsafe extern "C" fn MSG_ReadDeltaPlayerstate(msg: *mut msg_t, from: *mut playerState_t, to: *mut playerState_t) {
    let fields = &PLAYER_STATE_FIELDS;
    let dummy: playerState_t = std::mem::zeroed();
    let from: *const playerState_t = if from.is_null() { &dummy } else { from };
    *to = *from;

    let start_bit = bit_position(msg);
    let print = shownet() >= 2 || shownet() == -2;
    if print {
        Com_Printf(c"%3i: playerstate ".as_ptr(), (*msg).readcount);
    }

    let lc = MSG_ReadByte(msg);
    let (fb, tb) = (from as *const u8, to as *mut u8);
    // lc comes off the wire: a bad one reads past the table in the C
    let lc = (lc.max(0) as usize).min(fields.len());
    for f in &fields[..lc] {
        if MSG_ReadBits(msg, 1) == 0 {
            set_word(tb, f, word(fb, f));
        } else if f.bits == 0 {
            if MSG_ReadBits(msg, 1) == 0 {
                // integral float
                let trunc = MSG_ReadBits(msg, FLOAT_INT_BITS) - FLOAT_INT_BIAS;
                set_word(tb, f, (trunc as f32).to_bits() as c_int);
                if print {
                    Com_Printf(c"%s:%i ".as_ptr(), f.name.as_ptr(), trunc);
                }
            } else {
                let v = MSG_ReadBits(msg, 32);
                set_word(tb, f, v);
                if print {
                    Com_Printf(c"%s:%f ".as_ptr(), f.name.as_ptr(), f32::from_bits(v as u32) as f64);
                }
            }
        } else {
            let v = MSG_ReadBits(msg, f.bits);
            set_word(tb, f, v);
            if print {
                Com_Printf(c"%s:%i ".as_ptr(), f.name.as_ptr(), v);
            }
        }
    }
    for f in &fields[lc..] {
        set_word(tb, f, word(fb, f));
    }

    // the arrays
    if MSG_ReadBits(msg, 1) != 0 {
        let to = &mut *to;
        for (name, values, long) in [
            (c"PS_STATS", &mut to.stats, false),
            (c"PS_PERSISTANT", &mut to.persistant, false),
            (c"PS_AMMO", &mut to.ammo, false),
            (c"PS_POWERUPS", &mut to.powerups, true),
        ] {
            if MSG_ReadBits(msg, 1) == 0 {
                continue;
            }
            if shownet() == 4 {
                Com_Printf(c"%s ".as_ptr(), name.as_ptr());
            }
            let bits = MSG_ReadShort(msg);
            for (i, v) in values.iter_mut().enumerate().take(16) {
                if bits & (1 << i) != 0 {
                    *v = if long { MSG_ReadLong(msg) } else { MSG_ReadShort(msg) };
                }
            }
        }
    }

    if print {
        Com_Printf(c" (%i bits)\n".as_ptr(), bit_position(msg) - start_bit);
    }
}

/// The changeVectors command: field-change counts (never collected in 1.32).
#[no_mangle]
pub unsafe extern "C" fn MSG_ReportChangeVectors_f() {
    for (i, &n) in (*(&raw const PCOUNT)).iter().enumerate() {
        if n != 0 {
            Com_Printf(c"%d used %d\n".as_ptr(), i as c_int, n);
        }
    }
}

/// How often each byte value appears in network traffic, from id's
/// measurements; it seeds both Huffman trees, so it must not change.
static MSG_HDATA: [u32; 256] = include!("msg_hdata.in");
