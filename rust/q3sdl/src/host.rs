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

impl q3host::Platform for Sdl {
    fn print(&self, msg: &CStr) {
        BASE.print(msg)
    }
    fn error(&self, msg: &CStr) -> ! {
        BASE.error(msg)
    }
    fn quit(&self) -> ! {
        BASE.quit()
    }
    fn milliseconds(&self) -> c_int {
        BASE.milliseconds()
    }
    fn real_time(&self) -> (c_int, qtime_t) {
        BASE.real_time()
    }
    fn get_event(&self) -> sysEvent_t {
        BASE.get_event()
    }
    fn init(&self) {
        BASE.init()
    }
    fn default_install_path(&self) -> CString {
        BASE.default_install_path()
    }
    fn default_home_path(&self) -> CString {
        BASE.default_home_path()
    }
    fn list_files(&self, directory: &CStr, extension: Option<&CStr>, filter: Option<&CStr>, wantsubs: bool) -> Vec<CString> {
        BASE.list_files(directory, extension, filter, wantsubs)
    }
    fn send_packet(&self, data: &[u8], to: netadr_t) {
        BASE.send_packet(data, to)
    }
    fn string_to_adr(&self, s: &CStr) -> Option<netadr_t> {
        BASE.string_to_adr(s)
    }
    fn is_lan_address(&self, adr: netadr_t) -> bool {
        BASE.is_lan_address(adr)
    }
    fn show_ip(&self) {
        BASE.show_ip()
    }
    fn net_sleep(&self, msec: c_int) {
        BASE.net_sleep(msec)
    }
    fn snap_vector(&self, v: &mut vec3_t) {
        BASE.snap_vector(v)
    }
    fn get_clipboard_data(&self) -> Option<CString> {
        BASE.get_clipboard_data()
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
