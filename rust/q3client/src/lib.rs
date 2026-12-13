//! The quake3 client: [`run`], which installs the it installs for qcommon (q3host's traits): the Unix platform layer,
//! q3cl's client, q3sv's server, SDL's devices and q3renderer; and the game
//! modules it links (q3game, q3cgame, q3ui and their missionpack crates).
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]
#![deny(unused_must_use)]

use std::ffi::c_int;

use q3host::{Host, NativeModule, RefImport, Renderer};
use qcommon::sys::RefExport;

/// Runs the game with the process's arguments: installs this executable's
/// host and modules, then unix_main.c's main() (q3platform's sys_main).
pub fn run() -> ! {
    q3host::install(&HOST);
    q3host::install_modules(&MODULES);
    // the engine's state is this value's, lent to the thread for the run
    q3core::engine::Engine::new().run(|| q3platform::unix_main::sys_main())
}

/// The game modules VM_Create runs for `vm_game`, `vm_cgame`, `vm_ui` 0:
/// linked in, where id dlopened baseq3/ and missionpack/*x86_64.so
static MODULES: [NativeModule; 6] = [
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
    fn get_ref_api(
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
    fn cm_cluster_pvs(&self, cluster: c_int) -> Vec<u8> {
        qcommon::cm::test::CM_ClusterPVS(cluster)
    }
    fn glimp_init(&self, config: &mut qcommon::sys::glconfig_t) {
        q3sdl::sdl_glimp::GLimp_Init(config)
    }
    fn glimp_shutdown(&self) {
        q3sdl::sdl_glimp::GLimp_Shutdown()
    }
    fn glimp_end_frame(&self) {
        q3sdl::sdl_glimp::GLimp_EndFrame()
    }
    fn glimp_set_gamma(&self, red: &[u8; 256], green: &[u8; 256], blue: &[u8; 256]) {
        q3sdl::sdl_glimp::GLimp_SetGamma(red, green, blue)
    }
}
