//! Huffman decoding (jdhuff.c, jdhuff.h): the derived tables with their
//! 8-bit lookahead, the bit buffer as jpeg-6 fills it (25 bits at a time,
//! zeros once the data segment ends, with the "premature end" warning),
//! restarts, and decode_mcu.

use crate::{fail, Component, Error, Input};

const HUFF_LOOKAHEAD: i32 = 8;
/// MIN_GET_BITS: BIT_BUF_SIZE (32) - 7
const MIN_GET_BITS: i32 = 25;

/// jutils.c's jpeg_natural_order, with the 16 extra 63s that catch a run
/// past the end of a corrupt block
const NATURAL_ORDER: [usize; 80] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61,
    54, 47, 55, 62, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
];

/// jpeg_make_d_derived_tbl's d_derived_tbl
pub(crate) struct Derived {
    mincode: [i64; 17],
    /// -1 where there are no codes of that length; [17] is the sentinel
    maxcode: [i64; 18],
    valptr: [i64; 17],
    look_nbits: [u8; 256],
    look_sym: [u8; 256],
    huffval: [u8; 256],
}

impl Derived {
    pub(crate) fn new(bits: &[u8; 17], huffval: &[u8; 256]) -> Result<Derived, Error> {
        // a table with more codes of some length than fit (the C writes past
        // look_nbits, or indexes huffval outside the table)
        let mut code: i64 = 0;
        for (l, &b) in bits.iter().enumerate().skip(1) {
            code += b as i64;
            if code > 1 << l {
                fail!("Unsupported JPEG: Huffman table with more codes than its lengths allow");
            }
            code <<= 1;
        }
        // Figures C.1, C.2: the codes in code-length order
        let mut huffsize = Vec::with_capacity(257);
        for (l, &b) in bits.iter().enumerate().skip(1) {
            for _ in 0..b {
                huffsize.push(l as i64);
            }
        }
        let mut huffcode = vec![0i64; huffsize.len()];
        let mut code: i64 = 0;
        let mut p = 0;
        let mut si = huffsize.first().copied().unwrap_or(0);
        while p < huffsize.len() {
            while p < huffsize.len() && huffsize[p] == si {
                huffcode[p] = code;
                p += 1;
                code += 1;
            }
            code <<= 1;
            si += 1;
        }
        // Figure F.15
        let mut d = Derived {
            mincode: [0; 17],
            maxcode: [0; 18],
            valptr: [0; 17],
            look_nbits: [0; 256],
            look_sym: [0; 256],
            huffval: *huffval,
        };
        let mut p = 0usize;
        for (l, &n) in bits.iter().enumerate().skip(1) {
            let n = n as usize;
            if n != 0 {
                d.valptr[l] = p as i64;
                d.mincode[l] = huffcode[p];
                p += n;
                d.maxcode[l] = huffcode[p - 1];
            } else {
                d.maxcode[l] = -1;
            }
        }
        d.maxcode[17] = 0xFFFFF;
        // the lookahead tables
        let mut p = 0usize;
        for (l, &n) in bits.iter().enumerate().take(HUFF_LOOKAHEAD as usize + 1).skip(1) {
            for _ in 0..n {
                let first = (huffcode[p] << (HUFF_LOOKAHEAD as usize - l)) as usize;
                for e in first..first + (1 << (HUFF_LOOKAHEAD as usize - l)) {
                    d.look_nbits[e] = l as u8;
                    d.look_sym[e] = huffval[p];
                }
                p += 1;
            }
        }
        Ok(d)
    }
}

/// The entropy decoder's state across MCUs (huff_entropy_decoder)
pub(crate) struct Entropy {
    get_buffer: u64,
    bits_left: i32,
    last_dc_val: [i32; 4],
    restarts_to_go: u32,
    restart_interval: u32,
    comps_in_scan: usize,
}

impl Entropy {
    pub(crate) fn new(comps_in_scan: usize, restart_interval: u32) -> Entropy {
        Entropy {
            get_buffer: 0,
            bits_left: 0,
            last_dc_val: [0; 4],
            restarts_to_go: restart_interval,
            restart_interval,
            comps_in_scan,
        }
    }

    /// jpeg_fill_bit_buffer: at least MIN_GET_BITS bits, or up to the next
    /// marker; past it, zeros if `nbits` are needed
    fn fill(&mut self, input: &mut Input, nbits: i32) {
        while self.bits_left < MIN_GET_BITS {
            let mut c;
            if input.unread_marker != 0 {
                if self.bits_left >= nbits {
                    break;
                }
                c = self.no_more_data(input);
            } else {
                c = input.byte();
                if c == 0xFF {
                    loop {
                        c = input.byte();
                        if c != 0xFF {
                            break;
                        }
                    }
                    if c == 0 {
                        c = 0xFF;
                    } else {
                        input.unread_marker = c;
                        if self.bits_left >= nbits {
                            break;
                        }
                        c = self.no_more_data(input);
                    }
                }
            }
            self.get_buffer = (self.get_buffer << 8) | c as u64;
            self.bits_left += 8;
        }
    }

    /// Out of data in this segment: warn, then insert a zero byte (the C
    /// warns once a segment, but only a decode's first warning shows)
    fn no_more_data(&mut self, input: &mut Input) -> u8 {
        input.warn("Corrupt JPEG data: premature end of data segment".into());
        0
    }

    fn check(&mut self, input: &mut Input, nbits: i32) {
        if self.bits_left < nbits {
            self.fill(input, nbits);
        }
    }

    fn get_bits(&mut self, nbits: i32) -> i32 {
        self.bits_left -= nbits;
        ((self.get_buffer >> self.bits_left) as i32) & ((1 << nbits) - 1)
    }

    fn peek_bits(&self, nbits: i32) -> i32 {
        ((self.get_buffer >> (self.bits_left - nbits)) as i32) & ((1 << nbits) - 1)
    }

    /// HUFF_DECODE
    fn decode(&mut self, input: &mut Input, t: &Derived) -> Result<i32, Error> {
        if self.bits_left < HUFF_LOOKAHEAD {
            self.fill(input, 0);
            if self.bits_left < HUFF_LOOKAHEAD {
                return self.slow_decode(input, t, 1);
            }
        }
        let look = self.peek_bits(HUFF_LOOKAHEAD) as usize;
        let nb = t.look_nbits[look];
        if nb != 0 {
            self.bits_left -= nb as i32;
            Ok(t.look_sym[look] as i32)
        } else {
            self.slow_decode(input, t, HUFF_LOOKAHEAD + 1)
        }
    }

    /// jpeg_huff_decode: a code longer than the lookahead, bit by bit
    fn slow_decode(&mut self, input: &mut Input, t: &Derived, min_bits: i32) -> Result<i32, Error> {
        let mut l = min_bits as usize;
        self.check(input, l as i32);
        let mut code = self.get_bits(l as i32) as i64;
        while code > t.maxcode[l] {
            code <<= 1;
            self.check(input, 1);
            code |= self.get_bits(1) as i64;
            l += 1;
        }
        if l > 16 {
            input.warn("Corrupt JPEG data: bad Huffman code".into());
            return Ok(0);
        }
        // in range for the tables Derived::new accepts
        match t.huffval.get((t.valptr[l] + (code - t.mincode[l])) as usize) {
            Some(&v) => Ok(v as i32),
            None => fail!("Unsupported JPEG: bad Huffman table"),
        }
    }

    /// process_restart
    fn process_restart(&mut self, input: &mut Input) {
        input.discard((self.bits_left / 8) as u32);
        self.bits_left = 0;
        input.read_restart_marker();
        self.last_dc_val[..self.comps_in_scan].fill(0);
        self.restarts_to_go = self.restart_interval;
    }

    /// decode_mcu: the MCU's blocks, coefficients in natural order (the
    /// blocks come in zeroed)
    pub(crate) fn decode_mcu(
        &mut self,
        input: &mut Input,
        scan: &[Component],
        membership: &[usize],
        dc_tables: &[Option<Derived>; 4],
        ac_tables: &[Option<Derived>; 4],
        blocks: &mut [[i16; 64]],
    ) -> Result<(), Error> {
        if self.restart_interval != 0 && self.restarts_to_go == 0 {
            self.process_restart(input);
        }
        for (block, &ci) in blocks.iter_mut().zip(membership) {
            let c = &scan[ci];
            // start() built the tables every scan component names
            let (Some(dc), Some(ac)) = (&dc_tables[c.dc_tbl_no], &ac_tables[c.ac_tbl_no]) else {
                fail!("Huffman table missing");
            };
            // the DC coefficient's difference
            let mut s = self.decode(input, dc)?;
            if s != 0 {
                if s > 15 {
                    fail!("Unsupported JPEG: DC difference category {s}");
                }
                self.check(input, s);
                let r = self.get_bits(s);
                s = extend(r, s);
            }
            s = self.last_dc_val[ci].wrapping_add(s);
            self.last_dc_val[ci] = s;
            block[0] = s as i16;
            // the AC coefficients
            let mut k = 1;
            while k < 64 {
                let rs = self.decode(input, ac)?;
                let r = (rs >> 4) as usize;
                let s = rs & 15;
                if s != 0 {
                    k += r;
                    self.check(input, s);
                    let v = self.get_bits(s);
                    block[NATURAL_ORDER[k]] = extend(v, s) as i16;
                } else {
                    if r != 15 {
                        break;
                    }
                    k += 15;
                }
                k += 1;
            }
        }
        self.restarts_to_go = self.restarts_to_go.wrapping_sub(1);
        Ok(())
    }
}

/// HUFF_EXTEND: the s-bit value x as a signed coefficient (s in 1..=15)
fn extend(x: i32, s: i32) -> i32 {
    if x < 1 << (s - 1) {
        x + ((-1) << s) + 1
    } else {
        x
    }
}
