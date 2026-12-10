//! `glstate_t` only, from `renderer/tr_local.h`.
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct glstate_t {
    pub currenttextures: [::core::ffi::c_int; 2usize],
    pub currenttmu: ::core::ffi::c_int,
    pub finishCalled: qboolean,
    pub texEnv: [::core::ffi::c_int; 2usize],
    pub faceCulling: ::core::ffi::c_int,
    pub glStateBits: ::core::ffi::c_ulong,
}
impl Default for glstate_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
