//! tr_model.c: model loading and caching (MD3 meshes with up to three
//! LODs), the model list, tags and bounds.
//!
//! MD4 skeletal models are gone: no shipped file is one and nothing in 1.32
//! made them. An .md4 now gets the "unknown fileid" warning like any other
//! non-MD3 file, and that file's buffer is now freed (the C leaked it).
//!
//! Where this differs from the C:
//! - The C trusts the file's counts and offsets, so a bad file reads and
//!   writes past its hunk block. parse_md3 now refuses it with a warning,
//!   as for a wrong version. The shipped models all pass.
//! - The file is parsed into an owned [`Md3Model`] (little-endian reads of
//!   each field) instead of being copied to the hunk and read in place.
//! - R_GetTag with a negative frame (undefined in the C) finds no tag.
//! - The C swaps every field with LittleLong/LittleFloat; on x86-64 those
//!   did nothing, and they are gone.
//! - When a lower LOD fails after a higher one loaded, the C copied the
//!   failed LOD's slot (null, or its half-loaded block) to the LODs below;
//!   now the failed slot and those below get the last good LOD.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_cmds::{RE_StretchPic, R_SyncRenderThread};
use crate::tr_init::R_Init;
use crate::tr_scene::RE_ClearScene;
use crate::tr_shader::R_FindShader;
use q3shared::q_math::{AxisClear, VectorNormalize};
use q3shared::q_shared::{Q_strlwr, Q_strncpyz};
use std::mem::offset_of;
use std::rc::Rc;

const MD3_IDENT: c_int = ((b'3' as c_int) << 24) + ((b'P' as c_int) << 16) + ((b'D' as c_int) << 8) + b'I' as c_int;

/*
** R_GetModelByHandle
*/
pub(crate) fn R_GetModelByHandle(r: &Renderer, index: qhandle_t) -> ModelId {
    // out of range gets the defualt model
    if index < 1 || index as usize >= r.tr.models.len() {
        return 0;
    }

    index as ModelId
}

//===============================================================================

/*
** R_AllocModel
*/
pub(crate) fn R_AllocModel(r: &mut Renderer) -> Option<ModelId> {
    if r.tr.models.len() == MAX_MOD_KNOWN as usize {
        return None;
    }

    let index = r.tr.models.len();
    r.tr.models.push(model_t { index: index as c_int, ..model_t::default() });

    Some(index)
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
pub(crate) fn RE_RegisterModel(r: &mut Renderer, name: &CStr) -> qhandle_t {
    if name.to_bytes().is_empty() {
        ri_printf!(PRINT_ALL, "RE_RegisterModel: NULL name\n");
        return 0;
    }

    if name.to_bytes().len() >= MAX_QPATH as usize {
        com_printf!(c"Model name exceeds MAX_QPATH\n");
        return 0;
    }

    //
    // search the currently loaded models
    //
    for hModel in 1..r.tr.models.len() {
        let m = &r.tr.models[hModel];
        if q3core::cstr_raw::cstr(&m.name).as_c_str() == name {
            if m.type_ == MOD_BAD {
                return 0;
            }
            return hModel as qhandle_t;
        }
    }

    // allocate a new model_t

    let Some(mod_) = R_AllocModel(r) else {
        ri_printf!(PRINT_WARNING, "RE_RegisterModel: R_AllocModel() failed for '%s'\n", name);
        return 0;
    };

    // only set the name after the model has been successfully loaded
    Q_strncpyz(&mut r.tr.models[mod_].name, name);

    // make sure the render thread is stopped
    R_SyncRenderThread(r);

    r.tr.models[mod_].numLods = 0;

    //
    // load the files
    //
    let mut numLoaded = 0;
    let mut failed = false;
    let mut lod = MD3_MAX_LODS - 1;

    while lod >= 0 {
        let mut filename: Vec<u8> = name.to_bytes().to_vec();

        if lod != 0 {
            if let Some(dot) = filename.iter().rposition(|&c| c == b'.') {
                filename.truncate(dot);
            }
            filename.extend_from_slice(format!("_{}.md3", lod).as_bytes());
        }

        let Some(file) = ri!(FS_ReadFile(&CString::new(filename).unwrap_or_default())) else {
            lod -= 1;
            continue;
        };

        if md3_int(&file, 0) != Some(MD3_IDENT) {
            ri_printf!(PRINT_WARNING, "RE_RegisterModel: unknown fileid for %s\n", name);
            failed = true;
            break;
        }

        let loaded = R_LoadMD3(r, mod_, lod, &file, name);

        if !loaded {
            if lod == 0 {
                failed = true;
                break;
            } else {
                // the duplication below fills this slot too
                lod += 1;
                break;
            }
        } else {
            r.tr.models[mod_].numLods += 1;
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

    if !failed && numLoaded != 0 {
        // duplicate into higher lod spots that weren't
        // loaded, in case the user changes r_lodbias on the fly
        lod -= 1;
        while lod >= 0 {
            let m = &mut r.tr.models[mod_];
            m.numLods += 1;
            m.md3[lod as usize] = m.md3[(lod + 1) as usize].clone();
            lod -= 1;
        }

        return r.tr.models[mod_].index;
    }

    // fail:
    // we still keep the model_t around, so if the model name is asked for
    // again, we won't bother scanning the filesystem
    r.tr.models[mod_].type_ = MOD_BAD;
    0
}

/// Reads the little-endian int at `ofs`, or None past the end.
fn md3_int(d: &[u8], ofs: usize) -> Option<i32> {
    Some(i32::from_le_bytes(d.get(ofs..ofs.checked_add(4)?)?.try_into().ok()?))
}

const BAD: &str = "is truncated or has a bad offset";

/// A cursor over the little-endian fields of an MD3 file: every read is
/// bounds-checked
struct Rd<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Rd<'a> {
    fn at(d: &'a [u8], p: usize) -> Result<Rd<'a>, &'static str> {
        if p <= d.len() {
            Ok(Rd { d, p })
        } else {
            Err(BAD)
        }
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], &'static str> {
        let end = self.p.checked_add(N).ok_or(BAD)?;
        let b = self.d.get(self.p..end).ok_or(BAD)?;
        self.p = end;
        b.try_into().map_err(|_| BAD)
    }

    fn i32(&mut self) -> Result<i32, &'static str> {
        Ok(i32::from_le_bytes(self.take()?))
    }

    fn i16(&mut self) -> Result<i16, &'static str> {
        Ok(i16::from_le_bytes(self.take()?))
    }

    fn f32(&mut self) -> Result<f32, &'static str> {
        Ok(f32::from_le_bytes(self.take()?))
    }

    fn vec3(&mut self) -> Result<vec3_t, &'static str> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }

    fn name<const N: usize>(&mut self) -> Result<[c_char; N], &'static str> {
        Ok(self.take::<N>()?.map(|b| b as c_char))
    }
}

/// The byte offset of `count` elements of `size` bytes at `ofs`, if they
/// lie in `d`.
fn md3_array(d: &[u8], ofs: i32, count: i32, size: usize) -> Result<usize, &'static str> {
    let ofs = usize::try_from(ofs).map_err(|_| BAD)?;
    let end = ofs.checked_add(usize::try_from(count).map_err(|_| BAD)?.checked_mul(size).ok_or(BAD)?).ok_or(BAD)?;
    if end <= d.len() {
        Ok(ofs)
    } else {
        Err(BAD)
    }
}

/// Parses an MD3 file into its model: every count and offset in the header
/// and the surfaces must stay inside `ofsEnd`, which stays inside the file;
/// each surface has a vertex frame for each of the model's frames;
/// triangles index the surface's vertexes; and the names end in a NUL.
/// Returns the model and the size of its data (ofsEnd), or what is wrong
/// with the file.
fn parse_md3(file: &[u8]) -> Result<(Md3Model, usize), &'static str> {
    let end = md3_int(file, offset_of!(md3Header_t, ofsEnd)).and_then(|e| usize::try_from(e).ok());
    let d = &file[..end.filter(|&e| e >= size_of::<md3Header_t>() && e <= file.len()).ok_or(BAD)?];

    let mut h = Rd::at(d, 0)?;
    let header = md3Header_t {
        ident: h.i32()?,
        version: h.i32()?,
        name: h.name()?,
        flags: h.i32()?,
        numFrames: h.i32()?,
        numTags: h.i32()?,
        numSurfaces: h.i32()?,
        numSkins: h.i32()?,
        ofsFrames: h.i32()?,
        ofsTags: h.i32()?,
        ofsSurfaces: h.i32()?,
        ofsEnd: h.i32()?,
    };

    let num_frames = header.numFrames;
    let ofs = md3_array(d, header.ofsFrames, num_frames, size_of::<md3Frame_t>())?;
    let mut rd = Rd::at(d, ofs)?;
    let mut frames = Vec::new();
    for _ in 0..num_frames {
        frames.push(md3Frame_t {
            bounds: [rd.vec3()?, rd.vec3()?],
            localOrigin: rd.vec3()?,
            radius: rd.f32()?,
            name: rd.name()?,
        });
    }

    let num_tags = header.numTags.checked_mul(num_frames).ok_or(BAD)?;
    let ofs = md3_array(d, header.ofsTags, num_tags, size_of::<md3Tag_t>())?;
    let mut rd = Rd::at(d, ofs)?;
    let mut tags = Vec::new();
    for _ in 0..num_tags {
        tags.push(md3Tag_t {
            name: rd.name()?,
            origin: rd.vec3()?,
            axis: [rd.vec3()?, rd.vec3()?, rd.vec3()?],
        });
    }

    let mut ofs = header.ofsSurfaces;
    let mut surfaces = Vec::new();
    for _ in 0..header.numSurfaces {
        let s = md3_array(d, ofs, 1, size_of::<md3Surface_t>())?;
        let mut rd = Rd::at(d, s)?;
        let sh = md3Surface_t {
            ident: rd.i32()?,
            name: rd.name()?,
            flags: rd.i32()?,
            numFrames: rd.i32()?,
            numShaders: rd.i32()?,
            numVerts: rd.i32()?,
            numTriangles: rd.i32()?,
            ofsTriangles: rd.i32()?,
            ofsShaders: rd.i32()?,
            ofsSt: rd.i32()?,
            ofsXyzNormals: rd.i32()?,
            ofsEnd: rd.i32()?,
        };
        let size = sh.ofsEnd;
        if size < size_of::<md3Surface_t>() as i32 {
            return Err(BAD);
        }
        md3_array(d, ofs, 1, size as usize)?;
        let surf = &d[s..s + size as usize];

        if sh.numFrames < num_frames {
            return Err("has a surface with fewer frames than the model");
        }

        let at = md3_array(surf, sh.ofsShaders, sh.numShaders, size_of::<md3Shader_t>())?;
        let mut rd = Rd::at(surf, at)?;
        let mut shaders = Vec::new();
        for _ in 0..sh.numShaders {
            shaders.push(md3Shader_t { name: rd.name()?, shaderIndex: rd.i32()? });
        }

        let at = md3_array(surf, sh.ofsTriangles, sh.numTriangles, size_of::<md3Triangle_t>())?;
        let mut rd = Rd::at(surf, at)?;
        let mut triangles = Vec::new();
        for _ in 0..sh.numTriangles {
            triangles.push(md3Triangle_t { indexes: [rd.i32()?, rd.i32()?, rd.i32()?] });
        }

        let at = md3_array(surf, sh.ofsSt, sh.numVerts, size_of::<md3St_t>())?;
        let mut rd = Rd::at(surf, at)?;
        let mut st = Vec::new();
        for _ in 0..sh.numVerts {
            st.push(md3St_t { st: [rd.f32()?, rd.f32()?] });
        }

        let num_xyz = sh.numVerts.checked_mul(sh.numFrames).ok_or(BAD)?;
        let at = md3_array(surf, sh.ofsXyzNormals, num_xyz, size_of::<md3XyzNormal_t>())?;
        let mut rd = Rd::at(surf, at)?;
        let mut xyzNormals = Vec::new();
        for _ in 0..num_xyz {
            xyzNormals.push(md3XyzNormal_t { xyz: [rd.i16()?, rd.i16()?, rd.i16()?], normal: rd.i16()? });
        }

        if !sh.name.contains(&0) || !shaders.iter().all(|s| s.name.contains(&0)) {
            return Err("has an unterminated name");
        }
        if !triangles.iter().all(|t| t.indexes.iter().all(|i| (0..sh.numVerts).contains(i))) {
            return Err("has a triangle index out of range");
        }
        surfaces.push(Md3Surface { header: sh, shaders, triangles, st, xyzNormals });
        ofs = ofs.checked_add(size).ok_or(BAD)?;
    }
    Ok((Md3Model { header, frames, tags, surfaces }, d.len()))
}

/*
=================
R_LoadMD3

The file is parsed with parse_md3 (x86-64 is little-endian, so the C's
byte swaps are gone) into an owned Md3Model.
=================
*/
fn R_LoadMD3(r: &mut Renderer, mod_: ModelId, lod: c_int, file: &[u8], mod_name: &CStr) -> bool {
    let version = md3_int(file, offset_of!(md3Header_t, version)).unwrap_or(0);
    if version != MD3_VERSION {
        ri_printf!(
            PRINT_WARNING,
            "R_LoadMD3: %s has wrong version (%i should be %i)\n",
            mod_name,
            version,
            MD3_VERSION
        );
        return false;
    }
    let (mut m, size) = match parse_md3(file) {
        Ok(m) => m,
        Err(why) => {
            ri_printf!(PRINT_WARNING, "R_LoadMD3: %s %s\n", mod_name, CString::new(why).unwrap());
            return false;
        }
    };

    r.tr.models[mod_].type_ = MOD_MESH;
    r.tr.models[mod_].dataSize = r.tr.models[mod_].dataSize.wrapping_add(size as c_int);

    if m.header.numFrames < 1 {
        ri_printf!(PRINT_WARNING, "R_LoadMD3: %s has no frames\n", mod_name);
        return false;
    }

    for surf in &mut m.surfaces {
        if surf.header.numVerts > SHADER_MAX_VERTEXES {
            ri_error!(
                ERR_DROP,
                "R_LoadMD3: %s has more than %i verts on a surface (%i)",
                mod_name,
                SHADER_MAX_VERTEXES,
                surf.header.numVerts
            );
        }
        if surf.header.numTriangles * 3 > SHADER_MAX_INDEXES {
            ri_error!(
                ERR_DROP,
                "R_LoadMD3: %s has more than %i triangles on a surface (%i)",
                mod_name,
                SHADER_MAX_INDEXES / 3,
                surf.header.numTriangles
            );
        }

        // lowercase the surface name so skin compares are faster
        Q_strlwr(&mut surf.header.name);

        // strip off a trailing _1 or _2
        // this is a crutch for q3data being a mess
        let name = &mut surf.header.name;
        let j = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        if j > 2 && name[j - 2] == b'_' as c_char {
            name[j - 2] = 0;
        }

        // register the shaders
        for shader in &mut surf.shaders {
            let sh = R_FindShader(r, &q3core::cstr_raw::cstr(&shader.name), LIGHTMAP_NONE, qtrue);
            let sh = &r.tr.shaders[sh];
            shader.shaderIndex = if sh.defaultShader != 0 { 0 } else { sh.index };
        }
    }

    r.tr.models[mod_].md3[lod as usize] = Some(Rc::new(m));
    true
}

//=============================================================================

/*
** RE_BeginRegistration
*/
pub(crate) fn RE_BeginRegistration(r: &mut Renderer, glconfigOut: &mut glconfig_t) {
    R_Init(r);

    *glconfigOut = r.glConfig;

    R_SyncRenderThread(r);

    r.tr.viewCluster = -1; // force markleafs to regenerate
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
pub(crate) fn R_ModelInit(r: &mut Renderer) {
    // leave a space for NULL model
    r.tr.models.clear();

    let mod_ = R_AllocModel(r).expect("R_AllocModel: no room for the null model");
    r.tr.models[mod_].type_ = MOD_BAD;
}

/*
================
R_Modellist_f
================
*/
pub(crate) fn R_Modellist_f(r: &mut Renderer) {
    let mut total: c_int = 0;
    for i in 1..r.tr.models.len() {
        let mod_ = &r.tr.models[i];
        let mut lods = 1;
        for j in 1..MD3_MAX_LODS as usize {
            let differs = match (&mod_.md3[j], &mod_.md3[j - 1]) {
                (None, _) => false,
                (Some(_), None) => true,
                (Some(a), Some(b)) => !Rc::ptr_eq(a, b),
            };
            if differs {
                lods += 1;
            }
        }
        ri_printf!(PRINT_ALL, "%8i : (%i) %s\n", mod_.dataSize, lods as c_int, mod_.name);
        total = total.wrapping_add(mod_.dataSize);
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
fn R_GetTag(mod_: &Md3Model, mut frame: c_int, tagName: &CStr) -> Option<md3Tag_t> {
    if frame >= mod_.header.numFrames {
        // it is possible to have a bad frame while changing models, so don't error
        frame = mod_.header.numFrames - 1;
    }

    let numTags = mod_.header.numTags;
    let first = usize::try_from(frame.wrapping_mul(numTags)).ok()?;
    let tags = mod_.tags.get(first..first + numTags as usize)?;
    tags.iter().find(|tag| q3core::cstr_raw::cstr(&tag.name).as_c_str() == tagName).copied() // found it
}

/*
================
R_LerpTag
================
*/
pub(crate) fn R_LerpTag(
    r: &mut Renderer,
    tag: &mut orientation_t,
    handle: qhandle_t,
    startFrame: c_int,
    endFrame: c_int,
    frac: f32,
    tagName: &CStr,
) -> c_int {
    let model = R_GetModelByHandle(r, handle);
    let Some(md3) = r.tr.models[model].md3[0].clone() else {
        AxisClear(&mut tag.axis);
        VectorClear(&mut tag.origin);
        return qfalse as c_int;
    };

    let (Some(start), Some(end)) = (R_GetTag(&md3, startFrame, tagName), R_GetTag(&md3, endFrame, tagName)) else {
        AxisClear(&mut tag.axis);
        VectorClear(&mut tag.origin);
        return qfalse as c_int;
    };

    let frontLerp = frac;
    let backLerp = 1.0f32 - frac;

    for i in 0..3 {
        tag.origin[i] = start.origin[i] * backLerp + end.origin[i] * frontLerp;
        tag.axis[0][i] = start.axis[0][i] * backLerp + end.axis[0][i] * frontLerp;
        tag.axis[1][i] = start.axis[1][i] * backLerp + end.axis[1][i] * frontLerp;
        tag.axis[2][i] = start.axis[2][i] * backLerp + end.axis[2][i] * frontLerp;
    }
    VectorNormalize(&mut tag.axis[0]);
    VectorNormalize(&mut tag.axis[1]);
    VectorNormalize(&mut tag.axis[2]);
    qtrue as c_int
}

/*
====================
R_ModelBounds
====================
*/
pub(crate) fn R_ModelBounds(r: &mut Renderer, handle: qhandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) {
    let model = &r.tr.models[R_GetModelByHandle(r, handle)];

    if let Some(bmodel) = &model.bmodel {
        VectorCopy(&bmodel.bounds[0], mins);
        VectorCopy(&bmodel.bounds[1], maxs);
        return;
    }

    let Some(md3) = &model.md3[0] else {
        VectorClear(mins);
        VectorClear(maxs);
        return;
    };

    let frame = &md3.frames[0];

    VectorCopy(&frame.bounds[0], mins);
    VectorCopy(&frame.bounds[1], maxs);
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
    fn parse_md3_bounds() {
        let (good, surf, tri) = md3();
        assert_eq!(parse_md3(&good).map(|m| m.1), Ok(good.len()));
        assert!(parse_md3(&good[..good.len() - 1]).is_err());

        let bad = |at: usize, v: i32| {
            let mut d = good.clone();
            d[at..at + 4].copy_from_slice(&v.to_le_bytes());
            parse_md3(&d).map(|m| m.1)
        };
        assert!(bad(tri + 8, 3).is_err());
        assert!(bad(tri, -1).is_err());
        assert!(bad(offset_of!(md3Header_t, numSurfaces), 2).is_err());
        assert!(bad(offset_of!(md3Header_t, numTags), i32::MAX).is_err());
        assert!(bad(surf + offset_of!(md3Surface_t, numVerts), 1 << 30).is_err());
        assert!(bad(surf + offset_of!(md3Surface_t, numFrames), 0).is_err());
        assert!(bad(surf + offset_of!(md3Surface_t, ofsEnd), 4).is_err());
        let mut d = good.clone();
        d[surf + offset_of!(md3Surface_t, name)..][..MAX_QPATH as usize].fill(b'a');
        assert!(parse_md3(&d).map(|m| m.1).is_err());
    }
}

#[cfg(test)]
#[path = "fuzz_parse.rs"]
mod fuzz_parse;
