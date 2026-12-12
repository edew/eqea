//! tr_image.c's TGA, BMP and PCX loaders, as safe decoders from the file's
//! bytes to an RGBA picture (4 bytes a pixel, rows as the C stores them).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
//!
//! Where the C differs (undefined behaviour or garbage; valid files decode
//! the same):
//! - The loaders read the file without checking its length: a truncated
//!   file is read past its end. Here every byte past the end is 0 (the
//!   engine's FS_ReadFile puts one 0 there, so valid reads are unchanged).
//! - LoadBMP's 16-bit case reads the pixel from the uninitialised output
//!   buffer (not the file), never advances the file pointer, and writes 6
//!   bytes a pixel into rows of 4, past the end of the image. Here a
//!   16-bit pixel is read from the file as X1R5G5B5.
//! - LoadBMP checks the signature with `id[0] != 'B' && id[1] != 'M'`:
//!   a file with one of the two letters right passes (kept).
//! - LoadBMP allocates `width * height * 4` bytes in an int, which wraps
//!   or goes negative for huge or negative sizes. Here that is an error.
//! - LoadPCX: a run can write past the end of the last row (here dropped),
//!   a 0xC0 byte (a run of 0) leaves pixels of the uninitialised buffer
//!   (here 0), and the palette copy reads before the buffer for files
//!   under 768 bytes (here 0).

/// The most bytes of RGBA a TGA or BMP may claim (8192 x 8192 pixels): the C's
/// only limit is what an int holds, and a header of a few bytes can claim it.
const MAX_PICTURE_BYTES: usize = 1 << 28;

/// A decoded picture: `rgba` holds `width * height` pixels.
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
}

/// A file walked as the C walks it with `*buf_p++`: 0 past its end.
struct Bytes<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bytes<'_> {
    fn at(&self, k: usize) -> u8 {
        self.pos.checked_add(k).and_then(|i| self.data.get(i)).copied().unwrap_or(0)
    }
    fn u8(&mut self) -> u8 {
        let v = self.at(0);
        self.skip(1);
        v
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes([self.u8(), self.u8(), self.u8(), self.u8()])
    }
    fn skip(&mut self, n: usize) {
        self.pos = self.pos.saturating_add(n);
    }
}

/// LoadTGA: types 2 (RGB), 3 (gray) and 10 (run-length RGB), rows bottom
/// to top whatever the header says. Also returns whether the header
/// declares a top-down image (the caller warns that it is ignored). The
/// errors are the C's ERR_DROP messages.
pub fn load_tga(data: &[u8], name: &str) -> Result<(Picture, bool), String> {
    let mut b = Bytes { data, pos: 0 };
    let id_length = b.u8();
    let colormap_type = b.u8();
    let image_type = b.u8();
    b.skip(9); // colormap index, length and size, x and y origin
    let columns = b.u16() as usize;
    let rows = b.u16() as usize;
    let pixel_size = b.u8();
    let attributes = b.u8();

    if image_type != 2 && image_type != 10 && image_type != 3 {
        return Err("LoadTGA: Only type 2 (RGB), 3 (gray), and 10 (RGB) TGA images supported\n".into());
    }
    if colormap_type != 0 {
        return Err("LoadTGA: colormaps not supported\n".into());
    }
    if (pixel_size != 32 && pixel_size != 24) && image_type != 3 {
        return Err("LoadTGA: Only 32 or 24 bit images supported (no colormaps)\n".into());
    }

    // (not in the C: an 18-byte file can claim 65535 x 65535, which would
    // allocate 16 GB and walk 4 billion pixels of zeros past its end)
    if columns * rows * 4 > MAX_PICTURE_BYTES {
        return Err(format!("LoadTGA: {columns} x {rows} is too big ({name})\n"));
    }
    let mut rgba = vec![0u8; columns * rows * 4];
    b.skip(id_length as usize); // the image comment

    // the C's check, at the first pixel: only type 3 gets here with a
    // size other than 24 or 32
    let illegal = || format!("LoadTGA: illegal pixel_size '{pixel_size}' in file '{name}'\n");
    let pixel = |b: &mut Bytes| -> Option<[u8; 4]> {
        match pixel_size {
            8 => {
                let g = b.u8();
                Some([g, g, g, 255])
            }
            24 => {
                let [bl, g, r] = [b.u8(), b.u8(), b.u8()];
                Some([r, g, bl, 255])
            }
            32 => {
                let [bl, g, r, a] = [b.u8(), b.u8(), b.u8(), b.u8()];
                Some([r, g, bl, a])
            }
            _ => None,
        }
    };
    let mut put = |row: usize, column: usize, px: [u8; 4]| {
        let i = (row * columns + column) * 4;
        rgba[i..i + 4].copy_from_slice(&px);
    };

    if image_type == 2 || image_type == 3 {
        for row in (0..rows).rev() {
            for column in 0..columns {
                put(row, column, pixel(&mut b).ok_or_else(illegal)?);
            }
        }
    } else if columns > 0 {
        // run-length packets; a packet runs on across rows, and the image
        // ends when the top row fills
        let mut row = rows;
        let mut column = 0;
        'image: while row > 0 {
            let header = b.u8();
            let count = 1 + (header & 0x7f) as usize;
            let run = if header & 0x80 != 0 { Some(pixel(&mut b).ok_or_else(illegal)?) } else { None };
            for _ in 0..count {
                let px = match run {
                    Some(px) => px,
                    None => pixel(&mut b).ok_or_else(illegal)?,
                };
                put(row - 1, column, px);
                column += 1;
                if column == columns {
                    column = 0;
                    row -= 1;
                    if row == 0 {
                        break 'image;
                    }
                }
            }
        }
    }

    let pic = Picture { width: columns as i32, height: rows as i32, rgba };
    Ok((pic, attributes & 0x20 != 0))
}

/// LoadBMP: uncompressed Windows BMPs of 8 (palette), 16, 24 and 32 bits,
/// rows bottom to top. The errors are the C's ERR_DROP messages.
pub fn load_bmp(data: &[u8], name: &str) -> Result<Picture, String> {
    let mut b = Bytes { data, pos: 0 };
    let id = [b.u8(), b.u8()];
    let file_size = b.u32();
    b.skip(12); // reserved, bitmap data offset, bitmap header size
    let width = b.u32() as i32;
    let height = b.u32() as i32;
    b.skip(2); // planes
    let bits_per_pixel = b.u16();
    let compression = b.u32();
    b.skip(20); // data size, resolution, colors
    let mut palette = [[0u8; 4]; 256];
    for (k, entry) in palette.iter_mut().enumerate() {
        *entry = [b.at(4 * k), b.at(4 * k + 1), b.at(4 * k + 2), b.at(4 * k + 3)];
    }
    if bits_per_pixel == 8 {
        b.skip(1024);
    }

    if id[0] != b'B' && id[1] != b'M' {
        return Err(format!("LoadBMP: only Windows-style BMP files supported ({name})\n"));
    }
    if file_size as usize != data.len() {
        return Err(format!(
            "LoadBMP: header size does not match file size ({} vs. {}) ({name})\n",
            file_size as i32,
            data.len()
        ));
    }
    if compression != 0 {
        return Err(format!("LoadBMP: only uncompressed BMP files supported ({name})\n"));
    }
    if bits_per_pixel < 8 {
        return Err(format!("LoadBMP: monochrome and 4-bit BMP files not supported ({name})\n"));
    }

    let rows = height.checked_abs().unwrap_or(-1);
    let size = (width as i64) * (rows as i64) * 4;
    if width < 0 || rows < 0 || size > MAX_PICTURE_BYTES as i64 {
        return Err(format!("LoadBMP: bad size {width} x {height} ({name})\n"));
    }
    let (columns, rows) = (width as usize, rows as usize);
    let mut rgba = vec![0u8; size as usize];

    for row in (0..rows).rev() {
        for column in 0..columns {
            let px = match bits_per_pixel {
                8 => {
                    let [bl, g, r, _] = palette[b.u8() as usize];
                    [r, g, bl, 0xff]
                }
                16 => {
                    let p = b.u16();
                    [((p >> 7) & 0xf8) as u8, ((p >> 2) & 0xf8) as u8, (p << 3) as u8, 0xff]
                }
                24 => {
                    let [bl, g, r] = [b.u8(), b.u8(), b.u8()];
                    [r, g, bl, 255]
                }
                32 => {
                    let [bl, g, r, a] = [b.u8(), b.u8(), b.u8(), b.u8()];
                    [r, g, bl, a]
                }
                _ => {
                    return Err(format!("LoadBMP: illegal pixel_size '{bits_per_pixel}' in file '{name}'\n"));
                }
            };
            let i = (row * columns + column) * 4;
            rgba[i..i + 4].copy_from_slice(&px);
        }
    }

    Ok(Picture { width, height: rows as i32, rgba })
}

/// Why a PCX did not load: the C prints these and loads nothing.
pub enum PcxError {
    /// not an 8-bit run-length PCX under 1024x1024 (PRINT_ALL)
    Bad(String),
    /// the pixels run past the end of the file (PRINT_DEVELOPER)
    Malformed(String),
}

/// LoadPCX32: an 8-bit run-length PCX under 1024x1024, its 256-colour
/// palette at the end of the file, rows top to bottom.
pub fn load_pcx(data: &[u8], name: &str) -> Result<Picture, PcxError> {
    let b = Bytes { data, pos: 0 };
    let xmax = u16::from_le_bytes([b.at(8), b.at(9)]) as usize;
    let ymax = u16::from_le_bytes([b.at(10), b.at(11)]) as usize;
    if b.at(0) != 0x0a || b.at(1) != 5 || b.at(2) != 1 || b.at(3) != 8 || xmax >= 1024 || ymax >= 1024 {
        return Err(PcxError::Bad(format!("Bad pcx file {name} ({} x {}) ({xmax} x {ymax})\n", xmax + 1, ymax + 1)));
    }
    let (width, height) = (xmax + 1, ymax + 1);

    let mut b = Bytes { data, pos: 128 }; // past the pcx_t header
    let mut pixels = vec![0u8; width * height];
    for y in 0..height {
        let mut x = 0;
        while x < width {
            let mut v = b.u8();
            let mut run = 1;
            if v & 0xC0 == 0xC0 {
                run = (v & 0x3F) as usize;
                v = b.u8();
            }
            // a run may write on into the next row, and past the last
            for _ in 0..run {
                if let Some(p) = pixels.get_mut(y * width + x) {
                    *p = v;
                }
                x += 1;
            }
        }
    }
    if b.pos > data.len() {
        return Err(PcxError::Malformed(format!("PCX file {name} was malformed")));
    }

    let palette = |i: usize| (data.len() + i).checked_sub(768).and_then(|k| data.get(k)).copied().unwrap_or(0);
    let mut rgba = Vec::with_capacity(pixels.len() * 4);
    for p in pixels {
        let p = p as usize * 3;
        rgba.extend_from_slice(&[palette(p), palette(p + 1), palette(p + 2), 255]);
    }
    Ok(Picture { width: width as i32, height: height as i32, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tga_header(image_type: u8, w: u16, h: u16, bits: u8) -> Vec<u8> {
        let mut f = vec![0, 0, image_type, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        f.extend_from_slice(&w.to_le_bytes());
        f.extend_from_slice(&h.to_le_bytes());
        f.extend_from_slice(&[bits, 0]);
        f
    }

    #[test]
    fn tga_rows_are_bottom_up_and_runs_span_rows() {
        // 2x2, 24-bit: a run of 3 then one raw pixel
        let mut f = tga_header(10, 2, 2, 24);
        f.extend_from_slice(&[0x82, 1, 2, 3, 0x00, 4, 5, 6]);
        let (pic, top_down) = load_tga(&f, "t").ok().unwrap();
        assert!(!top_down);
        assert_eq!(pic.rgba, [3, 2, 1, 255, 6, 5, 4, 255, 3, 2, 1, 255, 3, 2, 1, 255]);

        let mut f = tga_header(2, 1, 2, 32);
        f.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(load_tga(&f, "t").ok().unwrap().0.rgba, [7, 6, 5, 8, 3, 2, 1, 4]);
    }

    #[test]
    fn bmp_24_bit() {
        let mut f = vec![b'B', b'M', 0, 0, 0, 0];
        f.extend_from_slice(&[0; 12]);
        f.extend_from_slice(&1u32.to_le_bytes());
        f.extend_from_slice(&2u32.to_le_bytes());
        f.extend_from_slice(&[1, 0, 24, 0]);
        f.extend_from_slice(&[0; 24]);
        f.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        let len = (f.len() as u32).to_le_bytes();
        f[2..6].copy_from_slice(&len);
        let pic = load_bmp(&f, "b").ok().unwrap();
        assert_eq!(pic.rgba, [6, 5, 4, 255, 3, 2, 1, 255]);
    }

    #[test]
    fn pcx_runs_and_palette() {
        let mut f = vec![0u8; 128];
        f[..4].copy_from_slice(&[0x0a, 5, 1, 8]);
        f[8] = 1; // 2x1
        f.extend_from_slice(&[0xC2, 1]);
        let mut pal = vec![0u8; 768];
        pal[3..6].copy_from_slice(&[10, 20, 30]);
        f.extend_from_slice(&pal);
        let pic = load_pcx(&f, "p").ok().unwrap();
        assert_eq!((pic.width, pic.height), (2, 1));
        assert_eq!(pic.rgba, [10, 20, 30, 255, 10, 20, 30, 255]);
    }
}
