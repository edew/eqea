//! tr_model.c: model loading and caching (MD3 meshes with up to three LODs,
//! MD4 skeletal models), the model list, tags and bounds.
//!
//! Found in the C (kept, defined behaviour):
//! - RE_RegisterModel: a file with an unknown ident jumps to `fail`
//!   without `ri.FS_FreeFile`, so that file buffer is never freed.
//! - RE_RegisterModel: when a lower LOD fails to load after a higher one
//!   loaded, the duplication loop starts one below the failed LOD and
//!   copies the failed slot's pointer (which R_LoadMD3 may have set before
//!   failing) downwards.
//!
//! Found in the C (undefined behaviour, stopped here): the loaders trust
//! the file's counts and offsets; a file whose offsets point past its end
//! reads and writes past the hunk block in the C. The port does the same
//! raw pointer arithmetic (it is the C's data layout), so such a file is
//! just as unsafe; the shipped models are well formed.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_main::Renderer;
use crate::tr_cmds::{RE_StretchPic, R_SyncRenderThread};
use crate::tr_flares::R_ClearFlares;
use crate::tr_init::{R_Init, glConfig};

use crate::tr_scene::RE_ClearScene;
use crate::tr_shader::R_FindShader;
use q3shared::q_math::{AxisClear, VectorNormalize};
use q3shared::q_shared::{Q_strlwr, Q_strncpyz};

const MD3_IDENT: c_int = ((b'3' as c_int) << 24) + ((b'P' as c_int) << 16) + ((b'D' as c_int) << 8) + b'I' as c_int;
const MD4_IDENT: c_int = ((b'4' as c_int) << 24) + ((b'P' as c_int) << 16) + ((b'D' as c_int) << 8) + b'I' as c_int;

/// LL(x): x = LittleLong(x)
macro_rules! LL {
    ($x:expr) => {
        $x = LittleLong($x)
    };
}

/*
** R_GetModelByHandle
*/
pub(crate) unsafe fn R_GetModelByHandle(r: &mut Renderer, index: qhandle_t) -> *mut model_t {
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
    let mut buf: *mut c_uint = null_mut();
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

            ri!(FS_ReadFile(filename.as_ptr(), addr_of_mut!(buf) as *mut *mut c_void));
            if buf.is_null() {
                lod -= 1;
                continue;
            }

            r.loadmodel = mod_;

            let ident = LittleLong(*buf as c_int);
            if ident == MD4_IDENT {
                loaded = R_LoadMD4(r, mod_, buf as *mut c_void, name);
            } else {
                if ident != MD3_IDENT {
                    ri_printf!(PRINT_WARNING, "RE_RegisterModel: unknown fileid for %s\n", name);
                    break 'fail;
                }

                loaded = R_LoadMD3(r, mod_, lod, buf as *mut c_void, name);
            }

            ri!(FS_FreeFile(buf as *mut c_void));

            if loaded == 0 {
                if lod == 0 {
                    break 'fail;
                } else {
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

/*
=================
R_LoadMD3
=================
*/
unsafe fn R_LoadMD3(r: &mut Renderer, mod_: *mut model_t, lod: c_int, buffer: *mut c_void, mod_name: *const c_char) -> qboolean {
    let pinmodel = buffer as *mut md3Header_t;

    let version = LittleLong((*pinmodel).version);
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

    (*mod_).type_ = MOD_MESH;
    let size = LittleLong((*pinmodel).ofsEnd);
    (*mod_).dataSize = (*mod_).dataSize.wrapping_add(size);
    (*mod_).md3[lod as usize] = ri!(Hunk_Alloc(size, h_low)) as *mut md3Header_t;
    let m = (*mod_).md3[lod as usize];

    Com_Memcpy(m as *mut c_void, buffer, LittleLong((*pinmodel).ofsEnd) as usize);

    LL!((*m).ident);
    LL!((*m).version);
    LL!((*m).numFrames);
    LL!((*m).numTags);
    LL!((*m).numSurfaces);
    LL!((*m).ofsFrames);
    LL!((*m).ofsTags);
    LL!((*m).ofsSurfaces);
    LL!((*m).ofsEnd);

    if (*m).numFrames < 1 {
        ri_printf!(PRINT_WARNING, "R_LoadMD3: %s has no frames\n", mod_name);
        return qfalse;
    }

    // swap all the frames
    let mut frame = (m as *mut byte).offset((*m).ofsFrames as isize) as *mut md3Frame_t;
    let mut i = 0;
    while i < (*m).numFrames {
        (*frame).radius = LittleFloat((*frame).radius);
        for j in 0..3 {
            (*frame).bounds[0][j] = LittleFloat((*frame).bounds[0][j]);
            (*frame).bounds[1][j] = LittleFloat((*frame).bounds[1][j]);
            (*frame).localOrigin[j] = LittleFloat((*frame).localOrigin[j]);
        }
        i += 1;
        frame = frame.add(1);
    }

    // swap all the tags
    let mut tag = (m as *mut byte).offset((*m).ofsTags as isize) as *mut md3Tag_t;
    i = 0;
    while i < (*m).numTags.wrapping_mul((*m).numFrames) {
        for j in 0..3 {
            (*tag).origin[j] = LittleFloat((*tag).origin[j]);
            (*tag).axis[0][j] = LittleFloat((*tag).axis[0][j]);
            (*tag).axis[1][j] = LittleFloat((*tag).axis[1][j]);
            (*tag).axis[2][j] = LittleFloat((*tag).axis[2][j]);
        }
        i += 1;
        tag = tag.add(1);
    }

    // swap all the surfaces
    let mut surf = (m as *mut byte).offset((*m).ofsSurfaces as isize) as *mut md3Surface_t;
    i = 0;
    while i < (*m).numSurfaces {
        LL!((*surf).ident);
        LL!((*surf).flags);
        LL!((*surf).numFrames);
        LL!((*surf).numShaders);
        LL!((*surf).numTriangles);
        LL!((*surf).ofsTriangles);
        LL!((*surf).numVerts);
        LL!((*surf).ofsShaders);
        LL!((*surf).ofsSt);
        LL!((*surf).ofsXyzNormals);
        LL!((*surf).ofsEnd);

        if (*surf).numVerts > SHADER_MAX_VERTEXES {
            ri_error!(
                ERR_DROP,
                "R_LoadMD3: %s has more than %i verts on a surface (%i)",
                mod_name,
                SHADER_MAX_VERTEXES,
                (*surf).numVerts
            );
        }
        if (*surf).numTriangles.wrapping_mul(3) > SHADER_MAX_INDEXES {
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
        let mut j = strlen((*surf).name.as_ptr()) as c_int;
        if j > 2 && (*surf).name[(j - 2) as usize] == b'_' as c_char {
            (*surf).name[(j - 2) as usize] = 0;
        }

        // register the shaders
        let mut shader = (surf as *mut byte).offset((*surf).ofsShaders as isize) as *mut md3Shader_t;
        j = 0;
        while j < (*surf).numShaders {
            let sh = R_FindShader(r, (*shader).name.as_ptr(), LIGHTMAP_NONE, qtrue);
            if (*sh).defaultShader != 0 {
                (*shader).shaderIndex = 0;
            } else {
                (*shader).shaderIndex = (*sh).index;
            }
            j += 1;
            shader = shader.add(1);
        }

        // swap all the triangles
        let mut tri = (surf as *mut byte).offset((*surf).ofsTriangles as isize) as *mut md3Triangle_t;
        j = 0;
        while j < (*surf).numTriangles {
            LL!((*tri).indexes[0]);
            LL!((*tri).indexes[1]);
            LL!((*tri).indexes[2]);
            j += 1;
            tri = tri.add(1);
        }

        // swap all the ST
        let mut st = (surf as *mut byte).offset((*surf).ofsSt as isize) as *mut md3St_t;
        j = 0;
        while j < (*surf).numVerts {
            (*st).st[0] = LittleFloat((*st).st[0]);
            (*st).st[1] = LittleFloat((*st).st[1]);
            j += 1;
            st = st.add(1);
        }

        // swap all the XyzNormals
        let mut xyz = (surf as *mut byte).offset((*surf).ofsXyzNormals as isize) as *mut md3XyzNormal_t;
        j = 0;
        while j < (*surf).numVerts.wrapping_mul((*surf).numFrames) {
            (*xyz).xyz[0] = LittleShort((*xyz).xyz[0]);
            (*xyz).xyz[1] = LittleShort((*xyz).xyz[1]);
            (*xyz).xyz[2] = LittleShort((*xyz).xyz[2]);

            (*xyz).normal = LittleShort((*xyz).normal);
            j += 1;
            xyz = xyz.add(1);
        }

        // find the next surface
        surf = (surf as *mut byte).offset((*surf).ofsEnd as isize) as *mut md3Surface_t;
        i += 1;
    }

    qtrue
}

/*
=================
R_LoadMD4
=================
*/
unsafe fn R_LoadMD4(r: &mut Renderer, mod_: *mut model_t, buffer: *mut c_void, mod_name: *const c_char) -> qboolean {
    let pinmodel = buffer as *mut md4Header_t;

    let version = LittleLong((*pinmodel).version);
    if version != MD4_VERSION {
        ri_printf!(
            PRINT_WARNING,
            "R_LoadMD4: %s has wrong version (%i should be %i)\n",
            mod_name,
            version,
            MD4_VERSION
        );
        return qfalse;
    }

    (*mod_).type_ = MOD_MD4;
    let size = LittleLong((*pinmodel).ofsEnd);
    (*mod_).dataSize = (*mod_).dataSize.wrapping_add(size);
    (*mod_).md4 = ri!(Hunk_Alloc(size, h_low)) as *mut md4Header_t;
    let md4 = (*mod_).md4;

    Com_Memcpy(md4 as *mut c_void, buffer, LittleLong((*pinmodel).ofsEnd) as usize);

    LL!((*md4).ident);
    LL!((*md4).version);
    LL!((*md4).numFrames);
    LL!((*md4).numBones);
    LL!((*md4).numLODs);
    LL!((*md4).ofsFrames);
    LL!((*md4).ofsLODs);
    LL!((*md4).ofsEnd);

    if (*md4).numFrames < 1 {
        ri_printf!(PRINT_WARNING, "R_LoadMD4: %s has no frames\n", mod_name);
        return qfalse;
    }

    // we don't need to swap tags in the renderer, they aren't used

    // swap all the frames
    // offsetof( md4Frame_t, bones[ md4->numBones ] )
    let frameSize: c_int = (std::mem::offset_of!(md4Frame_t, bones) as c_int)
        .wrapping_add((*md4).numBones.wrapping_mul(size_of::<md4Bone_t>() as c_int));
    let mut i: c_int = 0;
    while i < (*md4).numFrames {
        let frame = (md4 as *mut byte).offset((*md4).ofsFrames.wrapping_add(i.wrapping_mul(frameSize)) as isize)
            as *mut md4Frame_t;
        (*frame).radius = LittleFloat((*frame).radius);
        for j in 0..3 {
            (*frame).bounds[0][j] = LittleFloat((*frame).bounds[0][j]);
            (*frame).bounds[1][j] = LittleFloat((*frame).bounds[1][j]);
            (*frame).localOrigin[j] = LittleFloat((*frame).localOrigin[j]);
        }
        // j < md4->numBones * sizeof( md4Bone_t ) / 4, in size_t
        let nfloats = ((*md4).numBones as i64 as u64).wrapping_mul(size_of::<md4Bone_t>() as u64) / 4;
        let bones = (*frame).bones.as_mut_ptr() as *mut f32;
        let mut j: c_int = 0;
        while (j as i64 as u64) < nfloats {
            *bones.offset(j as isize) = LittleFloat(*bones.offset(j as isize));
            j += 1;
        }
        i += 1;
    }

    // swap all the LOD's
    let mut lod = (md4 as *mut byte).offset((*md4).ofsLODs as isize) as *mut md4LOD_t;
    let mut lodindex = 0;
    while lodindex < (*md4).numLODs {
        // swap all the surfaces
        let mut surf = (lod as *mut byte).offset((*lod).ofsSurfaces as isize) as *mut md4Surface_t;
        i = 0;
        while i < (*lod).numSurfaces {
            LL!((*surf).ident);
            LL!((*surf).numTriangles);
            LL!((*surf).ofsTriangles);
            LL!((*surf).numVerts);
            LL!((*surf).ofsVerts);
            LL!((*surf).ofsEnd);

            if (*surf).numVerts > SHADER_MAX_VERTEXES {
                ri_error!(
                    ERR_DROP,
                    "R_LoadMD3: %s has more than %i verts on a surface (%i)",
                    mod_name,
                    SHADER_MAX_VERTEXES,
                    (*surf).numVerts
                );
            }
            if (*surf).numTriangles.wrapping_mul(3) > SHADER_MAX_INDEXES {
                ri_error!(
                    ERR_DROP,
                    "R_LoadMD3: %s has more than %i triangles on a surface (%i)",
                    mod_name,
                    SHADER_MAX_INDEXES / 3,
                    (*surf).numTriangles
                );
            }

            // change to surface identifier
            (*surf).ident = SF_MD4 as c_int;

            // lowercase the surface name so skin compares are faster
            Q_strlwr((*surf).name.as_mut_ptr());

            // register the shaders
            let sh = R_FindShader(r, (*surf).shader.as_ptr(), LIGHTMAP_NONE, qtrue);
            if (*sh).defaultShader != 0 {
                (*surf).shaderIndex = 0;
            } else {
                (*surf).shaderIndex = (*sh).index;
            }

            // swap all the triangles
            let mut tri = (surf as *mut byte).offset((*surf).ofsTriangles as isize) as *mut md4Triangle_t;
            let mut j = 0;
            while j < (*surf).numTriangles {
                LL!((*tri).indexes[0]);
                LL!((*tri).indexes[1]);
                LL!((*tri).indexes[2]);
                j += 1;
                tri = tri.add(1);
            }

            // swap all the vertexes
            // FIXME
            // This makes TFC's skeletons work.  Shouldn't be necessary anymore, but left
            // in for reference.
            //v = (md4Vertex_t *) ( (byte *)surf + surf->ofsVerts + 12);
            let mut v = (surf as *mut byte).offset((*surf).ofsVerts as isize) as *mut md4Vertex_t;
            j = 0;
            while j < (*surf).numVerts {
                (*v).normal[0] = LittleFloat((*v).normal[0]);
                (*v).normal[1] = LittleFloat((*v).normal[1]);
                (*v).normal[2] = LittleFloat((*v).normal[2]);

                (*v).texCoords[0] = LittleFloat((*v).texCoords[0]);
                (*v).texCoords[1] = LittleFloat((*v).texCoords[1]);

                (*v).numWeights = LittleLong((*v).numWeights);

                let w = (*v).weights.as_mut_ptr();
                let mut k = 0;
                while k < (*v).numWeights {
                    let wk = w.offset(k as isize);
                    (*wk).boneIndex = LittleLong((*wk).boneIndex);
                    (*wk).boneWeight = LittleFloat((*wk).boneWeight);
                    (*wk).offset[0] = LittleFloat((*wk).offset[0]);
                    (*wk).offset[1] = LittleFloat((*wk).offset[1]);
                    (*wk).offset[2] = LittleFloat((*wk).offset[2]);
                    k += 1;
                }
                // FIXME
                // This makes TFC's skeletons work.  Shouldn't be necessary anymore, but left
                // in for reference.
                //v = (md4Vertex_t *)( ( byte * )&v->weights[v->numWeights] + 12 );
                v = w.offset((*v).numWeights as isize) as *mut md4Vertex_t;
                j += 1;
            }

            // find the next surface
            surf = (surf as *mut byte).offset((*surf).ofsEnd as isize) as *mut md4Surface_t;
            i += 1;
        }

        // find the next LOD
        lod = (lod as *mut byte).offset((*lod).ofsEnd as isize) as *mut md4LOD_t;
        lodindex += 1;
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
