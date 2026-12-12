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
//!   wrote `shader` past a too small allocation (the default skin's
//!   shader read back NULL); the port's skins own their surfaces, and the
//!   default skin's shader is tr.defaultShader, as in the 1.32 source.
//!   RE_RegisterSkin also compares `name + strlen(name) - 5` with ".skin"
//!   for names under 5 characters (before the string; the port treats them
//!   as not .skin files), and writes past skin->surfaces[MD3_MAX_SURFACES]
//!   for a .skin file with more surfaces (the port looks the shader up but
//!   does not store it).
use crate::imagefile::{self, PcxError, Picture};
use crate::shared::*;
use crate::tr_backend::{GL_Bind, GL_SelectTexture};
use crate::tr_cmds::R_SyncRenderThread;
use crate::tr_init::{
    multitexture, r_colorMipLevels, r_gamma, r_intensity, r_overBrightBits, r_picmip, r_roundImagesDown,
    r_simpleMipMaps, r_texturebits,
};
use crate::tr_shader::R_FindShader;
use q3shared::q_shared::{Q_stricmp, Q_strlwr, Q_strncpyz};

/// tr_image.c's file statics, in the [`Renderer`]. The images themselves
/// are `r.tr.images`; the hash table names them by [`ImageId`].
pub struct ImageState {
    pub(crate) s_intensitytable: [byte; 256],
    pub(crate) s_gammatable: [u8; 256],
    pub(crate) gl_filter_min: c_int,
    pub(crate) gl_filter_max: c_int,
    pub(crate) hashTable: [Option<ImageId>; FILE_HASH_SIZE as usize],
}

impl ImageState {
    pub(crate) const fn new() -> Self {
        ImageState {
            s_intensitytable: [0; 256],
            s_gammatable: [0; 256],
            gl_filter_min: GL_LINEAR_MIPMAP_NEAREST as c_int,
            gl_filter_max: GL_LINEAR as c_int,
            hashTable: [None; FILE_HASH_SIZE as usize],
        }
    }
}

const FILE_HASH_SIZE: c_int = 1024;

// qgl.h
const GL_RGB4_S3TC: u32 = 0x83A1;

/*
** R_GammaCorrect
*/
pub fn R_GammaCorrect(r: &Renderer, buffer: &mut [u8]) {
    for b in buffer.iter_mut() {
        *b = r.images.s_gammatable[*b as usize];
    }
}

pub(crate) const modes: [textureMode_t; 6] = [
    textureMode_t { name: c"GL_NEAREST", minimize: GL_NEAREST as c_int, maximize: GL_NEAREST as c_int },
    textureMode_t { name: c"GL_LINEAR", minimize: GL_LINEAR as c_int, maximize: GL_LINEAR as c_int },
    textureMode_t {
        name: c"GL_NEAREST_MIPMAP_NEAREST",
        minimize: GL_NEAREST_MIPMAP_NEAREST as c_int,
        maximize: GL_NEAREST as c_int,
    },
    textureMode_t {
        name: c"GL_LINEAR_MIPMAP_NEAREST",
        minimize: GL_LINEAR_MIPMAP_NEAREST as c_int,
        maximize: GL_LINEAR as c_int,
    },
    textureMode_t {
        name: c"GL_NEAREST_MIPMAP_LINEAR",
        minimize: GL_NEAREST_MIPMAP_LINEAR as c_int,
        maximize: GL_NEAREST as c_int,
    },
    textureMode_t {
        name: c"GL_LINEAR_MIPMAP_LINEAR",
        minimize: GL_LINEAR_MIPMAP_LINEAR as c_int,
        maximize: GL_LINEAR as c_int,
    },
];

/// The texture bound on the selected unit: the one glTexImage2D and
/// glTexParameter change in the C
pub(crate) fn bound_texture(r: &Renderer) -> GLuint {
    r.glState.gl.units[r.glState.currenttmu as usize].bound
}

/// glBindTexture on the selected unit
pub(crate) fn bind_texture(r: &mut Renderer, texnum: GLuint) {
    let tmu = r.glState.currenttmu as usize;
    r.glState.gl.units[tmu].bound = texnum;
}

/// glTexParameter's GL_TEXTURE_MIN_FILTER and GL_TEXTURE_MAG_FILTER, for
/// the texture bound on the selected unit
fn tex_filter(r: &Renderer, min: c_int, mag: c_int) {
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
    q3vk::tex_filter(bound_texture(r), min, mip, mag);
}

/// glTexParameter's GL_TEXTURE_WRAP_S and _T (GL_CLAMP or GL_REPEAT), for
/// the texture bound on the selected unit
pub(crate) fn tex_wrap(r: &Renderer, mode: c_int) {
    q3vk::tex_wrap(bound_texture(r), if mode as GLenum == GL_CLAMP { q3vk::Wrap::Clamp } else { q3vk::Wrap::Repeat });
}

/// glTexImage2D of RGBA pixels (`rgba` holds at least width * height * 4
/// bytes) into the texture bound on the selected unit; `internalFormat`
/// says whether its alpha is used
pub(crate) fn tex_image(r: &Renderer, level: c_int, internalFormat: c_int, width: c_int, height: c_int, rgba: &[u8]) {
    if width <= 0 || height <= 0 || level < 0 {
        return;
    }
    let rgba = &rgba[..(width * height * 4) as usize];
    let has_alpha = !matches!(internalFormat as GLenum, 3 | GL_RGB | GL_RGB5 | GL_RGB8 | GL_RGB4_S3TC);
    q3vk::tex_image(bound_texture(r), level as u32, width as u32, height as u32, rgba, has_alpha);
}

/// An image name or other C string in a fixed buffer, cut to fit (the C
/// strcpy's it, past the end of the buffer if it is too long)
fn copy_name(dest: &mut [c_char; MAX_QPATH as usize], src: &CStr) {
    let bytes = src.to_bytes();
    let n = bytes.len().min(MAX_QPATH as usize - 1);
    for (d, &s) in dest.iter_mut().zip(&bytes[..n]) {
        *d = s as c_char;
    }
    dest[n] = 0;
}

/*
================
return a hash value for the filename
================
*/
fn generateHashValue(fname: &CStr) -> usize {
    let mut hash: c_int = 0;
    for (i, &b) in fname.to_bytes().iter().enumerate() {
        let mut letter = c_tolower(b as c_char);
        if letter == b'.' as c_char {
            break; // don't include extension
        }
        if letter == b'\\' as c_char {
            letter = b'/' as c_char; // damn path names
        }
        hash = hash.wrapping_add((letter as c_int).wrapping_mul((i as c_int).wrapping_add(119)));
    }
    hash &= FILE_HASH_SIZE - 1;
    hash as usize
}

/*
===============
GL_TextureMode
===============
*/
pub fn GL_TextureMode(r: &mut Renderer, string: &CStr) {
    let Some(i) = modes.iter().position(|m| Q_stricmp(m.name, string) == 0) else {
        ri_printf!(PRINT_ALL, "bad filter name\n");
        return;
    };

    r.images.gl_filter_min = modes[i].minimize;
    r.images.gl_filter_max = modes[i].maximize;

    // change all the existing mipmap texture objects
    for i in 0..r.tr.images.len() {
        if r.tr.images[i].mipmap != 0 {
            GL_Bind(r, Some(i));
            tex_filter(r, r.images.gl_filter_min, r.images.gl_filter_max);
        }
    }
}

/*
===============
R_SumOfUsedImages
===============
*/
pub fn R_SumOfUsedImages(r: &Renderer) -> c_int {
    let mut total: c_int = 0;
    for im in &r.tr.images {
        if im.frameUsed == r.tr.frameCount {
            total = total.wrapping_add(im.uploadWidth.wrapping_mul(im.uploadHeight));
        }
    }

    total
}

/*
===============
R_ImageList_f
===============
*/
pub(crate) fn R_ImageList_f(r: &mut Renderer) {
    let yesno: [&CStr; 2] = [c"no ", c"yes"];

    ri_printf!(PRINT_ALL, "\n      -w-- -h-- -mm- -TMU- -if-- wrap --name-------\n");
    let mut texels: c_int = 0;

    for (i, image) in r.tr.images.iter().enumerate() {
        texels = texels.wrapping_add(image.uploadWidth.wrapping_mul(image.uploadHeight));
        ri_printf!(
            PRINT_ALL,
            "%4i: %4i %4i  %s   %d   ",
            i as c_int,
            image.uploadWidth,
            image.uploadHeight,
            yesno[image.mipmap as usize].as_ptr(),
            image.TMU
        );
        let f = image.internalFormat;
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

        let w = image.wrapClampMode;
        if w == GL_REPEAT as c_int {
            ri_printf!(PRINT_ALL, "rept ");
        } else if w == GL_CLAMP as c_int {
            ri_printf!(PRINT_ALL, "clmp ");
        } else {
            ri_printf!(PRINT_ALL, "%4i ", w);
        }

        ri_printf!(PRINT_ALL, " %s\n", image.imgName.as_ptr());
    }
    ri_printf!(PRINT_ALL, " ---------\n");
    ri_printf!(PRINT_ALL, " %i total texels (not including mipmaps)\n", texels);
    ri_printf!(PRINT_ALL, " %i total images\n\n", r.tr.images.len() as c_int);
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
fn ResampleTexture(in_: &[u8], inwidth: c_int, inheight: c_int, outwidth: c_int, outheight: c_int) -> Vec<u8> {
    let mut p1 = [0 as c_uint; 2048];
    let mut p2 = [0 as c_uint; 2048];

    if outwidth > 2048 {
        ri_error!(ERR_DROP, "ResampleTexture: max width");
    }

    let mut out = vec![0u8; outwidth as usize * outheight as usize * 4];

    let fracstep: c_uint = (inwidth.wrapping_mul(0x10000) / outwidth) as c_uint;

    let mut frac: c_uint = fracstep >> 2;
    for i in 0..outwidth as usize {
        p1[i] = 4u32.wrapping_mul(frac >> 16);
        frac = frac.wrapping_add(fracstep);
    }
    frac = 3u32.wrapping_mul(fracstep >> 2);
    for i in 0..outwidth as usize {
        p2[i] = 4u32.wrapping_mul(frac >> 16);
        frac = frac.wrapping_add(fracstep);
    }

    for i in 0..outheight {
        // (in pixels)
        let inrow =
            inwidth.wrapping_mul(c_dtoi((i as f64 + 0.25) * inheight as f64 / outheight as f64)) as isize as usize * 4;
        let inrow2 =
            inwidth.wrapping_mul(c_dtoi((i as f64 + 0.75) * inheight as f64 / outheight as f64)) as isize as usize * 4;
        for j in 0..outwidth as usize {
            let pix1 = inrow + p1[j] as usize;
            let pix2 = inrow + p2[j] as usize;
            let pix3 = inrow2 + p1[j] as usize;
            let pix4 = inrow2 + p2[j] as usize;
            let o = (i as usize * outwidth as usize + j) * 4;
            for k in 0..4 {
                out[o + k] = ((in_[pix1 + k] as c_int
                    + in_[pix2 + k] as c_int
                    + in_[pix3 + k] as c_int
                    + in_[pix4 + k] as c_int)
                    >> 2) as u8;
            }
        }
    }
    out
}

/*
================
R_LightScaleTexture

Scale up the pixel values in a texture to increase the
lighting range. The gamma ramp is always the hardware's (q3vk's, at
swap), so only r_intensity is applied here, and nothing for only_gamma.
================
*/
pub fn R_LightScaleTexture(r: &Renderer, in_: &mut [u8], inwidth: c_int, inheight: c_int, only_gamma: qboolean) {
    if only_gamma != 0 {
        return;
    }
    let c = inwidth.wrapping_mul(inheight);
    for p in in_.chunks_exact_mut(4).take(c.max(0) as usize) {
        p[0] = r.images.s_intensitytable[p[0] as usize];
        p[1] = r.images.s_intensitytable[p[1] as usize];
        p[2] = r.images.s_intensitytable[p[2] as usize];
    }
}

/*
================
R_MipMap2

Operates in place, quartering the size of the texture
Proper linear filter
================
*/
fn R_MipMap2(in_: &mut [u8], inWidth: c_int, inHeight: c_int) {
    let outWidth = inWidth >> 1;
    let outHeight = inHeight >> 1;
    let mut temp = vec![0u8; (outWidth * outHeight) as usize * 4];

    let inWidthMask = inWidth - 1;
    let inHeightMask = inHeight - 1;

    // ((byte *)&in[ ((r)&inHeightMask)*inWidth + ((c)&inWidthMask) ])[k]
    let px = |r: c_int, c: c_int, k: usize| -> c_int {
        let idx = (r & inHeightMask).wrapping_mul(inWidth).wrapping_add(c & inWidthMask);
        in_[idx as usize * 4 + k] as c_int
    };

    for i in 0..outHeight {
        for j in 0..outWidth {
            let outpix = (i * outWidth + j) as usize * 4;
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
                temp[outpix + k] = (total / 36) as u8;
            }
        }
    }

    let n = temp.len();
    in_[..n].copy_from_slice(&temp);
}

/*
================
R_MipMap

Operates in place, quartering the size of the texture
================
*/
fn R_MipMap(in_: &mut [u8], mut width: c_int, mut height: c_int) {
    if r_simpleMipMaps.get().integer() == 0 {
        R_MipMap2(in_, width, height);
        return;
    }

    if width == 1 && height == 1 {
        return;
    }

    let row = (width * 4) as usize;
    let mut out = 0usize;
    let mut inp = 0usize;
    width >>= 1;
    height >>= 1;

    if width == 0 || height == 0 {
        width += height; // get largest
        for _ in 0..width {
            for k in 0..4 {
                in_[out + k] = ((in_[inp + k] as c_int + in_[inp + 4 + k] as c_int) >> 1) as u8;
            }
            out += 4;
            inp += 8;
        }
        return;
    }

    for _ in 0..height {
        for _ in 0..width {
            for k in 0..4usize {
                in_[out + k] = ((in_[inp + k] as c_int
                    + in_[inp + k + 4] as c_int
                    + in_[inp + row + k] as c_int
                    + in_[inp + row + k + 4] as c_int)
                    >> 2) as u8;
            }
            out += 4;
            inp += 8;
        }
        inp += row;
    }
}

/*
==================
R_BlendOverTexture

Apply a color blend over a set of pixels
==================
*/
fn R_BlendOverTexture(data: &mut [u8], pixelCount: c_int, blend: &[byte; 4]) {
    let inverseAlpha: c_int = 255 - blend[3] as c_int;
    let premult: [c_int; 3] = [
        blend[0] as c_int * blend[3] as c_int,
        blend[1] as c_int * blend[3] as c_int,
        blend[2] as c_int * blend[3] as c_int,
    ];

    for p in data.chunks_exact_mut(4).take(pixelCount.max(0) as usize) {
        p[0] = ((p[0] as c_int * inverseAlpha + premult[0]) >> 9) as u8;
        p[1] = ((p[1] as c_int * inverseAlpha + premult[1]) >> 9) as u8;
        p[2] = ((p[2] as c_int * inverseAlpha + premult[2]) >> 9) as u8;
    }
}

pub(crate) const mipBlendColors: [[byte; 4]; 16] = [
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

Returns the internal format and the uploaded width and height.
===============
*/
fn Upload32(
    r: &Renderer,
    data: &[u8],
    mut width: c_int,
    mut height: c_int,
    mipmap: qboolean,
    picmip: qboolean,
    lightMap: qboolean,
) -> (c_int, c_int, c_int) {
    let mut samples: c_int;
    let mut scaled_width: c_int;
    let mut scaled_height: c_int;
    let mut internalFormat: GLenum = GL_RGB;
    // the picture, once it is not the caller's (resampled, or mipmapped in
    // place); `cur` is the picture as it is now
    let mut work: Option<Vec<u8>> = None;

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
        work = Some(ResampleTexture(data, width, height, scaled_width, scaled_height));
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
    while scaled_width > r.glConfig.maxTextureSize || scaled_height > r.glConfig.maxTextureSize {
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

    let mut scaled: Vec<u8> = vec![0; scaled_width as usize * scaled_height as usize * 4];

    //
    // scan the texture for each channel's max values
    // and verify if the alpha channel is being used or not
    //
    let c = width.wrapping_mul(height);
    samples = 3;
    if lightMap == 0 {
        let cur: &[u8] = work.as_deref().unwrap_or(data);
        for i in 0..c as usize {
            if cur[i * 4 + 3] != 255 {
                samples = 4;
                break;
            }
        }
        // select proper internal format
        if samples == 3 {
            if r.glConfig.textureCompression == TC_S3TC {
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

    let uploadWidth: c_int;
    let uploadHeight: c_int;
    let format = internalFormat as c_int;
    'done: {
        // copy or resample data as appropriate for first MIP level
        if scaled_width == width && scaled_height == height {
            if mipmap == 0 {
                let cur: &[u8] = work.as_deref().unwrap_or(data);
                tex_image(r, 0, format, scaled_width, scaled_height, cur);
                uploadWidth = scaled_width;
                uploadHeight = scaled_height;

                break 'done;
            }
        } else {
            // use the normal mip-mapping function to go down from here
            let w = work.get_or_insert_with(|| data.to_vec());
            while width > scaled_width || height > scaled_height {
                R_MipMap(w, width, height);
                width >>= 1;
                height >>= 1;
                if width < 1 {
                    width = 1;
                }
                if height < 1 {
                    height = 1;
                }
            }
        }
        let cur: &[u8] = work.as_deref().unwrap_or(data);
        let n = width.wrapping_mul(height).wrapping_mul(4) as usize;
        scaled[..n].copy_from_slice(&cur[..n]);

        R_LightScaleTexture(r, &mut scaled, scaled_width, scaled_height, (mipmap == 0) as qboolean);

        uploadWidth = scaled_width;
        uploadHeight = scaled_height;

        tex_image(r, 0, format, scaled_width, scaled_height, &scaled);

        if mipmap != 0 {
            let mut miplevel: c_int = 0;
            while scaled_width > 1 || scaled_height > 1 {
                R_MipMap(&mut scaled, scaled_width, scaled_height);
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
                    R_BlendOverTexture(&mut scaled, scaled_width * scaled_height, &mipBlendColors[miplevel as usize]);
                }

                tex_image(r, miplevel, format, scaled_width, scaled_height, &scaled);
            }
        }
    }
    // done:

    if mipmap != 0 {
        tex_filter(r, r.images.gl_filter_min, r.images.gl_filter_max);
    } else {
        tex_filter(r, GL_LINEAR as c_int, GL_LINEAR as c_int);
    }
    (format, uploadWidth, uploadHeight)
}

/*
================
R_CreateImage

This is the only way any image_t are created
================
*/
pub fn R_CreateImage(
    r: &mut Renderer,
    name: &CStr,
    pic: &[u8],
    width: c_int,
    height: c_int,
    mipmap: qboolean,
    allowPicmip: qboolean,
    glWrapClampMode: c_int,
) -> ImageId {
    let mut isLightmap: qboolean = qfalse;

    if name.to_bytes().len() >= MAX_QPATH as usize {
        ri_error!(ERR_DROP, "R_CreateImage: \"%s\" is too long\n", name.as_ptr());
    }
    if name.to_bytes().starts_with(b"*lightmap") {
        isLightmap = qtrue;
    }

    if r.tr.images.len() as c_int == MAX_DRAWIMAGES {
        ri_error!(ERR_DROP, "R_CreateImage: MAX_DRAWIMAGES hit\n");
    }

    let id: ImageId = r.tr.images.len();
    let mut image = image_t::default();
    image.texnum = (1024 + id) as GLuint;

    image.mipmap = mipmap;
    image.allowPicmip = allowPicmip;

    copy_name(&mut image.imgName, name);

    image.width = width;
    image.height = height;
    image.wrapClampMode = glWrapClampMode;

    // lightmaps are always allocated on TMU 1
    if multitexture(r) && isLightmap != 0 {
        image.TMU = 1;
    } else {
        image.TMU = 0;
    }
    let tmu = image.TMU;
    r.tr.images.push(image);

    if multitexture(r) {
        GL_SelectTexture(r, tmu);
    }

    GL_Bind(r, Some(id));

    let (format, uploadWidth, uploadHeight) = Upload32(r, pic, width, height, mipmap, allowPicmip, isLightmap);
    let image = &mut r.tr.images[id];
    image.internalFormat = format;
    image.uploadWidth = uploadWidth;
    image.uploadHeight = uploadHeight;

    tex_wrap(r, glWrapClampMode);

    bind_texture(r, 0);

    if tmu == 1 {
        GL_SelectTexture(r, 0);
    }

    let hash = generateHashValue(name);
    r.tr.images[id].next = r.images.hashTable[hash];
    r.images.hashTable[hash] = Some(id);

    id
}

/*
=========================================================

TGA, BMP AND PCX LOADING (imagefile.rs)

=========================================================
*/

/// The file `name` as the loaders read it, or None if it is not there.
fn read_image_file(name: &CStr) -> Option<Vec<u8>> {
    ri!(FS_ReadFile(name))
}

/// `ri.Printf(level, "%s", msg)`
fn print_owned(level: c_int, msg: String) {
    let msg = CString::new(msg).unwrap_or_default();
    ri_printf!(level, "%s", msg.as_ptr());
}

/// ri.Error(ERR_DROP) with a loader's message
fn image_error(msg: String) -> ! {
    let msg = CString::new(msg).unwrap_or_default();
    ri_error!(ERR_DROP, "%s", msg.as_ptr());
}

fn LoadTGA(name: &CStr) -> Option<Picture> {
    let data = read_image_file(name)?;
    let result = imagefile::load_tga(&data, &name.to_string_lossy());
    drop(data);
    match result {
        Ok((p, top_down)) => {
            if top_down {
                ri_printf!(PRINT_WARNING, "WARNING: '%s' TGA file header declares top-down image, ignoring\n", name.as_ptr());
            }
            Some(p)
        }
        Err(e) => image_error(e),
    }
}

fn LoadBMP(name: &CStr) -> Option<Picture> {
    let data = read_image_file(name)?;
    match imagefile::load_bmp(&data, &name.to_string_lossy()) {
        Ok(p) => Some(p),
        Err(e) => image_error(e),
    }
}

fn LoadPCX(name: &CStr) -> Option<Picture> {
    let data = read_image_file(name)?;
    match imagefile::load_pcx(&data, &name.to_string_lossy()) {
        Ok(p) => Some(p),
        Err(PcxError::Bad(msg)) => {
            print_owned(PRINT_ALL, msg);
            None
        }
        Err(PcxError::Malformed(msg)) => {
            print_owned(PRINT_DEVELOPER, msg);
            None
        }
    }
}

/// LoadJPG: the file decoded by q3jpeg (jpeg-6's decoding, pixel for
/// pixel, in safe Rust) into an RGBA picture. jpeg-6's first warning is
/// printed as its emit_message does (ri.Printf(PRINT_ALL)), its errors end
/// in ri.Error(ERR_FATAL) as its error_exit does.
fn LoadJPG(filename: &CStr) -> Option<Picture> {
    let data = ri!(FS_ReadFile(filename))?;
    let image = match q3jpeg::decode(&data) {
        Ok(image) => image,
        Err(e) => {
            let msg = CString::new(e.0).unwrap_or_default();
            ri_error!(ERR_FATAL, "%s\n", msg.as_ptr());
        }
    };
    if let Some(w) = &image.warning {
        let msg = CString::new(w.as_str()).unwrap_or_default();
        ri_printf!(PRINT_ALL, "%s\n", msg.as_ptr());
    }
    Some(Picture { width: image.width as c_int, height: image.height as c_int, rgba: image.rgba })
}

/// SaveJPG: the picture (glReadPixels's RGBA, rows bottom to top) written
/// to `filename` as a JPEG of the given quality by q3jpeg's encoder.
pub fn SaveJPG(filename: &CStr, quality: c_int, image_width: c_int, image_height: c_int, image_buffer: &[u8]) {
    let (w, h) = (image_width as usize, image_height as usize);
    let stride = w * 4;
    let pixels = &image_buffer[..stride * h];
    let rgba: Vec<u8> = pixels.chunks_exact(stride).rev().flatten().copied().collect();
    let jpeg = q3jpeg::encode(&rgba, w as u32, h as u32, quality);
    ri!(FS_WriteFile(filename, &jpeg));
}

//===================================================================

/// `name` as a bounded name: cut at MAX_QPATH - 1 (the C overflows its
/// buffer for longer names)
fn qpath_bytes(name: &CStr) -> Vec<u8> {
    let b = name.to_bytes();
    b[..b.len().min(MAX_QPATH as usize - 1)].to_vec()
}

/*
=================
R_LoadImage

Loads any of the supported image types into a cannonical
32 bit format.
=================
*/
pub fn R_LoadImage(name: &CStr) -> Option<Picture> {
    let bytes = name.to_bytes();
    let len = bytes.len();
    if len < 5 {
        return None;
    }

    let ext = &bytes[len - 4..];
    if ext.eq_ignore_ascii_case(b".tga") {
        let pic = LoadTGA(name); // try tga first
        if pic.is_none() {
            let mut altname = qpath_bytes(name); // try jpg in place of tga
            let len = altname.len();
            altname[len - 3] = b'j';
            altname[len - 2] = b'p';
            altname[len - 1] = b'g';
            return LoadJPG(&CString::new(altname).unwrap_or_default());
        }
        pic
    } else if ext.eq_ignore_ascii_case(b".pcx") {
        LoadPCX(name)
    } else if ext.eq_ignore_ascii_case(b".bmp") {
        LoadBMP(name)
    } else if ext.eq_ignore_ascii_case(b".jpg") {
        LoadJPG(name)
    } else {
        None
    }
}

/*
===============
R_FindImageFile

Finds or loads the given image.
Returns None if it fails, not a default image.
==============
*/
pub fn R_FindImageFile(
    r: &mut Renderer,
    name: &CStr,
    mipmap: qboolean,
    allowPicmip: qboolean,
    glWrapClampMode: c_int,
) -> Option<ImageId> {
    let hash = generateHashValue(name);

    //
    // see if the image is already loaded
    //
    let mut image = r.images.hashTable[hash];
    while let Some(id) = image {
        let im = &r.tr.images[id];
        if c_str(&im.imgName).as_c_str() == name {
            // the white image can be used with any set of parms, but other mismatches are errors
            if name.to_bytes() != b"*white" {
                if im.mipmap != mipmap {
                    ri_printf!(PRINT_DEVELOPER, "WARNING: reused image %s with mixed mipmap parm\n", name.as_ptr());
                }
                if im.allowPicmip != allowPicmip {
                    ri_printf!(PRINT_DEVELOPER, "WARNING: reused image %s with mixed allowPicmip parm\n", name.as_ptr());
                }
                if im.wrapClampMode != glWrapClampMode {
                    ri_printf!(PRINT_ALL, "WARNING: reused image %s with mixed glWrapClampMode parm\n", name.as_ptr());
                }
            }
            return Some(id);
        }
        image = im.next;
    }

    //
    // load the pic from disk
    //
    let pic = match R_LoadImage(name) {
        Some(pic) => pic,
        None => {
            // if we dont get a successful load
            let mut altname = qpath_bytes(name); // copy the name
            let len = altname.len();
            // and try upper case extension for unix systems (the C writes
            // before altname for names under 3 characters)
            for k in [3, 2, 1] {
                if len >= k {
                    altname[len - k] = altname[len - k].to_ascii_uppercase();
                }
            }
            let altname = CString::new(altname).unwrap_or_default();
            ri_printf!(PRINT_ALL, "trying %s...\n", altname.as_ptr());
            // if that fails, bail
            R_LoadImage(&altname)?
        }
    };

    Some(R_CreateImage(r, name, &pic.rgba, pic.width, pic.height, mipmap, allowPicmip, glWrapClampMode))
}

/*
================
R_CreateDlightImage
================
*/
const DLIGHT_SIZE: usize = 16;
fn R_CreateDlightImage(r: &mut Renderer) {
    let mut data = [0 as byte; DLIGHT_SIZE * DLIGHT_SIZE * 4];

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
            let o = (y * DLIGHT_SIZE + x) * 4;
            data[o] = b as u8;
            data[o + 1] = b as u8;
            data[o + 2] = b as u8;
            data[o + 3] = 255;
        }
    }
    r.tr.dlightImage =
        Some(R_CreateImage(r, c"*dlight", &data, DLIGHT_SIZE as c_int, DLIGHT_SIZE as c_int, qfalse, qfalse, GL_CLAMP as c_int));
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
pub(crate) fn R_FogFactor(r: &Renderer, mut s: f32, t: f32) -> f32 {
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
fn R_CreateFogImage(r: &mut Renderer) {
    let mut data: Vec<byte> = vec![0; (FOG_S * FOG_T * 4) as usize];

    // S is distance, T is depth
    for x in 0..FOG_S {
        for y in 0..FOG_T {
            let d = R_FogFactor(r, (x as f32 + 0.5f32) / FOG_S as f32, (y as f32 + 0.5f32) / FOG_T as f32);

            let o = ((y * FOG_S + x) * 4) as usize;
            data[o] = 255;
            data[o + 1] = 255;
            data[o + 2] = 255;
            data[o + 3] = c_ftoi(255 as f32 * d) as u8;
        }
    }
    // standard openGL clamping doesn't really do what we want -- it includes
    // the border color at the edges.  OpenGL 1.2 has clamp-to-edge, which does
    // what we want.
    r.tr.fogImage = R_CreateImage(r, c"*fog", &data, FOG_S, FOG_T, qfalse, qfalse, GL_CLAMP as c_int);

    // white (into texture 0: R_CreateImage left that bound)
    q3vk::tex_border_white(bound_texture(r), true);
}

/*
==================
R_CreateDefaultImage
==================
*/
const DEFAULT_SIZE: usize = 16;
fn R_CreateDefaultImage(r: &mut Renderer) {
    // the default image will be a box, to allow you to see the mapping coordinates
    let mut data = [32 as byte; DEFAULT_SIZE * DEFAULT_SIZE * 4];
    let mut set = |x: usize, y: usize| data[(y * DEFAULT_SIZE + x) * 4..][..4].fill(255);
    for x in 0..DEFAULT_SIZE {
        set(x, 0);
        set(0, x);
        set(x, DEFAULT_SIZE - 1);
        set(DEFAULT_SIZE - 1, x);
    }
    r.tr.defaultImage = R_CreateImage(
        r,
        c"*default",
        &data,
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
pub(crate) fn R_CreateBuiltinImages(r: &mut Renderer) {
    R_CreateDefaultImage(r);

    // we use a solid white image instead of disabling texturing
    let mut data = [255 as byte; DEFAULT_SIZE * DEFAULT_SIZE * 4];
    r.tr.whiteImage = R_CreateImage(r, c"*white", &data, 8, 8, qfalse, qfalse, GL_REPEAT as c_int);

    // with overbright bits active, we need an image which is some fraction of full color,
    // for default lightmaps, etc
    for p in data.chunks_exact_mut(4) {
        p[0] = r.tr.identityLightByte as u8;
        p[1] = r.tr.identityLightByte as u8;
        p[2] = r.tr.identityLightByte as u8;
        p[3] = 255;
    }

    r.tr.identityLightImage = R_CreateImage(r, c"*identityLight", &data, 8, 8, qfalse, qfalse, GL_REPEAT as c_int);

    for x in 0..32 {
        // scratchimage is usually used for cinematic drawing
        r.tr.scratchImage[x] = R_CreateImage(
            r,
            c"*scratch",
            &data,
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
pub fn R_SetColorMappings(r: &mut Renderer) {
    // setup the overbright lighting (the gamma ramp is always the
    // hardware's: q3vk applies it at swap)
    r.tr.overbrightBits = r_overBrightBits.get().integer();

    // never overbright in windowed mode
    if r.glConfig.isFullscreen == 0 {
        r.tr.overbrightBits = 0;
    }

    // allow 2 overbright bits (the frame is always 24 bit)
    if r.tr.overbrightBits > 2 {
        r.tr.overbrightBits = 2;
    }
    if r.tr.overbrightBits < 0 {
        r.tr.overbrightBits = 0;
    }

    r.tr.identityLight = 1.0f32 / (1i32 << r.tr.overbrightBits) as f32;
    r.tr.identityLightByte = c_ftoi(255 as f32 * r.tr.identityLight);

    if r_intensity.get().value() <= 1.0 {
        ri!(Cvar_Set(c"r_intensity", Some(c"1")));
    }

    if r_gamma.get().value() < 0.5f32 {
        ri!(Cvar_Set(c"r_gamma", Some(c"0.5")));
    } else if r_gamma.get().value() > 3.0f32 {
        ri!(Cvar_Set(c"r_gamma", Some(c"3.0")));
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

    GLimp_SetGamma(&r.images.s_gammatable, &r.images.s_gammatable, &r.images.s_gammatable);
}

/*
===============
R_InitImages
===============
*/
pub(crate) fn R_InitImages(r: &mut Renderer) {
    r.tr.images.clear();
    r.images.hashTable = [None; FILE_HASH_SIZE as usize];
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
pub(crate) fn R_DeleteTextures(r: &mut Renderer) {
    for image in &r.tr.images {
        let texnum = image.texnum;
        q3vk::delete_texture(texnum);
        for b in r.glState.gl.units.iter_mut().map(|u| &mut u.bound) {
            if *b == texnum {
                *b = 0;
            }
        }
    }
    r.tr.images.clear();
    // (the C leaves the hash table dangling until R_InitImages)
    r.images.hashTable = [None; FILE_HASH_SIZE as usize];

    r.glState.currenttextures = [0; 2];
    // (the C checks qglBindTexture, which is always there when this runs)
    if multitexture(r) {
        GL_SelectTexture(r, 1);
        bind_texture(r, 0);
        GL_SelectTexture(r, 0);
        bind_texture(r, 0);
    } else {
        bind_texture(r, 0);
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

`data` is the file (a 0 past its end), `pos` the parse cursor.
==================
*/
fn CommaParse(data: &[u8], pos: &mut usize) -> Vec<u8> {
    // (the C reads `char`s, signed: bytes over 127 are below ' ')
    let at = |i: usize| data.get(i).copied().unwrap_or(0) as i8 as c_int;
    let mut token: Vec<u8> = Vec::new();
    let mut c: c_int;

    let mut p = *pos;

    loop {
        // skip whitespace
        loop {
            c = at(p);
            if c > b' ' as c_int {
                break;
            }
            if c == 0 {
                break;
            }
            p += 1;
        }

        c = at(p);

        // skip double slash comments
        if c == b'/' as c_int && at(p + 1) == b'/' as c_int {
            while at(p) != 0 && at(p) != b'\n' as c_int {
                p += 1;
            }
        }
        // skip /* */ comments
        else if c == b'/' as c_int && at(p + 1) == b'*' as c_int {
            while at(p) != 0 && (at(p) != b'*' as c_int || at(p + 1) != b'/' as c_int) {
                p += 1;
            }
            if at(p) != 0 {
                p += 2;
            }
        } else {
            break;
        }
    }

    if c == 0 {
        return token;
    }

    // handle quoted strings
    if c == b'"' as c_int {
        p += 1;
        loop {
            c = at(p);
            p += 1;
            if c == b'"' as c_int || c == 0 {
                // the C writes com_token[MAX_TOKEN_CHARS] for a full token
                token.truncate(MAX_TOKEN_CHARS as usize - 1);
                *pos = p;
                return token;
            }
            if (token.len() as c_int) < MAX_TOKEN_CHARS {
                token.push(c as u8);
            }
        }
    }

    // parse a regular word
    loop {
        if (token.len() as c_int) < MAX_TOKEN_CHARS {
            token.push(c as u8);
        }
        p += 1;
        c = at(p);
        if !(c > 32 && c != b',' as c_int) {
            break;
        }
    }

    if token.len() as c_int == MAX_TOKEN_CHARS {
        //		Com_Printf ("Token exceeded %i chars, discarded.\n", MAX_TOKEN_CHARS);
        token.clear();
    }

    *pos = p;
    token
}

/*
===============
RE_RegisterSkin

===============
*/
pub(crate) fn RE_RegisterSkin(r: &mut Renderer, name: &CStr) -> qhandle_t {
    if name.to_bytes().is_empty() {
        ri_printf!(PRINT_ALL, "Empty name passed to RE_RegisterSkin\n");
        return 0;
    }

    if name.to_bytes().len() >= MAX_QPATH as usize {
        ri_printf!(PRINT_ALL, "Skin name exceeds MAX_QPATH\n");
        return 0;
    }

    // see if the skin is already loaded
    for hSkin in 1..r.tr.skins.len() {
        let skin = &r.tr.skins[hSkin];
        if Q_stricmp(&c_str(&skin.name), name) == 0 {
            if skin.surfaces.is_empty() {
                return 0; // default skin
            }
            return hSkin as qhandle_t;
        }
    }

    // allocate a new skin
    if r.tr.skins.len() as c_int == MAX_SKINS {
        ri_printf!(PRINT_WARNING, "WARNING: RE_RegisterSkin( '%s' ) MAX_SKINS hit\n", name.as_ptr());
        return 0;
    }
    let hSkin = r.tr.skins.len();
    let mut skin = skin_t::default();
    Q_strncpyz(&mut skin.name, name);
    r.tr.skins.push(skin);

    // make sure the render thread is stopped
    R_SyncRenderThread(r);

    // If not a .skin file, load as a single shader (a name under 5
    // characters is compared from before its start in the C)
    let n = name.to_bytes().len();
    if n < 5 || &name.to_bytes()[n - 5..] != b".skin" {
        let shader = R_FindShader(r, name, LIGHTMAP_NONE, qtrue);
        r.tr.skins[hSkin].surfaces.push(skinSurface_t { name: [0; 64], shader });
        return hSkin as qhandle_t;
    }

    // load and parse the skin file
    let Some(text) = ri!(FS_ReadFile(name)) else {
        return 0;
    };

    let mut text_p = 0usize;
    while text_p < text.len() && text[text_p] != 0 {
        // get surface name
        let token = CommaParse(&text, &mut text_p);
        let mut surfName = [0 as c_char; MAX_QPATH as usize];
        Q_strncpyz(&mut surfName, &CString::new(token.clone()).unwrap_or_default());

        if token.is_empty() {
            break;
        }
        // lowercase the surface name so skin compares are faster
        Q_strlwr(&mut surfName);

        if text.get(text_p) == Some(&b',') {
            text_p += 1;
        }

        if token.windows(4).any(|w| w == b"tag_") {
            continue;
        }

        // parse the shader name
        let token = CString::new(CommaParse(&text, &mut text_p)).unwrap_or_default();

        if r.tr.skins[hSkin].surfaces.len() as c_int >= MD3_MAX_SURFACES {
            // the C writes past skin->surfaces[]
            R_FindShader(r, &token, LIGHTMAP_NONE, qtrue);
            continue;
        }
        let shader = R_FindShader(r, &token, LIGHTMAP_NONE, qtrue);
        r.tr.skins[hSkin].surfaces.push(skinSurface_t { name: surfName, shader });
    }

    // never let a skin have 0 shaders
    if r.tr.skins[hSkin].surfaces.is_empty() {
        return 0; // use default skin
    }

    hSkin as qhandle_t
}

/*
===============
R_InitSkins
===============
*/
pub(crate) fn R_InitSkins(r: &mut Renderer) {
    r.tr.skins.clear();

    // make the default skin have all default shaders
    let mut skin = skin_t::default();
    Q_strncpyz(&mut skin.name, c"<default skin>");
    skin.surfaces.push(skinSurface_t { name: [0; 64], shader: r.tr.defaultShader });
    r.tr.skins.push(skin);
}

/*
===============
R_GetSkinByHandle
===============
*/
pub fn R_GetSkinByHandle(r: &Renderer, hSkin: qhandle_t) -> SkinId {
    if hSkin < 1 || hSkin as usize >= r.tr.skins.len() {
        return 0;
    }
    hSkin as SkinId
}

/*
===============
R_SkinList_f
===============
*/
pub(crate) fn R_SkinList_f(r: &mut Renderer) {
    ri_printf!(PRINT_ALL, "------------------\n");

    for (i, skin) in r.tr.skins.iter().enumerate() {
        ri_printf!(PRINT_ALL, "%3i:%s\n", i as c_int, skin.name.as_ptr());
        for s in &skin.surfaces {
            ri_printf!(PRINT_ALL, "       %s = %s\n", s.name.as_ptr(), r.tr.shaders[s.shader].name.as_ptr());
        }
    }
    ri_printf!(PRINT_ALL, "------------------\n");
}
