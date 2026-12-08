//! The original C of the ported files, as `ref_*` functions, for
//! comparison tests. Not linked into the game.
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use std::ffi::{c_char, c_int, c_uint, c_void};

extern "C" {
    pub fn ref_Com_BlockChecksum(buffer: *const c_void, length: c_int) -> c_uint;
    pub fn ref_Com_BlockChecksumKey(buffer: *const c_void, length: c_int, key: c_int) -> c_uint;

    pub fn ref_sizeof_huffman_t() -> usize;
    pub fn ref_sizeof_node_t() -> usize;
    pub fn ref_Huff_Init(huff: *mut c_void);
    pub fn ref_Huff_addRef(huff: *mut c_void, ch: u8);
    pub fn ref_Huff_offsetTransmit(huff: *mut c_void, ch: c_int, fout: *mut u8, offset: *mut c_int);
    pub fn ref_Huff_offsetReceive(node: *mut c_void, ch: *mut c_int, fin: *mut u8, offset: *mut c_int);
    pub fn ref_Huff_putBit(bit: c_int, fout: *mut u8, offset: *mut c_int);
    pub fn ref_Huff_getBit(fin: *mut u8, offset: *mut c_int) -> c_int;
    pub fn ref_Huff_Compress(mbuf: *mut c_void, offset: c_int);
    pub fn ref_Huff_Decompress(mbuf: *mut c_void, offset: c_int);

    // msg.c. Every pointer is the C struct: msg_t, usercmd_t, entityState_t
    // or playerState_t, whose layout qcommon::sys has.
    pub fn ref_MSG_Init(buf: *mut c_void, data: *mut u8, length: c_int);
    pub fn ref_MSG_InitOOB(buf: *mut c_void, data: *mut u8, length: c_int);
    pub fn ref_MSG_BeginReading(msg: *mut c_void);
    pub fn ref_MSG_BeginReadingOOB(msg: *mut c_void);
    pub fn ref_MSG_Bitstream(msg: *mut c_void);
    pub fn ref_MSG_WriteBits(msg: *mut c_void, value: c_int, bits: c_int);
    pub fn ref_MSG_ReadBits(msg: *mut c_void, bits: c_int) -> c_int;
    pub fn ref_MSG_WriteChar(msg: *mut c_void, c: c_int);
    pub fn ref_MSG_WriteByte(msg: *mut c_void, c: c_int);
    pub fn ref_MSG_WriteShort(msg: *mut c_void, c: c_int);
    pub fn ref_MSG_WriteLong(msg: *mut c_void, c: c_int);
    pub fn ref_MSG_WriteFloat(msg: *mut c_void, f: f32);
    pub fn ref_MSG_WriteData(msg: *mut c_void, data: *const c_void, length: c_int);
    pub fn ref_MSG_WriteString(msg: *mut c_void, s: *const c_char);
    pub fn ref_MSG_WriteBigString(msg: *mut c_void, s: *const c_char);
    pub fn ref_MSG_WriteAngle(msg: *mut c_void, f: f32);
    pub fn ref_MSG_WriteAngle16(msg: *mut c_void, f: f32);
    pub fn ref_MSG_ReadChar(msg: *mut c_void) -> c_int;
    pub fn ref_MSG_ReadByte(msg: *mut c_void) -> c_int;
    pub fn ref_MSG_ReadShort(msg: *mut c_void) -> c_int;
    pub fn ref_MSG_ReadLong(msg: *mut c_void) -> c_int;
    pub fn ref_MSG_ReadFloat(msg: *mut c_void) -> f32;
    pub fn ref_MSG_ReadString(msg: *mut c_void) -> *mut c_char;
    pub fn ref_MSG_ReadBigString(msg: *mut c_void) -> *mut c_char;
    pub fn ref_MSG_ReadStringLine(msg: *mut c_void) -> *mut c_char;
    pub fn ref_MSG_ReadAngle16(msg: *mut c_void) -> f32;
    pub fn ref_MSG_ReadData(msg: *mut c_void, data: *mut c_void, len: c_int);
    pub fn ref_MSG_WriteDelta(msg: *mut c_void, old: c_int, new: c_int, bits: c_int);
    pub fn ref_MSG_ReadDelta(msg: *mut c_void, old: c_int, bits: c_int) -> c_int;
    pub fn ref_MSG_WriteDeltaFloat(msg: *mut c_void, old: f32, new: f32);
    pub fn ref_MSG_ReadDeltaFloat(msg: *mut c_void, old: f32) -> f32;
    pub fn ref_MSG_WriteDeltaKey(msg: *mut c_void, key: c_int, old: c_int, new: c_int, bits: c_int);
    pub fn ref_MSG_ReadDeltaKey(msg: *mut c_void, key: c_int, old: c_int, bits: c_int) -> c_int;
    pub fn ref_MSG_WriteDeltaKeyFloat(msg: *mut c_void, key: c_int, old: f32, new: f32);
    pub fn ref_MSG_ReadDeltaKeyFloat(msg: *mut c_void, key: c_int, old: f32) -> f32;
    pub fn ref_MSG_WriteDeltaUsercmd(msg: *mut c_void, from: *mut c_void, to: *mut c_void);
    pub fn ref_MSG_ReadDeltaUsercmd(msg: *mut c_void, from: *mut c_void, to: *mut c_void);
    pub fn ref_MSG_WriteDeltaUsercmdKey(msg: *mut c_void, key: c_int, from: *mut c_void, to: *mut c_void);
    pub fn ref_MSG_ReadDeltaUsercmdKey(msg: *mut c_void, key: c_int, from: *mut c_void, to: *mut c_void);
    pub fn ref_MSG_WriteDeltaEntity(msg: *mut c_void, from: *mut c_void, to: *mut c_void, force: c_int);
    pub fn ref_MSG_ReadDeltaEntity(msg: *mut c_void, from: *mut c_void, to: *mut c_void, number: c_int);
    pub fn ref_MSG_WriteDeltaPlayerstate(msg: *mut c_void, from: *mut c_void, to: *mut c_void);
    pub fn ref_MSG_ReadDeltaPlayerstate(msg: *mut c_void, from: *mut c_void, to: *mut c_void);

    // test shims (shim.c, cvar_ref.c)
    pub fn ref_shim_take_output(buf: *mut c_char, size: c_int) -> c_int;
    pub fn ref_shim_set_args(packed: *const c_char, len: c_int, count: c_int);
    pub fn ref_cvar_reset();
    pub fn ref_cvar_indexes_base() -> *mut c_void;
    pub fn ref_cvar_list() -> *mut c_void;
    pub fn ref_cvar_modified_flags() -> c_int;

    // cvar.c; every cvar pointer is a cvar_t, every vmCvar a vmCvar_t
    pub static mut ref_cvar_numIndexes: c_int;
    pub fn ref_Cvar_Init();
    pub fn ref_Cvar_Get(name: *const c_char, value: *const c_char, flags: c_int) -> *mut c_void;
    pub fn ref_Cvar_Set2(name: *const c_char, value: *const c_char, force: c_int) -> *mut c_void;
    pub fn ref_Cvar_Set(name: *const c_char, value: *const c_char);
    pub fn ref_Cvar_SetLatched(name: *const c_char, value: *const c_char);
    pub fn ref_Cvar_SetValue(name: *const c_char, value: f32);
    pub fn ref_Cvar_Reset(name: *const c_char);
    pub fn ref_Cvar_SetCheatState();
    pub fn ref_Cvar_Command() -> c_int;
    pub fn ref_Cvar_Toggle_f();
    pub fn ref_Cvar_Set_f();
    pub fn ref_Cvar_SetU_f();
    pub fn ref_Cvar_SetS_f();
    pub fn ref_Cvar_SetA_f();
    pub fn ref_Cvar_Reset_f();
    pub fn ref_Cvar_List_f();
    pub fn ref_Cvar_Restart_f();
    pub fn ref_Cvar_WriteVariables(f: c_int);
    pub fn ref_Cvar_InfoString(bit: c_int) -> *mut c_char;
    pub fn ref_Cvar_InfoString_Big(bit: c_int) -> *mut c_char;
    pub fn ref_Cvar_InfoStringBuffer(bit: c_int, buff: *mut c_char, size: c_int);
    pub fn ref_Cvar_Register(vm: *mut c_void, name: *const c_char, value: *const c_char, flags: c_int);
    pub fn ref_Cvar_Update(vm: *mut c_void);
    pub fn ref_Cvar_VariableValue(name: *const c_char) -> f32;
    pub fn ref_Cvar_VariableIntegerValue(name: *const c_char) -> c_int;
    pub fn ref_Cvar_VariableString(name: *const c_char) -> *mut c_char;
    pub fn ref_Cvar_VariableStringBuffer(name: *const c_char, buf: *mut c_char, size: c_int);
    pub fn ref_Cvar_CommandCompletion(cb: Option<unsafe extern "C" fn(*const c_char)>);

}
