//! tr_image.c: image loading (TGA, JPG, BMP, PCX), resampling, mipmaps and
//! the upload to GL, the built-in images, the gamma and intensity tables,
//! skins, and the JPEG writer used for screenshots (with tr_image.c's own
//! copies of jcapistd.c's jpeg_start_compress and jpeg_write_scanlines and
//! its memory destination manager). Every other jpeg_* is a call into the
//! JPEG library through its C name.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
//!
//! Found in the C (undefined behaviour; the port stops at the bound):
//! - The image loaders (LoadBMP, LoadPCX, LoadTGA) read the file buffer
//!   without checking its length: a truncated file is read past its end.
//!   The port reads 0 past the end of the file (the engine's FS_ReadFile
//!   puts one 0 there, so valid reads are unchanged).
//! - LoadBMP's 16-bit case reads the pixel from the output buffer (not the
//!   file), never advances the file pointer, and writes 6 bytes per pixel
//!   into rows of 4: it writes past the end of the image. The port keeps
//!   the reads and writes inside the image (the rest are dropped, reads
//!   outside give 0).
//! - LoadBMP checks the signature with `id[0] != 'B' && id[1] != 'M'`:
//!   a file with one of the two letters right passes (defined; kept).
//! - LoadPCX: a run can write past the end of the last row, and the
//!   palette copy reads before the buffer for files under 768 bytes. The
//!   port drops writes past the image and reads 0 outside the file.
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
//! - SaveJPG's destination manager: empty_output_buffer returns TRUE
//!   without resetting the buffer, so a JPEG bigger than the
//!   width*height*4-byte buffer (a tiny image: the headers alone are
//!   about 600 bytes) is written on past it, and term_destination's
//!   count (size - free_in_buffer, wrapped) makes FS_WriteFile read it
//!   back from there. The port sends the bytes past the buffer to a sink
//!   and writes the buffer's size. (Screenshots, the only callers, are
//!   far bigger than their JPEGs.)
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
//!   (bytes 32..39 of the shader's or the image's name on the engine's
//!   hunk). The port does the same write (the task: port the C's bugs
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

extern "C" {
    // jpegint.h (not in the bindgen'd prototypes)
    fn jinit_compress_master(cinfo: j_compress_ptr);
}

static mut s_intensitytable: [byte; 256] = [0; 256];
static mut s_gammatable: [u8; 256] = [0; 256];

#[no_mangle]
pub static mut gl_filter_min: c_int = GL_LINEAR_MIPMAP_NEAREST as c_int;
#[no_mangle]
pub static mut gl_filter_max: c_int = GL_LINEAR as c_int;

const FILE_HASH_SIZE: c_int = 1024;
static mut hashTable: [*mut image_t; FILE_HASH_SIZE as usize] = [null_mut(); FILE_HASH_SIZE as usize];

// qgl.h
const GL_RGB4_S3TC: u32 = 0x83A1;

/// A file buffer read as the C walks it with `*buf_p++`: past its end
/// (which the C reads for a truncated file) every byte is 0.
struct FileBuf {
    base: *const u8,
    len: usize,
    pos: usize,
}

impl FileBuf {
    unsafe fn new(base: *const u8, len: c_int) -> FileBuf {
        FileBuf { base, len: if len < 0 { 0 } else { len as usize }, pos: 0 }
    }
    /// the byte `k` bytes after the read position
    unsafe fn at(&self, k: usize) -> u8 {
        let i = self.pos.wrapping_add(k);
        if i < self.len {
            *self.base.add(i)
        } else {
            0
        }
    }
    /// `*buf_p++`
    unsafe fn next(&mut self) -> u8 {
        let v = self.at(0);
        self.pos = self.pos.wrapping_add(1);
        v
    }
    /// `buf_p += n`
    fn skip(&mut self, n: usize) {
        self.pos = self.pos.wrapping_add(n);
    }
}

/*
** R_GammaCorrect
*/
#[no_mangle]
pub unsafe extern "C" fn R_GammaCorrect(buffer: *mut byte, bufSize: c_int) {
    let mut i: c_int = 0;
    while i < bufSize {
        *buffer.add(i as usize) = s_gammatable[*buffer.add(i as usize) as usize];
        i += 1;
    }
}

#[no_mangle]
pub static mut modes: [textureMode_t; 6] = [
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
#[no_mangle]
pub unsafe extern "C" fn GL_TextureMode(string: *const c_char) {
    let mut i: usize = 0;
    while i < 6 {
        if Q_stricmp(modes[i].name, string) == 0 {
            break;
        }
        i += 1;
    }

    // hack to prevent trilinear from being set on voodoo,
    // because their driver freaks...
    if i == 5 && glConfig.hardwareType == GLHW_3DFX_2D3D {
        ri_printf!(PRINT_ALL, "Refusing to set trilinear on a voodoo.\n");
        i = 3;
    }

    if i == 6 {
        ri_printf!(PRINT_ALL, "bad filter name\n");
        return;
    }

    gl_filter_min = modes[i].minimize;
    gl_filter_max = modes[i].maximize;

    // change all the existing mipmap texture objects
    let mut i: c_int = 0;
    while i < tr.numImages {
        let glt = tr.images[i as usize];
        if (*glt).mipmap != 0 {
            GL_Bind(glt);
            qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, gl_filter_min as f32));
            qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, gl_filter_max as f32));
        }
        i += 1;
    }
}

/*
===============
R_SumOfUsedImages
===============
*/
#[no_mangle]
pub unsafe extern "C" fn R_SumOfUsedImages() -> c_int {
    let mut total: c_int = 0;
    let mut i: c_int = 0;
    while i < tr.numImages {
        let im = tr.images[i as usize];
        if (*im).frameUsed == tr.frameCount {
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
#[no_mangle]
pub unsafe extern "C" fn R_ImageList_f() {
    let yesno: [*const c_char; 2] = [cs!("no "), cs!("yes")];

    ri_printf!(PRINT_ALL, "\n      -w-- -h-- -mm- -TMU- -if-- wrap --name-------\n");
    let mut texels: c_int = 0;

    let mut i: c_int = 0;
    while i < tr.numImages {
        let image = tr.images[i as usize];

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
    ri_printf!(PRINT_ALL, " %i total images\n\n", tr.numImages);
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
        let inrow = in_.offset(
            inwidth.wrapping_mul(c_dtoi((i as f64 + 0.25) * inheight as f64 / outheight as f64)) as isize,
        );
        let inrow2 = in_.offset(
            inwidth.wrapping_mul(c_dtoi((i as f64 + 0.75) * inheight as f64 / outheight as f64)) as isize,
        );
        let mut j: c_int = 0;
        while j < outwidth {
            let pix1 = (inrow as *mut u8).add(p1[j as usize] as usize);
            let pix2 = (inrow as *mut u8).add(p2[j as usize] as usize);
            let pix3 = (inrow2 as *mut u8).add(p1[j as usize] as usize);
            let pix4 = (inrow2 as *mut u8).add(p2[j as usize] as usize);
            let o = out.add(j as usize) as *mut u8;
            for k in 0..4 {
                *o.add(k) = ((*pix1.add(k) as c_int
                    + *pix2.add(k) as c_int
                    + *pix3.add(k) as c_int
                    + *pix4.add(k) as c_int)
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
lighting range
================
*/
#[no_mangle]
pub unsafe extern "C" fn R_LightScaleTexture(in_: *mut c_uint, inwidth: c_int, inheight: c_int, only_gamma: qboolean) {
    if only_gamma != 0 {
        if glConfig.deviceSupportsGamma == 0 {
            let mut p = in_ as *mut byte;

            let c = inwidth.wrapping_mul(inheight);
            let mut i: c_int = 0;
            while i < c {
                *p = s_gammatable[*p as usize];
                *p.add(1) = s_gammatable[*p.add(1) as usize];
                *p.add(2) = s_gammatable[*p.add(2) as usize];
                i += 1;
                p = p.add(4);
            }
        }
    } else {
        let mut p = in_ as *mut byte;

        let c = inwidth.wrapping_mul(inheight);

        if glConfig.deviceSupportsGamma != 0 {
            let mut i: c_int = 0;
            while i < c {
                *p = s_intensitytable[*p as usize];
                *p.add(1) = s_intensitytable[*p.add(1) as usize];
                *p.add(2) = s_intensitytable[*p.add(2) as usize];
                i += 1;
                p = p.add(4);
            }
        } else {
            let mut i: c_int = 0;
            while i < c {
                *p = s_gammatable[s_intensitytable[*p as usize] as usize];
                *p.add(1) = s_gammatable[s_intensitytable[*p.add(1) as usize] as usize];
                *p.add(2) = s_gammatable[s_intensitytable[*p.add(2) as usize] as usize];
                i += 1;
                p = p.add(4);
            }
        }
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
    let temp = ri!(Hunk_AllocateTempMemory(outWidth.wrapping_mul(outHeight).wrapping_mul(4))) as *mut c_uint;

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

    Com_Memcpy(
        in_ as *mut c_void,
        temp as *const c_void,
        outWidth.wrapping_mul(outHeight).wrapping_mul(4) as usize,
    );
    ri!(Hunk_FreeTempMemory(temp as *mut c_void));
}

/*
================
R_MipMap

Operates in place, quartering the size of the texture
================
*/
unsafe fn R_MipMap(mut in_: *mut byte, mut width: c_int, mut height: c_int) {
    if (*r_simpleMipMaps).integer == 0 {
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

    let r = row as usize;
    let mut i: c_int = 0;
    while i < height {
        let mut j: c_int = 0;
        while j < width {
            for k in 0..4usize {
                *out.add(k) = ((*in_.add(k) as c_int
                    + *in_.add(k + 4) as c_int
                    + *in_.add(r + k) as c_int
                    + *in_.add(r + k + 4) as c_int)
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

#[no_mangle]
pub static mut mipBlendColors: [[byte; 4]; 16] = [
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
    let mut resampledBuffer: *mut c_uint = null_mut();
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
    if (*r_roundImagesDown).integer != 0 && scaled_width > width {
        scaled_width >>= 1;
    }
    if (*r_roundImagesDown).integer != 0 && scaled_height > height {
        scaled_height >>= 1;
    }

    if scaled_width != width || scaled_height != height {
        resampledBuffer =
            ri!(Hunk_AllocateTempMemory(scaled_width.wrapping_mul(scaled_height).wrapping_mul(4))) as *mut c_uint;
        ResampleTexture(data, width, height, resampledBuffer, scaled_width, scaled_height);
        data = resampledBuffer;
        width = scaled_width;
        height = scaled_height;
    }

    //
    // perform optional picmip operation
    //
    if picmip != 0 {
        scaled_width >>= (*r_picmip).integer;
        scaled_height >>= (*r_picmip).integer;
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

    scaledBuffer = ri!(Hunk_AllocateTempMemory(
        (size_of::<c_uint>().wrapping_mul(scaled_width as usize).wrapping_mul(scaled_height as usize)) as c_int
    )) as *mut c_uint;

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
            } else if (*r_texturebits).integer == 16 {
                internalFormat = GL_RGB5;
            } else if (*r_texturebits).integer == 32 {
                internalFormat = GL_RGB8;
            } else {
                internalFormat = 3;
            }
        } else if samples == 4 {
            if (*r_texturebits).integer == 16 {
                internalFormat = GL_RGBA4;
            } else if (*r_texturebits).integer == 32 {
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
                qgl!(qglTexImage2D(
                    GL_TEXTURE_2D,
                    0,
                    internalFormat as GLint,
                    scaled_width,
                    scaled_height,
                    0,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    data as *const c_void
                ));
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

        R_LightScaleTexture(scaledBuffer, scaled_width, scaled_height, (mipmap == 0) as qboolean);

        *pUploadWidth = scaled_width;
        *pUploadHeight = scaled_height;
        *format = internalFormat as c_int;

        qgl!(qglTexImage2D(
            GL_TEXTURE_2D,
            0,
            internalFormat as GLint,
            scaled_width,
            scaled_height,
            0,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            scaledBuffer as *const c_void
        ));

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
                if (*r_colorMipLevels).integer != 0 && (miplevel as usize) < mipBlendColors.len() {
                    R_BlendOverTexture(
                        scaledBuffer as *mut byte,
                        scaled_width * scaled_height,
                        mipBlendColors[miplevel as usize].as_ptr(),
                    );
                }

                qgl!(qglTexImage2D(
                    GL_TEXTURE_2D,
                    miplevel,
                    internalFormat as GLint,
                    scaled_width,
                    scaled_height,
                    0,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    scaledBuffer as *const c_void
                ));
            }
        }
    }
    // done:

    if mipmap != 0 {
        qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, gl_filter_min as f32));
        qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, gl_filter_max as f32));
    } else {
        qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR as f32));
        qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as f32));
    }

    GL_CheckErrors();

    if !scaledBuffer.is_null() {
        ri!(Hunk_FreeTempMemory(scaledBuffer as *mut c_void));
    }
    if !resampledBuffer.is_null() {
        ri!(Hunk_FreeTempMemory(resampledBuffer as *mut c_void));
    }
}

/*
================
R_CreateImage

This is the only way any image_t are created
================
*/
#[no_mangle]
pub unsafe extern "C" fn R_CreateImage(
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

    if tr.numImages == MAX_DRAWIMAGES {
        ri_error!(ERR_DROP, "R_CreateImage: MAX_DRAWIMAGES hit\n");
    }

    let image = ri!(Hunk_Alloc(size_of::<image_t>() as c_int, h_low)) as *mut image_t;
    tr.images[tr.numImages as usize] = image;
    (*image).texnum = (1024 + tr.numImages) as GLuint;
    tr.numImages += 1;

    (*image).mipmap = mipmap;
    (*image).allowPicmip = allowPicmip;

    strcpy((*image).imgName.as_mut_ptr(), name);

    (*image).width = width;
    (*image).height = height;
    (*image).wrapClampMode = glWrapClampMode;

    // lightmaps are always allocated on TMU 1
    if qglActiveTextureARB.is_some() && isLightmap != 0 {
        (*image).TMU = 1;
    } else {
        (*image).TMU = 0;
    }

    if qglActiveTextureARB.is_some() {
        GL_SelectTexture((*image).TMU);
    }

    GL_Bind(image);

    Upload32(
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

    qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, glWrapClampMode as f32));
    qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, glWrapClampMode as f32));

    qgl!(qglBindTexture(GL_TEXTURE_2D, 0));

    if (*image).TMU == 1 {
        GL_SelectTexture(0);
    }

    let hash = generateHashValue(name);
    (*image).next = hashTable[hash as usize];
    hashTable[hash as usize] = image;

    image
}

/*
=========================================================

BMP LOADING

=========================================================
*/

// Little-endian fields at any alignment in an image file header.
unsafe fn ReadLittleShort(b: &mut FileBuf) -> c_short {
    let v = (b.at(0) as c_int | ((b.at(1) as c_int) << 8)) as c_short;
    b.skip(2);
    v
}

unsafe fn ReadLittleLong(b: &mut FileBuf) -> c_int {
    let v = (b.at(0) as c_uint | ((b.at(1) as c_uint) << 8) | ((b.at(2) as c_uint) << 16) | ((b.at(3) as c_uint) << 24))
        as c_int;
    b.skip(4);
    v
}

/// `*pixbuf++ = v` inside [start, end); writes outside are dropped
#[inline]
unsafe fn put(pixbuf: &mut *mut byte, start: *mut byte, end: *mut byte, v: u8) {
    if *pixbuf >= start && *pixbuf < end {
        **pixbuf = v;
    }
    *pixbuf = pixbuf.wrapping_add(1);
}

unsafe fn LoadBMP(name: *const c_char, pic: *mut *mut byte, width: *mut c_int, height: *mut c_int) {
    let mut buffer: *mut byte = null_mut();
    let mut bmpHeader: BMPHeader_t = zeroed();

    *pic = null_mut();

    //
    // load the file
    //
    let length = ri!(FS_ReadFile(name, addr_of_mut!(buffer) as *mut *mut c_void));
    if buffer.is_null() {
        return;
    }

    let mut buf_p = FileBuf::new(buffer, length);

    bmpHeader.id[0] = buf_p.next() as c_char;
    bmpHeader.id[1] = buf_p.next() as c_char;
    bmpHeader.fileSize = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.reserved0 = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.bitmapDataOffset = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.bitmapHeaderSize = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.width = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.height = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.planes = ReadLittleShort(&mut buf_p) as c_ushort;
    bmpHeader.bitsPerPixel = ReadLittleShort(&mut buf_p) as c_ushort;
    bmpHeader.compression = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.bitmapDataSize = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.hRes = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.vRes = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.colors = ReadLittleLong(&mut buf_p) as c_uint;
    bmpHeader.importantColors = ReadLittleLong(&mut buf_p) as c_uint;

    // Com_Memcpy( bmpHeader.palette, buf_p, sizeof( bmpHeader.palette ) );
    for k in 0..1024usize {
        bmpHeader.palette[k / 4][k % 4] = buf_p.at(k);
    }

    if bmpHeader.bitsPerPixel == 8 {
        buf_p.skip(1024);
    }

    if bmpHeader.id[0] != b'B' as c_char && bmpHeader.id[1] != b'M' as c_char {
        ri_error!(ERR_DROP, "LoadBMP: only Windows-style BMP files supported (%s)\n", name);
    }
    if bmpHeader.fileSize != length as c_uint {
        ri_error!(
            ERR_DROP,
            "LoadBMP: header size does not match file size (%d vs. %d) (%s)\n",
            bmpHeader.fileSize as c_int,
            length,
            name
        );
    }
    if bmpHeader.compression != 0 {
        ri_error!(ERR_DROP, "LoadBMP: only uncompressed BMP files supported (%s)\n", name);
    }
    if bmpHeader.bitsPerPixel < 8 {
        ri_error!(ERR_DROP, "LoadBMP: monochrome and 4-bit BMP files not supported (%s)\n", name);
    }

    let columns = bmpHeader.width as c_int;
    let mut rows = bmpHeader.height as c_int;
    if rows < 0 {
        rows = rows.wrapping_neg();
    }
    let numPixels = columns.wrapping_mul(rows);

    if !width.is_null() {
        *width = columns;
    }
    if !height.is_null() {
        *height = rows;
    }

    let bmpRGBA = ri!(Malloc(numPixels.wrapping_mul(4))) as *mut byte;
    *pic = bmpRGBA;
    let end = bmpRGBA.wrapping_offset(numPixels.wrapping_mul(4) as isize);

    let mut row = rows - 1;
    while row >= 0 {
        let mut pixbuf = bmpRGBA.wrapping_offset(row.wrapping_mul(columns).wrapping_mul(4) as isize);

        let mut column: c_int = 0;
        while column < columns {
            match bmpHeader.bitsPerPixel {
                8 => {
                    let palIndex = buf_p.next() as usize;
                    put(&mut pixbuf, bmpRGBA, end, bmpHeader.palette[palIndex][2]);
                    put(&mut pixbuf, bmpRGBA, end, bmpHeader.palette[palIndex][1]);
                    put(&mut pixbuf, bmpRGBA, end, bmpHeader.palette[palIndex][0]);
                    put(&mut pixbuf, bmpRGBA, end, 0xff);
                }
                16 => {
                    // reads the output buffer, as the C does
                    let rd = |p: *mut byte| -> c_int {
                        if p >= bmpRGBA && p < end {
                            *p as c_int
                        } else {
                            0
                        }
                    };
                    let shortPixel: c_ushort = (rd(pixbuf) | (rd(pixbuf.wrapping_add(1)) << 8)) as c_ushort;
                    pixbuf = pixbuf.wrapping_add(2);
                    put(&mut pixbuf, bmpRGBA, end, (((shortPixel as c_int) & (31 << 10)) >> 7) as u8);
                    put(&mut pixbuf, bmpRGBA, end, (((shortPixel as c_int) & (31 << 5)) >> 2) as u8);
                    put(&mut pixbuf, bmpRGBA, end, (((shortPixel as c_int) & 31) << 3) as u8);
                    put(&mut pixbuf, bmpRGBA, end, 0xff);
                }
                24 => {
                    let blue = buf_p.next();
                    let green = buf_p.next();
                    let red = buf_p.next();
                    put(&mut pixbuf, bmpRGBA, end, red);
                    put(&mut pixbuf, bmpRGBA, end, green);
                    put(&mut pixbuf, bmpRGBA, end, blue);
                    put(&mut pixbuf, bmpRGBA, end, 255);
                }
                32 => {
                    let blue = buf_p.next();
                    let green = buf_p.next();
                    let red = buf_p.next();
                    let alpha = buf_p.next();
                    put(&mut pixbuf, bmpRGBA, end, red);
                    put(&mut pixbuf, bmpRGBA, end, green);
                    put(&mut pixbuf, bmpRGBA, end, blue);
                    put(&mut pixbuf, bmpRGBA, end, alpha);
                }
                _ => {
                    ri_error!(
                        ERR_DROP,
                        "LoadBMP: illegal pixel_size '%d' in file '%s'\n",
                        bmpHeader.bitsPerPixel as c_int,
                        name
                    );
                }
            }
            column += 1;
        }
        row -= 1;
    }

    ri!(FS_FreeFile(buffer as *mut c_void));
}

/*
=================================================================

PCX LOADING

=================================================================
*/

/*
==============
LoadPCX
==============
*/
unsafe fn LoadPCX(
    filename: *const c_char,
    pic: *mut *mut byte,
    palette: *mut *mut byte,
    width: *mut c_int,
    height: *mut c_int,
) {
    let mut raw: *mut byte = null_mut();

    *pic = null_mut();
    *palette = null_mut();

    //
    // load the file
    //
    let len = ri!(FS_ReadFile(filename, addr_of_mut!(raw) as *mut *mut c_void));
    if raw.is_null() {
        return;
    }

    //
    // parse the PCX file
    //
    let pcx = raw;
    let mut b = FileBuf::new(pcx, len);
    // the pcx_t header fields
    let manufacturer = b.at(0) as c_char;
    let version = b.at(1) as c_char;
    let encoding = b.at(2) as c_char;
    let bits_per_pixel = b.at(3) as c_char;
    let pxmax = (b.at(8) as c_ushort) | ((b.at(9) as c_ushort) << 8);
    let pymax = (b.at(10) as c_ushort) | ((b.at(11) as c_ushort) << 8);
    // raw = &pcx->data;
    b.skip(std::mem::offset_of!(pcx_t, data));

    let xmax = pxmax as c_int;
    let ymax = pymax as c_int;

    if manufacturer != 0x0a || version != 5 || encoding != 1 || bits_per_pixel != 8 || xmax >= 1024 || ymax >= 1024 {
        ri_printf!(
            PRINT_ALL,
            "Bad pcx file %s (%i x %i) (%i x %i)\n",
            filename,
            xmax + 1,
            ymax + 1,
            pxmax as c_int,
            pymax as c_int
        );
        return;
    }

    let out = ri!(Malloc((ymax + 1) * (xmax + 1))) as *mut byte;
    let out_end = out.add(((ymax + 1) * (xmax + 1)) as usize);

    *pic = out;

    let mut pix = out;

    if !palette.is_null() {
        *palette = ri!(Malloc(768)) as *mut byte;
        // Com_Memcpy (*palette, (byte *)pcx + len - 768, 768);
        for k in 0..768isize {
            let i = len as isize - 768 + k;
            *(*palette).offset(k) = if i >= 0 && i < len as isize { *pcx.offset(i) } else { 0 };
        }
    }

    if !width.is_null() {
        *width = xmax + 1;
    }
    if !height.is_null() {
        *height = ymax + 1;
    }
    // FIXME: use bytes_per_line here?

    let mut y: c_int = 0;
    while y <= ymax {
        let mut x: c_int = 0;
        while x <= xmax {
            let mut dataByte = b.next() as c_int;
            let mut runLength: c_int;

            if (dataByte & 0xC0) == 0xC0 {
                runLength = dataByte & 0x3F;
                dataByte = b.next() as c_int;
            } else {
                runLength = 1;
            }

            while runLength > 0 {
                runLength -= 1;
                let p = pix.wrapping_add(x as usize);
                if p < out_end {
                    *p = dataByte as u8;
                }
                x += 1;
            }
            // `runLength-- > 0` leaves it at -1
        }
        y += 1;
        pix = pix.wrapping_add((xmax + 1) as usize);
    }

    if b.pos as isize > len as isize {
        ri_printf!(PRINT_DEVELOPER, "PCX file %s was malformed", filename);
        ri!(Free(*pic as *mut c_void));
        *pic = null_mut();
    }

    ri!(FS_FreeFile(pcx as *mut c_void));
}

/*
==============
LoadPCX32
==============
*/
unsafe fn LoadPCX32(filename: *const c_char, pic: *mut *mut byte, width: *mut c_int, height: *mut c_int) {
    let mut palette: *mut byte = null_mut();
    let mut pic8: *mut byte = null_mut();

    LoadPCX(filename, &mut pic8, &mut palette, width, height);
    if pic8.is_null() {
        *pic = null_mut();
        return;
    }

    let c = (*width).wrapping_mul(*height);
    let mut pic32 = ri!(Malloc(4 * c)) as *mut byte;
    *pic = pic32;
    let mut i: c_int = 0;
    while i < c {
        let p = *pic8.add(i as usize) as usize;
        *pic32 = *palette.add(p * 3);
        *pic32.add(1) = *palette.add(p * 3 + 1);
        *pic32.add(2) = *palette.add(p * 3 + 2);
        *pic32.add(3) = 255;
        pic32 = pic32.add(4);
        i += 1;
    }

    ri!(Free(pic8 as *mut c_void));
    ri!(Free(palette as *mut c_void));
}

/*
=========================================================

TARGA LOADING

=========================================================
*/

/*
=============
LoadTGA
=============
*/
unsafe fn LoadTGA(name: *const c_char, pic: *mut *mut byte, width: *mut c_int, height: *mut c_int) {
    let mut buffer: *mut byte = null_mut();
    let mut targa_header: TargaHeader = zeroed();

    *pic = null_mut();

    //
    // load the file
    //
    let length = ri!(FS_ReadFile(name, addr_of_mut!(buffer) as *mut *mut c_void));
    if buffer.is_null() {
        return;
    }

    let mut buf_p = FileBuf::new(buffer, length);

    targa_header.id_length = buf_p.next();
    targa_header.colormap_type = buf_p.next();
    targa_header.image_type = buf_p.next();

    targa_header.colormap_index = ReadLittleShort(&mut buf_p) as c_ushort;
    targa_header.colormap_length = ReadLittleShort(&mut buf_p) as c_ushort;
    targa_header.colormap_size = buf_p.next();
    targa_header.x_origin = ReadLittleShort(&mut buf_p) as c_ushort;
    targa_header.y_origin = ReadLittleShort(&mut buf_p) as c_ushort;
    targa_header.width = ReadLittleShort(&mut buf_p) as c_ushort;
    targa_header.height = ReadLittleShort(&mut buf_p) as c_ushort;
    targa_header.pixel_size = buf_p.next();
    targa_header.attributes = buf_p.next();

    if targa_header.image_type != 2 && targa_header.image_type != 10 && targa_header.image_type != 3 {
        ri_error!(ERR_DROP, "LoadTGA: Only type 2 (RGB), 3 (gray), and 10 (RGB) TGA images supported\n");
    }

    if targa_header.colormap_type != 0 {
        ri_error!(ERR_DROP, "LoadTGA: colormaps not supported\n");
    }

    if (targa_header.pixel_size != 32 && targa_header.pixel_size != 24) && targa_header.image_type != 3 {
        ri_error!(ERR_DROP, "LoadTGA: Only 32 or 24 bit images supported (no colormaps)\n");
    }

    let columns = targa_header.width as c_int;
    let rows = targa_header.height as c_int;
    let numPixels = columns.wrapping_mul(rows);

    if !width.is_null() {
        *width = columns;
    }
    if !height.is_null() {
        *height = rows;
    }

    let targa_rgba = ri!(Malloc(numPixels.wrapping_mul(4))) as *mut byte;
    *pic = targa_rgba;

    if targa_header.id_length != 0 {
        buf_p.skip(targa_header.id_length as usize); // skip TARGA image comment
    }

    if targa_header.image_type == 2 || targa_header.image_type == 3 {
        // Uncompressed RGB or gray scale image
        let mut row = rows - 1;
        while row >= 0 {
            let mut pixbuf = targa_rgba.offset((row * columns * 4) as isize);
            let mut column: c_int = 0;
            while column < columns {
                let red: u8;
                let green: u8;
                let blue: u8;
                let alphabyte: u8;
                match targa_header.pixel_size {
                    8 => {
                        blue = buf_p.next();
                        green = blue;
                        red = blue;
                        *pixbuf = red;
                        *pixbuf.add(1) = green;
                        *pixbuf.add(2) = blue;
                        *pixbuf.add(3) = 255;
                        pixbuf = pixbuf.add(4);
                    }
                    24 => {
                        blue = buf_p.next();
                        green = buf_p.next();
                        red = buf_p.next();
                        *pixbuf = red;
                        *pixbuf.add(1) = green;
                        *pixbuf.add(2) = blue;
                        *pixbuf.add(3) = 255;
                        pixbuf = pixbuf.add(4);
                    }
                    32 => {
                        blue = buf_p.next();
                        green = buf_p.next();
                        red = buf_p.next();
                        alphabyte = buf_p.next();
                        *pixbuf = red;
                        *pixbuf.add(1) = green;
                        *pixbuf.add(2) = blue;
                        *pixbuf.add(3) = alphabyte;
                        pixbuf = pixbuf.add(4);
                    }
                    _ => {
                        ri_error!(
                            ERR_DROP,
                            "LoadTGA: illegal pixel_size '%d' in file '%s'\n",
                            targa_header.pixel_size as c_int,
                            name
                        );
                    }
                }
                column += 1;
            }
            row -= 1;
        }
    } else if targa_header.image_type == 10 {
        // Runlength encoded RGB images
        let mut red: u8;
        let mut green: u8;
        let mut blue: u8;
        let mut alphabyte: u8;

        let mut row = rows - 1;
        while row >= 0 {
            let mut pixbuf = targa_rgba.offset((row * columns * 4) as isize);
            let mut column: c_int = 0;
            'breakOut: while column < columns {
                let packetHeader = buf_p.next();
                let packetSize: u8 = 1u8.wrapping_add(packetHeader & 0x7f);
                if packetHeader & 0x80 != 0 {
                    // run-length packet
                    match targa_header.pixel_size {
                        24 => {
                            blue = buf_p.next();
                            green = buf_p.next();
                            red = buf_p.next();
                            alphabyte = 255;
                        }
                        32 => {
                            blue = buf_p.next();
                            green = buf_p.next();
                            red = buf_p.next();
                            alphabyte = buf_p.next();
                        }
                        _ => {
                            ri_error!(
                                ERR_DROP,
                                "LoadTGA: illegal pixel_size '%d' in file '%s'\n",
                                targa_header.pixel_size as c_int,
                                name
                            );
                        }
                    }

                    let mut j: u8 = 0;
                    while j < packetSize {
                        *pixbuf = red;
                        *pixbuf.add(1) = green;
                        *pixbuf.add(2) = blue;
                        *pixbuf.add(3) = alphabyte;
                        pixbuf = pixbuf.add(4);
                        column += 1;
                        if column == columns {
                            // run spans across rows
                            column = 0;
                            if row > 0 {
                                row -= 1;
                            } else {
                                break 'breakOut;
                            }
                            pixbuf = targa_rgba.offset((row * columns * 4) as isize);
                        }
                        j = j.wrapping_add(1);
                    }
                } else {
                    // non run-length packet
                    let mut j: u8 = 0;
                    while j < packetSize {
                        match targa_header.pixel_size {
                            24 => {
                                blue = buf_p.next();
                                green = buf_p.next();
                                red = buf_p.next();
                                *pixbuf = red;
                                *pixbuf.add(1) = green;
                                *pixbuf.add(2) = blue;
                                *pixbuf.add(3) = 255;
                                pixbuf = pixbuf.add(4);
                            }
                            32 => {
                                blue = buf_p.next();
                                green = buf_p.next();
                                red = buf_p.next();
                                alphabyte = buf_p.next();
                                *pixbuf = red;
                                *pixbuf.add(1) = green;
                                *pixbuf.add(2) = blue;
                                *pixbuf.add(3) = alphabyte;
                                pixbuf = pixbuf.add(4);
                            }
                            _ => {
                                ri_error!(
                                    ERR_DROP,
                                    "LoadTGA: illegal pixel_size '%d' in file '%s'\n",
                                    targa_header.pixel_size as c_int,
                                    name
                                );
                            }
                        }
                        column += 1;
                        if column == columns {
                            // pixel packet run spans across rows
                            column = 0;
                            if row > 0 {
                                row -= 1;
                            } else {
                                break 'breakOut;
                            }
                            pixbuf = targa_rgba.offset((row * columns * 4) as isize);
                        }
                        j = j.wrapping_add(1);
                    }
                }
            }
            // breakOut:;
            row -= 1;
        }
    }

    // instead we just print a warning
    if targa_header.attributes & 0x20 != 0 {
        ri_printf!(PRINT_WARNING, "WARNING: '%s' TGA file header declares top-down image, ignoring\n", name);
    }

    ri!(FS_FreeFile(buffer as *mut c_void));
}

unsafe fn LoadJPG(filename: *const c_char, pic: *mut *mut c_uchar, width: *mut c_int, height: *mut c_int) {
    let mut cinfo: jpeg_decompress_struct = zeroed();
    let mut jerr: jpeg_error_mgr = zeroed();
    let mut fbuffer: *mut byte = null_mut();
    let mut bbuf: *mut byte;

    ri!(FS_ReadFile(filename, addr_of_mut!(fbuffer) as *mut *mut c_void));
    if fbuffer.is_null() {
        return;
    }

    /* Step 1: allocate and initialize JPEG decompression object */
    cinfo.err = jpeg_std_error(&mut jerr);

    /* Now we can initialize the JPEG decompression object. */
    jpeg_create_decompress(&mut cinfo);

    /* Step 2: specify data source (eg, a file) */
    jpeg_stdio_src(&mut cinfo, fbuffer);

    /* Step 3: read file parameters with jpeg_read_header() */
    jpeg_read_header(&mut cinfo, TRUE as boolean);

    /* Step 5: Start decompressor */
    jpeg_start_decompress(&mut cinfo);

    /* JSAMPLEs per row in output buffer */
    let row_stride = cinfo.output_width.wrapping_mul(cinfo.output_components as c_uint) as c_int;

    let out = ri!(Malloc(
        cinfo
            .output_width
            .wrapping_mul(cinfo.output_height)
            .wrapping_mul(cinfo.output_components as c_uint) as c_int
    )) as *mut c_uchar;

    *pic = out;
    *width = cinfo.output_width as c_int;
    *height = cinfo.output_height as c_int;

    /* Step 6: while (scan lines remain to be read) */
    while cinfo.output_scanline < cinfo.output_height {
        bbuf = out.add((row_stride as c_uint).wrapping_mul(cinfo.output_scanline) as usize);
        let buffer: JSAMPARRAY = &mut bbuf;
        jpeg_read_scanlines(&mut cinfo, buffer, 1);
    }

    // clear all the alphas to 255
    {
        let buf = *pic;

        let j = cinfo.output_width.wrapping_mul(cinfo.output_height).wrapping_mul(4) as c_int;
        let mut i: c_int = 3;
        while i < j {
            *buf.add(i as usize) = 255;
            i += 4;
        }
    }

    /* Step 7: Finish decompression */
    jpeg_finish_decompress(&mut cinfo);

    /* Step 8: Release JPEG decompression object */
    jpeg_destroy_decompress(&mut cinfo);

    ri!(FS_FreeFile(fbuffer as *mut c_void));
}

/*
 * Initialize destination --- called by jpeg_start_compress
 * before any data is actually written.
 */
#[no_mangle]
pub unsafe extern "C" fn init_destination(cinfo: j_compress_ptr) {
    let dest = (*cinfo).dest as my_dest_ptr;

    (*dest).pub_.next_output_byte = (*dest).outfile;
    (*dest).pub_.free_in_buffer = (*dest).size as usize;
}

/*
 * Empty the output buffer --- called whenever buffer fills up.
 */
/// Where the bytes past the end of the output buffer go (see the module
/// doc).
static mut jpegSink: [u8; 4096] = [0; 4096];

#[no_mangle]
pub unsafe extern "C" fn empty_output_buffer(cinfo: j_compress_ptr) -> boolean {
    // The C returns TRUE and leaves next_output_byte and free_in_buffer
    // (now 0) alone: the library goes on writing past the buffer, with
    // free_in_buffer wrapped around. The port sends the rest to a sink.
    let dest = (*cinfo).dest as my_dest_ptr;
    (*dest).pub_.next_output_byte = addr_of_mut!(jpegSink) as *mut JOCTET;
    (*dest).pub_.free_in_buffer = jpegSink.len();
    TRUE as boolean
}

/// jerror.h's ERREXIT1
unsafe fn ERREXIT1(cinfo: j_compress_ptr, code: J_MESSAGE_CODE, p1: c_int) {
    (*(*cinfo).err).msg_code = code as c_int;
    (*(*cinfo).err).msg_parm.i[0] = p1;
    ((*(*cinfo).err).error_exit.unwrap())(cinfo as j_common_ptr);
}

/// jerror.h's WARNMS
unsafe fn WARNMS(cinfo: j_compress_ptr, code: J_MESSAGE_CODE) {
    (*(*cinfo).err).msg_code = code as c_int;
    ((*(*cinfo).err).emit_message.unwrap())(cinfo as j_common_ptr, -1);
}

/*
 * Compression initialization.
 * Before calling this, all parameters and a data destination must be set up.
 */
#[no_mangle]
pub unsafe extern "C" fn jpeg_start_compress(cinfo: j_compress_ptr, write_all_tables: boolean) {
    if (*cinfo).global_state != CSTATE_START {
        ERREXIT1(cinfo, JERR_BAD_STATE, (*cinfo).global_state);
    }

    if write_all_tables != 0 {
        jpeg_suppress_tables(cinfo, FALSE as boolean); /* mark all tables to be written */
    }

    /* (Re)initialize error mgr and destination modules */
    ((*(*cinfo).err).reset_error_mgr.unwrap())(cinfo as j_common_ptr);
    ((*(*cinfo).dest).init_destination.unwrap())(cinfo);
    /* Perform master selection of active modules */
    jinit_compress_master(cinfo);
    /* Set up for the first pass */
    ((*(*cinfo).master).prepare_for_pass.unwrap())(cinfo);
    /* Ready for application to drive first pass through jpeg_write_scanlines
     * or jpeg_write_raw_data.
     */
    (*cinfo).next_scanline = 0;
    (*cinfo).global_state = if (*cinfo).raw_data_in != 0 { CSTATE_RAW_OK } else { CSTATE_SCANNING };
}

/*
 * Write some scanlines of data to the JPEG compressor.
 */
#[no_mangle]
pub unsafe extern "C" fn jpeg_write_scanlines(
    cinfo: j_compress_ptr,
    scanlines: JSAMPARRAY,
    mut num_lines: JDIMENSION,
) -> JDIMENSION {
    if (*cinfo).global_state != CSTATE_SCANNING {
        ERREXIT1(cinfo, JERR_BAD_STATE, (*cinfo).global_state);
    }
    if (*cinfo).next_scanline >= (*cinfo).image_height {
        WARNMS(cinfo, JWRN_TOO_MUCH_DATA);
    }

    /* Call progress monitor hook if present */
    if !(*cinfo).progress.is_null() {
        (*(*cinfo).progress).pass_counter = (*cinfo).next_scanline as c_long;
        (*(*cinfo).progress).pass_limit = (*cinfo).image_height as c_long;
        ((*(*cinfo).progress).progress_monitor.unwrap())(cinfo as j_common_ptr);
    }

    /* Give master control module another chance if this is first call to
     * jpeg_write_scanlines.
     */
    if (*(*cinfo).master).call_pass_startup != 0 {
        ((*(*cinfo).master).pass_startup.unwrap())(cinfo);
    }

    /* Ignore any extra scanlines at bottom of image. */
    let rows_left: JDIMENSION = (*cinfo).image_height.wrapping_sub((*cinfo).next_scanline);
    if num_lines > rows_left {
        num_lines = rows_left;
    }

    let mut row_ctr: JDIMENSION = 0;
    ((*(*cinfo).main).process_data.unwrap())(cinfo, scanlines, &mut row_ctr, num_lines);
    (*cinfo).next_scanline = (*cinfo).next_scanline.wrapping_add(row_ctr);
    row_ctr
}

/*
 * Terminate destination --- called by jpeg_finish_compress
 * after all data has been written.  Usually needs to flush buffer.
 */
static mut hackSize: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn term_destination(cinfo: j_compress_ptr) {
    let dest = (*cinfo).dest as my_dest_ptr;
    let datacount: usize = if (*dest).pub_.next_output_byte >= (*dest).outfile
        && (*dest).pub_.next_output_byte <= (*dest).outfile.add((*dest).size as usize)
    {
        ((*dest).size as usize).wrapping_sub((*dest).pub_.free_in_buffer)
    } else {
        // it overflowed into the sink: what fits (the C counts the bytes
        // written past the buffer too, and FS_WriteFile reads them back
        // from past it)
        (*dest).size as usize
    };
    hackSize = datacount as c_int;
}

/*
 * Prepare for output to a stdio stream.
 * The caller must have already opened the stream, and is responsible
 * for closing it after finishing compression.
 */
#[no_mangle]
pub unsafe extern "C" fn jpegDest(cinfo: j_compress_ptr, outfile: *mut byte, size: c_int) {
    if (*cinfo).dest.is_null() {
        /* first time for this JPEG object? */
        (*cinfo).dest = ((*(*cinfo).mem).alloc_small.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_PERMANENT,
            size_of::<my_destination_mgr>(),
        ) as *mut jpeg_destination_mgr;
    }

    let dest = (*cinfo).dest as my_dest_ptr;
    (*dest).pub_.init_destination = Some(init_destination);
    (*dest).pub_.empty_output_buffer = Some(empty_output_buffer);
    (*dest).pub_.term_destination = Some(term_destination);
    (*dest).outfile = outfile;
    (*dest).size = size;
}

#[no_mangle]
pub unsafe extern "C" fn SaveJPG(
    filename: *mut c_char,
    quality: c_int,
    image_width: c_int,
    image_height: c_int,
    image_buffer: *mut c_uchar,
) {
    let mut cinfo: jpeg_compress_struct = zeroed();
    let mut jerr: jpeg_error_mgr = zeroed();
    let mut row_pointer: [JSAMPROW; 1] = [null_mut()];

    /* Step 1: allocate and initialize JPEG compression object */
    cinfo.err = jpeg_std_error(&mut jerr);
    /* Now we can initialize the JPEG compression object. */
    jpeg_create_compress(&mut cinfo);

    /* Step 2: specify data destination (eg, a file) */
    let out = ri!(Hunk_AllocateTempMemory(image_width.wrapping_mul(image_height).wrapping_mul(4))) as *mut c_uchar;
    jpegDest(&mut cinfo, out, image_width.wrapping_mul(image_height).wrapping_mul(4));

    /* Step 3: set parameters for compression */
    cinfo.image_width = image_width as JDIMENSION; /* image width and height, in pixels */
    cinfo.image_height = image_height as JDIMENSION;
    cinfo.input_components = 4; /* # of color components per pixel */
    cinfo.in_color_space = JCS_RGB; /* colorspace of input image */
    jpeg_set_defaults(&mut cinfo);
    jpeg_set_quality(&mut cinfo, quality, TRUE as boolean /* limit to baseline-JPEG values */);

    /* Step 4: Start compressor */
    jpeg_start_compress(&mut cinfo, TRUE as boolean);

    /* Step 5: while (scan lines remain to be written) */
    let row_stride = image_width.wrapping_mul(4); /* JSAMPLEs per row in image_buffer */

    while cinfo.next_scanline < cinfo.image_height {
        let idx: c_uint = (cinfo.image_height.wrapping_sub(1))
            .wrapping_mul(row_stride as c_uint)
            .wrapping_sub(cinfo.next_scanline.wrapping_mul(row_stride as c_uint));
        row_pointer[0] = image_buffer.add(idx as usize);
        jpeg_write_scanlines(&mut cinfo, row_pointer.as_mut_ptr(), 1);
    }

    /* Step 6: Finish compression */
    jpeg_finish_compress(&mut cinfo);
    /* After finish_compress, we can close the output file. */
    ri!(FS_WriteFile(filename, out as *const c_void, hackSize));

    ri!(Hunk_FreeTempMemory(out as *mut c_void));

    /* Step 7: release JPEG compression object */
    jpeg_destroy_compress(&mut cinfo);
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
#[no_mangle]
pub unsafe extern "C" fn R_LoadImage(name: *const c_char, pic: *mut *mut byte, width: *mut c_int, height: *mut c_int) {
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
        LoadPCX32(name, pic, width, height);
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
#[no_mangle]
pub unsafe extern "C" fn R_FindImageFile(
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
    let mut image = hashTable[hash as usize];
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

    let image = R_CreateImage(name, pic, width, height, mipmap, allowPicmip, glWrapClampMode);
    ri!(Free(pic as *mut c_void));
    image
}

/*
================
R_CreateDlightImage
================
*/
const DLIGHT_SIZE: usize = 16;
unsafe fn R_CreateDlightImage() {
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
    tr.dlightImage = R_CreateImage(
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
#[no_mangle]
pub unsafe extern "C" fn R_InitFogTable() {
    // black_box: a constant exponent of 0.5 would let LLVM turn pow into
    // sqrt; gcc calls pow
    let exp: f32 = std::hint::black_box(0.5);

    for i in 0..FOG_TABLE_SIZE {
        let d = ((i as f32 / (FOG_TABLE_SIZE - 1) as f32) as f64).powf(exp as f64) as f32;

        tr.fogTable[i as usize] = d;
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
#[no_mangle]
pub unsafe extern "C" fn R_FogFactor(mut s: f32, t: f32) -> f32 {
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
    tr.fogTable[i as usize]
}

/*
================
R_CreateFogImage
================
*/
const FOG_S: c_int = 256;
const FOG_T: c_int = 32;
unsafe fn R_CreateFogImage() {
    let mut borderColor = [0f32; 4];

    let data = ri!(Hunk_AllocateTempMemory(FOG_S * FOG_T * 4)) as *mut byte;

    // S is distance, T is depth
    for x in 0..FOG_S {
        for y in 0..FOG_T {
            let d = R_FogFactor((x as f32 + 0.5f32) / FOG_S as f32, (y as f32 + 0.5f32) / FOG_T as f32);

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
    tr.fogImage = R_CreateImage(cs!("*fog"), data, FOG_S, FOG_T, qfalse, qfalse, GL_CLAMP as c_int);
    ri!(Hunk_FreeTempMemory(data as *mut c_void));

    borderColor[0] = 1.0;
    borderColor[1] = 1.0;
    borderColor[2] = 1.0;
    borderColor[3] = 1.0;

    qgl!(qglTexParameterfv(GL_TEXTURE_2D, GL_TEXTURE_BORDER_COLOR, borderColor.as_ptr()));
}

/*
==================
R_CreateDefaultImage
==================
*/
const DEFAULT_SIZE: usize = 16;
unsafe fn R_CreateDefaultImage() {
    let mut data = [[[0 as byte; 4]; DEFAULT_SIZE]; DEFAULT_SIZE];

    // the default image will be a box, to allow you to see the mapping coordinates
    Com_Memset(data.as_mut_ptr() as *mut c_void, 32, size_of::<[[[byte; 4]; DEFAULT_SIZE]; DEFAULT_SIZE]>());
    for x in 0..DEFAULT_SIZE {
        data[0][x] = [255; 4];
        data[x][0] = [255; 4];
        data[DEFAULT_SIZE - 1][x] = [255; 4];
        data[x][DEFAULT_SIZE - 1] = [255; 4];
    }
    tr.defaultImage = R_CreateImage(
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
#[no_mangle]
pub unsafe extern "C" fn R_CreateBuiltinImages() {
    let mut data = [[[0 as byte; 4]; DEFAULT_SIZE]; DEFAULT_SIZE];

    R_CreateDefaultImage();

    // we use a solid white image instead of disabling texturing
    Com_Memset(data.as_mut_ptr() as *mut c_void, 255, size_of::<[[[byte; 4]; DEFAULT_SIZE]; DEFAULT_SIZE]>());
    tr.whiteImage =
        R_CreateImage(cs!("*white"), data.as_ptr() as *const byte, 8, 8, qfalse, qfalse, GL_REPEAT as c_int);

    // with overbright bits active, we need an image which is some fraction of full color,
    // for default lightmaps, etc
    for x in 0..DEFAULT_SIZE {
        for y in 0..DEFAULT_SIZE {
            data[y][x][0] = tr.identityLightByte as u8;
            data[y][x][1] = tr.identityLightByte as u8;
            data[y][x][2] = tr.identityLightByte as u8;
            data[y][x][3] = 255;
        }
    }

    tr.identityLightImage =
        R_CreateImage(cs!("*identityLight"), data.as_ptr() as *const byte, 8, 8, qfalse, qfalse, GL_REPEAT as c_int);

    for x in 0..32 {
        // scratchimage is usually used for cinematic drawing
        tr.scratchImage[x] = R_CreateImage(
            cs!("*scratch"),
            data.as_ptr() as *const byte,
            DEFAULT_SIZE as c_int,
            DEFAULT_SIZE as c_int,
            qfalse,
            qtrue,
            GL_CLAMP as c_int,
        );
    }

    R_CreateDlightImage();
    R_CreateFogImage();
}

/*
===============
R_SetColorMappings
===============
*/
#[no_mangle]
pub unsafe extern "C" fn R_SetColorMappings() {
    // setup the overbright lighting
    tr.overbrightBits = (*r_overBrightBits).integer;
    if glConfig.deviceSupportsGamma == 0 {
        tr.overbrightBits = 0; // need hardware gamma for overbright
    }

    // never overbright in windowed mode
    if glConfig.isFullscreen == 0 {
        tr.overbrightBits = 0;
    }

    // allow 2 overbright bits in 24 bit, but only 1 in 16 bit
    if glConfig.colorBits > 16 {
        if tr.overbrightBits > 2 {
            tr.overbrightBits = 2;
        }
    } else {
        if tr.overbrightBits > 1 {
            tr.overbrightBits = 1;
        }
    }
    if tr.overbrightBits < 0 {
        tr.overbrightBits = 0;
    }

    tr.identityLight = 1.0f32 / (1i32 << tr.overbrightBits) as f32;
    tr.identityLightByte = c_ftoi(255 as f32 * tr.identityLight);

    if (*r_intensity).value <= 1.0 {
        ri!(Cvar_Set(cs!("r_intensity"), cs!("1")));
    }

    if (*r_gamma).value < 0.5f32 {
        ri!(Cvar_Set(cs!("r_gamma"), cs!("0.5")));
    } else if (*r_gamma).value > 3.0f32 {
        ri!(Cvar_Set(cs!("r_gamma"), cs!("3.0")));
    }

    let g = (*r_gamma).value;

    let shift = tr.overbrightBits;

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
        s_gammatable[i as usize] = inf as u8;
    }

    for i in 0..256 {
        let mut j = c_ftoi(i as f32 * (*r_intensity).value);
        if j > 255 {
            j = 255;
        }
        s_intensitytable[i as usize] = j as u8;
    }

    if glConfig.deviceSupportsGamma != 0 {
        GLimp_SetGamma(s_gammatable.as_mut_ptr(), s_gammatable.as_mut_ptr(), s_gammatable.as_mut_ptr());
    }
}

/*
===============
R_InitImages
===============
*/
#[no_mangle]
pub unsafe extern "C" fn R_InitImages() {
    Com_Memset(addr_of_mut!(hashTable) as *mut c_void, 0, size_of::<[*mut image_t; FILE_HASH_SIZE as usize]>());
    // build brightness translation tables
    R_SetColorMappings();

    // create default texture and white texture
    R_CreateBuiltinImages();
}

/*
===============
R_DeleteTextures
===============
*/
#[no_mangle]
pub unsafe extern "C" fn R_DeleteTextures() {
    let mut i: c_int = 0;
    while i < tr.numImages {
        qgl!(qglDeleteTextures(1, addr_of!((*tr.images[i as usize]).texnum)));
        i += 1;
    }
    Com_Memset(addr_of_mut!(tr.images) as *mut c_void, 0, size_of::<[*mut image_t; MAX_DRAWIMAGES as usize]>());

    tr.numImages = 0;

    Com_Memset(addr_of_mut!(glState.currenttextures) as *mut c_void, 0, size_of::<[c_int; 2]>());
    if qglBindTexture.is_some() {
        if qglActiveTextureARB.is_some() {
            GL_SelectTexture(1);
            qgl!(qglBindTexture(GL_TEXTURE_2D, 0));
            GL_SelectTexture(0);
            qgl!(qglBindTexture(GL_TEXTURE_2D, 0));
        } else {
            qgl!(qglBindTexture(GL_TEXTURE_2D, 0));
        }
    }
}

/*
============================================================================

SKINS

============================================================================
*/

static mut com_token: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

/*
==================
CommaParse

This is unfortunate, but the skin files aren't
compatable with our normal parsing rules.
==================
*/
unsafe fn CommaParse(data_p: *mut *mut c_char) -> *mut c_char {
    let mut c: c_int;
    let mut len: c_int = 0;

    let mut data = *data_p;
    com_token[0] = 0;

    // make sure incoming data is valid
    if data.is_null() {
        *data_p = null_mut();
        return com_token.as_mut_ptr();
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
                com_token[(len as usize).min(MAX_TOKEN_CHARS as usize - 1)] = 0;
                *data_p = data;
                return com_token.as_mut_ptr();
            }
            if len < MAX_TOKEN_CHARS {
                com_token[len as usize] = c as c_char;
                len += 1;
            }
        }
    }

    // parse a regular word
    loop {
        if len < MAX_TOKEN_CHARS {
            com_token[len as usize] = c as c_char;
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
    com_token[len as usize] = 0;

    *data_p = data;
    com_token.as_mut_ptr()
}

/*
===============
RE_RegisterSkin

===============
*/
#[no_mangle]
pub unsafe extern "C" fn RE_RegisterSkin(name: *const c_char) -> qhandle_t {
    let mut skin: *mut skin_t;
    let mut text: *mut c_char = null_mut();
    let mut surfName = [0 as c_char; MAX_QPATH as usize];

    if name.is_null() || *name == 0 {
        Com_Printf(cs!("Empty name passed to RE_RegisterSkin\n"));
        return 0;
    }

    if strlen(name) >= MAX_QPATH as usize {
        Com_Printf(cs!("Skin name exceeds MAX_QPATH\n"));
        return 0;
    }

    // see if the skin is already loaded
    let mut hSkin: qhandle_t = 1;
    while hSkin < tr.numSkins {
        skin = tr.skins[hSkin as usize];
        if Q_stricmp((*skin).name.as_ptr(), name) == 0 {
            if (*skin).numSurfaces == 0 {
                return 0; // default skin
            }
            return hSkin;
        }
        hSkin += 1;
    }

    // allocate a new skin
    if tr.numSkins == MAX_SKINS {
        ri_printf!(PRINT_WARNING, "WARNING: RE_RegisterSkin( '%s' ) MAX_SKINS hit\n", name);
        return 0;
    }
    tr.numSkins += 1;
    skin = ri!(Hunk_Alloc(size_of::<skin_t>() as c_int, h_low)) as *mut skin_t;
    tr.skins[hSkin as usize] = skin;
    Q_strncpyz((*skin).name.as_mut_ptr(), name, size_of::<[c_char; MAX_QPATH as usize]>() as c_int);
    (*skin).numSurfaces = 0;

    // make sure the render thread is stopped
    R_SyncRenderThread();

    // If not a .skin file, load as a single shader (a name under 5
    // characters is compared from before its start in the C)
    let n = strlen(name);
    if n < 5 || strcmp(name.add(n - 5), cs!(".skin")) != 0 {
        (*skin).numSurfaces = 1;
        // sizeof(skin->surfaces[0]): a pointer, not a skinSurface_t (see
        // the module doc); `shader` lands in the next allocation
        (*skin).surfaces[0] = ri!(Hunk_Alloc(size_of::<*mut skinSurface_t>() as c_int, h_low)) as *mut skinSurface_t;
        let sh = R_FindShader(name, LIGHTMAP_NONE, qtrue);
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
        let mut token = CommaParse(&mut text_p);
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
        token = CommaParse(&mut text_p);

        if (*skin).numSurfaces >= MD3_MAX_SURFACES {
            // the C writes past skin->surfaces[]
            R_FindShader(token, LIGHTMAP_NONE, qtrue);
            continue;
        }
        let surf = ri!(Hunk_Alloc(size_of::<skinSurface_t>() as c_int, h_low)) as *mut skinSurface_t;
        (*skin).surfaces[(*skin).numSurfaces as usize] = surf;
        Q_strncpyz((*surf).name.as_mut_ptr(), surfName.as_ptr(), size_of::<[c_char; MAX_QPATH as usize]>() as c_int);
        (*surf).shader = R_FindShader(token, LIGHTMAP_NONE, qtrue);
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
#[no_mangle]
pub unsafe extern "C" fn R_InitSkins() {
    tr.numSkins = 1;

    // make the default skin have all default shaders
    let skin = ri!(Hunk_Alloc(size_of::<skin_t>() as c_int, h_low)) as *mut skin_t;
    tr.skins[0] = skin;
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
#[no_mangle]
pub unsafe extern "C" fn R_GetSkinByHandle(hSkin: qhandle_t) -> *mut skin_t {
    if hSkin < 1 || hSkin >= tr.numSkins {
        return tr.skins[0];
    }
    tr.skins[hSkin as usize]
}

/*
===============
R_SkinList_f
===============
*/
#[no_mangle]
pub unsafe extern "C" fn R_SkinList_f() {
    ri_printf!(PRINT_ALL, "------------------\n");

    let mut i: c_int = 0;
    while i < tr.numSkins {
        let skin = tr.skins[i as usize];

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
