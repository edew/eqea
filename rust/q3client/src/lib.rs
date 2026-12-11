//! The quake3 client: [`run`], which installs the it installs for qcommon (q3host's traits): the Unix platform layer,
//! q3cl's client, q3sv's server, SDL's devices and q3renderer; and the game
//! modules it links (q3game, q3cgame, q3ui and their missionpack crates).
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![deny(unused_must_use)]

use std::ffi::{c_char, c_int};

use qcommon::host::{Host, Renderer};
use qcommon::sys::{RefExport, RefImport};

/// Runs the game with the process's arguments: installs this executable's
/// host and modules, then unix_main.c's main() (q3platform's sys_main).
pub fn run() -> i32 {
    // sys_main keeps argv for the life of the process
    let args: Vec<_> = std::env::args_os()
        .map(|a| std::ffi::CString::new(std::os::unix::ffi::OsStringExt::into_vec(a)).unwrap().into_raw())
        .chain(std::iter::once(std::ptr::null_mut()))
        .collect();
    let argc = (args.len() - 1) as c_int;
    let argv: &mut [*mut c_char] = args.leak();
    qcommon::host::install(&HOST);
    qcommon::host::install_modules(&MODULES);
    unsafe { q3platform::unix_main::sys_main(argc, argv.as_mut_ptr()) }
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
    engine: &qcommon::host::ENGINE,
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
    unsafe fn get_ref_api(
        &self,
        api_version: c_int,
        rimp: &'static &'static dyn RefImport,
    ) -> Option<&'static dyn RefExport> {
        q3renderer::platform::set_platform(&RENDERER_PLATFORM);
        q3renderer::tr_init::GetRefAPI(api_version, rimp)
    }
}

/// What the renderer calls beyond refimport_t: q3sdl's window and
/// qcommon's collision map
struct RendererPlatform;

static RENDERER_PLATFORM: &dyn q3renderer::platform::Platform = &RendererPlatform;

impl q3renderer::platform::Platform for RendererPlatform {
    unsafe fn cm_cluster_pvs(&self, cluster: c_int) -> *mut u8 {
        qcommon::cm::test::CM_ClusterPVS(cluster)
    }
    unsafe fn glimp_init(&self) {
        q3sdl::sdl_glimp::GLimp_Init()
    }
    unsafe fn glimp_shutdown(&self) {
        q3sdl::sdl_glimp::GLimp_Shutdown()
    }
    unsafe fn glimp_end_frame(&self) {
        q3sdl::sdl_glimp::GLimp_EndFrame()
    }
    unsafe fn glimp_set_gamma(&self, red: *mut u8, green: *mut u8, blue: *mut u8) {
        q3sdl::sdl_glimp::GLimp_SetGamma(red, green, blue)
    }
}
