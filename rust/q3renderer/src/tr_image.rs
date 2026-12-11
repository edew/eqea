//! tr_image.c: image loading (TGA, JPG, BMP, PCX), resampling, mipmaps and
//! the upload to GL, the built-in images, the gamma and intensity tables,
//! skins, and the JPEG writer used for screenshots. TGA, BMP and PCX are
//! decoded by imagefile.rs, JPEGs decoded and encoded by q3jpeg.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
//!
//! Found in the C (undefined behaviour; the port stops at the bound):
//! - R_LoadImage and R_FindImageFile strcpy the name into a MAX_QPATH
//!   buffer without a length check; the port cuts it at MAX_QPATH - 1.
//!   R_FindImageFile also writes altname[len-3..len-1] for names shorter
//!   than 3 characters (before the buffer); the port skips those writes.
//! - Upload32 with r_colorMipLevels indexes mipBlendColors[16] by mip
//!   level: past it for textures over 32768 texels wide; the port skips
//!   the blend there.
//! - Upload32 halves both sides until neither exceeds maxTextureSize; for
//!   a picture whose sides differ by more than that factor (1024x4 with
//!   a 64 limit) the short side reaches 0, and the mipmap loop
//!   `while (width > scaled_width || height > scaled_height)` never ends
//!   (width and height stop at 1): the C hangs. The port clamps both to
//!   at least 1 after the halving, which changes nothing else (with a 0
//!   side the C never gets past that loop).
//! - R_FogFactor indexes fogTable with (int)(s * 255), INT_MIN for a NaN
//!   s; the port returns 0 for an index outside the table.
//! - LoadJPG sets every fourth byte of jpeg-6's output to 255 as if it
//!   had 4 bytes a pixel: for a grayscale JPEG (1 byte a pixel) that
//!   writes past the end of the picture. The port decodes with q3jpeg,
//!   which gives grayscale as gray, gray, gray, 255 (and refuses CMYK and
//!   2-component JPEGs, which jpeg-6 decodes to 4 and 2 bytes a pixel).
//! - CommaParse writes the terminator one past com_token for a quoted
//!   token of MAX_TOKEN_CHARS or more characters; the port terminates at
//!   the last byte.
//! - RE_RegisterSkin (for a name that is not a .skin file) and R_InitSkins
//!   allocate `sizeof(skin->surfaces[0])` and `sizeof(*skin->surfaces)`
//!   (a pointer: 8 bytes, 32 in the hunk) for the single skinSurface_t
//!   (72 bytes) and then write `shader` at its offset 64, past the
//!   allocation. After R_InitSkins that is free hunk space, which
//!   R_ModelInit's model 0 then clears: the default skin's shader reads
//!   back NULL, and skinlist prints "(null)" for it (the port allocates
//!   the same block and skips the write). After RE_RegisterSkin, if
//!   R_FindShader allocated, it lands in the first thing it allocated
//!   (bytes 32..39 of the shader's name on the engine's hunk; in the C,
//!   of an image's name when the shader loaded one first: image_t is not
//!   on the hunk here). The port does the same write (the task: port the C's bugs
//!   faithfully; the write stays inside the hunk), so the hunk is laid
//!   out, and reads back, as the C's. Reading that surface's `shader`
//!   back (skinlist, R_AddMD3Surfaces for a surface named "") reads it
//!   from the next block, as the C does: if a later allocation wrote
//!   there (a long name), it is garbage, and skinlist crashes on it, in
//!   the C and in the port. RE_RegisterSkin also compares
//!   `name + strlen(name) - 5` with ".skin" for names under 5 characters
//!   (before the string; the port treats them as not .skin files), and
//!   writes past skin->surfaces[MD3_MAX_SURFACES] for a .skin file with
//!   more surfaces (the port looks the shader up but does not store it).
use crate::shared::*;
use crate::tr_backend::{GL_Bind, GL_SelectTexture};
use crate::tr_cmds::R_SyncRenderThread;
use crate::tr_init::{
    glConfig, glState, r_colorMipLevels, r_gamma, r_intensity, r_overBrightBits, r_picmip, r_roundImagesDown,
    r_simpleMipMaps, r_texturebits, GL_CheckErrors,
};
use crate::tr_main::Renderer;

use crate::imagefile::{self, PcxError, Picture};
use crate::tr_shader::R_FindShader;
use q3shared::q_shared::{Q_stricmp, Q_strlwr, Q_strncpyz};
use std::ffi::CStr;

/// tr_image.c's file statics, in the [`Renderer`](crate::tr_main::Renderer).
pub struct ImageState {
    pub(crate) s_intensitytable: [byte; 256],
    pub(crate) s_gammatable: [u8; 256],
    pub(crate) gl_filter_min: c_int,
    pub(crate) gl_filter_max: c_int,
    pub(crate) hashTable: [*mut image_t; FILE_HASH_SIZE as usize],
    pub(crate) com_token: [c_char; MAX_TOKEN_CHARS as usize],
    /// the images tr.images points at, from R_InitImages to the next
    /// (boxed: tr.images, the hash chains and the shaders point at them)
    #[allow(clippy::vec_box)]
    pub(crate) images: Vec<Box<image_t>>,
}

impl ImageState {
    pub(crate) const fn new() -> Self {
        ImageState {
            s_intensitytable: [0; 256],
            s_gammatable: [0; 256],
            gl_filter_min: GL_LINEAR_MIPMAP_NEAREST as c_int,
            gl_filter_max: GL_LINEAR as c_int,
            hashTable: [null_mut(); FILE_HASH_SIZE as usize],
            com_token: [0; MAX_TOKEN_CHARS as usize],
            images: Vec::new(),
        }
    }
}

const FILE_HASH_SIZE: c_int = 1024;

// qgl.h
const GL_RGB4_S3TC: u32 = 0x83A1;

/*
** R_GammaCorrect
*/
pub unsafe fn R_GammaCorrect(r: &mut Renderer, buffer: *mut byte, bufSize: c_int) {
    let mut i: c_int = 0;
    while i < bufSize {
        *buffer.add(i as usize) = r.images.s_gammatable[*buffer.add(i as usize) as usize];
        i += 1;
    }
}

pub(crate) const modes: [textureMode_t; 6] = [
    textureMode_t {
        name: c"GL_NEAREST".as_ptr() as *mut c_char,
        minimize: GL_NEAREST as c_int,
        maximize: GL_NEAREST as c_int,
    },
    textureMode_t {
        name: c"GL_LINEAR".as_ptr() as *mut c_char,
        minimize: GL_LINEAR as c_int,
        maximize: GL_LINEAR as c_int,
    },
    textureMode_t {
        name: c"GL_NEAREST_MIPMAP_NEAREST".as_ptr() as *mut c_char,
        minimize: GL_NEAREST_MIPMAP_NEAREST as c_int,
        maximize: GL_NEAREST as c_int,
    },
    textureMode_t {
        name: c"GL_LINEAR_MIPMAP_NEAREST".as_ptr() as *mut c_char,
        minimize: GL_LINEAR_MIPMAP_NEAREST as c_int,
        maximize: GL_LINEAR as c_int,
    },
    textureMode_t {
        name: c"GL_NEAREST_MIPMAP_LINEAR".as_ptr() as *mut c_char,
        minimize: GL_NEAREST_MIPMAP_LINEAR as c_int,
        maximize: GL_NEAREST as c_int,
    },
    textureMode_t {
        name: c"GL_LINEAR_MIPMAP_LINEAR".as_ptr() as *mut c_char,
        minimize: GL_LINEAR_MIPMAP_LINEAR as c_int,
        maximize: GL_LINEAR as c_int,
    },
];

/// The texture bound on the selected unit: the one glTexImage2D and
/// glTexParameter change in the C
pub(crate) unsafe fn bound_texture() -> GLuint {
    glState.bound[glState.currenttmu as usize]
}

/// glBindTexture on the selected unit
pub(crate) unsafe fn bind_texture(texnum: GLuint) {
    glState.bound[glState.currenttmu as usize] = texnum;
    qgl().BindTexture(GL_TEXTURE_2D, texnum);
}

/// glTexParameter's GL_TEXTURE_MIN_FILTER and GL_TEXTURE_MAG_FILTER, for
/// the texture bound on the selected unit
unsafe fn tex_filter(min: c_int, mag: c_int) {
    use q3vk::vk::{Filter, SamplerMipmapMode};
    let (min, mip) = match min as GLenum {
        GL_NEAREST => (Filter::NEAREST, None),
        GL_NEAREST_MIPMAP_NEAREST => (Filter::NEAREST, Some(SamplerMipmapMode::NEAREST)),
        GL_LINEAR_MIPMAP_NEAREST => (Filter::LINEAR, Some(SamplerMipmapMode::NEAREST)),
        GL_NEAREST_MIPMAP_LINEAR => (Filter::NEAREST, Some(SamplerMipmapMode::LINEAR)),
        GL_LINEAR_MIPMAP_LINEAR => (Filter::LINEAR, Some(SamplerMipmapMode::LINEAR)),
        _ => (Filter::LINEAR, None),
    };
    let mag = if mag as GLenum == GL_NEAREST { Filter::NEAREST } else { Filter::LINEAR };
    q3vk::tex_filter(bound_texture(), min, mip, mag);
}

/// glTexParameter's GL_TEXTURE_WRAP_S and _T (GL_CLAMP or GL_REPEAT), for
/// the texture bound on the selected unit
pub(crate) unsafe fn tex_wrap(mode: c_int) {
    q3vk::tex_wrap(bound_texture(), if mode as GLenum == GL_CLAMP { q3vk::Wrap::Clamp } else { q3vk::Wrap::Repeat });
}

/// glTexImage2D of RGBA pixels into the texture bound on the selected unit;
/// `internalFormat` says whether its alpha is used
pub(crate) unsafe fn tex_image(
    level: c_int,
    internalFormat: c_int,
    width: c_int,
    height: c_int,
    pixels: *const c_void,
) {
    if width <= 0 || height <= 0 || level < 0 {
        return;
    }
    let rgba = std::slice::from_raw_parts(pixels as *const u8, (width * height * 4) as usize);
    let has_alpha = !matches!(internalFormat as GLenum, 3 | GL_RGB | GL_RGB5 | GL_RGB8 | GL_RGB4_S3TC);
    q3vk::tex_image(bound_texture(), level as u32, width as u32, height as u32, rgba, has_alpha);
}

/*
================
return a hash value for the filename
================
*/
unsafe fn generateHashValue(fname: *const c_char) -> c_int {
    let mut hash: c_int = 0;
    let mut i: c_int = 0;
    while *fname.add(i as usize) != 0 {
        let mut letter = tolower(*fname.add(i as usize) as c_int) as c_char;
        if letter == b'.' as c_char {
            break; // don't include extension
        }
        if letter == b'\\' as c_char {
            letter = b'/' as c_char; // damn path names
        }
        hash = hash.wrapping_add((letter as c_int).wrapping_mul(i.wrapping_add(119)));
        i += 1;
    }
    hash &= FILE_HASH_SIZE - 1;
    hash
}

/*
===============
GL_TextureMode
===============
*/
pub unsafe fn GL_TextureMode(r: &mut Renderer, string: *const c_char) {
    let mut i: usize = 0;
    while i < 6 {
        if Q_stricmp(modes[i].name, string) == 0 {
            break;
        }
        i += 1;
    }

    if i == 6 {
        ri_printf!(PRINT_ALL, "bad filter name\n");
        return;
    }

    r.images.gl_filter_min = modes[i].minimize;
    r.images.gl_filter_max = modes[i].maximize;

    // change all the existing mipmap texture objects
    let mut i: c_int = 0;
    while i < r.tr.numImages {
        let glt = r.tr.images[i as usize];
        if (*glt).mipmap != 0 {
            GL_Bind(r, glt);
            tex_filter(r.images.gl_filter_min, r.images.gl_filter_max);
        }
        i += 1;
    }
}

/*
===============
R_SumOfUsedImages
===============
*/
pub unsafe fn R_SumOfUsedImages(r: &mut Renderer) -> c_int {
    let mut total: c_int = 0;
    let mut i: c_int = 0;
    while i < r.tr.numImages {
        let im = r.tr.images[i as usize];
        if (*im).frameUsed == r.tr.frameCount {
            total = total.wrapping_add((*im).uploadWidth.wrapping_mul((*im).uploadHeight));
        }
        i += 1;
    }

    total
}

/*
===============
R_ImageList_f
===============
*/
pub(crate) unsafe fn R_ImageList_f(r: &mut Renderer) {
    let yesno: [*const c_char; 2] = [cs!("no "), cs!("yes")];

    ri_printf!(PRINT_ALL, "\n      -w-- -h-- -mm- -TMU- -if-- wrap --name-------\n");
    let mut texels: c_int = 0;

    let mut i: c_int = 0;
    while i < r.tr.numImages {
        let image = r.tr.images[i as usize];

        texels = texels.wrapping_add((*image).uploadWidth.wrapping_mul((*image).uploadHeight));
        ri_printf!(
            PRINT_ALL,
            "%4i: %4i %4i  %s   %d   ",
            i,
            (*image).uploadWidth,
            (*image).uploadHeight,
            yesno[(*image).mipmap as usize],
            (*image).TMU
        );
        let f = (*image).internalFormat;
        if f == 1 {
            ri_printf!(PRINT_ALL, "I    ");
        } else if f == 2 {
            ri_printf!(PRINT_ALL, "IA   ");
        } else if f == 3 {
            ri_printf!(PRINT_ALL, "RGB  ");
        } else if f == 4 {
            ri_printf!(PRINT_ALL, "RGBA ");
        } else if f == GL_RGBA8 as c_int {
            ri_printf!(PRINT_ALL, "RGBA8");
        } else if f == GL_RGB8 as c_int {
            ri_printf!(PRINT_ALL, "RGB8");
        } else if f == GL_RGB4_S3TC as c_int {
            ri_printf!(PRINT_ALL, "S3TC ");
        } else if f == GL_RGBA4 as c_int {
            ri_printf!(PRINT_ALL, "RGBA4");
        } else if f == GL_RGB5 as c_int {
            ri_printf!(PRINT_ALL, "RGB5 ");
        } else {
            ri_printf!(PRINT_ALL, "???? ");
        }

        let w = (*image).wrapClampMode;
        if w == GL_REPEAT as c_int {
            ri_printf!(PRINT_ALL, "rept ");
        } else if w == GL_CLAMP as c_int {
            ri_printf!(PRINT_ALL, "clmp ");
        } else {
            ri_printf!(PRINT_ALL, "%4i ", w);
        }

        ri_printf!(PRINT_ALL, " %s\n", (*image).imgName.as_ptr());
        i += 1;
    }
    ri_printf!(PRINT_ALL, " ---------\n");
    ri_printf!(PRINT_ALL, " %i total texels (not including mipmaps)\n", texels);
    ri_printf!(PRINT_ALL, " %i total images\n\n", r.tr.numImages);
}

//=======================================================================

/*
================
ResampleTexture

Used to resample images in a more general than quartering fashion.

This will only be filtered properly if the resampled size
is greater than half the original size.

If a larger shrinking is needed, use the mipmap function
before or after.
================
*/
unsafe fn ResampleTexture(
    in_: *mut c_uint,
    inwidth: c_int,
    inheight: c_int,
    mut out: *mut c_uint,
    outwidth: c_int,
    outheight: c_int,
) {
    let mut p1 = [0 as c_uint; 2048];
    let mut p2 = [0 as c_uint; 2048];

    if outwidth > 2048 {
        ri_error!(ERR_DROP, "ResampleTexture: max width");
    }

    let fracstep: c_uint = (inwidth.wrapping_mul(0x10000) / outwidth) as c_uint;

    let mut frac: c_uint = fracstep >> 2;
    let mut i: c_int = 0;
    while i < outwidth {
        p1[i as usize] = 4u32.wrapping_mul(frac >> 16);
        frac = frac.wrapping_add(fracstep);
        i += 1;
    }
    frac = 3u32.wrapping_mul(fracstep >> 2);
    i = 0;
    while i < outwidth {
        p2[i as usize] = 4u32.wrapping_mul(frac >> 16);
        frac = frac.wrapping_add(fracstep);
        i += 1;
    }

    i = 0;
    while i < outheight {
        let inrow =
            in_.offset(inwidth.wrapping_mul(c_dtoi((i as f64 + 0.25) * inheight as f64 / outheight as f64)) as isize);
        let inrow2 =
            in_.offset(inwidth.wrapping_mul(c_dtoi((i as f64 + 0.75) * inheight as f64 / outheight as f64)) as isize);
        let mut j: c_int = 0;
        while j < outwidth {
            let pix1 = (inrow as *mut u8).add(p1[j as usize] as usize);
            let pix2 = (inrow as *mut u8).add(p2[j as usize] as usize);
            let pix3 = (inrow2 as *mut u8).add(p1[j as usize] as usize);
            let pix4 = (inrow2 as *mut u8).add(p2[j as usize] as usize);
            let o = out.add(j as usize) as *mut u8;
            for k in 0..4 {
                *o.add(k) =
                    ((*pix1.add(k) as c_int + *pix2.add(k) as c_int + *pix3.add(k) as c_int + *pix4.add(k) as c_int)
                        >> 2) as u8;
            }
            j += 1;
        }
        i += 1;
        out = out.offset(outwidth as isize);
    }
}

/*
================
R_LightScaleTexture

Scale up the pixel values in a texture to increase the
lighting range. The gamma ramp is always the hardware's (q3vk's, at
swap), so only r_intensity is applied here, and nothing for only_gamma.
================
*/
pub unsafe fn R_LightScaleTexture(
    r: &mut Renderer,
    in_: *mut c_uint,
    inwidth: c_int,
    inheight: c_int,
    only_gamma: qboolean,
) {
    if only_gamma != 0 {
        return;
    }
    let mut p = in_ as *mut byte;
    let c = inwidth.wrapping_mul(inheight);
    let mut i: c_int = 0;
    while i < c {
        *p = r.images.s_intensitytable[*p as usize];
        *p.add(1) = r.images.s_intensitytable[*p.add(1) as usize];
        *p.add(2) = r.images.s_intensitytable[*p.add(2) as usize];
        i += 1;
        p = p.add(4);
    }
}

/*
================
R_MipMap2

Operates in place, quartering the size of the texture
Proper linear filter
================
*/
unsafe fn R_MipMap2(in_: *mut c_uint, inWidth: c_int, inHeight: c_int) {
    let outWidth = inWidth >> 1;
    let outHeight = inHeight >> 1;
    let mut temp_buf: Vec<c_uint> = vec![0; (outWidth * outHeight) as usize];
    let temp = temp_buf.as_mut_ptr();

    let inWidthMask = inWidth - 1;
    let inHeightMask = inHeight - 1;

    // ((byte *)&in[ ((r)&inHeightMask)*inWidth + ((c)&inWidthMask) ])[k]
    let px = |r: c_int, c: c_int, k: usize| -> c_int {
        let idx = (r & inHeightMask).wrapping_mul(inWidth).wrapping_add(c & inWidthMask);
        *(in_.offset(idx as isize) as *const u8).add(k) as c_int
    };

    let mut i: c_int = 0;
    while i < outHeight {
        let mut j: c_int = 0;
        while j < outWidth {
            let outpix = temp.offset((i * outWidth + j) as isize) as *mut byte;
            for k in 0..4usize {
                let total = 1 * px(i * 2 - 1, j * 2 - 1, k)
                    + 2 * px(i * 2 - 1, j * 2, k)
                    + 2 * px(i * 2 - 1, j * 2 + 1, k)
                    + 1 * px(i * 2 - 1, j * 2 + 2, k)
                    + 2 * px(i * 2, j * 2 - 1, k)
                    + 4 * px(i * 2, j * 2, k)
                    + 4 * px(i * 2, j * 2 + 1, k)
                    + 2 * px(i * 2, j * 2 + 2, k)
                    + 2 * px(i * 2 + 1, j * 2 - 1, k)
                    + 4 * px(i * 2 + 1, j * 2, k)
                    + 4 * px(i * 2 + 1, j * 2 + 1, k)
                    + 2 * px(i * 2 + 1, j * 2 + 2, k)
                    + 1 * px(i * 2 + 2, j * 2 - 1, k)
                    + 2 * px(i * 2 + 2, j * 2, k)
                    + 2 * px(i * 2 + 2, j * 2 + 1, k)
                    + 1 * px(i * 2 + 2, j * 2 + 2, k);
                *outpix.add(k) = (total / 36) as u8;
            }
            j += 1;
        }
        i += 1;
    }

    Com_Memcpy(in_ as *mut c_void, temp as *const c_void, outWidth.wrapping_mul(outHeight).wrapping_mul(4) as usize);
}

/*
================
R_MipMap

Operates in place, quartering the size of the texture
================
*/
unsafe fn R_MipMap(mut in_: *mut byte, mut width: c_int, mut height: c_int) {
    if r_simpleMipMaps.get().integer() == 0 {
        R_MipMap2(in_ as *mut c_uint, width, height);
        return;
    }

    if width == 1 && height == 1 {
        return;
    }

    let row = width * 4;
    let mut out = in_;
    width >>= 1;
    height >>= 1;

    if width == 0 || height == 0 {
        width += height; // get largest
        let mut i: c_int = 0;
        while i < width {
            *out = ((*in_ as c_int + *in_.add(4) as c_int) >> 1) as u8;
            *out.add(1) = ((*in_.add(1) as c_int + *in_.add(5) as c_int) >> 1) as u8;
            *out.add(2) = ((*in_.add(2) as c_int + *in_.add(6) as c_int) >> 1) as u8;
            *out.add(3) = ((*in_.add(3) as c_int + *in_.add(7) as c_int) >> 1) as u8;
            i += 1;
            out = out.add(4);
            in_ = in_.add(8);
        }
        return;
    }

    let row_ = row as usize;
    let mut i: c_int = 0;
    while i < height {
        let mut j: c_int = 0;
        while j < width {
            for k in 0..4usize {
                *out.add(k) = ((*in_.add(k) as c_int
                    + *in_.add(k + 4) as c_int
                    + *in_.add(row_ + k) as c_int
                    + *in_.add(row_ + k + 4) as c_int)
                    >> 2) as u8;
            }
            j += 1;
            out = out.add(4);
            in_ = in_.add(8);
        }
        i += 1;
        in_ = in_.offset(row as isize);
    }
}

/*
==================
R_BlendOverTexture

Apply a color blend over a set of pixels
==================
*/
unsafe fn R_BlendOverTexture(mut data: *mut byte, pixelCount: c_int, blend: *const byte) {
    let inverseAlpha: c_int = 255 - *blend.add(3) as c_int;
    let premult: [c_int; 3] = [
        *blend as c_int * *blend.add(3) as c_int,
        *blend.add(1) as c_int * *blend.add(3) as c_int,
        *blend.add(2) as c_int * *blend.add(3) as c_int,
    ];

    let mut i: c_int = 0;
    while i < pixelCount {
        *data = ((*data as c_int * inverseAlpha + premult[0]) >> 9) as u8;
        *data.add(1) = ((*data.add(1) as c_int * inverseAlpha + premult[1]) >> 9) as u8;
        *data.add(2) = ((*data.add(2) as c_int * inverseAlpha + premult[2]) >> 9) as u8;
        i += 1;
        data = data.add(4);
    }
}

pub(crate) static mipBlendColors: [[byte; 4]; 16] = [
    [0, 0, 0, 0],
    [255, 0, 0, 128],
    [0, 255, 0, 128],
    [0, 0, 255, 128],
    [255, 0, 0, 128],
    [0, 255, 0, 128],
    [0, 0, 255, 128],
    [255, 0, 0, 128],
    [0, 255, 0, 128],
    [0, 0, 255, 128],
    [255, 0, 0, 128],
    [0, 255, 0, 128],
    [0, 0, 255, 128],
    [255, 0, 0, 128],
    [0, 255, 0, 128],
    [0, 0, 255, 128],
];

/*
===============
Upload32

===============
*/
unsafe fn Upload32(
    r: &mut Renderer,
    mut data: *mut c_uint,
    mut width: c_int,
    mut height: c_int,
    mipmap: qboolean,
    picmip: qboolean,
    lightMap: qboolean,
    format: *mut c_int,
    pUploadWidth: *mut c_int,
    pUploadHeight: *mut c_int,
) {
    let mut samples: c_int;
    let scaledBuffer: *mut c_uint;
    // (held to the end: data points into it)
    let mut _resampled: Vec<c_uint>;
    let mut scaled_width: c_int;
    let mut scaled_height: c_int;
    let mut internalFormat: GLenum = GL_RGB;
    let mut rMax: f32 = 0.0;
    let mut gMax: f32 = 0.0;
    let mut bMax: f32 = 0.0;

    //
    // convert to exact power of 2 sizes
    //
    scaled_width = 1;
    while scaled_width < width {
        scaled_width <<= 1;
    }
    scaled_height = 1;
    while scaled_height < height {
        scaled_height <<= 1;
    }
    if r_roundImagesDown.get().integer() != 0 && scaled_width > width {
        scaled_width >>= 1;
    }
    if r_roundImagesDown.get().integer() != 0 && scaled_height > height {
        scaled_height >>= 1;
    }

    if scaled_width != width || scaled_height != height {
        _resampled = vec![0; (scaled_width * scaled_height) as usize];
        ResampleTexture(data, width, height, _resampled.as_mut_ptr(), scaled_width, scaled_height);
        data = _resampled.as_mut_ptr();
        width = scaled_width;
        height = scaled_height;
    }

    //
    // perform optional picmip operation
    //
    if picmip != 0 {
        scaled_width >>= r_picmip.get().integer();
        scaled_height >>= r_picmip.get().integer();
    }

    //
    // clamp to minimum size
    //
    if scaled_width < 1 {
        scaled_width = 1;
    }
    if scaled_height < 1 {
        scaled_height = 1;
    }

    //
    // clamp to the current upper OpenGL limit
    // scale both axis down equally so we don't have to
    // deal with a half mip resampling
    //
    while scaled_width > glConfig.maxTextureSize || scaled_height > glConfig.maxTextureSize {
        scaled_width >>= 1;
        scaled_height >>= 1;
    }
    // (not in the C: see the module doc; only the case where the C hangs)
    if scaled_width < 1 {
        scaled_width = 1;
    }
    if scaled_height < 1 {
        scaled_height = 1;
    }

    let mut scaled: Vec<c_uint> = vec![0; scaled_width as usize * scaled_height as usize];
    scaledBuffer = scaled.as_mut_ptr();

    //
    // scan the texture for each channel's max values
    // and verify if the alpha channel is being used or not
    //
    let c = width.wrapping_mul(height);
    let scan = data as *mut byte;
    samples = 3;
    if lightMap == 0 {
        let mut i: c_int = 0;
        while i < c {
            let s = scan.offset((i * 4) as isize);
            if *s as f32 > rMax {
                rMax = *s as f32;
            }
            if *s.add(1) as f32 > gMax {
                gMax = *s.add(1) as f32;
            }
            if *s.add(2) as f32 > bMax {
                bMax = *s.add(2) as f32;
            }
            if *s.add(3) != 255 {
                samples = 4;
                break;
            }
            i += 1;
        }
        // select proper internal format
        if samples == 3 {
            if glConfig.textureCompression == TC_S3TC {
                internalFormat = GL_RGB4_S3TC;
            } else if r_texturebits.get().integer() == 16 {
                internalFormat = GL_RGB5;
            } else if r_texturebits.get().integer() == 32 {
                internalFormat = GL_RGB8;
            } else {
                internalFormat = 3;
            }
        } else if samples == 4 {
            if r_texturebits.get().integer() == 16 {
                internalFormat = GL_RGBA4;
            } else if r_texturebits.get().integer() == 32 {
                internalFormat = GL_RGBA8;
            } else {
                internalFormat = 4;
            }
        }
    } else {
        internalFormat = 3;
    }
    let _ = (rMax, gMax, bMax);

    'done: {
        // copy or resample data as appropriate for first MIP level
        if scaled_width == width && scaled_height == height {
            if mipmap == 0 {
                tex_image(0, internalFormat as c_int, scaled_width, scaled_height, data as *const c_void);
                *pUploadWidth = scaled_width;
                *pUploadHeight = scaled_height;
                *format = internalFormat as c_int;

                break 'done;
            }
            Com_Memcpy(
                scaledBuffer as *mut c_void,
                data as *const c_void,
                width.wrapping_mul(height).wrapping_mul(4) as usize,
            );
        } else {
            // use the normal mip-mapping function to go down from here
            while width > scaled_width || height > scaled_height {
                R_MipMap(data as *mut byte, width, height);
                width >>= 1;
                height >>= 1;
                if width < 1 {
                    width = 1;
                }
                if height < 1 {
                    height = 1;
                }
            }
            Com_Memcpy(
                scaledBuffer as *mut c_void,
                data as *const c_void,
                width.wrapping_mul(height).wrapping_mul(4) as usize,
            );
        }

        R_LightScaleTexture(r, scaledBuffer, scaled_width, scaled_height, (mipmap == 0) as qboolean);

        *pUploadWidth = scaled_width;
        *pUploadHeight = scaled_height;
        *format = internalFormat as c_int;

        tex_image(0, internalFormat as c_int, scaled_width, scaled_height, scaledBuffer as *const c_void);

        if mipmap != 0 {
            let mut miplevel: c_int = 0;
            while scaled_width > 1 || scaled_height > 1 {
                R_MipMap(scaledBuffer as *mut byte, scaled_width, scaled_height);
                scaled_width >>= 1;
                scaled_height >>= 1;
                if scaled_width < 1 {
                    scaled_width = 1;
                }
                if scaled_height < 1 {
                    scaled_height = 1;
                }
                miplevel += 1;

                // mipBlendColors has 16 entries (see the module notes)
                if r_colorMipLevels.get().integer() != 0 && (miplevel as usize) < mipBlendColors.len() {
                    R_BlendOverTexture(
                        scaledBuffer as *mut byte,
                        scaled_width * scaled_height,
                        mipBlendColors[miplevel as usize].as_ptr(),
                    );
                }

                tex_image(
                    miplevel,
                    internalFormat as c_int,
                    scaled_width,
                    scaled_height,
                    scaledBuffer as *const c_void,
                );
            }
        }
    }
    // done:

    if mipmap != 0 {
        tex_filter(r.images.gl_filter_min, r.images.gl_filter_max);
    } else {
        tex_filter(GL_LINEAR as c_int, GL_LINEAR as c_int);
    }

    GL_CheckErrors();
}

/*
================
R_CreateImage

This is the only way any image_t are created
================
*/
pub unsafe fn R_CreateImage(
    r: &mut Renderer,
    name: *const c_char,
    pic: *const byte,
    width: c_int,
    height: c_int,
    mipmap: qboolean,
    allowPicmip: qboolean,
    glWrapClampMode: c_int,
) -> *mut image_t {
    let mut isLightmap: qboolean = qfalse;

    if strlen(name) >= MAX_QPATH as usize {
        ri_error!(ERR_DROP, "R_CreateImage: \"%s\" is too long\n", name);
    }
    if strncmp(name, cs!("*lightmap"), 9) == 0 {
        isLightmap = qtrue;
    }

    if r.tr.numImages == MAX_DRAWIMAGES {
        ri_error!(ERR_DROP, "R_CreateImage: MAX_DRAWIMAGES hit\n");
    }

    let mut boxed = Box::<image_t>::default();
    let image: *mut image_t = &mut *boxed;
    r.images.images.push(boxed);
    r.tr.images[r.tr.numImages as usize] = image;
    (*image).texnum = (1024 + r.tr.numImages) as GLuint;
    r.tr.numImages += 1;

    (*image).mipmap = mipmap;
    (*image).allowPicmip = allowPicmip;

    strcpy((*image).imgName.as_mut_ptr(), name);

    (*image).width = width;
    (*image).height = height;
    (*image).wrapClampMode = glWrapClampMode;

    // lightmaps are always allocated on TMU 1
    if qgl().multitexture() && isLightmap != 0 {
        (*image).TMU = 1;
    } else {
        (*image).TMU = 0;
    }

    if qgl().multitexture() {
        GL_SelectTexture((*image).TMU);
    }

    GL_Bind(r, image);

    Upload32(
        r,
        pic as *mut c_uint,
        (*image).width,
        (*image).height,
        (*image).mipmap,
        allowPicmip,
        isLightmap,
        addr_of_mut!((*image).internalFormat),
        addr_of_mut!((*image).uploadWidth),
        addr_of_mut!((*image).uploadHeight),
    );

    tex_wrap(glWrapClampMode);

    bind_texture(0);

    if (*image).TMU == 1 {
        GL_SelectTexture(0);
    }

    let hash = generateHashValue(name);
    (*image).next = r.images.hashTable[hash as usize];
    r.images.hashTable[hash as usize] = image;

    image
}

/*
=========================================================

TGA, BMP AND PCX LOADING (imagefile.rs)

=========================================================
*/

/// The file `name` as the loaders read it, or None if it is not there.
unsafe fn read_image_file(name: *const c_char) -> Option<Vec<u8>> {
    let mut buffer: *mut byte = null_mut();
    let len = ri!(FS_ReadFile(name, addr_of_mut!(buffer) as *mut *mut c_void));
    if buffer.is_null() {
        return None;
    }
    let data = std::slice::from_raw_parts(buffer as *const u8, len.max(0) as usize).to_vec();
    ri!(FS_FreeFile(buffer as *mut c_void));
    Some(data)
}

/// A decoded picture into an ri.Malloc'd buffer, as R_LoadImage gives it
unsafe fn give_picture(p: Picture, pic: *mut *mut byte, width: *mut c_int, height: *mut c_int) {
    let out = ri!(Malloc(p.rgba.len() as c_int)) as *mut byte;
    std::ptr::copy_nonoverlapping(p.rgba.as_ptr(), out, p.rgba.len());
    *pic = out;
    *width = p.width;
    *height = p.height;
}

/// `ri.Printf(level, "%s", msg)`
unsafe fn print_owned(level: c_int, msg: String) {
    let mut msg = msg.into_bytes();
    msg.push(0);
    ri_printf!(level, "%s", msg.as_ptr() as *const c_char);
}

/// ri.Error(ERR_DROP) with a loader's message, with nothing left owned
/// (ri.Error does not return)
unsafe fn image_error(msg: String) -> ! {
    let mut buf = [0u8; 1024];
    let n = msg.len().min(buf.len() - 1);
    buf[..n].copy_from_slice(&msg.as_bytes()[..n]);
    drop(msg);
    ri_error!(ERR_DROP, "%s", buf.as_ptr() as *const c_char);
}

unsafe fn LoadTGA(name: *const c_char, pic: *mut *mut byte, width: *mut c_int, height: *mut c_int) {
    let Some(data) = read_image_file(name) else { return };
    let result = imagefile::load_tga(&data, &CStr::from_ptr(name).to_string_lossy());
    drop(data);
    match result {
        Ok((p, top_down)) => {
            give_picture(p, pic, width, height);
            if top_down {
                ri_printf!(PRINT_WARNING, "WARNING: '%s' TGA file header declares top-down image, ignoring\n", name);
            }
        }
        Err(e) => image_error(e),
    }
}

unsafe fn LoadBMP(name: *const c_char, pic: *mut *mut byte, width: *mut c_int, height: *mut c_int) {
    let Some(data) = read_image_file(name) else { return };
    let result = imagefile::load_bmp(&data, &CStr::from_ptr(name).to_string_lossy());
    drop(data);
    match result {
        Ok(p) => give_picture(p, pic, width, height),
        Err(e) => image_error(e),
    }
}

unsafe fn LoadPCX(name: *const c_char, pic: *mut *mut byte, width: *mut c_int, height: *mut c_int) {
    let Some(data) = read_image_file(name) else { return };
    match imagefile::load_pcx(&data, &CStr::from_ptr(name).to_string_lossy()) {
        Ok(p) => give_picture(p, pic, width, height),
        Err(PcxError::Bad(msg)) => print_owned(PRINT_ALL as c_int, msg),
        Err(PcxError::Malformed(msg)) => print_owned(PRINT_DEVELOPER as c_int, msg),
    }
}

/// LoadJPG: the file decoded by q3jpeg (jpeg-6's decoding, pixel for
/// pixel, in safe Rust) into an ri.Malloc'd RGBA picture. jpeg-6's first
/// warning is printed as its emit_message does (ri.Printf(PRINT_ALL)), its
/// errors end in ri.Error(ERR_FATAL) as its error_exit does, with the file
/// not freed (the C's longjmp skips FS_FreeFile too).
unsafe fn LoadJPG(filename: *const c_char, pic: *mut *mut c_uchar, width: *mut c_int, height: *mut c_int) {
    let mut fbuffer: *mut byte = null_mut();
    let len = ri!(FS_ReadFile(filename, addr_of_mut!(fbuffer) as *mut *mut c_void));
    if fbuffer.is_null() {
        return;
    }
    let data = std::slice::from_raw_parts(fbuffer as *const u8, len.max(0) as usize);
    let image = match q3jpeg::decode(data) {
        Ok(image) => image,
        Err(e) => {
            // the message in a stack buffer (JMSG_LENGTH_MAX), and nothing
            // left owned: ri.Error does not return
            let mut msg = [0u8; 200];
            let n = e.0.len().min(msg.len() - 1);
            msg[..n].copy_from_slice(&e.0.as_bytes()[..n]);
            drop(e);
            ri_error!(ERR_FATAL, "%s\n", msg.as_ptr() as *const c_char);
        }
    };
    if let Some(w) = &image.warning {
        let mut msg = w.clone().into_bytes();
        msg.push(0);
        ri_printf!(PRINT_ALL, "%s\n", msg.as_ptr() as *const c_char);
    }
    let out = ri!(Malloc(image.rgba.len() as c_int)) as *mut c_uchar;
    std::ptr::copy_nonoverlapping(image.rgba.as_ptr(), out, image.rgba.len());
    *pic = out;
    *width = image.width as c_int;
    *height = image.height as c_int;
    ri!(FS_FreeFile(fbuffer as *mut c_void));
}

/// SaveJPG: the picture (glReadPixels's RGBA, rows bottom to top) written
/// to `filename` as a JPEG of the given quality by q3jpeg's encoder.
pub unsafe extern "C-unwind" fn SaveJPG(
    filename: *mut c_char,
    quality: c_int,
    image_width: c_int,
    image_height: c_int,
    image_buffer: *mut c_uchar,
) {
    let (w, h) = (image_width as usize, image_height as usize);
    let stride = w * 4;
    let pixels = std::slice::from_raw_parts(image_buffer, stride * h);
    let rgba: Vec<u8> = pixels.chunks_exact(stride).rev().flatten().copied().collect();
    let jpeg = q3jpeg::encode(&rgba, w as u32, h as u32, quality);
    ri!(FS_WriteFile(filename, jpeg.as_ptr() as *const c_void, jpeg.len() as c_int));
}

//===================================================================

/// `strcpy(dest, src)` into a MAX_QPATH buffer: cut at MAX_QPATH - 1 (the
/// C overflows the buffer for longer names)
unsafe fn strcpy_qpath(dest: &mut [c_char; MAX_QPATH as usize], src: *const c_char) {
    let n = strlen(src).min(MAX_QPATH as usize - 1);
    std::ptr::copy_nonoverlapping(src, dest.as_mut_ptr(), n);
    dest[n] = 0;
}

/*
=================
R_LoadImage

Loads any of the supported image types into a cannonical
32 bit format.
=================
*/
pub unsafe extern "C-unwind" fn R_LoadImage(
    name: *const c_char,
    pic: *mut *mut byte,
    width: *mut c_int,
    height: *mut c_int,
) {
    *pic = null_mut();
    *width = 0;
    *height = 0;

    let mut len = strlen(name) as c_int;
    if len < 5 {
        return;
    }

    let ext = name.add((len - 4) as usize);
    if Q_stricmp(ext, cs!(".tga")) == 0 {
        LoadTGA(name, pic, width, height); // try tga first
        if (*pic).is_null() {
            let mut altname = [0 as c_char; MAX_QPATH as usize]; // try jpg in place of tga
            strcpy_qpath(&mut altname, name);
            len = strlen(altname.as_ptr()) as c_int;
            altname[(len - 3) as usize] = b'j' as c_char;
            altname[(len - 2) as usize] = b'p' as c_char;
            altname[(len - 1) as usize] = b'g' as c_char;
            LoadJPG(altname.as_ptr(), pic, width, height);
        }
    } else if Q_stricmp(ext, cs!(".pcx")) == 0 {
        LoadPCX(name, pic, width, height);
    } else if Q_stricmp(ext, cs!(".bmp")) == 0 {
        LoadBMP(name, pic, width, height);
    } else if Q_stricmp(ext, cs!(".jpg")) == 0 {
        LoadJPG(name, pic, width, height);
    }
}

/*
===============
R_FindImageFile

Finds or loads the given image.
Returns NULL if it fails, not a default image.
==============
*/
pub unsafe fn R_FindImageFile(
    r: &mut Renderer,
    name: *const c_char,
    mipmap: qboolean,
    allowPicmip: qboolean,
    glWrapClampMode: c_int,
) -> *mut image_t {
    let mut width: c_int = 0;
    let mut height: c_int = 0;
    let mut pic: *mut byte = null_mut();

    if name.is_null() {
        return null_mut();
    }

    let hash = generateHashValue(name);

    //
    // see if the image is already loaded
    //
    let mut image = r.images.hashTable[hash as usize];
    while !image.is_null() {
        if strcmp(name, (*image).imgName.as_ptr()) == 0 {
            // the white image can be used with any set of parms, but other mismatches are errors
            if strcmp(name, cs!("*white")) != 0 {
                if (*image).mipmap != mipmap {
                    ri_printf!(PRINT_DEVELOPER, "WARNING: reused image %s with mixed mipmap parm\n", name);
                }
                if (*image).allowPicmip != allowPicmip {
                    ri_printf!(PRINT_DEVELOPER, "WARNING: reused image %s with mixed allowPicmip parm\n", name);
                }
                if (*image).wrapClampMode != glWrapClampMode {
                    ri_printf!(PRINT_ALL, "WARNING: reused image %s with mixed glWrapClampMode parm\n", name);
                }
            }
            return image;
        }
        image = (*image).next;
    }

    //
    // load the pic from disk
    //
    R_LoadImage(name, &mut pic, &mut width, &mut height);
    if pic.is_null() {
        // if we dont get a successful load
        let mut altname = [0 as c_char; MAX_QPATH as usize]; // copy the name
        strcpy_qpath(&mut altname, name);
        let len = strlen(altname.as_ptr()) as c_int;
        // and try upper case extension for unix systems (the C writes
        // before altname for names under 3 characters)
        for k in [3, 2, 1] {
            let i = len - k;
            if i >= 0 {
                altname[i as usize] = toupper(altname[i as usize] as c_int) as c_char;
            }
        }
        ri_printf!(PRINT_ALL, "trying %s...\n", altname.as_ptr());
        R_LoadImage(altname.as_ptr(), &mut pic, &mut width, &mut height);
        if pic.is_null() {
            // if that fails
            return null_mut(); // bail
        }
    }

    let image = R_CreateImage(r, name, pic, width, height, mipmap, allowPicmip, glWrapClampMode);
    ri!(Free(pic as *mut c_void));
    image
}

/*
================
R_CreateDlightImage
================
*/
const DLIGHT_SIZE: usize = 16;
unsafe fn R_CreateDlightImage(r: &mut Renderer) {
    let mut data = [[[0 as byte; 4]; DLIGHT_SIZE]; DLIGHT_SIZE];

    // make a centered inverse-square falloff blob for dynamic lighting
    for x in 0..DLIGHT_SIZE {
        for y in 0..DLIGHT_SIZE {
            let half = (DLIGHT_SIZE / 2) as f32;
            let d: f32 = (half - 0.5f32 - x as f32) * (half - 0.5f32 - x as f32)
                + (half - 0.5f32 - y as f32) * (half - 0.5f32 - y as f32);
            let mut b = c_ftoi(4000 as f32 / d);
            if b > 255 {
                b = 255;
            } else if b < 75 {
                b = 0;
            }
            data[y][x][0] = b as u8;
            data[y][x][1] = b as u8;
            data[y][x][2] = b as u8;
            data[y][x][3] = 255;
        }
    }
    r.tr.dlightImage = R_CreateImage(
        r,
        cs!("*dlight"),
        data.as_ptr() as *const byte,
        DLIGHT_SIZE as c_int,
        DLIGHT_SIZE as c_int,
        qfalse,
        qfalse,
        GL_CLAMP as c_int,
    );
}

/*
=================
R_InitFogTable
=================
*/
pub(crate) fn R_InitFogTable(r: &mut Renderer) {
    // black_box: a constant exponent of 0.5 would let LLVM turn pow into
    // sqrt; gcc calls pow
    let exp: f32 = std::hint::black_box(0.5);

    for i in 0..FOG_TABLE_SIZE {
        let d = ((i as f32 / (FOG_TABLE_SIZE - 1) as f32) as f64).powf(exp as f64) as f32;

        r.tr.fogTable[i as usize] = d;
    }
}

/*
================
R_FogFactor

Returns a 0.0 to 1.0 fog density value
This is called for each texel of the fog texture on startup
and for each vertex of transparent shaders in fog dynamically
================
*/
pub(crate) fn R_FogFactor(r: &mut Renderer, mut s: f32, t: f32) -> f32 {
    s = (s as f64 - 1.0 / 512.0) as f32;
    if s < 0.0 {
        return 0.0;
    }
    if (t as f64) < 1.0 / 32.0 {
        return 0.0;
    }
    if (t as f64) < 31.0 / 32.0 {
        s *= (t - 1.0f32 / 32.0f32) / (30.0f32 / 32.0f32);
    }

    // we need to leave a lot of clamp range
    s *= 8.0;

    if s as f64 > 1.0 {
        s = 1.0;
    }

    let i = c_ftoi(s * (FOG_TABLE_SIZE - 1) as f32);
    // a NaN s gives INT_MIN in the C (a read outside the table)
    if i < 0 || i >= FOG_TABLE_SIZE {
        return 0.0;
    }
    r.tr.fogTable[i as usize]
}

/*
================
R_CreateFogImage
================
*/
const FOG_S: c_int = 256;
const FOG_T: c_int = 32;
unsafe fn R_CreateFogImage(r: &mut Renderer) {
    let mut data_buf: Vec<byte> = vec![0; (FOG_S * FOG_T * 4) as usize];
    let data = data_buf.as_mut_ptr();

    // S is distance, T is depth
    for x in 0..FOG_S {
        for y in 0..FOG_T {
            let d = R_FogFactor(r, (x as f32 + 0.5f32) / FOG_S as f32, (y as f32 + 0.5f32) / FOG_T as f32);

            let o = data.add(((y * FOG_S + x) * 4) as usize);
            *o = 255;
            *o.add(1) = 255;
            *o.add(2) = 255;
            *o.add(3) = c_ftoi(255 as f32 * d) as u8;
        }
    }
    // standard openGL clamping doesn't really do what we want -- it includes
    // the border color at the edges.  OpenGL 1.2 has clamp-to-edge, which does
    // what we want.
    r.tr.fogImage = R_CreateImage(r, cs!("*fog"), data, FOG_S, FOG_T, qfalse, qfalse, GL_CLAMP as c_int);

    // white (into texture 0: R_CreateImage left that bound)
    q3vk::tex_border_white(bound_texture(), true);
}

/*
==================
R_CreateDefaultImage
==================
*/
const DEFAULT_SIZE: usize = 16;
unsafe fn R_CreateDefaultImage(r: &mut Renderer) {
    let mut data = [[[0 as byte; 4]; DEFAULT_SIZE]; DEFAULT_SIZE];

    // the default image will be a box, to allow you to see the mapping coordinates
    Com_Memset(data.as_mut_ptr() as *mut c_void, 32, size_of::<[[[byte; 4]; DEFAULT_SIZE]; DEFAULT_SIZE]>());
    for x in 0..DEFAULT_SIZE {
        data[0][x] = [255; 4];
        data[x][0] = [255; 4];
        data[DEFAULT_SIZE - 1][x] = [255; 4];
        data[x][DEFAULT_SIZE - 1] = [255; 4];
    }
    r.tr.defaultImage = R_CreateImage(
        r,
        cs!("*default"),
        data.as_ptr() as *const byte,
        DEFAULT_SIZE as c_int,
        DEFAULT_SIZE as c_int,
        qtrue,
        qfalse,
        GL_REPEAT as c_int,
    );
}

/*
==================
R_CreateBuiltinImages
==================
*/
pub(crate) unsafe fn R_CreateBuiltinImages(r: &mut Renderer) {
    let mut data = [[[0 as byte; 4]; DEFAULT_SIZE]; DEFAULT_SIZE];

    R_CreateDefaultImage(r);

    // we use a solid white image instead of disabling texturing
    Com_Memset(data.as_mut_ptr() as *mut c_void, 255, size_of::<[[[byte; 4]; DEFAULT_SIZE]; DEFAULT_SIZE]>());
    r.tr.whiteImage =
        R_CreateImage(r, cs!("*white"), data.as_ptr() as *const byte, 8, 8, qfalse, qfalse, GL_REPEAT as c_int);

    // with overbright bits active, we need an image which is some fraction of full color,
    // for default lightmaps, etc
    for x in 0..DEFAULT_SIZE {
        for y in 0..DEFAULT_SIZE {
            data[y][x][0] = r.tr.identityLightByte as u8;
            data[y][x][1] = r.tr.identityLightByte as u8;
            data[y][x][2] = r.tr.identityLightByte as u8;
            data[y][x][3] = 255;
        }
    }

    r.tr.identityLightImage =
        R_CreateImage(r, cs!("*identityLight"), data.as_ptr() as *const byte, 8, 8, qfalse, qfalse, GL_REPEAT as c_int);

    for x in 0..32 {
        // scratchimage is usually used for cinematic drawing
        r.tr.scratchImage[x] = R_CreateImage(
            r,
            cs!("*scratch"),
            data.as_ptr() as *const byte,
            DEFAULT_SIZE as c_int,
            DEFAULT_SIZE as c_int,
            qfalse,
            qtrue,
            GL_CLAMP as c_int,
        );
    }

    R_CreateDlightImage(r);
    R_CreateFogImage(r);
}

/*
===============
R_SetColorMappings
===============
*/
pub unsafe fn R_SetColorMappings(r: &mut Renderer) {
    // setup the overbright lighting (the gamma ramp is always the
    // hardware's: q3vk applies it at swap)
    r.tr.overbrightBits = r_overBrightBits.get().integer();

    // never overbright in windowed mode
    if glConfig.isFullscreen == 0 {
        r.tr.overbrightBits = 0;
    }

    // allow 2 overbright bits in 24 bit, but only 1 in 16 bit
    if glConfig.colorBits > 16 {
        if r.tr.overbrightBits > 2 {
            r.tr.overbrightBits = 2;
        }
    } else {
        if r.tr.overbrightBits > 1 {
            r.tr.overbrightBits = 1;
        }
    }
    if r.tr.overbrightBits < 0 {
        r.tr.overbrightBits = 0;
    }

    r.tr.identityLight = 1.0f32 / (1i32 << r.tr.overbrightBits) as f32;
    r.tr.identityLightByte = c_ftoi(255 as f32 * r.tr.identityLight);

    if r_intensity.get().value() <= 1.0 {
        ri!(Cvar_Set(cs!("r_intensity"), cs!("1")));
    }

    if r_gamma.get().value() < 0.5f32 {
        ri!(Cvar_Set(cs!("r_gamma"), cs!("0.5")));
    } else if r_gamma.get().value() > 3.0f32 {
        ri!(Cvar_Set(cs!("r_gamma"), cs!("3.0")));
    }

    let g = r_gamma.get().value();

    let shift = r.tr.overbrightBits;

    for i in 0..256 {
        let mut inf: c_int;
        if g == 1.0 {
            inf = i;
        } else {
            inf = c_dtoi(255.0 * ((i as f32 / 255.0f32) as f64).powf((1.0f32 / g) as f64) + 0.5f32 as f64);
        }
        inf = inf.wrapping_shl(shift as u32);
        if inf < 0 {
            inf = 0;
        }
        if inf > 255 {
            inf = 255;
        }
        r.images.s_gammatable[i as usize] = inf as u8;
    }

    for i in 0..256 {
        let mut j = c_ftoi(i as f32 * r_intensity.get().value());
        if j > 255 {
            j = 255;
        }
        r.images.s_intensitytable[i as usize] = j as u8;
    }

    GLimp_SetGamma(
        r.images.s_gammatable.as_mut_ptr(),
        r.images.s_gammatable.as_mut_ptr(),
        r.images.s_gammatable.as_mut_ptr(),
    );
}

/*
===============
R_InitImages
===============
*/
pub(crate) unsafe fn R_InitImages(r: &mut Renderer) {
    r.images.images.clear();
    Com_Memset(
        addr_of_mut!(r.images.hashTable) as *mut c_void,
        0,
        size_of::<[*mut image_t; FILE_HASH_SIZE as usize]>(),
    );
    // build brightness translation tables
    R_SetColorMappings(r);

    // create default texture and white texture
    R_CreateBuiltinImages(r);
}

/*
===============
R_DeleteTextures
===============
*/
pub(crate) unsafe fn R_DeleteTextures(r: &mut Renderer) {
    let mut i: c_int = 0;
    while i < r.tr.numImages {
        let texnum = (*r.tr.images[i as usize]).texnum;
        q3vk::delete_texture(texnum);
        for b in glState.bound.iter_mut() {
            if *b == texnum {
                *b = 0;
            }
        }
        i += 1;
    }
    Com_Memset(addr_of_mut!(r.tr.images) as *mut c_void, 0, size_of::<[*mut image_t; MAX_DRAWIMAGES as usize]>());

    r.tr.numImages = 0;

    Com_Memset(addr_of_mut!(glState.currenttextures) as *mut c_void, 0, size_of::<[c_int; 2]>());
    // (the C checks qglBindTexture, which is always there when this runs)
    if qgl().multitexture() {
        GL_SelectTexture(1);
        bind_texture(0);
        GL_SelectTexture(0);
        bind_texture(0);
    } else {
        bind_texture(0);
    }
}

/*
============================================================================

SKINS

============================================================================
*/

/*
==================
CommaParse

This is unfortunate, but the skin files aren't
compatable with our normal parsing rules.
==================
*/
unsafe fn CommaParse(r: &mut Renderer, data_p: *mut *mut c_char) -> *mut c_char {
    let mut c: c_int;
    let mut len: c_int = 0;

    let mut data = *data_p;
    r.images.com_token[0] = 0;

    // make sure incoming data is valid
    if data.is_null() {
        *data_p = null_mut();
        return r.images.com_token.as_mut_ptr();
    }

    loop {
        // skip whitespace
        loop {
            c = *data as c_int;
            if c > b' ' as c_int {
                break;
            }
            if c == 0 {
                break;
            }
            data = data.add(1);
        }

        c = *data as c_int;

        // skip double slash comments
        if c == b'/' as c_int && *data.add(1) == b'/' as c_char {
            while *data != 0 && *data != b'\n' as c_char {
                data = data.add(1);
            }
        }
        // skip /* */ comments
        else if c == b'/' as c_int && *data.add(1) == b'*' as c_char {
            while *data != 0 && (*data != b'*' as c_char || *data.add(1) != b'/' as c_char) {
                data = data.add(1);
            }
            if *data != 0 {
                data = data.add(2);
            }
        } else {
            break;
        }
    }

    if c == 0 {
        return cs!("") as *mut c_char;
    }

    // handle quoted strings
    if c == b'"' as c_int {
        data = data.add(1);
        loop {
            c = *data as c_int;
            data = data.add(1);
            if c == b'"' as c_int || c == 0 {
                // the C writes com_token[MAX_TOKEN_CHARS] for a full token
                r.images.com_token[(len as usize).min(MAX_TOKEN_CHARS as usize - 1)] = 0;
                *data_p = data;
                return r.images.com_token.as_mut_ptr();
            }
            if len < MAX_TOKEN_CHARS {
                r.images.com_token[len as usize] = c as c_char;
                len += 1;
            }
        }
    }

    // parse a regular word
    loop {
        if len < MAX_TOKEN_CHARS {
            r.images.com_token[len as usize] = c as c_char;
            len += 1;
        }
        data = data.add(1);
        c = *data as c_int;
        if !(c > 32 && c != b',' as c_int) {
            break;
        }
    }

    if len == MAX_TOKEN_CHARS {
        //		Com_Printf ("Token exceeded %i chars, discarded.\n", MAX_TOKEN_CHARS);
        len = 0;
    }
    r.images.com_token[len as usize] = 0;

    *data_p = data;
    r.images.com_token.as_mut_ptr()
}

/*
===============
RE_RegisterSkin

===============
*/
pub(crate) unsafe fn RE_RegisterSkin(r: &mut Renderer, name: *const c_char) -> qhandle_t {
    let mut skin: *mut skin_t;
    let mut text: *mut c_char = null_mut();
    let mut surfName = [0 as c_char; MAX_QPATH as usize];

    if name.is_null() || *name == 0 {
        com_printf!(cs!("Empty name passed to RE_RegisterSkin\n"));
        return 0;
    }

    if strlen(name) >= MAX_QPATH as usize {
        com_printf!(cs!("Skin name exceeds MAX_QPATH\n"));
        return 0;
    }

    // see if the skin is already loaded
    let mut hSkin: qhandle_t = 1;
    while hSkin < r.tr.numSkins {
        skin = r.tr.skins[hSkin as usize];
        if Q_stricmp((*skin).name.as_ptr(), name) == 0 {
            if (*skin).numSurfaces == 0 {
                return 0; // default skin
            }
            return hSkin;
        }
        hSkin += 1;
    }

    // allocate a new skin
    if r.tr.numSkins == MAX_SKINS {
        ri_printf!(PRINT_WARNING, "WARNING: RE_RegisterSkin( '%s' ) MAX_SKINS hit\n", name);
        return 0;
    }
    r.tr.numSkins += 1;
    skin = ri!(Hunk_Alloc(size_of::<skin_t>() as c_int, h_low)) as *mut skin_t;
    r.tr.skins[hSkin as usize] = skin;
    Q_strncpyz((*skin).name.as_mut_ptr(), name, size_of::<[c_char; MAX_QPATH as usize]>() as c_int);
    (*skin).numSurfaces = 0;

    // make sure the render thread is stopped
    R_SyncRenderThread(r);

    // If not a .skin file, load as a single shader (a name under 5
    // characters is compared from before its start in the C)
    let n = strlen(name);
    if n < 5 || strcmp(name.add(n - 5), cs!(".skin")) != 0 {
        (*skin).numSurfaces = 1;
        // sizeof(skin->surfaces[0]): a pointer, not a skinSurface_t (see
        // the module doc); `shader` lands in the next allocation
        (*skin).surfaces[0] = ri!(Hunk_Alloc(size_of::<*mut skinSurface_t>() as c_int, h_low)) as *mut skinSurface_t;
        let sh = R_FindShader(r, name, LIGHTMAP_NONE, qtrue);
        (*(*skin).surfaces[0]).shader = sh;
        return hSkin;
    }

    // load and parse the skin file
    ri!(FS_ReadFile(name, addr_of_mut!(text) as *mut *mut c_void));
    if text.is_null() {
        return 0;
    }

    let mut text_p = text;
    while !text_p.is_null() && *text_p != 0 {
        // get surface name
        let mut token = CommaParse(r, &mut text_p);
        Q_strncpyz(surfName.as_mut_ptr(), token, size_of::<[c_char; MAX_QPATH as usize]>() as c_int);

        if *token == 0 {
            break;
        }
        // lowercase the surface name so skin compares are faster
        Q_strlwr(surfName.as_mut_ptr());

        if *text_p == b',' as c_char {
            text_p = text_p.add(1);
        }

        if !strstr(token, cs!("tag_")).is_null() {
            continue;
        }

        // parse the shader name
        token = CommaParse(r, &mut text_p);

        if (*skin).numSurfaces >= MD3_MAX_SURFACES {
            // the C writes past skin->surfaces[]
            R_FindShader(r, token, LIGHTMAP_NONE, qtrue);
            continue;
        }
        let surf = ri!(Hunk_Alloc(size_of::<skinSurface_t>() as c_int, h_low)) as *mut skinSurface_t;
        (*skin).surfaces[(*skin).numSurfaces as usize] = surf;
        Q_strncpyz((*surf).name.as_mut_ptr(), surfName.as_ptr(), size_of::<[c_char; MAX_QPATH as usize]>() as c_int);
        (*surf).shader = R_FindShader(r, token, LIGHTMAP_NONE, qtrue);
        (*skin).numSurfaces += 1;
    }

    ri!(FS_FreeFile(text as *mut c_void));

    // never let a skin have 0 shaders
    if (*skin).numSurfaces == 0 {
        return 0; // use default skin
    }

    hSkin
}

/*
===============
R_InitSkins
===============
*/
pub(crate) unsafe fn R_InitSkins(r: &mut Renderer) {
    r.tr.numSkins = 1;

    // make the default skin have all default shaders
    let skin = ri!(Hunk_Alloc(size_of::<skin_t>() as c_int, h_low)) as *mut skin_t;
    r.tr.skins[0] = skin;
    Q_strncpyz((*skin).name.as_mut_ptr(), cs!("<default skin>"), size_of::<[c_char; MAX_QPATH as usize]>() as c_int);
    (*skin).numSurfaces = 1;
    // The C allocates sizeof(*skin->surfaces), a pointer (8 bytes, 32 on
    // the hunk), and writes the shader at offset 64, past the block: into
    // free hunk space, which the next Hunk_Alloc (R_ModelInit's model_t)
    // clears. So the default skin's shader ends up NULL (skinlist prints
    // "(null)"). The port allocates the same block, so the hunk is laid
    // out as the C's, and skips the write, whose only effect is cleared.
    (*skin).surfaces[0] = ri!(Hunk_Alloc(size_of::<*mut skinSurface_t>() as c_int, h_low)) as *mut skinSurface_t;
}

/*
===============
R_GetSkinByHandle
===============
*/
pub fn R_GetSkinByHandle(r: &mut Renderer, hSkin: qhandle_t) -> *mut skin_t {
    if hSkin < 1 || hSkin >= r.tr.numSkins {
        return r.tr.skins[0];
    }
    r.tr.skins[hSkin as usize]
}

/*
===============
R_SkinList_f
===============
*/
pub(crate) unsafe fn R_SkinList_f(r: &mut Renderer) {
    ri_printf!(PRINT_ALL, "------------------\n");

    let mut i: c_int = 0;
    while i < r.tr.numSkins {
        let skin = r.tr.skins[i as usize];

        ri_printf!(PRINT_ALL, "%3i:%s\n", i, (*skin).name.as_ptr());
        let mut j: c_int = 0;
        while j < (*skin).numSurfaces {
            let s = (*skin).surfaces[j as usize];
            // the default skin's shader is NULL (R_InitSkins): the C passes
            // &NULL->name, NULL, and printf prints "(null)"
            let sh = (*s).shader;
            let shname = if sh.is_null() { std::ptr::null() } else { (*sh).name.as_ptr() };
            ri_printf!(PRINT_ALL, "       %s = %s\n", (*s).name.as_ptr(), shname);
            j += 1;
        }
        i += 1;
    }
    ri_printf!(PRINT_ALL, "------------------\n");
}
