//! vm_interpreted.rs against the original vm_interpreted.c (crate q3ref).
//!
//! Programs are built here from random choices, well-formed the way q3lcc's
//! output is (the C interpreter trusts its bytecode, and anything else is
//! undefined there): every expression leaves one value on the operand
//! stack, branches and jumps go forward, functions call only functions
//! after them, stores go to the lower half of the image or to a frame's
//! locals, and divisors are nonzero constants. Within that, any op and any
//! value. Each program is prepared and run by both; the return value, the
//! whole image, the syscalls made and the output must come out the same. A
//! syscall can enter the VM again.
//!
//! The .qvm files in pak0.pk3, when it is installed, go through both
//! VM_PrepareInterpreter too, and run vmMain with a command no module
//! handles (the switch's default: -1, cgame's after a CG_Error syscall).
//!
//! With `Q3H_STATE=1` (q3testkit::state) the prepared code and jump table
//! and the vm_t's fields after a run are compared as well (and printed by
//! the malformed programs' children).
//!
//! With VM_TRACE set to a file name, every case is written there first;
//! VM_CASES scales the number of cases (default 1). VM_STATS prints how much the cases ran. With VM_FAILED, each failing one after it fails (the last is the
//! shrunk one).

#![allow(static_mut_refs)]

use std::ffi::{c_char, c_int, c_void, CString};
use std::mem::zeroed;

use proptest::prelude::*;
use q3ref::*;
use qcommon::sys::{vmHeader_t, vm_t};
use qcommon::vm_interpreted as port;

#[path = "vm_checked/mod.rs"]
mod checked;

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

const OP_UNDEF: u8 = 0;
const OP_IGNORE: u8 = 1;
const OP_BREAK: u8 = 2;
const OP_ENTER: u8 = 3;
const OP_LEAVE: u8 = 4;
const OP_CALL: u8 = 5;
const OP_PUSH: u8 = 6;
const OP_POP: u8 = 7;
const OP_CONST: u8 = 8;
const OP_LOCAL: u8 = 9;
const OP_JUMP: u8 = 10;
const OP_EQ: u8 = 11;
const OP_GEF: u8 = 26;
const OP_LOAD1: u8 = 27;
const OP_LOAD4: u8 = 29;
const OP_STORE1: u8 = 30;
const OP_STORE4: u8 = 32;
const OP_ARG: u8 = 33;
const OP_BLOCK_COPY: u8 = 34;
const OP_SEX8: u8 = 35;
const OP_SEX16: u8 = 36;
const OP_NEGI: u8 = 37;
const OP_ADD: u8 = 38;
const OP_SUB: u8 = 39;
const OP_DIVI: u8 = 40;
const OP_DIVU: u8 = 41;
const OP_MODI: u8 = 42;
const OP_MODU: u8 = 43;
const OP_MULI: u8 = 44;
const OP_BCOM: u8 = 49;
const OP_NEGF: u8 = 53;
const OP_MULF: u8 = 57;
const OP_CVIF: u8 = 58;
const OP_CVFI: u8 = 59;

/// The image: 64 KB, the stack at the top as vm.c puts it.
const IMAGE: usize = 1 << 16;
/// Every function's frame; ARG writes 8..72 of it, locals are above.
const FRAME: i32 = 512;
const SYSCALLS: u32 = 8;
/// The syscall that enters the VM again, from the top.
const REENTER: u32 = 7;

/// A program builder driven by a list of choices (0 when they run out).
struct Asm<'a> {
    ch: &'a [u32],
    i: usize,
    code: Vec<u8>,
    ninstr: i32,
    /// (code position of a 4-byte operand, label)
    fixups: Vec<(usize, usize)>,
    labels: Vec<Option<i32>>,
    budget: i32,
}

impl Asm<'_> {
    fn next(&mut self) -> u32 {
        let v = self.ch.get(self.i).copied().unwrap_or(0);
        self.i += 1;
        v
    }
    fn pick(&mut self, n: u32) -> u32 {
        self.next() % n
    }
    fn op(&mut self, op: u8) {
        self.code.push(op);
        self.ninstr += 1;
    }
    fn op4(&mut self, op: u8, w: i32) {
        self.op(op);
        self.code.extend_from_slice(&w.to_le_bytes());
    }
    fn op1(&mut self, op: u8, b: u8) {
        self.op(op);
        self.code.push(b);
    }
    fn label(&mut self) -> usize {
        self.labels.push(None);
        self.labels.len() - 1
    }
    fn place(&mut self, l: usize) {
        self.labels[l] = Some(self.ninstr);
    }
    /// op with a label's instruction number as its operand
    fn op_to(&mut self, op: u8, l: usize) {
        self.op4(op, 0);
        let at = self.code.len() - 4;
        self.fixups.push((at, l));
    }

    fn value(&mut self) -> i32 {
        match self.pick(8) {
            0 => [0, 1, -1, i32::MIN, i32::MAX, 31, 32, 255][self.pick(8) as usize],
            1 => [0.0f32, 1.0, -0.5, 1e30, f32::INFINITY, f32::NAN, 3e9, -2.5e9][self.pick(8) as usize].to_bits() as i32,
            2 => (self.next() % 2000) as i32 - 1000,
            3 => f32::from_bits(self.next()).to_bits() as i32,
            _ => self.next() as i32,
        }
    }

    /// An address in the lower half of the image, aligned to `align`.
    fn data_addr(&mut self, align: u32) -> i32 {
        ((self.next() % (IMAGE as u32 / 2)) & !(align - 1)) as i32
    }

    /// Code that leaves one more value on the operand stack.
    fn expr(&mut self, depth: u32, funcs: &[usize], me: usize) {
        self.budget -= 1;
        if depth > 6 || self.budget <= 0 {
            let v = self.value();
            self.op4(OP_CONST, v);
            return;
        }
        match self.pick(14) {
            0 | 1 => {
                let v = self.value();
                self.op4(OP_CONST, v);
            }
            2 => {
                // a local or an argument, loaded
                let off = (8 + self.pick((FRAME + 48 - 8) as u32 / 4) * 4) as i32 + (self.pick(8) == 0) as i32;
                self.op4(OP_LOCAL, off);
                let ld = OP_LOAD1 + self.pick(3) as u8;
                self.op(ld);
            }
            3 => {
                // anywhere: loads are masked
                let v = self.value();
                self.op4(OP_CONST, v);
                let ld = OP_LOAD1 + self.pick(3) as u8;
                self.op(ld);
            }
            4 | 5 => {
                self.expr(depth + 1, funcs, me);
                // not BCOM: it writes the slot below the top (see stmt)
                let ops = [OP_NEGI, OP_NEGF, OP_CVIF, OP_CVFI, OP_SEX8, OP_SEX16];
                let op = ops[self.pick(ops.len() as u32) as usize];
                self.op(op);
            }
            6..=8 => {
                self.expr(depth + 1, funcs, me);
                self.expr(depth + 1, funcs, me);
                // ADD..MULU without the divides, BAND..RSHU, ADDF..MULF
                // (the range's unary BCOM and NEGF stand in for two more)
                let mut op = OP_ADD + self.pick(OP_MULF as u32 - OP_ADD as u32 + 1) as u8;
                if (OP_DIVI..=OP_MODU).contains(&op) {
                    op = OP_MULI;
                } else if op == OP_BCOM {
                    op = OP_SUB;
                } else if op == OP_NEGF {
                    op = OP_MULF;
                }
                self.op(op);
            }
            9 => {
                // a divide by a constant it cannot trap on
                self.expr(depth + 1, funcs, me);
                let mut d = self.value();
                if d == 0 || d == -1 {
                    d = 7;
                }
                self.op4(OP_CONST, d);
                let op = [OP_DIVI, OP_DIVU, OP_MODI, OP_MODU][self.pick(4) as usize];
                self.op(op);
            }
            10 => self.call(depth, funcs, me),
            11 => {
                // a value pushed without being written: whatever was there
                self.op(OP_PUSH);
            }
            12 => {
                // a conditional value: v; if (a cmp b) { v = other }
                // done with the stack as q3lcc would through a local
                let off = 72 + 4 * self.pick(((FRAME - 72) / 4) as u32) as i32;
                self.op4(OP_LOCAL, off);
                self.expr(depth + 1, funcs, me);
                self.op(OP_STORE4);
                self.cond_skip(depth, funcs, me, |a: &mut Self, depth, funcs, me| {
                    a.op4(OP_LOCAL, off);
                    a.expr(depth + 1, funcs, me);
                    a.op(OP_STORE4);
                });
                self.op4(OP_LOCAL, off);
                self.op(OP_LOAD4);
            }
            _ => {
                self.expr(depth + 1, funcs, me);
                self.op(OP_BREAK);
            }
        }
    }

    /// A conditional branch over `body`.
    fn cond_skip(&mut self, depth: u32, funcs: &[usize], me: usize, body: impl FnOnce(&mut Self, u32, &[usize], usize)) {
        let l = self.label();
        self.expr(depth + 1, funcs, me);
        self.expr(depth + 1, funcs, me);
        let op = OP_EQ + self.pick((OP_GEF - OP_EQ + 1) as u32) as u8;
        self.op_to(op, l);
        body(self, depth + 1, funcs, me);
        self.place(l);
    }

    /// A call, leaving its return value.
    fn call(&mut self, depth: u32, funcs: &[usize], me: usize) {
        let nargs = self.pick(5);
        for i in 0..nargs {
            self.expr(depth + 1, funcs, me);
            self.op1(OP_ARG, (8 + 4 * i) as u8);
        }
        let later = funcs.len() - me - 1;
        if later > 0 && self.pick(2) == 0 {
            let f = funcs[me + 1 + self.pick(later as u32) as usize];
            self.op_to(OP_CONST, f);
        } else {
            let n = self.pick(SYSCALLS);
            self.op4(OP_CONST, -1 - n as i32);
        }
        self.op(OP_CALL);
    }

    /// Code that leaves the operand stack as it found it.
    fn stmt(&mut self, depth: u32, funcs: &[usize], me: usize) {
        self.budget -= 1;
        if depth > 4 || self.budget <= 0 {
            self.op(OP_BREAK);
            return;
        }
        match self.pick(10) {
            0 | 1 => {
                self.expr(depth + 1, funcs, me);
                self.op(OP_POP);
            }
            9 => {
                // BCOM writes ~top into the slot below the top and leaves
                // the top: put a slot there to take it, drop the top, store
                let a = self.data_addr(4);
                self.op4(OP_CONST, a);
                let v = self.value();
                self.op4(OP_CONST, v);
                self.expr(depth + 1, funcs, me);
                self.op(OP_BCOM);
                self.op(OP_POP);
                self.op(OP_STORE4);
            }
            2 | 3 => {
                // a store: to the data half or a local
                let w = self.pick(3);
                if self.pick(2) == 0 {
                    let a = self.data_addr(1);
                    self.op4(OP_CONST, a);
                } else {
                    let off = 72 + self.pick((FRAME - 76) as u32) as i32;
                    self.op4(OP_LOCAL, off);
                }
                self.expr(depth + 1, funcs, me);
                self.op(OP_STORE1 + w as u8);
            }
            4 => {
                let dst = self.data_addr(4);
                let src = (self.next() & !3) as i32;
                self.op4(OP_CONST, dst);
                self.op4(OP_CONST, src);
                let n = (self.pick(65) * 4) as i32;
                self.op4(OP_BLOCK_COPY, n);
            }
            5 => self.cond_skip(depth, funcs, me, |a: &mut Self, depth, funcs, me| {
                let n = 1 + a.pick(3);
                for _ in 0..n {
                    a.stmt(depth + 1, funcs, me);
                }
            }),
            6 => {
                // a jump over code that never runs
                let l = self.label();
                self.op_to(OP_CONST, l);
                self.op(OP_JUMP);
                self.stmt(depth + 1, funcs, me);
                self.place(l);
            }
            7 => {
                // ops that do nothing: the switch has no case for them
                let op = [OP_UNDEF, OP_IGNORE, 60, 99, 255][self.pick(5) as usize];
                self.op(op);
            }
            _ => self.op(OP_BREAK),
        }
    }

    fn function(&mut self, funcs: &[usize], me: usize) {
        self.place(funcs[me]);
        self.op4(OP_ENTER, FRAME);
        let n = self.pick(8);
        for _ in 0..n {
            self.stmt(0, funcs, me);
        }
        self.expr(0, funcs, me);
        self.op4(OP_LEAVE, FRAME);
    }
}

struct Program {
    code: Vec<u8>,
    ninstr: i32,
}

fn assemble(ch: &[u32]) -> Program {
    let mut a = Asm { ch, i: 0, code: vec![], ninstr: 0, fixups: vec![], labels: vec![], budget: 400 };
    let nfunc = 1 + a.pick(4) as usize;
    let funcs: Vec<usize> = (0..nfunc).map(|_| a.label()).collect();
    for me in 0..nfunc {
        a.function(&funcs, me);
    }
    for &(at, l) in &a.fixups {
        let v = a.labels[l].expect("label placed");
        a.code[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    Program { code: a.code, ninstr: a.ninstr }
}

/// A .qvm image in memory: the header, then the code.
fn qvm(p: &Program) -> Vec<u8> {
    let mut h: vmHeader_t = unsafe { zeroed() };
    h.vmMagic = 0x12721444;
    h.instructionCount = p.ninstr;
    h.codeOffset = std::mem::size_of::<vmHeader_t>() as i32;
    h.codeLength = p.code.len() as i32;
    let mut out = vec![0u8; std::mem::size_of::<vmHeader_t>()];
    unsafe { std::ptr::write_unaligned(out.as_mut_ptr() as *mut vmHeader_t, h) };
    out.extend_from_slice(&p.code);
    // a little slack: the C reads code bytes past the last instruction's
    // operand on a malformed header only
    out.extend_from_slice(&[0; 8]);
    out
}

// ---------------------------------------------------------------------------
// the syscalls both sides make

#[derive(Debug, PartialEq, Clone)]
struct Syscall {
    args: Vec<isize>,
    ret: isize,
}

static mut LOG: Vec<Syscall> = Vec::new();
static mut SIDE_VM: *mut vm_t = std::ptr::null_mut();
/// Which interpreter a syscall enters again: the C, the port, or the
/// port as it was with every instruction checked (vm_checked).
static mut SIDE: u8 = SIDE_REF;
const SIDE_REF: u8 = 0;
const SIDE_PORT: u8 = 1;
const SIDE_CHECKED: u8 = 2;
static mut REENTERED: i32 = 0;
/// In a malformed_child, each syscall is printed as it is made.
static mut PRINT_SYSCALLS: bool = false;

unsafe extern "C" fn syscall(args: *mut isize) -> isize {
    let a: Vec<isize> = (0..16).map(|i| *args.add(i)).collect();
    let n = a[0];
    let mut ret = a.iter().fold(0x9e37_79b9isize, |h, &v| h.wrapping_mul(31).wrapping_add(v)) as i32 as isize;
    if n == REENTER as isize && REENTERED < 2 {
        // the VM again, from the top, as a vmMain call from a syscall is
        REENTERED += 1;
        let mut margs = [0 as c_int; 13];
        for (i, m) in margs.iter_mut().enumerate() {
            *m = a[(i + 1) % 16] as c_int;
        }
        if PRINT_SYSCALLS {
            eprintln!("syscall {a:?}: enters the VM");
        }
        ret = match SIDE {
            SIDE_REF => ref_VM_CallInterpreted(SIDE_VM as *mut c_void, margs.as_mut_ptr()),
            SIDE_PORT => port::VM_CallInterpreted(SIDE_VM, margs.as_mut_ptr()),
            _ => checked::VM_CallInterpreted(SIDE_VM, margs.as_mut_ptr()),
        } as isize;
        REENTERED -= 1;
    }
    if PRINT_SYSCALLS {
        eprintln!("syscall {a:?} returns {ret}");
    }
    LOG.push(Syscall { args: a, ret });
    ret
}

// ---------------------------------------------------------------------------

/// One side's VM: its own image, code and jump table.
struct Side {
    vm: Box<vm_t>,
    image: Vec<u8>,
    pointers: Vec<c_int>,
}

static mut ONE_SYMBOL: qcommon::sys::vmSymbol_s =
    qcommon::sys::vmSymbol_s { next: std::ptr::null_mut(), symValue: 0, profileCount: 0, symName: [0] };

impl Side {
    fn new(image: &[u8], ninstr: i32, code_len: i32) -> Side {
        // zeros past the image: a load masked to its last bytes, and a
        // block copy whose source is near the end (up to 252 bytes), read
        // past the end in the C, and those bytes read as 0 in the port
        let mut image = image.to_vec();
        image.extend_from_slice(&[0; 256]);
        let mut s = Side { vm: Box::new(unsafe { zeroed() }), image, pointers: vec![0; ninstr.max(0) as usize] };
        let vm = &mut *s.vm;
        vm.systemCall = Some(syscall);
        vm.dataBase = s.image.as_mut_ptr();
        vm.dataMask = IMAGE as c_int - 1;
        vm.programStack = IMAGE as c_int;
        vm.stackBottom = IMAGE as c_int - 0x20000;
        vm.instructionPointers = s.pointers.as_mut_ptr();
        vm.instructionPointersLength = ninstr * 4;
        vm.codeLength = code_len;
        // one symbol, "" at 0, so VM_ValueToSymbol (vm.c, real on both
        // sides) prints each value as "+value"
        vm.symbols = std::ptr::addr_of_mut!(ONE_SYMBOL);
        s
    }

    fn state(&self) -> String {
        let v = &*self.vm;
        format!(
            "programStack {} currentlyInterpreting {} callLevel {} breakCount {} codeLength {}",
            v.programStack, v.currentlyInterpreting, v.callLevel, v.breakCount, v.codeLength
        )
    }

    unsafe fn code(&self) -> &[c_int] {
        std::slice::from_raw_parts(self.vm.codeBase as *const c_int, self.vm.codeLength as usize)
    }
}

macro_rules! same {
    ($what:expr, $a:expr, $b:expr) => {{
        let (a, b) = ($a, $b);
        prop_assert_eq!(&a, &b, "{}", $what);
        a
    }};
}

/// n times VM_CASES (default 1).
fn scale_cases(n: u32) -> u32 {
    n * std::env::var("VM_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(1)
}

/// Prepares both from one .qvm; returns them.
unsafe fn prepare(file: &mut [u8], image: &[u8]) -> Result<(Side, Side), TestCaseError> {
    let h = std::ptr::read_unaligned(file.as_ptr() as *const vmHeader_t);
    let mut c = Side::new(image, h.instructionCount, h.codeLength);
    let mut r = Side::new(image, h.instructionCount, h.codeLength);
    ref_shim_hunk_clear();
    ref_VM_PrepareInterpreter(&mut *c.vm as *mut vm_t as *mut c_void, file.as_mut_ptr() as *mut c_void);
    port::VM_PrepareInterpreter(&mut *r.vm, file.as_mut_ptr() as *mut vmHeader_t);
    if q3testkit::state::enabled() {
        same!("code", c.code().to_vec(), r.code().to_vec());
        same!("instructionPointers", c.pointers.clone(), r.pointers.clone());
    }
    Ok((c, r))
}

/// The image: some pattern in the data half, zeros above it.
fn image_for(seed: u64) -> Vec<u8> {
    let mut image = vec![0u8; IMAGE];
    let mut x = seed | 1;
    for b in image[..IMAGE / 2].iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *b = x as u8;
    }
    image
}

fn run_case(ch: &[u32], image_seed: u64, args: [i32; 13]) -> Result<(), TestCaseError> {
    let _g = lock();
    let p = assemble(ch);
    if let Ok(t) = std::env::var("VM_TRACE") {
        std::fs::write(t, format!("{ch:?}\n{image_seed} {args:?}\n{:?}", p.code)).unwrap();
    }
    let mut file = qvm(&p);
    let image = image_for(image_seed);
    unsafe {
        take_output();
        let (mut c, mut r) = prepare(&mut file, &image)?;
        let mut a1 = args;
        let mut a2 = args;
        LOG.clear();
        SIDE = SIDE_REF;
        SIDE_VM = &mut *c.vm;
        let rc = ref_VM_CallInterpreted(&mut *c.vm as *mut vm_t as *mut c_void, a1.as_mut_ptr());
        let log_c = std::mem::take(&mut LOG);
        let out_c = take_output();
        SIDE = SIDE_PORT;
        SIDE_VM = &mut *r.vm;
        let rr = port::VM_CallInterpreted(&mut *r.vm, a2.as_mut_ptr());
        let log_r = std::mem::take(&mut LOG);
        let out_r = take_output();
        if std::env::var("VM_STATS").is_ok() {
            use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
            static N: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
            N[0].fetch_add(1, Relaxed);
            N[1].fetch_add(p.ninstr as u64, Relaxed);
            N[2].fetch_add(log_c.len() as u64, Relaxed);
            N[3].fetch_add(c.vm.breakCount as u64, Relaxed);
            N[4].fetch_add((log_c.len() > 1) as u64, Relaxed);
            if N[0].load(Relaxed).is_multiple_of(500) {
                let n: Vec<u64> = N.iter().map(|a| a.load(Relaxed)).collect();
                eprintln!("stats: cases {} instructions {} syscalls {} breaks run {} cases with 2+ syscalls {}", n[0], n[1], n[2], n[3], n[4]);
            }
        }
        same!("return value", rc, rr);
        same!("syscalls", log_c, log_r);
        same!("output", out_c, out_r);
        if q3testkit::state::enabled() {
            same!("vm", c.state(), r.state());
        }
        if c.image != r.image {
            let i = c.image.iter().zip(&r.image).position(|(a, b)| a != b).unwrap();
            prop_assert!(false, "image differs first at {i}: {} vs {}", c.image[i], r.image[i]);
        }
    }
    Ok(())
}


/// The two interpreters' speed on one loop: loads, stores, arithmetic, a
/// branch, a call and float ops, the mix q3lcc's code has. Run with
/// `cargo test --release --test compare_vm bench -- --ignored --nocapture`.
#[test]
#[ignore]
fn bench() {
    let _g = lock();
    let mut a = Asm { ch: &[], i: 0, code: vec![], ninstr: 0, fixups: vec![], labels: vec![], budget: 0 };
    let (top, skip, f1) = (a.label(), a.label(), a.label());
    let n: i32 = 200_000;
    a.op4(OP_ENTER, FRAME);
    for off in [72, 76, 80] {
        a.op4(OP_LOCAL, off);
        a.op4(OP_CONST, 0);
        a.op(OP_STORE4);
    }
    a.place(top);
    // x = x + ((i * 3) ^ data[1000 + (i & 4092)])
    a.op4(OP_LOCAL, 76);
    a.op4(OP_LOCAL, 76);
    a.op(OP_LOAD4);
    a.op4(OP_LOCAL, 72);
    a.op(OP_LOAD4);
    a.op4(OP_CONST, 3);
    a.op(OP_MULI);
    a.op4(OP_CONST, 1000);
    a.op4(OP_LOCAL, 72);
    a.op(OP_LOAD4);
    a.op4(OP_CONST, 4092);
    a.op(46); // BAND
    a.op(OP_ADD);
    a.op(OP_LOAD4);
    a.op(48); // BXOR
    a.op(OP_ADD);
    a.op(OP_STORE4);
    // f1(i)
    a.op4(OP_LOCAL, 72);
    a.op(OP_LOAD4);
    a.op1(OP_ARG, 8);
    a.op_to(OP_CONST, f1);
    a.op(OP_CALL);
    a.op(OP_POP);
    // if ((i & 7) == 3) y++
    a.op4(OP_LOCAL, 72);
    a.op(OP_LOAD4);
    a.op4(OP_CONST, 7);
    a.op(46);
    a.op4(OP_CONST, 3);
    a.op_to(12, skip); // NE
    a.op4(OP_LOCAL, 80);
    a.op4(OP_LOCAL, 80);
    a.op(OP_LOAD4);
    a.op4(OP_CONST, 1);
    a.op(OP_ADD);
    a.op(OP_STORE4);
    a.place(skip);
    // i++; if (i < n) goto top
    a.op4(OP_LOCAL, 72);
    a.op4(OP_LOCAL, 72);
    a.op(OP_LOAD4);
    a.op4(OP_CONST, 1);
    a.op(OP_ADD);
    a.op(OP_STORE4);
    a.op4(OP_LOCAL, 72);
    a.op(OP_LOAD4);
    a.op4(OP_CONST, n);
    a.op_to(13, top); // LTI
    a.op4(OP_LOCAL, 76);
    a.op(OP_LOAD4);
    a.op4(OP_LEAVE, FRAME);
    // f1: (int)((float)(arg * 7) * 1.5)
    a.place(f1);
    a.op4(OP_ENTER, 24);
    a.op4(OP_LOCAL, 32);
    a.op(OP_LOAD4);
    a.op4(OP_CONST, 7);
    a.op(OP_MULI);
    a.op(OP_CVIF);
    a.op4(OP_CONST, 1.5f32.to_bits() as i32);
    a.op(OP_MULF);
    a.op(OP_CVFI);
    a.op4(OP_LEAVE, 24);
    for &(at, l) in &a.fixups {
        let v = a.labels[l].expect("label placed");
        a.code[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    let p = Program { code: a.code, ninstr: a.ninstr };
    let mut file = qvm(&p);
    let image = vec![0u8; IMAGE];
    unsafe {
        let (mut c, mut r) = prepare(&mut file, &image).unwrap();
        let mut best = [f64::MAX; 2];
        for _ in 0..15 {
            for (side, best) in best.iter_mut().enumerate() {
                let mut args = [0 as c_int; 13];
                SIDE = if side == 0 { SIDE_REF } else { SIDE_PORT };
                let t = std::time::Instant::now();
                let v = if side == 0 {
                    ref_VM_CallInterpreted(&mut *c.vm as *mut vm_t as *mut c_void, args.as_mut_ptr())
                } else {
                    port::VM_CallInterpreted(&mut *r.vm, args.as_mut_ptr())
                };
                *best = best.min(t.elapsed().as_secs_f64());
                std::hint::black_box(v);
            }
        }
        LOG.clear();
        let per = |t: f64| t * 1e9 / n as f64;
        eprintln!(
            "bench: C {:.2} ns/iteration, Rust {:.2} ns/iteration, Rust/C {:.3}",
            per(best[0]),
            per(best[1]),
            best[1] / best[0]
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(scale_cases(2000)))]

    #[test]
    fn programs(ch in proptest::collection::vec(any::<u32>(), 0..600), seed in any::<u64>(), args in any::<[i32; 13]>()) {
        let r = run_case(&ch, seed, args);
        if let (Err(e), Ok(t)) = (&r, std::env::var("VM_FAILED")) {
            std::fs::write(t, format!("{e}\n{seed} {args:?}\n{:?}", assemble(&ch).code)).unwrap();
        }
        r?;
    }

    #[test]
    fn indent(level in -30 as c_int..40) {
        let _g = lock();
        unsafe {
            let mut c: vm_t = zeroed();
            let mut r: vm_t = zeroed();
            c.callLevel = level;
            r.callLevel = level;
            let a = std::ffi::CStr::from_ptr(ref_VM_Indent(&mut c as *mut vm_t as *mut c_void)).to_bytes().to_vec();
            let b = std::ffi::CStr::from_ptr(port::VM_Indent(&mut r)).to_bytes().to_vec();
            // a negative level is past the C's string (undefined): the port
            // gives the empty end of it
            if level >= 0 {
                prop_assert_eq!(a, b);
            } else {
                prop_assert!(b.is_empty());
            }
        }
    }

    #[test]
    fn stack_trace(frames in proptest::collection::vec((any::<c_int>(), 0usize..300), 1..40), pc in any::<c_int>()) {
        // a chain of frames inside the image, ending with a -1 return
        let _g = lock();
        let mut image = vec![0u8; IMAGE];
        let mut at = IMAGE as c_int - 64;
        let start = at;
        let n = frames.len();
        for (i, (ret, gap)) in frames.iter().enumerate() {
            let next = at - 8 - 4 * *gap as c_int;
            let ret = if i + 1 == n { -1 } else if *ret == -1 { 0 } else { *ret };
            image[(at + 4) as usize..(at + 8) as usize].copy_from_slice(&next.to_le_bytes());
            image[next as usize..(next + 4) as usize].copy_from_slice(&ret.to_le_bytes());
            at = next;
        }
        unsafe {
            take_output();
            let mut c = Side::new(&image, 0, 0);
            let mut r = Side::new(&image, 0, 0);
            ref_VM_StackTrace(&mut *c.vm as *mut vm_t as *mut c_void, pc, start);
            let a = take_output();
            port::VM_StackTrace(&mut *r.vm, pc, start);
            let b = take_output();
            prop_assert_eq!(String::from_utf8_lossy(&a), String::from_utf8_lossy(&b));
        }
    }
}

/// The .qvm files in pak0.pk3, through both VM_PrepareInterpreter.
#[test]
fn shipped_qvms() {
    let Some(pak) = q3testkit::paks::pak0() else {
        eprintln!("pak0.pk3 not found (see q3testkit::paks); skipping");
        return;
    };
    let _g = lock();
    let mut n = 0;
    for (name, mut file) in read_qvms(&pak) {
        let h = unsafe { std::ptr::read_unaligned(file.as_ptr() as *const vmHeader_t) };
        let image = vec![0u8; IMAGE];
        let (mut c, mut r) = match unsafe { prepare(&mut file, &image) } {
            Ok(p) => p,
            Err(e) => panic!("{name}: {e}"),
        };
        // run what was prepared: vmMain with a command no module handles
        unsafe {
            take_output();
            REENTERED = 2;
            let mut a1 = [-1000 as c_int; 13];
            let mut a2 = a1;
            LOG.clear();
            SIDE = SIDE_REF;
            SIDE_VM = &mut *c.vm;
            let rc = ref_VM_CallInterpreted(&mut *c.vm as *mut vm_t as *mut c_void, a1.as_mut_ptr());
            let log_c = std::mem::take(&mut LOG);
            let out_c = take_output();
            SIDE = SIDE_PORT;
            SIDE_VM = &mut *r.vm;
            let rr = port::VM_CallInterpreted(&mut *r.vm, a2.as_mut_ptr());
            let log_r = std::mem::take(&mut LOG);
            let out_r = take_output();
            REENTERED = 0;
            assert_eq!((rc, &log_c, &out_c), (rr, &log_r, &out_r), "{name}: vmMain(-1000)");
            assert!(c.image == r.image, "{name}: vmMain(-1000) image");
            eprintln!("{name}: vmMain(-1000) returns {rc} after {} syscalls", log_c.len());
        }
        eprintln!("{name}: {} instructions, {} bytes of code", h.instructionCount, h.codeLength);
        n += 1;
    }
    assert!(n > 0);
}


/// The vm/*.qvm entries of pak0.pk3, read with the unzip port.
fn read_qvms(pak: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    use qcommon::sys::unz_file_info;
    use qcommon::unzip::*;
    let mut out = Vec::new();
    let path = CString::new(pak.to_str().unwrap()).unwrap();
    unsafe {
        let z = unzOpen(path.as_ptr());
        assert!(!z.is_null());
        let mut r = unzGoToFirstFile(z);
        while r == UNZ_OK {
            let mut info: unz_file_info = zeroed();
            let mut name = [0 as c_char; 256];
            unzGetCurrentFileInfo(z, &mut info, name.as_mut_ptr(), 256, std::ptr::null_mut(), 0, std::ptr::null_mut(), 0);
            let n = std::ffi::CStr::from_ptr(name.as_ptr()).to_string_lossy().into_owned();
            if n.starts_with("vm/") && n.ends_with(".qvm") {
                let mut data = vec![0u8; info.uncompressed_size as usize + 8];
                assert_eq!(unzOpenCurrentFile(z), UNZ_OK);
                let got = unzReadCurrentFile(z, data.as_mut_ptr() as *mut c_void, info.uncompressed_size as u32);
                assert_eq!(got as u64, info.uncompressed_size as u64, "{n}");
                unzCloseCurrentFile(z);
                out.push((n, data));
            }
            r = unzGoToNextFile(z);
        }
        unzClose(z);
    }
    out
}

// ---------------------------------------------------------------------------
// Malformed programs. The C is undefined on them, so the port is held to
// itself as it was before segments (vm_checked, every instruction checked):
// the same syscalls, then the same error, or the same return value, vm_t
// and image. Com_Error aborts, so each run is a child process.

/// A malformed program and what the port must stop it with ("" if it
/// returns or is a random case).
struct Malformed {
    name: String,
    code: Vec<u8>,
    ninstr: i32,
    seed: u64,
    args: [i32; 13],
    expect: &'static str,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

/// One run in a child process: its stderr, and how it ended.
fn run_child(m: &Malformed, side: &str) -> String {
    use std::process::{Command, Stdio};
    let args: Vec<String> = m.args.iter().map(|a| a.to_string()).collect();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["malformed_child", "--exact", "--ignored", "--nocapture", "--test-threads=1"])
        .env("VM_CHILD_SIDE", side)
        .env("VM_CHILD_CODE", hex(&m.code))
        .env("VM_CHILD_NINSTR", m.ninstr.to_string())
        .env("VM_CHILD_SEED", m.seed.to_string())
        .env("VM_CHILD_ARGS", args.join(","))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut err, &mut s).ok();
        s
    });
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break format!("{st}");
        }
        if start.elapsed().as_secs_f64() > 0.5 {
            child.kill().ok();
            child.wait().ok();
            break "still running after 0.5 s".to_string();
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    let mut out = reader.join().unwrap();
    // a run killed for time is cut at a point that differs run to run
    if status.starts_with("still running") {
        out.clear();
    }
    // libtest's own lines
    let out: Vec<&str> = out.lines().filter(|l| !l.starts_with("thread ") && !l.starts_with("note:")).collect();
    format!("{}\n{status}", out.join("\n"))
}

#[test]
#[ignore]
fn malformed_child() {
    let Ok(side) = std::env::var("VM_CHILD_SIDE") else { return };
    // Com_Error aborts; exit at once instead of leaving a core dump to
    // collect, which takes far longer than the run
    extern "C" {
        fn signal(sig: c_int, handler: extern "C" fn(c_int)) -> usize;
        fn _exit(status: c_int) -> !;
    }
    extern "C" fn aborted(_: c_int) {
        unsafe { _exit(134) }
    }
    unsafe { signal(6, aborted) };
    let code = unhex(&std::env::var("VM_CHILD_CODE").unwrap());
    let ninstr: i32 = std::env::var("VM_CHILD_NINSTR").unwrap().parse().unwrap();
    let seed: u64 = std::env::var("VM_CHILD_SEED").unwrap().parse().unwrap();
    let mut args = [0 as c_int; 13];
    for (a, v) in args.iter_mut().zip(std::env::var("VM_CHILD_ARGS").unwrap().split(',')) {
        *a = v.parse().unwrap();
    }
    let p = Program { code, ninstr };
    let mut file = qvm(&p);
    let image = image_for(seed);
    unsafe {
        PRINT_SYSCALLS = true;
        let h = std::ptr::read_unaligned(file.as_ptr() as *const vmHeader_t);
        let mut s = Side::new(&image, h.instructionCount, h.codeLength);
        ref_shim_hunk_clear();
        SIDE_VM = &mut *s.vm;
        let rc = if side == "port" {
            SIDE = SIDE_PORT;
            port::VM_PrepareInterpreter(&mut *s.vm, file.as_mut_ptr() as *mut vmHeader_t);
            port::VM_CallInterpreted(&mut *s.vm, args.as_mut_ptr())
        } else {
            SIDE = SIDE_CHECKED;
            checked::VM_PrepareInterpreter(&mut *s.vm, file.as_mut_ptr() as *mut vmHeader_t);
            checked::VM_CallInterpreted(&mut *s.vm, args.as_mut_ptr())
        };
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        s.image.hash(&mut hasher);
        let state = if q3testkit::state::enabled() { s.state() } else { String::new() };
        eprintln!("returns {rc}, {state}, image {:x}", hasher.finish());
    }
}

/// Code for a malformed program, one function or more.
fn asm(build: impl FnOnce(&mut Asm)) -> (Vec<u8>, i32) {
    let mut a = Asm { ch: &[], i: 0, code: vec![], ninstr: 0, fixups: vec![], labels: vec![], budget: 0 };
    build(&mut a);
    for &(at, l) in &a.fixups {
        let v = a.labels[l].expect("label placed");
        a.code[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    (a.code, a.ninstr)
}

/// The malformed programs written by hand, each at one bound.
fn handmade() -> Vec<Malformed> {
    let mut v = Vec::new();
    let mut add = |name: &str, expect: &'static str, (code, ninstr): (Vec<u8>, i32)| {
        v.push(Malformed { name: name.to_string(), code, ninstr, seed: 1, args: [3; 13], expect });
    };
    add("jump past the last instruction", "VM pc out of range", asm(|a| {
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_CONST, 100_000);
        a.op(OP_JUMP);
    }));
    add("jump to a negative instruction", "VM pc out of range", asm(|a| {
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_CONST, -5);
        a.op(OP_JUMP);
    }));
    add("call past the last instruction", "VM pc out of range", asm(|a| {
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_CONST, 99_999);
        a.op(OP_CALL);
        a.op4(OP_LEAVE, FRAME);
    }));
    add("operand stack underflow", "VM opStack underflow", asm(|a| {
        a.op4(OP_ENTER, FRAME);
        a.op(OP_POP);
        a.op(OP_POP);
        a.op4(OP_CONST, 0);
        a.op4(OP_LEAVE, FRAME);
    }));
    add("underflow after a branch", "VM opStack underflow", asm(|a| {
        let l = a.label();
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_CONST, 1);
        a.op4(OP_CONST, 1);
        a.op_to(OP_EQ, l);
        a.place(l);
        a.op(OP_POP);
        a.op4(OP_LEAVE, FRAME);
    }));
    add("operand stack overflow in one segment", "VM opStack overflow", asm(|a| {
        a.op4(OP_ENTER, FRAME);
        for i in 0..300 {
            a.op4(OP_CONST, i);
        }
        a.op4(OP_LEAVE, FRAME);
    }));
    add("operand stack overflow through recursion", "VM opStack overflow", asm(|a| {
        let f = a.label();
        a.place(f);
        a.op4(OP_ENTER, 16);
        a.op4(OP_CONST, 7);
        a.op4(OP_CONST, 7);
        a.op_to(OP_CONST, f);
        a.op(OP_CALL);
        a.op4(OP_LEAVE, 16);
    }));
    add("a segment deeper than SEGMENT_DEPTH, returning", "", asm(|a| {
        a.op4(OP_ENTER, FRAME);
        for i in 0..100 {
            a.op4(OP_CONST, i);
        }
        for _ in 0..99 {
            a.op(OP_ADD);
        }
        a.op4(OP_LEAVE, FRAME);
    }));
    add("deep recursion that returns near the top of the stack", "", asm(|a| {
        // f(n) = n ? 1 + f(n - 1) : 0, with two values held across each
        // call: the operand stack reaches 3 * 80
        let (f, base) = (a.label(), a.label());
        a.place(f);
        a.op4(OP_ENTER, 32);
        a.op4(OP_LOCAL, 40);
        a.op(OP_LOAD4);
        a.op4(OP_CONST, 0);
        a.op_to(OP_EQ, base);
        a.op4(OP_CONST, 1);
        a.op4(OP_CONST, 5);
        a.op4(OP_LOCAL, 40);
        a.op(OP_LOAD4);
        a.op4(OP_CONST, 1);
        a.op(OP_SUB);
        a.op1(OP_ARG, 8);
        a.op_to(OP_CONST, f);
        a.op(OP_CALL);
        a.op(OP_ADD);
        a.op(OP_ADD);
        a.op4(OP_CONST, 5);
        a.op(OP_SUB);
        a.op4(OP_LEAVE, 32);
        a.place(base);
        a.op4(OP_CONST, 0);
        a.op4(OP_LEAVE, 32);
    }));
    add("run off the end of the code", "VM pc out of range", asm(|a| {
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_CONST, 1);
    }));
    add("return into the middle of an instruction", "VM program stack out of range", asm(|a| {
        // the return address becomes 1: ENTER's operand, then on
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_LOCAL, FRAME);
        a.op4(OP_CONST, 1);
        a.op(OP_STORE4);
        a.op4(OP_CONST, 0);
        a.op4(OP_LEAVE, FRAME);
    }));
    add("return past the end of the code", "VM pc out of range", asm(|a| {
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_LOCAL, FRAME);
        a.op4(OP_CONST, 1_000_000);
        a.op(OP_STORE4);
        a.op4(OP_CONST, 0);
        a.op4(OP_LEAVE, FRAME);
    }));
    add("return to an ARG's operand, read as an op at the end", "VM pc out of range", asm(|a| {
        // the last int of the code is ARG's operand, 8: OP_CONST, whose
        // operand would be past the end
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_LOCAL, FRAME);
        a.op4(OP_CONST, 5 + 5 + 5 + 1 + 5 + 5 + 1);
        a.op(OP_STORE4);
        a.op4(OP_CONST, 0);
        a.op4(OP_LEAVE, FRAME);
        a.op1(OP_ARG, OP_CONST);
    }));
    for (what, op) in [("OP_LEAVE", OP_LEAVE), ("a branch", OP_EQ)] {
        // a control transfer whose operand would be past the end
        let name = format!("return to an ARG's operand, read as {what} at the end");
        add(&name, "VM pc out of range", asm(|a| {
            a.op4(OP_ENTER, FRAME);
            a.op4(OP_LOCAL, FRAME);
            a.op4(OP_CONST, 5 + 5 + 5 + 1 + 5 + 5 + 1);
            a.op(OP_STORE4);
            a.op4(OP_CONST, 0);
            a.op4(OP_LEAVE, FRAME);
            a.op1(OP_ARG, op);
        }));
    }
    add("program stack outside the image", "VM program stack out of range", asm(|a| {
        a.op4(OP_ENTER, 0x7fff_0000);
        a.op4(OP_CONST, 1);
        a.op1(OP_ARG, 8);
        a.op4(OP_CONST, 0);
        a.op4(OP_LEAVE, 0x7fff_0000);
    }));
    add("branch to an instruction that does not exist (rejected at load)", "branch target out of range", asm(|a| {
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_CONST, 1);
        a.op4(OP_CONST, 1);
        a.op4(OP_EQ, 1_000_000);
        a.op4(OP_CONST, 0);
        a.op4(OP_LEAVE, FRAME);
    }));
    add("a syscall whose arguments run past the end of the image", "", asm(|a| {
        // the frame ends 4 bytes short of the end: the arguments after the
        // first are read masked, from the start of the image
        a.op4(OP_ENTER, -40);
        a.op4(OP_CONST, -1);
        a.op(OP_CALL);
        a.op4(OP_LEAVE, -40);
    }));
    let (code, n) = asm(|a| {
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_CONST, 0);
        a.op4(OP_LEAVE, FRAME);
    });
    add("more instructions than code (rejected at load)", "pc > header->codeLength", (code, n + 3));
    v
}

/// Every handmade malformed program, and generated ones with bytes
/// changed, run by the port and by the port with every instruction
/// checked: the same output, to the error.
#[test]
fn malformed() {
    let mut cases = handmade();
    let random = 200 * std::env::var("VM_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut x: u64 = std::env::var("VM_MALFORMED_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0x5eed);
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for i in 0..random {
        let ch: Vec<u32> = (0..300).map(|_| next() as u32).collect();
        let p = assemble(&ch);
        let mut code = p.code;
        let changes = 1 + next() % 4;
        for _ in 0..changes {
            let at = (next() % code.len() as u64) as usize;
            code[at] = match next() % 4 {
                0 => next() as u8,
                1 => [OP_JUMP, OP_CALL, OP_LEAVE, OP_POP, OP_PUSH, OP_CONST][(next() % 6) as usize],
                2 => code[at].wrapping_add(1),
                _ => 0xff,
            };
        }
        let mut args = [0; 13];
        for a in args.iter_mut() {
            *a = next() as i32;
        }
        cases.push(Malformed { name: format!("generated {i}"), code, ninstr: p.ninstr, seed: next(), args, expect: "" });
    }
    let mut errors = std::collections::BTreeMap::<String, usize>::new();
    for m in &cases {
        let port = run_child(m, "port");
        let checked = run_child(m, "checked");
        assert_eq!(port, checked, "{}: port and checked port differ", m.name);
        if !m.expect.is_empty() {
            assert!(port.contains(m.expect), "{}: expected {:?}, got\n{port}", m.name, m.expect);
        }
        if m.expect.is_empty() && !m.name.starts_with("generated") {
            assert!(port.contains("returns "), "{}: expected a return, got\n{port}", m.name);
        }
        let last = port.lines().rev().nth(1).unwrap_or("").to_string();
        let kind = if last.starts_with("returns") { "returned".to_string() } else { last.split(':').next().unwrap_or("").to_string() };
        *errors.entry(kind).or_default() += 1;
    }
    eprintln!("malformed: {} programs; outcomes {errors:?}", cases.len());
}

// ---------------------------------------------------------------------------
// A Com_Error while a QVM runs leaves the run by the abort frame's longjmp,
// which skips the interpreter's frame and its destructors: the run must
// not keep anything alive past that.

static mut ESCAPE: qcommon::abortframe::JmpBuf = qcommon::abortframe::JmpBuf::new();

/// A syscall that ends in Com_Error: back to the abort frame.
unsafe extern "C" fn erring_syscall(_args: *mut isize) -> isize {
    qcommon::abortframe::longjmp_abortframe(std::ptr::addr_of!(ESCAPE))
}

unsafe extern "C" fn run_erring(vm: *mut c_void) {
    let mut args = [0 as c_int; 13];
    port::VM_CallInterpreted(vm as *mut vm_t, args.as_mut_ptr());
}

#[test]
fn error_in_a_run_keeps_nothing_alive() {
    let _g = lock();
    let (code, ninstr) = asm(|a| {
        a.op4(OP_ENTER, FRAME);
        a.op4(OP_CONST, -1);
        a.op(OP_CALL);
        a.op4(OP_LEAVE, FRAME);
    });
    let mut file = qvm(&Program { code, ninstr });
    let image = image_for(1);
    unsafe {
        let h = std::ptr::read_unaligned(file.as_ptr() as *const vmHeader_t);
        let mut s = Side::new(&image, h.instructionCount, h.codeLength);
        ref_shim_hunk_clear();
        port::VM_PrepareInterpreter(&mut *s.vm, file.as_mut_ptr() as *mut vmHeader_t);
        s.vm.systemCall = Some(erring_syscall);
        let vm: *mut vm_t = &mut *s.vm;
        assert_eq!(port::prepared_holders(vm), 1, "held before the runs");
        for _ in 0..3 {
            let jumped =
                qcommon::abortframe::call_with_abortframe(std::ptr::addr_of_mut!(ESCAPE), run_erring, vm as *mut c_void);
            assert_eq!(jumped, 1, "the syscall left by the abort frame");
        }
        assert_eq!(port::prepared_holders(vm), 1, "held after three runs ended in an error");
    }
}
