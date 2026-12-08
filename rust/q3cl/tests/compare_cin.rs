//! cl_cin.c against the C: the RLL sound decoders, the YUV tables, the
//! codebook decoder (every half/smoothed/samplesPerPixel branch), the quad
//! layout (readQuadInfo/setupQuad), motion-compensation tables, VQ frame
//! decoding (blitVQQuad32fs on frames from a small RoQ encoder below), and
//! whole playbacks of generated RoQ files through the file system
//! (CIN_PlayCinematic/RunCinematic/DrawCinematic/UploadCinematic/Stop...,
//! one or two videos, looping, hold, packets, codebook changes, sound),
//! plus the start of idlogo.RoQ from pak0.pk3 when it is installed.
//!
//! Both sides' state is reached through one `Side` (the port's statics,
//! the oracle's accessors in q3ref-client/src/cl_cin_ref.c). Pointers into
//! `cin.linbuf` are compared as offsets from it.
//!
//! What the generators avoid, because the C is undefined there (see
//! cl_cin.rs): motion compensation on odd frames (the C reads ~4 GB past
//! linbuf on x86-64) and on even frames whose offset leaves linbuf; frames
//! or codebooks past the end of `cin.file`; sound chunks larger than
//! `sbuf`. RunCinematic's return value is not compared on the call that
//! ends a video (the C returns `cinTable[-1].status` then); the handle's
//! status is.
//!
//! The S_RawSamples effect of sound chunks is not compared: the sound
//! system is not started in the tests (snd_dma_ref.c has no accessor for
//! s_soundStarted); the decoders it is fed from are compared directly.
#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

mod common;

use std::ffi::{c_char, c_int, c_long, c_short, c_uint, CString};
use std::io::{Read, Seek, SeekFrom};
use std::mem::{offset_of, size_of};
use std::path::{Path, PathBuf};
use std::ptr::{addr_of, addr_of_mut};
use std::sync::{MutexGuard, Once};

use common::*;
use proptest::prelude::*;
use q3cl::cl_cin as port;

extern "C" {
    fn ref_cin_state() -> *mut cinematics_t;
    fn ref_cin_table() -> *mut cin_cache;
    fn ref_cin_currentHandle() -> *mut c_int;
    fn ref_cin_CL_handle() -> *mut c_int;
    fn ref_cin_yuv_tab(which: c_int) -> *mut c_long;
    fn ref_cin_vq(which: c_int) -> *mut u16;
    fn ref_cin_sizes(out: *mut c_long);
    fn ref_cin_RllSetupTable();
    fn ref_cin_blitVQQuad32fs(status: *mut *mut u8, data: *mut u8);
    fn ref_cin_ROQ_GenYUVTables();
    fn ref_cin_yuv_to_rgb(y: c_long, u: c_long, v: c_long) -> u16;
    fn ref_cin_yuv_to_rgb24(y: c_long, u: c_long, v: c_long) -> c_uint;
    fn ref_cin_decodeCodeBook(input: *mut u8, roq_flags: u16);
    fn ref_cin_setupQuad(xOff: c_long, yOff: c_long);
    fn ref_cin_readQuadInfo(qData: *mut u8);
    fn ref_cin_RoQPrepMcomp(xoff: c_long, yoff: c_long);
    fn ref_cin_initRoQ();

    fn ref_RllDecodeMonoToMono(from: *mut u8, to: *mut c_short, size: c_uint, s: c_char, flag: u16) -> c_long;
    fn ref_RllDecodeMonoToStereo(from: *mut u8, to: *mut c_short, size: c_uint, s: c_char, flag: u16) -> c_long;
    fn ref_RllDecodeStereoToStereo(from: *mut u8, to: *mut c_short, size: c_uint, s: c_char, flag: u16) -> c_long;
    fn ref_RllDecodeStereoToMono(from: *mut u8, to: *mut c_short, size: c_uint, s: c_char, flag: u16) -> c_long;

    fn ref_CIN_PlayCinematic(arg: *const c_char, x: c_int, y: c_int, w: c_int, h: c_int, bits: c_int) -> c_int;
    fn ref_CIN_RunCinematic(handle: c_int) -> e_status;
    fn ref_CIN_StopCinematic(handle: c_int) -> e_status;
    fn ref_CIN_DrawCinematic(handle: c_int);
    fn ref_CIN_UploadCinematic(handle: c_int);
    fn ref_CIN_SetExtents(handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int);
    fn ref_CIN_SetLooping(handle: c_int, loop_: qboolean);
    fn ref_CIN_CloseAllVideos();
    fn ref_CL_PlayCinematic_f();
    fn ref_SCR_RunCinematic();
    fn ref_SCR_DrawCinematic();
    fn ref_SCR_StopCinematic();

    static mut ref_cls: clientStatic_t;
    static mut ref_cl_inGameVideo: *mut cvar_t;
    static mut ref_s_rawend: c_int;

    static mut com_timescale: *mut cvar_t;
    static mut com_cl_running: *mut cvar_t;
    fn FS_InitFilesystem();
    fn FS_FCloseFile(f: fileHandle_t);
    fn Cmd_TokenizeString(text: *const c_char);
    fn Cvar_VariableString(name: *const c_char) -> *mut c_char;
}

const LINBUF: usize = 512 * 512 * 4 * 2;
const QSTATUS: usize = 32768;

// ---------------------------------------------------------------------------
// the two sides

type Rll = unsafe extern "C" fn(*mut u8, *mut c_short, c_uint, c_char, u16) -> c_long;

struct Side {
    cin: *mut cinematics_t,
    table: *mut cin_cache,
    cur: *mut c_int,
    cl_handle: *mut c_int,
    vq: [*mut u16; 3],
    tabs: [*mut c_long; 5],
    cls: *mut clientStatic_t,
    s_rawend: *mut c_int,

    rll: [Rll; 4],
    rll_setup: unsafe fn(),
    gen_yuv: unsafe fn(),
    yuv_to_rgb: unsafe fn(c_long, c_long, c_long) -> u16,
    yuv_to_rgb24: unsafe fn(c_long, c_long, c_long) -> c_uint,
    decode_book: unsafe fn(*mut u8, u16),
    read_quad_info: unsafe fn(*mut u8),
    setup_quad: unsafe fn(c_long, c_long),
    prep_mcomp: unsafe fn(c_long, c_long),
    init_roq: unsafe fn(),
    blit: unsafe fn(*mut *mut u8, *mut u8),

    play: unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, c_int, c_int) -> c_int,
    run: unsafe extern "C" fn(c_int) -> e_status,
    stop: unsafe extern "C" fn(c_int) -> e_status,
    draw: unsafe extern "C" fn(c_int),
    upload: unsafe extern "C" fn(c_int),
    set_extents: unsafe extern "C" fn(c_int, c_int, c_int, c_int, c_int),
    set_looping: unsafe extern "C" fn(c_int, qboolean),
    close_all: unsafe extern "C" fn(),
    play_f: unsafe extern "C" fn(),
    scr_run: unsafe extern "C" fn(),
    scr_draw: unsafe extern "C" fn(),
    scr_stop: unsafe extern "C" fn(),
}

unsafe fn port_side() -> Side {
    Side {
        cin: addr_of_mut!(port::cin),
        table: addr_of_mut!(port::cinTable) as *mut cin_cache,
        cur: addr_of_mut!(port::currentHandle),
        cl_handle: addr_of_mut!(port::CL_handle),
        vq: [
            addr_of_mut!(port::vq2) as *mut u16,
            addr_of_mut!(port::vq4) as *mut u16,
            addr_of_mut!(port::vq8) as *mut u16,
        ],
        tabs: [
            addr_of_mut!(port::ROQ_YY_tab) as *mut c_long,
            addr_of_mut!(port::ROQ_UB_tab) as *mut c_long,
            addr_of_mut!(port::ROQ_UG_tab) as *mut c_long,
            addr_of_mut!(port::ROQ_VG_tab) as *mut c_long,
            addr_of_mut!(port::ROQ_VR_tab) as *mut c_long,
        ],
        cls: addr_of_mut!(q3cl::cl_main::cls),
        s_rawend: addr_of_mut!(q3cl::snd_dma::s_rawend),
        rll: [
            port::RllDecodeMonoToMono,
            port::RllDecodeMonoToStereo,
            port::RllDecodeStereoToStereo,
            port::RllDecodeStereoToMono,
        ],
        rll_setup: port::RllSetupTable,
        gen_yuv: port::ROQ_GenYUVTables,
        yuv_to_rgb: port::yuv_to_rgb,
        yuv_to_rgb24: port::yuv_to_rgb24,
        decode_book: port::decodeCodeBook,
        read_quad_info: port::readQuadInfo,
        setup_quad: port::setupQuad,
        prep_mcomp: port::RoQPrepMcomp,
        init_roq: port::initRoQ,
        blit: port::blitVQQuad32fs,
        play: port::CIN_PlayCinematic,
        run: port::CIN_RunCinematic,
        stop: port::CIN_StopCinematic,
        draw: port::CIN_DrawCinematic,
        upload: port::CIN_UploadCinematic,
        set_extents: port::CIN_SetExtents,
        set_looping: port::CIN_SetLooping,
        close_all: port::CIN_CloseAllVideos,
        play_f: port::CL_PlayCinematic_f,
        scr_run: port::SCR_RunCinematic,
        scr_draw: port::SCR_DrawCinematic,
        scr_stop: port::SCR_StopCinematic,
    }
}

unsafe fn ref_side() -> Side {
    Side {
        cin: ref_cin_state(),
        table: ref_cin_table(),
        cur: ref_cin_currentHandle(),
        cl_handle: ref_cin_CL_handle(),
        vq: [ref_cin_vq(2), ref_cin_vq(4), ref_cin_vq(8)],
        tabs: [ref_cin_yuv_tab(0), ref_cin_yuv_tab(1), ref_cin_yuv_tab(2), ref_cin_yuv_tab(3), ref_cin_yuv_tab(4)],
        cls: addr_of_mut!(ref_cls),
        s_rawend: addr_of_mut!(ref_s_rawend),
        rll: [
            ref_RllDecodeMonoToMono,
            ref_RllDecodeMonoToStereo,
            ref_RllDecodeStereoToStereo,
            ref_RllDecodeStereoToMono,
        ],
        rll_setup: || unsafe { ref_cin_RllSetupTable() },
        gen_yuv: || unsafe { ref_cin_ROQ_GenYUVTables() },
        yuv_to_rgb: |y, u, v| unsafe { ref_cin_yuv_to_rgb(y, u, v) },
        yuv_to_rgb24: |y, u, v| unsafe { ref_cin_yuv_to_rgb24(y, u, v) },
        decode_book: |p, f| unsafe { ref_cin_decodeCodeBook(p, f) },
        read_quad_info: |p| unsafe { ref_cin_readQuadInfo(p) },
        setup_quad: |x, y| unsafe { ref_cin_setupQuad(x, y) },
        prep_mcomp: |x, y| unsafe { ref_cin_RoQPrepMcomp(x, y) },
        init_roq: || unsafe { ref_cin_initRoQ() },
        blit: |s, d| unsafe { ref_cin_blitVQQuad32fs(s, d) },
        play: ref_CIN_PlayCinematic,
        run: ref_CIN_RunCinematic,
        stop: ref_CIN_StopCinematic,
        draw: ref_CIN_DrawCinematic,
        upload: ref_CIN_UploadCinematic,
        set_extents: ref_CIN_SetExtents,
        set_looping: ref_CIN_SetLooping,
        close_all: ref_CIN_CloseAllVideos,
        play_f: ref_CL_PlayCinematic_f,
        scr_run: ref_SCR_RunCinematic,
        scr_draw: ref_SCR_DrawCinematic,
        scr_stop: ref_SCR_StopCinematic,
    }
}

unsafe fn sides() -> [Side; 2] {
    [port_side(), ref_side()]
}

impl Side {
    unsafe fn c(&self) -> &mut cinematics_t {
        &mut *self.cin
    }
    unsafe fn t(&self, h: usize) -> &mut cin_cache {
        &mut *self.table.add(h)
    }
    unsafe fn vq(&self, i: usize) -> &mut [u16] {
        let n = [256 * 16 * 4, 256 * 64 * 4, 256 * 256 * 4][i];
        std::slice::from_raw_parts_mut(self.vq[i], n)
    }
    unsafe fn tab(&self, i: usize) -> &[c_long] {
        std::slice::from_raw_parts(self.tabs[i], 256)
    }
    /// A pointer as an offset from this side's linbuf
    unsafe fn rel(&self, p: *const u8) -> String {
        if p.is_null() {
            "NULL".into()
        } else {
            format!("{}", p as isize - addr_of!((*self.cin).linbuf) as isize)
        }
    }

    /// Back to the start state: cin, cinTable, the handles, the tables
    /// zeroed. Files a test left open are closed first.
    unsafe fn reset(&self) {
        for h in 0..16 {
            let t = self.t(h);
            if t.iFile != 0 {
                FS_FCloseFile(t.iFile);
            }
        }
        std::ptr::write_bytes(self.cin, 0, 1);
        std::ptr::write_bytes(self.table, 0, 16);
        *self.cur = -1;
        *self.cl_handle = -1;
        for i in 0..3 {
            self.vq(i).fill(0);
        }
        for i in 0..5 {
            std::ptr::write_bytes(self.tabs[i], 0, 256);
        }
        *self.s_rawend = 0;
        (*self.cls).state = CA_DISCONNECTED;
        (*self.cls).glconfig.vidWidth = 640;
        (*self.cls).glconfig.vidHeight = 480;
    }

    /// cinTable[h], pointers as linbuf offsets
    unsafe fn view_cache(&self, h: usize) -> String {
        let t = self.t(h);
        format!(
            "[{h}] {:?} W={} H={} at=({},{},{},{}) loop={} hold={} dirty={} alter={} silent={} shader={} \
             iFile={} status={} start={} last={} tfps={} played={} size={} fsize={} onQuad={} numQuads={} \
             spl={} id={:#x} delta={} vq=({},{},{},{}) spp={} gray={} xs={} ys={} max={} min={} half={} \
             smooth={} inMem={} nb0={} flags={} f0={} f1={} t={:?} fps={} walls={} buf={} draw=({},{})\n",
            cstr(t.fileName.as_ptr()),
            t.CIN_WIDTH,
            t.CIN_HEIGHT,
            t.xpos,
            t.ypos,
            t.width,
            t.height,
            t.looping,
            t.holdAtEnd,
            t.dirty,
            t.alterGameState,
            t.silent,
            t.shader,
            t.iFile,
            t.status,
            t.startTime,
            t.lastTime,
            t.tfps,
            t.RoQPlayed,
            t.ROQSize,
            t.RoQFrameSize,
            t.onQuad,
            t.numQuads,
            t.samplesPerLine,
            t.roq_id,
            t.screenDelta,
            t.VQ0.is_some(),
            t.VQ1.is_some(),
            t.VQNormal.is_some(),
            t.VQBuffer.is_some(),
            t.samplesPerPixel,
            t.gray.is_null(),
            t.xsize,
            t.ysize,
            t.maxsize,
            t.minsize,
            t.half,
            t.smootheddouble,
            t.inMemory,
            t.normalBuffer0,
            t.roq_flags,
            t.roqF0,
            t.roqF1,
            t.t,
            t.roqFPS,
            t.playonwalls,
            self.rel(t.buf),
            t.drawX,
            t.drawY,
        )
    }

    /// cin: the first `lin` bytes of linbuf and the rest by hash, the
    /// first `qn` qStatus entries of each row as linbuf offsets (by hash)
    unsafe fn view_cin(&self, lin: usize, qn: usize) -> String {
        let c = self.c();
        let base = addr_of!(c.linbuf) as i64;
        let mut qs = Fnv::new();
        for row in 0..2 {
            for &p in &c.qStatus[row][..qn.min(QSTATUS)] {
                let r = if p.is_null() { i64::MIN } else { p as i64 - base };
                qs.bytes(&r.to_le_bytes());
            }
        }
        format!(
            "cin: linbuf={:016x} file={:016x} sqr={:016x} mcomp={:016x} qStatus={:016x} old=({},{},{},{}) cur={}\n",
            fnv(&c.linbuf[..lin.min(LINBUF)]),
            fnv(&c.file),
            fnv(bytes_of(&c.sqrTable)),
            fnv(bytes_of(&c.mcomp)),
            qs.0,
            c.oldXOff,
            c.oldYOff,
            c.oldysize,
            c.oldxsize,
            c.currentHandle,
        )
    }

    /// The whole observable state, for the playback comparisons
    unsafe fn view(&self, handles: &[c_int], lin: usize) -> String {
        let mut s = String::new();
        for &h in handles {
            if (0..16).contains(&h) {
                s += &self.view_cache(h as usize);
            }
        }
        // setupQuad fills about lin/100 entries (20 per 16x16 block, then 64 NULLs)
        s += &self.view_cin(lin, lin * 5 / 512 + 64);
        s += &format!(
            "currentHandle={} CL_handle={} cls.state={} s_rawend={} nextmap={:?}\n",
            *self.cur,
            *self.cl_handle,
            (*self.cls).state,
            *self.s_rawend,
            cstr(Cvar_VariableString(c"nextmap".as_ptr())),
        );
        s
    }
}

// ---------------------------------------------------------------------------
// small helpers

struct Fnv(u64);
impl Fnv {
    fn new() -> Self {
        Fnv(0xcbf29ce484222325)
    }
    fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0 ^ x as u64).wrapping_mul(0x100000001b3);
        }
    }
}
fn fnv(b: &[u8]) -> u64 {
    let mut f = Fnv::new();
    f.bytes(b);
    f.0
}

/// xorshift64*, for bulk test data from one generated seed
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9e3779b97f4a7c15 | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545f4914f6cdd1d)
    }
    fn byte(&mut self) -> u8 {
        (self.next() >> 56) as u8
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.byte()).collect()
    }
    fn below(&mut self, n: u32) -> u32 {
        ((self.next() >> 32) % n as u64) as u32
    }
}

/// The test lock and setup, plus what cl_cin needs that the common setup
/// does not do: com_timescale, com_cl_running (Con_Close), cl_inGameVideo
/// on both sides, and one file system (rust/qcommon's, shared by both
/// sides) on a scratch tree.
fn cin_setup() -> MutexGuard<'static, ()> {
    static FS: Once = Once::new();
    let g = setup();
    FS.call_once(|| unsafe {
        com_timescale = Cvar_Get(c"timescale".as_ptr(), c"1".as_ptr(), 0);
        com_cl_running = Cvar_Get(c"cl_running".as_ptr(), c"0".as_ptr(), 0);
        let v = Cvar_Get(c"r_inGameVideo".as_ptr(), c"1".as_ptr(), 0);
        q3cl::cl_main::cl_inGameVideo = v;
        ref_cl_inGameVideo = v;
        Cvar_Get(c"nextmap".as_ptr(), c"".as_ptr(), 0);

        let r = fs_root();
        let _ = std::fs::remove_dir_all(&r);
        put(&r, "baseq3/default.cfg", b"// default\n");
        put(&r, "baseq3/productid.txt", &product_id());
        set_cvar("fs_basepath", &r.display().to_string());
        set_cvar("fs_homepath", &r.display().to_string());
        FS_InitFilesystem();
        q3cl::shared::glConfig.maxTextureSize = 2048;
        q3cl::shared::glConfig.hardwareType = 0;
    });
    take_log();
    g
}

fn fs_root() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("q3cin-{}", std::process::id()))
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, data).unwrap();
}

/// productid.txt as the game ships it (the file system goes into demo mode
/// without it); as rust/qcommon/tests/common makes it
fn product_id() -> Vec<u8> {
    const SCRAMBLED: [u8; 152] = [
        220, 129, 255, 108, 244, 163, 171, 55, 133, 65, 199, 36, 140, 222, 53, 99, 65, 171, 175, 232, 236, 193, 210,
        250, 169, 104, 231, 231, 21, 201, 170, 208, 135, 175, 130, 136, 85, 215, 71, 23, 96, 32, 96, 83, 44, 240,
        219, 138, 184, 215, 73, 27, 196, 247, 55, 139, 148, 68, 78, 203, 213, 238, 139, 23, 45, 205, 118, 186, 236,
        230, 231, 107, 212, 1, 10, 98, 30, 20, 116, 180, 216, 248, 166, 35, 45, 22, 215, 229, 35, 116, 250, 167, 117,
        3, 57, 55, 201, 229, 218, 222, 128, 12, 141, 149, 32, 110, 168, 215, 184, 53, 31, 147, 62, 12, 138, 67, 132,
        54, 125, 6, 221, 148, 140, 4, 21, 44, 198, 3, 126, 12, 100, 236, 61, 42, 44, 251, 15, 135, 14, 134, 89, 92,
        177, 246, 152, 106, 124, 78, 118, 80, 28, 42,
    ];
    let mut seed: i32 = 5000;
    SCRAMBLED
        .iter()
        .map(|&b| {
            let c = b ^ (seed & 255) as u8;
            seed = seed.wrapping_mul(69069).wrapping_add(1);
            c
        })
        .collect()
}

/// The size of a codebook chunk for these flags (decodeCodeBook reads 6
/// bytes per 2x2 cell and 2 per 4x4)
fn book_size(flags: u16) -> usize {
    let (two, four) = if flags == 0 {
        (256, 256)
    } else {
        let t = (flags >> 8) as usize;
        (if t == 0 { 256 } else { t }, (flags & 0xff) as usize)
    };
    two * 6 + four * 2 * 2
}

// ---------------------------------------------------------------------------
// a small RoQ encoder

/// One 8x8 cell of a VQ frame: kind (0 skip, 1 motion, 2 vq, 3 split),
/// its byte, and the four 4x4 sub-cells of a split (kind, bytes): 0 skip,
/// 1 motion, 2 4x4 vq, 3 four 2x2 vq.
type CellGen = (u8, u8, [(u8, [u8; 4]); 4]);

/// The frame's bytes as blitVQQuad32fs reads them: a 16-bit word of eight
/// 2-bit codes (top bits first), then the codes' argument bytes, and so on.
/// Motion codes become skips when `motion` is false.
fn encode_frame(cells: &[CellGen], motion: bool) -> Vec<u8> {
    let fix = |k: u8| if k == 1 && !motion { 0 } else { k };
    let mut events: Vec<(u8, Vec<u8>)> = Vec::new();
    for &(k, b, subs) in cells {
        let k = fix(k);
        match k {
            0 => events.push((0, vec![])),
            1 | 2 => events.push((k, vec![b])),
            _ => {
                events.push((3, vec![]));
                for (sk, sb) in subs {
                    let sk = fix(sk);
                    match sk {
                        0 => events.push((0, vec![])),
                        1 | 2 => events.push((sk, vec![sb[0]])),
                        _ => events.push((3, sb.to_vec())),
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    for group in events.chunks(8) {
        let mut word: u16 = 0;
        for (i, (k, _)) in group.iter().enumerate() {
            word |= (*k as u16) << (14 - 2 * i);
        }
        out.extend_from_slice(&word.to_le_bytes());
        for (_, args) in group {
            out.extend_from_slice(args);
        }
    }
    out
}

/// Random cells from a seed, for the playback videos
fn seeded_cells(seed: u64, n: usize) -> Vec<CellGen> {
    let mut r = Rng::new(seed);
    let kind = |r: &mut Rng| match r.below(10) {
        0..=2 => 0,
        3..=4 => 1,
        5..=6 => 2,
        _ => 3,
    };
    (0..n)
        .map(|_| {
            let k = kind(&mut r);
            let b = r.byte();
            let subs = [0; 4].map(|_| (kind(&mut r), [r.byte(), r.byte(), r.byte(), r.byte()]));
            (k, b, subs)
        })
        .collect()
}

/// Whether every motion vector of an even frame (normalBuffer0 =
/// screenDelta, buffer 0) reads inside linbuf, as RoQPrepMcomp makes them
/// for samplesPerPixel 4
fn motion_ok(w: u16, h: u16, f0: i8, f1: i8) -> bool {
    let spl = w as i64 * 4;
    let delta = h as i64 * spl;
    let (mut i, mut j) = (spl, 4i64);
    if w as u32 == h as u32 * 4 {
        i *= 2;
        j *= 2;
    }
    (0..16i64).all(|x| {
        (0..16i64).all(|y| {
            let m = delta - ((y + f1 as i64 - 8) * i + (x + f0 as i64 - 8) * j);
            m >= 0 && m + delta <= LINBUF as i64
        })
    })
}

fn chunk(out: &mut Vec<u8>, id: u16, flags: u16, data: &[u8]) {
    let n = data.len() as u32;
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&[n as u8, (n >> 8) as u8, (n >> 16) as u8, 0]);
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(data);
}

#[derive(Debug, Clone)]
enum Ev {
    Vq { seed: u64, f0: i8, f1: i8 },
    Sound { stereo: bool, flags: u16, seed: u64, len: u16 },
    Book { flags: u16, seed: u64 },
    Hang,
    Jpeg(u8),
    Packet(Vec<Ev>),
    Unknown,
    Restart,
}

#[derive(Debug, Clone)]
struct Video {
    w: u16,
    h: u16,
    fps: u16,
    lead_sound: Option<(bool, u16, u64, u16)>,
    events: Vec<Ev>,
    bits: c_int,
    at: (i16, i16, i16, i16),
    /// play it as "video/tN.roq" rather than "tN.roq"
    slash: bool,
    /// the first two bytes are not 0x1084 / there is no file
    bad_id: bool,
    missing: bool,
}

/// Encodes one event; `vqs` counts the VQ frames so far (odd ones get no
/// motion)
fn encode_ev(out: &mut Vec<u8>, ev: &Ev, w: u16, h: u16, vqs: &mut usize) {
    match ev {
        Ev::Vq { seed, f0, f1 } => {
            let motion = *vqs % 2 == 0 && motion_ok(w, h, *f0, *f1);
            let cells = seeded_cells(*seed, (w as usize / 8) * (h as usize / 8));
            let flags = ((*f0 as u8 as u16) << 8) | (*f1 as u8 as u16);
            chunk(out, 0x1011, flags, &encode_frame(&cells, motion));
            *vqs += 1;
        }
        Ev::Sound { stereo, flags, seed, len } => {
            let data = Rng::new(*seed).bytes(*len as usize);
            chunk(out, if *stereo { 0x1021 } else { 0x1020 }, *flags, &data);
        }
        Ev::Book { flags, seed } => {
            let data = Rng::new(*seed).bytes(book_size(*flags));
            chunk(out, 0x1002, *flags, &data);
        }
        Ev::Hang => chunk(out, 0x1013, 0, &[]),
        Ev::Jpeg(n) => chunk(out, 0x1012, 0, &vec![0x5a; *n as usize]),
        Ev::Packet(evs) => {
            let mut inner = Vec::new();
            for e in evs {
                encode_ev(&mut inner, e, w, h, vqs);
            }
            chunk(out, 0x1030, evs.len() as u16, &inner);
        }
        Ev::Unknown => chunk(out, 0x1050, 0, &[1, 2, 3, 4]),
        Ev::Restart => chunk(out, 0x1084, 0, &[]),
    }
}

fn encode_video(v: &Video) -> Vec<u8> {
    let mut out = vec![0x84, 0x10, 0xff, 0xff, 0xff, 0xff];
    if v.bad_id {
        out[0] = 0x85;
    }
    out.extend_from_slice(&v.fps.to_le_bytes());
    if let Some((stereo, flags, seed, len)) = v.lead_sound {
        encode_ev(&mut out, &Ev::Sound { stereo, flags, seed, len }, v.w, v.h, &mut 0);
    }
    let mut info = Vec::new();
    for x in [v.w, v.h, 8, 4] {
        info.extend_from_slice(&x.to_le_bytes());
    }
    chunk(&mut out, 0x1001, 0, &info);
    encode_ev(&mut out, &Ev::Book { flags: 0, seed: v.w as u64 * 31 + v.h as u64 }, v.w, v.h, &mut 0);
    let mut vqs = 0;
    for e in &v.events {
        encode_ev(&mut out, e, v.w, v.h, &mut vqs);
    }
    // the last chunk is not always played (RoQPlayed starts at 24)
    chunk(&mut out, 0x1012, 0, &[0; 16]);
    out
}

// ---------------------------------------------------------------------------
// strategies

fn ev_leaf() -> impl Strategy<Value = Ev> {
    prop_oneof![
        8 => (any::<u64>(), -4i8..=4, -4i8..=4).prop_map(|(seed, f0, f1)| Ev::Vq { seed, f0, f1 }),
        3 => (any::<bool>(), any::<u16>(), any::<u64>(), 0u16..1200)
            .prop_map(|(stereo, flags, seed, len)| Ev::Sound { stereo, flags, seed, len }),
        1 => (any::<u16>(), any::<u64>()).prop_map(|(flags, seed)| Ev::Book { flags, seed }),
        1 => Just(Ev::Hang),
        1 => (0u8..40).prop_map(Ev::Jpeg),
    ]
}

fn ev() -> impl Strategy<Value = Ev> {
    prop_oneof![
        20 => ev_leaf(),
        2 => prop::collection::vec(ev_leaf(), 1..=3).prop_map(Ev::Packet),
        1 => Just(Ev::Unknown),
        1 => Just(Ev::Restart),
    ]
}

fn dims() -> impl Strategy<Value = (u16, u16)> {
    prop_oneof![
        12 => (2u16..=12, 2u16..=10).prop_map(|(a, b)| (a * 8, b * 8)),
        1 => prop::sample::select(vec![(512u16, 256u16), (512, 512), (320, 200), (256, 256), (64, 16)]),
    ]
}

fn video() -> impl Strategy<Value = Video> {
    (
        dims(),
        prop_oneof![Just(0u16), 1u16..=60],
        prop::option::weighted(0.3, (any::<bool>(), any::<u16>(), any::<u64>(), 0u16..1500)),
        prop::collection::vec(ev(), 0..14),
        0..32 as c_int,
        (-50i16..700, -50i16..500, 0i16..700, 0i16..500),
        any::<bool>(),
        prop::bool::weighted(0.05),
        prop::bool::weighted(0.05),
    )
        .prop_map(|((w, h), fps, lead_sound, events, bits, at, slash, bad_id, missing)| Video {
            w,
            h,
            fps,
            lead_sound,
            events,
            bits,
            at,
            slash,
            bad_id,
            missing,
        })
}

#[derive(Debug, Clone)]
enum Op {
    Run(usize, u16),
    Draw(usize),
    Upload(usize),
    Loop(usize, bool),
    Extents(usize, i16, i16, i16, i16),
    Stop(usize),
    CloseAll,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        12 => (0usize..2, prop_oneof![4 => 0u16..80, 1 => 80u16..400]).prop_map(|(v, dt)| Op::Run(v, dt)),
        4 => (0usize..2).prop_map(Op::Draw),
        3 => (0usize..2).prop_map(Op::Upload),
        1 => (0usize..2, any::<bool>()).prop_map(|(v, l)| Op::Loop(v, l)),
        1 => (0usize..2, -10i16..640, -10i16..480, 0i16..640, 0i16..480)
            .prop_map(|(v, x, y, w, h)| Op::Extents(v, x, y, w, h)),
        1 => (0usize..2).prop_map(Op::Stop),
        1 => Just(Op::CloseAll),
    ]
}

#[derive(Debug, Clone)]
struct Scenario {
    videos: Vec<Video>,
    ops: Vec<Op>,
    max_texture: c_int,
    ragepro: bool,
    in_game_video: bool,
}

fn scenario() -> impl Strategy<Value = Scenario> {
    (
        prop::collection::vec(video(), 1..=2),
        prop::collection::vec(op(), 1..50),
        prop_oneof![4 => Just(2048 as c_int), 1 => Just(256 as c_int)],
        prop::bool::weighted(0.1),
        any::<bool>(),
    )
        .prop_map(|(videos, ops, max_texture, ragepro, in_game_video)| Scenario {
            videos,
            ops,
            max_texture,
            ragepro,
            in_game_video,
        })
}

fn set_gl(max_texture: c_int, ragepro: bool) {
    unsafe {
        q3cl::shared::glConfig.maxTextureSize = max_texture;
        q3cl::shared::glConfig.hardwareType = if ragepro { GLHW_RAGEPRO } else { 0 };
    }
}

/// Plays a scenario on one side, from a reset state, and returns what
/// each step showed (its log and the state after it). Leaves the side
/// reset (files closed).
unsafe fn play_side(s: &Side, sc: &Scenario, names: &[CString]) -> Vec<String> {
    s.reset();
    take_log();
    let lin = sc.videos.iter().map(|v| v.w as usize * v.h as usize * 8).max().unwrap();
    set_cvar("r_inGameVideo", if sc.in_game_video { "1" } else { "0" });
    let mut msec: c_int = 5000;
    set_msec(msec);
    let mut out = Vec::new();
    let mut handles = Vec::new();
    for (i, v) in sc.videos.iter().enumerate() {
        // (a non-empty nextmap would go into the shared command buffer)
        set_cvar("nextmap", "");
        let at = v.at;
        let h = (s.play)(names[i].as_ptr(), at.0 as c_int, at.1 as c_int, at.2 as c_int, at.3 as c_int, v.bits);
        handles.push(h);
        out.push(format!("play {i} -> {h}\n{}{}", take_log(), s.view(&handles, lin)));
    }
    for op in &sc.ops {
        let line = match *op {
            Op::Run(v, dt) => {
                let h = handles[v % handles.len()];
                msec += dt as c_int;
                set_msec(msec);
                // a stopped or ended video (its name cleared) whose turn
                // comes after another's: RunCinematic resets it, fails to
                // reopen "" and decodes whatever cin.file still holds,
                // where the C goes out of bounds
                if (0..16).contains(&h) && s.t(h as usize).fileName[0] == 0 && s.c().currentHandle != h {
                    out.push(format!("skip run {h}\n{}", take_log()));
                    continue;
                }
                let r = (s.run)(h);
                if *s.cur < 0 {
                    format!("run {h} (ended)")
                } else {
                    format!("run {h} -> {r}")
                }
            }
            Op::Draw(v) => {
                let h = handles[v % handles.len()];
                (s.draw)(h);
                format!("draw {h}")
            }
            Op::Upload(v) => {
                let h = handles[v % handles.len()];
                (s.upload)(h);
                format!("upload {h}")
            }
            Op::Loop(v, l) => {
                let h = handles[v % handles.len()];
                (s.set_looping)(h, l as qboolean);
                format!("loop {h} {l}")
            }
            Op::Extents(v, x, y, w, hh) => {
                let h = handles[v % handles.len()];
                (s.set_extents)(h, x as c_int, y as c_int, w as c_int, hh as c_int);
                format!("extents {h}")
            }
            Op::Stop(v) => {
                let h = handles[v % handles.len()];
                let r = (s.stop)(h);
                format!("stop {h} -> {r}")
            }
            Op::CloseAll => {
                (s.close_all)();
                "close all".to_string()
            }
        };
        out.push(format!("{line}\n{}{}", take_log(), s.view(&handles, lin)));
    }
    for &h in &handles {
        let r = (s.stop)(h);
        out.push(format!("final stop {h} -> {r}\n{}", take_log()));
    }
    (s.close_all)();
    out.push(format!("closed\n{}{}", take_log(), s.view(&handles, lin)));
    s.reset();
    take_log();
    out
}

fn compare_runs(port: &[String], oracle: &[String]) -> Result<(), TestCaseError> {
    for (i, (a, b)) in port.iter().zip(oracle).enumerate() {
        prop_assert_eq!(a, b, "step {} (port left, C right)", i);
    }
    prop_assert_eq!(port.len(), oracle.len());
    Ok(())
}

// ---------------------------------------------------------------------------
// the tests

#[test]
fn layout_matches_the_c() {
    let _g = cin_setup();
    let mut c = [0 as c_long; 10];
    unsafe { ref_cin_sizes(c.as_mut_ptr()) };
    let rust = [
        size_of::<cinematics_t>(),
        offset_of!(cinematics_t, qStatus),
        offset_of!(cinematics_t, currentHandle),
        size_of::<cin_cache>(),
        offset_of!(cin_cache, iFile),
        offset_of!(cin_cache, VQ0),
        offset_of!(cin_cache, gray),
        offset_of!(cin_cache, t),
        offset_of!(cin_cache, buf),
        offset_of!(cin_cache, drawY),
    ];
    assert_eq!(rust.map(|x| x as c_long), c);
}

#[test]
fn yuv_tables_and_conversions() {
    let _g = cin_setup();
    unsafe {
        let [p, r] = sides();
        for s in [&p, &r] {
            s.reset();
            (s.gen_yuv)();
            (s.rll_setup)();
        }
        for i in 0..5 {
            assert_eq!(p.tab(i), r.tab(i), "ROQ table {i}");
        }
        assert_eq!(p.c().sqrTable, r.c().sqrTable, "sqrTable");
        for y in (0..256).step_by(3) {
            for u in (0..256).step_by(5) {
                for v in (0..256).step_by(7) {
                    assert_eq!((p.yuv_to_rgb)(y, u, v), (r.yuv_to_rgb)(y, u, v), "yuv_to_rgb {y} {u} {v}");
                    assert_eq!((p.yuv_to_rgb24)(y, u, v), (r.yuv_to_rgb24)(y, u, v), "yuv_to_rgb24 {y} {u} {v}");
                }
            }
        }
        for (y, u, v) in [(0, 0, 0), (255, 255, 255), (0, 255, 0), (255, 0, 255), (128, 0, 255)] {
            assert_eq!((p.yuv_to_rgb)(y, u, v), (r.yuv_to_rgb)(y, u, v));
            assert_eq!((p.yuv_to_rgb24)(y, u, v), (r.yuv_to_rgb24)(y, u, v));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    /// The four RLL decoders, on the sqrTable RllSetupTable makes
    #[test]
    fn rll_decoders(data in prop::collection::vec(any::<u8>(), 0..300), signed in any::<i8>(), flag in any::<u16>()) {
        let _g = cin_setup();
        unsafe {
            let [p, r] = sides();
            for s in [&p, &r] {
                s.reset();
                (s.rll_setup)();
            }
            let n = data.len();
            for (k, name) in ["MonoToMono", "MonoToStereo", "StereoToStereo", "StereoToMono"].iter().enumerate() {
                // StereoToStereo reads and writes the size rounded up to
                // even, StereoToMono reads 2 bytes per output
                let size = if k == 3 { n / 2 } else { n };
                let mut outs = Vec::new();
                for s in [&p, &r] {
                    let mut input = data.clone();
                    input.resize(n + 2, 0);
                    let mut to = vec![0x5555i16; 2 * n + 4];
                    let ret = (s.rll[k])(input.as_mut_ptr(), to.as_mut_ptr(), size as c_uint, signed as c_char, flag);
                    outs.push((ret, to));
                }
                prop_assert_eq!(&outs[0], &outs[1], "{}", name);
            }
        }
    }

    /// decodeCodeBook on every branch (half, smoothed double, 1/2/4 bytes
    /// per pixel, NULL gray), from a codebook anywhere in cin.file, onto
    /// tables holding the same earlier contents
    #[test]
    fn codebooks(
        flags in prop_oneof![Just(0u16), any::<u16>()],
        half in any::<bool>(),
        smooth in any::<bool>(),
        spp in prop::sample::select(vec![4 as c_long, 2, 1, 3]),
        gray_null in prop::bool::weighted(0.2),
        handle in 0usize..16,
        at in any::<u16>(),
        seed in any::<u64>(),
    ) {
        let _g = cin_setup();
        let need = book_size(flags);
        let at = at as usize % (65536 - need + 1);
        let book = Rng::new(seed).bytes(need);
        let gray = Rng::new(seed ^ 1).bytes(256);
        let fill: Vec<Vec<u16>> = (0..3)
            .map(|i| {
                let mut r = Rng::new(seed ^ (i + 2));
                (0..[256 * 16 * 4, 256 * 64 * 4, 256 * 256 * 4][i as usize]).map(|_| r.next() as u16).collect()
            })
            .collect();
        unsafe {
            let [p, r] = sides();
            for s in [&p, &r] {
                s.reset();
                (s.gen_yuv)();
                for i in 0..3 {
                    s.vq(i).copy_from_slice(&fill[i]);
                }
                *s.cur = handle as c_int;
                let t = s.t(handle);
                t.half = half as qboolean;
                t.smootheddouble = smooth as qboolean;
                t.samplesPerPixel = spp;
                t.gray = if gray_null { std::ptr::null_mut() } else { gray.as_ptr() as *mut u8 };
                s.c().file[at..at + need].copy_from_slice(&book);
                // with 1 byte per pixel and no gray table the C reads
                // through NULL; the port leaves the tables alone
                if gray_null && spp == 1 && s.cin != p.cin {
                    continue;
                }
                (s.decode_book)(s.c().file.as_mut_ptr().add(at), flags);
            }
            for i in 0..3 {
                if gray_null && spp == 1 {
                    prop_assert!(p.vq(i) == &fill[i][..], "vq{} changed with a NULL gray", [2, 4, 8][i]);
                } else {
                    prop_assert!(p.vq(i) == r.vq(i), "vq{} differs", [2, 4, 8][i]);
                }
            }
        }
    }

    /// readQuadInfo and setupQuad: the handle's fields, the quad pointers,
    /// the Rage Pro / small texture message
    #[test]
    fn quad_layout(
        q in prop::array::uniform8(any::<u8>()),
        xs in 1u16..=256,
        ys in 1u16..=256,
        spp in prop::sample::select(vec![4 as c_long, 2, 1, 3]),
        off in (0 as c_long..8, 0 as c_long..8),
        again in any::<bool>(),
        max_texture in prop::sample::select(vec![128 as c_int, 256, 512, 2048]),
        ragepro in prop::bool::weighted(0.2),
        handle in 0usize..16,
    ) {
        let _g = cin_setup();
        set_gl(max_texture, ragepro);
        let mut q = q;
        q[0..2].copy_from_slice(&xs.to_le_bytes());
        q[2..4].copy_from_slice(&ys.to_le_bytes());
        let mut views = Vec::new();
        unsafe {
            for s in &sides() {
                s.reset();
                *s.cur = handle as c_int;
                (s.init_roq)();
                s.t(handle).samplesPerPixel = spp;
                (s.read_quad_info)(q.as_mut_ptr());
                (s.setup_quad)(off.0, off.1);
                if again {
                    (s.setup_quad)(off.0, off.1);
                    (s.setup_quad)(off.1, off.0);
                }
                views.push(format!("{}{}{}", take_log(), s.view_cache(handle), s.view_cin(0, QSTATUS)));
                s.reset();
            }
        }
        set_gl(2048, false);
        prop_assert_eq!(&views[0], &views[1]);
    }

    /// RoQPrepMcomp's motion table
    #[test]
    fn motion_tables(
        spl in -5000 as c_long..5000,
        spp in -8 as c_long..8,
        xs in 0u32..600,
        ys in 0u32..200,
        half in any::<bool>(),
        nb0 in any::<i32>(),
        xoff in -128 as c_long..128,
        yoff in -128 as c_long..128,
    ) {
        let _g = cin_setup();
        unsafe {
            let [p, r] = sides();
            for s in [&p, &r] {
                s.reset();
                *s.cur = 5;
                let t = s.t(5);
                t.samplesPerLine = spl;
                t.samplesPerPixel = spp;
                t.xsize = xs;
                t.ysize = if xs % 4 == 0 && ys % 2 == 0 { xs / 4 } else { ys };
                t.half = half as qboolean;
                t.normalBuffer0 = nb0 as c_long;
                (s.prep_mcomp)(xoff, yoff);
            }
            prop_assert_eq!(p.c().mcomp, r.c().mcomp);
        }
    }

    /// VQ frames through blitVQQuad32fs: a codebook, then frames on
    /// alternate buffers, the even ones with motion compensation, over the
    /// same starting picture
    #[test]
    fn vq_frames(
        (w, h, frames) in (2u16..=10, 2u16..=8).prop_flat_map(|(a, b)| {
            let n = a as usize * b as usize;
            (Just(a * 8), Just(b * 8), prop::collection::vec(
                (prop::collection::vec((0u8..4, any::<u8>(), prop::array::uniform4((0u8..4, any::<[u8; 4]>()))), n),
                 -4i8..=4, -4i8..=4),
                1..5))
        }),
        book_flags in prop_oneof![Just(0u16), any::<u16>()],
        seed in any::<u64>(),
    ) {
        let _g = cin_setup();
        set_gl(2048, false);
        let lin = w as usize * h as usize * 8;
        let picture = Rng::new(seed).bytes(lin + 4096);
        let book = Rng::new(seed ^ 7).bytes(book_size(book_flags));
        let mut q = [0u8; 8];
        q[0..2].copy_from_slice(&w.to_le_bytes());
        q[2..4].copy_from_slice(&h.to_le_bytes());
        let mut views: Vec<Vec<String>> = Vec::new();
        unsafe {
            port::skippedCopies = 0;
            for s in &sides() {
                let mut v = Vec::new();
                s.reset();
                *s.cur = 0;
                (s.init_roq)();
                (s.read_quad_info)(q.as_mut_ptr());
                (s.setup_quad)(0, 0);
                s.c().linbuf[..picture.len()].copy_from_slice(&picture);
                s.c().file[..book.len()].copy_from_slice(&book);
                (s.decode_book)(s.c().file.as_mut_ptr(), book_flags);
                for (k, (cells, f0, f1)) in frames.iter().enumerate() {
                    let motion = k % 2 == 0 && motion_ok(w, h, *f0, *f1);
                    let data = encode_frame(cells, motion);
                    s.c().file[..data.len()].copy_from_slice(&data);
                    let t = s.t(0);
                    t.normalBuffer0 = t.t[k % 2];
                    (s.prep_mcomp)(*f0 as c_long, *f1 as c_long);
                    let status = s.c().qStatus[k % 2].as_mut_ptr();
                    (s.blit)(status, s.c().file.as_mut_ptr());
                    v.push(format!("frame {k}: {}", s.view_cin(lin + 4096, lin * 5 / 512 + 64)));
                }
                views.push(v);
                s.reset();
            }
        }
        prop_assert_eq!(&views[0], &views[1]);
        prop_assert_eq!(unsafe { port::skippedCopies }, 0, "copies outside linbuf");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    /// Whole playbacks of generated RoQ files, one side after the other on
    /// the same file system and clock
    #[test]
    fn playback(sc in scenario()) {
        let _g = cin_setup();
        set_gl(sc.max_texture, sc.ragepro);
        let root = fs_root();
        let mut names = Vec::new();
        for (i, v) in sc.videos.iter().enumerate() {
            let file = format!("video/t{i}.roq");
            let path = root.join("baseq3").join(&file);
            if v.missing {
                let _ = std::fs::remove_file(&path);
            } else {
                put(&root, &format!("baseq3/{file}"), &encode_video(v));
            }
            names.push(CString::new(if v.slash { file } else { format!("t{i}.roq") }).unwrap());
        }
        let runs: Vec<Vec<String>> = unsafe { sides().iter().map(|s| play_side(s, &sc, &names)).collect() };
        set_gl(2048, false);
        compare_runs(&runs[0], &runs[1])?;
    }

    /// CL_PlayCinematic_f (the "cinematic" command) and the SCR_ wrappers,
    /// on videos that end before their first picture (with a frozen clock
    /// the command's wait loop only ends then), a bad id, a missing file
    #[test]
    fn cinematic_command(
        kind in 0u8..4,
        name in prop::sample::select(vec!["c0.roq", "end.roq", "demoend.roq", "video/c0.roq"]),
        arg2 in prop::sample::select(vec!["", "1", "2", "0"]),
        already in any::<bool>(),
        dts in prop::collection::vec(0u16..200, 0..6),
    ) {
        let _g = cin_setup();
        let root = fs_root();
        let file = if name.contains('/') { name.to_string() } else { format!("video/{name}") };
        let mut data = vec![0x84, 0x10, 0xff, 0xff, 0xff, 0xff, 30, 0];
        match kind {
            0 => chunk(&mut data, 0x1050, 0, &[9; 4]),
            1 => chunk(&mut data, 0x1084, 0, &[]),
            2 => data[1] = 0x11,
            _ => {}
        }
        chunk(&mut data, 0x1012, 0, &[0; 16]);
        if kind == 3 {
            let _ = std::fs::remove_file(root.join("baseq3").join(&file));
        } else {
            put(&root, &format!("baseq3/{file}"), &data);
        }
        let cmd = CString::new(format!("cinematic {name} {arg2}")).unwrap();
        let mut runs = Vec::new();
        unsafe {
            for s in &sides() {
                s.reset();
                take_log();
                set_cvar("nextmap", "");
                let mut msec = 9000;
                set_msec(msec);
                let mut v = Vec::new();
                if already {
                    (*s.cls).state = CA_CINEMATIC;
                }
                Cmd_TokenizeString(cmd.as_ptr());
                (s.play_f)();
                let hs = [*s.cl_handle, 0];
                v.push(format!("play_f\n{}{}", take_log(), s.view(&hs, 0)));
                for &dt in &dts {
                    msec += dt as c_int;
                    set_msec(msec);
                    (s.scr_run)();
                    (s.scr_draw)();
                    v.push(format!("scr\n{}{}", take_log(), s.view(&hs, 0)));
                }
                (s.scr_stop)();
                v.push(format!("stop\n{}{}", take_log(), s.view(&hs, 0)));
                s.reset();
                runs.push(v);
            }
        }
        compare_runs(&runs[0], &runs[1])?;
    }
}

// ---------------------------------------------------------------------------
// idlogo.RoQ from pak0.pk3

fn pak0() -> Option<PathBuf> {
    let paks = std::env::var("Q3H_PAKS").unwrap_or_else(|_| {
        let steam = std::env::var("Q3H_STEAM").unwrap_or_else(|_| {
            format!("{}/snap/steam/common/.local/share/Steam/steamapps/common", std::env::var("HOME").unwrap_or_default())
        });
        format!("{steam}/Quake 3 Arena/baseq3")
    });
    let p = Path::new(&paks).join("pak0.pk3");
    p.exists().then_some(p)
}

/// One stored (uncompressed) entry of pak0.pk3, read without loading the
/// whole pak; None without pak0 or for a compressed entry
fn pak0_entry(want: &str) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(pak0()?).ok()?;
    let len = f.seek(SeekFrom::End(0)).ok()?;
    let tail_len = len.min(65536 + 22);
    let mut tail = vec![0u8; tail_len as usize];
    f.seek(SeekFrom::Start(len - tail_len)).ok()?;
    f.read_exact(&mut tail).ok()?;
    let u16le = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]) as usize;
    let u32le = |b: &[u8], o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize;
    let eocd = (0..tail.len() - 21).rev().find(|&i| tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])?;
    let entries = u16le(&tail, eocd + 10);
    let (cd_size, cd_off) = (u32le(&tail, eocd + 12), u32le(&tail, eocd + 16));
    let mut cd = vec![0u8; cd_size];
    f.seek(SeekFrom::Start(cd_off as u64)).ok()?;
    f.read_exact(&mut cd).ok()?;
    let mut o = 0;
    for _ in 0..entries {
        let method = u16le(&cd, o + 10);
        let csize = u32le(&cd, o + 20);
        let (n, m, k) = (u16le(&cd, o + 28), u16le(&cd, o + 30), u16le(&cd, o + 32));
        let local = u32le(&cd, o + 42);
        let name = String::from_utf8_lossy(&cd[o + 46..o + 46 + n]).to_lowercase();
        if name == want {
            if method != 0 {
                return None;
            }
            let mut lh = [0u8; 30];
            f.seek(SeekFrom::Start(local as u64)).ok()?;
            f.read_exact(&mut lh).ok()?;
            let skip = 30 + u16le(&lh, 26) + u16le(&lh, 28);
            let mut data = vec![0u8; csize];
            f.seek(SeekFrom::Start((local + skip) as u64)).ok()?;
            f.read_exact(&mut data).ok()?;
            return Some(data);
        }
        o += 46 + n + m + k;
    }
    None
}

/// The chunks of a RoQ up to the first VQ frame the C cannot decode on
/// x86-64 (one with motion vectors outside linbuf: every odd frame with
/// motion), with a trailing chunk; and how many VQ frames that keeps
fn roq_prefix(d: &[u8]) -> (Vec<u8>, usize) {
    let mut out = d[..8].to_vec();
    let (mut o, mut w, mut h, mut vqs) = (8, 0u16, 0u16, 0usize);
    while o + 8 <= d.len() {
        let id = u16::from_le_bytes([d[o], d[o + 1]]);
        let size = d[o + 2] as usize | (d[o + 3] as usize) << 8 | (d[o + 4] as usize) << 16;
        let (f0, f1) = (d[o + 7] as i8, d[o + 6] as i8);
        if o + 8 + size > d.len() {
            break;
        }
        let body = &d[o + 8..o + 8 + size];
        if id == 0x1001 {
            w = u16::from_le_bytes([body[0], body[1]]);
            h = u16::from_le_bytes([body[2], body[3]]);
        }
        if id == 0x1011 {
            let ok = (vqs % 2 == 0 && motion_ok(w, h, f0, f1)) || !has_motion(body, (w as usize / 8) * (h as usize / 8));
            if !ok {
                break;
            }
            vqs += 1;
        }
        out.extend_from_slice(&d[o..o + 8 + size]);
        o += 8 + size;
    }
    chunk(&mut out, 0x1012, 0, &[0; 16]);
    (out, vqs)
}

/// Whether a VQ frame of `cells` 8x8 cells has motion codes
fn has_motion(data: &[u8], cells: usize) -> bool {
    let (mut i, mut newd, mut cel) = (0usize, 0u32, 0u16);
    let mut code = |i: &mut usize| -> Option<u16> {
        if newd == 0 {
            newd = 7;
            cel = u16::from_le_bytes([*data.get(*i)?, *data.get(*i + 1)?]);
            *i += 2;
        } else {
            newd -= 1;
        }
        let c = cel >> 14;
        cel <<= 2;
        Some(c)
    };
    for _ in 0..cells {
        match code(&mut i) {
            None => return true,
            Some(1) => return true,
            Some(2) => i += 1,
            Some(3) => {
                for _ in 0..4 {
                    match code(&mut i) {
                        None | Some(1) => return true,
                        Some(2) => i += 1,
                        Some(3) => i += 4,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    false
}

/// The start of idlogo.RoQ (512x256, stereo sound, codebooks) on both
/// sides, up to the first frame the C faults on; then all of it on the
/// port alone, which must play to the end
#[test]
fn pak0_idlogo() {
    let Some(roq) = pak0_entry("video/idlogo.roq") else {
        eprintln!("pak0.pk3 (or its idlogo.RoQ) not found: skipped");
        return;
    };
    let _g = cin_setup();
    let root = fs_root();
    let (prefix, frames) = roq_prefix(&roq);
    assert!(frames >= 1, "idlogo's first frame");
    put(&root, "baseq3/video/idcut.roq", &prefix);
    put(&root, "baseq3/video/idfull.roq", &roq);

    for (max_texture, bits) in [(2048, 0), (256, 0), (2048, CIN_system), (2048, CIN_loop | CIN_shader)] {
        set_gl(max_texture, false);
        let sc = Scenario {
            videos: vec![Video {
                w: 512,
                h: 256,
                fps: 30,
                lead_sound: None,
                events: vec![],
                bits,
                at: (0, 0, 640, 480),
                slash: false,
                bad_id: false,
                missing: false,
            }],
            ops: (0..24).flat_map(|_| [Op::Run(0, 34), Op::Draw(0), Op::Upload(0)]).collect(),
            max_texture,
            ragepro: false,
            in_game_video: true,
        };
        let names = [CString::new("idcut.roq").unwrap()];
        let runs: Vec<Vec<String>> = unsafe { sides().iter().map(|s| play_side(s, &sc, &names)).collect() };
        if let Err(e) = compare_runs(&runs[0], &runs[1]) {
            panic!("idlogo prefix, maxTextureSize {max_texture} bits {bits}: {e}");
        }
    }
    set_gl(2048, false);

    // all of it, the port alone
    unsafe {
        let p = port_side();
        p.reset();
        let mut msec = 20000;
        set_msec(msec);
        port::skippedCopies = 0;
        let h = (p.play)(c"idfull.roq".as_ptr(), 0, 0, 640, 480, 0);
        assert!(h >= 0);
        let mut most = 0;
        for _ in 0..3000 {
            msec += 34;
            set_msec(msec);
            let st = (p.run)(h);
            (p.draw)(h);
            if *p.cur >= 0 {
                most = most.max(p.t(h as usize).numQuads);
            }
            if st != FMV_PLAY {
                break;
            }
        }
        take_log();
        assert!(most >= 200, "idlogo played {most} frames");
        let skipped = port::skippedCopies;
        assert_eq!(skipped, 0, "idlogo: copies outside linbuf");
        p.reset();
    }
    let _ = std::fs::remove_file(root.join("baseq3/video/idcut.roq"));
    let _ = std::fs::remove_file(root.join("baseq3/video/idfull.roq"));
}
