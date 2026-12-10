//! tr_font.c: RE_RegisterFont, without FreeType (BUILD_FREETYPE is not
//! defined in the build): fonts come only from the pre-rendered
//! `fonts/fontImage_<size>.dat` files (Team Arena ships them), whose glyph
//! images are registered as 2D shaders.
//!
//! Kept as in the C: the .dat file read by RE_RegisterFont is never
//! freed (no FS_FreeFile on that path); glyph 255 (GLYPH_END) gets no
//! shader; a glyph's 32-byte shaderName is passed to RE_RegisterShaderNoMip
//! whether or not the file terminated it (it then runs on into the next
//! glyph's fields, inside the font struct, as in the C).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_main::Renderer;
use crate::tr_cmds::R_SyncRenderThread;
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

/// The font file being read (the C's fdFile and fdOffset).
struct FontData {
    file: *const byte,
    offset: isize,
}

const MAX_FONTS: usize = 6;

unsafe fn readInt(fd: &mut FontData) -> c_int {
    let o = fd.offset;
    let i = (*fd.file.offset(o) as c_int)
        .wrapping_add((*fd.file.offset(o + 1) as c_int) << 8)
        .wrapping_add((*fd.file.offset(o + 2) as c_int) << 16)
        .wrapping_add((*fd.file.offset(o + 3) as c_int) << 24);
    fd.offset += 4;
    i
}

unsafe fn readFloat(fd: &mut FontData) -> f32 {
    let o = fd.offset;
    // the union `poor`: the four bytes, in memory order, as a float
    let me = f32::from_ne_bytes([*fd.file.offset(o), *fd.file.offset(o + 1), *fd.file.offset(o + 2), *fd.file.offset(o + 3)]);
    fd.offset += 4;
    me
}

pub(crate) unsafe fn RE_RegisterFont(r: &mut Renderer, _fontName: *const c_char, mut pointSize: c_int, font: *mut fontInfo_t) {
    let mut faceData: *mut c_void = null_mut();
    let mut name = [0 as c_char; 1024];
    let dpi: f32 = 72.0;
    let mut glyphScale: f32 = 72.0f32 / dpi; // change the scale to be relative to 1 based on 72 dpi ( so dpi of 144 means a scale of .5 )

    if pointSize <= 0 {
        pointSize = 12;
    }
    // we also need to adjust the scale based on point size relative to 48 points as the ui scaling is based on a 48 point font
    glyphScale *= 48.0f32 / pointSize as f32;
    let _ = glyphScale; // (used by the FreeType path only)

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

    let len = ri!(FS_ReadFile(name.as_ptr(), null_mut()));
    if len == size_of::<fontInfo_t>() as c_int {
        ri!(FS_ReadFile(name.as_ptr(), &mut faceData));
        let fd = &mut FontData { file: faceData as *const byte, offset: 0 };
        for i in 0..GLYPHS_PER_FONT as usize {
            let g = addr_of_mut!((*font).glyphs[i]);
            (*g).height = readInt(fd);
            (*g).top = readInt(fd);
            (*g).bottom = readInt(fd);
            (*g).pitch = readInt(fd);
            (*g).xSkip = readInt(fd);
            (*g).imageWidth = readInt(fd);
            (*g).imageHeight = readInt(fd);
            (*g).s = readFloat(fd);
            (*g).t = readFloat(fd);
            (*g).s2 = readFloat(fd);
            (*g).t2 = readFloat(fd);
            (*g).glyph = readInt(fd);
            Com_Memcpy(
                (*g).shaderName.as_mut_ptr() as *mut c_void,
                fd.file.offset(fd.offset) as *const c_void,
                32,
            );
            fd.offset += 32;
        }
        (*font).glyphScale = readFloat(fd);
        Com_Memcpy(
            (*font).name.as_mut_ptr() as *mut c_void,
            fd.file.offset(fd.offset) as *const c_void,
            MAX_QPATH as usize,
        );

        //		Com_Memcpy(font, faceData, sizeof(fontInfo_t));
        Q_strncpyz((*font).name.as_mut_ptr(), name.as_ptr(), (*font).name.len() as c_int);
        for i in GLYPH_START as usize..GLYPH_END as usize {
            (*font).glyphs[i].glyph = RE_RegisterShaderNoMip(r, (*font).glyphs[i].shaderName.as_ptr());
        }
        r.fonts.registered.push(*font);
        return;
    }

    ri_printf!(PRINT_ALL, "RE_RegisterFont: FreeType code not available\n");
}

pub(crate) fn R_InitFreeType(r: &mut Renderer) {
    r.fonts.registered.clear();
}

pub(crate) fn R_DoneFreeType(r: &mut Renderer) {
    r.fonts.registered.clear();
}
