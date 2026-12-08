//! Step 5's decision rule: a pure-Rust JPEG crate may replace jpeg-6 only
//! if it decodes every JPEG the game ships to the same pixels as jpeg-6
//! does here (float IDCT, this tree's fancy upsampling and YCbCr to RGB).
//! This decodes each through the oracle (LoadJPG) and through jpeg-decoder
//! and zune-jpeg, and prints per crate: files compared, files exact, the
//! largest difference in a channel, and how many pixels differ.
//! Informational (it asserts nothing about the crates):
//!   cargo test -p q3jpeg --test crate_compare -- --ignored --nocapture

mod common;
use common::*;
use q3ref_jpeg::jt_dparams;

#[derive(Default)]
struct Stats {
    files: usize,
    exact: usize,
    failed: usize,
    max_diff: u8,
    pixels: u64,
    differing: u64,
}

impl Stats {
    fn add(&mut self, want: &[u8], comps: usize, got: Option<Vec<u8>>, got_comps: usize) {
        self.files += 1;
        let Some(got) = got else {
            self.failed += 1;
            return;
        };
        let n = want.len() / comps;
        if got.len() != n * got_comps {
            self.failed += 1;
            return;
        }
        let ch = comps.min(3).min(got_comps);
        let mut exact = true;
        for i in 0..n {
            let mut d = 0u8;
            for c in 0..ch {
                d = d.max(want[i * comps + c].abs_diff(got[i * got_comps + c]));
            }
            if d > 0 {
                exact = false;
                self.differing += 1;
                self.max_diff = self.max_diff.max(d);
            }
        }
        self.pixels += n as u64;
        if exact {
            self.exact += 1;
        }
    }

    fn line(&self, name: &str) -> String {
        format!(
            "| {name} | {} | {} | {} | {} | {} of {} |",
            self.files, self.exact, self.failed, self.max_diff, self.differing, self.pixels
        )
    }
}

#[test]
#[ignore]
fn crates_against_jpeg6() {
    let Some(files) = game_jpegs() else { return };
    let mut jd = Stats::default();
    let mut zj = Stats::default();
    let mut gray = 0;
    for (_name, data) in &files {
        let r = decode(Side::Ref, data, &jt_dparams::default());
        assert_eq!(r.error, 0, "the oracle failed: {}", r.log);
        let comps = r.dims.2 as usize;
        if comps == 1 {
            gray += 1;
        }

        let mut dec = jpeg_decoder::Decoder::new(&data[..]);
        let out = dec.decode().ok();
        let jcomps = match dec.info().map(|i| i.pixel_format) {
            Some(jpeg_decoder::PixelFormat::L8) => 1,
            Some(jpeg_decoder::PixelFormat::RGB24) => 3,
            Some(jpeg_decoder::PixelFormat::CMYK32) => 4,
            _ => 0,
        };
        jd.add(&r.pic, comps, out, jcomps);

        use zune_core::colorspace::ColorSpace;
        use zune_core::options::DecoderOptions;
        let cs = if comps == 1 { ColorSpace::Luma } else { ColorSpace::RGB };
        let opts = DecoderOptions::default().jpeg_set_out_colorspace(cs);
        let mut z = zune_jpeg::JpegDecoder::new_with_options(&data[..], opts);
        let out = z.decode().ok();
        zj.add(&r.pic, comps, out, if comps == 1 { 1 } else { 3 });
    }
    println!("{} JPEGs ({gray} grayscale)", files.len());
    println!("| crate | files | exact | failed | max channel diff | differing pixels |");
    println!("{}", jd.line("jpeg-decoder 0.3"));
    println!("{}", zj.line("zune-jpeg 0.4"));
}
