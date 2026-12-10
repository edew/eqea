//! tr_animation.c: MD4 skeletal models (adding their surfaces to the view
//! and deforming their vertexes by the lerped bones in the back end).
//!
//! All bones should be an identity orientation to display the mesh exactly
//! as it is specified. For all other frames, the bones represent the
//! transformation from the orientation of the bone in the base frame to the
//! orientation in this frame.
//!
//! Found in the C (kept, it is defined): RB_SurfaceAnim offsets the
//! indexes by `baseIndex` (tess.numIndexes) where it means `baseVertex`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_main::Renderer;

use crate::tr_main::{R_AddDrawSurf};

use crate::tr_shader::R_GetShaderByHandle;
use crate::tr_surface::RB_CheckOverflow;

pub(crate) unsafe fn R_AddAnimSurfaces(r: &mut Renderer, _ent: *mut trRefEntity_t) {
    let header: *mut md4Header_t = (*r.tr.currentModel).md4;
    let lod = (header as *mut byte).offset((*header).ofsLODs as isize) as *mut md4LOD_t;

    let mut surface = (lod as *mut byte).offset((*lod).ofsSurfaces as isize) as *mut md4Surface_t;
    let mut i = 0;
    while i < (*lod).numSurfaces {
        let shader = R_GetShaderByHandle(r, (*surface).shaderIndex);
        R_AddDrawSurf(r, surface as *mut c_void as *mut surfaceType_t, shader, 0 /*fogNum*/, qfalse as c_int);
        surface = (surface as *mut byte).offset((*surface).ofsEnd as isize) as *mut md4Surface_t;
        i += 1;
    }
}

pub(crate) unsafe fn RB_SurfaceAnim(r: &mut Renderer, surface: *mut md4Surface_t) {
    let frontlerp: f32;
    let backlerp: f32;
    let mut bones: [md4Bone_t; MD4_MAX_BONES as usize] = zeroed();
    let bonePtr: *mut md4Bone_t;

    if (*r.backEnd.currentEntity).e.oldframe == (*r.backEnd.currentEntity).e.frame {
        backlerp = 0.0;
        frontlerp = 1.0;
    } else {
        backlerp = (*r.backEnd.currentEntity).e.backlerp;
        frontlerp = 1.0f32 - backlerp;
    }
    let header = (surface as *mut byte).offset((*surface).ofsHeader as isize) as *mut md4Header_t;

    // offsetof( md4Frame_t, bones[ header->numBones ] )
    let frameSize: c_int = (std::mem::offset_of!(md4Frame_t, bones) as c_int)
        .wrapping_add((*header).numBones.wrapping_mul(size_of::<md4Bone_t>() as c_int));

    let frame = (header as *mut byte).offset(
        (*header).ofsFrames.wrapping_add((*r.backEnd.currentEntity).e.frame.wrapping_mul(frameSize)) as isize,
    ) as *mut md4Frame_t;
    let oldFrame = (header as *mut byte).offset(
        (*header).ofsFrames.wrapping_add((*r.backEnd.currentEntity).e.oldframe.wrapping_mul(frameSize)) as isize,
    ) as *mut md4Frame_t;

    RB_CheckOverflow(r, (*surface).numVerts, (*surface).numTriangles.wrapping_mul(3));

    let triangles = (surface as *mut byte).offset((*surface).ofsTriangles as isize) as *mut c_int;
    let indexes = (*surface).numTriangles.wrapping_mul(3);
    let baseIndex = r.tess.numIndexes;
    let baseVertex = r.tess.numVertexes;
    let mut j = 0;
    while j < indexes {
        r.tess.indexes[(baseIndex + j) as usize] = baseIndex.wrapping_add(*triangles.offset(j as isize)) as glIndex_t;
        j += 1;
    }
    r.tess.numIndexes += indexes;

    //
    // lerp all the needed bones
    //
    if backlerp == 0.0 {
        // no lerping needed
        bonePtr = (*frame).bones.as_mut_ptr();
    } else {
        bonePtr = bones.as_mut_ptr();
        let dst = bonePtr as *mut f32;
        let a = (*frame).bones.as_mut_ptr() as *mut f32;
        let b = (*oldFrame).bones.as_mut_ptr() as *mut f32;
        let mut i = 0;
        while i < (*header).numBones.wrapping_mul(12) {
            *dst.offset(i as isize) = frontlerp * *a.offset(i as isize) + backlerp * *b.offset(i as isize);
            i += 1;
        }
    }

    //
    // deform the vertexes by the lerped bones
    //
    let numVerts = (*surface).numVerts;
    // FIXME
    // This makes TFC's skeletons work.  Shouldn't be necessary anymore, but left
    // in for reference.
    //v = (md4Vertex_t *) ((byte *)surface + surface->ofsVerts + 12);
    let mut v = (surface as *mut byte).offset((*surface).ofsVerts as isize) as *mut md4Vertex_t;
    j = 0;
    while j < numVerts {
        let mut tempVert: vec3_t = [0.0; 3];
        let mut tempNormal: vec3_t = [0.0; 3];

        VectorClear(&mut tempVert);
        VectorClear(&mut tempNormal);
        let mut w = (*v).weights.as_mut_ptr();
        let mut k = 0;
        while k < (*v).numWeights {
            let bone = bonePtr.offset((*w).boneIndex as isize);
            let m = &(*bone).matrix;

            tempVert[0] += (*w).boneWeight * (DotProduct(&m[0], &(*w).offset) + m[0][3]);
            tempVert[1] += (*w).boneWeight * (DotProduct(&m[1], &(*w).offset) + m[1][3]);
            tempVert[2] += (*w).boneWeight * (DotProduct(&m[2], &(*w).offset) + m[2][3]);

            tempNormal[0] += (*w).boneWeight * DotProduct(&m[0], &(*v).normal);
            tempNormal[1] += (*w).boneWeight * DotProduct(&m[1], &(*v).normal);
            tempNormal[2] += (*w).boneWeight * DotProduct(&m[2], &(*v).normal);
            k += 1;
            w = w.add(1);
        }

        let n = (baseVertex + j) as usize;
        r.tess.xyz[n][0] = tempVert[0];
        r.tess.xyz[n][1] = tempVert[1];
        r.tess.xyz[n][2] = tempVert[2];

        r.tess.normal[n][0] = tempNormal[0];
        r.tess.normal[n][1] = tempNormal[1];
        r.tess.normal[n][2] = tempNormal[2];

        r.tess.texCoords[n][0][0] = (*v).texCoords[0];
        r.tess.texCoords[n][0][1] = (*v).texCoords[1];

        // FIXME
        // This makes TFC's skeletons work.  Shouldn't be necessary anymore, but left
        // in for reference.
        //v = (md4Vertex_t *)( ( byte * )&v->weights[v->numWeights] + 12 );
        v = (*v).weights.as_mut_ptr().offset((*v).numWeights as isize) as *mut md4Vertex_t;
        j += 1;
    }

    r.tess.numVertexes += (*surface).numVerts;
}
