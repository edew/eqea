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
use std::ffi::{c_char, c_int, CStr};
use std::sync::LazyLock;

use crate::huffman::{get_bit, put_bit, Huff, Huffman};
use crate::sys::{entityState_t, msg_t, playerState_t, usercmd_t};
use q3shared::c_ftoi;
use q3shared::global::Global;

const ERR_FATAL: c_int = 0;
const ERR_DROP: c_int = 1;
const QTRUE: u32 = 1;
const QFALSE: u32 = 0;

const GENTITYNUM_BITS: c_int = 10;
const MAX_GENTITIES: c_int = 1 << GENTITYNUM_BITS;
const MAX_STRING_CHARS: usize = 1024;
const BIG_INFO_STRING: usize = 8192;

fn shownet() -> c_int {
    // SAFETY: the host table is set before any message is parsed
    unsafe { crate::host::client().shownet() }
}

/// Com_Printf with a plain format string.
fn print(fmt: &CStr) {
    // SAFETY: no conversions in fmt
    unsafe { com_printf!(fmt.as_ptr()) }
}

// ---- the Huffman tables ---------------------------------------------------

/// The trees, seeded from msg_hData the first time they are needed. Messages
/// only read them: the per-message adaptation is in Huff_Compress.
static HUFF: LazyLock<Huffman> = LazyLock::new(|| {
    let (mut compressor, mut decompressor) = (Huff::new(), Huff::new());
    for (i, &n) in MSG_HDATA.iter().enumerate() {
        for _ in 0..n {
            compressor.add_ref(i as u8);
            decompressor.add_ref(i as u8);
        }
    }
    Huffman { compressor: *compressor, decompressor: *decompressor }
});

// ---- message buffers -------------------------------------------------------

/// The message's buffer, `maxsize` bytes from `data`. msg_t keeps id's
/// layout, a pointer and a size that MSG_Init sets, so this is the one place
/// that trusts them; everything past it is bounds-checked.
///
/// # Safety
/// `m.data` must point to `m.maxsize` bytes that nothing else uses while the
/// slice lives (MSG_Init's contract).
pub(crate) unsafe fn msg_buffer<'a>(m: &msg_t) -> &'a mut [u8] {
    if m.data.is_null() || m.maxsize <= 0 {
        return &mut [];
    }
    std::slice::from_raw_parts_mut(m.data, m.maxsize as usize)
}

/// Make `buf` a message over the `length` bytes at `data`. Called by name
/// from q3platform.
///
/// # Safety
/// `buf` must be valid, and `data` hold `length` bytes for as long as the
/// message is used, through no other path while it is.
#[no_mangle]
pub unsafe extern "C" fn MSG_Init(buf: *mut msg_t, data: *mut u8, length: c_int) {
    LazyLock::force(&HUFF);
    *buf = msg_t { data, maxsize: length, ..Default::default() };
}

/// # Safety
/// As MSG_Init.
pub unsafe fn MSG_InitOOB(buf: &mut msg_t, data: *mut u8, length: c_int) {
    MSG_Init(buf, data, length);
    buf.oob = QTRUE;
}

pub fn MSG_Clear(buf: &mut msg_t) {
    buf.cursize = 0;
    buf.overflowed = QFALSE;
    buf.bit = 0;
}

pub fn MSG_Bitstream(buf: &mut msg_t) {
    buf.oob = QFALSE;
}

pub fn MSG_BeginReadingOOB(msg: &mut msg_t) {
    msg.readcount = 0;
    msg.bit = 0;
    msg.oob = QTRUE;
}

/// `src` copied into a new message over `data`.
///
/// # Safety
/// As MSG_Init for `data` and `length`.
pub unsafe fn MSG_Copy(buf: &mut msg_t, data: *mut u8, length: c_int, src: &msg_t) {
    if length < src.cursize {
        com_error!(ERR_DROP, c"MSG_Copy: can't copy into a smaller msg_t buffer".as_ptr());
    }
    *buf = *src;
    buf.data = data;
    // the C keeps src's maxsize; past `length` it would overrun
    buf.maxsize = src.maxsize.min(length);
    let n = src.cursize.max(0) as usize;
    msg_buffer(buf)[..n].copy_from_slice(&msg_buffer(src)[..n]);
}

// ---- bits -------------------------------------------------------------------

/// Write `bits` bits of `value`; negative sizes are signed values.
pub fn MSG_WriteBits(m: &mut msg_t, mut value: c_int, mut bits: c_int) {
    // not an exact overflow check, but close enough
    if m.maxsize - m.cursize < 4 {
        m.overflowed = QTRUE;
        return;
    }
    if bits == 0 || bits < -31 || bits > 32 {
        // SAFETY: the format takes one int
        unsafe { com_error!(ERR_DROP, c"MSG_WriteBits: bad bits %i".as_ptr(), bits) };
    }
    if bits < 0 {
        bits = -bits;
    }
    // SAFETY: the msg_t came from MSG_Init
    let data = unsafe { msg_buffer(m) };
    if m.oob != 0 {
        let at = m.cursize as usize;
        match bits {
            8 => {
                put_bytes(data, at, &[value as u8]);
                m.cursize += 1;
                m.bit += 8;
            }
            16 => {
                put_bytes(data, at, &(value as u16).to_le_bytes());
                m.cursize += 2;
                m.bit += 16;
            }
            32 => {
                put_bytes(data, at, &(value as u32).to_le_bytes());
                m.cursize += 4;
                m.bit += 8; // sic
            }
            // SAFETY: the format takes one int
            _ => unsafe { com_error!(ERR_DROP, c"can't read %d bits\n".as_ptr(), bits) },
        }
    } else {
        value &= (0xffff_ffffu32 >> (32 - bits)) as c_int;
        if bits & 7 != 0 {
            let nbits = bits & 7;
            for _ in 0..nbits {
                put_bit(value & 1, data, &mut m.bit);
                value >>= 1;
            }
            bits -= nbits;
        }
        for _ in (0..bits).step_by(8) {
            HUFF.compressor.transmit(value as u8, data, &mut m.bit);
            value >>= 8;
        }
        m.cursize = (m.bit >> 3) + 1;
    }
}

/// `bytes` at `at`, as far as the buffer goes.
fn put_bytes(data: &mut [u8], at: usize, bytes: &[u8]) {
    for (i, &b) in bytes.iter().enumerate() {
        if let Some(d) = data.get_mut(at + i) {
            *d = b;
        }
    }
}

/// `N` bytes at `at`; past the buffer reads 0.
fn get_bytes<const N: usize>(data: &[u8], at: c_int) -> [u8; N] {
    std::array::from_fn(|i| data.get(at as usize + i).copied().unwrap_or(0))
}

/// Read `bits` bits; negative sizes are signed values.
pub fn MSG_ReadBits(m: &mut msg_t, mut bits: c_int) -> c_int {
    let mut value: c_int = 0;
    let sgn = bits < 0;
    if sgn {
        bits = -bits;
    }
    // SAFETY: the msg_t came from MSG_Init
    let data = unsafe { msg_buffer(m) };
    if m.oob != 0 {
        match bits {
            8 => {
                value = get_bytes::<1>(data, m.readcount)[0] as c_int;
                m.readcount += 1;
                m.bit += 8;
            }
            16 => {
                // LittleShort is a no-op macro on x86, so the unsigned short is not
                // sign-extended: 0x8000 reads as 32768
                value = u16::from_le_bytes(get_bytes(data, m.readcount)) as c_int;
                m.readcount += 2;
                m.bit += 16;
            }
            32 => {
                value = i32::from_le_bytes(get_bytes(data, m.readcount));
                m.readcount += 4;
                m.bit += 32;
            }
            // SAFETY: the format takes one int
            _ => unsafe { com_error!(ERR_DROP, c"can't read %d bits\n".as_ptr(), bits) },
        }
    } else {
        let mut nbits = 0;
        if bits & 7 != 0 {
            nbits = bits & 7;
            for i in 0..nbits {
                value |= get_bit(data, &mut m.bit) << i;
            }
            bits -= nbits;
        }
        for i in (0..bits).step_by(8) {
            let get = HUFF.decompressor.receive(data, &mut m.bit);
            value |= get.wrapping_shl((i + nbits) as u32);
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

pub fn MSG_WriteByte(sb: &mut msg_t, c: c_int) {
    MSG_WriteBits(sb, c, 8);
}

pub fn MSG_WriteData(buf: &mut msg_t, data: &[u8]) {
    for &b in data {
        MSG_WriteByte(buf, b as c_int);
    }
}

pub fn MSG_WriteShort(sb: &mut msg_t, c: c_int) {
    MSG_WriteBits(sb, c, 16);
}

pub fn MSG_WriteLong(sb: &mut msg_t, c: c_int) {
    MSG_WriteBits(sb, c, 32);
}

/// A string and its NUL, bytes above 127 as '.'; too long ones as "".
fn write_string(sb: &mut msg_t, s: &CStr, max: usize, too_long: &CStr) {
    let s = s.to_bytes();
    if s.len() >= max {
        print(too_long);
        MSG_WriteByte(sb, 0);
        return;
    }
    for &b in s {
        MSG_WriteByte(sb, if b > 127 { b'.' } else { b } as c_int);
    }
    MSG_WriteByte(sb, 0);
}

pub fn MSG_WriteString(sb: &mut msg_t, s: &CStr) {
    write_string(sb, s, MAX_STRING_CHARS, c"MSG_WriteString: MAX_STRING_CHARS");
}

pub fn MSG_WriteBigString(sb: &mut msg_t, s: &CStr) {
    write_string(sb, s, BIG_INFO_STRING, c"MSG_WriteString: BIG_INFO_STRING");
}

// ---- reading ----------------------------------------------------------------

/// A whole-byte read, or -1 past the end of the message.
fn read_checked(msg: &mut msg_t, bits: c_int, cast: fn(c_int) -> c_int) -> c_int {
    let c = cast(MSG_ReadBits(msg, bits));
    if msg.readcount > msg.cursize {
        -1
    } else {
        c
    }
}

pub fn MSG_ReadByte(msg: &mut msg_t) -> c_int {
    read_checked(msg, 8, |c| c as u8 as c_int)
}

pub fn MSG_ReadShort(msg: &mut msg_t) -> c_int {
    read_checked(msg, 16, |c| c as i16 as c_int)
}

pub fn MSG_ReadLong(msg: &mut msg_t) -> c_int {
    read_checked(msg, 32, |c| c)
}

/// The C returns its strings in static buffers, valid until the next call.
struct MsgStrings {
    string: [u8; MAX_STRING_CHARS],
    big_string: [u8; BIG_INFO_STRING],
    string_line: [u8; MAX_STRING_CHARS],
}

static STRINGS: Global<MsgStrings> = Global::new(MsgStrings {
    string: [0; MAX_STRING_CHARS],
    big_string: [0; BIG_INFO_STRING],
    string_line: [0; MAX_STRING_CHARS],
});

/// The string buffers; reading a string calls nothing that comes back.
#[inline(always)]
fn strings() -> &'static mut MsgStrings {
    // SAFETY: the engine's thread only; each borrow ends with the read
    unsafe { STRINGS.get() }
}

/// Read up to a NUL (or newline) into `out`, with '%' and optionally bytes
/// above 127 replaced by '.'.
fn read_string(msg: &mut msg_t, out: &mut [u8], high_to_dot: bool, newline_ends: bool) -> *mut c_char {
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
        out[l] = c as u8;
        l += 1;
        if l >= out.len() - 1 {
            break;
        }
    }
    out[l] = 0;
    out.as_mut_ptr() as *mut c_char
}

/// The string, in a buffer valid until the next MSG_ReadString.
pub fn MSG_ReadString(msg: &mut msg_t) -> *mut c_char {
    // SAFETY: the engine reads messages on one thread, and no reference to
    // the buffer outlives the call
    read_string(msg, &mut strings().string, true, false)
}

/// As MSG_ReadString, up to BIG_INFO_STRING, keeping bytes above 127.
pub fn MSG_ReadBigString(msg: &mut msg_t) -> *mut c_char {
    // SAFETY: as MSG_ReadString
    read_string(msg, &mut strings().big_string, false, false)
}

/// As MSG_ReadString, ending at a newline too, keeping bytes above 127.
pub fn MSG_ReadStringLine(msg: &mut msg_t) -> *mut c_char {
    // SAFETY: as MSG_ReadString
    read_string(msg, &mut strings().string_line, false, true)
}

pub fn MSG_ReadData(msg: &mut msg_t, data: &mut [u8]) {
    for b in data {
        *b = MSG_ReadByte(msg) as u8;
    }
}

// ---- deltas -------------------------------------------------------------------

pub fn MSG_WriteDelta(msg: &mut msg_t, old: c_int, new: c_int, bits: c_int) {
    if old == new {
        MSG_WriteBits(msg, 0, 1);
        return;
    }
    MSG_WriteBits(msg, 1, 1);
    MSG_WriteBits(msg, new, bits);
}

pub fn MSG_ReadDelta(msg: &mut msg_t, old: c_int, bits: c_int) -> c_int {
    if MSG_ReadBits(msg, 1) != 0 {
        MSG_ReadBits(msg, bits)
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

pub fn MSG_WriteDeltaKey(msg: &mut msg_t, key: c_int, old: c_int, new: c_int, bits: c_int) {
    if old == new {
        MSG_WriteBits(msg, 0, 1);
        return;
    }
    MSG_WriteBits(msg, 1, 1);
    MSG_WriteBits(msg, new ^ key, bits);
}

pub fn MSG_ReadDeltaKey(msg: &mut msg_t, key: c_int, old: c_int, bits: c_int) -> c_int {
    if MSG_ReadBits(msg, 1) != 0 {
        // the engine passes at most 16; past the table C reads whatever follows it
        let mask = KBITMASK.get(bits as usize).copied().unwrap_or(u32::MAX);
        MSG_ReadBits(msg, bits) ^ (key & mask as c_int)
    } else {
        old
    }
}

// ---- usercmd_t ------------------------------------------------------------------

fn write_command_time(msg: &mut msg_t, from: &usercmd_t, to: &usercmd_t) {
    if to.serverTime.wrapping_sub(from.serverTime) < 256 {
        MSG_WriteBits(msg, 1, 1);
        MSG_WriteBits(msg, to.serverTime.wrapping_sub(from.serverTime), 8);
    } else {
        MSG_WriteBits(msg, 0, 1);
        MSG_WriteBits(msg, to.serverTime, 32);
    }
}

fn read_command_time(msg: &mut msg_t, from: &usercmd_t, to: &mut usercmd_t) {
    to.serverTime = if MSG_ReadBits(msg, 1) != 0 {
        from.serverTime.wrapping_add(MSG_ReadBits(msg, 8))
    } else {
        MSG_ReadBits(msg, 32)
    };
}

pub fn MSG_WriteDeltaUsercmdKey(msg: &mut msg_t, mut key: c_int, f: &usercmd_t, t: &usercmd_t) {
    write_command_time(msg, f, t);
    if f.angles == t.angles
        && f.forwardmove == t.forwardmove
        && f.rightmove == t.rightmove
        && f.upmove == t.upmove
        && f.buttons == t.buttons
        && f.weapon == t.weapon
    {
        MSG_WriteBits(msg, 0, 1); // no change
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

pub fn MSG_ReadDeltaUsercmdKey(msg: &mut msg_t, mut key: c_int, f: &usercmd_t, t: &mut usercmd_t) {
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

/// A state struct made only of 4-byte fields, so it can be read and
/// written as words.
///
/// # Safety
/// The type must be `repr(C)` with only `i32`/`f32` fields (no padding).
unsafe trait Words: Sized {
    fn words(&self) -> &[c_int] {
        // SAFETY: the trait's contract
        unsafe { std::slice::from_raw_parts(self as *const Self as *const c_int, size_of::<Self>() / 4) }
    }
    fn words_mut(&mut self) -> &mut [c_int] {
        // SAFETY: the trait's contract
        unsafe { std::slice::from_raw_parts_mut(self as *mut Self as *mut c_int, size_of::<Self>() / 4) }
    }
}
// SAFETY: id's net structs: ints, floats, and arrays and structs of them
unsafe impl Words for entityState_t {}
// SAFETY: as above
unsafe impl Words for playerState_t {}
const _: () = assert!(size_of::<entityState_t>() % 4 == 0 && align_of::<entityState_t>() == 4);
const _: () = assert!(size_of::<playerState_t>() % 4 == 0 && align_of::<playerState_t>() == 4);
// every entityState_t field but number is in the table
const _: () = assert!(ENTITY_STATE_FIELDS.len() + 1 == size_of::<entityState_t>() / 4);

// a float is sent as a 13-bit integer when it is one and fits
const FLOAT_INT_BITS: c_int = 13;
const FLOAT_INT_BIAS: c_int = 1 << (FLOAT_INT_BITS - 1);

impl NetField {
    fn get(&self, s: &[c_int]) -> c_int {
        s[self.offset / 4]
    }
}

/// The number of the last field that differs, from 1; 0 if none do.
fn last_change(fields: &[NetField], from: &[c_int], to: &[c_int]) -> usize {
    fields.iter().rposition(|f| f.get(from) != f.get(to)).map_or(0, |i| i + 1)
}

/// The float as a small integer, if it is one that fits.
fn small_int(full: f32) -> Option<c_int> {
    let trunc = c_ftoi(full);
    let biased = trunc.wrapping_add(FLOAT_INT_BIAS);
    (trunc as f32 == full && biased >= 0 && biased < (1 << FLOAT_INT_BITS)).then_some(biased)
}

/// Write the changed fields up to `lc`; entities send zeros in one bit.
fn write_fields(msg: &mut msg_t, fields: &[NetField], from: &[c_int], to: &[c_int], zero_bit: bool) {
    for f in fields {
        let to_v = f.get(to);
        if f.get(from) == to_v {
            MSG_WriteBits(msg, 0, 1); // no change
            continue;
        }
        MSG_WriteBits(msg, 1, 1); // changed
        if f.bits == 0 {
            let full = f32::from_bits(to_v as u32);
            if zero_bit {
                if full == 0.0 {
                    MSG_WriteBits(msg, 0, 1);
                    continue;
                }
                MSG_WriteBits(msg, 1, 1);
            }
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
        } else {
            if zero_bit {
                if to_v == 0 {
                    MSG_WriteBits(msg, 0, 1);
                    continue;
                }
                MSG_WriteBits(msg, 1, 1);
            }
            MSG_WriteBits(msg, to_v, f.bits);
        }
    }
}

/// Read the fields up to `lc` (from the wire) over `to`, copying the rest
/// from `from`; entities send zeros in one bit.
fn read_fields(msg: &mut msg_t, fields: &[NetField], lc: c_int, from: &[c_int], to: &mut [c_int], zero_bit: bool, show: bool) {
    let fmt = |f: &NetField, conv: &CStr, v: c_int, float: bool| {
        if show {
            // SAFETY: the format takes a string and an int or a double
            unsafe {
                if float {
                    com_printf!(c"%s:%f ".as_ptr(), f.name.as_ptr(), f32::from_bits(v as u32) as f64);
                } else {
                    com_printf!(conv.as_ptr(), f.name.as_ptr(), v);
                }
            }
        }
    };
    // lc comes off the wire: a bad one reads past the table in the C
    let lc = (lc.max(0) as usize).min(fields.len());
    for f in &fields[..lc] {
        let i = f.offset / 4;
        if MSG_ReadBits(msg, 1) == 0 {
            to[i] = from[i];
        } else if zero_bit && MSG_ReadBits(msg, 1) == 0 {
            to[i] = 0; // 0.0 has the same bits
        } else if f.bits == 0 {
            if MSG_ReadBits(msg, 1) == 0 {
                // integral float
                let trunc = MSG_ReadBits(msg, FLOAT_INT_BITS) - FLOAT_INT_BIAS;
                to[i] = (trunc as f32).to_bits() as c_int;
                fmt(f, c"%s:%i ", trunc, false);
            } else {
                to[i] = MSG_ReadBits(msg, 32);
                fmt(f, c"", to[i], true);
            }
        } else {
            to[i] = MSG_ReadBits(msg, f.bits);
            fmt(f, c"%s:%i ", to[i], false);
        }
    }
    for f in &fields[lc..] {
        let i = f.offset / 4;
        to[i] = from[i];
    }
}

/// Write an entity's changes from `from`; no `to` removes it. Without
/// `force`, an unchanged entity writes nothing.
pub fn MSG_WriteDeltaEntity(msg: &mut msg_t, from: Option<&entityState_t>, to: Option<&entityState_t>, force: bool) {
    let fields = &ENTITY_STATE_FIELDS;
    let Some(to) = to else {
        if let Some(from) = from {
            MSG_WriteBits(msg, from.number, GENTITYNUM_BITS);
            MSG_WriteBits(msg, 1, 1);
        }
        return;
    };
    if to.number < 0 || to.number >= MAX_GENTITIES {
        // SAFETY: the format takes one int
        unsafe { com_error!(ERR_FATAL, c"MSG_WriteDeltaEntity: Bad entity number: %i".as_ptr(), to.number) };
    }
    // a NULL from with a non-NULL to is a crash in the C
    let from = from.expect("MSG_WriteDeltaEntity: no from");
    let (fw, tw) = (from.words(), to.words());
    let lc = last_change(fields, fw, tw);
    if lc == 0 {
        if !force {
            return; // nothing at all
        }
        MSG_WriteBits(msg, to.number, GENTITYNUM_BITS);
        MSG_WriteBits(msg, 0, 1); // not removed
        MSG_WriteBits(msg, 0, 1); // no delta
        return;
    }
    MSG_WriteBits(msg, to.number, GENTITYNUM_BITS);
    MSG_WriteBits(msg, 0, 1); // not removed
    MSG_WriteBits(msg, 1, 1); // we have a delta
    MSG_WriteByte(msg, lc as c_int);
    write_fields(msg, &fields[..lc], fw, tw, true);
}

/// The bit position for cl_shownet's sizes.
fn bit_position(m: &msg_t) -> c_int {
    if m.bit == 0 {
        m.readcount * 8 - GENTITYNUM_BITS
    } else {
        (m.readcount - 1) * 8 + m.bit - GENTITYNUM_BITS
    }
}

/// Read entity `number`'s changes from `from`. A removed entity gets
/// number MAX_GENTITIES - 1.
pub fn MSG_ReadDeltaEntity(msg: &mut msg_t, from: &entityState_t, to: &mut entityState_t, number: c_int) {
    if !(0..MAX_GENTITIES).contains(&number) {
        // SAFETY: the format takes one int
        unsafe { com_error!(ERR_DROP, c"Bad delta entity number: %i".as_ptr(), number) };
    }
    let start_bit = bit_position(msg);
    let show = shownet() >= 2 || shownet() == -1;

    // a remove
    if MSG_ReadBits(msg, 1) == 1 {
        *to = entityState_t::default();
        to.number = MAX_GENTITIES - 1;
        if show {
            // SAFETY: the format takes two ints
            unsafe { com_printf!(c"%3i: #%-3i remove\n".as_ptr(), msg.readcount, number) };
        }
        return;
    }
    // no delta
    if MSG_ReadBits(msg, 1) == 0 {
        *to = *from;
        to.number = number;
        return;
    }

    let lc = MSG_ReadByte(msg);
    if show {
        // the C prints the number `to` had before
        // SAFETY: the format takes two ints
        unsafe { com_printf!(c"%3i: #%-3i ".as_ptr(), msg.readcount, to.number) };
    }
    to.number = number;
    read_fields(msg, &ENTITY_STATE_FIELDS, lc, from.words(), to.words_mut(), true, show);
    if show {
        // SAFETY: the format takes one int
        unsafe { com_printf!(c" (%i bits)\n".as_ptr(), bit_position(msg) - start_bit) };
    }
}

/// Which of 16 array entries differ, as a bit mask.
fn changed_bits(from: &[c_int], to: &[c_int]) -> c_int {
    (0..16).filter(|&i| from[i] != to[i]).fold(0, |b, i| b | 1 << i)
}

/// Write a player's changes from `from` (None: from all zeros).
pub fn MSG_WriteDeltaPlayerstate(msg: &mut msg_t, from: Option<&playerState_t>, to: &playerState_t) {
    let fields = &PLAYER_STATE_FIELDS;
    let dummy = playerState_t::default();
    let from = from.unwrap_or(&dummy);
    let (fw, tw) = (from.words(), to.words());

    let lc = last_change(fields, fw, tw);
    MSG_WriteByte(msg, lc as c_int);
    write_fields(msg, &fields[..lc], fw, tw, false);

    // the arrays
    let statsbits = changed_bits(&from.stats, &to.stats);
    let persistantbits = changed_bits(&from.persistant, &to.persistant);
    let ammobits = changed_bits(&from.ammo, &to.ammo);
    let powerupbits = changed_bits(&from.powerups, &to.powerups);
    if statsbits == 0 && persistantbits == 0 && ammobits == 0 && powerupbits == 0 {
        MSG_WriteBits(msg, 0, 1); // no change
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

/// Read a player's changes from `from` (None: from all zeros).
pub fn MSG_ReadDeltaPlayerstate(msg: &mut msg_t, from: Option<&playerState_t>, to: &mut playerState_t) {
    let dummy = playerState_t::default();
    let from = from.unwrap_or(&dummy);
    *to = *from;

    let start_bit = bit_position(msg);
    let show = shownet() >= 2 || shownet() == -2;
    if show {
        // SAFETY: the format takes one int
        unsafe { com_printf!(c"%3i: playerstate ".as_ptr(), msg.readcount) };
    }

    let lc = MSG_ReadByte(msg);
    read_fields(msg, &PLAYER_STATE_FIELDS, lc, from.words(), to.words_mut(), false, show);

    // the arrays
    if MSG_ReadBits(msg, 1) != 0 {
        for (name, values, long) in [
            (c"PS_STATS ", &mut to.stats, false),
            (c"PS_PERSISTANT ", &mut to.persistant, false),
            (c"PS_AMMO ", &mut to.ammo, false),
            (c"PS_POWERUPS ", &mut to.powerups, true),
        ] {
            if MSG_ReadBits(msg, 1) == 0 {
                continue;
            }
            if shownet() == 4 {
                print(name);
            }
            let bits = MSG_ReadShort(msg);
            for (i, v) in values.iter_mut().enumerate().take(16) {
                if bits & (1 << i) != 0 {
                    *v = if long { MSG_ReadLong(msg) } else { MSG_ReadShort(msg) };
                }
            }
        }
    }

    if show {
        // SAFETY: the format takes one int
        unsafe { com_printf!(c" (%i bits)\n".as_ptr(), bit_position(msg) - start_bit) };
    }
}

/// The changeVectors command: id's field-change counts, which 1.32 never
/// collects, so it prints nothing.
pub extern "C" fn MSG_ReportChangeVectors_f() {}

/// How often each byte value appears in network traffic, from id's
/// measurements; it seeds both Huffman trees, so it must not change.
static MSG_HDATA: [u32; 256] = include!("msg_hdata.in");

/// The C ABI under id's names, for the client and server oracles (q3ref-
/// client, q3ref-server), whose C calls the port's msg.c by name. The engine
/// itself uses the Rust functions above.
#[cfg(feature = "test-hooks")]
#[allow(clippy::missing_safety_doc)]
pub mod c_abi {
    use super::*;
    use std::ffi::c_void;

    macro_rules! exports {
        ($( $name:ident ( $m:ident $(, $a:ident : $t:ty)* ) $(-> $r:ty)? => $body:expr; )*) => { $(
            #[export_name = stringify!($name)]
            pub unsafe extern "C" fn $name($m: *mut msg_t $(, $a: $t)*) $(-> $r)? {
                let $m = &mut *$m;
                $body
            }
        )* };
    }

    unsafe fn opt<'a, T>(p: *const T) -> Option<&'a T> {
        p.as_ref()
    }

    exports! {
        MSG_Clear(msg) => super::MSG_Clear(msg);
        MSG_Bitstream(msg) => super::MSG_Bitstream(msg);
        MSG_BeginReadingOOB(msg) => super::MSG_BeginReadingOOB(msg);
        MSG_Copy(msg, data: *mut u8, length: c_int, src: *mut msg_t) => super::MSG_Copy(msg, data, length, &*src);
        MSG_WriteBits(msg, value: c_int, bits: c_int) => super::MSG_WriteBits(msg, value, bits);
        MSG_WriteByte(msg, c: c_int) => super::MSG_WriteByte(msg, c);
        MSG_WriteShort(msg, c: c_int) => super::MSG_WriteShort(msg, c);
        MSG_WriteLong(msg, c: c_int) => super::MSG_WriteLong(msg, c);
        MSG_WriteData(msg, data: *const c_void, length: c_int) =>
            super::MSG_WriteData(msg, std::slice::from_raw_parts(data as *const u8, length.max(0) as usize));
        MSG_WriteString(msg, s: *const c_char) => super::MSG_WriteString(msg, if s.is_null() { c"" } else { CStr::from_ptr(s) });
        MSG_WriteBigString(msg, s: *const c_char) => super::MSG_WriteBigString(msg, if s.is_null() { c"" } else { CStr::from_ptr(s) });
        MSG_ReadBits(msg, bits: c_int) -> c_int => super::MSG_ReadBits(msg, bits);
        MSG_ReadByte(msg) -> c_int => super::MSG_ReadByte(msg);
        MSG_ReadShort(msg) -> c_int => super::MSG_ReadShort(msg);
        MSG_ReadLong(msg) -> c_int => super::MSG_ReadLong(msg);
        MSG_ReadString(msg) -> *mut c_char => super::MSG_ReadString(msg);
        MSG_ReadBigString(msg) -> *mut c_char => super::MSG_ReadBigString(msg);
        MSG_ReadStringLine(msg) -> *mut c_char => super::MSG_ReadStringLine(msg);
        MSG_ReadData(msg, data: *mut c_void, len: c_int) =>
            super::MSG_ReadData(msg, std::slice::from_raw_parts_mut(data as *mut u8, len.max(0) as usize));
        MSG_WriteDeltaUsercmdKey(msg, key: c_int, from: *mut usercmd_t, to: *mut usercmd_t) =>
            super::MSG_WriteDeltaUsercmdKey(msg, key, &*from, &*to);
        MSG_ReadDeltaUsercmdKey(msg, key: c_int, from: *mut usercmd_t, to: *mut usercmd_t) => {
            let f = *from;
            super::MSG_ReadDeltaUsercmdKey(msg, key, &f, &mut *to)
        };
        MSG_WriteDeltaEntity(msg, from: *mut entityState_t, to: *mut entityState_t, force: c_int) =>
            super::MSG_WriteDeltaEntity(msg, opt(from), opt(to), force != 0);
        MSG_ReadDeltaEntity(msg, from: *mut entityState_t, to: *mut entityState_t, number: c_int) => {
            let f = *from;
            super::MSG_ReadDeltaEntity(msg, &f, &mut *to, number)
        };
        MSG_WriteDeltaPlayerstate(msg, from: *mut playerState_t, to: *mut playerState_t) =>
            super::MSG_WriteDeltaPlayerstate(msg, opt(from), &*to);
        MSG_ReadDeltaPlayerstate(msg, from: *mut playerState_t, to: *mut playerState_t) => {
            let f = opt(from).copied();
            super::MSG_ReadDeltaPlayerstate(msg, f.as_ref(), &mut *to)
        };
        Huff_Decompress(msg, offset: c_int) => crate::huffman::Huff_Decompress(msg, offset);
    }
}
