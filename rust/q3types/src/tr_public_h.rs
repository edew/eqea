//! the types and constants of `renderer/tr_public.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;
use core::ffi::{c_char, c_int, CStr};

pub const REF_API_VERSION: i32 = 8;
/// What the renderer gives the client (tr_public.h's refexport_t, from
/// GetRefAPI): its entry points, as a Rust trait.
pub trait RefExport: Sync {
    fn Shutdown(&self, destroyWindow: qboolean);
    fn BeginRegistration(&self, config: &mut glconfig_t);
    fn RegisterModel(&self, name: &CStr) -> qhandle_t;
    fn RegisterSkin(&self, name: &CStr) -> qhandle_t;
    fn RegisterShader(&self, name: &CStr) -> qhandle_t;
    fn RegisterShaderNoMip(&self, name: &CStr) -> qhandle_t;
    fn LoadWorld(&self, name: &CStr);
    fn EndRegistration(&self);
    fn ClearScene(&self);
    fn AddRefEntityToScene(&self, re: &refEntity_t);
    fn AddPolyToScene(&self, hShader: qhandle_t, verts: &[polyVert_t], num: c_int);
    fn LightForPoint(
        &self,
        point: &mut vec3_t,
        ambientLight: &mut vec3_t,
        directedLight: &mut vec3_t,
        lightDir: &mut vec3_t,
    ) -> c_int;
    fn AddLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32);
    fn AddAdditiveLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32);
    fn RenderScene(&self, fd: &refdef_t);
    fn SetColor(&self, rgba: Option<&vec4_t>);
    fn DrawStretchPic(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        s1: f32,
        t1: f32,
        s2: f32,
        t2: f32,
        hShader: qhandle_t,
    );
    fn DrawStretchRaw(
        &self,
        x: c_int,
        y: c_int,
        w: c_int,
        h: c_int,
        cols: c_int,
        rows: c_int,
        data: &[byte],
        client: c_int,
        dirty: qboolean,
    );
    fn UploadCinematic(
        &self,
        w: c_int,
        h: c_int,
        cols: c_int,
        rows: c_int,
        data: &[byte],
        client: c_int,
        dirty: qboolean,
    );
    fn BeginFrame(&self, stereoFrame: stereoFrame_t);
    fn EndFrame(&self, frontEndMsec: Option<&mut c_int>, backEndMsec: Option<&mut c_int>);
    fn MarkFragments(
        &self,
        points: &[vec3_t],
        projection: &vec3_t,
        pointBuffer: &mut [vec3_t],
        fragmentBuffer: &mut [markFragment_t],
    ) -> c_int;
    fn LerpTag(
        &self,
        tag: &mut orientation_t,
        model: qhandle_t,
        startFrame: c_int,
        endFrame: c_int,
        frac: f32,
        tagName: &CStr,
    ) -> c_int;
    fn ModelBounds(&self, model: qhandle_t, mins: &mut vec3_t, maxs: &mut vec3_t);
    fn RegisterFont(&self, fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t);
    fn RemapShader(&self, oldShader: &CStr, newShader: &CStr, offsetTime: Option<&CStr>);
    fn GetEntityToken(&self, buffer: &mut [c_char]) -> qboolean;
    fn inPVS(&self, p1: &vec3_t, p2: &vec3_t) -> qboolean;
}

// The import table, refimport_t, is `q3shared::modules::RefImport`: its
// Cvar_Get returns a q3core `CvarRef`, and q3core depends on this crate.
