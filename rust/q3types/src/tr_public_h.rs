//! the types and constants of `renderer/tr_public.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const REF_API_VERSION: i32 = 8;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct refexport_t {
    pub Shutdown: ::core::option::Option<unsafe extern "C-unwind" fn(destroyWindow: qboolean)>,
    pub BeginRegistration: ::core::option::Option<unsafe extern "C-unwind" fn(config: *mut glconfig_t)>,
    pub RegisterModel:
        ::core::option::Option<unsafe extern "C-unwind" fn(name: *const ::core::ffi::c_char) -> qhandle_t>,
    pub RegisterSkin:
        ::core::option::Option<unsafe extern "C-unwind" fn(name: *const ::core::ffi::c_char) -> qhandle_t>,
    pub RegisterShader:
        ::core::option::Option<unsafe extern "C-unwind" fn(name: *const ::core::ffi::c_char) -> qhandle_t>,
    pub RegisterShaderNoMip:
        ::core::option::Option<unsafe extern "C-unwind" fn(name: *const ::core::ffi::c_char) -> qhandle_t>,
    pub LoadWorld: ::core::option::Option<unsafe extern "C-unwind" fn(name: *const ::core::ffi::c_char)>,
    pub SetWorldVisData: ::core::option::Option<unsafe extern "C-unwind" fn(vis: *const byte)>,
    pub EndRegistration: ::core::option::Option<unsafe extern "C-unwind" fn()>,
    pub ClearScene: ::core::option::Option<unsafe extern "C-unwind" fn()>,
    pub AddRefEntityToScene: ::core::option::Option<unsafe extern "C-unwind" fn(re: *const refEntity_t)>,
    pub AddPolyToScene: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            hShader: qhandle_t,
            numVerts: ::core::ffi::c_int,
            verts: *const polyVert_t,
            num: ::core::ffi::c_int,
        ),
    >,
    pub LightForPoint: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            point: *mut vec_t,
            ambientLight: *mut vec_t,
            directedLight: *mut vec_t,
            lightDir: *mut vec_t,
        ) -> ::core::ffi::c_int,
    >,
    pub AddLightToScene:
        ::core::option::Option<unsafe extern "C-unwind" fn(org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32)>,
    pub AddAdditiveLightToScene:
        ::core::option::Option<unsafe extern "C-unwind" fn(org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32)>,
    pub RenderScene: ::core::option::Option<unsafe extern "C-unwind" fn(fd: *const refdef_t)>,
    pub SetColor: ::core::option::Option<unsafe extern "C-unwind" fn(rgba: *const f32)>,
    pub DrawStretchPic: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            s1: f32,
            t1: f32,
            s2: f32,
            t2: f32,
            hShader: qhandle_t,
        ),
    >,
    pub DrawStretchRaw: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            x: ::core::ffi::c_int,
            y: ::core::ffi::c_int,
            w: ::core::ffi::c_int,
            h: ::core::ffi::c_int,
            cols: ::core::ffi::c_int,
            rows: ::core::ffi::c_int,
            data: *const byte,
            client: ::core::ffi::c_int,
            dirty: qboolean,
        ),
    >,
    pub UploadCinematic: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            w: ::core::ffi::c_int,
            h: ::core::ffi::c_int,
            cols: ::core::ffi::c_int,
            rows: ::core::ffi::c_int,
            data: *const byte,
            client: ::core::ffi::c_int,
            dirty: qboolean,
        ),
    >,
    pub BeginFrame: ::core::option::Option<unsafe extern "C-unwind" fn(stereoFrame: stereoFrame_t)>,
    pub EndFrame: ::core::option::Option<
        unsafe extern "C-unwind" fn(frontEndMsec: *mut ::core::ffi::c_int, backEndMsec: *mut ::core::ffi::c_int),
    >,
    pub MarkFragments: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            numPoints: ::core::ffi::c_int,
            points: *const vec3_t,
            projection: *const vec_t,
            maxPoints: ::core::ffi::c_int,
            pointBuffer: *mut vec_t,
            maxFragments: ::core::ffi::c_int,
            fragmentBuffer: *mut markFragment_t,
        ) -> ::core::ffi::c_int,
    >,
    pub LerpTag: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            tag: *mut orientation_t,
            model: qhandle_t,
            startFrame: ::core::ffi::c_int,
            endFrame: ::core::ffi::c_int,
            frac: f32,
            tagName: *const ::core::ffi::c_char,
        ) -> ::core::ffi::c_int,
    >,
    pub ModelBounds:
        ::core::option::Option<unsafe extern "C-unwind" fn(model: qhandle_t, mins: *mut vec_t, maxs: *mut vec_t)>,
    pub RegisterFont: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            fontName: *const ::core::ffi::c_char,
            pointSize: ::core::ffi::c_int,
            font: *mut fontInfo_t,
        ),
    >,
    pub RemapShader: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            oldShader: *const ::core::ffi::c_char,
            newShader: *const ::core::ffi::c_char,
            offsetTime: *const ::core::ffi::c_char,
        ),
    >,
    pub GetEntityToken: ::core::option::Option<
        unsafe extern "C-unwind" fn(buffer: *mut ::core::ffi::c_char, size: ::core::ffi::c_int) -> qboolean,
    >,
    pub inPVS: ::core::option::Option<unsafe extern "C-unwind" fn(p1: *const vec_t, p2: *const vec_t) -> qboolean>,
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct refimport_t {
    pub Printf: ::core::option::Option<
        unsafe extern "C-unwind" fn(printLevel: ::core::ffi::c_int, msg: *const ::core::ffi::c_char),
    >,
    pub Error: ::core::option::Option<
        unsafe extern "C-unwind" fn(errorLevel: ::core::ffi::c_int, msg: *const ::core::ffi::c_char),
    >,
    pub Milliseconds: ::core::option::Option<unsafe extern "C-unwind" fn() -> ::core::ffi::c_int>,
    pub Hunk_Alloc: ::core::option::Option<
        unsafe extern "C-unwind" fn(size: ::core::ffi::c_int, pref: ha_pref) -> *mut ::core::ffi::c_void,
    >,
    pub Hunk_AllocateTempMemory:
        ::core::option::Option<unsafe extern "C-unwind" fn(size: ::core::ffi::c_int) -> *mut ::core::ffi::c_void>,
    pub Hunk_FreeTempMemory: ::core::option::Option<unsafe extern "C-unwind" fn(block: *mut ::core::ffi::c_void)>,
    pub Malloc:
        ::core::option::Option<unsafe extern "C-unwind" fn(bytes: ::core::ffi::c_int) -> *mut ::core::ffi::c_void>,
    pub Free: ::core::option::Option<unsafe extern "C-unwind" fn(buf: *mut ::core::ffi::c_void)>,
    pub Cvar_Get: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            name: *const ::core::ffi::c_char,
            value: *const ::core::ffi::c_char,
            flags: ::core::ffi::c_int,
        ) -> *mut cvar_t,
    >,
    pub Cvar_Set: ::core::option::Option<
        unsafe extern "C-unwind" fn(name: *const ::core::ffi::c_char, value: *const ::core::ffi::c_char),
    >,
    pub Cmd_AddCommand: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            name: *const ::core::ffi::c_char,
            cmd: ::core::option::Option<unsafe extern "C-unwind" fn()>,
        ),
    >,
    pub Cmd_RemoveCommand: ::core::option::Option<unsafe extern "C-unwind" fn(name: *const ::core::ffi::c_char)>,
    pub Cmd_Argc: ::core::option::Option<unsafe extern "C-unwind" fn() -> ::core::ffi::c_int>,
    pub Cmd_Argv:
        ::core::option::Option<unsafe extern "C-unwind" fn(i: ::core::ffi::c_int) -> *mut ::core::ffi::c_char>,
    pub Cmd_ExecuteText: ::core::option::Option<
        unsafe extern "C-unwind" fn(exec_when: ::core::ffi::c_int, text: *const ::core::ffi::c_char),
    >,
    pub CM_DrawDebugSurface: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            drawPoly: ::core::option::Option<
                unsafe extern "C-unwind" fn(color: ::core::ffi::c_int, numPoints: ::core::ffi::c_int, points: *mut f32),
            >,
        ),
    >,
    pub FS_FileIsInPAK: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            name: *const ::core::ffi::c_char,
            pCheckSum: *mut ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub FS_ReadFile: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            name: *const ::core::ffi::c_char,
            buf: *mut *mut ::core::ffi::c_void,
        ) -> ::core::ffi::c_int,
    >,
    pub FS_FreeFile: ::core::option::Option<unsafe extern "C-unwind" fn(buf: *mut ::core::ffi::c_void)>,
    pub FS_ListFiles: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            name: *const ::core::ffi::c_char,
            extension: *const ::core::ffi::c_char,
            numfilesfound: *mut ::core::ffi::c_int,
        ) -> *mut *mut ::core::ffi::c_char,
    >,
    pub FS_FreeFileList: ::core::option::Option<unsafe extern "C-unwind" fn(filelist: *mut *mut ::core::ffi::c_char)>,
    pub FS_WriteFile: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            qpath: *const ::core::ffi::c_char,
            buffer: *const ::core::ffi::c_void,
            size: ::core::ffi::c_int,
        ),
    >,
    pub FS_FileExists:
        ::core::option::Option<unsafe extern "C-unwind" fn(file: *const ::core::ffi::c_char) -> qboolean>,
    pub CIN_UploadCinematic: ::core::option::Option<unsafe extern "C-unwind" fn(handle: ::core::ffi::c_int)>,
    pub CIN_PlayCinematic: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            arg0: *const ::core::ffi::c_char,
            xpos: ::core::ffi::c_int,
            ypos: ::core::ffi::c_int,
            width: ::core::ffi::c_int,
            height: ::core::ffi::c_int,
            bits: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub CIN_RunCinematic: ::core::option::Option<unsafe extern "C-unwind" fn(handle: ::core::ffi::c_int) -> e_status>,
}
