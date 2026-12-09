//! The extern declarations of the headers the renderer includes
//! (tr_local.h, qgl.h, q_shared.h, qcommon.h, tr_public.h, jpeglib.h),
//! written by bindgen once: every module calls the functions and reads the
//! globals of the others through these, as the C does through tr_local.h,
//! and each module's own definitions (same names, `#[no_mangle]`) shadow
//! them inside it. Pruned by hand to the declarations some module (or
//! test) uses that it does not define itself.
#![allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code
)]
#![allow(clippy::all)]

use crate::types::*;

extern "C" {
    pub fn Hunk_Alloc(size: ::std::ffi::c_int, preference: ha_pref) -> *mut ::std::ffi::c_void;
}
extern "C" {
    pub fn Com_Memset(dest: *mut ::std::ffi::c_void, val: ::std::ffi::c_int, count: usize);
}
extern "C" {
    pub fn Com_Memcpy(dest: *mut ::std::ffi::c_void, src: *const ::std::ffi::c_void, count: usize);
}
extern "C" {
    pub static mut vec3_origin: vec3_t;
}
extern "C" {
    pub fn Q_fabs(f: f32) -> f32;
}
extern "C" {
    pub fn Q_rsqrt(f: f32) -> f32;
}
extern "C" {
    pub fn ColorBytes4(r: f32, g: f32, b: f32, a: f32) -> ::std::ffi::c_uint;
}
extern "C" {
    pub fn RadiusFromBounds(mins: *const vec_t, maxs: *const vec_t) -> f32;
}
extern "C" {
    pub fn ClearBounds(mins: *mut vec_t, maxs: *mut vec_t);
}
extern "C" {
    pub fn AddPointToBounds(v: *const vec_t, mins: *mut vec_t, maxs: *mut vec_t);
}
extern "C" {
    pub fn VectorNormalize(v: *mut vec_t) -> vec_t;
}
extern "C" {
    pub fn VectorNormalize2(v: *const vec_t, out: *mut vec_t) -> vec_t;
}
extern "C" {
    pub fn Q_acos(c: f32) -> f32;
}
extern "C" {
    pub fn AnglesToAxis(angles: *const vec_t, axis: *mut vec3_t);
}
extern "C" {
    pub fn AxisClear(axis: *mut vec3_t);
}
extern "C" {
    pub fn AxisCopy(in_: *mut vec3_t, out: *mut vec3_t);
}
extern "C" {
    pub fn SetPlaneSignbits(out: *mut cplane_s);
}
extern "C" {
    pub fn BoxOnPlaneSide(
        emins: *mut vec_t,
        emaxs: *mut vec_t,
        plane: *mut cplane_s,
    ) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn PlaneFromPoints(
        plane: *mut vec_t,
        a: *const vec_t,
        b: *const vec_t,
        c: *const vec_t,
    ) -> qboolean;
}
extern "C" {
    pub fn RotatePointAroundVector(
        dst: *mut vec_t,
        dir: *const vec_t,
        point: *const vec_t,
        degrees: f32,
    );
}
extern "C" {
    pub fn MakeNormalVectors(forward: *const vec_t, right: *mut vec_t, up: *mut vec_t);
}
extern "C" {
    pub fn PerpendicularVector(dst: *mut vec_t, src: *const vec_t);
}
extern "C" {
    pub fn COM_SkipPath(pathname: *mut ::std::ffi::c_char) -> *mut ::std::ffi::c_char;
}
extern "C" {
    pub fn COM_StripExtension(in_: *const ::std::ffi::c_char, out: *mut ::std::ffi::c_char);
}
extern "C" {
    pub fn COM_DefaultExtension(
        path: *mut ::std::ffi::c_char,
        maxSize: ::std::ffi::c_int,
        extension: *const ::std::ffi::c_char,
    );
}
extern "C" {
    pub fn COM_Parse(data_p: *mut *mut ::std::ffi::c_char) -> *mut ::std::ffi::c_char;
}
extern "C" {
    pub fn COM_ParseExt(
        data_p: *mut *mut ::std::ffi::c_char,
        allowLineBreak: qboolean,
    ) -> *mut ::std::ffi::c_char;
}
extern "C" {
    pub fn COM_Compress(data_p: *mut ::std::ffi::c_char) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn SkipBracedSection(program: *mut *mut ::std::ffi::c_char);
}
extern "C" {
    pub fn SkipRestOfLine(data: *mut *mut ::std::ffi::c_char);
}
extern "C" {
    pub fn Com_sprintf(
        dest: *mut ::std::ffi::c_char,
        size: ::std::ffi::c_int,
        fmt: *const ::std::ffi::c_char,
        ...
    );
}
extern "C" {
    pub fn Q_stricmp(
        s1: *const ::std::ffi::c_char,
        s2: *const ::std::ffi::c_char,
    ) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn Q_strncmp(
        s1: *const ::std::ffi::c_char,
        s2: *const ::std::ffi::c_char,
        n: ::std::ffi::c_int,
    ) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn Q_stricmpn(
        s1: *const ::std::ffi::c_char,
        s2: *const ::std::ffi::c_char,
        n: ::std::ffi::c_int,
    ) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn Q_strlwr(s1: *mut ::std::ffi::c_char) -> *mut ::std::ffi::c_char;
}
extern "C" {
    pub fn Q_strncpyz(
        dest: *mut ::std::ffi::c_char,
        src: *const ::std::ffi::c_char,
        destsize: ::std::ffi::c_int,
    );
}
extern "C" {
    pub fn va(format: *mut ::std::ffi::c_char, ...) -> *mut ::std::ffi::c_char;
}
extern "C" {
    pub fn Com_Error(level: ::std::ffi::c_int, error: *const ::std::ffi::c_char, ...);
}
extern "C" {
    pub fn Com_Printf(msg: *const ::std::ffi::c_char, ...);
}
extern "C" {
    pub fn CM_LoadMap(
        name: *const ::std::ffi::c_char,
        clientload: qboolean,
        checksum: *mut ::std::ffi::c_int,
    );
}
extern "C" {
    pub fn CM_ClusterPVS(cluster: ::std::ffi::c_int) -> *mut byte;
}
extern "C" {
    pub fn CM_DrawDebugSurface(
        drawPoly: ::std::option::Option<
            unsafe extern "C" fn(
                color: ::std::ffi::c_int,
                numPoints: ::std::ffi::c_int,
                points: *mut f32,
            ),
        >,
    );
}
extern "C" {
    pub fn Cmd_AddCommand(cmd_name: *const ::std::ffi::c_char, function: xcommand_t);
}
extern "C" {
    pub fn Cmd_RemoveCommand(cmd_name: *const ::std::ffi::c_char);
}
extern "C" {
    pub fn Cmd_Argc() -> ::std::ffi::c_int;
}
extern "C" {
    pub fn Cmd_Argv(arg: ::std::ffi::c_int) -> *mut ::std::ffi::c_char;
}
extern "C" {
    pub fn Cvar_Get(
        var_name: *const ::std::ffi::c_char,
        value: *const ::std::ffi::c_char,
        flags: ::std::ffi::c_int,
    ) -> *mut cvar_t;
}
extern "C" {
    pub fn Cvar_Set(var_name: *const ::std::ffi::c_char, value: *const ::std::ffi::c_char);
}
extern "C" {
    pub fn FS_ListFiles(
        directory: *const ::std::ffi::c_char,
        extension: *const ::std::ffi::c_char,
        numfiles: *mut ::std::ffi::c_int,
    ) -> *mut *mut ::std::ffi::c_char;
}
extern "C" {
    pub fn FS_FreeFileList(list: *mut *mut ::std::ffi::c_char);
}
extern "C" {
    pub fn FS_FileExists(file: *const ::std::ffi::c_char) -> qboolean;
}
extern "C" {
    pub fn FS_FOpenFileWrite(qpath: *const ::std::ffi::c_char) -> fileHandle_t;
}
extern "C" {
    pub fn FS_FileIsInPAK(
        filename: *const ::std::ffi::c_char,
        pChecksum: *mut ::std::ffi::c_int,
    ) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn FS_ReadFile(
        qpath: *const ::std::ffi::c_char,
        buffer: *mut *mut ::std::ffi::c_void,
    ) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn FS_FreeFile(buffer: *mut ::std::ffi::c_void);
}
extern "C" {
    pub fn FS_WriteFile(
        qpath: *const ::std::ffi::c_char,
        buffer: *const ::std::ffi::c_void,
        size: ::std::ffi::c_int,
    );
}
extern "C" {
    pub fn Hunk_AllocateTempMemory(size: ::std::ffi::c_int) -> *mut ::std::ffi::c_void;
}
extern "C" {
    pub fn Hunk_FreeTempMemory(buf: *mut ::std::ffi::c_void);
}
extern "C" {
    pub fn Sys_LowPhysicalMemory() -> qboolean;
}
extern "C" {
    pub fn GetRefAPI(apiVersion: ::std::ffi::c_int, rimp: *mut refimport_t) -> *mut refexport_t;
}
extern "C" {
    pub static mut qglMultiTexCoord2fARB:
        ::std::option::Option<unsafe extern "C" fn(texture: GLenum, s: GLfloat, t: GLfloat)>;
}
extern "C" {
    pub static mut qglActiveTextureARB:
        ::std::option::Option<unsafe extern "C" fn(texture: GLenum)>;
}
extern "C" {
    pub static mut qglClientActiveTextureARB:
        ::std::option::Option<unsafe extern "C" fn(texture: GLenum)>;
}
extern "C" {
    pub static mut qglLockArraysEXT:
        ::std::option::Option<unsafe extern "C" fn(arg1: GLint, arg2: GLint)>;
}
extern "C" {
    pub static mut qglUnlockArraysEXT: ::std::option::Option<unsafe extern "C" fn()>;
}
extern "C" {
    pub static mut qglAlphaFunc:
        ::std::option::Option<unsafe extern "C" fn(func: GLenum, ref_: GLclampf)>;
}
extern "C" {
    pub static mut qglArrayElement: ::std::option::Option<unsafe extern "C" fn(i: GLint)>;
}
extern "C" {
    pub static mut qglBegin: ::std::option::Option<unsafe extern "C" fn(mode: GLenum)>;
}
extern "C" {
    pub static mut qglBindTexture:
        ::std::option::Option<unsafe extern "C" fn(target: GLenum, texture: GLuint)>;
}
extern "C" {
    pub static mut qglBlendFunc:
        ::std::option::Option<unsafe extern "C" fn(sfactor: GLenum, dfactor: GLenum)>;
}
extern "C" {
    pub static mut qglClear: ::std::option::Option<unsafe extern "C" fn(mask: GLbitfield)>;
}
extern "C" {
    pub static mut qglClearColor: ::std::option::Option<
        unsafe extern "C" fn(red: GLclampf, green: GLclampf, blue: GLclampf, alpha: GLclampf),
    >;
}
extern "C" {
    pub static mut qglClearDepth: ::std::option::Option<unsafe extern "C" fn(depth: GLclampd)>;
}
extern "C" {
    pub static mut qglClearStencil: ::std::option::Option<unsafe extern "C" fn(s: GLint)>;
}
extern "C" {
    pub static mut qglClipPlane:
        ::std::option::Option<unsafe extern "C" fn(plane: GLenum, equation: *const GLdouble)>;
}
extern "C" {
    pub static mut qglColor3f:
        ::std::option::Option<unsafe extern "C" fn(red: GLfloat, green: GLfloat, blue: GLfloat)>;
}
extern "C" {
    pub static mut qglColor4f: ::std::option::Option<
        unsafe extern "C" fn(red: GLfloat, green: GLfloat, blue: GLfloat, alpha: GLfloat),
    >;
}
extern "C" {
    pub static mut qglColor4ubv: ::std::option::Option<unsafe extern "C" fn(v: *const GLubyte)>;
}
extern "C" {
    pub static mut qglColorMask: ::std::option::Option<
        unsafe extern "C" fn(red: GLboolean, green: GLboolean, blue: GLboolean, alpha: GLboolean),
    >;
}
extern "C" {
    pub static mut qglColorPointer: ::std::option::Option<
        unsafe extern "C" fn(size: GLint, type_: GLenum, stride: GLsizei, pointer: *const GLvoid),
    >;
}
extern "C" {
    pub static mut qglCullFace: ::std::option::Option<unsafe extern "C" fn(mode: GLenum)>;
}
extern "C" {
    pub static mut qglDeleteTextures:
        ::std::option::Option<unsafe extern "C" fn(n: GLsizei, textures: *const GLuint)>;
}
extern "C" {
    pub static mut qglDepthFunc: ::std::option::Option<unsafe extern "C" fn(func: GLenum)>;
}
extern "C" {
    pub static mut qglDepthMask: ::std::option::Option<unsafe extern "C" fn(flag: GLboolean)>;
}
extern "C" {
    pub static mut qglDepthRange:
        ::std::option::Option<unsafe extern "C" fn(zNear: GLclampd, zFar: GLclampd)>;
}
extern "C" {
    pub static mut qglDisable: ::std::option::Option<unsafe extern "C" fn(cap: GLenum)>;
}
extern "C" {
    pub static mut qglDisableClientState:
        ::std::option::Option<unsafe extern "C" fn(array: GLenum)>;
}
extern "C" {
    pub static mut qglDrawBuffer: ::std::option::Option<unsafe extern "C" fn(mode: GLenum)>;
}
extern "C" {
    pub static mut qglDrawElements: ::std::option::Option<
        unsafe extern "C" fn(mode: GLenum, count: GLsizei, type_: GLenum, indices: *const GLvoid),
    >;
}
extern "C" {
    pub static mut qglEnable: ::std::option::Option<unsafe extern "C" fn(cap: GLenum)>;
}
extern "C" {
    pub static mut qglEnableClientState: ::std::option::Option<unsafe extern "C" fn(array: GLenum)>;
}
extern "C" {
    pub static mut qglEnd: ::std::option::Option<unsafe extern "C" fn()>;
}
extern "C" {
    pub static mut qglFinish: ::std::option::Option<unsafe extern "C" fn()>;
}
extern "C" {
    pub static mut qglGetError: ::std::option::Option<unsafe extern "C" fn() -> GLenum>;
}
extern "C" {
    pub static mut qglGetIntegerv:
        ::std::option::Option<unsafe extern "C" fn(pname: GLenum, params: *mut GLint)>;
}
extern "C" {
    pub static mut qglLineWidth: ::std::option::Option<unsafe extern "C" fn(width: GLfloat)>;
}
extern "C" {
    pub static mut qglLoadIdentity: ::std::option::Option<unsafe extern "C" fn()>;
}
extern "C" {
    pub static mut qglLoadMatrixf: ::std::option::Option<unsafe extern "C" fn(m: *const GLfloat)>;
}
extern "C" {
    pub static mut qglMatrixMode: ::std::option::Option<unsafe extern "C" fn(mode: GLenum)>;
}
extern "C" {
    pub static mut qglOrtho: ::std::option::Option<
        unsafe extern "C" fn(
            left: GLdouble,
            right: GLdouble,
            bottom: GLdouble,
            top: GLdouble,
            zNear: GLdouble,
            zFar: GLdouble,
        ),
    >;
}
extern "C" {
    pub static mut qglPolygonMode:
        ::std::option::Option<unsafe extern "C" fn(face: GLenum, mode: GLenum)>;
}
extern "C" {
    pub static mut qglPolygonOffset:
        ::std::option::Option<unsafe extern "C" fn(factor: GLfloat, units: GLfloat)>;
}
extern "C" {
    pub static mut qglPopMatrix: ::std::option::Option<unsafe extern "C" fn()>;
}
extern "C" {
    pub static mut qglPushMatrix: ::std::option::Option<unsafe extern "C" fn()>;
}
extern "C" {
    pub static mut qglReadPixels: ::std::option::Option<
        unsafe extern "C" fn(
            x: GLint,
            y: GLint,
            width: GLsizei,
            height: GLsizei,
            format: GLenum,
            type_: GLenum,
            pixels: *mut GLvoid,
        ),
    >;
}
extern "C" {
    pub static mut qglScissor: ::std::option::Option<
        unsafe extern "C" fn(x: GLint, y: GLint, width: GLsizei, height: GLsizei),
    >;
}
extern "C" {
    pub static mut qglShadeModel: ::std::option::Option<unsafe extern "C" fn(mode: GLenum)>;
}
extern "C" {
    pub static mut qglStencilFunc:
        ::std::option::Option<unsafe extern "C" fn(func: GLenum, ref_: GLint, mask: GLuint)>;
}
extern "C" {
    pub static mut qglStencilMask: ::std::option::Option<unsafe extern "C" fn(mask: GLuint)>;
}
extern "C" {
    pub static mut qglStencilOp:
        ::std::option::Option<unsafe extern "C" fn(fail: GLenum, zfail: GLenum, zpass: GLenum)>;
}
extern "C" {
    pub static mut qglTexCoord2f:
        ::std::option::Option<unsafe extern "C" fn(s: GLfloat, t: GLfloat)>;
}
extern "C" {
    pub static mut qglTexCoord2fv: ::std::option::Option<unsafe extern "C" fn(v: *const GLfloat)>;
}
extern "C" {
    pub static mut qglTexCoordPointer: ::std::option::Option<
        unsafe extern "C" fn(size: GLint, type_: GLenum, stride: GLsizei, pointer: *const GLvoid),
    >;
}
extern "C" {
    pub static mut qglTexEnvf:
        ::std::option::Option<unsafe extern "C" fn(target: GLenum, pname: GLenum, param: GLfloat)>;
}
extern "C" {
    pub static mut qglTexImage2D: ::std::option::Option<
        unsafe extern "C" fn(
            target: GLenum,
            level: GLint,
            internalformat: GLint,
            width: GLsizei,
            height: GLsizei,
            border: GLint,
            format: GLenum,
            type_: GLenum,
            pixels: *const GLvoid,
        ),
    >;
}
extern "C" {
    pub static mut qglTexParameterf:
        ::std::option::Option<unsafe extern "C" fn(target: GLenum, pname: GLenum, param: GLfloat)>;
}
extern "C" {
    pub static mut qglTexParameterfv: ::std::option::Option<
        unsafe extern "C" fn(target: GLenum, pname: GLenum, params: *const GLfloat),
    >;
}
extern "C" {
    pub static mut qglTexSubImage2D: ::std::option::Option<
        unsafe extern "C" fn(
            target: GLenum,
            level: GLint,
            xoffset: GLint,
            yoffset: GLint,
            width: GLsizei,
            height: GLsizei,
            format: GLenum,
            type_: GLenum,
            pixels: *const GLvoid,
        ),
    >;
}
extern "C" {
    pub static mut qglTranslatef:
        ::std::option::Option<unsafe extern "C" fn(x: GLfloat, y: GLfloat, z: GLfloat)>;
}
extern "C" {
    pub static mut qglVertex2f: ::std::option::Option<unsafe extern "C" fn(x: GLfloat, y: GLfloat)>;
}
extern "C" {
    pub static mut qglVertex3f:
        ::std::option::Option<unsafe extern "C" fn(x: GLfloat, y: GLfloat, z: GLfloat)>;
}
extern "C" {
    pub static mut qglVertex3fv: ::std::option::Option<unsafe extern "C" fn(v: *const GLfloat)>;
}
extern "C" {
    pub static mut qglVertexPointer: ::std::option::Option<
        unsafe extern "C" fn(size: GLint, type_: GLenum, stride: GLsizei, pointer: *const GLvoid),
    >;
}
extern "C" {
    pub static mut qglViewport: ::std::option::Option<
        unsafe extern "C" fn(x: GLint, y: GLint, width: GLsizei, height: GLsizei),
    >;
}
extern "C" {
    pub static mut rb_surfaceTable:
        [::std::option::Option<unsafe extern "C" fn(arg1: *mut ::std::ffi::c_void)>; 11usize];
}
extern "C" {
    pub fn R_ModelInit();
}
extern "C" {
    pub fn R_GetModelByHandle(hModel: qhandle_t) -> *mut model_t;
}
extern "C" {
    pub fn R_LerpTag(
        tag: *mut orientation_t,
        handle: qhandle_t,
        startFrame: ::std::ffi::c_int,
        endFrame: ::std::ffi::c_int,
        frac: f32,
        tagName: *const ::std::ffi::c_char,
    ) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn R_ModelBounds(handle: qhandle_t, mins: *mut vec_t, maxs: *mut vec_t);
}
extern "C" {
    pub fn R_Modellist_f();
}
extern "C" {
    pub static mut ri: refimport_t;
}
extern "C" {
    pub static mut backEnd: backEndState_t;
}
extern "C" {
    pub static mut tr: trGlobals_t;
}
extern "C" {
    pub static mut glConfig: glconfig_t;
}
extern "C" {
    pub static mut glState: glstate_t;
}
extern "C" {
    pub static mut r_flareSize: *mut cvar_t;
}
extern "C" {
    pub static mut r_flareFade: *mut cvar_t;
}
extern "C" {
    pub static mut r_railWidth: *mut cvar_t;
}
extern "C" {
    pub static mut r_railCoreWidth: *mut cvar_t;
}
extern "C" {
    pub static mut r_railSegmentLength: *mut cvar_t;
}
extern "C" {
    pub static mut r_ignoreFastPath: *mut cvar_t;
}
extern "C" {
    pub static mut r_znear: *mut cvar_t;
}
extern "C" {
    pub static mut r_stencilbits: *mut cvar_t;
}
extern "C" {
    pub static mut r_colorbits: *mut cvar_t;
}
extern "C" {
    pub static mut r_stereo: *mut cvar_t;
}
extern "C" {
    pub static mut r_texturebits: *mut cvar_t;
}
extern "C" {
    pub static mut r_measureOverdraw: *mut cvar_t;
}
extern "C" {
    pub static mut r_lodbias: *mut cvar_t;
}
extern "C" {
    pub static mut r_lodscale: *mut cvar_t;
}
extern "C" {
    pub static mut r_primitives: *mut cvar_t;
}
extern "C" {
    pub static mut r_fastsky: *mut cvar_t;
}
extern "C" {
    pub static mut r_drawSun: *mut cvar_t;
}
extern "C" {
    pub static mut r_dynamiclight: *mut cvar_t;
}
extern "C" {
    pub static mut r_dlightBacks: *mut cvar_t;
}
extern "C" {
    pub static mut r_norefresh: *mut cvar_t;
}
extern "C" {
    pub static mut r_drawentities: *mut cvar_t;
}
extern "C" {
    pub static mut r_drawworld: *mut cvar_t;
}
extern "C" {
    pub static mut r_speeds: *mut cvar_t;
}
extern "C" {
    pub static mut r_detailTextures: *mut cvar_t;
}
extern "C" {
    pub static mut r_novis: *mut cvar_t;
}
extern "C" {
    pub static mut r_nocull: *mut cvar_t;
}
extern "C" {
    pub static mut r_facePlaneCull: *mut cvar_t;
}
extern "C" {
    pub static mut r_nocurves: *mut cvar_t;
}
extern "C" {
    pub static mut r_showcluster: *mut cvar_t;
}
extern "C" {
    pub static mut r_fullscreen: *mut cvar_t;
}
extern "C" {
    pub static mut r_gamma: *mut cvar_t;
}
extern "C" {
    pub static mut r_displayRefresh: *mut cvar_t;
}
extern "C" {
    pub static mut r_ext_compressed_textures: *mut cvar_t;
}
extern "C" {
    pub static mut r_ext_multitexture: *mut cvar_t;
}
extern "C" {
    pub static mut r_ext_compiled_vertex_array: *mut cvar_t;
}
extern "C" {
    pub static mut r_ext_texture_env_add: *mut cvar_t;
}
extern "C" {
    pub static mut r_nobind: *mut cvar_t;
}
extern "C" {
    pub static mut r_singleShader: *mut cvar_t;
}
extern "C" {
    pub static mut r_roundImagesDown: *mut cvar_t;
}
extern "C" {
    pub static mut r_colorMipLevels: *mut cvar_t;
}
extern "C" {
    pub static mut r_picmip: *mut cvar_t;
}
extern "C" {
    pub static mut r_finish: *mut cvar_t;
}
extern "C" {
    pub static mut r_drawBuffer: *mut cvar_t;
}
extern "C" {
    pub static mut r_textureMode: *mut cvar_t;
}
extern "C" {
    pub static mut r_offsetFactor: *mut cvar_t;
}
extern "C" {
    pub static mut r_offsetUnits: *mut cvar_t;
}
extern "C" {
    pub static mut r_fullbright: *mut cvar_t;
}
extern "C" {
    pub static mut r_lightmap: *mut cvar_t;
}
extern "C" {
    pub static mut r_vertexLight: *mut cvar_t;
}
extern "C" {
    pub static mut r_uiFullScreen: *mut cvar_t;
}
extern "C" {
    pub static mut r_logFile: *mut cvar_t;
}
extern "C" {
    pub static mut r_showtris: *mut cvar_t;
}
extern "C" {
    pub static mut r_showsky: *mut cvar_t;
}
extern "C" {
    pub static mut r_shownormals: *mut cvar_t;
}
extern "C" {
    pub static mut r_clear: *mut cvar_t;
}
extern "C" {
    pub static mut r_shadows: *mut cvar_t;
}
extern "C" {
    pub static mut r_flares: *mut cvar_t;
}
extern "C" {
    pub static mut r_intensity: *mut cvar_t;
}
extern "C" {
    pub static mut r_lockpvs: *mut cvar_t;
}
extern "C" {
    pub static mut r_noportals: *mut cvar_t;
}
extern "C" {
    pub static mut r_portalOnly: *mut cvar_t;
}
extern "C" {
    pub static mut r_subdivisions: *mut cvar_t;
}
extern "C" {
    pub static mut r_lodCurveError: *mut cvar_t;
}
extern "C" {
    pub static mut r_skipBackEnd: *mut cvar_t;
}
extern "C" {
    pub static mut r_ignoreGLErrors: *mut cvar_t;
}
extern "C" {
    pub static mut r_overBrightBits: *mut cvar_t;
}
extern "C" {
    pub static mut r_mapOverBrightBits: *mut cvar_t;
}
extern "C" {
    pub static mut r_debugSurface: *mut cvar_t;
}
extern "C" {
    pub static mut r_simpleMipMaps: *mut cvar_t;
}
extern "C" {
    pub static mut r_showImages: *mut cvar_t;
}
extern "C" {
    pub static mut r_debugSort: *mut cvar_t;
}
extern "C" {
    pub static mut r_printShaders: *mut cvar_t;
}
extern "C" {
    pub fn R_NoiseGet4f(x: f32, y: f32, z: f32, t: f32) -> f32;
}
extern "C" {
    pub fn R_NoiseInit();
}
extern "C" {
    pub fn R_RenderView(parms: *mut viewParms_t);
}
extern "C" {
    pub fn R_AddMD3Surfaces(e: *mut trRefEntity_t);
}
extern "C" {
    pub fn R_AddPolygonSurfaces();
}
extern "C" {
    pub fn R_DecomposeSort(
        sort: ::std::ffi::c_uint,
        entityNum: *mut ::std::ffi::c_int,
        shader: *mut *mut shader_t,
        fogNum: *mut ::std::ffi::c_int,
        dlightMap: *mut ::std::ffi::c_int,
    );
}
extern "C" {
    pub fn R_AddDrawSurf(
        surface: *mut surfaceType_t,
        shader: *mut shader_t,
        fogIndex: ::std::ffi::c_int,
        dlightMap: ::std::ffi::c_int,
    );
}
extern "C" {
    pub fn R_CullLocalBox(bounds: *mut vec3_t) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn R_CullPointAndRadius(origin: *mut vec_t, radius: f32) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn R_CullLocalPointAndRadius(origin: *mut vec_t, radius: f32) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn R_RotateForEntity(
        ent: *const trRefEntity_t,
        viewParms: *const viewParms_t,
        or: *mut orientationr_t,
    );
}
extern "C" {
    pub fn GL_Bind(image: *mut image_t);
}
extern "C" {
    pub fn GL_SelectTexture(unit: ::std::ffi::c_int);
}
extern "C" {
    pub fn GL_TextureMode(string: *const ::std::ffi::c_char);
}
extern "C" {
    pub fn GL_CheckErrors();
}
extern "C" {
    pub fn GL_State(stateVector: ::std::ffi::c_ulong);
}
extern "C" {
    pub fn GL_TexEnv(env: ::std::ffi::c_int);
}
extern "C" {
    pub fn GL_Cull(cullType: ::std::ffi::c_int);
}
extern "C" {
    pub fn RE_StretchRaw(
        x: ::std::ffi::c_int,
        y: ::std::ffi::c_int,
        w: ::std::ffi::c_int,
        h: ::std::ffi::c_int,
        cols: ::std::ffi::c_int,
        rows: ::std::ffi::c_int,
        data: *const byte,
        client: ::std::ffi::c_int,
        dirty: qboolean,
    );
}
extern "C" {
    pub fn RE_UploadCinematic(
        w: ::std::ffi::c_int,
        h: ::std::ffi::c_int,
        cols: ::std::ffi::c_int,
        rows: ::std::ffi::c_int,
        data: *const byte,
        client: ::std::ffi::c_int,
        dirty: qboolean,
    );
}
extern "C" {
    pub fn RE_BeginFrame(stereoFrame: stereoFrame_t);
}
extern "C" {
    pub fn RE_BeginRegistration(glconfig: *mut glconfig_t);
}
extern "C" {
    pub fn RE_LoadWorldMap(mapname: *const ::std::ffi::c_char);
}
extern "C" {
    pub fn RE_SetWorldVisData(vis: *const byte);
}
extern "C" {
    pub fn RE_RegisterModel(name: *const ::std::ffi::c_char) -> qhandle_t;
}
extern "C" {
    pub fn RE_RegisterSkin(name: *const ::std::ffi::c_char) -> qhandle_t;
}
extern "C" {
    pub fn RE_Shutdown(destroyWindow: qboolean);
}
extern "C" {
    pub fn R_GetEntityToken(buffer: *mut ::std::ffi::c_char, size: ::std::ffi::c_int) -> qboolean;
}
extern "C" {
    pub fn R_AllocModel() -> *mut model_t;
}
extern "C" {
    pub fn R_Init();
}
extern "C" {
    pub fn R_FindImageFile(
        name: *const ::std::ffi::c_char,
        mipmap: qboolean,
        allowPicmip: qboolean,
        glWrapClampMode: ::std::ffi::c_int,
    ) -> *mut image_t;
}
extern "C" {
    pub fn R_CreateImage(
        name: *const ::std::ffi::c_char,
        pic: *const byte,
        width: ::std::ffi::c_int,
        height: ::std::ffi::c_int,
        mipmap: qboolean,
        allowPicmip: qboolean,
        wrapClampMode: ::std::ffi::c_int,
    ) -> *mut image_t;
}
extern "C" {
    pub fn R_GetModeInfo(
        width: *mut ::std::ffi::c_int,
        height: *mut ::std::ffi::c_int,
        windowAspect: *mut f32,
        mode: ::std::ffi::c_int,
    ) -> qboolean;
}
extern "C" {
    pub fn R_SetColorMappings();
}
extern "C" {
    pub fn R_GammaCorrect(buffer: *mut byte, bufSize: ::std::ffi::c_int);
}
extern "C" {
    pub fn R_ImageList_f();
}
extern "C" {
    pub fn R_SkinList_f();
}
extern "C" {
    pub fn RB_TakeScreenshotCmd(data: *const ::std::ffi::c_void) -> *const ::std::ffi::c_void;
}
extern "C" {
    pub fn R_InitFogTable();
}
extern "C" {
    pub fn R_FogFactor(s: f32, t: f32) -> f32;
}
extern "C" {
    pub fn R_InitImages();
}
extern "C" {
    pub fn R_DeleteTextures();
}
extern "C" {
    pub fn R_SumOfUsedImages() -> ::std::ffi::c_int;
}
extern "C" {
    pub fn R_InitSkins();
}
extern "C" {
    pub fn R_GetSkinByHandle(hSkin: qhandle_t) -> *mut skin_t;
}
extern "C" {
    pub fn RE_RegisterShaderLightMap(
        name: *const ::std::ffi::c_char,
        lightmapIndex: ::std::ffi::c_int,
    ) -> qhandle_t;
}
extern "C" {
    pub fn RE_RegisterShader(name: *const ::std::ffi::c_char) -> qhandle_t;
}
extern "C" {
    pub fn RE_RegisterShaderNoMip(name: *const ::std::ffi::c_char) -> qhandle_t;
}
extern "C" {
    pub fn RE_RegisterShaderFromImage(
        name: *const ::std::ffi::c_char,
        lightmapIndex: ::std::ffi::c_int,
        image: *mut image_t,
        mipRawImage: qboolean,
    ) -> qhandle_t;
}
extern "C" {
    pub fn R_FindShader(
        name: *const ::std::ffi::c_char,
        lightmapIndex: ::std::ffi::c_int,
        mipRawImage: qboolean,
    ) -> *mut shader_t;
}
extern "C" {
    pub fn R_GetShaderByHandle(hShader: qhandle_t) -> *mut shader_t;
}
extern "C" {
    pub fn R_FindShaderByName(name: *const ::std::ffi::c_char) -> *mut shader_t;
}
extern "C" {
    pub fn R_InitShaders();
}
extern "C" {
    pub fn R_ShaderList_f();
}
extern "C" {
    pub fn R_RemapShader(
        oldShader: *const ::std::ffi::c_char,
        newShader: *const ::std::ffi::c_char,
        timeOffset: *const ::std::ffi::c_char,
    );
}
extern "C" {
    pub fn GLimp_Init();
}
extern "C" {
    pub fn GLimp_Shutdown();
}
extern "C" {
    pub fn GLimp_EndFrame();
}
extern "C" {
    pub fn GLimp_LogComment(comment: *mut ::std::ffi::c_char);
}
extern "C" {
    pub fn GLimp_SetGamma(
        red: *mut ::std::ffi::c_uchar,
        green: *mut ::std::ffi::c_uchar,
        blue: *mut ::std::ffi::c_uchar,
    );
}
extern "C" {
    pub static mut tess: shaderCommands_t;
}
extern "C" {
    pub fn RB_BeginSurface(shader: *mut shader_t, fogNum: ::std::ffi::c_int);
}
extern "C" {
    pub fn RB_EndSurface();
}
extern "C" {
    pub fn RB_CheckOverflow(verts: ::std::ffi::c_int, indexes: ::std::ffi::c_int);
}
extern "C" {
    pub fn RB_StageIteratorGeneric();
}
extern "C" {
    pub fn RB_StageIteratorSky();
}
extern "C" {
    pub fn RB_StageIteratorVertexLitTexture();
}
extern "C" {
    pub fn RB_StageIteratorLightmappedMultitexture();
}
extern "C" {
    pub fn RB_AddQuadStamp(origin: *mut vec_t, left: *mut vec_t, up: *mut vec_t, color: *mut byte);
}
extern "C" {
    pub fn RB_AddQuadStampExt(
        origin: *mut vec_t,
        left: *mut vec_t,
        up: *mut vec_t,
        color: *mut byte,
        s1: f32,
        t1: f32,
        s2: f32,
        t2: f32,
    );
}
extern "C" {
    pub fn RB_ShowImages();
}
extern "C" {
    pub fn R_AddBrushModelSurfaces(e: *mut trRefEntity_t);
}
extern "C" {
    pub fn R_AddWorldSurfaces();
}
extern "C" {
    pub fn R_inPVS(p1: *const vec_t, p2: *const vec_t) -> qboolean;
}
extern "C" {
    pub fn R_ClearFlares();
}
extern "C" {
    pub fn RB_AddFlare(
        surface: *mut ::std::ffi::c_void,
        fogNum: ::std::ffi::c_int,
        point: *mut vec_t,
        color: *mut vec_t,
        normal: *mut vec_t,
    );
}
extern "C" {
    pub fn RB_AddDlightFlares();
}
extern "C" {
    pub fn RB_RenderFlares();
}
extern "C" {
    pub fn R_DlightBmodel(bmodel: *mut bmodel_t);
}
extern "C" {
    pub fn R_SetupEntityLighting(refdef: *const trRefdef_t, ent: *mut trRefEntity_t);
}
extern "C" {
    pub fn R_TransformDlights(count: ::std::ffi::c_int, dl: *mut dlight_t, or: *mut orientationr_t);
}
extern "C" {
    pub fn R_LightForPoint(
        point: *mut vec_t,
        ambientLight: *mut vec_t,
        directedLight: *mut vec_t,
        lightDir: *mut vec_t,
    ) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn RB_ShadowTessEnd();
}
extern "C" {
    pub fn RB_ShadowFinish();
}
extern "C" {
    pub fn RB_ProjectionShadowDeform();
}
extern "C" {
    pub fn R_InitSkyTexCoords(cloudLayerHeight: f32);
}
extern "C" {
    pub fn R_SubdividePatchToGrid(
        width: ::std::ffi::c_int,
        height: ::std::ffi::c_int,
        points: *mut drawVert_t,
    ) -> *mut srfGridMesh_t;
}
extern "C" {
    pub fn R_GridInsertColumn(
        grid: *mut srfGridMesh_t,
        column: ::std::ffi::c_int,
        row: ::std::ffi::c_int,
        point: *mut vec_t,
        loderror: f32,
    ) -> *mut srfGridMesh_t;
}
extern "C" {
    pub fn R_GridInsertRow(
        grid: *mut srfGridMesh_t,
        row: ::std::ffi::c_int,
        column: ::std::ffi::c_int,
        point: *mut vec_t,
        loderror: f32,
    ) -> *mut srfGridMesh_t;
}
extern "C" {
    pub fn R_FreeSurfaceGridMesh(grid: *mut srfGridMesh_t);
}
extern "C" {
    pub fn R_MarkFragments(
        numPoints: ::std::ffi::c_int,
        points: *const vec3_t,
        projection: *const vec_t,
        maxPoints: ::std::ffi::c_int,
        pointBuffer: *mut vec_t,
        maxFragments: ::std::ffi::c_int,
        fragmentBuffer: *mut markFragment_t,
    ) -> ::std::ffi::c_int;
}
extern "C" {
    pub fn R_ToggleSmpFrame();
}
extern "C" {
    pub fn RE_ClearScene();
}
extern "C" {
    pub fn RE_AddRefEntityToScene(ent: *const refEntity_t);
}
extern "C" {
    pub fn RE_AddPolyToScene(
        hShader: qhandle_t,
        numVerts: ::std::ffi::c_int,
        verts: *const polyVert_t,
        num: ::std::ffi::c_int,
    );
}
extern "C" {
    pub fn RE_AddLightToScene(org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32);
}
extern "C" {
    pub fn RE_AddAdditiveLightToScene(org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32);
}
extern "C" {
    pub fn RE_RenderScene(fd: *const refdef_t);
}
extern "C" {
    pub fn R_AddAnimSurfaces(ent: *mut trRefEntity_t);
}
extern "C" {
    pub fn RB_SurfaceAnim(surfType: *mut md4Surface_t);
}
extern "C" {
    pub fn R_TransformModelToClip(
        src: *const vec_t,
        modelMatrix: *const f32,
        projectionMatrix: *const f32,
        eye: *mut vec_t,
        dst: *mut vec_t,
    );
}
extern "C" {
    pub fn R_TransformClipToWindow(
        clip: *const vec_t,
        view: *const viewParms_t,
        normalized: *mut vec_t,
        window: *mut vec_t,
    );
}
extern "C" {
    pub fn RB_DeformTessGeometry();
}
extern "C" {
    pub fn RB_CalcEnvironmentTexCoords(dstTexCoords: *mut f32);
}
extern "C" {
    pub fn RB_CalcFogTexCoords(dstTexCoords: *mut f32);
}
extern "C" {
    pub fn RB_CalcScrollTexCoords(scroll: *const f32, dstTexCoords: *mut f32);
}
extern "C" {
    pub fn RB_CalcRotateTexCoords(rotSpeed: f32, dstTexCoords: *mut f32);
}
extern "C" {
    pub fn RB_CalcScaleTexCoords(scale: *const f32, dstTexCoords: *mut f32);
}
extern "C" {
    pub fn RB_CalcTurbulentTexCoords(wf: *const waveForm_t, dstTexCoords: *mut f32);
}
extern "C" {
    pub fn RB_CalcTransformTexCoords(tmi: *const texModInfo_t, dstTexCoords: *mut f32);
}
extern "C" {
    pub fn RB_CalcModulateColorsByFog(dstColors: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_CalcModulateAlphasByFog(dstColors: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_CalcModulateRGBAsByFog(dstColors: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_CalcWaveAlpha(wf: *const waveForm_t, dstColors: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_CalcWaveColor(wf: *const waveForm_t, dstColors: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_CalcAlphaFromEntity(dstColors: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_CalcAlphaFromOneMinusEntity(dstColors: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_CalcStretchTexCoords(wf: *const waveForm_t, texCoords: *mut f32);
}
extern "C" {
    pub fn RB_CalcColorFromEntity(dstColors: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_CalcColorFromOneMinusEntity(dstColors: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_CalcSpecularAlpha(alphas: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_CalcDiffuseColor(colors: *mut ::std::ffi::c_uchar);
}
extern "C" {
    pub fn RB_ExecuteRenderCommands(data: *const ::std::ffi::c_void);
}
extern "C" {
    pub static mut max_polys: ::std::ffi::c_int;
}
extern "C" {
    pub static mut max_polyverts: ::std::ffi::c_int;
}
extern "C" {
    pub static mut backEndData: [*mut backEndData_t; 2usize];
}
extern "C" {
    pub fn R_GetCommandBuffer(bytes: ::std::ffi::c_int) -> *mut ::std::ffi::c_void;
}
extern "C" {
    pub fn R_SyncRenderThread();
}
extern "C" {
    pub fn R_AddDrawSurfCmd(drawSurfs: *mut drawSurf_t, numDrawSurfs: ::std::ffi::c_int);
}
extern "C" {
    pub fn RE_SetColor(rgba: *const f32);
}
extern "C" {
    pub fn RE_StretchPic(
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
}
extern "C" {
    pub fn RE_EndFrame(frontEndMsec: *mut ::std::ffi::c_int, backEndMsec: *mut ::std::ffi::c_int);
}
extern "C" {
    pub fn SaveJPG(
        filename: *mut ::std::ffi::c_char,
        quality: ::std::ffi::c_int,
        image_width: ::std::ffi::c_int,
        image_height: ::std::ffi::c_int,
        image_buffer: *mut ::std::ffi::c_uchar,
    );
}
extern "C" {
    pub fn R_InitFreeType();
}
extern "C" {
    pub fn R_DoneFreeType();
}
extern "C" {
    pub fn RE_RegisterFont(
        fontName: *const ::std::ffi::c_char,
        pointSize: ::std::ffi::c_int,
        font: *mut fontInfo_t,
    );
}
extern "C" {
    pub fn jpeg_std_error(err: *mut jpeg_error_mgr) -> *mut jpeg_error_mgr;
}
extern "C" {
    pub fn jpeg_create_compress(cinfo: j_compress_ptr);
}
extern "C" {
    pub fn jpeg_destroy_compress(cinfo: j_compress_ptr);
}
extern "C" {
    pub fn jpeg_set_defaults(cinfo: j_compress_ptr);
}
extern "C" {
    pub fn jpeg_set_quality(
        cinfo: j_compress_ptr,
        quality: ::std::ffi::c_int,
        force_baseline: boolean,
    );
}
extern "C" {
    pub fn jpeg_suppress_tables(cinfo: j_compress_ptr, suppress: boolean);
}
extern "C" {
    pub fn jpeg_finish_compress(cinfo: j_compress_ptr);
}
