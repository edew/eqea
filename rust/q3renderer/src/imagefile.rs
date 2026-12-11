//! tr_image.c's TGA loader, as a safe decoder from the file's bytes to an
//! RGBA picture (4 bytes a pixel, rows as the C stores them). Its BMP and
//! PCX loaders are gone: no pak, shader script or model names such a file.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
//!
//! Where the C differs (undefined behaviour or garbage; valid files decode
//! the same):
//! - The loader reads the file without checking its length: a truncated
//!   file is read past its end. Here every byte past the end is 0 (the
//!   engine's FS_ReadFile puts one 0 there, so valid reads are unchanged).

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
}
