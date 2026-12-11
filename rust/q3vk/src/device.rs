// The Vulkan side: device, swapchain, the offscreen frame the renderer
// draws into, per-frame buffers, pipelines, textures and read-back.
//
// One frame is in flight at a time. Drawing goes to an offscreen colour and
// depth/stencil target the size of the game's video mode; at swap it is
// blitted to the swapchain image, through the gamma ramp if one is set
// (GLimp_SetGamma), as a display's hardware ramp maps it. GL's read-backs
// (screenshots, cl_avidemo) read the offscreen target, so
// they never depend on the window, and see the frame before the ramp, as
// glReadPixels does under a hardware ramp.

use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};

use ash::vk;

use crate::{log, Init};

pub const RING_VERTEX_BYTES: u64 = 32 << 20;
pub const RING_INDEX_BYTES: u64 = 8 << 20;
pub const RING_STAGING_BYTES: u64 = 64 << 20;

// Push-constant flag bits beyond the two units' 4 bits each; the shaders
// use the same values.
pub const FLAG_CLIP: u32 = 1 << 8;
/// GL_CLAMP on unit 0's s; unit 0's t is the next bit, unit 1's s and t
/// the two after.
pub const FLAG_CLAMP0_S: u32 = 1 << 9;
/// No VK_EXT_depth_clip_control: the vertex shader maps GL's -1..1 depth
/// to Vulkan's 0..1.
pub const FLAG_ZHALF: u32 = 1 << 13;

/// What glReadPixels reads.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ReadKind {
    Color,
    Stencil,
}

/// One vertex as the shaders read it.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub color: [f32; 4],
    pub tc0: [f32; 2],
    pub tc1: [f32; 2],
}

/// Push constants, matching the shaders' Push block.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Push {
    pub mvp: [f32; 16],
    pub clip_plane: [f32; 4],
    pub flags: u32,
    pub alpha_func: u32,
    pub alpha_ref: f32,
    pub pad: u32,
}

/// Fixed-function state that needs a pipeline of its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct PipeKey {
    pub lines: bool,
    pub blend: Option<(vk::BlendFactor, vk::BlendFactor)>,
    pub color_mask: u8,
    pub depth_test: bool,
    pub depth_write: bool,
    pub depth_op: vk::CompareOp,
    pub cull: vk::CullModeFlags,
    pub polygon_line: bool,
    pub depth_bias: bool,
    pub stencil: Option<StencilKey>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StencilKey {
    pub func: vk::CompareOp,
    pub fail: vk::StencilOp,
    pub zfail: vk::StencilOp,
    pub zpass: vk::StencilOp,
}

/// Everything a draw needs besides its vertices.
#[derive(Clone, Copy)]
pub struct DrawState {
    pub key: PipeKey,
    pub push: Push,
    pub viewport: vk::Viewport,
    pub scissor: vk::Rect2D,
    pub depth_bias: (f32, f32),
    pub stencil_ref: u32,
    pub stencil_compare_mask: u32,
    pub stencil_write_mask: u32,
    pub line_width: f32,
    pub textures: [Option<u32>; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SamplerKey {
    pub mag: vk::Filter,
    pub min: vk::Filter,
    pub mip: Option<vk::SamplerMipmapMode>,
    pub wrap_s: vk::SamplerAddressMode,
    pub wrap_t: vk::SamplerAddressMode,
    pub border_white: bool,
}

/// A mip level waiting to be uploaded.
pub struct Level {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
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
    set: vk::DescriptorSet,
    set_pool: vk::DescriptorPool,
    set_sampler: Option<SamplerKey>,
}

struct GpuImage {
    image: vk::Image,
    mem: vk::DeviceMemory,
    view: vk::ImageView,
    width: u32,
    height: u32,
    levels: u32,
    has_alpha: bool,
}

impl Texture {
    pub fn new() -> Self {
        Texture {
            has_alpha: true,
            sampler: SamplerKey {
                mag: vk::Filter::LINEAR,
                min: vk::Filter::NEAREST,
                mip: Some(vk::SamplerMipmapMode::LINEAR),
                wrap_s: vk::SamplerAddressMode::REPEAT,
                wrap_t: vk::SamplerAddressMode::REPEAT,
                border_white: false,
            },
            pending: Vec::new(),
            sub_updates: Vec::new(),
            clamp_s: false,
            clamp_t: false,
            image: None,
            set: vk::DescriptorSet::null(),
            set_pool: vk::DescriptorPool::null(),
            set_sampler: None,
        }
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
                    l0.rgba[d..d + 4].copy_from_slice(&data.rgba[s..s + 4]);
                }
            }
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

enum Garbage {
    Image(GpuImage),
    Set(vk::DescriptorPool, vk::DescriptorSet),
}

/// A host-visible buffer handed out front to back. The vertex, index and
/// staging rings are split in two halves, one per frame slot, so a frame can
/// be recorded while the previous one is still drawing; the readback ring
/// is used whole.
struct Ring {
    buffer: vk::Buffer,
    mem: vk::DeviceMemory,
    ptr: *mut u8,
    size: u64,
    used: u64,
    /// the end of the part in use (size, or the end of the slot's half)
    end: u64,
}

impl Ring {
    /// Space for len bytes at the given alignment, or None if full.
    fn alloc(&mut self, len: u64, align: u64) -> Option<u64> {
        let off = (self.used + align - 1) & !(align - 1);
        if off + len > self.end {
            return None;
        }
        self.used = off + len;
        Some(off)
    }

    /// Space for len bytes at a multiple of stride (any stride, not only
    /// powers of two), or None if full.
    fn alloc_stride(&mut self, len: u64, stride: u64) -> Option<u64> {
        let off = self.used.div_ceil(stride) * stride;
        if off + len > self.end {
            return None;
        }
        self.used = off + len;
        Some(off)
    }

    /// The most one allocation can get.
    fn capacity(&self) -> u64 {
        self.size / 2
    }

    /// Start handing out the given slot's half, from its beginning.
    fn reset(&mut self, slot: usize) {
        let half = self.size / 2;
        self.used = half * slot as u64;
        self.end = self.used + half;
    }
}

pub struct Vk {
    _entry: ash::Entry,
    instance: ash::Instance,
    debug: Option<(ash::ext::debug_utils::Instance, vk::DebugUtilsMessengerEXT)>,
    surface_fn: ash::khr::surface::Instance,
    surface: vk::SurfaceKHR,
    phys: vk::PhysicalDevice,
    pub device: ash::Device,
    queue: vk::Queue,
    queue_family: u32,
    swapchain_fn: ash::khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
    swap_images: Vec<vk::Image>,
    swap_extent: vk::Extent2D,
    swap_format: vk::Format,
    swap_interval: i32,
    present_done: Vec<vk::Semaphore>,
    /// per frame slot: the acquire semaphore its frame's submission waits on
    acquired: [vk::Semaphore; 2],
    mem_props: vk::PhysicalDeviceMemoryProperties,
    pub props: vk::PhysicalDeviceProperties,
    wide_lines: bool,
    pub depth_clip_control: bool,

    pub width: u32,
    pub height: u32,
    color: GpuImage,
    depth: GpuImage,
    depth_format: vk::Format,
    render_pass: vk::RenderPass,
    framebuffer: vk::Framebuffer,

    cmd_pool: vk::CommandPool,
    /// Two frame slots, used in turn: one can draw while the other records.
    /// `cmd` is the current slot's command buffer.
    cmd: vk::CommandBuffer,
    cmds: [vk::CommandBuffer; 2],
    fences: [vk::Fence; 2],
    /// the serial number of each slot's submission not yet waited for, or 0
    slot_serial: [u64; 2],
    slot: usize,
    /// the slot whose halves of the rings are being handed out
    ring_slot: usize,
    /// submissions made, and the last one known to be finished
    submits: u64,
    completed: u64,
    recording: bool,
    in_pass: bool,
    /// The swapchain image whose frame is submitted but not yet presented.
    pending_present: Option<u32>,

    vertices: Ring,
    indices: Ring,
    staging: Ring,
    readback: Ring,

    set_layout: vk::DescriptorSetLayout,
    pipe_layout: vk::PipelineLayout,
    pools: Vec<vk::DescriptorPool>,
    vert: vk::ShaderModule,
    frag: vk::ShaderModule,
    pipelines: HashMap<PipeKey, vk::Pipeline>,
    samplers: HashMap<SamplerKey, vk::Sampler>,
    /// objects to destroy once the submission numbered with them is done
    garbage: Vec<(u64, Garbage)>,
    white: Texture,

    // what is bound in the command buffer now
    bound_pipe: vk::Pipeline,
    bound_sets: [vk::DescriptorSet; 2],
    bound_dyn: DynState,

    /// the gamma ramp's pass, made the first time a ramp is not the identity
    gamma: Option<Gamma>,
    /// the ramp set last is not the identity: swap() applies it
    gamma_on: bool,
}

/// What applies the gamma ramp when a frame is shown: a pass that maps the
/// offscreen frame through the ramps into `target`, which swap() then
/// blits to the window instead of the frame.
struct Gamma {
    /// 256x1: the red, green and blue ramps in its r, g and b
    ramp: Texture,
    /// the frame through the ramps, the size of the offscreen frame
    target: GpuImage,
    pass: vk::RenderPass,
    framebuffer: vk::Framebuffer,
    pipeline: vk::Pipeline,
    vert: vk::ShaderModule,
    frag: vk::ShaderModule,
    /// the offscreen colour image, as the pass samples it
    frame_set: vk::DescriptorSet,
}

/// The dynamic state, push constants and buffers set in the render pass so
/// far, so a draw sets only what changed: lavapipe revalidates its state
/// for every one that is set, changed or not. Floats as bits.
#[derive(Default)]
struct DynState {
    viewport: Option<[u32; 6]>,
    scissor: Option<[u32; 4]>,
    depth_bias: Option<[u32; 2]>,
    stencil: Option<[u32; 3]>,
    line_width: Option<u32>,
    push: Option<[u8; std::mem::size_of::<Push>()]>,
    buffers: bool,
}

unsafe extern "system" fn debug_callback(
    severity: vk::DebugUtilsMessageSeverityFlagsEXT,
    _types: vk::DebugUtilsMessageTypeFlagsEXT,
    data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
    _user: *mut c_void,
) -> vk::Bool32 {
    let msg = if data.is_null() || (*data).p_message.is_null() {
        "(no message)".into()
    } else {
        CStr::from_ptr((*data).p_message).to_string_lossy()
    };
    if severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::ERROR) {
        crate::count_validation_error();
        log(&format!("VK VALIDATION ERROR: {msg}\n"));
    } else {
        log(&format!("VK validation warning: {msg}\n"));
    }
    vk::FALSE
}

impl Vk {
    pub fn new(init: &Init) -> Result<Vk, String> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let entry = ash::Entry::load().map_err(|e| format!("can't load Vulkan: {e}"))?;

            // instance
            let mut ext_names: Vec<*const c_char> = init.instance_extensions.iter().map(|e| e.as_ptr()).collect();
            let available_layers = entry.enumerate_instance_layer_properties().unwrap_or_default();
            let validation_name = c"VK_LAYER_KHRONOS_validation";
            let want_validation = match init.validation {
                0 => false,
                1 => true,
                _ => cfg!(debug_assertions),
            };
            let have_validation =
                available_layers.iter().any(|l| CStr::from_ptr(l.layer_name.as_ptr()) == validation_name);
            let validation = want_validation && have_validation;
            if want_validation && !have_validation {
                log("q3vk: VK_LAYER_KHRONOS_validation is not installed\n");
            }
            let mut layers: Vec<*const c_char> = Vec::new();
            if validation {
                layers.push(validation_name.as_ptr());
                ext_names.push(ash::ext::debug_utils::NAME.as_ptr());
            }
            let app_name = CString::new("Quake III Arena").unwrap();
            let app = vk::ApplicationInfo::default()
                .application_name(&app_name)
                .application_version(132)
                .engine_name(&app_name)
                .api_version(vk::API_VERSION_1_1);
            let ici = vk::InstanceCreateInfo::default()
                .application_info(&app)
                .enabled_layer_names(&layers)
                .enabled_extension_names(&ext_names);
            let instance = entry.create_instance(&ici, None).map_err(|e| format!("vkCreateInstance: {e}"))?;

            let debug = if validation {
                let dfn = ash::ext::debug_utils::Instance::new(&entry, &instance);
                let info = vk::DebugUtilsMessengerCreateInfoEXT::default()
                    .message_severity(
                        vk::DebugUtilsMessageSeverityFlagsEXT::ERROR | vk::DebugUtilsMessageSeverityFlagsEXT::WARNING,
                    )
                    .message_type(
                        vk::DebugUtilsMessageTypeFlagsEXT::GENERAL
                            | vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION
                            | vk::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE,
                    )
                    .pfn_user_callback(Some(debug_callback));
                let m = dfn
                    .create_debug_utils_messenger(&info, None)
                    .map_err(|e| format!("vkCreateDebugUtilsMessengerEXT: {e}"))?;
                log("q3vk: Khronos validation layer enabled\n");
                Some((dfn, m))
            } else {
                None
            };

            // surface, from the window system through the caller
            let Some(surface) = (init.create_surface)(instance.handle()) else {
                return Err("could not create a Vulkan surface for the window".into());
            };
            let surface_fn = ash::khr::surface::Instance::new(&entry, &instance);

            // device: the first that can present, discrete GPUs first
            let mut devices =
                instance.enumerate_physical_devices().map_err(|e| format!("vkEnumeratePhysicalDevices: {e}"))?;
            devices.sort_by_key(|&d| match instance.get_physical_device_properties(d).device_type {
                vk::PhysicalDeviceType::DISCRETE_GPU => 0,
                vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
                vk::PhysicalDeviceType::VIRTUAL_GPU => 2,
                vk::PhysicalDeviceType::CPU => 3,
                _ => 4,
            });
            let mut chosen = None;
            for &d in &devices {
                let families = instance.get_physical_device_queue_family_properties(d);
                for (i, f) in families.iter().enumerate() {
                    if f.queue_flags.contains(vk::QueueFlags::GRAPHICS)
                        && surface_fn.get_physical_device_surface_support(d, i as u32, surface).unwrap_or(false)
                    {
                        chosen = Some((d, i as u32));
                        break;
                    }
                }
                if chosen.is_some() {
                    break;
                }
            }
            let (phys, queue_family) = chosen.ok_or("no Vulkan device can present to the window")?;
            let props = instance.get_physical_device_properties(phys);
            let features = instance.get_physical_device_features(phys);
            let dev_exts = instance.enumerate_device_extension_properties(phys).unwrap_or_default();
            let has_ext = |n: &CStr| dev_exts.iter().any(|e| CStr::from_ptr(e.extension_name.as_ptr()) == n);
            let depth_clip_control = has_ext(ash::ext::depth_clip_control::NAME);
            log(&format!(
                "q3vk: device {} (Vulkan {}.{}.{}), depth clip control {}\n",
                CStr::from_ptr(props.device_name.as_ptr()).to_string_lossy(),
                vk::api_version_major(props.api_version),
                vk::api_version_minor(props.api_version),
                vk::api_version_patch(props.api_version),
                if depth_clip_control { "yes" } else { "no" }
            ));

            let enabled = vk::PhysicalDeviceFeatures {
                shader_clip_distance: features.shader_clip_distance,
                fill_mode_non_solid: features.fill_mode_non_solid,
                wide_lines: features.wide_lines,
                ..Default::default()
            };
            let prio = [1.0f32];
            let qci = [vk::DeviceQueueCreateInfo::default().queue_family_index(queue_family).queue_priorities(&prio)];
            let mut dexts: Vec<*const c_char> = vec![ash::khr::swapchain::NAME.as_ptr()];
            let mut dcc = vk::PhysicalDeviceDepthClipControlFeaturesEXT::default().depth_clip_control(true);
            let mut dci = vk::DeviceCreateInfo::default().queue_create_infos(&qci).enabled_features(&enabled);
            if depth_clip_control {
                dexts.push(ash::ext::depth_clip_control::NAME.as_ptr());
                dci = dci.push_next(&mut dcc);
            }
            dci = dci.enabled_extension_names(&dexts);
            let device = instance.create_device(phys, &dci, None).map_err(|e| format!("vkCreateDevice: {e}"))?;
            let queue = device.get_device_queue(queue_family, 0);
            let swapchain_fn = ash::khr::swapchain::Device::new(&instance, &device);
            let mem_props = instance.get_physical_device_memory_properties(phys);

            let mut v = Vk {
                _entry: entry,
                instance,
                debug,
                surface_fn,
                surface,
                phys,
                device,
                queue,
                queue_family,
                swapchain_fn,
                swapchain: vk::SwapchainKHR::null(),
                swap_images: Vec::new(),
                swap_extent: vk::Extent2D::default(),
                swap_format: vk::Format::UNDEFINED,
                swap_interval: init.swap_interval,
                present_done: Vec::new(),
                acquired: [vk::Semaphore::null(); 2],
                mem_props,
                props,
                wide_lines: features.wide_lines != 0,
                depth_clip_control,
                width: init.width as u32,
                height: init.height as u32,
                color: GpuImage::null(),
                depth: GpuImage::null(),
                depth_format: vk::Format::UNDEFINED,
                render_pass: vk::RenderPass::null(),
                framebuffer: vk::Framebuffer::null(),
                cmd_pool: vk::CommandPool::null(),
                cmd: vk::CommandBuffer::null(),
                cmds: [vk::CommandBuffer::null(); 2],
                fences: [vk::Fence::null(); 2],
                slot_serial: [0; 2],
                slot: 0,
                ring_slot: usize::MAX,
                submits: 0,
                completed: 0,
                recording: false,
                in_pass: false,
                pending_present: None,
                vertices: Ring::null(),
                indices: Ring::null(),
                staging: Ring::null(),
                readback: Ring::null(),
                set_layout: vk::DescriptorSetLayout::null(),
                pipe_layout: vk::PipelineLayout::null(),
                pools: Vec::new(),
                vert: vk::ShaderModule::null(),
                frag: vk::ShaderModule::null(),
                pipelines: HashMap::new(),
                samplers: HashMap::new(),
                garbage: Vec::new(),
                white: Texture::new(),
                bound_pipe: vk::Pipeline::null(),
                bound_sets: [vk::DescriptorSet::null(); 2],
                bound_dyn: DynState::default(),
                gamma: None,
                gamma_on: false,
            };
            v.create_objects()?;
            v.create_swapchain()?;
            Ok(v)
        }
    }

    fn find_memory(&self, bits: u32, want: vk::MemoryPropertyFlags) -> Option<u32> {
        (0..self.mem_props.memory_type_count)
            .find(|&i| bits & (1 << i) != 0 && self.mem_props.memory_types[i as usize].property_flags.contains(want))
    }

    fn alloc(&self, req: vk::MemoryRequirements, want: vk::MemoryPropertyFlags) -> Result<vk::DeviceMemory, String> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let ty = self.find_memory(req.memory_type_bits, want).ok_or("no suitable memory type")?;
            let info = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(ty);
            self.device.allocate_memory(&info, None).map_err(|e| format!("vkAllocateMemory: {e}"))
        }
    }

    fn make_ring(&self, size: u64, usage: vk::BufferUsageFlags, cached: bool) -> Result<Ring, String> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let info = vk::BufferCreateInfo::default().size(size).usage(usage);
            let buffer = self.device.create_buffer(&info, None).map_err(|e| format!("vkCreateBuffer: {e}"))?;
            let req = self.device.get_buffer_memory_requirements(buffer);
            let host = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let mem = if cached {
                self.alloc(req, host | vk::MemoryPropertyFlags::HOST_CACHED).or_else(|_| self.alloc(req, host))?
            } else {
                self.alloc(req, host)?
            };
            self.device.bind_buffer_memory(buffer, mem, 0).map_err(|e| e.to_string())?;
            let ptr = self
                .device
                .map_memory(mem, 0, size, vk::MemoryMapFlags::empty())
                .map_err(|e| format!("vkMapMemory: {e}"))? as *mut u8;
            Ok(Ring { buffer, mem, ptr, size, used: 0, end: size })
        }
    }

    fn make_image(
        &self,
        width: u32,
        height: u32,
        levels: u32,
        format: vk::Format,
        usage: vk::ImageUsageFlags,
        aspect: vk::ImageAspectFlags,
        swizzle_alpha_one: bool,
    ) -> Result<GpuImage, String> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(vk::Extent3D { width, height, depth: 1 })
                .mip_levels(levels)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage)
                .initial_layout(vk::ImageLayout::UNDEFINED);
            let image = self.device.create_image(&info, None).map_err(|e| format!("vkCreateImage: {e}"))?;
            let req = self.device.get_image_memory_requirements(image);
            let mem = self.alloc(req, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
            self.device.bind_image_memory(image, mem, 0).map_err(|e| e.to_string())?;
            let comps = vk::ComponentMapping {
                r: vk::ComponentSwizzle::IDENTITY,
                g: vk::ComponentSwizzle::IDENTITY,
                b: vk::ComponentSwizzle::IDENTITY,
                a: if swizzle_alpha_one { vk::ComponentSwizzle::ONE } else { vk::ComponentSwizzle::IDENTITY },
            };
            let vinfo = vk::ImageViewCreateInfo::default()
                .image(image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .components(comps)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: aspect,
                    base_mip_level: 0,
                    level_count: levels,
                    base_array_layer: 0,
                    layer_count: 1,
                });
            let view = self.device.create_image_view(&vinfo, None).map_err(|e| format!("vkCreateImageView: {e}"))?;
            Ok(GpuImage { image, mem, view, width, height, levels, has_alpha: !swizzle_alpha_one })
        }
    }

    fn destroy_image(&self, i: &GpuImage) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            if i.image != vk::Image::null() {
                self.device.destroy_image_view(i.view, None);
                self.device.destroy_image(i.image, None);
                self.device.free_memory(i.mem, None);
            }
        }
    }

    fn create_objects(&mut self) -> Result<(), String> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let d = &self.device;

            // depth/stencil: 24-bit depth as the GL visual had, if we can
            let ds_usage = vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT | vk::FormatFeatureFlags::TRANSFER_SRC;
            self.depth_format = [vk::Format::D24_UNORM_S8_UINT, vk::Format::D32_SFLOAT_S8_UINT]
                .into_iter()
                .find(|&f| {
                    self.instance
                        .get_physical_device_format_properties(self.phys, f)
                        .optimal_tiling_features
                        .contains(ds_usage)
                })
                .ok_or("no depth/stencil format")?;

            // render pass: everything kept between passes
            let atts = [
                vk::AttachmentDescription::default()
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::LOAD)
                    .store_op(vk::AttachmentStoreOp::STORE)
                    .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                    .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .initial_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                    .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
                vk::AttachmentDescription::default()
                    .format(self.depth_format)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::LOAD)
                    .store_op(vk::AttachmentStoreOp::STORE)
                    .stencil_load_op(vk::AttachmentLoadOp::LOAD)
                    .stencil_store_op(vk::AttachmentStoreOp::STORE)
                    .initial_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
                    .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
            ];
            let color_ref =
                [vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL }];
            let depth_ref =
                vk::AttachmentReference { attachment: 1, layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
            let subpass = [vk::SubpassDescription::default()
                .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                .color_attachments(&color_ref)
                .depth_stencil_attachment(&depth_ref)];
            // order against copies, uploads and the previous pass
            let all = vk::PipelineStageFlags::ALL_COMMANDS;
            let deps = [
                vk::SubpassDependency::default()
                    .src_subpass(vk::SUBPASS_EXTERNAL)
                    .dst_subpass(0)
                    .src_stage_mask(all)
                    .dst_stage_mask(all)
                    .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
                    .dst_access_mask(vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE),
                vk::SubpassDependency::default()
                    .src_subpass(0)
                    .dst_subpass(vk::SUBPASS_EXTERNAL)
                    .src_stage_mask(all)
                    .dst_stage_mask(all)
                    .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
                    .dst_access_mask(vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE),
            ];
            let rpi = vk::RenderPassCreateInfo::default().attachments(&atts).subpasses(&subpass).dependencies(&deps);
            self.render_pass = d.create_render_pass(&rpi, None).map_err(|e| format!("vkCreateRenderPass: {e}"))?;

            // commands and sync
            let cpi = vk::CommandPoolCreateInfo::default()
                .queue_family_index(self.queue_family)
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
            self.cmd_pool = d.create_command_pool(&cpi, None).map_err(|e| e.to_string())?;
            let cbi = vk::CommandBufferAllocateInfo::default()
                .command_pool(self.cmd_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(2);
            let cmds = d.allocate_command_buffers(&cbi).map_err(|e| e.to_string())?;
            self.cmds = [cmds[0], cmds[1]];
            self.cmd = self.cmds[0];
            for i in 0..2 {
                self.fences[i] = d.create_fence(&vk::FenceCreateInfo::default(), None).map_err(|e| e.to_string())?;
                self.acquired[i] =
                    d.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).map_err(|e| e.to_string())?;
            }

            // buffers
            self.vertices = self.make_ring(RING_VERTEX_BYTES, vk::BufferUsageFlags::VERTEX_BUFFER, false)?;
            self.indices = self.make_ring(RING_INDEX_BYTES, vk::BufferUsageFlags::INDEX_BUFFER, false)?;
            self.staging = self.make_ring(RING_STAGING_BYTES, vk::BufferUsageFlags::TRANSFER_SRC, false)?;

            // descriptors and pipeline layout
            let bindings = [vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
            let dsl = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
            let d = &self.device;
            self.set_layout = d.create_descriptor_set_layout(&dsl, None).map_err(|e| e.to_string())?;
            let layouts = [self.set_layout, self.set_layout];
            let ranges = [vk::PushConstantRange {
                stage_flags: vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                offset: 0,
                size: std::mem::size_of::<Push>() as u32,
            }];
            let pli = vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts).push_constant_ranges(&ranges);
            self.pipe_layout = d.create_pipeline_layout(&pli, None).map_err(|e| e.to_string())?;

            let vert = include_bytes!(concat!(env!("OUT_DIR"), "/fixed.vert.spv"));
            let frag = include_bytes!(concat!(env!("OUT_DIR"), "/fixed.frag.spv"));
            self.vert = self.shader(vert)?;
            self.frag = self.shader(frag)?;

            self.create_targets()?;

            // a white texture for units with nothing bound
            let mut white = Texture::new();
            white.sampler.min = vk::Filter::NEAREST;
            white.sampler.mag = vk::Filter::NEAREST;
            white.sampler.mip = None;
            white.set_level(0, Level { width: 1, height: 1, rgba: vec![255; 4] });
            self.white = white;
            Ok(())
        }
    }

    fn shader(&self, spv: &[u8]) -> Result<vk::ShaderModule, String> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let words: Vec<u32> = spv.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            let info = vk::ShaderModuleCreateInfo::default().code(&words);
            self.device.create_shader_module(&info, None).map_err(|e| format!("vkCreateShaderModule: {e}"))
        }
    }

    /// The offscreen colour and depth/stencil images, cleared, and the
    /// read-back buffer for them.
    fn create_targets(&mut self) -> Result<(), String> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let (w, h) = (self.width, self.height);
            self.color = self.make_image(
                w,
                h,
                1,
                vk::Format::R8G8B8A8_UNORM,
                vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST
                // the gamma pass reads it
                | vk::ImageUsageFlags::SAMPLED,
                vk::ImageAspectFlags::COLOR,
                false,
            )?;
            self.depth = self.make_image(
                w,
                h,
                1,
                self.depth_format,
                vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT
                    | vk::ImageUsageFlags::TRANSFER_SRC
                    | vk::ImageUsageFlags::TRANSFER_DST,
                vk::ImageAspectFlags::DEPTH,
                false,
            )?;
            let views = [self.color.view, self.depth.view];
            let fbi = vk::FramebufferCreateInfo::default()
                .render_pass(self.render_pass)
                .attachments(&views)
                .width(w)
                .height(h)
                .layers(1);
            self.framebuffer =
                self.device.create_framebuffer(&fbi, None).map_err(|e| format!("vkCreateFramebuffer: {e}"))?;
            self.readback =
                self.make_ring((w as u64) * (h as u64) * 4 + 4096, vk::BufferUsageFlags::TRANSFER_DST, true)?;

            // clear them and put them in the layouts the render pass expects
            self.begin_commands();
            let d = &self.device;
            let ds = vk::ImageAspectFlags::DEPTH | vk::ImageAspectFlags::STENCIL;
            barrier(
                d,
                self.cmd,
                self.color.image,
                vk::ImageAspectFlags::COLOR,
                vk::ImageLayout::UNDEFINED,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            );
            barrier(
                d,
                self.cmd,
                self.depth.image,
                ds,
                vk::ImageLayout::UNDEFINED,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            );
            d.cmd_clear_color_image(
                self.cmd,
                self.color.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] },
                &[range(vk::ImageAspectFlags::COLOR, 1)],
            );
            d.cmd_clear_depth_stencil_image(
                self.cmd,
                self.depth.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 },
                &[range(ds, 1)],
            );
            barrier(
                d,
                self.cmd,
                self.color.image,
                vk::ImageAspectFlags::COLOR,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            );
            barrier(
                d,
                self.cmd,
                self.depth.image,
                ds,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            );
            self.flush_and_wait();
            Ok(())
        }
    }

    fn create_swapchain(&mut self) -> Result<(), String> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            // a frame waiting to be shown on the old swapchain is dropped
            self.pending_present = None;
            let caps = self
                .surface_fn
                .get_physical_device_surface_capabilities(self.phys, self.surface)
                .map_err(|e| format!("surface capabilities: {e}"))?;
            let formats = self
                .surface_fn
                .get_physical_device_surface_formats(self.phys, self.surface)
                .map_err(|e| format!("surface formats: {e}"))?;
            let format = formats
                .iter()
                .find(|f| {
                    matches!(f.format, vk::Format::B8G8R8A8_UNORM | vk::Format::R8G8B8A8_UNORM)
                        && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
                })
                .copied()
                .unwrap_or(formats[0]);
            let modes =
                self.surface_fn.get_physical_device_surface_present_modes(self.phys, self.surface).unwrap_or_default();
            let mode = if self.swap_interval != 0 {
                vk::PresentModeKHR::FIFO
            } else if modes.contains(&vk::PresentModeKHR::IMMEDIATE) {
                vk::PresentModeKHR::IMMEDIATE
            } else if modes.contains(&vk::PresentModeKHR::MAILBOX) {
                vk::PresentModeKHR::MAILBOX
            } else {
                vk::PresentModeKHR::FIFO
            };
            let extent = if caps.current_extent.width != u32::MAX {
                caps.current_extent
            } else {
                vk::Extent2D { width: self.width, height: self.height }
            };
            if extent.width == 0 || extent.height == 0 {
                return Ok(()); // minimised: no swapchain until it has a size
            }
            let mut count = caps.min_image_count.max(2);
            if caps.max_image_count != 0 {
                count = count.min(caps.max_image_count);
            }
            let old = self.swapchain;
            let info = vk::SwapchainCreateInfoKHR::default()
                .surface(self.surface)
                .min_image_count(count)
                .image_format(format.format)
                .image_color_space(format.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::COLOR_ATTACHMENT)
                .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                .pre_transform(caps.current_transform)
                .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
                .present_mode(mode)
                .clipped(true)
                .old_swapchain(old);
            self.swapchain =
                self.swapchain_fn.create_swapchain(&info, None).map_err(|e| format!("vkCreateSwapchainKHR: {e}"))?;
            if old != vk::SwapchainKHR::null() {
                self.swapchain_fn.destroy_swapchain(old, None);
            }
            self.swap_images = self.swapchain_fn.get_swapchain_images(self.swapchain).map_err(|e| e.to_string())?;
            for s in self.present_done.drain(..) {
                self.device.destroy_semaphore(s, None);
            }
            for _ in &self.swap_images {
                self.present_done.push(
                    self.device
                        .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
                        .map_err(|e| e.to_string())?,
                );
            }
            self.swap_extent = extent;
            self.swap_format = format.format;
            Ok(())
        }
    }

    pub fn set_swap_interval(&mut self, interval: i32) {
        if interval != self.swap_interval {
            self.swap_interval = interval;
            self.finish();
            let _ = self.create_swapchain();
        }
    }

    // ---- command recording ------------------------------------------------

    /// Start recording if we aren't, in the current slot: wait for the
    /// slot's last submission (the frame before last), then reuse its half
    /// of the rings.
    fn begin_commands(&mut self) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            if self.recording {
                return;
            }
            self.retire(self.slot);
            if self.ring_slot != self.slot {
                self.reset_rings();
            }
            self.cmd = self.cmds[self.slot];
            let _ = self.device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty());
            let bi = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            let _ = self.device.begin_command_buffer(self.cmd, &bi);
            self.recording = true;
            self.bound_pipe = vk::Pipeline::null();
            self.bound_sets = [vk::DescriptorSet::null(); 2];
            self.bound_dyn = DynState::default();
        }
    }

    /// Destroy `g` once everything submitted so far, and what is being
    /// recorded now, has finished drawing.
    fn discard(&mut self, g: Garbage) {
        self.garbage.push((self.submits + 1, g));
    }

    /// Destroy the garbage whose submissions have finished.
    fn collect_garbage(&mut self) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let done = self.completed;
            let (free, keep) = std::mem::take(&mut self.garbage).into_iter().partition(|(serial, _)| *serial <= done);
            self.garbage = keep;
            for (_, g) in free {
                match g {
                    Garbage::Image(i) => self.destroy_image(&i),
                    Garbage::Set(pool, set) => {
                        let _ = self.device.free_descriptor_sets(pool, &[set]);
                    }
                }
            }
        }
    }

    fn begin_pass(&mut self) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            self.begin_commands();
            if self.in_pass {
                return;
            }
            let rbi = vk::RenderPassBeginInfo::default()
                .render_pass(self.render_pass)
                .framebuffer(self.framebuffer)
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: vk::Extent2D { width: self.width, height: self.height },
                });
            self.device.cmd_begin_render_pass(self.cmd, &rbi, vk::SubpassContents::INLINE);
            self.in_pass = true;
            self.bound_pipe = vk::Pipeline::null();
            self.bound_sets = [vk::DescriptorSet::null(); 2];
            self.bound_dyn = DynState::default();
        }
    }

    fn end_pass(&mut self) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            if self.in_pass {
                self.device.cmd_end_render_pass(self.cmd);
                self.in_pass = false;
            }
        }
    }

    /// Submit what is recorded, optionally waiting for and signalling
    /// semaphores; the fence is waited for when recording starts again.
    fn submit(&mut self, wait: Option<vk::Semaphore>, signal: Option<vk::Semaphore>) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            if !self.recording {
                return;
            }
            self.end_pass();
            let _ = self.device.end_command_buffer(self.cmd);
            let cmds = [self.cmd];
            let wait_sems: Vec<vk::Semaphore> = wait.into_iter().collect();
            let wait_stages = vec![vk::PipelineStageFlags::TRANSFER; wait_sems.len()];
            let signal_sems: Vec<vk::Semaphore> = signal.into_iter().collect();
            let si = vk::SubmitInfo::default()
                .command_buffers(&cmds)
                .wait_semaphores(&wait_sems)
                .wait_dst_stage_mask(&wait_stages)
                .signal_semaphores(&signal_sems);
            if let Err(e) = self.device.queue_submit(self.queue, &[si], self.fences[self.slot]) {
                log(&format!("q3vk: vkQueueSubmit: {e}\n"));
            }
            self.submits += 1;
            self.slot_serial[self.slot] = self.submits;
            self.recording = false;
            // the next commands go to the other slot, while this one draws
            self.slot ^= 1;
        }
    }

    /// Submit and wait: afterwards the GPU is idle and every ring is free.
    pub fn flush_and_wait(&mut self) {
        self.submit(None, None);
        self.retire(0);
        self.retire(1);
        self.reset_rings();
    }

    /// Wait for the slot's submission, if it has one not waited for, and
    /// destroy the garbage that is now unused.
    fn retire(&mut self, slot: usize) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let serial = self.slot_serial[slot];
            if serial == 0 {
                return;
            }
            let fence = [self.fences[slot]];
            let _ = self.device.wait_for_fences(&fence, true, u64::MAX);
            let _ = self.device.reset_fences(&fence);
            self.slot_serial[slot] = 0;
            // one queue: everything submitted before it has finished too
            self.completed = self.completed.max(serial);
            self.collect_garbage();
        }
    }

    /// Hand out the current slot's halves of the rings from the start; the
    /// slot's last submission must have been waited for.
    fn reset_rings(&mut self) {
        self.vertices.reset(self.slot);
        self.indices.reset(self.slot);
        self.staging.reset(self.slot);
        self.ring_slot = self.slot;
    }

    /// Present the frame the last swap() submitted. swap() presents it just
    /// before it submits the next frame, rather than right away: a software
    /// Vulkan (lavapipe) waits in vkQueuePresentKHR until the frame is
    /// drawn, so presenting at once would keep the CPU from starting the
    /// next frame while the last one draws.
    fn present_pending(&mut self) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let Some(index) = self.pending_present.take() else {
                return;
            };
            if self.swapchain == vk::SwapchainKHR::null() {
                return;
            }
            let sems = [self.present_done[index as usize]];
            let chains = [self.swapchain];
            let idxs = [index];
            let pi = vk::PresentInfoKHR::default().wait_semaphores(&sems).swapchains(&chains).image_indices(&idxs);
            match self.swapchain_fn.queue_present(self.queue, &pi) {
                Ok(false) => {}
                Ok(true) | Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    let _ = self.device.device_wait_idle();
                    let _ = self.create_swapchain();
                }
                Err(e) => log(&format!("q3vk: vkQueuePresentKHR: {e}\n")),
            }
        }
    }

    pub fn finish(&mut self) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            self.flush_and_wait();
            let _ = self.device.device_wait_idle();
        }
    }

    // ---- textures -----------------------------------------------------------

    /// Copy bytes into the staging ring, flushing if it is full.
    fn stage(&mut self, data: &[u8]) -> Option<u64> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let len = data.len() as u64;
            if len > self.staging.capacity() {
                log("q3vk: texture too big for the staging buffer\n");
                return None;
            }
            let off = match self.staging.alloc(len, 16) {
                Some(o) => o,
                None => {
                    self.flush_and_wait();
                    self.staging.alloc(len, 16)?
                }
            };
            std::ptr::copy_nonoverlapping(data.as_ptr(), self.staging.ptr.add(off as usize), data.len());
            Some(off)
        }
    }

    /// Make the texture's image current: build it from pending levels, apply
    /// sub-image updates, and refresh its descriptor set. Must be called
    /// outside a render pass.
    fn realize(&mut self, t: &mut Texture) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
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
                let reuse = t
                    .image
                    .as_ref()
                    .is_some_and(|i| i.width == w && i.height == h && i.levels == levels && i.has_alpha == t.has_alpha);
                if !reuse {
                    if let Some(old) = t.image.take() {
                        self.discard(Garbage::Image(old));
                    }
                    match self.make_image(
                        w,
                        h,
                        levels,
                        vk::Format::R8G8B8A8_UNORM,
                        vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
                        vk::ImageAspectFlags::COLOR,
                        !t.has_alpha,
                    ) {
                        Ok(i) => t.image = Some(i),
                        Err(e) => {
                            log(&format!("q3vk: texture {w}x{h}: {e}\n"));
                            t.pending.clear();
                            return;
                        }
                    }
                    t.set_sampler = None; // new view: new descriptor
                }
                let img = t.image.as_ref().unwrap().image;
                let pending = std::mem::take(&mut t.pending);
                self.begin_commands();
                barrier(
                    &self.device,
                    self.cmd,
                    img,
                    vk::ImageAspectFlags::COLOR,
                    if reuse { vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL } else { vk::ImageLayout::UNDEFINED },
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                );
                for (lvl, l) in pending.iter().take(levels as usize).enumerate() {
                    let l = l.as_ref().unwrap();
                    if let Some(off) = self.stage(&l.rgba) {
                        self.begin_commands();
                        let region = vk::BufferImageCopy::default()
                            .buffer_offset(off)
                            .image_subresource(vk::ImageSubresourceLayers {
                                aspect_mask: vk::ImageAspectFlags::COLOR,
                                mip_level: lvl as u32,
                                base_array_layer: 0,
                                layer_count: 1,
                            })
                            .image_extent(vk::Extent3D { width: l.width, height: l.height, depth: 1 });
                        self.device.cmd_copy_buffer_to_image(
                            self.cmd,
                            self.staging.buffer,
                            img,
                            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                            &[region],
                        );
                    }
                }
                barrier(
                    &self.device,
                    self.cmd,
                    img,
                    vk::ImageAspectFlags::COLOR,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                );
            }
            if !t.sub_updates.is_empty() {
                if let Some(gi) = &t.image {
                    let img = gi.image;
                    let (iw, ih) = (gi.width as i32, gi.height as i32);
                    let updates = std::mem::take(&mut t.sub_updates);
                    self.begin_commands();
                    barrier(
                        &self.device,
                        self.cmd,
                        img,
                        vk::ImageAspectFlags::COLOR,
                        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    );
                    for (x, y, l) in updates {
                        if x < 0 || y < 0 || x + l.width as i32 > iw || y + l.height as i32 > ih {
                            continue;
                        }
                        if let Some(off) = self.stage(&l.rgba) {
                            self.begin_commands();
                            let region = vk::BufferImageCopy::default()
                                .buffer_offset(off)
                                .image_subresource(vk::ImageSubresourceLayers {
                                    aspect_mask: vk::ImageAspectFlags::COLOR,
                                    mip_level: 0,
                                    base_array_layer: 0,
                                    layer_count: 1,
                                })
                                .image_offset(vk::Offset3D { x, y, z: 0 })
                                .image_extent(vk::Extent3D { width: l.width, height: l.height, depth: 1 });
                            self.device.cmd_copy_buffer_to_image(
                                self.cmd,
                                self.staging.buffer,
                                img,
                                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                                &[region],
                            );
                        }
                    }
                    barrier(
                        &self.device,
                        self.cmd,
                        img,
                        vk::ImageAspectFlags::COLOR,
                        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    );
                } else {
                    t.sub_updates.clear();
                }
            }
            // descriptor for the image with its current sampler
            if let Some(gi) = &t.image {
                if t.set_sampler != Some(t.sampler) || t.set == vk::DescriptorSet::null() {
                    let view = gi.view;
                    if t.set != vk::DescriptorSet::null() {
                        // a draw recorded earlier may still use the old set
                        self.discard(Garbage::Set(t.set_pool, t.set));
                    }
                    let sampler = self.sampler(t.sampler);
                    let (pool, set) = self.alloc_set();
                    let info = [vk::DescriptorImageInfo {
                        sampler,
                        image_view: view,
                        image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    }];
                    let w = [vk::WriteDescriptorSet::default()
                        .dst_set(set)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                        .image_info(&info)];
                    self.device.update_descriptor_sets(&w, &[]);
                    t.set = set;
                    t.set_pool = pool;
                    t.set_sampler = Some(t.sampler);
                }
            }
        }
    }

    /// Retire a texture's GPU objects once the GPU is done with them.
    pub fn delete_texture(&mut self, t: Texture) {
        if let Some(i) = t.image {
            self.discard(Garbage::Image(i));
        }
        if t.set != vk::DescriptorSet::null() {
            self.discard(Garbage::Set(t.set_pool, t.set));
        }
    }

    fn sampler(&mut self, k: SamplerKey) -> vk::Sampler {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            if let Some(&s) = self.samplers.get(&k) {
                return s;
            }
            let (mip_mode, max_lod) = match k.mip {
                Some(m) => (m, vk::LOD_CLAMP_NONE),
                // GL without mipmapping samples level 0 only
                None => (vk::SamplerMipmapMode::NEAREST, 0.25),
            };
            let info = vk::SamplerCreateInfo::default()
                .mag_filter(k.mag)
                .min_filter(k.min)
                .mipmap_mode(mip_mode)
                .address_mode_u(k.wrap_s)
                .address_mode_v(k.wrap_t)
                .address_mode_w(vk::SamplerAddressMode::REPEAT)
                .min_lod(0.0)
                .max_lod(max_lod)
                .border_color(if k.border_white {
                    vk::BorderColor::FLOAT_OPAQUE_WHITE
                } else {
                    vk::BorderColor::FLOAT_TRANSPARENT_BLACK
                });
            let s = self.device.create_sampler(&info, None).unwrap_or_default();
            self.samplers.insert(k, s);
            s
        }
    }

    fn alloc_set(&mut self) -> (vk::DescriptorPool, vk::DescriptorSet) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let layouts = [self.set_layout];
            for &pool in self.pools.iter().rev() {
                let ai = vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts);
                if let Ok(s) = self.device.allocate_descriptor_sets(&ai) {
                    return (pool, s[0]);
                }
            }
            let sizes =
                [vk::DescriptorPoolSize { ty: vk::DescriptorType::COMBINED_IMAGE_SAMPLER, descriptor_count: 4096 }];
            let pi = vk::DescriptorPoolCreateInfo::default()
                .max_sets(4096)
                .pool_sizes(&sizes)
                .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET);
            let pool = self.device.create_descriptor_pool(&pi, None).unwrap_or_default();
            self.pools.push(pool);
            let ai = vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts);
            let set = self.device.allocate_descriptor_sets(&ai).map(|s| s[0]).unwrap_or_default();
            (pool, set)
        }
    }

    // ---- pipelines ----------------------------------------------------------

    fn pipeline(&mut self, k: PipeKey) -> vk::Pipeline {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            if let Some(&p) = self.pipelines.get(&k) {
                return p;
            }
            let entry = c"main";
            let stages = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(self.vert)
                    .name(entry),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(self.frag)
                    .name(entry),
            ];
            let binding = [vk::VertexInputBindingDescription {
                binding: 0,
                stride: std::mem::size_of::<Vertex>() as u32,
                input_rate: vk::VertexInputRate::VERTEX,
            }];
            let attrs = [
                vk::VertexInputAttributeDescription {
                    location: 0,
                    binding: 0,
                    format: vk::Format::R32G32B32_SFLOAT,
                    offset: 0,
                },
                vk::VertexInputAttributeDescription {
                    location: 1,
                    binding: 0,
                    format: vk::Format::R32G32B32A32_SFLOAT,
                    offset: 12,
                },
                vk::VertexInputAttributeDescription {
                    location: 2,
                    binding: 0,
                    format: vk::Format::R32G32_SFLOAT,
                    offset: 28,
                },
                vk::VertexInputAttributeDescription {
                    location: 3,
                    binding: 0,
                    format: vk::Format::R32G32_SFLOAT,
                    offset: 36,
                },
            ];
            let vi = vk::PipelineVertexInputStateCreateInfo::default()
                .vertex_binding_descriptions(&binding)
                .vertex_attribute_descriptions(&attrs);
            let ia = vk::PipelineInputAssemblyStateCreateInfo::default().topology(if k.lines {
                vk::PrimitiveTopology::LINE_LIST
            } else {
                vk::PrimitiveTopology::TRIANGLE_LIST
            });
            let mut clip_control =
                vk::PipelineViewportDepthClipControlCreateInfoEXT::default().negative_one_to_one(true);
            let mut vp = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
            if self.depth_clip_control {
                vp = vp.push_next(&mut clip_control);
            }
            let rs = vk::PipelineRasterizationStateCreateInfo::default()
                .polygon_mode(if k.polygon_line { vk::PolygonMode::LINE } else { vk::PolygonMode::FILL })
                .cull_mode(k.cull)
                // the viewport flips y, so GL's counter-clockwise stays front
                .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
                .depth_bias_enable(k.depth_bias)
                .line_width(1.0);
            let ms =
                vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let st = |s: &StencilKey| vk::StencilOpState {
                fail_op: s.fail,
                pass_op: s.zpass,
                depth_fail_op: s.zfail,
                compare_op: s.func,
                compare_mask: 0,
                write_mask: 0,
                reference: 0,
            };
            let stencil = k.stencil.map(|s| st(&s)).unwrap_or_default();
            let ds = vk::PipelineDepthStencilStateCreateInfo::default()
                .depth_test_enable(k.depth_test)
                .depth_write_enable(k.depth_test && k.depth_write)
                .depth_compare_op(k.depth_op)
                .stencil_test_enable(k.stencil.is_some())
                .front(stencil)
                .back(stencil);
            let (src, dst) = k.blend.unwrap_or((vk::BlendFactor::ONE, vk::BlendFactor::ZERO));
            let cb_att = [vk::PipelineColorBlendAttachmentState {
                blend_enable: k.blend.is_some() as u32,
                src_color_blend_factor: src,
                dst_color_blend_factor: dst,
                color_blend_op: vk::BlendOp::ADD,
                src_alpha_blend_factor: alpha_factor(src),
                dst_alpha_blend_factor: alpha_factor(dst),
                alpha_blend_op: vk::BlendOp::ADD,
                color_write_mask: vk::ColorComponentFlags::from_raw(k.color_mask as u32),
            }];
            let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&cb_att);
            let mut dyns = vec![
                vk::DynamicState::VIEWPORT,
                vk::DynamicState::SCISSOR,
                vk::DynamicState::DEPTH_BIAS,
                vk::DynamicState::STENCIL_REFERENCE,
                vk::DynamicState::STENCIL_COMPARE_MASK,
                vk::DynamicState::STENCIL_WRITE_MASK,
            ];
            if self.wide_lines {
                dyns.push(vk::DynamicState::LINE_WIDTH);
            }
            let dy = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyns);
            let gpi = [vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vi)
                .input_assembly_state(&ia)
                .viewport_state(&vp)
                .rasterization_state(&rs)
                .multisample_state(&ms)
                .depth_stencil_state(&ds)
                .color_blend_state(&cb)
                .dynamic_state(&dy)
                .layout(self.pipe_layout)
                .render_pass(self.render_pass)
                .subpass(0)];
            let p = match self.device.create_graphics_pipelines(vk::PipelineCache::null(), &gpi, None) {
                Ok(p) => p[0],
                Err((_, e)) => {
                    log(&format!("q3vk: vkCreateGraphicsPipelines: {e}\n"));
                    vk::Pipeline::null()
                }
            };
            self.pipelines.insert(k, p);
            p
        }
    }

    // ---- drawing ------------------------------------------------------------

    /// Draw indexed triangles or lines with the given state.
    pub fn draw(&mut self, st: &DrawState, verts: &[Vertex], idx: &[u32], textures: &mut HashMap<u32, Texture>) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            if verts.is_empty() || idx.is_empty() {
                return;
            }
            // textures first: their uploads can't happen inside a render pass
            let mut sets = [vk::DescriptorSet::null(); 2];
            for unit in 0..2 {
                let enabled = (st.push.flags >> (unit * 4)) & 1 != 0;
                let tex = if enabled { st.textures[unit] } else { None };
                let t = tex.and_then(|n| textures.get_mut(&n));
                let set = match t {
                    Some(t) => {
                        if t.pending.first().is_some_and(|l| l.is_some())
                            || !t.sub_updates.is_empty()
                            || t.set_sampler != Some(t.sampler)
                        {
                            self.end_pass();
                            self.realize(t);
                        }
                        t.set
                    }
                    None => vk::DescriptorSet::null(),
                };
                sets[unit] = if set == vk::DescriptorSet::null() {
                    if self.white.set == vk::DescriptorSet::null() {
                        self.end_pass();
                        let mut w = std::mem::replace(&mut self.white, Texture::new());
                        self.realize(&mut w);
                        self.white = w;
                    }
                    self.white.set
                } else {
                    set
                };
            }

            // vertices and indices into the rings
            let vbytes = std::mem::size_of_val(verts) as u64;
            let ibytes = std::mem::size_of_val(idx) as u64;
            if vbytes > self.vertices.capacity() || ibytes > self.indices.capacity() {
                log("q3vk: draw too big\n");
                return;
            }
            self.begin_commands();
            // vertices at a multiple of their size, so the draw can address
            // them with vertexOffset in a buffer bound once
            let stride = std::mem::size_of::<Vertex>() as u64;
            let (voff, ioff) = match (self.vertices.alloc_stride(vbytes, stride), self.indices.alloc(ibytes, 4)) {
                (Some(v), Some(i)) => (v, i),
                _ => {
                    // rings full: finish this batch and start over
                    self.flush_and_wait();
                    self.begin_commands();
                    (self.vertices.alloc_stride(vbytes, stride).unwrap(), self.indices.alloc(ibytes, 4).unwrap())
                }
            };
            std::ptr::copy_nonoverlapping(
                verts.as_ptr() as *const u8,
                self.vertices.ptr.add(voff as usize),
                vbytes as usize,
            );
            std::ptr::copy_nonoverlapping(
                idx.as_ptr() as *const u8,
                self.indices.ptr.add(ioff as usize),
                ibytes as usize,
            );

            let pipe = self.pipeline(st.key);
            if pipe == vk::Pipeline::null() {
                return;
            }
            self.begin_pass();
            let d = &self.device;
            if self.bound_pipe != pipe {
                d.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::GRAPHICS, pipe);
                self.bound_pipe = pipe;
            }
            if self.bound_sets != sets {
                d.cmd_bind_descriptor_sets(self.cmd, vk::PipelineBindPoint::GRAPHICS, self.pipe_layout, 0, &sets, &[]);
                self.bound_sets = sets;
            }
            let b = &mut self.bound_dyn;
            let vp = &st.viewport;
            let viewport = [vp.x, vp.y, vp.width, vp.height, vp.min_depth, vp.max_depth].map(f32::to_bits);
            if b.viewport != Some(viewport) {
                d.cmd_set_viewport(self.cmd, 0, &[st.viewport]);
                b.viewport = Some(viewport);
            }
            let sc = &st.scissor;
            let scissor = [sc.offset.x as u32, sc.offset.y as u32, sc.extent.width, sc.extent.height];
            if b.scissor != Some(scissor) {
                d.cmd_set_scissor(self.cmd, 0, &[st.scissor]);
                b.scissor = Some(scissor);
            }
            let bias = [st.depth_bias.0.to_bits(), st.depth_bias.1.to_bits()];
            if b.depth_bias != Some(bias) {
                d.cmd_set_depth_bias(self.cmd, st.depth_bias.1, 0.0, st.depth_bias.0);
                b.depth_bias = Some(bias);
            }
            let stencil = [st.stencil_ref, st.stencil_compare_mask, st.stencil_write_mask];
            if b.stencil != Some(stencil) {
                d.cmd_set_stencil_reference(self.cmd, vk::StencilFaceFlags::FRONT_AND_BACK, st.stencil_ref);
                d.cmd_set_stencil_compare_mask(self.cmd, vk::StencilFaceFlags::FRONT_AND_BACK, st.stencil_compare_mask);
                d.cmd_set_stencil_write_mask(self.cmd, vk::StencilFaceFlags::FRONT_AND_BACK, st.stencil_write_mask);
                b.stencil = Some(stencil);
            }
            if self.wide_lines && b.line_width != Some(st.line_width.to_bits()) {
                d.cmd_set_line_width(self.cmd, st.line_width);
                b.line_width = Some(st.line_width.to_bits());
            }
            let push: [u8; std::mem::size_of::<Push>()] = std::mem::transmute(st.push);
            if b.push != Some(push) {
                d.cmd_push_constants(
                    self.cmd,
                    self.pipe_layout,
                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                    0,
                    &push,
                );
                b.push = Some(push);
            }
            if !b.buffers {
                d.cmd_bind_vertex_buffers(self.cmd, 0, &[self.vertices.buffer], &[0]);
                d.cmd_bind_index_buffer(self.cmd, self.indices.buffer, 0, vk::IndexType::UINT32);
                b.buffers = true;
            }
            d.cmd_draw_indexed(self.cmd, idx.len() as u32, 1, (ioff / 4) as u32, (voff / stride) as i32, 0);
        }
    }

    /// glClear inside the scissor rectangle.
    pub fn clear(&mut self, rect: vk::Rect2D, color: Option<[f32; 4]>, depth: Option<f32>, stencil: Option<u32>) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            if rect.extent.width == 0 || rect.extent.height == 0 {
                return;
            }
            self.begin_pass();
            let mut atts = Vec::new();
            if let Some(c) = color {
                atts.push(vk::ClearAttachment {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    color_attachment: 0,
                    clear_value: vk::ClearValue { color: vk::ClearColorValue { float32: c } },
                });
            }
            let mut aspect = vk::ImageAspectFlags::empty();
            if depth.is_some() {
                aspect |= vk::ImageAspectFlags::DEPTH;
            }
            if stencil.is_some() {
                aspect |= vk::ImageAspectFlags::STENCIL;
            }
            if !aspect.is_empty() {
                atts.push(vk::ClearAttachment {
                    aspect_mask: aspect,
                    color_attachment: 0,
                    clear_value: vk::ClearValue {
                        depth_stencil: vk::ClearDepthStencilValue {
                            depth: depth.unwrap_or(1.0),
                            stencil: stencil.unwrap_or(0),
                        },
                    },
                });
            }
            if atts.is_empty() {
                return;
            }
            let r = [vk::ClearRect { rect, base_array_layer: 0, layer_count: 1 }];
            self.device.cmd_clear_attachments(self.cmd, &atts, &r);
        }
    }

    /// Read a rectangle of the offscreen frame: colour as RGBA8, stencil as
    /// one byte; rows top-down, y from the top.
    pub fn read(&mut self, x: u32, y: u32, w: u32, h: u32, kind: ReadKind) -> Vec<u8> {
        let (x, y) = (x.min(self.width), y.min(self.height));
        let (w, h) = (w.min(self.width - x), h.min(self.height - y));
        if w == 0 || h == 0 {
            return Vec::new();
        }
        let ds = vk::ImageAspectFlags::DEPTH | vk::ImageAspectFlags::STENCIL;
        let (img, aspect, barrier_aspect, layout) = match kind {
            ReadKind::Color => (
                self.color.image,
                vk::ImageAspectFlags::COLOR,
                vk::ImageAspectFlags::COLOR,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            ),
            ReadKind::Stencil => {
                (self.depth.image, vk::ImageAspectFlags::STENCIL, ds, vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
            }
        };
        let texel = if kind == ReadKind::Stencil { 1 } else { 4 };
        self.read_image(img, aspect, barrier_aspect, layout, (x, y, w, h), texel)
    }

    /// Copy a rectangle of one aspect of an image, in the given layout, to
    /// the read-back buffer and return its bytes.
    fn read_image(
        &mut self,
        img: vk::Image,
        aspect: vk::ImageAspectFlags,
        barrier_aspect: vk::ImageAspectFlags,
        layout: vk::ImageLayout,
        (x, y, w, h): (u32, u32, u32, u32),
        texel: usize,
    ) -> Vec<u8> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            self.begin_commands();
            self.end_pass();
            barrier(&self.device, self.cmd, img, barrier_aspect, layout, vk::ImageLayout::TRANSFER_SRC_OPTIMAL);
            let region = vk::BufferImageCopy::default()
                .buffer_offset(0)
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: aspect,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_offset(vk::Offset3D { x: x as i32, y: y as i32, z: 0 })
                .image_extent(vk::Extent3D { width: w, height: h, depth: 1 });
            self.device.cmd_copy_image_to_buffer(
                self.cmd,
                img,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                self.readback.buffer,
                &[region],
            );
            barrier(&self.device, self.cmd, img, barrier_aspect, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, layout);
            self.flush_and_wait();
            std::slice::from_raw_parts(self.readback.ptr, (w * h) as usize * texel).to_vec()
        }
    }

    /// Show the frame: blit the offscreen colour, through the gamma ramp if
    /// one is set, to a swapchain image in the same submission as the
    /// frame's drawing. The image is presented by the next swap(), so the
    /// frame draws while the next one is recorded.
    pub fn swap(&mut self) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            // recording implies this slot's previous submission has been waited
            // for, so the slot's acquire semaphore is free again
            self.begin_commands();
            // the previous frame, drawn (or drawing) while this one was recorded
            self.present_pending();
            if self.swapchain == vk::SwapchainKHR::null() {
                let _ = self.create_swapchain();
                if self.swapchain == vk::SwapchainKHR::null() {
                    self.submit(None, None);
                    return;
                }
            }
            let index = match self.swapchain_fn.acquire_next_image(
                self.swapchain,
                u64::MAX,
                self.acquired[self.slot],
                vk::Fence::null(),
            ) {
                Ok((i, _)) => i,
                Err(e) => {
                    if e != vk::Result::ERROR_OUT_OF_DATE_KHR {
                        log(&format!("q3vk: vkAcquireNextImageKHR: {e}\n"));
                    }
                    self.flush_and_wait();
                    let _ = self.device.device_wait_idle();
                    let _ = self.create_swapchain();
                    return;
                }
            };
            self.end_pass();
            // the frame through the ramp, or the frame itself
            let gamma = if self.gamma_on { self.apply_gamma() } else { None };
            let src = gamma.unwrap_or(self.color.image);
            let dst = self.swap_images[index as usize];
            let d = &self.device;
            barrier(
                d,
                self.cmd,
                dst,
                vk::ImageAspectFlags::COLOR,
                vk::ImageLayout::UNDEFINED,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            );
            if gamma.is_none() {
                barrier(
                    d,
                    self.cmd,
                    self.color.image,
                    vk::ImageAspectFlags::COLOR,
                    vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                );
            }
            let sub = vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            };
            let blit = vk::ImageBlit {
                src_subresource: sub,
                src_offsets: [
                    vk::Offset3D { x: 0, y: 0, z: 0 },
                    vk::Offset3D { x: self.width as i32, y: self.height as i32, z: 1 },
                ],
                dst_subresource: sub,
                dst_offsets: [
                    vk::Offset3D { x: 0, y: 0, z: 0 },
                    vk::Offset3D { x: self.swap_extent.width as i32, y: self.swap_extent.height as i32, z: 1 },
                ],
            };
            let same = self.swap_extent.width == self.width && self.swap_extent.height == self.height;
            d.cmd_blit_image(
                self.cmd,
                src,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                dst,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[blit],
                if same { vk::Filter::NEAREST } else { vk::Filter::LINEAR },
            );
            if gamma.is_none() {
                barrier(
                    d,
                    self.cmd,
                    self.color.image,
                    vk::ImageAspectFlags::COLOR,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                );
            }
            barrier(
                d,
                self.cmd,
                dst,
                vk::ImageAspectFlags::COLOR,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                vk::ImageLayout::PRESENT_SRC_KHR,
            );
            let done = self.present_done[index as usize];
            self.submit(Some(self.acquired[self.slot]), Some(done));
            // presented by the next swap(), or when the window system needs it
            self.pending_present = Some(index);
        }
    }

    // ---- the gamma ramp ------------------------------------------------------

    /// GLimp_SetGamma: the ramps the frame goes through when it is shown,
    /// from the next swap() on. The identity turns the pass off, so a frame
    /// is then blitted as it is.
    pub fn set_gamma(&mut self, red: &[u8; 256], green: &[u8; 256], blue: &[u8; 256]) {
        let identity = (0..256).all(|i| red[i] as usize == i && green[i] as usize == i && blue[i] as usize == i);
        self.gamma_on = !identity;
        if identity {
            return;
        }
        if self.gamma.is_none() {
            match self.create_gamma() {
                Ok(g) => self.gamma = Some(g),
                Err(e) => {
                    log(&format!("q3vk: gamma ramp: {e}\n"));
                    self.gamma_on = false;
                    return;
                }
            }
        }
        let mut rgba = Vec::with_capacity(256 * 4);
        for i in 0..256 {
            rgba.extend_from_slice(&[red[i], green[i], blue[i], 255]);
        }
        let g = self.gamma.as_mut().unwrap();
        let mut ramp = std::mem::replace(&mut g.ramp, Texture::new());
        ramp.set_level(0, Level { width: 256, height: 1, rgba });
        // the upload can't happen inside a render pass
        self.end_pass();
        self.realize(&mut ramp);
        self.gamma.as_mut().unwrap().ramp = ramp;
    }

    /// The gamma pass's objects; on an error, what was made is destroyed.
    fn create_gamma(&mut self) -> Result<Gamma, String> {
        let mut g = Gamma {
            ramp: Texture::new(),
            target: GpuImage::null(),
            pass: vk::RenderPass::null(),
            framebuffer: vk::Framebuffer::null(),
            pipeline: vk::Pipeline::null(),
            vert: vk::ShaderModule::null(),
            frag: vk::ShaderModule::null(),
            frame_set: vk::DescriptorSet::null(),
        };
        match self.fill_gamma(&mut g) {
            Ok(()) => Ok(g),
            Err(e) => {
                self.destroy_gamma(g);
                Err(e)
            }
        }
    }

    fn fill_gamma(&mut self, g: &mut Gamma) -> Result<(), String> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let nearest = SamplerKey {
                mag: vk::Filter::NEAREST,
                min: vk::Filter::NEAREST,
                mip: None,
                wrap_s: vk::SamplerAddressMode::CLAMP_TO_EDGE,
                wrap_t: vk::SamplerAddressMode::CLAMP_TO_EDGE,
                border_white: false,
            };
            g.ramp.sampler = nearest;
            g.target = self.make_image(
                self.width,
                self.height,
                1,
                vk::Format::R8G8B8A8_UNORM,
                vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
                vk::ImageAspectFlags::COLOR,
                false,
            )?;

            // one pass that leaves the target ready for swap()'s blit
            let atts = [vk::AttachmentDescription::default()
                .format(vk::Format::R8G8B8A8_UNORM)
                .samples(vk::SampleCountFlags::TYPE_1)
                .load_op(vk::AttachmentLoadOp::DONT_CARE)
                .store_op(vk::AttachmentStoreOp::STORE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)];
            let color_ref =
                [vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL }];
            let subpass = [vk::SubpassDescription::default()
                .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                .color_attachments(&color_ref)];
            let all = vk::PipelineStageFlags::ALL_COMMANDS;
            let deps = [
                vk::SubpassDependency::default()
                    .src_subpass(vk::SUBPASS_EXTERNAL)
                    .dst_subpass(0)
                    .src_stage_mask(all)
                    .dst_stage_mask(all)
                    .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
                    .dst_access_mask(vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE),
                vk::SubpassDependency::default()
                    .src_subpass(0)
                    .dst_subpass(vk::SUBPASS_EXTERNAL)
                    .src_stage_mask(all)
                    .dst_stage_mask(all)
                    .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
                    .dst_access_mask(vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE),
            ];
            let rpi = vk::RenderPassCreateInfo::default().attachments(&atts).subpasses(&subpass).dependencies(&deps);
            let d = &self.device;
            g.pass = d.create_render_pass(&rpi, None).map_err(|e| format!("vkCreateRenderPass: {e}"))?;
            let views = [g.target.view];
            let fbi = vk::FramebufferCreateInfo::default()
                .render_pass(g.pass)
                .attachments(&views)
                .width(self.width)
                .height(self.height)
                .layers(1);
            g.framebuffer = d.create_framebuffer(&fbi, None).map_err(|e| format!("vkCreateFramebuffer: {e}"))?;

            g.vert = self.shader(include_bytes!(concat!(env!("OUT_DIR"), "/gamma.vert.spv")))?;
            g.frag = self.shader(include_bytes!(concat!(env!("OUT_DIR"), "/gamma.frag.spv")))?;
            let entry = c"main";
            let stages = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(g.vert)
                    .name(entry),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(g.frag)
                    .name(entry),
            ];
            let vi = vk::PipelineVertexInputStateCreateInfo::default();
            let ia = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
            let vp = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
            let rs = vk::PipelineRasterizationStateCreateInfo::default()
                .polygon_mode(vk::PolygonMode::FILL)
                .cull_mode(vk::CullModeFlags::NONE)
                .line_width(1.0);
            let ms =
                vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let cb_att =
                [vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::RGBA)];
            let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&cb_att);
            let dyns = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
            let dy = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyns);
            let gpi = [vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vi)
                .input_assembly_state(&ia)
                .viewport_state(&vp)
                .rasterization_state(&rs)
                .multisample_state(&ms)
                .color_blend_state(&cb)
                .dynamic_state(&dy)
                .layout(self.pipe_layout)
                .render_pass(g.pass)
                .subpass(0)];
            g.pipeline = self
                .device
                .create_graphics_pipelines(vk::PipelineCache::null(), &gpi, None)
                .map_err(|(_, e)| format!("vkCreateGraphicsPipelines: {e}"))?[0];

            // the offscreen frame as the pass reads it
            let sampler = self.sampler(nearest);
            let (_, set) = self.alloc_set();
            let info = [vk::DescriptorImageInfo {
                sampler,
                image_view: self.color.view,
                image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            }];
            let w = [vk::WriteDescriptorSet::default()
                .dst_set(set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&info)];
            self.device.update_descriptor_sets(&w, &[]);
            g.frame_set = set;
            Ok(())
        }
    }

    /// Record the gamma pass over the frame, outside a render pass. Returns
    /// the target, ready to blit from, or None if there is no ramp to apply.
    fn apply_gamma(&mut self) -> Option<vk::Image> {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let g = self.gamma.as_ref()?;
            if g.ramp.set == vk::DescriptorSet::null() {
                return None;
            }
            let d = &self.device;
            let (w, h) = (self.width, self.height);
            barrier(
                d,
                self.cmd,
                self.color.image,
                vk::ImageAspectFlags::COLOR,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            );
            let area = vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: w, height: h } };
            let rbi =
                vk::RenderPassBeginInfo::default().render_pass(g.pass).framebuffer(g.framebuffer).render_area(area);
            d.cmd_begin_render_pass(self.cmd, &rbi, vk::SubpassContents::INLINE);
            d.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::GRAPHICS, g.pipeline);
            d.cmd_bind_descriptor_sets(
                self.cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipe_layout,
                0,
                &[g.frame_set, g.ramp.set],
                &[],
            );
            let viewport =
                vk::Viewport { x: 0.0, y: 0.0, width: w as f32, height: h as f32, min_depth: 0.0, max_depth: 1.0 };
            d.cmd_set_viewport(self.cmd, 0, &[viewport]);
            d.cmd_set_scissor(self.cmd, 0, &[area]);
            d.cmd_draw(self.cmd, 3, 1, 0, 0);
            d.cmd_end_render_pass(self.cmd);
            barrier(
                d,
                self.cmd,
                self.color.image,
                vk::ImageAspectFlags::COLOR,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            );
            // the frame's own pipeline and state are no longer bound
            self.bound_pipe = vk::Pipeline::null();
            self.bound_sets = [vk::DescriptorSet::null(); 2];
            self.bound_dyn = DynState::default();
            Some(g.target.image)
        }
    }

    /// Destroy the gamma pass's objects (its descriptor sets go with their
    /// pools); the GPU must be done with them.
    fn destroy_gamma(&self, g: Gamma) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let d = &self.device;
            d.destroy_pipeline(g.pipeline, None);
            d.destroy_shader_module(g.vert, None);
            d.destroy_shader_module(g.frag, None);
            d.destroy_framebuffer(g.framebuffer, None);
            d.destroy_render_pass(g.pass, None);
            self.destroy_image(&g.target);
            if let Some(i) = &g.ramp.image {
                self.destroy_image(i);
            }
        }
    }

    pub fn max_texture_size(&self) -> u32 {
        self.props.limits.max_image_dimension2_d
    }

    pub fn device_name(&self) -> String {
        // SAFETY: the driver NUL-terminates device_name, and props is its answer
        unsafe { CStr::from_ptr(self.props.device_name.as_ptr()).to_string_lossy().into_owned() }
    }

    pub fn destroy(&mut self, textures: &mut HashMap<u32, Texture>) {
        // SAFETY: every Vulkan handle used here was made by this Vk from its own
        // device and lives until destroy(); host memory passed is borrowed for the call.
        unsafe {
            let _ = self.device.device_wait_idle();
            if self.recording {
                let _ = self.device.end_command_buffer(self.cmd);
                self.recording = false;
            }
            self.completed = u64::MAX;
            self.collect_garbage();
            for (_, t) in textures.drain() {
                if let Some(i) = &t.image {
                    self.destroy_image(i);
                }
            }
            if let Some(i) = self.white.image.take() {
                self.destroy_image(&i);
            }
            if let Some(g) = self.gamma.take() {
                self.destroy_gamma(g);
            }
            let d = &self.device;
            for (_, p) in self.pipelines.drain() {
                d.destroy_pipeline(p, None);
            }
            for (_, s) in self.samplers.drain() {
                d.destroy_sampler(s, None);
            }
            for p in self.pools.drain(..) {
                d.destroy_descriptor_pool(p, None);
            }
            d.destroy_shader_module(self.vert, None);
            d.destroy_shader_module(self.frag, None);
            d.destroy_pipeline_layout(self.pipe_layout, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
            for r in [&self.vertices, &self.indices, &self.staging, &self.readback] {
                d.destroy_buffer(r.buffer, None);
                d.free_memory(r.mem, None);
            }
            d.destroy_framebuffer(self.framebuffer, None);
            self.destroy_image(&self.color);
            self.destroy_image(&self.depth);
            let d = &self.device;
            d.destroy_render_pass(self.render_pass, None);
            for i in 0..2 {
                d.destroy_fence(self.fences[i], None);
                d.destroy_semaphore(self.acquired[i], None);
            }
            for s in self.present_done.drain(..) {
                d.destroy_semaphore(s, None);
            }
            d.destroy_command_pool(self.cmd_pool, None);
            self.swapchain_fn.destroy_swapchain(self.swapchain, None);
            self.device.destroy_device(None);
            self.surface_fn.destroy_surface(self.surface, None);
            if let Some((dfn, m)) = self.debug.take() {
                dfn.destroy_debug_utils_messenger(m, None);
            }
            self.instance.destroy_instance(None);
        }
    }
}

impl GpuImage {
    fn null() -> Self {
        GpuImage {
            image: vk::Image::null(),
            mem: vk::DeviceMemory::null(),
            view: vk::ImageView::null(),
            width: 0,
            height: 0,
            levels: 0,
            has_alpha: true,
        }
    }
}

impl Ring {
    fn null() -> Self {
        Ring {
            buffer: vk::Buffer::null(),
            mem: vk::DeviceMemory::null(),
            ptr: std::ptr::null_mut(),
            size: 0,
            used: 0,
            end: 0,
        }
    }
}

/// Alpha factors for a colour blend factor: GL uses the same factor for
/// alpha, which for colour-only factors means their alpha counterpart.
fn alpha_factor(f: vk::BlendFactor) -> vk::BlendFactor {
    match f {
        vk::BlendFactor::SRC_COLOR => vk::BlendFactor::SRC_ALPHA,
        vk::BlendFactor::ONE_MINUS_SRC_COLOR => vk::BlendFactor::ONE_MINUS_SRC_ALPHA,
        vk::BlendFactor::DST_COLOR => vk::BlendFactor::DST_ALPHA,
        vk::BlendFactor::ONE_MINUS_DST_COLOR => vk::BlendFactor::ONE_MINUS_DST_ALPHA,
        vk::BlendFactor::SRC_ALPHA_SATURATE => vk::BlendFactor::ONE,
        other => other,
    }
}

fn range(aspect: vk::ImageAspectFlags, levels: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: aspect,
        base_mip_level: 0,
        level_count: levels,
        base_array_layer: 0,
        layer_count: 1,
    }
}

/// A full barrier with a layout transition. Coarse, but correct, and the
/// game issues few of them.
fn barrier(
    d: &ash::Device,
    cmd: vk::CommandBuffer,
    image: vk::Image,
    aspect: vk::ImageAspectFlags,
    from: vk::ImageLayout,
    to: vk::ImageLayout,
) {
    // SAFETY: every Vulkan handle used here was made by this Vk from its own
    // device and lives until destroy(); host memory passed is borrowed for the call.
    unsafe {
        let b = [vk::ImageMemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
            .dst_access_mask(vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE)
            .old_layout(from)
            .new_layout(to)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: aspect,
                base_mip_level: 0,
                level_count: vk::REMAINING_MIP_LEVELS,
                base_array_layer: 0,
                layer_count: 1,
            })];
        d.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::ALL_COMMANDS,
            vk::PipelineStageFlags::ALL_COMMANDS,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &b,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_int;
    use std::sync::atomic::Ordering;

    fn print(msg: &str) {
        eprint!("{msg}");
    }

    /// A surface with no window (VK_EXT_headless_surface).
    fn headless(instance: vk::Instance) -> Option<vk::SurfaceKHR> {
        // SAFETY: `instance` is the live instance Vk::new just made; the
        // surface is destroyed with it.
        unsafe {
            let entry = ash::Entry::load().unwrap();
            let inst = ash::Instance::load(entry.static_fn(), instance);
            let f = ash::ext::headless_surface::Instance::new(&entry, &inst);
            f.create_headless_surface(&vk::HeadlessSurfaceCreateInfoEXT::default(), None).ok()
        }
    }

    /// R_SetColorMappings' ramp (tr_image.c, 1.32): r_gamma g, shifted up
    /// by the overbright bits and clamped
    fn id_ramp(g: f32, overbright: i32) -> [u8; 256] {
        let mut t = [0u8; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let mut inf = if g == 1.0 {
                i as i32
            } else {
                (255.0 * ((i as f32 / 255.0f32) as f64).powf((1.0f32 / g) as f64) + 0.5) as i32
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
    /// it. Runs on lavapipe with a headless surface.
    #[test]
    fn gamma_ramp_applied_at_swap() {
        if std::env::var_os("VK_DRIVER_FILES").is_none() {
            std::env::set_var("VK_DRIVER_FILES", "/usr/share/vulkan/icd.d/lvp_icd.json");
        }
        let exts = [ash::khr::surface::NAME, ash::ext::headless_surface::NAME];
        let (w, h) = (256u32, 4u32);
        let init = Init {
            print,
            create_surface: headless,
            instance_extensions: &exts,
            width: w as c_int,
            height: h as c_int,
            validation: 1,
            swap_interval: 0,
        };
        let mut v = Vk::new(&init).expect("Vulkan on lavapipe with a headless surface");
        // column i: red i, green 255 - i, blue 7i mod 256
        let pixel = |i: usize| [i as u8, (255 - i) as u8, (i * 7 % 256) as u8];
        let draw = |v: &mut Vk| {
            for i in 0..w as usize {
                let c = pixel(i).map(|b| b as f32 / 255.0);
                let rect = vk::Rect2D {
                    offset: vk::Offset2D { x: i as i32, y: 0 },
                    extent: vk::Extent2D { width: 1, height: h },
                };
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
        let identity: [u8; 256] = std::array::from_fn(|i| i as u8);
        let overbright = id_ramp(1.0, 1);
        assert_eq!(overbright[100], 200);
        assert_eq!(overbright[128], 255);
        let full = |v: &Vk| (0, 0, v.width, v.height);
        {
            // id's fullscreen default: r_overBrightBits 1, r_gamma 1
            v.set_gamma(&overbright, &overbright, &overbright);
            assert!(v.gamma_on);
            draw(&mut v);
            let before = v.read(0, 0, w, h, ReadKind::Color);
            check("frame", &before, [&identity; 3]);
            v.swap();
            let target = v.gamma.as_ref().unwrap().target.image;
            let shown = v.read_image(
                target,
                vk::ImageAspectFlags::COLOR,
                vk::ImageAspectFlags::COLOR,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                full(&v),
                4,
            );
            check("overbright", &shown, [&overbright; 3]);
            // the read-back after the swap is still the frame
            check("frame after swap", &v.read(0, 0, w, h, ReadKind::Color), [&identity; 3]);

            // a ramp per channel, changed between frames
            let (r, g, b) = (id_ramp(1.6, 0), id_ramp(0.7, 2), id_ramp(2.9, 1));
            v.set_gamma(&r, &g, &b);
            draw(&mut v);
            v.swap();
            let shown = v.read_image(
                target,
                vk::ImageAspectFlags::COLOR,
                vk::ImageAspectFlags::COLOR,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                full(&v),
                4,
            );
            check("per channel", &shown, [&r, &g, &b]);

            // the identity turns the pass off
            v.set_gamma(&identity, &identity, &identity);
            assert!(!v.gamma_on);
            draw(&mut v);
            v.swap();
            v.finish();
            v.destroy(&mut HashMap::new());
        }
        assert_eq!(crate::VALIDATION_ERRORS.load(Ordering::Relaxed), 0, "validation errors");
    }
}
