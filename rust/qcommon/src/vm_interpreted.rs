//! vm_interpreted.c: the bytecode interpreter every .qvm runs in on x64
//! (there is no compiler for it), and the load-time pass that finds each
//! instruction's start for jumps.
//!
//! Ported as written, quirks included: OP_BCOM writes its result one slot
//! below the top of the operand stack and leaves the top as it was; an
//! opcode the switch does not know is skipped as a one-byte no-op; a load
//! reads its address masked but OP_LOCAL, OP_ARG, OP_CALL, OP_LEAVE and the
//! entry frame use the program stack unmasked; shifts take their count
//! modulo 32 and (int) of a float out of range is INT_MIN, as x86 does them.
//!
//! Where the C goes outside an object (only a malformed or hostile .qvm
//! gets there), the port stops at the bound instead:
//! - Operand stack: the C has no check outside DEBUG_VM and runs off its
//!   256-int array either way. Here leaving it is the ERR_DROP DEBUG_VM
//!   would raise, "VM opStack underflow" or "VM opStack overflow".
//! - Program counter: running off the code, or a jump or call to an
//!   instruction that does not exist, is "VM pc out of range" (ERR_DROP).
//! - Program stack: an unmasked word outside the image is "VM program stack
//!   out of range" (ERR_DROP).
//! - A word load masked to the last 3 bytes of the image reads past its end
//!   in the C; here the bytes past the end read as 0.
//! - OP_BLOCK_COPY clamps its count to the image twice, once for the
//!   source and once for the destination, and the second clamp can undo
//!   the first: with the source near the end of the image and the
//!   destination lower, the C copies up to 252 bytes from past the image's
//!   end. The destination always stays inside. Here the source words past
//!   the end are copied as 0.
//! - Integer division or remainder by 0, or of INT_MIN by -1, traps in the
//!   C (SIGFPE); here it is "VM integer divide fault" (ERR_DROP).
//! - VM_PrepareInterpreter: the C writes one int past codeBase when an
//!   instruction starts exactly at codeLength, and reads past the code and
//!   instructionPointers for a malformed header or branch target. Here
//!   those are "VM_PrepareInterpreter: pc > header->codeLength" and
//!   "VM_PrepareInterpreter: branch target out of range" (ERR_FATAL, as the
//!   C's own check is).
//! - VM_Indent with a negative call level points past its string in the C;
//!   here it returns the empty end of it.
//! - VM_StackTrace stops at a frame outside the image.
//! - OP_ADDF and OP_MULF with two NaN operands give opStack[-1]'s NaN, as
//!   the engine's -O2 build of the C does (the C's operand order there is
//!   the compiler's choice: gcc -O0 gives opStack[0]'s).
//!
//! The checks on the operand stack and the pc are made once per segment
//! where they cannot fail, not before every instruction. A segment runs
//! from where execution enters the code to the next branch, OP_JUMP,
//! OP_CALL or OP_LEAVE. When a VM is prepared, the segment starting at
//! each code position is worked out once (Prepared): whether its
//! instructions and operands stay inside the code, and how far it moves
//! the operand stack. Entering a segment, one test of the pc, that range
//! and sp decides. If no check in it could fail, it runs unchecked;
//! otherwise it runs checked, instruction by instruction, and stops where
//! and how it always did. What still depends on data is checked as it
//! runs: load and store addresses (masked; loads bounds-checked), the
//! program stack wherever OP_CALL, OP_LEAVE, OP_ARG and syscalls use it,
//! OP_JUMP and OP_CALL targets against the jump table, and return
//! addresses (at the next segment). Branch targets are checked when the
//! code is prepared, as before. Memory safety does not rest on the
//! analysis: the operand stack and the copy of the code are indexed
//! through masks. The code must not change after VM_PrepareInterpreter
//! (nothing in the engine writes it); the interpreter runs from the copy.
//!
//! This file is part of Quake III Arena source code, GPL version 2 or later.

#![allow(clippy::missing_safety_doc)]

use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void};
use std::sync::{Arc, Mutex};

use crate::c;
use crate::engine::{Com_Error, Com_Printf, ERR_DROP, ERR_FATAL};
use crate::sys::{vmHeader_t, vm_t};

extern "C" {
    fn Hunk_Alloc(size: c_int, preference: c_int) -> *mut c_void;
    fn VM_ValueToSymbol(vm: *mut vm_t, value: c_int) -> *const c_char;
    fn VM_Debug(level: c_int);
}

const H_HIGH: c_int = 0;

const OP_BREAK: c_int = 2;
const OP_ENTER: c_int = 3;
const OP_LEAVE: c_int = 4;
const OP_CALL: c_int = 5;
const OP_PUSH: c_int = 6;
const OP_POP: c_int = 7;
const OP_CONST: c_int = 8;
const OP_LOCAL: c_int = 9;
const OP_JUMP: c_int = 10;
const OP_EQ: c_int = 11;
const OP_NE: c_int = 12;
const OP_LTI: c_int = 13;
const OP_LEI: c_int = 14;
const OP_GTI: c_int = 15;
const OP_GEI: c_int = 16;
const OP_LTU: c_int = 17;
const OP_LEU: c_int = 18;
const OP_GTU: c_int = 19;
const OP_GEU: c_int = 20;
const OP_EQF: c_int = 21;
const OP_NEF: c_int = 22;
const OP_LTF: c_int = 23;
const OP_LEF: c_int = 24;
const OP_GTF: c_int = 25;
const OP_GEF: c_int = 26;
const OP_LOAD1: c_int = 27;
const OP_LOAD2: c_int = 28;
const OP_LOAD4: c_int = 29;
const OP_STORE1: c_int = 30;
const OP_STORE2: c_int = 31;
const OP_STORE4: c_int = 32;
const OP_ARG: c_int = 33;
const OP_BLOCK_COPY: c_int = 34;
const OP_SEX8: c_int = 35;
const OP_SEX16: c_int = 36;
const OP_NEGI: c_int = 37;
const OP_ADD: c_int = 38;
const OP_SUB: c_int = 39;
const OP_DIVI: c_int = 40;
const OP_DIVU: c_int = 41;
const OP_MODI: c_int = 42;
const OP_MODU: c_int = 43;
const OP_MULI: c_int = 44;
const OP_MULU: c_int = 45;
const OP_BAND: c_int = 46;
const OP_BOR: c_int = 47;
const OP_BXOR: c_int = 48;
const OP_BCOM: c_int = 49;
const OP_LSH: c_int = 50;
const OP_RSHI: c_int = 51;
const OP_RSHU: c_int = 52;
const OP_NEGF: c_int = 53;
const OP_ADDF: c_int = 54;
const OP_SUBF: c_int = 55;
const OP_DIVF: c_int = 56;
const OP_MULF: c_int = 57;
const OP_CVIF: c_int = 58;
const OP_CVFI: c_int = 59;

const MAX_STACK: usize = 256;
/// The operand stack array's size less one: every index is masked by it.
const STACK_MASK: usize = 511;
/// How far a segment may move the operand stack and still run unchecked.
const SEGMENT_DEPTH: isize = 64;
/// Prepared::room for a segment that must run checked: no sp passes it.
const CHECKED: [u8; 2] = [255, 255];
const MAX_VMSYSCALL_ARGS: usize = 16;

/// The ops whose operand is 4 bytes.
fn has_word_operand(op: c_int) -> bool {
    matches!(op, OP_ENTER | OP_CONST | OP_LOCAL | OP_LEAVE | OP_BLOCK_COPY) || (OP_EQ..=OP_GEF).contains(&op)
}

/// OP_ADDF and OP_MULF when both operands are NaN: x86's addss/mulss give
/// the first operand's NaN (quietened), and the engine's -O2 build of the C
/// puts opStack[-1] first. Rust (like gcc at -O0) may put either first, as
/// the operations commute; this makes it opStack[-1]. With one NaN or none
/// the result does not depend on the order.
#[inline(always)]
fn nan_first(a: f32, b: f32, r: f32) -> f32 {
    if a.is_nan() && b.is_nan() {
        f32::from_bits(a.to_bits() | 0x0040_0000)
    } else {
        r
    }
}

#[no_mangle]
pub unsafe extern "C" fn VM_Indent(vm: *mut vm_t) -> *mut c_char {
    static STRING: &[u8; 41] = b"                                        \0";
    let base = STRING.as_ptr() as *mut c_char;
    let level = (*vm).callLevel;
    if level > 20 {
        return base;
    }
    // a negative level points past the string in the C
    base.add((2 * (20 - level as i64)).min(40) as usize)
}

/// Reads the int at addr in the image, if all of it is inside.
unsafe fn image_word(vm: *mut vm_t, addr: c_int) -> Option<c_int> {
    let len = (*vm).dataMask as i64 + 1;
    if addr < 0 || addr as i64 + 4 > len {
        return None;
    }
    Some(((*vm).dataBase.add(addr as usize) as *const c_int).read_unaligned())
}

#[no_mangle]
pub unsafe extern "C" fn VM_StackTrace(vm: *mut vm_t, mut program_counter: c_int, mut program_stack: c_int) {
    let mut count = 0;
    loop {
        Com_Printf(c!("%s\n"), VM_ValueToSymbol(vm, program_counter));
        let Some(s) = image_word(vm, program_stack.wrapping_add(4)) else { return };
        program_stack = s;
        let Some(pc) = image_word(vm, program_stack) else { return };
        program_counter = pc;
        count += 1;
        if program_counter == -1 || count >= 32 {
            break;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn VM_PrepareInterpreter(vm: *mut vm_t, header: *mut vmHeader_t) {
    (*vm).codeBase = Hunk_Alloc((*vm).codeLength.wrapping_mul(4), H_HIGH) as *mut u8;
    let code_ints = (*vm).codeLength.max(0) as usize;
    let code = (header as *mut u8).add((*header).codeOffset as usize);
    let code_bytes = (*header).codeLength;
    let code_base = (*vm).codeBase as *mut c_int;
    let n_pointers = ((*vm).instructionPointersLength / 4).max(0) as usize;
    let count = (*header).instructionCount;

    let out_of_range = || -> ! {
        Com_Error(ERR_FATAL, c!("%s"), c!("VM_PrepareInterpreter: pc > header->codeLength"))
    };
    // the code bytes the C reads, which must lie inside the code
    let byte = |pc: c_int| -> u8 {
        if pc < 0 || pc >= code_bytes {
            out_of_range()
        }
        *code.add(pc as usize)
    };
    let put = |pc: c_int, v: c_int| {
        if pc < 0 || pc as usize >= code_ints {
            out_of_range()
        }
        *code_base.add(pc as usize) = v;
    };

    let mut pc: c_int = 0;
    let mut instruction: c_int = 0;
    while instruction < count {
        if instruction as usize >= n_pointers {
            out_of_range()
        }
        *(*vm).instructionPointers.add(instruction as usize) = pc;
        instruction += 1;
        let op = byte(pc) as c_int;
        put(pc, op);
        if pc > code_bytes {
            out_of_range()
        }
        pc += 1;
        if has_word_operand(op) {
            let w = c_int::from_le_bytes([byte(pc), byte(pc + 1), byte(pc + 2), byte(pc + 3)]);
            put(pc, w);
            pc += 4;
        } else if op == OP_ARG {
            put(pc, byte(pc) as c_int);
            pc += 1;
        }
    }

    // branch targets become code offsets
    pc = 0;
    instruction = 0;
    while instruction < count {
        let op = *code.add(pc as usize) as c_int;
        instruction += 1;
        pc += 1;
        if has_word_operand(op) {
            if (OP_EQ..=OP_GEF).contains(&op) {
                let target = *code_base.add(pc as usize);
                if target < 0 || target as usize >= n_pointers {
                    Com_Error(ERR_FATAL, c!("%s"), c!("VM_PrepareInterpreter: branch target out of range"));
                }
                *code_base.add(pc as usize) = *(*vm).instructionPointers.add(target as usize);
            }
            pc += 4;
        } else if op == OP_ARG {
            pc += 1;
        }
    }

    // what the interpreter works out once (Prepared)
    prepared(vm, true);
}

/// What the interpreter needs of a VM's code, worked out once when it is
/// prepared.
///
/// The code is run in segments: from wherever execution enters (the start,
/// a branch target or fall-through, a jump or call target, a return
/// address) to the next control transfer (a branch, OP_JUMP, OP_CALL or
/// OP_LEAVE). Within a segment every instruction follows the one before,
/// so how far it moves the operand stack is known from the code alone.
/// room[p] records that for the segment starting at code position p,
/// decoded exactly as VM_CallInterpreted decodes it (any int is an opcode,
/// unknown ones are one-int no-ops, so a position in the middle of an
/// instruction has a segment too): [fall, rise], the most the stack is
/// below and above where it was, over the starts of the segment's
/// instructions. A segment that reads past the end of the code or moves
/// the stack more than SEGMENT_DEPTH gets CHECKED.
struct Prepared {
    /// vm, codeBase, codeLength, instructionPointers,
    /// instructionPointersLength: a changed one means a new prepare
    key: (usize, usize, c_int, usize, c_int),
    /// codeBase, then zeros up to a power of two, so that a masked index
    /// stays inside whatever it is
    code: Box<[c_int]>,
    code_len: c_int,
    /// instructionPointers
    targets: Box<[c_int]>,
    room: Box<[[u8; 2]]>,
}

/// How VM_CallInterpreted runs an op: whether it reads an operand word at
/// pc + 1, how many ints it takes, how it moves sp, and whether it ends a
/// segment.
fn shape(op: c_int) -> (bool, usize, isize, bool) {
    match op {
        OP_ENTER => (true, 5, 0, false),
        OP_CONST | OP_LOCAL => (true, 5, 1, false),
        OP_BLOCK_COPY => (true, 5, -2, false),
        OP_LEAVE => (true, 5, 0, true),
        OP_EQ..=OP_GEF => (true, 5, -2, true),
        OP_ARG => (true, 2, -1, false),
        OP_CALL | OP_JUMP => (false, 1, 0, true),
        OP_PUSH => (false, 1, 1, false),
        OP_POP => (false, 1, -1, false),
        OP_STORE1..=OP_STORE4 => (false, 1, -2, false),
        OP_ADD..=OP_BXOR | OP_LSH..=OP_RSHU | OP_ADDF..=OP_MULF => (false, 1, -1, false),
        _ => (false, 1, 0, false),
    }
}

impl Prepared {
    unsafe fn new(vm: *mut vm_t) -> Prepared {
        let key = vm_key(vm);
        let n = (*vm).codeLength.max(0) as usize;
        let mut code = vec![0 as c_int; n.max(1).next_power_of_two()].into_boxed_slice();
        if n > 0 && !(*vm).codeBase.is_null() {
            std::ptr::copy_nonoverlapping((*vm).codeBase as *const c_int, code.as_mut_ptr(), n);
        }
        let count = ((*vm).instructionPointersLength / 4).max(0) as usize;
        let mut targets = vec![0 as c_int; count].into_boxed_slice();
        if count > 0 && !(*vm).instructionPointers.is_null() {
            std::ptr::copy_nonoverlapping((*vm).instructionPointers, targets.as_mut_ptr(), count);
        }
        // from the end back: a segment is its first instruction and, unless
        // that ends it, the segment that follows
        let mut room = vec![CHECKED; n].into_boxed_slice();
        for p in (0..n).rev() {
            let (operand, len, change, transfer) = shape(code[p]);
            if operand && p + 1 >= n {
                continue; // reads its operand past the end
            }
            if transfer {
                room[p] = [0, 0];
                continue;
            }
            let next = p + len;
            if next >= n || room[next] == CHECKED {
                continue; // runs off the end, or the rest must be checked
            }
            let fall = (room[next][0] as isize - change).max(0);
            let rise = (room[next][1] as isize + change).max(0);
            if fall <= SEGMENT_DEPTH && rise <= SEGMENT_DEPTH {
                room[p] = [fall as u8, rise as u8];
            }
        }
        Prepared { key, code, code_len: n as c_int, targets, room }
    }
}

unsafe fn vm_key(vm: *mut vm_t) -> (usize, usize, c_int, usize, c_int) {
    (
        vm as usize,
        (*vm).codeBase as usize,
        (*vm).codeLength,
        (*vm).instructionPointers as usize,
        (*vm).instructionPointersLength,
    )
}

/// The prepared code of the VMs, most recent last. The engine has three
/// VMs; a few more are kept for tests that make many.
static PREPARED: Mutex<Vec<Arc<Prepared>>> = Mutex::new(Vec::new());

thread_local! {
    /// The prepared code of this thread's interpreter runs in progress, each
    /// with the address of its run's frame, innermost last. A run holds only
    /// raw pointers into its entry, because a Com_Error in it longjmps past
    /// its frame without running destructors; longjmp_abortframe drops the
    /// entries of the runs it skips (forget_runs_below). The entry keeps the
    /// code alive while the run lasts, even if the VM is prepared again
    /// meanwhile (a syscall can restart it).
    static RUNNING: RefCell<Vec<(usize, Arc<Prepared>)>> = const { RefCell::new(Vec::new()) };
}

/// Drops the entries of the interpreter runs whose frames are below stack
/// address sp: a longjmp to a frame at sp is discarding them.
pub(crate) fn forget_runs_below(sp: usize) {
    let gone: Vec<_> = RUNNING.with_borrow_mut(|runs| {
        let keep = runs.iter().position(|&(frame, _)| frame < sp).unwrap_or(runs.len());
        runs.split_off(keep)
    });
    drop(gone);
}

/// vm's prepared code: made again when `again` or when vm's code is not
/// the one prepared (nothing changes the code in between).
unsafe fn prepared(vm: *mut vm_t, again: bool) -> Arc<Prepared> {
    let key = vm_key(vm);
    let mut all = PREPARED.lock().unwrap_or_else(|e| e.into_inner());
    if !again {
        if let Some(p) = all.iter().find(|p| p.key == key) {
            return p.clone();
        }
    }
    let p = Arc::new(Prepared::new(vm));
    all.retain(|q| q.key.0 != vm as usize);
    if all.len() >= 8 {
        all.remove(0);
    }
    all.push(p.clone());
    p
}

/// How many hold vm's prepared code: the cache, and each interpreter run
/// in progress that runs it.
#[cfg(any(test, feature = "test-hooks"))]
pub unsafe fn prepared_holders(vm: *mut vm_t) -> usize {
    let key = vm_key(vm);
    let all = PREPARED.lock().unwrap_or_else(|e| e.into_inner());
    all.iter().find(|p| p.key == key).map_or(0, Arc::strong_count)
}

/// (int)f as the C compiles it on x86-64: cvttss2si, which gives INT_MIN
/// for NaN and out-of-range values (as c_ftoi, in one instruction).
#[inline(always)]
fn ftoi(f: f32) -> c_int {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: SSE is part of x86-64
    unsafe {
        use std::arch::x86_64::{_mm_cvttss_si32, _mm_set_ss};
        _mm_cvttss_si32(_mm_set_ss(f))
    }
    #[cfg(not(target_arch = "x86_64"))]
    crate::engine::c_ftoi(f)
}

/// The interpreter's view of one call: the image and code, bounds-checked
/// where the C trusts the bytecode.
struct Machine {
    image: *mut u8,
    image_len: i64,
    /// Prepared::code: code_mask + 1 ints, a power of two
    code: *const c_int,
    code_mask: usize,
    code_len: c_int,
    pointers: *const c_int,
    n_pointers: c_int,
    /// Prepared::room
    room: *const [u8; 2],
    mask: c_int,
    /// mask + 1 is a power of two: an address in 0..=mask masks to itself
    mask_is_whole: bool,
}

impl Machine {
    /// The int at pc in the translated code.
    #[inline(always)]
    unsafe fn code(&self, pc: c_int) -> c_int {
        if pc < 0 || pc >= self.code_len {
            Com_Error(ERR_DROP, c!("%s"), c!("VM pc out of range"));
        }
        *self.code.add((pc as u32 as usize) & self.code_mask)
    }

    /// The int at pc, for a segment proven to stay inside the code. The
    /// index is masked into the copy all the same.
    #[inline(always)]
    unsafe fn code_unchecked(&self, pc: c_int) -> c_int {
        debug_assert!(pc >= 0 && pc < self.code_len);
        *self.code.add((pc as u32 as usize) & self.code_mask)
    }

    /// Whether the segment at pc can run without per-instruction checks
    /// with the operand stack at sp: every instruction in it then starts
    /// with 1 <= sp <= MAX_STACK, as the checks require.
    #[inline(always)]
    unsafe fn fast_entry(&self, pc: c_int, sp: isize) -> bool {
        if (pc as u32) >= self.code_len as u32 {
            return false;
        }
        let [fall, rise] = *self.room.add(pc as usize);
        sp > fall as isize && sp + rise as isize <= MAX_STACK as isize
    }

    /// The code offset of an instruction, for a jump or call.
    #[inline(always)]
    unsafe fn target(&self, instruction: c_int) -> c_int {
        if instruction < 0 || instruction >= self.n_pointers {
            Com_Error(ERR_DROP, c!("%s"), c!("VM pc out of range"));
        }
        *self.pointers.add(instruction as usize)
    }

    /// An unmasked program-stack word, which must be inside the image.
    #[inline(always)]
    unsafe fn stack_word(&self, addr: c_int) -> *mut c_int {
        if addr < 0 || addr as i64 + 4 > self.image_len {
            Com_Error(ERR_DROP, c!("%s"), c!("VM program stack out of range"));
        }
        self.image.add(addr as usize) as *mut c_int
    }

    #[inline(always)]
    unsafe fn get(&self, addr: c_int) -> c_int {
        self.stack_word(addr).read_unaligned()
    }

    #[inline(always)]
    unsafe fn set(&self, addr: c_int, v: c_int) {
        self.stack_word(addr).write_unaligned(v)
    }

    /// n bytes at a masked address, little-endian; bytes past the end of
    /// the image read as 0.
    #[inline(always)]
    unsafe fn load(&self, addr: c_int, n: usize) -> u32 {
        let a = (addr & self.mask) as usize;
        if a as i64 + n as i64 <= self.image_len {
            match n {
                1 => *self.image.add(a) as u32,
                2 => (self.image.add(a) as *const u16).read_unaligned() as u32,
                _ => (self.image.add(a) as *const u32).read_unaligned(),
            }
        } else {
            let mut v = 0u32;
            for i in 0..n {
                if (a + i) as i64 >= self.image_len {
                    break;
                }
                v |= (*self.image.add(a + i) as u32) << (8 * i);
            }
            v
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn VM_CallInterpreted(vm: *mut vm_t, args: *mut c_int) -> c_int {
    // stack[s] is the C's stack[s - 1]: the C keeps one spare int below its
    // operand stack, and s = 0 is that spare. Slack above the top takes
    // the one write past it that the overflow check then catches. Every
    // index is masked, so no index can leave the array whatever sp is.
    let mut stack = [0 as c_int; STACK_MASK + 1];
    let mut sp: isize = 1; // the C's opStack = stack

    (*vm).currentlyInterpreting = 1;

    // we might be called recursively, so this might not be the very top
    let stack_on_entry = (*vm).programStack;
    let mut program_stack = stack_on_entry;

    // RUNNING owns the run's prepared code; the frame holds a pointer
    let held = prepared(vm, false);
    let prepared: *const Prepared = Arc::as_ptr(&held);
    RUNNING.with_borrow_mut(|runs| runs.push((stack.as_ptr() as usize, held)));
    let prepared = &*prepared;
    let m = Machine {
        image: (*vm).dataBase,
        image_len: (*vm).dataMask as i64 + 1,
        code: prepared.code.as_ptr(),
        code_mask: prepared.code.len() - 1,
        code_len: prepared.code_len,
        pointers: prepared.targets.as_ptr(),
        n_pointers: prepared.targets.len() as c_int,
        room: prepared.room.as_ptr(),
        mask: (*vm).dataMask,
        mask_is_whole: (*vm).dataMask >= 0 && ((*vm).dataMask as u32).wrapping_add(1) & (*vm).dataMask as u32 == 0,
    };

    program_stack = program_stack.wrapping_sub(48);
    for i in (0..10).rev() {
        m.set(program_stack.wrapping_add(8 + 4 * i as c_int), *args.add(i));
    }
    m.set(program_stack.wrapping_add(4), 0); // return stack
    m.set(program_stack, -1); // will terminate the loop on return

    (*vm).callLevel = 0;
    VM_Debug(0);

    let mut pc: c_int = 0;
    // sp is checked against the stack before every instruction (or once
    // for a whole segment), and every op moves it by at most 2 before it is
    // used again
    macro_rules! at {
        ($i:expr) => {
            stack[(($i) as usize) & STACK_MASK]
        };
    }
    macro_rules! r0 {
        () => {
            at!(sp)
        };
    }
    macro_rules! r1 {
        () => {
            at!(sp - 1)
        };
    }
    macro_rules! f {
        ($i:expr) => {
            f32::from_bits(at!($i) as u32)
        };
    }
    macro_rules! setf {
        ($i:expr, $v:expr) => {
            at!($i) = ($v).to_bits() as c_int
        };
    }
    macro_rules! branch {
        ($seg:lifetime, $fetch:ident, $cond:expr) => {{
            let take = $cond;
            sp -= 2;
            if take {
                pc = m.$fetch(pc);
            } else {
                pc += 4;
            }
            break $seg;
        }};
    }
    macro_rules! binop {
        ($v:expr) => {{
            let v = $v;
            at!(sp - 1) = v;
            sp -= 1;
        }};
    }

    // One instruction. $fetch reads a code word; a control transfer
    // ends the segment ($seg) and leaving the VM ends the run ($run).
    macro_rules! op {
        ($opcode:expr, $fetch:ident, $seg:lifetime, $run:lifetime) => {
            match $opcode {
                OP_BREAK => {
                    (*vm).breakCount += 1;
                }
                OP_CONST => {
                    sp += 1;
                    at!(sp) = m.$fetch(pc);
                    pc += 4;
                }
                OP_LOCAL => {
                    sp += 1;
                    at!(sp) = m.$fetch(pc).wrapping_add(program_stack);
                    pc += 4;
                }

                OP_LOAD4 => at!(sp) = m.load(r0!(), 4) as c_int,
                OP_LOAD2 => at!(sp) = m.load(r0!(), 2) as c_int,
                OP_LOAD1 => at!(sp) = m.load(r0!(), 1) as c_int,

                OP_STORE4 => {
                    let a = (r1!() & (m.mask & !3)) as usize;
                    (m.image.add(a) as *mut c_int).write_unaligned(r0!());
                    sp -= 2;
                }
                OP_STORE2 => {
                    let a = (r1!() & (m.mask & !1)) as usize;
                    (m.image.add(a) as *mut i16).write_unaligned(r0!() as i16);
                    sp -= 2;
                }
                OP_STORE1 => {
                    *m.image.add((r1!() & m.mask) as usize) = r0!() as u8;
                    sp -= 2;
                }

                OP_ARG => {
                    // single byte offset from programStack
                    m.set(m.$fetch(pc).wrapping_add(program_stack), r0!());
                    sp -= 1;
                    pc += 1;
                }

                OP_BLOCK_COPY => {
                    let mut count = m.$fetch(pc);
                    // MrE: copy range check
                    let srci = r0!() & m.mask;
                    let desti = r1!() & m.mask;
                    count = (srci.wrapping_add(count) & m.mask).wrapping_sub(srci);
                    count = (desti.wrapping_add(count) & m.mask).wrapping_sub(desti);
                    let src = m.image.add(srci as usize) as *const c_int;
                    let dest = m.image.add(desti as usize) as *mut c_int;
                    if ((src as usize | dest as usize) as c_int | count) & 3 != 0 {
                        Com_Error(ERR_DROP, c!("%s"), c!("OP_BLOCK_COPY not dword aligned"));
                    }
                    count >>= 2;
                    // the destination stays inside the image, the source can run
                    // past its end: those words are 0 (both are 4-aligned)
                    let src_words = (m.image_len - srci as i64) / 4;
                    let mut i = count - 1;
                    while i >= 0 {
                        *dest.add(i as usize) = if (i as i64) < src_words { *src.add(i as usize) } else { 0 };
                        i -= 1;
                    }
                    pc += 4;
                    sp -= 2;
                }

                OP_CALL => {
                    // save current program counter
                    m.set(program_stack, pc);
                    // jump to the location on the stack
                    pc = r0!();
                    sp -= 1;
                    if pc < 0 {
                        // system call: save the stack to allow recursive VM entry
                        let temp = (*vm).callLevel;
                        (*vm).programStack = program_stack.wrapping_sub(4);
                        m.set(program_stack.wrapping_add(4), -1 - pc);
                        // the arguments on the VM stack are 32-bit; the syscall
                        // handlers take intptr_t, sign-extended
                        let mut syscall_args = [0isize; MAX_VMSYSCALL_ARGS];
                        let first = program_stack.wrapping_add(4);
                        if m.mask_is_whole && first >= 0 && first as i64 + 4 * MAX_VMSYSCALL_ARGS as i64 <= m.image_len {
                            // all inside the image, where masking changes nothing
                            let words = m.image.add(first as usize) as *const c_int;
                            for (i, a) in syscall_args.iter_mut().enumerate() {
                                *a = words.add(i).read_unaligned() as isize;
                            }
                        } else {
                            for (i, a) in syscall_args.iter_mut().enumerate() {
                                let addr = program_stack.wrapping_add(4 + 4 * i as c_int) & m.mask;
                                *a = m.load(addr, 4) as c_int as isize;
                            }
                        }
                        let r = match (*vm).systemCall {
                            Some(f) => f(syscall_args.as_mut_ptr()),
                            None => Com_Error(ERR_DROP, c!("%s"), c!("VM has no systemCall")),
                        };
                        // save return value
                        sp += 1;
                        at!(sp) = r as c_int;
                        pc = m.get(program_stack);
                        (*vm).callLevel = temp;
                    } else {
                        pc = m.target(pc);
                    }
                    break $seg;
                }

                // push and pop are only needed for discarded or bad function
                // return values
                OP_PUSH => sp += 1,
                OP_POP => sp -= 1,

                OP_ENTER => {
                    // get size of stack frame
                    let v1 = m.$fetch(pc);
                    pc += 4;
                    program_stack = program_stack.wrapping_sub(v1);
                }
                OP_LEAVE => {
                    // remove our stack frame
                    let v1 = m.$fetch(pc);
                    program_stack = program_stack.wrapping_add(v1);
                    // grab the saved program counter
                    pc = m.get(program_stack);
                    // check for leaving the VM
                    if pc == -1 {
                        break $run;
                    }
                    break $seg;
                }

                OP_JUMP => {
                    pc = m.target(r0!());
                    sp -= 1;
                    break $seg;
                }

                OP_EQ => branch!($seg, $fetch, r1!() == r0!()),
                OP_NE => branch!($seg, $fetch, r1!() != r0!()),
                OP_LTI => branch!($seg, $fetch, r1!() < r0!()),
                OP_LEI => branch!($seg, $fetch, r1!() <= r0!()),
                OP_GTI => branch!($seg, $fetch, r1!() > r0!()),
                OP_GEI => branch!($seg, $fetch, r1!() >= r0!()),
                OP_LTU => branch!($seg, $fetch, (r1!() as u32) < (r0!() as u32)),
                OP_LEU => branch!($seg, $fetch, (r1!() as u32) <= (r0!() as u32)),
                OP_GTU => branch!($seg, $fetch, (r1!() as u32) > (r0!() as u32)),
                OP_GEU => branch!($seg, $fetch, (r1!() as u32) >= (r0!() as u32)),
                OP_EQF => branch!($seg, $fetch, f!(sp - 1) == f!(sp)),
                OP_NEF => branch!($seg, $fetch, f!(sp - 1) != f!(sp)),
                OP_LTF => branch!($seg, $fetch, f!(sp - 1) < f!(sp)),
                OP_LEF => branch!($seg, $fetch, f!(sp - 1) <= f!(sp)),
                OP_GTF => branch!($seg, $fetch, f!(sp - 1) > f!(sp)),
                OP_GEF => branch!($seg, $fetch, f!(sp - 1) >= f!(sp)),

                OP_NEGI => at!(sp) = r0!().wrapping_neg(),
                OP_ADD => binop!(r1!().wrapping_add(r0!())),
                OP_SUB => binop!(r1!().wrapping_sub(r0!())),
                OP_DIVI => {
                    let (a, b) = (r1!(), r0!());
                    if b == 0 || (a == c_int::MIN && b == -1) {
                        Com_Error(ERR_DROP, c!("%s"), c!("VM integer divide fault"));
                    }
                    binop!(a / b)
                }
                OP_DIVU => {
                    let (a, b) = (r1!() as u32, r0!() as u32);
                    if b == 0 {
                        Com_Error(ERR_DROP, c!("%s"), c!("VM integer divide fault"));
                    }
                    binop!((a / b) as c_int)
                }
                OP_MODI => {
                    let (a, b) = (r1!(), r0!());
                    if b == 0 || (a == c_int::MIN && b == -1) {
                        Com_Error(ERR_DROP, c!("%s"), c!("VM integer divide fault"));
                    }
                    binop!(a % b)
                }
                OP_MODU => {
                    let (a, b) = (r1!() as u32, r0!() as u32);
                    if b == 0 {
                        Com_Error(ERR_DROP, c!("%s"), c!("VM integer divide fault"));
                    }
                    binop!((a % b) as c_int)
                }
                OP_MULI => binop!(r1!().wrapping_mul(r0!())),
                OP_MULU => binop!((r1!() as u32).wrapping_mul(r0!() as u32) as c_int),

                OP_BAND => binop!(r1!() & r0!()),
                OP_BOR => binop!(r1!() | r0!()),
                OP_BXOR => binop!(r1!() ^ r0!()),
                // into the slot below the top, which stays: as the C does it
                OP_BCOM => at!(sp - 1) = !r0!(),

                // the count modulo 32, as x86 shifts
                OP_LSH => binop!(r1!().wrapping_shl(r0!() as u32)),
                OP_RSHI => binop!(r1!().wrapping_shr(r0!() as u32)),
                OP_RSHU => binop!((r1!() as u32).wrapping_shr(r0!() as u32) as c_int),

                OP_NEGF => setf!(sp, -f!(sp)),
                OP_ADDF => {
                    setf!(sp - 1, nan_first(f!(sp - 1), f!(sp), f!(sp - 1) + f!(sp)));
                    sp -= 1;
                }
                OP_SUBF => {
                    setf!(sp - 1, f!(sp - 1) - f!(sp));
                    sp -= 1;
                }
                OP_DIVF => {
                    setf!(sp - 1, f!(sp - 1) / f!(sp));
                    sp -= 1;
                }
                OP_MULF => {
                    setf!(sp - 1, nan_first(f!(sp - 1), f!(sp), f!(sp - 1) * f!(sp)));
                    sp -= 1;
                }

                OP_CVIF => setf!(sp, at!(sp) as f32),
                OP_CVFI => at!(sp) = ftoi(f!(sp)),
                OP_SEX8 => at!(sp) = at!(sp) as i8 as c_int,
                OP_SEX16 => at!(sp) = at!(sp) as i16 as c_int,

                // OP_UNDEF, OP_IGNORE and anything else: the C's switch has
                // no case for them, so they do nothing
                _ => {}
            }
        };
    }

    'run: loop {
        // A segment runs from here to the next control transfer. If
        // VM_PrepareInterpreter proved it stays in the code and moves the
        // operand stack by at most SEGMENT_DEPTH, and the stack is that far
        // from both ends, none of the checks below can fail in it.
        if m.fast_entry(pc, sp) {
            'fast: loop {
                let opcode = m.code_unchecked(pc);
                pc += 1;
                op!(opcode, code_unchecked, 'fast, 'run);
            }
        } else {
            'slow: loop {
                // the C reads opStack[0] and opStack[-1] here: both must be
                // inside its stack, spare included
                if sp < 1 {
                    Com_Error(ERR_DROP, c!("%s"), c!("VM opStack underflow"));
                }
                if sp > MAX_STACK as isize {
                    Com_Error(ERR_DROP, c!("%s"), c!("VM opStack overflow"));
                }
                let opcode = m.code(pc);
                pc += 1;
                op!(opcode, code, 'slow, 'run);
            }
        }
    }

    (*vm).currentlyInterpreting = 0;
    // the code is no longer run: the run's entry, the innermost
    drop(RUNNING.with_borrow_mut(Vec::pop));

    if sp != 2 {
        Com_Error(ERR_DROP, c!("Interpreter error: opStack = %i"), sp as c_int - 1);
    }

    (*vm).programStack = stack_on_entry;

    // return the result
    at!(sp)
}
