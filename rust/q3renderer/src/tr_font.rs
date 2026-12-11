//! tr_font.c: RE_RegisterFont, without FreeType (BUILD_FREETYPE is not
//! defined in the build): fonts come only from the pre-rendered
//! `fonts/fontImage_<size>.dat` files (Team Arena ships them), whose glyph
//! images are registered as 2D shaders.
//!
//! Kept as in the C: glyph 255 (GLYPH_END) gets no shader and keeps the
//! file's handle. Where this differs: the .dat file is freed (the C leaks
//! it), and a glyph's shaderName that fills all 32 bytes is registered as
//! those 32 bytes (the C runs on into the next glyph's fields).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_cmds::R_SyncRenderThread;
use crate::tr_main::Renderer;
use crate::tr_shader::RE_RegisterShaderNoMip;
use q3shared::q_shared::{Q_stricmp, Q_strncpyz};

/// tr_font.c's registered fonts (registeredFont[], registeredFontCount),
/// in the [`Renderer`](crate::tr_main::Renderer).
pub struct Fonts {
    pub(crate) registered: Vec<fontInfo_t>,
}

impl Fonts {
    pub(crate) const fn new() -> Self {
        Fonts { registered: Vec::new() }
    }
}

const MAX_FONTS: usize = 6;

/// A fontImage .dat file: fontInfo_t as little-endian fields with no
/// padding, `data` exactly size_of::<fontInfo_t>() long. The name is not
/// read: RE_RegisterFont sets it.
fn parse_font(data: &[u8]) -> fontInfo_t {
    let mut font = fontInfo_t::default();
    let mut words = data.chunks_exact(4);
    let mut int = || i32::from_le_bytes(words.next().unwrap().try_into().unwrap());
    for g in font.glyphs.iter_mut() {
        g.height = int();
        g.top = int();
        g.bottom = int();
        g.pitch = int();
        g.xSkip = int();
        g.imageWidth = int();
        g.imageHeight = int();
        g.s = f32::from_bits(int() as u32);
        g.t = f32::from_bits(int() as u32);
        g.s2 = f32::from_bits(int() as u32);
        g.t2 = f32::from_bits(int() as u32);
        g.glyph = int();
        for d in g.shaderName.chunks_exact_mut(4) {
            for (d, &s) in d.iter_mut().zip(&int().to_le_bytes()) {
                *d = s as c_char;
            }
        }
    }
    font.glyphScale = f32::from_bits(int() as u32);
    font
}

pub(crate) unsafe fn RE_RegisterFont(
    r: &mut Renderer,
    _fontName: *const c_char,
    mut pointSize: c_int,
    font: *mut fontInfo_t,
) {
    let mut name = [0 as c_char; 1024];

    if pointSize <= 0 {
        pointSize = 12;
    }

    // make sure the render thread is stopped
    R_SyncRenderThread(r);

    if r.fonts.registered.len() >= MAX_FONTS {
        ri_printf!(PRINT_ALL, "RE_RegisterFont: Too many fonts registered already.\n");
        return;
    }

    com_sprintf!(name.as_mut_ptr(), name.len() as c_int, cs!("fonts/fontImage_%i.dat"), pointSize);
    for f in &r.fonts.registered {
        if Q_stricmp(name.as_ptr(), f.name.as_ptr()) == 0 {
            *font = *f;
            return;
        }
    }

    let mut buffer: *mut c_void = null_mut();
    let len = ri!(FS_ReadFile(std::ffi::CStr::from_ptr(name.as_ptr()), &mut buffer));
    if buffer.is_null() {
        ri_printf!(PRINT_ALL, "RE_RegisterFont: FreeType code not available\n");
        return;
    }
    let data = std::slice::from_raw_parts(buffer as *const u8, len.max(0) as usize);
    let parsed = (data.len() == size_of::<fontInfo_t>()).then(|| parse_font(data));
    ri!(FS_FreeFile(buffer));
    let Some(mut f) = parsed else {
        ri_printf!(PRINT_ALL, "RE_RegisterFont: FreeType code not available\n");
        return;
    };

    Q_strncpyz(f.name.as_mut_ptr(), name.as_ptr(), f.name.len() as c_int);
    for g in &mut f.glyphs[GLYPH_START as usize..GLYPH_END as usize] {
        let mut shader = [0 as c_char; 33];
        shader[..32].copy_from_slice(&g.shaderName);
        g.glyph = RE_RegisterShaderNoMip(r, shader.as_ptr());
    }
    *font = f;
    r.fonts.registered.push(f);
}

pub(crate) fn R_InitFreeType(r: &mut Renderer) {
    r.fonts.registered.clear();
}

pub(crate) fn R_DoneFreeType(r: &mut Renderer) {
    r.fonts.registered.clear();
}
