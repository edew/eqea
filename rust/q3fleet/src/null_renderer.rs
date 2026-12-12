//! The renderer a headless client loads: it draws nothing and answers the
//! cgame and the ui what they need to run (handles that are not zero, the
//! map's entity string, empty tags).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::cell::RefCell;
use std::ffi::{c_char, c_int, CStr};

use q3host::{RefImport, Renderer};
use q3types::*;
use q3zero::Zeroed;

/// What `get_ref_api` returns
struct Null;

static NULL: Null = Null;

/// The null renderer, as q3host's `Renderer`
pub struct NullRenderer;

pub static RENDERER: NullRenderer = NullRenderer;

impl Renderer for NullRenderer {
    fn get_ref_api(
        &self,
        _api_version: c_int,
        _rimp: &'static &'static dyn RefImport,
    ) -> Option<&'static dyn RefExport> {
        Some(&NULL)
    }
}

thread_local! {
    /// the last handle given out, per engine
    static HANDLES: std::cell::Cell<c_int> = const { std::cell::Cell::new(0) };
    /// the map's entity string and how far GetEntityToken has read
    static ENTITIES: RefCell<(Vec<c_char>, usize)> = const { RefCell::new((Vec::new(), 0)) };
}

fn handle() -> qhandle_t {
    HANDLES.with(|h| {
        h.set(h.get() + 1);
        h.get()
    })
}

impl RefExport for Null {
    fn Shutdown(&self, _destroy_window: qboolean) {}
    fn BeginRegistration(&self, config: &mut glconfig_t) {
        *config = glconfig_t::ZERO;
        config.vidWidth = 640;
        config.vidHeight = 480;
        config.windowAspect = 640.0 / 480.0;
        config.colorBits = 32;
        config.depthBits = 24;
    }
    fn RegisterModel(&self, _name: &CStr) -> qhandle_t {
        handle()
    }
    fn RegisterSkin(&self, _name: &CStr) -> qhandle_t {
        handle()
    }
    fn RegisterShader(&self, _name: &CStr) -> qhandle_t {
        handle()
    }
    fn RegisterShaderNoMip(&self, _name: &CStr) -> qhandle_t {
        handle()
    }
    fn LoadWorld(&self, _name: &CStr) {
        let s = qcommon::cm::load::CM_EntityString();
        ENTITIES.with_borrow_mut(|e| *e = (q3core::cstr_raw::chars(&s), 0));
    }
    fn EndRegistration(&self) {}
    fn ClearScene(&self) {}
    fn AddRefEntityToScene(&self, _re: &refEntity_t) {}
    fn AddPolyToScene(&self, _shader: qhandle_t, _verts: &[polyVert_t], _num: c_int) {}
    fn LightForPoint(&self, _p: &mut vec3_t, _a: &mut vec3_t, _d: &mut vec3_t, _l: &mut vec3_t) -> c_int {
        0
    }
    fn AddLightToScene(&self, _org: &vec3_t, _intensity: f32, _r: f32, _g: f32, _b: f32) {}
    fn AddAdditiveLightToScene(&self, _org: &vec3_t, _intensity: f32, _r: f32, _g: f32, _b: f32) {}
    fn RenderScene(&self, _fd: &refdef_t) {}
    fn SetColor(&self, _rgba: Option<&vec4_t>) {}
    fn DrawStretchPic(&self, _x: f32, _y: f32, _w: f32, _h: f32, _s1: f32, _t1: f32, _s2: f32, _t2: f32, _s: qhandle_t) {}
    fn DrawStretchRaw(&self, _x: c_int, _y: c_int, _w: c_int, _h: c_int, _c: c_int, _r: c_int, _d: &[byte], _cl: c_int, _dirty: qboolean) {}
    fn UploadCinematic(&self, _w: c_int, _h: c_int, _c: c_int, _r: c_int, _d: &[byte], _cl: c_int, _dirty: qboolean) {}
    fn BeginFrame(&self, _stereo: stereoFrame_t) {}
    fn EndFrame(&self, front: Option<&mut c_int>, back: Option<&mut c_int>) {
        if let Some(f) = front {
            *f = 0;
        }
        if let Some(b) = back {
            *b = 0;
        }
    }
    fn MarkFragments(&self, _p: &[vec3_t], _proj: &vec3_t, _pb: &mut [vec3_t], _fb: &mut [markFragment_t]) -> c_int {
        0
    }
    fn LerpTag(&self, tag: &mut orientation_t, _m: qhandle_t, _s: c_int, _e: c_int, _f: f32, _name: &CStr) -> c_int {
        *tag = orientation_t::ZERO;
        tag.axis = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        0
    }
    fn ModelBounds(&self, _m: qhandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) {
        *mins = [0.0; 3];
        *maxs = [0.0; 3];
    }
    fn RegisterFont(&self, _name: &CStr, _size: c_int, font: &mut fontInfo_t) {
        *font = fontInfo_t::ZERO;
    }
    fn RemapShader(&self, _old: &CStr, _new: &CStr, _offset: Option<&CStr>) {}
    fn GetEntityToken(&self, buffer: &mut [c_char]) -> qboolean {
        ENTITIES.with_borrow_mut(|(text, at)| {
            let mut cursor = text.get(*at..);
            let token = q3shared::q_shared::COM_Parse(&mut cursor);
            *at = cursor.map_or(text.len(), |c| text.len() - c.len());
            q3shared::q_shared::Q_strncpyz(buffer, &token);
            (!token.is_empty()) as qboolean
        })
    }
    fn inPVS(&self, _p1: &vec3_t, _p2: &vec3_t) -> qboolean {
        1
    }
}
