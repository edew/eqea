//! the types and constants of `renderer/tr_public.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;
use core::ffi::{c_char, c_int, c_void, CStr};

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

/// What the client gives the renderer (tr_public.h's refimport_t, to
/// GetRefAPI): the engine functions it calls, as a Rust trait.
pub trait RefImport: Sync {
    fn Printf(&self, printLevel: c_int, msg: &CStr);
    fn Error(&self, errorLevel: c_int, msg: &CStr);
    fn Milliseconds(&self) -> c_int;
    fn Hunk_Alloc(&self, size: c_int, pref: ha_pref) -> *mut c_void;
    fn Malloc(&self, bytes: c_int) -> *mut c_void;
    fn Free(&self, buf: *mut c_void);
    fn Cvar_Get(&self, name: &CStr, value: &CStr, flags: c_int) -> *mut cvar_t;
    fn Cvar_Set(&self, name: &CStr, value: Option<&CStr>);
    fn Cmd_AddCommand(&self, name: &CStr, cmd: Option<unsafe fn()>);
    fn Cmd_RemoveCommand(&self, name: &CStr);
    fn Cmd_Argc(&self) -> c_int;
    fn Cmd_Argv(&self, i: c_int) -> *mut c_char;
    fn CM_DrawDebugSurface(&self, drawPoly: Option<unsafe fn(color: c_int, numPoints: c_int, points: *mut f32)>);
    fn FS_ReadFile(&self, name: &CStr, buf: *mut *mut c_void) -> c_int;
    fn FS_FreeFile(&self, buf: *mut c_void);
    fn FS_ListFiles(
        &self,
        name: &CStr,
        extension: &CStr,
        numfilesfound: &mut c_int,
    ) -> *mut *mut c_char;
    fn FS_FreeFileList(&self, filelist: *mut *mut c_char);
    fn FS_WriteFile(&self, qpath: &CStr, buffer: &[u8]);
    fn FS_FileExists(&self, file: &CStr) -> qboolean;
    fn CIN_UploadCinematic(&self, handle: c_int);
    fn CIN_PlayCinematic(
        &self,
        arg0: &CStr,
        xpos: c_int,
        ypos: c_int,
        width: c_int,
        height: c_int,
        bits: c_int,
    ) -> c_int;
    fn CIN_RunCinematic(&self, handle: c_int) -> e_status;
}
