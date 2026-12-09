//! The quake3 client's Rust code in one static library: main(), and the
//! host it installs for qcommon (q3host's traits): the Unix platform layer,
//! q3cl's client, q3sv's server, SDL's devices and q3renderer; and the game
//! modules it links (q3game, q3cgame, q3ui and their missionpack crates).
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use std::ffi::{c_char, c_int};

use qcommon::host::{Host, Renderer};
use qcommon::sys::{glconfig_t, refexport_t, refimport_t};

/// unix_main.c's main() (q3platform's sys_main): the executable's entry
/// point (the bin is `#![no_main]`). Here
/// rather than in q3platform, so that a test binary that links q3platform
/// (and gets a main from the test harness) never has two.
#[no_mangle]
pub unsafe extern "C" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    qcommon::host::install(&HOST);
    qcommon::host::install_modules(&MODULES);
    q3platform::unix_main::sys_main(argc, argv)
}

/// The game modules VM_Create runs for `vm_game`, `vm_cgame`, `vm_ui` 0:
/// linked in, where id dlopened baseq3/ and missionpack/*x86_64.so
static MODULES: [q3platform::modules::NativeModule; 6] = [
    q3platform::native_module!("qagame", "baseq3", q3game),
    q3platform::native_module!("qagame", "missionpack", q3game_mp),
    q3platform::native_module!("cgame", "baseq3", q3cgame),
    q3platform::native_module!("cgame", "missionpack", q3cgame_mp),
    q3platform::native_module!("ui", "baseq3", q3ui),
    q3platform::native_module!("ui", "missionpack", q3ui_mp),
];

/// What qcommon, the client and the server call upward in quake3
static HOST: Host = Host {
    platform: &q3platform::host::PLATFORM,
    client: &q3cl::host::CLIENT,
    server: &q3sv::host::SERVER,
    devices: &q3sdl::host::DEVICES,
    renderer: Some(&RENDERER),
};

/// q3renderer as the client loads it
struct Vulkan;

static RENDERER: Vulkan = Vulkan;

impl Renderer for Vulkan {
    unsafe fn get_ref_api(&self, api_version: c_int, rimp: *mut refimport_t) -> *mut refexport_t {
        q3renderer::tr_init::GetRefAPI(api_version, rimp)
    }
    unsafe fn glconfig(&self) -> *mut glconfig_t {
        std::ptr::addr_of_mut!(q3renderer::tr_init::glConfig)
    }
}
