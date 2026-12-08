//! The shipped 1.32 QVM as a third participant (LOCKSTEP_QVM=1): the
//! interpreter of rust/qcommon (vm_interpreted.rs) running vm/qagame.qvm
//! from the paks, with the same host. Pointer arguments are VM data
//! offsets, which `mem` translates. Its gentity_t and gclient_t are the
//! QVM's (4-byte pointers), so only the syscall streams and the shared
//! entity / player states are compared with the native modules.
//!
//! The QVM also makes the math and memory traps (TRAP_MEMSET ...), which
//! sv_game.c answers; `trap` here does the same.

#![allow(dead_code, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void, CString};

use crate::host::{Host, Participant, A};
use crate::native::CallEnd;
use qcommon::sys::{vmHeader_t, vm_t};

extern "C" {
    fn AngleVectors(angles: *const f32, forward: *mut f32, right: *mut f32, up: *mut f32);
    fn PerpendicularVector(dst: *mut f32, src: *const f32);
    fn MatrixMultiply(in1: *mut [f32; 3], in2: *mut [f32; 3], out: *mut [f32; 3]);
}

/// sv_game.c's TRAP_* cases (the QVM's libc and libm through the engine).
pub unsafe fn trap(h: &mut Host, num: i32, args: *mut isize, rargs: &mut Vec<A>, out: &mut Vec<A>) -> isize {
    let a = |i: usize| *args.add(i);
    let f = |i: usize| f32::from_bits(*args.add(i) as u32);
    let m = |x: isize| h.part.mem(x);
    let fi = |x: f64| (x as f32).to_bits() as i32 as isize;
    match num {
        100 => {
            rargs.push(A::I(a(2) as i32));
            rargs.push(A::I(a(3) as i32));
            std::ptr::write_bytes(m(a(1)), a(2) as u8, a(3) as i32 as usize);
            0
        }
        101 => {
            rargs.push(A::I(a(3) as i32));
            std::ptr::copy(m(a(2)), m(a(1)), a(3) as i32 as usize);
            0
        }
        102 => {
            rargs.push(A::I(a(3) as i32));
            extern "C" {
                fn strncpy(d: *mut c_char, s: *const c_char, n: usize) -> *mut c_char;
            }
            strncpy(m(a(1)) as *mut c_char, m(a(2)) as *const c_char, a(3) as i32 as usize);
            a(1)
        }
        103 => {
            rargs.push(A::F(a(1) as u32));
            fi((f(1) as f64).sin())
        }
        104 => {
            rargs.push(A::F(a(1) as u32));
            fi((f(1) as f64).cos())
        }
        105 => {
            rargs.push(A::F(a(1) as u32));
            rargs.push(A::F(a(2) as u32));
            fi((f(1) as f64).atan2(f(2) as f64))
        }
        106 => {
            rargs.push(A::F(a(1) as u32));
            fi((f(1) as f64).sqrt())
        }
        107 => {
            MatrixMultiply(m(a(1)) as *mut [f32; 3], m(a(2)) as *mut [f32; 3], m(a(3)) as *mut [f32; 3]);
            0
        }
        108 => {
            let p = |x: isize| if x == 0 { std::ptr::null_mut() } else { m(x) as *mut f32 };
            AngleVectors(p(a(1)), p(a(2)), p(a(3)), p(a(4)));
            0
        }
        109 => {
            PerpendicularVector(m(a(1)) as *mut f32, m(a(2)) as *const f32);
            0
        }
        110 => {
            rargs.push(A::F(a(1) as u32));
            fi((f(1) as f64).floor())
        }
        111 => {
            rargs.push(A::F(a(1) as u32));
            fi((f(1) as f64).ceil())
        }
        _ => {
            let _ = out;
            0
        }
    }
}

/// The interpreted QVM.
pub struct Qvm {
    pub label: String,
    vm: Box<vm_t>,
    image: Vec<u8>,
    header: Vec<u8>,
    /// the jump table VM_PrepareInterpreter fills
    pointers: Vec<c_int>,
}

static mut QVM_CUR: *mut Qvm = std::ptr::null_mut();

unsafe extern "C" fn qvm_syscall(args: *mut isize) -> isize {
    // the interpreter hands over 32-bit values widened; the host reads
    // pointers through mem()
    crate::host::handler(args)
}

/// vmMain for q3rg_call: the interpreter, on the current QVM
unsafe extern "C" fn qvm_main(
    a0: c_int, a1: c_int, a2: c_int, a3: c_int, a4: c_int, a5: c_int, a6: c_int, a7: c_int, a8: c_int, a9: c_int,
    a10: c_int, a11: c_int, a12: c_int,
) -> isize {
    let mut args = [a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, 0, 0, 0];
    let q = &mut *QVM_CUR;
    qcommon::vm_interpreted::VM_CallInterpreted(&mut *q.vm, args.as_mut_ptr()) as isize
}

impl Qvm {
    /// Loads vm/qagame.qvm through the file system (the paks' latest).
    pub unsafe fn load(label: &str) -> Option<Qvm> {
        let name = CString::new("vm/qagame.qvm").unwrap();
        let mut buf: *mut c_void = std::ptr::null_mut();
        let len = qcommon::files::FS_ReadFile(name.as_ptr(), &mut buf);
        if len <= 0 || buf.is_null() {
            return None;
        }
        let file = std::slice::from_raw_parts(buf as *const u8, len as usize).to_vec();
        qcommon::files::FS_FreeFile(buf);
        let mut q = Qvm { label: label.to_string(), vm: Box::new(std::mem::zeroed()), image: Vec::new(), header: file, pointers: Vec::new() };
        q.prepare();
        Some(q)
    }

    /// VM_Create / VM_Restart for an interpreted VM: the data image from the
    /// file, the code prepared.
    unsafe fn prepare(&mut self) {
        let hdr = &*(self.header.as_ptr() as *const vmHeader_t);
        let data_length = hdr.dataLength + hdr.litLength + hdr.bssLength;
        // VM_LoadQVM: the image rounded up to a power of two; the program
        // stack is the top of it (q3asm reserved it in the bss)
        let stack = 0x10000usize;
        let mut total = 1usize;
        while total < data_length as usize {
            total <<= 1;
        }
        // (zeros past the image, as compare_vm's: a masked load near its
        // end, a block copy reading past it)
        self.image = vec![0u8; total + 256];
        let src = self.header.as_ptr().add(hdr.dataOffset as usize);
        std::ptr::copy_nonoverlapping(src, self.image.as_mut_ptr(), (hdr.dataLength + hdr.litLength) as usize);
        let vm = &mut *self.vm;
        *vm = std::mem::zeroed();
        vm.dataBase = self.image.as_mut_ptr();
        vm.dataMask = (total - 1) as c_int;
        vm.systemCall = Some(qvm_syscall);
        let n = std::ffi::CString::new("qagame").unwrap();
        let nb = n.as_bytes_with_nul();
        for (i, &b) in nb.iter().enumerate().take(vm.name.len() - 1) {
            vm.name[i] = b as c_char;
        }
        vm.programStack = total as c_int;
        vm.stackBottom = vm.programStack - stack as c_int;
        self.pointers = vec![0; hdr.instructionCount.max(0) as usize];
        vm.instructionPointers = self.pointers.as_mut_ptr();
        vm.instructionPointersLength = hdr.instructionCount * 4;
        vm.codeLength = hdr.codeLength;
        qcommon::vm_interpreted::VM_PrepareInterpreter(vm, self.header.as_mut_ptr() as *mut vmHeader_t);
    }
}

impl Participant for Qvm {
    fn label(&self) -> &str {
        &self.label
    }
    fn fresh(&mut self) {
        unsafe {
            // VM_Restart: the image again (the code stays prepared)
            let hdr = &*(self.header.as_ptr() as *const vmHeader_t);
            self.image.iter_mut().for_each(|b| *b = 0);
            let src = self.header.as_ptr().add(hdr.dataOffset as usize);
            std::ptr::copy_nonoverlapping(src, self.image.as_mut_ptr(), (hdr.dataLength + hdr.litLength) as usize);
            self.vm.programStack = self.vm.dataMask + 1;
        }
    }
    fn call(&mut self, args: &[c_int; 13]) -> CallEnd {
        unsafe {
            QVM_CUR = self as *mut Qvm;
            let mut ret: isize = 0;
            match q3ref_game::q3rg_call(qvm_main, args.as_ptr(), &mut ret) {
                0 => CallEnd::Returned(ret as i32 as isize),
                1 => {
                    // the interpreter's stack is left as it was: reset it
                    self.vm.programStack = self.vm.dataMask + 1;
                    CallEnd::Aborted
                }
                _ => panic!("nested too deep"),
            }
        }
    }
    fn mem(&self, a: isize) -> *mut u8 {
        unsafe { self.vm.dataBase.add((a as i32 & self.vm.dataMask) as usize) }
    }
    fn name_of(&self, a: isize) -> Option<String> {
        Some(format!("vm:{:#x}", a as i32))
    }
    fn ptr_size(&self) -> usize {
        4
    }
}
