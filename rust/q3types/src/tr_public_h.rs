//! the types and constants of `renderer/tr_public.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;
use core::ffi::{c_char, c_int, c_void};

pub const REF_API_VERSION: i32 = 8;
/// What the renderer gives the client (tr_public.h's refexport_t, from
/// GetRefAPI): its entry points, as a Rust trait.
pub trait RefExport: Sync {
    unsafe fn Shutdown(&self, destroyWindow: qboolean);
    unsafe fn BeginRegistration(&self, config: *mut glconfig_t);
    unsafe fn RegisterModel(&self, name: *const c_char) -> qhandle_t;
    unsafe fn RegisterSkin(&self, name: *const c_char) -> qhandle_t;
    unsafe fn RegisterShader(&self, name: *const c_char) -> qhandle_t;
    unsafe fn RegisterShaderNoMip(&self, name: *const c_char) -> qhandle_t;
    unsafe fn LoadWorld(&self, name: *const c_char);
    unsafe fn EndRegistration(&self);
    unsafe fn ClearScene(&self);
    unsafe fn AddRefEntityToScene(&self, re: *const refEntity_t);
    unsafe fn AddPolyToScene(&self, hShader: qhandle_t, numVerts: c_int, verts: *const polyVert_t, num: c_int);
    unsafe fn LightForPoint(
        &self,
        point: *mut vec_t,
        ambientLight: *mut vec_t,
        directedLight: *mut vec_t,
        lightDir: *mut vec_t,
    ) -> c_int;
    unsafe fn AddLightToScene(&self, org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32);
    unsafe fn AddAdditiveLightToScene(&self, org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32);
    unsafe fn RenderScene(&self, fd: *const refdef_t);
    unsafe fn SetColor(&self, rgba: *const f32);
    unsafe fn DrawStretchPic(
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
    unsafe fn DrawStretchRaw(
        &self,
        x: c_int,
        y: c_int,
        w: c_int,
        h: c_int,
        cols: c_int,
        rows: c_int,
        data: *const byte,
        client: c_int,
        dirty: qboolean,
    );
    unsafe fn UploadCinematic(
        &self,
        w: c_int,
        h: c_int,
        cols: c_int,
        rows: c_int,
        data: *const byte,
        client: c_int,
        dirty: qboolean,
    );
    unsafe fn BeginFrame(&self, stereoFrame: stereoFrame_t);
    unsafe fn EndFrame(&self, frontEndMsec: *mut c_int, backEndMsec: *mut c_int);
    unsafe fn MarkFragments(
        &self,
        numPoints: c_int,
        points: *const vec3_t,
        projection: *const vec_t,
        maxPoints: c_int,
        pointBuffer: *mut vec_t,
        maxFragments: c_int,
        fragmentBuffer: *mut markFragment_t,
    ) -> c_int;
    unsafe fn LerpTag(
        &self,
        tag: *mut orientation_t,
        model: qhandle_t,
        startFrame: c_int,
        endFrame: c_int,
        frac: f32,
        tagName: *const c_char,
    ) -> c_int;
    unsafe fn ModelBounds(&self, model: qhandle_t, mins: *mut vec_t, maxs: *mut vec_t);
    unsafe fn RegisterFont(&self, fontName: *const c_char, pointSize: c_int, font: *mut fontInfo_t);
    unsafe fn RemapShader(&self, oldShader: *const c_char, newShader: *const c_char, offsetTime: *const c_char);
    unsafe fn GetEntityToken(&self, buffer: *mut c_char, size: c_int) -> qboolean;
    unsafe fn inPVS(&self, p1: *const vec_t, p2: *const vec_t) -> qboolean;
}

/// What the client gives the renderer (tr_public.h's refimport_t, to
/// GetRefAPI): the engine functions it calls, as a Rust trait.
pub trait RefImport: Sync {
    unsafe fn Printf(&self, printLevel: c_int, msg: *const c_char);
    unsafe fn Error(&self, errorLevel: c_int, msg: *const c_char);
    unsafe fn Milliseconds(&self) -> c_int;
    unsafe fn Hunk_Alloc(&self, size: c_int, pref: ha_pref) -> *mut c_void;
    unsafe fn Malloc(&self, bytes: c_int) -> *mut c_void;
    unsafe fn Free(&self, buf: *mut c_void);
    unsafe fn Cvar_Get(&self, name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
    unsafe fn Cvar_Set(&self, name: *const c_char, value: *const c_char);
    unsafe fn Cmd_AddCommand(&self, name: *const c_char, cmd: Option<unsafe fn()>);
    unsafe fn Cmd_RemoveCommand(&self, name: *const c_char);
    unsafe fn Cmd_Argc(&self) -> c_int;
    unsafe fn Cmd_Argv(&self, i: c_int) -> *mut c_char;
    unsafe fn CM_DrawDebugSurface(&self, drawPoly: Option<unsafe fn(color: c_int, numPoints: c_int, points: *mut f32)>);
    unsafe fn FS_ReadFile(&self, name: *const c_char, buf: *mut *mut c_void) -> c_int;
    unsafe fn FS_FreeFile(&self, buf: *mut c_void);
    unsafe fn FS_ListFiles(
        &self,
        name: *const c_char,
        extension: *const c_char,
        numfilesfound: *mut c_int,
    ) -> *mut *mut c_char;
    unsafe fn FS_FreeFileList(&self, filelist: *mut *mut c_char);
    unsafe fn FS_WriteFile(&self, qpath: *const c_char, buffer: *const c_void, size: c_int);
    unsafe fn FS_FileExists(&self, file: *const c_char) -> qboolean;
    unsafe fn CIN_UploadCinematic(&self, handle: c_int);
    unsafe fn CIN_PlayCinematic(
        &self,
        arg0: *const c_char,
        xpos: c_int,
        ypos: c_int,
        width: c_int,
        height: c_int,
        bits: c_int,
    ) -> c_int;
    unsafe fn CIN_RunCinematic(&self, handle: c_int) -> e_status;
}
