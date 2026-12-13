// The wgpu side: device, surface, the offscreen frame the renderer draws
// into, the batch of draws recorded since the last submission, pipelines,
// textures and read-back.
//
// Drawing goes to an offscreen colour and depth/stencil target the size of
// the game's video mode; at swap it is drawn to the window's surface,
// through the gamma ramp if one is set (GLimp_SetGamma), as a display's
// hardware ramp maps it. GL's read-backs (screenshots, cl_avidemo) read the
// offscreen target, so they never depend on the window, and see the frame
// before the ramp, as glReadPixels does under a hardware ramp.
//
// The renderer's calls only record: draws and clears go into a batch (their
// vertices, indexes and uniforms into three byte vectors, one command per
// draw), which is written to the GPU's buffers and replayed into one render
// pass when something needs its result (a swap, a read-back, glFinish, a
// full buffer) or a texture a recorded draw uses is about to change.
//
// Writing a batch to the GPU and replaying it (wgpu validates and encodes
// every draw), and showing the frame, are work for a second thread, the
// worker: the game goes on with the next frame while it does them. Whatever
// else touches the queue (texture uploads, read-backs, the gamma ramp)
// first waits for the worker to have submitted what it was given, so the
// GPU sees every write and draw in the order they were made.

use std::collections::HashMap;
use std::num::NonZeroU64;
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};

use wgpu::{BlendFactor, CompareFunction, Face, FilterMode, MipmapFilterMode, StencilOperation};
use crate::{log, Init, Rect, Viewport, Window};

/// Flag bits of the draw uniform beyond the two units' 4 bits each; the
/// shader uses the same values.
pub const FLAG_CLIP: u32 = 1 << 8;
/// GL_CLAMP on unit 0's s; unit 0's t is the next bit, unit 1's s and t
/// the two after.
pub const FLAG_CLAMP0_S: u32 = 1 << 9;

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// A batch is submitted before it grows past these (bytes)
const BATCH_VERTEX_BYTES: usize = 48 << 20;
const BATCH_INDEX_BYTES: usize = 16 << 20;

/// What glReadPixels reads.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ReadKind {
    Color,
    Stencil,
}

/// One vertex as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub color: [f32; 4],
    pub tc0: [f32; 2],
    pub tc1: [f32; 2],
}

/// The draw uniform, matching the shader's Push block.
#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Push {
    pub mvp: [f32; 16],
    pub clip_plane: [f32; 4],
    pub flags: u32,
    pub alpha_func: u32,
    pub alpha_ref: f32,
    pub pad: u32,
}

const PUSH_BYTES: usize = std::mem::size_of::<Push>();

/// Fixed-function state that needs a pipeline of its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct PipeKey {
    pub lines: bool,
    pub blend: Option<(BlendFactor, BlendFactor)>,
    pub color_mask: u8,
    pub depth_test: bool,
    pub depth_write: bool,
    pub depth_op: CompareFunction,
    pub cull: Option<Face>,
    pub polygon_line: bool,
    pub depth_bias: bool,
    pub stencil: Option<StencilKey>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StencilKey {
    pub func: CompareFunction,
    pub fail: StencilOperation,
    pub zfail: StencilOperation,
    pub zpass: StencilOperation,
}

/// Everything a draw needs besides its vertices.
#[derive(Clone, Copy)]
pub struct DrawState {
    pub key: PipeKey,
    pub push: Push,
    pub viewport: Viewport,
    pub scissor: Rect,
    pub depth_bias: (f32, f32),
    pub stencil_ref: u32,
    pub stencil_compare_mask: u32,
    pub stencil_write_mask: u32,
    /// glLineWidth, for lines
    pub line_width: f32,
    pub textures: [Option<u32>; 2],
}

/// wgpu has no dynamic depth bias or stencil masks: they are part of the
/// pipeline, so the pipeline is made for the ones a draw has. (The values a
/// pipeline does not use are zero, so draws that differ in them share one.)
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FullKey {
    key: PipeKey,
    /// GL_POLYGON_OFFSET units, factor's bits
    bias: (i32, u32),
    /// stencil compare and write masks
    masks: (u32, u32),
}

impl FullKey {
    /// The pipeline a draw in state `st` needs
    fn of(st: &DrawState) -> FullKey {
        let polygon_line = st.key.polygon_line && !st.key.lines;
        FullKey {
            key: PipeKey { polygon_line, ..st.key },
            bias: if st.key.depth_bias { (st.depth_bias.1.round() as i32, st.depth_bias.0.to_bits()) } else { (0, 0) },
            masks: if st.key.stencil.is_some() {
                (st.stencil_compare_mask & 0xff, st.stencil_write_mask & 0xff)
            } else {
                (0, 0)
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ClearKey {
    color: bool,
    depth: bool,
    stencil: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SamplerKey {
    pub mag: FilterMode,
    pub min: FilterMode,
    pub mip: Option<MipmapFilterMode>,
    /// GL_CLAMP: clamp to the border colour (both axes)
    pub clamp: bool,
    pub border_white: bool,
}

/// A mip level waiting to be uploaded, or kept: the bytes are shared (a
/// copy of the engine's texture store holds the same ones).
#[derive(Clone)]
pub struct Level {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
}

/// glTexSubImage2D onto a level: `data` at (x, y), clipped to the level
pub fn blit(l0: &mut Level, x: i32, y: i32, data: &Level) {
    let dst = Arc::make_mut(&mut l0.rgba);
    for row in 0..data.height as i32 {
        let ty = y + row;
        if ty < 0 || ty >= l0.height as i32 {
            continue;
        }
        for col in 0..data.width as i32 {
            let tx = x + col;
            if tx < 0 || tx >= l0.width as i32 {
                continue;
            }
            let s = ((row as u32 * data.width + col as u32) * 4) as usize;
            let d = ((ty as u32 * l0.width + tx as u32) * 4) as usize;
            dst[d..d + 4].copy_from_slice(&data.rgba[s..s + 4]);
        }
    }
}

/// A GL texture object.
pub struct Texture {
    pub has_alpha: bool,
    pub sampler: SamplerKey,
    /// GL_CLAMP: the shader clamps the coordinate to 0..1 and the sampler
    /// blends with the border, as GL 1.x does.
    pub clamp_s: bool,
    pub clamp_t: bool,
    // levels given to glTexImage2D since the image was last built
    pending: Vec<Option<Level>>,
    // glTexSubImage2D updates of level 0 for an image that exists
    sub_updates: Vec<(i32, i32, Level)>,
    image: Option<GpuImage>,
    /// the image with its sampler, as the shader binds it
    group: Option<wgpu::BindGroup>,
    group_sampler: Option<SamplerKey>,
    /// the batch a recorded draw last used it in
    used_batch: u64,
    /// which state of the texture's contents (the store's `TexRec`'s) the
    /// GPU's copy was made from; 0: not tracked
    pub version: u64,
}

struct GpuImage {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    levels: u32,
}

impl Texture {
    pub fn new() -> Self {
        Texture {
            has_alpha: true,
            sampler: SamplerKey {
                mag: FilterMode::Linear,
                min: FilterMode::Nearest,
                mip: Some(MipmapFilterMode::Linear),
                clamp: false,
                border_white: false,
            },
            pending: Vec::new(),
            sub_updates: Vec::new(),
            clamp_s: false,
            clamp_t: false,
            image: None,
            group: None,
            group_sampler: None,
            used_batch: u64::MAX,
            version: 0,
        }
    }

    /// A texture made again from what it was given (the store's record of
    /// it): the GPU's copy of it is made at its first use
    pub fn rebuilt(
        has_alpha: bool,
        sampler: SamplerKey,
        clamp: (bool, bool),
        levels: &[Option<Level>],
        version: u64,
    ) -> Self {
        let mut t = Texture::new();
        (t.has_alpha, t.sampler, t.clamp_s, t.clamp_t, t.version) = (has_alpha, sampler, clamp.0, clamp.1, version);
        for (i, l) in levels.iter().enumerate() {
            if let Some(l) = l {
                t.set_level(i, l.clone());
            }
        }
        t
    }

    pub fn set_level(&mut self, level: usize, data: Level) {
        if self.pending.len() <= level {
            self.pending.resize_with(level + 1, || None);
        }
        self.pending[level] = Some(data);
    }

    pub fn sub_image(&mut self, x: i32, y: i32, data: Level) {
        // into the pending level 0 if there is one, else onto the image
        if let Some(Some(l0)) = self.pending.get_mut(0) {
            blit(l0, x, y, &data);
        } else {
            self.sub_updates.push((x, y, data));
        }
    }

    pub fn dimensions(&self) -> Option<(u32, u32)> {
        if let Some(Some(l)) = self.pending.first() {
            return Some((l.width, l.height));
        }
        self.image.as_ref().map(|i| (i.width, i.height))
    }
}

/// One recorded draw or clear.
struct Cmd {
    pipeline: wgpu::RenderPipeline,
    /// the texture units' groups; None for a clear
    groups: Option<[wgpu::BindGroup; 2]>,
    /// the uniform's offset
    uniform: u32,
    /// x, y, width, height, min depth, max depth
    viewport: [f32; 6],
    /// x, y, width, height
    scissor: [u32; 4],
    stencil_ref: u32,
    /// None: the clear's triangle
    indexed: Option<(u32, u32, i32)>,
}

/// The frame's way to the window
struct Show {
    ramp: wgpu::Texture,
    group: wgpu::BindGroup,
    params: wgpu::Buffer,
    pipeline: wgpu::RenderPipeline,
}

/// A job for the worker thread
type Job = Box<dyn FnOnce() + Send>;

/// The second thread: jobs run in the order they are given. `sent` and the
/// counter the thread bumps after each job say how many are outstanding.
struct Worker {
    tx: Option<mpsc::Sender<Job>>,
    done: Arc<(Mutex<u64>, Condvar)>,
    sent: u64,
    handle: Option<std::thread::JoinHandle<()>>,
}

/// Jobs that may be outstanding before `run` waits: a frame's batch and
/// its swap, and the next frame's batch
const MAX_QUEUED: u64 = 3;

impl Worker {
    fn new() -> Worker {
        let (tx, rx) = mpsc::channel::<Job>();
        let done = Arc::new((Mutex::new(0u64), Condvar::new()));
        let d = done.clone();
        let handle = std::thread::Builder::new()
            .name("q3vk worker".into())
            .spawn(move || {
                /// counts the job as done even when it panics, so waiting for it ends
                struct Count(Arc<(Mutex<u64>, Condvar)>);
                impl Drop for Count {
                    fn drop(&mut self) {
                        *self.0 .0.lock().unwrap_or_else(|e| e.into_inner()) += 1;
                        self.0 .1.notify_all();
                    }
                }
                for job in rx {
                    let _count = Count(d.clone());
                    job();
                }
            })
            .ok();
        Worker { tx: handle.is_some().then_some(tx), done, sent: 0, handle }
    }

    /// Queue `job`; with the worker unable to run it (no thread), run it here.
    fn run(&mut self, job: Job) {
        self.wait_until(MAX_QUEUED - 1);
        match &self.tx {
            Some(tx) => match tx.send(job) {
                Ok(()) => self.sent += 1,
                Err(mpsc::SendError(job)) => job(),
            },
            None => job(),
        }
    }

    /// Wait until at most `n` jobs are outstanding.
    fn wait_until(&self, n: u64) {
        let (m, cv) = &*self.done;
        let mut d = m.lock().unwrap_or_else(|e| e.into_inner());
        while self.sent - *d > n {
            // a worker that died leaves the count where it is: stop waiting
            if self.handle.as_ref().is_none_or(|h| h.is_finished()) {
                return;
            }
            d = cv.wait_timeout(d, std::time::Duration::from_millis(50)).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Wait for everything given so far to have run.
    fn sync(&self) {
        self.wait_until(0);
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// A batch's vectors, handed to the worker and back
#[derive(Default)]
struct Batch {
    cmds: Vec<Cmd>,
    vertex_bytes: Vec<u8>,
    index_bytes: Vec<u8>,
    uniform_bytes: Vec<u8>,
}

/// The GPU's buffers for a batch: the worker's
struct BatchGpu {
    vertex_buf: wgpu::Buffer,
    index_buf: wgpu::Buffer,
    uniform_buf: wgpu::Buffer,
    uniform_group: wgpu::BindGroup,
}

/// The window's surface, which the worker presents to and a resize or a
/// change of swap interval reconfigures
struct SurfaceState {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    present_mode: wgpu::PresentMode,
}

pub struct Vk {
    /// first, so it is joined before anything it uses goes
    worker: Worker,
    window: Option<Arc<dyn Window>>,
    _instance: wgpu::Instance,
    surface: Option<Arc<Mutex<SurfaceState>>>,
    present_mode: wgpu::PresentMode,
    device: wgpu::Device,
    queue: wgpu::Queue,
    info: wgpu::AdapterInfo,
    max_texture_size: u32,
    uniform_align: usize,
    clamp_to_border: bool,
    line_mode: bool,
    swap_interval: i32,

    pub width: u32,
    pub height: u32,
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    /// the window's image when there is no window (tests read it)
    shown: Option<wgpu::Texture>,

    tex_layout: wgpu::BindGroupLayout,
    uniform_layout: wgpu::BindGroupLayout,
    pipe_layout: wgpu::PipelineLayout,
    clear_layout: wgpu::PipelineLayout,
    fixed: wgpu::ShaderModule,
    post: wgpu::ShaderModule,
    pipelines: HashMap<FullKey, wgpu::RenderPipeline>,
    clear_pipelines: HashMap<ClearKey, wgpu::RenderPipeline>,
    samplers: HashMap<SamplerKey, wgpu::Sampler>,
    white: Texture,

    // the batch
    cmds: Vec<Cmd>,
    vertex_bytes: Vec<u8>,
    index_bytes: Vec<u8>,
    uniform_bytes: Vec<u8>,
    /// vectors the worker is done with
    spare: Arc<Mutex<Vec<Batch>>>,
    last_push: Option<([u8; PUSH_BYTES], u32)>,
    /// how many batches have been submitted
    batch: u64,
    gpu: Arc<Mutex<BatchGpu>>,

    show: Arc<Show>,
    /// the ramp set last is not the identity: swap() applies it
    gamma_on: bool,
}

/// Write the batch to the GPU's buffers and replay it into the frame.
fn run_batch(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    gpu: &mut BatchGpu,
    color: &wgpu::TextureView,
    depth: &wgpu::TextureView,
    batch: &Batch,
) {
    // buffers that hold the batch, grown as it needs
    if batch.vertex_bytes.len() as u64 > gpu.vertex_buf.size() {
        gpu.vertex_buf =
            buffer(device, (batch.vertex_bytes.len() as u64).next_power_of_two(), wgpu::BufferUsages::VERTEX);
    }
    if batch.index_bytes.len() as u64 > gpu.index_buf.size() {
        gpu.index_buf = buffer(device, (batch.index_bytes.len() as u64).next_power_of_two(), wgpu::BufferUsages::INDEX);
    }
    if batch.uniform_bytes.len() as u64 > gpu.uniform_buf.size() {
        gpu.uniform_buf =
            buffer(device, (batch.uniform_bytes.len() as u64).next_power_of_two(), wgpu::BufferUsages::UNIFORM);
        gpu.uniform_group = uniform_group(device, layout, &gpu.uniform_buf);
    }
    if !batch.vertex_bytes.is_empty() {
        queue.write_buffer(&gpu.vertex_buf, 0, &batch.vertex_bytes);
    }
    if !batch.index_bytes.is_empty() {
        queue.write_buffer(&gpu.index_buf, 0, &batch.index_bytes);
    }
    queue.write_buffer(&gpu.uniform_buf, 0, &batch.uniform_bytes);

    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("q3vk batch") });
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("q3vk frame"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_vertex_buffer(0, gpu.vertex_buf.slice(..));
        pass.set_index_buffer(gpu.index_buf.slice(..), wgpu::IndexFormat::Uint32);
        // what is set in the pass now, so a draw sets only what changed
        let mut pipeline: Option<&wgpu::RenderPipeline> = None;
        let mut groups: Option<&[wgpu::BindGroup; 2]> = None;
        let mut viewport = None;
        let mut scissor = None;
        let mut stencil_ref = None;
        for c in &batch.cmds {
            if pipeline != Some(&c.pipeline) {
                pass.set_pipeline(&c.pipeline);
                pipeline = Some(&c.pipeline);
            }
            if let Some(g) = &c.groups {
                if groups != Some(g) {
                    pass.set_bind_group(0, &g[0], &[]);
                    pass.set_bind_group(1, &g[1], &[]);
                    groups = Some(g);
                }
            }
            pass.set_bind_group(2, &gpu.uniform_group, &[c.uniform]);
            if viewport != Some(c.viewport) {
                let v = c.viewport;
                pass.set_viewport(v[0], v[1], v[2], v[3], v[4], v[5]);
                viewport = Some(c.viewport);
            }
            if scissor != Some(c.scissor) {
                let s = c.scissor;
                pass.set_scissor_rect(s[0], s[1], s[2], s[3]);
                scissor = Some(c.scissor);
            }
            if stencil_ref != Some(c.stencil_ref) {
                pass.set_stencil_reference(c.stencil_ref);
                stencil_ref = Some(c.stencil_ref);
            }
            match c.indexed {
                Some((first, count, base)) => pass.draw_indexed(first..first + count, base, 0..1),
                None => pass.draw(0..3, 0..1),
            }
        }
    }
    queue.submit([enc.finish()]);
}

fn buffer(device: &wgpu::Device, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    Vk::buffer(device, size, usage)
}

fn uniform_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, buf: &wgpu::Buffer) -> wgpu::BindGroup {
    Vk::uniform_group(device, layout, buf)
}

/// (Re)configure the surface for the window's size and present mode
fn configure_surface(device: &wgpu::Device, window: Option<&dyn Window>, s: &mut SurfaceState) {
    if let Some(w) = window {
        let (iw, ih) = w.inner_size();
        if iw == 0 || ih == 0 {
            return; // minimised: no surface until it has a size
        }
        (s.config.width, s.config.height) = (iw, ih);
    }
    s.config.present_mode = s.present_mode;
    s.surface.configure(device, &s.config);
}

/// Show the frame: draw the offscreen colour, through the gamma ramp if one
/// is set, to the window's surface (or the texture that stands in for it).
#[allow(clippy::too_many_arguments)]
fn show_frame(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    show: &Show,
    surface: Option<&Mutex<SurfaceState>>,
    window: Option<&dyn Window>,
    shown: Option<&wgpu::Texture>,
    (width, height): (u32, u32),
    gamma_on: bool,
) {
    let mut guard = surface.map(|s| s.lock().unwrap_or_else(|e| e.into_inner()));
    let frame = match guard.as_deref_mut() {
        Some(st) => {
            // the window's size changed
            if let Some(w) = window {
                let (iw, ih) = w.inner_size();
                if iw == 0 || ih == 0 {
                    return;
                }
                if (iw, ih) != (st.config.width, st.config.height) {
                    configure_surface(device, window, st);
                }
            }
            match st.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(f) => Some(f),
                wgpu::CurrentSurfaceTexture::Suboptimal(f) => {
                    drop(f);
                    configure_surface(device, window, st);
                    return;
                }
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    configure_surface(device, window, st);
                    return;
                }
                // not shown: minimised, or the window system is not ready
                _ => return,
            }
        }
        None => None,
    };
    let (target, tw, th) = match (&frame, shown) {
        (Some(f), _) => (f.texture.create_view(&Default::default()), f.texture.width(), f.texture.height()),
        (None, Some(s)) => (s.create_view(&Default::default()), width, height),
        _ => return,
    };
    let mut params = [0u8; 32];
    let vals = [width as f32, height as f32, tw as f32, th as f32];
    for (i, f) in vals.iter().enumerate() {
        params[i * 4..i * 4 + 4].copy_from_slice(&f.to_ne_bytes());
    }
    params[16..20].copy_from_slice(&(gamma_on as u32).to_ne_bytes());
    queue.write_buffer(&show.params, 0, &params);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("q3vk show") });
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("q3vk show"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&show.pipeline);
        pass.set_bind_group(0, &show.group, &[]);
        pass.draw(0..3, 0..1);
    }
    queue.submit([enc.finish()]);
    if let Some(f) = frame {
        queue.present(f);
    }
}

/// Alpha factors for a colour blend factor: GL uses the same factor for
/// alpha, which for colour-only factors means their alpha counterpart.
fn alpha_factor(f: BlendFactor) -> BlendFactor {
    match f {
        BlendFactor::Src => BlendFactor::SrcAlpha,
        BlendFactor::OneMinusSrc => BlendFactor::OneMinusSrcAlpha,
        BlendFactor::Dst => BlendFactor::DstAlpha,
        BlendFactor::OneMinusDst => BlendFactor::OneMinusDstAlpha,
        BlendFactor::SrcAlphaSaturated => BlendFactor::One,
        other => other,
    }
}

/// The frame's colour and depth/stencil, cleared (black, depth 1, stencil 0)
fn make_targets(device: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::Texture) {
    let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("q3vk frame"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        texture_binding_view_dimension: None,
        format: COLOR_FORMAT,
        // the show pass reads it
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("q3vk depth"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        texture_binding_view_dimension: None,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    (color, depth)
}

impl Vk {
    pub fn new(init: &Init) -> Result<Vk, String> {
        let want_validation = match init.validation {
            0 => false,
            1 => true,
            _ => cfg!(debug_assertions),
        };
        let mut flags = wgpu::InstanceFlags::empty();
        if want_validation {
            flags |= wgpu::InstanceFlags::VALIDATION;
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            flags,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        if want_validation {
            if crate::validation_layer_missing() {
                log("q3vk: VK_LAYER_KHRONOS_validation is not installed\n");
            } else {
                log("q3vk: Khronos validation layer enabled\n");
            }
        }

        // the surface, from the window the caller made
        let surface = match &init.window {
            Some(w) => Some(
                instance
                    .create_surface(w.clone())
                    .map_err(|e| format!("could not create a surface for the window: {e}"))?,
            ),
            None => None,
        };
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: surface.as_ref(),
            ..Default::default()
        }))
        .map_err(|e| format!("no Vulkan device can present to the window: {e}"))?;
        let info = adapter.get_info();
        let have = adapter.features();
        let mut features = wgpu::Features::empty();
        // GL_CLAMP's border; GL_LINE polygon mode (r_showtris)
        let clamp_to_border = have.contains(wgpu::Features::ADDRESS_MODE_CLAMP_TO_BORDER);
        let line_mode = have.contains(wgpu::Features::POLYGON_MODE_LINE);
        if clamp_to_border {
            features |= wgpu::Features::ADDRESS_MODE_CLAMP_TO_BORDER;
        }
        if line_mode {
            features |= wgpu::Features::POLYGON_MODE_LINE;
        }
        log(&format!(
            "q3vk: device {} ({:?}, {} {}), clamp to border {}, line polygons {}\n",
            info.name,
            info.backend,
            info.driver,
            info.driver_info,
            if clamp_to_border { "yes" } else { "no" },
            if line_mode { "yes" } else { "no" },
        ));
        let mut limits = wgpu::Limits::default();
        limits.max_texture_dimension_2d =
            adapter.limits().max_texture_dimension_2d.max(limits.max_texture_dimension_2d);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("q3vk"),
            required_features: features,
            required_limits: limits,
            ..Default::default()
        }))
        .map_err(|e| format!("request_device: {e}"))?;
        device.on_uncaptured_error(Arc::new(|e: wgpu::Error| {
            crate::count_validation_error();
            log(&format!("VK VALIDATION ERROR: wgpu: {e}\n"));
        }));
        let dlimits = device.limits();
        let uniform_align = (dlimits.min_uniform_buffer_offset_alignment as usize).max(PUSH_BYTES).next_power_of_two();

        let (width, height) = (init.width.max(1) as u32, init.height.max(1) as u32);
        let (color, depth) = make_targets(&device, width, height);
        let color_view = color.create_view(&Default::default());
        let depth_view = depth.create_view(&Default::default());

        // the surface's format and presentation
        let swap_interval = init.swap_interval;
        let present_mode =
            if swap_interval != 0 { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync };
        let mut surface_state = None;
        let mut show_format = COLOR_FORMAT;
        if let Some(s) = surface {
            let caps = s.get_capabilities(&adapter);
            let format = caps
                .formats
                .iter()
                .copied()
                .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
                .or_else(|| caps.formats.first().copied())
                .ok_or("the surface has no formats")?;
            show_format = format;
            let (w, h) = init.window.as_ref().map(|w| w.inner_size()).unwrap_or((width, height));
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: w.max(1),
                height: h.max(1),
                color_space: wgpu::SurfaceColorSpace::Auto,
                present_mode,
                desired_maximum_frame_latency: 2,
                alpha_mode: caps.alpha_modes.first().copied().unwrap_or(wgpu::CompositeAlphaMode::Auto),
                view_formats: vec![],
            };
            s.configure(&device, &config);
            surface_state = Some(Arc::new(Mutex::new(SurfaceState { surface: s, config, present_mode })));
        }
        let shown = surface_state.is_none().then(|| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("q3vk shown"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: show_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        });

        // layouts and shaders
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("q3vk texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("q3vk uniform"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("q3vk draw"),
            bind_group_layouts: &[Some(&tex_layout), Some(&tex_layout), Some(&uniform_layout)],
            immediate_size: 0,
        });
        let clear_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("q3vk clear"),
            bind_group_layouts: &[None, None, Some(&uniform_layout)],
            immediate_size: 0,
        });
        let fixed = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fixed"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/fixed.wgsl").into()),
        });
        let post = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/post.wgsl").into()),
        });

        for (name, m) in [("fixed.wgsl", &fixed), ("post.wgsl", &post)] {
            for msg in pollster::block_on(m.get_compilation_info()).messages {
                let line = msg.location.map(|l| l.line_number);
                log(&format!("q3vk: {name}: {:?}: {} (line {line:?})\n", msg.message_type, msg.message));
            }
        }

        // the batch's buffers
        let vertex_buf = Self::buffer(&device, 1 << 20, wgpu::BufferUsages::VERTEX);
        let index_buf = Self::buffer(&device, 1 << 18, wgpu::BufferUsages::INDEX);
        let uniform_buf = Self::buffer(&device, 1 << 18, wgpu::BufferUsages::UNIFORM);
        let uniform_group = Self::uniform_group(&device, &uniform_layout, &uniform_buf);

        // the show pass
        let ramp = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("q3vk gamma ramp"),
            size: wgpu::Extent3d { width: 256, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("q3vk show params"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let show_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("q3vk show"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let frame_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let show_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("q3vk show"),
            layout: &show_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&color_view) },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&ramp.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&frame_sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: params.as_entire_binding() },
            ],
        });
        let show_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("q3vk show"),
            bind_group_layouts: &[Some(&show_layout)],
            immediate_size: 0,
        });
        let show_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("q3vk show"),
            layout: Some(&show_pipe_layout),
            vertex: wgpu::VertexState {
                module: &post,
                entry_point: Some("show_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &post,
                entry_point: Some("show_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: show_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let mut v = Vk {
            worker: Worker::new(),
            window: init.window.clone(),
            _instance: instance,
            surface: surface_state,
            present_mode,
            device,
            queue,
            info,
            max_texture_size: dlimits.max_texture_dimension_2d,
            uniform_align,
            clamp_to_border,
            line_mode,
            swap_interval,
            width,
            height,
            color,
            color_view,
            depth,
            depth_view,
            shown,
            tex_layout,
            uniform_layout,
            pipe_layout,
            clear_layout,
            fixed,
            post,
            pipelines: HashMap::new(),
            clear_pipelines: HashMap::new(),
            samplers: HashMap::new(),
            white: Texture::new(),
            cmds: Vec::new(),
            vertex_bytes: Vec::new(),
            index_bytes: Vec::new(),
            uniform_bytes: Vec::new(),
            spare: Arc::new(Mutex::new(Vec::new())),
            last_push: None,
            batch: 0,
            gpu: Arc::new(Mutex::new(BatchGpu { vertex_buf, index_buf, uniform_buf, uniform_group })),
            show: Arc::new(Show { ramp, group: show_group, params, pipeline: show_pipeline }),
            gamma_on: false,
        };
        // the ramp starts as the identity; the frame starts black
        v.set_gamma(
            &std::array::from_fn(|i| i as u8),
            &std::array::from_fn(|i| i as u8),
            &std::array::from_fn(|i| i as u8),
        );
        v.clear_frame();
        let mut white = Texture::new();
        white.set_level(0, Level { width: 1, height: 1, rgba: Arc::new(vec![255; 4]) });
        v.realize(&mut white);
        v.white = white;
        Ok(v)
    }

    fn buffer(device: &wgpu::Device, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("q3vk batch"),
            size,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn uniform_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, buf: &wgpu::Buffer) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("q3vk uniform"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: buf,
                    offset: 0,
                    size: NonZeroU64::new(PUSH_BYTES as u64),
                }),
            }],
        })
    }

    /// The offscreen frame black, depth 1, stencil 0
    fn clear_frame(&mut self) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("q3vk clear frame"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Store }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        }));
        self.queue.submit([enc.finish()]);
    }

    // ---- swap interval -------------------------------------------------------

    pub fn set_swap_interval(&mut self, interval: i32) {
        if interval != self.swap_interval {
            self.worker.sync();
            self.swap_interval = interval;
            self.present_mode =
                if interval != 0 { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync };
            if let Some(s) = &self.surface {
                let mut s = s.lock().unwrap_or_else(|e| e.into_inner());
                s.present_mode = self.present_mode;
                configure_surface(&self.device, self.window.as_deref(), &mut s);
            }
        }
    }

    // ---- the batch -----------------------------------------------------------

    /// Hand the batch to the worker, which writes it to the GPU's buffers
    /// and replays it into the frame.
    fn submit_batch(&mut self) {
        if self.cmds.is_empty() {
            return;
        }
        let mut next = self.spare.lock().unwrap_or_else(|e| e.into_inner()).pop().unwrap_or_default();
        std::mem::swap(&mut self.cmds, &mut next.cmds);
        std::mem::swap(&mut self.vertex_bytes, &mut next.vertex_bytes);
        std::mem::swap(&mut self.index_bytes, &mut next.index_bytes);
        std::mem::swap(&mut self.uniform_bytes, &mut next.uniform_bytes);
        let (device, queue) = (self.device.clone(), self.queue.clone());
        let (layout, gpu, spare) = (self.uniform_layout.clone(), self.gpu.clone(), self.spare.clone());
        let (color, depth) = (self.color_view.clone(), self.depth_view.clone());
        self.worker.run(Box::new(move || {
            let mut batch = next;
            run_batch(
                &device,
                &queue,
                &layout,
                &mut gpu.lock().unwrap_or_else(|e| e.into_inner()),
                &color,
                &depth,
                &batch,
            );
            batch.cmds.clear();
            batch.vertex_bytes.clear();
            batch.index_bytes.clear();
            batch.uniform_bytes.clear();
            spare.lock().unwrap_or_else(|e| e.into_inner()).push(batch);
        }));
        self.last_push = None;
        self.batch += 1;
    }

    /// glFinish: submit what is recorded and wait for the GPU
    pub fn flush_and_wait(&mut self) {
        self.submit_batch();
        self.worker.sync();
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }

    /// Room for `bytes` in the batch's uniforms: its offset
    fn push_uniform(&mut self, bytes: &[u8]) -> u32 {
        let off = self.uniform_bytes.len();
        self.uniform_bytes.extend_from_slice(bytes);
        self.uniform_bytes.resize(off + bytes.len().next_multiple_of(self.uniform_align), 0);
        off as u32
    }

    // ---- textures ------------------------------------------------------------

    /// Upload what the texture was given since it was last used, and make
    /// its group with the sampler it has.
    fn realize(&mut self, t: &mut Texture) {
        let rebuild = t.pending.first().is_some_and(|l| l.is_some());
        if rebuild {
            // the image takes the levels given in a run from 0, as GL's
            // completeness rules do in practice for Quake's uploads
            let l0 = t.pending[0].as_ref().unwrap();
            let (w, h) = (l0.width.max(1), l0.height.max(1));
            let mut levels = 1;
            while (levels as usize) < t.pending.len() {
                let (ew, eh) = ((w >> levels).max(1), (h >> levels).max(1));
                match &t.pending[levels as usize] {
                    Some(l) if l.width == ew && l.height == eh => levels += 1,
                    _ => break,
                }
            }
            let reuse = t.image.as_ref().is_some_and(|i| i.width == w && i.height == h && i.levels == levels);
            if reuse && t.used_batch == self.batch {
                // a recorded draw reads the image: let it finish first
                self.submit_batch();
            }
            if !reuse {
                if w > self.max_texture_size || h > self.max_texture_size {
                    log(&format!("q3vk: texture {w}x{h} is larger than the device's {}\n", self.max_texture_size));
                    t.pending.clear();
                    return;
                }
                let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("q3vk texture"),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: levels,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    texture_binding_view_dimension: None,
                    format: COLOR_FORMAT,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let view = texture.create_view(&Default::default());
                t.image = Some(GpuImage { texture, view, width: w, height: h, levels });
                t.group = None; // new view: new group
            }
            let img = t.image.as_ref().unwrap();
            let pending = std::mem::take(&mut t.pending);
            for (lvl, l) in pending.iter().take(levels as usize).enumerate() {
                let l = l.as_ref().unwrap();
                self.write_level(&img.texture, lvl as u32, (0, 0), l.width, l.height, &l.rgba);
            }
        }
        if !t.sub_updates.is_empty() {
            let updates = std::mem::take(&mut t.sub_updates);
            if let Some(gi) = &t.image {
                if t.used_batch == self.batch {
                    self.submit_batch();
                }
                let (iw, ih) = (gi.width as i32, gi.height as i32);
                for (x, y, l) in updates {
                    if x < 0 || y < 0 || x + l.width as i32 > iw || y + l.height as i32 > ih {
                        continue;
                    }
                    self.write_level(&gi.texture, 0, (x as u32, y as u32), l.width, l.height, &l.rgba);
                }
            }
        }
        // the image with its current sampler
        if let Some(gi) = &t.image {
            if t.group_sampler != Some(t.sampler) || t.group.is_none() {
                let sampler = self.sampler(t.sampler);
                t.group = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("q3vk texture"),
                    layout: &self.tex_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&gi.view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
                    ],
                }));
                t.group_sampler = Some(t.sampler);
            }
        }
    }

    fn write_level(&self, texture: &wgpu::Texture, level: u32, origin: (u32, u32), w: u32, h: u32, rgba: &[u8]) {
        // the write lands before the queue's next submission: let the draws
        // already given to the worker go first
        self.worker.sync();
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: level,
                origin: wgpu::Origin3d { x: origin.0, y: origin.1, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }

    fn sampler(&mut self, k: SamplerKey) -> wgpu::Sampler {
        if let Some(s) = self.samplers.get(&k) {
            return s.clone();
        }
        let (mip, max_lod) = match k.mip {
            Some(m) => (
                m,
                32.0,
            ),
            // GL without mipmapping samples level 0 only
            None => (wgpu::MipmapFilterMode::Nearest, 0.25),
        };
        let border = k.clamp && self.clamp_to_border;
        let mode = if border {
            wgpu::AddressMode::ClampToBorder
        } else if k.clamp {
            wgpu::AddressMode::ClampToEdge
        } else {
            wgpu::AddressMode::Repeat
        };
        let s = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("q3vk sampler"),
            address_mode_u: mode,
            address_mode_v: mode,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: k.mag,
            min_filter: k.min,
            mipmap_filter: mip,
            lod_min_clamp: 0.0,
            lod_max_clamp: max_lod,
            border_color: border.then_some(if k.border_white {
                wgpu::SamplerBorderColor::OpaqueWhite
            } else {
                wgpu::SamplerBorderColor::TransparentBlack
            }),
            ..Default::default()
        });
        self.samplers.insert(k, s.clone());
        s
    }

    // ---- pipelines -----------------------------------------------------------

    fn stencil_state(&self, k: &FullKey) -> wgpu::StencilState {
        match k.key.stencil {
            Some(s) => {
                let face = wgpu::StencilFaceState {
                    compare: s.func,
                    fail_op: s.fail,
                    depth_fail_op: s.zfail,
                    pass_op: s.zpass,
                };
                wgpu::StencilState { front: face, back: face, read_mask: k.masks.0, write_mask: k.masks.1 }
            }
            None => wgpu::StencilState::default(),
        }
    }

    fn pipeline(&mut self, k: FullKey) -> wgpu::RenderPipeline {
        if let Some(p) = self.pipelines.get(&k) {
            return p.clone();
        }
        let key = &k.key;
        let blend = key.blend.map(|(src, dst)| wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: src, dst_factor: dst, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent {
                src_factor: alpha_factor(src),
                dst_factor: alpha_factor(dst),
                operation: wgpu::BlendOperation::Add,
            },
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32x2, 3 => Float32x2];
        let p = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("q3vk draw"),
            layout: Some(&self.pipe_layout),
            vertex: wgpu::VertexState {
                module: &self.fixed,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attrs,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: if key.lines {
                    wgpu::PrimitiveTopology::LineList
                } else {
                    wgpu::PrimitiveTopology::TriangleList
                },
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: key.cull,
                unclipped_depth: false,
                polygon_mode: if key.polygon_line && self.line_mode {
                    wgpu::PolygonMode::Line
                } else {
                    wgpu::PolygonMode::Fill
                },
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(key.depth_test && key.depth_write),
                depth_compare: Some(key.depth_op),
                stencil: self.stencil_state(&k),
                bias: wgpu::DepthBiasState { constant: k.bias.0, slope_scale: f32::from_bits(k.bias.1), clamp: 0.0 },
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.fixed,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend,
                    write_mask: wgpu::ColorWrites::from_bits_truncate(key.color_mask as u32),
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.insert(k, p.clone());
        p
    }

    fn clear_pipeline(&mut self, k: ClearKey) -> wgpu::RenderPipeline {
        if let Some(p) = self.clear_pipelines.get(&k) {
            return p.clone();
        }
        let face = wgpu::StencilFaceState {
            compare: wgpu::CompareFunction::Always,
            fail_op: wgpu::StencilOperation::Keep,
            depth_fail_op: wgpu::StencilOperation::Keep,
            pass_op: if k.stencil { wgpu::StencilOperation::Replace } else { wgpu::StencilOperation::Keep },
        };
        let p = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("q3vk clear"),
            layout: Some(&self.clear_layout),
            vertex: wgpu::VertexState {
                module: &self.post,
                entry_point: Some("clear_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(k.depth),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState {
                    front: face,
                    back: face,
                    read_mask: 0xff,
                    write_mask: if k.stencil { 0xff } else { 0 },
                },
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.post,
                entry_point: Some("clear_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: None,
                    write_mask: if k.color { wgpu::ColorWrites::ALL } else { wgpu::ColorWrites::empty() },
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        self.clear_pipelines.insert(k, p.clone());
        p
    }

    // ---- drawing -------------------------------------------------------------

    /// A GL viewport (y up, a negative height flips) as the pass takes it
    /// `vp` clipped to the frame, as wgpu takes it
    fn viewport_of(&self, vp: &Viewport) -> [f32; 6] {
        let (fw, fh) = (self.width as f32, self.height as f32);
        let x = vp.x.clamp(0.0, fw);
        let y = vp.y.clamp(0.0, fh);
        let w = vp.width.min(fw - x).max(0.0);
        let h = vp.height.min(fh - y).max(0.0);
        [x, y, w, h, vp.min_depth.clamp(0.0, 1.0), vp.max_depth.clamp(0.0, 1.0)]
    }

    fn scissor_of(&self, r: &Rect) -> [u32; 4] {
        let x = r.x.min(self.width);
        let y = r.y.min(self.height);
        [x, y, r.w.min(self.width - x), r.h.min(self.height - y)]
    }

    /// Make the pipeline a draw in state `st` will need, if there is none yet
    pub fn prepare(&mut self, st: &DrawState) {
        if !(st.key.lines && st.line_width > 1.0) {
            self.pipeline(FullKey::of(st));
        }
    }

    pub fn draw(&mut self, st: &DrawState, verts: &[Vertex], idx: &[u32], textures: &mut HashMap<u32, Texture>) {
        if verts.is_empty() || idx.is_empty() {
            return;
        }
        if st.key.lines && st.line_width > 1.0 {
            return self.draw_wide_lines(st, verts, idx, textures);
        }
        if self.vertex_bytes.len() + std::mem::size_of_val(verts) > BATCH_VERTEX_BYTES
            || self.index_bytes.len() + std::mem::size_of_val(idx) > BATCH_INDEX_BYTES
        {
            self.submit_batch();
        }
        // textures first: their uploads wait for the draws that use the old
        let mut groups: [Option<wgpu::BindGroup>; 2] = [None, None];
        let mut used = [None; 2];
        for unit in 0..2 {
            let enabled = (st.push.flags >> (unit * 4)) & 1 != 0;
            let tex = if enabled { st.textures[unit] } else { None };
            let Some(name) = tex else { continue };
            let Some(t) = textures.get_mut(&name) else { continue };
            if t.pending.first().is_some_and(|l| l.is_some())
                || !t.sub_updates.is_empty()
                || t.group_sampler != Some(t.sampler)
            {
                self.realize(t);
            }
            groups[unit] = t.group.clone();
            used[unit] = Some(name);
        }
        let groups = groups.map(|g| g.unwrap_or_else(|| self.white.group.clone().unwrap()));
        for name in used.into_iter().flatten() {
            if let Some(t) = textures.get_mut(&name) {
                t.used_batch = self.batch;
            }
        }

        let pipeline = self.pipeline(FullKey::of(st));

        let first_vertex = (self.vertex_bytes.len() / std::mem::size_of::<Vertex>()) as i32;
        let first_index = (self.index_bytes.len() / 4) as u32;
        self.vertex_bytes.extend_from_slice(bytemuck::cast_slice(verts));
        self.index_bytes.extend_from_slice(bytemuck::cast_slice(idx));
        let push: [u8; PUSH_BYTES] = bytemuck::cast(st.push);
        let uniform = match self.last_push {
            Some((p, off)) if p == push => off,
            _ => {
                let off = self.push_uniform(&push);
                self.last_push = Some((push, off));
                off
            }
        };
        self.cmds.push(Cmd {
            pipeline,
            groups: Some(groups),
            uniform,
            viewport: self.viewport_of(&st.viewport),
            scissor: self.scissor_of(&st.scissor),
            stencil_ref: st.stencil_ref & 0xff,
            indexed: Some((first_index, idx.len() as u32, first_vertex)),
        });
    }

    /// Lines wider than a pixel (glLineWidth; wgpu's are one pixel wide) as
    /// triangles: each segment becomes a quad of the width, made in screen
    /// space on the CPU and drawn with no transform. Segments that reach
    /// behind the eye are dropped, and colours and texture coordinates
    /// interpolate linearly on screen.
    fn draw_wide_lines(&mut self, st: &DrawState, verts: &[Vertex], idx: &[u32], textures: &mut HashMap<u32, Texture>) {
        let vp = self.viewport_of(&st.viewport);
        let m = &st.push.mvp;
        let to_clip = |p: &[f32; 3]| -> [f32; 4] {
            std::array::from_fn(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r])
        };
        let half = st.line_width / 2.0;
        let (mut quads, mut indexes) = (Vec::new(), Vec::new());
        for seg in idx.chunks_exact(2) {
            let (a, b) = (verts[seg[0] as usize], verts[seg[1] as usize]);
            let (ca, cb) = (to_clip(&a.pos), to_clip(&b.pos));
            if ca[3] <= 0.0 || cb[3] <= 0.0 {
                continue;
            }
            let ndc = |c: &[f32; 4]| [c[0] / c[3], c[1] / c[3], c[2] / c[3]];
            let (na, nb) = (ndc(&ca), ndc(&cb));
            let pixel = |n: &[f32; 3]| [vp[0] + (n[0] + 1.0) / 2.0 * vp[2], vp[1] + (1.0 - n[1]) / 2.0 * vp[3]];
            let (pa, pb) = (pixel(&na), pixel(&nb));
            let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
            let len = q3core::libm::hypot(dx as f64, dy as f64) as f32;
            if len < 1e-6 {
                continue;
            }
            let (nx, ny) = (-dy / len * half, dx / len * half);
            let base = quads.len() as u32;
            for (p, n, v, side) in [(pa, na, a, -1.0), (pa, na, a, 1.0), (pb, nb, b, -1.0), (pb, nb, b, 1.0)] {
                let (qx, qy) = (p[0] + nx * side, p[1] + ny * side);
                let ndc_x = (qx - vp[0]) / vp[2] * 2.0 - 1.0;
                let ndc_y = 1.0 - (qy - vp[1]) / vp[3] * 2.0;
                quads.push(Vertex { pos: [ndc_x, ndc_y, n[2]], ..v });
            }
            indexes.extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
        }
        let mut quad_state = *st;
        quad_state.key.lines = false;
        quad_state.key.cull = None;
        quad_state.key.depth_bias = false;
        quad_state.line_width = 1.0;
        quad_state.push.mvp = std::array::from_fn(|i| if i % 5 == 0 { 1.0 } else { 0.0 });
        quad_state.push.flags &= !FLAG_CLIP;
        self.draw(&quad_state, &quads, &indexes, textures);
    }

    /// glClear inside the scissor rectangle.
    pub fn clear(&mut self, rect: Rect, color: Option<[f32; 4]>, depth: Option<f32>, stencil: Option<u32>) {
        let scissor = self.scissor_of(&rect);
        if scissor[2] == 0 || scissor[3] == 0 || (color.is_none() && depth.is_none() && stencil.is_none()) {
            return;
        }
        let pipeline = self.clear_pipeline(ClearKey {
            color: color.is_some(),
            depth: depth.is_some(),
            stencil: stencil.is_some(),
        });
        let c = color.unwrap_or([0.0; 4]);
        let mut u = [0u8; 32];
        for (i, f) in c.iter().chain([depth.unwrap_or(1.0)].iter()).enumerate() {
            u[i * 4..i * 4 + 4].copy_from_slice(&f.to_ne_bytes());
        }
        let uniform = self.push_uniform(&u);
        self.last_push = None;
        self.cmds.push(Cmd {
            pipeline,
            groups: None,
            uniform,
            viewport: [0.0, 0.0, self.width as f32, self.height as f32, 0.0, 1.0],
            scissor,
            stencil_ref: stencil.unwrap_or(0) & 0xff,
            indexed: None,
        });
    }

    // ---- read-back -----------------------------------------------------------

    /// Read a rectangle of the offscreen frame: colour as RGBA8, stencil as
    /// one byte; rows top-down, y from the top.
    pub fn read(&mut self, x: u32, y: u32, w: u32, h: u32, kind: ReadKind) -> Vec<u8> {
        let (x, y) = (x.min(self.width), y.min(self.height));
        let (w, h) = (w.min(self.width - x), h.min(self.height - y));
        if w == 0 || h == 0 {
            return Vec::new();
        }
        let (tex, aspect, bpp) = match kind {
            ReadKind::Color => (self.color.clone(), wgpu::TextureAspect::All, 4),
            ReadKind::Stencil => (self.depth.clone(), wgpu::TextureAspect::StencilOnly, 1),
        };
        self.read_texture(&tex, aspect, (x, y, w, h), bpp)
    }

    /// Copy a rectangle of one aspect of a texture to a buffer and return
    /// its bytes, once the GPU has done the frame's draws and the copy.
    fn read_texture(
        &mut self,
        tex: &wgpu::Texture,
        aspect: wgpu::TextureAspect,
        (x, y, w, h): (u32, u32, u32, u32),
        bpp: u32,
    ) -> Vec<u8> {
        self.submit_batch();
        self.worker.sync();
        let row = (w * bpp).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("q3vk read-back"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("q3vk read") });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d { x, y, z: 0 }, aspect },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let mut out = Vec::with_capacity((w * h * bpp) as usize);
        if rx.recv().is_ok_and(|r| r.is_ok()) {
            if let Ok(view) = buf.slice(..).get_mapped_range() {
                for r in 0..h as usize {
                    out.extend_from_slice(&view[r * row as usize..][..(w * bpp) as usize]);
                }
            }
            buf.unmap();
            out.resize((w * h * bpp) as usize, 0);
        } else {
            out.resize((w * h * bpp) as usize, 0);
        }
        out
    }

    // ---- the frame's size ----------------------------------------------------

    /// Makes the frame `w` by `h`: the colour and depth targets are made
    /// again (what was drawn is gone), and the show pass reads the new
    /// colour. The window and the surface stay as they are: the frame is
    /// stretched to the window when shown. Draws recorded so far are done first.
    pub fn resize_frame(&mut self, w: u32, h: u32) {
        let (w, h) = (w.max(1), h.max(1));
        if (w, h) == (self.width, self.height) {
            return;
        }
        self.flush_and_wait();
        let (color, depth) = make_targets(&self.device, w, h);
        self.color_view = color.create_view(&Default::default());
        self.depth_view = depth.create_view(&Default::default());
        self.color = color;
        self.depth = depth;
        (self.width, self.height) = (w, h);
        let layout = self.show.pipeline.get_bind_group_layout(0);
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("q3vk show"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&self.color_view) },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.show.ramp.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: self.show.params.as_entire_binding() },
            ],
        });
        self.show = Arc::new(Show {
            ramp: self.show.ramp.clone(),
            group,
            params: self.show.params.clone(),
            pipeline: self.show.pipeline.clone(),
        });
        if let Some(old) = &self.shown {
            let format = old.format();
            self.shown = Some(self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("q3vk shown"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            }));
        }
    }

    // ---- showing the frame ---------------------------------------------------

    /// Show the frame: draw the offscreen colour, through the gamma ramp if
    /// one is set, to the window's surface.
    pub fn swap(&mut self) {
        self.submit_batch();
        let (device, queue, show) = (self.device.clone(), self.queue.clone(), self.show.clone());
        let (surface, window, shown) = (self.surface.clone(), self.window.clone(), self.shown.clone());
        let (size, gamma_on) = ((self.width, self.height), self.gamma_on);
        self.worker.run(Box::new(move || {
            show_frame(&device, &queue, &show, surface.as_deref(), window.as_deref(), shown.as_ref(), size, gamma_on)
        }));
    }

    // ---- the gamma ramp ------------------------------------------------------

    /// GLimp_SetGamma: the ramps the frame goes through when it is shown,
    /// from the next swap() on. The identity turns the pass off, so a frame
    /// is then shown as it is.
    pub fn set_gamma(&mut self, red: &[u8; 256], green: &[u8; 256], blue: &[u8; 256]) {
        let identity = (0..256).all(|i| red[i] as usize == i && green[i] as usize == i && blue[i] as usize == i);
        self.gamma_on = !identity;
        if identity {
            return;
        }
        let mut rgba = [0u8; 256 * 4];
        for i in 0..256 {
            rgba[i * 4..i * 4 + 4].copy_from_slice(&[red[i], green[i], blue[i], 255]);
        }
        self.write_level(&self.show.ramp, 0, (0, 0), 256, 1, &rgba);
    }

    pub fn max_texture_size(&self) -> u32 {
        self.max_texture_size
    }

    pub fn device_name(&self) -> String {
        self.info.name.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    fn print(msg: &str) {
        eprint!("{msg}");
    }

    /// R_SetColorMappings' ramp (tr_image.c, 1.32): r_gamma g, shifted up
    /// by the overbright bits and clamped
    fn id_ramp(g: f32, overbright: i32) -> [u8; 256] {
        let mut t = [0u8; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let mut inf = if g == 1.0 {
                i as i32
            } else {
                (255.0 * q3core::libm::pow((i as f32 / 255.0f32) as f64, (1.0f32 / g) as f64) + 0.5) as i32
            };
            inf <<= overbright;
            *v = inf.clamp(0, 255) as u8;
        }
        t
    }

    /// The ramp reaches the window exactly: a frame of every byte value in
    /// each channel, swapped through id's fullscreen overbright ramp (and
    /// through different ramps per channel), comes out of the gamma pass
    /// as the ramp maps it, while glReadPixels still sees the frame before
    /// it. Runs on lavapipe with no window (the frame is shown to a
    /// texture).
    #[test]
    fn gamma_ramp_applied_at_swap() {
        if std::env::var_os("VK_DRIVER_FILES").is_none() {
            std::env::set_var("VK_DRIVER_FILES", "/usr/share/vulkan/icd.d/lvp_icd.json");
        }
        let (w, h) = (256u32, 4u32);
        let init = Init { print, window: None, width: w as i32, height: h as i32, validation: 1, swap_interval: 0 };
        crate::init_logger(print);
        let mut v = Vk::new(&init).expect("Vulkan on lavapipe");
        // column i: red i, green 255 - i, blue 7i mod 256
        let pixel = |i: usize| [i as u8, (255 - i) as u8, (i * 7 % 256) as u8];
        let draw = |v: &mut Vk| {
            for i in 0..w as usize {
                let c = pixel(i).map(|b| b as f32 / 255.0);
                let rect = Rect { x: i as u32, y: 0, w: 1, h };
                v.clear(rect, Some([c[0], c[1], c[2], 1.0]), None, None);
            }
        };
        let check = |what: &str, got: &[u8], ramps: [&[u8; 256]; 3]| {
            for y in 0..h as usize {
                for i in 0..w as usize {
                    let p = &got[(y * w as usize + i) * 4..][..3];
                    let want = [0, 1, 2].map(|c| ramps[c][pixel(i)[c] as usize]);
                    assert_eq!(p, want, "{what}: pixel {i},{y}");
                }
            }
        };
        let shown = |v: &mut Vk| {
            let t = v.shown.clone().unwrap();
            v.read_texture(&t, wgpu::TextureAspect::All, (0, 0, w, h), 4)
        };
        let identity: [u8; 256] = std::array::from_fn(|i| i as u8);
        let overbright = id_ramp(1.0, 1);
        assert_eq!(overbright[100], 200);
        assert_eq!(overbright[128], 255);
        // id's fullscreen default: r_overBrightBits 1, r_gamma 1
        v.set_gamma(&overbright, &overbright, &overbright);
        assert!(v.gamma_on);
        draw(&mut v);
        check("frame", &v.read(0, 0, w, h, ReadKind::Color), [&identity; 3]);
        v.swap();
        let s = shown(&mut v);
        check("overbright", &s, [&overbright; 3]);
        // the read-back after the swap is still the frame
        check("frame after swap", &v.read(0, 0, w, h, ReadKind::Color), [&identity; 3]);

        // a ramp per channel, changed between frames
        let (r, g, b) = (id_ramp(1.6, 0), id_ramp(0.7, 2), id_ramp(2.9, 1));
        v.set_gamma(&r, &g, &b);
        draw(&mut v);
        v.swap();
        let s = shown(&mut v);
        check("per channel", &s, [&r, &g, &b]);

        // the identity turns the pass off
        v.set_gamma(&identity, &identity, &identity);
        assert!(!v.gamma_on);
        draw(&mut v);
        v.swap();
        let s = shown(&mut v);
        check("identity", &s, [&identity; 3]);
        v.flush_and_wait();
        drop(v);
        assert_eq!(crate::VALIDATION_ERRORS.load(Ordering::Relaxed), 0, "validation errors");
    }
}
