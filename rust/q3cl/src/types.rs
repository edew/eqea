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
    ["Offset of field: console_t::initialized"]
        [::std::mem::offset_of!(console_t, initialized) - 0usize];
    ["Offset of field: console_t::text"][::std::mem::offset_of!(console_t, text) - 4usize];
    ["Offset of field: console_t::current"]
        [::std::mem::offset_of!(console_t, current) - 65540usize];
    ["Offset of field: console_t::x"][::std::mem::offset_of!(console_t, x) - 65544usize];
    ["Offset of field: console_t::display"]
        [::std::mem::offset_of!(console_t, display) - 65548usize];
    ["Offset of field: console_t::linewidth"]
        [::std::mem::offset_of!(console_t, linewidth) - 65552usize];
    ["Offset of field: console_t::totallines"]
        [::std::mem::offset_of!(console_t, totallines) - 65556usize];
    ["Offset of field: console_t::xadjust"]
        [::std::mem::offset_of!(console_t, xadjust) - 65560usize];
    ["Offset of field: console_t::displayFrac"]
        [::std::mem::offset_of!(console_t, displayFrac) - 65564usize];
    ["Offset of field: console_t::finalFrac"]
        [::std::mem::offset_of!(console_t, finalFrac) - 65568usize];
    ["Offset of field: console_t::vislines"]
        [::std::mem::offset_of!(console_t, vislines) - 65572usize];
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

// ---- defined in cl_cin.c

#[repr(C)]
pub struct cinematics_t {
    pub linbuf: [byte; 2097152usize],
    pub file: [byte; 65536usize],
    pub sqrTable: [::std::ffi::c_short; 256usize],
    pub mcomp: [::std::ffi::c_uint; 256usize],
    pub qStatus: [[*mut byte; 32768usize]; 2usize],
    pub oldXOff: ::std::ffi::c_long,
    pub oldYOff: ::std::ffi::c_long,
    pub oldysize: ::std::ffi::c_long,
    pub oldxsize: ::std::ffi::c_long,
    pub currentHandle: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of cinematics_t"][::std::mem::size_of::<cinematics_t>() - 2688552usize];
    ["Alignment of cinematics_t"][::std::mem::align_of::<cinematics_t>() - 8usize];
    ["Offset of field: cinematics_t::linbuf"]
        [::std::mem::offset_of!(cinematics_t, linbuf) - 0usize];
    ["Offset of field: cinematics_t::file"]
        [::std::mem::offset_of!(cinematics_t, file) - 2097152usize];
    ["Offset of field: cinematics_t::sqrTable"]
        [::std::mem::offset_of!(cinematics_t, sqrTable) - 2162688usize];
    ["Offset of field: cinematics_t::mcomp"]
        [::std::mem::offset_of!(cinematics_t, mcomp) - 2163200usize];
    ["Offset of field: cinematics_t::qStatus"]
        [::std::mem::offset_of!(cinematics_t, qStatus) - 2164224usize];
    ["Offset of field: cinematics_t::oldXOff"]
        [::std::mem::offset_of!(cinematics_t, oldXOff) - 2688512usize];
    ["Offset of field: cinematics_t::oldYOff"]
        [::std::mem::offset_of!(cinematics_t, oldYOff) - 2688520usize];
    ["Offset of field: cinematics_t::oldysize"]
        [::std::mem::offset_of!(cinematics_t, oldysize) - 2688528usize];
    ["Offset of field: cinematics_t::oldxsize"]
        [::std::mem::offset_of!(cinematics_t, oldxsize) - 2688536usize];
    ["Offset of field: cinematics_t::currentHandle"]
        [::std::mem::offset_of!(cinematics_t, currentHandle) - 2688544usize];
};
impl Default for cinematics_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
pub struct cin_cache {
    pub fileName: [::std::ffi::c_char; 4096usize],
    pub CIN_WIDTH: ::std::ffi::c_int,
    pub CIN_HEIGHT: ::std::ffi::c_int,
    pub xpos: ::std::ffi::c_int,
    pub ypos: ::std::ffi::c_int,
    pub width: ::std::ffi::c_int,
    pub height: ::std::ffi::c_int,
    pub looping: qboolean,
    pub holdAtEnd: qboolean,
    pub dirty: qboolean,
    pub alterGameState: qboolean,
    pub silent: qboolean,
    pub shader: qboolean,
    pub iFile: fileHandle_t,
    pub status: e_status,
    pub startTime: ::std::ffi::c_uint,
    pub lastTime: ::std::ffi::c_uint,
    pub tfps: ::std::ffi::c_long,
    pub RoQPlayed: ::std::ffi::c_long,
    pub ROQSize: ::std::ffi::c_long,
    pub RoQFrameSize: ::std::ffi::c_uint,
    pub onQuad: ::std::ffi::c_long,
    pub numQuads: ::std::ffi::c_long,
    pub samplesPerLine: ::std::ffi::c_long,
    pub roq_id: ::std::ffi::c_uint,
    pub screenDelta: ::std::ffi::c_long,
    pub VQ0: ::std::option::Option<
        unsafe extern "C" fn(status: *mut byte, qdata: *mut ::std::ffi::c_void),
    >,
    pub VQ1: ::std::option::Option<
        unsafe extern "C" fn(status: *mut byte, qdata: *mut ::std::ffi::c_void),
    >,
    pub VQNormal: ::std::option::Option<
        unsafe extern "C" fn(status: *mut byte, qdata: *mut ::std::ffi::c_void),
    >,
    pub VQBuffer: ::std::option::Option<
        unsafe extern "C" fn(status: *mut byte, qdata: *mut ::std::ffi::c_void),
    >,
    pub samplesPerPixel: ::std::ffi::c_long,
    pub gray: *mut byte,
    pub xsize: ::std::ffi::c_uint,
    pub ysize: ::std::ffi::c_uint,
    pub maxsize: ::std::ffi::c_uint,
    pub minsize: ::std::ffi::c_uint,
    pub half: qboolean,
    pub smootheddouble: qboolean,
    pub inMemory: qboolean,
    pub normalBuffer0: ::std::ffi::c_long,
    pub roq_flags: ::std::ffi::c_long,
    pub roqF0: ::std::ffi::c_long,
    pub roqF1: ::std::ffi::c_long,
    pub t: [::std::ffi::c_long; 2usize],
    pub roqFPS: ::std::ffi::c_long,
    pub playonwalls: ::std::ffi::c_int,
    pub buf: *mut byte,
    pub drawX: ::std::ffi::c_long,
    pub drawY: ::std::ffi::c_long,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of cin_cache"][::std::mem::size_of::<cin_cache>() - 4400usize];
    ["Alignment of cin_cache"][::std::mem::align_of::<cin_cache>() - 8usize];
    ["Offset of field: cin_cache::fileName"][::std::mem::offset_of!(cin_cache, fileName) - 0usize];
    ["Offset of field: cin_cache::CIN_WIDTH"]
        [::std::mem::offset_of!(cin_cache, CIN_WIDTH) - 4096usize];
    ["Offset of field: cin_cache::CIN_HEIGHT"]
        [::std::mem::offset_of!(cin_cache, CIN_HEIGHT) - 4100usize];
    ["Offset of field: cin_cache::xpos"][::std::mem::offset_of!(cin_cache, xpos) - 4104usize];
    ["Offset of field: cin_cache::ypos"][::std::mem::offset_of!(cin_cache, ypos) - 4108usize];
    ["Offset of field: cin_cache::width"][::std::mem::offset_of!(cin_cache, width) - 4112usize];
    ["Offset of field: cin_cache::height"][::std::mem::offset_of!(cin_cache, height) - 4116usize];
    ["Offset of field: cin_cache::looping"][::std::mem::offset_of!(cin_cache, looping) - 4120usize];
    ["Offset of field: cin_cache::holdAtEnd"]
        [::std::mem::offset_of!(cin_cache, holdAtEnd) - 4124usize];
    ["Offset of field: cin_cache::dirty"][::std::mem::offset_of!(cin_cache, dirty) - 4128usize];
    ["Offset of field: cin_cache::alterGameState"]
        [::std::mem::offset_of!(cin_cache, alterGameState) - 4132usize];
    ["Offset of field: cin_cache::silent"][::std::mem::offset_of!(cin_cache, silent) - 4136usize];
    ["Offset of field: cin_cache::shader"][::std::mem::offset_of!(cin_cache, shader) - 4140usize];
    ["Offset of field: cin_cache::iFile"][::std::mem::offset_of!(cin_cache, iFile) - 4144usize];
    ["Offset of field: cin_cache::status"][::std::mem::offset_of!(cin_cache, status) - 4148usize];
    ["Offset of field: cin_cache::startTime"]
        [::std::mem::offset_of!(cin_cache, startTime) - 4152usize];
    ["Offset of field: cin_cache::lastTime"]
        [::std::mem::offset_of!(cin_cache, lastTime) - 4156usize];
    ["Offset of field: cin_cache::tfps"][::std::mem::offset_of!(cin_cache, tfps) - 4160usize];
    ["Offset of field: cin_cache::RoQPlayed"]
        [::std::mem::offset_of!(cin_cache, RoQPlayed) - 4168usize];
    ["Offset of field: cin_cache::ROQSize"][::std::mem::offset_of!(cin_cache, ROQSize) - 4176usize];
    ["Offset of field: cin_cache::RoQFrameSize"]
        [::std::mem::offset_of!(cin_cache, RoQFrameSize) - 4184usize];
    ["Offset of field: cin_cache::onQuad"][::std::mem::offset_of!(cin_cache, onQuad) - 4192usize];
    ["Offset of field: cin_cache::numQuads"]
        [::std::mem::offset_of!(cin_cache, numQuads) - 4200usize];
    ["Offset of field: cin_cache::samplesPerLine"]
        [::std::mem::offset_of!(cin_cache, samplesPerLine) - 4208usize];
    ["Offset of field: cin_cache::roq_id"][::std::mem::offset_of!(cin_cache, roq_id) - 4216usize];
    ["Offset of field: cin_cache::screenDelta"]
        [::std::mem::offset_of!(cin_cache, screenDelta) - 4224usize];
    ["Offset of field: cin_cache::VQ0"][::std::mem::offset_of!(cin_cache, VQ0) - 4232usize];
    ["Offset of field: cin_cache::VQ1"][::std::mem::offset_of!(cin_cache, VQ1) - 4240usize];
    ["Offset of field: cin_cache::VQNormal"]
        [::std::mem::offset_of!(cin_cache, VQNormal) - 4248usize];
    ["Offset of field: cin_cache::VQBuffer"]
        [::std::mem::offset_of!(cin_cache, VQBuffer) - 4256usize];
    ["Offset of field: cin_cache::samplesPerPixel"]
        [::std::mem::offset_of!(cin_cache, samplesPerPixel) - 4264usize];
    ["Offset of field: cin_cache::gray"][::std::mem::offset_of!(cin_cache, gray) - 4272usize];
    ["Offset of field: cin_cache::xsize"][::std::mem::offset_of!(cin_cache, xsize) - 4280usize];
    ["Offset of field: cin_cache::ysize"][::std::mem::offset_of!(cin_cache, ysize) - 4284usize];
    ["Offset of field: cin_cache::maxsize"][::std::mem::offset_of!(cin_cache, maxsize) - 4288usize];
    ["Offset of field: cin_cache::minsize"][::std::mem::offset_of!(cin_cache, minsize) - 4292usize];
    ["Offset of field: cin_cache::half"][::std::mem::offset_of!(cin_cache, half) - 4296usize];
    ["Offset of field: cin_cache::smootheddouble"]
        [::std::mem::offset_of!(cin_cache, smootheddouble) - 4300usize];
    ["Offset of field: cin_cache::inMemory"]
        [::std::mem::offset_of!(cin_cache, inMemory) - 4304usize];
    ["Offset of field: cin_cache::normalBuffer0"]
        [::std::mem::offset_of!(cin_cache, normalBuffer0) - 4312usize];
    ["Offset of field: cin_cache::roq_flags"]
        [::std::mem::offset_of!(cin_cache, roq_flags) - 4320usize];
    ["Offset of field: cin_cache::roqF0"][::std::mem::offset_of!(cin_cache, roqF0) - 4328usize];
    ["Offset of field: cin_cache::roqF1"][::std::mem::offset_of!(cin_cache, roqF1) - 4336usize];
    ["Offset of field: cin_cache::t"][::std::mem::offset_of!(cin_cache, t) - 4344usize];
    ["Offset of field: cin_cache::roqFPS"][::std::mem::offset_of!(cin_cache, roqFPS) - 4360usize];
    ["Offset of field: cin_cache::playonwalls"]
        [::std::mem::offset_of!(cin_cache, playonwalls) - 4368usize];
    ["Offset of field: cin_cache::buf"][::std::mem::offset_of!(cin_cache, buf) - 4376usize];
    ["Offset of field: cin_cache::drawX"][::std::mem::offset_of!(cin_cache, drawX) - 4384usize];
    ["Offset of field: cin_cache::drawY"][::std::mem::offset_of!(cin_cache, drawY) - 4392usize];
};
impl Default for cin_cache {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}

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
    ["Offset of field: serverStatus_s::string"]
        [::std::mem::offset_of!(serverStatus_s, string) - 0usize];
    ["Offset of field: serverStatus_s::address"]
        [::std::mem::offset_of!(serverStatus_s, address) - 8192usize];
    ["Offset of field: serverStatus_s::time"]
        [::std::mem::offset_of!(serverStatus_s, time) - 8212usize];
    ["Offset of field: serverStatus_s::startTime"]
        [::std::mem::offset_of!(serverStatus_s, startTime) - 8216usize];
    ["Offset of field: serverStatus_s::pending"]
        [::std::mem::offset_of!(serverStatus_s, pending) - 8220usize];
    ["Offset of field: serverStatus_s::print"]
        [::std::mem::offset_of!(serverStatus_s, print) - 8224usize];
    ["Offset of field: serverStatus_s::retrieved"]
        [::std::mem::offset_of!(serverStatus_s, retrieved) - 8228usize];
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
