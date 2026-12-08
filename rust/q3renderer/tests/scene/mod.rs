//! Scene building for the back end tests (tr_backend, tr_surface, tr_shade,
//! tr_shade_calc): extra files over the paks (synthetic shader scripts),
//! scenes of entities, polys, dynamic lights and 2D drawn on both
//! renderers, and a comparison of the back end's globals (backEnd, tess,
//! glState) after each frame, on top of the GL call logs the harness
//! compares.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(dead_code, non_snake_case, static_mut_refs)]

use crate::common::*;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr::addr_of;
use std::sync::Mutex;

extern "C" {
    // the port's globals
    static mut backEnd: backEndState_t;
    static mut tess: shaderCommands_t;
    static mut glState: glstate_t;
    static mut tr: trGlobals_t;
}

// ---- files over the paks

static OVERLAY: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());

unsafe extern "C" fn ov_read(name: *const c_char, data: *mut *mut c_void) -> c_int {
    let n = CStr::from_ptr(name).to_string_lossy().replace('\\', "/").to_lowercase();
    let found = OVERLAY.lock().unwrap().iter().find(|(f, _)| *f == n).map(|(_, d)| d.clone());
    let v = match found {
        Some(v) => v,
        None => {
            let Some(p) = paks() else { return -1 };
            if data.is_null() {
                return p.len(&n).map_or(-1, |l| l as c_int);
            }
            match p.read(&n) {
                Some(v) => v,
                None => return -1,
            }
        }
    };
    if !data.is_null() {
        let b = q3shared::libc::malloc(v.len() + 1) as *mut u8;
        std::ptr::copy_nonoverlapping(v.as_ptr(), b, v.len());
        *b.add(v.len()) = 0;
        *data = b as *mut c_void;
    }
    v.len() as c_int
}

unsafe extern "C" fn ov_list(dir: *const c_char, ext: *const c_char, count: *mut c_int) -> *mut c_char {
    *count = 0;
    let Some(p) = paks() else { return std::ptr::null_mut() };
    let d = CStr::from_ptr(dir).to_string_lossy().to_lowercase();
    let e = CStr::from_ptr(ext).to_string_lossy().to_lowercase();
    let mut l = p.list(&d, &e);
    for (f, _) in OVERLAY.lock().unwrap().iter() {
        if let Some(rest) = f.strip_prefix(&format!("{d}/")) {
            if rest.ends_with(&e) && !rest.contains('/') {
                l.push(rest.to_string());
            }
        }
    }
    if l.is_empty() {
        return std::ptr::null_mut();
    }
    let total: usize = l.iter().map(|s| s.len() + 1).sum();
    let b = q3shared::libc::malloc(total) as *mut u8;
    let mut o = 0;
    for s in &l {
        std::ptr::copy_nonoverlapping(s.as_ptr(), b.add(o), s.len());
        *b.add(o + s.len()) = 0;
        o += s.len() + 1;
    }
    *count = l.len() as c_int;
    b as *mut c_char
}

/// Serves `files` (name, contents) over the paks from the next
/// Renderers::init on; ListFiles lists them too.
pub fn overlay(files: &[(&str, &[u8])]) {
    *OVERLAY.lock().unwrap() = files.iter().map(|(n, d)| (n.to_lowercase(), d.to_vec())).collect();
    unsafe { FS_OVERRIDE = Some((ov_read, ov_list)) };
}

// ---- scenes

/// A dynamic light.
#[derive(Clone, Copy, Debug)]
pub struct Dlight {
    pub origin: [f32; 3],
    pub intensity: f32,
    pub color: [f32; 3],
    pub additive: bool,
}

/// One 2D call.
#[derive(Clone, Copy, Debug)]
pub enum Draw2D {
    Color(Option<[f32; 4]>),
    Pic { x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, shader: qhandle_t },
}

/// What one RenderScene gets, then 2D.
#[derive(Clone)]
pub struct Scene {
    pub refdef: refdef_t,
    pub entities: Vec<refEntity_t>,
    /// shader, vertexes (one poly each)
    pub polys: Vec<(qhandle_t, Vec<polyVert_t>)>,
    pub dlights: Vec<Dlight>,
    /// RenderScene at all (false: 2D only)
    pub render: bool,
    pub draw2d: Vec<Draw2D>,
}

impl Scene {
    pub fn new(refdef: refdef_t) -> Scene {
        Scene { refdef, entities: Vec::new(), polys: Vec::new(), dlights: Vec::new(), render: true, draw2d: Vec::new() }
    }

    /// ClearScene, the adds, RenderScene, the 2D (inside BeginFrame /
    /// EndFrame).
    pub unsafe fn submit(&self, re: &refexport_t) {
        if self.render {
            re.ClearScene.unwrap()();
            for e in &self.entities {
                re.AddRefEntityToScene.unwrap()(e);
            }
            for (sh, v) in &self.polys {
                re.AddPolyToScene.unwrap()(*sh, v.len() as c_int, v.as_ptr(), 1);
            }
            for l in &self.dlights {
                let f = if l.additive { re.AddAdditiveLightToScene.unwrap() } else { re.AddLightToScene.unwrap() };
                f(l.origin.as_ptr(), l.intensity, l.color[0], l.color[1], l.color[2]);
            }
            re.RenderScene.unwrap()(&self.refdef);
        }
        for d in &self.draw2d {
            match *d {
                Draw2D::Color(c) => re.SetColor.unwrap()(c.as_ref().map_or(std::ptr::null(), |c| c.as_ptr())),
                Draw2D::Pic { x, y, w, h, s1, t1, s2, t2, shader } => {
                    re.DrawStretchPic.unwrap()(x, y, w, h, s1, t1, s2, t2, shader)
                }
            }
        }
    }
}

/// A frame of `scene` on both sides, then the globals compared.
pub fn frame(r: &Renderers, what: &str, scene: &Scene) -> bool {
    let e = r.frame(what, |re| unsafe { scene.submit(re) });
    check_globals(what);
    e
}

/// A quad poly facing -x at `o` (size `s`), colours from `rgba`.
pub fn quad(shader: qhandle_t, o: [f32; 3], s: f32, rgba: [u8; 4]) -> (qhandle_t, Vec<polyVert_t>) {
    let c = |dy: f32, dz: f32, st: [f32; 2], k: u8| polyVert_t {
        xyz: [o[0], o[1] + dy, o[2] + dz],
        st,
        modulate: [rgba[0].wrapping_add(k), rgba[1], rgba[2].wrapping_sub(k), rgba[3]],
    };
    (shader, vec![c(-s, -s, [0.0, 1.0], 0), c(-s, s, [0.0, 0.0], 40), c(s, s, [1.0, 0.0], 80), c(s, -s, [1.0, 1.0], 120)])
}

// ---- globals

fn f(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

fn or_words(o: &orientationr_t) -> Vec<u32> {
    let mut w = f(&o.origin);
    for a in &o.axis {
        w.extend(f(a));
    }
    w.extend(f(&o.viewOrigin));
    w.extend(f(&o.modelMatrix));
    w
}

fn plane_words(p: &cplane_t) -> Vec<u32> {
    let mut w = f(&p.normal);
    w.push(p.dist.to_bits());
    w.push(p.type_ as u32);
    w.push(p.signbits as u32);
    w
}

fn vp_words(v: &viewParms_t) -> Vec<u32> {
    let mut w = or_words(&v.or);
    w.extend(or_words(&v.world));
    w.extend(f(&v.pvsOrigin));
    w.extend([v.isPortal, v.isMirror, v.frameSceneNum as u32, v.frameCount as u32]);
    w.extend(plane_words(&v.portalPlane));
    w.extend([v.viewportX as u32, v.viewportY as u32, v.viewportWidth as u32, v.viewportHeight as u32]);
    w.extend(f(&[v.fovX, v.fovY]));
    w.extend(f(&v.projectionMatrix));
    for p in &v.frustum {
        w.extend(plane_words(p));
    }
    w.extend(f(&v.visBounds[0]));
    w.extend(f(&v.visBounds[1]));
    w.push(v.zFar.to_bits());
    w
}

fn refdef_words(d: &trRefdef_t) -> Vec<u32> {
    let mut w = vec![d.x as u32, d.y as u32, d.width as u32, d.height as u32];
    w.extend(f(&[d.fov_x, d.fov_y]));
    w.extend(f(&d.vieworg));
    for a in &d.viewaxis {
        w.extend(f(a));
    }
    w.extend([d.time as u32, d.rdflags as u32]);
    w.extend(d.areamask.iter().map(|&b| b as u32));
    w.extend([d.areamaskModified, d.floatTime.to_bits()]);
    w.extend(d.text.iter().flatten().map(|&b| b as u8 as u32));
    w.extend([d.num_entities as u32, d.num_dlights as u32, d.numPolys as u32, d.numDrawSurfs as u32]);
    w
}

fn ent_words(e: &trRefEntity_t) -> Vec<u32> {
    let x = &e.e;
    let mut w = vec![x.reType, x.renderfx as u32, x.hModel as u32];
    w.extend(f(&x.lightingOrigin));
    w.push(x.shadowPlane.to_bits());
    for a in &x.axis {
        w.extend(f(a));
    }
    w.push(x.nonNormalizedAxes);
    w.extend(f(&x.origin));
    w.push(x.frame as u32);
    w.extend(f(&x.oldorigin));
    w.extend([x.oldframe as u32, x.backlerp.to_bits(), x.skinNum as u32, x.customSkin as u32, x.customShader as u32]);
    w.extend(x.shaderRGBA.iter().map(|&b| b as u32));
    w.extend(f(&x.shaderTexCoord));
    w.extend(f(&[x.shaderTime, x.radius, x.rotation, e.axisLength]));
    w.extend([e.needDlights, e.lightingCalculated]);
    w.extend(f(&e.lightDir));
    w.extend(f(&e.ambientLight));
    w.push(e.ambientLightInt as u32);
    w.extend(f(&e.directedLight));
    w
}

fn backend_words(b: &backEndState_t) -> Vec<(&'static str, Vec<u32>)> {
    let pc = &b.pc;
    vec![
        ("smpFrame", vec![b.smpFrame as u32]),
        ("refdef", refdef_words(&b.refdef)),
        ("viewParms", vp_words(&b.viewParms)),
        ("or", or_words(&b.or)),
        (
            "pc",
            vec![
                pc.c_surfaces as u32,
                pc.c_shaders as u32,
                pc.c_vertexes as u32,
                pc.c_indexes as u32,
                pc.c_totalIndexes as u32,
                pc.c_overDraw.to_bits(),
                pc.c_dlightVertexes as u32,
                pc.c_dlightIndexes as u32,
                pc.c_flareAdds as u32,
                pc.c_flareTests as u32,
                pc.c_flareRenders as u32,
                pc.msec as u32,
            ],
        ),
        ("isHyperspace", vec![b.isHyperspace]),
        ("skyRenderedThisView", vec![b.skyRenderedThisView]),
        ("projection2D", vec![b.projection2D]),
        ("color2D", b.color2D.iter().map(|&c| c as u32).collect()),
        ("vertexes2D", vec![b.vertexes2D]),
        ("entity2D", ent_words(&b.entity2D)),
    ]
}

fn tess_words(t: &shaderCommands_t) -> Vec<(&'static str, Vec<u32>)> {
    let nv = (t.numVertexes.clamp(0, SHADER_MAX_VERTEXES as c_int)) as usize;
    let ni = (t.numIndexes.clamp(0, SHADER_MAX_INDEXES as c_int)) as usize;
    let name = if t.shader.is_null() {
        Vec::new()
    } else {
        unsafe { CStr::from_ptr((*t.shader).name.as_ptr()) }.to_bytes().iter().map(|&b| b as u32).collect()
    };
    vec![
        ("counts", vec![t.numIndexes as u32, t.numVertexes as u32, t.numPasses as u32, t.fogNum as u32, t.dlightBits as u32]),
        ("shaderTime", vec![t.shaderTime.to_bits()]),
        ("shader", name),
        ("indexes", t.indexes[..ni].to_vec()),
        ("xyz", t.xyz[..nv].iter().flat_map(|v| f(v)).collect()),
        ("normal", t.normal[..nv].iter().flat_map(|v| f(&v[..3])).collect()),
        ("texCoords", t.texCoords[..nv].iter().flat_map(|v| f(&[v[0][0], v[0][1], v[1][0], v[1][1]])).collect()),
        ("vertexColors", t.vertexColors[..nv].iter().map(|c| u32::from_le_bytes(*c)).collect()),
        ("vertexDlightBits", t.vertexDlightBits[..nv].iter().map(|&b| b as u32).collect()),
        ("svars.colors", t.svars.colors[..nv].iter().map(|c| u32::from_le_bytes(*c)).collect()),
        ("svars.tc0", t.svars.texcoords[0][..nv].iter().flat_map(|v| f(v)).collect()),
        ("svars.tc1", t.svars.texcoords[1][..nv].iter().flat_map(|v| f(v)).collect()),
    ]
}

fn glstate_words(g: &glstate_t) -> Vec<u32> {
    vec![
        g.currenttextures[0] as u32,
        g.currenttextures[1] as u32,
        g.currenttmu as u32,
        g.finishCalled,
        g.texEnv[0] as u32,
        g.texEnv[1] as u32,
        g.faceCulling as u32,
        g.glStateBits as u32,
        (g.glStateBits >> 32) as u32,
    ]
}

fn cmp_words(what: &str, name: &str, a: &[u32], b: &[u32]) {
    if a != b {
        let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        panic!(
            "{what}: {name} differs at word {i} (Rust {} words, C {}): Rust {:08x?} C {:08x?}",
            a.len(),
            b.len(),
            &a[i..(i + 8).min(a.len())],
            &b[i..(i + 8).min(b.len())]
        );
    }
}

/// backEnd, tess and glState of the two sides must be equal (the fields
/// that are not pointers).
pub fn check_globals(what: &str) {
    unsafe {
        let rb = backend_words(&*addr_of!(backEnd));
        let cb = backend_words(&*(addr_of!(oracle::ref_backEnd) as *const backEndState_t));
        for ((n, a), (_, b)) in rb.iter().zip(&cb) {
            cmp_words(what, &format!("backEnd.{n}"), a, b);
        }
        let rt = tess_words(&*addr_of!(tess));
        let ct = tess_words(&*(addr_of!(oracle::ref_tess) as *const shaderCommands_t));
        for ((n, a), (_, b)) in rt.iter().zip(&ct) {
            cmp_words(what, &format!("tess.{n}"), a, b);
        }
        let rg = glstate_words(&*addr_of!(glState));
        let cg = glstate_words(&*(addr_of!(oracle::ref_glState) as *const glstate_t));
        cmp_words(what, "glState", &rg, &cg);
    }
}

// ---- the loaded world (read from the port's tr.world, the same as the C's)

/// The fog volumes' bounds (fogs[1..]).
pub fn fog_bounds() -> Vec<[[f32; 3]; 2]> {
    unsafe {
        let w = tr.world;
        if w.is_null() {
            return Vec::new();
        }
        (1..(*w).numfogs.max(1) as usize).map(|i| (*(*w).fogs.add(i)).bounds).collect()
    }
}

/// The world's surfaces whose shader name contains `pat`: (shader name,
/// a point on the surface, its plane normal) for planar faces.
pub fn faces_with_shader(pat: &str) -> Vec<(String, [f32; 3], [f32; 3])> {
    let mut v = Vec::new();
    unsafe {
        let w = tr.world;
        if w.is_null() {
            return v;
        }
        for i in 0..(*w).numsurfaces as usize {
            let s = (*w).surfaces.add(i);
            let sh = (*s).shader;
            let name = CStr::from_ptr((*sh).name.as_ptr()).to_string_lossy().into_owned();
            if !name.contains(pat) || *(*s).data != SF_FACE {
                continue;
            }
            let face = (*s).data as *mut srfSurfaceFace_t;
            let n = (*face).numPoints as usize;
            if n == 0 {
                continue;
            }
            let pts = (*face).points.as_ptr() as *const [f32; 8];
            let mut c = [0f32; 3];
            for k in 0..n {
                for j in 0..3 {
                    c[j] += (*pts.add(k))[j] / n as f32;
                }
            }
            v.push((name, c, (*face).plane.normal));
        }
    }
    v
}

/// Yaw and pitch (degrees) looking from `from` to `to`.
pub fn look_at(from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let yaw = d[1].atan2(d[0]).to_degrees();
    let flat = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let pitch = -(d[2].atan2(flat)).to_degrees();
    [pitch, yaw, 0.0]
}

/// A point `dist` in front of a view (angles) from `o`.
pub fn ahead(o: [f32; 3], angles: [f32; 3], dist: f32) -> [f32; 3] {
    let ax = angles_to_axis(angles);
    [o[0] + ax[0][0] * dist, o[1] + ax[0][1] * dist, o[2] + ax[0][2] * dist]
}

/// A model entity with a custom shader.
pub fn model(h: qhandle_t, o: [f32; 3], frame: c_int, oldframe: c_int, backlerp: f32) -> refEntity_t {
    let mut e = entity(RT_MODEL, o);
    e.hModel = h;
    e.frame = frame;
    e.oldframe = oldframe;
    e.backlerp = backlerp;
    e
}
