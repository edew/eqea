//! tr_model.c: model loading and caching (MD3 meshes with up to three
//! LODs), the model list, tags and bounds.
//!
//! MD4 skeletal models are gone: no shipped file is one and nothing in 1.32
//! made them. An .md4 now gets the "unknown fileid" warning like any other
//! non-MD3 file, and that file's buffer is now freed (the C leaked it).
//!
//! Where this differs from the C:
//! - The C trusts the file's counts and offsets, so a bad file reads and
//!   writes past its hunk block. check_md3 now refuses it with a warning,
//!   as for a wrong version. The shipped models all pass.
//! - The C swaps every field with LittleLong/LittleFloat; on x86-64 those
//!   did nothing, and they are gone.
//! - When a lower LOD fails after a higher one loaded, the C copied the
//!   failed LOD's slot (null, or its half-loaded block) to the LODs below;
//!   now the failed slot and those below get the last good LOD.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_cmds::{RE_StretchPic, R_SyncRenderThread};
use crate::tr_flares::R_ClearFlares;
use crate::tr_init::{glConfig, R_Init};
use crate::tr_main::Renderer;

use crate::tr_scene::RE_ClearScene;
use crate::tr_shader::R_FindShader;
use q3shared::q_math::{AxisClear, VectorNormalize};
use q3shared::q_shared::{Q_strlwr, Q_strncpyz};
use std::ffi::CString;
use std::mem::offset_of;
use std::ops::Range;

const MD3_IDENT: c_int = ((b'3' as c_int) << 24) + ((b'P' as c_int) << 16) + ((b'D' as c_int) << 8) + b'I' as c_int;

/*
** R_GetModelByHandle
*/
pub(crate) fn R_GetModelByHandle(r: &mut Renderer, index: qhandle_t) -> *mut model_t {
    // out of range gets the defualt model
    if index < 1 || index >= r.tr.numModels {
        return r.tr.models[0];
    }

    r.tr.models[index as usize]
}

//===============================================================================

/*
** R_AllocModel
*/
pub(crate) unsafe fn R_AllocModel(r: &mut Renderer) -> *mut model_t {
    if r.tr.numModels == MAX_MOD_KNOWN {
        return null_mut();
    }

    let mod_ = ri!(Hunk_Alloc(size_of::<model_t>() as c_int, h_low)) as *mut model_t;
    (*mod_).index = r.tr.numModels;
    r.tr.models[r.tr.numModels as usize] = mod_;
    r.tr.numModels += 1;

    mod_
}

/*
====================
RE_RegisterModel

Loads in a model for the given name

Zero will be returned if the model fails to load.
An entry will be retained for failed models as an
optimization to prevent disk rescanning if they are
asked for again.
====================
*/
pub(crate) unsafe fn RE_RegisterModel(r: &mut Renderer, name: *const c_char) -> qhandle_t {
    let mod_: *mut model_t;
    let mut buf: *mut c_void = null_mut();
    let mut lod: c_int;
    let mut loaded: qboolean;

    if name.is_null() || *name == 0 {
        ri_printf!(PRINT_ALL, "RE_RegisterModel: NULL name\n");
        return 0;
    }

    if strlen(name) >= MAX_QPATH as usize {
        com_printf!(cs!("Model name exceeds MAX_QPATH\n"));
        return 0;
    }

    //
    // search the currently loaded models
    //
    let mut hModel: qhandle_t = 1;
    while hModel < r.tr.numModels {
        let m = r.tr.models[hModel as usize];
        if strcmp((*m).name.as_ptr(), name) == 0 {
            if (*m).type_ == MOD_BAD {
                return 0;
            }
            return hModel;
        }
        hModel += 1;
    }

    // allocate a new model_t

    mod_ = R_AllocModel(r);
    if mod_.is_null() {
        ri_printf!(PRINT_WARNING, "RE_RegisterModel: R_AllocModel() failed for '%s'\n", name);
        return 0;
    }

    // only set the name after the model has been successfully loaded
    Q_strncpyz((*mod_).name.as_mut_ptr(), name, size_of::<[c_char; 64]>() as c_int);

    // make sure the render thread is stopped
    R_SyncRenderThread(r);

    (*mod_).numLods = 0;

    //
    // load the files
    //
    let mut numLoaded = 0;

    'fail: {
        lod = MD3_MAX_LODS - 1;
        while lod >= 0 {
            let mut filename = [0 as c_char; 1024];

            strcpy(filename.as_mut_ptr(), name);

            if lod != 0 {
                let mut namebuf = [0 as c_char; 80];

                if !strrchr(filename.as_ptr(), b'.' as c_int).is_null() {
                    *strrchr(filename.as_ptr(), b'.' as c_int) = 0;
                }
                sprintf(namebuf.as_mut_ptr(), cs!("_%d.md3"), lod);
                strcat(filename.as_mut_ptr(), namebuf.as_ptr());
            }

            let len = ri!(FS_ReadFile(filename.as_ptr(), &mut buf));
            if buf.is_null() {
                lod -= 1;
                continue;
            }
            let file = std::slice::from_raw_parts(buf as *const u8, len.max(0) as usize);

            r.loadmodel = mod_;

            if md3_int(file, 0) != Some(MD3_IDENT) {
                ri_printf!(PRINT_WARNING, "RE_RegisterModel: unknown fileid for %s\n", name);
                ri!(FS_FreeFile(buf));
                break 'fail;
            }

            loaded = R_LoadMD3(r, mod_, lod, file, name);

            ri!(FS_FreeFile(buf));

            if loaded == 0 {
                if lod == 0 {
                    break 'fail;
                } else {
                    // the duplication below fills this slot too
                    lod += 1;
                    break;
                }
            } else {
                (*mod_).numLods += 1;
                numLoaded += 1;
                // if we have a valid model and are biased
                // so that we won't see any higher detail ones,
                // stop loading them
                //			if ( lod <= r_lodbias->integer ) {
                //				break;
                //			}
            }
            lod -= 1;
        }

        if numLoaded != 0 {
            // duplicate into higher lod spots that weren't
            // loaded, in case the user changes r_lodbias on the fly
            lod -= 1;
            while lod >= 0 {
                (*mod_).numLods += 1;
                (*mod_).md3[lod as usize] = (*mod_).md3[(lod + 1) as usize];
                lod -= 1;
            }

            return (*mod_).index;
        }
    }

    // fail:
    // we still keep the model_t around, so if the model name is asked for
    // again, we won't bother scanning the filesystem
    (*mod_).type_ = MOD_BAD;
    0
}

/// Reads the little-endian int at `ofs`, or None past the end.
fn md3_int(d: &[u8], ofs: usize) -> Option<i32> {
    Some(i32::from_le_bytes(d.get(ofs..ofs.checked_add(4)?)?.try_into().ok()?))
}

/// The byte range of `count` elements of `size` bytes at `ofs`, if it lies
/// in `d` and `ofs` is 4-aligned (the renderer reads the structs in place).
fn md3_array(d: &[u8], ofs: i32, count: i32, size: usize) -> Option<Range<usize>> {
    let ofs = usize::try_from(ofs).ok().filter(|o| o % 4 == 0)?;
    let end = ofs.checked_add(usize::try_from(count).ok()?.checked_mul(size)?)?;
    (end <= d.len()).then_some(ofs..end)
}

/// Checks that an MD3 file is one the renderer can read in place: every
/// count and offset in the header and the surfaces stays inside `ofsEnd`,
/// which stays inside the file; each surface has a vertex frame for each of
/// the model's frames; triangles index the surface's vertexes; and the
/// names used as C strings end in a NUL. Returns the size to copy (ofsEnd),
/// or what is wrong with the file.
fn check_md3(file: &[u8]) -> Result<usize, &'static str> {
    const BAD: &str = "is truncated or has a bad offset";
    let end = md3_int(file, offset_of!(md3Header_t, ofsEnd)).and_then(|e| usize::try_from(e).ok());
    let d = &file[..end.filter(|&e| e >= size_of::<md3Header_t>() && e <= file.len()).ok_or(BAD)?];
    let int = |ofs| md3_int(d, ofs).ok_or(BAD);
    let num_frames = int(offset_of!(md3Header_t, numFrames))?;
    md3_array(d, int(offset_of!(md3Header_t, ofsFrames))?, num_frames, size_of::<md3Frame_t>()).ok_or(BAD)?;
    let num_tags = int(offset_of!(md3Header_t, numTags))?.checked_mul(num_frames).ok_or(BAD)?;
    md3_array(d, int(offset_of!(md3Header_t, ofsTags))?, num_tags, size_of::<md3Tag_t>()).ok_or(BAD)?;

    let mut ofs = int(offset_of!(md3Header_t, ofsSurfaces))?;
    for _ in 0..int(offset_of!(md3Header_t, numSurfaces))? {
        let s = md3_array(d, ofs, 1, size_of::<md3Surface_t>()).ok_or(BAD)?.start;
        let int = |field| md3_int(d, s + field).ok_or(BAD);
        let size = int(offset_of!(md3Surface_t, ofsEnd))?;
        if size < size_of::<md3Surface_t>() as i32 {
            return Err(BAD);
        }
        let surf = &d[md3_array(d, ofs, 1, size as usize).ok_or(BAD)?];
        let array = |ofs_field, count, size| md3_array(surf, int(ofs_field)?, count, size).ok_or(BAD);

        let num_verts = int(offset_of!(md3Surface_t, numVerts))?;
        let surf_frames = int(offset_of!(md3Surface_t, numFrames))?;
        if surf_frames < num_frames {
            return Err("has a surface with fewer frames than the model");
        }
        let num_shaders = int(offset_of!(md3Surface_t, numShaders))?;
        let shaders = array(offset_of!(md3Surface_t, ofsShaders), num_shaders, size_of::<md3Shader_t>())?;
        let num_tris = int(offset_of!(md3Surface_t, numTriangles))?;
        let tris = array(offset_of!(md3Surface_t, ofsTriangles), num_tris, size_of::<md3Triangle_t>())?;
        array(offset_of!(md3Surface_t, ofsSt), num_verts, size_of::<md3St_t>())?;
        let num_xyz = num_verts.checked_mul(surf_frames).ok_or(BAD)?;
        array(offset_of!(md3Surface_t, ofsXyzNormals), num_xyz, size_of::<md3XyzNormal_t>())?;

        let name = offset_of!(md3Surface_t, name);
        let shader_names = surf[shaders].chunks_exact(size_of::<md3Shader_t>()).map(|sh| &sh[..MAX_QPATH as usize]);
        if !surf[name..name + MAX_QPATH as usize].contains(&0) || !shader_names.into_iter().all(|n| n.contains(&0)) {
            return Err("has an unterminated name");
        }
        let mut indexes = surf[tris].chunks_exact(4).map(|i| i32::from_le_bytes(i.try_into().unwrap()));
        if !indexes.all(|i| (0..num_verts).contains(&i)) {
            return Err("has a triangle index out of range");
        }
        ofs = ofs.checked_add(size).ok_or(BAD)?;
    }
    Ok(d.len())
}

/*
=================
R_LoadMD3

The file is checked with check_md3, then copied to the hunk and used in
place (x86-64 is little-endian, so the C's byte swaps are gone).
=================
*/
unsafe fn R_LoadMD3(
    r: &mut Renderer,
    mod_: *mut model_t,
    lod: c_int,
    file: &[u8],
    mod_name: *const c_char,
) -> qboolean {
    let version = md3_int(file, offset_of!(md3Header_t, version)).unwrap_or(0);
    if version != MD3_VERSION {
        ri_printf!(
            PRINT_WARNING,
            "R_LoadMD3: %s has wrong version (%i should be %i)\n",
            mod_name,
            version,
            MD3_VERSION
        );
        return qfalse;
    }
    let size = match check_md3(file) {
        Ok(size) => size,
        Err(why) => {
            ri_printf!(PRINT_WARNING, "R_LoadMD3: %s %s\n", mod_name, CString::new(why).unwrap().as_ptr());
            return qfalse;
        }
    };

    (*mod_).type_ = MOD_MESH;
    (*mod_).dataSize = (*mod_).dataSize.wrapping_add(size as c_int);
    (*mod_).md3[lod as usize] = ri!(Hunk_Alloc(size as c_int, h_low)) as *mut md3Header_t;
    let m = (*mod_).md3[lod as usize];
    std::ptr::copy_nonoverlapping(file.as_ptr(), m as *mut u8, size);

    if (*m).numFrames < 1 {
        ri_printf!(PRINT_WARNING, "R_LoadMD3: %s has no frames\n", mod_name);
        return qfalse;
    }

    let mut surf = (m as *mut byte).offset((*m).ofsSurfaces as isize) as *mut md3Surface_t;
    for _ in 0..(*m).numSurfaces {
        if (*surf).numVerts > SHADER_MAX_VERTEXES {
            ri_error!(
                ERR_DROP,
                "R_LoadMD3: %s has more than %i verts on a surface (%i)",
                mod_name,
                SHADER_MAX_VERTEXES,
                (*surf).numVerts
            );
        }
        if (*surf).numTriangles * 3 > SHADER_MAX_INDEXES {
            ri_error!(
                ERR_DROP,
                "R_LoadMD3: %s has more than %i triangles on a surface (%i)",
                mod_name,
                SHADER_MAX_INDEXES / 3,
                (*surf).numTriangles
            );
        }

        // change to surface identifier
        (*surf).ident = SF_MD3 as c_int;

        // lowercase the surface name so skin compares are faster
        Q_strlwr((*surf).name.as_mut_ptr());

        // strip off a trailing _1 or _2
        // this is a crutch for q3data being a mess
        let j = strlen((*surf).name.as_ptr());
        if j > 2 && (*surf).name[j - 2] == b'_' as c_char {
            (*surf).name[j - 2] = 0;
        }

        // register the shaders
        let shaders = (surf as *mut byte).offset((*surf).ofsShaders as isize) as *mut md3Shader_t;
        for shader in std::slice::from_raw_parts_mut(shaders, (*surf).numShaders as usize) {
            let sh = R_FindShader(r, shader.name.as_ptr(), LIGHTMAP_NONE, qtrue);
            shader.shaderIndex = if (*sh).defaultShader != 0 { 0 } else { (*sh).index };
        }

        // find the next surface
        surf = (surf as *mut byte).offset((*surf).ofsEnd as isize) as *mut md3Surface_t;
    }

    qtrue
}

//=============================================================================

/*
** RE_BeginRegistration
*/
pub(crate) unsafe fn RE_BeginRegistration(r: &mut Renderer, glconfigOut: *mut glconfig_t) {
    R_Init(r);

    *glconfigOut = glConfig;

    R_SyncRenderThread(r);

    r.tr.viewCluster = -1; // force markleafs to regenerate
    R_ClearFlares(r);
    RE_ClearScene(r);

    r.tr.registered = qtrue;

    // NOTE: this sucks, for some reason the first stretch pic is never drawn
    // without this we'd see a white flash on a level load because the very
    // first time the level shot would not be drawn
    RE_StretchPic(r, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0);
}

//=============================================================================

/*
===============
R_ModelInit
===============
*/
pub(crate) unsafe fn R_ModelInit(r: &mut Renderer) {
    // leave a space for NULL model
    r.tr.numModels = 0;

    let mod_ = R_AllocModel(r);
    (*mod_).type_ = MOD_BAD;
}

/*
================
R_Modellist_f
================
*/
pub(crate) unsafe fn R_Modellist_f(r: &mut Renderer) {
    let mut total: c_int = 0;
    let mut i = 1;
    while i < r.tr.numModels {
        let mod_ = r.tr.models[i as usize];
        let mut lods = 1;
        for j in 1..MD3_MAX_LODS as usize {
            if !(*mod_).md3[j].is_null() && (*mod_).md3[j] != (*mod_).md3[j - 1] {
                lods += 1;
            }
        }
        ri_printf!(PRINT_ALL, "%8i : (%i) %s\n", (*mod_).dataSize, lods as c_int, (*mod_).name.as_ptr());
        total = total.wrapping_add((*mod_).dataSize);
        i += 1;
    }
    ri_printf!(PRINT_ALL, "%8i : Total models\n", total);

    //#if	0		// not working right with new hunk
    //	if ( tr.world ) {
    //		ri.Printf( PRINT_ALL, "\n%8i : %s\n", tr.world->dataSize, tr.world->name );
    //	}
    //#endif
}

//=============================================================================

/*
================
R_GetTag
================
*/
unsafe fn R_GetTag(mod_: *mut md3Header_t, mut frame: c_int, tagName: *const c_char) -> *mut md3Tag_t {
    if frame >= (*mod_).numFrames {
        // it is possible to have a bad frame while changing models, so don't error
        frame = (*mod_).numFrames - 1;
    }

    let mut tag = ((mod_ as *mut byte).offset((*mod_).ofsTags as isize) as *mut md3Tag_t)
        .offset(frame.wrapping_mul((*mod_).numTags) as isize);
    let mut i = 0;
    while i < (*mod_).numTags {
        if strcmp((*tag).name.as_ptr(), tagName) == 0 {
            return tag; // found it
        }
        i += 1;
        tag = tag.add(1);
    }

    null_mut()
}

/*
================
R_LerpTag
================
*/
pub(crate) unsafe fn R_LerpTag(
    r: &mut Renderer,
    tag: *mut orientation_t,
    handle: qhandle_t,
    startFrame: c_int,
    endFrame: c_int,
    frac: f32,
    tagName: *const c_char,
) -> c_int {
    let model = R_GetModelByHandle(r, handle);
    if (*model).md3[0].is_null() {
        AxisClear((*tag).axis.as_mut_ptr());
        VectorClear(&mut (*tag).origin);
        return qfalse as c_int;
    }

    let start = R_GetTag((*model).md3[0], startFrame, tagName);
    let end = R_GetTag((*model).md3[0], endFrame, tagName);
    if start.is_null() || end.is_null() {
        AxisClear((*tag).axis.as_mut_ptr());
        VectorClear(&mut (*tag).origin);
        return qfalse as c_int;
    }

    let frontLerp = frac;
    let backLerp = 1.0f32 - frac;

    for i in 0..3 {
        (*tag).origin[i] = (*start).origin[i] * backLerp + (*end).origin[i] * frontLerp;
        (*tag).axis[0][i] = (*start).axis[0][i] * backLerp + (*end).axis[0][i] * frontLerp;
        (*tag).axis[1][i] = (*start).axis[1][i] * backLerp + (*end).axis[1][i] * frontLerp;
        (*tag).axis[2][i] = (*start).axis[2][i] * backLerp + (*end).axis[2][i] * frontLerp;
    }
    VectorNormalize((*tag).axis[0].as_mut_ptr());
    VectorNormalize((*tag).axis[1].as_mut_ptr());
    VectorNormalize((*tag).axis[2].as_mut_ptr());
    qtrue as c_int
}

/*
====================
R_ModelBounds
====================
*/
pub(crate) unsafe fn R_ModelBounds(r: &mut Renderer, handle: qhandle_t, mins: *mut vec_t, maxs: *mut vec_t) {
    let model = R_GetModelByHandle(r, handle);

    if !(*model).bmodel.is_null() {
        VectorCopy(&(*(*model).bmodel).bounds[0], mins);
        VectorCopy(&(*(*model).bmodel).bounds[1], maxs);
        return;
    }

    if (*model).md3[0].is_null() {
        VectorClear(mins);
        VectorClear(maxs);
        return;
    }

    let header = (*model).md3[0];

    let frame = (header as *mut byte).offset((*header).ofsFrames as isize) as *mut md3Frame_t;

    VectorCopy(&(*frame).bounds[0], mins);
    VectorCopy(&(*frame).bounds[1], maxs);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-frame, one-surface, one-triangle MD3, and the offsets of its
    /// surface and triangle.
    fn md3() -> (Vec<u8>, usize, usize) {
        let put = |d: &mut Vec<u8>, at: usize, v: i32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let (hdr, frame, surf) = (size_of::<md3Header_t>(), size_of::<md3Frame_t>(), size_of::<md3Surface_t>());
        let s = hdr + frame;
        let (shader, tri, st, xyz) = (surf, surf + 68, surf + 80, surf + 104);
        let end = s + xyz + 24;
        let mut d = vec![0u8; end];
        for (field, v) in [
            (offset_of!(md3Header_t, ident), MD3_IDENT),
            (offset_of!(md3Header_t, version), MD3_VERSION),
            (offset_of!(md3Header_t, numFrames), 1),
            (offset_of!(md3Header_t, numSurfaces), 1),
            (offset_of!(md3Header_t, ofsFrames), hdr as i32),
            (offset_of!(md3Header_t, ofsTags), s as i32),
            (offset_of!(md3Header_t, ofsSurfaces), s as i32),
            (offset_of!(md3Header_t, ofsEnd), end as i32),
        ] {
            put(&mut d, field, v);
        }
        for (field, v) in [
            (offset_of!(md3Surface_t, numFrames), 1),
            (offset_of!(md3Surface_t, numShaders), 1),
            (offset_of!(md3Surface_t, numVerts), 3),
            (offset_of!(md3Surface_t, numTriangles), 1),
            (offset_of!(md3Surface_t, ofsShaders), shader as i32),
            (offset_of!(md3Surface_t, ofsTriangles), tri as i32),
            (offset_of!(md3Surface_t, ofsSt), st as i32),
            (offset_of!(md3Surface_t, ofsXyzNormals), xyz as i32),
            (offset_of!(md3Surface_t, ofsEnd), (end - s) as i32),
        ] {
            put(&mut d, s + field, v);
        }
        for (i, v) in [0, 1, 2].into_iter().enumerate() {
            put(&mut d, s + tri + 4 * i, v);
        }
        (d, s, s + tri)
    }

    #[test]
    fn check_md3_bounds() {
        let (good, surf, tri) = md3();
        assert_eq!(check_md3(&good), Ok(good.len()));
        assert!(check_md3(&good[..good.len() - 1]).is_err());

        let bad = |at: usize, v: i32| {
            let mut d = good.clone();
            d[at..at + 4].copy_from_slice(&v.to_le_bytes());
            check_md3(&d)
        };
        assert!(bad(tri + 8, 3).is_err());
        assert!(bad(tri, -1).is_err());
        assert!(bad(offset_of!(md3Header_t, numSurfaces), 2).is_err());
        assert!(bad(offset_of!(md3Header_t, ofsFrames), 2).is_err());
        assert!(bad(offset_of!(md3Header_t, numTags), i32::MAX).is_err());
        assert!(bad(surf + offset_of!(md3Surface_t, numVerts), 1 << 30).is_err());
        assert!(bad(surf + offset_of!(md3Surface_t, numFrames), 0).is_err());
        assert!(bad(surf + offset_of!(md3Surface_t, ofsEnd), 4).is_err());
        let mut d = good.clone();
        d[surf + offset_of!(md3Surface_t, name)..][..MAX_QPATH as usize].fill(b'a');
        assert!(check_md3(&d).is_err());
    }
}
