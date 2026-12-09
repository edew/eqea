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
use crate::tr_cmds::R_SyncRenderThread;
use crate::tr_shader::RE_RegisterShaderNoMip;
use q3shared::q_shared::{com_sprintf as Com_sprintf, Q_stricmp, Q_strncpyz};

const MAX_FONTS: usize = 6;
static mut registeredFontCount: c_int = 0;
static mut registeredFont: [fontInfo_t; MAX_FONTS] = unsafe { zeroed() };

static mut fdOffset: c_int = 0;
static mut fdFile: *mut byte = null_mut();

pub(crate) unsafe fn readInt() -> c_int {
    let o = fdOffset as isize;
    let i = (*fdFile.offset(o) as c_int)
        .wrapping_add((*fdFile.offset(o + 1) as c_int) << 8)
        .wrapping_add((*fdFile.offset(o + 2) as c_int) << 16)
        .wrapping_add((*fdFile.offset(o + 3) as c_int) << 24);
    fdOffset += 4;
    i
}

pub(crate) unsafe fn readFloat() -> f32 {
    let o = fdOffset as isize;
    // the union `poor`: the four bytes, in memory order, as a float
    let me = f32::from_ne_bytes([*fdFile.offset(o), *fdFile.offset(o + 1), *fdFile.offset(o + 2), *fdFile.offset(o + 3)]);
    fdOffset += 4;
    me
}

#[no_mangle]
pub unsafe extern "C" fn RE_RegisterFont(_fontName: *const c_char, mut pointSize: c_int, font: *mut fontInfo_t) {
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
    R_SyncRenderThread();

    if registeredFontCount >= MAX_FONTS as c_int {
        ri_printf!(PRINT_ALL, "RE_RegisterFont: Too many fonts registered already.\n");
        return;
    }

    Com_sprintf(name.as_mut_ptr(), name.len() as c_int, cs!("fonts/fontImage_%i.dat"), pointSize);
    for i in 0..registeredFontCount as usize {
        if Q_stricmp(name.as_ptr(), registeredFont[i].name.as_ptr()) == 0 {
            Com_Memcpy(
                font as *mut c_void,
                addr_of!(registeredFont[i]) as *const c_void,
                size_of::<fontInfo_t>(),
            );
            return;
        }
    }

    let len = ri!(FS_ReadFile(name.as_ptr(), null_mut()));
    if len == size_of::<fontInfo_t>() as c_int {
        ri!(FS_ReadFile(name.as_ptr(), &mut faceData));
        fdOffset = 0;
        fdFile = faceData as *mut byte;
        for i in 0..GLYPHS_PER_FONT as usize {
            let g = addr_of_mut!((*font).glyphs[i]);
            (*g).height = readInt();
            (*g).top = readInt();
            (*g).bottom = readInt();
            (*g).pitch = readInt();
            (*g).xSkip = readInt();
            (*g).imageWidth = readInt();
            (*g).imageHeight = readInt();
            (*g).s = readFloat();
            (*g).t = readFloat();
            (*g).s2 = readFloat();
            (*g).t2 = readFloat();
            (*g).glyph = readInt();
            Com_Memcpy(
                (*g).shaderName.as_mut_ptr() as *mut c_void,
                fdFile.offset(fdOffset as isize) as *const c_void,
                32,
            );
            fdOffset += 32;
        }
        (*font).glyphScale = readFloat();
        Com_Memcpy(
            (*font).name.as_mut_ptr() as *mut c_void,
            fdFile.offset(fdOffset as isize) as *const c_void,
            MAX_QPATH as usize,
        );

        //		Com_Memcpy(font, faceData, sizeof(fontInfo_t));
        Q_strncpyz((*font).name.as_mut_ptr(), name.as_ptr(), (*font).name.len() as c_int);
        for i in GLYPH_START as usize..GLYPH_END as usize {
            (*font).glyphs[i].glyph = RE_RegisterShaderNoMip((*font).glyphs[i].shaderName.as_ptr());
        }
        Com_Memcpy(
            addr_of_mut!(registeredFont[registeredFontCount as usize]) as *mut c_void,
            font as *const c_void,
            size_of::<fontInfo_t>(),
        );
        registeredFontCount += 1;
        return;
    }

    ri_printf!(PRINT_ALL, "RE_RegisterFont: FreeType code not available\n");
}

#[no_mangle]
pub unsafe extern "C" fn R_InitFreeType() {
    registeredFontCount = 0;
}

#[no_mangle]
pub unsafe extern "C" fn R_DoneFreeType() {
    registeredFontCount = 0;
}
