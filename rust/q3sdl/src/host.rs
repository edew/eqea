//! quake3's platform: q3platform's Unix layer for the console, the clock,
//! files and the network, and SDL's devices (sdl_input.c's, sdl_glimp.c's
//! and sdl_snd.c's functions) and q3renderer's GetRefAPI on top. quake3
//! installs [`PLATFORM`].
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, CStr, CString};

use q3shared::modules::RefImport;
use q3types::{dma_t, netadr_t, qtime_t, sysEvent_t, vec3_t, RefExport};

use crate::{sdl_glimp, sdl_input, sdl_snd};

/// The Unix platform layer, SDL's input, window and sound, and q3renderer
pub struct Sdl;

pub static PLATFORM: Sdl = Sdl;

/// The base platform every non-device method goes to
static BASE: &q3platform::host::Unix = &q3platform::host::PLATFORM;

/// The methods that are the base platform's, as they are
macro_rules! forward {
    ($($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {
        $(fn $name(&self, $($arg: $ty),*) $(-> $ret)? { BASE.$name($($arg),*) })*
    };
}

impl qcommon::host::Platform for Sdl {
    forward! {
        print(msg: &CStr);
        error(msg: &CStr) -> !;
        quit() -> !;
        milliseconds() -> c_int;
        real_time() -> (c_int, qtime_t);
        get_event() -> sysEvent_t;
        init();
        default_install_path() -> CString;
        default_home_path() -> CString;
        list_files(directory: &CStr, extension: Option<&CStr>, filter: Option<&CStr>, wantsubs: bool) -> Vec<CString>;
        send_packet(data: &[u8], to: netadr_t);
        string_to_adr(s: &CStr) -> Option<netadr_t>;
        is_lan_address(adr: netadr_t) -> bool;
        show_ip();
        net_sleep(msec: c_int);
        snap_vector(v: &mut vec3_t);
        get_clipboard_data() -> Option<CString>;
    }

    fn in_init(&self) {
        sdl_input::IN_Init()
    }
    fn in_frame(&self) {
        sdl_input::IN_Frame()
    }
    fn in_shutdown(&self) {
        sdl_input::IN_Shutdown()
    }
    fn send_key_events(&self) {
        sdl_input::Sys_SendKeyEvents()
    }
    fn glimp_shutdown(&self) {
        sdl_glimp::GLimp_Shutdown()
    }
    fn snddma_init(&self, dma: &mut dma_t) -> bool {
        sdl_snd::SNDDMA_Init(dma)
    }
    fn snddma_get_dma_pos(&self) -> c_int {
        sdl_snd::SNDDMA_GetDMAPos()
    }
    fn snddma_shutdown(&self, dma: &mut dma_t) {
        sdl_snd::SNDDMA_Shutdown(dma)
    }
    fn snddma_begin_painting(&self) {
        sdl_snd::SNDDMA_BeginPainting()
    }
    fn snddma_submit(&self, dma: &dma_t) {
        sdl_snd::SNDDMA_Submit(dma)
    }
    fn get_ref_api(
        &self,
        api_version: c_int,
        rimp: &'static &'static dyn RefImport,
    ) -> Option<&'static dyn RefExport> {
        q3renderer::platform::set_platform(&RENDERER_PLATFORM);
        q3renderer::tr_init::GetRefAPI(api_version, rimp)
    }
}

/// What the renderer calls beyond refimport_t: the window and qcommon's
/// collision map
struct RendererPlatform;

static RENDERER_PLATFORM: &dyn q3renderer::platform::Platform = &RendererPlatform;

impl q3renderer::platform::Platform for RendererPlatform {
    fn cm_cluster_pvs(&self, cluster: c_int) -> Vec<u8> {
        qcommon::cm::test::CM_ClusterPVS(cluster)
    }
    fn glimp_init(&self, config: &mut q3types::glconfig_t) {
        sdl_glimp::GLimp_Init(config)
    }
    fn glimp_shutdown(&self) {
        sdl_glimp::GLimp_Shutdown()
    }
    fn glimp_end_frame(&self) {
        sdl_glimp::GLimp_EndFrame()
    }
    fn glimp_set_gamma(&self, red: &[u8; 256], green: &[u8; 256], blue: &[u8; 256]) {
        sdl_glimp::GLimp_SetGamma(red, green, blue)
    }
}
