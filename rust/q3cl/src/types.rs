//! The client's C types and constants. Everything that crosses a crate
//! boundary (q_shared.h, qcommon.h, client.h, snd_local.h, the module and
//! renderer interfaces, botlib.h ...) is q3types'; what is left here is
//! what the client's own .c files define for themselves (generated once
//! by bindgen, now hand-maintained), with the layout checks that compare each
//! struct's size and field offsets with what the C compiler gave them.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code)]
#![allow(clippy::all)]

pub use q3types::*;

/// bg_public.h's `pmtype_t` PM_INTERMISSION (cl_console.c reads
/// `cl.snap.ps.pm_type`); bg_public.h's other types are the modules'
pub const PM_INTERMISSION: ::std::ffi::c_uint = 5;

// ---- defined in cl_console.c

#[repr(C)]
pub struct console_t {
    pub initialized: qboolean,
    pub text: [::std::ffi::c_short; 32768usize],
    pub current: ::std::ffi::c_int,
    pub x: ::std::ffi::c_int,
    pub display: ::std::ffi::c_int,
    pub linewidth: ::std::ffi::c_int,
    pub totallines: ::std::ffi::c_int,
    pub xadjust: f32,
    pub displayFrac: f32,
    pub finalFrac: f32,
    pub vislines: ::std::ffi::c_int,
    pub times: [::std::ffi::c_int; 4usize],
    pub color: vec4_t,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of console_t"][::std::mem::size_of::<console_t>() - 65608usize];
    ["Alignment of console_t"][::std::mem::align_of::<console_t>() - 4usize];
    ["Offset of field: console_t::initialized"][::std::mem::offset_of!(console_t, initialized) - 0usize];
    ["Offset of field: console_t::text"][::std::mem::offset_of!(console_t, text) - 4usize];
    ["Offset of field: console_t::current"][::std::mem::offset_of!(console_t, current) - 65540usize];
    ["Offset of field: console_t::x"][::std::mem::offset_of!(console_t, x) - 65544usize];
    ["Offset of field: console_t::display"][::std::mem::offset_of!(console_t, display) - 65548usize];
    ["Offset of field: console_t::linewidth"][::std::mem::offset_of!(console_t, linewidth) - 65552usize];
    ["Offset of field: console_t::totallines"][::std::mem::offset_of!(console_t, totallines) - 65556usize];
    ["Offset of field: console_t::xadjust"][::std::mem::offset_of!(console_t, xadjust) - 65560usize];
    ["Offset of field: console_t::displayFrac"][::std::mem::offset_of!(console_t, displayFrac) - 65564usize];
    ["Offset of field: console_t::finalFrac"][::std::mem::offset_of!(console_t, finalFrac) - 65568usize];
    ["Offset of field: console_t::vislines"][::std::mem::offset_of!(console_t, vislines) - 65572usize];
    ["Offset of field: console_t::times"][::std::mem::offset_of!(console_t, times) - 65576usize];
    ["Offset of field: console_t::color"][::std::mem::offset_of!(console_t, color) - 65592usize];
};
impl Default for console_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}

// ---- defined in cl_keys.c

#[repr(C)]
#[derive(Copy, Clone)]
pub struct keyname_t {
    pub name: *mut ::std::ffi::c_char,
    pub keynum: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of keyname_t"][::std::mem::size_of::<keyname_t>() - 16usize];
    ["Alignment of keyname_t"][::std::mem::align_of::<keyname_t>() - 8usize];
    ["Offset of field: keyname_t::name"][::std::mem::offset_of!(keyname_t, name) - 0usize];
    ["Offset of field: keyname_t::keynum"][::std::mem::offset_of!(keyname_t, keynum) - 8usize];
};
impl Default for keyname_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}

// ---- defined in cl_scrn.c

#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct graphsamp_t {
    pub value: f32,
    pub color: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of graphsamp_t"][::std::mem::size_of::<graphsamp_t>() - 8usize];
    ["Alignment of graphsamp_t"][::std::mem::align_of::<graphsamp_t>() - 4usize];
    ["Offset of field: graphsamp_t::value"][::std::mem::offset_of!(graphsamp_t, value) - 0usize];
    ["Offset of field: graphsamp_t::color"][::std::mem::offset_of!(graphsamp_t, color) - 4usize];
};

// ---- defined in cl_main.c

#[repr(C)]
pub struct serverStatus_s {
    pub string: [::std::ffi::c_char; 8192usize],
    pub address: netadr_t,
    pub time: ::std::ffi::c_int,
    pub startTime: ::std::ffi::c_int,
    pub pending: qboolean,
    pub print: qboolean,
    pub retrieved: qboolean,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of serverStatus_s"][::std::mem::size_of::<serverStatus_s>() - 8232usize];
    ["Alignment of serverStatus_s"][::std::mem::align_of::<serverStatus_s>() - 4usize];
    ["Offset of field: serverStatus_s::string"][::std::mem::offset_of!(serverStatus_s, string) - 0usize];
    ["Offset of field: serverStatus_s::address"][::std::mem::offset_of!(serverStatus_s, address) - 8192usize];
    ["Offset of field: serverStatus_s::time"][::std::mem::offset_of!(serverStatus_s, time) - 8212usize];
    ["Offset of field: serverStatus_s::startTime"][::std::mem::offset_of!(serverStatus_s, startTime) - 8216usize];
    ["Offset of field: serverStatus_s::pending"][::std::mem::offset_of!(serverStatus_s, pending) - 8220usize];
    ["Offset of field: serverStatus_s::print"][::std::mem::offset_of!(serverStatus_s, print) - 8224usize];
    ["Offset of field: serverStatus_s::retrieved"][::std::mem::offset_of!(serverStatus_s, retrieved) - 8228usize];
};
impl Default for serverStatus_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type serverStatus_t = serverStatus_s;

// ---- snd_local.h's sound types, which only the client's sound code uses.
// Their links are indices: a chunk is its index in the chunk pool
// (SndMem::buffer), a sound its index in s_knownSfx.

#[repr(C)]
#[derive(Copy, Clone)]
pub struct sndBuffer {
    pub sndChunk: [::std::ffi::c_short; 1024usize],
    /// the sound's next chunk
    pub next: q3shared::index::Idx,
    pub size: ::std::ffi::c_int,
    pub adpcm: adpcm_state_t,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct sfx_t {
    /// the first chunk
    pub soundData: q3shared::index::Idx,
    pub defaultSound: qboolean,
    pub inMemory: qboolean,
    pub soundCompressed: qboolean,
    pub soundCompressionMethod: ::std::ffi::c_int,
    pub soundLength: ::std::ffi::c_int,
    pub soundName: [::std::ffi::c_char; 64usize],
    pub lastTimeUsed: ::std::ffi::c_int,
    /// the next sound in its sfxHash chain
    pub next: q3shared::index::Idx,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct loopSound_t {
    pub origin: vec3_t,
    pub velocity: vec3_t,
    pub sfx: q3shared::index::Idx,
    pub mergeFrame: ::std::ffi::c_int,
    pub active: qboolean,
    pub kill: qboolean,
    pub doppler: qboolean,
    pub dopplerScale: f32,
    pub oldDopplerScale: f32,
    pub framenum: ::std::ffi::c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct channel_t {
    pub allocTime: ::std::ffi::c_int,
    pub startSample: ::std::ffi::c_int,
    pub entnum: ::std::ffi::c_int,
    pub entchannel: ::std::ffi::c_int,
    pub leftvol: ::std::ffi::c_int,
    pub rightvol: ::std::ffi::c_int,
    pub master_vol: ::std::ffi::c_int,
    pub dopplerScale: f32,
    pub oldDopplerScale: f32,
    pub origin: vec3_t,
    pub fixed_origin: qboolean,
    /// the sound playing (none: the channel is free)
    pub thesfx: q3shared::index::Idx,
    pub doppler: qboolean,
}
