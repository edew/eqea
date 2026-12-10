//! Quake III Arena's JPEGs, in safe Rust: the encoder screenshots are saved
//! with ([`encode`], tr_image.c's SaveJPG; see its module), and the decoder
//! the renderer loads textures with ([`decode`], tr_image.c's LoadJPG): what id's copy of the IJG's jpeg-6 does, as the
//! game builds it (code/jpeg-6), for the JPEGs it decodes, pixel for pixel,
//! in safe Rust.
//!
//! What it decodes, and how (each step is jpeg-6's arithmetic, in its
//! order; the tests check it against the C on every JPEG in id's paks and on
//! JPEGs jpeg-6's own encoder makes):
//! - sequential Huffman-coded JPEGs (SOF0 baseline, SOF1 extended), 8-bit
//!   samples, one scan with every component, restart intervals
//!   (jdmarker.c, jdinput.c, jdhuff.c, jdcoefct.c);
//! - the float AA&N inverse DCT with its multiplier table and range-limit
//!   table (jddctmgr.c, jidctflt.c, jdmaster.c);
//! - any sampling factors jpeg-6 accepts: its fancy h2v1 and h2v2
//!   upsampling (plain for components 2 samples wide or less), plain
//!   integral upsampling for the other ratios (jdsample.c, with jdmainct.c's
//!   edge rows);
//! - YCbCr to RGB through jdcolor.c's fixed-point tables, and grayscale.
//!
//! The output is RGBA with alpha 255, as LoadJPG leaves it (jpeg-6 writes
//! RGBX, RGB_PIXELSIZE 4, and LoadJPG sets every fourth byte to 255). A
//! grayscale JPEG gives R = G = B = the gray value: jpeg-6 writes one byte a
//! pixel there, and LoadJPG then reads and writes the buffer as if it had
//! four (past its end; the C's result is undefined).
//!
//! Errors: wherever jpeg-6 stops with an error (ERREXIT, which LoadJPG turns
//! into ri.Error(ERR_FATAL)), this returns `Err` with jpeg-6's message, in
//! the same order of checks. jpeg-6's warnings (corrupt data it decodes
//! anyway: extraneous bytes before a marker, a premature end of a data
//! segment, a bad Huffman code, lost restart markers) are reproduced with
//! the same recovery, so such a file decodes to the same pixels, and the
//! first warning (the only one jpeg-6's emit_message prints) is returned
//! with the image.
//!
//! Past the end of the file the decoder reads EOI markers (FF D9 FF D9 ...),
//! as the port's bounded data source did and as the tests feed the C (the
//! game's jpeg_stdio_src reads on into whatever memory follows the file).
//!
//! What it rejects where jpeg-6 does not (the decoder's subset is what id's
//! data uses plus what jpeg-6 does without undefined behaviour):
//! - 4-component (CMYK, YCCK) and 2-component JPEGs: jpeg-6 outputs 4 or 2
//!   bytes a pixel, which LoadJPG takes for RGBA (CMYK shows as its C, M, Y
//!   bytes; 2 components overrun the buffer);
//! - images whose RGBA output exceeds the caller's limit (LoadJPG's
//!   ri.Malloc takes an int; jpeg-6 allocates 1 byte a pixel for
//!   grayscale);
//! - where jpeg-6's behaviour is undefined: Huffman tables with more codes
//!   than their lengths allow (jpeg_make_d_derived_tbl writes past its
//!   lookahead table), DC difference categories above 15 (past
//!   extend_test[]), and a scan that lists components whose sampling
//!   differs from the frame component at the same position (jdcoefct.c
//!   writes the scan's k-th component into the k-th component's buffer).
//!   With the same sampling, the C's plane swap is kept.

#![forbid(unsafe_code)]

mod huffman;
mod idct;
mod upsample;
mod encode;

pub use encode::encode;

use huffman::{Derived, Entropy};

/// A decoded image: `rgba` is width * height * 4 bytes, rows top to bottom
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// jpeg-6's first warning (corrupt data it decoded anyway), the message
    /// LoadJPG prints with ri.Printf(PRINT_ALL, "%s\n")
    pub warning: Option<String>,
}

/// Why a JPEG was not decoded: jpeg-6's message where jpeg-6 fails too
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

macro_rules! fail {
    ($($a:tt)*) => {
        return Err(Error(format!($($a)*)))
    };
}
pub(crate) use fail;

/// Decodes a JPEG as LoadJPG does, with no limit on the image's size beyond
/// LoadJPG's (its output buffer's size is an int)
pub fn decode(data: &[u8]) -> Result<Image, Error> {
    decode_with_limit(data, i32::MAX as usize)
}

/// `decode`, refusing an image whose RGBA output (width * height * 4
/// bytes) would exceed `max_bytes`, before decoding any of its data
pub fn decode_with_limit(data: &[u8], max_bytes: usize) -> Result<Image, Error> {
    let mut d = Decoder::new(data);
    d.read_header()?;
    d.start(max_bytes)?;
    let planes = d.decode_scan()?;
    let rgba = d.output(&planes);
    d.finish()?;
    Ok(Image { width: d.width as u32, height: d.height as u32, rgba, warning: d.input.warning })
}

// ---------------------------------------------------------------------------
// The input and the marker reader (jdmarker.c)

const M_SOI: u8 = 0xD8;
const M_EOI: u8 = 0xD9;
const M_SOS: u8 = 0xDA;
const M_RST0: u8 = 0xD0;

/// The data source, the marker reader's state that the entropy decoder
/// shares, and the first warning
pub(crate) struct Input<'a> {
    data: &'a [u8],
    pos: usize,
    /// a marker read but not yet processed (0: none; a marker is never 0)
    pub(crate) unread_marker: u8,
    discarded_bytes: u32,
    pub(crate) next_restart_num: u8,
    pub(crate) warning: Option<String>,
}

impl<'a> Input<'a> {
    pub(crate) fn byte(&mut self) -> u8 {
        let p = self.pos;
        self.pos = p.saturating_add(1);
        match self.data.get(p) {
            Some(&b) => b,
            None if (p - self.data.len()).is_multiple_of(2) => 0xFF,
            None => M_EOI,
        }
    }

    fn u16(&mut self) -> i64 {
        let hi = self.byte() as i64;
        (hi << 8) | self.byte() as i64
    }

    /// skip_input_data
    fn skip(&mut self, n: i64) {
        if n > 0 {
            self.pos = self.pos.saturating_add(n as usize);
        }
    }

    /// emit_message for a warning: only the first is printed
    pub(crate) fn warn(&mut self, msg: String) {
        if self.warning.is_none() {
            self.warning = Some(msg);
        }
    }

    /// next_marker: skips anything up to the next marker (warning if that
    /// was more than fill bytes), which becomes the unread marker
    fn next_marker(&mut self) {
        let mut c;
        loop {
            c = self.byte();
            while c != 0xFF {
                self.discarded_bytes = self.discarded_bytes.wrapping_add(1);
                c = self.byte();
            }
            loop {
                c = self.byte();
                if c != 0xFF {
                    break;
                }
            }
            if c != 0 {
                break;
            }
            self.discarded_bytes = self.discarded_bytes.wrapping_add(2);
        }
        if self.discarded_bytes != 0 {
            self.warn(format!(
                "Corrupt JPEG data: {} extraneous bytes before marker 0x{:02x}",
                self.discarded_bytes, c
            ));
            self.discarded_bytes = 0;
        }
        self.unread_marker = c;
    }

    /// jdhuff.c's process_restart puts the whole bytes left in its bit
    /// buffer into next_marker's count
    pub(crate) fn discard(&mut self, bytes: u32) {
        self.discarded_bytes = self.discarded_bytes.wrapping_add(bytes);
    }

    /// read_restart_marker
    pub(crate) fn read_restart_marker(&mut self) {
        if self.unread_marker == 0 {
            self.next_marker();
        }
        if self.unread_marker == M_RST0 + self.next_restart_num {
            self.unread_marker = 0;
        } else {
            self.resync_to_restart(self.next_restart_num);
        }
        self.next_restart_num = (self.next_restart_num + 1) & 7;
    }

    /// jpeg_resync_to_restart
    fn resync_to_restart(&mut self, desired: u8) {
        let mut marker = self.unread_marker;
        self.warn(format!("Corrupt JPEG data: found marker 0x{marker:02x} instead of RST{desired}"));
        let rst = |n: i32| M_RST0 as i32 + (n & 7);
        let d = desired as i32;
        loop {
            let m = marker as i32;
            let action = if marker < 0xC0 {
                2 // not a valid marker: scan on
            } else if !(M_RST0..=M_RST0 + 7).contains(&marker) || m == rst(d + 1) || m == rst(d + 2) {
                3 // a valid non-restart marker, or one of the next two
                  // restarts: leave it
            } else if m == rst(d - 1) || m == rst(d - 2) {
                2 // a restart before the desired one: scan on
            } else {
                1 // the desired one, or too far away
            };
            match action {
                1 => {
                    self.unread_marker = 0;
                    return;
                }
                2 => {
                    self.next_marker();
                    marker = self.unread_marker;
                }
                _ => return,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The decoder

#[derive(Clone)]
pub(crate) struct Component {
    id: u8,
    pub(crate) h: usize,
    pub(crate) v: usize,
    quant_tbl_no: usize,
    pub(crate) dc_tbl_no: usize,
    pub(crate) ac_tbl_no: usize,
    width_in_blocks: usize,
    height_in_blocks: usize,
    downsampled_width: usize,
    downsampled_height: usize,
    /// the quantization table latched at the start of the scan (file
    /// order, i.e. zigzag)
    quant: Option<[u16; 64]>,
}

#[derive(Clone, Copy)]
struct HuffTbl {
    bits: [u8; 17],
    huffval: [u8; 256],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ColorSpace {
    Gray,
    Rgb,
    YCbCr,
    Cmyk,
    Ycck,
    Unknown,
}

enum Reached {
    Sos,
    Eoi,
}

struct Decoder<'a> {
    input: Input<'a>,
    saw_soi: bool,
    saw_sof: bool,
    // the frame
    progressive: bool,
    arith: bool,
    precision: u8,
    width: usize,
    height: usize,
    comps: Vec<Component>,
    restart_interval: u32,
    saw_jfif: bool,
    saw_adobe: bool,
    adobe_transform: u8,
    quant: [Option<[u16; 64]>; 4],
    dc_tables: [Option<HuffTbl>; 4],
    ac_tables: [Option<HuffTbl>; 4],
    // the scan: the frame components it lists, in its order
    scan: Vec<usize>,
    ss: u8,
    se: u8,
    ah: u8,
    al: u8,
    // initial_setup
    max_h: usize,
    max_v: usize,
    has_multiple_scans: bool,
    color_space: ColorSpace,
    // start
    upsample: Vec<upsample::Method>,
    dc_derived: [Option<Derived>; 4],
    ac_derived: [Option<Derived>; 4],
}

impl<'a> Decoder<'a> {
    fn new(data: &'a [u8]) -> Decoder<'a> {
        Decoder {
            input: Input { data, pos: 0, unread_marker: 0, discarded_bytes: 0, next_restart_num: 0, warning: None },
            saw_soi: false,
            saw_sof: false,
            progressive: false,
            arith: false,
            precision: 0,
            width: 0,
            height: 0,
            comps: Vec::new(),
            restart_interval: 0,
            saw_jfif: false,
            saw_adobe: false,
            adobe_transform: 0,
            quant: [None; 4],
            dc_tables: [None; 4],
            ac_tables: [None; 4],
            scan: Vec::new(),
            ss: 0,
            se: 0,
            ah: 0,
            al: 0,
            max_h: 1,
            max_v: 1,
            has_multiple_scans: false,
            color_space: ColorSpace::Unknown,
            upsample: Vec::new(),
            dc_derived: [None, None, None, None],
            ac_derived: [None, None, None, None],
        }
    }

    // --- markers

    /// first_marker: SOI must come first
    fn first_marker(&mut self) -> Result<(), Error> {
        let c = self.input.byte();
        let c2 = self.input.byte();
        if c != 0xFF || c2 != M_SOI {
            fail!("Not a JPEG file: starts with 0x{c:02x} 0x{c2:02x}");
        }
        self.input.unread_marker = c2;
        Ok(())
    }

    /// read_markers: until SOS or EOI
    fn read_markers(&mut self) -> Result<Reached, Error> {
        loop {
            if self.input.unread_marker == 0 {
                if !self.saw_soi {
                    self.first_marker()?;
                } else {
                    self.input.next_marker();
                }
            }
            let m = self.input.unread_marker;
            match m {
                M_SOI => self.get_soi()?,
                0xC0 | 0xC1 => self.get_sof(false, false)?,
                0xC2 => self.get_sof(true, false)?,
                0xC9 => self.get_sof(false, true)?,
                0xCA => self.get_sof(true, true)?,
                0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC8 | 0xCB | 0xCD | 0xCE | 0xCF => {
                    fail!("Unsupported JPEG process: SOF type 0x{m:02x}")
                }
                M_SOS => {
                    self.get_sos()?;
                    self.input.unread_marker = 0;
                    return Ok(Reached::Sos);
                }
                M_EOI => {
                    self.input.unread_marker = 0;
                    return Ok(Reached::Eoi);
                }
                0xCC => self.get_dac()?,
                0xC4 => self.get_dht()?,
                0xDB => self.get_dqt()?,
                0xDD => self.get_dri()?,
                0xE0 => self.get_app0(),
                0xEE => self.get_app14(),
                0xE1..=0xEF | 0xFE => self.skip_variable(),
                // RSTn and TEM have no parameters
                0xD0..=0xD7 | 0x01 => {}
                // DNL: ignored
                0xDC => self.skip_variable(),
                _ => fail!("Unsupported marker type 0x{m:02x}"),
            }
            self.input.unread_marker = 0;
        }
    }

    fn get_soi(&mut self) -> Result<(), Error> {
        if self.saw_soi {
            fail!("Invalid JPEG file structure: two SOI markers");
        }
        self.restart_interval = 0;
        self.saw_jfif = false;
        self.saw_adobe = false;
        self.adobe_transform = 0;
        self.saw_soi = true;
        Ok(())
    }

    fn get_sof(&mut self, progressive: bool, arith: bool) -> Result<(), Error> {
        self.progressive = progressive;
        self.arith = arith;
        let length = self.input.u16() - 8;
        self.precision = self.input.byte();
        self.height = self.input.u16() as usize;
        self.width = self.input.u16() as usize;
        let n = self.input.byte() as usize;
        if self.saw_sof {
            fail!("Invalid JPEG file structure: two SOF markers");
        }
        if self.height == 0 || self.width == 0 || n == 0 {
            fail!("Empty JPEG image (DNL not supported)");
        }
        if length != n as i64 * 3 {
            fail!("Bogus marker length");
        }
        self.comps = (0..n)
            .map(|_| {
                let id = self.input.byte();
                let c = self.input.byte() as usize;
                let quant_tbl_no = self.input.byte() as usize;
                Component {
                    id,
                    h: c >> 4,
                    v: c & 15,
                    quant_tbl_no,
                    dc_tbl_no: 0,
                    ac_tbl_no: 0,
                    width_in_blocks: 0,
                    height_in_blocks: 0,
                    downsampled_width: 0,
                    downsampled_height: 0,
                    quant: None,
                }
            })
            .collect();
        self.saw_sof = true;
        Ok(())
    }

    fn get_sos(&mut self) -> Result<(), Error> {
        if !self.saw_sof {
            fail!("Invalid JPEG file structure: SOS before SOF");
        }
        let length = self.input.u16();
        let n = self.input.byte() as usize;
        if length != n as i64 * 2 + 6 || !(1..=4).contains(&n) {
            fail!("Bogus marker length");
        }
        self.scan.clear();
        for _ in 0..n {
            let cc = self.input.byte();
            let c = self.input.byte() as usize;
            let Some(ci) = self.comps.iter().position(|k| k.id == cc) else {
                fail!("Invalid component ID {cc} in SOS");
            };
            self.scan.push(ci);
            self.comps[ci].dc_tbl_no = c >> 4;
            self.comps[ci].ac_tbl_no = c & 15;
        }
        self.ss = self.input.byte();
        self.se = self.input.byte();
        let c = self.input.byte();
        self.ah = c >> 4;
        self.al = c & 15;
        self.input.next_restart_num = 0;
        Ok(())
    }

    fn get_app0(&mut self) {
        let mut length = self.input.u16() - 2;
        if length >= 14 {
            let b: Vec<u8> = (0..14).map(|_| self.input.byte()).collect();
            length -= 14;
            if &b[..5] == b"JFIF\0" {
                if b[5] != 1 {
                    self.input.warn(format!("Warning: unknown JFIF revision number {}.{:02}", b[5], b[6]));
                }
                self.saw_jfif = true;
            }
        }
        self.input.skip(length);
    }

    fn get_app14(&mut self) {
        let mut length = self.input.u16() - 2;
        if length >= 12 {
            let b: Vec<u8> = (0..12).map(|_| self.input.byte()).collect();
            length -= 12;
            if &b[..5] == b"Adobe" {
                self.saw_adobe = true;
                self.adobe_transform = b[11];
            }
        }
        self.input.skip(length);
    }

    fn get_dac(&mut self) -> Result<(), Error> {
        let mut length = self.input.u16() - 2;
        while length > 0 {
            let index = self.input.byte();
            let val = self.input.byte();
            length -= 2;
            if index >= 32 {
                fail!("Bogus DAC index {index}");
            }
            if index < 16 && (val & 15) > (val >> 4) {
                fail!("Bogus DAC value 0x{val:x}");
            }
        }
        Ok(())
    }

    fn get_dht(&mut self) -> Result<(), Error> {
        let mut length = self.input.u16() - 2;
        while length > 0 {
            let mut index = self.input.byte() as i32;
            let mut t = HuffTbl { bits: [0; 17], huffval: [0; 256] };
            let mut count = 0i64;
            for i in 1..=16 {
                t.bits[i] = self.input.byte();
                count += t.bits[i] as i64;
            }
            length -= 17;
            if count > 256 || count > length {
                fail!("Bogus DHT counts");
            }
            for v in &mut t.huffval[..count as usize] {
                *v = self.input.byte();
            }
            length -= count;
            let ac = index & 0x10 != 0;
            if ac {
                index -= 0x10;
            }
            if !(0..4).contains(&index) {
                fail!("Bogus DHT index {index}");
            }
            if ac {
                self.ac_tables[index as usize] = Some(t);
            } else {
                self.dc_tables[index as usize] = Some(t);
            }
        }
        Ok(())
    }

    fn get_dqt(&mut self) -> Result<(), Error> {
        let mut length = self.input.u16() - 2;
        while length > 0 {
            let n = self.input.byte();
            let prec = n >> 4;
            let n = (n & 15) as usize;
            if n >= 4 {
                fail!("Bogus DQT index {n}");
            }
            let mut q = [0u16; 64];
            for v in &mut q {
                *v = if prec != 0 { self.input.u16() as u16 } else { self.input.byte() as u16 };
            }
            self.quant[n] = Some(q);
            length -= 65;
            if prec != 0 {
                length -= 64;
            }
        }
        Ok(())
    }

    fn get_dri(&mut self) -> Result<(), Error> {
        if self.input.u16() != 4 {
            fail!("Bogus marker length");
        }
        self.restart_interval = self.input.u16() as u32;
        Ok(())
    }

    fn skip_variable(&mut self) {
        let length = self.input.u16();
        self.input.skip(length - 2);
    }

    // --- jpeg_read_header (jdapimin.c, jdinput.c)

    fn read_header(&mut self) -> Result<(), Error> {
        match self.read_markers()? {
            Reached::Sos => {}
            Reached::Eoi if self.saw_sof => fail!("Invalid JPEG file structure: missing SOS marker"),
            Reached::Eoi => fail!("JPEG datastream contains no image"),
        }
        // initial_setup
        if self.height > 65500 || self.width > 65500 {
            fail!("Maximum supported image dimension is 65500 pixels");
        }
        if self.precision != 8 {
            fail!("Unsupported JPEG data precision {}", self.precision);
        }
        if self.comps.len() > 10 {
            fail!("Too many color components: {}, max 10", self.comps.len());
        }
        for c in &self.comps {
            if !(1..=4).contains(&c.h) || !(1..=4).contains(&c.v) {
                fail!("Bogus sampling factors");
            }
            self.max_h = self.max_h.max(c.h);
            self.max_v = self.max_v.max(c.v);
        }
        let (w, h, mh, mv) = (self.width, self.height, self.max_h, self.max_v);
        for c in &mut self.comps {
            c.width_in_blocks = (w * c.h).div_ceil(mh * 8);
            c.height_in_blocks = (h * c.v).div_ceil(mv * 8);
            c.downsampled_width = (w * c.h).div_ceil(mh);
            c.downsampled_height = (h * c.v).div_ceil(mv);
        }
        self.has_multiple_scans = self.scan.len() < self.comps.len() || self.progressive;
        // default_decompress_parms
        self.color_space = match self.comps.len() {
            1 => ColorSpace::Gray,
            3 if self.saw_jfif => ColorSpace::YCbCr,
            3 if self.saw_adobe => match self.adobe_transform {
                0 => ColorSpace::Rgb,
                1 => ColorSpace::YCbCr,
                t => {
                    self.input.warn(format!("Unknown Adobe color transform code {t}"));
                    ColorSpace::YCbCr
                }
            },
            3 => {
                let ids = [self.comps[0].id, self.comps[1].id, self.comps[2].id];
                if ids == [82, 71, 66] {
                    ColorSpace::Rgb
                } else {
                    ColorSpace::YCbCr
                }
            }
            4 if self.saw_adobe => match self.adobe_transform {
                0 => ColorSpace::Cmyk,
                2 => ColorSpace::Ycck,
                t => {
                    self.input.warn(format!("Unknown Adobe color transform code {t}"));
                    ColorSpace::Ycck
                }
            },
            4 => ColorSpace::Cmyk,
            _ => ColorSpace::Unknown,
        };
        Ok(())
    }

    // --- jpeg_start_decompress (jdmaster.c's master_selection and what it
    // starts), in the C's order of checks

    fn start(&mut self, max_bytes: usize) -> Result<(), Error> {
        // jinit_color_deconverter
        match self.color_space {
            ColorSpace::Gray | ColorSpace::YCbCr => {}
            ColorSpace::Rgb => fail!("Unsupported color conversion request"),
            ColorSpace::Cmyk | ColorSpace::Ycck => fail!("Unsupported JPEG: CMYK or YCCK color space"),
            ColorSpace::Unknown if self.comps.len() == 2 => fail!("Unsupported JPEG: 2 color components"),
            // 5 to 10 components: never all in one scan, so the multi-scan
            // check below ends them
            ColorSpace::Unknown => {}
        }
        // jinit_upsampler
        for c in &self.comps {
            match upsample::select(c.h, c.v, self.max_h, self.max_v, c.downsampled_width) {
                Some(m) => self.upsample.push(m),
                None => fail!("Fractional sampling not implemented yet"),
            }
        }
        if self.arith {
            fail!("Sorry, there are legal restrictions on arithmetic coding");
        }
        if self.progressive || self.has_multiple_scans {
            fail!("Requested feature was omitted at compile time");
        }
        // start_input_pass: per_scan_setup
        if self.scan.len() > 1 && self.scan.iter().map(|&c| self.comps[c].h * self.comps[c].v).sum::<usize>() > 10 {
            fail!("Sampling factors too large for interleaved scan");
        }
        // latch_quant_tables
        for &ci in &self.scan {
            let c = &mut self.comps[ci];
            if c.quant.is_some() {
                continue;
            }
            match self.quant.get(c.quant_tbl_no).copied().flatten() {
                Some(q) => c.quant = Some(q),
                None => fail!("Quantization table 0x{:02x} was not defined", c.quant_tbl_no),
            }
        }
        // the entropy decoder's start_pass
        if self.ss != 0 || self.se != 63 || self.ah != 0 || self.al != 0 {
            self.input.warn("Invalid SOS parameters for sequential JPEG".into());
        }
        for &ci in &self.scan {
            let (dc, ac) = (self.comps[ci].dc_tbl_no, self.comps[ci].ac_tbl_no);
            let Some(Some(t)) = self.dc_tables.get(dc) else {
                fail!("Huffman table 0x{dc:02x} was not defined");
            };
            self.dc_derived[dc] = Some(Derived::new(&t.bits, &t.huffval)?);
            let Some(Some(t)) = self.ac_tables.get(ac) else {
                fail!("Huffman table 0x{ac:02x} was not defined");
            };
            self.ac_derived[ac] = Some(Derived::new(&t.bits, &t.huffval)?);
        }
        // the RGBA output (LoadJPG's ri.Malloc takes an int)
        let bytes = self.width as u64 * self.height as u64 * 4;
        if bytes > max_bytes as u64 {
            fail!("JPEG image too large: {}x{}", self.width, self.height);
        }
        // jdcoefct.c writes the scan's k-th component into the frame's k-th
        // component's buffer: undefined unless they are the same size
        for (k, &ci) in self.scan.iter().enumerate() {
            if self.comps[ci].h != self.comps[k].h || self.comps[ci].v != self.comps[k].v {
                fail!("Unsupported JPEG: scan component {k} sampled unlike frame component {k}");
            }
        }
        Ok(())
    }

    // --- the scan (jdcoefct.c's decompress_onepass): every block's IDCT
    // into its component's plane, plane k for the scan's k-th component

    fn decode_scan(&mut self) -> Result<Vec<upsample::Plane>, Error> {
        let mut planes: Vec<upsample::Plane> = self
            .comps
            .iter()
            .map(|c| {
                let stride = c.width_in_blocks * 8;
                upsample::Plane {
                    data: vec![0; stride * c.height_in_blocks * 8],
                    stride,
                    width: c.downsampled_width,
                    height: c.downsampled_height,
                }
            })
            .collect();
        let mults: Vec<[f32; 64]> =
            self.scan.iter().map(|&ci| idct::multipliers(self.comps[ci].quant.as_ref().unwrap())).collect();
        let scan: Vec<Component> = self.scan.iter().map(|&ci| self.comps[ci].clone()).collect();
        // the MCU's blocks: which scan component each belongs to
        let membership: Vec<usize> = if scan.len() == 1 {
            vec![0]
        } else {
            scan.iter().enumerate().flat_map(|(k, c)| std::iter::repeat_n(k, c.h * c.v)).collect()
        };
        let mut entropy = Entropy::new(scan.len(), self.restart_interval);
        let mut blocks = vec![[0i16; 64]; membership.len()];
        let mut mcu = |s: &mut Self, blocks: &mut [[i16; 64]]| -> Result<(), Error> {
            for b in blocks.iter_mut() {
                *b = [0; 64];
            }
            entropy.decode_mcu(&mut s.input, &scan, &membership, &s.dc_derived, &s.ac_derived, blocks)
        };
        if scan.len() == 1 {
            // noninterleaved: one block an MCU, in rows
            let c = &scan[0];
            for by in 0..c.height_in_blocks {
                for bx in 0..c.width_in_blocks {
                    mcu(self, &mut blocks)?;
                    let p = &mut planes[0];
                    idct::idct_float(&blocks[0], &mults[0], &mut p.data, by * 8 * p.stride + bx * 8, p.stride);
                }
            }
        } else {
            let mcus_per_row = self.width.div_ceil(self.max_h * 8);
            let mcu_rows = self.height.div_ceil(self.max_v * 8);
            for my in 0..mcu_rows {
                for mx in 0..mcus_per_row {
                    mcu(self, &mut blocks)?;
                    // the dummy blocks past the component's right and bottom
                    // edges are decoded, not transformed
                    let mut blkn = 0;
                    for (k, c) in scan.iter().enumerate() {
                        let p = &mut planes[k];
                        for yi in 0..c.v {
                            let by = my * c.v + yi;
                            for xi in 0..c.h {
                                let bx = mx * c.h + xi;
                                if bx < c.width_in_blocks && by < c.height_in_blocks {
                                    let at = by * 8 * p.stride + bx * 8;
                                    idct::idct_float(&blocks[blkn + xi], &mults[k], &mut p.data, at, p.stride);
                                }
                            }
                            blkn += c.h;
                        }
                    }
                }
            }
        }
        Ok(planes)
    }

    // --- upsampling and colour conversion (jdsample.c, jdcolor.c)

    fn output(&self, planes: &[upsample::Plane]) -> Vec<u8> {
        let (w, h) = (self.width, self.height);
        let mut rgba = vec![0u8; w * h * 4];
        let mut rows: Vec<Vec<u8>> = planes.iter().map(|p| vec![0; (p.width * 2).max(w) + 8]).collect();
        let cc = upsample::ColorTables::new();
        for (y, out) in rgba.chunks_exact_mut(w * 4).enumerate() {
            for k in 0..planes.len() {
                upsample::row(self.upsample[k], &planes[k], y, w, &mut rows[k]);
            }
            if self.color_space == ColorSpace::Gray {
                for (px, &g) in out.as_chunks_mut::<4>().0.iter_mut().zip(&rows[0]) {
                    px.copy_from_slice(&[g, g, g, 255]);
                }
            } else {
                cc.ycc_rgba(&rows[0][..w], &rows[1][..w], &rows[2][..w], out);
            }
        }
        rgba
    }

    // --- jpeg_finish_decompress: the markers up to EOI

    fn finish(&mut self) -> Result<(), Error> {
        match self.read_markers()? {
            Reached::Eoi => Ok(()),
            Reached::Sos => fail!("Didn't expect more than one scan"),
        }
    }
}
